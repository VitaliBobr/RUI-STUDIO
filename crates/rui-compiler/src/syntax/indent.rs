//! RUI 2 uses the existing checked grammar as its intermediate representation.
//! The extra layout column is internal only; every explicit group remains editable.
use super::*;
pub(super) struct Lowered {
    pub text: String,
    lines: Vec<usize>,
    tabs: bool,
    crlf: bool,
}
impl Lowered {
    fn push(&mut self, line: usize, s: &str) {
        self.lines.push(line);
        self.text.push_str(s);
        self.text.push('\n');
    }
    pub fn original(&self, line: usize) -> usize {
        self.lines
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or(line)
    }
    pub fn diagnostic(&self, mut d: Diagnostic) -> Diagnostic {
        d.line = self.original(d.line);
        d
    }
    pub fn restore(&self, text: &str) -> Result<String> {
        let output = render(text, self.tabs, self.crlf)?;
        if parse(&output)? != parse(text)? {
            return Err(ambiguous());
        }
        Ok(output)
    }
}

fn invalid(line: usize, message: &str) -> Diagnostic {
    error(line, "E050", message)
}
fn event_key(tag: &str) -> Option<&'static str> {
    match tag {
        "OnClick" => Some("on_click"),
        "OnChange" => Some("on_change"),
        "OnSubmit" => Some("on_submit"),
        _ => None,
    }
}

pub(super) fn lower(source: &str) -> Result<Option<Lowered>> {
    let all = tokens(source)?;
    if all.is_empty() || all.iter().any(|t| matches!(t.raw, "{" | "}")) {
        return Ok(None);
    }
    let mut out = Lowered {
        text: String::new(),
        lines: Vec::new(),
        tabs: false,
        crlf: source.contains("\r\n"),
    };
    let rows: Vec<_> = all.chunk_by(|a, b| a.line == b.line).collect();
    let mut levels = vec![];
    let mut style = None;
    let mut previous = 0;
    let mut open = 0;
    let mut last_line = 0;
    let raw: Vec<_> = source.lines().collect();
    for (i, row) in rows.iter().enumerate() {
        let first = row.first().ok_or_else(ambiguous)?;
        let line = first.line;
        let pad = indentation(source, first.span.start)
            .unwrap_or_default()
            .trim_start_matches('\u{feff}');
        let tabs = pad.contains('\t');
        if !pad.is_empty() {
            if (tabs && pad.contains(' ')) || style.is_some_and(|s| s != tabs) {
                return Err(invalid(line, "Не смешивайте табуляцию и пробелы"));
            }
            style = Some(tabs);
            out.tabs = tabs;
        }
        let indent = pad.len();
        if i == 0 {
            if indent != 0 || first.raw != "Window" {
                return Err(invalid(line, "Начните с Window без отступа"));
            }
            levels.push(0);
        } else if indent == 0 {
            return Err(invalid(line, "Допускается только одно окно"));
        } else if indent > previous {
            levels.push(indent);
            if levels.len() > 12 {
                return Err(invalid(line, "Слишком глубокая вложенность"));
            }
        } else {
            while levels.last().is_some_and(|n| *n > indent) {
                levels.pop();
            }
            if levels.last() != Some(&indent) {
                return Err(invalid(line, "Отступ не совпадает с родительским уровнем"));
            }
        }
        previous = indent;
        let depth = levels.len() - 1;
        while open > depth {
            out.push(last_line, "}");
            open -= 1;
        }
        for n in last_line + 1..line {
            if let Some(comment) = raw.get(n - 1).filter(|s| !s.trim().is_empty()) {
                out.push(n, comment)
            }
        }
        last_line = line;
        let tail = row.last().ok_or_else(ambiguous)?.span.end;
        let rest = source
            .get(tail..)
            .unwrap_or_default()
            .split('\n')
            .next()
            .unwrap_or_default()
            .trim_end();
        let tag = first.raw;
        let has_children = rows
            .get(i + 1)
            .and_then(|r| r.first())
            .is_some_and(|t| indentation(source, t.span.start).unwrap_or_default().len() > indent);
        let prefix = "    ".repeat(if depth == 0 { 0 } else { depth + 1 });
        if let Some(key) = event_key(tag) {
            if depth < 2 || has_children || !matches!(row.len(), 2 | 5) {
                return Err(invalid(line, "Укажите обработчик события внутри виджета"));
            }
            let value = source
                .get(first.span.end..tail)
                .ok_or_else(ambiguous)?
                .trim();
            out.push(line, &format!("{prefix}{key}: {value}{rest}"));
            continue;
        }
        if !tag.starts_with(|c: char| c.is_ascii_uppercase()) || (depth > 0 && tag == "Window") {
            return Err(invalid(line, "Ожидается компонент или событие"));
        }
        let mut header = source
            .get(first.span.start..tail)
            .ok_or_else(ambiguous)?
            .to_owned();
        let mut layout = String::new();
        let mut edits = Vec::new();
        for (j, t) in row.iter().enumerate().skip(1) {
            let next = row.get(j + 1).map(|v| v.raw);
            let prev = row.get(j - 1).map(|v| v.raw);
            let start = t.span.start - first.span.start;
            let end = t.span.end - first.span.start;
            if depth == 0 && matches!(t.raw, "gap" | "padding") && next == Some("=") {
                let value = row
                    .get(j + 2)
                    .ok_or_else(|| invalid(line, "Нет значения свойства окна"))?;
                if !value.raw.bytes().all(|c| c.is_ascii_digit()) {
                    return Err(invalid(line, "Для gap и padding требуется число"));
                }
                layout.push_str(&format!(" {}={}", t.raw, value.raw));
                edits.push((start..value.span.end - first.span.start, String::new()));
            } else if depth == 0
                && prev != Some("=")
                && let Some((w, h)) = t.raw.split_once('x')
                && w.parse::<u16>().is_ok()
                && h.parse::<u16>().is_ok()
            {
                edits.push((start..end, format!("size={w},{h}")));
            } else if matches!(tag, "TextBox" | "PasswordBox")
                && t.raw.starts_with('"')
                && prev != Some("=")
            {
                edits.push((start..start, "placeholder=".to_string()));
            }
        }
        for (span, value) in edits.into_iter().rev() {
            header.replace_range(span, &value);
        }
        let block = has_children
            || matches!(
                tag,
                "Window"
                    | "Row"
                    | "Column"
                    | "Grid"
                    | "Canvas"
                    | "ScrollArea"
                    | "Scroll"
                    | "MenuBar"
                    | "Menu"
                    | "ToolBar"
                    | "Divider"
                    | "Center"
                    | "Panel"
                    | "Split"
                    | "View"
                    | "Tabs"
            );
        let brace = if block { " {" } else { "" };
        out.push(line, &format!("{prefix}{}{brace}{rest}", header.trim_end()));
        if depth == 0 {
            out.push(line, &format!("    Column{layout} {{"));
        }
        if block {
            open = depth + 1;
        }
    }
    for (n, s) in source.lines().enumerate().skip(last_line) {
        if !s.trim().is_empty() {
            out.push(n + 1, s)
        }
    }
    for _ in 0..=open {
        out.push(last_line, "}");
    }
    Ok(Some(out))
}

