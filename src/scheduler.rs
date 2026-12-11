use std::env;
use std::ffi::c_void;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::ptr;

use crate::hardware::ThermalMode;
use crate::win32::{
    ACCESS_ALLOWED_ACE, ACCESS_ALLOWED_ACE_TYPE, ACL_SIZE_INFORMATION, ACL_SIZE_INFORMATION_CLASS,
    BOOL, BSTR, CLSCTX_INPROC_SERVER, CLSID_TASK_SCHEDULER, CoCreateInstance,
    ConvertStringSecurityDescriptorToSecurityDescriptorW, ConvertStringSidToSidW,
    CreateWellKnownSid, DACL_SECURITY_INFORMATION, DANGEROUS_WRITE_MASK, DWORD, EqualSid,
    FILE_ATTRIBUTE_REPARSE_POINT, FOLDERID_PROGRAM_FILES, FOLDERID_PROGRAM_FILES_X86, GetAce,
    GetAclInformation, GetFileAttributesW, GetNamedSecurityInfoW, GetSecurityDescriptorDacl,
    GetSecurityDescriptorOwner, IID_ITASK_SERVICE, INHERIT_ONLY_ACE, INVALID_FILE_ATTRIBUTES,
    IRegisteredTask, ITaskFolder, ITaskService, LocalFree, MOVEFILE_REPLACE_EXISTING,
    MOVEFILE_WRITE_THROUGH, MoveFileExW, OWNER_SECURITY_INFORMATION,
    PROTECTED_DACL_SECURITY_INFORMATION, SDDL_REVISION_1, SE_FILE_OBJECT, SetNamedSecurityInfoW,
    SysFreeString, SysStringLen, TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN,
    TASK_LOGON_SERVICE_ACCOUNT, VARIANT, VT_BSTR, WIN_BUILTIN_ADMINISTRATORS_SID,
    WIN_CREATOR_OWNER_SID, WIN_LOCAL_SYSTEM_SID, current_user_sid_string, format_hresult,
    known_folder_path, to_wide,
};
use crate::wmi::{BStr, ComGuard};

pub const TASK_TRAY: &str = "AcerLight_Tray";
pub const TASK_BOOT_MODE: &str = "AcerLight_BootMode";

const MAX_LOG_BYTES: u64 = 128 * 1024;
const TRUSTED_INSTALLER_SID: &str = "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464";

/// Protected SDDL: Owner = Administrators, DACL = SYSTEM Full, Administrators Full, Builtin Users Read & Execute.
const PROTECTED_DIR_SDDL: &str = "O:BAD:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FRFX;;;BU)";
const PROTECTED_FILE_SDDL: &str = "O:BAD:PAI(A;;FA;;;SY)(A;;FA;;;BA)(A;;FRFX;;;BU)";

#[derive(Debug, Clone)]
pub struct TaskRegistrationResult {
    pub executable_path: PathBuf,
    pub staged_copy: bool,
}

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

// ---- Direct Windows Task Scheduler 2.0 COM Wrappers (Zero temp XML files, zero schtasks.exe) ----

struct ComTaskService {
    ptr: *mut ITaskService,
}

impl ComTaskService {
    fn connect() -> Result<Self, String> {
        let mut raw: *mut c_void = ptr::null_mut();
        let hr = unsafe {
            CoCreateInstance(
                &CLSID_TASK_SCHEDULER,
                ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_ITASK_SERVICE,
                &mut raw,
            )
        };
        if hr < 0 || raw.is_null() {
            return Err(format!(
                "CoCreateInstance(TaskScheduler) failed: {}",
                format_hresult(hr)
            ));
        }
        let svc = Self {
            ptr: raw as *mut ITaskService,
        };
        let conn_hr = unsafe {
            ((*(*svc.ptr).vtbl).Connect)(
                svc.ptr,
                VARIANT::default(),
                VARIANT::default(),
                VARIANT::default(),
                VARIANT::default(),
            )
        };
        if conn_hr < 0 {
            return Err(format!(
                "ITaskService::Connect failed: {}",
                format_hresult(conn_hr)
            ));
        }
        Ok(svc)
    }

