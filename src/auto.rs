use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use crate::hardware::ThermalMode;
use crate::win32::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILETIME, GetFileAttributesW, GetSystemPowerStatus,
    GetSystemTimes, HWND_BROADCAST, INVALID_FILE_ATTRIBUTES, MOVEFILE_REPLACE_EXISTING,
    MOVEFILE_WRITE_THROUGH, MoveFileExW, PostMessageW, RegisterWindowMessageW,
    SYSTEM_POWER_STATUS, to_wide,
};
use crate::wmi::{WmiConnection, WmiObject};

pub const CONFIG_SYNC_MSG_NAME: &str = "AcerLight.ReloadConfig";

const ESIF_CLASS: &str = "EsifDeviceInformation";
const ESIF_METHOD: &str = "EsifExecutePrimitive";
const ESIF_GET_TEMPERATURE: u16 = 14;
const ESIF_GET_RAPL_POWER: u16 = 35;
const ESIF_GET_RAPL_POWER_LIMIT: u16 = 38;
const ESIF_GET_PARTICIPANT_TYPE: u16 = 139;
const ESIF_INSTANCE_ALL: u16 = 255;
const ESIF_PTYP_PROCESSOR: u32 = 9;
const ESIF_INPUT_LEN: usize = 4096;
const ESIF_RETRY_BACKOFF: Duration = Duration::from_secs(30);

/// Tuning parameters for automatic `Normal <-> Performance` thermal switching.
///
/// Tuned from live SFG16-71 V1.14 measurements:
/// - `Normal + LM=1` idles at 0/0 RPM while retaining PL1=45W / PL2=64W for light bursts.
/// - `Performance + LM=1` idles at ~3,060/3,530 RPM, so we promote only on sustained load
///   on AC and wait for a calm + cooled window before returning to silent 0 RPM idle.
#[derive(Debug, Clone, Copy)]
pub struct AutoConfig {
    pub poll_interval_ms: u64,
    pub promote_cpu_pct: f32,
    pub promote_pkg_w: f32,
    pub promote_tcpu_c: f32,
    pub promote_ticks: u32,
    pub demote_cpu_pct: f32,
    pub demote_pkg_w: f32,
    pub demote_tcpu_c: f32,
    pub demote_ticks: u32,
}

