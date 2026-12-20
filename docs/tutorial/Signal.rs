include!(concat!(env!("OUT_DIR"), "/greeting.rs"));

#[derive(Default)]
pub struct State {
    pub applied: u64,
}

impl Form {
    fn apply_click(&mut self) {
        self.state.applied = self.state.applied.saturating_add(1);
        if self.ui.enabled.checked() {
            self.ui.status.set_text(format!(
                "{} · {}",
                self.ui.channel.selected(),
                self.ui.mode.selected()
            ));
        } else {
            self.ui.status.set_text("Сигнал отключён");
        }
    }
}

#[test]
fn choose_and_apply() {
    let mut f = Form::__rui_new(State::default());
    let mut events = rui_runtime::Pending::default();
    if let (Some(channel), Some(mode), Some(button)) = (f.plan.key(1), f.plan.key(2), f.plan.key(4))
    {
        events.change(channel, 2);
        events.change(mode, 1);
        events.click(1, 0, button);
        f.__rui_commit(events);
    }
    assert_eq!(f.ui.status.text(), "Канал C · Ручной");
    f.ui.enabled.set_checked(false);
    f.apply_click();
    assert_eq!(f.ui.status.text(), "Сигнал отключён");
}
