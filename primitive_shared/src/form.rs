//! A window the *server* opens on a player's screen: what it may contain,
//! and the limits both sides hold it to.
//!
//! **What a server is allowed to say is a list, not a picture.** A form is
//! a title and a column of elements -- a line of text, a box to type in, a
//! button, a tick box, a slider, a choice -- and nothing about where any of
//! them goes. The client lays the column out itself (`ui::server_form`),
//! in its own skin and at its own size. Rejected: positions from the
//! server. A server that places things places them for the one screen its
//! author looked at; on a phone held upright, or with the keyboard up over
//! half the glass, the same coordinates are a button under the keyboard
//! and a field off the edge. A column has one correct layout on every
//! screen, and the client is the only side that knows the screen.
//!
//! **Why the limits live here, in the shared crate.** Both sides check the
//! same numbers with the same function -- the server before it sends, so a
//! plugin that asks for too much is told so in its own log rather than
//! having its window vanish on somebody else's screen; and the client on
//! arrival, because the server is not necessarily one that ran this code.
//! A limit written twice is two limits, and the day they disagree a
//! well-behaved server's window is refused by a well-behaved client.

use serde::{Deserialize, Serialize};

/// Which window a message is about: the plugin's own name for it.
///
/// A short string rather than a number, because the plugin is the one who
/// picks it and `"login"` reads in a script where `3` does not. Bounded by
/// [`MAX_ID_CHARS`].
pub type FormId = String;

/// How long a form's id may be.
pub const MAX_ID_CHARS: usize = 32;
/// The title in the window's own band.
pub const MAX_TITLE_CHARS: usize = 48;
/// How many elements one window may hold.
///
/// Sixteen, and the number is the phone's: a column of sixteen finger-high
/// rows is already four screens of scrolling on a phone held upright, and
/// a window that long is a window nobody reads to the bottom of. Anything
/// that needs more is two windows.
pub const MAX_ELEMENTS: usize = 16;
/// A paragraph of text. Wrapped by the client; long enough for two or
/// three sentences of rules, short enough that a server cannot fill the
/// glass with one element.
pub const MAX_TEXT_CHARS: usize = 300;
/// The label beside a field, a button's word, a choice's name.
pub const MAX_LABEL_CHARS: usize = 48;
/// What one field may hold, whatever the server asks for. A password, a
/// name, a number -- nothing a form needs is longer.
pub const MAX_INPUT_CHARS: usize = 128;
/// How many choices one drop-down may offer.
pub const MAX_OPTIONS: usize = 12;
/// How many positions a slider may stop at. A slider with a million stops
/// is a number field drawn badly, and a finger cannot hit one of them.
pub const MAX_SLIDER_STOPS: f32 = 1000.0;

/// How many windows a server may open (or change) for one player a second,
/// on average, and how many it may open at once after a quiet spell.
///
/// The rate is enforced on both sides: the server drops what a plugin
/// asks for past it, and the client ignores what arrives past it. Rejected:
/// no limit, on the argument that a window is cheap. It is cheap to send
/// and not cheap to *have*: a plugin that reopens its window every tick
/// steals the keyboard twenty times a second, and the player cannot type
/// the answer it is waiting for.
pub const FORMS_PER_SECOND: f32 = 4.0;
pub const FORM_BURST: f32 = 6.0;
/// How many answers a player may send a second, for the same reason in
/// the other direction: every answer runs a plugin, and a password answer
/// runs a deliberately slow hash.
pub const SUBMITS_PER_SECOND: f32 = 4.0;
pub const SUBMIT_BURST: f32 = 4.0;

/// What a box accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InputKind {
    /// Any text the font can draw.
    Plain,
    /// Digits, one minus sign in front and one decimal point.
    Number,
    /// A password: drawn as dots, never pre-filled, and masked in every log
    /// on both sides. See `Form::describe_values`.
    Secret,
}

/// One row of a server's window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FormElement {
    /// A paragraph, wrapped to the window.
    Text(String),
    /// A box to type in.
    Input {
        label: String,
        kind: InputKind,
        /// What it opens holding. Always empty for a `Secret` box: a
        /// password the server sends back to be shown is a password that
        /// went over the wire for no reason.
        value: String,
        /// The most it takes, at most [`MAX_INPUT_CHARS`].
        max_chars: u16,
    },
    /// Sends the window. Which one was pressed is the answer's `button`.
    Button { label: String },
    Checkbox { label: String, checked: bool },
    Slider {
        label: String,
        min: f32,
        max: f32,
        step: f32,
        value: f32,
    },
    /// One of a few named choices.
    Dropdown {
        label: String,
        options: Vec<String>,
        selected: u16,
    },
}

