use super::*;
use crate::types::{
    Axis, BLOCK_BIRCH_LOG, BLOCK_CAMPFIRE, BLOCK_PEGGED_BIRCH_PLANKS, BLOCK_PEGGED_PLANKS, BLOCK_STONE, BLOCK_CHEST, BLOCK_KILN_LIT, BLOCK_LEAVES, BLOCK_LOG,
    BLOCK_STRIPPED_LOG,
};
use std::collections::HashMap;

/// The smouldering bit goes only on an open hearth that is alight, and
/// takes nothing else about it away: still a campfire to every rule that
/// asks, and a kiln's facing is never touched (`SMOULDERING`).
#[test]
fn only_a_lit_open_hearth_carries_the_smoulder_and_it_stays_what_it_was() {
    use crate::types::{is_burning, BLOCK_CAMPFIRE_LIT};
    let green = with_smoulder(BLOCK_CAMPFIRE_LIT, true);
    assert!(smoulders(green) && !smoulders(BLOCK_CAMPFIRE_LIT));
    assert_eq!(block_kind(green), BLOCK_CAMPFIRE_LIT);
    assert!(licks_as_a_hearth(green) && is_burning(green) && crate::hearth::is_lit(green));
    // ...and goes out a burnt campfire (`campfire::BURNT`), the ring it was.
    assert_eq!(crate::types::burnt_out(green), Some(BLOCK_CAMPFIRE | crate::campfire::BURNT), "a smouldering fire went out as something else");
    assert_eq!(with_smoulder(green, false), BLOCK_CAMPFIRE_LIT);
    for other in [BLOCK_CAMPFIRE, BLOCK_KILN_LIT, BLOCK_STONE] {
        assert_eq!(with_smoulder(other, true), other, "{other} took the smoulder bit");
    }
}

#[test]
fn a_cropped_furrow_tires_and_ash_or_rest_brings_it_back() {
    use crate::types::{is_known_block, BLOCK_FARMLAND};
    let tired = after_harvest(BLOCK_FARMLAND).unwrap();
    assert!(is_tired(tired), "an undressed harvest left the furrow as it was");
    assert!(is_known_block(tired), "a tired furrow is an id the anti-cheat refuses");
    assert_eq!(block_kind(tired), BLOCK_FARMLAND);
    // The dressed harvest spends the ash and leaves good earth.
    assert_eq!(after_harvest(dressed(BLOCK_FARMLAND).unwrap()), Some(BLOCK_FARMLAND));
    // Ash rests it...
    let fed = dressed(tired).unwrap();
    assert!(is_dressed(fed) && !is_tired(fed), "ash on a tired furrow left it tired");
    // ...and so does lying fallow.
    assert_eq!(rested(tired), BLOCK_FARMLAND);
    assert_eq!(after_harvest(BLOCK_STONE), None);
    assert!(!is_tired(BLOCK_STONE | TIRED));
}

#[test]
fn every_wood_burns_and_char_does_not() {
    for log in [BLOCK_LOG, BLOCK_BIRCH_LOG, BLOCK_STRIPPED_LOG] {
        assert_eq!(fuel(log), Some(Fuel::Log), "log {log} does not burn");
    }
    for boards in [BLOCK_PLANKS, BLOCK_BIRCH_PLANKS, BLOCK_PEGGED_PLANKS, BLOCK_PEGGED_BIRCH_PLANKS] {
        assert_eq!(fuel(boards), Some(Fuel::Boards), "boards {boards} do not burn");
    }
    assert_eq!(fuel(BLOCK_LEAVES), Some(Fuel::Leaves));
    for never in [
        BLOCK_CHARRED_LOG,
        BLOCK_CHARRED_PLANKS,
        BLOCK_BURNING_LOG,
        BLOCK_BURNING_PLANKS,
        BLOCK_STONE,
        BLOCK_CHEST,
        BLOCK_CAMPFIRE,
        BLOCK_AIR,
    ] {
        assert_eq!(fuel(never), None, "{never} burns");
    }
}

