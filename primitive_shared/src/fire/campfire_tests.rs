use super::*;
use crate::types::{block_drop, burnt_out, is_known_block, lights_into, BLOCK_FIREPIT, BLOCK_KILN_LIT};

/// **Every ring keeps its rock through every state of its fire**, and every
/// id that says so is one the anti-cheat and a save both accept. The rock is
/// in bits a campfire never used and the state in the field the smoke
/// already lived in, so a lit granite ring that goes out has to come back a
/// burnt granite ring, struck again a small granite fire, and picked up a
/// granite campfire -- the round a player takes one through in an evening.
#[test]
fn a_ring_keeps_its_rock_through_lighting_burning_out_and_being_picked_up() {
    for rock in 0..crate::ground::ROCKS.len() {
        let laid = in_rock(BLOCK_CAMPFIRE, rock);
        assert_eq!(campfire_rock(laid), rock, "rock {rock} did not survive being written");
        assert!(is_known_block(laid), "a laid ring of rock {rock} is an invented id");
        assert!(!is_burnt(laid));
        let lit = lights_into(laid).expect("a laid ring lights");
        assert_eq!(campfire_rock(lit), rock, "lighting changed the ring's rock");
        assert_eq!(flame_of(lit), Some(Flame::Kindling), "a fire just struck is not small");
        for flame in [Flame::Steady, Flame::Smouldering, Flame::Kindling, Flame::Roaring] {
            let burning = with_flame(lit, flame);
            assert_eq!(flame_of(burning), Some(flame));
            assert_eq!(campfire_rock(burning), rock, "{flame:?} changed the ring's rock");
            assert!(is_known_block(burning), "a {flame:?} fire in rock {rock} is an invented id");
            let out = burnt_out(burning).expect("a lit ring goes out");
            assert!(is_burnt(out), "a fire that went out looks like one never lit");
            assert_eq!(campfire_rock(out), rock, "going out changed the ring's rock");
            assert!(is_known_block(out));
            assert_eq!(block_drop(out), Some(laid), "a burnt ring picked up is not the ring it was");
        }
    }
}

/// The ids a client could send that mean nothing are refused: a rock past
/// the table, and a cold ring in a lit fire's state.
#[test]
fn a_rock_past_the_table_or_a_cold_ring_with_a_flame_is_an_invented_id() {
    let past = BLOCK_CAMPFIRE | ROCK_MASK;
    assert!(crate::ground::ROCKS.len() < 16);
    assert!(!is_known_block(past), "rock {} was taken", campfire_rock(past));
    assert!(!is_known_block(BLOCK_CAMPFIRE | (3 << crate::types::VARIANT_SHIFT)), "a laid ring with a roaring flame");
}

/// **A fire shows how much it has left**: small while it catches and again
/// on its last minute, tall when it is stacked and hot, steady between --
/// and smoky over green wood whatever else is true, because the plume and
/// the flame must not disagree.
#[test]
fn the_flame_is_small_while_a_fire_catches_or_runs_low_and_tall_when_it_is_stacked() {
    // Struck: the laid fire's four minutes, still cold.
    assert_eq!(flame_for(240.0, 30.0, false), Flame::Kindling);
    // Up to heat on what it was laid with.
    assert_eq!(flame_for(220.0, 650.0, false), Flame::Steady);
    // Two logs on it, and hot.
    assert_eq!(flame_for(240.0 + 360.0, 700.0, false), Flame::Roaring);
    // ...but not the moment they went on a cold one.
    assert_eq!(flame_for(600.0, 400.0, false), Flame::Steady);
    // The last stick.
    assert_eq!(flame_for(20.0, 650.0, false), Flame::Kindling);
    // Green wood, however much.
    assert_eq!(flame_for(900.0, 700.0, true), Flame::Smouldering);
}

/// **The smoke a save already has reads as the smoke it was**: the server
/// wrote `wildfire::SMOULDERING` on green-wood fires before there were four
/// flames, and that value is the smoulder; a roaring fire, whose field has
/// the same bit in it, is not smoky.
#[test]
fn a_smouldering_fire_from_an_old_save_still_smoulders_and_a_roaring_one_does_not() {
    use crate::wildfire::{smoulders, with_smoulder, SMOULDERING};
    let old = BLOCK_CAMPFIRE_LIT | SMOULDERING;
    assert_eq!(flame_of(old), Some(Flame::Smouldering));
    assert!(smoulders(old));
    assert!(!smoulders(with_flame(BLOCK_CAMPFIRE_LIT, Flame::Roaring)), "a roaring fire read as a smoky one");
    let granite = in_rock(BLOCK_CAMPFIRE_LIT, 3);
    assert_eq!(campfire_rock(with_smoulder(granite, true)), 3, "the smoke took the ring's rock off");
    assert_eq!(flame_of(with_smoulder(with_smoulder(granite, true), false)), Some(Flame::Steady));
    // A fire pit carries a flame and no rock; a kiln neither.
    assert_eq!(flame_of(with_flame(BLOCK_FIREPIT_LIT, Flame::Roaring)), Some(Flame::Roaring));
    assert_eq!(in_rock(BLOCK_FIREPIT, 3), BLOCK_FIREPIT);
    assert_eq!(with_flame(BLOCK_KILN_LIT, Flame::Roaring), BLOCK_KILN_LIT, "a kiln's facing was written over");
}

