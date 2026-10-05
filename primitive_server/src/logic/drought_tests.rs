use super::*;
use crate::logic::falling::tests::TestWorld;
use primitive_shared::types::{BLOCK_STONE, BLOCK_WATER};

fn meadow() -> TestWorld {
    let world = TestWorld::default();
    for x in -20..=20 {
        for z in -20..=20 {
            world.put(x, 9, z, BLOCK_STONE);
            world.put(x, 10, z, BLOCK_GRASS);
        }
    }
    world
}

fn passes(land: &mut DroughtLand, world: &TestWorld, weather: Weather, n: usize) {
    for _ in 0..n {
        land.pass(world, &[(0, 11, 0)], weather, |_, _| Some(Biome::Plains));
    }
}

#[test]
fn a_drought_yellows_the_open_turf_and_the_rain_after_it_greens_it() {
    let world = meadow();
    world.put(0, 11, 0, BLOCK_TALL_GRASS);
    world.set_drought(1.0);
    let mut land = DroughtLand::seeded(3);
    passes(&mut land, &world, Weather::Clear, 400);
    let yellow = (-20..=20).flat_map(|x| (-20..=20).map(move |z| (x, z))).filter(|&(x, z)| world.get(x, 10, z) == BLOCK_DRY_TURF).count();
    assert!(yellow > 1200, "a full drought yellowed only {yellow} of 1681 columns");
    if world.get(0, 10, 0) == BLOCK_DRY_TURF {
        assert_eq!(world.get(0, 11, 0), BLOCK_DRY_GRASS, "the tuft stayed green on yellow turf");
    }
    world.set_drought(0.0);
    // Half a look in two greens in the rain; a thousand passes is each
    // column of this field looked at six or seven times.
    passes(&mut land, &world, Weather::Rain, 1000);
    let still = (-20..=20).flat_map(|x| (-20..=20).map(move |z| (x, z))).filter(|&(x, z)| world.get(x, 10, z) == BLOCK_DRY_TURF).count();
    assert!(still < yellow / 4, "the rain left {still} of {yellow} yellow");
}

#[test]
fn the_savannas_own_dry_turf_never_greens() {
    let world = TestWorld::default();
    for x in -20..=20 {
        for z in -20..=20 {
            world.put(x, 10, z, BLOCK_DRY_TURF);
        }
    }
    let mut land = DroughtLand::seeded(4);
    for _ in 0..300 {
        land.pass(&world, &[(0, 11, 0)], Weather::Rain, |_, _| Some(Biome::Savanna));
    }
    assert!((-20..=20).all(|x| (-20..=20).all(|z| world.get(x, 10, z) == BLOCK_DRY_TURF)));
}

#[test]
fn the_signs_crack_bare_earth_before_the_turf_goes() {
    let world = meadow();
    for x in -3..=3 {
        world.put(x, 10, 5, BLOCK_DIRT);
    }
    world.set_drought(CRACKS + 0.01);
    let mut land = DroughtLand::seeded(5);
    passes(&mut land, &world, Weather::Clear, 600);
    assert!((-3..=3).any(|x| world.get(x, 10, 5) == BLOCK_CRACKED_EARTH), "the path never cracked");
    // Barely past the signs: almost all the turf is still green.
    let yellow = (-20..=20).flat_map(|x| (-20..=20).map(move |z| (x, z))).filter(|&(x, z)| world.get(x, 10, z) == BLOCK_DRY_TURF).count();
    assert!(yellow < 100, "the first of the signs yellowed {yellow} columns");
}

#[test]
fn a_shallow_ditch_dries_and_a_deep_one_does_not() {
    let world = meadow();
    // A ditch one deep at z = 0, and one two deep at z = 6, both a line
    // seven long.
    for x in -3..=3 {
        world.put(x, 10, 0, BLOCK_WATER);
        world.put(x, 10, 6, BLOCK_WATER);
        world.put(x, 9, 6, BLOCK_WATER);
        world.put(x, 8, 6, BLOCK_STONE);
    }
    world.set_drought(1.0);
    let shallow: u32 = (-3..=3).map(|x| u32::from(primitive_shared::fluid::depth(world.get(x, 10, 0)))).sum();
    let deep: u32 = (-3..=3).map(|x| u32::from(primitive_shared::fluid::depth(world.get(x, 10, 6)))).sum();
    let mut land = DroughtLand::seeded(6);
    // Looked at hard: every column of the small square every pass.
    for _ in 0..200 {
        for x in -3..=3 {
            for z in [0, 6] {
                let _ = look(&world, (x, 11, z), Weather::Clear, 0.0, &|_, _| Some(Biome::Plains));
            }
        }
        land.pass(&world, &[], Weather::Clear, |_, _| None);
    }
    let shallow_after: u32 = (-3..=3).map(|x| u32::from(primitive_shared::fluid::depth(world.get(x, 10, 0)))).sum();
    let deep_after: u32 = (-3..=3).map(|x| u32::from(primitive_shared::fluid::depth(world.get(x, 10, 6)))).sum();
    assert!(shallow_after < shallow, "the shallow ditch kept all {shallow} eighths");
    assert_eq!(deep_after, deep, "the deep ditch lost water");
}

#[test]
fn the_shade_keeps_its_green() {
    let world = meadow();
    for x in -2..=2 {
        for z in -2..=2 {
            world.put(x, 15, z, primitive_shared::types::BLOCK_PLANKS);
        }
    }
    world.set_drought(1.0);
    let mut land = DroughtLand::seeded(7);
    passes(&mut land, &world, Weather::Clear, 500);
    assert!((-2..=2).all(|x| (-2..=2).all(|z| world.get(x, 10, z) == BLOCK_GRASS)), "the turf under a roof yellowed");
}

#[test]
fn the_same_knolls_go_first_every_time() {
    for x in -50..50 {
        for z in -50..50 {
            let at = parch_at(x, z);
            assert_eq!(at, parch_at(x, z));
            assert!((CRACKS..=DROUGHT).contains(&at));
        }
    }
}
