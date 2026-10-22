use super::*;
use crate::logic::falling::tests::TestWorld;
use primitive_shared::types::{BLOCK_GRASS, BLOCK_LEAVES, BLOCK_SNOW, BLOCK_STONE, BLOCK_TALL_GRASS};

/// Cold enough to snow in any season, and warm enough to thaw in any.
const FREEZING: f32 = 0.0;
const WARM: f32 = 0.9;

fn field(size: i32) -> TestWorld {
    let world = TestWorld::default();
    for x in -size..=size {
        for z in -size..=size {
            world.put(x, 20, z, BLOCK_GRASS);
        }
    }
    world
}

fn run(snow: &mut Snowfall, world: &TestWorld, falling: bool, warmth: f32, passes: usize) {
    let sky = Sky { precipitating: falling, sunny: !falling };
    for _ in 0..passes {
        snow.pass(world, &[(0, 21, 0)], sky, 0.0, |_, _, _| warmth, |_| Some(45.0));
    }
}

#[test]
fn a_long_snowfall_covers_a_field_and_never_stacks_snow_on_snow() {
    let world = field(RADIUS);
    let mut snow = Snowfall::seeded(3);
    run(&mut snow, &world, true, FREEZING, 1500);
    let (mut covered, mut columns) = (0, 0);
    for x in -10..=10 {
        for z in -10..=10 {
            columns += 1;
            let lying = world.get(x, 21, z);
            covered += usize::from(lying == BLOCK_SNOW_COVER || primitive_shared::dig::is_snow_layer(lying));
            assert_ne!(lying, BLOCK_SNOW, "a snowfall built a whole block of snow at {x},{z}");
            assert_eq!(world.get(x, 22, z), BLOCK_AIR, "snow stacked a second cell high at {x},{z}");
            assert_eq!(world.get(x, 20, z), BLOCK_GRASS, "the snow replaced the ground at {x},{z}");
        }
    }
    assert!(covered * 10 >= columns * 9, "only {covered} of {columns} columns under snow after a long fall");
}

#[test]
fn a_thaw_takes_the_snow_back_and_leaves_the_ground_it_lay_on() {
    let world = field(RADIUS);
    let mut snow = Snowfall::seeded(4);
    run(&mut snow, &world, true, FREEZING, 1500);
    // Longer than the fall: a layer three quarters deep is four steps of
    // thaw, one a visit, where the fall laid it a step at a time over many.
    run(&mut snow, &world, false, WARM, 4000);
    for x in -10..=10 {
        for z in -10..=10 {
            assert_eq!(world.get(x, 21, z), BLOCK_AIR, "snow outlived a thaw at {x},{z}");
            assert_eq!(world.get(x, 20, z), BLOCK_GRASS, "the thaw took the ground at {x},{z}");
        }
    }
}

#[test]
fn snow_keeps_off_plants_crowns_roofs_and_a_warm_sky() {
    let world = field(4);
    world.put(0, 21, 0, BLOCK_TALL_GRASS);
    world.put(2, 21, 2, BLOCK_LEAVES);
    world.put(-2, 24, -2, BLOCK_STONE);
    let mut snow = Snowfall::seeded(5);
    run(&mut snow, &world, true, FREEZING, 2000);
    assert_eq!(world.get(0, 21, 0), BLOCK_TALL_GRASS, "the snow buried a tuft of grass");
    assert_eq!(world.get(2, 22, 2), BLOCK_AIR, "snow lay on a crown of leaves");
    assert_eq!(world.get(-2, 21, -2), BLOCK_AIR, "snow fell through a roof");
    let on_roof = world.get(-2, 25, -2);
    assert!(
        on_roof == BLOCK_SNOW_COVER || primitive_shared::dig::is_snow_layer(on_roof),
        "the roof itself took no snow: {on_roof:#x}"
    );

    let warm = field(4);
    let mut rain = Snowfall::seeded(6);
    run(&mut rain, &warm, true, WARM, 1000);
    assert_eq!(warm.get(1, 21, 1), BLOCK_AIR, "rain in warm air laid snow");
}

