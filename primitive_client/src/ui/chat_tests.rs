/// The screen the phone this was reported from has, held sideways.
const PHONE_ASPECT: f32 = 2712.0 / 1220.0;

/// Nothing a phone is typing into is under the keyboard typing
/// into it -- at any interface size.
///
/// **The player's report, in their words: "ввод всё ещё не
/// работает... клавиатуре некуда встать, если поле ввода находится
/// низко".** The chat box is pinned to the bottom-left corner
/// because the log it belongs to is, and on a desktop that is the
/// corner nothing wants. On a phone it is the half of the glass a
/// keyboard stands on.
///
/// Run through the whole pipeline the frame loop runs -- author,
/// grow about the corner, lift -- rather than against the authored
/// rectangles, because **the growth is what defeated the first fix**.
/// A box simply authored higher is pulled back toward the corner by
/// any scale under one, and the interface size is a setting: the
/// first version of this passed at 1.0 and put the box back under
/// the keyboard at 0.6.
///
/// Checked against every vertex, not the box's own rectangle: the
/// two buttons are floored to a finger and hang below the row.
#[test]
fn a_phone_never_types_into_a_box_the_keyboard_is_standing_on() {
    for step in 0..=14 {
        let scale = 0.5 + step as f32 * 0.1;
        let mut chat = Chat::new();
        chat.note("кто-то что-то сказал", Instant::now());
        chat.open(Instant::now());
        for c in "привет".chars() {
            chat.type_char(c);
        }

        let mut vertices = Vec::new();
        chat.build_into(
            FontAtlas::for_test(),
            PHONE_ASPECT,
            true,
            Language::English,
            Instant::now(),
            &mut vertices,
        );
        assert!(!vertices.is_empty(), "the box drew nothing to check");
        widgets::scale_about(
            &mut vertices,
            widgets::anchor::BOTTOM_LEFT(PHONE_ASPECT),
            scale,
        );
        widgets::lift(&mut vertices, keyboard_lift(true, true, scale));

        let lowest = vertices
            .iter()
            .map(|v| v.position[1])
            .fold(f32::INFINITY, f32::min);
        assert!(
            lowest >= widgets::KEYBOARD_TOP - 1e-5,
            "at an interface scale of {scale} the box reaches down to {lowest},                  and the keyboard starts at {}",
            widgets::KEYBOARD_TOP,
        );
    }
}

/// A finger still lands on the button it is pointing at after the
/// box has been lifted.
///
/// **The rule in CLAUDE.md, at the one place this change could have
/// broken it.** The lift goes on after the growth, so the inverse
/// has to come off before it -- and getting that order wrong misses
/// by the lift times the scale, which is most of a button. Both
/// sides call `keyboard_lift`, and this is what says so.
#[test]
fn the_send_button_is_pressed_where_the_lifted_box_draws_it() {
    for step in 0..=14 {
        let scale = 0.5 + step as f32 * 0.1;
        let mut chat = Chat::new();
        chat.open(Instant::now());
        chat.type_char('o');

        let (_, buttons) = input_row(PHONE_ASPECT, true);
        let (send, _) = buttons.expect("a touch device gets buttons");
        // Where that button ends up on the glass.
        let corner = widgets::anchor::BOTTOM_LEFT(PHONE_ASPECT);
        let lift = keyboard_lift(true, true, scale);
        let on_glass = (
            corner.0 + (send.centre_x() - corner.0) * scale,
            corner.1 + (send.centre_y() - corner.1) * scale + lift,
        );
        // ...and back again, the way the frame loop does it.
        let authored = widgets::unscale_about(
            (on_glass.0, on_glass.1 - lift),
            corner,
            scale,
        );
        assert_eq!(
            chat.tapped(PHONE_ASPECT, true, authored),
            Some(Tap::Send),
            "at an interface scale of {scale} the send button was not where it is drawn",
        );
    }
}

/// ...and a desktop, which has no keyboard, keeps its chat in the
/// corner it has always been in.
///
/// The lift is for the one case that needs it. A box that floated
/// into the middle of the screen on a machine with a real keyboard
/// would be a fix for a phone charged to everybody else.
#[test]
fn a_desktop_chat_box_does_not_move_out_of_its_corner() {
    assert_eq!(keyboard_lift(false, true, 1.0), 0.0);
    assert_eq!(keyboard_lift(false, true, 0.6), 0.0);
    // ...and neither does a phone with the box shut.
    assert_eq!(keyboard_lift(true, false, 0.6), 0.0);
    let (row, _) = input_row(PHONE_ASPECT, false);
    assert!(
        (row.y0 - (INPUT_Y - INPUT_DROP)).abs() < 1e-6,
        "the desktop box moved to {}",
        row.y0,
    );
}

/// A player with no keyboard can both send a line and walk away
/// from one.
///
/// **The hole this closes**: the chat button on the glass opened a
/// box that could be typed into and neither sent nor abandoned.
/// Sending was `Enter` and leaving was `Escape`, and a phone has
/// neither -- an input method's action key is usually "Done" and
/// frequently sends nothing a game can read at all. The player's
/// own words were "there is nothing to send messages with".
#[test]
fn a_player_with_no_keyboard_can_both_send_a_line_and_leave_without_sending() {
    let mut chat = Chat::new();
    chat.open(Instant::now());
    chat.type_char('o');

    let (_, buttons) = input_row(PHONE_ASPECT, true);
    let (send, leave) = buttons.expect("a touch device gets buttons on the box");
    assert_eq!(
        chat.tapped(PHONE_ASPECT, true, (send.centre_x(), send.centre_y())),
        Some(Tap::Send),
    );
    assert_eq!(
        chat.tapped(PHONE_ASPECT, true, (leave.centre_x(), leave.centre_y())),
        Some(Tap::Leave),
    );
    // The rest of the row is the line itself, and a tap there is a
    // caret rather than nothing -- see `Tap::Caret`. What is still
    // nothing is a tap that misses the row altogether: the log
    // above it is read, not pressed.
    assert!(matches!(
        chat.tapped(PHONE_ASPECT, true, (-2.0, INPUT_Y)),
        Some(Tap::Caret(_)),
    ));
    assert_eq!(chat.tapped(PHONE_ASPECT, true, (-2.0, LOG_BOTTOM)), None);
}

