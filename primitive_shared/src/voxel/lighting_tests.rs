use super::*;
use crate::types::{Chunk, BLOCK_GLOWSTONE, BLOCK_STONE};

/// A world of chunks; anything not inserted reads as unloaded.
#[derive(Default)]
pub struct World {
    chunks: HashMap<ChunkPos, Chunk>,
}

impl World {
    pub fn insert(&mut self, chunk: Chunk) {
        self.chunks.insert(chunk.pos, chunk);
    }
    pub fn set(&mut self, gx: i32, gy: i32, gz: i32, id: BlockId) {
        let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
        if let Some(c) = self.chunks.get_mut(&pos) {
            c.set(lx, gy as usize, lz, id);
        }
    }
}

impl BlockSource for World {
    fn block_at(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
        if gy < 0 || gy >= CHUNK_SIZE_Y as i32 {
            return Some(BLOCK_AIR);
        }
        let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
        self.chunks.get(&pos).map(|c| c.get(lx, gy as usize, lz))
    }
}

/// Stone up to y=30 inclusive, air above.
pub fn slab(pos: ChunkPos) -> Chunk {
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for y in 0..=30 {
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
            }
        }
    }
    Chunk { pos, blocks }
}

pub fn world_with(positions: &[ChunkPos]) -> (World, LightMap) {
    let mut world = World::default();
    for &p in positions {
        world.insert(slab(p));
    }
    let mut light = LightMap::new();
    for &p in positions {
        light.load_chunk(&world, p);
    }
    (world, light)
}

#[test]
fn open_sky_is_lit_and_rock_is_dark() {
    let (_w, light) = world_with(&[ChunkPos::new(0, 0)]);
    assert_eq!(light.sky(8, 40, 8), MAX_LIGHT, "open air");
    assert_eq!(light.sky(8, 30, 8), 0, "inside the surface block itself");
    assert_eq!(light.sky(8, 31, 8), MAX_LIGHT, "the cell just above ground");
    assert_eq!(light.sky(8, 10, 8), 0, "deep stone");
}

#[test]
fn a_shaft_of_daylight_reaches_the_bottom_undimmed() {
    // Regression: with per-step attenuation downward, the bottom of a
    // 20-block shaft came out nearly black instead of sunlit.
    let mut world = World::default();
    world.insert(slab(ChunkPos::new(0, 0)));
    let mut light = LightMap::new();
    light.load_chunk(&world, ChunkPos::new(0, 0));

    for y in 11..=30 {
        world.set(8, y, 8, BLOCK_AIR);
        light.set_block(&world, 8, y, 8, BLOCK_AIR);
    }
    assert_eq!(
        light.sky(8, 11, 8),
        MAX_LIGHT,
        "sunlight falling straight down must not attenuate"
    );
}

#[test]
fn light_crosses_a_chunk_seam_from_deep_inside_the_neighbour() {
    // This is what the old one-block-border version could not do:
    // the source is 3 blocks inside chunk (1,0), well beyond any
    // border a per-chunk volume would have copied.
    let a = ChunkPos::new(0, 0);
    let b = ChunkPos::new(1, 0);
    let (mut world, mut light) = world_with(&[a, b]);

    // Hollow a tunnel through the seam at y=31 (just above ground).
    for gx in 12..=19 {
        world.set(gx, 31, 8, BLOCK_AIR);
        light.set_block(&world, gx, 31, 8, BLOCK_AIR);
    }
    // Glowstone at x=19, three blocks inside chunk 1.
    world.set(19, 31, 8, BLOCK_GLOWSTONE);
    let dirty = light.set_block(&world, 19, 31, 8, BLOCK_GLOWSTONE);

    assert!(light.block(15, 31, 8) > 0, "light must reach across the seam");
    assert!(
        dirty.contains(&a),
        "the neighbouring chunk must be reported dirty so it re-meshes"
    );
}

#[test]
fn removing_a_light_source_actually_darkens_the_area() {
    let pos = ChunkPos::new(0, 0);
    let (mut world, mut light) = world_with(&[pos]);

    world.set(8, 31, 8, BLOCK_GLOWSTONE);
    light.set_block(&world, 8, 31, 8, BLOCK_GLOWSTONE);
    let lit = light.block(10, 31, 8);
    assert!(lit > 0, "neighbourhood should be lit");

    world.set(8, 31, 8, BLOCK_AIR);
    light.set_block(&world, 8, 31, 8, BLOCK_AIR);
    assert_eq!(
        light.block(10, 31, 8),
        0,
        "light must be removed, not left behind as a ghost"
    );
}