#[test]
fn thatch_and_branches_burn_tiles_do_not_and_every_roof_keeps_the_rain_off() {
    use crate::types::{
        faced, Facing, BLOCK_BRANCH_SLAB, BLOCK_BRANCH_ROOF,
        BLOCK_THATCH_SLAB, BLOCK_THATCH_ROOF, BLOCK_TILE_SLAB, BLOCK_TILE_ROOF,
    };
    let east = |kind| faced(kind, Facing::East);
    assert_eq!(fuel(east(BLOCK_THATCH_ROOF)), Some(Fuel::Tinder), "a turned step of thatch does not burn");
    assert_eq!(fuel(BLOCK_THATCH_SLAB), Some(Fuel::Tinder));
    assert_eq!(fuel(east(BLOCK_BRANCH_ROOF)), Some(Fuel::Leaves), "a turned step of branches does not burn");
    assert_eq!(fuel(BLOCK_BRANCH_SLAB), Some(Fuel::Leaves));
    for fireproof in [east(BLOCK_TILE_ROOF), BLOCK_TILE_SLAB] {
        assert_eq!(fuel(fireproof), None, "{fireproof} burns");
    }
    // Every roof is a roof to the rain, the chill and the smoke: the
    // ceiling rule the three of them read (`types::blocks_the_sky`).
    for roof in [
        BLOCK_TILE_ROOF, BLOCK_TILE_SLAB, BLOCK_THATCH_ROOF, BLOCK_THATCH_SLAB, BLOCK_BRANCH_ROOF,
        BLOCK_BRANCH_SLAB,
    ] {
        assert!(blocks_the_sky(east(roof)), "{roof} lets the sky through");
    }
    // ...and a fire under a slab of thatch is under a roof, not in the open.
    let look = |x: i32, y: i32, z: i32| Some(if (x, y, z) == (0, 4, 0) { BLOCK_THATCH_SLAB } else { BLOCK_AIR });
    assert!(roofed(&look, (0, 1, 0), 6), "a slab of thatch overhead is not a roof");
}

#[test]
fn a_log_burns_and_chars_along_the_axis_it_lay_on() {
    let lying = oriented(BLOCK_LOG, Axis::X);
    let burning = alight(lying).unwrap();
    assert!(is_blazing(burning));
    assert_eq!(block_axis(burning), Axis::X);
    let char = charred(burning).unwrap();
    assert_eq!(block_kind(char), BLOCK_CHARRED_LOG);
    assert_eq!(block_axis(char), Axis::X, "the char stood up");
}

#[test]
fn a_crown_burns_in_place_and_gives_light_before_it_is_gone() {
    // It used to go straight to air: a crown fire was leaves vanishing in
    // silence, with nothing to draw and four seconds of heat.
    let burning = alight(BLOCK_LEAVES).unwrap();
    assert_eq!(block_kind(burning), crate::types::BLOCK_BURNING_LEAVES);
    assert!(is_blazing(burning));
    assert!(crate::blocks::definition(burning).emission > 0, "a burning crown is dark at night");
    assert!(!crate::types::is_collidable(burning), "a burning crown became a wall");
    assert_eq!(fuel(burning), None, "a burning crown caught again");
    assert_eq!(Fuel::Leaves.burn_seconds(), CROWN_BURN_SECONDS);
    assert_eq!(burn_seconds_of(burning), Some(CROWN_BURN_SECONDS));
    assert_eq!(burnt(burning, true), Some(BLOCK_AIR), "ash was hung in a canopy");
    assert_eq!(charred(burning), None, "a crown burning out was heard as timber giving way");
}

#[test]
fn a_crown_alight_over_its_trunk_gathers_what_the_trunk_needs_in_summer() {
    // The trunk under a burning crown is licked by what falls (`fallen_on`)
    // for the crown's whole burn. In high summer that is enough for the
    // hungriest place's threshold; without it a crown fire could never
    // become burning trees.
    let given = FLARE_HEAT * CROWN_BURN_SECONDS;
    let hungriest = Fuel::Log.catch_heat() * 1.25 * DRY_SEASON;
    assert!(given >= hungriest, "{given} against {hungriest}");
    // ...and a tuft beside a log wall scorches it in an ordinary year.
    let tuft = FLARE_HEAT * UNDERGROWTH_BURN_SECONDS;
    assert!(tuft < Fuel::Log.catch_heat() * 0.75, "one burning tuft lights a log wall in any season");
}

