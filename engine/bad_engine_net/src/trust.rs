//! What this device remembers about the servers it has been to: each
//! one's key, the server's own password if the player asked for it to be
//! kept, and the key each name was handed after a password login.
//!
//! ## Remembering a server by its key
//!
//! The first connection to an address takes the key the server shows and
//! writes it down; every connection after compares. A different key is
//! either the owner having made a new one -- moving the world without its
//! `server.key`, say -- or a different computer answering at that address
//! and pretending. The game cannot tell which, so it does not guess: it
//! stops, shows both fingerprints, and connects only if the player says to
//! -- which is the game's screen to draw; [`Keyring::known_key`] is the
//! question it asks. **Nothing secret goes out before that check**: the
//! remembered server password and the device key travel in the login,
//! which a game sends after the key has been compared, so a server that is
//! not the one remembered never sees either.
//!
//! ## Where it is kept, and what that protects
//!
//! In `keyring.toml` ([`KEYRING_PATH`]), beside a game's other files and
//! **not** in its settings or its list of servers. Those are the files a
//! player copies into a bug report, pastes into a chat to show a setting,
//! or carries to another machine; a password in either would travel with
//! them. This one has no reason to be shown to anybody. On a phone it sits
//! in the app's private folder, which no other app can read; on a desktop
//! it is in the player's own folder, and on Unix it is written readable by
//! its owner only.
//!
//! This was the game's client's own (`net/trust.rs`) until Bad Engine step
//! 10a-ii; it reads nothing of the game but the hex helpers beside it in
//! [`crate::secure`].
//!
//! Rejected: **scrambling it** with a key the game carries. Anybody who can
//! read the file can read the game, so it would hide the password from the
//! player and from nobody else. Rejected too: the operating system's
//! keychain. There is one per platform and none on Android that a native
//! library can reach without Java, and the game would then keep its
//! secrets three different ways with three different ways to lose them.
//!
//! What makes plain storage acceptable is what is *not* in it: **the
//! player's own password is never stored at all.** It is typed into the
//! server's window, used once, and replaced by a device key -- which the
//! server can take back (`/forgetdevices`) without the password changing.
//! What a stolen `keyring.toml` gives away is a server's shared password
//! (one the owner gave to friends anyway) and keys that can be revoked
//! from the server's side the moment the phone is missing.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::secure::{key_from_hex, to_hex};
use serde::{Deserialize, Serialize};

/// Where [`Keyring::load`] keeps it: relative, beside the game's other
/// files in whatever folder it runs from.
pub const KEYRING_PATH: &str = "keyring.toml";

/// One server, by address.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerRecord {
    /// The server's public key, hex.
    pub key: String,
    /// The server's own password, if the player asked for it to be kept.
    pub password: String,
    /// The key each name was handed on this server, by lower-cased name.
    pub devices: BTreeMap<String, String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct KeyringFile {
    servers: BTreeMap<String, ServerRecord>,
}

/// The file, loaded, and where to write it back.
pub struct Keyring {
    path: Option<PathBuf>,
    file: KeyringFile,
}

fn name_key(username: &str) -> String {
    username.trim().to_lowercase()
}

impl Keyring {
    /// The game's own keyring, beside its other files.
    pub fn load() -> Self {
        Self::at(Path::new(KEYRING_PATH))
    }

