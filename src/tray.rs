use std::fs;
use std::mem::{size_of, zeroed};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::thread;
use std::time::Duration;

use crate::auto::{
    AutoConfig, AutoController, AutoDecision, CpuUsageSampler, EsifTelemetryReader,
    TelemetrySample, is_auto_mode_enabled, read_ac_online, set_auto_mode_enabled,
    settings_file_path,
};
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
    AppendMenuW, ChangeWindowMessageFilterEx, CreatePopupMenu, CreateWindowExW, DWORD,
    DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW,
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FindCloseChangeNotification,
    FindFirstChangeNotificationW, FindNextChangeNotification, GWLP_USERDATA, GetCursorPos,
    GetModuleHandleW, HANDLE, HICON, HMENU, HWND, ICC_STANDARD_CLASSES, INFINITE,
    INITCOMMONCONTROLSEX, INVALID_HANDLE_VALUE, InitCommonControlsEx, KillTimer, LPARAM, LRESULT,
    MF_CHECKED, MF_DISABLED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG,
    MSGFLT_ALLOW, MsgWaitForMultipleObjects, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_ERROR,
    NIIF_INFO, NIIF_NOSOUND, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    PBT_APMPOWERSTATUSCHANGE, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PM_REMOVE, POINT,
    PeekMessageW, PostMessageW, PostQuitMessage, QS_ALLINPUT, RegisterClassExW,
    RegisterWindowMessageW, SetForegroundWindow, SetTimer, SetWindowLongPtrW, Shell_NotifyIconW,
    TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx, TranslateMessage, UINT,
    WAIT_OBJECT_0, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONUP, WM_POWERBROADCAST,
    WM_QUIT, WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WPARAM, WS_EX_TOOLWINDOW, WS_POPUP,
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

const CMD_MODE_AUTO: usize = 1000;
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

enum AutoSignal {
    Stop,
    PowerChanged,
    SystemResumed,
}

struct AutoUiUpdate {
    generation: u64,
    snapshot: Option<TraySnapshot>,
    disabled_reason: Option<String>,
}

#[derive(Default)]
struct AsyncMailbox {
    probe: Option<(u64, TraySnapshot)>,
    action: Option<ActionOutcome>,
    auto_update: Option<AutoUiUpdate>,
}

fn mailbox() -> &'static Mutex<AsyncMailbox> {
    static BOX: OnceLock<Mutex<AsyncMailbox>> = OnceLock::new();
    BOX.get_or_init(|| Mutex::new(AsyncMailbox::default()))
}

/// Serializes WMI hardware writes between manual UI actions and the Auto worker thread.
fn hw_write_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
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
    config_sync_msg: UINT,
    taskbar_created_msg: UINT,
    last_snapshot: Option<TraySnapshot>,
    probe_gen: u64,
    probe_in_flight: bool,
    action_in_flight: bool,
    auto_enabled: bool,
    auto_gen: u64,
    auto_active: Option<Arc<AtomicBool>>,
    auto_tx: Option<mpsc::Sender<AutoSignal>>,
}

