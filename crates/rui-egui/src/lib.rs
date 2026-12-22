//! One layout function for Studio and exported apps. No execution of user code.
use egui::{Color32, Rect, RichText, Stroke, StrokeKind, Ui, vec2};
use rui_model::{Container, DeclKey, FormPlan, Kind, Layout};
use rui_runtime::{Anonymous, Fields, Pending};

pub const INK: Color32 = Color32::from_rgb(28, 38, 57);
pub const BLUE: Color32 = Color32::from_rgb(47, 79, 207);
pub const BORDER: Color32 = Color32::from_rgb(206, 215, 230);
pub const MOBILE_BREAKPOINT: f32 = 480.;
pub fn mobile_layout(width: f32) -> bool {
    width < MOBILE_BREAKPOINT
}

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
    /// Visible drop cells, deepest first when hit-testing a nested Grid.
    pub grid_cells: Vec<GridCell>,
    pub canvases: Vec<(usize, Rect)>,
}

#[derive(Clone, Copy)]
pub struct GridCell {
    pub rect: Rect,
    pub container: usize,
    pub position: usize,
    pub row: usize,
    pub column: usize,
    pub accepts_drop: bool,
}

struct LayoutState {
    canvases: Vec<(usize, Rect)>,
    canvas_height: f32,
    next_container: usize,
    next_leaf: usize,
    menu_titles: Vec<String>,
    design: bool,
    grid_cells: Vec<GridCell>,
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
    let mut layout_state = LayoutState {
        canvases: vec![],
        canvas_height: plan.size.map_or(260., |(_, h)| f32::from(h)),
        next_container: 1,
        next_leaf: 0,
        menu_titles: plan.menu_titles.clone(),
        design: matches!(mode, Mode::Design(_)),
        grid_cells: vec![],
    };
    let margin = i8::try_from(plan.padding).unwrap_or(i8::MAX);
    egui::Frame::new().inner_margin(margin).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = plan.gap.into();
        let mobile = mobile_layout(ui.available_width());
        ui.spacing_mut().interact_size.y = if mobile { 44. } else { 32. };
        ui.visuals_mut().override_text_color = Some(INK);
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1., BORDER);
        ui.visuals_mut().text_edit_bg_color = Some(Color32::from_rgb(250, 251, 254));
        layout(ui, &plan.layout, &mut layout_state, &mut |ui, index| {
            let Some(n) = plan.children.get(index) else {
                return;
            };
            if mode == Mode::Live && !n.visible {
                return;
            }
            let mut child;
            let ui = if n.canvas {
                let area = ui.max_rect();
                let offset = vec2(f32::from(n.x), f32::from(n.y));
                let free = (area.size() - offset).max(vec2(1., 1.));
                let width = n.width.map_or(free.x, f32::from);
                let height = n.height.map_or(free.y, f32::from);
                let rect = Rect::from_min_size(area.min + offset, vec2(width, height));
                child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                child.set_clip_rect(rect.intersect(ui.clip_rect()));
                &mut child
            } else {
                ui
            };
            let full = ui.available_width().max(1.);
            let fill = n.fill || n.width.is_some();
            let height = |default| n.height.map_or(default, f32::from);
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
                .push_id(&key, |ui| {
                    if !n.enabled && mode == Mode::Live {
                        ui.disable();
                    }
                    match n.kind {
                        Kind::Image => picture(ui, current, full, fill),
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
                                    .width(if fill { full } else { full.min(172.) })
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
                                let resp = if fill {
                                    ui.add_sized([full, height(32.)], w)
                                } else {
                                    ui.add(w)
                                };
                                v = u8::from(checked);
                                resp
                            } else if n.kind == Kind::Slider {
                                ui.spacing_mut().slider_width = if fill {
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
                                    .desired_width(if fill { full } else { full.min(190.) })
                                    .desired_height(height(22.));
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
                            let color = n.color.map_or(INK, rgb);
                            let text = RichText::new(current).size(n.font_size.map_or(16., f32::from)).color(color);
                            let label = egui::Label::new(text).wrap();
                            if fill {
                                ui.add_sized([full, height(22.)], label)
                            } else {
                                ui.add(label)
                            }
                        }
                        Kind::Button => {
                            let color = n.color.map_or(Color32::WHITE, rgb);
                            let text = RichText::new(current).size(n.font_size.map_or(15., f32::from)).color(color);
                            let btn = egui::Button::new(text)
                                .fill(n.background.map_or(BLUE, rgb))
                                .stroke(Stroke::NONE)
                                .corner_radius(n.radius.unwrap_or(6))
                                .min_size(vec2(if fill { full } else { 0. }, height(36.)));
                            ui.spacing_mut().button_padding = vec2(16., 6.);
                            let r = ui.add(btn);
                            let r = if current.trim().is_empty() {
                                r.accessible_name(n.name.as_deref().unwrap_or("Кнопка"))
                            } else {
                                r
                            };
                            if mode == Mode::Live && r.clicked() {
                                if ui.stack().iter().any(|stack| stack.kind() == Some(egui::UiKind::Menu)) { ui.close(); }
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
                        Kind::TextBox | Kind::PasswordBox => {
                            let mut text = current.to_owned();
                            let w = if fill { full } else { full.min(190.) };
                            let edit_id = ui.make_persistent_id("text_box");
                            let submit = mode == Mode::Live && n.on_submit.is_some()
                                && ui.memory(|m| m.has_focus(edit_id))
                                && ui.input(|input| input.raw.events.iter().any(|e| matches!(e,
                                    egui::Event::Key { key: egui::Key::Enter, pressed: true, repeat: false, modifiers, .. }
                                    if modifiers.is_none()
                                )));
                            let edit = egui::TextEdit::singleline(&mut text)
                                .password(n.kind == Kind::PasswordBox)
                                .id(edit_id)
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
                            if submit && r.lost_focus() {
                                events.submit(ui.ctx().cumulative_frame_nr(), 0, key.clone());
                            }
                            r
                        }
                    }
                })
                .inner;
            let mut rect = response.rect;
            if n.canvas {
                if n.width.is_some() || n.fill {
                    rect.set_width(full);
                }
                if let Some(h) = n.height {
                    rect.set_height(f32::from(h));
                }
            }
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
                if hit.drag_started() && !n.canvas {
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
    result.canvases = layout_state.canvases;
    result.grid_cells = layout_state.grid_cells;
    if !events.is_empty() {
        ui.ctx().request_repaint();
    }
    result
}

fn rgb(value: u32) -> Color32 {
    let [_, r, g, b] = value.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

fn layout(
    ui: &mut Ui,
    items: &[Layout],
    state: &mut LayoutState,
    leaf: &mut dyn FnMut(&mut Ui, usize),
) {
    for (idx, item) in items.iter().enumerate() {
        let Layout::Group {
            kind,
            padding,
            gap,
            items,
        } = item
        else {
            let index = state.next_leaf;
            state.next_leaf += 1;
            leaf(ui, index);
            continue;
        };
        let container = state.next_container;
        state.next_container += 1;
        ui.push_id(("layout", idx), |ui| {
            let margin = f32::from(*padding).min((ui.available_width() - 1.).max(0.) / 2.);
            egui::Frame::new().inner_margin(margin).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(f32::from(*gap), f32::from(*gap));
                match kind {
                    Container::Canvas(w, h) => {
                        let width = if *w == 0 {
                            ui.available_width()
                        } else {
                            f32::from(*w)
                        };
                        let height = if *h == 0 {
                            state.canvas_height
                        } else {
                            f32::from(*h)
                        };
                        let (_, rect) = ui.allocate_space(vec2(width.max(1.), height));
                        if state.design {
                            state.canvases.push((container, rect));
                            ui.painter().rect_stroke(
                                rect,
                                0,
                                Stroke::new(1., BORDER),
                                StrokeKind::Inside,
                            );
                        }
                        let mut surface = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                        surface.set_clip_rect(rect.intersect(ui.clip_rect()));
                        for _ in items {
                            let index = state.next_leaf;
                            state.next_leaf += 1;
                            leaf(&mut surface, index);
                        }
                    }
                    Container::Column => layout(ui, items, state, leaf),
                    Container::Divider(vertical, length) => {
                        let length = if *length == 0 {
                            if *vertical { 32. } else { ui.available_width() }
                        } else {
                            f32::from(*length)
                        };
                        let size = if *vertical {
                            vec2(1., length)
                        } else {
                            vec2(length.max(1.), 1.)
                        };
                        let (_, rect) = ui.allocate_space(size);
                        let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
                        let points = if *vertical {
                            [rect.center_top(), rect.center_bottom()]
                        } else {
                            [rect.left_center(), rect.right_center()]
                        };
                        ui.painter().line_segment(points, stroke);
                    }
                    Container::Center(x, y) => {
                        let available = ui.available_size();
                        let viewport_height = (ui.clip_rect().bottom() - ui.cursor().top()).max(1.);
                        let size = vec2(
                            available.x.max(1.),
                            available.y.min(viewport_height).max(1.),
                        );
                        let (_, area) = ui.allocate_space(size);
                        let id = ui.make_persistent_id("center-size");
                        let measured = ui
                            .ctx()
                            .data(|d| d.get_temp::<egui::Vec2>(id))
                            .unwrap_or(size);
                        let offset = |axis: u8, available: f32, used: f32| {
                            (available - used).max(0.)
                                * match axis {
                                    0 => 0.,
                                    2 => 1.,
                                    _ => 0.5,
                                }
                        };
                        let origin = area.min
                            + vec2(
                                offset(*x, size.x, measured.x),
                                offset(*y, size.y, measured.y),
                            );
                        let mut child = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(Rect::from_min_max(origin, area.max))
                                .layout(egui::Layout::top_down(egui::Align::Min)),
                        );
                        child.set_clip_rect(area.intersect(ui.clip_rect()));
                        layout(&mut child, items, state, leaf);
                        let next = child.min_rect().size().min(size);
                        if (next - measured).length() > 0.5 {
                            ui.ctx().data_mut(|d| d.insert_temp(id, next));
                            ui.ctx().request_repaint();
                        }
                    }
                    Container::MenuBar => {
                        ui.horizontal_wrapped(|ui| layout(ui, items, state, leaf));
                    }
                    Container::ToolBar => {
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            aligned_flow(ui, items, state, leaf, true, 1, 0, *gap);
                        });
                    }
                    Container::Menu(id) => {
                        let title = state
                            .menu_titles
                            .get(usize::from(*id))
                            .cloned()
                            .unwrap_or_else(|| "Меню".into());
                        let mut shown = false;
                        ui.menu_button(title, |ui| {
                            shown = true;
                            layout(ui, items, state, leaf);
                        });
                        if !shown {
                            for child in items {
                                skip_layout(child, state);
                            }
                        }
                    }
                    Container::DockPanel(side) => {
                        let id = ui.make_persistent_id("dock-panel");
                        let panel = match side {
                            1 => egui::Panel::left(id).default_size(180.),
                            2 => egui::Panel::right(id).default_size(180.),
                            3 => egui::Panel::top(id).default_size(100.),
                            _ => egui::Panel::bottom(id).default_size(100.),
                        };
                        panel.show(ui, |ui| layout(ui, items, state, leaf));
                    }
                    Container::Panel => {
                        egui::Frame::group(ui.style())
                            .show(ui, |ui| layout(ui, items, state, leaf));
                    }
                    Container::View(active) | Container::Tabs(active) => {
                        let tab_id = ui.make_persistent_id("selected-tab");
                        let mut selected = usize::from(*active);
                        if matches!(kind, Container::Tabs(_)) && !state.design {
                            selected = ui
                                .ctx()
                                .data(|d| d.get_temp::<(u8, usize)>(tab_id))
                                .filter(|(initial, _)| initial == active)
                                .map_or(selected, |(_, page)| page);
                            ui.horizontal_wrapped(|ui| {
                                for i in 0..items.len() {
                                    if ui
                                        .selectable_label(
                                            selected == i,
                                            format!("Вкладка {}", i + 1),
                                        )
                                        .clicked()
                                    {
                                        selected = i;
                                        ui.ctx().data_mut(|d| d.insert_temp(tab_id, (*active, i)));
                                    }
                                }
                            });
                        }
                        for (i, child) in items.iter().enumerate() {
                            if state.design || selected == i {
                                layout(ui, std::slice::from_ref(child), state, leaf);
                            } else {
                                skip_layout(child, state);
                            }
                        }
                    }
                    Container::ScrollArea(height) => {
                        egui::ScrollArea::vertical()
                            .id_salt("scroll")
                            .max_height(f32::from(*height))
                            .auto_shrink([false, true])
                            .show(ui, |ui| layout(ui, items, state, leaf));
                    }
                    Container::RowAligned(align, justify)
                    | Container::ColumnAligned(align, justify) => {
                        aligned_flow(
                            ui,
                            items,
                            state,
                            leaf,
                            matches!(kind, Container::RowAligned(..)),
                            *align,
                            *justify,
                            *gap,
                        );
                    }
                    Container::Split | Container::SplitRatio(_) => {
                        let ratio = if let Container::SplitRatio(n) = kind {
                            *n
                        } else {
                            50
                        };
                        split_panes(ui, items, state, leaf, ratio);
                    }
                    Container::Row | Container::Grid(_) => {
                        if matches!(kind, Container::Row)
                            && items.iter().any(|item| {
                                matches!(
                                    item,
                                    Layout::Group {
                                        kind: Container::Divider(..),
                                        ..
                                    }
                                )
                            })
                        {
                            aligned_flow(ui, items, state, leaf, true, 1, 0, *gap);
                            return;
                        }
                        let mobile = mobile_layout(ui.ctx().content_rect().width());
                        if mobile {
                            layout(ui, items, state, leaf);
                            return;
                        }
                        let count = match kind {
                            Container::Grid(n) => usize::from(*n),
                            _ => items.len(),
                        }
                        .max(1);
                        let width = ui.available_width().max(1.);
                        ui.spacing_mut().item_spacing.x =
                            f32::from(*gap).min(width / count as f32 * 0.5);
                        if state.design && matches!(kind, Container::Grid(_)) {
                            let grid = GridRows {
                                container,
                                count,
                                items,
                            };
                            draw_grid(ui, grid, state, leaf);
                            return;
                        }
                        for line in items.chunks(count) {
                            ui.columns(count, |cols| {
                                for (child, col) in line.iter().zip(cols) {
                                    col.with_layout(
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| layout(ui, std::slice::from_ref(child), state, leaf),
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

fn skip_layout(item: &Layout, state: &mut LayoutState) {
    match item {
        Layout::Slot => state.next_leaf += 1,
        Layout::Group { items, .. } => {
            state.next_container += 1;
            for child in items {
                skip_layout(child, state);
            }
        }
    }
}

/// A resizable horizontal split. The dragged ratio is local to the egui context.
fn split_panes(
    ui: &mut Ui,
    items: &[Layout],
    state: &mut LayoutState,
    leaf: &mut dyn FnMut(&mut Ui, usize),
    initial: u8,
) {
    let width = ui.available_width().max(12.);
    let height = ui
        .available_height()
        .min((ui.clip_rect().bottom() - ui.cursor().top()).max(1.))
        .max(1.);
    let (_, area) = ui.allocate_space(vec2(width, height));
    let id = ui.make_persistent_id("split-ratio");
    let mut ratio = ui
        .ctx()
        .data(|d| d.get_temp::<(u8, f32)>(id))
        .filter(|(old, _)| *old == initial)
        .map_or(f32::from(initial) / 100., |(_, r)| r);
    let divider = area.left() + width * ratio;
    let handle = Rect::from_min_max(
        egui::pos2(divider - 4., area.top()),
        egui::pos2(divider + 4., area.bottom()),
    );
    let response = ui
        .interact(handle, id, egui::Sense::drag())
        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    if response.dragged()
        && let Some(pos) = response.interact_pointer_pos()
    {
        ratio = ((pos.x - area.left()) / width).clamp(0.1, 0.9);
        ui.ctx().data_mut(|d| d.insert_temp(id, (initial, ratio)));
        ui.ctx().request_repaint();
    }
    let x = area.left() + width * ratio;
    ui.painter().line_segment(
        [egui::pos2(x, area.top()), egui::pos2(x, area.bottom())],
        egui::Stroke::new(
            if response.hovered() || response.dragged() {
                2.
            } else {
                1.
            },
            ui.visuals().widgets.noninteractive.bg_stroke.color,
        ),
    );
    for (index, item) in items.iter().enumerate() {
        let rect = if index == 0 {
            Rect::from_min_max(
                area.min,
                egui::pos2((x - 5.).max(area.left()), area.bottom()),
            )
        } else {
            Rect::from_min_max(egui::pos2((x + 5.).min(area.right()), area.top()), area.max)
        };
        let mut pane = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("split-pane", index))
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        pane.set_clip_rect(rect.intersect(ui.clip_rect()));
        layout(&mut pane, std::slice::from_ref(item), state, leaf);
    }
}

/// Place each child once per frame. The previous frame supplies intrinsic sizes.
#[allow(clippy::too_many_arguments)]
fn aligned_flow(
    ui: &mut Ui,
    items: &[Layout],
    state: &mut LayoutState,
    leaf: &mut dyn FnMut(&mut Ui, usize),
    horizontal: bool,
    align: u8,
    justify: u8,
    gap: u8,
) {
    if items.is_empty() {
        return;
    }
    let id = ui.make_persistent_id("flow-sizes");
    let sizes = ui
        .ctx()
        .data(|d| d.get_temp::<Vec<egui::Vec2>>(id))
        .filter(|s| s.len() == items.len())
        .unwrap_or_else(|| vec![vec2(32., 32.); items.len()]);
    let available = ui.available_size();
    let height = available
        .y
        .min((ui.clip_rect().bottom() - ui.cursor().top()).max(1.))
        .max(1.);
    let width = available.x.max(1.);
    let gap = f32::from(gap);
    let main = |s: egui::Vec2| if horizontal { s.x } else { s.y };
    let cross = |s: egui::Vec2| if horizontal { s.y } else { s.x };
    let used =
        sizes.iter().map(|s| main(*s)).sum::<f32>() + gap * items.len().saturating_sub(1) as f32;
    let cross_used = sizes.iter().map(|s| cross(*s)).fold(1_f32, f32::max);
    let main_size = if horizontal {
        width
    } else if justify == 0 {
        used.min(height).max(1.)
    } else {
        height
    };
    let cross_size = if horizontal {
        cross_used.min(height)
    } else {
        width
    };
    let size = if horizontal {
        vec2(main_size, cross_size)
    } else {
        vec2(cross_size, main_size)
    };
    let (_, area) = ui.allocate_space(size);
    let extra = (main_size - used).max(0.);
    let mut offset = match justify {
        1 => extra * 0.5,
        2 => extra,
        _ => 0.,
    };
    let spacing = gap
        + if justify == 3 && items.len() > 1 {
            extra / (items.len() - 1) as f32
        } else {
            0.
        };
    let mut measured = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let old = sizes.get(index).copied().unwrap_or_default();
        let delta = (cross_size - cross(old)).max(0.)
            * match align {
                1 => 0.5,
                2 => 1.,
                _ => 0.,
            };
        let origin = area.min
            + if horizontal {
                vec2(offset, delta)
            } else {
                vec2(delta, offset)
            };
        let limit = if horizontal {
            egui::pos2(
                area.right(),
                if align == 3 {
                    area.bottom()
                } else {
                    area.bottom().max(origin.y + 1.)
                },
            )
        } else {
            egui::pos2(
                area.right().max(origin.x + 1.),
                area.bottom().max(origin.y + 1.),
            )
        };
        let layout_style = egui::Layout::top_down(egui::Align::Min)
            .with_cross_justify(!horizontal && align == 3)
            .with_main_justify(horizontal && align == 3);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("flow-child", index))
                .max_rect(Rect::from_min_max(origin, limit.max(origin + vec2(1., 1.))))
                .layout(layout_style),
        );
        child.set_clip_rect(ui.clip_rect());
        layout(&mut child, std::slice::from_ref(item), state, leaf);
        measured.push(child.min_rect().size());
        offset += main(old) + spacing;
    }
    if measured
        .iter()
        .zip(&sizes)
        .any(|(a, b)| (*a - *b).length() > 0.5)
    {
        ui.ctx().data_mut(|d| d.insert_temp(id, measured));
        ui.ctx().request_repaint();
    }
}

struct GridRows<'a> {
    container: usize,
    count: usize,
    items: &'a [Layout],
}

fn draw_grid(
    ui: &mut Ui,
    grid: GridRows<'_>,
    state: &mut LayoutState,
    leaf: &mut dyn FnMut(&mut Ui, usize),
) {
    let count = grid.count;
    let items = grid.items;
    // Keep an extra insertion cell available when the last row is full.
    for row in 0..=items.len() / count {
        ui.push_id(("grid_row", row), |ui| {
            let top = ui.cursor().min.y;
            let mut cells = Vec::with_capacity(count);
            let mut bottom = top + 44.;
            ui.columns(count, |cols| {
                for (column, col) in cols.iter_mut().enumerate() {
                    let position = row * count + column;
                    let range = col.max_rect().x_range();
                    let name = format!("{} · {}", row + 1, column + 1);
                    let label = RichText::new(name).size(12.).color(INK);
                    let caption = col.add(egui::Label::new(label).truncate());
                    caption.accessible_name(format!("Ячейка Grid {}, {}", row + 1, column + 1));
                    if let Some(item) = items.get(position) {
                        col.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                            layout(ui, std::slice::from_ref(item), state, leaf);
                        });
                    } else {
                        col.add_space(24.);
                    }
                    bottom = bottom.max(col.min_rect().bottom());
                    cells.push((position, column, range));
                }
            });
            for (position, column, x) in cells {
                let rect = Rect::from_min_max(egui::pos2(x.min, top), egui::pos2(x.max, bottom));
                let accepts_drop = position <= items.len();
                ui.painter().rect_stroke(
                    rect,
                    3,
                    Stroke::new(
                        1.,
                        if accepts_drop {
                            BORDER
                        } else {
                            BORDER.gamma_multiply(0.45)
                        },
                    ),
                    StrokeKind::Inside,
                );
                let rect = rect.intersect(ui.clip_rect());
                if rect.is_positive() {
                    state.grid_cells.push(GridCell {
                        rect,
                        container: grid.container,
                        position,
                        row,
                        column,
                        accepts_drop,
                    });
                }
            }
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

#[cfg(test)]
mod mobile_tests {
    use super::*;
    #[test]
    fn phone_width_uses_mobile_layout() {
        assert!(mobile_layout(320.));
        assert!(mobile_layout(479.9));
        assert!(!mobile_layout(480.));
    }
}

#[cfg(test)]
mod center_tests {
    use super::*;
    #[test]
    fn center_positions_a_nested_block() -> Result<(), &'static str> {
        let plan = FormPlan {
            instance: Default::default(),
            menu_titles: vec![],
            name: "main".into(),
            title: "Test".into(),
            size: None,
            gap: 0,
            padding: 0,
            layout: vec![Layout::Group {
                kind: Container::Center(1, 1),
                gap: 0,
                padding: 0,
                items: vec![Layout::Slot],
            }],
            children: vec![rui_model::Node::new(Kind::Label)],
        };
        let fields = rui_runtime::Preview::from_plan(&plan);
        let mut events = Pending::default();
        let anonymous = Anonymous::default();
        let ctx = egui::Context::default();
        let mut result = None;
        for _ in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(400., 300.))),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let painted = column(ui, &plan, &fields, &anonymous, &mut events, Mode::Live);
                result = painted.bounds.first().map(|(_, rect)| *rect);
            });
            output.textures_delta.clear();
        }
        let rect = result.ok_or("Нет элемента")?;
        assert!((rect.center().x - 200.).abs() < 12., "{rect:?}");
        assert!((rect.center().y - 150.).abs() < 12., "{rect:?}");
        Ok(())
    }
}

#[cfg(test)]
mod flow_tests {
    use super::*;
    #[test]
    fn row_distributes_children() -> Result<(), &'static str> {
        let plan = FormPlan {
            instance: Default::default(),
            menu_titles: vec![],
            name: "main".into(),
            title: "Test".into(),
            size: None,
            gap: 8,
            padding: 0,
            layout: vec![Layout::Group {
                kind: Container::RowAligned(1, 3),
                gap: 8,
                padding: 0,
                items: vec![Layout::Slot, Layout::Slot],
            }],
            children: vec![
                rui_model::Node::new(Kind::Label),
                rui_model::Node::new(Kind::Label),
            ],
        };
        let fields = rui_runtime::Preview::from_plan(&plan);
        let mut events = Pending::default();
        let anonymous = Anonymous::default();
        let ctx = egui::Context::default();
        let mut bounds = Vec::new();
        for _ in 0..5 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(400., 300.))),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                bounds = column(ui, &plan, &fields, &anonymous, &mut events, Mode::Live)
                    .bounds
                    .into_iter()
                    .map(|(_, rect)| rect)
                    .collect();
            });
            output.textures_delta.clear();
        }
        let first = bounds.first().ok_or("Нет первого элемента")?;
        let last = bounds.last().ok_or("Нет последнего элемента")?;
        assert!(first.left() < 15. && last.right() > 385., "{bounds:?}");
        Ok(())
    }
}

