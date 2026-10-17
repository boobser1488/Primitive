//! **What a full queue refused, the client still comes to know.**
//!
//! The server's queue to a player refuses what does not fit
//! (`PlayerHandle::send`), and of some two hundred sends only the pack and
//! the clothes were ever sent again (`earth_tests`). Everything else a full
//! queue refused was gone: a block that went down, a chest that was opened
//! or emptied, a death, a correction, a horse got off, a python letting go,
//! a run begun at the anvil, the sky -- and the client went on drawing what
//! it had last heard, for as long as nothing else happened to change it.
//! Now a refusal is owed (`net::owed`) and the tick sends it again once
//! there is room (`resend_owed`).
//!
//! Each scenario here does one thing while every message to the client is
//! refused (`Server::fall_behind_named` -- a really full queue cannot be held
//! full from a test), lets the queue have room again, and asks the client
//! the question a player would: is what I see what is so?

use super::*;
use primitive_shared::types as t;

/// Every message to `s` refused while `during` runs, then room again and a
/// few frames for what is owed to arrive.
fn behind(s: &mut Scenario, during: impl FnOnce(&mut Scenario)) {
    s.server().fall_behind_named(&s.name, true);
    during(s);
    s.frames(5);
    s.server().fall_behind_named(&s.name, false);
}

#[test]
fn a_block_the_server_put_down_while_the_queue_was_full_is_drawn_once_there_is_room() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let cell = (x0 + 2, GROUND + 1, z);
    let gone = (x0 + 3, GROUND, z);
    s.frames(5);
    behind(&mut s, |s| {
        s.server().place_block(cell.0, cell.1, cell.2, t::BLOCK_COBBLESTONE);
        s.server().place_block(gone.0, gone.1, gone.2, t::BLOCK_AIR);
    });
    assert_eq!(s.block(cell), Some(t::BLOCK_AIR), "the refusal never happened, so this is not the case it is about");
    let drawn = s.until(2.0, |s| s.block(cell) == Some(t::BLOCK_COBBLESTONE) && s.block(gone) == Some(t::BLOCK_AIR));
    assert!(drawn, "the client draws {:?} and {:?} where the server has stone and a hole", s.block(cell), s.block(gone));
}

#[test]
fn a_chest_opened_filled_and_died_at_while_the_queue_was_full_shows_what_the_server_has_at_every_step() {
    use primitive_shared::inventory::{Inventory, Stack};
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let chest = (x0 + 2, GROUND + 1, z);
    s.stand_at(feet_on(x0, z));
    s.build(&[(chest, t::BLOCK_CHEST)]);
    let mut stones = Inventory::chest();
    stones.put_in_slot(3, Stack::new(t::BLOCK_STONE, 5));
    s.server().fill_container(chest, stones);
    s.look_at_face(chest, (-1, 0, 0));
    assert_eq!(s.aimed().map(|(cell, _)| cell), Some(chest), "not looking at the chest");

    // Opened: the screen, what is in it, and the lid everybody sees.
    behind(&mut s, |s| s.use_aimed());
    let lid = |s: &Scenario| s.chunks.open_lids().any(|(cell, _, _)| cell == chest);
    let opened = s.until(2.0, |s| s.chest_screen.is_open() && lid(s));
    assert!(opened, "the chest opened on the server and not on the screen (open {}, lid {})", s.chest_screen.is_open(), lid(&s));
    assert_eq!(super::tests::last_contents(&s).count(t::BLOCK_STONE), 5);

    // Filled by somebody else: the screen shows the chest as it is.
    let mut flints = Inventory::chest();
    flints.put_in_slot(0, Stack::new(t::BLOCK_FLINT, 2));
    behind(&mut s, |s| s.server().fill_container(chest, flints));
    let filled = s.until(2.0, |s| super::tests::last_contents(s).count(t::BLOCK_FLINT) == 2);
    assert!(filled, "the screen shows a chest the server no longer has");
    assert_eq!(super::tests::last_contents(&s).count(t::BLOCK_STONE), 0);

    // Hurt, and then killed, at the chest: the health, the screen shut and
    // the death screen up.
    behind(&mut s, |s| s.server().hurt_named(&s.name.clone(), 5.0, "was hit"));
    let health = |s: &Scenario| s.server().health_named(&s.name).expect("the player");
    let hurt = s.until(2.0, |s| (s.health * 20.0 - health(s)).abs() < 0.01);
    assert!(hurt, "the bar shows {:.1} of health where the server has {:.1}", s.health * 20.0, health(&s));
    behind(&mut s, |s| s.server().hurt_named(&s.name.clone(), 100.0, "was hit"));
    let dead = s.until(2.0, |s| s.dead.is_some() && !s.chest_screen.is_open());
    assert!(dead, "dead on the server, and the client shows dead {:?} with the chest open {}", s.dead, s.chest_screen.is_open());

    // ...and up again, where the server put them.
    s.seconds(0.5);
    behind(&mut s, |s| s.send(ClientMessage::Respawn));
    let up = s.until(2.0, |s| s.dead.is_none());
    assert!(up, "respawned on the server and still on the death screen");
    let at = s.server().position_named(&s.name).expect("the player");
    let apart = (s.feet() - DVec3::new(at.0, at.1, at.2)).length();
    assert!(apart < 1.0, "the client stands {apart:.1} from where the server respawned it");
}

