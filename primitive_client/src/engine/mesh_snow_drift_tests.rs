//! The snow a cell holds without its id saying so (`drift_box`), drawn as
//! the snow beside it is: the same light and occlusion corner by corner,
//! a white top over every white side, and a cap on a bush.

use super::*;
use primitive_shared::dig::snow_layer;
use primitive_shared::types::{
    BLOCK_BUSH_LEAVES, BLOCK_GRASS, BLOCK_SNOW, BLOCK_STONE, BLOCK_STOOL, BLOCK_TALL_GRASS, CHUNK_VOLUME,
};

const G: usize = 40;

struct Field(Vec<BlockId>);

impl BlockSource for Field {
    fn block_at(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
        if gy < 0 || gy >= CHUNK_SIZE_Y as i32 {
            return Some(BLOCK_AIR);
        }
        let lx = gx.rem_euclid(CHUNK_SIZE_X as i32) as usize;
        let lz = gz.rem_euclid(CHUNK_SIZE_Z as i32) as usize;
        Some(self.0[Chunk::index(lx, gy as usize, lz)])
    }
    fn chunk_data(&self, _pos: ChunkPos) -> Option<&[BlockId]> {
        Some(&self.0)
    }
}

/// A meadow of turf at `G` under `eighths` of snow, with `put` set over it,
/// meshed with the light the world would give it -- the real flood, not a
/// sky of fifteen everywhere, so a wall beside a cell darkens its corners.
fn snowed_meadow(eighths: u8, put: &[((usize, usize, usize), BlockId)]) -> MeshBuffers {
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            for y in 0..G {
                blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
            }
            blocks[Chunk::index(x, G, z)] = BLOCK_GRASS;
            blocks[Chunk::index(x, G + 1, z)] = snow_layer(eighths);
        }
    }
    for &((x, y, z), id) in put {
        blocks[Chunk::index(x, y, z)] = id;
    }
    let world = Field(blocks);
    let pos = ChunkPos::new(0, 0);
    let mut light = LightMap::new();
    light.load_chunk(&world, pos);
    let mut cache = Neighbourhood::default();
    cache.fill(pos, &world, &light);
    let mut mesh = MeshBuffers::default();
    build_mesh(pos, &cache, &FaceLayers::by_kind_for_test(), &primitive_shared::worldgen::WorldGen::new(0), &mut mesh);
    mesh
}

/// A quad's height, and its corners' light words keyed by the corner of the
/// cell each is nearest.
type LitTop = (f32, Vec<((u8, u8), u32)>);

/// The flat quads of the snow's top picture whose middle is in cell
/// (`x`, `z`) and between `low` and `high`: each as its height and its four
/// corners' light, sky, block and occlusion, keyed by which corner of the
/// cell each is nearest.
fn snow_tops_in(mesh: &MeshBuffers, x: usize, z: usize, low: f32, high: f32) -> Vec<LitTop> {
    let snow = FaceLayers::by_kind_for_test().layer_for_face(BLOCK_SNOW, 0);
    mesh.vertices
        .chunks_exact(4)
        .filter(|quad| quad[0].tex_layer() == snow && (quad[0].packed >> 10) & 7 == 0)
        .filter(|quad| quad.iter().all(|v| (v.position[1] - quad[0].position[1]).abs() < 1e-4))
        .filter(|quad| {
            let cx = quad.iter().map(|v| v.position[0]).sum::<f32>() / 4.0;
            let cz = quad.iter().map(|v| v.position[2]).sum::<f32>() / 4.0;
            cx.floor() as usize == x && cz.floor() as usize == z && (low..=high).contains(&quad[0].position[1])
        })
        .map(|quad| {
            let mut corners: Vec<((u8, u8), u32)> = quad
                .iter()
                .map(|v| {
                    let corner = ((v.position[0] - x as f32).round() as u8, (v.position[2] - z as f32).round() as u8);
                    (corner, v.packed & 0x3FF)
                })
                .collect();
            corners.sort();
            (quad[0].position[1], corners)
        })
        .collect()
}

