use super::*;

/// **A hive is stuck to one tree for as long as it is a hive.** The wall
/// it is stuck to lives in the spare wood bits (`hive_side`) and the
/// honey lives in the variant, and every step of a hive's life rebuilt
/// the block out of the honey alone (`bees::hive_holding`): robbing it
/// and filling it again both threw the wall away, and a hive that had
/// forgotten its wall snapped to north -- comb on the far side of its
/// cell, seven sixteenths of daylight between it and a trunk that was
/// anywhere but north ("улей не прикреплён к дереву").
#[test]
fn a_hive_stays_on_the_tree_it_grew_on_through_being_robbed_and_filling_again() {
    use crate::bees::{hive_holding, honey_in, HIVE_FULL};
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let full = hive_against(hive_holding(HIVE_FULL), facing);
        assert_eq!(hive_side(full), facing);
        // Robbed: the empty comb left in the cell is on the same wall.
        let empty = block_residue(full);
        assert_eq!(honey_in(empty), 0, "a robbed hive kept its honey");
        assert_eq!(hive_side(empty), facing, "a robbed {facing:?} hive changed trees");
        // ...and filling again, a comb at a time, never moves it either.
        let mut hive = empty;
        while let Some(next) = ripens_into(hive) {
            hive = next;
            assert_eq!(hive_side(hive), facing, "a filling {facing:?} hive changed trees");
            assert!(is_known_block(hive), "a filling {facing:?} hive became a block nobody knows");
        }
        assert_eq!(honey_in(hive), HIVE_FULL, "a hive stopped filling before it was full");
    }
}

/// **A pot of earth grows what a pot grows**: the berries, the herbs and
/// the sown crops, and nothing that would be a tree on a windowsill.
#[test]
fn a_pot_of_earth_is_ground_for_a_bush_and_not_for_a_tree() {
    for plant in [BLOCK_BILBERRY, BLOCK_STRAWBERRY, BLOCK_BERRY_BUSH, BLOCK_FERN, BLOCK_FLOWER, BLOCK_SEEDS] {
        assert!(can_grow_on(plant, BLOCK_PLANTER), "{} will not grow in a pot", block_name(plant));
    }
    for wrong in [BLOCK_CACTUS, BLOCK_LEAVES] {
        assert!(!can_grow_on(wrong, BLOCK_PLANTER), "{} grew in a pot", block_name(wrong));
    }
    // ...and a pot is a block like any other: it is set down, not planted,
    // so nothing holds it up and nothing has to.
    assert!(!needs_support(BLOCK_PLANTER), "a pot of earth is held up by something");
    assert!(is_known_block(BLOCK_PLANTER));
}

/// **A stake stands on a floor or is driven into a wall**, and each is
/// held by the cell it is in or against: put one anywhere else and the
/// rules that take away what nothing holds take it away.
#[test]
fn a_stake_is_held_by_the_floor_it_stands_on_or_the_wall_it_is_driven_into() {
    let upright = placed(BLOCK_STAKE, 0.0, (0, 1, 0));
    assert!(stake_is_upright(upright), "a stake put on a floor did not stand up");
    assert_eq!(support_at(upright), (0, -1, 0));
    assert!(can_grow_on(upright, BLOCK_STONE), "a stake will not stand on stone");
    assert!(!can_grow_on(upright, BLOCK_AIR), "a stake stood in the air");

    // Driven in: the facing is the wall that was clicked, and the cell
    // it names is that wall.
    for (clicked, wall) in [((0, 0, 1), (0, 0, -1)), ((1, 0, 0), (-1, 0, 0)), ((0, 0, -1), (0, 0, 1)), ((-1, 0, 0), (1, 0, 0))] {
        let driven = placed(BLOCK_STAKE, 0.0, clicked);
        assert!(!stake_is_upright(driven), "{clicked:?}: a stake driven into a wall stood up instead");
        assert_eq!(support_at(driven), wall, "{clicked:?}: the stake hangs from the wrong cell");
        assert!(can_grow_on(driven, BLOCK_STONE), "{clicked:?}: a stake will not go into stone");
        assert!(!can_grow_on(driven, BLOCK_WATER), "{clicked:?}: a stake was driven into water");
        assert!(needs_support(driven), "a stake hangs on nothing");
        assert!(is_known_block(driven), "a driven stake is an id the anti-cheat refuses");
    }
    assert!(is_known_block(upright), "a standing stake is an id the anti-cheat refuses");
}

