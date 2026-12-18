use super::*;
use crate::types::{block_kind, is_known_block, BLOCK_AIR};

fn every_piece() -> impl Iterator<Item = BlockId> {
    [BLOCK_STALAGMITE, BLOCK_STALACTITE].into_iter().flat_map(|kind| (0..SIZES).map(move |s| sized(kind, s)))
}

/// Every form of both kinds, the spikes included, and every icicle.
fn every_form() -> impl Iterator<Item = BlockId> {
    let dripstone = [BLOCK_STALAGMITE, BLOCK_STALACTITE]
        .into_iter()
        .flat_map(|kind| Form::ALL.into_iter().filter_map(move |f| f.variant(kind).map(|_| formed(kind, f))));
    dripstone.chain((0..SIZES - 1).map(|s| sized(BLOCK_ICICLE, s)))
}

#[test]
fn every_size_and_form_of_dripstone_is_a_block_the_game_could_have_written_and_no_other_is() {
    for piece in every_form() {
        assert!(is_known_block(piece), "{piece:#x} is refused");
    }
    // Eight a kind, the three variant bits full: four sizes and four forms.
    for kind in [BLOCK_STALAGMITE, BLOCK_STALACTITE] {
        assert_eq!(every_form().filter(|&p| block_kind(p) == kind).count(), usize::from(VARIANTS));
    }
    // An icicle is three tips, and a fourth would be a shaft it never builds.
    let invented = BLOCK_ICICLE | (BlockId::from(SIZES - 1) << VARIANT_SHIFT);
    assert!(!is_known_block(invented), "{invented:#x} is an icicle's shaft");
}

/// **A form reads back as itself**: the variant a form is written as is
/// the form `form` sees, for every form a kind grows -- or a gour saved in
/// a cave comes back as a column.
#[test]
fn every_form_is_read_back_as_the_form_it_was_written_as() {
    for kind in [BLOCK_STALAGMITE, BLOCK_STALACTITE] {
        for f in Form::ALL {
            if f.variant(kind).is_some() {
                assert_eq!(form(formed(kind, f)), f, "{f:?} under {kind}");
            }
        }
    }
    assert_eq!(Form::Straws.variant(BLOCK_STALAGMITE), None, "straws stand on a floor");
    assert_eq!(Form::Rimstone.variant(BLOCK_STALACTITE), None, "a gour hangs from a roof");
}

/// **Every form is inside its cell and touches what it grows from** -- the
/// floor for what stands, the roof for what hangs -- and the box a body
/// meets is inside what is drawn, as of the spikes.
#[test]
fn every_form_touches_its_root_and_is_walked_into_only_where_it_is_drawn() {
    for piece in every_form() {
        let boxes: Vec<_> = tiers(piece).collect();
        let root = boxes[0];
        if hangs(piece) {
            assert_eq!(root.1[1], 16.0, "{:?} of {piece:#x} does not touch its roof", form(piece));
        } else {
            assert_eq!(root.0[1], 0.0, "{:?} of {piece:#x} does not touch its floor", form(piece));
        }
        for (from, to) in &boxes {
            for axis in 0..3 {
                assert!(from[axis] >= 0.0 && to[axis] <= 16.0 && from[axis] < to[axis], "{:?} leaves its cell", form(piece));
            }
        }
        let (min, max) = body(piece);
        let (lo, hi) = boxes.iter().fold(([16.0f32; 3], [0.0f32; 3]), |(lo, hi), (from, to)| {
            (
                [lo[0].min(from[0]), lo[1].min(from[1]), lo[2].min(from[2])],
                [hi[0].max(to[0]), hi[1].max(to[1]), hi[2].max(to[2])],
            )
        });
        for axis in 0..3 {
            assert!(
                min[axis] * 16.0 >= lo[axis] - 1e-4 && max[axis] * 16.0 <= hi[axis] + 1e-4 && min[axis] < max[axis],
                "{:?} is walked into where nothing is drawn",
                form(piece)
            );
        }
    }
}

/// **A floor's forms are walked up, not climbed**: a gour's rim and a sheet
/// of flowstone are under the half block a step takes, so a chamber floor
/// of them is a floor and not a field of hurdles.
#[test]
fn a_gour_and_a_sheet_of_flowstone_are_low_enough_to_step_onto() {
    for f in [Form::Flowstone, Form::Rimstone, Form::Pearls] {
        let (_, max) = body(formed(BLOCK_STALAGMITE, f));
        assert!(max[1] <= 0.5, "{f:?} stands {} high", max[1]);
    }
}

