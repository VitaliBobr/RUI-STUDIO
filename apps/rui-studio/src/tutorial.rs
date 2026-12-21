use egui::{Context, Id, RichText, Window};

struct Lesson {
    title: &'static str,
    instructions: &'static [&'static str],
    code: Option<&'static str>,
}

const SET_TEXT: &str = r#"self.ui.status.set_text("Кнопка работает!");"#;
const LESSONS: &[Lesson] = &[
    Lesson {
        title: "Создайте учебную форму",
        instructions: &[
            "Сохраните текущие правки, если они есть. Нажмите Ctrl+N, укажите путь FirstApp.rui в существующей папке с правом записи и выберите «Пустая форма» и нажмите «Создать».",
            "Studio создаст два файла: FirstApp.rui описывает вид окна, а FirstApp.rs хранит код обработчиков. Справку можно перетащить за заголовок или скрыть и снова открыть клавишей F1.",
        ],
        code: None,
    },
    Lesson {
        title: "Добавьте надпись и кнопку",
        instructions: &[
            "На вкладке «Дизайн» нажмите Label в палитре. Выберите появившуюся надпись. Справа в «Свойствах» задайте имя status и текст «Ожидание».",
            "Добавьте Button из палитры и задайте ему имя start и текст «Нажми меня». Порядок в дереве соответствует порядку на форме.",
        ],
        code: None,
    },
    Lesson {
        title: "Привяжите действие к кнопке",
        instructions: &[
            "Выберите кнопку «Нажми меня» и нажмите «Создать метод Rust» справа. Studio свяжет кнопку с методом и откроет вкладку Rust.",
            "Вставьте строку ниже внутрь созданного метода вместо комментария. После self.ui. можно вызвать подсказки клавишами Ctrl+Space: status — имя надписи из прошлого шага.",
        ],
        code: Some(SET_TEXT),
    },
    Lesson {
        title: "Проверьте, соберите и запустите",
        instructions: &[
            "Нажмите F8, чтобы проверить разметку и сигнатуру метода. «Предпросмотр» покажет форму и событие, но не выполнит Rust.",
            "Оставьте цель «Текущий компьютер». Нажмите F7 («Собрать»), дождитесь успеха в журнале и нажмите «Запустить». В отдельном окне нажмите «Нажми меня»: надпись должна стать «Кнопка работает!».",
            "Если Cargo не найден, установите Rust через rustup и перезапустите Studio. Если сборка остановилась, начните с первой ошибки в «Журнале».",
        ],
        code: None,
    },
    Lesson {
        title: "Что попробовать дальше",
        instructions: &[
            "Сгруппируйте соседние компоненты в Grid. Укажите число столбцов в свойствах, затем перетащите элемент в пронумерованную ячейку. Сетка заполняется слева направо, без пропусков.",
            "Добавьте TextBox и попробуйте «Создать Rust: on_submit»: метод получит event.text при Enter. Для Rust-подсказок из других файлов можно включить анализ Cargo во вкладке Rust доверенного проекта.",
        ],
        code: None,
    },
];

#[derive(Default)]
pub(super) struct Tutorial {
    pub(super) open: bool,
    step: usize,
}

impl Tutorial {
    pub(super) fn show(&mut self, ctx: &Context) {
        if !self.open {
            return;
        }
        let Some(lesson) = LESSONS.get(self.step) else {
            return;
        };
        let mut open = self.open;
        Window::new("Первые шаги")
            .id(Id::unique("rui-beginner-tutorial"))
            .open(&mut open)
            .default_pos([265., 122.])
            .fixed_size([390., 285.])
            .show(ctx, |ui| {
                ui.label(format!("Шаг {} из {}", self.step + 1, LESSONS.len()));
                ui.heading(lesson.title);
                egui::ScrollArea::vertical()
                    .id_salt(self.step)
                    .max_height(190.)
                    .show(ui, |ui| {
                        for instruction in lesson.instructions {
                            ui.label(*instruction);
                        }
                        if let Some(code) = lesson.code {
                            ui.label(RichText::new(code).monospace());
                            if ui.button("Копировать строку").clicked() {
                                ctx.copy_text(code.into());
                            }
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(self.step > 0, egui::Button::new("Назад"))
                        .clicked()
                    {
                        self.step -= 1;
                    }
                    if self.step + 1 < LESSONS.len() {
                        if ui.button("Далее").clicked() {
                            self.step += 1;
                        }
                    } else if ui.button("Завершить урок").clicked() {
                        self.open = false;
                    }
                    if self.step > 0 && ui.button("С начала").clicked() {
                        self.step = 0;
                    }
                });
            });
        self.open &= open;
    }
}
