use super::*;
use crate::logic::falling::tests::TestWorld;
use crate::logic::rng::Rng;
use primitive_shared::types::{
    block_kind, BLOCK_AIR, BLOCK_CAMPFIRE_LIT, BLOCK_STONE, BLOCK_TALL_GRASS, BLOCK_WATER,
};
use primitive_shared::season;

const TICK: f32 = 1.0 / 20.0;

// ---- the year, and the lid it puts on a bay ----

/// Midsummer and midwinter as world times, which is what `Frost` is
/// handed. Written out rather than computed at each use, because a
/// season the test got wrong would look like a frost rule that did.
fn midwinter() -> f32 {
    season::MIDWINTER_DAY_OF_YEAR - season::WORLD_OPENS_ON_DAY
}

fn midsummer() -> f32 {
    season::MIDSUMMER_WORLD_TIME
}

/// A cold temperate lake: a floor of stone, a pool of full water on it with a
/// rim of stone round it (a bank is what ice starts from), open sky above.
/// The climate is handed in whole, so what is under test is the season and
/// never a seed.
fn a_pool() -> TestWorld {
    let world = floored();
    for x in -5i32..=5 {
        for z in -5i32..=5 {
            let rim = x.abs() == 5 || z.abs() == 5;
            world.put(x, 1, z, if rim { BLOCK_STONE } else { BLOCK_WATER });
        }
    }
    world
}

/// Runs `passes` of weather over the pool. Returns how many cells
/// changed in all.
///
/// **`SEASON` passes is the number a season is**, and it is not a round
/// figure: the frost offers [`COLUMNS_PER_PLAYER`] columns of the
/// thirty-seven thousand in its square each time, so the chance a
/// *particular* cell has not been offered one yet falls as
/// `exp(-passes * 128 / 37249)`. At 2700 that is one in ten thousand,
/// which is what makes "the whole bay" an assertion rather than a
/// gamble. In game time it is forty-five minutes -- one season.
const SEASON: usize = 2_700;

fn weather_on(frost: &mut Frost, world: &TestWorld, warmth: f32, time: f32, passes: usize) -> usize {
    let mut changed = 0;
    for _ in 0..passes {
        changed += frost
            .pass(world, &[(0, 1, 0)], time, |_, _, _| warmth, |_| Some(45.0))
            .len();
    }
    changed
}

/// Cells of the pool with ice in them, of any thickness.
fn ice_cells(world: &TestWorld) -> usize {
    let mut n = 0;
    for x in -4..=4 {
        for z in -4..=4 {
            n += usize::from(ice::eighths(world.get(x, 1, z)).is_some());
        }
    }
    n
}

/// Cells of the pool that are whole blocks of ice.
fn blocks_of_ice(world: &TestWorld) -> usize {
    let mut n = 0;
    for x in -4..=4 {
        for z in -4..=4 {
            n += usize::from(world.get(x, 1, z) == BLOCK_ICE);
        }
    }
    n
}

/// Thickness of the ice in a cell, in eighths: nought for water.
fn thickness(world: &TestWorld, x: i32, z: i32) -> u8 {
    ice::eighths(world.get(x, 1, z)).unwrap_or(0)
}

/// The whole mechanic in one sentence, and the answer to "на севере вся
/// вода заледеневшая хотя температура 20 градусов": a bay closes for
/// the winter and opens again, rather than being frozen for the life of
/// the world.
#[test]
fn a_bay_freezes_over_in_winter_and_opens_again_in_summer() {
    // A cool northern column: a tenth of the climate scale over the
    // generator's freezing line, so it is open water at the equinox and
    // the winter reaches it. `season::CLIMATE_SPAN_C` is fifty-six
    // degrees, so a tenth is five and a half of them.
    let warmth = primitive_shared::worldgen::CLIMATE_FREEZING + 0.10;
    let world = a_pool();
    let mut frost = Frost::seeded(7);

    // High summer: nothing happens, over and over.
    assert_eq!(weather_on(&mut frost, &world, warmth, midsummer(), SEASON), 0);
    assert_eq!(ice_cells(&world), 0, "a lake froze in July");

    // Midwinter closes it, and not into one block of ice: into a lid of
    // every thickness, the coldest corners the thickest.
    weather_on(&mut frost, &world, warmth, midwinter(), SEASON);
    assert_eq!(ice_cells(&world), 81, "the bay did not close: {} of 81 cells", ice_cells(&world));
    let thicknesses: Vec<u8> = (-4..=4).flat_map(|x| (-4..=4).map(move |z| (x, z))).map(|(x, z)| thickness(&world, x, z)).collect();
    assert!(thicknesses.iter().all(|&t| t >= 2), "a cell of the bay is a skin: {thicknesses:?}");

    // ...and the summer opens it again, back into water rather than
    // into nothing: what a thaw leaves has to be what a freeze took.
    weather_on(&mut frost, &world, warmth, midsummer(), SEASON);
    assert_eq!(ice_cells(&world), 0, "the bay did not open again");
    for x in -4..=4 {
        for z in -4..=4 {
            assert_eq!(
                fluid::depth(world.get(x, 1, z)),
                fluid::SOURCE_DEPTH,
                "the thaw at {x},{z} left {}",
                world.get(x, 1, z)
            );
        }
    }
}

/// **It is a season, not a switch.** The player has to watch the ice
/// close over an autumn; a bay that turns white in one tick is a
/// texture change rather than a thing that happened. See `Frost`'s note
/// on why the columns are sampled rather than swept.
#[test]
fn the_ice_closes_over_a_bay_gradually_rather_than_in_one_pass() {
    let warmth = primitive_shared::worldgen::CLIMATE_FREEZING + 0.10;
    let world = a_pool();
    let mut frost = Frost::seeded(11);
    // A few passes: a few seconds of a hard winter. Ice has begun, and it
    // is a skin -- no cell of it is a block, and none is thicker than the
    // visits there have been.
    weather_on(&mut frost, &world, warmth, midwinter(), 12);
    let so_far = ice_cells(&world);
    assert!(so_far > 0, "twelve seconds of midwinter froze nothing at all");
    assert!(so_far < 81, "the whole bay closed in twelve passes");
    assert_eq!(blocks_of_ice(&world), 0, "a cell of the bay was a block of ice in twelve passes");
    // ...and the pool is not finished with a tenth of a season either: the
    // ice is still thickening.
    weather_on(&mut frost, &world, warmth, midwinter(), SEASON / 20);
    assert!(blocks_of_ice(&world) < 81, "the whole bay was blocks of ice in an eighth of a season");
}

/// **The shore does not twitch.** The line ice is decided on moves with
/// the season and nothing else, and a column sitting exactly on it is
/// held where it is by `ice::THAW_MARGIN_C`: ice stays as thick as the cold
/// and half a degree more would make it. Without the margin a cell on the
/// line freezes and thaws on alternate passes, which at a pass a second is a
/// shoreline that strobes.
#[test]
fn a_column_exactly_on_the_freezing_line_does_not_strobe() {
    let world = a_pool();
    let mut frost = Frost::seeded(3);
    // The day the shift is zero is the day the world opens, so the line
    // is the generator's own -- and this column is on it to the digit.
    let on_the_line = primitive_shared::worldgen::CLIMATE_FREEZING;
    let mut was = [[0u8; 9]; 9];
    let (mut grew, mut thinned) = (0, 0);
    for _ in 0..SEASON {
        frost.pass(&world, &[(0, 1, 0)], 0.0, |_, _, _| on_the_line, |_| Some(45.0));
        for x in -4..=4 {
            for z in -4..=4 {
                let now = thickness(&world, x, z);
                let before = &mut was[(x + 4) as usize][(z + 4) as usize];
                grew += usize::from(now > *before);
                thinned += usize::from(now < *before);
                *before = now;
            }
        }
    }
    // With the weather held, a cell may thicken -- the water is on the cold
    // side of the line, so it freezes -- and none of them may thin again.
    assert_eq!(thinned, 0, "{thinned} cells on the line thinned again after {grew} thickened");
}

/// A tropical lagoon has a winter of about two degrees
/// (`season::seasonal_swing`), and no amount of it puts a lid on the
/// water. The same column at forty-five degrees freezes, which is what
/// makes this a test of the latitude rather than of the threshold.
#[test]
fn a_tropical_lagoon_keeps_its_winter_to_itself() {
    let warmth = primitive_shared::worldgen::CLIMATE_FREEZING + 0.10;
    for (latitude, want_ice) in [(8.0f32, false), (45.0, true)] {
        let world = a_pool();
        let mut frost = Frost::seeded(5);
        for _ in 0..SEASON {
            frost.pass(&world, &[(0, 1, 0)], midwinter(), |_, _, _| warmth, |_| Some(latitude));
        }
        assert_eq!(
            ice_cells(&world) > 0,
            want_ice,
            "at {latitude} degrees the midwinter pool has {} frozen cells",
            ice_cells(&world)
        );
    }
}

/// **An ice store is the player's.** Ice with a block over it is never
/// looked at, which is how somebody keeps a block they carried there --
/// and it is the same rule that lets a pond freeze under a canopy,
/// since leaves do not block the sky (`blocks_the_sky`).
#[test]
fn the_frost_reaches_as_far_as_a_player_sees_at_the_same_pace_and_a_columns_line_is_its_own() {
    let mut frost = Frost::seeded(1);
    frost.reach_view(24);
    assert_eq!(frost.radius, 24 * 16, "the frost stops short of the chunks a player is sent");
    // The pace a column is visited at does not fall with the reach...
    let near = COLUMNS_PER_PLAYER as f64 / f64::from((FROST_RADIUS * 2 + 1).pow(2));
    let far = Frost::columns_for(frost.radius) as f64 / f64::from((frost.radius * 2 + 1).pow(2));
    assert!(far > near * 0.9, "far water is visited {far} per column a pass against {near} near");
    // ...and a reach nobody asked for is not paid for.
    frost.reach_view(1);
    assert_eq!(frost.radius, FROST_RADIUS);
    // A column's line is fixed by where it is, and small.
    assert_eq!(column_jitter(12, -40), column_jitter(12, -40));
    let spread: Vec<f32> = (0..200).map(|i| column_jitter(i, i * 7)).collect();
    assert!(spread.iter().all(|j| j.abs() <= COLUMN_JITTER));
    assert!(spread.iter().any(|&j| j > 0.0) && spread.iter().any(|&j| j < 0.0), "every column's line moved the same way");
}

#[test]
fn ice_under_a_roof_survives_the_summer_and_ice_under_leaves_is_weather() {
    let warmth = primitive_shared::worldgen::CLIMATE_FREEZING + 0.10;
    let world = floored();
    // A block of ice on the ground with a plank of stone over it.
    world.put(0, 1, 0, BLOCK_ICE);
    world.put(0, 2, 0, BLOCK_STONE);
    // ...and one under tall grass, which the sky reaches through.
    world.put(3, 1, 0, BLOCK_ICE);
    world.put(3, 2, 0, BLOCK_TALL_GRASS);
    let mut frost = Frost::seeded(13);
    // Three seasons of passes: a lone column is offered a pass about nine
    // times a season, and a block of ice thaws an eighth a visit -- eight
    // visits, which a single season gives only about two times in three
    // (a pond's cells have eight neighbours to be visited by, and a lone one
    // has none).
    for _ in 0..SEASON * 3 {
        frost.pass(&world, &[(0, 1, 0)], midsummer(), |_, _, _| warmth, |_| Some(45.0));
    }
    assert_eq!(world.get(0, 1, 0), BLOCK_ICE, "a roofed store melted");
    assert_eq!(
        fluid::depth(world.get(3, 1, 0)),
        fluid::SOURCE_DEPTH,
        "ice under grass did not thaw: {}",
        world.get(3, 1, 0)
    );
}

/// A film of water an eighth deep is not a surface: a lid on one would
/// be ice a player falls through into the mud under it. Only a cell
/// full to the brim freezes.
#[test]
fn a_puddle_an_eighth_deep_grows_no_ice() {
    let world = floored();
    world.put(0, 1, 0, flowing(1));
    world.put(2, 1, 0, BLOCK_WATER);
    // ...with a bank beside it, which is what ice starts from.
    world.put(3, 1, 0, BLOCK_STONE);
    let mut frost = Frost::seeded(17);
    for _ in 0..SEASON {
        frost.pass(
            &world,
            &[(0, 1, 0)],
            midwinter(),
            |_, _, _| primitive_shared::worldgen::CLIMATE_FREEZING + 0.10,
            |_| Some(45.0),
        );
    }
    assert_eq!(world.get(0, 1, 0), flowing(1), "a film of water grew a lid");
    assert!(ice::eighths(world.get(2, 1, 0)).is_some(), "the full cell beside it did not freeze: {}", world.get(2, 1, 0));
}

/// Unloaded terrain is left alone, on the rule every mechanic in this
/// file keeps: where it cannot see, it does nothing.
#[test]
fn the_frost_leaves_a_chunk_that_has_not_arrived_alone() {
    let world = a_pool();
    for x in -4..=4 {
        for z in -4..=4 {
            world.missing_cell(x, 1, z);
        }
    }
    let mut frost = Frost::seeded(19);
    let changed = weather_on(
        &mut frost,
        &world,
        primitive_shared::worldgen::CLIMATE_FREEZING + 0.10,
        midwinter(),
        SEASON / 10,
    );
    assert_eq!(changed, 0, "the frost worked on terrain nobody had loaded");
}

/// The clock, which is what keeps a pass off thirty-nine ticks in
/// forty. `Rainfall::due`'s property, asked of the frost because the
/// frost has no sky to be switched off by.
#[test]
fn a_frost_pass_is_due_on_its_own_interval_and_not_every_tick() {
    let mut frost = Frost::seeded(23);
    let mut due = 0;
    for _ in 0..(20 * 10) {
        due += usize::from(frost.due(TICK));
    }
    // Ten seconds at a one-second interval. Nine or ten rather than
    // exactly ten: the remainder is carried rather than dropped, so the
    // last pass can land a tick either side of the boundary.
    assert!((9..=10).contains(&due), "ten seconds gave {due} passes at a one-second interval");
}

/// A source, and the thin end of a spill, spelled out so the
/// fixtures read as what they mean.
fn flowing(depth: u8) -> BlockId {
    fluid::with_depth(depth)
}

/// Ticks until the water stops moving, or until `limit` runs out.
fn settle(sim: &mut Water, world: &TestWorld, limit: usize) -> Vec<BlockChange> {
    let mut all = Vec::new();
    for _ in 0..limit {
        if sim.pending() == 0 {
            break;
        }
        all.extend(sim.step(world, TICK, 4096));
    }
    all
}

/// How far the fixtures reach. Comfortably further than the water in
/// any of them can spread, so a test that says "it all ended up
/// somewhere" has looked everywhere it could have gone.
const REACH: i32 = 16;

/// A floor of stone at y = 0 across the whole area a test uses.
fn floored() -> TestWorld {
    let world = TestWorld::default();
    for x in -REACH..=REACH {
        for z in -REACH..=REACH {
            world.put(x, 0, z, BLOCK_STONE);
        }
    }
    world
}

/// Every eighth of water in the world, wherever it is.
fn total_water(world: &TestWorld) -> u32 {
    let mut total = 0;
    for x in -REACH..=REACH {
        for z in -REACH..=REACH {
            for y in 0..12 {
                total += fluid::depth(world.get(x, y, z)) as u32;
            }
        }
    }
    total
}

/// Pours full cells into a box and tells the simulation about them.
///
/// **The fixture the finite model needs and the old one did not.**
/// A single cell used to be an endless spring, so a test that wanted
/// a supply wrote one cell and got a river. Now a cell is eight
/// eighths -- a cupful -- and a test about what a *stream* does has
/// to pour a stream. That is how the world does it too: what feeds a
/// river is the rest of the river.
fn pour(sim: &mut Water, world: &TestWorld, xs: [i32; 2], y: i32, zs: [i32; 2]) {
    for x in xs[0]..=xs[1] {
        for z in zs[0]..=zs[1] {
            world.put(x, y, z, BLOCK_WATER);
            sim.on_block_changed(x, y, z);
        }
    }
}

/// Every pair of neighbours in a settled body differs by at most one
/// eighth, which is as level as whole units can be.
fn is_level(world: &TestWorld, y: i32, reach: i32) {
    for x in -reach..=reach {
        for z in -reach..=reach {
            let here = fluid::depth(world.get(x, y, z));
            for (dx, dz) in SIDES {
                let side = fluid::depth(world.get(x + dx, y, z + dz));
                assert!(
                    here <= side + 1,
                    "({x}, {z}) is {here} deep beside {side} and stopped anyway",
                );
            }
        }
    }
}

#[test]
fn a_cupful_of_water_spreads_out_and_is_still_a_cupful() {
    // **The number the whole model is built around, and it is no
    // longer seven.** The old rule spent an eighth of depth per
    // block of travel, so one source made a diamond seven blocks
    // across -- out of nothing, and for ever. Here a cell holds
    // eight eighths and that is all there is: it spreads until it
    // is level, and then it stops, and the sum is what was poured.
    //
    // What replaces "seven blocks" as the number a player can hold
    // in their head is "as much as you poured".
    let world = floored();
    world.put(0, 1, 0, BLOCK_WATER);
    let before = total_water(&world);

    let mut sim = Water::new();
    sim.on_block_changed(0, 1, 0);
    settle(&mut sim, &world, 4_000);

    assert_eq!(
        total_water(&world),
        before,
        "the puddle is not the water that made it"
    );
    let wet = (-8..=8i32)
        .flat_map(|x| (-8..=8i32).map(move |z| (x, z)))
        .filter(|(x, z)| fluid::depth(world.get(*x, 1, *z)) > 0)
        .count();
    assert!(wet > 1, "the water never left the cell it was poured into");
    is_level(&world, 1, 9);
    assert_eq!(sim.pending(), 0, "the queue never drained");
}

#[test]
fn water_fills_the_bite_a_digger_opened_and_takes_the_rest_of_the_block() {
    // **The player asked for water to flow into the space a dig
    // opens.** A cell cannot hold three quarters of a stone block and
    // the water standing in the quarter that is gone -- one cell is one
    // id -- so what a bite means to a lake is that the block has
    // stopped being watertight. The remainder is washed out and the
    // water takes the cell.
    //
    // And a *whole* block beside the same pool holds it back exactly as
    // it always did, which is the half of this that says nothing a
    // player built leaks.
    use primitive_shared::dig;
    let world = floored();
    let bitten = dig::next_bite(BLOCK_STONE, dig::Side::PosX).unwrap();
    world.put(1, 1, 0, bitten);
    world.put(-1, 1, 0, BLOCK_STONE);
    world.put(0, 1, 0, BLOCK_WATER);

    let mut sim = Water::new();
    sim.on_block_changed(0, 1, 0);
    settle(&mut sim, &world, 4_000);

    assert_eq!(
        world.get(-1, 1, 0),
        BLOCK_STONE,
        "a whole block beside the pool was washed away"
    );
    assert!(
        !dig::is_dug(world.get(1, 1, 0)),
        "the bitten block held the water out: {:#x}",
        world.get(1, 1, 0)
    );
    assert!(
        fluid::depth(world.get(1, 1, 0)) > 0,
        "the water never reached the cell the bite opened"
    );
}