/// **A rack is four cells and one frame**: two along its ridge and two
/// high, any of which names the same anchor and the same three partners.
#[test]
fn every_cell_of_a_rack_names_the_same_four_cells_and_the_same_anchor() {
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let anchor = (10, 4, -7);
        let cells = rack_cells(anchor, facing);
        assert_eq!(cells.len(), 4);
        let mut seen: Vec<(i32, i32, i32)> = cells.iter().map(|&(at, _)| at).collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 4, "{facing:?}: two cells of one rack are the same cell");
        for &(at, id) in &cells {
            assert_eq!(rack_anchor(at, id), anchor, "{facing:?}: a cell of the rack lost its anchor");
            let partners = rack_partners(at, id);
            assert_eq!(partners.len(), 3);
            let whole = rack_whole(at, id, |cell| cells.iter().find(|&&(c, _)| c == cell).map(|&(_, there)| there));
            assert!(whole, "{facing:?}: a rack standing in its own four cells is not whole");
            // ...and a lone cell, which is what an older save holds, is not.
            assert!(!rack_whole(at, id, |_| None), "{facing:?}: a rack with no partners is whole");
        }
    }
}

/// What hangs on a rack rides in the bits its cells have spare, two a
/// cell and four a column, and the anti-cheat takes every one of them.
#[test]
fn a_rack_cell_carries_what_hangs_on_it_and_is_still_a_known_block() {
    for facing in [Facing::North, Facing::South] {
        for far in [false, true] {
            for top in [false, true] {
                let cell = rack_cell(facing, far, top);
                assert!(is_known_block(cell), "a bare rack cell is refused");
                for bits in 0..4u8 {
                    let hung = with_rack_goods(cell, bits);
                    assert_eq!(rack_goods(hung), bits);
                    assert_eq!(rack_shape(hung), cell, "the goods changed which cell this is");
                    assert_eq!(block_facing(hung), facing);
                    assert_eq!(rack_is_far(hung), far);
                    assert_eq!(rack_is_top(hung), top);
                    assert!(is_known_block(hung), "a rack with {bits} hanging on it is refused");
                }
            }
        }
    }
    // The column reads bottom bits then top bits, which is how a rack
    // says which of the fifteen things in `rack::HANGING` is on it.
    let bottom = with_rack_goods(rack_cell(Facing::North, false, false), 0b10);
    let top = with_rack_goods(rack_cell(Facing::North, false, true), 0b11);
    assert_eq!(rack_column_goods(bottom, top), 0b1110);
}

#[test]
fn the_tinder_bracket_grows_on_dead_wood_and_on_nothing_else() {
    // The rule that keeps the fungus a thing you find rather than a
    // thing you farm. It wants timber under it, so a player who
    // wants a crop of them has to lay the timber first -- and it
    // refuses every floor its cousins accept, which is what stops
    // "a fungus" meaning "the mushroom with a different picture".
    for wood in [BLOCK_LOG, BLOCK_BIRCH_LOG, BLOCK_PLANKS, BLOCK_BIRCH_PLANKS] {
        assert!(
            can_grow_on(BLOCK_BRACKET_FUNGUS, wood),
            "the bracket refused {}",
            block_name(wood)
        );
    }
    for not_wood in [
        BLOCK_GRASS,
        BLOCK_DIRT,
        BLOCK_STONE,
        BLOCK_GRAVEL,
        BLOCK_SAND,
        BLOCK_ASH,
        BLOCK_LIMESTONE,
    ] {
        assert!(
            !can_grow_on(BLOCK_BRACKET_FUNGUS, not_wood),
            "the bracket grew on {}",
            block_name(not_wood)
        );
    }
    // ...and the mushroom does not move in the other direction: the
    // two fungi are told apart by where they are, so a mushroom on
    // a log would undo the whole distinction.
    assert!(!can_grow_on(BLOCK_MUSHROOM, BLOCK_LOG));
}

