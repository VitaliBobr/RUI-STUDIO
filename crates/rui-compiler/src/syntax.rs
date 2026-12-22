//! Positions in this module are byte offsets in the original UTF-8 document.
//! Comments and whitespace stay in the source and are never regenerated.
use super::{Diagnostic, error, quote, valid_name};
use rui_model::{Container, FormPlan, Kind, Layout, MAX_NODES, MAX_SOURCE, Node};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

mod indent;
pub use indent::convert;
type Result<T> = std::result::Result<T, Diagnostic>;
#[derive(Clone, Debug)]
struct Token<'a> {
    raw: &'a str,
    span: Range<usize>,
    line: usize,
}
impl Token<'_> {
    fn fail(&self, code: &'static str, text: &str) -> Diagnostic {
        error(self.line, code, text)
    }
    fn string(&self) -> Result<String> {
        let s = self
            .raw
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .ok_or_else(|| self.fail("E001", "Нужна строка в кавычках"))?;
        let mut out = String::new();
        let mut it = s.chars();
        while let Some(c) = it.next() {
            if c == '\\' {
                out.push(match it.next() {
                    Some('n') => '\n',
                    Some('t') => '\t',
                    Some('r') => '\r',
                    Some(c @ ('"' | '\\')) => c,
                    _ => return Err(self.fail("E001", "Недопустимая escape-последовательность")),
                });
            } else {
                out.push(c);
            }
        }
        Ok(out)
    }
}
fn tokens(source: &str) -> Result<Vec<Token<'_>>> {
    if source.len() > MAX_SOURCE {
        return Err(error(1, "G001", "Файл больше 256 КиБ"));
    }
    let mut list = Vec::new();
    let mut depth = 0u32;
    let mut tail = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut line = 1;
    while let Some(first) = tail.chars().next() {
        let start = source.len() - tail.len();
        if first == '\n' {
            line += 1;
        }
        if matches!(first, ' ' | '\t' | '\n' | '\r') {
            tail = tail.get(1..).unwrap_or_default();
            continue;
        }
        if tail.starts_with("//") {
            tail = tail
                .find('\n')
                .and_then(|i| tail.get(i..))
                .unwrap_or_default();
            continue;
        }
        let len = match first {
            '"' => {
                let mut escaped = false;
                let mut end = None;
                for (i, c) in tail.char_indices().skip(1) {
                    if c < ' ' {
                        return Err(error(
                            line,
                            "E001",
                            "Незакрытая строка или управляющий символ",
                        ));
                    }
                    if escaped {
                        escaped = false;
                        continue;
                    }
                    if c == '"' {
                        end = Some(i + 1);
                        break;
                    }
                    escaped = c == '\\';
                }
                end.ok_or_else(|| error(line, "E001", "Нет закрывающей кавычки"))?
            }
            '{' => {
                depth += 1;
                if depth > 12 {
                    return Err(error(line, "E004", "Вложенность больше 12"));
                }
                1
            }
            '}' => {
                depth = depth.saturating_sub(1);
                1
            }
            '-' if tail.starts_with("->") => 2,
            '-' | '#' => {
                1 + tail
                    .bytes()
                    .skip(1)
                    .take_while(|b| b.is_ascii_hexdigit())
                    .count()
            }
            c if c.is_ascii_alphanumeric() || c == '_' => tail
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                .count(),
            _ => first.len_utf8(),
        };
        let (raw, rest) = tail.split_at(len);
        list.push(Token {
            raw,
            span: start..start + len,
            line,
        });
        tail = rest;
    }
    Ok(list)
}

