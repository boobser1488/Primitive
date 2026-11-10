use super::*;
use crate::types::{
    BLOCK_COBBLESTONE, BLOCK_DIRT, BLOCK_GRAVEL, BLOCK_LOG, BLOCK_PLANKS, BLOCK_SAND, BLOCK_STONE,
};
use std::collections::HashMap;

/// A world of cells written by hand; everything unwritten is air, and
/// nothing is unloaded unless a test says so.
#[derive(Default)]
struct Cells(HashMap<(i32, i32, i32), BlockId>);

impl Cells {
    fn look(&self) -> impl Fn(i32, i32, i32) -> Option<BlockId> + '_ {
        |x, y, z| Some(*self.0.get(&(x, y, z)).unwrap_or(&BLOCK_AIR))
    }
    /// A one-deep hole at (0, 10, 0) in a field of `ground`.
    fn pit(ground: BlockId) -> Cells {
        let mut cells = Cells::default();
        for x in -2..=2 {
            for z in -2..=2 {
                cells.0.insert((x, 9, z), ground);
                if (x, z) != (0, 0) {
                    cells.0.insert((x, 10, z), ground);
                }
            }
        }
        cells
    }
}

const AT: (i32, i32, i32) = (0, 10, 0);

#[test]
fn every_stage_of_a_pit_kiln_comes_back_as_itself_from_its_id() {
    let mut stages = Vec::new();
    for pieces in 1..=POTTERY_MAX {
        for fired in [false, true] {
            stages.push(Stage::Pottery { pieces, fired });
        }
    }
    stages.extend((1..=FIBRE_NEEDED).map(Stage::Fibre));
    stages.extend((1..=LOGS_NEEDED).map(Stage::Logs));
    stages.push(Stage::Burning);
    let mut seen = std::collections::HashSet::new();
    for stage in stages {
        let id = stage.block();
        assert_eq!(Stage::of(id), Some(stage), "{stage:?} did not survive its id");
        assert!(seen.insert(id), "{stage:?} shares an id with another stage");
        assert!(crate::types::is_known_block(id), "{stage:?} is an id the anti-cheat calls invented");
    }
    assert_eq!(Stage::of(BLOCK_DIRT), None);
}

#[test]
fn a_pile_keeps_its_count_whether_it_is_lit_or_not() {
    for logs in 1..=PILE_LOGS_MAX {
        assert_eq!(pile_logs(log_pile(logs)), Some(logs));
        assert_eq!(pile_logs(log_pile_lit(logs)), Some(logs));
        assert!(crate::types::is_known_block(log_pile_lit(logs)));
    }
    for count in 1..=4 {
        assert_eq!(charcoal_in(charcoal_pile(count)), Some(count));
    }
}

#[test]
fn a_hole_one_deep_in_earth_or_stone_is_a_pit_and_a_hole_in_planks_is_not() {
    // Turf first: the pit a player digs in a meadow has grass for walls.
    for ground in [crate::types::BLOCK_GRASS, BLOCK_DIRT, BLOCK_STONE, BLOCK_COBBLESTONE, BLOCK_SAND, BLOCK_GRAVEL] {
        let cells = Cells::pit(ground);
        assert_eq!(breach(cells.look(), AT), Ok(None), "a pit in block {ground} is refused");
    }
    let cells = Cells::pit(BLOCK_PLANKS);
    assert_eq!(breach(cells.look(), AT), Ok(Some(Breach::Floor)), "a wooden pit would burn");
}

#[test]
fn a_pit_with_a_side_open_or_a_lid_on_it_is_not_a_pit() {
    let mut open = Cells::pit(BLOCK_DIRT);
    open.0.insert((1, 10, 0), BLOCK_AIR);
    assert_eq!(breach(open.look(), AT), Ok(Some(Breach::Wall)));

    let mut wooden_side = Cells::pit(BLOCK_DIRT);
    wooden_side.0.insert((0, 10, -1), BLOCK_PLANKS);
    assert_eq!(breach(wooden_side.look(), AT), Ok(Some(Breach::Wall)));

    let mut lid = Cells::pit(BLOCK_DIRT);
    lid.0.insert((0, 11, 0), BLOCK_STONE);
    assert_eq!(breach(lid.look(), AT), Ok(Some(Breach::Covered)));

    // A roof two up is a roof, not a lid.
    let mut roofed = Cells::pit(BLOCK_DIRT);
    roofed.0.insert((0, 12, 0), BLOCK_STONE);
    assert_eq!(breach(roofed.look(), AT), Ok(None));
    assert!(!open_to_the_sky(roofed.look(), AT), "the roof keeps no rain off");
    assert!(open_to_the_sky(Cells::pit(BLOCK_DIRT).look(), AT));
}

