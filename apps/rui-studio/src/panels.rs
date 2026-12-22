use super::*;

fn icon(kind: Kind) -> (&'static str, C) {
    match kind {
        Kind::Label => ("T", C::from_rgb(112, 69, 199)),
        Kind::PasswordBox => ("*", BLUE),
        Kind::TextBox => ("I", C::from_rgb(10, 131, 116)),
        Kind::Checkbox => ("C", BLUE),
        Kind::Slider => ("S", BLUE),
        Kind::ProgressBar => ("P", BLUE),
        Kind::ComboBox => ("V", BLUE),
        Kind::RadioButton => ("R", BLUE),
        Kind::Image => ("M", BLUE),
        Kind::Button => ("B", BLUE),
    }
}
fn row(ui: &mut Ui, kind: Kind, label: &str, chosen: bool, plus: bool) -> egui::Response {
    node_row(ui, icon(kind), label, chosen, plus)
}

pub(super) fn node_row(
    ui: &mut Ui,
    icon: (&str, C),
    label: &str,
    chosen: bool,
    plus: bool,
) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), 28.),
        egui::Sense::click_and_drag(),
    );
    let p = ui.painter();
    let (glyph, color) = icon;
    let start = r.left_center() + vec2(18., 0.);
    p.rect_filled(
        r,
        6,
        if chosen {
            TINT
        } else if response.hovered() || plus {
            CANVAS
        } else {
            WHITE
        },
    );
    p.rect_filled(
        Rect::from_center_size(start, vec2(21., 21.)),
        5,
        color.gamma_multiply(0.11),
    );
    p.text(
        start,
        Align2::CENTER_CENTER,
        glyph,
        FontId::monospace(14.),
        color,
    );
    p.text(
        start + vec2(21., 0.),
        Align2::LEFT_CENTER,
        label.chars().take(18).collect::<String>(),
        FontId::proportional(15.),
        if chosen { BLUE } else { INK },
    );
    if plus {
        p.text(
            r.right_center() - vec2(16., 0.),
            Align2::CENTER_CENTER,
            "+",
            FontId::proportional(19.),
            SUB,
        );
    }
    response
        .accessible_name(format!(
            "{} {}",
            if plus {
                "Добавить"
            } else {
                "Элемент"
            },
            label
        ))
        .on_hover_and_drag_cursor(egui::CursorIcon::Grab)
}

