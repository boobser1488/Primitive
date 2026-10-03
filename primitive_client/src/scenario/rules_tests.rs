//! The owner's rules, played: a rule switched on in the real in-process
//! server, a real client breaking a real stone, and the rule's pebble
//! arriving in the pack this client draws.
//!
//! The server's own tests (`primitive_server::my_rules::tests`) say each
//! rule does what it says when its event fires. What only this can say is
//! that the event fires from what a *player* does -- through the dig, the
//! anticheat, the tool rule and the write -- and that the effect comes
//! back down the wire, picked up by walking over it like any drop.

use super::*;
use primitive_shared::types as t;

/// Holds the button on `cell` until it is gone, the way a player digs.
fn dig_out(s: &mut Scenario, cell: (i32, i32, i32)) {
    let found = [0.5f64, 0.3, 0.7].into_iter().any(|up| {
        s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + up, cell.2 as f64 + 0.5));
        s.frame();
        s.aimed().map(|(at, _)| at) == Some(cell)
    });
    assert!(found, "{:?} could not be aimed at", s.block(cell).map(t::block_name));
    s.input.breaking = true;
    let gone = s.until(20.0, |s| s.block(cell).is_none_or(|b| b == t::BLOCK_AIR));
    s.input.breaking = false;
    assert!(gone, "the stone would not break: {:?}", s.block(cell).map(t::block_name));
}

#[test]
fn with_the_pebble_rule_on_a_stone_broken_by_a_player_puts_a_pebble_in_their_pack() {
    let mut s = Scenario::new();
    // Loaded dice: the rule's one-in-four comes up every time, or this
    // would be a test that passes one run in four.
    s.server().set_rules(
        primitive_server::game::On::with(primitive_server::my_rules::pebbles_from_stone).loaded_dice(0.0),
    );
    let (x0, z) = FIELD;
    let stone = (x0 + 2, GROUND + 1, z);
    s.stand_at(feet_on(x0, z));
    s.build(&[(stone, t::BLOCK_STONE)]);
    // Whatever takes stone apart fastest, asked of the rules rather than
    // named here: which tool that is belongs to `types`, not to this test.
    let tool = t::ALL_BLOCK_IDS
        .iter()
        .filter_map(|&(id, _)| t::break_seconds_with(t::BLOCK_STONE, Some(id)).map(|secs| (id, secs)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
        .expect("nothing in the game breaks stone");
    s.give(tool, 1);
    s.select(tool);
    assert_eq!(s.inventory.count(t::BLOCK_PEBBLE), 0);

    dig_out(&mut s, stone);
    // The pebble lies where the stone was; walking over it picks it up.
    s.stand_at(feet_on(stone.0, stone.2));
    let got = s.until(5.0, |s| s.inventory.count(t::BLOCK_PEBBLE) >= 1);
    assert!(
        got,
        "no pebble reached the pack; lying on the server: {:?}",
        s.server().items_of(t::BLOCK_PEBBLE)
    );
}

#[test]
fn with_no_rules_a_stone_broken_by_a_player_gives_no_pebble() {
    let mut s = Scenario::new();
    let (x0, z) = (FIELD.0, FIELD.1 + 6);
    let stone = (x0 + 2, GROUND + 1, z);
    s.stand_at(feet_on(x0, z));
    s.build(&[(stone, t::BLOCK_STONE)]);
    let tool = t::ALL_BLOCK_IDS
        .iter()
        .filter_map(|&(id, _)| t::break_seconds_with(t::BLOCK_STONE, Some(id)).map(|secs| (id, secs)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
        .expect("nothing in the game breaks stone");
    s.give(tool, 1);
    s.select(tool);
    dig_out(&mut s, stone);
    s.stand_at(feet_on(stone.0, stone.2));
    s.seconds(1.0);
    assert_eq!(s.inventory.count(t::BLOCK_PEBBLE), 0, "the game as it ships gave a pebble for a stone");
}

#[test]
fn a_notice_and_a_sound_asked_for_on_the_client_are_shown_and_heard_on_the_next_frame() {
    let mut s = Scenario::new();
    crate::game::hud::notice("Темнеет");
    assert!(crate::game::sound::play("click"));
    s.frame();
    assert_eq!(s.notice.as_ref().map(|(text, _)| text.as_str()), Some("Темнеет"));
    assert!(s.sounds().contains(&crate::audio::Sfx::Click), "{:?}", s.sounds());
}

#[test]
fn the_view_lent_to_the_owners_hook_says_where_the_player_is_and_what_they_look_at() {
    let mut s = Scenario::new();
    let (x0, z) = (FIELD.0, FIELD.1 + 12);
    let stone = (x0 + 2, GROUND + 1, z);
    s.stand_at(feet_on(x0, z));
    s.build(&[(stone, t::BLOCK_STONE)]);
    s.look_at(DVec3::new(stone.0 as f64 + 0.5, stone.1 as f64 + 0.5, stone.2 as f64 + 0.5));
    s.frame();
    let view = crate::game::View {
        chunks: &s.chunks,
        camera: &s.camera,
        player: &s.player,
        settings: &s.settings,
        health: s.health,
        slot: s.input.hotbar_slot,
        holding: s.inventory.block_in(s.input.hotbar_slot).unwrap_or(t::BLOCK_AIR),
        stamina: 1.0,
    };
    assert_eq!(view.cell(), (x0, GROUND + 1, z));
    assert!((view.position() - s.feet()).length() < 1e-9);
    let looked = view.looking_at().expect("looking straight at a stone, the view saw nothing");
    assert_eq!((looked.at, looked.name), (stone, "stone"));
    assert_eq!(view.language(), s.settings.language);
    assert_eq!(view.settings().language, s.settings.language);
    assert!(view.health() > 0.0);
    assert!(!view.is_in_water());
}
