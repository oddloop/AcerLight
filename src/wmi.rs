use std::ffi::c_void;
use std::fmt;
use std::ptr;

use crate::win32::{
    BSTR, CIM_UINT32, CIM_UINT64, CIMTYPE, CLSCTX_INPROC_SERVER, CLSID_WBEM_LOCATOR,
    COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    CoInitializeSecurity, CoSetProxyBlanket, CoUninitialize, EOAC_NONE, HRESULT,
    IEnumWbemClassObject, IID_IWBEM_CLASS_OBJECT, IID_IWBEM_LOCATOR, IUnknown, IWbemClassObject,
    IWbemLocator, IWbemServices, RPC_C_AUTHN_LEVEL_CALL, RPC_C_AUTHN_LEVEL_DEFAULT,
    RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, RPC_C_IMP_LEVEL_IMPERSONATE, RPC_E_CHANGED_MODE,
    RPC_E_TOO_LATE, S_FALSE, S_OK, SAFEARRAY, SafeArrayAccessData, SafeArrayCreateVector,
    SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayGetVartype,
    SafeArrayUnaccessData, SysAllocString, SysFreeString, SysStringLen, ULONG, VARIANT, VARTYPE,
    VT_ARRAY, VT_BSTR, VT_EMPTY, VT_I1, VT_I2, VT_I4, VT_I8, VT_NULL, VT_UI1, VT_UI2, VT_UI4,
    VT_UI8, VT_UNKNOWN, VariantClear, VariantInit, WBEM_E_ACCESS_DENIED, WBEM_E_INVALID_CLASS,
    WBEM_E_NOT_FOUND, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
    WBEM_S_NO_ERROR, format_hresult, to_wide,
};

#[derive(Debug, Clone)]
pub struct WmiError {
    pub hr: HRESULT,
    pub context: String,
}

impl WmiError {
    pub fn new(hr: HRESULT, context: impl Into<String>) -> Self {
        Self {
            hr,
            context: context.into(),
        }
    }

    pub fn is_access_denied(&self) -> bool {
        self.hr == WBEM_E_ACCESS_DENIED
    }

    pub fn is_not_found(&self) -> bool {
        self.hr == WBEM_E_NOT_FOUND || self.hr == WBEM_E_INVALID_CLASS
    }
}

impl fmt::Display for WmiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.hr == 0 {
            write!(f, "{}", self.context)
        } else {
            write!(f, "{}: {}", self.context, format_hresult(self.hr))
        }
    }
}

pub struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    pub fn init() -> Result<Self, WmiError> {
        Self::init_with_flags(COINIT_APARTMENTTHREADED)
    }

    pub fn init_mta() -> Result<Self, WmiError> {
        Self::init_with_flags(COINIT_MULTITHREADED)
    }

    fn init_with_flags(flags: u32) -> Result<Self, WmiError> {
        let hr = unsafe { CoInitializeEx(ptr::null_mut(), flags) };
        let should_uninit = if hr == S_OK || hr == S_FALSE {
            true
        } else if hr == RPC_E_CHANGED_MODE {
            false
        } else {
            return Err(WmiError::new(hr, "CoInitializeEx failed"));
        };

        let sec_hr = unsafe {
            CoInitializeSecurity(
                ptr::null_mut(),
                -1,
                ptr::null_mut(),
                ptr::null_mut(),
                RPC_C_AUTHN_LEVEL_DEFAULT,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                ptr::null_mut(),
                EOAC_NONE,
                ptr::null_mut(),
            )
        };
        if sec_hr < 0 && sec_hr != RPC_E_TOO_LATE {
            if should_uninit {
                unsafe { CoUninitialize() };
            }
            return Err(WmiError::new(sec_hr, "CoInitializeSecurity failed"));
        }

        Ok(Self { should_uninit })
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

pub struct BStr {
    ptr: BSTR,
}

impl BStr {
    pub fn new(s: &str) -> Result<Self, WmiError> {
        let wide = to_wide(s);
        let ptr = unsafe { SysAllocString(wide.as_ptr()) };
        if ptr.is_null() {
            return Err(WmiError::new(0, "SysAllocString out of memory"));
        }
        Ok(Self { ptr })
    }

    pub fn as_raw(&self) -> BSTR {
        self.ptr
    }
}

impl Drop for BStr {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { SysFreeString(self.ptr) };
        }
    }
}

