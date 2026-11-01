//! **The selection outline: one thin black line round the silhouette of
//! what the crosshair is on.**
//!
//! "Сделай обводку тонкой и черной. Сейчас она для всех элементов модели,
//! сделай по контуру." The outline was a bar along every edge of every part
//! of the target (`mining::frame_quad`): on a chair every slat, rung, leg and
//! post was framed on its own, so the outline drew how the chair is *built*
//! rather than what shape it is. Keeping only the 3D edges where the union of
//! the parts turns outward was tried first and changed almost nothing: a slat
//! is a convex box, and its edges *are* edges of the union. A silhouette is a
//! property of the picture, not of the geometry, and has to be found where
//! the picture is.
//!
//! ## How it is drawn
//!
//! Two draws of the same few hundred triangles -- the target's own faces, as
//! `mining::model_quads` hands them to the cracks -- inside the main pass,
//! straight after the figures, and **nothing at all on a frame with nothing
//! aimed at**:
//!
//! 1. **The mask** (`vs_outline_mask`): every face of the target, depth
//!    tested against the world drawn so far and pulled a thousandth of its
//!    distance toward the eye so it wins against the very faces the mesher
//!    drew for the same block. No colour and no depth are written; the
//!    stencil is set to one wherever the target can be seen.
//! 2. **The band** (`vs_outline_band`): a rim round each of the same faces,
//!    `OUTLINE_PIXELS` wide *on the screen* -- the face's corners as they are
//!    and pushed out along the mitre of its two edges as they are projected
//!    (`push_face`) -- drawn black wherever the stencil is still nought.
//!    Inside the target's visible pixels that is nowhere, so a slat over a
//!    post, a rung across a leg, a seam between two boards draws nothing:
//!    only the line round the outside is left.
//!
//! The band is depth tested too, its outer edge pulled toward the eye by a
//! fiftieth of its distance: a block standing in front of the target hides
//! the line where it hides the target, and the floor a block stands on does
//! not hide the line along its foot (the strip of floor just in front of
//! the foot is nearer the eye than the foot is, by about the band's own
//! width over the tangent of the angle the eye looks down at). See the
//! constants in `shader.wgsl` for the numbers.
//!
//! A line along the edge of a block standing flush beside the target and in
//! front of it is kept: the two faces meet at no depth at all, and the line
//! there is the edge of what a click will hit.
//!
//! **A full block is the same path**: its six faces go through it as a
//! model's do, and come out as the hexagon or the rectangle the cube makes
//! on the screen, not as its twelve edges.
//!
//! ## What it costs
//!
//! The stencil lives in the depth buffer's own four bytes a sample
//! (`opt::depth_format` is `Depth24PlusStencil8` now), in tile memory on a
//! phone, cleared with the depth and discarded with it: no new attachment,
//! no new pass, no bandwidth. Per frame with something aimed at: two
//! pipeline switches and two draws of the target's faces (a chair is about
//! ninety quads, twelve corners and ten triangles each), the mask touching the target's pixels and the band those
//! and a two-pixel rim round them, with the stencil test throwing away
//! everything inside before the fragment shader runs. With nothing aimed at:
//! nothing.
//!
//! ## Rejected
//!
//! * **A screen-space pass over a mask picture** -- draw the target into a
//!   texture of its own, then darken the pixels just outside its edge in a
//!   full-screen (scissored) pass. It needs the scene's depth after the main
//!   pass, which the pass discards on purpose (see its `depth_ops`): storing
//!   it is a copy of the whole multisampled depth buffer out of tile memory a
//!   frame -- 33 MB at 1080p and four samples -- plus a screen-sized mask
//!   picture cleared, resolved and read back, on every frame the crosshair
//!   is on a block, which on foot is nearly every frame. The stencil does the
//!   same job inside the pass that already has the depth.
//! * **An inverted hull** -- each part grown and drawn inside out in black,
//!   behind the model. No new state at all, but its width is in blocks (a
//!   hair at five blocks, a thick rope at arm's length) and it lines every
//!   depth jump inside the model as well: a slat over the post behind it is a
//!   jump, and gets a line -- which is the per-part look the owner asked to
//!   be rid of, by another road.
//! * **Keeping the 3D edges the union of the parts turns outward at** --
//!   tried (`target/contour/edge_trim.patch`), see the top of this file.
//! * **The silhouette without the mask, the band tested against depth
//!   alone** -- the band pulled toward the eye is nearer than the target's
//!   own faces it covers, so it would paint the target black.
//! * **The mask drawn without the depth test** (the whole projected target,
//!   hidden parts included). Then a block sunk in the floor is "seen" down
//!   to its buried sides, the band starts below them, the floor hides it,
//!   and the near edge of the one block a player digs most has no line.

use bytemuck::{Pod, Zeroable};

/// One corner of a face of the outlined thing, with the corners either side
/// of it on the face: the band's vertex shader widens the face on the screen
/// by pushing a corner out along the mitre of its two edges, and the two
/// edges are only known from the neighbours.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct OutlineVertex {
    pub position: [f32; 3],
    pub prev: [f32; 3],
    pub next: [f32; 3],
    /// What this corner is to the band: `INSIDE` for a corner of the face's
    /// own surface, which only the mask draws; `RIM_INNER` for the same corner
    /// as the inner edge of the rim, left where it is; `RIM_OUTER` for it as
    /// the outer edge, pushed out.
    pub role: f32,
}

