//! Who may play as whom: players' passwords, the keys their devices were
//! given, and how many times in a row somebody got a password wrong.
//!
//! **Only the core touches a password.** A plugin asks "set this one",
//! "is this the one", "is there one" (`plugins::register_api`) and gets a
//! yes or a no; it never sees a hash and never makes one. Rejected: letting
//! the plugin keep its own table. The login plugin would then be the place
//! a password is stored, by whoever wrote it, with whatever hash they knew
//! about -- and every server with a different plugin would store them a
//! different, mostly worse, way.
//!
//! ## How a password is kept
//!
//! **argon2id**, with the crate's defaults (19 MiB, two passes, one lane,
//! the parameters OWASP gives for it), and a fresh sixteen-byte salt each
//! time. What is stored is the PHC string -- algorithm, parameters, salt
//! and hash in one line -- so the parameters can be raised later without
//! orphaning anybody: an old line still says how it was made.
//!
//! Rejected: **a fast hash with a salt** (BLAKE2, SHA-256). A stolen
//! `credentials.toml` would then be a list of passwords to anybody with a
//! graphics card, because a fast hash is fast for the attacker too; the
//! memory argon2 asks for per guess is the whole point of it. It costs the
//! server tens of milliseconds a login, which nobody waiting at a door
//! notices.
//!
//! ## How a device key is kept
//!
//! A device key is thirty-two random bytes the server made, so there is
//! nothing to guess: it is kept as its BLAKE2s hash and compared by hash.
//! Rejected: argon2 here as well. Its slowness protects a *chosen*
//! password, which a random key is not; and a name with sixteen devices
//! would cost sixteen slow hashes to check one login, where a fast hash
//! looks the key up directly.
//!
//! ## Wrong in a row
//!
//! Five wrong passwords for one name, and the sixth waits thirty seconds;
//! every further wrong one doubles the wait, up to an hour. A right one
//! clears it. Per *name* rather than per address, because the thing being
//! protected is the name and an attacker has as many addresses as they
//! like. The price is that a stranger can make an owner wait -- and the
//! owner's own devices do not, because a device key is not a password and
//! never goes through this count.

use std::collections::{BTreeMap, HashMap};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use argon2::password_hash::SaltString;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use serde::{Deserialize, Serialize};

use crate::logic::profiles::Uuid;
use primitive_shared::secure::{random_bytes, to_hex};

const FILE_NAME: &str = "credentials.toml";

/// Wrong answers allowed before the first wait.
pub const FREE_ATTEMPTS: u32 = 5;
/// The first wait, and the longest.
pub const FIRST_WAIT: Duration = Duration::from_secs(30);
pub const LONGEST_WAIT: Duration = Duration::from_secs(3600);
/// How many devices one name keeps keys for. The oldest goes when a
/// seventeenth is let in -- a phone that was replaced does not hold a key
/// for ever.
pub const MAX_DEVICES: usize = 16;
/// The shortest password the core will store. Not a policy about what a
/// good password is -- the login plugin may ask for more -- but a floor
/// under the one that is plainly not one.
pub const MIN_PASSWORD_CHARS: usize = 4;
/// The longest, so a client cannot hand the hash a megabyte.
pub const MAX_PASSWORD_CHARS: usize = 128;

/// Hashes a password, argon2id, fresh salt.
pub fn hash_password(password: &str) -> String {
    let salt = SaltString::encode_b64(&random_bytes::<16>()).expect("sixteen bytes is a valid salt");
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .expect("the default parameters hash any input")
        .to_string()
}

/// Whether `password` is the one `stored` was made from. A stored line
/// that is not a hash at all is never matched -- in particular an empty
/// one, which would otherwise be the password nobody set.
pub fn verify_password(stored: &str, password: &str) -> bool {
    match PasswordHash::new(stored) {
        Ok(parsed) => Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok(),
        Err(_) => false,
    }
}

fn device_hash(key: &str) -> String {
    use blake2::{Blake2s256, Digest};
    to_hex(&Blake2s256::digest(key.trim().as_bytes()))
}

/// One name's entry in the file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Record {
    /// The name as it was last typed, for a person reading the file. The
    /// key the record is filed under is the UUID, which is case-blind.
    name: String,
    /// argon2id, PHC string. Empty when this name has no password.
    password: String,
    devices: Vec<Device>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Device {
    /// BLAKE2s of the key, hex.
    hash: String,
    /// Seconds since 1970 when it was handed out.
    issued: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct SaveFile {
    players: BTreeMap<String, Record>,
}

/// A run of wrong answers.
#[derive(Debug, Default, Clone, Copy)]
struct Strikes {
    wrong: u32,
    shut_until: Option<Instant>,
}

impl Strikes {
    fn wait(&self, now: Instant) -> Option<Duration> {
        self.shut_until.and_then(|until| until.checked_duration_since(now)).filter(|d| !d.is_zero())
    }

    /// Counts one wrong answer and says how long the door is now shut.
    fn note_wrong(&mut self, now: Instant) -> Option<Duration> {
        self.wrong += 1;
        if self.wrong < FREE_ATTEMPTS {
            return None;
        }
        let doublings = (self.wrong - FREE_ATTEMPTS).min(16);
        let wait = FIRST_WAIT.saturating_mul(1 << doublings).min(LONGEST_WAIT);
        self.shut_until = Some(now + wait);
        Some(wait)
    }
}

/// What checking a password came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    Right,
    Wrong,
    /// Too many wrong ones; not even looked at. Seconds left.
    Shut(u32),
    /// This name has no password to check against.
    NoPassword,
}

