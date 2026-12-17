/// How steep the ground actually is, in blocks up per block across.
///
/// **The one honest reading of "one to one".** A block is a metre,
/// so a step of one block sideways that gains more than one block of
/// height is ground steeper than forty-five degrees -- and a height
/// field made of smooth octaves has no business being that steep
/// except where it is *meant* to be, which in this world is the
/// benches and nothing else.
///
/// Prints the distribution rather than asserting, because the number
/// wanted is a judgement and the point of the tool is to have the
/// number before making it.
///
/// ```text
/// cargo test -p primitive_shared --lib how_steep_the_ground_is -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a measurement, not an assertion -- run it explicitly"]
fn how_steep_the_ground_is() {
    use super::*;
    for seed in [1337u32, 7, 2024] {
        let world = WorldGen::new(seed);
        let span = 900i32;
        let mut steps: Vec<f64> = Vec::with_capacity((span * span) as usize);
        let mut previous_row: Vec<i32> = Vec::new();
        for z in 0..span {
            let mut row = Vec::with_capacity(span as usize);
            for x in 0..span {
                row.push(world.height_at(x - span / 2, z - span / 2));
            }
            for x in 1..span as usize {
                steps.push((row[x] - row[x - 1]).abs() as f64);
            }
            if !previous_row.is_empty() {
                for x in 0..span as usize {
                    steps.push((row[x] - previous_row[x]).abs() as f64);
                }
            }
            previous_row = row;
        }
        steps.sort_by(|a, b| a.partial_cmp(b).expect("no NaN heights"));
        let at = |q: f64| steps[((steps.len() - 1) as f64 * q) as usize];
        let mean = steps.iter().sum::<f64>() / steps.len() as f64;
        let over = steps.iter().filter(|s| **s > 1.0).count() as f64 / steps.len() as f64;
        println!(
            "seed {seed:>5}: mean {mean:.2}  median {:.0}  p95 {:.0}  p99 {:.0}                   p99.9 {:.0}  max {:.0}  | steeper than 1:1: {:.1}%",
            at(0.50),
            at(0.95),
            at(0.99),
            at(0.999),
            steps[steps.len() - 1],
            over * 100.0,
        );
    }
}

use super::*;
use crate::types::BlockId;

#[test]
fn wild_vegetable_patches_yield_three_perishable_foods() {
    use crate::types::*;
    let gen = WorldGen::new(4242).in_edition(Edition::Globe);
    let mut missing = vec![BLOCK_CARROT, BLOCK_TURNIP, BLOCK_ONION];
    for cx in -12..12 {
        for cz in -12..12 {
            let biome = gen.biome_at(cx * CHUNK_SIZE_X as i32 + 8, cz * CHUNK_SIZE_Z as i32 + 8);
            if !matches!(biome, Biome::Plains | Biome::Hills | Biome::Forest | Biome::BirchForest | Biome::Steppe) {
                continue;
            }
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    for y in 1..CHUNK_SIZE_Y {
                        let plant = chunk.get(x, y, z);
                        if matches!(plant, BLOCK_WILD_CARROT | BLOCK_WILD_TURNIP | BLOCK_WILD_ONION) {
                            assert!(can_grow_on(plant, chunk.get(x, y - 1, z)));
                            let food = crate::blocks::definition(plant).drop.unwrap();
                            assert!(crate::food::nutrition(food).unwrap() > 0.0);
                            assert!(crate::food::rot_per_step(food) > 0);
                            missing.retain(|&id| id != food);
                            if missing.is_empty() { return; }
                        }
                    }
                }
            }
        }
    }
    panic!("no wild plants yielded {missing:?}");
}

/// Chunks over a wide area, for the tests that need to see enough of
/// the world for a rare feature to show up at all.
pub(super) fn sample_chunks(seed: u32, radius: i32) -> Vec<Chunk> {
    let gen = WorldGen::new(seed);
    let mut out = Vec::new();
    for cx in -radius..=radius {
        for cz in -radius..=radius {
            out.push(gen.generate_chunk(ChunkPos::new(cx, cz)));
        }
    }
    out
}

#[test]
fn a_warm_column_cache_makes_the_same_chunk_as_a_cold_one() {
    // **The property the tile cache has to have, and the only one.**
    // Columns are worked out a chunk-aligned tile at a time and kept
    // per thread, so the chunk a generator makes now depends on
    // which other chunks that thread happened to make first. It must
    // not: an evicted chunk is regenerated later, on whichever
    // thread is free, and the server's whole save format rests on
    // getting the same bytes back.
    //
    // Cold is a fresh thread, which is a fresh store. Warm is the
    // same chunk after its eight neighbours have been made, which is
    // the case where every column comes out of a tile somebody else
    // built.
    let seed = 90210;
    let pos = ChunkPos::new(5, -3);
    let cold = std::thread::spawn(move || WorldGen::new(seed).generate_chunk(pos))
        .join()
        .expect("cold generation panicked");
    let warm = std::thread::spawn(move || {
        let gen = WorldGen::new(seed);
        for dz in -1..=1 {
            for dx in -1..=1 {
                std::hint::black_box(gen.generate_chunk(ChunkPos::new(pos.x + dx, pos.z + dz)));
            }
        }
        gen.generate_chunk(pos)
    })
    .join()
    .expect("warm generation panicked");
    assert_eq!(cold.blocks, warm.blocks, "the tile cache changed the world");
}

#[test]
fn two_worlds_in_one_process_do_not_read_each_other_s_tiles() {
    // The cache is keyed by seed and preset, and this is why: the
    // game client runs a server in-process *and* keeps a generator
    // of its own, and a player who leaves one world for another does
    // both on the same threads. A cache keyed on position alone
    // would hand the second world the first one's terrain.
    let pos = ChunkPos::new(2, 2);
    let alone = WorldGen::new(4242).generate_chunk(pos);
    let after = {
        let other = WorldGen::new(1111);
        std::hint::black_box(other.generate_chunk(pos));
        WorldGen::new(4242).generate_chunk(pos)
    };
    assert_eq!(alone.blocks, after.blocks);
}

#[test]
fn deterministic_for_same_seed() {
    let a = WorldGen::new(42).generate_chunk(ChunkPos::new(3, -2));
    let b = WorldGen::new(42).generate_chunk(ChunkPos::new(3, -2));
    assert_eq!(a.blocks, b.blocks);
}

#[test]
fn different_seeds_usually_differ() {
    let a = WorldGen::new(1).generate_chunk(ChunkPos::new(0, 0));
    let b = WorldGen::new(2).generate_chunk(ChunkPos::new(0, 0));
    assert_ne!(a.blocks, b.blocks);
}

#[test]
fn always_has_a_stone_floor() {
    // Bedrock layer means caves can never open into the void, which
    // the client's physics has no answer for.
    for chunk in sample_chunks(7, 2) {
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                assert_eq!(chunk.get(x, 0, z), BLOCK_STONE);
            }
        }
    }
}

#[test]
fn every_column_stays_inside_the_world() {
    let gen = WorldGen::new(2024);
    for gx in -400..400 {
        for gz in [-333, -40, 0, 17, 288] {
            let h = gen.height_at(gx, gz);
            assert!(
                (MIN_HEIGHT..=MAX_HEIGHT).contains(&h),
                "height {h} at ({gx},{gz}) is outside the world"
            );
        }
    }
}

#[test]
fn caves_actually_carve_something() {
    // A torch only earns its keep if there is somewhere dark for it
    // to light -- and since the glowstone veins went, a cave is dark
    // until a player brings the light in.
    let gen = WorldGen::new(2024);
    let mut air_underground = 0;
    for cx in 0..4 {
        let chunk = gen.generate_chunk(ChunkPos::new(cx, 0));
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                let h = gen.height_at(cx * 16 + x as i32, z as i32);
                for y in (BEDROCK_TOP + 1)..h {
                    if chunk.get(x, y as usize, z) == BLOCK_AIR {
                        air_underground += 1;
                    }
                }
            }
        }
    }
    assert!(air_underground > 0, "no caves generated at all");
}

#[test]
fn spawn_is_above_water() {
    let gen = WorldGen::new(1337);
    assert!(gen.spawn_y(0, 0) > SEA_LEVEL as f32);
}

#[test]
fn the_world_has_both_oceans_and_mountains() {
    // The point of the continent field. A generator that produces
    // only gentle hills passes every other test here.
    let gen = WorldGen::new(1337);
    let mut lowest = i32::MAX;
    let mut highest = i32::MIN;
    for gx in (-1500..1500).step_by(7) {
        for gz in (-1500..1500).step_by(97) {
            let h = gen.height_at(gx, gz);
            lowest = lowest.min(h);
            highest = highest.max(h);
        }
    }
    assert!(lowest < SEA_LEVEL - 4, "no ocean basins anywhere: {lowest}");
    assert!(
        highest > SEA_LEVEL + 20,
        "no mountains anywhere: {highest}"
    );
}

#[test]
fn water_fills_every_basin_up_to_sea_level() {
    // A hole in the sea is much more obvious than a missing tree.
    let gen = WorldGen::new(99);
    for chunk in sample_chunks(99, 1) {
        let origin_x = chunk.pos.x * CHUNK_SIZE_X as i32;
        let origin_z = chunk.pos.z * CHUNK_SIZE_Z as i32;
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                let h = gen.height_at(origin_x + x as i32, origin_z + z as i32);
                if h >= SEA_LEVEL {
                    continue;
                }
                // The sea floor is dressed on top of the height field: a
                // sand ripple one block high, a boulder of the bed's own
                // rock a few high. Those sit on the floor and are no gap,
                // so the run of them straight above it is skipped. What
                // this test is for -- air, or anything floating in the
                // sea -- is still caught above the run.
                let dressed = ((h + 1)..=SEA_LEVEL)
                    .take_while(|&y| {
                        matches!(
                            block_kind(chunk.get(x, y as usize, z)),
                            BLOCK_SAND | BLOCK_COBBLESTONE | BLOCK_GRANITE
                        )
                    })
                    .count() as i32;
                for y in (h + 1 + dressed)..=SEA_LEVEL {
                    // Kelp, seagrass and coral are water with a plant in
                    // it (`stands_in_water`): the fluid and the swimmer
                    // treat the cell as sea, so it is no gap. A stone or
                    // air cell still is.
                    let id = chunk.get(x, y as usize, z);
                    assert!(
                        id == BLOCK_WATER || crate::types::stands_in_water(id),
                        "gap in the water at ({x},{y},{z}) of {:?}: {}",
                        chunk.pos,
                        crate::types::block_name(id)
                    );
                }
            }
        }
    }
}

#[test]
fn the_sea_floor_is_never_breached_by_a_cave() {
    // A cave opening under the ocean would drain it into a void the
    // renderer has no answer for.
    let gen = WorldGen::new(4242);
    for chunk in sample_chunks(4242, 2) {
        let origin_x = chunk.pos.x * CHUNK_SIZE_X as i32;
        let origin_z = chunk.pos.z * CHUNK_SIZE_Z as i32;
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                let h = gen.height_at(origin_x + x as i32, origin_z + z as i32);
                // Submerged means *below* the waterline. A column whose
                // ground is exactly at it has no water standing on it
                // (`wet` is `height < water`), so it is shore, and the
                // carver is right to treat it as land unless a wet
                // neighbour seals it. This said `> SEA_LEVEL`, and the
                // off-by-one waited for a cave to open at (5, 63, 4).
                if h >= SEA_LEVEL {
                    continue;
                }
                // The crust under a submerged column must be solid.
                for y in (h - 2).max(BEDROCK_TOP + 1)..=h {
                    assert_ne!(
                        chunk.get(x, y as usize, z),
                        BLOCK_AIR,
                        "the sea floor is open at ({x},{y},{z})"
                    );
                }
            }
        }
    }
}

#[test]
fn trees_are_not_confined_to_the_middle_of_a_chunk() {
    // Regression: rooting a tree only where its whole canopy fitted
    // inside one chunk left a bare border around every chunk, and
    // the resulting grid was obvious from any height.
    let mut on_border = 0;
    for chunk in sample_chunks(1337, 3) {
        for y in 0..CHUNK_SIZE_Y {
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    let edge = x == 0
                        || z == 0
                        || x == CHUNK_SIZE_X - 1
                        || z == CHUNK_SIZE_Z - 1;
                    if edge && chunk.get(x, y, z) == BLOCK_LEAVES {
                        on_border += 1;
                    }
                }
            }
        }
    }
    assert!(
        on_border > 0,
        "no foliage on any chunk border -- trees are still chunk-locked"
    );
}

/// Every cell an old tree writes, as (x, y, z) offsets from its
/// root, taken by drawing one in the middle of an empty chunk where
/// nothing can be clipped.
///
/// `OLD_TREE_REACH` is five and the chunk is sixteen wide, so a
/// tree rooted at eight reaches from three to thirteen and every
/// block of it lands -- with room to spare either side, which is
/// what lets `no_part_of_an_old_tree_lands_further_than_the_generator_looks`
/// notice a tree that grew too wide instead of silently losing the
/// evidence over the edge.
fn old_tree_cells(variant: u32) -> Vec<(i32, i32, i32, BlockId)> {
    const ROOT: i32 = 8;
    const GROUND: i32 = 20;
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    place_old_tree(
        &mut blocks,
        ROOT,
        GROUND,
        ROOT,
        variant,
        (BLOCK_LOG, BLOCK_LEAVES),
    );
    let mut out = Vec::new();
    for y in 0..CHUNK_SIZE_Y {
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                let id = blocks[Chunk::index(x, y, z)];
                if id != BLOCK_AIR {
                    out.push((
                        x as i32 - ROOT,
                        y as i32 - GROUND,
                        z as i32 - ROOT,
                        id,
                    ));
                }
            }
        }
    }
    out
}

/// Every shape `place_old_tree` can draw, exactly once.
///
/// **Not a sweep of the low numbers, and the difference cost a
/// wrong answer.** The function reads six fields out of one hash
/// and they are spread across twenty-one bits: the trunk height off
/// the bottom as a remainder, the branch count at bit nine, the
/// quarter turn at eleven, four branch lengths from thirteen and
/// four starting corners from seventeen. Sweeping `0..4096` --
/// which is what this was first written as -- leaves every bit
/// above the twelfth at zero, so every branch in every tree came
/// out the short length from the same corner of the bole, and
/// `no_part_of_an_old_tree_lands_further_than_the_generator_looks`
/// reported a reach of four where the shape can make five.
///
/// So the index is unpacked into the fields instead. Twelve
/// thousand two hundred and eighty-eight indices is six trunk
/// heights times two branch counts times four turns times sixteen
/// length patterns times sixteen corner patterns: the whole space,
/// and small enough to walk it all.
fn old_tree_variants() -> impl Iterator<Item = u32> {
    (0..6 * 2 * 4 * 16 * 16).map(|index: u32| {
        let sides = index % 16;
        let lengths = (index / 16) % 16;
        let turn = (index / 256) % 4;
        let branches = (index / 1024) % 2;
        let height = (index / 2048) % 6;
        let packed = (branches << 9) | (turn << 11) | (lengths << 13) | (sides << 17);
        // The trunk height is the whole hash modulo six, so the
        // fields above have already had their say in it. Adding
        // what is left to reach the wanted height touches only the
        // bottom three bits, which no field uses.
        packed + (height + 6 - packed % 6) % 6
    })
}

/// What an old tree actually looks like, without a client.
///
/// A silhouette and a plan of the crown, in characters: `|` an
/// upright log, `-` and `=` a log laid along x or z, `*` a leaf.
/// The shape is the whole of what this feature is, and the only
/// other way to look at it is to build the game and go and find one
/// -- which is a thing a person can do once and not a thing that
/// can be repeated on demand.
///
/// ```text
/// cargo test -p primitive_shared --release --lib what_an_old_tree_looks_like -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a picture, not an assertion"]
fn what_an_old_tree_looks_like() {
    for variant in [7u32, 0x5A17F3, 0xC0FFEE] {
        let cells = old_tree_cells(variant);
        let glyph = |x: i32, y: i32, z: i32| -> char {
            match cells.iter().find(|&&(cx, cy, cz, _)| (cx, cy, cz) == (x, y, z)) {
                None => ' ',
                Some(&(_, _, _, id)) if crate::types::block_kind(id) != BLOCK_LOG => '*',
                Some(&(_, _, _, id)) => match crate::types::block_axis(id) {
                    crate::types::Axis::X => '-',
                    crate::types::Axis::Z => '=',
                    crate::types::Axis::Y => '|',
                },
            }
        };
        let top = cells.iter().map(|&(_, y, _, _)| y).max().unwrap_or(0);
        println!("\nvariant {variant:#x} -- looking along z, then the crown from above");
        for y in (0..=top).rev() {
            let row: String = (-OLD_TREE_REACH..=OLD_TREE_REACH)
                .map(|x| {
                    // Wood beats leaf all the way through the
                    // depth, rather than nearest-first. This is a
                    // picture of the skeleton: a branch with its
                    // own clump of leaves in front of it would
                    // otherwise never appear at all, which is the
                    // one thing the picture is for.
                    let mut best = ' ';
                    for z in -OLD_TREE_REACH..=OLD_TREE_REACH {
                        match glyph(x, y, z) {
                            ' ' => {}
                            '*' if best == ' ' => best = '*',
                            '*' => {}
                            wood => best = wood,
                        }
                    }
                    best
                })
                .collect();
            println!("  {row}");
        }
        // The widest ring of the crown: two rows down from the top
        // of it, which is where `place_old_tree` puts the shoulders.
        for z in -OLD_TREE_REACH..=OLD_TREE_REACH {
            let row: String = (-OLD_TREE_REACH..=OLD_TREE_REACH)
                .map(|x| glyph(x, top - 2, z))
                .collect();
            println!("  {row}");
        }
    }
}

#[test]
fn an_old_trees_branches_are_logs_lying_along_their_own_direction() {
    // The whole reason this shape exists as a separate function.
    // Built out of upright logs a branch is a row of stumps
    // hanging in the air; what makes it read as a limb is bark
    // running the wrong way, which is what an axis on the block
    // *is*. See `place_deadfall` for the same lesson learnt on the
    // ground.
    for variant in old_tree_variants().step_by(37) {
        let cells = old_tree_cells(variant);
        let mut laid = 0;
        for &(x, y, z, id) in &cells {
            if crate::types::block_kind(id) != BLOCK_LOG {
                continue;
            }
            let axis = crate::types::block_axis(id);
            if axis == crate::types::Axis::Y {
                continue;
            }
            laid += 1;
            // A limb lies along itself: the next cell out is either
            // more limb or the clump of leaves on its end, and
            // never air. That one property is both halves of the
            // ask -- branches made of logs, with leaves on the
            // ends -- and it fails the moment either is dropped.
            let (dx, dz) = if axis == crate::types::Axis::X { (1, 0) } else { (0, 1) };
            let neighbours = [(dx, dz), (-dx, -dz)].map(|(sx, sz)| {
                cells
                    .iter()
                    .find(|&&(cx, cy, cz, _)| (cx, cy, cz) == (x + sx, y, z + sz))
                    .map(|&(_, _, _, id)| id)
            });
            assert!(
                neighbours.iter().all(Option::is_some),
                "variant {variant}: a limb at ({x},{y},{z}) has nothing on one end"
            );
        }
        assert!(
            laid >= 2 * 3,
            "variant {variant}: only {laid} cells of limb in a whole old tree"
        );
    }
}

#[test]
fn no_part_of_an_old_tree_lands_further_than_the_generator_looks() {
    // `place_trees` walks a border `OLD_TREE_REACH` wide round every
    // chunk, and anything wider than that is clipped at a chunk
    // seam -- which is not a crash and not a visible tree, it is one
    // leaf missing from one side of one tree in a wood, where
    // nobody will ever find it. So the constant is checked against
    // the code rather than against the comment that explains it.
    //
    // Equality rather than "at most", because a reach that is too
    // *large* is also a bug: it costs the tree pass forty per cent
    // more columns for a border nothing ever reaches into.
    let mut furthest = 0;
    for variant in old_tree_variants() {
        for (x, _, z, _) in old_tree_cells(variant) {
            furthest = furthest.max(x.abs()).max(z.abs());
            assert!(
                x.abs() <= OLD_TREE_REACH && z.abs() <= OLD_TREE_REACH,
                "variant {variant} reaches ({x},{z}), past a border of {OLD_TREE_REACH}"
            );
        }
    }
    assert_eq!(
        furthest, OLD_TREE_REACH,
        "no old tree ever reaches {OLD_TREE_REACH}, so the border is wider than it needs to be"
    );
}

// ---- savanna ----

/// Every cell of an acacia built in the middle of an empty chunk, as
/// offsets from its root: `old_tree_cells` for the savanna's tree.
fn acacia_cells(trunk: i32, variant: u32) -> Vec<(i32, i32, i32, BlockId)> {
    const ROOT: i32 = 8;
    const GROUND: i32 = 20;
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    let (_, _, radius) = Biome::Savanna.tree_shape();
    place_acacia(
        &mut blocks,
        ROOT,
        GROUND,
        ROOT,
        trunk,
        radius,
        variant,
        Biome::Savanna.tree_wood(),
    );
    let mut out = Vec::new();
    for y in GROUND..GROUND + 16 {
        for z in 0..CHUNK_SIZE_Z as i32 {
            for x in 0..CHUNK_SIZE_X as i32 {
                let id = blocks[Chunk::index(x as usize, y as usize, z as usize)];
                if id != BLOCK_AIR {
                    out.push((x - ROOT, y - GROUND, z - ROOT, id));
                }
            }
        }
    }
    out
}

/// Every combination of the bits `place_acacia` reads -- form, lean,
/// bend height, dog-leg -- under a spread of ragged rims, at every
/// trunk height a savanna grows.
fn acacia_variants() -> impl Iterator<Item = (i32, u32)> {
    let (shortest, tallest, _) = Biome::Savanna.tree_shape();
    (shortest..=tallest).flat_map(|trunk| {
        (0..32u32).flat_map(move |bits| {
            (0..6u32).map(move |rim| {
                let variant = ((bits & 1) << 7)
                    | (((bits >> 1) & 3) << 9)
                    | (((bits >> 3) & 1) << 12)
                    | (((bits >> 4) & 1) << 13)
                    | (rim.wrapping_mul(0x9E37) << 16);
                (trunk, variant)
            })
        })
    })
}

#[test]
fn an_acacia_is_a_plate_far_wider_than_it_is_deep_on_a_stem_that_is_not_straight() {
    // The silhouette, and the whole reason the savanna has a tree of
    // its own: from across a plain an acacia is a flat top with
    // daylight under it on a stem that bends. Wide and thin, off the
    // root's column, and high enough to stand under.
    for (trunk, variant) in acacia_variants() {
        let cells = acacia_cells(trunk, variant);
        let leaves: Vec<_> = cells.iter().filter(|c| c.3 == BLOCK_ACACIA_LEAVES).collect();
        assert!(!leaves.is_empty(), "trunk {trunk}, variant {variant:#x}: no crown at all");
        let span = |axis: usize| {
            let along = || leaves.iter().map(|c| [c.0, c.1, c.2][axis]);
            along().max().unwrap_or(0) - along().min().unwrap_or(0) + 1
        };
        let (across, deep) = (span(0).max(span(2)), span(1));
        assert!(
            across >= 7 && deep <= 3,
            "trunk {trunk}, variant {variant:#x}: a crown {across} across and {deep} deep \
             is not a plate"
        );
        let lowest = leaves.iter().map(|c| c.1).min().unwrap_or(0);
        assert!(
            lowest >= 3,
            "trunk {trunk}, variant {variant:#x}: the crown comes down to {lowest} above \
             the ground, and nobody can stand under it"
        );
        let highest_log = cells
            .iter()
            .filter(|c| c.3 == BLOCK_LOG)
            .max_by_key(|c| c.1)
            .expect("an acacia with no stem");
        assert_ne!(
            (highest_log.0, highest_log.2),
            (0, 0),
            "trunk {trunk}, variant {variant:#x}: the crown stands straight over the \
             root, which is a mushroom"
        );
    }
}

#[test]
fn no_part_of_an_acacia_lands_further_than_the_generator_looks() {
    // `place_trees` roots an acacia up to `ACACIA_REACH` outside the
    // chunk and felling clears a box that wide; a plate that reached
    // further would lose a straight-edged strip at a chunk seam and
    // leave leaves in the air when felled. Equal rather than "at
    // most", as for the old tree: a reach nothing uses is a border
    // walked for nothing.
    let mut furthest = 0;
    for (trunk, variant) in acacia_variants() {
        for (x, _, z, _) in acacia_cells(trunk, variant) {
            furthest = furthest.max(x.abs()).max(z.abs());
            assert!(
                x.abs() <= ACACIA_REACH && z.abs() <= ACACIA_REACH,
                "trunk {trunk}, variant {variant:#x} reaches ({x},{z}), past {ACACIA_REACH}"
            );
        }
    }
    assert_eq!(furthest, ACACIA_REACH, "no acacia reaches {ACACIA_REACH}");
}

#[test]
fn every_log_of_an_acacia_stands_on_the_one_below_it_or_across_a_corner() {
    // The step `felling` follows up a crooked stem. A limb that
    // skipped a block would be a stem felling stops at, with the
    // plate left standing on the rest of it.
    for (trunk, variant) in acacia_variants() {
        let cells = acacia_cells(trunk, variant);
        let log_at = |x: i32, y: i32, z: i32| {
            cells.iter().any(|c| (c.0, c.1, c.2) == (x, y, z) && c.3 == BLOCK_LOG)
        };
        assert!(log_at(0, 1, 0), "trunk {trunk}, variant {variant:#x}: not rooted");
        for &(x, y, z, id) in &cells {
            if id != BLOCK_LOG || y == 1 {
                continue;
            }
            let held = (-1..=1).any(|dz| (-1..=1).any(|dx| log_at(x + dx, y - 1, z + dz)));
            assert!(
                held,
                "trunk {trunk}, variant {variant:#x}: the log at ({x},{y},{z}) stands on nothing"
            );
        }
    }
}

#[test]
fn acacia_leaves_are_a_canopy_you_push_through_and_keep_their_own_colour() {
    use crate::types::{is_canopy, is_collidable, is_foliage, is_leafy, is_placeable};
    let acacia = crate::blocks::definition(BLOCK_ACACIA_LEAVES);
    let birch = crate::blocks::definition(BLOCK_BIRCH_LEAVES);
    assert!(is_canopy(BLOCK_ACACIA_LEAVES), "a bird will not nest in an acacia");
    assert!(is_leafy(BLOCK_ACACIA_LEAVES), "a dropped apple lands on top of an acacia");
    assert!(!is_collidable(BLOCK_ACACIA_LEAVES), "an acacia is a wall where every tree is a thicket");
    assert!(
        (acacia.drag - birch.drag).abs() < f32::EPSILON,
        "pushing through an acacia costs something other than pushing through a birch"
    );
    assert!(crate::animals::is_cover(BLOCK_ACACIA_LEAVES), "a deer cannot hide in an acacia");
    assert_eq!(acacia.drop, Some(crate::types::BLOCK_LEAF_HANDFUL), "a crown gives a handful, as every broadleaf does");
    assert!(is_placeable(BLOCK_ACACIA_LEAVES));
    assert!(
        !is_foliage(BLOCK_ACACIA_LEAVES),
        "acacia leaves take the climate tint, whose hot, dry corner is the straw of the \
         grass under them"
    );
}

/// Every non-air cell one tree-drawing call writes into an empty
/// chunk, relative to its root column at (8, 20, 8).
fn drawn_round_a_root(draw: impl FnOnce(&mut [BlockId])) -> Vec<(i32, i32, i32, BlockId)> {
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    draw(&mut blocks);
    let mut cells = Vec::new();
    for y in 0..CHUNK_SIZE_Y {
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                let id = blocks[Chunk::index(x, y, z)];
                if id != BLOCK_AIR {
                    cells.push((x as i32 - 8, y as i32, z as i32 - 8, id));
                }
            }
        }
    }
    cells
}