#[test]
fn water_runs_over_a_turf_lip_and_leaves_it_where_it_was() {
    // The generator's lip on a slope (`dig::is_turf_lip`) is a bite by
    // shape and turf by kind, and the roots are what decide it: a pool
    // beside one and a spill falling onto one leave it standing, where a
    // cut bite in the same places is washed out (above).
    use primitive_shared::dig;
    use primitive_shared::types::BLOCK_GRASS;
    let world = floored();
    let lip = dig::lowered(BLOCK_GRASS, 2);
    world.put(1, 1, 0, lip);
    world.put(0, 1, 1, lip);
    world.put(0, 0, 0, lip);
    world.put(0, 1, 0, BLOCK_WATER);

    let mut sim = Water::new();
    sim.on_block_changed(0, 1, 0);
    settle(&mut sim, &world, 4_000);

    // The lip the water stood on loses its grass (`garden::drowned`) and
    // keeps its roots and its height: the same lip, mown.
    for cell in [(1, 1, 0), (0, 1, 1), (0, 0, 0)] {
        let after = world.get(cell.0, cell.1, cell.2);
        assert_eq!(primitive_shared::garden::regrown(after), lip, "the water washed out the lip at {cell:?}");
    }
    assert!(primitive_shared::garden::is_mown(world.get(0, 0, 0)), "the lip under the pool still grows its blades");
}

#[test]
fn a_heap_beside_still_water_holds_and_nothing_is_carried() {
    // A trench by a pond, filled with handfuls: the heap nearest the
    // water used to be taken the moment it was laid, and the pond ran
    // into the trench behind it.
    //
    // **The trench behind the heap is shut now, and that is the decision
    // written down, not a fixture made easier.** A heap holds water over
    // its top (`held::floor`): a handful is a quarter of a block, and a
    // pond a whole block deep with an open floor behind it goes *over* it
    // -- which is running water, and running water carries a heap off
    // (`a_heap_in_running_water_is_carried_off_downstream_as_what_it_was`).
    // This test was written while a heap was a wall to the water, when a
    // handful a quarter high held back a full pond; the house rule picks
    // the real answer. What it is about stays: water *standing* beside a
    // heap -- and now over it, in its own cell -- carries nothing.
    use primitive_shared::dig;
    use primitive_shared::types::BLOCK_DIRT;
    let world = floored();
    let heap = dig::heaped(BLOCK_DIRT);
    for (x, z) in [(-1, 0), (0, 1), (0, -1), (2, 0), (1, 1), (1, -1)] {
        world.put(x, 1, z, BLOCK_STONE);
    }
    world.put(0, 1, 0, BLOCK_WATER);
    world.put(1, 1, 0, heap);

    let mut sim = Water::new();
    sim.on_block_changed(1, 1, 0);
    sim.on_block_changed(0, 1, 0);
    settle(&mut sim, &world, 4_000);

    assert_eq!(world.get(1, 1, 0), heap, "still water washed out the heap beside it");
    assert!(sim.take_carried().is_empty(), "still water carried something off");
    assert!(world.held_at(1, 1, 0) > 0, "the pond stands level with the heap's top and none of it is over the heap");
}

#[test]
fn a_heap_in_running_water_is_carried_off_downstream_as_what_it_was() {
    use primitive_shared::dig;
    use primitive_shared::types::BLOCK_DIRT;
    let world = floored();
    // A channel along +x, walled, with a pond at its head.
    for x in -1..=10 {
        world.put(x, 1, 1, BLOCK_STONE);
        world.put(x, 1, -1, BLOCK_STONE);
    }
    world.put(-1, 1, 0, BLOCK_STONE);
    world.put(0, 1, 0, BLOCK_WATER);
    world.put(1, 1, 0, BLOCK_WATER);
    let heap = dig::heaped(BLOCK_DIRT);
    world.put(3, 1, 0, heap);

    let mut sim = Water::new();
    sim.on_block_changed(1, 1, 0);
    settle(&mut sim, &world, 4_000);

    assert!(!dig::is_dug(world.get(3, 1, 0)), "the stream ran round a heap in its bed");
    let carried = sim.take_carried();
    assert_eq!(carried.len(), 1, "the heap went, and not downstream: {carried:?}");
    assert_eq!((carried[0].at, carried[0].block), ((3, 1, 0), heap));
    assert!(carried[0].velocity.0 > 0.0, "carried upstream: {:?}", carried[0].velocity);
    assert!(sim.take_carried().is_empty(), "one heap was carried twice");
}

#[test]
fn water_over_snow_on_a_turf_lip_leaves_the_lip_where_it_was() {
    // Snow on a lip lies in the cell over it (`types::rest_drop`), where
    // the water runs; the lip under the snow is the same turf the water
    // ran over bare, and the roots still hold it.
    use primitive_shared::dig;
    use primitive_shared::types::{BLOCK_GRASS, BLOCK_SNOW_COVER};
    let world = floored();
    let lip = dig::lowered(BLOCK_GRASS, 1);
    for x in 1..=3 {
        world.put(x, 1, 0, lip);
        world.put(x, 2, 0, BLOCK_SNOW_COVER);
    }
    world.put(0, 2, 0, BLOCK_WATER);

    let mut sim = Water::new();
    sim.on_block_changed(0, 2, 0);
    settle(&mut sim, &world, 4_000);

    // The same lip, mown (`garden::drowned`): the water runs into the lip's
    // own cell over its top now (`held::floor`), where its blades are, as in
    // `water_runs_over_a_turf_lip_and_leaves_it_where_it_was`.
    for x in 1..=3 {
        assert_eq!(primitive_shared::garden::regrown(world.get(x, 1, 0)), lip, "the water washed out the snowy lip at x {x}");
    }
}

#[test]
fn a_pool_is_used_up_by_what_runs_out_of_it() {
    // **The half of Minecraft's model this one refuses, and the
    // whole reason it was rewritten.** There a source is endless:
    // a pond cannot be drained, and a channel cut from a lake runs
    // for ever out of nothing. It is a rule a player holds in their
    // head after seeing it once, and what it costs is conservation.
    //
    // Here a full cell is full, not eternal. Let it spread and it is
    // no longer full, because the water is somewhere else -- and
    // that "somewhere else" is the whole of it.
    let world = floored();
    world.put(0, 1, 0, BLOCK_WATER);
    let before = total_water(&world);

    let mut sim = Water::new();
    sim.on_block_changed(0, 1, 0);
    settle(&mut sim, &world, 4_000);

    assert!(
        fluid::depth(world.get(0, 1, 0)) < fluid::SOURCE_DEPTH,
        "the cell stayed full while water ran out of it, which is water from nothing",
    );
    assert_eq!(total_water(&world), before, "and none of it went missing either");
}

#[test]
fn water_falls_before_it_spreads() {
    // The one rule, through the world rather than through the pure
    // functions: water that reaches a hole goes down it and does not
    // carry on past it, and what falls is a curtain rather than a
    // cone.
    //
    // A shelf with a slot right across it -- a hole one block wide
    // is walked *round* rather than over, which is right and is a
    // different test -- and a pool standing on the shelf a couple of
    // blocks back from the slot.
    let world = floored();
    for x in -3..=3 {
        for z in -3..=3 {
            world.put(x, 5, z, BLOCK_STONE);
        }
    }
    for z in -3..=3 {
        world.put(2, 5, z, BLOCK_AIR);
    }

    let mut sim = Water::new();
    pour(&mut sim, &world, [-1, 0], 6, [-1, 1]);
    let before = total_water(&world);
    settle(&mut sim, &world, 4_000);

    assert_eq!(total_water(&world), before, "the shelf ate some of it");
    assert!(
        fluid::depth(world.get(2, 1, 0)) > 0,
        "it never reached the floor"
    );
    // Nothing stands over a hole: the cells above the slot spend
    // themselves downward before they spread, so the far half of the
    // shelf stays dry.
    assert_eq!(
        fluid::depth(world.get(2, 6, 0)),
        0,
        "water puddled at the lip of the fall"
    );
    assert_eq!(
        fluid::depth(world.get(3, 6, 0)),
        0,
        "it walked straight over the slot"
    );
    // ...and what falls is a curtain one block thick.
    for y in 2..=4 {
        for x in [1, 3] {
            assert_eq!(
                fluid::depth(world.get(x, y, 0)),
                0,
                "the falling water wet the air beside it at ({x}, {y})"
            );
        }
    }
}

#[test]
fn water_does_not_get_tired_on_the_way_down() {
    // **However far it falls, all of it arrives.** The old model
    // measured a spill in blocks of reach and had to be told
    // separately that a fall costs none of them. Here the statement
    // is simpler and stronger, because an amount is the thing being
    // tracked: what leaves the top is what lands, from two storeys
    // or from nine.
    let mut landed = Vec::new();
    for height in [2i32, 9] {
        // A stone chimney, open at the bottom: the water can only go
        // down, so what reaches the floor is a fall and nothing else.
        let world = floored();
        for y in 2..=height {
            for (dx, dz) in SIDES {
                world.put(dx, y, dz, BLOCK_STONE);
            }
        }

        let mut sim = Water::new();
        pour(&mut sim, &world, [0, 0], height, [0, 0]);
        let before = total_water(&world);
        settle(&mut sim, &world, 8_000);

        assert_eq!(
            total_water(&world),
            before,
            "a fall from {height} lost water on the way"
        );
        assert!(
            fluid::depth(world.get(0, 1, 0)) > 0,
            "a fall from {height} never reached the floor"
        );
        landed.push(total_water(&world));
    }
    assert_eq!(
        landed[0], landed[1],
        "the height of the fall changed how much water there was"
    );
}

#[test]
fn taking_the_water_away_takes_away_only_the_water_you_took() {
    // **The old model's cleanest property, and the one that had to
    // go.** There, water was a function of its sources, so removing
    // the source removed the spill: every cell in turn recomputed to
    // nothing. It is a lovely rule, and it is exactly why a lake
    // could not be drained -- the same arithmetic that tidies a
    // spill away refills one.
    //
    // Here water that has left is gone from where it was and present
    // where it went, so breaking the cell it came from costs that
    // cell's worth and not a drop more. What is on the floor stays
    // on the floor.
    let world = floored();
    world.put(0, 1, 0, BLOCK_WATER);
    let mut sim = Water::new();
    sim.on_block_changed(0, 1, 0);
    settle(&mut sim, &world, 4_000);

    let spread = total_water(&world);
    let took = fluid::depth(world.get(0, 1, 0)) as u32;
    assert!(spread > 0, "there was no spill to take from");

    world.put(0, 1, 0, BLOCK_AIR);
    sim.on_block_changed(0, 1, 0);
    settle(&mut sim, &world, 4_000);

    assert_eq!(
        total_water(&world),
        spread - took,
        "breaking one cell took more than that cell held"
    );
    assert_eq!(sim.pending(), 0, "the queue never drained");
}

#[test]
fn digging_the_floor_out_from_under_a_stream_empties_it_down_the_hole() {
    // **The one entry in `wake` that only a block edit can reach**,
    // and therefore the one that is easy to leave out and hard to
    // notice missing. A cell stops holding water up when the floor
    // under *it* is taken away -- so the cells that have to be
    // re-examined are the ones beside the cell *above* the block
    // that went, and nothing water does by itself can ever put them
    // on the queue.
    //
    // Left out, this is a stream running placidly over a hole it is
    // visibly standing on, until something else nearby is disturbed.
    let world = floored();
    for x in -2..=10 {
        for z in -2..=2 {
            world.put(x, -1, z, BLOCK_STONE);
        }
    }
    for x in -1..=9i32 {
        for z in [-1, 1] {
            world.put(x, 1, z, BLOCK_STONE);
        }
    }
    world.put(-1, 1, 0, BLOCK_STONE);
    world.put(9, 1, 0, BLOCK_STONE);

    let mut sim = Water::new();
    pour(&mut sim, &world, [0, 3], 1, [0, 0]);
    let before = total_water(&world);
    settle(&mut sim, &world, 4_000);
    let along: u32 = (0..=8)
        .map(|x| fluid::depth(world.get(x, 1, 0)) as u32)
        .sum();
    assert!(along > 24, "the channel never filled: it holds {along}");

    world.put(4, 0, 0, BLOCK_AIR);
    sim.on_block_changed(4, 0, 0);
    settle(&mut sim, &world, 4_000);

    assert_eq!(
        fluid::depth(world.get(4, 0, 0)),
        fluid::SOURCE_DEPTH,
        "nothing went down the hole"
    );
    let left: u32 = (0..=8)
        .map(|x| fluid::depth(world.get(x, 1, 0)) as u32)
        .sum();
    assert_eq!(
        left,
        along - fluid::SOURCE_DEPTH as u32,
        "the stream ran on over the hole without noticing it"
    );
    assert_eq!(total_water(&world), before, "the hole ate water rather than held it");
}

#[test]
fn water_never_climbs() {
    // A source in a pit wets the pit and not the rim. Nothing reads
    // downward for water, which is why `wake` does not queue the
    // cell above the one that changed.
    let world = floored();
    for x in -2i32..=2 {
        for z in -2i32..=2 {
            if x.abs() == 2 || z.abs() == 2 {
                for y in 1..=3 {
                    world.put(x, y, z, BLOCK_STONE);
                }
            }
        }
    }
    world.put(0, 1, 0, BLOCK_WATER);

    let mut sim = Water::new();
    sim.on_block_changed(0, 1, 0);
    settle(&mut sim, &world, 4_000);

    for x in -1..=1 {
        for z in -1..=1 {
            assert_eq!(
                fluid::depth(world.get(x, 2, z)),
                0,
                "water stood a storey above its source at ({x}, {z})"
            );
        }
    }
}

#[test]
fn a_hole_dug_in_a_lake_bed_fills_from_the_lake_and_the_lake_pays_for_it() {
    // **The complaint this model exists to answer, the other way
    // round from the last one.** A hole dug under a lake fills --
    // and the water that fills it comes out of the lake, because
    // there is nowhere else for water to come from any more. Under
    // the old rule the hole filled from a field of eternal sources
    // and the lake was untouched, which is the same arithmetic that
    // made a pond impossible to drain.
    //
    // A lake this size does not visibly care: three cells' worth out
    // of a hundred and twenty-one is a level nobody can see move.
    // That is the point -- conservation costs the look of a lake
    // nothing, and buys the draining of one.
    let world = floored();
    const EDGE: i32 = 6;
    // A floor under the bed as well as the bed: what goes down the
    // hole has to land somewhere the sum can still see it.
    for x in -EDGE..=EDGE {
        for z in -EDGE..=EDGE {
            world.put(x, -1, z, BLOCK_STONE);
        }
    }
    for x in -EDGE..=EDGE {
        for z in -EDGE..=EDGE {
            let wall = x.abs() == EDGE || z.abs() == EDGE;
            for y in 1..=3 {
                world.put(x, y, z, if wall { BLOCK_STONE } else { BLOCK_WATER });
            }
        }
    }
    let before = total_water(&world);

    let mut sim = Water::new();
    for x in 2..=4 {
        world.put(x, 0, 0, BLOCK_AIR);
        sim.on_block_changed(x, 0, 0);
    }
    settle(&mut sim, &world, 20_000);

    for x in 2..=4 {
        assert!(
            fluid::depth(world.get(x, 0, 0)) > 0,
            "the hole at {x} never filled"
        );
    }
    assert_eq!(
        total_water(&world),
        before,
        "the hole filled with water that did not come from the lake"
    );
    // ...and the lake is still a lake: nothing has drained out of
    // it, only down into the bed it stands on.
    let mut dry = 0;
    for x in -EDGE + 1..EDGE {
        for z in -EDGE + 1..EDGE {
            if fluid::depth(world.get(x, 1, z)) == 0 {
                dry += 1;
            }
        }
    }
    assert_eq!(dry, 0, "{dry} cells of the lake bed came out dry");
}

#[test]
fn a_flat_lake_never_moves_and_never_reports_a_change() {
    // Still water is free. Every cell of a sea is a source, a source
    // computes to itself, and a cell that computes to itself writes
    // nothing and wakes nobody -- so an undisturbed ocean costs no
    // packets, no remeshes and no rows in the edit overlay.
    let world = floored();
    for x in -3i32..=3 {
        for z in -3i32..=3 {
            let wall = x.abs() == 3 || z.abs() == 3;
            world.put(x, 1, z, if wall { BLOCK_STONE } else { BLOCK_WATER });
        }
    }

    let mut sim = Water::new();
    for x in -2..=2 {
        for z in -2..=2 {
            sim.on_block_changed(x, 1, z);
        }
    }
    let changes = settle(&mut sim, &world, 2_000);

    assert!(changes.is_empty(), "a flat lake moved {} times", changes.len());
}

#[test]
fn nothing_is_written_to_the_world_once_the_water_has_settled() {
    // **The autosave bug, as a property.** Every write goes into the
    // world's edit overlay, so a simulation that keeps writing after
    // it has stopped changing anything makes the autosave rewrite
    // `edits.bin` every interval over a map nobody is touching. It
    // has happened three times, always as two cells trading the same
    // eighth; there is nothing left to trade now, and this is the
    // test that says so.
    let world = floored();
    world.put(0, 1, 0, BLOCK_WATER);
    world.put(4, 0, 0, BLOCK_AIR); // a hole, so there is a fall in it too
    let mut sim = Water::new();
    sim.on_block_changed(0, 1, 0);
    sim.on_block_changed(4, 0, 0);
    settle(&mut sim, &world, 8_000);
    assert_eq!(sim.pending(), 0, "it never came to rest");

    // Now offer it every cell it could possibly care about, and it
    // must decline all of them.
    let counted = Counted::new(&world);
    for x in -9..=9 {
        for z in -9..=9 {
            for y in 0..4 {
                sim.push((x, y, z));
            }
        }
    }
    let mut changes = Vec::new();
    for _ in 0..4_000 {
        changes.extend(sim.step(&counted, TICK, 4096));
        if sim.pending() == 0 {
            break;
        }
    }
    assert_eq!(sim.pending(), 0, "a full sweep did not drain");
    assert_eq!(counted.writes.get(), 0, "settled water wrote to the world");
    assert!(changes.is_empty(), "settled water broadcast a change");
}

#[test]
fn a_waterfall_leaves_nothing_hanging_in_the_air_behind_it() {
    // **What the old model had to be told and this one cannot get
    // wrong.** There, the cells of a fall were recomputed from their
    // neighbours every pass, and two of them disagreeing by an
    // eighth was a column that flickered between depths for ever --
    // a shimmer on screen, a packet per client per tick, and an
    // autosave rewriting the world at every interval.
    //
    // Here water in the air has somewhere to be and goes there. When
    // it has all come down, the column is empty, the sum is what was
    // poured, and nothing writes anything again.
    let world = floored();
    let mut sim = Water::new();
    pour(&mut sim, &world, [0, 0], 8, [0, 0]);
    let before = total_water(&world);
    settle(&mut sim, &world, 4_000);

    assert_eq!(total_water(&world), before, "the fall lost water");
    for y in 2..=8 {
        assert_eq!(
            fluid::depth(world.get(0, y, 0)),
            0,
            "water was left standing in the air at y = {y}"
        );
    }
    assert!(
        fluid::depth(world.get(0, 1, 0)) > 0,
        "it never landed at all"
    );
    // ...and it is finished, not merely quiet for a moment.
    assert_eq!(sim.pending(), 0, "the queue never drained");
    let after = settle(&mut sim, &world, 200);
    assert!(after.is_empty(), "the settled fall was still writing: {after:?}");
}