#[test]
fn a_hillside_of_lips_is_snowed_on_to_the_last_lip_and_thawed_back_to_its_turf() {
    // A lip on every column but a few, a quarter, a half and three
    // quarters of a block of turf (`worldgen::lips`), and the earth a
    // spade leaves under one: the snow covers them as it covers a field
    // and the thaw takes it back, leaving each lip the lip it was.
    use primitive_shared::dig::{self, Side};
    let world = field(RADIUS);
    let ground_at = |x: i32, z: i32| {
        let quarters = x.rem_euclid(4) as u8;
        let lip = dig::lowered(BLOCK_GRASS, quarters);
        if z.rem_euclid(5) == 0 {
            dig::next_bite(lip, Side::PosY).and_then(|cut| dig::next_bite(cut, Side::PosY)).expect("the sod comes off a lip")
        } else {
            lip
        }
    };
    for x in -RADIUS..=RADIUS {
        for z in -RADIUS..=RADIUS {
            world.put(x, 20, z, ground_at(x, z));
        }
    }
    let mut snow = Snowfall::seeded(8);
    run(&mut snow, &world, true, FREEZING, 1500);
    let (mut covered, mut lips) = (0, 0);
    for x in -10..=10 {
        for z in -10..=10 {
            assert_eq!(world.get(x, 20, z), ground_at(x, z), "the snow changed the ground at {x},{z}");
            if dig::is_dug(ground_at(x, z)) {
                lips += 1;
                covered += usize::from(world.get(x, 21, z) == BLOCK_SNOW_COVER);
            }
        }
    }
    assert!(covered * 10 >= lips * 9, "only {covered} of {lips} lips under snow after a long fall");

    // As long as the field's thaw: the whole tops among the lips took layers.
    run(&mut snow, &world, false, WARM, 4000);
    for x in -10..=10 {
        for z in -10..=10 {
            assert_eq!(world.get(x, 21, z), BLOCK_AIR, "snow outlived a thaw on the lip at {x},{z}");
            assert_eq!(world.get(x, 20, z), ground_at(x, z), "the thaw changed the lip at {x},{z}");
        }
    }
}

#[test]
fn the_generators_whole_blocks_of_snow_never_thaw() {
    let world = TestWorld::default();
    world.put(0, 20, 0, BLOCK_STONE);
    world.put(0, 21, 0, BLOCK_SNOW);
    let mut snow = Snowfall::seeded(7);
    run(&mut snow, &world, false, WARM, 3000);
    assert_eq!(world.get(0, 21, 0), BLOCK_SNOW, "a whole block of snow melted");
}

/// **Snow piles up layer by layer while it snows, and melts back.** A cover
/// that goes on being snowed on deepens an eighth at a time
/// (`dig::snow_eighths`), through every one of the eight, to a whole block
/// of *fallen* snow and never past it, only on a whole top; the thaw takes it
/// back the same steps to the ground it lay on.
#[test]
fn snow_piles_up_layer_by_layer_while_it_snows_and_melts_back() {
    use primitive_shared::dig;
    let world = field(RADIUS);
    let mut snow = Snowfall::seeded(9);
    let mut seen = [false; 9];
    let mut last_mean = 0.0;
    for _ in 0..16 {
        run(&mut snow, &world, true, FREEZING, 1000);
        let mut total = 0u32;
        for x in -10..=10 {
            for z in -10..=10 {
                let lying = world.get(x, 21, z);
                if let Some(eighths) = dig::snow_eighths(lying) {
                    seen[eighths as usize] = true;
                    total += u32::from(eighths);
                }
                assert_ne!(lying, BLOCK_SNOW, "a snowfall laid a peak's block of snow at {x},{z}");
                assert_eq!(world.get(x, 20, z), BLOCK_GRASS, "the snow replaced the ground at {x},{z}");
                assert_eq!(world.get(x, 22, z), BLOCK_AIR, "snow stacked a second cell high at {x},{z}");
            }
        }
        let mean = f64::from(total) / 441.0;
        assert!(mean >= last_mean, "the field got shallower while it snowed: {last_mean:.2} to {mean:.2} eighths");
        last_mean = mean;
    }
    assert!(seen[1..].iter().all(|&s| s), "the snow skipped a layer on its way up: {seen:?}");
    assert!(last_mean > 7.5, "a long fall left the field {last_mean:.2} eighths deep on average");

    // The thaw, watched step by step: never deeper than the pass before.
    let depth = |world: &TestWorld| -> u32 {
        let mut total = 0;
        for x in -10..=10 {
            for z in -10..=10 {
                total += dig::fallen_snow(world.get(x, 21, z)).map_or(0, |e| u32::from(e) + 1);
            }
        }
        total
    };
    let mut before = depth(&world);
    for _ in 0..60 {
        run(&mut snow, &world, false, WARM, 100);
        let now = depth(&world);
        assert!(now <= before, "a thaw deepened the snow");
        before = now;
    }
    for x in -10..=10 {
        for z in -10..=10 {
            assert_eq!(world.get(x, 21, z), BLOCK_AIR, "a drift outlived the thaw at {x},{z}");
            assert_eq!(world.get(x, 20, z), BLOCK_GRASS, "the thaw took the ground at {x},{z}");
        }
    }
}