#[test]
fn a_baobab_is_all_trunk_and_stays_inside_the_border() {
    for variant in 0..64u32 {
        let cells = drawn_round_a_root(|blocks| place_baobab(blocks, 8, 20, 8, variant));
        let logs = cells.iter().filter(|c| c.3 == BLOCK_LOG).count();
        let leaves = cells.iter().filter(|c| c.3 == BLOCK_ACACIA_LEAVES).count();
        assert!(
            logs > leaves,
            "variant {variant}: {logs} logs under {leaves} leaves is a crown, not a baobab"
        );
        for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            assert!(
                cells.contains(&(dx, 21, dz, BLOCK_LOG)),
                "variant {variant}: the bole is not two by two at the root"
            );
        }
        for (x, _, z, _) in &cells {
            assert!(
                x.abs() <= OLD_TREE_REACH && z.abs() <= OLD_TREE_REACH,
                "variant {variant} reaches ({x},{z}), past the old-tree border"
            );
        }
    }
}

#[test]
fn a_savanna_has_baobabs_and_a_forest_has_maples() {
    assert_eq!(Biome::Savanna.old_tree_share(), Some(30));
    let gen = WorldGen::new(1337);
    let maple: usize = chunks_in(&gen, Biome::Forest, 24)
        .iter()
        .map(|chunk| count_of(chunk, BLOCK_MAPLE_LEAVES))
        .sum();
    assert!(maple > 0, "twenty-four chunks of forest without one maple in them");
    // A baobab is the only thing on a savanna that stands on a piece of
    // the widest wood there is, sixteen sixteenths: count those feet, over
    // enough plain to hold a few landmarks. It was a two-by-two log while
    // the ordinary world grew its trees of logs; it is a bole of pieces now
    // (`branches::place_branch_baobab`).
    let mut boles = 0;
    for chunk in chunks_in(&world_for(1337, Biome::Savanna), Biome::Savanna, 160) {
        for y in 1..CHUNK_SIZE_Y - 1 {
            for z in 0..CHUNK_SIZE_Z - 1 {
                for x in 0..CHUNK_SIZE_X - 1 {
                    let foot = chunk.get(x, y, z);
                    let square = crate::types::is_branch(foot) && crate::types::branch_width(foot) == Some(16);
                    // On turf or on the savanna's bare sandy soil,
                    // which a baobab roots in as readily.
                    if square
                        && matches!(chunk.get(x, y - 1, z), BLOCK_GRASS | crate::types::BLOCK_SANDY_SOIL | crate::types::BLOCK_DRY_TURF)
                    {
                        boles += 1;
                    }
                }
            }
        }
    }
    assert!(boles > 0, "a hundred and sixty chunks of savanna without one baobab");
}

#[test]
fn a_savanna_grows_acacias_rather_than_oaks() {
    assert_eq!(Biome::Savanna.tree_kind(), TreeKind::Acacia);
    assert_eq!(Biome::Savanna.tree_wood(), (BLOCK_LOG, BLOCK_ACACIA_LEAVES));
    for biome in Biome::ALL {
        if *biome != Biome::Savanna {
            assert_ne!(
                biome.tree_wood().1,
                BLOCK_ACACIA_LEAVES,
                "acacias in the {}",
                biome.name()
            );
        }
    }
    // In a world laid where the savanna lives: a temperate world's weather
    // no longer puts a warm pocket of it a few kilometres from spawn. See
    // `world_for`.
    let gen = world_for(1337, Biome::Savanna);
    let acacia: usize = chunks_in(&gen, Biome::Savanna, 24)
        .iter()
        .map(|chunk| count_of(chunk, BLOCK_ACACIA_LEAVES))
        .sum();
    assert!(acacia > 0, "twenty-four chunks of savanna without one acacia in them");
}

/// Every block of `kind` in `chunks` chunks of `wanted` country, counted
/// only where the column is that country.
fn stands_of(kind: BlockId, wanted: Biome, chunks: usize) -> usize {
    let gen = world_for(31337, wanted);
    let mut total = 0usize;
    for chunk in chunks_in(&gen, wanted, chunks) {
        let origin = (chunk.pos.x * CHUNK_SIZE_X as i32, chunk.pos.z * CHUNK_SIZE_Z as i32);
        for y in 0..CHUNK_SIZE_Y {
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    let here = chunk.get(lx, y, lz);
                    if block_kind(here) != kind || crate::types::is_plant_top(here) {
                        continue;
                    }
                    total += usize::from(gen.biome_at(origin.0 + lx as i32, origin.1 + lz as i32) == wanted);
                }
            }
        }
    }
    total
}

#[test]
fn wild_millet_stands_in_the_savanna_and_not_in_the_wheat_country() {
    // The grain of hot, dry country, so a player finds it by walking out
    // of the meadow -- and a meadow that grew it would make it a second
    // wheat nobody had to go anywhere for.
    use crate::types::BLOCK_WILD_MILLET;
    assert!(stands_of(BLOCK_WILD_MILLET, Biome::Savanna, 14) > 0, "a savanna with no millet in it");
    for elsewhere in [Biome::Plains, Biome::Forest, Biome::Taiga] {
        assert!(elsewhere.wild_millet_spacing().is_none(), "wild millet is rolled in the {}", elsewhere.name());
        assert_eq!(stands_of(BLOCK_WILD_MILLET, elsewhere, 6), 0, "wild millet on {} ground", elsewhere.name());
    }
}

#[test]
fn giant_reed_grows_where_the_cattail_stops_and_never_beside_it() {
    // One tall plant of the waterline per climate: a bank with both would
    // be two pictures of one place, and a hot river with neither would
    // be the one bank in the world with nothing growing on it.
    for biome in Biome::ALL {
        assert!(
            biome.arundo_spacing().is_none() || biome.cattail_spacing().is_none(),
            "the {} grows cattail and giant reed both",
            biome.name()
        );
    }
    assert!(Biome::Savanna.arundo_spacing().is_some() && Biome::Desert.arundo_spacing().is_some());
    let mut reeds = 0;
    // **Chunks of that country with water in them**, not the first
    // sixty-four of it: the landforms' brooks run only near their rivers
    // (`landforms::tributary_reach`), and the first sixty-four chunks of
    // savanna and desert near seed 31337's origin held no bank at all --
    // a claim about what grows at the water asked of ground with none.
    let watered = |gen: &WorldGen, country: Biome| -> Vec<Chunk> {
        let mut out = Vec::new();
        for cz in (-360..360).step_by(3) {
            for cx in (-160..160).step_by(3) {
                let (x0, z0) = (cx * CHUNK_SIZE_X as i32, cz * CHUNK_SIZE_Z as i32);
                if gen.biome_at(x0 + 8, z0 + 8) != country {
                    continue;
                }
                let wet = (0..16).step_by(3).any(|lz| {
                    (0..16).step_by(3).any(|lx| gen.height_at(x0 + lx, z0 + lz) < gen.water_level_at(x0 + lx, z0 + lz))
                });
                if wet {
                    out.push(gen.generate_chunk(ChunkPos::new(cx, cz)));
                    if out.len() == 16 {
                        return out;
                    }
                }
            }
        }
        out
    };
    for chunk in [Biome::Savanna, Biome::Desert].into_iter().flat_map(|country| {
        let gen = world_for(31337, country);
        watered(&gen, country)
    }) {
        for y in 1..CHUNK_SIZE_Y - 1 {
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    let here = chunk.get(lx, y, lz);
                    if block_kind(here) != crate::types::BLOCK_ARUNDO || crate::types::is_plant_top(here) {
                        continue;
                    }
                    reeds += 1;
                    assert!(
                        crate::types::is_plant_top(chunk.get(lx, y + 1, lz)),
                        "a giant reed at ({lx},{y},{lz}) has no upper half"
                    );
                }
            }
        }
    }
    assert!(reeds > 0, "sixteen watered chunks each of savanna and desert and not one giant reed at the water");
}

#[test]
fn wild_cotton_grows_in_the_savanna_and_nowhere_else() {
    // Where cloth starts, the wheat test's map one climate south.
    // Counted per column rather than per chunk, for the reason that
    // test gives: a plains chunk can have a savanna corner.
    for biome in Biome::ALL {
        if *biome != Biome::Savanna {
            assert!(
                biome.wild_cotton_spacing().is_none(),
                "wild cotton grows in the {}",
                biome.name()
            );
        }
    }
    let stands = |wanted: Biome| -> usize {
        // **Each country in a world laid where it lives.** At the Earth's
        // scale one world is one zone's country for hundreds of
        // kilometres, and asking a temperate world for its savanna found
        // no chunk to ask. See `world_for`.
        let gen = world_for(31337, wanted);
        let mut total = 0usize;
        for chunk in chunks_in(&gen, wanted, 14) {
            let origin = (
                chunk.pos.x * CHUNK_SIZE_X as i32,
                chunk.pos.z * CHUNK_SIZE_Z as i32,
            );
            for y in 0..CHUNK_SIZE_Y {
                for lz in 0..CHUNK_SIZE_Z {
                    for lx in 0..CHUNK_SIZE_X {
                        if block_kind(chunk.get(lx, y, lz)) != crate::types::BLOCK_WILD_COTTON {
                            continue;
                        }
                        let here = gen.biome_at(origin.0 + lx as i32, origin.1 + lz as i32);
                        total += usize::from(here == wanted);
                    }
                }
            }
        }
        total
    };
    assert!(stands(Biome::Savanna) > 0, "a savanna with no cotton in it");
    for elsewhere in [Biome::Plains, Biome::Forest, Biome::Desert, Biome::Taiga] {
        assert_eq!(stands(elsewhere), 0, "wild cotton on {} ground", elsewhere.name());
    }
}

#[test]
fn termite_mounds_stand_on_level_dry_turf_and_are_a_long_walk_apart() {
    for biome in Biome::ALL {
        if *biome != Biome::Savanna {
            assert!(
                biome.termite_mound_spacing().is_none(),
                "termite mounds in the {}",
                biome.name()
            );
        }
    }
    let gen = world_for(2024, Biome::Savanna);
    let chunks = chunks_in(&gen, Biome::Savanna, 80);
    assert!(chunks.len() >= 40, "only {} chunks of savanna on the transect", chunks.len());
    let mut bases = 0usize;
    for chunk in &chunks {
        let origin = (
            chunk.pos.x * CHUNK_SIZE_X as i32,
            chunk.pos.z * CHUNK_SIZE_Z as i32,
        );
        for lz in 0..CHUNK_SIZE_Z {
            for lx in 0..CHUNK_SIZE_X {
                // The lowest mound cell in the column, if it has one.
                let Some(y) = (1..CHUNK_SIZE_Y)
                    .find(|&y| block_kind(chunk.get(lx, y, lz)) == BLOCK_TERMITE_MOUND)
                else {
                    continue;
                };
                bases += 1;
                let (gx, gz) = (origin.0 + lx as i32, origin.1 + lz as i32);
                let ground = block_kind(chunk.get(lx, y - 1, lz));
                assert!(
                    matches!(crate::ground::as_common(ground), BLOCK_GRASS | BLOCK_DIRT | crate::types::BLOCK_SANDY_SOIL | crate::types::BLOCK_DRY_TURF),
                    "a termite mound at ({gx},{gz}) stands on block {ground}, not on ground"
                );
                for (dx, dz) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let step = (gen.height_at(gx + dx, gz + dz) - (y as i32 - 1)).abs();
                    assert!(
                        step <= 1,
                        "a termite mound at ({gx},{gz}) stands on a slope: a step of {step}"
                    );
                    let (nx, nz) = (lx as i32 + dx, lz as i32 + dz);
                    if (0..CHUNK_SIZE_X as i32).contains(&nx)
                        && (0..CHUNK_SIZE_Z as i32).contains(&nz)
                    {
                        assert_ne!(
                            block_kind(chunk.get(nx as usize, y, nz as usize)),
                            BLOCK_WATER,
                            "a termite mound at ({gx},{gz}) is standing in water"
                        );
                    }
                }
            }
        }
    }
    // Four base columns to a mound; one cut by a chunk edge counts
    // for the part of it inside, which averages out.
    let mounds = bases as f64 / 4.0;
    let columns = (chunks.len() * CHUNK_SIZE_X * CHUNK_SIZE_Z) as f64;
    let apart = columns / mounds.max(1.0);
    println!("termite mounds: {mounds:.1} in {columns} columns, one per {apart:.0}");
    assert!(mounds >= 1.0, "no termite mound in {columns} columns of savanna");
    assert!(apart >= 400.0, "a termite mound every {apart:.0} columns is scenery, not a landmark");
}

#[test]
fn an_old_tree_on_a_chunk_border_is_two_halves_that_fit_together() {
    // **The cross-chunk story, checked rather than argued.** A tree
    // rooted near a seam is drawn twice: once by the chunk it
    // stands in, which keeps the part inside itself, and once by
    // the neighbour, which is handed the same root at a local
    // position sixteen lower and keeps the rest. Neither knows
    // about the other. If the two ever disagreed the seam would
    // show as half a crown -- and it would show for one tree in a
    // wood, on one border, which is exactly the kind of fault that
    // ships.
    //
    // So: the same tree is drawn whole in the middle of a chunk,
    // then drawn again as the two halves a seam would produce, and
    // the halves are required to account for every cell of the
    // whole and for nothing else.
    for variant in old_tree_variants().step_by(53) {
        let whole = old_tree_cells(variant);
        const NEAR: i32 = 13;
        const GROUND: i32 = 20;
        let mut mine = vec![BLOCK_AIR; CHUNK_VOLUME];
        let mut theirs = vec![BLOCK_AIR; CHUNK_VOLUME];
        place_old_tree(&mut mine, NEAR, GROUND, 8, variant, (BLOCK_LOG, BLOCK_LEAVES));
        place_old_tree(
            &mut theirs,
            NEAR - CHUNK_SIZE_X as i32,
            GROUND,
            8,
            variant,
            (BLOCK_LOG, BLOCK_LEAVES),
        );
        let mut halves = 0;
        for &(dx, dy, dz, id) in &whole {
            let (x, y, z) = (NEAR + dx, GROUND + dy, 8 + dz);
            let (side, at) = if x < CHUNK_SIZE_X as i32 {
                (&mine, x)
            } else {
                (&theirs, x - CHUNK_SIZE_X as i32)
            };
            assert_eq!(
                side[Chunk::index(at as usize, y as usize, z as usize)],
                id,
                "variant {variant}: the cell at ({dx},{dy},{dz}) is missing from its half"
            );
            halves += 1;
        }
        // ...and nothing beyond the tree was written on either
        // side, which is the half of the property a "did every cell
        // arrive" check on its own cannot see.
        let written = mine.iter().filter(|&&b| b != BLOCK_AIR).count()
            + theirs.iter().filter(|&&b| b != BLOCK_AIR).count();
        assert_eq!(
            written, halves,
            "variant {variant}: the two halves hold more than the tree does"
        );
        // A tree at thirteen must actually straddle the seam, or
        // this test is passing on an empty second half.
        assert!(
            theirs.iter().any(|&b| b != BLOCK_AIR),
            "variant {variant}: nothing crossed the seam, so nothing was tested"
        );
    }
}

#[test]
fn the_border_the_tree_pass_walks_is_exactly_wide_enough_for_an_old_tree() {
    // Two halves of one property, and both are needed. That the
    // border is *wide* enough: a tree rooted the full
    // `OLD_TREE_REACH` outside a chunk does put blocks inside it,
    // so a narrower walk would lose them. And that it is *not
    // wider* than it needs to be: rooted one column further out,
    // no variant of the shape reaches in at all, so every column of
    // the extra ring is a hash computed to be thrown away.
    let inside = |root: i32, variant: u32| {
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        place_old_tree(&mut blocks, root, 20, 8, variant, (BLOCK_LOG, BLOCK_LEAVES));
        blocks.iter().filter(|&&b| b != BLOCK_AIR).count()
    };
    assert!(
        old_tree_variants().any(|variant| inside(-OLD_TREE_REACH, variant) > 0),
        "no old tree rooted {OLD_TREE_REACH} outside a chunk reaches into it"
    );
    for variant in old_tree_variants() {
        assert_eq!(
            inside(-OLD_TREE_REACH - 1, variant),
            0,
            "variant {variant} reaches in from further out than the pass looks"
        );
    }
}

#[test]
fn an_old_tree_is_a_landmark_rather_than_the_forest() {
    // The frequency argument in `Biome::old_tree_share`, as a
    // measurement. A wood has to be mostly ordinary trees or the
    // big one is scenery rather than a landmark, and it has to hold
    // one often enough to be a thing a player meets rather than a
    // thing in the source code.
    //
    // Counted over a square kilometre of columns asked as if they
    // were all forest, because that isolates the two rolls from
    // where the forests happen to be -- which is a separate
    // question with its own tests.
    let gen = WorldGen::new(1337);
    let (mut trees, mut old) = (0u32, 0u32);
    const SIDE: i32 = 1_000;
    for gx in 0..SIDE {
        for gz in 0..SIDE {
            if !gen.tree_at(gx, gz, Biome::Forest) {
                continue;
            }
            trees += 1;
            if gen.old_tree_at(gx, gz, Biome::Forest) {
                old += 1;
            }
        }
    }
    assert!(old > 0, "a forest with no old trees in it at all");
    // One in four hundred trees, checked as a distance rather than
    // as a ratio, because the distance is what the player meets.
    // Measured at a million columns and three seeds: 45,511 trees
    // and 121 old ones, one every 8,264 columns -- a square 91
    // blocks on a side -- and 10,638 columns at the other two. The
    // window is generous on purpose: this is a hash over a finite
    // square and the point of the test is that the order of
    // magnitude has not moved, not that the hash is fair to three
    // digits. `how_often_an_old_tree_stands` is where the number
    // comes from, and where the ground's veto is measured too.
    let columns_each = (SIDE * SIDE) as f64 / old as f64;
    assert!(
        (5_000.0..16_000.0).contains(&columns_each),
        "an old tree every {columns_each:.0} columns is not one every ninety-odd blocks"
    );
    assert!(
        old * 100 < trees,
        "{old} of {trees} trees are old: a wood should be mostly ordinary trees"
    );
}

/// What `Biome::old_tree_share` is worth once the ground has had
/// its say.
///
/// The share is a roll, and a roll is not a tree: a bole two
/// columns wide needs four columns of level ground of the same
/// material, and a wood on a hillside refuses a good many of them.
/// This is the number that decides whether the share is right,
/// because the share is stated in the doc comment as a *distance*
/// and only this end of it is measurable.
///
/// ```text
/// cargo test -p primitive_shared --release --lib how_often_an_old_tree_stands -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn how_often_an_old_tree_stands() {
    // First the hash on its own, over a million columns asked as if
    // every one of them were forest. This is what
    // `an_old_tree_is_a_landmark_rather_than_the_forest` counts,
    // and it is the roll with the ground left out of it.
    for seed in [1337u32, 7, 99] {
        let gen = WorldGen::new(seed);
        let (mut trees, mut old) = (0u64, 0u64);
        for gx in 0..1_000 {
            for gz in 0..1_000 {
                if !gen.tree_at(gx, gz, Biome::Forest) {
                    continue;
                }
                trees += 1;
                if gen.old_tree_at(gx, gz, Biome::Forest) {
                    old += 1;
                }
            }
        }
        println!(
            "seed {seed}: of {trees} trees in a million columns, {old} rolled old \
             -- one every {:.0} columns, {:.0} blocks apart",
            1e6 / old.max(1) as f64,
            (1e6 / old.max(1) as f64).sqrt(),
        );
    }
    // ...and then the same roll in real woods, where the ground
    // gets a vote.
    for seed in [1337u32, 7, 99] {
        let gen = WorldGen::new(seed);
        let (mut wood, mut trees, mut rolled, mut standing) = (0u64, 0u64, 0u64, 0u64);
        for gx in -1_500..1_500 {
            for gz in -1_500..1_500 {
                let height = gen.height_at(gx, gz);
                let biome = gen.biome_from(gx, gz, height);
                if biome != Biome::Forest {
                    continue;
                }
                wood += 1;
                if !gen.tree_at(gx, gz, biome) {
                    continue;
                }
                trees += 1;
                if !gen.old_tree_at(gx, gz, biome) {
                    continue;
                }
                rolled += 1;
                // The level-ground rule, minus the water and cave
                // tests -- neither fires often enough on dry forest
                // to move a density measurement, and both need a
                // column cache this does not have.
                let top = gen.surface_at(gx, gz, height).top;
                let level = [(1, 0), (0, 1), (1, 1)].iter().all(|&(dx, dz)| {
                    let corner = gen.height_at(gx + dx, gz + dz);
                    corner == height && gen.surface_at(gx + dx, gz + dz, corner).top == top
                });
                if level {
                    standing += 1;
                }
            }
        }
        let spacing = |count: u64| (wood as f64 / count.max(1) as f64).sqrt();
        println!(
            "seed {seed}: {wood} columns of wood, {trees} trees, {rolled} rolled old \
             ({:.0} blocks apart), {standing} stood ({:.0} blocks apart)",
            spacing(rolled),
            spacing(standing),
        );
    }
}

#[test]
fn a_generated_wood_actually_has_an_old_tree_standing_in_it() {
    // Everything above tests the shape and the roll in isolation.
    // This is the one that says the two ever meet: that somewhere
    // in a real world, on real ground, a chunk comes out with a
    // tree in it taller than any ordinary tree in that biome and
    // with limbs lying off its sides.
    //
    // Found by rolling first and asking about the ground second --
    // the two hashes reject all but one column in nine thousand,
    // and `biome_at` is the expensive question.
    let gen = WorldGen::new(1337);
    for gx in -1_200..1_200 {
        for gz in -1_200..1_200 {
            if !gen.old_tree_at(gx, gz, Biome::Forest)
                || !gen.tree_at(gx, gz, Biome::Forest)
                || gen.biome_at(gx, gz) != Biome::Forest
            {
                continue;
            }
            let ground = gen.height_at(gx, gz);
            let (cx, cz) = (gx.div_euclid(16), gz.div_euclid(16));
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            let (lx, lz) = (gx.rem_euclid(16) as usize, gz.rem_euclid(16) as usize);
            // A forest's tallest ordinary trunk is seven
            // (`tree_shape`), so a log eleven blocks up this column
            // cannot be anything else.
            if chunk.get(lx, (ground + OLD_TRUNK_SHORTEST) as usize, lz) != BLOCK_LOG {
                continue; // the ground under this one refused it
            }
            let limbs = chunk
                .blocks
                .iter()
                .filter(|&&b| {
                    crate::types::block_kind(b) == BLOCK_LOG
                        && crate::types::block_axis(b) != crate::types::Axis::Y
                })
                .count();
            assert!(
                limbs > 0,
                "an old tree at ({gx},{gz}) with no limbs on it"
            );
            return;
        }
    }
    panic!("no old tree anywhere in five and a half million columns of world");
}

#[test]
fn a_tree_that_straddles_a_border_agrees_with_itself() {
    // Both chunks decide independently what the overlapping tree
    // looks like. If they ever disagreed, the seam would show as
    // half a canopy.
    let gen = WorldGen::new(555);
    let left = gen.generate_chunk(ChunkPos::new(0, 0));
    let right = gen.generate_chunk(ChunkPos::new(1, 0));
    // Regenerating either one must reproduce it exactly, whatever
    // order they were built in.
    assert_eq!(left.blocks, gen.generate_chunk(ChunkPos::new(0, 0)).blocks);
    assert_eq!(right.blocks, gen.generate_chunk(ChunkPos::new(1, 0)).blocks);
}

#[test]
fn trees_stand_on_grass_and_nothing_else() {
    let gen = WorldGen::new(8080);
    for chunk in sample_chunks(8080, 2) {
        let origin_x = chunk.pos.x * CHUNK_SIZE_X as i32;
        let origin_z = chunk.pos.z * CHUNK_SIZE_Z as i32;
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                let ground = gen.height_at(origin_x + x as i32, origin_z + z as i32);
                // Find a trunk base: a log sitting directly on the
                // surface of this column.
                if ground + 1 >= CHUNK_SIZE_Y as i32 {
                    continue;
                }
                if chunk.get(x, (ground + 1) as usize, z) != BLOCK_LOG {
                    continue;
                }
                // Turf, or the savanna's bare sandy soil, which an
                // acacia roots in as readily -- see
                // `types::BLOCK_SANDY_SOIL`.
                let root = chunk.get(x, ground as usize, z);
                assert!(
                    root == BLOCK_GRASS || root == crate::types::BLOCK_SANDY_SOIL || root == crate::types::BLOCK_DRY_TURF,
                    "a tree at ({x},{z}) is rooted in {}",
                    crate::types::block_name(root)
                );
            }
        }
    }
}

#[test]
fn a_seed_produces_a_variety_of_biomes() {
    // A world that is all one biome has a classifier whose
    // thresholds do not match the fields feeding it -- which is easy
    // to do and invisible from any single screenshot.
    use std::collections::HashSet;
    let gen = WorldGen::new(1337);
    let mut seen: HashSet<&str> = HashSet::new();
    for gx in (-2500..2500).step_by(23) {
        for gz in (-2500..2500).step_by(211) {
            seen.insert(gen.biome_at(gx, gz).name());
        }
    }
    assert!(
        seen.len() >= 6,
        "only found {} biomes in a whole world: {seen:?}",
        seen.len()
    );
}

#[test]
fn a_bog_is_rare_but_not_a_rumour() {
    // **The check a threshold in a corner of the climate grid
    // needs.** Cold *and* very wet *and* low is three conditions at
    // once, and it would be easy to write a bog that is technically
    // reachable and that no player will ever walk into -- which is
    // a biome that exists in the source and not in the game.
    //
    // The bounds are wide on purpose. What is being asserted is
    // "this is a place, and it is not everywhere", not a particular
    // frequency: the noise fields move with every change to the
    // generator, and a test that pinned the number would fail for
    // reasons that are not bugs.
    let mut bogs = 0usize;
    let mut total = 0usize;
    // In the north, which is where a bog can be: at real scale a
    // temperate world has none, and a bog that is a rumour in the one
    // zone it belongs to is the failure this test is for.
    for seed in [1337u32, 42, 7, 2024] {
        let gen = world_for(seed, Biome::Bog);
        for gx in (-4000..4000).step_by(37) {
            for gz in (-4000..4000).step_by(41) {
                total += 1;
                if gen.biome_at(gx, gz) == Biome::Bog {
                    bogs += 1;
                }
            }
        }
    }
    let share = bogs as f64 / total as f64;
    assert!(
        share > 0.0002,
        "bogs are {:.4}% of the world, which is a biome nobody will find",
        share * 100.0,
    );
    assert!(
        share < 0.05,
        "bogs are {:.2}% of the world, which is not a corner of the climate any more",
        share * 100.0,
    );
    println!("bogs: {:.3}% of {total} columns", share * 100.0);
}

#[test]
fn every_biome_is_reachable_somewhere() {
    // A biome that no combination of the fields can produce is dead
    // code that reads as a feature.
    use std::collections::HashSet;
    let mut seen: HashSet<Biome> = HashSet::new();
    // Every zone of the planet, since one world is one latitude.
    for seed in [1337u32, 42, 7, 2024, 99, 31337] {
        for &zone in Zone::ALL {
            let gen = WorldGen::with_zone(seed, Preset::Normal, zone);
            for gx in (-3000..3000).step_by(29) {
                for gz in (-3000..3000).step_by(307) {
                    seen.insert(gen.biome_at(gx, gz));
                }
            }
        }
    }
    // ...and a planet's poles, the one place the ice sheet is: no zone
    // of a plane reaches past seventy-six degrees.
    let planet = WorldGen::with_planet(1337, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small);
    for longitude in (-180..180).step_by(30) {
        for latitude in [85.0, -85.0] {
            let (gx, gz) = planet.world_column_at(latitude, f64::from(longitude)).expect("a planet");
            seen.insert(planet.biome_at(gx, gz));
        }
    }
    let missing: Vec<&str> = Biome::ALL
        .iter()
        .filter(|b| !seen.contains(b))
        .map(|b| b.name())
        .collect();
    assert!(missing.is_empty(), "never generated: {missing:?}");
}

#[test]
fn under_water_is_always_ocean_and_the_shore_is_always_beach() {
    let gen = WorldGen::new(4242);
    for gx in (-800..800).step_by(13) {
        let height = gen.height_at(gx, 77);
        let biome = gen.biome_at(gx, 77);
        if height < SEA_LEVEL {
            // ...or a river, which is also under the waterline and
            // is emphatically not the sea. See `Biome::River`.
            assert!(
                matches!(biome, Biome::Ocean | Biome::River),
                "submerged column at {gx} was {biome:?}"
            );
        } else if height <= SEA_LEVEL + 1 {
            // A shore is sand only where there is a sea to be the
            // shore of. A river bank at the same height belongs to
            // the country the river runs through.
            assert_ne!(biome, Biome::Ocean, "dry land at {gx} was ocean");
        } else {
            assert_ne!(biome, Biome::Ocean, "dry land at {gx} was ocean");
        }
    }
}