/// What the player left in one element when the window was sent.
///
/// One per element, in the window's order, so the answer can be read back
/// against the window without the two sides agreeing on anything else.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FormValue {
    /// A paragraph or a button: nothing to report.
    None,
    Text(String),
    Bool(bool),
    Number(f32),
    Choice(u16),
}

/// Why a window or an answer was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormProblem(pub String);

impl std::fmt::Display for FormProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn chars(text: &str) -> usize {
    text.chars().count()
}

fn printable(text: &str) -> bool {
    !text.chars().any(|c| c.is_control())
}

fn check_line(what: &str, text: &str, max: usize) -> Result<(), FormProblem> {
    if chars(text) > max {
        return Err(FormProblem(format!("{what} is {} characters, the limit is {max}", chars(text))));
    }
    if !printable(text) {
        return Err(FormProblem(format!("{what} carries a control character")));
    }
    Ok(())
}

/// Whether a window is one both sides will draw.
///
/// **Refused whole rather than trimmed.** A window cut down to the limit is
/// a window that is missing whatever came after the cut -- quite possibly
/// the button that sends it -- and nobody would know why. Refused, the
/// plugin's log says what was wrong and the player is not handed half a
/// question.
pub fn check(id: &str, title: &str, elements: &[FormElement]) -> Result<(), FormProblem> {
    if id.is_empty() {
        return Err(FormProblem("a window needs an id".into()));
    }
    check_line("the id", id, MAX_ID_CHARS)?;
    check_line("the title", title, MAX_TITLE_CHARS)?;
    if elements.is_empty() {
        return Err(FormProblem("a window with nothing in it".into()));
    }
    if elements.len() > MAX_ELEMENTS {
        return Err(FormProblem(format!(
            "{} elements, the limit is {MAX_ELEMENTS}",
            elements.len()
        )));
    }
    for (index, element) in elements.iter().enumerate() {
        let at = |what: &str| format!("element {index}'s {what}");
        match element {
            FormElement::Text(text) => {
                // A paragraph may break its own lines; nothing else may.
                if chars(text) > MAX_TEXT_CHARS {
                    return Err(FormProblem(format!(
                        "element {index} is {} characters, the limit is {MAX_TEXT_CHARS}",
                        chars(text)
                    )));
                }
                if text.chars().any(|c| c.is_control() && c != '\n') {
                    return Err(FormProblem(format!("element {index} carries a control character")));
                }
            }
            FormElement::Input { label, kind, value, max_chars } => {
                check_line(&at("label"), label, MAX_LABEL_CHARS)?;
                if *max_chars == 0 || *max_chars as usize > MAX_INPUT_CHARS {
                    return Err(FormProblem(format!(
                        "element {index} takes {max_chars} characters; it must be 1 to {MAX_INPUT_CHARS}"
                    )));
                }
                check_line(&at("value"), value, *max_chars as usize)?;
                if *kind == InputKind::Secret && !value.is_empty() {
                    return Err(FormProblem(format!(
                        "element {index} is a password box and arrives filled in"
                    )));
                }
                if *kind == InputKind::Number && !value.is_empty() && !is_number_text(value) {
                    return Err(FormProblem(format!("element {index} is a number box holding {value:?}")));
                }
            }
            FormElement::Button { label } | FormElement::Checkbox { label, .. } => {
                check_line(&at("label"), label, MAX_LABEL_CHARS)?;
                if label.trim().is_empty() && matches!(element, FormElement::Button { .. }) {
                    return Err(FormProblem(format!("element {index} is a button with no word on it")));
                }
            }
            FormElement::Slider { label, min, max, step, value } => {
                check_line(&at("label"), label, MAX_LABEL_CHARS)?;
                let finite = [min, max, step, value].iter().all(|v| v.is_finite());
                if !finite || min >= max || *step <= 0.0 {
                    return Err(FormProblem(format!(
                        "element {index} is a slider from {min} to {max} in steps of {step}"
                    )));
                }
                if (max - min) / step > MAX_SLIDER_STOPS {
                    return Err(FormProblem(format!(
                        "element {index} stops more than {MAX_SLIDER_STOPS} times"
                    )));
                }
                if value < min || value > max {
                    return Err(FormProblem(format!("element {index} starts outside its own range")));
                }
            }
            FormElement::Dropdown { label, options, selected } => {
                check_line(&at("label"), label, MAX_LABEL_CHARS)?;
                if options.is_empty() || options.len() > MAX_OPTIONS {
                    return Err(FormProblem(format!(
                        "element {index} offers {} choices; it must be 1 to {MAX_OPTIONS}",
                        options.len()
                    )));
                }
                for option in options {
                    check_line(&at("choice"), option, MAX_LABEL_CHARS)?;
                }
                if *selected as usize >= options.len() {
                    return Err(FormProblem(format!("element {index} starts on a choice it does not have")));
                }
            }
        }
    }
    Ok(())
}

