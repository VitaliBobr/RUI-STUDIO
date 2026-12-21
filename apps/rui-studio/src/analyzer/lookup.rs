use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Hover,
    Definition,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Local { caret: usize, line: usize },
    Message(String),
}

enum Stage {
    Waiting(Instant),
    Sent(u64),
    Done(Target),
}
pub(super) struct Lookup {
    kind: Kind,
    caret: usize,
    stage: Stage,
}

impl Analyzer {
    pub(crate) fn definition(&self, pressed: bool) -> Option<Target> {
        let mut state = self.shared.lock().ok()?;
        if pressed {
            if let Status::Failed(error) = &state.status {
                return Some(Target::Message(error.clone()));
            }
            let caret = state.query.as_ref()?.caret;
            state.lookup = Some(Lookup {
                kind: Kind::Definition,
                caret,
                stage: Stage::Waiting(Instant::now()),
            });
        }
        if matches!(
            &state.lookup,
            Some(Lookup {
                kind: Kind::Definition,
                stage: Stage::Done(_),
                ..
            })
        ) && let Stage::Done(target) = state.lookup.take()?.stage
        {
            return Some(target);
        }
        None
    }
    pub(crate) fn hover(&self, caret: Option<usize>) -> Option<String> {
        let mut state = self.shared.lock().ok()?;
        if matches!(state.status, Status::Failed(_)) {
            return None;
        }
        if let Some(old) = &state.lookup {
            if old.kind == Kind::Definition {
                return None;
            }
            if Some(old.caret) == caret {
                return match &old.stage {
                    Stage::Done(Target::Message(text)) if !text.is_empty() => Some(text.clone()),
                    _ => None,
                };
            }
        }
        state.lookup = caret.map(|caret| Lookup {
            kind: Kind::Hover,
            caret,
            stage: Stage::Waiting(Instant::now()),
        });
        None
    }
}

pub(super) fn dispatch(
    server: &Server,
    shared: &Mutex<Shared>,
    document: &str,
    generation: Option<u64>,
    next: &mut u64,
    active: &mut Option<u64>,
) -> io::Result<()> {
    let task = {
        let mut state = shared.lock().map_err(|_| io::Error::other("LSP"))?;
        if let Some(old) = active.take() {
            if matches!(state.lookup.as_ref().map(|l|&l.stage),Some(Stage::Sent(id)) if *id==old) {
                *active = Some(old);
                return Ok(());
            }
            server.notify("$/cancelRequest", json!({"id":old}))?;
        }
        let Some(query) = state
            .query
            .as_ref()
            .filter(|q| Some(q.generation) == generation)
        else {
            return Ok(());
        };
        let source = query.text.clone();
        let Some(lookup) = state.lookup.as_mut() else {
            return Ok(());
        };
        let Stage::Waiting(since) = lookup.stage else {
            return Ok(());
        };
        if lookup.kind == Kind::Hover && since.elapsed() < Duration::from_millis(350) {
            return Ok(());
        }
        let id = *next;
        *next += 1;
        lookup.stage = Stage::Sent(id);
        *active = Some(id);
        (id, source, lookup.caret, lookup.kind)
    };
    let (id, source, caret, kind) = task;
    let method = match kind {
        Kind::Hover => "textDocument/hover",
        Kind::Definition => "textDocument/definition",
    };
    server.request(
        id,
        method,
        json!({"textDocument":{"uri":document},"position":caret_position(&source,caret)}),
    )
}

pub(super) fn finish(
    shared: &Mutex<Shared>,
    document: &str,
    id: u64,
    result: &Value,
    ui: &egui::Context,
) {
    if let Ok(mut state) = shared.lock() {
        let Some(query) = &state.query else { return };
        let text = query.text.clone();
        if let Some(lookup) = &mut state.lookup
            && matches!(lookup.stage,Stage::Sent(sent) if sent==id)
        {
            let target = match lookup.kind {
                Kind::Hover => Target::Message(contents(result)),
                Kind::Definition => target(result, document, &text)
                    .unwrap_or_else(|| Target::Message("Определение не найдено".into())),
            };
            lookup.stage = Stage::Done(target);
            drop(state);
            ui.request_repaint();
        }
    }
}

fn contents(result: &Value) -> String {
    let Some(value) = result.get("contents") else {
        return String::new();
    };
    let mut out = String::new();
    for part in value
        .as_array()
        .map_or_else(|| std::slice::from_ref(value), Vec::as_slice)
        .iter()
        .take(16)
    {
        if let Some(s) = part.as_str().or_else(|| part.get("value")?.as_str()) {
            if !out.is_empty() {
                out.push_str("\n\n")
            }
            out.extend(s.trim().chars().take(4096usize.saturating_sub(out.len())));
            if out.len() >= 4096 {
                break;
            }
        }
    }
    out
}

fn target(value: &Value, document: &str, text: &str) -> Option<Target> {
    let entry = value.as_array().map_or(Some(value), |a| a.first())?;
    let uri = entry
        .get("uri")
        .or_else(|| entry.get("targetUri"))?
        .as_str()?;
    let pos = entry
        .pointer("/targetSelectionRange/start")
        .or_else(|| entry.pointer("/range/start"))?;
    let line = usize::try_from(pos.get("line")?.as_u64()?)
        .ok()?
        .checked_add(1)?;
    if same_document(uri, document, cfg!(windows)) {
        let caret = text.get(..offset(text, pos)?)?.chars().count();
        Some(Target::Local { caret, line })
    } else {
        let path = uri.strip_prefix("file://")?;
        Some(Target::Message(format!(
            "Определение · {} · строка {line}",
            path.chars().take(1024).collect::<String>()
        )))
    }
}

#[test]
fn location_links_and_utf16() {
    let pos = json!({"line":1,"character":3});
    let link = json!([{"targetUri":"file:///x.rs","targetSelectionRange":{"start":pos}}]);
    assert_eq!(
        target(&link, "file:///x.rs", "//\n🌱 x"),
        Some(Target::Local { caret: 5, line: 2 })
    );
    assert!(
        matches!(target(&link,"file:///y.rs",""),Some(Target::Message(s)) if s.contains("x.rs")&&s.contains("2"))
    );
    assert!(target(&Value::Null, "file:///x.rs", "").is_none());
    assert_eq!(
        contents(&json!({"contents":[{"language":"rust","value":"fn x()"},"Описание"]})),
        "fn x()\n\nОписание"
    );
}
