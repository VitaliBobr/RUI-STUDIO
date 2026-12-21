use super::*;
use egui::text::{CCursor, CCursorRange, LayoutJob};
use egui::{Key, Modifiers, TextBuffer, TextEdit, TextFormat};
use std::sync::Arc;
use studio_core::completion;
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

#[derive(Clone, Default)]
struct CompletionUi {
    caret: usize,
    selected: usize,
    count: usize,
    open: bool,
    dismissed: bool,
    popup: Option<Rect>,
}

#[derive(Default)]
struct CompletionKeys {
    manual: bool,
    accept: bool,
    escape: bool,
    step: isize,
}

fn editor_filter(popup_open: bool) -> egui::EventFilter {
    egui::EventFilter {
        tab: true,
        horizontal_arrows: true,
        vertical_arrows: true,
        escape: popup_open,
    }
}

impl CompletionUi {
    fn keys(&self, ui: &Ui, id: egui::Id) -> CompletionKeys {
        if !ui.memory(|m| m.has_focus(id)) {
            return CompletionKeys::default();
        }
        ui.input_mut(|input| {
            let manual = input.consume_key(Modifiers::CTRL, Key::Space);
            let active = self.count > 0;
            let mut plain_key = |key| {
                let mut pressed = false;
                input.events.retain(|event| {
                    let matched = matches!(event, egui::Event::Key { key: k, pressed: true, modifiers, .. } if *k == key && modifiers.is_none());
                    pressed |= matched;
                    !matched
                });
                pressed
            };
            let escape = self.popup.is_some() && plain_key(Key::Escape);
            let accept = active && !escape && (plain_key(Key::Enter) || plain_key(Key::Tab));
            let step = if active && !escape && !accept {
                isize::from(plain_key(Key::ArrowDown)) - isize::from(plain_key(Key::ArrowUp))
            } else {
                0
            };
            CompletionKeys {
                manual,
                accept,
                escape,
                step,
            }
        })
    }

    fn show(
        &mut self,
        ui: &Ui,
        out: &egui::text_edit::TextEditOutput,
        input: CompletionInput<'_>,
    ) -> bool {
        let CompletionInput {
            keys,
            code,
            rust,
            plan,
            rust_source,
            edited,
        } = input;
        let id = out.response.id;
        let using_popup = self.popup.is_some_and(|rect| {
            ui.input(|i| {
                i.pointer
                    .interact_pos()
                    .is_some_and(|pos| rect.contains(pos))
                    && (i.pointer.any_down() || i.pointer.any_released())
            })
        });
        let cursor = out
            .cursor_range
            .filter(|c| c.primary == c.secondary)
            .map(|c| c.primary)
            .or_else(|| using_popup.then(|| CCursor::new(self.caret)));
        let Some(cursor) = cursor.filter(|_| out.response.has_focus() || using_popup) else {
            *self = Self::default();
            return false;
        };
        let moved = self.caret != cursor.index.0;
        if edited || moved || keys.manual {
            self.dismissed = false;
            self.selected = 0;
        }
        self.caret = cursor.index.0;
        self.count = 0;
        self.popup = None;
        if keys.escape {
            self.open = false;
            self.dismissed = true;
        }
        let Some(hint) = completion::analyze(code, cursor.index.0, rust, plan, rust_source) else {
            self.open = false;
            return false;
        };
        if keys.manual || (edited && hint.trigger) {
            self.open = true;
        } else if edited || (moved && !using_popup) {
            self.open = false;
        }
        let choices = if self.open {
            hint.candidates.as_slice()
        } else {
            &[]
        };
        let sig = hint.signature.as_deref().filter(|_| !self.dismissed);
        if choices.is_empty() && sig.is_none() {
            return false;
        }
        let cursor_rect = out
            .galley
            .pos_from_cursor(cursor)
            .translate(out.galley_pos.to_vec2() - vec2(out.galley.rect.left(), 0.));
        if !out.text_clip_rect.intersects(cursor_rect.expand(1.0)) {
            return false;
        }
        self.count = choices.len();
        if self.count > 0 {
            self.selected =
                (self.selected as isize + keys.step).rem_euclid(self.count as isize) as usize;
        }
        let mut choice = keys.accept.then_some(self.selected);
        let content = ui.ctx().content_rect();
        let popup_height = (choices.len() + usize::from(sig.is_some())) as f32 * 25. + 12.;
        let above = cursor_rect.bottom() + popup_height > content.bottom()
            && cursor_rect.top() - popup_height > content.top();
        let (position, pivot) = if above {
            (cursor_rect.left_top() - vec2(0., 3.), Align2::LEFT_BOTTOM)
        } else {
            (cursor_rect.left_bottom() + vec2(0., 3.), Align2::LEFT_TOP)
        };
        let popup = egui::Area::new(id.with("autocomplete_popup"))
            .pivot(pivot)
            .fixed_pos(position)
            .order(egui::Order::Foreground)
            .movable(false)
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width((content.width() - 24.).clamp(60., 390.));
                    if let Some(sig) = sig {
                        ui.add(
                            egui::Label::new(egui::RichText::new(sig).monospace().strong())
                                .truncate(),
                        )
                        .on_hover_text(sig);
                    }
                    for (i, candidate) in choices.iter().enumerate() {
                        let label = format!("{}   {}", candidate.label, candidate.detail);
                        let row = ui.add(
                            egui::Button::selectable(
                                i == self.selected,
                                egui::RichText::new(label).monospace(),
                            )
                            .truncate(),
                        );
                        if row.on_hover_text(&candidate.detail).clicked() {
                            choice = Some(i);
                        }
                    }
                });
            });
        self.popup = Some(popup.response.rect);
        let Some(next) = choice
            .and_then(|i| choices.get(i))
            .and_then(|c| c.apply(code, hint.range))
        else {
            return false;
        };
        let mut state = out.state.clone();
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(next))));
        state.store(ui.ctx(), id);
        out.response.request_focus();
        ui.ctx().request_repaint();
        self.open = false;
        self.count = 0;
        self.popup = None;
        self.caret = next;
        true
    }
}