struct Property<'a> {
    value: Token<'a>,
    span: Range<usize>,
}
struct Element<'a> {
    tag: Token<'a>,
    name: Option<Token<'a>>,
    props: BTreeMap<&'a str, Property<'a>>,
    children: Vec<Element<'a>>,
    end: usize,
    close: Option<usize>,
    insert: usize,
}
impl<'a> Element<'a> {
    fn put(&mut self, key: &'a str, start: usize, t: Token<'a>) -> Result<()> {
        if self.props.contains_key(key) {
            return Err(t.fail("E021", "Свойство указано дважды"));
        }
        if t.raw == "bind" || t.raw == "sync" {
            return Err(t.fail("E005", "Привязки данных не поддерживаются"));
        }
        if matches!(key, "on_click" | "on_change" | "on_submit") && !valid_name(t.raw) {
            return Err(t.fail("E013", "Недопустимое имя обработчика"));
        }
        self.end = t.span.end;
        self.props.insert(
            key,
            Property {
                span: start..t.span.end,
                value: t,
            },
        );
        Ok(())
    }
    fn value(&self, k: &str) -> Option<&Token<'a>> {
        self.props.get(k).map(|p| &p.value)
    }
    fn check(&self, keys: &[&str]) -> Result<()> {
        for (k, v) in &self.props {
            if !keys.contains(k) {
                return Err(v.value.fail(
                    if matches!(*k, "x" | "y") {
                        "E023"
                    } else {
                        "E020"
                    },
                    &format!("Свойство {k} недоступно для {}", self.tag.raw),
                ));
            }
        }
        Ok(())
    }
    fn number(&self, k: &str) -> Result<u8> {
        let Some(v) = self.value(k) else {
            return Ok(0);
        };
        v.raw
            .parse::<u8>()
            .ok()
            .filter(|n| *n <= 96)
            .ok_or_else(|| v.fail("E022", "Ожидается целое число 0…96"))
    }
    fn extent(&self, key: &str) -> Result<Option<u16>> {
        self.value(key)
            .map(|t| {
                t.raw
                    .parse::<u16>()
                    .ok()
                    .filter(|v| (1..=8192).contains(v))
                    .ok_or_else(|| t.fail("E022", "Размер должен быть от 1 до 8192"))
            })
            .transpose()
    }
    fn rgb(&self, key: &str) -> Result<Option<u32>> {
        self.value(key)
            .map(|t| {
                t.raw
                    .strip_prefix('#')
                    .filter(|hex| hex.len() == 6)
                    .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                    .ok_or_else(|| t.fail("E022", "Ожидается цвет #RRGGBB"))
            })
            .transpose()
    }
    fn node(&self, canvas: bool) -> Result<Node> {
        let check = |keys: &[&str]| {
            let mut allowed = keys.to_vec();
            allowed.extend(["enabled", "visible"]);
            if canvas {
                allowed.extend(["x", "y", "height"]);
            }
            match self.tag.raw {
                "Button" => allowed.extend(["background", "color", "radius", "font_size"]),
                "Label" => allowed.extend(["color", "font_size"]),
                _ => {}
            }
            self.check(&allowed)
        };
        if !self.children.is_empty() {
            return Err(self
                .tag
                .fail("E011", "Вложенные элементы здесь недопустимы"));
        }
        let kind = match self.tag.raw {
            "Image" => {
                check(&["text", "width"])?;
                Kind::Image
            }
            "ComboBox" | "RadioButton" => {
                check(&["text", "value", "width", "on_change"])?;
                if self.tag.raw == "ComboBox" {
                    Kind::ComboBox
                } else {
                    Kind::RadioButton
                }
            }
            "Label" => {
                check(&["text", "width"])?;
                Kind::Label
            }
            "PasswordBox" => {
                check(&["placeholder", "width", "on_change", "on_submit"])?;
                Kind::PasswordBox
            }
            "TextBox" => {
                check(&["text", "placeholder", "width", "on_change", "on_submit"])?;
                Kind::TextBox
            }
            "Checkbox" | "CheckBox" => {
                check(&["text", "checked", "width", "on_change"])?;
                Kind::Checkbox
            }
            "Slider" | "ProgressBar" => {
                if self.tag.raw == "Slider" {
                    check(&["text", "value", "width", "on_change"])?;
                    Kind::Slider
                } else {
                    check(&["text", "value", "width"])?;
                    Kind::ProgressBar
                }
            }
            "Button" => {
                check(&["text", "width", "on_click"])?;
                Kind::Button
            }
            _ => {
                return Err(self.tag.fail("E011", "Неизвестный компонент колонки"));
            }
        };
        let mut node = Node::new(kind);
        let flag = |key| {
            self.value(key).map_or(Ok(true), |t| match t.raw {
                "true" => Ok(true),
                "false" => Ok(false),
                _ => Err(t.fail("E022", "Ожидается true или false")),
            })
        };
        node.enabled = flag("enabled")?;
        node.visible = flag("visible")?;
        node.color = self.rgb("color")?;
        node.background = self.rgb("background")?;
        if self.value("radius").is_some() {
            node.radius = Some(self.number("radius")?);
        }
        if let Some(t) = self.value("font_size") {
            let size = self.number("font_size")?;
            if size == 0 {
                return Err(t.fail("E022", "Размер шрифта должен быть положительным"));
            }
            node.font_size = Some(size);
        }
        node.name = self.name.as_ref().map(|t| t.raw.to_owned());
        node.text = self
            .value("text")
            .map(Token::string)
            .transpose()?
            .unwrap_or_default();
        node.placeholder = self
            .value("placeholder")
            .map(Token::string)
            .transpose()?
            .unwrap_or_default();
        if let Some(t) = self.value("checked") {
            node.value = match t.raw {
                "true" => 1,
                "false" => 0,
                _ => return Err(t.fail("E022", "Ожидается true или false")),
            };
        }
        if let Some(t) = self.value("value") {
            node.value = t
                .raw
                .parse::<u8>()
                .ok()
                .filter(|v| *v <= 100)
                .ok_or_else(|| t.fail("E022", "Ожидается целое число от 0 до 100"))?;
        }
        if matches!(kind, Kind::ComboBox | Kind::RadioButton) {
            let len = node.text.split('|').count();
            if len > 101
                || node.text.split('|').any(|s| s.trim().is_empty())
                || usize::from(node.value) >= len
            {
                return Err(self.tag.fail(
                    "E022",
                    "Укажите от 1 до 101 вариантов через | и индекс от нуля в пределах списка",
                ));
            }
        }
        if kind == Kind::Image
            && !node.text.is_empty()
            && (!node.text.starts_with("89504e470d0a1a0a")
                || !node.text.len().is_multiple_of(2)
                || !node.text.bytes().all(|c| c.is_ascii_hexdigit()))
        {
            return Err(self.tag.fail("E022", "Нужны данные PNG в hex"));
        }
        let event = |key| {
            self.value(key).map(|t| rui_model::EventBinding {
                handler: t.raw.into(),
                typed: t.span.len() > t.raw.len(),
            })
        };
        if let Some(binding) = event("on_click") {
            node.typed = binding.typed;
            node.handler = Some(binding.handler);
        }
        node.on_change = event("on_change");
        node.on_submit = event("on_submit");
        if canvas {
            let coordinate = |key| {
                self.value(key).map_or(Ok(0), |t| {
                    t.raw
                        .parse::<i16>()
                        .map_err(|_| t.fail("E022", "Ожидается целая координата i16"))
                })
            };
            node.canvas = true;
            node.x = coordinate("x")?;
            node.y = coordinate("y")?;

            if !self.value("height").is_some_and(|t| t.raw == "auto") {
                node.height = self.extent("height")?;
            }
        }
        if let Some(t) = self.value("width") {
            node.fill = match t.raw {
                "fill" => true,
                "auto" => false,
                _ if canvas => {
                    node.width = self.extent("width")?;
                    false
                }
                _ => return Err(t.fail("E022", "Поддержаны width=fill и width=auto")),
            };
        }
        Ok(node)
    }
}

