//! The pointer, the keys and the text fields, and what the screens send.
//!
//! Who owns the cursor (the world, a screen, the chat box) and where it
//! is put back; the editor mirror a phone keeps beside the game's own
//! copy of a field; the chat line; which way the keys and the arms on
//! the glass steer; the messages a chest or a station screen sends; and
//! the keys that are a menu's rather than the world's. Each is asked
//! from more than one place in a frame, and one answer is the point.

use crate::*;

/// Shuts the chat box and decides who gets the cursor back.
///
/// Not simply "grab": the box can be closed while something else wants
/// the pointer loose, and handing it back to the world with the pause
/// menu up leaves a menu nobody can click.
/// Puts the pointer wherever it now is, on whichever screen owns it.
///
/// One place rather than two, because two callers ask the same question
/// for different reasons: a mouse that moved, and a finger that landed.
/// `None` means the pointer has left -- a finger lifted, a cursor gone
/// out of the window -- and every screen reads that as "nothing is
/// hovered".
///
/// The order is the order the screens sit in: a pause menu is over a
/// death screen is over a chest is over the pack. Only one can have it,
/// and it is the topmost.
#[allow(clippy::too_many_arguments)]
/// Hands the pointer to whichever screen is in front of it, in that
/// screen's own coordinates.
///
/// **Where the aspect divide's inverse now lives.** Each centred screen
/// is grown by what fits *it* (see `widgets::Layout::fit`), so there is
/// no longer one number a click can be divided by on the way in. It is
/// divided here instead, per screen, against the same extent the frame
/// loop grew that screen's geometry by -- which is what keeps a button
/// clickable where it is drawn. `Layout::hit` is the one place that
/// division is written, and it is tested against `scale_about`.
///
/// The menu is the exception and takes the point untouched: it is laid
/// out for the window rather than drawn for a desktop and multiplied.
pub(crate) fn place_cursor(
    at: Option<(f32, f32)>,
    in_menu: bool,
    layout: widgets::Layout,
    menu: &mut Menu,
    chest_screen: &mut chest_screen::ChestScreen,
    station_screen: &mut station_screen::StationScreen,
    inventory_screen: &mut inventory_screen::InventoryScreen,
) {
    let into = |scale| at.map(|point| layout.hit(point, scale));
    if in_menu {
        menu.set_cursor(at);
    } else if station_screen.is_open() {
        station_screen.set_cursor(into(station_screen.grow_by(layout)));
    } else if chest_screen.is_open() {
        chest_screen.set_cursor(into(chest_screen.grow_by(layout)));
    } else if inventory_screen.open {
        // The pack's rail follows the window, and a click has to be read
        // off the rail it will be drawn on. See `inventory_screen::Rail`.
        inventory_screen::lay_out_for(layout);
        inventory_screen.set_cursor(into(inventory_screen::grow_by(layout)));
    }
}

/// One pass of the mirror, for the two places that need one.
///
/// The frame loop reconciles once at `AboutToWait`, which is the right
/// place for a poll. The other caller is the mouse press, which has to
/// read the editor *before* it can move the focus -- see the call site.
/// A function rather than a second copy, because two copies of "who
/// changed the text" is how the two would come to disagree.
pub(crate) fn reconcile_the_editor(
    ime: &mut ime::Mirror,
    window: &dyn platform::Window,
    menu: &mut Menu,
    chat: &mut chat::Chat,
    traced: bool,
) {
    let mut typing = ime::Typing { menu, chat };
    let editor = typing.focused().and_then(|_| window.ime_text());
    let request = ime.sync(&mut typing, editor.as_deref(), traced);
    for note in &request.notes {
        println!("{note}");
    }
    if let Some(up) = request.keyboard {
        window.set_ime_visible(up);
    }
    if let Some(text) = &request.editor {
        window.set_ime_text(text);
    }
}

