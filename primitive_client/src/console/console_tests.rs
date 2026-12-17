use std::time::Instant;

use super::commands::{self, Game};
use super::draw;
use super::*;
use crate::platform::Text;
use crate::settings::ClientSettings;
use crate::ui::menu::Setting;
use crate::ui::widgets::Layout;

/// A game made of settings and a list of what was sent: what the console's
/// commands are tested against without a window or a server.
#[derive(Default)]
struct Desk {
    settings: ClientSettings,
    sent: Vec<String>,
    applied: u32,
    in_world: bool,
}

impl Game for Desk {
    fn settings(&mut self) -> &mut ClientSettings {
        &mut self.settings
    }
    fn settings_changed(&mut self) {
        self.applied += 1;
    }
    fn send_command(&mut self, line: &str) -> Result<(), String> {
        if !self.in_world {
            return Err("not in a world".into());
        }
        self.sent.push(line.to_owned());
        Ok(())
    }
}

fn text(s: &str) -> Text {
    s.chars().collect()
}

/// Presses `key` with `typed` as its text, on a console that is enabled.
fn press(console: &mut Console, key: Option<Key>, typed: &str) -> Keyed {
    console.key(true, key, text(typed), true, false, false, false, false, Instant::now())
}

/// Types `line` a character at a time, as keystrokes.
fn type_line(console: &mut Console, line: &str) {
    for c in line.chars() {
        press(console, None, &c.to_string());
    }
}

/// Runs whatever is queued to the end.
fn settle(console: &mut Console, desk: &mut Desk) {
    for _ in 0..100 {
        commands::step(console, desk, 1.0 / 60.0);
        if !console.machine.busy() {
            break;
        }
    }
}

fn replies(console: &Console) -> Vec<String> {
    console.state.log.iter().filter(|l| l.kind != Kind::Printed).map(|l| l.text.clone()).collect()
}

#[test]
fn the_console_key_opens_and_shuts_it_and_never_types_its_own_letter() {
    let mut console = Console::new();
    // On a Russian layout the key types `ё`, on an English one a backquote.
    assert_eq!(press(&mut console, Some(Key::Backquote), "ё"), Keyed::Opened);
    assert!(console.is_open());
    assert_eq!(console.typed_text(), "");
    type_line(&mut console, "вид");
    assert_eq!(press(&mut console, Some(Key::Backquote), "`"), Keyed::Closed);
    assert_eq!(console.typed_text(), "вид", "the key that shut it typed nothing either");
}

#[test]
fn a_shortcut_on_a_russian_layout_selects_the_line_without_adding_its_letter() {
    let mut console = Console::new();
    press(&mut console, Some(Key::Backquote), "`");
    type_line(&mut console, "берег");
    console.key(true, Some(Key::KeyA), text("ф"), true, false, false, true, false, Instant::now());
    assert_eq!(console.state.input.selected_text(), Some("берег"));
}

#[test]
fn switched_off_the_key_is_the_worlds() {
    let mut console = Console::new();
    let keyed = console.key(false, Some(Key::Backquote), text("`"), true, false, false, false, false, Instant::now());
    assert_eq!(keyed, Keyed::Passed);
    assert!(!console.is_open());
}

#[test]
fn cyrillic_typed_through_the_keyboard_path_reaches_the_line() {
    let mut console = Console::new();
    press(&mut console, Some(Key::Backquote), "ё");
    type_line(&mut console, "echo привет");
    assert_eq!(console.typed_text(), "echo привет");
}

#[test]
fn a_typed_view_goes_through_the_settings_and_is_applied_once() {
    let mut console = Console::new();
    let mut desk = Desk::default();
    press(&mut console, Some(Key::Backquote), "`");
    type_line(&mut console, "view 8");
    press(&mut console, Some(Key::Enter), "\r");
    settle(&mut console, &mut desk);
    assert_eq!(desk.settings.render_distance_chunks, 8);
    assert_eq!(desk.applied, 1);
    assert!(replies(&console).contains(&"view = 8".to_string()), "{:?}", replies(&console));
}

#[test]
fn a_number_past_the_menus_clamp_lands_where_the_menu_would_hold_it() {
    let mut desk = Desk::default();
    let mut menu = desk.settings.clone();
    let view = commands::cvar("view").unwrap();
    view.write(&mut desk.settings, "100000").unwrap();
    menu.render_distance_chunks = 100_000;
    menu.sanitize();
    assert_eq!(desk.settings.render_distance_chunks, menu.render_distance_chunks);
}

#[test]
fn every_stepped_setting_reaches_every_value_the_menu_steps_through() {
    let start = ClientSettings::default();
    for cvar in commands::CVARS {
        // The values the console offers, written one by one from the
        // default, each read back as itself.
        let described = cvar.describe(&start);
        let Some(row) = described.split_once("   (").map(|(_, rest)| rest.trim_end_matches(')').to_string()) else {
            continue;
        };
        for value in row.split(' ') {
            let mut settings = start.clone();
            cvar.write(&mut settings, value).unwrap_or_else(|e| panic!("{}: {e}", cvar.name));
            assert_eq!(cvar.read(&settings), value, "{} {value}", cvar.name);
        }
    }
}