/// The buttons are only there while there is a line to do something
/// with.
///
/// A control that answers a finger while it is not drawn is the
/// same fault as a button hit-tested through a shut wheel: the
/// player presses a piece of the world and something happens.
/// A tap on the line being typed puts the caret in it.
///
/// The same property the form fields are held to, on the one text
/// box that is used while the world has the screen: the hit-test
/// walks the same string at the same size through the same window
/// as the drawing, so a tap between two letters lands between those
/// two letters.
#[test]
fn a_tap_on_the_typed_line_puts_the_caret_where_it_was_aimed() {
    for aspect in [4.0f32 / 3.0, 16.0 / 9.0, PHONE_ASPECT] {
        for touch in [false, true] {
            let mut chat = Chat::new();
            chat.open(now());
            for c in "привет".chars() {
                chat.type_char(c);
            }
            let (typed, _) = input_row(aspect, touch);
            let left = typed.x0 + 0.010;
            let usable = typed.width() - 0.030;
            let text = chat.typed_text().to_string();
            let (from, to) = widgets::window(&text, text.len(), text_scale(), usable);
            assert_eq!((from, to), (0, text.len()), "the sample line did not fit");

            for (index, c) in text.char_indices() {
                let end = index + c.len_utf8();
                let x0 = left + widgets::measure(&text[..index], text_scale());
                let x1 = left + widgets::measure(&text[..end], text_scale());
                let y = typed.centre_y();
                assert_eq!(
                    chat.tapped(aspect, touch, (x0 + (x1 - x0) * 0.2, y)),
                    Some(Tap::Caret(index)),
                    "at aspect {aspect} a tap left of {c:?} missed",
                );
                assert_eq!(
                    chat.tapped(aspect, touch, (x0 + (x1 - x0) * 0.8, y)),
                    Some(Tap::Caret(end)),
                    "at aspect {aspect} a tap right of {c:?} missed",
                );
            }
        }
    }
}

/// ...and the caret that lands there is where the next character
/// goes.
#[test]
fn a_tapped_caret_is_where_the_next_character_is_typed() {
    let mut chat = Chat::new();
    chat.open(now());
    for c in "helo".chars() {
        chat.type_char(c);
    }
    let (typed, _) = input_row(1.78, false);
    let left = typed.x0 + 0.010;
    // Between the second and third letters.
    let x = left + widgets::measure("hel", text_scale()) - widgets::measure("l", text_scale()) * 0.2;
    let Some(Tap::Caret(at)) = chat.tapped(1.78, false, (x, typed.centre_y())) else {
        panic!("a tap on the line did not answer with a caret");
    };
    chat.place_caret(at);
    chat.type_char('l');
    assert_eq!(chat.typed_text(), "hello");
}

/// The buttons still win where they overlap the line.
///
/// They are drawn on top of the row, so a finger on one has to
/// reach the button rather than the text under it -- what is drawn
/// on top is what is pressed.
#[test]
fn the_send_button_still_beats_the_line_it_is_drawn_over() {
    let mut chat = Chat::new();
    chat.open(now());
    chat.type_char('o');
    let (_, buttons) = input_row(PHONE_ASPECT, true);
    let (send, leave) = buttons.expect("a touch device gets buttons");
    assert_eq!(
        chat.tapped(PHONE_ASPECT, true, (send.centre_x(), send.centre_y())),
        Some(Tap::Send),
    );
    assert_eq!(
        chat.tapped(PHONE_ASPECT, true, (leave.centre_x(), leave.centre_y())),
        Some(Tap::Leave),
    );
}

#[test]
fn a_shut_chat_box_has_no_buttons_to_press() {
    let chat = Chat::new();
    assert!(!chat.is_typing());
    let (_, buttons) = input_row(PHONE_ASPECT, true);
    let (send, _) = buttons.expect("the rectangles exist even when nothing is typed");
    assert_eq!(
        chat.tapped(PHONE_ASPECT, true, (send.centre_x(), send.centre_y())),
        None,
        "a closed box answered a finger",
    );
}

/// ...and they are not there at all where there is a keyboard.
///
/// Two buttons nobody presses are two pieces of the chat log
/// covered up, and a player with Enter under their finger presses
/// Enter.
#[test]
fn a_desktop_chat_box_keeps_its_whole_width_for_the_line() {
    let (typed, buttons) = input_row(PHONE_ASPECT, false);
    assert!(buttons.is_none(), "a keyboard was given buttons it does not need");
    let (touch_typed, _) = input_row(PHONE_ASPECT, true);
    assert!(
        typed.width() > touch_typed.width(),
        "the buttons cost nothing, so they are not where they are drawn",
    );
}

/// The line being typed never runs underneath the button that sends
/// it.
///
/// The buttons are taken out of the row's width rather than added
/// to it -- so the widget still occupies exactly `EXTENT` -- and
/// the text has to be measured against what is left, not against
/// the row. Measured against the row, the end of a long line is
/// drawn under the `>` and the caret with it, which is exactly the
/// thing `tail_that_fits` exists to prevent at the other end.
#[test]
fn the_line_being_typed_never_runs_under_the_button_that_sends_it() {
    for aspect in [1.33f32, 16.0 / 9.0, PHONE_ASPECT, 3.0] {
        let (typed, buttons) = input_row(aspect, true);
        let (send, leave) = buttons.expect("a touch device gets buttons");
        assert!(
            typed.x1 <= leave.x0,
            "at aspect {aspect} the text box reaches {} and the buttons start at {}",
            typed.x1,
            leave.x0,
        );
        assert!(leave.x1 <= send.x0, "the two buttons overlap at aspect {aspect}");
    }
}

/// Both buttons are at least a finger across.
///
/// **The one measure of a finger this game has**, and it is a
/// fraction of the screen rather than a count of pixels -- see
/// `widgets::FINGER`. The input box is 0.046 tall, a third of that:
/// buttons the height of the box would have been about four
/// millimetres on the phone this was reported from, which is a
/// button that is drawn and cannot be pressed.
#[test]
fn the_buttons_on_the_chat_box_are_at_least_a_finger_across() {
    for aspect in [1.33f32, 16.0 / 9.0, PHONE_ASPECT, 3.0] {
        let (_, buttons) = input_row(aspect, true);
        let (send, leave) = buttons.expect("a touch device gets buttons");
        for (name, rect) in [("send", send), ("leave", leave)] {
            assert!(
                rect.width() >= widgets::FINGER_SIDE - 1e-6
                    && rect.height() >= widgets::FINGER_SIDE - 1e-6,
                "the {name} button is {}x{} at aspect {aspect}, under a finger",
                rect.width(),
                rect.height(),
            );
        }
    }
}

use super::*;

fn now() -> Instant {
    Instant::now()
}

