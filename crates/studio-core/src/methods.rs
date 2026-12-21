use crate::{EventKind, FormPlan, Kind};
use std::io;
use syn::{ImplItem, Item, Type};

pub const BASIC: &str = "include!(concat!(env!(\"OUT_DIR\"), \"/greeting.rs\"));\n\n#[derive(Default)]\npub struct State {}\n";
pub fn initial(plan: &FormPlan) -> String {
    let has = |name, kind| {
        plan.children
            .iter()
            .any(|n| n.name.as_deref() == Some(name) && n.kind == kind)
    };
    if has("username", Kind::TextBox)
        && has("result", Kind::Label)
        && plan
            .children
            .iter()
            .any(|n| n.handler.as_deref() == Some("greet_click"))
    {
        include_str!("../../../examples/greeting/src/greeting/mod.rs").into()
    } else {
        BASIC.into()
    }
}

pub fn locate_or_add(
    code: &mut String,
    name: &str,
    event: EventKind,
    typed: bool,
) -> io::Result<(usize, bool)> {
    if !rui_compiler::valid_name(name) {
        return Err(io::Error::other("Недопустимое имя обработчика"));
    }
    // Parse the actual Rust syntax so comments, strings and unrelated impls are ignored.
    let tree = syn::parse_file(code)
        .map_err(|e| io::Error::other(format!("Rust · строка {} · {e}", e.span().start().line)))?;
    let mut found = None;
    for item in &tree.items {
        let Item::Impl(i) = item else {
            continue;
        };
        let Type::Path(ty) = i.self_ty.as_ref() else {
            continue;
        };
        if i.trait_.is_some() || !ty.path.segments.last().is_some_and(|s| s.ident == "Form") {
            continue;
        }
        for member in &i.items {
            let ImplItem::Fn(f) = member else {
                continue;
            };
            if f.sig.ident.to_string().trim_start_matches("r#") != name {
                continue;
            }
            if found.is_some() {
                return Err(io::Error::other(format!(
                    "Метод {name} объявлен несколько раз"
                )));
            }
            if !rui_compiler::event_signature_matches(&f.sig, event, typed) {
                return Err(io::Error::other(format!(
                    "E030 · Сигнатура {name} не совпадает с событием. Метод оставлен без изменений"
                )));
            }
            found = Some(f.sig.ident.span().start().line);
        }
    }
    if let Some(line) = found {
        return Ok((line, false));
    }
    if !code.ends_with('\n') {
        code.push('\n');
    }
    code.push_str("\nimpl Form {\n");
    let line = code.lines().count() + 1;
    let arg = if typed {
        format!(", event: rui_runtime::{}", event.rust_type())
    } else {
        String::new()
    };
    let body = if typed {
        "        let _ = &event;\n"
    } else {
        ""
    };
    code.push_str(&format!(
        "    fn {name}(&mut self{arg}) {{\n{body}        // Добавьте действие\n    }}\n}}\n"
    ));
    Ok((line, true))
}
