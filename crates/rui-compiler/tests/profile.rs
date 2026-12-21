use rui_compiler::{check_methods, format_plan, parse, patch};
#[test]
fn diagnostics() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/profile");
    for code in [
        "001", "002", "003", "004", "005", "010", "011", "012", "013", "020", "021", "022", "023",
        "024", "025",
    ] {
        let source = std::fs::read_to_string(dir.join(format!("error-{code}.rui")))?;
        let err = parse(&source).err().ok_or("invalid input accepted")?;
        assert_eq!(err.code, format!("E{code}"));
    }
    assert_eq!(
        check_methods(include_str!("profile/error-030.rui"), "impl Form {}")
            .err()
            .map(|e| e.code),
        Some("E030")
    );
    assert_eq!(
        parse(include_str!("profile/help.rui"))?,
        parse(include_str!("profile/help-crlf.rui"))?
    );
    Ok(())
}

#[test]
fn preserve_bom_and_crlf() -> Result<(), Box<dyn std::error::Error>> {
    let source = include_str!("profile/help-crlf.rui");
    assert!(source.starts_with('\u{feff}'));
    assert!(source.contains("\r\n"));
    assert!(!source.replace("\r\n", "").contains(['\r', '\n']));
    let mut plan = parse(source)?;
    assert_eq!(patch(source, &plan, None)?, source);
    plan.title = "Помощь".into();
    let expected = source.replacen("Справка", "Помощь", 1);
    assert_eq!(patch(source, &plan, None)?, expected);
    Ok(())
}

#[test]
fn typed_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    let source = include_str!("profile/typed.rui");
    let mut plan = parse(source)?;
    assert_eq!(plan, parse(&format_plan(&plan))?);
    check_methods(
        source,
        "impl Form {fn save_click(&mut self, e: ClickEvent) {}}",
    )?;
    assert!(check_methods(source, "impl Form {fn save_click(&mut self) {}}").is_err());
    plan.children.first_mut().ok_or("button")?.typed = false;
    assert!(!patch(source, &plan, Some(0))?.contains("(event)"));
    let expanded = "Window Demo { Column { Button save { on_click: save_click(event) } } }";
    assert!(parse(expanded)?.children.first().is_some_and(|n| n.typed));
    assert_eq!(
        parse("Window Demo { Row { Button a -> act(event)\n Button b -> act } }")
            .err()
            .map(|e| e.code),
        Some("E030")
    );
    Ok(())
}

#[test]
fn check_concrete_event_types() -> Result<(), Box<dyn std::error::Error>> {
    let source = "Window Demo { TextBox query on_change=edit(event) on_submit=send(event) }";
    let rust = "impl Form {
        fn edit(&mut self, e: rui_runtime::ChangeEvent) {}
        fn send(&mut self, e: SubmitEvent) {}
    }";
    check_methods(source, rust)?;
    for invalid in [
        rust.replace("ChangeEvent", "ChangeEvent<String>"),
        rust.replace("SubmitEvent", "SubmitEvent<bool>"),
        rust.replace("SubmitEvent", "ClickEvent"),
    ] {
        assert_eq!(
            check_methods(source, &invalid).err().map(|e| e.code),
            Some("E030")
        );
    }
    Ok(())
}
