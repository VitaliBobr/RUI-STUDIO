//! Contextual completion for the two Studio buffers. The tolerant scanner keeps
//! working while the line being edited is incomplete; it never runs user code.
use crate::{FormPlan, Kind};
use std::ops::Range;

#[derive(Clone, Debug)]
pub struct Candidate {
    pub label: String,
    pub detail: String,
    insert: String,
    caret_back: usize,
}

impl Candidate {
    fn plain(name: &str, detail: &str) -> Self {
        Self {
            label: name.into(),
            detail: detail.into(),
            insert: name.into(),
            caret_back: 0,
        }
    }

    fn call(name: &str, detail: &str, has_args: bool) -> Self {
        Self {
            insert: format!("{name}()"),
            caret_back: usize::from(has_args),
            ..Self::plain(name, detail)
        }
    }

    fn property(name: &str) -> Self {
        Self {
            insert: format!("{name}="),
            ..Self::plain(name, "свойство RUI")
        }
    }

    pub fn apply(&self, source: &mut String, range: Range<usize>) -> Option<usize> {
        let start = source.get(..range.start)?.chars().count();
        let before = source.get(range.clone())?;
        let after = source.get(range.end..)?.trim_start();
        let (insert, back) = if (self.insert.ends_with(')') && after.starts_with('('))
            || (self.insert.ends_with('=') && after.starts_with('='))
        {
            (self.label.as_str(), 0)
        } else {
            (self.insert.as_str(), self.caret_back)
        };
        if source.chars().count() - before.chars().count() + insert.chars().count() > 262144 {
            return None;
        }
        source.replace_range(range, insert);
        Some(start + insert.chars().count() - back)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Word,
    Symbol,
    Literal,
    Comment,
}

#[derive(Clone, Copy)]
struct Token<'a> {
    text: &'a str,
    start: usize,
    end: usize,
    class: Class,
    closed: bool,
}

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn quoted(s: &str, quote: char, multiline: bool) -> (usize, bool) {
    let mut escaped = false;
    for (i, c) in s.char_indices().skip(1) {
        if c == '\n' && !multiline {
            return (i, false);
        }
        if c == quote && !escaped {
            return (i + c.len_utf8(), true);
        }
        escaped = !escaped && c == '\\';
    }
    (s.len(), false)
}

fn lex(mut s: &str, rust: bool) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut start = 0;
    while let Some(c) = s.chars().next() {
        let (n, class, closed) = if c.is_whitespace() {
            (c.len_utf8(), None, true)
        } else if s.starts_with("//") {
            (s.find('\n').unwrap_or(s.len()), Some(Class::Comment), false)
        } else if rust && s.starts_with("/*") {
            let mut depth = 1_usize;
            let mut end = 2;
            while let Some(rest) = s.get(end..).filter(|r| !r.is_empty()) {
                if rest.starts_with("/*") {
                    depth += 1;
                    end += 2;
                } else if rest.starts_with("*/") {
                    depth -= 1;
                    end += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    end += rest.chars().next().map_or(0, char::len_utf8);
                }
            }
            (end, Some(Class::Comment), depth == 0)
        } else if let Some((n, closed)) = rust.then(|| raw_string(s)).flatten() {
            (n, Some(Class::Literal), closed)
        } else if c == '"' {
            let (n, closed) = quoted(s, c, rust);
            (n, Some(Class::Literal), closed)
        } else if rust && c == '\'' && char_literal(s) {
            let (n, closed) = quoted(s, c, false);
            (n, Some(Class::Literal), closed)
        } else if rust && c == '\'' {
            let len = s
                .get(1..)
                .map_or(0, |tail| tail.find(|ch| !word(ch)).unwrap_or(tail.len()));
            (1 + len, Some(Class::Symbol), true)
        } else if word(c) {
            (
                s.find(|ch| !word(ch)).unwrap_or(s.len()),
                Some(Class::Word),
                true,
            )
        } else if s.starts_with("->") || s.starts_with("::") {
            (2, Some(Class::Symbol), true)
        } else {
            (c.len_utf8(), Some(Class::Symbol), true)
        };
        let (head, tail) = s.split_at(n);
        if let Some(class) = class {
            tokens.push(Token {
                text: head,
                start,
                end: start + n,
                class,
                closed,
            });
        }
        start += n;
        s = tail;
    }
    tokens
}

/// Language-aware spans for the editor. Unstyled text stays in the source buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Highlight {
    Comment,
    String,
    Value,
    Keyword,
    Type,
    Property,
    Event,
}

const PROPERTIES: &str = "title text placeholder width height padding gap columns checked value x y position size color background radius enabled visible font_size";
const TYPES: &str = "Form State ClickEvent ChangeEvent SubmitEvent ChangeValue bool char str usize isize u8 u16 u32 u64 u128 i8 i16 i32 i64 i128 f32 f64";

fn style(token: Token<'_>, rust: bool) -> Option<Highlight> {
    use Highlight::*;
    match token.class {
        Class::Comment => return Some(Comment),
        Class::Literal => return Some(String),
        Class::Symbol if !rust && token.text == "->" => return Some(Event),
        Class::Symbol => return None,
        Class::Word => {}
    }
    let word = token.text;
    if word.starts_with(|c: char| c.is_ascii_digit()) || matches!(word, "true" | "false") {
        return Some(Value);
    }
    let listed = |list: &str| list.split_ascii_whitespace().any(|item| item == word);
    if rust {
        if PRELUDE.contains(&word) || listed(TYPES) || word == "Self" {
            return Some(Type);
        }
        return listed(KEYWORDS).then_some(Keyword);
    }
    if TAGS.contains(&word) || matches!(word, "Window" | "CheckBox") {
        return Some(Type);
    }
    match word {
        "on_click" | "on_change" | "on_submit" | "OnClick" | "OnChange" | "OnSubmit" => Some(Event),
        "auto" | "fill" => Some(Value),
        _ => listed(PROPERTIES).then_some(Property),
    }
}

