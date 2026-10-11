//! **The savanna mown, by two players on one server.**
//!
//! «трава не имеет коллизии, сломал что то или поставил трава появилась
//! вновь» -- in the desert and the savanna. The straw blades there are the
//! mesher's picture (`engine::meadow`), as the green meadow's are, and the
//! green meadow had exactly this bug once and was mended by a bit on its turf
//! (`garden::MOWN`). The dry grounds were left out of the mend: a tuft pulled
//! or a block set and taken back mowed nothing, so the next remesh -- any
//! edit near it -- stood the blades up again, and a swing at the blades went
//! into the earth. The mend is now the green one's (`garden::carries_blades`),
//! and this is the player's side of it: the cut stays cut on this screen
//! after the chunk is rebuilt, and on the friend's.

use super::*;
use primitive_shared::garden::{is_mown, regrown};
use primitive_shared::types as t;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "{} was corrected: {:?}", s.name, s.corrections);
}

/// Where a plant in `cell` is drawn, a third of the way up: what to look at
/// to aim at it (`plant_spot`).
fn plant_point(cell: (i32, i32, i32), plant: t::BlockId) -> DVec3 {
    let spot = primitive_shared::plant_spot::spot([cell.0, cell.1, cell.2], plant);
    DVec3::new(
        f64::from(cell.0) + f64::from(spot.middle[0]),
        f64::from(cell.1) + f64::from(spot.height) * 0.35,
        f64::from(cell.2) + f64::from(spot.middle[1]),
    )
}

/// Holds the button on what `s` is looking at until `done`, and lets go.
fn break_until(s: &mut Scenario, seconds: f32, done: impl Fn(&Scenario) -> bool) -> bool {
    s.input.breaking = true;
    let ok = s.until(seconds, done);
    s.input.breaking = false;
    s.frames(2);
    ok
}