#[test]
fn two_sources_survive_the_removal_of_one() {
    // Removal has to refill from whatever is left, not blank the
    // whole region.
    let pos = ChunkPos::new(0, 0);
    let (mut world, mut light) = world_with(&[pos]);

    for (x, z) in [(4, 8), (12, 8)] {
        world.set(x, 31, z, BLOCK_GLOWSTONE);
        light.set_block(&world, x, 31, z, BLOCK_GLOWSTONE);
    }
    let before = light.block(4, 31, 8);
    world.set(4, 31, 8, BLOCK_AIR);
    light.set_block(&world, 4, 31, 8, BLOCK_AIR);
    let after = light.block(4, 31, 8);

    assert_eq!(
        light.block(12, 31, 8),
        light_emission(BLOCK_GLOWSTONE),
        "the surviving source must keep its own full emission"
    );
    assert!(
        light.block(11, 31, 8) > 0,
        "the surviving source must still light its surroundings"
    );
    // The removed cell isn't black -- the other glowstone is 8 blocks
    // away and still reaches it -- but it must have dimmed to exactly
    // that falloff instead of keeping its own emission.
    assert!(after < before, "removal left the old brightness behind ({before} -> {after})");
    assert_eq!(after, light_emission(BLOCK_GLOWSTONE).saturating_sub(8));
}

#[test]
fn filling_a_shaft_removes_the_sunlight_underneath_it() {
    let pos = ChunkPos::new(0, 0);
    let (mut world, mut light) = world_with(&[pos]);
    for y in 20..=30 {
        world.set(8, y, 8, BLOCK_AIR);
        light.set_block(&world, 8, y, 8, BLOCK_AIR);
    }
    assert_eq!(light.sky(8, 20, 8), MAX_LIGHT);

    world.set(8, 30, 8, BLOCK_STONE);
    light.set_block(&world, 8, 30, 8, BLOCK_STONE);
    assert_eq!(
        light.sky(8, 20, 8),
        0,
        "capping the shaft must extinguish the column below it"
    );
}

#[test]
fn unloaded_neighbours_do_not_stop_a_chunk_from_lighting() {
    let (_w, light) = world_with(&[ChunkPos::new(5, -3)]);
    assert_eq!(light.sky(5 * 16 + 2, 40, -3 * 16 + 2), MAX_LIGHT);
}


#[test]
fn light_does_not_depend_on_chunk_arrival_order() {
    // Whatever order chunks stream in, the final light must match.
    // If it doesn't, players see different lighting depending on
    // which way they walked into an area.
    let positions = [
        ChunkPos::new(0, 0),
        ChunkPos::new(1, 0),
        ChunkPos::new(-1, 0),
        ChunkPos::new(0, 1),
    ];
    let mut world = World::default();
    for &p in &positions {
        world.insert(slab(p));
    }
    // A glowstone near the seam of chunk (0,0).
    world.set(14, 31, 8, BLOCK_GLOWSTONE);

    let mut forward = LightMap::new();
    for &p in &positions {
        forward.load_chunk(&world, p);
    }
    let mut backward = LightMap::new();
    for &p in positions.iter().rev() {
        backward.load_chunk(&world, p);
    }

    for gx in -16..32 {
        for gz in -16..32 {
            for gy in [20, 30, 31, 32, 40] {
                assert_eq!(
                    forward.block(gx, gy, gz),
                    backward.block(gx, gy, gz),
                    "block light differs at ({gx},{gy},{gz})"
                );
                assert_eq!(
                    forward.sky(gx, gy, gz),
                    backward.sky(gx, gy, gz),
                    "sky light differs at ({gx},{gy},{gz})"
                );
            }
        }
    }
}

/// Deterministic pseudo-random sequence, so a failure is reproducible.
fn lcg(state: &mut u64) -> u64 {
    *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    *state >> 33
}

