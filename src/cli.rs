use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::auto::{
    broadcast_config_changed, is_auto_mode_enabled, read_oneshot_telemetry, set_auto_mode_enabled,
};
use crate::hardware::{
    AcerBackend, ChargeLimit, HardwareProbe, ThermalMode, WmiAcerBackend, diagnose,
    release_fan_mapping, self_test_fan_roundtrip, set_charge_limit, set_thermal_mode,
};
use crate::scheduler::{
    current_boot_mode_task, is_tray_startup_enabled, log_activity, set_boot_mode_task,
    set_tray_startup,
};
use crate::win32::{emit_stderr, emit_stdout, is_elevated};
use crate::wmi::ComGuard;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn format_probe_report(probe: &HardwareProbe, elevated: bool) -> String {
    let mut lines = Vec::new();
    lines.push(format!("AcerLight v{APP_VERSION} - Hardware Probe (Read-Only)"));
    lines.push("--------------------------------------------------".to_string());
    lines.push(format!("Manufacturer       : {}", probe.identity.manufacturer));
    lines.push(format!("Model              : {}", probe.identity.model));
    lines.push(format!("BIOS               : {}", probe.identity.bios_version));
    lines.push(format!(
        "Model Status       : {}",
        if probe.identity.is_verified_model() {
            "Verified Acer model"
        } else if probe.identity.is_acer() {
            "Unverified Acer model (using automatic read-only signature detection)"
        } else {
            "Non-Acer system"
        }
    ));
    lines.push(format!(
        "Elevated (Admin)   : {}",
        if elevated { "Yes" } else { "No (run elevated for root\\WMI access)" }
    ));
    lines.push(format!("Power              : {}", probe.power.short_label()));
    lines.push(String::new());
    lines.push(format!("BatteryControl WMI : {}", probe.charge.summary()));
    lines.push(format!("APGeAction WMI     : {}", probe.fan.summary()));
    if probe.supports_launch_manager_fix() {
        lines.push("Fan mapping        : Launch Manager on AC mode writes (flag not queried)".into());
        lines.push("                     Can increase CPU boost power and heat, even in Silent.".into());
    }
    lines.push(format!(
        "AcerGamingFunction : {}",
        if probe.has_gaming_function {
            "Present"
        } else {
            "Not present"
        }
    ));
    lines.push(format!(
        "AcerGenericMethod  : {}",
        if probe.has_generic_method {
            "Present"
        } else {
            "Not present"
        }
    ));
    lines.push(String::new());
    lines.push(format!(
        "Auto Mode          : {}",
        if is_auto_mode_enabled() {
            "Enabled (Normal <-> Performance, in tray)"
        } else {
            "Disabled"
        }
    ));
    lines.push(format!(
        "Tray Startup Task  : {}",
        if is_tray_startup_enabled() {
            "Enabled (Task Scheduler, no UAC)"
        } else {
            "Disabled"
        }
    ));
    lines.push(format!(
        "Boot Mode Task     : {}",
        match current_boot_mode_task() {
            Some(m) => format!("Enabled ({m})"),
            None => "Disabled".to_string(),
        }
    ));
    lines.push(String::new());
    lines.push(format!(
        "Verdict            : Charge={} | ThermalMode={}",
        if probe.charge.is_writable_auto() {
            "READY"
        } else {
            "UNAVAILABLE"
        },
        if probe.fan.is_writable_auto() {
            "READY"
        } else {
            "UNAVAILABLE"
        }
    ));
    lines.join("\r\n")
}

pub fn format_status_text(probe: &HardwareProbe) -> String {
    let fan = probe
        .fan
        .current_mode()
        .map(|m| m.display_name().to_string())
        .unwrap_or_else(|| probe.fan.summary());
    let charge = probe
        .charge
        .current_limit()
        .map(|c| c.to_string())
        .unwrap_or_else(|| probe.charge.summary());
    let auto_str = if is_auto_mode_enabled() {
        "Enabled (Normal <-> Performance)"
    } else {
        "Disabled"
    };
    format!(
        "Model:  {} {}\r\nPower:  {}\r\nMode:   {}\r\nAuto:   {}\r\nCharge: {}\r\n",
        probe.identity.manufacturer,
        probe.identity.model,
        probe.power.short_label(),
        fan,
        auto_str,
        charge
    )
}

