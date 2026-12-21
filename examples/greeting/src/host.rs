use rui_egui::Mode;
use rui_runtime::Pending;

struct App {
    form: greeting::Form,
    events: Pending,
}

impl App {
    fn new() -> Self {
        Self {
            form: greeting::Form::__rui_new(Default::default()),
            events: Pending::default(),
        }
    }
    fn commit(&mut self) {
        if !self.events.is_empty() {
            self.form.__rui_commit(std::mem::take(&mut self.events));
        }
    }
    fn draw(&mut self, ui: &mut egui::Ui) -> rui_egui::Painted {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(egui::Color32::WHITE))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .show(ui, |ui| {
                        rui_egui::column(
                            ui,
                            &self.form.plan,
                            &self.form.ui,
                            &self.form.anonymous,
                            &mut self.events,
                            Mode::Live,
                        )
                    })
                    .inner
            })
            .inner
    }
}
impl eframe::App for App {
    fn logic(&mut self, _: &egui::Context, _: &mut eframe::Frame) {
        self.commit();
    }
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.draw(ui);
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = App::new();
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--smoke")) {
        let ctx = egui::Context::default();
        rui_egui::configure(&ctx);
        let mut count = 0;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            count = app.draw(ui).bounds.len();
        });
        // This smoke check inspects paint commands without uploading textures.
        output.textures_delta.clear();
        if count != app.form.plan.children.iter().filter(|n| n.visible).count() || output.shapes.is_empty() {
            return Err("Пустой кадр".into());
        }
        println!(
            "OK · {} · {} · элементов {} · egui без окна",
            std::env::consts::ARCH,
            app.form.plan.title,
            count
        );
        return Ok(());
    }
    let title = app.form.plan.title.clone();
    let (width, height) = app.form.plan.size.unwrap_or((430, 260));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([f32::from(width), f32::from(height)]),
        ..Default::default()
    };
    eframe::run_native(
        &title,
        options,
        Box::new(move |cc| {
            rui_egui::configure(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )?;
    Ok(())
}
