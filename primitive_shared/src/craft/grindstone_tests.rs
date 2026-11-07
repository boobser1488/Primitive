use super::*;
use crate::notice::Notice;
use crate::tools::{blunt_step, is_hardened, steeled, with_edge, BLUNTEST};
use crate::types::{is_known_block, BLOCK_BRONZE_AXE, BLOCK_IRON_AXE, BLOCK_STICK};

/// A bronze axe at its bluntest, worn a little past its third step.
fn blunt_bronze() -> Stack {
    let edge = crate::tools::edge_swings(BLOCK_BRONZE_AXE).unwrap();
    Stack::worn(with_edge(BLOCK_BRONZE_AXE, BLUNTEST), 1, edge * 3 + 5)
}

/// `turns` turns at a stone with `water`, as the server runs them.
fn ground(mut tool: Stack, mut water: u8, turns: u32) -> (Stack, u8, Vec<Notice>) {
    let mut said = Vec::new();
    let mut dry = 0;
    for n in 1..=turns {
        if water == 0 {
            dry += 1;
        }
        let t = turn(tool, water, n, dry);
        tool = t.tool;
        water = t.water;
        said.extend(t.said);
    }
    (tool, water, said)
}

#[test]
fn every_trough_level_is_an_id_the_game_writes_and_nothing_else_is() {
    for w in 0..=TROUGH_FULL {
        let id = with_water(w);
        assert_eq!(water(id), w);
        assert!(is_valid(id) && is_known_block(id));
    }
    assert!(!is_known_block(BLOCK_GRINDSTONE | (1 << crate::types::WOOD_LOW_SHIFT)), "a grindstone in a wood is invented");
}

#[test]
fn a_jug_of_river_water_fills_the_trough_and_a_full_one_says_so() {
    assert_eq!(gesture(with_water(0), Some(BLOCK_JUG_WATER)), Gesture::Fill(with_water(TROUGH_FULL)));
    assert_eq!(gesture(with_water(TROUGH_FULL), Some(BLOCK_JUG_WATER)), Gesture::Refused(Notice::GrindstoneTroughFull));
}

#[test]
fn an_edged_tool_is_ground_and_anything_else_is_refused() {
    assert_eq!(gesture(with_water(3), Some(BLOCK_BRONZE_AXE)), Gesture::Turn);
    assert!(turns_by_holding(with_water(0), Some(BLOCK_BRONZE_AXE)));
    assert_eq!(gesture(with_water(3), Some(BLOCK_STICK)), Gesture::Refused(Notice::GrindstoneWantsEdge));
    assert_eq!(gesture(with_water(3), None), Gesture::Nothing);
    assert!(!turns_by_holding(with_water(3), None));
}

#[test]
fn nine_turns_bring_the_bluntest_edge_back_at_the_whetstones_price_in_metal() {
    let blunt = blunt_bronze();
    let (sharp, _, said) = ground(blunt, TROUGH_FULL, TURNS_A_STEP * u32::from(BLUNTEST));
    assert_eq!(blunt_step(sharp.block), 0, "nine turns left the edge at step {}", blunt_step(sharp.block));
    assert_eq!(sharp.wear(), crate::tools::hone(blunt).wear(), "the stone took other metal than a whetstone would");
    assert!(sharp.wear() > blunt.wear(), "grinding gave wear back");
    assert!(said.contains(&Notice::GrindstoneSharp), "the sharp edge was not said");
    let (half, _, _) = ground(blunt, TROUGH_FULL, TURNS_A_STEP);
    assert_eq!(blunt_step(half.block), BLUNTEST - 1, "three turns are one step");
}

#[test]
fn a_wet_stone_drinks_the_trough_a_measure_every_few_turns() {
    let (_, left, _) = ground(blunt_bronze(), TROUGH_FULL, TURNS_A_MEASURE * 2);
    assert_eq!(left, TROUGH_FULL - 2);
    let (_, dry, _) = ground(blunt_bronze(), 1, TURNS_A_MEASURE * 3);
    assert_eq!(dry, 0, "the water outlasted the turns");
}

#[test]
fn a_dry_stone_draws_the_temper_out_of_steel_and_a_wet_one_never_does() {
    let edge = crate::tools::edge_swings(steeled(BLOCK_IRON_AXE)).unwrap();
    let steel = Stack::worn(with_edge(steeled(BLOCK_IRON_AXE), BLUNTEST), 1, edge * 3 + 5);
    assert!(is_hardened(steel.block));
    let (wet, _, said) = ground(steel, TROUGH_FULL, 9);
    assert!(is_hardened(wet.block), "a wet stone softened steel");
    assert!(!said.contains(&Notice::GrindstoneTemperLost));
    let (dry, _, said) = ground(steel, 0, 9);
    assert!(!is_hardened(dry.block), "nine dry turns left the temper in");
    assert_eq!(said.first(), Some(&Notice::GrindstoneDry), "the dry stone was not said first");
    assert!(said.contains(&Notice::GrindstoneTemperLost), "the lost temper was not said");
    assert_eq!(blunt_step(dry.block), 0, "a dry stone still grinds");
}

#[test]
fn bronze_ground_dry_comes_off_sharp_and_unharmed() {
    let (dry, _, said) = ground(blunt_bronze(), 0, 9);
    assert_eq!(blunt_step(dry.block), 0);
    assert!(!said.contains(&Notice::GrindstoneTemperLost));
}