/// Sends the line typed in the chat box -- as chat, or, when the box was
/// asking for a mark's name, as that mark's name (see `Chat::open_naming`).
/// One function for the Enter key and the touch box's send button, so the
/// two cannot come to disagree about where a name goes.
pub(crate) fn submit_chat(
    chat: &mut chat::Chat,
    net: Option<&network::NetworkHandle>,
    debug_stats: &mut DebugStats,
) {
    let naming = chat.naming();
    match (chat.submit(), naming, net) {
        // **The name goes to the server**, which holds this player's
        // marks: it is written into their profile and comes back on the
        // next `Trail`. It used to be written straight onto a map the
        // client owned, and that map is gone.
        (Some(name), Some(at), Some(net)) => {
            net.send(ClientMessage::NameMark {
                global_x: at.0,
                global_y: at.1,
                global_z: at.2,
                name,
            });
            debug_stats.network_messages_out_this_second += 1;
        }
        (Some(line), None, Some(net)) => {
            net.send(ClientMessage::Chat(line));
            debug_stats.network_messages_out_this_second += 1;
        }
        _ => {}
    }
}

pub(crate) fn close_chat(
    chat: &mut chat::Chat,
    window: &dyn platform::Window,
    input: &mut input::InputState,
    paused: bool,
) {
    chat.close();
    // The on-screen keyboard goes away with the box it was typing
    // into. A no-op on a desktop; on a phone, leaving it up would
    // cover half the world.
    window.set_ime_visible(false);
    if !paused {
        grab_cursor(window, input);
    }
}

/// Tells the server whether this player is swinging at a block, for the
/// figure everybody else sees (`ClientMessage::Digging`).
///
/// **On change, and again every [`DIGGING_REPEAT`] while it lasts.** The
/// server lets a swing lapse (`players::DIGGING_LAPSES_AFTER`) so a client
/// that vanished mid-swing does not leave a figure hammering at nothing; the
/// repeat is what keeps an honest one swinging through a lost message. Sent
/// every frame it would be sixty messages a second for one flag.
#[derive(Default)]
pub(crate) struct DigSignal {
    pub(crate) told: bool,
    pub(crate) last_sent: Option<Instant>,
}

/// How often a swing that is still going is said again. A third of the time
/// the server waits before letting it lapse.
pub(crate) const DIGGING_REPEAT: Duration = Duration::from_millis(500);

impl DigSignal {
    /// What to send this frame, if anything.
    pub(crate) fn frame(&mut self, now: Instant, digging: bool) -> Option<bool> {
        let again = digging
            && self
                .last_sent
                .is_none_or(|last| now.saturating_duration_since(last) >= DIGGING_REPEAT);
        if digging == self.told && !again {
            return None;
        }
        self.told = digging;
        self.last_sent = Some(now);
        Some(digging)
    }
}

/// The way the keys (or the stick) walk, across the ground, for a body
/// facing `yaw` -- the camera's, or the body's while the head looks about on
/// its own (`logic::free_look::FreeLook::steering`).
pub(crate) fn wish_direction(
    input: &input::InputState,
    yaw: f32,
    binds: &keybinds::Keybinds,
) -> Vec3 {
    use keybinds::Action;
    let (ahead, right_hand) = steering_axes(yaw);

    // A thumb, if there is one. Checked first and returned from: a
    // device with a stick has no keys to fall through to, and one with
    // keys never sets it.
    if let Some((right, forward)) = input.stick {
        let dir = ahead * forward + right_hand * right;
        return if dir.length_squared() > 0.0 {
            dir.normalize()
        } else {
            Vec3::ZERO
        };
    }

    let mut dir = Vec3::ZERO;
    if input.action_down(binds, Action::Forward) {
        dir += ahead;
    }
    if input.action_down(binds, Action::Back) {
        dir -= ahead;
    }
    if input.action_down(binds, Action::Right) {
        dir += right_hand;
    }
    if input.action_down(binds, Action::Left) {
        dir -= right_hand;
    }
    if dir.length_squared() > 0.0 {
        dir.normalize()
    } else {
        dir
    }
}

/// Ahead and to the right across the ground for a body facing `yaw`: what
/// `Camera::forward_horizontal` and `right_horizontal` are for the camera.
pub(crate) fn steering_axes(yaw: f32) -> (Vec3, Vec3) {
    let ahead = Vec3::new(yaw.cos(), 0.0, yaw.sin());
    (ahead, ahead.cross(Vec3::Y).normalize())
}

/// Takes the pointer, if the platform will give it.
///
/// `mouse_grabbed` is set from what actually happened rather than from
/// what was asked for. A game that believes it has the mouse when it
/// does not turns every cursor movement into a camera spin the player
/// cannot stop -- and on a platform with no pointer at all (a phone),
/// asking is not an error, it is a question with no meaning.
pub(crate) fn grab_cursor(window: &dyn platform::Window, input: &mut input::InputState) {
    input.mouse_grabbed = window.set_cursor_grabbed(true);
}