fn whole_seconds(wait: Duration) -> u32 {
    wait.as_secs_f32().ceil() as u32
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Default)]
struct Store {
    file: SaveFile,
    by_name: HashMap<String, Strikes>,
    by_address: HashMap<IpAddr, Strikes>,
}

/// The table, behind one lock. Written through to disk on every change:
/// a password is set once and a crash before the next autosave must not
/// be what un-sets it.
pub struct Credentials {
    store: Mutex<Store>,
    dir: Option<PathBuf>,
}

fn key_of(name: &str) -> String {
    Uuid::of_name(name).to_string()
}

impl Credentials {
    /// An empty table that is never written -- a test's, or a world with
    /// no folder.
    pub fn in_memory() -> Self {
        Self {
            store: Mutex::new(Store::default()),
            dir: None,
        }
    }

    /// Reads `<world>/credentials.toml`. A missing file is a server nobody
    /// has set a password on yet.
    pub fn load(dir: &Path) -> std::io::Result<Self> {
        let file = match std::fs::read_to_string(dir.join(FILE_NAME)) {
            Ok(text) => toml::from_str::<SaveFile>(&text)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => SaveFile::default(),
            Err(e) => return Err(e),
        };
        Ok(Self {
            store: Mutex::new(Store { file, ..Store::default() }),
            dir: Some(dir.to_path_buf()),
        })
    }

