//! The marble column: its row, its model and its picture.

use primitive_shared::blocks::{definition, BlockDef, Tier, Work};
use primitive_shared::rustmod::{BlockLook, Content};
use primitive_shared::types::BLOCK_STONE;

/// What `/give` calls it. Not "marble": that is the game's own rock.
pub const NAME: &str = "marble_column";

/// A plinth, a shaft and a capital, in sixteenths of the cell.
///
/// **The plinth and the capital are the whole cell wide**, so a row of
/// columns under a lintel reads as one colonnade and the collider -- which
/// is the cube the row says (`Shape::Cube`) -- is a lie of two sixteenths
/// on each side of the shaft and nowhere else.
pub const BOXES: [([f32; 3], [f32; 3]); 3] = [
    ([0.0, 0.0, 0.0], [16.0, 3.0, 16.0]),
    ([2.0, 3.0, 2.0], [14.0, 13.0, 14.0]),
    ([0.0, 13.0, 0.0], [16.0, 16.0, 16.0]),
];

pub fn content(content: &mut Content) {
    let row = BlockDef {
        name: NAME,
        // **Not opaque** (`types::is_opaque` asks for fifteen): the shaft
        // does not fill the cell, and an opaque block hides the faces of
        // its neighbours -- a wall built against a column would show a
        // hole through itself where the shaft is narrower than the cell.
        opacity: 14,
        // Dressed stone that a hand can lift down again: a mod's block is
        // for building with, and the stone age has no pick for marble.
        hardness: Some(2.0),
        needs: Tier::Hand,
        work: Work::Any,
        drop: None,
        weight: 2.6,
        placeable: true,
        ..*definition(BLOCK_STONE)
    };
    let look = BlockLook { picture: picture(), boxes: BOXES.to_vec() };
    if let Err(why) = content.block(row, look) {
        eprintln!("[marble_block] {why}");
    }
}

/// White marble with grey veins, drawn in code: 16x16 RGBA.
///
/// The veins are two sine waves bent by a cheap hash, which is what a vein
/// in a cut face looks like -- a line that wanders, not a grid. The same
/// picture every run: it is a function of the pixel, nothing else.
pub fn picture() -> Vec<u8> {
    let mut out = Vec::with_capacity(16 * 16 * 4);
    for y in 0..16u32 {
        for x in 0..16u32 {
            let hash = (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663)) % 7;
            let fx = x as f32;
            let fy = y as f32;
            let vein = ((fx * 0.55 + fy * 0.9 + (fy * 0.7).sin() * 2.0).sin()).abs();
            let base = 226.0 + hash as f32 * 2.5;
            let shade = if vein < 0.12 { base - 70.0 } else if vein < 0.25 { base - 28.0 } else { base };
            let v = shade.clamp(0.0, 255.0) as u8;
            // A warm white: marble is never the white of paper.
            out.extend_from_slice(&[v, v.saturating_sub(3), v.saturating_sub(8), 255]);
        }
    }
    out
}
