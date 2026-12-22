//! Single-column Form 0.1 profile with lossless text editing.
use rui_model::{FormPlan, Kind};

use std::fmt;
mod generate;
pub use generate::generate;

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Diagnostic {
    pub line: usize,
    pub code: &'static str,
    pub message: String,
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} · строка {} · {}", self.code, self.line, self.message)
    }
}
impl std::error::Error for Diagnostic {}

fn error(line: usize, code: &'static str, message: impl Into<String>) -> Diagnostic {
    Diagnostic {
        line,
        code,
        message: message.into(),
    }
}

pub fn valid_name(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_lowercase()) &&
    s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') &&
    !"as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self static struct super trait true type unsafe use where while abstract become box do final macro override priv typeof unsized virtual yield try gen auto fill".split_whitespace().any(|w| w == s)
}

mod syntax;
pub use syntax::{
    Destination, center_settings, container_settings, convert, divider_settings, dock_settings,
    edit_group, explicit_column, flow_settings, menu_settings, move_group, node_line, parse, patch,
    regroup, split_settings, transfer,
};

fn quote(s: &str) -> String {
    format!(
        "\"{}\"",
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\t', "\\t")
            .replace('\r', "\\r")
    )
}

pub fn format_plan(plan: &FormPlan) -> String {
    let size = plan
        .size
        .map(|(w, h)| format!(" size={w},{h}"))
        .unwrap_or_default();
    let mut s = format!(
        "Window {} {}{size} {{\n    Column padding={} gap={} {{\n",
        plan.name,
        quote(&plan.title),
        plan.padding,
        plan.gap
    );
    fn write(
        items: &[rui_model::Layout],
        nodes: &mut std::slice::Iter<'_, rui_model::Node>,
        s: &mut String,
        depth: usize,
        menus: &[String],
    ) {
        let indent = "    ".repeat(depth);
        for item in items {
            s.push_str(&indent);
            if let rui_model::Layout::Group {
                kind,
                gap,
                padding,
                items,
            } = item
            {
                let header = if let rui_model::Container::Menu(id) = kind {
                    let title = menus.get(usize::from(*id)).map_or("Меню", String::as_str);
                    format!("Menu title={}", quote(title))
                } else {
                    kind.header()
                };
                s.push_str(&format!("{header} padding={padding} gap={gap} {{\n"));
                write(items, nodes, s, depth + 1, menus);
                s.push_str(&format!("{indent}}}\n"));
                continue;
            }
            let Some(node) = nodes.next() else { return };
            s.push_str(node.kind.name());
            if let Some(name) = &node.name {
                s.push(' ');
                s.push_str(name);
            }
            if !node.text.is_empty() {
                s.push_str(if node.kind == Kind::TextBox {
                    " text="
                } else {
                    " "
                });
                s.push_str(&quote(&node.text));
            }
            if !node.placeholder.is_empty() {
                s.push_str(" placeholder=");
                s.push_str(&quote(&node.placeholder));
            }
            if node.kind == Kind::Checkbox {
                s.push_str(if node.value != 0 {
                    " checked=true"
                } else {
                    " checked=false"
                });
            }
            if matches!(
                node.kind,
                Kind::Slider | Kind::ProgressBar | Kind::ComboBox | Kind::RadioButton
            ) {
                s.push_str(&format!(" value={}", node.value));
            }
            if node.canvas {
                s.push_str(&format!(" position={},{}", node.x, node.y));
                if let Some(w) = node.width {
                    s.push_str(&format!(" width={w}"));
                }
                if let Some(h) = node.height {
                    s.push_str(&format!(" height={h}"));
                }
            }
            if !node.visible {
                s.push_str(" visible=false");
            }
            if !node.enabled {
                s.push_str(" enabled=false");
            }
            if let Some(size) = node.font_size {
                s.push_str(&format!(" font_size={size}"));
            }
            if let Some(rgb) = node.color {
                s.push_str(&format!(" color=#{rgb:06X}"));
            }
            if let Some(rgb) = node.background {
                s.push_str(&format!(" background=#{rgb:06X}"));
            }
            if let Some(radius) = node.radius {
                s.push_str(&format!(" radius={radius}"));
            }
            if node.fill {
                s.push_str(" width=fill");
            }
            for (key, binding) in [
                ("on_change", &node.on_change),
                ("on_submit", &node.on_submit),
            ] {
                if let Some(binding) = binding {
                    s.push(' ');
                    s.push_str(key);
                    s.push('=');
                    s.push_str(&binding.handler);
                    if binding.typed {
                        s.push_str("(event)");
                    }
                }
            }
            if let Some(name) = &node.handler {
                s.push_str(" -> ");
                s.push_str(name);
                if node.typed {
                    s.push_str("(event)");
                }
            }
            s.push('\n');
        }
    }
    write(
        &plan.layout,
        &mut plan.children.iter(),
        &mut s,
        2,
        &plan.menu_titles,
    );
    s.push_str("    }\n}\n");
    s
}

