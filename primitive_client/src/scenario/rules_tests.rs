//! The owner's rules, played: a rule switched on in the real in-process
//! server, a real client breaking a real stone, and the rule's pebble
//! arriving in the pack this client draws.
//!
//! The server's own tests (`primitive_server::my_rules::tests`) say each
//! rule does what it says when its event fires. What only this can say is
//! that the event fires from what a *player* does -- through the dig, the
//! anticheat, the tool rule and the write -- and that the effect comes
//! back down the wire, picked up by hand like any drop.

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
    // The pebble lies where the stone was, and is picked up by hand.
    let _ = s.until(3.0, |s| !s.server().items_of(t::BLOCK_PEBBLE).is_empty());
    s.seconds(0.5);
    if let Some(&at) = s.server().items_of(t::BLOCK_PEBBLE).first() {
        s.pick_up_at(DVec3::new(at.0, at.1, at.2));
    }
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

/// Points the crosshair at `cell`, trying a few heights up its face.
fn aim_at(s: &mut Scenario, cell: (i32, i32, i32)) {
    let found = [0.5f64, 0.3, 0.7].into_iter().any(|up| {
        s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + up, cell.2 as f64 + 0.5));
        s.frame();
        s.aimed().map(|(at, _)| at) == Some(cell)
    });
    assert!(found, "{:?} could not be aimed at", s.block(cell).map(t::block_name));
}

/// What the owner's client hooks have heard since the last call.
fn hooks_heard() -> Vec<crate::game::Heard> {
    crate::game::HEARD.with(|h| std::mem::take(&mut *h.borrow_mut()))
}

/// **A rule's refusal, end to end.** A bare hand works at a cobblestone --
/// which the game allows, cobble being loose rock (`blocks`: `Tier::Hand`)
/// -- with the owner's `stone_needs_a_pickaxe` switched on: every slice is
/// refused on the server, the stone stays whole on this client's screen,
/// and the banner says the rule's own words. Then a pick, and it comes out.
#[test]
fn with_the_pickaxe_rule_a_bare_hand_at_cobblestone_is_put_back_and_told_why_and_a_pick_takes_it() {
    let mut s = Scenario::new();
    s.server().set_rules(primitive_server::game::On::with(primitive_server::my_rules::stone_needs_a_pickaxe));
    let (x0, z) = (FIELD.0, FIELD.1 + 18);
    let rock = (x0 + 2, GROUND + 1, z);
    s.stand_at(feet_on(x0, z));
    s.build(&[(rock, t::BLOCK_COBBLESTONE)]);
    // An empty square: the hand.
    let bare = (0..crate::logic::inventory::HOTBAR_SLOTS).rev().find(|&slot| s.inventory.block_in(slot).is_none()).expect("a free square");
    s.input.hotbar_slot = bare;
    s.send(ClientMessage::SelectSlot { slot: bare as u8 });
    s.frames(3);
    assert!(t::is_breakable_with(t::BLOCK_COBBLESTONE, None), "the game itself refuses cobble to a hand, so the rule proves nothing");

    aim_at(&mut s, rock);
    s.notice = None;
    s.input.breaking = true;
    let told = s.until(12.0, |s| s.notice.is_some());
    s.seconds(1.0);
    s.input.breaking = false;
    assert!(told, "no refusal reached the banner; heard {:?}", s.heard.iter().rev().take(6).collect::<Vec<_>>());
    assert_eq!(s.notice.as_ref().map(|(text, _)| text.as_str()), Some("Камень руками не взять — нужна кирка."));
    s.seconds(0.5);
    assert_eq!(s.block(rock), Some(t::BLOCK_COBBLESTONE), "a refused dig took something off the stone");
    assert_eq!(s.server().block_at(rock.0, rock.1, rock.2), Some(t::BLOCK_COBBLESTONE), "the server's stone was dug into");

    // ...and with a pick it comes out, and the owner's client hooks hear
    // the pick taken up and the break the server confirmed.
    hooks_heard();
    s.give(t::BLOCK_COPPER_PICKAXE, 1);
    s.select(t::BLOCK_COPPER_PICKAXE);
    aim_at(&mut s, rock);
    s.input.breaking = true;
    let gone = s.until(20.0, |s| s.block(rock).is_none_or(|b| b == t::BLOCK_AIR));
    s.input.breaking = false;
    assert!(gone, "a pick could not take the cobble out: {:?}", s.block(rock).map(t::block_name));
    // (`on_blow` is not asked here: this harness does not run the ear,
    // `frame::sound`, that the blow is heard on -- the soundscape's own
    // test `a_swing_that_lands_is_heard_by_the_owners_hook_on_the_knock...`
    // is where it is.)
    let heard = hooks_heard();
    assert!(
        heard.iter().any(|h| matches!(h, crate::game::Heard::Broke(at, old) if *at == rock && t::block_kind(*old) == t::BLOCK_COBBLESTONE)),
        "the confirmed break was not heard: {heard:?}"
    );
    assert!(
        heard.iter().any(|h| matches!(h, crate::game::Heard::Hand(_, held) if t::block_kind(*held) == t::BLOCK_COPPER_PICKAXE)),
        "taking up the pick was not heard as a change of hand: {heard:?}"
    );
}

