use std::mem::{size_of, zeroed};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::thread;
use std::time::Duration;

use crate::cli::format_probe_report;
use crate::hardware::{
    ChargeLimit, HardwareProbe, ThermalMode, WmiAcerBackend, diagnose, set_charge_limit,
    set_thermal_mode,
};
use crate::scheduler::{
    current_boot_mode_task, is_tray_startup_enabled, log_activity, set_boot_mode_task,
    set_tray_startup,
};
use crate::win32::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DWORD, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetCursorPos, GetMessageW, GetModuleHandleW,
    HICON, HMENU, HWND, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx,
    KillTimer, LPARAM, LRESULT, MF_CHECKED, MF_DISABLED, MF_GRAYED, MF_POPUP, MF_SEPARATOR,
    MF_STRING, MF_UNCHECKED, MSG, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_ERROR, NIIF_INFO,
    NIIF_NOSOUND, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, POINT, PostMessageW,
    PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SetForegroundWindow, SetTimer,
    SetWindowLongPtrW, Shell_NotifyIconW, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenuEx, TranslateMessage, UINT, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY,
    WM_LBUTTONUP, WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WPARAM, WS_EX_TOOLWINDOW, WS_POPUP,
    copy_text_to_clipboard, copy_wide_into, is_elevated, load_app_icon, set_eco_qos, to_wide,
    trim_working_set,
};
use crate::wmi::ComGuard;

const WM_APP_TRAY: UINT = WM_APP + 1;
const WM_APP_DRAIN: UINT = WM_APP + 2;

const TIMER_IDLE_TRIM: usize = 1;
const IDLE_TRIM_MS: u32 = 5_000;
/// Maximum time the UI thread waits for a live WMI refresh before opening the menu with cached data.
const MENU_PROBE_FAST_WAIT_MS: u64 = 250;

const CMD_MODE_NORMAL: usize = 1001;
const CMD_MODE_SILENT: usize = 1002;
const CMD_MODE_PERFORMANCE: usize = 1003;
const CMD_CHARGE_80: usize = 1010;
const CMD_CHARGE_100: usize = 1011;
const CMD_STARTUP_TRAY: usize = 1020;
const CMD_BOOT_OFF: usize = 1030;
const CMD_BOOT_NORMAL: usize = 1031;
const CMD_BOOT_SILENT: usize = 1032;
const CMD_BOOT_PERFORMANCE: usize = 1033;
const CMD_COPY_PROBE: usize = 1041;
const CMD_EXIT: usize = 1099;

/// Guards against modal `TrackPopupMenuEx` re-entering `tray_wnd_proc` and creating an aliased `&mut TrayApp`.
static MENU_OPEN: AtomicBool = AtomicBool::new(false);

struct MenuOpenGuard;

impl Drop for MenuOpenGuard {
    fn drop(&mut self) {
        MENU_OPEN.store(false, Ordering::Release);
    }
}

#[derive(Clone)]
struct TraySnapshot {
    probe: HardwareProbe,
    tray_startup: bool,
    boot_mode: Option<ThermalMode>,
}

struct ActionOutcome {
    title: String,
    message: String,
    is_error: bool,
    clipboard_text: Option<String>,
    snapshot: Option<TraySnapshot>,
}

#[derive(Default)]
struct AsyncMailbox {
    probe: Option<(u64, TraySnapshot)>,
    action: Option<ActionOutcome>,
}

fn mailbox() -> &'static Mutex<AsyncMailbox> {
    static BOX: OnceLock<Mutex<AsyncMailbox>> = OnceLock::new();
    BOX.get_or_init(|| Mutex::new(AsyncMailbox::default()))
}

fn collect_snapshot_worker() -> TraySnapshot {
    let _com = ComGuard::init_mta();
    let probe = diagnose(&WmiAcerBackend);
    let tray_startup = is_tray_startup_enabled();
    let boot_mode = current_boot_mode_task();
    TraySnapshot {
        probe,
        tray_startup,
        boot_mode,
    }
}

fn notify_ui_drain(hwnd_raw: usize) {
    unsafe {
        PostMessageW(hwnd_raw as HWND, WM_APP_DRAIN, 0, 0);
    }
}

