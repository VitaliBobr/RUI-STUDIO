use super::*;
use egui_kittest::{Harness, kittest::Queryable};
#[test]
#[ignore = "requires a wgpu adapter"]
fn screenshot() -> Result<(), Box<dyn std::error::Error>> {
    let doc = signal_document(std::env::temp_dir().join("Signal.rui"))?;
    let mut h = harness(doc);
    let path = std::env::var("RUI_PREVIEW").unwrap_or_else(|_| "rui-preview.png".into());
    fn snap(
        h: &mut Harness<'_, Studio>,
        path: &std::path::Path,
    ) -> Result<(), Box<dyn std::error::Error>> {
        h.run();
        let image = h.render()?;
        image::imageops::crop_imm(&image, 8, 8, 1164, 724)
            .to_image()
            .save(path)?;
        Ok(())
    }
    let path = std::path::Path::new(&path);
    snap(&mut h, path)?;
    h.get_by_label("Код RUI").click();
    snap(&mut h, &path.with_extension("rui.png"))?;
    h.get_by_label("Дизайн").click();
    h.run();
    h.get_by_label("Открыть метод Rust").click();
    snap(&mut h, &path.with_extension("rust.png"))?;
    Ok(())
}
fn harness(doc: Document) -> Harness<'static, Studio> {
    let mut h = Harness::builder()
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(45)
        .with_render_cursor(false)
        .with_size([1180., 740.])
        .build_ui_state(
            |ui, s: &mut Studio| {
                rui_egui::configure(ui.ctx());
                s.commit();
                s.draw(ui);
            },
            Studio::new(doc),
        );
    h.run();
    h
}
#[test]
fn designer_interaction() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!("rui-interaction-{}.rui", std::process::id()));
    let doc = Document::open(&path, TEMPLATE)?;
    let mut h = harness(doc);
    h.get_by_label("Вниз").click();
    h.run();
    assert_eq!(h.state().doc.current.draft.selected, Some(3));
    h.get_by_label("Отменить").click();
    h.run();
    assert_eq!(h.state().doc.current.draft.selected, Some(2));
    h.get_by_label("Код RUI").click();
    h.run();
    assert!(h.state().tab == Tab::Source);
    h.get_by_label("Предпросмотр").click();
    h.run();
    h.get_by_label("Поздороваться").click();
    h.run();
    assert!(h.state().status.contains("greet_click()"));
    assert!(!h.state().doc.dirty());
    h.get_by_label("Дизайн").click();
    h.run();
    h.get_by_label("Вверх").click();
    h.run();
    h.get_by_label("Сохранить").click();
    h.run();
    let data = std::fs::read_to_string(&path)?;
    assert_eq!(studio_core::parse(&data)?, h.state().doc.current.draft.plan);
    std::fs::remove_file(path.with_extension("rs"))?;
    std::fs::remove_file(path)?;
    Ok(())
}

#[test]
fn inspector_creates_submit_handler_without_changing_change_handler()
-> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!("rui-event-nav-{}.rui", std::process::id()));
    let mut doc = Document::open(&path, "Window Demo { TextBox entry on_change=edited }")?;
    doc.current.draft.selected = Some(0);
    let mut h = harness(doc);
    h.get_by_label("Создать Rust: on_submit").click();
    h.run();
    assert!(h.state().tab == Tab::Rust);
    assert!(
        h.state()
            .doc
            .current
            .source
            .contains("on_change=edited on_submit=entry_submit(event)")
    );
    assert!(
        h.state()
            .doc
            .current
            .rust
            .contains("fn entry_submit(&mut self, event: rui_runtime::SubmitEvent)")
    );
    assert!(h.state().line.is_some());
    Ok(())
}

