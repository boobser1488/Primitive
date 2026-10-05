use super::*;

/// A block that does not fill its cell does not black it out.
///
/// **The symptom was a dark square on the ground.** A campfire is a
/// quarter of a cell tall and a backpack half of one, and both
/// carried `opacity: 15` -- the figure a solid block of stone uses.
/// Light propagates as `level - (1 + opacity)`, so fifteen puts the
/// cell at zero whatever is actually standing in it, and the faces
/// around it are then lit by a black neighbour.
///
/// The lit campfire is what makes it impossible to argue with: it
/// *emits* thirteen and extinguished all of it, which is a lamp
/// under a blackout curtain.
///
/// The rule is about filling rather than about these three blocks,
/// so it is written as one: `is_opaque` already refuses to call a
/// partial block opaque -- for the same reason, and it says so --
/// and this is the other half of that answer. Anything that does
/// not fill its cell has to let light past.
#[test]
fn a_block_that_does_not_fill_its_cell_does_not_black_it_out() {
    let mut checked = 0;
    for id in 0..=u8::MAX {
        let id = id as BlockId;
        if is_air(id) {
            continue;
        }
        let def = crate::blocks::definition(id);
        // Only the cube-shaped ones: a cross or a flat sprite is not
        // a thing standing in a cell, and `is_opaque` refuses those
        // by shape before opacity is ever read.
        if def.shape != crate::blocks::Shape::Cube || !is_partial(id) {
            continue;
        }
        checked += 1;
        assert!(
            def.opacity < MAX_LIGHT,
            "{} fills {} of {LAYERS_PER_BLOCK} layers and still stops all light",
            def.name,
            block_layers(id),
        );
        // ...and one that gives light may not be darker than what
        // it gives, which is the campfire's own contradiction.
        if light_emission(id) > 0 {
            assert!(
                u16::from(def.opacity) < u16::from(light_emission(id)),
                "{} emits {} and blocks {}",
                def.name,
                light_emission(id),
                def.opacity,
            );
        }
    }
    assert!(checked > 0, "no partial cubes were checked, so nothing was tested");
}

#[test]
fn a_standing_tree_resists_and_a_fallen_one_does_not() {
    // The path to wood before there is an axe, and it needs no new
    // state: worldgen already lays fallen trunks along the way they
    // fell, and a tree already grows upright.
    assert!(!is_breakable(BLOCK_LOG), "a standing trunk gave way to hands");
    for axis in [Axis::X, Axis::Z] {
        assert!(
            is_breakable(oriented(BLOCK_LOG, axis)),
            "deadfall lying on the ground could not be gathered"
        );
    }
    assert_eq!(block_drop(oriented(BLOCK_LOG, Axis::X)).map(block_kind), Some(BLOCK_LOG));
}

#[test]
fn an_axe_makes_a_forest_into_timber() {
    // What the axe changed: a standing trunk is work rather than
    // scenery. The number is chosen so that felling one costs what
    // pulling a fallen one apart by hand does -- an axe does not make
    // wood cheap, it makes it available.
    let felled_by_hand = break_seconds(oriented(BLOCK_LOG, Axis::X)).unwrap();
    let felled_with_an_axe = break_seconds_with(BLOCK_LOG, Some(BLOCK_WEDGED_AXE)).unwrap();
    assert!((felled_with_an_axe - felled_by_hand).abs() < 0.01);
    // ...and deadfall is still quicker with one in your hand, the
    // way anything with a haft is.
    assert!(
        break_seconds_with(oriented(BLOCK_LOG, Axis::X), Some(BLOCK_WEDGED_AXE)).unwrap()
            < felled_by_hand
    );
}

#[test]
fn the_early_game_is_still_finishable() {
    // Every step from an empty inventory to worked wood has to be
    // reachable with bare hands, or the difficulty is a dead end
    // rather than a difficulty.
    //
    // Stones and sticks lie on the ground; deadfall is gathered; an
    // axe head is pecked from loose stones; planks are split from that
    // log with the axe; and cobble is cut from rock with the pick --
    // stones are no longer pressed into it by hand (`crafting`'s
    // retired rows).
    use crate::crafting::{is_retired, RECIPES};
    for id in [BLOCK_PEBBLE, BLOCK_STICK, BLOCK_TALL_GRASS, BLOCK_LEAVES] {
        assert!(is_breakable(id), "{} cannot be collected", block_name(id));
    }
    assert!(is_breakable(oriented(BLOCK_LOG, Axis::X)));
    let live = || RECIPES.iter().filter(|r| !is_retired(r));
    assert!(
        live().any(|r| r.output.0 == BLOCK_STONE_AXE_HEAD && r.inputs.iter().all(|&(b, _)| b == BLOCK_PEBBLE)),
        "no way from loose stones to an axe head"
    );
    let makes_planks = live().any(|r| {
        r.output.0 == BLOCK_PLANKS && r.inputs.iter().all(|&(b, _)| b == BLOCK_LOG || b == BLOCK_STONE_AXE)
    });
    assert!(makes_planks, "no way from a log and a stone axe to planks");
    assert!(
        break_seconds_with(BLOCK_STONE, Some(BLOCK_WEDGED_PICKAXE)).is_some() && block_drop(BLOCK_STONE) == Some(BLOCK_COBBLESTONE),
        "no way from rock to a building block"
    );
}

#[test]
fn what_you_build_can_be_taken_down_again() {
    // A placeable block you cannot break is a mistake the player
    // cannot undo. Natural rock and standing timber are not
    // placeable, so this holds for everything they can actually put
    // down.
    //
    // **With the tool that produced it**, which is the ore's
    // amendment to this rule. An ore block is placeable and hands
    // will not shift it -- but the only way to be holding one is to
    // have cut it out of a wall with a pick, and the pick does not
    // evaporate. What the rule is really about is a player stranding
    // themselves, and nobody can strand themselves with a block they
    // could only have got by owning the undo.
    for &id in PLACEABLE_BLOCKS {
        if matches!(block_kind(id), BLOCK_LOG | BLOCK_BIRCH_LOG) {
            continue; // placed against a face, so it lands lying or upright
        }
        let by_hand = is_breakable(id) || !is_collidable(id);
        // "The tool its own tier demands", which is the tool the
        // player necessarily had: the only placeable blocks hands
        // will not shift are ore, and ore comes out of a wall with a
        // pick or not at all. Asked of every pick rather than of the
        // flint one, because iron ore is now gated on copper -- and
        // a player holding iron ore is a player holding a copper
        // pick, which is the whole of what this rule is checking.
        let by_the_tool_that_won_it = crate::blocks::BLOCKS
            .iter()
            .filter(|b| b.tool.is_some())
            .any(|tool| is_breakable_with(id, Some(tool.id)));
        assert!(
            by_hand || by_the_tool_that_won_it,
            "{} can be placed but never removed",
            block_name(id)
        );
    }
}