/// **The property that matters:** light updated incrementally must
/// equal light computed from scratch. Anything else means the world
/// looks different depending on what the player happened to do,
/// which is exactly the "sometimes wrong" symptom.
#[test]
fn incremental_edits_match_a_full_recompute() {
    let positions = [
        ChunkPos::new(0, 0),
        ChunkPos::new(1, 0),
        ChunkPos::new(0, 1),
        ChunkPos::new(1, 1),
    ];
    let mut world = World::default();
    for &p in &positions {
        world.insert(slab(p));
    }
    let mut light = LightMap::new();
    for &p in &positions {
        light.load_chunk(&world, p);
    }

    let mut rng = 0x5eed_1337u64;
    for step in 0..400 {
        let gx = (lcg(&mut rng) % 32) as i32;
        let gz = (lcg(&mut rng) % 32) as i32;
        let gy = 25 + (lcg(&mut rng) % 12) as i32;
        // Water and leaves matter here: they're the partial-opacity
        // cases, where light passes but is attenuated. Those exercise
        // the cost arithmetic in propagation and removal, which
        // all-or-nothing blocks never touch.
        //
        // Layers matter for the opposite reason: a shallow drift of
        // snow is the same *material* as a block that stops light
        // dead, and stops none at all. A predicate that forgot to
        // ask how deep it was would light the world differently
        // depending on which half of the pair got there first, and
        // this is the test that would catch it.
        //
        // And the blocks that hold light (`holds_light`): lit, passing
        // nothing on, and shut on one side -- the one rule in the flood
        // that is not the same both ways across a face, which is
        // exactly what an incremental removal can get wrong.
        let id = match lcg(&mut rng) % 11 {
            8 => crate::dig::lowered(crate::types::BLOCK_GRASS, 1 + (lcg(&mut rng) % 3) as u8),
            9 => {
                use crate::dig::Side;
                let side = [Side::PosX, Side::NegX, Side::PosY, Side::NegY, Side::PosZ, Side::NegZ]
                    [(lcg(&mut rng) % 6) as usize];
                crate::dig::next_bite(crate::types::BLOCK_DIRT, side).expect("dirt bites")
            }
            10 => [crate::types::BLOCK_TILE_SLAB, crate::types::BLOCK_PLANK_STAIRS][(lcg(&mut rng) % 2) as usize],
            0 => BLOCK_STONE,
            1 => BLOCK_GLOWSTONE,
            2 => crate::types::BLOCK_WATER,
            3 => crate::types::BLOCK_LEAVES,
            4 => crate::types::with_layers(
                crate::types::BLOCK_SNOW,
                1 + (lcg(&mut rng) % 8) as u8,
            ),
            5 => crate::types::with_layers(
                crate::types::BLOCK_GRAVEL,
                1 + (lcg(&mut rng) % 8) as u8,
            ),
            _ => BLOCK_AIR,
        };
        world.set(gx, gy, gz, id);
        light.set_block(&world, gx, gy, gz, id);

        // Compare against a fresh map every so often (a full rebuild
        // per edit would make this test far too slow).
        if step % 50 == 49 {
            let mut fresh = LightMap::new();
            for &p in &positions {
                fresh.load_chunk(&world, p);
            }
            for &p in &positions {
                let ox = p.x * 16;
                let oz = p.z * 16;
                for lx in 0..16 {
                    for lz in 0..16 {
                        for gy in 0..CHUNK_SIZE_Y as i32 {
                            let (x, z) = (ox + lx, oz + lz);
                            assert_eq!(
                                light.sky(x, gy, z),
                                fresh.sky(x, gy, z),
                                "sky light drifted at ({x},{gy},{z}) after {} edits",
                                step + 1
                            );
                            assert_eq!(
                                light.block(x, gy, z),
                                fresh.block(x, gy, z),
                                "block light drifted at ({x},{gy},{z}) after {} edits",
                                step + 1
                            );
                        }
                    }
                }
            }
        }
    }
}

/// Every partial block that stops light: the lips of a slope, a heap, a
/// bite out of a side, a slab, a step, a roof.
fn light_holders() -> Vec<(&'static str, BlockId)> {
    use crate::dig::{self, Side};
    use crate::types::{faced, Facing, BLOCK_DIRT, BLOCK_GRASS, BLOCK_PLANK_STAIRS, BLOCK_THATCH_ROOF, BLOCK_TILE_SLAB};
    vec![
        ("a lip a quarter down", dig::lowered(BLOCK_GRASS, 3)),
        ("a lip half down", dig::lowered(BLOCK_GRASS, 2)),
        ("a lip three quarters down", dig::lowered(BLOCK_GRASS, 1)),
        ("a heap", dig::heaped(BLOCK_DIRT)),
        ("a side bite", dig::next_bite(BLOCK_DIRT, Side::PosX).expect("dirt bites")),
        ("a slab", BLOCK_TILE_SLAB),
        ("a step", faced(BLOCK_PLANK_STAIRS, Facing::North)),
        ("a roof", faced(BLOCK_THATCH_ROOF, Facing::East)),
    ]
}