#[test]
fn the_air_over_turf_burns_from_a_flame_alight_but_not_from_a_campfire() {
    // The meadow's blades are the client's, so a field of turf was no fuel
    // at all and a bolt into it lit one tuft and stopped.
    let look = |_x: i32, y: i32, _z: i32| Some(if y == 9 { crate::types::BLOCK_GRASS } else { BLOCK_AIR });
    assert_eq!(fuel_at(look, (0, 10, 0), false), Some(Fuel::Turf));
    assert_eq!(fuel_at(look, (0, 10, 0), true), None, "a campfire on a meadow lights the meadow");
    assert_eq!(fuel_at(look, (0, 11, 0), false), None, "the air a block over the turf burned");
    // Green turf is no tuft of straw: an ordinary spring will not carry it
    // from one burning cell, a summer will.
    let one_cell = FLARE_HEAT * UNDERGROWTH_BURN_SECONDS;
    assert!(Fuel::Turf.catch_heat() * WET_SEASON * 0.75 > one_cell);
    assert!(Fuel::Turf.catch_heat() * DRY_SEASON < one_cell);
}

#[test]
fn the_heat_of_a_ground_fire_rises_into_the_crown_over_it() {
    let look = |_x: i32, y: i32, _z: i32| Some(if y == 15 { BLOCK_LEAVES } else { BLOCK_AIR });
    assert_eq!(risen_to(look, (0, 10, 0)), Some(((0, 15, 0), EMBER_SHARE)), "a grass fire left the crown over it green");
    assert_eq!(risen_to(look, (0, 13, 0)), None, "the crown two up was heated twice");
    assert_eq!(risen_to(look, (0, 15 - HEAT_RISE - 1, 0)), None, "heat rose further than it reaches");
}

#[test]
fn what_burns_falls_on_the_first_thing_under_it_and_not_through_it() {
    let look = |_x: i32, y: i32, _z: i32| {
        Some(match y {
            10 => BLOCK_LOG,
            5 => crate::types::BLOCK_DRY_GRASS,
            _ => BLOCK_AIR,
        })
    };
    assert_eq!(fallen_on(look, (0, 11, 0)), Some(((0, 10, 0), 1.0)), "the trunk under a crown is not licked");
    assert_eq!(fallen_on(look, (0, 9, 0)), Some(((0, 5, 0), EMBER_SHARE)), "the grass under a crown is not reached");
    let bare = |_x: i32, y: i32, _z: i32| Some(if y == 5 { crate::types::BLOCK_DRY_GRASS } else { BLOCK_AIR });
    assert_eq!(fallen_on(bare, (0, 5 + EMBER_FALL + 1, 0)), None, "embers fell further than they reach");
}

#[test]
fn a_wall_beside_a_campfire_takes_about_a_minute_and_a_log_wall_longer() {
    // The two numbers a player can hold, in a calm: boards in about a
    // minute, logs in about two and a half -- within the quarter the
    // place moves them.
    let boards = catch_threshold(Fuel::Boards, (3, 10, -7)) / (HEARTH_HEAT * draught((1, 0), false, (0.0, 0.0)));
    assert!((45.0..=75.0).contains(&boards), "boards caught in {boards}s");
    let logs = catch_threshold(Fuel::Log, (3, 10, -7)) / HEARTH_HEAT;
    assert!(logs > boards * 2.0, "a log wall caught in {logs}s against boards' {boards}s");
}

#[test]
fn the_wind_hurries_the_cell_downwind_and_spares_the_cell_upwind() {
    let east = (1.0, 0.0);
    let downwind = draught((1, 0), false, east);
    let upwind = draught((-1, 0), false, east);
    let calm = draught((1, 0), false, (0.0, 0.0));
    assert!(downwind > calm * 2.0 && upwind < calm * 0.5, "{downwind} {calm} {upwind}");
    assert!(upwind > 0.0, "a wall upwind of a fire can never catch");
    assert!(draught((0, 0), true, (0.0, 0.0)) > calm, "the cell over a flame is no hotter than the one beside it");
}

