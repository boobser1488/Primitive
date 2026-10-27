use super::*;
use crate::animals::{butcher, butcher_with, Butchered, Cutting, Species};
use crate::quality::Quality;
use crate::types::{
    block_facing, faced, is_known_block, Facing, BLOCK_AIR, BLOCK_BONE, BLOCK_BRONZE_KNIFE, BLOCK_CARCASS_DEER,
    BLOCK_CARCASS_HARE, BLOCK_FLINT_KNIFE, BLOCK_HARE_MEAT, BLOCK_PELT, BLOCK_RAW_MEAT,
};

/// Every cut of a carcass, in order, with `held` and `how`: what came off.
fn take_apart(mut body: BlockId, held: BlockId, how: Cutting) -> Vec<(BlockId, u32)> {
    let mut all = Vec::new();
    for _ in 0..8 {
        let Some(Butchered::Cut { took, next }) = butcher_with(body, Some(held), how) else {
            panic!("a cut was refused");
        };
        all.extend(took);
        if next == BLOCK_AIR {
            return all;
        }
        body = next;
    }
    panic!("the carcass never ran out");
}

fn count_of(cuts: &[(BlockId, u32)], what: BlockId) -> u32 {
    cuts.iter().filter(|&&(w, _)| w == what).map(|&(_, n)| n).sum()
}

#[test]
fn a_table_keeps_its_blood_its_cleaver_and_its_facing_apart() {
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let table = faced(BLOCK_BUTCHER_TABLE, facing);
        for level in 0..=SOAKED {
            for standing in [false, true] {
                let id = with_cleaver(with_blood(table, level), standing);
                assert_eq!(blood(id), level, "the blood read back wrong");
                assert_eq!(has_cleaver(id), standing, "the cleaver read back wrong");
                assert_eq!(block_facing(id), facing, "blood or a cleaver turned the table");
                assert!(is_known_block(id), "a table with {level} blood and cleaver {standing} is an invented id");
            }
        }
    }
    assert_eq!(blood(with_blood(BLOCK_BUTCHER_TABLE, 9)), SOAKED, "blood ran past soaked");
    // Nothing else carries blood or a cleaver, whatever it is asked.
    assert_eq!(with_blood(BLOCK_CARCASS_HARE, 2), BLOCK_CARCASS_HARE);
    assert!(!has_cleaver(BLOCK_CARCASS_HARE | CLEAVER_IN));
}

#[test]
fn a_hare_cut_on_a_table_gives_a_second_meal_of_meat_and_the_grass_gives_one() {
    let knife = BLOCK_FLINT_KNIFE;
    let grass = take_apart(BLOCK_CARCASS_HARE, knife, Cutting::default());
    let table = take_apart(BLOCK_CARCASS_HARE, knife, Cutting { table: Some(BLOCK_BUTCHER_TABLE), ..Cutting::default() });
    assert_eq!(count_of(&grass, BLOCK_HARE_MEAT), 1);
    assert_eq!(count_of(&table, BLOCK_HARE_MEAT), 1 + MEAT_AT_TABLE, "the table saved nothing");
    assert_eq!(count_of(&table, BLOCK_PELT), count_of(&grass, BLOCK_PELT), "the table grew a bigger skin");
    // ...and `butcher` is the grass.
    assert_eq!(butcher(BLOCK_CARCASS_HARE, Some(knife)), butcher_with(BLOCK_CARCASS_HARE, Some(knife), Cutting::default()));
}

#[test]
fn a_cleaver_standing_in_the_table_splits_the_bone_for_the_knife_in_the_hand() {
    let bare = take_apart(BLOCK_CARCASS_HARE, BLOCK_BRONZE_KNIFE, Cutting { table: Some(BLOCK_BUTCHER_TABLE), ..Cutting::default() });
    let with = take_apart(
        BLOCK_CARCASS_HARE,
        BLOCK_BRONZE_KNIFE,
        Cutting { table: Some(with_cleaver(BLOCK_BUTCHER_TABLE, true)), ..Cutting::default() },
    );
    assert_eq!(count_of(&with, BLOCK_BONE), count_of(&bare, BLOCK_BONE) + BONE_UNDER_CLEAVER);
    // The knife still skins: the cleaver in the table is not the blade in
    // the hand.
    assert_eq!(count_of(&with, BLOCK_PELT), 1, "a cleaver in the table tore the skin under the knife");
}

#[test]
fn a_cleaver_in_the_hand_tears_the_skin_and_splits_bone_only_on_a_table() {
    let cleaver = crate::types::BLOCK_BRONZE_CLEAVER;
    let grass = take_apart(BLOCK_CARCASS_HARE, cleaver, Cutting::default());
    assert_eq!(count_of(&grass, BLOCK_PELT), 0, "a cleaver skinned a hare");
    assert_eq!(count_of(&grass, BLOCK_BONE), 1, "a cleaver split bone on the grass");
    let table = take_apart(BLOCK_CARCASS_HARE, cleaver, Cutting { table: Some(BLOCK_BUTCHER_TABLE), ..Cutting::default() });
    assert_eq!(count_of(&table, BLOCK_BONE), 1 + BONE_UNDER_CLEAVER);
    assert!(!crate::types::is_knife(cleaver), "the cleaver is a knife");
    assert!(crate::tools::takes_an_edge(cleaver), "the cleaver has no edge to dull");
}