/// The two hooks a refusal must *not* set off: a placement the server put
/// back is not `on_place_confirmed`, and one it took is -- once.
#[test]
fn a_placement_the_server_took_is_heard_once_and_one_a_rule_refused_is_not_heard_at_all() {
    let mut s = Scenario::new();
    let (x0, z) = (FIELD.0, FIELD.1 + 24);
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_PLANKS, 2);
    s.select(t::BLOCK_PLANKS);
    let first = (x0 + 2, GROUND + 1, z);
    let second = (x0 + 2, GROUND + 1, z + 1);
    s.server().set_rules(primitive_server::game::On::with(|on| {
        on.before_place(|_, e| if e.at.2 % 2 != 0 { primitive_server::game::refuse("Не здесь") } else { primitive_server::game::allow() });
    }));
    let odd = if first.2 % 2 != 0 { first } else { second };
    let even = if first.2 % 2 != 0 { second } else { first };

    hooks_heard();
    s.look_at_face((odd.0, GROUND, odd.2), (0, 1, 0));
    s.use_aimed();
    let told = s.until(3.0, |s| s.notice.as_ref().is_some_and(|(text, _)| text == "Не здесь"));
    assert!(told, "the refusal was not shown");
    s.seconds(0.3);
    assert_eq!(s.block(odd), Some(t::BLOCK_AIR), "a refused placement stands");
    assert!(!hooks_heard().iter().any(|h| matches!(h, crate::game::Heard::Placed(..))), "a refused placement was heard as placed");

    s.look_at_face((even.0, GROUND, even.2), (0, 1, 0));
    s.use_aimed();
    let placed = s.until(3.0, |s| s.block(even).is_some_and(|b| t::block_kind(b) == t::BLOCK_PLANKS));
    assert!(placed, "the allowed placement did not happen");
    s.seconds(0.2);
    let heard: Vec<_> = hooks_heard().into_iter().filter(|h| matches!(h, crate::game::Heard::Placed(..))).collect();
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert!(matches!(heard[0], crate::game::Heard::Placed(at, _) if at == even));
}

/// Health taken on the server is heard by `on_damage`, in points.
#[test]
fn a_blow_on_the_server_is_heard_on_the_client_as_damage_in_points() {
    let mut s = Scenario::new();
    let (x0, z) = (FIELD.0, FIELD.1 + 30);
    s.stand_at(feet_on(x0, z));
    s.seconds(0.3);
    hooks_heard();
    s.server().hurt_player(3.0, "was tested");
    let heard = s.until(3.0, |_| crate::game::HEARD.with(|h| h.borrow().iter().any(|h| matches!(h, crate::game::Heard::Damage(_)))));
    assert!(heard, "the blow was not heard");
    let damage: f32 = hooks_heard()
        .into_iter()
        .filter_map(|h| match h {
            crate::game::Heard::Damage(points) => Some(points),
            _ => None,
        })
        .sum();
    assert!((damage - 3.0).abs() < 0.3, "heard {damage} points of a 3-point blow");
}
