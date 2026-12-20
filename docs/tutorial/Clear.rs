include!(concat!(env!("OUT_DIR"), "/greeting.rs"));

#[derive(Default)]
pub struct State {
    pub clicks: u64,
}

impl Form {
    fn greet_click(&mut self) {
        self.state.clicks = self.state.clicks.saturating_add(1);
        let name = self.ui.username.text().trim();
        let who = if name.is_empty() { "мир" } else { name };
        self.ui.result.set_text(format!("Привет, {who}!"));
    }
}

impl Form {
    fn clear_click(&mut self) {
        self.ui.result.set_text("");
    }
}