/// **A ring built of granite cobble is a granite ring**: the craft keeps
/// the rock it took the most of, as furniture keeps its boards' wood.
#[test]
fn a_campfire_crafted_from_granite_cobble_is_a_ring_of_granite() {
    use crate::crafting::{craft, Attempt, Heat, RECIPES};
    use crate::inventory::Inventory;
    use crate::types::{BLOCK_GRANITE_COBBLE, BLOCK_STICK};
    let recipe = RECIPES.iter().find(|r| r.output.0 == BLOCK_CAMPFIRE).expect("the campfire row");
    let mut pack = Inventory::new();
    pack.add(BLOCK_GRANITE_COBBLE, 3);
    pack.add(BLOCK_STICK, 4);
    assert!(craft(&mut pack, recipe, Heat::NONE, Attempt::Succeeds).is_made(), "the ring was not made of granite cobble");
    let granite = crate::ground::ROCKS.iter().position(|r| r.cobble == BLOCK_GRANITE_COBBLE).unwrap();
    let made: Vec<BlockId> = pack.slots().iter().flatten().map(|stack| stack.block).collect();
    assert_eq!(made, vec![in_rock(BLOCK_CAMPFIRE, granite)], "the ring came out of another rock");
}

/// **A cairn is of the rock of its pebbles, and comes apart into them.**
/// "Сделай из разных пород": a cairn piled of granite pebbles is a granite
/// cairn (`carries_rock`, the ring's four bits), every rock's cairn is an id
/// the anti-cheat and a save accept, and taking one apart gives back the
/// six pebbles of its own rock -- not six common ones, which would have
/// turned granite into stone by way of a heap.
#[test]
fn a_cairn_piled_of_granite_pebbles_is_granite_and_comes_apart_into_six_granite_pebbles() {
    use crate::crafting::{craft, Attempt, Heat, RECIPES};
    use crate::inventory::Inventory;
    use crate::types::{block_drop_count, BLOCK_CAIRN, BLOCK_GRANITE_PEBBLE};
    let recipe = RECIPES.iter().find(|r| r.output.0 == BLOCK_CAIRN).expect("the cairn row");
    let mut pack = Inventory::new();
    pack.add(BLOCK_GRANITE_PEBBLE, 6);
    assert!(craft(&mut pack, recipe, Heat::NONE, Attempt::Succeeds).is_made(), "no cairn of granite pebbles");
    let granite = crate::ground::ROCKS.iter().position(|r| r.pebble == BLOCK_GRANITE_PEBBLE).unwrap();
    let made: Vec<BlockId> = pack.slots().iter().flatten().map(|stack| stack.block).collect();
    assert_eq!(made, vec![in_rock(BLOCK_CAIRN, granite)], "the cairn came out of another rock");
    for (rock, stones) in crate::ground::ROCKS.iter().enumerate() {
        let cairn = in_rock(BLOCK_CAIRN, rock);
        assert!(is_known_block(cairn), "the cairn of rock {rock} is an id nobody accepts");
        assert_eq!(campfire_rock(cairn), rock);
        assert_eq!(block_drop(cairn), Some(stones.pebble), "the cairn of rock {rock} comes apart into another rock");
        assert_eq!(block_drop_count(cairn), 6);
    }
    assert!(!is_known_block(BLOCK_CAIRN | STATE_MASK), "a cairn with a fire's state in it was taken");
}

/// **A cairn stands on ground, never on another cairn or on leaves.**
/// "Пусть ставить можно только на твердую поверхность а не на друг друга":
/// stacked cairns were a tower of dice, and a heap of stones on a crown is
/// one the wind would have had down.
#[test]
fn a_cairn_stands_on_solid_ground_and_not_on_another_cairn_or_a_crown() {
    use crate::types::{can_grow_on, needs_support, BLOCK_CAIRN, BLOCK_DIRT, BLOCK_GRASS, BLOCK_LEAVES, BLOCK_STONE, BLOCK_WATER};
    assert!(needs_support(BLOCK_CAIRN), "a cairn stays where nothing holds it");
    for ground in [BLOCK_GRASS, BLOCK_DIRT, BLOCK_STONE] {
        assert!(can_grow_on(BLOCK_CAIRN, ground), "a cairn cannot be piled on {ground}");
    }
    for ground in [BLOCK_CAIRN, in_rock(BLOCK_CAIRN, 3), BLOCK_LEAVES, BLOCK_WATER] {
        assert!(!can_grow_on(BLOCK_CAIRN, ground), "a cairn stands on {ground}");
    }
}
