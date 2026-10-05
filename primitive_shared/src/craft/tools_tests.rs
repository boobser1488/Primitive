use super::*;
use crate::types::{break_seconds_with, is_known_block, tool_durability, BLOCK_IRON_ORE, BLOCK_LOG, BLOCK_STONE};

#[test]
fn a_blunt_tool_is_slower_and_a_honed_one_is_as_fast_as_new() {
    let sharp = break_seconds_with(BLOCK_STONE, Some(BLOCK_BRONZE_PICKAXE)).unwrap();
    let mut last = sharp;
    for step in 1..=BLUNTEST {
        let blunt = break_seconds_with(BLOCK_STONE, Some(with_edge(BLOCK_BRONZE_PICKAXE, step))).unwrap();
        assert!(blunt > last, "step {step} of the edge is no slower than the one before it");
        last = blunt;
    }
    assert!(last <= sharp * 2.0 + 1e-4, "a blunt pick stopped working rather than working slowly");

    let blunt = Stack::worn(with_edge(BLOCK_BRONZE_PICKAXE, BLUNTEST), 1, 250);
    let honed = hone(blunt);
    assert_eq!(blunt_step(honed.block), 0);
    assert_eq!(
        break_seconds_with(BLOCK_STONE, Some(honed.block)),
        Some(sharp),
        "a honed pick is not as quick as a new one"
    );
}

#[test]
fn honing_grinds_off_the_rest_of_the_edge_and_never_adds_life() {
    // The price, in both directions. A pick honed the swing after it
    // dulled has thrown a whole edge away; one worked nearly to the next
    // step pays almost nothing for its edge -- and neither of them is a
    // single swing further from breaking than it was.
    let edge = edge_swings(BLOCK_COPPER_PICKAXE).unwrap();
    let just_dulled = hone(Stack::worn(with_edge(BLOCK_COPPER_PICKAXE, 1), 1, edge));
    assert_eq!(just_dulled.damage, 2 * edge, "honing a fresh dull step was not dear");
    let nearly_next = hone(Stack::worn(with_edge(BLOCK_COPPER_PICKAXE, 1), 1, 2 * edge - 1));
    assert_eq!(nearly_next.damage, 2 * edge, "honing at the end of a step was not cheap");

    let life = tool_durability(BLOCK_COPPER_PICKAXE).unwrap();
    for damage in 0..life {
        let honed = hone(Stack::worn(with_edge(BLOCK_COPPER_PICKAXE, 2), 1, damage));
        assert!(honed.damage >= damage, "honing at {damage} gave wear back");
        assert!(honed.damage < life, "honing at {damage} broke the pick");
    }
}

#[test]
fn a_fine_hand_at_the_stone_grinds_less_than_the_whetstone_and_a_ruined_one_no_less() {
    use crate::minigame::Verdict;
    let edge = edge_swings(BLOCK_BRONZE_AXE).unwrap();
    let life = tool_durability(BLOCK_BRONZE_AXE).unwrap();
    for wear in [edge, edge + 3, 2 * edge + edge / 2, life - 2] {
        let dull = Stack::worn(with_edge(BLOCK_BRONZE_AXE, 2), 1, wear);
        let fair = hone_by(dull, Verdict::Fair);
        let fine = hone_by(dull, Verdict::Fine);
        let ruined = hone_by(dull, Verdict::Ruined);
        assert_eq!(fair, hone(dull), "a fair run is not the whetstone's hone");
        assert!(fine.damage <= fair.damage, "a fine run at {wear} ground more than the whetstone");
        assert!(fine.damage >= dull.damage, "a fine run at {wear} gave wear back");
        assert!(fine.damage < life && fair.damage < life && ruined.damage < life, "a hone broke the axe");
        assert_eq!(blunt_step(fine.block), 0);
        assert_eq!(blunt_step(ruined.block), 1, "a ruined run sharpened as well as a good one");
        assert!(ruined.damage >= fair.damage, "a ruined run was cheaper than a fair one");
        // A fine edge dulls where the old one would have: on the boundary.
        let next = (wear / edge + 1) * edge;
        if next < life {
            assert_eq!(blunt_step(after_a_swing(fine.block, next)), 1, "a fine hone moved the boundary");
        }
    }
    // ...and a saw and a bronze chisel take an edge, where a flint chisel chips.
    assert!(takes_an_edge(crate::types::BLOCK_COPPER_SAW) && takes_an_edge(crate::types::BLOCK_BRONZE_CHISEL));
    assert!(!takes_an_edge(crate::types::BLOCK_FLINT_CHISEL) && !takes_an_edge(crate::types::BLOCK_STONE_HAMMER));
}

