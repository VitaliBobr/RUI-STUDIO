//! An opt-in rust-analyzer LSP session for the current Cargo document.
mod lookup;
pub(super) use lookup::Target;
use serde_json::{Value, json};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

const MAX_MESSAGE: usize = 8 * 1024 * 1024;
const MAX_DOCUMENT_CHARS: usize = 262_144;
const POLL: Duration = Duration::from_millis(40);
const DEBOUNCE: Duration = Duration::from_millis(100);
const MAX_CHANGES: usize = 16;

#[derive(Clone, Debug)]
struct Query {
    text: Arc<str>,
    caret: usize,
    generation: u64,
    changed: Instant,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Offers {
    pub candidates: Vec<Offer>,
    pub signature: Option<String>,
}

#[derive(Clone, Debug)]
pub(super) struct Offer {
    pub label: String,
    pub detail: String,
    pub documentation: Option<String>,
    edit: Edit,
    other: Vec<Edit>,
}

#[derive(Clone, Debug)]
struct Edit {
    range: Option<Range<usize>>,
    insert: String,
}

impl Offer {
    pub fn apply(&self, source: &mut String, fallback: Range<usize>) -> Option<usize> {
        let main = self.edit.range.clone().unwrap_or(fallback);
        let mut edits = Vec::with_capacity(self.other.len() + 1);
        edits.push((main.clone(), self.edit.insert.as_str(), true));
        for other in &self.other {
            edits.push((other.range.clone()?, other.insert.as_str(), false));
        }
        edits.sort_by_key(|(range, _, _)| (range.start, range.end));
        let mut last_end = 0;
        let mut last_start = None;
        let mut buffer = String::new();
        let mut caret = None;
        for (range, insert, primary) in edits {
            if range.start < last_end || last_start == Some(range.start) {
                return None;
            }
            buffer.push_str(source.get(last_end..range.start)?);
            source.get(range.clone())?;
            buffer.push_str(insert);
            if primary {
                caret = Some(buffer.chars().count());
            }
            last_start = Some(range.start);
            last_end = range.end;
        }
        buffer.push_str(source.get(last_end..)?);
        if buffer.chars().count() > MAX_DOCUMENT_CHARS {
            return None;
        }
        *source = buffer;
        caret
    }
}

#[derive(Clone, Debug)]
pub(super) struct Diagnostic {
    pub line: usize,
    pub message: String,
    pub error: bool,
}

#[derive(Clone)]
enum Status {
    Starting,
    Online,
    Failed(String),
}

struct Shared {
    lookup: Option<lookup::Lookup>,
    stop: bool,
    query: Option<Query>,
    status: Status,
    offers: Option<(u64, Offers)>,
    diagnostics: Option<(Arc<str>, Vec<Diagnostic>)>,
}

pub(super) struct Analyzer {
    shared: Arc<Mutex<Shared>>,
}

impl Analyzer {
    pub fn start(path: PathBuf, repaint: egui::Context) -> io::Result<Self> {
        let shared = Arc::new(Mutex::new(Shared {
            lookup: None,
            stop: false,
            query: None,
            status: Status::Starting,
            offers: None,
            diagnostics: None,
        }));
        let worker = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("rui-rust-analyzer".into())
            .spawn(move || {
                if let Err(error) = run(&worker, &path, &repaint) {
                    if let Ok(mut state) = worker.lock()
                        && !state.stop
                    {
                        state.status = Status::Failed(error.to_string());
                        state.offers = None;
                        state.diagnostics = None;
                    }
                    repaint.request_repaint();
                }
            })?;
        Ok(Self { shared })
    }

    pub fn update(&self, source: &str, caret: usize, retry: bool) -> Option<Offers> {
        let mut state = self.shared.lock().ok()?;
        if matches!(state.status, Status::Failed(_)) {
            return None;
        }
        let current = state.query.as_ref();
        let same = current.is_some_and(|q| &*q.text == source && q.caret == caret);
        let previous = current.and_then(|query| {
            state
                .offers
                .as_ref()
                .filter(|(id, _)| same && *id == query.generation)
                .map(|(_, offers)| offers.clone())
        });
        if same && !retry {
            return previous;
        }
        let generation = current.map_or(1, |q| q.generation.wrapping_add(1));
        let text = current
            .filter(|q| &*q.text == source)
            .map_or_else(|| Arc::from(source), |q| Arc::clone(&q.text));
        state.lookup = None;
        state.query = Some(Query {
            text,
            caret,
            generation,
            changed: Instant::now(),
        });
        state.offers = previous.as_ref().map(|offer| (generation, offer.clone()));
        previous
    }

