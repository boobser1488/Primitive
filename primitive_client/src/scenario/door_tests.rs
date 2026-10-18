//! The door, played by two people on phones.
//!
//! A real server with the login plugin that ships (`plugins/auth`, switched
//! on in a copy), and clients that knock on it through the real connection
//! code, see the server's window on the real menu laid out for a phone held
//! sideways, press it where it is drawn and type into it the way an input
//! method does -- the editor's whole line handed over and reconciled by
//! `ui::ime::Mirror`. What is asserted is what a player would see: a
//! window, a world, or the door shut.
//!
//! **Why two people.** Every rule here is about one person and somebody
//! else: the second person who types the first one's name, the two who each
//! have their own password. One client could only test the server's half.

use std::sync::Arc;
use std::time::{Duration, Instant};

use primitive_shared::protocol::{ClientMessage, DisconnectReason, ServerMessage};
use primitive_shared::secure::{random_bytes, to_hex};

use super::{scenario_settings, Scenario, WorldClock};
use crate::net::network::{self, ConnectError, Connection};
use crate::ui::chat::Chat;
use crate::ui::ime;
use crate::ui::menu::{Action, Backdrop, Field, Menu, MenuContext, Screen, ServerList};
use crate::ui::server_form::Part;
use crate::ui::widgets::{self, Rect};

/// A password made up by this run and nobody else.
fn test_password() -> String {
    format!("pw-{}", to_hex(&random_bytes::<5>()))
}

/// A server whose door is kept by the login plugin.
struct Door {
    runtime: tokio::runtime::Runtime,
    server: Option<Arc<primitive_server::Server>>,
    clock: Arc<WorldClock>,
    tick_hz: f32,
    plugins: std::path::PathBuf,
}

impl Door {
    fn open() -> Self {
        let plugins = std::env::temp_dir().join(format!(
            "primitive-door-scenario-{}-{}",
            std::process::id(),
            to_hex(&random_bytes::<6>())
        ));
        let folder = plugins.join("auth");
        std::fs::create_dir_all(&folder).unwrap();
        let shipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../plugins/auth");
        std::fs::copy(shipped.join("main.rhai"), folder.join("main.rhai")).unwrap();
        let manifest = std::fs::read_to_string(shipped.join("plugin.toml"))
            .unwrap()
            .replace("enabled = false", "enabled = true");
        std::fs::write(folder.join("plugin.toml"), manifest).unwrap();

        let settings = primitive_server::settings::ServerSettings {
            plugin_dir: plugins.to_string_lossy().into_owned(),
            ..scenario_settings()
        };
        let tick_hz = settings.tick_rate_hz;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("runtime");
        let options = primitive_server::RunOptions {
            plugins: true,
            ..primitive_server::RunOptions::embedded()
        }
        .ticks_by_hand();
        let server = runtime
            .block_on(primitive_server::start(settings, options))
            .expect("the server did not start");
        assert_eq!(server.plugin_count(), 1, "the login plugin did not load");
        Self {
            runtime,
            server: Some(Arc::new(server)),
            clock: Arc::new(WorldClock::new(1, false)),
            tick_hz,
            plugins,
        }
    }

    fn server(&self) -> &Arc<primitive_server::Server> {
        self.server.as_ref().expect("server")
    }