fn drag(h: &mut Harness<'_, Studio>, from: egui::Pos2, to: egui::Pos2) {
    let press = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    h.event(egui::Event::PointerMoved(from));
    h.event(press(from, true));
    h.step();
    h.event(egui::Event::PointerMoved(from.lerp(to, 0.2)));
    h.step();
    h.event(egui::Event::PointerMoved(to));
    h.step();
    h.event(press(to, false));
    h.run();
}
#[test]
fn drag_button_from_palette_and_open_handler() -> Result<(), Box<dyn std::error::Error>> {
    let doc = Document::open(std::env::temp_dir().join("drag-test.rui"), TEMPLATE)?;
    let mut h = harness(doc);
    let from = h.get_by_label("Добавить Button").rect().center();
    let to = h.get_by_label("Поздороваться").rect().left_top() + vec2(12., 4.);
    drag(&mut h, from, to);
    assert_eq!(h.state().doc.current.draft.plan.children.len(), 5);
    assert_eq!(h.state().doc.current.draft.selected, Some(2));
    h.get_by_label("Кнопка").click();
    h.step();
    h.get_by_label("Кнопка").click();
    h.run();
    assert!(h.state().tab == Tab::Rust);
    assert!(
        h.state()
            .doc
            .current
            .rust
            .contains("fn button_1_click(&mut self)")
    );
    assert!(h.state().doc.current.source.contains("-> button_1_click"));
    h.get_by_label("Отменить").click();
    h.run();
    assert!(!h.state().doc.current.rust.contains("button_1_click"));
    assert!(!h.state().doc.current.source.contains("button_1_click"));
    h.get_by_label("Отменить").click();
    h.run();
    assert_eq!(h.state().doc.current.source, TEMPLATE);
    Ok(())
}
#[test]
fn drag_existing_and_undo_once() -> Result<(), Box<dyn std::error::Error>> {
    let mut h = harness(Document::open(
        std::env::temp_dir().join("move-test.rui"),
        TEMPLATE,
    )?);
    let from = h.get_by_label("Поздороваться").rect().center();
    let to = h.get_by_label("Как вас зовут?").rect().left_top() + vec2(3., 1.);
    drag(&mut h, from, to);
    assert_eq!(h.state().doc.current.draft.selected, Some(0));
    h.get_by_label("Отменить").click();
    h.run();
    assert_eq!(h.state().doc.current.source, TEMPLATE);
    Ok(())
}
#[test]
fn edit_rui_through_keyboard() -> Result<(), Box<dyn std::error::Error>> {
    let mut h = harness(Document::open(
        std::env::temp_dir().join("editor-test.rui"),
        TEMPLATE,
    )?);
    h.get_by_label("Код RUI").click();
    h.run();
    h.get_by_label("Текст разметки RUI").click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.event(egui::Event::Paste(
        TEMPLATE.replace("Как вас зовут?", "Введите имя"),
    ));
    h.run();
    assert!(
        h.state().doc.current.valid(),
        "{:?}",
        h.state().doc.current.error
    );
    h.get_by_label("Дизайн").click();
    h.run();
    assert_eq!(
        h.state()
            .doc
            .current
            .draft
            .plan
            .children
            .first()
            .map(|n| n.text.as_str()),
        Some("Введите имя")
    );
    Ok(())
}

#[test]
#[ignore = "runs Cargo via the Studio build button, set RUI_PROBE_ARM for cross-compilation"]
fn build_button() -> Result<(), Box<dyn std::error::Error>> {
    use std::{
        fs,
        path::PathBuf,
        time::{Duration, Instant},
    };
    let arm = std::env::var_os("RUI_PROBE_ARM").is_some();
    let dest = std::env::var_os("RUI_PROBE_OUTPUT").map(PathBuf::from);
    let temp = std::env::temp_dir().join(format!("rui-probe-{}", std::process::id()));
    let dir = dest.as_deref().unwrap_or(&temp);
    if !dir.is_dir() {
        fs::create_dir(dir)?;
    }
    let mut h = harness(signal_document(dir.join("Greeting.rui"))?);
    if arm {
        h.get_by_label("Linux ARM64  /  RK3576").click();
        h.run();
        assert!(h.state().builds.arm);
    }
    h.get_by_label("Собрать").click();
    h.step();
    let start = Instant::now();
    for _ in 0..5 {
        h.step();
    }
    while h.state().builds.running() {
        if start.elapsed() > Duration::from_secs(600) {
            return Err("build timed out".into());
        }
        std::thread::sleep(Duration::from_millis(250));
        h.step();
    }
    h.run();
    let exe = h
        .state()
        .builds
        .executable
        .as_ref()
        .ok_or_else(|| h.state().status.clone())?;
    assert!(exe.is_file());
    if !arm {
        let output = std::process::Command::new(exe).arg("--smoke").output()?;
        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains("Настройка сигнала"));
    }
    if dest.is_some() {
        fs::write(dir.join("artifact.txt"), exe.to_string_lossy().as_bytes())?;
    } else {
        fs::remove_dir_all(&temp)?;
    }
    Ok(())
}

