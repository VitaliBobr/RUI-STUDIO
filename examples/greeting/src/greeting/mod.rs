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

#[cfg(test)]
mod action_tests {
    use super::*;
    use rui_runtime::Action;

    #[test]
    fn typed_actions_update_the_form() -> Result<(), rui_runtime::ActionError> {
        let mut form = Form::__rui_new(State::default());
        form.apply(Action::set_text(widgets::result, "Готово"))?;
        assert_eq!(form.ui.result.text(), "Готово");
        form.apply(Action::set_text(widgets::username, "Анна"))?;
        assert_eq!(form.ui.username.text(), "Анна");
        Ok(())
    }
}