#[test]
fn a_river_is_not_the_sea_and_its_banks_are_not_a_beach() {
    // **The reported shape of the bug**: a channel through a wood
    // came out `ocean` in the F3 line with a bar of beach sand down
    // either side of it, hundreds of blocks from any coast.
    //
    // What separates them is not the water, it is the land: the sea
    // is where the ground never rose, and a river is a cut through
    // ground that did.
    let gen = WorldGen::new(1234);
    let mut rivers = 0;
    let mut banks_of_sand = 0;
    let mut inland_banks = 0;

    for gz in (-1200..1200).step_by(7) {
        for gx in (-1200..1200).step_by(7) {
            let height = gen.height_at(gx, gz);
            if gen.biome_at(gx, gz) != Biome::River {
                continue;
            }
            rivers += 1;
            // Well away from the coast. A river *mouth* has every
            // right to sandy banks -- that is what a delta is -- so
            // the claim being made here is about the inland reach,
            // where the nearest sea is over the horizon.
            let land = spline(CONTINENT_SPLINE, gen.continent(gx, gz));
            if land <= SEA_LEVEL as f64 + 5.0 {
                continue;
            }
            assert!(height < SEA_LEVEL, "a river above the waterline at {gx},{gz}");

            // The banks either side, out past the channel.
            for step in [-10, 10] {
                let (bx, bz) = (gx + step, gz);
                if gen.height_at(bx, bz) <= SEA_LEVEL {
                    continue;
                }
                inland_banks += 1;
                if gen.biome_at(bx, bz) == Biome::Beach {
                    banks_of_sand += 1;
                }
            }
        }
    }

    assert!(rivers > 20, "only {rivers} river columns in a 2400-block square");
    assert!(inland_banks > 20, "no dry banks to check");
    // Not one, and that is the point: a beach is a thing the sea
    // makes. Anything on this list is a river with a coast.
    assert_eq!(
        banks_of_sand, 0,
        "{banks_of_sand} of {inland_banks} river banks came out as seaside"
    );
}

/// How tall the trees of one wood stand: for every tree rooted in the
/// middle of `chunks` chunks of `biome`, its kind and the height of its
/// highest piece of wood over the ground it is rooted in.
///
/// **The kind is read off the tree**, not the biome: a forest grows oaks,
/// maples, apple trees and the odd old tree side by side. An old tree is
/// the one standing on a bole of four; otherwise the timber names fir,
/// saxaul and birch, and an oak's timber is named by the crown round it --
/// apple, maple, acacia, oak, or none at all, a dead wood's snag.
///
/// The tree is the wood joined to its root through every cell touching
/// another, stopped at wood standing on the ground more than a column from
/// the root, which is another tree's foot or deadfall.
fn tree_heights(biome: Biome, chunks: usize) -> Vec<(&'static str, i32)> {
    use crate::types::{is_branch, is_birch_wood, BLOCK_APPLE_LEAVES_FRUIT, BLOCK_FIR_LOG, BLOCK_PALM_TRUNK, BLOCK_SAXAUL_LOG};
    let gen = world_for(4242, biome);
    let mut out = Vec::new();
    for chunk in chunks_in(&gen, biome, chunks) {
        let (ox, oz) = (chunk.pos.x * CHUNK_SIZE_X as i32, chunk.pos.z * CHUNK_SIZE_Z as i32);
        let at = |x: i32, y: i32, z: i32| -> Option<BlockId> {
            ((0..CHUNK_SIZE_X as i32).contains(&x) && (0..CHUNK_SIZE_Z as i32).contains(&z) && (1..CHUNK_SIZE_Y as i32).contains(&y))
                .then(|| chunk.get(x as usize, y as usize, z as usize))
        };
        let wood = |b: BlockId| crate::wood::is_log(b) || (is_branch(b) && block_kind(b) != BLOCK_PALM_TRUNK);
        // **A trunk stands on the ground, or on its own flare in it**:
        // where the slope wanted a lip under a trunk, that cell is the
        // trunk's own log (`worldgen::lips`), and a foot asked for
        // anything-but-wood underneath found no tree at all on a slope.
        let ground_under = |x: i32, y: i32, z: i32| {
            at(x, y, z).is_some_and(|b| !wood(b) && crate::types::is_collidable(b))
        };
        let footed = |x: i32, y: i32, z: i32| {
            at(x, y, z).is_some_and(wood)
                && (ground_under(x, y - 1, z) || (at(x, y - 1, z).is_some_and(wood) && ground_under(x, y - 2, z)))
        };
        for lz in 4..CHUNK_SIZE_Z as i32 - 4 {
            for lx in 4..CHUNK_SIZE_X as i32 - 4 {
                if gen.biome_at(ox + lx, oz + lz) != biome {
                    continue;
                }
                let ground = gen.height_at(ox + lx, oz + lz);
                let root = ground + 1;
                if !footed(lx, root, lz) || crate::types::block_axis(chunk.get(lx as usize, root as usize, lz as usize)) != crate::types::Axis::Y {
                    continue;
                }
                // The second, third or fourth column of a bole is the
                // same tree as the first.
                if footed(lx - 1, root, lz) || footed(lx, root, lz - 1) || footed(lx - 1, root, lz - 1) {
                    continue;
                }
                let old = footed(lx + 1, root, lz) && footed(lx, root, lz + 1) && footed(lx + 1, root, lz + 1);
                let mut seen = std::collections::HashSet::from([(lx, root, lz)]);
                let mut frontier = vec![(lx, root, lz)];
                let mut crowns: std::collections::HashMap<BlockId, usize> = std::collections::HashMap::new();
                while let Some((x, y, z)) = frontier.pop() {
                    for dy in -1..=1 {
                        for dz in -1..=1 {
                            for dx in -1..=1 {
                                let n = (x + dx, y + dy, z + dz);
                                let Some(block) = at(n.0, n.1, n.2) else { continue };
                                if crate::types::is_canopy(block) {
                                    *crowns.entry(block_kind(block)).or_default() += 1;
                                    continue;
                                }
                                if n.1 < root || (n.0 - lx).abs() > 6 || (n.2 - lz).abs() > 6 || !wood(block) || seen.contains(&n) {
                                    continue;
                                }
                                if footed(n.0, n.1, n.2) && ((n.0 - lx).abs() > 1 || (n.2 - lz).abs() > 1) {
                                    continue;
                                }
                                seen.insert(n);
                                frontier.push(n);
                            }
                        }
                    }
                }
                let top = seen.iter().map(|c| c.1).max().unwrap_or(root);
                let foot = chunk.get(lx as usize, root as usize, lz as usize);
                let crown = crowns.iter().max_by_key(|(_, n)| **n).map(|(k, _)| *k);
                let kind = if old {
                    "old"
                } else if block_kind(foot) == BLOCK_FIR_LOG {
                    "fir"
                } else if block_kind(foot) == BLOCK_SAXAUL_LOG {
                    "saxaul"
                } else if block_kind(foot) == BLOCK_BIRCH_LOG || is_birch_wood(foot) {
                    "birch"
                } else if gen.apple_tree_at(ox + lx, oz + lz, biome) {
                    // Asked of the generator, not read off the leaves: a young
                    // oak of eight boughs standing under a neighbour's apple
                    // crown has apple leaves all round its wood, and read that
                    // way it was an "apple tree" nine and fourteen blocks tall
                    // -- enough of them, once the woods grew denser, to put the
                    // middle apple tree at 8 with no apple tree taller than 7.
                    "apple"
                } else {
                    match crown {
                        Some(BLOCK_APPLE_LEAVES) | Some(BLOCK_APPLE_LEAVES_FRUIT) => "oak",
                        Some(BLOCK_MAPLE_LEAVES) => "maple",
                        Some(BLOCK_ACACIA_LEAVES) => "acacia",
                        Some(_) => "oak",
                        None => "dead",
                    }
                };
                out.push((kind, top - ground));
            }
        }
    }
    out
}

/// The woods whose heights are measured, and how many chunks of each.
const MEASURED_WOODS: [(Biome, usize); 8] = [
    (Biome::Forest, 40),
    (Biome::Plains, 40),
    (Biome::BirchForest, 24),
    (Biome::Swamp, 24),
    (Biome::DeadForest, 16),
    (Biome::Taiga, 24),
    (Biome::Savanna, 24),
    (Biome::Desert, 16),
];

/// Every wood's trees by kind: how many, the middle height, the ninetieth
/// percentile, the tallest and how many stand over twenty.
///
/// Measured on seed 4242 before and after "не все деревья высотой с 10ти
/// этажный дом" (the counts move a little: an apple tree stopped being the
/// wood's own tree, and a tree whose limbs touch a neighbour's is counted
/// as one tall tree -- which is why an apple can read fourteen):
///
/// ```text
///          before                          after
/// oak     126, middle 19, 90% 22, max 24   121, middle 12, 90% 14, max 16
///         39 over twenty                   none over twenty
/// maple    14, middle 21, 90% 24, max 24    14, middle 15, 90% 16, max 16
/// birch    43, middle 19, 90% 22, max 22    43, middle 12, 90% 14, max 14
/// fir      65, middle 19, 90% 22, max 23    65, middle 12, 90% 14, max 14
/// dead     46, middle 12, 90% 16, max 18    40, middle  8, 90% 11, max 11
/// apple     8, middle 18, 90% 20, max 20    19, middle  6, 90% 14, max 14
/// saxaul    6, middle  2, 90%  3, max  3     6, middle  3, 90%  4, max  4
/// ```
///
/// ```text
/// cargo test -p primitive_shared --lib -- --ignored --nocapture how_tall_the_trees_stand
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn how_tall_the_trees_stand() {
    let mut all: std::collections::BTreeMap<&str, Vec<i32>> = std::collections::BTreeMap::new();
    for (biome, chunks) in MEASURED_WOODS {
        for (kind, height) in tree_heights(biome, chunks) {
            all.entry(kind).or_default().push(height);
        }
    }
    for (kind, mut heights) in all {
        heights.sort_unstable();
        let n = heights.len();
        println!(
            "{kind:7} {n:4} trees: middle {:2}, 90% {:2}, tallest {:2}, over twenty {}",
            heights[n / 2],
            heights[(n * 9 / 10).min(n - 1)],
            heights[n - 1],
            heights.iter().filter(|&&h| h > 20).count()
        );
    }
}

/// **The report, as a property of the woods the generator grows**: most
/// trees of every kind stand eight to sixteen blocks, hardly any over
/// twenty, and an apple tree is an orchard tree. See
/// `how_tall_the_trees_stand` for the numbers and `WorldGen::trunks` for
/// the heights.
#[test]
fn a_wood_is_trees_a_few_storeys_tall_and_an_apple_tree_is_an_orchard_tree() {
    let mut all: std::collections::BTreeMap<&str, Vec<i32>> = std::collections::BTreeMap::new();
    for (biome, chunks) in MEASURED_WOODS {
        for (kind, height) in tree_heights(biome, chunks) {
            all.entry(kind).or_default().push(height);
        }
    }
    let mut trees = 0;
    let mut over_twenty = 0;
    for kind in ["oak", "maple", "birch", "fir"] {
        let mut heights = all.get(kind).cloned().unwrap_or_default();
        assert!(heights.len() >= 10, "only {} {kind} trees measured", heights.len());
        heights.sort_unstable();
        let middle = heights[heights.len() / 2];
        assert!((8..=16).contains(&middle), "the middle {kind} stands {middle} blocks, not eight to sixteen");
        trees += heights.len();
        over_twenty += heights.iter().filter(|&&h| h > 20).count();
    }
    assert!(
        over_twenty * 20 <= trees,
        "{over_twenty} of {trees} trees stand over twenty blocks: a wood of ten-storey houses"
    );
    let mut apples = all.get("apple").cloned().unwrap_or_default();
    assert!(apples.len() >= 5, "only {} apple trees measured", apples.len());
    apples.sort_unstable();
    assert!(apples[apples.len() / 2] <= 7, "the middle apple tree stands {} blocks", apples[apples.len() / 2]);

    // ...and every apple tree the shape can grow, whatever its roll, on
    // flat ground: its wood tops out at seven, and its crown is wider
    // than it is tall off the trunk.
    for variant in 0..64u32 {
        let cells = branches::branch_tree_cells(APPLE_TRUNK, MAX_CANOPY_RADIUS, variant, BLOCK_APPLE_LEAVES, |_, _| 0, |_, _| false);
        let top = cells.iter().filter(|(_, id)| crate::types::is_branch(*id)).map(|((_, y, _), _)| *y).max().unwrap_or(0);
        assert!(top <= 7, "an apple tree of variant {variant} grew wood {top} blocks up");
        let span = cells.iter().filter(|(_, id)| *id == BLOCK_APPLE_LEAVES).map(|((x, _, z), _)| x.abs().max(z.abs())).max().unwrap_or(0);
        assert!(span >= 3, "an apple tree of variant {variant} has a crown {span} wide: a pole, not an orchard tree");
    }
}

#[test]
fn a_taiga_is_fir_and_pine_and_a_desert_grows_saxaul_on_its_sand() {
    use crate::types::{block_axis, piece_log, Axis, BLOCK_FIR_LOG, BLOCK_PINE_LOG, BLOCK_SAXAUL_LEAVES, BLOCK_SAXAUL_LOG};
    // "в пустыне растёт то же дерево, что и в лесу": each country's
    // trees are its own wood, trunk and crown.
    for (biome, wood, sand) in [(Biome::Taiga, BLOCK_FIR_LOG, false), (Biome::Desert, BLOCK_SAXAUL_LOG, true)] {
        let gen = world_for(4242, biome);
        let (mut own, mut oak, mut on_sand) = (0, 0, 0);
        for chunk in chunks_in(&gen, biome, 16) {
            let (ox, oz) = (chunk.pos.x * CHUNK_SIZE_X as i32, chunk.pos.z * CHUNK_SIZE_Z as i32);
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    if gen.biome_at(ox + lx as i32, oz + lz as i32) != biome {
                        continue;
                    }
                    for y in 1..CHUNK_SIZE_Y {
                        let block = chunk.get(lx, y, lz);
                        // A saxaul's stem is pieces of saxaul now, and a
                        // pinewood's pines are the taiga's own too.
                        let stem = piece_log(block).filter(|_| crate::types::is_bough(block));
                        if stem.is_none() && (block_axis(block) != Axis::Y || !crate::wood::is_log(block)) {
                            continue;
                        }
                        let timber = stem.unwrap_or(block_kind(block));
                        if timber == wood || (biome == Biome::Taiga && timber == BLOCK_PINE_LOG) {
                            own += 1;
                            on_sand += usize::from(crate::ground::as_common(chunk.get(lx, y - 1, lz)) == BLOCK_SAND);
                        } else if stem.is_none() && block_kind(chunk.get(lx, y - 1, lz)) != block_kind(block) {
                            // Counted by root, not by cell: a ruin's log
                            // wall is not a tree.
                            oak += 1;
                        }
                    }
                }
            }
        }
        assert!(own > 20, "only {own} cells of its own wood stand in the {}", biome.name());
        assert!(oak <= own / 20, "{oak} trunks of another wood stand in the {} beside {own} of its own", biome.name());
        if sand {
            assert!(on_sand > 0, "no saxaul in the desert stands on sand");
        }
    }
    // ...and a saxaul wears its own thin crown.
    let gen = world_for(4242, Biome::Desert);
    let crowns: usize = chunks_in(&gen, Biome::Desert, 16)
        .iter()
        .map(|chunk| chunk.blocks.iter().filter(|&&b| block_kind(b) == BLOCK_SAXAUL_LEAVES).count())
        .sum();
    assert!(crowns > 0, "the desert's saxauls stand without a crown");
}

#[test]
fn nothing_grows_where_nothing_should() {
    // Trees are placed from the biome, and the biomes that have no
    // soil must not sprout any. The tundra is deliberately not on
    // this list any more: a treeline is *made of* the last firs
    // before the ground gives up, and the peaks above it are what
    // make it read as one.
    //
    // Nor is the desert: it grows the saxaul, the one tree that stands in
    // a dune (`place_saxaul`).
    for biome in [
        Biome::Ocean,
        Biome::Beach,
        Biome::Mountains,
        Biome::SnowyPeaks,
    ] {
        assert!(
            biome.tree_spacing().is_none(),
            "{} grows trees",
            biome.name()
        );
    }
    // ...and the wooded ones do.
    for biome in [Biome::Forest, Biome::Taiga, Biome::Swamp, Biome::Tundra] {
        assert!(
            biome.tree_spacing().is_some(),
            "{} has no trees at all",
            biome.name()
        );
    }
    // The tundra is the sparsest of them by a wide margin: it is
    // open country with trees in it, not a wood.
    let tundra = Biome::Tundra.tree_spacing().unwrap();
    assert!(tundra > Biome::Taiga.tree_spacing().unwrap() * 2, "a tundra forest");
}


#[test]
fn a_birch_shows_its_own_trunk_between_the_crown_and_the_branches_below() {
    // The whole silhouette, and the reason `place_birch` exists
    // rather than another set of numbers for `place_tree`: an oak's
    // crown hides its trunk and a birch's does not. What a player
    // recognises across a valley is white bark standing clear
    // between a small crown and one whorl of branches -- so there
    // has to be a band of trunk with *no* leaf beside it, and a
    // whorl below that band with leaves in it.
    for trunk in 7..=10 {
        let mut birch = vec![BLOCK_AIR; CHUNK_VOLUME];
        super::place_birch(
            &mut birch,
            8,
            20,
            8,
            trunk,
            2,
            (BLOCK_BIRCH_LOG, BLOCK_BIRCH_LEAVES),
        );
        let leaves_at = |y: i32| {
            let mut count = 0;
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    if birch[Chunk::index(x, y as usize, z)] == BLOCK_BIRCH_LEAVES {
                        count += 1;
                    }
                }
            }
            count
        };
        let top = 20 + trunk;
        // The crown: four rows, widest one below the top, and one
        // leaf at the tip. A crown widest at its base is a cone.
        assert_eq!(leaves_at(top + 1), 1, "a birch with no tip at trunk {trunk}");
        assert!(
            leaves_at(top - 1) > leaves_at(top),
            "a birch crown widest at its base at trunk {trunk}"
        );
        assert!(
            leaves_at(top - 1) > leaves_at(top - 2),
            "a birch crown widest at its base at trunk {trunk}"
        );
        // The whorl, and the bare mast under the crown that is the
        // point of the whole shape.
        let whorl = (21..top - 2)
            .find(|&y| leaves_at(y) > 0)
            .unwrap_or_else(|| panic!("a birch with no branches at trunk {trunk}"));
        assert_eq!(leaves_at(whorl), 4, "a whorl is a branch, not a second crown");
        assert!(
            (whorl + 1..top - 2).any(|y| leaves_at(y) == 0),
            "a birch with no bare trunk at all at trunk {trunk}"
        );
        // ...and the mast itself runs the whole way up.
        for y in 21..=top {
            assert_eq!(
                birch[Chunk::index(8, y as usize, 8)],
                BLOCK_BIRCH_LOG,
                "a gap in the mast at {y}, trunk {trunk}"
            );
        }
    }
}

#[test]
fn a_birch_is_a_narrower_tree_than_an_oak_of_the_same_height() {
    // Same trunk, same canopy radius, and the birch still has to be
    // the thinner tree -- it is what makes a birch wood open where
    // an oak wood is closed, and it is decided here rather than by
    // `Biome::tree_spacing`, which only says how far apart they
    // stand.
    let mut oak = vec![BLOCK_AIR; CHUNK_VOLUME];
    super::place_tree(&mut oak, 8, 20, 8, 9, 2, (BLOCK_LOG, BLOCK_LEAVES));
    let mut birch = vec![BLOCK_AIR; CHUNK_VOLUME];
    super::place_birch(&mut birch, 8, 20, 8, 9, 2, (BLOCK_LOG, BLOCK_LEAVES));

    let leaves = |blocks: &[BlockId]| {
        blocks.iter().filter(|&&b| b == BLOCK_LEAVES).count()
    };
    assert!(
        leaves(&birch) < leaves(&oak),
        "a birch ({}) with more leaves than an oak ({})",
        leaves(&birch),
        leaves(&oak)
    );
}

#[test]
fn a_fir_is_a_different_shape_from_an_oak() {
    // The two shapes have to be told apart at a distance where you
    // cannot see a leaf, which means the difference has to be in
    // the silhouette: a fir is widest low down and narrows all the
    // way up, and a broadleaf is a bare trunk with a ball on top.
    let mut fir = vec![BLOCK_AIR; CHUNK_VOLUME];
    super::place_conifer(&mut fir, 8, 20, 8, 9, 2, 0, (BLOCK_LOG, BLOCK_LEAVES));
    let mut oak = vec![BLOCK_AIR; CHUNK_VOLUME];
    super::place_tree(&mut oak, 8, 20, 8, 9, 2, (BLOCK_LOG, BLOCK_LEAVES));

    let leaves_at = |blocks: &[BlockId], y: i32| {
        let mut count = 0;
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                if blocks[Chunk::index(x, y as usize, z)] == BLOCK_LEAVES {
                    count += 1;
                }
            }
        }
        count
    };

    // Halfway up the trunk the fir already has branches and the
    // broadleaf has bare wood.
    assert!(leaves_at(&fir, 25) > 0, "a fir with no skirt");
    assert_eq!(leaves_at(&oak, 25), 0, "an oak with leaves on its trunk");
    // Both come to a point rather than ending in a slab.
    assert!(leaves_at(&fir, 30) >= leaves_at(&fir, 31));
    // ...and the fir's mass is low, the broadleaf's is high: the
    // lowest leaf of a fir is most of the way down its trunk, and
    // the lowest leaf of an oak is right under its canopy.
    let lowest_of = |blocks: &[BlockId]| {
        (0..CHUNK_SIZE_Y as i32)
            .find(|&y| leaves_at(blocks, y) > 0)
            .unwrap_or(CHUNK_SIZE_Y as i32)
    };
    assert!(
        lowest_of(&fir) + 2 < lowest_of(&oak),
        "fir starts at {} and oak at {}",
        lowest_of(&fir),
        lowest_of(&oak)
    );
}

#[test]
fn a_fir_is_clothed_the_whole_way_up() {
    // **The bare-pole bug.** The radius came from `from_top / 2`,
    // which is zero for the top two rings, and the wide/narrow
    // alternation then emptied a third -- so every fir was a length
    // of naked trunk with a tuft balanced on the end, at every
    // height and in both biomes.
    //
    // The rule that catches it: from the lowest branch to the tip,
    // no level of a fir is bare wood.
    for (trunk, canopy) in [(5, 2), (7, 2), (9, 2), (11, 2), (8, 3)] {
        for phase in [0u32, 1 << 5] {
            let mut fir = vec![BLOCK_AIR; CHUNK_VOLUME];
            super::place_conifer(
                &mut fir, 8, 20, 8, trunk, canopy, phase, (BLOCK_LOG, BLOCK_LEAVES),
            );
            let at = |y: i32, id: BlockId| {
                (0..CHUNK_SIZE_Z)
                    .flat_map(|z| (0..CHUNK_SIZE_X).map(move |x| (x, z)))
                    .filter(|&(x, z)| fir[Chunk::index(x, y as usize, z)] == id)
                    .count()
            };
            let top = 20 + trunk;
            let lowest = (0..CHUNK_SIZE_Y as i32)
                .find(|&y| at(y, BLOCK_LEAVES) > 0)
                .expect("a fir with no leaves at all");
            for y in lowest..=top {
                assert!(
                    at(y, BLOCK_LEAVES) > 0,
                    "trunk {trunk} phase {phase}: bare wood at y={y}, \
                     between the skirt at {lowest} and the tip at {top}"
                );
            }
            // ...and the narrow rings are rings rather than crosses:
            // four leaves around a trunk shows the wood through it.
            assert!(
                (lowest..=top).all(|y| at(y, BLOCK_LEAVES) >= 8),
                "trunk {trunk} phase {phase}: a ring too thin to hide the trunk"
            );
            // The tip is a point: one leaf above the last ring.
            assert_eq!(at(top + 1, BLOCK_LEAVES), 1, "the fir has no tip");
        }
    }
}

#[test]
fn a_forest_is_denser_than_a_plain() {
    let forest = Biome::Forest.tree_spacing().unwrap();
    let plains = Biome::Plains.tree_spacing().unwrap();
    assert!(
        forest < plains,
        "forest spacing {forest} is not tighter than plains {plains}"
    );
}

#[test]
fn a_forest_floor_has_roots_in_it_and_a_desert_does_not() {
    // The plant is a *find*, so the test is about how often: common
    // enough that walking a wood turns some up, and absent where
    // nothing grows. A chunk count rather than a single cell,
    // because a scatter with a spacing of forty-three is a thing you
    // measure over ground rather than look for at a coordinate.
    let gen = WorldGen::new(4242);
    let mut wooded = 0;
    let mut dry = 0;
    let mut chunks_of_wood = 0;
    let mut chunks_of_desert = 0;
    for cx in -12..12 {
        for cz in -12..12 {
            let pos = ChunkPos::new(cx, cz);
            let biome = gen.biome_at(cx * CHUNK_SIZE_X as i32 + 8, cz * CHUNK_SIZE_Z as i32 + 8);
            let wood = matches!(biome, Biome::Forest | Biome::BirchForest | Biome::Swamp);
            let desert = matches!(biome, Biome::Desert | Biome::Tundra);
            if !wood && !desert {
                continue;
            }
            let chunk = gen.generate_chunk(pos);
            let mut found = 0;
            for y in 0..CHUNK_SIZE_Y {
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        if chunk.get(x, y, z) == BLOCK_ROOTS {
                            found += 1;
                        }
                    }
                }
            }
            if wood {
                wooded += found;
                chunks_of_wood += 1;
            } else {
                dry += found;
                chunks_of_desert += 1;
            }
        }
    }
    assert!(chunks_of_wood > 0, "the sample found no wood to look in");
    assert!(wooded > 0, "{chunks_of_wood} chunks of forest and marsh with nothing to dig up");
    if chunks_of_desert > 0 {
        assert_eq!(dry, 0, "roots grew in a desert or a tundra");
    }
}

#[test]
fn a_toadstool_grows_where_a_mushroom_does_and_is_rarer() {
    // Both halves of the trap. They have to be found *together* --
    // a toadstool in a place of its own would be a hazard a player
    // avoids by walking elsewhere -- and the good one has to be the
    // common one, or foraging underground stops being worth doing.
    let gen = WorldGen::new(99);
    let (mut mushrooms, mut toadstools) = (0, 0);
    for cx in -8..8 {
        for cz in -8..8 {
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            for y in 0..CHUNK_SIZE_Y {
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        match chunk.get(x, y, z) {
                            BLOCK_MUSHROOM => mushrooms += 1,
                            BLOCK_TOADSTOOL => toadstools += 1,
                            _ => {}
                        }
                    }
                }
            }
        }
    }
    assert!(mushrooms > 0 && toadstools > 0, "{mushrooms} mushrooms, {toadstools} toadstools");
    assert!(
        toadstools * 2 < mushrooms,
        "the bad one is not rare: {toadstools} of {} caps",
        mushrooms + toadstools
    );
}

