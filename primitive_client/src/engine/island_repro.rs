//! The far island, as a sketch through the chunk mesher and the real passes.
//!
//! ```text
//! GPU_REPRO_DIR=C:/abs/shots/island ISLAND_TAG=v6 ISLAND_STONE=andesite cargo test -p primitive_client --lib \
//!     what_the_far_island_looks_like -- --ignored --nocapture
//! ```
//!
//! Written for the owner's island: one far out at sea in the whole world,
//! with stone monuments or plain houses and nobody living there. Before any
//! of it goes into the generator its pieces are put on an island and
//! photographed from the sea, from the shore, close to and from above, so
//! what they look like is settled on a picture and not in the generator.
//!
//! **The land is the generator's own.** The first sketches built their
//! ground by hand out of whole blocks: a disc, then three cones run
//! together -- "a circle and not an island", then "no smooth transitions,
//! the island is strange". The game's own ground has its lips at every
//! terrace edge (`worldgen::lips`), its grass, its beaches and its sea
//! floor, and a hand-made ground can only ever be a worse copy of it. So this
//! looks for a real small island in a real world (`find_island`) and builds
//! on that, which is also what the generator will have to do.
//!
//! **Nothing stands in the air.** A head is set on the highest ground under
//! it and the gap under the rest of it is filled with stone down to the
//! ground; a head lying down is set on the lowest and sinks into the rest;
//! a house's floor is levelled first. The second sketch set each thing on
//! the ground under one of its corners, and on a slope the others hung.
//!
//! **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the
//! crate's own directory.

use super::offscreen_repro::draw_scene;
use super::*;
use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
use crate::engine::sky::Sky;
use crate::logic::chunk_manager::ChunkManager;
use glam::Vec3;
use primitive_shared::lighting::LightMap;
use primitive_shared::types::{
    is_collidable, BlockId, Chunk, ChunkPos, Facing, BLOCK_AIR, BLOCK_BASALT, BLOCK_BASALT_COBBLE,
    BLOCK_DIRT, BLOCK_GRASS, CHUNK_SIZE_Y,
};
use primitive_shared::worldgen::{WorldGen, SEA_LEVEL};
use std::collections::HashMap;

const SIZE: (u32, u32) = (1280, 720);
/// Chunks either side of the island's middle that are generated and drawn.
const REACH: i32 = 4;

type Cells = Vec<((i32, i32, i32), BlockId)>;