    fn get_folder(&self, folder_path: &str) -> Result<ComTaskFolder, String> {
        let path = BStr::new(folder_path).map_err(|e| e.to_string())?;
        let mut raw: *mut ITaskFolder = ptr::null_mut();
        let hr = unsafe { ((*(*self.ptr).vtbl).GetFolder)(self.ptr, path.as_raw(), &mut raw) };
        if hr < 0 || raw.is_null() {
            return Err(format!(
                "ITaskService::GetFolder({folder_path}) failed: {}",
                format_hresult(hr)
            ));
        }
        Ok(ComTaskFolder { ptr: raw })
    }

    fn root_folder(&self) -> Result<ComTaskFolder, String> {
        self.get_folder(r"\")
    }
}

impl Drop for ComTaskService {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe {
                ((*(*self.ptr).vtbl).Release)(self.ptr);
            }
        }
    }
}

struct ComTaskFolder {
    ptr: *mut ITaskFolder,
}

impl ComTaskFolder {
    fn get_task(&self, name: &str) -> Result<Option<ComRegisteredTask>, String> {
        let name_bstr = BStr::new(name).map_err(|e| e.to_string())?;
        let mut raw: *mut IRegisteredTask = ptr::null_mut();
        let hr = unsafe { ((*(*self.ptr).vtbl).GetTask)(self.ptr, name_bstr.as_raw(), &mut raw) };
        if hr < 0 || raw.is_null() {
            // ERROR_FILE_NOT_FOUND / ERROR_PATH_NOT_FOUND -> task does not exist
            let code = hr as u32;
            if code == 0x8007_0002 || code == 0x8007_0003 {
                return Ok(None);
            }
            return Err(format!(
                "ITaskFolder::GetTask({name}) failed: {}",
                format_hresult(hr)
            ));
        }
        Ok(Some(ComRegisteredTask { ptr: raw }))
    }

    fn register_task_xml(
        &self,
        name: &str,
        xml: &str,
        user_id: Option<&str>,
        logon_type: i32,
    ) -> Result<(), String> {
        let name_bstr = BStr::new(name).map_err(|e| e.to_string())?;
        let xml_bstr = BStr::new(xml).map_err(|e| e.to_string())?;
        let user_bstr = match user_id {
            Some(u) => Some(BStr::new(u).map_err(|e| e.to_string())?),
            None => None,
        };
        let mut user_var = VARIANT::default();
        if let Some(ref b) = user_bstr {
            user_var.vt = VT_BSTR;
            user_var.data.bstrVal = b.as_raw();
        }

        let mut out_task: *mut IRegisteredTask = ptr::null_mut();
        let hr = unsafe {
            ((*(*self.ptr).vtbl).RegisterTask)(
                self.ptr,
                name_bstr.as_raw(),
                xml_bstr.as_raw(),
                TASK_CREATE_OR_UPDATE,
                user_var,
                VARIANT::default(),
                logon_type,
                VARIANT::default(),
                &mut out_task,
            )
        };
        if !out_task.is_null() {
            let _guard = ComRegisteredTask { ptr: out_task };
        }
        if hr < 0 {
            return Err(format!(
                "ITaskFolder::RegisterTask({name}) failed: {}",
                format_hresult(hr)
            ));
        }
        Ok(())
    }

    fn delete_task(&self, name: &str) -> Result<(), String> {
        let name_bstr = BStr::new(name).map_err(|e| e.to_string())?;
        let hr = unsafe { ((*(*self.ptr).vtbl).DeleteTask)(self.ptr, name_bstr.as_raw(), 0) };
        if hr < 0 {
            let code = hr as u32;
            if code == 0x8007_0002 || code == 0x8007_0003 {
                return Ok(());
            }
            return Err(format!(
                "ITaskFolder::DeleteTask({name}) failed: {}",
                format_hresult(hr)
            ));
        }
        Ok(())
    }
}

impl Drop for ComTaskFolder {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe {
                ((*(*self.ptr).vtbl).Release)(self.ptr);
            }
        }
    }
}

struct ComRegisteredTask {
    ptr: *mut IRegisteredTask,
}

impl ComRegisteredTask {
    fn xml(&self) -> Result<String, String> {
        let mut raw: BSTR = ptr::null_mut();
        let hr = unsafe { ((*(*self.ptr).vtbl).get_Xml)(self.ptr, &mut raw) };
        if hr < 0 || raw.is_null() {
            return Err(format!(
                "IRegisteredTask::get_Xml failed: {}",
                format_hresult(hr)
            ));
        }
        let s = unsafe {
            let len = SysStringLen(raw) as usize;
            let slice = std::slice::from_raw_parts(raw, len);
            let text = String::from_utf16_lossy(slice);
            SysFreeString(raw);
            text
        };
        Ok(s)
    }
}

