use super::*;
use egui::text::{CCursor, CCursorRange, LayoutJob};
use egui::{TextBuffer, TextEdit, TextFormat};
use std::sync::Arc;
const BACK: C = C::from_rgb(24, 33, 52);
const BASE: C = C::from_rgb(220, 229, 250);
const LINE: C = C::from_rgb(129, 147, 178);
fn colorize(ui: &Ui, buf: &dyn TextBuffer, _width: f32) -> Arc<egui::Galley> {
    let mut job = LayoutJob::default();
    let mut rest = buf.as_str();
    while let Some(c) = rest.chars().next() {
        let (n, c) = if rest.starts_with("//") {
            (
                rest.find('\n').unwrap_or(rest.len()),
                C::from_rgb(141, 161, 188),
            )
        } else if c == '"' {
            let mut esc = false;
            let mut end = rest.len();
            for (i, c) in rest.char_indices().skip(1) {
                if c == '\n' {
                    end = i;
                    break;
                }
                if c == '"' && !esc {
                    end = i + 1;
                    break;
                }
                esc = !esc && c == '\\';
            }
            (end, C::from_rgb(137, 226, 194))
        } else if c.is_alphanumeric() || c == '_' {
            let end = rest
                .find(|ch: char| !ch.is_alphanumeric() && ch != '_')
                .unwrap_or(rest.len());
            let token = rest.get(..end).unwrap_or_default();
            let color = match token {
                "Checkbox" | "Slider" | "ProgressBar" | "Image" | "ComboBox" | "RadioButton"
                | "Window" | "Label" | "Column" | "TextBox" | "Button" | "Form" | "Self"
                | "State" => C::from_rgb(135, 193, 255),
                "impl" | "pub" | "mut" | "if" | "else" | "use" | "fn" | "let" | "self"
                | "struct" | "return" | "true" | "false" => C::from_rgb(208, 169, 255),
                "fill" | "auto" => C::from_rgb(255, 201, 132),
                _ if c.is_numeric() => C::from_rgb(255, 201, 132),
                _ => BASE,
            };
            (end, color)
        } else {
            (c.len_utf8(), BASE)
        };
        let (token, tail) = rest.split_at(n);
        job.append(
            token,
            0.,
            TextFormat {
                font_id: FontId::monospace(14.),
                color: c,
                line_height: Some(21.),
                ..Default::default()
            },
        );
        rest = tail;
    }
    ui.fonts_mut(|f| f.layout_job(job))
}

impl Studio {
    pub(super) fn code(&mut self, ui: &mut Ui) {
        let rust = self.tab == Tab::Rust;
        let path = if rust {
            self.doc.rust_path()
        } else {
            self.doc.path()
        };
        let filename = path.file_name().unwrap_or_default().to_string_lossy();
        let err = self.doc.current.error.as_ref().map(ToString::to_string);
        let invalid = err.is_some() && !rust;
        strip(BACK, 16, 10).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(text(filename, 14., BASE).strong());
                if !rust && !invalid {
                    ui.label(text(
                        "  /  Форма синхронизирована",
                        13.,
                        C::from_rgb(130, 222, 193),
                    ));
                }
                if rust {
                    ui.label(text("  /  Rust 2024", 13., LINE));
                }
            });
            if invalid && let Some(message) = err {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .link(text(message, 14., C::from_rgb(255, 162, 162)))
                        .clicked()
                    {
                        self.jump = self.doc.current.error.as_ref().map(|e| e.line);
                    }
                });
            }
        });
        let mut code = if rust {
            self.doc.current.rust.clone()
        } else {
            self.doc.current.source.clone()
        };
        let label = if rust {
            "Код обработчиков Rust"
        } else {
            "Текст разметки RUI"
        };
        ui.spacing_mut().item_spacing = vec2(0., 0.);
        let w = ui.available_width();
        let h = ui.available_height();
        let mut changed = false;
        Frame::new().fill(BACK).show(ui, |ui| {
            ui.set_min_size(vec2(w, h));
            ui.visuals_mut().selection.bg_fill = C::from_rgb(60, 87, 146);
            ui.visuals_mut().selection.stroke.color = WHITE;
            ui.visuals_mut().override_text_color = Some(BASE);
            let mut area = egui::ScrollArea::both()
                .id_salt(("editor", rust))
                .auto_shrink([false, false]);
            if let Some(line) = self.jump {
                area = area.vertical_scroll_offset((line.saturating_sub(4) * 21) as f32);
            }
            area.show(ui, |ui| {
                ui.add_space(12.);
                ui.horizontal_top(|ui| {
                    ui.add_space(54.);
                    let mut out = TextEdit::multiline(&mut code)
                        .id_salt(("buffer", rust, self.editor_epoch))
                        .code_editor()
                        .font(FontId::monospace(14.))
                        .frame(Frame::new())
                        .margin(0)
                        .desired_rows((h / 18.).max(4.) as usize)
                        .desired_width((w - 74.).max(60.))
                        .char_limit(262144)
                        .layouter(&mut colorize)
                        .show(ui);
                    changed = out.response.changed();
                    let p = ui.painter();
                    for (n, row) in out.galley.rows.iter().enumerate() {
                        let pos = out.galley_pos + row.pos.to_vec2();
                        if pos.y < ui.clip_rect().top() - 24. || pos.y > ui.clip_rect().bottom() {
                            continue;
                        }
                        let flagged = invalid
                            && self
                                .doc
                                .current
                                .error
                                .as_ref()
                                .is_some_and(|e| e.line == n + 1);
                        let focus = self.line == Some(n + 1);
                        if flagged || focus {
                            p.rect_filled(
                                Rect::from_min_size(pos - vec2(50., 0.), vec2(39., 20.)),
                                3,
                                if flagged {
                                    C::from_rgb(157, 57, 79)
                                } else {
                                    BLUE
                                },
                            );
                        }
                        p.text(
                            pos - vec2(17., -2.),
                            Align2::RIGHT_TOP,
                            (n + 1).to_string(),
                            FontId::monospace(13.),
                            if flagged || focus { WHITE } else { LINE },
                        );
                    }
                    if let Some(line) = self.jump.take() {
                        let idx = code
                            .split_inclusive('\n')
                            .take(line.saturating_sub(1))
                            .map(|s| s.chars().count())
                            .sum::<usize>();
                        let cursor = CCursor::new(idx);
                        out.state
                            .cursor
                            .set_char_range(Some(CCursorRange::one(cursor)));
                        out.state.store(ui.ctx(), out.response.id);
                        out.response.request_focus();
                        ui.ctx().request_repaint();
                    }
                    egui::Response::clone(&out.response).accessible_name(label);
                });
            });
        });
        if changed {
            if rust {
                self.doc.edit_rust(code);
                self.line = None;
            } else {
                self.doc.edit_source(code);
                self.reset_preview();
            }
            self.reflect();
        }
    }
}