#[test]
fn fur_is_a_garment_and_is_told_apart_from_leather_by_its_colour() {
    // Twelve garments became fourteen and none of them gained a
    // picture -- see `garment_tint`. What that costs is that two
    // sets share one drawing, so the tints have to be far enough
    // apart to read at hotbar size. The leather set is the one it
    // could be confused with, and this is the check that says it
    // cannot: a whole step of value between them.
    let fur = garment_tint(BLOCK_FUR_CLOAK).expect("fur is a garment");
    let leather = garment_tint(BLOCK_LEATHER_TUNIC).expect("leather is a garment");
    assert_eq!(fur, garment_tint(BLOCK_FUR_HOOD).expect("so is the hood"));
    let value = |c: [f32; 3]| (c[0] + c[1] + c[2]) / 3.0;
    assert!(
        value(leather) - value(fur) > 0.1,
        "fur {fur:?} and leather {leather:?} are the same weight of colour"
    );
}

#[test]
fn a_jug_takes_the_larder_and_small_food_and_never_a_haunch() {
    // A jug is not a meat safe: what goes off fast and is not small
    // stays out, and the answer to it is the fire, the rack and the salt.
    for perishable in [
        BLOCK_RAW_MEAT,
        BLOCK_COOKED_MEAT,
        BLOCK_ROOT,
        BLOCK_ROASTED_ROOT,
        BLOCK_APPLE,
        BLOCK_BREAD,
        BLOCK_MUSHROOM,
    ] {
        assert!(!pours(perishable), "{} may be poured into a jug", block_name(perishable));
    }
    // **Every perishable that does pour is aged inside the jug**
    // (`seal::aged_inside`), which is what the list was once refused for:
    // a jug the rot clock could not see into was a larder that stopped
    // time. Walked over every kind, so a food added to the list later is
    // held to the same clock the day it is added.
    for id in 0..1024 as BlockId {
        if !crate::blocks::is_defined(id) || !pours(id) || !crate::food::is_perishable(id) {
            continue;
        }
        let jug = crate::inventory::filled_jug(id, 4);
        let aged = (1..=2000u64).fold(jug, |jug, step| crate::seal::aged_inside(&jug, step).unwrap_or(jug));
        assert_eq!(
            crate::seal::goods_inside(&aged).map(|(goods, _)| goods),
            Some(BLOCK_ROTTEN),
            "{} in a jug never went off: the jug stopped its clock",
            block_name(id)
        );
    }
}

#[test]
fn a_handful_of_the_ground_pours_into_a_jug_and_a_whole_block_of_it_does_not() {
    // What a spade gives is the handful, and the handful is what is in the
    // pack; the jug judges the item by its kind, not by the block it was
    // dug out of. Every rock's handful, since the rock rides in the id.
    for handful in [BLOCK_HANDFUL_EARTH, BLOCK_HANDFUL_SAND, BLOCK_HANDFUL_GRAVEL, BLOCK_HANDFUL_CLAY] {
        assert!(pours(handful), "{} does not pour into a jug", block_name(handful));
        for variant in 1..8 as BlockId {
            let of_a_rock = handful | (variant << 10);
            assert!(pours(of_a_rock), "{} (variant {variant}) does not pour", block_name(handful));
        }
    }
    assert!(pours(BLOCK_SALT), "salt does not pour into a jug");
    for block in [BLOCK_SAND, BLOCK_GRAVEL, BLOCK_DIRT] {
        assert!(!pours(block), "a whole block of {} pours into a jug", block_name(block));
    }
    assert_eq!(crate::inventory::jug_room(None, BLOCK_HANDFUL_SAND), crate::inventory::JUG_UNITS);
}

#[test]
fn everything_that_pours_is_something_a_player_can_actually_hold() {
    // A pourable that does not stack is a contradiction: the whole
    // gesture is "a handful of this goes in", and a handful of one
    // axe is not a handful.
    for id in 0..=u8::MAX as BlockId {
        if !is_known_block(id) || !pours(id) {
            continue;
        }
        assert!(
            stack_limit(id) > 1,
            "{} pours but stacks to one",
            block_name(id)
        );
        assert!(
            tool_durability(id).is_none(),
            "{} pours but wears out, and wear lives where the contents do",
            block_name(id)
        );
    }
}

