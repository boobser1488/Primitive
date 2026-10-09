use super::{current_at, CURRENT_SPEED};

/// **The sea has to come back.** A flow that all went one way would
/// take every moored raft off one coast and pin the rest against the
/// other; this is the property that says it circulates instead. Flow
/// measured out of a square, which is what "nothing piles up" means:
/// what goes in comes out.
#[test]
fn the_sea_circulates_rather_than_draining_into_a_corner() {
    let deep = 40.0;
    for (cx, cz) in [(0.0, 0.0), (3_000.0, -1_200.0), (-800.0, 5_000.0)] {
        let side = 40.0;
        let mut out_of_it = 0.0;
        let steps = 64;
        for i in 0..steps {
            let t = (i as f32 + 0.5) / steps as f32 * side - side / 2.0;
            // ...through the four walls, outward positive.
            out_of_it += current_at(cx + side / 2.0, cz + t, deep, 1.0).0;
            out_of_it -= current_at(cx - side / 2.0, cz + t, deep, 1.0).0;
            out_of_it += current_at(cx + t, cz + side / 2.0, deep, 1.0).1;
            out_of_it -= current_at(cx + t, cz - side / 2.0, deep, 1.0).1;
        }
        let per_wall = out_of_it / (4.0 * steps as f32);
        assert!(
            per_wall.abs() < CURRENT_SPEED / 100.0,
            "water is piling up at ({cx}, {cz}): {per_wall} a sample out of the square"
        );
    }
}

#[test]
fn the_shallows_carry_nothing_and_the_deep_carries_at_most_its_own_speed() {
    // A current in the surf would drag a player off the beach they
    // were walking along and shift a raft tied up in a bay.
    for depth in [0.0, 4.0, 11.9] {
        assert_eq!(current_at(120.0, -340.0, depth, 2.0), (0.0, 0.0), "the shallows moved at {depth} deep");
    }
    let mut fastest: f32 = 0.0;
    for x in (-4_000..4_000).step_by(97) {
        for z in (-4_000..4_000).step_by(103) {
            let (dx, dz) = current_at(x as f32, z as f32, 40.0, 3.5);
            fastest = fastest.max(dx.hypot(dz));
        }
    }
    assert!(fastest <= CURRENT_SPEED + 1e-4, "the sea ran at {fastest} blocks a second");
    assert!(fastest > CURRENT_SPEED * 0.9, "the sea never reaches its own speed: {fastest}");
}

#[test]
fn the_belts_move_over_the_weeks_but_not_inside_one_crossing() {
    // The pattern turns, or a sailor learns the sea once and it is
    // never news again -- and it must not turn so fast that a
    // crossing begun with the current ends against it.
    let (here, deep) = ((1_500.0, 900.0), 40.0);
    let now = current_at(here.0, here.1, deep, 0.0);
    let in_an_hour = current_at(here.0, here.1, deep, 1.0 / 24.0);
    let in_a_fortnight = current_at(here.0, here.1, deep, 14.0);
    let moved = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
    assert!(moved(now, in_an_hour) < CURRENT_SPEED * 0.2, "the sea changed its mind inside an hour");
    assert!(moved(now, in_a_fortnight) > CURRENT_SPEED * 0.2, "the sea is the same sea a fortnight later");
}

/// Both sides of the wire work it out; neither sends it.
#[test]
fn the_same_place_at_the_same_hour_is_the_same_current() {
    assert_eq!(current_at(210.0, -77.0, 33.0, 4.25), current_at(210.0, -77.0, 33.0, 4.25));
    // ...and a clock that has gone wrong does not put NaN in a raft.
    let (dx, dz) = current_at(0.0, 0.0, 40.0, f32::NAN);
    assert!(dx.is_finite() && dz.is_finite(), "a broken clock made the sea {dx}, {dz}");
}

use super::*;
use crate::types::{BLOCK_STONE, BLOCK_WATER};

/// Nothing is created and nothing is lost.
///
/// **The property the whole model exists for.** The old rule
/// computed a level from the neighbours, so a source made water out
/// of nothing for ever and a pond could not be drained. Here every
/// change is a transfer: what one cell loses, another gains,
/// exactly.
#[test]
fn moving_water_between_two_cells_neither_makes_nor_loses_any() {
    for here in 0..=SOURCE_DEPTH {
        for there in 0..=SOURCE_DEPTH {
            let sideways = level_transfer(here, there);
            assert!(sideways <= here, "a cell gave away {sideways} of {here}");
            assert!(
                there + sideways <= SOURCE_DEPTH,
                "{there} took {sideways} and overflowed",
            );

            let down = fall_transfer(here, there);
            assert!(down <= here, "a cell dropped {down} of {here}");
            assert!(
                there + down <= SOURCE_DEPTH,
                "{there} took {down} from above and overflowed",
            );
        }
    }
}

