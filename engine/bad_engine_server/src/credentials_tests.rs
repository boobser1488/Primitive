use super::*;

/// Where a test's player types from.
const HOME: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(192, 0, 2, 10));

/// A stand-in game's keeping: names filed case-blind, an older build that
/// filed them with a prefix, and files written plainly.
const KEEPING: Keeping = Keeping {
    key_of: |name| name.trim().to_lowercase(),
    former_key_of: Some(|name| format!("old:{name}")),
    write_synced: |path, bytes| std::fs::write(path, bytes),
    sync_dir: |_| Ok(()),
};

fn table() -> Credentials {
    Credentials::in_memory(KEEPING)
}

fn temp_dir(what: &str) -> PathBuf {
    std::env::temp_dir().join(format!("bad-engine-{what}-{}-{}", std::process::id(), to_hex(&random_bytes::<6>())))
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
    let table = table();
    let password = test_password();
    table.set_password("Shamkhan", &password).unwrap();
    assert!(table.has_password("shamkhan"));
    assert_eq!(table.check_password("SHAMKHAN", HOME, &password), Check::Right);
}

#[test]
fn five_wrong_in_a_row_shut_the_door_and_the_wait_grows() {
    let table = table();
    let password = test_password();
    table.set_password("owner", &password).unwrap();
    let start = Instant::now();
    for attempt in 1..FREE_ATTEMPTS {
        assert_eq!(table.check_password_at("owner", HOME, "guess", start), Check::Wrong, "{attempt}");
    }
    assert_eq!(
        table.check_password_at("owner", HOME, "guess", start),
        Check::Shut(FIRST_WAIT.as_secs() as u32),
        "the fifth wrong answer shuts the door"
    );
    // While it is shut, even the right password is not looked at --
    // otherwise the wait would only slow down the wrong guesses.
    assert!(matches!(table.check_password_at("owner", HOME, &password, start), Check::Shut(_)));
    // After the wait, one more wrong answer shuts it for twice as long.
    let later = start + FIRST_WAIT + Duration::from_secs(1);
    assert_eq!(
        table.check_password_at("owner", HOME, "guess", later),
        Check::Shut(FIRST_WAIT.as_secs() as u32 * 2)
    );
    // ...and the right one, once let through, clears the count.
    let much_later = later + LONGEST_WAIT;
    assert_eq!(table.check_password_at("owner", HOME, &password, much_later), Check::Right);
    assert_eq!(table.check_password_at("owner", HOME, "guess", much_later), Check::Wrong);
}

/// **A stranger shuts only their own door** (the audit's A5): five wrong
/// guesses at a name from one network and that network waits; the owner,
/// typing from home, is let straight in.
#[test]
fn a_stranger_guessing_a_name_does_not_shut_its_owner_out() {
    let table = table();
    let password = test_password();
    table.set_password("owner", &password).unwrap();
    let stranger = IpAddr::V4(std::net::Ipv4Addr::new(198, 51, 100, 7));
    let start = Instant::now();
    for _ in 0..FREE_ATTEMPTS {
        table.check_password_at("owner", stranger, "guess", start);
    }
    assert!(matches!(table.check_password_at("owner", stranger, &password, start), Check::Shut(_)), "the guesser's own door stayed open");
    assert_eq!(table.check_password_at("owner", HOME, &password, start), Check::Right, "the owner was shut out by a stranger");
}

/// **...and a guesser with a thousand addresses meets the name-wide count**,
/// which shuts every network the name was never let in from -- and not the
/// one the owner has been let in from.
#[test]
fn guesses_from_many_addresses_shut_strangers_out_of_a_name_but_not_its_owners_home() {
    let table = table();
    let password = test_password();
    table.set_password("owner", &password).unwrap();
    let start = Instant::now();
    assert_eq!(table.check_password_at("owner", HOME, &password, start), Check::Right);
    let mut shut = false;
    for n in 0..NAME_WIDE_FREE * 2 {
        let guesser = IpAddr::V4(std::net::Ipv4Addr::new(203, 0, (n / 250) as u8, (n % 250) as u8 + 1));
        shut |= matches!(table.check_password_at("owner", guesser, "guess", start), Check::Shut(_));
    }
    assert!(shut, "{} guesses from as many addresses were never slowed", NAME_WIDE_FREE * 2);
    let fresh = IpAddr::V4(std::net::Ipv4Addr::new(203, 0, 113, 200));
    assert!(matches!(table.check_password_at("owner", fresh, &password, start), Check::Shut(_)), "a new network walked past the name-wide count");
    assert_eq!(table.check_password_at("owner", HOME, &password, start), Check::Right, "the owner's home was shut by the guessing");
}