pub(super) fn tree(
    ui: &mut Ui,
    explicit: bool,
    d: &mut Draft,
    drag: &mut Option<Drag>,
    method: &mut Option<usize>,
    event_method: &mut Option<(usize, EventKind)>,
    tools: &mut actions::Tools,
) {
    title(ui, "Структура");
    use studio_core::{Object, ObjectTree};
    let mut bounds = vec![];
    let mut remove = None;
    ObjectTree::from_plan(&d.plan, explicit).visit(0, &mut |depth, object| {
        let level = depth.saturating_sub(1);
        let inset = level.min(7) as f32 * 10.;
        match object {
            Object::Window => {
                if ui
                    .add(button(
                        &format!("Window   {}", d.plan.name),
                        INK,
                        CANVAS,
                        ui.available_width(),
                    ))
                    .clicked()
                {
                    tools.clear();
                    d.selected = None;
                }
            }
            Object::Group(index, kind) => {
                let label = if let studio_core::Container::Menu(id) = kind {
                    format!(
                        "Menu · {}",
                        d.plan
                            .menu_titles
                            .get(usize::from(id))
                            .map_or("Меню", String::as_str)
                    )
                } else {
                    kind.header()
                };
                tools.header(
                    ui,
                    &mut d.selected,
                    drag,
                    index,
                    &format!("{}{label}", "   ".repeat(level)),
                );
            }
            Object::Widget(i) => {
                let Some(n) = d.plan.children.get(i) else {
                    return;
                };
                let label = n.name.as_deref().unwrap_or_else(|| n.kind.name());
                let r = ui
                    .horizontal(|ui| {
                        if inset > 0. {
                            ui.add_space(inset);
                        }
                        row(
                            ui,
                            n.kind,
                            label,
                            d.selected == Some(i) || tools.selected.contains(&i),
                            false,
                        )
                    })
                    .inner;
                bounds.push(r.rect);
                if r.drag_started() {
                    *drag = Some(Drag::Existing(i));
                }
                if r.double_clicked() && n.kind == Kind::Button {
                    *method = Some(i);
                }
                if r.clicked() {
                    tools.select(i, &mut d.selected, ui.input(|s| s.modifiers));
                }
                if r.secondary_clicked() && !tools.selected.contains(&i) {
                    tools.select(i, &mut d.selected, Default::default());
                }
                r.context_menu(|ui| tools.menu(ui));
            }

            Object::Event(i, kind) => {
                let Some((name, _)) = d.plan.children.get(i).and_then(|n| n.event(kind)) else {
                    return;
                };
                let event = match kind {
                    EventKind::Click => "OnClick",
                    EventKind::Change => "OnChange",
                    EventKind::Submit => "OnSubmit",
                };
                ui.horizontal(|ui| {
                    ui.add_space(inset);
                    let response = ui
                        .link(format!("{event}  {name}"))
                        .on_hover_text("Открыть обработчик. Правая кнопка — снять привязку.");
                    if response.clicked() {
                        *event_method = Some((i, kind));
                    }
                    response.context_menu(|ui| {
                        if ui.button("Снять привязку события").clicked() {
                            remove = Some((i, kind));
                            ui.close();
                        }
                    });
                });
            }
        }
    });
    if let Some((i, kind)) = remove
        && let Some(n) = d.plan.children.get_mut(i)
    {
        match kind {
            EventKind::Click => {
                n.handler = None;
                n.typed = false;
            }
            EventKind::Change => n.on_change = None,
            EventKind::Submit => n.on_submit = None,
        }
    }
    if let (Some(first), Some(last)) = (bounds.first(), bounds.last()) {
        canvas::drop_target(
            ui,
            tools,
            drag,
            first.union(*last).expand(4.).intersect(ui.clip_rect()),
            &bounds,
        );
    }
    ui.add_space(4.);
    ui.separator();
    ui.add_space(4.);
    title(ui, "Компоненты");
    ui.add_enabled_ui(d.plan.children.len() < MAX_NODES, |ui| {
        for k in [
            Kind::Label,
            Kind::TextBox,
            Kind::Button,
            Kind::Checkbox,
            Kind::Slider,
            Kind::ProgressBar,
            Kind::ComboBox,
            Kind::RadioButton,
            Kind::Image,
            Kind::PasswordBox,
        ] {
            let response = row(ui, k, k.name(), false, true);
            if response.drag_started() {
                *drag = Some(Drag::Palette(k));
            }
            if response.clicked() {
                if let Some(idx) = tools.group {
                    tools.action = Some(actions::Action::Drop(
                        Drag::Palette(k),
                        studio_core::Destination::Inside(idx),
                    ));
                } else {
                    d.add(k);
                }
            }
        }
        for kind in [
            studio_core::Container::MenuBar,
            studio_core::Container::ToolBar,
            studio_core::Container::Row,
            studio_core::Container::Column,
            studio_core::Container::Divider(false, 0),
        ] {
            let name = format!("Добавить {}", kind.tag());
            if ui.button(name).clicked() {
                tools.action = Some(actions::Action::AddGroup(kind));
            }
        }
    });
}
fn input(ui: &mut Ui, label: &str, value: &mut String) {
    let caption = ui.label(text(label, 14., SUB));
    ui.add(
        egui::TextEdit::singleline(value)
            .margin(Margin::symmetric(10, 8))
            .font(FontId::proportional(15.))
            .desired_width(f32::INFINITY),
    )
    .labelled_by(caption.id);
    ui.add_space(3.);
}
fn number(ui: &mut Ui, label: &str, value: &mut u8) {
    ui.horizontal(|ui| {
        let caption = ui.label(text(label, 14., SUB));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add(egui::DragValue::new(value).range(0..=96).suffix(" pt"))
                .labelled_by(caption.id);
        });
    });
}

fn event_binding(
    ui: &mut Ui,
    property: &str,
    payload: &str,
    binding: &mut Option<studio_core::EventBinding>,
) -> bool {
    let mut name = binding
        .as_ref()
        .map(|b| b.handler.clone())
        .unwrap_or_default();
    let mut typed = binding.as_ref().is_some_and(|b| b.typed);
    input(ui, property, &mut name);
    if !name.is_empty() {
        ui.checkbox(&mut typed, format!("Передавать {payload}"));
    }
    *binding = (!name.is_empty()).then_some(studio_core::EventBinding {
        handler: name,
        typed,
    });
    let label = if binding.is_some() {
        "Открыть Rust"
    } else {
        "Создать Rust"
    };
    ui.button(format!("{label}: {property}")).clicked()
}

