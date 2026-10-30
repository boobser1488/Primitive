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

/// How many argon2 runs the whole process does at once.
///
/// **Each run is 19 MiB and tens of milliseconds of one core**, which is
/// the point of it for a stolen file and the danger of it for a server: a
/// crowd at the door -- each knock with a guess at the server's password,
/// or a player answering a password window as fast as the window allows
/// -- was a crowd of runs, each on its own blocking thread, and the
/// server's memory and cores were whatever the crowd decided. Three is
/// enough for people logging in (one login is one run, done before the
/// next person has finished typing) and a ceiling of under 60 MiB however
/// many are asking. Every run, whoever asks for it, takes a turn here:
/// `hash_password` and `verify_password` are the only two ways in.
pub const ARGON2_AT_ONCE: usize = 3;

/// The turns, counted. A plain mutex and condvar rather than tokio's
/// semaphore because the runs themselves happen on blocking threads, the
/// console's and tests' included, where there is nothing to `.await`.
struct Turns {
    running: Mutex<usize>,
    freed: std::sync::Condvar,
}

static TURNS: Turns = Turns { running: Mutex::new(0), freed: std::sync::Condvar::new() };

/// One argon2 run's turn, given back when it is dropped.
struct Turn;

impl Turn {
    fn take() -> Self {
        let mut running = TURNS.running.lock().unwrap_or_else(|e| e.into_inner());
        while *running >= ARGON2_AT_ONCE {
            running = TURNS.freed.wait(running).unwrap_or_else(|e| e.into_inner());
        }
        *running += 1;
        Turn
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let mut running = TURNS.running.lock().unwrap_or_else(|e| e.into_inner());
        *running -= 1;
        TURNS.freed.notify_one();
    }
}

/// How many argon2 runs are going on right now.
#[cfg(test)]
pub(crate) fn argon2_running() -> usize {
    *TURNS.running.lock().unwrap_or_else(|e| e.into_inner())
}

/// The queue in front of the turns, for callers on the runtime.
///
/// **A second count, of the same size, and it is not redundant.** The turns
/// alone bound the runs but not the blocking threads waiting for one: every
/// knock handed to `spawn_blocking` would park a thread of its own on the
/// condvar, and tokio makes up to five hundred of those. Waiting here
/// instead is a task -- a few hundred bytes -- and only a caller holding
/// one of these permits is handed a thread at all.
static QUEUE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(ARGON2_AT_ONCE);

/// Runs `work` (which hashes or checks a password) off the runtime's
/// threads, waiting its turn among every other argon2 run in the process.
/// `None` only if the work panicked.
pub async fn off_the_runtime<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let _permit = QUEUE.acquire().await.ok()?;
    tokio::task::spawn_blocking(work).await.ok()
}

/// Hashes a password, argon2id, fresh salt.
pub fn hash_password(password: &str) -> String {
    let salt = SaltString::encode_b64(&random_bytes::<16>()).expect("sixteen bytes is a valid salt");
    let _turn = Turn::take();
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
        Ok(parsed) => {
            let _turn = Turn::take();
            Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok()
        }
        Err(_) => false,
    }
}

