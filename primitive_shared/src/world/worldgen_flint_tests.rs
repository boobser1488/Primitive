use super::tests::count_of;
use super::*;

#[test]
fn there_is_flint_lying_about_above_ground() {
    let gen = WorldGen::new(1337);
    let found: usize = (-6..6)
        .flat_map(|cx| (-6..6).map(move |cz| (cx, cz)))
        .map(|(cx, cz)| count_of(&gen.generate_chunk(ChunkPos::new(cx, cz)), BLOCK_FLINT))
        .sum();
    assert!(found > 0, "not one nodule of flint in 144 chunks");
}

#[test]
fn there_is_more_of_it_underground_than_on_the_surface() {
    // Where it comes from: nodules weather out of rock, and a cave
    // is a cut through the rock. If the surface had as much of it,
    // there would be no reason to go down.
    let gen = WorldGen::new(4242);
    let (mut deep, mut shallow) = (0, 0);
    for cx in -4..4 {
        for cz in -4..4 {
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            for y in 0..CHUNK_SIZE_Y {
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        if chunk.get(x, y, z) != BLOCK_FLINT {
                            continue;
                        }
                        if (y as i32) <= SEA_LEVEL - 4 {
                            deep += 1;
                        } else {
                            shallow += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(deep > 0, "no flint underground at all");
    assert!(
        deep > shallow,
        "{deep} nodules below against {shallow} above -- the mines are not worth walking"
    );
}

#[test]
fn every_nodule_is_lying_on_something_with_room_over_it() {
    // The same rule the stones follow, and the one that catches a
    // scatter pass reaching into rock: flint inside a wall is
    // invisible, and flint in a one-cell crack cannot be reached.
    let gen = WorldGen::new(99);
    for (cx, cz) in [(0, 0), (5, -2), (-7, 9)] {
        let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
        for y in 1..CHUNK_SIZE_Y {
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    if chunk.get(x, y, z) != BLOCK_FLINT {
                        continue;
                    }
                    assert!(
                        crate::types::can_grow_on(BLOCK_FLINT, chunk.get(x, y - 1, z)),
                        "flint at {x},{y},{z} is resting on {}",
                        crate::types::block_name(chunk.get(x, y - 1, z))
                    );
                }
            }
        }
    }
}

#[test]
fn it_is_commonest_where_the_rock_is_bare() {
    assert!(flint_spacing(BLOCK_STONE, BLOCK_STONE) < flint_spacing(BLOCK_SAND, BLOCK_STONE));
    assert!(flint_spacing(BLOCK_SAND, BLOCK_STONE) < flint_spacing(BLOCK_GRASS, BLOCK_STONE));
    assert_eq!(
        flint_spacing(BLOCK_COBBLESTONE, BLOCK_STONE),
        flint_spacing(BLOCK_STONE, BLOCK_STONE)
    );
}

#[test]
fn a_limestone_outcrop_has_two_to_three_times_the_flint_of_any_other_rock() {
    // The mechanic in one comparison: the same bared slope, cobble
    // on top either way, and the rock under it decides. Two to
    // three times rather than "more", because less than two is a
    // difference nobody would learn from and more than three makes
    // every other cliff not worth walking.
    let over_limestone = flint_spacing(BLOCK_COBBLESTONE, BLOCK_LIMESTONE) as f64;
    for other in [BLOCK_STONE, BLOCK_GRANITE, BLOCK_SANDSTONE] {
        let ratio = flint_spacing(BLOCK_COBBLESTONE, other) as f64 / over_limestone;
        assert!(
            (2.0..=3.0).contains(&ratio),
            "limestone has {ratio:.2}x the flint of {}",
            crate::types::block_name(other)
        );
    }
    // ...and the rock only counts when the ground is bare. Turf over
    // limestone hides its nodules like turf over anything else.
    assert_eq!(
        flint_spacing(BLOCK_GRASS, BLOCK_LIMESTONE),
        flint_spacing(BLOCK_GRASS, BLOCK_STONE)
    );
}
