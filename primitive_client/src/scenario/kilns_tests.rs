//! **The pit kiln and the kiln, played side by side**: what each is for.
//!
//! A player wrote that the pit kiln was cool and useless, because the clay
//! kiln fired a pot in under two minutes and the pit took a quarter of an
//! hour for four. The owner's answer was to give them different jobs
//! (`pit::POTTERY_MAX`, `hearth::CLAY_BATCH_SECONDS`): the pit fires a whole
//! load of eight at once for cheap fuel and a long wait; the kiln fires one
//! piece at a time, takes minutes over it and burns fuel the whole while --
//! and keeps the metal's times, since nothing else gets hot enough for it.
//!
//! A fifteen-minute burn is not a scenario: the pit's clock is run on by
//! `Server::advance_pits`, the tick's own step with the time handed in. The
//! kiln's is not -- a hearth ticks by the scenario's own frame counter -- so
//! the kiln's four minutes are four minutes of frames, as the first hour's
//! copper smelt already is.

use super::tests::{last_contents, load_hearth};
use super::*;
use primitive_shared::clay::{with_dryness, Dryness};
use primitive_shared::hearth::{FUEL_SLOT, INPUT_SLOTS, OUTPUT_SLOTS};
use primitive_shared::pit::{Stage, POTTERY_MAX, PIT_KILN_SECONDS};
use primitive_shared::types as t;

/// Holds nothing: the hotbar square past everything the script gave.
fn empty_hand(s: &mut Scenario) {
    let slot = crate::logic::inventory::HOTBAR_SLOTS - 1;
    assert!(s.inventory.block_in(slot).is_none(), "the last hotbar square is not empty");
    s.input.hotbar_slot = slot;
    s.net.send(ClientMessage::SelectSlot { slot: slot as u8 });
    s.frames(3);
}

/// Aims at the pit's own cell low down in it, where the thing in it is: the
/// top face of a cell would be the air above a pit that is only a quarter
/// full, and the ray would go on to the floor.
fn aim_at(s: &mut Scenario, pit: (i32, i32, i32)) {
    s.look_at(DVec3::new(pit.0 as f64 + 0.5, pit.1 as f64 + 0.1, pit.2 as f64 + 0.5));
    s.frames(4);
    assert_eq!(s.aimed().map(|(cell, _)| cell), Some(pit), "the pit cannot be aimed at: {:?}", s.aimed());
}

/// **A pit loaded to its eight.** Eight bone-dry pots laid on the floor of
/// a hole one by one, the ninth refused in words, then fibre, logs and
/// flint; the burn run on by the clock; and eight fired pots taken back out
/// with an empty hand, one right click each.
#[test]
fn a_pit_kiln_takes_eight_pots_in_one_burn_and_gives_all_eight_back_fired() {
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    let (x0, z) = FIELD;
    let g = GROUND;
    // Standing on the earth beside the hole: from two paces off the wall of the
    // pit is in the way of a ray at its floor.
    s.stand_at(feet_on(x0 + 1, z));
    s.input.mouse_grabbed = true;

    // A hole one deep two paces off, earth under it and on all four sides,
    // and a log for a roof two cells over it so the weather cannot put the
    // fire out (the server test of the pit does the same, and says why the
    // roof is a log and not a stone).
    let pit = (x0 + 2, g, z);
    let floor = (pit.0, pit.1 - 1, pit.2);
    let mut cells = vec![(floor, t::BLOCK_DIRT)];
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        cells.push(((pit.0 + dx, pit.1, pit.2 + dz), t::BLOCK_DIRT));
    }
    cells.push((pit, t::BLOCK_AIR));
    cells.push(((pit.0, pit.1 + 1, pit.2), t::BLOCK_AIR));
    cells.push(((pit.0, pit.1 + 2, pit.2), t::BLOCK_LOG));
    s.build(&cells);

    let pot = with_dryness(t::BLOCK_VESSEL_RAW, Dryness::BoneDry);
    s.give(pot, u32::from(POTTERY_MAX) + 1);
    s.give(t::BLOCK_FIBER, 8);
    s.give(t::BLOCK_LOG, 8);
    s.give(t::BLOCK_FLINT, 1);
    s.seconds(0.3);

    // The pots, one after another: the first at the floor of the hole, the
    // rest at the pit it has become.
    for n in 1..=POTTERY_MAX {
        s.select(pot);
        if n == 1 {
            // What the frame sends for raw pottery at the floor of an empty
            // pit (`ground_fire_claim`): the harness's `use_aimed` has no
            // copy of that claim and would try to place the pot.
            s.look_at_face(floor, (0, 1, 0));
            s.send(ClientMessage::UseBlock { global_x: floor.0, global_y: floor.1, global_z: floor.2 });
        } else {
            aim_at(&mut s, pit);
            s.use_aimed();
        }
        let in_it = s.until(3.0, |s| s.block(pit).and_then(Stage::of) == Some(Stage::Pottery { pieces: n, fired: false }));
        assert!(
            in_it,
            "pot number {n} did not go into the pit: {:?} {:?}",
            s.block(pit).map(Stage::of),
            s.heard.iter().rev().take(4).collect::<Vec<_>>()
        );
    }
    // A ninth is refused, and the pot stays in the hand.
    s.select(pot);
    aim_at(&mut s, pit);
    s.use_aimed();
    s.seconds(0.5);
    assert_eq!(s.block(pit).and_then(Stage::of), Some(Stage::Pottery { pieces: POTTERY_MAX, fired: false }), "a ninth pot went in");
    assert_eq!(s.inventory.count(pot), 1, "the refused pot was spent");
    s.shot("pit_kiln_eight_pots");

    for (block, want) in [(t::BLOCK_FIBER, Stage::Fibre(8)), (t::BLOCK_LOG, Stage::Logs(8))] {
        for _ in 0..8 {
            s.select(block);
            aim_at(&mut s, pit);
            s.use_aimed();
            s.seconds(0.25);
        }
        assert!(s.until(3.0, |s| s.block(pit).and_then(Stage::of) == Some(want)), "the pit never reached {want:?}");
    }
    s.select(t::BLOCK_FLINT);
    aim_at(&mut s, pit);
    s.use_aimed();
    assert!(s.until(3.0, |s| s.block(pit).and_then(Stage::of) == Some(Stage::Burning)), "the full pit did not catch");

    // A minute short of the burn: nothing fired yet.
    s.server().advance_pits(PIT_KILN_SECONDS - 60.0);
    s.seconds(0.5);
    assert_eq!(s.block(pit).and_then(Stage::of), Some(Stage::Burning), "the pit finished early");
    s.server().advance_pits(61.0);
    assert!(
        s.until(5.0, |s| s.block(pit).and_then(Stage::of) == Some(Stage::Pottery { pieces: POTTERY_MAX, fired: true })),
        "the burn went by and eight fired pots are not what the pit shows: {:?}",
        s.block(pit).map(Stage::of)
    );
    s.shot("pit_kiln_eight_fired");

    // All eight come back, one a click.
    empty_hand(&mut s);
    for n in (0..POTTERY_MAX).rev() {
        aim_at(&mut s, pit);
        s.use_aimed();
        assert!(
            s.until(3.0, |s| s.inventory.count(t::BLOCK_VESSEL) == u32::from(POTTERY_MAX - n)),
            "taking pot {} out left {} fired vessels in the pack",
            POTTERY_MAX - n,
            s.inventory.count(t::BLOCK_VESSEL)
        );
    }
    assert_eq!(s.block(pit), Some(t::BLOCK_AIR), "the emptied pit is not a hole again");
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

