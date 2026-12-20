include!(concat!(env!("OUT_DIR"), "/greeting.rs"));

#[derive(Default)]
pub struct State {
    count: u64,
}

impl Form {
    fn choose(&mut self, event: rui_runtime::ClickEvent) {
        self.state.count = self.state.count.saturating_add(1);
        let action = match event.sender.local.as_str() {
            "accept" => "Принято",
            "cancel" => "Отменено",
            _ => return,
        };
        let details = if self.ui.details.checked() {
            format!(" · {} · {:?}", event.sender.local, event.device)
        } else {
            String::new()
        };
        self.ui
            .status
            .set_text(format!("{} · {action}{details}", self.state.count));
    }

    fn clear(&mut self) {
        self.state.count = 0;
        self.ui.status.set_text("Ожидаю нажатия");
    }
}

#[test]
fn shared_handler() -> Result<(), &'static str> {
    let mut form = Form::__rui_new(State::default());
    let mut events = rui_runtime::Pending::default();
    for index in [1, 2] {
        events.click(1, index as u64, form.plan.key(index).ok_or("button")?);
    }
    form.__rui_commit(events);
    assert_eq!(form.ui.status.text(), "2 · Отменено · cancel · Unknown");
    let mut events = rui_runtime::Pending::default();
    events.click(2, 0, form.plan.key(5).ok_or("reset")?);
    form.__rui_commit(events);
    assert_eq!(form.state.count, 0);
    Ok(())
}