pub(crate) fn release_cursor(window: &dyn platform::Window, input: &mut input::InputState) {
    window.set_cursor_grabbed(false);
    input.mouse_grabbed = false;
}

/// What a click on a container screen asks the server, or `None` for the
/// one intent that asks nothing (`Close`, which `close_chest` handles).
///
/// **One function, for the frame and the scenarios both.** It was a `match`
/// written inline in the frame, and the scenario harness plays the same
/// clicks: two copies of it would be two answers to "what does a click on
/// SORT send", and a scenario passing on the one the game does not use.
pub(crate) fn chest_intent_message(intent: chest_screen::Intent) -> Option<ClientMessage> {
    use chest_screen::Intent;
    let byte = |n: usize| n.min(u8::MAX as usize) as u8;
    Some(match intent {
        Intent::Move { from, to, half } => ClientMessage::ChestMove {
            from: (from.0, byte(from.1)),
            to: (to.0, byte(to.1)),
            half,
        },
        Intent::MoveSome { from, to, count } => ClientMessage::ChestMoveSome {
            from: (from.0, byte(from.1)),
            to: (to.0, byte(to.1)),
            count: count.min(u32::from(u16::MAX)) as u16,
        },
        Intent::QuickMove(side, slot) => ClientMessage::ChestQuickMove { side, slot: byte(slot) },
        Intent::BulkMove { to_chest } => ClientMessage::ChestBulkMove { to_chest },
        Intent::MoveKind(side, slot) => ClientMessage::ChestMoveKind { side, slot: byte(slot) },
        Intent::Sort => ClientMessage::SortChest,
        Intent::Close => return None,
    })
}

/// What the crosshair is on, as (cell, block in it).
/// Shuts the chest screen and says so.
///
/// The message matters as much as the screen does: until the server
/// hears it, this player is still counted as standing at that chest and
/// is still sent an update every time anyone else changes it.
/// Shuts the station screen and tells the server, which drops the seat it
/// was holding -- and with it any run the player walked out on.
///
/// `close_chest`'s shape, for `close_chest`'s reason: a screen that traps the
/// player when the connection drops traps them at the worst moment, so the
/// local close happens whether or not there is anybody to tell.
pub(crate) fn close_station(
    screen: &mut station_screen::StationScreen,
    net: Option<&network::NetworkHandle>,
    debug_stats: &mut DebugStats,
) {
    if !screen.is_open() {
        return;
    }
    // **A hide still being worked is handed in, not dropped**: Escape is a
    // player stopping, and the strokes they made are theirs to be judged on.
    // A sitting nobody reports leaves the skin unscraped on the server
    // (`handwork`, "a sitting that is never handed in"), which is a retry
    // and not what the player who pressed Escape meant.
    let unsent = screen.abandon_work();
    screen.close();
    if let Some(net) = net {
        if let Some(strokes) = unsent {
            net.send(ClientMessage::WorkDone { strokes });
            debug_stats.network_messages_out_this_second += 1;
        }
        net.send(ClientMessage::CloseStation);
        debug_stats.network_messages_out_this_second += 1;
    }
}

/// One place where a station gesture becomes a message.
///
/// Three callers -- the click, the space bar and the frame's own poll -- and
/// the shape of what they send must not drift: a run handed in by the timer
/// and a run handed in by the fourth blow are the same message.
pub(crate) fn send_station_intent(
    intent: station_screen::Intent,
    screen: &mut station_screen::StationScreen,
    net: &network::NetworkHandle,
    debug_stats: &mut DebugStats,
    audio: &audio::Audio,
) {
    match intent {
        station_screen::Intent::Begin(job) => {
            audio.play(audio::Sfx::Click);
            net.send(ClientMessage::StationBegin { job });
        }
        station_screen::Intent::Run(presses) => {
            net.send(ClientMessage::StationRun { presses });
        }
        // The hide's strokes, handed in. The screen stays up for the answer.
        station_screen::Intent::Work(strokes) => {
            net.send(ClientMessage::WorkDone { strokes });
        }
        // Handled by the callers, which have the connection to tell as well.
        station_screen::Intent::Close => {
            screen.close();
            net.send(ClientMessage::CloseStation);
        }
    }
    debug_stats.network_messages_out_this_second += 1;
}