/// What a lit kiln says of itself: how far through the batch, from the last
/// thing the server told the open screen.
fn progress(s: &Scenario) -> f32 {
    s.heard
        .iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::ChestState { hearth, .. } => hearth.map(|state| state.progress),
            _ => None,
        })
        .expect("the open kiln was never told how far on it is")
}

/// **A kiln takes minutes over a pot and burns fuel for every one of them**
/// (the metal rows keep their times: `hearth_tests`).
///
/// One raw pot in a kiln lit on charcoal. After a hundred and ten seconds,
/// which was the whole firing before, the bar is part way and the tray is
/// empty; the fired pot is there at four minutes and a heat-up; and the
/// charcoal left in the fuel square is less than was put in.
#[test]
fn a_kiln_fires_a_pot_in_minutes_on_burning_fuel() {
    use primitive_shared::hearth::CLAY_BATCH_SECONDS;
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0, z));
    s.input.mouse_grabbed = true;
    s.give(t::BLOCK_KILN, 1);
    s.give(t::BLOCK_FLINT, 1);
    s.give(t::BLOCK_PEBBLE, 1);
    s.give(with_dryness(t::BLOCK_VESSEL_RAW, Dryness::BoneDry), 1);
    s.give(t::BLOCK_COAL, 12);
    s.seconds(0.3);

    let kiln = (x0 + 2, g + 1, z + 2);
    s.select(t::BLOCK_KILN);
    s.look_at_face((kiln.0, g, kiln.2), (0, 1, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.block(kiln).map(t::block_kind) == Some(t::BLOCK_KILN)), "the kiln was not set down");
    s.select(t::BLOCK_PEBBLE);
    s.look_at_face(kiln, (-1, 0, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.chest_screen.is_open()), "the kiln never opened");
    load_hearth(&mut s, with_dryness(t::BLOCK_VESSEL_RAW, Dryness::BoneDry), INPUT_SLOTS.start);
    load_hearth(&mut s, t::BLOCK_COAL, FUEL_SLOT);
    let fuel_at_first = last_contents(&s).slots()[FUEL_SLOT].map_or(0, |stack| stack.count);
    assert!(fuel_at_first >= 8, "the fuel square holds {fuel_at_first} charcoal");
    s.close_screens();
    s.select(t::BLOCK_FLINT);
    s.look_at_face(kiln, (-1, 0, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.block(kiln).map(t::block_kind) == Some(t::BLOCK_KILN_LIT)), "the kiln was not lit");
    s.select(t::BLOCK_PEBBLE);
    s.look_at_face(kiln, (-1, 0, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.chest_screen.is_open()), "the lit kiln never opened");

    let fired = |s: &Scenario| {
        OUTPUT_SLOTS.clone().any(|slot| last_contents(s).block_in(slot).map(t::block_kind) == Some(t::BLOCK_VESSEL))
    };
    // Where the old hundred and ten seconds ended: not done, and the bar
    // says how far the four minutes have got.
    s.seconds(110.0);
    assert!(!fired(&s), "a pot was fired in the time it took before the kiln was slowed");
    let bar = progress(&s);
    assert!(bar < 0.5, "a hundred and ten seconds into a four-minute firing the bar says {bar}");
    // ...and then done, within the four minutes and the heat-up.
    let done = s.until(CLAY_BATCH_SECONDS + 150.0, fired);
    assert!(done, "the pot was never fired: progress {}", progress(&s));
    let left = last_contents(&s).slots()[FUEL_SLOT].map_or(0, |stack| stack.count);
    assert!(left < fuel_at_first, "a pot was fired for nothing: {left} of {fuel_at_first} charcoal left");
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}
