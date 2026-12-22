use super::*;
use std::path::Path;
use studio_core::project::Project;

#[derive(Default)]
pub(super) struct ProjectDialog {
    pub open: bool,
    create: bool,
    path: String,
    name: String,
    error: String,
}

impl Studio {
    fn install_project_doc(&mut self, doc: Document, project: Option<Project>) {
        let epoch = self.editor_epoch.wrapping_add(1);
        let tutorial = std::mem::take(&mut self.tutorial);
        let editor = std::mem::take(&mut self.external.program);
        *self = Studio::new(doc);
        self.project = project;
        self.tutorial = tutorial;
        self.external.program = editor;
        self.editor_epoch = epoch;
    }
    fn project_switch_allowed(&self) -> bool {
        !self.doc.dirty() && !self.builds.running()
    }
    fn load_project(&mut self) -> std::io::Result<()> {
        if !self.project_switch_allowed() {
            return Err(std::io::Error::other(
                "Сохраните форму и дождитесь окончания сборки",
            ));
        }
        let path = Path::new(self.project_dialog.path.trim());
        let project = if self.project_dialog.create {
            Project::create(path)?
        } else {
            Project::open(path)?
        };
        let name = project
            .forms()?
            .into_iter()
            .next()
            .ok_or_else(|| std::io::Error::other("В проекте нет форм"))?;
        let doc = project.open_form(&name)?;
        self.install_project_doc(doc, Some(project));
        Ok(())
    }
    pub(super) fn project_window(&mut self, ctx: &egui::Context) {
        if !self.project_dialog.open {
            return;
        }
        let mut open = true;
        let mut load = false;
        let mut selected = None;
        let mut add = false;
        egui::Window::new("Проект RUI")
            .open(&mut open)
            .show(ctx, |ui| {
                if let Some(project) = &self.project {
                    ui.label(project.root().display().to_string());
                    match project.forms() {
                        Ok(forms) => {
                            for form in forms {
                                if ui.button(&form).clicked() {
                                    selected = Some(form);
                                }
                            }
                        }
                        Err(e) => {
                            self.project_dialog.error = e.to_string();
                        }
                    }
                    ui.text_edit_singleline(&mut self.project_dialog.name);
                    add = ui.button("Добавить форму").clicked();
                    ui.separator();
                }
                ui.selectable_value(&mut self.project_dialog.create, false, "Открыть проект");
                ui.selectable_value(&mut self.project_dialog.create, true, "Создать проект");
                ui.text_edit_singleline(&mut self.project_dialog.path);
                load = ui.button("Продолжить").clicked();
                if self.doc.dirty() && ui.button("Сохранить текущую форму").clicked()
                {
                    self.save();
                }
                if !self.project_dialog.error.is_empty() {
                    ui.label(&self.project_dialog.error);
                }
            });
        self.project_dialog.open = open;
        if load {
            if let Err(e) = self.load_project() {
                self.project_dialog.error = e.to_string();
            }
        } else if selected.is_some() || add {
            if !self.project_switch_allowed() {
                self.project_dialog.error = "Сохраните форму и дождитесь окончания сборки".into();
                return;
            }
            let result = self.project.as_ref().map(|p| {
                let name = self.project_dialog.name.trim();
                if add {
                    p.add_form(name, "Window Main \"Новое окно\" padding=16 gap=8\n", None)
                } else {
                    p.open_form(selected.as_deref().unwrap_or_default())
                }
            });
            match result {
                Some(Ok(doc)) => self.install_project_doc(doc, self.project.clone()),
                Some(Err(e)) => self.project_dialog.error = e.to_string(),
                None => {}
            }
        }
    }
}