struct Parser<'a> {
    input: std::vec::IntoIter<Token<'a>>,
    last: usize,
}
impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Token<'a>> {
        self.input.as_slice().first()
    }
    fn is(&self, s: &str) -> bool {
        self.peek().is_some_and(|t| t.raw == s)
    }
    fn take(&mut self) -> Result<Token<'a>> {
        let t = self.input.next().ok_or_else(|| {
            error(
                self.last,
                "E003",
                "Не хватает закрывающей скобки или значения",
            )
        })?;
        self.last = t.line;
        Ok(t)
    }
    fn need(&mut self, key: &str, line: usize) -> Result<Token<'a>> {
        let t = self.take()?;
        if t.raw != key || t.line != line {
            return Err(t.fail("E002", &format!("Ожидается «{key}»")));
        }
        Ok(t)
    }
    fn property(&mut self, e: &mut Element<'a>, sep: &str) -> Result<()> {
        let key = self.take()?;
        self.need(sep, key.line)?;
        let value = self.take()?;
        if value.line != key.line || value.raw == "}" {
            return Err(key.fail("E002", "Требуется значение свойства"));
        }
        if value.raw.starts_with('-') && !matches!(key.raw, "x" | "y" | "position") {
            return Err(value.fail("E022", "Отрицательный размер недопустим"));
        }
        if matches!(key.raw, "size" | "position") {
            let (a, b) = if key.raw == "size" {
                ("width", "height")
            } else {
                ("x", "y")
            };
            self.need(",", key.line)?;
            let second = self.take()?;
            if second.line != key.line {
                return Err(second.fail("E002", "Требуются два значения в одной строке"));
            }
            e.put(a, key.span.start, value)?;
            return e.put(b, second.span.start, second);
        }
        let value = if matches!(key.raw, "on_click" | "on_change" | "on_submit") {
            self.event(value)?
        } else {
            value
        };
        e.put(key.raw, key.span.start, value)
    }
    fn event(&mut self, mut method: Token<'a>) -> Result<Token<'a>> {
        let bad = || error(method.line, "E025", "Разрешён только аргумент (event)");
        if self.is("(") {
            self.take()?;
            if !self.is("event") {
                return Err(bad());
            }
            self.take()?;
            if !self.is(")") {
                return Err(bad());
            }
            let end = self.take()?;
            if end.line != method.line {
                return Err(bad());
            }
            method.span.end = end.span.end;
        }
        if self.is(";") || self.is("(") {
            return Err(bad());
        }
        Ok(method)
    }
    fn element(&mut self) -> Result<Element<'a>> {
        let tag = self.take()?;
        let line = tag.line;
        let mut e = Element {
            end: tag.span.end,
            insert: tag.span.end,
            tag,
            name: None,
            props: BTreeMap::new(),
            children: vec![],
            close: None,
        };
        if let Some(t) = self.peek()
            && t.line == line
            && t.raw.starts_with(|c: char| c.is_ascii_alphabetic())
            && self.input.as_slice().get(1).is_none_or(|t| t.raw != "=")
        {
            let t = self.take()?;
            if !if e.tag.raw == "Window" {
                valid_name(t.raw)
                    || t.raw.starts_with(|c: char| c.is_ascii_uppercase())
                        && t.raw.bytes().all(|c| c.is_ascii_alphanumeric())
                        && t.raw != "Self"
            } else {
                valid_name(t.raw)
            } {
                return Err(t.fail("E013", "Недопустимое или зарезервированное имя"));
            }
            e.end = t.span.end;
            e.name = Some(t);
        }
        if let Some(t) = self.peek()
            && t.line == line
            && t.raw.starts_with('"')
        {
            if t.span.start == e.end {
                return Err(t.fail("E002", "Перед строкой нужен пробел"));
            }
            let key = match e.tag.raw {
                "Window" => "title",
                "Image" | "RadioButton" | "ComboBox" | "Slider" | "ProgressBar" | "Checkbox"
                | "CheckBox" | "Button" | "Label" => "text",
                _ => return Err(t.fail("E020", "Неожиданный текст в заголовке")),
            };
            let t = self.take()?;
            e.put(key, t.span.start, t)?;
        }
        while let Some(t) = self.peek()
            && t.line == line
            && t.raw.starts_with(|c: char| c.is_ascii_lowercase())
        {
            if t.span.start == e.end {
                return Err(t.fail("E002", "Нужен пробел перед свойством"));
            }
            self.property(&mut e, "=")?;
        }
        e.insert = e.end;
        if self.is("->") && self.last == line {
            let arrow = self.need("->", line)?;
            if e.tag.raw != "Button" {
                return Err(arrow.fail("E024", "Стрелка допустима только у Button"));
            }
            let method = self.take()?;
            if method.line != line {
                return Err(arrow.fail("E025", "Требуется имя метода"));
            }
            let method = self.event(method)?;
            e.put("on_click", arrow.span.start, method)?;
        }
        if self.is("{") {
            self.need("{", line)?;
            let mut first = true;
            while !self.is("}") {
                let Some(t) = self.peek() else {
                    return Err(error(self.last, "E003", "Не закрыт блок"));
                };
                if !first && t.line == self.last {
                    return Err(t.fail("E002", "Нужен перевод строки между объявлениями"));
                }
                if t.raw.starts_with(|c: char| c.is_ascii_uppercase()) {
                    if e.children.len() >= MAX_NODES {
                        return Err(t.fail("G002", "Слишком много элементов"));
                    }
                    e.children.push(self.element()?);
                } else {
                    self.property(&mut e, ":")?;
                }
                first = false;
            }
            let close = self.take()?;
            e.end = close.span.end;
            e.close = Some(close.span.start);
        }
        Ok(e)
    }
}

fn syntax(source: &str) -> Result<Element<'_>> {
    let mut p = Parser {
        input: tokens(source)?.into_iter(),
        last: 1,
    };
    let mut root = p.element()?;
    if root.tag.raw == "Window"
        && root.close.is_some()
        && root.children.len() <= 1
        && root.children.first().is_none_or(|c| c.tag.raw != "Column")
    {
        let mut tag = root.tag.clone();
        tag.raw = "Column";
        let children = std::mem::take(&mut root.children);
        root.children.push(Element {
            tag,
            name: None,
            props: BTreeMap::new(),
            children,
            end: root.end,
            close: root.close,
            insert: root.insert,
        });
    }
    if let Some(t) = p.peek() {
        return Err(t.fail("E010", "Ожидается одно окно"));
    }
    Ok(root)
}

pub fn parse(source: &str) -> Result<FormPlan> {
    if let Some(v) = indent::lower(source)? {
        return parse(&v.text).map_err(|d| v.diagnostic(d));
    }
    let root = syntax(source)?;
    if root.tag.raw != "Window" {
        return Err(root.tag.fail("E011", "Ожидается Window"));
    }
    root.check(&["title", "width", "height"])?;
    let size = match (root.extent("width")?, root.extent("height")?) {
        (Some(w), Some(h)) => Some((w, h)),
        (None, None) => None,
        _ => return Err(root.tag.fail("E022", "Укажите оба размера окна")),
    };
    if root.children.len() != 1 {
        return Err(root.tag.fail("E010", "Окно должно содержать одну колонку"));
    }
    let col = root
        .children
        .first()
        .ok_or_else(|| root.tag.fail("E010", "Добавьте Column"))?;
    if col.tag.raw != "Column" || col.name.is_some() || col.close.is_none() {
        return Err(col.tag.fail("E011", "Ожидается блок Column без имени"));
    }
    col.check(&["gap", "padding"])?;
    let name = root
        .name
        .as_ref()
        .ok_or_else(|| root.tag.fail("E013", "Нужно имя окна"))?
        .raw
        .to_string();
    let title = root
        .value("title")
        .map(Token::string)
        .transpose()?
        .unwrap_or_else(|| name.clone());
    let mut children = vec![];
    let mut names = BTreeSet::new();
    let mut budget = MAX_NODES;
    let mut menu_titles = Vec::new();
    let layout = collect(
        col,
        &mut children,
        &mut names,
        &mut budget,
        &mut menu_titles,
    )?;
    let mut sig = BTreeMap::new();
    for (index, n) in children.iter().enumerate() {
        for (kind, name, typed) in n.events() {
            let expected = typed.then_some(kind);
            if sig.insert(name, expected).is_some_and(|v| v != expected) {
                return Err(error(
                    node_line(source, index).unwrap_or(1),
                    "E030",
                    format!("Несовместимые сигнатуры {name}"),
                ));
            }
        }
    }
    Ok(FormPlan {
        instance: Default::default(),
        size,
        layout,
        menu_titles,
        name,
        title,
        padding: col.number("padding")?,
        gap: col.number("gap")?,
        children,
    })
}