impl Drop for ComRegisteredTask {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe {
                ((*(*self.ptr).vtbl).Release)(self.ptr);
            }
        }
    }
}

// ---- SEC-01: Protected Program Files Staging & Win32 Reparse/DACL Verification ----

fn strip_extended_prefix(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        p.to_path_buf()
    }
}

fn protected_program_files_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    // Query OS-authoritative Known Folders first (immune to process env var spoofing).
    for id in [&FOLDERID_PROGRAM_FILES, &FOLDERID_PROGRAM_FILES_X86] {
        if let Some(p) = known_folder_path(id) {
            let resolved = fs::canonicalize(&p)
                .map(|c| strip_extended_prefix(&c))
                .unwrap_or(p);
            if !roots.iter().any(|r: &PathBuf| r.eq_ignore_ascii_case(&resolved)) {
                roots.push(resolved);
            }
        }
    }
    if roots.is_empty() {
        for key in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(val) = env::var_os(key) {
                let p = PathBuf::from(val);
                let resolved = fs::canonicalize(&p)
                    .map(|c| strip_extended_prefix(&c))
                    .unwrap_or(p);
                roots.push(resolved);
            }
        }
    }
    roots
}

trait PathAsciiEq {
    fn eq_ignore_ascii_case(&self, other: &Path) -> bool;
}

impl PathAsciiEq for Path {
    fn eq_ignore_ascii_case(&self, other: &Path) -> bool {
        self.to_string_lossy()
            .eq_ignore_ascii_case(&other.to_string_lossy())
    }
}

fn matched_program_files_root(path: &Path) -> Option<PathBuf> {
    let s = path.to_string_lossy();
    if s.starts_with(r"\\") {
        return None;
    }
    let clean = fs::canonicalize(path)
        .map(|c| strip_extended_prefix(&c))
        .unwrap_or_else(|_| path.to_path_buf());
    let clean_lower = clean.to_string_lossy().to_ascii_lowercase();

    for root in protected_program_files_roots() {
        let mut root_lower = root.to_string_lossy().to_ascii_lowercase();
        if !root_lower.ends_with('\\') {
            root_lower.push('\\');
        }
        if clean_lower.starts_with(&root_lower) {
            return Some(root);
        }
    }
    None
}

pub fn is_under_protected_program_files(path: &Path) -> bool {
    matched_program_files_root(path).is_some()
}

fn check_not_reparse_point(path: &Path) -> Result<(), String> {
    let wide = to_wide(&path.to_string_lossy());
    let attrs = unsafe { GetFileAttributesW(wide.as_ptr()) };
    if attrs == INVALID_FILE_ATTRIBUTES {
        return Err(format!(
            "Unable to inspect file attributes for {}",
            path.display()
        ));
    }
    if (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
        return Err(format!(
            "Refusing to trust reparse point / symlink: {}",
            path.display()
        ));
    }
    Ok(())
}

fn apply_protected_sddl(path: &Path, sddl: &str) -> Result<(), String> {
    let sddl_w = to_wide(sddl);
    let mut sd_ptr: *mut c_void = ptr::null_mut();
    let ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl_w.as_ptr(),
            SDDL_REVISION_1,
            &mut sd_ptr,
            ptr::null_mut(),
        )
    };
    if ok == 0 || sd_ptr.is_null() {
        return Err(format!(
            "Failed to build protected security descriptor for {}",
            path.display()
        ));
    }

    let mut dacl_present: BOOL = 0;
    let mut dacl_ptr: *mut c_void = ptr::null_mut();
    let mut dacl_defaulted: BOOL = 0;
    let got_dacl = unsafe {
        GetSecurityDescriptorDacl(sd_ptr, &mut dacl_present, &mut dacl_ptr, &mut dacl_defaulted)
    };
    if got_dacl == 0 || dacl_present == 0 || dacl_ptr.is_null() {
        unsafe { LocalFree(sd_ptr) };
        return Err("Failed to extract DACL from security descriptor.".to_string());
    }

    let mut owner_ptr: *mut c_void = ptr::null_mut();
    let mut owner_defaulted: BOOL = 0;
    let got_owner =
        unsafe { GetSecurityDescriptorOwner(sd_ptr, &mut owner_ptr, &mut owner_defaulted) };

    let mut path_w = to_wide(&path.to_string_lossy());
    let mut sec_info = DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION;
    let owner_arg = if got_owner != 0 && !owner_ptr.is_null() {
        sec_info |= OWNER_SECURITY_INFORMATION;
        owner_ptr
    } else {
        ptr::null_mut()
    };

    let status = unsafe {
        SetNamedSecurityInfoW(
            path_w.as_mut_ptr(),
            SE_FILE_OBJECT,
            sec_info,
            owner_arg,
            ptr::null_mut(),
            dacl_ptr,
            ptr::null_mut(),
        )
    };
    unsafe { LocalFree(sd_ptr) };
    if status != 0 {
        return Err(format!(
            "SetNamedSecurityInfoW failed on {} (Win32 error {status}).",
            path.display()
        ));
    }
    Ok(())
}