/// **The sun melts snow faster than the night does**: the same field of
/// whole drifts, the same thaw, one pass under a clear day and one under a
/// night sky -- the day takes more of it in the same number of passes.
#[test]
fn a_drift_melts_faster_in_the_sun_than_in_the_dark() {
    use primitive_shared::dig;
    let melted = |sunny: bool| {
        let world = field(RADIUS);
        for x in -RADIUS..=RADIUS {
            for z in -RADIUS..=RADIUS {
                world.put(x, 21, z, dig::snow_layer(8));
            }
        }
        let mut snow = Snowfall::seeded(21);
        for _ in 0..300 {
            snow.pass(&world, &[(0, 21, 0)], Sky { precipitating: false, sunny }, 0.0, |_, _, _| WARM, |_| Some(45.0));
        }
        let mut gone = 0u32;
        for x in -RADIUS..=RADIUS {
            for z in -RADIUS..=RADIUS {
                gone += 9 - dig::fallen_snow(world.get(x, 21, z)).map_or(0, |e| u32::from(e) + 1);
            }
        }
        gone
    };
    let (day, night) = (melted(true), melted(false));
    assert!(day > night * 2, "a sunny day melted {day} steps and a night {night}");
}

/// **The server never re-snows more than its budget per tick.** Ten players
/// spread over a wide view, a field held at a depth it is nowhere near, and
/// the weather's own snowfall after it: no pass changes more than
/// `CHANGES_PER_PASS` cells, however much there is to do -- and the held
/// depth still arrives, a budget at a time.
#[test]
fn the_server_never_re_snows_more_than_its_budget_per_tick() {
    use primitive_shared::dig;
    let world = field(160);
    let players: Vec<Cell> = (0..10).map(|i| ((i % 5) * 60 - 120, 21, (i / 5) * 120 - 60)).collect();
    let mut snow = Snowfall::seeded(31);
    snow.reach_view(12);
    snow.hold_depth(Some(6));
    let sky = Sky { precipitating: true, sunny: false };
    // Two whole sweeps of every player's square, at the ceiling a pass.
    let mut at_the_ceiling = 0;
    for _ in 0..400 {
        let changed = snow.pass(&world, &players, sky, 0.0, |_, _, _| FREEZING, |_| Some(45.0));
        assert!(changed.len() <= CHANGES_PER_PASS, "one pass changed {} cells", changed.len());
        at_the_ceiling += usize::from(changed.len() == CHANGES_PER_PASS);
    }
    assert!(at_the_ceiling > 2, "the ceiling was reached {at_the_ceiling} times: the test asked for too little");
    for x in -100..=100 {
        for z in -100..=100 {
            assert_eq!(dig::snow_eighths(world.get(x, 21, z)), Some(6), "the held depth never reached {x},{z}");
        }
    }
    snow.hold_depth(None);
    for _ in 0..50 {
        let changed = snow.pass(&world, &players, sky, 0.0, |_, _, _| FREEZING, |_| Some(45.0));
        assert!(changed.len() <= CHANGES_PER_PASS, "a snowfall pass changed {} cells", changed.len());
    }
}

/// **A held depth of nought clears the snow**, and only the snow: the cover
/// on a lip and a whole drift go, the lip and the field stay.
#[test]
fn a_held_depth_of_nought_takes_the_fallen_snow_and_nothing_else() {
    use primitive_shared::dig;
    let world = field(8);
    world.put(1, 20, 1, dig::lowered(BLOCK_GRASS, 2));
    world.put(1, 21, 1, BLOCK_SNOW_COVER);
    world.put(2, 21, 2, dig::snow_layer(8));
    world.put(3, 21, 3, BLOCK_SNOW);
    let mut snow = Snowfall::seeded(41);
    snow.hold_depth(Some(0));
    for _ in 0..20 {
        snow.pass(&world, &[(0, 21, 0)], Sky { precipitating: true, sunny: false }, 0.0, |_, _, _| FREEZING, |_| Some(45.0));
    }
    assert_eq!(world.get(1, 21, 1), BLOCK_AIR, "the cover on a lip stayed");
    assert_eq!(world.get(1, 20, 1), dig::lowered(BLOCK_GRASS, 2), "the lip went with its cover");
    assert_eq!(world.get(2, 21, 2), BLOCK_AIR, "a whole drift stayed");
    assert_eq!(world.get(3, 21, 3), BLOCK_SNOW, "a block of snow a player set down melted");
}
