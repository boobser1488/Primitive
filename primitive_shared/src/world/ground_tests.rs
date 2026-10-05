use super::*;
use crate::types::{block_name, is_known_block, BLOCK_FIR_LOG, BLOCK_LOG};

#[test]
fn every_rock_breaks_into_its_own_cobble_gravel_sand_and_pebble_and_sandstone_into_sand() {
    let mut seen = std::collections::HashSet::new();
    for rock in ROCKS {
        for form in [Form::Cobble, Form::Gravel, Form::Sand, Form::Pebble] {
            let piece = rock.form(form);
            let name = block_name(piece);
            assert!(is_known_block(piece), "{name} is not a block");
            if rock.stone == BLOCK_SANDSTONE && form == Form::Sand {
                assert_eq!(piece, BLOCK_SAND, "sandstone grew a sand of its own");
                continue;
            }
            assert!(seen.insert(piece), "{name} is the rubble of two rocks");
            assert_eq!(rock_of(piece).map(|(r, f)| (r.stone, f)), Some((rock.stone, Some(form))), "{name} forgot its rock");
            assert_eq!(rubble_of(rock.stone, form), piece);
            assert_eq!(as_common(piece), ROCKS[0].form(form), "{name} stands in for the wrong common rubble");
        }
    }
}

#[test]
fn any_rocks_rubble_stands_in_for_common_rubble_and_never_the_other_way() {
    for rock in &ROCKS[1..] {
        for form in [Form::Cobble, Form::Gravel, Form::Sand, Form::Pebble] {
            let piece = rock.form(form);
            assert!(stands_in_for(ROCKS[0].form(form), piece), "{} does not stand in", block_name(piece));
            if piece != ROCKS[0].form(form) {
                assert!(!stands_in_for(piece, ROCKS[0].form(form)), "common rubble stood in for {}", block_name(piece));
                assert!(stand_ins(ROCKS[0].form(form)).any(|b| b == piece));
            }
        }
    }
    assert!(!stands_in_for(BLOCK_COBBLESTONE, BLOCK_GRANITE_GRAVEL), "gravel stood in for cobble");
    assert!(!stands_in_for(BLOCK_STONE, BLOCK_GRANITE), "a rock stood in for stone in a recipe");
    for soil in SOILS {
        assert!(stands_in_for(BLOCK_DIRT, soil));
    }
}

#[test]
fn a_hoe_makes_fields_of_black_and_brown_earth_and_not_of_sour_hard_salt_or_frozen_earth() {
    for soil in [BLOCK_CHERNOZEM, BLOCK_LOAM, BLOCK_LOESS, BLOCK_RENDZINA, BLOCK_ANDOSOL] {
        assert!(tills(soil), "{} will not till", block_name(soil));
    }
    for soil in [BLOCK_PODZOL, BLOCK_GLEY, BLOCK_LATERITE, BLOCK_SOLONCHAK, BLOCK_PERMAFROST] {
        assert!(!tills(soil), "{} tilled", block_name(soil));
    }
}

#[test]
fn moss_is_a_bit_on_logs_and_stones_that_a_hand_takes_off_and_nothing_else_carries() {
    for id in [BLOCK_LOG, BLOCK_FIR_LOG, BLOCK_STONE, BLOCK_GRANITE, BLOCK_TUFF, BLOCK_COBBLESTONE] {
        let mossy = with_moss(id);
        assert!(is_mossy(mossy), "{} will not carry moss", block_name(id));
        assert!(is_known_block(mossy), "mossy {} is an invented id", block_name(id));
        assert_eq!(scraped(mossy), Some(id));
        assert_eq!(scraped(id), None, "bare {} gave moss", block_name(id));
    }
    // A lying log keeps its axis under the moss.
    let lying = crate::types::oriented(BLOCK_LOG, crate::types::Axis::X);
    assert_eq!(scraped(with_moss(lying)), Some(lying));
    assert_eq!(with_moss(BLOCK_SAND), BLOCK_SAND, "sand grew moss");
}