/// A number in 0..1 for a cell and a salt, the same every run.
fn hash(x: i32, z: i32, salt: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (z as u32).wrapping_mul(0x85EB_CA77) ^ salt.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

/// `cells` turned from facing +z to facing `facing`, about the origin.
fn turned(cells: Cells, facing: Facing) -> Cells {
    cells
        .into_iter()
        .map(|((x, y, z), id)| {
            let (x, z) = match facing {
                Facing::South => (x, z),
                Facing::North => (2 - x, -z),
                Facing::East => (z, 2 - x),
                Facing::West => (-z, x),
            };
            ((x, y, z), id)
        })
        .collect()
}

/// A plain pillar of dark cobble, its foot at the origin: `height` tall,
/// one or two blocks thick, the top course of a thick one weathered down to
/// part of it, and, if it leans, the upper half stepped a block over --
/// which is how a stone that has settled on one side reads in cubes.
fn pillar(height: i32, thick: i32, lean: Option<(i32, i32)>, salt: u32) -> Cells {
    let mut cells = Vec::new();
    for y in 0..height {
        let (sx, sz) = match lean {
            Some((dx, dz)) if y > height / 2 => (dx, dz),
            _ => (0, 0),
        };
        for dz in 0..thick {
            for dx in 0..thick {
                let top = y == height - 1 && thick == 2;
                if top && hash(dx + salt as i32, dz, salt) < 0.5 {
                    continue;
                }
                cells.push(((dx + sx, y, dz + sz), BLOCK_BASALT_COBBLE));
            }
        }
    }
    cells
}

/// A pillar lying on the ground, its foot at the origin, along +z.
fn fallen_pillar(height: i32, thick: i32) -> Cells {
    let mut cells = Vec::new();
    for z in 0..height {
        for y in 0..thick {
            for x in 0..thick {
                cells.push(((x, y, z), BLOCK_BASALT_COBBLE));
            }
        }
    }
    cells
}

/// A stone hut on a floor at y 0, its middle at the origin: walls of dark
/// cobble two high round an inside `inner` across, a doorway in the south
/// wall, and a roof of the same stone laid in courses each a block further
/// in than the one under it until it closes -- the corbelled roof of a
/// house built with no timber and no mortar. `ruin` (0..1) is how much of
/// the upper courses has come down.
///
/// It replaced a long house thatched down to the ground, on the owner's
/// word: the thatch read as bales of straw, and a stone island wants stone
/// houses.
fn stone_hut(inner: (i32, i32), ruin: f32, salt: u32) -> Cells {
    let mut cells = Vec::new();
    let (hx, hz) = (inner.0 / 2 + 1, inner.1 / 2 + 1);
    let mut y = 0;
    let (mut rx, mut rz) = (hx, hz);
    while rx >= 0 && rz >= 0 {
        for z in -rz..=rz {
            for x in -rx..=rx {
                let edge = x.abs() == rx || z.abs() == rz;
                let closing = rx == 0 || rz == 0;
                if !(edge || closing) {
                    continue;
                }
                let door = z == -hz && x == 0 && y < 2;
                let fallen = y >= 2 && hash(x + salt as i32, z + y * 7, salt) < ruin;
                if !door && !fallen {
                    cells.push(((x, y, z), BLOCK_BASALT_COBBLE));
                }
            }
        }
        y += 1;
        if y >= 2 {
            rx -= 1;
            rz -= 1;
        }
    }
    cells
}

/// A thick, sharp spike of rock out of the ground, its foot's middle at
/// the origin: round in section, `radius` across at the ground, narrowing
/// faster near the top to a point `height` up, and bent over a little
/// toward `bend` as it rises -- a fang of the island's rock, which the
/// weather left standing when what was round it went.
///
/// It was a stack of squares narrowing a block at a time, and the owner's
/// word for that was that he meant thick sharp spikes: a tower in steps
/// is not a thorn.
fn rock_spike(height: i32, radius: f32, bend: (f32, f32)) -> Cells {
    let mut cells = Vec::new();
    for y in 0..height {
        let t = y as f32 / height as f32;
        let r = radius * (1.0 - t).powf(1.15);
        let (cx, cz) = (bend.0 * t * t * height as f32 * 0.25, bend.1 * t * t * height as f32 * 0.25);
        let reach = r.ceil() as i32 + 1;
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let (fx, fz) = (dx as f32 - cx, dz as f32 - cz);
                if fx * fx + fz * fz <= r * r + 0.35 {
                    cells.push(((dx, y, dz), BLOCK_BASALT));
                }
            }
        }
    }
    cells
}

/// **A small island in a real world**: a column of land from which every
/// way out reaches the sea within `max` blocks and not before `min`, with
/// open water a long way beyond. The middle of it and its widest reach.
fn find_island(gen: &WorldGen) -> Option<(i32, i32, i32)> {
    let land = |x: i32, z: i32| gen.height_at(x, z) > SEA_LEVEL;
    let (min, max) = (10, 60);
    for ring in 0..260 {
        for step in 0..(ring * 8).max(1) {
            // A square spiral out from the origin, every 24 blocks.
            let side = step / (ring * 2).max(1);
            let along = step % (ring * 2).max(1) - ring;
            let r = ring;
            let (gx, gz) = match side {
                0 => (along, -r),
                1 => (r, along),
                2 => (-along, r),
                _ => (-r, -along),
            };
            let (x, z) = (gx * 24, gz * 24);
            if gen.height_at(x, z) < SEA_LEVEL + 4 {
                continue;
            }
            let mut widest = 0;
            let mut ok = true;
            for d in 0..16 {
                let a = d as f32 / 16.0 * std::f32::consts::TAU;
                let mut reach = 0;
                while reach <= max && land(x + (a.cos() * reach as f32) as i32, z + (a.sin() * reach as f32) as i32) {
                    reach += 2;
                }
                if reach > max || reach < min {
                    ok = false;
                    break;
                }
                widest = widest.max(reach);
            }
            if !ok {
                continue;
            }
            let open = (0..24).all(|d| {
                let a = d as f32 / 24.0 * std::f32::consts::TAU;
                let r = (widest + 24) as f32;
                gen.height_at(x + (a.cos() * r) as i32, z + (a.sin() * r) as i32) < SEA_LEVEL
            });
            if open {
                return Some((x, z, widest));
            }
        }
    }
    None
}