struct TrayApp {
    hwnd: HWND,
    icon: HICON,
    activate_msg: UINT,
    taskbar_created_msg: UINT,
    last_snapshot: Option<TraySnapshot>,
    probe_gen: u64,
    probe_in_flight: bool,
    action_in_flight: bool,
}

impl TrayApp {
    fn new(activate_msg: UINT, taskbar_created_msg: UINT) -> Self {
        Self {
            hwnd: ptr::null_mut(),
            icon: load_app_icon(true),
            activate_msg,
            taskbar_created_msg,
            last_snapshot: None,
            probe_gen: 0,
            probe_in_flight: false,
            action_in_flight: false,
        }
    }

    fn build_nid(&self, flags: UINT) -> NOTIFYICONDATAW {
        let mut nid: NOTIFYICONDATAW = unsafe { zeroed() };
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as DWORD;
        nid.hWnd = self.hwnd;
        nid.uID = 1;
        nid.uFlags = flags;
        nid.uCallbackMessage = WM_APP_TRAY;
        nid.hIcon = self.icon;
        nid
    }

    fn add_tray_icon(&self) {
        let mut nid = self.build_nid(NIF_MESSAGE | NIF_ICON | NIF_TIP);
        let tip = self.tooltip_text();
        copy_wide_into(&mut nid.szTip, &tip);
        unsafe {
            Shell_NotifyIconW(NIM_ADD, &nid);
        }
    }

