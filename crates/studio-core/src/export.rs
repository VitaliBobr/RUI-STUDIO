//! Each export creates an independent Cargo workspace with a frozen SDK.
//! The caller decides when to compile it. Editing and preview never launch Cargo.
use crate::Document;
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Host,
    LinuxArm64,
}
pub const ARM: &str = "aarch64-unknown-linux-gnu";

macro_rules! file {
    ($path:literal) => {
        ($path, include_str!(concat!("../../../", $path)))
    };
}
const SDK: &[(&str, &str)] = &[
    ("rui.toml", "language = \"2.0\"\n"),
    ("Cargo.toml", include_str!("../template/manifest.toml")),
    ("Cargo.lock", include_str!("../template/Cargo.lock")),
    (
        "rust-toolchain.toml",
        "[toolchain]\nchannel = \"1.100.1\"\nprofile = \"minimal\"\n",
    ),
    (
        "src/main.rs",
        concat!(
            "mod greeting;\n",
            include_str!("../../../examples/greeting/src/host.rs")
        ),
    ),
    (".gitignore", "/target/\n/dist/\n/cargo.log\n"),
    (
        "README.md",
        "# RUI application\n\nФорма лежит в src/greeting/view.rui, обработчики — в src/greeting/mod.rs. Сборка приложения выполняется командой \u{60}cargo build --release --locked\u{60}. Версия Rust указана в rust-toolchain.toml. Проект не требует RUI Studio. Собственные файлы приложения можно менять независимо от встроенных библиотек в crates. Лицензии SDK приведены в каталоге crates.\n",
    ),
    ("crates/LICENSE-MIT", include_str!("../../../LICENSE-MIT")),
    (
        "crates/LICENSE-APACHE",
        include_str!("../../../LICENSE-APACHE"),
    ),
    file!("crates/rui-model/Cargo.toml"),
    file!("crates/rui-model/src/lib.rs"),
    file!("crates/rui-compiler/Cargo.toml"),
    file!("crates/rui-compiler/src/lib.rs"),
    file!("crates/rui-compiler/src/generate.rs"),
    file!("crates/rui-compiler/src/syntax.rs"),
    file!("crates/rui-compiler/src/syntax/indent.rs"),
    file!("crates/rui-runtime/Cargo.toml"),
    file!("crates/rui-runtime/src/lib.rs"),
    file!("crates/rui-runtime/src/ownership.rs"),
    file!("crates/rui-build/Cargo.toml"),
    file!("crates/rui-build/src/lib.rs"),
    file!("crates/rui-egui/Cargo.toml"),
    file!("crates/rui-egui/src/lib.rs"),
];
pub struct Sources {
    pub view: String,
    pub rust: String,
    pub origin: PathBuf,
}
impl Document {
    pub fn sources(&self) -> io::Result<Sources> {
        rui_compiler::check_version(self.path().parent().unwrap_or_else(|| Path::new(".")))
            .map_err(io::Error::other)?;
        self.validate()?;
        Ok(Sources {
            view: self.view.encode(&self.current.source),
            rust: self.logic.encode(&self.current.rust),
            origin: std::path::absolute(self.path())?,
        })
    }
}
#[derive(Debug, Clone)]
pub struct Project {
    pub dir: PathBuf,
    cache: PathBuf,
}