/// A count nobody adds to is forgotten once there are more than an honest
/// server keeps -- a guesser naming a new name every knock does not grow
/// the table for ever.
#[test]
fn counts_nobody_adds_to_are_forgotten_past_a_size() {
    let table = table();
    let start = Instant::now();
    {
        let mut store = table.lock();
        for n in 0..COUNTS_KEPT + 10 {
            let mut strikes = Strikes::default();
            strikes.note_wrong(start);
            store.by_name.insert((format!("name{n}"), HOME), strikes);
        }
        store.prune(start + LONGEST_WAIT + Duration::from_secs(1));
        assert!(store.by_name.is_empty(), "{} stale counts were kept", store.by_name.len());
    }
}

/// **A password filed under a name's former key is still that name's
/// password** after a game changed how it files names, and the file is
/// rewritten under the new one: left under the old key it would be a name
/// with no password, free to anybody at the door.
#[test]
fn a_password_filed_under_the_former_key_still_guards_its_name() {
    let dir = temp_dir("former-key");
    std::fs::create_dir_all(&dir).unwrap();
    let password = test_password();
    let mut file = SaveFile::default();
    file.players.insert(
        "old:Elder".to_string(),
        Record { name: "Elder".into(), password: hash_password(&password), devices: Vec::new() },
    );
    std::fs::write(dir.join(FILE_NAME), toml::to_string(&file).unwrap()).unwrap();

    let table = Credentials::load(&dir, KEEPING).unwrap();
    assert!(table.has_password("elder"), "the old password was lost in the move");
    assert_eq!(table.check_password("elder", HOME, &password), Check::Right);
    let written = std::fs::read_to_string(dir.join(FILE_NAME)).unwrap();
    assert!(written.contains("[players.elder]"), "the move was not written back: {written}");
    assert!(!written.contains("old:Elder"), "the old key is still in the file");
    let _ = std::fs::remove_dir_all(&dir);
}

/// **A game that never changed its keys moves nothing**, and a file it
/// loads is not written back on loading.
#[test]
fn without_a_former_key_a_loaded_file_is_left_as_it_is() {
    let dir = temp_dir("no-former-key");
    std::fs::create_dir_all(&dir).unwrap();
    let mut file = SaveFile::default();
    file.players.insert(
        "old:Elder".to_string(),
        Record { name: "Elder".into(), password: hash_password(&test_password()), devices: Vec::new() },
    );
    let text = toml::to_string(&file).unwrap();
    std::fs::write(dir.join(FILE_NAME), &text).unwrap();
    let keeping = Keeping { former_key_of: None, ..KEEPING };
    let table = Credentials::load(&dir, keeping).unwrap();
    assert!(!table.has_password("elder"), "a key nobody named as former was moved");
    assert_eq!(std::fs::read_to_string(dir.join(FILE_NAME)).unwrap(), text);
    let _ = std::fs::remove_dir_all(&dir);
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
    let table = table();
    table.set_password("a", &test_password()).unwrap();
    let other = test_password();
    table.set_password("b", &other).unwrap();
    for _ in 0..FREE_ATTEMPTS {
        table.check_password("a", HOME, "guess");
    }
    assert!(table.shut_for("a", HOME).is_some());
    assert_eq!(table.check_password("b", HOME, &other), Check::Right);
}

#[test]
fn a_device_key_lets_its_device_in_and_no_other() {
    let table = table();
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
    let table = table();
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
    let table = table();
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
    let table = table();
    table.set_password("forgetful", &test_password()).unwrap();
    let phone = table.issue_device_key("forgetful");
    assert!(table.clear("forgetful"));
    assert!(!table.check_device_key("forgetful", &phone));
    assert!(!table.has_password("forgetful"));
}

