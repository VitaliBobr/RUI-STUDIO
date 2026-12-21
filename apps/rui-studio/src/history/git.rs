use std::{
    io::{self, Read},
    path::Path,
    process::{Command, Stdio},
};

pub struct Log {
    pub branches: Vec<String>,
    pub branch: String,
    pub commits: Vec<(String, String)>,
}

fn git(dir: &Path, args: &[&str]) -> io::Result<String> {
    let mut child = Command::new("git")
        .current_dir(dir)
        .args(["--no-pager", "--literal-pathspecs", "--no-optional-locks"])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut bytes = Vec::new();
    let result = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("Нет вывода Git"))?
        .take(1048577)
        .read_to_end(&mut bytes);
    if result.is_err() || bytes.len() > 1048576 {
        let _ = child.kill();
    }
    let status = child.wait()?;
    result?;
    if bytes.len() > 1048576 {
        return Err(io::Error::other("Ответ Git превышает 1 МиБ"));
    }
    if !status.success() {
        return Err(io::Error::other(
            "Проверьте репозиторий и наличие обоих файлов в выбранном коммите",
        ));
    }
    String::from_utf8(bytes).map_err(io::Error::other)
}

fn name(path: &Path) -> io::Result<&str> {
    path.file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| io::Error::other("Имя файла не в UTF-8"))
}

pub fn log(dir: &Path, view: &Path, rust: &Path, selected: Option<&str>) -> io::Result<Log> {
    let branches: Vec<String> = git(dir, &["for-each-ref", "--format=%(refname)", "refs/heads/"])?
        .lines()
        .filter_map(|s| s.strip_prefix("refs/heads/").map(str::to_owned))
        .collect();
    let (branch, revision) = match selected {
        Some(name) if branches.iter().any(|b| b == name) => {
            (name.to_owned(), format!("refs/heads/{name}"))
        }
        Some(_) => return Err(io::Error::other("Ветка недоступна")),
        None => (
            git(dir, &["rev-parse", "--abbrev-ref", "HEAD"])?,
            String::from("HEAD"),
        ),
    };
    let raw = git(
        dir,
        &[
            "log",
            "-40",
            "--no-show-signature",
            "--format=%H %cs %s",
            &revision,
            "--",
            name(view)?,
            name(rust)?,
        ],
    )?;
    let commits = raw
        .lines()
        .filter_map(|line| line.split_once(' '))
        .filter(|(id, _)| valid(id))
        .map(|(id, subject)| (id.to_owned(), subject.chars().take(120).collect()))
        .collect();
    Ok(Log {
        branches,
        branch: branch.trim().to_owned(),
        commits,
    })
}
fn valid(id: &str) -> bool {
    matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn read(dir: &Path, path: &Path, id: &str) -> io::Result<String> {
    if !valid(id) {
        return Err(io::Error::other("Некорректный идентификатор коммита"));
    }
    let raw = git(
        dir,
        &["cat-file", "blob", &format!("{id}:./{}", name(path)?)],
    )?;
    let text = raw
        .strip_prefix('\u{feff}')
        .unwrap_or(&raw)
        .replace("\r\n", "\n");
    if text.contains('\0') || text.chars().count() > 262144 {
        return Err(io::Error::other("Файл не подходит для редактора"));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_preserves_unsaved_work() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "rui-history-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_nanos()
        ));
        let nested = dir.join("nested");
        std::fs::create_dir_all(&nested)?;
        let run = |args: &[&str]| -> io::Result<()> {
            assert!(
                Command::new("git")
                    .current_dir(&dir)
                    .args([
                        "-c",
                        "user.name=Studio",
                        "-c",
                        "user.email=test@example.invalid",
                        "-c",
                        "commit.gpgsign=false"
                    ])
                    .args(args)
                    .status()?
                    .success()
            );
            Ok(())
        };
        run(&["init", "-q"])?;
        let view = nested.join("Моя форма.rui");
        let rust = nested.join("mod.rs");
        std::fs::write(&view, "Привет\n")?;
        std::fs::write(&rust, "fn demo() {}")?;
        run(&["add", "."])?;
        run(&["commit", "-qm", "first"])?;
        std::fs::write(&view, "черновик")?;
        let entries = log(&nested, &view, &rust, None)?;
        run(&["branch", "feature/demo"])?;
        assert!(log(&nested, &view, &rust, Some("--all")).is_err());
        let other = log(&nested, &view, &rust, Some("feature/demo"))?;
        assert!(other.branches.contains(&other.branch));
        assert_eq!(other.commits, entries.commits);
        let (id, _) = entries
            .commits
            .first()
            .ok_or_else(|| io::Error::other("empty history"))?;
        assert!(!entries.branch.is_empty());
        assert_eq!(read(&nested, &view, id)?, "Привет\n");
        assert_eq!(read(&nested, &rust, id)?, "fn demo() {}");
        assert!(read(&nested, &rust, "--help").is_err());
        assert_eq!(std::fs::read_to_string(view)?, "черновик");
        std::fs::remove_dir_all(dir)
    }
}