#[test]
fn a_player_moved_by_the_server_while_the_queue_was_full_stands_where_the_server_has_them() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.frames(10);
    let to = feet_on(x0 + 6, z + 2);
    behind(&mut s, |s| s.server().teleport_named(&s.name.clone(), to.0 as f32, to.1 as f32, to.2 as f32));
    let moved = s.until(2.0, |s| (s.feet() - DVec3::new(to.0, to.1, to.2)).length() < 0.3);
    let at = s.server().position_named(&s.name).expect("the player");
    assert!(moved, "the client stands at {:?}, the server has it at {at:?}", s.feet());
    s.seconds(1.0);
    let at = s.server().position_named(&s.name).expect("the player");
    let apart = (s.feet() - DVec3::new(at.0, at.1, at.2)).length();
    assert!(apart < 0.3, "the two ended {apart:.2} apart");
}

#[test]
fn a_rider_put_off_the_horse_while_the_queue_was_full_is_on_their_feet_on_both_sides() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let horse = super::tests::saddled_horse(&mut s, x0, z, false);
    super::tests::mount(&mut s, horse);
    behind(&mut s, |s| s.send(ClientMessage::Dismount));
    assert_eq!(s.server().player_riding(), None, "the server still has them in the saddle");
    let off = s.until(2.0, |s| s.horseback.is_none());
    assert!(off, "off the horse on the server and still riding it on the screen");
}

#[test]
fn a_python_that_let_go_while_the_queue_was_full_lets_go_on_the_screen_too() {
    use primitive_shared::animals::Species;
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    s.server().set_time_of_day(0.5);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.seconds(0.5);
    let python = s
        .server()
        .spawn_animal(Species::Python, (x0 as f32 + 1.5, (GROUND + 1) as f32, z as f32 + 0.5))
        .expect("no python would come");
    let held = s.until(6.0, |s| s.player.coils.is_some());
    assert!(held, "a python with a person beside it took no hold");
    behind(&mut s, |s| {
        s.server().kill_animal(python);
        s.frames(10);
    });
    let free = s.until(2.0, |s| s.player.coils.is_none());
    assert!(free, "the python is dead on the server and its coils still hold the body on the screen");
}

#[test]
fn breath_spent_while_the_queue_was_full_comes_off_the_bar_once_there_is_room() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.frames(10);
    assert!(s.stamina.current() > 0.9 * primitive_shared::breath::MAX_STAMINA, "the bar is not full to start with");
    behind(&mut s, |s| s.server().exhaust_named(&s.name.clone()));
    let spent = s.until(1.0, |s| s.stamina.current() < 0.2);
    assert!(spent, "the server's tank is empty and the bar shows {:.1}", s.stamina.current());
}

#[test]
fn an_anvil_opened_while_the_queue_was_full_opens_on_the_screen() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let anvil = (x0 + 2, GROUND + 1, z);
    s.stand_at(feet_on(x0, z));
    s.build(&[(anvil, t::BLOCK_ANVIL)]);
    s.give(t::BLOCK_STONE_HAMMER, 1);
    s.select(t::BLOCK_STONE_HAMMER);
    s.look_at_face(anvil, (-1, 0, 0));
    behind(&mut s, |s| s.use_aimed());
    let open = s.until(2.0, |s| s.station_screen.is_open());
    assert!(open, "the anvil opened on the server and not on the screen");
}

#[test]
fn rain_that_began_while_the_queue_was_full_falls_on_the_client_once_there_is_room() {
    use primitive_shared::weather::Weather;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.server().console_command("/weather clear");
    s.frames(10);
    let told = |s: &Scenario| {
        s.heard.iter().rev().find_map(|m| match m {
            ServerMessage::WeatherSync { weather } => Some(*weather),
            _ => None,
        })
    };
    behind(&mut s, |s| {
        s.server().console_command("/weather rain");
        s.frames(5);
    });
    assert_eq!(s.server().weather(), Weather::Rain);
    let rain = s.until(2.0, |s| told(s) == Some(Weather::Rain));
    assert!(rain, "the server's sky is raining and the client was last told {:?}", told(&s));
}