fn render(source: &str, tabs: bool, crlf: bool) -> Result<String> {
    let root = syntax(source)?;
    let col = root.children.first().ok_or_else(ambiguous)?;
    let mut lines = Vec::new();
    fn emit(e: &Element<'_>, depth: usize, lines: &mut Vec<(usize, usize, String)>) {
        let mut header = e.tag.raw.to_owned();
        if let Some(name) = &e.name {
            header.push(' ');
            header.push_str(name.raw);
        }
        for key in ["title", "text", "placeholder"] {
            if let Some(v) = e.value(key) {
                if key == "title" && e.tag.raw == "Menu" {
                    header.push_str(" title=")
                } else if key == "text" && e.tag.raw == "TextBox" {
                    header.push_str(" text=")
                } else {
                    header.push(' ')
                }
                header.push_str(v.raw);
            }
        }
        let mut props: Vec<_> = e.props.iter().collect();
        props.sort_by_key(|(_, p)| p.span.start);
        for (&key, p) in props {
            if matches!(
                key,
                "text" | "title" | "placeholder" | "on_click" | "on_change" | "on_submit"
            ) {
                continue;
            }
            header.push_str(&format!(" {key}={}", p.value.raw));
        }
        lines.push((e.tag.line, depth, header));
        for (k, tag) in [
            ("on_click", "OnClick"),
            ("on_change", "OnChange"),
            ("on_submit", "OnSubmit"),
        ] {
            if let Some(v) = e.value(k) {
                let suffix = if v.span.len() > v.raw.len() {
                    "(event)"
                } else {
                    ""
                };
                lines.push((v.line, depth + 1, format!("{tag} {}{suffix}", v.raw)));
            }
        }
        if e.tag.raw != "Window" {
            for child in &e.children {
                emit(child, depth + 1, lines)
            }
        }
    }
    emit(&root, 0, &mut lines);
    if let Some((_, _, header)) = lines.first_mut() {
        for key in ["padding", "gap"] {
            if let Some(v) = col.value(key) {
                header.push_str(&format!(" {key}={}", v.raw));
            }
        }
    }
    for e in &col.children {
        emit(e, 1, &mut lines)
    }
    let mut result = String::new();
    let unit = if tabs { "\t" } else { "    " };
    let mut comments = source
        .lines()
        .enumerate()
        .filter_map(|(i, s)| {
            let mut quoted = false;
            let mut escape = false;
            for (j, c) in s.char_indices() {
                if escape {
                    escape = false;
                    continue;
                }
                if quoted && c == '\\' {
                    escape = true;
                    continue;
                }
                if c == '"' {
                    quoted = !quoted
                }
                if !quoted && c == '/' && s.get(j..)?.starts_with("//") {
                    return Some((i + 1, s.get(j..)?));
                }
            }
            None
        })
        .peekable();
    for (n, depth, header) in lines {
        let pad = unit.repeat(depth);
        while comments.peek().is_some_and(|(i, _)| *i < n) {
            if let Some((_, c)) = comments.next() {
                result.push_str(&format!("{pad}{c}\n"))
            }
        }
        result.push_str(&pad);
        result.push_str(&header);
        if let Some((_, c)) = comments.next_if(|(i, _)| *i == n) {
            result.push(' ');
            result.push_str(c);
        }
        result.push('\n');
    }
    for (_, c) in comments {
        result.push_str(c);
        result.push('\n')
    }
    Ok(if crlf {
        result.replace('\n', "\r\n")
    } else {
        result
    })
}

pub fn convert(source: &str) -> Result<String> {
    let before = parse(source)?;
    if lower(source)?.is_some() {
        return Ok(source.to_owned());
    }
    let result = render(source, false, source.contains("\r\n"))?;
    if parse(&result)? != before {
        return Err(ambiguous());
    }
    Ok(result)
}