/// Lights `edits` on the stone slab both ways -- from scratch, and one
/// block at a time into a map already lit -- and insists they agree.
fn lit_both_ways(edits: &[((i32, i32, i32), BlockId)]) -> LightMap {
    let pos = ChunkPos::new(0, 0);
    let (mut world, mut incremental) = world_with(&[pos]);
    for &((x, y, z), id) in edits {
        world.set(x, y, z, id);
        incremental.set_block(&world, x, y, z, id);
    }
    let mut fresh = LightMap::new();
    fresh.load_chunk(&world, pos);
    for x in 0..16 {
        for z in 0..16 {
            for y in 0..CHUNK_SIZE_Y as i32 {
                assert_eq!(incremental.sky(x, y, z), fresh.sky(x, y, z), "sky at ({x},{y},{z})");
                assert_eq!(incremental.block(x, y, z), fresh.block(x, y, z), "fire at ({x},{y},{z})");
            }
        }
    }
    fresh
}

/// "у листвы, когда стоит рядом с неполным, чернеет бок": the lip of a
/// slope stops light, as the turf it is does, so the flood left its cell
/// at nought under open sky -- and every face looking into that cell,
/// the side of a column of leaves beside it, the next block up the
/// slope, was drawn black where it stands over the lip in daylight.
/// The air over a partial block is lit like air; what is under it is
/// lit only from the side, because none of the light goes on through.
#[test]
fn a_cell_with_a_partial_block_in_it_is_lit_by_the_air_over_it() {
    for (what, id) in light_holders() {
        // On the ground, and hung in the air with nothing under it.
        let light = lit_both_ways(&[((4, 31, 4), id), ((10, 36, 10), id)]);
        assert_eq!(light.sky(4, 31, 4), MAX_LIGHT, "{what} on the ground stands in daylight");
        assert_eq!(light.sky(10, 36, 10), MAX_LIGHT, "{what} in the air stands in daylight");
        assert_eq!(
            light.sky(10, 35, 10),
            MAX_LIGHT - 1,
            "under {what} the light comes in from the side, not through it"
        );
    }
}

/// The other half of the rule: the cell is lit, and nothing past it is.
/// A room under a roof of slabs stays dark, and so does a cave behind a
/// wall with a bite out of it, whichever side the bite was taken from --
/// and a bite into the ceiling, which stands in the top of its cell
/// against the daylight over it, is not lit through the rock.
#[test]
fn a_full_wall_with_a_partial_block_in_it_still_keeps_the_light_out() {
    use crate::dig::{self, Side};
    use crate::types::{BLOCK_DIRT, BLOCK_TILE_SLAB};
    // A room three wide, deep in the stone, at y 20..=22, round (8, 8).
    let mut room = Vec::new();
    for x in 7..=9 {
        for z in 7..=9 {
            for y in 20..=22 {
                room.push(((x, y, z), BLOCK_AIR));
            }
        }
    }
    // A shaft from the meadow down to the room's ceiling at y 23, and a
    // second one beside the room, with a wall a block thick at x 10.
    let shaft = |x: i32, z: i32, from: i32| (from..=30).map(move |y| ((x, y, z), BLOCK_AIR));
    let dark = |light: &LightMap, what: &str| {
        for x in 7..=9 {
            for z in 7..=9 {
                for y in 20..=22 {
                    assert_eq!(light.sky(x, y, z), 0, "{what}: the room at ({x},{y},{z})");
                }
            }
        }
    };

    let roof = BLOCK_TILE_SLAB;
    let mut edits = room.clone();
    edits.extend(shaft(8, 8, 24));
    edits.push(((8, 23, 8), roof));
    let light = lit_both_ways(&edits);
    assert_eq!(light.sky(8, 23, 8), MAX_LIGHT, "the slab under the shaft stands in daylight");
    dark(&light, "a slab roof");

    let up_into_the_ceiling = dig::next_bite(BLOCK_DIRT, Side::NegY).expect("dirt bites");
    let mut edits = room.clone();
    edits.extend(shaft(8, 8, 24));
    edits.push(((8, 23, 8), up_into_the_ceiling));
    let light = lit_both_ways(&edits);
    assert_eq!(light.sky(8, 23, 8), 0, "a bite up into the ceiling is lit from the room, not the meadow");
    dark(&light, "a bite into the ceiling");

    for (side, lit) in [(Side::PosX, true), (Side::NegX, false)] {
        let bitten = dig::next_bite(BLOCK_DIRT, side).expect("dirt bites");
        let mut edits = room.clone();
        edits.extend((20..=22).map(|y| ((11, y, 8), BLOCK_AIR)));
        edits.extend(shaft(11, 8, 23));
        edits.push(((10, 21, 8), bitten));
        let light = lit_both_ways(&edits);
        assert_eq!(light.sky(10, 21, 8) > 0, lit, "a wall bitten from {side:?} is lit from the side it is open to");
        dark(&light, "a bitten wall");
    }
}

