fn main() -> Result<(), Box<dyn std::error::Error>> {
    slint_build::compile("ui/app-window.slint")?;
    compile_windows_resources()?;
    Ok(())
}

#[cfg(windows)]
fn compile_windows_resources() -> Result<(), Box<dyn std::error::Error>> {
    use std::path::PathBuf;

    println!("cargo:rerun-if-changed=resources/windows/app.rc");
    println!("cargo:rerun-if-changed=assets/app.ico");

    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let rc_path = manifest_dir.join("resources/windows/app.rc");
    let out_path = PathBuf::from(std::env::var("OUT_DIR")?).join("quota-dock.res");

    if run_resource_compiler(
        "rc.exe",
        &["/nologo", "/fo"],
        &out_path,
        &rc_path,
        &manifest_dir,
    )? || run_resource_compiler(
        "llvm-rc.exe",
        &["/nologo", "/fo"],
        &out_path,
        &rc_path,
        &manifest_dir,
    )? || run_windres(&out_path, &rc_path, &manifest_dir)?
    {
        println!("cargo:rustc-link-arg-bin=quota-dock={}", out_path.display());
        Ok(())
    } else {
        Err(
            "no Windows resource compiler found; install rc.exe, llvm-rc.exe, or windres.exe"
                .into(),
        )
    }
}

#[cfg(not(windows))]
fn compile_windows_resources() -> Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

#[cfg(windows)]
fn run_resource_compiler(
    program: &str,
    output_flag_prefix: &[&str],
    out_path: &std::path::Path,
    rc_path: &std::path::Path,
    working_dir: &std::path::Path,
) -> Result<bool, Box<dyn std::error::Error>> {
    let mut command = std::process::Command::new(program);
    command.current_dir(working_dir);
    for flag in output_flag_prefix {
        command.arg(flag);
    }
    command.arg(out_path).arg(rc_path);

    run_optional_command(command, program)
}

#[cfg(windows)]
fn run_windres(
    out_path: &std::path::Path,
    rc_path: &std::path::Path,
    working_dir: &std::path::Path,
) -> Result<bool, Box<dyn std::error::Error>> {
    let mut command = std::process::Command::new("windres.exe");
    command
        .current_dir(working_dir)
        .arg("--input")
        .arg(rc_path)
        .arg("--output")
        .arg(out_path)
        .arg("--output-format=coff");

    run_optional_command(command, "windres.exe")
}

#[cfg(windows)]
fn run_optional_command(
    mut command: std::process::Command,
    program: &str,
) -> Result<bool, Box<dyn std::error::Error>> {
    match command.status() {
        Ok(status) if status.success() => Ok(true),
        Ok(status) => Err(format!("{program} failed with status {status}").into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(Box::new(error)),
    }
}