#[test]
fn tutorial_navigation_preserves_work_and_progress() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("rui-tutorial-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let dest = dir.join("FirstApp.rui");
    let mut h = harness(Document::open(dir.join("Demo.rui"), TEMPLATE)?);
    let source = h.state().doc.current.source.clone();
    h.get_by_label("Справка").click();
    h.run();
    h.get_by_label("Создайте учебную форму");
    h.get_by_label("Далее").click();
    h.run();
    h.get_by_label("Добавьте надпись и кнопку");
    h.get_by_label("Далее").click();
    h.run();
    h.get_by_label("Привяжите действие к кнопке");
    h.get_by_label("Копировать строку");
    h.get_by_label("Назад").click();
    h.run();
    h.get_by_label("Добавьте надпись и кнопку");
    assert_eq!(h.state().doc.current.source, source);
    assert!(!h.state().doc.dirty());

    h.state_mut()
        .choose(true, Some(dest.to_string_lossy().into_owned()));
    h.run();
    h.get_by_label("Создать").click();
    h.run();
    assert_eq!(h.state().doc.path(), dest);
    h.get_by_label("Добавьте надпись и кнопку");

    for _ in 0..3 {
        h.get_by_label("Далее").click();
        h.run();
    }
    h.get_by_label("Что попробовать дальше");
    h.get_by_label("Завершить урок").click();
    h.run();
    assert!(!h.state().tutorial.open);
    h.key_press(egui::Key::F1);
    h.run();
    h.get_by_label("Что попробовать дальше");
    h.get_by_label("С начала").click();
    h.run();
    h.get_by_label("Создайте учебную форму");
    assert!(!h.state().doc.dirty());
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn fresh_greeting_ignores_modified_files_and_keeps_them_intact()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("rui-fresh-greeting-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let previous = dir.join("Greeting.rui");
    let previous_code = previous.with_extension("rs");
    let edited = r#"Window Edited "Моя форма" { Label "Мой текст" }"#;
    let edited_code = "// Мой код";
    std::fs::write(&previous, edited)?;
    std::fs::write(&previous_code, edited_code)?;
    let orphan = dir.join("Greeting-2.rs");
    std::fs::write(&orphan, "// Не заменять")?;
    let pending = dir.join("Greeting-3.rui.pending");
    std::fs::write(&pending, "Не трогать")?;

    let mut next = files::new_greeting(&dir)?;
    assert_eq!(next.path(), dir.join("Greeting-4.rui"));
    assert_eq!(next.current.source, TEMPLATE);
    assert!(next.current.rust.contains("fn greet_click"));
    assert!(!next.path().exists()); // Startup does not create files until saving.
    next.save()?;
    assert_eq!(std::fs::read_to_string(next.path())?, TEMPLATE);
    assert_eq!(std::fs::read_to_string(&previous)?, edited);
    assert_eq!(std::fs::read_to_string(&previous_code)?, edited_code);
    assert_eq!(std::fs::read_to_string(orphan)?, "// Не заменять");
    assert_eq!(std::fs::read_to_string(pending)?, "Не трогать");
    assert_eq!(Document::open(previous, TEMPLATE)?.current.source, edited);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn file_dialog_creates_clean_greeting_and_basics_with_rust()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("rui-template-dialog-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let previous = dir.join("Greeting.rui");
    let edited = r#"Window Edited "Старый проект" { Label "Мои правки" }"#;
    std::fs::write(&previous, edited)?;
    let mut h = harness(Document::open(&previous, TEMPLATE)?);
    let greeting = dir.join("Copy.rui");
    h.state_mut()
        .choose(true, Some(greeting.to_string_lossy().into_owned()));
    h.run();
    h.get_by_label("Приветствие").click();
    h.run();
    h.get_by_label("Создать").click();
    h.run();
    assert_eq!(h.state().doc.path(), greeting);
    assert_eq!(std::fs::read_to_string(&greeting)?, TEMPLATE);
    h.state().doc.preflight()?;
    assert_eq!(std::fs::read_to_string(&previous)?, edited);

    let basics = dir.join("Basics.rui");
    h.state_mut()
        .choose(true, Some(basics.to_string_lossy().into_owned()));
    h.run();
    h.get_by_label("Базовые примеры").click();
    h.run();
    h.get_by_label("Создать").click();
    h.run();
    assert_eq!(h.state().doc.path(), basics);
    h.state().doc.preflight()?;
    assert_eq!(
        std::fs::read_to_string(&basics)?,
        include_str!("../templates/basics.rui")
    );
    assert_eq!(
        std::fs::read_to_string(basics.with_extension("rs"))?,
        include_str!("../templates/basics.rs")
    );
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn create_form_and_refuse_overwrite() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("rui-dialog-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let dest = dir.join("Окно.rui");
    let mut h = harness(Document::open(dir.join("Demo.rui"), TEMPLATE)?);
    h.get_by_label("Файл").click();
    h.run();
    h.get_by_label("Новая форма").click();
    h.run();
    h.get_by_label("Путь к файлу .rui").click();
    h.run();
    h.event(egui::Event::Paste(dest.to_string_lossy().into_owned()));
    h.run();
    h.get_by_label("Создать").click();
    h.run();
    assert_eq!(h.state().doc.path(), dest);
    assert!(h.state().doc.current.draft.plan.children.is_empty());
    assert!(dest.with_extension("rs").is_file());
    let saved = std::fs::read_to_string(&dest)?;
    h.state_mut()
        .choose(true, Some(dest.to_string_lossy().into_owned()));
    h.run();
    h.get_by_label("Создать").click();
    h.run();
    assert!(h.state().dialog.open);
    assert_eq!(std::fs::read_to_string(&dest)?, saved);
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

fn signal_document(path: std::path::PathBuf) -> std::io::Result<Document> {
    let mut doc = Document::open(path, include_str!("../../../docs/tutorial/Signal.rui"))?;
    doc.edit_rust(include_str!("../../../docs/tutorial/Signal.rs").to_string());
    Ok(doc)
}

#[test]
fn checkbox_preview_does_not_change_source() -> Result<(), Box<dyn std::error::Error>> {
    use rui_runtime::Fields;
    let mut h = harness(signal_document(
        std::env::temp_dir().join("rui-checkbox-test.rui"),
    )?);
    h.get_by_label("Предпросмотр").click();
    h.run();
    assert_eq!(h.state().preview.value("enabled"), Some(1));
    h.get_by_label("Сигнал включён").click();
    h.run();
    assert_eq!(h.state().preview.value("enabled"), Some(0));
    assert!(h.state().doc.current.source.contains("checked=true"));
    Ok(())
}

#[test]
fn group_and_undo() -> Result<(), Box<dyn std::error::Error>> {
    let mut h = harness(Document::open(
        std::env::temp_dir().join("group-test.rui"),
        TEMPLATE,
    )?);
    h.get_by_label("Row").click();
    h.run();
    assert!(h.state().doc.current.source.contains("Row gap=8"));
    h.get_by_label("Отменить").click();
    h.run();
    assert_eq!(h.state().doc.current.source, TEMPLATE);
    Ok(())
}

#[test]
fn multiple_controls_and_history() -> Result<(), Box<dyn std::error::Error>> {
    use actions::Action;
    let mut app = Studio::new(Document::open(
        std::env::temp_dir().join("rui-selection.rui"),
        TEMPLATE,
    )?);
    app.tools
        .select(0, &mut app.doc.current.draft.selected, Default::default());
    app.tools.select(
        2,
        &mut app.doc.current.draft.selected,
        egui::Modifiers::CTRL,
    );
    assert_eq!(app.tools.selected.len(), 2);
    app.apply_action(Action::Copy);
    app.apply_action(Action::Paste);
    assert!(app.doc.current.source.contains("greet_1"));
    assert_eq!(app.doc.current.draft.plan.children.len(), 6);
    app.doc.undo();
    app.restored();
    assert_eq!(app.doc.current.source, TEMPLATE);
    app.tools
        .select(0, &mut app.doc.current.draft.selected, Default::default());
    app.tools.select(
        2,
        &mut app.doc.current.draft.selected,
        egui::Modifiers::SHIFT,
    );
    app.apply_action(Action::Delete);
    assert_eq!(app.doc.current.draft.plan.children.len(), 1);
    Ok(())
}
#[test]
fn move_to_grid_header() -> Result<(), Box<dyn std::error::Error>> {
    let mut h = harness(Document::open(
        std::env::temp_dir().join("rui-nested-drag.rui"),
        "Window Test {\n Column {\n Row {\n Label name \"Имя\"\n }\n Grid columns=2 {\n Label other \"Ещё\"\n }\n }\n}",
    )?);
    let from = h.get_by_label("Элемент name").rect().center();
    let to = h.get_by_label_contains("Grid columns=2").rect().center();
    drag(&mut h, from, to);
    assert_eq!(
        h.state()
            .doc
            .current
            .draft
            .plan
            .layout
            .first()
            .map(studio_core::Layout::count),
        Some(0)
    );
    assert_eq!(
        h.state()
            .doc
            .current
            .draft
            .plan
            .layout
            .last()
            .map(studio_core::Layout::count),
        Some(2)
    );
    Ok(())
}

#[test]
fn preview_choices_and_shortcuts() -> Result<(), Box<dyn std::error::Error>> {
    use rui_runtime::Fields;
    let mut h = harness(signal_document(
        std::env::temp_dir().join("rui-choice-test.rui"),
    )?);
    h.get_by_label("Предпросмотр").click();
    h.run();
    h.get_by_label("Ручной").click();
    h.run();
    assert_eq!(h.state().preview.value("mode"), Some(1));
    h.get_by_label("channel").click();
    h.run();
    h.get_by_label("Канал C").click();
    h.run();
    assert_eq!(h.state().preview.value("channel"), Some(2));
    h.get_by_label("Дизайн").click();
    h.run();
    h.get_by_label("Элемент apply").click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::D);
    h.run();
    assert!(h.state().doc.current.source.contains("Button apply_1"));
    h.event(egui::Event::Copy);
    h.run();
    h.event(egui::Event::Paste("".into()));
    h.run();
    assert!(h.state().doc.current.source.contains("Button apply_1_1"));
    h.key_press(egui::Key::Delete);
    h.run();
    assert!(!h.state().doc.current.source.contains("Button apply_1_1"));
    Ok(())
}

fn audit_dir(tag: &str) -> std::io::Result<std::path::PathBuf> {
    let root = std::env::temp_dir().join(format!(
        "rui-regression-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(std::io::Error::other)?
            .as_nanos()
    ));
    let dir = root.join(tag);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}
#[test]
fn audit_r03_delete_first() -> Result<(), Box<dyn std::error::Error>> {
    let dir = audit_dir("r03")?;
    let src = "Window Demo {\n Column {\n  Label \"X\" // FIRST\n  Label \"X\" // SECOND\n }\n}\n";
    let path = dir.join("Twin.rui");
    let mut h = harness(Document::open(&path, src)?);
    assert_eq!(h.state().doc.current.draft.selected, Some(0));
    h.get_by_label("Удалить").click();
    h.run();
    h.get_by_label("Сохранить").click();
    h.run();
    let saved = std::fs::read_to_string(path)?;
    println!("R03 selected first, inspector Delete, saved: {saved:?}");
    assert!(saved.contains("SECOND") && !saved.contains("FIRST"));
    Ok(())
}
#[test]
fn audit_r04_owner() -> Result<(), Box<dyn std::error::Error>> {
    let dir = audit_dir("r04")?;
    let mut a = Document::open(dir.join("view.rui"), "Window One { Column { Button one } }")?;
    a.handler(0)?;
    a.save()?;
    std::fs::write(dir.join("mod.rui"), "Window Two { Column { Button two } }")?;
    assert!(Document::open(dir.join("mod.rui"), "").is_err());
    assert!(a.save().is_err());
    Ok(())
}
#[test]
fn audit_r05_method_alias() -> Result<(), Box<dyn std::error::Error>> {
    let dir = audit_dir("r05")?;
    let mut d = Document::open(
        dir.join("Demo.rui"),
        "Window Demo {\n Column {\n Button \"Сохранить\"\n }\n}",
    )?;
    let a = d.handler(0)?;
    let old = d.current.clone();
    d.current.draft.insert(Kind::Button, 0);
    d.update(old);
    let b = d.handler(0)?;
    println!(
        "R05 first={} next={} created={} source={:?}",
        a.name, b.name, b.created, d.current.source
    );
    assert_ne!(a.name, b.name);
    Ok(())
}
#[test]
fn audit_r06_instances() -> Result<(), Box<dyn std::error::Error>> {
    use rui_runtime::Fields;
    let a = studio_core::parse("Window Same { Column { TextBox name } }")?;
    let b = studio_core::parse("Window Same { Column { TextBox name } }")?;
    let mut second = Preview::from_plan(&b);
    let mut queue = Pending::default();
    queue.edit(a.key(0).ok_or("no key")?, "from first".into());
    // Deliberately deliver to the other instance to test the runtime boundary.
    queue.commit(&b, &mut second, &mut Anonymous::default());
    println!(
        "R06 same_key={} second_after_wrong_dispatch={:?}",
        a.key(0) == b.key(0),
        second.get("name")
    );
    assert_eq!(second.get("name"), Some(""));
    Ok(())
}
#[test]
#[ignore = "runs Cargo"]
fn audit_r07_previous_build() -> Result<(), Box<dyn std::error::Error>> {
    use std::time::{Duration, Instant};
    let dir = audit_dir("r07")?;
    let path = dir.join("Demo.rui");
    let mut h = harness(Document::open(path, TEMPLATE)?);
    h.get_by_label("Собрать").click();
    h.step();
    let start = Instant::now();
    while h.state().builds.running() {
        if start.elapsed() > Duration::from_secs(600) {
            return Err("timeout".into());
        }
        std::thread::sleep(Duration::from_millis(100));
        h.step();
    }
    h.run();
    assert!(
        h.state().builds.executable.is_some(),
        "{}",
        h.state().status
    );
    h.get_by_label("Код RUI").click();
    h.run();
    h.get_by_label("Текст разметки RUI").click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.event(egui::Event::Paste("Window Broken {".into()));
    h.run();
    h.key_press(egui::Key::F7);
    h.run();
    assert!(!h.state().doc.current.valid());
    let button = h.query_by_label("Запустить");
    use egui_kittest::kittest::NodeT;
    let enabled = button
        .as_ref()
        .is_some_and(|b| !b.accesskit_node().is_disabled());
    println!(
        "R07 invalid RUI after F7; executable={} run_enabled={} status={}",
        h.state().builds.executable.is_some(),
        enabled,
        h.state().status
    );
    assert!(!enabled);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}
#[test]
fn audit_r08_user_input() -> Result<(), Box<dyn std::error::Error>> {
    let plan = studio_core::parse("Window Demo { Column { Button go \"OK\" -> apply } }")?;
    let mut events = Pending::default();
    let fields = Preview::from_plan(&plan);
    let ctx = egui::Context::default();
    rui_egui::configure(&ctx);
    let mut pos = egui::Pos2::ZERO;
    for frame in 0..2 {
        let mut raw = egui::RawInput::default();
        if frame == 1 {
            raw.events.push(egui::Event::PointerMoved(pos));
            for pressed in [true, false, true, false] {
                raw.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
            }
        }
        let mut output = ctx.run_ui(raw, |ui| {
            let painted = rui_egui::column(
                ui,
                &plan,
                &fields,
                &Anonymous::default(),
                &mut events,
                Mode::Live,
            );
            if let Some((_, r)) = painted.bounds.first() {
                pos = r.center();
            }
        });
        // The input audit has no renderer, so discard uploads deliberately.
        output.textures_delta.clear();
    }
    let calls = events.commit(
        &plan,
        &mut Preview::from_plan(&plan),
        &mut Anonymous::default(),
    );
    println!("R08 two clicks in one input packet, calls={calls:?}");
    assert_eq!(calls.len(), 2);
    Ok(())
}

#[test]
fn verify_shortcut_does_not_save_or_build() -> Result<(), Box<dyn std::error::Error>> {
    let path = audit_dir("f8")?.join("Demo.rui");
    let mut h = harness(Document::open(
        &path,
        "Window Demo {\n Button save -> missing(event)\n}",
    )?);
    h.key_press(egui::Key::F8);
    h.run();
    assert!(h.state().status.contains("E030"));
    assert!(matches!(h.state().tab, Tab::Source));
    assert_eq!(h.state().line, Some(2));
    assert!(!path.exists() && !h.state().builds.running());
    Ok(())
}

#[test]
fn rust_completion_in_editor_inserts_call_and_keeps_caret_in_arguments()
-> Result<(), Box<dyn std::error::Error>> {
    for experimental in [false, true] {
        let path = std::env::temp_dir().join(format!("rui-completion-{}.rui", std::process::id()));
        let doc = Document::open(&path, TEMPLATE)?;
        let mut h = harness(doc);
        h.state_mut().tab = Tab::Rust;
        h.state_mut()
            .doc
            .edit_rust("fn greet(person: &str) {}\nfn demo() {\n    gre".into());
        h.run();
        if experimental {
            h.get_by_label("Cosmic · эксперимент").click();
            h.run();
            assert!(h.state().cosmic.is_some());
        }
        h.get_by_label("Код обработчиков Rust").click();
        h.run();
        h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::End);
        h.run();
        h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Space);
        h.run();
        h.key_press(egui::Key::Tab);
        h.run();
        assert!(h.state().doc.current.rust.ends_with("greet()"));
        h.event(egui::Event::Text("\"Анна\"".into()));
        h.run();
        assert!(h.state().doc.current.rust.ends_with("greet(\"Анна\")"));
        if experimental {
            h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::A);
            h.run();
            h.event(egui::Event::Paste("// тест ё\r\nfn main() {}\r\n".into()));
            h.run();
            assert_eq!(h.state().doc.current.rust, "// тест ё\nfn main() {}\n");
            h.get_by_label("Cosmic · эксперимент").click();
            h.run();
            assert!(h.state().cosmic.is_none());
            assert_eq!(h.state().doc.current.rust, "// тест ё\nfn main() {}\n");
        }
    }
    Ok(())
}

