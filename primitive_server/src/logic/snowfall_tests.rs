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
        snow.pass(world, &[(0, 21, 0)], sky, 0.0, |_, _, _| warmth, |_| Some(45.0), |_, _| SNOW_LAYERS);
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
                let lying = world.get(x, 21, z);
                covered += usize::from(lying == BLOCK_SNOW_COVER || dig::is_snow_layer(lying));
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
            snow.pass(&world, &[(0, 21, 0)], Sky { precipitating: false, sunny }, 0.0, |_, _, _| WARM, |_| Some(45.0), |_, _| SNOW_LAYERS);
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
        let changed = snow.pass(&world, &players, sky, 0.0, |_, _, _| FREEZING, |_| Some(45.0), |_, _| SNOW_LAYERS);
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
        let changed = snow.pass(&world, &players, sky, 0.0, |_, _, _| FREEZING, |_| Some(45.0), |_, _| SNOW_LAYERS);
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
        snow.pass(&world, &[(0, 21, 0)], Sky { precipitating: true, sunny: false }, 0.0, |_, _, _| FREEZING, |_| Some(45.0), |_, _| SNOW_LAYERS);
    }
    assert_eq!(world.get(1, 21, 1), BLOCK_AIR, "the cover on a lip stayed");
    assert_eq!(world.get(1, 20, 1), dig::lowered(BLOCK_GRASS, 2), "the lip went with its cover");
    assert_eq!(world.get(2, 21, 2), BLOCK_AIR, "a whole drift stayed");
    assert_eq!(world.get(3, 21, 3), BLOCK_SNOW, "a block of snow a player set down melted");
}

/// The top of the snow in a column, in blocks: a layer's top, the cover on
/// the real top of what it lies on, or the bare ground's top.
fn snow_surface(world: &TestWorld, x: i32, z: i32) -> f32 {
    use primitive_shared::dig;
    use primitive_shared::drift::snow_floor;
    for y in (1..60).rev() {
        let block = world.get(x, y, z);
        if block == BLOCK_AIR {
            continue;
        }
        if let Some(eighths) = dig::snow_eighths(block) {
            return y as f32 + f32::from(eighths) / 8.0;
        }
        if block == BLOCK_SNOW_COVER {
            return (y - 1) as f32 + snow_floor(world.get(x, y - 1, z)).unwrap_or(1.0);
        }
        return y as f32 + snow_floor(block).unwrap_or(1.0);
    }
    0.0
}

/// A hillside rising a quarter of a block a column along x: whole turf
/// under a lip of turf, the generator's slope (`worldgen::lips`), with a
/// floor dug down here and there.
fn hillside() -> (TestWorld, impl Fn(i32) -> f32) {
    use primitive_shared::dig::{self, Side};
    let world = TestWorld::default();
    let quarters = |x: i32| (x + 2 * RADIUS) as u32;
    for x in -RADIUS..=RADIUS {
        let q = quarters(x);
        let whole = 10 + (q / 4) as i32;
        for z in -RADIUS..=RADIUS {
            for y in 10..whole {
                world.put(x, y, z, BLOCK_GRASS);
            }
            if q % 4 != 0 {
                let lip = dig::lowered(BLOCK_GRASS, (q % 4) as u8);
                let lip = if z.rem_euclid(7) == 0 {
                    dig::next_bite(lip, Side::PosY).expect("the sod comes off a lip")
                } else {
                    lip
                };
                world.put(x, whole, z, lip);
            }
        }
    }
    (world, move |x: i32| 10.0 + quarters(x) as f32 / 4.0)
}

