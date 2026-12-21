//! Optional editor identities. The compiler never reads the sidecar.
use crate::{FormPlan, Layout, files};
use std::collections::BTreeSet;
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::path::Path;

fn uuid() -> String {
    let a = RandomState::new().hash_one(0_u8);
    let b = RandomState::new().hash_one(1_u8);
    let time = (a as u16 & 0xfff) | 0x4000;
    let clock = ((b >> 48) as u16 & 0x3fff) | 0x8000;
    format!(
        "{:08x}-{:04x}-{time:04x}-{clock:04x}-{:012x}",
        a >> 32,
        (a >> 16) as u16,
        b & 0xffffffffffff
    )
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Ids {
    form: String,
    entries: Vec<(String, String, String, String)>,
    pub selected: Option<usize>,
}

fn paths(items: &[Layout], parent: &str, out: &mut Vec<String>) {
    for (index, item) in items.iter().enumerate() {
        let path = format!("{parent}/{index}");
        match item {
            Layout::Slot => out.push(path),
            Layout::Group { items, .. } => paths(items, &path, out),
        }
    }
}

impl Ids {
    pub fn load(raw: Option<&str>, plan: &FormPlan) -> Option<Self> {
        let mut lines = raw.unwrap_or_default().lines();
        let mut ids = Self {
            form: uuid(),
            entries: vec![],
            selected: None,
        };
        if raw.is_some() {
            let mut header = lines.next()?.split_whitespace();
            if header.next()? != "RUI-META-1" {
                return None;
            }
            ids.form = header.next()?.to_owned();
            let selected = header.next()?;
            let mut seen = BTreeSet::new();
            for line in lines {
                let mut fields = line.split_whitespace();
                let id = fields.next()?;
                if !seen.insert(id) || id.len() != 36 {
                    return None;
                }
                if id == selected {
                    ids.selected = Some(ids.entries.len());
                }
                ids.entries.push((
                    id.into(),
                    fields.next()?.into(),
                    fields.next()?.into(),
                    fields.next()?.into(),
                ));
                if fields.next()? != "0" || fields.next().is_some() {
                    return None;
                }
            }
        }
        let selected = ids.selected.and_then(|i| ids.entries.get(i)).cloned();
        ids.sync(plan, false);
        ids.selected = ids
            .entries
            .iter()
            .position(|e| selected.as_ref().is_some_and(|s| e.0 == s.0));
        Some(ids)
    }

    pub fn sync(&mut self, plan: &FormPlan, visual: bool) {
        let mut locations = vec![];
        paths(&plan.layout, "", &mut locations);
        let mut old = std::mem::take(&mut self.entries);
        let rename = visual && old.len() == plan.children.len();
        for (node, path) in plan.children.iter().zip(locations) {
            let kind = node.kind.name();
            let name = node.name.as_deref().unwrap_or("-");
            let found = old
                .iter()
                .position(|e| e.1 == kind && e.2 == name && (name != "-" || e.3 == path));
            let index = found.or_else(|| {
                old.iter().position(|e| {
                    rename
                        && e.1 == kind
                        && e.3 == path
                        && !plan
                            .children
                            .iter()
                            .any(|n| n.name.as_deref() == Some(e.2.as_str()))
                })
            });
            let id = index.map_or_else(uuid, |i| old.remove(i).0);
            self.entries.push((id, kind.into(), name.into(), path));
        }
    }

    pub fn save(
        &self,
        path: &Path,
        old: Option<&str>,
        selection: Option<usize>,
    ) -> io::Result<String> {
        let selected = selection
            .and_then(|i| self.entries.get(i))
            .map_or("-", |e| e.0.as_str());
        let mut text = format!("RUI-META-1 {} {selected}\n", self.form);
        for (id, kind, name, path) in &self.entries {
            text.push_str(&format!("{id} {kind} {name} {path} 0\n"));
        }
        files::install_pair(&[files::Change {
            path,
            old,
            text: &text,
        }])?;
        Ok(text)
    }
}

#[derive(Clone)]
pub struct Widgets {
    pub form: String,
    pub nodes: std::collections::BTreeMap<String, (String, crate::Node)>,
}
impl Ids {
    fn widgets(&self, plan: &FormPlan) -> Widgets {
        Widgets {
            form: self.form.clone(),
            nodes: self
                .entries
                .iter()
                .zip(&plan.children)
                .map(|((id, _, _, path), node)| (id.clone(), (path.clone(), node.clone())))
                .collect(),
        }
    }
}
impl Widgets {
    pub fn historical(source: &str, raw: &str) -> Option<Self> {
        let plan = crate::parse(source).ok()?;
        let ids = Ids::load(Some(raw), &plan)?;
        // Loading normally repairs stale identities. History requires an exact match.
        let mut lines = raw.lines().skip(1);
        for (id, kind, name, path) in &ids.entries {
            if lines
                .next()?
                .split_whitespace()
                .ne([id.as_str(), kind, name, path, "0"])
            {
                return None;
            }
        }
        lines.next().is_none().then(|| ids.widgets(&plan))
    }
}
impl crate::Snapshot {
    pub fn widgets(&self) -> Option<Widgets> {
        if !self.valid() {
            return None;
        }
        Some(self.ids.as_ref()?.widgets(&self.draft.plan))
    }
}
impl crate::Document {
    pub fn replace_widget(&mut self, form: &str, id: &str, node: crate::Node) -> bool {
        let Some(ids) = &self.current.ids else {
            return false;
        };
        if !self.current.valid() || ids.form != form {
            return false;
        }
        let Some(i) = ids.entries.iter().position(|e| e.0 == id) else {
            return false;
        };
        let mut plan = self.current.draft.plan.clone();
        let Some(target) = plan.children.get_mut(i) else {
            return false;
        };
        if target.kind != node.kind || target.name != node.name || *target == node {
            return false;
        }
        *target = node;
        let Ok(text) = rui_compiler::patch(&self.current.source, &plan, Some(i)) else {
            return false;
        };
        if crate::parse(&text).ok() != Some(plan) {
            return false;
        }
        self.edit_source(text);
        true
    }
}

#[test]
fn widget_patch_checks_identity_and_undo() -> io::Result<()> {
    let source = "Window Demo { Column { Label \"Before\" } }";
    let mut doc = crate::Document::draft(
        std::env::temp_dir().join("rui-widget-history-test.rui"),
        source,
        Some(""),
    )?;
    let before = doc.current.clone();
    let widgets = before
        .widgets()
        .ok_or_else(|| io::Error::other("missing ids"))?;
    let (id, (location, node)) = widgets
        .nodes
        .first_key_value()
        .ok_or_else(|| io::Error::other("missing label"))?;
    let mut changed = node.clone();
    changed.text = "After".into();
    assert!(!doc.replace_widget("other", id, changed.clone()));
    assert!(doc.replace_widget(&widgets.form, id, changed));
    assert!(doc.current.source.contains("After"));
    doc.undo();
    assert!(doc.current == before);
    let meta = format!("RUI-META-1 {} -\n{id} Label - {location} 0\n", widgets.form);
    assert!(Widgets::historical(source, &meta).is_some());
    assert!(Widgets::historical(source, &meta.replace(location, "/1/1")).is_none());
    Ok(())
}