#[test]
fn rui_completion_opens_on_typing_and_escape_leaves_editor_keys_alone()
-> Result<(), Box<dyn std::error::Error>> {
    let path =
        std::env::temp_dir().join(format!("rui-completion-source-{}.rui", std::process::id()));
    let doc = Document::open(&path, TEMPLATE)?;
    let mut h = harness(doc);
    h.state_mut().tab = Tab::Source;
    h.state_mut()
        .doc
        .edit_source("Window Main {\n    Column {\n        ".into());
    h.run();
    h.get_by_label("Текст разметки RUI").click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::End);
    h.run();
    h.event(egui::Event::Text("Che".into()));
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    assert!(h.state().doc.current.source.ends_with("Checkbox"));
    h.event(egui::Event::Text(" ch".into()));
    h.run();
    h.key_press(egui::Key::Escape);
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    assert!(h.state().doc.current.source.contains("Checkbox ch\n"));
    Ok(())
}

#[test]
#[ignore = "requires a wgpu adapter and RUI_VISUAL_OUTPUT"]
fn completion_screenshots() -> Result<(), Box<dyn std::error::Error>> {
    let output = std::env::var_os("RUI_VISUAL_OUTPUT")
        .map(std::path::PathBuf::from)
        .ok_or("set RUI_VISUAL_OUTPUT to a directory for the screenshots")?;
    std::fs::create_dir_all(&output)?;
    let doc = Document::open(output.join("Visual.rui"), TEMPLATE)?;
    let mut h = harness(doc);

    h.state_mut().tab = Tab::Rust;
    h.state_mut().doc.edit_rust(
        "impl Form {\n    fn greet(&mut self) {\n        let username = self.ui.username.text();\n        self.ui.result.set_".into(),
    );
    h.run();
    h.get_by_label("Код обработчиков Rust").click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::End);
    h.run();
    h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Space);
    h.run();
    h.render()?.save(output.join("rust-completion.png"))?;

    h.state_mut().tab = Tab::Source;
    h.state_mut().doc.edit_source(
        "Window Visual \"Проверка подсказок\" {\n    Column padding=12 {\n        TextBox username"
            .into(),
    );
    h.run();
    h.get_by_label("Текст разметки RUI").click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::End);
    h.run();
    h.event(egui::Event::Text(" on_".into()));
    h.run();
    h.render()?.save(output.join("rui-completion.png"))?;

    let grid = "Window Visual \"Grid: перенос элементов\" {\n Column {\n Grid columns=2 gap=8 {\n Label first \"Первый\"\n Label second \"Второй\"\n Label third \"Третий\"\n }\n Label outside \"Снаружи\"\n }\n}";
    let mut h = harness(Document::open(output.join("Grid.rui"), grid)?);
    let from = h.get_by_label("Элемент outside").rect().center();
    let to = h.get_by_label("2 · 2").rect().center();
    h.event(egui::Event::PointerMoved(from));
    h.event(egui::Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Default::default(),
    });
    h.step();
    h.event(egui::Event::PointerMoved(from.lerp(to, 0.2)));
    h.step();
    h.event(egui::Event::PointerMoved(to));
    h.step();
    h.render()?.save(output.join("grid-drop.png"))?;

    let mut h = harness(Document::open(output.join("Tutorial.rui"), TEMPLATE)?);
    h.get_by_label("Справка").click();
    h.run();
    for _ in 0..2 {
        h.get_by_label("Далее").click();
        h.run();
    }
    h.get_by_label("Копировать строку");
    h.render()?.save(output.join("tutorial-rust.png"))?;
    let mut h = harness(Document::open(output.join("StarterGallery.rui"), TEMPLATE)?);
    let basics = output.join(format!("StarterGallery-{}.rui", std::process::id()));
    h.state_mut()
        .choose(true, Some(basics.to_string_lossy().into_owned()));
    h.run();
    h.get_by_label("Базовые примеры").click();
    h.run();
    h.render()?.save(output.join("template-picker.png"))?;
    h.get_by_label("Создать").click();
    h.run();
    h.get_by_label("Предпросмотр").click();
    h.run();
    h.render()?.save(output.join("template-basics.png"))?;

    Ok(())
}