/// Levelling settles instead of sloshing.
///
/// **Both halves of `level_transfer` are here to make this true**,
/// and a levelling automaton that fails it is the classic way this
/// kind of simulation goes wrong: two cells swapping the same unit
/// at the tick rate, for ever, which is a shimmer on screen and an
/// unbounded amount of work under it.
///
/// Run to a fixed point rather than for a fixed count, so the test
/// says "it stops" rather than "it had not obviously failed after
/// n steps".
#[test]
fn a_row_of_puddles_levels_out_and_then_stands_still() {
    // The worst case for a rule that moves half: everything at one
    // end, nothing at the other.
    let mut row = [SOURCE_DEPTH, 0, 0, 0, 0, 0, 0, 0];
    let total: u32 = row.iter().map(|v| *v as u32).sum();

    let mut steps = 0;
    loop {
        let mut moved = false;
        for i in 0..row.len() - 1 {
            let (left, right) = (row[i], row[i + 1]);
            let there = level_transfer(left, right);
            if there > 0 {
                row[i] -= there;
                row[i + 1] += there;
                moved = true;
            }
            let back = level_transfer(row[i + 1], row[i]);
            if back > 0 {
                row[i + 1] -= back;
                row[i] += back;
                moved = true;
            }
        }
        if !moved {
            break;
        }
        steps += 1;
        assert!(steps < 1000, "the row never settled: {row:?}");
    }

    let after: u32 = row.iter().map(|v| *v as u32).sum();
    assert_eq!(total, after, "levelling changed how much water there was");
    // Settled means no two neighbours differ by more than one --
    // which is as level as whole units can be.
    for pair in row.windows(2) {
        assert!(
            pair[0].abs_diff(pair[1]) <= 1,
            "it stopped without levelling: {row:?}",
        );
    }
}

/// An ocean costs nothing, because nothing about it is unequal.
///
/// The old model earned this with an early return on sources. This
/// one earns it from the rule itself, which is better: there is no
/// case to remember to keep.
#[test]
fn water_beside_water_of_the_same_depth_does_not_move() {
    for depth in 1..=SOURCE_DEPTH {
        assert_eq!(level_transfer(depth, depth), 0);
    }
    // ...and a full cell cannot pour into another full one, which
    // is the same statement for the cell below.
    assert_eq!(fall_transfer(SOURCE_DEPTH, SOURCE_DEPTH), 0);
}

/// Water falls before it spreads, and falls all at once.
#[test]
fn a_cell_with_somewhere_to_fall_empties_into_it_first() {
    // Into nothing: all of it goes.
    assert_eq!(fall_transfer(5, 0), 5);
    // Into something part full: as much as fits.
    assert_eq!(fall_transfer(5, SOURCE_DEPTH - 2), 2);
    // A waterfall does not puddle at the top: whatever is left
    // after the fall is what spreads, and here nothing is left.
    let here = 6;
    let dropped = fall_transfer(here, 0);
    assert_eq!(here - dropped, 0, "water stayed up when it could have fallen");
}

/// A fed cell keeps one eighth of a fall and nothing else changes.
#[test]
fn a_fed_falling_cell_keeps_one_eighth_and_an_unfed_one_keeps_nothing() {
    for here in 0..=SOURCE_DEPTH {
        for below in 0..=SOURCE_DEPTH {
            let plain = fall_transfer(here, below);
            // Unfed is the old rule exactly: a drop, or the last of a
            // stream, still leaves nothing behind in the air.
            assert_eq!(fall_keeping(here, below, false), plain);
            let fed = fall_keeping(here, below, true);
            // Never more than the old rule, so no water is made...
            assert!(fed <= plain, "{here} over {below} fell {fed}, more than {plain}");
            // ...and a fed cell with water in it is never emptied.
            if here > 0 && plain > 0 {
                assert!(here - fed >= 1, "{here} over {below} was emptied while fed");
            }
            // Only the emptying case is touched: a cell whose fall
            // was already stopped by a nearly full cell below keeps
            // what that left it, not an eighth less.
            if plain < here {
                assert_eq!(fed, plain, "{here} over {below} was held back needlessly");
            }
        }
    }
}