pub struct SafeVariant {
    raw: VARIANT,
}

impl SafeVariant {
    pub fn empty() -> Self {
        let mut raw = VARIANT::default();
        unsafe { VariantInit(&mut raw) };
        Self { raw }
    }

    pub fn from_u8(val: u8) -> Self {
        let mut v = Self::empty();
        v.raw.vt = VT_UI1;
        v.raw.data.bVal = val;
        v
    }

    pub fn from_i32(val: i32) -> Self {
        let mut v = Self::empty();
        v.raw.vt = VT_I4;
        v.raw.data.lVal = val;
        v
    }

    pub fn from_bstr(s: &str) -> Result<Self, WmiError> {
        let wide = to_wide(s);
        let bstr = unsafe { SysAllocString(wide.as_ptr()) };
        if bstr.is_null() {
            return Err(WmiError::new(0, "SysAllocString failed"));
        }
        let mut v = Self::empty();
        v.raw.vt = VT_BSTR;
        v.raw.data.bstrVal = bstr;
        Ok(v)
    }

    pub fn from_u8_slice(bytes: &[u8]) -> Result<Self, WmiError> {
        let psa = unsafe { SafeArrayCreateVector(VT_UI1, 0, bytes.len() as ULONG) };
        if psa.is_null() {
            return Err(WmiError::new(0, "SafeArrayCreateVector(VT_UI1) failed"));
        }
        if !bytes.is_empty() {
            let mut data_ptr: *mut c_void = ptr::null_mut();
            let hr = unsafe { SafeArrayAccessData(psa, &mut data_ptr) };
            if hr < 0 || data_ptr.is_null() {
                unsafe { SafeArrayDestroy(psa) };
                return Err(WmiError::new(hr, "SafeArrayAccessData failed"));
            }
            unsafe {
                ptr::copy_nonoverlapping(bytes.as_ptr(), data_ptr as *mut u8, bytes.len());
                SafeArrayUnaccessData(psa);
            }
        }
        let mut v = Self::empty();
        v.raw.vt = VT_ARRAY | VT_UI1;
        v.raw.data.parray = psa;
        Ok(v)
    }

    pub fn as_mut_ptr(&mut self) -> *mut VARIANT {
        &mut self.raw
    }

    pub fn is_null_or_empty(&self) -> bool {
        self.raw.vt == VT_EMPTY || self.raw.vt == VT_NULL
    }

