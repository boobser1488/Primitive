//! Who may play as whom: Bad Engine's password table
//! (`bad_engine_server::credentials`, since step 10a-ii), filed under this
//! game's player ids and written through its store -- and the server's own
//! permanent key, which stayed here.
//!
//! The engine has argon2id and why, the device keys and why they are a fast
//! hash, the two counts of wrong guesses (per network, and per name across
//! every network) and the audit's A5 they answer, the queue in front of the
//! argon2 runs. What is the game's is [`KEEPING`]: a name is filed under
//! its `Uuid::of_name`, a file written before that hash changed is re-filed
//! from `Uuid::legacy_of_name`, and a file reaches the disk the way every
//! file this server keeps does (`stores::write_synced`, `stores::sync_dir`).
//!
//! **Only the core touches a password.** A plugin asks "set this one",
//! "is this the one", "is there one" (`plugins::register_api`) and gets a
//! yes or a no; it never sees a hash and never makes one.
//!
//! **Every name that was here still is**: `Credentials::in_memory()` and
//! `Credentials::load(dir)` take no keeping (this game's is the only one),
//! every method of the table is reached through `Deref`, and the free
//! functions and limits are re-exported, so `credentials::hash_password`,
//! `credentials::Check` and `credentials::FREE_ATTEMPTS` are where they
//! were. A newtype rather than an alias for the reason `WorldClock` is one
//! (step 10a-i): the two constructors keep their signatures, and an alias
//! would have every caller pass the keeping.

use std::path::Path;

use primitive_shared::secure::{key_from_hex, to_hex, ServerKey};
use serde::{Deserialize, Serialize};

use crate::logic::profiles::Uuid;

pub use bad_engine_server::credentials::{
    hash_password, off_the_runtime, verify_password, Check, Keeping, ARGON2_AT_ONCE, COUNTS_KEPT, FILE_NAME,
    FIRST_WAIT, FREE_ATTEMPTS, KNOWN_NETWORKS, LONGEST_WAIT, MAX_DEVICES, MAX_PASSWORD_CHARS, MIN_PASSWORD_CHARS,
    NAME_WIDE_FREE,
};

/// How this game files a name and puts a file on the disk.
pub const KEEPING: Keeping = Keeping {
    key_of: |name| Uuid::of_name(name).to_string(),
    // **Filed under the old hash, moved to the new one** by the name each
    // record keeps, and written back at once: a password left under the old
    // key would be a name with no password to this build -- one anybody
    // could take at the door.
    former_key_of: Some(|name| Uuid::legacy_of_name(name).to_string()),
    write_synced: crate::stores::write_synced,
    sync_dir: crate::stores::sync_dir,
};

/// The table, behind one lock, written through to disk on every change --
/// the engine's, filed this game's way.
pub struct Credentials(bad_engine_server::credentials::Credentials);

impl std::ops::Deref for Credentials {
    type Target = bad_engine_server::credentials::Credentials;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Credentials {
    /// An empty table that is never written -- a test's, or a world with
    /// no folder.
    pub fn in_memory() -> Self {
        Self(bad_engine_server::credentials::Credentials::in_memory(KEEPING))
    }

    /// Reads `<world>/credentials.toml`. A missing file is a server nobody
    /// has set a password on yet.
    pub fn load(dir: &Path) -> std::io::Result<Self> {
        bad_engine_server::credentials::Credentials::load(dir, KEEPING).map(Self)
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
///
/// Stayed in the game at step 10a-ii, though the key is the engine's
/// (`bad_engine_net::secure::ServerKey`): where it lives (beside *this*
/// game's world) and the words written above it are the server owner's
/// to read, and the engine has no world folder to put it beside yet.
pub fn load_or_create_key(dir: Option<&Path>) -> std::io::Result<ServerKey> {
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
            crate::stores::write_synced(&path, text.as_bytes())?;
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
