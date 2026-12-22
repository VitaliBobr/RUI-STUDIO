use egui::{
    Align, Align2, Button, Color32 as C, FontId, Frame, Layout, Margin, Panel, Rect, RichText,
    Stroke, Ui, vec2,
};
use rui_egui::{BLUE, BORDER, INK, Mode};
use rui_runtime::{Anonymous, Pending, Preview};
use studio_core::{Document, Draft, EventKind, Kind, MAX_NODES};
mod actions;
#[cfg(feature = "legacy-ide")]
mod analyzer;
mod build;
mod canvas;
mod editor;
mod external;
mod files;
mod history;
mod panels;
mod projects;
mod tutorial;
use panels::{inspector, tree};

const CANVAS: C = C::from_rgb(239, 243, 250);
const SUB: C = C::from_rgb(89, 105, 131);
const TINT: C = C::from_rgb(231, 237, 255);
const NAVY: C = C::from_rgb(23, 32, 55);
const WHITE: C = C::WHITE;
const TEMPLATE: &str = include_str!("../templates/greeting.rui");

fn text(s: impl Into<String>, size: f32, c: C) -> RichText {
    RichText::new(s).size(size).color(c)
}
fn button(s: &str, fg: C, bg: C, w: f32) -> Button<'static> {
    Button::new(text(s, 14., fg))
        .min_size(vec2(w, 32.))
        .fill(bg)
        .stroke(Stroke::NONE)
        .corner_radius(6)
}
fn title(ui: &mut Ui, s: &str) {
    ui.label(text(s, 18., INK).strong());
    ui.add_space(8.);
}
fn eyebrow(ui: &mut Ui, s: &str) {
    ui.label(text(s, 12., SUB).strong());
}
fn strip(fill: C, x: i8, y: i8) -> Frame {
    Frame::new()
        .fill(fill)
        .inner_margin(Margin::symmetric(x, y))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Design,
    Preview,
    Source,
    Rust,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Drag {
    Existing(usize),
    Palette(Kind),
}
struct Studio {
    external: external::Editor,
    cosmic: Option<editor::Cosmic>,
    tools: actions::Tools,
    doc: Document,
    project: Option<studio_core::project::Project>,
    project_dialog: projects::ProjectDialog,
    builds: build::Builds,
    dialog: files::Dialog,
    history: history::History,
    tutorial: tutorial::Tutorial,
    amount: usize,
    drag: Option<Drag>,
    line: Option<usize>,
    jump: Option<usize>,
    editor_epoch: u64,
    #[cfg(feature = "legacy-ide")]
    analyzer: Option<analyzer::Analyzer>,
    method: Option<usize>,
    event_method: Option<(usize, EventKind)>,
    tab: Tab,
    status: String,
    preview: Preview,
    anonymous: Anonymous,
    pending: Pending,
    confirm: bool,
    allow_close: bool,
}

impl Studio {
    fn new(doc: Document) -> Self {
        Self {
            tools: Default::default(),
            external: Default::default(),
            cosmic: Some(Default::default()),
            preview: Preview::from_plan(&doc.current.draft.plan),
            tab: if doc.current.valid() {
                Tab::Design
            } else {
                Tab::Source
            },
            status: doc
                .current
                .error
                .as_ref()
                .map_or_else(|| "Готово".into(), |e| format!("Ошибка   {e}")),
            doc,
            project: None,
            project_dialog: Default::default(),
            line: None,
            jump: None,
            method: None,
            event_method: None,
            editor_epoch: 0,
            #[cfg(feature = "legacy-ide")]
            analyzer: None,
            builds: Default::default(),
            dialog: Default::default(),
            history: Default::default(),
            tutorial: Default::default(),
            amount: 2,
            drag: None,
            pending: Default::default(),
            anonymous: Default::default(),
            confirm: false,
            allow_close: false,
        }
    }
    fn reset_preview(&mut self) {
        self.pending = Pending::default();
        self.anonymous = Anonymous::default();
        self.preview = Preview::from_plan(&self.doc.current.draft.plan);
    }
    fn save(&mut self) -> bool {
        if !self.sync_logic() {
            return false;
        }
        match self.doc.save() {
            Ok(()) => {
                self.status = format!("Сохранено   {}", self.doc.path().display());
                true
            }
            Err(e) => {
                self.status = format!("Ошибка   {e}");
                false
            }
        }
    }
    fn reflect(&mut self) {
        self.status = if let Some(e) = &self.doc.current.error {
            format!("Ошибка   {e}")
        } else if self.doc.dirty() {
            "Есть несохранённые изменения".into()
        } else {
            "Готово".into()
        };
    }
    fn restored(&mut self) {
        self.tools.clear();
        self.editor_epoch = self.editor_epoch.wrapping_add(1);
        self.reset_preview();
        self.line = None;
        self.jump = None;
        self.reflect();
        if self.doc.current.inspector_error {
            self.tab = Tab::Design;
        } else if !self.doc.current.valid() {
            self.tab = Tab::Source;
        }
    }
    fn open_method(&mut self, i: usize) {
        self.open_event_method(i, EventKind::Click);
    }
    fn open_event_method(&mut self, i: usize, event: EventKind) {
        if !self.sync_logic() {
            return;
        }
        match self.doc.event_handler(i, event) {
            Ok(pos) => {
                self.line = Some(pos.line);
                if cfg!(feature = "legacy-ide") {
                    self.jump = self.line;
                    self.tab = Tab::Rust;
                } else {
                    self.external.line = Some(pos.line);
                    self.external.open = true;
                }
                self.reset_preview();
                self.status = format!(
                    "{}   {}()   ·   строка {}",
                    if pos.created {
                        "Создан метод"
                    } else {
                        "Открыт метод"
                    },
                    pos.name,
                    pos.line
                );
            }
            Err(e) => {
                self.status = format!("Ошибка   {e}");
                self.external.open = true;
            }
        }
    }
    fn verify_form(&mut self) -> bool {
        if !self.sync_logic() {
            return false;
        }
        if let Err(e) = self.doc.preflight() {
            self.status = format!("Ошибка   {e}");
            if e.code == "E031" && !cfg!(feature = "legacy-ide") {
                self.external.open = true;
                self.external.line = Some(e.line);
            } else if e.code != "E040" {
                self.tab = if e.code == "E031" {
                    Tab::Rust
                } else {
                    Tab::Source
                };
                self.jump = Some(e.line);
                self.line = self.jump;
            }
            return false;
        }
        self.status = "Разметка и сигнатуры обработчиков проверены".into();
        true
    }
    fn start_build(&mut self, compile: bool) {
        if self.builds.running() {
            return;
        }
        self.builds.executable = None;
        if compile && !self.verify_form() {
            return;
        }
        if !self.save() {
            return;
        }
        match self.builds.start(&self.doc, self.project.as_ref(), compile) {
            Ok(()) => {
                self.status = if compile {
                    "Сборка…"
                } else {
                    "Экспорт… "
                }
                .into()
            }
            Err(e) => self.status = format!("Ошибка   {e}"),
        }
    }
    fn header(&mut self, ui: &mut Ui) {
        Panel::top("brand")
            .resizable(false)
            .exact_size(62.)
            .frame(strip(NAVY, 18, 0))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(31., 31.), egui::Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(r, 8, C::from_rgb(88, 115, 253));
                    for (x, y, w, h) in [(7., 7., 6., 17.), (16., 7., 8., 7.), (16., 17., 8., 7.)] {
                        p.rect_filled(
                            Rect::from_min_size(r.min + vec2(x, y), vec2(w, h)),
                            1.5,
                            WHITE,
                        );
                    }
                    ui.label(text("RUI Studio", 20., WHITE).strong());
                    ui.add_space(5.);
                    if ui
                        .add_enabled(
                            !self.builds.running(),
                            button("Файл", WHITE, C::from_rgb(40, 52, 80), 60.),
                        )
                        .on_hover_text("Открыть Ctrl+O · Создать Ctrl+N")
                        .clicked()
                    {
                        self.choose(false, None);
                    }
                    if ui.button("Проект").clicked() {
                        self.project_dialog.open = true;
                    }
                    if ui
                        .add(button("История", WHITE, C::from_rgb(40, 52, 80), 76.))
                        .clicked()
                    {
                        self.history.open = !self.history.open;
                    }
                    if ui
                        .add(button("Справка", WHITE, C::from_rgb(40, 52, 80), 76.))
                        .on_hover_text("Пошаговый урок «Первые шаги»  ·  F1")
                        .clicked()
                    {
                        self.tutorial.open = !self.tutorial.open;
                    }
                    ui.add_space(8.);
                    let name = self
                        .doc
                        .path()
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy();
                    ui.add(
                        egui::Label::new(text(
                            format!(
                                "{}{}",
                                name.chars()
                                    .take(if ui.available_width() < 700. { 10 } else { 20 })
                                    .collect::<String>(),
                                if self.doc.dirty() { "  •" } else { "" }
                            ),
                            15.,
                            C::from_rgb(203, 213, 238),
                        ))
                        .truncate(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let can_build = !self.builds.running() && self.doc.current.valid();
                        if ui
                            .add_enabled(
                                can_build,
                                button("Собрать", NAVY, C::from_rgb(116, 227, 198), 104.),
                            )
                            .on_hover_text("Сохранить и собрать приложение через Cargo  ·  F7")
                            .clicked()
                        {
                            self.start_build(true);
                        }
                        if ui
                            .add_enabled(
                                can_build,
                                button("Экспорт", WHITE, C::from_rgb(42, 56, 86), 86.),
                            )
                            .on_hover_text("Сохранить отдельный проект Cargo с исходниками")
                            .clicked()
                        {
                            self.start_build(false);
                        }
                        if ui
                            .add_enabled(
                                self.doc.current.valid(),
                                button("Сохранить", WHITE, C::from_rgb(67, 94, 226), 106.),
                            )
                            .clicked()
                        {
                            self.save();
                        }
                        ui.add_space(10.);
                        let bg = C::from_rgb(40, 52, 80);
                        if ui
                            .add_enabled(self.doc.can_redo(), button("Повторить", WHITE, bg, 96.))
                            .clicked()
                        {
                            self.doc.redo();
                            self.restored();
                        }
                        if ui
                            .add_enabled(self.doc.can_undo(), button("Отменить", WHITE, bg, 94.))
                            .clicked()
                        {
                            self.doc.undo();
                            self.restored();
                        }
                    });
                });
            });
        Panel::bottom("status")
            .resizable(false)
            .exact_size(34.)
            .frame(strip(WHITE, 18, 0))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(10., 10.), egui::Sense::hover());
                    let bad = self.status.starts_with("Ошибка");
                    ui.painter().circle_filled(
                        r.center(),
                        4.,
                        if bad {
                            C::from_rgb(196, 47, 63)
                        } else {
                            C::from_rgb(19, 162, 129)
                        },
                    );
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width() - 230., 24.),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.add(egui::Label::new(text(&self.status, 13., SUB)).truncate())
                                .on_hover_text(&self.status);
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(button("Журнал", SUB, CANVAS, 75.)).clicked() {
                            self.builds.visible = !self.builds.visible;
                        }
                        ui.label(text(
                            format!(
                                "UTF-8    /    {} элем.",
                                self.doc.current.draft.plan.children.len()
                            ),
                            13.,
                            SUB,
                        ));
                    });
                });
            });
    }
    fn center(&mut self, ui: &mut Ui) {
        Panel::top("tabs")
            .exact_size(52.)
            .resizable(false)
            .frame(strip(WHITE, 14, 0))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    for (tab, label) in [
                        (Tab::Design, "Дизайн"),
                        (Tab::Preview, "Предпросмотр"),
                        (Tab::Source, "Код RUI"),
                        (Tab::Rust, "Rust"),
                    ] {
                        if tab == Tab::Rust && !cfg!(feature = "legacy-ide") {
                            if ui.add(button("Внешняя IDE", BLUE, TINT, 116.)).clicked() {
                                self.external.line = None;
                                self.external.open = true;
                            }
                            continue;
                        }
                        let active = tab == self.tab;
                        let (fg, bg) = if active { (BLUE, TINT) } else { (SUB, WHITE) };
                        let w = match tab {
                            Tab::Rust => 54.,
                            Tab::Design => 74.,
                            _ => 82.,
                        };
                        if ui
                            .add_enabled(
                                !self.doc.current.inspector_error || tab == Tab::Design,
                                button(label, fg, bg, w),
                            )
                            .clicked()
                            && !active
                        {
                            self.tab = tab;
                            self.tools.clear();
                            self.reset_preview();
                            self.reflect();
                            self.jump = None;
                            self.line = None;
                            if tab == Tab::Preview && self.doc.current.valid() {
                                self.status = "Просмотр событий без запуска кода Rust".into();
                            }
                        }
                    }
                    if self.tab == Tab::Source
                        && ui
                            .button("В RUI 2")
                            .on_hover_text(
                                "Перевести форму на отступы. Ctrl+Z отменяет преобразование.",
                            )
                            .clicked()
                    {
                        match studio_core::convert(&self.doc.current.source) {
                            Ok(next) => {
                                self.doc.edit_source(next);
                                self.restored();
                            }
                            Err(e) => self.status = format!("Ошибка   {e}"),
                        }
                    }
                    if matches!(self.tab, Tab::Source | Tab::Rust) {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(button("Проверить · F8", BLUE, TINT, 128.)).clicked()
                            {
                                self.verify_form();
                            }
                            if ui.available_width() > 150. {
                                ui.label(text("Ctrl+S   Сохранить", 13., SUB));
                            }
                        });
                    }
                });
            });
        let code = matches!(self.tab, Tab::Source | Tab::Rust);
        egui::CentralPanel::default()
            .frame(Frame::new().fill(if code { NAVY } else { CANVAS }))
            .show(ui, |ui| {
                if code {
                    self.code(ui);
                } else {
                    self.canvas(ui);
                }
            });
    }
    fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.visuals_mut().override_text_color = Some(INK);
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1., BORDER);
        ui.visuals_mut().text_edit_bg_color = Some(C::from_rgb(248, 250, 253));
        ui.spacing_mut().item_spacing = vec2(8., 7.);
        if ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::WindowFocused(true)))
        }) {
            self.sync_logic();
        }
        self.shortcuts(&ctx);
        if let Some(msg) = self.builds.poll(&ctx) {
            self.status = msg;
        }
        self.header(ui);
        if let Some(message) = &self.doc.metadata_warning {
            ui.label(message);
        }
        self.builds.panel(ui);
        let before = self.doc.current.clone();
        let visual = self.tab == Tab::Design;
        if visual && !self.dialog.open && !self.confirm {
            self.tools.shortcuts(&ctx);
        }
        Panel::left("tree")
            .resizable(false)
            .exact_size(226.)
            .frame(strip(WHITE, 15, 18))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.;
                egui::ScrollArea::vertical()
                    .max_height((ui.available_height() - 84.).max(60.))
                    .auto_shrink([false, false])
                    .id_salt("left-scroll")
                    .show(ui, |ui| {
                        if visual {
                            ui.add_enabled_ui(self.doc.current.valid(), |ui| {
                                tree(
                                    ui,
                                    studio_core::explicit_column(&self.doc.current.source),
                                    &mut self.doc.current.draft,
                                    &mut self.drag,
                                    &mut self.method,
                                    &mut self.event_method,
                                    &mut self.tools,
                                )
                            });
                        } else {
                            self.outline(ui);
                        }
                    });
                ui.separator();
                ui.add_space(8.);
                eyebrow(ui, "ЦЕЛЬ СБОРКИ");
                ui.add_enabled_ui(!self.builds.running(), |ui| {
                    ui.radio_value(&mut self.builds.arm, false, "Текущий компьютер");
                    ui.radio_value(&mut self.builds.arm, true, "Linux ARM64  /  RK3576");
                });
            });
        let mut group_action = None;
        if matches!(self.tab, Tab::Design | Tab::Preview) {
            Panel::right("inspect")
                .resizable(false)
                .exact_size(264.)
                .frame(strip(WHITE, 18, 18))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("properties-scroll")
                        .show(ui, |ui| {
                            if !self.doc.current.valid() {
                                if let Some(error) = &self.doc.current.error {
                                    ui.colored_label(C::from_rgb(185, 47, 63), error.to_string());
                                }
                                if !self.doc.current.inspector_error {
                                    ui.label("Показана последняя корректная форма.");
                                    if ui.button("Исправить RUI").clicked() {
                                        self.tab = Tab::Source;
                                    }
                                }
                            }
                            ui.add_enabled_ui(
                                visual
                                    && (self.doc.current.valid()
                                        || self.doc.current.inspector_error),
                                |ui| {
                                    if let Some(idx) = self.tools.group {
                                        self.tools.properties(ui, &self.doc.current.draft, idx);
                                    } else if self.tools.selected.len() > 1 {
                                        title(
                                            ui,
                                            &format!("Выбрано · {}", self.tools.selected.len()),
                                        );
                                        self.tools.menu(ui);
                                    } else {
                                        inspector(
                                            ui,
                                            &mut self.doc.current.draft,
                                            &mut self.method,
                                            &mut self.event_method,
                                        )
                                    }
                                },
                            );
                            if visual
                                && self.doc.current.valid()
                                && self.tools.selected.len() <= 1
                                && self.doc.current.draft.selected.is_some()
                            {
                                group_action = panels::grouping(ui, &mut self.amount);
                            }
                        });
                });
        }
        let was_visual = matches!(self.tab, Tab::Design | Tab::Preview);
        if was_visual && before.draft.plan != self.doc.current.draft.plan {
            self.tools.clear();
            self.doc.update(before);
            self.reset_preview();
            self.reflect();
        }
        if let Some(action) = group_action
            && let Some(i) = self.doc.current.draft.selected
        {
            match studio_core::regroup(&self.doc.current.source, i, action, self.amount) {
                Ok(source) => {
                    self.doc.edit_source(source);
                    self.restored();
                    ctx.request_repaint();
                }
                Err(e) => self.status = format!("Ошибка   {e}"),
            }
        }
        let before = self.doc.current.clone();
        let before_tab = self.tab;
        self.center(ui);
        if matches!(self.tab, Tab::Design | Tab::Preview)
            && before.draft.plan != self.doc.current.draft.plan
        {
            self.tools.clear();
            self.doc.update(before);
            self.reset_preview();
            self.reflect();
        }
        if let Some(action) = self.tools.action.take() {
            self.apply_action(action);
            ctx.request_repaint();
        }
        if before_tab != self.tab {
            ctx.request_repaint();
        }
        if let Some(i) = self.method.take() {
            self.open_method(i);
            ctx.request_repaint();
        }
        if let Some((i, event)) = self.event_method.take() {
            self.open_event_method(i, event);
            ctx.request_repaint();
        }
        self.external_editor(&ctx);
        if self.drag.is_some() || self.tools.moving.is_some() {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            if ctx.input(|i| !i.pointer.primary_down() || i.key_pressed(egui::Key::Escape)) {
                self.drag = None;
                self.tools.moving = None;
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.doc.dirty() && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm = true;
        }
        if !self.confirm && !self.dialog.open {
            self.tutorial.show(&ctx);
            if self.history.show(&ctx, &mut self.doc) {
                self.restored();
            }
        }
        if !self.confirm {
            self.show_files(&ctx);
            self.project_window(&ctx);
        }
        if self.confirm {
            egui::Modal::new(egui::Id::unique("unsaved")).show(&ctx, |ui| {
                ui.heading("Сохранить изменения формы?");
                ui.horizontal(|ui| {
                    if ui.button("Сохранить").clicked() && self.save() {
                        self.allow_close = true;
                    }
                    if ui.button("Закрыть без сохранения").clicked() {
                        self.allow_close = true;
                    }
                    if ui.button("Отмена").clicked() {
                        self.confirm = false;
                    }
                });
                if self.allow_close {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        }
    }
}
impl Studio {
    fn commit(&mut self) {
        if !self.pending.is_empty() {
            for event in std::mem::take(&mut self.pending).commit(
                &self.doc.current.draft.plan,
                &mut self.preview,
                &mut self.anonymous,
            ) {
                self.status = format!("Событие   {event}()   ·   пользовательский код отключён");
            }
        }
    }
}
impl eframe::App for Studio {
    fn logic(&mut self, _: &egui::Context, _: &mut eframe::Frame) {
        self.commit();
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.draw(ui);
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arg = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    let studio = if let Some(path) = arg.as_ref().filter(|p| p.is_dir()) {
        let project = studio_core::project::Project::open(path)?;
        let name = project
            .forms()?
            .into_iter()
            .next()
            .ok_or("В проекте нет форм")?;
        let mut studio = Studio::new(project.open_form(&name)?);
        studio.project = Some(project);
        studio
    } else {
        Studio::new(match arg {
            Some(path) => Document::open(path, TEMPLATE)?,
            None => files::new_greeting(std::path::Path::new(""))?,
        })
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1180., 740.])
            .with_min_inner_size([960., 580.]),
        ..Default::default()
    };
    eframe::run_native(
        "RUI Studio",
        options,
        Box::new(move |cc| {
            rui_egui::configure(&cc.egui_ctx);
            Ok(Box::new(studio))
        }),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[cfg(feature = "legacy-ide")]
mod analyzer_ui_tests;