    pub fn as_string(&self) -> Option<String> {
        if self.raw.vt != VT_BSTR {
            return None;
        }
        unsafe {
            let bstr = self.raw.data.bstrVal;
            if bstr.is_null() {
                return Some(String::new());
            }
            let len = SysStringLen(bstr) as usize;
            let slice = std::slice::from_raw_parts(bstr, len);
            Some(String::from_utf16_lossy(slice))
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        unsafe {
            match self.raw.vt {
                VT_EMPTY | VT_NULL => None,
                VT_UI1 => Some(self.raw.data.bVal as u64),
                VT_I1 => Some(self.raw.data.cVal as u8 as u64),
                VT_UI2 => Some(self.raw.data.uiVal as u64),
                VT_I2 => Some(self.raw.data.iVal as u16 as u64),
                VT_UI4 => Some(self.raw.data.ulVal as u64),
                VT_I4 => Some(self.raw.data.lVal as u32 as u64),
                VT_UI8 => Some(self.raw.data.ullVal),
                VT_I8 => Some(self.raw.data.llVal as u64),
                VT_BSTR => {
                    let s = self.as_string()?;
                    let trimmed = s.trim();
                    if let Some(hex) = trimmed
                        .strip_prefix("0x")
                        .or_else(|| trimmed.strip_prefix("0X"))
                    {
                        u64::from_str_radix(hex, 16).ok()
                    } else {
                        trimmed.parse::<u64>().ok()
                    }
                }
                vt if (vt & VT_ARRAY) != 0 => {
                    let bytes = self.as_u64_vec()?;
                    bytes.first().copied()
                }
                _ => None,
            }
        }
    }

    pub fn as_u8_vec(&self) -> Option<Vec<u8>> {
        let vals = self.as_u64_vec()?;
        Some(vals.into_iter().map(|v| (v & 0xFF) as u8).collect())
    }

    fn as_u64_vec(&self) -> Option<Vec<u64>> {
        if (self.raw.vt & VT_ARRAY) == 0 {
            return None;
        }
        unsafe {
            let psa: *mut SAFEARRAY = self.raw.data.parray;
            if psa.is_null() {
                return Some(Vec::new());
            }
            let mut lbound: i32 = 0;
            let mut ubound: i32 = -1;
            if SafeArrayGetLBound(psa, 1, &mut lbound) < 0
                || SafeArrayGetUBound(psa, 1, &mut ubound) < 0
            {
                return None;
            }
            if ubound < lbound {
                return Some(Vec::new());
            }
            let count = ((ubound as i64) - (lbound as i64) + 1) as usize;
            let mut elem_vt: VARTYPE = self.raw.vt & !VT_ARRAY;
            let _ = SafeArrayGetVartype(psa, &mut elem_vt);

            let mut data_ptr: *mut c_void = ptr::null_mut();
            if SafeArrayAccessData(psa, &mut data_ptr) < 0 || data_ptr.is_null() {
                return None;
            }
            let result = match elem_vt {
                VT_UI1 => {
                    let s = std::slice::from_raw_parts(data_ptr as *const u8, count);
                    Some(s.iter().map(|&b| b as u64).collect())
                }
                VT_I1 => {
                    let s = std::slice::from_raw_parts(data_ptr as *const i8, count);
                    Some(s.iter().map(|&b| b as u8 as u64).collect())
                }
                VT_UI2 => {
                    let s = std::slice::from_raw_parts(data_ptr as *const u16, count);
                    Some(s.iter().map(|&v| v as u64).collect())
                }
                VT_I2 => {
                    let s = std::slice::from_raw_parts(data_ptr as *const i16, count);
                    Some(s.iter().map(|&v| v as u16 as u64).collect())
                }
                VT_UI4 => {
                    let s = std::slice::from_raw_parts(data_ptr as *const u32, count);
                    Some(s.iter().map(|&v| v as u64).collect())
                }
                VT_I4 => {
                    let s = std::slice::from_raw_parts(data_ptr as *const i32, count);
                    Some(s.iter().map(|&v| v as u32 as u64).collect())
                }
                VT_UI8 => {
                    let s = std::slice::from_raw_parts(data_ptr as *const u64, count);
                    Some(s.to_vec())
                }
                VT_I8 => {
                    let s = std::slice::from_raw_parts(data_ptr as *const i64, count);
                    Some(s.iter().map(|&v| v as u64).collect())
                }
                _ => None,
            };
            SafeArrayUnaccessData(psa);
            result
        }
    }

    pub fn as_wmi_object(&self) -> Option<WmiObject> {
        if self.raw.vt != VT_UNKNOWN {
            return None;
        }
        unsafe {
            let punk = self.raw.data.punkVal as *mut IUnknown;
            if punk.is_null() {
                return None;
            }
            let mut out: *mut c_void = ptr::null_mut();
            let hr = ((*(*punk).vtbl).QueryInterface)(punk, &IID_IWBEM_CLASS_OBJECT, &mut out);
            if hr < 0 || out.is_null() {
                return None;
            }
            Some(WmiObject::from_raw(out as *mut IWbemClassObject))
        }
    }
}

impl Drop for SafeVariant {
    fn drop(&mut self) {
        unsafe {
            VariantClear(&mut self.raw);
        }
    }
}

pub struct WmiObject {
    ptr: *mut IWbemClassObject,
}

impl WmiObject {
    fn from_raw(ptr: *mut IWbemClassObject) -> Self {
        Self { ptr }
    }

    pub fn as_raw(&self) -> *mut IWbemClassObject {
        self.ptr
    }

    pub fn get_variant(&self, name: &str) -> Result<(SafeVariant, CIMTYPE), WmiError> {
        let name_w = to_wide(name);
        let mut var = SafeVariant::empty();
        let mut cim_type: CIMTYPE = 0;
        let hr = unsafe {
            ((*(*self.ptr).vtbl).Get)(
                self.ptr,
                name_w.as_ptr(),
                0,
                var.as_mut_ptr(),
                &mut cim_type,
                ptr::null_mut(),
            )
        };
        if hr < 0 {
            return Err(WmiError::new(hr, format!("IWbemClassObject::Get({name})")));
        }
        Ok((var, cim_type))
    }

