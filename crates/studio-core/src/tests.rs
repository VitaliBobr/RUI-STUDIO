use super::*;
use std::fs;
const FORM: &str = include_str!("../../rui-compiler/tests/fixtures/greeting-short.rui");
struct Temp(PathBuf);
impl Temp {
    fn dir(s: &str) -> io::Result<Self> {
        let d = std::env::temp_dir().join(format!("rui-{s}-{}", std::process::id()));
        fs::create_dir(&d)?;
        Ok(Self(d))
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn edit_move_save_undo_external_change() -> io::Result<()> {
    let t = Temp::dir("edit")?;
    let path = t.0.join("view.rui");
    let raw = format!("\u{feff}// заголовок\r\n{}", FORM.replace('\n', "\r\n"));
    fs::write(&path, &raw)?;
    let mut doc = Document::open(&path, FORM)?;
    doc.save()?;
    assert_eq!(fs::read_to_string(&path)?, raw);
    let initial = doc.current.clone();
    doc.current.draft.move_to(2, 0);
    doc.update(initial.clone());
    assert!(doc.dirty());
    doc.undo();
    assert!(initial == doc.current);
    doc.redo();
    assert_eq!(doc.current.draft.selected, Some(0));
    doc.save()?;
    let prev = fs::read_to_string(&path)?;
    assert!(prev.starts_with("\u{feff}// заголовок\r\n"));
    doc.undo();
    fs::write(doc.rust_path(), "// external")?;
    assert!(doc.save().is_err());
    assert_eq!(fs::read_to_string(&path)?, prev);
    assert_eq!(fs::read_to_string(doc.rust_path())?, "// external");
    Ok(())
}
#[test]
fn source_error_keeps_form_and_blocks_save() -> io::Result<()> {
    let t = Temp::dir("source")?;
    let path = t.0.join("X.rui");
    let mut doc = Document::open(&path, FORM)?;
    doc.edit_source(FORM.replace("Как вас зовут?", "Имя?"));
    let old = doc.current.draft.clone();
    doc.edit_source("Window Test {".into());
    assert!(doc.current.error.is_some());
    assert!(old == doc.current.draft);
    assert!(doc.save().is_err() && !path.exists());
    doc.undo();
    assert!(doc.current.valid());
    doc.save()?;
    assert!(fs::read_to_string(path)?.contains("Имя?"));
    Ok(())
}
#[test]
fn create_method_as_one_edit_and_keep_body() -> io::Result<()> {
    let t = Temp::dir("handler")?;
    let mut d = Document::open(t.0.join("demo.rui"), FORM)?;
    let first = d.current.clone();
    let pos = d.handler(2)?;
    assert!(!pos.created);
    assert!(first == d.current);
    d.current.draft.insert(Kind::Button, 1);
    d.update(first);
    d.edit_rust(format!(
        "{}\n// fn button_1_click(&mut self) {{}}\n",
        d.current.rust
    ));
    let before = d.current.clone();
    let pos = d.handler(1)?;
    assert!(pos.created);
    assert!(
        d.current
            .rust
            .lines()
            .nth(pos.line - 1)
            .is_some_and(|s| s.contains("fn button_1_click"))
    );
    assert!(d.current.source.contains("-> button_1_click"));
    d.undo();
    assert!(d.current == before);
    d.redo();
    let own = d.current.rust.replace(
        "// Добавьте действие кнопки",
        "self.ui.result.set_text(\"Да\");",
    );
    d.edit_rust(own.clone());
    assert!(!d.handler(1)?.created);
    assert_eq!(d.current.rust, own);
    d.save()?;
    let reopened = Document::open(d.path(), FORM)?;
    assert_eq!(reopened.current.rust, own);
    assert_eq!(reopened.current.source, d.current.source);
    Ok(())
}
#[test]
fn malformed_rust_never_partially_adds_action() -> io::Result<()> {
    let t = Temp::dir("broken")?;
    let mut d = Document::open(t.0.join("X.rui"), FORM)?;
    let old = d.current.clone();
    d.current.draft.add(Kind::Button);
    d.update(old);
    d.edit_rust("impl Form {".into());
    let old = d.current.clone();
    assert!(d.handler(4).is_err());
    assert!(old == d.current);
    Ok(())
}

#[test]
fn export_is_self_contained_and_never_replaces_a_project() -> io::Result<()> {
    let t = Temp::dir("export")?;
    let d = Document::open(t.0.join("Greeting.rui"), FORM)?;
    let source = d.sources()?;
    let p = source.export()?;
    let other = source.export()?;
    assert_ne!(p.dir, other.dir);
    assert_eq!(
        fs::read_to_string(p.dir.join("src/greeting/view.rui"))?,
        FORM
    );
    assert!(p.dir.join("crates/rui-compiler/src/syntax.rs").is_file());
    assert!(
        p.dir
            .join("crates/rui-compiler/src/syntax/indent.rs")
            .is_file()
    );
    assert!(!fs::read_to_string(p.dir.join("Cargo.toml"))?.contains("studio-core"));
    assert!(
        p.build(
            export::Target::Host,
            &std::sync::atomic::AtomicBool::new(true)
        )
        .is_err()
    );
    assert!(!p.dir.join("dist").exists());
    Ok(())
}
#[test]
#[ignore = "runs Cargo against the exported snapshot"]
fn exported_application() -> io::Result<()> {
    use std::{process::Command, sync::atomic::AtomicBool};
    let t = Temp::dir("application")?;
    let mut doc = Document::open(t.0.join("my demo.rui"), FORM)?;
    let prev = doc.current.clone();
    doc.current.draft.insert(Kind::Button, 1);
    doc.current.draft.plan.title = "Проверка IDE".into();
    doc.update(prev);
    doc.handler(1)?;
    doc.edit_rust(doc.current.rust.replace(
        "// Добавьте действие кнопки",
        "self.ui.result.set_text(\"Новый метод\");",
    ));
    doc.save()?;
    let project = doc.sources()?.export()?;
    let stop = AtomicBool::new(false);
    let exe = project
        .build(export::Target::Host, &stop)
        .map_err(|e| io::Error::other(format!("{e}\n{}", project.log_tail())))?;
    let out = Command::new(exe).arg("--smoke").output()?;
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("Проверка IDE · элементов 5"));
    doc.edit_rust("impl Form { fn invalid( ".into());
    let broken = doc.sources()?.export()?;
    assert!(broken.build(export::Target::Host, &stop).is_err());
    assert!(!broken.dir.join("dist").exists());
    assert!(broken.log_tail().contains("error"));
    Ok(())
}

#[test]
fn recover_interrupted_pair() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(path) = std::env::var_os("RUI_TEST_STOP_PAIR") {
        let mut doc = Document::open(path, "")?;
        doc.handler(0)?;
        doc.save()?;
        return Err("interruption hook did not fire".into());
    }
    let t = Temp::dir("power")?;
    let path = t.0.join("Recovery.rui");
    let mut doc = Document::open(
        path.clone(),
        "Window Demo {\n Column {\n Button save \"Save\"\n }\n}",
    )?;
    doc.save()?;
    let status = std::process::Command::new(std::env::current_exe()?)
        .args(["--exact", "tests::recover_interrupted_pair"])
        .env("RUI_TEST_STOP_PAIR", &path)
        .status()?;
    assert_eq!(status.code(), Some(86));
    let old = fs::read_to_string(&path)?;
    assert!(!old.contains("save_click"));
    assert!(fs::read_to_string(doc.rust_path())?.contains("fn save_click"));
    fs::write(&path, "external")?;
    assert!(Document::open(&path, "").is_err());
    assert_eq!(fs::read_to_string(&path)?, "external");
    fs::write(&path, old)?;
    let recovered = Document::open(&path, "")?;
    assert!(recovered.current.source.contains("-> save_click"));
    assert!(recovered.current.rust.contains("fn save_click"));
    assert!(!path.with_added_extension("pending").exists());
    Ok(())
}