#[test]
fn naming_a_cairn_is_not_a_line_said_and_an_empty_name_is_still_an_answer() {
    let mut chat = Chat::new();
    chat.open_naming((4, 70, -9), "old", now());
    assert_eq!(chat.naming(), Some((4, 70, -9)));
    assert_eq!(chat.typed_text(), "old", "the box did not hold the name the cairn has");
    chat.set_typed_text("  the ford ");
    assert_eq!(chat.submit(), Some("the ford".to_string()));
    assert_eq!(chat.naming(), None);
    // Up does not bring a cairn's name back as a line to say.
    chat.open(now());
    chat.recall(1);
    assert_eq!(chat.typed_text(), "");
    chat.close();
    // Emptied and sent: the answer is "no name", not "nothing happened".
    chat.open_naming((0, 0, 0), "x", now());
    chat.set_typed_text("");
    assert_eq!(chat.submit(), Some(String::new()));
    // ...and leaving the box is leaving the name as it was.
    chat.open_naming((0, 0, 0), "x", now());
    chat.close();
    assert_eq!(chat.naming(), None);
}

#[test]
fn a_closed_box_refuses_a_line_an_input_method_offers() {
    // An Android input method is asked for its text once a frame
    // and answers whatever it last held, including after the box
    // has been closed. Taking that would reopen a chat line the
    // player had already sent or abandoned -- and `is_typing` is
    // what the rest of the game reads to decide who owns the
    // keyboard, so the box would be filled and invisible.
    let mut chat = Chat::new();
    chat.set_typed_text("hello");
    assert!(!chat.is_typing());
    assert_eq!(chat.typed_text(), "");
}

#[test]
fn a_line_handed_in_by_an_input_method_obeys_the_rules_typing_does() {
    // Same argument as `Menu::set_focused_text`: the glyph filter
    // and the length cap live in `type_char`, and a phone is where
    // an emoji keyboard is one tap away from the chat box.
    let mut chat = Chat::new();
    chat.open(now());
    chat.set_typed_text("привет 🙂");
    assert_eq!(chat.typed_text(), "привет ");
}

#[test]
fn typing_collects_printable_characters_only() {
    let mut chat = Chat::new();
    chat.open(Instant::now());
    for c in "hi \u{7}there\n".chars() {
        chat.type_char(c);
    }
    assert_eq!(chat.submit().as_deref(), Some("hi there"));
    assert!(!chat.is_typing(), "submitting left the box open");
}

#[test]
fn chat_speaks_every_alphabet_the_font_does() {
    // A player whose interface is in Russian can write it too; a
    // character with no glyph (here, CJK) is still refused rather
    // than sent as a box.
    let mut chat = Chat::new();
    chat.open(Instant::now());
    for c in "привет 你 świecie".chars() {
        chat.type_char(c);
    }
    assert_eq!(chat.submit().as_deref(), Some("привет  świecie"));
}

#[test]
fn nothing_is_typed_while_the_box_is_shut() {
    // Otherwise every letter of ordinary play accumulates in a line
    // that appears the moment the player opens chat.
    let mut chat = Chat::new();
    chat.type_char('w');
    chat.type_char('a');
    chat.open(Instant::now());
    assert_eq!(chat.submit(), None, "keys pressed while walking became a message");
}

#[test]
fn an_empty_line_says_nothing() {
    let mut chat = Chat::new();
    chat.open(Instant::now());
    assert_eq!(chat.submit(), None);
    chat.open(Instant::now());
    chat.type_char(' ');
    chat.type_char(' ');
    assert_eq!(chat.submit(), None, "whitespace was sent as a message");
}

#[test]
fn backspace_deletes_and_escape_throws_the_line_away() {
    let mut chat = Chat::new();
    chat.open(Instant::now());
    for c in "helloo".chars() {
        chat.type_char(c);
    }
    chat.edit(Edit::Backspace { word: false });
    assert!(chat.is_typing());
    chat.close();
    assert!(!chat.is_typing());
    chat.open(Instant::now());
    assert_eq!(chat.submit(), None, "a cancelled line came back");
}

#[test]
fn a_line_is_capped_at_what_the_server_will_keep() {
    // A message that arrives truncated is worse than one that could
    // not be typed: the player watches it send and sees it cut.
    let mut chat = Chat::new();
    chat.open(Instant::now());
    for _ in 0..(MAX_INPUT + 50) {
        chat.type_char('x');
    }
    let sent = chat.submit().expect("something");
    assert_eq!(sent.chars().count(), MAX_INPUT);
}

#[test]
fn the_log_keeps_the_most_recent_lines_and_drops_the_rest() {
    let mut chat = Chat::new();
    for i in 0..(HISTORY + 20) {
        chat.said("someone", false, &format!("line {i}"), now());
    }
    assert_eq!(chat.lines.len(), HISTORY);
    assert!(chat.lines.back().unwrap().text.contains(&format!("line {}", HISTORY + 19)));
}

#[test]
fn the_server_and_a_player_do_not_look_alike() {
    // A player called "server" must not be able to pass for one.
    let mut chat = Chat::new();
    chat.note("the world is saving", now());
    chat.said("server", false, "give me your things", now());
    let system = &chat.lines[0];
    let player = &chat.lines[1];
    assert_eq!(system.kind, Kind::System);
    assert_eq!(player.kind, Kind::Said);
    assert!(player.text.starts_with("<server>"), "{}", player.text);
}

#[test]
fn old_lines_fade_out_when_the_box_is_closed_and_not_while_it_is_open() {
    let mut chat = Chat::new();
    let long_ago = Instant::now() - FADE_AFTER - Duration::from_secs(5);
    chat.said("a", false, "old news", long_ago);
    let stale = Line {
        text: chat.lines[0].text.clone(),
        at: long_ago,
        kind: Kind::Said,
        stamp: 0,
    };

    assert_eq!(chat.opacity(&stale, Instant::now()), 0.0, "a stale line stayed up");
    chat.open(Instant::now());
    assert_eq!(
        chat.opacity(&stale, Instant::now()),
        1.0,
        "the log faded out while it was being read"
    );
}

/// Draws the chat window to a PNG, for looking at.
///
/// ```text
/// cargo test -p primitive_client --lib -- --ignored dump_the_chat
/// ```
#[test]
#[ignore = "diagnostic: writes a picture of the chat window"]
fn dump_the_chat_to_a_png() {
    const WIDTH: u32 = 1600;
    const HEIGHT: u32 = 900;

    let mut chat = Chat::new();
    let now = Instant::now();
    // Every kind of line, with the world's clock moving under them.
    // This is the half of the widget that cannot be checked any other
    // way: whether a reply, somebody talking and the player's own line
    // are actually told apart at a glance, or whether the colours have
    // quietly become one.
    chat.set_world_time(0.32);
    chat.note("connected to grim.example.net", now);
    chat.said("Shamkhan", false, "found a cave under the ridge", now);
    chat.set_world_time(0.55);
    chat.said("Ivan", false, "bring planks, mine went in the river", now);
    chat.note("Ivan fell from a great height", now);
    chat.set_world_time(0.71);
    chat.said("Shamkhan", true, "/give stone 4", now);
    chat.note("gave you 4 stone", now);
    chat.said("Shamkhan", true, "/players", now);
    chat.note("2 known player(s):", now);
    if std::env::var("PRIMITIVE_CHAT_OPEN").is_ok() {
        chat.open(Instant::now());
        // `PRIMITIVE_CHAT_LINE=/t` is how the command hint is
        // looked at: it only appears under a half-typed slash.
        for c in std::env::var("PRIMITIVE_CHAT_LINE")
            .unwrap_or_else(|_| "on my way with the planks".to_string())
            .chars()
        {
            chat.type_char(c);
        }
    }

    // **As a phone draws it**, which is the version with the send
    // and leave buttons on the box: they are the half of this
    // widget that cannot be checked any other way without a phone
    // in your hand, and this dump is the way it is looked at.
    let mut vertices = Vec::new();
    chat.build_into(
        FontAtlas::for_test(),
        WIDTH as f32 / HEIGHT as f32,
        true,
        Language::English,
        now,
        &mut vertices,
    );
    let path = std::env::var("PRIMITIVE_UI_DUMP")
        .unwrap_or_else(|_| "target/chat.png".to_string());
    widgets::dump_to_png(&vertices, WIDTH, HEIGHT, &path);
    println!("wrote {path}");
}