pub fn format_status_json(probe: &HardwareProbe) -> String {
    let fan_mode = probe
        .fan
        .current_mode()
        .map(|m| format!("\"{}\"", m.as_str()))
        .unwrap_or_else(|| "null".to_string());
    let charge_pct = probe
        .charge
        .current_limit()
        .map(|c| c.percent().to_string())
        .unwrap_or_else(|| "null".to_string());
    let batt_pct = probe
        .power
        .battery_percent
        .map(|b| b.to_string())
        .unwrap_or_else(|| "null".to_string());
    let ac_online = probe
        .power
        .ac_online
        .map(|b| b.to_string())
        .unwrap_or_else(|| "null".to_string());

    format!(
        "{{\r\n  \"manufacturer\": \"{}\",\r\n  \"model\": \"{}\",\r\n  \"bios\": \"{}\",\r\n  \"acOnline\": {},\r\n  \"batteryPercent\": {},\r\n  \"thermalMode\": {},\r\n  \"thermalWritable\": {},\r\n  \"autoMode\": {},\r\n  \"chargeLimit\": {},\r\n  \"chargeWritable\": {}\r\n}}\r\n",
        json_escape(&probe.identity.manufacturer),
        json_escape(&probe.identity.model),
        json_escape(&probe.identity.bios_version),
        ac_online,
        batt_pct,
        fan_mode,
        probe.fan.is_writable_auto(),
        is_auto_mode_enabled(),
        charge_pct,
        probe.charge.is_writable_auto(),
    )
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

pub fn usage_text() -> String {
    format!(
        "AcerLight v{APP_VERSION} - Pure Rust + Win32 Direct WMI Utility for Acer Laptops\r\n\
\r\n\
USAGE:\r\n\
  AcerLight.exe                         Launch system tray (auto-elevates via UAC)\r\n\
  AcerLight.exe --tray                  Launch system tray explicitly\r\n\
  AcerLight.exe status [--json]         Show current power, thermal mode, and charge limit\r\n\
  AcerLight.exe probe                   Read-only hardware & WMI capability diagnostics\r\n\
  AcerLight.exe mode get                Read current APGeAction thermal mode\r\n\
  AcerLight.exe mode set <silent|normal|performance> [--force]\r\n\
                                        Swift SFG16-71 V1.14 AC: enable Launch Manager (can raise CPU power)\r\n\
  AcerLight.exe auto <on|off|status>    Toggle automatic Normal <-> Performance switching (in tray)\r\n\
  AcerLight.exe fan release             Clear that flag without changing the selected mode\r\n\
  AcerLight.exe charge get              Read current BatteryControl charge limit (80/100)\r\n\
  AcerLight.exe charge set <80|100> [--force]\r\n\
  AcerLight.exe self-test --confirm-write\r\n\
                                        Opt-in APGeAction write/readback/restore test\r\n\
  AcerLight.exe boot-apply <silent|normal|performance> [--wait <sec>] [--force]\r\n\
                                        Apply mode once at boot with WMI retry, then exit\r\n\
  AcerLight.exe startup tray <on|off|status>\r\n\
  AcerLight.exe startup boot-mode <silent|normal|performance|off|status>\r\n\
  AcerLight.exe --help | --version\r\n"
    )
}

pub fn run_cli(args: &[String], backend: &dyn AcerBackend) -> i32 {
    if args.is_empty() {
        return 0;
    }

    let cmd = args[0].to_ascii_lowercase();
    match cmd.as_str() {
        "-h" | "--help" | "help" | "/?" => {
            emit_stdout(&usage_text());
            0
        }
        "-v" | "--version" | "version" => {
            emit_stdout(&format!("AcerLight {APP_VERSION}\r\n"));
            0
        }
        "probe" | "--probe" => {
            let probe = diagnose(backend);
            emit_stdout(&format!("{}\r\n", format_probe_report(&probe, is_elevated())));
            0
        }
        "status" | "--status" => {
            let as_json = args.iter().skip(1).any(|a| a.eq_ignore_ascii_case("--json"));
            let probe = diagnose(backend);
            if as_json {
                emit_stdout(&format_status_json(&probe));
            } else {
                emit_stdout(&format_status_text(&probe));
            }
            0
        }
        "fan" if args.len() == 2 && args[1].eq_ignore_ascii_case("release") => {
            if !require_admin_cli() {
                return 1;
            }
            match release_fan_mapping(backend) {
                Ok(()) => {
                    emit_stdout("Launch Manager released. Thermal mode unchanged.\r\n");
                    0
                }
                Err(e) => {
                    emit_stderr(&format!("Error: {e}\r\n"));
                    1
                }
            }
        }
        "auto" => handle_auto(&args[1..]),
        "mode" | "fan" => handle_mode(&args[1..], backend),
        "charge" | "battery" => handle_charge(&args[1..], backend),
        "self-test" => handle_self_test(&args[1..], backend),
        "boot-apply" => handle_boot_apply(&args[1..]),
        "startup" => handle_startup(&args[1..]),
        _ => {
            emit_stderr(&format!(
                "Unknown command: {}\r\nRun `AcerLight.exe --help` for usage.\r\n",
                args[0]
            ));
            2
        }
    }
}

fn require_admin_cli() -> bool {
    if is_elevated() {
        return true;
    }
    emit_stderr(
        "Administrator privileges are required for this command. Run from an elevated terminal.\r\n",
    );
    false
}

fn handle_mode(args: &[String], backend: &dyn AcerBackend) -> i32 {
    let Some(sub) = args.first().map(|s| s.to_ascii_lowercase()) else {
        emit_stderr("Usage: AcerLight mode get | mode set <silent|normal|performance> [--force]\r\n");
        return 2;
    };
    let force = args.iter().any(|a| a.eq_ignore_ascii_case("--force"));
    match sub.as_str() {
        "auto" => handle_auto(&args[1..]),
        "get" => {
            let probe = diagnose(backend);
            match probe.fan.current_mode() {
                Some(m) => {
                    emit_stdout(&format!("{}\r\n", m.as_str()));
                    0
                }
                None => {
                    emit_stderr(&format!("{}\r\n", probe.fan.summary()));
                    1
                }
            }
        }
        "set" => {
            if !require_admin_cli() {
                return 1;
            }
            let Some(mode_arg) = args.get(1) else {
                emit_stderr("Usage: AcerLight mode set <silent|normal|performance> [--force]\r\n");
                return 2;
            };
            let Some(mode) = ThermalMode::parse(mode_arg) else {
                emit_stderr(&format!(
                    "Invalid mode '{mode_arg}'. Expected: silent, normal, or performance.\r\n"
                ));
                return 2;
            };
            match set_thermal_mode(backend, mode, force) {
                Ok(confirmed) => {
                    if is_auto_mode_enabled() {
                        let _ = set_auto_mode_enabled(false);
                        broadcast_config_changed();
                    }
                    log_activity(false, &format!("CLI mode set -> {confirmed}"));
                    emit_stdout(&format!("Thermal mode set to {confirmed}\r\n"));
                    0
                }
                Err(e) => {
                    log_activity(false, &format!("CLI mode set failed: {e}"));
                    emit_stderr(&format!("Error: {e}\r\n"));
                    1
                }
            }
        }
        _ => {
            emit_stderr("Usage: AcerLight mode get | mode set <silent|normal|performance> [--force]\r\n");
            2
        }
    }
}

fn handle_auto(args: &[String]) -> i32 {
    let sub = args
        .first()
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "status".to_string());
    match sub.as_str() {
        "on" | "enable" | "normal-performance" | "normal-perf" => {
            match set_auto_mode_enabled(true) {
                Ok(()) => {
                    broadcast_config_changed();
                    log_activity(false, "CLI auto -> enabled (Normal <-> Performance)");
                    emit_stdout(
                        "Auto mode enabled (Normal <-> Performance). Active while AcerLight tray is running.\r\n",
                    );
                    0
                }
                Err(e) => {
                    emit_stderr(&format!("Error: {e}\r\n"));
                    1
                }
            }
        }
        "off" | "disable" => match set_auto_mode_enabled(false) {
            Ok(()) => {
                broadcast_config_changed();
                log_activity(false, "CLI auto -> disabled");
                emit_stdout("Auto mode disabled.\r\n");
                0
            }
            Err(e) => {
                emit_stderr(&format!("Error: {e}\r\n"));
                1
            }
        },
        "status" => {
            let enabled = is_auto_mode_enabled();
            let sample = read_oneshot_telemetry();
            let ac = match sample.ac_online {
                Some(true) => "AC",
                Some(false) => "Battery",
                None => "Unknown",
            };
            let cpu = sample
                .cpu_pct
                .map(|v| format!("{v:.1}%"))
                .unwrap_or_else(|| "N/A".to_string());
            let pkg = sample
                .pkg_power_w
                .map(|v| format!("{v:.1} W"))
                .unwrap_or_else(|| "N/A".to_string());
            let temp = sample
                .tcpu_c
                .map(|v| format!("{v:.1} C"))
                .unwrap_or_else(|| "N/A".to_string());
            let sensor = if sample.esif_available {
                "Intel IPF WMI + Win32 CPU"
            } else {
                "Win32 CPU only"
            };
            emit_stdout(&format!(
                "Auto Mode : {}\r\nPower     : {ac}\r\nCPU       : {cpu}\r\nPackage   : {pkg}\r\nCPU Temp  : {temp}\r\nTelemetry : {sensor}\r\n",
                if enabled {
                    "Enabled (Normal <-> Performance)"
                } else {
                    "Disabled"
                }
            ));
            0
        }
        _ => {
            emit_stderr("Usage: AcerLight auto <on|off|status>\r\n");
            2
        }
    }
}