#[test]
fn the_same_wall_catches_in_the_same_order_every_time_but_not_all_at_once() {
    let thresholds: Vec<f32> = (0..16).map(|x| catch_threshold(Fuel::Boards, (x, 5, 0))).collect();
    let again: Vec<f32> = (0..16).map(|x| catch_threshold(Fuel::Boards, (x, 5, 0))).collect();
    assert_eq!(thresholds, again);
    let (low, high) = thresholds.iter().fold((f32::MAX, f32::MIN), |(l, h), &t| (l.min(t), h.max(t)));
    assert!(high - low > 10.0, "a wall of boards catches in lockstep: {low}..{high}");
    assert!(low >= 45.0 && high <= 75.0);
}

#[test]
fn a_flame_does_not_lick_the_floor_and_reaches_two_up_only_through_air() {
    let cells: Vec<_> = licked((0, 10, 0), true).collect();
    assert!(cells.iter().all(|((_, y, _), _)| *y >= 10), "a flame licked the floor");
    assert!(cells.iter().any(|((_, y, _), _)| *y == 12));
    assert!(!licked((0, 10, 0), false).any(|((_, y, _), _)| y == 12));
    assert!(licks_as_a_hearth(BLOCK_CAMPFIRE_LIT) && !licks_as_a_hearth(BLOCK_KILN_LIT));
}

/// A little world: stone everywhere listed, air everywhere else inside
/// the box, and nothing loaded outside it.
fn world(solid: &[(i32, i32, i32)]) -> impl Fn(i32, i32, i32) -> Option<BlockId> + '_ {
    let map: HashMap<(i32, i32, i32), BlockId> = solid.iter().map(|&c| (c, BLOCK_STONE)).collect();
    move |x, y, z| {
        if !(-20..=20).contains(&x) || !(-20..=20).contains(&z) || !(0..=60).contains(&y) {
            return None;
        }
        Some(*map.get(&(x, y, z)).unwrap_or(&BLOCK_AIR))
    }
}

/// A hut round (0, 1, 0): walls from -2 to 2, a roof at 4, the floor at
/// 0. `door` knocks a hole in the wall.
fn hut(door: bool) -> Vec<(i32, i32, i32)> {
    let mut cells = Vec::new();
    for x in -2i32..=2 {
        for z in -2i32..=2 {
            cells.push((x, 0, z));
            cells.push((x, 4, z));
            for y in 1..4 {
                if x.abs() == 2 || z.abs() == 2 {
                    if door && x == 2 && z == 0 && y <= 2 {
                        continue;
                    }
                    cells.push((x, y, z));
                }
            }
        }
    }
    cells
}

#[test]
fn a_fire_in_a_shut_hut_fills_it_and_an_open_door_lets_the_smoke_out() {
    let shut = hut(false);
    let room = smoke_room(world(&shut), (0, 1, 0));
    let Room::Closed(cells) = room else {
        panic!("a hut with no opening vented its smoke");
    };
    // Inside is three by three by three; the smoke starts over the
    // fire and never goes down, so it fills the upper two layers.
    assert_eq!(cells.len(), 3 * 3 * 2, "the room is {} cells", cells.len());
    assert!(smoke_target(cells.len()) >= 1.0, "a small hut is not full of smoke");

    // A doorway thins it and does not clear it: a house with a way in
    // is still a house with a fire in it.
    let open = hut(true);
    let Room::Leaky(cells, kept) = smoke_room(world(&open), (0, 1, 0)) else {
        panic!("a hut with a doorway was vented as if it had no roof");
    };
    // The two layers of the hut, and the top cell of the doorway, which
    // is under the eaves.
    assert_eq!(cells.len(), 3 * 3 * 2 + 1);
    assert!((0.5..1.0).contains(&kept), "a doorway kept {kept} of the smoke");
    assert_eq!(smoke_room(world(&[]), (0, 1, 0)), Room::Vented, "a fire in a field filled a room");
}

#[test]
fn a_smoke_hole_in_the_roof_clears_more_smoke_than_a_doorway_in_the_wall() {
    let doorway = match smoke_room(world(&hut(true)), (0, 1, 0)) {
        Room::Leaky(_, kept) => kept,
        other => panic!("the doorway hut is {other:?}"),
    };
    let mut holed = hut(false);
    holed.retain(|&cell| cell != (0, 4, 0));
    let hole = match smoke_room(world(&holed), (0, 1, 0)) {
        Room::Leaky(_, kept) => kept,
        other => panic!("the smoke-hole hut is {other:?}"),
    };
    assert!(hole < doorway, "a hole in the roof kept {hole} of the smoke, a doorway {doorway}");
}