pub(crate) fn close_chest(
    screen: &mut chest_screen::ChestScreen,
    net: Option<&network::NetworkHandle>,
    debug_stats: &mut DebugStats,
) {
    if !screen.is_open() {
        return;
    }
    // A jug looked into in the hand was never opened on the server, so
    // there is nothing there to close -- and a `CloseChest` sent for it
    // would shut whatever container the server does think is open.
    let server_side = screen.held_vessel().is_none();
    // Remembered as the player's own doing, so the update the server may
    // already have sent for this container does not open it again before
    // the `CloseChest` below reaches it -- see `ChestScreen::dismissed`.
    screen.close_by_player();
    if let (true, Some(net)) = (server_side, net) {
        net.send(ClientMessage::CloseChest);
        debug_stats.network_messages_out_this_second += 1;
    }
}

/// What the thumbs on the glass hold for the arms: the shield's button, and
/// the act button while it is the bow (`settings::Emits::Guard`,
/// `Emits::Act`, `Touch::is_drawing`), as levels.
pub(crate) fn touch_arms(touch: &platform::touch::Touch, _settings: &settings::ClientSettings) -> frame::arms::Thumbs {
    let layout = touch.layout();
    let held = |emits: settings::Emits| touch.held_slots().any(|slot| layout.buttons.get(slot).is_some_and(|b| b.emits == emits));
    frame::arms::Thumbs { guard: held(settings::Emits::Guard), draw: touch.is_drawing(), throw: touch.is_throwing() }
}

/// Eats what is in a slot, if it is food.
///
/// **One copy, because there are two ways to ask now.** The key does it
/// and so does a finger resting on the hotbar (see
/// `hotbar::Touched::Eat`), and the rule about *which* slot and whether
/// it is edible is the kind of thing that goes quietly out of step when
/// it is written twice.
///
/// Sent only if it really is food, so asking on a stack of stone is
/// silence rather than a refusal a round trip later. The server checks
/// it again -- and checks that eating it would do anything at all,
/// which the client cannot, because how full the player is belongs to
/// the server.
/// Whether a bound key still does its job while the death screen is up.
///
/// **Three did not stop, and one of them locked the screen.** The keys
/// were matched with no thought for the death screen, so on it `I` opened
/// the pack behind the wash -- and the `I` or Escape that shut it again
/// grabbed the cursor, on the one screen whose only controls are buttons.
/// The player was left turning a dead man's head with no pointer to press
/// RESPAWN with, until they found that R still worked. Eating and throwing
/// went to the server from a body that was not there, and a throw played
/// the drop sound for something that never left the pack.
///
/// Everything else keeps working: Respawn is the point of the screen, and
/// the fog, the stats panel and fullscreen are about the window rather
/// than the body. Movement keys reach nothing -- the body is frozen -- but
/// they still have to be *tracked*, or a key held across the respawn
/// arrives as a release with no press.
/// Puts the give menu's command on the wire, if it has written one.
///
/// **The one place the menu reaches a server, and it is here rather than
/// in the menu.** `ui::give_screen` decides what to ask for and writes
/// down the line an operator would have typed; this sends it, through
/// exactly the door the chat box uses (`ClientMessage::Chat`). So the
/// interface still decides nothing about the world -- see the note at the
/// top of `ui/mod.rs` -- and the server cannot tell a tap in the menu from
/// a command someone typed, which is why no rule had to learn about this
/// screen at all.
/// Ask the server whether this player is an operator.
///
/// **Every time the journal opens, rather than once at the handshake.**
/// `/op` takes effect on the caller's next command and not on their next
/// login (see the server's `permission_of`), so a right settled at the
/// door would be wrong for the rest of the session -- a player given
/// operator by a friend would go on being told there is no such page.
/// One message of two bytes against a screen a player opens by hand is
/// not worth caching.
pub(crate) fn ask_if_operator(net: Option<&network::NetworkHandle>) {
    if let Some(net) = net {
        net.send(ClientMessage::AmIAnOperator);
    }
}

pub(crate) fn send_journal_command(
    journal: &mut ui::journal::Journal,
    net: Option<&network::NetworkHandle>,
    debug_stats: &mut DebugStats,
) {
    // The socket first: taking the line and then finding nowhere to send
    // it would leave the menu saying "asking the server" about a command
    // that never left. Unreachable while the journal only takes input
    // with a session open, which is the sort of thing that stops being
    // true quietly.
    let (Some(net), Some(line)) = (net, journal.take_command()) else {
        return;
    };
    println!("[give] {line}");
    net.send(ClientMessage::Chat(line));
    debug_stats.network_messages_out_this_second += 1;
}

