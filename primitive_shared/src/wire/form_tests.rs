use super::*;

fn login() -> Vec<FormElement> {
    vec![
        FormElement::Text("This server asks for a password.".into()),
        FormElement::Input {
            label: "Password".into(),
            kind: InputKind::Secret,
            value: String::new(),
            max_chars: 64,
        },
        FormElement::Button { label: "Enter".into() },
    ]
}

#[test]
fn an_ordinary_login_window_passes() {
    assert_eq!(check("login", "Sign in", &login()), Ok(()));
}

#[test]
fn a_window_past_any_limit_is_refused_whole() {
    let many = vec![FormElement::Button { label: "x".into() }; MAX_ELEMENTS + 1];
    assert!(check("f", "t", &many).is_err(), "too many elements");
    assert!(check("f", &"t".repeat(MAX_TITLE_CHARS + 1), &login()).is_err(), "long title");
    assert!(check(&"i".repeat(MAX_ID_CHARS + 1), "t", &login()).is_err(), "long id");
    assert!(check("", "t", &login()).is_err(), "no id");
    assert!(check("f", "t", &[]).is_err(), "nothing in it");
    let long_text = vec![FormElement::Text("a".repeat(MAX_TEXT_CHARS + 1))];
    assert!(check("f", "t", &long_text).is_err(), "long paragraph");
    let huge_box = vec![FormElement::Input {
        label: "x".into(),
        kind: InputKind::Plain,
        value: String::new(),
        max_chars: MAX_INPUT_CHARS as u16 + 1,
    }];
    assert!(check("f", "t", &huge_box).is_err(), "a box past the input limit");
    let many_options = vec![FormElement::Dropdown {
        label: "x".into(),
        options: vec!["o".into(); MAX_OPTIONS + 1],
        selected: 0,
    }];
    assert!(check("f", "t", &many_options).is_err(), "too many choices");
    let fine_slider = vec![FormElement::Slider {
        label: "x".into(),
        min: 0.0,
        max: 1.0,
        step: 0.000_01,
        value: 0.5,
    }];
    assert!(check("f", "t", &fine_slider).is_err(), "a slider no finger can stop on");
    let nan_slider = vec![FormElement::Slider {
        label: "x".into(),
        min: 0.0,
        max: f32::NAN,
        step: 1.0,
        value: 0.0,
    }];
    assert!(check("f", "t", &nan_slider).is_err(), "a slider to nowhere");
}

#[test]
fn a_password_box_cannot_arrive_already_filled_in() {
    let mut form = login();
    if let FormElement::Input { value, .. } = &mut form[1] {
        *value = "hunter2".into();
    }
    assert!(check("login", "Sign in", &form).is_err());
}

#[test]
fn a_control_character_in_a_label_is_refused() {
    // A carriage return in a label is how a window would draw a second
    // line where the client measured one, over the row under it.
    let form = vec![FormElement::Button { label: "OK\rpay".into() }];
    assert!(check("f", "t", &form).is_err());
}

#[test]
fn an_answer_that_does_not_fit_its_window_is_refused() {
    let form = login();
    let good = vec![FormValue::None, FormValue::Text("pw".into()), FormValue::None];
    assert_eq!(check_answer(&form, Some(2), &good), Ok(()));
    assert!(check_answer(&form, Some(1), &good).is_err(), "pressed a box, not a button");
    assert!(check_answer(&form, Some(9), &good).is_err(), "pressed past the end");
    assert!(check_answer(&form, None, &good[..2]).is_err(), "a value short");
    let long = vec![FormValue::None, FormValue::Text("x".repeat(65)), FormValue::None];
    assert!(check_answer(&form, Some(2), &long).is_err(), "longer than the box");
    let wrong_kind = vec![FormValue::None, FormValue::Bool(true), FormValue::None];
    assert!(check_answer(&form, Some(2), &wrong_kind).is_err(), "a tick in a text box");
}

#[test]
fn a_number_box_answers_only_with_a_number() {
    let form = vec![FormElement::Input {
        label: "Age".into(),
        kind: InputKind::Number,
        value: String::new(),
        max_chars: 8,
    }];
    for good in ["", "12", "-3", "4.5"] {
        assert_eq!(check_answer(&form, None, &[FormValue::Text(good.into())]), Ok(()), "{good}");
    }
    for bad in ["twelve", "1.2.3", "--1", "-", ".", "-."] {
        assert!(check_answer(&form, None, &[FormValue::Text(bad.into())]).is_err(), "{bad}");
    }
}

#[test]
fn a_password_never_reaches_a_log_line() {
    let form = login();
    let values = vec![FormValue::None, FormValue::Text("correct horse".into()), FormValue::None];
    let line = describe_values(&form, &values);
    assert!(!line.contains("correct horse"), "{line}");
    assert!(line.contains("***"), "{line}");
    // ...and the mask does not say how long it was.
    let short = vec![FormValue::None, FormValue::Text("a".into()), FormValue::None];
    assert_eq!(describe_values(&form, &short), line);
}

#[test]
fn the_allowance_refills_at_its_rate_and_no_faster() {
    let mut allowance = Allowance::new(FORMS_PER_SECOND, FORM_BURST);
    let taken = (0..20).filter(|_| allowance.take(0.0)).count();
    assert_eq!(taken, FORM_BURST as usize, "a burst is the burst and no more");
    assert!(!allowance.take(0.1), "a tenth of a second is not a whole window at four a second");
    assert!(allowance.take(0.2), "a quarter of a second is");
}
