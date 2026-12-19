#![cfg_attr(not(test), windows_subsystem = "windows")]

mod auto;
mod cli;
mod hardware;
mod scheduler;
mod tray;
mod win32;
mod wmi;

use std::env;
use std::process;
use std::ptr;

use crate::auto::CONFIG_SYNC_MSG_NAME;
use crate::hardware::WmiAcerBackend;
use crate::win32::{
    CloseHandle, CreateMutexW, ERROR_ALREADY_EXISTS, GetLastError, HWND_BROADCAST, PostMessageW,
    RegisterWindowMessageW, attach_parent_console_if_needed, emit_stderr, is_elevated,
    relaunch_elevated, show_message_box, to_wide,
};
use crate::wmi::ComGuard;

const MUTEX_NAME: &str = r"Local\AcerLightTrayInstance";
const ACTIVATE_MSG_NAME: &str = "AcerLight.ShowTrayMenu";

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let is_tray_launch = args.is_empty()
        || (args.len() == 1 && args[0].eq_ignore_ascii_case("--tray"));

    if !is_tray_launch {
        attach_parent_console_if_needed();
        let code = run_cli_entry(&args);
        process::exit(code);
    }

    // Tray mode: auto-elevate via UAC if launched interactively without Administrator rights.
    if !is_elevated() {
        if relaunch_elevated("--tray") {
            return;
        }
        show_message_box(
            "AcerLight",
            "Administrator privileges are required to access Acer Direct WMI controls (root\\WMI).",
            true,
        );
        process::exit(1);
    }

    let activate_msg_w = to_wide(ACTIVATE_MSG_NAME);
    let activate_msg = unsafe { RegisterWindowMessageW(activate_msg_w.as_ptr()) };
    let config_sync_msg_w = to_wide(CONFIG_SYNC_MSG_NAME);
    let config_sync_msg = unsafe { RegisterWindowMessageW(config_sync_msg_w.as_ptr()) };

    let mutex_w = to_wide(MUTEX_NAME);
    let mutex = unsafe { CreateMutexW(ptr::null_mut(), 1, mutex_w.as_ptr()) };
    if mutex.is_null() {
        process::exit(1);
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        if activate_msg != 0 {
            unsafe {
                PostMessageW(HWND_BROADCAST, activate_msg, 0, 0);
            }
        }
        unsafe { CloseHandle(mutex) };
        return;
    }

    let exit_code = match ComGuard::init() {
        Ok(_com) => tray::run_tray(activate_msg, config_sync_msg),
        Err(e) => {
            show_message_box("AcerLight", &format!("COM initialization failed: {e}"), true);
            1
        }
    };

    unsafe { CloseHandle(mutex) };
    if exit_code != 0 {
        process::exit(exit_code);
    }
}

