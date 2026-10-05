
use super::*;
use primitive_shared::types::{BLOCK_GRASS, BLOCK_STONE, BLOCK_WATER};

#[test]
fn each_step_of_the_quality_setting_gives_up_more_than_the_one_above_it() {
    // **The three steps have to be three different bargains**, or
    // the row is a decoration. What each gives up is written out in
    // `Quality`; this is the statement that they differ, in the
    // direction the words promise.
    //
    // The gentle one keeps the light, which is where the saving
    // actually comes from (see `Neighbourhood::mark_coarse`) -- so
    // it is the step that costs frames and buys the picture back.
    assert!(!Quality::Fine.flat_light());
    assert!(Quality::Normal.flat_light());
    assert!(Quality::Coarse.flat_light());

    // ...and the grass goes further out with every step down.
    assert!(keeps_sprites(1, Quality::Fine));
    assert!(keeps_sprites(2, Quality::Fine));
    assert!(keeps_sprites(1, Quality::Normal));
    assert!(!keeps_sprites(2, Quality::Normal));
    assert!(!keeps_sprites(1, Quality::Coarse));
    assert!(!keeps_sprites(2, Quality::Coarse));

    // Full detail is full detail whatever the quality says: the
    // setting is about coarse chunks, and a chunk at level zero is
    // not one.
    for quality in Quality::ALL {
        assert!(keeps_sprites(0, quality), "{} dropped the grass under the player's feet", quality.name());
    }
}

#[test]
fn the_gentle_step_leaves_a_coarse_chunk_its_own_lighting() {
    // The one thing `Quality::Fine` is *for*, checked where it
    // happens rather than through the frame: the blocks are still
    // merged, and the light is still the light the world computed.
    // A chunk that came back flat-lit here would be the setting
    // doing nothing at all, which is exactly the failure a row
    // three words wide invites.
    let meadow = |x: usize, y: usize, z: usize| {
        let _ = (x, z);
        if y < 20 { BLOCK_STONE } else { BLOCK_AIR }
    };
    let mut fine = box_of(meadow);
    coarsen(&mut fine, 1, Quality::Fine);
    assert!(!fine.is_coarse(), "the gentle step flattened the light");

    let mut normal = box_of(meadow);
    coarsen(&mut normal, 1, Quality::Normal);
    assert!(normal.is_coarse(), "the normal step kept the real light");
}

/// A neighbourhood whose own cells are set by a closure, with the
/// ceiling worked out the way `fill` would.
fn box_of(mut cell: impl FnMut(usize, usize, usize) -> BlockId) -> Neighbourhood {
    let mut cache = Neighbourhood::default();
    for y in 0..CHUNK_SIZE_Y {
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                cache.set_own_cell(x, y, z, cell(x, y, z), 0x0F);
            }
        }
    }
    cache.recompute_ceiling();
    cache
}

#[test]
fn a_coarse_cell_is_solid_wherever_any_of_its_blocks_was() {
    // **The rule the seam rests on.** If a coarse cell could be
    // emptier than the world it stands for, the chunk next door --
    // which culls its own faces against the *real* blocks here --
    // would hide a face with nothing behind it, and the player would
    // see through the world along the boundary.
    let mut cache = box_of(|x, y, z| {
        // One solid block in each 2x2 column of the floor.
        if y == 0 && x % 2 == 0 && z % 2 == 0 {
            BLOCK_STONE
        } else {
            BLOCK_AIR
        }
    });
    coarsen(&mut cache, 1, Quality::Normal);
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            assert_eq!(
                cache.own_cell(x, 0, z).0,
                BLOCK_STONE,
                "({x}, 0, {z}) emptied out where the world had stone in its cell"
            );
        }
    }
}

