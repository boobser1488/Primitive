//! **The butcher's table**, played (`butchery`): a cleaver driven into it with
//! the modifier and the click and left standing there, hares carried home and
//! laid on it, cut with a knife in the hand while the cleaver splits the bones,
//! the blood building up in the grain and the butcher's hands, and a jug of
//! water to wash it -- through the game's own right click
//! (`interact::right_click_on_the_world`), against the real server.
//!
//! "Добавить стол мясника как новую рабочую станцию ... При нажатии Shift с
//! тесаком в руке он вонзается в стол, а при повторном нажатии его можно
//! забрать ... Во время разделки на столе должны оставаться следы крови, а
//! чистота игрока должна уменьшаться ... Стол мясника должен давать больше
//! ресурсов".

use super::*;
use primitive_shared::butchery::{blood, has_cleaver, SOAKED};
use primitive_shared::types as t;
use primitive_shared::types::Facing;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected {}: {:?}", s.name, s.corrections);
}

fn slot_of(s: &Scenario, kind: t::BlockId) -> Option<usize> {
    (0..primitive_shared::inventory::SLOTS).find(|&i| s.inventory.block_in(i).map(t::block_kind) == Some(kind))
}

/// Looks at the table's top from where the butcher stands, and takes the
/// picture: the top, the notches, the blood and the cleaver all face the eye.
fn photograph(s: &mut Scenario, table: (i32, i32, i32), name: &str) {
    s.look_at(DVec3::new(table.0 as f64 + 0.5, table.1 as f64 + 0.7, table.2 as f64 + 0.5));
    s.frames(3);
    s.shot(name);
}

/// The modifier held and the click at the table's top, as a player does it.
fn shift_click(s: &mut Scenario, table: (i32, i32, i32)) {
    s.look_at_face(table, (0, 1, 0));
    assert!(s.until(2.0, |s| s.aimed().is_some_and(|(cell, _)| cell == table)), "the crosshair is not on the table");
    s.hold(Action::Sprint);
    s.frames(2);
    s.use_aimed();
    s.release(Action::Sprint);
}

/// One hare carried home: laid on the table with the plain click, and cut
/// with the knife until nothing is left of it. What the cuts were, picked up
/// off the floor beside the table.
fn butcher_a_hare(s: &mut Scenario, table: (i32, i32, i32), shot: Option<&str>) {
    let on = (table.0, table.1 + 1, table.2);
    s.give(t::BLOCK_CARCASS_HARE, 1);
    s.frames(3);
    s.select(t::BLOCK_CARCASS_HARE);
    s.look_at_face(table, (0, 1, 0));
    s.until(2.0, |s| s.aimed().is_some_and(|(cell, _)| cell == table));
    s.use_aimed();
    assert!(
        s.until(2.0, |s| s.block(on).is_some_and(t::is_carcass)),
        "the hare was not laid on the table: {:?} over it",
        s.block(on)
    );
    if let Some(name) = shot {
        photograph(s, table, name);
    }
    s.select(t::BLOCK_FLINT_KNIFE);
    for cut in 0..4 {
        s.seconds(0.3);
        s.look_at(DVec3::new(on.0 as f64 + 0.5, on.1 as f64 + 0.08, on.2 as f64 + 0.5));
        let aimed = s.until(2.0, |s| s.aimed().is_some_and(|(cell, _)| cell == on));
        assert!(aimed, "cut {cut}: the crosshair is on {:?}, not the hare", s.aimed());
        let before = s.block(on);
        s.use_aimed();
        assert!(s.until(2.0, |s| s.block(on) != before), "cut {cut} on the table did nothing");
    }
    assert_eq!(s.block(on), Some(t::BLOCK_AIR), "a hare cut four times is still on the table");
    s.seconds(1.0);
    s.pick_up_round(3.5);
}

