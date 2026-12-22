//! A project owns a directory of independent RUI/Rust form pairs.
use crate::Document;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const MARKER: &str = "rui-project.toml";
const FORMAT: &str = "format = 1\n";
const EMPTY: &str = "Window Main \"Новое окно\" padding=16 gap=8\n";

#[derive(Clone, Debug)]
pub struct Project {
    root: PathBuf,
}

fn regular_dir(path: &Path) -> io::Result<()> {
    if !fs::symlink_metadata(path)?.is_dir() {
        return Err(io::Error::other("Нужна обычная папка проекта"));
    }
    Ok(())
}

impl Project {
    /// Create a new directory. Existing directories are never overwritten.
    pub fn create(root: &Path) -> io::Result<Self> {
        fs::create_dir(root)?;
        fs::create_dir(root.join("forms"))?;
        let project = Self {
            root: root.to_owned(),
        };
        project.add_form("main", EMPTY, None)?;
        let mut marker = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(root.join(MARKER))?;
        std::io::Write::write_all(&mut marker, FORMAT.as_bytes())?;
        marker.sync_all()?;
        Ok(project)
    }
    pub fn open(root: &Path) -> io::Result<Self> {
        regular_dir(root)?;
        regular_dir(&root.join("forms"))?;
        if crate::files::read(&root.join(MARKER))?.as_deref() != Some(FORMAT) {
            return Err(io::Error::other("Неизвестный формат проекта RUI"));
        }
        Ok(Self {
            root: root.to_owned(),
        })
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    fn form_path(&self, name: &str) -> io::Result<PathBuf> {
        if !rui_compiler::valid_name(name) || name.eq_ignore_ascii_case("mod") {
            return Err(io::Error::other(
                "Имя формы должно быть допустимым идентификатором Rust",
            ));
        }
        regular_dir(&self.root.join("forms"))?;
        Ok(self.root.join("forms").join(format!("{name}.rui")))
    }
    pub fn forms(&self) -> io::Result<Vec<String>> {
        regular_dir(&self.root.join("forms"))?;
        let mut names = Vec::new();
        for entry in fs::read_dir(self.root.join("forms"))? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "rui")
                && let Some(name) = path.file_stem().and_then(|s| s.to_str())
                && self.form_path(name).is_ok()
            {
                names.push(name.to_owned());
            }
        }
        names.sort();
        Ok(names)
    }
    pub fn open_form(&self, name: &str) -> io::Result<Document> {
        let path = self.form_path(name)?;
        if crate::files::read(&path)?.is_none() {
            return Err(io::Error::new(io::ErrorKind::NotFound, "Форма не найдена"));
        }
        Document::open(path, EMPTY)
    }
    pub fn add_form(&self, name: &str, source: &str, rust: Option<&str>) -> io::Result<Document> {
        let mut doc = Document::draft(self.form_path(name)?, source, rust)?;
        doc.save()?;
        Ok(doc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn project_forms_are_independent() -> io::Result<()> {
        let root = std::env::temp_dir().join(format!(
            "rui-project-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_nanos()
        ));
        let project = Project::create(&root)?;
        assert_eq!(project.forms()?, vec!["main"]);
        project.add_form("settings", "Window Settings \"Настройки\"\n", None)?;
        assert!(project.add_form("settings", EMPTY, None).is_err());
        assert!(project.add_form("../escape", EMPTY, None).is_err());
        assert!(Project::create(&root).is_err());
        let reopened = Project::open(&root)?;
        assert_eq!(reopened.forms()?, vec!["main", "settings"]);
        assert!(
            reopened
                .open_form("settings")?
                .path()
                .ends_with("settings.rui")
        );
        assert!(root.join("forms/settings.rs").is_file());
        fs::remove_dir_all(root)
    }
}

impl Project {
    /// Capture and validate every saved form before starting a build.
    pub fn sources(&self) -> io::Result<crate::export::ProjectSources> {
        let mut names = self.forms()?;
        if let Some(i) = names.iter().position(|name| name == "main") {
            names.swap(0, i);
        }
        let forms = names
            .into_iter()
            .map(|name| {
                let sources = self.open_form(&name)?.sources()?;
                Ok((name, sources))
            })
            .collect::<io::Result<Vec<_>>>()?;
        if forms.is_empty() {
            return Err(io::Error::other("В проекте нет форм"));
        }
        Ok(crate::export::ProjectSources {
            root: self.root.clone(),
            forms,
        })
    }
}

#[cfg(test)]
mod export_tests {
    use super::*;
    #[test]
    fn exports_every_form_to_one_snapshot() -> io::Result<()> {
        let root = std::env::temp_dir().join(format!(
            "rui-multi-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_nanos()
        ));
        let project = Project::create(&root)?;
        project.add_form(
            "settings",
            "Window settings \"Настройки\"\n    Button home \"Назад\"\n        OnClick go_home\n",
            Some("include!(concat!(env!(\"OUT_DIR\"), \"/greeting.rs\"));\n#[derive(Default)] pub struct State {}\nimpl Form { fn go_home(&mut self) { self.navigation.go(\"main\"); } }\n"),
        )?;
        let exported = project.sources()?.export()?;
        assert!(exported.dir.join("src/greeting/view.rui").is_file());
        assert!(exported.dir.join("src/form_settings/view.rui").is_file());
        assert!(fs::read_to_string(exported.dir.join("build.rs"))?.contains("form_settings"));
        assert!(fs::read_to_string(exported.dir.join("src/main.rs"))?.contains("form_settings"));
        if std::env::var_os("RUI_TEST_MULTI_COMPILE").is_some() {
            let status = std::process::Command::new("cargo")
                .args(["run", "--locked", "--", "--smoke"])
                .current_dir(&exported.dir)
                .status()?;
            assert!(status.success());
        }
        fs::remove_dir_all(root)
    }
}