    fn update_tray_tip(&self) {
        let mut nid = self.build_nid(NIF_TIP);
        let tip = self.tooltip_text();
        copy_wide_into(&mut nid.szTip, &tip);
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn show_balloon(&self, title: &str, message: &str, is_error: bool) {
        let mut nid = self.build_nid(NIF_INFO);
        copy_wide_into(&mut nid.szInfoTitle, title);
        copy_wide_into(&mut nid.szInfo, message);
        nid.dwInfoFlags = if is_error {
            NIIF_ERROR
        } else {
            NIIF_INFO | NIIF_NOSOUND
        };
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn remove_tray_icon(&self) {
        let nid = self.build_nid(0);
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }

    fn schedule_idle_trim(&self) {
        if !self.hwnd.is_null() {
            unsafe {
                SetTimer(self.hwnd, TIMER_IDLE_TRIM, IDLE_TRIM_MS, ptr::null());
            }
        }
    }

    fn tooltip_text(&self) -> String {
        let Some(ref snap) = self.last_snapshot else {
            return "AcerLight".to_string();
        };
        let p = &snap.probe;
        let mut parts = vec!["AcerLight".to_string()];
        if let Some(m) = p.fan.current_mode() {
            parts.push(m.display_name().to_string());
        }
        if let Some(c) = p.charge.current_limit() {
            parts.push(c.to_string());
        }
        if parts.len() == 1 {
            parts.push("Read-only".to_string());
        }
        let mut s = parts.join(" · ");
        if s.chars().count() > 120 {
            s = s.chars().take(120).collect();
        }
        s
    }

    fn spawn_probe_async(&mut self, notify_tx: Option<mpsc::Sender<TraySnapshot>>) {
        if self.probe_in_flight {
            return;
        }
        self.probe_gen = self.probe_gen.wrapping_add(1);
        let generation = self.probe_gen;
        self.probe_in_flight = true;
        let hwnd_raw = self.hwnd as usize;
        thread::spawn(move || {
            let snap = collect_snapshot_worker();
            if let Ok(mut mb) = mailbox().lock() {
                mb.probe = Some((generation, snap.clone()));
            }
            if let Some(tx) = notify_tx {
                let _ = tx.send(snap);
            }
            notify_ui_drain(hwnd_raw);
        });
    }

    fn drain_async_results(&mut self) {
        let (probe, action) = if let Ok(mut mb) = mailbox().lock() {
            (mb.probe.take(), mb.action.take())
        } else {
            (None, None)
        };

        if let Some((generation, snap)) = probe
            && generation == self.probe_gen
        {
            self.probe_in_flight = false;
            self.last_snapshot = Some(snap);
            self.update_tray_tip();
            self.schedule_idle_trim();
        }

        if let Some(outcome) = action {
            self.action_in_flight = false;
            if let Some(snap) = outcome.snapshot {
                self.last_snapshot = Some(snap);
                self.update_tray_tip();
            }
            if let Some(text) = outcome.clipboard_text {
                if copy_text_to_clipboard(&text) {
                    self.show_balloon(&outcome.title, &outcome.message, false);
                } else {
                    self.show_balloon("AcerLight Error", "Failed to copy diagnostics to clipboard.", true);
                }
            } else {
                self.show_balloon(&outcome.title, &outcome.message, outcome.is_error);
            }
            self.schedule_idle_trim();
        }
    }

    fn show_menu(&mut self) {
        if MENU_OPEN
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let _guard = MenuOpenGuard;

        unsafe {
            KillTimer(self.hwnd, TIMER_IDLE_TRIM);
        }

        // First drain any background update that already completed.
        self.drain_async_results();

        // Launch a short-lived WMI probe and wait briefly (<=250ms) so healthy systems always get
        // live status without ever blocking the UI if WMI or firmware stalls.
        if !self.probe_in_flight && !self.action_in_flight {
            let (tx, rx) = mpsc::channel();
            self.spawn_probe_async(Some(tx));
            if let Ok(fresh) = rx.recv_timeout(Duration::from_millis(MENU_PROBE_FAST_WAIT_MS)) {
                self.last_snapshot = Some(fresh);
                self.probe_in_flight = false;
                if let Ok(mut mb) = mailbox().lock()
                    && mb.probe.as_ref().is_some_and(|(g, _)| *g == self.probe_gen)
                {
                    mb.probe = None;
                }
                self.update_tray_tip();
            }
        }

        let snap = self.last_snapshot.clone();
        let busy = self.action_in_flight;

        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }

            if let Some(ref s) = snap {
                let mut header = build_header_line(&s.probe);
                if self.probe_in_flight {
                    header.push_str("  ·  Updating...");
                }
                append_item(menu, MF_STRING | MF_GRAYED | MF_DISABLED, 0, &header);
                append_sep(menu);

                // Thermal Mode (flat 1-click items, zero clutter)
                if s.probe.fan.is_writable_auto() {
                    let cur = s.probe.fan.current_mode();
                    append_check_enabled(
                        menu,
                        CMD_MODE_NORMAL,
                        "Normal",
                        cur == Some(ThermalMode::Normal),
                        !busy,
                    );
                    append_check_enabled(
                        menu,
                        CMD_MODE_SILENT,
                        "Silent",
                        cur == Some(ThermalMode::Silent),
                        !busy,
                    );
                    append_check_enabled(
                        menu,
                        CMD_MODE_PERFORMANCE,
                        "Performance",
                        cur == Some(ThermalMode::Performance),
                        !busy,
                    );
                } else {
                    let msg = format!("Thermal Mode · {}", s.probe.fan.short_status());
                    append_item(menu, MF_STRING | MF_GRAYED | MF_DISABLED, 0, &msg);
                }

                append_sep(menu);

                // Battery Charge Limit (flat 1-click items, zero clutter)
                if s.probe.charge.is_writable_auto() {
                    let cur = s.probe.charge.current_limit();
                    append_check_enabled(
                        menu,
                        CMD_CHARGE_80,
                        "Charge Limit 80%",
                        cur == Some(ChargeLimit::Limit80),
                        !busy,
                    );
                    append_check_enabled(
                        menu,
                        CMD_CHARGE_100,
                        "Full Charge 100%",
                        cur == Some(ChargeLimit::Full100),
                        !busy,
                    );
                } else {
                    let msg = format!("Charge Limit · {}", s.probe.charge.short_status());
                    append_item(menu, MF_STRING | MF_GRAYED | MF_DISABLED, 0, &msg);
                }

                append_sep(menu);

                // Startup & Boot automation
                append_check_enabled(
                    menu,
                    CMD_STARTUP_TRAY,
                    "Start with Windows",
                    s.tray_startup,
                    !busy,
                );

                let boot_sub = CreatePopupMenu();
                if !boot_sub.is_null() {
                    append_check_enabled(
                        boot_sub,
                        CMD_BOOT_OFF,
                        "Off",
                        s.boot_mode.is_none(),
                        !busy,
                    );
                    append_check_enabled(
                        boot_sub,
                        CMD_BOOT_NORMAL,
                        "Normal",
                        s.boot_mode == Some(ThermalMode::Normal),
                        !busy,
                    );
                    append_check_enabled(
                        boot_sub,
                        CMD_BOOT_SILENT,
                        "Silent",
                        s.boot_mode == Some(ThermalMode::Silent),
                        !busy,
                    );
                    append_check_enabled(
                        boot_sub,
                        CMD_BOOT_PERFORMANCE,
                        "Performance",
                        s.boot_mode == Some(ThermalMode::Performance),
                        !busy,
                    );

                    let boot_label = match s.boot_mode {
                        Some(m) => format!("Boot Mode · {m}"),
                        None => "Boot Mode".to_string(),
                    };
                    let label_w = to_wide(&boot_label);
                    let flags = MF_POPUP
                        | if !busy && (s.probe.fan.is_writable_auto() || s.boot_mode.is_some()) {
                            0
                        } else {
                            MF_GRAYED
                        };
                    AppendMenuW(menu, flags, boot_sub as usize, label_w.as_ptr());
                }
            } else {
                append_item(
                    menu,
                    MF_STRING | MF_GRAYED | MF_DISABLED,
                    0,
                    "Reading hardware status...",
                );
            }

            append_sep(menu);
            append_item(
                menu,
                MF_STRING | if busy { MF_GRAYED } else { 0 },
                CMD_COPY_PROBE,
                "Copy Diagnostics",
            );
            append_item(menu, MF_STRING, CMD_EXIT, "Exit");

            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenuEx(
                menu,
                TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                pt.x,
                pt.y,
                self.hwnd,
                ptr::null(),
            ) as usize;
            DestroyMenu(menu);

            if cmd != 0 {
                self.handle_command(cmd);
            }
            self.drain_async_results();
            self.schedule_idle_trim();
        }
    }