#[test]
fn a_jug_stacks_to_one_because_its_contents_do_not_split() {
    // A slot holds one number for whatever is in the jug (see
    // `inventory::jug_contents`), so two jugs in one square cannot
    // both be described. If this ever goes back to four, a pack of
    // jugs is a pack of jugs that all hold the same thing.
    assert_eq!(stack_limit(BLOCK_JUG), 1);
}

#[test]
fn negative_coords_map_correctly() {
    // -1 should land in chunk -1, local index 15 (last cell), not panic
    // or wrap into chunk 0 the way naive `%` would.
    let (pos, lx, lz) = ChunkPos::from_global(-1, -1);
    assert_eq!(pos, ChunkPos::new(-1, -1));
    assert_eq!(lx, 15);
    assert_eq!(lz, 15);
}

#[test]
fn chunk_index_roundtrip() {
    let mut chunk = Chunk::generate_flat(ChunkPos::new(0, 0));
    chunk.set(3, 0, 7, BLOCK_STONE);
    assert_eq!(chunk.get(3, 0, 7), BLOCK_STONE);
    assert_eq!(chunk.get(0, 0, 0), BLOCK_GRASS);
}

#[test]
fn block_properties_are_consistent() {
    assert!(!is_opaque(BLOCK_AIR));
    assert!(is_opaque(BLOCK_STONE));
    assert_eq!(light_opacity(BLOCK_AIR), 0);
    assert!(light_emission(BLOCK_GLOWSTONE) > 0);
    // A client must not be able to place air (that's what breaking is
    // for) or water (there's no bucket).
    assert!(!is_placeable(BLOCK_AIR));
    assert!(!is_placeable(BLOCK_WATER));
    // Dressed stone is deliberately not placeable: it cannot be
    // broken by hand, and a block you can put down and never pick
    // up is a mistake with no undo. Cobblestone is what you build
    // with.
    assert!(!is_placeable(BLOCK_STONE));
    assert!(is_placeable(BLOCK_COBBLESTONE));
    for &id in PLACEABLE_BLOCKS {
        assert!(is_known_block(id), "{id} is placeable but unknown");
    }
}

#[test]
fn the_list_of_what_can_be_placed_and_the_flag_that_says_so_are_one_answer() {
    // **Two encodings of one rule.** `is_placeable` reads a `bool`
    // off the block's own row; `PLACEABLE_BLOCKS` is that same set
    // written out by hand, and its own doc comment says so. Nothing
    // derived one from the other, so they were free to drift, and
    // they did -- wool arrived with `placeable: true` on its row and
    // never reached the list.
    //
    // What that cost is only visible in the test world, because the
    // gallery `showcase` lays out is read off the list: a bale of
    // wool -- a block whose own doc explains that players will lay a
    // floor of it for the look of the thing -- was the one placeable
    // block missing from the field of one of everything. The next
    // divergence need not be so cheap, which is why this is a test
    // rather than a fix.
    let by_flag: Vec<&str> = ALL_BLOCK_IDS
        .iter()
        .filter(|&&(id, _)| is_placeable(id))
        .map(|&(_, name)| name)
        .collect();
    let mut listed: Vec<&str> = PLACEABLE_BLOCKS.iter().map(|&id| block_name(id)).collect();
    listed.sort_unstable();
    let mut by_flag_sorted = by_flag.clone();
    by_flag_sorted.sort_unstable();
    assert_eq!(
        listed, by_flag_sorted,
        "the hand-written list and the `placeable` column disagree"
    );
    // ...and the list says each block once, or the gallery draws one
    // of them twice and stops being one of everything.
    let mut unique = listed.clone();
    unique.dedup();
    assert_eq!(unique.len(), listed.len(), "a block is listed twice");
}