struct CompletionInput<'a> {
    keys: CompletionKeys,
    code: &'a mut String,
    rust: bool,
    plan: &'a studio_core::FormPlan,
    rust_source: &'a str,
    edited: bool,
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
                    let id = ui.make_persistent_id(("buffer", rust, self.editor_epoch));
                    let completion_id = id.with("completion");
                    let mut completion = ui
                        .data_mut(|d| d.get_temp::<CompletionUi>(completion_id))
                        .unwrap_or_default();
                    let keys = completion.keys(ui, id);
                    // Popup clicks select a suggestion rather than blurring the editor.
                    let popup_click = completion.popup.is_some_and(|rect| {
                        ui.ctx()
                            .pointer_interact_pos()
                            .is_some_and(|pos| rect.contains(pos))
                    });
                    let previous_focus_policy =
                        ui.ctx().options(|o| o.input_options.surrender_focus_on);
                    if popup_click {
                        ui.ctx().options_mut(|o| {
                            o.input_options.surrender_focus_on = egui::SurrenderFocusOn::Never
                        });
                    }
                    let mut out = TextEdit::multiline(&mut code)
                        .id(id)
                        .code_editor()
                        .event_filter(editor_filter(completion.popup.is_some()))
                        .font(FontId::monospace(14.))
                        .frame(Frame::new())
                        .margin(0)
                        .desired_rows((h / 18.).max(4.) as usize)
                        .desired_width((w - 74.).max(60.))
                        .char_limit(262144)
                        .layouter(&mut colorize)
                        .show(ui);
                    if popup_click {
                        ui.ctx().options_mut(|o| {
                            o.input_options.surrender_focus_on = previous_focus_policy
                        });
                    }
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
                        completion = CompletionUi::default();
                    } else {
                        changed |= completion.show(
                            ui,
                            &out,
                            CompletionInput {
                                keys,
                                code: &mut code,
                                rust,
                                plan: &self.doc.current.draft.plan,
                                rust_source: &self.doc.current.rust,
                                edited: changed,
                            },
                        );
                    }
                    ui.memory_mut(|m| {
                        m.set_focus_lock_filter(id, editor_filter(completion.popup.is_some()))
                    });
                    ui.data_mut(|d| d.insert_temp(completion_id, completion));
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
