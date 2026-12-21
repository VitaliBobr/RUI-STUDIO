mod cosmic;
#[cfg(not(feature = "legacy-ide"))]
#[path = "editor/markup.rs"]
mod syntax;
#[cfg(feature = "legacy-ide")]
mod syntax;
use super::*;
pub(super) use cosmic::Cosmic;
use egui::text::{CCursor, CCursorRange, LayoutJob};
use egui::{Key, Modifiers, TextBuffer, TextEdit, TextFormat};
use std::sync::Arc;
use studio_core::completion;
const BACK: C = C::from_rgb(24, 33, 52);
const BASE: C = C::from_rgb(220, 229, 250);
const LINE: C = C::from_rgb(129, 147, 178);
fn colorize(ui: &Ui, buf: &dyn TextBuffer, rust: bool) -> Arc<egui::Galley> {
    let source = buf.as_str();
    styled(ui, source, completion::highlights(source, rust))
}
fn styled(
    ui: &Ui,
    source: &str,
    spans: impl Iterator<Item = (std::ops::Range<usize>, completion::Highlight)>,
) -> Arc<egui::Galley> {
    use completion::Highlight;
    let mut job = LayoutJob::default();
    let mut append = |part: &str, color| {
        if !part.is_empty() {
            job.append(
                part,
                0.,
                TextFormat {
                    font_id: FontId::monospace(14.),
                    color,
                    line_height: Some(21.),
                    ..Default::default()
                },
            );
        }
    };
    let mut end = 0;
    for (range, style) in spans {
        let color = match style {
            Highlight::Comment => C::from_rgb(141, 161, 188),
            Highlight::String => C::from_rgb(137, 226, 194),
            Highlight::Value => C::from_rgb(255, 201, 132),
            Highlight::Keyword => C::from_rgb(208, 169, 255),
            Highlight::Type => C::from_rgb(135, 193, 255),
            Highlight::Property => C::from_rgb(114, 215, 237),
            Highlight::Event => C::from_rgb(255, 160, 186),
        };
        append(source.get(end..range.start).unwrap_or_default(), BASE);
        end = range.end;
        append(source.get(range).unwrap_or_default(), color);
    }
    append(source.get(end..).unwrap_or_default(), BASE);
    debug_assert_eq!(job.text, source);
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
    #[cfg(feature = "legacy-ide")]
    remote: Option<analyzer::Offers>,
}

#[derive(Default)]
struct CompletionKeys {
    manual: bool,
    accept: bool,
    escape: bool,
    step: isize,
}

enum Choice<'a> {
    Local(&'a completion::Candidate),
    #[cfg(feature = "legacy-ide")]
    Server(&'a analyzer::Offer),
}

impl Choice<'_> {
    fn label(&self) -> &str {
        match self {
            Self::Local(value) => &value.label,
            #[cfg(feature = "legacy-ide")]
            Self::Server(value) => &value.label,
        }
    }

    fn symbol(&self) -> &str {
        let label = self.label();
        label.split_once('(').map_or(label, |(name, _)| name)
    }

    fn detail(&self) -> &str {
        match self {
            Self::Local(value) => &value.detail,
            #[cfg(feature = "legacy-ide")]
            Self::Server(value) => &value.detail,
        }
    }

    fn apply(&self, code: &mut String, range: std::ops::Range<usize>) -> Option<usize> {
        match self {
            Self::Local(value) => value.apply(code, range),
            #[cfg(feature = "legacy-ide")]
            Self::Server(value) => value.apply(code, range),
        }
    }
}

fn editor_filter(popup_open: bool) -> egui::EventFilter {
    egui::EventFilter {
        tab: true,
        horizontal_arrows: true,
        vertical_arrows: true,
        escape: popup_open,
    }
}