/// Verifies via Windows Security Descriptor APIs that the file/directory is owned by a trusted
/// administrative principal and has a non-null DACL where NO non-administrative account holds
/// write, modify, delete, child-delete, or ACL-modification rights.
pub fn verify_admin_only_write_dacl(path: &Path) -> Result<(), String> {
    let path_w = to_wide(&path.to_string_lossy());
    let mut owner_sid: *mut c_void = ptr::null_mut();
    let mut dacl_ptr: *mut c_void = ptr::null_mut();
    let mut sd_ptr: *mut c_void = ptr::null_mut();
    let status = unsafe {
        GetNamedSecurityInfoW(
            path_w.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner_sid,
            ptr::null_mut(),
            &mut dacl_ptr,
            ptr::null_mut(),
            &mut sd_ptr,
        )
    };
    if status != 0 {
        return Err(format!(
            "Failed to read security ACL of {} (Win32 error {status}).",
            path.display()
        ));
    }

    struct LocalMemGuard(*mut c_void);
    impl Drop for LocalMemGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { LocalFree(self.0) };
            }
        }
    }
    let _sd_guard = LocalMemGuard(sd_ptr);

    if dacl_ptr.is_null() {
        return Err(format!(
            "Security violation: {} has a NULL DACL (world-writable).",
            path.display()
        ));
    }

    // Build trusted admin SIDs: SYSTEM, BUILTIN\Administrators, NT SERVICE\TrustedInstaller
    let mut sys_sid = [0u8; 68];
    let mut sys_len = sys_sid.len() as DWORD;
    let mut adm_sid = [0u8; 68];
    let mut adm_len = adm_sid.len() as DWORD;
    let mut co_sid = [0u8; 68];
    let mut co_len = co_sid.len() as DWORD;
    let ok_sys = unsafe {
        CreateWellKnownSid(
            WIN_LOCAL_SYSTEM_SID,
            ptr::null_mut(),
            sys_sid.as_mut_ptr().cast(),
            &mut sys_len,
        )
    };
    let ok_adm = unsafe {
        CreateWellKnownSid(
            WIN_BUILTIN_ADMINISTRATORS_SID,
            ptr::null_mut(),
            adm_sid.as_mut_ptr().cast(),
            &mut adm_len,
        )
    };
    let ok_co = unsafe {
        CreateWellKnownSid(
            WIN_CREATOR_OWNER_SID,
            ptr::null_mut(),
            co_sid.as_mut_ptr().cast(),
            &mut co_len,
        )
    };
    if ok_sys == 0 || ok_adm == 0 || ok_co == 0 {
        return Err("Failed to initialize trusted administrative SIDs.".to_string());
    }

    let ti_w = to_wide(TRUSTED_INSTALLER_SID);
    let mut ti_sid: *mut c_void = ptr::null_mut();
    let _ = unsafe { ConvertStringSidToSidW(ti_w.as_ptr(), &mut ti_sid) };
    let _ti_guard = LocalMemGuard(ti_sid);

    let is_trusted_admin = |sid: *mut c_void| -> bool {
        if sid.is_null() {
            return false;
        }
        unsafe {
            EqualSid(sid, sys_sid.as_ptr() as *mut c_void) != 0
                || EqualSid(sid, adm_sid.as_ptr() as *mut c_void) != 0
                || (!ti_sid.is_null() && EqualSid(sid, ti_sid) != 0)
        }
    };

    // Object owners implicitly have WRITE_DAC on Windows even if not listed in the DACL.
    if !is_trusted_admin(owner_sid) {
        return Err(format!(
            "Security violation: {} is owned by a non-administrative account.",
            path.display()
        ));
    }

    let mut acl_info = ACL_SIZE_INFORMATION::default();
    let got_info = unsafe {
        GetAclInformation(
            dacl_ptr,
            (&mut acl_info as *mut ACL_SIZE_INFORMATION).cast(),
            size_of::<ACL_SIZE_INFORMATION>() as DWORD,
            ACL_SIZE_INFORMATION_CLASS,
        )
    };
    if got_info == 0 {
        return Err(format!("Failed to inspect DACL entries on {}.", path.display()));
    }

    for i in 0..acl_info.AceCount {
        let mut ace_ptr: *mut c_void = ptr::null_mut();
        if unsafe { GetAce(dacl_ptr, i, &mut ace_ptr) } == 0 || ace_ptr.is_null() {
            return Err(format!("Failed to read ACE #{i} on {}.", path.display()));
        }
        let ace = unsafe { &*(ace_ptr as *const ACCESS_ALLOWED_ACE) };
        if ace.Header.AceType == ACCESS_ALLOWED_ACE_TYPE && (ace.Mask & DANGEROUS_WRITE_MASK) != 0 {
            let sid_ptr = (&ace.SidStart as *const DWORD) as *mut c_void;
            // Windows default Program Files directories carry CREATOR OWNER:(OI)(CI)(IO)(F), which
            // grants zero access on the directory itself and only applies when a new child is created
            // (which is restricted to admins).
            let inherit_only_creator_owner = (ace.Header.AceFlags & INHERIT_ONLY_ACE) != 0
                && unsafe { EqualSid(sid_ptr, co_sid.as_ptr() as *mut c_void) != 0 };
            if !is_trusted_admin(sid_ptr) && !inherit_only_creator_owner {
                return Err(format!(
                    "Security violation: {} allows write/modify access to a non-administrative account (ACE mask 0x{:08X}).",
                    path.display(),
                    ace.Mask
                ));
            }
        }
    }

    Ok(())
}