impl TrayApp {
    fn new(activate_msg: UINT, config_sync_msg: UINT, taskbar_created_msg: UINT) -> Self {
        Self {
            hwnd: ptr::null_mut(),
            icon: load_app_icon(true),
            activate_msg,
            config_sync_msg,
            taskbar_created_msg,
            last_snapshot: None,
            probe_gen: 0,
            probe_in_flight: false,
            action_in_flight: false,
            auto_enabled: false,
            auto_gen: 0,
            auto_active: None,
            auto_tx: None,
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
            return if self.auto_enabled {
                "AcerLight · Auto".to_string()
            } else {
                "AcerLight".to_string()
            };
        };
        let p = &snap.probe;
        let mut parts = vec!["AcerLight".to_string()];
        if let Some(m) = p.fan.current_mode() {
            if self.auto_enabled {
                parts.push(format!("Auto ({})", m.display_name()));
            } else {
                parts.push(m.display_name().to_string());
            }
        } else if self.auto_enabled {
            parts.push("Auto".to_string());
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

    fn stop_auto_monitor(&mut self) {
        if let Some(flag) = self.auto_active.take() {
            flag.store(false, Ordering::Release);
        }
        if let Some(tx) = self.auto_tx.take() {
            let _ = tx.send(AutoSignal::Stop);
        }
    }

    fn notify_auto(&self, signal: AutoSignal) {
        if let Some(ref tx) = self.auto_tx {
            let _ = tx.send(signal);
        }
    }

    fn start_auto_monitor(&mut self) {
        self.stop_auto_monitor();
        self.auto_gen = self.auto_gen.wrapping_add(1);
        let generation = self.auto_gen;
        let active = Arc::new(AtomicBool::new(true));
        let active_worker = Arc::clone(&active);
        let (tx, rx) = mpsc::channel::<AutoSignal>();
        self.auto_active = Some(active);
        self.auto_tx = Some(tx);
        let hwnd_raw = self.hwnd as usize;

        thread::spawn(move || {
            run_auto_worker(generation, active_worker, rx, hwnd_raw);
        });
    }

    fn sync_auto_setting_if_changed(&mut self) {
        let desired = is_auto_mode_enabled();
        if desired != self.auto_enabled {
            self.reload_auto_setting();
        }
    }

    fn reload_auto_setting(&mut self) {
        let desired = is_auto_mode_enabled();
        if desired == self.auto_enabled {
            if desired && self.auto_active.is_none() {
                self.start_auto_monitor();
            }
            self.spawn_probe_async(None);
            return;
        }
        self.auto_enabled = desired;
        if desired {
            self.start_auto_monitor();
            log_activity(false, "Auto mode enabled via external config reload.");
        } else {
            self.stop_auto_monitor();
            log_activity(false, "Auto mode disabled via external config reload.");
            self.spawn_probe_async(None);
        }
        self.update_tray_tip();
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
        let (probe, action, auto_update) = if let Ok(mut mb) = mailbox().lock() {
            (mb.probe.take(), mb.action.take(), mb.auto_update.take())
        } else {
            (None, None, None)
        };

        if let Some((generation, snap)) = probe
            && generation == self.probe_gen
        {
            self.probe_in_flight = false;
            self.last_snapshot = Some(snap);
            self.update_tray_tip();
            self.schedule_idle_trim();
        }

        if let Some(upd) = auto_update
            && upd.generation == self.auto_gen
        {
            if let Some(snap) = upd.snapshot {
                self.last_snapshot = Some(snap);
            }
            if let Some(reason) = upd.disabled_reason {
                self.auto_enabled = false;
                self.stop_auto_monitor();
                let _ = set_auto_mode_enabled(false);
                self.show_balloon("AcerLight", &reason, true);
            }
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
                let mut header = build_header_line(&s.probe, self.auto_enabled);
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
                        CMD_MODE_AUTO,
                        "Auto (Normal <-> Performance)",
                        self.auto_enabled,
                        !busy,
                    );
                    append_check_enabled(
                        menu,
                        CMD_MODE_NORMAL,
                        "Normal",
                        !self.auto_enabled && cur == Some(ThermalMode::Normal),
                        !busy,
                    );
                    append_check_enabled(
                        menu,
                        CMD_MODE_SILENT,
                        "Silent",
                        !self.auto_enabled && cur == Some(ThermalMode::Silent),
                        !busy,
                    );
                    append_check_enabled(
                        menu,
                        CMD_MODE_PERFORMANCE,
                        "Performance",
                        !self.auto_enabled && cur == Some(ThermalMode::Performance),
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
            CMD_MODE_AUTO => self.toggle_auto_mode(),
            CMD_MODE_NORMAL => self.apply_manual_mode(ThermalMode::Normal),
            CMD_MODE_SILENT => self.apply_manual_mode(ThermalMode::Silent),
            CMD_MODE_PERFORMANCE => self.apply_manual_mode(ThermalMode::Performance),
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

    fn toggle_auto_mode(&mut self) {
        let next = !self.auto_enabled;
        if let Err(e) = set_auto_mode_enabled(next) {
            log_activity(false, &format!("Auto settings error: {e}"));
            self.show_balloon("AcerLight Error", &e, true);
            return;
        }
        self.auto_enabled = next;
        if next {
            self.start_auto_monitor();
            log_activity(false, "Auto mode enabled (Normal <-> Performance).");
            self.show_balloon(
                "AcerLight",
                "Auto mode enabled (Normal <-> Performance).",
                false,
            );
        } else {
            self.stop_auto_monitor();
            log_activity(false, "Auto mode disabled.");
            self.show_balloon("AcerLight", "Auto mode disabled.", false);
        }
        self.update_tray_tip();
    }

    fn apply_manual_mode(&mut self, mode: ThermalMode) {
        if self.auto_enabled {
            self.stop_auto_monitor();
            self.auto_enabled = false;
            if let Err(e) = set_auto_mode_enabled(false) {
                log_activity(false, &format!("Failed to persist auto=off: {e}"));
            }
            self.update_tray_tip();
        }
        self.apply_mode(mode);
    }

    fn apply_mode(&mut self, mode: ThermalMode) {
        self.spawn_action_worker(move || {
            let _guard = hw_write_lock().lock();
            match set_thermal_mode(&WmiAcerBackend, mode, false) {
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
            }
        });
    }

    fn apply_charge(&mut self, limit: ChargeLimit) {
        self.spawn_action_worker(move || {
            let _guard = hw_write_lock().lock();
            match set_charge_limit(&WmiAcerBackend, limit, false) {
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
        self.stop_auto_monitor();
        self.remove_tray_icon();
        if !self.icon.is_null() {
            unsafe {
                DestroyIcon(self.icon);
            }
        }
    }
}

fn push_auto_ui_update(
    hwnd_raw: usize,
    generation: u64,
    snapshot: Option<TraySnapshot>,
    disabled_reason: Option<String>,
) {
    if let Ok(mut mb) = mailbox().lock() {
        mb.auto_update = Some(AutoUiUpdate {
            generation,
            snapshot,
            disabled_reason,
        });
    }
    notify_ui_drain(hwnd_raw);
}

fn apply_auto_mode_locked(active: &AtomicBool, target: ThermalMode) -> Option<Result<ThermalMode, String>> {
    let _guard = hw_write_lock().lock();
    if !active.load(Ordering::Acquire) {
        return None;
    }
    Some(set_thermal_mode(&WmiAcerBackend, target, false))
}

fn wait_interruptible(
    rx: &mpsc::Receiver<AutoSignal>,
    active: &AtomicBool,
    dur: Duration,
) -> bool {
    let deadline = std::time::Instant::now() + dur;
    while active.load(Ordering::Acquire) {
        let Some(rem) = deadline.checked_duration_since(std::time::Instant::now()) else {
            return true;
        };
        if rem.is_zero() {
            return true;
        }
        match rx.recv_timeout(rem) {
            Ok(AutoSignal::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => return false,
            Ok(AutoSignal::PowerChanged | AutoSignal::SystemResumed) => continue,
            Err(mpsc::RecvTimeoutError::Timeout) => return active.load(Ordering::Acquire),
        }
    }
    false
}

fn run_auto_worker(
    generation: u64,
    active: Arc<AtomicBool>,
    rx: mpsc::Receiver<AutoSignal>,
    hwnd_raw: usize,
) {
    let _com = ComGuard::init_mta();
    let config = AutoConfig::default();

    let mut probe = diagnose(&WmiAcerBackend);
    for _ in 0..3 {
        if probe.fan.is_writable_auto() {
            break;
        }
        if !wait_interruptible(&rx, &active, Duration::from_secs(2)) {
            return;
        }
        probe = diagnose(&WmiAcerBackend);
    }
    if !probe.fan.is_writable_auto() {
        let reason = format!(
            "Auto mode disabled: thermal control unavailable ({}).",
            probe.fan.summary()
        );
        log_activity(false, &reason);
        push_auto_ui_update(hwnd_raw, generation, None, Some(reason));
        return;
    }

    let mut cpu_sampler = CpuUsageSampler::new();
    let mut esif = EsifTelemetryReader::new();
    let _ = cpu_sampler.sample();
    let (init_pkg, init_temp) = esif.read();

    // Short 300ms warm-up window for an immediate initial CPU% reading.
    if !wait_interruptible(&rx, &active, Duration::from_millis(300)) {
        return;
    }
    let init_sample = TelemetrySample {
        ac_online: read_ac_online(),
        cpu_pct: cpu_sampler.sample(),
        pkg_power_w: init_pkg,
        tcpu_c: init_temp,
        esif_available: esif.is_connected(),
    };

    let current_hw = probe.fan.current_mode().unwrap_or(ThermalMode::Normal);
    let mut controller = AutoController::new(current_hw, config);
    let initial_target = controller.choose_initial_mode(&init_sample);

    let mut ac_lm_applied = false;
    match apply_auto_mode_locked(&active, initial_target) {
        Some(Ok(confirmed)) => {
            controller.sync_mode(confirmed);
            ac_lm_applied = init_sample.ac_online == Some(true);
            let sensor_tag = if init_sample.esif_available {
                "Intel IPF + CPU"
            } else {
                "CPU only"
            };
            log_activity(
                false,
                &format!(
                    "Auto started ({sensor_tag}) -> {confirmed} ({})",
                    init_sample.format_summary()
                ),
            );
            let snap = collect_snapshot_worker();
            push_auto_ui_update(hwnd_raw, generation, Some(snap), None);
        }
        Some(Err(e)) => {
            log_activity(false, &format!("Auto initial apply failed: {e}"));
        }
        None => return,
    }

    let poll = Duration::from_millis(config.poll_interval_ms);
    let mut consecutive_errors: u32 = 0;

    while active.load(Ordering::Acquire) {
        match rx.recv_timeout(poll) {
            Ok(AutoSignal::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(AutoSignal::SystemResumed) => {
                log_activity(false, "Auto: system resume detected; resetting telemetry and AC mapping.");
                cpu_sampler.reset();
                esif.reset();
                controller.reset_streaks();
                ac_lm_applied = false;
                if !wait_interruptible(&rx, &active, Duration::from_secs(2)) {
                    break;
                }
            }
            Ok(AutoSignal::PowerChanged) => {
                if read_ac_online() != Some(true) {
                    ac_lm_applied = false;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }

        if !active.load(Ordering::Acquire) {
            break;
        }

        let ac_online = read_ac_online();
        if ac_online != Some(true) {
            ac_lm_applied = false;
        }

        let cpu_pct = cpu_sampler.sample();
        let (pkg_power_w, tcpu_c) = esif.read();
        let sample = TelemetrySample {
            ac_online,
            cpu_pct,
            pkg_power_w,
            tcpu_c,
            esif_available: esif.is_connected(),
        };

        let decision = controller.evaluate(&sample);
        let desired = match decision {
            AutoDecision::SwitchTo { target, reason } => Some((target, reason)),
            AutoDecision::Stay if ac_online == Some(true) && !ac_lm_applied => {
                // AC just connected or system woke from sleep: re-apply current mode so
                // SFG16-71 Launch Manager fan mapping is active on AC.
                Some((
                    controller.active_mode(),
                    "AC/resume fan mapping sync".to_string(),
                ))
            }
            AutoDecision::Stay => None,
        };

        if let Some((target, reason)) = desired {
            let prev = controller.active_mode();
            match apply_auto_mode_locked(&active, target) {
                Some(Ok(confirmed)) => {
                    consecutive_errors = 0;
                    controller.sync_mode(confirmed);
                    if ac_online == Some(true) {
                        ac_lm_applied = true;
                    }
                    log_activity(false, &format!("Auto: {prev} -> {confirmed} [{reason}]"));
                    let snap = collect_snapshot_worker();
                    push_auto_ui_update(hwnd_raw, generation, Some(snap), None);
                }
                Some(Err(e)) => {
                    consecutive_errors = consecutive_errors.saturating_add(1);
                    if consecutive_errors == 1 || consecutive_errors.is_multiple_of(15) {
                        log_activity(
                            false,
                            &format!("Auto switch to {target} failed ({consecutive_errors}x): {e}"),
                        );
                    }
                }
                None => break,
            }
        }
    }
}

fn build_header_line(probe: &HardwareProbe, auto_enabled: bool) -> String {
    let mut parts = vec![probe.power.short_label()];
    if let Some(m) = probe.fan.current_mode() {
        if auto_enabled {
            parts.push(format!("Auto ({})", m.display_name()));
        } else {
            parts.push(m.display_name().to_string());
        }
    } else if auto_enabled {
        parts.push("Auto".to_string());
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
        if msg == app.config_sync_msg && app.config_sync_msg != 0 {
            app.reload_auto_setting();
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
            WM_POWERBROADCAST => {
                if app.auto_enabled {
                    match wparam {
                        PBT_APMPOWERSTATUSCHANGE => app.notify_auto(AutoSignal::PowerChanged),
                        PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => {
                            app.notify_auto(AutoSignal::SystemResumed);
                        }
                        _ => {}
                    }
                }
                return 1;
            }
            WM_DESTROY => {
                app.stop_auto_monitor();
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

pub fn run_tray(activate_msg: UINT, config_sync_msg: UINT) -> i32 {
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

    // Allow non-elevated desktop CLI/launcher broadcasts through UIPI.
    unsafe {
        if activate_msg != 0 {
            ChangeWindowMessageFilterEx(hwnd, activate_msg, MSGFLT_ALLOW, ptr::null_mut());
        }
        if config_sync_msg != 0 {
            ChangeWindowMessageFilterEx(hwnd, config_sync_msg, MSGFLT_ALLOW, ptr::null_mut());
        }
    }

    let mut app = Box::new(TrayApp::new(
        activate_msg,
        config_sync_msg,
        taskbar_created_msg,
    ));
    app.hwnd = hwnd;

    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&mut *app as *mut TrayApp) as isize);
    }

    app.auto_enabled = is_auto_mode_enabled();

    // Register tray icon immediately, then run initial read-only diagnosis off the UI thread.
    app.add_tray_icon();
    app.spawn_probe_async(None);
    if app.auto_enabled {
        app.start_auto_monitor();
        log_activity(false, "AcerLight tray started (Auto mode: Normal <-> Performance).");
    } else {
        log_activity(false, "AcerLight tray started (on-demand async WMI, zero polling).");
    }

    // Zero-polling directory watch on %LOCALAPPDATA%\AcerLight so cross-session CLI changes
    // (e.g. elevated SSH / scheduled task `auto on|off`) sync immediately into the tray.
    let dir_watch: HANDLE = settings_file_path()
        .parent()
        .and_then(|dir| {
            let _ = fs::create_dir_all(dir);
            let dir_w = to_wide(&dir.to_string_lossy());
            let h = unsafe {
                FindFirstChangeNotificationW(
                    dir_w.as_ptr(),
                    0,
                    FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE,
                )
            };
            if h.is_null() || h == INVALID_HANDLE_VALUE {
                None
            } else {
                Some(h)
            }
        })
        .unwrap_or(ptr::null_mut());

    let mut msg = MSG::default();
    unsafe {
        'msg_loop: loop {
            while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    break 'msg_loop;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if !dir_watch.is_null() {
                let handles = [dir_watch];
                let res = MsgWaitForMultipleObjects(
                    1,
                    handles.as_ptr(),
                    0,
                    INFINITE,
                    QS_ALLINPUT,
                );
                if res == WAIT_OBJECT_0 {
                    FindNextChangeNotification(dir_watch);
                    if !MENU_OPEN.load(Ordering::Acquire) {
                        app.sync_auto_setting_if_changed();
                    }
                }
            } else {
                MsgWaitForMultipleObjects(0, ptr::null(), 0, INFINITE, QS_ALLINPUT);
            }
        }
        if !dir_watch.is_null() {
            FindCloseChangeNotification(dir_watch);
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
    }

    0
}
