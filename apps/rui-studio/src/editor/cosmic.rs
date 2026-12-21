use super::*;
use cosmic_text::{
    Action, Attrs, Buffer, Cursor, Edit, Editor, FontSystem, Metrics, Motion, Selection, Shaping,
    Wrap,
};

const ROW: f32 = 21.;
pub(in crate::editor) struct View {
    pub response: egui::Response,
    pub changed: bool,
    #[cfg(feature = "legacy-ide")]
    pub hover: Option<usize>,
    pub cursor: Option<CCursor>,
    pub rect: Rect,
}
#[derive(Default)]
pub(crate) struct Cosmic {
    pub(super) rust: BufferState,
    pub(super) rui: BufferState,
    pub(super) fonts: Option<FontSystem>,
}
pub(super) struct Marks<'a> {
    pub rust: bool,
    #[cfg(feature = "legacy-ide")]
    pub inspect: bool,
    pub diagnostics: &'a [Mark],
    pub error: Option<usize>,
    pub active: Option<usize>,
}
pub(super) struct BufferState {
    editor: Editor<'static>,

    source: Arc<str>,
    syntax: syntax::Syntax,
    starts: Vec<usize>,
    follow: bool,
}
fn buffer(s: &str) -> Editor<'static> {
    let mut b = Buffer::new_empty(Metrics::new(14., ROW));
    b.set_wrap(Wrap::None);
    b.set_text(
        s,
        &Attrs::new().family(cosmic_text::Family::Monospace),
        Shaping::Advanced,
        None,
    );
    Editor::new(b)
}
impl Default for BufferState {
    fn default() -> Self {
        Self {
            editor: buffer(""),

            source: Arc::from(""),
            syntax: Default::default(),
            starts: vec![0],
            follow: false,
        }
    }
}
fn byte(s: &str, index: usize) -> usize {
    s.char_indices().nth(index).map_or(s.len(), |(i, _)| i)
}
impl BufferState {
    fn index(&mut self, s: &str) {
        self.source = Arc::from(s);
        self.starts.clear();
        self.starts.push(0);
        self.starts
            .extend(s.match_indices('\n').map(|(i, _)| i + 1));
    }
    fn at(&self, index: usize) -> Cursor {
        let line = self
            .starts
            .partition_point(|&i| i <= index)
            .saturating_sub(1);
        Cursor::new(line, index.saturating_sub(self.start(line)))
    }
    fn start(&self, line: usize) -> usize {
        self.starts.get(line).copied().unwrap_or(self.source.len())
    }
    fn offset(&self, c: Cursor) -> usize {
        self.start(c.line) + c.index
    }
    #[cfg(feature = "legacy-ide")]
    pub(super) fn navigate(&mut self, caret: usize) {
        self.editor.set_selection(Selection::None);
        self.editor.set_cursor(self.at(byte(&self.source, caret)));
        self.follow = true;
    }
    pub(super) fn reset(&mut self, s: &str, caret: usize) {
        self.index(s);
        self.editor = buffer(s);
        self.editor.set_cursor(self.at(byte(s, caret)));
        self.follow = true;
    }
    fn input(
        &mut self,
        ui: &Ui,
        ev: egui::Event,
        fonts: &mut Option<FontSystem>,
        rust: bool,
    ) -> bool {
        use egui::Event;
        let e = &mut self.editor;
        let action = match ev {
            Event::Copy | Event::Cut => {
                if let Some(s) = e.copy_selection() {
                    ui.ctx().copy_text(s);
                }
                return matches!(ev, Event::Cut) && e.delete_selection();
            }
            Event::Text(s) | Event::Paste(s) => {
                let s = s.replace("\r\n", "\n").replace('\r', "\n");
                if s.is_empty() || s.len() > 4 * 262144 {
                    return false;
                }
                e.insert_string(&s, None);
                return true;
            }
            Event::Key {
                key,
                modifiers: m,
                pressed: true,
                ..
            } => {
                if (m.command || m.ctrl) && key == Key::A {
                    e.set_selection(Selection::Normal(Cursor::new(0, 0)));
                    let end = e.with_buffer(|b| {
                        Cursor::new(
                            b.lines.len().saturating_sub(1),
                            b.lines.last().map_or(0, |l| l.text().len()),
                        )
                    });
                    e.set_cursor(end);
                    return false;
                }
                let action = match key {
                    Key::ArrowUp => Action::Motion(Motion::Up),
                    Key::ArrowDown => Action::Motion(Motion::Down),
                    Key::ArrowLeft => Action::Motion(if m.command || m.ctrl {
                        Motion::PreviousWord
                    } else {
                        Motion::Previous
                    }),
                    Key::ArrowRight => Action::Motion(if m.command || m.ctrl {
                        Motion::NextWord
                    } else {
                        Motion::Next
                    }),
                    Key::Home => Action::Motion(if m.command || m.ctrl {
                        Motion::BufferStart
                    } else {
                        Motion::ParagraphStart
                    }),
                    Key::End => Action::Motion(if m.command || m.ctrl {
                        Motion::BufferEnd
                    } else {
                        Motion::ParagraphEnd
                    }),
                    Key::Backspace => Action::Backspace,
                    Key::Delete => Action::Delete,
                    Key::Tab | Key::Enter
                        if !rust
                            && !self.source.lines().map(str::trim).any(|s| s.ends_with('{')) =>
                    {
                        let unit = if self.source.lines().any(|s| s.starts_with('\t')) {
                            "\t"
                        } else {
                            "    "
                        };
                        if key == Key::Tab {
                            e.insert_string(unit, None);
                        } else {
                            let cursor = e.cursor();
                            let newline = e.with_buffer(|b| {
                                let before = b
                                    .lines
                                    .get(cursor.line)
                                    .and_then(|l| l.text().get(..cursor.index))
                                    .unwrap_or_default();
                                let pad = before
                                    .chars()
                                    .take_while(|c| c.is_whitespace())
                                    .collect::<String>();
                                let child = matches!(
                                    before.split_whitespace().next(),
                                    Some(
                                        "Window"
                                            | "Row"
                                            | "Column"
                                            | "Canvas"
                                            | "Grid"
                                            | "ScrollArea"
                                    )
                                );
                                format!("\n{pad}{}", if child { unit } else { "" })
                            });
                            e.insert_string(&newline, None);
                        }
                        return true;
                    }
                    Key::Enter => Action::Enter,
                    Key::Tab => Action::Insert('\t'),
                    Key::Escape => Action::Escape,
                    _ => return false,
                };
                if matches!(action, Action::Motion(_)) {
                    if !m.shift {
                        e.set_selection(Selection::None)
                    } else if matches!(e.selection(), Selection::None) {
                        e.set_selection(Selection::Normal(e.cursor()))
                    }
                }
                action
            }
            _ => return false,
        };
        let edit = !matches!(action, Action::Motion(_) | Action::Escape);
        e.action(fonts.get_or_insert_with(embedded_fonts), action);
        edit
    }
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        id: egui::Id,
        code: &mut String,
        jump: Option<usize>,
        marks: Marks<'_>,
        fonts: &mut Option<FontSystem>,
    ) -> View {
        if self.source.as_ref() != code.as_str() {
            let caret = if self.source.is_empty() {
                0
            } else {
                let prefix = self
                    .source
                    .chars()
                    .zip(code.chars())
                    .take_while(|(a, b)| a == b)
                    .count();
                let suffix = self
                    .source
                    .chars()
                    .rev()
                    .zip(code.chars().rev())
                    .take(code.chars().count().min(self.source.chars().count()) - prefix)
                    .take_while(|(a, b)| a == b)
                    .count();
                code.chars().count() - suffix
            };
            self.reset(code, caret);
        }
        let origin = ui.cursor().min;
        let clip = ui.clip_rect();
        let mut dirty = false;
        if let Some(line) = jump {
            self.editor.set_selection(Selection::None);
            self.editor.set_cursor(Cursor::new(
                line.saturating_sub(1).min(self.starts.len() - 1),
                0,
            ));
            ui.memory_mut(|m| m.request_focus(id));
            self.follow = true;
        } else if ui.memory(|m| m.has_focus(id)) {
            for event in ui.input(|i| i.events.clone()) {
                let prev = self.editor.cursor();
                dirty |= self.input(ui, event, fonts, marks.rust);
                self.follow |= dirty || prev != self.editor.cursor();
            }
        }
        let mut changed = false;
        if dirty {
            let next = self.editor.with_buffer(|b| {
                let mut text = String::with_capacity(code.len() + 16);
                for (i, line) in b.lines.iter().enumerate() {
                    if i > 0 {
                        text.push('\n')
                    }
                    text.push_str(line.text())
                }
                text
            });
            if next.chars().count() > 262144 {
                self.reset(code, 0);
            } else if next != *code {
                self.index(&next);
                *code = next;
                changed = true;
            }
        }
        let first = (((clip.top() - origin.y) / ROW) as usize)
            .saturating_sub(1)
            .min(self.starts.len() - 1);
        let end = (first + (clip.height() / ROW).ceil() as usize + 4).min(self.starts.len());
        let start = self.start(first);
        let slice = code.get(start..self.start(end)).unwrap_or_default();
        let spans = self.syntax.spans(
            ui.ctx(),
            &self.source,
            start..start + slice.len(),
            marks.rust,
        );
        let galley = styled(ui, slice, spans.iter().cloned());
        let pos = origin + vec2(0., first as f32 * ROW);
        let size = vec2(
            ui.available_width().max(galley.size().x + 14.),
            (self.starts.len() as f32 * ROW).max(clip.height()),
        );
        let (_, rect) = ui.allocate_space(size);
        let response = ui.interact(rect, id, egui::Sense::click_and_drag());
        if (response.clicked() || response.dragged())
            && let Some(point) = response.interact_pointer_pos()
        {
            response.request_focus();
            let hit = |p: egui::Pos2| {
                self.at(start + byte(slice, galley.cursor_from_pos(p - pos).index.0))
            };
            let cursor = hit(point);
            let selection = if response.dragged() {
                Selection::Normal(hit(ui.input(|i| i.pointer.press_origin()).unwrap_or(point)))
            } else if ui.input(|i| i.modifiers.shift) {
                Selection::Normal(self.editor.cursor())
            } else {
                Selection::None
            };
            self.editor.set_selection(selection);
            self.editor.set_cursor(cursor);
        }
        let painter = ui.painter();
        let local = |offset: usize| {
            CCursor::new(
                slice
                    .get(..offset.saturating_sub(start).min(slice.len()))
                    .unwrap_or_default()
                    .chars()
                    .count(),
            )
        };
        let location = |offset| {
            galley
                .pos_from_cursor(local(offset))
                .translate(pos.to_vec2())
        };
        if let Some((a, b)) = self.editor.selection_bounds() {
            for i in first.max(a.line)..end.min(b.line + 1) {
                let left = if i == a.line {
                    location(self.offset(a)).left()
                } else {
                    origin.x
                };
                let right = if i == b.line {
                    location(self.offset(b)).left()
                } else {
                    rect.right()
                };
                painter.rect_filled(
                    Rect::from_min_size(
                        origin + vec2(left - origin.x, i as f32 * ROW),
                        vec2(right - left, ROW),
                    ),
                    0,
                    ui.visuals().selection.bg_fill,
                );
            }
        }
        for i in first..end {
            let error = marks.error == Some(i + 1)
                || marks.diagnostics.iter().any(|d| d.line == i + 1 && d.error);
            painter.text(
                origin + vec2(-17., i as f32 * ROW + 2.),
                Align2::RIGHT_TOP,
                (i + 1).to_string(),
                FontId::monospace(13.),
                if error {
                    C::LIGHT_RED
                } else if marks.active == Some(i + 1) {
                    WHITE
                } else {
                    LINE
                },
            );
        }
        let c = self.editor.cursor();
        let offset = self.offset(c);
        let caret = location(offset);
        if response.has_focus() && (first..end).contains(&c.line) {
            painter.vline(caret.left(), caret.y_range(), Stroke::new(1.5, WHITE));
        }
        #[cfg(feature = "legacy-ide")]
        let hover = if marks.inspect && !changed && !response.dragged() {
            response.hover_pos().and_then(|point| {
                let p = point - pos;
                let local = galley.cursor_from_pos(p);
                let r = galley.pos_from_cursor(local);
                if p.x > r.right() + 9. || p.y < r.top() || p.y > r.bottom() {
                    return None;
                }
                let index = local.index.0;
                let c = slice.chars().nth(index);
                let ident = |v: char| v.is_alphanumeric() || v == '_';
                let index = if c.is_some_and(ident) {
                    index
                } else {
                    let prev = index.checked_sub(1)?;
                    if !ident(slice.chars().nth(prev)?) {
                        return None;
                    }
                    prev
                };
                Some(code.get(..start)?.chars().count() + index)
            })
        } else {
            None
        };
        painter.galley(pos, galley, BASE);
        if self.follow {
            self.follow = false;
            if (first..end).contains(&c.line) {
                ui.scroll_to_rect(caret.expand(3.), None);
            } else {
                ui.scroll_to_rect(
                    Rect::from_min_size(origin + vec2(0., c.line as f32 * ROW), vec2(2., ROW)),
                    Some(Align::Center),
                );
                self.follow = true;
            }
        }
        let cursor = self
            .editor
            .selection_bounds()
            .is_none()
            .then(|| CCursor::new(code.get(..offset).unwrap_or_default().chars().count()));
        View {
            #[cfg(feature = "legacy-ide")]
            hover,
            response,
            changed,
            cursor,
            rect: if (first..end).contains(&c.line) {
                caret
            } else {
                Rect::NOTHING
            },
        }
    }
}

fn embedded_fonts() -> FontSystem {
    let mut db = cosmic_text::fontdb::Database::new();
    for data in egui::FontDefinitions::default().font_data.values() {
        db.load_font_data(data.font.as_ref().as_ref().to_vec());
    }
    FontSystem::new_with_locale_and_db("en-US".into(), db)
}