    pub fn badge(&self) -> String {
        match self.shared.lock().ok().as_deref().map(|s| &s.status) {
            Some(Status::Starting) => "rust-analyzer: запуск…".into(),
            Some(Status::Online) => "rust-analyzer: подключён".into(),
            Some(Status::Failed(error)) => format!("rust-analyzer недоступен: {error}"),
            None => "rust-analyzer недоступен".into(),
        }
    }

    pub fn diagnostics(&self, source: &str) -> Vec<Diagnostic> {
        self.shared
            .lock()
            .ok()
            .and_then(|state| {
                state
                    .diagnostics
                    .as_ref()
                    .filter(|(text, _)| &**text == source)
                    .map(|(_, entries)| entries.clone())
            })
            .unwrap_or_default()
    }
}

impl Drop for Analyzer {
    fn drop(&mut self) {
        if let Ok(mut state) = self.shared.lock() {
            state.stop = true;
        }
    }
}

fn cargo_root(path: &Path) -> Option<PathBuf> {
    path.parent()?
        .ancestors()
        .find(|dir| dir.join("Cargo.toml").is_file())
        .map(Path::to_path_buf)
}

fn uri(path: &Path) -> Option<String> {
    let path = path.to_str()?;
    let mut result = String::from("file://");
    // Windows canonical paths may use a verbatim prefix. Refuse device and UNC
    // names rather than passing a different document path to the server.
    #[cfg(windows)]
    let path = {
        let normalized = path
            .strip_prefix(r"\\?\")
            .unwrap_or(path)
            .replace('\\', "/");
        let bytes = normalized.as_bytes();
        if bytes.first()?.is_ascii_alphabetic() && bytes.get(1..3) == Some(b":/") {
            result.push('/');
            normalized
        } else {
            return None;
        }
    };
    #[cfg(not(windows))]
    if !path.starts_with('/') {
        return None;
    }
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/' | b':') {
            result.push(char::from(byte));
        } else {
            use std::fmt::Write as _;
            write!(&mut result, "%{byte:02X}").ok()?;
        }
    }
    Some(result)
}

fn windows_file_uri(uri: &str) -> Option<(u8, &str)> {
    let relative = uri.strip_prefix("file:///")?;
    let drive = *relative.as_bytes().first()?;
    if !drive.is_ascii_alphabetic() {
        return None;
    }
    let rest = relative.get(1..)?;
    let path = rest
        .strip_prefix(":/")
        .or_else(|| rest.strip_prefix("%3A/"))
        .or_else(|| rest.strip_prefix("%3a/"))?;
    Some((drive.to_ascii_lowercase(), path))
}

fn diagnostics_match(msg: &Value, document: &str, version: u64, windows: bool) -> bool {
    msg.get("method").and_then(Value::as_str) == Some("textDocument/publishDiagnostics")
        && msg.pointer("/params/version").and_then(Value::as_u64) == Some(version)
        && msg
            .pointer("/params/uri")
            .and_then(Value::as_str)
            .is_some_and(|uri| same_document(uri, document, windows))
}
fn same_document(uri: &str, document: &str, windows: bool) -> bool {
    uri == document
        || (windows
            && windows_file_uri(document)
                .is_some_and(|expected| windows_file_uri(uri) == Some(expected)))
}

fn caret_position(text: &str, caret: usize) -> Value {
    let mut line = 0usize;
    let mut column = 0usize;
    for c in text.chars().take(caret) {
        if c == '\n' {
            line += 1;
            column = 0;
        } else {
            column += c.len_utf16();
        }
    }
    json!({ "line": line, "character": column })
}