    fn spawn_action_worker<F>(&mut self, work: F)
    where
        F: FnOnce() -> ActionOutcome + Send + 'static,
    {
        if self.action_in_flight {
            return;
        }
        self.action_in_flight = true;
        let hwnd_raw = self.hwnd as usize;
        thread::spawn(move || {
            let _com = ComGuard::init_mta();
            let outcome = work();
            if let Ok(mut mb) = mailbox().lock() {
                mb.action = Some(outcome);
            }
            notify_ui_drain(hwnd_raw);
        });
    }

    fn handle_command(&mut self, cmd: usize) {
        match cmd {
            CMD_MODE_NORMAL => self.apply_mode(ThermalMode::Normal),
            CMD_MODE_SILENT => self.apply_mode(ThermalMode::Silent),
            CMD_MODE_PERFORMANCE => self.apply_mode(ThermalMode::Performance),
            CMD_CHARGE_80 => self.apply_charge(ChargeLimit::Limit80),
            CMD_CHARGE_100 => self.apply_charge(ChargeLimit::Full100),
            CMD_STARTUP_TRAY => {
                let next = !self
                    .last_snapshot
                    .as_ref()
                    .map(|s| s.tray_startup)
                    .unwrap_or(false);
                self.spawn_action_worker(move || match set_tray_startup(next) {
                    Ok(staged) => {
                        let msg = if next {
                            match staged {
                                Some(r) if r.staged_copy => format!(
                                    "Enabled Start with Windows using protected copy at {}.",
                                    r.executable_path.display()
                                ),
                                _ => "Enabled Start with Windows.".to_string(),
                            }
                        } else {
                            "Disabled Start with Windows.".to_string()
                        };
                        log_activity(false, &msg);
                        let snap = collect_snapshot_worker();
                        ActionOutcome {
                            title: "AcerLight".to_string(),
                            message: msg,
                            is_error: false,
                            clipboard_text: None,
                            snapshot: Some(snap),
                        }
                    }
                    Err(e) => {
                        log_activity(false, &format!("Startup toggle error: {e}"));
                        ActionOutcome {
                            title: "AcerLight Error".to_string(),
                            message: e,
                            is_error: true,
                            clipboard_text: None,
                            snapshot: None,
                        }
                    }
                });
            }
            CMD_BOOT_OFF => self.apply_boot_task(None),
            CMD_BOOT_NORMAL => self.apply_boot_task(Some(ThermalMode::Normal)),
            CMD_BOOT_SILENT => self.apply_boot_task(Some(ThermalMode::Silent)),
            CMD_BOOT_PERFORMANCE => self.apply_boot_task(Some(ThermalMode::Performance)),
            CMD_COPY_PROBE => {
                let elevated = is_elevated();
                self.spawn_action_worker(move || {
                    let snap = collect_snapshot_worker();
                    let report = format_probe_report(&snap.probe, elevated);
                    ActionOutcome {
                        title: "AcerLight".to_string(),
                        message: "Hardware diagnostics copied to clipboard.".to_string(),
                        is_error: false,
                        clipboard_text: Some(report),
                        snapshot: Some(snap),
                    }
                });
            }
            CMD_EXIT => unsafe {
                PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
            },
            _ => {}
        }
    }