pub(super) fn inspector(
    ui: &mut Ui,
    d: &mut Draft,
    method: &mut Option<usize>,
    event_method: &mut Option<(usize, EventKind)>,
) {
    title(ui, "Свойства");
    let len = d.plan.children.len();
    if let Some(i) = d.selected
        && let Some(n) = d.plan.children.get_mut(i)
    {
        ui.push_id(i, |ui| {
            ui.label(text(n.kind.name(), 15., BLUE).strong());
            ui.add_space(5.);
            let mut name = n.name.clone().unwrap_or_default();
            input(ui, "Имя", &mut name);
            n.name = (!name.is_empty()).then_some(name);
            match n.kind {
                Kind::ComboBox | Kind::RadioButton => {
                    input(ui, "Варианты через |", &mut n.text);
                    let last = n.text.split('|').count().saturating_sub(1).min(100) as u8;
                    n.value = n.value.min(last);
                    ui.horizontal(|ui| {
                        ui.label("Индекс");
                        ui.add(egui::DragValue::new(&mut n.value).range(0..=last))
                            .accessible_name("Индекс");
                    });
                }
                Kind::PasswordBox => {}
                Kind::Image => image_input(ui, &mut n.text),
                _ => input(ui, "Текст", &mut n.text),
            }
            if n.kind == Kind::Checkbox {
                let mut b = n.value != 0;
                ui.checkbox(&mut b, "Отмечен");
                n.value = u8::from(b);
            }
            if matches!(n.kind, Kind::Slider | Kind::ProgressBar) {
                ui.spacing_mut().slider_width = 90.;
                ui.add(egui::Slider::new(&mut n.value, 0..=100).text("Старт"));
            }
            if matches!(n.kind, Kind::TextBox | Kind::PasswordBox) {
                input(ui, "Подсказка", &mut n.placeholder);
            }
            if matches!(
                n.kind,
                Kind::TextBox
                    | Kind::PasswordBox
                    | Kind::Checkbox
                    | Kind::Slider
                    | Kind::ComboBox
                    | Kind::RadioButton
            ) && event_binding(ui, "on_change", "ChangeEvent", &mut n.on_change)
            {
                *event_method = Some((i, EventKind::Change));
            }
            if matches!(n.kind, Kind::TextBox | Kind::PasswordBox)
                && event_binding(ui, "on_submit", "SubmitEvent", &mut n.on_submit)
            {
                *event_method = Some((i, EventKind::Submit));
            }
            if n.kind == Kind::Button {
                let mut h = n.handler.clone().unwrap_or_default();
                input(ui, "Обработчик в Rust", &mut h);
                n.handler = (!h.is_empty()).then_some(h);
                if n.handler.is_some() {
                    ui.checkbox(&mut n.typed, "Передавать ClickEvent");
                } else {
                    n.typed = false;
                }
                if ui
                    .add(button(
                        if n.handler.is_some() {
                            "Открыть метод Rust"
                        } else {
                            "Создать метод Rust"
                        },
                        BLUE,
                        TINT,
                        ui.available_width(),
                    ))
                    .clicked()
                {
                    *method = Some(i);
                }
            }
            ui.horizontal(|ui| {
                ui.checkbox(&mut n.visible, "Виден");
                ui.checkbox(&mut n.enabled, "Доступен");
            });
            if matches!(n.kind, Kind::Label | Kind::Button) {
                ui.collapsing("Оформление", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Шрифт");
                        let default = if n.kind == Kind::Button { 15 } else { 16 };
                        let mut value = n.font_size.unwrap_or(default);
                        if ui
                            .add(egui::DragValue::new(&mut value).range(1..=96))
                            .accessible_name("Размер шрифта")
                            .changed()
                        {
                            n.font_size = Some(value);
                        }
                    });
                    tint(
                        ui,
                        "Текст",
                        &mut n.color,
                        if n.kind == Kind::Button { WHITE } else { INK },
                    );
                    if n.kind == Kind::Button {
                        tint(ui, "Фон", &mut n.background, BLUE);
                    }
                });
            }
            if n.canvas {
                ui.label("Положение в Canvas");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut n.x).prefix("X "));
                    ui.add(egui::DragValue::new(&mut n.y).prefix("Y "));
                });
                ui.label("Размер в пунктах · 0 = авто");
                let mut width = n.width.unwrap_or_default();
                let mut height = n.height.unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut width)
                            .range(0..=8192)
                            .prefix("Ш "),
                    );
                    ui.add(
                        egui::DragValue::new(&mut height)
                            .range(0..=8192)
                            .prefix("В "),
                    );
                });
                n.width = (width > 0).then_some(width);
                n.height = (height > 0).then_some(height);
                if n.width.is_some() {
                    n.fill = false;
                }
            }
            if ui.checkbox(&mut n.fill, "На всю ширину").changed() && n.fill {
                n.width = None;
            }
        });
        ui.add_space(8.);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(i > 0, button("Вверх", INK, CANVAS, 69.))
                .clicked()
            {
                d.shift(-1);
            }
            if ui
                .add_enabled(i + 1 < len, button("Вниз", INK, CANVAS, 62.))
                .clicked()
            {
                d.shift(1);
            }
            if ui
                .add(button(
                    "Удалить",
                    C::from_rgb(174, 49, 66),
                    C::from_rgb(255, 240, 243),
                    76.,
                ))
                .clicked()
            {
                d.delete();
            }
        });
        ui.add_space(4.);
        ui.separator();
        ui.add_space(10.);
    }
    if d.selected.is_some() {
        return;
    }
    eyebrow(ui, "ОКНО И РАСПОЛОЖЕНИЕ");
    ui.add_space(3.);
    input(ui, "Заголовок", &mut d.plan.title);
    number(ui, "Отступ внутри", &mut d.plan.padding);
    number(ui, "Интервал", &mut d.plan.gap);
}