/// **The snow in a plant's cell is lit as a layer of it would be.**
///
/// "Снег светлеет у кустов и травы": the drift in a plant's cell was one box
/// lit flat from the cell's own light with nothing occluding any corner,
/// while the layer beside it took the cube's rule -- each corner the light
/// of the four cells over it, darkened by every wall at its edge. In an
/// open field the two agree; beside a rise, a bank or a wall the layer's
/// corners went down a shade and the drift's did not, and every plant on a
/// hillside meadow stood on a pale square. Here a block stands beside the
/// plant and another over that, so the corners at that edge are occluded:
/// the drift's top must carry exactly the words a layer in its place would.
#[test]
fn the_snow_in_a_plants_cell_is_lit_like_a_layer_of_it_would_be() {
    let wall = [((9, G + 1, 8), BLOCK_STONE), ((9, G + 2, 8), BLOCK_STONE), ((8, G + 2, 9), BLOCK_STONE)];
    for (plant, eighths) in [(BLOCK_TALL_GRASS, 4u8), (BLOCK_STOOL, 4), (BLOCK_TALL_GRASS, 6)] {
        let mut with_plant = wall.to_vec();
        with_plant.push(((8, G + 1, 8), plant));
        let drift = snowed_meadow(eighths, &with_plant);
        let layer = snowed_meadow(eighths, &wall);
        let field = (G + 1) as f32 + f32::from(eighths) / 8.0;
        let drawn = snow_tops_in(&drift, 8, 8, field - 0.02, field + 0.02);
        let want = snow_tops_in(&layer, 8, 8, field - 0.02, field + 0.02);
        assert_eq!(want.len(), 1, "the layer's top in the test world: {want:?}");
        assert_eq!(drawn.len(), 1, "the drift's top in a {}'s cell: {drawn:?}", primitive_shared::types::block_name(plant));
        assert!(
            want[0].1.iter().any(|&(_, word)| (word >> 8) & 3 != 3),
            "the test's wall occludes no corner of the layer: {want:?}"
        );
        assert_eq!(
            drawn[0].1,
            want[0].1,
            "the snow in a {}'s cell under {eighths} eighths is lit unlike a layer there would be",
            primitive_shared::types::block_name(plant)
        );
    }
}

/// **No white side round a cell with no white top.** Every side of the
/// snow's picture faces into a column that has the snow's top in it, at or
/// under the side's own top -- the snow at the side's foot: a bush, a tuft, a stool and a tall grass in a
/// meadow under four eighths. A bush stood in a square pit -- the field's
/// sides white round it, the turf at the bottom brown -- because a crown
/// held no drift.
#[test]
fn no_snowy_side_stands_round_a_cell_with_no_snow_on_top() {
    let things = [
        ((8, G + 1, 8), BLOCK_BUSH_LEAVES),
        ((8, G + 2, 8), BLOCK_BUSH_LEAVES),
        ((9, G + 1, 8), BLOCK_BUSH_LEAVES),
        ((4, G + 1, 4), BLOCK_TALL_GRASS),
        ((12, G + 1, 4), BLOCK_STOOL),
        ((4, G + 1, 12), BLOCK_TALL_GRASS),
    ];
    let mesh = snowed_meadow(4, &things);
    let side = FaceLayers::by_kind_for_test().layer_for_face(BLOCK_SNOW, 2);
    let mut bare = Vec::new();
    for quad in mesh.vertices.chunks_exact(4).filter(|quad| quad[0].tex_layer() == side) {
        let face = ((quad[0].packed >> 10) & 7) as usize;
        if face < 2 {
            continue;
        }
        let (axis, sign) = FACE_OUTWARD[face];
        let mut middle = [0.0f32; 3];
        for v in quad {
            for (m, p) in middle.iter_mut().zip(v.position) {
                *m += p / 4.0;
            }
        }
        middle[axis] += sign as f32 * 0.25;
        let (x, z) = (middle[0].floor(), middle[2].floor());
        // Only the field's own cells, not the chunk's open edge.
        if !(1.0..15.0).contains(&x) || !(1.0..15.0).contains(&z) {
            continue;
        }
        let side_top = quad.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
        // The snow at the foot of the side: in the cell it faces, or a cell
        // or two under that where the ground beside is lower.
        if snow_tops_in(&mesh, x as usize, z as usize, side_top - 2.0, side_top + 0.02).is_empty() {
            bare.push(([x, side_top, z], face));
        }
    }
    assert!(bare.is_empty(), "a white side faces into a cell with no snow on top: {bare:?}");
}

/// **A bush in a snowed meadow wears a cap** (`drift::cap_on`): the snow's
/// top over its top cell, an eighth to a quarter of a block over the leaves,
/// and none over the cell of it that has another over it.
#[test]
fn a_bush_in_a_snowed_meadow_wears_a_cap_of_snow() {
    let bush = [((8, G + 1, 8), BLOCK_BUSH_LEAVES), ((8, G + 2, 8), BLOCK_BUSH_LEAVES)];
    for eighths in [1u8, 4, 8] {
        let mesh = snowed_meadow(eighths, &bush);
        let crown = (G + 3) as f32;
        let cap = snow_tops_in(&mesh, 8, 8, crown + 0.05, crown + 0.5);
        let want = crown + f32::from(eighths.min(primitive_shared::drift::ON_A_CROWN)) / 8.0;
        assert!(
            cap.iter().any(|(at, _)| (at - want).abs() < 0.01),
            "no cap at {want} on a bush in {eighths} eighths: {:?}",
            cap.iter().map(|(at, _)| at).collect::<Vec<_>>()
        );
        // **Lit by the open sky over it.** The bush is the tallest thing in
        // the chunk, so its cap's top looks into the plane past the one the
        // snapshot fills -- which held nought, and the cap was black.
        for (_, corners) in cap.iter().filter(|(at, _)| (at - want).abs() < 0.01) {
            for &(corner, word) in corners {
                assert_eq!(word & 0x0F, 0x0F, "the cap's corner {corner:?} on a bush in {eighths} eighths is not under the sky: {word:#x}");
                assert_eq!((word >> 8) & 3, 3, "the cap's corner {corner:?} is occluded by nothing there: {word:#x}");
            }
        }
    }
}