#[test]
fn the_key_moves_exactly_when_the_chat_does() {
    // Rebuilds are driven by this key -- see the UI block in `main`
    // -- so it has to hold still for an untouched log and move for
    // anything a player would see.
    let mut chat = Chat::new();
    let at = Instant::now();
    assert_eq!(chat.ui_key(at), chat.ui_key(at), "an idle key drifted");

    let quiet = chat.ui_key(at);
    chat.said("a", false, "hello", at);
    let spoken = chat.ui_key(at);
    assert_ne!(quiet, spoken, "a new line was invisible to the key");

    chat.open(at);
    let opened = chat.ui_key(at);
    assert_ne!(spoken, opened, "opening the box was invisible");
    chat.type_char('x');
    assert_ne!(opened, chat.ui_key(at), "typing was invisible");
}

#[test]
fn fading_is_reported_while_a_line_fades_and_not_after() {
    let mut chat = Chat::new();
    let now = Instant::now();
    chat.said("a", false, "hello", now);
    assert!(!chat.is_fading(now), "a fresh line claimed to be fading");

    let mid_fade = now + FADE_AFTER + Duration::from_millis(500);
    assert!(chat.is_fading(mid_fade), "a fading line went unreported");

    let long_gone = now + FADE_AFTER + Duration::from_secs(30);
    assert!(!chat.is_fading(long_gone), "a dead log kept forcing rebuilds");
}

#[test]
fn a_quiet_game_pays_nothing_for_chat() {
    // Asked once a frame. A game nobody is chatting in must not be
    // laying out a log it is not going to draw.
    let mut chat = Chat::new();
    assert!(!chat.has_anything_to_draw(Instant::now()));

    chat.said("a", false, "hello", Instant::now());
    assert!(chat.has_anything_to_draw(Instant::now()));

    // ...and once the last line has faded, back to nothing.
    //
    // **A note the server made, not something a person said.** A
    // faded line somebody spoke leaves the unread badge behind and
    // is therefore still worth drawing -- see the test below --
    // which is a deliberate exception to "a quiet game pays
    // nothing" rather than a hole in it: a game with a badge up is
    // not a quiet one.
    let mut stale = Chat::new();
    let long_ago = Instant::now() - FADE_AFTER - Duration::from_secs(5);
    stale.note("the world was saved", long_ago);
    assert!(!stale.has_anything_to_draw(Instant::now()));
    assert!(stale.build(FontAtlas::for_test(), 1.78, Instant::now()).is_empty());

    // Except with the box open, where the log is what is being read.
    stale.open(Instant::now());
    assert!(stale.has_anything_to_draw(Instant::now()));
}

/// Everything that has been said can be read, not just the last
/// twelve lines of it.
///
/// **The hole this closes.** The log kept its history and drew a
/// window onto the end of it, and there was no way to move the
/// window: the wheel changed what the player was holding, the
/// arrows did nothing, and a conversation that went past twelve
/// lines was gone. Two hundred lines with twelve reachable is not a
/// history, it is twelve lines and a leak.
#[test]
fn a_conversation_longer_than_the_window_can_still_be_read() {
    let mut chat = Chat::new();
    let now = now();
    for i in 0..40 {
        chat.said("someone", false, &format!("line {i}"), now);
    }
    chat.open(now);
    let mut out = Vec::new();
    chat.build_into(FontAtlas::for_test(), 1.78, false, Language::English, now, &mut out);

    let bottom = fingerprint(&chat, now);
    chat.scroll_by(5);
    assert_eq!(chat.scroll, 5, "the wheel did not move the log");
    assert_ne!(bottom, fingerprint(&chat, now), "the log was scrolled and did not move");

    // ...and it stops at its own oldest row rather than scrolling
    // into blank space above it, which is the failure every list in
    // this game is held to not having.
    for _ in 0..500 {
        chat.scroll_by(1);
    }
    let far = chat.scroll;
    assert!(far > 0 && far < 500, "the log overscrolled to {far}");
    for _ in 0..500 {
        chat.scroll_by(-1);
    }
    assert_eq!(chat.scroll, 0, "the log would not come back to the newest line");
}

/// A shut log is not scrolled, because out there the wheel is what
/// changes the block in the player's hand.
#[test]
fn a_shut_log_leaves_the_wheel_to_the_hotbar() {
    let mut chat = Chat::new();
    for i in 0..40 {
        chat.said("someone", false, &format!("line {i}"), now());
    }
    chat.scroll_by(3);
    assert_eq!(chat.scroll, 0, "a shut log took the wheel off the hotbar");
}

/// A line arriving while the log is scrolled up does not slide it.
///
/// The player is reading something. A log that jumps a row every
/// time anybody speaks is a log you cannot finish a sentence in --
/// and in a fight, which is when the log fills fastest, it would be
/// unreadable exactly when it mattered.
#[test]
fn a_new_line_does_not_move_the_log_out_from_under_a_reader() {
    let mut chat = Chat::new();
    let now = now();
    for i in 0..40 {
        chat.said("someone", false, &format!("line {i}"), now);
    }
    chat.open(now);
    let mut out = Vec::new();
    chat.build_into(FontAtlas::for_test(), 1.78, false, Language::English, now, &mut out);
    chat.scroll_by(4);

    // The offset is kept in rows *from the bottom*, so holding the
    // view still means moving it: one more row arrived underneath.
    // Nothing in this log wraps, so a row is a line and the index
    // of the line at the bottom of the window is the arithmetic
    // below.
    let looking_at = chat.lines.len() - 1 - chat.scroll;
    chat.said("someone", false, "and another thing", now);
    assert_eq!(
        chat.lines.len() - 1 - chat.scroll,
        looking_at,
        "the line the reader was looking at moved when somebody spoke",
    );
}

