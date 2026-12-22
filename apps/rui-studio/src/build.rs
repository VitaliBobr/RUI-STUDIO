use super::*;
use std::io;
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};
use studio_core::export::{Project, Target};

struct Worker {
    stop: Arc<AtomicBool>,
    events: mpsc::Receiver<Event>,
    refresh: Instant,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
enum Event {
    Project(Project),
    Finish(io::Result<Option<PathBuf>>),
}
#[derive(Default)]
pub(super) struct Builds {
    job: Option<Worker>,
    project: Option<Project>,
    pub(super) executable: Option<PathBuf>,
    output: String,
    title: String,
    failed: bool,
    pub visible: bool,
    pub arm: bool,
    can_run: bool,
}
impl Builds {
    pub fn running(&self) -> bool {
        self.job.is_some()
    }
    pub fn start(
        &mut self,
        doc: &Document,
        project: Option<&studio_core::project::Project>,
        compile: bool,
    ) -> io::Result<()> {
        if self.running() {
            return Err(io::Error::other("Дождитесь завершения сборки"));
        }
        let sources = if let Some(project) = project {
            Ok(project.sources()?)
        } else {
            Err(doc.sources()?)
        };
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = Arc::clone(&stop);
        let target = if self.arm {
            Target::LinuxArm64
        } else {
            Target::Host
        };
        std::thread::Builder::new()
            .name("rui-build".into())
            .spawn(move || {
                let result = (|| {
                    let project = match sources {
                        Ok(project) => project.export()?,
                        Err(single) => single.export()?,
                    };
                    let _ = tx.send(Event::Project(project.clone()));
                    if compile {
                        project.build(target, &cancel).map(Some)
                    } else {
                        Ok(None)
                    }
                })();
                let _ = tx.send(Event::Finish(result));
            })?;
        self.executable = None;
        self.can_run = target == Target::Host;
        self.project = None;
        self.job = Some(Worker {
            stop,
            events: rx,
            refresh: Instant::now(),
        });
        self.title = if compile {
            "Сборка приложения…"
        } else {
            "Экспорт проекта…"
        }
        .into();
        self.visible = true;
        self.output.clear();
        self.failed = false;
        Ok(())
    }
    fn reload(&mut self) {
        if let Some(p) = &self.project {
            self.output = p.log_tail();
        }
    }
    pub fn poll(&mut self, ctx: &egui::Context) -> Option<String> {
        loop {
            let job = self.job.as_mut()?;
            match job.events.try_recv() {
                Ok(Event::Project(project)) => self.project = Some(project),
                event => {
                    let result = match event {
                        Ok(Event::Finish(r)) => r,
                        Err(mpsc::TryRecvError::Disconnected) => {
                            Err(io::Error::other("Потеряно соединение с задачей сборки"))
                        }
                        _ => {
                            if job.refresh.elapsed() >= Duration::from_millis(300) {
                                job.refresh = Instant::now();
                                self.reload();
                            }
                            ctx.request_repaint_after(Duration::from_millis(140));
                            return None;
                        }
                    };
                    self.job = None;
                    self.reload();
                    match result {
                        Ok(Some(exe)) => {
                            self.executable = Some(exe);
                            self.title = "Приложение собрано".into();
                        }
                        Ok(None) => self.title = "Проект Cargo экспортирован".into(),
                        Err(e) => {
                            self.failed = true;
                            self.title = format!("Ошибка   {e}");
                            self.visible = true;
                        }
                    }
                    return Some(self.title.clone());
                }
            }
        }
    }
    pub fn panel(&mut self, ui: &mut Ui) {
        if !self.visible {
            return;
        }
        Panel::bottom("build")
            .default_size(166.)
            .resizable(true)
            .frame(strip(NAVY, 16, 8))
            .show(ui, |ui| {
                let path = self
                    .executable
                    .as_ref()
                    .or_else(|| self.project.as_ref().map(|p| &p.dir))
                    .map(|p| p.display().to_string());
                ui.horizontal(|ui| {
                    if self.running() {
                        ui.spinner();
                    }
                    let color = if self.failed {
                        C::from_rgb(255, 152, 152)
                    } else {
                        C::from_rgb(147, 235, 207)
                    };
                    ui.add(egui::Label::new(text(&self.title, 15., color)).truncate())
                        .on_hover_text(&self.title);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(button("Свернуть", WHITE, INK, 88.)).clicked() {
                            self.visible = false;
                        }
                        if let Some(job) = &self.job
                            && ui.add(button("Остановить", WHITE, INK, 106.)).clicked()
                        {
                            job.stop.store(true, Ordering::Release);
                        }
                        if let Some(path) = &path
                            && ui
                                .add(button("Копировать путь", WHITE, INK, 130.))
                                .clicked()
                        {
                            ui.ctx().copy_text(path.clone());
                        }
                        if self.can_run
                            && let Some(exe) = &self.executable
                            && ui
                                .add(button("Запустить", WHITE, BLUE, 106.))
                                .on_hover_text("Запустить собранный снимок с кодом Rust")
                                .clicked()
                        {
                            match std::process::Command::new(exe).spawn() {
                                Ok(mut child) => {
                                    let _ = std::thread::Builder::new().spawn(move || {
                                        let _ = child.wait();
                                    });
                                }
                                Err(e) => {
                                    self.title = format!("Ошибка запуска · {e}");
                                    self.failed = true;
                                }
                            }
                        }
                    });
                });
                if let Some(path) = path {
                    ui.add(
                        egui::Label::new(text(&path, 13., C::from_rgb(187, 203, 248))).truncate(),
                    )
                    .on_hover_text(path);
                }
                egui::ScrollArea::both()
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(text(&self.output, 13., WHITE).monospace())
                                .extend()
                                .selectable(true),
                        );
                    });
            });
    }
}
