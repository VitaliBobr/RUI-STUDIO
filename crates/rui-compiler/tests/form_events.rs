use rui_compiler::{check_methods, format_plan, parse};
use rui_model::EventKind;

const SOURCE: &str = r#"Window Demo {
    Column {
        TextBox entry on_change=edited(event) on_submit=save(event)
        Checkbox enabled "Enabled" on_change=refresh
        ComboBox mode "A|B" on_change=refresh
        Button done "Done" -> refresh
    }
}"#;

#[test]
fn parse_and_format_keep_independent_event_argument_types() -> Result<(), rui_compiler::Diagnostic>
{
    let plan = parse(SOURCE)?;
    assert_eq!(parse(&format_plan(&plan))?, plan);
    assert_eq!(
        plan.children
            .first()
            .and_then(|n| n.event(EventKind::Submit)),
        Some(("save", true))
    );
    assert_eq!(
        plan.children
            .first()
            .and_then(|n| n.event(EventKind::Change)),
        Some(("edited", true))
    );
    check_methods(
        SOURCE,
        r#"impl Form {
        fn edited(&mut self, e: rui_runtime::ChangeEvent) {}
        fn save(&mut self, e: rui_runtime::SubmitEvent) {}
        fn refresh(&mut self) {}
    }"#,
    )?;
    let bad = check_methods(
        SOURCE,
        r#"impl Form {
        fn edited(&mut self, e: rui_runtime::SubmitEvent) {}
        fn save(&mut self, e: rui_runtime::SubmitEvent) {}
        fn refresh(&mut self) {}
    }"#,
    )
    .err();
    assert_eq!(bad.map(|e| e.code), Some("E030"));
    Ok(())
}

#[test]
fn rejects_mismatched_event_payloads_and_unsupported_elements() {
    for (form, code) in [
        (
            "Window Demo { TextBox entry on_change=one(event) on_submit=one(event) }",
            "E030",
        ),
        ("Window Demo { Button done on_change=refresh }", "E020"),
        ("Window Demo { Checkbox check on_submit=refresh }", "E020"),
        (
            "Window Demo { ProgressBar progress on_change=refresh }",
            "E020",
        ),
        (
            "Window Demo { TextBox entry on_submit=something(other) }",
            "E025",
        ),
    ] {
        assert_eq!(parse(form).err().map(|e| e.code), Some(code), "{form}");
    }
}

#[test]
fn patch_adds_updates_and_removes_event_bindings_without_touching_comments()
-> Result<(), Box<dyn std::error::Error>> {
    let source = "Window Demo {\n Column {\n  TextBox entry // Keep this note\n }\n}";
    let mut plan = parse(source)?;
    if let Some(node) = plan.children.first_mut() {
        node.on_change = Some(rui_model::EventBinding {
            handler: "edited".into(),
            typed: true,
        });
        node.on_submit = Some(rui_model::EventBinding {
            handler: "saved".into(),
            typed: false,
        });
    }
    let source = rui_compiler::patch(source, &plan, Some(0))?;
    assert_eq!(parse(&source)?, plan);
    assert!(source.contains("on_change=edited(event) on_submit=saved // Keep this note"));
    if let Some(node) = plan.children.first_mut() {
        node.on_change = None;
        node.on_submit = Some(rui_model::EventBinding {
            handler: "submitted".into(),
            typed: true,
        });
    }
    let source = rui_compiler::patch(&source, &plan, Some(0))?;
    assert_eq!(parse(&source)?, plan);
    assert!(source.contains("on_submit=submitted(event) // Keep this note"));
    Ok(())
}