/// The three kinds of line are three different colours.
///
/// There were four: a refusal had a red of its own. Refusals left the log
/// for the HUD's banner, because a log of one's own mistakes buried the
/// conversation, and what a player reads back here is people and
/// the server's replies -- which still must not look like each other.
#[test]
fn a_shut_log_draws_no_box_behind_its_lines_and_names_the_speaker_in_the_accent() {
    let now = now();
    let mut chat = Chat::new();
    chat.said("Ada", false, "the copper is in the hills", now);
    let mut v = Vec::new();
    chat.build_into(crate::engine::texture::FontAtlas::for_test(), 16.0 / 9.0, false, Language::English, now, &mut v);
    assert!(
        !v.iter().any(|vertex| vertex.tint == PLATE_OPEN),
        "a shut log still stands its lines on a panel"
    );
    assert!(v.iter().any(|vertex| vertex.tint == name_ink()), "the speaker's name is not in the accent");
    assert!(v.iter().any(|vertex| vertex.tint == SHADOW), "the letters have no shadow to read by over snow");
    assert_eq!(name_end("<Ada> hi"), Some(5));
    assert_eq!(name_end("<3 you"), None);
}

#[test]
fn the_kinds_of_line_are_told_apart_by_their_ink() {
    assert_ne!(Kind::System.colour(), Kind::Said.colour());
    assert_ne!(Kind::Mine.colour(), Kind::Said.colour());
    assert_ne!(Kind::Mine.colour(), Kind::System.colour());

    let now = now();
    let mut reply = Chat::new();
    reply.note("gave you 4 stone", now);
    let mut spoken = Chat::new();
    spoken.said("Shamkhan", false, "gave you 4 stone", now);
    assert_ne!(
        fingerprint_colours(&reply, now),
        fingerprint_colours(&spoken, now),
        "the server's reply is drawn in the same ink as a person",
    );
}

/// A player's own line is told apart from everybody else's by the
/// id on the wire, not by the name printed in it.
#[test]
fn two_players_with_one_name_do_not_share_a_colour() {
    let mut chat = Chat::new();
    let now = now();
    chat.said("Ivan", true, "mine", now);
    chat.said("Ivan", false, "not mine", now);
    assert_eq!(chat.lines[0].kind, Kind::Mine);
    assert_eq!(chat.lines[1].kind, Kind::Said);
}

/// Things said while nobody was reading are counted, and the count
/// outlives the fade.
///
/// A line is off the glass twelve seconds after it arrives whether
/// or not anybody saw it. Without a badge the whole of a
/// conversation can happen behind a player's back with nothing left
/// on screen to say that it did.
#[test]
fn what_was_said_while_nobody_was_looking_is_counted() {
    let mut chat = Chat::new();
    let long_ago = Instant::now() - FADE_AFTER - Duration::from_secs(5);
    chat.said("someone", false, "are you there", long_ago);
    chat.said("someone", false, "hello?", long_ago);
    assert_eq!(chat.unread(), 2);
    // Faded out entirely, and still worth drawing -- the badge is
    // the only thing left saying it happened.
    assert!(chat.has_anything_to_draw(Instant::now()));
    assert!(!chat.build(FontAtlas::for_test(), 1.78, Instant::now()).is_empty());

    chat.open(Instant::now());
    assert_eq!(chat.unread(), 0, "opening the box did not count as reading it");
}

/// The server's own notices are not counted as unread.
///
/// Counting them would put a permanent badge on every singleplayer
/// world from the first second: the only thing that ever speaks
/// there is the server saying somebody joined, and a badge that is
/// always on is a badge nobody looks at.
#[test]
fn a_singleplayer_world_never_wears_an_unread_badge() {
    let mut chat = Chat::new();
    let now = now();
    chat.note("player joined", now);
    chat.note("the world was saved", now);
    assert_eq!(chat.unread(), 0);
}

/// A line is stamped with the world's clock at the moment it
/// arrives, not at the moment it is drawn.
///
/// Drawn-time would stamp the whole log with whatever time it is
/// now, which is a timestamp that is right once and wrong for every
/// line above it.
#[test]
fn a_line_carries_the_time_it_was_said_and_not_the_time_it_is_read() {
    let mut chat = Chat::new();
    chat.set_world_time(0.25); // six in the morning
    chat.said("someone", false, "morning", now());
    chat.set_world_time(0.75); // six in the evening
    chat.said("someone", false, "evening", now());
    assert_eq!(clock(chat.lines[0].stamp), "06:00");
    assert_eq!(clock(chat.lines[1].stamp), "18:00");
    // ...and nothing a clock can be handed produces a time that is
    // not a time.
    for t in [-3.5f32, 0.0, 0.999_999, 1.0, 7.25, f32::NAN, f32::INFINITY] {
        chat.set_world_time(t);
        let text = clock(chat.world_minutes);
        assert_eq!(text.len(), 5, "time_of_day {t} produced {text:?}");
        assert!(chat.world_minutes < 24 * 60, "time_of_day {t} left the day");
    }
}

/// Typing a slash offers the commands, and the list is the server's
/// own.
///
/// A copy of the command names here would be a second table with
/// nothing keeping it honest -- and the first command anybody added
/// would be missing from exactly one of the two. See
/// `Chat::command_hint`.
#[test]
fn a_slash_offers_the_commands_the_server_actually_has() {
    let mut chat = Chat::new();
    chat.open(now());
    assert!(chat.command_hint().is_empty(), "an empty box offered commands");

    chat.type_char('/');
    assert!(!chat.command_hint().is_empty(), "a slash offered nothing");
    assert!(chat.command_hint().len() <= HINT_ROWS);

    for c in "ti".chars() {
        chat.type_char(c);
    }
    let narrowed = chat.command_hint();
    assert!(
        narrowed.iter().all(|line| line.starts_with("/time")),
        "typing /ti offered {narrowed:?}",
    );

    // Once there is an argument the hint is the usage line for the
    // one command being typed, not a list to choose from.
    chat.type_char('m');
    chat.type_char('e');
    chat.type_char(' ');
    assert!(
        chat.command_hint().iter().all(|line| line.starts_with("/time")),
        "an argument widened the hint again",
    );

    // ...and ordinary talk is not a command.
    let mut talking = Chat::new();
    talking.open(now());
    for c in "hello there".chars() {
        talking.type_char(c);
    }
    assert!(talking.command_hint().is_empty());
}