/// Levelling settles because it strictly flattens, and that is the
/// whole proof -- at any distance.
///
/// **Why this is stated as a sum of squares and not as "it looks
/// settled".** The simulation now applies [`level_transfer`] between
/// two cells that are not neighbours -- a cell that has just given
/// water away draws on whatever is standing within reach of it, see
/// `primitive_server::logic::water` -- and the obvious worry about a
/// rule that reaches is that it can find a partner four cells away
/// and trade with it for ever. It cannot, and the reason has nothing
/// to do with how far apart they are: every transfer strictly
/// reduces the sum of the squares of the depths, which is a
/// non-negative integer. A quantity that goes down by at least one
/// on every write and cannot go below zero is a simulation that
/// stops.
///
/// Falling is the other half and it is bounded the same way, by a
/// quantity that counts how high the water is: an eighth that falls
/// drops a whole storey, and the most the squares can go *up* by
/// when it lands is 256. So `256 * (how high everything is) + (the
/// sum of the squares)` falls on every transfer of either kind.
#[test]
fn every_transfer_flattens_the_water_and_so_the_simulation_stops() {
    for here in 0..=SOURCE_DEPTH {
        for there in 0..=SOURCE_DEPTH {
            let moved = level_transfer(here, there);
            if moved == 0 {
                continue;
            }
            let square = |a: u8, b: u8| a as u32 * a as u32 + b as u32 * b as u32;
            assert!(
                square(here - moved, there + moved) < square(here, there),
                "moving {moved} from {here} to {there} did not flatten anything"
            );
            // ...and it never overshoots into a swap, which would
            // flatten nothing and oscillate for ever.
            assert!(
                here - moved >= there + moved,
                "moving {moved} from {here} to {there} put the deeper cell underneath"
            );
        }
    }
}

/// The sky is the only thing here that makes water, and what bounds
/// it is written into the rule rather than into the caller.
#[test]
fn rain_deepens_water_that_is_there_and_never_starts_any() {
    // Nothing from nothing: a dry cell stays dry however long it
    // rains. Every open cell in the world is rained on, and one
    // eighth draws exactly like eight, so the alternative is a
    // meadow that turns into a lake in a downpour.
    assert_eq!(rain_transfer(0), 0);
    // A ceiling that does not depend on how long it rains.
    assert_eq!(rain_transfer(SOURCE_DEPTH), 0);
    for here in 1..SOURCE_DEPTH {
        assert_eq!(rain_transfer(here), 1, "the sky poured {here} deep");
        assert!(here + rain_transfer(here) <= SOURCE_DEPTH);
    }
}

#[test]
fn a_cell_that_is_not_water_has_no_depth() {
    assert_eq!(depth(BLOCK_STONE), 0);
    assert_eq!(depth(crate::types::BLOCK_AIR), 0);
    assert_eq!(surface_height(BLOCK_STONE), 0.0);
    assert!(!is_source(BLOCK_STONE));
    assert!(!is_flowing(BLOCK_STONE));
}

#[test]
fn a_full_cell_is_a_source_and_is_drawn_a_little_low() {
    assert_eq!(depth(BLOCK_WATER), SOURCE_DEPTH);
    assert!(is_source(BLOCK_WATER));
    assert!(!is_flowing(BLOCK_WATER));
    assert!((surface_height(BLOCK_WATER) - (1.0 - SURFACE_DROP)).abs() < 1e-6);
}

#[test]
fn a_save_written_before_any_of_this_reads_back_as_an_ocean_of_sources() {
    // **The whole reason the encoding is this way round.** The
    // variant field's "full" value is a source, and plain
    // `BLOCK_WATER` -- which is what every world ever generated is
    // made of -- carries exactly that. No migration, and an ocean
    // that behaves like an ocean the moment the new rules load.
    assert!(is_source(BLOCK_WATER));
    assert_eq!(with_depth(SOURCE_DEPTH), BLOCK_WATER);
}