#[test]
fn chunk_distance_is_chebyshev() {
    assert_eq!(
        ChunkPos::new(0, 0).chebyshev_distance(ChunkPos::new(3, -5)),
        5
    );
}

#[test]
fn a_chunk_at_the_end_of_the_number_line_is_far_away_rather_than_a_panic() {
    // A `ChunkPos` arrives off a socket, and the first thing done
    // with one is this subtraction. `i32::MIN` overflowed it: a
    // panic on the reader task in debug, and in release a *negative*
    // distance that sailed through the anti-cheat's range check and
    // set the generator to work on the far side of the world.
    let here = ChunkPos::new(0, 0);
    for absurd in [
        ChunkPos::new(i32::MIN, 0),
        ChunkPos::new(0, i32::MIN),
        ChunkPos::new(i32::MAX, i32::MIN),
        ChunkPos::new(i32::MIN, i32::MIN),
    ] {
        let d = here.chebyshev_distance(absurd);
        assert!(d > 0, "{absurd:?} came out {d} chunks away");
        assert_eq!(d, here.chebyshev_distance(absurd), "not symmetric in itself");
    }
    // ...and the far corner measured from the other far corner is
    // still a number, not a wrap.
    assert!(ChunkPos::new(i32::MIN, i32::MIN).chebyshev_distance(ChunkPos::new(i32::MAX, i32::MAX)) > 0);
}

/// **"Горящий костёр" is not a thing to carry.** Every way a pack is
/// filled -- breaking a block, a recipe, the give list -- has to hand over
/// the thing, never one of its passing states, and a state's own carried
/// form must itself be a thing (or nothing), or the save repair would
/// swap one piece of junk for another.
#[test]
fn no_block_and_no_recipe_puts_a_passing_state_in_a_pack() {
    for &(id, name) in ALL_BLOCK_IDS {
        if let Some(drop) = block_drop(id) {
            assert!(!is_passing_state(drop), "breaking {name} gives the state {}", block_name(drop));
        }
        if let Some((also, _)) = also_drops(id) {
            assert!(!is_passing_state(also), "breaking {name} also gives the state {}", block_name(also));
        }
        if is_passing_state(id) {
            if let Some(thing) = carried_form(id) {
                assert!(!is_passing_state(thing), "{name} is carried as the state {}", block_name(thing));
            }
        } else {
            assert_eq!(carried_form(id), Some(id), "{name} is a thing and is carried as itself");
        }
    }
    for recipe in crate::crafting::RECIPES {
        assert!(
            !is_passing_state(recipe.output.0),
            "the recipe {} makes the state {}",
            recipe.name,
            block_name(recipe.output.0)
        );
    }
}

#[test]
fn a_lit_campfire_is_carried_as_a_campfire_and_a_flame_as_nothing() {
    assert_eq!(carried_form(BLOCK_CAMPFIRE_LIT), Some(BLOCK_CAMPFIRE));
    assert_eq!(carried_form(BLOCK_BURNING_LOG), None);
    // A lit torch in the hand is a thing a player holds on purpose.
    assert!(!is_passing_state(BLOCK_TORCH_LIT));
}

/// **A barter stall out of an old save is a chest, facing the way it
/// faced**, and nothing that is still a block is retired. The stall's id is
/// the only thing that names it now (`RETIRED_STALL`), and it is no block.
#[test]
fn a_retired_stall_comes_back_a_chest_facing_the_way_it_faced_and_nothing_else_is_retired() {
    assert!(!crate::blocks::is_defined(RETIRED_STALL), "the stall's id is a block again");
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let stall = RETIRED_STALL | ((facing as BlockId) << ORIENTATION_SHIFT);
        let now = retired_as(stall).expect("a stall out of an old save was left as it was");
        assert_eq!(block_kind(now), BLOCK_CHEST, "a stall became something other than a chest");
        assert!(is_known_block(now), "a stall facing {facing:?} became an id the game could not write");
        assert_eq!(block_facing(now), facing, "the chest a stall became was turned");
    }
    for kind in 0..1024 {
        if crate::blocks::is_defined(kind) {
            assert_eq!(retired_as(kind), None, "{} is a block and was retired", block_name(kind));
        }
    }
}