/// The hint never costs more of the log than it is worth, and never
/// pushes anything off the bottom of the widget.
#[test]
fn the_command_hint_takes_its_rows_out_of_the_log_and_not_the_screen() {
    let mut plain = Chat::new();
    let mut hinting = Chat::new();
    let now = now();
    for i in 0..40 {
        plain.said("someone", false, &format!("line {i}"), now);
        hinting.said("someone", false, &format!("line {i}"), now);
    }
    plain.open(now);
    hinting.open(now);
    hinting.type_char('/');

    let bottom = |chat: &Chat| {
        let mut out = Vec::new();
        chat.build_into(FontAtlas::for_test(), 1.78, false, Language::English, now, &mut out);
        let top = out.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
        let low = out.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
        (low, top)
    };
    let (plain_low, plain_top) = bottom(&plain);
    let (hint_low, hint_top) = bottom(&hinting);
    assert!(
        hint_low >= plain_low - 1e-4 && hint_top <= plain_top + 1e-4,
        "the hint grew the widget: {hint_low}..{hint_top} against {plain_low}..{plain_top}",
    );
}

/// The arrow keys bring back what was sent, and stop at both ends.
#[test]
fn the_arrows_bring_back_a_command_that_was_mistyped() {
    let mut chat = Chat::new();
    for line in ["/tp 812 74 -1290", "hello", "/time noon"] {
        chat.open(now());
        for c in line.chars() {
            chat.type_char(c);
        }
        assert_eq!(chat.submit().as_deref(), Some(line));
    }

    chat.open(now());
    chat.recall(-1);
    assert_eq!(chat.typed_text(), "/time noon");
    chat.recall(-1);
    assert_eq!(chat.typed_text(), "hello");
    chat.recall(-1);
    assert_eq!(chat.typed_text(), "/tp 812 74 -1290");
    // The front of the list is a wall, not a loop: a player holding
    // Up expects to arrive at the oldest line and stay there.
    chat.recall(-1);
    assert_eq!(chat.typed_text(), "/tp 812 74 -1290");

    chat.recall(1);
    chat.recall(1);
    assert_eq!(chat.typed_text(), "/time noon");
    // ...and walking off the end empties the box, which is how you
    // get a blank line back without pressing Escape and losing the
    // box with it.
    chat.recall(1);
    assert_eq!(chat.typed_text(), "");
}

/// Saying the same thing twice running is one entry in the recall,
/// not two.
///
/// Repeating yourself is common; pressing Up past three copies of
/// one command is not something anybody wants to do.
#[test]
fn the_same_line_twice_is_remembered_once() {
    let mut chat = Chat::new();
    for _ in 0..3 {
        chat.open(now());
        for c in "/list".chars() {
            chat.type_char(c);
        }
        chat.submit();
    }
    assert_eq!(chat.sent.len(), 1);
}

/// Typing after recalling a line leaves the recall behind.
///
/// Otherwise the next Up walks on from wherever the player had got
/// to and silently throws away what they had just written.
#[test]
fn editing_a_recalled_line_makes_it_the_players_own() {
    let mut chat = Chat::new();
    chat.open(now());
    for c in "/list".chars() {
        chat.type_char(c);
    }
    chat.submit();
    chat.open(now());
    chat.recall(-1);
    chat.type_char('s');
    assert_eq!(chat.typed_text(), "/lists");
    chat.recall(-1);
    assert_eq!(chat.typed_text(), "/list", "the walk did not start again from the end");
}

/// An open log wraps a long line instead of cutting it off.
///
/// A cut sentence in a shut log can be read by opening it. A cut
/// sentence in an *open* one cannot be read at all -- there is
/// nothing to scroll sideways.
#[test]
fn an_open_log_wraps_a_long_line_and_a_shut_one_does_not() {
    let mut chat = Chat::new();
    let now = now();
    chat.said("someone", false, &"a very long sentence ".repeat(12), now);
    let shut = chat.rows(1.5, false, now);
    assert_eq!(shut.len(), 1, "a shut log wrapped a line it should have cut");

    chat.open(now);
    // The clock is a setting now, and off; this is about where it
    // goes when it is on.
    chat.show_stamps(true);
    let open = chat.rows(1.5, true, now);
    assert!(open.len() > 1, "an open log cut a line it should have wrapped");
    // Only the first row of a wrapped line carries the clock, so
    // the timestamps stay a column.
    assert_eq!(open.iter().filter(|row| row.stamped).count(), 1);
    // ...and they are in drawing order, which is bottom-up: the
    // stamped row is the topmost, so it comes last.
    assert!(open.last().is_some_and(|row| row.stamped));
}

/// A fingerprint of where the chat draws, for the tests above.
fn fingerprint(chat: &Chat, now: Instant) -> Vec<u64> {
    let mut out = Vec::new();
    chat.build_into(FontAtlas::for_test(), 1.78, false, Language::English, now, &mut out);
    out.iter()
        .flat_map(|v| {
            [
                (v.position[0] * 10_000.0) as i64 as u64,
                (v.position[1] * 10_000.0) as i64 as u64,
                (v.uv[0] * 10_000.0) as i64 as u64,
            ]
        })
        .collect()
}

/// ...and of what colour it draws in.
fn fingerprint_colours(chat: &Chat, now: Instant) -> Vec<u64> {
    let mut out = Vec::new();
    chat.build_into(FontAtlas::for_test(), 1.78, false, Language::English, now, &mut out);
    out.iter()
        .flat_map(|v| v.tint.map(|c| (c * 10_000.0) as i64 as u64))
        .collect()
}

#[test]
fn the_caret_blinks() {
    // It blinked against `now.elapsed()` -- time since the instant
    // passed *in*, which is microseconds -- so it was simply always
    // on, and an empty box looked like one that was not listening.
    let mut chat = Chat::new();
    let opened = Instant::now();
    chat.open(opened);
    let count = |at: Instant| {
        chat.build(FontAtlas::for_test(), 1.78, at).len()
    };
    let on = count(opened + Duration::from_millis(100));
    let off = count(opened + Duration::from_millis(700));
    assert!(on > off, "the caret never goes out ({on} vs {off})");
    assert_eq!(
        count(opened + Duration::from_millis(1_100)),
        on,
        "the caret never comes back"
    );
}

#[test]
fn a_closed_chat_with_nothing_in_it_draws_nothing() {
    let chat = Chat::new();
    assert!(chat.build(FontAtlas::for_test(), 1.78, now()).is_empty());
}

#[test]
fn an_open_chat_draws_its_box_even_when_empty() {
    let mut chat = Chat::new();
    chat.open(Instant::now());
    assert!(!chat.build(FontAtlas::for_test(), 1.78, now()).is_empty());
}