#[test]
fn drag_to_numbered_grid_cell_and_undo() -> Result<(), Box<dyn std::error::Error>> {
    let source = "Window Test {\n Column {\n Grid columns=2 gap=8 {\n Label first \"Первый\"\n Label second \"Второй\"\n Label third \"Третий\"\n }\n Label outside \"Снаружи\"\n }\n}";
    let path = std::env::temp_dir().join(format!("rui-grid-cells-{}.rui", std::process::id()));
    let mut h = harness(Document::open(path, source)?);

    let from = h.get_by_label("Элемент first").rect().center();
    let to = h.get_by_label("1 · 2").rect().center();
    drag(&mut h, from, to);
    let form = &h.state().doc.current.draft.plan;
    assert_eq!(
        form.children.get(1).and_then(|n| n.name.as_deref()),
        Some("first")
    );

    let from = h.get_by_label("Элемент outside").rect().center();
    let to = h.get_by_label("2 · 2").rect().center();
    drag(&mut h, from, to);
    let form = &h.state().doc.current.draft.plan;
    assert_eq!(form.layout.first().map(studio_core::Layout::count), Some(4));
    h.get_by_label("Отменить").click();
    h.run();
    let form = &h.state().doc.current.draft.plan;
    assert_eq!(form.layout.first().map(studio_core::Layout::count), Some(3));
    Ok(())
}