fn handle_charge(args: &[String], backend: &dyn AcerBackend) -> i32 {
    let Some(sub) = args.first().map(|s| s.to_ascii_lowercase()) else {
        emit_stderr("Usage: AcerLight charge get | charge set <80|100> [--force]\r\n");
        return 2;
    };
    let force = args.iter().any(|a| a.eq_ignore_ascii_case("--force"));
    match sub.as_str() {
        "auto" => handle_auto(&args[1..]),
        "get" => {
            let probe = diagnose(backend);
            match probe.charge.current_limit() {
                Some(c) => {
                    emit_stdout(&format!("{}\r\n", c.percent()));
                    0
                }
                None => {
                    emit_stderr(&format!("{}\r\n", probe.charge.summary()));
                    1
                }
            }
        }
        "set" => {
            if !require_admin_cli() {
                return 1;
            }
            let Some(val_arg) = args.get(1) else {
                emit_stderr("Usage: AcerLight charge set <80|100> [--force]\r\n");
                return 2;
            };
            let Some(limit) = ChargeLimit::parse(val_arg) else {
                emit_stderr(&format!(
                    "Invalid charge limit '{val_arg}'. Expected: 80 or 100.\r\n"
                ));
                return 2;
            };
            match set_charge_limit(backend, limit, force) {
                Ok(confirmed) => {
                    log_activity(false, &format!("CLI charge set -> {confirmed}"));
                    emit_stdout(&format!("Charge limit set to {confirmed}\r\n"));
                    0
                }
                Err(e) => {
                    log_activity(false, &format!("CLI charge set failed: {e}"));
                    emit_stderr(&format!("Error: {e}\r\n"));
                    1
                }
            }
        }
        _ => {
            emit_stderr("Usage: AcerLight charge get | charge set <80|100> [--force]\r\n");
            2
        }
    }
}