impl Studio {
    pub(super) fn outline(&mut self, ui: &mut Ui) {
        let rust = self.tab == Tab::Rust;
        title(
            ui,
            if rust {
                "Обработчики"
            } else {
                "Структура"
            },
        );
        let mut count = 0;
        for (i, n) in self.doc.current.draft.plan.children.iter().enumerate() {
            if rust && n.kind != Kind::Button {
                continue;
            }
            count += 1;
            let name = if rust {
                n.handler.as_deref().unwrap_or("Создать метод")
            } else {
                n.name.as_deref().unwrap_or_else(|| n.kind.name())
            };
            let response = row(
                ui,
                n.kind,
                name,
                self.doc.current.draft.selected == Some(i),
                false,
            );
            if response.clicked() && self.doc.current.valid() {
                if rust {
                    self.method = Some(i);
                } else {
                    self.doc.current.draft.selected = Some(i);
                    if self.tab == Tab::Source {
                        self.jump = studio_core::node_line(&self.doc.current.source, i);
                        self.line = self.jump;
                    }
                }
            }
        }
        if count == 0 {
            ui.label("Нет элементов");
        }
        ui.add_space(4.);
        if rust {
            ui.label(text(
                "Выберите кнопку, чтобы открыть или создать метод.",
                13.,
                SUB,
            ));
        }
        if self.tab == Tab::Preview {
            ui.label(text(
                "Запуск пользовательского кода отключён. Событие показано в строке состояния.",
                13.,
                SUB,
            ));
        }
    }
}

pub(super) fn grouping(ui: &mut Ui, amount: &mut usize) -> Option<Option<studio_core::Container>> {
    use studio_core::Container::*;
    let mut action = None;
    ui.separator();
    eyebrow(ui, "ГРУППИРОВКА");
    ui.horizontal(|ui| {
        ui.label("Начиная с выбранного");
        ui.add(egui::DragValue::new(amount).range(1..=256))
            .accessible_name("Число элементов");
    });
    for pair in [[Row, Column], [Grid(2), ScrollArea(120)]] {
        ui.horizontal(|ui| {
            for kind in pair {
                if ui.add(button(kind.tag(), BLUE, TINT, 108.)).clicked() {
                    action = Some(Some(kind));
                }
            }
        });
    }
    for pair in [[Panel, Split], [View(0), Tabs(0)]] {
        ui.horizontal(|ui| {
            for kind in pair {
                if ui.add(button(kind.tag(), BLUE, TINT, 108.)).clicked() {
                    action = Some(Some(kind));
                }
            }
        });
    }
    if ui.add(button("Center", BLUE, TINT, 108.)).clicked() {
        action = Some(Some(Center(1, 1)));
    }
    if ui.add(button("Canvas", BLUE, TINT, 108.)).clicked() {
        action = Some(Some(Canvas(0, 240)));
    }
    if ui.button("Снять группировку").clicked() {
        action = Some(None);
    }
    action
}

fn image_input(ui: &mut Ui, hex: &mut String) {
    let id = ui.scope_id().with("path");
    let (mut path, mut msg) = ui
        .data(|d| d.get_temp::<(String, String)>(id))
        .unwrap_or_default();
    input(ui, "Путь к PNG", &mut path);
    if ui.button("Встроить PNG").clicked() {
        match rui_egui::import_png(std::path::Path::new(path.trim())) {
            Ok(data) => {
                *hex = data;
                msg.clear();
            }
            Err(e) => msg = e.to_string(),
        }
    }
    if !msg.is_empty() {
        ui.label(&msg);
    }
    ui.data_mut(|d| d.insert_temp(id, (path, msg)));
}

fn tint(ui: &mut Ui, label: &str, value: &mut Option<u32>, default: C) {
    ui.horizontal(|ui| {
        ui.label(label);
        let color = value.map_or(default, |rgb| {
            let [_, r, g, b] = rgb.to_be_bytes();
            C::from_rgb(r, g, b)
        });
        let mut rgb = [color.r(), color.g(), color.b()];
        if ui.color_edit_button_srgb(&mut rgb).changed() {
            let [r, g, b] = rgb;
            *value = Some(u32::from_be_bytes([0, r, g, b]));
        }
        if ui.small_button("Сброс").clicked() {
            *value = None;
        }
    });
}