#[cfg(test)]
mod split_tests {
    use super::*;
    #[test]
    fn dragging_split_moves_second_pane() -> Result<(), &'static str> {
        let plan = FormPlan {
            instance: Default::default(),
            menu_titles: vec![],
            name: "main".into(),
            title: "Test".into(),
            size: None,
            gap: 0,
            padding: 0,
            layout: vec![Layout::Group {
                kind: Container::SplitRatio(50),
                gap: 0,
                padding: 0,
                items: vec![Layout::Slot, Layout::Slot],
            }],
            children: vec![
                rui_model::Node::new(Kind::Label),
                rui_model::Node::new(Kind::Label),
            ],
        };
        let fields = rui_runtime::Preview::from_plan(&plan);
        let mut events = Pending::default();
        let anonymous = Anonymous::default();
        let ctx = egui::Context::default();
        let mut bounds = Vec::new();
        let start = egui::pos2(200., 100.);
        let end = egui::pos2(120., 100.);
        let pointer = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: Default::default(),
        };
        for input_events in [
            vec![],
            vec![egui::Event::PointerMoved(start), pointer(start, true)],
            vec![egui::Event::PointerMoved(end)],
            vec![pointer(end, false)],
            vec![],
        ] {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(400., 300.))),
                events: input_events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                bounds = column(ui, &plan, &fields, &anonymous, &mut events, Mode::Live)
                    .bounds
                    .into_iter()
                    .map(|(_, rect)| rect)
                    .collect();
            });
            output.textures_delta.clear();
        }
        let second = bounds.last().ok_or("Нет второй панели")?;
        assert!(second.left() < 150., "{second:?}");
        Ok(())
    }
}

