//! Editor and change history, independent of the windowing backend.
pub mod completion;
pub mod export;
pub use rui_compiler::{
    Destination, center_settings, container_settings, convert, divider_settings, dock_settings,
    edit_group, explicit_column, flow_settings, format_plan, menu_settings, move_group, node_line,
    parse, regroup, split_settings, transfer,
};
pub use rui_model::{Container, EventBinding, EventKind, FormPlan, Kind, Layout, MAX_NODES, Node};
use std::io;
mod files;
mod metadata;
pub use metadata::Widgets;
mod methods;
mod tree;
use std::path::{Path, PathBuf};
pub use tree::{Object, ObjectTree};

#[derive(Clone, PartialEq, Eq)]
pub struct Draft {
    pub plan: FormPlan,
    pub selected: Option<usize>,
}

impl Draft {
    pub fn add(&mut self, kind: Kind) {
        if self.plan.children.len() >= MAX_NODES {
            return;
        }
        let prefix = match kind {
            Kind::PasswordBox => "password",
            Kind::TextBox => "input",
            Kind::Label => "label",
            Kind::Slider => "slider",
            Kind::Checkbox => "check",
            Kind::ProgressBar => "progress",
            Kind::ComboBox => "combo",
            Kind::RadioButton => "radio",
            Kind::Image => "image",
            Kind::Button => "button",
        };
        let Some(name) = (1..=MAX_NODES).map(|i| format!("{prefix}_{i}")).find(|id| {
            self.plan
                .children
                .iter()
                .all(|n| n.name.as_ref() != Some(id))
        }) else {
            return;
        };
        let mut n = Node::new(kind);
        n.name = Some(name);
        match kind {
            Kind::TextBox | Kind::PasswordBox => {
                n.fill = true;
                n.placeholder = "Введите текст".into();
            }
            Kind::Label => n.text = "Надпись".into(),
            Kind::Checkbox => n.text = "Флажок".into(),
            Kind::Slider | Kind::ProgressBar => {
                n.value = 50;
                n.fill = true;
            }
            Kind::Image => {}
            Kind::ComboBox | Kind::RadioButton => n.text = "Первый|Второй".into(),
            Kind::Button => n.text = "Кнопка".into(),
        }
        self.selected = Some(self.plan.children.len());
        self.plan.children.push(n);
        self.plan.layout.push(Layout::Slot);
    }
    pub fn insert(&mut self, kind: Kind, at: usize) {
        let n = self.plan.children.len();
        self.add(kind);
        if n < self.plan.children.len() {
            self.plan.layout.pop();
            Layout::edit_slot(&mut self.plan.layout, at.min(n), true);
            self.move_to(n, at.min(n));
        }
    }
    pub fn move_to(&mut self, from: usize, to: usize) {
        let list = &mut self.plan.children;
        if from < list.len() && to < list.len() {
            let item = list.remove(from);
            list.insert(to, item);
            self.selected = Some(to);
        }
    }
    pub fn shift(&mut self, delta: isize) {
        if let Some(i) = self.selected
            && let Some(j) = i.checked_add_signed(delta)
            && i < self.plan.children.len()
            && j < self.plan.children.len()
        {
            self.plan.children.swap(i, j);
            self.selected = Some(j);
        }
    }
    pub fn delete(&mut self) {
        if let Some(i) = self.selected.take()
            && i < self.plan.children.len()
        {
            self.plan.children.remove(i);
            Layout::edit_slot(&mut self.plan.layout, i, false);
            self.selected = self
                .plan
                .children
                .len()
                .checked_sub(1)
                .map(|last| last.min(i));
        }
    }
}
use files::Change;
use rui_compiler::Diagnostic;
#[derive(Clone, PartialEq, Eq)]
pub struct Snapshot {
    ids: Option<metadata::Ids>,
    pub draft: Draft,
    pub source: String,
    pub rust: String,
    pub error: Option<Diagnostic>,
    pub inspector_error: bool,
}
impl Snapshot {
    pub fn valid(&self) -> bool {
        self.error.is_none()
    }
}
struct Stored {
    path: PathBuf,
    original: Option<String>,
    baseline: String,
    bom: bool,
    crlf: bool,
}
impl Stored {
    fn open(path: PathBuf, fallback: &str) -> io::Result<Self> {
        let original = files::read(&path)?;
        Ok(Self::from_source(path, original, fallback))
    }
    fn from_source(path: PathBuf, original: Option<String>, fallback: &str) -> Self {
        let raw = original.as_deref().unwrap_or(fallback);
        let bom = raw.starts_with('\u{feff}');
        let crlf = raw.contains("\r\n");
        let baseline = raw
            .strip_prefix('\u{feff}')
            .unwrap_or(raw)
            .replace("\r\n", "\n");
        Self {
            path,
            original,
            baseline,
            bom,
            crlf,
        }
    }
    fn encode(&self, text: &str) -> String {
        if text == self.baseline
            && let Some(s) = &self.original
        {
            return s.clone();
        }
        let mut out = if self.crlf {
            text.replace('\n', "\r\n")
        } else {
            text.to_string()
        };
        if self.bom {
            out.insert(0, '\u{feff}');
        }
        out
    }
    fn accept(&mut self, raw: String, text: &str) {
        self.original = Some(raw);
        self.baseline = text.to_owned();
    }
}