fn offset(text: &str, position: &Value) -> Option<usize> {
    let line = usize::try_from(position.get("line")?.as_u64()?).ok()?;
    let target = usize::try_from(position.get("character")?.as_u64()?).ok()?;
    let mut start = 0;
    for row in text.split('\n').take(line) {
        start += row.len() + 1;
    }
    let text = text.get(start..)?.split('\n').next()?;
    let row = text.strip_suffix('\r').unwrap_or(text);
    let mut utf16 = 0;
    for (byte, ch) in row.char_indices() {
        if utf16 == target {
            return Some(start + byte);
        }
        utf16 += ch.len_utf16();
    }
    (utf16 == target).then_some(start + row.len())
}

fn edit_range(text: &str, range: &Value) -> Option<Range<usize>> {
    let start = offset(text, range.get("start")?)?;
    let end = offset(text, range.get("end")?)?;
    (start <= end).then_some(start..end)
}

fn completions(result: &Value, source: &str) -> Option<Vec<Offer>> {
    let entries = result
        .as_array()
        .or_else(|| result.get("items")?.as_array())?;
    let mut offers = Vec::new();
    for item in entries {
        if offers.len() == 8 {
            break;
        }
        if item.get("insertTextFormat").and_then(Value::as_u64) == Some(2) {
            continue;
        }
        let Some(label) = item.get("label").and_then(Value::as_str) else {
            continue;
        };
        let edit = match item.get("textEdit") {
            Some(change) => {
                let Some(range) = change
                    .get("range")
                    .or_else(|| change.get("replace"))
                    .and_then(|range| edit_range(source, range))
                else {
                    continue;
                };
                let Some(text) = change.get("newText").and_then(Value::as_str) else {
                    continue;
                };
                Edit {
                    range: Some(range),
                    insert: text.to_owned(),
                }
            }
            None => Edit {
                range: None,
                insert: item
                    .get("insertText")
                    .and_then(Value::as_str)
                    .unwrap_or(label)
                    .to_owned(),
            },
        };
        let mut other = Vec::new();
        if let Some(changes) = item.get("additionalTextEdits").and_then(Value::as_array) {
            if changes.len() > MAX_CHANGES {
                continue;
            }
            let parsed = changes
                .iter()
                .map(|change| {
                    Some(Edit {
                        range: Some(edit_range(source, change.get("range")?)?),
                        insert: change.get("newText")?.as_str()?.to_owned(),
                    })
                })
                .collect::<Option<Vec<_>>>();
            let Some(changes) = parsed else {
                continue;
            };
            other = changes;
        }
        if offers
            .iter()
            .any(|offer: &Offer| offer.label == label && offer.edit.insert == edit.insert)
        {
            continue;
        }
        let detail = item
            .get("detail")
            .and_then(Value::as_str)
            .unwrap_or("rust-analyzer")
            .to_owned();
        offers.push(Offer {
            label: label.to_owned(),
            detail,
            documentation: item
                .get("documentation")
                .and_then(|d| d.as_str().or_else(|| d.get("value")?.as_str()))
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.chars().take(2048).collect()),
            edit,
            other,
        });
    }
    Some(offers)
}

fn signature(result: &Value) -> Option<String> {
    let selected = result
        .get("activeSignature")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Some(
        result
            .get("signatures")?
            .get(usize::try_from(selected).ok()?)?
            .get("label")?
            .as_str()?
            .to_owned(),
    )
}

fn read_message(input: &mut impl BufRead) -> io::Result<Option<Value>> {
    let mut length = None;
    for _ in 0..16 {
        let mut line = String::new();
        if (&mut *input).take(4096).read_line(&mut line)? == 0 {
            return Ok(None);
        }
        if !line.ends_with('\n') {
            return Err(io::Error::other("некорректный заголовок LSP"));
        }
        if line == "\r\n" || line == "\n" {
            let Some(length) = length.filter(|n| *n <= MAX_MESSAGE) else {
                return Err(io::Error::other("некорректный размер сообщения LSP"));
            };
            let mut bytes = vec![0; length];
            input.read_exact(&mut bytes)?;
            return serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(io::Error::other);
        }
        if let Some((key, value)) = line.split_once(':')
            && key.eq_ignore_ascii_case("Content-Length")
        {
            length = value.trim().parse::<usize>().ok();
        }
    }
    Err(io::Error::other("слишком много заголовков LSP"))
}

