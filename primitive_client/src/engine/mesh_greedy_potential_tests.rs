use super::*;
use crate::logic::chunk_manager::ChunkManager;
use primitive_shared::types::ChunkPos;
use primitive_shared::worldgen::WorldGen;
use std::collections::{HashMap, HashSet};

/// Everything a merged rectangle would have to agree on: which of
/// the six directions, the plane it lies in, the texture layer, the
/// foliage tint, and the corner lighting with the translucent flag.
type Key = (u8, i32, u32, u32, u32);

/// What a quad turned out to be.
enum Shape {
    /// A unit square on the grid, lit by one value at all four
    /// corners: the only thing a merge can touch. Carries its key
    /// and where in the plane it sits, in whole cells.
    Mergeable(Key, (i32, i32)),
    /// A unit square whose corners disagree. Ambient occlusion and
    /// a light gradient both do this, and both happen exactly where
    /// the geometry is densest.
    LitPerCorner,
    /// Not a unit square at all: a layer, a slab, a tuft of grass.
    NotASquare,
}

fn classify(quad: &[Vertex]) -> Shape {
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for vertex in quad {
        for axis in 0..3 {
            lo[axis] = lo[axis].min(vertex.position[axis]);
            hi[axis] = hi[axis].max(vertex.position[axis]);
        }
    }
    // Flat on exactly one axis, one cell across on the other two,
    // and sitting on the integer grid. Anything else -- a sprite's
    // diagonal, a slab's shortened side -- cannot become a
    // grid-aligned rectangle however it is lit.
    let flat: Vec<usize> = (0..3).filter(|&axis| hi[axis] - lo[axis] < 1e-4).collect();
    let [normal] = flat[..] else {
        return Shape::NotASquare;
    };
    let (u, v) = other_axes(normal);
    let square = (hi[u] - lo[u] - 1.0).abs() < 1e-4 && (hi[v] - lo[v] - 1.0).abs() < 1e-4;
    let on_grid = [normal, u, v]
        .iter()
        .all(|&axis| (lo[axis] - lo[axis].round()).abs() < 1e-4);
    if !square || !on_grid {
        return Shape::NotASquare;
    }

    // Sky, block and ambient occlusion live in the bottom ten bits.
    // The face index above them is the same for all four corners of
    // one quad by construction, so it needs no comparing.
    let lighting = quad[0].light() & 0x3ff;
    if quad.iter().any(|vertex| vertex.light() & 0x3ff != lighting) {
        return Shape::LitPerCorner;
    }
    let face = ((quad[0].light() >> 10) & 7) as u8;
    let translucent = quad[0].light() & TRANSLUCENT_BIT;
    Shape::Mergeable(
        (
            face,
            lo[normal].round() as i32,
            quad[0].tex_layer(),
            quad[0].tint(),
            lighting | translucent,
        ),
        (lo[u].round() as i32, lo[v].round() as i32),
    )
}

/// The standard greedy pass over one plane: take the lowest cell
/// left, run it as far as it goes along u, then grow that whole run
/// along v while every cell of the next row is there. Returns how
/// many rectangles it took to cover them all.
fn merge(cells: &HashSet<(i32, i32)>) -> usize {
    let mut left = cells.clone();
    let mut order: Vec<(i32, i32)> = cells.iter().copied().collect();
    order.sort_unstable_by_key(|&(u, v)| (v, u));
    let mut rectangles = 0;
    for start in order {
        if !left.contains(&start) {
            continue;
        }
        let (u0, v0) = start;
        let mut width = 1;
        while left.contains(&(u0 + width, v0)) {
            width += 1;
        }
        let mut height = 1;
        while (0..width).all(|d| left.contains(&(u0 + d, v0 + height))) {
            height += 1;
        }
        for dv in 0..height {
            for du in 0..width {
                left.remove(&(u0 + du, v0 + dv));
            }
        }
        rectangles += 1;
    }
    rectangles
}

#[test]
#[ignore = "a measurement, not an assertion -- run it explicitly"]
fn greedy_meshing_potential() {
    // Real generated terrain rather than a hand-built fixture. The
    // shape is the entire question: a fixture with a deliberately
    // jagged surface has no runs to find and would report merging
    // as worthless, and a flat plain would report it as halving
    // everything. Several seeds, because a seed is a landscape.
    for seed in [1337u32, 7, 2024] {
        let generator = WorldGen::new(seed);
        let mut chunks = ChunkManager::new(4);
        let mut light = LightMap::new();
        for cx in -1..=1 {
            for cz in -1..=1 {
                chunks.insert(generator.generate_chunk(ChunkPos::new(cx, cz)));
            }
        }
        for cx in -1..=1 {
            for cz in -1..=1 {
                light.load_chunk(&chunks, ChunkPos::new(cx, cz));
            }
        }
        let pos = ChunkPos::new(0, 0);
        let mut cache = Neighbourhood::default();
        cache.fill(pos, &chunks, &light);
        let mut mesh = MeshBuffers::default();
        build_mesh(
            pos,
            &cache,
            &crate::engine::texture::FaceLayers::empty_for_test(),
            &generator,
            &mut mesh,
        );

        // Only the passes a merge could touch. Sprites are two
        // crossed planes standing in a cell and merge with nothing.
        let solid = &mesh.indices[..mesh.solid_index_count as usize];
        let leaves = &mesh.indices[mesh.solid_index_count as usize..mesh.leaf_end as usize];

        let mut planes: HashMap<Key, HashSet<(i32, i32)>> = HashMap::new();
        let (mut total, mut per_corner, mut not_square) = (0usize, 0usize, 0usize);
        for pass in [solid, leaves] {
            for quad in pass.chunks_exact(6) {
                let base = *quad.iter().min().expect("six indices") as usize;
                total += 1;
                match classify(&mesh.vertices[base..base + 4]) {
                    Shape::Mergeable(key, cell) => {
                        planes.entry(key).or_default().insert(cell);
                    }
                    Shape::LitPerCorner => per_corner += 1,
                    Shape::NotASquare => not_square += 1,
                }
            }
        }

        let eligible: usize = planes.values().map(HashSet::len).sum();
        let merged: usize = planes.values().map(merge).sum();
        // What the chunk would cost afterwards: the merged
        // rectangles plus every face the merge could not touch.
        let after = merged + per_corner + not_square;
        let sprites = (mesh.indices.len() - mesh.leaf_end as usize) / 6;
        let percent = |n: usize| n as f32 / total.max(1) as f32 * 100.0;

        println!("\nseed {seed}");
        println!("  faces (solid + leaves)  {total}");
        println!(
            "    lit per corner        {per_corner} ({:.0}%) -- AO or a light gradient",
            percent(per_corner)
        );
        println!(
            "    not a unit square     {not_square} ({:.0}%) -- layers, slabs",
            percent(not_square)
        );
        println!("    mergeable             {eligible} ({:.0}%)", percent(eligible));
        println!("  those merge to          {merged} rectangles");
        println!(
            "  chunk faces after       {after} ({:+.0}% overall)",
            (after as f32 / total.max(1) as f32 - 1.0) * 100.0
        );
        println!("  (plus {sprites} sprite quads, which never merge)");
    }
}
