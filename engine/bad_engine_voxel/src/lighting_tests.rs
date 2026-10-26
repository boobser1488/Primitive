//! The light over a stand-in game of five blocks. The game's own tests hold
//! the light to its real blocks and its generated terrain; these are what
//! the engine can say alone -- with nothing but a table it filled itself.

use super::*;
use std::sync::OnceLock;

const STONE: BlockId = 1;
const MIST: BlockId = 2;
const LAMP: BlockId = 3;
const SLAB: BlockId = 4;

/// Air, a rock, something light passes through at a cost, a rock that
/// glows, and a block that holds light standing on its floor.
fn table() -> &'static BlockTable {
    static TABLE: OnceLock<BlockTable> = OnceLock::new();
    TABLE.get_or_init(|| {
        BlockTable::filled(|id| match id {
            STONE => BlockFacts::default().with_opaque(true).with_opacity(MAX_LIGHT).with_collidable(true),
            MIST => BlockFacts::default().with_opacity(2).with_translucent(true),
            LAMP => BlockFacts::default().with_opaque(true).with_opacity(MAX_LIGHT).with_emission(14),
            SLAB => BlockFacts::default().with_opacity(MAX_LIGHT).with_holds_light(Some(3)),
            _ => BlockFacts::default(),
        })
    })
}

struct World {
    chunks: HashMap<ChunkPos, Chunk>,
}

impl World {
    fn slab_of_stone(positions: &[ChunkPos]) -> Self {
        let mut chunks = HashMap::new();
        for &pos in positions {
            let mut chunk = Chunk::flat(pos, AIR);
            for y in 0..=30 {
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        chunk.set(x, y, z, STONE);
                    }
                }
            }
            chunks.insert(pos, chunk);
        }
        Self { chunks }
    }

    fn set(&mut self, gx: i32, gy: i32, gz: i32, id: BlockId) {
        let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
        if let Some(c) = self.chunks.get_mut(&pos) {
            c.set(lx, gy as usize, lz, id);
        }
    }
}

impl BlockSource for World {
    fn block_at(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
        if gy < 0 || gy >= CHUNK_SIZE_Y as i32 {
            return Some(AIR);
        }
        let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
        self.chunks.get(&pos).map(|c| c.get(lx, gy as usize, lz))
    }
}

#[test]
fn a_shaft_of_daylight_reaches_the_bottom_of_a_stand_in_world_undimmed() {
    let pos = ChunkPos::new(0, 0);
    let mut world = World::slab_of_stone(&[pos]);
    let mut light = LightMap::new(table());
    light.load_chunk(&world, pos);
    assert_eq!(light.sky(8, 31, 8), MAX_LIGHT);
    assert_eq!(light.sky(8, 20, 8), 0);
    for y in (11..=30).rev() {
        world.set(8, y, 8, AIR);
        light.set_block(&world, 8, y, 8, AIR);
    }
    assert_eq!(light.sky(8, 11, 8), MAX_LIGHT, "the foot of the shaft");
}

#[test]
fn a_lamp_lights_the_pocket_it_is_dug_into_and_goes_out_with_it() {
    let pos = ChunkPos::new(0, 0);
    let mut world = World::slab_of_stone(&[pos]);
    let mut light = LightMap::new(table());
    light.load_chunk(&world, pos);
    for (x, id) in [(8, LAMP), (9, AIR), (10, AIR)] {
        world.set(x, 20, 8, id);
        light.set_block(&world, x, 20, 8, id);
    }
    assert_eq!(light.block(9, 20, 8), 13);
    assert_eq!(light.block(10, 20, 8), 12);
    world.set(8, 20, 8, STONE);
    light.set_block(&world, 8, 20, 8, STONE);
    assert_eq!(light.block(10, 20, 8), 0, "nothing left to light it");
}

#[test]
fn a_cell_that_holds_light_is_lit_and_lights_nothing_past_it() {
    let pos = ChunkPos::new(0, 0);
    let mut world = World::slab_of_stone(&[pos]);
    let mut light = LightMap::new(table());
    light.load_chunk(&world, pos);
    // A slab on the surface, with a sealed pocket under it.
    world.set(8, 30, 8, SLAB);
    light.set_block(&world, 8, 30, 8, SLAB);
    world.set(8, 29, 8, AIR);
    light.set_block(&world, 8, 29, 8, AIR);
    assert_eq!(light.sky(8, 30, 8), MAX_LIGHT, "the air over the slab's tread is noon");
    assert_eq!(light.sky(8, 29, 8), 0, "the slab passes none of it down");
}

/// The fast flood -- planes rather than columns, seeding only what has a
/// darker neighbour -- against [`plainly`], over chunks of the stand-ins
/// scattered at random: the two can only differ where the skyline is
/// ragged, light is dimmed or held, and a lamp is buried, and a random
/// chunk is all of those everywhere.
#[test]
fn the_fast_flood_lights_a_random_chunk_the_same_as_the_plain_one() {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for round in 0..4 {
        let mut chunk = Chunk::flat(ChunkPos::new(round, 0), AIR);
        for y in 0..80 {
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    // Denser lower down, so there is rock to bury lamps in
                    // and a skyline with holes in it.
                    let roll = next() % 100;
                    let id = match roll {
                        _ if roll < 60 - (y as u64 * 3 / 4) => STONE,
                        60..=66 => MIST,
                        67..=68 => LAMP,
                        69..=72 => SLAB,
                        _ => AIR,
                    };
                    chunk.set(x, y, z, id);
                }
            }
        }
        assert_eq!(compute_isolated(&chunk.blocks, table()), plainly(&chunk.blocks, table()), "round {round}");
    }
}
