//! What only the game can say about its passwords: that a name is filed
//! under its player id (and so is case-blind), that a file written under
//! the old id still guards its names, and that the server's key outlives a
//! restart. The table's own rules -- the waits, the devices, the cap on
//! argon2 runs -- are the engine's and tested there
//! (`bad_engine_server::credentials`).

use super::*;
use primitive_shared::secure::random_bytes;
use std::net::IpAddr;

/// Where a test's player types from.
const HOME: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(192, 0, 2, 10));

/// A password made up here and nowhere else.
fn test_password() -> String {
    format!("test-{}", to_hex(&random_bytes::<6>()))
}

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

#[test]
fn a_name_is_checked_without_regard_to_its_capitals() {
    let table = Credentials::in_memory();
    let password = test_password();
    table.set_password("Shamkhan", &password).unwrap();
    assert!(table.has_password("shamkhan"));
    assert_eq!(table.check_password("SHAMKHAN", HOME, &password), Check::Right);
}

/// **A password filed under a name's old UUID is still that name's password**
/// after the hash changed, and the file is rewritten under the new one: left
/// under the old key it would be a name with no password, free to anybody
/// at the door.
#[test]
fn a_password_filed_under_the_old_hash_still_guards_its_name() {
    let dir = std::env::temp_dir().join(format!("primitive-legacy-cred-{}-{}", std::process::id(), to_hex(&random_bytes::<6>())));
    std::fs::create_dir_all(&dir).unwrap();
    let password = test_password();
    // The file as a build before the hash changed wrote it.
    let old = format!(
        "[players.\"{}\"]\nname = \"Elder\"\npassword = \"{}\"\n",
        Uuid::legacy_of_name("Elder"),
        hash_password(&password)
    );
    std::fs::write(dir.join(FILE_NAME), old).unwrap();

    let table = Credentials::load(&dir).unwrap();
    assert!(table.has_password("elder"), "the old password was lost in the move");
    assert_eq!(table.check_password("elder", HOME, &password), Check::Right);
    let written = std::fs::read_to_string(dir.join(FILE_NAME)).unwrap();
    assert!(written.contains(&Uuid::of_name("elder").to_string()), "the move was not written back");
    assert!(!written.contains(&Uuid::legacy_of_name("elder").to_string()), "the old key is still in the file");
    let _ = std::fs::remove_dir_all(&dir);
}