#[derive(Default)]
struct Edits(Vec<(Range<usize>, String)>);
impl Edits {
    fn prop(&mut self, elem: &Element<'_>, k: &str, value: Option<String>) {
        if let Some(old) = elem.props.get(k) {
            if let Some(s) = value {
                self.0.push((old.value.span.clone(), s));
            } else {
                self.0.push((old.span.clone(), String::new()));
            }
        } else if let Some(s) = value {
            let s = if k == "on_click" {
                format!(" -> {s}")
            } else {
                format!(" {k}={s}")
            };
            self.0.push((elem.insert..elem.insert, s));
        }
    }
    fn node(&mut self, e: &Element<'_>, old: &Node, new: &Node) {
        if old.name != new.name {
            let a = e.tag.span.end;
            let b = e.name.as_ref().map_or(a, |n| n.span.end);
            self.0.push((
                a..b,
                new.name
                    .as_ref()
                    .map_or_else(String::new, |s| format!(" {s}")),
            ));
        }
        if old.text != new.text {
            self.prop(e, "text", Some(quote(&new.text)));
        }
        if old.placeholder != new.placeholder {
            self.prop(e, "placeholder", Some(quote(&new.placeholder)));
        }
        if old.value != new.value {
            if new.kind == Kind::Checkbox {
                self.prop(e, "checked", Some((new.value != 0).to_string()));
            } else {
                self.prop(e, "value", Some(new.value.to_string()));
            }
        }
        if old.enabled != new.enabled {
            self.prop(e, "enabled", Some(new.enabled.to_string()));
        }
        if old.visible != new.visible {
            self.prop(e, "visible", Some(new.visible.to_string()));
        }
        if old.font_size != new.font_size {
            self.prop(e, "font_size", new.font_size.map(|n| n.to_string()));
        }
        if old.radius != new.radius {
            self.prop(e, "radius", new.radius.map(|n| n.to_string()));
        }
        if old.color != new.color {
            self.prop(e, "color", new.color.map(|n| format!("#{n:06X}")));
        }
        if old.background != new.background {
            let value = new.background.map(|n| format!("#{n:06X}"));
            self.prop(e, "background", value);
        }
        if old.x != new.x {
            self.prop(e, "x", Some(new.x.to_string()));
        }
        if old.y != new.y {
            self.prop(e, "y", Some(new.y.to_string()));
        }
        if old.fill != new.fill || old.width != new.width {
            let default = if new.fill { "fill" } else { "auto" };
            let width = new.width.map_or_else(|| default.into(), |v| v.to_string());
            self.prop(e, "width", Some(width));
        }
        if old.height != new.height {
            let height = new.height.map_or_else(|| "auto".into(), |v| v.to_string());
            self.prop(e, "height", Some(height));
        }
        for (key, before, after) in [
            ("on_change", &old.on_change, &new.on_change),
            ("on_submit", &old.on_submit, &new.on_submit),
        ] {
            if before != after {
                self.prop(
                    e,
                    key,
                    after.as_ref().map(|b| {
                        if b.typed {
                            format!("{}(event)", b.handler)
                        } else {
                            b.handler.clone()
                        }
                    }),
                );
            }
        }
        if old.handler != new.handler || old.typed != new.typed {
            self.prop(
                e,
                "on_click",
                new.handler.as_ref().map(|h| {
                    if new.typed {
                        format!("{h}(event)")
                    } else {
                        h.clone()
                    }
                }),
            );
        }
    }
    fn apply(mut self, source: &str) -> Result<String> {
        self.0.sort_by_key(|(span, _)| (span.start, span.end));
        let mut out = String::new();
        let mut cursor = 0;
        for (span, s) in self.0 {
            out.push_str(source.get(cursor..span.start).ok_or_else(ambiguous)?);
            out.push_str(&s);
            cursor = span.end;
        }
        out.push_str(source.get(cursor..).ok_or_else(ambiguous)?);
        Ok(out)
    }
}
fn ambiguous() -> Diagnostic {
    error(1, "G003", "Неоднозначная правка. Исходный текст сохранён.")
}
fn block(e: &Element<'_>, source: &str) -> Range<usize> {
    let tail = source
        .get(e.end..)
        .unwrap_or_default()
        .split(['\r', '\n'])
        .next()
        .unwrap_or_default();
    let extra = if tail.trim_start().starts_with("//") {
        tail.len()
    } else {
        0
    };
    e.tag.span.start..e.end + extra
}
fn line_start(source: &str, i: usize) -> usize {
    source
        .get(..i)
        .and_then(|s| s.rfind('\n'))
        .map_or(0, |n| n + 1)
}
fn indentation(source: &str, i: usize) -> Option<&str> {
    source
        .get(line_start(source, i)..i)
        .filter(|s| s.trim().is_empty())
}
/// Apply one designer operation. Commit only when re-parsing gives the requested model.
pub fn patch(source: &str, next: &FormPlan, selected: Option<usize>) -> Result<String> {
    if let Some(v) = indent::lower(source)? {
        let text = patch(&v.text, next, selected).map_err(|d| v.diagnostic(d))?;
        if v.text == text {
            return Ok(source.to_owned());
        }
        return v.restore(&text);
    }
    let base = parse(source)?;
    if &base == next {
        return Ok(source.to_owned());
    }
    let root = syntax(source)?;
    let col = root.children.first().ok_or_else(ambiguous)?;
    if col.tag.span == root.tag.span
        && (base.layout != next.layout || base.padding != next.padding || base.gap != next.gap)
    {
        let start = col.children.first().ok_or_else(ambiguous)?.tag.span.start;
        let end = col.close.ok_or_else(ambiguous)?;
        let mut expanded = source.to_owned();
        let nl = if source.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        expanded.insert_str(end, &format!("{nl}}}{nl}"));
        expanded.insert_str(start, &format!("Column {{{nl}"));
        return patch(&expanded, next, selected);
    }
    let mut changes = Edits::default();
    if base.title != next.title {
        changes.prop(&root, "title", Some(quote(&next.title)));
    }
    if base.gap != next.gap {
        changes.prop(col, "gap", Some(next.gap.to_string()));
    }
    if base.padding != next.padding {
        changes.prop(col, "padding", Some(next.padding.to_string()));
    }
    let mut flat = Vec::new();
    leaves(col, &mut flat);
    let a = &base.children;
    let b = &next.children;
    if b.len() == a.len() + 1 {
        let i = selected.ok_or_else(ambiguous)?;
        let n = b.get(i).ok_or_else(ambiguous)?;
        let at = flat
            .get(i)
            .map(|e| e.tag.span.start)
            .or(col.close)
            .ok_or_else(ambiguous)?;
        let indent = flat
            .get(i)
            .and_then(|e| indentation(source, e.tag.span.start))
            .or_else(|| {
                flat.first()
                    .and_then(|e| indentation(source, e.tag.span.start))
            })
            .unwrap_or("        ");
        let mut only = next.clone();
        only.layout = vec![Layout::Slot];
        only.children = vec![n.clone()];
        let line = super::format_plan(&only)
            .lines()
            .nth(2)
            .ok_or_else(ambiguous)?
            .trim_start()
            .to_owned();
        let nl = if source.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        if indentation(source, at).is_some() {
            let at = line_start(source, at);
            changes.0.push((at..at, format!("{indent}{line}{nl}")));
        } else {
            changes
                .0
                .push((at..at, format!("{nl}{indent}{line}{nl}{indent}")));
        }
    } else if b.len() + 1 == a.len() {
        let i = selected
            .filter(|&i| i < a.len() && a.iter().take(i).chain(a.iter().skip(i + 1)).eq(b.iter()))
            .unwrap_or_else(|| {
                a.iter()
                    .zip(b)
                    .position(|(old, new)| old != new)
                    .unwrap_or(b.len())
            });
        let mut range = block(flat.get(i).ok_or_else(ambiguous)?, source);
        if indentation(source, range.start).is_some()
            && let Some(tail) = source.get(range.end..)
            && let Some(n) = tail.find('\n')
            && tail.get(..n).is_some_and(|s| s.trim().is_empty())
        {
            range.start = line_start(source, range.start);
            range.end += n + 1;
        }
        changes.0.push((range, String::new()));
    } else if a.len() == b.len() && a != b {
        let mut used = BTreeSet::new();
        let order: Option<Vec<_>> = b
            .iter()
            .map(|n| {
                a.iter()
                    .enumerate()
                    .find_map(|(i, old)| (old == n && used.insert(i)).then_some(i))
            })
            .collect();
        if let Some(order) = order {
            for (i, j) in order.into_iter().enumerate().filter(|(i, j)| i != j) {
                let dest = block(flat.get(i).ok_or_else(ambiguous)?, source);
                let from = block(flat.get(j).ok_or_else(ambiguous)?, source);
                changes
                    .0
                    .push((dest, source.get(from).ok_or_else(ambiguous)?.to_owned()));
            }
        } else {
            for ((e, old), new) in flat.iter().zip(a).zip(b) {
                changes.node(e, old, new);
            }
        }
    }
    let text = changes.apply(source)?;
    if &parse(&text)? != next {
        return Err(ambiguous());
    }
    Ok(text)
}

