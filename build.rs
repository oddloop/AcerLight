use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=res/app.rc");
    println!("cargo:rerun-if-changed=res/app.manifest");
    println!("cargo:rerun-if-changed=assets/app.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let rc_path = manifest_dir.join("res").join("app.rc");
    let res_path = out_dir.join("app.res");

    let Some((rc_exe, inc_um, inc_shared)) = find_windows_sdk_rc() else {
        panic!(
            "Windows 10/11 SDK rc.exe not found. Install Windows SDK via Visual Studio Build Tools."
        );
    };

    let status = Command::new(&rc_exe)
        .arg("/nologo")
        .arg(format!("/I{}", inc_um.display()))
        .arg(format!("/I{}", inc_shared.display()))
        .arg("/fo")
        .arg(&res_path)
        .arg(&rc_path)
        .status()
        .expect("Failed to execute rc.exe");

    if !status.success() {
        panic!("rc.exe failed with exit status: {status}");
    }

    println!("cargo:rustc-link-arg-bin=AcerLight={}", res_path.display());
    println!("cargo:rustc-link-arg-bin=AcerLight=/DEBUG:NONE");
}

fn find_windows_sdk_rc() -> Option<(PathBuf, PathBuf, PathBuf)> {
    let pf86 =
        env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".to_string());
    let kits_root = Path::new(&pf86).join("Windows Kits").join("10");
    let bin_root = kits_root.join("bin");
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86") => "x86",
        _ => "x64",
    };

    let mut versions: Vec<(Vec<u32>, String)> = fs::read_dir(&bin_root)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let parts: Option<Vec<u32>> = name.split('.').map(|p| p.parse::<u32>().ok()).collect();
            parts.filter(|v| v.len() == 4).map(|v| (v, name))
        })
        .collect();

    versions.sort_by(|a, b| b.0.cmp(&a.0));

    for (_, ver) in versions {
        let rc = bin_root.join(&ver).join(arch).join("rc.exe");
        let inc_um = kits_root.join("Include").join(&ver).join("um");
        let inc_shared = kits_root.join("Include").join(&ver).join("shared");
        if rc.is_file() && inc_um.is_dir() && inc_shared.is_dir() {
            return Some((rc, inc_um, inc_shared));
        }
    }

    None
}