#[test]
fn msaa_set_from_the_console_is_what_the_menus_step_would_leave() {
    let mut console_side = ClientSettings::default();
    let mut menu_side = console_side.clone();
    commands::cvar("msaa").unwrap().write(&mut console_side, "2x").unwrap();
    while menu_side.msaa != 2 {
        let before = menu_side.msaa;
        Setting::Msaa.step(&mut menu_side, if before < 2 { 1 } else { -1 });
        assert_ne!(menu_side.msaa, before, "the menu cannot reach 2");
    }
    assert_eq!(toml::to_string(&console_side).unwrap(), toml::to_string(&menu_side).unwrap());
}

#[test]
fn a_value_a_row_does_not_have_is_refused_with_the_row() {
    let mut settings = ClientSettings::default();
    let error = commands::cvar("msaa").unwrap().write(&mut settings, "3").unwrap_err();
    assert!(error.starts_with("msaa is one of: 1 2 4 8"), "{error}");
}

#[test]
fn the_worlds_commands_go_to_the_server_as_chat_commands() {
    let mut console = Console::new();
    let mut desk = Desk { in_world: true, ..Desk::default() };
    console.run("time noon; give flint 3; server weather rain", "console");
    settle(&mut console, &mut desk);
    assert_eq!(desk.sent, vec!["/time noon", "/give flint 3", "/weather rain"]);
}

#[test]
fn a_world_command_with_no_world_is_an_error_not_a_silence() {
    let mut console = Console::new();
    let mut desk = Desk::default();
    console.run("give flint", "console");
    settle(&mut console, &mut desk);
    assert!(console.state.log.iter().any(|l| l.kind == Kind::Error && l.text.contains("not in a world")));
}

#[test]
fn a_setting_reads_as_a_variable_in_the_same_script_that_set_it() {
    let mut console = Console::new();
    let mut desk = Desk::default();
    console.run("view 9; echo $view; shadows off; if $shadows == off \"echo dark\"", "console");
    settle(&mut console, &mut desk);
    let replies = replies(&console);
    assert!(replies.contains(&"9".to_string()), "{replies:?}");
    assert!(replies.contains(&"dark".to_string()), "{replies:?}");
}

#[test]
fn tab_finishes_a_command_and_then_walks_the_others() {
    let mut console = Console::new();
    press(&mut console, Some(Key::Backquote), "`");
    type_line(&mut console, "sha");
    press(&mut console, Some(Key::Tab), "\t");
    assert_eq!(console.typed_text(), "shadow_distance ");
    press(&mut console, Some(Key::Tab), "\t");
    assert_eq!(console.typed_text(), "shadow_resolution ");
    press(&mut console, Some(Key::Tab), "\t");
    assert_eq!(console.typed_text(), "shadows ");
}

#[test]
fn tab_after_get_offers_settings_and_after_a_dollar_variables() {
    let mut console = Console::new();
    press(&mut console, Some(Key::Backquote), "`");
    type_line(&mut console, "get ms");
    press(&mut console, Some(Key::Tab), "\t");
    assert_eq!(console.typed_text(), "get msaa ");
    let mut console = Console::new();
    press(&mut console, Some(Key::Backquote), "`");
    type_line(&mut console, "echo $vi");
    press(&mut console, Some(Key::Tab), "\t");
    assert_eq!(console.typed_text(), "echo $view ");
}

#[test]
fn up_and_down_walk_what_was_typed() {
    let mut console = Console::new();
    press(&mut console, Some(Key::Backquote), "`");
    for line in ["echo one", "echo two"] {
        type_line(&mut console, line);
        press(&mut console, Some(Key::Enter), "\r");
    }
    press(&mut console, Some(Key::ArrowUp), "");
    assert_eq!(console.typed_text(), "echo two");
    press(&mut console, Some(Key::ArrowUp), "");
    assert_eq!(console.typed_text(), "echo one");
    press(&mut console, Some(Key::ArrowDown), "");
    press(&mut console, Some(Key::ArrowDown), "");
    assert_eq!(console.typed_text(), "");
}

#[test]
fn a_bound_key_runs_only_while_the_console_is_shut() {
    let mut console = Console::new();
    let mut desk = Desk::default();
    console.run("bind f5 \"view 7\"", "console");
    settle(&mut console, &mut desk);
    assert!(console.key_bound(Key::F5, true, false));
    settle(&mut console, &mut desk);
    assert_eq!(desk.settings.render_distance_chunks, 7);
    console.open(Instant::now());
    assert!(!console.key_bound(Key::F5, true, false), "open, the key is typing");
    assert!(!console.key_bound(Key::Backquote, true, false), "the console's own key is never a bind");
}