/// **Only a point cuts.** A fall onto a gour, a sheet of flowstone or the
/// stump of a massive column is a fall onto the floor; a stalactite's form
/// never cuts anybody.
#[test]
fn only_a_stalagmites_point_cuts_a_fall_and_no_other_form_does() {
    for piece in every_form() {
        let point = block_kind(piece) == BLOCK_STALAGMITE && matches!(form(piece), Form::Spike(_));
        assert_eq!(cuts(piece), point, "{:?} of {piece:#x}", form(piece));
    }
    let gour = formed(BLOCK_STALAGMITE, Form::Rimstone);
    let world = move |x: i32, y: i32, z: i32| if (x, y, z) == (4, 10, 4) { gour } else { BLOCK_AIR };
    assert!(!spike_under((4.5, 10.0 + f64::from(length(gour)), 4.5), world), "landing in a gour cut");
}

/// **An icicle is a stalactite's shape in ice**: it hangs, it is drawn in
/// tiers, and it is not dripstone -- it gives no calcite and is held by any
/// whole roof, not only the rock the water dissolves.
#[test]
fn an_icicle_hangs_like_a_stalactite_and_is_held_by_any_roof() {
    use crate::types::{can_grow_on, BLOCK_PLANKS};
    let icicle = sized(BLOCK_ICICLE, 2);
    assert!(hangs(icicle) && in_tiers(icicle) && is_icicle(icicle) && !is_dripstone(icicle));
    assert!(can_grow_on(icicle, BLOCK_PLANKS), "an icicle falls off the eaves of a hut");
    assert!(can_grow_on(icicle, crate::types::BLOCK_GRANITE), "an icicle falls off a granite overhang");
    assert!(!can_grow_on(icicle, BLOCK_AIR));
    assert_eq!(crate::blocks::definition(icicle).drop, None, "a snapped icicle is carried home");
}

/// **A broken piece of any form is calcite**, and calcite burns to more
/// lime than a block of limestone -- the reason to go into a cave.
#[test]
fn every_form_breaks_into_calcite_and_calcite_burns_to_more_lime_than_limestone() {
    use crate::types::{BLOCK_CALCITE, BLOCK_LIMESTONE, BLOCK_QUICKLIME};
    for piece in every_form().filter(|&p| is_dripstone(p)) {
        assert_eq!(crate::blocks::definition(piece).drop, Some(BLOCK_CALCITE), "{:?}", form(piece));
    }
    let lime_from = |input: BlockId| {
        crate::crafting::RECIPES
            .iter()
            .find(|r| r.inputs == [(input, 1)] && r.output.0 == BLOCK_QUICKLIME)
            .map(|r| r.output.1)
            .unwrap_or_else(|| panic!("no kiln row burns {}", crate::types::block_name(input)))
    };
    assert!(lime_from(BLOCK_CALCITE) > lime_from(BLOCK_LIMESTONE), "calcite is no better lime than limestone");
}

#[test]
fn a_stalagmite_rises_from_its_floor_and_a_stalactite_hangs_from_its_roof_inside_the_cell() {
    for piece in every_piece() {
        let boxes: Vec<_> = tiers(piece).collect();
        let root = boxes[0];
        if hangs(piece) {
            assert_eq!(root.1[1], 16.0, "{piece:#x} does not touch its roof");
        } else {
            assert_eq!(root.0[1], 0.0, "{piece:#x} does not touch its floor");
        }
        for (from, to) in &boxes {
            for axis in 0..3 {
                assert!(from[axis] >= 0.0 && to[axis] <= 16.0 && from[axis] < to[axis], "{piece:#x} leaves its cell");
            }
        }
        // Thinner towards the tip, every step of the way. The shaft is
        // one box and has no steps: it is the straight part of a column
        // and not a spike (`SHAFT`).
        for pair in boxes.windows(2) {
            assert!(pair[1].1[0] - pair[1].0[0] < pair[0].1[0] - pair[0].0[0], "{piece:#x} is not a spike");
        }
    }
}

#[test]
fn a_column_is_shaft_under_shaft_under_one_tip_and_the_tip_carries_on_the_shafts_own_stone() {
    for height in SHORTEST..=TALLEST {
        // Asked for the smallest tip there is: a column takes the
        // largest anyway, or it has a step where the tip meets the
        // shaft.
        let sizes: Vec<u8> = column(height, 0).collect();
        assert_eq!(sizes.len(), usize::from(height));
        assert!(sizes[..sizes.len() - 1].iter().all(|&s| s == SHAFT), "a column of {height} is not one spike: {sizes:?}");
        assert_eq!(*sizes.last().expect("a tip"), SIZES - 2, "the tip of a column of {height} does not carry on its shaft");
        assert_eq!(column(1, 0).next(), Some(0), "a lone cell lost the size it was rolled");
    }
    // The shaft's width and the widest tip's foot are one number, or a
    // column has a step in it where the two meet.
    let shaft = tiers(sized(BLOCK_STALAGMITE, SHAFT)).next().expect("the shaft");
    let foot = tiers(sized(BLOCK_STALAGMITE, SIZES - 2)).next().expect("the foot");
    assert_eq!((shaft.0[0], shaft.1[0]), (foot.0[0], foot.1[0]));
    // ...and the shaft fills its cell top to bottom, or a column has a
    // gap of air in the middle of it.
    assert_eq!((shaft.0[1], shaft.1[1]), (0.0, 16.0));
}

