//! **Prints in the ground, drawn**: one quad a print, lying on the surface
//! it was pressed into, multiplying the ground already drawn there.
//!
//! The prints themselves are the server's (`primitive_shared::tracks`) and
//! are held and aged by `logic::tracks`; this is the geometry and the
//! pipeline that put them on the screen.
//!
//! ## Why a multiply, and not a picture of a footprint
//!
//! A print has no colour of its own. It is the snow pressed down, or the
//! sand, or the mud, and it is lit by whatever lights the ground round it --
//! the sun, the player's own shadow across it, a fire at night, the fog
//! forty blocks out. **Three ways to get that were weighed:**
//!
//! * *A picture of a print, lit as a face.* It would need a picture per
//!   ground -- a print in snow, in sand, in mud -- and would be lit by its
//!   own copy of the ground's lighting, which drifts from the original the
//!   first time somebody changes one and not the other.
//! * *Writing prints into the chunk's mesh.* Lit exactly as the ground,
//!   because it would be the ground -- and every footfall a mesh rebuild of
//!   a whole chunk, which is the one thing the frame budget cannot afford
//!   five times a second for every animal on a snowfield.
//! * **A quad that multiplies what is under it** -- chosen. The crack on a
//!   block being mined already works this way (`fs_crack`): the pipeline
//!   blends `dst * src`, so whatever the ground's own pass put in the pixel
//!   -- its texture, its light, its shadow, its fog -- is what is darkened
//!   or lightened. A print in sand is sand-coloured because it is the sand.
//!   The blend is doubled (`dst * src + src * dst`), so a shader output of
//!   one half leaves the ground as it was and the packed floor of a print
//!   can be *lighter* than the snow round it, which a plain multiply cannot.
//!
//! ## The relief
//!
//! A multiply alone is a stain. What makes it a hollow is the light: the
//! wall of a print that faces the sun is lit and the one away from it is in
//! shade. So the shader reads a **normal map** for each shape and works out
//! how much more or less of the sun its tilted texel gets than the flat
//! ground does, and multiplies by that as well -- only where the sun
//! reaches, so in a shadow (the player's own, across the trail) the prints
//! keep their shade and lose their relief, as real ones do. See `fs_track`.
//!
//! ## No new texture
//!
//! The shades and the normal maps are layers of the block atlas
//! (`texture::EXTRA_TRACKS`), read through the same binding every terrain
//! pipeline reads, and the shader is the terrain's own module -- so on a
//! phone whose atlas is split across arrays (`texture::AtlasSplit`), the
//! prints' fetches are rewritten with every other fetch and they cost no
//! texture unit. GLES promises sixteen and the terrain already holds twelve.

use bytemuck::{Pod, Zeroable};
use primitive_shared::lighting::LightMap;
use primitive_shared::tracks::{print_height, strength, takes_prints, Print};
use primitive_shared::types::BlockId;

use crate::engine::texture::FaceLayers;

/// One corner of a print's quad.
///
/// Its own format rather than the terrain's `Vertex`, whose every bit is
/// spoken for: a print wants the two directions its picture runs across the
/// ground (to turn its normal map with it), two layers, and how plain it
/// still is -- none of which a chunk's vertex has room for, and five hundred
/// quads of forty bytes is eighty kilobytes, which is nothing.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable, PartialEq)]
pub struct TrackVertex {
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
    /// plain the print still is (`tracks::strength`, 0..255) above them.
    pub look: u32,
}

impl TrackVertex {
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRIBUTES: [wgpu::VertexAttribute; 5] =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x4, 3 => Uint32, 4 => Uint32];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<TrackVertex>() as wgpu::BufferAddress,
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
        vertex: wgpu::VertexState { module, entry_point: vertex_entry, buffers: &[TrackVertex::layout()] },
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