/// A gentle stretch of coast facing south: land a few blocks over the sea,
/// open water twenty blocks south of it and land twenty north, and not
/// steep. Its middle, and thirty for the island's reach.
fn find_coast(gen: &WorldGen) -> Option<(i32, i32, i32)> {
    for gz in -400..400 {
        for gx in -400..400 {
            let (x, z) = (gx * 16, gz * 16);
            let h = gen.height_at(x, z);
            if !(SEA_LEVEL + 2..=SEA_LEVEL + 5).contains(&h) {
                continue;
            }
            // Open grass country, as the real island was: a coast under a
            // wood shows the trees and not the stones.
            let open = |x: i32, z: i32| {
                matches!(gen.biome_at(x, z), primitive_shared::worldgen::Biome::Plains | primitive_shared::worldgen::Biome::Steppe)
            };
            if !(open(x, z) && open(x, z + 24) && open(x - 24, z + 10) && open(x + 24, z + 10)) {
                continue;
            }
            let sea = (-12..=12).step_by(6).all(|dx| gen.height_at(x + dx, z - 20) < SEA_LEVEL - 1);
            let land = (-30..=30).step_by(6).all(|dx| (SEA_LEVEL + 1..SEA_LEVEL + 14).contains(&gen.height_at(x + dx, z + 18)));
            if sea && land {
                return Some((x, z + 14, 30));
            }
        }
    }
    None
}

/// The generated ground round the island, to read and to build on.
struct Ground {
    chunks: HashMap<(i32, i32), Chunk>,
}

impl Ground {
    fn get(&self, x: i32, y: i32, z: i32) -> BlockId {
        if !(0..CHUNK_SIZE_Y as i32).contains(&y) {
            return BLOCK_AIR;
        }
        self.chunks
            .get(&(x.div_euclid(16), z.div_euclid(16)))
            .map_or(BLOCK_AIR, |c| c.blocks[Chunk::index(x.rem_euclid(16) as usize, y as usize, z.rem_euclid(16) as usize)])
    }

    fn set(&mut self, x: i32, y: i32, z: i32, id: BlockId) {
        if let Some(c) = self.chunks.get_mut(&(x.div_euclid(16), z.div_euclid(16))) {
            c.blocks[Chunk::index(x.rem_euclid(16) as usize, y as usize, z.rem_euclid(16) as usize)] = id;
        }
    }

    /// The top of the solid ground in a column: what a thing stands on.
    /// Grass blades and flowers are not it.
    fn top(&self, x: i32, z: i32) -> i32 {
        (0..CHUNK_SIZE_Y as i32).rev().find(|&y| is_collidable(self.get(x, y, z))).unwrap_or(0)
    }

    /// Clears what grows in the cells over `y` in a column, so a thing set
    /// down there does not stand in a tussock.
    fn clear_above(&mut self, x: i32, z: i32, y: i32) {
        for yy in y..y + 12 {
            if !is_collidable(self.get(x, yy, z)) {
                self.set(x, yy, z, BLOCK_AIR);
            }
        }
    }

    /// `cells` standing at `at` (x, z) on the **highest** ground under
    /// their footprint, the gap under the rest filled with `fill` down to
    /// the ground. Returns the y the cells' 0 went to.
    fn stand(&mut self, cells: &Cells, at: (i32, i32), fill: BlockId) -> i32 {
        let footprint: Vec<(i32, i32)> =
            cells.iter().filter(|((_, y, _), _)| *y == 0).map(|((x, _, z), _)| (at.0 + x, at.1 + z)).collect();
        let base = footprint.iter().map(|&(x, z)| self.top(x, z)).max().unwrap_or(SEA_LEVEL) + 1;
        for &(x, z) in &footprint {
            self.clear_above(x, z, self.top(x, z) + 1);
            for y in self.top(x, z) + 1..base {
                self.set(x, y, z, fill);
            }
        }
        for &((x, y, z), id) in cells {
            self.set(at.0 + x, base + y, at.1 + z, id);
        }
        base
    }