pub fn node_line(source: &str, index: usize) -> Option<usize> {
    if let Some(v) = indent::lower(source).ok()? {
        return node_line(&v.text, index).map(|n| v.original(n));
    }
    let root = syntax(source).ok()?;
    let mut flat = vec![];
    leaves(root.children.first()?, &mut flat);
    Some(flat.get(index)?.tag.line)
}

fn group(e: &Element<'_>) -> bool {
    matches!(
        e.tag.raw,
        "Column"
            | "Row"
            | "Grid"
            | "ScrollArea"
            | "Scroll"
            | "Canvas"
            | "MenuBar"
            | "Menu"
            | "ToolBar"
            | "Divider"
            | "Center"
            | "Panel"
            | "Split"
            | "View"
            | "Tabs"
    )
}
fn collect(
    parent: &Element<'_>,
    children: &mut Vec<Node>,
    names: &mut BTreeSet<String>,
    budget: &mut usize,
    menu_titles: &mut Vec<String>,
) -> Result<Vec<Layout>> {
    let mut items = Vec::new();
    for e in &parent.children {
        *budget = budget
            .checked_sub(1)
            .ok_or_else(|| e.tag.fail("G002", "Не более 256 элементов и контейнеров"))?;
        if parent.tag.raw == "MenuBar" && e.tag.raw != "Menu" {
            return Err(e.tag.fail("E011", "MenuBar содержит только Menu"));
        }
        if parent.tag.raw == "Menu" && !matches!(e.tag.raw, "Menu" | "Button" | "Divider") {
            return Err(e.tag.fail("E011", "Menu принимает Menu, Button и Divider"));
        }
        if group(e) {
            if parent.tag.raw == "Canvas" {
                return Err(e.tag.fail("E011", "В Canvas пока доступны только виджеты"));
            }
            if e.name.is_some() || e.close.is_none() {
                return Err(e.tag.fail("E011", "Нужен блок контейнера без имени"));
            }
            let dim = |key: &str, min: u16, max: u16, default: u16| -> Result<u16> {
                let Some(t) = e.value(key) else {
                    return Ok(default);
                };
                t.raw
                    .parse::<u16>()
                    .ok()
                    .filter(|n| (min..=max).contains(n))
                    .ok_or_else(|| t.fail("E022", &format!("Допустимо {min}…{max}")))
            };
            let kind = match e.tag.raw {
                "Canvas" => {
                    e.check(&["width", "height", "gap", "padding"])?;
                    let length = |key, default| {
                        if e.value(key).is_some_and(|t| t.raw == "fill") {
                            Ok(0)
                        } else {
                            e.extent(key).map(|v| v.unwrap_or(default))
                        }
                    };
                    Container::Canvas(length("width", 0)?, length("height", 240)?)
                }
                "Grid" => {
                    e.check(&["columns", "gap", "padding"])?;
                    Container::Grid(dim("columns", 1, 12, 2)? as u8)
                }
                "MenuBar" | "ToolBar" => {
                    e.check(&["gap", "padding"])?;
                    if e.tag.raw == "MenuBar" {
                        Container::MenuBar
                    } else {
                        Container::ToolBar
                    }
                }
                "Menu" => {
                    if !matches!(parent.tag.raw, "MenuBar" | "Menu") {
                        return Err(e
                            .tag
                            .fail("E011", "Menu должен находиться в MenuBar или Menu"));
                    }
                    e.check(&["title", "gap", "padding"])?;
                    let title = e
                        .value("title")
                        .map(Token::string)
                        .transpose()?
                        .unwrap_or_else(|| "Меню".into());
                    let id = u16::try_from(menu_titles.len())
                        .map_err(|_| e.tag.fail("G002", "Слишком много меню"))?;
                    menu_titles.push(title);
                    Container::Menu(id)
                }
                "Divider" => {
                    e.check(&["orientation", "length"])?;
                    if !e.children.is_empty() {
                        return Err(e.tag.fail("E022", "Divider не содержит дочерних элементов"));
                    }
                    let vertical = match e.value("orientation").map(|t| t.raw) {
                        None | Some("horizontal") => false,
                        Some("vertical") => true,
                        _ => {
                            return Err(e
                                .tag
                                .fail("E022", "orientation принимает horizontal или vertical"));
                        }
                    };
                    Container::Divider(vertical, dim("length", 0, 2048, 0)?)
                }
                "Center" => {
                    e.check(&["x", "y", "gap", "padding"])?;
                    let position = |key| -> Result<u8> {
                        match e.value(key).map(|t| t.raw) {
                            None | Some("center") => Ok(1),
                            Some("start") => Ok(0),
                            Some("end") => Ok(2),
                            _ => Err(e.tag.fail("E022", "Center принимает start, center или end")),
                        }
                    };
                    Container::Center(position("x")?, position("y")?)
                }
                "Panel" | "Split" => {
                    if e.tag.raw == "Split" {
                        e.check(&["gap", "padding", "ratio"])?;
                    } else {
                        e.check(&["gap", "padding", "dock"])?;
                    }
                    if e.tag.raw == "Split" && e.children.len() > 2 {
                        return Err(e.tag.fail("E022", "Split содержит не более двух элементов"));
                    }
                    if e.tag.raw == "Panel" {
                        match e.value("dock").map(|t| t.raw) {
                            None | Some("none") => Container::Panel,
                            Some("left") => Container::DockPanel(1),
                            Some("right") => Container::DockPanel(2),
                            Some("top") => Container::DockPanel(3),
                            Some("bottom") => Container::DockPanel(4),
                            _ => {
                                return Err(e.tag.fail(
                                    "E022",
                                    "dock принимает none, left, right, top или bottom",
                                ));
                            }
                        }
                    } else if e.value("ratio").is_some() {
                        Container::SplitRatio(dim("ratio", 10, 90, 50)? as u8)
                    } else {
                        Container::Split
                    }
                }
                "View" | "Tabs" => {
                    e.check(&["active", "gap", "padding"])?;
                    let active = dim("active", 0, 255, 0)? as u8;
                    if !e.children.is_empty() && usize::from(active) >= e.children.len() {
                        return Err(e
                            .tag
                            .fail("E022", "active должен указывать на дочерний элемент"));
                    }
                    if e.tag.raw == "View" {
                        Container::View(active)
                    } else {
                        Container::Tabs(active)
                    }
                }
                "ScrollArea" | "Scroll" => {
                    e.check(&["height", "gap", "padding"])?;
                    Container::ScrollArea(dim("height", 32, 2048, 160)?)
                }
                _ => {
                    e.check(&["gap", "padding", "align", "justify"])?;
                    let align = match e.value("align").map(|t| t.raw) {
                        None | Some("start") => 0,
                        Some("center") => 1,
                        Some("end") => 2,
                        Some("stretch") => 3,
                        _ => {
                            return Err(e
                                .tag
                                .fail("E022", "align принимает start, center, end или stretch"));
                        }
                    };
                    let justify = match e.value("justify").map(|t| t.raw) {
                        None | Some("start") => 0,
                        Some("center") => 1,
                        Some("end") => 2,
                        Some("space_between") => 3,
                        _ => {
                            return Err(e.tag.fail(
                                "E022",
                                "justify принимает start, center, end или space_between",
                            ));
                        }
                    };
                    if e.value("align").is_some() || e.value("justify").is_some() {
                        if e.tag.raw == "Row" {
                            Container::RowAligned(align, justify)
                        } else {
                            Container::ColumnAligned(align, justify)
                        }
                    } else if e.tag.raw == "Row" {
                        Container::Row
                    } else {
                        Container::Column
                    }
                }
            };
            items.push(Layout::Group {
                kind,
                gap: e.number("gap")?,
                padding: e.number("padding")?,
                items: collect(e, children, names, budget, menu_titles)?,
            });
        } else {
            let n = e.node(parent.tag.raw == "Canvas")?;
            if let Some(id) = &n.name
                && !names.insert(id.clone())
            {
                return Err(e.tag.fail("E012", "Повтор имени в форме"));
            }
            children.push(n);
            items.push(Layout::Slot);
        }
    }
    Ok(items)
}
fn leaves<'a, 's>(e: &'a Element<'s>, out: &mut Vec<&'a Element<'s>>) {
    for child in &e.children {
        if group(child) {
            leaves(child, out);
        } else {
            out.push(child);
        }
    }
}