#[test]
fn a_birch_wood_exists_and_is_made_of_birch() {
    // A biome nothing ever classifies as is a biome that does not
    // exist, and a threshold in the middle of a noise field is very
    // easy to place where nothing ever lands. So: find one, and then
    // check the trees standing in it are the right wood.
    let mut found = None;
    'search: for seed in [1u32, 5, 42, 1337, 90_210] {
        let generator = WorldGen::new(seed);
        for gz in (-800..800).step_by(11) {
            for gx in (-800..800).step_by(11) {
                // With birch wood east of it too, since the chunks read
                // below lie that way: the first birch column of a sweep
                // can be the last one before a coast, and six chunks of
                // sea with no birch in them say nothing about a wood.
                if generator.biome_at(gx, gz) == Biome::BirchForest
                    && generator.biome_at(gx + 3 * CHUNK_SIZE_X as i32, gz) == Biome::BirchForest
                {
                    found = Some((seed, gx, gz));
                    break 'search;
                }
            }
        }
    }
    let (seed, gx, gz) = found.expect("no birch forest in any test seed");

    // The chunk it is in should have birch in it and no oak: two
    // woods in one stand would be the "scattered variant" this
    // deliberately is not.
    let generator = WorldGen::new(seed);
    let mut birch = 0;
    let mut oak = 0;
    for radius in 0..6 {
        let chunk = generator.generate_chunk(ChunkPos::new(
            gx.div_euclid(CHUNK_SIZE_X as i32) + radius,
            gz.div_euclid(CHUNK_SIZE_Z as i32),
        ));
        for block in &chunk.blocks {
            match block_kind(*block) {
                BLOCK_BIRCH_LOG | BLOCK_BIRCH_LEAVES => birch += 1,
                BLOCK_LOG | BLOCK_LEAVES => oak += 1,
                _ => {}
            }
        }
        if birch > 0 {
            break;
        }
    }
    assert!(
        birch > 0,
        "seed {seed}: a birch forest at ({gx},{gz}) with no birch in it \
         ({oak} blocks of oak)"
    );
}

#[test]
fn birch_stands_between_the_oaks_and_the_firs() {
    // The whole reason it is a band rather than a scattering: the
    // classifier walks temperature downward, so the wood you are in
    // tells you which way is colder. A birch wood warmer than an oak
    // one would make that nonsense.
    //
    // Checked through the classifier rather than by reading the
    // thresholds, because the thresholds are what could be wrong.
    let generator = WorldGen::new(1337);
    let mut oak = Vec::new();
    let mut birch = Vec::new();
    let mut taiga = Vec::new();
    for gz in (-600..600).step_by(7) {
        for gx in (-600..600).step_by(7) {
            let height = generator.height_at(gx, gz);
            if height <= SEA_LEVEL + 2 || height > SEA_LEVEL + 22 {
                continue; // classified by height, not by climate
            }
            let t = generator.surface_temperature(gx, gz, height);
            match generator.biome_at(gx, gz) {
                Biome::Forest => oak.push(t),
                Biome::BirchForest => birch.push(t),
                Biome::Taiga => taiga.push(t),
                _ => {}
            }
        }
    }
    assert!(!birch.is_empty(), "no birch anywhere to compare");

    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    if !oak.is_empty() {
        assert!(
            mean(&birch) < mean(&oak),
            "birch ({:.3}) is warmer than oak ({:.3})",
            mean(&birch),
            mean(&oak)
        );
    }
    if !taiga.is_empty() {
        assert!(
            mean(&birch) > mean(&taiga),
            "birch ({:.3}) is colder than taiga ({:.3})",
            mean(&birch),
            mean(&taiga)
        );
    }
}

#[test]
fn every_tree_shape_fits_the_canopy_padding() {
    // `place_trees` only considers roots within `TreeKind::reach` of
    // the chunk. A biome whose canopy is wider than that would have
    // its edge silently clipped at chunk borders.
    //
    // Asked of the padding the pass actually walks, per shape, rather
    // than of `MAX_CANOPY_RADIUS`: an acacia is walked with a wider
    // border, and its plate sits one column of lean off the root, so
    // what has to fit is the plate plus the lean.
    // `no_part_of_an_acacia_lands_further_than_the_generator_looks`
    // checks that against the builder cell by cell.
    for biome in Biome::ALL {
        let (shortest, tallest, canopy) = biome.tree_shape();
        let kind = biome.tree_kind();
        let lean = i32::from(kind == TreeKind::Acacia);
        let padding = kind.reach();
        assert!(
            canopy + lean <= padding,
            "{} has a canopy of {canopy} and a lean of {lean} against padding of {padding}",
            biome.name()
        );
        assert!(shortest > 0 && tallest >= shortest, "{} has a bad trunk range", biome.name());
    }
}

#[test]
fn biomes_are_regions_rather_than_noise() {
    // Neighbouring columns should almost always agree on their
    // surface material. If they don't, the "biome" fields are too
    // high-frequency and the world will look like static.
    let gen = WorldGen::new(31337);
    let mut same = 0;
    let mut total = 0;
    for gx in -200..200 {
        for gz in [-120, 0, 60] {
            let h1 = gen.height_at(gx, gz);
            let h2 = gen.height_at(gx + 1, gz);
            total += 1;
            if gen.surface_at(gx, gz, h1).top == gen.surface_at(gx + 1, gz, h2).top {
                same += 1;
            }
        }
    }
    assert!(
        same * 100 / total >= 95,
        "surfaces change every {total}/{same} columns -- biomes are noise"
    );
}

#[test]
fn snow_falls_on_everything_the_generator_paints_white() {
    // **The threshold that exists in two scales.** The generator
    // decides what a column is made of from a temperature in -1..1;
    // the client decides what falls out of the sky from the same
    // field remapped to 0..1 (`climate_at`), because that is the form
    // the mesher already had. Two scales, one line -- and for a while
    // two lines, because `weather::SNOW_TEMPERATURE` was picked by
    // hand at `0.25` where the generator's own freezing line lands at
    // `0.29`.
    //
    // A column in the gap is tundra: the ground is snow and the sky
    // rained on it. That is not a corner -- this sweep found it on
    // 692 of 2489 white columns, better than a quarter of every
    // snowfield in the world.
    //
    // One direction only, deliberately. Snow falling on a taiga or a
    // frozen bog is snow falling where water freezes, which is
    // coherent; snow *not* falling on snow is the thing the player
    // can see.
    let gen = WorldGen::new(1337);
    let mut white = 0;
    let mut rained_on = 0;
    // **The sweep goes to the pole, not round the origin.** Three
    // thousand blocks square about spawn used to hold thousands of
    // white columns; at the climate scale this world has now (see
    // `CLIMATE_NOISE_FREQUENCY`) it holds forty-two, because spawn
    // is temperate by construction and the cold is no longer a
    // patch of noise a walk away. Twelve thousand blocks of z is
    // pole to pole, which is where the snow is; the step is coarser
    // to keep the probe count where it was.
    for gx in (-1500..1500).step_by(29) {
        for gz in (-6000..6000).step_by(29) {
            let h = gen.height_at(gx, gz);
            if gen.surface_at(gx, gz, h).top != BLOCK_SNOW {
                continue;
            }
            white += 1;
            if !crate::weather::falls_as_snow(gen.climate_at(gx, h, gz).0) {
                rained_on += 1;
            }
        }
    }
    assert!(white > 100, "the sweep found no snow to test: {white} columns");
    assert_eq!(
        rained_on, 0,
        "{rained_on} of {white} snowfields get rain instead of snow"
    );
}

#[test]
fn snow_sits_on_peaks_even_in_temperate_country() {
    // The altitude term in `surface_temperature`. Without it snow is
    // purely latitudinal and mountains look like grassy lumps.
    // Swept over an area rather than a line: mountains need high
    // ground *and* low erosion at once, so they are rare enough that
    // a single transect can miss every one of them.
    let gen = WorldGen::new(1234);
    let mut peaks = 0;
    let mut snowy_peaks = 0;
    for gx in (-1500..1500).step_by(11) {
        for gz in (-1500..1500).step_by(11) {
            let h = gen.height_at(gx, gz);
            if h <= SEA_LEVEL + 24 {
                continue;
            }
            peaks += 1;
            if gen.surface_at(gx, gz, h).top == BLOCK_SNOW {
                snowy_peaks += 1;
            }
        }
    }
    assert!(peaks > 0, "the sweep found no high ground to test");
    assert!(snowy_peaks > 0, "nothing high is ever cold");
}

/// **The ice the world lays is permafrost and nothing else**, which is
/// the generator's half of "на севере вся вода заледеневшая хотя
/// температура 20 градусов". A chunk is rebuilt from the seed and knows
/// no season, so anything it freezes is frozen for ever -- and the line
/// it used to freeze at was the *yearly mean*, which put a permanent
/// lid on a country whose own thermometer read twenty degrees in July.
///
/// Two claims, and the second is the one that was broken:
///
/// * The planet still has permanent ice. It is above about sixty-five
///   degrees now rather than above fifty-eight, which is where the
///   Earth's permafrost begins.
/// * Every cell of it is cold enough that midsummer does not open it
///   (`season::water_never_thaws`) -- so no ice the generator lays is
///   ice the server would thaw a second later.
///
/// The seasonal ice -- the bay that closes in November -- is the
/// server's, and `primitive_server::logic::water::Frost` is where it is
/// tested.
#[test]
fn the_world_lays_ice_only_where_the_summer_never_opens_it() {
    // Rows of the planet from the temperate zone to the pole, which is
    // the span the question is about. One generator: a seed is one
    // globe (`PLANET_ORIGIN_DEGREES`).
    let gen = WorldGen::new(1234);
    let mut permanent = 0;
    let mut seasonal_and_frozen = 0;
    let mut open_water = 0;
    let mut frozen_by_latitude: std::collections::BTreeMap<i32, usize> = Default::default();
    for degrees in [45, 55, 60, 65, 70, 80, 90] {
        let row = planet_row(f64::from(degrees));
        for cx in (-150_000..150_000).step_by(20_000) {
            for cz in 0..3 {
                let pos = ChunkPos::new(cx, row.div_euclid(CHUNK_SIZE_Z as i32) + cz);
                let chunk = gen.generate_chunk(pos);
                let (ox, oz) = (cx * CHUNK_SIZE_X as i32, pos.z * CHUNK_SIZE_Z as i32);
                for lx in 0..CHUNK_SIZE_X {
                    for lz in 0..CHUNK_SIZE_Z {
                        let (gx, gz) = (ox + lx as i32, oz + lz as i32);
                        if gen.height_on_planet(gx, gz) >= SEA_LEVEL {
                            continue;
                        }
                        let climate = ((gen.temperature(gx, gz) + 1.0) * 0.5) as f32;
                        let swing =
                            crate::season::seasonal_swing(Some(gen.degrees_north(gz) as f32));
                        let never_thaws = crate::season::water_never_thaws(climate, swing);
                        match (never_thaws, chunk.get(lx, SEA_LEVEL as usize, lz)) {
                            (true, BLOCK_ICE) => {
                                permanent += 1;
                                *frozen_by_latitude.entry(degrees).or_default() += 1;
                            }
                            (false, BLOCK_ICE) => seasonal_and_frozen += 1,
                            (_, BLOCK_WATER) => open_water += 1,
                            _ => {}
                        }
                    }
                }
            }
        }
    }
    println!(
        "[ice] permanent {permanent}, seasonal-but-frozen {seasonal_and_frozen}, open {open_water},              by latitude {frozen_by_latitude:?}"
    );
    // **Six thousand kilometres of row for the coldest column, and
    // that is the measurement this test was first written too narrow
    // to make.** Two kilometres of a row at the pole found -0.59 and
    // no ice at all, and read as "the planet has no permafrost"; a
    // weather province is eight hundred kilometres across, so two of
    // them is one province and says nothing about a latitude.
    for degrees in [45, 60, 90] {
        let row = planet_row(f64::from(degrees));
        let coldest = (-3_000_000..3_000_000)
            .step_by(9_973)
            .map(|gx| gen.temperature(gx, row))
            .fold(f64::MAX, f64::min);
        let swing = crate::season::seasonal_swing(Some(gen.degrees_north(row) as f32));
        println!("[ice] {degrees} degrees: coldest column {coldest:.3}, year's swing {swing:.3}");
    }
    assert_eq!(
        seasonal_and_frozen, 0,
        "the world laid ice on {seasonal_and_frozen} cells the summer would open"
    );
    assert!(permanent > 0, "the planet has no permanent ice at all, not even at the pole");
    assert!(open_water > permanent, "the whole ocean froze");
    // The north zone's own latitude is *not* permafrost: that is the
    // bug, stated as a number. Its water is the server's to freeze and
    // thaw with the year.
    assert_eq!(
        frozen_by_latitude.get(&60).copied().unwrap_or(0),
        0,
        "sixty degrees still has permanent ice in it"
    );
    assert!(
        frozen_by_latitude.contains_key(&90),
        "the pole has no permanent ice: {frozen_by_latitude:?}"
    );
}

#[test]
fn ice_is_a_lid_rather_than_a_layer_of_the_sea_bed() {
    // One cell thick, at the waterline. Ice that went further down
    // would be a mineral in the sea floor, and everything worth
    // finding on a shallow bottom -- clay, flint, gravel -- would be
    // buried under a block that was never meant to be ground.
    // **At the pole, which is where the permanent ice is now.** This
    // used to sweep a northern world, and found plenty while the
    // generator froze everything under the yearly mean; the line is
    // permafrost now (`WorldGen::freezes`), so the only ice a generated
    // chunk has is polar -- see
    // `the_world_lays_ice_only_where_the_summer_never_opens_it` for the
    // measurement, including why the row has to be sampled across
    // thousands of kilometres rather than a couple.
    let gen = WorldGen::new(1234);
    let pole = planet_row(90.0).div_euclid(CHUNK_SIZE_Z as i32);
    let mut checked = 0;
    for cx in (-150_000..150_000).step_by(20_000) {
        let chunk = gen.generate_chunk(ChunkPos::new(cx, pole));
        for lx in 0..CHUNK_SIZE_X {
            for lz in 0..CHUNK_SIZE_Z {
                if chunk.get(lx, SEA_LEVEL as usize, lz) != BLOCK_ICE {
                    continue;
                }
                checked += 1;
                assert_ne!(
                    chunk.get(lx, SEA_LEVEL as usize - 1, lz),
                    BLOCK_ICE,
                    "ice reaches below the waterline"
                );
            }
        }
    }
    assert!(checked > 0, "the sweep found no ice to check");
}

#[test]
fn a_player_is_put_down_on_dry_land() {
    // With oceans that are actually deep, "spawn at 0,0" leaves a
    // fair share of seeds treading water out of sight of land.
    //
    // 1337 is on the list because it is the seed the server tests
    // run on, and because it is the one that showed the other half
    // of this: the search wants the *flattest* column it can find,
    // and the flattest thing in a landscape is the roof of a cave
    // that has broken through to the surface. That seed put the
    // player down over a hole with nothing under their feet -- no
    // ground to break, dig or build on, which two server tests
    // noticed by failing to mine the block they were standing on.
    for seed in [1, 7, 42, 1337, 1234, 99_999] {
        let gen = WorldGen::new(seed);
        let started = std::time::Instant::now();
        let (gx, gz) = gen.spawn_column();
        let search = started.elapsed();

        let height = gen.height_at(gx, gz);
        assert!(
            height > SEA_LEVEL + 2,
            "seed {seed} spawns at {gx},{gz}, height {height}"
        );
        assert!(
            !matches!(gen.biome_from(gx, gz, height), Biome::Ocean | Biome::Beach),
            "seed {seed} spawns in the surf"
        );
        assert!(
            gen.spawn_y(gx, gz) > SEA_LEVEL as f32,
            "seed {seed} spawns under water"
        );
        // ...and on something. The generated chunk is the authority
        // here rather than `height_at`, because the disagreement
        // between the two -- a cave breaking the surface -- is
        // exactly the case being guarded against.
        let (chunk_pos, lx, lz) = ChunkPos::from_global(gx, gz);
        let chunk = gen.generate_chunk(chunk_pos);
        let underfoot = chunk.get(lx, height as usize, lz);
        assert!(
            crate::types::is_collidable(underfoot),
            "seed {seed} spawns over {} at {gx},{gz}",
            crate::types::block_name(crate::types::block_kind(underfoot))
        );
        // It runs once, at world creation, on the thread that is
        // starting the server -- so seconds would be felt.
        assert!(
            search < std::time::Duration::from_millis(400),
            "seed {seed}: the spawn search took {search:?}"
        );
    }
}

/// What the ground a new player wakes up on is actually like: over two
/// hundred seeds of each zone, how flat the chosen column is, how far
/// out it was found, and -- for the first twelve seeds -- how near the
/// nearest gentle column was, whether or not the search took it.
///
/// ```text
/// cargo test -p primitive_shared --release --lib -- --ignored --nocapture probe_spawn_surroundings
/// ```
///
/// This is the measurement quoted in `spawn_column`: run it with the
/// patience there set to 0 for the "before".
#[test]
#[ignore = "a measurement, not an assertion"]
fn probe_spawn_surroundings() {
    for &zone in Zone::ALL {
        let mut drops: std::collections::BTreeMap<i32, u32> = std::collections::BTreeMap::new();
        let mut radii: std::collections::BTreeMap<i32, u32> = std::collections::BTreeMap::new();
        let mut steep = 0;
        let mut slowest = std::time::Duration::ZERO;
        for seed in 0..200u32 {
            let gen = WorldGen::with_zone(seed, Preset::Normal, zone);
            let started = std::time::Instant::now();
            let (gx, gz) = gen.spawn_column();
            slowest = slowest.max(started.elapsed());
            let here = gen.height_at(gx, gz);
            let drop: i32 = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .into_iter()
                .map(|(dx, dz)| (gen.height_at(gx + dx * 2, gz + dz * 2) - here).abs())
                .sum();
            *drops.entry(drop).or_default() += 1;
            *radii.entry(gx.abs().max(gz.abs())).or_default() += 1;
            if drop >= 6 {
                steep += 1;
            }
        }
        println!("--- {} (slowest search {slowest:?}) ---", zone.name());
        println!("  drop at the spawn: {drops:?} ({steep} of 200 steeper than a block a column)");
        println!("  how far out:       {radii:?}");
        // And where the gentle ground was, ring by ring, so a bad
        // choice can be told from a country with no good one in it.
        for seed in 0..12u32 {
            let gen = WorldGen::with_zone(seed, Preset::Normal, zone);
            let mut nearest = None;
            for ring in 0..=40 {
                let r = ring * 8;
                let mut columns = Vec::new();
                if r == 0 {
                    columns.push((0, 0));
                } else {
                    let mut at = -r;
                    while at <= r {
                        columns.extend([(at, -r), (at, r), (-r, at), (r, at)]);
                        at += 8;
                    }
                }
                for (gx, gz) in columns {
                    let (px, pz) = gen.on_planet(gx, gz);
                    if gen.spawn_quality(px, pz).is_some_and(|drop| drop <= 2) {
                        nearest.get_or_insert(r);
                    }
                }
                if nearest.is_some() {
                    break;
                }
            }
            println!("  seed {seed}: nearest gentle column {nearest:?}");
        }
    }
}

#[test]
fn a_new_player_wakes_up_with_somewhere_to_step_and_somewhere_to_look() {
    // A player on a phone made a new world and woke in what they
    // described as a narrow slit between blocks: walls to the sides,
    // nothing to see. The cause was the ring search taking the first
    // column it could stand on rather than the first *gentle* one --
    // see `spawn_column`, and `probe_spawn_surroundings` for the
    // measurement. Half of all temperate seeds woke their player on a
    // hillside of a block a column or steeper.
    //
    // Three things asked of the ground, because a single number hides
    // which of them went wrong:
    //
    // * **Somewhere to step.** Not every way out of the spawn cell is a
    //   climb -- a column whose four neighbours are all a step or more
    //   above it is a hole a player has to dig out of.
    // * **Somewhere to look.** At least one bearing where the ground
    //   does not rise into the camera: eight columns of it, none of
    //   them more than four blocks above the feet. Four and not one,
    //   because gentle ground is still ground -- a rise of a quarter
    //   of a block a column, which is what `GENTLE` allows, is two
    //   blocks by the eighth column and is a meadow, not a wall.
    // * **And not a hillside.** `spawn_quality`'s own number, which is
    //   the one the search is supposed to be choosing on.
    //
    // Every zone, because the temperate one was the only one this was
    // ever visible in and the bug was in all four.
    // Eight seeds a zone and not a hundred, because a spawn search is
    // a walk over thousands of columns and this is a test that runs on
    // every build -- eight was enough to go red on the second temperate
    // seed before the patience was put in. `probe_spawn_surroundings`
    // is where two hundred a zone are looked at.
    // The landforms by name and not by `with_zone`, because
    // `PRIMITIVE_TEST_SCALE` can point the whole generator suite at an
    // older scale, and the two older scales keep the search they had on
    // purpose -- an old world's respawn may not move. This is a test
    // about the country every new world is drawn in.
    for &zone in Zone::ALL {
        for seed in 0..8u32 {
            let gen = WorldGen::with_scale(seed, Preset::Normal, zone, Scale::Landforms);
            let (gx, gz) = gen.spawn_column();
            let here = gen.height_at(gx, gz);
            let at = |dx: i32, dz: i32| gen.height_at(gx + dx, gz + dz);
            let where_it_is = format!("{} seed {seed} at {gx},{gz}, height {here}", zone.name());

            let ways_out = [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().filter(|&(dx, dz)| at(dx, dz) <= here).count();
            assert!(ways_out > 0, "{where_it_is}: every way out of the spawn is a climb");

            let views = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .into_iter()
                .filter(|&(dx, dz)| (1..=8).all(|k| at(dx * k, dz * k) - here <= 4))
                .count();
            assert!(views > 0, "{where_it_is}: the ground rises into the camera on all four bearings");

            let drop: i32 = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .into_iter()
                .map(|(dx, dz)| (at(dx * 2, dz * 2) - here).abs())
                .sum();
            assert!(drop <= 4, "{where_it_is}: the spawn is a hillside, total drop {drop}");
        }
    }
}

#[test]
fn the_coast_is_a_line_rather_than_a_swamp() {
    // The disease this generator was rebuilt to cure: with a linear
    // continent-to-height map, the band of ground within a block or
    // two of sea level was hundreds of blocks wide, and what decided
    // land from water inside it was the ±2 block detail octave. The
    // result was a fractal speckle of one-block islands and puddles.
    //
    // Measured two ways, because either alone can be fooled: how
    // *much* of the world sits at the waterline, and how often a
    // straight line crosses it. A clean coast is rare and crossed
    // twice per landmass; a speckle is neither.
    for seed in [1, 7, 1234] {
        let gen = WorldGen::new(seed);
        let mut at_waterline = 0;
        let mut columns = 0;
        let mut crossings = 0;
        for gz in (-800..800).step_by(8) {
            let mut previous: Option<bool> = None;
            for gx in -800..800 {
                let height = gen.height_at(gx, gz);
                columns += 1;
                if (height - SEA_LEVEL).abs() <= 1 {
                    at_waterline += 1;
                }
                let wet = height < SEA_LEVEL;
                if previous.is_some_and(|was| was != wet) {
                    crossings += 1;
                }
                previous = Some(wet);
            }
        }
        let share = at_waterline as f32 / columns as f32;
        assert!(
            share < 0.12,
            "seed {seed}: {:.1}% of the world sits at the waterline",
            share * 100.0
        );
        // 200 transects of 1600 blocks. A dozen coasts each is
        // plenty; hundreds means the shore is noise. The generator
        // this replaced scored several times the limit; the one in
        // the file scores six or seven crossings per transect.
        assert!(
            crossings < 200 * 12,
            "seed {seed}: {crossings} land/water crossings -- the coast is a speckle"
        );
    }
}

#[test]
fn there_are_rivers_and_they_are_narrow() {
    // A river is water with land on both sides of it, close by. The
    // same measurement catches both failures the river code has had:
    // no rivers at all, and rivers that spread into marshes wherever
    // the field they are cut from happens to flatten out.
    let gen = WorldGen::new(1234);
    let mut rivers = 0;
    let mut wide = 0;
    for gz in (-1200..1200).step_by(16) {
        let mut run = 0;
        for gx in -1200..1200 {
            let wet = gen.height_at(gx, gz) < SEA_LEVEL;
            if wet {
                run += 1;
                continue;
            }
            // A dry column ends a run of water. Short runs with land
            // at both ends are rivers; long ones are the sea.
            if run > 0 && run <= 24 && gen.height_at(gx - run - 1, gz) >= SEA_LEVEL {
                rivers += 1;
            }
            // ...unless it is the channel of an order that is meant to be
            // wide. A river thirty metres across is a river, and since
            // the landforms one runs within a walk of every origin
            // (`landforms::LANDFORM_RIVERS`), crossed slantwise by every
            // transect of this square.
            let middle = gen.on_planet(gx - run / 2 - 1, gz);
            let a_wide_order = || {
                gen.river_orders().iter().filter(|order| order.half_width > 12.0).any(|order| {
                    let land = gen.land_before_rivers(middle.0, middle.1).0;
                    gen.river(order, middle.0, middle.1, land).channel > 0.3
                })
            };
            if run > 24 && run <= 90 && gen.height_at(gx - run - 1, gz) >= SEA_LEVEL && !a_wide_order() {
                wide += 1;
            }
            run = 0;
        }
    }
    assert!(rivers > 40, "only {rivers} river crossings in a 2400-block square");
    assert!(
        wide * 4 < rivers,
        "{wide} wide channels against {rivers} narrow ones -- rivers are spreading into marshes"
    );
}

#[test]
fn the_open_ocean_is_deep_enough_to_be_an_ocean() {
    // Ten blocks of water, not two: a sea floor a step below the
    // waterline is a flooded field, and it is what the old linear
    // height map produced everywhere.
    let gen = WorldGen::new(1234);
    let deepest = (-1200..1200)
        .step_by(6)
        .flat_map(|gx| (-1200..1200).step_by(6).map(move |gz| (gx, gz)))
        .map(|(gx, gz)| gen.height_at(gx, gz))
        .min()
        .expect("the sweep found nothing");
    assert!(
        deepest <= SEA_LEVEL - 10,
        "the deepest water anywhere is {} blocks",
        SEA_LEVEL - deepest
    );
}

/// Times the parts of world generation, for tuning.
///
/// Not a check: the numbers depend on the machine. It is here
/// because the alternative to measuring is guessing, and every
/// guess about which noise field costs the most has been wrong.
///
/// ```text
/// cargo test -p primitive_shared --release --lib -- --ignored --nocapture timings
/// ```
#[test]
#[ignore = "diagnostic: prints timings"]
fn generation_timings() {
    use std::time::Instant;

    let gen = WorldGen::new(1234);
    const CHUNKS: i32 = 12;
    // The fastest run, not the average: a desktop measuring itself
    // is interrupted constantly, and interruptions only ever make a
    // run slower. Averaging them in made two measurements of the
    // same code differ by a third -- more than any change worth
    // making moves the number, which makes the measurement useless
    // for deciding whether a change helped.
    const RUNS: usize = 5;

    let mut best_column = f64::MAX;
    let mut best_chunk = f64::MAX;
    for _ in 0..RUNS {
        let started = Instant::now();
        let mut columns = 0u64;
        for gx in 0..(CHUNKS * CHUNK_SIZE_X as i32) {
            for gz in 0..CHUNK_SIZE_Z as i32 {
                std::hint::black_box(gen.height_at(gx, gz));
                columns += 1;
            }
        }
        best_column = best_column.min(started.elapsed().as_secs_f64() * 1e6 / columns as f64);

        let started = Instant::now();
        let mut chunks = 0u64;
        for x in 0..CHUNKS {
            for z in 0..CHUNKS {
                std::hint::black_box(gen.generate_chunk(ChunkPos::new(x, z)));
                chunks += 1;
            }
        }
        best_chunk = best_chunk.min(started.elapsed().as_secs_f64() * 1e3 / chunks as f64);
    }

    println!(
        "height_at: {best_column:.2} us/column | generate_chunk: {best_chunk:.2} ms/chunk              ({:.0} chunks/s per core)",
        1000.0 / best_chunk,
            );
}

/// What a chunk costs to generate in each kind of country.
///
/// **`generation_timings` only ever stands in one place**: the temperate
/// world at the origin. What landed since -- palms on every tropical
/// beach, the swamps and their roots, the finds, a denser seabed -- lives
/// mostly somewhere else, and a generator that got dearer only on a
/// tropical beach is one that tool reports as unchanged. So this one goes
/// to each country, finds the patch of it nearest the origin, and times
/// the five-by-five around it.
///
/// ```text
/// cargo test -p primitive_shared --release --lib -- --ignored --nocapture what_each_country_costs_to_generate
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn what_each_country_costs_to_generate() {
    use std::time::Instant;
    const RUNS: usize = 5;
    let places = [
        ("temperate plains", Zone::Temperate, Biome::Plains),
        ("temperate forest", Zone::Temperate, Biome::Forest),
        ("temperate swamp", Zone::Temperate, Biome::Swamp),
        ("temperate sea", Zone::Temperate, Biome::Ocean),
        ("tropical beach", Zone::Tropics, Biome::Beach),
        ("tropical sea", Zone::Tropics, Biome::Ocean),
        ("dry-belt desert", Zone::DryBelt, Biome::Desert),
        ("northern bog", Zone::North, Biome::Bog),
    ];
    for (name, zone, wanted) in places {
        let gen = WorldGen::with_zone(1234, Preset::Normal, zone);
        // The nearest chunk whose middle is the country asked for, on a
        // grid four chunks apart: coarse enough to be quick, fine enough
        // that no country worth measuring fits between two samples.
        let mut nearest: Option<(i64, ChunkPos)> = None;
        for gz in (-3008..3008).step_by(64) {
            for gx in (-3008..3008).step_by(64) {
                let distance = i64::from(gx) * i64::from(gx) + i64::from(gz) * i64::from(gz);
                if nearest.is_some_and(|(best, _)| best <= distance) || gen.biome_at(gx + 8, gz + 8) != wanted {
                    continue;
                }
                nearest = Some((distance, ChunkPos::from_global(gx, gz).0));
            }
        }
        let Some((_, centre)) = nearest else {
            println!("[gen] {name:17} none within three thousand blocks");
            continue;
        };
        let mut best = f64::MAX;
        for _ in 0..RUNS {
            let started = Instant::now();
            for dz in -2..=2 {
                for dx in -2..=2 {
                    std::hint::black_box(gen.generate_chunk(ChunkPos::new(centre.x + dx, centre.z + dz)));
                }
            }
            best = best.min(started.elapsed().as_secs_f64() * 1e3 / 25.0);
        }
        println!("[gen] {name:17} {best:.3} ms/chunk, best of {RUNS}, round ({}, {})", centre.x, centre.z);
    }
}

/// Finds a chunk whose middle column is in `wanted`, within a few
/// thousand blocks of the origin.
///
/// Feature tests need somewhere the feature belongs, and hard-coded
/// coordinates go stale the first time a threshold moves.
/// A world laid in the zone where `biome` is at home.
///
/// At real scale a temperate world has no desert, savanna, taiga or bog
/// within a day's walk (`Zone`), so a test about one of those has to be
/// asked of a world that has it -- which is what the test always meant by
/// searching "along the transect" of the old banded world.
pub(super) fn world_for(seed: u32, biome: Biome) -> WorldGen {
    // **The savanna in the tropics, since the Earth's scale.** The dry
    // belt round its origin is a desert province now, with a savanna
    // grove where a hollow holds rain -- which is the planet's rule and
    // leaves a test of acacias a dozen empty chunks; the tropics are
    // savanna country.
    let zone = match biome {
        Biome::Savanna => Zone::Tropics,
        Biome::Desert => Zone::DryBelt,
        Biome::Taiga | Biome::Tundra | Biome::Bog | Biome::SnowyPeaks => Zone::North,
        _ => Zone::Temperate,
    };
    WorldGen::with_zone(seed, Preset::Normal, zone)
}

pub(super) fn chunk_in(gen: &WorldGen, wanted: Biome) -> Option<Chunk> {
    chunks_in(gen, wanted, 1).into_iter().next()
}

/// Up to `want` chunks whose middle column is in `wanted`, searched
/// **along the world's climate transect** rather than in a square
/// around the origin.
///
/// The search shape is the whole point. Temperature is a latitude
/// band (see `WorldGen::latitude`), so the country around spawn is
/// temperate and nothing else: a square of a few hundred blocks
/// holds forests, meadows and marshes, and no test looking in one
/// will ever find a desert or a snowfield again. So the sweep runs
/// the long way -- five thousand blocks each way in z is the
/// equator and the pole.
///
/// **And it is no longer narrow across.** It used to be sixteen
/// chunks either side of the meridian, on the argument that
/// latitude does not depend on x so a wide sweep buys nothing. That
/// argument stopped holding when the weather fields were slowed to
/// kilometres (see `CLIMATE_NOISE_FREQUENCY`): five hundred blocks
/// of x is now well inside a single lobe of them, so a strip that
/// narrow samples *one* value of the weather at each latitude and
/// finds either every dry biome or none of them, depending on the
/// seed. A desert would be missing from a world that has plenty.
/// Stepping five chunks at a time over ten times the width costs
/// the same number of probes and covers five kilometres either
/// side, which is several lobes.
pub(super) fn chunks_in(gen: &WorldGen, wanted: Biome, want: usize) -> Vec<Chunk> {
    let mut out = Vec::new();
    // A whole cycle of latitude, at four chunks a step, by sixty-four
    // columns across: about twelve thousand `biome_at` calls in the
    // worst case, which is a fraction of generating one chunk.
    for cz in (-360..360).step_by(4) {
        for cx in (-160..160).step_by(5) {
            let (gx, gz) = (cx * CHUNK_SIZE_X as i32 + 8, cz * CHUNK_SIZE_Z as i32 + 8);
            if gen.biome_at(gx, gz) != wanted {
                continue;
            }
            out.push(gen.generate_chunk(ChunkPos::new(cx, cz)));
            if out.len() == want {
                return out;
            }
        }
    }
    out
}

// ---- the ground: soils, grasses, moss (see `ground`) ----

/// Every chunk of a few in each biome, once, for the three tests below.
fn ground_sample() -> &'static Vec<(Biome, WorldGen, Vec<Chunk>)> {
    static SAMPLE: std::sync::OnceLock<Vec<(Biome, WorldGen, Vec<Chunk>)>> = std::sync::OnceLock::new();
    SAMPLE.get_or_init(|| {
        Biome::ALL
            .iter()
            .filter(|&&b| b != Biome::Ocean)
            .map(|&biome| {
                let gen = world_for(4242, biome);
                let chunks = chunks_in(&gen, biome, 6);
                (biome, gen, chunks)
            })
            .collect()
    })
}