fn handle_self_test(args: &[String], backend: &dyn AcerBackend) -> i32 {
    let confirmed = args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("--confirm-write"));
    if !confirmed {
        emit_stderr(
            "Self-test performs a temporary APGeAction.SetFunction write + readback + restore.\r\n\
To proceed explicitly, run from an elevated terminal:\r\n\
  AcerLight.exe self-test --confirm-write\r\n",
        );
        return 2;
    }
    if !require_admin_cli() {
        return 1;
    }

    match self_test_fan_roundtrip(backend) {
        Ok(report) => {
            let mut out = String::new();
            out.push_str(&format!(
                "Baseline APGeAction.GetFunction(7): 0x{:08X}\r\n",
                report.original_raw
            ));
            out.push_str(&format!("Tested alternate mode: {}\r\n", report.tested_mode));
            if let Some(rb) = report.readback_raw {
                out.push_str(&format!("Test readback: 0x{rb:08X}\r\n"));
            }
            if let Some(rr) = report.restored_raw {
                out.push_str(&format!("Restored readback: 0x{rr:08X}\r\n"));
            }
            for note in &report.notes {
                out.push_str(&format!("  - {note}\r\n"));
            }
            let verdict = if report.write_ok && report.readback_matched && report.restored_ok {
                "PASS (APGeAction thermal mode switching is supported on this model)"
            } else {
                "FAIL (APGeAction write/readback did not match expected Acer thermal signature)"
            };
            out.push_str(&format!("Self-test verdict: {verdict}\r\n"));
            emit_stdout(&out);
            if report.write_ok && report.readback_matched && report.restored_ok {
                0
            } else {
                1
            }
        }
        Err(e) => {
            emit_stderr(&format!("Self-test error: {e}\r\n"));
            1
        }
    }
}