/// The places a guess at the server's password is counted against: the
/// address itself, and for IPv6 the /64 it is in.
///
/// **A /64 is one subscriber**: it is what a home or a phone is handed, and
/// every one of its eighteen billion billion addresses is theirs to knock
/// from. Counted per address alone, a guesser on IPv6 simply never met the
/// wait. An IPv4 address written the IPv6 way (`::ffff:a.b.c.d`, which is
/// how a dual-stack socket reports one) is the IPv4 address, or it would
/// be two counts for one machine.
fn guess_counts(address: IpAddr) -> Vec<IpAddr> {
    match address.to_canonical() {
        IpAddr::V4(v4) => vec![IpAddr::V4(v4)],
        IpAddr::V6(v6) => {
            let network = u128::from(v6) & !((1u128 << 64) - 1);
            vec![IpAddr::V6(v6), IpAddr::V6(std::net::Ipv6Addr::from(network))]
        }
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
    /// The newest table written to disk, by the number `save` gave it.
    /// See `save` for why the writing has a lock of its own.
    written: Mutex<u64>,
    /// The number the next table to be written gets.
    next: std::sync::atomic::AtomicU64,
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
            written: Mutex::new(0),
            next: std::sync::atomic::AtomicU64::new(1),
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
            written: Mutex::new(0),
            next: std::sync::atomic::AtomicU64::new(1),
        })
    }

    /// Writes the table, **letting go of it first.**
    ///
    /// The text is made under the table's lock and the file written after
    /// it is released. Written under it, every registration and every new
    /// device key held every other question about passwords -- "has this
    /// name one?" at the door, a device key being checked -- for as long as
    /// a disk took to write and rename a file. The writes are numbered
    /// under the table's lock, so they are numbered in the order the table
    /// changed, and one that finds a newer table already on disk is
    /// skipped: two saves racing to the disk never leave the older behind.
    fn save(&self, store: std::sync::MutexGuard<'_, Store>) {
        let Some(dir) = &self.dir else { return };
        let text = toml::to_string_pretty(&store.file);
        let number = self.next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        drop(store);
        let mut written = self.written.lock().unwrap_or_else(|e| e.into_inner());
        if *written > number {
            return;
        }
        let result = (|| -> std::io::Result<()> {
            std::fs::create_dir_all(dir)?;
            let text = text.map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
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
        match result {
            Ok(()) => *written = number,
            Err(e) => eprintln!("[auth] could not write {FILE_NAME}: {e}"),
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
        self.save(store);
        Ok(())
    }

    /// Sets a name's *first* password: refused if it has one by the time
    /// the hash is ready.
    ///
    /// **Decided under the lock that stores it**, because the hash takes
    /// tens of milliseconds and the question "has it one?" was asked before
    /// them: two connections at the door under one name could both be told
    /// "no", and the slower would quietly replace the faster's password
    /// with its own.
    pub fn set_first_password(&self, name: &str, password: &str) -> Result<(), String> {
        let count = password.chars().count();
        if !(MIN_PASSWORD_CHARS..=MAX_PASSWORD_CHARS).contains(&count) {
            return Err(format!(
                "a password needs {MIN_PASSWORD_CHARS} to {MAX_PASSWORD_CHARS} characters"
            ));
        }
        if self.has_password(name) {
            return Err("this name has a password already".to_string());
        }
        let hash = hash_password(password);
        let mut store = self.lock();
        let record = store.file.players.entry(key_of(name)).or_default();
        if !record.password.is_empty() {
            return Err("this name has a password already".to_string());
        }
        record.name = name.to_string();
        record.password = hash;
        record.devices.clear();
        store.by_name.remove(&key_of(name));
        self.save(store);
        Ok(())
    }

    /// Takes a name's password and devices away, for an operator whose
    /// player forgot theirs. The next login under the name is a first one.
    pub fn clear(&self, name: &str) -> bool {
        let mut store = self.lock();
        let removed = store.file.players.remove(&key_of(name)).is_some();
        store.by_name.remove(&key_of(name));
        if removed {
            self.save(store);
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
        self.save(store);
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
            self.save(store);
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
        let counts = guess_counts(address);
        {
            let store = self.lock();
            let wait = counts.iter().filter_map(|a| store.by_address.get(a).and_then(|s| s.wait(now))).max();
            if let Some(wait) = wait {
                return Check::Shut(whole_seconds(wait));
            }
        }
        let right = password.chars().count() <= MAX_PASSWORD_CHARS && verify_password(stored, password);
        let mut store = self.lock();
        if right {
            for a in &counts {
                store.by_address.remove(a);
            }
            Check::Right
        } else {
            // A count per address is a map a guesser with many addresses
            // grows; past a size nothing honest reaches, only the counts
            // that are actually holding somebody out are kept.
            if store.by_address.len() > 65_536 {
                store.by_address.retain(|_, s| s.wait(now).is_some());
            }
            let mut longest = None;
            for a in counts {
                longest = longest.max(store.by_address.entry(a).or_default().note_wrong(now));
            }
            match longest {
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
#[path = "credentials_tests.rs"]
mod tests;
