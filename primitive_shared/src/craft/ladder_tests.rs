use super::*;
use crate::crafting::{craft, Attempt, Heat, RECIPES};
use crate::inventory::Inventory;

fn holding(kinds: &[BlockId]) -> Discovered {
    Discovered::from_kinds(kinds.iter().copied())
}

#[test]
fn an_empty_handed_player_stands_on_no_rung_and_is_shown_the_first_thing_to_do() {
    let nobody = Discovered::new();
    assert_eq!(standing_on(&nobody).map(|r| r.age), None);
    assert_eq!(working_towards(&nobody).map(|r| r.age), Some(Age::BareHands));
    assert_eq!(first_step(&nobody), Some(FirstStep::Stone));
}

/// **The rung is marked when the thing is made**, through the real
/// craft path and the real knowledge: this is the promise the page
/// makes, and the one it would be worst to get wrong.
#[test]
fn knapping_a_flake_marks_the_flint_age_as_taken() {
    let flakes = RECIPES.iter().find(|r| r.name == "flint flakes").expect("knapping");
    let mut pack = Inventory::new();
    pack.add(BLOCK_FLINT, 1);
    let mut held = Discovered::new();
    held.note_inventory(&pack);
    let flint = LADDER.iter().find(|r| r.age == Age::Flint).expect("the flint age");
    assert!(!flint.taken(&held), "holding a flint is not having knapped it");

    assert!(craft(&mut pack, flakes, Heat::NONE, Attempt::Succeeds).is_made());
    held.note_inventory(&pack);
    assert!(flint.taken(&held), "a knapped flake did not mark the flint age");
    assert_eq!(standing_on(&held).map(|r| r.age), Some(Age::Flint));
}

/// A rung that fails silently the moment its marks go out of the game
/// is a page that quietly stops working, so the marks are checked to
/// be real blocks -- and a rung with no marks could never be taken.
#[test]
fn every_rung_is_marked_by_real_things_and_wants_real_things() {
    for rung in &LADDER {
        assert!(!rung.marks.is_empty(), "{:?} can never be taken", rung.age);
        assert!(!rung.wants.is_empty(), "{:?} asks for nothing", rung.age);
        for &block in rung.marks.iter().chain(rung.wants) {
            assert!(is_known_block(block_kind(block)), "{:?} names {block}, which is not a block", rung.age);
        }
    }
}

/// Two rungs sharing a mark would light up together, and the page
/// would skip an age the player never reached.
#[test]
fn the_fire_rung_asks_for_a_firepit_and_not_for_stone_a_flint_age_player_cannot_break() {
    let fire = LADDER.iter().find(|rung| rung.age == Age::Fire).unwrap();
    assert!(
        !fire.wants.contains(&BLOCK_COBBLESTONE),
        "the fire rung wants cobblestone, which needs a pick the flint age has not got"
    );
    for want in [BLOCK_STICK, BLOCK_LOG, BLOCK_FLINT] {
        assert!(fire.wants.contains(&want), "the firepit's {want} is missing from the fire rung");
    }
}

#[test]
fn no_two_rungs_are_marked_by_the_same_thing() {
    for (a, rung) in LADDER.iter().enumerate() {
        for other in &LADDER[a + 1..] {
            for &mark in rung.marks {
                assert!(
                    !other.marks.contains(&mark),
                    "{} marks both {:?} and {:?}",
                    block_name(mark),
                    rung.age,
                    other.age,
                );
            }
        }
    }
}

/// The whole point of the page in one assertion: a copper-age player
/// is told there is more above them, and what it wants.
#[test]
fn a_player_holding_copper_is_told_bronze_is_next_and_that_it_wants_tin() {
    let held = holding(&[BLOCK_PEBBLE, BLOCK_FLINT_FLAKE, BLOCK_CAMPFIRE, BLOCK_KILN, BLOCK_COPPER_INGOT]);
    assert_eq!(standing_on(&held).map(|r| r.age), Some(Age::Copper));
    let next = working_towards(&held).expect("bronze is above copper");
    assert_eq!(next.age, Age::Bronze);
    assert_eq!(next.found, Found::FarCountry, "the page does not say tin is a journey");
    let to_find: Vec<BlockId> = next.still_to_find(&held).collect();
    assert!(to_find.contains(&BLOCK_TIN_ORE), "the bronze rung did not say what it is short of");
    assert!(!to_find.contains(&BLOCK_COPPER_INGOT), "a thing already held was listed as still to find");
}

#[test]
fn a_player_with_iron_in_the_pack_has_no_rung_left_to_climb() {
    let held = holding(&[BLOCK_IRON_INGOT]);
    assert_eq!(standing_on(&held).map(|r| r.age), Some(Age::Iron));
    // **And not sent back down to the meadow for the fire they never
    // lit.** A player handed iron has gaps under them, and the page
    // draws those gaps; what it must not do is call one of them the
    // thing to do next.
    assert!(working_towards(&held).is_none(), "a smith was told to go and pick up a stone");
}

/// The prompts step forward as the player does them, and then stop --
/// a line that never goes away is a line a player learns to look past.
#[test]
fn the_first_three_prompts_step_forward_and_then_stop_for_good() {
    let mut held = Discovered::new();
    for step in FIRST_STEPS {
        assert_eq!(first_step(&held), Some(step), "the prompts came out of order");
        held.note(step.done_when_held());
    }
    assert_eq!(first_step(&held), None, "the game was still telling a knapper to pick up a stone");
}

/// Doing them out of order shows the one still undone, not the next
/// in the list: the world does not deal them out in order either.
#[test]
fn a_player_who_tears_grass_first_is_still_shown_the_stone() {
    let held = holding(&[BLOCK_FIBER]);
    assert_eq!(first_step(&held), Some(FirstStep::Stone));
    assert_eq!(first_step(&holding(&[BLOCK_FIBER, BLOCK_PEBBLE])), Some(FirstStep::Flake));
}