    pub fn get_string(&self, name: &str) -> Result<Option<String>, WmiError> {
        let (var, _) = self.get_variant(name)?;
        if var.is_null_or_empty() {
            return Ok(None);
        }
        Ok(var.as_string())
    }

    pub fn get_u64(&self, name: &str) -> Result<Option<u64>, WmiError> {
        let (var, _) = self.get_variant(name)?;
        if var.is_null_or_empty() {
            return Ok(None);
        }
        Ok(var.as_u64())
    }

    pub fn get_u8_vec(&self, name: &str) -> Result<Option<Vec<u8>>, WmiError> {
        let (var, _) = self.get_variant(name)?;
        if var.is_null_or_empty() {
            return Ok(None);
        }
        Ok(var.as_u8_vec())
    }

    pub fn get_embedded_object(&self, name: &str) -> Result<Option<WmiObject>, WmiError> {
        let (var, _) = self.get_variant(name)?;
        if var.is_null_or_empty() {
            return Ok(None);
        }
        Ok(var.as_wmi_object())
    }

    pub fn put_variant(&self, name: &str, var: &mut SafeVariant) -> Result<(), WmiError> {
        let name_w = to_wide(name);
        let hr = unsafe {
            ((*(*self.ptr).vtbl).Put)(self.ptr, name_w.as_ptr(), 0, var.as_mut_ptr(), 0)
        };
        if hr < 0 {
            return Err(WmiError::new(hr, format!("IWbemClassObject::Put({name})")));
        }
        Ok(())
    }

    pub fn put_u8(&self, name: &str, val: u8) -> Result<(), WmiError> {
        let mut var = SafeVariant::from_u8(val);
        self.put_variant(name, &mut var)
    }

    /// Sets a 16-bit unsigned integer property (`CIM_UINT16` maps to `VT_I4` in WMI COM Automation).
    pub fn put_u16(&self, name: &str, val: u16) -> Result<(), WmiError> {
        let mut var = SafeVariant::from_i32(val as i32);
        self.put_variant(name, &mut var)
    }

    pub fn put_u8_slice(&self, name: &str, bytes: &[u8]) -> Result<(), WmiError> {
        let mut var = SafeVariant::from_u8_slice(bytes)?;
        self.put_variant(name, &mut var)
    }

    /// Sets a 32-bit unsigned integer property respecting Microsoft WMI COM VARIANT mapping:
    /// `CIM_UINT32` uses `VT_I4`, while `CIM_UINT64` uses decimal `VT_BSTR`.
    pub fn put_u32(&self, name: &str, val: u32) -> Result<(), WmiError> {
        let cim_type = self.get_variant(name).map(|(_, ct)| ct).unwrap_or(CIM_UINT32);
        if cim_type == CIM_UINT64 {
            let mut var = SafeVariant::from_bstr(&val.to_string())?;
            return self.put_variant(name, &mut var);
        }
        let mut var = SafeVariant::from_i32(val as i32);
        self.put_variant(name, &mut var)
    }

    /// Sets a 64-bit unsigned integer property respecting Microsoft WMI COM VARIANT mapping:
    /// `CIM_UINT64` requires decimal string `VT_BSTR` in COM Automation.
    pub fn put_u64(&self, name: &str, val: u64) -> Result<(), WmiError> {
        let cim_type = self.get_variant(name).map(|(_, ct)| ct).unwrap_or(CIM_UINT64);
        if cim_type == CIM_UINT32 {
            let mut var = SafeVariant::from_i32(val as u32 as i32);
            return self.put_variant(name, &mut var);
        }
        let mut var = SafeVariant::from_bstr(&val.to_string())?;
        self.put_variant(name, &mut var)
    }