#[test]
fn the_widget_stays_off_the_hotbar_and_inside_the_window() {
    let mut chat = Chat::new();
    chat.open(Instant::now());
    for i in 0..VISIBLE_OPEN + 4 {
        chat.said("talker", false, &format!("message number {i} with some length"), now());
    }
    for c in "typing something quite long into the box".chars() {
        chat.type_char(c);
    }
    // **And with the buttons on it.** They are floored at a
    // finger, which is three times the height of the box they sit
    // beside, so they stand proud of it in both directions -- and
    // the hotbar is right underneath.
    for (aspect, touch) in [1.0f32, 1.78, 2.4, PHONE_ASPECT]
        .into_iter()
        .flat_map(|aspect| [(aspect, false), (aspect, true)])
    {
        let mut vertices = Vec::new();
        chat.build_into(
            FontAtlas::for_test(),
            aspect,
            touch,
            Language::English,
            now(),
            &mut vertices,
        );
        let (mut left, mut right) = (f32::MAX, f32::MIN);
        let mut lowest = f32::MAX;
        for v in &vertices {
            left = left.min(v.position[0]);
            right = right.max(v.position[0]);
            lowest = lowest.min(v.position[1]);
        }
        assert!(left >= -aspect - 1e-3, "chat ran off the left edge at aspect {aspect}");
        assert!(right <= aspect + 1e-3, "chat ran off the right edge at aspect {aspect}");
        assert!(
            lowest > crate::ui::hotbar::BOTTOM + crate::ui::hotbar::SLOT,
            "chat overlaps the hotbar at aspect {aspect} (touch: {touch})"
        );
    }
}

/// An open chat with `n` lines said in it, for the tests below.
fn a_long_log(n: usize) -> Chat {
    let mut chat = Chat::new();
    for i in 0..n {
        chat.said("someone", false, &format!("line {i}"), now());
    }
    chat.open(now());
    // `max_scroll` is what the last frame drew; a log nobody has
    // drawn cannot be scrolled, which is the rule and not a bug.
    let mut out = Vec::new();
    chat.build_into(FontAtlas::for_test(), 1.78, false, Language::English, now(), &mut out);
    chat
}

/// Page Up and Page Down move the log a page at a time, keep a row
/// or two of the page before in sight, and stop at both ends.
#[test]
fn the_page_keys_move_the_log_a_page_and_stop_at_its_ends() {
    let mut chat = a_long_log(60);
    chat.page(true);
    assert_eq!(chat.scroll as i32, PAGE, "Page Up did not move a page");
    assert!(PAGE < VISIBLE_OPEN as i32, "a page jumps past what was on screen");
    for _ in 0..50 {
        chat.page(true);
    }
    assert_eq!(chat.scroll, chat.max_scroll.get(), "Page Up overshot the oldest row");
    for _ in 0..50 {
        chat.page(false);
    }
    assert_eq!(chat.scroll, 0, "Page Down did not come back to the newest line");
}

/// **Tab finishes a name, and pressed again walks to the next one** --
/// with Shift, back again. Case is the candidate's: the server knows
/// `Ada`, not `ada`.
#[test]
fn tab_finishes_a_players_name_and_walks_on_to_the_next() {
    let mut chat = Chat::new();
    for name in ["Ada", "Adam", "Borys"] {
        chat.know_name(name);
    }
    chat.open(now());
    for c in "hi ad".chars() {
        chat.type_char(c);
    }
    chat.complete(false);
    assert_eq!(chat.typed_text(), "hi Ada");
    chat.complete(false);
    assert_eq!(chat.typed_text(), "hi Adam", "the second Tab did not walk on");
    chat.complete(false);
    assert_eq!(chat.typed_text(), "hi Ada", "the walk does not come round");
    chat.complete(true);
    assert_eq!(chat.typed_text(), "hi Adam", "Shift+Tab did not walk back");

    // One answer is a finished word: the space after it is where the
    // next thing typed goes.
    let mut chat = Chat::new();
    chat.know_name("Borys");
    chat.open(now());
    for c in "/tp b".chars() {
        chat.type_char(c);
    }
    chat.complete(false);
    assert_eq!(chat.typed_text(), "/tp Borys ");
    assert_eq!(chat.input.as_ref().map(TextField::caret), Some("/tp Borys ".len()));

    // ...and a player who left is not offered.
    chat.forget_name("Borys");
    chat.open(now());
    chat.type_char('b');
    chat.complete(false);
    assert_eq!(chat.typed_text(), "b", "a name that left was still finished");
}

/// At the start of a `/` line, Tab finishes the command -- from the
/// server's own table, as the hint is.
#[test]
fn tab_at_the_start_of_a_slash_line_finishes_a_command() {
    let mut chat = Chat::new();
    chat.open(now());
    for c in "/wh".chars() {
        chat.type_char(c);
    }
    chat.complete(false);
    assert_eq!(chat.typed_text(), "/where ", "a unique command was not finished");
    assert!(command_names().contains(&"/tp".to_string()));
    assert!(command_names().iter().all(|name| name.starts_with('/')));

    // A word typed in the middle of a sentence is not a command, and
    // nothing typed at all offers nothing.
    let mut chat = Chat::new();
    chat.know_name("Ada");
    chat.open(now());
    for c in "say ".chars() {
        chat.type_char(c);
    }
    chat.complete(false);
    assert_eq!(chat.typed_text(), "say ", "an empty word was finished with somebody's name");
}

/// Ctrl+C takes the selection and leaves the line, Ctrl+X takes it out,
/// Ctrl+V puts text back in where the caret is.
#[test]
fn copy_cut_and_paste_move_the_selection_and_nothing_else() {
    let mut chat = Chat::new();
    chat.open(now());
    assert_eq!(chat.copied(), None, "an empty box had something to copy");
    for c in "bring planks".chars() {
        chat.type_char(c);
    }
    assert_eq!(chat.copied(), None, "nothing was selected and something was copied");
    chat.edit(Edit::Move { motion: Motion::WordLeft, extend: true });
    assert_eq!(chat.copied().as_deref(), Some("planks"));
    assert_eq!(chat.typed_text(), "bring planks", "copying changed the line");
    assert_eq!(chat.cut().as_deref(), Some("planks"));
    assert_eq!(chat.typed_text(), "bring ");
    chat.paste("flint\nand  stone");
    assert_eq!(chat.typed_text(), "bring flint and stone", "a pasted line break was not a space");
}

/// A paste obeys what typing obeys: the cap, and the font.
#[test]
fn a_paste_is_held_to_the_rules_typing_is() {
    let mut chat = Chat::new();
    chat.open(now());
    chat.paste(&"x".repeat(MAX_INPUT * 2));
    assert_eq!(chat.typed_text().chars().count(), MAX_INPUT, "a paste ran past the cap");
    let mut chat = Chat::new();
    chat.open(now());
    chat.paste("a\u{2603}b");
    assert_eq!(chat.typed_text(), "ab", "a paste put in a character the font cannot draw");
    // ...and nothing goes into a shut box.
    let mut shut = Chat::new();
    shut.paste("hello");
    assert_eq!(shut.typed_text(), "");
}