pub(crate) fn works_while_dead(action: keybinds::Action) -> bool {
    !matches!(
        action,
        keybinds::Action::Inventory | keybinds::Action::Eat | keybinds::Action::Drop
    )
}

/// The pack square a throw would come out of, if there is anything in it.
///
/// **Nothing in the hand is nothing to throw.** Q on an empty square used
/// to send `DropSlot` anyway and play the drop sound -- the throw a player
/// hears and cannot see, which reads as the pack losing something. The
/// server refused it quietly, so the only thing that happened was the lie.
/// The same shape as [`eat_from`], which has always asked first.
pub(crate) fn something_to_throw(slot: Option<usize>, inventory: &Inventory) -> Option<usize> {
    slot.filter(|slot| inventory.block_in(*slot).is_some())
}

/// Translates a physical key into the menu's own key vocabulary.
///
/// Letter shortcuts come from `text` rather than the key code, so they
/// follow the player's keyboard layout: `KeyCode::KeyA` is the physical
/// key marked A on QWERTY and the one marked Q on AZERTY.
///
/// ## Why the input method can veto the character
///
/// Because `menu::Key::Char` is not a shortcut once a form is open --
/// `Menu::key` types it into the focused field -- and while an Android
/// input method owns that field the character has already been put
/// there through the mirror. Letting it through here writes it twice.
///
/// **This is the bug that showed up as digits duplicating and nothing
/// else duplicating**, which is what made it look like a numeric field
/// problem. It is not: it is about which characters arrive as *keys*.
/// A soft keyboard commits its letters as text and sends no key code
/// for them -- there is no key code for `щ`, which is the whole reason
/// this game runs on GameActivity -- so a letter never reached this
/// function at all. Digits have key codes. So winit reported
/// `Character("5")` beside the commit, `typed_text`'s Android fallback
/// turned it into text, and the digit went into the field once through
/// the input method and once more through here. `5` came out `55` and
/// `q` came out `q`.
///
/// The caller already withholds the *text* loop and the deletions for
/// the same reason; this is the third door into the same field and the
/// one that was left open. Navigation is unaffected: Escape, Enter,
/// Tab and the arrows are matched above and never consult `text`.
/// Whether the game may put a keystroke's *characters* into the field
/// itself.
///
/// **The condition this replaces was a double negative, and this bug
/// has been chased three times.** It read
/// `accepts_text && !(accepts_text && ime_owns_text)`, spread over two
/// statements twenty lines apart, and what it actually says is the line
/// below. Written out, the phone case is obvious: while an input method
/// owns the field, `ime_owns_text` is true, so this is false, so the
/// game never types anything itself -- every character arrives through
/// the mirror in `AboutToWait` instead.
///
/// Named and tested rather than left inline because the two doors into
/// a field have to agree, and the other one ([`menu_key`]) is right
/// here with its own tests. A guard nobody can point at is a guard the
/// next edit removes by accident.
pub(crate) fn keys_may_type_into_the_field(accepts_text: bool, ime_owns_text: bool) -> bool {
    accepts_text && !ime_owns_text
}

pub(crate) fn menu_key(
    code: KeyCode,
    text: Option<char>,
    ime_owns_the_field: bool,
    shift: bool,
    ctrl: bool,
) -> Option<menu::Key> {
    match code {
        KeyCode::ArrowUp => Some(menu::Key::Up),
        KeyCode::ArrowDown => Some(menu::Key::Down),
        KeyCode::Enter | KeyCode::NumpadEnter => Some(menu::Key::Enter),
        KeyCode::Escape => Some(menu::Key::Escape),
        KeyCode::Tab => Some(menu::Key::Tab),
        KeyCode::Backspace => Some(menu::Key::Backspace { word: ctrl }),
        KeyCode::Delete => Some(menu::Key::Delete { word: ctrl }),
        KeyCode::ArrowLeft => Some(menu::Key::Left { word: ctrl, extend: shift }),
        KeyCode::ArrowRight => Some(menu::Key::Right { word: ctrl, extend: shift }),
        KeyCode::Home => Some(menu::Key::Home { extend: shift }),
        KeyCode::End => Some(menu::Key::End { extend: shift }),
        // Control-A, and only with control: a bare `a` is a letter, and
        // on the server list it is also the shortcut for ADD.
        KeyCode::KeyA if ctrl => Some(menu::Key::SelectAll),
        _ if ime_owns_the_field => None,
        _ => text.filter(|c| c.is_ascii_graphic()).map(menu::Key::Char),
    }
}