/// A lake on a shelf with a notch cut through its lip, falling eight
/// blocks into a walled lowland -- `water_repro::what_running_water_looks_like`
/// at a size the tests can afford, and the fixture the ladder of slabs
/// was photographed on.
///
/// The shelf is stone over x in -12..=-1 to y = 8; the lake stands two
/// deep (y = 7, 8) over x in -10..=-3, z in -3..=3; the notch is
/// x in -2..=-1 at z = 0; the fall is the column x = 0, z = 0; the
/// lowland round its foot is walled three high so every eighth stays
/// where `total_water` counts it. Returns the notch cells, so a test
/// can close it again.
fn a_lake_cut_over_a_cliff(sim: &mut Water) -> (TestWorld, Vec<Cell>) {
    let world = floored();
    for x in -12..=-1 {
        for z in -6..=6 {
            for y in 1..=8 {
                let lake = (-10..=-3).contains(&x) && (-3..=3).contains(&z) && y >= 7;
                world.put(x, y, z, if lake { BLOCK_WATER } else { BLOCK_STONE });
            }
        }
    }
    for x in 0..=12 {
        for z in -7i32..=7 {
            if x == 12 || z.abs() == 7 {
                for y in 1..=3 {
                    world.put(x, y, z, BLOCK_STONE);
                }
            }
        }
    }
    let mut notch = Vec::new();
    for x in -2..=-1 {
        for y in 7..=8 {
            world.put(x, y, 0, BLOCK_AIR);
            sim.on_block_changed(x, y, 0);
            notch.push((x, y, 0));
        }
    }
    (world, notch)
}

/// The cells of the fall's column, from the lowland floor up to the
/// lip, that are dry with water both somewhere above them and
/// somewhere below them. Each one is a gap a player sees as air
/// between two slabs.
fn gaps_in_the_fall(world: &TestWorld) -> Vec<i32> {
    let wet: Vec<bool> = (1..=8).map(|y| fluid::depth(world.get(0, y, 0)) > 0).collect();
    (0..wet.len())
        .filter(|&i| !wet[i] && wet[..i].iter().any(|w| *w) && wet[i + 1..].iter().any(|w| *w))
        .map(|i| i as i32 + 1)
        .collect()
}

#[test]
fn a_fall_from_a_cut_lake_is_one_unbroken_column_while_it_runs() {
    // **The ladder of slabs.** A lake cut through its lip used to fall
    // as drops in every other cell -- `w3, air, w3, air` -- because the
    // lip handed its water to the cell below one step and heard that
    // the cell had room again only the step after. Every depth is drawn
    // at its own height, so that data was a stack of thin plates
    // hanging in the air with nothing between them, and the player
    // called the water broken. See `fluid::fall_keeping`.
    let mut sim = Water::new();
    let (world, _) = a_lake_cut_over_a_cliff(&mut sim);
    let before = total_water(&world);
    let counted = Counted::new(&world);
    let (mut running, mut steps, mut broken) = (0, 0, Vec::new());
    while sim.pending() > 0 && steps < 4_000 {
        sim.step(&counted, 1.0, 4096);
        steps += 1;
        assert_eq!(total_water(&world), before, "step {steps} made or lost water");
        let gaps = gaps_in_the_fall(&world);
        if !gaps.is_empty() {
            broken.push((steps, gaps));
        }
        if (2..=6).all(|y| fluid::depth(world.get(0, y, 0)) > 0) {
            running += 1;
        }
    }
    println!(
        "FALL: steps={steps} reads={} writes={} whole={running} broken={}",
        counted.reads.get(),
        counted.writes.get(),
        broken.len()
    );
    assert_eq!(sim.pending(), 0, "the cut lake never came to rest");
    assert!(broken.is_empty(), "the fall had air in it: (step, heights) {:?}", &broken[..broken.len().min(8)]);
    // ...and it did run: a column that is never there is never broken.
    assert!(running >= 20, "the fall was a whole column for only {running} steps");
}

#[test]
fn a_fall_whose_lake_is_walled_off_again_runs_down_and_is_gone() {
    // The other half of keeping a film in a falling cell: it is kept
    // *while something is feeding it*, and not a step longer. Close the
    // notch and the column has to empty itself into the lowland --
    // a fall left standing in the air over a lake that no longer feeds
    // it is the bug this rule would be if "fed" were read loosely.
    let mut sim = Water::new();
    let (world, notch) = a_lake_cut_over_a_cliff(&mut sim);
    for _ in 0..40 {
        sim.step(&world, 1.0, 4096);
    }
    assert!(
        (2..=6).all(|y| fluid::depth(world.get(0, y, 0)) > 0),
        "the fall was not running when the notch was closed"
    );
    for &(x, y, z) in &notch {
        world.put(x, y, z, BLOCK_STONE);
        sim.on_block_changed(x, y, z);
    }
    // Counted after the stone went in: what stood in the notch was
    // replaced along with the air, and that is the player's doing.
    let before = total_water(&world);
    for _ in 0..4_000 {
        if sim.pending() == 0 {
            break;
        }
        sim.step(&world, 1.0, 4096);
    }
    assert_eq!(sim.pending(), 0, "the closed fall never came to rest");
    assert_eq!(total_water(&world), before, "closing the notch made or lost water");
    for x in 0..=11 {
        for z in -6..=6 {
            for y in 2..=9 {
                assert_eq!(
                    fluid::depth(world.get(x, y, z)),
                    0,
                    "water still stands in the air at ({x}, {y}, {z}) after the notch was closed"
                );
            }
        }
    }
}

#[test]
fn water_does_not_flow_into_solid_ground_or_unloaded_chunks() {
    let world = floored();
    world.put(1, 1, 0, BLOCK_STONE);
    world.missing_cell(-1, 1, 0);
    world.put(0, 1, 0, BLOCK_WATER);

    let mut sim = Water::new();
    sim.on_block_changed(0, 1, 0);
    settle(&mut sim, &world, 2_000);

    assert_eq!(world.get(1, 1, 0), BLOCK_STONE, "it went through the wall");
    assert_eq!(
        fluid::depth(world.get(-1, 1, 0)),
        0,
        "it flowed into a chunk nobody has generated"
    );
}

#[test]
fn water_stopped_by_an_unloaded_chunk_starts_again_when_the_chunk_arrives() {
    // **The gap this file used to carry as a known bug**, in its own
    // words: "a flood that reaches the edge of what the server has
    // cached dams itself against it, comes to rest, is dropped from
    // the queue -- and stays dammed for ever". What a player saw was
    // a wall of water along a straight line they could not account
    // for.
    //
    // Closing it is cheap: a cell that saw an unloaded neighbour
    // goes on a slow list, and a retry is nothing more than offering
    // it and its visible neighbours to the ordinary queue again. See
    // `Water::stalled`.
    let world = floored();
    // A channel, so "how far did it get" is one number.
    for x in -4..=7i32 {
        for z in [-1, 1] {
            world.put(x, 1, z, BLOCK_STONE);
        }
    }
    world.put(-4, 1, 0, BLOCK_STONE);
    world.put(7, 1, 0, BLOCK_STONE);
    for x in 1..=6 {
        world.missing_cell(x, 1, 0);
    }

    let mut sim = Water::new();
    pour(&mut sim, &world, [-3, 0], 1, [0, 0]);
    settle(&mut sim, &world, 2_000);
    assert_eq!(
        fluid::depth(world.get(1, 1, 0)),
        0,
        "it flowed into terrain that did not exist yet"
    );
    assert!(!sim.stalled.is_empty(), "nothing noticed it was waiting");

    // The chunk lands.
    for x in 1..=6 {
        world.load_cell(x, 1, 0);
    }
    // Nobody tells the mechanic; it has to notice by itself, and it
    // is allowed to take a few seconds over it.
    for _ in 0..(RETRY_AFTER_STEPS as usize + 4) * 5 * 12 {
        sim.step(&world, TICK, 4096);
    }
    assert!(
        fluid::depth(world.get(3, 1, 0)) > 0,
        "the water never noticed the chunk had arrived"
    );
}

#[test]
fn a_flood_whose_ground_is_evicted_under_it_carries_on_when_it_comes_back() {
    // **The half of the unloaded-chunk case the retry list did not
    // cover, and the one a player is most likely to meet.** The test
    // above starts with the far chunk already missing, so the cell
    // that stops against it is *examined while loaded*, sees a
    // `None` beside it and puts itself on the slow list. That is the
    // shoreline case and it works.
    //
    // The other order does not. A flood is running with everything
    // loaded, so the cells in front of it are queued in the ordinary
    // way; then the player walks off and the server evicts the chunk
    // those cells are in. `flow_one` looks one of them up, gets
    // `None`, and drops it -- and nobody is left holding anything:
    // the last *loaded* cell was examined before the eviction, saw
    // four loaded neighbours, and was taken off the queue with a
    // clean conscience. Nothing re-examines it, so it never reaches
    // the slow list either. The flood stands still on a straight
    // line for ever, which is exactly the symptom the list was added
    // to remove.
    let world = floored();
    for x in -4..=12 {
        for z in [-1, 1] {
            world.put(x, 1, z, BLOCK_STONE);
        }
    }
    world.put(-4, 1, 0, BLOCK_STONE);

    let mut sim = Water::new();
    pour(&mut sim, &world, [-3, 0], 1, [0, 0]);
    let before = total_water(&world);
    // Far enough that the front is running and the cells beyond it
    // are queued; not far enough to have finished.
    for _ in 0..10 {
        sim.step(&world, TICK, 4096);
    }
    let front = (1..=10).filter(|x| fluid::depth(world.get(*x, 1, 0)) > 0).count();
    assert!(
        (1..8).contains(&front),
        "the fixture has to catch the flood mid-flow, and it was {front} blocks along"
    );

    // The chunk in front of it goes away, queued cells and all.
    for x in (front as i32 + 1)..=12 {
        for y in 0..=2 {
            for z in -1..=1 {
                world.missing_cell(x, y, z);
            }
        }
    }
    settle(&mut sim, &world, 2_000);

    // ...and comes back.
    for x in (front as i32 + 1)..=12 {
        for y in 0..=2 {
            for z in -1..=1 {
                world.load_cell(x, y, z);
            }
        }
    }
    for _ in 0..(RETRY_AFTER_STEPS as usize + 4) * 5 * 12 {
        sim.step(&world, TICK, 4096);
    }

    let reached = (1..=12).filter(|x| fluid::depth(world.get(*x, 1, 0)) > 0).count();
    assert!(
        reached > front,
        "the flood never finished: it is still {front} blocks along"
    );
    assert_eq!(total_water(&world), before, "the eviction lost water");
}

#[test]
fn a_border_that_never_loads_costs_what_it_was_measured_to_cost() {
    // **The price of remembering**, kept as a number so it cannot
    // creep. Every cell the front reached and could not read is on
    // the slow list now (see `flow_one`), and it stays there while
    // the chunk is away -- so a shore against terrain nobody ever
    // generates pays for that patience once every
    // `RETRY_AFTER_STEPS` flow steps, for ever.
    //
    // A waiting cell whose chunk is still away costs one read: the
    // retry looks it up, finds nothing, and puts it straight back.
    // The ones that *can* be read cost the ordinary update.
    // Measured on a thirty-cell front over sixty seconds of game
    // time -- twelve retry passes: 5,498 reads, ninety-two a
    // second, and no writes at all. The drying pass this whole
    // mechanism replaced cost more than that on a map with no
    // water on it.
    let world = floored();
    for x in 1..=10 {
        for z in -10..=10 {
            world.missing_cell(x, 1, z);
        }
    }
    world.put(0, 1, 0, BLOCK_WATER);

    let mut sim = Water::new();
    sim.on_block_changed(0, 1, 0);
    settle(&mut sim, &world, 2_000);
    assert!(!sim.stalled.is_empty(), "nothing noticed it was waiting");

    // Sixty seconds of game time with nothing to do.
    let counted = Counted::new(&world);
    for _ in 0..(60.0 / TICK) as usize {
        assert!(
            sim.step(&counted, TICK, 4096).is_empty(),
            "a border that never loaded wrote to the world"
        );
    }
    let per_second = counted.reads.get() as f64 / 60.0;
    println!(
        "STALLED: {} waiting, {} reads in 60 s ({per_second:.0}/s)",
        sim.stalled.len(),
        counted.reads.get()
    );
    assert_eq!(counted.writes.get(), 0, "it kept editing a world it cannot see");
    assert!(per_second <= 600.0, "{per_second:.0} reads a second while idle");
}

#[test]
fn water_washes_plants_away() {
    // Same list that decides what falling sand buries: a tuft of
    // grass does not hold back a flood.
    let world = floored();
    world.put(1, 1, 0, BLOCK_TALL_GRASS);
    world.put(0, 1, 0, BLOCK_WATER);

    let mut sim = Water::new();
    sim.on_block_changed(0, 1, 0);
    settle(&mut sim, &world, 2_000);

    assert_ne!(
        block_kind(world.get(1, 1, 0)),
        block_kind(BLOCK_TALL_GRASS),
        "the tuft held the water back"
    );
}

#[test]
fn a_drowned_snag_keeps_its_wood_and_its_water_while_the_pool_round_it_settles() {
    // **The other side of the tuft.** A snag's foot in a swamp pool is
    // water by its row (`types::BLOCK_DROWNED_BOUGH`), and on the list
    // water moves through it was the first cell a ripple wrote plain
    // water over -- the wood gone, and its eighths handed to the pool.
    // A pool walled in stone with the foot in the middle and one cell a
    // few eighths short, so the water has somewhere to move.
    use primitive_shared::types::{branch, drowned, is_liquid};
    let world = floored();
    for x in -2..=2i32 {
        for z in -2..=2i32 {
            let wall = x.abs() == 2 || z.abs() == 2;
            world.put(x, 1, z, if wall { BLOCK_STONE } else { BLOCK_WATER });
        }
    }
    let foot = drowned(branch(12));
    world.put(0, 1, 0, foot);
    world.put(1, 1, 1, primitive_shared::fluid::with_depth(3));
    let before = total_water(&world);

    let mut sim = Water::new();
    for x in -1..=1 {
        for z in -1..=1 {
            sim.on_block_changed(x, 1, z);
        }
    }
    settle(&mut sim, &world, 2_000);

    assert_eq!(world.get(0, 1, 0), foot, "the pool wrote over the snag standing in it");
    assert_eq!(total_water(&world), before, "water went into or out of the snag");
    for x in -1..=1 {
        for z in -1..=1 {
            assert!(is_liquid(world.get(x, 1, z)), "the pool round the snag has a hole at {x},{z}");
        }
    }
}

#[test]
fn it_runs_slower_than_the_tick_that_drives_it() {
    let world = floored();
    world.put(0, 1, 0, BLOCK_WATER);
    let mut sim = Water::new();
    sim.on_block_changed(0, 1, 0);

    // **Stated in terms of the interval rather than in ticks.** The
    // point is that water runs on a clock of its own and not on the
    // tick that drives it -- so the test has to say that, and not
    // "four ticks", which was true only while `FLOW_INTERVAL` was a
    // quarter of a second and went red the day it became 0.15.
    // Strictly *under*: the step fires on the tick that reaches the
    // interval, so the last quiet tick is the one before it.
    let ticks_under = (FLOW_INTERVAL / TICK).ceil() as usize - 1;
    assert!(ticks_under >= 2, "the interval is now within a tick of the tick");
    for tick in 0..ticks_under {
        assert!(
            sim.step(&world, TICK, 512).is_empty(),
            "it stepped at tick {tick}, before its own interval was up"
        );
    }
    assert!(!sim.step(&world, TICK, 512).is_empty(), "it never stepped");
}

#[test]
fn the_queue_dedupes_and_stays_bounded() {
    let mut sim = Water::new();
    for _ in 0..50 {
        sim.on_block_changed(0, 5, 0);
    }
    assert_eq!(
        sim.pending(),
        11,
        "the same cell was queued once per notification"
    );

    for i in 0..(MAX_QUEUE as i32 + 5_000) {
        sim.on_block_changed(i, 30, 0);
    }
    assert!(sim.pending() <= MAX_QUEUE);
}

#[test]
fn a_change_of_depth_is_broadcast_because_it_is_drawn() {
    // A cell going from one eighth to three used to draw identically
    // and was filtered out of the broadcast. Every depth is its own
    // height now, so a cell that deepens is a surface a client can
    // see settle, and it has to be told.
    let world = floored();
    let mut sim = Water::new();
    for x in -1..=7 {
        for z in [-1, 1] {
            world.put(x, 1, z, BLOCK_STONE);
        }
    }
    world.put(7, 1, 0, BLOCK_STONE);
    world.put(-1, 1, 0, BLOCK_STONE);
    // The far cell is already wet, at a depth the water arriving
    // later revises upward: it was water before and it is water
    // after, and neither change is visible.
    world.put(2, 1, 0, flowing(1));
    pour(&mut sim, &world, [0, 1], 1, [0, 0]);
    let changes = settle(&mut sim, &world, 2_000);

    let ended = fluid::depth(world.get(2, 1, 0));
    assert!(ended > 1, "the water never got that far, so nothing was proved");
    assert!(
        changes.iter().any(|change| {
            (change.global_x, change.global_y, change.global_z) == (2, 1, 0)
                && fluid::depth(change.block_id) == ended
        }),
        "the far cell went from one eighth to {ended} and nobody was told"
    );
}

#[test]
fn arriving_and_leaving_are_still_broadcast() {
    // The other half: the changes that *are* visible must survive
    // the filter, or water spreads on the server and nowhere else.
    let world = floored();
    let mut sim = Water::new();
    world.put(0, 1, 0, BLOCK_WATER);
    sim.on_block_changed(0, 1, 0);
    let changes = settle(&mut sim, &world, 2_000);
    assert!(
        changes.iter().any(|c| is_liquid(c.block_id)),
        "water spread on the server and told nobody"
    );

    // Water leaving is the half the finite model made real: knock
    // the floor out and the puddle goes down the hole rather than
    // being recomputed away, and every cell it leaves is a cell a
    // client has to be told about.
    world.put(0, 0, 0, BLOCK_AIR);
    world.put(0, -1, 0, BLOCK_STONE);
    sim.on_block_changed(0, 0, 0);
    let changes = settle(&mut sim, &world, 2_000);
    assert!(
        changes.iter().any(|c| !is_liquid(c.block_id)),
        "water drained away on the server and told nobody"
    );
}

#[test]
fn work_per_pass_is_bounded() {
    let world = floored();
    let mut sim = Water::new();
    for i in 0..2_000 {
        world.put(i, 5, 0, BLOCK_WATER);
        sim.on_block_changed(i, 5, 0);
    }
    let before = sim.pending();
    // Enough ticks for one step, and one step only.
    for _ in 0..5 {
        sim.step(&world, TICK, 64);
    }
    assert!(sim.pending() > before - 512, "a single pass drained far too much");
}

#[test]
fn it_flows_through_the_real_world_and_the_real_registry() {
    // The unit tests above prove the rules. This proves the wiring:
    // the server's own sharded, overlay-backed `World` as the
    // `BlockWorld`, and the mechanic reached through `Mechanics`
    // exactly as the tick loop reaches it. Everything between the
    // two -- the trait impl, the registration, the budget split --
    // is code no unit test here touches.
    use crate::logic::simulation::Mechanics;
    use crate::logic::world::World;

    let world = World::new(4242, 64);
    let chunk = world.generate(primitive_shared::types::ChunkPos::new(0, 0));
    world.insert(chunk);

    // A basin of stone with a source in the air over it.
    for y in 36..=41 {
        for x in 2..=6 {
            for z in 2..=6 {
                let wall = x == 2 || x == 6 || z == 2 || z == 6;
                world.set_block(x, y, z, if wall { BLOCK_STONE } else { BLOCK_AIR });
            }
        }
    }
    for x in 2..=6 {
        for z in 2..=6 {
            world.set_block(x, 36, z, BLOCK_STONE);
        }
    }
    world.set_block(4, 40, 4, BLOCK_WATER);

    let mut mechanics = Mechanics::new();
    mechanics.register(Box::new(Water::new()));
    mechanics.on_block_changed(4, 40, 4);
    assert_eq!(mechanics.pending(), vec![("water", 11)]);

    let mut changes = Vec::new();
    for _ in 0..2_000 {
        changes.extend(mechanics.step(&world, TICK));
    }

    assert!(!changes.is_empty(), "nothing was reported to the clients");
    assert!(
        fluid::depth(world.cached_block(4, 37, 4).unwrap()) > 0,
        "it never reached the shelf"
    );
}

