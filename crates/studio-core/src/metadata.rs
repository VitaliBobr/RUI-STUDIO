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
