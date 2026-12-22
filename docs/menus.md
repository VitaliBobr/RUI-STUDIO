# Меню и панели

```rui
Window main "Приложение"
    MenuBar
        Menu title="Файл"
            Button open "Открыть"
                OnClick open_file
            Menu title="Экспорт"
                Button pdf "PDF"
                    OnClick export_pdf
    ToolBar gap=8
        Button save "Сохранить"
            OnClick save_file
    Panel dock=left
        Label "Дерево"
    Panel
        Label "Содержимое"
```

MenuBar содержит Menu, вложенный Menu создаёт подменю. Кнопки вызывают обычные обработчики. ToolBar размещает элементы горизонтально. Свойство dock панели принимает none, left, right, top и bottom. Размещайте панели с dock перед основным содержимым, поскольку они занимают доступную область по порядку обхода.
