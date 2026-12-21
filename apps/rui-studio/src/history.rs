mod git;
use std::{
    path::PathBuf,
    thread::{self, JoinHandle},
};
use studio_core::Document;

#[derive(Clone)]
struct Pair {
    widgets: Option<studio_core::Widgets>,
    title: String,
    source: String,
    rust: String,
}
impl Pair {
    fn capture(doc: &Document, title: String) -> Self {
        Self {
            widgets: doc.current.widgets(),
            title,
            source: doc.current.source.clone(),
            rust: doc.current.rust.clone(),
        }
    }
}
enum Response {
    Log(git::Log),
    Version(Pair),
}
#[derive(Default)]
pub(super) struct History {
    pub open: bool,
    path: PathBuf,
    pending: Option<JoinHandle<std::io::Result<Response>>>,
    log: Option<git::Log>,
    local: Vec<Pair>,
    selected: Option<Pair>,
    counter: u64,
    error: String,
}

impl History {
    fn request(&mut self, doc: &Document, commit: Option<String>, branch: Option<String>) {
        let view = doc.path().to_owned();
        let rust = doc.rust_path().to_owned();
        self.error.clear();
        self.pending = Some(thread::spawn(move || {
            let dir = view
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(std::path::Path::new("."));
            match commit {
                Some(id) => {
                    let source = git::read(dir, &view, &id)?;
                    let widgets = git::read(dir, &view.with_added_extension("meta"), &id)
                        .ok()
                        .and_then(|raw| studio_core::Widgets::historical(&source, &raw));
                    Ok(Response::Version(Pair {
                        widgets,
                        source,
                        rust: git::read(dir, &rust, &id)?,
                        title: id.chars().take(12).collect(),
                    }))
                }
                None => git::log(dir, &view, &rust, branch.as_deref()).map(Response::Log),
            }
        }));
    }
    fn capture(&mut self, doc: &Document) {
        self.counter += 1;
        self.local
            .insert(0, Pair::capture(doc, format!("Снимок {}", self.counter)));
        self.local.truncate(20);
    }
    pub fn show(&mut self, ctx: &egui::Context, doc: &mut Document) -> bool {
        if self.path != doc.path() {
            *self = Self {
                open: self.open,
                path: doc.path().to_owned(),
                ..Default::default()
            };
        }
        if !self.open {
            return false;
        }
        if self.pending.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(task) = self.pending.take()
        {
            match task.join() {
                Ok(Ok(Response::Log(log))) => self.log = Some(log),
                Ok(Ok(Response::Version(pair))) => self.selected = Some(pair),
                Ok(Err(err)) => self.error = err.to_string(),
                Err(_) => self.error = "Не удалось прочитать историю".into(),
            }
        }
        let mut open = true;
        let mut restore = false;
        let mut patch = None;
        egui::Window::new("История формы").open(&mut open).default_width(670.).show(ctx,|ui|{
 ui.horizontal(|ui|{
 if ui.button("Сделать снимок").clicked(){self.capture(doc);}
 if ui.add_enabled(self.pending.is_none(),egui::Button::new("Загрузить из Git")).clicked(){self.request(doc,None,None);}
 if self.pending.is_some(){ui.spinner();ctx.request_repaint_after(std::time::Duration::from_millis(100));}
 });
 ui.small("Последние 20 снимков доступны до смены формы или закрытия Studio.");
 if !self.error.is_empty(){ui.label(&self.error);}
 let mut request=None;let mut branch=None;
 egui::ScrollArea::vertical().id_salt("versions").max_height(140.).show(ui,|ui|{
 for pair in &self.local{
 if ui.button(&pair.title).clicked(){
 self.selected=Some(pair.clone());
 }
 }
 if let Some(log)=&self.log{
 ui.strong(format!("Git · {} · {} коммитов",log.branch,log.commits.len()));
 ui.add_enabled_ui(self.pending.is_none(),|ui|{
 egui::ComboBox::from_id_salt("history_branch").selected_text(&log.branch).show_ui(ui,|ui|{
 for name in &log.branches{if ui.selectable_label(name==&log.branch,name).clicked(){branch=Some(name.clone());}}
 });
 });
 for (id,subject) in &log.commits{
 if ui.add_enabled(self.pending.is_none(),egui::Button::new(format!("{}  {subject}",id.chars().take(8).collect::<String>()))).clicked(){request=Some(id.clone());}
 }
 }
 });
 if request.is_some()||branch.is_some(){self.request(doc,request,branch); }
 if let Some(pair)=&self.selected{
 ui.separator();
 ui.heading(format!("{} → текущая версия",pair.title));
 egui::ScrollArea::both().id_salt("comparison").max_height(310.).show(ui,|ui|{
 patch=widgets(ui,pair,doc);
 compare(ui,"RUI",&pair.source,&doc.current.source);
 compare(ui,"Rust",&pair.rust,&doc.current.rust);
 });
 ui.small("Восстановление меняет оба буфера. Файлы на диске останутся прежними до сохранения.");
 let changed=pair.source!=doc.current.source||pair.rust!=doc.current.rust;
 restore=ui.add_enabled(changed&&self.pending.is_none(),egui::Button::new("Восстановить в редакторе")).clicked();
 }
 });
        self.open = open;
        if let Some((form, id, node)) = patch {
            let before = Pair::capture(doc, "До переноса свойства".into());
            if doc.replace_widget(&form, &id, node) {
                self.local.insert(0, before);
                self.local.truncate(20);
                self.error.clear();
                return true;
            }
            self.error = "Не удалось перенести свойство. Проверьте совместимость значений.".into();
        }
        if restore && let Some(pair) = self.selected.take() {
            self.capture(doc);
            doc.restore_buffers(pair.source, pair.rust);
            self.open = false;
            return true;
        }
        false
    }
}