#[test]
fn typed_event_and_manifest() -> Result<(), Box<dyn std::error::Error>> {
    let t = Temp::dir("typed")?;
    let mut d = Document::open(
        t.0.join("Demo.rui"),
        "Window Demo { Button save \"OK\" -> apply(event) }",
    )?;
    assert_eq!(d.preflight().err().map(|e| e.code), Some("E030"));
    assert!(d.handler(0)?.created);
    assert!(d.current.rust.contains("rui_runtime::ClickEvent"));
    d.preflight()?;
    d.save()?;
    assert!(d.sources()?.export()?.dir.join("rui.toml").is_file());
    fs::write(t.0.join("rui.toml"), "language = \"99.0\"")?;
    assert_eq!(d.preflight().err().map(|e| e.code), Some("E040"));
    Ok(())
}

#[test]
fn creates_and_opens_handlers_without_changing_other_event_bindings()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = Temp::dir("event-navigation")?;
    let mut doc = Document::open(
        dir.0.join("Demo.rui"),
        "Window Demo { TextBox entry on_change=edit }",
    )?;
    let changed = doc.event_handler(0, EventKind::Change)?;
    assert_eq!(changed.name, "edit");
    assert!(changed.created);
    let submitted = doc.event_handler(0, EventKind::Submit)?;
    assert_eq!(submitted.name, "entry_submit");
    assert!(submitted.created);
    assert!(doc.current.rust.contains("fn edit(&mut self)"));
    assert!(
        doc.current
            .rust
            .contains("fn entry_submit(&mut self, event: rui_runtime::SubmitEvent)")
    );
    assert!(
        doc.current
            .source
            .contains("on_change=edit on_submit=entry_submit(event)")
    );
    assert!(!doc.event_handler(0, EventKind::Change)?.created);
    assert!(!doc.event_handler(0, EventKind::Submit)?.created);
    assert!(doc.handler(0).is_err());
    doc.preflight()?;
    Ok(())
}

