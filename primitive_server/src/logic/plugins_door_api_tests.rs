use super::*;
use crate::logic::credentials::Credentials;
use crate::logic::plugins::tests::host_with;
use crate::net::gate::Gate;
use primitive_shared::form::{FormElement, InputKind};
use primitive_shared::secure::{random_bytes, to_hex};

/// A password made up by this test and nowhere else.
fn test_password() -> String {
    format!("pw-{}", to_hex(&random_bytes::<6>()))
}

struct Door {
    credentials: Arc<Credentials>,
    gate: Arc<Gate>,
    _waiting: Vec<tokio::sync::mpsc::UnboundedReceiver<crate::net::gate::Word>>,
}

impl Door {
    fn new() -> Self {
        Self {
            credentials: Arc::new(Credentials::in_memory()),
            gate: Arc::new(Gate::new()),
            _waiting: Vec::new(),
        }
    }

    /// Somebody arrives at the door as `name`, with id `id`.
    fn arrive(&mut self, id: PlayerId, name: &str) {
        let (_, heard) = self.gate.arrive(id, name.to_string(), "127.0.0.1:1".parse().unwrap());
        self._waiting.push(heard);
    }

    fn view(&self) -> HostView {
        HostView {
            pending: self.gate.names(),
            auth: Some(AuthView {
                credentials: Arc::clone(&self.credentials),
                gate: Arc::clone(&self.gate),
            }),
            ..HostView::default()
        }
    }
}

fn texts(effects: &[Effect]) -> Vec<String> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Log { text, .. } | Effect::Tell { text, .. } => Some(text.clone()),
            Effect::Broadcast(text) => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_password_from_a_window_prints_as_stars_however_a_script_prints_it() {
    // The login plugin is exactly the script somebody will debug by
    // printing what came back -- and the log is the file they paste
    // into a chat when asking for help.
    let (mut host, _dir) = host_with(
        r#"fn on_form_submit(p, f, b, v) {
                log("" + v);
                log("" + v[0]);
                log(`${v[0]}`);
                print(v[0]);
                debug(v);
                tell(p, "you typed " + v[0]);
                broadcast(`${v}`);
                log("" + v[0].len());
            }"#,
    );
    let secret = test_password();
    let (_, effects) = host.fire(
        "on_form_submit",
        vec![
            Value::Int(1),
            Value::Text("login".into()),
            Value::Int(1),
            Value::List(vec![Value::Secret(secret.clone()), Value::Unit]),
        ],
        &HostView::default(),
    );
    let written = texts(&effects);
    assert!(written.len() >= 5, "the script did not run: {effects:?}");
    for line in &written {
        assert!(!line.contains(&secret), "a password reached a line: {line}");
    }
    assert!(written.iter().any(|l| l.contains("***")), "{written:?}");
    assert!(written.contains(&secret.chars().count().to_string()), "its length is still askable");
}

#[test]
fn two_secrets_compare_without_being_shown() {
    let (mut host, _dir) =
        host_with(r#"fn on_form_submit(p, f, b, v) { log("" + (v[0] == v[1]) + " " + (v[0] != v[2])); }"#);
    let a = test_password();
    let (_, effects) = host.fire(
        "on_form_submit",
        vec![
            Value::Int(1),
            Value::Text("x".into()),
            Value::Int(-1),
            Value::List(vec![
                Value::Secret(a.clone()),
                Value::Secret(a),
                Value::Secret(test_password()),
            ]),
        ],
        &HostView::default(),
    );
    assert_eq!(texts(&effects), vec!["true true".to_string()]);
}

#[test]
fn a_window_is_written_as_maps_and_arrives_as_elements() {
    let (mut host, _dir) = host_with(
        r#"fn on_tick(t) {
                open_form(7, "all", "Everything", [
                    #{ text: "Hello" },
                    #{ input: "Name", value: "Ivan", max: 20 },
                    #{ number: "Age" },
                    #{ password: "Password" },
                    #{ checkbox: "Rules read", checked: true },
                    #{ slider: "Volume", min: 0, max: 10, step: 1, value: 5 },
                    #{ dropdown: "Side", options: ["north", "south"], selected: 1 },
                    #{ button: "Send" },
                ]);
            }"#,
    );
    let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &HostView::default());
    let Some(Effect::OpenForm { player, id, elements, .. }) = effects.first() else {
        panic!("no window: {effects:?}");
    };
    assert_eq!((*player, id.as_str()), (7, "all"));
    assert_eq!(elements.len(), 8);
    assert!(matches!(&elements[1], FormElement::Input { kind: InputKind::Plain, value, max_chars: 20, .. } if value == "Ivan"));
    assert!(matches!(&elements[2], FormElement::Input { kind: InputKind::Number, .. }));
    assert!(matches!(&elements[3], FormElement::Input { kind: InputKind::Secret, .. }));
    assert!(matches!(&elements[4], FormElement::Checkbox { checked: true, .. }));
    assert!(matches!(&elements[5], FormElement::Slider { value, .. } if *value == 5.0));
    assert!(matches!(&elements[6], FormElement::Dropdown { selected: 1, options, .. } if options.len() == 2));
    assert!(matches!(&elements[7], FormElement::Button { .. }));
}

