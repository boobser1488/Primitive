use super::*;
use crate::crafting::RECIPES;
use crate::inventory::Inventory;
use crate::types::{
    BLOCK_BRONZE_INGOT, BLOCK_COPPER_INGOT, BLOCK_KILN_LIT, BLOCK_LOG,
    BLOCK_PLANKS, BLOCK_STICK, BLOCK_TIN_INGOT,
};

fn recipe_making(output: BlockId, inputs: &[BlockId]) -> &'static Recipe {
    RECIPES
        .iter()
        .find(|recipe| {
            recipe.output.0 == output
                && inputs
                    .iter()
                    .all(|wanted| recipe.inputs.iter().any(|&(block, _)| block == *wanted))
        })
        .unwrap_or_else(|| panic!("no recipe makes {output} from {inputs:?}"))
}

#[test]
fn a_recipe_is_hidden_until_something_in_it_has_been_held() {
    let planks = recipe_making(BLOCK_PLANKS, &[BLOCK_LOG]);
    let mut hands = Discovered::new();
    assert_eq!(hands.of(planks), Knowledge::Hidden, "an empty-handed player read a recipe");

    let mut pack = Inventory::new();
    pack.add(BLOCK_LOG, 1);
    assert!(hands.note_inventory(&pack), "picking up a log was not news");
    // A log and no axe: the boards are a lead, and the axe is the
    // thing to find.
    assert_eq!(hands.of(planks), Knowledge::Lead { missing: crate::types::BLOCK_STONE_AXE });
    pack.add(crate::types::BLOCK_STONE_AXE, 1);
    assert!(hands.note_inventory(&pack));
    assert_eq!(hands.of(planks), Knowledge::Known);
}

#[test]
fn carrying_copper_alone_says_bronze_wants_one_more_thing_and_not_what() {
    // The bronze age in one assertion: the lead is the reason to go to
    // the hills, and naming tin would be the wiki again.
    let bronze = recipe_making(BLOCK_BRONZE_INGOT, &[BLOCK_COPPER_INGOT, BLOCK_TIN_INGOT]);
    let mut hands = Discovered::new();
    hands.note(BLOCK_COPPER_INGOT);
    let other_kinds = bronze
        .inputs
        .iter()
        .map(|&(block, _)| block_kind(block))
        .filter(|&kind| kind != BLOCK_COPPER_INGOT && kind != BLOCK_TIN_INGOT)
        .collect::<Vec<_>>();
    for kind in other_kinds {
        hands.note(kind);
    }
    assert_eq!(hands.of(bronze), Knowledge::Lead { missing: BLOCK_TIN_INGOT });

    hands.note(BLOCK_TIN_INGOT);
    assert_eq!(hands.of(bronze), Knowledge::Known);
}

#[test]
fn two_things_missing_is_a_guess_and_not_a_lead() {
    // Otherwise one stick in the pack puts thirty question marks in
    // the book.
    let mut hands = Discovered::new();
    hands.note(BLOCK_STICK);
    let listed = RECIPES
        .iter()
        .filter(|recipe| !matches!(hands.of(recipe), Knowledge::Hidden))
        .count();
    let with_a_stick = RECIPES
        .iter()
        .filter(|recipe| recipe.inputs.iter().any(|&(block, _)| block == BLOCK_STICK))
        .count();
    assert!(
        listed < with_a_stick,
        "a single stick listed {listed} of the {with_a_stick} recipes that use one"
    );
}

#[test]
fn knowledge_outlasts_the_pack_that_taught_it() {
    let planks = recipe_making(BLOCK_PLANKS, &[BLOCK_LOG]);
    let mut hands = Discovered::new();
    let mut pack = Inventory::new();
    pack.add(BLOCK_LOG, 1);
    pack.add(crate::types::BLOCK_STONE_AXE, 1);
    hands.note_inventory(&pack);
    pack.take_exact(BLOCK_LOG, 1);
    assert!(!hands.note_inventory(&pack), "an emptier pack taught something");
    assert_eq!(hands.of(planks), Knowledge::Known, "burning the log forgot the recipe");
}

#[test]
fn a_log_lying_down_and_one_standing_are_one_thing_to_have_carried() {
    // The orientation lives in the id's variant bits, and a book that
    // taught planks twice -- once per way the trunk fell -- would be
    // counting states rather than things.
    let lying = BLOCK_LOG | crate::types::ORIENTATION_MASK;
    let mut hands = Discovered::new();
    assert!(hands.note(lying));
    assert!(hands.has_held(BLOCK_LOG));
    assert!(!hands.note(BLOCK_LOG), "the same kind was news twice");
}

#[test]
fn a_list_off_a_disk_comes_back_sorted_single_and_real() {
    let unknown: BlockId = crate::types::KIND_MASK;
    let lying = BLOCK_LOG | crate::types::ORIENTATION_MASK;
    let hands = Discovered::from_kinds([BLOCK_STICK, lying, BLOCK_STICK, unknown, BLOCK_KILN_LIT]);
    let mut expected = vec![BLOCK_STICK, BLOCK_LOG, BLOCK_KILN_LIT];
    expected.sort_unstable();
    assert_eq!(hands.kinds(), expected.as_slice());
}

