use super::*;

#[test]
fn a_server_keeps_its_key_from_one_start_to_the_next() {
    let dir = std::env::temp_dir().join(format!(
        "primitive-key-{}-{}",
        std::process::id(),
        to_hex(&random_bytes::<6>())
    ));
    let first = load_or_create_key(Some(&dir)).unwrap();
    let second = load_or_create_key(Some(&dir)).unwrap();
    assert_eq!(first.public, second.public);
    assert_eq!(first.private, second.private);
    std::fs::write(dir.join(KEY_FILE), "private = \"nonsense\"\npublic = \"\"\n").unwrap();
    assert!(load_or_create_key(Some(&dir)).is_err(), "a broken key file became a new key");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A password made up here and nowhere else.
fn test_password() -> String {
    format!("test-{}", to_hex(&random_bytes::<6>()))
}

#[test]
fn a_stored_password_is_an_argon2id_hash_and_not_the_password() {
    let password = test_password();
    let stored = hash_password(&password);
    assert!(stored.starts_with("$argon2id$"), "{stored}");
    assert!(!stored.contains(&password));
    assert!(verify_password(&stored, &password));
    assert!(!verify_password(&stored, "something else"));
}

#[test]
fn the_same_password_twice_is_two_different_hashes() {
    // The salt: without it, two players with one password would have
    // one hash, and cracking it would be cracking both.
    let password = test_password();
    assert_ne!(hash_password(&password), hash_password(&password));
}

#[test]
fn an_empty_stored_line_matches_nothing_not_even_an_empty_password() {
    assert!(!verify_password("", ""));
    assert!(!verify_password("not a hash", "not a hash"));
}

#[test]
fn a_name_is_checked_without_regard_to_its_capitals() {
    let table = Credentials::in_memory();
    let password = test_password();
    table.set_password("Shamkhan", &password).unwrap();
    assert!(table.has_password("shamkhan"));
    assert_eq!(table.check_password("SHAMKHAN", &password), Check::Right);
}

#[test]
fn five_wrong_in_a_row_shut_the_door_and_the_wait_grows() {
    let table = Credentials::in_memory();
    let password = test_password();
    table.set_password("owner", &password).unwrap();
    let start = Instant::now();
    for attempt in 1..FREE_ATTEMPTS {
        assert_eq!(table.check_password_at("owner", "guess", start), Check::Wrong, "{attempt}");
    }
    assert_eq!(
        table.check_password_at("owner", "guess", start),
        Check::Shut(FIRST_WAIT.as_secs() as u32),
        "the fifth wrong answer shuts the door"
    );
    // While it is shut, even the right password is not looked at --
    // otherwise the wait would only slow down the wrong guesses.
    assert!(matches!(table.check_password_at("owner", &password, start), Check::Shut(_)));
    // After the wait, one more wrong answer shuts it for twice as long.
    let later = start + FIRST_WAIT + Duration::from_secs(1);
    assert_eq!(
        table.check_password_at("owner", "guess", later),
        Check::Shut(FIRST_WAIT.as_secs() as u32 * 2)
    );
    // ...and the right one, once let through, clears the count.
    let much_later = later + LONGEST_WAIT;
    assert_eq!(table.check_password_at("owner", &password, much_later), Check::Right);
    assert_eq!(table.check_password_at("owner", "guess", much_later), Check::Wrong);
}

#[test]
fn the_wait_stops_growing_at_an_hour() {
    let mut strikes = Strikes::default();
    let now = Instant::now();
    let mut last = None;
    for _ in 0..40 {
        last = strikes.note_wrong(now);
    }
    assert_eq!(last, Some(LONGEST_WAIT));
}

#[test]
fn one_name_shut_out_does_not_shut_out_another() {
    let table = Credentials::in_memory();
    table.set_password("a", &test_password()).unwrap();
    let other = test_password();
    table.set_password("b", &other).unwrap();
    for _ in 0..FREE_ATTEMPTS {
        table.check_password("a", "guess");
    }
    assert!(table.shut_for("a").is_some());
    assert_eq!(table.check_password("b", &other), Check::Right);
}

#[test]
fn a_device_key_lets_its_device_in_and_no_other() {
    let table = Credentials::in_memory();
    table.set_password("traveller", &test_password()).unwrap();
    let phone = table.issue_device_key("traveller");
    let laptop = table.issue_device_key("traveller");
    assert!(table.check_device_key("traveller", &phone));
    assert!(table.check_device_key("traveller", &laptop));
    assert!(!table.check_device_key("traveller", &to_hex(&random_bytes::<32>())));
    assert!(!table.check_device_key("traveller", ""));
    // A key is for a name, not for the server.
    table.set_password("stranger", &test_password()).unwrap();
    assert!(!table.check_device_key("stranger", &phone));
}

#[test]
fn forgetting_devices_and_changing_the_password_both_take_every_key_back() {
    let table = Credentials::in_memory();
    table.set_password("traveller", &test_password()).unwrap();
    let phone = table.issue_device_key("traveller");
    assert_eq!(table.forget_devices("traveller"), 1);
    assert!(!table.check_device_key("traveller", &phone));

    let laptop = table.issue_device_key("traveller");
    table.set_password("traveller", &test_password()).unwrap();
    assert!(
        !table.check_device_key("traveller", &laptop),
        "a device that got in with the old password still gets in"
    );
}

#[test]
fn a_name_keeps_keys_for_only_so_many_devices_and_drops_the_oldest() {
    let table = Credentials::in_memory();
    table.set_password("collector", &test_password()).unwrap();
    let first = table.issue_device_key("collector");
    for _ in 0..MAX_DEVICES {
        table.issue_device_key("collector");
    }
    assert_eq!(table.device_count("collector"), MAX_DEVICES);
    assert!(!table.check_device_key("collector", &first));
}

#[test]
fn a_name_whose_password_was_cleared_keeps_no_devices() {
    let table = Credentials::in_memory();
    table.set_password("forgetful", &test_password()).unwrap();
    let phone = table.issue_device_key("forgetful");
    assert!(table.clear("forgetful"));
    assert!(!table.check_device_key("forgetful", &phone));
    assert!(!table.has_password("forgetful"));
}

#[test]
fn a_password_too_short_or_too_long_is_not_stored() {
    let table = Credentials::in_memory();
    assert!(table.set_password("x", "abc").is_err());
    assert!(table.set_password("x", &"a".repeat(MAX_PASSWORD_CHARS + 1)).is_err());
    assert!(!table.has_password("x"));
}

#[test]
fn the_file_holds_hashes_and_comes_back_whole() {
    let dir = std::env::temp_dir().join(format!(
        "primitive-credentials-{}-{}",
        std::process::id(),
        to_hex(&random_bytes::<6>())
    ));
    let password = test_password();
    let key = {
        let table = Credentials { store: Mutex::new(Store::default()), dir: Some(dir.clone()) };
        table.set_password("keeper", &password).unwrap();
        table.issue_device_key("keeper")
    };
    let text = std::fs::read_to_string(dir.join(FILE_NAME)).unwrap();
    assert!(!text.contains(&password), "the password itself was written down");
    assert!(!text.contains(&key), "the device key itself was written down");
    let back = Credentials::load(&dir).unwrap();
    assert_eq!(back.check_password("keeper", &password), Check::Right);
    assert!(back.check_device_key("keeper", &key));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_wrong_server_password_shuts_out_the_address_and_not_everybody() {
    let table = Credentials::in_memory();
    let password = test_password();
    let stored = hash_password(&password);
    let guesser: IpAddr = "10.0.0.7".parse().unwrap();
    let friend: IpAddr = "10.0.0.8".parse().unwrap();
    let now = Instant::now();
    for _ in 0..FREE_ATTEMPTS {
        table.check_server_password_at(&stored, guesser, "guess", now);
    }
    assert!(matches!(table.check_server_password_at(&stored, guesser, &password, now), Check::Shut(_)));
    assert_eq!(table.check_server_password_at(&stored, friend, &password, now), Check::Right);
}