#[test]
fn a_shut_door_keeps_a_huts_smoke_in_and_opening_it_lets_some_of_it_out() {
    // The hut with its doorway, and a real door hung in it: the wall
    // `smoke_room` sees is the door's, shut or open. What a player
    // choking in a smoky hut does about it is open the door.
    use crate::types::{door_partner, door_swung, faced, Facing, BLOCK_DOOR};
    let open_wall = hut(true);
    let lower = faced(BLOCK_DOOR, Facing::West);
    let (top_at, top) = door_partner((2, 1, 0), lower).unwrap();
    for (lower, top, closed) in [(lower, top, true), (door_swung(lower), door_swung(top), false)] {
        let stone = world(&open_wall);
        let look = |x, y, z| match (x, y, z) {
            (2, 1, 0) => Some(lower),
            at if at == top_at => Some(top),
            _ => stone(x, y, z),
        };
        let room = smoke_room(look, (0, 1, 0));
        assert_eq!(matches!(room, Room::Closed(_)), closed, "a door {} made the hut {room:?}", if closed { "shut" } else { "open" });
        if !closed {
            assert!(matches!(room, Room::Leaky(_, kept) if kept < 1.0), "an open door let nothing out: {room:?}");
        }
    }
}

#[test]
fn soot_darkens_a_ceiling_in_three_stages_and_never_touches_a_log() {
    let mut ceiling = BLOCK_PLANKS;
    for stage in 1..=5 {
        ceiling = with_soot(ceiling, stage);
    }
    assert_eq!(soot(ceiling), SOOT_STAGES);
    assert_eq!(block_kind(ceiling), BLOCK_PLANKS);
    let log = oriented(BLOCK_LOG, Axis::Z);
    assert_eq!(with_soot(log, 2), log, "soot turned a log");
    let stone = [(0, 4, 0)];
    assert_eq!(ceiling_over(world(&stone), (0, 1, 0)), Some((0, 4, 0)));
    assert_eq!(ceiling_over(world(&[]), (0, 1, 0)), None);
}

#[test]
fn a_standing_torch_is_two_cells_that_find_each_other() {
    let (top_at, top) = standing_torch_partner((0, 5, 0), BLOCK_STANDING_TORCH).unwrap();
    assert_eq!((top_at, top), ((0, 6, 0), BLOCK_STANDING_TORCH_LIT));
    for top in [BLOCK_STANDING_TORCH_LIT, BLOCK_STANDING_TORCH_OUT] {
        assert_eq!(standing_torch_partner((0, 6, 0), top), Some(((0, 5, 0), BLOCK_STANDING_TORCH)));
    }
    assert_eq!(standing_torch_partner((0, 6, 0), BLOCK_LOG), None);
}

#[test]
fn ash_dresses_farmland_once_and_nothing_else() {
    use crate::types::{is_known_block, BLOCK_DIRT, BLOCK_FARMLAND};
    let field = dressed(BLOCK_FARMLAND).unwrap();
    assert!(is_dressed(field) && is_known_block(field), "a dressed field is an id the server refuses");
    assert_eq!(block_kind(field), BLOCK_FARMLAND);
    assert_eq!(dressed(field), None, "a field took ash twice");
    assert_eq!(dressed(BLOCK_DIRT), None);
    const { assert!(ASH_DRESSING_FACTOR < 1.0) };
}

#[test]
fn the_undergrowth_burns_and_the_lake_does_not() {
    use crate::types::{BLOCK_DRY_GRASS, BLOCK_KELP, BLOCK_TALL_GRASS, BLOCK_WATER};
    assert_eq!(fuel(BLOCK_TALL_GRASS), Some(Fuel::Grass));
    assert_eq!(fuel(BLOCK_DRY_GRASS), Some(Fuel::Grass));
    // The one thing a fire must never be.
    assert_eq!(fuel(BLOCK_KELP), None, "the sea was kindling");
    assert_eq!(fuel(BLOCK_WATER), None);
    // Burns where it stood, its flame in its own cell, and leaves the ash a
    // burnt meadow carries -- on the ground, and only there.
    assert_eq!(Fuel::Grass.burn_seconds(), UNDERGROWTH_BURN_SECONDS);
    let burning = alight(BLOCK_TALL_GRASS).unwrap();
    assert_eq!(block_kind(burning), crate::types::BLOCK_BURNING_GRASS);
    assert!(is_blazing(burning) && flames_in_its_cell(burning));
    assert_eq!(fuel(burning), None, "a burning tuft caught again");
    assert_eq!(burnt(burning, true), Some(crate::types::BLOCK_ASH));
    assert_eq!(burnt(burning, false), Some(crate::types::BLOCK_AIR), "ash was left hanging in the air");
}

