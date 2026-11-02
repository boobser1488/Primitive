//! The kiln and the bloomery as models (`furnace_block`): inside their cell,
//! wound outward, the box a ray stops at round exactly what is drawn, the
//! mouth toward whoever put them down, and the fire lit by itself.

use super::*;
use crate::engine::texture::FaceLayers;
use primitive_shared::types::{block_name, faced, Facing, BLOCK_BLOOMERY, BLOCK_BLOOMERY_LIT, BLOCK_KILN, BLOCK_KILN_LIT, MAX_LIGHT};

const FURNACES: [BlockId; 4] = [BLOCK_KILN, BLOCK_KILN_LIT, BLOCK_BLOOMERY, BLOCK_BLOOMERY_LIT];
const FACINGS: [Facing; 4] = [Facing::North, Facing::East, Facing::South, Facing::West];

/// The model as the mesher stands it in a cell at the origin, under open
/// sky and no fire: `furniture_block`, which is what the chunk, the hand,
/// the cracks and the outline all draw it through.
fn drawn(block: BlockId) -> Vec<Vertex> {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    furniture_block([0.0; 3], block, false, &FaceLayers::empty_for_test(), 0x0F, &mut vertices, &mut indices);
    assert_eq!(indices.len(), vertices.len() / 4 * 6, "{} is not drawn as quads", block_name(block));
    vertices
}

fn block_light(v: &Vertex) -> u32 {
    (v.light() >> 4) & 0x0F
}

/// A quad's outward normal from its winding, as `model_overlap` reads it.
fn normal(quad: &[Vertex]) -> glam::Vec3 {
    let p = |k: usize| glam::Vec3::from(quad[k].position);
    (p(1) - p(0)).cross(p(2) - p(1)).normalize_or_zero()
}

/// **It is a model and not the cube it was**: drawn at all, and more than a
/// box's six faces.
#[test]
fn a_kiln_and_a_bloomery_are_drawn_as_models_and_not_as_cubes() {
    for block in FURNACES {
        assert!(is_furniture(block) && drawn_as_model(block), "{} is not drawn as a model", block_name(block));
        let quads = drawn(block).len() / 4;
        assert!(quads > 60, "{} is {quads} quads, which is a box and not a furnace", block_name(block));
    }
}

/// **Inside its cell, and filling the box a ray stops at**: the outline is
/// drawn on the model's own faces (`mining::model_quads`) and the ray stops
/// at the block's aim box (`geometry::block_box_for_aim`), so the two agree
/// only while the model's extent *is* that box -- the whole cell, which is
/// also what the server collides it as. A model that came short of a side
/// would be a hand that hits air beside it; one past it, a furnace drawn
/// into the next cell.
#[test]
fn a_furnace_fills_the_box_it_is_aimed_at_by_and_stays_in_its_cell() {
    // Grown by a bite on each side (`BITE`), and that is all.
    let hair = 2.0 * BITE / 16.0 + 1e-4;
    for block in FURNACES {
        for facing in FACINGS {
            let id = faced(block, facing);
            let (lo, hi) = extent(&drawn(id));
            let (aim_lo, aim_hi) = primitive_shared::geometry::block_box_for_aim(id, 0, 0, 0, false).expect("aimed at");
            for axis in 0..3 {
                assert!(
                    (lo[axis] - aim_lo[axis]).abs() <= hair && (hi[axis] - aim_hi[axis]).abs() <= hair,
                    "{} facing {facing:?} is drawn {lo:?}..{hi:?} and aimed at {aim_lo:?}..{aim_hi:?}",
                    block_name(block)
                );
            }
        }
    }
}

/// **Every face looks out of its box**: a face wound the wrong way is culled
/// from the outside and seen from within, and a furnace drawn inside out is
/// a cage of its own back faces (`push_box` once drew every box that way).
/// The mesher emits a box as six quads in a row, so each six are one box.
#[test]
fn every_face_of_a_furnace_is_wound_outward() {
    for block in FURNACES {
        for facing in FACINGS {
            let vertices = drawn(faced(block, facing));
            assert_eq!(vertices.len() % 24, 0, "{} is not whole boxes", block_name(block));
            for (index, boxed) in vertices.chunks_exact(24).enumerate() {
                let middle = boxed.iter().map(|v| glam::Vec3::from(v.position)).sum::<glam::Vec3>() / 24.0;
                for quad in boxed.chunks_exact(4) {
                    let centre = quad.iter().map(|v| glam::Vec3::from(v.position)).sum::<glam::Vec3>() / 4.0;
                    assert!(
                        normal(quad).dot(centre - middle) > 0.0,
                        "{} facing {facing:?}: box {index} has a face wound inward at {centre:?}",
                        block_name(block)
                    );
                }
            }
        }
    }
}

