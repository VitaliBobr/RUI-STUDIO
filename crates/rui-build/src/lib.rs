//! Build-time entry point. Never writes source files.
pub use rui_compiler::generate;
use std::{env, fs, path::Path};

pub fn compile(module: &str) -> Result<(), Box<dyn std::error::Error>> {
    if !rui_compiler::valid_name(module) {
        return Err("Недопустимое имя каталога формы".into());
    }
    let path = Path::new("src").join(module).join("view.rui");
    println!("cargo::rerun-if-changed={}", path.display());
    println!("cargo::rerun-if-changed=rui.toml");
    rui_compiler::check_version(Path::new("."))?;
    let source = fs::read_to_string(&path)?;
    let logic = path.with_file_name("mod.rs");
    println!("cargo::rerun-if-changed={}", logic.display());
    let rust = fs::read_to_string(logic)?;
    rui_compiler::check_methods(&source, &rust).map_err(|e| format!("{} · {e}", path.display()))?;
    let code = generate(&source).map_err(|e| format!("{} · {e}", path.display()))?;
    let out = env::var_os("OUT_DIR").ok_or("Cargo не передал OUT_DIR")?;
    fs::write(Path::new(&out).join(format!("{module}.rs")), code)?;
    Ok(())
}