/// A corner of the face's own surface: the mask's, folded away by the band.
pub const INSIDE: f32 = -1.0;
/// The rim's inner corner, on the face's edge.
pub const RIM_INNER: f32 = 0.0;
/// The rim's outer corner, pushed out by the line's width.
pub const RIM_OUTER: f32 = 1.0;

impl OutlineVertex {
    pub const ATTRS: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x3,
        2 => Float32x3,
        3 => Float32,
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<OutlineVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRS,
        }
    }
}

/// Appends one face, its four corners in order round it (either way round:
/// both draws cull nothing, and the band's shader reads which way the face
/// turns on the screen off the corners themselves).
///
/// **The face's surface and a rim round it, as two sets of triangles.** The
/// mask draws the surface; the band draws the rim alone -- a ring from the
/// face's edge out to the line's width, four quads between the corners as
/// they are and the corners pushed out. It was the face widened whole, and
/// then a face the eye could not see drew itself: the front of a block sunk
/// in the floor, its top strip within the band's pull of the grass in front
/// of it, came through as a line three times the width along the block's
/// near edge (`outline_repro`, the floor shot). A ring has nothing inside it
/// to come through.
///
/// The mask draws the rim's triangles too, and they are nothing to it: in
/// `vs_outline_mask` a rim corner is not pushed, so each rim quad has no
/// area. The band folds the surface's triangles away the same way.
pub fn push_face(corners: [[f32; 3]; 4], vertices: &mut Vec<OutlineVertex>, indices: &mut Vec<u32>) {
    let base = vertices.len() as u32;
    for role in [INSIDE, RIM_INNER, RIM_OUTER] {
        for i in 0..4 {
            vertices.push(OutlineVertex { position: corners[i], prev: corners[(i + 3) % 4], next: corners[(i + 1) % 4], role });
        }
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    let (inner, outer) = (base + 4, base + 8);
    for i in 0..4 {
        let j = (i + 1) % 4;
        indices.extend_from_slice(&[inner + i, inner + j, outer + j, inner + i, outer + j, outer + i]);
    }
}

/// The stencil value the mask leaves where the target can be seen.
pub const SEEN: u32 = 1;

/// The mask and the band, from the terrain's module (`shader.wgsl`, where
/// `vs_outline_mask` and `vs_outline_band` are), for the main pass.
pub struct Pipelines {
    pub mask: wgpu::RenderPipeline,
    pub band: wgpu::RenderPipeline,
}

/// Whether the frame's depth buffer has a stencil to draw the outline with.
/// Only `PRIMITIVE_OPT_DEPTH16` takes it away -- a measuring switch, under
/// which the outline is simply not drawn.
pub fn has_stencil() -> bool {
    crate::engine::opt::depth_format().has_stencil_aspect()
}

pub fn pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    multisample: wgpu::MultisampleState,
) -> Pipelines {
    let stencil = has_stencil();
    let build = |label: &str, vertex: &str, write: wgpu::ColorWrites, face: wgpu::StencilFaceState, write_mask: u32| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(layout),
            vertex: wgpu::VertexState { module, entry_point: vertex, buffers: &[OutlineVertex::layout()] },
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: "fs_outline",
                targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::REPLACE), write_mask: write })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                // Both ways round: a face's own winding says nothing about
                // whether it is on the silhouette, and the cracks' quads this
                // is built from are not all wound outward.
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: crate::engine::opt::depth_format(),
                // Neither draw takes the depth slot: whatever is drawn after
                // -- the water over a target on a river bed -- tests against
                // the world, not against the outline.
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: if stencil {
                    wgpu::StencilState { front: face, back: face, read_mask: 0xff, write_mask }
                } else {
                    wgpu::StencilState::default()
                },
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample,
            multiview: None,
        })
    };
    let mark = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::Always,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Keep,
        pass_op: wgpu::StencilOperation::Replace,
    };
    let outside = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::NotEqual,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Keep,
        pass_op: wgpu::StencilOperation::Keep,
    };
    Pipelines {
        mask: build("outline mask pipeline", "vs_outline_mask", wgpu::ColorWrites::empty(), mark, 0xff),
        band: build("outline band pipeline", "vs_outline_band", wgpu::ColorWrites::ALL, outside, 0),
    }
}

/// Draws the outline into a pass whose depth attachment has a stencil
/// cleared to nought, after everything opaque the target can stand behind.
/// Binds groups 0 and 1 itself, so it depends on nothing the draw before it
/// left; returns how many draw calls it made.
pub fn draw<'p>(
    pass: &mut wgpu::RenderPass<'p>,
    pipelines: &'p Pipelines,
    mesh: &'p crate::engine::renderer::DynamicMesh,
    globals: &'p wgpu::BindGroup,
    atlas: &'p wgpu::BindGroup,
) -> u32 {
    if mesh.is_empty() || !has_stencil() {
        return 0;
    }
    pass.set_stencil_reference(SEEN);
    pass.set_bind_group(0, globals, &[]);
    pass.set_bind_group(1, atlas, &[]);
    pass.set_vertex_buffer(0, mesh.vertex_buffer().slice(..));
    pass.set_index_buffer(mesh.index_buffer().slice(..), wgpu::IndexFormat::Uint32);
    pass.set_pipeline(&pipelines.mask);
    pass.draw_indexed(0..mesh.index_count(), 0, 0..1);
    pass.set_pipeline(&pipelines.band);
    pass.draw_indexed(0..mesh.index_count(), 0, 0..1);
    2
}
