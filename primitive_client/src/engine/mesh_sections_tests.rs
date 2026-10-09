//! The section cull against the world it culls: every triangle the walk
//! leaves out must be one no line of sight from the eye reaches.
//!
//! The unit tests in `sections_tests` check the walk on columns drawn by
//! hand; these mesh real terrain the way the game does, walk it from an
//! eye on the ground and an eye in a cave, and then trace a ray from the
//! eye to points on every triangle the renderer would not have drawn. A
//! ray that arrives through nothing but cells sight passes is a hole a
//! player would see -- the sky through a hillside, a cave wall missing --
//! and fails the test with where it is.

use super::*;
use crate::engine::sections::{Shown, Walk};
use crate::logic::chunk_manager::ChunkManager;
use primitive_shared::types::{ChunkPos, CHUNK_SIZE_X, CHUNK_SIZE_Z};
use primitive_shared::worldgen::{Preset, Scale, WorldGen, Zone};

/// Generated half-width, meshed half-width: a meshed chunk has its
/// neighbours loaded, as in the game.
const LOADED: i32 = 3;
const MESHED: i32 = 2;

struct Patch {
    chunks: ChunkManager,
    meshes: Vec<(ChunkPos, MeshBuffers)>,
    centre: ChunkPos,
}

fn patch(gen: &WorldGen, centre: ChunkPos) -> Patch {
    let mut chunks = ChunkManager::new(8);
    for dx in -LOADED..=LOADED {
        for dz in -LOADED..=LOADED {
            chunks.insert(gen.generate_chunk(ChunkPos::new(centre.x + dx, centre.z + dz)));
        }
    }
    let mut light = LightMap::new();
    for dx in -LOADED..=LOADED {
        for dz in -LOADED..=LOADED {
            light.load_chunk(&chunks, ChunkPos::new(centre.x + dx, centre.z + dz));
        }
    }
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let mut cache = Neighbourhood::default();
    let mut meshes = Vec::new();
    for dx in -MESHED..=MESHED {
        for dz in -MESHED..=MESHED {
            let pos = ChunkPos::new(centre.x + dx, centre.z + dz);
            let mut out = MeshBuffers::default();
            cache.fill(pos, &chunks, &light);
            build_mesh(pos, &cache, &layers, gen, &mut out);
            meshes.push((pos, out));
        }
    }
    Patch { chunks, meshes, centre }
}

fn stops_sight(chunks: &ChunkManager, cell: [i32; 3]) -> bool {
    chunks
        .block_at(cell[0], cell[1], cell[2])
        .is_some_and(|id| cover_table()[id as usize] == FULL_COVER)
}

/// Whether a straight line from `from` to `to` crosses only cells sight
/// passes through -- the cells it starts and ends in excepted, since the
/// eye is in air and the end is nudged into the air a face looks into.
fn clear_line(chunks: &ChunkManager, from: [f32; 3], to: [f32; 3]) -> bool {
    let mut cell = from.map(|v| v.floor() as i32);
    let end = to.map(|v| v.floor() as i32);
    let dir = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let mut step = [0i32; 3];
    let mut next = [f32::INFINITY; 3];
    let mut delta = [f32::INFINITY; 3];
    for a in 0..3 {
        if dir[a] > 0.0 {
            step[a] = 1;
            delta[a] = 1.0 / dir[a];
            next[a] = ((cell[a] + 1) as f32 - from[a]) / dir[a];
        } else if dir[a] < 0.0 {
            step[a] = -1;
            delta[a] = -1.0 / dir[a];
            next[a] = (cell[a] as f32 - from[a]) / dir[a];
        }
    }
    for _ in 0..4096 {
        if cell == end {
            return true;
        }
        let a = if next[0] <= next[1] && next[0] <= next[2] {
            0
        } else if next[1] <= next[2] {
            1
        } else {
            2
        };
        if next[a] > 1.0 {
            return true;
        }
        cell[a] += step[a];
        next[a] += delta[a];
        if cell != end && stops_sight(chunks, cell) {
            return false;
        }
    }
    true
}

/// Walks the patch from `eye` and returns every left-out triangle some
/// line from the eye reaches, as (chunk, its corners).
/// A triangle in sight that was left out: its chunk and its corners.
type Seen = (ChunkPos, [[f32; 3]; 3]);