#[test]
fn a_wall_nobody_has_loaded_is_not_a_breach() {
    let cells = Cells::pit(BLOCK_DIRT);
    let unloaded = |x: i32, y: i32, z: i32| if x > 0 { None } else { cells.look()(x, y, z) };
    assert_eq!(breach(unloaded, AT), Err(Unseen), "an evicted wall put a kiln out");
}

#[test]
fn pottery_goes_into_an_empty_pit_and_not_onto_a_flat_field() {
    let cells = Cells::pit(BLOCK_DIRT);
    assert!(takes_pottery_above(cells.look(), (0, 9, 0)));
    // The field beside the pit: its cell above is open on every side.
    let mut field = Cells::default();
    field.0.insert((5, 9, 5), BLOCK_DIRT);
    assert!(!takes_pottery_above(field.look(), (5, 9, 5)));
}

#[test]
fn a_pile_is_covered_only_when_all_six_faces_are() {
    let mut cells = Cells::pit(BLOCK_DIRT);
    cells.0.insert(AT, log_pile_lit(8));
    assert_eq!(pile_covered(cells.look(), AT), Ok(false), "the open top counted as cover");
    cells.0.insert((0, 11, 0), BLOCK_DIRT);
    assert_eq!(pile_covered(cells.look(), AT), Ok(true));
    // A neighbouring pile is cover, as in TerraFirmaCraft.
    cells.0.insert((1, 10, 0), log_pile(3));
    assert_eq!(pile_covered(cells.look(), AT), Ok(true));
}

#[test]
fn a_covered_pile_gives_half_a_charcoal_a_log_and_an_open_one_gives_ash() {
    assert_eq!(charcoal_in(burnt_pile(8, true)), Some(4));
    assert_eq!(charcoal_in(burnt_pile(5, true)), Some(2));
    assert_eq!(burnt_pile(1, true), BLOCK_ASH, "one log made charcoal");
    assert_eq!(burnt_pile(8, false), BLOCK_ASH);
    // Better than the campfire's third, which is the whole reason to
    // wait an hour for it.
    let campfire = crate::crafting::RECIPES
        .iter()
        .find(|recipe| recipe.name == "charcoal")
        .expect("the campfire's charcoal row");
    let campfire_per_log = campfire.output.1 as f32 / campfire.inputs[0].1 as f32;
    assert!(charcoal_from(8) as f32 / 8.0 > campfire_per_log, "the pit gives no more than the fire");
}

#[test]
fn everything_raw_a_pit_fires_comes_out_as_what_the_kiln_makes() {
    for raw in [BLOCK_VESSEL_RAW, BLOCK_MOULD_RAW, BLOCK_JUG_RAW, BLOCK_BRICK_RAW] {
        let fired = fires_into(raw).expect("raw pottery");
        assert!(
            crate::crafting::RECIPES
                .iter()
                .any(|recipe| recipe.output.0 == fired && recipe.station.is_hearth()),
            "a pit fires block {raw} into something no hearth makes"
        );
    }
    assert_eq!(fires_into(BLOCK_DIRT), None);
}

#[test]
fn a_lone_log_is_stepped_over_and_only_a_full_pile_is_a_floor() {
    // A pile was a whole cube whatever it held: one log on the ground
    // came with a metre of invisible wall round it. Now it is its logs
    // (`pile_log_boxes`), so the heights are theirs -- and a pile laid
    // over a part-filled one would hang in the air over the gaps.
    use crate::types::{collision_height, has_full_top};
    assert!(collision_height(log_pile(1)) < crate::geometry::PLAYER_STEP_HEIGHT, "one log is a wall");
    assert!((collision_height(log_pile(4)) - 2.0 * PILE_LOG).abs() < 1e-6);
    assert_eq!(collision_height(log_pile(8)), 1.0);
    for logs in 1..PILE_LOGS_MAX {
        assert!(!has_full_top(log_pile(logs)), "a pile of {logs} is a floor");
    }
    assert!(has_full_top(log_pile(PILE_LOGS_MAX)));
    // Alight, a pile is drawn as its cell of fire, and collides as one.
    assert_eq!(pile_extent(log_pile_lit(1)), None);
    assert_eq!(collision_height(log_pile_lit(1)), 1.0);

    let mut cells = Cells::default();
    cells.0.insert((0, 9, 0), log_pile(3));
    assert!(!pile_fits(cells.look(), (0, 10, 0)), "a pile went onto a pile of three");
    cells.0.insert((0, 9, 0), log_pile(8));
    assert!(pile_fits(cells.look(), (0, 10, 0)), "a pile would not go onto a full one");
}