fn compare(ui: &mut egui::Ui, label: &str, old: &str, new: &str) {
    ui.strong(label);
    if old == new {
        ui.label("Без изменений");
        return;
    }
    let left: Vec<_> = old.split_inclusive('\n').collect();
    let right: Vec<_> = new.split_inclusive('\n').collect();
    let prefix = left.iter().zip(&right).take_while(|(a, b)| a == b).count();
    let suffix = left
        .iter()
        .rev()
        .zip(right.iter().rev())
        .take(left.len().min(right.len()) - prefix)
        .take_while(|(a, b)| a == b)
        .count();
    for (lines, sign, color) in [
        (&left, "−", egui::Color32::from_rgb(185, 55, 50)),
        (&right, "+", egui::Color32::from_rgb(22, 120, 72)),
    ] {
        let count = lines.len() - prefix - suffix;
        for (i, line) in lines.iter().enumerate().skip(prefix).take(count.min(100)) {
            let content = line
                .strip_suffix('\n')
                .map_or_else(|| format!("{line} ⏎ отсутствует"), str::to_owned);
            ui.colored_label(
                color,
                egui::RichText::new(format!("{sign} {}  {content}", i + 1)).monospace(),
            );
        }
        if count > 100 {
            ui.label(format!("Ещё {} строк", count - 100));
        }
    }
}

#[test]
fn restore_pair_is_one_edit() -> std::io::Result<()> {
    let path = std::env::temp_dir().join(format!("rui-unsaved-{}.rui", std::process::id()));
    let mut doc = Document::draft(
        path.clone(),
        "Window Demo { Column {} }",
        Some("fn original() {}"),
    )?;
    doc.edit_source("незаконченная форма".into());
    doc.edit_rust("fn draft() {}".into());
    let before = doc.current.clone();
    doc.restore_buffers(
        "Window Demo { Column { Label \"Тест\" } }".into(),
        "fn restored() {}".into(),
    );
    assert!(doc.current.valid());
    let after = doc.current.clone();
    doc.undo();
    assert!(doc.current == before);
    doc.redo();
    assert!(doc.current == after);
    assert!(!path.exists() && !doc.rust_path().exists());
    Ok(())
}

fn widgets(
    ui: &mut egui::Ui,
    pair: &Pair,
    doc: &Document,
) -> Option<(String, String, studio_core::Node)> {
    ui.strong("Виджеты · выбранная → текущая");
    let Some((old, new)) = pair
        .widgets
        .as_ref()
        .zip(doc.current.widgets())
        .filter(|(a, b)| a.form == b.form)
    else {
        ui.small("Для сравнения виджетов нужны корректные формы с общими метаданными.");
        return None;
    };
    let mut patch = None;
    let label =
        |n: &studio_core::Node| format!("{} {}", n.kind.name(), n.name.as_deref().unwrap_or(""));
    if old.nodes == new.nodes {
        ui.label("Без изменений");
    }
    for (id, (path, a)) in &old.nodes {
        let Some((dest, b)) = new.nodes.get(id) else {
            ui.label(format!("− {} {path}", label(a))).on_hover_text(id);
            continue;
        };
        if path == dest && a == b {
            continue;
        }
        ui.strong(format!("{} {path} → {} {dest}", label(a), label(b)))
            .on_hover_text(id);
        if a.kind != b.kind {
            continue;
        }
        macro_rules! fields{
            ($($field:ident),*)=>{$(
                if a.$field!=b.$field{
                    ui.horizontal(|ui|{
                        if ui.small_button("Взять").on_hover_text("Перенести только это свойство из выбранной версии").clicked(){
                            let mut node=b.clone();
                            node.$field.clone_from(&a.$field);
                            patch=Some((old.form.clone(),id.clone(),node));
                        }
                        ui.label(format!("{}  {:?} → {:?}",stringify!($field),a.$field,b.$field));
                    });
                }
            )*};
        }
        fields!(
            text,
            placeholder,
            value,
            fill,
            enabled,
            visible,
            font_size,
            canvas,
            x,
            y,
            width,
            height,
            color,
            background,
            radius,
            handler,
            typed,
            on_change,
            on_submit
        );
    }
    for (id, (path, node)) in &new.nodes {
        if !old.nodes.contains_key(id) {
            ui.label(format!("+ {} {path}", label(node)))
                .on_hover_text(id);
        }
    }
    patch
}
