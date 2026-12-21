use std::{
    env, fs,
    io::{self, Write},
    process::ExitCode,
};

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let usage = "rui-cli check|verify|emit|convert <view.rui>";
    let action = args.next().ok_or(usage)?;
    let path = args.next().ok_or(usage)?;
    if args.next().is_some() {
        return Err(usage.into());
    }
    let path = std::path::PathBuf::from(path);
    let dir = path.parent().unwrap_or_else(|| std::path::Path::new("."));
    rui_compiler::check_version(dir)?;
    let source = fs::read_to_string(&path)?;
    let mut out = io::stdout().lock();
    match action.to_str() {
        Some("verify") => {
            let rust = if path.file_name().is_some_and(|s| s == "view.rui") {
                path.with_file_name("mod.rs")
            } else {
                path.with_extension("rs")
            };
            rui_compiler::check_methods(&source, &fs::read_to_string(rust)?)?;
            writeln!(out, "OK · RUI + Rust")?;
        }
        Some("check") => {
            let plan = rui_compiler::parse(&source)?;
            writeln!(
                out,
                "OK · {} · элементов {}",
                plan.name,
                plan.children.len()
            )?;
        }
        Some("convert") => out.write_all(rui_compiler::convert(&source)?.as_bytes())?,
        Some("emit") => out.write_all(rui_build::generate(&source)?.as_bytes())?,
        _ => return Err(usage.into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(io::stderr().lock(), "{e}");
            ExitCode::FAILURE
        }
    }
}