    fn save(&self, store: &Store) {
        let Some(dir) = &self.dir else { return };
        let result = (|| -> std::io::Result<()> {
            std::fs::create_dir_all(dir)?;
            let text = toml::to_string_pretty(&store.file)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            let path = dir.join(FILE_NAME);
            let tmp = path.with_extension("toml.tmp");
            std::fs::write(&tmp, text)?;
            // Hashes, not passwords -- but a hash is still something to
            // keep to the account the server runs as.
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
            }
            std::fs::rename(&tmp, &path)
        })();
        if let Err(e) = result {
            eprintln!("[auth] could not write {FILE_NAME}: {e}");
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether anybody on this server has a password at all. For the
    /// warning at startup.
    pub fn any_passwords(&self) -> bool {
        self.lock().file.players.values().any(|r| !r.password.is_empty())
    }

    pub fn has_password(&self, name: &str) -> bool {
        self.lock()
            .file
            .players
            .get(&key_of(name))
            .is_some_and(|r| !r.password.is_empty())
    }

    /// Sets a name's password, and **forgets every device that name had**.
    ///
    /// A password is changed because somebody else may know the old one,
    /// and a device that got in with it holds a key that would go on
    /// letting them in. The owner pays one login per device they still
    /// have.
    pub fn set_password(&self, name: &str, password: &str) -> Result<(), String> {
        let count = password.chars().count();
        if count < MIN_PASSWORD_CHARS {
            return Err(format!("a password needs at least {MIN_PASSWORD_CHARS} characters"));
        }
        if count > MAX_PASSWORD_CHARS {
            return Err(format!("a password may be at most {MAX_PASSWORD_CHARS} characters"));
        }
        // Hashed outside the lock: it is the slow part, and nothing about
        // it needs the table.
        let hash = hash_password(password);
        let mut store = self.lock();
        let record = store.file.players.entry(key_of(name)).or_default();
        record.name = name.to_string();
        record.password = hash;
        record.devices.clear();
        store.by_name.remove(&key_of(name));
        self.save(&store);
        Ok(())
    }

    /// Takes a name's password and devices away, for an operator whose
    /// player forgot theirs. The next login under the name is a first one.
    pub fn clear(&self, name: &str) -> bool {
        let mut store = self.lock();
        let removed = store.file.players.remove(&key_of(name)).is_some();
        store.by_name.remove(&key_of(name));
        if removed {
            self.save(&store);
        }
        removed
    }

    pub fn check_password(&self, name: &str, password: &str) -> Check {
        self.check_password_at(name, password, Instant::now())
    }

    fn check_password_at(&self, name: &str, password: &str, now: Instant) -> Check {
        let key = key_of(name);
        let stored = {
            let store = self.lock();
            if let Some(wait) = store.by_name.get(&key).and_then(|s| s.wait(now)) {
                return Check::Shut(whole_seconds(wait));
            }
            match store.file.players.get(&key) {
                Some(record) if !record.password.is_empty() => record.password.clone(),
                _ => return Check::NoPassword,
            }
        };
        // The slow part, outside the lock, for `set_password`'s reason.
        let right = password.chars().count() <= MAX_PASSWORD_CHARS && verify_password(&stored, password);
        let mut store = self.lock();
        if right {
            store.by_name.remove(&key);
            Check::Right
        } else {
            match store.by_name.entry(key).or_default().note_wrong(now) {
                Some(wait) => Check::Shut(whole_seconds(wait)),
                None => Check::Wrong,
            }
        }
    }

    /// How long a name is shut out for, if it is.
    pub fn shut_for(&self, name: &str) -> Option<u32> {
        self.lock()
            .by_name
            .get(&key_of(name))
            .and_then(|s| s.wait(Instant::now()))
            .map(whole_seconds)
    }

    /// Hands out a key for one more device and remembers its hash.
    pub fn issue_device_key(&self, name: &str) -> String {
        let key = to_hex(&random_bytes::<32>());
        let mut store = self.lock();
        let record = store.file.players.entry(key_of(name)).or_default();
        record.name = name.to_string();
        record.devices.push(Device {
            hash: device_hash(&key),
            issued: now_unix(),
        });
        if record.devices.len() > MAX_DEVICES {
            let excess = record.devices.len() - MAX_DEVICES;
            record.devices.drain(..excess);
        }
        self.save(&store);
        key
    }

    /// Whether this device was given a key for this name and still has it.
    ///
    /// Only for a name that still has a password: a key is the memory of a
    /// password login, and a name whose password an operator took away is
    /// a name whose devices were taken with it.
    pub fn check_device_key(&self, name: &str, key: &str) -> bool {
        if key.trim().is_empty() {
            return false;
        }
        let hash = device_hash(key);
        self.lock()
            .file
            .players
            .get(&key_of(name))
            .is_some_and(|r| !r.password.is_empty() && r.devices.iter().any(|d| d.hash == hash))
    }

    /// Forgets every device key a name has. Returns how many there were.
    pub fn forget_devices(&self, name: &str) -> usize {
        let mut store = self.lock();
        let count = store
            .file
            .players
            .get_mut(&key_of(name))
            .map(|r| std::mem::take(&mut r.devices).len())
            .unwrap_or(0);
        if count > 0 {
            self.save(&store);
        }
        count
    }

    pub fn device_count(&self, name: &str) -> usize {
        self.lock()
            .file
            .players
            .get(&key_of(name))
            .map_or(0, |r| r.devices.len())
    }

    /// The server's own password, checked against its hash, with the same
    /// waiting rule -- counted per *address* here, because there is no name
    /// behind a server password to count against.
    pub fn check_server_password(&self, stored: &str, address: IpAddr, password: &str) -> Check {
        self.check_server_password_at(stored, address, password, Instant::now())
    }

    fn check_server_password_at(&self, stored: &str, address: IpAddr, password: &str, now: Instant) -> Check {
        if let Some(wait) = self.lock().by_address.get(&address).and_then(|s| s.wait(now)) {
            return Check::Shut(whole_seconds(wait));
        }
        let right = password.chars().count() <= MAX_PASSWORD_CHARS && verify_password(stored, password);
        let mut store = self.lock();
        if right {
            store.by_address.remove(&address);
            Check::Right
        } else {
            match store.by_address.entry(address).or_default().note_wrong(now) {
                Some(wait) => Check::Shut(whole_seconds(wait)),
                None => Check::Wrong,
            }
        }
    }
}

const KEY_FILE: &str = "server.key";

#[derive(Serialize, Deserialize)]
struct KeyFile {
    private: String,
    public: String,
}

/// The server's permanent key: read from `<world>/server.key`, or made
/// and written there the first time.
///
/// **Beside the world and nowhere else.** The key *is* the server as far
/// as every client that has been here is concerned; a copy of the world
/// moved to another machine is the same server and keeps its key, and a
/// key in `target/` or a temporary folder would change with every build
/// and greet every returning player with "this server's key has changed"
/// -- training them to press "trust" on the one warning that matters.
///
/// A file that is there and cannot be read is an error, not a new key:
/// quietly making a new identity would be exactly that warning, for a
/// reason nobody could find.
pub fn load_or_create_key(dir: Option<&Path>) -> std::io::Result<primitive_shared::secure::ServerKey> {
    use primitive_shared::secure::{key_from_hex, ServerKey};
    let Some(dir) = dir else {
        // No folder, no permanence: a test's server, or a world that is
        // not saved. A new key every start is right for both.
        return Ok(ServerKey::generate());
    };
    let path = dir.join(KEY_FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let file: KeyFile = toml::from_str(&text)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            match (key_from_hex(&file.private), key_from_hex(&file.public)) {
                (Some(private), Some(public)) => Ok(ServerKey { private, public }),
                _ => Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("{} does not hold a key", path.display()),
                )),
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let key = ServerKey::generate();
            std::fs::create_dir_all(dir)?;
            let text = format!(
                "# This server's identity. Clients remember the public half and warn\n\
                 # their players if it ever changes. Keep the private half to yourself,\n\
                 # and copy this file with the world if the world moves.\n{}",
                toml::to_string(&KeyFile {
                    private: to_hex(&key.private),
                    public: to_hex(&key.public),
                })
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?
            );
            std::fs::write(&path, text)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
            }
            Ok(key)
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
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
}