fn handle_boot_apply(args: &[String]) -> i32 {
    let Some(mode_arg) = args.first() else {
        emit_stderr("Usage: AcerLight boot-apply <silent|normal|performance> [--wait <sec>] [--force]\r\n");
        return 2;
    };
    let Some(mode) = ThermalMode::parse(mode_arg) else {
        emit_stderr(&format!(
            "Invalid mode '{mode_arg}'. Expected: silent, normal, or performance.\r\n"
        ));
        return 2;
    };
    let force = args.iter().any(|a| a.eq_ignore_ascii_case("--force"));
    let mut wait_secs: u64 = 120;
    for i in 1..args.len() {
        if args[i].eq_ignore_ascii_case("--wait")
            && let Some(val) = args.get(i + 1)
            && let Ok(parsed) = val.parse::<u64>()
        {
            wait_secs = parsed.clamp(1, 600);
        }
    }

    if !require_admin_cli() {
        log_activity(true, "boot-apply aborted: not elevated");
        return 1;
    }

    let deadline = Instant::now() + Duration::from_secs(wait_secs);
    let mut attempts = 0u32;
    loop {
        let now = Instant::now();
        if now >= deadline {
            let msg = format!(
                "boot-apply timed out after {attempts} attempt(s) (budget {wait_secs}s)."
            );
            log_activity(true, &msg);
            emit_stderr(&format!("{msg}\r\n"));
            return 1;
        }
        attempts += 1;
        let attempt_budget = deadline.saturating_duration_since(now).min(Duration::from_secs(15));

        // Execute each WMI attempt on a short-lived worker thread so a stalled WMI/firmware call
        // can never hang past the `--wait` deadline.
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let res = match ComGuard::init_mta() {
                Ok(_com) => set_thermal_mode(&WmiAcerBackend, mode, force),
                Err(e) => Err(format!("COM init failed: {e}")),
            };
            let _ = tx.send(res);
        });

        match rx.recv_timeout(attempt_budget) {
            Ok(Ok(confirmed)) => {
                let msg = format!("boot-apply ok: mode={confirmed} after {attempts} attempt(s)");
                log_activity(true, &msg);
                emit_stdout(&format!("{msg}\r\n"));
                return 0;
            }
            Ok(Err(e)) => {
                if Instant::now() >= deadline {
                    let msg = format!("boot-apply failed after {attempts} attempt(s): {e}");
                    log_activity(true, &msg);
                    emit_stderr(&format!("{msg}\r\n"));
                    return 1;
                }
                let sleep_for = deadline
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_secs(2));
                if !sleep_for.is_zero() {
                    thread::sleep(sleep_for);
                }
            }
            Err(_) => {
                if Instant::now() >= deadline {
                    let msg = format!(
                        "boot-apply timed out while waiting for WMI after {attempts} attempt(s) (budget {wait_secs}s)."
                    );
                    log_activity(true, &msg);
                    emit_stderr(&format!("{msg}\r\n"));
                    return 1;
                }
            }
        }
    }
}