/// Check ordinary inherent methods without executing user Rust.
/// Type checking and expansion of Rust macros remain compiler responsibilities.
pub fn check_methods(source: &str, rust: &str) -> Result<(), Diagnostic> {
    let plan = parse(source)?;
    let file =
        syn::parse_file(rust).map_err(|e| error(1, "E031", format!("Синтаксис Rust · {e}")))?;
    let mut methods = std::collections::BTreeMap::new();
    for item in &file.items {
        let syn::Item::Impl(block) = item else {
            continue;
        };
        let syn::Type::Path(ty) = block.self_ty.as_ref() else {
            continue;
        };
        if block.trait_.is_some() || !ty.path.segments.last().is_some_and(|p| p.ident == "Form") {
            continue;
        }
        for entry in &block.items {
            if let syn::ImplItem::Fn(f) = entry {
                let name = f.sig.ident.to_string();
                methods
                    .entry(name.trim_start_matches("r#").to_string())
                    .or_insert_with(Vec::new)
                    .push(&f.sig);
            }
        }
    }
    for (i, node) in plan.children.iter().enumerate() {
        for (kind, name, typed) in node.events() {
            let valid = methods.get(name).is_some_and(|v| {
                v.len() == 1
                    && v.first()
                        .is_some_and(|s| event_signature_matches(s, kind, typed))
            });
            if !valid {
                let arg = if typed {
                    format!(", event: rui_runtime::{}", kind.rust_type())
                } else {
                    String::new()
                };
                return Err(error(
                    node_line(source, i).unwrap_or(1),
                    "E030",
                    format!("В impl Form нужен один метод fn {name}(&mut self{arg})"),
                ));
            }
        }
    }
    Ok(())
}
pub fn signature_matches(s: &syn::Signature, typed: bool) -> bool {
    event_signature_matches(s, rui_model::EventKind::Click, typed)
}
pub fn event_signature_matches(
    s: &syn::Signature,
    kind: rui_model::EventKind,
    typed: bool,
) -> bool {
    let mutable = s
        .receiver()
        .is_some_and(|r| r.reference.is_some() && r.mutability.is_some());
    if !mutable || s.asyncness.is_some() || s.unsafety.is_some() {
        return false;
    }
    if s.inputs.len() != 1 + usize::from(typed) {
        return false;
    }
    if !typed {
        return true;
    }
    let Some(syn::FnArg::Typed(arg)) = s.inputs.last() else {
        return false;
    };
    let syn::Type::Path(ty) = arg.ty.as_ref() else {
        return false;
    };
    // Runtime events are concrete types. A matching name alone also accepts
    // invalid signatures such as ChangeEvent<String> until the Cargo build.
    ty.path
        .segments
        .last()
        .is_some_and(|seg| seg.ident == kind.rust_type() && seg.arguments.is_none())
}
pub fn check_version(dir: &std::path::Path) -> Result<(), Diagnostic> {
    let dir = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
    let local = dir.join("rui.toml");
    let path = if !local.exists() && dir.parent().is_some_and(|p| p.ends_with("src")) {
        dir.parent()
            .and_then(|p| p.parent())
            .map(|p| p.join("rui.toml"))
            .unwrap_or(local)
    } else {
        local
    };
    let text = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(error(1, "E040", e.to_string())),
    };
    let mut found = false;
    for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let raw = line.split('#').next().unwrap_or_default().trim();
        if raw.starts_with('[') {
            break;
        }
        if let Some((key, value)) = raw.split_once('=')
            && key.trim().trim_matches(['"', '\'']) == "language"
        {
            if found || !matches!(value.trim(), "\"0.1\"" | "'0.1'" | "\"2.0\"" | "'2.0'") {
                return Err(error(
                    i + 1,
                    "E040",
                    "rui.toml · поддерживается language = \"0.1\" или \"2.0\"",
                ));
            }
            found = true;
        }
    }
    Ok(())
}
