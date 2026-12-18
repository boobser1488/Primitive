use super::*;
use crate::logic::plugins::Secret;
use crate::net::gate::Word;
use crate::settings::ServerSettings;
use crate::RunOptions;
use primitive_shared::secure::{random_bytes, to_hex};
use std::sync::atomic::Ordering;

/// A password made up by this test and nowhere else.
fn test_password() -> String {
    format!("pw-{}", to_hex(&random_bytes::<6>()))
}

/// No world folder: the passwords set here must not land in one.
fn context() -> Arc<Context> {
    crate::test_context(ServerSettings { world_dir: String::new(), ..ServerSettings::default() }, RunOptions::standalone())
}

/// Somebody at the door as `name`, and what the door will tell them.
fn at_door(ctx: &Context, id: PlayerId, name: &str) -> tokio::sync::mpsc::UnboundedReceiver<Word> {
    ctx.gate.arrive(id, name.to_string(), "127.0.0.1:1".parse().unwrap()).1
}

#[test]
fn somebody_at_the_door_cannot_overwrite_a_password_that_is_already_set() {
    // The plugin decides when to offer "choose a password"; a plugin
    // with that check backwards would otherwise let anybody who typed
    // a name set a new password on it and walk in.
    let ctx = context();
    let owner = test_password();
    ctx.credentials.set_password("owner", &owner).unwrap();
    let _door = at_door(&ctx, 5, "owner");
    begin(&ctx, 5, PasswordJob::Set(Secret("taken-over-1".into())), "new".into());
    assert_eq!(ctx.credentials.check_password("owner", std::net::IpAddr::from([127, 0, 0, 1]), &owner), Check::Right);
    assert!(!ctx.gate.get(5).unwrap().password_ok.load(Ordering::Acquire));
}

#[test]
fn an_operators_name_gets_no_password_from_a_session_that_did_not_prove_it() {
    let ctx = context();
    {
        let mut profiles = ctx.profiles.lock().unwrap();
        profiles.restore("Chief", (0.0, 100.0, 0.0), crate::logic::survival::MAX_HEALTH);
        profiles.set_operator("Chief", true);
    }
    let _door = at_door(&ctx, 6, "chief");
    begin(&ctx, 6, PasswordJob::Set(Secret(test_password())), "new".into());
    assert!(!ctx.credentials.has_password("chief"), "a stranger at the door gave an operator's name a password");
    assert!(!ctx.gate.get(6).unwrap().password_ok.load(Ordering::Acquire));

    // A name that is not an operator's chooses as it always did.
    let _door = at_door(&ctx, 7, "newcomer");
    begin(&ctx, 7, PasswordJob::Set(Secret(test_password())), "new".into());
    assert!(ctx.credentials.has_password("newcomer"));
    assert!(ctx.gate.get(7).unwrap().password_ok.load(Ordering::Acquire));
}

#[test]
fn one_address_registers_only_so_many_new_names_an_hour() {
    // Each new name is a record in credentials.toml for good, and the
    // login plugin offers one to anybody who types a name.
    let ctx = context();
    for i in 0..REGISTRATIONS_PER_HOUR {
        let name = format!("newcomer-{i}");
        let _door = at_door(&ctx, 100 + i as PlayerId, &name);
        begin(&ctx, 100 + i as PlayerId, PasswordJob::Set(Secret(test_password())), "new".into());
        assert!(ctx.credentials.has_password(&name), "{name} could not register");
    }
    let _door = at_door(&ctx, 99, "one-too-many");
    begin(&ctx, 99, PasswordJob::Set(Secret(test_password())), "new".into());
    assert!(!ctx.credentials.has_password("one-too-many"), "an address registered names without end");
}

#[test]
fn a_right_password_at_the_door_is_remembered_for_the_device_key() {
    let ctx = context();
    let owner = test_password();
    ctx.credentials.set_password("owner", &owner).unwrap();
    let _door = at_door(&ctx, 5, "owner");
    begin(&ctx, 5, PasswordJob::Check(Secret("not it".into())), "login".into());
    assert!(!ctx.gate.get(5).unwrap().password_ok.load(Ordering::Acquire));
    begin(&ctx, 5, PasswordJob::Check(Secret(owner)), "login".into());
    assert!(ctx.gate.get(5).unwrap().password_ok.load(Ordering::Acquire));
}

#[test]
fn a_guesser_is_shown_out_by_the_core_and_not_by_the_plugin() {
    let ctx = context();
    ctx.credentials.set_password("owner", &test_password()).unwrap();
    let mut door = at_door(&ctx, 5, "owner");
    for _ in 0..crate::logic::credentials::FREE_ATTEMPTS {
        begin(&ctx, 5, PasswordJob::Check(Secret("guess".into())), "login".into());
    }
    let mut shut = false;
    while let Ok(word) = door.try_recv() {
        shut |= matches!(word, Word::Refuse(DisconnectReason::TooManyAttempts { .. }));
    }
    assert!(shut, "five wrong guesses and the core said nothing");
}
