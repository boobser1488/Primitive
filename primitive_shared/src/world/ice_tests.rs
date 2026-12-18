use super::*;
use crate::types::{
    block_kind, collision_height, is_known_block, BLOCK_CAMPFIRE_LIT, BLOCK_STANDING_TORCH_LIT, BLOCK_STONE, BLOCK_WATER,
};

#[test]
fn a_sheet_of_every_thickness_reads_back_as_the_thickness_it_was_written_with() {
    for t in 1..=SHEET_MAX {
        assert_eq!(eighths(sheet(t)), Some(t));
        assert!(is_sheet(sheet(t)));
    }
    // A sheet that has grown to fill its cell *is* the block, and one nothing
    // thick is air: neither is a sheet.
    assert_eq!(sheet(8), BLOCK_ICE);
    assert_eq!(sheet(200), BLOCK_ICE);
    assert_eq!(sheet(0), BLOCK_AIR);
    assert_eq!(eighths(BLOCK_ICE), Some(8));
    assert_eq!(eighths(BLOCK_STONE), None);
}

#[test]
fn only_sheets_the_server_could_have_written_are_known_blocks() {
    for t in 1..=SHEET_MAX {
        assert!(is_known_block(sheet(t)), "a sheet {t} eighths thick is not a block");
    }
    // Nought is no sheet, and the bits above and below the variant are not
    // the sheet's to carry.
    assert!(!is_known_block(BLOCK_ICE_SHEET), "a sheet of nothing is a known block");
    assert!(!is_known_block(sheet(3) | crate::dig::DUG), "a sheet with a bite flag is a known block");
}

#[test]
fn a_sheet_is_hung_from_the_top_of_its_cell_so_a_body_on_it_stands_at_the_height_of_a_block_of_ice() {
    for t in 1..=SHEET_MAX {
        let (min, max) = sheet_box(sheet(t)).unwrap();
        assert_eq!(max, [1.0, 1.0, 1.0], "the top of a {t}-eighth sheet is not the top of its cell");
        assert!((min[1] - (1.0 - f32::from(t) / 8.0)).abs() < 1e-6);
        // The ground probe a body is stood on by is the same for every
        // thickness, and the box the collider stops at is the sheet.
        assert_eq!(collision_height(sheet(t)), 1.0);
        assert_eq!(crate::dig::part_box(sheet(t)), Some((min, max)));
        assert!(crate::dig::is_part(sheet(t)));
    }
    assert_eq!(sheet_box(BLOCK_ICE), None, "a block of ice is not part of a block");
}

#[test]
fn a_thicker_sheet_carries_more_and_a_block_carries_anything() {
    let mut last = 0.0;
    for t in 1..=SHEET_MAX {
        let now = capacity_kg(t);
        assert!(now > last, "a {t}-eighth sheet carries no more than the one under it");
        last = now;
    }
    assert!(!gives_way(8, 1.0e9));
    assert!(!gives_way(SHEET_MAX, capacity_kg(SHEET_MAX)), "a sheet gave way under exactly what it carries");
    assert!(gives_way(SHEET_MAX, capacity_kg(SHEET_MAX) + 1.0));
    // Doubling the thickness quadruples the load: a plate in bending.
    assert!((capacity_kg(4) / capacity_kg(2) - 4.0).abs() < 1e-4);
}