#[test]
fn canvas_move_resize_and_undo() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"Window Demo {
    Canvas height=240 {
        Button test "Move me" position=30,40 size=120,44 // keep
    }
}"#;
    let path = std::env::temp_dir().join(format!("rui-canvas-{}.rui", std::process::id()));
    let mut doc = Document::open(path, source)?;
    doc.current.draft.selected = Some(0);
    let mut h = harness(doc);
    let from = h.get_by_label("Move me").rect().center();
    drag(&mut h, from, from + vec2(32., 24.));
    let moved = source.replace("30,40", "62,64");
    assert_eq!(h.state().doc.current.source, moved);
    let grip = h.get_by_label("Move me").rect().right_bottom();
    drag(&mut h, grip, grip + vec2(20., 12.));
    let resized = moved.replace("120,44", "140,56");
    assert_eq!(h.state().doc.current.source, resized);
    let left = h.get_by_label("Move me").rect().left_center();
    drag(&mut h, left, left + vec2(10., 0.));
    let narrower = resized
        .replace("62,64", "72,64")
        .replace("140,56", "130,56");
    assert_eq!(h.state().doc.current.source, narrower);
    h.get_by_label("Отменить").click();
    h.run();
    assert_eq!(h.state().doc.current.source, resized);
    h.get_by_label("Отменить").click();
    h.run();
    assert_eq!(h.state().doc.current.source, moved);
    h.get_by_label("Отменить").click();
    h.run();
    assert_eq!(h.state().doc.current.source, source);
    Ok(())
}