    /// `cells` lying at `at` on the **lowest** ground under them, sunk into
    /// the rest: nothing of a fallen thing hangs.
    fn lay(&mut self, cells: &Cells, at: (i32, i32)) {
        let base = cells.iter().map(|((x, _, z), _)| self.top(at.0 + x, at.1 + z)).min().unwrap_or(SEA_LEVEL);
        for &((x, _, z), _) in cells {
            self.clear_above(at.0 + x, at.1 + z, base);
        }
        for &((x, y, z), id) in cells {
            self.set(at.0 + x, base + y, at.1 + z, id);
        }
    }

    /// The ground under a rectangle levelled to the middle's height, turf
    /// on top: a house floor. Returns the floor's y (the first air).
    fn level(&mut self, at: (i32, i32), half: (i32, i32)) -> i32 {
        let floor = self.top(at.0, at.1) + 1;
        for dz in -half.1..=half.1 {
            for dx in -half.0..=half.0 {
                let (x, z) = (at.0 + dx, at.1 + dz);
                for y in floor..floor + 12 {
                    self.set(x, y, z, BLOCK_AIR);
                }
                for y in self.top(x, z) + 1..floor - 1 {
                    self.set(x, y, z, BLOCK_DIRT);
                }
                self.set(x, floor - 1, z, BLOCK_GRASS);
            }
        }
        floor
    }
}

