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
//! 2. **The band** (`vs_outline_band`, `fs_outline_band`): every pixel
//!    within `OUTLINE_PIXELS` of an edge of the target *on the screen* -- a
//!    strip along each edge, cut round to that distance (`push_face`) --
//!    drawn black wherever the stencil is still nought. Inside the target's
//!    visible pixels that is nowhere, so a slat over a post, a rung across a
//!    leg, a seam between two boards draws nothing: only the silhouette grown
//!    by the width is left, which bends round every corner in one turn.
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
//! ninety quads, twenty-eight corners and eighteen triangles each), the mask touching the target's pixels and the band those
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
//!
//! **Bad Engine's since step 8b-2d-ii**, moved whole from a game's
//! `engine/outline.rs`. The frame's depth format -- a switch of that game's
//! can drop the stencil -- arrives as a value (`depth`); the entry points
//! the two pipelines are built from are in the module handed in (that
//! game's terrain shader), and the faces come from the game's mining code.

use bytemuck::{Pod, Zeroable};

/// One corner of a face of the outlined thing, or one end of one of its
/// edges.
///
/// For the face's own surface (`role` `INSIDE`) only `position` is read. For
/// an edge (`EDGE`), `position` is this end, `prev` the other end, and
/// `next` says where round the edge this corner of its strip stands:
/// `next[1]` is -1, 0 or 1 across it (0 on the edge itself), and every
/// corner of the strip stands the line's width past this end along it.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct OutlineVertex {
    pub position: [f32; 3],
    pub prev: [f32; 3],
    pub next: [f32; 3],
    pub role: f32,
}

/// A corner of the face's own surface: the mask's, folded away by the band.
pub const INSIDE: f32 = -1.0;
/// An end of an edge, for the band's strip along it.
pub const EDGE: f32 = 1.0;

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
/// neither draw culls).
///
/// **The face's surface for the mask, and a strip along each of its four
/// edges for the band**, each strip the line's width either side of the edge
/// and that much past both its ends -- and cut round in `fs_outline_band`
/// to the pixels within the width of the edge. So the band is every pixel
/// within the line's width of an edge of the target, and once the mask has
/// taken the target's own pixels out of it, what is left is the silhouette
/// grown by the width: a round bend at every corner and nothing past it.
///
/// It was a rim round each face, its outer corners pushed out along the
/// mitre of the face's own two edges. Where two faces meet at a corner of
/// the silhouette -- a cube's top and its side, a chair's rail and its post
/// -- each rim's mitre ran on past the corner along its own face, and the
/// two crossed: "концы будто перекрещиваются", an X or a tick at every
/// corner, longest on the faces seen most nearly edge on (up to three widths).
/// A mitre is right for one polygon; the silhouette's corners are made of
/// two, and only a distance cut can bend round a corner it does not know of.
///
/// The strip is in two halves, the edge's own line between them, so the
/// band's pull toward the eye can be small on the edge and grow outward (see
/// `vs_outline_band`). The mask draws the edge triangles too, and they are
/// nothing to it: in `vs_outline_mask` both ends of a strip are on the edge,
/// so it has no area. The band folds the surface's triangles away the same
/// way.
pub fn push_face(corners: [[f32; 3]; 4], vertices: &mut Vec<OutlineVertex>, indices: &mut Vec<u32>) {
    let base = vertices.len() as u32;
    for &corner in &corners {
        vertices.push(OutlineVertex { position: corner, prev: corner, next: [0.0; 3], role: INSIDE });
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        let at = vertices.len() as u32;
        // a on the edge, a to one side, a to the other; then b the same.
        for (here, there) in [(a, b), (b, a)] {
            for across in [0.0, 1.0, -1.0] {
                vertices.push(OutlineVertex { position: here, prev: there, next: [1.0, across, 0.0], role: EDGE });
            }
        }
        let (a0, a1, a2, b0, b1, b2) = (at, at + 1, at + 2, at + 3, at + 4, at + 5);
        indices.extend_from_slice(&[a0, b0, b1, a0, b1, a1, a0, a2, b2, a0, b2, b0]);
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

/// Whether a depth buffer of `depth` has a stencil to draw the outline with.
/// A game's frame format can take it away (a 16-bit depth, as a measuring
/// switch), and then the outline is simply not drawn.
pub fn has_stencil(depth: wgpu::TextureFormat) -> bool {
    depth.has_stencil_aspect()
}

pub fn pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    multisample: wgpu::MultisampleState,
    depth: wgpu::TextureFormat,
) -> Pipelines {
    let stencil = has_stencil(depth);
    let build = |label: &str, (vertex, fragment): (&str, &str), write: wgpu::ColorWrites, face: wgpu::StencilFaceState, write_mask: u32| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(layout),
            vertex: wgpu::VertexState { module, entry_point: vertex, buffers: &[OutlineVertex::layout()] },
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: fragment,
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
                format: depth,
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
        mask: build("outline mask pipeline", ("vs_outline_mask", "fs_outline"), wgpu::ColorWrites::empty(), mark, 0xff),
        band: build("outline band pipeline", ("vs_outline_band", "fs_outline_band"), wgpu::ColorWrites::ALL, outside, 0),
    }
}

/// Draws the outline into a pass whose depth attachment has a stencil
/// cleared to nought, after everything opaque the target can stand behind.
/// Binds groups 0 and 1 itself, so it depends on nothing the draw before it
/// left; returns how many draw calls it made.
pub fn draw<'p>(
    pass: &mut wgpu::RenderPass<'p>,
    pipelines: &'p Pipelines,
    mesh: &'p crate::dynamic_mesh::DynamicMesh,
    globals: &'p wgpu::BindGroup,
    atlas: &'p wgpu::BindGroup,
    depth: wgpu::TextureFormat,
) -> u32 {
    if mesh.is_empty() || !has_stencil(depth) {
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
