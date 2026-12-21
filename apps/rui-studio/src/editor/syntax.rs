//! Keep one Rust parse tree off the UI thread. Only one request may be
//! outstanding. If edits arrive during parsing, the next frame submits the
//! newest buffer instead of accumulating a backlog of obsolete revisions.
use std::{
    ops::Range,
    sync::{Arc, mpsc},
};
use studio_core::completion::Highlight;
use tree_sitter::{InputEdit, Parser, Point, Query, QueryCursor, StreamingIterator, Tree};

type Span = (Range<usize>, Highlight);
type Request = (Arc<str>, Range<usize>);
struct Worker {
    send: mpsc::Sender<Request>,
    receive: mpsc::Receiver<Option<Vec<Span>>>,
    pending: Option<Request>,
}
impl Worker {
    fn start(ctx: egui::Context) -> Option<Self> {
        let (send, requests) = mpsc::channel::<Request>();
        let (answers, receive) = mpsc::channel();
        std::thread::Builder::new()
            .name("rui-rust-syntax".into())
            .spawn(move || {
                let mut syntax = Rust::new();
                for (source, range) in requests {
                    let result = syntax.as_mut().and_then(|s| s.highlight(source, range));
                    if answers.send(result).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            })
            .ok()?;
        Some(Self {
            send,
            receive,
            pending: None,
        })
    }
}
#[derive(Default)]
pub(super) struct Syntax {
    worker: Option<Worker>,
    visible: Option<Request>,
    spans: Vec<Span>,
    ready: bool,
}
fn matches(req: &Request, source: &Arc<str>, range: &Range<usize>) -> bool {
    Arc::ptr_eq(&req.0, source) && req.1 == *range
}
impl Syntax {
    pub(super) fn spans(
        &mut self,
        ctx: &egui::Context,
        source: &Arc<str>,
        range: Range<usize>,
        rust: bool,
    ) -> &[Span] {
        if !self
            .visible
            .as_ref()
            .is_some_and(|r| matches(r, source, &range))
        {
            self.visible = Some((source.clone(), range.clone()));
            self.ready = !rust || source.is_empty();
            self.spans = studio_core::completion::highlights(
                source.get(range.clone()).unwrap_or_default(),
                rust,
            )
            .collect();
        }
        if self.ready {
            return &self.spans;
        }
        if self.worker.is_none() {
            self.worker = Worker::start(ctx.clone());
        }
        if let Some(worker) = &mut self.worker {
            if let Ok(result) = worker.receive.try_recv()
                && let Some(request) = worker.pending.take()
                && matches(&request, source, &range)
            {
                if let Some(spans) = result {
                    self.spans = spans;
                }
                self.ready = true;
            }
            if !self.ready && worker.pending.is_none() {
                let request = (source.clone(), range);
                if worker.send.send(request.clone()).is_ok() {
                    worker.pending = Some(request);
                }
            }
        }
        &self.spans
    }
}

struct Rust {
    parser: Parser,
    tree: Option<Tree>,
    source: Arc<str>,
    query: Query,
    cursor: QueryCursor,
}
impl Rust {
    fn new() -> Option<Self> {
        let lang = tree_sitter_rust::LANGUAGE.into();
        let mut parser = Parser::new();
        parser.set_language(&lang).ok()?;
        let query = Query::new(&lang, tree_sitter_rust::HIGHLIGHTS_QUERY).ok()?;
        Some(Self {
            parser,
            tree: None,
            source: Arc::from(""),
            query,
            cursor: QueryCursor::new(),
        })
    }
    fn highlight(&mut self, source: Arc<str>, range: Range<usize>) -> Option<Vec<Span>> {
        if self.tree.is_none() || !Arc::ptr_eq(&self.source, &source) {
            let mut previous = self.tree.take();
            if let Some(tree) = &mut previous {
                tree.edit(&edit(&self.source, &source));
            }
            self.tree = self.parser.parse(source.as_bytes(), previous.as_ref());
            self.source = source;
        }
        let tree = self.tree.as_ref()?;
        self.cursor.set_byte_range(range.clone());
        let mut captures =
            self.cursor
                .captures(&self.query, tree.root_node(), self.source.as_bytes());
        let mut spans: Vec<Span> = Vec::new();
        while let Some((m, index)) = captures.next() {
            let cap = m.captures.get(*index)?;
            let name = self.query.capture_names().get(cap.index as usize)?;
            let style = match name.split('.').next()? {
                "keyword" | "variable" | "label" => Highlight::Keyword,
                "comment" => Highlight::Comment,
                "string" => Highlight::String,
                "constant" => Highlight::Value,
                "type" | "constructor" => Highlight::Type,
                "function" => Highlight::Event,
                "property" | "attribute" => Highlight::Property,
                _ => continue,
            };
            let bytes = cap.node.byte_range();
            let start = bytes.start.max(range.start);
            let end = bytes.end.min(range.end);
            if start >= end {
                continue;
            }
            let local = start - range.start..end - range.start;
            if let Some((prev, color)) = spans.last_mut() {
                if *prev == local {
                    *color = style;
                    continue;
                }
                if prev.end > local.start {
                    continue;
                }
            }
            spans.push((local, style));
        }
        Some(spans)
    }
}

fn point(text: &str, offset: usize) -> Point {
    let prefix = text.get(..offset).unwrap_or_default();
    Point::new(
        prefix.matches('\n').count(),
        prefix
            .rsplit_once('\n')
            .map_or(prefix.len(), |(_, tail)| tail.len()),
    )
}
fn edit(old: &str, new: &str) -> InputEdit {
    let mut start = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(start) || !new.is_char_boundary(start) {
        start -= 1
    }
    let mut suffix = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(old.len().min(new.len()) - start)
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(old.len() - suffix) || !new.is_char_boundary(new.len() - suffix) {
        suffix -= 1
    }
    let old_end_byte = old.len() - suffix;
    let new_end_byte = new.len() - suffix;
    InputEdit {
        start_byte: start,
        old_end_byte,
        new_end_byte,
        start_position: point(old, start),
        old_end_position: point(old, old_end_byte),
        new_end_position: point(new, new_end_byte),
    }
}

#[test]
fn scrolling_and_unicode_edits_preserve_context() -> Result<(), &'static str> {
    let mut rust = Rust::new().ok_or("grammar")?;
    for (open, close, style) in [
        ("/*", "*/", Highlight::Comment),
        ("r##\"", "\"##", Highlight::String),
        ("/* вложенный /* */", "*/", Highlight::Comment),
    ] {
        let code: Arc<str> = format!("fn f() {{ let x = {open}\nтест\n{close}; }}").into();
        let start = code.find("тест").ok_or("offset")?;
        let range = start..start + "тест".len();
        let full = rust.highlight(code.clone(), 0..code.len()).ok_or("parse")?;
        assert!(full.iter().any(|(_, h)| *h == Highlight::Event));
        assert_eq!(
            rust.highlight(code, range),
            Some(vec![(0.."тест".len(), style)])
        );
    }
    let change = edit("fn я() {}", "fn ю() {}");
    assert_eq!(change.start_byte, 3);
    assert_eq!(change.new_end_byte, 5);
    Ok(())
}

