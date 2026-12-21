include!(concat!(env!("OUT_DIR"), "/greeting.rs"));

#[derive(Default)]
pub struct State {
    saves: u64,
}

impl Form {
    fn save_click(&mut self) {
        self.state.saves = self.state.saves.saturating_add(1);
        self.ui.save.set_text(format!("Сохранено · {}", self.state.saves));
    }

    fn autosave_changed(&mut self) {
        let caption = if self.ui.autosave.checked() {
            "Сохранить"
        } else {
            "Вручную"
        };
        self.ui.save.set_text(caption);
    }
}