#[test]
#[ignore = "a tool: needs a GPU; photographs a sketch of the far island on a real generated island"]
fn what_the_far_island_looks_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let tag = std::env::var("ISLAND_TAG").unwrap_or_else(|_| "now".to_string());
    let settings = crate::settings::ClientSettings { anisotropy: 16, fov_degrees: 80.0, ..Default::default() };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let layers = textures.face_layers();

    // The first seed with a small island near its origin, or the one asked for.
    let seeds: Vec<u32> = match std::env::var("ISLAND_SEED").ok().and_then(|s| s.parse().ok()) {
        Some(seed) => vec![seed],
        None => (1..=12).collect(),
    };
    // **The generator makes almost no small islands**: three worlds
    // fifteen thousand blocks square, the sea nearly half of each, had one
    // between them, a single column a block above the water. So the far
    // island will be a landform of its own in the generator; until then the
    // sketch stands on a real stretch of coast, which shows what matters
    // here -- the game's own lips, grass and beach under the stones.
    let (seed, (ix, iz, widest)) = seeds
        .iter()
        .find_map(|&seed| find_island(&WorldGen::new(seed)).map(|found| (seed, found)))
        .or_else(|| seeds.iter().find_map(|&seed| find_coast(&WorldGen::new(seed)).map(|found| (seed, found))))
        .expect("neither a small island nor a south-facing coast near the origin of any seed tried");
    let generator = WorldGen::new(seed);
    println!("island at {ix}, {iz}, {widest} blocks to its furthest shore (seed {seed})");
    let (ccx, ccz) = (ix.div_euclid(16), iz.div_euclid(16));
    let mut ground = Ground { chunks: HashMap::new() };
    for cz in ccz - REACH..=ccz + REACH {
        for cx in ccx - REACH..=ccx + REACH {
            ground.chunks.insert((cx, cz), generator.generate_chunk(ChunkPos::new(cx, cz)));
        }
    }

    // **No wood on it**, as there was none on the real island by the time
    // the heads stood: every trunk and crown within reach of the site comes
    // down, and the ground under a trunk is turf again.
    // Wide of the island by a crown's reach: cut at the island's own edge
    // the crowns of the trees there were left in the air without their
    // trunks.
    let (west, north) = ((ccx - REACH) * 16, (ccz - REACH) * 16);
    let (east, south) = ((ccx + REACH) * 16 + 15, (ccz + REACH) * 16 + 15);
    for z in north..=south {
        for x in west..=east {
            // A stump or a bush of crown at the foot goes too: only what
            // grows out of the turf is kept there.
            let base = generator.height_at(x, z).max(SEA_LEVEL);
            for y in base + 1..base + 2 {
                let id = ground.get(x, y, z);
                if primitive_shared::types::is_leafy(id) || primitive_shared::wood::is_log(id) || primitive_shared::types::is_branch(id) || is_collidable(id) {
                    ground.set(x, y, z, BLOCK_AIR);
                }
            }
            // Everything over the ground the generator laid -- trunks,
            // crowns, nests, whatever a crown carried -- but the grass and
            // the flowers at its foot. Asked of the generator's own height
            // and not of what stands in the column, because a crown cut off
            // its trunk at the edge of a clearing is solid too, and was left
            // in the air.
            let floor = generator.height_at(x, z).max(SEA_LEVEL) + 2;
            for y in floor..SEA_LEVEL + 60 {
                ground.set(x, y, z, BLOCK_AIR);
            }
        }
    }

    // ...and what the trees held up with them -- a nest, a hive, a fruit --
    // comes down too: anything solid with nothing under it.
    for _ in 0..3 {
        for z in iz - widest - 30..=iz + widest + 30 {
            for x in ix - widest - 30..=ix + widest + 30 {
                for y in SEA_LEVEL + 1..SEA_LEVEL + 48 {
                    if is_collidable(ground.get(x, y, z)) && ground.get(x, y - 1, z) == BLOCK_AIR {
                        ground.set(x, y, z, BLOCK_AIR);
                    }
                }
            }
        }
    }

    // ---- the stones: plain pillars of dark cobble, standing where they
    // were put and not in a row ----
    //
    // The heads were taken out on the owner's word: every one of them
    // stood the same way in the same place, a row on a platform, and the
    // island read as a set piece. Pillars are what people raise anywhere,
    // and a scatter of them -- a ring on the high ground with gaps in it, a
    // pair on the shore, singles across the grass, some leaning, some down
    // -- is what a place looks like when the reason for it is forgotten.
    let land_here = |g: &Ground, x: i32, z: i32| g.top(x, z) > SEA_LEVEL && g.get(x, g.top(x, z), z) == BLOCK_GRASS;
    let mut peak = (ix, iz);
    for dz in -widest / 2..=widest / 2 {
        for dx in -widest / 2..=widest / 2 {
            if ground.top(ix + dx, iz + dz) > ground.top(peak.0, peak.1) {
                peak = (ix + dx, iz + dz);
            }
        }
    }
    let mut stones: Vec<(i32, i32)> = Vec::new();
    let raise = |g: &mut Ground, at: (i32, i32), salt: u32, stones: &mut Vec<(i32, i32)>| {
        if !land_here(g, at.0, at.1) || stones.iter().any(|&(x, z)| (x - at.0).abs() < 3 && (z - at.1).abs() < 3) {
            return;
        }
        stones.push(at);
        let roll = hash(at.0, at.1, salt);
        let height = 2 + (hash(at.0, at.1, salt + 1) * 6.0) as i32;
        let thick = 1 + i32::from(hash(at.0, at.1, salt + 2) > 0.55);
        if roll < 0.18 {
            // Down: lying where it fell, along whichever way it went.
            let along = [Facing::North, Facing::South, Facing::East, Facing::West][(hash(at.0, at.1, salt + 3) * 4.0) as usize % 4];
            g.lay(&turned(fallen_pillar(height, thick), along), at);
        } else {
            let lean = (roll < 0.4).then(|| [(1, 0), (-1, 0), (0, 1), (0, -1)][(hash(at.0, at.1, salt + 4) * 4.0) as usize % 4]);
            g.stand(&pillar(height, thick, lean, salt), at, BLOCK_BASALT_COBBLE);
        }
    };
    // The ring on the high ground: an uneven circle, one place in it empty.
    let ring = 5.0 + hash(peak.0, peak.1, 30) * 2.0;
    for i in 0..9 {
        if i == 4 {
            continue;
        }
        let a = i as f32 / 9.0 * std::f32::consts::TAU + (hash(i, 0, 31) - 0.5) * 0.5;
        let r = ring + (hash(i, 1, 31) - 0.5) * 1.6;
        raise(&mut ground, (peak.0 + (a.cos() * r) as i32, peak.1 + (a.sin() * r) as i32), 40 + i as u32, &mut stones);
    }
    let ring_at = peak;
    // A pair on the south shore, a little apart.
    let shore_z = (iz - widest - 4..iz).find(|&z| ground.top(ix + 3, z) > SEA_LEVEL).unwrap_or(iz - widest / 2) + 3;
    raise(&mut ground, (ix + 3, shore_z), 60, &mut stones);
    raise(&mut ground, (ix + 7, shore_z + 1), 61, &mut stones);
    let pair_at = (ix + 5, shore_z);
    // Singles across the grass.
    for i in 0..40 {
        if stones.len() >= 12 {
            break;
        }
        let x = ix - widest + (hash(i, 7, 70) * (widest * 2) as f32) as i32;
        let z = iz - widest + (hash(i, 8, 70) * (widest * 2) as f32) as i32;
        let near_house = (x - ix).abs() < 9 && (z - iz).abs() < 8;
        if !near_house && hash(i, 9, 70) > 0.45 {
            raise(&mut ground, (x, z), 80 + i as u32, &mut stones);
        }
    }

    // ---- stone huts and a garden ----
    let house_a = (ix - 2, iz + 2);
    let floor_a = ground.level(house_a, (4, 4));
    for ((x, y, z), id) in stone_hut((3, 3), 0.1, 11) {
        ground.set(house_a.0 + x, floor_a + y, house_a.1 + z, id);
    }
    let house_b = (ix + widest / 3, iz + widest / 3);
    let floor_b = ground.level(house_b, (3, 3));
    for ((x, y, z), id) in stone_hut((1, 3), 0.6, 12) {
        ground.set(house_b.0 + x, floor_b + y, house_b.1 + z, id);
    }

    // ---- spikes of rock out of the ground: a stand of them on the north
    // side, and a few alone ----
    let mut spikes = Vec::new();
    for i in 0..30 {
        if spikes.len() >= 7 {
            break;
        }
        let cluster = i < 12;
        let (x, z) = if cluster {
            (ix - widest / 3 + (hash(i, 0, 90) * 12.0) as i32, iz + widest / 3 + (hash(i, 1, 90) * 10.0) as i32)
        } else {
            (ix - widest + (hash(i, 0, 91) * (widest * 2) as f32) as i32, iz - widest + (hash(i, 1, 91) * (widest * 2) as f32) as i32)
        };
        let clear = !stones.iter().any(|&(sx, sz)| (sx - x).abs() < 6 && (sz - z).abs() < 6)
            && !spikes.iter().any(|&(sx, sz): &(i32, i32)| (sx - x).abs() < 8 && (sz - z).abs() < 8)
            && ((x - house_a.0).abs() > 6 || (z - house_a.1).abs() > 6)
            && ((x - house_b.0).abs() > 5 || (z - house_b.1).abs() > 5);
        if !clear || !land_here(&ground, x, z) {
            continue;
        }
        let height = 12 + (hash(i, 2, 92) * 11.0) as i32;
        let radius = 1.4 + hash(i, 3, 92) * 1.6;
        let a = hash(i, 4, 92) * std::f32::consts::TAU;
        let bend = if hash(i, 5, 92) < 0.5 { (a.cos(), a.sin()) } else { (0.0, 0.0) };
        // Out of the ground: the foot two blocks into it, so the rock rises
        // from the turf and does not sit on it.
        let foot = ground.top(x, z) - 1;
        for ((dx, dy, dz), id) in rock_spike(height, radius, bend) {
            let (cx, cz) = (x + dx, z + dz);
            if dy == 0 {
                ground.clear_above(cx, cz, ground.top(cx, cz) + 1);
                for y in ground.top(cx, cz).min(foot)..foot {
                    ground.set(cx, y, cz, id);
                }
            }
            ground.set(cx, foot + dy, cz, id);
        }
        spikes.push((x, z));
    }
    let spike_at = spikes.first().copied().unwrap_or((ix, iz));


    let mut chunks = ChunkManager::new(REACH * 2 + 3);
    for (_, chunk) in ground.chunks.drain() {
        chunks.insert(chunk);
    }
    let positions: Vec<ChunkPos> =
        (ccz - REACH..=ccz + REACH).flat_map(|cz| (ccx - REACH..=ccx + REACH).map(move |cx| ChunkPos::new(cx, cz))).collect();
    let mut light = LightMap::new();
    for &pos in &positions {
        light.load_chunk(&chunks, pos);
    }
    let mut cache = Box::<Neighbourhood>::default();
    let meshes: Vec<(ChunkPos, MeshBuffers)> = positions
        .iter()
        .map(|&pos| {
            cache.fill(pos, &chunks, &light);
            let mut buffers = MeshBuffers::default();
            build_mesh(pos, &cache, &layers, &generator, &mut buffers);
            (pos, buffers)
        })
        .collect();

    let shoot = |name: &str, sky: &Sky, eye: Vec3, target: Vec3| {
        // Never from inside a block: lifted until the eye is in the air.
        let mut eye = eye;
        while chunks.block_at(eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32).is_some_and(is_collidable) {
            eye.y += 1.0;
        }
        let look = (target - eye).normalize();
        let mut camera = Camera::new(eye.as_dvec3(), SIZE.0 as f32 / SIZE.1 as f32);
        camera.yaw = look.z.atan2(look.x);
        camera.pitch = look.y.asin();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let mut png = draw_scene(
            device, queue, &textures, &settings, &camera, sky, &meshes, SIZE,
            include_str!("shader.wgsl"), None, None, false, settings.msaa.max(1),
        );
        for pixel in png.pixels_mut() {
            pixel.0[3] = 255;
        }
        let path = format!("{out}/island_{tag}_{name}.png").to_lowercase();
        png.save(&path).expect("write png");
        println!("  {path}");
    };
    let noon = Sky::new(0.42, 900.0);
    let evening = Sky::new(0.70, 900.0);
    let (fx, fz) = (ix as f32, iz as f32);
    let w = widest as f32;
    let at = |x: f32, z: f32, up: f32| Vec3::new(x, chunks_top(&chunks, x as i32, z as i32) as f32 + 1.0 + up, z);
    let ring_c = at(ring_at.0 as f32, ring_at.1 as f32, 1.5);
    let pair_c = at(pair_at.0 as f32, pair_at.1 as f32, 2.0);
    let single = stones.last().copied().unwrap_or((ix, iz));
    let shots = [
        ("ring_close", &noon, at(ring_at.0 as f32 + 11.0, ring_at.1 as f32 - 7.0, 1.7), ring_c),
        ("ring_inside", &noon, at(ring_at.0 as f32 + 1.0, ring_at.1 as f32 + 1.0, 1.7), at(ring_at.0 as f32 - 6.0, ring_at.1 as f32 - 3.0, 1.5)),
        ("ring_evening", &evening, at(ring_at.0 as f32 - 14.0, ring_at.1 as f32 + 6.0, 1.2), ring_c),
        ("pair_from_the_sea", &noon, Vec3::new(pair_at.0 as f32 + 2.0, SEA_LEVEL as f32 + 3.0, pair_at.1 as f32 - 24.0), pair_c),
        ("single", &noon, at(single.0 as f32 + 7.0, single.1 as f32 + 5.0, 1.7), at(single.0 as f32, single.1 as f32, 2.0)),
        ("huts", &noon, at(house_a.0 as f32 + 5.0, house_a.1 as f32 - 9.0, 1.7), Vec3::new(house_a.0 as f32, floor_a as f32 + 1.0, house_a.1 as f32)),
        ("ruined_hut", &noon, at(house_b.0 as f32 - 6.0, house_b.1 as f32 - 7.0, 1.7), Vec3::new(house_b.0 as f32, floor_b as f32 + 1.0, house_b.1 as f32)),
        ("spikes", &noon, at(spike_at.0 as f32 + 12.0, spike_at.1 as f32 - 10.0, 1.7), at(spike_at.0 as f32 + 3.0, spike_at.1 as f32 + 3.0, 3.0)),
        ("across", &noon, at(fx - w * 0.6, fz - w * 0.2, 2.5), ring_c),
        ("above", &noon, Vec3::new(fx, SEA_LEVEL as f32 + w * 0.9, fz - w * 1.4), Vec3::new(fx, SEA_LEVEL as f32, fz)),
    ];
    for (name, sky, eye, target) in shots {
        shoot(name, sky, eye, target);
    }
}