/// Each eighth is drawn one eighth higher than the last, a full cell
/// exactly where the sea has always been, and one eighth as a film
/// rather than nothing.
#[test]
fn every_depth_survives_the_round_trip_and_is_drawn_at_its_own_height() {
    let full = surface_height(BLOCK_WATER);
    let mut below = 0.0f32;
    for n in 1..=SOURCE_DEPTH {
        let cell = with_depth(n);
        assert_eq!(depth(cell), n, "depth {n} did not survive the round trip");
        assert_eq!(is_source(cell), n == SOURCE_DEPTH);
        assert_eq!(is_flowing(cell), n < SOURCE_DEPTH);
        let height = surface_height(cell);
        assert!(height > below, "depth {n} is not drawn above depth {}", n - 1);
        assert!(height <= full, "depth {n} is drawn above a full cell");
        let step = full / SOURCE_DEPTH as f32;
        assert!(
            (height - step * n as f32).abs() < 1e-6,
            "depth {n}: {height} is not {n} eighths of a full cell"
        );
        below = height;
    }
    assert!((full - (1.0 - SURFACE_DROP)).abs() < 1e-6, "a full cell has moved");
    assert_eq!(with_depth(0), crate::types::BLOCK_AIR, "nothing is air");
}

#[test]
fn a_cell_covers_exactly_what_it_is_drawn_as() {
    // The collider and the fog read this; the mesher draws
    // `surface_height`. They have to be the same line, or the fog
    // comes on above the water.
    assert!(covers(BLOCK_WATER, 0.0));
    assert!(covers(BLOCK_WATER, 1.0 - SURFACE_DROP - 0.01));
    assert!(!covers(BLOCK_WATER, 1.0 - SURFACE_DROP + 0.01));
    assert!(!covers(BLOCK_STONE, 0.5), "stone is not something you swim in");

    // The last cell of a spill is still a cell of water, and is
    // covered exactly as deeply as it is drawn -- which is an
    // eighth. That is the point: what the collider walks into is
    // what the mesher drew, ankle-deep here and waist-deep there.
    let barely = with_depth(1);
    assert!(covers(barely, 0.05));
    assert!(covers(barely, surface_height(barely) - 0.01));
    assert!(!covers(barely, surface_height(barely) + 0.01));
    assert!(!covers(barely, 0.5), "a film of water is not something you swim in");
}

#[test]
fn a_cell_with_water_over_it_is_covered_all_the_way_to_the_top() {
    // **The band that let a submerged player breathe.** The drop
    // belongs to the cell where the air starts and to no other, so
    // the top `SURFACE_DROP` of a cell with more water above it is
    // under water like the rest of it. Without this, one eye height
    // in eight -- twelve per cent, at any depth -- read as "head
    // above water", and the meter refilled every time a player's
    // eyes drifted into the band.
    let deep = 1.0 - SURFACE_DROP + 0.01;
    assert!(!covers(BLOCK_WATER, deep), "this is the shoreline answer");
    assert!(covers_with_above(BLOCK_WATER, BLOCK_WATER, deep));
    assert!(covers_with_above(BLOCK_WATER, BLOCK_WATER, 0.999));

    // The very top of the cell is the floor of the next one up, and
    // belongs to it. Anything else and the two cells would overlap.
    assert!(!covers_with_above(BLOCK_WATER, BLOCK_WATER, 1.0));

    // With air above, it is `covers` exactly -- the surface is a
    // surface again.
    for height in [0.0f32, 0.5, 1.0 - SURFACE_DROP - 0.01, deep, 0.999] {
        assert_eq!(
            covers_with_above(BLOCK_WATER, crate::types::BLOCK_AIR, height),
            covers(BLOCK_WATER, height),
            "the top cell of a column stopped agreeing with `covers` at {height}"
        );
    }
    // ...and stone is not water whatever is stacked on it.
    assert!(!covers_with_above(BLOCK_STONE, BLOCK_WATER, 0.5));

    // A thin cell under a full one is covered to the top like any
    // other: the depth is invisible, and a seam through the middle
    // of a waterfall is exactly what this prevents.
    let barely = with_depth(1);
    assert!(covers_with_above(barely, BLOCK_WATER, deep));
    assert_eq!(surface_height_with_above(barely, BLOCK_WATER), 1.0);
}