    fn apply_mode(&mut self, mode: ThermalMode) {
        self.spawn_action_worker(move || match set_thermal_mode(&WmiAcerBackend, mode, false) {
            Ok(confirmed) => {
                let msg = format!("Thermal mode -> {confirmed}");
                log_activity(false, &msg);
                let snap = collect_snapshot_worker();
                ActionOutcome {
                    title: "AcerLight".to_string(),
                    message: msg,
                    is_error: false,
                    clipboard_text: None,
                    snapshot: Some(snap),
                }
            }
            Err(e) => {
                log_activity(false, &format!("Mode error: {e}"));
                ActionOutcome {
                    title: "AcerLight Error".to_string(),
                    message: e,
                    is_error: true,
                    clipboard_text: None,
                    snapshot: None,
                }
            }
        });
    }

    fn apply_charge(&mut self, limit: ChargeLimit) {
        self.spawn_action_worker(move || match set_charge_limit(&WmiAcerBackend, limit, false) {
            Ok(confirmed) => {
                let msg = format!("Charge limit -> {confirmed}");
                log_activity(false, &msg);
                let snap = collect_snapshot_worker();
                ActionOutcome {
                    title: "AcerLight".to_string(),
                    message: msg,
                    is_error: false,
                    clipboard_text: None,
                    snapshot: Some(snap),
                }
            }
            Err(e) => {
                log_activity(false, &format!("Charge error: {e}"));
                ActionOutcome {
                    title: "AcerLight Error".to_string(),
                    message: e,
                    is_error: true,
                    clipboard_text: None,
                    snapshot: None,
                }
            }
        });
    }

    fn apply_boot_task(&mut self, mode: Option<ThermalMode>) {
        self.spawn_action_worker(move || match set_boot_mode_task(mode) {
            Ok(staged) => {
                let msg = match (mode, staged) {
                    (Some(m), Some(r)) if r.staged_copy => format!(
                        "Boot mode set to {m} using protected copy at {}.",
                        r.executable_path.display()
                    ),
                    (Some(m), _) => format!("Boot mode set to {m}."),
                    (None, _) => "Removed boot thermal mode task.".to_string(),
                };
                log_activity(false, &msg);
                let snap = collect_snapshot_worker();
                ActionOutcome {
                    title: "AcerLight".to_string(),
                    message: msg,
                    is_error: false,
                    clipboard_text: None,
                    snapshot: Some(snap),
                }
            }
            Err(e) => {
                log_activity(false, &format!("Boot task error: {e}"));
                ActionOutcome {
                    title: "AcerLight Error".to_string(),
                    message: e,
                    is_error: true,
                    clipboard_text: None,
                    snapshot: None,
                }
            }
        });
    }
}

impl Drop for TrayApp {
    fn drop(&mut self) {
        self.remove_tray_icon();
        if !self.icon.is_null() {
            unsafe {
                DestroyIcon(self.icon);
            }
        }
    }
}