#[test]
fn every_log_of_a_pile_lies_on_the_ground_or_on_logs_under_it() {
    // Laid in the order `PILE_LOGS_AT` gives, every prefix of it is a
    // pile somebody can see: no count may leave a log in the air over a
    // gap the next one was meant to fill.
    for logs in 1..=PILE_LOGS_MAX {
        let boxes: Vec<_> = pile_log_boxes(log_pile(logs)).collect();
        for (from, to) in &boxes {
            assert!(from.iter().all(|&c| c >= 0.0) && to.iter().all(|&c| c <= 1.0 + 1e-6), "a log out of its cell");
            let resting = from[1] == 0.0
                || boxes.iter().any(|(under_from, under_to)| {
                    (under_to[1] - from[1]).abs() < 1e-6 && under_from[0] < to[0] && under_to[0] > from[0]
                });
            assert!(resting, "a pile of {logs}: the log at {from:?} lies on nothing");
        }
    }
}

#[test]
fn nothing_that_burns_is_a_wall() {
    for block in [BLOCK_LOG, BLOCK_PLANKS, log_pile(4), Stage::Fibre(3).block(), BLOCK_FIBER] {
        assert!(!is_fireproof(block), "block {block} would hold a fire in");
    }
}

#[test]
fn a_pit_holds_eight_pieces_in_two_tiers_and_an_id_says_how_many_and_whether_fired() {
    assert_eq!(POTTERY_MAX, 2 * POTTERY_TIER, "the second tier is a second row of the same four places");
    // Eight counts and two states are sixteen different ids, and the ids of
    // one to four pieces are the ones saves already hold: variant two bits
    // of the count and a third for fired, nothing above the kind.
    for pieces in 1..=POTTERY_TIER {
        assert_eq!(Stage::Pottery { pieces, fired: false }.block(), BLOCK_PIT_KILN | (BlockId::from(pieces - 1) << crate::types::VARIANT_SHIFT));
        assert_eq!(
            Stage::Pottery { pieces, fired: true }.block(),
            BLOCK_PIT_KILN | (BlockId::from(pieces - 1 + 4) << crate::types::VARIANT_SHIFT)
        );
    }
    let ids: std::collections::HashSet<_> = (1..=POTTERY_MAX)
        .flat_map(|pieces| [false, true].map(move |fired| Stage::Pottery { pieces, fired }.block()))
        .collect();
    assert_eq!(ids.len(), 16);
    assert_eq!(crate::types::block_kind(Stage::Pottery { pieces: 8, fired: true }.block()), BLOCK_PIT_KILN);
    // A ninth is clamped, never wrapped round to one.
    assert_eq!(Stage::of(Stage::Pottery { pieces: 9, fired: false }.block()), Some(Stage::Pottery { pieces: 8, fired: false }));
}

#[test]
fn a_pit_fires_a_load_in_a_quarter_hour_that_the_kiln_takes_twice_as_long_over() {
    use crate::hearth::{batch_seconds, Kind, CLAY_BATCH_SECONDS};
    use crate::types::BLOCK_VESSEL;
    let kiln_pot = crate::crafting::RECIPES
        .iter()
        .find(|r| r.station.is_hearth() && crate::types::block_kind(r.output.0) == BLOCK_VESSEL)
        .expect("no row fires a vessel");
    assert_eq!(batch_seconds(kiln_pot, Kind::Kiln), CLAY_BATCH_SECONDS);
    // A whole pit is one quarter hour; the kiln, one piece at a time, takes
    // far longer for the same eight pots -- or the pit is pointless.
    let kiln_for_a_load = CLAY_BATCH_SECONDS * f32::from(POTTERY_MAX);
    assert!(
        kiln_for_a_load >= 2.0 * PIT_KILN_SECONDS as f32,
        "eight pots take the kiln {kiln_for_a_load} s against the pit's {PIT_KILN_SECONDS}"
    );
    // ...and the fuel is the same sixteen armfuls whatever the load, so a
    // piece costs the pit less the fuller it is.
    assert_eq!(u32::from(FIBRE_NEEDED) + u32::from(LOGS_NEEDED), 16);
}
