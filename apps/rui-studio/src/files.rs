use super::*;
use std::io;
use std::path::Path;
const BASICS_VIEW: &str = include_str!("../templates/basics.rui");
const BASICS_RUST: &str = include_str!("../templates/basics.rs");
const EMPTY: &str = "Window Main \"Новое окно\" padding=16 gap=8\n";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Template {
    #[default]
    Empty,
    Greeting,
    Basics,
}
impl Template {
    fn draft(self, path: &Path) -> io::Result<Document> {
        match self {
            Self::Empty => Document::draft(path, EMPTY, None),
            Self::Greeting => Document::draft(path, TEMPLATE, None),
            Self::Basics => Document::draft(path, BASICS_VIEW, Some(BASICS_RUST)),
        }
    }
}

pub(super) fn new_greeting(dir: &Path) -> io::Result<Document> {
    for number in 1..=10_000 {
        let name = if number == 1 {
            "Greeting.rui".into()
        } else {
            format!("Greeting-{number}.rui")
        };
        match Template::Greeting.draft(&dir.join(name)) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            result => return result,
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "Нет свободного имени для приветствия",
    ))
}

#[derive(Default)]
pub(super) struct Dialog {
    pub open: bool,
    create: bool,
    template: Template,
    path: String,
    error: String,
    discard: bool,
}
impl Studio {
    pub(super) fn choose(&mut self, create: bool, path: Option<String>) {
        if self.builds.running() {
            self.status = "Дождитесь завершения сборки перед сменой файла".into();
            return;
        }
        self.dialog = Dialog {
            open: true,
            create,
            path: path.unwrap_or_else(|| {
                if create {
                    "Main.rui".into()
                } else {
                    String::new()
                }
            }),
            ..Default::default()
        };
    }
    fn switch(&mut self) -> io::Result<()> {
        if self.doc.dirty() && !self.dialog.discard {
            return Err(io::Error::other("Сохраните правки или разрешите их сброс"));
        }
        let path = Path::new(self.dialog.path.trim());
        let next = if self.dialog.create {
            let mut draft = self.dialog.template.draft(path)?;
            draft.save()?;
            draft
        } else {
            if !path.is_file() {
                return Err(io::Error::other("Файл не найден"));
            }
            Document::open(path, EMPTY)?
        };
        let epoch = self.editor_epoch.wrapping_add(1);
        let tutorial = std::mem::take(&mut self.tutorial);
        let editor = std::mem::take(&mut self.external.program);
        *self = Studio::new(next);
        self.external.program = editor;
        self.tutorial = tutorial;
        self.editor_epoch = epoch;
        Ok(())
    }
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.confirm || self.dialog.open {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F1)) {
            self.tutorial.open = !self.tutorial.open;
            return;
        }
        if let Some(path) =
            ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()))
        {
            self.choose(false, Some(path.to_string_lossy().into_owned()));
        } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::O)) {
            self.choose(false, None);
        } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::N)) {
            self.choose(true, None);
        } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
            self.save();
        } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F8)) {
            self.verify_form();
        } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F7)) {
            self.start_build(true);
        }
    }
    pub(super) fn show_files(&mut self, ctx: &egui::Context) {
        if !self.dialog.open {
            return;
        }
        egui::Modal::new(egui::Id::unique("files")).show(ctx, |ui| {
            ui.set_width(465.);
            ui.heading("Форма RUI");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.dialog.create, false, "Открыть файл");
                ui.selectable_value(&mut self.dialog.create, true, "Новая форма");
            });
            if self.dialog.create {
                ui.label("Шаблон");
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut self.dialog.template, Template::Empty, "Пустая форма");
                    ui.selectable_value(
                        &mut self.dialog.template,
                        Template::Greeting,
                        "Приветствие",
                    );
                    ui.selectable_value(
                        &mut self.dialog.template,
                        Template::Basics,
                        "Базовые примеры",
                    );
                });
                ui.label(match self.dialog.template {
                    Template::Empty => "Пустое окно и минимальный файл Rust.",
                    Template::Greeting => "Поле имени и кнопка с готовым обработчиком.",
                    Template::Basics => {
                        "Элементы, раскладки и события с примерами в коде RUI и Rust."
                    }
                });
            }
            let caption = ui.label("Путь к файлу .rui");
            ui.add(
                egui::TextEdit::singleline(&mut self.dialog.path)
                    .desired_width(f32::INFINITY)
                    .hint_text("Main.rui"),
            )
            .labelled_by(caption.id);
            if self.dialog.create {
                ui.label("Укажите новое имя в существующей папке. Studio создаст пару .rui и .rs.");
            } else {
                ui.label("Можно также перетащить файл .rui из проводника на окно Studio.");
            }
            if self.doc.dirty() {
                ui.horizontal(|ui| {
                    if ui.button("Сохранить текущую форму").clicked() && !self.save()
                    {
                        self.dialog.error = self.status.clone();
                    }
                    ui.checkbox(&mut self.dialog.discard, "Отбросить текущие правки");
                });
            }
            if !self.dialog.error.is_empty() {
                ui.colored_label(C::from_rgb(182, 46, 74), &self.dialog.error);
            }
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !self.dialog.path.trim().is_empty()
                            && (!self.doc.dirty() || self.dialog.discard),
                        button(
                            if self.dialog.create {
                                "Создать"
                            } else {
                                "Открыть"
                            },
                            WHITE,
                            BLUE,
                            108.,
                        ),
                    )
                    .clicked()
                {
                    if let Err(e) = self.switch() {
                        self.dialog.error = e.to_string();
                    }
                    ctx.request_repaint();
                }
                if ui.button("Отмена").clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    self.dialog.open = false;
                }
            });
        });
    }
}