fn directory(path: &Path) -> io::Result<()> {
    match fs::create_dir(path) {
        Ok(()) => Ok(()),
        Err(e)
            if e.kind() == io::ErrorKind::AlreadyExists && fs::symlink_metadata(path)?.is_dir() =>
        {
            Ok(())
        }
        Err(e) => Err(e),
    }
}
impl Sources {
    pub fn export(&self) -> io::Result<Project> {
        static ID: AtomicU64 = AtomicU64::new(0);
        let root = self.origin.with_extension("rui-build");
        directory(&root)?;
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_millis();
        let dir = root.join(format!(
            "{time}-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir)?;
        // Cargo can reuse a newer generated module when older snapshots share
        // a target directory. A deliberately absent input forces regeneration.
        let mut build = String::from(
            "fn main() -> Result<(), Box<dyn std::error::Error>> { println!(\"cargo::rerun-if-changed=.rui-always-regenerate\"); rui_build::compile(\"greeting\")?;",
        );
        if let Some((_, tail)) = self
            .rust
            .split_once(r#"include!(concat!(env!("OUT_DIR"), "/"#)
            && let Some((module, _)) = tail.split_once(".rs\"))")
            && module != "greeting"
            && rui_compiler::valid_name(module)
        {
            build.push_str(&format!(r#"std::fs::copy(std::path::Path::new(&std::env::var("OUT_DIR")?).join("greeting.rs"),std::path::Path::new(&std::env::var("OUT_DIR")?).join("{module}.rs"))?;"#));
        }
        build.push_str("Ok(()) }");
        for (name, data) in SDK.iter().copied().chain([
            ("build.rs", build.as_str()),
            ("src/greeting/view.rui", self.view.as_str()),
            ("src/greeting/mod.rs", self.rust.as_str()),
        ]) {
            let dest = dir.join(name);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut f = fs::File::create_new(dest)?;
            f.write_all(data.as_bytes())?;
        }
        Ok(Project {
            dir,
            cache: root.join("target"),
        })
    }
}
impl Project {
    pub fn log_tail(&self) -> String {
        let read = || -> io::Result<String> {
            let mut f = fs::File::open(self.dir.join("cargo.log"))?;
            let n = f.metadata()?.len();
            f.seek(SeekFrom::Start(n.saturating_sub(24 * 1024)))?;
            let mut bytes = Vec::new();
            f.take(24 * 1024).read_to_end(&mut bytes)?;
            Ok(String::from_utf8_lossy(&bytes).into_owned())
        };
        read().unwrap_or_default()
    }

    /// The process receives literal arguments. Logs go to a file, avoiding pipe deadlocks.
    pub fn build(&self, target: Target, stop: &AtomicBool) -> io::Result<PathBuf> {
        // Serialize publication as well as Cargo when two Studio instances share a cache.
        let guard = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(self.cache.with_file_name(".rui-build.lock"))?;
        guard
            .try_lock()
            .map_err(|_| io::Error::other("Другая копия Studio уже собирает этот проект"))?;
        // Cargo creates CACHEDIR.TAG only when it creates the directory.
        // Leave legacy untagged directories alone, even on a second build.
        let mut cache = self.cache.clone();
        if cache.try_exists()? {
            directory(&cache)?;
            if !cache.join("CACHEDIR.TAG").is_file() {
                cache.push("rui-cargo");
            }
        }
        if cache.try_exists()? {
            directory(&cache)?;
        }
        let log = fs::File::create_new(self.dir.join("cargo.log"))?;
        let mut cargo = Command::new("cargo");
        cargo
            .current_dir(&self.dir)
            .args([
                "build",
                "--locked",
                "--release",
                "--message-format=short",
                "--color",
                "never",
                "--target-dir",
            ])
            .arg(&cache)
            .stdin(Stdio::null())
            .stdout(Stdio::from(log.try_clone()?))
            .stderr(Stdio::from(log));
        let mut bin = cache.clone();
        let info = Command::new("rustc")
            .current_dir(&self.dir)
            .arg("-vV")
            .output()?;
        let info = String::from_utf8_lossy(&info.stdout);
        let triple = if target == Target::LinuxArm64 {
            ARM
        } else {
            info.lines()
                .find_map(|s| s.strip_prefix("host: "))
                .ok_or_else(|| io::Error::other("Не удалось определить платформу Rust"))?
        };
        cargo.args(["--target", triple]);
        bin.push(triple);
        let filename = if cfg!(windows) && target == Target::Host {
            "rui-app.exe"
        } else {
            "rui-app"
        };
        bin.push("release");
        bin.push(filename);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cargo.creation_flags(0x08000000);
        }
        if stop.load(Ordering::Acquire) {
            return Err(io::Error::other("Сборка остановлена"));
        }
        if cache.join(triple).exists() {
            let clean = Command::new("cargo")
                .current_dir(&self.dir)
                .args([
                    "clean",
                    "--locked",
                    "--release",
                    "-p",
                    "rui-app",
                    "-p",
                    "rui-model",
                    "-p",
                    "rui-runtime",
                    "-p",
                    "rui-egui",
                    "-p",
                    "rui-compiler",
                    "-p",
                    "rui-build",
                    "--target",
                    triple,
                    "--target-dir",
                ])
                .arg(&cache)
                .status()?;
            if !clean.success() {
                return Err(io::Error::other("Не удалось очистить кеш приложения"));
            }
        }
        let mut child=cargo.spawn().map_err(|e|if e.kind()==io::ErrorKind::NotFound{
            io::Error::other("Cargo не найден. Установите Rust через rustup и перезапустите Studio. Проект уже экспортирован")
        }else{e})?;
        loop {
            if stop.load(Ordering::Acquire) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(io::Error::other("Сборка остановлена"));
            }
            if let Some(status) = child.try_wait()? {
                if !status.success() {
                    return Err(io::Error::other(format!(
                        "Cargo завершился с ошибкой ({status})"
                    )));
                }
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let dist = self.dir.join("dist");
        fs::create_dir(&dist)?;
        let dest = dist.join(filename);
        fs::copy(bin, &dest)?;
        Ok(dest)
    }
}