#[test]
fn a_tuft_takes_before_a_plank_and_a_plank_before_a_log() {
    // The order is the mechanic: a fire finds the grass, the grass
    // finds the wall, and the player has the minute in between.
    assert!(Fuel::Grass.catch_heat() < Fuel::Boards.catch_heat());
    assert!(Fuel::Boards.catch_heat() < Fuel::Log.catch_heat());
}

#[test]
fn the_same_meadow_is_a_hazard_in_summer_and_is_not_in_winter() {
    use crate::season::{MIDSUMMER_WORLD_TIME, YEAR_DAYS};
    let summer = seasoning(MIDSUMMER_WORLD_TIME);
    let winter = seasoning(MIDSUMMER_WORLD_TIME + YEAR_DAYS * 0.5);
    assert!(summer < winter, "summer {summer} winter {winter}");
    assert!((DRY_SEASON..=WET_SEASON).contains(&summer));
    assert!((DRY_SEASON..=WET_SEASON).contains(&winter));
    // A whole year and the factor never leaves its two ends: a
    // threshold multiplied by nothing is fuel that catches instantly.
    for day in 0..(YEAR_DAYS as i32 * 2) {
        let f = seasoning(day as f32);
        assert!((DRY_SEASON..=WET_SEASON).contains(&f), "day {day} gave {f}");
    }
}

#[test]
fn wet_wood_and_green_wood_resist_what_dry_wood_takes() {
    let green = crate::wood::green(BLOCK_LOG);
    assert_eq!(damp_factor(green), DAMP, "green timber caught like seasoned");
    assert_eq!(damp_factor(BLOCK_LOG), 1.0);
    const { assert!(DAMP > 1.0) };
}

/// **Every piece a grown tree is built of burns, in its own shape**: a
/// twig of every bark and width, a bough of every bark and width. Alight it
/// is the same width in the burning bark, and burnt out a bough is the same
/// width in the charred one while a twig is gone. A trunk was a cube of log
/// to `fuel`, and the generator has grown no tree of those since branches,
/// so a burning wood left every trunk standing green ("стволы не горят").
/// A drowned snag in its pool is never fuel.
#[test]
fn every_twig_and_bough_of_every_bark_burns_in_its_own_shape_and_a_drowned_one_does_not() {
    use crate::types::{
        birch_branch, branch, branch_width, drowned, in_bark_of, is_bough, is_known_block, is_twig, OWN_BARK,
        BLOCK_CHARRED_BOUGH,
    };
    let mut pieces: Vec<BlockId> = Vec::new();
    for width in (2..=16u8).step_by(2) {
        pieces.push(branch(width));
        if width <= crate::types::BIRCH_WIDEST {
            pieces.push(birch_branch(width));
        }
        for &(log, _, _) in OWN_BARK.iter().take(4) {
            pieces.push(in_bark_of(branch(width), log));
        }
    }
    for piece in pieces {
        let name = crate::types::block_name(piece);
        let kind = fuel(piece).unwrap_or_else(|| panic!("a {name} {:?} wide does not burn", branch_width(piece)));
        assert_eq!(kind, if is_twig(piece) { Fuel::Twig } else { Fuel::Bough });
        let burning = alight(piece).unwrap();
        assert!(is_blazing(burning), "a {name} alight is not burning");
        assert!(is_known_block(burning), "a {name} alight is an invented id");
        assert_eq!(branch_width(burning), branch_width(piece), "a {name} swelled or shrank as it caught");
        assert!(fuel(burning).is_none(), "a {name} alight caught again");
        let left = burnt(burning, false).unwrap();
        if is_twig(piece) {
            assert_eq!(left, BLOCK_AIR, "a {name} burnt out left {}", crate::types::block_name(left));
        } else {
            assert!(is_bough(left) && block_kind(left) == BLOCK_CHARRED_BOUGH, "a {name} burnt out left {}", crate::types::block_name(left));
            assert_eq!(branch_width(left), branch_width(piece), "a {name} charred to another width");
            assert!(is_known_block(left));
            assert!(fuel(left).is_none(), "char caught again");
        }
    }
    assert_eq!(fuel(drowned(branch(12))), None, "a drowned snag burns");
}