#[test]
fn every_recipe_in_the_game_can_become_known() {
    // A recipe with an ingredient nobody can hold is a row the book
    // can never show, which is a hole in the ladder rather than in the
    // book.
    let everything = Discovered::from_kinds(
        RECIPES.iter().flat_map(|recipe| recipe.inputs.iter().map(|&(block, _)| block)),
    );
    for recipe in RECIPES {
        // ...except the rows kept only for their index, which nobody
        // is meant to know (`crafting::is_retired`).
        if crate::crafting::is_retired(recipe) {
            assert_eq!(everything.of(recipe), Knowledge::Hidden, "{} is retired and was shown", recipe.name);
            continue;
        }
        assert_eq!(everything.of(recipe), Knowledge::Known, "{} can never be known", recipe.name);
    }
}

/// **A stone of the country is a stone.** Where the ground is granite the
/// pebbles lying on it are granite pebbles (`ground::rubble_of`), and a row
/// that names a pebble takes one (`crafting::other_ground`) -- but the
/// knowledge asked only after the common pebble by its id, so a newcomer on
/// granite with a pocket of stones was told "stones lie on the ground" for
/// ever and was never shown the axe head the stones in their hand would
/// make. And a fir log is a log to have carried, for the same reason.
#[test]
fn a_granite_pebble_or_a_fir_log_in_the_hand_counts_as_the_stone_or_the_log_a_row_names() {
    use crate::types::{BLOCK_FIR_LOG, BLOCK_GRANITE_PEBBLE, BLOCK_PEBBLE, BLOCK_STONE_AXE_HEAD};
    let mut hands = Discovered::new();
    let mut pack = Inventory::new();
    pack.add(BLOCK_GRANITE_PEBBLE, 3);
    assert!(hands.note_inventory(&pack), "picking up a granite pebble was not news");
    assert!(hands.has_held(BLOCK_PEBBLE), "a granite pebble in the pack and no stone ever held");
    assert_eq!(crate::ladder::first_step(&hands), Some(crate::ladder::FirstStep::Fibre), "a stone in hand and the game still asks for a stone");
    let axe_head = recipe_making(BLOCK_STONE_AXE_HEAD, &[BLOCK_PEBBLE]);
    assert_eq!(hands.of(axe_head), Knowledge::Known, "three granite pebbles make an axe head and the row is not known");

    let mut hands = Discovered::new();
    let mut pack = Inventory::new();
    pack.add(BLOCK_FIR_LOG, 1);
    hands.note_inventory(&pack);
    assert!(hands.has_held(BLOCK_LOG), "a fir log carried and no log ever held");

    // ...but a row that makes rubble takes only what it names: a granite
    // pebble is no lead to splitting common cobble.
    let mut hands = Discovered::new();
    hands.note(BLOCK_GRANITE_PEBBLE);
    let knapped = recipe_making(crate::types::BLOCK_COBBLESTONE, &[BLOCK_PEBBLE]);
    assert_eq!(hands.of(knapped), Knowledge::Hidden, "granite pebbles were read as the common ones a rubble row names exactly");
}

#[test]
fn everything_the_ladder_counts_can_be_carried_and_water_cannot() {
    use crate::types::{ALL_BLOCK_IDS, BLOCK_ICE_SHEET, BLOCK_WATER};
    assert!(!can_be_held(BLOCK_WATER), "water is swum through, not carried");
    assert!(!can_be_held(BLOCK_ICE_SHEET), "a sheet of ice gives nothing back");
    for kind in [BLOCK_STICK, BLOCK_LOG, BLOCK_COPPER_INGOT, BLOCK_BRONZE_INGOT, BLOCK_TIN_INGOT, BLOCK_PLANKS] {
        assert!(can_be_held(kind), "{kind} is carried on the way up the ladder");
    }
    let total = kinds_to_hold();
    assert!(total < ALL_BLOCK_IDS.len() && total > ALL_BLOCK_IDS.len() / 2, "{total} of {}", ALL_BLOCK_IDS.len());
    if std::env::var("LIST_UNCARRIED").is_ok() {
        for &(id, name) in ALL_BLOCK_IDS.iter().filter(|&&(id, _)| !can_be_held(id)) {
            println!("uncarried {id} {name}");
        }
    }
}

#[test]
fn a_player_who_has_held_everything_has_found_all_of_it_and_no_more() {
    let everything = Discovered::from_kinds(crate::types::ALL_BLOCK_IDS.iter().map(|&(id, _)| id));
    assert_eq!(everything.held_of_what_can_be(), kinds_to_hold());
    let some = Discovered::from_kinds([BLOCK_STICK, crate::types::BLOCK_WATER]);
    assert_eq!(some.held_of_what_can_be(), 1, "water given by a command is not a find");
}