/// The table in `capacity_kg`'s doc, held to its words: a player of seventy
/// kilograms, and a pack of thirty.
#[test]
fn what_a_player_can_do_on_each_thickness_is_what_the_numbers_were_chosen_to_say() {
    let bare = BODY_KG;
    let packed = BODY_KG + 30.0;
    let jump = JUMP_FACTOR;
    let fall = |blocks: f32| landing_factor(blocks);
    // An eighth and a quarter give way under anyone, standing.
    assert!(gives_way(1, bare) && gives_way(2, bare));
    // Three eighths carry a person with nothing on their back, and not a jump.
    assert!(!gives_way(3, bare));
    assert!(gives_way(3, bare * jump));
    // Four carry a pack, and not a jump with it.
    assert!(!gives_way(4, packed));
    assert!(gives_way(4, packed * jump));
    // Five carry that jump, and not a fall of two blocks.
    assert!(!gives_way(5, packed * jump));
    assert!(gives_way(5, packed * fall(2.0)));
    // Six carries a bare player's fall of two blocks and not a packed one's;
    // seven carries the packed one's and not a drop from five blocks.
    assert!(!gives_way(6, bare * fall(2.0)));
    assert!(gives_way(6, packed * fall(2.0)));
    assert!(!gives_way(7, packed * fall(2.0)));
    assert!(gives_way(7, packed * fall(5.0)));
}

#[test]
fn a_fall_presses_harder_the_further_it_came_and_a_nonsense_fall_presses_as_a_weight() {
    assert_eq!(landing_factor(0.0), 1.0);
    assert!(landing_factor(1.0) < landing_factor(2.0));
    assert_eq!(landing_factor(f32::NAN), 1.0);
    assert_eq!(landing_factor(-3.0), 1.0);
    assert!(landing_factor(1000.0) <= 9.0, "a fall of a thousand blocks presses without limit");
}

#[test]
fn no_cold_makes_no_ice_the_first_degree_makes_a_sheet_and_four_degrees_make_a_block() {
    assert_eq!(target_eighths(-5.0), 0);
    assert_eq!(target_eighths(0.0), 0);
    assert_eq!(target_eighths(f32::NAN), 0);
    assert_eq!(target_eighths(0.001), 1, "a hair under the line does not even make a sheet");
    assert_eq!(target_eighths(FULL_AT_C), 8);
    assert_eq!(target_eighths(100.0), 8);
    let mut last = 0;
    for step in 0..=80 {
        let now = target_eighths(step as f32 * 0.05);
        assert!(now >= last, "a colder cell grew thinner ice at {step}");
        last = now;
    }
}

#[test]
fn the_cold_field_is_fixed_by_the_seed_and_stays_in_range() {
    for i in 0..400 {
        let (x, z) = (i * 7 - 1400, i * 13 - 2600);
        let f = cold_field(42, x, z);
        assert!((-1.0..=1.0).contains(&f), "the field left its range: {f}");
        assert_eq!(f, cold_field(42, x, z));
    }
    let differ = (0..100).filter(|&i| cold_field(1, i * 5, i * 3) != cold_field(2, i * 5, i * 3)).count();
    assert!(differ > 90, "two worlds have the same patches of cold");
}

/// **What makes ice come in patches and not freckles**: cells a block apart
/// are nearly as cold as one another and cells far apart are not.
#[test]
fn neighbouring_cells_are_nearly_as_cold_as_each_other_and_distant_ones_are_not() {
    let (mut near, mut far, mut n) = (0.0f32, 0.0f32, 0.0f32);
    for i in 0..300 {
        let (x, z) = (i * 11 - 1500, i * 17 - 2500);
        near += (cold_field(7, x, z) - cold_field(7, x + 1, z)).abs();
        far += (cold_field(7, x, z) - cold_field(7, x + 61, z + 47)).abs();
        n += 1.0;
    }
    let (near, far) = (near / n, far / n);
    assert!(near * 4.0 < far, "adjacent cells differ by {near} and distant ones by {far}: the field is not smooth");
    assert!(near < 0.1, "adjacent cells differ by {near} on average");
}

#[test]
fn the_cold_field_has_both_cold_and_warm_places_so_a_lake_closes_at_one_end_first() {
    let values: Vec<f32> = (0..2000).map(|i| cold_field(9, (i % 50) * 9, (i / 50) * 9)).collect();
    assert!(values.iter().any(|&v| v > 0.4), "no cold place in a world");
    assert!(values.iter().any(|&v| v < -0.4), "no warm place in a world");
}

