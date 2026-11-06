//! A smokehouse, played: raw meat hung on a larder rack under a roof, a
//! campfire beside it laid with green oak and struck, the days passed, and
//! what comes off the frame carried away and kept against a roast.
//!
//! **What is the game's and what is the script's.** The fire is laid, loaded
//! and struck, the rack opened and loaded and the tray emptied, all through
//! the game's own clicks (`use_aimed`, the screens' hit tests). The days are
//! the server's own three steps run on at once (`Server::advance_camp`) --
//! the fire burning its kindling down, the hearth feeding itself the green
//! logs and smouldering on them, the rack in the smoke -- because five days
//! of frames is an hour of a test for nothing a frame would add. The keeping
//! is the rot clock's own ageing of the pack (`Server::age_pack`), for the
//! same reason.

use super::tests::{centre, last_contents, load_hearth, pack_square};
use super::*;
use primitive_shared::rack::{HIDE_SLOT, LEATHER_SLOT};
use primitive_shared::types::{self as t, Facing};

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected {}: {:#?}", s.name, s.corrections);
}

/// Opens the container at `cell` with a right click from where the player
/// stands, holding nothing in particular.
fn open(s: &mut Scenario, cell: (i32, i32, i32), face: (i32, i32, i32)) {
    s.select(t::BLOCK_PEBBLE);
    s.look_at_face(cell, face);
    s.frames(2);
    s.use_aimed();
    assert!(s.until(3.0, |s| s.chest_screen.is_open()), "the container at {cell:?} never opened");
}