#[test]
fn a_column_of_water_is_drawn_as_one_unbroken_box() {
    // **The bug a player photographed as "a cube of water floating
    // in the air".** A column of water -- a waterfall, the depth of
    // a lake, anything with water stacked on water -- is drawn cell
    // by cell, and the boxes have to meet exactly: a gap is a slot
    // you can see the bed through, an overlap is a doubled pane of
    // blending.
    //
    // The mesher draws a cell from `-underhang` to `drawn_top`,
    // both measured from the cell's own floor. So for any two cells
    // one above the other, the top of the lower has to be the bottom
    // of the upper -- whatever the lower's own depth happens to be
    // while the column is still settling.
    let air = crate::types::BLOCK_AIR;
    for lower in [BLOCK_WATER, with_depth(1), with_depth(5)] {
        for upper in [BLOCK_WATER, with_depth(1), with_depth(7)] {
            let lower_top = drawn_top(lower, upper, BLOCK_STONE);
            // The upper cell's floor is one block up, hung down by
            // its underhang.
            let upper_bottom = 1.0 - underhang(upper, lower);
            assert!(
                (lower_top - upper_bottom).abs() < 1e-6,
                "a cell of {upper} over a cell of {lower} is drawn from {upper_bottom}                      while the one under it stops at {lower_top}"
            );
        }
        // ...and with air over it, the cell keeps its surface: the
        // drop is what makes a waterline visible, and hanging the
        // *lower* cell up to meet the upper one -- which is what
        // this used to do -- put a step in the middle of a pool.
        assert_eq!(underhang(air, lower), 0.0, "air is not drawn at all");
        assert!(
            (drawn_top(lower, air, BLOCK_STONE) - surface_height(lower)).abs() < 1e-6,
            "a surface cell is drawn at its own depth"
        );
    }
    // Nothing hangs below dry ground, or a pool would be drawn
    // through its own bed.
    assert_eq!(underhang(BLOCK_WATER, BLOCK_STONE), 0.0);
    assert_eq!(underhang(BLOCK_WATER, air), 0.0);
    assert_eq!(underhang(BLOCK_STONE, BLOCK_WATER), 0.0);
}

#[test]
fn water_under_ice_is_full_to_the_ice_for_the_eye_and_for_the_body() {
    let ice = crate::types::BLOCK_ICE;
    for depth in 1..=SOURCE_DEPTH {
        let water = with_depth(depth);
        assert_eq!(drawn_top(water, ice, BLOCK_STONE), 1.0, "{depth} eighths under ice drawn short");
        assert_eq!(surface_height_with_above(water, ice), 1.0);
        assert!(covers_with_above(water, ice, 0.99), "an eye just under the ice is out of the water");
    }
    // A stone set into a lake is still stood on the surface round it.
    assert!(!is_lid(BLOCK_STONE));
    assert_eq!(surface_height_with_above(BLOCK_WATER, BLOCK_STONE), surface_height(BLOCK_WATER));
}

#[test]
fn the_front_of_a_fall_is_drawn_as_a_whole_cell_and_not_as_a_plate() {
    // Water with air under it is on its way down, and an eighth of it
    // drawn at its depth was a plate hanging in the air.
    let air = crate::types::BLOCK_AIR;
    for depth in 1..=SOURCE_DEPTH {
        let falling = with_depth(depth);
        assert_eq!(drawn_top(falling, air, air), 1.0 - SURFACE_DROP, "{depth} eighths in the air");
        assert!(is_falling(falling, air));
        // Standing on anything, it is a surface again.
        for floor in [BLOCK_STONE, BLOCK_WATER, crate::types::BLOCK_TALL_GRASS] {
            assert!(!is_falling(falling, floor));
            assert!((drawn_top(falling, air, floor) - surface_height(falling)).abs() < 1e-6);
        }
    }
    // Air over air is not water falling.
    assert!(!is_falling(air, air));
    assert_eq!(drawn_top(air, air, air), 0.0);
}

#[test]
fn what_is_drawn_and_what_is_swum_in_cover_the_same_water() {
    // The two halves of the same volume, asked from opposite ends.
    // `covers_with_above` is what the collider, the drowning check
    // and the fog read; the mesher reads `underhang` and
    // `surface_height`. They partition a column differently -- the
    // drawn boxes are offset by the drop from the cells they belong
    // to -- and the *union* has to be the same, or a player swims
    // through water that is not where it is drawn.
    //
    // A column of three cells of water standing on stone, sampled
    // finely from the bed to well above the surface.
    let cell_at = |y: i32| if (0..3).contains(&y) { BLOCK_WATER } else { crate::types::BLOCK_AIR };
    for step in -10..=45 {
        let height = step as f32 / 10.0;
        let cell = height.floor() as i32;
        let within = height - cell as f32;
        let swum = covers_with_above(cell_at(cell), cell_at(cell + 1), within);
        // Drawn: some cell's box contains this height.
        let drawn = (-1..=4).any(|y| {
            let block = cell_at(y);
            if !is_liquid(block) {
                return false;
            }
            let bottom = y as f32 - underhang(block, cell_at(y - 1));
            let top = y as f32 + surface_height(block);
            height >= bottom && height < top
        });
        assert_eq!(
            swum, drawn,
            "at {height} the water is {} but drawn {}",
            if swum { "swum in" } else { "not swum in" },
            if drawn { "there" } else { "nowhere" }
        );
    }
}