#[test]
fn unloading_frees_the_memory() {
    let pos = ChunkPos::new(0, 0);
    let (_w, mut light) = world_with(&[pos]);
    assert!(light.is_lit(pos));
    light.unload_chunk(pos);
    assert!(!light.is_lit(pos));
    assert_eq!(light.loaded_chunks(), 0);
}

/// **Taking a bright light away puts out a dimmer one beside it.** A wall
/// torch (12) one cell from a glowstone (14) stands in the glowstone's 13,
/// which is brighter than its own flame. `remove` clears the glowstone's
/// light outward and zeroes every neighbour dimmer than the cell it came
/// from -- the torch included -- and only a cell that *holds* light is given
/// its own emission back (`holders` in `remove`). A torch does not hold
/// light, so its flame is cleared with the rest and nothing re-seeds it:
/// the torch stands dark until something else is edited near it. The
/// property test missed it because glowstone was its only source, and two
/// equal sources never trip it.
#[test]
fn breaking_a_brighter_light_beside_a_torch_leaves_the_torch_burning() {
    use crate::types::BLOCK_WALL_TORCH;
    let edits = [((8, 31, 8), BLOCK_WALL_TORCH), ((9, 31, 8), BLOCK_GLOWSTONE), ((9, 31, 8), BLOCK_AIR)];
    let pos = ChunkPos::new(0, 0);
    let (mut world, mut light) = world_with(&[pos]);
    for &((x, y, z), id) in &edits {
        world.set(x, y, z, id);
        light.set_block(&world, x, y, z, id);
    }
    let own = crate::types::light_emission(BLOCK_WALL_TORCH);
    assert!(own > 0 && own < crate::types::light_emission(BLOCK_GLOWSTONE) - 1, "the fixture needs a dimmer flame");
    assert_eq!(light.block(8, 31, 8), own, "the torch went out when the glowstone beside it was broken");
}

/// The property test above, with **every block the table knows** in the
/// pool rather than eleven chosen ones -- in each of its four facings, and
/// every cell of a lean-to -- and edits concentrated on the seams between
/// four chunks. A block with an opacity, an emission or a shut side nobody
/// thought to put in the hand-picked list is exactly the block that lights
/// the world one way when it is placed and another when it is loaded.
#[test]
fn incremental_edits_of_every_kind_of_block_on_the_seams_match_a_full_recompute() {
    use crate::types::Facing;
    let mut pool: Vec<BlockId> = Vec::new();
    for def in crate::blocks::BLOCKS {
        for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
            pool.push(crate::types::faced(def.id, facing));
        }
    }
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        for part in 0..crate::lean_to::PARTS.len() as u8 {
            pool.push(crate::lean_to::cell(facing, part));
        }
    }
    pool.sort_unstable();
    pool.dedup();

    let positions = [ChunkPos::new(0, 0), ChunkPos::new(1, 0), ChunkPos::new(0, 1), ChunkPos::new(1, 1)];
    for seed in [0x5eed_0001u64, 0x5eed_0002, 0x5eed_0003] {
        let mut world = World::default();
        for &p in &positions {
            world.insert(slab(p));
        }
        let mut light = LightMap::new();
        for &p in &positions {
            light.load_chunk(&world, p);
        }
        let mut rng = seed;
        for step in 0..600 {
            // Within three cells of the seams at x = 16 and z = 16 most of
            // the time, anywhere in the four chunks otherwise.
            let near_seam = |r: u64| if r.is_multiple_of(4) { (r / 4 % 32) as i32 } else { 13 + (r / 4 % 6) as i32 };
            let gx = near_seam(lcg(&mut rng));
            let gz = near_seam(lcg(&mut rng));
            let gy = 26 + (lcg(&mut rng) % 10) as i32;
            let id = match lcg(&mut rng) % 3 {
                0 => BLOCK_AIR,
                _ => pool[(lcg(&mut rng) as usize) % pool.len()],
            };
            world.set(gx, gy, gz, id);
            light.set_block(&world, gx, gy, gz, id);

            if step % 100 == 99 {
                let mut fresh = LightMap::new();
                for &p in &positions {
                    fresh.load_chunk(&world, p);
                }
                for x in 0..32 {
                    for z in 0..32 {
                        for y in 0..CHUNK_SIZE_Y as i32 {
                            let at = world.block_at(x, y, z).unwrap_or(BLOCK_AIR);
                            assert_eq!(
                                (light.sky(x, y, z), light.block(x, y, z)),
                                (fresh.sky(x, y, z), fresh.block(x, y, z)),
                                "seed {seed:#x}: (sky, block) light drifted at ({x},{y},{z}) holding {at} \
                                 ({}) after {} edits",
                                crate::blocks::definition(at).name,
                                step + 1
                            );
                        }
                    }
                }
            }
        }
    }
}