/// Wrap a run of siblings or remove the innermost compact wrapper.
pub fn regroup(
    source: &str,
    index: usize,
    kind: Option<Container>,
    amount: usize,
) -> Result<String> {
    if let Some(v) = indent::lower(source)? {
        let text = regroup(&v.text, index, kind, amount).map_err(|d| v.diagnostic(d))?;
        if v.text == text {
            return Ok(source.to_owned());
        }
        return v.restore(&text);
    }
    let root = syntax(source)?;
    let col = root.children.first().ok_or_else(ambiguous)?;
    let mut flat = vec![];
    leaves(col, &mut flat);
    let leaf = flat.get(index).ok_or_else(ambiguous)?;
    let mut parent = col;
    let first = loop {
        let (i, e) = parent
            .children
            .iter()
            .enumerate()
            .find(|(_, child)| child.tag.span.start <= leaf.tag.span.start && child.end >= leaf.end)
            .ok_or_else(ambiguous)?;
        if !group(e) {
            break i;
        }
        parent = e;
    };
    let mut edits = Edits::default();
    let nl = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut expected = parse(source)?.children;
    if let Some(tag) = kind {
        let tail = parent.children.get(first..).ok_or_else(ambiguous)?;
        let last = tail
            .get(amount.min(tail.len()).saturating_sub(1))
            .ok_or_else(ambiguous)?;
        let start = leaf.tag.span.start;
        let end = block(last, source).end;
        let pad = indentation(source, start).unwrap_or_default();
        let mut body = source.get(start..end).ok_or_else(ambiguous)?.to_owned();
        if matches!(tag, Container::Canvas(..)) {
            let count = amount.min(tail.len());
            for (offset, item) in tail.iter().take(count).enumerate().rev() {
                if group(item) {
                    return Err(item.tag.fail("E011", "Выберите только виджеты"));
                }
                let n = expected.get_mut(index + offset).ok_or_else(ambiguous)?;
                n.canvas = true;
                n.x = 8;
                n.y = (offset * 44 + 8) as i16;
                body.insert_str(item.insert - start, &format!(" x=8 y={}", n.y));
            }
        }
        let body = body.replace(nl, &format!("{nl}    "));
        edits.0.push((
            start..end,
            format!("{} gap=8 {{{nl}{pad}    {body}{nl}{pad}}}", tag.header()),
        ));
    } else {
        if std::ptr::eq(parent, col) {
            return Err(parent.tag.fail("G004", "Нельзя удалить корневую колонку"));
        }
        let start = parent.tag.span.start;
        let open = parent.insert;
        let close = parent.close.ok_or_else(ambiguous)?;
        let brace = source
            .get(open..close)
            .and_then(|s| s.find('{'))
            .ok_or_else(ambiguous)?
            + open;
        if parent.props.values().any(|v| v.span.start > brace) {
            return Err(parent
                .tag
                .fail("G005", "Сначала перенесите свойства в заголовок контейнера"));
        }
        if parent.tag.raw == "Canvas" {
            let from = index.checked_sub(first).ok_or_else(ambiguous)?;
            for (offset, item) in parent.children.iter().enumerate() {
                let n = expected.get_mut(from + offset).ok_or_else(ambiguous)?;
                n.canvas = false;
                n.x = 0;
                n.y = 0;
                n.width = None;
                n.height = None;
                for (a, b, pair) in [("x", "y", "position"), ("width", "height", "size")] {
                    if let Some(prop) = item.props.get(a)
                        && source
                            .get(prop.span.clone())
                            .is_some_and(|s| s.starts_with(pair))
                    {
                        let end = item.props.get(b).ok_or_else(ambiguous)?.span.end;
                        let value = if a == "width" && n.fill {
                            if prop.value.line > item.tag.line {
                                "width: fill"
                            } else {
                                "width=fill"
                            }
                        } else {
                            ""
                        };
                        edits.0.push((prop.span.start..end, value.into()));
                    } else {
                        if a != "width" || !n.fill {
                            edits.prop(item, a, None);
                        }
                        edits.prop(item, b, None);
                    }
                }
            }
        }
        edits.0.push((start..brace + 1, String::new()));
        edits.0.push((close..close + 1, String::new()));
    }
    let new = edits.apply(source)?;
    if parse(&new)?.children != expected {
        return Err(ambiguous());
    }
    Ok(new)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Destination {
    Before(usize),
    After(usize),
    Inside(usize),
    /// A zero-based position among a grid's direct children, after removing moved controls.
    GridCell {
        container: usize,
        position: usize,
    },
}
fn groups<'a, 's>(e: &'a Element<'s>, out: &mut Vec<&'a Element<'s>>) {
    out.push(e);
    for child in &e.children {
        if group(child) {
            groups(child, out);
        }
    }
}
pub fn container_settings(
    source: &str,
    index: usize,
    gap: u8,
    padding: u8,
    dimension: Option<u16>,
) -> Result<String> {
    if let Some(v) = indent::lower(source)? {
        let text = container_settings(&v.text, index, gap, padding, dimension)
            .map_err(|d| v.diagnostic(d))?;
        if v.text == text {
            return Ok(source.to_owned());
        }
        return v.restore(&text);
    }
    let root = syntax(source)?;
    let mut all = vec![];
    groups(root.children.first().ok_or_else(ambiguous)?, &mut all);
    let e = all.get(index).ok_or_else(ambiguous)?;
    let mut changes = Edits::default();
    for (key, v) in [("gap", gap), ("padding", padding)] {
        if e.number(key)? != v {
            changes.prop(e, key, Some(v.to_string()));
        }
    }
    if let Some(v) = dimension {
        changes.prop(
            e,
            if e.tag.raw == "Grid" {
                "columns"
            } else {
                "height"
            },
            Some(v.to_string()),
        );
    }
    let next = changes.apply(source)?;
    parse(&next)?;
    Ok(next)
}

/// Apply removals and insertions against one immutable source version.
/// Preserve the original spelling and trailing comments for moved controls.
pub fn transfer(
    source: &str,
    remove: &BTreeSet<usize>,
    copies: &[Node],
    dest: Option<Destination>,
) -> Result<(String, Option<usize>)> {
    if let Some(v) = indent::lower(source)? {
        let (s, i) = transfer(&v.text, remove, copies, dest).map_err(|d| v.diagnostic(d))?;
        return Ok((v.restore(&s)?, i));
    }
    let root = syntax(source)?;
    let col = root.children.first().ok_or_else(ambiguous)?;
    let mut flat = vec![];
    leaves(col, &mut flat);
    let mut edits = Edits::default();
    let mut lines = Vec::new();
    let mut names: BTreeSet<_> = flat
        .iter()
        .filter_map(|e| e.name.as_ref().map(|n| n.raw.to_owned()))
        .collect();
    let mut plan = parse(source)?;
    if let Some(Destination::Before(i) | Destination::After(i)) = dest
        && remove.contains(&i)
    {
        return Ok((source.to_owned(), Some(i)));
    }
    for &i in remove {
        let mut span = block(flat.get(i).ok_or_else(ambiguous)?, source);
        lines.push(source.get(span.clone()).ok_or_else(ambiguous)?.to_owned());
        if indentation(source, span.start).is_some()
            && let Some(rest) = source.get(span.end..)
            && let Some(n) = rest.find('\n')
            && rest.get(..n).is_some_and(|s| s.trim().is_empty())
        {
            span.start = line_start(source, span.start);
            span.end += n + 1;
        }
        edits.0.push((span, String::new()));
    }
    for n in copies {
        let mut node = n.clone();
        if let Some(name) = &mut node.name {
            let original = name.clone();
            let mut i = 1;
            while !names.insert(name.clone()) {
                *name = format!("{original}_{i}");
                i += 1;
            }
        }
        plan.layout = vec![Layout::Slot];
        plan.children = vec![node];
        lines.push(
            super::format_plan(&plan)
                .lines()
                .nth(2)
                .ok_or_else(ambiguous)?
                .trim_start()
                .to_string(),
        );
    }
    let mut selected = None;
    if let Some(target) = dest {
        if lines.is_empty() {
            return Err(ambiguous());
        }
        let (at, extra) = match target {
            Destination::Inside(i) => {
                let mut all = vec![];
                groups(col, &mut all);
                (
                    all.get(i).and_then(|e| e.close).ok_or_else(ambiguous)?,
                    true,
                )
            }
            Destination::Before(i) => (flat.get(i).ok_or_else(ambiguous)?.tag.span.start, false),
            Destination::GridCell {
                container,
                position,
            } => {
                let mut all = vec![];
                groups(col, &mut all);
                let grid = all
                    .get(container)
                    .filter(|e| e.tag.raw == "Grid")
                    .ok_or_else(ambiguous)?;
                let removed: BTreeSet<_> = remove
                    .iter()
                    .filter_map(|&i| flat.get(i).map(|e| e.tag.span.start))
                    .collect();
                match grid
                    .children
                    .iter()
                    .filter(|e| !removed.contains(&e.tag.span.start))
                    .nth(position)
                {
                    Some(anchor) => (anchor.tag.span.start, false),
                    None => (grid.close.ok_or_else(ambiguous)?, true),
                }
            }
            Destination::After(i) => (block(flat.get(i).ok_or_else(ambiguous)?, source).end, false),
        };
        let index = flat
            .iter()
            .enumerate()
            .filter(|(i, e)| e.tag.span.start < at && !remove.contains(i))
            .count();
        selected = Some(index);
        let nl = if source.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let lead = source
            .get(line_start(source, at)..at)
            .ok_or_else(ambiguous)?;
        let pad: String = lead.chars().take_while(|c| c.is_whitespace()).collect();
        let indent = if extra {
            format!("{pad}    ")
        } else {
            pad.clone()
        };
        let body = lines.join(&format!("{nl}{indent}"));
        let text = match target {
            Destination::After(_) => format!("{nl}{pad}{body}"),
            _ if !extra => format!("{body}{nl}{pad}"),
            _ if lead.trim().is_empty() => format!("    {body}{nl}{pad}"),
            _ => format!("{nl}{indent}{body}{nl}{pad}"),
        };
        edits.0.push((at..at, text));
    }
    let text = edits.apply(source)?;
    let after = parse(&text)?;
    if after.children.len()
        != flat.len() - remove.len() + if dest.is_some() { lines.len() } else { 0 }
    {
        return Err(ambiguous());
    }
    Ok((text, selected))
}

pub fn explicit_column(source: &str) -> bool {
    if !matches!(indent::lower(source), Ok(None)) {
        return false;
    }
    syntax(source).is_ok_and(|root| {
        root.children
            .first()
            .is_some_and(|col| col.tag.span != root.tag.span)
    })
}

/// Index zero denotes the root layout; synthetic roots have no removable span.
pub fn edit_group(source: &str, index: usize, add: Option<Container>) -> Result<String> {
    if let Some(v) = indent::lower(source)? {
        if index == 0 && add.is_none() {
            return Err(ambiguous());
        }
        let text = edit_group(&v.text, index, add).map_err(|d| v.diagnostic(d))?;
        if v.text == text {
            return Ok(source.to_owned());
        }
        return v.restore(&text);
    }
    let root = syntax(source)?;
    let col = root.children.first().ok_or_else(ambiguous)?;
    let mut list = Vec::new();
    groups(col, &mut list);
    let group = list.get(index).ok_or_else(ambiguous)?;
    let mut text = source.to_owned();
    let nl = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    if let Some(kind) = add {
        let close = group.close.ok_or_else(ambiguous)?;
        let pad = indentation(source, group.tag.span.start).unwrap_or_default();
        let body = format!("{nl}{pad}    {} {{{nl}{pad}    }}{nl}{pad}", kind.header());
        if group.tag.span == root.tag.span && !group.children.is_empty() {
            let first = group.children.first().ok_or_else(ambiguous)?;
            text.insert_str(close, &format!("{body}}}{nl}"));
            text.insert_str(first.tag.span.start, &format!("Column {{{nl}"));
        } else {
            text.insert_str(close, &body);
        }
    } else {
        if group.tag.span == root.tag.span {
            return Err(ambiguous());
        }
        text.replace_range(group.tag.span.start..group.end, "");
    }
    parse(&text)?;
    Ok(text)
}

pub fn move_group(source: &str, from: usize, into: usize) -> Result<String> {
    if let Some(v) = indent::lower(source)? {
        let text = move_group(&v.text, from, into).map_err(|d| v.diagnostic(d))?;
        if v.text == text {
            return Ok(source.to_owned());
        }
        return v.restore(&text);
    }
    let root = syntax(source)?;
    let mut list = Vec::new();
    groups(root.children.first().ok_or_else(ambiguous)?, &mut list);
    let node = list.get(from).ok_or_else(ambiguous)?;
    let dest = list.get(into).ok_or_else(ambiguous)?;
    let at = dest.close.ok_or_else(ambiguous)?;
    let span = block(node, source);
    if from == 0 || dest.tag.span == root.tag.span || span.contains(&at) {
        return Err(node.tag.fail("E011", "Нельзя вложить контейнер в себя"));
    }
    let body = source.get(span.clone()).ok_or_else(ambiguous)?;
    let nl = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let pad = indentation(source, dest.tag.span.start).unwrap_or_default();
    let mut edits = Edits::default();
    edits.0.push((span, String::new()));
    edits
        .0
        .push((at..at, format!("{nl}{pad}    {body}{nl}{pad}")));
    let next = edits.apply(source)?;
    parse(&next)?;
    Ok(next)
}

/// Update the two alignment axes of a Center container.
pub fn center_settings(source: &str, index: usize, x: u8, y: u8) -> Result<String> {
    if x > 2 || y > 2 {
        return Err(ambiguous());
    }
    if let Some(v) = indent::lower(source)? {
        let text = center_settings(&v.text, index, x, y).map_err(|d| v.diagnostic(d))?;
        return if text == v.text {
            Ok(source.to_owned())
        } else {
            v.restore(&text)
        };
    }
    let root = syntax(source)?;
    let mut all = vec![];
    groups(root.children.first().ok_or_else(ambiguous)?, &mut all);
    let e = all.get(index).ok_or_else(ambiguous)?;
    if e.tag.raw != "Center" {
        return Err(ambiguous());
    }
    let mut edits = Edits::default();
    for (key, value) in [("x", x), ("y", y)] {
        let text = match value {
            0 => "start",
            2 => "end",
            _ => "center",
        };
        edits.prop(e, key, Some(text.to_owned()));
    }
    let next = edits.apply(source)?;
    parse(&next)?;
    Ok(next)
}

/// Change alignment on an explicit Row or Column.
pub fn flow_settings(source: &str, index: usize, align: u8, justify: u8) -> Result<String> {
    if align > 3 || justify > 3 {
        return Err(ambiguous());
    }
    if let Some(v) = indent::lower(source)? {
        let next = flow_settings(&v.text, index, align, justify).map_err(|d| v.diagnostic(d))?;
        return if next == v.text {
            Ok(source.to_owned())
        } else {
            v.restore(&next)
        };
    }
    let root = syntax(source)?;
    let mut all = vec![];
    groups(root.children.first().ok_or_else(ambiguous)?, &mut all);
    let e = all.get(index).ok_or_else(ambiguous)?;
    if !matches!(e.tag.raw, "Row" | "Column") {
        return Err(ambiguous());
    }
    let mut edits = Edits::default();
    let a = match align {
        0 => "start",
        1 => "center",
        2 => "end",
        _ => "stretch",
    };
    let j = match justify {
        0 => "start",
        1 => "center",
        2 => "end",
        _ => "space_between",
    };
    edits.prop(e, "align", Some(a.into()));
    edits.prop(e, "justify", Some(j.into()));
    let next = edits.apply(source)?;
    parse(&next)?;
    Ok(next)
}

/// Change the orientation and length of a Divider.
pub fn divider_settings(source: &str, index: usize, vertical: bool, length: u16) -> Result<String> {
    if length > 2048 {
        return Err(ambiguous());
    }
    if let Some(v) = indent::lower(source)? {
        let next =
            divider_settings(&v.text, index, vertical, length).map_err(|d| v.diagnostic(d))?;
        return if next == v.text {
            Ok(source.to_owned())
        } else {
            v.restore(&next)
        };
    }
    let root = syntax(source)?;
    let mut all = vec![];
    groups(root.children.first().ok_or_else(ambiguous)?, &mut all);
    let e = all
        .get(index)
        .filter(|e| e.tag.raw == "Divider")
        .ok_or_else(ambiguous)?;
    let mut edits = Edits::default();
    edits.prop(
        e,
        "orientation",
        Some(if vertical { "vertical" } else { "horizontal" }.into()),
    );
    edits.prop(e, "length", Some(length.to_string()));
    let next = edits.apply(source)?;
    parse(&next)?;
    Ok(next)
}

pub fn split_settings(source: &str, index: usize, ratio: u8) -> Result<String> {
    if !(10..=90).contains(&ratio) {
        return Err(ambiguous());
    }
    if let Some(v) = indent::lower(source)? {
        let next = split_settings(&v.text, index, ratio).map_err(|d| v.diagnostic(d))?;
        return if next == v.text {
            Ok(source.to_owned())
        } else {
            v.restore(&next)
        };
    }
    let root = syntax(source)?;
    let mut all = vec![];
    groups(root.children.first().ok_or_else(ambiguous)?, &mut all);
    let e = all
        .get(index)
        .filter(|e| e.tag.raw == "Split")
        .ok_or_else(ambiguous)?;
    let mut edits = Edits::default();
    edits.prop(e, "ratio", Some(ratio.to_string()));
    let next = edits.apply(source)?;
    parse(&next)?;
    Ok(next)
}

pub fn dock_settings(source: &str, index: usize, side: u8) -> Result<String> {
    if side > 4 {
        return Err(ambiguous());
    }
    if let Some(v) = indent::lower(source)? {
        let next = dock_settings(&v.text, index, side).map_err(|d| v.diagnostic(d))?;
        return if next == v.text {
            Ok(source.to_owned())
        } else {
            v.restore(&next)
        };
    }
    let root = syntax(source)?;
    let mut all = vec![];
    groups(root.children.first().ok_or_else(ambiguous)?, &mut all);
    let e = all
        .get(index)
        .filter(|e| e.tag.raw == "Panel")
        .ok_or_else(ambiguous)?;
    let value = match side {
        1 => "left",
        2 => "right",
        3 => "top",
        4 => "bottom",
        _ => "none",
    };
    let mut edits = Edits::default();
    edits.prop(e, "dock", Some(value.into()));
    let next = edits.apply(source)?;
    parse(&next)?;
    Ok(next)
}

pub fn menu_settings(source: &str, index: usize, title: &str) -> Result<String> {
    if title.is_empty() || title.len() > 256 {
        return Err(ambiguous());
    }
    if let Some(v) = indent::lower(source)? {
        let next = menu_settings(&v.text, index, title).map_err(|d| v.diagnostic(d))?;
        return if next == v.text {
            Ok(source.to_owned())
        } else {
            v.restore(&next)
        };
    }
    let root = syntax(source)?;
    let mut all = vec![];
    groups(root.children.first().ok_or_else(ambiguous)?, &mut all);
    let e = all
        .get(index)
        .filter(|e| e.tag.raw == "Menu")
        .ok_or_else(ambiguous)?;
    let mut edits = Edits::default();
    edits.prop(e, "title", Some(quote(title)));
    let next = edits.apply(source)?;
    parse(&next)?;
    Ok(next)
}