#[test]
fn a_chunk_edge_is_not_an_edge_to_water() {
    // Chunks are sixteen wide, and every coordinate in this file is
    // global -- so a border ought to be invisible here. "Ought to"
    // is what a test is for: the failure mode is water that stops
    // dead on a line at x = 16 and looks like a bug in the mesher.
    use crate::logic::simulation::Mechanics;
    use crate::logic::world::World;
    use primitive_shared::types::{ChunkPos, CHUNK_SIZE_X};

    let world = World::new(77, 64);
    for cx in 0..=1 {
        let chunk = world.generate(ChunkPos::new(cx, 0));
        world.insert(chunk);
    }
    // A stone shelf straddling the border at x = CHUNK_SIZE_X, with
    // walls, so the only thing being tested is the crossing.
    let border = CHUNK_SIZE_X as i32;
    let (from, to) = (border - 4, border + 4);
    for x in from..=to {
        for z in 3..=5 {
            world.set_block(x, 40, z, BLOCK_STONE);
            world.set_block(x, 41, z, if z == 4 { BLOCK_AIR } else { BLOCK_STONE });
            world.set_block(x, 42, z, BLOCK_AIR);
        }
    }
    // Sealed at both ends: an open channel leaks into whatever the
    // generator put there, and then this is a test about that.
    for y in 41..=42 {
        world.set_block(from - 1, y, 4, BLOCK_STONE);
        world.set_block(to + 1, y, 4, BLOCK_STONE);
    }
    let mut mechanics = Mechanics::new();
    mechanics.register(Box::new(Water::new()));
    for x in from..=from + 2 {
        world.set_block(x, 41, 4, BLOCK_WATER);
        mechanics.on_block_changed(x, 41, 4);
    }

    for _ in 0..4_000 {
        mechanics.step(&world, TICK);
    }

    for x in border..=border + 1 {
        let depth = fluid::depth(world.cached_block(x, 41, 4).unwrap());
        assert!(
            depth > 0,
            "at x = {x} the water is {depth} deep: it stopped at the border ({border})"
        );
    }
}

/// The lake in `a_cut_at_the_edge_of_a_lake_drains_it_rather_than_seeping`:
/// eleven cells square and full, walled, standing on a bed with a
/// chamber under it for whatever gets through the bed.
///
/// Fenced well outside the lake, because the test world has no floor
/// past `REACH`: water that ran off the edge of the fixture would
/// fall out of the range `total_water` counts and read as water gone
/// missing when nothing of the kind had happened.
///
/// **The chamber is seven storeys deep and that is not decoration.**
/// A shallow one fills: what comes through the hole piles up under
/// it into a cone sloping one eighth per block, because that is
/// where the neighbour rules stop, and once the cone reaches the
/// hole the lake stops draining for want of anywhere to drain *to*.
/// A fixture like that measures the size of the cone rather than the
/// speed of the drain, which is not the question being asked.
const LAKE_Y: i32 = 9;
fn walled_lake() -> TestWorld {
    const LAKE: i32 = 5;
    const FENCE: i32 = 12;
    let world = floored();
    for x in -FENCE..=FENCE {
        for z in -FENCE..=FENCE {
            world.put(x, LAKE_Y - 1, z, BLOCK_STONE); // the bed
            if x.abs() == FENCE || z.abs() == FENCE {
                for y in 1..=LAKE_Y + 1 {
                    world.put(x, y, z, BLOCK_STONE);
                }
            } else if x.abs() == LAKE + 1 || z.abs() == LAKE + 1 {
                world.put(x, LAKE_Y, z, BLOCK_STONE);
            } else if x.abs() <= LAKE && z.abs() <= LAKE {
                world.put(x, LAKE_Y, z, BLOCK_WATER);
            }
        }
    }
    world
}

/// Every eighth still standing in the lake itself.
fn water_in_the_lake(world: &TestWorld) -> u32 {
    let mut total = 0;
    for x in -5..=5 {
        for z in -5..=5 {
            total += fluid::depth(world.get(x, LAKE_Y, z)) as u32;
        }
    }
    total
}

#[test]
fn a_cut_at_the_edge_of_a_lake_drains_it_rather_than_seeping() {
    // **The difference between water that spreads and water that
    // flows.** Falling and levelling only ever look at a neighbour,
    // so news of a hole travels one cell a step and half of it is
    // lost at each one: a lake whose bed is cut through at a corner
    // gives up the ring of cells around the cut and then stops, with
    // the rest of itself standing in a wedge nothing can move. A
    // player who digs the hole and watches sees a damp patch and
    // concludes the lake is not draining, and for any length of time
    // they are prepared to watch, it is not.
    //
    // What makes it a flow is `draw_on_the_body`: a cell that has
    // just given water away takes a share of whatever is standing
    // within `SEARCH_RANGE` of it, along the water it is part of.
    // The news still travels a cell a step -- `wake` is unchanged --
    // but the *water* travels six.
    //
    // Measured on this fixture, 121 full cells with one block of the
    // bed taken out at a corner:
    //
    // | rule | after 30 s | where it stops |
    // |---|---|---|
    // | falling and levelling | 848 of 968 | 848 |
    // | ...and drawing on the body | 692 of 968 | 347 |
    // | ...and levelling the sheet | 450 of 968 | 213 |
    //
    // (The middle row's 692 was at the old `FLOW_INTERVAL`; at 0.15 it
    // is 599.) **All of them stop**, the first two at a wedge the
    // neighbour rules cannot split and the last at a film of one or two
    // eighths over the bed: an eighth of the lake left through the cut
    // with the neighbour rules alone, and four fifths of it leaves now.
    // This runs `Water::new`, without the soaking that takes the last
    // film -- see
    // `a_pond_drained_through_its_bed_leaves_a_film_that_soaks_away`
    // for the lake as the server runs it.
    let world = walled_lake();
    let before = total_water(&world);
    let inside = water_in_the_lake(&world);
    assert_eq!(inside, 968, "the fixture is not the lake it used to be");

    let mut sim = Water::new();
    world.put(5, LAKE_Y - 1, 5, BLOCK_AIR);
    sim.on_block_changed(5, LAKE_Y - 1, 5);
    let mut thirty_seconds = 0;
    for tick in 1..=8_000 {
        sim.step(&world, TICK, 4096);
        if tick == 600 {
            thirty_seconds = water_in_the_lake(&world);
        }
    }
    let left = water_in_the_lake(&world);
    println!("LAKE: {thirty_seconds} of {inside} after 30 s, {left} where it stops");
    assert_eq!(total_water(&world), before, "the cut ate some of the lake");
    assert_eq!(sim.pending(), 0, "the lake never came to rest");
    assert!(
        thirty_seconds * 4 < inside * 3,
        "half a minute and {thirty_seconds} of {inside} eighths are still in \
         the lake: it is seeping rather than draining"
    );
    assert!(
        left * 2 < inside,
        "the cut stopped with {left} of {inside} eighths still in the lake"
    );
}

#[test]
fn a_channel_poured_at_one_end_levels_along_its_whole_length() {
    // **This test used to be called
    // `a_pond_drains_down_to_a_wedge_and_no_further`**, and it asserted
    // the wedge: `level_transfer` will not move a difference of one, so
    // a channel poured full at one end settled as
    // `[7, 6, 5, 4, 4, 3, 2, 1, 0, 0, 0, 0, 0]` -- thirty-two eighths
    // that would cover thirteen cells two and a half deep stopped after
    // eight of them, and the last five stayed dry. It was written down
    // as the one honest limit of whole eighths, with the fixes that had
    // been tried and why each went (moving the last eighth: a shimmer
    // for ever; levelling at a distance inside the flow: 101,000 reads
    // where 17,000 had done; finer units: a save format). `level_one`
    // is the fix none of them was -- see it for why -- and this is the
    // same channel with the opposite assertion.
    const FAR: i32 = 12;
    let world = floored();
    for x in -1..=FAR + 1 {
        for z in [-1, 1] {
            world.put(x, 1, z, BLOCK_STONE);
        }
    }
    world.put(-1, 1, 0, BLOCK_STONE);
    world.put(FAR + 1, 1, 0, BLOCK_STONE);

    let mut sim = Water::new();
    pour(&mut sim, &world, [0, 3], 1, [0, 0]);
    let before = total_water(&world);
    settle(&mut sim, &world, 20_000);
    assert_eq!(total_water(&world), before, "the channel lost water");
    assert_eq!(sim.pending(), 0, "the channel never came to rest");

    let profile: Vec<u8> = (0..=FAR).map(|x| fluid::depth(world.get(x, 1, 0))).collect();
    println!("CHANNEL: {profile:?}");
    let (low, high) = (profile.iter().min().unwrap(), profile.iter().max().unwrap());
    assert!(*low >= 2 && high - low <= 1, "the channel did not level out along its length: {profile:?}");
}

#[test]
fn two_ponds_joined_by_a_trench_come_to_one_level() {
    // A full pond and an empty one, five cells apart, and a trench cut
    // between them. The neighbour rules alone left them standing three
    // quarters of a block apart with a wedge in the trench.
    let world = floored();
    for x in -2..=14 {
        for z in -2..=2 {
            world.put(x, 1, z, BLOCK_STONE);
        }
    }
    // Two 3x3 ponds, and a one-wide trench from one to the other.
    for x in -1..=13 {
        for z in -1..=1 {
            let pond = x <= 1 || x >= 11;
            if pond || z == 0 {
                world.put(x, 1, z, BLOCK_AIR);
            }
        }
    }
    let mut sim = Water::new();
    pour(&mut sim, &world, [-1, 1], 1, [-1, 1]);
    let before = total_water(&world);
    settle(&mut sim, &world, 20_000);
    assert_eq!(total_water(&world), before);
    assert_eq!(sim.pending(), 0, "the ponds never came to rest");
    let near = fluid::depth(world.get(0, 1, 0));
    let far = fluid::depth(world.get(12, 1, 0));
    println!("PONDS: near {near}, far {far}");
    assert!(near.abs_diff(far) <= 1, "two joined ponds rested {near} and {far} eighths deep");
}

#[test]
fn a_pond_drained_through_its_bed_leaves_a_film_that_soaks_away() {
    // The bed cut at one corner: the lake runs down the hole, and what
    // conservation leaves behind -- an eighth or two over the bed, which
    // the header of `fluid` used to list as a known fault -- dries from
    // its rim in. Measured a minute apart:
    // `[968, 261, 179, 152, 119, 84, 46, 16, 1, 0]` -- the lake gone in
    // the first minute, the film in the next seven, while only a single
    // eighth soaked; `[968, 254, 0, ...]` since a two soaks an eighth at a
    // time as well (`soaks_away`), the film gone in the second minute.
    // With `Water::new` it would stand for ever, and that is what every
    // other test here relies on.
    let world = walled_lake();
    let mut sim = Water::soaking();
    world.put(5, LAKE_Y - 1, 5, BLOCK_AIR);
    sim.on_block_changed(5, LAKE_Y - 1, 5);
    let steps = (900.0 / TICK) as usize;
    let mut left_at = Vec::new();
    for tick in 0..steps {
        sim.step(&world, TICK, 4096);
        if tick % 1200 == 0 {
            left_at.push(water_in_the_lake(&world));
        }
    }
    let left = water_in_the_lake(&world);
    println!("SOAKED: {left_at:?} -> {left}");
    assert_eq!(left, 0, "the drained lake kept {left} eighths standing in its bed");
}

#[test]
fn a_flood_let_out_over_a_meadow_leaves_bare_earth_where_it_stood_and_turf_where_it_did_not() {
    // "После затопления трава снова появляется": water over turf only hid
    // the blades, and they were all back the frame it soaked away. A turf
    // the flood stood on is earth now (`garden::drowned`); one it never
    // reached is the meadow it was.
    use primitive_shared::types::{BLOCK_DIRT, BLOCK_GRASS};
    let world = TestWorld::default();
    for x in -REACH..=REACH {
        for z in -REACH..=REACH {
            world.put(x, 0, z, BLOCK_GRASS);
        }
    }
    let mut sim = Water::soaking();
    pour(&mut sim, &world, [-1, 1], 1, [-1, 1]);
    for _ in 0..(600.0 / TICK) as usize {
        sim.step(&world, TICK, 4096);
    }
    assert_eq!(total_water(&world), 0, "the flood never soaked away");
    let mut drowned = 0;
    for x in -REACH..=REACH {
        for z in -REACH..=REACH {
            let ground = world.get(x, 0, z);
            assert!(ground == BLOCK_GRASS || ground == BLOCK_DIRT, "the flood left {ground:#x} at ({x}, {z})");
            drowned += usize::from(ground == BLOCK_DIRT);
        }
    }
    assert!(world.get(0, 0, 0) == BLOCK_DIRT, "the turf the water was poured on came out of it a meadow");
    assert!(drowned > 9, "only {drowned} cells drowned: the flood never spread past where it was poured");
    assert_eq!(world.get(REACH, 0, REACH), BLOCK_GRASS, "turf the water never reached drowned");
}

#[test]
fn a_film_in_a_hollow_beside_deeper_water_does_not_soak_away() {
    // The edge of a pond is not a film: a one beside a four is the
    // shore of something, and the pond would be eaten from its edges.
    // (Three was the line while only a single eighth soaked; a film is two
    // deep now, and the line is one past it.)
    let world = floored();
    world.put(0, 1, 0, fluid::with_depth(1));
    world.put(1, 1, 0, fluid::with_depth(4));
    assert_eq!(Water::soaks_away(&world, (0, 1, 0)), None);
    world.put(1, 1, 0, fluid::with_depth(3));
    assert_eq!(Water::soaks_away(&world, (0, 1, 0)), Some(0));
    // ...and a two soaks an eighth, not all of itself.
    world.put(0, 1, 0, fluid::with_depth(2));
    assert_eq!(Water::soaks_away(&world, (0, 1, 0)), Some(1), "a two soaked whole");
    // Water over it, or nothing under it, is a column and a fall.
    world.put(0, 1, 0, fluid::with_depth(1));
    world.put(0, 2, 0, fluid::with_depth(1));
    assert_eq!(Water::soaks_away(&world, (0, 2, 0)), None, "a film over water soaked away");
    assert_eq!(Water::soaks_away(&world, (0, 1, 0)), None, "the bottom of a column soaked away");
}

#[test]
fn water_let_out_onto_the_sea_joins_the_sea_and_does_not_lie_on_it_as_a_second_surface() {
    // The owner's marsh drained into the sea: water arriving on a body
    // whose every cell is full has nowhere to fall, spreads over it a
    // cell up, and used to stand there as a sheet an eighth deep for
    // ever -- drawn as a second sea a hand over the first.
    let world = floored();
    for x in -REACH..=REACH {
        for z in -REACH..=REACH {
            if x.abs() == REACH || z.abs() == REACH {
                for y in 1..=3 {
                    world.put(x, y, z, BLOCK_STONE);
                }
            } else {
                world.put(x, 1, z, BLOCK_WATER);
            }
        }
    }
    let sea = total_water(&world);
    let mut sim = Water::soaking();
    world.put(0, 2, 0, flowing(6));
    sim.on_block_changed(0, 2, 0);
    for _ in 0..(600.0 / TICK) as usize {
        sim.step(&world, TICK, 4096);
    }
    let over: Vec<(i32, i32, u8)> = (-REACH..=REACH)
        .flat_map(|x| (-REACH..=REACH).map(move |z| (x, z)))
        .map(|(x, z)| (x, z, fluid::depth(world.get(x, 2, z))))
        .filter(|&(_, _, d)| d > 0)
        .collect();
    assert!(over.is_empty(), "water still lying on the sea after ten minutes: {over:?}");
    assert_eq!(total_water(&world), sea, "the sea itself was not left as it was");
}

#[test]
fn a_film_on_part_full_water_is_left_to_the_flow() {
    // The other half of the rule: water over a cell that is not full is
    // a column still filling or a fall's kept eighth, and soaking it
    // would eat a waterfall from the top.
    let world = floored();
    world.put(0, 1, 0, fluid::with_depth(7));
    world.put(0, 2, 0, fluid::with_depth(1));
    assert_eq!(Water::soaks_away(&world, (0, 2, 0)), None);
    world.put(0, 1, 0, BLOCK_WATER);
    assert_eq!(Water::soaks_away(&world, (0, 2, 0)), Some(0), "a film on a full cell did not join it");
    // ...but a quarter of a block on it is a rise, which the body levels.
    world.put(0, 2, 0, fluid::with_depth(2));
    assert_eq!(Water::soaks_away(&world, (0, 2, 0)), None, "two eighths on a lake soaked into it");
}

// ---- the rain ------------------------------------------------------

/// Runs showers until `count` of them have fallen, telling the flow
/// simulation about everything the sky changed, and letting the
/// water settle in between exactly as the tick loop does.
fn rain_on(
    rain: &mut Rainfall,
    sim: &mut Water,
    world: &TestWorld,
    around: &[(i32, i32, i32)],
    count: usize,
) {
    for _ in 0..count {
        while !rain.due(TICK, true) {
            sim.step(world, TICK, 4096);
        }
        for (cell, _) in rain.fall(world, around) {
            sim.on_block_changed(cell.0, cell.1, cell.2);
        }
        settle(sim, world, 400);
    }
}

#[test]
fn a_dry_world_stays_dry_however_long_it_rains() {
    // **The bound on the one rule that makes water.** The sky
    // reaches every open cell there is, so a rule that wet dry
    // ground would turn a meadow into a lake in a downpour -- and it
    // would look like one, because one eighth is drawn exactly like
    // eight. Rain deepens water that is already standing; it never
    // starts any.
    let world = floored();
    let mut sim = Water::new();
    let mut rain = Rainfall::seeded(4);
    rain_on(&mut rain, &mut sim, &world, &[(0, 1, 0)], 200);

    assert_eq!(total_water(&world), 0, "it rained a puddle onto dry stone");
}

#[test]
fn rain_deepens_standing_water_and_does_nothing_to_water_that_is_already_full() {
    // **The sky puts water back, and it has a ceiling.** A sheet of
    // water drawn down to a film is what a channel that has since
    // been blocked up leaves behind -- and it is drawn as the film it
    // is. Left open it comes back.
    //
    // The same sheet full to the brim takes nothing at all, however
    // long it rains, which is the ceiling: `fluid::rain_transfer`
    // refuses a full cell, so what the sky can do to a body of water
    // is bounded by the size of the body and not by the length of
    // the downpour.
    //
    // Two runs of the same fixture, because the interesting number
    // is the difference between them. The sheet is wide because the
    // sky is: rain falls on a `RAIN_RADIUS` square around a player
    // and only a fraction of it lands on any one pond, which is
    // realistic and makes for a slow test if the pond is a puddle.
    const EDGE: i32 = 12;
    let sheet = |depth: u8| {
        let world = floored();
        for x in -EDGE..=EDGE {
            for z in -EDGE..=EDGE {
                let wall = x.abs() == EDGE || z.abs() == EDGE;
                world.put(x, 1, z, if wall { BLOCK_STONE } else { flowing(depth) });
            }
        }
        world
    };

    let film = sheet(1);
    let before = total_water(&film);
    let mut sim = Water::new();
    let mut rain = Rainfall::seeded(11);
    rain_on(&mut rain, &mut sim, &film, &[(0, 1, 0)], 120);
    let after = total_water(&film);
    println!("FILM: {before} -> {after}");
    assert!(after > before, "the sky did nothing to a sheet standing open");

    let brimming = sheet(fluid::SOURCE_DEPTH);
    let was = total_water(&brimming);
    let mut sim = Water::new();
    let mut rain = Rainfall::seeded(11);
    rain_on(&mut rain, &mut sim, &brimming, &[(0, 1, 0)], 120);
    assert_eq!(
        total_water(&brimming),
        was,
        "the rain overfilled water that had no room in it"
    );
}