#[test]
fn an_eight_eighths_hillside_has_no_step_between_neighbours_taller_than_the_grounds_own() {
    let (world, ground) = hillside();
    let mut snow = Snowfall::seeded(51);
    snow.hold_depth(Some(8));
    for _ in 0..40 {
        snow.pass(&world, &[(0, 30, 0)], Sky { precipitating: true, sunny: false }, 0.0, |_, _, _| FREEZING, |_| Some(45.0), |_, _| SNOW_LAYERS);
    }
    for z in -10..=10 {
        for x in -10..10 {
            let (here, next) = (snow_surface(&world, x, z), snow_surface(&world, x + 1, z));
            let step = (next - here).abs();
            let grounds = (ground(x + 1) - ground(x)).abs();
            assert!(
                step <= grounds + 1e-4,
                "the snow steps {step} between {x},{z} and the next column, where the ground steps {grounds}"
            );
        }
    }
    // Deep everywhere, not left at a cover on the lips.
    for x in -10..=10 {
        let deep = snow_surface(&world, x, 3) - ground(x);
        assert!((deep - 1.0).abs() < 1e-4, "the snow at {x} is {deep} deep, not a block");
    }
}

#[test]
fn a_long_snowfall_on_a_hillside_deepens_the_lips_as_well_as_the_whole_tops() {
    use primitive_shared::dig;
    let (world, _) = hillside();
    let mut snow = Snowfall::seeded(52);
    let sky = Sky { precipitating: true, sunny: false };
    for _ in 0..4000 {
        snow.pass(&world, &[(0, 30, 0)], sky, 0.0, |_, _, _| FREEZING, |_| Some(45.0), |_, _| SNOW_LAYERS);
    }
    let (mut lips, mut layered) = (0, 0);
    for x in -10..=10 {
        for z in -10..=10 {
            if (x + 2 * RADIUS) % 4 == 0 {
                continue;
            }
            lips += 1;
            let lying = (1..60).rev().find(|&y| world.get(x, y, z) != BLOCK_AIR).unwrap_or(0);
            layered += usize::from(dig::is_snow_layer(world.get(x, lying, z)) && dig::is_dug(world.get(x, lying - 1, z)));
        }
    }
    assert!(layered * 10 >= lips * 7, "only {layered} of {lips} lips took a layer in a long snowfall");
}

/// A hut: a floor of turf, a roof of planks over it four cells up, and
/// beside it a roof of steps and one of slabs -- all open to the sky.
fn hut() -> TestWorld {
    use primitive_shared::types::{BLOCK_PLANKS, BLOCK_THATCH_ROOF, BLOCK_THATCH_SLAB};
    let world = field(8);
    for x in -2..=2 {
        for z in -2..=2 {
            world.put(x, 25, z, BLOCK_PLANKS);
        }
    }
    for z in -2..=2 {
        world.put(3, 25, z, BLOCK_THATCH_ROOF);
        world.put(-3, 25, z, BLOCK_THATCH_SLAB);
    }
    world
}

#[test]
fn snow_lies_on_an_open_roof_and_not_under_it() {
    use primitive_shared::dig;
    let world = hut();
    let mut snow = Snowfall::seeded(53);
    run(&mut snow, &world, true, FREEZING, 3000);
    for z in -2..=2 {
        let flat = world.get(0, 26, z);
        assert!(dig::is_snow_layer(flat), "the roof of planks took no layer at z {z}: {flat:#x}");
        let step = world.get(3, 26, z);
        assert!(
            dig::snow_eighths(step).is_some_and(|e| (1..=primitive_shared::drift::ON_A_STEP).contains(&e)),
            "the roof of steps took no snow on its treads, or more than its risers hold, at z {z}: {step:#x}"
        );
        let slab = world.get(-3, 26, z);
        assert!(
            slab == BLOCK_SNOW_COVER || dig::is_snow_layer(slab),
            "the slab took no snow at z {z}: {slab:#x}"
        );
        for x in -3..=3 {
            assert_eq!(world.get(x, 21, z), BLOCK_AIR, "snow lay on the floor under the roof at {x},{z}");
        }
    }
}