fn handle_startup(args: &[String]) -> i32 {
    let Some(target) = args.first().map(|s| s.to_ascii_lowercase()) else {
        emit_stderr(
            "Usage:\r\n  AcerLight startup tray <on|off|status>\r\n  AcerLight startup boot-mode <silent|normal|performance|off|status>\r\n",
        );
        return 2;
    };
    let action = args
        .get(1)
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "status".to_string());

    match target.as_str() {
        "tray" => match action.as_str() {
            "status" => {
                emit_stdout(&format!(
                    "Tray startup: {}\r\n",
                    if is_tray_startup_enabled() {
                        "enabled"
                    } else {
                        "disabled"
                    }
                ));
                0
            }
            "on" | "enable" => {
                if !require_admin_cli() {
                    return 1;
                }
                match set_tray_startup(true) {
                    Ok(staged) => {
                        if let Some(r) = staged
                            && r.staged_copy
                        {
                            emit_stdout(&format!(
                                "Staged protected copy at {} and enabled AcerLight tray startup.\r\n",
                                r.executable_path.display()
                            ));
                        } else {
                            emit_stdout("Enabled AcerLight tray startup.\r\n");
                        }
                        0
                    }
                    Err(e) => {
                        emit_stderr(&format!("Error: {e}\r\n"));
                        1
                    }
                }
            }
            "off" | "disable" => {
                if !require_admin_cli() {
                    return 1;
                }
                match set_tray_startup(false) {
                    Ok(_) => {
                        emit_stdout("Disabled AcerLight tray startup.\r\n");
                        0
                    }
                    Err(e) => {
                        emit_stderr(&format!("Error: {e}\r\n"));
                        1
                    }
                }
            }
            _ => {
                emit_stderr("Usage: AcerLight startup tray <on|off|status>\r\n");
                2
            }
        },
        "boot-mode" => match action.as_str() {
            "status" => {
                let text = match current_boot_mode_task() {
                    Some(m) => format!("enabled ({m})"),
                    None => "disabled".to_string(),
                };
                emit_stdout(&format!("Boot mode task: {text}\r\n"));
                0
            }
            "off" | "disable" => {
                if !require_admin_cli() {
                    return 1;
                }
                match set_boot_mode_task(None) {
                    Ok(_) => {
                        emit_stdout("Disabled boot thermal mode task.\r\n");
                        0
                    }
                    Err(e) => {
                        emit_stderr(&format!("Error: {e}\r\n"));
                        1
                    }
                }
            }
            other => {
                let Some(mode) = ThermalMode::parse(other) else {
                    emit_stderr("Usage: AcerLight startup boot-mode <silent|normal|performance|off|status>\r\n");
                    return 2;
                };
                if !require_admin_cli() {
                    return 1;
                }
                match set_boot_mode_task(Some(mode)) {
                    Ok(staged) => {
                        if let Some(r) = staged
                            && r.staged_copy
                        {
                            emit_stdout(&format!(
                                "Staged protected copy at {} and registered SYSTEM boot/logon task for {mode}.\r\n",
                                r.executable_path.display()
                            ));
                        } else {
                            emit_stdout(&format!(
                                "Registered SYSTEM boot/logon task to apply {mode} once on startup.\r\n"
                            ));
                        }
                        0
                    }
                    Err(e) => {
                        emit_stderr(&format!("Error: {e}\r\n"));
                        1
                    }
                }
            }
        },
        _ => {
            emit_stderr("Usage: AcerLight startup <tray|boot-mode> ...\r\n");
            2
        }
    }
}