#[test]
fn old_response_cannot_recolor_a_new_revision() -> Result<(), &'static str> {
    let (send, requests) = mpsc::channel();
    let (answers, receive) = mpsc::channel();
    let mut syntax = Syntax {
        worker: Some(Worker {
            send,
            receive,
            pending: None,
        }),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    let old = Arc::from("/* x */");
    let new = Arc::from("fn f(){}");
    syntax.spans(&ctx, &old, 0..2, true);
    assert!(requests.try_recv().is_ok());
    syntax.spans(&ctx, &new, 0..2, true);
    assert!(requests.try_recv().is_err());
    answers
        .send(Some(vec![(0..2, Highlight::Comment)]))
        .map_err(|_| "reply")?;
    assert_eq!(
        syntax.spans(&ctx, &new, 0..2, true),
        &[(0..2, Highlight::Keyword)]
    );
    let (sent, _) = requests.try_recv().map_err(|_| "new request")?;
    assert!(Arc::ptr_eq(&sent, &new));
    answers
        .send(Some(vec![(0..2, Highlight::Keyword)]))
        .map_err(|_| "reply")?;
    syntax.spans(&ctx, &new, 0..2, true);
    syntax.spans(&ctx, &new, 0..2, true);
    assert!(syntax.ready && requests.try_recv().is_err());
    Ok(())
}