/// **A clump of leaves touching no wood and no ground is floating**; one
/// touching a twig, even at a corner, is held, and so is one resting on a
/// roof. See `unsupported_leaves`.
#[test]
fn leaves_that_touch_nothing_solid_are_floating_and_leaves_on_a_twig_or_a_roof_are_not() {
    use crate::types::{branch, BLOCK_LEAVES};
    let mut solid: HashMap<(i32, i32, i32), BlockId> = HashMap::new();
    // A twig with a leaf on it at a corner.
    solid.insert((0, 10, 0), branch(4));
    solid.insert((1, 11, 1), BLOCK_LEAVES);
    // A clump of two in the air.
    solid.insert((6, 12, 0), BLOCK_LEAVES);
    solid.insert((6, 13, 1), BLOCK_LEAVES);
    // A leaf on a roof.
    solid.insert((-5, 10, 0), BLOCK_STONE);
    solid.insert((-5, 11, 0), BLOCK_LEAVES);
    let look = |x, y, z| Some(solid.get(&(x, y, z)).copied().unwrap_or(BLOCK_AIR));
    assert_eq!(unsupported_leaves(look, (0, 11, 0), 8), vec![(6, 12, 0), (6, 13, 1)]);
    // ...and nothing is taken that the world could not show.
    let unknown = |x, y, z| if x > 5 { None } else { look(x, y, z) };
    assert!(unsupported_leaves(unknown, (6, 12, 0), 2).is_empty(), "leaves at the edge of the loaded world fell");
}

// ---- torches and water ----

#[test]
fn water_puts_a_pole_and_a_wall_torch_out_where_they_stand_and_a_burning_hearth_out_to_its_cold_self() {
    use crate::types::{
        burnt_out, faced, Facing, BLOCK_BLOOMERY_LIT, BLOCK_FIREPIT, BLOCK_FIREPIT_LIT, BLOCK_KILN_LIT, BLOCK_STANDING_TORCH,
        BLOCK_WALL_TORCH, BLOCK_WALL_TORCH_OUT,
    };
    assert_eq!(doused(BLOCK_STANDING_TORCH_LIT), Some(BLOCK_STANDING_TORCH_OUT));
    let facing = faced(BLOCK_WALL_TORCH, Facing::East);
    assert_eq!(
        doused(facing),
        Some(faced(BLOCK_WALL_TORCH_OUT, Facing::East)),
        "a wall torch the water reached did not go out on its wall, facing the way it faced"
    );
    assert_eq!(doused(BLOCK_FIREPIT_LIT), Some(BLOCK_FIREPIT));
    for lit in [BLOCK_CAMPFIRE_LIT, faced(BLOCK_KILN_LIT, Facing::West), BLOCK_BLOOMERY_LIT] {
        assert_eq!(doused(lit), burnt_out(lit), "{} is not put out as its fuel running out would leave it", crate::types::block_name(lit));
    }
    for nothing in [BLOCK_STANDING_TORCH, BLOCK_STANDING_TORCH_OUT, BLOCK_WALL_TORCH_OUT, crate::types::BLOCK_CAMPFIRE, BLOCK_AIR] {
        assert_eq!(doused(nothing), None, "{} was doused", crate::types::block_name(nothing));
    }
}

