//! **The renderer's vertex formats that are not the terrain's**: a figure
//! (and the lines drawn with it), the first-person view model, and the
//! screen's overlay.
//!
//! Plan coupling **i**. These used to live beside the code that fills
//! them -- the figure's in the game's network module, the hand's in its
//! logic, the overlay's at the bottom of the renderer -- and the renderer
//! imported the first two *upward*, out of the game's own layers: the
//! only references in the drawing layer that went the wrong way. A
//! renderer cannot be lifted out of a game while it names the game's
//! `net` and `logic` to learn the shape of what it draws.
//!
//! Three ways were weighed:
//!
//! * **Leave each format beside its builder** and give the renderer a
//!   trait to ask for the stride and the attributes. The renderer builds
//!   a pipeline once, from a layout that is a constant; a trait object for
//!   a constant is indirection with nothing behind it, and the shader the
//!   layout has to match would still be the renderer's.
//! * **Make the renderer generic over its vertex types.** Every pipeline
//!   in it, and `GraphicsState` itself, would carry three type parameters
//!   for formats that never vary within one game.
//! * **Move the formats here, with the constants their shaders test for**
//!   -- chosen. A vertex format is half of a contract whose other half is
//!   a shader's inputs, and the shader is the renderer's; the format goes
//!   where its other half is. The builders stay in the game and fill these
//!   structs as they did, through re-exports at the paths they always used.
//!
//! What stays out of here: the meaning a game gives the bits it packs
//! above the light word (the figure's skin layer, `SKIN_BITS`), the
//! geometry itself, and the terrain's vertex, which is the mesher's
//! (plan step 9a).

use bytemuck::{Pod, Zeroable};

/// One corner of a figure -- a person, an animal -- or of the lines and
/// cracks drawn on a block, which ride the same pipeline.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct ActorVertex {
    pub position: [f32; 3],
    pub color: [f32; 3],
    /// Face normal, so actors can be lit by the same sun as the terrain
    /// instead of being flat-shaded slabs.
    pub normal: [f32; 3],
    /// Where on the player skin this corner reads, or [`ACTOR_UNTEXTURED`].
    ///
    /// **Two kinds of geometry ride this pipeline**: a player, who wears
    /// a picture, and the block outline and its cracks, which are lit
    /// lines with no picture anywhere (see `logic::mining`). Rather than
    /// a second pipeline for sixty triangles, a coordinate outside the
    /// sheet means "no texture, use the colour" -- the branch is on a
    /// value that is uniform across any one draw's worth of triangles
    /// and costs nothing measurable.
    pub uv: [f32; 2],
    /// The light where this figure stands, as the terrain's light word
    /// (`mesh::pack_light`): sky and block light at the player's chest.
    ///
    /// **It was not here, and a player was lit as though standing in the
    /// open** -- `actor.wgsl` said so in as many words and added a quarter
    /// of full brightness so nobody went black in a cave. A figure is lit by
    /// the ground's own `shade_lit` now (`vs_actor` in shader.wgsl), and that
    /// needs what the ground has: a mine has no sky and a camp has a fire,
    /// and without this somebody standing in either glowed like noon.
    pub light: u32,
}

/// The texture coordinate that means "this triangle has no picture".
///
/// Negative rather than, say, a fourth component or a flag byte: the
/// sampler's coordinates are a fraction of the sheet and can never be
/// negative honestly, so there is no value this can collide with.
pub const ACTOR_UNTEXTURED: [f32; 2] = [-1.0, -1.0];

/// The light word of something standing under open sky with no fire near:
/// `pack_light(15, 0, 3, 0)`, written out because a `const` cannot call it.
///
/// What a figure's vertices carry until `build_actor_mesh_into` says where
/// the figure is, and what the block outline carries for good -- the outline
/// is not lit by it (see `outline_colour` in shader.wgsl). The game's test
/// holds it to the light word's packing, which is the mesher's.
pub const OPEN_AIR: u32 = 15 | (3 << 8);

impl ActorVertex {
    /// One corner of something that carries no picture: an outline, a
    /// crack, anything `logic::mining` draws.
    pub fn flat(position: [f32; 3], color: [f32; 3], normal: [f32; 3]) -> Self {
        ActorVertex {
            position,
            color,
            normal,
            uv: ACTOR_UNTEXTURED,
            light: OPEN_AIR,
        }
    }

    pub const ATTRS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x3,
        2 => Float32x3,
        3 => Float32x2,
        4 => Uint32,
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<ActorVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRS,
        }
    }
}

/// One vertex of the view model.
///
/// Its own format, and the reason is the arm. Everything else the game
/// draws is either textured (terrain, items) or flat-coloured (remote
/// players), and the two live in different pipelines; the hand is both
/// at once -- a bare forearm in skin colour holding a textured tool --
/// and splitting it into two draws to avoid one `vec4` per vertex would
/// be two pipelines and two buffers for sixty quads.
///
/// `position` is in view space: the eye at the origin, x right, y up,
/// -z forward, and the renderer gives it a projection of its own
/// (`vs_held` in the game's shader.wgsl).
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct HandVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    /// Texture layer in the top half, the terrain's light word in the
    /// bottom -- the same arrangement `ItemVertex` uses, so the shader
    /// unpacks it the same way. A layer of [`HELD_UNTEXTURED`] means the
    /// vertex is drawn in its own colour and samples nothing.
    pub packed: u32,
    pub tint: [f32; 4],
}