#[test]
fn a_window_past_the_limits_is_refused_and_the_plugin_is_told_why() {
    let (mut host, _dir) = host_with(
        r#"fn on_tick(t) {
                let many = [];
                for i in 0..40 { many.push(#{ button: "b" + i }); }
                let opened = open_form(7, "big", "Too much", many);
                log("opened " + opened);
            }"#,
    );
    let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &HostView::default());
    assert!(!effects.iter().any(|e| matches!(e, Effect::OpenForm { .. })), "{effects:?}");
    let written = texts(&effects).join("\n");
    assert!(written.contains("refused") && written.contains("opened false"), "{written}");
}

#[test]
fn a_password_handed_to_the_core_is_not_hashed_under_the_plugins_lock() {
    // The script's call returns at once with an errand; nothing is hashed
    // and nothing stored until the core runs it, after the lock is let go
    // (`password_jobs`). See `PasswordJob` for what hashing in place cost.
    let mut door = Door::new();
    door.arrive(5, "newcomer");
    let (mut host, _dir) = host_with(
        r#"fn on_form_submit(p, f, b, v) {
                set_player_password(p, v[0], "new");
                check_player_password(p, v[0], "login");
                change_player_password(p, v[0], v[0], "change");
            }"#,
    );
    let chosen = test_password();
    let (_, effects) = host.fire(
        "on_form_submit",
        vec![
            Value::Int(5),
            Value::Text("auth_new".into()),
            Value::Int(1),
            Value::List(vec![Value::Secret(chosen.clone())]),
        ],
        &door.view(),
    );
    let errands: Vec<_> = effects
        .iter()
        .filter_map(|e| match e {
            Effect::Password { player: 5, job, then } => Some((job.clone(), then.clone())),
            _ => None,
        })
        .collect();
    assert!(matches!(&errands[0], (PasswordJob::Set(p), t) if p.0 == chosen && t == "new"), "{errands:?}");
    assert!(matches!(&errands[1], (PasswordJob::Check(_), t) if t == "login"), "{errands:?}");
    assert!(matches!(&errands[2], (PasswordJob::Change { .. }, t) if t == "change"), "{errands:?}");
    assert!(!door.credentials.has_password("newcomer"), "the script stored a password itself");
    // ...and the errand prints as stars like any other secret.
    assert!(!format!("{effects:?}").contains(&chosen));
}

#[test]
fn a_login_plugin_written_for_answers_on_the_spot_lets_nobody_in_and_says_why() {
    let mut door = Door::new();
    door.credentials.set_password("owner", &test_password()).unwrap();
    door.arrive(5, "owner");
    let (mut host, _dir) =
        host_with(r#"fn on_form_submit(p, f, b, v) { if check_player_password(p, v[0]) { mark_verified(p); } }"#);
    let (_, effects) = host.fire(
        "on_form_submit",
        vec![
            Value::Int(5),
            Value::Text("login".into()),
            Value::Int(1),
            Value::List(vec![Value::Secret("anything".into())]),
        ],
        &door.view(),
    );
    assert!(!effects.iter().any(|e| matches!(e, Effect::MarkVerified { .. })), "{effects:?}");
    assert!(texts(&effects).iter().any(|l| l.contains("on_password")), "{effects:?}");
}

/// The plugin that ships, run against the core's own table.
fn shipped_auth_plugin() -> (PluginHost, tempdir::TempDir) {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../plugins/auth/main.rhai"),
    )
    .expect("plugins/auth/main.rhai");
    host_with(&source)
}
use crate::logic::plugins::tests::tempdir;

fn opened(effects: &[Effect]) -> Option<(String, Vec<FormElement>)> {
    effects.iter().rev().find_map(|e| match e {
        Effect::OpenForm { id, elements, .. } => Some((id.clone(), elements.clone())),
        _ => None,
    })
}

fn answer(host: &mut PluginHost, door: &Door, player: PlayerId, form: &str, typed: &[&str]) -> Vec<Effect> {
    let mut values: Vec<Value> = vec![Value::Unit];
    values.extend(typed.iter().map(|t| Value::Secret(t.to_string())));
    values.push(Value::Unit);
    host.fire(
        "on_form_submit",
        vec![
            Value::Int(player as i64),
            Value::Text(form.into()),
            Value::Int(values.len() as i64 - 1),
            Value::List(values),
        ],
        &door.view(),
    )
    .1
}

/// The errand a script handed the core, if it handed one.
fn errand(effects: &[Effect]) -> Option<(PasswordJob, String)> {
    effects.iter().find_map(|e| match e {
        Effect::Password { job, then, .. } => Some((job.clone(), then.clone())),
        _ => None,
    })
}