pub fn highlights(source: &str, rust: bool) -> impl Iterator<Item = (Range<usize>, Highlight)> {
    lex(source, rust).into_iter().filter_map(move |token| {
        let color = style(token, rust)?;
        Some((token.start..token.end, color))
    })
}

fn raw_string(s: &str) -> Option<(usize, bool)> {
    let tail = s
        .strip_prefix("br")
        .or_else(|| s.strip_prefix("cr"))
        .or_else(|| s.strip_prefix('r'))?;
    let hashes = tail.bytes().take_while(|&b| b == b'#').count();
    let body = tail.get(hashes..)?.strip_prefix('"')?;
    let end = format!("\"{}", "#".repeat(hashes));
    Some(match body.find(&end) {
        Some(i) => (s.len() - body.len() + i + end.len(), true),
        None => (s.len(), false),
    })
}

fn char_literal(s: &str) -> bool {
    let mut chars = s.chars().skip(1);
    match chars.next() {
        Some('\\') => true,
        Some(c) if c != '\n' => chars.next() == Some('\''),
        _ => false,
    }
}

fn name(t: &str) -> bool {
    t.starts_with(|c: char| c.is_alphabetic() || c == '_')
}

const KEYWORDS: &str = "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while";
const PRELUDE: &[&str] = &[
    "Some",
    "None",
    "Ok",
    "Err",
    "Option",
    "Result",
    "String",
    "Vec",
    "Box",
    "Default",
    "Iterator",
    "IntoIterator",
    "From",
    "Into",
];
const TAGS: &[&str] = &[
    "Canvas",
    "Column",
    "Row",
    "Grid",
    "ScrollArea",
    "Scroll",
    "MenuBar",
    "Menu",
    "ToolBar",
    "Divider",
    "Center",
    "Panel",
    "Split",
    "View",
    "Tabs",
    "Label",
    "TextBox",
    "PasswordBox",
    "Button",
    "Checkbox",
    "Slider",
    "ProgressBar",
    "ComboBox",
    "RadioButton",
    "Image",
];

#[derive(Clone, Debug)]
struct Function<'a> {
    name: &'a str,
    signature: String,
    open: usize,
    close: usize,
    receiver: bool,
    owner: Option<&'a str>,
    takes_args: bool,
    handlers: Vec<rui_model::EventKind>,
}

fn matching(tokens: &[Token<'_>], open: usize, ends: (&str, &str)) -> Option<usize> {
    let mut depth = 0_usize;
    for (i, t) in tokens.iter().enumerate().skip(open) {
        if t.text == ends.0 {
            depth += 1;
        }
        if t.text == ends.1 {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(i);
            }
        }
    }
    None
}

fn functions<'a>(tokens: &[Token<'a>], source: &'a str) -> Vec<Function<'a>> {
    let mut result = Vec::new();
    let mut ancestors = Vec::new();
    let mut boundary = 0;
    for (i, token) in tokens.iter().enumerate() {
        match token.text {
            "{" => {
                let header = tokens.get(boundary..i).unwrap_or_default();
                let owner = header
                    .first()
                    .filter(|t| t.text == "impl")
                    .and_then(|_| header.get(1))
                    .filter(|t| name(t.text))
                    .filter(|_| !header.iter().any(|t| t.text == "for"))
                    .map(|t| t.text);
                ancestors.push(owner);
                boundary = i + 1;
            }
            "}" => {
                ancestors.pop();
                boundary = i + 1;
            }
            ";" => boundary = i + 1,
            "fn" => {
                let Some(id) = tokens.get(i + 1).filter(|t| name(t.text)) else {
                    continue;
                };
                let Some(open) = (i + 2..tokens.len()).find(|&j| {
                    tokens
                        .get(j)
                        .is_some_and(|t| matches!(t.text, "(" | "{" | ";" | "}"))
                }) else {
                    continue;
                };
                if !tokens.get(open).is_some_and(|t| t.text == "(") {
                    continue;
                }
                let Some(close) = matching(tokens, open, ("(", ")")) else {
                    continue;
                };
                let args = tokens.get(open + 1..close).unwrap_or_default();
                let first = args.split(|t| t.text == ",").next().unwrap_or_default();
                let receiver = first.iter().any(|t| t.text == "self");
                let after_receiver = args
                    .iter()
                    .position(|t| t.text == ",")
                    .and_then(|at| args.get(at + 1..))
                    .unwrap_or_default();
                let takes_args = if receiver {
                    !after_receiver.is_empty()
                } else {
                    !args.is_empty()
                };
                let end = tokens
                    .iter()
                    .skip(close + 1)
                    .find(|t| matches!(t.text, "{" | ";" | "}"))
                    .map_or(tokens.get(close).map_or(id.end, |t| t.end), |t| t.start);
                let signature = source
                    .get(id.start..end)
                    .unwrap_or(id.text)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                let owner = ancestors.last().copied().flatten();
                let sig_start = tokens
                    .get(..i)
                    .unwrap_or_default()
                    .iter()
                    .rev()
                    .take_while(|t| {
                        matches!(t.text, "async" | "const" | "unsafe" | "extern")
                            || t.class == Class::Literal
                    })
                    .last()
                    .map_or(token.start, |t| t.start);
                let handlers = if owner == Some("Form") {
                    source
                        .get(sig_start..end)
                        .and_then(|raw| syn::parse_str::<syn::Signature>(raw).ok())
                        .map_or_else(Vec::new, |sig| {
                            use rui_model::EventKind::*;
                            [Click, Change, Submit]
                                .into_iter()
                                .filter(|kind| {
                                    rui_compiler::event_signature_matches(&sig, *kind, takes_args)
                                })
                                .collect()
                        })
                } else {
                    Vec::new()
                };
                result.push(Function {
                    name: id.text,
                    signature,
                    open,
                    close,
                    receiver,
                    owner,
                    takes_args,
                    handlers,
                });
            }
            _ => {}
        }
    }
    result
}