#[test]
fn a_roof_keeps_the_rain_out_of_what_is_under_it() {
    // The same pond with a lid on. It has to be the *same* answer
    // `climate::has_roof` gives a player standing there, or the game
    // shelters a pond in a place it shelters nobody -- so both read
    // `types::blocks_the_sky`.
    let world = floored();
    for x in -1..=1 {
        for z in -1..=1 {
            world.put(x, 1, z, flowing(1));
            world.put(x, 4, z, BLOCK_STONE); // the lid
        }
    }
    let before = total_water(&world);

    let mut sim = Water::new();
    let mut rain = Rainfall::seeded(2);
    rain_on(&mut rain, &mut sim, &world, &[(0, 1, 0)], 300);

    assert_eq!(total_water(&world), before, "the rain came through the roof");
}

#[test]
fn a_pond_in_the_rain_still_empties_through_a_cut() {
    // **The property the endless source was taken out of the game to
    // get, tested against the one rule that was put back in.** A sky
    // that filled a pond faster than a cut emptied it would be the
    // endless source under another name, and a pond would be
    // undrainable again -- in the rain, which is exactly when a
    // player is standing there watching it.
    //
    // Two things make it hold, both in `Rainfall`: the sky never
    // touches a cell that has anywhere to send its water, so every
    // cell of a pond that is running out is out of its reach until
    // it has finished running out; and even where it does land it
    // is sixteen times slower than what a one-block cut passes.
    //
    // The same pond is cut twice, once under a clear sky and once in
    // the rain, because the number that means anything is the
    // difference. Where it stops is the same either way.
    const EDGE: i32 = 3;
    let pond = || {
        let world = floored();
        for x in -EDGE..=EDGE {
            for z in -EDGE..=EDGE {
                let wall = x.abs() == EDGE || z.abs() == EDGE;
                for y in 1..=2 {
                    world.put(x, y, z, if wall { BLOCK_STONE } else { BLOCK_WATER });
                }
            }
        }
        world
    };
    let inside = |world: &TestWorld| -> u32 {
        let mut total = 0;
        for x in -EDGE + 1..EDGE {
            for z in -EDGE + 1..EDGE {
                for y in 1..=2 {
                    total += fluid::depth(world.get(x, y, z)) as u32;
                }
            }
        }
        total
    };
    let cut = |world: &TestWorld, sim: &mut Water| {
        for y in 1..=2 {
            world.put(EDGE, y, 0, BLOCK_AIR);
            sim.on_block_changed(EDGE, y, 0);
        }
    };

    let dry = pond();
    let before = inside(&dry);
    let mut sim = Water::new();
    cut(&dry, &mut sim);
    settle(&mut sim, &dry, 20_000);
    let under_a_clear_sky = inside(&dry);

    let wet = pond();
    let mut sim = Water::new();
    let mut rain = Rainfall::seeded(77);
    cut(&wet, &mut sim);
    rain_on(&mut rain, &mut sim, &wet, &[(0, 2, 0)], 200);
    let in_the_rain = inside(&wet);

    println!("CUT: {before} -> {under_a_clear_sky} dry, {in_the_rain} in the rain");
    // Not "empty": what a cut leaves is the wedge, and on a pond
    // this size the wedge is nearly half of it. The fixture only has
    // to drain enough that being held up would show.
    assert!(
        under_a_clear_sky * 4 < before * 3,
        "the fixture does not drain even under a clear sky: {under_a_clear_sky} of {before}"
    );
    assert!(
        in_the_rain <= under_a_clear_sky + fluid::SOURCE_DEPTH as u32,
        "the rain held the pond up: {in_the_rain} in it against {under_a_clear_sky} dry"
    );
}

#[test]
fn the_sky_does_nothing_when_it_is_not_raining() {
    let world = floored();
    world.put(0, 1, 0, flowing(4));
    let before = total_water(&world);

    let mut rain = Rainfall::seeded(9);
    for _ in 0..2_000 {
        assert!(!rain.due(TICK, false), "a clear sky came due for a shower");
    }
    assert_eq!(total_water(&world), before);

    // ...and the first shower of a downpour is a shower, not a
    // backlog of everything that did not fall while it was dry.
    assert!(!rain.due(TICK, true), "the clock was running under a clear sky");
}

// ---- the sweep over random ground ----------------------------------

/// Builds the same lumpy terrain twice from one seed: stone floor,
/// random pillars and overhangs, and a few sources standing in it.
fn random_ground(seed: u64, world: &TestWorld) -> Vec<Cell> {
    /// The last cell of open ground; the walls stand one further out.
    const SIDE: i32 = 5;
    const TOP: i32 = 6;
    let mut rng = Rng::seeded(seed);
    for x in -SIDE - 1..=SIDE + 1 {
        for z in -SIDE - 1..=SIDE + 1 {
            world.put(x, 0, z, BLOCK_STONE);
            // Walled in, so that everything the water does happens
            // inside the box the comparison looks at. An open box
            // would test what happens at the edge of the fixture,
            // which is nothing anybody plays.
            let wall = x.abs() > SIDE || z.abs() > SIDE;
            for y in 1..=TOP + 1 {
                if wall || rng.next_f32() < 0.30 {
                    world.put(x, y, z, BLOCK_STONE);
                }
            }
        }
    }
    let mut sources = Vec::new();
    while sources.len() < 3 {
        let x = (rng.next_u64() % (SIDE as u64 * 2 + 1)) as i32 - SIDE;
        let z = (rng.next_u64() % (SIDE as u64 * 2 + 1)) as i32 - SIDE;
        let y = 1 + (rng.next_u64() % TOP as u64) as i32;
        if world.get(x, y, z) == BLOCK_AIR {
            world.put(x, y, z, BLOCK_WATER);
            sources.push((x, y, z));
        }
    }
    sources
}

/// The box the sweep and the comparison both cover: the walled
/// ground, and one cell of margin all round it.
const BOX_SIDE: i32 = 7;
const BOX_TOP: i32 = 9;

/// Sweeps every cell in the box over and over until nothing
/// changes, and returns how many rounds that took.
///
/// Deliberately the dumbest possible driver: no queue, no wake, no
/// order worth the name. What it checks is not the rules -- `fluid`
/// tests those exhaustively -- but everything this file adds around
/// them. Run over a world the queue has already finished with, a
/// return of zero is the sweep saying "there was nothing left to
/// do", which is the only honest way to ask whether a wake missed
/// somebody now that the arrangement itself is order-dependent.
fn brute_force(world: &TestWorld) -> u32 {
    let mut sim = Water::new();
    let mut ignored = Vec::new();
    for round in 0..500u32 {
        let mut changed = false;
        for x in -BOX_SIDE..=BOX_SIDE {
            for z in -BOX_SIDE..=BOX_SIDE {
                for y in 0..BOX_TOP {
                    let before = world.get(x, y, z);
                    sim.flow_one(world, (x, y, z), &mut ignored);
                    if world.get(x, y, z) != before {
                        changed = true;
                    }
                    // Whatever it wanted to wake is the queue's job,
                    // and the queue is the thing this is a reference
                    // for. Sweeping everything is the point.
                    sim.queue.clear();
                    sim.queued.clear();
                    sim.stalled.clear();
                    sim.stalled_set.clear();
                    ignored.clear();
                }
            }
        }
        if !changed {
            return round;
        }
    }
    panic!("the brute-force sweep never reached a fixed point");
}

#[test]
fn random_ground_comes_to_rest_where_the_rules_call_it_rest() {
    // **The sweep, and it has earned its keep.** The previous
    // model's worst bug -- two cells trading the same eighth for
    // ever, invisibly, while the autosave rewrote the world every
    // interval -- was found here and nowhere else, on the
    // twenty-somethingth seed, as a queue that never reached zero.
    //
    // What it compares changed with the model, and the new
    // comparison is the stronger one. Water used to be a *function*
    // of the sources, so there was one right answer per fixture and
    // the sweep could be asked for it cell by cell. Now water is
    // moved, so where each eighth ends up depends on the order the
    // cells were visited in -- and the queue's order is not the
    // sweep's, legitimately. Asking for the same picture would be
    // asking the model to be something it is not.
    //
    // So the sweep is asked the question that survives: *is this
    // finished?* It is run over the world the queue left behind, and
    // it has to find nothing to do. That catches the failure the
    // cell-by-cell comparison was really there for -- a wake that
    // misses a neighbour, so the queue empties while the world still
    // has somewhere for water to go -- and it catches it without
    // caring which of several equally settled arrangements came out.
    //
    // Three properties, each a different way the scheduling around
    // the rules can be wrong:
    //
    // * it goes quiet, in a bounded number of steps;
    // * where it goes quiet, the rules agree there is nothing left
    //   to do;
    // * not one eighth was created or lost getting there.
    for seed in 1..=32u64 {
        let world = TestWorld::default();
        let sources = random_ground(seed, &world);
        let before = total_water(&world);

        let mut sim = Water::new();
        for &cell in &sources {
            sim.on_block_changed(cell.0, cell.1, cell.2);
        }
        let mut ticks = 0;
        while sim.pending() > 0 && ticks < 20_000 {
            sim.step(&world, TICK, 4096);
            ticks += 1;
        }
        assert_eq!(sim.pending(), 0, "seed {seed} never came to rest");
        assert_eq!(
            total_water(&world),
            before,
            "seed {seed} finished with water it was not given"
        );

        let rounds = brute_force(&world);
        assert_eq!(
            rounds, 0,
            "seed {seed}: the queue stopped while the rules still had work \
             to do, and a dumb sweep found it in {rounds} rounds"
        );
        // ...and no sheet anywhere is left unlevelled: the list that
        // drives `level_one` missed nobody either.
        let mut probe = Water::new();
        let mut moved = Vec::new();
        for x in -BOX_SIDE..=BOX_SIDE {
            for z in -BOX_SIDE..=BOX_SIDE {
                for y in 0..BOX_TOP {
                    probe.level_one(&world, (x, y, z), &mut moved);
                }
            }
        }
        assert!(moved.is_empty(), "seed {seed}: a sheet was left sloping: {moved:?}");
    }
}

// ---- what it costs -------------------------------------------------

/// A `BlockWorld` that counts what a mechanic asks of it.
struct Counted<'a> {
    inner: &'a TestWorld,
    reads: std::cell::Cell<u64>,
    writes: std::cell::Cell<u64>,
}
impl<'a> Counted<'a> {
    fn new(inner: &'a TestWorld) -> Self {
        Self { inner, reads: 0.into(), writes: 0.into() }
    }
}
impl BlockWorld for Counted<'_> {
    fn block(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
        self.reads.set(self.reads.get() + 1);
        self.inner.block(gx, gy, gz)
    }
    fn set(&self, gx: i32, gy: i32, gz: i32, block: BlockId) {
        self.writes.set(self.writes.get() + 1);
        self.inner.set(gx, gy, gz, block)
    }
}

#[test]
fn the_reference_spill_costs_no_more_than_it_was_measured_to_cost() {
    // **The measurement, kept as a test so it cannot quietly get
    // worse.** The fixture is the ordinary thing a player does: a
    // walled pond two deep on an open floor, with one block of its
    // wall knocked out.
    //
    // Four models have now been measured on it, and the numbers say
    // plainly what each one bought and what it cost:
    //
    // | model | ticks | reads | writes | sent |
    // |---|---|---|---|---|
    // | levels, with a search to get unstuck | 765 | 292,926 | 2,798 | -- |
    // | levels, pulled from the neighbours | 45 | 2,239 | 95 | -- |
    // | amounts, moved between cells | 475 | 16,999 | 1,571 | 55 |
    // | ...and drawing on the body within reach | 410 | 23,759 | 2,474 | 237 |
    // | ...and a fed fall keeping its last eighth | 282 | 22,367 | 2,171 | 2,171 |
    // | ...and sheets levelled, an eighth a pair | 339 | 66,238 | 3,399 | 3,399 |
    // | ...two eighths a pair, from settled cells | 264 | 48,576 | 2,706 | 2,706 |
    //
    // (The last three rows are at `FLOW_INTERVAL` 0.15, where the row
    // above them measures 246 ticks rather than 410; reads and writes do
    // not depend on the interval. See `fluid::fall_keeping` for what the
    // first of them bought -- a waterfall with no air in it.)
    //
    // **What the last row bought and what it cost.** The spill no
    // longer stops at a wedge: it spreads until it is level
    // (`level_one`), which is more cells wetted -- the writes -- and a
    // walk of the sheet every pass -- most of the reads. The worst single
    // step went from 413 reads to 2,447, which is what two walks of a
    // 256-cell sheet cost and is bounded by `SHEETS_PER_STEP` and
    // `SHEET_MAX` whatever the water does. In wall time, from an
    // optimised build (`the_reference_spill_timed`, same binary, both
    // ways): 2.3-2.6 ms for the whole spill without the sheets, 5.5-5.6 ms
    // with them. Still water still costs nothing: it is never on the
    // list.
    //
    // **The second one is cheaper than any of these and it is not
    // coming back**, because what it was cheap at was deciding that
    // a pond has not changed. It never moved any water: a cell's
    // depth was a function of its neighbours, so the whole spill
    // reached its answer in a couple of passes and a source refilled
    // itself for ever. Draining a pond was not slow there -- it was
    // impossible.
    //
    // **What the last line bought and what it cost.** The search
    // (`draw_on_the_body`) is forty per cent more reads and it
    // settles the spill *sooner*, in 410 ticks rather than 475,
    // because the water goes where it is going instead of diffusing
    // there. The reads are the price of looking: a cell that has
    // just given water away walks a diamond of `SEARCH_RANGE`
    // through the water it is part of, and a spill is nearly all
    // cells that have just given water away. Still water never
    // looks, which is why an ocean still costs nothing.
    //
    // The one number that went up more than the rest is what is
    // *sent*: 237 broadcasts rather than 55, because the spill now
    // genuinely wets and unwets four times as many cells. That is
    // water arriving somewhere, which is the change a client has to
    // be told about; the filter is still doing its job, and the
    // assertion below says so.
    //
    // The ceilings below are roughly half again on top of what it
    // takes, so they catch a regression rather than an edit.
    let world = floored();
    const EDGE: i32 = 3;
    for x in -EDGE..=EDGE {
        for z in -EDGE..=EDGE {
            let wall = x.abs() == EDGE || z.abs() == EDGE;
            for y in 1..=2 {
                world.put(x, y, z, if wall { BLOCK_STONE } else { BLOCK_WATER });
            }
        }
    }
    let counted = Counted::new(&world);
    let mut sim = Water::new();
    for y in 1..=2 {
        world.put(EDGE, y, 0, BLOCK_AIR);
        sim.on_block_changed(EDGE, y, 0);
    }
    let mut ticks = 0u32;
    let mut broadcast = 0usize;
    let mut worst_step = 0u64;
    for _ in 0..200_000 {
        ticks += 1;
        let before = counted.reads.get();
        broadcast += sim.step(&counted, TICK, 4096).len();
        worst_step = worst_step.max(counted.reads.get() - before);
        if sim.pending() == 0 {
            break;
        }
    }
    println!(
        "SPILL: ticks={ticks} reads={} writes={} broadcast={broadcast} worst step={worst_step}",
        counted.reads.get(),
        counted.writes.get()
    );
    assert_eq!(sim.pending(), 0, "the reference spill never settled");
    // A tenth of the writes are visible and sent. The bar is a
    // quarter rather than an eighth because the search legitimately
    // moved that ratio -- water that travels wets more cells -- and
    // a bar set at what it happens to be today fails on the next
    // honest change instead of on the day the filter is deleted,
    // which is what it is here to catch.
    // Every write is a change of depth and every depth is drawn, so
    // every write goes out: 2474 broadcasts for 2474 writes on this
    // fixture. This used to assert the opposite -- fewer than a
    // quarter sent -- when all depths drew alike and the rest were
    // filtered as invisible. If the two counts ever part again,
    // either a depth has stopped being drawn or a write is being
    // lost on the way to the clients; both want looking at.
    assert_eq!(
        broadcast,
        counted.writes.get() as usize,
        "{broadcast} of {} writes were sent to the clients",
        counted.writes.get()
    );
    assert!(ticks <= 1_000, "the spill took {ticks} ticks");
    assert!(counted.reads.get() <= 73_000, "{} reads", counted.reads.get());
    assert!(counted.writes.get() <= 4_100, "{} writes", counted.writes.get());
    assert!(worst_step <= 6_000, "the worst step read the world {worst_step} times");
}

/// The reference spill in wall-clock time, with the sheets levelled and
/// without, in one binary. Ignored because a time is only worth reading
/// from an optimised build:
/// `cargo test --release -p primitive_server --lib the_reference_spill_timed -- --ignored --nocapture`.
#[test]
#[ignore]
fn the_reference_spill_timed() {
    for sheets in [0, SHEETS_PER_STEP] {
        let (mut total, mut worst, mut runs) = (0u128, 0u128, 0u32);
        for _ in 0..20 {
            let world = floored();
            const EDGE: i32 = 3;
            for x in -EDGE..=EDGE {
                for z in -EDGE..=EDGE {
                    let wall = x.abs() == EDGE || z.abs() == EDGE;
                    for y in 1..=2 {
                        world.put(x, y, z, if wall { BLOCK_STONE } else { BLOCK_WATER });
                    }
                }
            }
            let mut sim = Water { sheets_per_step: sheets, ..Water::new() };
            for y in 1..=2 {
                world.put(EDGE, y, 0, BLOCK_AIR);
                sim.on_block_changed(EDGE, y, 0);
            }
            // The flow's own settling, which is where the two agree to
            // stop being comparable: without sheets the list never
            // empties, so the queue is what is waited on.
            for _ in 0..2_000 {
                let start = std::time::Instant::now();
                sim.step(&world, TICK, 4096);
                let took = start.elapsed().as_nanos();
                total += took;
                worst = worst.max(took);
                if sim.queue.is_empty() && (sheets == 0 || sim.pending() == 0) {
                    break;
                }
            }
            runs += 1;
        }
        println!("TIMED sheets={sheets}: {} us a spill, worst step {} us", total / u128::from(runs) / 1000, worst / 1000);
    }
}

// ---- a vessel knocked over ----

