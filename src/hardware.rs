use std::fmt;
use std::thread;
use std::time::Duration;

use crate::win32::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use crate::wmi::{WmiConnection, WmiError};

pub const APGE_READ_INPUT: u32 = 0x0000_0007;
pub const APGE_WRITE_NORMAL: u64 = 0x0000_0007;
pub const APGE_WRITE_SILENT: u64 = 0x0002_0007;
pub const APGE_WRITE_PERFORMANCE: u64 = 0x0003_0007;

pub const APGE_READ_NORMAL: u64 = 0x0006_0000;
pub const APGE_READ_SILENT: u64 = 0x0006_0200;
pub const APGE_READ_PERFORMANCE: u64 = 0x0006_0300;

// WMID3 SetFunction(1), as in AcerQAAgent::SetLaunchManager and Linux
// acer-wmi.c. LE: function 01, device defaults FF FF FF FF (unchanged),
// app status, mask 01 (only Launch Manager), reserved 00. NOT a mode ID.
const APGE_LAUNCH_MANAGER_ON: u64 = 0x0001_01FF_FFFF_FF01;
const APGE_LAUNCH_MANAGER_OFF: u64 = 0x0001_00FF_FFFF_FF01;

/// Models where `APGeAction` and `BatteryControl` have been directly verified on hardware.
const VERIFIED_MODELS: &[&str] = &["SFG16-71"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThermalMode {
    Normal,
    Silent,
    Performance,
}

impl ThermalMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Silent => "silent",
            Self::Performance => "performance",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Silent => "Silent",
            Self::Performance => "Performance",
        }
    }

    pub fn write_input(self) -> u64 {
        match self {
            Self::Normal => APGE_WRITE_NORMAL,
            Self::Silent => APGE_WRITE_SILENT,
            Self::Performance => APGE_WRITE_PERFORMANCE,
        }
    }

    pub fn expected_readback(self) -> u64 {
        match self {
            Self::Normal => APGE_READ_NORMAL,
            Self::Silent => APGE_READ_SILENT,
            Self::Performance => APGE_READ_PERFORMANCE,
        }
    }

    pub fn from_readback(raw: u64) -> Option<Self> {
        match raw {
            APGE_READ_NORMAL => Some(Self::Normal),
            APGE_READ_SILENT => Some(Self::Silent),
            APGE_READ_PERFORMANCE => Some(Self::Performance),
            _ => None,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "normal" | "balanced" => Some(Self::Normal),
            "silent" | "quiet" => Some(Self::Silent),
            "performance" | "perf" => Some(Self::Performance),
            _ => None,
        }
    }
}

impl fmt::Display for ThermalMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargeLimit {
    Limit80,
    Full100,
}

impl ChargeLimit {
    pub fn percent(self) -> u8 {
        match self {
            Self::Limit80 => 80,
            Self::Full100 => 100,
        }
    }

    pub fn wmi_status_byte(self) -> u8 {
        match self {
            Self::Limit80 => 1,
            Self::Full100 => 0,
        }
    }

    pub fn from_wmi_byte(b: u8) -> Option<Self> {
        match b {
            0 => Some(Self::Full100),
            1 => Some(Self::Limit80),
            _ => None,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().trim_end_matches('%') {
            "80" => Some(Self::Limit80),
            "100" => Some(Self::Full100),
            _ => None,
        }
    }
}

impl fmt::Display for ChargeLimit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}%", self.percent())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemIdentity {
    pub manufacturer: String,
    pub model: String,
    pub bios_version: String,
}

impl SystemIdentity {
    pub fn is_acer(&self) -> bool {
        self.manufacturer.to_ascii_lowercase().contains("acer")
    }

