//! One layout function for Studio and exported apps. No execution of user code.
use egui::{Color32, Rect, RichText, Stroke, StrokeKind, Ui, vec2};
use rui_model::{Container, DeclKey, FormPlan, Kind, Layout};
use rui_runtime::{Anonymous, Fields, Pending};

pub const INK: Color32 = Color32::from_rgb(28, 38, 57);
pub const BLUE: Color32 = Color32::from_rgb(47, 79, 207);
pub const BORDER: Color32 = Color32::from_rgb(206, 215, 230);

/// One interactive pass per frame until the adapter exposes input IDs.
pub fn configure(ctx: &egui::Context) {
    ctx.options_mut(|o| o.max_passes = std::num::NonZeroUsize::MIN);
    ctx.set_theme(egui::Theme::Light);
}

#[derive(Default)]
pub struct Painted {
    pub hits: Vec<egui::Response>,
    pub bounds: Vec<(DeclKey, Rect)>,
    pub selected: Option<usize>,
    pub drag: Option<usize>,
    pub open_method: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Live,
    Design(Option<usize>),
}

pub fn column(
    ui: &mut Ui,
    plan: &FormPlan,
    fields: &dyn Fields,
    anonymous: &Anonymous,
    events: &mut Pending,
    mode: Mode,
) -> Painted {
    let mut result = Painted::default();
    let margin = i8::try_from(plan.padding).unwrap_or(i8::MAX);
    egui::Frame::new().inner_margin(margin).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = plan.gap.into();
        ui.spacing_mut().interact_size.y = 32.;
        ui.visuals_mut().override_text_color = Some(INK);
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1., BORDER);
        ui.visuals_mut().text_edit_bg_color = Some(Color32::from_rgb(250, 251, 254));
        let mut cursor = 0;
        layout(ui, &plan.layout, &mut |ui| {
            let index = cursor;
            cursor += 1;
            let Some(n) = plan.children.get(index) else {
                return;
            };
            let full = ui.available_width().max(1.);
            let Some(key) = plan.key(index) else {
                return;
            };
            let current = n
                .name
                .as_deref()
                .and_then(|name| fields.get(name))
                .or_else(|| anonymous.get(&key))
                .unwrap_or(&n.text);
            let response = ui
                .push_id(&key, |ui| match n.kind {
                    Kind::Image => picture(ui, current, full, n.fill),
                    Kind::ComboBox | Kind::RadioButton => {
                        let mut v = n
                            .name
                            .as_deref()
                            .and_then(|id| fields.value(id))
                            .or_else(|| anonymous.value(&key))
                            .unwrap_or(n.value);
                        let old = v;
                        let mut options = |ui: &mut Ui| {
                            for (i, label) in current.split('|').take(101).enumerate() {
                                if n.kind == Kind::ComboBox {
                                    ui.selectable_value(&mut v, i as u8, label);
                                } else {
                                    ui.radio_value(&mut v, i as u8, label);
                                }
                            }
                        };
                        let label = current.split('|').nth(usize::from(old)).unwrap_or_default();
                        let r = if n.kind == Kind::ComboBox {
                            egui::ComboBox::from_id_salt("choice")
                                .width(if n.fill { full } else { full.min(172.) })
                                .selected_text(label)
                                .show_ui(ui, options)
                                .response
                                .accessible_name(n.name.as_deref().unwrap_or("Список"))
                        } else {
                            ui.horizontal_wrapped(&mut options).response
                        };
                        if mode == Mode::Live && v != old {
                            events.change(key.clone(), v);
                        }
                        r
                    }
                    Kind::Checkbox | Kind::Slider | Kind::ProgressBar => {
                        let mut v = n
                            .name
                            .as_deref()
                            .and_then(|name| fields.value(name))
                            .or_else(|| anonymous.value(&key))
                            .unwrap_or(n.value);
                        let r = if n.kind == Kind::Checkbox {
                            let mut checked = v != 0;
                            let w = egui::Checkbox::new(&mut checked, current);
                            let resp = if n.fill {
                                ui.add_sized([full, 32.], w)
                            } else {
                                ui.add(w)
                            };
                            v = u8::from(checked);
                            resp
                        } else if n.kind == Kind::Slider {
                            ui.spacing_mut().slider_width = if n.fill {
                                (full - 140.).max(40.)
                            } else {
                                full.min(150.)
                            };
                            ui.add(
                                egui::Slider::new(&mut v, 0..=100)
                                    .text(if current.is_empty() {
                                        "Уровень"
                                    } else {
                                        current
                                    })
                                    .show_value(true),
                            )
                        } else {
                            let bar = egui::ProgressBar::new(f32::from(v) / 100.)
                                .desired_width(if n.fill { full } else { full.min(190.) })
                                .desired_height(22.);
                            ui.add(if current.is_empty() {
                                bar.show_percentage()
                            } else {
                                bar.text(current)
                            })
                        };
                        if mode == Mode::Live && r.changed() {
                            events.change(key.clone(), v);
                        }
                        r
                    }
                    Kind::Label => {
                        let label =
                            egui::Label::new(RichText::new(current).size(16.).color(INK)).wrap();
                        if n.fill {
                            ui.add_sized([full, 22.], label)
                        } else {
                            ui.add(label)
                        }
                    }
                    Kind::Button => {
                        let btn = egui::Button::new(
                            RichText::new(current).size(15.).color(Color32::WHITE),
                        )
                        .fill(BLUE)
                        .stroke(Stroke::NONE)
                        .corner_radius(6)
                        .min_size(vec2(if n.fill { full } else { 0. }, 36.));
                        ui.spacing_mut().button_padding = vec2(16., 6.);
                        let r = ui.add(btn);
                        let r = if current.trim().is_empty() {
                            r.accessible_name(n.name.as_deref().unwrap_or("Кнопка"))
                        } else {
                            r
                        };
                        if mode == Mode::Live && r.clicked() {
                            let max_dist =
                                ui.ctx().options(|opts| opts.input_options.max_click_dist);
                            let mut activations = ui.input(|input| {
                                let mut down = None;
                                let mut clicks = Vec::new();
                                for event in &input.raw.events {
                                    if let egui::Event::PointerButton {
                                        pos,
                                        button: egui::PointerButton::Primary,
                                        pressed,
                                        modifiers,
                                    } = event
                                    {
                                        if *pressed {
                                            down = r.interact_rect.contains(*pos).then_some(*pos);
                                        } else if let Some(start) = down.take()
                                            && r.interact_rect.contains(*pos)
                                            && start.distance(*pos) <= max_dist
                                        {
                                            clicks.push((Some([pos.x, pos.y]), *modifiers));
                                        }
                                    }
                                }
                                clicks
                            });
                            if activations.is_empty() {
                                activations.push((
                                    r.interact_pointer_pos().map(|p| [p.x, p.y]),
                                    ui.input(|i| i.modifiers),
                                ));
                            }
                            for (input, (pos, m)) in (0u64..).zip(activations) {
                                use rui_runtime::{ClickEvent, Device, Modifiers, PointerButton};
                                let (time, touch) = ui.input(|i| {
                                    (
                                        i.time,
                                        i.raw
                                            .events
                                            .iter()
                                            .any(|e| matches!(e, egui::Event::Touch { .. })),
                                    )
                                });
                                events.activate(ClickEvent {
                                    sender: key.clone(),
                                    frame: ui.ctx().cumulative_frame_nr(),
                                    input,
                                    time,
                                    device: if pos.is_none() {
                                        Device::Keyboard
                                    } else if touch {
                                        Device::Touch
                                    } else {
                                        Device::Pointer
                                    },
                                    position: pos,
                                    button: pos.map(|_| PointerButton::Primary),
                                    modifiers: Modifiers {
                                        shift: m.shift,
                                        alt: m.alt,
                                        ctrl: m.ctrl,
                                        command: m.command,
                                    },
                                });
                            }
                        }
                        r
                    }
                    Kind::TextBox => {
                        let mut text = current.to_owned();
                        let w = if n.fill { full } else { full.min(190.) };
                        let edit = egui::TextEdit::singleline(&mut text)
                            .hint_text(n.placeholder.clone())
                            .font(egui::FontId::proportional(16.))
                            .margin(egui::Margin::symmetric(10, 8))
                            .desired_width(w)
                            .interactive(mode == Mode::Live);
                        let r = ui.add(edit).accessible_name(if n.placeholder.is_empty() {
                            n.name.as_deref().unwrap_or("Ввод")
                        } else {
                            &n.placeholder
                        });
                        if mode == Mode::Live && r.changed() {
                            events.edit(key.clone(), text);
                        }
                        r
                    }
                })
                .inner;
            let rect = response.rect;
            result.bounds.push((key.clone(), rect));
            if let Mode::Design(selected) = mode {
                let mut hit_rect = rect;
                hit_rect.max.x = hit_rect.max.x.max(hit_rect.min.x + 24.);
                let hit = ui
                    .interact(
                        hit_rect,
                        ui.scope_id().with(("select", key)),
                        egui::Sense::click_and_drag(),
                    )
                    .on_hover_and_drag_cursor(egui::CursorIcon::Grab);
                result.hits.push(hit.clone());
                if hit.drag_started() {
                    result.drag = Some(index);
                }
                if n.kind == Kind::Button && (hit.double_clicked() || response.double_clicked()) {
                    result.open_method = Some(index);
                }
                if hit.clicked() || response.clicked() {
                    result.selected = Some(index);
                }
                if selected == Some(index) || hit.hovered() {
                    let color = if selected == Some(index) {
                        BLUE
                    } else {
                        BORDER
                    };
                    ui.painter().rect_stroke(
                        rect.expand(3.),
                        5,
                        Stroke::new(1.5, color),
                        StrokeKind::Outside,
                    );
                }
            }
        });
    });
    if !events.is_empty() {
        ui.ctx().request_repaint();
    }
    result
}