/// The core's answer to an errand, as `password_jobs` gives it.
fn answered(host: &mut PluginHost, door: &Door, player: PlayerId, then: &str, ok: bool) -> Vec<Effect> {
    host.fire(
        "on_password",
        vec![Value::Int(player as i64), Value::Text(then.into()), Value::Bool(ok)],
        &door.view(),
    )
    .1
}

#[test]
fn the_login_plugin_asks_a_new_name_to_choose_and_a_known_one_to_type() {
    let mut door = Door::new();
    let (mut host, _dir) = shipped_auth_plugin();
    assert!(host.handles("on_join_unverified"), "the shipped plugin does not shut the door");

    // A first visit: choose, twice.
    door.arrive(1, "newcomer");
    let (_, effects) =
        host.fire("on_join_unverified", vec![Value::Int(1), Value::Text("newcomer".into())], &door.view());
    let (form, elements) = opened(&effects).expect("no window for a newcomer");
    assert_eq!(form, "auth_new");
    let secrets = elements
        .iter()
        .filter(|e| matches!(e, FormElement::Input { kind: InputKind::Secret, .. }))
        .count();
    assert_eq!(secrets, 2, "a new password is asked for twice");

    let chosen = test_password();
    let effects = answer(&mut host, &door, 1, "auth_new", &[&chosen, "something-else"]);
    assert_eq!(opened(&effects).map(|(f, _)| f).as_deref(), Some("auth_new"), "a mismatch was accepted");
    assert!(errand(&effects).is_none(), "a mismatch went to the core");
    let effects = answer(&mut host, &door, 1, "auth_new", &["abc", "abc"]);
    assert!(opened(&effects).is_some() && errand(&effects).is_none(), "too short was accepted");
    let effects = answer(&mut host, &door, 1, "auth_new", &[&chosen, &chosen]);
    assert!(
        matches!(errand(&effects), Some((PasswordJob::Set(p), t)) if p.0 == chosen && t == "new"),
        "{effects:?}"
    );
    // Not let in until the core says the password is kept.
    assert!(!effects.iter().any(|e| matches!(e, Effect::MarkVerified { .. })));
    let effects = answered(&mut host, &door, 1, "new", false);
    assert_eq!(opened(&effects).map(|(f, _)| f).as_deref(), Some("auth_new"));
    let effects = answered(&mut host, &door, 1, "new", true);
    assert!(effects.iter().any(|e| matches!(e, Effect::MarkVerified { player: 1 })), "{effects:?}");
    door.credentials.set_password("newcomer", &chosen).unwrap();
    door.gate.leave(1);

    // The next visit, from another device: type it.
    door.arrive(2, "newcomer");
    let (_, effects) =
        host.fire("on_join_unverified", vec![Value::Int(2), Value::Text("newcomer".into())], &door.view());
    assert_eq!(opened(&effects).map(|(f, _)| f).as_deref(), Some("auth_login"));
    let effects = answer(&mut host, &door, 2, "auth_login", &["wrong-one"]);
    assert!(matches!(errand(&effects), Some((PasswordJob::Check(_), t)) if t == "login"), "{effects:?}");
    let effects = answered(&mut host, &door, 2, "login", false);
    assert!(!effects.iter().any(|e| matches!(e, Effect::MarkVerified { .. })));
    assert_eq!(opened(&effects).map(|(f, _)| f).as_deref(), Some("auth_login"));
    let effects = answered(&mut host, &door, 2, "login", true);
    assert!(effects.iter().any(|e| matches!(e, Effect::MarkVerified { player: 2 })), "{effects:?}");
}

#[test]
fn the_login_plugin_changes_a_password_in_one_errand_and_says_so() {
    let mut door = Door::new();
    let (mut host, _dir) = shipped_auth_plugin();
    let (old, new) = (test_password(), test_password());
    let values = vec![
        Value::Secret(old.clone()),
        Value::Secret(new.clone()),
        Value::Secret(new.clone()),
        Value::Unit,
    ];
    door.arrive(9, "settled");
    let (_, effects) = host.fire(
        "on_form_submit",
        vec![Value::Int(9), Value::Text("auth_change".into()), Value::Int(3), Value::List(values)],
        &door.view(),
    );
    assert!(
        matches!(errand(&effects), Some((PasswordJob::Change { old: o, new: n }, t)) if o.0 == old && n.0 == new && t == "change"),
        "{effects:?}"
    );
    let effects = answered(&mut host, &door, 9, "change", true);
    assert!(texts(&effects).iter().any(|t| t.contains("Пароль изменён")), "{effects:?}");
}

#[test]
fn closing_the_login_window_is_leaving() {
    let mut door = Door::new();
    let (mut host, _dir) = shipped_auth_plugin();
    door.arrive(3, "shy");
    let (_, effects) = host.fire(
        "on_form_closed",
        vec![Value::Int(3), Value::Text("auth_new".into())],
        &door.view(),
    );
    assert!(effects.iter().any(|e| matches!(e, Effect::Kick { player: 3, .. })), "{effects:?}");
}