fn build_header_line(probe: &HardwareProbe) -> String {
    let mut parts = vec![probe.power.short_label()];
    if let Some(m) = probe.fan.current_mode() {
        parts.push(m.display_name().to_string());
    }
    if let Some(c) = probe.charge.current_limit() {
        parts.push(c.to_string());
    }
    if parts.len() == 1 {
        parts.push(format!("{} {}", probe.identity.manufacturer, probe.identity.model));
    }
    parts.join("  ·  ")
}

unsafe fn append_item(menu: HMENU, flags: UINT, id: usize, text: &str) {
    let w = to_wide(text);
    unsafe {
        AppendMenuW(menu, flags, id, w.as_ptr());
    }
}

unsafe fn append_check_enabled(menu: HMENU, id: usize, text: &str, checked: bool, enabled: bool) {
    let mut flags = MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED };
    if !enabled {
        flags |= MF_GRAYED;
    }
    unsafe {
        append_item(menu, flags, id, text);
    }
}

unsafe fn append_sep(menu: HMENU) {
    unsafe {
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Handle stateless messages before dereferencing `GWLP_USERDATA` so a nested modal
    // `TrackPopupMenuEx` loop can never create an aliased `&mut TrayApp`.
    match msg {
        WM_TIMER => {
            if wparam == TIMER_IDLE_TRIM {
                unsafe { KillTimer(hwnd, TIMER_IDLE_TRIM) };
                trim_working_set();
            }
            return 0;
        }
        WM_CLOSE => {
            if !MENU_OPEN.load(Ordering::Acquire) {
                unsafe { DestroyWindow(hwnd) };
            }
            return 0;
        }
        _ => {}
    }

    if MENU_OPEN.load(Ordering::Acquire) {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }

    let ptr = unsafe { crate::win32::GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TrayApp };
    if !ptr.is_null() {
        let app = unsafe { &mut *ptr };
        if msg == app.activate_msg && app.activate_msg != 0 {
            app.show_menu();
            return 0;
        }
        if msg == app.taskbar_created_msg && app.taskbar_created_msg != 0 {
            app.add_tray_icon();
            return 0;
        }
        match msg {
            WM_APP_TRAY => {
                let evt = (lparam as u32) & 0xFFFF;
                if evt == WM_LBUTTONUP || evt == WM_RBUTTONUP || evt == WM_CONTEXTMENU {
                    app.show_menu();
                }
                return 0;
            }
            WM_APP_DRAIN => {
                app.drain_async_results();
                return 0;
            }
            WM_DESTROY => {
                app.remove_tray_icon();
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    PostQuitMessage(0);
                }
                return 0;
            }
            _ => {}
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

pub fn run_tray(activate_msg: UINT) -> i32 {
    unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as DWORD,
            dwICC: ICC_STANDARD_CLASSES,
        };
        InitCommonControlsEx(&icc);
    }

    set_eco_qos();

    let taskbar_msg_w = to_wide("TaskbarCreated");
    let taskbar_created_msg = unsafe { RegisterWindowMessageW(taskbar_msg_w.as_ptr()) };

    let class_name = to_wide("AcerLightTrayWindow");
    let hinst = unsafe { GetModuleHandleW(ptr::null()) };

    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as UINT,
        style: 0,
        lpfnWndProc: Some(tray_wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: ptr::null_mut(),
        hCursor: ptr::null_mut(),
        hbrBackground: ptr::null_mut(),
        lpszMenuName: ptr::null(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: ptr::null_mut(),
    };
    unsafe {
        RegisterClassExW(&wc);
    }

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class_name.as_ptr(),
            class_name.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            hinst,
            ptr::null_mut(),
        )
    };
    if hwnd.is_null() {
        return 1;
    }

    let mut app = Box::new(TrayApp::new(activate_msg, taskbar_created_msg));
    app.hwnd = hwnd;

    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&mut *app as *mut TrayApp) as isize);
    }

    // Register tray icon immediately, then run initial read-only diagnosis off the UI thread.
    app.add_tray_icon();
    app.spawn_probe_async(None);
    log_activity(false, "AcerLight tray started (on-demand async WMI, zero polling).");

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
    }

    0
}