fn layout(ui: &mut Ui, items: &[Layout], leaf: &mut dyn FnMut(&mut Ui)) {
    for (idx, item) in items.iter().enumerate() {
        let Layout::Group {
            kind,
            padding,
            gap,
            items,
        } = item
        else {
            leaf(ui);
            continue;
        };
        ui.push_id(("layout", idx), |ui| {
            let margin = f32::from(*padding).min((ui.available_width() - 1.).max(0.) / 2.);
            egui::Frame::new().inner_margin(margin).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(f32::from(*gap), f32::from(*gap));
                match kind {
                    Container::Column => layout(ui, items, leaf),
                    Container::ScrollArea(height) => {
                        egui::ScrollArea::vertical()
                            .id_salt("scroll")
                            .max_height(f32::from(*height))
                            .auto_shrink([false, true])
                            .show(ui, |ui| layout(ui, items, leaf));
                    }
                    Container::Row | Container::Grid(_) => {
                        let count = match kind {
                            Container::Grid(n) => usize::from(*n),
                            _ => items.len(),
                        }
                        .max(1);
                        let width = ui.available_width().max(1.);
                        ui.spacing_mut().item_spacing.x =
                            f32::from(*gap).min(width / count as f32 * 0.5);
                        for line in items.chunks(count) {
                            ui.columns(count, |cols| {
                                for (child, col) in line.iter().zip(cols) {
                                    col.with_layout(
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| layout(ui, std::slice::from_ref(child), leaf),
                                    );
                                }
                            });
                        }
                    }
                }
            });
        });
    }
}

fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut reader =
        image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(1024);
    limits.max_image_height = Some(1024);
    limits.max_alloc = Some(16 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().ok()?.into_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    ))
}
pub fn import_png(path: &std::path::Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut bytes = vec![];
    std::fs::File::open(path)?
        .take(122881)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 122880 || decode(&bytes).is_none() {
        return Err(std::io::Error::other("Нужен PNG до 120 КиБ и 1024 × 1024"));
    }
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
fn picture(ui: &mut Ui, hex: &str, width: f32, fill: bool) -> egui::Response {
    let id = ui.scope_id().with("picture");
    let hash = egui::Id::unique(hex);
    let cached = ui
        .ctx()
        .data(|d| d.get_temp::<(egui::Id, Option<egui::TextureHandle>)>(id));
    let texture = if let Some((old, t)) = cached
        && old == hash
    {
        t
    } else {
        let bytes: Option<Vec<u8>> = hex
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok())
            .collect();
        let t = bytes
            .and_then(|data| decode(&data))
            .map(|img| ui.ctx().load_texture("png", img, Default::default()));
        ui.ctx().data_mut(|d| d.insert_temp(id, (hash, t.clone())));
        t
    };
    if let Some(t) = texture {
        let size = t.resolution_vec2();
        let scale = width / size.x;
        ui.image((t.id(), size * if fill { scale } else { scale.min(1.) }))
    } else {
        ui.label(if hex.is_empty() {
            "Выберите PNG"
        } else {
            "Ошибка PNG"
        })
    }
}
