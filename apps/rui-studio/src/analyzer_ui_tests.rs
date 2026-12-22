use crate::{Studio, TEMPLATE, Tab};
use egui_kittest::{Harness, kittest::Queryable};
use std::io;
use std::time::{Duration, Instant};

#[test]
#[ignore = "requires installed rust-analyzer and rust-src"]
fn real_server_completes_and_reports_diagnostics_in_editor()
-> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("rui-lsp-ui-{}", std::process::id()));
    let src = root.join("src");
    std::fs::create_dir_all(&src)?;
    let result = (|| {
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"rui_lsp_ui\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )?;
        std::fs::write(
            src.join("model.rs"),
            "pub struct Model;\nimpl Model { pub fn from_module(&self) {} }\n",
        )?;
        let initial = "mod model;\nfn main() {}\n";
        let rust_path = src.join("main.rs");
        std::fs::write(&rust_path, initial)?;
        let doc = studio_core::Document::open(src.join("main.rui"), TEMPLATE)?;
        let mut studio = Studio::new(doc);
        studio.tab = Tab::Rust;
        studio
            .doc
            .edit_rust("mod model;\nfn main() {\n    let m = model::Model;\n    m.fro".into());
        let mut h = Harness::builder()
            .with_step_dt(1.0 / 60.0)
            .with_max_steps(45)
            .with_render_cursor(false)
            .with_size([1180., 740.])
            .build_ui_state(
                |ui, studio: &mut Studio| {
                    rui_egui::configure(ui.ctx());
                    studio.commit();
                    studio.draw(ui);
                },
                studio,
            );
        h.run();
        h.get_by_label("Включить анализ Cargo").click();
        h.run();
        h.get_by_label("Код обработчиков Rust").click();
        h.run();
        h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::End);
        h.run();
        let until = Instant::now() + Duration::from_secs(90);
        let mut last_trigger = None;
        loop {
            if let Some(item) = h.query_all_by_label_contains("from_module").next() {
                item.click();
                break;
            }
            if Instant::now() >= until {
                let status = h.state().analyzer.as_ref().map(|server| server.badge());
                return Err(io::Error::other(format!(
                    "no analyzer completion in editor: {status:?}"
                ))
                .into());
            }
            if last_trigger.is_none_or(|t: Instant| t.elapsed() >= Duration::from_secs(10)) {
                h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Space);
                last_trigger = Some(Instant::now());
            }
            h.step();
            std::thread::sleep(Duration::from_millis(40));
        }
        h.run();
        assert!(h.state().doc.current.rust.contains("m.from_module"));
        assert_eq!(std::fs::read_to_string(&rust_path)?, initial);

        let source = "/// Local helper docs\nfn helper() {}\nfn main() {\nhelper();\n}";
        h.state_mut().doc.edit_rust(source.into());
        h.state_mut().jump = Some(4);
        h.run();
        h.key_press(egui::Key::ArrowRight);
        h.run();
        let server = h
            .state()
            .analyzer
            .as_ref()
            .ok_or_else(|| io::Error::other("missing analyzer"))?;
        let hover = source
            .rfind("helper")
            .ok_or_else(|| io::Error::other("missing call"))?
            + 1;
        let until = Instant::now() + Duration::from_secs(12);
        loop {
            if let Some(help) = server.hover(Some(hover)) {
                assert!(help.contains("helper"));
                break;
            }
            if Instant::now() >= until {
                return Err(io::Error::other("missing hover on unsaved function").into());
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        h.key_press(egui::Key::F12);
        let until = Instant::now() + Duration::from_secs(12);
        while h.state().line != Some(2) {
            if Instant::now() >= until {
                return Err(io::Error::other(format!("F12: {}", h.state().status)).into());
            }
            h.step();
            std::thread::sleep(Duration::from_millis(40));
        }
        h.run();
        assert_eq!(h.state().doc.current.rust, source);
        h.event(egui::Event::Text("test_".into()));
        h.run();
        assert!(h.state().doc.current.rust.contains("fn test_helper()"));
        assert_eq!(std::fs::read_to_string(&rust_path)?, initial);

        h.state_mut()
            .doc
            .edit_rust("mod model;\nfn main() { let broken = ; }\n".into());
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(item) = h.query_all_by_label_contains("Rust · строка 2").next() {
                item.click();
                break;
            }
            if Instant::now() >= until {
                return Err(io::Error::other("no live Rust diagnostic in editor").into());
            }
            h.step();
            std::thread::sleep(Duration::from_millis(40));
        }
        h.run();
        if std::env::var_os("RUI_BENCH_RENDER").is_some() {
            crate::tests::measure_editor(&mut h, true)?;
        }
        h.get_by_label("Отключить").click();
        h.run();
        assert!(h.state().analyzer.is_none());
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&root);
    result
}