#[test]
fn raw_meat_hung_under_a_roof_over_green_wood_comes_off_smoked_and_outlasts_a_roast() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    let facing = Facing::North;
    let anchor = (x0 + 3, g + 1, z);
    let (dx, dz) = t::rack_far_step(facing);
    // The fire two cells off the frame's side, level with its feet: in reach
    // of the smoke (`drying::SMOKE_REACH`), not under it.
    let pit = (anchor.0 - dz * 2, g + 1, anchor.2 + dx * 2);
    s.stand_at(feet_on(x0 - 1, z));

    // ---- the shed: a rack, a fire beside it, and a roof over both ----
    s.build(&t::rack_cells(anchor, facing));
    s.build(&[(pit, t::BLOCK_CAMPFIRE)]);
    let (lo, hi) = ((anchor.0.min(pit.0) - 2, anchor.2.min(pit.2) - 2), (anchor.0.max(pit.0) + 3, anchor.2.max(pit.2) + 3));
    for corner in [(lo.0, lo.1), (lo.0, hi.1), (hi.0, lo.1), (hi.0, hi.1)] {
        s.fill((corner.0, g + 1, corner.1), (corner.0, g + 3, corner.1), t::BLOCK_LOG);
    }
    s.fill((lo.0, g + 4, lo.1), (hi.0, g + 4, hi.1), t::BLOCK_PLANKS);

    // ---- the fire, laid with green oak and struck ----
    let green = primitive_shared::wood::green(t::BLOCK_LOG);
    s.give(green, 12);
    s.give(t::BLOCK_FLINT, 1);
    s.give(t::BLOCK_PEBBLE, 1);
    s.give(t::BLOCK_RAW_MEAT, 3);
    s.give(t::BLOCK_COOKED_MEAT, 1);
    s.stand_at((pit.0 as f64 - 1.5, f64::from(g + 1), pit.2 as f64 + 0.5));
    open(&mut s, pit, (-1, 0, 0));
    load_hearth(&mut s, green, primitive_shared::hearth::FUEL_SLOT);
    s.close_screens();
    s.select(t::BLOCK_FLINT);
    s.look_at_face(pit, (-1, 0, 0));
    s.frames(2);
    s.use_aimed();
    assert!(
        s.until(3.0, |s| s.block(pit).map(t::block_kind) == Some(t::BLOCK_CAMPFIRE_LIT)),
        "the campfire laid with green oak did not light"
    );

    // ---- the meat hung on the frame ----
    s.stand_at((anchor.0 as f64 - 1.5, f64::from(g + 1), anchor.2 as f64 + 0.5));
    open(&mut s, anchor, (-1, 0, 0));
    s.chest_click(pack_square(&s, t::BLOCK_RAW_MEAT));
    s.seconds(0.2);
    s.chest_click(centre(crate::ui::chest_screen::rack_slot_rect(HIDE_SLOT).expect("the frame's square")));
    assert!(
        s.until(3.0, |s| last_contents(s).block_in(HIDE_SLOT).map(t::block_kind) == Some(t::BLOCK_RAW_MEAT)),
        "the raw meat never reached the frame"
    );

    // ---- the days pass: the kindling burns down, the green logs go on ----
    let mut smouldered = false;
    for _ in 0..10 {
        s.server().advance_camp(60);
        s.seconds(0.2);
        if s.server().fire_smoulders(pit) {
            smouldered = true;
            break;
        }
    }
    assert!(smouldered, "ten minutes of a fire laid with green oak and it never smouldered");
    s.shot("smoking/the_shed_smouldering");

    // A day and a half a haunch under a roof at the most; the first one off
    // the frame is what the smoke made of it.
    let came_off = |s: &Scenario| last_contents(s).block_in(LEATHER_SLOT);
    let mut waited = 0;
    while came_off(&s).is_none() && waited < 2400 {
        s.server().advance_camp(60);
        waited += 60;
        s.seconds(0.2);
    }
    let first = came_off(&s).unwrap_or_else(|| panic!("nothing came off the frame in {waited} s of smoke"));
    assert_eq!(t::block_kind(first), t::BLOCK_SMOKED_MEAT, "a haunch under a roof over green oak came off as {}", t::block_name(first));
    assert!(!primitive_shared::smoking::is_bitter(first), "oak smoke made the haunch bitter");
    println!("[smoking] the first haunch came off smoked after {waited} s of the camp's clock");

    // ...and the rack shows it: the far half of the ridge in the smoke's brown.
    let smoked_row = primitive_shared::rack::hanging_index(t::BLOCK_SMOKED_MEAT);
    let far = t::rack_cells(anchor, facing);
    let far_column = |s: &Scenario| {
        let low = s.block(far[2].0).unwrap_or(0);
        let high = s.block(far[3].0).unwrap_or(0);
        t::rack_column_goods(low, high)
    };
    assert!(s.until(3.0, |s| far_column(s) == smoked_row), "the rack's far column does not show the smoked meat: row {}", far_column(&s));
    s.shot("smoking/the_ridge_after");

    // ---- taken off, and kept against a roast ----
    s.chest_shift_click(centre(crate::ui::chest_screen::rack_slot_rect(LEATHER_SLOT).expect("the tray's square")));
    assert!(
        s.until(3.0, |s| s.inventory.count(t::BLOCK_SMOKED_MEAT) > 0),
        "the smoked meat would not come out of the tray"
    );
    s.close_screens();
    // Ten days out of doors: forty steps of the rot clock. The roast is rot
    // in two (`food::rot_every`); the smoked haunch has hardly begun.
    s.server().age_pack(40);
    s.seconds(0.5);
    let smoked = (0..crate::logic::inventory::SLOTS)
        .filter_map(|slot| s.inventory.block_in(slot))
        .find(|&b| t::block_kind(b) == t::BLOCK_SMOKED_MEAT)
        .expect("the smoked meat is gone from the pack");
    assert_eq!(s.inventory.count(t::BLOCK_COOKED_MEAT), 0, "a roast kept ten days out of doors");
    assert!(s.inventory.count(t::BLOCK_ROTTEN) > 0, "the roast did not go to rot");
    assert!(
        primitive_shared::food::rot_stage(smoked) <= 2,
        "the smoked haunch is stage {} after ten days",
        primitive_shared::food::rot_stage(smoked)
    );
    no_corrections(&s);
}