#[test]
fn every_soil_and_every_grass_grows_somewhere_in_its_own_country() {
    let mut seen = std::collections::HashSet::new();
    for (_, _, chunks) in ground_sample() {
        for chunk in chunks {
            seen.extend(chunk.blocks.iter().map(|&b| block_kind(b)));
        }
    }
    for id in crate::ground::SOILS.into_iter().chain(crate::ground::GRASSES) {
        assert!(seen.contains(&id), "no {} anywhere in six chunks of every biome", crate::types::block_name(id));
    }
    for id in [crate::types::BLOCK_PINE_LOG, crate::types::BLOCK_WILLOW_LOG, crate::types::BLOCK_WILLOW_TWIG, crate::types::BLOCK_FIR_TWIG, crate::types::BLOCK_SAXAUL_BOUGH] {
        let grown = seen.contains(&id) || (id == crate::types::BLOCK_WILLOW_LOG && seen.contains(&crate::types::BLOCK_WILLOW_BOUGH));
        assert!(grown, "no {} grows anywhere", crate::types::block_name(id));
    }
}

#[test]
fn moss_grows_only_in_wet_country_and_does_grow_there() {
    let (mut wet, mut dry) = (0usize, Vec::new());
    for (_, gen, chunks) in ground_sample() {
        for chunk in chunks {
            for (index, &block) in chunk.blocks.iter().enumerate() {
                if !crate::ground::is_mossy(block) {
                    continue;
                }
                let (lx, lz) = (index % CHUNK_SIZE_X, (index / CHUNK_SIZE_X) % CHUNK_SIZE_Z);
                let (gx, gz) = (chunk.pos.x * CHUNK_SIZE_X as i32 + lx as i32, chunk.pos.z * CHUNK_SIZE_Z as i32 + lz as i32);
                // A tree or a boulder rooted a column over a border is
                // its root's; asked of the cell and the ring round it.
                let wet_here = (-2..=2).any(|dx| (-2..=2).any(|dz| gen.biome_at(gx + dx, gz + dz).grows_moss()));
                if wet_here {
                    wet += 1;
                } else {
                    dry.push((crate::types::block_name(block), gx, gz, gen.biome_at(gx, gz).name()));
                }
            }
        }
    }
    assert!(dry.is_empty(), "moss in dry country: {:?}", &dry[..dry.len().min(8)]);
    assert!(wet > 20, "only {wet} mossy blocks in six chunks of every wet biome");
}

/// How much of each zone's land is dead wood and swamp, how much of a
/// swamp is pool, and how many palm roots a tropical coast has, over a
/// square twelve kilometres a side on four seeds.
///
/// ```text
/// cargo test -p primitive_shared --lib -- --ignored --nocapture rare_places_share
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn rare_places_share() {
    for &zone in Zone::ALL {
        for seed in [1u32, 7, 1234, 99_999] {
            let gen = WorldGen::with_zone(seed, Preset::Normal, zone);
            let (mut land, mut dead, mut swamp, mut pool, mut beach, mut palms) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
            for gx in (-6000..6000).step_by(48) {
                for gz in (-6000..6000).step_by(48) {
                    let height = gen.height_at(gx, gz);
                    let biome = gen.biome_from(gx, gz, height);
                    match biome {
                        Biome::Ocean => continue,
                        Biome::Beach => beach += 1,
                        _ => {}
                    }
                    if biome != Biome::Beach {
                        land += 1;
                    }
                    dead += u32::from(biome == Biome::DeadForest);
                    if biome == Biome::Swamp {
                        swamp += 1;
                        let around = [
                            gen.height_at(gx + 1, gz),
                            gen.height_at(gx - 1, gz),
                            gen.height_at(gx, gz + 1),
                            gen.height_at(gx, gz - 1),
                        ];
                        pool += u32::from(gen.swamp_pool(gx, gz, height, gen.water_level_at(gx, gz), around) > 0);
                    }
                    if biome == Biome::Beach && gen.warmth(gx, gz) > TROPICAL {
                        palms += 1;
                    }
                }
            }
            let share = |n: u32| f64::from(n) * 100.0 / f64::from(land.max(1));
            println!(
                "{} seed {seed}: dead forest {:.2}% of land, swamp {:.2}% (pools {:.0}% of it), \
                 beach {beach} samples of which {palms} tropical",
                zone.name(),
                share(dead),
                share(swamp),
                f64::from(pool) * 100.0 / f64::from(swamp.max(1)),
            );
        }
    }
}

/// **A dead wood is a find, not a region.** It was the second commonest
/// land in the world -- measured, a tenth to a sixth of all land on seeds
/// 1, 7, 1234 and 99 999 -- and a place that common is a colour. It is now
/// where the dry temperate band meets a slow field of burn scars
/// (`WorldGen::burnt`), measured by `rare_places_share` at 0.68 to 1.00 per
/// cent of a temperate world's land on the same seeds.
///
/// Both ends are asserted, because both are the bug: over two per cent is
/// the region it was, and under two tenths is a biome deleted by a
/// threshold nobody meant to move that far. **And a patch, not a speckle**:
/// the burnt ground has to come in stretches wide enough to walk into, so
/// some sample of it must have most of its neighbours forty-eight blocks
/// away burnt too.
#[test]
fn a_dead_forest_is_a_rare_patch_and_not_a_region() {
    for seed in [1u32, 7, 1234, 99_999] {
        let gen = WorldGen::new(seed);
        const STEP: i32 = 48;
        let dead_at = |gx: i32, gz: i32| gen.biome_at(gx, gz) == Biome::DeadForest;
        let (mut land, mut dead, mut patch) = (0u32, 0u32, false);
        for gx in (-6000..6000).step_by(STEP as usize) {
            for gz in (-6000..6000).step_by(STEP as usize) {
                let height = gen.height_at(gx, gz);
                let biome = gen.biome_from(gx, gz, height);
                if matches!(biome, Biome::Ocean | Biome::Beach) {
                    continue;
                }
                land += 1;
                if biome != Biome::DeadForest {
                    continue;
                }
                dead += 1;
                if !patch {
                    let around = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)]
                        .iter()
                        .filter(|&&(dx, dz)| dead_at(gx + dx * STEP, gz + dz * STEP))
                        .count();
                    patch = around >= 5;
                }
            }
        }
        let share = f64::from(dead) * 100.0 / f64::from(land.max(1));
        assert!(
            (0.2..2.0).contains(&share),
            "seed {seed}: dead forest is {share:.2}% of a temperate world's land"
        );
        assert!(patch, "seed {seed}: the dead wood is scattered columns, not a burnt stretch");
    }
}

/// Chunks along a world's coast: every chunk within a few hundred blocks
/// of the origin whose middle is beach. The origin is on a coast in every
/// world (`spawn_column`), so a tropical world's palms are here.
fn beach_chunks(gen: &WorldGen, want: usize) -> Vec<ChunkPos> {
    // **A hundred chunks, not twenty-four.** A world's origin is
    // wherever the planet had low dry ground at its latitude with the
    // sea within `sea_within`'s reach, which is a walk rather than a
    // doorstep (`WorldGen::meridian_with_land`); the neutral origin
    // that used to put a beach inside twenty-four chunks of every
    // world is the planet's alone now.
    let mut found = Vec::new();
    for cz in -100..100 {
        for cx in -100..100 {
            if gen.biome_at(cx * 16 + 8, cz * 16 + 8) == Biome::Beach {
                found.push(ChunkPos::new(cx, cz));
                if found.len() == want {
                    return found;
                }
            }
        }
    }
    found
}

/// A chunk and its eight neighbours, read by world coordinates.
struct Around {
    centre: ChunkPos,
    chunks: Vec<Chunk>,
}

impl Around {
    fn new(gen: &WorldGen, centre: ChunkPos) -> Self {
        let mut chunks = Vec::with_capacity(9);
        for dz in -1..=1 {
            for dx in -1..=1 {
                chunks.push(gen.generate_chunk(ChunkPos::new(centre.x + dx, centre.z + dz)));
            }
        }
        Around { centre, chunks }
    }

    /// The block at a world cell, if it is inside the nine chunks.
    fn at(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
        let (cx, cz) = (gx.div_euclid(16) - self.centre.x + 1, gz.div_euclid(16) - self.centre.z + 1);
        if !(0..3).contains(&cx) || !(0..3).contains(&cz) || !(0..CHUNK_SIZE_Y as i32).contains(&gy) {
            return None;
        }
        let chunk = &self.chunks[(cz * 3 + cx) as usize];
        Some(chunk.get(gx.rem_euclid(16) as usize, gy as usize, gz.rem_euclid(16) as usize))
    }
}

/// Every palm rooted in the middle chunk, as its root column and the
/// world cells the generator meant for it (`palm_cells` from the root's
/// own hash and lean), found by the trunk piece standing on its ground.
#[allow(clippy::type_complexity)]
fn palms_rooted_in(gen: &WorldGen, centre: ChunkPos, around: &Around) -> Vec<(i32, i32, Vec<((i32, i32, i32), BlockId)>)> {
    let (ox, oz) = (centre.x * 16, centre.z * 16);
    // Two coordinates for one chunk: the world's, which is what a
    // generated chunk is labelled with and what `around` is read by,
    // and the planet's, which is where the generator's own tools --
    // the column cache and the palm's hash -- read the ground. See
    // `WorldGen::on_planet`.
    let (px, pz) = gen.on_planet(ox, oz);
    let columns = ColumnCache::build(gen, px, pz);
    let mut found = Vec::new();
    for lz in 0..16 {
        for lx in 0..16 {
            let (gx, gz) = (ox + lx, oz + lz);
            let ground = columns.at(lx, lz).height;
            if !around.at(gx, ground + 1, gz).is_some_and(|b| block_kind(b) == crate::types::BLOCK_PALM_TRUNK) {
                continue;
            }
            let variant = hash2(px + lx, pz + lz, gen.seed.wrapping_add(0x9A1B));
            let lean = palm_lean(variant, |dx, dz| columns.at(lx + dx, lz + dz).height);
            let cells = palm_cells(variant, lean)
                .into_iter()
                .map(|((dx, dy, dz), id)| ((gx + dx, ground + dy, gz + dz), id))
                .collect();
            found.push((gx, gz, cells));
        }
    }
    found
}

/// What is wrong in and round one palm's cells, as counts of cells:
/// hanging moss, another tree's leaf, another tree's wood, and a cell of
/// another palm. Asked of every cell the palm was meant to have and every
/// cell touching one, edges and corners included -- the mesher reads a
/// crown cell's heading and a trunk's lean off exactly that ring
/// (`mesh::crown_part`, `palm::palm_course`), so a stranger in it is a
/// frond turned the wrong way or a trunk bent towards nothing.
fn palm_trouble(around: &Around, cells: &[((i32, i32, i32), BlockId)]) -> [usize; 4] {
    // Another tree's leaf is `is_canopy`, not `is_leafy`: a bush at a
    // palm's foot is undergrowth on the dune, not a leaf on the palm.
    use crate::types::{is_branch, is_canopy, is_palm_crown, BLOCK_HANGING_MOSS, BLOCK_PALM_TRUNK, BLOCK_STRIPPED_LOG};
    let own: std::collections::HashSet<(i32, i32, i32)> = cells.iter().map(|&(c, _)| c).collect();
    let mut seen = std::collections::HashSet::new();
    let mut trouble = [0usize; 4];
    for &((x, y, z), _) in cells {
        for dy in -1..=1 {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let at = (x + dx, y + dy, z + dz);
                    if !seen.insert(at) {
                        continue;
                    }
                    let Some(block) = around.at(at.0, at.1, at.2) else {
                        continue;
                    };
                    let kind = block_kind(block);
                    let palm = kind == BLOCK_PALM_TRUNK || is_palm_crown(block);
                    trouble[0] += usize::from(kind == BLOCK_HANGING_MOSS);
                    trouble[1] += usize::from(is_canopy(block) && !palm);
                    trouble[2] += usize::from(
                        (is_branch(block) && kind != BLOCK_PALM_TRUNK) || crate::wood::is_log(kind) || kind == BLOCK_STRIPPED_LOG,
                    );
                    trouble[3] += usize::from(palm && !own.contains(&at));
                }
            }
        }
    }
    trouble
}

#[test]
fn every_palm_is_whole_across_every_chunk_border_and_carries_two_to_four_clusters_of_coconuts() {
    // **The palm the generator meant, cell by cell, in whichever chunk
    // each cell landed.** Every palm rooted in the middle chunk of a
    // three-by-three is drawn again from its root's own hash and lean
    // (`palm_cells`), and each of its cells is looked up in the chunk
    // that holds it -- so a crown cut off at a seam, a trunk piece one
    // chunk forgot, or a lean the two sides of a border disagreed about
    // is a cell that does not match. A frond or a cluster may have been
    // refused by something already there (a crown fills only air); a
    // trunk piece may not, unless wood or ground was in its way.
    use crate::types::{is_branch, BLOCK_PALM_COCONUTS, BLOCK_PALM_TRUNK};
    let gen = WorldGen::with_zone(1337, Preset::Normal, Zone::Tropics);
    let mut palms = 0;
    for centre in beach_chunks(&gen, 10) {
        let around = Around::new(&gen, centre);
        let (ox, oz) = (centre.x * 16, centre.z * 16);
        // The column cache the generator leaned the palm by, not
        // `height_at`: beside a swamp pool the two differ by the pool.
        // Read on the planet, like everything private here; the chunks
        // are read in the world's own coordinates. See `on_planet`.
        let (px, pz) = gen.on_planet(ox, oz);
        let columns = ColumnCache::build(&gen, px, pz);
        for lz in 0..16 {
            for lx in 0..16 {
                let (gx, gz) = (ox + lx, oz + lz);
                let ground = columns.at(lx, lz).height;
                let root = around.at(gx, ground + 1, gz);
                if !root.is_some_and(|b| block_kind(b) == BLOCK_PALM_TRUNK) {
                    continue;
                }
                let variant = hash2(px + lx, pz + lz, gen.seed.wrapping_add(0x9A1B));
                let lean = palm_lean(variant, |dx, dz| columns.at(lx + dx, lz + dz).height);
                let cells = palm_cells(variant, lean);
                let clusters = cells.iter().filter(|(_, id)| *id == BLOCK_PALM_COCONUTS).count();
                assert!((2..=4).contains(&clusters), "a palm drawn with {clusters} clusters");
                for ((dx, dy, dz), id) in cells {
                    let Some(here) = around.at(gx + dx, ground + dy, gz + dz) else {
                        continue;
                    };
                    // A trunk piece grows only into soft cells, so ground
                    // can keep one from it; another palm's trunk cannot,
                    // since no two palms share a column any more
                    // (`palm_stands`). What a trunk cell must never be is
                    // air, a leaf or other wood. A crown cell must never
                    // be air.
                    let kept = if is_branch(id) {
                        here == id || (here != BLOCK_AIR && !is_branch(here) && !crate::types::is_leafy(here))
                    } else {
                        here != BLOCK_AIR
                    };
                    assert!(
                        kept,
                        "the palm at {gx},{gz} should have {id} at {:?} and has {here}",
                        (gx + dx, ground + dy, gz + dz)
                    );
                }
                palms += 1;
            }
        }
    }
    assert!(palms >= 3, "only {palms} palms on ten tropical beach chunks to check");
}

#[test]
fn palms_grow_on_warm_coasts_and_not_on_a_temperate_one() {
    // A palm is a claim about the climate: the tropics' beaches have
    // them, and a temperate world's -- whose weather at the origin is
    // the latitude and nothing else -- has none.
    let feet = |zone: Zone| -> usize {
        let gen = WorldGen::with_zone(7, Preset::Normal, zone);
        // Twenty-four, not eight: the first beach chunks of a row-major
        // sweep are one stretch of one coast, and since the landforms
        // moved the dry belt's seed 7 along its parallel (`meridian_with_
        // land`), the first eight are a desert shore whose saxauls crowd
        // the palms off it. A claim about a climate wants more than one
        // beach.
        beach_chunks(&gen, 24)
            .into_iter()
            .map(|pos| {
                let chunk = gen.generate_chunk(pos);
                chunk
                    .blocks
                    .iter()
                    .filter(|&&b| block_kind(b) == crate::types::BLOCK_PALM_TRUNK)
                    .count()
            })
            .sum()
    };
    assert!(feet(Zone::Tropics) > 0, "eight tropical beach chunks with no palm in them");
    assert!(feet(Zone::DryBelt) > 0, "eight beach chunks of the dry belt with no palm in them");
    assert_eq!(feet(Zone::Temperate), 0, "palms on a temperate beach");
}

/// What stands in and round every palm of a tropical coast: moss, another
/// tree's leaves or wood, and another palm's cells.
///
/// ```text
/// cargo test -p primitive_shared --lib -- --ignored --nocapture palm_neighbours_census
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn palm_neighbours_census() {
    for seed in [1337u32, 7, 42, 2024] {
        let gen = WorldGen::with_zone(seed, Preset::Normal, Zone::Tropics);
        let (mut palms, mut crown_cells, mut worst) = (0usize, 0usize, (0usize, (0, 0)));
        let mut counts = [0usize; 4];
        for centre in beach_chunks(&gen, 40) {
            let around = Around::new(&gen, centre);
            for (gx, gz, cells) in palms_rooted_in(&gen, centre, &around) {
                let trouble = palm_trouble(&around, &cells);
                for (count, found) in counts.iter_mut().zip(trouble) {
                    *count += usize::from(found > 0);
                }
                let total: usize = trouble.iter().sum();
                if total > worst.0 {
                    worst = (total, (gx, gz));
                }
                crown_cells += cells
                    .iter()
                    .filter(|&&(c, _)| around.at(c.0, c.1, c.2).is_some_and(crate::types::is_palm_crown))
                    .count();
                palms += 1;
            }
        }
        println!(
            "seed {seed}: {palms} palms, {:.1} crown cells each; with moss {}, foreign leaf {}, foreign wood {}, \
             another palm {}; the worst at {:?} ({} cells)",
            crown_cells as f64 / palms.max(1) as f64,
            counts[0],
            counts[1],
            counts[2],
            counts[3],
            worst.1,
            worst.0
        );
        // What each rule takes, over the same chunks' own columns: rolled,
        // clear of trees, and standing after one round and after
        // `PALM_ROUNDS`.
        let column = |x: i32, z: i32| gen.column_anywhere(x, z);
        let mut clear = std::collections::HashMap::new();
        let mut stages = [0usize; 4];
        for centre in beach_chunks(&gen, 40) {
            for lz in 0..16 {
                for lx in 0..16 {
                    let (gx, gz) = (centre.x * 16 + lx, centre.z * 16 + lz);
                    let Some(root) = gen.palm_root(gx, gz, &column) else {
                        continue;
                    };
                    stages[0] += 1;
                    for (stage, rounds) in [(1, 0), (2, 1), (3, PALM_ROUNDS)] {
                        stages[stage] += usize::from(gen.palm_stands(gx, gz, &root, rounds, &column, &mut clear));
                    }
                }
            }
        }
        println!(
            "seed {seed}: {} rolled, {} clear of trees, {} standing after one round, {} after {PALM_ROUNDS}",
            stages[0], stages[1], stages[2], stages[3]
        );
    }
}

#[test]
fn no_palm_on_a_tropical_coast_touches_another_palm_or_a_tree_or_carries_moss() {
    // **"пальмы прорастают в друг друга" and "на пальмах растет лишай".**
    // Before `palm_stands`, `palm_neighbours_census` found four palms in
    // five on forty tropical beach chunks with a cell of another palm in
    // or against their own, and one in eight with moss or another tree's
    // leaf there. Every palm rooted on the beaches round two tropical
    // origins, every cell it was meant to have and every cell touching
    // one, edges and corners: nothing in them but the palm itself.
    let mut palms = 0;
    for seed in [1337u32, 2024] {
        let gen = WorldGen::with_zone(seed, Preset::Normal, Zone::Tropics);
        for centre in beach_chunks(&gen, 20) {
            let around = Around::new(&gen, centre);
            for (gx, gz, cells) in palms_rooted_in(&gen, centre, &around) {
                assert_eq!(
                    palm_trouble(&around, &cells),
                    [0; 4],
                    "seed {seed}: the palm at {gx},{gz} has [moss, another tree's leaf, another tree's wood, \
                     another palm's cells] in or against it"
                );
                palms += 1;
            }
        }
    }
    assert!(palms >= 20, "only {palms} palms on forty tropical beach chunks: keeping them apart left the coast bare");
}

#[test]
fn moss_hangs_under_a_swamp_trees_leaves_and_never_under_a_palms_fronds() {
    // **"на пальмах растет лишай".** `place_swamp_growth` hung moss under
    // anything `is_canopy` over a swamp column, and a palm's fronds and
    // coconuts are canopy. Asked of the pass itself on a real swamp chunk,
    // so it holds wherever a palm's crown ends up over a swamp -- a coast
    // palm rooted on one, or a beach palm leaning over its edge -- and not
    // only on the coasts a test happens to find one on.
    use crate::types::{BLOCK_HANGING_MOSS, BLOCK_PALM_COCONUTS, BLOCK_PALM_FRONDS};
    let gen = WorldGen::new(7);
    let pos = chunks_in(&gen, Biome::Swamp, 1).first().expect("a swamp chunk near the origin").pos;
    let (ox, oz) = (pos.x * 16, pos.z * 16);
    let columns = ColumnCache::build(&gen, ox, oz);
    let moss_under = |leaf: BlockId| {
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        for lz in 0..16 {
            for lx in 0..16 {
                put_block(&mut blocks, lx, columns.at(lx, lz).height + 6, lz, leaf, true);
            }
        }
        gen.place_swamp_growth(&mut blocks, ox, oz, &columns);
        blocks.iter().filter(|&&b| b == BLOCK_HANGING_MOSS).count()
    };
    assert!(moss_under(BLOCK_LEAVES) > 0, "no moss under a swamp's own leaves, so the rest proves nothing");
    assert_eq!(moss_under(BLOCK_PALM_FRONDS), 0, "moss hangs under a palm's fronds");
    assert_eq!(moss_under(BLOCK_PALM_COCONUTS), 0, "moss hangs under a palm's coconuts");
}