#[cfg(test)]
mod menu_tests {
    use super::*;
    #[test]
    fn closed_menu_keeps_following_widget_indices() -> Result<(), &'static str> {
        let mut action = rui_model::Node::new(Kind::Button);
        action.name = Some("action".into());
        let mut body = rui_model::Node::new(Kind::Label);
        body.name = Some("body".into());
        let plan = FormPlan {
            instance: Default::default(),
            name: "main".into(),
            title: "Test".into(),
            size: None,
            gap: 4,
            padding: 0,
            menu_titles: vec!["Файл".into()],
            children: vec![action, body],
            layout: vec![
                Layout::Group {
                    kind: Container::MenuBar,
                    gap: 0,
                    padding: 0,
                    items: vec![Layout::Group {
                        kind: Container::Menu(0),
                        gap: 0,
                        padding: 0,
                        items: vec![Layout::Slot],
                    }],
                },
                Layout::Group {
                    kind: Container::DockPanel(1),
                    gap: 0,
                    padding: 0,
                    items: vec![],
                },
                Layout::Slot,
            ],
        };
        let fields = rui_runtime::Preview::from_plan(&plan);
        let mut events = Pending::default();
        let anonymous = Anonymous::default();
        let ctx = egui::Context::default();
        let mut keys = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(400., 300.))),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                keys = column(ui, &plan, &fields, &anonymous, &mut events, Mode::Live)
                    .bounds
                    .into_iter()
                    .map(|(key, _)| key.local)
                    .collect();
            });
            output.textures_delta.clear();
        }
        assert_eq!(keys, vec!["body"]);
        Ok(())
    }
}