    pub fn is_verified_model(&self) -> bool {
        if !self.is_acer() {
            return false;
        }
        let upper = self.model.to_ascii_uppercase();
        VERIFIED_MODELS.iter().any(|m| upper.contains(m))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerSnapshot {
    pub ac_online: Option<bool>,
    pub battery_percent: Option<u8>,
    pub has_battery: bool,
}

impl PowerSnapshot {
    pub fn read_live() -> Self {
        let mut sps = SYSTEM_POWER_STATUS::default();
        let ok = unsafe { GetSystemPowerStatus(&mut sps) };
        if ok == 0 {
            return Self {
                ac_online: None,
                battery_percent: None,
                has_battery: false,
            };
        }
        let ac_online = match sps.ACLineStatus {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        };
        let no_battery = (sps.BatteryFlag & 128) != 0 || sps.BatteryLifePercent == 255;
        let battery_percent = if no_battery {
            None
        } else {
            Some(sps.BatteryLifePercent.min(100))
        };
        Self {
            ac_online,
            battery_percent,
            has_battery: !no_battery,
        }
    }

    pub fn short_label(&self) -> String {
        let power = match self.ac_online {
            Some(true) => "AC",
            Some(false) => "Battery",
            None => "Power",
        };
        match self.battery_percent {
            Some(pct) => format!("{power} {pct}%"),
            None => power.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FanCapability {
    /// Read-only `APGeAction.GetFunction(7)` matched `0x60000 / 0x60200 / 0x60300`.
    Supported {
        mode: ThermalMode,
        raw: u64,
        verified_model: bool,
    },
    /// `APGeAction.GetFunction(7)` returned a `0x0006_XX00` signature with an unrecognized mode nibble.
    UnrecognizedSignature { raw: u64 },
    /// `APGeAction` responded with a non-matching raw value or failed.
    Unsupported { raw: Option<u64>, reason: String },
    /// `root\WMI` denied access (`0x80041003` — requires Administrator privileges).
    AccessDenied,
    /// `APGeAction` class or instance does not exist on this system.
    NotPresent,
}

impl FanCapability {
    pub fn is_writable_auto(&self) -> bool {
        matches!(self, Self::Supported { .. })
    }

    pub fn current_mode(&self) -> Option<ThermalMode> {
        match self {
            Self::Supported { mode, .. } => Some(*mode),
            _ => None,
        }
    }

    pub fn short_status(&self) -> &'static str {
        match self {
            Self::Supported { .. } => "Ready",
            Self::UnrecognizedSignature { .. } => "Read-only",
            Self::Unsupported { .. } => "Unsupported",
            Self::AccessDenied => "Admin required",
            Self::NotPresent => "Unavailable",
        }
    }

    pub fn summary(&self) -> String {
        match self {
            Self::Supported {
                mode,
                raw,
                verified_model,
            } => {
                let tag = if *verified_model {
                    "verified"
                } else {
                    "auto-detected"
                };
                format!("{mode} (0x{raw:08X}, {tag})")
            }
            Self::UnrecognizedSignature { raw } => {
                format!("Read-only: unknown 0x0006_XX00 state (0x{raw:08X})")
            }
            Self::Unsupported { raw: Some(r), reason } => {
                format!("Unsupported (raw 0x{r:08X}: {reason})")
            }
            Self::Unsupported { raw: None, reason } => format!("Unsupported ({reason})"),
            Self::AccessDenied => "Access denied (run as Administrator)".to_string(),
            Self::NotPresent => "Not present".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChargeCapability {
    Supported { limit: ChargeLimit, raw_byte: u8 },
    Unsupported { reason: String },
    AccessDenied,
    NotPresent,
}

impl ChargeCapability {
    pub fn is_writable_auto(&self) -> bool {
        matches!(self, Self::Supported { .. })
    }

    pub fn current_limit(&self) -> Option<ChargeLimit> {
        match self {
            Self::Supported { limit, .. } => Some(*limit),
            _ => None,
        }
    }

    pub fn short_status(&self) -> &'static str {
        match self {
            Self::Supported { .. } => "Ready",
            Self::Unsupported { .. } => "Unsupported",
            Self::AccessDenied => "Admin required",
            Self::NotPresent => "Unavailable",
        }
    }

    pub fn summary(&self) -> String {
        match self {
            Self::Supported { limit, raw_byte } => {
                format!("{limit} (raw={raw_byte}, supported)")
            }
            Self::Unsupported { reason } => format!("Unsupported ({reason})"),
            Self::AccessDenied => "Access denied (run as Administrator)".to_string(),
            Self::NotPresent => "Not present".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct HardwareProbe {
    pub identity: SystemIdentity,
    pub power: PowerSnapshot,
    pub fan: FanCapability,
    pub charge: ChargeCapability,
    pub has_gaming_function: bool,
    pub has_generic_method: bool,
}

impl HardwareProbe {
    // A matching mode signature alone does not qualify a machine for function 1.
    pub fn supports_launch_manager_fix(&self) -> bool {
        self.identity.manufacturer.eq_ignore_ascii_case("Acer")
            && self.identity.model.eq_ignore_ascii_case("Swift SFG16-71")
            && self.identity.bios_version.eq_ignore_ascii_case("V1.14")
            && self.fan.is_writable_auto()
    }
}

#[derive(Debug, Clone)]
pub struct SelfTestReport {
    pub original_raw: u64,
    pub tested_mode: ThermalMode,
    pub write_ok: bool,
    pub readback_raw: Option<u64>,
    pub readback_matched: bool,
    pub restored_raw: Option<u64>,
    pub restored_ok: bool,
    pub notes: Vec<String>,
}

/// Abstract hardware backend so all safety logic, self-diagnosis, readback verification,
/// and CLI/tray behavior are 100% unit-testable without Acer hardware.
pub trait AcerBackend {
    fn read_identity(&self) -> Result<SystemIdentity, String>;
    fn read_power(&self) -> PowerSnapshot;
    fn wmi_class_present(&self, class_name: &str) -> bool;
    fn read_apge_raw(&self) -> Result<u64, BackendError>;
    fn write_apge_raw(&self, input: u64) -> Result<u64, BackendError>;
    fn qa_agent_active(&self) -> Result<bool, String>;
    fn read_battery_health_byte(&self) -> Result<u8, BackendError>;
    fn write_battery_health_byte(&self, status: u8) -> Result<(), BackendError>;

    fn sleep_ms(&self, ms: u64) {
        thread::sleep(Duration::from_millis(ms));
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendError {
    AccessDenied(String),
    NotPresent(String),
    Other(String),
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AccessDenied(s) | Self::NotPresent(s) | Self::Other(s) => f.write_str(s),
        }
    }
}

pub fn diagnose(backend: &dyn AcerBackend) -> HardwareProbe {
    let identity = backend.read_identity().unwrap_or_else(|_| SystemIdentity {
        manufacturer: "Unknown".to_string(),
        model: "Unknown".to_string(),
        bios_version: "Unknown".to_string(),
    });
    let power = backend.read_power();

    let fan = match backend.read_apge_raw() {
        Ok(raw) => {
            if let Some(mode) = ThermalMode::from_readback(raw) {
                FanCapability::Supported {
                    mode,
                    raw,
                    verified_model: identity.is_verified_model(),
                }
            } else if (raw & !0xFF00_u64) == APGE_READ_NORMAL {
                FanCapability::UnrecognizedSignature { raw }
            } else {
                FanCapability::Unsupported {
                    raw: Some(raw),
                    reason: "APGeAction.GetFunction(7) did not return a known 0x0006_0X00 thermal signature".to_string(),
                }
            }
        }
        Err(BackendError::AccessDenied(_)) => FanCapability::AccessDenied,
        Err(BackendError::NotPresent(_)) => FanCapability::NotPresent,
        Err(BackendError::Other(msg)) => FanCapability::Unsupported {
            raw: None,
            reason: msg,
        },
    };

    let charge = match backend.read_battery_health_byte() {
        Ok(b) => {
            if let Some(limit) = ChargeLimit::from_wmi_byte(b) {
                ChargeCapability::Supported { limit, raw_byte: b }
            } else {
                ChargeCapability::Unsupported {
                    reason: format!("Unexpected BatteryControl status byte: {b}"),
                }
            }
        }
        Err(BackendError::AccessDenied(_)) => ChargeCapability::AccessDenied,
        Err(BackendError::NotPresent(_)) => ChargeCapability::NotPresent,
        Err(BackendError::Other(msg)) => ChargeCapability::Unsupported { reason: msg },
    };

    let has_gaming_function = backend.wmi_class_present("AcerGamingFunction");
    let has_generic_method = backend.wmi_class_present("AcerGenericMethod");

    HardwareProbe {
        identity,
        power,
        fan,
        charge,
        has_gaming_function,
        has_generic_method,
    }
}

pub fn set_thermal_mode(
    backend: &dyn AcerBackend,
    mode: ThermalMode,
    force: bool,
) -> Result<ThermalMode, String> {
    let probe = diagnose(backend);
    if !force && !probe.fan.is_writable_auto() {
        return Err(format!(
            "Thermal mode control is disabled on this machine ({}). Run `AcerLight probe` for details.",
            probe.fan.summary()
        ));
    }

    let out = backend
        .write_apge_raw(mode.write_input())
        .map_err(|e| format!("APGeAction.SetFunction failed: {e}"))?;
    if out != 0 {
        return Err(format!(
            "Firmware rejected thermal mode change (uiOutput=0x{out:X})."
        ));
    }

    verify_mode(backend, mode)?;

    // Mode readback and Intel policy can be correct while the EC uses the
    // wrong fan table. See docs/THERMAL_MODE_VERIFICATION.ko.md. Register
    // only after a successful explicit write, including same-mode requests.
    if probe.supports_launch_manager_fix() && probe.power.ac_online == Some(true) {
        set_launch_manager(backend, true)
            .map_err(|e| format!("{mode} was set, but fan mapping was not confirmed: {e}"))?;
        verify_mode(backend, mode)?;
    }
    Ok(mode)
}

fn verify_mode(backend: &dyn AcerBackend, mode: ThermalMode) -> Result<(), String> {
    backend.sleep_ms(150);

    let readback = backend
        .read_apge_raw()
        .map_err(|e| format!("Failed to verify thermal mode after write: {e}"))?;
    if readback != mode.expected_readback() {
        return Err(format!(
            "Thermal mode readback mismatch: expected 0x{:08X} ({mode}), got 0x{readback:08X}.",
            mode.expected_readback()
        ));
    }

    Ok(())
}

fn set_launch_manager(backend: &dyn AcerBackend, active: bool) -> Result<(), String> {
    let input = if active {
        APGE_LAUNCH_MANAGER_ON
    } else {
        APGE_LAUNCH_MANAGER_OFF
    };
    let rc = backend
        .write_apge_raw(input)
        .map_err(|e| format!("Launch Manager SetFunction failed: {e}"))?;
    if rc != 0 {
        return Err(format!("Firmware rejected Launch Manager (uiOutput=0x{rc:X})."));
    }
    Ok(())
}

/// Explicitly relinquish the firmware flag; do not change the thermal selector.
pub fn release_fan_mapping(backend: &dyn AcerBackend) -> Result<(), String> {
    let probe = diagnose(backend);
    if !probe.supports_launch_manager_fix() {
        return Err("Fan mapping release requires Swift SFG16-71 V1.14 and a known mode.".into());
    }
    if backend.qa_agent_active()? {
        return Err("AcerQAAgentSvis is active; leave Launch Manager to Acer.".into());
    }
    let mode = probe.fan.current_mode().ok_or("Unknown thermal mode.")?;
    set_launch_manager(backend, false)?;
    verify_mode(backend, mode)
}

pub fn set_charge_limit(
    backend: &dyn AcerBackend,
    limit: ChargeLimit,
    force: bool,
) -> Result<ChargeLimit, String> {
    if !force {
        let probe = diagnose(backend);
        if !probe.charge.is_writable_auto() {
            return Err(format!(
                "Battery charge limit control is unavailable on this machine ({}).",
                probe.charge.summary()
            ));
        }
    }

    backend
        .write_battery_health_byte(limit.wmi_status_byte())
        .map_err(|e| format!("BatteryControl.SetBatteryHealthControl failed: {e}"))?;

    backend.sleep_ms(250);

    let readback_byte = backend
        .read_battery_health_byte()
        .map_err(|e| format!("Failed to verify battery charge limit after write: {e}"))?;
    let confirmed = ChargeLimit::from_wmi_byte(readback_byte).ok_or_else(|| {
        format!("Unexpected BatteryControl readback byte after write: {readback_byte}")
    })?;
    if confirmed != limit {
        return Err(format!(
            "Battery charge limit did not stick: requested {limit}, read back {confirmed}."
        ));
    }

    Ok(confirmed)
}

/// Opt-in Tier-2 non-destructive round-trip test for `APGeAction`:
/// saves current raw state -> writes alternate mode -> verifies readback -> restores original mode.
pub fn self_test_fan_roundtrip(backend: &dyn AcerBackend) -> Result<SelfTestReport, String> {
    let original_raw = backend
        .read_apge_raw()
        .map_err(|e| format!("Cannot read baseline APGeAction.GetFunction(7): {e}"))?;

    // An accepted but unadvertised selector (e.g. 0x01) need not restore the
    // Intel policy. Only test from a mode we can restore on both paths.
    let original_mode = ThermalMode::from_readback(original_raw).ok_or_else(|| {
        format!("Cannot safely restore APGeAction state 0x{original_raw:08X}; no test write made.")
    })?;
    let tested_mode = match original_mode {
        ThermalMode::Silent => ThermalMode::Normal,
        _ => ThermalMode::Silent,
    };

    let mut notes = Vec::new();
    let write_res = backend.write_apge_raw(tested_mode.write_input());
    let (write_ok, readback_raw, readback_matched) = match write_res {
        Ok(0) => {
            backend.sleep_ms(150);
            match backend.read_apge_raw() {
                Ok(rb) => {
                    let matched = rb == tested_mode.expected_readback();
                    if matched {
                        notes.push(format!(
                            "Write {tested_mode} (0x{:08X}) -> verified readback 0x{rb:08X}.",
                            tested_mode.write_input()
                        ));
                    } else {
                        notes.push(format!(
                            "Write {tested_mode} accepted (uiOutput=0), but readback was 0x{rb:08X} instead of 0x{:08X}.",
                            tested_mode.expected_readback()
                        ));
                    }
                    (true, Some(rb), matched)
                }
                Err(e) => {
                    notes.push(format!("Readback after write failed: {e}"));
                    (true, None, false)
                }
            }
        }
        Ok(nonzero) => {
            notes.push(format!(
                "Firmware returned non-zero uiOutput=0x{nonzero:X} for {tested_mode}."
            ));
            (false, None, false)
        }
        Err(e) => {
            notes.push(format!("SetFunction failed: {e}"));
            (false, None, false)
        }
    };

    let restore_input = original_mode.write_input();

    let (restored_raw, restored_ok) = match backend.write_apge_raw(restore_input) {
        Ok(0) => {
            backend.sleep_ms(150);
            match backend.read_apge_raw() {
                Ok(rb) => {
                    let ok = rb == original_raw;
                    notes.push(format!(
                        "Restored state with 0x{restore_input:08X} -> readback 0x{rb:08X}."
                    ));
                    (Some(rb), ok)
                }
                Err(e) => {
                    notes.push(format!("Restore readback failed: {e}"));
                    (None, false)
                }
            }
        }
        Ok(nz) => {
            notes.push(format!("Restore write returned uiOutput=0x{nz:X}."));
            (None, false)
        }
        Err(e) => {
            notes.push(format!("Restore write failed: {e}"));
            (None, false)
        }
    };

    Ok(SelfTestReport {
        original_raw,
        tested_mode,
        write_ok,
        readback_raw,
        readback_matched,
        restored_raw,
        restored_ok,
        notes,
    })
}

/// Real Windows COM/WMI hardware backend (zero external crates).
pub struct WmiAcerBackend;

impl WmiAcerBackend {
    fn map_wmi_err(err: WmiError) -> BackendError {
        if err.is_access_denied() {
            BackendError::AccessDenied(err.to_string())
        } else if err.is_not_found() {
            BackendError::NotPresent(err.to_string())
        } else {
            BackendError::Other(err.to_string())
        }
    }
}

impl AcerBackend for WmiAcerBackend {
    fn qa_agent_active(&self) -> Result<bool, String> {
        WmiConnection::connect(r"\\.\root\CIMV2")
            .and_then(|conn| {
                conn.query_first(
                    "SELECT Name FROM Win32_Service WHERE Name='AcerQAAgentSvis' AND State <> 'Stopped'",
                )
            })
            .map(|row| row.is_some())
            .map_err(|e| format!("Cannot check AcerQAAgentSvis: {e}"))
    }

    fn read_identity(&self) -> Result<SystemIdentity, String> {
        let conn = WmiConnection::connect(r"\\.\root\CIMV2").map_err(|e| e.to_string())?;
        let mut manufacturer = "Unknown".to_string();
        let mut model = "Unknown".to_string();
        if let Some(cs) = conn
            .query_first("SELECT Manufacturer, Model FROM Win32_ComputerSystem")
            .map_err(|e| e.to_string())?
        {
            if let Ok(Some(m)) = cs.get_string("Manufacturer") {
                let t = m.trim();
                if !t.is_empty() {
                    manufacturer = t.to_string();
                }
            }
            if let Ok(Some(m)) = cs.get_string("Model") {
                let t = m.trim();
                if !t.is_empty() {
                    model = t.to_string();
                }
            }
        }

        let mut bios_version = "Unknown".to_string();
        if let Ok(Some(bios)) =
            conn.query_first("SELECT SMBIOSBIOSVersion FROM Win32_BIOS")
            && let Ok(Some(v)) = bios.get_string("SMBIOSBIOSVersion")
        {
            let t = v.trim();
            if !t.is_empty() {
                bios_version = t.to_string();
            }
        }

        Ok(SystemIdentity {
            manufacturer,
            model,
            bios_version,
        })
    }

    fn read_power(&self) -> PowerSnapshot {
        PowerSnapshot::read_live()
    }

    fn wmi_class_present(&self, class_name: &str) -> bool {
        let Ok(conn) = WmiConnection::connect(r"\\.\root\WMI") else {
            return false;
        };
        conn.get_object(class_name).is_ok()
    }

    fn read_apge_raw(&self) -> Result<u64, BackendError> {
        let conn = WmiConnection::connect(r"\\.\root\WMI").map_err(Self::map_wmi_err)?;
        let out = conn
            .exec_instance_method("APGeAction", "GetFunction", |in_params| {
                in_params.put_u32("uiInput", APGE_READ_INPUT)
            })
            .map_err(Self::map_wmi_err)?
            .ok_or_else(|| {
                BackendError::Other("APGeAction.GetFunction returned no output object".to_string())
            })?;

        out.get_u64("uiOutput")
            .map_err(Self::map_wmi_err)?
            .ok_or_else(|| {
                BackendError::Other("APGeAction.GetFunction returned empty uiOutput".to_string())
            })
    }

    fn write_apge_raw(&self, input: u64) -> Result<u64, BackendError> {
        let conn = WmiConnection::connect(r"\\.\root\WMI").map_err(Self::map_wmi_err)?;
        let out = conn
            .exec_instance_method("APGeAction", "SetFunction", |in_params| {
                in_params.put_u64("uiInput", input)
            })
            .map_err(Self::map_wmi_err)?;

        out.ok_or_else(|| BackendError::Other("APGeAction.SetFunction returned no output".into()))?
            .get_u64("uiOutput")
            .map_err(Self::map_wmi_err)?
            .ok_or_else(|| BackendError::Other("APGeAction.SetFunction returned no uiOutput".into()))
    }

    fn read_battery_health_byte(&self) -> Result<u8, BackendError> {
        let conn = WmiConnection::connect(r"\\.\root\WMI").map_err(Self::map_wmi_err)?;
        let out = conn
            .exec_instance_method(
                "BatteryControl",
                "GetBatteryHealthControlStatus",
                |in_params| {
                    in_params.put_u8("uBatteryNo", 1)?;
                    in_params.put_u8("uFunctionQuery", 1)?;
                    in_params.put_u8_slice("uReserved", &[0, 0])
                },
            )
            .map_err(Self::map_wmi_err)?
            .ok_or_else(|| {
                BackendError::Other(
                    "BatteryControl.GetBatteryHealthControlStatus returned no output".to_string(),
                )
            })?;

        let statuses = out
            .get_u8_vec("uFunctionStatus")
            .map_err(Self::map_wmi_err)?
            .ok_or_else(|| {
                BackendError::Other(
                    "BatteryControl.GetBatteryHealthControlStatus returned empty uFunctionStatus"
                        .to_string(),
                )
            })?;
        statuses.first().copied().ok_or_else(|| {
            BackendError::Other(
                "BatteryControl.GetBatteryHealthControlStatus returned zero-length uFunctionStatus"
                    .to_string(),
            )
        })
    }

    fn write_battery_health_byte(&self, status: u8) -> Result<(), BackendError> {
        let conn = WmiConnection::connect(r"\\.\root\WMI").map_err(Self::map_wmi_err)?;
        conn.exec_instance_method("BatteryControl", "SetBatteryHealthControl", |in_params| {
            in_params.put_u8("uBatteryNo", 1)?;
            in_params.put_u8("uFunctionMask", 1)?;
            in_params.put_u8("uFunctionStatus", status)?;
            in_params.put_u8_slice("uReservedIn", &[0, 0, 0, 0, 0])
        })
        .map_err(Self::map_wmi_err)?;
        Ok(())
    }
}
