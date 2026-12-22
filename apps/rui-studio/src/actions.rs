use super::*;
use std::collections::BTreeSet;
use studio_core::{Container, Destination, Node};

#[derive(Clone)]
pub enum Action {
    Copy,
    Paste,
    Duplicate,
    Delete,
    AddGroup(Container),
    MoveGroup(usize, usize),
    Drop(Drag, Destination),
    Place(Kind, usize, i16, i16),
    Settings(usize, u8, u8, Option<u16>),
    Center(usize, u8, u8),
    Flow(usize, u8, u8),
    Divider(usize, bool, u16),
    Split(usize, u8),
    Dock(usize, u8),
    MenuTitle(usize, String),
}
#[derive(Default)]
pub struct Tools {
    pub selected: BTreeSet<usize>,
    anchor: Option<usize>,
    pub group: Option<usize>,
    pub moving: Option<usize>,
    clip: Vec<Node>,
    pub action: Option<Action>,
}
impl Tools {
    pub fn clear(&mut self) {
        self.selected.clear();
        self.group = None;
        self.anchor = None;
    }
    pub fn select(&mut self, i: usize, sel: &mut Option<usize>, m: egui::Modifiers) {
        self.group = None;
        if m.shift {
            let start = self.anchor.or(*sel).unwrap_or(i);
            self.selected = (start.min(i)..=start.max(i)).collect();
        } else if m.command || m.ctrl {
            if self.selected.is_empty()
                && let Some(old) = *sel
            {
                self.selected.insert(old);
            }
            if !self.selected.insert(i) {
                self.selected.remove(&i);
            }
            self.anchor = Some(i);
        } else {
            self.selected.clear();
            self.selected.insert(i);
            self.anchor = Some(i);
        }
        *sel = if self.selected.contains(&i) {
            Some(i)
        } else {
            self.selected.last().copied()
        };
    }
    pub fn menu(&mut self, ui: &mut Ui) {
        for (s, a) in [
            ("Копировать", Action::Copy),
            ("Вставить", Action::Paste),
            ("Дублировать", Action::Duplicate),
            ("Удалить", Action::Delete),
        ] {
            if ui
                .add_enabled(
                    !matches!(a, Action::Paste) || !self.clip.is_empty(),
                    egui::Button::new(s),
                )
                .clicked()
            {
                self.action = Some(a);
                ui.close();
            }
        }
    }
    pub fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        ctx.input_mut(|input| {
            use egui::{Event, Key, Modifiers};
            if input.consume_key(Modifiers::COMMAND, Key::D) {
                self.action = Some(Action::Duplicate);
            } else if input.consume_key(Modifiers::NONE, Key::Delete) {
                self.action = Some(Action::Delete);
            } else if input.consume_key(Modifiers::COMMAND, Key::C)
                || input.events.contains(&Event::Copy)
            {
                self.action = Some(Action::Copy);
            } else if input.consume_key(Modifiers::COMMAND, Key::V)
                || input.events.iter().any(|e| matches!(e, Event::Paste(_)))
            {
                self.action = Some(Action::Paste);
            }
        });
    }
    pub fn header(
        &mut self,
        ui: &mut Ui,
        sel: &mut Option<usize>,
        drag: &mut Option<Drag>,
        idx: usize,
        label: &str,
    ) {
        let name = label.trim_start();
        let depth = (label.len() - name.len()) / 3;
        let glyph = if name == "Row" { "↔" } else { "↕" };
        let r = ui
            .horizontal(|ui| {
                if depth > 0 {
                    ui.add_space(depth.min(6) as f32 * 10.);
                }
                panels::node_row(ui, (glyph, BLUE), name, self.group == Some(idx), false)
            })
            .inner;
        if r.drag_started() && idx != 0 {
            self.moving = Some(idx);
        }
        if let Some(from) = self.moving
            && idx != from
            && r.contains_pointer()
        {
            ui.painter()
                .rect_stroke(r.rect, 3, Stroke::new(2., BLUE), egui::StrokeKind::Inside);
            if ui.input(|i| i.pointer.primary_released() && !i.key_pressed(egui::Key::Escape)) {
                self.action = Some(Action::MoveGroup(from, idx));
            }
        }
        if r.clicked() || r.secondary_clicked() {
            self.clear();
            self.group = Some(idx);
            *sel = None;
        }
        if let Some(op) = *drag
            && r.contains_pointer()
        {
            ui.painter()
                .rect_stroke(r.rect, 3, Stroke::new(2., BLUE), egui::StrokeKind::Inside);
            if ui.input(|i| i.pointer.primary_released()) {
                self.action = Some(Action::Drop(op, Destination::Inside(idx)));
                *drag = None;
            }
        }
        r.context_menu(|ui| {
            self.group_menu(ui);
            if ui
                .add_enabled(!self.clip.is_empty(), egui::Button::new("Вставить внутрь"))
                .clicked()
            {
                self.clear();
                self.group = Some(idx);
                *sel = None;
                self.action = Some(Action::Paste);
                ui.close();
            }
        });
    }
    fn group_menu(&mut self, ui: &mut Ui) {
        for kind in [
            Container::MenuBar,
            Container::Menu(0),
            Container::ToolBar,
            Container::Row,
            Container::Column,
            Container::Center(1, 1),
            Container::Divider(false, 0),
        ] {
            if ui.button(format!("Вложить {}", kind.tag())).clicked() {
                self.action = Some(Action::AddGroup(kind));
            }
        }
        if ui.button("Удалить контейнер с содержимым").clicked() {
            self.action = Some(Action::Delete);
        }
    }
    pub fn properties(&mut self, ui: &mut Ui, d: &Draft, index: usize) {
        fn find(items: &[studio_core::Layout], count: &mut usize) -> Option<(Container, u8, u8)> {
            for item in items {
                if let studio_core::Layout::Group {
                    kind,
                    padding,
                    gap,
                    items,
                } = item
                {
                    if *count == 0 {
                        return Some((*kind, *gap, *padding));
                    }
                    *count -= 1;
                    if let Some(found) = find(items, count) {
                        return Some(found);
                    }
                }
            }
            None
        }
        let (kind, mut gap, mut pad) = if index == 0 {
            (Container::Column, d.plan.gap, d.plan.padding)
        } else if let Some(v) = find(&d.plan.layout, &mut (index - 1)) {
            v
        } else {
            return;
        };
        title(ui, "Свойства");
        self.group_menu(ui);
        ui.label(text(kind.tag(), 16., BLUE));
        if let Container::Menu(id) = kind {
            let mut title = d
                .plan
                .menu_titles
                .get(usize::from(id))
                .cloned()
                .unwrap_or_default();
            if ui.text_edit_singleline(&mut title).changed()
                && !title.trim().is_empty()
                && d.plan.menu_titles.get(usize::from(id)) != Some(&title)
            {
                self.action = Some(Action::MenuTitle(index, title));
            }
        }
        if matches!(kind, Container::Panel | Container::DockPanel(_)) {
            let initial = if let Container::DockPanel(side) = kind {
                side
            } else {
                0
            };
            let mut side = initial;
            let name = match side {
                1 => "left",
                2 => "right",
                3 => "top",
                4 => "bottom",
                _ => "none",
            };
            egui::ComboBox::from_id_salt(("dock", index))
                .selected_text(name)
                .show_ui(ui, |ui| {
                    for (n, label) in [
                        (0, "none"),
                        (1, "left"),
                        (2, "right"),
                        (3, "top"),
                        (4, "bottom"),
                    ] {
                        ui.selectable_value(&mut side, n, label);
                    }
                })
                .response
                .accessible_name("dock");
            if side != initial {
                self.action = Some(Action::Dock(index, side));
            }
        }
        if matches!(kind, Container::Split | Container::SplitRatio(_)) {
            let initial = if let Container::SplitRatio(n) = kind {
                n
            } else {
                50
            };
            let mut ratio = initial;
            ui.add(egui::Slider::new(&mut ratio, 10..=90).text("Доля первой панели %"));
            if ratio != initial {
                self.action = Some(Action::Split(index, ratio));
            }
        }
        if let Container::Divider(vertical, length) = kind {
            let mut v = vertical;
            let mut len = length;
            ui.checkbox(&mut v, "Вертикальный");
            ui.add(
                egui::DragValue::new(&mut len)
                    .range(0..=2048)
                    .prefix("Длина "),
            );
            ui.label("0 — доступная длина для горизонтальной линии.");
            if (v, len) != (vertical, length) {
                self.action = Some(Action::Divider(index, v, len));
            }
            return;
        }
        if index != 0
            && matches!(
                kind,
                Container::Row
                    | Container::Column
                    | Container::RowAligned(..)
                    | Container::ColumnAligned(..)
            )
        {
            let (mut align, mut justify) = match kind {
                Container::RowAligned(a, j) | Container::ColumnAligned(a, j) => (a, j),
                _ => (0, 0),
            };
            let old = (align, justify);
            let name = |n| match n {
                0 => "start",
                1 => "center",
                2 => "end",
                _ => "stretch",
            };
            egui::ComboBox::from_id_salt(("align", index))
                .selected_text(name(align))
                .show_ui(ui, |ui| {
                    for (n, label) in [(0, "start"), (1, "center"), (2, "end"), (3, "stretch")] {
                        ui.selectable_value(&mut align, n, label);
                    }
                })
                .response
                .accessible_name("align");
            let label = match justify {
                0 => "start",
                1 => "center",
                2 => "end",
                _ => "space_between",
            };
            egui::ComboBox::from_id_salt(("justify", index))
                .selected_text(label)
                .show_ui(ui, |ui| {
                    for (n, label) in [
                        (0, "start"),
                        (1, "center"),
                        (2, "end"),
                        (3, "space_between"),
                    ] {
                        ui.selectable_value(&mut justify, n, label);
                    }
                })
                .response
                .accessible_name("justify");
            if (align, justify) != old {
                self.action = Some(Action::Flow(index, align, justify));
            }
        }
        if let Container::Center(x, y) = kind {
            ui.label("Положение содержимого");
            egui::Grid::new(("center-position", index)).show(ui, |ui| {
                for row in 0..3 {
                    for col in 0..3 {
                        if ui.selectable_label(x == col && y == row, "  ●  ").clicked() {
                            self.action = Some(Action::Center(index, col, row));
                        }
                    }
                    ui.end_row();
                }
            });
        }
        let mut dim = match kind {
            Container::Grid(n) => Some(u16::from(n)),
            Container::ScrollArea(h) => Some(h),
            Container::Canvas(_, h) if h > 0 => Some(h),
            _ => None,
        };
        let old = (gap, pad, dim);
        if !matches!(kind, Container::Canvas(..)) {
            ui.add(egui::Slider::new(&mut gap, 0..=96).text("Интервал"));
        }
        ui.add(egui::Slider::new(&mut pad, 0..=96).text("Отступ"));
        if let Some(v) = &mut dim {
            if matches!(kind, Container::Grid(_)) {
                ui.add(egui::Slider::new(v, 1..=12).text("Столбцы"));
                ui.label("Тяните элементы на пронумерованные ячейки. Grid заполняется слева направо, по строкам, без пустых мест.");
            } else if matches!(kind, Container::Canvas(..)) {
                ui.add(egui::Slider::new(v, 1..=8192).text("Высота"));
            } else {
                ui.add(egui::Slider::new(v, 32..=2048).text("Высота"));
            }
        }
        if (gap, pad, dim) != old {
            self.action = Some(Action::Settings(index, gap, pad, dim));
        }
        if ui
            .add_enabled(!self.clip.is_empty(), egui::Button::new("Вставить внутрь"))
            .clicked()
        {
            self.action = Some(Action::Paste);
        }
        ui.label("Перетащите виджет на название контейнера в дереве для вставки в конец.");
    }
}
impl Studio {
    pub fn apply_action(&mut self, op: Action) {
        if !self.doc.current.valid() {
            return;
        }
        let tools = &mut self.tools;
        let source = &self.doc.current.source;
        let d = &self.doc.current.draft;
        let mut selection = tools.selected.clone();
        if selection.is_empty()
            && let Some(i) = d.selected
        {
            selection.insert(i);
        }
        let copies = || {
            selection
                .iter()
                .filter_map(|i| d.plan.children.get(*i).cloned())
                .collect::<Vec<_>>()
        };
        let end = tools
            .group
            .map(Destination::Inside)
            .or_else(|| selection.last().copied().map(Destination::After))
            .unwrap_or(Destination::Inside(0));
        let empty = BTreeSet::new();
        let group = tools.group;
        let result = match op {
            Action::MoveGroup(from, into) => {
                studio_core::move_group(source, from, into).map(|s| (s, None))
            }
            Action::AddGroup(kind) => {
                studio_core::edit_group(source, group.unwrap_or(0), Some(kind)).map(|s| (s, None))
            }
            Action::Delete if group.is_some() => {
                studio_core::edit_group(source, group.unwrap_or(0), None).map(|s| (s, None))
            }
            Action::Copy => {
                tools.clip = copies();
                self.status = format!("Скопировано элементов · {}", tools.clip.len());
                return;
            }
            Action::Duplicate => studio_core::transfer(source, &empty, &copies(), Some(end)),
            Action::Paste => studio_core::transfer(source, &empty, &tools.clip, Some(end)),
            Action::Delete => studio_core::transfer(source, &selection, &[], None),
            Action::Drop(Drag::Existing(i), dest) => {
                if !selection.contains(&i) {
                    selection = BTreeSet::from([i]);
                }
                studio_core::transfer(source, &selection, &[], Some(dest))
            }
            Action::Place(kind, container, x, y) => {
                let mut next = d.clone();
                next.add(kind);
                let Some(node) = next.plan.children.get_mut(d.plan.children.len()) else {
                    return;
                };
                node.canvas = true;
                node.x = x;
                node.y = y;
                node.fill = false;
                let dest = Destination::Inside(container);
                let copies = std::slice::from_ref(node);
                studio_core::transfer(source, &empty, copies, Some(dest))
            }
            Action::Drop(Drag::Palette(kind), dest) => {
                let mut next = d.clone();
                next.add(kind);
                if next.plan.children.len() == d.plan.children.len() {
                    return;
                }
                studio_core::transfer(
                    source,
                    &empty,
                    next.plan
                        .children
                        .get(d.plan.children.len()..)
                        .unwrap_or_default(),
                    Some(dest),
                )
            }
            Action::MenuTitle(idx, ref title) => {
                studio_core::menu_settings(source, idx, title).map(|s| (s, None))
            }
            Action::Dock(idx, side) => {
                studio_core::dock_settings(source, idx, side).map(|s| (s, None))
            }
            Action::Split(idx, ratio) => {
                studio_core::split_settings(source, idx, ratio).map(|s| (s, None))
            }
            Action::Divider(idx, vertical, length) => {
                studio_core::divider_settings(source, idx, vertical, length).map(|s| (s, None))
            }
            Action::Flow(idx, align, justify) => {
                studio_core::flow_settings(source, idx, align, justify).map(|s| (s, None))
            }
            Action::Center(idx, x, y) => {
                studio_core::center_settings(source, idx, x, y).map(|s| (s, None))
            }
            Action::Settings(idx, gap, pad, dim) => {
                studio_core::container_settings(source, idx, gap, pad, dim).map(|s| (s, None))
            }
        };
        match result {
            Ok((s, i)) => {
                self.doc.edit_source(s);
                self.restored();
                self.doc.current.draft.selected = i;
                if matches!(op, Action::Settings(..)) {
                    self.tools.group = group;
                }
            }
            Err(e) => self.status = format!("Ошибка   {e}"),
        }
    }
}
