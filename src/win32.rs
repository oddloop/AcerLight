#![allow(
    non_snake_case,
    non_camel_case_types,
    dead_code,
    clippy::upper_case_acronyms
)]

use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr;

pub type BOOL = i32;
pub type BYTE = u8;
pub type WORD = u16;
pub type DWORD = u32;
pub type UINT = u32;
pub type LONG = i32;
pub type ULONG = u32;
pub type HRESULT = i32;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;
pub type ATOM = u16;
pub type VARTYPE = u16;
pub type CIMTYPE = i32;

pub type HANDLE = *mut c_void;
pub type HWND = *mut c_void;
pub type HINSTANCE = *mut c_void;
pub type HMODULE = *mut c_void;
pub type HICON = *mut c_void;
pub type HCURSOR = *mut c_void;
pub type HBRUSH = *mut c_void;
pub type HMENU = *mut c_void;
pub type BSTR = *mut u16;

pub const TRUE: BOOL = 1;
pub const FALSE: BOOL = 0;

// Error & HRESULT constants
pub const ERROR_ALREADY_EXISTS: DWORD = 183;
pub const S_OK: HRESULT = 0;
pub const S_FALSE: HRESULT = 1;
pub const RPC_E_CHANGED_MODE: HRESULT = 0x8001_0106u32 as i32;
pub const RPC_E_TOO_LATE: HRESULT = 0x8001_0119u32 as i32;
pub const WBEM_S_NO_ERROR: HRESULT = 0;
pub const WBEM_S_FALSE: HRESULT = 1;
pub const WBEM_E_ACCESS_DENIED: HRESULT = 0x8004_1003u32 as i32;
pub const WBEM_E_NOT_FOUND: HRESULT = 0x8004_1002u32 as i32;
pub const WBEM_E_INVALID_CLASS: HRESULT = 0x8004_1010u32 as i32;
pub const WBEM_E_INVALID_NAMESPACE: HRESULT = 0x8004_100Eu32 as i32;

// COM constants
pub const COINIT_MULTITHREADED: DWORD = 0x0;
pub const COINIT_APARTMENTTHREADED: DWORD = 0x2;
pub const CLSCTX_INPROC_SERVER: DWORD = 0x1;

pub const RPC_C_AUTHN_WINNT: DWORD = 10;
pub const RPC_C_AUTHZ_NONE: DWORD = 0;
pub const RPC_C_AUTHN_LEVEL_DEFAULT: DWORD = 0;
pub const RPC_C_AUTHN_LEVEL_CALL: DWORD = 3;
pub const RPC_C_IMP_LEVEL_IMPERSONATE: DWORD = 3;
pub const EOAC_NONE: DWORD = 0;

pub const WBEM_FLAG_RETURN_IMMEDIATELY: LONG = 0x10;
pub const WBEM_FLAG_FORWARD_ONLY: LONG = 0x20;
pub const WBEM_INFINITE: LONG = -1;

// VARIANT / CIM types
pub const VT_EMPTY: VARTYPE = 0;
pub const VT_NULL: VARTYPE = 1;
pub const VT_I2: VARTYPE = 2;
pub const VT_I4: VARTYPE = 3;
pub const VT_BSTR: VARTYPE = 8;
pub const VT_BOOL: VARTYPE = 11;
pub const VT_UNKNOWN: VARTYPE = 13;
pub const VT_I1: VARTYPE = 16;
pub const VT_UI1: VARTYPE = 17;
pub const VT_UI2: VARTYPE = 18;
pub const VT_UI4: VARTYPE = 19;
pub const VT_I8: VARTYPE = 20;
pub const VT_UI8: VARTYPE = 21;
pub const VT_ARRAY: VARTYPE = 0x2000;

pub const CIM_SINT8: CIMTYPE = 16;
pub const CIM_UINT8: CIMTYPE = 17;
pub const CIM_SINT16: CIMTYPE = 2;
pub const CIM_UINT16: CIMTYPE = 18;
pub const CIM_SINT32: CIMTYPE = 3;
pub const CIM_UINT32: CIMTYPE = 19;
pub const CIM_SINT64: CIMTYPE = 20;
pub const CIM_UINT64: CIMTYPE = 21;
pub const CIM_STRING: CIMTYPE = 8;
pub const CIM_FLAG_ARRAY: CIMTYPE = 0x2000;

// Window / Tray / Menu constants
pub const WS_POPUP: DWORD = 0x8000_0000;
pub const WS_EX_TOOLWINDOW: DWORD = 0x0000_0080;

pub const WM_DESTROY: UINT = 0x0002;
pub const WM_CLOSE: UINT = 0x0010;
pub const WM_QUIT: UINT = 0x0012;
pub const WM_TIMER: UINT = 0x0113;
pub const WM_LBUTTONUP: UINT = 0x0202;
pub const WM_RBUTTONUP: UINT = 0x0205;
pub const WM_POWERBROADCAST: UINT = 0x0218;
pub const WM_CONTEXTMENU: UINT = 0x007B;
pub const WM_APP: UINT = 0x8000;

pub const PM_REMOVE: UINT = 0x0001;
pub const MSGFLT_ALLOW: DWORD = 1;
pub const QS_ALLINPUT: DWORD = 0x04FF;
pub const INFINITE: DWORD = 0xFFFF_FFFF;
pub const WAIT_OBJECT_0: DWORD = 0;
pub const FILE_NOTIFY_CHANGE_FILE_NAME: DWORD = 0x0000_0001;
pub const FILE_NOTIFY_CHANGE_LAST_WRITE: DWORD = 0x0000_0010;

pub const PBT_APMRESUMESUSPEND: WPARAM = 0x0007;
pub const PBT_APMPOWERSTATUSCHANGE: WPARAM = 0x000A;
pub const PBT_APMRESUMEAUTOMATIC: WPARAM = 0x0012;

pub const HWND_BROADCAST: HWND = 0xFFFFusize as HWND;

pub const NIF_MESSAGE: UINT = 0x0000_0001;
pub const NIF_ICON: UINT = 0x0000_0002;
pub const NIF_TIP: UINT = 0x0000_0004;
pub const NIF_INFO: UINT = 0x0000_0010;

pub const NIM_ADD: DWORD = 0x0000_0000;
pub const NIM_MODIFY: DWORD = 0x0000_0001;
pub const NIM_DELETE: DWORD = 0x0000_0002;

