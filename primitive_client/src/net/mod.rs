//! The network layer: the connection to the server, and the state that
//! arrives over it.
//!
//! Everything here is about the wire. `network` owns the socket, the
//! background reader and writer tasks, and the queues between them and
//! the frame loop; `remote_players` holds the other players the server
//! tells us about and interpolates them between snapshots, because
//! snapshots arrive at the tick rate and frames do not.
//!
//! The rest of the client never touches a socket. It reads messages out
//! of `network`'s queue and pushes messages into it, which is what makes
//! singleplayer -- the same server in the same process, on the loopback
//! interface -- indistinguishable from a remote one everywhere above
//! this line.

pub mod network;
pub mod remote_players;
// **What this device remembers about servers**, Bad Engine's since step
// 10a-ii (`bad_engine_net::trust`): it reads nothing of the game. Kept
// under its old name, so `net::trust::Keyring` is where it was.
pub use bad_engine_net::trust;

#[cfg(test)]
mod tests {
    /// **The keyring is its own file, never the settings or the server
    /// list**: those are the two a player pastes into a bug report or
    /// carries to another machine, and a password in either would travel
    /// with them. The file's name is the engine's now; which files are the
    /// game's to show is not, so the check stayed here.
    #[test]
    fn the_keyring_is_not_the_settings_file_or_the_server_list() {
        assert_ne!(super::trust::KEYRING_PATH, "client_settings.toml");
        assert_ne!(super::trust::KEYRING_PATH, "servers.toml");
    }
}