#[test]
fn the_savannas_grass_stays_cut_after_a_block_is_set_and_taken_beside_it_and_the_friend_sees_it_cut() {
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    host.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let g = GROUND;
    // A strip of savanna laid into the field: dry turf, and the desert's
    // sandy soil at its end, open sky over all of it.
    let mown_by_hand = (x0 + 2, g, z);
    let tuft = (x0 + 3, g + 1, z);
    let set_and_taken = (x0 + 4, g + 1, z);
    let on_sand = (x0 + 5, g + 1, z);
    let mut cells = Vec::new();
    for dx in 1..=6 {
        for dz in -2..=2 {
            let ground = if dx == 5 { t::BLOCK_SANDY_SOIL } else { t::BLOCK_DRY_TURF };
            cells.push(((x0 + dx, g, z + dz), ground));
            let over = (x0 + dx, g + 1, z + dz);
            let plant = if over == tuft || over == on_sand { t::BLOCK_DRY_GRASS } else { t::BLOCK_AIR };
            cells.push((over, plant));
        }
    }
    host.stand_at(feet_on(x0, z));
    friend.stand_at(feet_on(x0 + 8, z + 3));
    host.build(&cells);
    assert!(
        host.until_both(&mut friend, 8.0, |h, f| [h, f].iter().all(|p| p.block(on_sand) == Some(t::BLOCK_DRY_GRASS))),
        "the savanna never reached both players"
    );
    let look = DVec3::new(f64::from(x0) + 3.5, f64::from(g) + 1.0, f64::from(z) + 0.5);
    host.look_at(look);
    host.shot("покос/0_savanna");
    assert!(host.blades_over(mown_by_hand) > 0, "the dry turf grows no straw blades to cut in the first place");

    // The blades swung at: the dry turf is mown, not dug, and its blades go.
    host.look_at_face(mown_by_hand, (0, 1, 0));
    let mown = break_until(&mut host, 5.0, |h| h.block(mown_by_hand).is_some_and(is_mown));
    assert!(mown, "a swing at the savanna's grass did not mow it: {:?}", host.block(mown_by_hand).map(t::block_name));
    assert_eq!(host.block(mown_by_hand).map(t::block_kind), Some(t::BLOCK_DRY_TURF), "the mow took the turf with it");
    assert_eq!(host.blades_over(mown_by_hand), 0, "the mown dry turf still stands in blades");

    // A dry tuft pulled, on dry turf and on the desert's sandy soil: the
    // ground under each is mown in the frame the cell empties.
    for plant in [tuft, on_sand] {
        // Within reach of each, from the strip's edge.
        host.stand_at(feet_on(plant.0 - 2, z - 2));
        host.look_at(plant_point(plant, t::BLOCK_DRY_GRASS));
        let pulled = break_until(&mut host, 5.0, |h| h.block(plant) == Some(t::BLOCK_AIR));
        assert!(pulled, "the dry tuft at {plant:?} never came up");
        let under = (plant.0, plant.1 - 1, plant.2);
        assert!(
            host.block(under).is_some_and(is_mown),
            "the tuft's cell is air and the ground under it a lawn: {:?}",
            host.block(under).map(t::block_name)
        );
    }

    // A stone set down on the savanna and taken up again: what it lay on is
    // pressed, and the chunk is rebuilt twice over everything cut so far.
    let under_set = (set_and_taken.0, set_and_taken.1 - 1, set_and_taken.2);
    host.stand_at(feet_on(x0 + 2, z - 2));
    host.give(t::BLOCK_PEBBLE, 1);
    host.select(t::BLOCK_PEBBLE);
    let mut placed = false;
    for _ in 0..240 {
        host.look_at_face(under_set, (0, 1, 0));
        host.use_aimed();
        host.frame();
        if host.block(set_and_taken) == Some(t::BLOCK_PEBBLE) {
            placed = true;
            break;
        }
    }
    assert!(placed, "the pebble never went down on the savanna");
    host.look_at(DVec3::new(f64::from(set_and_taken.0) + 0.5, f64::from(set_and_taken.1) + 0.02, f64::from(set_and_taken.2) + 0.5));
    assert_eq!(host.aimed().map(|(cell, _)| cell), Some(set_and_taken), "not looking at the pebble");
    let taken = break_until(&mut host, 10.0, |h| h.block(set_and_taken) == Some(t::BLOCK_AIR));
    assert!(taken, "the pebble never came up");
    host.frames(30);

    // **What the owner saw come back**: every cut cell, after the remesh.
    let cut = [mown_by_hand, (tuft.0, tuft.1 - 1, tuft.2), under_set];
    for cell in cut {
        assert!(host.block(cell).is_some_and(is_mown), "{cell:?} grew back after a block beside it: {:?}", host.block(cell));
        assert_eq!(host.blades_over(cell), 0, "{cell:?} stands in straw blades again after the remesh");
    }
    let sand = (on_sand.0, on_sand.1 - 1, on_sand.2);
    assert!(host.block(sand).is_some_and(is_mown), "the sandy soil's cut came back after a block beside it");
    assert!(!crate::engine::meadow::may_grow_on(host.block(sand).unwrap()), "the sandy soil grows blades again");
    host.stand_at(feet_on(x0, z));
    host.look_at(look);
    host.shot("покос/2_после");

    // **The friend sees it cut** -- every cell, and no blades on any.
    let all = [mown_by_hand, (tuft.0, tuft.1 - 1, tuft.2), under_set, sand];
    assert!(
        friend.until_both(&mut host, 4.0, |f, _| all.iter().all(|&c| f.block(c).is_some_and(is_mown))),
        "the friend still sees uncut savanna: {:?}",
        all.map(|c| friend.block(c).map(t::block_name))
    );
    for cell in [mown_by_hand, (tuft.0, tuft.1 - 1, tuft.2), under_set] {
        assert_eq!(friend.blades_over(cell), 0, "the friend sees straw blades on {cell:?}");
    }
    no_corrections(&host);
    no_corrections(&friend);

    // **Before**: the same cells as the old rule left them -- never mown,
    // so grown over by the next remesh. Laid by the server after every
    // assertion above, only for the picture beside the one just taken.
    for cell in all {
        let was = host.block(cell).unwrap();
        host.server().place_block(cell.0, cell.1, cell.2, regrown(was));
    }
    host.until(5.0, |h| all.iter().all(|&c| h.block(c).is_some_and(|b| !is_mown(b))));
    host.look_at(look);
    host.shot("покос/1_до");
}
