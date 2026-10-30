//! The embedded-server path, which is what singleplayer runs on.
//!
//! These are end-to-end: a real listener, a real socket, a real
//! handshake. That is the point -- the interesting failures here are not
//! in any one function but in the seams between binding, spawning and
//! shutting down, and a unit test of `start` in isolation would not
//! notice any of them.

use std::time::Duration;

use primitive_server::settings::ServerSettings;
use primitive_server::RunOptions;
use primitive_shared::net::{read_message, write_message};
use primitive_shared::protocol::{ClientMessage, ServerMessage, PROTOCOL_VERSION};
use tokio::net::TcpStream;

/// A sealed connection: what every client speaks since protocol sixty.
type Sealed = primitive_shared::secure::SecureStream<tokio::net::TcpStream>;

/// Settings for a throwaway world: loopback, an OS-chosen port, and no
/// persistence, so the tests neither collide with each other nor leave
/// anything behind.
fn test_settings() -> ServerSettings {
    ServerSettings {
        bind_addr: "127.0.0.1:0".to_string(),
        server_name: "test".to_string(),
        world_dir: String::new(),
        plugin_dir: String::new(),
        stats_interval_secs: 0.0,
        ..Default::default()
    }
}

async fn handshake(address: &str) -> anyhow::Result<ServerMessage> {
    let (mut socket, _) = primitive_shared::secure::connect(address, &primitive_shared::secure::Login::named("tester"))
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let reply = tokio::time::timeout(
        Duration::from_secs(5),
        read_message::<_, ServerMessage>(&mut socket),
    )
    .await
    .map_err(|_| anyhow::anyhow!("timed out waiting for Welcome"))??;
    Ok(reply)
}

#[tokio::test]
async fn an_embedded_server_reports_the_port_it_actually_got() {
    // Singleplayer binds port 0 so two copies of the game can run side
    // by side. The client then has to be told which port that was --
    // without this it would have nothing to connect to.
    let server = primitive_server::start(test_settings(), RunOptions::embedded())
        .await
        .expect("should start");
    let address = server.address();
    assert!(address.ip().is_loopback(), "bound to {address}");
    assert_ne!(address.port(), 0, "the resolved port was not reported");
    server.stop().await;
}

#[tokio::test]
async fn two_embedded_servers_can_run_at_once() {
    // Two copies of the game on one machine. A hard-coded port would
    // make the second one fail to start.
    let first = primitive_server::start(test_settings(), RunOptions::embedded())
        .await
        .expect("first should start");
    let second = primitive_server::start(test_settings(), RunOptions::embedded())
        .await
        .expect("second should start");
    assert_ne!(first.address().port(), second.address().port());
    first.stop().await;
    second.stop().await;
}

#[tokio::test]
async fn a_client_can_complete_the_handshake_with_an_embedded_server() {
    let server = primitive_server::start(test_settings(), RunOptions::embedded())
        .await
        .expect("should start");
    let address = server.address().to_string();

    match handshake(&address).await.expect("handshake should succeed") {
        ServerMessage::Welcome {
            protocol_version,
            server_name,
            spawn,
            ..
        } => {
            assert_eq!(protocol_version, PROTOCOL_VERSION);
            assert_eq!(server_name, "test");
            assert!(spawn.1 > 0.0, "should spawn above the void, got {spawn:?}");
        }
        other => panic!("expected Welcome, got {other:?}"),
    }

    server.stop().await;
}

#[tokio::test]
async fn stopping_an_embedded_server_frees_its_port() {
    // The failure this guards against is a leaked accept loop: leaving
    // a world and starting a new one would then pile up servers for the
    // rest of the session.
    let server = primitive_server::start(test_settings(), RunOptions::embedded())
        .await
        .expect("should start");
    let address = server.address();
    server.stop().await;

    // Bind the very same port. This only succeeds if the listener is
    // really gone.
    let rebound = tokio::net::TcpListener::bind(address).await;
    assert!(rebound.is_ok(), "port {address} was still held after stop()");
}