#[test]
fn a_roof_over_a_fire_sheds_its_snow_and_a_cold_one_keeps_it() {
    use primitive_shared::dig;
    use primitive_shared::types::BLOCK_CAMPFIRE_LIT;
    let world = hut();
    let mut snow = Snowfall::seeded(54);
    run(&mut snow, &world, true, FREEZING, 3000);
    world.put(0, 21, 0, BLOCK_CAMPFIRE_LIT);
    // A cold, still night: nothing in the air thaws anything.
    let sky = Sky { precipitating: false, sunny: false };
    for _ in 0..3000 {
        snow.pass(&world, &[(0, 21, 0)], sky, 0.0, |_, _, _| FREEZING, |_| Some(45.0), |_, _| SNOW_LAYERS);
    }
    assert_eq!(world.get(0, 26, 0), BLOCK_AIR, "the roof over the fire kept its snow");
    assert!(dig::fallen_snow(world.get(-3, 26, 0)).is_some(), "the roof away from the fire lost its snow");
    let outside = (5..=8).filter(|&x| dig::is_snow_layer(world.get(x, 21, 0))).count();
    assert_eq!(outside, 4, "the fire under a roof melted the field outside it");
}

/// "Сделай снегопад и постепенное появление снега": the photograph's hook
/// (`PRIMITIVE_SNOW_LAYERS`, `grow_to_depth`) snows the field up to its depth
/// over a minute and a half, through every step a snowfall takes -- the
/// field bare for its first seconds, then speckled with the cover, then a
/// layer at a time -- and not in one tick. It held the depth at once, and
/// a world opened onto it was white to the horizon under a clear sky.
#[test]
fn a_snowfall_grows_the_cover_over_minutes_not_in_one_tick() {
    use primitive_shared::dig::fallen_snow;
    let world = field(RADIUS);
    let mut snow = Snowfall::seeded(53);
    snow.grow_to_depth(4);
    let sky = Sky { precipitating: false, sunny: true };
    // Half a second a step, not the tick: the growth is read off the clock,
    // not off how many passes there were, and a pass walks the whole view.
    let (mut seconds, dt) = (0.0_f32, 0.5_f32);
    let census = |world: &TestWorld| {
        let (mut bare, mut cover, mut deepest, mut full, mut columns) = (0, 0, 0u8, 0, 0);
        for x in -RADIUS..=RADIUS {
            for z in -RADIUS..=RADIUS {
                columns += 1;
                match fallen_snow(world.get(x, 21, z)) {
                    None => bare += 1,
                    Some(0) => cover += 1,
                    Some(eighths) => {
                        deepest = deepest.max(eighths);
                        full += usize::from(eighths == 4);
                    }
                }
            }
        }
        (bare, cover, deepest, full, columns)
    };
    let mut run_to = |until: f32, snow: &mut Snowfall| {
        while seconds < until {
            seconds += dt;
            if snow.due(dt) {
                snow.pass(&world, &[(0, 21, 0)], sky, 0.0, |_, _, _| WARM, |_| Some(45.0), |_, _| SNOW_LAYERS);
            }
        }
    };
    run_to(2.0, &mut snow);
    let (bare, _, deepest, _, columns) = census(&world);
    assert_eq!(bare, columns, "two seconds into the snowfall the field was already white in places");
    assert_eq!(deepest, 0);
    assert!(snow.still_growing(), "the snowfall stopped at once");

    run_to(20.0, &mut snow);
    let (bare, cover, deepest, _, columns) = census(&world);
    assert!(cover > columns / 10 && bare > columns / 10, "twenty seconds in: {cover} covered, {bare} bare of {columns}: not a speckle");
    assert_eq!(deepest, 0, "a layer twenty seconds into a snowfall");

    run_to(45.0, &mut snow);
    let (_, _, deepest, full, _) = census(&world);
    assert!((1..4).contains(&deepest), "forty-five seconds in the deepest snow is {deepest} eighths");
    assert_eq!(full, 0);

    run_to(Snowfall::grown_after(4) + 5.0, &mut snow);
    let (_, _, deepest, full, columns) = census(&world);
    assert_eq!((full, deepest), (columns, 4), "the snow never grew to the depth asked");
    assert!(!snow.still_growing(), "the snowfall is still falling on snow that has grown");
    assert_eq!(world.get(0, 20, 0), BLOCK_GRASS, "the snow took the ground");
}

/// Columns of a test field, by x and z.
type Columns = Vec<(i32, i32)>;