#[test]
fn water_in_a_hearth_reaches_its_embers_at_a_quarter_and_a_torch_its_wad_at_three_quarters_and_only_on_the_way_up() {
    use crate::types::{BLOCK_CAMPFIRE, BLOCK_KILN_LIT, BLOCK_STANDING_TORCH, BLOCK_WALL_TORCH};
    assert_eq!(flame_line(BLOCK_CAMPFIRE_LIT), Some(EMBERS_EIGHTHS));
    assert_eq!(flame_line(BLOCK_CAMPFIRE), Some(EMBERS_EIGHTHS), "a laid fire's fuel is not wetted where a lit one's goes out");
    assert_eq!(flame_line(BLOCK_KILN_LIT), Some(EMBERS_EIGHTHS));
    assert_eq!(flame_line(BLOCK_WALL_TORCH), Some(FLAME_EIGHTHS));
    assert_eq!(flame_line(BLOCK_STANDING_TORCH_LIT), Some(FLAME_EIGHTHS));
    assert_eq!(flame_line(BLOCK_STANDING_TORCH), None, "the pole has a flame of its own");
    assert_eq!(flame_line(BLOCK_AIR), None);
    assert!(!drowned_by(BLOCK_CAMPFIRE_LIT, 0, EMBERS_EIGHTHS - 1), "a film round the stones put the coals out");
    assert!(drowned_by(BLOCK_CAMPFIRE_LIT, 0, EMBERS_EIGHTHS));
    assert!(drowned_by(BLOCK_CAMPFIRE_LIT, 1, 8));
    assert!(!drowned_by(BLOCK_CAMPFIRE_LIT, EMBERS_EIGHTHS, 8), "water already over the embers crossed the line again");
    assert!(!drowned_by(BLOCK_CAMPFIRE_LIT, 8, 1), "water going down drowned a fire");
    assert!(!drowned_by(BLOCK_WALL_TORCH, 0, FLAME_EIGHTHS - 1), "water under the wad reached it");
    assert!(drowned_by(BLOCK_WALL_TORCH, FLAME_EIGHTHS - 1, FLAME_EIGHTHS));
}

#[test]
fn water_reaches_a_wad_from_beside_at_the_top_quarter_and_from_over_at_once() {
    assert!(!wad_under_water(0, false));
    assert!(!wad_under_water(FLAME_EIGHTHS - 1, false), "water under the wad reached it");
    assert!(wad_under_water(FLAME_EIGHTHS, false));
    assert!(wad_under_water(1, true), "water standing on the cell left its wad dry");
}

#[test]
fn a_torch_is_not_set_up_with_its_wad_under_water_and_is_beside_water_under_it() {
    use crate::fluid;
    use crate::types::{BLOCK_STONE, BLOCK_TORCH_LIT, BLOCK_WALL_TORCH, BLOCK_WATER};
    // A pool at y = 1 to `depth`, all round the cell (0, 1, 0) and over
    // nothing; the cell itself is air.
    let pool = |depth: u8| {
        move |x: i32, y: i32, z: i32| {
            Some(if y == 1 && (x, z) != (0, 0) {
                fluid::with_depth(depth)
            } else if y < 1 {
                BLOCK_STONE
            } else {
                BLOCK_AIR
            })
        }
    };
    assert_eq!(drowns_where_placed(BLOCK_WALL_TORCH, (0, 1, 0), pool(FLAME_EIGHTHS)), Some(true));
    assert_eq!(drowns_where_placed(BLOCK_WALL_TORCH, (0, 1, 0), pool(FLAME_EIGHTHS - 1)), Some(false));
    // A pole's flame is a cell up: the same pool is only at its foot.
    assert_eq!(drowns_where_placed(BLOCK_STANDING_TORCH, (0, 1, 0), pool(fluid::SOURCE_DEPTH)), Some(false));
    assert_eq!(drowns_where_placed(BLOCK_STANDING_TORCH, (0, 0, 0), pool(fluid::SOURCE_DEPTH)), Some(true), "a pole with its flame in the pool went up");
    // Into the water itself: a film is the floor of the torch's cell, and
    // water to the wad is over it.
    assert_eq!(drowns_where_placed(BLOCK_WALL_TORCH, (1, 1, 0), pool(1)), Some(false), "a torch was refused a film on its cell's floor");
    assert_eq!(drowns_where_placed(BLOCK_WALL_TORCH, (1, 1, 0), pool(FLAME_EIGHTHS)), Some(true), "a torch went into water to its wad");
    // Anything else is not a torch, whatever the water.
    assert_eq!(drowns_where_placed(BLOCK_TORCH_LIT, (0, 1, 0), pool(fluid::SOURCE_DEPTH)), None);
    assert_eq!(drowns_where_placed(BLOCK_WATER, (0, 1, 0), pool(fluid::SOURCE_DEPTH)), None);
}