struct Anchor<'a> {
    response: &'a egui::Response,
    cursor: Option<CCursor>,
    rect: Rect,
    clip: Rect,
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

    fn show(&mut self, ui: &Ui, out: Anchor<'_>, input: CompletionInput<'_>) -> bool {
        let CompletionInput {
            keys,
            code,
            rust,
            plan,
            rust_source,
            #[cfg(feature = "legacy-ide")]
            analyzer,
            edited,
        } = input;

        let using_popup = self.popup.is_some_and(|rect| {
            ui.input(|i| {
                i.pointer
                    .interact_pos()
                    .is_some_and(|pos| rect.contains(pos))
                    && (i.pointer.any_down() || i.pointer.any_released())
            })
        });
        let cursor = out
            .cursor
            .or_else(|| using_popup.then(|| CCursor::new(self.caret)));
        let Some(cursor) = cursor.filter(|_| out.response.has_focus() || using_popup) else {
            // Diagnostics do not require keyboard focus. Opening the analyzer
            // from its toolbar link should analyze the existing buffer immediately.
            #[cfg(feature = "legacy-ide")]
            if let Some(analyzer) = analyzer {
                let anchor = out
                    .cursor
                    .map_or_else(|| code.chars().count(), |c| c.index.0);
                let _ = analyzer.update(code, anchor, false);
            }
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
        #[cfg(feature = "legacy-ide")]
        let new_remote = analyzer.and_then(|a| a.update(code, cursor.index.0, keys.manual));
        // Don't replace the rows under the user's pointer or a pending accept key.
        #[cfg(feature = "legacy-ide")]
        let remote_updated = edited || moved || (!keys.accept && !using_popup && keys.step == 0);
        #[cfg(feature = "legacy-ide")]
        if remote_updated {
            self.remote = new_remote;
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
        let mut choices: Vec<Choice<'_>> = Vec::new();
        if self.open {
            #[cfg(feature = "legacy-ide")]
            let from_server = self
                .remote
                .as_ref()
                .map_or(&[][..], |r| r.candidates.as_slice());
            // Generated form fields and event arguments may be unavailable to the
            // server with build scripts disabled, so leave room for local results.
            #[cfg(feature = "legacy-ide")]
            choices.extend(from_server.iter().take(5).map(Choice::Server));
            for candidate in &hint.candidates {
                if choices.len() == 8 {
                    break;
                }
                if !choices
                    .iter()
                    .any(|choice| choice.symbol() == candidate.label)
                {
                    choices.push(Choice::Local(candidate));
                }
            }
            #[cfg(feature = "legacy-ide")]
            for candidate in from_server.iter().skip(5) {
                if choices.len() == 8 {
                    break;
                }
                let candidate = Choice::Server(candidate);
                if !choices
                    .iter()
                    .any(|choice| choice.symbol() == candidate.symbol())
                {
                    choices.push(candidate);
                }
            }
        }
        #[cfg(feature = "legacy-ide")]
        let sig = self
            .remote
            .as_ref()
            .and_then(|remote| remote.signature.as_deref())
            .or(hint.signature.as_deref())
            .filter(|_| !self.dismissed);
        #[cfg(not(feature = "legacy-ide"))]
        let sig = hint.signature.as_deref().filter(|_| !self.dismissed);
        if choices.is_empty() && sig.is_none() {
            return false;
        }
        let cursor_rect = out.rect;
        if !out.clip.intersects(cursor_rect.expand(1.0)) {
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
        let popup = egui::Area::new(out.response.id.with("autocomplete_popup"))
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
                        let label = format!("{}   {}", candidate.label(), candidate.detail());
                        let row = ui.add(
                            egui::Button::selectable(
                                i == self.selected,
                                egui::RichText::new(label).monospace(),
                            )
                            .truncate(),
                        );
                        let help = match candidate {
                            #[cfg(feature = "legacy-ide")]
                            Choice::Server(offer) => {
                                offer.documentation.as_deref().unwrap_or(&offer.detail)
                            }
                            Choice::Local(item) => &item.detail,
                        };
                        if row.on_hover_text(help).clicked() {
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
        out.response.request_focus();
        ui.ctx().request_repaint();
        self.open = false;
        self.count = 0;
        self.popup = None;
        self.caret = next;
        #[cfg(feature = "legacy-ide")]
        {
            self.remote = None;
        }
        true
    }
}

struct CompletionInput<'a> {
    keys: CompletionKeys,
    code: &'a mut String,
    rust: bool,
    plan: &'a studio_core::FormPlan,
    rust_source: &'a str,
    #[cfg(feature = "legacy-ide")]
    analyzer: Option<&'a analyzer::Analyzer>,
    edited: bool,
}

#[cfg(feature = "legacy-ide")]
type Mark = analyzer::Diagnostic;
#[cfg(not(feature = "legacy-ide"))]
struct Mark {
    line: usize,
    error: bool,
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
        #[cfg(feature = "legacy-ide")]
        let analyzer_path = rust.then(|| path.to_path_buf());
        #[cfg(feature = "legacy-ide")]
        let diagnostics = if rust {
            self.analyzer
                .as_ref()
                .map_or_else(Vec::new, |a| a.diagnostics(&self.doc.current.rust))
        } else {
            Vec::new()
        };
        #[cfg(not(feature = "legacy-ide"))]
        let diagnostics: Vec<Mark> = Vec::new();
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
                let mut enabled = self.cosmic.is_some();
                if ui
                    .checkbox(&mut enabled, text("Cosmic Text", 13., BASE))
                    .changed()
                {
                    self.cosmic = enabled.then(Cosmic::default);
                    self.editor_epoch = self.editor_epoch.wrapping_add(1);
                }
            });
            #[cfg(feature = "legacy-ide")]
            if let Some(path) = analyzer_path {
                ui.horizontal_wrapped(|ui| {
                    if let Some(analyzer) = &self.analyzer {
                        ui.label(text(analyzer.badge(), 13., LINE));
                        if ui.link("Отключить").clicked() {
                            self.analyzer = None;
                        }
                    } else if ui
                        .link("Включить анализ Cargo")
                        .on_hover_text(
                            "Только для проекта, которому вы доверяете. Нужен rust-analyzer.",
                        )
                        .clicked()
                    {
                        match analyzer::Analyzer::start(path, ui.ctx().clone()) {
                            Ok(server) => self.analyzer = Some(server),
                            Err(error) => {
                                self.status = format!("Не удалось запустить rust-analyzer: {error}")
                            }
                        }
                    }
                });
                if let Some(diagnostic) = diagnostics
                    .iter()
                    .find(|d| d.error)
                    .or_else(|| diagnostics.first())
                {
                    ui.horizontal_wrapped(|ui| {
                        let label = format!(
                            "Rust · строка {} · {} · всего: {}",
                            diagnostic.line,
                            diagnostic.message.lines().next().unwrap_or_default(),
                            diagnostics.len()
                        );
                        if ui
                            .link(text(
                                label,
                                13.,
                                if diagnostic.error {
                                    C::from_rgb(255, 162, 162)
                                } else {
                                    LINE
                                },
                            ))
                            .on_hover_text(&diagnostic.message)
                            .clicked()
                        {
                            self.jump = Some(diagnostic.line);
                        }
                    });
                }
            }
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
                .animated(self.cosmic.is_none())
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
                    if self.cosmic.is_some() && ui.memory(|m| m.has_focus(id)) {
                        let shortcut = ui.input_mut(|i| {
                            for modifier in [Modifiers::COMMAND, Modifiers::CTRL] {
                                if i.consume_key(modifier | Modifiers::SHIFT, Key::Z)
                                    || i.consume_key(modifier, Key::Y)
                                {
                                    return Some(true);
                                }
                                if i.consume_key(modifier, Key::Z) {
                                    return Some(false);
                                }
                            }
                            None
                        });
                        if let Some(redo) = shortcut {
                            if redo {
                                self.doc.redo();
                            } else {
                                self.doc.undo();
                            }
                            self.tools.clear();
                            self.reset_preview();
                            self.reflect();
                            self.line = None;
                            self.jump = None;
                            code = if rust {
                                self.doc.current.rust.clone()
                            } else {
                                self.doc.current.source.clone()
                            };
                            completion = CompletionUi::default();
                            ui.ctx().request_repaint();
                        }
                    }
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
                    if let Some(cosmic) = &mut self.cosmic {
                        let engine = if rust {
                            &mut cosmic.rust
                        } else {
                            &mut cosmic.rui
                        };
                        let marks = cosmic::Marks {
                            #[cfg(feature = "legacy-ide")]
                            inspect: rust && self.analyzer.is_some(),
                            rust,
                            diagnostics: &diagnostics,
                            error: if rust {
                                None
                            } else {
                                self.doc.current.error.as_ref().map(|e| e.line)
                            },
                            active: self.line,
                        };
                        let view = engine.show(
                            ui,
                            id,
                            &mut code,
                            self.jump.take(),
                            marks,
                            &mut cosmic.fonts,
                        );
                        changed = view.changed;
                        if popup_click {
                            ui.ctx().options_mut(|o| {
                                o.input_options.surrender_focus_on = previous_focus_policy
                            });
                        }
                        let accepted = completion.show(
                            ui,
                            Anchor {
                                response: &view.response,
                                cursor: view.cursor,
                                rect: view.rect,
                                clip: ui.clip_rect(),
                            },
                            CompletionInput {
                                keys,
                                code: &mut code,
                                rust,
                                plan: &self.doc.current.draft.plan,
                                rust_source: &self.doc.current.rust,
                                #[cfg(feature = "legacy-ide")]
                                analyzer: self.analyzer.as_ref().filter(|_| rust),
                                edited: changed,
                            },
                        );
                        if accepted {
                            engine.reset(&code, completion.caret);
                            changed = true;
                        }
                        #[cfg(feature = "legacy-ide")]
                        if rust && !accepted {
                            let focused = view.response.has_focus() && view.cursor.is_some();
                            let pressed = focused
                                && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F12));
                            if let Some(server) = &self.analyzer {
                                if let Some(target) = server.definition(pressed)
                                    && focused
                                {
                                    match target {
                                        analyzer::Target::Local { caret, line } => {
                                            engine.navigate(caret);
                                            completion = CompletionUi::default();
                                            self.line = Some(line);
                                            self.status = format!("Определение · строка {line}");
                                            ui.ctx().request_repaint();
                                        }
                                        analyzer::Target::Message(message) => self.status = message,
                                    }
                                }
                                let hover = view.hover.filter(|_| completion.popup.is_none());
                                if let Some(help) = server.hover(hover) {
                                    view.response.clone().on_hover_text(help);
                                }
                            } else if pressed {
                                self.status = "Для перехода по F12 включите анализ Cargo".into();
                                ui.ctx().request_repaint();
                            }
                        }
                        ui.memory_mut(|m| {
                            m.set_focus_lock_filter(id, editor_filter(completion.popup.is_some()))
                        });
                        ui.data_mut(|d| d.insert_temp(completion_id, completion));
                        view.response.accessible_name(label);
                        return;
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
                        .layouter(&mut |ui, buf, _| colorize(ui, buf, rust))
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
                                .is_some_and(|e| e.line == n + 1)
                            || diagnostics.iter().any(|d| d.error && d.line == n + 1);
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
                        let cursor = out
                            .cursor_range
                            .filter(|c| c.primary == c.secondary)
                            .map(|c| c.primary);
                        let rect = out
                            .galley
                            .pos_from_cursor(
                                cursor.unwrap_or_else(|| CCursor::new(completion.caret)),
                            )
                            .translate(out.galley_pos.to_vec2() - vec2(out.galley.rect.left(), 0.));
                        if completion.show(
                            ui,
                            Anchor {
                                response: &out.response,
                                cursor,
                                rect,
                                clip: out.text_clip_rect,
                            },
                            CompletionInput {
                                keys,
                                code: &mut code,
                                rust,
                                plan: &self.doc.current.draft.plan,
                                rust_source: &self.doc.current.rust,
                                #[cfg(feature = "legacy-ide")]
                                analyzer: self.analyzer.as_ref().filter(|_| rust),
                                edited: changed,
                            },
                        ) {
                            out.state
                                .cursor
                                .set_char_range(Some(CCursorRange::one(CCursor::new(
                                    completion.caret,
                                ))));
                            out.state.store(ui.ctx(), id);
                            changed = true;
                        }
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