#[test]
fn a_hare_cut_on_the_butchers_table_gives_more_and_bloodies_the_table_and_the_hands() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let table = (x0 + 2, GROUND + 1, z);
    // The butcher stands on a stone a step up, so the pictures look down on
    // the top -- where the blood and the cleaver are -- rather than along it.
    s.stand_at(feet_on(x0 - 1, z));
    s.build(&[(table, t::faced(t::BLOCK_BUTCHER_TABLE, Facing::West)), ((x0, GROUND + 1, z), t::BLOCK_STONE)]);
    s.stand_at((x0 as f64 + 0.5, (GROUND + 2) as f64, z as f64 + 0.5));
    s.seconds(0.5);
    s.give(t::BLOCK_BRONZE_CLEAVER, 1);
    s.give(t::BLOCK_FLINT_KNIFE, 1);
    s.frames(3);
    photograph(&mut s, table, "butcher_table_bare");

    // The cleaver in hand, the modifier and the click: it goes in, and the
    // pack is without it. The act button on glass is there for the same.
    s.select(t::BLOCK_BRONZE_CLEAVER);
    s.look_at_face(table, (0, 1, 0));
    s.until(2.0, |s| s.aimed().is_some());
    assert!(
        crate::frame::interact::cleaver_at_table(s.block(table).unwrap(), s.inventory.block_in(s.input.hotbar_slot)),
        "the glass would not offer CLEAVER at the table with the cleaver in hand"
    );
    shift_click(&mut s, table);
    assert!(s.until(2.0, |s| s.block(table).is_some_and(has_cleaver)), "the cleaver did not go into the table");
    assert!(s.until(1.0, |s| slot_of(s, t::BLOCK_BRONZE_CLEAVER).is_none()), "the cleaver is in the table and in the pack");
    s.seconds(0.5);
    photograph(&mut s, table, "butcher_cleaver_standing");

    let grime_before = s.body.grime;
    butcher_a_hare(&mut s, table, Some("butcher_hare_on_table"));
    // One hare: the knife skins it, the cleaver standing in the table splits
    // the bone, and the table finds the second piece of meat.
    assert!(s.until(2.0, |s| s.inventory.count(t::BLOCK_HARE_MEAT) == 2), "the table gave {} meat off a hare, not two", s.inventory.count(t::BLOCK_HARE_MEAT));
    assert_eq!(s.inventory.count(t::BLOCK_BONE), 2, "the cleaver in the table did not split the bone");
    assert_eq!(s.inventory.count(t::BLOCK_PELT), 1, "the knife did not take the skin whole");
    assert_eq!(s.block(table).map(blood), Some(1), "a hare left no blood on the table");
    assert!(s.block(table).is_some_and(has_cleaver), "cutting took the cleaver out of the table");
    assert!(s.until(3.0, |s| s.body.grime > grime_before), "butchering a hare left the hands clean");
    photograph(&mut s, table, "butcher_table_one_hare");

    // Two more and it is soaked through.
    butcher_a_hare(&mut s, table, None);
    butcher_a_hare(&mut s, table, None);
    assert_eq!(s.block(table).map(blood), Some(SOAKED), "three hares did not soak the table");
    photograph(&mut s, table, "butcher_table_soaked");

    // Again the modifier and the click, with the knife in hand: the cleaver
    // comes back, the same one -- worn by the three bones it split.
    shift_click(&mut s, table);
    assert!(s.until(2.0, |s| s.block(table).is_some_and(|b| !has_cleaver(b))), "the cleaver would not come out of the table");
    let cleaver = s.until(2.0, |s| slot_of(s, t::BLOCK_BRONZE_CLEAVER).is_some());
    assert!(cleaver, "the cleaver taken out is not in the pack");
    let worn = s.inventory.slots()[slot_of(&s, t::BLOCK_BRONZE_CLEAVER).unwrap()].unwrap().wear();
    assert_eq!(worn, 3, "the cleaver came back worn {worn}, not by the three bones it split");

    // A jug of water washes the table clean.
    s.give(t::BLOCK_JUG_WATER, 1);
    s.frames(3);
    s.select(t::BLOCK_JUG_WATER);
    s.look_at_face(table, (0, 1, 0));
    s.until(2.0, |s| s.aimed().is_some());
    s.use_aimed();
    assert!(s.until(2.0, |s| s.block(table).map(blood) == Some(0)), "the jug of water did not wash the table");
    assert!(s.until(1.0, |s| slot_of(s, t::BLOCK_JUG).is_some()), "the jug did not come back empty");

    // The cleaver in hand, for its picture: the butcher's own arms, and the
    // butcher as somebody standing in front of them sees them.
    s.select(t::BLOCK_BRONZE_CLEAVER);
    s.look_at(DVec3::new(table.0 as f64 + 0.5, table.1 as f64 + 1.2, table.2 as f64 + 0.5));
    s.seconds(0.5);
    let mut watcher = s.join("watcher");
    watcher.shoot_others = true;
    watcher.stand_at(feet_on(x0 + 1, z - 2));
    s.until_both(&mut watcher, 2.0, |_, _| false);
    let butcher = s.feet();
    watcher.look_at(DVec3::new(butcher.x, butcher.y + 1.0, butcher.z));
    watcher.until_both(&mut s, 1.0, |_, _| false);
    watcher.shot("butcher_cleaver_in_hand");
    // ...and lying on the stone at the butcher's feet: the same model the hand
    // holds, from close.
    let slot = slot_of(&s, t::BLOCK_BRONZE_CLEAVER).expect("the cleaver is not in the pack");
    s.send(ClientMessage::DropSlot { slot: slot as u8, whole_stack: true });
    s.seconds(1.5);
    if let Some(&(x, y, z)) = s.server().items_of(t::BLOCK_BRONZE_CLEAVER).first() {
        s.look_at(DVec3::new(x, y, z));
        s.frames(3);
        s.shot("butcher_cleaver_lying");
    }
    no_corrections(&s);
}