/// "Растения в снегу чёрные": a tuft standing in a field of fallen snow --
/// the snow laid round it after it grew, a cell at a time, as the snowfall
/// lays it -- is in the same light as a tuft standing on bare ground, and
/// so is the snow's own cell beside it. A layer holds its light and passes
/// none on (`holds_light`), and what is asked here is that holding it never
/// takes the light from the air beside it, in which the plant stands.
#[test]
fn a_plant_standing_in_snow_is_lit_like_the_plant_beside_it_out_of_the_snow() {
    use crate::dig::snow_layer;
    use crate::types::{BLOCK_SNOW_COVER, BLOCK_TALL_GRASS};
    for eighths in [None, Some(1), Some(4), Some(7), Some(8)] {
        let snow = eighths.map_or(BLOCK_SNOW_COVER, snow_layer);
        let mut edits = vec![((4, 31, 4), BLOCK_TALL_GRASS), ((12, 31, 12), BLOCK_TALL_GRASS)];
        for x in 1..=7 {
            for z in 1..=7 {
                // A patch of tufts three across in the middle of the snow.
                if (3..=5).contains(&x) && (3..=5).contains(&z) {
                    edits.push(((x, 31, z), BLOCK_TALL_GRASS));
                } else {
                    edits.push(((x, 31, z), snow));
                }
            }
        }
        let light = lit_both_ways(&edits);
        let what = format!("{eighths:?} eighths");
        assert_eq!(light.sky(12, 31, 12), MAX_LIGHT, "the tuft on bare ground, {what}");
        assert_eq!(light.sky(4, 31, 4), light.sky(12, 31, 12), "the tuft in the snow, {what}");
        assert_eq!(light.sky(3, 31, 4), MAX_LIGHT, "the tuft at the patch's edge, {what}");
        assert_eq!(light.sky(2, 31, 4), MAX_LIGHT, "the snow's own cell beside the patch, {what}");
    }
}

/// A partial block lit by a lamp beside it goes dark with the lamp. Held
/// against a review (2026-10-30) that read `remove`'s holder branch as
/// leaving the holder's own level standing: it does not, because a cell
/// is put out *when it is queued* (`neighbour_level < level`, and a holder
/// is always lit one below its source by `into_holder`), before its branch
/// is ever reached -- so a slab beside a torch that was taken away would
/// otherwise have been the bug the review named.
#[test]
fn every_partial_block_beside_a_lamp_goes_dark_when_the_lamp_is_taken_away() {
    for (what, id) in light_holders() {
        let lit = lit_both_ways(&[((8, 40, 8), BLOCK_GLOWSTONE), ((9, 40, 8), id)]);
        assert!(lit.block(9, 40, 8) > 0, "{what} beside the lamp was never lit, so this proves nothing");
        let light = lit_both_ways(&[((8, 40, 8), BLOCK_GLOWSTONE), ((9, 40, 8), id), ((8, 40, 8), BLOCK_AIR)]);
        assert_eq!(light.block(9, 40, 8), 0, "{what} still glows with the lamp gone");
    }
}