#[tokio::test]
async fn an_embedded_server_refuses_a_client_speaking_another_protocol() {
    let server = primitive_server::start(test_settings(), RunOptions::embedded())
        .await
        .expect("should start");
    let address = server.address().to_string();

    let mut socket = TcpStream::connect(&address).await.expect("connect");
    write_message(
        &mut socket,
        &ClientMessage::Hello {
            protocol_version: PROTOCOL_VERSION + 100,
            username: "old client".to_string(),
        },
    )
    .await
    .expect("send");

    let reply = read_message::<_, ServerMessage>(&mut socket)
        .await
        .expect("read");
    assert!(
        matches!(reply, ServerMessage::Rejected(_)),
        "expected a rejection, got {reply:?}"
    );

    server.stop().await;
}

#[tokio::test]
async fn a_port_already_in_use_is_an_error_rather_than_a_panic() {
    // The client shows this on the failure screen, so it has to come
    // back as a `Result` from `start` -- not from a task nobody awaits.
    let occupier = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let taken = occupier.local_addr().expect("addr");

    let settings = ServerSettings {
        bind_addr: taken.to_string(),
        ..test_settings()
    };
    let result = primitive_server::start(settings, RunOptions::embedded()).await;
    assert!(result.is_err(), "binding a taken port should fail");
    let message = result.err().map(|e| e.to_string()).unwrap_or_default();
    assert!(
        message.contains(&taken.to_string()),
        "the error should name the address: {message}"
    );
}

#[cfg(feature = "plugins")]
#[tokio::test]
async fn an_embedded_server_loads_no_plugins_even_when_some_are_there() {
    // Singleplayer builds the client without the scripting engine at
    // all. This is the runtime half of the same guarantee: pointed at a
    // directory full of plugins, an embedded server ignores it, while a
    // standalone one does not.
    let plugin_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root")
        .join("plugins");
    assert!(plugin_dir.is_dir(), "the repo's plugins/ folder should exist");

    let settings = || ServerSettings {
        plugin_dir: plugin_dir.display().to_string(),
        ..test_settings()
    };

    let embedded = primitive_server::start(settings(), RunOptions::embedded())
        .await
        .expect("should start");
    assert_eq!(embedded.plugin_count(), 0, "singleplayer must run no plugins");
    embedded.stop().await;

    let hosted = primitive_server::start(
        settings(),
        RunOptions {
            console: false,
            logging: false,
            ..RunOptions::standalone()
        },
    )
    .await
    .expect("should start");
    assert!(
        hosted.plugin_count() > 0,
        "a hosted server should still load the same directory"
    );
    hosted.stop().await;
}

/// Reads server messages until one is a chat line, or gives up.
///
/// The join sequence pushes health, inventory and chunks before anything
/// anyone typed, and their number depends on the view distance -- so a
/// test that wants to see a reply has to skip whatever is in front of it
/// rather than count on a fixed position in the stream.
async fn next_chat(socket: &mut Sealed) -> String {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let message = tokio::time::timeout_at(
            deadline,
            read_message::<_, ServerMessage>(socket),
        )
        .await
        .expect("timed out waiting for a chat line")
        .expect("read failed");
        if let ServerMessage::Chat { text, .. } = message {
            return text;
        }
    }
}