#[test]
fn password_is_masked_in_events() -> Result<(), Box<dyn std::error::Error>> {
    use rui_runtime::{Fields, FormEvent};
    let source = "Window Demo { PasswordBox pin on_change=edit(event) on_submit=send(event) }";
    let plan = studio_core::parse(source)?;
    let key = plan.key(0).ok_or("pin")?;
    let mut fields = Preview::from_plan(&plan);
    let mut pending = Pending::default();
    pending.edit(key.clone(), "private-test-value".into());
    pending.submit(1, 0, key);
    let events = pending.dispatch_events(&plan, &mut fields, &mut Anonymous::default());
    assert_eq!(fields.get("pin"), Some("private-test-value"));
    assert_eq!(events.len(), 2);
    assert!(matches!(events.last(), Some((_, FormEvent::Submit(_)))));
    assert!(!format!("{events:?}").contains("private-test-value"));
    assert!(studio_core::parse("Window Demo { PasswordBox pin text=\"x\" }").is_err());
    Ok(())
}

#[test]
fn remove_nested_container_and_undo() -> Result<(), Box<dyn std::error::Error>> {
    let source = "Window Demo { Column { Row { Button go } } }";
    let path = std::env::temp_dir().join(format!("rui-tree-{}.rui", std::process::id()));
    let mut h = harness(Document::open(path, source)?);
    h.get_by_label("Элемент Row").click();
    h.run();
    h.get_by_label("Удалить контейнер с содержимым").click();
    h.run();
    assert!(h.state().doc.current.draft.plan.children.is_empty());
    h.get_by_label("Отменить").click();
    h.run();
    assert_eq!(h.state().doc.current.source, source);
    let empty = studio_core::edit_group(source, 0, None)?;
    assert!(!studio_core::explicit_column(&empty));
    let added = studio_core::edit_group(&empty, 0, Some(studio_core::Container::Row))?;
    assert!(added.contains("Row {"));
    Ok(())
}