    pub fn spawn_method_in_params(&self, method_name: &str) -> Result<Option<WmiObject>, WmiError> {
        let name_w = to_wide(method_name);
        let mut in_sig: *mut IWbemClassObject = ptr::null_mut();
        let hr = unsafe {
            ((*(*self.ptr).vtbl).GetMethod)(
                self.ptr,
                name_w.as_ptr(),
                0,
                &mut in_sig,
                ptr::null_mut(),
            )
        };
        if hr < 0 {
            return Err(WmiError::new(
                hr,
                format!("IWbemClassObject::GetMethod({method_name})"),
            ));
        }
        if in_sig.is_null() {
            return Ok(None);
        }
        let sig_obj = WmiObject::from_raw(in_sig);
        let mut in_inst: *mut IWbemClassObject = ptr::null_mut();
        let spawn_hr = unsafe {
            ((*(*sig_obj.ptr).vtbl).SpawnInstance)(sig_obj.ptr, 0, &mut in_inst)
        };
        if spawn_hr < 0 || in_inst.is_null() {
            return Err(WmiError::new(
                spawn_hr,
                format!("IWbemClassObject::SpawnInstance({method_name})"),
            ));
        }
        Ok(Some(WmiObject::from_raw(in_inst)))
    }
}

impl Drop for WmiObject {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe {
                ((*(*self.ptr).vtbl).Release)(self.ptr);
            }
        }
    }
}

struct WmiLocator {
    ptr: *mut IWbemLocator,
}

impl WmiLocator {
    fn create() -> Result<Self, WmiError> {
        let mut raw: *mut c_void = ptr::null_mut();
        let hr = unsafe {
            CoCreateInstance(
                &CLSID_WBEM_LOCATOR,
                ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_IWBEM_LOCATOR,
                &mut raw,
            )
        };
        if hr < 0 || raw.is_null() {
            return Err(WmiError::new(hr, "CoCreateInstance(WbemLocator) failed"));
        }
        Ok(Self {
            ptr: raw as *mut IWbemLocator,
        })
    }
}

impl Drop for WmiLocator {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe {
                ((*(*self.ptr).vtbl).Release)(self.ptr);
            }
        }
    }
}

struct WmiEnum {
    ptr: *mut IEnumWbemClassObject,
}

impl WmiEnum {
    fn next_one(&self, timeout_ms: i32) -> Result<Option<WmiObject>, WmiError> {
        let mut obj: *mut IWbemClassObject = ptr::null_mut();
        let mut returned: ULONG = 0;
        let hr = unsafe {
            ((*(*self.ptr).vtbl).Next)(self.ptr, timeout_ms, 1, &mut obj, &mut returned)
        };
        if hr < 0 {
            return Err(WmiError::new(hr, "IEnumWbemClassObject::Next failed"));
        }
        if returned == 0 || obj.is_null() {
            return Ok(None);
        }
        Ok(Some(WmiObject::from_raw(obj)))
    }
}

impl Drop for WmiEnum {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe {
                ((*(*self.ptr).vtbl).Release)(self.ptr);
            }
        }
    }
}

pub struct WmiConnection {
    svc: *mut IWbemServices,
}

