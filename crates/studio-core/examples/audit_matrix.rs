use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
};
use studio_core::{Document, export::Target};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn smoke(exe: &Path) -> Result<String> {
    let output = Command::new(exe).arg("--smoke").output()?;
    if !output.status.success() {
        return Err(format!("smoke failed: {:?}", output.status).into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_string())
}
fn main() -> Result<()> {
    let root = PathBuf::from(std::env::var("AUDIT_OUT")?);
    let demo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/tutorial");
    let origin = root.join("Main.rui");
    let stop = AtomicBool::new(false);
    fs::create_dir_all(&root)?;
    let mut doc = Document::open(
        &origin,
        "Window Demo \"VERSION_A\" { Column { Label \"A\" } }",
    )?;
    let first = doc.sources()?.export()?;
    let original = first
        .build(Target::Host, &stop)
        .map_err(|e| format!("{e} {}", first.log_tail()))?;
    println!("R01 initial {}", smoke(&original)?);
    doc.edit_source("Window Demo \"VERSION_B\" { Column { Label \"B\" } }".into());
    let second = doc.sources()?.export()?;
    let cfg = second.dir.join(".cargo");
    fs::create_dir(&cfg)?;
    fs::write(
        cfg.join("config.toml"),
        "[build]\ntarget = \"x86_64-unknown-linux-gnu\"\n",
    )?;
    // Same host CPU. Configure target explicitly in this snapshot.
    let published = second
        .build(Target::Host, &stop)
        .map_err(|e| format!("{e} {}", second.log_tail()))?;
    let actual = root.join("Main.rui-build/target/x86_64-unknown-linux-gnu/release/rui-app");
    println!("R01 compiled {}", smoke(&actual)?);
    println!("R01 published {}", smoke(&published)?);
    println!(
        "R01 published_matches_A={} published_matches_B={}",
        fs::read(&published)? == fs::read(&original)?,
        fs::read(&published)? == fs::read(&actual)?
    );
    if fs::read(&published)? != fs::read(&actual)? || !smoke(&published)?.contains("VERSION_B") {
        return Err("wrong snapshot".into());
    }
    for name in [
        "Greeting", "Clear", "Level", "Panel", "Signal", "second", "Actions",
    ] {
        let src = match name {
            "Greeting" => PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../examples/greeting/src/greeting/view.rui"),
            "second" => PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../examples/greeting/src/second/view.rui"),
            _ => demo.join(format!("{name}.rui")),
        };
        let mut payload = Document::open(src, "")?.sources()?;
        payload.origin = origin.clone();
        let p = payload.export()?;
        match p.build(Target::Host, &stop) {
            Ok(exe) => println!("R02 {name} {}", smoke(&exe)?),
            Err(e) => return Err(format!("R02 {name} {e}\n{}", p.log_tail()).into()),
        }
    }
    Ok(())
}
