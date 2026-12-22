include!(concat!(env!("OUT_DIR"), "/form_events.rs"));

#[derive(Default)]
pub struct State {
    pub log: Vec<String>,
}

impl Form {
    fn changed(&mut self, event: rui_runtime::ChangeEvent) {
        self.state.log.push(format!(
            "{}: {:?} -> {:?}",
            event.sender.local, event.previous, event.value
        ));
    }
    fn submitted(&mut self, event: rui_runtime::SubmitEvent) {
        self.state.log.push(format!("Enter: {}", event.text));
    }
    fn toggled(&mut self, event: rui_runtime::ChangeEvent) {
        self.state.log.push(format!("Enabled: {:?}", event.value));
    }
    fn done(&mut self) {
        self.state
            .log
            .push(format!("Done: {}", self.ui.entry.text()));
    }
}

#[cfg(test)]
mod action_tests {
    use super::*;
    use rui_runtime::Action;

    #[test]
    fn numeric_actions_clamp_and_report_missing_targets() -> Result<(), rui_runtime::ActionError> {
        let mut form = Form::__rui_new(State::default());
        form.apply(Action::set_value(widgets::enabled, 100))?;
        assert!(form.ui.enabled.checked());
        form.apply(Action::set_value(widgets::enabled, 0))?;
        assert!(!form.ui.enabled.checked());
        let missing = Action::SetText {
            target: "missing",
            text: "x".into(),
        };
        assert_eq!(
            form.apply(missing),
            Err(rui_runtime::ActionError { target: "missing" })
        );
        Ok(())
    }
}