/// A field with two small trees on it, as offsets from the ground at `y = 20`:
/// an oak with a bare crown three cells thick hanging two cells over the
/// turf, and a fir -- needles in a cone round its trunk from the third cell
/// up, its corners open, as the generator lays one. Answers the columns under
/// each crown (the trunks' excepted).
fn grove() -> (TestWorld, Columns, Columns) {
    use primitive_shared::types::{BLOCK_FIR_LOG, BLOCK_FIR_NEEDLES, BLOCK_LOG};
    let world = field(RADIUS);
    let mut oak = Vec::new();
    for x in 8..=12 {
        for z in -2..=2 {
            for y in 23..=25 {
                world.put(x, y, z, BLOCK_LEAVES);
            }
            if (x, z) != (10, 0) {
                oak.push((x, z));
            }
        }
    }
    for y in 21..=24 {
        world.put(10, y, 0, BLOCK_LOG);
    }
    let mut fir = Vec::new();
    let (fx, fz, top): (i32, i32, i32) = (-10, 0, 29);
    for y in 22..=top {
        let radius = (1 + (top - y) / 2).min(2);
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                if (dx.abs() == radius && dz.abs() == radius && radius > 1) || (dx, dz) == (0, 0) {
                    continue;
                }
                world.put(fx + dx, y, fz + dz, BLOCK_FIR_NEEDLES);
                if !fir.contains(&(fx + dx, fz + dz)) {
                    fir.push((fx + dx, fz + dz));
                }
            }
        }
    }
    world.put(fx, top + 1, fz, BLOCK_FIR_NEEDLES);
    for y in 21..=top {
        world.put(fx, y, fz, BLOCK_FIR_LOG);
    }
    (world, oak, fir)
}

/// The snow lying on the ground at `y = 21`, as a rank: nought bare, one the
/// cover, then one more an eighth.
fn rank_at(world: &TestWorld, x: i32, z: i32) -> u8 {
    rank(world.get(x, 21, z))
}

/// **No wall at a crown's edge**: no column under a crown lies more than
/// `drift::SLUMP` eighths below a neighbour.
fn assert_no_wall(world: &TestWorld, under: &[(i32, i32)], what: &str) {
    for &(x, z) in under {
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let (here, there) = (rank_at(world, x, z), rank_at(world, x + dx, z + dz));
            if world.get(x + dx, 21, z + dz) == BLOCK_AIR && there == 0 && here == 0 {
                continue;
            }
            assert!(
                there <= here + primitive_shared::drift::SLUMP || is_leafy(world.get(x + dx, 22, z + dz)),
                "under the {what} at {x},{z} the snow stands {here} against {there} beside it: a wall"
            );
        }
    }
}

/// **A long snowfall reaches the ground under a bare oak nearly whole and
/// under a fir thinly**, and the field's edge slopes in under both: "ямы под
/// низкими кронами". The ground under every small tree was bare turf at the
/// bottom of a pit walled in white, because the walk down a column stopped at
/// the first leaf.
#[test]
fn a_long_snowfall_lies_under_a_bare_oak_nearly_whole_and_under_a_fir_thinly_with_no_wall_round_either() {
    let (world, oak, fir) = grove();
    let mut snow = Snowfall::seeded(61);
    run(&mut snow, &world, true, FREEZING, 9000);
    assert_eq!(rank_at(&world, 0, 6), SNOW_LAYERS + 1, "the open field never filled");
    let mean = |cells: &[(i32, i32)]| cells.iter().map(|&(x, z)| f32::from(rank_at(&world, x, z))).sum::<f32>() / cells.len() as f32;
    let (under_oak, under_fir) = (mean(&oak), mean(&fir));
    println!("[crowns] under the oak {under_oak:.2}, under the fir {under_fir:.2} (ranks; the field's is 9)");
    assert!(under_oak >= 6.0, "the ground under a bare oak holds {under_oak:.2} of the field's 9: a pit");
    assert!(oak.iter().all(|&(x, z)| rank_at(&world, x, z) <= 8), "the snow under the oak is as deep as the field's");
    assert!((2.0..=6.0).contains(&under_fir), "the ground under a fir holds {under_fir:.2} of the field's 9");
    let by_trunk = [(-11, 0), (-9, 0), (-10, 1), (-10, -1)];
    assert!(
        by_trunk.iter().all(|&(x, z)| (1..=4).contains(&rank_at(&world, x, z))),
        "by the fir's trunk: {:?}",
        by_trunk.map(|(x, z)| rank_at(&world, x, z))
    );
    assert_no_wall(&world, &oak, "oak");
    assert_no_wall(&world, &fir, "fir");
    for &(x, z) in oak.iter().chain(&fir) {
        assert_eq!(world.get(x, 20, z), BLOCK_GRASS, "the snow took the ground under a crown at {x},{z}");
        assert!(fir.contains(&(x, z)) || world.get(x, 22, z) == BLOCK_AIR, "snow stacked a second cell under the oak at {x},{z}");
    }
    assert_eq!(world.get(9, 26, 0), BLOCK_AIR, "snow lay on the oak's crown");
}

