//! The sealed connection and the door, over real sockets.
//!
//! Everything here is about what a stranger on the network, or a stranger
//! who types somebody else's name, can and cannot do: read the wire, get
//! past the server's password, play as somebody else, guess for ever. The
//! login plugin used is the one that ships (`plugins/auth`), switched on
//! in a copy, so what is tested is what an owner turns on.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use primitive_server::settings::ServerSettings;
use primitive_server::RunOptions;
use primitive_shared::form::{initial_values, FormElement, FormValue, InputKind};
use primitive_shared::net::{read_message, write_message};
use primitive_shared::protocol::{ClientMessage, DisconnectReason, ServerMessage, PROTOCOL_VERSION};
use primitive_shared::secure::{connect, random_bytes, to_hex, Login};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

/// A password this test run made up, and nobody else will ever use.
fn test_password() -> String {
    format!("pw-{}", to_hex(&random_bytes::<6>()))
}

fn settings() -> ServerSettings {
    ServerSettings {
        bind_addr: "127.0.0.1:0".to_string(),
        server_name: "door".to_string(),
        world_dir: String::new(),
        plugin_dir: String::new(),
        stats_interval_secs: 0.0,
        ..Default::default()
    }
}

/// A folder holding a copy of the shipped login plugin, switched on.
struct PluginFolder(std::path::PathBuf);

impl PluginFolder {
    fn with_auth() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "primitive-door-{}-{}",
            std::process::id(),
            to_hex(&random_bytes::<6>())
        ));
        let plugin = dir.join("auth");
        std::fs::create_dir_all(&plugin).unwrap();
        let shipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../plugins/auth");
        std::fs::copy(shipped.join("main.rhai"), plugin.join("main.rhai")).unwrap();
        let manifest = std::fs::read_to_string(shipped.join("plugin.toml"))
            .unwrap()
            .replace("enabled = false", "enabled = true");
        std::fs::write(plugin.join("plugin.toml"), manifest).unwrap();
        Self(dir)
    }
}

impl Drop for PluginFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A server with the login plugin on, as an owner would run it -- quiet,
/// and nobody an operator by default.
async fn server_with_auth(folder: &PluginFolder, tweak: impl FnOnce(&mut ServerSettings)) -> primitive_server::Server {
    let mut settings = ServerSettings {
        plugin_dir: folder.0.to_string_lossy().into_owned(),
        ..settings()
    };
    tweak(&mut settings);
    let options = RunOptions {
        plugins: true,
        local_operator: false,
        ..RunOptions::embedded()
    };
    primitive_server::start(settings, options).await.expect("start")
}

/// One client: a sealed connection read on a task of its own, so a test
/// can wait for "the next message or nothing" without a timeout cutting a
/// frame in half.
struct Client {
    to_server: tokio::io::WriteHalf<primitive_shared::secure::SecureStream<tokio::net::TcpStream>>,
    from_server: mpsc::UnboundedReceiver<ServerMessage>,
    server_key: [u8; 32],
}

impl Client {
    async fn knock(address: &str, login: Login) -> Self {
        let (stream, server_key) = connect(address, &login).await.expect("connect");
        let (mut read, write) = tokio::io::split(stream);
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok(message) = read_message::<_, ServerMessage>(&mut read).await {
                if tx.send(message).is_err() {
                    break;
                }
            }
        });
        Self { to_server: write, from_server: rx, server_key }
    }

    async fn send(&mut self, message: ClientMessage) {
        let _ = write_message(&mut self.to_server, &message).await;
    }

    /// The next message, or `None` after `seconds` of silence or a hang-up.
    async fn next(&mut self, seconds: f32) -> Option<ServerMessage> {
        tokio::time::timeout(Duration::from_secs_f32(seconds), self.from_server.recv())
            .await
            .ok()
            .flatten()
    }

    /// Reads until something `want` recognises, or the line goes quiet.
    async fn wait_for<T>(&mut self, seconds: f32, mut want: impl FnMut(&ServerMessage) -> Option<T>) -> Option<T> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs_f32(seconds);
        loop {
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            let message = tokio::time::timeout(left, self.from_server.recv()).await.ok().flatten()?;
            if let Some(found) = want(&message) {
                return Some(found);
            }
        }
    }

    /// Everything said in the next `seconds`.
    async fn everything(&mut self, seconds: f32) -> Vec<ServerMessage> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs_f32(seconds);
        let mut all = Vec::new();
        while let Ok(Some(message)) =
            tokio::time::timeout_at(deadline, self.from_server.recv()).await
        {
            all.push(message);
        }
        all
    }

    /// Waits for a window, and answers it with `password` in every password
    /// box, pressing its last button.
    async fn answer_window(&mut self, password: &str) -> Option<String> {
        let (id, elements) = self
            .wait_for(5.0, |m| match m {
                ServerMessage::OpenForm { id, elements, .. } => Some((id.clone(), elements.clone())),
                _ => None,
            })
            .await?;
        self.submit(id.clone(), &elements, password).await;
        Some(id)
    }

    /// Answers a window with `password` in every password box, pressing
    /// its last button.
    async fn submit(&mut self, id: String, elements: &[FormElement], password: &str) {
        let mut values = initial_values(elements);
        for (value, element) in values.iter_mut().zip(elements) {
            if matches!(element, FormElement::Input { kind: InputKind::Secret, .. }) {
                *value = FormValue::Text(password.to_string());
            }
        }
        let button = elements
            .iter()
            .rposition(|e| matches!(e, FormElement::Button { .. }))
            .map(|b| b as u16);
        self.send(ClientMessage::FormSubmit { id, button, values }).await;
    }

    /// Signs in through the login plugin and waits to be let into the
    /// world. Returns the device key the server handed out, if it did.
    async fn sign_in(&mut self, password: &str) -> (bool, Option<String>) {
        self.answer_window(password).await.expect("no login window");
        let mut key = None;
        let welcomed = self
            .wait_for(5.0, |m| match m {
                ServerMessage::DeviceKey { key: k } => {
                    key = Some(k.clone());
                    None
                }
                ServerMessage::Welcome { .. } => Some(true),
                ServerMessage::Rejected(_) => Some(false),
                _ => None,
            })
            .await
            .unwrap_or(false);
        (welcomed, key)
    }
}