    pub fn at(path: &Path) -> Self {
        let file = match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).unwrap_or_else(|e| {
                eprintln!("{} is unreadable ({e}); starting a new one", path.display());
                KeyringFile::default()
            }),
            Err(_) => KeyringFile::default(),
        };
        Self { path: Some(path.to_path_buf()), file }
    }

    /// One that is never written, for a test. Not behind `cfg(test)`,
    /// which is this crate's own tests and not a game's.
    pub fn in_memory() -> Self {
        Self { path: None, file: KeyringFile::default() }
    }

    fn save(&self) {
        let Some(path) = &self.path else { return };
        let text = match toml::to_string_pretty(&self.file) {
            Ok(text) => text,
            Err(e) => {
                eprintln!("could not write {}: {e}", path.display());
                return;
            }
        };
        if let Err(e) = std::fs::write(path, text) {
            eprintln!("could not write {}: {e}", path.display());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
    }

    /// The key this address was trusted with, if it has ever been.
    pub fn known_key(&self, address: &str) -> Option<[u8; 32]> {
        self.file.servers.get(address).and_then(|r| key_from_hex(&r.key))
    }

    /// Trusts `key` for `address` from now on: the first time, or after
    /// the player has said yes to a changed key.
    pub fn trust(&mut self, address: &str, key: [u8; 32]) {
        let record = self.file.servers.entry(address.to_string()).or_default();
        let hex = to_hex(&key);
        if record.key != hex {
            record.key = hex;
            self.save();
        }
    }

    /// The server's own password, or empty.
    pub fn password(&self, address: &str) -> String {
        self.file.servers.get(address).map(|r| r.password.clone()).unwrap_or_default()
    }

    /// Keeps the server's password (empty forgets it).
    pub fn set_password(&mut self, address: &str, password: &str) {
        let record = self.file.servers.entry(address.to_string()).or_default();
        if record.password != password {
            record.password = password.to_string();
            self.save();
        }
    }

    /// The device key `username` was handed at `address`, or empty.
    pub fn device_key(&self, address: &str, username: &str) -> String {
        self.file
            .servers
            .get(address)
            .and_then(|r| r.devices.get(&name_key(username)))
            .cloned()
            .unwrap_or_default()
    }

    pub fn set_device_key(&mut self, address: &str, username: &str, key: &str) {
        let record = self.file.servers.entry(address.to_string()).or_default();
        record.devices.insert(name_key(username), key.to_string());
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secure::{random_bytes, ServerKey};

    #[test]
    fn a_server_is_remembered_by_its_key_and_a_new_key_is_noticed() {
        let mut ring = Keyring::in_memory();
        let first = ServerKey::generate();
        assert_eq!(ring.known_key("host:7878"), None, "a new address is unknown");
        ring.trust("host:7878", first.public);
        assert_eq!(ring.known_key("host:7878"), Some(first.public));
        let impostor = ServerKey::generate();
        assert_ne!(ring.known_key("host:7878"), Some(impostor.public));
    }

    #[test]
    fn a_device_key_is_kept_per_server_and_per_name_whatever_the_capitals() {
        let mut ring = Keyring::in_memory();
        let key = to_hex(&random_bytes::<32>());
        ring.set_device_key("a:1", "Anna", &key);
        assert_eq!(ring.device_key("a:1", "anna"), key);
        assert_eq!(ring.device_key("a:1", "boris"), "");
        assert_eq!(ring.device_key("b:1", "anna"), "", "a key is for one server");
        // A new key for the name -- a new password login on this device --
        // replaces the old one rather than piling up beside it.
        let newer = to_hex(&random_bytes::<32>());
        ring.set_device_key("a:1", "ANNA", &newer);
        assert_eq!(ring.device_key("a:1", "anna"), newer);
    }

    #[test]
    fn the_keyring_survives_being_written_and_read() {
        let dir = std::env::temp_dir().join(format!(
            "bad-engine-keyring-{}-{}",
            std::process::id(),
            to_hex(&random_bytes::<6>())
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(KEYRING_PATH);
        let key = ServerKey::generate();
        let password = format!("test-{}", to_hex(&random_bytes::<4>()));
        {
            let mut ring = Keyring::at(&path);
            ring.trust("h:1", key.public);
            ring.set_password("h:1", &password);
        }
        let back = Keyring::at(&path);
        assert_eq!(back.known_key("h:1"), Some(key.public));
        assert_eq!(back.password("h:1"), password);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
