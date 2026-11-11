//! The map's texture array -- Bad Engine's since step 8b-2d-ii
//! (`bad_engine_render::map_paper`, re-exported here whole, with the module
//! note on why it is an array of its own and why two samplers). What is
//! here is this game's: the size of a tile, how many layers, and the paper
//! and the ink sheet laid on before the first tile is drawn.

pub use bad_engine_render::map_paper::*;

use crate::ui::map_sketch::{self, LAYERS, TILE};

/// This game's map array: `ui::map_sketch`'s tiles, with the paper and the
/// ink sheet already on their layers. `MapPaper::new` was this, and an
/// engine type cannot carry a game's constructor, so its two callers say
/// `map_paper::paper`.
pub fn paper(device: &wgpu::Device, queue: &wgpu::Queue) -> MapPaper {
    let paper = MapPaper::new(device, TILE, LAYERS);
    paper.upload(queue, map_sketch::PAPER_LAYER, &map_sketch::paper().into_raw());
    paper.upload(queue, map_sketch::INK_LAYER, &map_sketch::ink().into_raw());
    paper
}