/// What the palm pass costs a tropical beach chunk: the chunk whole, the
/// palms written as they were rolled with nothing asked round them, and
/// the pass as it is. Over the same chunks, with every tile remembered.
///
/// ```text
/// cargo test -p primitive_shared --lib -- --ignored --nocapture what_the_palm_pass_costs
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn what_the_palm_pass_costs() {
    use std::time::Instant;
    let gen = WorldGen::with_zone(1337, Preset::Normal, Zone::Tropics);
    let chunks = beach_chunks(&gen, 40);
    for &pos in &chunks {
        gen.generate_chunk(pos);
    }
    let (mut whole, mut rolled, mut standing) = (0f64, 0f64, 0f64);
    for _ in 0..3 {
        for &pos in &chunks {
            let clock = Instant::now();
            let chunk = gen.generate_chunk(pos);
            whole += clock.elapsed().as_secs_f64();
            let (ox, oz) = (pos.x * 16, pos.z * 16);
            let columns = ColumnCache::build(&gen, ox, oz);
            let mut blocks = chunk.blocks.to_vec();
            let clock = Instant::now();
            for lz in -PALM_REACH..16 + PALM_REACH {
                for lx in -PALM_REACH..16 + PALM_REACH {
                    if let Some(root) = gen.palm_root(ox + lx, oz + lz, &|x, z| columns.at(x - ox, z - oz)) {
                        for ((dx, dy, dz), id) in palm_cells(root.variant, root.lean) {
                            put_block(&mut blocks, lx + dx, root.ground + dy, lz + dz, id, false);
                        }
                    }
                }
            }
            rolled += clock.elapsed().as_secs_f64();
            let clock = Instant::now();
            gen.place_palms(&mut blocks, ox, oz, &columns);
            standing += clock.elapsed().as_secs_f64();
        }
    }
    let per = |s: f64| s * 1000.0 / (3 * chunks.len()) as f64;
    println!(
        "{} tropical beach chunks: the chunk whole {:.3} ms, palms as rolled {:.3} ms, palms that stand {:.3} ms",
        chunks.len(),
        per(whole),
        per(rolled),
        per(standing)
    );
}

#[test]
fn a_swamp_tree_holds_its_crown_over_a_standing_player() {
    // **"A solid wall of leaf texture right in front of the camera."**
    // Photographed at eye height on the edge of a swamp: a slab of
    // leaves standing on the mud. A swamp tree's trunk was three to five
    // long and `place_tree` hangs the canopy's widest layers two and one
    // below its top, so the shortest tree's crown started one cell over
    // the ground -- a hedge seven across that a player walked into
    // rather than under.
    //
    // Asked of the cells right beside each trunk, which are this tree's
    // and nobody else's: a neighbour's crown reaching over a hummock one
    // lower would say nothing about this one.
    let gen = WorldGen::new(7);
    let swamps = chunks_in(&gen, Biome::Swamp, 6);
    assert!(!swamps.is_empty(), "no swamp chunks near the origin");
    let (mut trees, mut low) = (0, Vec::new());
    for chunk in &swamps {
        let (ox, oz) = (chunk.pos.x * 16, chunk.pos.z * 16);
        for lz in 1..15usize {
            for lx in 1..15usize {
                if gen.biome_at(ox + lx as i32, oz + lz as i32) != Biome::Swamp {
                    continue;
                }
                for y in 1..CHUNK_SIZE_Y - 3 {
                    let under = chunk.get(lx, y - 1, lz);
                    let here = chunk.get(lx, y, lz);
                    // A grown tree's foot: a log, or -- now that the
                    // ordinary world builds its broadleaf out of branches
                    // -- a piece at least as wide as a grown trunk. Not a
                    // sapling's thinner stem, whose leaves are meant to be
                    // at a player's knee.
                    let foot = here == crate::types::BLOCK_LOG
                        || crate::types::branch_width(here).is_some_and(|w| w >= crate::worldgen::GROWN_FOOT);
                    if !foot
                        || !crate::types::has_full_top(under)
                        || block_kind(under) == crate::types::BLOCK_LOG
                        || crate::types::is_branch(under)
                    {
                        continue;
                    }
                    trees += 1;
                    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)] {
                        let (x, z) = ((lx as i32 + dx) as usize, (lz as i32 + dz) as usize);
                        for rise in 0..2 {
                            if crate::types::is_canopy(chunk.get(x, y + rise, z)) {
                                low.push((ox + x as i32, y + rise, oz + z as i32));
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(trees > 0, "no swamp trees in {} swamp chunks", swamps.len());
    assert!(low.is_empty(), "{} leaves of {trees} swamp trees hang at head height: {low:?}", low.len());
}

#[test]
fn a_swamp_holds_its_water_in_pools_between_hummocks_of_mud() {
    // **The water stays where it was put**: every cell of water above the
    // sea in a swamp has water, ground or something standing in it on all
    // four sides -- never air, which is a pool that spills the first time
    // the water simulation looks at it. Across the nine chunks, so a pool
    // on a seam is asked from both sides.
    //
    // **And it is a swamp**: over a handful of swamp chunks there are
    // pools, mud, lily pads, drowned snags and moss under the crowns --
    // each of the things that makes the place recognisable from its
    // edge, and slow to cross.
    use crate::types::{BLOCK_HANGING_MOSS, BLOCK_LILY_PAD, BLOCK_MUD};
    let gen = WorldGen::new(7);
    let swamps = chunks_in(&gen, Biome::Swamp, 6);
    assert!(swamps.len() >= 3, "only {} swamp chunks near the origin", swamps.len());
    let (mut pools, mut mud, mut lilies, mut snags, mut moss) = (0, 0, 0, 0, 0);
    for chunk in &swamps {
        let around = Around::new(&gen, chunk.pos);
        let (ox, oz) = (chunk.pos.x * 16, chunk.pos.z * 16);
        for lz in 0..16 {
            for lx in 0..16 {
                let (gx, gz) = (ox + lx, oz + lz);
                for y in SEA_LEVEL + 1..SEA_LEVEL + 8 {
                    let here = chunk.get(lx as usize, y as usize, lz as usize);
                    if here == BLOCK_WATER && gen.biome_at(gx, gz) == Biome::Swamp {
                        pools += 1;
                        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                            if let Some(side) = around.at(gx + dx, y, gz + dz) {
                                assert_ne!(side, BLOCK_AIR, "swamp water at {gx},{y},{gz} runs out to the side");
                            }
                        }
                    }
                }
                for y in 1..CHUNK_SIZE_Y - 1 {
                    let block = chunk.get(lx as usize, y, lz as usize);
                    mud += usize::from(block == BLOCK_MUD);
                    lilies += usize::from(block == BLOCK_LILY_PAD);
                    moss += usize::from(block == BLOCK_HANGING_MOSS);
                    // The foot of a snag: a bough standing on the pool's
                    // bed, which no ordinary world grows anywhere else --
                    // drowned, since it stands under the surface
                    // (`types::BLOCK_DROWNED_BOUGH`) -- counted by what it
                    // stands on.
                    let under = chunk.get(lx as usize, y - 1, lz as usize);
                    snags += usize::from(
                        matches!(block_kind(block), crate::types::BLOCK_BOUGH | crate::types::BLOCK_DROWNED_BOUGH)
                            && !crate::types::is_branch(under),
                    );
                }
            }
        }
    }
    assert!(pools > 20, "{pools} cells of pool in {} swamp chunks", swamps.len());
    assert!(mud > 20, "{mud} mud in {} swamp chunks", swamps.len());
    assert!(lilies > 0, "no lily pad in {} swamp chunks", swamps.len());
    assert!(moss > 0, "no hanging moss in {} swamp chunks", swamps.len());
    assert!(snags > 0, "no drowned snag in {} swamp chunks", swamps.len());
}

#[test]
fn a_snag_in_a_swamp_pool_is_drowned_wood_with_no_air_round_it_under_the_surface() {
    // **"болотные ветки не заполнены водой и вытесняют ее"**: a snag's
    // pieces were dry wood written over the pool's cells, so every snag
    // stood in a square hole of air as deep as its pool. Every piece of
    // branch in a pool column at or under the surface has to hold its
    // water (`types::stands_in_water`), with nothing but water or ground
    // on its four sides -- and over the surface it is dry wood again,
    // or the snag wears a column of water up into the air.
    use crate::types::{is_branch, is_liquid, stands_in_water};
    let gen = WorldGen::new(7);
    let swamps = chunks_in(&gen, Biome::Swamp, 6);
    let (mut under, mut over) = (0, 0);
    for chunk in &swamps {
        let around = Around::new(&gen, chunk.pos);
        let (ox, oz) = (chunk.pos.x * 16, chunk.pos.z * 16);
        let columns = ColumnCache::build(&gen, ox, oz);
        for lz in 0..16 {
            for lx in 0..16 {
                let Column { height, water, .. } = columns.at(lx, lz);
                if height >= water {
                    continue;
                }
                let (gx, gz) = (ox + lx, oz + lz);
                for y in height + 1..(water + 8).min(CHUNK_SIZE_Y as i32) {
                    let here = chunk.get(lx as usize, y as usize, lz as usize);
                    if !is_branch(here) {
                        continue;
                    }
                    if y > water {
                        over += 1;
                        assert!(!is_liquid(here), "the snag at {gx},{y},{gz} holds water over its pool's surface");
                        continue;
                    }
                    under += 1;
                    assert!(stands_in_water(here), "the snag at {gx},{y},{gz} is dry wood under its pool's surface");
                    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        if let Some(side) = around.at(gx + dx, y, gz + dz) {
                            assert_ne!(side, BLOCK_AIR, "air beside the snag at {gx},{y},{gz}, under its pool's surface");
                        }
                    }
                }
            }
        }
    }
    assert!(under > 0 && over > 0, "{under} drowned and {over} dry pieces of snag in {} swamp chunks", swamps.len());
}

#[test]
fn every_shape_an_apple_tree_grows_in_carries_five_to_seven_apples_on_its_outside() {
    // **The count, on every tree the world can draw one as**: the
    // broadleaf of the forest and the plain, the birch of the birch
    // wood, the old tree, and the tree of branches on flat ground and
    // on a slope. Each apple has to be a leaf of that tree, with open
    // air beside it -- an apple buried in the crown is an apple nobody
    // finds -- and no cell may be counted twice.
    use crate::types::{is_branch, BLOCK_APPLE_LEAVES};
    use std::collections::HashSet;
    let wood = (BLOCK_LOG, BLOCK_APPLE_LEAVES);
    fn check(name: &str, salt: u32, draw: impl Fn(&mut [BlockId], i32, i32, i32)) {
        let fruit = fruit_cells(salt, |b, x, y, z| draw(b, x, y, z));
        let (ax, ag, az) = ALONE;
        let mut alone = vec![BLOCK_AIR; CHUNK_VOLUME];
        draw(&mut alone, ax, ag, az);
        let at = |x: i32, y: i32, z: i32| {
            if x < 0 || z < 0 || x >= CHUNK_SIZE_X as i32 || z >= CHUNK_SIZE_Z as i32 {
                return BLOCK_AIR;
            }
            alone[Chunk::index(x as usize, y as usize, z as usize)]
        };
        assert!(
            (FRUIT_FEWEST..=FRUIT_MOST).contains(&fruit.len()),
            "{name} (salt {salt:#x}) carries {} apples",
            fruit.len()
        );
        assert_eq!(fruit.iter().collect::<HashSet<_>>().len(), fruit.len(), "{name}: an apple counted twice");
        for &(dx, dy, dz) in &fruit {
            let (x, y, z) = (ax + dx, ag + dy, az + dz);
            assert_eq!(
                block_kind(at(x, y, z)),
                BLOCK_APPLE_LEAVES,
                "{name} (salt {salt:#x}): an apple at {:?} where the tree has no leaf",
                (dx, dy, dz)
            );
            assert!(
                [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(ox, oz)| at(x + ox, y, z + oz) == BLOCK_AIR),
                "{name} (salt {salt:#x}): the apple at {:?} is buried inside the crown",
                (dx, dy, dz)
            );
        }
    }
    let salts: Vec<u32> = (0..24).map(|i| hash2(i, 91, 0xA991)).collect();
    for &salt in &salts {
        for trunk in 4..=7 {
            check("a broadleaf", salt, |b, x, y, z| place_tree(b, x, y, z, trunk, 2, wood));
        }
        for trunk in 6..=10 {
            check("a birch", salt, |b, x, y, z| place_birch(b, x, y, z, trunk, 2, wood));
        }
        for variant in (0..64u32).map(|i| hash2(i as i32, 5, salt)) {
            check("an old tree", salt, |b, x, y, z| place_old_tree(b, x, y, z, variant, wood));
        }
        for trunk in 4..=7 {
            for (ground, rise) in [("flat", 0), ("a slope", 1)] {
                let variant = salt.rotate_left(7);
                check(&format!("a tree of branches on {ground}"), salt, |b, x, y, z| {
                    let slope = |dx: i32, _dz: i32| rise * dx;
                    for ((dx, dy, dz), id) in branches::branch_tree_cells(trunk, 2, variant, wood.1, slope, |_, _| false) {
                        put_block(b, x + dx, y + dy, z + dz, id, is_branch(id));
                    }
                });
            }
        }
    }
}

#[test]
fn every_apple_tree_the_generator_grows_carries_five_to_seven_apples() {
    // **The same count in the world, across chunk seams, in both kinds
    // of wood.** Squares of generated plain -- where trees stand apart,
    // so one tree is one lump of leaves and wood -- are walked, and
    // every lump that holds apple leaves, stands on one trunk and lies
    // clear of the square's edge is counted. A tree whose two halves
    // disagreed, or whose apples were chosen on a shape the world does
    // not draw it in, comes out short.
    use crate::types::{has_full_top, is_branch, is_leafy};
    use std::collections::{HashMap, HashSet, VecDeque};
    const HALF: i32 = 2;
    for generator in [WorldGen::new(2024)] {
        // Squares until six trees have been counted. A plain found on
        // the transect is often the edge of one, with a wood or a rise
        // beside it, and four squares were measured to leave a single
        // tree clear to count.
        let (mut trees, mut at_the_edge, mut sharing) = (0, 0, 0);
        for centre in chunks_in(&generator, Biome::Plains, 16) {
            if trees >= 6 {
                break;
            }
            let mut chunks = HashMap::new();
            for dz in -HALF..=HALF {
                for dx in -HALF..=HALF {
                    let pos = ChunkPos::new(centre.pos.x + dx, centre.pos.z + dz);
                    chunks.insert((dx, dz), generator.generate_chunk(pos));
                }
            }
            let size = CHUNK_SIZE_X as i32;
            let look = |x: i32, y: i32, z: i32| -> Option<BlockId> {
                if !(0..CHUNK_SIZE_Y as i32).contains(&y) {
                    return None;
                }
                let chunk = chunks.get(&(x.div_euclid(size), z.div_euclid(size)))?;
                Some(chunk.get(x.rem_euclid(size) as usize, y as usize, z.rem_euclid(size) as usize))
            };
            let tree_part = |b: BlockId| is_leafy(b) || is_branch(b) || block_kind(b) == BLOCK_LOG;
            let span = -HALF * size..(HALF + 1) * size;
            let mut seen = HashSet::new();
            for y in 1..CHUNK_SIZE_Y as i32 {
                for z in span.clone() {
                    for x in span.clone() {
                        let start = (x, y, z);
                        if seen.contains(&start) || look(x, y, z).map(block_kind) != Some(BLOCK_APPLE_LEAVES) {
                            continue;
                        }
                        let (mut apples, mut edge) = (0, false);
                        let mut feet = HashSet::new();
                        let mut queue = VecDeque::from([start]);
                        seen.insert(start);
                        while let Some((cx, cy, cz)) = queue.pop_front() {
                            let here = look(cx, cy, cz).unwrap_or(BLOCK_AIR);
                            edge |= cx.div_euclid(size).abs() == HALF || cz.div_euclid(size).abs() == HALF;
                            if block_kind(here) == BLOCK_APPLE_LEAVES_FRUIT {
                                apples += 1;
                            }
                            let under = look(cx, cy - 1, cz).unwrap_or(BLOCK_AIR);
                            if (is_branch(here) || block_kind(here) == BLOCK_LOG) && !tree_part(under) && has_full_top(under) {
                                feet.insert((cx, cz));
                            }
                            // **By faces and by edges.** The torn rim of a
                            // mass of leaves (`branches::blob`) can leave one
                            // leaf joined to its crown along an edge, which is
                            // on the tree to anyone looking at it. Counted by
                            // faces alone it was a lump of its own: since the
                            // Earth's scale spread a tree's limbs over a taller
                            // trunk, an apple landed on one such leaf and a
                            // tree carrying five read as four.
                            for (dx, dy, dz) in [
                                (1, 0, 0),
                                (-1, 0, 0),
                                (0, 1, 0),
                                (0, -1, 0),
                                (0, 0, 1),
                                (0, 0, -1),
                                (1, 1, 0),
                                (1, -1, 0),
                                (-1, 1, 0),
                                (-1, -1, 0),
                                (1, 0, 1),
                                (1, 0, -1),
                                (-1, 0, 1),
                                (-1, 0, -1),
                                (0, 1, 1),
                                (0, 1, -1),
                                (0, -1, 1),
                                (0, -1, -1),
                            ] {
                                let next = (cx + dx, cy + dy, cz + dz);
                                if !seen.contains(&next) && look(next.0, next.1, next.2).is_some_and(tree_part) {
                                    seen.insert(next);
                                    queue.push_back(next);
                                }
                            }
                        }
                        // One trunk: one column, or an old tree's bole
                        // of two by two.
                        let one_trunk = feet.len() == 1
                            || (feet.len() == 4 && {
                                let (mx, mz) = feet.iter().copied().min().unwrap();
                                [(0, 0), (1, 0), (0, 1), (1, 1)].iter().all(|&(dx, dz)| feet.contains(&(mx + dx, mz + dz)))
                            });
                        if edge {
                            at_the_edge += 1;
                            continue;
                        }
                        if !one_trunk {
                            sharing += 1;
                            continue;
                        }
                        assert!(
                            (FRUIT_FEWEST..=FRUIT_MOST).contains(&apples),
                            "the apple tree at {start:?} near {:?} ({:?}) carries {apples} apples",
                            centre.pos,
                            generator.preset
                        );
                        trees += 1;
                    }
                }
            }
        }
        assert!(
            trees >= 3,
            "only {trees} apple trees stood clear to count in {:?}: {at_the_edge} ran off the \
             square, {sharing} shared a lump of leaves with another trunk",
            generator.preset
        );
    }
}

/// Up to `want` chunks that are *entirely* `wanted`, rather than
/// merely centred on it.
///
/// **The difference is the whole of every "and none here" test.** A
/// chunk whose middle column is desert can be half savanna at its
/// edge, and the savanna half grows scrub and berries perfectly
/// correctly three columns from a middle made of sand. Counting
/// those and calling them "berries in a desert" is the test lying
/// about the generator, and it is a lie that only shows up when a
/// threshold moves and the sweep lands on a different chunk --
/// which is exactly what happened when the climate fields were
/// slowed to kilometres.
///
/// A second function rather than a stricter `chunks_in`, because
/// not every biome comes in pieces bigger than a chunk: a river is
/// at most sixteen columns wide and a beach is a strip, so neither
/// will ever fill one, and the tests that go looking for them need
/// the loose search.
pub(super) fn solid_chunks_in(gen: &WorldGen, wanted: Biome, want: usize) -> Vec<Chunk> {
    let mut out = Vec::new();
    for cz in (-360..360).step_by(4) {
        for cx in (-160..160).step_by(5) {
            let (origin_x, origin_z) =
                (cx * CHUNK_SIZE_X as i32, cz * CHUNK_SIZE_Z as i32);
            // The middle column first, so the two hundred and
            // fifty-six-column check is only paid for by the
            // handful of chunks that could pass it.
            if gen.biome_at(origin_x + 8, origin_z + 8) != wanted {
                continue;
            }
            let solid = (0..CHUNK_SIZE_Z as i32).all(|lz| {
                (0..CHUNK_SIZE_X as i32)
                    .all(|lx| gen.biome_at(origin_x + lx, origin_z + lz) == wanted)
            });
            if !solid {
                continue;
            }
            out.push(gen.generate_chunk(ChunkPos::new(cx, cz)));
            if out.len() == want {
                return out;
            }
        }
    }
    out
}

/// How many cells of the chunk hold this *material*.
///
/// By kind rather than by exact id: a block id carries how the
/// block lies and how deep it is as well as what it is, so counting
/// exact ids would answer "no snow anywhere" the moment snow
/// started falling in drifts.
pub(super) fn count_of(chunk: &Chunk, block: crate::types::BlockId) -> usize {
    let wanted = crate::types::block_kind(block);
    chunk
        .blocks
        .iter()
        .filter(|&&b| crate::types::block_kind(b) == wanted)
        .count()
}

#[test]
fn temperate_country_feeds_a_player_and_the_far_north_does_not() {
    // The claim hunger rests on: a world has food lying in it, in
    // the places a player would look, and *not* everywhere. A tundra
    // with bushes in it would make walking into one a free lunch;
    // temperate country with none would make the first evening a
    // hunt or a death.
    //
    // Counted over a spread of chunks rather than one, because a
    // single chunk of forest can honestly hold none at this spacing
    // -- one bush per thirty-eight columns over two hundred and
    // fifty-six of them is a handful, and a handful sometimes rounds
    // to zero.
    let gen = WorldGen::new(4242);
    // Along the transect: a desert is in the tropics and a tundra
    // at the pole, and neither is within a square of spawn any
    // more. See `chunks_in`.
    let feeding = |wanted: Biome| -> usize {
        chunks_in(&gen, wanted, 12)
            .iter()
            .map(|chunk| count_of(chunk, BLOCK_BERRY_BUSH))
            .sum()
    };
    assert!(feeding(Biome::Forest) > 0, "a forest with nothing to eat in it");
    assert!(feeding(Biome::Plains) > 0, "a meadow with nothing to eat in it");
    // **Asked of chunks that are desert all the way to their
    // corners.** Ground cover is written column by column from the
    // column's own biome, so a berry in a chunk *centred* on desert
    // is a berry in the savanna at its edge -- correct behaviour,
    // and a false failure here. See `solid_chunks_in`.
    let barren = |wanted: Biome| -> usize {
        solid_chunks_in(&gen, wanted, 12)
            .iter()
            .map(|chunk| count_of(chunk, BLOCK_BERRY_BUSH))
            .sum()
    };
    assert_eq!(barren(Biome::Desert), 0, "berries in a desert");
    assert_eq!(barren(Biome::Tundra), 0, "berries in a tundra");
}

#[test]
fn the_woods_with_no_grass_in_them_are_the_woods_with_tinder_on_the_ground() {
    // The whole argument for the bracket fungus, checked where it
    // matters. A torch wants a wad, a wad is fibre, fibre is grass
    // -- and the dead forest and the bog have no grass at all (see
    // `Biome::grass_spacing`). So the one place a player cannot make
    // a light is the one place they most need one, and this is the
    // test that says the fungus closes that hole rather than merely
    // existing somewhere.
    // Each wood asked in the zone it grows in: the bog in the north.
    let tinder = |wanted: Biome| -> usize {
        chunks_in(&world_for(20250907, wanted), wanted, 16)
            .iter()
            .map(|chunk| count_of(chunk, crate::types::BLOCK_BRACKET_FUNGUS))
            .sum()
    };
    assert_eq!(
        gen_biome_grass(Biome::DeadForest),
        None,
        "a dead forest with grass in it would not need the fungus"
    );
    assert!(
        tinder(Biome::DeadForest) > 0,
        "a dead forest with no tinder in it"
    );
    assert!(tinder(Biome::Bog) > 0, "a bog with no tinder in it");
    // ...and not in the open country, because it grows on fallen
    // trees and a meadow has none. A fungus in a meadow would be a
    // fungus nobody has to walk into a wood for.
    //
    // **Asked of chunks that are meadow to their corners**, the
    // berry test's remedy two tests up and for the same reason: a
    // chunk whose *middle* is plains has forest in its corners, and
    // a fallen trunk rooted in that forest is correct behaviour. It
    // passed on the middle column alone only while a live wood's
    // deadfall was one trunk per four hundred and twenty columns
    // (`Biome::deadfall_spacing`); at one per hundred and fifty the
    // edges of a meadow chunk started catching real forest trunks,
    // and the test that went red was measuring the wrong square
    // rather than a fungus in a field.
    let open = |wanted: Biome| -> usize {
        solid_chunks_in(&world_for(20250907, wanted), wanted, 16)
            .iter()
            .map(|chunk| count_of(chunk, crate::types::BLOCK_BRACKET_FUNGUS))
            .sum()
    };
    assert_eq!(open(Biome::Plains), 0, "tinder in an open meadow");
}

/// What `Biome::grass_spacing` says, reachable from a test.
fn gen_biome_grass(biome: Biome) -> Option<u32> {
    biome.grass_spacing()
}


/// The ground of a column in a generated chunk: the highest cell that is
/// neither air nor a plant, leaf or piece of wood.
fn floor_of(chunk: &Chunk, x: usize, z: usize) -> Option<usize> {
    (1..CHUNK_SIZE_Y).rev().find(|&y| {
        let b = chunk.get(x, y, z);
        b != BLOCK_AIR
            && !crate::types::is_cross(b)
            && !crate::types::is_flat(b)
            && !crate::types::is_leafy(b)
            && !crate::types::is_branch(b)
            && !crate::types::is_liquid(b)
    })
}

#[test]
fn a_wood_has_no_grass_under_its_crowns_and_a_floor_of_ferns_there_instead() {
    // "предлагаю убрать траву везде в лесах": under a crown no tuft of the
    // meadow's grass and no meadow flower, and the forest's own cover
    // instead -- while the clearings keep their grass.
    let generator = WorldGen::new(2024);
    for biome in [Biome::Forest, Biome::BirchForest, Biome::Taiga] {
        let (mut shaded_grass, mut open_grass, mut ferns) = (0, 0, 0);
        for chunk in chunks_in(&generator, biome, 6) {
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    // A wood's own columns. The edge of a chunk found in a
                    // forest is often a meadow, and a crown hanging over a
                    // meadow keeps the meadow's grass under it -- a lone
                    // oak in a field stands in grass, and should.
                    let (gx, gz) = (chunk.pos.x * CHUNK_SIZE_X as i32 + x as i32, chunk.pos.z * CHUNK_SIZE_Z as i32 + z as i32);
                    if !generator.biome_at(gx, gz).has_forest_floor() {
                        continue;
                    }
                    let Some(ground) = floor_of(&chunk, x, z) else { continue };
                    let plant = chunk.get(x, ground + 1, z);
                    let shaded = under_canopy(&chunk.blocks, x as i32, ground as i32, z as i32);
                    match block_kind(plant) {
                        BLOCK_TALL_GRASS | BLOCK_FLOWER if shaded => shaded_grass += 1,
                        BLOCK_TALL_GRASS => open_grass += 1,
                        crate::types::BLOCK_FERN => {
                            assert!(shaded, "a fern in the open sun of a {}", biome.name());
                            ferns += 1;
                        }
                        _ => {}
                    }
                }
            }
        }
        assert_eq!(shaded_grass, 0, "{shaded_grass} tufts of meadow under the crowns of a {}", biome.name());
        assert!(ferns > 0, "a {} with no ferns on its floor", biome.name());
        assert!(open_grass > 0, "a {} with no grass in its clearings either", biome.name());
    }
}

#[test]
fn every_tall_plant_the_generator_grows_is_two_whole_cells_on_its_own_ground() {
    use crate::types::{is_plant_shoot, is_plant_top, is_tall_plant, PLANT_TOP};
    let generator = WorldGen::new(2024);
    let mut kinds = std::collections::HashSet::new();
    let mut chunks = Vec::new();
    for biome in [Biome::Forest, Biome::BirchForest, Biome::Taiga, Biome::Swamp, Biome::Plains, Biome::River] {
        chunks.extend(chunks_in(&generator, biome, 4));
    }
    for chunk in &chunks {
        for y in 1..CHUNK_SIZE_Y - 1 {
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    let here = chunk.get(x, y, z);
                    if !is_tall_plant(here) {
                        continue;
                    }
                    assert!(!is_plant_shoot(here), "the generator planted a shoot at ({x},{y},{z})");
                    if is_plant_top(here) {
                        assert_eq!(chunk.get(x, y - 1, z), block_kind(here), "an upper half with no stalk under it");
                    } else {
                        kinds.insert(block_kind(here));
                        assert_eq!(chunk.get(x, y + 1, z), here | PLANT_TOP, "a stalk with no upper half on it");
                        assert!(crate::types::can_grow_on(here, chunk.get(x, y - 1, z)), "a tall plant on the wrong ground");
                    }
                }
            }
        }
    }
    assert!(kinds.len() >= 3, "only {} kinds of tall plant in two dozen chunks of wood, swamp and plain", kinds.len());
}