#[test]
fn a_broken_barrel_floods_a_few_cells_and_the_flood_is_gone_when_it_dries() {
    use primitive_shared::types::BARREL_JUGS;
    let world = floored();
    let full = u32::from(BARREL_JUGS) * SPILL_EIGHTHS_PER_JUG;
    let written = spill(&world, (0, 1, 0), full);
    // Finite: exactly what the barrel held, up to the cap.
    assert_eq!(total_water(&world), full.min(SPILL_MAX_EIGHTHS), "the spill is not what the barrel held");
    // Small: a few cells, none further than the reach, all on the floor.
    assert!(written.len() > 1 && written.len() <= 8, "a barrel wet {} cells", written.len());
    for ((x, y, z), _) in &written {
        assert_eq!(*y, 1, "a spill was written off the floor");
        assert!(x.abs() + z.abs() <= SPILL_REACH, "a spill reached ({x}, {z})");
    }
    // Let it run: the flow moves it and makes none.
    let mut sim = Water::new();
    for ((x, y, z), _) in &written {
        sim.on_block_changed(*x, *y, *z);
    }
    settle(&mut sim, &world, 4000);
    assert!(total_water(&world) <= full, "the flow made water out of a spill");
    // ...then let it dry: not early, and then all of it.
    let mut spills = Spills::new();
    spills.spilled((0, 1, 0));
    assert!(spills.dry(&world, SPILL_DRIES_SECONDS * 0.5).is_empty(), "a spill dried at half its time");
    assert!(!spills.dry(&world, SPILL_DRIES_SECONDS).is_empty(), "nothing dried");
    assert_eq!(total_water(&world), 0, "a spill left water standing after it dried");
    assert!(spills.is_empty(), "a dried spill is still timed");
}

#[test]
fn a_spill_beside_a_pond_dries_and_leaves_the_pond() {
    let world = floored();
    // A pond two cells east of the spill, full and walled so it stays put.
    for x in 3..=5 {
        world.put(x, 1, 0, BLOCK_WATER);
        world.put(x, 1, 1, BLOCK_STONE);
        world.put(x, 1, -1, BLOCK_STONE);
    }
    world.put(6, 1, 0, BLOCK_STONE);
    let before = total_water(&world);
    spill(&world, (0, 1, 0), SPILL_EIGHTHS_PER_JUG);
    let mut spills = Spills::new();
    spills.spilled((0, 1, 0));
    spills.dry(&world, SPILL_DRIES_SECONDS + 1.0);
    assert_eq!(total_water(&world), before, "drying a jug's spill took water out of the pond, or left the spill");
}

#[test]
fn a_spill_is_not_written_through_a_wall_or_over_a_hole() {
    let world = floored();
    for (dx, dz) in SIDES {
        world.put(dx, 1, dz, BLOCK_STONE);
    }
    assert_eq!(spill(&world, (0, 1, 0), SPILL_MAX_EIGHTHS).len(), 1, "a spill went through a wall");
    let world = floored();
    world.put(0, 0, 0, BLOCK_AIR);
    assert!(
        spill(&world, (0, 1, 0), SPILL_EIGHTHS_PER_JUG).iter().all(|(cell, _)| *cell != (0, 1, 0)),
        "water was written hanging over a hole"
    );
}

// ---- what water costs where a player meets it --------------------------
//
// **Four places, measured the same way, so a change to the flow has a
// before and an after that mean something.** The reference spill above is
// one pond in a box; what a player actually does to water is cut into the
// sea, breach a river bank, knock a wall out of a pond on a field, and stand
// in the rain. Each fixture below is one of those, run at the budget the
// server really gives the flow (`DEFAULT_TICK_BUDGET`, water being its only
// mechanic) and a flow step per call, so `steps` is time: 0.15 s each.

/// What one run of the flow cost.
#[derive(Debug, Default, Clone, Copy)]
struct Cost {
    /// Flow steps until nothing was pending, or the limit.
    steps: u32,
    /// The most cells waiting at once -- the flow's queue and the sheets
    /// not yet found level. This is "active cells".
    peak: usize,
    reads: u64,
    writes: u64,
    /// The most reads any one step made.
    worst: u64,
    settled: bool,
    /// Wall time of every step together, and of the slowest one, in
    /// microseconds -- worth reading only from an optimised build
    /// (`the_four_places_timed`).
    micros: u128,
    worst_micros: u128,
}

/// Runs the flow a step a call until it settles (and `at_least` steps
/// have passed) or `limit` steps pass, calling `between` before each step (the rain, in one fixture).
fn measure(
    world: &TestWorld,
    sim: &mut Water,
    at_least: u32,
    limit: u32,
    mut between: impl FnMut(u32, &mut Water, &dyn BlockWorld),
) -> Cost {
    let counted = Counted::new(world);
    let mut cost = Cost::default();
    for step in 0..limit {
        between(step, sim, &counted);
        cost.peak = cost.peak.max(sim.pending());
        let before = counted.reads.get();
        let start = std::time::Instant::now();
        sim.step(&counted, FLOW_INTERVAL, crate::logic::simulation::DEFAULT_TICK_BUDGET);
        let took = start.elapsed().as_micros();
        cost.micros += took;
        cost.worst_micros = cost.worst_micros.max(took);
        cost.worst = cost.worst.max(counted.reads.get() - before);
        cost.steps = step + 1;
        if sim.pending() == 0 && step + 1 >= at_least {
            cost.settled = true;
            break;
        }
    }
    cost.reads = counted.reads.get();
    cost.writes = counted.writes.get();
    cost
}

/// A stone box: floor at y = 0 over `-half..=half` each way, walls one
/// further out up to `top`, so nothing a fixture does runs off its edge.
fn basin(half: i32, top: i32) -> TestWorld {
    let world = TestWorld::default();
    for x in -half - 1..=half + 1 {
        for z in -half - 1..=half + 1 {
            world.put(x, 0, z, BLOCK_STONE);
            if x.abs() > half || z.abs() > half {
                for y in 1..=top {
                    world.put(x, y, z, BLOCK_STONE);
                }
            }
        }
    }
    world
}

/// Breaks every cell in the box and tells the flow, as a player digging.
fn dig(world: &TestWorld, sim: &mut Water, xs: [i32; 2], ys: [i32; 2], zs: [i32; 2]) {
    for x in xs[0]..=xs[1] {
        for y in ys[0]..=ys[1] {
            for z in zs[0]..=zs[1] {
                world.put(x, y, z, BLOCK_AIR);
                sim.on_block_changed(x, y, z);
            }
        }
    }
}

const SEA_HALF: i32 = 32;
const SEA_TOP: i32 = 4;

/// **The sea, and a pit a player has dug behind its beach and then cut
/// through to it.** Sea for x < 0, four deep; land for x >= 0 to the same
/// height; a pit five by five and four deep three blocks inland, and a
/// one-wide channel from the pit to the water. The flow is told only about
/// the channel's last block -- before that the sea and the pit never met.
fn a_sea_cut_into_a_pit(sim: &mut Water) -> TestWorld {
    let world = basin(SEA_HALF, SEA_TOP + 2);
    for x in -SEA_HALF..=SEA_HALF {
        for z in -SEA_HALF..=SEA_HALF {
            for y in 1..=SEA_TOP {
                world.put(x, y, z, if x < 0 { BLOCK_WATER } else { BLOCK_STONE });
            }
        }
    }
    let mut dry = Water::new();
    dig(&world, &mut dry, [3, 7], [1, SEA_TOP], [-2, 2]);
    dig(&world, &mut dry, [1, 2], [1, SEA_TOP], [0, 0]);
    dig(&world, sim, [0, 0], [1, SEA_TOP], [0, 0]);
    world
}

/// The sea's top layer: how many of its cells are below full, and the
/// shallowest of them.
fn sea_surface(world: &TestWorld) -> (usize, u8) {
    let (mut low, mut least) = (0, fluid::SOURCE_DEPTH);
    for x in -SEA_HALF..0 {
        for z in -SEA_HALF..=SEA_HALF {
            let here = fluid::depth(world.get(x, SEA_TOP, z));
            if here < fluid::SOURCE_DEPTH {
                low += 1;
                least = least.min(here);
            }
        }
    }
    (low, least)
}

const RIVER_HALF: i32 = 4;
const RIVER_TOP: i32 = 3;

/// **A river, and a ditch a player has cut from its bank.** A channel
/// nine wide and three deep the length of the box, banks to the same
/// height either side, and a ditch eight long and three deep north from
/// the bank at x = 0.
fn a_river_breached_by_a_ditch(sim: &mut Water) -> TestWorld {
    let world = basin(SEA_HALF, RIVER_TOP + 2);
    for x in -SEA_HALF..=SEA_HALF {
        for z in -SEA_HALF..=SEA_HALF {
            for y in 1..=RIVER_TOP {
                world.put(x, y, z, if z.abs() <= RIVER_HALF { BLOCK_WATER } else { BLOCK_STONE });
            }
        }
    }
    let mut dry = Water::new();
    dig(&world, &mut dry, [0, 0], [1, RIVER_TOP], [RIVER_HALF + 2, RIVER_HALF + 8]);
    dig(&world, sim, [0, 0], [1, RIVER_TOP], [RIVER_HALF + 1, RIVER_HALF + 1]);
    world
}

/// The river's top layer, as `sea_surface`.
fn river_surface(world: &TestWorld) -> (usize, u8) {
    let (mut low, mut least) = (0, fluid::SOURCE_DEPTH);
    for x in -SEA_HALF..=SEA_HALF {
        for z in -RIVER_HALF..=RIVER_HALF {
            let here = fluid::depth(world.get(x, RIVER_TOP, z));
            if here < fluid::SOURCE_DEPTH {
                low += 1;
                least = least.min(here);
            }
        }
    }
    (low, least)
}

/// **A pond on a field, with a block of its wall knocked out.** Eleven by
/// eleven inside, two deep, walled, on a floor that runs eighteen blocks
/// beyond it every way: the water goes out over the field as a sheet.
fn a_pond_breached_over_a_field(sim: &mut Water) -> TestWorld {
    let world = basin(24, 4);
    const EDGE: i32 = 6;
    for x in -EDGE..=EDGE {
        for z in -EDGE..=EDGE {
            let wall = x.abs() == EDGE || z.abs() == EDGE;
            for y in 1..=2 {
                world.put(x, y, z, if wall { BLOCK_STONE } else { BLOCK_WATER });
            }
        }
    }
    dig(&world, sim, [EDGE, EDGE], [1, 2], [0, 0]);
    world
}

/// Every eighth inside a `basin(half, _)`, up to `top`.
fn water_in(world: &TestWorld, half: i32, top: i32) -> u32 {
    let mut total = 0;
    for x in -half..=half {
        for z in -half..=half {
            for y in 1..=top {
                total += u32::from(fluid::depth(world.get(x, y, z)));
            }
        }
    }
    total
}

/// How far the rain fixture reaches: the whole of `RAIN_RADIUS`, so every
/// drop round a player in the middle of it lands in the water.
const MARSH_HALF: i32 = RAIN_RADIUS;

/// **A marsh in the rain**: water five eighths deep over all the ground the
/// rain reaches round one player standing in the middle of it -- the
/// densest rain can be, every drop landing in standing water.
fn a_pond_in_the_rain() -> TestWorld {
    let world = basin(MARSH_HALF, 4);
    for x in -MARSH_HALF..=MARSH_HALF {
        for z in -MARSH_HALF..=MARSH_HALF {
            world.put(x, 1, z, flowing(5));
        }
    }
    world
}

/// Where the rules would still move water in a `basin(half, _)` up to
/// `top`, if anywhere: a cell that could fall, or level into a side. A
/// settled fixture answers `None` -- which is also the check that nothing
/// is left hanging, since a part-full cell over room is a cell that falls.
fn still_moving(world: &TestWorld, half: i32, top: i32) -> Option<String> {
    for x in -half..=half {
        for z in -half..=half {
            for y in 1..=top {
                let block = world.get(x, y, z);
                let here = fluid::depth(block);
                if here == 0 || fluid::with_depth(here) != block {
                    continue;
                }
                let below = world.get(x, y - 1, z);
                if Water::holds_water(below) && fluid::fall_transfer(here, fluid::depth(below)) > 0 {
                    return Some(format!("({x}, {y}, {z}) holds {here} over room to fall"));
                }
                for (dx, dz) in SIDES {
                    let side = world.get(x + dx, y, z + dz);
                    if Water::holds_water(side) && fluid::level_transfer(here, fluid::depth(side)) > 0 {
                        return Some(format!("({x}, {y}, {z}) holds {here} beside {}", fluid::depth(side)));
                    }
                }
            }
        }
    }
    None
}

/// What a settled fixture writes in another minute of steps: nothing, or
/// the water is shimmering.
fn writes_after_settling(world: &TestWorld, sim: &mut Water) -> u64 {
    let counted = Counted::new(world);
    for _ in 0..400 {
        sim.step(&counted, FLOW_INTERVAL, crate::logic::simulation::DEFAULT_TICK_BUDGET);
    }
    counted.writes.get()
}

/// One of the four places, run: what it cost, a line about where the water
/// ended, and what was wrong with where it ended, if anything.
struct Place {
    name: &'static str,
    cost: Cost,
    note: String,
    faults: Vec<String>,
}

/// What is wrong with a fixture that has settled: water the rules would
/// still move, and writes after it stopped.
fn faults_at_rest(world: &TestWorld, sim: &mut Water, half: i32, top: i32) -> Vec<String> {
    let mut faults = Vec::new();
    if let Some(fault) = still_moving(world, half, top) {
        faults.push(format!("the queue drained with water still to move: {fault}"));
    }
    let more = writes_after_settling(world, sim);
    if more > 0 {
        faults.push(format!("{more} writes in a minute after it settled"));
    }
    faults
}

/// The four places, measured, with `Water::soaking` as the server runs it
/// -- the sea's height moved down to each fixture's, so the sea and the
/// river are held at their level as they are at `SEA_LEVEL` in a world.
fn the_four_places() -> Vec<Place> {
    let mut out = Vec::new();

    let mut sim = Water { sea_level: Some(SEA_TOP), ..Water::soaking() };
    let world = a_sea_cut_into_a_pit(&mut sim);
    let cost = measure(&world, &mut sim, 0, 20_000, |_, _, _| {});
    let (low, least) = sea_surface(&world);
    let mut faults = faults_at_rest(&world, &mut sim, SEA_HALF, SEA_TOP + 1);
    if low > 0 {
        faults.push(format!("{low} cells of the sea below full, the shallowest {least}"));
    }
    let pit = fluid::depth(world.get(5, SEA_TOP, 0));
    if pit < fluid::SOURCE_DEPTH {
        faults.push(format!("the pit stopped {pit} eighths deep at the sea's height"));
    }
    let note = format!("sea top below full: {low} cells, shallowest {least}; the pit's top {pit}");
    out.push(Place { name: "sea", cost, note, faults });

    let mut sim = Water { sea_level: Some(RIVER_TOP), ..Water::soaking() };
    let world = a_river_breached_by_a_ditch(&mut sim);
    let cost = measure(&world, &mut sim, 0, 20_000, |_, _, _| {});
    let (low, least) = river_surface(&world);
    let mut faults = faults_at_rest(&world, &mut sim, SEA_HALF, RIVER_TOP + 1);
    if low > 0 {
        faults.push(format!("{low} cells of the river below full, the shallowest {least}"));
    }
    let note = format!("river top below full: {low} cells, shallowest {least}");
    out.push(Place { name: "river", cost, note, faults });

    let mut sim = Water::soaking();
    let world = a_pond_breached_over_a_field(&mut sim);
    let cost = measure(&world, &mut sim, 0, 20_000, |_, _, _| {});
    // ...and on until the films have soaked away, which is not on the
    // queue and so not in `pending`.
    let (mut soak_steps, mut most_gone) = (0, None);
    while !sim.thin.is_empty() && soak_steps < 20_000 {
        sim.step(&world, FLOW_INTERVAL, crate::logic::simulation::DEFAULT_TICK_BUDGET);
        soak_steps += 1;
        if most_gone.is_none() && soak_steps % 20 == 0 && water_in(&world, 24, 4) * 10 < 1936 {
            most_gone = Some(soak_steps);
        }
    }
    let left = water_in(&world, 24, 4);
    let mut faults = faults_at_rest(&world, &mut sim, 24, 4);
    if left > 0 {
        faults.push(format!("{left} eighths still on the field after the films soaked"));
    }
    let note = format!("then {soak_steps} steps of soaking ({most_gone:?} to nine tenths gone), {left} of 1936 eighths left");
    out.push(Place { name: "breach", cost, note, faults });

    let mut sim = Water::soaking();
    let world = a_pond_in_the_rain();
    let mut rain = Rainfall::seeded(7);
    let mut wetted = 0;
    // A minute of rain, a shower every `RAIN_INTERVAL`, and then whatever
    // the flow still has to do.
    let showers = (60.0 / RAIN_INTERVAL) as u32;
    let every = (RAIN_INTERVAL / FLOW_INTERVAL).round() as u32;
    let cost = measure(&world, &mut sim, showers * every, 20_000, |step, sim, world| {
        if step % every == 0 && step / every < showers {
            for (cell, _) in rain.fall(world, &[(0, 2, 0)]) {
                wetted += 1;
                sim.on_block_changed(cell.0, cell.1, cell.2);
            }
        }
    });
    let faults = faults_at_rest(&world, &mut sim, MARSH_HALF, 4);
    let note = format!("{wetted} drops landed, {} eighths in the marsh", water_in(&world, MARSH_HALF, 4));
    out.push(Place { name: "rain", cost, note, faults });
    out
}

#[test]
fn what_water_costs_in_the_four_places_a_player_meets_it() {
    // **The measurement, and the quality bar, in one run.** Before the
    // sea was held at its level and the search marked what it had seen
    // (one binary, these fixtures, `DEFAULT_TICK_BUDGET`):
    //
    // | place | steps | peak active | reads | writes | worst step reads |
    // |---|---|---|---|---|---|
    // | sea | 344 | 1,069 | 301,844 | 10,783 | 3,185 |
    // | river | 81 | 101 | 73,720 | 1,597 | 1,251 |
    // | breach | 454 | 827 | 374,040 | 14,701 | 4,344 |
    // | rain | 390 | 44 | 9,081 | 120 | 144 |
    //
    // ...and the sea ended with 778 cells of its surface below full, the
    // shallowest a quarter of a block down, and the river with 184 an
    // eighth low (`Water::is_the_sea`). What it is now is in
    // `CHANGELOG.md`; the ceilings below are about half again on top of
    // that, so they catch a regression rather than an edit.
    let ceilings = [
        ("sea", 600, 500_000, 25_000, 6_000),
        ("river", 300, 150_000, 5_000, 3_000),
        ("breach", 700, 450_000, 20_000, 6_000),
        ("rain", 450, 15_000, 400, 400),
    ];
    for place in the_four_places() {
        let cost = place.cost;
        println!(
            "PLACE {}: steps={} peak={} reads={} writes={} worst={} settled={} -- {}",
            place.name, cost.steps, cost.peak, cost.reads, cost.writes, cost.worst, cost.settled, place.note
        );
        assert!(cost.settled, "{}: the water never came to rest", place.name);
        assert!(place.faults.is_empty(), "{}: {:?}", place.name, place.faults);
        let &(_, steps, reads, writes, worst) = ceilings.iter().find(|c| c.0 == place.name).unwrap();
        assert!(cost.steps <= steps, "{}: {} steps", place.name, cost.steps);
        assert!(cost.reads <= reads, "{}: {} reads", place.name, cost.reads);
        assert!(cost.writes <= writes, "{}: {} writes", place.name, cost.writes);
        assert!(cost.worst <= worst, "{}: the worst step read {}", place.name, cost.worst);
    }
}

// ---- the defects the four places found, one test each -------------------

