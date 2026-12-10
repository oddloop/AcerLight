use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use crate::hardware::ThermalMode;

pub const TASK_TRAY: &str = "AcerLight_Tray";
pub const TASK_BOOT_MODE: &str = "AcerLight_BootMode";

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MAX_LOG_BYTES: u64 = 128 * 1024;

pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn build_tray_task_xml(exe_path: &str) -> String {
    let exe = xml_escape(exe_path);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.3" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Starts AcerLight tray utility at user logon without UAC prompts.</Description>
    <Author>AcerLight</Author>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>true</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{exe}</Command>
      <Arguments>--tray</Arguments>
    </Exec>
  </Actions>
</Task>
"#
    )
}

pub fn build_boot_mode_task_xml(exe_path: &str, mode: ThermalMode) -> String {
    let exe = xml_escape(exe_path);
    let args = format!("boot-apply {} --wait 120", mode.as_str());
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.3" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Applies the selected Acer Direct WMI thermal mode once at boot/logon and exits.</Description>
    <Author>AcerLight</Author>
  </RegistrationInfo>
  <Triggers>
    <BootTrigger>
      <Enabled>true</Enabled>
    </BootTrigger>
    <LogonTrigger>
      <Enabled>true</Enabled>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>S-1-5-18</UserId>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>true</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <ExecutionTimeLimit>PT3M</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{exe}</Command>
      <Arguments>{args}</Arguments>
    </Exec>
  </Actions>
</Task>
"#
    )
}

fn run_schtasks(args: &[&str]) -> Result<(bool, String, String), String> {
    let out = Command::new("schtasks.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed to invoke schtasks.exe: {e}"))?;

    let stdout = decode_windows_output(&out.stdout);
    let stderr = decode_windows_output(&out.stderr);
    Ok((out.status.success(), stdout, stderr))
}

fn decode_windows_output(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let u16s: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

fn write_utf16le_xml(path: &PathBuf, xml: &str) -> Result<(), String> {
    let mut bytes = Vec::with_capacity(2 + xml.len() * 2);
    bytes.push(0xFF);
    bytes.push(0xFE);
    for unit in xml.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write(path, &bytes).map_err(|e| format!("Failed to write task XML: {e}"))
}

fn create_task_from_xml(task_name: &str, xml: &str) -> Result<(), String> {
    let tmp = env::temp_dir().join(format!(
        "AcerLight_{}_{}.xml",
        task_name,
        std::process::id()
    ));
    write_utf16le_xml(&tmp, xml)?;
    let tmp_str = tmp.to_string_lossy().into_owned();
    let res = run_schtasks(&["/Create", "/TN", task_name, "/XML", &tmp_str, "/F"]);
    let _ = fs::remove_file(&tmp);

    let (ok, stdout, stderr) = res?;
    if !ok {
        let detail = if !stderr.trim().is_empty() {
            stderr.trim().to_string()
        } else {
            stdout.trim().to_string()
        };
        return Err(format!("Failed to register task {task_name}: {detail}"));
    }
    Ok(())
}

fn delete_task(task_name: &str) -> Result<(), String> {
    if !task_exists(task_name) {
        return Ok(());
    }
    let (ok, stdout, stderr) = run_schtasks(&["/Delete", "/TN", task_name, "/F"])?;
    if !ok {
        let detail = if !stderr.trim().is_empty() {
            stderr.trim().to_string()
        } else {
            stdout.trim().to_string()
        };
        return Err(format!("Failed to delete task {task_name}: {detail}"));
    }
    Ok(())
}

pub fn task_exists(task_name: &str) -> bool {
    matches!(run_schtasks(&["/Query", "/TN", task_name]), Ok((true, _, _)))
}

pub fn is_tray_startup_enabled() -> bool {
    task_exists(TASK_TRAY)
}

pub fn set_tray_startup(enabled: bool) -> Result<(), String> {
    if !enabled {
        return delete_task(TASK_TRAY);
    }
    let exe = env::current_exe()
        .map_err(|e| format!("Failed to determine executable path: {e}"))?
        .to_string_lossy()
        .into_owned();
    let xml = build_tray_task_xml(&exe);
    create_task_from_xml(TASK_TRAY, &xml)
}

pub fn current_boot_mode_task() -> Option<ThermalMode> {
    let (ok, stdout, _) = run_schtasks(&["/Query", "/TN", TASK_BOOT_MODE, "/XML"]).ok()?;
    if !ok {
        return None;
    }
    parse_boot_mode_from_xml(&stdout)
}

pub fn parse_boot_mode_from_xml(xml: &str) -> Option<ThermalMode> {
    let lower = xml.to_ascii_lowercase();
    let start = lower.find("<arguments>")? + "<arguments>".len();
    let end = lower[start..].find("</arguments>")? + start;
    let args = lower[start..end].trim();
    let mut parts = args.split_whitespace();
    if parts.next()? != "boot-apply" {
        return None;
    }
    ThermalMode::parse(parts.next()?)
}

pub fn set_boot_mode_task(mode: Option<ThermalMode>) -> Result<(), String> {
    match mode {
        None => delete_task(TASK_BOOT_MODE),
        Some(m) => {
            let exe = env::current_exe()
                .map_err(|e| format!("Failed to determine executable path: {e}"))?
                .to_string_lossy()
                .into_owned();
            let xml = build_boot_mode_task_xml(&exe, m);
            create_task_from_xml(TASK_BOOT_MODE, &xml)
        }
    }
}

pub fn log_activity(is_boot_task: bool, message: &str) {
    let base = if is_boot_task {
        env::var_os("ProgramData")
            .map(PathBuf::from)
            .unwrap_or_else(env::temp_dir)
    } else {
        env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(env::temp_dir)
    };
    let dir = base.join("AcerLight");
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let filename = if is_boot_task {
        "boot.log"
    } else {
        "activity.log"
    };
    let path = dir.join(filename);
    if let Ok(meta) = fs::metadata(&path)
        && meta.len() > MAX_LOG_BYTES
    {
        let _ = fs::write(&path, b"");
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{message}");
    }
}