/// **A held depth lies under the crowns the same way** (`PRIMITIVE_SNOW_LAYERS`):
/// the photograph's snow is the snowfall's, under a tree as in the open.
#[test]
fn a_held_depth_lies_under_crowns_at_their_share_and_meets_the_field_at_their_edge() {
    let (world, oak, fir) = grove();
    for depth in [8u8, 4] {
        let mut snow = Snowfall::seeded(62);
        snow.hold_depth(Some(depth));
        for _ in 0..40 {
            snow.pass(&world, &[(0, 21, 0)], Sky { precipitating: true, sunny: false }, 0.0, |_, _, _| FREEZING, |_| Some(45.0), |_, _| SNOW_LAYERS);
        }
        assert_eq!(world.get(0, 21, 6), primitive_shared::dig::snow_layer(depth), "the field never came to {depth}");
        let oak_inside = rank_at(&world, 9, -1);
        let want_oak = (f32::from(depth) * primitive_shared::drift::THROUGH_A_BARE_CROWN).round() as u8 + 1;
        assert_eq!(oak_inside, want_oak, "{depth} eighths held: under the oak {oak_inside}");
        let by_trunk = rank_at(&world, -11, 0);
        assert!((1..=depth.saturating_sub(1).max(2)).contains(&by_trunk), "{depth} eighths held: by the fir's trunk {by_trunk}");
        assert_no_wall(&world, &oak, "oak");
        assert_no_wall(&world, &fir, "fir");
    }
}

/// "Глубина снега по сухости места": the same long winter lays a wood a whole
/// block deep and a steppe two eighths (`season::deepest_snow`) -- the field
/// split down the middle, the wood west of it and the steppe east.
#[test]
fn a_long_winter_lays_a_block_of_snow_in_a_wood_and_two_eighths_on_a_steppe() {
    use primitive_shared::worldgen::Biome;
    let world = field(RADIUS);
    let mut snow = Snowfall::seeded(9);
    let biome = |x: i32| if x < 0 { Biome::Forest } else { Biome::Steppe };
    let sky = Sky { precipitating: true, sunny: false };
    for _ in 0..20_000 {
        snow.pass(&world, &[(0, 21, 0)], sky, 0.0, |_, _, _| FREEZING, |_| Some(45.0), |x, _| {
            season::deepest_snow(biome(x))
        });
    }
    let (mut wood, mut steppe) = (0u8, 0u8);
    for x in -10..=10 {
        for z in -10..=10 {
            let eighths = primitive_shared::dig::snow_eighths(world.get(x, 21, z)).unwrap_or(0);
            if x < 0 {
                wood = wood.max(eighths);
            } else {
                assert!(eighths <= 2, "{eighths} eighths of snow on the steppe at {x},{z}");
                steppe = steppe.max(eighths);
            }
        }
    }
    assert_eq!(steppe, 2, "the steppe never got its two eighths");
    assert!(wood > 4, "the wood stopped at {wood} eighths");
}