pub struct Document {
    pub current: Snapshot,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    view: Stored,
    logic: Stored,
    meta: Option<String>,
    pub metadata_warning: Option<String>,
}
pub struct MethodPosition {
    pub name: String,
    pub line: usize,
    pub created: bool,
}
fn check_pair(path: &std::path::Path) -> io::Result<()> {
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        let other = if name.eq_ignore_ascii_case("mod.rui") {
            Some("view.rui")
        } else if name.eq_ignore_ascii_case("view.rui") {
            Some("mod.rui")
        } else {
            None
        };
        if let Some(other) = other
            && path.with_file_name(other).try_exists()?
        {
            return Err(io::Error::other(
                "view.rui и mod.rui используют общий mod.rs. Разместите формы в разных каталогах",
            ));
        }
    }
    Ok(())
}
fn document_paths(path: PathBuf) -> io::Result<(PathBuf, PathBuf)> {
    if path.extension().and_then(|s| s.to_str()) != Some("rui") {
        return Err(io::Error::other("Нужен файл .rui"));
    }
    let rust = if path.file_name().is_some_and(|f| f == "view.rui") {
        path.with_file_name("mod.rs")
    } else {
        path.with_extension("rs")
    };
    check_pair(&path)?;
    Ok((path, rust))
}

fn require_unused(path: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("Выберите другое имя: уже существует {}", path.display()),
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

impl Document {
    pub fn open(path: impl Into<PathBuf>, template: &str) -> io::Result<Self> {
        let (path, rust) = document_paths(path.into())?;
        files::recover(&rust, &path)?;
        let view = Stored::open(path, template)?;
        Self::from_view(view, |plan| Stored::open(rust, &methods::initial(plan)))
    }

    /// Start a new form without opening, recovering or replacing an existing file.
    pub fn draft(path: impl Into<PathBuf>, source: &str, rust: Option<&str>) -> io::Result<Self> {
        let (path, rust_path) = document_paths(path.into())?;
        for entry in [&path, &rust_path, &path.with_added_extension("pending")] {
            require_unused(entry)?;
        }
        let view = Stored::from_source(path, None, source);
        Self::from_view(view, |plan| {
            let code = rust.map_or_else(|| methods::initial(plan), str::to_owned);
            Ok(Stored::from_source(rust_path, None, &code))
        })
    }

    fn from_view(
        view: Stored,
        load_rust: impl FnOnce(&FormPlan) -> io::Result<Stored>,
    ) -> io::Result<Self> {
        let (plan, error) = match parse(&view.baseline) {
            Ok(p) => (p, None),
            Err(e) => (
                parse("Window Empty {\n Column {\n }\n}").map_err(io::Error::other)?,
                Some(e),
            ),
        };
        let logic = load_rust(&plan)?;
        let selected = plan
            .children
            .iter()
            .position(|n| n.kind == Kind::Button)
            .or_else(|| (!plan.children.is_empty()).then_some(0));
        let sidecar = view.path.with_added_extension("meta");
        let meta = files::read(&sidecar).ok().flatten();
        let ids = if view.original.is_none() && sidecar.exists() {
            None
        } else {
            metadata::Ids::load(meta.as_deref(), &plan)
        };
        let selected = ids.as_ref().and_then(|v| v.selected).or(selected);
        let current = Snapshot {
            ids,
            draft: Draft { plan, selected },
            source: view.baseline.clone(),
            rust: logic.baseline.clone(),
            error,
            inspector_error: false,
        };
        Ok(Self {
            current,
            view,
            logic,
            meta,
            metadata_warning: None,
            undo: vec![],
            redo: vec![],
        })
    }
    pub fn path(&self) -> &Path {
        &self.view.path
    }
    pub fn rust_path(&self) -> &Path {
        &self.logic.path
    }
    /// Rebase design-only undo states onto the Rust version saved by an external IDE.
    /// Never auto-merge two independent edits to the logic file.
    pub fn refresh_logic(&mut self) -> io::Result<bool> {
        let Some(old) = self.logic.original.as_ref() else {
            return Ok(false);
        };
        let raw = files::read(&self.logic.path)?
            .ok_or_else(|| io::Error::other("Файл Rust удалён во внешнем редакторе"))?;
        if &raw == old {
            return Ok(false);
        }
        if self.logic.baseline != self.current.rust {
            return Err(io::Error::other(
                "Файл Rust изменён и в Studio, и во внешней IDE. Сохранение отменено.",
            ));
        }
        self.logic = Stored::from_source(self.logic.path.clone(), Some(raw), "");
        for snap in self
            .undo
            .iter_mut()
            .chain(&mut self.redo)
            .chain(std::iter::once(&mut self.current))
        {
            snap.rust.clone_from(&self.logic.baseline);
        }
        Ok(true)
    }
    pub fn dirty(&self) -> bool {
        self.current.source != self.view.baseline
            || self.current.rust != self.logic.baseline
            || self.current.inspector_error
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    fn remember(&mut self, before: Snapshot) {
        if before != self.current {
            if self.undo.len() >= 100 {
                self.undo.remove(0);
            }
            self.undo.push(before);
            self.redo.clear();
        }
    }
    pub fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.current, prev));
        }
    }
    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.current, next));
        }
    }
    /// Restore the form and its Rust source as a single undoable edit.
    pub fn restore_buffers(&mut self, source: String, rust: String) {
        let before = self.current.clone();
        self.replace_source(source);
        self.current.rust = rust;
        self.remember(before);
    }
    pub fn edit_source(&mut self, text: String) {
        if text != self.current.source {
            let before = self.current.clone();
            self.replace_source(text);
            self.remember(before);
        }
    }
    fn replace_source(&mut self, text: String) {
        if text == self.current.source {
            return;
        }
        let c = &mut self.current;
        c.source = text;
        c.inspector_error = false;
        match parse(&c.source) {
            Ok(plan) => {
                let old = c.draft.selected;
                let id = old
                    .and_then(|i| c.draft.plan.children.get(i))
                    .and_then(|n| n.name.as_deref());
                c.draft.selected = id
                    .and_then(|key| {
                        plan.children
                            .iter()
                            .position(|n| n.name.as_deref() == Some(key))
                    })
                    .or_else(|| old.filter(|i| *i < plan.children.len()));
                if let Some(ids) = &mut c.ids {
                    ids.sync(&plan, false);
                }
                c.draft.plan = plan;
                c.error = None;
            }
            Err(e) => c.error = Some(e),
        }
    }
    pub fn edit_rust(&mut self, code: String) {
        let before = self.current.clone();
        self.current.rust = code;
        self.remember(before);
    }
    /// Transform a single visual command into a text patch and a single undo entry.
    pub fn update(&mut self, before: Snapshot) {
        let c = &mut self.current;
        if before.draft.plan == c.draft.plan {
            return;
        }
        if before.error.is_some() && !before.inspector_error {
            self.current = before;
            return;
        }
        match rui_compiler::patch(
            &c.source,
            &c.draft.plan,
            if before.draft.plan.children.len() > c.draft.plan.children.len() {
                before.draft.selected
            } else {
                c.draft.selected
            },
        ) {
            Ok(text) => {
                if let Some(ids) = &mut c.ids {
                    ids.sync(&c.draft.plan, true);
                }
                c.source = text;
                c.error = None;
                c.inspector_error = false;
            }
            Err(e) => {
                c.error = Some(e);
                c.inspector_error = true;
            }
        }
        self.remember(before);
    }
    pub fn handler(&mut self, i: usize) -> io::Result<MethodPosition> {
        self.event_handler(i, EventKind::Click)
    }
    pub fn event_handler(&mut self, i: usize, event: EventKind) -> io::Result<MethodPosition> {
        self.validate()?;
        let mut next = self.current.clone();
        let reserved = next
            .draft
            .plan
            .children
            .iter()
            .flat_map(|n| n.events().map(|(_, name, _)| name.to_owned()))
            .collect::<Vec<_>>();
        let node = next
            .draft
            .plan
            .children
            .get_mut(i)
            .filter(|n| match event {
                EventKind::Click => n.kind == Kind::Button,
                EventKind::Change => matches!(
                    n.kind,
                    Kind::TextBox
                        | Kind::PasswordBox
                        | Kind::Checkbox
                        | Kind::Slider
                        | Kind::ComboBox
                        | Kind::RadioButton
                ),
                EventKind::Submit => matches!(n.kind, Kind::TextBox | Kind::PasswordBox),
            })
            .ok_or_else(|| io::Error::other("Выберите элемент, поддерживающий событие"))?;
        let (name, typed) = if let Some((name, typed)) = node.event(event) {
            (name.to_owned(), typed)
        } else {
            let suffix = match event {
                EventKind::Click => "click",
                EventKind::Change => "change",
                EventKind::Submit => "submit",
            };
            let proposed = node.name.as_ref().map_or_else(
                || {
                    let prefix = if event == EventKind::Click {
                        "button"
                    } else {
                        "control"
                    };
                    format!("{prefix}_{}_{suffix}", i + 1)
                },
                |s| format!("{s}_{suffix}"),
            );
            let base = proposed;
            let mut reserved = reserved;
            if let Ok(tree) = syn::parse_file(&next.rust) {
                for item in tree.items {
                    if let syn::Item::Impl(block) = item {
                        for entry in block.items {
                            if let syn::ImplItem::Fn(method) = entry {
                                reserved.push(method.sig.ident.to_string());
                            }
                        }
                    }
                }
            }
            let proposed = (1..=MAX_NODES + 1)
                .map(|k| {
                    if k == 1 {
                        base.clone()
                    } else {
                        format!("{base}_{k}")
                    }
                })
                .find(|s| !reserved.contains(s))
                .ok_or_else(|| io::Error::other("Имя обработчика занято"))?;
            let typed = event != EventKind::Click;
            match event {
                EventKind::Click => {
                    node.handler = Some(proposed.clone());
                    node.typed = typed;
                }
                EventKind::Change | EventKind::Submit => {
                    let binding = Some(EventBinding {
                        handler: proposed.clone(),
                        typed,
                    });
                    if event == EventKind::Change {
                        node.on_change = binding;
                    } else {
                        node.on_submit = binding;
                    }
                }
            }
            (proposed, typed)
        };
        next.draft.selected = Some(i);
        next.source = rui_compiler::patch(&next.source, &next.draft.plan, Some(i))
            .map_err(io::Error::other)?;
        let (line, created) = methods::locate_or_add(&mut next.rust, &name, event, typed)?;
        let before = std::mem::replace(&mut self.current, next);
        if self.current.rust != before.rust || self.current.source != before.source {
            self.remember(before);
        }
        Ok(MethodPosition {
            name,
            line,
            created,
        })
    }
    pub fn preflight(&self) -> Result<(), rui_compiler::Diagnostic> {
        rui_compiler::check_version(self.path().parent().unwrap_or_else(|| Path::new(".")))?;
        rui_compiler::check_methods(&self.current.source, &self.current.rust)
    }
    pub fn validate(&self) -> io::Result<()> {
        if let Some(e) = &self.current.error {
            return Err(io::Error::other(e.clone()));
        }
        if parse(&self.current.source).map_err(io::Error::other)? != self.current.draft.plan {
            return Err(io::Error::other("Дерево и разметка различаются"));
        }
        Ok(())
    }
    pub fn save(&mut self) -> io::Result<()> {
        self.validate()?;
        check_pair(&self.view.path)?;
        let v = self.view.encode(&self.current.source);
        let r = self.logic.encode(&self.current.rust);
        files::write(&[
            Change {
                path: &self.logic.path,
                old: self.logic.original.as_deref(),
                text: &r,
            },
            Change {
                path: &self.view.path,
                old: self.view.original.as_deref(),
                text: &v,
            },
        ])?;
        self.view.accept(v, &self.current.source);
        self.logic.accept(r, &self.current.rust);
        let sidecar = self.view.path.with_added_extension("meta");
        self.metadata_warning = None;
        if let Some(ids) = &self.current.ids {
            let selected = self.current.draft.selected;
            match ids.save(&sidecar, self.meta.as_deref(), selected) {
                Ok(text) => self.meta = Some(text),
                Err(e) => self.metadata_warning = Some(format!("Не обновлён .meta: {e}")),
            }
        } else {
            self.metadata_warning = Some("Файл .meta оставлен без изменений".into());
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests;

pub mod project;