#[test]
fn a_pit_cut_from_the_sea_fills_to_the_sea_and_leaves_no_dimple_in_it() {
    // Before `Water::is_the_sea`: the pit filled to an eighth short of the
    // sea's height and 778 cells of the sea's surface stood below full
    // round the cut, the shallowest a quarter of a block down, for ever.
    let mut sim = Water { sea_level: Some(SEA_TOP), ..Water::soaking() };
    let world = a_sea_cut_into_a_pit(&mut sim);
    measure(&world, &mut sim, 0, 20_000, |_, _, _| {});
    assert_eq!(sea_surface(&world), (0, fluid::SOURCE_DEPTH), "the sea kept a dimple where the pit was cut");
    for x in 0..=7 {
        let z = if x < 3 { 0 } else { 2 };
        assert_eq!(
            fluid::depth(world.get(x, SEA_TOP, z)),
            fluid::SOURCE_DEPTH,
            "the channel or the pit stopped short of the sea's level at x = {x}"
        );
    }
}

#[test]
fn a_ditch_cut_from_a_river_leaves_the_river_at_its_level() {
    let mut sim = Water { sea_level: Some(RIVER_TOP), ..Water::soaking() };
    let world = a_river_breached_by_a_ditch(&mut sim);
    measure(&world, &mut sim, 0, 20_000, |_, _, _| {});
    assert_eq!(river_surface(&world), (0, fluid::SOURCE_DEPTH), "the river stood lower beside the ditch");
}

#[test]
fn water_above_the_sea_is_still_finite_and_still_drains() {
    // The water table is the sea's and nobody else's: the same river one
    // block over the sea's height is a long pond, and a ditch cut from it
    // takes what it holds out of it, to the eighth.
    let mut sim = Water { sea_level: Some(RIVER_TOP - 1), ..Water::new() };
    let world = a_river_breached_by_a_ditch(&mut sim);
    let before = water_in(&world, SEA_HALF, RIVER_TOP + 1);
    measure(&world, &mut sim, 0, 20_000, |_, _, _| {});
    assert_eq!(water_in(&world, SEA_HALF, RIVER_TOP + 1), before, "water was made or lost above the sea");
    let (low, _) = river_surface(&world);
    assert!(low > 0, "a river above the sea was refilled as if it were the sea");
}

#[test]
fn a_raindrop_is_handed_back_with_what_the_cell_now_is() {
    // The drop used to go untold -- "three eighths and four draw alike",
    // which stopped being true when every eighth got its own height -- and
    // a pond in the rain was drawn lower than the server held it.
    let world = a_pond_in_the_rain();
    let mut rain = Rainfall::seeded(3);
    let mut told = 0;
    for _ in 0..20 {
        for ((x, y, z), block) in rain.fall(&world, &[(0, 2, 0)]) {
            assert_eq!(world.get(x, y, z), block, "the block handed back is not what the drop left");
            told += 1;
        }
    }
    assert!(told > 0, "no drop landed in the marsh");
}

#[test]
fn a_field_flooded_from_a_pond_is_dry_in_two_minutes_and_not_fourteen() {
    // While only a single eighth soaked, the field round the breached pond
    // dried a ring at a time: nine tenths of its 1,936 eighths were still
    // standing after nine minutes, the last gone after fourteen.
    let mut sim = Water::soaking();
    let world = a_pond_breached_over_a_field(&mut sim);
    let two_minutes = (120.0 / FLOW_INTERVAL) as u32;
    let mut step = 0;
    while step < two_minutes * 2 && (sim.pending() > 0 || !sim.thin.is_empty()) {
        sim.step(&world, FLOW_INTERVAL, crate::logic::simulation::DEFAULT_TICK_BUDGET);
        step += 1;
    }
    let left = water_in(&world, 24, 4);
    assert_eq!(left, 0, "{left} eighths still on the field");
    assert!(step <= two_minutes * 2, "the field took {step} steps to dry");
}

/// Two breached ponds on two fields four hundred blocks apart, the same
/// in every other way.
fn two_ponds_far_apart(sim: &mut Water) -> TestWorld {
    let world = TestWorld::default();
    for cx in [-200i32, 200] {
        for x in cx - 13..=cx + 13 {
            for z in -13..=13 {
                world.put(x, 0, z, BLOCK_STONE);
                if (x - cx).abs() > 12 || z.abs() > 12 {
                    world.put(x, 1, z, BLOCK_STONE);
                    world.put(x, 2, z, BLOCK_STONE);
                }
            }
        }
        for x in cx - 4..=cx + 4 {
            for z in -4i32..=4 {
                let wall = (x - cx).abs() == 4 || z.abs() == 4;
                for y in 1..=2 {
                    world.put(x, y, z, if wall { BLOCK_STONE } else { BLOCK_WATER });
                }
            }
        }
        dig(&world, sim, [cx + 4, cx + 4], [1, 2], [0, 0]);
    }
    world
}

/// The flow's queued cells round one pond.
fn queued_round(sim: &Water, cx: i32) -> usize {
    sim.queue.iter().filter(|c| (c.0 - cx).abs() <= 13).count()
}

#[test]
fn a_flood_by_a_player_is_not_kept_waiting_by_one_across_the_map() {
    // **The budget spent where somebody is looking** (`nearest_first`).
    // A budget far under what the two floods want, a player beside the
    // west one: the west settles as fast as it would alone, the east goes
    // on at the share kept for the oldest, and both finish.
    const BUDGET: usize = 24;
    let settle_alone = {
        let mut sim = Water::new();
        let world = two_ponds_far_apart(&mut sim);
        // Only the west one told about, so only the west one runs.
        sim.queue.retain(|c| c.0 < 0);
        sim.queued.retain(|c| c.0 < 0);
        let mut steps = 0;
        while sim.pending() > 0 && steps < 20_000 {
            sim.step(&world, FLOW_INTERVAL, BUDGET);
            steps += 1;
        }
        steps
    };
    let mut sim = Water::new();
    let world = two_ponds_far_apart(&mut sim);
    let before = total_in_two(&world);
    sim.near(&[(-200, 2, 0)]);
    let (mut west, mut steps) = (None, 0);
    while sim.pending() > 0 && steps < 40_000 {
        sim.step(&world, FLOW_INTERVAL, BUDGET);
        steps += 1;
        if west.is_none() && queued_round(&sim, -200) == 0 {
            west = Some(steps);
        }
    }
    let west = west.expect("the west flood never drained its queue");
    println!("NEAREST: west alone {settle_alone} steps, west beside the east {west}, both {steps}");
    assert!(
        west * 4 <= settle_alone * 5,
        "the flood by the player took {west} steps with another across the map, {settle_alone} alone"
    );
    assert_eq!(sim.pending(), 0, "the far flood was starved");
    assert_eq!(total_in_two(&world), before, "water was made or lost");
}

/// Every eighth on both fields of `two_ponds_far_apart`.
fn total_in_two(world: &TestWorld) -> u32 {
    let mut total = 0;
    for cx in [-200i32, 200] {
        for x in cx - 12..=cx + 12 {
            for z in -12..=12 {
                for y in 1..=2 {
                    total += u32::from(fluid::depth(world.get(x, y, z)));
                }
            }
        }
    }
    total
}


/// The same four places in wall time. Ignored, because a time is only worth
/// reading from an optimised build:
/// `cargo test --release -p primitive_server --lib the_four_places_timed -- --ignored --nocapture`.
#[test]
#[ignore]
fn the_four_places_timed() {
    for _ in 0..3 {
        for Place { name, cost, .. } in the_four_places() {
            println!("TIMED {name}: {} us in all, worst step {} us, {} steps", cost.micros, cost.worst_micros, cost.steps);
        }
    }
}

// ---- ice in patches, in layers, and what moves the line ----

/// The climate that puts a column `margin_c` degrees under the freezing line
/// at midwinter, at forty-five degrees of latitude (the swing is one).
fn warmth_for_margin(margin_c: f32) -> f32 {
    primitive_shared::worldgen::CLIMATE_FREEZING + season::snow_line_shift(midwinter()) - margin_c / season::CLIMATE_SPAN_C
}

/// Runs the frost over a world until `passes` have gone by, and calls `look`
/// after every `every` of them with how many passes that is.
fn weather_looking(
    frost: &mut Frost,
    world: &TestWorld,
    warmth: f32,
    passes: usize,
    every: usize,
    mut look: impl FnMut(usize),
) {
    for pass in 1..=passes {
        frost.pass(world, &[(0, 1, 0)], midwinter(), |_, _, _| warmth, |_| Some(45.0));
        if pass % every == 0 {
            look(pass);
        }
    }
}

/// A pond `half` cells each way, a rim of stone round it.
fn a_pond(half: i32) -> TestWorld {
    let world = floored();
    for x in -half - 1..=half + 1 {
        for z in -half - 1..=half + 1 {
            let rim = x.abs() > half || z.abs() > half;
            world.put(x, 1, z, if rim { BLOCK_STONE } else { BLOCK_WATER });
        }
    }
    world
}

/// **Ice is never a freckle in open water.** Every cell of it is joined to a
/// bank through ice no more than `NUCLEUS_REACH` cells from the next -- which
/// is the property that makes a front out of a freeze, and the one the old
/// rule (a random column froze whole) did not have.
#[test]
fn ice_in_a_wide_pond_is_always_joined_to_the_shore_and_never_a_dot_in_the_middle() {
    let half = 10;
    let world = a_pond(half);
    let mut frost = Frost::seeded(29);
    let mut checked = 0;
    let (mut first_any, mut first_centre) = (None, None);
    weather_looking(&mut frost, &world, warmth_for_margin(3.0), 600, 10, |pass| {
        let frozen: Vec<(i32, i32)> = (-half..=half)
            .flat_map(|x| (-half..=half).map(move |z| (x, z)))
            .filter(|&(x, z)| ice::eighths(world.get(x, 1, z)).is_some())
            .collect();
        if frozen.is_empty() {
            return;
        }
        first_any.get_or_insert(pass);
        if frozen.contains(&(0, 0)) {
            first_centre.get_or_insert(pass);
        }
        // Grown from the rim through ice: a flood fill.
        let on_the_bank = |&(x, z): &(i32, i32)| {
            (-1..=1).any(|dx| (-1..=1).any(|dz| world.get(x + dx, 1, z + dz) == BLOCK_STONE))
        };
        let mut reached: Vec<(i32, i32)> = frozen.iter().copied().filter(on_the_bank).collect();
        let mut i = 0;
        while i < reached.len() {
            let (x, z) = reached[i];
            i += 1;
            for &other in &frozen {
                if !reached.contains(&other) && (other.0 - x).abs() <= NUCLEUS_REACH && (other.1 - z).abs() <= NUCLEUS_REACH {
                    reached.push(other);
                }
            }
        }
        assert_eq!(
            reached.len(),
            frozen.len(),
            "pass {pass}: {} frozen cells are not joined to a bank",
            frozen.len() - reached.len()
        );
        checked += 1;
    });
    assert!(checked > 5, "the pond was frozen at only {checked} of the moments it was looked at");
    let (any, centre) = (first_any.unwrap(), first_centre.expect("the middle of the pond never froze"));
    assert!(centre > any, "the middle of a pond froze ({centre}) no later than its first cell did ({any})");
}

/// **A fire keeps its corner open**, and what it opens is a slope: right by
/// it the water is thin or open, further off it freezes as it does anywhere.
#[test]
fn a_campfire_at_the_water_keeps_the_water_beside_it_thinner_than_the_same_water_without_it() {
    let thicknesses = |fire: bool| {
        let world = a_pool();
        if fire {
            world.put(5, 1, 0, BLOCK_CAMPFIRE_LIT);
        }
        let mut frost = Frost::seeded(31);
        weather_on(&mut frost, &world, warmth_for_margin(5.0), midwinter(), SEASON);
        (0..9).map(|i| (0..9).map(|j| thickness(&world, i - 4, j - 4)).collect::<Vec<_>>()).collect::<Vec<_>>()
    };
    let (without, with) = (thicknesses(false), thicknesses(true));
    // The cell beside the fire and the one two off it.
    assert!(with[8][4] < without[8][4], "the cell beside a campfire is as thick as without it: {} and {}", with[8][4], without[8][4]);
    assert!(with[6][4] < without[6][4], "two blocks from a campfire the ice is as thick as without it");
    // Nothing is thicker for a fire, and the far end of the pond does not care.
    for x in 0..9 {
        for z in 0..9 {
            assert!(with[x][z] <= without[x][z], "a fire thickened the ice at {x},{z}");
        }
    }
    assert_eq!(with[0][4], without[0][4], "a campfire at one end of a pond changed the other end");
}

#[test]
fn a_fire_lit_beside_frozen_water_thins_the_ice_round_it_and_the_rest_stays() {
    let world = a_pool();
    let mut frost = Frost::seeded(37);
    weather_on(&mut frost, &world, warmth_for_margin(9.0), midwinter(), SEASON);
    assert_eq!(blocks_of_ice(&world), 81, "the pond was not blocks of ice in a hard frost");
    world.put(5, 1, 0, BLOCK_CAMPFIRE_LIT);
    weather_on(&mut frost, &world, warmth_for_margin(9.0), midwinter(), SEASON);
    assert!(thickness(&world, 4, 0) < 8, "the ice beside a lit fire did not thin");
    assert_eq!(thickness(&world, -4, 0), 8, "the ice at the far end of the pond thinned for a fire at the near end");
}

#[test]
fn shallow_water_freezes_thicker_than_deep_water_at_the_same_cold() {
    // A pond one cell deep and a pond six deep, a few blocks apart.
    let world = floored();
    for x in -12i32..=-4 {
        for z in -4i32..=4 {
            let rim = x == -12 || x == -4 || z.abs() == 4;
            world.put(x, 1, z, if rim { BLOCK_STONE } else { BLOCK_WATER });
        }
    }
    for x in 4i32..=12 {
        for z in -4i32..=4 {
            let rim = x == 4 || x == 12 || z.abs() == 4;
            for y in 1..=6 {
                world.put(x, y, z, if rim { BLOCK_STONE } else { BLOCK_WATER });
            }
        }
    }
    let mut frost = Frost::seeded(41);
    for _ in 0..SEASON {
        frost.pass(&world, &[(0, 1, 0)], midwinter(), |_, _, _| warmth_for_margin(2.0), |_| Some(45.0));
    }
    let mean = |cells: &mut dyn Iterator<Item = u8>| {
        let all: Vec<f32> = cells.map(f32::from).collect();
        all.iter().sum::<f32>() / all.len() as f32
    };
    let shallow = mean(
        &mut (-11..=-5)
            .flat_map(|x| (-3..=3).map(move |z| (x, z)))
            .map(|(x, z)| ice::eighths(world.get(x, 1, z)).unwrap_or(0)),
    );
    let deep = mean(
        &mut (5..=11)
            .flat_map(|x| (-3..=3).map(move |z| (x, z)))
            .map(|(x, z)| ice::eighths(world.get(x, 6, z)).unwrap_or(0)),
    );
    assert!(shallow > deep + 1.0, "the shallow pond's ice is {shallow:.2} eighths and the deep one's {deep:.2}");
}

#[test]
fn a_pond_under_a_canopy_freezes_thicker_than_an_open_one() {
    let mean_thickness = |canopy: bool| {
        let world = a_pond(4);
        if canopy {
            for x in -9i32..=9 {
                for z in -9i32..=9 {
                    for y in 2..=3 {
                        if x.abs() > 4 || z.abs() > 4 {
                            world.put(x, y, z, primitive_shared::types::BLOCK_LEAVES);
                        }
                    }
                }
            }
        }
        let mut frost = Frost::seeded(43);
        for _ in 0..SEASON {
            frost.pass(&world, &[(0, 1, 0)], midwinter(), |_, _, _| warmth_for_margin(1.5), |_| Some(45.0));
        }
        let world = &world;
        let all: Vec<f32> = (-4..=4).flat_map(|x| (-4..=4).map(move |z| f32::from(thickness(world, x, z)))).collect();
        all.iter().sum::<f32>() / all.len() as f32
    };
    let (open, sheltered) = (mean_thickness(false), mean_thickness(true));
    assert!(sheltered > open, "a wood round the pond left its ice at {sheltered:.2} eighths against the open pond's {open:.2}");
}

#[test]
fn moving_water_freezes_later_than_standing_water_beside_it() {
    let world = a_pond(5);
    // A film running into the pond: a side that is water and not a full cell.
    world.put(0, 1, 6, flowing(3));
    world.put(0, 1, 5, flowing(3));
    let mut frost = Frost::seeded(47);
    for _ in 0..SEASON {
        frost.pass(&world, &[(0, 1, 0)], midwinter(), |_, _, _| warmth_for_margin(2.5), |_| Some(45.0));
    }
    let near_the_stream = f32::from(thickness(&world, -1, 4) + thickness(&world, 0, 4) + thickness(&world, 1, 4)) / 3.0;
    let far_from_it = f32::from(thickness(&world, -1, -4) + thickness(&world, 0, -4) + thickness(&world, 1, -4)) / 3.0;
    assert!(
        near_the_stream < far_from_it + 0.01,
        "ice beside a stream ({near_the_stream}) is thicker than the same ice away from it ({far_from_it})"
    );
}

/// **Layers**: with the cold held, each cell goes from water to a block an
/// eighth a visit and never more than two layers between two passes, and in
/// a thaw goes back the same steps.
#[test]
fn ice_thickens_a_layer_at_a_time_to_a_block_and_thins_the_same_way_to_water() {
    use std::cell::Cell;
    let world = a_pond(4);
    let mut frost = Frost::seeded(53);
    let mut was = [[0u8; 9]; 9];
    let seen = Cell::new([false; 9]);
    let (worst_up, worst_down) = (Cell::new(0i32), Cell::new(0i32));
    let mut watch = |frost: &mut Frost, warmth: f32, passes: usize| {
        for _ in 0..passes {
            frost.pass(&world, &[(0, 1, 0)], midwinter(), |_, _, _| warmth, |_| Some(45.0));
            for x in -4..=4 {
                for z in -4..=4 {
                    let now = thickness(&world, x, z);
                    let before = &mut was[(x + 4) as usize][(z + 4) as usize];
                    worst_up.set(worst_up.get().max(i32::from(now) - i32::from(*before)));
                    worst_down.set(worst_down.get().max(i32::from(*before) - i32::from(now)));
                    let mut s = seen.get();
                    s[usize::from(now)] = true;
                    seen.set(s);
                    *before = now;
                }
            }
        }
    };
    watch(&mut frost, warmth_for_margin(9.0), SEASON);
    assert_eq!(blocks_of_ice(&world), 81, "a hard frost did not make blocks of ice of the pond");
    assert!(seen.get()[1..8].iter().all(|&s| s), "some thickness was never seen between water and a block: {:?}", seen.get());
    assert_eq!(worst_down.get(), 0, "a cell thinned in a hard frost");
    assert!(worst_up.get() <= 2, "a cell gained {} layers between two passes", worst_up.get());
    // A thaw: the cold gone and then some.
    worst_up.set(0);
    watch(&mut frost, warmth_for_margin(-9.0), SEASON);
    assert_eq!(ice_cells(&world), 0, "the pond did not open again");
    assert_eq!(worst_up.get(), 0, "a cell thickened in a thaw");
    assert!(worst_down.get() <= 2, "a cell lost {} layers between two passes", worst_down.get());
}