pub const NIIF_INFO: DWORD = 0x0000_0001;
pub const NIIF_WARNING: DWORD = 0x0000_0002;
pub const NIIF_ERROR: DWORD = 0x0000_0003;
pub const NIIF_NOSOUND: DWORD = 0x0000_0010;

pub const MF_STRING: UINT = 0x0000_0000;
pub const MF_GRAYED: UINT = 0x0000_0001;
pub const MF_DISABLED: UINT = 0x0000_0002;
pub const MF_UNCHECKED: UINT = 0x0000_0000;
pub const MF_CHECKED: UINT = 0x0000_0008;
pub const MF_POPUP: UINT = 0x0000_0010;
pub const MF_SEPARATOR: UINT = 0x0000_0800;

pub const TPM_RIGHTBUTTON: UINT = 0x0002;
pub const TPM_RETURNCMD: UINT = 0x0100;
pub const TPM_NONOTIFY: UINT = 0x0080;

pub const IMAGE_ICON: UINT = 1;
pub const LR_DEFAULTCOLOR: UINT = 0x0000_0000;
pub const LR_DEFAULTSIZE: UINT = 0x0000_0040;
pub const SM_CXSMICON: i32 = 49;
pub const SM_CYSMICON: i32 = 50;

pub const MB_OK: UINT = 0x0000_0000;
pub const MB_ICONERROR: UINT = 0x0000_0010;
pub const MB_ICONINFORMATION: UINT = 0x0000_0040;

pub const SW_SHOWNORMAL: i32 = 1;

pub const CF_UNICODETEXT: UINT = 13;
pub const GMEM_MOVEABLE: UINT = 0x0002;

// Console / Std handles
pub const ATTACH_PARENT_PROCESS: DWORD = 0xFFFF_FFFF;
pub const STD_OUTPUT_HANDLE: DWORD = (-11i32) as DWORD;
pub const STD_ERROR_HANDLE: DWORD = (-12i32) as DWORD;
pub const INVALID_HANDLE_VALUE: HANDLE = (-1isize) as HANDLE;

// Token queries
pub const TOKEN_QUERY: DWORD = 0x0008;
pub const TOKEN_USER_CLASS: DWORD = 1;
pub const TOKEN_ELEVATION_CLASS: DWORD = 20;

// EcoQoS
pub const PROCESS_POWER_THROTTLING_CURRENT_VERSION: DWORD = 1;
pub const PROCESS_POWER_THROTTLING_EXECUTION_SPEED: DWORD = 0x1;
pub const PROCESS_INFORMATION_POWER_THROTTLING: i32 = 4;

// Task Scheduler 2.0 COM constants
pub const TASK_CREATE_OR_UPDATE: LONG = 6;
pub const TASK_LOGON_INTERACTIVE_TOKEN: LONG = 3;
pub const TASK_LOGON_SERVICE_ACCOUNT: LONG = 5;

// File attributes / MoveFileEx
pub const INVALID_FILE_ATTRIBUTES: DWORD = 0xFFFF_FFFF;
pub const FILE_ATTRIBUTE_REPARSE_POINT: DWORD = 0x0000_0400;
pub const MOVEFILE_REPLACE_EXISTING: DWORD = 0x0000_0001;
pub const MOVEFILE_WRITE_THROUGH: DWORD = 0x0000_0008;

// Security / ACL constants (verified against Windows SDK 10.0.22621.0)
pub const SE_FILE_OBJECT: DWORD = 1;
pub const OWNER_SECURITY_INFORMATION: DWORD = 0x0000_0001;
pub const DACL_SECURITY_INFORMATION: DWORD = 0x0000_0004;
pub const PROTECTED_DACL_SECURITY_INFORMATION: DWORD = 0x8000_0000;
pub const SDDL_REVISION_1: DWORD = 1;
pub const ACL_SIZE_INFORMATION_CLASS: DWORD = 2;
pub const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;
pub const INHERIT_ONLY_ACE: u8 = 0x08;
pub const WIN_CREATOR_OWNER_SID: i32 = 3;
pub const WIN_LOCAL_SYSTEM_SID: i32 = 22;
pub const WIN_BUILTIN_ADMINISTRATORS_SID: i32 = 26;

pub const FILE_WRITE_DATA: DWORD = 0x0000_0002;
pub const FILE_APPEND_DATA: DWORD = 0x0000_0004;
pub const FILE_WRITE_EA: DWORD = 0x0000_0010;
pub const FILE_DELETE_CHILD: DWORD = 0x0000_0040;
pub const FILE_WRITE_ATTRIBUTES: DWORD = 0x0000_0100;
pub const DELETE_RIGHT: DWORD = 0x0001_0000;
pub const WRITE_DAC: DWORD = 0x0004_0000;
pub const WRITE_OWNER: DWORD = 0x0008_0000;
pub const GENERIC_WRITE: DWORD = 0x4000_0000;
pub const GENERIC_ALL: DWORD = 0x1000_0000;
pub const DANGEROUS_WRITE_MASK: DWORD = FILE_WRITE_DATA
    | FILE_APPEND_DATA
    | FILE_WRITE_EA
    | FILE_DELETE_CHILD
    | FILE_WRITE_ATTRIBUTES
    | DELETE_RIGHT
    | WRITE_DAC
    | WRITE_OWNER
    | GENERIC_WRITE
    | GENERIC_ALL;