    /// Somebody walks up to the door as `name`, on a phone, carrying
    /// `device_key` (empty for a device that has never been here).
    fn knock(&self, name: &str, device_key: &str) -> Knock {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("runtime");
        let address = self.server().address().to_string();
        let login = network::Login {
            username: name.to_string(),
            server_password: String::new(),
            device_key: device_key.to_string(),
            mods: Vec::new(),
        };
        let trust = network::Trust::Remembered(Some(self.server().public_key()));
        let (lobby, lobby_ui) = network::lobby();
        let (tx, rx) = tokio::sync::oneshot::channel();
        runtime.spawn(async move {
            let _ = tx.send(network::connect(&address, &login, trust, Some(lobby)).await);
        });
        let mut menu = Menu::new(ServerList::default());
        menu.begin_connecting("Friends' server".to_string());
        Knock {
            runtime: Some(runtime),
            name: name.to_string(),
            lobby: lobby_ui,
            attempt: Some(rx),
            menu,
            chat: Chat::new(),
            ime: ime::Mirror::default(),
            editor: String::new(),
            keyboard_up: false,
            settings: crate::settings::ClientSettings::default(),
            worlds: crate::logic::worlds::Worlds::load(
                std::env::temp_dir().join("primitive-door-scenario-no-such-folder"),
            ),
        }
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        if let Some(server) = self.server.take().and_then(|s| Arc::try_unwrap(s).ok()) {
            self.runtime.block_on(server.stop());
        }
        let _ = std::fs::remove_dir_all(&self.plugins);
    }
}

/// One phone at the door: its connection in progress, and the menu that
/// draws the server's window on it.
struct Knock {
    runtime: Option<tokio::runtime::Runtime>,
    name: String,
    lobby: network::LobbyUi,
    attempt: Option<tokio::sync::oneshot::Receiver<Result<Connection, ConnectError>>>,
    menu: Menu,
    chat: Chat,
    ime: ime::Mirror,
    /// What the phone's input method holds -- GameTextInput's own copy of
    /// the focused box.
    editor: String,
    keyboard_up: bool,
    settings: crate::settings::ClientSettings,
    worlds: crate::logic::worlds::Worlds,
}

/// A phone held sideways, as the game sees it.
fn phone_layout() -> widgets::Layout {
    widgets::Layout::touch_for_screen(2712.0 / 1220.0, 1.0)
}

impl Knock {
    /// One frame of the menu: windows in from the lobby, the screen built
    /// for a phone, the editor reconciled, answers out.
    fn frame(&mut self) {
        while let Ok(message) = self.lobby.from_server.try_recv() {
            self.menu.receive_form(&message);
        }
        let ctx = MenuContext {
            version: "test",
            font: crate::engine::texture::FontAtlas::for_test(),
            settings: &self.settings,
            worlds: &self.worlds,
            background: Backdrop::Bare,
            layout: phone_layout(),
        };
        let menu = &mut self.menu;
        widgets::as_a_phone(|| {
            let _ = menu.build(&ctx);
        });
        self.sync_editor();
        for message in self.menu.take_form_outbox() {
            let _ = self.lobby.to_server.send(message);
        }
    }

    /// The input method and the box, reconciled the way the frame loop
    /// does it once a frame (`reconcile_the_editor`).
    fn sync_editor(&mut self) {
        let mut typing = ime::Typing { menu: &mut self.menu, chat: &mut self.chat };
        let held = ime::Fields::focused(&typing).map(|_| self.editor.clone());
        let request = self.ime.sync(&mut typing, held.as_deref(), false);
        if let Some(up) = request.keyboard {
            self.keyboard_up = up;
        }
        if let Some(text) = request.editor {
            self.editor = text;
        }
    }