#[cfg(test)]
mod hold_tests {
    use super::*;

    #[test]
    fn the_world_is_held_while_the_frame_does_not_run_and_let_go_when_it_does() {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let settings = primitive_server::settings::ServerSettings {
            bind_addr: "127.0.0.1:0".to_string(),
            world_dir: String::new(),
            plugin_dir: String::new(),
            mod_dir: String::new(),
            stats_interval_secs: 0.0,
            ..Default::default()
        };
        let server = runtime
            .block_on(primitive_server::start(settings, primitive_server::RunOptions::embedded()))
            .unwrap();
        // One refused image is not a pause: the clock must not stop for it.
        hold_the_world(Some(&server), Duration::from_millis(100));
        assert!(!server.is_paused());
        hold_the_world(Some(&server), Duration::from_secs(3));
        assert!(server.is_paused(), "a frame three seconds gone did not hold the world");
        hold_the_world(Some(&server), Duration::ZERO);
        assert!(!server.is_paused(), "drawing again did not let the world go");
        hold_the_world(None, Duration::from_secs(3));
        runtime.block_on(server.stop());
    }
}

#[cfg(test)]
mod dig_signal_tests {
    use super::*;

    #[test]
    fn digging_is_told_when_it_starts_again_while_it_lasts_and_when_it_stops() {
        let start = Instant::now();
        let frame = Duration::from_millis(16);
        let mut signal = DigSignal::default();
        assert_eq!(signal.frame(start, false), None, "standing still was reported");
        assert_eq!(signal.frame(start, true), Some(true), "a swing starting was not told");
        assert_eq!(signal.frame(start + frame, true), None, "a swing was told every frame");
        assert_eq!(
            signal.frame(start + DIGGING_REPEAT, true),
            Some(true),
            "a long swing was never said again, and would lapse on the server"
        );
        assert_eq!(signal.frame(start + DIGGING_REPEAT + frame, false), Some(false), "stopping was not told");
        assert_eq!(signal.frame(start + DIGGING_REPEAT * 3, false), None, "not digging was repeated");
    }
}

#[cfg(test)]
mod dead_hands_tests {
    use super::{keybinds, something_to_throw, works_while_dead, Inventory};

    #[test]
    fn a_dead_player_cannot_open_the_pack_eat_or_throw() {
        // The pack opening behind the death screen is what left the
        // cursor grabbed on a screen made of buttons.
        for action in [
            keybinds::Action::Inventory,
            keybinds::Action::Eat,
            keybinds::Action::Drop,
        ] {
            assert!(!works_while_dead(action), "{action:?} still reached a dead body");
        }
    }

    #[test]
    fn the_death_screen_still_answers_respawn_and_every_other_key() {
        assert!(
            works_while_dead(keybinds::Action::Respawn),
            "the one key the death screen exists for was swallowed"
        );
        for action in keybinds::Action::ALL {
            if matches!(
                action,
                keybinds::Action::Inventory | keybinds::Action::Eat | keybinds::Action::Drop
            ) {
                continue;
            }
            assert!(works_while_dead(action), "{action:?} stopped working on the death screen");
        }
    }

    #[test]
    fn throwing_from_an_empty_square_sends_nothing_and_makes_no_sound() {
        let mut pack = Inventory::new();
        pack.add(primitive_shared::types::BLOCK_STONE, 5);
        let full = (0..crate::logic::inventory::SLOTS)
            .find(|slot| pack.block_in(*slot).is_some())
            .expect("the stone went somewhere");
        let empty = (0..crate::logic::inventory::SLOTS)
            .find(|slot| pack.block_in(*slot).is_none())
            .expect("a pack with one stack in it has room");
        assert_eq!(something_to_throw(Some(full), &pack), Some(full));
        assert_eq!(
            something_to_throw(Some(empty), &pack),
            None,
            "a throw from nothing would still be sent and heard"
        );
        assert_eq!(something_to_throw(None, &pack), None);
    }
}

#[cfg(test)]
#[path = "form_key_tests.rs"]
mod form_key_tests;