fn run_cli_entry(args: &[String]) -> i32 {
    let cmd = args[0].to_ascii_lowercase();
    let needs_com = !matches!(cmd.as_str(), "-h" | "--help" | "help" | "/?" | "-v" | "--version" | "version" | "startup");
    if needs_com {
        let _com = match ComGuard::init() {
            Ok(g) => g,
            Err(e) => {
                emit_stderr(&format!("COM initialization failed: {e}\r\n"));
                return 1;
            }
        };
        return cli::run_cli(args, &WmiAcerBackend);
    }
    cli::run_cli(args, &WmiAcerBackend)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use crate::auto::{
        AutoConfig, AutoController, AutoDecision, CpuUsageSampler, TelemetrySample,
        compute_cpu_percent, decode_esif_power_mw, decode_esif_temp_dk, parse_auto_setting,
    };
    use crate::cli::{format_probe_report, format_status_json};
    use crate::hardware::{
        APGE_READ_NORMAL, APGE_READ_PERFORMANCE, APGE_READ_SILENT, APGE_WRITE_NORMAL,
        APGE_WRITE_PERFORMANCE, APGE_WRITE_SILENT, AcerBackend, BackendError, ChargeCapability,
        ChargeLimit, FanCapability, PowerSnapshot, SystemIdentity, ThermalMode, WmiAcerBackend,
        diagnose, release_fan_mapping, self_test_fan_roundtrip, set_charge_limit, set_thermal_mode,
    };
    use crate::scheduler::{
        build_boot_mode_task_xml, build_tray_task_xml, current_boot_mode_task,
        is_under_protected_program_files, parse_boot_mode_from_xml, task_exists,
        verify_admin_only_write_dacl, verify_live_com_scheduler_abi_roundtrip,
        verify_protected_executable, xml_escape,
    };
    use crate::win32::{FOLDERID_PROGRAM_FILES, current_user_sid_string, known_folder_path};
    use crate::wmi::{ComGuard, SafeVariant, WmiConnection};

    struct MockBackend {
        identity: SystemIdentity,
        apge_state: RefCell<Result<u64, BackendError>>,
        apge_write_rc: u64,
        apge_stick: bool,
        ac_online: Option<bool>,
        qa_active: bool,
        launch_rc: u64,
        battery_state: RefCell<Result<u8, BackendError>>,
        battery_stick: bool,
        gaming_present: bool,
        generic_present: bool,
        writes: RefCell<Vec<u64>>,
    }

    impl MockBackend {
        fn swift_go_verified() -> Self {
            Self {
                identity: SystemIdentity {
                    manufacturer: "Acer".to_string(),
                    model: "Swift SFG16-71".to_string(),
                    bios_version: "V1.21".to_string(),
                },
                apge_state: RefCell::new(Ok(APGE_READ_NORMAL)),
                apge_write_rc: 0,
                apge_stick: true,
                ac_online: Some(true),
                qa_active: false,
                launch_rc: 0,
                battery_state: RefCell::new(Ok(1)),
                battery_stick: true,
                gaming_present: true,
                generic_present: true,
                writes: RefCell::new(Vec::new()),
            }
        }
    }

    impl AcerBackend for MockBackend {
        fn read_identity(&self) -> Result<SystemIdentity, String> {
            Ok(self.identity.clone())
        }

        fn read_power(&self) -> PowerSnapshot {
            PowerSnapshot {
                ac_online: self.ac_online,
                battery_percent: Some(80),
                has_battery: true,
            }
        }

        fn wmi_class_present(&self, class_name: &str) -> bool {
            match class_name {
                "AcerGamingFunction" => self.gaming_present,
                "AcerGenericMethod" => self.generic_present,
                _ => false,
            }
        }

        fn read_apge_raw(&self) -> Result<u64, BackendError> {
            self.apge_state.borrow().clone()
        }

        fn qa_agent_active(&self) -> Result<bool, String> {
            Ok(self.qa_active)
        }

        fn write_apge_raw(&self, input: u64) -> Result<u64, BackendError> {
            self.writes.borrow_mut().push(input);
            if matches!(input, 0x0001_01FF_FFFF_FF01 | 0x0001_00FF_FFFF_FF01) {
                return Ok(self.launch_rc);
            }
            if self.apge_write_rc != 0 {
                return Ok(self.apge_write_rc);
            }
            if self.apge_stick {
                let next = match input {
                    APGE_WRITE_NORMAL => APGE_READ_NORMAL,
                    APGE_WRITE_SILENT => APGE_READ_SILENT,
                    APGE_WRITE_PERFORMANCE => APGE_READ_PERFORMANCE,
                    other => 0x0006_0000 | (((other >> 16) & 0xFF) << 8),
                };
                *self.apge_state.borrow_mut() = Ok(next);
            }
            Ok(0)
        }

        fn read_battery_health_byte(&self) -> Result<u8, BackendError> {
            self.battery_state.borrow().clone()
        }

        fn write_battery_health_byte(&self, status: u8) -> Result<(), BackendError> {
            if self.battery_stick {
                *self.battery_state.borrow_mut() = Ok(status);
            }
            Ok(())
        }

        fn sleep_ms(&self, _ms: u64) {}
    }

    #[test]
    fn thermal_mode_and_charge_limit_protocol_constants_match_reversing_spec() {
        assert_eq!(ThermalMode::Normal.write_input(), 0x0000_0007);
        assert_eq!(ThermalMode::Silent.write_input(), 0x0002_0007);
        assert_eq!(ThermalMode::Performance.write_input(), 0x0003_0007);
        assert_eq!(ThermalMode::from_readback(0x0006_0000), Some(ThermalMode::Normal));
        assert_eq!(ThermalMode::from_readback(0x0006_0200), Some(ThermalMode::Silent));
        assert_eq!(
            ThermalMode::from_readback(0x0006_0300),
            Some(ThermalMode::Performance)
        );
        assert_eq!(ThermalMode::from_readback(0x0006_0400), None);
        assert_eq!(ThermalMode::parse("quiet"), Some(ThermalMode::Silent));
        assert_eq!(ThermalMode::parse("perf"), Some(ThermalMode::Performance));

        assert_eq!(ChargeLimit::Limit80.wmi_status_byte(), 1);
        assert_eq!(ChargeLimit::Full100.wmi_status_byte(), 0);
        assert_eq!(ChargeLimit::from_wmi_byte(1), Some(ChargeLimit::Limit80));
        assert_eq!(ChargeLimit::from_wmi_byte(0), Some(ChargeLimit::Full100));
        assert_eq!(ChargeLimit::from_wmi_byte(2), None);
        assert_eq!(ChargeLimit::parse("80%"), Some(ChargeLimit::Limit80));
        assert_eq!(ChargeLimit::parse("100"), Some(ChargeLimit::Full100));
    }

    #[test]
    fn tier1_diagnosis_auto_enables_unverified_acer_with_matching_signature_zero_writes() {
        let mut mock = MockBackend::swift_go_verified();
        mock.identity.model = "Aspire A515-58P".to_string();
        *mock.apge_state.borrow_mut() = Ok(APGE_READ_SILENT);

        let probe = diagnose(&mock);
        assert!(probe.writes_empty_check(&mock));
        assert!(probe.identity.is_acer());
        assert!(!probe.identity.is_verified_model());
        assert_eq!(
            probe.fan,
            FanCapability::Supported {
                mode: ThermalMode::Silent,
                raw: APGE_READ_SILENT,
                verified_model: false,
            }
        );
        assert_eq!(
            probe.charge,
            ChargeCapability::Supported {
                limit: ChargeLimit::Limit80,
                raw_byte: 1,
            }
        );

        // Switching mode works out of the box and verifies readback
        let confirmed = set_thermal_mode(&mock, ThermalMode::Performance, false).unwrap();
        assert_eq!(confirmed, ThermalMode::Performance);
        assert_eq!(mock.read_apge_raw().unwrap(), APGE_READ_PERFORMANCE);
    }

    #[test]
    fn nitro_or_predator_without_apge_keeps_battery_working_and_blocks_fan_writes() {
        let mut mock = MockBackend::swift_go_verified();
        mock.identity.model = "Predator PHN16-71".to_string();
        *mock.apge_state.borrow_mut() = Err(BackendError::NotPresent("not found".to_string()));

        let probe = diagnose(&mock);
        assert!(!probe.fan.is_writable_auto());
        assert!(probe.charge.is_writable_auto());
        assert!(probe.has_gaming_function);

        // Fan write must be safely blocked without --force
        assert!(set_thermal_mode(&mock, ThermalMode::Silent, false).is_err());
        assert!(mock.writes.borrow().is_empty());

        // Battery charge limit still works smoothly
        let limit = set_charge_limit(&mock, ChargeLimit::Full100, false).unwrap();
        assert_eq!(limit, ChargeLimit::Full100);
    }

    #[test]
    fn unrecognized_apge_signature_stays_readonly_and_readback_mismatch_fails() {
        let mut mock = MockBackend::swift_go_verified();
        mock.identity.model = "Swift SFG14-73".to_string();
        *mock.apge_state.borrow_mut() = Ok(0x0006_0400); // hypothetical Eco mode

        let probe = diagnose(&mock);
        assert_eq!(
            probe.fan,
            FanCapability::UnrecognizedSignature { raw: 0x0006_0400 }
        );
        assert!(!probe.fan.is_writable_auto());
        assert!(set_thermal_mode(&mock, ThermalMode::Normal, false).is_err());

        // Non-sticking write fails readback check
        let mut sticky_fail = MockBackend::swift_go_verified();
        sticky_fail.apge_stick = false;
        assert!(set_thermal_mode(&sticky_fail, ThermalMode::Silent, false).is_err());

        // Non-zero firmware uiOutput fails cleanly
        let mut reject = MockBackend::swift_go_verified();
        reject.apge_write_rc = 5;
        assert!(set_thermal_mode(&reject, ThermalMode::Silent, false).is_err());
    }

    #[test]
    fn swift_ac_mode_sets_register_launch_manager_even_on_same_mode() {
        for mode in [ThermalMode::Normal, ThermalMode::Silent, ThermalMode::Performance] {
            let mut mock = MockBackend::swift_go_verified();
            mock.identity.bios_version = "V1.14".into();
            assert!(diagnose(&mock).supports_launch_manager_fix());
            assert!(mock.writes.borrow().is_empty());
            assert_eq!(set_thermal_mode(&mock, mode, false).unwrap(), mode);
            assert_eq!(*mock.writes.borrow(), [mode.write_input(), 0x0001_01FF_FFFF_FF01]);
            mock.qa_active = true;
            assert!(release_fan_mapping(&mock).is_err());
            assert_eq!(mock.writes.borrow().len(), 2);
            mock.qa_active = false;
            release_fan_mapping(&mock).unwrap();
            assert_eq!(mock.writes.borrow()[2], 0x0001_00FF_FFFF_FF01);
            assert_eq!(mock.read_apge_raw().unwrap(), mode.expected_readback());
        }
    }

    #[test]
    fn launch_manager_is_not_inferred_from_other_acer_signatures_or_forced() {
        for (model, bios, ac, raw) in [
            ("Swift SFG16-71", "V1.14", Some(false), APGE_READ_NORMAL),
            ("Swift SFG16-71", "V1.14", None, APGE_READ_NORMAL),
            ("Swift SFG16-71", "V1.14", Some(true), 0x0006_0100),
            ("Swift SFG16-71X", "V1.14", Some(true), APGE_READ_NORMAL),
            ("Swift SFG16-71", "V1.15", Some(true), APGE_READ_NORMAL),
        ] {
            let mut mock = MockBackend::swift_go_verified();
            mock.identity.model = model.into();
            mock.identity.bios_version = bios.into();
            mock.ac_online = ac;
            *mock.apge_state.borrow_mut() = Ok(raw);
            set_thermal_mode(&mock, ThermalMode::Silent, true).unwrap();
            assert_eq!(*mock.writes.borrow(), [APGE_WRITE_SILENT]);
        }
    }

    #[test]
    fn launch_manager_rejection_and_mode_mismatch_are_not_successes() {
        let mut mock = MockBackend::swift_go_verified();
        mock.identity.bios_version = "V1.14".into();
        mock.apge_stick = false;
        assert!(set_thermal_mode(&mock, ThermalMode::Silent, false).is_err());
        assert_eq!(*mock.writes.borrow(), [APGE_WRITE_SILENT]);
        mock.apge_stick = true;
        mock.launch_rc = 0xE1;
        let err = set_thermal_mode(&mock, ThermalMode::Silent, false).unwrap_err();
        assert!(err.contains("Launch Manager") && err.contains("0xE1"));
    }

    #[test]
    fn self_test_never_guesses_a_restore_selector() {
        let mock = MockBackend::swift_go_verified();
        for raw in [0x0006_0100, 0x0006_0400, 0x1_0006_0000, 0] {
            *mock.apge_state.borrow_mut() = Ok(raw);
            assert!(self_test_fan_roundtrip(&mock).is_err());
            assert!(mock.writes.borrow().is_empty());
        }
    }

    #[test]
    fn tier2_self_test_writes_alternate_verifies_and_restores_original_mode() {
        let mock = MockBackend::swift_go_verified();
        *mock.apge_state.borrow_mut() = Ok(APGE_READ_PERFORMANCE);

        let report = self_test_fan_roundtrip(&mock).unwrap();
        assert_eq!(report.original_raw, APGE_READ_PERFORMANCE);
        assert_eq!(report.tested_mode, ThermalMode::Silent);
        assert!(report.write_ok);
        assert!(report.readback_matched);
        assert!(report.restored_ok);
        assert_eq!(report.restored_raw, Some(APGE_READ_PERFORMANCE));
        assert_eq!(mock.read_apge_raw().unwrap(), APGE_READ_PERFORMANCE);
        assert_eq!(
            *mock.writes.borrow(),
            vec![APGE_WRITE_SILENT, APGE_WRITE_PERFORMANCE]
        );
    }

    #[test]
    fn scheduler_xml_escapes_paths_and_roundtrips_boot_mode() {
        assert_eq!(xml_escape(r#"C:\A&B\<Test>"#), r#"C:\A&amp;B\&lt;Test&gt;"#);

        let tray_xml = build_tray_task_xml(r"C:\Program Files\AcerLight\AcerLight.exe");
        assert!(tray_xml.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(tray_xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(tray_xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));

        let boot_xml =
            build_boot_mode_task_xml(r"C:\Tools\AcerLight.exe", ThermalMode::Normal);
        assert!(boot_xml.contains("<UserId>S-1-5-18</UserId>"));
        assert!(boot_xml.contains("<BootTrigger>"));
        assert_eq!(parse_boot_mode_from_xml(&boot_xml), Some(ThermalMode::Normal));
    }

    #[test]
    fn probe_and_json_formatters_render_clean_output() {
        let mock = MockBackend::swift_go_verified();
        let probe = diagnose(&mock);
        let report = format_probe_report(&probe, true);
        assert!(report.contains("Swift SFG16-71"));
        assert!(report.contains("Charge=READY | ThermalMode=READY"));

        let json = format_status_json(&probe);
        assert!(json.contains("\"thermalMode\": \"normal\""));
        assert!(json.contains("\"chargeLimit\": 80"));
        assert!(json.contains("\"thermalWritable\": true"));
    }

    #[test]
    fn live_windows_com_wmi_and_variant_abi_work_on_this_machine() {
        let _com = ComGuard::init().expect("COM init");

        // 1. Verify SafeVariant conversions (u8, u8[], i32, BSTR uint64)
        let v_u8 = SafeVariant::from_u8(1);
        assert_eq!(v_u8.as_u64(), Some(1));

        let v_arr = SafeVariant::from_u8_slice(&[1, 0, 7, 255]).unwrap();
        assert_eq!(v_arr.as_u8_vec(), Some(vec![1, 0, 7, 255]));
        assert_eq!(v_arr.as_u64(), Some(1));

        let v_i32 = SafeVariant::from_i32(7);
        assert_eq!(v_i32.as_u64(), Some(7));

        let v_u64_bstr = SafeVariant::from_bstr("196615").unwrap();
        assert_eq!(v_u64_bstr.as_u64(), Some(0x0003_0007));

        // 2. Verify live COM WMI query against root\CIMV2 (Win32_ComputerSystem + Win32_BIOS)
        let identity = WmiAcerBackend.read_identity().expect("read_identity");
        assert!(!identity.manufacturer.is_empty());
        assert_ne!(identity.manufacturer, "Unknown");
        assert!(!identity.model.is_empty());

        // 3. Verify live IWbemClassObject::GetMethod + SpawnInstance + Put on built-in Win32_Process.Create
        let cim = WmiConnection::connect(r"\\.\root\CIMV2").expect("connect CIMV2");
        let cls = cim.get_object("Win32_Process").expect("GetObject Win32_Process");
        let in_params = cls
            .spawn_method_in_params("Create")
            .expect("GetMethod/SpawnInstance")
            .expect("Create has in_params");
        let mut cmd_var = SafeVariant::from_bstr("noop.exe").unwrap();
        in_params
            .put_variant("CommandLine", &mut cmd_var)
            .expect("Put CommandLine");
        assert_eq!(
            in_params.get_string("CommandLine").unwrap().as_deref(),
            Some("noop.exe")
        );

        // 4. Verify live CIM_UINT32 (VT_I4) & CIM_UINT8[] (VT_ARRAY|VT_UI1) Put on built-in root\default:StdRegProv
        let def_ns = WmiConnection::connect(r"\\.\root\default").expect("connect root\\default");
        let reg_cls = def_ns
            .get_object("StdRegProv")
            .expect("GetObject StdRegProv");
        let reg_in = reg_cls
            .spawn_method_in_params("SetBinaryValue")
            .expect("GetMethod SetBinaryValue")
            .expect("SetBinaryValue has in_params");
        reg_in
            .put_u32("hDefKey", 0x8000_0001)
            .expect("Put CIM_UINT32 hDefKey");
        reg_in
            .put_u8_slice("uValue", &[1, 0, 0, 0, 0])
            .expect("Put CIM_UINT8[] uValue");
        assert_eq!(reg_in.get_u64("hDefKey").unwrap(), Some(0x8000_0001));
        assert_eq!(
            reg_in.get_u8_vec("uValue").unwrap(),
            Some(vec![1, 0, 0, 0, 0])
        );
    }

    #[test]
    fn live_windows_task_scheduler_com_and_known_folder_apis_work() {
        // Verify Task Scheduler 2.0 COM ABI (CoCreateInstance + Connect + GetFolder + GetTask)
        // both when the thread already initialized STA and on a fresh MTA worker thread.
        let _com = ComGuard::init().expect("STA COM init");
        assert!(!task_exists("__AcerLight_NonExistent_UnitTest_Task__"));
        let _ = current_boot_mode_task();

        let worker_ok = std::thread::spawn(|| {
            let _mta = ComGuard::init_mta().expect("MTA COM init");
            !task_exists("__AcerLight_NonExistent_UnitTest_Task_MTA__")
        })
        .join()
        .expect("MTA worker thread");
        assert!(worker_ok);

        // Verify OS-authoritative Program Files lookup & current user SID string.
        let pf = known_folder_path(&FOLDERID_PROGRAM_FILES).expect("FOLDERID_ProgramFiles");
        assert!(pf.is_dir());
        let sid = current_user_sid_string().expect("current_user_sid_string");
        assert!(sid.starts_with("S-1-5-"));

        // Verify live IRegisteredTask::get_Xml + ITaskFolder::RegisterTask/DeleteTask ABI.
        verify_live_com_scheduler_abi_roundtrip().expect("COM Task Scheduler ABI roundtrip");
    }

    #[test]
    fn sec01_path_and_dacl_validation_enforces_program_files_and_admin_only_write() {
        let pf = known_folder_path(&FOLDERID_PROGRAM_FILES).expect("Program Files");
        verify_admin_only_write_dacl(&pf).expect("Program Files root must pass admin-only ACL check");

        let cmd_exe = std::path::Path::new(r"C:\Windows\System32\cmd.exe");
        verify_admin_only_write_dacl(cmd_exe)
            .expect("System32\\cmd.exe must pass admin-only ACL check");
        // System32 is not under Program Files -> must be rejected by verify_protected_executable
        assert!(!is_under_protected_program_files(cmd_exe));
        assert!(verify_protected_executable(cmd_exe).is_err());

        // UNC path must always be rejected
        let unc = std::path::Path::new(r"\\localhost\C$\Program Files\AcerLight\AcerLight.exe");
        assert!(!is_under_protected_program_files(unc));
        assert!(verify_protected_executable(unc).is_err());

        // User-writable %TEMP% file must fail BOTH Program Files and admin-only ACL checks
        let tmp_file = std::env::temp_dir().join(format!(
            "acerlight_sec01_test_{}.tmp",
            std::process::id()
        ));
        std::fs::write(&tmp_file, b"test").expect("create temp test file");
        let dacl_res = verify_admin_only_write_dacl(&tmp_file);
        let prot_res = verify_protected_executable(&tmp_file);
        let _ = std::fs::remove_file(&tmp_file);
        assert!(
            dacl_res.is_err(),
            "User-writable temp file must fail admin-only ACL validation"
        );
        assert!(
            prot_res.is_err(),
            "Temp file must fail protected executable validation"
        );
    }

    #[test]
    fn auto_controller_promotes_on_sustained_load_and_ignores_short_spikes() {
        let cfg = AutoConfig::default();
        let mut ctrl = AutoController::new(ThermalMode::Normal, cfg);

        let idle = TelemetrySample {
            ac_online: Some(true),
            cpu_pct: Some(5.0),
            pkg_power_w: Some(4.5),
            tcpu_c: Some(36.0),
            esif_available: true,
        };
        let heavy_cpu = TelemetrySample {
            ac_online: Some(true),
            cpu_pct: Some(60.0),
            pkg_power_w: Some(20.0),
            tcpu_c: Some(65.0),
            esif_available: true,
        };
        let heavy_pkg = TelemetrySample {
            ac_online: Some(true),
            cpu_pct: Some(18.0),
            pkg_power_w: Some(30.0),
            tcpu_c: Some(70.0),
            esif_available: true,
        };
        let hot_tcpu = TelemetrySample {
            ac_online: Some(true),
            cpu_pct: Some(20.0),
            pkg_power_w: Some(20.0),
            tcpu_c: Some(80.0),
            esif_available: true,
        };

        // 1-tick spike then idle -> never promotes
        assert_eq!(ctrl.evaluate(&heavy_cpu), AutoDecision::Stay);
        assert_eq!(ctrl.evaluate(&idle), AutoDecision::Stay);

        // 2 consecutive heavy CPU ticks -> promotes to Performance
        assert_eq!(ctrl.evaluate(&heavy_cpu), AutoDecision::Stay);
        match ctrl.evaluate(&heavy_cpu) {
            AutoDecision::SwitchTo { target, .. } => assert_eq!(target, ThermalMode::Performance),
            other => panic!("expected promote on CPU, got {other:?}"),
        }

        // Verify package power alone (e.g. iGPU load) promotes after 2 ticks
        let mut ctrl_pwr = AutoController::new(ThermalMode::Normal, cfg);
        assert_eq!(ctrl_pwr.evaluate(&heavy_pkg), AutoDecision::Stay);
        match ctrl_pwr.evaluate(&heavy_pkg) {
            AutoDecision::SwitchTo { target, .. } => assert_eq!(target, ThermalMode::Performance),
            other => panic!("expected promote on PKG W, got {other:?}"),
        }

        // Verify temperature safety net promotes after 2 ticks
        let mut ctrl_temp = AutoController::new(ThermalMode::Normal, cfg);
        assert_eq!(ctrl_temp.evaluate(&hot_tcpu), AutoDecision::Stay);
        match ctrl_temp.evaluate(&hot_tcpu) {
            AutoDecision::SwitchTo { target, .. } => assert_eq!(target, ThermalMode::Performance),
            other => panic!("expected promote on TCPU, got {other:?}"),
        }
    }

    #[test]
    fn auto_controller_demotes_only_after_calm_and_cool_hold_or_immediately_on_battery() {
        let cfg = AutoConfig::default();
        let mut ctrl = AutoController::new(ThermalMode::Performance, cfg);

        let still_hot = TelemetrySample {
            ac_online: Some(true),
            cpu_pct: Some(5.0),
            pkg_power_w: Some(5.0),
            tcpu_c: Some(68.0),
            esif_available: true,
        };
        let calm_cool = TelemetrySample {
            ac_online: Some(true),
            cpu_pct: Some(6.0),
            pkg_power_w: Some(4.8),
            tcpu_c: Some(52.0),
            esif_available: true,
        };
        let brief_load = TelemetrySample {
            ac_online: Some(true),
            cpu_pct: Some(25.0),
            pkg_power_w: Some(18.0),
            tcpu_c: Some(58.0),
            esif_available: true,
        };

        // Hot CPU stays in Performance so strong fan flushes heat first
        for _ in 0..10 {
            assert_eq!(ctrl.evaluate(&still_hot), AutoDecision::Stay);
        }

        // Partial calm streak interrupted by brief load -> resets streak
        for _ in 0..5 {
            assert_eq!(ctrl.evaluate(&calm_cool), AutoDecision::Stay);
        }
        assert_eq!(ctrl.evaluate(&brief_load), AutoDecision::Stay);

        // Full 8 consecutive calm+cool ticks -> demotes to Normal
        for _ in 0..7 {
            assert_eq!(ctrl.evaluate(&calm_cool), AutoDecision::Stay);
        }
        match ctrl.evaluate(&calm_cool) {
            AutoDecision::SwitchTo { target, .. } => assert_eq!(target, ThermalMode::Normal),
            other => panic!("expected demote to Normal, got {other:?}"),
        }

        // Immediate demote on battery (DC), and never promotes on battery
        let mut ctrl_dc = AutoController::new(ThermalMode::Performance, cfg);
        let on_battery_heavy = TelemetrySample {
            ac_online: Some(false),
            cpu_pct: Some(90.0),
            pkg_power_w: Some(40.0),
            tcpu_c: Some(85.0),
            esif_available: true,
        };
        match ctrl_dc.evaluate(&on_battery_heavy) {
            AutoDecision::SwitchTo { target, .. } => assert_eq!(target, ThermalMode::Normal),
            other => panic!("expected immediate DC demote, got {other:?}"),
        }
        ctrl_dc.sync_mode(ThermalMode::Normal);
        for _ in 0..5 {
            assert_eq!(ctrl_dc.evaluate(&on_battery_heavy), AutoDecision::Stay);
        }
    }

    #[test]
    fn auto_controller_handles_cpu_only_fallback_and_initial_selection() {
        let cfg = AutoConfig::default();
        let mut ctrl = AutoController::new(ThermalMode::Normal, cfg);

        let cpu_only_load = TelemetrySample {
            ac_online: Some(true),
            cpu_pct: Some(45.0),
            pkg_power_w: None,
            tcpu_c: None,
            esif_available: false,
        };
        let cpu_only_idle = TelemetrySample {
            ac_online: Some(true),
            cpu_pct: Some(8.0),
            pkg_power_w: None,
            tcpu_c: None,
            esif_available: false,
        };

        assert_eq!(ctrl.choose_initial_mode(&cpu_only_idle), ThermalMode::Normal);
        assert_eq!(
            ctrl.choose_initial_mode(&cpu_only_load),
            ThermalMode::Performance
        );

        assert_eq!(ctrl.evaluate(&cpu_only_load), AutoDecision::Stay);
        match ctrl.evaluate(&cpu_only_load) {
            AutoDecision::SwitchTo { target, .. } => assert_eq!(target, ThermalMode::Performance),
            other => panic!("expected CPU-only promote, got {other:?}"),
        }
        ctrl.sync_mode(ThermalMode::Performance);

        // Missing all telemetry must NOT falsely demote
        let no_sensors = TelemetrySample {
            ac_online: Some(true),
            cpu_pct: None,
            pkg_power_w: None,
            tcpu_c: None,
            esif_available: false,
        };
        for _ in 0..10 {
            assert_eq!(ctrl.evaluate(&no_sensors), AutoDecision::Stay);
        }

        // Silent mode aligns back to Normal baseline
        let mut ctrl_silent = AutoController::new(ThermalMode::Silent, cfg);
        match ctrl_silent.evaluate(&cpu_only_idle) {
            AutoDecision::SwitchTo { target, .. } => assert_eq!(target, ThermalMode::Normal),
            other => panic!("expected Silent -> Normal baseline, got {other:?}"),
        }
    }

    #[test]
    fn auto_telemetry_math_and_settings_parser_are_exact() {
        // GetSystemTimes: kernel includes idle. Total=200 (150 kernel + 50 user), idle=100 -> 50% busy
        let pct = compute_cpu_percent((1000, 2000, 500), (1100, 2150, 550)).unwrap();
        assert!((pct - 50.0).abs() < 0.01);
        assert_eq!(compute_cpu_percent((100, 100, 0), (200, 200, 0)), Some(0.0));
        assert_eq!(compute_cpu_percent((100, 200, 50), (100, 200, 50)), None);

        // Live Win32 GetSystemTimes sanity check
        let mut sampler = CpuUsageSampler::new();
        assert_eq!(sampler.sample(), None);
        std::thread::sleep(std::time::Duration::from_millis(30));
        if let Some(live_pct) = sampler.sample() {
            assert!((0.0..=100.0).contains(&live_pct));
        }

        // ESIF decoders
        assert!((decode_esif_temp_dk(3082).unwrap() - 35.0).abs() < 0.01);
        assert_eq!(decode_esif_temp_dk(0), None);
        assert_eq!(decode_esif_temp_dk(9999), None);
        assert!((decode_esif_power_mw(6466).unwrap() - 6.466).abs() < 0.001);
        assert_eq!(decode_esif_power_mw(999_999), None);

        // Settings parser
        assert!(parse_auto_setting("auto_mode=normal-performance\r\n"));
        assert!(parse_auto_setting("# comment\nauto_mode = ON\n"));
        assert!(!parse_auto_setting("auto_mode=off\r\n"));
        assert!(!parse_auto_setting(""));
    }

    trait ProbeMockExt {
        fn writes_empty_check(&self, mock: &MockBackend) -> bool;
    }

    impl ProbeMockExt for crate::hardware::HardwareProbe {
        fn writes_empty_check(&self, mock: &MockBackend) -> bool {
            mock.writes.borrow().is_empty()
        }
    }
}
