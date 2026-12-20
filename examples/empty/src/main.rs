//! Smallest window for the RUI-001 graphics and binary-size baseline.
struct Empty;

impl eframe::App for Empty {
    fn ui(&mut self, ui: &mut eframe::egui::Ui, _frame: &mut eframe::Frame) {
        eframe::egui::CentralPanel::default().show(ui, |_| {});
    }
}

fn main() -> eframe::Result {
    eframe::run_native(
        "RUI · Baseline",
        Default::default(),
        Box::new(|_| Ok(Box::new(Empty))),
    )
}
