use super::*;
use std::process::Command;

pub(super) struct Editor {
    pub open: bool,
    pub line: Option<usize>,
    pub program: String,
}
impl Default for Editor {
    fn default() -> Self {
        Self {
            open: false,
            line: None,
            program: std::env::var("RUI_EDITOR").unwrap_or_default(),
        }
    }
}

impl Studio {
    pub(super) fn sync_logic(&mut self) -> bool {
        if cfg!(feature = "legacy-ide") {
            return true;
        }
        match self.doc.refresh_logic() {
            Ok(true) => {
                self.status = "Изменения Rust загружены из внешней IDE".into();
                true
            }
            Ok(false) => true,
            Err(e) => {
                self.status = format!("Ошибка   {e}");
                false
            }
        }
    }
    pub(super) fn external_editor(&mut self, ctx: &egui::Context) {
        if !self.external.open {
            return;
        }
        let mut open = true;
        let mut launch = false;
        egui::Window::new("Внешний редактор Rust")
            .open(&mut open)
            .default_width(430.)
            .show(ctx, |ui| {
                ui.label(self.doc.rust_path().display().to_string());
                if let Some(line) = self.external.line {
                    ui.label(format!("Строка {line}"));
                }
                ui.label("Команда или путь к IDE без аргументов");
                ui.text_edit_singleline(&mut self.external.program)
                    .accessible_name("Команда IDE");
                ui.small("Например, zed или code. Для постоянного выбора задайте RUI_EDITOR.");
                launch = ui
                    .add_enabled(
                        !self.external.program.trim().is_empty(),
                        egui::Button::new("Сохранить и открыть в IDE"),
                    )
                    .clicked();
                if ui.button("Копировать путь").clicked() {
                    ui.ctx()
                        .copy_text(self.doc.rust_path().display().to_string())
                }
            });
        if launch && self.save() {
            match self.launch_editor() {
                Ok(()) => {
                    open = false;
                    self.status = "Файл передан внешней IDE".into();
                }
                Err(e) => self.status = format!("Ошибка открытия IDE   {e}"),
            }
        }
        self.external.open = open;
    }
    fn launch_editor(&self) -> std::io::Result<()> {
        let path = self.doc.rust_path().canonicalize()?;
        let program = self.external.program.trim();
        let mut cmd = Command::new(program);
        let name = std::path::Path::new(program)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if let Some(line) = self.external.line
            && matches!(name.as_str(), "code" | "codium" | "zed")
        {
            if name != "zed" {
                cmd.arg("--goto");
            }
            let mut target = path.into_os_string();
            target.push(format!(":{line}"));
            cmd.arg(target);
        } else {
            cmd.arg(path);
        }
        let mut child = cmd.spawn()?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}
