use super::*;
use crate::logic::falling::tests::TestWorld;
use primitive_shared::types::{BLOCK_GRASS, BLOCK_PEGGED_PLANKS, BLOCK_PLANKS, BLOCK_STONE};
use primitive_shared::weathering::{ROTTEN, WET_DAYS_PER_STAGE};
use primitive_shared::wildfire::with_soot;

/// A short day, so a test can rain for years in a few thousand passes.
/// A look then stands for days rather than a tenth of one, and since a
/// look takes one stage at most (`stage_chance`) the boards here age a
/// little slower than a real world's -- which only makes "rotten after
/// years" harder to pass, not easier.
const DAY: f32 = 30.0;

/// A floor of boards round the player at y = 20, open to the sky.
fn deck(size: i32, board: BlockId) -> TestWorld {
    let world = TestWorld::default();
    for x in -size..=size {
        for z in -size..=size {
            world.put(x, 20, z, board);
        }
    }
    world
}

/// Rains on `world` for this many days, one pass a second.
fn rain(weather: &mut Weathering, world: &TestWorld, days: f32) {
    let passes = (days * DAY / INTERVAL) as usize;
    for _ in 0..passes {
        if weather.due(INTERVAL, true) {
            weather.pass(world, &[(0, 21, 0)], DAY);
        }
    }
}

fn stages(world: &TestWorld, size: i32, y: i32) -> Vec<u8> {
    (-size..=size)
        .flat_map(|x| (-size..=size).map(move |z| (x, z)))
        .map(|(x, z)| weathering(world.get(x, y, z)))
        .collect()
}

#[test]
fn boards_open_to_the_rain_rot_through_their_stages_over_years_and_not_in_a_season() {
    let world = deck(6, BLOCK_PEGGED_PLANKS);
    let mut weather = Weathering::seeded(11);

    // A season's rain -- a quarter of a stage -- leaves most boards new
    // and none of them rotten.
    rain(&mut weather, &world, WET_DAYS_PER_STAGE / 4.0);
    let early = stages(&world, 6, 20);
    assert!(early.iter().all(|&s| s < ROTTEN), "a board rotted in a season");
    let touched = early.iter().filter(|&&s| s > 0).count();
    assert!(touched * 2 < early.len(), "{touched} of {} boards greyed in a season", early.len());

    // Twice the four stages' worth of rain rots nearly all of them, and
    // on the way the roof went through every stage rather than jumping.
    rain(&mut weather, &world, WET_DAYS_PER_STAGE * 8.0);
    let late = stages(&world, 6, 20);
    let rotten = late.iter().filter(|&&s| s == ROTTEN).count();
    assert!(rotten * 10 >= late.len() * 8, "only {rotten} of {} boards rotten after years of rain", late.len());
    assert!(late.iter().all(|&s| s <= ROTTEN));
}

#[test]
fn a_board_under_a_roof_stays_sound_while_the_roof_over_it_rots() {
    let world = deck(6, BLOCK_PLANKS);
    for x in -6..=6 {
        for z in -6..=6 {
            world.put(x, 24, z, BLOCK_STONE);
        }
    }
    // ...and one board out from under the roof, beside it, on grass.
    world.put(9, 20, 9, BLOCK_PLANKS);
    world.put(9, 19, 9, BLOCK_GRASS);
    let mut weather = Weathering::seeded(12);
    rain(&mut weather, &world, WET_DAYS_PER_STAGE * 8.0);
    assert!(stages(&world, 6, 20).iter().all(|&s| s == 0), "a board under a stone roof weathered");
    assert!(weathering(world.get(9, 20, 9)) > 0, "the board out in the rain did not weather");
    assert_eq!(world.get(9, 19, 9), BLOCK_GRASS, "the rain aged the ground under a board");
}

#[test]
fn a_dry_sky_ages_nothing_and_boards_dry_off_an_afternoon_after_the_rain() {
    let world = deck(6, BLOCK_PLANKS);
    let mut weather = Weathering::seeded(13);
    let passes = (WET_DAYS_PER_STAGE * 8.0 * DAY) as usize;
    for _ in 0..passes {
        if weather.due(INTERVAL, false) {
            weather.pass(&world, &[(0, 21, 0)], DAY);
        }
    }
    assert!(stages(&world, 6, 20).iter().all(|&s| s == 0), "boards weathered under a clear sky");

    // Rain stops: still wet for the afternoon, dry after it.
    weather.due(INTERVAL, true);
    let mut wet_after = 0.0;
    for _ in 0..(DAY as usize * 4) {
        weather.due(INTERVAL, false);
        if is_wet(false, weather.dry_for / DAY) {
            wet_after += INTERVAL;
        }
    }
    let expected = primitive_shared::weathering::DRIES_IN_DAYS * DAY;
    assert!((wet_after - expected).abs() <= INTERVAL, "boards stayed wet {wet_after}s, not {expected}s");
}

#[test]
fn a_sooted_board_is_smoke_cured_and_a_rotten_one_goes_no_further() {
    let world = deck(3, with_soot(BLOCK_PLANKS, 1));
    world.put(0, 20, 0, weathered(BLOCK_PLANKS, ROTTEN));
    let mut weather = Weathering::seeded(14);
    rain(&mut weather, &world, WET_DAYS_PER_STAGE * 8.0);
    assert_eq!(world.get(0, 20, 0), weathered(BLOCK_PLANKS, ROTTEN), "rot went past rotten");
    assert_eq!(world.get(1, 20, 1), with_soot(BLOCK_PLANKS, 1), "a smoked board rotted");
}

#[test]
fn a_guest_does_not_make_a_house_rot_faster() {
    // The same deck, rained on with one player and with two standing on
    // it: the fraction of stages taken should be the same, within what
    // chance allows, and not double.
    let taken = |players: &[Cell], seed: u64| {
        let world = deck(6, BLOCK_PLANKS);
        let mut weather = Weathering::seeded(seed);
        let passes = (WET_DAYS_PER_STAGE * DAY) as usize;
        for _ in 0..passes {
            if weather.due(INTERVAL, true) {
                weather.pass(&world, players, DAY);
            }
        }
        stages(&world, 6, 20).iter().map(|&s| u32::from(s)).sum::<u32>()
    };
    let alone: u32 = (0..4).map(|seed| taken(&[(0, 21, 0)], 100 + seed)).sum();
    let with_guest: u32 = (0..4).map(|seed| taken(&[(0, 21, 0), (1, 21, 1)], 200 + seed)).sum();
    assert!(
        (with_guest as f32) < alone as f32 * 1.4,
        "two players at a house aged it {with_guest} stages against {alone} alone"
    );
}
