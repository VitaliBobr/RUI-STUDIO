include!(concat!(env!("OUT_DIR"), "/second.rs"));
#[derive(Default)]
pub struct State {
    pub reset: bool,
}

impl Form {
    fn clear_click(&mut self) {
        self.state.reset = true;
        self.ui.username.set_text("");
        self.ui.result.set_text("Сброшено");
    }
}
