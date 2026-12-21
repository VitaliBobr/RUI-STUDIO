use super::*;
impl Studio {
    pub(super) fn canvas(&mut self, ui: &mut Ui) {
        let area = ui.max_rect();
        let p = ui.painter();
        for x in 0..(area.width() / 18.) as i32 {
            for y in 0..(area.height() / 18.) as i32 {
                p.circle_filled(
                    area.min + vec2(x as f32 * 18. + 9., y as f32 * 18. + 9.),
                    1.,
                    C::from_rgb(207, 216, 231),
                );
            }
        }
        let w = (area.width() - 40.).clamp(160., 414.);
        let left = ((area.width() - w) * 0.5).max(0.);
        let top = ((area.height() - 330.) * 0.36).clamp(26., 128.);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(top);
                ui.horizontal_top(|ui| {
                    ui.add_space((left - 8.).max(0.));
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        Frame::new()
                            .fill(WHITE)
                            .stroke(Stroke::new(1., BORDER))
                            .corner_radius(10)
                            .show(ui, |ui| {
                                ui.set_width(w - 2.);
                                ui.set_min_height(290.);
                                ui.spacing_mut().item_spacing.y = 0.;
                                let (bar, _) =
                                    ui.allocate_exact_size(vec2(w - 2., 43.), egui::Sense::hover());
                                let p = ui.painter();
                                p.line_segment(
                                    [bar.left_bottom(), bar.right_bottom()],
                                    Stroke::new(1., BORDER),
                                );
                                p.text(
                                    bar.left_center() + vec2(16., 0.),
                                    Align2::LEFT_CENTER,
                                    &self.doc.current.draft.plan.title,
                                    FontId::proportional(16.),
                                    INK,
                                );
                                let mode = if self.tab == Tab::Design {
                                    Mode::Design(self.doc.current.draft.selected)
                                } else {
                                    Mode::Live
                                };
                                let out = rui_egui::column(
                                    ui,
                                    &self.doc.current.draft.plan,
                                    &self.preview,
                                    &self.anonymous,
                                    &mut self.pending,
                                    mode,
                                );
                                if let Some(index) = out.drag {
                                    self.drag = Some(Drag::Existing(index));
                                }
                                if let Some(i) = out.open_method {
                                    self.method = Some(i);
                                }
                                if self.tab == Tab::Design && self.doc.current.valid() {
                                    let r = ui.min_rect().intersect(ui.clip_rect());
                                    let items: Vec<_> =
                                        out.hits.iter().map(|hit| hit.interact_rect).collect();
                                    if !grid_drop_target(
                                        ui,
                                        &mut self.tools,
                                        &mut self.drag,
                                        &out.grid_cells,
                                    ) {
                                        canvas::drop_target(
                                            ui,
                                            &mut self.tools,
                                            &mut self.drag,
                                            r,
                                            &items,
                                        );
                                    }
                                }
                                if let Some(i) = out.selected {
                                    self.tools.select(
                                        i,
                                        &mut self.doc.current.draft.selected,
                                        ui.input(|s| s.modifiers),
                                    );
                                }
                                for (i, hit) in out.hits.iter().enumerate() {
                                    if self.tools.selected.contains(&i) {
                                        ui.painter().rect_stroke(
                                            hit.interact_rect.expand(2.),
                                            4,
                                            Stroke::new(1.5, BLUE),
                                            egui::StrokeKind::Inside,
                                        );
                                    }
                                    if hit.secondary_clicked() && !self.tools.selected.contains(&i)
                                    {
                                        self.tools.select(
                                            i,
                                            &mut self.doc.current.draft.selected,
                                            Default::default(),
                                        );
                                    }
                                    hit.context_menu(|ui| self.tools.menu(ui));
                                }
                            });
                        ui.add_space(8.);
                        ui.horizontal(|ui| {
                            ui.label(text(
                                format!("Window  /  {}", self.doc.current.draft.plan.name),
                                13.,
                                SUB,
                            ));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(text(format!("{:.0} pt", w - 2.), 13., SUB));
                            });
                        });
                    });
                });
                ui.add_space(20.);
                if self.tab == Tab::Design {
                    ui.vertical_centered(|ui| {
                        ui.label(text("Перетащите компонент на форму", 14., SUB));
                        ui.label(text(
                            "В Grid номер ячейки показывает строку и столбец",
                            13.,
                            SUB,
                        ));
                        ui.label(text("Двойной щелчок по кнопке открывает Rust", 13., SUB));
                    });
                }
                ui.add_space(20.);
            });
    }
}

fn grid_drop_target(
    ui: &Ui,
    tools: &mut actions::Tools,
    drag: &mut Option<Drag>,
    cells: &[rui_egui::GridCell],
) -> bool {
    let Some(action) = *drag else {
        return false;
    };
    let Some(pos) = ui.input(|i| i.pointer.interact_pos()) else {
        return false;
    };
    let Some(cell) = cells.iter().find(|c| c.rect.contains(pos)) else {
        return false;
    };
    if cell.accepts_drop && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        ui.painter()
            .rect_filled(cell.rect, 3, BLUE.gamma_multiply(0.12));
        ui.painter().rect_stroke(
            cell.rect,
            3,
            Stroke::new(2., BLUE),
            egui::StrokeKind::Inside,
        );
        if ui.input(|i| i.pointer.primary_released()) {
            tools.action = Some(actions::Action::Drop(
                action,
                studio_core::Destination::GridCell {
                    container: cell.container,
                    position: cell.position,
                },
            ));
            *drag = None;
        }
    }
    true
}

pub(super) fn drop_target(
    ui: &Ui,
    tools: &mut actions::Tools,
    drag: &mut Option<Drag>,
    area: Rect,
    items: &[Rect],
) {
    let Some(action) = *drag else {
        return;
    };
    let Some(pos) = ui.input(|i| i.pointer.interact_pos()) else {
        return;
    };
    if !area.contains(pos) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        return;
    }
    use studio_core::Destination;
    let mut target = Destination::Inside(0);
    let mut a = area.left_top() + vec2(4., 4.);
    let mut b = area.right_top() + vec2(-4., 4.);
    if let Some((i, r)) = items
        .iter()
        .enumerate()
        .filter(|(_, r)| r.is_positive())
        .min_by(|(_, x), (_, y)| {
            x.distance_sq_to_pos(pos)
                .total_cmp(&y.distance_sq_to_pos(pos))
        })
    {
        let side = items.iter().any(|other| {
            other != r && other.is_positive() && other.y_range().contains(r.center().y)
        });
        let before = if side {
            pos.x < r.center().x
        } else {
            pos.y < r.center().y
        };
        target = if before {
            Destination::Before(i)
        } else {
            Destination::After(i)
        };
        if side {
            let x = if before {
                r.left() - 3.
            } else {
                r.right() + 3.
            };
            a = egui::pos2(x, r.top());
            b = egui::pos2(x, r.bottom());
        } else {
            let y = if before {
                r.top() - 3.
            } else {
                r.bottom() + 3.
            };
            a = egui::pos2(r.left(), y);
            b = egui::pos2(r.right(), y);
        }
        ui.painter().rect_filled(*r, 3, BLUE.gamma_multiply(0.10));
    }
    ui.painter().line_segment([a, b], Stroke::new(2., BLUE));
    ui.painter().circle_filled(a, 3., BLUE);
    if ui.input(|i| i.pointer.primary_released()) {
        tools.action = Some(actions::Action::Drop(action, target));
        *drag = None;
    }
}
