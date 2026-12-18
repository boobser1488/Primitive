use super::*;

fn login() -> ServerForm {
    ServerForm::new(
        "Friends' server",
        "login".into(),
        "Sign in".into(),
        vec![
            FormElement::Text("This name is protected by a password. Type it.".into()),
            FormElement::Input { label: "Password".into(), kind: InputKind::Secret, value: String::new(), max_chars: 64 },
            FormElement::Button { label: "Enter".into() },
        ],
    )
    .unwrap()
}

fn everything() -> ServerForm {
    ServerForm::new(
        "host",
        "all".into(),
        "Everything".into(),
        vec![
            FormElement::Text("Hello".into()),
            FormElement::Input { label: "Name".into(), kind: InputKind::Plain, value: "Ivan".into(), max_chars: 20 },
            FormElement::Input { label: "Age".into(), kind: InputKind::Number, value: String::new(), max_chars: 4 },
            FormElement::Input { label: "Password".into(), kind: InputKind::Secret, value: String::new(), max_chars: 32 },
            FormElement::Checkbox { label: "I have read the rules".into(), checked: false },
            FormElement::Slider { label: "Volume".into(), min: 0.0, max: 10.0, step: 1.0, value: 5.0 },
            FormElement::Dropdown { label: "Side".into(), options: vec!["north".into(), "south".into(), "east".into()], selected: 0 },
            FormElement::Button { label: "Send".into() },
            FormElement::Button { label: "Later".into() },
        ],
    )
    .unwrap()
}

fn phone() -> widgets::Layout {
    widgets::Layout::touch_for_screen(2712.0 / 1220.0, 1.0)
}

#[test]
fn a_window_past_the_limits_is_not_drawn_at_all() {
    let many = vec![FormElement::Button { label: "x".into() }; form::MAX_ELEMENTS + 1];
    assert!(ServerForm::new("s", "f".into(), "t".into(), many).is_err());
    let filled = vec![FormElement::Input { label: "p".into(), kind: InputKind::Secret, value: "hunter2".into(), max_chars: 8 }];
    assert!(ServerForm::new("s", "f".into(), "t".into(), filled).is_err());
}

#[test]
fn every_row_of_a_window_stays_inside_its_panel_on_a_desktop_and_a_phone() {
    for layout in [widgets::Layout::desktop(), phone()] {
        for typing in [false, true] {
            let form = everything();
            let plan = form.plan(layout, typing);
            assert!(plan.panel.y1 <= 1.0 && plan.panel.y0 >= -1.0, "{:?}", plan.panel);
            assert!(plan.panel.x0 >= -layout.edge() - 1e-4 && plan.panel.x1 <= layout.edge() + 1e-4);
            for row in &plan.rows {
                assert!(widgets::holds(plan.body, row.rect, 1e-4), "{row:?} outside {:?}", plan.body);
            }
            if typing && layout.is_touch() {
                assert!(plan.panel.y0 >= widgets::KEYBOARD_TOP, "the panel runs under the keyboard");
            }
        }
    }
}

#[test]
fn on_a_phone_everything_pressable_is_a_finger_tall() {
    let layout = phone();
    let plan = everything().plan(layout, false);
    assert!(!plan.rows.is_empty());
    for row in plan.rows.iter().filter(|r| r.part.is_some()) {
        assert!(row.rect.height() >= layout.finger() - 1e-4, "{row:?} is thinner than a finger");
    }
    assert!(plan.close.height() >= layout.finger() - 1e-4);
}

#[test]
fn a_column_longer_than_the_glass_scrolls_and_the_focused_box_is_on_it() {
    let layout = phone();
    let mut form = everything();
    // The password box, with the keyboard up: it has to be above it.
    form.focus = Some(3);
    let plan = form.plan(layout, true);
    assert!(plan.max_scroll > 0.0, "the window fitted with the keyboard up; it should not");
    assert!(
        plan.rows.iter().any(|r| r.part == Some(Part::Field(3))),
        "the focused box is not on the glass"
    );
    // Scrolled all the way, the last button comes into view.
    form.focus = None;
    form.scroll_by(10.0);
    let plan = form.plan(layout, true);
    assert!(plan.rows.iter().any(|r| r.part == Some(Part::Button(8))));
}

#[test]
fn a_password_is_drawn_as_stars_and_never_as_itself() {
    let mut form = login();
    let secret = "correct-horse";
    form.text_mut(1).unwrap().set_text(secret);
    let layout = widgets::Layout::desktop();
    let plan = form.plan(layout, false);
    let (_, written) = widgets::while_recording_text(|| {
        let mut p = Painter::default();
        form.draw(&mut p, &plan, None, Language::English, true, layout);
    });
    assert!(!written.iter().any(|w| w.text.contains(secret)), "{written:?}");
    assert!(written.iter().any(|w| w.text.contains(&"*".repeat(secret.len()))), "{written:?}");
}