/// **Every drawn print's quad**, into `vertices` and `indices`, about the
/// render origin `origin` (a whole block).
///
/// Each is checked against the client's own world before it is laid: a
/// print whose ground has since been dug, built on or flooded is not drawn,
/// and one whose snow has drifted a layer deeper lies on the new top
/// (`tracks::print_height`). `block_at` is `None` for an unloaded chunk,
/// which draws nothing there.
#[allow(clippy::too_many_arguments)]
pub fn build_into(
    drawn: &[(Print, f32)],
    origin: glam::Vec3,
    block_at: impl Fn(i32, i32, i32) -> Option<BlockId>,
    light: &LightMap,
    layers: &FaceLayers,
    wrap: primitive_shared::wrap::Wrap,
    vertices: &mut Vec<TrackVertex>,
    indices: &mut Vec<u32>,
) {
    use primitive_shared::types::{is_covering_flat, is_liquid, is_opaque};
    vertices.clear();
    indices.clear();
    for &(print, age) in drawn {
        let Some(shape) = print.shape() else {
            continue;
        };
        let Some(block) = block_at(print.x, print.y, print.z) else {
            continue;
        };
        if !takes_prints(block) {
            continue;
        }
        let covering = is_covering_flat(block);
        let lit_cell = if covering { print.y } else { print.y + 1 };
        if !covering {
            match block_at(print.x, print.y + 1, print.z) {
                Some(above) if !is_opaque(above) && !is_liquid(above) => {}
                _ => continue,
            }
        }
        let plain = strength(age);
        if plain <= 0.0 {
            continue;
        }
        let (shade, normal) = layers.track(shape);
        let sky = u32::from(light.sky(print.x, lit_cell, print.z).min(15));
        let lamp = u32::from(light.block(print.x, lit_cell, print.z).min(15));
        // How deep the ground lets the print go, against the deepest the
        // shader unpacks (`TRACK_DEEPEST`), in the byte over the plainness.
        let deep = (primitive_shared::tracks::print_depth(block) / primitive_shared::tracks::DEEPEST_PRINT * 255.0)
            .round()
            .clamp(0.0, 255.0) as u32;
        let look = sky | (lamp << 4) | (((plain * 255.0).round() as u32).min(255) << 8) | (deep << 16);
        let top = print_height(print.y, block);
        let f = print.forward();
        let left = (f.1, -f.0);
        // The picture is a left foot, toe at the top: `u` runs from the
        // foot's left edge to its right, `v` from the toe back to the heel.
        // A right foot's `u` runs from its right edge, which mirrors it.
        let axis_u = if print.is_left() { (-left.0, -left.1) } else { left };
        let axis_v = (-f.0, -f.1);
        let side = print.side();
        let (cx, cz) = on_its_ground(print, top, side, axis_u, axis_v, &block_at);
        let cx = wrap.near(cx, primitive_shared::wrap::Row::of(cz), f64::from(origin.x));
        let centre = [
            (cx - f64::from(origin.x)) as f32,
            top - origin.y,
            (cz - f64::from(origin.z)) as f32,
        ];
        let base = vertices.len() as u32;
        for (u, v) in [(0.0f32, 0.0f32), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let (a, b) = ((u - 0.5) * side, (v - 0.5) * side);
            vertices.push(TrackVertex {
                position: [centre[0] + axis_u.0 * a + axis_v.0 * b, centre[1], centre[2] + axis_u.1 * a + axis_v.1 * b],
                uv: [u, v],
                axes: [axis_u.0, axis_u.1, axis_v.0, axis_v.1],
                layers: shade | (normal << 16),
                look,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// **Where a print is drawn so that all of it lies on ground**: its centre,
/// moved in from any side of its cell past which the ground does not go on
/// at the print's height.
///
/// "След на краю блока может висеть в воздухе." A print is a square laid
/// round the point the foot came down on, and a foot that came down at the
/// lip of a drop -- the edge of a dune, the top of a snowbank -- drew half
/// its square out over the air beside the cell, a dark shape hanging in
/// nothing. The foot stood on the ground, so its print belongs on it: drawn
/// a few hundredths inward, which nobody following a trail can see, where
/// the overhang was the first thing the eye found.
///
/// A side whose neighbour takes prints at the same height (the dune going
/// on) or is a whole top there (sand against a stone floor) lets the print
/// run across, so prints on open ground are where they fell.
///
/// Rejected: *cutting the square at the cell's edge*. A print cut straight
/// across is a heel with a ruler line through it, and a quad cut is no
/// longer a quad in this buffer.
fn on_its_ground(
    print: Print,
    top: f32,
    side: f32,
    axis_u: (f32, f32),
    axis_v: (f32, f32),
    block_at: impl Fn(i32, i32, i32) -> Option<BlockId>,
) -> (f64, f64) {
    const LEVEL: f32 = 1.0 / 16.0;
    let goes_on = |dx: i32, dz: i32| {
        block_at(print.x + dx, print.y, print.z + dz).is_some_and(|beside| {
            (takes_prints(beside) && (print_height(print.y, beside) - top).abs() < LEVEL)
                || (primitive_shared::types::has_full_top(beside) && (print.y as f32 + 1.0 - top).abs() < LEVEL)
        })
    };
    // How far the turned square reaches from its centre along each axis.
    let reach_x = f64::from(side * 0.5 * (axis_u.0.abs() + axis_v.0.abs()));
    let reach_z = f64::from(side * 0.5 * (axis_u.1.abs() + axis_v.1.abs()));
    let (mut cx, mut cz) = print.centre();
    let (x0, z0) = (f64::from(print.x), f64::from(print.z));
    if !goes_on(-1, 0) {
        cx = cx.max(x0 + reach_x);
    }
    if !goes_on(1, 0) {
        cx = cx.min(x0 + 1.0 - reach_x);
    }
    if !goes_on(0, -1) {
        cz = cz.max(z0 + reach_z);
    }
    if !goes_on(0, 1) {
        cz = cz.min(z0 + 1.0 - reach_z);
    }
    (cx, cz)
}

#[cfg(test)]
#[path = "tracks_tests.rs"]
mod tests;