#[test]
fn coarsening_never_grows_a_trunk_into_the_air_beside_it() {
    // **The bare brown posts on the mountain.** A log counted toward
    // its cell's material like rock, so a trunk alone in its layer
    // came out a 2x2 column, and the air pockets beside a trunk inside
    // a crown became bark standing out of the leaves -- ninety blocks
    // from a player once a mountain coarsened at half the setting.
    // See `carried_whole`.
    //
    // Stated as the property rather than the picture: after
    // coarsening, at every level, the wood and the leaves are exactly
    // where they were, and no other cell has become wood. A slope runs
    // under the trees so that some trunk cells share their layer with
    // rock, which is the case where the trunk used to turn into stone.
    use primitive_shared::types::{block_name, BLOCK_BIRCH_LOG, BLOCK_LEAVES, BLOCK_LOG};
    let world = |x: usize, y: usize, z: usize| {
        let ground = 10 + (x + z) / 3;
        if y <= ground {
            BLOCK_STONE
        } else if (x, z) == (5, 5) && y <= 22 {
            BLOCK_LOG
        } else if (x, z) == (10, 9) && y <= 26 {
            BLOCK_BIRCH_LOG
        } else if (18..=22).contains(&y) && x.abs_diff(5) <= 2 && z.abs_diff(5) <= 2 && !(x + y + z).is_multiple_of(3) {
            // A crown with pockets of air in it, as a tapering one has.
            BLOCK_LEAVES
        } else {
            BLOCK_AIR
        }
    };
    let is_wood = |id: BlockId| matches!(id, BLOCK_LOG | BLOCK_BIRCH_LOG);
    // `block_name` has no row for air, and "which was ?" says nothing.
    let block_name = |id: BlockId| if id == BLOCK_AIR { "air" } else { block_name(id) };
    for level in 1..=MAX_LEVEL {
        let before = box_of(world);
        let mut after = box_of(world);
        coarsen(&mut after, level, Quality::Normal);
        let mut grown_rock = 0;
        for y in 0..CHUNK_SIZE_Y {
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    let (was, now) = (before.own_cell(x, y, z).0, after.own_cell(x, y, z).0);
                    if is_wood(was) || was == BLOCK_LEAVES {
                        assert_eq!(
                            now,
                            was,
                            "level {level} turned the {} at ({x}, {y}, {z}) into {}",
                            block_name(was),
                            block_name(now)
                        );
                    }
                    assert!(
                        !is_wood(now) || now == was,
                        "level {level} grew {} into ({x}, {y}, {z}), which was {}",
                        block_name(now),
                        block_name(was)
                    );
                    grown_rock += usize::from(was == BLOCK_AIR && now == BLOCK_STONE);
                }
            }
        }
        assert!(
            grown_rock > 0,
            "level {level}: the slope did not coarsen at all, so the fixture tests nothing"
        );
    }
}