/// Whether a number box may hold this: an optional minus, digits, at most
/// one point. Empty is allowed while typing, and is what an untouched box
/// sends.
pub fn is_number_text(text: &str) -> bool {
    let body = text.strip_prefix('-').unwrap_or(text);
    let mut points = 0;
    !body.is_empty()
        && body.chars().all(|c| {
            if c == '.' {
                points += 1;
                points == 1
            } else {
                c.is_ascii_digit()
            }
        })
}

/// What a fresh window's answer would be if the player touched nothing.
pub fn initial_values(elements: &[FormElement]) -> Vec<FormValue> {
    elements
        .iter()
        .map(|element| match element {
            FormElement::Text(_) | FormElement::Button { .. } => FormValue::None,
            FormElement::Input { value, .. } => FormValue::Text(value.clone()),
            FormElement::Checkbox { checked, .. } => FormValue::Bool(*checked),
            FormElement::Slider { value, .. } => FormValue::Number(*value),
            FormElement::Dropdown { selected, .. } => FormValue::Choice(*selected),
        })
        .collect()
}

/// Whether an answer fits the window it claims to answer.
///
/// The server's check, and the only one that matters: the client is not
/// trusted to have kept to the window's own rules, so a number box that
/// comes back holding a paragraph, a choice past the end of the list or a
/// button that is not a button is refused here before any plugin sees it.
pub fn check_answer(
    elements: &[FormElement],
    button: Option<u16>,
    values: &[FormValue],
) -> Result<(), FormProblem> {
    if values.len() != elements.len() {
        return Err(FormProblem(format!(
            "{} values for {} elements",
            values.len(),
            elements.len()
        )));
    }
    if let Some(button) = button {
        if !matches!(elements.get(button as usize), Some(FormElement::Button { .. })) {
            return Err(FormProblem(format!("element {button} is not a button")));
        }
    }
    for (index, (element, value)) in elements.iter().zip(values).enumerate() {
        let fits = match (element, value) {
            (FormElement::Text(_) | FormElement::Button { .. }, FormValue::None) => true,
            (FormElement::Input { kind, max_chars, .. }, FormValue::Text(text)) => {
                chars(text) <= *max_chars as usize
                    && printable(text)
                    && (*kind != InputKind::Number || text.is_empty() || is_number_text(text))
            }
            (FormElement::Checkbox { .. }, FormValue::Bool(_)) => true,
            (FormElement::Slider { min, max, .. }, FormValue::Number(n)) => {
                n.is_finite() && *n >= *min && *n <= *max
            }
            (FormElement::Dropdown { options, .. }, FormValue::Choice(choice)) => {
                (*choice as usize) < options.len()
            }
            _ => false,
        };
        if !fits {
            return Err(FormProblem(format!("value {index} does not fit its element")));
        }
    }
    Ok(())
}

/// The answer as one line for a log, **with every password box masked**.
///
/// The only way an answer is ever written down. A server that logs what
/// came back -- and one that is being debugged will -- would otherwise
/// write every player's password into a file the operator mails to
/// whoever is helping them. The mask is the same length whatever was
/// typed, so the log does not even say how long the password was.
pub fn describe_values(elements: &[FormElement], values: &[FormValue]) -> String {
    let parts: Vec<String> = values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let secret = matches!(
                elements.get(index),
                Some(FormElement::Input { kind: InputKind::Secret, .. })
            );
            match value {
                FormValue::None => "-".to_string(),
                FormValue::Text(_) if secret => "\"***\"".to_string(),
                FormValue::Text(text) => format!("{text:?}"),
                FormValue::Bool(b) => b.to_string(),
                FormValue::Number(n) => n.to_string(),
                FormValue::Choice(c) => format!("#{c}"),
            }
        })
        .collect();
    format!("[{}]", parts.join(", "))
}

/// A token bucket for the two rates above. Shared so the server's
/// allowance and the client's are literally the same arithmetic.
#[derive(Debug, Clone, Copy)]
pub struct Allowance {
    tokens: f32,
    rate: f32,
    burst: f32,
}

impl Allowance {
    pub fn new(rate: f32, burst: f32) -> Self {
        Self { tokens: burst, rate, burst }
    }

    /// Lets `elapsed` seconds refill it, then spends one if it can.
    pub fn take(&mut self, elapsed: f32) -> bool {
        self.tokens = (self.tokens + elapsed.max(0.0) * self.rate).min(self.burst);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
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
        for bad in ["twelve", "1.2.3", "--1", "-"] {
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
}