impl WmiConnection {
    pub fn connect(namespace: &str) -> Result<Self, WmiError> {
        let locator = WmiLocator::create()?;
        let ns_bstr = BStr::new(namespace)?;
        let mut svc: *mut IWbemServices = ptr::null_mut();
        let hr = unsafe {
            ((*(*locator.ptr).vtbl).ConnectServer)(
                locator.ptr,
                ns_bstr.as_raw(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                &mut svc,
            )
        };
        if hr < 0 || svc.is_null() {
            return Err(WmiError::new(
                hr,
                format!("ConnectServer({namespace}) failed"),
            ));
        }

        let conn = Self { svc };

        let blanket_hr = unsafe {
            CoSetProxyBlanket(
                conn.svc as *mut c_void,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                ptr::null(),
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                ptr::null_mut(),
                EOAC_NONE,
            )
        };
        if blanket_hr < 0 {
            return Err(WmiError::new(
                blanket_hr,
                format!("CoSetProxyBlanket({namespace}) failed"),
            ));
        }

        Ok(conn)
    }

    pub fn get_object(&self, object_path: &str) -> Result<WmiObject, WmiError> {
        let path_bstr = BStr::new(object_path)?;
        let mut obj: *mut IWbemClassObject = ptr::null_mut();
        let hr = unsafe {
            ((*(*self.svc).vtbl).GetObject)(
                self.svc,
                path_bstr.as_raw(),
                0,
                ptr::null_mut(),
                &mut obj,
                ptr::null_mut(),
            )
        };
        if hr < 0 || obj.is_null() {
            return Err(WmiError::new(hr, format!("GetObject({object_path}) failed")));
        }
        Ok(WmiObject::from_raw(obj))
    }

    fn exec_query_enum(&self, wql: &str) -> Result<WmiEnum, WmiError> {
        let lang = BStr::new("WQL")?;
        let query = BStr::new(wql)?;
        let mut raw_enum: *mut IEnumWbemClassObject = ptr::null_mut();
        let hr = unsafe {
            ((*(*self.svc).vtbl).ExecQuery)(
                self.svc,
                lang.as_raw(),
                query.as_raw(),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                ptr::null_mut(),
                &mut raw_enum,
            )
        };
        if hr < 0 || raw_enum.is_null() {
            return Err(WmiError::new(hr, format!("ExecQuery({wql}) failed")));
        }
        let enumerator = WmiEnum { ptr: raw_enum };
        unsafe {
            CoSetProxyBlanket(
                enumerator.ptr as *mut c_void,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                ptr::null(),
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                ptr::null_mut(),
                EOAC_NONE,
            );
        }
        Ok(enumerator)
    }

    pub fn query_first(&self, wql: &str) -> Result<Option<WmiObject>, WmiError> {
        let enumerator = self.exec_query_enum(wql)?;
        enumerator.next_one(5_000)
    }

    pub fn query_all(&self, wql: &str, max_items: usize) -> Result<Vec<WmiObject>, WmiError> {
        let enumerator = self.exec_query_enum(wql)?;
        let mut items = Vec::new();
        while items.len() < max_items {
            match enumerator.next_one(5_000)? {
                Some(obj) => items.push(obj),
                None => break,
            }
        }
        Ok(items)
    }

    pub fn first_instance_relpath(&self, class_name: &str) -> Result<Option<String>, WmiError> {
        let wql = format!("SELECT * FROM {class_name}");
        let Some(inst) = self.query_first(&wql)? else {
            return Ok(None);
        };
        inst.get_string("__RELPATH")
    }

    pub fn exec_method_on_relpath<F>(
        &self,
        class_def: &WmiObject,
        relpath: &str,
        method_name: &str,
        configure_in: F,
    ) -> Result<Option<WmiObject>, WmiError>
    where
        F: FnOnce(&WmiObject) -> Result<(), WmiError>,
    {
        let in_params = class_def.spawn_method_in_params(method_name)?;
        if let Some(ref params) = in_params {
            configure_in(params)?;
        }

        let path_bstr = BStr::new(relpath)?;
        let method_bstr = BStr::new(method_name)?;
        let mut out_raw: *mut IWbemClassObject = ptr::null_mut();

        let hr = unsafe {
            ((*(*self.svc).vtbl).ExecMethod)(
                self.svc,
                path_bstr.as_raw(),
                method_bstr.as_raw(),
                0,
                ptr::null_mut(),
                in_params
                    .as_ref()
                    .map(|p| p.as_raw())
                    .unwrap_or(ptr::null_mut()),
                &mut out_raw,
                ptr::null_mut(),
            )
        };

        if hr < 0 && hr != WBEM_S_NO_ERROR {
            return Err(WmiError::new(
                hr,
                format!("ExecMethod({relpath}.{method_name}) failed"),
            ));
        }

        let _ = WBEM_INFINITE;
        if out_raw.is_null() {
            Ok(None)
        } else {
            Ok(Some(WmiObject::from_raw(out_raw)))
        }
    }

    pub fn exec_instance_method<F>(
        &self,
        class_name: &str,
        method_name: &str,
        configure_in: F,
    ) -> Result<Option<WmiObject>, WmiError>
    where
        F: FnOnce(&WmiObject) -> Result<(), WmiError>,
    {
        let class_def = self.get_object(class_name)?;
        let relpath = self
            .first_instance_relpath(class_name)?
            .ok_or_else(|| WmiError::new(WBEM_E_NOT_FOUND, format!("No instance of {class_name}")))?;
        self.exec_method_on_relpath(&class_def, &relpath, method_name, configure_in)
    }
}

impl Drop for WmiConnection {
    fn drop(&mut self) {
        if !self.svc.is_null() {
            unsafe {
                ((*(*self.svc).vtbl).Release)(self.svc);
            }
        }
    }
}
