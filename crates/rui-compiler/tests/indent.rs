use rui_compiler::*;
const DEMO: &str = r#"Window main "Вход" 800x600 padding=10 gap=8
    // блок
    Row
        TextBox user "Имя" // поле
            OnSubmit submit(event)
        Button login "Войти"
            OnClick login
    Label result "строка { // }"
"#;
#[test]
fn roundtrip() -> Result<(), Diagnostic> {
    let mut p = parse(DEMO)?;
    assert_eq!(p.size, Some((800, 600)));
    assert_eq!(p.padding, 10);
    assert_eq!(p.children.len(), 3);
    assert_eq!(node_line(DEMO, 2), Some(8));
    assert!(!explicit_column(DEMO));
    assert!(generate(DEMO)?.contains("submit"));
    if let Some(n) = p.children.first_mut() {
        n.placeholder = "Новое".into();
    }
    let changed = patch(DEMO, &p, Some(0))?;
    assert!(
        changed.contains("OnSubmit submit(event)")
            && changed.contains("// поле")
            && changed.contains("// блок")
    );
    assert_eq!(parse(&changed)?, p);
    let grouped = regroup(&changed, 2, Some(rui_model::Container::Row), 1)?;
    assert_eq!(parse(&grouped)?.children, p.children);
    let old = include_str!("fixtures/greeting-short.rui");
    let new = convert(old)?;
    assert_eq!(parse(&new)?, parse(old)?);
    assert!(new.contains("OnClick greet_click"));
    Ok(())
}
#[test]
fn structure() -> Result<(), Diagnostic> {
    let empty = "Window main";
    let row = edit_group(empty, 0, Some(rui_model::Container::Row))?;
    assert!(row.contains("    Row"));
    assert_eq!(parse(&edit_group(&row, 1, None)?)?, parse(empty)?);
    assert!(parse("Window main\n\tLabel \"A\"\n\tLabel \"B\"").is_ok());
    for s in [
        "Window main\n  Row\n Label",
        "Window main\n\tRow\n    Label",
        "Window main\n    Label\n        OnClick run",
        "Window main\n  Button ok\n    OnClick a\n    OnClick b",
        "Window main\n  Label\n    Label",
    ] {
        assert!(parse(s).is_err(), "{s}");
    }
    Ok(())
}

#[test]
fn containers_and_page_selection() -> Result<(), Diagnostic> {
    let source = r#"Window main "Контейнеры"
    Panel padding=8
        Tabs active=0
            Label first "Первый"
            Scroll height=120
                Label second "Второй"
        Split gap=8
            View active=1
                Label hidden "Скрытый"
                Label shown "Видимый"
            Label side "Справа"
"#;
    let mut plan = parse(source)?;
    assert_eq!(plan.children.len(), 5);
    assert!(plan.select_page(&[0, 0], 1));
    assert!(!plan.select_page(&[0, 0], 2));
    assert!(plan.select_page(&[0, 1, 0], 0));
    assert!(generate(source)?.contains("Container::Tabs(0)"));
    assert!(parse("Window main\n    Split\n        Label\n        Label\n        Label").is_err());
    assert!(parse("Window main\n    View active=2\n        Label").is_err());
    Ok(())
}

#[test]
fn center_nesting_and_positions() -> Result<(), Diagnostic> {
    let source = "Window main\n    Center\n        Panel\n            Column\n                Label \"Привет\"\n";
    let p = parse(source)?;
    assert_eq!(p.children.len(), 1);
    let next = center_settings(source, 1, 0, 2)?;
    assert!(next.contains("x=start") && next.contains("y=end"));
    assert!(parse(&next).is_ok());
    assert!(parse("Window main\n    Center x=wrong\n        Label \"A\"").is_err());
    Ok(())
}

#[test]
fn flow_alignment_roundtrip() -> Result<(), Diagnostic> {
    let source = "Window main\n    Row align=center justify=space_between gap=8\n        Label \"A\"\n        Label \"B\"\n    Column align=stretch justify=end\n        Label \"C\"\n";
    let p = parse(source)?;
    assert!(matches!(
        p.layout.first(),
        Some(rui_model::Layout::Group {
            kind: rui_model::Container::RowAligned(1, 3),
            ..
        })
    ));
    let next = flow_settings(source, 1, 2, 1)?;
    assert!(next.contains("align=end") && next.contains("justify=center"));
    assert!(generate(&next)?.contains("RowAligned(2, 1)"));
    assert!(parse("Window main\n    Row align=nope").is_err());
    Ok(())
}

#[test]
fn divider_orientation_and_editing() -> Result<(), Diagnostic> {
    let source = "Window main\n    Label \"A\"\n    Divider\n    Label \"B\"\n";
    assert!(parse(source).is_ok());
    let next = divider_settings(source, 1, true, 80)?;
    assert!(next.contains("orientation=vertical") && next.contains("length=80"));
    assert!(generate(&next)?.contains("Divider(true, 80)"));
    assert!(parse("Window main\n    Divider\n        Label \"Нет\"").is_err());
    Ok(())
}

#[test]
fn split_ratio_roundtrip() -> Result<(), Diagnostic> {
    let source = "Window main\n    Split\n        Panel\n            Label \"A\"\n        Panel\n            Label \"B\"\n";
    let next = split_settings(source, 1, 35)?;
    assert!(next.contains("ratio=35"));
    assert!(generate(&next)?.contains("SplitRatio(35)"));
    assert!(split_settings(source, 1, 0).is_err());
    Ok(())
}

#[test]
fn menus_and_docking() -> Result<(), Diagnostic> {
    let source = "Window main\n    MenuBar\n        Menu title=\"Файл\"\n            Menu title=\"Экспорт\"\n                Button save \"Сохранить\"\n                    OnClick save\n    ToolBar\n        Button open \"Открыть\"\n    Panel dock=left\n        Label \"Дерево\"\n";
    let plan = parse(source)?;
    assert_eq!(plan.menu_titles, vec!["Файл", "Экспорт"]);
    let next = menu_settings(source, 2, "Документ")?;
    assert_eq!(parse(&next)?.menu_titles, vec!["Документ", "Экспорт"]);
    let dock = dock_settings(&next, 5, 2)?;
    assert!(dock.contains("dock=right"));
    assert!(generate(&dock)?.contains("DockPanel(2)"));
    assert!(parse("Window main\n    Menu title=\"Ошибка\"").is_err());
    Ok(())
}