#[test]
fn a_password_too_short_or_too_long_is_not_stored() {
    let table = table();
    assert!(table.set_password("x", "abc").is_err());
    assert!(table.set_password("x", &"a".repeat(MAX_PASSWORD_CHARS + 1)).is_err());
    assert!(!table.has_password("x"));
}

#[test]
fn the_file_holds_hashes_and_comes_back_whole() {
    let dir = temp_dir("credentials");
    let password = test_password();
    let key = {
        let table = Credentials { dir: Some(dir.clone()), ..table() };
        table.set_password("keeper", &password).unwrap();
        table.issue_device_key("keeper")
    };
    let text = std::fs::read_to_string(dir.join(FILE_NAME)).unwrap();
    assert!(!text.contains(&password), "the password itself was written down");
    assert!(!text.contains(&key), "the device key itself was written down");
    let back = Credentials::load(&dir, KEEPING).unwrap();
    assert_eq!(back.check_password("keeper", HOME, &password), Check::Right);
    assert!(back.check_device_key("keeper", &key));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_wrong_server_password_shuts_out_the_address_and_not_everybody() {
    let table = table();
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

#[test]
fn guesses_at_the_server_password_from_one_ipv6_network_are_counted_together() {
    // An IPv6 subscriber is handed a /64 -- eighteen billion billion
    // addresses -- and a count per address is no count at all there.
    let table = table();
    let password = test_password();
    let stored = hash_password(&password);
    let now = Instant::now();
    for i in 0..FREE_ATTEMPTS {
        let address: IpAddr = format!("2001:db8:1:2::{:x}", i + 1).parse().unwrap();
        table.check_server_password_at(&stored, address, "guess", now);
    }
    let next: IpAddr = "2001:db8:1:2:ffff::9".parse().unwrap();
    assert!(
        matches!(table.check_server_password_at(&stored, next, &password, now), Check::Shut(_)),
        "a fresh address in the same /64 guessed on"
    );
    // ...and the next network over is somebody else.
    let neighbour: IpAddr = "2001:db8:1:3::1".parse().unwrap();
    assert_eq!(table.check_server_password_at(&stored, neighbour, &password, now), Check::Right);
}

#[test]
fn an_ipv4_address_written_the_ipv6_way_is_the_same_address() {
    let table = table();
    let password = test_password();
    let stored = hash_password(&password);
    let now = Instant::now();
    let plain: IpAddr = "192.0.2.5".parse().unwrap();
    let mapped: IpAddr = "::ffff:192.0.2.5".parse().unwrap();
    for i in 0..FREE_ATTEMPTS {
        let address = if i % 2 == 0 { plain } else { mapped };
        table.check_server_password_at(&stored, address, "guess", now);
    }
    assert!(matches!(table.check_server_password_at(&stored, plain, &password, now), Check::Shut(_)));
}

#[test]
fn no_more_than_a_few_argon2_runs_are_ever_in_memory_at_once() {
    // Each is 19 MiB. Without a cap, a crowd at the door is a crowd of
    // them, and a server's memory is whatever the crowd decides.
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    let stop = Arc::new(AtomicBool::new(false));
    let watcher = {
        let stop = Arc::clone(&stop);
        std::thread::spawn(move || {
            let mut most = 0;
            while !stop.load(Ordering::Relaxed) {
                most = most.max(argon2_running());
                std::thread::yield_now();
            }
            most
        })
    };
    let hashers: Vec<_> = (0..ARGON2_AT_ONCE * 3)
        .map(|_| std::thread::spawn(|| hash_password("many at once")))
        .collect();
    for h in hashers {
        h.join().unwrap();
    }
    stop.store(true, Ordering::Relaxed);
    let most = watcher.join().unwrap();
    assert!(most <= ARGON2_AT_ONCE, "{most} argon2 runs at once");
    assert!(most > 0, "the watcher saw nothing run");
}

#[test]
fn a_first_password_is_not_set_over_one_that_arrived_meanwhile() {
    // Two connections at the door under one name, both choosing: the
    // second must not overwrite the first after both saw "no password".
    let table = table();
    let first = test_password();
    table.set_first_password("twin", &first).unwrap();
    assert!(table.set_first_password("twin", &test_password()).is_err());
    assert_eq!(table.check_password("twin", HOME, &first), Check::Right);
}