#[test]
fn the_window_says_it_is_the_servers_and_whose_in_every_language() {
    let form = login();
    let layout = widgets::Layout::desktop();
    let plan = form.plan(layout, false);
    for language in Language::ALL.iter().copied() {
        let (_, written) = widgets::while_recording_text(|| {
            let mut p = Painter::default();
            form.draw(&mut p, &plan, None, language, false, layout);
        });
        let badge = language.text(Msg::ServerWindowBadge);
        assert!(!badge.contains("???"), "{language:?} has no words for the server's band");
        let line = written
            .iter()
            .find(|w| w.text.contains(badge))
            .unwrap_or_else(|| panic!("{language:?}: no band saying whose window it is: {written:?}"));
        assert!(line.text.contains("Friends' server"), "{language:?}: the band does not name the server");
        // The band is inside the frame, above every row the server
        // filled -- so nothing the server writes can cover it.
        for row in &plan.rows {
            assert!(row.rect.y1 <= plan.band.y0 + 1e-4, "{row:?} reaches the band");
        }
    }
}

#[test]
fn an_answer_carries_every_value_in_order_and_fits_its_own_window() {
    let mut form = everything();
    form.text_mut(2).unwrap().set_text("42");
    form.toggle(4);
    form.pick(6, 2);
    let message = form.submit(Some(7));
    let ClientMessage::FormSubmit { id, button, values } = message else { panic!() };
    assert_eq!((id.as_str(), button), ("all", Some(7)));
    assert_eq!(values[1], FormValue::Text("Ivan".into()));
    assert_eq!(values[2], FormValue::Text("42".into()));
    assert_eq!(values[4], FormValue::Bool(true));
    assert_eq!(values[6], FormValue::Choice(2));
    assert_eq!(form::check_answer(&everything().elements, button, &values), Ok(()));
}

#[test]
fn a_number_box_refuses_a_letter() {
    let form = everything();
    assert!(form.accepts(2, '4'));
    assert!(form.accepts(2, '-'));
    assert!(!form.accepts(2, 'x'));
}

#[test]
fn a_slider_touched_along_its_track_lands_on_a_step() {
    let mut form = everything();
    let track = Rect::new(0.0, 0.0, 1.0, 0.1);
    form.slide(5, track, 0.73);
    assert_eq!(form.values()[5], FormValue::Number(7.0));
    form.slide(5, track, -3.0);
    assert_eq!(form.values()[5], FormValue::Number(0.0));
}

#[test]
fn the_right_end_is_reachable_even_when_the_steps_do_not_divide_the_range() {
    let mut form = everything();
    if let FormElement::Slider {step, ..} = &mut form.elements[5] { *step = 3.0; }
    form.slide(5, Rect::new(0.0, 0.0, 1.0, 0.1), 1.0);
    assert_eq!(form.values()[5], FormValue::Number(10.0));
}

#[test]
fn inserting_another_row_keeps_both_answers_and_the_cursor_with_the_second_box() {
    let field = FormElement::Input { label: "Name".into(), kind: InputKind::Plain, value: String::new(), max_chars: 16 };
    let mut form = ServerForm::new("host", "f".into(), "title".into(), vec![field.clone(), field.clone()]).unwrap();
    form.text_mut(0).unwrap().set_text("Anna");
    form.text_mut(1).unwrap().set_text("Ivan");
    form.set_focus(1);
    form.update(vec![FormElement::Text("Hello".into()), field.clone(), field]).unwrap();
    assert_eq!(form.text(1).unwrap().text(), "Anna");
    assert_eq!(form.text(2).unwrap().text(), "Ivan");
    assert_eq!(form.focus, Some(2));
}

#[test]
fn a_changed_window_keeps_what_was_typed_and_empties_the_password() {
    let mut form = everything();
    form.text_mut(1).unwrap().set_text("Boris");
    form.text_mut(3).unwrap().set_text("wrong-one");
    let mut changed = everything().elements.clone();
    changed.insert(0, FormElement::Text("Wrong password.".into()));
    form.update(changed).unwrap();
    // Everything moved one down.
    assert_eq!(form.text(2).unwrap().text(), "Boris");
    assert_eq!(form.text(4).unwrap().text(), "");
    assert_eq!(form.focus, Some(4), "the cursor is not back in the password box");
}
