use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

pub fn read(path: &Path) -> io::Result<Option<String>> {
    match fs::symlink_metadata(path) {
        Ok(meta) if !meta.is_file() || meta.len() > rui_model::MAX_SOURCE as u64 => {
            Err(io::Error::other(format!(
                "Нужен обычный файл до 256 КиБ · {}",
                path.display()
            )))
        }
        Ok(_) => fs::read_to_string(path).map(Some),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub struct Change<'a> {
    pub path: &'a Path,
    pub old: Option<&'a str>,
    pub text: &'a str,
}
struct Staged(PathBuf);
impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
impl Change<'_> {
    fn check(&self) -> io::Result<()> {
        if read(self.path)?.as_deref() != self.old {
            return Err(io::Error::other(format!(
                "Файл изменён вне Studio. Запись отменена · {}",
                self.path.display()
            )));
        }
        Ok(())
    }
    fn stage(&self) -> io::Result<Staged> {
        if self.text.len() > rui_model::MAX_SOURCE {
            return Err(io::Error::other("Файл больше 256 КиБ"));
        }
        let path = self.path.with_added_extension(format!(
            "{}-{}.tmp",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_nanos()
        ));
        let mut f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)?;
        let tmp = Staged(path);
        if self.old.is_some() {
            f.set_permissions(fs::metadata(self.path)?.permissions())?;
        }
        f.write_all(self.text.as_bytes())?;
        f.sync_all()?;
        drop(f);
        Ok(tmp)
    }
    fn install(&self, tmp: &Staged) -> io::Result<()> {
        self.check()?;
        if self.old.is_some() {
            fs::rename(&tmp.0, self.path)
        } else {
            fs::hard_link(&tmp.0, self.path)
        }
    }
    fn rollback(&self) -> io::Result<()> {
        let restore = Change {
            path: self.path,
            old: Some(self.text),
            text: self.old.unwrap_or_default(),
        };
        restore.check()?;
        if self.old.is_some() {
            restore.install(&restore.stage()?)
        } else {
            fs::remove_file(self.path)
        }
    }
}

pub(super) fn install_pair(changes: &[Change<'_>]) -> io::Result<()> {
    for change in changes {
        change.check()?;
    }
    let pending = changes
        .iter()
        .filter(|c| c.old != Some(c.text))
        .map(|c| Ok((c, c.stage()?)))
        .collect::<io::Result<Vec<_>>>()?;
    let mut done: Vec<&Change<'_>> = Vec::new();
    for (c, tmp) in &pending {
        if let Err(e) = c.install(tmp) {
            for earlier in done.into_iter().rev() {
                earlier.rollback().map_err(|other| {
                    io::Error::other(format!(
                        "Ошибка сохранения {e}. Не удалось восстановить файл · {other}"
                    ))
                })?;
            }
            return Err(e);
        }
        done.push(c);
        #[cfg(test)]
        if done.len() == 1 && std::env::var_os("RUI_TEST_STOP_PAIR").is_some() {
            std::process::exit(86);
        }
    }
    Ok(())
}

// Pair journal stores old and new UTF-8 bytes with explicit lengths. The file
// names come from Document, never from the contents of the journal.
fn journal(view: &Path) -> PathBuf {
    view.with_added_extension("pending")
}
fn conflict() -> io::Error {
    io::Error::other("Конфликт восстановления. Проверьте файлы формы и журнал .pending")
}
fn take<'a>(input: &mut &'a [u8]) -> io::Result<Option<&'a str>> {
    let (n, rest) = input.split_at_checked(4).ok_or_else(conflict)?;
    let n = u32::from_le_bytes(n.try_into().map_err(|_| conflict())?);
    *input = rest;
    if n == u32::MAX {
        return Ok(None);
    }
    let (value, rest) = input.split_at_checked(n as usize).ok_or_else(conflict)?;
    *input = rest;
    Ok(Some(std::str::from_utf8(value).map_err(|_| conflict())?))
}
// Detect incomplete records and accidental corruption, not an authenticity check.
fn checksum(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf29ce484222325u64, |sum, b| {
        (sum ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    })
}
pub fn recover(rust: &Path, view: &Path) -> io::Result<()> {
    let path = journal(view);
    let meta = match fs::symlink_metadata(&path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if !meta.is_file() || meta.len() > 4 * rui_model::MAX_SOURCE as u64 + 32 {
        return Err(conflict());
    }
    let file = fs::OpenOptions::new().read(true).write(true).open(&path)?;
    file.try_lock().map_err(|_| conflict())?;
    let mut data = Vec::new();
    (&file)
        .take(4 * rui_model::MAX_SOURCE as u64 + 33)
        .read_to_end(&mut data)?;
    let (data, check) = data
        .split_at_checked(data.len().saturating_sub(8))
        .ok_or_else(conflict)?;
    if check != checksum(data).to_le_bytes() {
        return Err(conflict());
    }
    let mut input = data.strip_prefix(b"RUI1").ok_or_else(conflict)?;
    let mut pending = Vec::new();
    let mut installed = false;
    for dest in [rust, view] {
        let old = take(&mut input)?;
        let text = take(&mut input)?.ok_or_else(conflict)?;
        let current = read(dest)?;
        if current.as_deref() == old {
            pending.push(Change {
                path: dest,
                old,
                text,
            });
        } else if current.as_deref() == Some(text) {
            installed = true;
        } else {
            return Err(conflict());
        }
    }
    if !input.is_empty() {
        return Err(conflict());
    }
    if installed && pending.iter().any(|c| c.path == rust) {
        return Err(conflict());
    }
    if installed {
        install_pair(&pending)?;
    }
    fs::remove_file(path)
}
pub fn write(changes: &[Change<'_>]) -> io::Result<()> {
    let [rust, view] = changes else {
        return Err(conflict());
    };
    if journal(view.path).try_exists()? {
        return Err(conflict());
    }
    if changes.iter().any(|c| c.old == Some(c.text)) {
        return install_pair(changes);
    }
    let path = journal(view.path);
    let tmp = path.with_added_extension(format!("{}.tmp", std::process::id()));
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp)?;
    let staged = Staged(tmp);
    file.try_lock().map_err(|_| conflict())?;
    let mut record = b"RUI1".to_vec();
    for c in [rust, view] {
        c.check()?;
        for value in [c.old, Some(c.text)] {
            if value.is_some_and(|s| s.len() > rui_model::MAX_SOURCE) {
                return Err(conflict());
            }
            record.write_all(&value.map_or(u32::MAX, |s| s.len() as u32).to_le_bytes())?;
            if let Some(s) = value {
                record.extend_from_slice(s.as_bytes());
            }
        }
    }
    file.write_all(&record)?;
    file.write_all(&checksum(&record).to_le_bytes())?;
    file.sync_all()?;
    fs::hard_link(&staged.0, &path)?;
    drop(staged);
    let result = install_pair(changes);
    if result.is_ok() || changes.iter().all(|c| c.check().is_ok()) {
        fs::remove_file(path)?;
    }
    result
}