fn seen_but_left_out(patch: &Patch, eye: [f32; 3]) -> (usize, Vec<Seen>) {
    let mut walk = Walk::default();
    let columns = patch
        .meshes
        .iter()
        .map(|(pos, out)| ((pos.x - patch.centre.x, pos.z - patch.centre.z), &out.sections.joins, out.top));
    let shown = walk.run(eye[1], MESHED, columns);
    let mut left_out = 0;
    let mut seen = Vec::new();
    for (pos, out) in &patch.meshes {
        let window = match shown((pos.x - patch.centre.x, pos.z - patch.centre.z)) {
            Shown::Whole => continue,
            Shown::Hidden => [(0, 0); 6],
            Shown::Sections(lo, hi) => out.sections.window(lo, hi),
        };
        let origin = [(pos.x * CHUNK_SIZE_X as i32) as f32, 0.0, (pos.z * CHUNK_SIZE_Z as i32) as f32];
        for face in 0..6 {
            let (axis, sign) = FACE_OUTWARD[face];
            let group = out.solid_groups[face] as usize..out.solid_groups[face + 1] as usize;
            let (from, to) = (window[face].0 as usize, window[face].1 as usize);
            for at in group.step_by(3) {
                if (from..to).contains(&at) {
                    continue;
                }
                left_out += 1;
                let corners: [[f32; 3]; 3] = std::array::from_fn(|k| {
                    let p = out.vertices[out.indices[at + k] as usize].position;
                    [p[0] + origin[0], p[1], p[2] + origin[2]]
                });
                let centre: [f32; 3] = std::array::from_fn(|a| (corners[0][a] + corners[1][a] + corners[2][a]) / 3.0);
                let mut points = vec![centre];
                for corner in &corners {
                    points.push(std::array::from_fn(|a| corner[a] + (centre[a] - corner[a]) * 0.1));
                }
                let visible = points.iter().any(|point| {
                    let mut point = *point;
                    point[axis] += 0.02 * sign as f32;
                    clear_line(&patch.chunks, eye, point)
                });
                if visible {
                    seen.push((*pos, corners));
                }
            }
        }
    }
    (left_out, seen)
}

fn night() -> WorldGen {
    WorldGen::with_scale(4242, Preset::Normal, Zone::Temperate, Scale::Regional)
}

#[test]
fn nothing_the_section_cull_leaves_out_can_be_seen_from_the_ground() {
    let gen = night();
    let (sx, sz) = gen.spawn_column();
    let centre = ChunkPos::new(sx.div_euclid(16), sz.div_euclid(16));
    // Spawn, and patches further out with other ground under them: a
    // hill, a hollow, a shore -- whatever the generator put there.
    for step in 0..4 {
        let centre = ChunkPos::new(centre.x + step * 6, centre.z - step * 4);
        let patch = patch(&gen, centre);
        // Five eyes a patch: the middle of the chunk and four corners.
        for (x, z) in [(8, 8), (1, 1), (14, 1), (1, 14), (14, 14)] {
            let ground = patch.chunks.get(centre).unwrap().height_at(x, z);
            let eye = [(centre.x * 16 + x as i32) as f32 + 0.5, ground as f32 + 2.62, (centre.z * 16 + z as i32) as f32 + 0.5];
            let (left_out, seen) = seen_but_left_out(&patch, eye);
            assert!(left_out > 0, "the walk from {eye:?} left nothing out: the test is testing nothing");
            assert!(
                seen.is_empty(),
                "{} of {left_out} triangles left out are in sight of {eye:?}, the first {:?}",
                seen.len(),
                seen.first()
            );
        }
    }
}

#[test]
fn nothing_the_section_cull_leaves_out_can_be_seen_from_a_cave() {
    let gen = night();
    let (sx, sz) = gen.spawn_column();
    let centre = ChunkPos::new(sx.div_euclid(16), sz.div_euclid(16));
    // The search for a cave goes out from spawn chunk by chunk until a
    // patch has an open cell well under its ground.
    for ring in 0..6 {
        let centre = ChunkPos::new(centre.x + ring * 5, centre.z);
        let patch = patch(&gen, centre);
        let chunk = patch.chunks.get(centre).unwrap();
        let mut cave = None;
        'search: for x in 2..14 {
            for z in 2..14 {
                let ground = chunk.height_at(x, z);
                for y in 8..(ground - 12).max(8) {
                    let (gx, gz) = (centre.x * 16 + x as i32, centre.z * 16 + z as i32);
                    if !stops_sight(&patch.chunks, [gx, y, gz]) && !stops_sight(&patch.chunks, [gx, y + 1, gz]) {
                        cave = Some([gx as f32 + 0.5, y as f32 + 1.62, gz as f32 + 0.5]);
                        break 'search;
                    }
                }
            }
        }
        let Some(eye) = cave else { continue };
        let (left_out, seen) = seen_but_left_out(&patch, eye);
        assert!(left_out > 0, "the walk from a cave left nothing out");
        assert!(
            seen.is_empty(),
            "{} of {left_out} triangles left out are in sight of {eye:?}, the first {:?}",
            seen.len(),
            seen.first()
        );
        return;
    }
    panic!("no cave within six patches of spawn: move the search");
}