fn field_methods(kind: Kind) -> Vec<Candidate> {
    let mut out = vec![
        Candidate::call("text", "text() -> &str", false),
        Candidate::call("set_text", "set_text(text: impl Into<String>)", true),
    ];
    if matches!(
        kind,
        Kind::Slider | Kind::ProgressBar | Kind::Checkbox | Kind::ComboBox | Kind::RadioButton
    ) {
        out.push(Candidate::call("value", "value() -> u8", false));
        out.push(Candidate::call("set_value", "set_value(value: u8)", true));
    }
    if kind == Kind::Checkbox {
        out.push(Candidate::call("checked", "checked() -> bool", false));
        out.push(Candidate::call(
            "set_checked",
            "set_checked(checked: bool)",
            true,
        ));
    }
    if matches!(kind, Kind::ComboBox | Kind::RadioButton) {
        out.push(Candidate::call("selected", "selected() -> &str", false));
    }
    out
}

fn component_methods(plan: &FormPlan, path: &[&str]) -> Option<Vec<Candidate>> {
    if path.ends_with(&["self", ".", "ui", "."]) {
        return Some(
            plan.children
                .iter()
                .filter_map(|n| Some(Candidate::plain(n.name.as_deref()?, n.kind.name())))
                .collect(),
        );
    }
    if let [.., "self", ".", "ui", ".", field, "."] = path
        && let Some(n) = plan
            .children
            .iter()
            .find(|n| n.name.as_deref() == Some(*field))
    {
        return Some(field_methods(n.kind));
    }
    None
}

#[derive(Clone, Copy)]
struct Binding<'a> {
    name: &'a str,
    ty: Option<&'a str>,
    parameter: bool,
}

impl Binding<'_> {
    fn candidate(self) -> Candidate {
        let kind = if self.parameter {
            "аргумент"
        } else {
            "локальная переменная"
        };
        let detail = self
            .ty
            .map_or_else(|| kind.to_owned(), |ty| format!("{kind}: {ty}"));
        Candidate::plain(self.name, &detail)
    }
}

fn type_name<'a>(mut tokens: impl Iterator<Item = Token<'a>>) -> Option<&'a str> {
    let first = tokens.find(|t| t.class == Class::Word && t.text != "mut")?;
    let mut name = first.text;
    while let (Some(sep), Some(segment)) = (tokens.next(), tokens.next()) {
        if sep.text != "::" || !self::name(segment.text) {
            break;
        }
        name = segment.text;
    }
    Some(name)
}

fn bindings<'a>(tokens: &[Token<'a>], decls: &[Function<'a>]) -> Vec<Binding<'a>> {
    #[derive(Default)]
    struct Scope<'a> {
        visible: Vec<Binding<'a>>,
        pending: Vec<Binding<'a>>,
    }
    let mut scopes = vec![Scope::default()];
    let mut boundary = 0;
    for (i, t) in tokens.iter().enumerate() {
        match t.text {
            "{" => {
                let mut scope = Scope::default();
                if let Some(f) = decls
                    .iter()
                    .rev()
                    .find(|f| f.open > boundary && f.close < i)
                    && tokens.get(f.close + 1..i).is_some_and(|tail| {
                        tail.is_empty()
                            || tail
                                .first()
                                .is_some_and(|t| matches!(t.text, "->" | "where"))
                    })
                {
                    for (n, pair) in tokens
                        .get(f.open + 1..f.close)
                        .unwrap_or_default()
                        .windows(2)
                        .enumerate()
                    {
                        if let [id, colon] = pair
                            && name(id.text)
                            && colon.text == ":"
                        {
                            let ty = type_name(
                                tokens.iter().take(f.close).skip(f.open + 3 + n).copied(),
                            );
                            scope.visible.push(Binding {
                                name: id.text,
                                ty,
                                parameter: true,
                            });
                        }
                    }
                }
                scopes.push(scope);
                boundary = i;
            }
            "}" => {
                if scopes.len() > 1 {
                    scopes.pop();
                }
                boundary = i;
            }
            ";" => {
                if let Some(scope) = scopes.last_mut() {
                    scope.visible.append(&mut scope.pending);
                }
                boundary = i;
            }
            "let" => {
                let mut next = tokens
                    .iter()
                    .skip(i + 1)
                    .skip_while(|t| matches!(t.text, "mut" | "ref"))
                    .copied();
                if let Some(id) = next.next().filter(|t| name(t.text) && t.text != "_")
                    && let Some(scope) = scopes.last_mut()
                {
                    let ty = if next.next().is_some_and(|t| t.text == ":") {
                        type_name(next)
                    } else {
                        None
                    };
                    scope.pending.push(Binding {
                        name: id.text,
                        ty,
                        parameter: false,
                    });
                }
            }
            _ => {}
        }
    }
    scopes
        .into_iter()
        .rev()
        .flat_map(|scope| scope.visible.into_iter().rev())
        .collect()
}

