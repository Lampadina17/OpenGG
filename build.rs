//! Bundle the Windows CPU helper and, with `gui`, prepare Tauri resources.

fn main() {
    build_cpu_helper();
    #[cfg(feature = "gui")]
    tauri_build::build()
}

fn build_cpu_helper() {
    println!("cargo:rerun-if-changed=tools/cpu-sensors/Cargo.toml");
    println!("cargo:rerun-if-changed=tools/cpu-sensors/src");
    println!("cargo:rerun-if-changed=tools/cpu-sensors/build.ps1");
    println!("cargo:rerun-if-changed=tools/cpu-sensors/THIRD-PARTY-NOTICES.txt");
    println!("cargo:rerun-if-changed=Cargo.lock");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if let Err(error) = prepare_cpu_helper() {
        // Fatal: a Windows binary without its bundled sensor helper is not autonomous.
        panic!("CPU sensor helper build failed: {error}");
    }
}

fn prepare_cpu_helper() -> std::io::Result<()> {
    use std::io::Write;
    let root = std::path::PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").ok_or_else(|| std::io::Error::other("Missing manifest directory"))?,
    );
    let out = std::path::PathBuf::from(
        std::env::var_os("OUT_DIR").ok_or_else(|| std::io::Error::other("Missing build output directory"))?,
    );
    let helper = out.join("cpu-sensors");
    let target = std::env::var("TARGET").map_err(std::io::Error::other)?;
    let status = std::process::Command::new("powershell.exe")
        // The nested build must produce an executable, not inherit cargo-clippy's driver.
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("CLIPPY_ARGS")
        .args(["-NoProfile", "-NonInteractive", "-File"])
        .arg(root.join("tools/cpu-sensors/build.ps1"))
        .arg("-OutputDirectory")
        .arg(&helper)
        .arg("-Target")
        .arg(target)
        .status()?;
    if !status.success() {
        return Err(std::io::Error::other("PowerShell helper build failed"));
    }
    let mut files = std::fs::read_dir(helper.join("payload-0.9.6"))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    files.sort();
    let mut generated = std::fs::File::create(out.join("cpu_sensor_bundle.rs"))?;
    writeln!(generated, "const SENSOR_FILES: &[(&str, &[u8])] = &[")?;
    for file in files {
        if file.is_file() {
            let name = file
                .file_name()
                .ok_or_else(|| std::io::Error::other("Invalid payload filename"))?
                .to_string_lossy();
            writeln!(generated, "({name:?}, include_bytes!({:?})),", file.to_string_lossy())?;
        }
    }
    writeln!(generated, "];")
}