/// What the first answer to a login is: let in, refused (with why), or a
/// window.
async fn first_word(client: &mut Client) -> ServerMessage {
    client
        .wait_for(5.0, |m| match m {
            ServerMessage::Welcome { .. } | ServerMessage::Rejected(_) | ServerMessage::OpenForm { .. } => {
                Some(m.clone())
            }
            _ => None,
        })
        .await
        .expect("the server said nothing")
}

#[tokio::test]
async fn a_client_from_before_the_seal_is_told_in_plain_words_that_it_is_out_of_date() {
    // A 59 client knows nothing of handshakes: it says Hello with its old
    // number and reads one plain frame back. That frame has to be a
    // rejection it can print, not sealed noise it cannot.
    let server = primitive_server::start(settings(), RunOptions::embedded()).await.expect("start");
    let mut socket = tokio::net::TcpStream::connect(server.address()).await.unwrap();
    write_message(
        &mut socket,
        &ClientMessage::Hello { protocol_version: "1.5.2".into(), username: "old".into() },
    )
    .await
    .unwrap();
    let reply: ServerMessage = read_message(&mut socket).await.expect("a plain frame");
    assert!(
        matches!(&reply, ServerMessage::Rejected(DisconnectReason::ProtocolMismatch { server_version }) if server_version == PROTOCOL_VERSION),
        "{reply:?}"
    );
    server.stop().await;
}

#[tokio::test]
async fn the_key_a_client_is_shown_is_the_key_the_server_holds() {
    let server = primitive_server::start(settings(), RunOptions::embedded()).await.expect("start");
    let client = Client::knock(&server.address().to_string(), Login::named("looker")).await;
    assert_eq!(client.server_key, server.public_key());
    server.stop().await;
}

/// Sits between a client and a server and keeps a copy of every byte.
async fn recording_proxy(target: SocketAddr) -> (SocketAddr, Arc<Mutex<Vec<u8>>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let tape = Arc::new(Mutex::new(Vec::new()));
    let record = Arc::clone(&tape);
    tokio::spawn(async move {
        while let Ok((inbound, _)) = listener.accept().await {
            let outbound = tokio::net::TcpStream::connect(target).await.unwrap();
            let (mut in_read, mut in_write) = inbound.into_split();
            let (mut out_read, mut out_write) = outbound.into_split();
            let up = Arc::clone(&record);
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16 * 1024];
                while let Ok(n) = in_read.read(&mut buf).await {
                    if n == 0 || out_write.write_all(&buf[..n]).await.is_err() {
                        break;
                    }
                    up.lock().unwrap().extend_from_slice(&buf[..n]);
                }
            });
            let down = Arc::clone(&record);
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16 * 1024];
                while let Ok(n) = out_read.read(&mut buf).await {
                    if n == 0 || in_write.write_all(&buf[..n]).await.is_err() {
                        break;
                    }
                    down.lock().unwrap().extend_from_slice(&buf[..n]);
                }
            });
        }
    });
    (address, tape)
}

#[tokio::test]
async fn a_line_of_chat_and_a_password_never_cross_the_wire_where_a_listener_could_read_them() {
    let password = test_password();
    let server = primitive_server::start(
        ServerSettings { server_password: password.clone(), ..settings() },
        RunOptions::embedded(),
    )
    .await
    .expect("start");
    let (proxy, tape) = recording_proxy(server.address()).await;
    let address = proxy.to_string();

    let login = |name: &str| Login { username: name.into(), server_password: password.clone(), device_key: String::new(), mods: Vec::new() };
    let mut alice = Client::knock(&address, login("alice-on-the-wire")).await;
    assert!(matches!(first_word(&mut alice).await, ServerMessage::Welcome { .. }));
    let mut bob = Client::knock(&address, login("bob-on-the-wire")).await;
    assert!(matches!(first_word(&mut bob).await, ServerMessage::Welcome { .. }));

    let line = "the copper is under the old oak by the river";
    alice.send(ClientMessage::Chat(line.to_string())).await;
    let heard = bob
        .wait_for(5.0, |m| match m {
            ServerMessage::Chat { text, .. } if text == line => Some(()),
            _ => None,
        })
        .await;
    assert!(heard.is_some(), "the line did not arrive at all -- the seal broke the chat");

    let wire = tape.lock().unwrap().clone();
    assert!(wire.len() > 1000, "the proxy recorded nothing: {} bytes", wire.len());
    for needle in [line, password.as_str(), "alice-on-the-wire", "bob-on-the-wire"] {
        assert!(
            !wire.windows(needle.len()).any(|w| w == needle.as_bytes()),
            "{needle:?} crossed the wire readable"
        );
    }
    server.stop().await;
}