fn method_owner<'a>(path: &[&str], bindings: &[Binding<'a>]) -> Option<&'a str> {
    let [.., receiver, "."] = path else {
        return None;
    };
    if *receiver == "self" {
        return Some("Form");
    }
    bindings.iter().find(|b| b.name == *receiver)?.ty
}

fn event_members(path: &[&str], bindings: &[Binding<'_>]) -> Vec<Candidate> {
    let member_type = match path {
        [.., receiver, ".", "sender", "."]
            if matches!(
                bindings
                    .iter()
                    .find(|b| b.name == *receiver)
                    .and_then(|b| b.ty),
                Some("ClickEvent" | "ChangeEvent" | "SubmitEvent")
            ) =>
        {
            Some("DeclKey")
        }
        [.., receiver, ".", "modifiers", "."]
            if bindings
                .iter()
                .find(|b| b.name == *receiver)
                .and_then(|b| b.ty)
                == Some("ClickEvent") =>
        {
            Some("Modifiers")
        }
        _ => method_owner(path, bindings),
    };
    let members: &[(&str, &str)] = match member_type {
        Some("ClickEvent") => &[
            ("sender", "DeclKey · источник события"),
            ("frame", "u64 · кадр"),
            ("input", "u64 · номер ввода"),
            ("time", "f64 · время"),
            ("device", "Device · тип устройства"),
            ("modifiers", "Modifiers · клавиши-модификаторы"),
            ("position", "Option<[f32; 2]> · координаты"),
            ("button", "Option<PointerButton> · кнопка указателя"),
        ],
        Some("ChangeEvent") => &[
            ("sender", "DeclKey · источник события"),
            ("previous", "ChangeValue · прежнее значение"),
            ("value", "ChangeValue · новое значение"),
        ],
        Some("SubmitEvent") => &[
            ("sender", "DeclKey · источник события"),
            ("text", "String · отправленный текст"),
            ("frame", "u64 · кадр"),
            ("input", "u64 · номер ввода"),
        ],
        Some("DeclKey") => &[
            ("local", "String · имя элемента"),
            ("form", "String · имя формы"),
        ],
        Some("Modifiers") => &[
            ("shift", "bool"),
            ("ctrl", "bool"),
            ("alt", "bool"),
            ("command", "bool"),
        ],
        _ => &[],
    };
    members
        .iter()
        .map(|(name, detail)| Candidate::plain(name, detail))
        .collect()
}

fn rust_candidates(
    prefix: &[Token<'_>],
    plan: &FormPlan,
    decls: &[Function<'_>],
) -> Vec<Candidate> {
    let path: Vec<_> = prefix.iter().map(|t| t.text).collect();
    if let Some(candidates) = component_methods(plan, &path) {
        return candidates;
    }
    let locals = bindings(prefix, decls);
    if path.last() == Some(&".") {
        let mut out = event_members(&path, &locals);
        if path.ends_with(&["self", "."]) {
            out.extend([
                Candidate::plain("ui", "компоненты формы"),
                Candidate::plain("state", "состояние формы"),
            ]);
        }
        if let Some(owner) = method_owner(&path, &locals) {
            out.extend(
                decls
                    .iter()
                    .filter(|f| f.receiver && f.owner == Some(owner))
                    .map(|f| Candidate::call(f.name, &f.signature, f.takes_args)),
            );
        }
        return out;
    }
    if let [.., owner, "::"] = path.as_slice() {
        return decls
            .iter()
            .filter(|f| !f.receiver && f.owner == Some(*owner))
            .map(|f| Candidate::call(f.name, &f.signature, f.takes_args))
            .collect();
    }
    let mut out: Vec<_> = locals.into_iter().map(Binding::candidate).collect();
    out.extend(
        decls
            .iter()
            .filter(|f| !f.receiver && f.owner.is_none())
            .map(|f| Candidate::call(f.name, &f.signature, f.takes_args)),
    );
    out.extend(PRELUDE.iter().map(|s| Candidate::plain(s, "Rust prelude")));
    out.extend(
        KEYWORDS
            .split_whitespace()
            .map(|s| Candidate::plain(s, "ключевое слово Rust")),
    );
    out
}

fn rui_candidates(prefix: &[Token<'_>], source: &str, start: usize, rust: &str) -> Vec<Candidate> {
    let line = source
        .get(..start)
        .and_then(|s| s.rfind('\n'))
        .map_or(0, |i| i + 1);
    let at = prefix
        .iter()
        .rposition(|t| matches!(t.text, "{" | "}"))
        .map_or(0, |i| i + 1);
    let segment: Vec<_> = prefix
        .iter()
        .skip(at)
        .filter(|t| t.start >= line)
        .map(|t| t.text)
        .collect();
    let names = |tags: &[&str]| {
        tags.iter()
            .map(|tag| Candidate::plain(tag, "элемент RUI"))
            .collect::<Vec<_>>()
    };
    let depth = prefix.iter().fold(0_usize, |n, t| match t.text {
        "{" => n + 1,
        "}" => n.saturating_sub(1),
        _ => n,
    });
    let mut stack = Vec::new();
    let mut parent = "";
    for token in prefix {
        match token.text {
            "{" => stack.push(parent),
            "}" => {
                stack.pop();
            }
            name if TAGS.contains(&name) || name == "CheckBox" => parent = name,
            _ => {}
        }
    }
    let indented = depth == 0
        && prefix.first().is_some_and(|t| t.text == "Window")
        && !prefix.iter().any(|t| t.text == "{");
    let owner = if indented {
        let pad = source
            .get(line..start)
            .unwrap_or_default()
            .chars()
            .take_while(|c| c.is_whitespace())
            .count();
        source
            .get(..line)
            .unwrap_or_default()
            .lines()
            .rev()
            .find_map(|s| {
                let content = s.trim_start();
                (s.len() - content.len() < pad && !content.starts_with("//"))
                    .then(|| content.split_whitespace().next())
                    .flatten()
            })
    } else {
        None
    };
    let canvas = stack.last() == Some(&"Canvas") || owner == Some("Canvas");
    let Some(tag) = segment.first().copied() else {
        if let Some(tag) = owner {
            match tag {
                "Button" => return names(&["OnClick"]),
                "TextBox" | "PasswordBox" => return names(&["OnChange", "OnSubmit"]),
                "CheckBox" | "Checkbox" | "Slider" | "ComboBox" | "RadioButton" => {
                    return names(&["OnChange"]);
                }
                "Window" | "Row" | "Column" | "ScrollArea" | "Scroll" | "Grid" | "Canvas"
                | "Center" | "Panel" | "Split" | "View" | "Tabs" => {}
                _ => return Vec::new(),
            }
        }
        return if depth == 0 && owner.is_none() {
            if prefix.is_empty() {
                names(&["Window"])
            } else {
                Vec::new()
            }
        } else {
            let mut tags = names(TAGS);
            if canvas {
                tags.retain(|c| {
                    !matches!(
                        c.label.as_str(),
                        "Column" | "Row" | "Grid" | "ScrollArea" | "Canvas"
                    )
                });
            }
            tags
        };
    };
    use rui_model::EventKind;
    let change = matches!(
        tag,
        "TextBox" | "PasswordBox" | "Checkbox" | "CheckBox" | "Slider" | "ComboBox" | "RadioButton"
    );
    let event = if tag == "OnClick" {
        Some(EventKind::Click)
    } else if tag == "OnChange" {
        Some(EventKind::Change)
    } else if tag == "OnSubmit" {
        Some(EventKind::Submit)
    } else if segment.ends_with(&["->"]) || segment.ends_with(&["on_click", "="]) {
        if tag != "Button" {
            return Vec::new();
        }
        Some(EventKind::Click)
    } else if segment.ends_with(&["on_change", "="]) {
        if !change {
            return Vec::new();
        }
        Some(EventKind::Change)
    } else if segment.ends_with(&["on_submit", "="]) {
        if !matches!(tag, "TextBox" | "PasswordBox") {
            return Vec::new();
        }
        Some(EventKind::Submit)
    } else {
        None
    };
    if let Some(kind) = event {
        let tokens: Vec<_> = lex(rust, true)
            .into_iter()
            .filter(|t| t.class != Class::Comment)
            .collect();
        return functions(&tokens, rust)
            .into_iter()
            .filter(|f| f.handlers.contains(&kind))
            .map(|f| {
                let mut c = Candidate::plain(f.name, &f.signature);
                if f.takes_args {
                    c.insert = format!("{}(event)", f.name);
                }
                c
            })
            .collect();
    }
    if tag == "Panel" && segment.ends_with(&["dock", "="]) {
        return names(&["none", "left", "right", "top", "bottom"]);
    }
    if tag == "Divider" && segment.ends_with(&["orientation", "="]) {
        return names(&["horizontal", "vertical"]);
    }
    if matches!(tag, "Row" | "Column") {
        if segment.ends_with(&["align", "="]) {
            return names(&["start", "center", "end", "stretch"]);
        }
        if segment.ends_with(&["justify", "="]) {
            return names(&["start", "center", "end", "space_between"]);
        }
    }
    if tag == "Center" && (segment.ends_with(&["x", "="]) || segment.ends_with(&["y", "="])) {
        return names(&["start", "center", "end"]);
    }
    if ["checked", "enabled", "visible"]
        .iter()
        .any(|key| segment.ends_with(&[key, "="]))
    {
        return names(&["true", "false"]);
    }
    if segment.ends_with(&["width", "="]) {
        return names(&["fill", "auto"]);
    }
    if segment.last() == Some(&"=") || segment.contains(&"->") || segment.contains(&"on_click") {
        return Vec::new();
    }
    let props: &[&str] = match tag {
        "Window" => &["title", "size"],
        "Canvas" => &["width", "height", "size", "padding"],
        "Divider" => &["orientation", "length"],
        "Center" => &["x", "y", "gap", "padding"],
        "Column" | "Row" => &["gap", "padding", "align", "justify"],
        "Panel" => &["dock", "gap", "padding"],
        "Menu" => &["title", "gap", "padding"],
        "MenuBar" | "ToolBar" => &["gap", "padding"],
        "Split" => &["ratio", "gap", "padding"],
        "View" | "Tabs" => &["active", "gap", "padding"],
        "Grid" => &["columns", "gap", "padding"],
        "ScrollArea" | "Scroll" => &["height", "gap", "padding"],
        "PasswordBox" => &["placeholder", "width", "on_change", "on_submit"],
        "TextBox" => &["placeholder", "text", "width", "on_change", "on_submit"],
        "Checkbox" | "CheckBox" => &["checked", "text", "width", "on_change"],
        "Slider" | "ComboBox" | "RadioButton" => &["value", "text", "width", "on_change"],
        "ProgressBar" => &["value", "text", "width"],
        "Button" => &["on_click", "text", "width"],
        "Image" | "Label" => &["text", "width"],
        _ => &[],
    };
    let mut props = props.to_vec();
    if indented {
        props.retain(|p| !p.starts_with("on_"));
        if tag == "Window" {
            props.extend(["gap", "padding"]);
        }
    }
    let group = matches!(
        tag,
        "Column"
            | "Row"
            | "Grid"
            | "ScrollArea"
            | "Scroll"
            | "Canvas"
            | "Window"
            | "Center"
            | "Panel"
            | "Split"
            | "View"
            | "Tabs"
    );
    if !props.is_empty() && !group && tag != "Divider" {
        props.extend(["enabled", "visible"]);
        if canvas {
            props.extend(["x", "y", "position", "height", "size"]);
        }
        if matches!(tag, "Button" | "Label") {
            props.extend(["color", "font_size"]);
        }
        if tag == "Button" {
            props.extend(["background", "radius"]);
        }
    }
    let shorthand = segment
        .get(1..)
        .unwrap_or_default()
        .iter()
        .take(2)
        .any(|s| s.starts_with('"'));
    props
        .iter()
        .filter(|prop| {
            !segment.windows(2).any(|p| p == [**prop, "="])
                && !(shorthand && matches!(**prop, "text" | "title"))
        })
        .map(|prop| Candidate::property(prop))
        .collect()
}

pub struct Hint {
    pub range: Range<usize>,
    pub candidates: Vec<Candidate>,
    pub signature: Option<String>,
    pub trigger: bool,
}

fn signature(prefix: &[Token<'_>], plan: &FormPlan, decls: &[Function<'_>]) -> Option<String> {
    let mut unmatched = Vec::new();
    for (i, t) in prefix.iter().enumerate() {
        match t.text {
            "(" | "[" | "{" => unmatched.push((i, t.text)),
            ")" | "]" | "}"
                if unmatched.last().is_some_and(|(_, open)| {
                    matches!((*open, t.text), ("(", ")") | ("[", "]") | ("{", "}"))
                }) =>
            {
                unmatched.pop();
            }
            _ => {}
        }
    }
    let (open, "(") = *unmatched.last()? else {
        return None;
    };
    let name_at = open.checked_sub(1)?;
    let fname = prefix.get(name_at)?.text;
    let path: Vec<_> = prefix.get(..name_at)?.iter().map(|t| t.text).collect();
    if path.last() == Some(&"!") || path.last() == Some(&"fn") {
        return None;
    }
    if let Some(methods) = component_methods(plan, &path) {
        return methods
            .into_iter()
            .find(|m| m.label == fname)
            .map(|m| m.detail);
    }
    let receiver = path.last() == Some(&".");
    let owner = if receiver {
        Some(method_owner(&path, &bindings(prefix, decls))?)
    } else if let [.., owner, "::"] = path.as_slice() {
        Some(*owner)
    } else {
        None
    };
    decls
        .iter()
        .find(|f| f.name == fname && f.receiver == receiver && f.owner == owner)
        .map(|f| f.signature.clone())
}

pub fn analyze(
    source: &str,
    caret: usize,
    rust: bool,
    plan: &FormPlan,
    rust_source: &str,
) -> Option<Hint> {
    let offset = source
        .char_indices()
        .nth(caret)
        .map_or(source.len(), |(i, _)| i);
    let tokens = lex(source, rust);
    if tokens.iter().any(|t| {
        matches!(t.class, Class::Comment | Class::Literal)
            && t.start < offset
            && (offset < t.end || (offset == t.end && !t.closed))
    }) {
        return None;
    }
    let begin = source.get(..offset)?.trim_end_matches(word).len();
    let end = offset
        + source
            .get(offset..)?
            .find(|c| !word(c))
            .unwrap_or(source.len() - offset);
    let prefix = source.get(begin..offset)?;
    let preceding: Vec<_> = tokens
        .iter()
        .copied()
        .take_while(|t| t.end <= begin)
        .filter(|t| t.class != Class::Comment)
        .collect();
    let full: Vec<_> = tokens
        .iter()
        .copied()
        .filter(|t| t.class != Class::Comment)
        .collect();
    let (mut candidates, signature) = if rust {
        let decls = functions(&full, source);
        let before_caret: Vec<_> = full
            .iter()
            .copied()
            .take_while(|t| t.end <= offset)
            .collect();
        (
            rust_candidates(&preceding, plan, &decls),
            signature(&before_caret, plan, &decls),
        )
    } else {
        (rui_candidates(&preceding, source, begin, rust_source), None)
    };
    let mut seen = std::collections::BTreeSet::new();
    let after_word = source.get(end..)?.trim_start();
    candidates.retain(|c| {
        let expands = (c.insert.ends_with(')') && !after_word.starts_with('('))
            || (c.insert.ends_with('=') && !after_word.starts_with('='));
        c.label.starts_with(prefix)
            && (c.label != prefix || expands)
            && seen.insert(c.label.clone())
    });
    candidates.truncate(8);
    let before_cursor = source.get(..offset)?;
    let trigger = if rust {
        !prefix.is_empty() || before_cursor.ends_with('.') || before_cursor.ends_with("::")
    } else {
        !prefix.is_empty()
            || before_cursor.ends_with('=')
            || before_cursor.trim_end().ends_with("->")
    };
    Some(Hint {
        range: begin..end,
        candidates,
        signature,
        trigger,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    const FORM: &str = r#"Window Main "Пример" {
    Column {
        TextBox username
        Checkbox enabled "Доступно"
        Button save "Сохранить"
    }
}"#;

    fn at(marked: &str, rust: bool, handlers: &str) -> Option<(String, Hint)> {
        let (before, after) = marked.split_once('¦')?;
        let source = format!("{before}{after}");
        let plan = crate::parse(FORM).ok()?;
        let hint = analyze(&source, before.chars().count(), rust, &plan, handlers)?;
        Some((source, hint))
    }

    fn hints(marked: &str, rust: bool, handlers: &str) -> Vec<String> {
        at(marked, rust, handlers)
            .map(|(_, hint)| hint.candidates.into_iter().map(|c| c.label).collect())
            .unwrap_or_default()
    }

    #[test]
    fn indent_events() {
        assert_eq!(
            hints("Window main\n    Button save\n        On¦", false, ""),
            ["OnClick"]
        );
        assert_eq!(
            hints(
                "Window main\n    Button save\n        OnClick sa¦",
                false,
                "impl Form { fn save(&mut self){} }"
            ),
            ["save"]
        );
        assert!(
            hints("Window main\n    Row\n        Bu¦", false, "").contains(&"Button".to_owned())
        );
    }
    #[test]
    fn completes_rust_keywords_and_incomplete_user_functions() {
        let code =
            "fn format_name(name: &str, age: u32) -> String { todo!() }\nfn main() { for¦\n}";
        assert!(hints(code, true, "").contains(&"format_name".to_owned()));
        assert_eq!(hints("fn main() { mat¦", true, ""), ["match"]);
        assert_eq!(
            hints(
                "impl State { fn reset() {} }\nfn main() { State::re¦",
                true,
                ""
            ),
            ["reset"]
        );
        assert!(
            hints("impl State { fn reset() {} }\nfn main() { re¦", true, "")
                .iter()
                .all(|n| n != "reset")
        );
    }

    #[test]
    fn respects_bindings_and_their_scope() {
        let code = "fn run(visible_arg: usize) { let visible_name = 0; { let hidden = 1; } vi¦ }";
        assert_eq!(hints(code, true, ""), ["visible_name", "visible_arg"]);
        assert!(hints(&code.replace("vi¦", "hid¦"), true, "").is_empty());
        assert_eq!(
            hints(
                "fn test() { let outer = { let hidden = 1; hidden }; out¦ }",
                true,
                ""
            ),
            ["outer"]
        );
    }

    #[test]
    fn suggests_only_the_matching_members_and_shows_signatures() -> io::Result<()> {
        assert_eq!(hints("self.ui.en¦", true, ""), ["enabled"]);
        assert_eq!(hints("self.ui.enabled.set_c¦", true, ""), ["set_checked"]);
        assert!(hints("self.ui.username.set_c¦", true, "").is_empty());
        assert!(
            hints(
                "impl State { fn reset(&mut self) {} } impl Form { fn act(&mut self) { self.re¦",
                true,
                ""
            )
            .is_empty()
        );
        let (_, hint) = at("self.ui.enabled.set_checked(¦", true, "")
            .ok_or_else(|| io::Error::other("no hint"))?;
        assert_eq!(
            hint.signature.as_deref(),
            Some("set_checked(checked: bool)")
        );
        let (_, hint) = at(
            "fn combine(a: i32, b: i32) -> i32 { a + b }\nfn f() { combine((1 + 2), ¦",
            true,
            "",
        )
        .ok_or_else(|| io::Error::other("no hint"))?;
        assert_eq!(
            hint.signature.as_deref(),
            Some("combine(a: i32, b: i32) -> i32")
        );
        Ok(())
    }

    #[test]
    fn resolves_methods_of_typed_locals() -> io::Result<()> {
        let code = "impl Model { fn save(&mut self, n: u8) {} } impl Other { fn save_all(&self) {} } fn act(model: &mut Model) { model.sa¦";
        assert_eq!(hints(code, true, ""), ["save"]);
        let code = code.replace("model.sa¦", "model.save(¦");
        let (_, hint) = at(&code, true, "").ok_or_else(|| io::Error::other("no hint"))?;
        assert_eq!(hint.signature.as_deref(), Some("save(&mut self, n: u8)"));
        Ok(())
    }

    #[test]
    fn completes_rui_components_properties_values_and_real_handlers() {
        let rust = "impl Other { fn save_other(&mut self) {} }\nimpl Form {
            fn save(&mut self, e: rui_runtime::ClickEvent) {}
            fn save_count(&mut self, e: u8) {}
            fn reset(&mut self) {}
        }";
        assert_eq!(hints("Wi¦", false, rust), ["Window"]);
        assert_eq!(
            hints("Window Main {\n Column {\n Che¦", false, rust),
            ["Checkbox"]
        );
        assert_eq!(hints("TextBox user wi¦", false, rust), ["width"]);
        assert_eq!(
            hints("Checkbox active checked=¦", false, rust),
            ["true", "false"]
        );
        assert_eq!(hints("Label \"Привет\" width=f¦", false, rust), ["fill"]);
        assert_eq!(hints("Button save -> sa¦", false, rust), ["save"]);
        assert_eq!(hints("Button reset on_click=re¦", false, rust), ["reset"]);
        assert!(hints("Label save -> sa¦", false, rust).is_empty());
        assert!(hints("Checkbox active checked=true ch¦", false, rust).is_empty());
    }

    #[test]
    fn suggests_the_right_typed_form_handler() {
        let rust = "impl Form {
            fn apply_change(&mut self, e: rui_runtime::ChangeEvent) {}
            fn apply_invalid(&mut self, e: ChangeEvent<String>) {}
            fn apply_submit(&mut self, e: rui_runtime::SubmitEvent) {}
        }";
        assert_eq!(
            hints("TextBox name on_change=app¦", false, rust),
            ["apply_change"]
        );
        assert_eq!(
            hints(
                "TextBox name on_change=apply_change(event) on_s¦",
                false,
                rust
            ),
            ["on_submit"]
        );
        assert_eq!(
            hints("TextBox name on_submit=app¦", false, rust),
            ["apply_submit"]
        );
        assert!(hints("Slider volume on_submit=app¦", false, rust).is_empty());
    }

    #[test]
    fn completes_event_payload_fields_for_any_parameter_name() {
        assert_eq!(
            hints(
                "impl Form { fn clicked(&mut self, e: rui_runtime::ClickEvent) { e.mo¦",
                true,
                ""
            ),
            ["modifiers"]
        );
        assert_eq!(
            hints(
                "impl Form { fn clicked(&mut self, e: rui_runtime::ClickEvent) { e.modifiers.ct¦",
                true,
                ""
            ),
            ["ctrl"]
        );
        assert_eq!(
            hints(
                "impl Form { fn changed(&mut self, change: rui_runtime::ChangeEvent) { change.pr¦",
                true,
                ""
            ),
            ["previous"]
        );
        assert_eq!(
            hints(
                "impl Form { fn save(&mut self, submitted: &rui_runtime::SubmitEvent) { submitted.te¦",
                true,
                ""
            ),
            ["text"]
        );
        assert_eq!(
            hints(
                "impl Form { fn save(&mut self, submitted: rui_runtime::SubmitEvent) { submitted.sender.¦",
                true,
                ""
            ),
            ["local", "form"]
        );
        assert!(
            hints("impl Form { fn save(&mut self, e: rui_runtime::SubmitEvent) { let e: u8 = 0; e.te¦", true, "").is_empty()
        );
    }

    #[test]
    fn ignores_comments_strings_and_keeps_rust_lifetimes() {
        for code in [
            "// fn som¦",
            "/* a /* nested */ som¦",
            "let x = r#\"som¦\"#;",
            "let x = \"som¦\";",
        ] {
            assert!(at(code, true, "").is_none(), "{code}");
        }
        assert_eq!(
            hints("fn show<'a>(name: &'a str) { nam¦ }", true, ""),
            ["name"]
        );
        assert!(at("Label \"при¦", false, "").is_none());
    }

    #[test]
    fn replacement_is_unicode_safe_and_keeps_existing_delimiters() -> io::Result<()> {
        let (mut text, hint) = at("Label \"Привет\" wi¦dth=fill", false, "")
            .ok_or_else(|| io::Error::other("no hint"))?;
        let width = hint
            .candidates
            .first()
            .ok_or_else(|| io::Error::other("no property"))?;
        assert_eq!(
            width.apply(&mut text, hint.range),
            Some("Label \"Привет\" width".chars().count())
        );
        assert_eq!(text, "Label \"Привет\" width=fill");

        let (mut text, hint) = at("self.ui.enabled.set_c¦hecked(true)", true, "")
            .ok_or_else(|| io::Error::other("no hint"))?;
        let method = hint
            .candidates
            .first()
            .ok_or_else(|| io::Error::other("no method"))?;
        assert!(method.apply(&mut text, hint.range).is_some());
        assert_eq!(text, "self.ui.enabled.set_checked(true)");

        let (mut text, hint) =
            at("self.ui.enabled.set_c¦", true, "").ok_or_else(|| io::Error::other("no hint"))?;
        let method = hint
            .candidates
            .first()
            .ok_or_else(|| io::Error::other("no method"))?;
        assert_eq!(
            method.apply(&mut text, hint.range),
            Some("self.ui.enabled.set_checked(".chars().count())
        );
        assert_eq!(text, "self.ui.enabled.set_checked()");
        Ok(())
    }

    #[test]
    fn canvas_properties_are_scoped() {
        let start = "Window Demo { Canvas { Button save po¦";
        assert_eq!(hints(start, false, ""), ["position"]);
        assert!(hints("Window Demo { Row { Button save po¦", false, "").is_empty());
    }

    #[test]
    fn styles_follow_the_buffer_language() {
        use Highlight::*;
        let source = "Grid CheckBox width=fill on_change=edited match u64";
        let colors = |rust| highlights(source, rust).map(|(_, c)| c).collect::<Vec<_>>();
        assert_eq!(colors(false), [Type, Type, Property, Value, Event]);
        assert_eq!(colors(true), [Keyword, Type]);
    }

    #[test]
    fn styles_preserve_literal_and_comment_boundaries() {
        let source = "я r#\"// fn\"# /* a /* b */ c */ 'ж' // конец";
        let spans: Vec<_> = highlights(source, true)
            .map(|(range, color)| (source.get(range), color))
            .collect();
        assert_eq!(
            spans,
            [
                (Some("r#\"// fn\"#"), Highlight::String),
                (Some("/* a /* b */ c */"), Highlight::Comment),
                (Some("'ж'"), Highlight::String),
                (Some("// конец"), Highlight::Comment),
            ]
        );
    }
}