#[test]
fn a_turf_side_is_grass_down_a_slope_and_soil_at_a_cut() {
    // "сделай так, чтобы блок земли с полной текстурой травы был по Y, X,
    // -X и Z, -Z". The rule the mesher draws a side by
    // (`turf_wraps_the_side`), stated as the situations a face is ever
    // in. It went red once already: with only the diagonal-below half of
    // it, a generated slope -- which is a ramp of lips inside one cell,
    // not a stair of whole ones -- kept a brown line along every terrace.
    use crate::types::{BLOCK_AIR, BLOCK_SNOW_COVER, BLOCK_STONE};
    let lip = crate::dig::lowered(BLOCK_GRASS, 2);
    // Down a ramp: the cell beyond is the same turf, standing lower.
    assert!(turf_wraps_the_side(BLOCK_GRASS, BLOCK_AIR, lip, BLOCK_DIRT));
    // Down a whole step: the cell beyond is open, the one under it turf.
    assert!(turf_wraps_the_side(BLOCK_GRASS, BLOCK_AIR, BLOCK_AIR, BLOCK_GRASS));
    // A cut: open beyond, earth under it.
    assert!(!turf_wraps_the_side(BLOCK_GRASS, BLOCK_AIR, BLOCK_AIR, BLOCK_DIRT));
    // A cliff: open beyond and open under it.
    assert!(!turf_wraps_the_side(BLOCK_GRASS, BLOCK_AIR, BLOCK_AIR, BLOCK_AIR));
    // Under snow the hillside is white, so the side stays soil.
    assert!(!turf_wraps_the_side(BLOCK_GRASS, BLOCK_SNOW_COVER, BLOCK_AIR, BLOCK_GRASS));
    // Under fallen leaves the turf shows between them, so it wraps.
    let litter = crate::types::in_wood(crate::types::BLOCK_LEAF_LITTER, 2);
    assert!(turf_wraps_the_side(BLOCK_GRASS, litter, lip, BLOCK_DIRT));
    // And under anything solid, where the top is not what is seen.
    assert!(!turf_wraps_the_side(BLOCK_GRASS, BLOCK_STONE, BLOCK_AIR, BLOCK_GRASS));
    // Two turfs are not one: the savanna's dry turf does not lend the
    // meadow its picture, nor the meadow the savanna.
    assert!(turf_wraps_the_side(BLOCK_DRY_TURF, BLOCK_AIR, BLOCK_AIR, BLOCK_DRY_TURF));
    assert!(!turf_wraps_the_side(BLOCK_DRY_TURF, BLOCK_AIR, BLOCK_AIR, BLOCK_GRASS));
    // Soil is not turf, whatever is beside it: a dirt block dug out of a
    // meadow keeps its own picture.
    assert!(!turf_wraps_the_side(BLOCK_DIRT, BLOCK_AIR, BLOCK_GRASS, BLOCK_GRASS));
}

#[test]
fn a_turf_wraps_its_sides_exactly_when_its_top_is_drawn_under_what_lies_on_it() {
    // **"Опад на траве -- баг рендера."** Whether the sides of a turf wear
    // its grass and whether its top is drawn under what lies on it are
    // one question -- is the top what a player sees along the hill? --
    // and they were answered by two rules that drifted: the leaves were
    // given holes and the face under them drawn again
    // (`types::hides_the_floor`), and this kept calling them snow. Every
    // flat thing there is, on turf, gets one answer from both.
    use crate::types::{hides_the_floor, is_flat, is_known_block, BLOCK_AIR};
    for kind in 0..1024u16 {
        for variant in [0u16, 1, 2, 3, 4, 5, 6, 7].map(|v| v << crate::types::VARIANT_SHIFT) {
            let lying = kind | variant;
            if !is_known_block(lying) || !is_flat(lying) {
                continue;
            }
            assert_eq!(
                turf_may_wrap(BLOCK_GRASS, lying),
                !hides_the_floor(lying),
                "{} hides the turf's top from one rule and not the other",
                crate::types::block_name(lying)
            );
        }
    }
    assert!(turf_may_wrap(BLOCK_GRASS, BLOCK_AIR));
}

#[test]
fn only_a_short_riser_of_a_hillside_shows_blades_and_every_other_open_side_of_turf_is_a_cut() {
    // "Все называют её клоном Minecraft": the block of grass -- green top,
    // earth side, green down the side -- was what they named. A side of
    // turf may show blades only where less than a block of it is open
    // between two treads of one meadow (`turf_riser`); a whole step, a
    // cliff, a pit and a bank are cuts, humus and roots over the soil.
    use crate::types::{BLOCK_AIR, BLOCK_SNOW_COVER, BLOCK_WATER};
    for turf in [BLOCK_GRASS, BLOCK_DRY_TURF] {
        let lip = crate::dig::lowered(turf, 2);
        // What the mesher reads as the block's height: the top of the box
        // the bite leaves (`dig::bite_box`), half a block for two quarters.
        let lip_height = crate::dig::bite_box(lip).expect("a lip is a bite").1[1];
        assert_eq!(lip_height, 0.5);
        // A whole turf over the next lip down the ramp: a quarter to three
        // quarters of it open. Blades.
        assert!(turf_riser(turf, BLOCK_AIR, lip, BLOCK_DIRT, 1.0));
        // A lip over the next whole step down: the lip's own height open.
        assert!(turf_riser(lip, BLOCK_AIR, BLOCK_AIR, turf, lip_height));
        // A lip over the next lip.
        assert!(turf_riser(lip, BLOCK_AIR, crate::dig::lowered(turf, 1), BLOCK_DIRT, lip_height));
        // A whole step down a hill: a block-tall face. A cut.
        assert!(!turf_riser(turf, BLOCK_AIR, BLOCK_AIR, turf, 1.0));
        // A cliff, the wall of a pit, a bank over water: cuts.
        assert!(!turf_riser(turf, BLOCK_AIR, BLOCK_AIR, BLOCK_AIR, 1.0));
        assert!(!turf_riser(turf, BLOCK_AIR, BLOCK_AIR, BLOCK_DIRT, 1.0));
        assert!(!turf_riser(turf, BLOCK_AIR, BLOCK_WATER, BLOCK_DIRT, 1.0));
        // A lip at a cliff's brow is cut too: the turf does not go on.
        assert!(!turf_riser(lip, BLOCK_AIR, BLOCK_AIR, BLOCK_AIR, lip_height));
        // Under snow the hillside is white, and its steps are cuts.
        assert!(!turf_riser(turf, BLOCK_SNOW_COVER, lip, BLOCK_DIRT, 1.0));
    }
}