#[test]
fn an_edge_dulls_a_step_at_a_time_and_stops_at_blunt() {
    let edge = edge_swings(BLOCK_IRON_AXE).unwrap();
    let mut id = BLOCK_IRON_AXE;
    for damage in 1..=edge * 6 {
        id = after_a_swing(id, damage);
        let expected = (damage / edge).min(BLUNTEST as u32) as u8;
        assert_eq!(blunt_step(id), expected, "at {damage} swings");
    }
    // ...and the edge is the same step long after a hone as before one.
    let honed = hone(Stack::worn(id, 1, edge * 3 + 5));
    let mut id = honed.block;
    for damage in honed.damage + 1..honed.damage + edge {
        id = after_a_swing(id, damage);
        assert_eq!(blunt_step(id), 0, "a honed edge dulled early, at {damage}");
    }
    assert_eq!(blunt_step(after_a_swing(id, honed.damage + edge)), 1);
}

#[test]
fn copper_dulls_before_bronze_and_steel_holds_longest() {
    let copper = edge_swings(BLOCK_COPPER_AXE).unwrap();
    let bronze = edge_swings(BLOCK_BRONZE_AXE).unwrap();
    let iron = edge_swings(BLOCK_IRON_AXE).unwrap();
    let steel = edge_swings(steeled(BLOCK_IRON_AXE)).unwrap();
    assert!(copper < iron && iron <= bronze && bronze < steel, "{copper} {iron} {bronze} {steel}");
    assert_eq!(edge_swings(crate::types::BLOCK_FLINT_KNIFE), None, "knapped flint chips, it does not dull");
    assert_eq!(edge_swings(crate::types::BLOCK_FLINT_SPEAR), None, "the spear's bit is the poison's");
}

#[test]
fn wrought_iron_is_bronze_and_steel_is_the_jump() {
    // The claim in the module note, as the times a player sees on a rock.
    let bronze = break_seconds_with(BLOCK_IRON_ORE, Some(BLOCK_BRONZE_PICKAXE)).unwrap();
    let iron = break_seconds_with(BLOCK_IRON_ORE, Some(BLOCK_IRON_PICKAXE)).unwrap();
    let steel = break_seconds_with(BLOCK_IRON_ORE, Some(steeled(BLOCK_IRON_PICKAXE))).unwrap();
    assert!(iron <= bronze, "wrought iron is slower than bronze");
    assert!(iron > bronze * 0.8, "wrought iron is a whole age ahead of bronze again");
    assert!(steel < iron * 0.7, "steeling an iron pick is not worth a kiln");
    // A steeled axe is an axe: no faster on rock than a hand is.
    assert_eq!(
        break_seconds_with(BLOCK_STONE, Some(steeled(BLOCK_IRON_AXE))),
        None,
        "a steeled axe opened rock"
    );
    assert!(break_seconds_with(BLOCK_LOG, Some(steeled(BLOCK_IRON_AXE))).is_some());
}

#[test]
fn the_variant_bits_of_a_tool_mean_its_edge_and_iron_may_be_steeled() {
    for step in 0..=BLUNTEST {
        assert!(is_known_block(with_edge(BLOCK_COPPER_AXE, step)), "a copper axe at step {step}");
        assert!(is_known_block(with_edge(steeled(BLOCK_IRON_PICKAXE), step)));
    }
    assert!(!is_known_block(BLOCK_COPPER_AXE | HARDENED), "steeled copper is an invented id");
    assert!(!is_known_block(crate::types::BLOCK_FLINT_KNIFE | (1 << VARIANT_SHIFT)));
    assert_eq!(steeled(BLOCK_BRONZE_KNIFE), BLOCK_BRONZE_KNIFE);
    assert_eq!(label(BLOCK_IRON_AXE), None);
    assert_eq!(label(steeled(BLOCK_IRON_AXE)), Some("steeled"));
    assert_eq!(label(with_edge(BLOCK_COPPER_KNIFE, BLUNTEST)), Some("blunt"));
}

#[test]
fn a_spear_thrust_does_not_move_when_the_mining_ladder_does() {
    // What the audit found: the thrust was a mining speed. Fifteen is what
    // it came to, and it has to stay fifteen whatever iron is worth at a
    // rock face.
    assert_eq!(SPEAR_THRUST, 15.0);
    assert!(Tier::Iron.speed() < 6.0, "the ladder did not move, so this test proves nothing");
    assert_eq!(blade_factor(Tier::Iron, BLOCK_IRON_KNIFE), 6.0, "the iron knife's cut moved with the pick");
}