impl HandVertex {
    pub const ATTRS: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x2,
        2 => Uint32,
        3 => Float32x4,
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<HandVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRS,
        }
    }
}

/// Layer value meaning "no texture, use the vertex colour". Must match
/// `HELD_UNTEXTURED` in shader.wgsl.
///
/// A sentinel rather than a flag of its own, for the same reason the
/// hotbar has one: the layer field is sixteen bits and the atlas will
/// never have sixty-five thousand pictures in it.
pub const HELD_UNTEXTURED: u32 = 0xFFFF;

// A layer the atlas could really hold would draw a held tool's picture on
// the bare arm. `MAX_LAYERS` is what a terrain vertex can name; the
// sentinel has to stay above it whatever either becomes.
const _: () = assert!(HELD_UNTEXTURED > crate::atlas::MAX_LAYERS);

/// One vertex of an item model: a picture given thickness, held or lying
/// in the world.
///
/// Its own format rather than the terrain's, because the terrain vertex
/// counts its texture coordinate in whole cells -- block faces are mapped
/// corner to corner. A sprite quad covers some arbitrary rectangle of its
/// texture and needs the real numbers.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct ItemVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    /// Texture layer in the top half, the light word in the bottom --
    /// the same light word the terrain uses, so `shade` in the shader
    /// needs no second version.
    pub packed: u32,
}

impl ItemVertex {
    pub const ATTRS: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x2,
        2 => Uint32,
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<ItemVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRS,
        }
    }
}

/// The overlay's shader: flat colours over the finished frame, drawn with
/// no depth test. Its `Globals` is a copy of the terrain's block, of which
/// it reads one number (the aspect, in `fog_params.w`); see the file.
pub const OVERLAY_WGSL: &str = include_str!("overlay.wgsl");

/// The overlay's vertex as the card reads it: `overlay.wgsl`'s two inputs.
pub const OVERLAY_ATTRS: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4];

/// Screen-space overlay geometry: the crosshair, and the loading bar
/// shown while the world under the player streams in. In normalised
/// device coordinates authored as if the viewport were square --
/// `overlay.wgsl` divides x by the aspect.
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct OverlayVertex {
    pub position: [f32; 2],
    pub color: [f32; 4],
}

/// **The terrain's vertex as the card reads it**: twenty bytes -- the
/// position inside its chunk (three `f32`s), one packed word (light,
/// occlusion, face, layer, tint) and one texture word (cells, flags, the
/// layer's top bits). Since step 8b-2c the engine knows this *layout*, which
/// is what a pipeline over the terrain needs (the shadow's casters, the
/// mirror, the passes); what the bits inside the two words mean is the
/// mesher's, a game's until plan step 9a, and the game's struct is held to
/// this stride by a compile-time assert.
///
/// Rejected: moving the struct itself now. Its thirty-odd methods pack the
/// game's bits (`with_fine_uv`, `liquid`, `swaying`...), and a type's
/// methods have to live in its crate -- the struct would drag the whole
/// bit layout across a step early, or every caller would import a trait.
pub const TERRAIN_STRIDE: u64 = 20;

/// The terrain vertex's three attributes. Location 2 is the per-draw chunk
/// offset and belongs to the instance buffer ([`TERRAIN_INSTANCE_ATTRS`]),
/// which is why the texture word is location 3 rather than filling the
/// gap: renumbering would have meant editing every shader that reads the
/// instance attribute for no gain.
pub const TERRAIN_ATTRS: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![
    0 => Float32x3,
    1 => Uint32,
    3 => Uint32,
];

/// Where the chunk a terrain vertex belongs to actually is, as one value
/// per draw rather than one per vertex.
///
/// **This is what makes a vertex position a small number.** A vertex
/// used to carry its absolute place in the world, and an `f32` a
/// million blocks from the origin has about six centimetres between
/// one representable value and the next -- so out where players
/// actually go the mesh itself was quantised, block faces no longer
/// met, and the whole world shimmered as the camera moved. Now a
/// vertex says where it is *inside its chunk*, which is a number
/// between -1 and 17, and this says where the chunk is relative to
/// the camera. Both stay small, and small is exact.
///
/// An instance attribute rather than a uniform because the terrain
/// is already one `draw_indexed` per chunk out of shared buffers:
/// the draw call selects the instance, so the offset costs one
/// buffer bind for the whole world and no extra state per chunk.
pub const TERRAIN_INSTANCE_ATTRS: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![2 => Float32x4];

/// The terrain vertex buffer's layout.
pub fn terrain_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: TERRAIN_STRIDE,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &TERRAIN_ATTRS,
    }
}

/// The per-draw chunk offset's layout: one `vec4<f32>` an instance.
pub fn terrain_instance_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<[f32; 4]>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &TERRAIN_INSTANCE_ATTRS,
    }
}

#[cfg(test)]
#[path = "vertex_tests.rs"]
mod tests;