#[tokio::test]
async fn a_player_made_an_operator_has_the_rights_on_their_next_line() {
    // The seam `/op` exists for: permission is looked up per command
    // from the profile store, so this must work without the player
    // reconnecting. A unit test of the parser cannot see any of it --
    // the interesting part is the connection asking the profiles who
    // this is, on a real socket, while the player is standing there.
    //
    // **Explicitly not a local world.** This test is about a *shared*
    // server -- the only kind where `/op` means anything -- and it used
    // `embedded()` because that was simply the quiet option set. Since
    // a local world makes its only player an operator by construction
    // (see `RunOptions::local_operator`), that shortcut would skip the
    // whole lookup this test exists to exercise, and the refusal below
    // would never come.
    let options = RunOptions {
        local_operator: false,
        ..RunOptions::embedded()
    };
    let server = primitive_server::start(test_settings(), options)
        .await
        .expect("should start");
    let address = server.address().to_string();

    // **Signed in, not merely named** (`crate::profile_says_operator`): an
    // operator's rights count only for a session that came in by a password
    // or a device key, and `/op` refuses a name with no password -- whoever
    // typed a name was never proof of who it is. So the player has a
    // password, and this device the key that password earned it, which is
    // how a returning player walks in. What this test is about -- the rights
    // arriving on the very next line, with no reconnect -- is unchanged.
    let credentials = server.credentials();
    credentials.set_password("tester", "a long enough password").expect("password");
    let key = credentials.issue_device_key("tester");
    let login = primitive_shared::secure::Login {
        username: "tester".into(),
        server_password: String::new(),
        device_key: key,
        mods: Vec::new(),
    };
    let (mut socket, _) = primitive_shared::secure::connect(&address, &login).await.expect("connect");

    // A plain player is refused an operator command.
    write_message(&mut socket, &ClientMessage::Chat("/say hello".to_string()))
        .await
        .expect("chat");
    let refusal = next_chat(&mut socket).await;
    assert!(
        refusal.contains("operator-only"),
        "a plain player was allowed /say: {refusal}"
    );

    // The console promotes them, and says so to both parties.
    let replies = server.console_command("/op tester");
    assert_eq!(replies, vec!["tester is now an operator".to_string()]);
    let told = next_chat(&mut socket).await;
    assert_eq!(told, "you are now an operator");

    // Saying it twice is not the same as doing it twice.
    assert_eq!(
        server.console_command("/op tester"),
        vec!["tester is already an operator".to_string()]
    );

    // No reconnect, no relog: the very next line goes through.
    write_message(&mut socket, &ClientMessage::Chat("/say hello".to_string()))
        .await
        .expect("chat");
    let broadcast = next_chat(&mut socket).await;
    assert_eq!(broadcast, "hello", "the promotion did not take effect");
    // The caller hears their own command's answer as well as the
    // broadcast it caused; both arrive, and this one has to be taken off
    // the wire before the next thing can be read.
    assert_eq!(next_chat(&mut socket).await, "broadcast: hello");

    // ...and taking it away is just as immediate.
    assert_eq!(
        server.console_command("/deop tester"),
        vec!["tester is no longer an operator".to_string()]
    );
    let told = next_chat(&mut socket).await;
    assert_eq!(told, "you are no longer an operator");
    write_message(&mut socket, &ClientMessage::Chat("/say hello".to_string()))
        .await
        .expect("chat");
    let refusal = next_chat(&mut socket).await;
    assert!(
        refusal.contains("operator-only"),
        "a demoted player kept their rights: {refusal}"
    );

    server.stop().await;
}

/// The only player in a local world is an operator, without asking.
///
/// The other half of the test above, and the reason it exists is that
/// the two are one decision seen from two sides. A shared server makes
/// nobody an operator until somebody says so; a world running inside
/// the game client makes its only player one immediately, because there
/// is nobody else and no `/op` to type -- and because without it every
/// mod that sensibly defaults to operator-only would refuse the only
/// person there is, in the world that was just made able to load mods.
///
/// Over a real socket rather than by reading the flag: what has to hold
/// is that the *command path* honours it, which is a different question
/// from what `RunOptions` says.
#[tokio::test]
async fn the_only_player_in_a_local_world_needs_no_one_to_op_them() {
    let server = primitive_server::start(test_settings(), RunOptions::embedded())
        .await
        .expect("should start");
    let address = server.address().to_string();

    let (mut socket, _) = primitive_shared::secure::connect(&address, &primitive_shared::secure::Login::named("tester"))
        .await
        .expect("connect");

    write_message(&mut socket, &ClientMessage::Chat("/say hello".to_string()))
        .await
        .expect("chat");
    let answer = next_chat(&mut socket).await;
    assert_eq!(
        answer, "hello",
        "the only player in their own world was refused an operator command"
    );

    server.stop().await;
}

#[tokio::test]
async fn opping_a_name_nobody_has_played_under_is_refused() {
    // `Uuid::of_name` answers for every string, so an unchecked `/op`
    // would happily file a promotion under a typo -- and leave it there
    // for whoever guesses the misspelling.
    let server = primitive_server::start(test_settings(), RunOptions::embedded())
        .await
        .expect("should start");
    let replies = server.console_command("/op nobody");
    assert_eq!(
        replies,
        vec!["no player called 'nobody' has ever played here".to_string()]
    );
    server.stop().await;
}