#[test]
fn a_spike_forms_in_the_rocks_that_dissolve_and_stands_on_more_of_itself() {
    use crate::types::{BLOCK_CHALK, BLOCK_DOLOMITE, BLOCK_GRANITE, BLOCK_LIMESTONE, BLOCK_MARBLE, BLOCK_STONE};
    let piece = sized(BLOCK_STALACTITE, 0);
    for rock in [BLOCK_LIMESTONE, BLOCK_CHALK, BLOCK_DOLOMITE, BLOCK_MARBLE] {
        assert!(forms_in(rock), "{} makes no dripstone", crate::types::block_name(rock));
        assert!(stands_on(piece, rock), "{} will not hold one", crate::types::block_name(rock));
    }
    for rock in [BLOCK_STONE, BLOCK_GRANITE, BLOCK_SANDSTONE, BLOCK_BASALT] {
        assert!(!forms_in(rock), "{} makes dripstone", crate::types::block_name(rock));
        // ...and still holds what an older world grew on it.
        assert!(stands_on(piece, rock), "{} drops the spikes already on it", crate::types::block_name(rock));
    }
    let standing = sized(BLOCK_STALAGMITE, SHAFT);
    let hanging = sized(BLOCK_STALACTITE, SHAFT);
    assert!(stands_on(standing, sized(BLOCK_STALAGMITE, 0)), "a column of two cannot stand");
    assert!(stands_on(hanging, sized(BLOCK_STALACTITE, 2)), "a hanging column of two cannot hang");
    assert!(!stands_on(standing, hanging), "a stalagmite is held up by a stalactite");
    assert!(!stands_on(standing, BLOCK_AIR));
}

#[test]
fn the_box_a_body_meets_is_inside_what_is_drawn() {
    for piece in every_piece() {
        let (min, max) = body(piece);
        let (lo, hi) = tiers(piece).fold(([16.0f32; 3], [0.0f32; 3]), |(lo, hi), (from, to)| {
            (
                [lo[0].min(from[0]), lo[1].min(from[1]), lo[2].min(from[2])],
                [hi[0].max(to[0]), hi[1].max(to[1]), hi[2].max(to[2])],
            )
        });
        for axis in 0..3 {
            assert!(min[axis] * 16.0 >= lo[axis] - 1e-4 && max[axis] * 16.0 <= hi[axis] + 1e-4, "{piece:#x} is walked into where nothing is drawn");
        }
    }
}

#[test]
fn a_bigger_tip_is_longer_and_the_shaft_is_a_whole_cell() {
    for kind in [BLOCK_STALAGMITE, BLOCK_STALACTITE] {
        for s in 1..SIZES - 1 {
            assert!(length(sized(kind, s)) > length(sized(kind, s - 1)));
        }
        assert_eq!(length(sized(kind, SHAFT)), 1.0);
    }
}

#[test]
fn landing_on_the_point_of_a_stalagmite_is_on_it_and_landing_beside_it_is_not() {
    let spike = sized(BLOCK_STALAGMITE, 1);
    let world = move |x: i32, y: i32, z: i32| if (x, y, z) == (4, 10, 4) { spike } else { BLOCK_AIR };
    let top = 10.0 + f64::from(length(spike));
    assert!(spike_under((4.5, top, 4.5), world));
    // A shoulder over the tip counts: the collider is resting on it.
    assert!(spike_under((4.5 + 0.35, top, 4.5), world));
    // On the floor of the same cell, beside the spike.
    assert!(!spike_under((4.5, 10.0, 4.5), world));
    // Level with the tip, but a whole body away from it.
    assert!(!spike_under((6.5, top, 4.5), world));
    // The underside of a stalactite is not a point anybody lands on.
    let hanging = sized(BLOCK_STALACTITE, 2);
    let roof = move |x: i32, y: i32, z: i32| if (x, y, z) == (4, 10, 4) { hanging } else { BLOCK_AIR };
    assert!(!spike_under((4.5, 11.0, 4.5), roof));
    assert!(!spike_under((4.5, 10.0, 4.5), roof));
}

#[test]
fn a_hop_onto_a_spike_does_not_cut_and_a_drop_does_and_a_longer_drop_cuts_deeper() {
    assert_eq!(spike_cut(1.4), None);
    let short = spike_cut(SPIKE_FROM_BLOCKS).expect("the shortest drop that cuts");
    assert!(short > crate::injury::CUT_CLOTS_BELOW, "a spike cut that stops bleeding on its own");
    assert!(spike_cut(6.0).unwrap() > short);
    assert!(spike_cut(100.0).unwrap() <= 1.0);
    assert_eq!(spike_cut(f32::NAN), None);
}