    /// Waits for the server's window, or for the attempt to end without
    /// one. True when a window is on the screen.
    fn window(&mut self) -> bool {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            self.frame();
            if self.menu.screen == Screen::ServerForm && self.menu.server_form.is_some() {
                return true;
            }
            if self.finished() {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    /// Frames for `seconds` of wall time, doing nothing.
    fn wait(&mut self, seconds: f32) {
        let deadline = Instant::now() + Duration::from_secs_f32(seconds);
        while Instant::now() < deadline {
            self.frame();
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn finished(&mut self) -> bool {
        self.attempt.as_mut().is_some_and(|rx| !rx.is_empty())
    }

    /// Everything a finger could press on the screen as it was last drawn.
    fn targets(&self) -> Vec<(Rect, Action)> {
        self.menu.hot_targets().to_vec()
    }

    /// A finger on the middle of the first thing `wanted` recognises, where
    /// the last frame drew it. False when nothing like it is on the glass.
    fn tap(&mut self, wanted: impl Fn(&Action) -> bool) -> bool {
        self.frame();
        let Some((rect, _)) = self.targets().into_iter().find(|(_, action)| wanted(action)) else {
            return false;
        };
        // A finger is a pointer that is wherever it lands, then a press:
        // see `frame::events::touch_to_event`.
        self.menu.set_cursor(Some((rect.centre_x(), rect.centre_y())));
        let pressed = self.menu.click();
        if matches!(pressed, Some(Action::Focus(_))) {
            // What the frame loop does with a tap on a box: forget the
            // editor, so the next reconcile raises the keyboard for it.
            self.ime.forget();
        }
        self.frame();
        true
    }

    /// The phone's keyboard, typing `text` into whatever box has it.
    fn keyboard(&mut self, text: &str) {
        assert!(self.keyboard_up, "typing with no keyboard on the screen");
        self.editor = text.to_string();
        self.frame();
    }

    /// The password boxes on the window, top to bottom.
    fn password_boxes(&self) -> Vec<usize> {
        self.targets()
            .into_iter()
            .filter_map(|(_, action)| match action {
                Action::Focus(Field::Form(index)) => Some(index),
                _ => None,
            })
            .collect()
    }

    /// Fills every password box with `password` by finger and keyboard, and
    /// presses the button.
    fn sign_in_by_finger(&mut self, password: &str) {
        assert!(self.window(), "{} was shown no window", self.name);
        for index in self.password_boxes() {
            assert!(
                self.tap(|a| *a == Action::Focus(Field::Form(index))),
                "the box {index} is not where it was drawn"
            );
            assert!(self.keyboard_up, "a tap on a box raised no keyboard");
            self.keyboard(password);
            let typed = self
                .menu
                .server_form
                .as_ref()
                .and_then(|form| form.text(index))
                .map(|field| field.text().to_string());
            assert_eq!(typed.as_deref(), Some(password), "the keyboard's line did not reach the box");
        }
        assert!(
            self.tap(|a| matches!(a, Action::Form(Part::Button(_)))),
            "the window has no button where it was drawn"
        );
    }

    /// The attempt's end, once it has one.
    fn outcome(&mut self) -> Result<Connection, ConnectError> {
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            self.frame();
            if self.finished() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let rx = self.attempt.take().expect("asked twice");
        self.runtime
            .as_ref()
            .unwrap()
            .block_on(async { tokio::time::timeout(Duration::from_secs(1), rx).await })
            .expect("the attempt never ended")
            .expect("the attempt's task went away")
    }

    /// Let in, as a player in a world.
    fn enter(mut self, door: &Door) -> (Scenario, Option<String>) {
        let connection = self.outcome().unwrap_or_else(|e| panic!("{} was not let in: {e}", self.name));
        let key = connection.device_key.clone();
        let runtime = self.runtime.take().unwrap();
        let scenario = Scenario::connected(
            runtime,
            Arc::clone(door.server()),
            connection,
            &self.name,
            door.tick_hz,
            Arc::clone(&door.clock),
            crate::rustmod::ClientHooks::none(),
        );
        (scenario, key)
    }

    /// Turned away, and why.
    fn refused(mut self) -> DisconnectReason {
        match self.outcome() {
            Err(ConnectError::Refused(reason)) => reason,
            Err(other) => panic!("{} failed rather than being refused: {other}", self.name),
            Ok(_) => panic!("{} was let in", self.name),
        }
    }
}

impl Drop for Knock {
    fn drop(&mut self) {
        // A runtime cannot be dropped inside another's context; this one
        // is only ever dropped on the test's own thread.
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

#[test]
fn a_server_window_on_a_phone_is_filled_in_with_a_finger() {
    let door = Door::open();
    let password = test_password();
    let mut phone = door.knock("tamara", "");
    assert!(phone.window(), "no window at the door");
    // The window is the server's, and says so, on the phone too.
    let form = phone.menu.server_form.as_ref().unwrap();
    assert_eq!(form.id(), "auth_new", "a new name was not asked to choose a password");
    assert_eq!(phone.password_boxes().len(), 2, "a new password is asked for twice");
    // Every pressable thing on it is a finger tall, and on the glass.
    let layout = phone_layout();
    for (rect, action) in phone.targets() {
        assert!(rect.height() >= layout.finger() - 1e-4, "{action:?} is thinner than a finger");
        assert!(rect.y0 >= -1.0 && rect.y1 <= 1.0, "{action:?} is off the glass");
    }
    phone.sign_in_by_finger(&password);
    let (mut tamara, key) = phone.enter(&door);
    assert!(key.is_some(), "the phone that typed the password was handed no key");
    assert!(tamara.frames_until_grounded(), "tamara never stood in the world");
}

#[test]
fn a_second_player_cannot_come_in_under_the_first_ones_name() {
    let door = Door::open();
    let anna_password = test_password();

    let mut first = door.knock("anna", "");
    first.sign_in_by_finger(&anna_password);
    let (anna, _) = first.enter(&door);

    // While anna is in the world, her name is not offered to anybody.
    let impostor = door.knock("Anna", "");
    let reason = impostor.refused();
    assert!(matches!(reason, DisconnectReason::Other(ref why) if why.contains("already")), "{reason:?}");

    // Anna leaves; the name is free -- and asks for her password.
    drop(anna);
    let mut impostor = loop {
        let mut attempt = door.knock("anna", "");
        if attempt.window() {
            break attempt;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(
        impostor.menu.server_form.as_ref().unwrap().id(),
        "auth_login",
        "anna's name was offered to a stranger as a new one"
    );
    impostor.sign_in_by_finger("not-annas-password");
    // Asked again, never let in -- given time for the server to have said
    // anything it was going to say.
    impostor.wait(1.5);
    assert!(!impostor.finished(), "a wrong password ended the attempt");
    assert!(impostor.window(), "a wrong password took the window away instead of asking again");
    // ...and closing the window is leaving.
    assert!(impostor.tap(|a| *a == Action::Form(Part::Close)), "no cross on the window");
    let reason = impostor.refused();
    assert!(matches!(reason, DisconnectReason::Other(_)), "{reason:?}");
}

#[test]
fn two_players_sign_in_with_their_own_passwords_and_see_each_other() {
    let door = Door::open();
    let (anna_password, boris_password) = (test_password(), test_password());

    let mut first = door.knock("anna", "");
    first.sign_in_by_finger(&anna_password);
    let (mut anna, anna_key) = first.enter(&door);
    let mut second = door.knock("boris", "");
    second.sign_in_by_finger(&boris_password);
    let (mut boris, _) = second.enter(&door);

    // The two are in one world: what anna says, boris hears.
    let line = "the copper is under the old oak";
    anna.send(ClientMessage::Chat(line.to_string()));
    let heard = boris.until_both(&mut anna, 5.0, |boris, _| {
        boris.heard_any(|m| matches!(m, ServerMessage::Chat { text, .. } if text == line))
    });
    assert!(heard, "boris never heard anna");

    // Anna's phone comes back later and walks straight in on its key.
    drop(anna);
    let key = anna_key.expect("no device key for anna");
    loop {
        let mut attempt = door.knock("anna", &key);
        match attempt.outcome() {
            Ok(_) => break,
            // Her name is still in the world for a moment after she left.
            Err(ConnectError::Refused(DisconnectReason::Other(_))) => {
                std::thread::sleep(Duration::from_millis(50))
            }
            Err(other) => panic!("anna's own phone was not let back in: {other}"),
        }
    }
}

impl Scenario {
    /// Frames until the player stands on the ground, as a test reads it.
    fn frames_until_grounded(&mut self) -> bool {
        self.until(10.0, |s| s.world_ready && s.player.grounded)
    }
}