#[test]
fn move_group_with_contents() -> Result<(), Box<dyn std::error::Error>> {
    let source = "Window Test { Column { Row { Label a }\n Column { Button b } } }";
    let moved = studio_core::move_group(source, 1, 2)?;
    let plan = studio_core::parse(&moved)?;
    assert_eq!(plan.layout.len(), 1);
    assert_eq!(plan.children.len(), 2);
    assert!(studio_core::move_group(&moved, 1, 2).is_err());
    Ok(())
}

#[test]
#[ignore = "release benchmark, set RUI_BENCH_RENDER for rust-analyzer + GPU readback"]
fn editor_latency() -> Result<(), Box<dyn std::error::Error>> {
    use std::time::{Duration, Instant};
    let render = std::env::var_os("RUI_BENCH_RENDER").is_some();
    let root = std::env::temp_dir().join(format!("rui-bench-{}", std::process::id()));
    let src = root.join("src");
    std::fs::create_dir_all(&src)?;
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname=\"rui_bench\"\nversion=\"0.1.0\"\nedition=\"2024\"\n",
    )?;
    std::fs::write(src.join("main.rs"), "fn main() {}")?;
    let mut h = harness(Document::open(src.join("main.rui"), TEMPLATE)?);
    h.state_mut().tab = Tab::Rust;
    h.run();
    if render {
        h.state_mut()
            .doc
            .edit_rust("fn main(){let broken = ;}".into());
        h.run();
        h.get_by_label("Включить анализ Cargo").click();
        let until = Instant::now() + Duration::from_secs(30);
        while h
            .query_all_by_label_contains("Rust · строка 1")
            .next()
            .is_none()
        {
            if Instant::now() > until {
                return Err("no live diagnostic".into());
            }
            h.step();
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    for lines in [1000, 8000] {
        for cosmic in [false, true] {
            if h.state().cosmic.is_some() != cosmic {
                h.get_by_label("Cosmic · эксперимент").click();
                h.run();
            }
            let source = format!(
                "fn main() {{\n{}// input",
                "    let _v = 42;\n".repeat(lines - 2)
            );
            h.state_mut().doc.edit_rust(source.clone());
            h.state_mut().jump = Some(lines);
            h.run_steps(6);
            h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::End);
            h.run_steps(5);
            let mut cpu = Vec::new();
            let mut total = Vec::new();
            for i in 0..24 {
                h.event(egui::Event::Text("x".into()));
                let start = Instant::now();
                h.step();
                let elapsed = start.elapsed();
                if render {
                    std::hint::black_box(h.render()?);
                }
                let frame = start.elapsed();
                assert_eq!(
                    h.state().doc.current.rust,
                    format!("{source}{}", "x".repeat(i + 1))
                );
                if i >= 3 {
                    cpu.push(elapsed);
                    total.push(frame);
                }
            }
            cpu.sort();
            total.sort();
            println!(
                "RUI_LATENCY render={render} cosmic={cosmic} lines={lines} CPU median={:?} p95={:?} frame median={:?} p95={:?}",
                cpu.get(10),
                cpu.get(19),
                total.get(10),
                total.get(19)
            );
        }
    }
    drop(h);
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}
