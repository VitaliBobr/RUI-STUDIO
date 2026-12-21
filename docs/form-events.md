# События изменения и отправки

```rui
Window Profile "Профиль" {
    Column {
        TextBox username placeholder="Имя" on_change=edited(event) on_submit=save(event)
        Checkbox notify "Уведомления" on_change=notification_changed
        Label status ""
    }
}
```

- **`on_change`** поддерживают TextBox, Checkbox, Slider, ComboBox и RadioButton. Обработчик вызывается при изменении пользователем фактического значения; промежуточные значения одного кадра объединяются. Программные изменения из обработчиков не запускают новые события.
- **`on_submit`** поддерживает TextBox. Обычный Enter после ввода отправляет текущее значение поля. Потеря фокуса по клику или Tab не является отправкой.
- **`on_click`** и запись `-> handler` для Button работают по-прежнему.

```rust
impl Form {
    fn edited(&mut self, event: rui_runtime::ChangeEvent) {
        // event.sender.local — имя элемента, например "username".
        // event.previous и event.value: Text(String), Checked(bool) или Value(u8).
        if let rui_runtime::ChangeValue::Text(value) = event.value {
            self.ui.status.set_text(format!("{}: {value}", event.sender.local));
        }
    }

    fn save(&mut self, event: rui_runtime::SubmitEvent) {
        self.ui.status.set_text(format!("Отправлено: {}", event.text));
    }

    fn notification_changed(&mut self) {
        let enabled = self.ui.notify.checked();
        self.ui.status.set_text(if enabled { "Включено" } else { "Отключено" });
    }
}
```

Без `(event)` метод принимает только `&mut self`. F8 проверяет сигнатуры.
На панели «Свойства» нажмите «Создать Rust: on_change» или «Создать Rust: on_submit».
Studio привяжет обработчик, создаст метод с нужным типом события и перенесёт
курсор к нему. Для уже привязанного метода используется кнопка «Открыть Rust».
После `self.ui.` редактор предлагает именованные элементы формы, после
`self.ui.username.` — методы TextBox, например `text()`. В параметре события
редактор видит тип: после `event.` предлагает поля события, а после
`event.sender.` — `local` и `form`. Имя параметра может быть любым.
В разметке после `on_change=` и `on_submit=` предлагаются подходящие обработчики.
Сначала обновляются все значения, затем выполняются обработчики изменений,
отправки и нажатий. Встроенный предпросмотр показывает вызовы, но не исполняет
пользовательский Rust: для исполнения обработчиков используйте F7 и запуск.
