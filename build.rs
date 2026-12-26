use std::{env, fs, path::PathBuf, process::Command};

fn compiler() -> PathBuf {
    if let Some(rc) = env::var_os("RC") {
        return rc.into();
    }
    if let Some(path) = env::var_os("PATH").and_then(|path| {
        env::split_paths(&path)
            .map(|p| p.join("rc.exe"))
            .find(|p| p.is_file())
    }) {
        return path;
    }
    let sdk = env::var_os("WindowsSdkDir")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env::var_os("ProgramFiles(x86)").expect("Windows SDK required"))
                .join(r"Windows Kits\10")
        });
    fs::read_dir(sdk.join("bin"))
        .expect("Install the Windows SDK or set RC to rc.exe")
        .flatten()
        .map(|d| d.path().join("x64/rc.exe"))
        .filter(|p| p.is_file())
        .max()
        .expect("Windows x64 rc.exe required")
}

fn main() {
    println!("cargo:rerun-if-env-changed=RC");
    println!("cargo:rerun-if-env-changed=WindowsSdkDir");
    println!("cargo:rerun-if-changed=packaging/veyra.rc");
    println!("cargo:rerun-if-changed=assets/icons/veyra.ico");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let version = env!("CARGO_PKG_VERSION");
    let numeric = format!(
        "{}.{}.{}.0",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH")
    );
    let source = include_str!("packaging/veyra.rc")
        .replace("@version@", version)
        .replace("@numeric@", &numeric)
        .replace("@tuple@", &numeric.replace('.', ","))
        .replace("@company@", env!("CARGO_PKG_AUTHORS"))
        .replace("@description@", env!("CARGO_PKG_DESCRIPTION"));
    let rc = out.join("veyra.rc");
    let res = out.join("veyra.res");
    fs::write(&rc, source).expect("Cannot write Veyra resource script");
    let status = Command::new(compiler())
        .args(["/nologo", "/c65001", "/fo"])
        .arg(&res)
        .arg(rc)
        .status()
        .expect("Cannot run Windows resource compiler");
    assert!(status.success(), "rc.exe failed ({status})");
    println!("cargo:rustc-link-arg-bin=Veyra={}", res.display());
}
