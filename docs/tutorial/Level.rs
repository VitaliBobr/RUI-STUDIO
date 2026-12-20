include!(concat!(env!("OUT_DIR"), "/greeting.rs"));

#[derive(Default)]
pub struct State {}

impl Form {
    fn apply_click(&mut self) {
        let level = if self.ui.enabled.checked() {
            self.ui.level.value()
        } else {
            0
        };
        self.ui.meter.set_value(level);
        self.ui
            .status
            .set_text(format!("Уровень сигнала — {level}%"));
    }
}

#[test]
fn apply_after_input() {
    let mut f = Form::__rui_new(State::default());
    let mut events = rui_runtime::Pending::default();
    if let (Some(check), Some(slider), Some(button)) = (f.plan.key(0), f.plan.key(1), f.plan.key(2))
    {
        events.change(slider, 82);
        events.click(1, 0, button.clone());
        f.__rui_commit(events);
        assert_eq!(f.ui.meter.value(), 82);
        let mut next = rui_runtime::Pending::default();
        next.change(check, 0);
        next.click(2, 0, button);
        f.__rui_commit(next);
    }
    assert_eq!(f.ui.status.text(), "Уровень сигнала — 0%");
    assert_eq!(f.ui.meter.value(), 0);
    assert_eq!(f.ui.level.value(), 82);
}