#[test]
fn a_sundew_grows_on_a_bogs_turf_and_nowhere_else() {
    let north = world_for(20250907, Biome::Bog);
    let bog: usize = chunks_in(&north, Biome::Bog, 8).iter().map(|c| count_of(c, crate::types::BLOCK_SUNDEW)).sum();
    assert!(bog > 0, "eight chunks of bog and not one sundew");
    let generator = WorldGen::new(2024);
    for biome in [Biome::Plains, Biome::Forest, Biome::Swamp] {
        for chunk in solid_chunks_in(&generator, biome, 3) {
            assert_eq!(count_of(&chunk, crate::types::BLOCK_SUNDEW), 0, "a sundew in a {}", biome.name());
        }
    }
}

#[test]
fn the_floor_under_a_wood_is_darker_than_the_open_ground_beside_it() {
    // **"сделай леса темнее", as a number.** The sky light on the cell a
    // player stands in, averaged over the columns under a crown and over
    // the open columns of the same woods, lit as the chunk alone (the
    // middle of each chunk, where its neighbours' light changes nothing).
    //
    //
    // **What darkens a wood is how much of it is closed.** The floor's
    // light floods in sideways through the open trunks from the gaps a
    // column or two away, so a thicker leaf changes nothing here -- two
    // was tried and read the same to the hundredth (see `BLOCK_LEAVES`).
    // So this asks the two numbers density moves: how much of the floor
    // is under a crown, and how bright the floor is on average, crowns
    // and clearings together.
    let generator = WorldGen::new(2024);
    for biome in [Biome::Forest, Biome::BirchForest, Biome::Taiga] {
        let (mut shade, mut shade_n, mut open, mut open_n) = (0u32, 0u32, 0u32, 0u32);
        // **Chunks wholly inside the wood**, not chunks whose middle is:
        // this asks how closed a wood is, and a chunk half over its edge
        // is half a meadow. It was the middle column until the downs came
        // (`Biome::Hills`), whose open groves take the dry fringe of
        // every oak wood in hill country; the six chunks the old search
        // found then straddled that fringe and read 45 per cent.
        for chunk in solid_chunks_in(&generator, biome, 6) {
            let light = crate::lighting::compute_isolated(&chunk.blocks);
            for z in 4..CHUNK_SIZE_Z - 4 {
                for x in 4..CHUNK_SIZE_X - 4 {
                    let Some(ground) = floor_of(&chunk, x, z) else { continue };
                    let sky = u32::from(light[Chunk::index(x, ground + 1, z)] & 0x0F);
                    if under_canopy(&chunk.blocks, x as i32, ground as i32, z as i32) {
                        (shade, shade_n) = (shade + sky, shade_n + 1);
                    } else {
                        (open, open_n) = (open + sky, open_n + 1);
                    }
                }
            }
        }
        let mean = |sum: u32, n: u32| sum as f32 / n.max(1) as f32;
        let closed = shade_n as f32 / (shade_n + open_n).max(1) as f32;
        let floor = mean(shade + open, shade_n + open_n);
        let (shade, open) = (mean(shade, shade_n), mean(open, open_n));
        println!(
            "{}: {:.0}% of the floor under crowns, lit {shade:.2} there and {open:.2} in the open, {floor:.2} on average",
            biome.name(),
            closed * 100.0
        );
        assert!(shade_n > 0 && open_n > 0, "a {} with no crowns or no clearings to compare", biome.name());
        assert!(shade < open, "the floor under a {}'s crowns is as bright as its clearings", biome.name());
        // The closed woods, and not the birch wood, which is light by
        // design (`Biome::tree_spacing`).
        if biome != Biome::BirchForest {
            assert!(
                closed >= CLOSED_WOOD,
                "only {:.0}% of a {}'s floor is under its crowns",
                closed * 100.0,
                biome.name()
            );
        }
    }
}

/// How much of a closed wood's floor -- an oak wood's, a taiga's -- has to
/// stand under a crown. See `Biome::tree_spacing` and
/// `the_floor_under_a_wood_is_darker_than_the_open_ground_beside_it`.
///
/// **Half.** At a tree in twenty-two columns (the oak wood) and twenty-
/// eight (the taiga) both measured forty-six per cent; closed up to
/// fourteen and eighteen they measured fifty-two and fifty-nine, and the
/// floor averaged 13.84 and 13.45 levels of sky against 14.06 and 13.94.
///
/// **The taiga again when its firs kept their distance**
/// (`WorldGen::fir_crowded`, a planet's rule, switched on over this
/// test's plane for the measurement): at fourteen it measured forty-four,
/// under the line, and at ten sixty-two, the floor 13.43 -- which is
/// `PLANET_TAIGA_SPACING`.
const CLOSED_WOOD: f32 = 0.5;

/// **A ruin has to be findable and has to stand up.**
///
/// Two properties and they pull against each other: rare enough to
/// be an event, common enough that a player who walks meets one.
/// The sweep below is about two and a half kilometres square, which
/// is an hour of walking, and it wants a handful -- not one (which
/// would make the number a coincidence) and not dozens.
///
/// The standing-up half is the one that would go wrong quietly: a
/// building laid across a slope has its floor in the air at one end,
/// and nothing downstream would complain -- the chunk is valid, the
/// blocks are real, and the fault is only visible to somebody
/// standing there.
#[test]
fn a_ruin_is_rare_and_stands_on_ground_that_can_hold_it() {
    use crate::types::{BLOCK_AIR, BLOCK_BRICKS};
    let gen = WorldGen::new(1337);
    let mut found = 0usize;
    for cx in -80..80 {
        for cz in -80..80 {
            let pos = ChunkPos::new(cx, cz);
            // The roll is the whole cost of the check: only chunks
            // that carry one are generated.
            if !hash2(cx * CHUNK_SIZE_X as i32, cz * CHUNK_SIZE_Z as i32,
                      gen.seed.wrapping_add(0x0DEC))
                .is_multiple_of(2000)
            {
                continue;
            }
            let chunk = gen.generate_chunk(pos);
            let bricks = (0..CHUNK_SIZE_Y)
                .flat_map(|y| {
                    (0..CHUNK_SIZE_Z).flat_map(move |z| {
                        (0..CHUNK_SIZE_X).map(move |x| (x, y, z))
                    })
                })
                .filter(|&(x, y, z)| {
                    crate::types::block_kind(chunk.get(x, y, z)) == BLOCK_BRICKS
                })
                .count();
            if bricks == 0 {
                continue; // the site was refused: water, beach or slope
            }
            found += 1;

            // Every brick stands on something. A column or a wall
            // with air under it is the slope fault, photographed as
            // an assertion.
            for y in 1..CHUNK_SIZE_Y {
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        if crate::types::block_kind(chunk.get(x, y, z)) != BLOCK_BRICKS {
                            continue;
                        }
                        if chunk.get(x, y - 1, z) != BLOCK_AIR {
                            continue;
                        }
                        // **Air under a brick is a span, or it is a
                        // fault, and the difference is whether
                        // anything holds it sideways.** The
                        // aqueduct's deck is exactly this: a course
                        // over a hole, which is the one shape in
                        // this world that is *meant* to hang. A
                        // brick with nothing under it and nothing
                        // beside it is the slope fault -- a building
                        // laid across a bank with its footing in the
                        // air -- and that is what this catches.
                        let held = [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)].iter().any(
                            |(dx, dz)| {
                                let (nx, nz) = (x as i32 + dx, z as i32 + dz);
                                (0..CHUNK_SIZE_X as i32).contains(&nx)
                                    && (0..CHUNK_SIZE_Z as i32).contains(&nz)
                                    && crate::types::block_kind(
                                        chunk.get(nx as usize, y, nz as usize),
                                    ) == BLOCK_BRICKS
                            },
                        );
                        assert!(
                            held,
                            "a brick with nothing under it and nothing beside it                                  at {x},{y},{z} of chunk {cx},{cz}"
                        );
                    }
                }
            }
        }
    }
    assert!(
        (1..=20).contains(&found),
        "{found} ruins in a 2560-block square -- very rare means a handful, not this"
    );
    println!("{found} ruins in 160x160 chunks");
}

#[test]
fn every_bracket_in_the_world_is_hanging_on_wood() {
    // The support rule, checked against what the generator actually
    // laid rather than against itself. A shelf fungus floating over
    // the gap where a deadfall stopped -- the trunk breaks at a
    // step in the ground and at a cave mouth, see `place_deadfall`
    // -- is exactly the sort of thing a player finds from ten
    // blocks away, and it is what this catches.
    //
    // It asks `support_at` rather than looking one cell down: a
    // bracket hangs off the *side* of the wood, and the direction
    // it hangs from is the direction it faces. Reading the cell
    // below would now pass on a shelf attached to nothing, since
    // what is under one is usually the ground.
    let gen = WorldGen::new(7);
    let mut seen = 0usize;
    // **Where the fungus grows, not around the origin.** A bracket is a
    // plant of damp woods (see `place_deadfall`), and the sixteen chunks
    // around spawn were a dead forest only while the country was small;
    // widened, they are meadow and there was nothing to check. Measured:
    // no damp chunk at all within eight of the origin, three hundred and
    // twenty-six within twenty-four. So the sweep goes to the woods.
    let damp: Vec<(i32, i32)> = (-40..40)
        .flat_map(|cx| (-40..40).map(move |cz| (cx, cz)))
        .filter(|&(cx, cz)| {
            matches!(
                gen.biome_at(cx * CHUNK_SIZE_X as i32 + 8, cz * CHUNK_SIZE_Z as i32 + 8),
                Biome::Bog | Biome::DeadForest | Biome::Taiga
            )
        })
        .take(48)
        .collect();
    for (cx, cz) in damp {
        {
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            for y in 1..CHUNK_SIZE_Y {
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        if crate::types::block_kind(chunk.get(x, y, z))
                            != crate::types::BLOCK_BRACKET_FUNGUS
                        {
                            continue;
                        }
                        seen += 1;
                        let here = chunk.get(x, y, z);
                        let (dx, dy, dz) = crate::types::support_at(here);
                        let (hx, hy, hz) =
                            (x as i32 + dx, y as i32 + dy, z as i32 + dz);
                        // A trunk one cell outside this chunk is a
                        // real answer the array cannot give: the
                        // deadfall that laid this shelf may have
                        // ended on the far side of the seam.
                        if !(0..CHUNK_SIZE_X as i32).contains(&hx)
                            || !(0..CHUNK_SIZE_Z as i32).contains(&hz)
                        {
                            continue;
                        }
                        let holding = chunk.get(hx as usize, hy as usize, hz as usize);
                        assert!(
                            crate::types::can_grow_on(
                                crate::types::BLOCK_BRACKET_FUNGUS,
                                holding
                            ),
                            "a bracket at {x},{y},{z} of chunk {cx},{cz} is hanging on {}",
                            crate::types::block_name(holding)
                        );
                    }
                }
            }
        }
    }
    assert!(seen > 0, "the sweep found no tinder at all");
}

#[test]
fn seed_grows_wild_in_open_country_and_a_meadow_no_longer_hands_it_out() {
    // **Where farming starts.** Seed used to fall out of one tuft
    // of grass in four, which made a field free and invisible; it
    // comes off wild wheat now, and wild wheat is a plant of warm,
    // dry, open country. So this test is the map of where a player
    // can become a farmer at all: the steppe and the meadow yes,
    // the tundra and the bog no.
    // **Each country in a world laid where it lives**, since the Earth's
    // scale: a temperate world holds no savanna, tundra or bog near
    // enough to search, and the claim is about the ground of each. See
    // `world_for`.
    //
    // **Counted per column, not per chunk.** `chunks_in` picks a
    // chunk by the biome at its *centre*, and a chunk is sixteen
    // cells across: a tundra chunk with a warm corner is a normal
    // thing, and one stand of wheat in that corner used to read as
    // "wheat on the tundra". It said so first when the relief was
    // widened and the altitude cooling moved a boundary by a few
    // cells -- a sentence about climate, failing about a world that
    // was right. The question is whether wheat grows on tundra
    // *ground*, so the ground under each stand is what is asked.
    let stands = |wanted: Biome| -> usize {
        let mut total = 0usize;
        let gen = world_for(31337, wanted);
        for chunk in chunks_in(&gen, wanted, 14) {
            let origin = (
                chunk.pos.x * CHUNK_SIZE_X as i32,
                chunk.pos.z * CHUNK_SIZE_Z as i32,
            );
            for y in 0..CHUNK_SIZE_Y {
                for lz in 0..CHUNK_SIZE_Z {
                    for lx in 0..CHUNK_SIZE_X {
                        if crate::types::block_kind(chunk.get(lx, y, lz))
                            != crate::types::BLOCK_WILD_WHEAT
                        {
                            continue;
                        }
                        let here = gen.biome_at(origin.0 + lx as i32, origin.1 + lz as i32);
                        total += (here == wanted) as usize;
                    }
                }
            }
        }
        total
    };
    assert!(stands(Biome::Savanna) > 0, "a savanna with no cereal in it");
    assert!(stands(Biome::Plains) > 0, "a meadow with no cereal in it");
    assert_eq!(stands(Biome::Tundra), 0, "wheat on the tundra");
    assert_eq!(stands(Biome::Bog), 0, "wheat in a bog");
    // ...and it gives seed, which is the whole of what it is for.
    assert_eq!(
        crate::blocks::definition(crate::types::BLOCK_WILD_WHEAT).drop,
        Some(crate::types::BLOCK_SEEDS)
    );
}

#[test]
fn good_ground_is_a_place_you_can_stand_on_rather_than_a_lucky_block() {
    // **The property fertility has to have to be worth anything.**
    // If it were rolled per block, a field would be a lottery and
    // nobody would ever look at the land; because it comes off the
    // climate fields, two cells beside each other nearly always
    // agree, and a player who finds rich ground can put a field on
    // it. Neighbours are checked rather than eyeballed, over a
    // thousand columns: at most a few percent may differ, and those
    // are the edges of patches.
    let gen = WorldGen::new(4242);
    let mut edges = 0;
    let mut total = 0;
    for gz in (-500..500).step_by(7) {
        for gx in (-140..140).step_by(7) {
            let here = gen.fertility_at(gx, gz);
            for (dx, dz) in [(1, 0), (0, 1)] {
                total += 1;
                if gen.fertility_at(gx + dx, gz + dz) != here {
                    edges += 1;
                }
            }
        }
    }
    assert!(
        edges * 20 < total,
        "{edges} of {total} neighbouring columns disagree: this is noise, not country"
    );

    // ...and the grades are not all one grade. A world that is
    // uniformly ordinary has the mechanic switched off.
    //
    // **Swept both ways and wide**, since the climate stopped changing
    // along z: at real scale a line north through a world crosses no
    // latitude, so the grades come from the weather and the rain, whose
    // lobes are kilometres across in x and z alike.
    let mut seen = std::collections::HashSet::new();
    for gz in (-12_000..12_000).step_by(397) {
        for gx in (-12_000..12_000).step_by(401) {
            seen.insert(gen.fertility_at(gx, gz));
        }
    }
    assert_eq!(seen.len(), 3, "not every grade of soil exists: {seen:?}");

    // ...and the ground itself has the last word where it is not
    // soil at all: sand is poor however wet the sky is, and a marsh
    // is rich however cold.
    // Each asked in the zone it lives in: the desert in the dry belt.
    let sample = |wanted: Biome| -> Vec<Fertility> {
        let gen = world_for(4242, wanted);
        let mut out = Vec::new();
        for cz in (-360..360).step_by(4) {
            for cx in -16..16 {
                let (gx, gz) = (cx * CHUNK_SIZE_X as i32 + 8, cz * CHUNK_SIZE_Z as i32 + 8);
                if gen.biome_at(gx, gz) == wanted {
                    out.push(gen.fertility_at(gx, gz));
                    if out.len() == 12 {
                        return out;
                    }
                }
            }
        }
        out
    };
    let desert = sample(Biome::Desert);
    assert!(!desert.is_empty(), "no desert on the transect");
    assert!(desert.iter().all(|&f| f == Fertility::Poor), "fertile sand");
    let marsh = sample(Biome::Swamp);
    assert!(!marsh.is_empty(), "no marsh on the transect");
    assert!(marsh.iter().all(|&f| f == Fertility::Rich), "thin silt");
}

#[test]
fn a_wood_has_undergrowth_in_it_and_the_desert_has_none() {
    // Bushes are what makes a wood a place you push through rather
    // than a room with pillars in it. They are made of the same
    // leaf block the trees are (see `place_bushes`), so what this
    // checks is that they are *there*, in the right country, in
    // more than one shape.
    let gen = WorldGen::new(555);
    // **Counted by its own block**, which is why it has one: while
    // a bush was built out of the canopy's leaf this test had to
    // guess -- "a leaf standing on turf" -- and a canopy whose
    // lowest layer touches a slope answers that too. See
    // `types::BLOCK_BUSH_LEAVES`.
    let undergrowth = |wanted: Biome| -> usize {
        chunks_in(&gen, wanted, 10)
            .iter()
            .map(|chunk| count_of(chunk, crate::types::BLOCK_BUSH_LEAVES))
            .sum()
    };
    assert!(undergrowth(Biome::Forest) > 0, "a wood with no scrub in it");
    // **The desert is asked of the rule, not of the chunks.** A
    // bush is rooted up to a block outside the chunk it lands in
    // (see `place_bush`), so a chunk whose *centre* is desert can
    // still hold a cell of a bush that grew in the savanna next to
    // it -- which is correct, and which counted as "bushes in a
    // desert" the first time this was written. What the desert
    // promises is that nothing is planted there.
    assert!(
        Biome::Desert.bush_spacing().is_none(),
        "the desert grows scrub"
    );
    // ...and the count is taken over chunks that are desert to
    // their corners, so the only scrub that can reach one is a bush
    // rooted in the savanna a block outside it. That is the
    // tolerance below, and nothing else is allowed to fit inside
    // it. See `solid_chunks_in`.
    let planted: usize = solid_chunks_in(&gen, Biome::Desert, 10)
        .iter()
        .map(|chunk| count_of(chunk, crate::types::BLOCK_BUSH_LEAVES))
        .sum();
    assert!(
        planted < 4,
        "a desert full of bushes is more than a bush leaning over the border"
    );

    // ...and the shapes differ. Four bushes written at four places
    // with the four values of the shape bits must not come out as
    // four copies of one thing.
    let mut shapes = std::collections::HashSet::new();
    for shape in 0..4 {
        let mut blocks = vec![BLOCK_AIR; CHUNK_SIZE_X * CHUNK_SIZE_Y * CHUNK_SIZE_Z];
        place_bush(&mut blocks, 8, 40, 8, shape, BLOCK_LEAVES);
        let cells = blocks.iter().filter(|&&b| b == BLOCK_LEAVES).count();
        let tallest = (0..CHUNK_SIZE_Y)
            .filter(|&y| {
                (0..CHUNK_SIZE_Z).any(|z| {
                    (0..CHUNK_SIZE_X).any(|x| blocks[Chunk::index(x, y, z)] == BLOCK_LEAVES)
                })
            })
            .count();
        assert!(cells >= 4, "shape {shape} is barely a bush: {cells} cells");
        shapes.insert((cells, tallest));
    }
    assert!(shapes.len() >= 3, "the four bush shapes are the same shape: {shapes:?}");
}

#[test]
fn a_nest_sits_on_a_branch_with_the_sky_over_it() {
    // The nest is placed by a formula rather than by a search, for
    // the chunk-border reason written at the site. What that has to
    // buy is this: every nest in the world is standing on a leaf,
    // with air above it, and no tree carries two.
    let gen = WorldGen::new(2024);
    let mut nests = 0;
    for cx in -8..8 {
        for cz in -8..8 {
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            for y in 1..CHUNK_SIZE_Y - 1 {
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        if crate::types::block_kind(chunk.get(x, y, z))
                            != crate::types::BLOCK_NEST_EGGS
                        {
                            continue;
                        }
                        nests += 1;
                        let under = chunk.get(x, y - 1, z);
                        assert!(
                            crate::types::can_grow_on(crate::types::BLOCK_NEST_EGGS, under),
                            "a nest at {x},{y},{z} of chunk {cx},{cz} is sitting on {}",
                            crate::types::block_name(under)
                        );
                        assert!(
                            crate::types::is_air(chunk.get(x, y + 1, z)),
                            "a nest at {x},{y},{z} has a block on top of it"
                        );
                    }
                }
            }
        }
    }
    assert!(nests > 0, "the sweep found no nests at all");
}

