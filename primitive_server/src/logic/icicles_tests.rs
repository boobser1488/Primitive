use super::*;
use crate::logic::falling::tests::TestWorld;
use primitive_shared::types::{BLOCK_GRASS, BLOCK_PLANKS, BLOCK_WATER};

/// A flat field with a roof of planks on posts over one corner of it --
/// an overhang whose edge runs along x = 0, roof at y 24 -- and, when
/// asked, snow lying on the roof.
fn hut(snow_on_roof: bool) -> TestWorld {
    let world = TestWorld::default();
    for x in -12..=12 {
        for z in -12..=12 {
            world.put(x, 20, z, BLOCK_GRASS);
        }
    }
    for x in -6..=0 {
        for z in -6..=6 {
            world.put(x, 24, z, BLOCK_PLANKS);
            if snow_on_roof {
                world.put(x, 25, z, BLOCK_SNOW_COVER);
            }
        }
    }
    world
}

/// A warmth that makes snow in the depth of winter and not in summer, at
/// the forty-fifth parallel -- found rather than written down, so the test
/// says what the season's line says.
fn temperate() -> (f32, f32, f32) {
    let (winter, summer) = (35.0, 15.0);
    let swing = season::seasonal_swing(Some(45.0));
    let warmth = (0..100)
        .map(|i| i as f32 / 100.0)
        .find(|&w| {
            season::falls_as_snow_with_swing(w, winter, swing)
                && !season::falls_as_snow_with_swing(w - THAW_MARGIN, summer, swing)
                && !season::falls_as_snow_with_swing(w + THAW_MARGIN, summer, swing)
        })
        .expect("a warmth that snows in winter and not in summer");
    (warmth, winter, summer)
}

fn run(icicles: &mut Icicles, world: &TestWorld, warmth: f32, day: f32, passes: usize) {
    for _ in 0..passes {
        icicles.pass(world, &[(0, 21, 0)], true, day, |_, _, _| warmth, |_| Some(45.0));
    }
}

fn hung(world: &TestWorld) -> Vec<(i32, i32, BlockId)> {
    let mut out = Vec::new();
    for x in -12..=12 {
        for z in -12..=12 {
            let here = world.get(x, 23, z);
            if is_icicle(here) {
                out.push((x, z, here));
            }
        }
    }
    out
}

#[test]
fn a_snowy_roof_grows_a_fringe_of_icicles_along_its_edge_in_winter_and_none_in_summer() {
    let (warmth, winter, summer) = temperate();
    let world = hut(true);
    run(&mut Icicles::seeded(1), &world, warmth, summer, 400);
    assert!(hung(&world).is_empty(), "icicles in July: {:?}", hung(&world));
    run(&mut Icicles::seeded(2), &world, warmth, winter, 400);
    let fringe = hung(&world);
    assert!(fringe.len() >= 8, "only {} icicles along a thirteen-block snowy edge", fringe.len());
    for &(x, z, _) in &fringe {
        // Under the roof's edges and nowhere else: the inside of a hut is
        // not an eave.
        assert!(x == 0 || x == -6 || z.abs() == 6, "an icicle at {x},{z}, inside the hut");
        assert_eq!(world.get(x, 24, z), BLOCK_PLANKS, "an icicle at {x},{z} with no roof over it");
    }
    assert!(fringe.iter().any(|&(_, _, id)| size(id) == 2), "a long frost grew no long icicle");
}

#[test]
fn a_spring_thaw_melts_every_icicle_away() {
    let (warmth, winter, summer) = temperate();
    let world = hut(true);
    run(&mut Icicles::seeded(3), &world, warmth, winter, 400);
    assert!(!hung(&world).is_empty());
    run(&mut Icicles::seeded(4), &world, warmth, summer, 400);
    assert!(hung(&world).is_empty(), "icicles outlived the thaw: {:?}", hung(&world));
    assert_eq!(world.get(0, 24, 0), BLOCK_PLANKS, "the thaw took the roof");
}

/// **Ice needs the drip**: a cold roof with no snow on it and no water near
/// it grows nothing however hard the frost.
#[test]
fn a_bare_roof_in_a_dry_frost_grows_no_icicles() {
    let (warmth, winter, _) = temperate();
    let world = hut(false);
    run(&mut Icicles::seeded(5), &world, warmth, winter, 400);
    assert!(hung(&world).is_empty(), "icicles with no water to freeze: {:?}", hung(&world));
}

/// **A waterfall's spray is water enough**: falling water beside an
/// overhang hangs it with ice, with no snow anywhere.
#[test]
fn falling_water_beside_an_overhang_hangs_it_with_ice() {
    let (warmth, winter, _) = temperate();
    let world = hut(false);
    for y in 21..=26 {
        world.put(2, y, 0, BLOCK_WATER);
    }
    run(&mut Icicles::seeded(6), &world, warmth, winter, 600);
    let near = hung(&world).into_iter().filter(|&(x, z, _)| x == 0 && z.abs() <= 2).count();
    assert!(near > 0, "no ice beside the fall");
    assert!(hung(&world).iter().all(|&(_, z, _)| z.abs() <= 2), "ice far from the fall on a bare roof");
}