// Common Controls
pub const ICC_STANDARD_CLASSES: DWORD = 0x0000_4000;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct GUID {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

// {4590f811-1d3a-11d0-891f-00aa004b2e24}
pub const CLSID_WBEM_LOCATOR: GUID = GUID {
    data1: 0x4590_f811,
    data2: 0x1d3a,
    data3: 0x11d0,
    data4: [0x89, 0x1f, 0x00, 0xaa, 0x00, 0x4b, 0x2e, 0x24],
};

// {dc12a687-737f-11cf-884d-00aa004b2e24}
pub const IID_IWBEM_LOCATOR: GUID = GUID {
    data1: 0xdc12_a687,
    data2: 0x737f,
    data3: 0x11cf,
    data4: [0x88, 0x4d, 0x00, 0xaa, 0x00, 0x4b, 0x2e, 0x24],
};

// {dc12a681-737f-11cf-884d-00aa004b2e24}
pub const IID_IWBEM_CLASS_OBJECT: GUID = GUID {
    data1: 0xdc12_a681,
    data2: 0x737f,
    data3: 0x11cf,
    data4: [0x88, 0x4d, 0x00, 0xaa, 0x00, 0x4b, 0x2e, 0x24],
};

// {0f87369f-a4e5-4cfc-bd3e-73e6154572dd}
pub const CLSID_TASK_SCHEDULER: GUID = GUID {
    data1: 0x0f87_369f,
    data2: 0xa4e5,
    data3: 0x4cfc,
    data4: [0xbd, 0x3e, 0x73, 0xe6, 0x15, 0x45, 0x72, 0xdd],
};

// {2faba4c7-4da9-4013-9697-20cc3fd40f85}
pub const IID_ITASK_SERVICE: GUID = GUID {
    data1: 0x2fab_a4c7,
    data2: 0x4da9,
    data3: 0x4013,
    data4: [0x96, 0x97, 0x20, 0xcc, 0x3f, 0xd4, 0x0f, 0x85],
};

// {905e63b6-c1bf-494e-b29c-65b732d3d21a} (FOLDERID_ProgramFiles)
pub const FOLDERID_PROGRAM_FILES: GUID = GUID {
    data1: 0x905e_63b6,
    data2: 0xc1bf,
    data3: 0x494e,
    data4: [0xb2, 0x9c, 0x65, 0xb7, 0x32, 0xd3, 0xd2, 0x1a],
};

// {7c5a40ef-a0fb-4bfc-874a-c0f2e0b9fa8e} (FOLDERID_ProgramFilesX86)
pub const FOLDERID_PROGRAM_FILES_X86: GUID = GUID {
    data1: 0x7c5a_40ef,
    data2: 0xa0fb,
    data3: 0x4bfc,
    data4: [0x87, 0x4a, 0xc0, 0xf2, 0xe0, 0xb9, 0xfa, 0x8e],
};

#[repr(C)]
pub struct SAFEARRAY {
    pub cDims: u16,
    pub fFeatures: u16,
    pub cbElements: u32,
    pub cLocks: u32,
    pub pvData: *mut c_void,
    pub rgsabound: [SAFEARRAYBOUND; 1],
}

#[repr(C)]
pub struct SAFEARRAYBOUND {
    pub cElements: u32,
    pub lLbound: i32,
}

#[repr(C)]
pub union VARIANT_DATA {
    pub llVal: i64,
    pub ullVal: u64,
    pub lVal: i32,
    pub ulVal: u32,
    pub iVal: i16,
    pub uiVal: u16,
    pub bVal: u8,
    pub cVal: i8,
    pub boolVal: i16,
    pub bstrVal: BSTR,
    pub punkVal: *mut c_void,
    pub parray: *mut SAFEARRAY,
    pub raw: [u64; 2],
}

#[repr(C)]
pub struct VARIANT {
    pub vt: VARTYPE,
    pub wReserved1: u16,
    pub wReserved2: u16,
    pub wReserved3: u16,
    pub data: VARIANT_DATA,
}

impl Default for VARIANT {
    fn default() -> Self {
        unsafe { zeroed() }
    }
}

// Compile-time check: VARIANT must be exactly 24 bytes on 64-bit Windows
const _: () = assert!(size_of::<VARIANT>() == 24);

// ---- WMI COM Interfaces (verified directly against Windows SDK 10.0.22621.0 WbemCli.h) ----

#[repr(C)]
pub struct IUnknown {
    pub vtbl: *const IUnknownVtbl,
}

#[repr(C)]
pub struct IUnknownVtbl {
    pub QueryInterface: unsafe extern "system" fn(*mut IUnknown, *const GUID, *mut *mut c_void) -> HRESULT,
    pub AddRef: unsafe extern "system" fn(*mut IUnknown) -> ULONG,
    pub Release: unsafe extern "system" fn(*mut IUnknown) -> ULONG,
}

#[repr(C)]
pub struct IWbemLocator {
    pub vtbl: *const IWbemLocatorVtbl,
}

#[repr(C)]
pub struct IWbemLocatorVtbl {
    pub QueryInterface: unsafe extern "system" fn(*mut IWbemLocator, *const GUID, *mut *mut c_void) -> HRESULT,
    pub AddRef: unsafe extern "system" fn(*mut IWbemLocator) -> ULONG,
    pub Release: unsafe extern "system" fn(*mut IWbemLocator) -> ULONG,
    pub ConnectServer: unsafe extern "system" fn(
        *mut IWbemLocator,
        BSTR,              // strNetworkResource
        BSTR,              // strUser
        BSTR,              // strPassword
        BSTR,              // strLocale
        LONG,              // lSecurityFlags
        BSTR,              // strAuthority
        *mut c_void,       // pCtx
        *mut *mut IWbemServices,
    ) -> HRESULT,
}

#[repr(C)]
pub struct IWbemServices {
    pub vtbl: *const IWbemServicesVtbl,
}

#[repr(C)]
pub struct IWbemServicesVtbl {
    pub QueryInterface: unsafe extern "system" fn(*mut IWbemServices, *const GUID, *mut *mut c_void) -> HRESULT,
    pub AddRef: unsafe extern "system" fn(*mut IWbemServices) -> ULONG,
    pub Release: unsafe extern "system" fn(*mut IWbemServices) -> ULONG,
    pub OpenNamespace: *const c_void,
    pub CancelAsyncCall: *const c_void,
    pub QueryObjectSink: *const c_void,
    pub GetObject: unsafe extern "system" fn(
        *mut IWbemServices,
        BSTR,                    // strObjectPath
        LONG,                    // lFlags
        *mut c_void,             // pCtx
        *mut *mut IWbemClassObject,
        *mut *mut c_void,        // ppCallResult
    ) -> HRESULT,
    pub GetObjectAsync: *const c_void,
    pub PutClass: *const c_void,
    pub PutClassAsync: *const c_void,
    pub DeleteClass: *const c_void,
    pub DeleteClassAsync: *const c_void,
    pub CreateClassEnum: *const c_void,
    pub CreateClassEnumAsync: *const c_void,
    pub PutInstance: *const c_void,
    pub PutInstanceAsync: *const c_void,
    pub DeleteInstance: *const c_void,
    pub DeleteInstanceAsync: *const c_void,
    pub CreateInstanceEnum: unsafe extern "system" fn(
        *mut IWbemServices,
        BSTR,                    // strFilter
        LONG,                    // lFlags
        *mut c_void,             // pCtx
        *mut *mut IEnumWbemClassObject,
    ) -> HRESULT,
    pub CreateInstanceEnumAsync: *const c_void,
    pub ExecQuery: unsafe extern "system" fn(
        *mut IWbemServices,
        BSTR,                    // strQueryLanguage
        BSTR,                    // strQuery
        LONG,                    // lFlags
        *mut c_void,             // pCtx
        *mut *mut IEnumWbemClassObject,
    ) -> HRESULT,
    pub ExecQueryAsync: *const c_void,
    pub ExecNotificationQuery: *const c_void,
    pub ExecNotificationQueryAsync: *const c_void,
    pub ExecMethod: unsafe extern "system" fn(
        *mut IWbemServices,
        BSTR,                    // strObjectPath
        BSTR,                    // strMethodName
        LONG,                    // lFlags
        *mut c_void,             // pCtx
        *mut IWbemClassObject,   // pInParams
        *mut *mut IWbemClassObject, // ppOutParams
        *mut *mut c_void,        // ppCallResult
    ) -> HRESULT,
    pub ExecMethodAsync: *const c_void,
}

#[repr(C)]
pub struct IEnumWbemClassObject {
    pub vtbl: *const IEnumWbemClassObjectVtbl,
}

#[repr(C)]
pub struct IEnumWbemClassObjectVtbl {
    pub QueryInterface: unsafe extern "system" fn(*mut IEnumWbemClassObject, *const GUID, *mut *mut c_void) -> HRESULT,
    pub AddRef: unsafe extern "system" fn(*mut IEnumWbemClassObject) -> ULONG,
    pub Release: unsafe extern "system" fn(*mut IEnumWbemClassObject) -> ULONG,
    pub Reset: unsafe extern "system" fn(*mut IEnumWbemClassObject) -> HRESULT,
    pub Next: unsafe extern "system" fn(
        *mut IEnumWbemClassObject,
        LONG,                    // lTimeout
        ULONG,                   // uCount
        *mut *mut IWbemClassObject,
        *mut ULONG,              // puReturned
    ) -> HRESULT,
    pub NextAsync: *const c_void,
    pub Clone: *const c_void,
    pub Skip: *const c_void,
}

#[repr(C)]
pub struct IWbemClassObject {
    pub vtbl: *const IWbemClassObjectVtbl,
}

#[repr(C)]
pub struct IWbemClassObjectVtbl {
    pub QueryInterface: unsafe extern "system" fn(*mut IWbemClassObject, *const GUID, *mut *mut c_void) -> HRESULT,
    pub AddRef: unsafe extern "system" fn(*mut IWbemClassObject) -> ULONG,
    pub Release: unsafe extern "system" fn(*mut IWbemClassObject) -> ULONG,
    pub GetQualifierSet: *const c_void,
    pub Get: unsafe extern "system" fn(
        *mut IWbemClassObject,
        *const u16,              // wszName
        LONG,                    // lFlags
        *mut VARIANT,            // pVal
        *mut CIMTYPE,            // pType
        *mut LONG,               // plFlavor
    ) -> HRESULT,
    pub Put: unsafe extern "system" fn(
        *mut IWbemClassObject,
        *const u16,              // wszName
        LONG,                    // lFlags
        *mut VARIANT,            // pVal
        CIMTYPE,                 // Type
    ) -> HRESULT,
    pub Delete: *const c_void,
    pub GetNames: *const c_void,
    pub BeginEnumeration: *const c_void,
    pub Next: *const c_void,
    pub EndEnumeration: *const c_void,
    pub GetPropertyQualifierSet: *const c_void,
    pub Clone: *const c_void,
    pub GetObjectText: *const c_void,
    pub SpawnDerivedClass: *const c_void,
    pub SpawnInstance: unsafe extern "system" fn(
        *mut IWbemClassObject,
        LONG,                    // lFlags
        *mut *mut IWbemClassObject,
    ) -> HRESULT,
    pub CompareTo: *const c_void,
    pub GetPropertyOrigin: *const c_void,
    pub InheritsFrom: *const c_void,
    pub GetMethod: unsafe extern "system" fn(
        *mut IWbemClassObject,
        *const u16,              // wszName
        LONG,                    // lFlags
        *mut *mut IWbemClassObject, // ppInSignature
        *mut *mut IWbemClassObject, // ppOutSignature
    ) -> HRESULT,
}

// ---- Task Scheduler 2.0 COM Interfaces (verified directly against Windows SDK 10.0.22621.0 taskschd.h) ----

#[repr(C)]
pub struct ITaskService {
    pub vtbl: *const ITaskServiceVtbl,
}

#[repr(C)]
pub struct ITaskServiceVtbl {
    pub QueryInterface: unsafe extern "system" fn(*mut ITaskService, *const GUID, *mut *mut c_void) -> HRESULT,
    pub AddRef: unsafe extern "system" fn(*mut ITaskService) -> ULONG,
    pub Release: unsafe extern "system" fn(*mut ITaskService) -> ULONG,
    pub GetTypeInfoCount: *const c_void,
    pub GetTypeInfo: *const c_void,
    pub GetIDsOfNames: *const c_void,
    pub Invoke: *const c_void,
    pub GetFolder: unsafe extern "system" fn(*mut ITaskService, BSTR, *mut *mut ITaskFolder) -> HRESULT,
    pub GetRunningTasks: *const c_void,
    pub NewTask: *const c_void,
    pub Connect: unsafe extern "system" fn(
        *mut ITaskService,
        VARIANT, // serverName
        VARIANT, // user
        VARIANT, // domain
        VARIANT, // password
    ) -> HRESULT,
}

#[repr(C)]
pub struct ITaskFolder {
    pub vtbl: *const ITaskFolderVtbl,
}

#[repr(C)]
pub struct ITaskFolderVtbl {
    pub QueryInterface: unsafe extern "system" fn(*mut ITaskFolder, *const GUID, *mut *mut c_void) -> HRESULT,
    pub AddRef: unsafe extern "system" fn(*mut ITaskFolder) -> ULONG,
    pub Release: unsafe extern "system" fn(*mut ITaskFolder) -> ULONG,
    pub GetTypeInfoCount: *const c_void,
    pub GetTypeInfo: *const c_void,
    pub GetIDsOfNames: *const c_void,
    pub Invoke: *const c_void,
    pub get_Name: *const c_void,
    pub get_Path: *const c_void,
    pub GetFolder: *const c_void,
    pub GetFolders: *const c_void,
    pub CreateFolder: *const c_void,
    pub DeleteFolder: *const c_void,
    pub GetTask: unsafe extern "system" fn(*mut ITaskFolder, BSTR, *mut *mut IRegisteredTask) -> HRESULT,
    pub GetTasks: *const c_void,
    pub DeleteTask: unsafe extern "system" fn(*mut ITaskFolder, BSTR, LONG) -> HRESULT,
    pub RegisterTask: unsafe extern "system" fn(
        *mut ITaskFolder,
        BSTR,                    // path
        BSTR,                    // xmlText
        LONG,                    // flags
        VARIANT,                 // userId
        VARIANT,                 // password
        LONG,                    // logonType
        VARIANT,                 // sddl
        *mut *mut IRegisteredTask,
    ) -> HRESULT,
}

#[repr(C)]
pub struct IRegisteredTask {
    pub vtbl: *const IRegisteredTaskVtbl,
}

#[repr(C)]
pub struct IRegisteredTaskVtbl {
    pub QueryInterface: unsafe extern "system" fn(*mut IRegisteredTask, *const GUID, *mut *mut c_void) -> HRESULT,
    pub AddRef: unsafe extern "system" fn(*mut IRegisteredTask) -> ULONG,
    pub Release: unsafe extern "system" fn(*mut IRegisteredTask) -> ULONG,
    pub GetTypeInfoCount: *const c_void,
    pub GetTypeInfo: *const c_void,
    pub GetIDsOfNames: *const c_void,
    pub Invoke: *const c_void,
    pub get_Name: *const c_void,
    pub get_Path: *const c_void,
    pub get_State: *const c_void,
    pub get_Enabled: *const c_void,
    pub put_Enabled: *const c_void,
    pub Run: *const c_void,
    pub RunEx: *const c_void,
    pub GetInstances: *const c_void,
    pub get_LastRunTime: *const c_void,
    pub get_LastTaskResult: *const c_void,
    pub get_NumberOfMissedRuns: *const c_void,
    pub get_NextRunTime: *const c_void,
    pub get_Definition: *const c_void,
    pub get_Xml: unsafe extern "system" fn(*mut IRegisteredTask, *mut BSTR) -> HRESULT,
}

// ---- Security / ACL Structs ----

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ACL_SIZE_INFORMATION {
    pub AceCount: DWORD,
    pub AclBytesInUse: DWORD,
    pub AclBytesFree: DWORD,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ACE_HEADER {
    pub AceType: u8,
    pub AceFlags: u8,
    pub AceSize: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ACCESS_ALLOWED_ACE {
    pub Header: ACE_HEADER,
    pub Mask: DWORD,
    pub SidStart: DWORD,
}

// ---- Standard Win32 Structs ----

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT {
    pub x: LONG,
    pub y: LONG,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: UINT,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: DWORD,
    pub pt: POINT,
}

pub type WNDPROC = unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT;

#[repr(C)]
pub struct WNDCLASSEXW {
    pub cbSize: UINT,
    pub style: UINT,
    pub lpfnWndProc: Option<WNDPROC>,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: HICON,
    pub hCursor: HCURSOR,
    pub hbrBackground: HBRUSH,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
    pub hIconSm: HICON,
}

#[repr(C)]
pub struct NOTIFYICONDATAW {
    pub cbSize: DWORD,
    pub hWnd: HWND,
    pub uID: UINT,
    pub uFlags: UINT,
    pub uCallbackMessage: UINT,
    pub hIcon: HICON,
    pub szTip: [u16; 128],
    pub dwState: DWORD,
    pub dwStateMask: DWORD,
    pub szInfo: [u16; 256],
    pub uTimeoutOrVersion: UINT,
    pub szInfoTitle: [u16; 64],
    pub dwInfoFlags: DWORD,
    pub guidItem: GUID,
    pub hBalloonIcon: HICON,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FILETIME {
    pub dwLowDateTime: DWORD,
    pub dwHighDateTime: DWORD,
}

impl FILETIME {
    pub fn to_u64(self) -> u64 {
        ((self.dwHighDateTime as u64) << 32) | (self.dwLowDateTime as u64)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SYSTEM_POWER_STATUS {
    pub ACLineStatus: BYTE,
    pub BatteryFlag: BYTE,
    pub BatteryLifePercent: BYTE,
    pub SystemStatusFlag: BYTE,
    pub BatteryLifeTime: DWORD,
    pub BatteryFullLifeTime: DWORD,
}

#[repr(C)]
pub struct TOKEN_ELEVATION {
    pub TokenIsElevated: DWORD,
}

#[repr(C)]
pub struct SID_AND_ATTRIBUTES {
    pub Sid: *mut c_void,
    pub Attributes: DWORD,
}

#[repr(C)]
pub struct TOKEN_USER {
    pub User: SID_AND_ATTRIBUTES,
}

#[repr(C)]
pub struct PROCESS_POWER_THROTTLING_STATE {
    pub Version: DWORD,
    pub ControlMask: DWORD,
    pub StateMask: DWORD,
}

#[repr(C)]
pub struct INITCOMMONCONTROLSEX {
    pub dwSize: DWORD,
    pub dwICC: DWORD,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetModuleHandleW(lpModuleName: *const u16) -> HMODULE;
    pub fn GetLastError() -> DWORD;
    pub fn CreateMutexW(lpMutexAttributes: *mut c_void, bInitialOwner: BOOL, lpName: *const u16) -> HANDLE;
    pub fn CloseHandle(hObject: HANDLE) -> BOOL;
    pub fn GetCurrentProcess() -> HANDLE;
    pub fn GetSystemPowerStatus(lpSystemPowerStatus: *mut SYSTEM_POWER_STATUS) -> BOOL;
    pub fn GetSystemTimes(
        lpIdleTime: *mut FILETIME,
        lpKernelTime: *mut FILETIME,
        lpUserTime: *mut FILETIME,
    ) -> BOOL;
    pub fn SetProcessInformation(
        hProcess: HANDLE,
        ProcessInformationClass: i32,
        ProcessInformation: *const c_void,
        ProcessInformationSize: DWORD,
    ) -> BOOL;
    pub fn K32EmptyWorkingSet(hProcess: HANDLE) -> BOOL;
    pub fn GlobalAlloc(uFlags: UINT, dwBytes: usize) -> HANDLE;
    pub fn GlobalLock(hMem: HANDLE) -> *mut c_void;
    pub fn GlobalUnlock(hMem: HANDLE) -> BOOL;
    pub fn GlobalFree(hMem: HANDLE) -> HANDLE;
    pub fn LocalFree(hMem: HANDLE) -> HANDLE;
    pub fn GetFileAttributesW(lpFileName: *const u16) -> DWORD;
    pub fn MoveFileExW(
        lpExistingFileName: *const u16,
        lpNewFileName: *const u16,
        dwFlags: DWORD,
    ) -> BOOL;
    pub fn FindFirstChangeNotificationW(
        lpPathName: *const u16,
        bWatchSubtree: BOOL,
        dwNotifyFilter: DWORD,
    ) -> HANDLE;
    pub fn FindNextChangeNotification(hChangeHandle: HANDLE) -> BOOL;
    pub fn FindCloseChangeNotification(hChangeHandle: HANDLE) -> BOOL;
    pub fn AttachConsole(dwProcessId: DWORD) -> BOOL;
    pub fn GetStdHandle(nStdHandle: DWORD) -> HANDLE;
    pub fn GetConsoleMode(hConsoleHandle: HANDLE, lpMode: *mut DWORD) -> BOOL;
    pub fn WriteConsoleW(
        hConsoleOutput: HANDLE,
        lpBuffer: *const u16,
        nNumberOfCharsToWrite: DWORD,
        lpNumberOfCharsWritten: *mut DWORD,
        lpReserved: *mut c_void,
    ) -> BOOL;
    pub fn WriteFile(
        hFile: HANDLE,
        lpBuffer: *const u8,
        nNumberOfBytesToWrite: DWORD,
        lpNumberOfBytesWritten: *mut DWORD,
        lpOverlapped: *mut c_void,
    ) -> BOOL;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    pub fn OpenProcessToken(ProcessHandle: HANDLE, DesiredAccess: DWORD, TokenHandle: *mut HANDLE) -> BOOL;
    pub fn GetTokenInformation(
        TokenHandle: HANDLE,
        TokenInformationClass: DWORD,
        TokenInformation: *mut c_void,
        TokenInformationLength: DWORD,
        ReturnLength: *mut DWORD,
    ) -> BOOL;
    pub fn GetNamedSecurityInfoW(
        pObjectName: *const u16,
        ObjectType: DWORD,
        SecurityInfo: DWORD,
        ppsidOwner: *mut *mut c_void,
        ppsidGroup: *mut *mut c_void,
        ppDacl: *mut *mut c_void,
        ppSacl: *mut *mut c_void,
        ppSecurityDescriptor: *mut *mut c_void,
    ) -> DWORD;
    pub fn SetNamedSecurityInfoW(
        pObjectName: *mut u16,
        ObjectType: DWORD,
        SecurityInfo: DWORD,
        psidOwner: *mut c_void,
        psidGroup: *mut c_void,
        pDacl: *mut c_void,
        pSacl: *mut c_void,
    ) -> DWORD;
    pub fn GetSecurityDescriptorDacl(
        pSecurityDescriptor: *mut c_void,
        lpbDaclPresent: *mut BOOL,
        pDacl: *mut *mut c_void,
        lpbDaclDefaulted: *mut BOOL,
    ) -> BOOL;
    pub fn GetSecurityDescriptorOwner(
        pSecurityDescriptor: *mut c_void,
        pOwner: *mut *mut c_void,
        lpbOwnerDefaulted: *mut BOOL,
    ) -> BOOL;
    pub fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
        StringSecurityDescriptor: *const u16,
        StringSDRevision: DWORD,
        SecurityDescriptor: *mut *mut c_void,
        SecurityDescriptorSize: *mut ULONG,
    ) -> BOOL;
    pub fn GetAclInformation(
        pAcl: *mut c_void,
        pAclInformation: *mut c_void,
        nAclInformationLength: DWORD,
        dwAclInformationClass: DWORD,
    ) -> BOOL;
    pub fn GetAce(pAcl: *mut c_void, dwAceIndex: DWORD, pAce: *mut *mut c_void) -> BOOL;
    pub fn CreateWellKnownSid(
        WellKnownSidType: i32,
        DomainSid: *mut c_void,
        pSid: *mut c_void,
        cbSid: *mut DWORD,
    ) -> BOOL;
    pub fn ConvertStringSidToSidW(StringSid: *const u16, Sid: *mut *mut c_void) -> BOOL;
    pub fn ConvertSidToStringSidW(Sid: *mut c_void, StringSid: *mut *mut u16) -> BOOL;
    pub fn EqualSid(pSid1: *mut c_void, pSid2: *mut c_void) -> BOOL;
}

#[link(name = "ole32")]
unsafe extern "system" {
    pub fn CoInitializeEx(pvReserved: *mut c_void, dwCoInit: DWORD) -> HRESULT;
    pub fn CoUninitialize();
    pub fn CoInitializeSecurity(
        pSecDesc: *mut c_void,
        cAuthSvc: LONG,
        asAuthSvc: *mut c_void,
        pReserved1: *mut c_void,
        dwAuthnLevel: DWORD,
        dwImpLevel: DWORD,
        pAuthList: *mut c_void,
        dwCapabilities: DWORD,
        pReserved3: *mut c_void,
    ) -> HRESULT;
    pub fn CoCreateInstance(
        rclsid: *const GUID,
        pUnkOuter: *mut c_void,
        dwClsContext: DWORD,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> HRESULT;
    pub fn CoSetProxyBlanket(
        pProxy: *mut c_void,
        dwAuthnSvc: DWORD,
        dwAuthzSvc: DWORD,
        pServerPrincName: *const u16,
        dwAuthnLevel: DWORD,
        dwImpLevel: DWORD,
        pAuthInfo: *mut c_void,
        dwCapabilities: DWORD,
    ) -> HRESULT;
    pub fn CoTaskMemFree(pv: *mut c_void);
}

#[link(name = "oleaut32")]
unsafe extern "system" {
    pub fn SysAllocString(psz: *const u16) -> BSTR;
    pub fn SysFreeString(bstrString: BSTR);
    pub fn SysStringLen(pbstr: BSTR) -> UINT;
    pub fn VariantInit(pvarg: *mut VARIANT);
    pub fn VariantClear(pvarg: *mut VARIANT) -> HRESULT;
    pub fn SafeArrayCreateVector(vt: VARTYPE, lLbound: LONG, cElements: ULONG) -> *mut SAFEARRAY;
    pub fn SafeArrayDestroy(psa: *mut SAFEARRAY) -> HRESULT;
    pub fn SafeArrayGetLBound(psa: *mut SAFEARRAY, nDim: UINT, plLbound: *mut LONG) -> HRESULT;
    pub fn SafeArrayGetUBound(psa: *mut SAFEARRAY, nDim: UINT, plUbound: *mut LONG) -> HRESULT;
    pub fn SafeArrayGetVartype(psa: *mut SAFEARRAY, pvt: *mut VARTYPE) -> HRESULT;
    pub fn SafeArrayAccessData(psa: *mut SAFEARRAY, ppvData: *mut *mut c_void) -> HRESULT;
    pub fn SafeArrayUnaccessData(psa: *mut SAFEARRAY) -> HRESULT;
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn RegisterClassExW(lpWndClass: *const WNDCLASSEXW) -> ATOM;
    pub fn CreateWindowExW(
        dwExStyle: DWORD,
        lpClassName: *const u16,
        lpWindowName: *const u16,
        dwStyle: DWORD,
        X: i32,
        Y: i32,
        nWidth: i32,
        nHeight: i32,
        hWndParent: HWND,
        hMenu: HMENU,
        hInstance: HINSTANCE,
        lpParam: *mut c_void,
    ) -> HWND;
    pub fn DestroyWindow(hWnd: HWND) -> BOOL;
    pub fn DefWindowProcW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    pub fn GetMessageW(lpMsg: *mut MSG, hWnd: HWND, wMsgFilterMin: UINT, wMsgFilterMax: UINT) -> BOOL;
    pub fn PeekMessageW(
        lpMsg: *mut MSG,
        hWnd: HWND,
        wMsgFilterMin: UINT,
        wMsgFilterMax: UINT,
        wRemoveMsg: UINT,
    ) -> BOOL;
    pub fn MsgWaitForMultipleObjects(
        nCount: DWORD,
        pHandles: *const HANDLE,
        fWaitAll: BOOL,
        dwMilliseconds: DWORD,
        dwWakeMask: DWORD,
    ) -> DWORD;
    pub fn ChangeWindowMessageFilterEx(
        hwnd: HWND,
        message: UINT,
        action: DWORD,
        pChangeFilterStruct: *mut c_void,
    ) -> BOOL;
    pub fn TranslateMessage(lpMsg: *const MSG) -> BOOL;
    pub fn DispatchMessageW(lpMsg: *const MSG) -> LRESULT;
    pub fn PostQuitMessage(nExitCode: i32);
    pub fn PostMessageW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> BOOL;
    pub fn RegisterWindowMessageW(lpString: *const u16) -> UINT;
    pub fn SetWindowLongPtrW(hWnd: HWND, nIndex: i32, dwNewLong: isize) -> isize;
    pub fn GetWindowLongPtrW(hWnd: HWND, nIndex: i32) -> isize;
    pub fn SetTimer(hWnd: HWND, nIDEvent: usize, uElapse: UINT, lpTimerFunc: *const c_void) -> usize;
    pub fn KillTimer(hWnd: HWND, uIDEvent: usize) -> BOOL;
    pub fn CreatePopupMenu() -> HMENU;
    pub fn AppendMenuW(hMenu: HMENU, uFlags: UINT, uIDNewItem: usize, lpNewItem: *const u16) -> BOOL;
    pub fn TrackPopupMenuEx(
        hMenu: HMENU,
        uFlags: UINT,
        x: i32,
        y: i32,
        hwnd: HWND,
        lptpm: *const c_void,
    ) -> BOOL;
    pub fn DestroyMenu(hMenu: HMENU) -> BOOL;
    pub fn SetForegroundWindow(hWnd: HWND) -> BOOL;
    pub fn GetCursorPos(lpPoint: *mut POINT) -> BOOL;
    pub fn LoadImageW(
        hInst: HINSTANCE,
        name: *const u16,
        img_type: UINT,
        cx: i32,
        cy: i32,
        fuLoad: UINT,
    ) -> HANDLE;
    pub fn DestroyIcon(hIcon: HICON) -> BOOL;
    pub fn GetSystemMetrics(nIndex: i32) -> i32;
    pub fn MessageBoxW(hWnd: HWND, lpText: *const u16, lpCaption: *const u16, uType: UINT) -> i32;
    pub fn OpenClipboard(hWndNewOwner: HWND) -> BOOL;
    pub fn EmptyClipboard() -> BOOL;
    pub fn SetClipboardData(uFormat: UINT, hMem: HANDLE) -> HANDLE;
    pub fn CloseClipboard() -> BOOL;
}

pub const GWLP_USERDATA: i32 = -21;

#[link(name = "shell32")]
unsafe extern "system" {
    pub fn Shell_NotifyIconW(dwMessage: DWORD, lpData: *const NOTIFYICONDATAW) -> BOOL;
    pub fn ShellExecuteW(
        hwnd: HWND,
        lpOperation: *const u16,
        lpFile: *const u16,
        lpParameters: *const u16,
        lpDirectory: *const u16,
        nShowCmd: i32,
    ) -> HINSTANCE;
    pub fn SHGetKnownFolderPath(
        rfid: *const GUID,
        dwFlags: DWORD,
        hToken: HANDLE,
        ppszPath: *mut *mut u16,
    ) -> HRESULT;
}

#[link(name = "comctl32")]
unsafe extern "system" {
    pub fn InitCommonControlsEx(picce: *const INITCOMMONCONTROLSEX) -> BOOL;
}

// ---- Safe Ergonomic Helpers ----

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn copy_wide_into(dst: &mut [u16], s: &str) {
    dst.fill(0);
    if dst.is_empty() {
        return;
    }
    let max_chars = dst.len() - 1;
    for (slot, unit) in dst.iter_mut().take(max_chars).zip(s.encode_utf16()) {
        *slot = unit;
    }
}

pub fn is_elevated() -> bool {
    unsafe {
        let mut token: HANDLE = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elev = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret_len: DWORD = 0;
        let ok = GetTokenInformation(
            token,
            TOKEN_ELEVATION_CLASS,
            (&mut elev as *mut TOKEN_ELEVATION).cast(),
            size_of::<TOKEN_ELEVATION>() as DWORD,
            &mut ret_len,
        );
        CloseHandle(token);
        ok != 0 && elev.TokenIsElevated != 0
    }
}

pub fn known_folder_path(folder_id: &GUID) -> Option<std::path::PathBuf> {
    unsafe {
        let mut raw: *mut u16 = ptr::null_mut();
        let hr = SHGetKnownFolderPath(folder_id, 0, ptr::null_mut(), &mut raw);
        if hr < 0 || raw.is_null() {
            return None;
        }
        let mut len = 0usize;
        while *raw.add(len) != 0 {
            len += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(raw, len));
        CoTaskMemFree(raw.cast());
        if s.is_empty() {
            None
        } else {
            Some(std::path::PathBuf::from(s))
        }
    }
}

pub fn current_user_sid_string() -> Option<String> {
    unsafe {
        let mut token: HANDLE = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut needed: DWORD = 0;
        GetTokenInformation(token, TOKEN_USER_CLASS, ptr::null_mut(), 0, &mut needed);
        if needed == 0 {
            CloseHandle(token);
            return None;
        }
        let mut buf = vec![0u8; needed as usize];
        let ok = GetTokenInformation(
            token,
            TOKEN_USER_CLASS,
            buf.as_mut_ptr().cast(),
            needed,
            &mut needed,
        );
        CloseHandle(token);
        if ok == 0 {
            return None;
        }
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        if user.User.Sid.is_null() {
            return None;
        }
        let mut raw_str: *mut u16 = ptr::null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut raw_str) == 0 || raw_str.is_null() {
            return None;
        }
        let mut len = 0usize;
        while *raw_str.add(len) != 0 {
            len += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(raw_str, len));
        LocalFree(raw_str.cast());
        if s.is_empty() { None } else { Some(s) }
    }
}

pub fn relaunch_elevated(args_joined: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let verb = to_wide("runas");
    let file = to_wide(&exe.to_string_lossy());
    let params = to_wide(args_joined);
    let h = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            if args_joined.is_empty() {
                ptr::null()
            } else {
                params.as_ptr()
            },
            ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    (h as usize) > 32
}

pub fn set_eco_qos() {
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
    };
    unsafe {
        SetProcessInformation(
            GetCurrentProcess(),
            PROCESS_INFORMATION_POWER_THROTTLING,
            (&state as *const PROCESS_POWER_THROTTLING_STATE).cast(),
            size_of::<PROCESS_POWER_THROTTLING_STATE>() as DWORD,
        );
    }
}

pub fn trim_working_set() {
    unsafe {
        K32EmptyWorkingSet(GetCurrentProcess());
    }
}

pub fn load_app_icon(small: bool) -> HICON {
    unsafe {
        let hinst = GetModuleHandleW(ptr::null());
        let (cx, cy) = if small {
            (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON))
        } else {
            (0, 0)
        };
        let flags = if small {
            LR_DEFAULTCOLOR
        } else {
            LR_DEFAULTSIZE | LR_DEFAULTCOLOR
        };
        LoadImageW(
            hinst,
            ptr::without_provenance(1),
            IMAGE_ICON,
            cx,
            cy,
            flags,
        )
    }
}

pub fn show_message_box(title: &str, text: &str, is_error: bool) {
    let t = to_wide(title);
    let m = to_wide(text);
    let flags = MB_OK | if is_error { MB_ICONERROR } else { MB_ICONINFORMATION };
    unsafe {
        MessageBoxW(ptr::null_mut(), m.as_ptr(), t.as_ptr(), flags);
    }
}

pub fn copy_text_to_clipboard(text: &str) -> bool {
    let wide = to_wide(text);
    let bytes = wide.len() * size_of::<u16>();
    unsafe {
        if OpenClipboard(ptr::null_mut()) == 0 {
            return false;
        }
        EmptyClipboard();
        let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if hmem.is_null() {
            CloseClipboard();
            return false;
        }
        let ptr_mem = GlobalLock(hmem);
        if ptr_mem.is_null() {
            GlobalFree(hmem);
            CloseClipboard();
            return false;
        }
        ptr::copy_nonoverlapping(wide.as_ptr(), ptr_mem as *mut u16, wide.len());
        GlobalUnlock(hmem);
        if SetClipboardData(CF_UNICODETEXT, hmem).is_null() {
            GlobalFree(hmem);
            CloseClipboard();
            return false;
        }
        CloseClipboard();
        true
    }
}

/// Attaches to the parent console if stdout/stderr aren't already redirected (for windows-subsystem hybrid CLI).
pub fn attach_parent_console_if_needed() {
    unsafe {
        let h_out = GetStdHandle(STD_OUTPUT_HANDLE);
        if h_out.is_null() || h_out == INVALID_HANDLE_VALUE {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

pub fn write_std(handle_id: DWORD, text: &str) {
    unsafe {
        let h = GetStdHandle(handle_id);
        if h.is_null() || h == INVALID_HANDLE_VALUE {
            return;
        }
        let mut mode: DWORD = 0;
        if GetConsoleMode(h, &mut mode) != 0 {
            let wide: Vec<u16> = text.encode_utf16().collect();
            let mut written: DWORD = 0;
            WriteConsoleW(
                h,
                wide.as_ptr(),
                wide.len() as DWORD,
                &mut written,
                ptr::null_mut(),
            );
        } else {
            let bytes = text.as_bytes();
            let mut written: DWORD = 0;
            WriteFile(
                h,
                bytes.as_ptr(),
                bytes.len() as DWORD,
                &mut written,
                ptr::null_mut(),
            );
        }
    }
}

pub fn emit_stdout(text: &str) {
    write_std(STD_OUTPUT_HANDLE, text);
}

pub fn emit_stderr(text: &str) {
    write_std(STD_ERROR_HANDLE, text);
}

pub fn format_hresult(hr: HRESULT) -> String {
    let code = hr as u32;
    let label = match hr {
        WBEM_E_ACCESS_DENIED => "WBEM_E_ACCESS_DENIED (Administrator privileges required)",
        WBEM_E_NOT_FOUND => "WBEM_E_NOT_FOUND",
        WBEM_E_INVALID_CLASS => "WBEM_E_INVALID_CLASS",
        WBEM_E_INVALID_NAMESPACE => "WBEM_E_INVALID_NAMESPACE",
        _ => "",
    };
    if label.is_empty() {
        format!("0x{code:08X}")
    } else {
        format!("0x{code:08X} ({label})")
    }
}
