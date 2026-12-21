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
