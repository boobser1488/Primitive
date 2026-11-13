//! **A decal that multiplies the ground already drawn**: one quad a mark,
//! lying on the surface it was pressed into, its colour the ground's own
//! times a shade -- so it is lit by whatever lights the ground (the sun, a
//! shadow across it, a fire at night, the fog) without a lighting of its
//! own to drift from the terrain's.
//!
//! Cut out of a game's `engine/tracks.rs` (its footprints) at Bad Engine
//! step 8b-2d-ii-b: the vertex and the pipeline. Why a multiply and not a
//! picture of a print, and why not the chunk's own mesh, is argued in that
//! module, which keeps the prints themselves -- which are drawn, where, how
//! old -- and fills these vertices. The shader entry points are the module
//! handed in (that game's terrain shader: `vs_track` and its fragment).

use bytemuck::{Pod, Zeroable};

/// One corner of a decal's quad -- a print in the ground, in the game it
/// came from.
///
/// Its own format rather than the terrain's `Vertex`, whose every bit is
/// spoken for: a print wants the two directions its picture runs across the
/// ground (to turn its normal map with it), two layers, and how plain it
/// still is -- none of which a chunk's vertex has room for, and five hundred
/// quads of forty bytes is eighty kilobytes, which is nothing.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable, PartialEq)]
pub struct DecalVertex {
    /// Relative to the frame's render origin, like every dynamic vertex.
    pub position: [f32; 3],
    pub uv: [f32; 2],
    /// Which way across the ground the picture's `u` runs, and then its
    /// `v`: x and z of each. A right foot's `u` runs the other way, which is
    /// the mirror.
    pub axes: [f32; 4],
    /// The shade's layer, and the normal map's above sixteen bits.
    pub layers: u32,
    /// Sky light in the low four bits, block light in the next four, and how
    /// plain the print still is (a game's `tracks::strength`, 0..255) above them.
    pub look: u32,
}

impl DecalVertex {
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRIBUTES: [wgpu::VertexAttribute; 5] =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x4, 3 => Uint32, 4 => Uint32];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<DecalVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRIBUTES,
        }
    }
}

/// **The pipeline that draws them**, plain or shadowed: the same state in
/// both, and in the offscreen tool that photographs them, so the three
/// cannot drift apart. `layout` is the terrain's (two groups) for the plain
/// one and the shadowed terrain's (three) for the other; `module` is the
/// terrain's own shader, already specialised for the atlas and the lighting.
#[allow(clippy::too_many_arguments)]
pub fn pipeline(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    vertex_entry: &str,
    fragment_entry: &str,
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    multisample: wgpu::MultisampleState,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState { module, entry_point: vertex_entry, buffers: &[DecalVertex::layout()] },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: fragment_entry,
            targets: &[Some(wgpu::ColorTargetState {
                format,
                // **dst * src, twice**: `src * dst + dst * src`. A shader
                // output of a half is the ground unchanged, under it darker,
                // over it lighter -- up to twice, which a packed floor never
                // asks for. Alpha is the ground's, untouched.
                blend: Some(wgpu::BlendState {
                    color: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::Dst,
                        dst_factor: wgpu::BlendFactor::Src,
                        operation: wgpu::BlendOperation::Add,
                    },
                    alpha: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::Zero,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: wgpu::BlendOperation::Add,
                    },
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            // A right foot is a left one mirrored, which turns its winding
            // over; and a print is only ever seen from above anyway.
            cull_mode: None,
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            // **Tested, never written**, so a print lies on the ground
            // without taking its depth, and the water pass after it still
            // blends over a print on a river bank correctly. It wins the test
            // against the face it lies on by a nudge in the vertex shader
            // (`vs_track`, after `mesh::DECAL_TINT`): a pipeline bias was the
            // cracks' answer, but the snow cover a print lies on is itself a
            // nudged decal, and only the same nudge, doubled, is sure to beat
            // it at every distance.
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample,
        multiview: None,
    })
}
