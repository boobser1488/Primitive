//! **Блеск блоков** -- which of this game's pictures shine, and how. The
//! mechanism is Bad Engine's since step 8b-2d-ii (`bad_engine_render::shine`,
//! re-exported here whole, with the module note: how a shiny face is found,
//! what was rejected, what it costs); this game's look is here: its four
//! materials, its table of shiny files, and the frame's depth format filled
//! in for the pipeline.

pub use bad_engine_render::shine::*;
// The tests' own: what they read through `super::*` that the engine's
// module imports privately.
#[cfg(test)]
use std::borrow::Cow;

/// Ice: water's F0, nearly smooth, the strongest of them -- a frozen lake is
/// the one shiny surface the world makes on its own, and seen along it,
/// it is a mirror.
pub const ICE: Material = Material { f0: 0.02, roughness: 0.15, strength: 0.7, metal: false };
/// A plate of worked metal, hammered but not polished.
pub const WORKED_METAL: Material = Material { f0: 0.55, roughness: 0.45, strength: 0.35, metal: true };
/// Bronze as the cast things wear it (`furniture/bronze.png`).
pub const CAST_BRONZE: Material = Material { f0: 0.5, roughness: 0.55, strength: 0.3, metal: true };
/// The anvil: cast and weathered (its row in blocks.toml), the dullest of
/// the metals -- the face that was hammered on is the only bright part.
pub const WEATHERED_BRONZE: Material = Material { f0: 0.4, roughness: 0.7, strength: 0.2, metal: true };

/// **Which pictures shine, by file.** A picture rather than a block, as the
/// ground's variation is decided (`FaceLayers::is_ground`): the mesher and
/// the shader both know a face by its layer, a merged rectangle is one
/// layer, and the metal plates are worn by models that are no block at all.
///
/// **No polished stone, because the game has none**: dressed stone was
/// taken out (`crafting/hands.rs`, recipe 2), marble lies as it was quarried
/// and the mason's block is a stump with a slab on it. When a polished stone
/// is added its picture goes here with an F0 of four hundredths. Nor a metal
/// *block*: the five metals are plates the models are cut from
/// (`texture::EXTRA_TEXTURES`), which is where the metal in the world is.
pub const PICTURES: &[(&str, Material)] = &[
    ("terrain/ice.png", ICE),
    ("metal/copper_metal.png", WORKED_METAL),
    ("metal/tin_metal.png", WORKED_METAL),
    ("metal/bronze_metal.png", WORKED_METAL),
    ("metal/iron_metal.png", WORKED_METAL),
    ("metal/steel_metal.png", WORKED_METAL),
    ("furniture/bronze.png", CAST_BRONZE),
    ("furniture/anvil.png", WEATHERED_BRONZE),
];

/// The material a picture's file has, if it shines.
pub fn material_of(file: &str) -> Option<Material> {
    PICTURES.iter().find(|(name, _)| *name == file).map(|(_, material)| *material)
}

/// **The shine's pipeline**, at this game's depth format (`opt::depth_format`).
pub fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    water_layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    multisample: wgpu::MultisampleState,
) -> wgpu::RenderPipeline {
    bad_engine_render::shine::pipeline(device, module, water_layout, format, multisample, crate::engine::opt::depth_format())
}

#[cfg(test)]
#[path = "shine_tests.rs"]
mod tests;