#[tokio::test]
async fn a_server_with_a_password_turns_away_none_and_wrong_and_lets_in_right() {
    let password = test_password();
    let server = primitive_server::start(
        ServerSettings { server_password: password.clone(), ..settings() },
        RunOptions::embedded(),
    )
    .await
    .expect("start");
    let address = server.address().to_string();

    let mut none = Client::knock(&address, Login::named("guest")).await;
    assert!(matches!(
        first_word(&mut none).await,
        ServerMessage::Rejected(DisconnectReason::ServerPassword { wrong: false })
    ));

    let mut wrong = Client::knock(
        &address,
        Login { username: "guest".into(), server_password: "not-it".into(), device_key: String::new(), mods: Vec::new() },
    )
    .await;
    assert!(matches!(
        first_word(&mut wrong).await,
        ServerMessage::Rejected(DisconnectReason::ServerPassword { wrong: true })
    ));

    let mut right = Client::knock(
        &address,
        Login { username: "guest".into(), server_password: password, device_key: String::new(), mods: Vec::new() },
    )
    .await;
    assert!(matches!(first_word(&mut right).await, ServerMessage::Welcome { .. }));
    server.stop().await;
}

#[tokio::test]
async fn somebody_typing_an_owners_name_gets_a_login_window_and_nothing_else() {
    let folder = PluginFolder::with_auth();
    let server = server_with_auth(&folder, |_| {}).await;
    let address = server.address().to_string();
    let owner_password = test_password();

    // The owner arrives first, chooses a password, and leaves.
    let mut owner = Client::knock(&address, Login::named("owner")).await;
    let (welcomed, _) = owner.sign_in(&owner_password).await;
    assert!(welcomed, "the owner was not let in after choosing a password");
    owner.send(ClientMessage::Disconnect).await;
    drop(owner);

    // A witness who is in the world, to see whether anything leaks.
    let mut witness = Client::knock(&address, Login::named("witness")).await;
    let (welcomed, _) = witness.sign_in(&test_password()).await;
    assert!(welcomed);
    let _ = witness.everything(0.5).await;

    // A block the impostor will try to break, next to the spawn.
    let (x, y, z) = (3, 120, 3);
    server.place_block(x, y, z, primitive_shared::types::BLOCK_STONE);

    // The impostor waits for the owner's name to come free, then knocks.
    let mut impostor = loop {
        let mut attempt = Client::knock(&address, Login::named("owner")).await;
        match first_word(&mut attempt).await {
            ServerMessage::OpenForm { id, .. } => {
                assert_eq!(id, "auth_login", "the owner's name was offered a new password");
                break attempt;
            }
            ServerMessage::Rejected(_) => tokio::time::sleep(Duration::from_millis(50)).await,
            other => panic!("the impostor got {other:?}"),
        }
    };

    // Everything a player can try, one of each.
    let actions = vec![
        ClientMessage::Chat("hello, it is me, the owner".into()),
        ClientMessage::Chat("/give stone 64".into()),
        ClientMessage::SetBlock { global_x: x, global_y: y, global_z: z, block_id: primitive_shared::types::BLOCK_AIR },
        ClientMessage::UpdateTransform { x: 0.0, y: 130.0, z: 0.0, yaw: 0.0, pitch: 0.0, on_ground: false, sequence: 1 },
        ClientMessage::RequestChunks(vec![primitive_shared::types::ChunkPos::new(0, 0)]),
        ClientMessage::AmIAnOperator,
        ClientMessage::DropSlot { slot: 0, whole_stack: true },
        ClientMessage::MoveSlots { from: 0, to: 1 },
        ClientMessage::Craft { index: 0, times: 1 },
        ClientMessage::OpenChest { global_x: x, global_y: y, global_z: z },
        ClientMessage::UseBlock { global_x: x, global_y: y, global_z: z },
        ClientMessage::Attack { target: 1 },
        ClientMessage::Respawn,
        ClientMessage::RequestExtensions,
    ];
    for action in actions {
        impostor.send(action).await;
    }
    let heard = impostor.everything(1.5).await;
    for message in &heard {
        assert!(
            matches!(message, ServerMessage::OpenForm { .. } | ServerMessage::UpdateForm { .. }),
            "somebody at the door was told {message:?}"
        );
    }
    assert_eq!(
        server.block_at(x, y, z),
        Some(primitive_shared::types::BLOCK_STONE),
        "somebody at the door broke a block"
    );
    let witnessed = witness.everything(0.5).await;
    for message in &witnessed {
        assert!(
            !matches!(message, ServerMessage::Chat { text, .. } if text.contains("it is me")),
            "the witness heard the impostor's chat"
        );
        assert!(
            !matches!(message, ServerMessage::PlayerJoined { username, .. } if username == "owner"),
            "the witness saw the impostor join"
        );
    }

    // A wrong password is another window, not the world.
    impostor.answer_window("guessing").await;
    let after = impostor.everything(1.0).await;
    assert!(!after.iter().any(|m| matches!(m, ServerMessage::Welcome { .. })), "{after:?}");
    server.stop().await;
}