#[test]
fn the_log_keeps_its_last_lines_and_no_more() {
    let mut state = State::default();
    for n in 0..LOG_LINES + 10 {
        state.say(Kind::Reply, n.to_string());
    }
    assert_eq!(state.log.len(), LOG_LINES);
    assert_eq!(state.log.front().unwrap().text, "10");
}

/// The layouts the hit-tests are held at: two shapes of window and three
/// interface sizes, a phone's among them.
fn layouts() -> Vec<Layout> {
    let mut all = Vec::new();
    for aspect in [16.0 / 9.0, 4.0 / 3.0, 21.0 / 9.0] {
        for scale in [0.75, 1.0, 1.5, 2.0] {
            all.push(Layout::for_screen(aspect, scale));
        }
    }
    all
}

#[test]
fn a_candidate_is_clicked_where_it_is_drawn_at_every_size() {
    for layout in layouts() {
        let frame = draw::frame(layout);
        for index in 0..draw::COMPLETION_ROWS {
            let rect = draw::completion_row(&frame, index);
            let inside = [
                (rect.centre_x(), rect.centre_y()),
                (rect.x0 + 0.001, rect.y1 - 0.001),
                (rect.x1 - 0.001, rect.y0 + 0.001),
            ];
            for at in inside {
                assert_eq!(draw::completion_at(&frame, draw::COMPLETION_ROWS, at), Some(index), "{layout:?} {index} {at:?}");
            }
        }
        let last = draw::completion_row(&frame, draw::COMPLETION_ROWS - 1);
        let outside = [
            (last.centre_x(), last.y0 - 0.002),
            (last.x1 + 0.002, last.centre_y()),
            (last.x0 - 0.002, last.centre_y()),
            (last.centre_x(), frame.panel.y0 + 0.002),
        ];
        for at in outside {
            assert_eq!(draw::completion_at(&frame, draw::COMPLETION_ROWS, at), None, "{layout:?} {at:?}");
        }
    }
}

#[test]
fn only_the_candidates_that_are_drawn_can_be_clicked() {
    let layout = Layout::for_screen(16.0 / 9.0, 1.0);
    let frame = draw::frame(layout);
    let third = draw::completion_row(&frame, 2);
    assert_eq!(draw::completion_at(&frame, 2, (third.centre_x(), third.centre_y())), None);
}

#[test]
fn the_console_stays_on_the_glass_and_holds_rows_at_every_size() {
    for layout in layouts() {
        let frame = draw::frame(layout);
        let aspect = layout.aspect();
        for rect in [frame.panel, frame.log, frame.input, frame.track] {
            assert!(rect.x0 >= -aspect - 1e-4 && rect.x1 <= aspect + 1e-4, "{layout:?} {rect:?}");
            assert!(rect.y0 >= -1.0 - 1e-4 && rect.y1 <= 1.0 + 1e-4, "{layout:?} {rect:?}");
        }
        assert!(frame.rows >= 8, "{layout:?}: {} rows", frame.rows);
        let last = draw::completion_row(&frame, draw::COMPLETION_ROWS - 1);
        assert!(last.y0 > -1.0, "{layout:?}: the candidates run off the glass");
    }
}

/// **The examples in the GUIDE run as written**: a page of examples that
/// does not parse is the first thing a player copies and the first thing
/// that tells them the console is broken.
#[test]
fn the_guides_examples_run_as_written() {
    let mut console = Console::new();
    let mut desk = Desk::default();
    console.run(
        "fov 95\nalias +zoom \"fov 30\"\nalias -zoom \"fov 95\"\nbind z \"+zoom\"\n\
         alias tog \"if $shadows == off \\\"shadows soft\\\" else \\\"shadows off\\\"\"\nbind f7 tog",
        "cfg/autoexec.cfg",
    );
    settle(&mut console, &mut desk);
    assert!(console.state.log.iter().all(|l| l.kind != Kind::Error), "{:?}", console.state.log);
    console.key_bound(Key::KeyZ, true, false);
    settle(&mut console, &mut desk);
    assert_eq!(desk.settings.fov_degrees, 30.0);
    console.key_bound(Key::KeyZ, false, false);
    settle(&mut console, &mut desk);
    assert_eq!(desk.settings.fov_degrees, 95.0);
    let before = commands::cvar("shadows").unwrap().read(&desk.settings);
    console.key_bound(Key::F7, true, false);
    settle(&mut console, &mut desk);
    assert_ne!(commands::cvar("shadows").unwrap().read(&desk.settings), before, "tog did not toggle");

    console.run("set $v 6\nrepeat 4 \"view $v; add $v 4\"", "console");
    settle(&mut console, &mut desk);
    assert!(console.state.log.iter().all(|l| l.kind != Kind::Error), "{:?}", console.state.log);
    assert_eq!(console.machine.var("v"), Some("22"));
}