impl Default for AutoConfig {
    fn default() -> Self {
        Self {
            poll_interval_ms: 2_000,
            promote_cpu_pct: 35.0,
            promote_pkg_w: 25.0,
            promote_tcpu_c: 78.0,
            promote_ticks: 2, // 4s sustained load
            demote_cpu_pct: 15.0,
            demote_pkg_w: 15.0,
            demote_tcpu_c: 60.0,
            demote_ticks: 8, // 16s calm + cool
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct TelemetrySample {
    pub ac_online: Option<bool>,
    pub cpu_pct: Option<f32>,
    pub pkg_power_w: Option<f32>,
    pub tcpu_c: Option<f32>,
    pub esif_available: bool,
}

impl TelemetrySample {
    pub fn format_summary(&self) -> String {
        let mut parts = Vec::new();
        if let Some(cpu) = self.cpu_pct {
            parts.push(format!("CPU {cpu:.0}%"));
        }
        if let Some(w) = self.pkg_power_w {
            parts.push(format!("{w:.1}W"));
        }
        if let Some(t) = self.tcpu_c {
            parts.push(format!("{t:.0}C"));
        }
        if parts.is_empty() {
            "no telemetry".to_string()
        } else {
            parts.join(", ")
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutoDecision {
    Stay,
    SwitchTo { target: ThermalMode, reason: String },
}

pub struct AutoController {
    config: AutoConfig,
    active_mode: ThermalMode,
    promote_streak: u32,
    demote_streak: u32,
}

impl AutoController {
    pub fn new(initial_mode: ThermalMode, config: AutoConfig) -> Self {
        Self {
            config,
            active_mode: initial_mode,
            promote_streak: 0,
            demote_streak: 0,
        }
    }

    pub fn active_mode(&self) -> ThermalMode {
        self.active_mode
    }

    pub fn sync_mode(&mut self, mode: ThermalMode) {
        self.active_mode = mode;
        self.promote_streak = 0;
        self.demote_streak = 0;
    }

    pub fn reset_streaks(&mut self) {
        self.promote_streak = 0;
        self.demote_streak = 0;
    }

    /// Chooses the immediate starting mode when Auto is enabled (or tray starts).
    /// Drops idle machines straight to `Normal` (0 RPM) instead of waiting for demote hysteresis.
    pub fn choose_initial_mode(&self, sample: &TelemetrySample) -> ThermalMode {
        if sample.ac_online == Some(true) && self.should_promote(sample) {
            ThermalMode::Performance
        } else {
            ThermalMode::Normal
        }
    }

    pub fn should_promote(&self, sample: &TelemetrySample) -> bool {
        let cpu_high = sample
            .cpu_pct
            .is_some_and(|c| c >= self.config.promote_cpu_pct);
        let power_high = sample
            .pkg_power_w
            .is_some_and(|w| w >= self.config.promote_pkg_w);
        let temp_high = sample
            .tcpu_c
            .is_some_and(|t| t >= self.config.promote_tcpu_c);
        cpu_high || power_high || temp_high
    }

    pub fn is_calm(&self, sample: &TelemetrySample) -> bool {
        // Require at least one live load signal so missing sensors never falsely demote.
        if sample.cpu_pct.is_none() && sample.pkg_power_w.is_none() {
            return false;
        }
        let cpu_calm = sample
            .cpu_pct
            .is_none_or(|c| c <= self.config.demote_cpu_pct);
        let power_calm = sample
            .pkg_power_w
            .is_none_or(|w| w <= self.config.demote_pkg_w);
        let temp_calm = sample
            .tcpu_c
            .is_none_or(|t| t <= self.config.demote_tcpu_c);
        cpu_calm && power_calm && temp_calm
    }

    pub fn evaluate(&mut self, sample: &TelemetrySample) -> AutoDecision {
        match self.active_mode {
            ThermalMode::Performance => {
                self.promote_streak = 0;
                if sample.ac_online == Some(false) {
                    self.demote_streak = 0;
                    return AutoDecision::SwitchTo {
                        target: ThermalMode::Normal,
                        reason: "AC disconnected".to_string(),
                    };
                }
                if self.is_calm(sample) {
                    self.demote_streak = self.demote_streak.saturating_add(1);
                    if self.demote_streak >= self.config.demote_ticks {
                        self.demote_streak = 0;
                        return AutoDecision::SwitchTo {
                            target: ThermalMode::Normal,
                            reason: format!("idle/cool ({})", sample.format_summary()),
                        };
                    }
                } else {
                    self.demote_streak = 0;
                }
                AutoDecision::Stay
            }
            ThermalMode::Normal | ThermalMode::Silent => {
                self.demote_streak = 0;
                if sample.ac_online == Some(true) && self.should_promote(sample) {
                    self.promote_streak = self.promote_streak.saturating_add(1);
                    if self.promote_streak >= self.config.promote_ticks {
                        self.promote_streak = 0;
                        return AutoDecision::SwitchTo {
                            target: ThermalMode::Performance,
                            reason: format!("sustained load ({})", sample.format_summary()),
                        };
                    }
                    return AutoDecision::Stay;
                }
                self.promote_streak = 0;
                if self.active_mode == ThermalMode::Silent {
                    return AutoDecision::SwitchTo {
                        target: ThermalMode::Normal,
                        reason: "Auto baseline".to_string(),
                    };
                }
                AutoDecision::Stay
            }
        }
    }
}

// ---- Settings persistence (%LOCALAPPDATA%\AcerLight\settings.ini) ----

pub fn settings_file_path() -> PathBuf {
    let base = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir);
    base.join("AcerLight").join("settings.ini")
}

pub fn parse_auto_setting(text: &str) -> bool {
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some((key, val)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("auto_mode")
        {
            return matches!(
                val.trim().to_ascii_lowercase().as_str(),
                "normal-performance" | "normal-perf" | "on" | "true" | "1" | "auto"
            );
        }
    }
    false
}

pub fn is_auto_mode_enabled() -> bool {
    let path = settings_file_path();
    fs::read_to_string(&path)
        .map(|text| parse_auto_setting(&text))
        .unwrap_or(false)
}

fn is_reparse_point(path: &Path) -> bool {
    let w = to_wide(&path.to_string_lossy());
    let attrs = unsafe { GetFileAttributesW(w.as_ptr()) };
    attrs != INVALID_FILE_ATTRIBUTES && (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0
}

pub fn set_auto_mode_enabled(enabled: bool) -> Result<(), String> {
    let path = settings_file_path();
    let Some(dir) = path.parent() else {
        return Err("Cannot determine AcerLight settings directory.".to_string());
    };
    fs::create_dir_all(dir)
        .map_err(|e| format!("Failed to create settings directory {}: {e}", dir.display()))?;
    if is_reparse_point(dir) || is_reparse_point(&path) {
        return Err("Refusing to write settings through a reparse point.".to_string());
    }

    let content = if enabled {
        "auto_mode=normal-performance\r\n"
    } else {
        "auto_mode=off\r\n"
    };
    let tmp = dir.join("settings.ini.tmp");
    if is_reparse_point(&tmp) {
        return Err("Refusing to write temporary settings through a reparse point.".to_string());
    }
    fs::write(&tmp, content)
        .map_err(|e| format!("Failed to write {}: {e}", tmp.display()))?;

    let src_w = to_wide(&tmp.to_string_lossy());
    let dst_w = to_wide(&path.to_string_lossy());
    let ok = unsafe {
        MoveFileExW(
            src_w.as_ptr(),
            dst_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        let _ = fs::remove_file(&tmp);
        return Err(format!(
            "Failed to commit settings file {}.",
            path.display()
        ));
    }
    Ok(())
}

pub fn broadcast_config_changed() {
    let name_w = to_wide(CONFIG_SYNC_MSG_NAME);
    let msg = unsafe { RegisterWindowMessageW(name_w.as_ptr()) };
    if msg != 0 {
        unsafe {
            PostMessageW(HWND_BROADCAST, msg, 0, 0);
        }
    }
}

// ---- Win32 CPU utilization & AC status ----

pub fn read_ac_online() -> Option<bool> {
    let mut sps = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut sps) } == 0 {
        return None;
    }
    match sps.ACLineStatus {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

pub fn compute_cpu_percent(prev: (u64, u64, u64), cur: (u64, u64, u64)) -> Option<f32> {
    let d_idle = cur.0.wrapping_sub(prev.0);
    let d_kernel = cur.1.wrapping_sub(prev.1);
    let d_user = cur.2.wrapping_sub(prev.2);
    // Win32 GetSystemTimes kernel time includes idle time.
    let d_total = d_kernel.saturating_add(d_user);
    if d_total == 0 {
        return None;
    }
    let d_busy = d_total.saturating_sub(d_idle);
    let pct = ((d_busy as f64) / (d_total as f64) * 100.0).clamp(0.0, 100.0);
    Some(pct as f32)
}

#[derive(Default)]
pub struct CpuUsageSampler {
    prev: Option<((u64, u64, u64), Instant)>,
}

impl CpuUsageSampler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.prev = None;
    }

    fn read_raw_times() -> Option<(u64, u64, u64)> {
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
            return None;
        }
        Some((idle.to_u64(), kernel.to_u64(), user.to_u64()))
    }

    pub fn sample(&mut self) -> Option<f32> {
        let cur = Self::read_raw_times()?;
        let now = Instant::now();
        let out = match self.prev {
            Some((prev_times, prev_at)) if now.saturating_duration_since(prev_at) <= Duration::from_secs(15) => {
                compute_cpu_percent(prev_times, cur)
            }
            _ => None,
        };
        self.prev = Some((cur, now));
        out
    }
}

// ---- Driverless Intel IPF/DPTF WMI telemetry (root\WMI:EsifDeviceInformation) ----

pub fn decode_esif_temp_dk(raw: u32) -> Option<f32> {
    // Tenths of Kelvin (e.g., 3082 -> 35.0 C); accept 0 C .. 150 C.
    if (2732..=4232).contains(&raw) {
        Some(((raw as f32) - 2732.0) / 10.0)
    } else {
        None
    }
}

pub fn decode_esif_power_mw(raw: u32) -> Option<f32> {
    // Package power in milliwatts; bound to 0..300 W.
    if raw <= 300_000 {
        Some((raw as f32) / 1000.0)
    } else {
        None
    }
}

struct EsifBinding {
    conn: WmiConnection,
    class_def: WmiObject,
    tcpu_relpath: String,
}

pub struct EsifTelemetryReader {
    binding: Option<EsifBinding>,
    zero_input: Vec<u8>,
    last_attempt: Option<Instant>,
}

impl EsifTelemetryReader {
    pub fn new() -> Self {
        Self {
            binding: None,
            zero_input: vec![0u8; ESIF_INPUT_LEN],
            last_attempt: None,
        }
    }

    pub fn reset(&mut self) {
        self.binding = None;
        self.last_attempt = None;
    }

    pub fn is_connected(&self) -> bool {
        self.binding.is_some()
    }

    fn exec_get_u32(
        conn: &WmiConnection,
        class_def: &WmiObject,
        relpath: &str,
        zero_input: &[u8],
        method_id: u16,
        instance_id: u16,
    ) -> Option<u32> {
        let out = conn
            .exec_method_on_relpath(class_def, relpath, ESIF_METHOD, |params| {
                params.put_u16("methodId", method_id)?;
                params.put_u16("instanceId", instance_id)?;
                params.put_u8_slice("inputData", zero_input)?;
                Ok(())
            })
            .ok()??;
        let rc = out.get_u64("returnCode").ok()??;
        if rc != 0 {
            return None;
        }
        let embedded = out.get_embedded_object("outputData").ok()??;
        let data = embedded.get_u8_vec("data").ok()??;
        if data.len() < 4 {
            return None;
        }
        Some(u32::from_le_bytes([data[0], data[1], data[2], data[3]]))
    }

    fn ensure_connected(&mut self) -> bool {
        if self.binding.is_some() {
            return true;
        }
        if let Some(prev) = self.last_attempt
            && prev.elapsed() < ESIF_RETRY_BACKOFF
        {
            return false;
        }
        self.last_attempt = Some(Instant::now());

        let Ok(conn) = WmiConnection::connect(r"root\WMI") else {
            return false;
        };
        let Ok(class_def) = conn.get_object(ESIF_CLASS) else {
            return false;
        };
        let Ok(instances) = conn.query_all(&format!("SELECT * FROM {ESIF_CLASS}"), 32) else {
            return false;
        };

        let mut candidates: Vec<(bool, String)> = Vec::new();
        for inst in instances {
            let Ok(Some(relpath)) = inst.get_string("__RELPATH") else {
                continue;
            };
            let name = inst
                .get_string("InstanceName")
                .ok()
                .flatten()
                .unwrap_or_default();
            let is_intel_pci = name.to_ascii_uppercase().contains("VEN_8086");
            candidates.push((is_intel_pci, relpath));
        }
        // Check Intel PCI package participants first.
        candidates.sort_by_key(|(is_intel, _)| !*is_intel);

        let mut fallback_relpath: Option<String> = None;
        for (_, relpath) in candidates {
            let pwr_ok = Self::exec_get_u32(
                &conn,
                &class_def,
                &relpath,
                &self.zero_input,
                ESIF_GET_RAPL_POWER,
                ESIF_INSTANCE_ALL,
            )
            .and_then(decode_esif_power_mw)
            .is_some();
            let temp_ok = Self::exec_get_u32(
                &conn,
                &class_def,
                &relpath,
                &self.zero_input,
                ESIF_GET_TEMPERATURE,
                ESIF_INSTANCE_ALL,
            )
            .and_then(decode_esif_temp_dk)
            .is_some();
            if !(pwr_ok && temp_ok) {
                continue;
            }

            // Distinguish whole CPU package domain (TCPU.D0: PTYP==9 or PL1>0)
            // from IA-only (D1) or iGPU-only (D2) sub-domains.
            let ptyp = Self::exec_get_u32(
                &conn,
                &class_def,
                &relpath,
                &self.zero_input,
                ESIF_GET_PARTICIPANT_TYPE,
                ESIF_INSTANCE_ALL,
            );
            let pl1 = Self::exec_get_u32(
                &conn,
                &class_def,
                &relpath,
                &self.zero_input,
                ESIF_GET_RAPL_POWER_LIMIT,
                0,
            );
            if ptyp == Some(ESIF_PTYP_PROCESSOR) || pl1.is_some_and(|v| v > 0) {
                self.binding = Some(EsifBinding {
                    conn,
                    class_def,
                    tcpu_relpath: relpath,
                });
                return true;
            }
            if fallback_relpath.is_none() {
                fallback_relpath = Some(relpath);
            }
        }

        if let Some(relpath) = fallback_relpath {
            self.binding = Some(EsifBinding {
                conn,
                class_def,
                tcpu_relpath: relpath,
            });
            return true;
        }
        false
    }

    /// Reads `(pkg_power_w, tcpu_c)` from the cached Intel IPF package participant.
    pub fn read(&mut self) -> (Option<f32>, Option<f32>) {
        if !self.ensure_connected() {
            return (None, None);
        }
        let Some(ref binding) = self.binding else {
            return (None, None);
        };
        let pwr = Self::exec_get_u32(
            &binding.conn,
            &binding.class_def,
            &binding.tcpu_relpath,
            &self.zero_input,
            ESIF_GET_RAPL_POWER,
            ESIF_INSTANCE_ALL,
        )
        .and_then(decode_esif_power_mw);
        let temp = Self::exec_get_u32(
            &binding.conn,
            &binding.class_def,
            &binding.tcpu_relpath,
            &self.zero_input,
            ESIF_GET_TEMPERATURE,
            ESIF_INSTANCE_ALL,
        )
        .and_then(decode_esif_temp_dk);

        if pwr.is_none() && temp.is_none() {
            // Re-discover after backoff if WMI/IPF restarted.
            self.binding = None;
        }
        (pwr, temp)
    }
}

/// Takes a quick one-shot telemetry reading (250ms CPU window + Intel IPF WMI + AC power).
/// Requires COM initialized on the calling thread for ESIF reads.
pub fn read_oneshot_telemetry() -> TelemetrySample {
    let mut cpu_sampler = CpuUsageSampler::new();
    let _ = cpu_sampler.sample();
    let mut esif = EsifTelemetryReader::new();
    let (pkg_power_w, tcpu_c) = esif.read();
    let esif_available = esif.is_connected();
    thread::sleep(Duration::from_millis(250));
    let cpu_pct = cpu_sampler.sample();
    TelemetrySample {
        ac_online: read_ac_online(),
        cpu_pct,
        pkg_power_w,
        tcpu_c,
        esif_available,
    }
}
