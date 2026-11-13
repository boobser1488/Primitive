//! What the water mirrors -- Bad Engine's since step 8b-2d-ii-b
//! (`bad_engine_render::reflection`, re-exported here whole, the module note
//! with it: the sky's picture, the screen's copy, the mirror, and what was
//! rejected). What is here is this game's: its frame's depth format filled
//! into the pipelines (`opt::depth_format`), what a cell of water is to the
//! mirror's plane (its blocks and fluid levels, `plane_for`), and the tools'
//! shortcut to a water layout (`for_a_tool`).

pub use bad_engine_render::reflection::*;

use glam::{DVec3, Vec3};
// The tests' own: what they read through `super::*` that the engine's
// module imports privately.
#[cfg(test)]
use glam::Mat4;

/// **The water, drawn**, at this game's depth format.
pub fn water_pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    multisample: wgpu::MultisampleState,
) -> wgpu::RenderPipeline {
    bad_engine_render::reflection::water_pipeline(device, module, layout, format, multisample, crate::engine::opt::depth_format())
}

/// **The mirrored world's two pipelines**, at this game's depth format.
pub fn mirror_pipelines(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    chunk_layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
) -> (wgpu::RenderPipeline, wgpu::RenderPipeline) {
    bad_engine_render::reflection::mirror_pipelines(device, module, chunk_layout, format, crate::engine::opt::depth_format())
}

/// **Which water the Full step mirrors this frame**, over this game's blocks:
/// a cell is water when `types::is_liquid` says so, and its surface stands
/// at `fluid::surface_height` of it. See the engine's `plane_for`.
pub fn plane_for(block_at: impl Fn(i32, i32, i32) -> Option<primitive_shared::types::BlockId>, eye: DVec3, look: Vec3) -> Option<f64> {
    use primitive_shared::types::is_liquid;
    bad_engine_render::reflection::plane_for(
        |x, y, z| block_at(x, y, z).filter(|&block| is_liquid(block)).map(primitive_shared::fluid::surface_height),
        eye,
        look,
    )
}

/// **The water's layout and pictures for a tool that draws water through
/// `LookPipelines`** without a frame of its own: the sky's step, so the
/// tool takes the sky's picture (`Targets::take_sky`) and binds the group
/// before the water, and nothing reads a screen it never copied. At a shader
/// compiled for the screen's step the ray then finds nothing and the lid is
/// the sky's, which is what a tool photographing something else wants of it.
#[cfg(test)]
pub(crate) fn for_a_tool(
    device: &wgpu::Device,
    globals_layout: &wgpu::BindGroupLayout,
    texture_layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> (wgpu::PipelineLayout, Targets) {
    let reflection_layout = layout(device);
    let pipeline_layout = water_pipeline_layout(device, globals_layout, texture_layout, &reflection_layout);
    let targets = Targets::new(
        device,
        TargetsFor {
            level: Reflections::Sky,
            format,
            size: (1, 1),
            samples: 1,
            depth: None,
            globals_layout,
            layout: &reflection_layout,
            depth_format: crate::engine::opt::depth_format(),
            mirror: crate::engine::opt::mirror_resolution(),
        },
    );
    (pipeline_layout, targets)
}

#[cfg(test)]
#[path = "reflection_tests.rs"]
mod tests;