/// The top of the solid ground in a column of the drawn chunks.
fn chunks_top(chunks: &ChunkManager, x: i32, z: i32) -> i32 {
    (0..CHUNK_SIZE_Y as i32).rev().find(|&y| chunks.block_at(x, y, z).is_some_and(is_collidable)).unwrap_or(SEA_LEVEL)
}

/// **The anvil on a floor of cobble, close to and from a standing eye**, for
/// a before-and-after of its picture from one binary: `ANVIL_ASSETS` names
/// an assets folder to load the pictures from instead of the repository's.
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/shots ANVIL_TAG=before ANVIL_ASSETS=C:/abs/assets_before cargo test -p primitive_client --lib \
///     what_the_anvil_looks_like -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU; photographs anvils on a floor"]
fn what_the_anvil_looks_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let tag = std::env::var("ANVIL_TAG").unwrap_or_else(|_| "now".to_string());
    let settings = crate::settings::ClientSettings { anisotropy: 16, fov_degrees: 70.0, ..Default::default() };
    let assets = std::env::var("ANVIL_ASSETS")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets")));
    crate::logic::models::load(&assets);
    let textures = TextureManager::load(device, queue, &assets, settings.anisotropy).expect("textures load");
    let layers = textures.face_layers();
    let generator = WorldGen::new(1);
    let mut ground = Ground { chunks: HashMap::new() };
    for cz in -1..=1 {
        for cx in -1..=1 {
            ground.chunks.insert((cx, cz), generator.generate_chunk(ChunkPos::new(cx, cz)));
        }
    }
    // A yard of cobble at one height, everything over it cleared.
    let floor = 70;
    for z in -16..32 {
        for x in -16..32 {
            for y in floor - 3..floor + 30 {
                let id = if y <= floor { primitive_shared::types::BLOCK_COBBLESTONE } else { BLOCK_AIR };
                ground.set(x, y, z, id);
            }
        }
    }
    for (x, z) in [(6, 6), (9, 6), (6, 9)] {
        ground.set(x, floor + 1, z, primitive_shared::types::BLOCK_ANVIL);
    }
    let mut chunks = ChunkManager::new(5);
    for (_, chunk) in ground.chunks.drain() {
        chunks.insert(chunk);
    }
    let positions: Vec<ChunkPos> = (-1..=1).flat_map(|cz| (-1..=1).map(move |cx| ChunkPos::new(cx, cz))).collect();
    let mut light = LightMap::new();
    for &pos in &positions {
        light.load_chunk(&chunks, pos);
    }
    let mut cache = Box::<Neighbourhood>::default();
    let meshes: Vec<(ChunkPos, MeshBuffers)> = positions
        .iter()
        .map(|&pos| {
            cache.fill(pos, &chunks, &light);
            let mut buffers = MeshBuffers::default();
            build_mesh(pos, &cache, &layers, &generator, &mut buffers);
            (pos, buffers)
        })
        .collect();
    let noon = Sky::new(0.42, 900.0);
    let top = floor as f32 + 1.0;
    let shots = [
        ("close", Vec3::new(4.6, top + 1.1, 4.4), Vec3::new(6.5, top + 0.5, 6.5)),
        ("standing", Vec3::new(3.0, top + 1.62, 3.5), Vec3::new(7.5, top + 0.3, 7.5)),
    ];
    for (name, eye, target) in shots {
        let look = (target - eye).normalize();
        let mut camera = Camera::new(eye.as_dvec3(), SIZE.0 as f32 / SIZE.1 as f32);
        camera.yaw = look.z.atan2(look.x);
        camera.pitch = look.y.asin();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let mut png = draw_scene(
            device, queue, &textures, &settings, &camera, &noon, &meshes, SIZE,
            include_str!("shader.wgsl"), None, None, false, settings.msaa.max(1),
        );
        for pixel in png.pixels_mut() {
            pixel.0[3] = 255;
        }
        let path = format!("{out}/anvil_{tag}_{name}.png");
        png.save(&path).expect("write png");
        println!("  {path}");
    }
}
