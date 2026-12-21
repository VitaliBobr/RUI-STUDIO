mod greeting;
#[cfg(test)]
mod second;

include!("host.rs");

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};
    fn frame(ctx: &Context, app: &mut App, events: Vec<Event>) -> rui_egui::Painted {
        app.commit();
        let mut painted = Default::default();
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(430., 260.))),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| painted = app.draw(ui));
        // Headless input tests do not have a renderer to upload egui textures.
        output.textures_delta.clear();
        painted
    }
    fn click(ctx: &Context, app: &mut App, pos: Pos2) {
        for pressed in [true, false] {
            frame(
                ctx,
                app,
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
    }
    #[test]
    fn actual_input_reaches_rust_once() -> Result<(), &'static str> {
        let mut app = App::new();
        let ctx = Context::default();
        rui_egui::configure(&ctx);
        let layout = frame(&ctx, &mut app, vec![]);
        let center = |name: &str| {
            layout
                .bounds
                .iter()
                .find(|(k, _)| k.local == name)
                .map(|(_, r)| r.center())
                .ok_or("Нет элемента")
        };
        click(&ctx, &mut app, center("username")?);
        frame(&ctx, &mut app, vec![Event::Text("Анна".into())]);
        click(&ctx, &mut app, center("greet")?);
        frame(&ctx, &mut app, vec![]);
        frame(&ctx, &mut app, vec![]);
        assert_eq!(app.form.ui.result.text(), "Привет, Анна!");
        assert_eq!(app.form.state.clicks, 1);
        Ok(())
    }
    #[test]
    fn two_passes_two_inputs_two_forms() -> Result<(), &'static str> {
        let mut app = App::new();
        let mut second = second::Form::__rui_new(second::State::default());
        let key = app.form.plan.key(2).ok_or("Кнопка")?;
        for input in [1, 1, 2, 2] {
            app.events.click(10, input, key.clone());
        }
        app.commit();
        assert_eq!(app.form.state.clicks, 2);
        let mut events = Pending::default();
        events.click(10, 1, second.plan.key(1).ok_or("Вторая кнопка")?);
        second.__rui_commit(events);
        assert_eq!(second.ui.result.text(), "Сброшено");
        assert_eq!(app.form.ui.result.text(), "Привет, мир!");
        Ok(())
    }
}

#[test]
fn preview_matches_generated_plan() {
    use rui_runtime::{Anonymous, Preview};
    let form = greeting::Form::__rui_new(Default::default());
    let preview = Preview::from_plan(&form.plan);
    let render = |fields: &dyn rui_runtime::Fields, mode| {
        let ctx = egui::Context::default();
        rui_egui::configure(&ctx);
        let mut result = Vec::new();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.set_width(412.);
            result = rui_egui::column(
                ui,
                &form.plan,
                fields,
                &Anonymous::default(),
                &mut Pending::default(),
                mode,
            )
            .bounds;
        });
        output.textures_delta.clear();
        result
    };
    let live = render(&form.ui, Mode::Live);
    let design = render(&preview, Mode::Design(Some(2)));
    assert_eq!(design, live);
    assert_eq!(live.len(), 4);
    let w = live
        .iter()
        .find(|(k, _)| k.local == "username")
        .map(|(_, r)| r.width());
    assert_eq!(w, Some(380.));
}