#[test]
fn coarsening_never_removes_solid_matter() {
    // The general form of the rule above, over a whole hillside: for
    // every cell that was opaque, the coarse world is opaque there
    // too. Stated as an inclusion rather than as a shape, because
    // that inclusion is exactly the seam argument.
    let height = |x: usize, z: usize| 8 + (x * 7 + z * 3) % 11;
    let before = box_of(|x, y, z| {
        if y <= height(x, z) {
            BLOCK_STONE
        } else {
            BLOCK_AIR
        }
    });
    for level in 1..=MAX_LEVEL {
        let mut after = box_of(|x, y, z| {
            if y <= height(x, z) {
                BLOCK_STONE
            } else {
                BLOCK_AIR
            }
        });
        coarsen(&mut after, level, Quality::Normal);
        for y in 0..CHUNK_SIZE_Y {
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    if is_opaque(before.own_cell(x, y, z).0) {
                        assert!(
                            is_opaque(after.own_cell(x, y, z).0),
                            "level {level} lost the solid block at ({x}, {y}, {z})"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn the_skyline_of_a_coarse_chunk_is_the_highest_of_the_columns_it_covers() {
    // The vertical factor is 1, so the coarse ground stands at a
    // real height and not at a rounded one -- which is why flat
    // country shows no terrace at the boundary at all. What it
    // *does* do is take the tallest of the columns it merges.
    let mut cache = box_of(|x, _y, _z| if x == 0 { BLOCK_STONE } else { BLOCK_AIR });
    // Only x == 0 is solid, so column 1 is empty and the pair must
    // come out solid together.
    coarsen(&mut cache, 1, Quality::Normal);
    assert_eq!(cache.own_cell(1, 0, 0).0, BLOCK_STONE);
    assert_eq!(cache.own_cell(1, 30, 0).0, BLOCK_STONE);
    assert_eq!(
        cache.own_cell(2, 0, 0).0,
        BLOCK_AIR,
        "the next coarse cell along had nothing solid in it and must stay empty"
    );
}

#[test]
fn water_keeps_its_own_level_through_every_band() {
    // A sea whose surface rose a block at the boundary would show a
    // step across the whole horizon, which is the one artefact a
    // shoreline cannot hide.
    let sea = 20;
    for level in 1..=MAX_LEVEL {
        let mut cache = box_of(|_x, y, _z| {
            if y < 4 {
                BLOCK_STONE
            } else if y <= sea {
                BLOCK_WATER
            } else {
                BLOCK_AIR
            }
        });
        coarsen(&mut cache, level, Quality::Normal);
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                assert_eq!(
                    cache.own_cell(x, sea, z).0,
                    BLOCK_WATER,
                    "level {level} moved the surface at ({x}, {z})"
                );
                assert_eq!(
                    cache.own_cell(x, sea + 1, z).0,
                    BLOCK_AIR,
                    "level {level} raised the sea at ({x}, {z})"
                );
            }
        }
    }
}

#[test]
fn a_coarse_cell_takes_the_material_most_of_it_was_made_of() {
    // Grass over dirt: the surface has to stay grass, or a distant
    // meadow turns the colour of what is under it.
    let mut cache = box_of(|x, y, _z| {
        if y > 0 {
            BLOCK_AIR
        } else if x < 3 {
            BLOCK_GRASS
        } else {
            BLOCK_STONE
        }
    });
    coarsen(&mut cache, 1, Quality::Normal);
    assert_eq!(cache.own_cell(0, 0, 0).0, BLOCK_GRASS);
    assert_eq!(cache.own_cell(1, 0, 0).0, BLOCK_GRASS);
    // x = 2 is grass and x = 3 is stone, one each: the tie goes to
    // whichever the scan met first, which is a fixed order, so the
    // chunk looks the same after every remesh.
    let tied = cache.own_cell(2, 0, 0).0;
    assert_eq!(tied, cache.own_cell(3, 0, 0).0);
}

/// Terrain jagged enough that every column differs from its
/// neighbours: the worst case for a boundary between two levels,
/// and the only kind of terrain where a hole would show.
fn seam_height(gx: i32, gz: i32) -> i32 {
    8 + (gx * 5 + gz * 11).rem_euclid(13)
}

/// Nine chunks of it, addressable the way the mesher addresses the
/// world.
struct SeamWorld {
    chunks: std::collections::HashMap<primitive_shared::types::ChunkPos, Vec<BlockId>>,
}

impl SeamWorld {
    fn new() -> Self {
        use primitive_shared::types::{Chunk, CHUNK_VOLUME};
        let mut chunks = std::collections::HashMap::new();
        for cx in -1..=2 {
            for cz in -1..=1 {
                let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
                for lz in 0..CHUNK_SIZE_Z {
                    for lx in 0..CHUNK_SIZE_X {
                        let gx = cx * CHUNK_SIZE_X as i32 + lx as i32;
                        let gz = cz * CHUNK_SIZE_Z as i32 + lz as i32;
                        let top = seam_height(gx, gz) as usize;
                        for y in 0..=top {
                            blocks[Chunk::index(lx, y, lz)] = if y == top {
                                BLOCK_GRASS
                            } else {
                                BLOCK_STONE
                            };
                        }
                    }
                }
                chunks.insert(primitive_shared::types::ChunkPos::new(cx, cz), blocks);
            }
        }
        Self { chunks }
    }
}

impl primitive_shared::lighting::BlockSource for SeamWorld {
    fn block_at(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
        use primitive_shared::types::Chunk;
        if gy < 0 || gy >= CHUNK_SIZE_Y as i32 {
            return Some(BLOCK_AIR);
        }
        let pos = primitive_shared::types::ChunkPos::new(
            gx.div_euclid(CHUNK_SIZE_X as i32),
            gz.div_euclid(CHUNK_SIZE_Z as i32),
        );
        let lx = gx.rem_euclid(CHUNK_SIZE_X as i32) as usize;
        let lz = gz.rem_euclid(CHUNK_SIZE_Z as i32) as usize;
        self.chunks
            .get(&pos)
            .map(|blocks| blocks[Chunk::index(lx, gy as usize, lz)])
    }

    fn chunk_data(&self, pos: primitive_shared::types::ChunkPos) -> Option<&[BlockId]> {
        self.chunks.get(&pos).map(|blocks| blocks.as_slice())
    }
}

/// Which cells of one plane of a chunk's mesh have anything drawn
/// over them, as a `[y][z]` grid.
///
/// Rasterised from the triangles rather than counted as quads,
/// because the greedy merge means a quad can be any size and the
/// T-junction pass can give it more than four corners. What the
/// question is really asking is "is this square of the seam covered
/// by anything at all", and that is a coverage test.
fn plane_coverage(
    buffers: &crate::engine::mesh::MeshBuffers,
    face: usize,
    plane: f32,
) -> Vec<Vec<bool>> {
    let mut covered = vec![vec![false; CHUNK_SIZE_Z]; CHUNK_SIZE_Y];
    let range = buffers.solid_groups[face] as usize..buffers.solid_groups[face + 1] as usize;
    for triangle in buffers.indices[range].chunks_exact(3) {
        let corners: Vec<[f32; 3]> = triangle
            .iter()
            .map(|i| buffers.vertices[*i as usize].position)
            .collect();
        if corners.iter().any(|c| (c[0] - plane).abs() > 1e-4) {
            continue;
        }
        let flat: Vec<(f32, f32)> = corners.iter().map(|c| (c[1], c[2])).collect();
        let (mut y0, mut y1) = (f32::MAX, f32::MIN);
        let (mut z0, mut z1) = (f32::MAX, f32::MIN);
        for (y, z) in &flat {
            y0 = y0.min(*y);
            y1 = y1.max(*y);
            z0 = z0.min(*z);
            z1 = z1.max(*z);
        }
        let rows = covered
            .iter_mut()
            .enumerate()
            .take((y1.ceil() as usize).min(CHUNK_SIZE_Y))
            .skip(y0.floor().max(0.0) as usize);
        for (y, row) in rows {
            let cells = row
                .iter_mut()
                .enumerate()
                .take((z1.ceil() as usize).min(CHUNK_SIZE_Z))
                .skip(z0.floor().max(0.0) as usize);
            for (z, cell) in cells {
                let point = (y as f32 + 0.5, z as f32 + 0.5);
                // Sign of the cross product against each edge, with
                // a point on an edge counting as inside: a rectangle
                // is two triangles and its diagonal runs straight
                // through the centres of its cells.
                let side = |a: (f32, f32), b: (f32, f32)| {
                    (point.0 - b.0) * (a.1 - b.1) - (a.0 - b.0) * (point.1 - b.1)
                };
                let d = [
                    side(flat[0], flat[1]),
                    side(flat[1], flat[2]),
                    side(flat[2], flat[0]),
                ];
                let outside = d.iter().any(|v| *v < -1e-4) && d.iter().any(|v| *v > 1e-4);
                if !outside {
                    *cell = true;
                }
            }
        }
    }
    covered
}

/// What a band of the world actually costs, level by level.
///
/// ```text
/// cargo test -p primitive_client --lib what_a_coarse_chunk_costs \
///     -- --ignored --nocapture
/// ```
///
/// A measurement, not an assertion: the number that decides whether
/// this feature is worth its complexity is how many triangles a
/// chunk of *real* terrain loses, and that is a property of the
/// world generator rather than of anything here.
#[test]
#[ignore = "a measurement, not an assertion -- run it explicitly"]
fn what_a_coarse_chunk_costs() {
    use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{Chunk, ChunkPos};

    struct Generated {
        chunks: std::collections::HashMap<ChunkPos, Chunk>,
    }
    impl primitive_shared::lighting::BlockSource for Generated {
        fn block_at(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
            if gy < 0 || gy >= CHUNK_SIZE_Y as i32 {
                return Some(BLOCK_AIR);
            }
            let pos = ChunkPos::new(
                gx.div_euclid(CHUNK_SIZE_X as i32),
                gz.div_euclid(CHUNK_SIZE_Z as i32),
            );
            self.chunks.get(&pos).map(|chunk| {
                chunk.get(
                    gx.rem_euclid(CHUNK_SIZE_X as i32) as usize,
                    gy as usize,
                    gz.rem_euclid(CHUNK_SIZE_Z as i32) as usize,
                )
            })
        }
        fn chunk_data(&self, pos: ChunkPos) -> Option<&[BlockId]> {
            self.chunks.get(&pos).map(|chunk| chunk.blocks.as_slice())
        }
    }

    // The world the benchmark is run in.
    let generator = primitive_shared::worldgen::WorldGen::new(4242);
    // Centred where the benchmark stands in the world `far`: the
    // shore at (-15.5, 24, 16.5), which is chunk (-1, 1). A patch
    // round the origin would have been three quarters open sea, and
    // the sea is the one thing this feature deliberately does not
    // touch.
    let centre = ChunkPos::new(-1, 1);
    let radius = 10;
    let mut world = Generated {
        chunks: std::collections::HashMap::new(),
    };
    for cx in centre.x - radius..=centre.x + radius {
        for cz in centre.z - radius..=centre.z + radius {
            let pos = ChunkPos::new(cx, cz);
            world.chunks.insert(pos, generator.generate_chunk(pos));
        }
    }
    let mut light = LightMap::new();
    for cx in centre.x - radius..=centre.x + radius {
        for cz in centre.z - radius..=centre.z + radius {
            light.load_chunk(&world, ChunkPos::new(cx, cz));
        }
    }

    // How much variety the merge has to swallow, before any of it
    // is meshed: distinct tint bytes and distinct surface heights
    // over one chunk of meadow.
    {
        use std::collections::HashSet;
        let mut tints: HashSet<u32> = HashSet::new();
        let mut heights: HashSet<i32> = HashSet::new();
        let mut surfaces = 0;
        let chunk = &world.chunks[&centre];
        for lz in 0..CHUNK_SIZE_Z {
            for lx in 0..CHUNK_SIZE_X {
                for y in (0..CHUNK_SIZE_Y).rev() {
                    let id = chunk.get(lx, y, lz);
                    if id == BLOCK_AIR {
                        continue;
                    }
                    surfaces += 1;
                    heights.insert(y as i32);
                    if primitive_shared::types::is_foliage(id) {
                        let (t, h) = generator.climate_column(
                            centre.x * CHUNK_SIZE_X as i32 + lx as i32,
                            centre.z * CHUNK_SIZE_Z as i32 + lz as i32,
                        );
                        tints.insert(crate::engine::mesh::pack_tint(
                            primitive_shared::worldgen::cooled_by_altitude(t, y as i32, generator.lapse_stretch()),
                            h,
                        ));
                    }
                    break;
                }
            }
        }
        println!(
            "one chunk: {surfaces} surface columns, {} distinct heights, {} distinct tints",
            heights.len(),
            tints.len()
        );
    }

    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    println!();
    println!(
        "level  solid tris  leaf tris  sprite tris  water tris  vertices               [+Y -Y +X -X +Z -Z]"
    );
    for level in 0..=MAX_LEVEL {
        let (mut solid, mut leaf, mut sprite, mut water, mut vertices) = (0, 0, 0, 0, 0);
        let mut by_face = [0u32; 6];
        for cx in centre.x - radius + 1..=centre.x + radius - 1 {
            for cz in centre.z - radius + 1..=centre.z + radius - 1 {
                let pos = ChunkPos::new(cx, cz);
                let mut cache = Neighbourhood::default();
                cache.fill(pos, &world, &light);
                coarsen(&mut cache, level, Quality::Normal);
                let mut out = MeshBuffers::default();
                build_mesh(pos, &cache, &layers, &generator, &mut out);
                solid += out.solid_index_count / 3;
                leaf += (out.leaf_end - out.solid_index_count) / 3;
                sprite += (out.sprite_end - out.leaf_end) / 3;
                water += (out.indices.len() as u32 - out.sprite_end) / 3;
                vertices += out.vertices.len() as u32;
                for (face, total) in by_face.iter_mut().enumerate() {
                    *total += (out.solid_groups[face + 1] - out.solid_groups[face]) / 3;
                }
            }
        }
        println!(
            "{level:5}  {solid:10}  {leaf:9}  {sprite:11}  {water:10}  {vertices:8}  {by_face:?}"
        );
    }
}

#[test]
fn a_coarse_chunk_beside_a_fine_one_leaves_no_hole_in_the_seam() {
    // **The artefact this whole design is arranged around.** The
    // chunk at full detail culls its faces against the *real* blocks
    // next door; the coarse chunk draws a blockier version of them.
    // If the coarse version could ever hold less matter than the
    // real one, the fine chunk would hide a face with nothing behind
    // it and the player would see through the ground along a chunk
    // boundary -- from ten chunks away, as a moving line.
    //
    // So: mesh the pair, and check that every square of the plane
    // between them where one side is solid and the other is not has
    // something drawn over it, by one of the two.
    use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{Chunk, ChunkPos};

    let world = SeamWorld::new();
    let mut light = LightMap::new();
    for cx in -1..=2 {
        for cz in -1..=1 {
            light.load_chunk(&world, ChunkPos::new(cx, cz));
        }
    }
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let generator = primitive_shared::worldgen::WorldGen::new(0);

    for level in 1..=MAX_LEVEL {
        let fine_pos = ChunkPos::new(0, 0);
        let mut fine_cache = Neighbourhood::default();
        fine_cache.fill(fine_pos, &world, &light);
        let mut fine = MeshBuffers::default();
        build_mesh(fine_pos, &fine_cache, &layers, &generator, &mut fine);

        let coarse_pos = ChunkPos::new(1, 0);
        let mut coarse_cache = Neighbourhood::default();
        coarse_cache.fill(coarse_pos, &world, &light);
        coarsen(&mut coarse_cache, level, Quality::Normal);
        let mut coarse = MeshBuffers::default();
        build_mesh(coarse_pos, &coarse_cache, &layers, &generator, &mut coarse);

        // +X faces of the fine chunk sit on its own x = 16;
        // -X faces of the coarse chunk sit on its x = 0. The same
        // plane of the world. See `mesh::faces()` for the order.
        let from_fine = plane_coverage(&fine, 2, CHUNK_SIZE_X as f32);
        let from_coarse = plane_coverage(&coarse, 3, 0.0);

        let mut mismatches = 0;
        for y in 0..CHUNK_SIZE_Y {
            for z in 0..CHUNK_SIZE_Z {
                let near =
                    is_opaque(world.chunks[&fine_pos][Chunk::index(CHUNK_SIZE_X - 1, y, z)]);
                let far = is_opaque(coarse_cache.own_cell(0, y, z).0);
                if near == far {
                    continue; // both solid, or both open: nothing to close
                }
                mismatches += 1;
                assert!(
                    from_fine[y][z] || from_coarse[y][z],
                    "level {level}: nothing drawn over ({y}, {z}) of the seam, \
                     where one side is solid and the other is not"
                );
            }
        }
        assert!(
            mismatches > 20,
            "level {level}: only {mismatches} squares of the seam disagreed -- \
             the fixture is too smooth to be testing anything"
        );
    }
}

#[test]
fn a_chunk_on_the_threshold_does_not_flicker_between_two_levels() {
    // **The dithering this exists to stop.** The distance is a float
    // that wanders either side of the line as the player breathes,
    // and every crossing is a remesh and an upload.
    let lod = 10;
    // Standing exactly on the line, a fine chunk stays fine...
    assert_eq!(level_at(10.0, lod, 0), 0);
    // ...and a coarse one stays coarse.
    assert_eq!(level_at(10.0, lod, 1), 1);
    // It takes a whole chunk past the line either way.
    assert_eq!(level_at(11.0, lod, 0), 1);
    assert_eq!(level_at(8.9, lod, 1), 0);
}

#[test]
fn a_stone_keeps_its_thickness_near_and_does_not_flicker_on_the_line() {
    let line = RELIEF_CHUNKS;
    let thick = |distance: f32, current| stones_at(distance, line, current) != StoneDetail::Flat;
    // Near: solid, whatever it was.
    assert!(thick(0.0, StoneDetail::Flat) && thick(0.0, StoneDetail::Full));
    // On the line it stays what it was built as...
    assert!(thick(line as f32, StoneDetail::Full));
    assert!(!thick(line as f32, StoneDetail::Flat));
    // ...and it takes a chunk past the line either way to change.
    assert!(!thick(line as f32 + HYSTERESIS, StoneDetail::Full));
    assert!(thick(line as f32 - HYSTERESIS - 0.1, StoneDetail::Flat));
    // Far: flat.
    assert!(!thick(24.0, StoneDetail::Full) && !thick(24.0, StoneDetail::Flat));
}

#[test]
fn a_relief_distance_of_zero_lays_every_stone_flat() {
    // Zero is the setting's "off": the flat quads the game drew before
    // stones had a thickness, under the player's own feet included.
    for distance in [0.0, 1.0, 3.0, 50.0] {
        assert_eq!(
            stones_at(distance, 0, StoneDetail::Full),
            StoneDetail::Flat,
            "a stone {distance} chunks off kept its thickness at zero"
        );
        assert_eq!(stones_at(distance, 0, StoneDetail::Flat), StoneDetail::Flat);
    }
}

#[test]
fn the_see_through_canopy_line_does_not_flicker_as_the_player_walks_along_it() {
    // **The remesh this exists to stop.** A chunk's distance is a float
    // that wanders either side of the line with every step, and each
    // flip is a rebuild and an upload of a chunk of forest. Walk a chunk
    // back and forth across the line in tenths and count the flips:
    // once out and once back per trip, never more.
    let line = 6;
    let mut built = true;
    let mut flips = 0;
    let mut walk: Vec<f32> = Vec::new();
    for _ in 0..3 {
        walk.extend((0..=40).map(|i| 4.5 + i as f32 * 0.1)); // out past 7
        walk.extend((0..=40).map(|i| 8.5 - i as f32 * 0.1)); // back inside 5
    }
    for distance in walk {
        let now = leaves_see_through_at(distance, line, built);
        flips += usize::from(now != built);
        built = now;
    }
    assert_eq!(flips, 6, "three trips across the line flipped the canopy {flips} times");
    // Wandering a chunk either side of the line flips nothing.
    for distance in [5.1, 6.0, 6.9, 6.0, 5.1] {
        assert!(leaves_see_through_at(distance, line, true));
        assert!(!leaves_see_through_at(distance, line, false));
    }
}

#[test]
fn a_crown_keeps_its_inside_only_inside_the_near_line_and_never_flickers_on_it() {
    // The faces between two leaves of one crown are drawn near -- where a
    // player looks up through a tree -- and nowhere past
    // `CROWN_INSIDES_CHUNKS`, whatever the see-through setting says; and
    // a chunk walked back and forth across the line is rebuilt once out
    // and once back per trip, as the canopy line is.
    let line = CROWN_INSIDES_CHUNKS as f32;
    for distance in [0.0, 0.5, 2.0, line - 1.5] {
        assert!(crowns_keep_insides_at(distance, true), "a crown {distance} chunks off lost its inside");
        assert!(crowns_keep_insides_at(distance, false), "a crown {distance} chunks off did not get its inside back");
    }
    for distance in [line + 1.5, 12.0, 24.0, 40.0] {
        assert!(!crowns_keep_insides_at(distance, true), "a crown {distance} chunks off kept its inside");
    }
    let mut built = true;
    let mut flips = 0;
    for _ in 0..3 {
        let out = (0..=40).map(|i| line - 1.5 + i as f32 * 0.1);
        let back = (0..=40).map(|i| line + 2.5 - i as f32 * 0.1);
        for distance in out.chain(back) {
            let now = crowns_keep_insides_at(distance, built);
            flips += usize::from(now != built);
            built = now;
        }
    }
    assert_eq!(flips, 6, "three trips across the line flipped the crowns' insides {flips} times");
}

#[test]
fn a_stone_keeps_both_tiers_to_the_default_line_and_one_past_it() {
    // The player's row at its furthest stop: full detail to the default
    // line, the silhouette alone from there to eight chunks, the flat
    // quad past it.
    let line = 8;
    assert_eq!(stones_at(0.5, line, StoneDetail::Full), StoneDetail::Full);
    assert_eq!(stones_at(RELIEF_CHUNKS as f32 - 1.0, line, StoneDetail::Full), StoneDetail::Full);
    assert_eq!(stones_at(RELIEF_CHUNKS as f32 + 1.0, line, StoneDetail::Full), StoneDetail::Slab);
    assert_eq!(stones_at(line as f32 + 1.0, line, StoneDetail::Slab), StoneDetail::Flat);
}

#[test]
fn a_line_at_or_inside_the_default_has_no_band_of_slabs_in_it() {
    // A player who moved the line *in* asked for less thickness, not for
    // a cheaper kind of it: every chunk that has any has both tiers.
    for line in 1..=RELIEF_CHUNKS {
        for distance in [0.0, 0.5, 1.5, 2.5, 3.5, 7.5] {
            assert_ne!(
                stones_at(distance, line, StoneDetail::Full),
                StoneDetail::Slab,
                "a line at {line} chunks grew a slab band at {distance}"
            );
        }
    }
}

#[test]
fn neither_stone_line_flickers_for_a_player_walking_across_it() {
    // Both lines carry `inside_line`'s hysteresis, so a chunk standing
    // exactly on one keeps what it was built with.
    let line = 8;
    assert_eq!(stones_at(line as f32, line, StoneDetail::Slab), StoneDetail::Slab);
    assert_eq!(stones_at(line as f32, line, StoneDetail::Flat), StoneDetail::Flat);
    let full = RELIEF_CHUNKS as f32;
    assert_eq!(stones_at(full, line, StoneDetail::Full), StoneDetail::Full);
    assert_eq!(stones_at(full, line, StoneDetail::Slab), StoneDetail::Slab);
}

#[test]
fn the_stones_go_flat_at_zero_whatever_they_were() {
    for current in [StoneDetail::Flat, StoneDetail::Slab, StoneDetail::Full] {
        assert_eq!(stones_at(0.0, 0, current), StoneDetail::Flat);
    }
}

#[test]
fn the_two_ends_of_the_leaf_distance_mean_everywhere_and_nowhere() {
    for distance in [0.0, 1.0, 9.0, 40.0, 900.0] {
        for built in [false, true] {
            assert!(leaves_see_through_at(distance, LEAVES_SEE_THROUGH_EVERYWHERE, built));
            assert!(!leaves_see_through_at(distance, 0, built));
        }
    }
}

#[test]
fn turning_the_setting_off_leaves_every_chunk_at_full_detail() {
    for distance in [0.0, 5.0, 50.0, 500.0] {
        assert_eq!(level_at(distance, 0, 0), 0);
        // Even a chunk that is currently coarse comes back.
        assert_eq!(level_at(distance, 0, 2), 0);
    }
}

#[test]
fn the_bands_start_where_the_setting_says_and_stack_outward() {
    let lod = 8;
    assert_eq!(level_at(0.0, lod, 0), 0);
    assert_eq!(level_at(9.0, lod, 0), 1);
    assert_eq!(level_at(17.0, lod, 0), 2);
    // There is no third band: the coarsest is as coarse as it gets.
    assert_eq!(level_at(400.0, lod, 0), MAX_LEVEL);
}

#[test]
fn a_mountain_leaves_full_detail_nearer_than_a_meadow_does() {
    let lod = 10;
    let (meadow, mountain) = (SEA_LEVEL + 12, SEA_LEVEL + 80);
    assert_eq!(band_start(lod, meadow), lod, "a meadow's bands moved");
    assert!(band_start(lod, mountain) < lod, "a mountain starts where a meadow does");
    // Seven chunks out: the meadow is still fine, the slope is not.
    assert_eq!(level_at(7.0, band_start(lod, meadow), 0), 0);
    assert_eq!(level_at(7.0, band_start(lod, mountain), 0), 1);
}

#[test]
fn no_mountain_goes_coarse_nearer_than_the_setting_could_have_asked_for() {
    // The setting row stops at four chunks, and so does a mountain --
    // unless the player set it nearer than that themselves.
    for lod in 1..=64 {
        let start = band_start(lod, CHUNK_SIZE_Y as i32);
        assert!(start >= lod.min(TALL_FLOOR), "lod {lod}: a mountain starts at {start}");
        assert!(start <= lod, "lod {lod}: a mountain starts further out than a meadow");
    }
    // And off is off, however tall the ground.
    assert_eq!(band_start(0, CHUNK_SIZE_Y as i32), 0);
}