/// Validates that `exe_path` resides in a protected `Program Files` directory, contains no reparse
/// points/symlinks along any component, and has admin-only ownership and write ACLs from the
/// `Program Files` root down to the executable.
pub fn verify_protected_executable(exe_path: &Path) -> Result<PathBuf, String> {
    let raw_str = exe_path.to_string_lossy();
    if raw_str.starts_with(r"\\") {
        return Err(format!(
            "Refusing to register privileged task for UNC/network path: {}",
            exe_path.display()
        ));
    }

    // Reject symlinks/junctions on the uncanonicalized path before resolving.
    let mut raw_cur = Some(exe_path);
    while let Some(p) = raw_cur {
        if p.parent().is_none() {
            break;
        }
        check_not_reparse_point(p)?;
        raw_cur = p.parent();
    }

    let canon = fs::canonicalize(exe_path)
        .map(|c| strip_extended_prefix(&c))
        .map_err(|e| format!("Failed to resolve executable path {}: {e}", exe_path.display()))?;
    let Some(root) = matched_program_files_root(&canon) else {
        return Err(format!(
            "Refusing to register privileged task for executable outside Program Files: {}",
            canon.display()
        ));
    };

    // Walk every component from the executable up to and including the Program Files root.
    let mut cur: Option<&Path> = Some(canon.as_path());
    while let Some(p) = cur {
        check_not_reparse_point(p)?;
        verify_admin_only_write_dacl(p)?;
        if p.eq_ignore_ascii_case(&root) {
            break;
        }
        cur = p.parent();
    }

    Ok(canon)
}