#[test]
fn a_badly_made_knife_leaves_meat_on_a_deer_that_a_plain_one_takes() {
    let poor = Quality::from_fraction(0.1);
    assert_eq!(poor.band(), Some(crate::quality::Band::Poor));
    let plain = take_apart(BLOCK_CARCASS_DEER, BLOCK_BRONZE_KNIFE, Cutting::default());
    let badly = take_apart(BLOCK_CARCASS_DEER, BLOCK_BRONZE_KNIFE, Cutting { quality: poor, ..Cutting::default() });
    let meat = Species::Deer.butchering().iter().find(|&&(w, _)| w == BLOCK_RAW_MEAT).unwrap().1;
    assert_eq!(count_of(&plain, BLOCK_RAW_MEAT), meat);
    assert_eq!(count_of(&badly, BLOCK_RAW_MEAT), meat - (meat / 5).max(1), "a poor knife took all the meat");
    assert!(count_of(&badly, crate::types::BLOCK_HIDE) == 1, "a poor knife lost the hide: that is the edge's business");
    // A fine knife does not make meat that is not on the animal, and an
    // unmarked one is the plain one.
    let fine = take_apart(BLOCK_CARCASS_DEER, BLOCK_BRONZE_KNIFE, Cutting { quality: Quality::FINEST, ..Cutting::default() });
    assert_eq!(fine, plain);
    let good = take_apart(BLOCK_CARCASS_DEER, BLOCK_BRONZE_KNIFE, Cutting { quality: Quality::from_fraction(0.7), ..Cutting::default() });
    assert_eq!(good, plain);
}

#[test]
fn a_poor_knife_on_a_table_still_gets_the_hare_off_and_loses_the_tables_piece() {
    let poor = Quality::from_fraction(0.05);
    let cuts = take_apart(BLOCK_CARCASS_HARE, BLOCK_FLINT_KNIFE, Cutting { quality: poor, table: Some(BLOCK_BUTCHER_TABLE) });
    // A single piece comes off whole whatever the blade: the table's second
    // piece is what a poor knife cannot find.
    assert_eq!(count_of(&cuts, BLOCK_HARE_MEAT), 1);
    let grass = take_apart(BLOCK_CARCASS_HARE, BLOCK_FLINT_KNIFE, Cutting { quality: poor, table: None });
    assert_eq!(count_of(&grass, BLOCK_HARE_MEAT), 1, "a poor knife lost a hare's only piece of meat");
    // ...and a bone split under the cleaver is the cleaver's, not the poor
    // knife's.
    let split = take_apart(
        BLOCK_CARCASS_HARE,
        BLOCK_FLINT_KNIFE,
        Cutting { quality: poor, table: Some(with_cleaver(BLOCK_BUTCHER_TABLE, true)) },
    );
    assert_eq!(count_of(&split, BLOCK_BONE), 1 + BONE_UNDER_CLEAVER);
    assert_eq!(poor_blade_leaves(1, true), 0);
    assert_eq!(poor_blade_leaves(2, true), 1);
    assert_eq!(poor_blade_leaves(10, true), 2);
    assert_eq!(poor_blade_leaves(10, false), 0);
}

#[test]
fn three_animals_soak_a_table_and_water_or_rain_takes_it_back() {
    let mut table = BLOCK_BUTCHER_TABLE;
    for _ in 0..SOAKED {
        assert!(!is_soaked(table));
        table = after_a_carcass(table);
    }
    assert!(is_soaked(table) && fouls(table));
    assert_eq!(after_a_carcass(table), table, "a soaked table took more blood");
    assert_eq!(blood(rinsed(table)), SOAKED - 1, "a shower took more or less than a level");
    assert_eq!(blood(washed(with_cleaver(table, true))), 0);
    assert!(has_cleaver(washed(with_cleaver(table, true))), "washing took the cleaver out");
}

#[test]
fn a_clean_table_is_furniture_and_a_soaked_one_is_filth() {
    use crate::comfort::{filth_worth, furniture_worth};
    let clean = BLOCK_BUTCHER_TABLE;
    let soaked = with_blood(clean, SOAKED);
    assert!(furniture_worth(clean) > 0.0 && filth_worth(clean) == 0.0);
    assert!(furniture_worth(soaked) == 0.0 && filth_worth(soaked) > 0.0);
    // A table with some blood on it is still a table.
    assert!(furniture_worth(with_blood(clean, 1)) > 0.0);
}
