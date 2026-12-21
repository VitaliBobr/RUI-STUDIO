use rui_compiler::{format_plan, generate, parse};
const SOURCE: &str = include_str!("fixtures/greeting-short.rui");
#[test]
fn roundtrip() -> Result<(), rui_compiler::Diagnostic> {
    let plan = parse(SOURCE)?;
    assert_eq!(format_plan(&plan), SOURCE);
    assert_eq!(
        plan,
        parse(&format!("\u{feff}{}", SOURCE.replace('\n', "\r\n")))?
    );
    let tricky = SOURCE.replace("Как вас зовут?", r#"Слово \"ёж\" // { \n \\ "#);
    assert_eq!(format_plan(&parse(&tricky)?), tricky);
    assert_eq!(generate(&tricky)?, generate(&tricky)?);
    Ok(())
}

#[test]
fn rejects_before_rust_generation() {
    for (from, to, code) in [
        ("result", "username", "E012"),
        ("result", "type", "E013"),
        ("greet_click", "call(value)", "E025"),
        ("gap=8", "gap=8 gap=9", "E021"),
        ("gap=8", "gap=-1", "E022"),
        ("greet_click", "a;panic!()", "E025"),
        ("result", "result text=bind(user)", "E005"),
        ("result", "result -> foo", "E024"),
        ("result", "result typo=1", "E020"),
        ("result", "result \"unclosed", "E001"),
        ("result", "result \"x\" text=\"y\"", "E021"),
    ] {
        assert_eq!(
            generate(&SOURCE.replace(from, to)).err().map(|e| e.code),
            Some(code),
            "{to}"
        );
    }
}
#[test]
fn truncation_never_crashes() {
    for (i, _) in SOURCE.char_indices() {
        if let Some(prefix) = SOURCE.get(..i) {
            let _ = parse(prefix);
        }
    }
}

#[test]
fn expanded_comments_and_precise_patches() -> Result<(), rui_compiler::Diagnostic> {
    use rui_compiler::patch;
    let expanded = include_str!("fixtures/greeting-expanded.rui");
    assert_eq!(parse(expanded)?, parse(SOURCE)?);
    let s = format!(
        "\u{feff}// Форма\r\n{}",
        expanded
            .replace("gap: 8", "gap: 8 // отступ")
            .replace("Поздороваться", "Отправить // ✓")
            .replace('\n', "\r\n")
    );
    let mut plan = parse(&s)?;
    assert_eq!(patch(&s, &plan, None)?, s);
    plan.gap = 12;
    let new = patch(&s, &plan, None)?;
    assert_eq!(new, s.replace("gap: 8", "gap: 12"));
    let b = plan
        .children
        .get_mut(2)
        .ok_or_else(|| rui_compiler::Diagnostic {
            line: 1,
            code: "TEST",
            message: "нет кнопки".into(),
        })?;
    b.text = "Новый текст".into();
    assert_eq!(
        patch(&new, &plan, None)?,
        new.replace("Отправить // ✓", "Новый текст")
    );
    Ok(())
}
#[test]
fn moving_keeps_inline_comment() -> Result<(), rui_compiler::Diagnostic> {
    let src = SOURCE.replace("greet_click", "greet_click // метод");
    let mut plan = parse(&src)?;
    plan.children.rotate_right(1);
    let text = rui_compiler::patch(&src, &plan, Some(0))?;
    assert!(text.contains("greet_click // метод\n    }"));
    assert_eq!(parse(&text)?, plan);
    Ok(())
}
#[test]
fn reject_too_deep_without_recursing() {
    let bad = "Window X {".repeat(200);
    assert_eq!(parse(&bad).err().map(|e| e.code), Some("E004"));
}

#[test]
fn control_values_roundtrip() -> Result<(), rui_compiler::Diagnostic> {
    let s = include_str!("../../../docs/tutorial/Level.rui");
    let mut plan = parse(s)?;
    assert_eq!(parse(&format_plan(&plan))?, plan);
    for bad in ["101", "-2", "true", "0.1"] {
        assert!(parse(&s.replace("value=65", &format!("value={bad}"))).is_err());
    }
    assert!(parse(&s.replace("checked=true", "checked=1")).is_err());
    if let Some(n) = plan.children.first_mut() {
        n.value = 0;
    }
    assert_eq!(
        rui_compiler::patch(s, &plan, None)?,
        s.replace("checked=true", "checked=false")
    );
    Ok(())
}

#[test]
fn nested_layout() -> Result<(), rui_compiler::Diagnostic> {
    let s = include_str!("../../../docs/tutorial/Panel.rui");
    let mut plan = parse(s)?;
    assert_eq!(parse(&format_plan(&plan))?, plan);
    assert!(parse(&s.replace("columns=2", "columns=0")).is_err());
    assert!(parse(&s.replace("height=96", "height=9999")).is_err());
    assert!(parse(&s.replace("Label status", "Label enabled")).is_err());
    if let Some(n) = plan.children.get_mut(1) {
        n.text = "Готово!".into();
    }
    assert_eq!(
        rui_compiler::patch(s, &plan, Some(1))?,
        s.replace("Применить", "Готово!")
    );
    let grouped = rui_compiler::regroup(s, 2, Some(rui_model::Container::Row), 2)?;
    assert_eq!(
        parse(&rui_compiler::regroup(&grouped, 2, None, 1)?)?,
        parse(s)?
    );
    Ok(())
}

#[test]
fn transfer_and_settings() -> Result<(), rui_compiler::Diagnostic> {
    use rui_compiler::{Destination::*, container_settings, transfer};
    let s = "Window Edit {\n Column {\n Row {\n Label a \"А\" // keep\n Label b\n }\n Grid columns=2 {\n Label c\n }\n }\n}";
    let (m, i) = transfer(s, &[0, 1].into(), &[], Some(Inside(2)))?;
    assert_eq!(i, Some(1));
    assert!(m.contains("// keep"));
    let p = parse(&m)?;
    assert_eq!(p.layout.first().map(rui_model::Layout::count), Some(0));
    let copies = p.children.get(1..).unwrap_or_default();
    let (c, _) = transfer(&m, &Default::default(), copies, Some(Inside(1)))?;
    assert!(c.contains("Label a_1") && c.contains("Label b_1"));
    let (del, _) = transfer(&c, &[0, 1].into(), &[], None)?;
    assert_eq!(parse(&del)?, p);
    let new = container_settings(&del, 2, 6, 12, Some(4))?;
    assert!(new.contains("columns=4") && new.contains("padding=12"));
    assert!(container_settings(s, 2, 1, 1, Some(0)).is_err());
    Ok(())
}
#[test]
fn choices_roundtrip() -> Result<(), rui_compiler::Diagnostic> {
    let s = include_str!("../../../docs/tutorial/Signal.rui");
    let plan = parse(s)?;
    assert_eq!(parse(&format_plan(&plan))?, plan);
    assert!(parse(&s.replace("value=0", "value=9")).is_err());
    assert!(parse(&s.replace("Авто|Ручной", "Авто|")).is_err());
    Ok(())
}

#[test]
fn grid_drop_lands_at_requested_row_major_position() -> Result<(), Box<dyn std::error::Error>> {
    use rui_compiler::{Destination, parse, transfer};
    use std::collections::BTreeSet;
    let original = "Window Test {\n Column {\n  Grid columns=2 {\n   Label first \"A\" // preserve\n   Label second \"B\"\n   Label third \"C\"\n  }\n  Label outside \"D\"\n }\n}";
    let target = |position| {
        Some(Destination::GridCell {
            container: 1,
            position,
        })
    };
    let (moved, selected) = transfer(original, &BTreeSet::from([0]), &[], target(1))?;
    assert_eq!(selected, Some(1));
    assert!(moved.contains("Label first \"A\" // preserve"));
    let names = |s: &str| -> Result<Vec<Option<String>>, rui_compiler::Diagnostic> {
        Ok(parse(s)?.children.into_iter().map(|n| n.name).collect())
    };
    assert_eq!(
        names(&moved)?,
        ["second", "first", "third", "outside"].map(|s| Some(s.into()))
    );
    let (appended, selected) = transfer(&moved, &BTreeSet::from([3]), &[], target(3))?;
    assert_eq!(selected, Some(3));
    assert_eq!(
        parse(&appended)?
            .layout
            .first()
            .map(rui_model::Layout::count),
        Some(4)
    );
    assert!(
        transfer(
            original,
            &BTreeSet::from([3]),
            &[],
            Some(Destination::GridCell {
                container: 0,
                position: 0
            })
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn canvas_profile_and_lossless_geometry() -> Result<(), Box<dyn std::error::Error>> {
    let source = include_str!("../../../docs/tutorial/Tools.rui");
    rui_compiler::check_methods(source, include_str!("../../../docs/tutorial/Tools.rs"))?;
    let mut plan = parse(source)?;
    assert_eq!(plan.size, Some((640, 360)));
    assert_eq!(parse(&format_plan(&plan))?, plan);
    assert!(generate(source)?.contains("Container::Canvas"));
    let button = plan.children.first_mut().ok_or("missing button")?;
    assert_eq!((button.x, button.y), (20, 20));
    assert_eq!(button.background, Some(0x007ACC));
    button.x = -12;
    button.height = Some(50);
    let updated = rui_compiler::patch(source, &plan, Some(0))?;
    let moved = source.replace("20, 20", "-12, 20");
    let expected = moved.replace("148, 44", "148, 50");
    assert_eq!(updated, expected);
    Ok(())
}

#[test]
fn canvas_grouping_preserves_handlers() -> Result<(), rui_compiler::Diagnostic> {
    use rui_compiler::regroup;
    use rui_model::Container;
    let source = "Window Demo {\n Column {\n Button a -> act // keep\n Label b\n }\n}";
    let grouped = regroup(source, 0, Some(Container::Canvas(0, 240)), 2)?;
    assert!(grouped.contains("x=8 y=8 -> act // keep"));
    assert!(grouped.contains("Label b x=8 y=52"));
    let restored = regroup(&grouped, 1, None, 1)?;
    assert_eq!(parse(&restored)?, parse(source)?);
    assert!(restored.contains("// keep"));
    Ok(())
}

#[test]
fn appearance_roundtrip() -> Result<(), rui_compiler::Diagnostic> {
    let source = "Window Demo { Button go enabled=false visible=false font_size=21 color=#FFFFFF }";
    let plan = parse(source)?;
    assert_eq!(parse(&format_plan(&plan))?, plan);
    assert!(generate(source)?.contains("enabled:false"));
    Ok(())
}