/// Long lines wrap at spaces, and a word longer than a row is cut
/// rather than run off the panel.
#[test]
fn a_long_line_wraps_at_spaces_and_a_word_longer_than_a_row_is_cut() {
    assert_eq!(wrap_columns("the copper is in the hills", 10), ["the copper", "is in the", "hills"]);
    let link = "https://example.net/a/very/long/path";
    let rows = wrap_columns(&format!("see {link} now"), 12);
    assert!(rows.iter().all(|row| row.chars().count() <= 12), "a row is longer than the panel: {rows:?}");
    assert_eq!(rows.concat().replace(' ', ""), format!("see{link}now"), "the wrap lost or gained a character");
    assert_eq!(rows[0], "see", "the long word was not started on a row of its own");
    assert_eq!(wrap_columns("", 10), [""]);
    assert_eq!(wrap_columns("щщщщщ", 2), ["щщ", "щщ", "щ"], "a Cyrillic word was cut in bytes");
}

/// **Every row of an open log is inside its panel**, at every window
/// shape and on a phone -- the wrap and the drawing agree on how wide
/// a row is, and neither runs under the scroll bar or its buttons.
#[test]
fn every_open_row_stays_inside_the_panel_and_clear_of_the_scroll_column() {
    for touch in [false, true] {
        for aspect in [1.0f32, 1.78, PHONE_ASPECT] {
            let mut chat = Chat::new();
            chat.said("Borys", false, &format!("{} {}", "anyone seen a boar near the tannery?".repeat(4), "x".repeat(200)), now());
            chat.open(now());
            let frame = log_frame(aspect, touch);
            let left = -aspect + 0.03;
            for row in chat.rows(frame.text_width, true, now()) {
                let right = left + widgets::ink_width(&row.text, text_scale());
                assert!(right <= frame.track.x0, "{:?} runs under the scroll column at {aspect} (touch {touch})", row.text);
                if let Some((older, newer)) = frame.buttons {
                    assert!(right <= older.x0 && right <= newer.x0, "a row runs under a scroll button");
                }
            }
        }
    }
}

/// **The phone's scroll buttons are pressed where they are drawn**,
/// are a finger across, and stand clear of the send button under them.
#[test]
fn the_phone_scroll_buttons_are_pressed_where_they_are_drawn() {
    let chat = a_long_log(60);
    let frame = log_frame(PHONE_ASPECT, true);
    let (older, newer) = frame.buttons.expect("a phone has scroll buttons");
    let (_, sending) = input_row(PHONE_ASPECT, true);
    let (send, leave) = sending.expect("a phone has send buttons");
    for button in [older, newer] {
        assert!(button.width() >= widgets::FINGER_SIDE - 1e-6 && button.height() >= widgets::FINGER_SIDE - 1e-6);
        for other in [send, leave] {
            let apart = button.x1 <= other.x0 || other.x1 <= button.x0 || button.y1 <= other.y0 || other.y1 <= button.y0;
            assert!(apart, "a scroll button overlaps the box's own buttons");
        }
    }
    assert!(newer.y1 <= older.y0, "the two scroll buttons overlap");

    // Drawn there: the plate of each is a quad at exactly its rectangle.
    let mut out = Vec::new();
    chat.build_into(FontAtlas::for_test(), PHONE_ASPECT, true, Language::English, now(), &mut out);
    for button in [older, newer] {
        let drawn = out.chunks(6).any(|quad| {
            quad.iter().all(|v| v.tint == INPUT_PLATE)
                && (quad.iter().map(|v| v.position[0]).fold(f32::MAX, f32::min) - button.x0).abs() < 1e-5
                && (quad.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max) - button.y1).abs() < 1e-5
        });
        assert!(drawn, "a scroll button is not drawn where it is pressed");
    }

    // ...and pressed there, which moves the log.
    let at = |r: Rect| (r.centre_x(), r.centre_y());
    assert_eq!(chat.tapped(PHONE_ASPECT, true, at(older)), Some(Tap::Older));
    assert_eq!(chat.tapped(PHONE_ASPECT, true, at(newer)), Some(Tap::Newer));
    assert_eq!(log_frame(1.78, false).buttons, None, "a desktop grew a phone's buttons");
    let mut chat = chat;
    chat.scroll_by(TAP_STEP);
    assert_eq!(chat.scroll as i32, TAP_STEP);
}

/// The scroll bar's thumb is at the bottom of its groove for the newest
/// lines and at the top for the oldest, and there is none when the
/// whole log is on screen.
#[test]
fn the_thumb_says_which_end_of_the_log_is_on_screen() {
    let track = Rect::new(0.0, 0.0, 0.01, 1.0);
    assert_eq!(thumb(track, 5, 11, 0), None, "a log that fits wears a thumb");
    let newest = thumb(track, 100, 10, 0).expect("a long log has a thumb");
    let oldest = thumb(track, 100, 10, 90).expect("a long log has a thumb");
    assert!(newest.y0.abs() < 1e-6, "the newest page is not at the bottom");
    assert!((oldest.y1 - 1.0).abs() < 1e-6, "the oldest page is not at the top");
    assert!((newest.height() - 0.1).abs() < 1e-6, "the thumb is not the share on screen");
}

/// The clock in front of a line is the setting's, and off by default.
#[test]
fn the_clock_is_drawn_only_when_the_setting_asks_for_it() {
    let mut chat = Chat::new();
    chat.set_world_time(0.5);
    chat.said("someone", false, "noon", now());
    chat.open(now());
    assert!(chat.rows(1.5, true, now()).iter().all(|row| !row.stamped), "a clock with the setting off");
    let without = fingerprint(&chat, now());
    chat.show_stamps(true);
    assert!(chat.rows(1.5, true, now()).iter().any(|row| row.stamped), "no clock with the setting on");
    assert_ne!(without, fingerprint(&chat, now()), "turning the clock on drew nothing new");
    assert!(!crate::settings::ClientSettings::default().chat_timestamps, "the clock is on by default");
}

/// Lines fade ten seconds after they arrive with the box shut, and
/// every one of them is back while it is open.
#[test]
fn a_shut_log_fades_in_ten_seconds_and_an_open_one_shows_everything() {
    assert_eq!(FADE_AFTER, Duration::from_secs(10));
    let mut chat = Chat::new();
    let then = Instant::now();
    chat.note("hello", then);
    let later = then + FADE_AFTER + Duration::from_secs_f32(FADE_LENGTH + 1.0);
    assert!(!chat.has_anything_to_draw(later), "a shut line did not fade");
    chat.open(later);
    assert!(chat.has_anything_to_draw(later));
    assert_eq!(chat.rows(1.5, true, later).len(), 1, "an open log hid a faded line");
}

