use super::{Diagnostic, parse};
use std::collections::BTreeSet;

fn literal(s: &str) -> String {
    format!("{s:?}.to_owned()")
}
fn option(s: Option<&str>) -> String {
    s.map_or_else(|| "None".into(), |v| format!("Some({})", literal(v)))
}

fn binding(b: Option<&rui_model::EventBinding>) -> String {
    b.map_or_else(
        || "None".into(),
        |b| {
            format!(
                "Some(rui_model::EventBinding {{handler:{},typed:{}}})",
                literal(&b.handler),
                b.typed
            )
        },
    )
}

/// Generate only from checked source. User strings are Rust string literals.
/// Each file is included in its own Rust module, so field names are local.
pub fn generate(source: &str) -> Result<String, Diagnostic> {
    let plan = parse(source)?;
    let mut fields = String::new();
    let mut keys = String::new();
    let mut init = String::new();
    let mut get = String::new();
    let mut set = String::new();
    let mut nodes = String::new();
    let mut read = String::new();
    let mut write = String::new();
    let mut routes = Vec::new();
    let mut handlers = BTreeSet::new();
    for n in &plan.children {
        let kind = n.kind.name();
        let name = option(n.name.as_deref());
        let text = literal(&n.text);
        let hint = literal(&n.placeholder);
        let handler = option(n.handler.as_deref());
        let typed = n.typed;
        let on_change = binding(n.on_change.as_ref());
        let on_submit = binding(n.on_submit.as_ref());
        let flags = format!(
            "enabled:{},visible:{},font_size:{:?}",
            n.enabled, n.visible, n.font_size
        );
        let geometry = format!(
            "canvas:{},x:{},y:{},width:{:?},height:{:?},color:{:?},background:{:?},radius:{:?}",
            n.canvas, n.x, n.y, n.width, n.height, n.color, n.background, n.radius
        );
        let fill = n.fill;
        let value = n.value;
        nodes += &format!(
            "rui_model::Node {{kind:rui_model::Kind::{kind},name:{name},text:{text},placeholder:{hint},value:{value},fill:{fill},{geometry},{flags},typed:{typed},handler:{handler},on_change:{on_change},on_submit:{on_submit}}},\n"
        );
        if let Some(id) = &n.name {
            fields += &format!("pub {id}:rui_runtime::{kind},\n");
            keys += &format!(
                "pub const {id}:rui_runtime::WidgetKey<rui_runtime::{kind}> = rui_runtime::WidgetKey::new({id:?});\n"
            );
            let arg = if matches!(
                n.kind,
                rui_model::Kind::ComboBox
                    | rui_model::Kind::RadioButton
                    | rui_model::Kind::Slider
                    | rui_model::Kind::ProgressBar
                    | rui_model::Kind::Checkbox
            ) {
                read += &format!("{id:?}=>Some(self.{id}.value()),");
                write += &format!("if name == {id:?} {{ self.{id}.set_value(value); }}\n");
                format!(",{value}")
            } else {
                String::new()
            };
            init += &format!("{id}:rui_runtime::{kind}::new({text}{arg}),\n");
            get += &format!("{id:?}=>Some(self.{id}.text()),\n");
            set += &format!("{id:?}=>{{self.{id}.set_text(value);true}},\n");
        }
        for (kind, handler, typed) in n.events() {
            if !handlers.insert((kind, handler)) {
                continue;
            }
            let variant = match kind {
                rui_model::EventKind::Click => "Click",
                rui_model::EventKind::Change => "Change",
                rui_model::EventKind::Submit => "Submit",
            };
            let binding = if typed { "event" } else { "_" };
            let arg = if typed { "event" } else { "" };
            routes.push((
                format!("({handler:?}, rui_runtime::FormEvent::{variant}({binding}))"),
                format!("self.{handler}({arg});"),
            ));
        }
    }
    let routes = match routes.as_slice() {
        [] => "let _ = (method, event);".into(),
        [(pattern, call)] => format!("if let {pattern} = (method.as_str(),event) {{ {call} }}"),
        _ => {
            let arms: String = routes
                .iter()
                .map(|(pattern, call)| format!("{pattern} => {{ {call} }},\n"))
                .collect();
            format!("match (method.as_str(),event) {{ {arms} _ => {{}} }}")
        }
    };
    let controls = if read.is_empty() {
        String::new()
    } else {
        format!(
            r#"fn value(&self,name:&str)->Option<u8>{{match name{{{read}_=>None}}}}
fn set_value(&mut self,name:&str,value:u8){{{write}}}
"#
        )
    };
    fn layout_code(items: &[rui_model::Layout]) -> String {
        let mut out = String::new();
        for item in items {
            match item {
                rui_model::Layout::Slot => out.push_str("rui_model::Layout::Slot,"),
                rui_model::Layout::Group {
                    kind,
                    gap,
                    padding,
                    items,
                } => {
                    let inner = layout_code(items);
                    out += &format!(
                        "rui_model::Layout::Group{{kind:rui_model::Container::{kind:?},gap:{gap},padding:{padding},items:vec![{inner}]}},"
                    );
                }
            }
        }
        out
    }
    let menu_titles: String = plan
        .menu_titles
        .iter()
        .map(|title| format!("{},", literal(title)))
        .collect();
    let layout = layout_code(&plan.layout);
    let name = literal(&plan.name);
    let title = literal(&plan.title);
    let size = format!("{:?}", plan.size);
    let gap = plan.gap;
    let padding = plan.padding;
    Ok(format!(
        r#"
#[allow(non_upper_case_globals, dead_code)]
pub mod widgets {{ {keys} }}
pub struct Ui {{ {fields} }}
impl rui_runtime::Fields for Ui {{
{controls}
    fn get(&self, name:&str)->Option<&str> {{
        match name {{ {get} _=>None }}
    }}
    fn set(&mut self, name:&str, value:String)->bool {{
        let _=&value;
        match name {{ {set} _=>false }}
    }}
}}
pub struct Form {{ pub ui:Ui, pub state:State, pub plan:rui_model::FormPlan, pub anonymous:rui_runtime::Anonymous, #[allow(dead_code)] pub navigation:rui_runtime::Navigation }}
impl Form {{
    #[allow(dead_code)]
    pub fn apply(&mut self, action:rui_runtime::Action) -> Result<(),rui_runtime::ActionError> {{
        action.apply(&mut self.ui)
    }}
    pub fn __rui_new(state:State)->Self {{
        Self {{ ui:Ui{{ {init} }},state,anonymous:Default::default(),navigation:Default::default(),
            plan:rui_model::FormPlan{{instance:Default::default(),name:{name},title:{title},size:{size},gap:{gap},padding:{padding},menu_titles:vec![{menu_titles}],layout:vec![{layout}],children:vec![{nodes}]}} }}
    }}
    pub fn __rui_commit(&mut self,events:rui_runtime::Pending) {{
        for (method,event) in events.dispatch_events(&self.plan,&mut self.ui,&mut self.anonymous) {{
            {routes}
        }}
    }}
}}
"#
    ))
}
