//! The selection outline -- Bad Engine's since step 8b-2d-ii
//! (`bad_engine_render::outline`, re-exported here whole, the module note
//! with it). What is here is this game's frame format filled in: the
//! engine's `has_stencil`, `pipelines` and `draw` take the depth format, and
//! these three with the old signatures hand them `opt::depth_format`, which
//! `PRIMITIVE_OPT_DEPTH16` can make a format with no stencil -- the outline
//! is then simply not drawn.

pub use bad_engine_render::outline::*;

use crate::engine::renderer::DynamicMesh;

/// Whether the frame's depth buffer has a stencil to draw the outline with.
pub fn has_stencil() -> bool {
    bad_engine_render::outline::has_stencil(crate::engine::opt::depth_format())
}

/// The mask and the band, from the terrain's module, for the main pass.
pub fn pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    multisample: wgpu::MultisampleState,
) -> Pipelines {
    bad_engine_render::outline::pipelines(device, layout, module, format, multisample, crate::engine::opt::depth_format())
}

/// Draws the outline; returns how many draw calls it made.
pub fn draw<'p>(
    pass: &mut wgpu::RenderPass<'p>,
    pipelines: &'p Pipelines,
    mesh: &'p DynamicMesh,
    globals: &'p wgpu::BindGroup,
    atlas: &'p wgpu::BindGroup,
) -> u32 {
    bad_engine_render::outline::draw(pass, pipelines, mesh, globals, atlas, crate::engine::opt::depth_format())
}