#[test]
fn metadata_survives_rename_and_reopen() -> io::Result<()> {
    let dir = Temp::dir("metadata")?;
    let path = dir.0.join("Demo.rui");
    let meta = path.with_added_extension("meta");
    let mut doc = Document::open(&path, "Window Demo { Label first }")?;
    doc.save()?;
    let before = fs::read_to_string(&meta)?;
    let snapshot = doc.current.clone();
    if let Some(node) = doc.current.draft.plan.children.first_mut() {
        node.name = Some("second".into());
    }
    doc.update(snapshot);
    doc.save()?;
    let renamed = fs::read_to_string(&meta)?;
    assert_eq!(before.replace("first", "second"), renamed);
    let mut reopened = Document::open(&path, "")?;
    reopened.save()?;
    assert_eq!(fs::read_to_string(&meta)?, renamed);
    fs::write(&meta, "external")?;
    reopened.save()?;
    assert!(reopened.metadata_warning.is_some());
    assert_eq!(fs::read_to_string(&meta)?, "external");
    fs::remove_file(meta)?;
    Document::open(path, "")?.validate()
}

#[test]
fn external_rust_survives_design_undo_and_concurrent_edits() -> io::Result<()> {
    let t = Temp::dir("external")?;
    let mut doc = Document::draft(
        t.0.join("main.rui"),
        "Window main\n    Label msg \"Привет\"",
        Some("fn original() {}"),
    )?;
    doc.save()?;
    doc.edit_source("Window main\n    Label msg \"Test\"".into());
    fs::write(doc.rust_path(), "fn external() {}")?;
    assert!(doc.refresh_logic()?);
    doc.undo();
    assert_eq!(doc.current.rust, "fn external() {}");
    doc.save()?;
    doc.edit_rust("fn local() {}".into());
    fs::write(doc.rust_path(), "fn newer() {}")?;
    assert!(doc.refresh_logic().is_err());
    assert!(doc.save().is_err());
    assert_eq!(fs::read_to_string(doc.rust_path())?, "fn newer() {}");
    Ok(())
}