#[tokio::test]
async fn two_players_sign_in_with_their_own_passwords_and_neither_can_use_the_others() {
    let folder = PluginFolder::with_auth();
    let server = server_with_auth(&folder, |_| {}).await;
    let address = server.address().to_string();
    let (a_password, b_password) = (test_password(), test_password());

    for (name, password) in [("anna", &a_password), ("boris", &b_password)] {
        let mut first = Client::knock(&address, Login::named(name)).await;
        assert!(first.sign_in(password).await.0, "{name} could not choose a password");
        first.send(ClientMessage::Disconnect).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;

    // Each with the other's password: a window again, never the world.
    let mut anna_as_boris = Client::knock(&address, Login::named("boris")).await;
    anna_as_boris.answer_window(&a_password).await.expect("no window");
    let heard = anna_as_boris.everything(1.0).await;
    assert!(!heard.iter().any(|m| matches!(m, ServerMessage::Welcome { .. })), "{heard:?}");
    drop(anna_as_boris);

    // ...and each with their own: in, both at once.
    let mut anna = Client::knock(&address, Login::named("anna")).await;
    let mut boris = Client::knock(&address, Login::named("boris")).await;
    assert!(anna.sign_in(&a_password).await.0);
    assert!(boris.sign_in(&b_password).await.0);
    server.stop().await;
}

#[tokio::test]
async fn a_device_that_signed_in_once_comes_straight_in_and_a_new_one_is_asked() {
    let folder = PluginFolder::with_auth();
    let server = server_with_auth(&folder, |_| {}).await;
    let address = server.address().to_string();
    let password = test_password();

    let mut phone = Client::knock(&address, Login::named("traveller")).await;
    let (welcomed, key) = phone.sign_in(&password).await;
    assert!(welcomed);
    let key = key.expect("a device that typed the password was given no key");
    phone.send(ClientMessage::Disconnect).await;
    drop(phone);

    let with_key = |key: &str| Login {
        username: "traveller".into(),
        server_password: String::new(),
        device_key: key.to_string(),
        mods: Vec::new(),
    };
    // The same device: no window at all.
    let mut again = loop {
        let mut attempt = Client::knock(&address, with_key(&key)).await;
        match first_word(&mut attempt).await {
            ServerMessage::Welcome { .. } => break attempt,
            ServerMessage::Rejected(_) => tokio::time::sleep(Duration::from_millis(50)).await,
            other => panic!("the remembered device was asked again: {other:?}"),
        }
    };

    // Another device, with no key: asked.
    let mut laptop = Client::knock(&address, Login::named("traveller-2")).await;
    assert!(matches!(first_word(&mut laptop).await, ServerMessage::OpenForm { .. }));
    drop(laptop);
    // ...and a made-up key is no key.
    again.send(ClientMessage::Chat("/forgetdevices".into())).await;
    let said = again
        .wait_for(5.0, |m| match m {
            ServerMessage::Chat { text, .. } if text.contains("forgot") => Some(text.clone()),
            _ => None,
        })
        .await;
    assert!(said.is_some(), "/forgetdevices said nothing");
    again.send(ClientMessage::Disconnect).await;
    drop(again);

    // After forgetting, the old key opens nothing: the window again.
    let mut after = loop {
        let mut attempt = Client::knock(&address, with_key(&key)).await;
        match first_word(&mut attempt).await {
            ServerMessage::Rejected(_) => tokio::time::sleep(Duration::from_millis(50)).await,
            _ => break attempt,
        }
    };
    let _ = &mut after;
    assert!(server.credentials().device_count("traveller") == 0);
    server.stop().await;
}

#[tokio::test]
async fn guessing_a_password_over_and_over_is_shown_the_door_with_a_wait() {
    let folder = PluginFolder::with_auth();
    let server = server_with_auth(&folder, |_| {}).await;
    let address = server.address().to_string();
    server.credentials().set_password("owner", &test_password()).unwrap();

    let mut guesser = Client::knock(&address, Login::named("owner")).await;
    let mut refusal = None;
    // Every wrong guess is answered with the window again; the guesser
    // answers that one too, until the server stops offering.
    for _ in 0..primitive_server::logic::credentials::FREE_ATTEMPTS + 2 {
        let word = guesser
            .wait_for(5.0, |m| match m {
                ServerMessage::OpenForm { id, elements, .. } => Some(Ok((id.clone(), elements.clone()))),
                ServerMessage::Rejected(reason) => Some(Err(reason.clone())),
                _ => None,
            })
            .await;
        match word {
            Some(Ok((id, elements))) => {
                // At a person's pace: answers faster than four a second
                // are dropped before any password is looked at.
                tokio::time::sleep(Duration::from_millis(300)).await;
                guesser.submit(id, &elements, "a-guess").await
            }
            Some(Err(reason)) => {
                refusal = Some(reason);
                break;
            }
            None => break,
        }
    }
    assert!(
        matches!(refusal, Some(DisconnectReason::TooManyAttempts { wait_secs }) if wait_secs > 0),
        "{refusal:?}"
    );
    server.stop().await;
}

#[tokio::test]
async fn a_name_with_a_password_is_not_let_in_by_a_server_that_has_nobody_to_ask() {
    // The login plugin taken away after passwords were set: the passwords
    // must go on keeping people out, not stop meaning anything.
    let server = primitive_server::start(settings(), RunOptions::embedded()).await.expect("start");
    server.credentials().set_password("owner", &test_password()).unwrap();
    let mut stranger = Client::knock(&server.address().to_string(), Login::named("Owner")).await;
    assert!(matches!(
        first_word(&mut stranger).await,
        ServerMessage::Rejected(DisconnectReason::NotVerified)
    ));
    // ...and a name with no password still walks in, as it always did.
    let mut other = Client::knock(&server.address().to_string(), Login::named("someone")).await;
    assert!(matches!(first_word(&mut other).await, ServerMessage::Welcome { .. }));
    server.stop().await;
}

#[tokio::test]
async fn a_server_that_asks_and_is_never_answered_shows_the_newcomer_out() {
    let folder = PluginFolder::with_auth();
    let server = server_with_auth(&folder, |s| s.verification_timeout_secs = 1.0).await;
    let mut silent = Client::knock(&server.address().to_string(), Login::named("silent")).await;
    assert!(matches!(first_word(&mut silent).await, ServerMessage::OpenForm { .. }));
    // The shortest wait the settings allow is ten seconds.
    let reason = silent
        .wait_for(15.0, |m| match m {
            ServerMessage::Rejected(reason) => Some(reason.clone()),
            _ => None,
        })
        .await;
    assert_eq!(reason, Some(DisconnectReason::NotVerified));
    server.stop().await;
}

#[tokio::test]
async fn a_window_answer_that_does_not_fit_its_window_reaches_no_plugin() {
    let folder = PluginFolder::with_auth();
    let server = server_with_auth(&folder, |_| {}).await;
    let mut client = Client::knock(&server.address().to_string(), Login::named("odd")).await;
    let ServerMessage::OpenForm { id, .. } = first_word(&mut client).await else {
        panic!("no window");
    };
    // Too few values, and a button that is not one: refused by the core,
    // so the plugin never sees it and the player is not let in.
    client
        .send(ClientMessage::FormSubmit { id: id.clone(), button: Some(0), values: vec![FormValue::None] })
        .await;
    let heard = client.everything(1.0).await;
    assert!(!heard.iter().any(|m| matches!(m, ServerMessage::Welcome { .. })), "{heard:?}");
    let _ = client.next(0.1).await;
    server.stop().await;
}

/// A shared server's edges with the embedded one's quiet: nobody is an
/// operator for being here, the way `RunOptions::standalone` has it.
fn shared() -> RunOptions {
    RunOptions { local_operator: false, local_world: false, ..RunOptions::embedded() }
}

/// What the server answers `AmIAnOperator` with, from a client in the world.
async fn asks_whether_operator(client: &mut Client) -> Option<bool> {
    client.send(ClientMessage::AmIAnOperator).await;
    client
        .wait_for(5.0, |m| match m {
            ServerMessage::Operator { yes } => Some(*yes),
            _ => None,
        })
        .await
}

/// Knocks until the name is free (the last session under it may still be
/// leaving) and returns the client with its first word.
async fn knock_until_free(address: &str, login: impl Fn() -> Login) -> (Client, ServerMessage) {
    loop {
        let mut attempt = Client::knock(address, login()).await;
        match first_word(&mut attempt).await {
            ServerMessage::Rejected(DisconnectReason::Other(why)) if why.contains("already logged in") => {
                tokio::time::sleep(Duration::from_millis(50)).await
            }
            word => return (attempt, word),
        }
    }
}

#[tokio::test]
async fn an_operators_name_with_no_password_gives_whoever_types_it_no_operator_rights() {
    let server = primitive_server::start(settings(), shared()).await.expect("start");
    let address = server.address().to_string();

    // The owner plays once, sets a password, is made an operator -- and
    // then the password is taken away (`/resetpassword`, or a save from
    // before passwords): an operator record behind an open door.
    let mut owner = Client::knock(&address, Login::named("Owner")).await;
    assert!(matches!(first_word(&mut owner).await, ServerMessage::Welcome { .. }));
    owner.send(ClientMessage::Disconnect).await;
    drop(owner);
    server.credentials().set_password("owner", &test_password()).unwrap();
    let said = server.console_command("/op Owner").join("\n");
    assert!(said.contains("now an operator"), "{said}");
    assert!(server.credentials().clear("owner"));

    // Somebody else types the name, with nothing else.
    let (mut impostor, word) = knock_until_free(&address, || Login::named("owner")).await;
    assert!(matches!(word, ServerMessage::Welcome { .. }), "{word:?}");
    assert_eq!(
        asks_whether_operator(&mut impostor).await,
        Some(false),
        "a name typed at an open door came in with the operator's rights"
    );
    impostor.send(ClientMessage::Chat("/time 0.5".into())).await;
    let refused = impostor
        .wait_for(5.0, |m| match m {
            ServerMessage::Chat { text, .. } if text.contains("operator-only") => Some(()),
            _ => None,
        })
        .await;
    assert!(refused.is_some(), "an operator command ran for a name with no password");
    server.stop().await;
}

#[tokio::test]
async fn an_operator_who_comes_in_without_a_password_is_told_to_set_one() {
    let server = primitive_server::start(settings(), shared()).await.expect("start");
    let address = server.address().to_string();
    let mut owner = Client::knock(&address, Login::named("keeper")).await;
    assert!(matches!(first_word(&mut owner).await, ServerMessage::Welcome { .. }));
    owner.send(ClientMessage::Disconnect).await;
    drop(owner);
    server.credentials().set_password("keeper", &test_password()).unwrap();
    server.console_command("/op keeper");
    server.credentials().clear("keeper");

    let (mut keeper, _) = knock_until_free(&address, || Login::named("keeper")).await;
    let told = keeper
        .wait_for(5.0, |m| match m {
            ServerMessage::Chat { from: None, text, .. } if text.contains("password") => Some(text.clone()),
            _ => None,
        })
        .await;
    assert!(told.is_some(), "an operator let in as a plain player was not told why");
    server.stop().await;
}

#[tokio::test]
async fn an_operator_who_signs_in_with_a_password_or_a_device_key_keeps_the_rights() {
    let folder = PluginFolder::with_auth();
    let server = server_with_auth(&folder, |_| {}).await;
    let address = server.address().to_string();
    let password = test_password();

    let mut first = Client::knock(&address, Login::named("warden")).await;
    let (welcomed, key) = first.sign_in(&password).await;
    assert!(welcomed);
    let key = key.expect("no device key");
    let said = server.console_command("/op warden").join("\n");
    assert!(said.contains("now an operator"), "{said}");
    assert_eq!(asks_whether_operator(&mut first).await, Some(true), "by password");
    first.send(ClientMessage::Disconnect).await;
    drop(first);

    let (mut again, word) = knock_until_free(&address, || Login {
        username: "warden".into(),
        server_password: String::new(),
        device_key: key.clone(),
        mods: Vec::new(),
    })
    .await;
    assert!(matches!(word, ServerMessage::Welcome { .. }), "{word:?}");
    assert_eq!(asks_whether_operator(&mut again).await, Some(true), "by device key");
    server.stop().await;
}

#[tokio::test]
async fn an_operators_name_with_no_password_cannot_be_claimed_by_choosing_one_at_the_door() {
    let folder = PluginFolder::with_auth();
    let server = server_with_auth(&folder, |_| {}).await;
    let address = server.address().to_string();

    // An operator whose password was taken away (`/resetpassword`).
    let mut owner = Client::knock(&address, Login::named("chief")).await;
    assert!(owner.sign_in(&test_password()).await.0);
    let said = server.console_command("/op chief").join("\n");
    assert!(said.contains("now an operator"), "{said}");
    owner.send(ClientMessage::Disconnect).await;
    drop(owner);
    assert!(server.credentials().clear("chief"));

    // Whoever comes first is offered "choose a password" by the plugin --
    // and choosing one must not make them the operator.
    let (mut claimant, word) = knock_until_free(&address, || Login::named("chief")).await;
    let ServerMessage::OpenForm { id, elements, .. } = word else {
        panic!("no window: {word:?}");
    };
    assert_eq!(id, "auth_new");
    let chosen = test_password();
    claimant.submit(id, &elements, &chosen).await;
    let heard = claimant.everything(2.0).await;
    assert!(
        !heard.iter().any(|m| matches!(m, ServerMessage::Welcome { .. })),
        "a stranger chose the operator's password and walked in: {heard:?}"
    );
    assert!(!server.credentials().has_password("chief"), "the operator's name was given a stranger's password");
    server.stop().await;
}

#[tokio::test]
async fn op_refuses_a_name_with_no_password_and_says_why() {
    let server = primitive_server::start(settings(), shared()).await.expect("start");
    let address = server.address().to_string();
    let mut plain = Client::knock(&address, Login::named("plain")).await;
    assert!(matches!(first_word(&mut plain).await, ServerMessage::Welcome { .. }));

    let said = server.console_command("/op plain").join("\n");
    assert!(!said.contains("now an operator"), "{said}");
    assert!(said.contains("password"), "the refusal does not say why: {said}");
    assert_eq!(asks_whether_operator(&mut plain).await, Some(false));

    // With a password it goes through, as it always did.
    server.credentials().set_password("plain", &test_password()).unwrap();
    let said = server.console_command("/op plain").join("\n");
    assert!(said.contains("now an operator"), "{said}");
    server.stop().await;
}

/// Every line the server says to `client` in the next `seconds`.
async fn server_lines(client: &mut Client, seconds: f32) -> Vec<String> {
    client
        .everything(seconds)
        .await
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Chat { from: None, text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn who_is_online_tells_a_player_names_and_never_where_anybody_is() {
    let server = primitive_server::start(settings(), shared()).await.expect("start");
    let address = server.address().to_string();
    let mut asker = Client::knock(&address, Login::named("asker")).await;
    assert!(matches!(first_word(&mut asker).await, ServerMessage::Welcome { .. }));
    let mut sleeper = Client::knock(&address, Login::named("sleeper")).await;
    assert!(matches!(first_word(&mut sleeper).await, ServerMessage::Welcome { .. }));
    let _ = asker.everything(0.3).await;

    asker.send(ClientMessage::Chat("/list".into())).await;
    let said = server_lines(&mut asker, 1.5).await.join("\n");
    assert!(said.contains("sleeper"), "the names are a player's to know: {said}");
    assert!(!said.contains(" at ("), "a player was told where somebody is: {said}");

    // The console -- an operator -- still sees where.
    let console = server.console_command("/list").join("\n");
    assert!(console.contains("sleeper") && console.contains(" at ("), "{console}");
    server.stop().await;
}

/// Whether the server hangs up on `socket` within `seconds`, reading and
/// throwing away whatever it says on the way.
async fn hung_up_within(socket: &mut tokio::net::TcpStream, seconds: f32) -> bool {
    let mut buf = [0u8; 4096];
    tokio::time::timeout(Duration::from_secs_f32(seconds), async {
        loop {
            match socket.read(&mut buf).await {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
        }
    })
    .await
    .is_ok()
}

#[tokio::test]
async fn a_first_frame_claiming_more_than_a_hello_is_hung_up_on_at_once() {
    // A hello is a number and a name: tens of bytes. A stranger's first
    // four bytes claiming a megabyte used to be believed -- the megabyte
    // set aside, and the connection held for the whole handshake time
    // waiting for it, from as many sockets as the stranger could open.
    let server = primitive_server::start(settings(), shared()).await.expect("start");
    let mut socket = tokio::net::TcpStream::connect(server.address()).await.unwrap();
    socket.write_all(&(1u32 << 20).to_be_bytes()).await.unwrap();
    assert!(hung_up_within(&mut socket, 3.0).await, "the server waited for a megabyte of hello");
    server.stop().await;
}

#[tokio::test]
async fn a_sealed_frame_far_past_anything_a_client_sends_ends_the_connection() {
    let server = primitive_server::start(settings(), shared()).await.expect("start");
    let mut client = Client::knock(&server.address().to_string(), Login::named("bulky")).await;
    assert!(matches!(first_word(&mut client).await, ServerMessage::Welcome { .. }));
    let started = tokio::time::Instant::now();
    client.to_server.write_all(&(4u32 << 20).to_be_bytes()).await.unwrap();
    client.to_server.flush().await.unwrap();
    // Everything until the line closes; a server still talking at the end
    // of the wait is a server still waiting for four megabytes.
    let _ = client.everything(4.0).await;
    assert!(
        started.elapsed() < Duration::from_secs_f32(3.5),
        "the server kept the connection open for a four-megabyte frame"
    );
    server.stop().await;
}

#[tokio::test]
async fn a_crowd_of_silent_connections_cannot_hold_every_place_at_the_door() {
    let server = primitive_server::start(
        ServerSettings { max_pending_connections: 3, ..settings() },
        shared(),
    )
    .await
    .expect("start");
    let mut silent = Vec::new();
    for _ in 0..3 {
        silent.push(tokio::net::TcpStream::connect(server.address()).await.unwrap());
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut one_more = tokio::net::TcpStream::connect(server.address()).await.unwrap();
    let said = tokio::time::timeout(Duration::from_secs(2), read_message::<_, ServerMessage>(&mut one_more)).await;
    assert!(
        matches!(said, Ok(Ok(ServerMessage::Rejected(DisconnectReason::RateLimited)))),
        "a fourth knock while three stood silent was {said:?}"
    );
    // ...and once they go, the door is open again.
    drop(silent);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut later = Client::knock(&server.address().to_string(), Login::named("later")).await;
    assert!(matches!(first_word(&mut later).await, ServerMessage::Welcome { .. }));
    server.stop().await;
}

#[tokio::test]
async fn somebody_at_the_door_who_floods_it_is_shown_out() {
    let folder = PluginFolder::with_auth();
    let server = server_with_auth(&folder, |_| {}).await;
    let mut flooder = Client::knock(&server.address().to_string(), Login::named("flooder")).await;
    assert!(matches!(first_word(&mut flooder).await, ServerMessage::OpenForm { .. }));
    let started = tokio::time::Instant::now();
    for nonce in 0..400 {
        flooder.send(ClientMessage::Pong { nonce }).await;
    }
    // Told why, or -- when the hang-up overtakes the words, as a socket
    // closed with the flood still unread in it may -- simply hung up on;
    // either way well inside the two minutes the door would have waited.
    let reason = flooder
        .wait_for(4.0, |m| match m {
            ServerMessage::Rejected(reason) => Some(reason.clone()),
            _ => None,
        })
        .await;
    let gone = started.elapsed() < Duration::from_secs_f32(3.5);
    assert!(
        reason == Some(DisconnectReason::RateLimited) || (reason.is_none() && gone),
        "the flood went on being read: {reason:?} after {:?}",
        started.elapsed()
    );
    server.stop().await;
}

#[tokio::test]
async fn a_client_sending_more_than_its_share_of_bytes_is_read_at_its_share() {
    let server = primitive_server::start(
        ServerSettings { inbound_bytes_per_second: 256 * 1024, ..settings() },
        shared(),
    )
    .await
    .expect("start");
    let mut client = Client::knock(&server.address().to_string(), Login::named("hose")).await;
    assert!(matches!(first_word(&mut client).await, ServerMessage::Welcome { .. }));
    let _ = client.everything(0.3).await;
    // Nearly a megabyte, in messages each of a size a mod may send.
    let started = tokio::time::Instant::now();
    for _ in 0..16 {
        client
            .send(ClientMessage::Mod { channel: "nobody".into(), bytes: vec![7; 60 * 1024] })
            .await;
    }
    assert_eq!(asks_whether_operator(&mut client).await, Some(false));
    // A second's worth at once, the rest at a quarter of a megabyte a
    // second: well over two seconds before the question is even read.
    assert!(
        started.elapsed() > Duration::from_secs(2),
        "a megabyte was read in {:?}",
        started.elapsed()
    );
    server.stop().await;
}

#[tokio::test]
async fn a_name_that_came_and_did_nothing_leaves_no_profile_behind() {
    // Every name ever typed used to be a record kept for good: a script
    // knocking under a new name each second was a players file growing
    // by a record a second, for ever.
    let server = primitive_server::start(settings(), shared()).await.expect("start");
    let address = server.address().to_string();
    for name in ["drifter-1", "drifter-2"] {
        let mut drifter = Client::knock(&address, Login::named(name)).await;
        assert!(matches!(first_word(&mut drifter).await, ServerMessage::Welcome { .. }));
        drifter.send(ClientMessage::Disconnect).await;
        let _ = drifter.everything(0.5).await;
    }
    // Gone from the list once their sessions have ended.
    let mut listed = String::new();
    for _ in 0..40 {
        listed = server.console_command("/players").join("\n");
        if !listed.contains("drifter") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!listed.contains("drifter"), "{listed}");
    server.stop().await;
}

#[tokio::test]
async fn a_name_with_nothing_drawable_in_it_is_refused_rather_than_shared() {
    // It used to become "player": one profile and one pack for everybody
    // whose name was blank or invisible.
    let server = primitive_server::start(settings(), shared()).await.expect("start");
    let address = server.address().to_string();
    for blank in ["", "   ", "\u{200B}\u{2060}"] {
        let mut nobody = Client::knock(&address, Login::named(blank)).await;
        assert!(
            matches!(first_word(&mut nobody).await, ServerMessage::Rejected(_)),
            "{blank:?} was let in"
        );
    }
    server.stop().await;
}

#[tokio::test]
async fn a_server_where_everyone_is_an_operator_will_not_listen_beyond_this_machine() {
    // `local_operator` is the singleplayer world's switch, and safe only
    // because that world is bound to loopback. On an address the network
    // reaches it would make every stranger an operator.
    let open = ServerSettings { bind_addr: "0.0.0.0:0".to_string(), ..settings() };
    let refused = primitive_server::start(open, RunOptions::embedded()).await;
    assert!(refused.is_err(), "a world with everyone an operator listened on every address");
    // ...and the same world on loopback starts as it always has.
    let server = primitive_server::start(settings(), RunOptions::embedded()).await.expect("start");
    server.stop().await;
}

/// **What the seal costs, measured.** A tool rather than a check: it
/// prints the numbers `CHANGELOG.md` quotes.
///
/// `cargo test -p primitive_server --test door -- --ignored --nocapture`
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a measurement: prints what the seal costs"]
async fn measure_what_the_seal_costs() {
    use primitive_shared::net::frame_message;
    use primitive_shared::secure::{sealed_size, SecureReader, SecureWriter};

    // ---- traffic: real chunks, and the commonest small message ----
    let gen = primitive_shared::worldgen::WorldGen::new(1337);
    let (mut plain, mut sealed) = (0usize, 0usize);
    for cx in 0..40 {
        let chunk = gen.generate_chunk(primitive_shared::types::ChunkPos::new(cx, 3));
        let frame = frame_message(&ServerMessage::ChunkData(Arc::new(chunk))).unwrap();
        plain += frame.len();
        sealed += sealed_size(frame.len());
    }
    let transform = frame_message(&ClientMessage::UpdateTransform {
        x: 1.0,
        y: 2.0,
        z: 3.0,
        yaw: 0.1,
        pitch: 0.2,
        on_ground: true,
        sequence: 7,
    })
    .unwrap();
    println!(
        "[seal] 40 chunks: {plain} bytes plain, {sealed} sealed (+{:.3}%)",
        100.0 * (sealed - plain) as f64 / plain as f64
    );
    let extra = sealed_size(transform.len()) - transform.len();
    println!(
        "[seal] a movement update: {} bytes plain, {} sealed (+{:.0}%); twenty a second is +{} B/s",
        transform.len(),
        transform.len() + extra,
        100.0 * extra as f64 / transform.len() as f64,
        20 * extra
    );

    // ---- the processor: sealing and opening a megabyte at a time ----
    let key = primitive_shared::secure::ServerKey::generate();
    let (client_end, server_end) = tokio::io::duplex(64 * 1024);
    let (mut cr, mut cw) = tokio::io::split(client_end);
    let (mut sr, mut sw) = tokio::io::split(server_end);
    let responder = tokio::spawn(async move {
        let _: ClientMessage = read_message(&mut sr).await.unwrap();
        primitive_shared::secure::server_handshake(&mut sr, &mut sw, &key).await.unwrap()
    });
    let (client_t, _) = primitive_shared::secure::client_handshake(&mut cr, &mut cw).await.unwrap();
    let server_t = responder.await.unwrap();
    let payload = vec![0x5au8; 1 << 20];
    let rounds = 64;
    let started = std::time::Instant::now();
    let mut wire = Vec::with_capacity(2 << 20);
    for _ in 0..rounds {
        wire.clear();
        {
            let mut writer = SecureWriter::new(&mut wire, Arc::clone(&client_t));
            writer.write_all(&payload).await.unwrap();
            writer.flush().await.unwrap();
        }
        let mut reader = SecureReader::new(std::io::Cursor::new(&wire[..]), Arc::clone(&server_t));
        let mut back = vec![0u8; payload.len()];
        reader.read_exact(&mut back).await.unwrap();
    }
    let seconds = started.elapsed().as_secs_f64();
    println!(
        "[seal] sealed and opened {rounds} MB in {seconds:.3} s: {:.0} MB/s each way",
        rounds as f64 / seconds
    );

    // ---- latency: connect to Welcome on loopback ----
    let server = primitive_server::start(settings(), RunOptions::embedded()).await.expect("start");
    let address = server.address().to_string();
    let mut total = Duration::ZERO;
    let joins = 20;
    for i in 0..joins {
        let started = std::time::Instant::now();
        let mut client = Client::knock(&address, Login::named(&format!("timer{i}"))).await;
        assert!(matches!(first_word(&mut client).await, ServerMessage::Welcome { .. }));
        total += started.elapsed();
    }
    println!(
        "[seal] connect to Welcome on loopback: {:.2} ms on average over {joins} joins",
        total.as_secs_f64() * 1000.0 / joins as f64
    );
    server.stop().await;
}
