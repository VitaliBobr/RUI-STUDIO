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
