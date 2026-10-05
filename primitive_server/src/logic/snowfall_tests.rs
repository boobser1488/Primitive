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
    for _ in 0..passes {
        snow.pass(world, &[(0, 21, 0)], falling, 0.0, |_, _, _| warmth, |_| Some(45.0));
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

/// **A long snowfall builds layers, and a thaw takes them back down.** A
/// cover that goes on being snowed on deepens a quarter at a time
/// (`dig::is_snow_layer`), never past three quarters, and only on a whole
/// top; the thaw takes it back the same steps to the ground it lay on.
#[test]
fn a_long_snowfall_lays_layers_up_to_three_quarters_and_a_thaw_takes_them_back() {
    use primitive_shared::dig;
    let world = field(RADIUS);
    let mut snow = Snowfall::seeded(9);
    let mut deepest = 0u8;
    let mut seen = [false; 4];
    for _ in 0..12 {
        run(&mut snow, &world, true, FREEZING, 1000);
        for x in -10..=10 {
            for z in -10..=10 {
                let lying = world.get(x, 21, z);
                if dig::is_snow_layer(lying) {
                    let quarters = (dig::left(lying) * 4.0).round() as u8;
                    deepest = deepest.max(quarters);
                    seen[quarters as usize] = true;
                }
                assert_eq!(world.get(x, 20, z), BLOCK_GRASS, "the snow replaced the ground at {x},{z}");
                assert_eq!(world.get(x, 22, z), BLOCK_AIR, "snow stacked a second cell high at {x},{z}");
            }
        }
    }
    assert_eq!(deepest, 3, "a long fall never got past {deepest} quarters");
    assert!(seen[1] && seen[2], "the snow skipped a layer on its way up: {seen:?}");
    run(&mut snow, &world, false, WARM, 6000);
    for x in -10..=10 {
        for z in -10..=10 {
            assert_eq!(world.get(x, 21, z), BLOCK_AIR, "a drift outlived the thaw at {x},{z}");
        }
    }
}