fn write_message(output: &mut impl Write, value: &Value) -> io::Result<()> {
    let payload = serde_json::to_vec(value).map_err(io::Error::other)?;
    write!(output, "Content-Length: {}\r\n\r\n", payload.len())?;
    output.write_all(&payload)?;
    output.flush()
}

struct Server {
    child: Child,
    out: mpsc::SyncSender<Value>,
    incoming: mpsc::Receiver<Value>,
}

fn executable() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("RUI_RUST_ANALYZER") {
        let path = PathBuf::from(path);
        return (path.is_absolute() && path.is_file()).then_some(path);
    }
    let name = if cfg!(windows) {
        "rust-analyzer.exe"
    } else {
        "rust-analyzer"
    };
    let cargo = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
            std::env::var_os(home).map(|p| PathBuf::from(p).join(".cargo"))
        });
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain(cargo.map(|p| p.join("bin")))
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
}

impl Server {
    fn start(root: &Path) -> io::Result<Self> {
        let path = executable().ok_or_else(|| {
            io::Error::other("выполните rustup component add rust-analyzer rust-src")
        })?;
        let mut command = Command::new(&path);
        if let Some(bin) = path.parent() {
            let path = std::env::var_os("PATH").unwrap_or_default();
            let dirs = std::iter::once(bin.to_owned()).chain(std::env::split_paths(&path));
            if let Ok(value) = std::env::join_paths(dirs) {
                command.env("PATH", value);
            }
        }
        command
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn()?;
        let (tx, rx) = mpsc::sync_channel(24);
        let (tx_in, rx_in) = mpsc::sync_channel(24);
        let result = (|| {
            let input = child
                .stdin
                .take()
                .ok_or_else(|| io::Error::other("нет входа LSP"))?;
            let stdout = child
                .stdout
                .take()
                .ok_or_else(|| io::Error::other("нет выхода LSP"))?;
            std::thread::Builder::new()
                .name("rui-lsp-writer".into())
                .spawn(move || write_messages(input, &rx))?;
            std::thread::Builder::new()
                .name("rui-lsp-reader".into())
                .spawn(move || {
                    let mut out = BufReader::new(stdout);
                    while let Ok(Some(message)) = read_message(&mut out) {
                        if tx_in.send(message).is_err() {
                            break;
                        }
                    }
                })?;
            Ok(())
        })();
        if let Err(error) = result {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        Ok(Self {
            child,
            out: tx,
            incoming: rx_in,
        })
    }

    fn send(&self, msg: Value) -> io::Result<()> {
        self.out
            .try_send(msg)
            .map_err(|_| io::Error::other("rust-analyzer не читает запросы"))
    }

    fn request(&self, id: u64, method: &str, params: Value) -> io::Result<()> {
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
    }

    fn notify(&self, method: &str, params: Value) -> io::Result<()> {
        self.send(json!({"jsonrpc": "2.0", "method": method, "params": params}))
    }

    fn receive(&self) -> io::Result<Option<Value>> {
        match self.incoming.recv_timeout(POLL) {
            Ok(msg) => Ok(Some(msg)),
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(io::Error::other(
                "сервер закрыл LSP. Проверьте rustup component add rust-analyzer rust-src",
            )),
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn write_messages(mut input: ChildStdin, messages: &mpsc::Receiver<Value>) {
    while let Ok(message) = messages.recv() {
        if write_message(&mut input, &message).is_err() {
            break;
        }
    }
}

fn configuration() -> Value {
    json!({
        "cargo": { "buildScripts": { "enable": false }, "autoreload": false },
        "procMacro": { "enable": false },
        "checkOnSave": false
    })
}

fn server_message(server: &Server, msg: &Value, folder: &Value) -> io::Result<()> {
    let (Some(id), Some(method)) = (msg.get("id"), msg.get("method").and_then(Value::as_str))
    else {
        return Ok(());
    };
    let config = configuration();
    let result = match method {
        "workspace/configuration" => {
            Value::Array(msg.pointer("/params/items").and_then(Value::as_array).into_iter().flatten().map(|item| {
                let mut section = item.get("section").and_then(Value::as_str).unwrap_or_default().split('.');
                if section.next() == Some("rust-analyzer") {
                    section.try_fold(&config, |current, key| current.get(key)).cloned().unwrap_or(Value::Null)
                } else {
                    Value::Null
                }
            }).collect())
        }
        "workspace/workspaceFolders" => json!([folder]),
        "window/workDoneProgress/create" | "client/registerCapability" | "client/unregisterCapability" => Value::Null,
        "workspace/applyEdit" => json!({"applied":false}),
        _ => return server.send(json!({"jsonrpc":"2.0", "id":id, "error":{"code":-32601, "message":"Method not supported"}})),
    };
    server.send(json!({"jsonrpc":"2.0", "id":id, "result":result}))
}

struct Scratch(PathBuf);

impl Scratch {
    fn create() -> io::Result<Self> {
        use std::hash::{BuildHasher, RandomState};
        let suffix = RandomState::new().hash_one(std::process::id());
        let root = std::env::temp_dir().join(format!("rui-analyzer-{suffix:x}"));
        std::fs::create_dir(&root)?;
        let scratch = Self(root);
        std::fs::write(
            scratch.0.join("Cargo.toml"),
            "[workspace]\n[package]\nname='rui_scratch'\nversion='0.1.0'\nedition='2024'\n[lib]\npath='form.rs'\n",
        )?;
        // Only didOpen/didChange carry the user's buffer.
        std::fs::write(scratch.0.join("form.rs"), "")?;
        Ok(scratch)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(shared: &Mutex<Shared>, path: &Path, ui: &egui::Context) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file = std::fs::canonicalize(parent)?.join(
        path.file_name()
            .ok_or_else(|| io::Error::other("нет имени файла"))?,
    );
    let scratch;
    let (root, file) = if let Some(root) = cargo_root(&file) {
        (root, file)
    } else {
        scratch = Scratch::create()?;
        let root = std::fs::canonicalize(&scratch.0)?;
        let file = root.join("form.rs");
        (root, file)
    };
    let root_uri = uri(&root).ok_or_else(|| io::Error::other("путь проекта не поддерживается"))?;
    let document =
        uri(&file).ok_or_else(|| io::Error::other("путь документа не поддерживается"))?;
    let folder =
        json!({"uri": root_uri, "name": root.file_name().unwrap_or_default().to_string_lossy()});
    let server = Server::start(&root)?;
    server.request(1, "initialize", json!({
        "processId": std::process::id(),
        "rootUri": root_uri,
        "workspaceFolders": [folder],
        "clientInfo": {"name": "RUI Studio"},
        "initializationOptions": configuration(),
        "capabilities": {
            "workspace": {"configuration": true, "workspaceFolders": true, "applyEdit": false},
            "general": {"positionEncodings": ["utf-16"]},
            "textDocument": {
                "completion": {"completionItem": {"documentationFormat":["plaintext"], "snippetSupport": false, "insertReplaceSupport": true}},
                "hover":{"contentFormat":["plaintext"]},"definition":{"linkSupport":true},
                "signatureHelp": {"signatureInformation": {"documentationFormat": ["plaintext"]}},
                "publishDiagnostics": {"versionSupport": true}
            }
        }
    }))?;
    let started = Instant::now();
    loop {
        if shared
            .lock()
            .map_err(|_| io::Error::other("состояние LSP недоступно"))?
            .stop
        {
            return Ok(());
        }
        if started.elapsed() > Duration::from_secs(30) {
            return Err(io::Error::other("нет ответа на инициализацию"));
        }
        if let Some(msg) = server.receive()? {
            if msg.get("id").and_then(Value::as_u64) == Some(1) && msg.get("method").is_none() {
                if msg.get("error").is_some() {
                    return Err(io::Error::other("сервер отклонил инициализацию"));
                }
                if msg
                    .pointer("/result/capabilities/positionEncoding")
                    .and_then(Value::as_str)
                    .is_some_and(|encoding| !encoding.eq_ignore_ascii_case("utf-16"))
                {
                    return Err(io::Error::other("сервер не согласовал UTF-16"));
                }
                break;
            }
            server_message(&server, &msg, &folder)?;
        }
    }
    server.notify("initialized", json!({}))?;
    if let Ok(mut state) = shared.lock() {
        state.status = Status::Online;
    }
    ui.request_repaint();
    analyze_loop(&server, shared, &document, &folder, ui)
}

struct Requests {
    query: Query,
    completion: u64,
    signature: u64,
    offers: Offers,
    completed: u8,
}

fn analyze_loop(
    server: &Server,
    shared: &Mutex<Shared>,
    document: &str,
    folder: &Value,
    ui: &egui::Context,
) -> io::Result<()> {
    let mut version: u64 = 0;
    let mut text: Option<Arc<str>> = None;
    let mut latest = None;
    let mut generation = None;
    let mut next_id = 2_u64;
    let mut lookup_id = None;
    loop {
        let (stop, query) = {
            let state = shared
                .lock()
                .map_err(|_| io::Error::other("состояние LSP недоступно"))?;
            (state.stop, state.query.clone())
        };
        if stop {
            shutdown(server, document, text.is_some());
            return Ok(());
        }
        if let Some(query) = query
            && generation != Some(query.generation)
            && query.changed.elapsed() >= DEBOUNCE
        {
            let requests: Option<Requests> = latest.take();
            if let Some(old) = requests {
                if old.completed & 1 == 0 {
                    server.notify("$/cancelRequest", json!({"id":old.completion}))?;
                }
                if old.completed & 2 == 0 {
                    server.notify("$/cancelRequest", json!({"id":old.signature}))?;
                }
            }
            if text.as_deref() != Some(&*query.text) {
                version += 1;
                if text.is_none() {
                    server.notify("textDocument/didOpen", json!({"textDocument": {
                        "uri": document, "languageId": "rust", "version": version, "text": &*query.text
                    }}))?;
                } else {
                    server.notify(
                        "textDocument/didChange",
                        json!({
                            "textDocument": {"uri": document, "version": version},
                            "contentChanges": [{"text": &*query.text}]
                        }),
                    )?;
                }
                text = Some(Arc::clone(&query.text));
            }
            let completion = next_id;
            let signature = next_id + 1;
            next_id += 2;
            let params = json!({"textDocument": {"uri":document}, "position":caret_position(&query.text, query.caret)});
            server.request(completion, "textDocument/completion", params.clone())?;
            server.request(signature, "textDocument/signatureHelp", params)?;
            generation = Some(query.generation);
            latest = Some(Requests {
                query,
                completion,
                signature,
                offers: Offers::default(),
                completed: 0,
            });
        }
        lookup::dispatch(
            server,
            shared,
            document,
            generation,
            &mut next_id,
            &mut lookup_id,
        )?;
        if let Some(msg) = server.receive()? {
            if diagnostics_match(&msg, document, version, cfg!(windows))
                && let Some(text) = &text
                && let Ok(mut state) = shared.lock()
            {
                let entries = msg
                    .pointer("/params/diagnostics")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .take(50)
                    .filter_map(|entry| {
                        let severity = entry.get("severity").and_then(Value::as_u64).unwrap_or(1);
                        (severity <= 2).then_some(())?;
                        Some(Diagnostic {
                            line: usize::try_from(entry.pointer("/range/start/line")?.as_u64()?)
                                .ok()?
                                .checked_add(1)?,
                            message: entry.get("message")?.as_str()?.chars().take(1000).collect(),
                            error: severity == 1,
                        })
                    })
                    .collect();
                state.diagnostics = Some((Arc::clone(text), entries));
                ui.request_repaint();
                continue;
            }
            if msg.get("method").is_some() {
                server_message(server, &msg, folder)?;
                continue;
            }
            let Some(pending) = &mut latest else {
                continue;
            };
            let id = msg.get("id").and_then(Value::as_u64);
            let result = msg.get("result").unwrap_or(&Value::Null);
            if let Some(id) = id
                && Some(id) == lookup_id
            {
                lookup_id = None;
                lookup::finish(shared, document, id, result, ui);
                continue;
            }
            if id == Some(pending.completion) {
                pending.completed |= 1;
                pending.offers.candidates =
                    completions(result, &pending.query.text).unwrap_or_default();
            } else if id == Some(pending.signature) {
                pending.completed |= 2;
                pending.offers.signature = signature(result);
            } else {
                continue;
            }
            if let Ok(mut state) = shared.lock()
                && state
                    .query
                    .as_ref()
                    .is_some_and(|q| q.generation == pending.query.generation)
            {
                state.offers = Some((pending.query.generation, pending.offers.clone()));
                ui.request_repaint();
            }
        }
    }
}

fn shutdown(server: &Server, document: &str, opened: bool) {
    if opened {
        let _ = server.notify(
            "textDocument/didClose",
            json!({"textDocument":{"uri":document}}),
        );
    }
    if server.request(0, "shutdown", Value::Null).is_ok() {
        let until = Instant::now() + Duration::from_millis(300);
        while Instant::now() < until {
            match server.receive() {
                Ok(Some(msg)) if msg.get("id").and_then(Value::as_u64) == Some(0) => {
                    let _ = server.notify("exit", Value::Null);
                    std::thread::sleep(POLL);
                    break;
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn framing_round_trips_utf8_and_rejects_bad_headers() -> io::Result<()> {
        let value = json!({"text":"Привет 🌱"});
        let mut bytes = vec![];
        write_message(&mut bytes, &value)?;
        let mut input = Cursor::new(bytes);
        assert_eq!(read_message(&mut input)?, Some(value));
        assert_eq!(read_message(&mut input)?, None);
        let mut bad = Cursor::new(b"Content-Length: 999999999\r\n\r\n");
        assert!(read_message(&mut bad).is_err());
        Ok(())
    }

    #[test]
    fn translates_utf16_and_rejects_half_of_surrogate_pair() {
        let text = "é 🌱!\nlet привет = 1;";
        assert_eq!(caret_position(text, 3), json!({"line":0,"character":4}));
        assert_eq!(
            offset(text, &json!({"line":0,"character":4})),
            Some("é 🌱".len())
        );
        assert_eq!(offset(text, &json!({"line":0,"character":3})), None);
        assert_eq!(
            offset(text, &json!({"line":1,"character":4})),
            Some("é 🌱!\nlet ".len())
        );
        assert_eq!(offset(text, &json!({"line":2,"character":0})), None);
    }

    #[test]
    fn applies_server_replacement_and_import_atomically() -> io::Result<()> {
        let mut text = "// 🌱\nfn main() { thi }".to_owned();
        let reply = json!({"items":[{
            "label":"thing","documentation":{"kind":"plaintext","value":"Вызов функции"},
            "textEdit": {
                "replace":{"start":{"line":1,"character":12},"end":{"line":1,"character":15}},
                "newText":"thing()"
            },
            "additionalTextEdits":[{
                "range":{"start":{"line":0,"character":0},"end":{"line":0,"character":0}},
                "newText":"use crate::thing;\n"
            }]
        },{
            "label":"unsupported", "insertTextFormat":2, "insertText":"${1:snippet}"
        }]});
        let items = completions(&reply, &text).ok_or_else(|| io::Error::other("no items"))?;
        assert_eq!(items.len(), 1);
        let item = items.first().ok_or_else(|| io::Error::other("no edit"))?;
        assert_eq!(item.documentation.as_deref(), Some("Вызов функции"));
        let cursor = item.apply(&mut text, 0..0);
        assert_eq!(text, "use crate::thing;\n// 🌱\nfn main() { thing() }");
        assert_eq!(cursor, Some(text.chars().count() - 2));
        Ok(())
    }

    #[test]
    fn rejects_overlapping_edits_without_mutating_the_document() {
        let mut text = "abcd".to_owned();
        let offer = Offer {
            label: "abc".into(),
            detail: String::new(),
            documentation: None,
            edit: Edit {
                range: Some(0..3),
                insert: "AB".into(),
            },
            other: vec![Edit {
                range: Some(1..4),
                insert: "BCD".into(),
            }],
        };
        assert_eq!(offer.apply(&mut text, 0..0), None);
        assert_eq!(text, "abcd");
    }

    #[test]
    fn matches_windows_diagnostics_by_document_and_exact_version() {
        let document = "file:///C:/Users/Test%20Me/Model.rs";
        let msg = |uri: &str, version: Value| {
            json!({
                "method": "textDocument/publishDiagnostics",
                "params": {"uri": uri, "version": version, "diagnostics": []}
            })
        };
        let lower = "file:///c:/Users/Test%20Me/Model.rs";
        assert!(diagnostics_match(&msg(lower, json!(7)), document, 7, true));
        assert!(diagnostics_match(
            &msg("file:///c%3A/Users/Test%20Me/Model.rs", json!(7)),
            document,
            7,
            true
        ));
        assert!(!diagnostics_match(
            &msg(lower, json!(7)),
            document,
            7,
            false
        ));
        for uri in [
            "file:///d:/Users/Test%20Me/Model.rs",
            "file:///c:/Users/Test%20Me/model.rs",
            "file:///c:/Users/Test%20Me/Other.rs",
            "file://elsewhere/c:/Users/Test%20Me/Model.rs",
        ] {
            assert!(!diagnostics_match(&msg(uri, json!(7)), document, 7, true));
        }
        assert!(!diagnostics_match(&msg(lower, json!(6)), document, 7, true));
        assert!(!diagnostics_match(
            &msg(lower, Value::Null),
            document,
            7,
            true
        ));
    }

    #[test]
    fn encodes_special_path_characters() {
        #[cfg(not(windows))]
        let path = Path::new("/tmp/a b#ф.rs");
        #[cfg(windows)]
        let path = Path::new(r"\\?\C:\a b#ф.rs");
        let uri = uri(path).unwrap_or_default();
        assert!(uri.starts_with("file:///"));
        assert!(uri.ends_with("a%20b%23%D1%84.rs"));
    }

    #[test]
    #[ignore = "requires installed rust-analyzer and rust-src"]
    fn real_server_completes_cross_module_members_on_unsaved_text() -> io::Result<()> {
        let name = format!("rui-lsp-smoke-{}", std::process::id());
        let root = std::env::temp_dir().join(name);
        let src = root.join("src");
        std::fs::create_dir_all(&src)?;
        let result = (|| {
            std::fs::write(
                root.join("Cargo.toml"),
                "[package]\nname = \"rui_lsp_smoke\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            )?;
            std::fs::write(
                src.join("model.rs"),
                "pub struct Model;\nimpl Model { pub fn from_module(&self) {} }\n",
            )?;
            let path = src.join("main.rs");
            std::fs::write(&path, "mod model;\nfn main() {}\n")?;
            let analyzer = Analyzer::start(path, egui::Context::default())?;
            let marked = "mod model;\nfn main() { let s = \"🌱\"; let m = model::Model; m.fro| }\n";
            let (left, right) = marked
                .split_once('|')
                .ok_or_else(|| io::Error::other("no caret"))?;
            let text = format!("{left}{right}");
            let caret = left.chars().count();
            let deadline = Instant::now() + Duration::from_secs(30);
            let mut last_attempt = None;
            while Instant::now() < deadline {
                let retry =
                    last_attempt.is_none_or(|t: Instant| t.elapsed() > Duration::from_secs(1));
                if retry {
                    last_attempt = Some(Instant::now());
                }
                if let Some(offers) = analyzer.update(&text, caret, retry)
                    && offers
                        .candidates
                        .iter()
                        .any(|offer| offer.label.starts_with("from_module"))
                {
                    return Ok(());
                }
                let badge = analyzer.badge();
                if badge.contains("недоступен") {
                    return Err(io::Error::other(badge));
                }
                std::thread::sleep(POLL);
            }
            Err(io::Error::other(format!(
                "no cross-module completion: {}",
                analyzer.badge()
            )))
        })();
        let _ = std::fs::remove_dir_all(&root);
        result
    }
}

#[cfg(test)]
mod analyzer_ui_tests {
    use super::*;

    #[test]
    #[ignore = "requires installed rust-analyzer"]
    fn standalone_server() -> io::Result<()> {
        let dir = Scratch::create()?;
        std::fs::remove_file(dir.0.join("Cargo.toml"))?;
        let path = dir.0.join("Unsaved.rs");
        let analyzer = Analyzer::start(path.clone(), egui::Context::default())?;
        let left = "struct Demo { standalone_field: u8 } fn check(d: Demo) { d.stand";
        let code = format!("{left} }}");
        for attempt in 0..300 {
            if let Some(result) = analyzer.update(&code, left.len(), attempt % 10 == 0)
                && result
                    .candidates
                    .iter()
                    .any(|c| c.label.starts_with("standalone_field"))
            {
                assert!(!path.exists());
                assert!(!dir.0.join("Cargo.toml").exists());
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err(io::Error::other(analyzer.badge()))
    }
}