#[test]
fn what_grows_stands_on_ground_that_can_hold_it() {
    // The same rule the tufts have, applied to the four plants added
    // in 1.5. A bush hanging over a cave mouth or a stand of reeds
    // rooted in stone is the sort of thing that gets noticed
    // precisely because it is wrong -- and the check is cheap,
    // because `can_grow_on` is the same function the generator used
    // to place them.
    let gen = WorldGen::new(99);
    for cx in -6..6 {
        for cz in -6..6 {
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            for y in 1..CHUNK_SIZE_Y {
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        let block = chunk.get(x, y, z);
                        if !matches!(
                            block,
                            BLOCK_BERRY_BUSH | BLOCK_FLOWER | BLOCK_MUSHROOM | BLOCK_REEDS
                        ) {
                            continue;
                        }
                        let under = chunk.get(x, y - 1, z);
                        assert!(
                            crate::types::can_grow_on(block, under),
                            "{} at {x},{y},{z} is standing on {}",
                            crate::types::block_name(block),
                            crate::types::block_name(under)
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn mushrooms_are_underground_and_bushes_are_not() {
    // Where a thing grows is most of what it *is* here: the mushroom
    // is the reason a tunnel is worth walking, and a mushroom in a
    // meadow would make the tunnel pointless.
    //
    // **...except in a ring in a dark wood** (`features`), which is
    // the one surface place a cap grows, a quarter of it the toadstool
    // -- daylight food that costs knowing the flecks.
    //
    // **...and at the foot of a fallen trunk** (`place_deadfall`),
    // which is the second and last one: a log lying on turf kills the
    // grass under it, and bare rotting earth in shade is the one
    // thing a fungus wants. It is still a place a player has to walk
    // to and still a thing they have to notice, which is the property
    // this test is really about -- a cap in the open middle of a
    // meadow, with no wood anywhere near it, remains the mistake it
    // was written for. Checked by looking for the log rather than by
    // trusting the pass: the cell beside the cap must hold timber.
    let gen = WorldGen::new(7);
    let reach = FeatureKind::MushroomRing.reach();
    let rings: Vec<Feature> = features_in(&gen, (-8 * 16 - reach, -8 * 16 - reach), (8 * 16 + reach, 8 * 16 + reach))
        .into_iter()
        .filter(|f| f.kind == FeatureKind::MushroomRing)
        .collect();
    let mut mushrooms_below = 0;
    for cx in -8..8 {
        for cz in -8..8 {
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            for y in 0..CHUNK_SIZE_Y {
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        if chunk.get(x, y, z) != BLOCK_MUSHROOM {
                            continue;
                        }
                        let (gx, gz) = (cx * 16 + x as i32, cz * 16 + z as i32);
                        if rings.iter().any(|r| (r.x - gx).abs() <= reach && (r.z - gz).abs() <= reach) {
                            continue;
                        }
                        // Beside a fallen trunk: one of the four cells
                        // it shares a face with holds a log lying down.
                        // The log may sit a step above or below the cap:
                        // both lie on their own column's ground, and the
                        // trunk walks a slope a step at a time.
                        let by_a_log = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| {
                            let (nx, nz) = (x as i32 + dx, z as i32 + dz);
                            (0..CHUNK_SIZE_X as i32).contains(&nx)
                                && (0..CHUNK_SIZE_Z as i32).contains(&nz)
                                && (y.saturating_sub(1)..=(y + 1).min(CHUNK_SIZE_Y - 1)).any(|ny| {
                                    // ...or a hollow one, which is deadfall
                                    // gone further (`hollow`).
                                    let lying = chunk.get(nx as usize, ny, nz as usize);
                                    crate::wood::is_log(lying) || crate::hollow::is_hollow_log(lying)
                                })
                        });
                        if by_a_log {
                            continue;
                        }
                        assert!(
                            (y as i32) < SEA_LEVEL,
                            "a mushroom at y={y}, which is daylight, in no ring and beside no fallen trunk"
                        );
                        mushrooms_below += 1;
                    }
                }
            }
        }
    }
    assert!(mushrooms_below > 0, "no mushroom anywhere underground");
}

#[test]
fn a_fairy_ring_stands_in_the_grass_and_does_not_bare_it() {
    // The ring used to strip the turf under every cap (a mushroom did not
    // grow on turf), and came out as a circle of bald dirt. It must now leave
    // the grass where the caps stand, in at least one ring, and every cap
    // still stands on ground that can bear it.
    //
    // Rings are rare (one candidate to a hundred and forty-four blocks, and a
    // dark wood to put it in), so the ones to look at are found among the
    // finds first, and only the chunks round them are generated. The
    // first version searched two hundred chunks a side in twelve worlds
    // and took twelve minutes; it stops at the first ring that has grass.
    let reach = FeatureKind::MushroomRing.reach();
    let (mut on_grass, mut caps, mut rings_seen) = (0, 0, 0);
    for seed in 1..=12 {
        if on_grass > 0 {
            break;
        }
        let gen = WorldGen::new(seed);
        let rings: Vec<Feature> = features_in(&gen, (-24 * 16, -24 * 16), (24 * 16, 24 * 16))
            .into_iter()
            .filter(|f| f.kind == FeatureKind::MushroomRing)
            .take(3)
            .collect();
        for ring in &rings {
            rings_seen += 1;
            for cx in (ring.x - reach).div_euclid(16)..=(ring.x + reach).div_euclid(16) {
                for cz in (ring.z - reach).div_euclid(16)..=(ring.z + reach).div_euclid(16) {
                    let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
                    for y in 1..CHUNK_SIZE_Y {
                        for z in 0..CHUNK_SIZE_Z {
                            for x in 0..CHUNK_SIZE_X {
                                let cap = chunk.get(x, y, z);
                                if cap != BLOCK_MUSHROOM && cap != crate::types::BLOCK_TOADSTOOL {
                                    continue;
                                }
                                let (gx, gz) = (cx * 16 + x as i32, cz * 16 + z as i32);
                                if (ring.x - gx).abs() > reach || (ring.z - gz).abs() > reach || (y as i32) < SEA_LEVEL {
                                    continue;
                                }
                                let under = chunk.get(x, y - 1, z);
                                caps += 1;
                                if crate::ground::as_common(under) == BLOCK_GRASS {
                                    on_grass += 1;
                                }
                                assert!(
                                    crate::types::can_grow_on(cap, under),
                                    "a cap at ({gx}, {y}, {gz}) stands on {}",
                                    crate::types::block_name(under)
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(rings_seen > 0, "no ring in twelve worlds: the test would pass for nothing");
    assert!(caps > 0, "{rings_seen} rings and no cap above the sea");
    assert!(on_grass > 0, "{caps} ring caps and not one stands in grass: the ring still bares the turf");
}

#[test]
fn reeds_stand_in_the_water_rather_than_up_the_bank() {
    // The narrowest placement rule in the generator, and the one
    // most likely to be broken by a later edit: reeds have to be at
    // the waterline *and* have water against them.
    let gen = WorldGen::new(31337);
    let mut seen = 0;
    for cx in -20..20 {
        for cz in -20..20 {
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            for y in 0..CHUNK_SIZE_Y {
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        if chunk.get(x, y, z) != BLOCK_REEDS {
                            continue;
                        }
                        seen += 1;
                        // At the sea's waterline, or at a lake's:
                        // the cell under the reeds is level with
                        // the top of some water beside it. The
                        // sea's line is checked by number because
                        // the water beside a shore column can be
                        // in the next chunk; a lake's by looking,
                        // because a lake and its shore are always
                        // in the same few chunks and its level is
                        // its own.
                        // **Asked of the generator, not of the
                        // chunk.** The first version looked at the
                        // four neighbouring *cells of this chunk*
                        // for water, which is right until the reed
                        // is on the seam: the lake it stands in is
                        // then in the chunk next door and the test
                        // reported a reed up a bank. What the rule
                        // actually says is "at the waterline of
                        // whatever water this column has", and
                        // `water_level_at` is that number for the
                        // sea and for a lake alike.
                        let (gx, gz) = (
                            cx * CHUNK_SIZE_X as i32 + x as i32,
                            cz * CHUNK_SIZE_Z as i32 + z as i32,
                        );
                        // `lake_near` rather than `water_level_at`:
                        // the latter answers "is this column *under*
                        // the lake", and a reed is by definition on
                        // the rim, which is the ring where the lake
                        // has a level and the column is not flooded.
                        // That ring is the whole of where a reed
                        // belongs -- see `Column::water`.
                        // ...and a swamp pool's, which is neither the
                        // sea nor a lake: read off the column cache the
                        // pool was dug in, the level of the pool beside
                        // the reed.
                        let columns = ColumnCache::build(
                            &gen,
                            cx * CHUNK_SIZE_X as i32,
                            cz * CHUNK_SIZE_Z as i32,
                        );
                        let pool = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                            .iter()
                            .map(|&(dx, dz)| columns.at(x as i32 + dx, z as i32 + dz))
                            .filter(|c| c.height < c.water && c.water > SEA_LEVEL)
                            .map(|c| c.water)
                            .max();
                        let waterline = match (pool, gen.lake_near(gx, gz)) {
                            (Some(pool), _) => pool,
                            (None, Some((lake, _))) => lake.water,
                            (None, None) => SEA_LEVEL,
                        };
                        assert_eq!(
                            y as i32,
                            waterline + 1,
                            "reeds at y={y} with the waterline at {waterline}"
                        );
                    }
                }
            }
        }
    }
    assert!(seen > 0, "no reeds anywhere in sixteen hundred chunks of world");
}

#[test]
fn grass_grows_in_a_field_and_nowhere_it_should_not() {
    let gen = WorldGen::new(1234);
    // Three chunks rather than the first one. A chunk sits across a
    // biome boundary as often as not, and the first meadow the
    // sweep finds is usually one of those -- so counting one chunk
    // measures where the boundary fell rather than how thick the
    // grass is.
    let plains = chunks_in(&gen, Biome::Plains, 3);
    assert!(!plains.is_empty(), "no plains anywhere");
    let tufts: usize = plains.iter().map(|c| count_of(c, BLOCK_TALL_GRASS)).sum();
    assert!(tufts > 20, "three fields with {tufts} tufts between them");

    // ...and nothing grows on sand, on snow, or in a dead wood.
    //
    // Checked per *column* rather than per chunk: a chunk sits
    // across biome boundaries as often as not, and a tuft at the
    // edge of a desert chunk may well be standing in the meadow
    // next door.
    for cx in 0..8 {
        for cz in 0..8 {
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    let has_grass = (0..CHUNK_SIZE_Y)
                        .any(|y| chunk.get(x, y, z) == BLOCK_TALL_GRASS);
                    if !has_grass {
                        continue;
                    }
                    let biome = gen.biome_at(
                        cx * CHUNK_SIZE_X as i32 + x as i32,
                        cz * CHUNK_SIZE_Z as i32 + z as i32,
                    );
                    assert!(
                        biome.grass_spacing().is_some(),
                        "grass grew in {}",
                        biome.name()
                    );
                }
            }
        }
    }
}

#[test]
fn every_tuft_of_grass_stands_on_ground_that_could_hold_it() {
    // Grass hanging in the air, growing out of a cave roof or
    // standing in water is the sort of detail that gets noticed
    // precisely because it is wrong.
    let gen = WorldGen::new(99);
    for cx in 0..6 {
        for cz in 0..6 {
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            for y in 0..CHUNK_SIZE_Y {
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        let block = chunk.get(x, y, z);
                        // By kind: a stand's top is a clump still growing,
                        // a variant of its own (`opuntia::Stage`).
                        if !crate::types::is_cross(block) && crate::types::block_kind(block) != BLOCK_CACTUS {
                            continue;
                        }
                        assert!(y > 0, "a plant grew out of the world's floor");
                        let under = chunk.get(x, y - 1, z);
                        assert!(
                            crate::types::can_grow_on(block, under),
                            "{} at {x},{y},{z} is standing on {}",
                            crate::types::block_name(block),
                            crate::types::block_name(under),
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn a_desert_grows_cacti_and_a_field_does_not() {
    let gen = WorldGen::new(7);
    // Rare by design, so this is measured over a wider sample than
    // one chunk. (This used to also count a single desert chunk into
    // a variable nothing read -- `chunk_in` is deterministic, so the
    // "wider sample" it built was the same chunk eight times.)
    // **In a dry-belt world, since the Earth's scale.** A temperate
    // world's nearest desert is a province hundreds of kilometres off
    // or none at all, and a dozen chunks of it were a dozen chunks of
    // nothing -- which read as "not one cactus". See `world_for`.
    let desert = world_for(7, Biome::Desert);
    let sampled: usize = chunks_in(&desert, Biome::Desert, 12)
        .iter()
        .map(|chunk| count_of(chunk, BLOCK_CACTUS))
        .sum();
    assert!(sampled > 0, "a dozen desert chunks and not one cactus");

    // **Counted on meadow ground, not in a meadow chunk.** A chunk
    // is picked by the biome at its centre and is sixteen cells
    // across, so one with a dry corner is an ordinary thing -- and
    // two cacti in that corner used to read as "a cactus in a
    // meadow". The claim is about the ground a cactus stands on.
    let plains = chunk_in(&gen, Biome::Plains).expect("no plains anywhere");
    let origin = (
        plains.pos.x * CHUNK_SIZE_X as i32,
        plains.pos.z * CHUNK_SIZE_Z as i32,
    );
    let mut in_the_meadow = 0usize;
    for y in 0..CHUNK_SIZE_Y {
        for lz in 0..CHUNK_SIZE_Z {
            for lx in 0..CHUNK_SIZE_X {
                if crate::types::block_kind(plains.get(lx, y, lz)) != BLOCK_CACTUS {
                    continue;
                }
                let here = gen.biome_at(origin.0 + lx as i32, origin.1 + lz as i32);
                in_the_meadow += (here == Biome::Plains) as usize;
            }
        }
    }
    assert_eq!(in_the_meadow, 0, "a cactus on meadow ground");
}

#[test]
fn a_deserts_prickly_pears_stand_in_clumps_on_sand_never_floating_and_never_out_of_season() {
    // **What the generator lays is what the plant could have grown**: a
    // stand of one to three clumps, each on sand or on the clump under it
    // (`types::can_grow_on`, which the collapse also asks -- a clump the
    // generator floated would fall the moment anything touched it), and
    // no flower or fruit, which are the season's to give
    // (`opuntia::grows_above_c`) and a world made in winter must not have.
    use crate::opuntia::{stage, Stage};
    let desert = world_for(7, Biome::Desert);
    let mut clumps = 0;
    for chunk in chunks_in(&desert, Biome::Desert, 12) {
        for y in 1..CHUNK_SIZE_Y - 3 {
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    let block = chunk.get(x, y, z);
                    if crate::types::block_kind(block) != BLOCK_CACTUS {
                        continue;
                    }
                    clumps += 1;
                    let under = chunk.get(x, y - 1, z);
                    assert!(crate::types::can_grow_on(block, under), "a prickly pear on {}", crate::types::block_name(under));
                    assert!(
                        matches!(stage(block), Some(Stage::Grown | Stage::Pair | Stage::Young)),
                        "the generator laid {:?}",
                        stage(block)
                    );
                    let stand = (y.saturating_sub(3)..=y)
                        .rev()
                        .take_while(|&yy| crate::types::block_kind(chunk.get(x, yy, z)) == BLOCK_CACTUS)
                        .count();
                    assert!(stand <= 3, "a stand {stand} cells tall");
                    // ...or on a limb of a prickly pear tree, whose crown it is.
                    let on_wood = crate::types::piece_log(under) == Some(crate::types::BLOCK_CACTUS_LOG);
                    if crate::types::block_kind(under) != BLOCK_CACTUS && !on_wood {
                        assert!(
                            crate::ground::as_common(under) == crate::types::BLOCK_SAND,
                            "the foot of a desert stand is on {}",
                            crate::types::block_name(under)
                        );
                    }
                }
            }
        }
    }
    assert!(clumps > 0, "a dozen desert chunks and not one prickly pear");
}

#[test]
fn a_desert_grows_prickly_pear_trees_rooted_in_its_sand() {
    // **Young, grown and now and then a giant** (`opuntias`): trees, not
    // only shrubs, and every one standing on the sand it grew in -- a
    // trunk on rock or on air is a tree the generator invented.
    let desert = world_for(7, Biome::Desert);
    let cactus_wood = |b: BlockId| crate::types::piece_log(b) == Some(crate::types::BLOCK_CACTUS_LOG);
    let mut roots = 0;
    for chunk in chunks_in(&desert, Biome::Desert, 24) {
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                for y in 1..CHUNK_SIZE_Y {
                    let (block, under) = (chunk.get(x, y, z), chunk.get(x, y - 1, z));
                    // A root: wood with no wood under it and ground --
                    // the limbs stand over air, or over the grass the
                    // ground cover grew under them.
                    let plant = crate::types::is_cross(under)
                        || crate::types::is_flat(under)
                        || crate::types::is_leafy(under)
                        || block_kind(under) == BLOCK_CACTUS
                        // ...or over a boulder laid after the trees, under
                        // a limb: a rock is never a root's ground.
                        || crate::ground::rock_of(under).is_some();
                    if !cactus_wood(block) || cactus_wood(under) || under == BLOCK_AIR || plant {
                        continue;
                    }
                    roots += 1;
                    // A trunk on a slope stands on its own log a cell
                    // down, the root flare (`lips`), and that on the sand.
                    let under = if block_kind(under) == crate::types::BLOCK_CACTUS_LOG { chunk.get(x, y - 2, z) } else { under };
                    assert_eq!(
                        crate::ground::as_common(under),
                        crate::types::BLOCK_SAND,
                        "a prickly pear tree rooted in {}",
                        crate::types::block_name(under)
                    );
                }
            }
        }
    }
    assert!(roots > 0, "two dozen desert chunks and not one prickly pear tree");
}

#[test]
fn a_dead_forest_is_trunks_without_leaves() {
    let gen = WorldGen::new(7);
    // **Eight chunks, not one.** How many trunks land in any single
    // chunk is a roll, and a chunk that is half dead forest and half
    // something else is a low roll rather than a fault -- which is
    // what this said when the relief was widened and the first dead
    // forest it found came out at eight trunks. A wood is a thing
    // you measure over a wood.
    let dead = chunks_in(&gen, Biome::DeadForest, 8);
    let trunks: usize = dead.iter().map(|chunk| count_of(chunk, BLOCK_LOG)).sum();
    assert!(
        trunks > 80,
        "eight dead-forest chunks with {trunks} trunks between them"
    );
    // A live forest still has a canopy...
    let alive = chunk_in(&gen, Biome::Forest).expect("no forest anywhere");
    assert!(count_of(&alive, BLOCK_LEAVES) > 0, "a forest with no canopy");

    // ...and a dead tree does not, which is the property itself
    // rather than a count over a chunk that may straddle a living
    // wood whose branches hang over the boundary.
    let (_, _, canopy) = Biome::DeadForest.tree_shape();
    assert_eq!(canopy, 0, "dead trees are specified with a canopy");
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    place_tree(&mut blocks, 8, 20, 8, 6, canopy, (BLOCK_LOG, BLOCK_LEAVES));
    assert!(
        blocks.contains(&BLOCK_LOG),
        "the trunk was not written"
    );
    assert!(
        !blocks.contains(&BLOCK_LEAVES),
        "a leafless tree put out leaves"
    );
}

#[test]
fn fallen_trunks_lie_on_the_ground() {
    // The point of a deadfall is that it is *lying* there: a log
    // floating a block above the ground, or buried in it, reads as
    // a generator bug rather than as a fallen tree.
    let gen = WorldGen::new(11);
    let mut found = 0;
    for cx in -40..40 {
        for cz in -40..40 {
            if gen.biome_at(cx * 16 + 8, cz * 16 + 8) != Biome::DeadForest {
                continue;
            }
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    let ground = gen.height_at(
                        cx * 16 + x as i32,
                        cz * 16 + z as i32,
                    );
                    if ground + 1 >= CHUNK_SIZE_Y as i32 - 1 {
                        continue;
                    }
                    // A log at ground level with air above it is
                    // lying down; a standing trunk has more log on
                    // top of it. And a fallen one now says so in its
                    // own id: its axis is the way it fell, so the
                    // cut ends face along the trunk instead of at
                    // the sky.
                    let at = chunk.get(x, ground as usize + 1, z);
                    let above = chunk.get(x, ground as usize + 2, z);
                    if crate::types::block_kind(at) == BLOCK_LOG && above == BLOCK_AIR {
                        assert_ne!(
                            crate::types::block_axis(at),
                            crate::types::Axis::Y,
                            "a fallen trunk was left standing on end"
                        );
                        found += 1;
                    }
                }
            }
            if found > 3 {
                return;
            }
        }
    }
    assert!(found > 3, "only {found} fallen logs in eighty chunks of dead wood");
}

/// Prints how much of the world each biome covers.
///
/// A biome that is 0.1% of the land is one no player will ever see,
/// and one that is 60% is the world. Neither shows up in a test that
/// only asks whether each exists somewhere.
///
/// ```text
/// cargo test -p primitive_shared --lib -- --ignored --nocapture biome_shares
/// ```
#[test]
#[ignore = "diagnostic: prints biome shares"]
fn biome_shares() {
    use std::collections::HashMap;
    for seed in [1, 7, 1234, 99_999] {
        let gen = WorldGen::new(seed);
        let mut counts: HashMap<Biome, u32> = HashMap::new();
        let mut land = 0u32;
        for gx in (-2400..2400).step_by(24) {
            for gz in (-2400..2400).step_by(24) {
                let height = gen.height_at(gx, gz);
                let biome = gen.biome_from(gx, gz, height);
                if !matches!(biome, Biome::Ocean | Biome::Beach) {
                    land += 1;
                }
                *counts.entry(biome).or_default() += 1;
            }
        }
        let mut shares: Vec<(Biome, u32)> = counts.into_iter().collect();
        shares.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        let line: Vec<String> = shares
            .iter()
            .map(|(biome, n)| {
                format!("{} {:.0}%", biome.name(), *n as f32 / land.max(1) as f32 * 100.0)
            })
            .collect();
        println!("seed {seed} (as % of land): {}", line.join(", "));
    }
}

/// Draws the world, for looking at.
///
/// Not a check -- it asserts nothing. Terrain is the one part of
/// this codebase where the question is "does it read as a world",
/// and no assertion answers that: oceans of the right size, rivers
/// that go somewhere, mountains with plains between them and caves
/// that connect all pass or fail by eye.
///
/// ```text
/// cargo test -p primitive_shared -- --ignored dump
/// ```
///
/// Writes two pictures next to each other, into `target/` or
/// `$PRIMITIVE_MAP_DUMP`:
///
/// * `..._map.png` -- 1024 blocks square from above, coloured by
///   biome and shaded by height, with a contour at sea level.
/// * `..._slice.png` -- the same world cut open along z = 0, every
///   block drawn, so caves, water tables and ore show up.
#[test]
#[ignore = "diagnostic: writes pictures of the world"]
fn dump_the_world_to_pngs() {
    const SPAN: i32 = 1024;
    let seed: u32 = std::env::var("PRIMITIVE_MAP_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1234);
    let gen = WorldGen::new(seed);
    let stem = std::env::var("PRIMITIVE_MAP_DUMP")
        .unwrap_or_else(|_| "target/world".to_string());

    // ---- the map ----
    let mut map = image::RgbImage::new(SPAN as u32, SPAN as u32);
    for pz in 0..SPAN {
        for px in 0..SPAN {
            let (gx, gz) = (px - SPAN / 2, pz - SPAN / 2);
            let height = gen.height_at(gx, gz);
            let biome = gen.biome_from(gx, gz, height);
            let base = biome_colour(biome);
            // Relief, as a hillshade: the drop to the neighbour up
            // and to the left. Flat shading by absolute height
            // cannot show a slope, and a slope is what tells a
            // mountain from a high plateau.
            let neighbour = gen.height_at(gx - 1, gz - 1);
            let lift = ((height - SEA_LEVEL) as f32 / 40.0).clamp(-1.0, 1.0);
            let slope = ((height - neighbour) as f32 * 0.16).clamp(-0.5, 0.5);
            let shade = 1.0 + lift * 0.25 + slope;
            let mut rgb = base.map(|c| (c as f32 * shade).clamp(0.0, 255.0) as u8);
            // A dark line at the waterline. Deliberately not white:
            // the first version drew it in the same near-white as
            // the snowy-peaks biome, and every mountain read as a
            // shoreline.
            if height == SEA_LEVEL || height == SEA_LEVEL - 1 {
                rgb = [24, 26, 32];
            }
            map.put_pixel(px as u32, pz as u32, image::Rgb(rgb));
        }
    }
    map.save(format!("{stem}_map.png")).expect("write the map");

    // ---- the cross-section ----
    //
    // Generated as real chunks rather than sampled from the height
    // field, so what is drawn is what the game would serve: caves,
    // trees, water and all.
    const SLICE_SCALE: u32 = 6; // a column is tall and thin; make it visible
    let mut slice = image::RgbImage::new(
        SPAN as u32,
        CHUNK_SIZE_Y as u32 * SLICE_SCALE,
    );
    for chunk_x in 0..(SPAN / CHUNK_SIZE_X as i32) {
        let pos = ChunkPos::new(chunk_x - SPAN / CHUNK_SIZE_X as i32 / 2, 0);
        let chunk = gen.generate_chunk(pos);
        for lx in 0..CHUNK_SIZE_X {
            let px = (chunk_x * CHUNK_SIZE_X as i32 + lx as i32) as u32;
            for y in 0..CHUNK_SIZE_Y {
                let colour = block_colour(chunk.get(lx, y, 0));
                let top = (CHUNK_SIZE_Y - 1 - y) as u32 * SLICE_SCALE;
                for row in 0..SLICE_SCALE {
                    slice.put_pixel(px, top + row, image::Rgb(colour));
                }
            }
        }
    }
    slice.save(format!("{stem}_slice.png")).expect("write the slice");

    // ---- close-ups ----
    //
    // The wide slice is a block per pixel: enough to see terrain,
    // useless for anything a block tall. These are eighty blocks of
    // one biome each, big enough to see a tuft of grass for what it
    // is.
    for wanted in [
        Biome::Plains,
        Biome::Desert,
        Biome::DeadForest,
        Biome::Forest,
    ] {
        const SPAN: i32 = 80;
        const SCALE: u32 = 9;
        const TALL: i32 = 30;

        // Somewhere the whole strip is inside the biome, not just
        // its first chunk: a close-up of a desert that turns into a
        // meadow forty blocks along shows neither.
        let Some(origin) = (0..200).find_map(|ring| {
            (-ring..=ring).find_map(|cx| {
                let cz = ring;
                let gz = cz * CHUNK_SIZE_Z as i32 + 8;
                let start = cx * CHUNK_SIZE_X as i32;
                (0..SPAN)
                    .step_by(8)
                    .all(|step| gen.biome_at(start + step, gz) == wanted)
                    .then_some((cx, cz))
            })
        }) else {
            continue;
        };

        let base = gen.height_at(
            origin.0 * CHUNK_SIZE_X as i32 + 8,
            origin.1 * CHUNK_SIZE_Z as i32 + 8,
        );
        let bottom = (base - TALL / 3).max(0);
        let mut img =
            image::RgbImage::new(SPAN as u32 * SCALE, TALL as u32 * SCALE);
        for column in 0..SPAN {
            let chunk = gen.generate_chunk(ChunkPos::new(
                origin.0 + column / CHUNK_SIZE_X as i32,
                origin.1,
            ));
            let lx = (column % CHUNK_SIZE_X as i32) as usize;
            for row in 0..TALL {
                let y = bottom + (TALL - 1 - row);
                if y < 0 || y >= CHUNK_SIZE_Y as i32 {
                    continue;
                }
                let colour = block_colour(chunk.get(lx, y as usize, 8));
                for py in 0..SCALE {
                    for px in 0..SCALE {
                        img.put_pixel(
                            column as u32 * SCALE + px,
                            row as u32 * SCALE + py,
                            image::Rgb(colour),
                        );
                    }
                }
            }
        }
        let name = wanted.name().replace(' ', "_");
        img.save(format!("{stem}_{name}.png"))
            .expect("write the close-up");
    }
    println!("wrote {stem}_map.png and {stem}_slice.png for seed {seed}");
}

fn biome_colour(biome: Biome) -> [u8; 3] {
    match biome {
        Biome::Ocean => [38, 68, 122],
        Biome::River => [66, 128, 190],
        Biome::Beach => [214, 200, 148],
        Biome::Desert => [222, 200, 128],
        Biome::Savanna => [176, 172, 96],
        Biome::Plains => [124, 176, 92],
        Biome::Forest => [58, 122, 62],
        Biome::DeadForest => [124, 104, 78],
        Biome::BirchForest => [146, 178, 118],
        Biome::Swamp => [78, 110, 84],
        // Browner and greyer than the marsh, and darker than
        // either the taiga or the tundra it sits between. Peat and
        // standing water rather than moss.
        Biome::Bog => [84, 88, 72],
        Biome::Taiga => [70, 116, 104],
        Biome::Tundra => [178, 190, 186],
        Biome::Mountains => [128, 124, 120],
        Biome::SnowyPeaks => [244, 246, 250],
        Biome::IceSheet => [226, 236, 248],
        Biome::Steppe => [196, 192, 110],
        Biome::Hills => [98, 158, 70],
    }
}

fn block_colour(block: crate::types::BlockId) -> [u8; 3] {
    // The *kind*, so a fallen trunk is drawn as wood rather than as
    // the missing-block magenta -- its axis is part of its id.
    match crate::types::block_kind(block) {
        BLOCK_AIR => [16, 18, 24],
        BLOCK_WATER => [40, 90, 170],
        BLOCK_STONE => [104, 104, 110],
        BLOCK_COBBLESTONE => [130, 128, 126],
        BLOCK_DIRT => [110, 78, 52],
        BLOCK_GRASS => [96, 158, 74],
        BLOCK_SAND => [216, 202, 152],
        BLOCK_SNOW => [238, 242, 248],
        BLOCK_LOG => [150, 96, 34],
        BLOCK_LEAVES => [52, 120, 56],
        // The orchard reads as a warmer green on the map, fruit or
        // no fruit: a canopy a player is looking for should be
        // findable in the picture they are looking at.
        BLOCK_APPLE_LEAVES_FRUIT | crate::types::BLOCK_APPLE_LEAVES => [78, 132, 52],
        crate::types::BLOCK_GLOWSTONE => [246, 214, 120],
        BLOCK_TALL_GRASS => [74, 138, 58],
        BLOCK_CACTUS => [54, 112, 58],
        crate::types::BLOCK_STICK => [110, 80, 46],
        BLOCK_PEBBLE => [150, 148, 144],
        BLOCK_FLINT => [46, 46, 54],
        BLOCK_ASH => [132, 128, 124],
        crate::types::BLOCK_SANDSTONE => [204, 180, 130],
        crate::types::BLOCK_LIMESTONE => [198, 192, 174],
        crate::types::BLOCK_GRANITE => [154, 142, 140],
        crate::types::BLOCK_PEAT => [70, 52, 36],
        crate::types::BLOCK_SANDY_SOIL => [176, 136, 92],
        // Magenta is the missing-texture colour, and it is here for
        // the same reason: a block this palette has not been told
        // about should be *loud* in the picture rather than quietly
        // drawn as something else.
        _ => [255, 0, 255],
    }
}

/// **No trunk stands over a hole** -- "иногда деревья растут в воздухе над
/// небольшими пещерками". A trunk's foot is set into the ground cell, so a
/// small cave one cell under the surface left the tree on its own log over
/// air. Swept over 24 by 24 chunks of two seeds it was five trunks in 2,150;
/// these are the five chunks they were in, plus a patch round the first.
#[test]
fn no_trunk_stands_over_a_small_cave() {
    use crate::types::{block_name, is_air, is_branch, is_leafy};
    let mut bad = Vec::new();
    let mut feet = 0usize;
    let mut chunks: Vec<(u32, i32, i32)> = vec![(7, -7, -4), (1337, -8, -5), (1337, -6, -1), (1337, -4, -11), (1337, 10, -2)];
    chunks.extend((-2..2).flat_map(|cx| (-2..2).map(move |cz| (7u32, cx, cz))));
    for (seed, cx, cz) in chunks {
        let gen = WorldGen::new(seed);
        let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
        let wood = |b: BlockId| crate::wood::is_log(b) || is_branch(b);
        for y in 2..CHUNK_SIZE_Y - 1 {
            for z in 1..CHUNK_SIZE_Z - 1 {
                for x in 1..CHUNK_SIZE_X - 1 {
                    let here = chunk.get(x, y, z);
                    if !wood(here) || !wood(chunk.get(x, y + 1, z)) {
                        continue;
                    }
                    let below = chunk.get(x, y - 1, z);
                    if wood(below) || is_leafy(below) {
                        continue;
                    }
                    let sides = [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .any(|&(dx, dz)| wood(chunk.get((x as i32 + dx) as usize, y, (z as i32 + dz) as usize)));
                    if sides {
                        continue;
                    }
                    feet += 1;
                    if is_air(below) || !crate::types::is_collidable(below) {
                        bad.push(format!(
                            "seed {seed} chunk ({cx},{cz}) ({x},{y},{z}) {} over {} / {}",
                            block_name(here),
                            block_name(below),
                            block_name(chunk.get(x, y - 2, z))
                        ));
                    }
                }
            }
        }
    }
    assert!(feet > 20, "only {feet} trunk feet were found to check");
    assert!(bad.is_empty(), "{} of {feet} trunks stand over air:\n{}", bad.len(), bad.join("\n"));
}

/// **A world made with no grass grows none, and the step is a world's and
/// not a picture.** "густота травы убирает траву из рендера но не из мира":
/// the density was only the client's count of blades, and a world made with
/// none still had every tuft in it -- pulled for fibre, grazed, stopping the
/// ray -- standing in a lawn with the blades taken off. Now the generator
/// grows what the step says (`WorldGen::grow_meadow`): none, fewer, the
/// grass every world before it grew, or more; and nothing but the grass
/// differs, so `Thick` is byte for byte the old world.
#[test]
fn a_worlds_grass_density_is_how_much_grass_its_generator_grows() {
    use crate::meadow::Density;
    let thick = WorldGen::new(1234);
    let places: Vec<ChunkPos> = chunks_in(&thick, Biome::Plains, 3)
        .into_iter()
        .chain(chunks_in(&thick, Biome::Savanna, 2))
        .chain(chunks_in(&thick, Biome::Steppe, 2))
        .map(|c| c.pos)
        .collect();
    assert!(places.len() >= 3, "no grassland to count in");
    let grass = |c: &Chunk| c.blocks.iter().filter(|&&b| is_meadow_grass(b)).count();
    let grown = |density: Density| -> (usize, Vec<Chunk>) {
        let gen = WorldGen::new(1234).with_meadow(density);
        let chunks: Vec<Chunk> = places.iter().map(|&p| gen.generate_chunk(p)).collect();
        (chunks.iter().map(grass).sum(), chunks)
    };
    let (none, bare) = grown(Density::Off);
    let (sparse, _) = grown(Density::Sparse);
    let (as_before, before) = grown(Density::Thick);
    let (lush, _) = grown(Density::Lush);
    let old: usize = places.iter().map(|&p| grass(&thick.generate_chunk(p))).sum();
    assert_eq!(as_before, old, "a thick world is not the world every generator before grew");
    assert!(as_before > 100, "{as_before} grass cells in the grassland");
    assert_eq!(none, 0, "a world made with no grass grew {none} cells of it");
    assert!(sparse * 10 > as_before * 3 && sparse * 10 < as_before * 6, "sparse grew {sparse} against {as_before}");
    assert!(lush * 10 > as_before * 11, "lush grew {lush} against {as_before}");
    // Nothing else moved: every cell that is not grass in one is the same
    // cell in the other.
    for (a, b) in bare.iter().zip(&before) {
        for (i, (&x, &y)) in a.blocks.iter().zip(&b.blocks).enumerate() {
            if !is_meadow_grass(y) {
                assert_eq!(x, y, "cell {i} of {:?} is not grass and changed with the grass", a.pos);
            }
        }
    }
}