/// **The mouth is toward whoever put it down**: alight, the fire seen in the
/// stoke hole or the tap faces the way the block faces -- the side a player
/// feeds it from -- whichever of the four that is.
#[test]
fn the_fire_in_the_mouth_faces_the_way_the_furnace_was_put_down() {
    for block in [BLOCK_KILN_LIT, BLOCK_BLOOMERY_LIT] {
        for facing in FACINGS {
            // Where the fire is, from the middle of the cell: the flue or the
            // charge is in the middle, and the mouth's fire pulls toward the
            // front. Not the sum of the glowing faces' normals, which is
            // nought for any closed box.
            let fire: Vec<glam::Vec3> = drawn(faced(block, facing))
                .iter()
                .filter(|v| block_light(v) == u32::from(MAX_LIGHT))
                .map(|v| glam::Vec3::from(v.position))
                .collect();
            let middle = fire.iter().sum::<glam::Vec3>() / fire.len().max(1) as f32;
            let toward = (middle - glam::Vec3::splat(0.5)) * glam::Vec3::new(1.0, 0.0, 1.0);
            let want = match facing {
                Facing::North => glam::Vec3::NEG_Z,
                Facing::South => glam::Vec3::Z,
                Facing::East => glam::Vec3::X,
                Facing::West => glam::Vec3::NEG_X,
            };
            assert!(
                toward.normalize_or_zero().dot(want) > 0.9,
                "{} facing {facing:?} shows its fire toward {toward:?}",
                block_name(block)
            );
        }
    }
}

/// **Only the fire is lit by the fire**: alight, the coals, the chamber and
/// the shaft's charge are drawn at the brightest a fire gives -- they are
/// the light -- and the clay round them by the cell's own light like any
/// model. Cold, nothing is.
#[test]
fn a_cold_furnace_has_no_glow_and_a_lit_one_glows_only_in_its_openings() {
    for (cold, lit) in [(BLOCK_KILN, BLOCK_KILN_LIT), (BLOCK_BLOOMERY, BLOCK_BLOOMERY_LIT)] {
        let glowing = |block: BlockId| drawn(block).iter().filter(|v| block_light(v) == u32::from(MAX_LIGHT)).count();
        assert_eq!(glowing(cold), 0, "a cold {} glows", block_name(cold));
        let (bright, all) = (glowing(lit), drawn(lit).len());
        assert!(bright > 0, "a lit {} shows no fire", block_name(lit));
        assert!(bright * 4 < all, "a lit {} glows in {bright} of {all} corners: the clay is alight too", block_name(lit));
    }
}

/// The highest drawn point over the middle of the cell (8, 8), in sixteenths.
fn floor_in_the_middle(vertices: &[Vertex]) -> f32 {
    vertices
        .chunks_exact(4)
        .filter(|quad| normal(quad).y > 0.9)
        .filter(|quad| {
            let (lo, hi) = extent(quad);
            lo.x <= 0.5 && hi.x >= 0.5 && lo.z <= 0.5 && hi.z >= 0.5
        })
        .map(|quad| quad[0].position[1] * 16.0)
        .fold(f32::MIN, f32::max)
}

/// The widest the model is at a height, in sixteenths, along x.
fn width_at(vertices: &[Vertex], y: f32) -> f32 {
    let (lo, hi) = vertices
        .chunks_exact(4)
        .filter(|quad| {
            let (lo, hi) = extent(quad);
            lo.y * 16.0 <= y && hi.y * 16.0 >= y
        })
        .fold((f32::MAX, f32::MIN), |(lo, hi), quad| {
            let (a, b) = extent(quad);
            (lo.min(a.x), hi.max(b.x))
        });
    (hi - lo) * 16.0
}

/// **A squat kiln and a tall narrow shaft, both open at the top**: the
/// kiln is broad at its belly and narrows to a collar round its flue; the
/// bloomery is narrower than the kiln at every height above its footing, and
/// what is under the middle of either's top is the flue or the charge, a hole
/// down into it -- not a lid.
#[test]
fn the_kiln_is_squat_the_bloomery_a_narrow_shaft_and_both_are_open_on_top() {
    let (kiln, bloomery) = (drawn(BLOCK_KILN), drawn(BLOCK_BLOOMERY));
    for y in [4.0, 8.0, 11.0] {
        assert!(
            width_at(&bloomery, y) < width_at(&kiln, y),
            "at {y}/16 the bloomery is {} wide and the kiln {}",
            width_at(&bloomery, y),
            width_at(&kiln, y)
        );
    }
    assert!(width_at(&kiln, 15.0) < width_at(&kiln, 5.0) - 4.0, "the kiln does not narrow to its flue");
    assert!(floor_in_the_middle(&kiln) <= 14.0 + 0.1, "the kiln's flue is shut: {}", floor_in_the_middle(&kiln));
    assert!(floor_in_the_middle(&bloomery) <= 13.0 + 0.1, "the bloomery's top is shut: {}", floor_in_the_middle(&bloomery));
}