#[test]
fn a_sheet_levels_to_within_an_eighth_without_making_or_losing_any() {
    // Every wedge and every lopsided sheet a player can make, small
    // enough to walk exhaustively: four cells, every depth.
    for a in 0..=SOURCE_DEPTH {
        for b in 0..=SOURCE_DEPTH {
            for c in 0..=SOURCE_DEPTH {
                for d in 0..=SOURCE_DEPTH {
                    let mut sheet = [a, b, c, d];
                    let total: u32 = sheet.iter().map(|&x| u32::from(x)).sum();
                    let mut passes = 0;
                    while level_sheet(&mut sheet) {
                        passes += 1;
                        assert!(passes <= 16, "{a} {b} {c} {d} never came to rest: {sheet:?}");
                        assert!(sheet.iter().all(|&x| x <= SOURCE_DEPTH), "a pass overfilled a cell: {sheet:?}");
                    }
                    assert_eq!(sheet.iter().map(|&x| u32::from(x)).sum::<u32>(), total);
                    let (low, high) = (sheet.iter().min().unwrap(), sheet.iter().max().unwrap());
                    assert!(high - low <= 1, "{a} {b} {c} {d} rested at {sheet:?}");
                }
            }
        }
    }
}

#[test]
fn a_wedge_settles_a_little_a_pass_rather_than_snapping_flat() {
    let mut wedge = [8, 7, 6, 5, 4, 3, 2, 1];
    let before = wedge;
    assert!(level_sheet(&mut wedge));
    for (was, now) in before.iter().zip(&wedge) {
        assert!(was.abs_diff(*now) <= SHEET_STEP, "a cell jumped: {before:?} -> {wedge:?}");
    }
    let mut flat = [3, 4, 3, 4, 4];
    assert!(!level_sheet(&mut flat), "a sheet within an eighth still moved");
    assert_eq!(flat, [3, 4, 3, 4, 4]);
}

#[test]
fn the_sea_is_topped_up_a_little_a_pass_and_never_past_full() {
    let mut dimple = [8, 7, 6, 3, 8];
    assert!(water_table(&mut dimple));
    assert_eq!(dimple, [8, 8, 8, 5, 8], "the sea rose by more than a step, or past full");
    while water_table(&mut dimple) {}
    assert_eq!(dimple, [SOURCE_DEPTH; 5]);
    assert!(!water_table(&mut dimple), "a full sea still rose");
}

/// A row of cells along x at height 0, with stone all round it.
fn row(depths: &[u8]) -> impl Fn(i32, i32, i32) -> Option<BlockId> + '_ {
    move |x, y, z| {
        if y != 0 || z != 0 || x < 0 || x as usize >= depths.len() {
            return Some(BLOCK_STONE);
        }
        Some(with_depth(depths[x as usize]))
    }
}

#[test]
fn running_water_carries_toward_where_it_is_going_and_still_water_carries_nothing() {
    // A pond running out over a dry floor: the water moves toward +x.
    let (vx, vz) = running(1, 0, 0, &row(&[8, 6, 0]));
    assert!(vx > 0.0 && vz == 0.0, "a cell pouring toward +x pushed ({vx}, {vz})");
    let (vx, _) = running_velocity(running(1, 0, 0, &row(&[8, 6, 0])));
    assert!(vx > 0.0 && vx <= RUNNING_SPEED_MAX);
    // A settled sheet keeps differences of one it cannot split, and
    // they are not a current: a raft on a still pond stays put.
    for x in 0..5 {
        assert_eq!(running(x, 0, 0, &row(&[4, 3, 4, 4, 3])), (0.0, 0.0), "still water pushed at {x}");
    }
    // Stone, and water with nowhere to go, push nothing either.
    assert_eq!(running(0, 1, 0, &row(&[8])), (0.0, 0.0));
    assert_eq!(running(0, 0, 0, &row(&[8])), (0.0, 0.0));
}