/// Ice the generator froze for good is the generator's: a lake it laid ice on
/// because nothing there thaws is not thinned by the frost in July.
#[test]
fn permafrost_the_generator_laid_is_not_thinned_in_summer() {
    let world = a_pool();
    for x in -4..=4 {
        for z in -4..=4 {
            world.put(x, 1, z, BLOCK_ICE);
        }
    }
    let mut frost = Frost::seeded(59);
    // Far under the line even at the height of summer.
    let deep_freeze = primitive_shared::worldgen::CLIMATE_FREEZING - 0.15;
    for _ in 0..SEASON {
        frost.pass(&world, &[(0, 1, 0)], midsummer(), |_, _, _| deep_freeze, |_| Some(45.0));
    }
    assert_eq!(blocks_of_ice(&world), 81, "the frost thinned ice that never thaws");
}

// ---- water held beside a block: the hollow log ----
//
// The rules are `primitive_shared::held`'s: a hollow log keeps water in its
// core, lets it through its two ends and through nothing else, and the flow
// moves it by the same arithmetic as any water.

/// An oak hollow log lying along x.
fn hollow_along_x() -> BlockId {
    primitive_shared::hollow::hollow_log(primitive_shared::types::BLOCK_LOG, primitive_shared::types::Axis::X)
        .expect("an oak hollow log")
}

/// Every eighth of water, plain and held.
fn all_water(world: &TestWorld) -> u32 {
    let mut total = 0;
    for x in -REACH..=REACH {
        for z in -REACH..=REACH {
            for y in 0..12 {
                total += u32::from(primitive_shared::held::water_in(world.get(x, y, z), world.held_at(x, y, z)));
            }
        }
    }
    total
}

/// Wakes every cell of the fixtures, as a chunk full of edits would.
fn wake_everything(sim: &mut Water) {
    for x in -REACH..=REACH {
        for z in -REACH..=REACH {
            for y in 1..6 {
                sim.on_block_changed(x, y, z);
            }
        }
    }
}

/// A channel a cell wide along x at y = 1, walled in stone, from x = -6 to
/// x = 1: water in `wet` of it, the log at `log`, stone shutting both ends.
fn a_channel(wet: std::ops::RangeInclusive<i32>, log: i32) -> TestWorld {
    let world = floored();
    for x in -7..=2 {
        for z in [-1, 1] {
            world.put(x, 1, z, BLOCK_STONE);
            world.put(x, 2, z, BLOCK_STONE);
        }
    }
    world.put(-7, 1, 0, BLOCK_STONE);
    world.put(2, 1, 0, BLOCK_STONE);
    for x in wet {
        world.put(x, 1, 0, BLOCK_WATER);
    }
    world.put(log, 1, 0, hollow_along_x());
    world
}

#[test]
fn a_pool_fills_a_hollow_log_through_its_open_end_to_its_own_level_and_then_rests() {
    let world = a_channel(-6..=-1, 0);
    let before = all_water(&world);
    let mut sim = Water::new();
    wake_everything(&mut sim);
    settle(&mut sim, &world, 4000);
    assert_eq!(sim.pending(), 0, "the water round a hollow log never came to rest");
    assert_eq!(all_water(&world), before, "water was made or lost filling a hollow log");
    let held = world.held_at(0, 1, 0);
    let beside = fluid::depth(world.get(-1, 1, 0));
    assert!(held > 0, "the pool never came into the log through its open end");
    assert!(held.abs_diff(beside) <= 1, "the log holds {held} eighths beside a pool of {beside}");
    // The log is still a log: the flow wrote its level, never water over it.
    assert!(primitive_shared::hollow::is_hollow_log(world.get(0, 1, 0)));
    // ...and at rest it stays at rest: woken again, nothing moves.
    wake_everything(&mut sim);
    let moved = settle(&mut sim, &world, 400);
    assert!(moved.is_empty(), "a settled log and its pool moved again when woken: {moved:?}");
    assert_eq!(world.held_at(0, 1, 0), held, "the log's level changed at rest");
}

#[test]
fn water_along_a_hollow_logs_flank_never_gets_into_it_and_its_own_never_gets_out() {
    // A log lying across a channel along z: water at both its flanks.
    let world = floored();
    for z in -6..=6 {
        for x in [-1, 1] {
            world.put(x, 1, z, BLOCK_STONE);
        }
        world.put(0, 1, z, BLOCK_WATER);
    }
    world.put(0, 1, -7, BLOCK_STONE);
    world.put(0, 1, 7, BLOCK_STONE);
    world.put(0, 1, 0, hollow_along_x());
    // Its ends against the channel's stone walls: shut both ways.
    let mut sim = Water::new();
    wake_everything(&mut sim);
    settle(&mut sim, &world, 2000);
    assert_eq!(world.held_at(0, 1, 0), 0, "water came into a hollow log through its flank");
    // The same log full, with air at its flanks: nothing leaves.
    let world = floored();
    world.put(0, 1, 0, hollow_along_x());
    world.put(1, 1, 0, BLOCK_STONE);
    world.put(-1, 1, 0, BLOCK_STONE);
    world.set_held(0, 1, 0, fluid::SOURCE_DEPTH);
    let mut sim = Water::new();
    wake_everything(&mut sim);
    settle(&mut sim, &world, 2000);
    assert_eq!(world.held_at(0, 1, 0), fluid::SOURCE_DEPTH, "a hollow log's water ran out through its flank");
    for z in [-1, 1] {
        assert_eq!(world.get(0, 1, z), BLOCK_AIR, "water stood at the log's flank");
    }
}

#[test]
fn a_hollow_logs_floor_and_roof_hold_water_in_and_out() {
    // Up on stone at both ends, air under it and a column of water over it.
    let world = floored();
    world.put(-1, 2, 0, BLOCK_STONE);
    world.put(1, 2, 0, BLOCK_STONE);
    world.put(0, 2, 0, hollow_along_x());
    world.set_held(0, 2, 0, 5);
    world.put(0, 3, 0, BLOCK_WATER);
    for (x, z) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        world.put(x, 3, z, BLOCK_STONE);
    }
    let mut sim = Water::new();
    wake_everything(&mut sim);
    settle(&mut sim, &world, 2000);
    assert_eq!(world.held_at(0, 2, 0), 5, "water fell out of a hollow log's floor or into its roof");
    assert_eq!(world.get(0, 1, 0), BLOCK_AIR, "water fell through a hollow log's floor");
    assert_eq!(world.get(0, 3, 0), BLOCK_WATER, "the water on a hollow log's roof went into it");
}

#[test]
fn a_full_hollow_log_in_a_full_pool_is_water_at_rest_and_never_writes_a_cell() {
    // A pool of full water, the log in its middle full of it, as the
    // generator lays one (`held::generated`).
    let world = a_pool();
    world.put(0, 1, 0, hollow_along_x());
    world.set_held(0, 1, 0, fluid::SOURCE_DEPTH);
    let before = all_water(&world);
    let mut sim = Water::new();
    wake_everything(&mut sim);
    let moved = settle(&mut sim, &world, 400);
    assert!(moved.is_empty(), "a full log in a full pool moved water: {moved:?}");
    assert_eq!(world.held_at(0, 1, 0), fluid::SOURCE_DEPTH);
    assert_eq!(all_water(&world), before);
}

#[test]
fn a_full_hollow_log_drains_through_its_open_end_and_loses_nothing() {
    // A log full of water with an open floor of a channel past one end, and
    // no pool behind it.
    let world = a_channel(-6..=-6, 0);
    world.put(-6, 1, 0, BLOCK_STONE);
    world.put(2, 1, 0, BLOCK_AIR);
    for x in 1..=6 {
        world.put(x, 1, -1, BLOCK_STONE);
        world.put(x, 1, 1, BLOCK_STONE);
    }
    world.put(7, 1, 0, BLOCK_STONE);
    world.set_held(0, 1, 0, fluid::SOURCE_DEPTH);
    let before = all_water(&world);
    let mut sim = Water::new();
    wake_everything(&mut sim);
    settle(&mut sim, &world, 4000);
    assert_eq!(sim.pending(), 0, "the water out of a log never came to rest");
    assert_eq!(all_water(&world), before, "water was made or lost draining a hollow log");
    assert!(world.held_at(0, 1, 0) < fluid::SOURCE_DEPTH, "no water left the log through its open end");
    assert!(fluid::depth(world.get(1, 1, 0)) > 0, "nothing ran out of the log's end");
}

// ---- torches and fires, and the water that reaches them (`held::stands_in`) ----

/// A torch's cell at (0, 2, 0) shut in on every side but +x, and beside it at
/// (1, 2, 0) a shaft one cell across with a floor, with `poured` eighths in
/// it: a cell's worth in the shaft and the rest in the cell over it, to fall.
/// What is at (0, 1, 0) and under is the caller's: a pole's foot, or stone
/// under a wall torch. Shared by the torch's cell and the shaft, sixteen
/// eighths stand a cell deep in the shaft and seven in the torch's cell --
/// the last eighth is a difference of one, which levelling cannot split, and
/// it stays in the cell over the shaft.
fn a_shaft_beside(torch: BlockId, foot: BlockId, poured: u8) -> (TestWorld, Water) {
    use primitive_shared::fluid;
    let world = floored();
    world.put(0, 1, 0, foot);
    world.put(0, 2, 0, torch);
    for (x, y, z) in [(-1, 2, 0), (0, 2, 1), (0, 2, -1), (0, 3, 0), (1, 1, 0), (2, 2, 0), (1, 2, 1), (1, 2, -1), (2, 3, 0), (1, 3, 1), (1, 3, -1), (1, 4, 0)] {
        world.put(x, y, z, BLOCK_STONE);
    }
    world.put(1, 2, 0, fluid::with_depth(poured.min(fluid::SOURCE_DEPTH)));
    world.put(1, 3, 0, fluid::with_depth(poured.saturating_sub(fluid::SOURCE_DEPTH)));
    let mut sim = Water::new();
    sim.on_block_changed(1, 2, 0);
    sim.on_block_changed(1, 3, 0);
    (world, sim)
}

/// [`a_shaft_beside`] for a standing torch: its pole at (0, 1, 0) walled in
/// and standing in a cell of water already, so what is poured stands in the
/// flame's cell rather than running down the pole and out over the floor.
fn a_shaft_beside_a_pole(poured: u8) -> (TestWorld, Water) {
    use primitive_shared::types::{BLOCK_STANDING_TORCH, BLOCK_STANDING_TORCH_LIT};
    let (world, sim) = a_shaft_beside(BLOCK_STANDING_TORCH_LIT, BLOCK_STANDING_TORCH, poured);
    for (x, z) in [(-1, 0), (0, 1), (0, -1)] {
        world.put(x, 1, z, BLOCK_STONE);
    }
    world.set_held(0, 1, 0, primitive_shared::fluid::SOURCE_DEPTH);
    (world, sim)
}

#[test]
fn water_rising_to_a_standing_torchs_flame_puts_it_out_on_its_pole_and_stands_in_its_cell() {
    use primitive_shared::fluid;
    use primitive_shared::types::{BLOCK_STANDING_TORCH, BLOCK_STANDING_TORCH_OUT};
    let (world, mut sim) = a_shaft_beside_a_pole(2 * fluid::SOURCE_DEPTH);
    settle(&mut sim, &world, 400);
    assert_eq!(world.get(0, 2, 0), BLOCK_STANDING_TORCH_OUT, "a pole with water to the brim of its flame burns on");
    assert_eq!(world.get(0, 1, 0), BLOCK_STANDING_TORCH, "the pole under the flame went with it");
    assert!(world.held_at(0, 2, 0) >= primitive_shared::wildfire::FLAME_EIGHTHS, "the flame's cell does not hold the water that put it out");
    assert!(sim.take_carried().is_empty(), "a pole driven into the ground floated off");
}

#[test]
fn water_a_hand_deep_in_a_standing_torchs_flame_cell_leaves_it_alight() {
    use primitive_shared::types::BLOCK_STANDING_TORCH_LIT;
    use primitive_shared::wildfire::FLAME_EIGHTHS;
    let (world, mut sim) = a_shaft_beside_a_pole(FLAME_EIGHTHS);
    settle(&mut sim, &world, 400);
    assert_eq!(world.get(0, 2, 0), BLOCK_STANDING_TORCH_LIT, "water under the wad put the flame out");
    assert_eq!(world.held_at(0, 2, 0), FLAME_EIGHTHS / 2, "the water did not share itself with the flame's cell");
}

#[test]
fn water_filling_the_foot_of_a_standing_torch_stands_round_its_pole_and_leaves_its_flame_alight() {
    use primitive_shared::fluid;
    use primitive_shared::types::{BLOCK_STANDING_TORCH, BLOCK_STANDING_TORCH_LIT};
    // The pole's foot at (0, 1, 0) beside a cell the water falls into whole.
    let world = floored();
    world.put(0, 1, 0, BLOCK_STANDING_TORCH);
    world.put(0, 2, 0, BLOCK_STANDING_TORCH_LIT);
    for (x, y, z) in [(2, 1, 0), (1, 1, 1), (1, 1, -1), (2, 2, 0), (1, 2, 1), (1, 2, -1), (1, 3, 0)] {
        world.put(x, y, z, BLOCK_STONE);
    }
    world.put(1, 2, 0, fluid::with_depth(fluid::SOURCE_DEPTH));
    let mut sim = Water::new();
    sim.on_block_changed(1, 2, 0);
    let before = all_water(&world);
    settle(&mut sim, &world, 400);
    assert_eq!(world.get(0, 1, 0), BLOCK_STANDING_TORCH, "the pole was written over");
    assert!(world.held_at(0, 1, 0) > 0, "the water came down beside the pole and stopped at it, a dry post in a pond");
    assert_eq!(all_water(&world), before, "water was made or lost round a pole");
    assert_eq!(world.get(0, 2, 0), BLOCK_STANDING_TORCH_LIT, "water at the foot of a pole put out the flame a cell over it");
}

#[test]
fn water_over_a_standing_torchs_flame_puts_it_out() {
    use primitive_shared::fluid;
    use primitive_shared::types::{BLOCK_STANDING_TORCH, BLOCK_STANDING_TORCH_LIT, BLOCK_STANDING_TORCH_OUT};
    let world = floored();
    world.put(0, 1, 0, BLOCK_STANDING_TORCH);
    world.put(0, 2, 0, BLOCK_STANDING_TORCH_LIT);
    // A cell of water falling onto the flame's top, free to spread across
    // it once there.
    world.put(0, 4, 0, fluid::with_depth(fluid::SOURCE_DEPTH));
    for (x, z) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        world.put(x, 2, z, BLOCK_STONE);
    }
    let mut sim = Water::new();
    sim.on_block_changed(0, 4, 0);
    settle(&mut sim, &world, 400);
    assert_eq!(world.get(0, 2, 0), BLOCK_STANDING_TORCH_OUT, "a flame with water standing on it burns on");
}

/// **A torch on a wall stays on its wall, out** (`wildfire::doused`): the
/// stick wedged against the stone is not lifted off it by the water, and its
/// cell fills to the shaft's level round it. It used to float off as the
/// stick, while the cell could not be the torch and the water at once for a
/// swimmer's breath.
#[test]
fn water_rising_to_a_wall_torchs_wad_puts_it_out_on_its_wall_and_floods_its_cell() {
    use primitive_shared::fluid;
    use primitive_shared::types::{faced, Facing, BLOCK_WALL_TORCH, BLOCK_WALL_TORCH_OUT};
    let torch = faced(BLOCK_WALL_TORCH, Facing::East);
    let (world, mut sim) = a_shaft_beside(torch, BLOCK_STONE, 2 * fluid::SOURCE_DEPTH);
    let before = all_water(&world);
    settle(&mut sim, &world, 400);
    assert_eq!(world.get(0, 2, 0), faced(BLOCK_WALL_TORCH_OUT, Facing::East), "the water reached the wad and the torch is not out on its wall");
    assert_eq!(world.held_at(0, 2, 0), fluid::SOURCE_DEPTH - 1, "the torch's cell is a dry pocket in the flood");
    assert_eq!(all_water(&world), before, "water was made or lost round a wall torch");
    assert!(sim.take_carried().is_empty(), "the torch was carried off its wall");
}

#[test]
fn water_a_hand_deep_beside_a_wall_torch_runs_into_its_cell_and_leaves_it_alight() {
    use primitive_shared::fluid;
    use primitive_shared::types::BLOCK_WALL_TORCH;
    use primitive_shared::wildfire::FLAME_EIGHTHS;
    // The flood used to take the first eighth into the torch's cell and the
    // torch with it, stick and all; and then to stop at it, a dry patch of
    // floor under the torch in a puddle.
    let (world, mut sim) = a_shaft_beside(BLOCK_WALL_TORCH, BLOCK_STONE, FLAME_EIGHTHS);
    settle(&mut sim, &world, 400);
    assert_eq!(world.get(0, 2, 0), BLOCK_WALL_TORCH, "water under the wad took the torch off the wall or put it out");
    assert_eq!(world.held_at(0, 2, 0), FLAME_EIGHTHS / 2, "the puddle stopped at the torch's cell");
    assert_eq!(fluid::depth(world.get(1, 2, 0)), FLAME_EIGHTHS / 2, "the shaft's water went somewhere");
    assert!(sim.take_carried().is_empty(), "something was carried off");
}

/// **A flood into a lit campfire's ring puts it out to ash, and says the
/// hearth is under water** for the server to wet its fuel (`take_drowned`) --
/// once, at the line, and not again for every eighth over it.
#[test]
fn water_rising_into_a_lit_campfires_ring_puts_it_out_and_names_the_hearth_once() {
    use primitive_shared::fluid;
    use primitive_shared::types::{burnt_out, BLOCK_CAMPFIRE_LIT};
    let (world, mut sim) = a_shaft_beside(BLOCK_CAMPFIRE_LIT, BLOCK_STONE, 2 * fluid::SOURCE_DEPTH);
    let before = all_water(&world);
    settle(&mut sim, &world, 400);
    assert_eq!(Some(world.get(0, 2, 0)), burnt_out(BLOCK_CAMPFIRE_LIT), "a campfire under the flood burns on");
    assert_eq!(world.held_at(0, 2, 0), fluid::SOURCE_DEPTH - 1, "the flood flowed round the ring and not into it");
    assert_eq!(all_water(&world), before, "water was made or lost in a campfire");
    assert_eq!(sim.take_drowned(), vec![(0, 2, 0)], "the drowned hearth was not named once");
}

#[test]
fn a_film_round_a_lit_campfire_wets_its_stones_and_leaves_it_burning() {
    use primitive_shared::types::BLOCK_CAMPFIRE_LIT;
    use primitive_shared::wildfire::EMBERS_EIGHTHS;
    // Two eighths between the shaft and the ring: one each, under the embers.
    let (world, mut sim) = a_shaft_beside(BLOCK_CAMPFIRE_LIT, BLOCK_STONE, EMBERS_EIGHTHS);
    settle(&mut sim, &world, 400);
    assert_eq!(world.get(0, 2, 0), BLOCK_CAMPFIRE_LIT, "a film round the stones put the fire out");
    assert_eq!(world.held_at(0, 2, 0), EMBERS_EIGHTHS / 2);
    assert!(sim.take_drowned().is_empty(), "a hearth was called drowned under a film");
}

#[test]
fn a_flood_into_a_laid_campfire_leaves_it_laid_and_names_its_fuel_wet() {
    use primitive_shared::fluid;
    use primitive_shared::types::BLOCK_CAMPFIRE;
    let (world, mut sim) = a_shaft_beside(BLOCK_CAMPFIRE, BLOCK_STONE, 2 * fluid::SOURCE_DEPTH);
    settle(&mut sim, &world, 400);
    assert_eq!(world.get(0, 2, 0), BLOCK_CAMPFIRE, "a laid fire was changed by the water");
    assert_eq!(sim.take_drowned(), vec![(0, 2, 0)], "the laid fire's fuel was not named wet");
}