#[test]
fn the_freeze_margin_is_positive_exactly_where_the_water_freezes() {
    use crate::season::{
        water_freeze_margin_c, water_freezes_with_swing, MIDSUMMER_WORLD_TIME, MIDWINTER_DAY_OF_YEAR, WORLD_OPENS_ON_DAY,
    };
    let midwinter = MIDWINTER_DAY_OF_YEAR - WORLD_OPENS_ON_DAY;
    for time in [0.0, midwinter, MIDSUMMER_WORLD_TIME, midwinter + 17.0] {
        for swing in [0.2, 1.0, 1.25] {
            for step in 0..=100 {
                let climate = step as f32 / 100.0;
                let margin = water_freeze_margin_c(climate, time, swing);
                if margin.abs() < 1e-3 {
                    continue; // on the line to the digit: either answer is the same line
                }
                assert_eq!(
                    margin > 0.0,
                    water_freezes_with_swing(climate, time, swing),
                    "climate {climate} at {time} swing {swing}: margin {margin}"
                );
            }
        }
    }
}

#[test]
fn a_fire_takes_the_most_cold_off_at_the_fire_and_none_at_its_reach() {
    let at = fire_warms_c(1.0, 0.0);
    assert!((at - FIRE_C).abs() < 1e-4);
    let mut last = at;
    for d in 1..=FIRE_REACH {
        let now = fire_warms_c(1.0, d as f32);
        assert!(now < last, "a fire is no cooler {d} blocks off than {} blocks off", d - 1);
        last = now;
    }
    assert_eq!(fire_warms_c(1.0, FIRE_REACH as f32 + 1.0), 0.0);
    assert_eq!(fire_warms_c(1.0, 40.0), 0.0);
    // ...and a torch is a quarter of one.
    assert!((fire_warms_c(TORCH_SHARE, 0.0) - FIRE_C * TORCH_SHARE).abs() < 1e-4);
}

#[test]
fn a_campfire_is_a_fire_a_torch_is_a_little_one_and_a_stone_is_nothing() {
    assert_eq!(heat_of(BLOCK_CAMPFIRE_LIT), 1.0);
    assert_eq!(heat_of(BLOCK_STANDING_TORCH_LIT), TORCH_SHARE);
    assert_eq!(heat_of(BLOCK_STONE), 0.0);
    assert_eq!(heat_of(BLOCK_AIR), 0.0);
    assert_eq!(heat_of(sheet(3)), 0.0);
}

#[test]
fn the_most_cold_the_biases_can_add_is_the_sum_of_the_most_each_can() {
    assert!((MOST_COLD_C - (PATCH_C + 1.5 + SHORE_MAX_C + SHELTER_MAX_C)).abs() < 1e-4);
    // ...and no depth is colder than the one `MOST_COLD_C` counts for.
    for depth in 0..=DEEP_CELLS + 4 {
        assert!(depth_c(depth) <= 1.5);
    }
}

#[test]
fn water_under_a_sheet_is_as_full_as_water_under_a_block_of_ice() {
    for t in 1..=SHEET_MAX {
        assert!(crate::fluid::is_lid(sheet(t)));
        assert_eq!(crate::fluid::surface_height_with_above(BLOCK_WATER, sheet(t)), 1.0);
    }
    assert!(crate::fluid::is_lid(BLOCK_ICE));
    assert!(!crate::fluid::is_lid(BLOCK_STONE));
}

#[test]
fn a_sheet_is_ice_to_the_rules_that_name_ice_by_kind() {
    assert_eq!(block_kind(sheet(5)), BLOCK_ICE_SHEET);
    assert_eq!(crate::blocks::definition(sheet(5)).name, "ice_sheet");
    assert!(crate::blocks::definition(sheet(5)).drop.is_none(), "a sheet drops a block of ice");
    assert!(!crate::blocks::definition(sheet(5)).placeable);
    assert_eq!(crate::blocks::definition(sheet(5)).grip, crate::blocks::definition(BLOCK_ICE).grip);
}
