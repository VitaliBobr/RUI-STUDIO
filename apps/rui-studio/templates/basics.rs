include!(concat!(env!("OUT_DIR"), "/greeting.rs"));

#[derive(Default)]
pub struct State {}

impl Form {
    fn name_changed(&mut self, event: rui_runtime::ChangeEvent) {
        // on_change: новое значение уже записано в поле.
        if let rui_runtime::ChangeValue::Text(value) = event.value {
            self.ui.status.set_text(format!("Ввод: {value}"));
        }
    }

    fn name_submitted(&mut self, event: rui_runtime::SubmitEvent) {
        // on_submit: Enter в TextBox. event.text — отправленный текст.
        self.ui
            .status
            .set_text(format!("Отправлено: {}", event.text.trim()));
    }

    fn level_changed(&mut self, event: rui_runtime::ChangeEvent) {
        // Числовое значение Slider передаётся как ChangeValue::Value(u8).
        if let rui_runtime::ChangeValue::Value(level) = event.value {
            self.ui.progress.set_value(level);
        }
    }

    fn show_summary(&mut self, event: rui_runtime::ClickEvent) {
        // self.ui.<имя> — именованный элемент. Сначала читаем, потом записываем.
        let name = self.ui.name.text().trim();
        let name = if name.is_empty() { "гость" } else { name };
        let level = self.ui.level.value();
        let mut message = format!("Привет, {name}! Уровень: {level}%");
        if self.ui.details.checked() {
            let color = self.ui.color.selected();
            let mode = self.ui.mode.selected();
            message.push_str(&format!(
                " · Цвет: {color} · Режим: {mode} · Кнопка: {}",
                event.sender.local
            ));
        }
        self.ui.status.set_text(message);
    }

    fn reset(&mut self) {
        // Без (event) обработчик принимает только &mut self.
        self.ui.name.set_text("");
        self.ui.details.set_checked(false);
        self.ui.color.set_value(0);
        self.ui.mode.set_value(1);
        self.ui.level.set_value(25);
        // Программная запись не вызывает on_change: обновляем шкалу явно.
        self.ui.progress.set_value(25);
        self.ui.status.set_text("Здесь появится результат");
    }
}
