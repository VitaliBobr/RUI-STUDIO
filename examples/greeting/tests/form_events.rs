#[path = "../src/form_events/mod.rs"]
mod form_events;

use egui::{Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};
use form_events::Form;
use rui_egui::{Mode, Painted};
use rui_runtime::Pending;

fn frame(ctx: &Context, form: &mut Form, events: Vec<Event>) -> Painted {
    let mut pending = Pending::default();
    let mut painted = Painted::default();
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(430., 260.))),
            events,
            ..Default::default()
        },
        |ui| {
            painted = rui_egui::column(
                ui,
                &form.plan,
                &form.ui,
                &form.anonymous,
                &mut pending,
                Mode::Live,
            );
        },
    );
    output.textures_delta.clear();
    form.__rui_commit(pending);
    painted
}

#[test]
fn egui_input_dispatches_generated_change_and_submit_handlers() -> Result<(), &'static str> {
    let ctx = Context::default();
    rui_egui::configure(&ctx);
    let mut form = Form::__rui_new(Default::default());
    let painted = frame(&ctx, &mut form, Vec::new());
    let pos = painted
        .bounds
        .iter()
        .find(|(k, _)| k.local == "entry")
        .ok_or("missing textbox")?
        .1
        .center();
    for pressed in [true, false] {
        frame(
            &ctx,
            &mut form,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
    frame(
        &ctx,
        &mut form,
        vec![
            Event::Text("Анна".into()),
            Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    frame(&ctx, &mut form, Vec::new());
    assert_eq!(form.ui.entry.text(), "Анна");
    assert_eq!(
        form.state.log,
        ["entry: Text(\"\") -> Text(\"Анна\")", "Enter: Анна"]
    );
    Ok(())
}

#[test]
fn coalesces_changes_and_deduplicates_submit_without_affecting_other_form()
-> Result<(), &'static str> {
    let mut form = Form::__rui_new(Default::default());
    let mut other = Form::__rui_new(Default::default());
    let entry = form.plan.key(0).ok_or("missing textbox")?;
    let checkbox = form.plan.key(1).ok_or("missing checkbox")?;
    let button = form.plan.key(2).ok_or("missing button")?;
    let mut pending = Pending::default();
    pending.edit(entry.clone(), "old".into());
    pending.edit(entry.clone(), "final".into());
    pending.change(checkbox, 1);
    pending.submit(7, 0, entry.clone());
    pending.submit(7, 0, entry.clone());
    pending.click(7, 1, button);
    form.__rui_commit(pending);
    assert_eq!(
        form.state.log,
        [
            "entry: Text(\"\") -> Text(\"final\")",
            "Enabled: Checked(true)",
            "Enter: final",
            "Done: final",
        ]
    );

    let mut pending = Pending::default();
    pending.edit(entry.clone(), "final".into());
    form.__rui_commit(pending);
    assert_eq!(form.state.log.len(), 4);
    let mut pending = Pending::default();
    pending.submit(7, 0, entry);
    other.__rui_commit(pending);
    assert!(other.state.log.is_empty());
    Ok(())
}