/// Ensures the binary registered with elevated/SYSTEM scheduled tasks lives in an admin-protected
/// `Program Files` location. If launched from a portable user-writable folder (e.g. Downloads),
/// stages a locked-down copy under `%ProgramFiles%\AcerLight\AcerLight.exe` first.
fn resolve_or_stage_protected_executable() -> Result<TaskRegistrationResult, String> {
    let current = env::current_exe()
        .map_err(|e| format!("Failed to determine executable path: {e}"))?;
    let current_clean = fs::canonicalize(&current)
        .map(|c| strip_extended_prefix(&c))
        .unwrap_or(current);

    if is_under_protected_program_files(&current_clean) {
        let verified = verify_protected_executable(&current_clean)?;
        return Ok(TaskRegistrationResult {
            executable_path: verified,
            staged_copy: false,
        });
    }

    // Portable invocation (e.g., Downloads/Desktop): stage into OS-authoritative Program Files\AcerLight.
    let pf_root = known_folder_path(&FOLDERID_PROGRAM_FILES)
        .or_else(|| env::var_os("ProgramFiles").map(PathBuf::from))
        .ok_or_else(|| "Unable to locate Program Files directory.".to_string())?;
    check_not_reparse_point(&pf_root)?;
    verify_admin_only_write_dacl(&pf_root)?;

    let install_dir = pf_root.join("AcerLight");
    if install_dir.exists() {
        check_not_reparse_point(&install_dir)?;
    } else {
        fs::create_dir_all(&install_dir)
            .map_err(|e| format!("Failed to create {}: {e}", install_dir.display()))?;
    }
    apply_protected_sddl(&install_dir, PROTECTED_DIR_SDDL)?;

    let dest_exe = install_dir.join("AcerLight.exe");
    if dest_exe.exists() {
        check_not_reparse_point(&dest_exe)?;
    }
    let tmp_exe = install_dir.join(format!("AcerLight.{}.new", std::process::id()));
    fs::copy(&current_clean, &tmp_exe)
        .map_err(|e| format!("Failed to stage executable into {}: {e}", install_dir.display()))?;
    if let Err(e) = apply_protected_sddl(&tmp_exe, PROTECTED_FILE_SDDL) {
        let _ = fs::remove_file(&tmp_exe);
        return Err(e);
    }

    let tmp_w = to_wide(&tmp_exe.to_string_lossy());
    let dest_w = to_wide(&dest_exe.to_string_lossy());
    let moved = unsafe {
        MoveFileExW(
            tmp_w.as_ptr(),
            dest_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if moved == 0 {
        let _ = fs::remove_file(&tmp_exe);
        return Err(format!(
            "Failed to replace {}. Close any running AcerLight instance in Program Files and retry.",
            dest_exe.display()
        ));
    }

    apply_protected_sddl(&dest_exe, PROTECTED_FILE_SDDL)?;
    let verified = verify_protected_executable(&dest_exe)?;
    Ok(TaskRegistrationResult {
        executable_path: verified,
        staged_copy: true,
    })
}

// ---- Public Task Scheduler API (COM-backed, zero schtasks.exe, zero temp XML) ----

fn with_root_folder<T, F>(f: F) -> Result<T, String>
where
    F: FnOnce(&ComTaskFolder) -> Result<T, String>,
{
    let _com = ComGuard::init_mta().map_err(|e| e.to_string())?;
    let svc = ComTaskService::connect()?;
    let folder = svc.root_folder()?;
    f(&folder)
}

pub fn task_exists(task_name: &str) -> bool {
    matches!(
        with_root_folder(|folder| Ok(folder.get_task(task_name)?.is_some())),
        Ok(true)
    )
}

pub fn is_tray_startup_enabled() -> bool {
    task_exists(TASK_TRAY)
}

pub fn set_tray_startup(enabled: bool) -> Result<Option<TaskRegistrationResult>, String> {
    if !enabled {
        with_root_folder(|folder| folder.delete_task(TASK_TRAY))?;
        return Ok(None);
    }
    let staged = resolve_or_stage_protected_executable()?;
    let exe_str = staged.executable_path.to_string_lossy().into_owned();
    let xml = build_tray_task_xml(&exe_str);
    let user_sid = current_user_sid_string();
    with_root_folder(|folder| {
        folder.register_task_xml(
            TASK_TRAY,
            &xml,
            user_sid.as_deref(),
            TASK_LOGON_INTERACTIVE_TOKEN,
        )
    })?;
    Ok(Some(staged))
}

pub fn current_boot_mode_task() -> Option<ThermalMode> {
    let xml = with_root_folder(|folder| {
        let Some(task) = folder.get_task(TASK_BOOT_MODE)? else {
            return Ok(None);
        };
        Ok(Some(task.xml()?))
    })
    .ok()??;
    parse_boot_mode_from_xml(&xml)
}

pub fn set_boot_mode_task(
    mode: Option<ThermalMode>,
) -> Result<Option<TaskRegistrationResult>, String> {
    match mode {
        None => {
            with_root_folder(|folder| folder.delete_task(TASK_BOOT_MODE))?;
            Ok(None)
        }
        Some(m) => {
            let staged = resolve_or_stage_protected_executable()?;
            let exe_str = staged.executable_path.to_string_lossy().into_owned();
            let xml = build_boot_mode_task_xml(&exe_str, m);
            with_root_folder(|folder| {
                folder.register_task_xml(
                    TASK_BOOT_MODE,
                    &xml,
                    Some("SYSTEM"),
                    TASK_LOGON_SERVICE_ACCOUNT,
                )
            })?;
            Ok(Some(staged))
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

#[cfg(test)]
pub fn verify_live_com_scheduler_abi_roundtrip() -> Result<(), String> {
    let _com = ComGuard::init_mta().map_err(|e| e.to_string())?;
    let svc = ComTaskService::connect()?;

    // 1. Verify IRegisteredTask::get_Xml (vtable slot 20) against a built-in Windows task.
    if let Ok(defrag_folder) = svc.get_folder(r"\Microsoft\Windows\Defrag")
        && let Ok(Some(task)) = defrag_folder.get_task("ScheduledDefrag")
    {
        let xml = task.xml()?;
        if !xml.contains("<Task") {
            return Err("ScheduledDefrag get_Xml did not return valid Task XML.".to_string());
        }
    }

    // 2. Verify ITaskFolder::RegisterTask (vtable slot 16, 8 args incl. 3 by-value VARIANTs)
    // and DeleteTask (vtable slot 15).
    let root = svc.root_folder()?;
    let boot_name = "__AcerLight_UnitTest_BootABI__";
    let tray_name = "__AcerLight_UnitTest_TrayABI__";
    let boot_xml =
        build_boot_mode_task_xml(r"C:\Program Files\AcerLight\AcerLight.exe", ThermalMode::Normal);
    let tray_xml = build_tray_task_xml(r"C:\Program Files\AcerLight\AcerLight.exe");
    let user_sid = current_user_sid_string();

    struct Cleanup<'a>(&'a ComTaskFolder, &'a str, &'a str);
    impl Drop for Cleanup<'_> {
        fn drop(&mut self) {
            let _ = self.0.delete_task(self.1);
            let _ = self.0.delete_task(self.2);
        }
    }
    let _cleanup = Cleanup(&root, boot_name, tray_name);

    let boot_res = root.register_task_xml(
        boot_name,
        &boot_xml,
        Some("SYSTEM"),
        TASK_LOGON_SERVICE_ACCOUNT,
    );
    let tray_res = root.register_task_xml(
        tray_name,
        &tray_xml,
        user_sid.as_deref(),
        TASK_LOGON_INTERACTIVE_TOKEN,
    );

    if crate::win32::is_elevated() {
        boot_res?;
        tray_res?;
        let fetched = root
            .get_task(boot_name)?
            .ok_or_else(|| "Registered boot test task was not found via GetTask.".to_string())?;
        let fetched_xml = fetched.xml()?;
        if parse_boot_mode_from_xml(&fetched_xml) != Some(ThermalMode::Normal) {
            return Err("Round-tripped boot task XML did not parse back as Normal.".to_string());
        }
        let tray_fetched = root
            .get_task(tray_name)?
            .ok_or_else(|| "Registered tray test task was not found via GetTask.".to_string())?;
        let tray_fetched_xml = tray_fetched.xml()?;
        if !tray_fetched_xml.contains("--tray") {
            return Err("Round-tripped tray task XML missing --tray argument.".to_string());
        }
        root.delete_task(boot_name)?;
        root.delete_task(tray_name)?;
        if root.get_task(boot_name)?.is_some() || root.get_task(tray_name)?.is_some() {
            return Err("DeleteTask failed to remove unit-test tasks.".to_string());
        }
    } else {
        // Non-elevated: RegisterTask must pass XML/VARIANT marshaling and fail strictly with E_ACCESSDENIED.
        match boot_res {
            Err(e) if e.contains("0x80070005") => {}
            other => {
                return Err(format!(
                    "Expected E_ACCESSDENIED (0x80070005) for non-elevated boot RegisterTask, got: {other:?}"
                ));
            }
        }
        match tray_res {
            Err(e) if e.contains("0x80070005") => {}
            other => {
                return Err(format!(
                    "Expected E_ACCESSDENIED (0x80070005) for non-elevated tray RegisterTask, got: {other:?}"
                ));
            }
        }
    }

    Ok(())
}
