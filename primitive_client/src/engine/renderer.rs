//! wgpu renderer.
//!
//! Three pipelines share one `Globals` uniform buffer:
//! - **chunk**: textured terrain with baked light + AO + fog;
//! - **actor**: other players -- a table of boxes wearing one skin (see
//!   `logic::player_model` and `player_skin` below) -- plus the block
//!   outline, which is flat-coloured. Both lit by the same sun and
//!   fogged by the same curve;
//! - **overlay**: screen-space crosshair, depth test off.
//!
//! Sharing the uniform is deliberate. When the sun and fog live in one
//! buffer updated once per frame, it's structurally impossible for the
//! terrain and the players to disagree about what time of day it is --
//! the class of bug where one thing gets fogged and another doesn't
//! simply can't be expressed.

use std::collections::HashMap;
use std::path::Path;

use bytemuck::Pod;
use glam::Vec3;

use primitive_shared::types::ChunkPos;

use crate::engine::camera::Camera;
use crate::engine::gpu_timing::GpuTiming;
use crate::engine::frustum::Frustum;
use crate::engine::shadow::Target;
use crate::ui::hotbar::{HotbarVertex, MAX_HOTBAR_VERTICES};
use crate::engine::mesh::Vertex;
use crate::engine::texture::TextureManager;

/// Geometry that is rewritten every frame into buffers that persist.
///
/// See `GraphicsState::write_dynamic_mesh` for why this exists rather
/// than a fresh `GpuMesh` per frame.
pub struct DynamicMesh {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    /// Bytes the buffers can hold, which is at least what they were last
    /// asked to hold.
    vertex_capacity: usize,
    index_capacity: usize,
    index_count: u32,
}

impl DynamicMesh {
    /// Nothing to draw this frame.
    pub fn is_empty(&self) -> bool {
        self.index_count == 0
    }

    pub(crate) fn vertex_buffer(&self) -> &wgpu::Buffer {
        &self.vertex_buffer
    }

    pub(crate) fn index_buffer(&self) -> &wgpu::Buffer {
        &self.index_buffer
    }

    pub(crate) fn index_count(&self) -> u32 {
        self.index_count
    }
}

/// One chunk's geometry, as a pair of ranges inside the shared arena.
///
/// It owns no buffers. Freeing it means handing its two blocks back to
/// the arena, which is why the map of these lives in `GraphicsState`
/// rather than in the frame loop: a `GpuMesh` that is merely dropped
/// leaks its space, and the way to make that unwriteable is to give the
/// only code that can drop one the arena to return it to.
pub struct GpuMesh {
    vertex_block: crate::engine::arena::Block,
    index_block: crate::engine::arena::Block,
    pub num_indices: u32,
    /// Where the four ranges end, relative to the start of this chunk's
    /// indices: solid, then leaves, then sprites, then blended. See
    /// `mesh::MeshBuffers` for why they are split, and `render` for what
    /// the renderer does to leaves that it must not do to sprites.
    pub solid_indices: u32,
    pub leaf_end: u32,
    pub sprite_end: u32,
    /// Where the bare crowns' planes start inside the leaf range: what a
    /// chunk of solid leaves still sends to the cut-out pass
    /// (`mesh::MeshBuffers::twig_from`).
    pub twig_from: u32,
    /// Whether the leaves go out with the solid pass rather than the
    /// cut-out one: `mesh::MeshBuffers::leaves_solid`, carried as built.
    pub leaves_solid: bool,
    /// Whether the chunk is drawn again for the shine:
    /// `mesh::MeshBuffers::shines`, carried as built.
    pub shines: bool,
    /// The seven groups inside the solid range, by the direction they
    /// look -- `mesh::MeshBuffers::solid_groups`, so that
    /// `solid_ranges_facing` can leave out the ones the camera is
    /// behind.
    pub solid_groups: [u32; 7],
    /// The slab the two vertical groups actually occupy -- see
    /// `mesh::MeshBuffers::up_faces_from`. Without it the y test in
    /// `solid_ranges_facing` is made against the whole sixty-four-block
    /// column of the world and never fires.
    pub up_faces_from: f32,
    pub down_faces_to: f32,
    /// The chunk's highest vertex -- `mesh::MeshBuffers::top`, so the
    /// shadow pass can tell a chunk that might cast into the player's
    /// surroundings from one whose column merely passes through the
    /// sun's line of sight.
    pub top: f32,
}

/// A chunk in the frame's draw list: its squared distance from the eye,
/// its offset from the frame's origin, its mesh, and the run of each
/// direction group its visible sections leave (`None`: all of it).
type DrawEntry<'a> = (f32, [f32; 4], &'a GpuMesh, Option<[(u32, u32); 6]>);

/// One column's sections as the renderer keeps them: the mesh's index of
/// them, what the last walk made of it, and -- worked out once a walk
/// rather than once a frame -- the run of each direction group that
/// leaves and the lowest height any of it stands at.
struct ColumnSections {
    index: Box<crate::engine::sections::SectionIndex>,
    shown: crate::engine::sections::Shown,
    window: [(u32, u32); 6],
    low: f32,
}

impl ColumnSections {
    fn new(index: &crate::engine::sections::SectionIndex) -> Self {
        Self { index: Box::new(index.clone()), shown: crate::engine::sections::Shown::Whole, window: [(0, 0); 6], low: 0.0 }
    }

    fn show(&mut self, shown: crate::engine::sections::Shown) {
        self.shown = shown;
        if let crate::engine::sections::Shown::Sections(lo, hi) = shown {
            self.window = self.index.window(lo, hi);
            // The lowest foot any group reaches down to: a wall sorted by
            // its foot still stands that low.
            let lowest = self.index.reach.iter().map(|reach| reach[lo as usize]).min().unwrap_or(lo);
            self.low = (lowest as usize * primitive_shared::packed::SECTION_HEIGHT) as f32;
        }
    }
}

impl GpuMesh {
    /// The chunk's index range inside the shared buffer, for one pass.
    #[inline]
    fn indices(&self, from: u32, to: u32) -> std::ops::Range<u32> {
        let base = self.index_block.start as u32;
        (base + from)..(base + to)
    }

    /// What `draw_indexed` should add to every index it reads.
    #[inline]
    fn base_vertex(&self) -> i32 {
        self.vertex_block.start as i32
    }
}

/// Everything the shaders need that changes per frame. Grouped into one
/// struct so `main.rs` computes it in one place and the renderer stays
/// free of game logic.
#[derive(Debug, Clone, Copy)]
pub struct FrameParams {
    pub sun_direction: Vec3,
    pub sun_intensity: f32,
    /// What colour the direct light is, and what colour the sky fills
    /// the shadows with. Both at luminance one -- see `Sky::sun_color`.
    ///
    /// **Separate from `sun_intensity` on purpose.** How bright the
    /// light is and what colour it is are two different facts about a
    /// time of day, and folding them together is how a sunset ends up
    /// being merely a dark noon.
    pub sun_color: Vec3,
    pub fill_color: Vec3,
    /// The sunset on the horizon toward the sun, and the light scattered
    /// round the sun, as `engine::fog::Fog` carries them -- zero at the
    /// Simple lighting step, under water and under ground. Read by the
    /// terrain and the sky alike, because the two have to agree on what
    /// colour the edge of the world is in every direction.
    pub horizon_glow: glam::Vec4,
    pub sun_haze: glam::Vec4,
    /// Also the clear colour. Terrain fades into exactly what is already
    /// behind it, which is what makes the render-distance edge dissolve
    /// instead of showing as a wall.
    pub fog_color: Vec3,
    pub fog_start: f32,
    pub fog_end: f32,
    /// How far the world is actually drawn, in blocks.
    ///
    /// **Not the same number as `fog_end`, and the difference is a bug
    /// that was visible.** Everything that thins out with distance --
    /// which leaves are drawn as cutouts, how far the grass reaches --
    /// used to be measured against the fog, on the reasonable ground
    /// that nothing past the fog can be seen anyway. Then the fog is
    /// switched off (F), the terrain draws to the edge of what is
    /// loaded, and the grass and the leaf detail still stop where the
    /// fog used to end: a ring of bare, solid-canopied ground around
    /// the player with a full world beyond it.
    ///
    /// So the fog is what fades, and this is what is *there*.
    pub view_distance: f32,
    pub ambient: f32,
    /// How strongly the thing in the player's own hand lights the world,
    /// **in light levels**, or zero when nothing in it is alight.
    ///
    /// The same units the chunk light map is baked in, and deliberately
    /// so: the shader takes one level off it per block of distance,
    /// which is the rule the map itself floods by, so a torch carried
    /// past a wall lights it exactly as a torch set in that wall would.
    ///
    /// A torch, and for now only a torch. It is a *frame* parameter
    /// rather than anything to do with the chunk light map, because a
    /// carried light has no cell to live in -- see the note beside the
    /// term that reads it in `shader.wgsl`.
    pub carried_light: f32,
    /// **Draw the whole world flat black on white, and nothing else.**
    ///
    /// A hunting mode for the one fault a picture is the only way to
    /// find: a pixel the terrain fails to cover. Three instruments
    /// looked for it before this one and all three drowned -- an
    /// offscreen repro counted the sky, a sweep counted gaps in a leaf
    /// canopy, and a magenta backdrop counted both. The trouble is that
    /// every one of them was answering "what is not terrain", and most
    /// of what is not terrain is *supposed* not to be.
    ///
    /// So this asks the other question. Every terrain fragment comes out
    /// pure black whatever its texture, alpha cut-out is switched off so
    /// a leaf block is a solid silhouette, water is opaque, and the sky,
    /// the hand, the particles and the interface are not drawn at all.
    /// The frame is cleared to white. A white pixel is then a hole and
    /// there is nothing else it can be -- and it is the *game's* own
    /// pipeline saying so, not a test harness that had to be told what
    /// the game does.
    pub speck_hunt: bool,
    pub block_light_boost: f32,
    pub ao_strength: f32,
    pub fog_enabled: bool,
    /// How far a chunk may be before none of it can change a pixel, or
    /// `None` where there is no such distance. Worked out by
    /// `engine::fog`, which owns the reasoning; the renderer only culls
    /// against it.
    pub fog_cull_distance: Option<f32>,
    pub underwater: bool,
    /// How far out tufts of grass and loose stones are drawn, as a
    /// fraction of the fog distance. See
    /// `settings::ClientSettings::detail_distance`.
    pub detail_distance: f32,
    /// Where the world clock stands, 0 = midnight. The sky pass places
    /// the sun, the moon and the stars from it, and drifts the cloud.
    pub time_of_day: f32,
    /// How much of the sky the cloud layer covers when the weather is
    /// doing nothing, 0..1. The player's setting; see `overcast` for
    /// what the weather does to it.
    pub cloudiness: f32,
    /// How thoroughly the weather has covered the sky, 0..1.
    ///
    /// Separate from `cloudiness` rather than folded into it, because
    /// they are different questions and the shader wants both: a
    /// player's cloud setting says how much cloud a *fair* sky has, and
    /// this says how far a front has come in. The deck spreads with the
    /// second and goes grey with it -- and a player who turned clouds
    /// off in the settings still gets a storm, because a sky with no
    /// cloud in it while rain falls out of it is worse than either.
    pub overcast: f32,
    /// How badly hurt the player is: 0 while they are fine, 1 when they
    /// are about to die. Drives the vignette, and nothing else.
    ///
    /// A *derived* number rather than the health itself, because the
    /// renderer has no business knowing what a hit point is -- and
    /// because where the darkness starts is a design decision that
    /// belongs next to the health bar, not next to the swapchain.
    pub hurt: f32,
    /// The point the whole frame is drawn around, in world coordinates.
    ///
    /// **Everything on the GPU is measured from here**, and here is
    /// always within a few dozen blocks of the camera -- see
    /// `mesh::Vertex::instance_layout` for what that buys and what it
    /// cost not to have. A whole number of blocks, and it changes only
    /// when the player has walked far enough from it, so the dynamic
    /// meshes built against it stay valid between rebuilds.
    pub render_origin: Vec3,
    /// Seconds since the client started, and the *only* thing the cloud
    /// layer drifts on.
    ///
    /// It used to drift on `time_of_day`, which is a number that wraps:
    /// every midnight the whole sky jumped back to the pattern it had at
    /// the previous one. A clock that only ever counts up cannot do that
    /// -- and because clouds are the one part of the sky nobody expects
    /// to be synchronised between players, it costs nothing to have it
    /// be a local one.
    pub elapsed_seconds: f32,
    /// How far the wind has carried the cloud deck, in the layer's own
    /// sampling units. See `Sky::cloud_drift`: the deck used to drift on
    /// `elapsed_seconds` alone, one slant for every weather, and now it
    /// runs with the wind the rain falls in.
    pub cloud_drift: glam::Vec2,
    /// The moon: xyz the direction its light travels, w how much the night's
    /// ambient floor under open sky is scaled by, less one. See
    /// `Sky::moon_uniform` -- nought by day, and nought in every tool that
    /// never heard of a moon, which is the night as it was.
    pub moon: [f32; 4],
    /// How much of the weather's rain has reached the ground, 0..1 --
    /// `Sky::rain_arrived`, and not `overcast`.
    ///
    /// **What the ground is wet by.** A wet surface is much darker than the
    /// same surface dry, and the cloud arrives well before the first drop
    /// does, so a deck that has only just closed must not have already
    /// soaked the meadow under it. Nought in every tool that never heard of
    /// weather, which is the dry world as it was.
    pub rain: f32,
    /// The wind the plants bend in this frame (`engine::sway`): the world's
    /// wind with the player's step in it, and the phases of its waves at the
    /// render origin. Calm in every tool that never heard of wind, which is
    /// the still meadow as it was.
    pub breeze: crate::engine::sway::Breeze,
    /// How far from the eye the turf's blades have sunk into the ground, in
    /// blocks (`meadow::Density::fade_line`). Nought where none are drawn.
    pub blade_line: f32,
    /// How far everything is lowered per square block of horizontal distance
    /// from the eye: the curve of a planet's horizon, for the eye alone
    /// (`engine::curvature`). Nought -- flat -- in every tool that never
    /// heard of a planet, which is the picture as it was.
    pub curvature: f32,
    /// The night sky: how the stars stand over the player, the moonlight
    /// that washes the faint ones out, and the direction the moon's face is
    /// lit from (`Sky::star_uniform`). Zeroes in every tool that never heard
    /// of either, which the sky shader takes as the sky drawn in the world's
    /// own frame and the moon lit from the sun.
    pub stars: [[f32; 4]; 4],
    /// What is hot enough this frame to shimmer, and where
    /// (`engine::haze`). Nothing in every tool that never heard of heat,
    /// which is the frame drawn in the one pass it always was.
    pub heat_haze: crate::engine::haze::Haze,
    /// The sun in the eye (`engine::sun_fx`): which way the light is and
    /// how much glare, flare and shafts it makes. Nothing in every tool that
    /// never heard of it, which draws nothing over the frame.
    pub sun_fx: crate::engine::sun_fx::SunFx,
    /// The height in the world of the water the Full step mirrors in
    /// (`reflection::plane_for`), or none to mirror. Only the frame loop has
    /// the blocks to find it; every tool that never heard of it mirrors
    /// nothing and the water falls back to the screen's ray.
    pub water_plane: Option<f64>,
}

impl Default for FrameParams {
    fn default() -> Self {
        Self {
            sun_direction: Vec3::new(0.0, -1.0, 0.0),
            sun_intensity: 1.0,
            carried_light: 0.0,
            speck_hunt: false,
            sun_color: Vec3::ONE,
            fill_color: Vec3::ONE,
            horizon_glow: glam::Vec4::ZERO,
            sun_haze: glam::Vec4::ZERO,
            fog_color: Vec3::new(0.53, 0.80, 0.92),
            fog_start: 40.0,
            fog_end: 120.0,
            view_distance: 128.0,
            ambient: 0.06,
            block_light_boost: 1.0,
            ao_strength: 0.45,
            fog_enabled: true,
            fog_cull_distance: Some(120.0),
            underwater: false,
            detail_distance: 0.7,
            time_of_day: 0.5,
            cloudiness: 0.45,
            overcast: 0.0,
            hurt: 0.0,
            render_origin: Vec3::ZERO,
            elapsed_seconds: 0.0,
            cloud_drift: glam::Vec2::ZERO,
            moon: [0.0, 1.0, 0.0, 0.0],
            rain: 0.0,
            breeze: crate::engine::sway::Breeze::CALM,
            blade_line: 0.0,
            curvature: 0.0,
            stars: [[0.0; 4]; 4],
            heat_haze: crate::engine::haze::Haze::default(),
            sun_fx: crate::engine::sun_fx::SunFx::default(),
            water_plane: None,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    sun: [f32; 4],
    fog_color: [f32; 4],
    fog_params: [f32; 4],
    extra: [f32; 4],
    /// x: texture resolution in texels. The terrain shader needs it to
    /// snap UVs to texel centres -- see `crisp_uv` in shader.wgsl.
    texture_params: [f32; 4],
    /// Turns a clip-space point back into a world-space direction. The
    /// sky pass rests on it entirely: it draws one triangle over the
    /// screen and has to ask, per pixel, which way that pixel looks.
    inv_view_proj: [[f32; 4]; 4],
    /// x: time of day 0..1, y: how cloudy, z: seconds since start,
    /// w: how overcast the weather has made it.
    sky_params: [f32; 4],
    /// Where the frame's origin is in the world. See
    /// `FrameParams::render_origin`.
    ///
    /// Only the cloud layer reads it, and it has to: everything else is
    /// happier not knowing where it is, but a cloud has to stay over the
    /// same field as the origin moves under it, and that means adding
    /// the two back together.
    render_origin: [f32; 4],
    /// View space straight to clip space, for the first-person hand --
    /// which is the one thing in the frame that is not in the world and
    /// so has no business going through `view_proj`. See `vs_held` in
    /// shader.wgsl.
    hand_view_proj: [[f32; 4]; 4],
    /// The one animated run in the texture array: x = its first layer,
    /// y = frames per sheet, z = frames per second, w = how many layers
    /// the whole run is.
    ///
    /// **Appended at the end on purpose.** A uniform block is an offset
    /// table, so a field added in the middle moves everything after it
    /// in every shader that declares one -- which is a bug that compiles
    /// and draws nonsense. See the `every_shader_reads_the_same_globals`
    /// test, which exists because that happened.
    anim: [f32; 4],
    /// The colour of the direct light, and of the sky that fills its
    /// shadows. Appended at the end, for the reason `anim` above says.
    sun_color: [f32; 4],
    fill_color: [f32; 4],
    /// The sun's shadow map, as `engine::shadow::LightView::globals`
    /// hands it over, or zeroes on a frame that drew none -- which no
    /// shader reads, because the entry points that would are not bound
    /// on such a frame. Appended, for the reason `anim` gives.
    shadow_view_proj: [[f32; 4]; 4],
    shadow_params: [f32; 4],
    shadow_bias: [f32; 4],
    /// The sunset toward the sun and the halo round it, as
    /// `FrameParams::horizon_glow` and `sun_haze` carry them. Zero on a
    /// Simple frame, where no shader that reads them is compiled in.
    /// Appended, for the reason `anim` gives.
    horizon_glow: [f32; 4],
    sun_haze: [f32; 4],
    /// The sun's compass bearing, flat and unit length -- see `glow_dir`.
    ///
    /// **y and w carry the cloud deck's drift** (`FrameParams::cloud_drift`),
    /// because a bearing on the ground has no height and no fourth part, and
    /// the two slots were zeroes nothing read. Rejected: a new field at the
    /// end, which is a line in every shader that declares the block (see
    /// `anim`) for two numbers only the sky pass wants.
    glow_dir: [f32; 4],
    /// The moon, as `FrameParams::moon` carries it. Appended, for the reason
    /// `anim` gives.
    moon: [f32; 4],
    /// x: how much of the weather's rain has reached the ground, 0..1
    /// (`FrameParams::rain`); y: the curve of a planet's horizon
    /// (`FrameParams::curvature`); z..w spare. Appended, for the reason
    /// `anim` gives.
    weather: [f32; 4],
    /// The wind in the grass and the edge of the turf's blades, two rows:
    /// see `sway::Breeze::uniform`. Appended, for the reason `anim` gives.
    breeze: [[f32; 4]; 2],
    /// The night sky, as `FrameParams::stars` carries it: three rows that
    /// turn a direction into the sky's frame, and the moon's light. Only
    /// the sky pass reads it. Appended, for the reason `anim` gives.
    stars: [[f32; 4]; 4],
}

/// The sun's compass bearing for `glow_lobe`: toward the sun, flattened
/// onto the ground and made unit length, in `x` and `z`.
///
/// Once a frame here rather than once a pixel in the shader, where it was
/// a square root of a number every pixel of the frame agreed on. Straight
/// overhead the bearing is undefined; any unit vector will do there,
/// because the glow it steers is zero at noon (`Sky::horizon_glow`).
fn glow_dir(sun_direction: Vec3) -> [f32; 4] {
    let flat = glam::Vec2::new(-sun_direction.x, -sun_direction.z).normalize_or(glam::Vec2::X);
    [flat.x, 0.0, flat.y, 0.0]
}

/// The pipelines whose shaders the lighting step is compiled into: the
/// terrain's five, the sky's two, and the two models that used to be shaders
/// of their own -- other players and the hand.
///
/// **Built in one place so that they can be built again.** They were built
/// inline in `GraphicsState::new`, which was right while nothing could
/// change them after startup. The lighting step is a constant written into
/// the shader source before it is compiled (see `engine::lighting`), so a
/// new step means a new module and these nine pipelines made again from
/// it -- and a second copy of nine descriptors for the rebuild would be a
/// second copy to drift from the first, the way a tool's copy of these
/// once photographed a lake from underneath as bare sky (`draw_scene`).
///
/// **The two models are here because a step compiled into the ground and
/// not into them was the bug**: a noon-grey figure on a sunset meadow and a
/// barrel in the hand lit by a lamp of its own ("освещение не работает на 3д
/// модели"). See "other players and the view model" in shader.wgsl.
///
/// The crack pipeline shades nothing and would survive a rebuild
/// unchanged. It is here because it is made from the same module, and
/// leaving it out would compile the terrain shader twice at startup.
struct LookPipelines {
    chunk_pipeline: wgpu::RenderPipeline,
    transparent_pipeline: wgpu::RenderPipeline,
    crack_pipeline: wgpu::RenderPipeline,
    /// The prints in the ground, multiplying it (`engine::tracks`). Here
    /// for the cracks' reason: it is made from the terrain's module.
    track_pipeline: wgpu::RenderPipeline,
    cutout_pipeline: wgpu::RenderPipeline,
    /// The cut-out drawn in two goes inside `opt::cutout_prepass`'s line.
    cutout_prepass: CutoutPrepass,
    item_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    sky_offscreen_pipeline: wgpu::RenderPipeline,
    /// Other players and the hand. Here since they were lit by `shade_lit`
    /// -- see "other players and the view model" in shader.wgsl -- because
    /// a step compiled into the ground and not into them is the report this
    /// was written for.
    actor_pipeline: wgpu::RenderPipeline,
    hand_pipeline: wgpu::RenderPipeline,
    /// The eye's own torso and legs, depth and no colour, into the hand's
    /// slice before the arms are drawn there: see the arms' draw in
    /// `render` and `OwnBody::build_arms_into`.
    own_trunk_depth: wgpu::RenderPipeline,
    /// The selection outline's mask and band (`engine::outline`), from the
    /// terrain's module for the cracks' reason.
    outline: crate::engine::outline::Pipelines,
    /// The sky's upper half for the water to mirror (`engine::reflection`),
    /// from the sky's module: at the Sky step and up.
    sky_dome_pipeline: Option<wgpu::RenderPipeline>,
    /// The world mirrored in the water, solid and cut-out, from the
    /// terrain's module at one sample: at the Full step.
    mirror_pipelines: Option<(wgpu::RenderPipeline, wgpu::RenderPipeline)>,
    /// Ice and worked metal mirroring the screen's copy (`engine::shine`),
    /// from the terrain's module over the water's layout: only while the row
    /// БЛЕСК БЛОКОВ is on and the water's step copies the screen.
    shine_pipeline: Option<wgpu::RenderPipeline>,
    /// The clouds marched into their small picture (`engine::clouds`),
    /// from the sky's module: where the volume is drawn.
    cloud_march: Option<crate::engine::clouds::CloudPipelines>,
}

impl LookPipelines {
    #[allow(clippy::too_many_arguments)]
    fn new(
        device: &wgpu::Device,
        config: &wgpu::SurfaceConfiguration,
        chunk_pipeline_layout: &wgpu::PipelineLayout,
        sky_pipeline_layout: &wgpu::PipelineLayout,
        water_layout: &wgpu::PipelineLayout,
        multisample: wgpu::MultisampleState,
        lighting: crate::engine::lighting::Quality,
        atlas: crate::engine::texture::AtlasSplit,
        // The sky's layout with the volume's picture in group 2, where the
        // volume is drawn (`engine::clouds`); `None` draws the deck.
        clouds: Option<&crate::engine::clouds::CloudLayouts>,
    ) -> Self {
        let reflections = crate::engine::opt::water_reflections();
        let shine = crate::engine::opt::block_shine_drawn();
        // Compiled for the step. At Simple `specialise` hands back the
        // file's own text, borrowed, so these are the modules the game
        // compiled before the setting existed.
        let chunk_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("chunk shader"),
            // Three rewrites of one file, each handing the source straight
            // back when it has nothing to change: the lighting step, the
            // atlas split, and the terrain's mip bias. At the defaults all
            // three borrow and this is the file's own text.
            //
            // A fourth, before the split, when the shine is drawn: its entry
            // point appended (`shine::specialise`), whose one fetch from the
            // atlas the split then rewrites with every other. Off, it borrows
            // too.
            source: wgpu::ShaderSource::Wgsl(crate::engine::opt::specialise(atlas.specialise(
                crate::engine::shine::specialise(
                    lighting.specialise(include_str!("shader.wgsl")),
                    shine,
                    &crate::engine::shine::published(),
                ),
            ))),
        });

        // Terrain, with a fragment shader that cannot discard, so the
        // GPU keeps early depth rejection for the bulk of the frame.
        let chunk_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("chunk pipeline"),
            layout: Some(chunk_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &chunk_shader,
                entry_point: "vs_main",
                buffers: &[Vertex::layout(), Vertex::instance_layout()],
            },
            fragment: Some(wgpu::FragmentState {
                module: &chunk_shader,
                entry_point: "fs_solid",
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format(),
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample,
            multiview: None,
        });

        // The transparent pass. Three differences from the opaque one,
        // each load-bearing:
        //
        //   * alpha blending, so water actually shows what's behind it;
        //   * `depth_write_enabled: false`, or the nearest water surface
        //     would occlude the water and terrain behind it -- a lake
        //     would render as a flat sheet with a hole in the world
        //     under it;
        //   * `cull_mode: None`, so the underside of the surface is
        //     drawn when you're swimming and looking up.
        //
        // **What it deliberately does not do is sort its own quads.**
        // With blending and no depth write the draw order is the
        // composite order, and `render` sorts only the *chunks* far to
        // near; inside a chunk the water comes out in the mesher's scan
        // order. Whether that shows was measured rather than argued
        // (`what_the_water_costs_by_being_drawn_in_emission_order`: the
        // same scene twice, the second with every blended quad sorted
        // back to front from the camera): a waterfall over a lake
        // differs in 14424 pixels by at most 33 levels of 255, seen from
        // the side in 7267 by 27, and from under the water looking up in
        // none. All of it is inside the falling column, where its far
        // wall and the lake behind it compose in the wrong order -- a
        // slightly different blue, invisible without the sorted frame
        // beside it. Two fixes were weighed against that:
        //
        //   * culling back faces halves the overlaps but is exactly the
        //     `cull_mode: None` above, and keeping the underside means a
        //     second pass -- a whole pass to fix a tint;
        //   * sorting each chunk's water per frame is the correct picture
        //     and hundreds of quads re-sorted and re-uploaded for every
        //     chunk on a coast, every frame, at the render distances
        //     people actually set.
        //
        // Neither buys a third of a level of blue. If it is ever wanted,
        // sort on the *event* -- the camera crossing a chunk boundary or
        // turning past a threshold -- not on the frame.
        //
        // **Through `fs_water`, over the water's own layout** -- the
        // terrain's two groups and the reflection's (`engine::reflection`) --
        // because what a lid mirrors is read from pictures no other terrain
        // pipeline binds. Blended, no depth written, nothing culled, as it
        // always was.
        let transparent_pipeline =
            crate::engine::reflection::water_pipeline(device, &chunk_shader, water_layout, config.format, multisample);

        // The cracks on the block being mined.
        //
        // The same geometry the transparent pipeline would have drawn,
        // and the same number of draws -- one, once, while a block is
        // being hit -- but it **multiplies** instead of blending. That
        // is the whole of "the damage is made of the block's texture
        // rather than laid over it": the shader returns a multiplier and
        // the blend applies it to what is already in the frame, which is
        // the block with its own light and its own fog already on it.
        // See `fs_crack`.
        //
        // Costs a pipeline object at startup and nothing per frame. The
        // crack draw already switched pipeline; it switches to a
        // different one.
        let crack_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("mining crack pipeline"),
            layout: Some(chunk_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &chunk_shader,
                entry_point: "vs_main",
                buffers: &[Vertex::layout(), Vertex::instance_layout()],
            },
            fragment: Some(wgpu::FragmentState {
                module: &chunk_shader,
                entry_point: "fs_crack",
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    // dst * src, and nothing of the destination kept
                    // besides: the shader's output *is* the factor.
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::Dst,
                            dst_factor: wgpu::BlendFactor::Zero,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent::REPLACE,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                // As the transparent pipeline: the cracks on a tuft of
                // grass sit on planes that are drawn from both sides.
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format(),
                // Tests but does not write, so the quad lies on the face
                // without taking the depth slot from it.
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                // The cracks are *exactly* coplanar with the face they
                // damage -- the geometry is built from the same corners
                // the mesher used. Coplanar against `Less` loses the
                // depth test outright, and the old fix was to float the
                // quads a few millimetres off the block, which read as
                // exactly that: damage hovering on a cushion of air the
                // moment you saw the face at an angle. A depth bias
                // nudges the *comparison* toward the camera instead of
                // the geometry, so the cracks win the test while lying
                // flat on the surface. Slope scale matters more than the
                // constant here: it is glancing faces, where depth
                // changes fastest per pixel, that need the most room.
                bias: wgpu::DepthBiasState {
                    constant: -2,
                    slope_scale: -2.0,
                    clamp: 0.0,
                },
            }),
            multisample,
            multiview: None,
        });

        // Leaves. Identical state to the solid pipeline -- it writes
        // depth and needs no sorting -- but with the discarding entry
        // point, so only the chunks containing a tree pay for it.
        let cutout_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cutout chunk pipeline"),
            layout: Some(chunk_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &chunk_shader,
                entry_point: "vs_main",
                buffers: &[Vertex::layout(), Vertex::instance_layout()],
            },
            fragment: Some(wgpu::FragmentState {
                module: &chunk_shader,
                entry_point: "fs_cutout",
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                // Both sides: a leaf face seen from inside the canopy is
                // the back of a quad, and culling it hollows the tree
                // out again from within.
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format(),
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample,
            multiview: None,
        });

        let cutout_prepass = CutoutPrepass::new(device, &chunk_shader, chunk_pipeline_layout, config.format, multisample);

        // Dropped items. The cutout entry point, because a sprite is
        // mostly empty and the empty part has to be discarded; both
        // sides, because a plate one texel thick is seen from either.
        let item_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("item pipeline"),
            layout: Some(chunk_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &chunk_shader,
                entry_point: "vs_item",
                buffers: &[crate::engine::item_model::ItemVertex::layout()],
            },
            fragment: Some(wgpu::FragmentState {
                module: &chunk_shader,
                entry_point: "fs_cutout",
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format(),
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample,
            multiview: None,
        });

        // The sky. Only the globals bind group -- it samples nothing.
        let sky_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sky shader"),
            source: wgpu::ShaderSource::Wgsl(crate::engine::opt::graded(lighting.specialise(include_str!("sky.wgsl")))),
        });
        // The deck inside the sky's own pass, or the clear sky with the
        // volume's picture laid over it. One entry point a path, so the
        // deck's pipeline never names group 2 and every tool that builds it
        // with the sky's two groups still can.
        let (sky_layout, sky_entry) = match clouds {
            Some(layouts) => (&layouts.sky, "fs_sky_volume"),
            None => (sky_pipeline_layout, "fs_sky"),
        };
        let sky_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky pipeline"),
            layout: Some(sky_layout),
            vertex: wgpu::VertexState {
                module: &sky_shader,
                entry_point: "vs_sky",
                // No vertex buffer at all: the triangle is three points
                // computed from the vertex index.
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &sky_shader,
                entry_point: sky_entry,
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                // The winding of a triangle generated from an index is
                // not something worth reasoning about, so it is not
                // culled.
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format(),
                // Writes nothing, and survives only where the depth
                // buffer is still at the far plane -- which is exactly
                // where no terrain was drawn. Sky first with terrain
                // over it would shade every pixel of sky and then throw
                // most of it away.
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample,
            multiview: None,
        });

        // --- the small sky ---
        //
        // The same shaders again with two differences: no depth
        // attachment (there is no terrain in that pass to hide behind)
        // and a target that is a fraction of the frame. See
        // `sky_blit.wgsl`.
        let sky_offscreen_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky offscreen pipeline"),
            layout: Some(sky_layout),
            vertex: wgpu::VertexState {
                module: &sky_shader,
                entry_point: "vs_sky",
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &sky_shader,
                entry_point: sky_entry,
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: None,
            // One sample: this pipeline draws into the small sky
            // texture, in a pass of its own, and that texture has
            // one sample per pixel. The frame's `multisample` would
            // be a validation error here.
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });

        // Other players and the hand, made from this module and so compiled
        // for this step: see "other players and the view model" in
        // shader.wgsl for why they are no longer shaders of their own.
        //
        // The actor culls back faces -- a figure is closed boxes. The hand
        // does not, for the reason the dropped items do not: a tool is a
        // plate one texel thick and the swing turns it far enough to be
        // seen from behind. The hand is drawn into a slice of the depth
        // range reserved for it; see `HAND_DEPTH_SLICE` and the draw.
        let actor_pipeline = model_pipeline(
            device,
            "actor pipeline",
            chunk_pipeline_layout,
            &chunk_shader,
            ("vs_actor", "fs_actor"),
            crate::net::remote_players::ActorVertex::layout(),
            Some(wgpu::Face::Back),
            config.format,
            multisample,
        );
        let hand_pipeline = model_pipeline(
            device,
            "hand pipeline",
            chunk_pipeline_layout,
            &chunk_shader,
            ("vs_held", "fs_held"),
            crate::logic::hand::HandVertex::layout(),
            None,
            config.format,
            multisample,
        );
        let own_trunk_depth = own_trunk_depth_pipeline(device, chunk_pipeline_layout, &chunk_shader, config.format, multisample);
        let outline = crate::engine::outline::pipelines(device, chunk_pipeline_layout, &chunk_shader, config.format, multisample);

        let track_pipeline = crate::engine::tracks::pipeline(
            device,
            "track pipeline",
            chunk_pipeline_layout,
            &chunk_shader,
            "vs_track",
            "fs_track",
            config.format,
            depth_format(),
            multisample,
        );

        let sky_dome_pipeline = reflections
            .takes_the_sky()
            .then(|| crate::engine::reflection::dome_pipeline(device, &sky_shader, sky_pipeline_layout, config.format));
        let mirror_pipelines = reflections
            .draws_the_mirror()
            .then(|| crate::engine::reflection::mirror_pipelines(device, &chunk_shader, chunk_pipeline_layout, config.format));
        let cloud_march = clouds.map(|layouts| layouts.pipelines(device, &sky_shader));
        let shine_pipeline =
            shine.then(|| crate::engine::shine::pipeline(device, &chunk_shader, water_layout, config.format, multisample));

        Self {
            chunk_pipeline,
            transparent_pipeline,
            crack_pipeline,
            track_pipeline,
            cutout_pipeline,
            cutout_prepass,
            item_pipeline,
            sky_pipeline,
            sky_offscreen_pipeline,
            actor_pipeline,
            hand_pipeline,
            own_trunk_depth,
            outline,
            sky_dome_pipeline,
            mirror_pipelines,
            shine_pipeline,
            cloud_march,
        }
    }
}

/// The cut-out geometry drawn in two goes: its depth, alpha-tested, and
/// then its colour only where that depth is. See `opt::cutout_prepass`.
///
/// **Why the colour draw still discards.** It runs with depth writes off,
/// and a shader that discards but writes no depth keeps the early depth
/// test -- it is the *write* a discard makes late, not the test. So the
/// discard costs nothing here and keeps one case honest: a hole in a leaf
/// lying exactly at the depth of what shows through it (litter on the
/// ground it lies on) would otherwise pass `LessEqual` and paint the hole
/// in the texel's own colour.
pub(crate) struct CutoutPrepass {
    /// `fs_cutout_depth`: writes depth, no colour.
    pub depth: wgpu::RenderPipeline,
    /// `fs_cutout` over it: `LessEqual`, no depth write.
    pub shade: wgpu::RenderPipeline,
}

impl CutoutPrepass {
    pub(crate) fn new(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        layout: &wgpu::PipelineLayout,
        format: wgpu::TextureFormat,
        multisample: wgpu::MultisampleState,
    ) -> Self {
        let make = |label: &str, entry: &str, write_mask: wgpu::ColorWrites, write: bool, compare| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: "vs_main",
                    buffers: &[Vertex::layout(), Vertex::instance_layout()],
                },
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: entry,
                    // A colour target even for the depth draw: a pipeline
                    // with none is refused against a pass that has one (see
                    // the rejected solid prepass in `render`). It writes
                    // nothing through it.
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    strip_index_format: None,
                    front_face: wgpu::FrontFace::Ccw,
                    // Both sides, as the one-draw cut-out: see `cutout_pipeline`.
                    cull_mode: None,
                    polygon_mode: wgpu::PolygonMode::Fill,
                    unclipped_depth: false,
                    conservative: false,
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: depth_format(),
                    depth_write_enabled: write,
                    depth_compare: compare,
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample,
                multiview: None,
            })
        };
        Self {
            depth: make("cutout depth prepass", "fs_cutout_depth", wgpu::ColorWrites::empty(), true, wgpu::CompareFunction::Less),
            shade: make("cutout over its depth", "fs_cutout", wgpu::ColorWrites::ALL, false, wgpu::CompareFunction::LessEqual),
        }
    }
}

/// The rest of what the main pass draws: the small sky stretched over
/// the frame, the crosshair, the interface and the particles.
///
/// **Built in one place for exactly `LookPipelines`' reason, one setting
/// later.** These four have nothing to do with each other and nothing to
/// do with the lighting step; what they share is the one number that is
/// baked into every pipeline in the pass -- the sample count. While
/// multisampling could only be chosen before the window opened, they
/// were four blocks in the middle of `GraphicsState::new` and that was
/// right. The moment the anti-aliasing row could be stepped mid-game
/// they became four blocks that had to exist twice, which is four places
/// for a blend mode or a depth state to drift from its twin.
///
/// The shaders are compiled here rather than kept, except the two the
/// caller already holds: the overlay's and the sky blit's, because
/// `GraphicsState::new` builds the scene blit from the second of them
/// and the startup path should compile each file once.
/// `hotbar.wgsl` with the layer the font starts at written in.
///
/// The shader reads a glyph differently from a picture (four reads a
/// pixel, at level 0 -- see the file), so it has to know which layers are
/// glyphs. That is one number, fixed when the atlas is built, and a
/// constant in the source costs nothing per vertex -- where a flag on every
/// vertex would have been a bit every harness that maps a quad back to its
/// letter by layer had to learn to mask off.
pub(crate) fn ui_shader_source(font_base: u32) -> String {
    const PLACEHOLDER: &str = "const FONT_BASE: u32 = 4294967295u;";
    let source = include_str!("hotbar.wgsl");
    debug_assert!(source.contains(PLACEHOLDER), "hotbar.wgsl lost the line its font base is written over");
    source.replacen(PLACEHOLDER, &format!("const FONT_BASE: u32 = {font_base}u;"), 1)
}

struct PassPipelines {
    sky_blit_pipeline: wgpu::RenderPipeline,
    overlay_pipeline: wgpu::RenderPipeline,
    hotbar_pipeline: wgpu::RenderPipeline,
    particle_pipeline: wgpu::RenderPipeline,
}

impl PassPipelines {
    #[allow(clippy::too_many_arguments)]
    fn new(
        device: &wgpu::Device,
        config: &wgpu::SurfaceConfiguration,
        globals_layout: &wgpu::BindGroupLayout,
        texture_layout: &wgpu::BindGroupLayout,
        sky_blit_layout: &wgpu::BindGroupLayout,
        sky_blit_shader: &wgpu::ShaderModule,
        overlay_shader: &wgpu::ShaderModule,
        multisample: wgpu::MultisampleState,
        atlas: crate::engine::texture::AtlasSplit,
        font_base: u32,
        map_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let sky_blit_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("sky blit pipeline layout"),
                bind_group_layouts: &[sky_blit_layout],
                push_constant_ranges: &[],
            });
        let sky_blit_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky blit pipeline"),
            layout: Some(&sky_blit_pipeline_layout),
            vertex: wgpu::VertexState {
                module: sky_blit_shader,
                entry_point: "vs_blit",
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: sky_blit_shader,
                entry_point: "fs_blit",
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            // Exactly the sky's own depth state: survives only where the
            // depth buffer is still at the far plane, and writes nothing.
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format(),
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample,
            multiview: None,
        });

        let overlay_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("overlay pipeline layout"),
                bind_group_layouts: &[globals_layout],
                push_constant_ranges: &[],
            });
        let overlay_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("overlay pipeline"),
            layout: Some(&overlay_pipeline_layout),
            vertex: wgpu::VertexState {
                module: overlay_shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<OverlayVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &OVERLAY_ATTRS,
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: overlay_shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                // No culling: a 2D quad's winding depends on the aspect
                // divide, and getting culled on a wide window would be a
                // baffling bug to chase.
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            // The pass has a depth attachment, so the pipeline needs a
            // depth state -- but with the test always passing and no
            // writes, so the crosshair sits on top of everything.
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format(),
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Always,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample,
            multiview: None,
        });

        let hotbar_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("hotbar shader"),
            source: wgpu::ShaderSource::Wgsl(atlas.specialise(ui_shader_source(font_base).into())),
        });
        let hotbar_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("hotbar pipeline layout"),
                // Same texture bind group as the terrain: hotbar icons
                // are the block textures themselves, not a second atlas.
                // Group 2 is the map's own array -- its paper, its marks
                // and its tiles (`engine::map_paper`).
                bind_group_layouts: &[globals_layout, texture_layout, map_layout],
                push_constant_ranges: &[],
            });
        // The particles read the atlas and nothing else, so they keep the
        // layout the hotbar had before the map was given a group.
        let particle_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("particle pipeline layout"),
                bind_group_layouts: &[globals_layout, texture_layout],
                push_constant_ranges: &[],
            });
        let hotbar_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("hotbar pipeline"),
            layout: Some(&hotbar_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &hotbar_shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<HotbarVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &HOTBAR_ATTRS,
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &hotbar_shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format(),
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Always,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample,
            multiview: None,
        });

        // **Particles get a pipeline of their own**, and the reason is
        // one number: a terrain vertex packs its texture coordinate into
        // two bits, and a chip of a broken block has to wear *one texel*
        // of that block rather than the whole picture of it. See
        // `particles.wgsl`.
        //
        // Blended and depth-tested but not depth-*writing*, like the
        // water: a few hundred small transparent things must not punch
        // holes in each other.
        let particle_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("particle shader"),
            source: wgpu::ShaderSource::Wgsl(crate::engine::opt::graded(atlas.specialise(include_str!("particles.wgsl").into()))),
        });
        let particle_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("particle pipeline"),
            layout: Some(&particle_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &particle_shader,
                entry_point: "vs_main",
                buffers: &[crate::engine::particles::ParticleVertex::layout()],
            },
            fragment: Some(wgpu::FragmentState {
                module: &particle_shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format(),
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample,
            multiview: None,
        });

        Self { sky_blit_pipeline, overlay_pipeline, hotbar_pipeline, particle_pipeline }
    }
}

/// One of the pipelines that draw a model into the main pass: opaque,
/// replacing what is under it, depth tested and written.
///
/// One function for the plain ones and their shadowed twins, so that the
/// two can differ only in the layout and the entry points -- a second copy
/// of the descriptor is a second place for the cull mode to disagree.
#[allow(clippy::too_many_arguments)]
fn model_pipeline(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    entries: (&str, &str),
    buffer: wgpu::VertexBufferLayout<'static>,
    cull_mode: Option<wgpu::Face>,
    format: wgpu::TextureFormat,
    multisample: wgpu::MultisampleState,
) -> wgpu::RenderPipeline {
    model_pipeline_writing(device, label, layout, module, entries, buffer, cull_mode, format, multisample, wgpu::ColorWrites::ALL)
}

/// **The eye's own torso and legs as depth alone**, drawn into the hand's
/// slice of the depth range before the arms (`render`'s arms draw).
///
/// "Руки выпирают или тело вжато ... выпирает если смотреть вниз." The
/// figure's arms are drawn in the hand's slice, over the world, so no wall
/// cuts a hand (`OwnBody::build_arms_into`); the torso is drawn in the world,
/// where water and a wall in front of it can hide it. So the arms were drawn
/// over the torso as well, and from an eye above the shoulders the torso's
/// tunic stands a little proud of the arms' inner faces and is nearer the eye
/// there -- a look down saw two arms laid over the edges of a narrowed chest.
/// The torso's depth, and none of its colour, laid into the slice first puts
/// the arms behind it where it is in front of them; its colour stays the
/// world's, shadowed, under water when it is. Weighed: *the torso drawn in
/// the slice in colour* -- out of the sun's map, and over the water a wading
/// player stands in; *the arms in the world* -- cut by every wall a hand
/// reaches past.
pub(crate) fn own_trunk_depth_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    multisample: wgpu::MultisampleState,
) -> wgpu::RenderPipeline {
    model_pipeline_writing(
        device,
        "own trunk depth pipeline",
        layout,
        module,
        ("vs_actor", "fs_actor"),
        crate::net::remote_players::ActorVertex::layout(),
        Some(wgpu::Face::Back),
        format,
        multisample,
        wgpu::ColorWrites::empty(),
    )
}

#[allow(clippy::too_many_arguments)]
fn model_pipeline_writing(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    (vertex, fragment): (&str, &str),
    buffer: wgpu::VertexBufferLayout<'static>,
    cull_mode: Option<wgpu::Face>,
    format: wgpu::TextureFormat,
    multisample: wgpu::MultisampleState,
    write_mask: wgpu::ColorWrites,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState { module, entry_point: vertex, buffers: &[buffer] },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: fragment,
            targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::REPLACE), write_mask })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode,
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format(),
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample,
        multiview: None,
    })
}

/// The shadowed twins of the model pipelines: dropped items, other players
/// and the hand, reading the sun's shadow map the way `ShadowMap::solid` and
/// `cutout` read it for the ground and the animals.
///
/// **Without these a model on a shadowed frame stood in full sun.** A barrel
/// dropped under a tree, a player in the lee of a wall, the pick in a hand in
/// a forest -- all of them were drawn by pipelines that had no shadow to
/// read, beside ground that did.
///
/// **Here and not in `ShadowMap`**, which builds the ground's receivers:
/// these belong with the models' plain pipelines in `LookPipelines`, and are
/// made from the map's own bind group layout so the group the frame binds for
/// the ground is the group they read. It costs a second compile of the
/// terrain shader when the setting is switched on -- once, on the frame the
/// row is pressed -- where a module kept for the purpose would be kept for the
/// whole session for a switch most players never touch, which is the trade
/// `ShadowMap::new` makes too.
pub(crate) struct ModelReceivers {
    pub item: wgpu::RenderPipeline,
    pub actor: wgpu::RenderPipeline,
    pub hand: wgpu::RenderPipeline,
}

impl ModelReceivers {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        device: &wgpu::Device,
        globals_layout: &wgpu::BindGroupLayout,
        texture_layout: &wgpu::BindGroupLayout,
        map: &crate::engine::shadow::ShadowMap,
        format: wgpu::TextureFormat,
        multisample: wgpu::MultisampleState,
        lighting: crate::engine::lighting::Quality,
        atlas: crate::engine::texture::AtlasSplit,
    ) -> Self {
        // The offscreen tools' `SHADOW_MAP_WGSL` reaches the models as well as
        // the terrain (`ShadowMap::new`), so a before-and-after of a shadow's
        // edge on a figure is one binary; the game compiles its own text.
        #[cfg(test)]
        let text: std::borrow::Cow<'static, str> = match std::env::var("SHADOW_MAP_WGSL") {
            Ok(path) => std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}")).into(),
            Err(_) => include_str!("shader.wgsl").into(),
        };
        #[cfg(not(test))]
        let text: std::borrow::Cow<'static, str> = include_str!("shader.wgsl").into();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("chunk shader, for the shadowed models"),
            // Three rewrites of one file, each handing the source straight
            // back when it has nothing to change: the lighting step, the
            // atlas split, and the terrain's mip bias. At the defaults all
            // three borrow and this is the file's own text.
            source: wgpu::ShaderSource::Wgsl(crate::engine::opt::specialise(atlas.specialise(lighting.specialise(&text)))),
        });
        let shadow_layout = map.solid.get_bind_group_layout(2);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadowed model layout"),
            bind_group_layouts: &[globals_layout, texture_layout, &shadow_layout],
            push_constant_ranges: &[],
        });
        let make = |label, entries, buffer, cull_mode| {
            model_pipeline(device, label, &layout, &shader, entries, buffer, cull_mode, format, multisample)
        };
        Self {
            item: make(
                "shadowed item pipeline",
                ("vs_item_shadowed", "fs_cutout_shadowed"),
                crate::engine::item_model::ItemVertex::layout(),
                None,
            ),
            actor: make(
                "shadowed actor pipeline",
                ("vs_actor", "fs_actor_shadowed"),
                crate::net::remote_players::ActorVertex::layout(),
                Some(wgpu::Face::Back),
            ),
            hand: make(
                "shadowed hand pipeline",
                ("vs_held", "fs_held_shadowed"),
                crate::logic::hand::HandVertex::layout(),
                None,
            ),
        }
    }
}

pub struct GraphicsState {
    /// The last frame handed to the GPU, waited on before the next frame
    /// reads its input. See `acquire`.
    last_submission: Option<wgpu::SubmissionIndex>,
    /// Where to write the next frame, if somebody has asked for one.
    /// Cleared by taking it -- see `engine::capture`.
    pending_shot: Option<std::path::PathBuf>,
    /// The card, its driver and its backend, as the adapter said them at
    /// startup: the developer console's `gpu`.
    adapter_lines: Vec<String>,
    /// **The Rust mods' passes over the frame** (`engine::mod_pass`), or
    /// `None` -- every frame of a game without them, which then takes not
    /// one instruction of this.
    mod_passes: Option<crate::engine::mod_pass::ModPasses>,
    /// `None` for the headless renderer of the frame bench (`headless`).
    surface: Option<wgpu::Surface<'static>>,
    /// The instance the surface came from.
    ///
    /// Kept because on Android the surface does not last as long as the
    /// game does: the activity being backgrounded destroys the native
    /// window, and coming back gives a *new* one. Building a surface
    /// for it needs the instance that made the first, and an instance
    /// is not something to make twice -- a second one is a second set
    /// of driver handles. See `recreate_surface`.
    instance: wgpu::Instance,
    /// How much bigger the interface is drawn than it is authored.
    ///
    /// Lives here rather than being passed per frame because it changes
    /// when a settings row moves and not otherwise, and because the
    /// hit-testing on the other side of the screen has to agree with
    /// it -- see `widgets::cursor_to_ui`.
    ui_scale: f32,
    /// Whether there is a surface worth drawing into.
    ///
    /// False between an Android activity being suspended and resumed.
    /// The device, the pipelines and every chunk mesh survive that gap
    /// untouched -- it is only the window that went -- so this is a gate
    /// on drawing rather than a reason to tear anything down.
    surface_ready: bool,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    /// The window, in the pixels the platform hands out: where a touch
    /// lands, what a thumb's 44 dp is measured against, and what the
    /// interface's aspect ratio comes from.
    ///
    /// **Not the size of the frame**, which is `config` and may be
    /// smaller -- see `resolution_scale`. Keeping the two apart is the
    /// whole of the reason a scaled frame does not move every button
    /// away from the finger aiming at it: the interface is laid out and
    /// hit-tested in this one, and only the pixels are drawn in the
    /// other.
    pub size: crate::platform::Size,
    /// What share of `size` the frame is drawn at, as the *setting*
    /// says it -- `None` being "decide from the screen".
    ///
    /// **Kept as the setting rather than as the number it works out
    /// to**, and that is an Android bug that was written and then
    /// found. Android does not know how big the window is when the
    /// game starts: the activity hands a surface over later, and the
    /// size at construction is a placeholder. Resolving the automatic
    /// choice once, there, froze it at the placeholder's answer -- full
    /// resolution -- and the setting then did nothing at all on the one
    /// platform it exists for. Resolved on demand, every `resize` and
    /// every `recreate_surface` asks again with a size that is by then
    /// real. See `ClientSettings::resolution_scale` for the
    /// measurement.
    resolution_setting: Option<f32>,
    /// The texture the whole frame is drawn into when it is drawn
    /// smaller than the window, and the bind group that reads it back
    /// out -- `None` at full size, where every pass draws straight into
    /// the swapchain exactly as it always did.
    ///
    /// **`None` is not an optimisation, it is the guarantee**: a
    /// desktop at 100% takes byte for byte the code path it took before
    /// this existed, so the setting cannot cost anything to a player
    /// who never touches it.
    scene: Option<(wgpu::TextureView, wgpu::BindGroup)>,
    /// Stretches `scene` back over the window. See `surface_config` for
    /// why the frame is copied rather than the swapchain shrunk.
    scene_blit_pipeline: wgpu::RenderPipeline,

    chunk_pipeline: wgpu::RenderPipeline,
    /// Leaves: the only geometry whose shader may `discard`.
    cutout_pipeline: wgpu::RenderPipeline,
    /// The same, in two goes, inside `opt::cutout_prepass`'s line.
    cutout_prepass: CutoutPrepass,
    /// Dropped items, which are sprites with a thickness rather than
    /// cubes. Same shading as the terrain, different vertex format --
    /// see `engine::item_model`.
    item_pipeline: wgpu::RenderPipeline,
    /// The sky: one triangle, no vertex buffer, everything worked out
    /// per fragment. See `sky.wgsl`.
    sky_pipeline: wgpu::RenderPipeline,
    /// Kept so `set_lighting` can make the terrain and sky pipelines
    /// again from a newly compiled module. See `LookPipelines`.
    chunk_pipeline_layout: wgpu::PipelineLayout,
    sky_pipeline_layout: wgpu::PipelineLayout,
    /// The lighting step those pipelines were compiled for.
    lighting: crate::engine::lighting::Quality,
    /// Where each visible chunk is, relative to the frame's origin --
    /// one entry per draw, rewritten every frame in draw order.
    chunk_offsets: wgpu::Buffer,
    /// The sub-draws for the four terrain passes, rewritten every frame.
    ///
    /// One buffer for all of them: each pass takes a slice of it, so the
    /// four uploads are one. See `IndirectDraw` and `multi_draw`.
    indirect: wgpu::Buffer,
    /// ...and the scratch it is built in, kept so a frame allocates
    /// nothing.
    indirect_scratch: Vec<IndirectDraw>,
    /// Whether the driver will take a buffer of sub-draws at all. False
    /// falls back to one call per chunk, which is what this was before.
    multi_draw: bool,
    /// Whether columns are drawn only over the sections in sight: decided
    /// once, from `multi_draw` and the environment (`opt::section_cull`).
    section_cull: bool,
    /// A single zero offset, for everything drawn through a terrain
    /// pipeline that is *not* a chunk: the entities, the falling blocks,
    /// the rain, the cracks. Those are built on the CPU each frame and
    /// are already measured from the frame's origin, so their offset is
    /// nothing -- but the pipeline still expects the buffer to be there.
    zero_offset: wgpu::Buffer,
    /// The cloud field, bound at group 1 by both sky pipelines.
    cloud_bind_group: wgpu::BindGroup,
    /// Same shader and vertex layout as `chunk_pipeline`, but blended and
    /// with depth writes off -- the second pass, for water.
    transparent_pipeline: wgpu::RenderPipeline,
    crack_pipeline: wgpu::RenderPipeline,
    /// The prints in the ground when the frame has no shadows; the shadowed
    /// frame's is `ShadowMap::track`. See `engine::tracks`.
    track_pipeline: wgpu::RenderPipeline,
    actor_pipeline: wgpu::RenderPipeline,
    /// The picture other players wear. See `player_skin`.
    player_skin_bind_group: wgpu::BindGroup,
    /// The player's own arm and what is in it. Its own pipeline because
    /// its vertices are in view space rather than in the world; see
    /// `vs_held` in shader.wgsl and `HAND_DEPTH_SLICE`.
    hand_pipeline: wgpu::RenderPipeline,
    /// See `own_trunk_depth_pipeline`.
    own_trunk_depth: wgpu::RenderPipeline,
    /// See `engine::outline`.
    outline: crate::engine::outline::Pipelines,
    /// Particles: world-space quads with a real UV. See
    /// `engine::particles`.
    particle_pipeline: wgpu::RenderPipeline,
    overlay_pipeline: wgpu::RenderPipeline,
    overlay_buffer: wgpu::Buffer,
    hotbar_pipeline: wgpu::RenderPipeline,
    hotbar_buffer: wgpu::Buffer,
    /// Vertices the hotbar/UI buffer can currently hold. The buffer
    /// grows when a bigger screen needs it -- the hotbar is a few
    /// hundred vertices, but the server browser draws text as one quad
    /// per lit font pixel and runs to tens of thousands.
    hotbar_capacity: usize,
    /// How many of those vertices the last upload actually filled, which
    /// is what the draw uses. Not the length of the slice `render` was
    /// handed: on the frames where the caller says the interface has not
    /// changed, the upload is skipped, and the buffer's contents -- and
    /// this count -- are still those of the last rebuild.
    hotbar_vertex_count: u32,
    depth_view: DepthViews,
    /// The multisampled colour target the main pass draws into, resolved
    /// into the swapchain image at the end of the pass. `None` at one
    /// sample, where the pass draws straight into the swapchain as it
    /// always did. Sized with the depth buffer and rebuilt with it.
    msaa_view: Option<wgpu::TextureView>,
    /// Samples per pixel in the main pass -- the setting, cut down to
    /// what the adapter offers. Every pipeline that draws into that
    /// pass was built with this number and a pass with any other is a
    /// validation error, which is why it cannot change without
    /// rebuilding them all. See `set_msaa`, which does exactly that.
    sample_count: u32,
    /// The sample count each image the main pass resolves into was
    /// made under. See `ResolvedUnder` for why that has to be tracked.
    resolved_under: ResolvedUnder,
    /// The counts this machine will take at all, so the row can be
    /// stepped without the adapter. See `SampleSupport`.
    sample_support: SampleSupport,

    globals_buffer: wgpu::Buffer,
    globals_bind_group: wgpu::BindGroup,
    /// Kept for the shadow pipelines, which are built when the setting
    /// is switched on rather than at startup. See `set_shadows`.
    globals_bind_group_layout: wgpu::BindGroupLayout,
    /// The water's pipeline layout -- the terrain's two groups and the
    /// reflection's -- and the reflection's group (`engine::reflection`).
    water_layout: wgpu::PipelineLayout,
    reflection_layout: wgpu::BindGroupLayout,
    /// What the water mirrors, at this step and this frame size: the
    /// sky's picture, the screen's copy and the mirror, and the bind group
    /// the water reads them through. Made again with the depth buffer.
    reflection: crate::engine::reflection::Targets,
    /// See `LookPipelines::sky_dome_pipeline` and `mirror_pipelines`.
    sky_dome_pipeline: Option<wgpu::RenderPipeline>,
    mirror_pipelines: Option<(wgpu::RenderPipeline, wgpu::RenderPipeline)>,
    /// See `LookPipelines::shine_pipeline`.
    shine_pipeline: Option<wgpu::RenderPipeline>,
    /// The sun's shadow map and the pipelines that draw and read it, or
    /// `None` -- the default -- when the player has not asked for
    /// shadows. See `engine::shadow`.
    shadows: Option<crate::engine::shadow::ShadowMap>,
    /// Dropped items, other players and the hand, reading that map. Made
    /// and dropped with it; see `ModelReceivers`.
    model_receivers: Option<ModelReceivers>,
    /// What that map holds and when it has to be taken again. See
    /// `shadow::ShadowCache`; forgotten whenever the map is made again.
    shadow_cache: crate::engine::shadow::ShadowCache,
    /// Where the near picture is and when it has to be taken again
    /// (`shadow::NearCache`), and the globals its casters are drawn
    /// through: the frame's own with the near camera in `shadow_view_proj`.
    near_cache: crate::engine::shadow::NearCache,
    /// Where the player's own figure stood when the near picture last had
    /// it, world boxes: the part a stride clears it from
    /// (`Scene::own_figure_boxes`).
    own_figure_drawn: Vec<[glam::DVec3; 2]>,
    near_globals_buffer: wgpu::Buffer,
    near_globals_bind_group: wgpu::BindGroup,
    /// The same for the strips of the sun's next step
    /// (`shadow::ShadowCache`, "The next step, taken ahead"), which are drawn
    /// in the frame the picture's own patches are, through another camera.
    spare_globals_buffer: wgpu::Buffer,
    spare_globals_bind_group: wgpu::BindGroup,
    /// ...and for the strips of its near picture (`shadow::ShadowCache`,
    /// "The near picture, taken ahead"), drawn in the same frame through
    /// a third camera.
    near_spare_globals_buffer: wgpu::Buffer,
    near_spare_globals_bind_group: wgpu::BindGroup,
    /// Which shadows the player asked for. Off, Hard and Soft share one map
    /// and differ by a uniform, so only turning them on or off rebuilds
    /// anything. See `shadow::Mode`.
    shadow_mode: crate::engine::shadow::Mode,
    /// Which plants cast: `ClientSettings::plant_shadows`.
    plant_shadows: crate::engine::shadow::PlantShadows,
    /// How far the sun's shadows reach, from the settings. See
    /// `ClientSettings::shadow_distance`.
    shadow_radius: f32,
    /// Texels along each side of the sun's shadow picture
    /// (`ClientSettings::shadow_resolution`), already held to what the
    /// device can make.
    shadow_resolution: u32,
    /// The blocks round the player the fires' shadows walk, as last written
    /// into `ShadowMap::lamp_cells`: the corner and the fires, the cells
    /// themselves being on the GPU. See `engine::lamp_shadow`.
    lamp_volume: Option<crate::engine::lamp_shadow::Volume>,
    /// How many of the fires in `lamp_volume` are handed to the shader. The
    /// settings row (`lamp_shadow::FireShadows`), and the only part of the
    /// fires' shadows that moves at run time.
    fire_shadows: crate::engine::lamp_shadow::FireShadows,
    /// A chunk under `lamp_volume` has had a new mesh -- or lost one -- since
    /// it was taken: a block broken or placed, a hearth lit or put out.
    lamp_volume_stale: bool,
    texture_bind_group: wgpu::BindGroup,
    /// The same texture with the always-nearest sampler, for the flat
    /// UI. See `texture::build_ui_sampler`.
    ui_texture_bind_group: wgpu::BindGroup,
    /// The map's paper, marks and tiles: group 2 of the interface.
    map_paper: crate::engine::map_paper::MapPaper,
    /// Kept so the bind group can be rebuilt when the sampler changes.
    /// Anisotropy is a sampler property, and a sampler cannot be edited
    /// in place -- changing the setting means a new sampler and a new
    /// bind group pointing at it.
    texture_bind_group_layout: wgpu::BindGroupLayout,
    anisotropy: u16,
    /// What the surface said it could do, kept so the vsync toggle can
    /// pick from the same list the first choice was made from.
    present_modes: Vec<wgpu::PresentMode>,

    /// How long the GPU spent on the render pass. `None` where the
    /// driver has no timestamps. See `engine::gpu_timing`.
    gpu_timing: Option<crate::engine::gpu_timing::GpuTiming>,

    // --- the small sky. See `sky_blit.wgsl`. ---
    /// 1 draws the sky straight into the frame, as it always did.
    /// Anything more divides its width and height by that much.
    sky_scale: u32,
    /// The sky pipeline again, targeting the small texture: same
    /// shaders, no depth attachment, because there is no terrain in
    /// that pass to test against.
    sky_offscreen_pipeline: wgpu::RenderPipeline,
    /// Stretches the small texture over the frame, depth-tested exactly
    /// as the sky draw it stands in for.
    sky_blit_pipeline: wgpu::RenderPipeline,
    sky_blit_layout: wgpu::BindGroupLayout,
    sky_blit_sampler: wgpu::Sampler,
    /// `None` at full scale, and rebuilt on every resize.
    sky_target: Option<(wgpu::TextureView, wgpu::BindGroup)>,
    /// The heat haze's texture and pipeline, while the setting is on. See
    /// `set_heat_haze`.
    heat_haze: Option<crate::engine::haze::HazeTarget>,
    /// The sun's glare, ghosts and shafts, while the СОЛНЦЕ row is on. See
    /// `set_sun_effects`.
    sun_fx: Option<crate::engine::sun_fx::SunFxGpu>,
    /// The sky's cloud layout, kept for the glare's pipeline, which reads the
    /// deck in front of the sun (`sky.wgsl`, `vs_sun_fx`).
    cloud_layout: wgpu::BindGroupLayout,
    /// The volume's picture and its group (`engine::clouds`), where the
    /// volume is drawn; made again with the frame's size.
    cloud_volume: Option<crate::engine::clouds::CloudVolume>,
    /// The march into it, compiled with the sky for the lighting step.
    cloud_march_pipeline: Option<crate::engine::clouds::CloudPipelines>,
    cloud_layouts: crate::engine::clouds::CloudLayouts,
    /// The adapter's backend, which (with the lighting step) decides the
    /// cloud path: GLES draws the deck (`clouds::path_for`).
    backend: wgpu::Backend,

    /// The overlay's geometry, rebuilt every frame into a buffer that
    /// persists. Two quads most frames; a `Vec` returned by value was a
    /// heap allocation per frame for sixty-four vertices.
    overlay_scratch: Vec<OverlayVertex>,
    /// The `(loading, aspect, hurt)` the overlay buffer currently holds,
    /// as bits so it can be compared exactly. In the steady state --
    /// no loading screen, no damage -- the crosshair is identical every
    /// frame, and rebuilding plus re-uploading it was pure waste on
    /// 100% of frames.
    overlay_key: Option<(Option<u32>, u32, u32)>,

    /// The terrain, in two shared buffers. See `engine::arena`.
    arena: crate::engine::arena::Arena,
    /// Every chunk that has geometry on the GPU.
    ///
    /// Owned here rather than by the frame loop because each entry holds
    /// space in the arena that has to be given back. With the map
    /// private, the only ways to remove one are `drop_chunk_mesh` and
    /// `clear_chunk_meshes`, and both return the space -- there is no
    /// spelling of "forget a chunk" that leaks.
    chunk_meshes: HashMap<ChunkPos, GpuMesh>,
    /// Each meshed column's sections (`sections::SectionIndex`) and what
    /// the last walk from the eye made of them. Beside `chunk_meshes`
    /// rather than inside `GpuMesh`, which a dozen offscreen tools build
    /// by hand and which none of them needs this for.
    chunk_sections: HashMap<ChunkPos, ColumnSections>,
    section_walk: crate::engine::sections::Walk,
    /// The eye's chunk and section when the walk last ran, whether a mesh
    /// has come or gone since, and how many frames ago it ran.
    walked_from: Option<(ChunkPos, i32)>,
    sections_changed: bool,
    /// A mesh came or went in the eye's chunk or one beside it -- the
    /// player dug, built or opened something -- which is walked over on
    /// the next frame rather than the twentieth.
    changed_near_eye: bool,
    frames_since_walk: u32,

    pub textures: TextureManager,
    pub draw_calls_last_frame: u32,
    /// Indices the solid pass sent last frame, after the groups looking
    /// away were left out. See `solid_ranges_facing`.
    pub solid_indices_last_frame: u32,
    /// The same count before `solid_ranges_facing` had its say.
    pub solid_indices_in_view_last_frame: u32,
    /// Indices the cut-out pass sent last frame: the leaves, the grass and
    /// the loose stones' thickness.
    ///
    /// **Counted because the F3 line's `tris=` never included them and the
    /// pass they are in was the largest in the frame.** Finding that out
    /// took an evening of turning settings off one at a time
    /// (`lod::StoneDetail`); it should take one line of the console now.
    pub cutout_indices_last_frame: u32,
    pub chunks_culled_last_frame: usize,
    /// How many times the section walk has run since the renderer was
    /// made, and the milliseconds all of them took -- on the `[F3]` line,
    /// because the walk is the one part of the section cull that costs
    /// the main thread, and whether it runs once a second or every frame
    /// is the whole of its price. See `update_section_walk`.
    pub section_walks: u32,
    /// How many times the sun's shadow pictures have been taken since the
    /// start, the main one and the near one (`shadow::ShadowCache`,
    /// `shadow::NearCache`): the `[F3]` line's `shadow pictures/s`. The near
    /// pass carries no GPU marks of its own, so its cost hides in `wait`,
    /// and a count is the only way to see how often it is paid.
    pub shadow_pictures: (u32, u32),
    pub section_walk_ms: f32,
    /// How long the last frame spent recording draws, and how long it
    /// then spent handing them over. Split because they answer different
    /// questions: the first is work this code does, the second is mostly
    /// waiting for the GPU, and a frame that is short on the first and
    /// long on the second is one that no amount of CPU work will speed
    /// up. Read by the F3 panel.
    pub encode_time_last_frame: std::time::Duration,
    pub present_time_last_frame: std::time::Duration,
    /// How long the frame waited for a swapchain image to draw into.
    ///
    /// Kept apart from the recording it sits in the middle of, because
    /// the two mean opposite things. Recording is work; this is the
    /// frame rate being handed back by the GPU -- when the card is
    /// behind, `get_current_texture` is where the CPU stands and waits,
    /// and counting that as "encoding" makes a GPU-bound frame look like
    /// a CPU-bound one.
    pub acquire_time_last_frame: std::time::Duration,
}

/// Everything one frame draws that is not the world's own chunks.
///
/// One argument rather than nine. They arrive together, they are built
/// together by the frame that is about to be drawn, and passing them as
/// a run of nine positional `Option<&DynamicMesh>` meant the only thing
/// standing between "the player's arm" and "the rain" was remembering
/// which came first.
#[derive(Default, Clone, Copy)]
pub struct Scene<'a> {
    pub actor_mesh: Option<&'a DynamicMesh>,
    /// The faces of what the crosshair is on, for the outline round its
    /// silhouette (`engine::outline`), in `outline::OutlineVertex`es.
    pub outline_mesh: Option<&'a DynamicMesh>,
    /// What casts a player's shadow: everybody's whole figure, the player's
    /// own included, and nothing else of `actor_mesh`. Drawn only into the
    /// shadow map, so with the shadows off it is never read.
    pub figure_shadow_mesh: Option<&'a DynamicMesh>,
    /// Whether the other figures in `figure_shadow_mesh` -- everybody's but
    /// the player's own -- are not what they were a build ago: a figure that
    /// moves is a moving caster as an animal is, and the shadow picture is
    /// retaken for it. See `frame::scene::FigureWatch`.
    pub figures_moved: bool,
    /// Whether the player's own figure, the last part of
    /// `figure_shadow_mesh`, moved -- counted apart from everybody else's,
    /// because only the near shadow picture has to follow it
    /// (`shadow::NearCache::figure_due`).
    pub own_figure_moved: bool,
    /// How far the player's own figure moved at that build, in blocks: the
    /// most any corner of it moved (`frame::scene::FigureShift`). A breath
    /// is a thousandth of a block a frame, a stride or a swing tens of
    /// them, and only the second is followed on every frame
    /// (`shadow::NearCache::figure_due`).
    pub own_figure_shift: f32,
    /// Whether the player's own figure is in `figure_shadow_mesh` at all:
    /// what keeps the hand out of the sun's map (`hand_reads_the_sun`).
    pub own_figure_casts: bool,
    pub entity_mesh: Option<&'a DynamicMesh>,
    /// Whether `entity_mesh` is not what it was a build ago -- the same
    /// question `figures_moved` asks of the figures, and for the same
    /// picture. See `frame::scene::FigureWatch`.
    pub entities_moved: bool,
    /// **Where the moving casters stand**, a box each (`shadow::caster_boxes`),
    /// frame-relative as the meshes are built: the animals, the falling
    /// blocks and the figures, everyone's. `None` where nobody worked them
    /// out -- a tool -- and then a moving caster retakes the whole picture.
    pub mover_boxes: Option<&'a [[Vec3; 2]]>,
    /// The same for the player's own figure alone: what the near picture
    /// retakes for its stride (`shadow::NearCache::figure_due`).
    pub own_figure_boxes: Option<&'a [[Vec3; 2]]>,
    pub item_mesh: Option<&'a DynamicMesh>,
    pub break_mesh: Option<&'a DynamicMesh>,
    /// The prints in the ground (`engine::tracks`), in their own vertex
    /// format.
    pub track_mesh: Option<&'a DynamicMesh>,
    /// Rain, chips and sparks. Its own pipeline; see `particle_pipeline`.
    pub particle_mesh: Option<&'a DynamicMesh>,
    /// How many of `particle_mesh`'s indices, from its start, are on the
    /// other side of a water surface from the eye. Those are drawn before
    /// the water and the rest after it. See
    /// `Particles::behind_water_first`.
    pub particles_behind_water: u32,
    /// The player's own arm, in view space. Empty whenever the hand
    /// should not be seen -- see `logic::hand`.
    pub hand_mesh: Option<&'a DynamicMesh>,
    /// The player's own arms, reaching for what the hand holds: actor
    /// geometry in the world, drawn in the hand's slice of the depth range
    /// so a wall cuts neither (`OwnBody::build_hands_into`).
    pub arms_mesh: Option<&'a DynamicMesh>,
    /// What the arms' right fist holds (`OwnBody::build_hands_into`): a
    /// block or a model in the terrain's format, and a tool in the dropped
    /// items'. In the hand's slice with the arms.
    pub own_held_mesh: Option<&'a DynamicMesh>,
    pub own_item_mesh: Option<&'a DynamicMesh>,
    /// The eye's own torso and legs as `OwnBody::build_into` draws them into
    /// the world, again, laid into the hand's slice as depth alone before the
    /// arms (`own_trunk_depth_pipeline`).
    pub own_trunk_mesh: Option<&'a DynamicMesh>,
    pub loading: Option<f32>,
    pub hotbar: &'a [HotbarVertex],
    /// Whether `hotbar` was rebuilt since the last upload. The
    /// interface is only rebuilt when something on it changed -- see
    /// the UI key in `main` -- so most frames hand over the identical
    /// vertices, and re-uploading them is a memcpy of tens (menus:
    /// hundreds) of kilobytes for nothing.
    pub ui_changed: bool,
}

/// A swapchain image, waited for and not yet drawn into.
///
/// A type rather than a bare `SurfaceTexture` so the order cannot be got
/// wrong by accident: `render` takes one of these and there is only one
/// way to make one, which is to call `acquire` -- and calling `acquire`
/// is what puts the wait at the top of the frame where it belongs.
pub struct Frame(FrameTarget);

/// What a frame is drawn into: the swapchain's image, or -- for the
/// headless renderer of the frame bench (`GraphicsState::headless`) -- a
/// texture of the window's size that nobody presents.
enum FrameTarget {
    Surface(wgpu::SurfaceTexture),
    #[cfg_attr(not(test), allow(dead_code))]
    Offscreen(wgpu::Texture),
}

impl FrameTarget {
    fn texture(&self) -> &wgpu::Texture {
        match self {
            FrameTarget::Surface(output) => &output.texture,
            FrameTarget::Offscreen(texture) => texture,
        }
    }

    fn present(self) {
        if let FrameTarget::Surface(output) = self {
            output.present();
        }
    }
}

/// The depth format, re-exported here because this file is where every
/// attachment and every pipeline that uses it is written.
///
/// It is a function and not a constant since `PRIMITIVE_OPT_DEPTH16`: see
/// `engine::opt::depth_format` for what the smaller buffer buys on a
/// tile-based GPU and what it costs a decal.
use crate::engine::opt::depth_format;

/// Which instance a chunk's draw reads its offset from.
///
/// The chunk's place in `draw_order`, which every pass walks in the same
/// order -- so one upload serves all four of them. A function rather
/// than the expression written out four times, because the day the two
/// stop agreeing is the day chunks are drawn at each other's positions
/// and nothing says so.
#[inline]
fn instance(slot: usize) -> std::ops::Range<u32> {
    slot as u32..slot as u32 + 1
}

/// The most chunks one frame will draw.
///
/// A render distance of 32 is 65x65 chunks, which is 4225; this is
/// comfortably past that and costs 128 KiB of buffer either way.
const MAX_CHUNK_DRAWS: usize = 8192;

/// One sub-draw of a `multi_draw_indexed_indirect`, in the layout every
/// backend agrees on.
///
/// Written by hand rather than taken from a helper crate because it is
/// five numbers with a fixed meaning: how many indices, how many
/// instances, where the indices start, what to add to each of them, and
/// which instance to start at. The last one is why
/// `INDIRECT_FIRST_INSTANCE` is asked for -- the chunk's offset into the
/// world is an instance attribute, so a sub-draw that cannot choose its
/// instance cannot say which chunk it is.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct IndirectDraw {
    index_count: u32,
    instance_count: u32,
    first_index: u32,
    base_vertex: i32,
    first_instance: u32,
}

/// A handful of index ranges of one chunk, on the stack.
///
/// The solid pass asks for these once per chunk per frame, and a `Vec`
/// there is an allocation per chunk per frame for a list that never
/// has more than eight entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Ranges {
    list: [(u32, u32); Ranges::MAX],
    len: usize,
}

impl Ranges {
    /// Eight groups can come out of `solid_ranges_facing` -- the seven
    /// of `solid_groups` and the far leaves -- so eight pieces is the
    /// most there can be, and the joining below makes it far fewer.
    const MAX: usize = 8;

    fn new() -> Self {
        Self { list: [(0, 0); Self::MAX], len: 0 }
    }

    /// Adds a range, joining it on to the previous one when they touch:
    /// two adjacent groups that are both drawn are one draw, not two.
    fn push(&mut self, from: u32, to: u32) {
        if to <= from {
            return;
        }
        if self.len > 0 && self.list[self.len - 1].1 == from {
            self.list[self.len - 1].1 = to;
            return;
        }
        self.list[self.len] = (from, to);
        self.len += 1;
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.list[..self.len].iter().copied()
    }
}

/// The indices of one chunk the cut-out pass draws, given where its
/// solid range ends, where the bare crowns' planes start in its leaf range,
/// where its leaf and sprite ranges end, whether its leaves were built
/// solid, and whether its sprites are inside the player's detail distance.
///
/// **A chunk built with solid leaves sends none of its cubes here**: they
/// went out with the solid pass (`solid_ranges_facing`'s `leaves_end`), and
/// a shell cut out would show sky through a hollow tree. Its bare crowns'
/// planes still come, at the end of the leaf range (`MeshBuffers::twig_from`)
/// -- a plane of twigs drawn solid is a grey-brown board -- and so do its
/// sprites, since a tuft of grass cannot be drawn without its holes. One
/// function, used by `render` and by the offscreen tools, so a picture
/// taken to judge the canopy is taken on the frame's own rule.
pub(crate) fn cutout_range(
    (solid_indices, twig_from, leaf_end, sprite_end): (u32, u32, u32, u32),
    leaves_solid: bool,
    sprites_in_reach: bool,
) -> std::ops::Range<u32> {
    let from = if leaves_solid { twig_from } else { solid_indices };
    let to = if sprites_in_reach { sprite_end } else { leaf_end };
    from..to.max(from)
}

/// The pieces of one chunk's solid range that the camera can see at
/// all, relative to the chunk's first index.
///
/// **Half of the terrain's vertices look away from the camera, and the
/// GPU was shading every one of them before throwing them out.** Back
/// face culling happens *after* the vertex shader: the four corners of
/// a quad are fetched, transformed and assembled into triangles, and
/// only then does the rasteriser notice the winding and drop it. On a
/// chunk east of the camera every east-looking face is such a quad,
/// and at a render distance of twenty-four the solid pass was measured
/// to be vertex-bound, not pixel-bound: the T-junction split added
/// quads and cost frames at the same pixel count, and the earlier
/// shader experiments -- sixteen anisotropic taps for the price of one,
/// a branch around the tint that measured as noise -- all said the
/// fragment shader was not what the pass was waiting on.
///
/// So the mesher files each cube face under its direction
/// (`mesh::MeshBuffers::solid_groups`) and this decides, per chunk, which
/// groups to send. The rule is exactly the rasteriser's own: a face
/// whose outward normal is +X on the plane x = p is a back face from
/// every eye with x <= p, and every +X face of a chunk lies on a plane
/// at or beyond the chunk's western edge, so if the eye is not east of
/// that edge none of them can be seen. Nothing on screen changes; the
/// same test that used to run per triangle now runs per group. The
/// chunk's own column runs the full height of the world, so the +Y and
/// -Y groups only drop out when the camera is above the top or below
/// the bottom of it -- which is the honest answer, not a shortcoming.
///
/// **The vertical pair are tested against the faces themselves**, and
/// that is the second half of this. The x and z slabs are the chunk's
/// own sixteen blocks, which is exact; the y slab was the whole
/// sixty-four-block column of the world, so the up and down groups
/// passed the test from everywhere and were sent every frame. A chunk
/// of ordinary ground is 47% upward faces and 12% downward ones, and a
/// player standing on the surface can see none of the downward ones at
/// all -- every one of them was fetched, transformed and dropped by the
/// rasteriser for the winding. `vertical` is the plane those faces
/// really sit on (`mesh::MeshBuffers::up_faces_from`), and against it
/// the same test finally fires: measured over a 7x7 ring of chunks of
/// seed 4242 with the eye at head height, the rule went from sending
/// 83% of the terrain to sending 72%.
///
/// **And it bought no frame time on the desk it was measured on, which
/// is written down rather than dressed up.** Seed 4242, standing at
/// spawn, 1280x720 on a GTX 1050 Ti: looking down the coast the solid
/// pass sends 371k triangles before and 314k after -- 15% fewer -- and
/// takes 0.618 ms against 0.613, which is noise. Looking inland it is
/// 1401k against 1347k and 1.926 ms against 1.916.
///
/// The reason is the same measurement from the other side, and it is
/// worth more than the change is: ten times the pixels (0.2 Mpx to 2.1)
/// moves this pass by 19%, so it is not filling. What it is doing is
/// *rasterising*, and at this render distance the terrain is 1.35
/// million triangles behind 0.9 million pixels -- the average one is
/// smaller than a pixel and costs a whole 2x2 fragment quad whatever
/// its size. The triangles this rule removes are the back-facing ones,
/// which never reached that part of the pipeline; what would actually
/// move the number is *fewer and larger* triangles at range, which is a
/// level-of-detail scheme and a project rather than a rule.
///
/// Kept anyway, because it is strictly less work handed to the card and
/// the cost of it is a couple of extra sub-draws in a list that was
/// being built regardless -- and because a tile-based mobile GPU pays
/// for vertex work up front, in the binning pass, where a back-facing
/// quad is not nearly so free. That last part is reasoning and not a
/// measurement, and is labelled as such.
///
/// `leaves_end` is the far-leaf trick from `render`: a chunk meshed with
/// solid crowns (`mesh::MeshBuffers::leaves_solid`) sends its leaves
/// through the solid pipeline in the same draw as its terrain, and they
/// follow the last group directly in the index buffer, so they join on to
/// it here.
pub(crate) fn solid_ranges_facing(
    eye: [f32; 3],
    chunk_min: [f32; 3],
    groups: &[u32; 7],
    vertical: (f32, f32),
    leaves_end: Option<u32>,
) -> Ranges {
    solid_ranges_facing_within(eye, chunk_min, groups, vertical, leaves_end, None)
}

/// `solid_ranges_facing`, with each direction group cut down to the run
/// a column shown over only some of its sections has to draw
/// (`sections::SectionIndex::window`). `None` is the whole group. The
/// models' group and the far leaves are never cut: they are not sorted
/// by section, and they are a few hundred indices a column.
pub(crate) fn solid_ranges_facing_within(
    eye: [f32; 3],
    chunk_min: [f32; 3],
    groups: &[u32; 7],
    vertical: (f32, f32),
    leaves_end: Option<u32>,
    window: Option<&[(u32, u32); 6]>,
) -> Ranges {
    use primitive_shared::types::{CHUNK_SIZE_X, CHUNK_SIZE_Z};
    let mut ranges = Ranges::new();
    // Racks, models, anything not a cube face: from no one direction.
    ranges.push(0, groups[0]);
    for (face, (axis, sign)) in crate::engine::mesh::FACE_OUTWARD.iter().enumerate() {
        let seen = match (*axis, *sign > 0) {
            // Up and down, against the faces' own planes.
            (1, true) => eye[1] > vertical.0,
            (1, false) => eye[1] < vertical.1,
            // East and west, north and south, against the chunk's own
            // slab -- which for those axes is the whole of it.
            (axis, true) => eye[axis] > chunk_min[axis],
            (axis, false) => {
                let size = if axis == 0 { CHUNK_SIZE_X } else { CHUNK_SIZE_Z } as f32;
                eye[axis] < chunk_min[axis] + size
            }
        };
        if seen {
            let (from, to) = match window {
                Some(window) => window[face],
                None => (groups[face], groups[face + 1]),
            };
            ranges.push(from, to);
        }
    }
    if let Some(end) = leaves_end {
        ranges.push(groups[6], end);
    }
    ranges
}

/// **One call for a thousand chunks, if the machine allows it.**
///
/// The terrain is already in one arena with one bind, so the only thing
/// left costing per chunk is the call itself -- and at a render distance
/// of twenty-four that is thirteen hundred of them per frame. Handing
/// the driver a buffer of sub-draws instead is one call per pass and the
/// same triangles.
///
/// **On this desktop it bought nothing, and that is written down rather
/// than deleted.** Benchmarked on a GTX 1050 Ti at that distance, the
/// solid pass going from six hundred and twelve calls to one moved the
/// GPU from 1.97 ms to 1.98 and the pass itself from 1.33 ms to 1.32 --
/// noise. The call overhead a driver charges on a desktop is simply not
/// where this frame goes; the fragments are. It is kept because the
/// same six hundred calls on a phone are charged by a different driver
/// at a different price, and because it costs one upload of a list that
/// was already being walked.
///
/// Both features or neither. `MULTI_DRAW_INDIRECT` without
/// `INDIRECT_FIRST_INSTANCE` cannot set the instance a sub-draw starts
/// at, and this renderer needs exactly that; asking for the pair and
/// falling back to the loop when they are missing is simpler than a
/// half-way path nobody can test.
fn multi_draw_features(adapter: &wgpu::Adapter) -> wgpu::Features {
    let wanted = wgpu::Features::MULTI_DRAW_INDIRECT | wgpu::Features::INDIRECT_FIRST_INSTANCE;
    if adapter.features().contains(wanted) {
        wanted
    } else {
        wgpu::Features::empty()
    }
}

// The limits the device is made with, and the larger-of rule under them,
// are the engine's (`bad_engine_render::device`): a test device and the
// game's have to ask for the same, and the engine makes the test one.
pub(crate) use bad_engine_render::device::terrain_limits;

/// The feature that makes the adapter's *reported* sample counts the
/// ones a texture may actually be created at.
///
/// Without it wgpu holds the device to the WebGPU guarantee -- one and
/// four samples, nothing else -- whatever `get_texture_format_features`
/// says the card can do. `msaa = 2` on a GTX 1050 Ti was exactly that:
/// the flags promised 2 and 8, the sample count was chosen from the
/// flags, and the depth texture failed validation before the first
/// frame ("Sample count 2 is not supported by format Depth32Float on
/// this device"), taking the game down with the settings file already
/// saying 2. Asked for where it exists; where it does not,
/// `choose_sample_count` is told so and stays within the guarantee.
fn format_feature_features(adapter: &wgpu::Adapter) -> wgpu::Features {
    let wanted = wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES;
    if adapter.features().contains(wanted) {
        wanted
    } else {
        wgpu::Features::empty()
    }
}

/// The slice of the depth buffer the first-person hand is drawn into.
///
/// **This is the answer to "why does the hand not sink into the wall".**
/// A view model sits ten to fifty centimetres from the eye, which is
/// nearer than most of what the player can walk up to -- so drawn with
/// the world's own depth values it is sliced in half by every doorway
/// and buried by every block the player stands against.
///
/// Three ways out were considered.
///
///   * *Depth test off.* One line, and wrong: with no test among its own
///     fragments the arm shows through the item it is holding, and the
///     back of a swung tool draws over its front.
///   * *A second render pass with the depth buffer cleared.* The usual
///     answer, and the one this would have used if the frame were not
///     already one pass with the GPU's own timestamps written at its
///     boundaries. Splitting it would cost the frame its measurement and
///     an extra load/store of a full-screen depth attachment, to buy
///     nothing this does not.
///   * *This.* The viewport's depth range is narrowed to the first few
///     percent of the buffer for the hand's draw and put back
///     afterwards. Every hand fragment therefore lands nearer than
///     anything the world can have written -- the world's near plane is
///     five centimetres, and a wall would have to be within about five
///     and a quarter to reach this far in -- while inside the slice the
///     hand tests and writes against itself exactly as normal geometry
///     does. One extra `set_viewport` per frame, no extra pass, and the
///     self-occlusion comes out right for free.
///
/// Five percent rather than one: the slice has to hold the hand's whole
/// depth range with enough resolution left that the item does not z-fight
/// the arm. A 32-bit depth buffer has plenty to spare either way.
const HAND_DEPTH_SLICE: f32 = 0.05;

/// **Whether the view model reads the sun's shadow map**: only while the
/// player's own figure is not in it.
///
/// "На удочке мерцает свет". The hand -- which, with the first-person body
/// on, draws only the rod and a raised shield -- looks its shadow up at one
/// point for the whole of it, under the eye (`HELD_BELOW_EYE` in
/// shader.wgsl), and the eye's own figure is stood back under the eye and
/// casts into the same map (`OwnBody::build_shadow_into`). With the sun low
/// behind the player that point is in the figure's own shadow, and as the
/// look turns the figure comes round after it (`player_pose::Animator`):
/// photographed through the real pipeline at an afternoon sun, the whole rod
/// went from 75 to 100 in mean brightness between two frames of a slow turn
/// of two degrees (`the_rod_and_the_dug_plants_at_every_look`), and at the
/// edge the breathing figure, retaken into the near picture every frame,
/// flipped it back and forth. The arms holding things were taken out of the
/// map for the same figure (the arms' pass); the rod is held by the same
/// fist, so it is lit as the arm is -- by the light word, where the player
/// stands. Weighed:
///
/// * *The lookup moved a body's width towards the sun*, past the figure: a
///   wall within that width is then missed too, and a figure leaning or
///   riding is wider than any width chosen.
/// * *The figure left out of the near picture*: then nobody's own shadow
///   falls at their feet, which is the reason the figure casts.
/// * **Out of the map while the figure is in it** (chosen): without the
///   first-person body nothing of the player is in the map, and a barrel
///   held at the edge of a wall's shadow still goes into it as it did.
pub(crate) fn hand_reads_the_sun(own_figure_casts: bool) -> bool {
    !own_figure_casts
}

/// Vertical field of view for the hand's own projection, in radians.
///
/// Narrower than the world's, and fixed rather than following the
/// player's FOV setting. A view model rendered at 90 or 110 degrees is
/// stretched and skewed towards the corner it sits in -- the wide angle
/// that makes the world feel fast makes anything near the lens look
/// wrong -- and pinning it here means the hand looks the same to every
/// player whatever they have the slider on.
pub(crate) const HAND_FOV_Y: f32 = 70.0 * std::f32::consts::PI / 180.0;

/// The picture other players wear, as a bind group ready for the actor
/// pass.
///
/// ## Why this is not in the block atlas
///
/// The block array is capped at 256 layers by the oldest card this game
/// supports, and a terrain vertex addresses a layer in eight bits. A
/// player needs a *face*: eyes on the front of the head, hair on the
/// sides and the back, a tunic on the chest and bare skin on the
/// forearms. On the terrain path that is one whole picture per face --
/// ten layers of a budget with sixty left in it -- and it still could
/// not put an eye anywhere but in the middle of a face, because a
/// terrain vertex carries its texture coordinate in two bits.
///
/// One sheet with real UVs costs zero atlas layers and one binding, and
/// the actor pass already had a shader of its own. What it costs is a
/// second texture path, which is why it is one small function and not a
/// system: load a picture, make its mips, hand it over.
///
/// ## Mips are made here, on the processor
///
/// A skin seen from thirty metres is a dozen pixels tall, and without a
/// mip chain that is a field of sparkling noise -- the same shimmer
/// `crisp_uv` and the anisotropic sampler exist to remove from terrain.
/// Built with a box filter on the CPU because there are eleven of them
/// at 64x32 and doing it on the GPU would mean a blit pipeline and a
/// pass, for a picture that is loaded once.
///
/// The cost is that a deep mip blends across the boundaries between the
/// rectangles of the net -- the arm's front bleeds into its side. That
/// only happens at the levels where the whole figure is a few pixels
/// across, where the alternative is the sparkle, and it is the same
/// trade every atlas in the game makes.
fn player_skin(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    assets_dir: &Path,
    sampler: &wgpu::Sampler,
    layout: &wgpu::BindGroupLayout,
    atlas: crate::engine::texture::AtlasSplit,
) -> wgpu::BindGroup {
    // **Every skin and the garments' pictures, as the layers of one array**
    // (`player_model::SKINS`, `GARMENT_FILES`): a figure says which it wears
    // in its vertices (`SKIN_LAYER_SHIFT`), so eight people in eight skins
    // are one draw, as one person was.
    let files: Vec<&str> = crate::logic::player_model::SKIN_FILES
        .iter()
        .copied()
        .chain(crate::logic::player_model::GARMENT_FILES.iter().copied())
        .chain(crate::logic::player_model::BARE_FILES.iter().copied())
        .collect();
    let pictures: Vec<image::RgbaImage> = files
        .iter()
        .map(|file| {
            let path = assets_dir.join("textures").join(file);
            // A file on disk wins over the built-in copy, the same way a
            // block texture does -- the whole of the resource-pack story.
            let loaded = if path.is_file() { image::open(&path).map(|img| img.to_rgba8()).ok() } else { None };
            loaded
                .or_else(|| crate::embedded::texture(file).and_then(|bytes| image::load_from_memory(bytes).ok()).map(|img| img.to_rgba8()))
                .unwrap_or_else(|| {
                    eprintln!("warning: no player skin ({file}); a figure in it will be blank");
                    // Not transparent and not black: a missing skin has to
                    // look like a missing skin rather than like a lighting bug.
                    image::RgbaImage::from_pixel(64, 32, image::Rgba([255, 0, 255, 255]))
                })
        })
        .collect();
    // One size for the array: the first picture's, and any other drawn to
    // another size by a resource pack is fitted to it rather than refused.
    let (width, height) = (pictures[0].width().max(1), pictures[0].height().max(1));
    let pictures: Vec<image::RgbaImage> = pictures
        .into_iter()
        .map(|picture| {
            if picture.dimensions() == (width, height) {
                picture
            } else {
                image::imageops::resize(&picture, width, height, image::imageops::FilterType::Nearest)
            }
        })
        .collect();
    let mip_level_count = 32 - width.max(height).leading_zeros();
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("player skins"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: pictures.len() as u32 },
        mip_level_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });

    for (layer, picture) in pictures.into_iter().enumerate() {
        let mut level = picture;
        for mip in 0..mip_level_count {
            queue.write_texture(
                wgpu::ImageCopyTexture {
                    texture: &texture,
                    mip_level: mip,
                    origin: wgpu::Origin3d { x: 0, y: 0, z: layer as u32 },
                    aspect: wgpu::TextureAspect::All,
                },
                &level,
                wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(level.width() * 4),
                    rows_per_image: Some(level.height()),
                },
                wgpu::Extent3d { width: level.width(), height: level.height(), depth_or_array_layers: 1 },
            );
            if mip + 1 < mip_level_count {
                level = image::imageops::resize(
                    &level,
                    (level.width() / 2).max(1),
                    (level.height() / 2).max(1),
                    image::imageops::FilterType::Triangle,
                );
            }
        }
    }

    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        label: Some("player skin view"),
        // Arrayed, with one layer, so this can share the chunk pass's
        // bind group layout -- and so a second skin is a layer rather
        // than a second binding.
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });

    // The skins in every one of the atlas's slots when the atlas is split:
    // the layout is shared, so the group has to fill it, and a skin is read
    // at a layer under nine, which is always in the first array.
    let views = vec![&view; atlas.arrays as usize];
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("player skin bind group"),
        layout,
        entries: &atlas.bind_entries(&views, sampler),
    })
}

impl GraphicsState {
    /// Builds the renderer against whatever the platform gave it to draw
    /// into.
    ///
    /// `target` is generic rather than a winit window because the
    /// renderer has no business knowing which library opened the
    /// window -- it needs a handle wgpu can make a surface from, and
    /// every backend has one. `size` comes in beside it because a raw
    /// handle cannot be asked how big it is; the platform knows, and
    /// says.
    ///
    /// The graphics settings arrive one by one rather than as a
    /// `ClientSettings`, and deliberately: this takes the four that
    /// have to be known *while the device and the pipelines are being
    /// built* -- a sample count is baked into every pipeline, a
    /// lighting step is compiled into the shader, and the resolution
    /// decides how big the first swapchain is. Everything else the
    /// player can change is applied afterwards through a setter, and
    /// taking the whole settings struct here would hide which of the
    /// two kinds a new setting is.
    #[allow(clippy::too_many_arguments)]
    pub async fn new(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        size: crate::platform::Size,
        assets_dir: &Path,
        vsync: bool,
        anisotropy: u16,
        msaa: u32,
        // `None` is the automatic choice, and it is resolved here
        // rather than by the caller because here is the first place
        // that knows how big the window turned out to be -- on Android
        // nobody knows that until the activity hands one over.
        resolution_scale: Option<f32>,
        // Compiled in from the start rather than switched to after, so a
        // desktop that opens on Balanced compiles its shaders once.
        lighting: crate::engine::lighting::Quality,
    ) -> anyhow::Result<Self> {
        Self::build(Some(target.into()), size, assets_dir, vsync, anisotropy, msaa, resolution_scale, lighting).await
    }

    /// **The whole renderer with no window under it**, for the frame bench
    /// (`frame_bench`): every pass, every pipeline and the GPU's own
    /// timestamps, drawing into a texture that `acquire_offscreen` hands
    /// out instead of a swapchain image.
    ///
    /// It exists because the owner's rule is that an agent never opens the
    /// game's window, and every other way of timing a pass -- `draw_scene`
    /// and the repros -- rebuilds the passes beside `render` rather than
    /// running it, so a cost that lives in `render` itself (the culling, the
    /// sub-draw lists, the binds, the encode) was measured nowhere.
    ///
    /// Rejected: a hidden window. It is still a window -- it takes the
    /// focus on some desktops and a taskbar slot on all of them -- and
    /// the swapchain it brings is the one part of the frame a bench
    /// should not be waiting on.
    #[cfg(test)]
    pub(crate) async fn headless(
        size: crate::platform::Size,
        assets_dir: &Path,
        anisotropy: u16,
        msaa: u32,
        lighting: crate::engine::lighting::Quality,
    ) -> anyhow::Result<Self> {
        Self::build(None, size, assets_dir, false, anisotropy, msaa, Some(1.0), lighting).await
    }

    #[allow(clippy::too_many_arguments)]
    async fn build(
        target: Option<wgpu::SurfaceTarget<'static>>,
        size: crate::platform::Size,
        assets_dir: &Path,
        vsync: bool,
        anisotropy: u16,
        msaa: u32,
        resolution_scale: Option<f32>,
        lighting: crate::engine::lighting::Quality,
    ) -> anyhow::Result<Self> {
        // **The environment before the settings, for the two settings a
        // device under test has to be asked about without a menu tap.**
        // A player who sets neither variable gets their own settings
        // unchanged; a phone gets the same build asked two different
        // questions. See `engine::opt`, and `announce` for the line that
        // says on the face of a logcat which build a measurement came
        // from.
        crate::engine::opt::announce();
        let anisotropy = crate::engine::opt::anisotropy(anisotropy);
        let resolution_scale = crate::engine::opt::resolution_scale(resolution_scale);

        let size = size.non_zero();
        let resolution_setting = resolution_scale;
        let drawn = render_size(size, scale_for(resolution_setting, size));

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            // Everything the machine has. On Android that is Vulkan on
            // anything modern and GLES on anything not; on the desktop
            // it is whatever the driver prefers. Naming them would mean
            // maintaining a list of which platform has what, which is
            // wgpu's job and not this game's.
            backends: wgpu::Backends::all(),
            // Never the shader's source in the SPIR-V: see `instance_flags`.
            flags: crate::engine::instance_flags(),
            ..Default::default()
        });

        let surface = match target {
            Some(target) => Some(instance.create_surface(target)?),
            None => None,
        };

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: surface.as_ref(),
                force_fallback_adapter: false,
            })
            .await
            .ok_or_else(|| anyhow::anyhow!("no compatible wgpu adapter found"))?;

        let info = adapter.get_info();
        let adapter_lines = vec![
            format!("gpu {} ({:?})", info.name, info.device_type),
            format!("backend {:?}   driver {} {}", info.backend, info.driver, info.driver_info),
            format!("vendor {:#06x}   device {:#06x}", info.vendor, info.device),
            format!(
                "texture array layers {}   texture side {}",
                adapter.limits().max_texture_array_layers,
                adapter.limits().max_texture_dimension_2d
            ),
        ];
        // **The array depth belongs on this line, not in a guess.**
        // How many texture layers a machine allows is the ceiling the
        // atlas lives under, and on Android it is the difference between
        // a Vulkan driver (2048 guaranteed, one array) and a GLES one
        // (256, which splits the atlas; see `texture::AtlasSplit` and the
        // `textures:` line that follows). A phone cannot be driven
        // and its settings cannot be read back on a device that refuses
        // `run-as`, so the number has to arrive in the log or it cannot
        // be known at all -- `adb logcat -s Primitive:*`.
        println!(
            "gpu: {} ({:?}, {:?}) texture array layers: {}",
            info.name,
            info.device_type,
            info.backend,
            adapter.limits().max_texture_array_layers
        );

        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("Primitive device"),
                    // Only what the adapter actually offers, so a
                    // driver without timestamps still gets a device.
                    required_features: crate::engine::gpu_timing::GpuTiming::wanted(&adapter)
                        | multi_draw_features(&adapter)
                        | format_feature_features(&adapter),
                    required_limits: terrain_limits(&adapter),
                },
                None,
            )
            .await?;

        // Before the device is moved into the struct.
        let gpu_timing = crate::engine::gpu_timing::GpuTiming::new(&device, &queue);

        // The terrain arena's ceiling, said out loud at startup. This
        // is the number the game used to die against without ever
        // naming it -- see `terrain_limits` -- and on a machine where a
        // far view stops drawing it is the first thing to look at.
        println!(
            "terrain arena: up to {} MB a buffer",
            crate::engine::arena::ceiling(&device) / (1024 * 1024)
        );

        // Headless (`headless`), what this machine's swapchain offers when
        // there is one: an sRGB eight-bit target, so the bench draws the
        // pixels the window would.
        let surface_caps = match &surface {
            Some(surface) => surface.get_capabilities(&adapter),
            None => wgpu::SurfaceCapabilities {
                formats: vec![wgpu::TextureFormat::Bgra8UnormSrgb],
                present_modes: vec![wgpu::PresentMode::Fifo],
                alpha_modes: vec![wgpu::CompositeAlphaMode::Opaque],
                usages: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            },
        };
        let surface_format = surface_caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(surface_caps.formats[0]);

        let config = wgpu::SurfaceConfiguration {
            // `COPY_SRC` as well, so a frame can be read back -- see
            // `engine::capture`. It costs nothing on every backend this
            // runs on: the surface is already in memory the GPU can
            // copy out of, and the flag only says so.
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC,
            format: surface_format,
            // **The size the game draws at, which is not the size the
            // swapchain is.** Everything sized off this config -- the
            // depth buffer, the multisample target, the sky, the
            // viewport -- is sized off the frame, and the swapchain
            // alone is configured to the window (`configure_surface`).
            // See `GraphicsState::scene` for the measurement that
            // forced the two apart.
            width: drawn.width.max(1),
            height: drawn.height.max(1),
            // FIX: the `vsync` setting used to be parsed and then ignored.
            present_mode: choose_present_mode(vsync, &surface_caps.present_modes),
            alpha_mode: surface_caps.alpha_modes[0],
            view_formats: vec![],
            // One, not two. Two lets the driver keep a finished frame
            // queued behind the one being scanned out, which buys a
            // little smoothness on a machine that misses its deadline
            // and costs every machine that doesn't a whole frame of
            // input lag: what you see is then always one frame older
            // than where the mouse already is. See `acquire`, which is
            // the other half of the same fix.
            desired_maximum_frame_latency: 1,
        };
        if let Some(surface) = &surface {
            surface.configure(&device, &surface_config(&config, size));
        }

        // Asked of the adapter, not assumed: the counts a card offers
        // differ by format, and a pipeline built for a count the depth
        // format lacks is a validation error before the first frame.
        // Kept, not just used: the anti-aliasing row can be stepped
        // while the game is running, and the adapter is gone by then --
        // `set_msaa` has to be able to ask the same question again.
        let sample_support = SampleSupport {
            colour: adapter.get_texture_format_features(surface_format).flags,
            depth: adapter.get_texture_format_features(depth_format()).flags,
            adapter_specific: !format_feature_features(&adapter).is_empty(),
        };
        let sample_count = sample_support.count_for(msaa);
        set_samples_in_force(sample_count);
        // **Whether this device can do half-precision arithmetic**, said
        // out loud at startup and nowhere used yet.
        //
        // The device's own numbers put 8.2 ms of the solid pass in the
        // fragment shader (see `engine::opt`), and on a mobile GPU the
        // usual next move after that is `f16`: half the register pressure
        // and, on the simple vector work, twice the rate. It is not free
        // to adopt -- WGSL has no precision qualifier, so every value that
        // goes half has to say so by type, and the shading chain would
        // have to be written twice to stay switchable -- so it is not
        // worth starting until two things are known: that the device
        // offers `SHADER_F16` at all, and which of the four ablations the
        // time is actually in. Transcendentals (`exp`, `pow`,
        // `inverseSqrt`, `smoothstep`) run at the same rate either way, so
        // f16 pays for the light and the tint and not for the fog's ramp.
        //
        // This line answers the first of the two without a build.
        println!(
            "shader f16: {}",
            if adapter.features().contains(wgpu::Features::SHADER_F16) {
                "offered"
            } else {
                "not offered by this adapter"
            }
        );
        // One line, and the shortfall named in it: "msaa: 1x" on a
        // machine whose settings say 4 is a question, and this is where
        // the answer would otherwise have to be dug out of a debugger.
        if sample_count == msaa {
            println!("msaa: {sample_count}x");
        } else {
            println!("msaa: {sample_count}x (asked for {msaa}x; the adapter has no such count)");
        }

        let depth_view = create_depth_view(&device, &config, sample_count);
        let msaa_view = create_msaa_view(&device, &config, sample_count);
        let reflection_layout = crate::engine::reflection::layout(&device);

        let globals_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals uniform buffer"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let globals_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("globals bind group layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });

        let globals_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals bind group"),
            layout: &globals_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals_buffer.as_entire_binding(),
            }],
        });

        let near_globals_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("near shadow globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let near_globals_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("near shadow globals bind group"),
            layout: &globals_bind_group_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: near_globals_buffer.as_entire_binding() }],
        });
        let spare_globals_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("spare shadow globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let spare_globals_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("spare shadow globals bind group"),
            layout: &globals_bind_group_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: spare_globals_buffer.as_entire_binding() }],
        });
        let near_spare_globals_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("near spare shadow globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let near_spare_globals_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("near spare shadow globals bind group"),
            layout: &globals_bind_group_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: near_spare_globals_buffer.as_entire_binding() }],
        });

        let textures = TextureManager::load(&device, &queue, assets_dir, anisotropy)?;

        // The atlas's arrays and the sampler. Two entries wherever one
        // array holds the atlas, one more per array where it does not --
        // see `texture::AtlasSplit`.
        let texture_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("texture bind group layout"),
                entries: &textures.split.layout_entries(),
            });

        let texture_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("texture bind group"),
            layout: &texture_bind_group_layout,
            entries: &textures.bind_entries(&textures.sampler),
        });

        let ui_texture_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui texture bind group"),
            layout: &texture_bind_group_layout,
            entries: &textures.bind_entries(&textures.ui_sampler),
        });
        let map_paper = crate::engine::map_paper::MapPaper::new(&device, &queue);

        let overlay_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("overlay shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("overlay.wgsl").into()),
        });

        let chunk_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("chunk pipeline layout"),
            bind_group_layouts: &[&globals_bind_group_layout, &texture_bind_group_layout],
            push_constant_ranges: &[],
        });

        // **One multisample state for everything the main pass draws.**
        // A pass with a multisampled attachment accepts only pipelines
        // built for that count, and *every* draw of the frame proper --
        // terrain, leaves, sky, water, actors, the hand, the crosshair,
        // the hotbar and the text -- goes into that one pass, so all of
        // them take this. The interface rides along rather than moving
        // to a pass of its own after the resolve: a second pass would
        // have to reload the resolved frame, carry a second depth
        // attachment for pipelines that declare one, and split the
        // `ui` timing stage across two passes, for a few thousand
        // axis-aligned quads whose edges the extra samples merely
        // soften by a fraction of a pixel where `ui_scale` puts them
        // between pixels. The one pipeline that does *not* take it is
        // the small sky's, which draws into its own single-sample
        // texture in a pass of its own.
        //
        // `alpha_to_coverage_enabled` stays off deliberately. It would
        // turn the cutout pass's alpha into per-sample coverage and
        // give the leaves soft, feathered holes instead of the hard
        // ones `fs_cutout`'s `discard` makes -- a different look for
        // every tree in the game, decided by a graphics setting rather
        // than by anyone drawing the leaves. The discard works under
        // multisampling as it is: a discarded fragment covers none of
        // its samples.
        //
        // **Measured again at ULTRA's eight samples** (the owner's wood,
        // GTX 1050 Ti, 1920x1080): with the cut made by coverage -- the
        // shader's alpha exactly nought or one, so the hole is just as hard
        // -- the cut-out stage took 6.40 ms against the discard's 6.13. It
        // was meant to give the GPU back its early depth test; it gave
        // nothing. See the cut-out pass in `render`.
        //
        // **And it would buy almost nothing, which is now measured rather
        // than argued.** Coverage-to-alpha is a trade against the samples,
        // and the cut-out pass barely notices them: world `night` at noon,
        // 1280x720, render distance 13 on a GTX 1050 Ti, the pass takes
        // 1.79 ms at four samples and 1.44 at one. All of the samples in
        // the frame are worth 0.35 ms, and a fragment shader with an alpha
        // test runs once a pixel either way. The pass is bound by
        // triangles -- see `lod::StoneDetail` for the ablation that found
        // what they are -- so the picture would change for a slice of a
        // third of a millisecond. Not for sale.
        let multisample = wgpu::MultisampleState {
            count: sample_count,
            mask: !0,
            alpha_to_coverage_enabled: false,
        };

        // The cloud layer reads a picture of its own, at a size of its
        // own, so it cannot ride in the block array the way the font and
        // the crack stages do. One extra bind group, bound once a frame
        // for the one draw that uses it.
        // Room for more chunks than any render distance this game
        // offers can put on screen; a draw past the end is dropped
        // rather than drawn in the wrong place. Sixteen bytes each, so
        // the whole thing is 128 KiB and never reallocated.
        let chunk_offsets = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("chunk offsets"),
            size: (MAX_CHUNK_DRAWS * std::mem::size_of::<[f32; 4]>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // The solid pass, where a chunk can come out of
        // `solid_ranges_facing` in up to `Ranges::MAX` pieces, and then one
        // sub-draw a chunk for the cut-out pass and one for the water.
        let indirect = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain sub-draws"),
            size: (MAX_CHUNK_DRAWS * (Ranges::MAX + 2) * std::mem::size_of::<IndirectDraw>()) as u64,
            usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let multi_draw = device
            .features()
            .contains(wgpu::Features::MULTI_DRAW_INDIRECT | wgpu::Features::INDIRECT_FIRST_INSTANCE);
        // See `opt::section_cull` for why the cull follows the draws.
        let section_cull = crate::engine::opt::section_cull(multi_draw);
        println!(
            "terrain draws: {}, section cull {}",
            if multi_draw { "one call a pass (indirect)" } else { "one call a chunk" },
            if section_cull { "on" } else { "off" }
        );
        let zero_offset = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("zero offset"),
            size: std::mem::size_of::<[f32; 4]>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&zero_offset, 0, bytemuck::cast_slice(&[[0.0f32; 4]]));

        let cloud_layout = crate::engine::texture::CloudTexture::bind_group_layout(&device);
        let cloud_bind_group = textures.clouds().bind_group(&device, &cloud_layout);

        let sky_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky pipeline layout"),
            bind_group_layouts: &[&globals_bind_group_layout, &cloud_layout],
            push_constant_ranges: &[],
        });
        let backend = info.backend;
        let cloud_layouts = crate::engine::clouds::CloudLayouts::new(&device, &globals_bind_group_layout, &cloud_layout);
        let volume = crate::engine::clouds::path_for(lighting, backend) == crate::engine::clouds::CloudPath::Volume;
        let cloud_volume = volume.then(|| {
            crate::engine::clouds::CloudVolume::new(
                &device,
                &cloud_layouts,
                (config.width, config.height),
                crate::engine::clouds::CloudVolume::gathers(),
                lighting,
            )
        });
        // The atlas as the split lays it out, as every pipeline over it.
        let water_layout = crate::engine::reflection::water_pipeline_layout(
            &device,
            &globals_bind_group_layout,
            &texture_bind_group_layout,
            &reflection_layout,
        );
        let reflection = crate::engine::reflection::Targets::new(
            &device,
            crate::engine::reflection::TargetsFor {
                level: crate::engine::opt::water_reflections(),
                format: config.format,
                size: (config.width, config.height),
                samples: sample_count,
                depth: Some(&depth_view.read),
                globals_layout: &globals_bind_group_layout,
                layout: &reflection_layout,
            },
        );
        // The terrain and the sky, compiled for the player's lighting
        // step. See `LookPipelines` for why they are built out of line.
        let LookPipelines {
            chunk_pipeline,
            transparent_pipeline,
            crack_pipeline,
            track_pipeline,
            cutout_pipeline,
            cutout_prepass,
            item_pipeline,
            sky_pipeline,
            sky_offscreen_pipeline,
            actor_pipeline,
            hand_pipeline,
            own_trunk_depth,
            outline,
            sky_dome_pipeline,
            mirror_pipelines,
            shine_pipeline,
            cloud_march: cloud_march_pipeline,
        } = LookPipelines::new(
            &device,
            &config,
            &chunk_pipeline_layout,
            &sky_pipeline_layout,
            &water_layout,
            multisample,
            lighting,
            textures.split,
            volume.then_some(&cloud_layouts),
        );

        let sky_blit_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sky blit shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("sky_blit.wgsl").into()),
        });
        let sky_blit_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sky blit bind group layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    // The vertex stage reads the texture's size, so the
                    // sharpened coordinate is interpolated rather than
                    // worked out per fragment (`sky_blit.wgsl`).
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        // Linear, for the one screen pixel `fs_blit` lets blend between two
        // of the small texture's pixels -- nearest would make that edge
        // crawl as the view turns. Everywhere else the coordinate is held
        // on a texel's centre and this reads it flat.
        let sky_blit_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sky blit sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let sky_blit_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("sky blit pipeline layout"),
                bind_group_layouts: &[&sky_blit_layout],
                push_constant_ranges: &[],
            });
        // The frame itself, stretched over the window -- the same three
        // vertices and the same shader as the sky's, and everything a
        // finished frame does not need taken off: no depth attachment
        // (it is the last thing drawn and it covers everything), and
        // one sample (the swapchain never multisamples; the resolve
        // already happened into the scene texture).
        //
        // Built whether or not the resolution is scaled, because a
        // pipeline is a compile and a player who turns the row down
        // mid-game should not pay for one at the moment they do it.
        let scene_blit_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("scene blit pipeline"),
            layout: Some(&sky_blit_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &sky_blit_shader,
                entry_point: "vs_blit",
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &sky_blit_shader,
                entry_point: "fs_blit",
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        // Built here rather than in the struct literal, where `device`
        // has already been moved into it.
        let scene = create_scene_target(&device, &config, size, &sky_blit_layout, &sky_blit_sampler);

        // The skin rides at group 1, in the *same* layout the chunk pass
        // uses for the block array -- one texture, one sampler, both
        // arrayed. Reusing the layout rather than declaring a second
        // one is not tidiness: a bind group layout is a pipeline-wide
        // object and the two would be interchangeable except to the
        // validator, which is a class of error nobody enjoys reading.
        let player_skin_bind_group = player_skin(
            &device,
            &queue,
            assets_dir,
            &textures.sampler,
            &texture_bind_group_layout,
            textures.split,
        );

        // The sky's blit, the crosshair, the interface and the
        // particles: everything left in the pass that the sample count
        // is baked into. See `PassPipelines`.
        let PassPipelines {
            sky_blit_pipeline,
            overlay_pipeline,
            hotbar_pipeline,
            particle_pipeline,
        } = PassPipelines::new(
            &device,
            &config,
            &globals_bind_group_layout,
            &texture_bind_group_layout,
            &sky_blit_layout,
            &sky_blit_shader,
            &overlay_shader,
            multisample,
            textures.split,
            textures.font.base,
            &map_paper.layout,
        );

        let hotbar_capacity = MAX_HOTBAR_VERTICES;
        let hotbar_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hotbar/UI vertex buffer"),
            size: (hotbar_capacity * std::mem::size_of::<HotbarVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // Before the struct literal, which moves `device` in.
        let arena =
            crate::engine::arena::Arena::new(&device, std::mem::size_of::<Vertex>() as u64);

        let overlay_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("overlay vertex buffer"),
            size: (MAX_OVERLAY_VERTICES * std::mem::size_of::<OverlayVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Ok(Self {
            surface,
            instance,
            surface_ready: true,
            // Replaced by `set_ui_scale` from the settings, the way
            // `set_sky_scale` is. One is the size the interface was
            // drawn at.
            ui_scale: 1.0,
            device,
            queue,
            scene,
            scene_blit_pipeline,
            config,
            size,
            resolution_setting,
            chunk_pipeline,
            cutout_pipeline,
            cutout_prepass,
            item_pipeline,
            sky_pipeline,
            chunk_offsets,
            indirect,
            indirect_scratch: Vec::with_capacity(MAX_CHUNK_DRAWS),
            multi_draw,
            section_cull,
            zero_offset,
            cloud_bind_group,
            transparent_pipeline,
            crack_pipeline,
            track_pipeline,
            actor_pipeline,
            player_skin_bind_group,
            hand_pipeline,
            own_trunk_depth,
            outline,
            particle_pipeline,
            overlay_pipeline,
            overlay_buffer,
            hotbar_pipeline,
            hotbar_buffer,
            hotbar_capacity,
            hotbar_vertex_count: 0,
            depth_view,
            msaa_view,
            sample_count,
            resolved_under: ResolvedUnder { scene: sample_count, swapchain: sample_count },
            sample_support,
            globals_buffer,
            globals_bind_group,
            globals_bind_group_layout,
            water_layout,
            reflection_layout,
            reflection,
            sky_dome_pipeline,
            mirror_pipelines,
            shine_pipeline,
            // Off until `set_shadows` says otherwise, which the frame
            // loop does from the settings straight after this returns.
            shadows: None,
            model_receivers: None,
            shadow_cache: Default::default(),
            near_cache: Default::default(),
            own_figure_drawn: Vec::new(),
            near_globals_buffer,
            near_globals_bind_group,
            spare_globals_buffer,
            spare_globals_bind_group,
            near_spare_globals_buffer,
            near_spare_globals_bind_group,
            shadow_mode: Default::default(),
            plant_shadows: Default::default(),
            shadow_radius: crate::engine::shadow::RADIUS,
            shadow_resolution: crate::engine::shadow::RESOLUTION,
            lamp_volume: None,
            fire_shadows: crate::engine::lamp_shadow::FireShadows::default(),
            lamp_volume_stale: false,
            texture_bind_group,
            ui_texture_bind_group,
            map_paper,
            texture_bind_group_layout,
            anisotropy,
            pending_shot: None,
            adapter_lines,
            mod_passes: None,
            present_modes: surface_caps.present_modes,
            gpu_timing,
            // Off until asked for: the sky is the one thing in the
            // frame this softens, and softening it is the player's call.
            sky_scale: 1,
            sky_offscreen_pipeline,
            chunk_pipeline_layout,
            sky_pipeline_layout,
            lighting,
            sky_blit_pipeline,
            sky_blit_layout,
            sky_blit_sampler,
            sky_target: None,
            heat_haze: None,
            sun_fx: None,
            cloud_layout,
            cloud_volume,
            cloud_march_pipeline,
            cloud_layouts,
            backend,
            overlay_scratch: Vec::with_capacity(MAX_OVERLAY_VERTICES),
            overlay_key: None,
            arena,
            chunk_meshes: HashMap::new(),
            chunk_sections: HashMap::new(),
            section_walk: Default::default(),
            walked_from: None,
            sections_changed: false,
            changed_near_eye: false,
            frames_since_walk: 0,
            textures,
            draw_calls_last_frame: 0,
            solid_indices_last_frame: 0,
            solid_indices_in_view_last_frame: 0,
            cutout_indices_last_frame: 0,
            chunks_culled_last_frame: 0,
            section_walks: 0,
            shadow_pictures: (0, 0),
            section_walk_ms: 0.0,
            encode_time_last_frame: std::time::Duration::ZERO,
            present_time_last_frame: std::time::Duration::ZERO,
            acquire_time_last_frame: std::time::Duration::ZERO,
            last_submission: None,
        })
    }

    /// Rebuilds the block sampler for a new anisotropy setting.
    ///
    /// Cheap enough to do from the settings screen -- one sampler and
    /// one bind group -- so the player sees the change immediately
    /// rather than being told to restart.
    pub fn set_anisotropy(&mut self, anisotropy: u16) {
        // The override wins over the settings screen too, or a player
        // who opened the settings mid-measurement would silently take the
        // device off the number being measured.
        let anisotropy = crate::engine::opt::anisotropy(anisotropy);
        if anisotropy == self.anisotropy {
            return;
        }
        self.anisotropy = anisotropy;
        self.textures.sampler = crate::engine::texture::build_sampler(&self.device, anisotropy);
        self.texture_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("texture bind group"),
            layout: &self.texture_bind_group_layout,
            entries: &self.textures.bind_entries(&self.textures.sampler),
        });
    }

    /// How many samples a pixel of the main pass is drawn from.
    ///
    /// **Live, from the settings row**, for the reason `set_shadows` and
    /// `set_lighting` both give: a picture setting whose effect waits
    /// for a restart is a setting nobody evaluates, and anti-aliasing is
    /// the worst of them to defer -- what it does is visible only in
    /// motion, on the far edges of things, and a player who has to quit
    /// the game to see whether it helped will simply leave it wherever
    /// it was.
    ///
    /// What it costs is the whole pass built again: the colour target
    /// and the depth buffer at the new count, the nine `LookPipelines`,
    /// the four `PassPipelines`, and -- if the sun's shadows are on --
    /// the map and the models' receivers with them. That is two shader
    /// compiles plus a handful of small ones and some twenty pipelines,
    /// once, on the frame the row is pressed; a few tens of
    /// milliseconds, one hitch, and nothing at all per frame afterwards.
    /// The alternative was a row saying "next time you start the game",
    /// which is the same work done later and a worse row.
    ///
    /// **What the adapter will not do is not attempted.** `msaa` here is
    /// the *request*; `SampleSupport::count_for` cuts it to a count this
    /// machine can really render and resolve, and everything below --
    /// the rebuild, the early return, the number the settings row
    /// shows -- works on what came out rather than what was asked. So a
    /// player stepping 4x to 8x on a card with no eight-sample depth
    /// format rebuilds nothing, because nothing would be different.
    pub fn set_msaa(&mut self, msaa: u32) {
        let count = self.sample_support.count_for(msaa);
        if count == self.sample_count {
            return;
        }
        self.sample_count = count;
        set_samples_in_force(count);
        // The two attachments first: they are what the pipelines are
        // about to be validated against, and a pipeline built for four
        // samples against a one-sample target is the error this rebuild
        // exists to avoid rather than to produce.
        self.depth_view = create_depth_view(&self.device, &self.config, count);
        self.msaa_view = create_msaa_view(&self.device, &self.config, count);
        self.rebuild_reflection();
        // And the image the pass resolves into, made again rather than
        // handed from the old count to the new -- see `ResolvedUnder`.
        // The scene target here and now; the swapchain at the top of the
        // next frame, because this can be called with a swapchain image
        // in hand and a surface cannot be configured under one.
        if self.resolved_under.scene_is_stale(count) {
            self.scene = create_scene_target(
                &self.device,
                &self.config,
                self.size,
                &self.sky_blit_layout,
                &self.sky_blit_sampler,
            );
            self.resolved_under.scene = count;
        }
        // The terrain, the sky, the models -- and the shadow map with
        // them, which `rebuild_look` takes care of.
        self.rebuild_look();
        let PassPipelines {
            sky_blit_pipeline,
            overlay_pipeline,
            hotbar_pipeline,
            particle_pipeline,
        } = PassPipelines::new(
            &self.device,
            &self.config,
            &self.globals_bind_group_layout,
            &self.texture_bind_group_layout,
            &self.sky_blit_layout,
            &self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("sky blit shader"),
                source: wgpu::ShaderSource::Wgsl(include_str!("sky_blit.wgsl").into()),
            }),
            &self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("overlay shader"),
                source: wgpu::ShaderSource::Wgsl(include_str!("overlay.wgsl").into()),
            }),
            wgpu::MultisampleState { count, mask: !0, alpha_to_coverage_enabled: false },
            self.textures.split,
            self.textures.font.base,
            &self.map_paper.layout,
        );
        self.sky_blit_pipeline = sky_blit_pipeline;
        self.overlay_pipeline = overlay_pipeline;
        self.hotbar_pipeline = hotbar_pipeline;
        self.particle_pipeline = particle_pipeline;
        // The same line startup prints, because the same question is
        // being answered and a log that only says it once cannot
        // explain a frame time that changed halfway through a session.
        if count == msaa {
            println!("msaa: {count}x");
        } else {
            println!("msaa: {count}x (asked for {msaa}x; the adapter has no such count)");
        }
    }

    /// Builds the sun's shadow map and its four pipelines, or throws
    /// them away.
    ///
    /// Live, from the settings screen, the way anisotropy is: a toggle
    /// whose effect waits for a restart is one nobody evaluates. Building
    /// is a texture and seven pipelines -- the ground's four and the
    /// models' three (`ModelReceivers`) -- a few milliseconds once, when
    /// the row is pressed. Dropped rather than kept when switched off,
    /// so the depth texture's memory goes back too -- sixteen megabytes
    /// on a desktop, which is not nothing on a card that is already
    /// short of it.
    /// How far the sun's shadows reach, in blocks. A change is the next
    /// frame's picture taken again at the new size -- `ShadowCache::plan`
    /// retakes whenever the square it covers is not the one it drew.
    pub fn set_shadow_resolution(&mut self, texels: u32) {
        // Held to the device: a GLES phone may offer 2048 and no more, and
        // a texture asked for past the limit is a validation error that
        // takes the whole frame with it.
        let texels = texels.clamp(256, self.device.limits().max_texture_dimension_2d.max(256));
        if texels == self.shadow_resolution {
            return;
        }
        self.shadow_resolution = texels;
        // A map of the old size is dropped and one of the new made, the way
        // switching the shadows off and on again would -- `set_shadows`
        // forgets the cache and the fires' volume with it.
        if self.shadows.is_some() {
            let mode = self.shadow_mode;
            self.set_shadows(crate::engine::shadow::Mode::Off);
            self.set_shadows(mode);
        }
    }

    /// How far the sun's shadows reach, in blocks. A change is the next
    /// frame's picture taken again at the new size.
    pub fn set_shadow_distance(&mut self, blocks: f32) {
        if blocks.is_finite() && blocks > 0.0 {
            self.shadow_radius = blocks;
        }
    }

    /// Which plants throw the sun's shadow. A change is the next frame's
    /// picture taken again, and the Hard step's walk read again: the crowns
    /// are in both or in neither (`shadow::PlantShadows`).
    pub fn set_plant_shadows(&mut self, plants: crate::engine::shadow::PlantShadows) {
        if plants == self.plant_shadows {
            return;
        }
        self.plant_shadows = plants;
        self.shadow_cache.forget();
        self.near_cache.forget();
        self.lamp_volume_stale = true;
    }

    /// Which plants cast, for the caller of `lamp_shadow::Volume::gather_for`:
    /// it reads the world, and the walk has to leave out what the map does.
    pub fn plant_shadows(&self) -> crate::engine::shadow::PlantShadows {
        self.plant_shadows
    }

    /// How many hearths throw a shadow (`lamp_shadow::FireShadows`).
    ///
    /// **The cheapest setter on this type**, and deliberately: the count
    /// reaches the shader as one float in a uniform written every frame
    /// anyway, so there is no pipeline to rebuild, no texture to rewrite and
    /// no cache to forget. The step the player presses is drawn by the very
    /// next frame. Compare `set_shadows` above, which builds a whole map, and
    /// `set_msaa`, which rebuilds every pipeline in the pass -- both of those
    /// are what a live settings row costs when the thing it moves is baked
    /// into a pipeline, and this one is what it costs when it is not.
    pub fn set_fire_shadows(&mut self, fires: crate::engine::lamp_shadow::FireShadows) {
        self.fire_shadows = fires;
    }

    /// Whether the sun's shadow map exists: what decides whether the
    /// players' figures are built for it at all (`Scene::figure_shadow_mesh`).
    pub fn casts_shadows(&self) -> bool {
        self.shadows.is_some()
    }

    pub fn set_shadows(&mut self, mode: crate::engine::shadow::Mode) {
        // Hard and Soft are the same map read two ways (`shadow_bias.w`), so
        // a step between them is this line and nothing is rebuilt.
        self.shadow_mode = mode;
        let on = mode.is_on();
        if on == self.shadows.is_some() {
            return;
        }
        // A new map is an empty picture. A cache still believing it held
        // the last one would have the receivers read a cleared texture --
        // no shadows at all -- until the sun next stepped.
        self.shadow_cache.forget();
        self.near_cache.forget();
        // ...and a new volume of the fires' cells is an empty one, which
        // would let every fire see through every wall until the player
        // walked a dozen blocks.
        self.lamp_volume = None;
        self.shadows = on.then(|| {
            crate::engine::shadow::ShadowMap::new(
                &self.device,
                &self.globals_bind_group_layout,
                &self.texture_bind_group_layout,
                self.config.format,
                depth_format(),
                self.sample_count,
                self.shadow_resolution,
                (MAX_CHUNK_DRAWS * std::mem::size_of::<[f32; 4]>()) as u64,
                (MAX_CHUNK_DRAWS * Ranges::MAX * std::mem::size_of::<IndirectDraw>()) as u64,
                self.lighting,
                self.textures.split,
            )
        });
        // The models' readers of the same map, made and dropped with it: a
        // receiver left behind with no map would bind a group nothing fills.
        self.model_receivers = self.shadows.as_ref().map(|map| {
            ModelReceivers::new(
                &self.device,
                &self.globals_bind_group_layout,
                &self.texture_bind_group_layout,
                map,
                self.config.format,
                wgpu::MultisampleState { count: self.sample_count, mask: !0, alpha_to_coverage_enabled: false },
                self.lighting,
                self.textures.split,
            )
        });
    }

    /// Compiles the terrain and sky shaders for another lighting step and
    /// makes their pipelines again -- and the shadow map's, if it is on.
    ///
    /// Live, from the settings row, for the reason `set_shadows` gives: a
    /// look that waits for a restart is a look nobody compares. It costs
    /// two shader compiles and nine pipelines -- and with the shadows on,
    /// two more compiles and seven more pipelines, the map's and the
    /// models' -- once, on the frame the row is pressed; nothing per frame. The old pipelines are dropped as the
    /// new ones replace them, and wgpu keeps anything a frame in flight
    /// still holds.
    pub fn set_lighting(&mut self, lighting: crate::engine::lighting::Quality) {
        if lighting == self.lighting {
            return;
        }
        self.lighting = lighting;
        self.rebuild_look();
    }

    /// Turns the blocks' own shade on or off and, if that is a change,
    /// builds the terrain shaders and their pipelines again.
    ///
    /// **The same machinery as the lighting row, for the same reason.**
    /// The shade is a constant compiled into the shader
    /// (`engine::opt::block_shade`) rather than a branch on a uniform,
    /// because a branch would still be paid on every fragment of every
    /// frame by a player who has the feature off -- which on a phone is
    /// the default and the whole point. What that costs is two shader
    /// compiles and nine pipelines on the frame the setting changes, and
    /// nothing at all afterwards.
    /// Turns the heat haze on or off ("МАРЕВО"). On, the texture and the
    /// pipeline are made now rather than at the first hot frame; off, they
    /// are dropped, so a player with the row off holds none of it -- and a
    /// frame with nothing hot in it costs nothing either way (see
    /// `render`).
    /// Compiles the Rust mods' passes over the frame; what it says, a
    /// line a pass. A pass that does not compile is left out, not fatal.
    pub fn set_mod_passes(&mut self, passes: &[crate::rustmod::ModPass]) -> Vec<String> {
        if passes.is_empty() {
            self.mod_passes = None;
            return Vec::new();
        }
        let (built, report) =
            crate::engine::mod_pass::ModPasses::new(&self.device, self.config.format, &self.textures.binding(), passes);
        self.mod_passes = (!built.is_empty()).then_some(built);
        report
    }

    pub fn set_heat_haze(&mut self, on: bool) {
        match (on, self.heat_haze.is_some()) {
            (true, false) => {
                self.heat_haze = Some(crate::engine::haze::HazeTarget::new(
                    &self.device,
                    self.config.format,
                    (self.config.width, self.config.height),
                    self.sample_count,
                    depth_format(),
                ));
            }
            (false, true) => self.heat_haze = None,
            _ => {}
        }
    }

    /// Puts the СОЛНЦЕ row at `level` (`engine::sun_fx`). Off drops every
    /// texture and pipeline it had; any other step makes them now, so the
    /// first sunset is not also a pipeline compile. Made again when the step
    /// changes, since the shafts' pipelines exist only on their own step.
    pub fn set_sun_effects(&mut self, level: crate::engine::sun_fx::SunEffects) {
        use crate::engine::sun_fx::{SunEffects, SunFxGpu};
        if level == SunEffects::Off {
            self.sun_fx = None;
            return;
        }
        if self.sun_fx.as_ref().is_some_and(|fx| fx.level == level && fx.samples == self.sample_count) {
            return;
        }
        self.sun_fx = Some(SunFxGpu::new(
            &self.device,
            self.config.format,
            self.sample_count,
            depth_format(),
            &self.globals_bind_group_layout,
            &self.cloud_layout,
            level,
            self.cloud_path(),
        ));
    }

    pub fn set_block_shade(&mut self, on: bool) {
        if crate::engine::opt::set_block_shade(on) {
            self.rebuild_look();
        }
    }

    /// Turns the ground's own variation on or off, the same way and for the
    /// same reason as the blocks' shade: it is a constant in the shader
    /// (`engine::opt::ground_variation`), so a player with it off pays for
    /// none of it.
    pub fn set_ground_variation(&mut self, on: bool) {
        if crate::engine::opt::set_ground_variation(on) {
            self.rebuild_look();
        }
    }

    /// Turns the shine of ice and worked metal on or off (`engine::shine`),
    /// the same way: its entry point is in the shader only while it is on.
    /// A water step that stops copying the screen takes it away too, through
    /// `set_water_reflections`, which builds the look again and asks
    /// `opt::block_shine_drawn` afresh.
    pub fn set_block_shine(&mut self, on: bool) {
        if crate::engine::opt::set_block_shine(on) {
            self.rebuild_look();
        }
    }

    /// Sets what the water reflects (`water::Reflections`), the same way: a
    /// constant in the shader, so a step down is arithmetic taken out rather
    /// than skipped.
    pub fn set_water_reflections(&mut self, reflections: crate::engine::water::Reflections) {
        if crate::engine::opt::set_water_reflections(reflections) {
            self.rebuild_look();
            // The depth buffer is read by the screen's copy at two of the
            // steps and by nothing at the others (`reflection::depth_usage`).
            self.depth_view = create_depth_view(&self.device, &self.config, self.sample_count);
            self.rebuild_reflection();
        }
    }

    /// Sets how sharp the mirrored world is (`reflection::MirrorResolution`):
    /// only the mirror's picture is made again, and no shader -- the water
    /// reads the mirror at a share of the frame whatever its size.
    pub fn set_mirror_resolution(&mut self, resolution: crate::engine::reflection::MirrorResolution) {
        if crate::engine::opt::set_mirror_resolution(resolution) {
            self.rebuild_reflection();
        }
    }

    /// The water's pictures made again, for the step, the frame's size and
    /// sample count and the depth buffer now in force: after anything that
    /// makes the depth buffer again.
    fn rebuild_reflection(&mut self) {
        self.reflection = crate::engine::reflection::Targets::new(
            &self.device,
            crate::engine::reflection::TargetsFor {
                level: crate::engine::opt::water_reflections(),
                format: self.config.format,
                size: (self.config.width, self.config.height),
                samples: self.sample_count,
                depth: Some(&self.depth_view.read),
                globals_layout: &self.globals_bind_group_layout,
                layout: &self.reflection_layout,
            },
        );
    }

    /// The shaders and every pipeline made from them, built again.
    ///
    /// Out of line because two settings now ask for it and a second copy
    /// of nine descriptors is a second place for one of them to drift --
    /// which is the reason `LookPipelines` exists at all.
    fn rebuild_look(&mut self) {
        let lighting = self.lighting;
        // The count the pass is drawing at *now* -- `set_msaa` writes
        // `sample_count` before it calls here, and a pipeline built for
        // any other count is a validation error in the main pass. This
        // used to say the count never changed after startup, which was
        // true for exactly as long as there was no row for it.
        let multisample = wgpu::MultisampleState {
            count: self.sample_count,
            mask: !0,
            alpha_to_coverage_enabled: false,
        };
        // The cloud path follows the step (`clouds::path_for`), so the
        // volume's picture is made or dropped here, before the sky that
        // reads it is compiled.
        let volume = self.cloud_path() == crate::engine::clouds::CloudPath::Volume;
        self.rebuild_cloud_volume();
        let look = LookPipelines::new(
            &self.device,
            &self.config,
            &self.chunk_pipeline_layout,
            &self.sky_pipeline_layout,
            &self.water_layout,
            multisample,
            lighting,
            self.textures.split,
            volume.then_some(&self.cloud_layouts),
        );
        self.cloud_march_pipeline = look.cloud_march;
        self.sky_dome_pipeline = look.sky_dome_pipeline;
        self.mirror_pipelines = look.mirror_pipelines;
        self.shine_pipeline = look.shine_pipeline;
        self.chunk_pipeline = look.chunk_pipeline;
        self.transparent_pipeline = look.transparent_pipeline;
        self.crack_pipeline = look.crack_pipeline;
        self.track_pipeline = look.track_pipeline;
        self.cutout_pipeline = look.cutout_pipeline;
        self.cutout_prepass = look.cutout_prepass;
        self.item_pipeline = look.item_pipeline;
        self.sky_pipeline = look.sky_pipeline;
        self.sky_offscreen_pipeline = look.sky_offscreen_pipeline;
        self.actor_pipeline = look.actor_pipeline;
        self.hand_pipeline = look.hand_pipeline;
        self.own_trunk_depth = look.own_trunk_depth;
        self.outline = look.outline;
        // The shadowed receivers shade with the same function, so a map
        // that is on is made again for the new step rather than left
        // drawing the ground under a shadow in the old one's colours.
        if self.shadows.is_some() {
            self.shadows = None;
            self.set_shadows(self.shadow_mode);
        }
        // ...and the glare, whose question of the cloud in front of the sun
        // is compiled for the path the step just chose (`cloud_cover`).
        if let Some(level) = self.sun_fx.as_ref().map(|fx| fx.level) {
            self.sun_fx = None;
            self.set_sun_effects(level);
        }
    }

    /// Where the fires' shadow volume has to be taken this frame, or `None`
    /// when it does not: shadows are off, or the one written still has the
    /// eye in its middle and nothing under it has changed. See
    /// `lamp_shadow::needs_new`.
    ///
    /// **The caller reads the blocks**, because the chunk manager is the
    /// frame loop's and not the renderer's -- the renderer draws meshes and
    /// has never held a world.
    pub fn lamp_volume_wanted(&self, eye: glam::DVec3) -> Option<[i32; 3]> {
        self.shadows.as_ref()?;
        crate::engine::lamp_shadow::needs_new(
            self.lamp_volume.as_ref().map(|volume| volume.min),
            self.lamp_volume_stale,
            eye,
        )
    }

    /// Writes a volume taken where [`lamp_volume_wanted`](Self::lamp_volume_wanted)
    /// asked, and keeps its fires for the frames until the next one.
    pub fn set_lamp_volume(&mut self, mut volume: crate::engine::lamp_shadow::Volume) {
        let Some(map) = &self.shadows else {
            return;
        };
        map.write_lamp_cells(&self.queue, &volume.cells, &volume.heights, &volume.lows);
        // A quarter of a megabyte the GPU now holds; what a frame needs from
        // here is the fires.
        volume.cells = Vec::new();
        self.lamp_volume = Some(volume);
        self.lamp_volume_stale = false;
    }

}

/// Everything the shadow pass reads, borrowed for the length of one
/// frame.
///
/// **A struct rather than a method on `GraphicsState`**, and the reason
/// is the evidence: a method can only be run by a state with a window,
/// and the pictures and the timings of this pass are taken offscreen
/// (`shadow_tools`, at the end of this file). Handing the pass its inputs
/// lets that tool draw *this* code from an arena of its own, instead of
/// a copy of it that would be free to disagree.
pub(crate) struct ShadowPass<'a> {
    pub queue: &'a wgpu::Queue,
    pub map: &'a crate::engine::shadow::ShadowMap,
    pub globals: &'a wgpu::BindGroup,
    pub textures: &'a wgpu::BindGroup,
    pub arena: &'a crate::engine::arena::Arena,
    pub zero_offset: &'a wgpu::Buffer,
    pub multi_draw: bool,
    pub chunks: &'a HashMap<ChunkPos, GpuMesh>,
    /// Which shadows the player asked for: it decides whether a crown is
    /// drawn into the picture with its holes or as whole cells. See
    /// `shadow::leaf_caster_is_cut_out`.
    pub mode: crate::engine::shadow::Mode,
    /// Whether the crowns are drawn into the picture at all.
    ///
    /// **True everywhere in the game**, and a knob only so that
    /// `where_the_shadows_spend_the_frame` can price them: a crown is
    /// drawn from both sides (`shadow::LEAF_CASTER_CULL`) through an
    /// alpha-tested fragment shader, and under a low sun its shear across
    /// the picture is many times its own size. What that costs is a
    /// measurement and not a guess.
    pub cast_leaves: bool,
    /// Which plants the player wants shadows from
    /// (`ClientSettings::plant_shadows`): the crowns go in unless it is
    /// `Off`, the sprites only at `All`.
    pub plants: crate::engine::shadow::PlantShadows,
}

impl ShadowPass<'_> {
    /// Draws the terrain around the player into the shadow map, from the
    /// sun, and returns how many draw calls that took.
    ///
    /// **Which chunks**: every loaded one that [`LightView::might_shade`]
    /// keeps, asked of the chunk's footprint from the bottom of the
    /// receivers' sphere up to its own highest vertex. Not the camera's
    /// list: a tree behind the player throws its shadow in front of
    /// them in the evening, and the camera has culled it.
    ///
    /// **Which faces**: into the main picture, those turned away from the
    /// sun, chosen by direction group before a vertex is fetched (see
    /// `ShadowMap::group_eye`) and by the pipeline's front-face culling for
    /// the rest. The module note in `engine::shadow` says why back faces are
    /// the whole cure for acne. Into the near picture, every solid face, the
    /// ones looking at the sun most of a block behind themselves, so that
    /// rock is not hollow where the player looks at it
    /// (`shadow::NEAR_SOLID_CASTER_CULL`).
    ///
    /// **What is left out, on purpose**:
    ///
    /// * *Tufts of grass and loose stones*, unless the player asks
    ///   (`shadow::PlantShadows::All`). The densest geometry in the
    ///   world and the least worth it here: a tuft's shadow is a few
    ///   texels of speckle on the ground that crawls as the sun moves,
    ///   and it would roughly double the pass in open country.
    /// * *Water*, which lets the light through.
    /// * *Dropped sprites*, which have a vertex format of their own and
    ///   would need another caster pipeline for a shadow the size of a
    ///   boot. The animals, the falling blocks and a dropped block drawn as
    ///   its own model -- a barrel, a bed -- do cast: they are in the
    ///   terrain's format already. **The players cast now** ("добавь тень от
    ///   игрока"), `figures`, through a pipeline of their own
    ///   (`vs_shadow_actor`): a person is not a boot, and a player looking
    ///   down at a sunlit meadow with no shadow under them reads as a camera
    ///   on a stick.
    ///
    /// [`LightView::might_shade`]: crate::engine::shadow::LightView::might_shade
    // Only the repro tools take a whole picture this way now: the frame
    // draws through the patch forms, which take the whole picture
    // themselves when there are no patches. Test-only, so the game
    // build does not carry a method nothing in it calls.
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        light: &crate::engine::shadow::LightView,
        eye: Vec3,
        origin: Vec3,
        entities: Option<&DynamicMesh>,
        figures: Option<&DynamicMesh>,
        timestamps: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) -> u32 {
        self.draw_into(encoder, light, Target::Main, None, &[], eye, origin, entities, figures, timestamps)
    }

    /// Only `patches` of the main picture, kept everywhere else: see
    /// `shadow::Plan::patches`, and the note on `draw_into`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_patches(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        light: &crate::engine::shadow::LightView,
        patches: &[[f32; 4]],
        eye: Vec3,
        origin: Vec3,
        entities: Option<&DynamicMesh>,
        figures: Option<&DynamicMesh>,
        timestamps: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) -> u32 {
        self.draw_into(encoder, light, Target::Main, None, patches, eye, origin, entities, figures, timestamps)
    }

    /// The same world into the near picture (`shadow::NearCache`), through
    /// `near_globals` -- the frame's globals with the near picture's camera
    /// in `shadow_view_proj`, which is all the casters read of them.
    // Only the repro tools take a whole picture this way now: the frame
    // draws through the patch forms, which take the whole picture
    // themselves when there are no patches. Test-only, so the game
    // build does not carry a method nothing in it calls.
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub fn draw_near(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        near: &crate::engine::shadow::LightView,
        near_globals: &wgpu::BindGroup,
        eye: Vec3,
        origin: Vec3,
        entities: Option<&DynamicMesh>,
        figures: Option<&DynamicMesh>,
        timestamps: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) -> u32 {
        self.draw_into(encoder, near, Target::Near, Some(near_globals), &[], eye, origin, entities, figures, timestamps)
    }

    /// Only `patches` of the near picture: [`draw_patches`](Self::draw_patches)
    /// for the near one.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_near_patches(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        near: &crate::engine::shadow::LightView,
        near_globals: &wgpu::BindGroup,
        patches: &[[f32; 4]],
        eye: Vec3,
        origin: Vec3,
        entities: Option<&DynamicMesh>,
        figures: Option<&DynamicMesh>,
        timestamps: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) -> u32 {
        self.draw_into(encoder, near, Target::Near, Some(near_globals), patches, eye, origin, entities, figures, timestamps)
    }

    /// **Strips of the sun's next step**, into the spare texture
    /// (`shadow::ShadowCache`, "The next step, taken ahead"), through
    /// `spare_globals` -- the frame's globals with the next step's camera.
    /// Without the moving casters: they are put in where they stand on the
    /// frame the spare becomes the picture, and a strip that had them would
    /// keep each where it stood when that strip was drawn. `centre` is the
    /// spare's own centre, which the casters below the lowest receiver are
    /// culled by as the eye is for the picture.
    ///
    /// Never the whole spare: an empty list draws nothing, and so the
    /// indirect list -- written for whole pictures only, and shared with
    /// the main picture's -- is never touched from here.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_spare(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        spare: &crate::engine::shadow::LightView,
        spare_globals: &wgpu::BindGroup,
        pieces: &[[f32; 4]],
        centre: Vec3,
        origin: Vec3,
        timestamps: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) -> u32 {
        if pieces.is_empty() || self.map.spare.is_none() {
            return 0;
        }
        self.draw_into(encoder, spare, Target::Spare, Some(spare_globals), pieces, centre, origin, None, None, timestamps)
    }

    /// **Strips of the next step's near picture**, into the near spare
    /// (`shadow::ShadowCache`, "The near picture, taken ahead"), through
    /// `near_globals` -- the frame's globals with its camera. Without the
    /// moving casters, for the reason [`draw_spare`](Self::draw_spare)
    /// gives; `eye` is the eye it was placed round, the same for every
    /// strip, which the casters below the lowest receiver are culled by.
    /// Never whole, so the near picture's indirect list is never touched.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_near_spare(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        near: &crate::engine::shadow::LightView,
        near_globals: &wgpu::BindGroup,
        pieces: &[[f32; 4]],
        eye: Vec3,
        origin: Vec3,
        timestamps: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) -> u32 {
        if pieces.is_empty() || self.map.spare.as_ref().is_none_or(|spare| spare.near.is_none()) {
            return 0;
        }
        self.draw_into(encoder, near, Target::NearSpare, Some(near_globals), pieces, eye, origin, None, None, timestamps)
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_into(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        light: &crate::engine::shadow::LightView,
        target: Target,
        own_globals: Option<&wgpu::BindGroup>,
        patches: &[[f32; 4]],
        eye: Vec3,
        origin: Vec3,
        entities: Option<&DynamicMesh>,
        figures: Option<&DynamicMesh>,
        timestamps: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) -> u32 {
        use primitive_shared::types::{CHUNK_SIZE_X, CHUNK_SIZE_Z};
        let map = self.map;
        let near = target.is_near();
        let globals = own_globals.unwrap_or(self.globals);
        let near_spare = map.spare.as_ref().and_then(|spare| spare.near.as_ref());
        let (offsets_buffer, indirect_buffer) = match (target, &map.spare, near_spare) {
            (Target::Near, _, _) => (&map.near_offsets, &map.near_indirect),
            // The spares are only ever drawn in strips (`draw_spare`,
            // `draw_near_spare`), which draw a call at a time and never
            // write the indirect list.
            (Target::Spare, Some(spare), _) => (&spare.offsets, &map.indirect),
            (Target::NearSpare, _, Some(near)) => (&near.offsets, &map.near_indirect),
            (Target::NearSpare, _, None) => (&map.near_offsets, &map.near_indirect),
            _ => (&map.offsets, &map.indirect),
        };

        // Nothing below the lowest receiver can shade one: the sun is up.
        // **A margin lower than this eye can see**, because the picture is
        // kept while the camera walks up to `shadow::MARGIN` from where it
        // was taken, and a camera that has since walked down a slope sees
        // receivers this one cannot.
        let lowest = eye.y - light.radius - crate::engine::shadow::MARGIN;
        // **Taken in parts** (`shadow::Plan::patches`): only the chunks whose
        // footprint in the picture meets a part are drawn, and each part is
        // drawn inside its own scissor. Every texel of a part then holds what
        // a whole picture would hold there -- the same casters, the same
        // depths, and a depth test does not care in what order -- so a
        // picture kept and patched is the picture taken again.
        let whole = patches.is_empty();
        let mut casters: Vec<([f32; 4], &GpuMesh, [f32; 4])> = Vec::new();
        for (pos, mesh) in self.chunks.iter() {
            if mesh.leaf_end == 0 || mesh.top < lowest || casters.len() >= MAX_CHUNK_DRAWS {
                continue;
            }
            let x = (pos.x * CHUNK_SIZE_X as i32) as f32 - origin.x;
            let z = (pos.z * CHUNK_SIZE_Z as i32) as f32 - origin.z;
            let low = Vec3::new(x, lowest.max(0.0) - origin.y, z);
            let high = Vec3::new(
                x + CHUNK_SIZE_X as f32,
                mesh.top - origin.y,
                z + CHUNK_SIZE_Z as f32,
            );
            if let Some(footprint) = light.footprint(low, high) {
                if whole || patches.iter().any(|patch| crate::engine::shadow::patches_meet(*patch, footprint)) {
                    casters.push(([x, -origin.y, z, 0.0], mesh, footprint));
                }
            }
        }
        let offsets: Vec<[f32; 4]> = casters.iter().map(|(offset, _, _)| *offset).collect();
        if !offsets.is_empty() {
            self.queue.write_buffer(offsets_buffer, 0, bytemuck::cast_slice(&offsets));
        }

        // The solid ranges -- one indirect call where the driver takes it.
        // Into the main picture, the faces turned away from the sun, by
        // direction group as the main pass builds them; into the near one,
        // every solid face, the whole solid range of a chunk end to end
        // (`shadow::NEAR_SOLID_CASTER_CULL` says why, and why only there).
        let closed = near && !crate::engine::shadow::hollow_rock();
        let ranges_of = |offset: &[f32; 4], mesh: &GpuMesh| {
            if !closed {
                let chunk_min = [offset[0] + origin.x, offset[1] + origin.y, offset[2] + origin.z];
                return solid_ranges_facing(
                    crate::engine::shadow::ShadowMap::group_eye(light.direction, chunk_min),
                    chunk_min,
                    &mesh.solid_groups,
                    (mesh.up_faces_from, mesh.down_faces_to),
                    None,
                );
            }
            let mut all = Ranges::new();
            all.push(0, mesh.solid_groups[6]);
            all
        };
        // The indirect list is for the whole picture; a part draws its few
        // chunks a call at a time.
        let multi_draw = self.multi_draw && whole;
        let mut sub_draws: Vec<IndirectDraw> = Vec::new();
        if multi_draw {
            for (slot, (offset, mesh, _)) in casters.iter().enumerate() {
                for (from, to) in ranges_of(offset, mesh).iter() {
                    let range = mesh.indices(from, to);
                    sub_draws.push(IndirectDraw {
                        index_count: range.end - range.start,
                        instance_count: 1,
                        first_index: range.start,
                        base_vertex: mesh.base_vertex(),
                        first_instance: slot as u32,
                    });
                }
            }
            if !sub_draws.is_empty() {
                self.queue.write_buffer(indirect_buffer, 0, bytemuck::cast_slice(&sub_draws));
            }
        }

        let resolution = if near { crate::engine::shadow::near_resolution(map.resolution) } else { map.resolution };
        let regions: Vec<Option<([f32; 4], [u32; 4])>> = if whole {
            vec![None]
        } else {
            patches
                .iter()
                .filter_map(|patch| crate::engine::shadow::patch_scissor(*patch, resolution).map(|scissor| Some((*patch, scissor))))
                .collect()
        };
        let cut_out_leaves = crate::engine::shadow::leaf_caster_is_cut_out(self.mode);
        let mut draws = 0u32;
        let mut pass = map.begin_pass(encoder, timestamps, target, whole);
        for region in regions {
            // Which chunks this part draws: all of them for the whole
            // picture, those whose footprint meets the part otherwise.
            let wanted =
                |footprint: &[f32; 4]| region.is_none_or(|(patch, _)| crate::engine::shadow::patches_meet(patch, *footprint));
            if let Some((_, [x, y, width, height])) = region {
                pass.set_scissor_rect(x, y, width, height);
                pass.set_pipeline(&map.patch_clear);
                pass.draw(0..3, 0..1);
                draws += 1;
            }
            pass.set_pipeline(if near { &map.near_solid_caster } else { &map.solid_caster });
            pass.set_bind_group(0, globals, &[]);
            pass.set_vertex_buffer(0, self.arena.vertex_buffer.slice(..));
            pass.set_vertex_buffer(1, offsets_buffer.slice(..));
            pass.set_index_buffer(self.arena.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            if multi_draw {
                if !sub_draws.is_empty() {
                    pass.multi_draw_indexed_indirect(indirect_buffer, 0, sub_draws.len() as u32);
                    draws += 1;
                }
            } else {
                for (slot, (offset, mesh, footprint)) in casters.iter().enumerate() {
                    if !wanted(footprint) {
                        continue;
                    }
                    for (from, to) in ranges_of(offset, mesh).iter() {
                        pass.draw_indexed(mesh.indices(from, to), mesh.base_vertex(), instance(slot));
                        draws += 1;
                    }
                }
            }

            // Leaves: cut out at the Soft step, so a canopy's shadow has its
            // holes, and whole cells at the Hard one, so the map says what the
            // voxel walk says. `shadow::leaf_caster_is_cut_out`.
            //
            // **A crown built as a shell casts whole**, at either step: past
            // the see-through line (`lod::leaves_see_through_at`, eight chunks
            // at ULTRA) the crown is drawn as an opaque shell with nothing
            // inside, and cut out it cast the lace of two leaves -- the top of
            // the shell and the bottom -- where the solid it is drawn as
            // casts a solid shadow. Cut out it was also the dearer half of
            // the picture: those chunks are most of a 192-block square, and a
            // cut-out has a fragment stage where the whole leaf has none.
            // `PRIMITIVE_OPT_SHELL_SHADOWS=0` is the cut-out, as before.
            let shells_whole = cut_out_leaves && crate::engine::opt::shell_shadows();
            let mut bound_leaves = false;
            for shells in [false, true] {
                let mut bound = false;
                for (slot, (_, mesh, footprint)) in casters.iter().enumerate() {
                    if !self.cast_leaves || !self.plants.crowns_cast() || mesh.leaf_end <= mesh.solid_indices || !wanted(footprint) {
                        continue;
                    }
                    if (mesh.leaves_solid && shells_whole) != shells {
                        continue;
                    }
                    if !bound {
                        pass.set_pipeline(if cut_out_leaves && !shells { &map.cutout_caster } else { &map.whole_leaf_caster });
                        pass.set_bind_group(0, globals, &[]);
                        pass.set_bind_group(1, self.textures, &[]);
                        bound = true;
                        bound_leaves = true;
                    }
                    pass.draw_indexed(mesh.indices(mesh.solid_indices, mesh.leaf_end), mesh.base_vertex(), instance(slot));
                    draws += 1;
                }
            }

            // Grass, flowers, ferns and crops, when asked for. The sprite range
            // holds the flames too; `fs_shadow_plant` leaves them out.
            if self.plants.sprites_cast() {
                let mut bound_plants = false;
                for (slot, (_, mesh, footprint)) in casters.iter().enumerate() {
                    if mesh.sprite_end <= mesh.leaf_end || !wanted(footprint) {
                        continue;
                    }
                    if !bound_plants {
                        pass.set_pipeline(&map.plant_caster);
                        pass.set_bind_group(0, globals, &[]);
                        pass.set_bind_group(1, self.textures, &[]);
                        bound_plants = true;
                        bound_leaves = true;
                    }
                    pass.draw_indexed(mesh.indices(mesh.leaf_end, mesh.sprite_end), mesh.base_vertex(), instance(slot));
                    draws += 1;
                }
            }

            // The animals and the falling blocks, through the cut-out for the
            // reason the main pass gives: the hoof tile has a silhouette, and
            // no step turns an animal into a box. Whole into every part: the
            // scissor keeps them to it.
            if let Some(mesh) = entities.filter(|mesh| !mesh.is_empty()) {
                pass.set_pipeline(&map.entity_caster);
                pass.set_bind_group(0, globals, &[]);
                if !bound_leaves {
                    pass.set_bind_group(1, self.textures, &[]);
                }
                pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                pass.set_vertex_buffer(1, self.zero_offset.slice(..));
                pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..mesh.index_count, 0, 0..1);
                draws += 1;
            }

            // The players, whole -- the player's own figure with its head,
            // which the eye never sees (`player_model::append_first_person`) and
            // the sun always does. Not the actor mesh the main pass draws: that
            // carries the block outline and the cracks, and the player's own
            // figure without its head.
            if let Some(mesh) = figures.filter(|mesh| !mesh.is_empty()) {
                pass.set_pipeline(&map.actor_caster);
                pass.set_bind_group(0, globals, &[]);
                pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..mesh.index_count, 0, 0..1);
                draws += 1;
            }
        }
        draws
    }
}

impl GraphicsState {
    /// The shape of the window, which is the shape the interface is laid
    /// out in and hit-tested against.
    ///
    /// **The window's, not the swapchain's.** They are the same number
    /// until `resolution_scale` is turned down, and then they differ by
    /// the rounding in `render_size` -- less than a pixel in a thousand,
    /// but the interface must be hit-tested in the exact space it is
    /// drawn in (see `widgets::Layout`), and the space a finger arrives
    /// in is the window's.
    pub fn aspect(&self) -> f32 {
        self.size.width.max(1) as f32 / self.size.height.max(1) as f32
    }

    /// How big the frame is really drawn -- the number every fill-rate
    /// figure in the F3 line is *per*.
    pub fn render_size(&self) -> crate::platform::Size {
        crate::platform::Size::new(self.config.width, self.config.height)
    }

    /// The share of the window's pixels in force, which is not the
    /// setting when the setting is the automatic choice.
    pub fn resolution_scale(&self) -> f32 {
        scale_for(self.resolution_setting, self.size)
    }

    /// Draw the frame at `scale` of the window from now on.
    ///
    /// `None` asks for the automatic choice, which is made from the
    /// size of the window this game actually woke up in -- on Android
    /// that is not known until the activity hands over a surface, which
    /// is well after the settings file has been read.
    pub fn set_resolution_scale(&mut self, scale: Option<f32>) {
        // As in `set_anisotropy`: the environment override outranks the
        // settings screen for as long as the run lasts.
        let scale = crate::engine::opt::resolution_scale(scale);
        // Bit-exact rather than a tolerance, and on what the frame
        // would come out as rather than on the setting: this runs every
        // time the settings are applied, a reconfigure is a swapchain
        // rebuild, and a visible hitch is a lot to pay for a change of
        // nothing. Stepping from AUTO to the share AUTO had chosen is
        // exactly that change of nothing.
        if scale_for(scale, self.size).to_bits() == self.resolution_scale().to_bits() {
            self.resolution_setting = scale;
            return;
        }
        self.resolution_setting = scale;
        let window = self.size;
        self.resize(window);
    }

    /// How long the GPU spent on the last measured render pass, in
    /// milliseconds.
    ///
    /// `None` on a driver without timestamp queries, and for the first
    /// frames of a session before one has come back. Deliberately not
    /// folded into the frame breakdown: `simulation`, `encode` and
    /// `present` sum to the frame, and this one does not -- it overlaps
    /// all three, because that is what a GPU does.
    pub fn gpu_time_last_frame(&self) -> Option<f32> {
        self.gpu_timing.as_ref().and_then(|timing| timing.last_ms())
    }

    /// The same, split into the stages of the pass -- see
    /// `gpu_timing::STAGES`. `None` where the driver will not write
    /// timestamps inside a pass, which is the case the whole-pass
    /// number exists to still serve.
    pub fn gpu_stage_ms_last_frame(&self) -> Option<[f32; crate::engine::gpu_timing::STAGES.len()]> {
        self.gpu_timing
            .as_ref()
            .and_then(|timing| timing.last_stage_ms())
            .copied()
    }

    /// Switches vsync on or off without restarting.
    ///
    /// Reconfiguring the surface is all it takes, and it is what makes
    /// the setting worth having in the game at all -- a vsync toggle you
    /// have to restart to evaluate is one nobody uses. No-ops when the
    /// mode is already what was asked for, since reconfiguring drops the
    /// swapchain and blinks the window.
    pub fn set_vsync(&mut self, vsync: bool) {
        let wanted = choose_present_mode(vsync, &self.present_modes);
        if self.config.present_mode == wanted {
            return;
        }
        self.config.present_mode = wanted;
        // The window's size, not the frame's: `self.config` carries
        // what the game draws at, and the swapchain is always the
        // window. Handing the config straight over here is the bug that
        // would show up only for a player who changes vsync while the
        // resolution row is turned down -- see `surface_config`.
        self.configure_surface(self.size);
        self.resolved_under.swapchain = self.sample_count;
    }

    /// How much bigger the interface is drawn than it is authored.
    ///
    /// One everywhere the interface was designed -- a desktop window --
    /// and larger on a display that is physically small however many
    /// pixels it has. See `set_ui_scale`.
    /// Sends the map's newly drawn tiles to the card: array layer and
    /// pixels, as `Journal::take_map_uploads` hands them over.
    pub fn upload_map_tiles(&self, tiles: &[(u32, Vec<u8>)]) {
        for (layer, pixels) in tiles {
            self.map_paper.upload(&self.queue, *layer, pixels);
        }
    }

    pub fn ui_scale(&self) -> f32 {
        self.ui_scale
    }

    /// Sets it. Clamped, because it comes from a settings file a player
    /// may edit by hand, and a zero would divide the interface out of
    /// existence while a hundred would draw one letter across the whole
    /// screen -- neither of which leaves a way back to the settings
    /// screen that caused it.
    pub fn set_ui_scale(&mut self, scale: f32) {
        self.ui_scale = if scale.is_finite() {
            scale.clamp(0.5, 4.0)
        } else {
            1.0
        };
    }

    /// Whether there is anything to draw into.
    ///
    /// False while an Android activity is away. `acquire` would fail
    /// against a dead surface anyway, but failing is not the same as
    /// knowing not to try: a frame skipped here costs nothing, where a
    /// frame attempted logs a surface error every sixteen milliseconds
    /// for as long as the player is reading their messages.
    pub fn surface_ready(&self) -> bool {
        self.surface_ready
    }

    /// The window went away. Stop drawing until one comes back.
    ///
    /// Everything except the surface survives -- the device, the
    /// pipelines, the textures, every chunk mesh already on the card.
    /// Android destroys the *window*, not the GPU context, and throwing
    /// away a world's worth of geometry to rebuild it on the way back
    /// would turn a glance at a notification into a ten-second reload.
    pub fn surface_lost(&mut self) {
        self.surface_ready = false;
    }

    /// A new window arrived; draw into that instead.
    ///
    /// Android hands back a *different* native window after the
    /// activity has been away, so the old surface is not merely stale,
    /// it names something that no longer exists. The device is the same
    /// one, which is why nothing else here is rebuilt.
    pub fn recreate_surface(
        &mut self,
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        size: crate::platform::Size,
    ) -> anyhow::Result<()> {
        let size = size.non_zero();
        self.surface = Some(self.instance.create_surface(target)?);
        self.size = size;
        let drawn = render_size(size, scale_for(self.resolution_setting, size));
        self.config.width = drawn.width;
        self.config.height = drawn.height;
        self.configure_surface(size);
        self.scene = create_scene_target(
            &self.device,
            &self.config,
            size,
            &self.sky_blit_layout,
            &self.sky_blit_sampler,
        );
        // The depth buffer and the sky target are sized off the config,
        // and the new window need not be the size the old one was --
        // a phone that was rotated while the game was in the background
        // comes back the other way round.
        self.depth_view = create_depth_view(&self.device, &self.config, self.sample_count);
        self.msaa_view = create_msaa_view(&self.device, &self.config, self.sample_count);
        self.rebuild_reflection();
        // A new swapchain and a new scene target: both fresh, so both
        // are made under the count in force.
        self.resolved_under = ResolvedUnder { scene: self.sample_count, swapchain: self.sample_count };
        self.sky_target = create_sky_target(
            &self.device,
            &self.config,
            &self.sky_blit_layout,
            &self.sky_blit_sampler,
            self.sky_scale,
        );
        self.rebuild_cloud_volume();
        self.surface_ready = true;
        Ok(())
    }

    /// A new window size, in the platform's pixels. What the frame is
    /// drawn at is that through `render_size`.
    pub fn resize(&mut self, new_size: crate::platform::Size) {
        if new_size.width == 0 || new_size.height == 0 {
            return;
        }
        self.size = new_size;
        let drawn = render_size(new_size, scale_for(self.resolution_setting, new_size));
        self.config.width = drawn.width;
        self.config.height = drawn.height;
        self.configure_surface(new_size);
        self.scene = create_scene_target(
            &self.device,
            &self.config,
            new_size,
            &self.sky_blit_layout,
            &self.sky_blit_sampler,
        );
        self.depth_view = create_depth_view(&self.device, &self.config, self.sample_count);
        self.msaa_view = create_msaa_view(&self.device, &self.config, self.sample_count);
        self.rebuild_reflection();
        // A new swapchain and a new scene target: both fresh, so both
        // are made under the count in force.
        self.resolved_under = ResolvedUnder { scene: self.sample_count, swapchain: self.sample_count };
        self.sky_target = create_sky_target(
            &self.device,
            &self.config,
            &self.sky_blit_layout,
            &self.sky_blit_sampler,
            self.sky_scale,
        );
        self.rebuild_cloud_volume();
    }

    /// How much smaller than the frame the sky is drawn.
    ///
    /// 1 puts it straight into the frame, as it always went. Anything
    /// more divides its width and height by that much and stretches the
    /// result back -- a quarter of the pixels at 2, a ninth at 3. See
    /// `sky_blit.wgsl` for what that costs and why it is the only
    /// saving left on this pass.
    /// Writes the next frame out as a PNG. See `engine::capture`.
    ///
    /// Next frame rather than this one, because a frame is drawn from
    /// inside `render` and the caller is nowhere near it -- and because
    /// "the next one" is what somebody asking for a screenshot means.
    /// The card as the adapter described it, and what is in force now: the
    /// developer console's `gpu`.
    pub fn adapter_lines(&self) -> Vec<String> {
        let mut lines = self.adapter_lines.clone();
        lines.push(format!(
            "frame {}x{} of a {}x{} window   msaa {}x   aniso {}x   present {:?}   timestamps {}",
            self.render_size().width,
            self.render_size().height,
            self.size.width,
            self.size.height,
            self.sample_count,
            self.anisotropy,
            self.config.present_mode,
            if self.gpu_timing.is_some() { "yes" } else { "no" },
        ));
        lines
    }

    /// **What the card holds for the game, estimated from sizes and counts**
    /// -- the developer console's `mem`. Nothing here is asked of the
    /// driver, which on most backends will not say and on a phone cannot be
    /// asked at all; each row says what it multiplied, so a wrong guess is a
    /// visible one. Four bytes a pixel is assumed for every colour target.
    pub fn memory_estimate(&self) -> Vec<(&'static str, u64, String)> {
        let frame = self.render_size();
        let (w, h) = (u64::from(frame.width), u64::from(frame.height));
        let samples = u64::from(self.sample_count.max(1));
        let mut rows = Vec::new();
        let swap = u64::from(self.config.width) * u64::from(self.config.height) * 4 * 3;
        rows.push(("swapchain", swap, format!("3 images of {}x{} assumed", self.config.width, self.config.height)));
        let mut targets = w * h * 4 * samples;
        let mut how = format!("depth {w}x{h}x{samples}");
        if self.msaa_view.is_some() {
            targets += w * h * 4 * samples;
            how.push_str(&format!(" + colour x{samples}"));
        }
        if self.scene.is_some() {
            targets += w * h * 4;
            how.push_str(" + scene");
        }
        if self.sky_target.is_some() {
            let scale = u64::from(self.sky_scale.max(1));
            targets += (w / scale) * (h / scale) * 4;
            how.push_str(&format!(" + sky 1/{scale}"));
        }
        rows.push(("render targets", targets, how));
        if let Some(shadows) = self.shadows.as_ref() {
            let main = u64::from(shadows.resolution);
            let near = u64::from(crate::engine::shadow::near_resolution(shadows.resolution));
            rows.push(("shadow pictures", (main * main + near * near) * 4, format!("{main}^2 + near {near}^2, 4 bytes")));
        }
        let side = u64::from(self.textures.resolution);
        let layers = u64::from(self.textures.layer_count);
        rows.push(("block atlas", layers * side * side * 4 * 4 / 3, format!("{layers} layers of {side}^2 + mips")));
        let (used, allocated) = self.arena_usage();
        rows.push(("terrain meshes (card)", allocated, format!("arena: {:.1} MB used, {} chunks", used as f64 / 1_048_576.0, self.chunk_meshes.len())));
        rows
    }

    pub fn request_shot(&mut self, path: std::path::PathBuf) {
        self.pending_shot = Some(path);
    }

    /// How the surface is handing finished frames to the display.
    ///
    /// **Not the vsync setting.** The setting is a request; this is what
    /// the surface agreed to, and on a phone the two part company
    /// often -- `choose_present_mode` asks for Immediate, the surface
    /// offers neither Immediate nor Mailbox, and the frames go out in
    /// FIFO anyway. A frame-rate report that names the setting instead
    /// of the mode is a report that cannot explain its own numbers.
    pub fn present_mode(&self) -> wgpu::PresentMode {
        self.config.present_mode
    }

    /// Samples per pixel the main pass is drawn at.
    ///
    /// Like `present_mode`, what is in force rather than what the
    /// setting asked for: the two differ on any adapter that lacks the
    /// requested count, and a report that cannot say which it is
    /// cannot explain its own frame times.
    pub fn sample_count(&self) -> u32 {
        self.sample_count
    }

    /// The terrain arena's `(used, allocated)` bytes. See `Arena::usage`.
    pub fn arena_usage(&self) -> (u64, u64) {
        self.arena.usage()
    }

    /// The night sky of the world with this seed (`engine::stars`). Called
    /// when a world is joined; the same seed again costs nothing.
    pub fn set_star_seed(&self, seed: u32) {
        self.textures.clouds().paint_stars(&self.queue, seed);
    }

    /// Which cloud layer this device draws at this lighting step
    /// (`engine::clouds`).
    fn cloud_path(&self) -> crate::engine::clouds::CloudPath {
        crate::engine::clouds::path_for(self.lighting, self.backend)
    }

    /// The volume's picture at the frame's size, or none where the deck is
    /// drawn. After every change of size and of lighting step.
    fn rebuild_cloud_volume(&mut self) {
        let volume = self.cloud_path() == crate::engine::clouds::CloudPath::Volume;
        self.cloud_volume = volume.then(|| {
            crate::engine::clouds::CloudVolume::new(
                &self.device,
                &self.cloud_layouts,
                (self.config.width, self.config.height),
                crate::engine::clouds::CloudVolume::gathers(),
                self.lighting,
            )
        });
    }

    pub fn set_sky_scale(&mut self, scale: u32) {
        let scale = scale.clamp(1, 4);
        if scale == self.sky_scale {
            return;
        }
        self.sky_scale = scale;
        self.sky_target = create_sky_target(
            &self.device,
            &self.config,
            &self.sky_blit_layout,
            &self.sky_blit_sampler,
            scale,
        );
    }

    /// Uploads geometry that is entirely opaque (entities, remote
    /// players). Chunks go through `upload_chunk_mesh`, which carries the
    /// opaque/translucent split.
    /// Writes geometry that changes every frame into buffers that don't.
    ///
    /// Falling blocks and other players are rebuilt each frame because
    /// they move each frame. Uploading them with `upload_mesh` meant
    /// *creating two GPU buffers per mesh per frame* -- at sixty frames
    /// a second with both present, more than two hundred allocations a
    /// second, each of which the driver has to track and eventually
    /// free, for data whose size barely changes.
    ///
    /// Here the buffers persist and only their contents are rewritten.
    /// They grow to the next power of two when something bigger arrives
    /// -- a sandslide of a thousand blocks does reallocate, once -- and
    /// never shrink, because the next frame usually wants the same room
    /// again.
    pub fn write_dynamic_mesh<V: Pod>(
        &self,
        target: &mut DynamicMesh,
        vertices: &[V],
        indices: &[u32],
    ) {
        let vertex_bytes = std::mem::size_of_val(vertices);
        let index_bytes = std::mem::size_of_val(indices);
        if vertex_bytes == 0 || index_bytes == 0 {
            target.index_count = 0;
            return;
        }

        if vertex_bytes > target.vertex_capacity {
            target.vertex_capacity = vertex_bytes.next_power_of_two();
            target.vertex_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("dynamic mesh vertex buffer"),
                size: target.vertex_capacity as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if index_bytes > target.index_capacity {
            target.index_capacity = index_bytes.next_power_of_two();
            target.index_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("dynamic mesh index buffer"),
                size: target.index_capacity as u64,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }

        self.queue
            .write_buffer(&target.vertex_buffer, 0, bytemuck::cast_slice(vertices));
        self.queue
            .write_buffer(&target.index_buffer, 0, bytemuck::cast_slice(indices));
        target.index_count = indices.len() as u32;
    }

    /// An empty dynamic mesh, ready to be written into.
    pub fn new_dynamic_mesh(&self) -> DynamicMesh {
        let empty = |label, usage| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: 0,
                usage,
                mapped_at_creation: false,
            })
        };
        DynamicMesh {
            vertex_buffer: empty(
                "dynamic mesh vertex buffer",
                wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            ),
            index_buffer: empty(
                "dynamic mesh index buffer",
                wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            ),
            vertex_capacity: 0,
            index_capacity: 0,
            index_count: 0,
        }
    }

    /// Puts a chunk's geometry on the GPU, replacing whatever was there
    /// for that position.
    ///
    /// Replacing rather than adding matters: a re-meshed chunk arrives
    /// through here every time a block near it changes, and the space
    /// its previous mesh held has to go back to the arena. Doing that
    /// anywhere but inside this call is how a session slowly eats its
    /// own vertex buffer.
    ///
    /// **A refused upload leaves the chunk as it was.** The arena says
    /// no when the world no longer fits in the largest buffer the device
    /// will make (see `engine::arena`); keeping the previous mesh is
    /// better than dropping the one we have, because the previous mesh
    /// is at worst out of date by one block and the alternative is a
    /// hole in the ground the player is standing on.
    pub fn set_chunk_mesh(&mut self, pos: ChunkPos, buffers: &crate::engine::mesh::MeshBuffers) {
        let Some((vertex_block, index_block)) = self.arena.upload(
            &self.device,
            &self.queue,
            &buffers.vertices,
            &buffers.indices,
        ) else {
            return;
        };
        let count = buffers.indices.len() as u32;
        let mesh = GpuMesh {
            vertex_block,
            index_block,
            num_indices: count,
            solid_indices: buffers.solid_index_count.min(count),
            leaf_end: buffers.leaf_end.min(count),
            sprite_end: buffers.sprite_end.min(count),
            twig_from: buffers.twig_from.min(count),
            leaves_solid: buffers.leaves_solid,
            shines: buffers.shines,
            solid_groups: buffers.solid_groups.map(|end| end.min(count)),
            up_faces_from: buffers.up_faces_from,
            down_faces_to: buffers.down_faces_to,
            top: buffers.top,
        };
        let mut top = buffers.top;
        // Shown whole until the walk has been over it: a column must never
        // be missing for a frame because it is new. See `sections::Shown`.
        self.chunk_sections.insert(pos, ColumnSections::new(&buffers.sections));
        self.note_section_change(pos);
        if let Some(old) = self.chunk_meshes.insert(pos, mesh) {
            self.arena.free(old.vertex_block, old.index_block);
            top = top.max(old.top);
        }
        self.touch_shadows(pos, top);
    }

    /// Walks the sections again from the eye if it has moved into another
    /// one, if a mesh beside the eye has changed, or if meshes further off
    /// have come or gone and the last walk is twenty frames old; and files
    /// what each column shows.
    ///
    /// **Not every frame**: the answer depends on nothing but the eye's
    /// section and the meshes, and the frustum is not part of it, so
    /// turning the head costs nothing here. **And not on every mesh**:
    /// while the world streams in one lands nearly every frame, and a
    /// column that landed since the walk is drawn whole anyway -- so a
    /// far column waiting for the walk costs triangles, never a hole. It
    /// was every fourth frame, and at a walk of 6 ms that was a hitch
    /// every fourth frame for the whole of the streaming. A change beside
    /// the eye is the player's own digging, and is walked the next frame:
    /// the cave behind a hole they have just opened is never missing.
    fn update_section_walk(&mut self, eye: glam::DVec3) {
        use primitive_shared::types::{CHUNK_SIZE_X, CHUNK_SIZE_Z};
        const WALK_EVERY: u32 = 20;
        let eye_chunk = ChunkPos::new(
            (eye.x.floor() as i32).div_euclid(CHUNK_SIZE_X as i32),
            (eye.z.floor() as i32).div_euclid(CHUNK_SIZE_Z as i32),
        );
        let eye_section = (eye.y.floor() as i32).div_euclid(primitive_shared::packed::SECTION_HEIGHT as i32);
        self.frames_since_walk = self.frames_since_walk.saturating_add(1);
        let moved = self.walked_from != Some((eye_chunk, eye_section));
        let due = self.changed_near_eye || (self.sections_changed && self.frames_since_walk >= WALK_EVERY);
        if !moved && !due {
            return;
        }
        self.walked_from = Some((eye_chunk, eye_section));
        self.sections_changed = false;
        self.changed_near_eye = false;
        self.frames_since_walk = 0;
        // Out to the farthest column loaded, so nothing loaded is outside
        // the walk; a column outside it would be drawn whole regardless.
        let radius = self
            .chunk_sections
            .keys()
            .map(|pos| (pos.x - eye_chunk.x).abs().max((pos.z - eye_chunk.z).abs()))
            .max()
            .unwrap_or(0)
            .min(64);
        let columns = self.chunk_sections.iter().map(|(pos, column)| {
            let top = self.chunk_meshes.get(pos).map_or(f32::MIN, |mesh| mesh.top);
            ((pos.x - eye_chunk.x, pos.z - eye_chunk.z), &column.index.joins, top)
        });
        let started = std::time::Instant::now();
        let shown = self.section_walk.run(eye.y as f32, radius, columns);
        for (pos, column) in self.chunk_sections.iter_mut() {
            column.show(shown((pos.x - eye_chunk.x, pos.z - eye_chunk.z)));
        }
        self.section_walks += 1;
        self.section_walk_ms += started.elapsed().as_secs_f32() * 1000.0;
    }

    /// A column's mesh came or went: walk again, soon if it is beside the
    /// eye. See `update_section_walk`.
    fn note_section_change(&mut self, pos: ChunkPos) {
        self.sections_changed = true;
        if let Some((eye, _)) = self.walked_from {
            if (pos.x - eye.x).abs() <= 1 && (pos.z - eye.z).abs() <= 1 {
                self.changed_near_eye = true;
            }
        }
    }

    /// Forgets one chunk, giving its space back.
    pub fn drop_chunk_mesh(&mut self, pos: ChunkPos) {
        if let Some(old) = self.chunk_meshes.remove(&pos) {
            self.arena.free(old.vertex_block, old.index_block);
            self.touch_shadows(pos, old.top);
        }
        if self.chunk_sections.remove(&pos).is_some() {
            self.note_section_change(pos);
        }
    }

    /// Forgets the whole world -- leaving a session, or joining another.
    pub fn clear_chunk_meshes(&mut self) {
        for (_, mesh) in self.chunk_meshes.drain() {
            self.arena.free(mesh.vertex_block, mesh.index_block);
        }
        self.chunk_sections.clear();
        self.walked_from = None;
        self.arena.release_all();
        self.shadow_cache.forget();
        self.near_cache.forget();
        self.lamp_volume = None;
    }

    /// Tells the kept shadow picture that a chunk's geometry changed, up to
    /// `top` -- the higher of the old mesh's and the new one's, because a
    /// tree that has just been cut down has to leave the picture as surely
    /// as one that has just grown has to enter it. See
    /// `shadow::ShadowCache::touch`.
    fn touch_shadows(&mut self, pos: ChunkPos, top: f32) {
        use primitive_shared::types::{CHUNK_SIZE_X, CHUNK_SIZE_Z};
        let (width, depth) = (CHUNK_SIZE_X as f64, CHUNK_SIZE_Z as f64);
        let min = glam::DVec3::new(f64::from(pos.x) * width, 0.0, f64::from(pos.z) * depth);
        let max = min + glam::DVec3::new(width, f64::from(top), depth);
        self.shadow_cache.touch(min, max);
        // The fires' volume, if the chunk lies under it. Across the whole
        // height, because a volume is a cube round the eye and a chunk's
        // mesh says nothing of which of its rows changed.
        if let Some(volume) = &self.lamp_volume {
            let side = crate::engine::lamp_shadow::SIDE as i32;
            let (x0, z0) = (pos.x * CHUNK_SIZE_X as i32, pos.z * CHUNK_SIZE_Z as i32);
            self.lamp_volume_stale |= x0 < volume.min[0] + side
                && x0 + CHUNK_SIZE_X as i32 > volume.min[0]
                && z0 < volume.min[2] + side
                && z0 + CHUNK_SIZE_Z as i32 > volume.min[2];
        }
    }


    // One argument per thing that can be drawn this frame. Bundling
    // them into a struct would move the same list somewhere else and
    // add a lifetime to it.
    #[allow(clippy::too_many_arguments)]
    /// Waits for an image to draw into, and hands it over.
    ///
    /// This is the frame's one unavoidable block, and moving it here --
    /// out of `render`, where it used to sit -- is the whole of the
    /// input-lag fix. Under vsync the swapchain hands back an image
    /// only when the display is ready for one, so this call sleeps for
    /// most of the gap between frames.
    ///
    /// It used to sleep at the *end* of the frame: read the mouse,
    /// simulate the world, record every draw, and only then stand and
    /// wait. Everything the player saw had therefore been decided a
    /// full frame before it was shown -- the mouse had already moved
    /// on, and no amount of frame rate closed the gap, because the gap
    /// was the wait itself.
    ///
    /// Called first instead, the wait happens *before* the mouse is
    /// read. The frame then starts at the moment the display is ready
    /// for it and draws the newest input there is, so what appears is
    /// as young as the machine can make it.
    ///
    /// **And before the swapchain, the GPU.** Waiting for the swapchain is
    /// waiting for the display; it is not waiting for the card. When the card
    /// is the slow part -- seventy frames a second on a machine that could
    /// build three hundred -- the CPU records frames faster than they are
    /// drawn, the driver queues two or three of them, and every one of those
    /// was built from input that is already that many frames old by the time
    /// it is lit. That queue is the "огромный инпут-лаг при 74 кадрах". So the
    /// frame first waits for the last one it submitted to be finished on the
    /// GPU: nothing is ever queued behind the frame being drawn, and the input
    /// read next is at most one frame from the screen. What it costs is a few
    /// frames a second when the card is the limit, which is the trade every
    /// low-latency mode makes.
    pub fn acquire(&mut self) -> Result<Frame, wgpu::SurfaceError> {
        let waited = std::time::Instant::now();
        if let Some(index) = self.last_submission.take() {
            self.device.poll(wgpu::Maintain::WaitForSubmissionIndex(index));
        }
        // The swapchain's half of `set_msaa`: at full size its images are
        // what the pass resolves into, and an image that has taken one
        // count's resolves must not take another's. See `ResolvedUnder`.
        if self.surface_ready && self.resolved_under.swapchain_is_stale(self.sample_count, self.scene.is_some()) {
            self.configure_surface(self.size);
            self.resolved_under.swapchain = self.sample_count;
        }
        let Some(surface) = &self.surface else {
            // A headless renderer has no swapchain to wait on; the frame
            // bench asks `acquire_offscreen` instead.
            return Err(wgpu::SurfaceError::Lost);
        };
        let output = surface.get_current_texture()?;
        self.acquire_time_last_frame = waited.elapsed();
        Ok(Frame(FrameTarget::Surface(output)))
    }

    /// `acquire` for the headless renderer (`headless`): waits for the
    /// last frame the same way, then hands out a fresh texture of the
    /// window's size to draw into in place of a swapchain image.
    #[cfg(test)]
    pub(crate) fn acquire_offscreen(&mut self) -> Frame {
        if let Some(index) = self.last_submission.take() {
            self.device.poll(wgpu::Maintain::WaitForSubmissionIndex(index));
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("headless frame"),
            size: wgpu::Extent3d { width: self.size.width, height: self.size.height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        Frame(FrameTarget::Offscreen(texture))
    }

    /// The swapchain configured to `size` -- the window's, never the
    /// frame's (`surface_config`) -- where there is a swapchain at all.
    fn configure_surface(&self, size: crate::platform::Size) {
        if let Some(surface) = &self.surface {
            surface.configure(&self.device, &surface_config(&self.config, size));
        }
    }

    pub fn render(
        &mut self,
        // Acquired by the caller, not here. Waiting for a swapchain
        // image is waiting for the display, and where that wait sits
        // decides how old the frame is by the time anyone sees it: wait
        // at the *end*, and everything drawn was decided a whole frame
        // before it appears. See `acquire`.
        frame: Frame,
        camera: &Camera,
        params: &FrameParams,
        scene: &Scene,
    ) {
        let Scene {
            actor_mesh,
            outline_mesh,
            figure_shadow_mesh,
            figures_moved,
            own_figure_moved,
            own_figure_shift,
            own_figure_casts,
            entity_mesh,
            entities_moved,
            mover_boxes,
            own_figure_boxes,
            item_mesh,
            break_mesh,
            track_mesh,
            particle_mesh,
            particles_behind_water,
            hand_mesh,
            arms_mesh,
            own_held_mesh,
            own_item_mesh,
            own_trunk_mesh,
            loading,
            hotbar,
            ui_changed,
        } = *scene;
        // Never more than there is: a count left over from a bigger pool
        // would draw past the end of this frame's buffer.
        let particles_behind_water =
            particle_mesh.map_or(0, |mesh| particles_behind_water.min(mesh.index_count));
        let started = std::time::Instant::now();

        // A frame has started, so space freed a few frames ago -- long
        // enough for the GPU to be done with it -- can be handed out
        // again. See `arena::QUARANTINE_FRAMES`.
        self.arena.begin_frame();
        // **Which sections of which columns sight can reach** from the
        // eye's: see `update_section_walk` and `engine::sections`. Here,
        // before anything borrows the scene, because the walk files its
        // answer into the renderer's own map.
        if self.section_cull {
            self.update_section_walk(camera.position);
        }

        let mut overlay = std::mem::take(&mut self.overlay_scratch);
        let overlay_key = (
            loading.map(f32::to_bits),
            self.aspect().to_bits(),
            params.hurt.to_bits(),
        );
        if self.overlay_key != Some(overlay_key) {
            self.overlay_key = Some(overlay_key);
            overlay_into(&mut overlay, loading, self.aspect(), params.hurt);
            self.queue
                .write_buffer(&self.overlay_buffer, 0, bytemuck::cast_slice(&overlay));
        }
        if ui_changed {
            // Grow rather than truncate. Silently dropping the tail of
            // the UI would show half a server list with no hint why.
            if hotbar.len() > self.hotbar_capacity {
                self.hotbar_capacity = hotbar.len().next_power_of_two();
                self.hotbar_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("hotbar/UI vertex buffer"),
                    size: (self.hotbar_capacity * std::mem::size_of::<HotbarVertex>()) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
            }
            if !hotbar.is_empty() {
                self.queue
                    .write_buffer(&self.hotbar_buffer, 0, bytemuck::cast_slice(hotbar));
            }
            // Recorded even for an empty list: "the interface is now
            // nothing" is a change like any other, and drawing the old
            // count would leave the previous screen's ghost up.
            self.hotbar_vertex_count = hotbar.len() as u32;
        }

        // Built once. It is two matrix constructions (with the trig for
        // the view direction in them) and a multiply, and it was being
        // asked for three times a frame -- for the globals, for its own
        // inverse, and again for the frustum.
        // **Built around the frame's origin rather than around zero.**
        // See `Camera::view_proj_about`: a view matrix built at the
        // world's origin spends its precision on the translation, and
        // everything downstream inherits the loss.
        let origin = params.render_origin;
        let view_proj = camera.view_proj_about(origin);
        let camera_rel = (camera.position - origin.as_dvec3()).as_vec3();

        // **The sun's camera, when there is a shadow to draw.** `None`
        // with the setting off, under the speck hunt, and whenever the
        // beam is too weak to cast one -- all night, and under a closed
        // storm deck. On such a frame no shadow pass runs and the terrain
        // goes through its ordinary pipelines, so a night with shadows
        // switched on costs what a night without them does.
        //
        // **...and whether the picture has to be taken again**, which on
        // most frames it does not: it is a picture of the world, and it is
        // kept until the sun steps, the camera walks out of its margin, a
        // chunk in it changes, or something that moves is in the world.
        // See `shadow::ShadowCache`.
        let resolution = self
            .shadows
            .as_ref()
            .map(|map| map.resolution)
            .filter(|_| !params.speck_hunt);
        let strength = crate::engine::shadow::strength(params.sun_direction, params.overcast);
        // The player's own figure moved, and only the near picture need
        // follow it. See `NearCache::figure_due`; asked of the picture as it
        // stands, before this frame's plan can retake it.
        let own_figure_near_only = own_figure_moved
            && crate::engine::opt::own_figure_near()
            && resolution.is_some_and(|resolution| {
                !self.shadow_cache.figure_needs_main(camera.position, self.shadow_radius, resolution)
            });
        let patches_on = crate::engine::opt::shadow_patches();
        if let (true, Some(boxes)) = (patches_on && resolution.is_some(), mover_boxes) {
            let origin = origin.as_dvec3();
            let world: Vec<[glam::DVec3; 2]> =
                boxes.iter().map(|[low, high]| [low.as_dvec3() + origin, high.as_dvec3() + origin]).collect();
            self.shadow_cache.movers(&world);
        }
        self.shadow_cache.set_spare(self.shadows.as_ref().is_some_and(|map| map.spare.is_some()));
        self.shadow_cache.set_near_spare(
            self.shadows.as_ref().and_then(|map| map.spare.as_ref()).is_some_and(|spare| spare.near.is_some()),
        );
        let shadow_plan = match resolution {
            Some(resolution) if strength > 0.0 => Some(self.shadow_cache.plan(
                params.sun_direction,
                camera.position,
                origin,
                self.shadow_radius,
                resolution,
                strength,
                // **The players' figures move as surely as the animals do.**
                // Only the animals were asked, so a player walking where none
                // were -- just after respawning, typically -- had their own
                // shadow retaken only when the sun stepped, two or three
                // times a second: a shadow that walked in jerks.
                //
                // **And the animals are asked whether they moved, not
                // whether they are there.** "Any entity in the world" was
                // the rule, and in the bench world that was four things
                // lying still: the picture was retaken thirty times a
                // second for nothing. Measured on a GTX 1050 Ti with the
                // player's own figure off (`PRIMITIVE_FIRST_PERSON_BODY=0`,
                // so nothing else moved): the shadow stage 0.33 ms a frame
                // against 0.02, and the frame's p95 12.7 ms against 4.7.
                // Compared as the figures are (`FigureWatch`); one that goes
                // -- picked up, walked off -- is a change too, so its shadow
                // leaves with it, where "is there one" kept the shadow of the
                // last one in the picture until the sun stepped.
                (if crate::engine::opt::entity_watch() {
                    entities_moved
                } else {
                    entity_mesh.is_some_and(|mesh| !mesh.is_empty())
                })
                    || ((figures_moved || (own_figure_moved && !own_figure_near_only))
                        && figure_shadow_mesh.is_some_and(|mesh| !mesh.is_empty())),
                f64::from(params.elapsed_seconds),
            )),
            _ => None,
        };
        let mut shadow_plan = shadow_plan;
        // `PRIMITIVE_OPT_SHADOW_PATCHES=0`: a part is the whole picture, as
        // it was before there were parts.
        if let Some(plan) = shadow_plan.as_mut().filter(|plan| !patches_on && !plan.patches.is_empty()) {
            plan.redraw = true;
            plan.patches.clear();
        }
        // **The next step, taken ahead, becomes the picture**: before
        // anything draws into the map or binds it, so this frame's patches
        // land in the new picture and every receiver reads it.
        let shadow_swapped = shadow_plan.as_ref().is_some_and(|plan| plan.swapped);
        if let (true, Some(map)) = (shadow_swapped, self.shadows.as_mut()) {
            map.swap_spare();
        }
        // ...and its near picture with it, where that was taken ahead too
        // (`ShadowCache`, "The near picture, taken ahead"): the near cache
        // takes the spare's centre, and is patched below where the main
        // picture is. Only with the parts on -- the movers come into it as
        // parts, and a near spare without them would have no animals.
        let near_swap = shadow_plan.as_mut().and_then(|plan| plan.near_swap.take()).filter(|_| shadow_swapped && patches_on);
        if let (Some(swap), Some(map)) = (&near_swap, self.shadows.as_mut()) {
            map.swap_near_spare();
            self.near_cache.adopt(swap);
        }
        let near_swapped = near_swap.is_some();
        let spare_plan = shadow_plan.as_mut().and_then(|plan| plan.spare.take());
        let light = shadow_plan.as_ref().map(|plan| plan.view);
        let shadow_whole = shadow_plan.as_ref().is_some_and(|plan| plan.redraw);
        let shadow_patches: Vec<[f32; 4]> = shadow_plan.map(|plan| plan.patches).unwrap_or_default();
        let shadow_drawn = shadow_whole || !shadow_patches.is_empty();
        // The near picture round the eye, at several times the density
        // (`shadow::NearCache`): retaken with the main one, and when the eye
        // has walked off its centre.
        //
        // **In parts, as the main one is**: where the main picture took a
        // part, and where the player's own figure was and is. A stride
        // retook the whole near picture on every frame of a walk -- in a
        // forest on the owner's GTX 1050 Ti, 4.8 ms of every frame. The
        // figure's part goes in whenever the picture is patched at all, so
        // the place it last had the figure is always the place it clears.
        let mut near_patches: Vec<[f32; 4]> = Vec::new();
        let near_plan = match (&light, &self.shadows) {
            (Some(light), Some(map)) => {
                let for_figure = own_figure_near_only
                    && self.near_cache.figure_due(
                        f64::from(params.elapsed_seconds),
                        shadow_drawn || shadow_swapped,
                        own_figure_shift,
                        crate::engine::shadow::near_texel(self.shadow_radius, map.resolution),
                    );
                // The main picture's parts go in whenever there are parts at
                // all; the figure's own only where its boxes are known -- a
                // tool that does not say retakes the near picture whole for
                // the figure, as before.
                let figure_parts = own_figure_boxes.filter(|_| patches_on);
                let plan = self.near_cache.plan(
                    light,
                    // A swapped-in picture is a new step, and the near
                    // picture is laid out in its axes: whole, as on any step
                    // -- unless its own spare came in with it.
                    shadow_whole
                        || (shadow_swapped && !near_swapped)
                        || (shadow_drawn && !patches_on)
                        || (for_figure && figure_parts.is_none()),
                    camera_rel,
                    map.resolution,
                );
                if let Some(near) =
                    plan.as_ref().filter(|near| !near.redraw && patches_on && (for_figure || shadow_drawn || near_swapped))
                {
                    // What changed under the near spare's own strips.
                    near_patches.extend(near_swap.iter().flat_map(|swap| swap.patches.iter().copied()));
                    let [scale, x, y, _] = near.uniform[0];
                    near_patches.extend(
                        shadow_patches
                            .iter()
                            .map(|p| [p[0] * scale + x, p[1] * scale + y, p[2] * scale + x, p[3] * scale + y])
                            .filter(|p| crate::engine::shadow::patches_meet(*p, [-1.0, -1.0, 1.0, 1.0])),
                    );
                    if let Some(own) = figure_parts {
                        let pad = 4.0 / crate::engine::shadow::near_resolution(map.resolution) as f32;
                        let at = origin.as_dvec3();
                        let was = self.own_figure_drawn.iter().map(|[low, high]| [(*low - at).as_vec3(), (*high - at).as_vec3()]);
                        for [low, high] in was.chain(own.iter().copied()) {
                            if let Some(r) = near.view.footprint(low, high) {
                                near_patches.push([r[0] - pad, r[1] - pad, r[2] + pad, r[3] + pad]);
                            }
                        }
                    }
                }
                if let (Some(near), Some(own)) = (&plan, own_figure_boxes) {
                    if near.redraw || (figure_parts.is_some() && !near_patches.is_empty()) {
                        let at = origin.as_dvec3();
                        self.own_figure_drawn.clear();
                        self.own_figure_drawn.extend(own.iter().map(|[low, high]| [low.as_dvec3() + at, high.as_dvec3() + at]));
                    }
                }
                plan
            }
            _ => None,
        };
        let (shadow_view_proj, shadow_params, mut shadow_bias) = match (&light, &self.shadows) {
            (Some(light), Some(map)) => light.globals(map.resolution),
            _ => ([[0.0; 4]; 4], [0.0; 4], [0.0; 4]),
        };
        // Written whether or not the sun casts: the fires read it at night.
        shadow_bias[3] = if self.shadow_mode == crate::engine::shadow::Mode::Hard { 1.0 } else { 0.0 };
        // **The fires nearest the eye**, for their shadows. Every frame the
        // map is on, because the eye and the render origin move under them
        // and it is a few hundred bytes -- and written as none when there is
        // no volume, or a volume taken with a fire in it would go on casting
        // from where that fire used to be.
        let lamps_lit = match &self.shadows {
            Some(map) if !params.speck_hunt => {
                let mut uniform: crate::engine::lamp_shadow::LampUniform = match &self.lamp_volume {
                    Some(volume) => volume.uniform(camera.position.as_vec3(), origin, self.fire_shadows),
                    None => bytemuck::Zeroable::zeroed(),
                };
                if let Some(near) = &near_plan {
                    uniform.near = near.uniform;
                }
                self.queue.write_buffer(&map.lamp_buffer, 0, bytemuck::bytes_of(&uniform));
                uniform.volume[3] > 0.0
            }
            _ => false,
        };

        let globals = Globals {
            view_proj: view_proj.to_cols_array_2d(),
            camera_pos: [camera_rel.x, camera_rel.y, camera_rel.z, 0.0],
            sun: [
                params.sun_direction.x,
                params.sun_direction.y,
                params.sun_direction.z,
                params.sun_intensity,
            ],
            fog_color: [
                params.fog_color.x,
                params.fog_color.y,
                params.fog_color.z,
                1.0,
            ],
            fog_params: [
                params.fog_start,
                params.fog_end,
                params.ambient,
                self.aspect(),
            ],
            extra: [
                params.block_light_boost,
                params.ao_strength,
                if params.underwater { 1.0 } else { 0.0 },
                if params.fog_enabled { 1.0 } else { 0.0 },
            ],
            // Zero when filtering is off, which is the shader's signal
            // to take the plain nearest path instead of the snapped,
            // explicit-gradient one.
            texture_params: [
                if self.anisotropy > 1 {
                    self.textures.resolution as f32
                } else {
                    0.0
                },
                // How much bigger the interface is drawn than it is
                // authored -- read by `hotbar.wgsl` and `overlay.wgsl`.
                self.ui_scale,
                params.carried_light,
                // The speck hunt. See `FrameParams::speck_hunt`.
                if params.speck_hunt { 1.0 } else { 0.0 },
            ],
            inv_view_proj: view_proj.inverse().to_cols_array_2d(),
            sky_params: [
                params.time_of_day,
                params.cloudiness,
                params.elapsed_seconds,
                params.overcast.clamp(0.0, 1.0),
            ],
            render_origin: [origin.x, origin.y, origin.z, 0.0],
            // A projection and nothing else: the hand's geometry is
            // already in view space, so there is no view matrix to
            // apply. A one-centimetre near plane, because the nearest
            // knuckle is closer than the world's near plane would allow,
            // and a far plane of four blocks, because nothing drawn by
            // this pipeline is further away than an arm's length.
            anim: [
                self.textures.flame_layer() as f32,
                crate::engine::texture::FLAME_FRAMES as f32,
                crate::engine::texture::FLAME_FPS,
                crate::engine::texture::ANIMATED_LAYERS as f32,
            ],
            hand_view_proj: glam::Mat4::perspective_rh(
                HAND_FOV_Y,
                self.aspect(),
                0.01,
                4.0,
            )
            .to_cols_array_2d(),
            sun_color: [
                params.sun_color.x,
                params.sun_color.y,
                params.sun_color.z,
                0.0,
            ],
            fill_color: [
                params.fill_color.x,
                params.fill_color.y,
                params.fill_color.z,
                0.0,
            ],
            shadow_view_proj,
            shadow_params,
            shadow_bias,
            horizon_glow: params.horizon_glow.to_array(),
            sun_haze: params.sun_haze.to_array(),
            glow_dir: {
                let mut bearing = glow_dir(params.sun_direction);
                bearing[1] = params.cloud_drift.x;
                bearing[3] = params.cloud_drift.y;
                bearing
            },
            moon: params.moon,
            // y: the horizon's curve (`FrameParams::curvature`), in the
            // spare slot beside the rain for `glow_dir`'s reason: a new field
            // on the end is a line in every shader that declares the block,
            // for one number two of them read.
            //
            // z: the level the shadow casters cut a leaf's holes from, for
            // the main picture here and the near one in its own copy below
            // (`shadow::leaf_shadow_level`). The casters read nothing else of
            // this word.
            weather: [
                params.rain.clamp(0.0, 1.0),
                params.curvature.max(0.0),
                light.as_ref().map_or(0.0, |light| {
                    crate::engine::shadow::leaf_shadow_uniform(light.texel, self.textures.resolution)
                }),
                0.0,
            ],
            breeze: params.breeze.uniform(params.blade_line),
            stars: params.stars,
        };
        self.queue
            .write_buffer(&self.globals_buffer, 0, bytemuck::bytes_of(&globals));
        // **The mirror's own globals**: the same block, seen from under the
        // water's plane (`reflection::mirror_view_proj`). Only at the Full
        // step, over open water, and never from under it -- a swimmer looks
        // up at the lid's underside, which mirrors nothing in this game.
        let mirror_plane = params
            .water_plane
            .filter(|_| self.mirror_pipelines.is_some() && self.reflection.has_mirror() && !params.underwater)
            .map(|height| (height - f64::from(origin.y)) as f32);
        let mirror_globals = mirror_plane.map(|plane| {
            let (view_proj, eye) = crate::engine::reflection::mirror_view_proj(
                camera.view_to_world_about(origin).inverse(),
                camera.fov_y_radians,
                camera.aspect,
                camera.z_near,
                camera.z_far,
                camera_rel,
                plane,
            );
            Globals {
                view_proj: view_proj.to_cols_array_2d(),
                inv_view_proj: view_proj.inverse().to_cols_array_2d(),
                camera_pos: [eye.x, eye.y, eye.z, globals.camera_pos[3]],
                ..globals
            }
        });
        self.reflection.write(
            &self.queue,
            mirror_plane,
            (self.config.width, self.config.height),
            mirror_globals.as_ref().map(bytemuck::bytes_of),
        );
        // The near picture's casters read the same globals through its own
        // camera: a copy, written only on a frame that takes the picture.
        // Whole pictures: the `[F3]` line's count means what it always
        // meant, and a part is not a picture.
        // A spare swapped in counts: it is a new picture of the sun, which
        // is what the count is asked about, though no one frame paid for it.
        self.shadow_pictures.0 += u32::from(shadow_whole || shadow_swapped);
        self.shadow_pictures.1 += u32::from(near_swapped || near_plan.as_ref().is_some_and(|near| near.redraw));
        // The next step's strips read the same globals through its camera:
        // a copy, as for the near picture.
        let (spare_strips, near_spare_strips) = match (&spare_plan, self.shadows.is_some()) {
            (Some(spare), true) => {
                if !spare.pieces.is_empty() {
                    let spare_globals = Globals { shadow_view_proj: spare.view.view_proj.to_cols_array_2d(), ..globals };
                    self.queue.write_buffer(&self.spare_globals_buffer, 0, bytemuck::bytes_of(&spare_globals));
                }
                // Its near picture's, as the near picture's own are written.
                let near = spare.near.as_ref().filter(|near| !near.pieces.is_empty());
                if let Some(near) = near {
                    let mut weather = globals.weather;
                    weather[2] = crate::engine::shadow::leaf_shadow_uniform(near.view.texel, self.textures.resolution);
                    let near_globals = Globals { shadow_view_proj: near.view.view_proj.to_cols_array_2d(), weather, ..globals };
                    self.queue.write_buffer(&self.near_spare_globals_buffer, 0, bytemuck::bytes_of(&near_globals));
                }
                (!spare.pieces.is_empty(), near.is_some())
            }
            _ => (false, false),
        };
        let spare_drawn = spare_strips || near_spare_strips;
        let near_drawn = match (&near_plan, self.shadows.is_some()) {
            (Some(near), true) if near.redraw || !near_patches.is_empty() => {
                let mut weather = globals.weather;
                weather[2] = crate::engine::shadow::leaf_shadow_uniform(near.view.texel, self.textures.resolution);
                let near_globals = Globals { shadow_view_proj: near.view.view_proj.to_cols_array_2d(), weather, ..globals };
                self.queue.write_buffer(&self.near_globals_buffer, 0, bytemuck::bytes_of(&near_globals));
                Some(near.view)
            }
            _ => None,
        };

        // **The heat haze: only when something is hot, and only then a
        // second pass.** With nothing hot in view -- every night, every
        // cool day, every frame with the row off -- this is false and the
        // frame is the one pass it always was, byte for byte. When it is
        // true the world is resolved into the haze's own texture, and the
        // pass is broken before the hand (below) to draw it back bent.
        let frame_size = (self.config.width.max(1), self.config.height.max(1));
        if self.heat_haze.as_ref().is_some_and(|h| h.size() != frame_size || h.samples != self.sample_count) {
            self.heat_haze = Some(crate::engine::haze::HazeTarget::new(
                &self.device,
                self.config.format,
                frame_size,
                self.sample_count,
                depth_format(),
            ));
        }
        let hazy = !params.speck_hunt && params.heat_haze.is_visible() && self.heat_haze.is_some();
        if let Some(haze) = self.heat_haze.as_ref().filter(|_| hazy) {
            let block = params.heat_haze.uniform(
                view_proj,
                origin,
                camera.eye_from(origin),
                camera.forward(),
                self.aspect(),
                params.elapsed_seconds,
            );
            haze.write(&self.queue, &block);
        }

        // **The sun in the eye** (`engine::sun_fx`): nothing at all unless the
        // row is on and the light is in front of the eye with something of it
        // left. The glare and the ghosts are one draw over the finished world;
        // the shafts need the world in a texture, as the haze does, and break
        // the pass after the particles -- so a frame with the sun out of view
        // is the frame it always was.
        if self.sun_fx.as_ref().is_some_and(|fx| fx.samples != self.sample_count) {
            // Made for another sample count (the MSAA row moved): made again.
            let level = self.sun_fx.take().map(|fx| fx.level).unwrap_or(crate::engine::sun_fx::SunEffects::Off);
            self.set_sun_effects(level);
        }
        let sun_frame = self
            .sun_fx
            .as_ref()
            .filter(|_| !params.speck_hunt)
            .and_then(|_| params.sun_fx.frame(view_proj, self.aspect(), frame_size.1 as f32));
        let sun_sprites = sun_frame.is_some_and(|frame| frame.sprites);
        let sun_ghosts = sun_frame.is_some_and(|frame| frame.ghosts);
        let mut shafts = false;
        if let (Some(fx), Some(frame)) = (self.sun_fx.as_mut(), sun_frame) {
            fx.write(&self.queue, &frame.block);
            shafts = frame.rays && fx.rays_target(&self.device, frame_size).is_some();
        }
        // On a hazy frame the world is the haze's texture, and the shafts are
        // made from that: one bind group, only on such a frame.
        let hazy_world = match (&self.sun_fx, &self.heat_haze) {
            (Some(fx), Some(haze)) if shafts && hazy => Some(fx.frame_group(&self.device, &haze.view)),
            _ => None,
        };

        let output = frame.0;
        let surface_view = output
            .texture()
            .create_view(&wgpu::TextureViewDescriptor::default());
        // Where the frame is drawn: the scene texture when the
        // resolution is scaled down, and the swapchain itself when it
        // is not. Everything below this line is written once and does
        // not know which of the two it is drawing into.
        let view = match &self.scene {
            Some((scene_view, _)) => scene_view,
            None => &surface_view,
        };

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame encoder"),
            });

        // Clearing to the fog colour rather than a fixed sky blue is what
        // makes the fog actually hide the render-distance edge: terrain
        // fades into exactly the colour that's already behind it.
        // White under the speck hunt, because the thing being counted is
        // whatever the terrain fails to paint over. See
        // `FrameParams::speck_hunt`.
        // Graded, as the sky and the fog it stands in for are (`engine::grade`).
        let clear = if params.speck_hunt { Vec3::ONE } else { crate::engine::grade::grade(params.fog_color) };
        let mut draw_calls = 0u32;
        // How many indices the solid pass sent, for the F3 line: the
        // number `solid_ranges_facing` exists to lower.
        let mut solid_indices_sent = 0u32;
        // ...and how many were in view before the groups looking away
        // were left out, so the two can be read off side by side.
        let mut solid_indices_in_view = 0u32;
        // ...and what the cut-out pass sent, which used to be nowhere on
        // the F3 line and is most of the frame. See
        // `GraphicsState::cutout_indices_last_frame`.
        let mut cutout_indices_sent = 0u32;

        // Taken out of `self` for the length of both passes: the marks
        // borrow the query set while the passes borrow the pipelines,
        // and all of it lives here. Put back below, the same way
        // `overlay_scratch` is.
        let mut gpu_timing = self.gpu_timing.take();
        let (timestamp_writes, marks, sky_timestamps, shadow_timestamps, cloud_timestamps, near_timestamps, spare_timestamps) =
            match gpu_timing.as_mut().and_then(|t| t.pass_writes()) {
                Some(w) => (Some(w.main), w.marks, Some(w.sky), Some(w.shadow), Some(w.clouds), Some(w.near), Some(w.spare)),
                None => (None, None, None, None, None, None, None),
            };
        // Closes a stage: the GPU writes the mark when it reaches this
        // point in the pass, so the gap to the previous one is what that
        // stage actually cost. A no-op where the driver will not take
        // timestamps mid-pass.
        let mark = |pass: &mut wgpu::RenderPass<'_>, stage: usize| {
            if let Some(query_set) = marks {
                pass.write_timestamp(query_set, GpuTiming::stage_query(stage));
            }
        };

        // The sun's shadow map, before anything that reads it. Its own
        // pass, because its target is its own: a depth picture from the
        // sun, not the screen. See `draw_shadow_pass`.
        // Only on a frame that retakes it: every other frame reads the
        // picture already in the texture.
        if let (Some(light), Some(map), true) = (&light, &self.shadows, shadow_drawn) {
            let pass = ShadowPass {
                queue: &self.queue,
                map,
                globals: &self.globals_bind_group,
                textures: &self.texture_bind_group,
                arena: &self.arena,
                zero_offset: &self.zero_offset,
                multi_draw: self.multi_draw,
                chunks: &self.chunk_meshes,
                mode: self.shadow_mode,
                cast_leaves: true,
                plants: self.plant_shadows,
            };
            draw_calls += pass.draw_patches(
                &mut encoder,
                light,
                &shadow_patches,
                camera.position.as_vec3(),
                origin,
                entity_mesh,
                figure_shadow_mesh,
                shadow_timestamps,
            );
        }
        if let (Some(spare), Some(map), true) = (&spare_plan, &self.shadows, spare_drawn) {
            // **One `spare` stage for both spares' strips**: the main
            // strips' pass stamps where it begins and the near strips' pass,
            // encoded straight after it, where it ends -- or either stamps
            // both when it is alone. A stage of its own for the near strips
            // would be another pair of queries and another resolve group
            // for a pass that only ever runs beside the main one; and left
            // out of every stage, its time would be in no stage and not in
            // the frame's total either (`gpu_timing::STAGES`, `spare`).
            let (main_stamps, near_stamps) = match spare_timestamps {
                Some(stamps) if spare_strips && near_spare_strips => (
                    Some(wgpu::RenderPassTimestampWrites {
                        query_set: stamps.query_set,
                        beginning_of_pass_write_index: stamps.beginning_of_pass_write_index,
                        end_of_pass_write_index: None,
                    }),
                    Some(wgpu::RenderPassTimestampWrites { beginning_of_pass_write_index: None, ..stamps }),
                ),
                Some(stamps) if spare_strips => (Some(stamps), None),
                stamps => (None, stamps),
            };
            let pass = ShadowPass {
                queue: &self.queue,
                map,
                globals: &self.globals_bind_group,
                textures: &self.texture_bind_group,
                arena: &self.arena,
                zero_offset: &self.zero_offset,
                multi_draw: self.multi_draw,
                chunks: &self.chunk_meshes,
                mode: self.shadow_mode,
                cast_leaves: true,
                plants: self.plant_shadows,
            };
            draw_calls += pass.draw_spare(
                &mut encoder,
                &spare.view,
                &self.spare_globals_bind_group,
                &spare.pieces,
                spare.centre.as_vec3(),
                origin,
                main_stamps,
            );
            if let Some(near) = &spare.near {
                draw_calls += pass.draw_near_spare(
                    &mut encoder,
                    &near.view,
                    &self.near_spare_globals_bind_group,
                    &near.pieces,
                    near.eye.as_vec3(),
                    origin,
                    near_stamps,
                );
            }
        }
        if let (Some(near), Some(map)) = (&near_drawn, &self.shadows) {
            let pass = ShadowPass {
                queue: &self.queue,
                map,
                globals: &self.globals_bind_group,
                textures: &self.texture_bind_group,
                arena: &self.arena,
                zero_offset: &self.zero_offset,
                multi_draw: self.multi_draw,
                chunks: &self.chunk_meshes,
                mode: self.shadow_mode,
                cast_leaves: true,
                plants: self.plant_shadows,
            };
            // Whole when the plan says so, whatever parts were gathered.
            let parts: &[[f32; 4]] = if near_plan.as_ref().is_some_and(|near| near.redraw) { &[] } else { &near_patches };
            draw_calls += pass.draw_near_patches(
                &mut encoder,
                near,
                &self.near_globals_bind_group,
                parts,
                camera.position.as_vec3(),
                origin,
                entity_mesh,
                figure_shadow_mesh,
                near_timestamps,
            );
        }

        // The clouds, marched into their own small picture, before anything
        // that reads it (`engine::clouds`).
        // Timed in a slot of its own on the F3 line (`gpu_timing::STAGES`).
        let clouds_marched = self.cloud_volume.is_some() && self.cloud_march_pipeline.is_some();
        if let (Some(volume), Some(pipelines)) = (&mut self.cloud_volume, &self.cloud_march_pipeline) {
            volume.march(
                &mut encoder,
                &self.queue,
                pipelines,
                &self.globals_bind_group,
                &self.cloud_bind_group,
                view_proj,
                cloud_timestamps,
            );
            draw_calls += 1;
        }

        // The sky, into its own small texture, before the frame proper.
        // Its own pass because it has its own target and no depth; the
        // main pass then stretches the result over whatever the terrain
        // did not cover. See `sky_blit.wgsl`.
        if let Some((sky_view, _)) = &self.sky_target {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sky pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: sky_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        // Nothing is read from underneath: the sky
                        // covers every pixel of its own target.
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: sky_timestamps,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.sky_offscreen_pipeline);
            pass.set_bind_group(0, &self.globals_bind_group, &[]);
            pass.set_bind_group(1, &self.cloud_bind_group, &[]);
            if let Some(volume) = &self.cloud_volume {
                pass.set_bind_group(2, volume.bind_group(), &[]);
            }
            pass.draw(0..3, 0..1);
            draw_calls += 1;
        }
        // The sky's upper half, for the water to mirror (`engine::
        // reflection`), from the globals and the clouds the sky was just
        // drawn with. Not under water: a lid seen from below mirrors nothing.
        if let Some(pipeline) = self.sky_dome_pipeline.as_ref().filter(|_| !params.underwater) {
            self.reflection.take_sky(&mut encoder, pipeline, &self.globals_bind_group, &self.cloud_bind_group);
            draw_calls += 1;
        }
        // **Whether the main pass breaks before the water**, so the water's
        // ray can read the world drawn so far: at the steps that read the
        // screen, and never under water, where nothing is mirrored.
        let before_water = self.reflection.world_before_the_water().filter(|_| !params.underwater);

        {
            let clear = wgpu::LoadOp::Clear(wgpu::Color {
                r: clear.x as f64,
                g: clear.y as f64,
                b: clear.z as f64,
                a: 1.0,
            });
            // Multisampled: draw into the sample buffer and resolve into
            // the swapchain image as the pass ends. The sample buffer is
            // *discarded* -- the resolve is the only reader it has, and
            // storing it would write several frames' worth of pixels to
            // memory for nobody, which on a tile-based GPU is most of
            // what multisampling costs. Everything after the pass (the
            // screenshot, `present`) reads the resolved image, so
            // nothing downstream knows the difference.
            // On a hazy frame the world goes to the haze's texture and
            // only the second pass (after the particles) reaches `view`.
            let world_view = match (&self.heat_haze, self.sun_fx.as_ref().and_then(|fx| fx.rays())) {
                (Some(haze), _) if hazy => &haze.view,
                // ...and on a frame with shafts in it, the shafts' texture.
                (_, Some(target)) if shafts => &target.view,
                _ => view,
            };
            // Broken before the water, the world goes to the reflection's own
            // picture of it first -- resolved there, the samples kept for the
            // water's half, or drawn there on a frame of one sample and put
            // back on `world_view` by the copy (`reflection::Targets::copy_scene`).
            let color_attachment = match (&self.msaa_view, before_water) {
                (Some(samples), Some(resolved)) => wgpu::RenderPassColorAttachment {
                    view: samples,
                    resolve_target: Some(resolved),
                    ops: wgpu::Operations { load: clear, store: wgpu::StoreOp::Store },
                },
                (None, Some(resolved)) => wgpu::RenderPassColorAttachment {
                    view: resolved,
                    resolve_target: None,
                    ops: wgpu::Operations { load: clear, store: wgpu::StoreOp::Store },
                },
                (Some(samples), None) => wgpu::RenderPassColorAttachment {
                    view: samples,
                    resolve_target: Some(world_view),
                    ops: wgpu::Operations {
                        load: clear,
                        store: wgpu::StoreOp::Discard,
                    },
                },
                (None, None) => wgpu::RenderPassColorAttachment {
                    view: world_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: clear,
                        store: wgpu::StoreOp::Store,
                    },
                },
            };
            // **The terrain's two pipelines for this frame.** The shadowed
            // pair only when there is a shadow to read -- a sun casting, or a
            // fire near enough to be handed over; otherwise the ordinary
            // pair, which read nothing of either and are the pipelines the
            // game had before shadows existed. So a night on open ground
            // with shadows on still costs what a night without them does,
            // and a night by a campfire pays for the fire's walk. Everything
            // else in the pass is the same either way.
            let shadowed = self.shadows.as_ref().filter(|_| light.is_some() || lamps_lit);
            let solid_pipeline = shadowed.map_or(&self.chunk_pipeline, |map| &map.solid);
            let cutout_pipeline = shadowed.map_or(&self.cutout_pipeline, |map| &map.cutout);
            // The cut-out in two goes, near: see `opt::cutout_prepass`. The
            // depth draw reads no shadow, so it is the plain one either way;
            // the shading draw is the shadowed one when the frame is.
            let cutout_shade_pipeline = shadowed.map_or(&self.cutout_prepass.shade, |map| &map.cutout_shade);
            let shadow_group = shadowed.map(|map| &map.bind_group);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main pass"),
                color_attachments: &[Some(color_attachment)],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view.attachment,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        // **Nothing reads this buffer after the pass.**
                        // The scene blit samples colour, the screenshot
                        // reads the swapchain, the next frame clears depth
                        // before it draws, and the texture is made with
                        // `RENDER_ATTACHMENT` alone, so nothing *can*
                        // sample it. On a tile-based GPU a store is a copy
                        // of the whole depth buffer out of tile memory for
                        // nobody.
                        //
                        // It was `Store`, and it was measured behind a
                        // switch before it became this: on an Adreno 710
                        // the solid pass came out at 14.20 ms against
                        // 14.40, a difference inside the run's own noise.
                        // Kept anyway, because free and harmless beats free
                        // and conditional -- the picture cannot differ
                        // either way, a store op being what happens after
                        // every test in the pass has already run.
                        //
                        // **Stored when the pass breaks before the water**:
                        // then the water's copy reads it, and the water's
                        // half of the pass tests against it.
                        store: if before_water.is_some() { wgpu::StoreOp::Store } else { wgpu::StoreOp::Discard },
                    }),
                    // The outline's mark (`engine::outline`): cleared with the
                    // depth, read by nothing after the pass, so never stored.
                    stencil_ops: crate::engine::outline::has_stencil()
                        .then_some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }),
                }),
                timestamp_writes,
                occlusion_query_set: None,
            });

            pass.set_pipeline(solid_pipeline);
            pass.set_bind_group(0, &self.globals_bind_group, &[]);
            pass.set_bind_group(1, &self.texture_bind_group, &[]);
            if let Some(group) = shadow_group {
                pass.set_bind_group(2, group, &[]);
            }
            // Only draw what the camera can actually see. At render
            // distance 8 that's typically a third of the loaded chunks;
            // the rest used to be transformed and clipped for nothing.
            let frustum = Frustum::from_view_proj(view_proj);

            // Everything that survives culling, with its squared distance
            // from the camera. Collected once and used by all three
            // passes: frustum-testing every chunk again for the second
            // one would be repeat work, and the list has to be sorted
            // anyway.
            //
            // The mesh itself rather than its position. This used to
            // carry a `ChunkPos` and look the mesh back up in the map on
            // every pass -- three hashes per visible chunk per frame,
            // which at a few hundred chunks is a thousand hash lookups a
            // frame to re-find data we had already found. One `Vec` of
            // borrowed references costs a single allocation instead.
            // Past this, fog has already turned everything into the
            // clear colour, so drawing it changes no pixel.
            //
            // **Why this is free rather than a trade.** The fog is
            // opaque at `fog_end` -- `shade` mixes all the way to the fog
            // colour -- and the buffer is *cleared* to that same colour,
            // which is the whole reason the render-distance edge
            // dissolves instead of showing as a wall. So a chunk beyond
            // it produces exactly the colour that is already there. The
            // sky pass, which fills whatever the terrain did not, agrees
            // too: toward the horizon its gradient becomes the fog
            // colour exactly, for the same reason.
            //
            // It matters because the loaded area is a *square* and sight
            // is a circle: at a render distance of sixteen the corners
            // reach 360 blocks against a fog end of 240, and it is those
            // corners -- a third of the chunks -- that were being drawn
            // to no effect. Measured at 584 draws a frame before and 373
            // after, with the picture identical.
            //
            // Off entirely when the player has turned fog off, where
            // there is no distance past which things stop being visible.
            // The chunk's own radius is added so a chunk is only dropped
            // once *all* of it is past the line.
            //
            // On under water as well, now that the sky there is the fog
            // colour exactly (`fog::UNDERWATER`). It was off, because a
            // submerged chunk finished on the fog colour and the sky
            // behind it on 55% of it -- and the note here said nothing was
            // lost since the frustum threw almost everything away, which
            // it does not: the frustum reaches the whole streamed disc, so
            // every chunk in front of a swimmer was drawn in order to land
            // on one flat colour eighteen blocks out.
            let fog_cull_squared = match params.fog_cull_distance {
                // The chunk's own radius is added so a chunk is dropped
                // only once *all* of it is past the line.
                Some(limit) => (limit + CHUNK_RADIUS) * (limit + CHUNK_RADIUS),
                None => f32::INFINITY,
            };

            let section_cull = self.section_cull;

            let mut draw_order: Vec<DrawEntry> =
                Vec::with_capacity(self.chunk_meshes.len());
            for (pos, gpu_mesh) in self.chunk_meshes.iter() {
                if gpu_mesh.num_indices == 0 {
                    continue;
                }
                // What of the column is in sight, and the frustum asked
                // about that slab rather than the whole 384 blocks of it.
                let mut window = None;
                let column = if section_cull { self.chunk_sections.get(pos) } else { None };
                let in_frustum = match column.map(|column| (column.shown, column)) {
                    Some((crate::engine::sections::Shown::Hidden, _)) => false,
                    Some((crate::engine::sections::Shown::Sections(..), column)) => {
                        window = Some(column.window);
                        frustum.contains_column_slab(*pos, origin, column.low, gpu_mesh.top.max(column.low))
                    }
                    _ => frustum.contains_chunk(*pos, origin),
                };
                if !in_frustum {
                    continue;
                }
                let centre_x = (pos.x as f32 + 0.5) * 16.0;
                let centre_z = (pos.z as f32 + 0.5) * 16.0;
                let dx = centre_x - camera.position.x as f32;
                let dz = centre_z - camera.position.z as f32;
                let distance_squared = dx * dx + dz * dz;
                if distance_squared > fog_cull_squared {
                    continue;
                }
                if draw_order.len() >= MAX_CHUNK_DRAWS {
                    continue;
                }
                // Where this chunk's own zero sits, measured from the
                // frame's origin. Both are whole numbers of blocks and
                // both are near the camera, so this is exact.
                let offset = [
                    (pos.x * primitive_shared::types::CHUNK_SIZE_X as i32) as f32 - origin.x,
                    -origin.y,
                    (pos.z * primitive_shared::types::CHUNK_SIZE_Z as i32) as f32 - origin.z,
                    0.0,
                ];
                draw_order.push((distance_squared, offset, gpu_mesh, window));
            }
            self.chunks_culled_last_frame =
                self.chunk_meshes.len().saturating_sub(draw_order.len());

            // Near to far.
            //
            // The order does not change what an opaque pass *produces* --
            // the depth test settles that -- but it changes how much of it
            // the GPU has to shade. Nearest first, the depth buffer is
            // already populated when the far chunks arrive and most of
            // their fragments are rejected before the fragment shader
            // runs. This used to draw in hash order, which is to say
            // randomly, so a large share of the terrain was shaded and
            // then overwritten by something in front of it.
            //
            // Sorting a few hundred f32 keys is microseconds and does not
            // allocate.
            draw_order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));

            // One upload for the whole world, in the order the passes
            // walk it -- so a chunk's place in `draw_order` is also its
            // instance index in every pass.
            let offsets: Vec<[f32; 4]> = draw_order.iter().map(|(_, offset, _, _)| *offset).collect();
            if !offsets.is_empty() {
                self.queue
                    .write_buffer(&self.chunk_offsets, 0, bytemuck::cast_slice(&offsets));
            }

            // **And one upload of the sub-draws for the solid pass.**
            //
            // The arena already made the *binds* once for the whole
            // world; what was left costing per chunk was the call, and
            // at a render distance of twenty-four that is thirteen
            // hundred of them in this pass alone. Building the list here
            // -- outside the pass, where `draw_order` already exists --
            // lets the pass itself be one call. See `IndirectDraw`.
            // Where the eye is, for `solid_ranges_facing`: in world
            // blocks, like the chunk origins it is compared against.
            // **Both measured from the frame's origin**, the eye and the
            // chunk: each is a few hundred blocks at most there, and the
            // question -- which side of a chunk's face the eye is on -- is
            // answered exactly. In the world the eye was an `f32` with
            // sixteenths between its neighbours a million blocks out, and a
            // face group the eye stood level with was culled or not by a
            // rounding. Height is left in the world, because the up and
            // down faces are tested against planes the mesh keeps in the
            // world (`up_faces_from`), and a height never leaves a few hundred.
            let eye = [camera_rel.x, camera.position.y as f32, camera_rel.z];
            // How far the sprites reach; see the cut-out pass below, which
            // is where the reasoning lives. Taken here because the cut-out
            // sub-draws are listed here.
            let sprite_limit = (params.view_distance * params.detail_distance).powi(2);
            // Inside this, the cut-out goes through the depth prepass; in
            // flat blocks squared, like `sprite_limit`. See the cut-out pass.
            let prepass_limit = (crate::engine::opt::cutout_prepass(0).max(0) as f32 * 16.0).powi(2);
            let mut prepass_draws = 0u32;
            // **The cut-out and water passes are one call each as well**,
            // listed after the solid sub-draws in the same buffer. They were
            // a `draw_indexed` a chunk, and at a render distance of
            // twenty-four that is about nine hundred calls a frame after the
            // solid pass had become one -- every one of them recorded,
            // validated at the end of the pass and handed to the driver on
            // the main thread, for triangles the GPU draws the same either
            // way. The order inside a multi-draw is the order of the list,
            // so the cut-out stays near to far and the water far to near,
            // which is what blending needs.
            let (solid_draws, cutout_draws, water_draws) = if self.multi_draw {
                self.indirect_scratch.clear();
                for (slot, (_, offset, mesh, window)) in draw_order.iter().enumerate() {
                    // Solid leaves ride with the terrain: see the cut-out pass below.
                    let leaves_end = mesh.leaves_solid.then_some(mesh.twig_from);
                    solid_indices_in_view += leaves_end.unwrap_or(mesh.solid_indices);
                    let chunk_min = [offset[0], offset[1], offset[2]];
                    let ranges = solid_ranges_facing_within(
                        eye,
                        chunk_min,
                        &mesh.solid_groups,
                        (mesh.up_faces_from, mesh.down_faces_to),
                        leaves_end,
                        window.as_ref(),
                    );
                    for (from, to) in ranges.iter() {
                        let range = mesh.indices(from, to);
                        solid_indices_sent += to - from;
                        self.indirect_scratch.push(IndirectDraw {
                            index_count: range.end - range.start,
                            instance_count: 1,
                            first_index: range.start,
                            base_vertex: mesh.base_vertex(),
                            first_instance: slot as u32,
                        });
                    }
                }
                let solid = self.indirect_scratch.len();
                for (slot, (distance, _, mesh, _)) in draw_order.iter().enumerate() {
                    let range = cutout_range(
                        (mesh.solid_indices, mesh.twig_from, mesh.leaf_end, mesh.sprite_end),
                        mesh.leaves_solid,
                        *distance <= sprite_limit,
                    );
                    if !range.is_empty() {
                        cutout_indices_sent += range.end - range.start;
                        // Near to far, so the prepass chunks are the first
                        // run of the list and one count says where it ends.
                        if *distance <= prepass_limit {
                            prepass_draws += 1;
                        }
                        let range = mesh.indices(range.start, range.end);
                        self.indirect_scratch.push(IndirectDraw {
                            index_count: range.end - range.start,
                            instance_count: 1,
                            first_index: range.start,
                            base_vertex: mesh.base_vertex(),
                            first_instance: slot as u32,
                        });
                    }
                }
                let cutout = self.indirect_scratch.len() - solid;
                for (slot, (_, _, mesh, _)) in draw_order.iter().enumerate().rev() {
                    if mesh.sprite_end < mesh.num_indices {
                        let range = mesh.indices(mesh.sprite_end, mesh.num_indices);
                        self.indirect_scratch.push(IndirectDraw {
                            index_count: range.end - range.start,
                            instance_count: 1,
                            first_index: range.start,
                            base_vertex: mesh.base_vertex(),
                            first_instance: slot as u32,
                        });
                    }
                }
                let water = self.indirect_scratch.len() - solid - cutout;
                if !self.indirect_scratch.is_empty() {
                    self.queue.write_buffer(
                        &self.indirect,
                        0,
                        bytemuck::cast_slice(&self.indirect_scratch),
                    );
                }
                (solid as u32, cutout as u32, water as u32)
            } else {
                (0, 0, 0)
            };
            // Where each pass's sub-draws start in the buffer, in bytes.
            let sub_draw = std::mem::size_of::<IndirectDraw>() as u64;
            let cutout_at = u64::from(solid_draws) * sub_draw;
            let water_at = u64::from(solid_draws + cutout_draws) * sub_draw;

            // The terrain lives in two shared buffers, so the binds
            // happen once for the whole world instead of twice per
            // chunk. Everything below is one `draw_indexed` per chunk
            // per pass and nothing else -- which is the entire reason
            // the arena exists. See `engine::arena`.
            pass.set_vertex_buffer(0, self.arena.vertex_buffer.slice(..));
            pass.set_vertex_buffer(1, self.chunk_offsets.slice(..));
            pass.set_index_buffer(
                self.arena.index_buffer.slice(..),
                wgpu::IndexFormat::Uint32,
            );

            if self.multi_draw {
                if solid_draws > 0 {
                    // **Rejected: a depth prepass here**, the classic cure
                    // for an opaque pass that shades pixels it then paints
                    // over. It was built, measured on two machines and
                    // taken out. The solid pass, the same seat, the same
                    // frame:
                    //
                    // ```text
                    //                GTX 1050 Ti     Adreno 710
                    //   one pass      4.085 ms        14.40 ms
                    //   prepass      19.634 ms        17.04 ms
                    // ```
                    //
                    // It buys nothing because the draw order below is
                    // already near to far: by the time a far chunk is
                    // drawn the depth in front of it is written and its
                    // fragments are rejected anyway. What it costs is every
                    // triangle a second time -- and this pass sends a
                    // triangle every three pixels, so triangles are exactly
                    // what it cannot afford to double. On the desktop it
                    // cost more still, because wgpu will not take a
                    // pipeline with no colour target against a pass that
                    // has one, so even the depth-only draw carried an
                    // attachment and missed the driver's double-rate depth
                    // path.
                    pass.multi_draw_indexed_indirect(&self.indirect, 0, solid_draws);
                    draw_calls += 1;
                }
            } else {
            for (slot, (_, offset, gpu_mesh, window)) in draw_order.iter().enumerate() {
                // A chunk whose leaves are drawn solid can have them in
                // *this* draw.
                //
                // The two ranges are adjacent in the index buffer --
                // solid first, leaves immediately after -- so when the
                // leaves are going through this same pipeline anyway,
                // one draw over both is the same triangles for one call
                // instead of two. At a render distance of eight that is
                // forty-odd calls a frame, and a call measured at 0.85
                // microseconds. `solid_ranges_facing` joins them for
                // the same reason it joins the direction groups.
                let leaves_end = gpu_mesh.leaves_solid.then_some(gpu_mesh.twig_from);
                solid_indices_in_view += leaves_end.unwrap_or(gpu_mesh.solid_indices);
                let chunk_min = [offset[0], offset[1], offset[2]];
                let ranges = solid_ranges_facing_within(
                    eye,
                    chunk_min,
                    &gpu_mesh.solid_groups,
                    (gpu_mesh.up_faces_from, gpu_mesh.down_faces_to),
                    leaves_end,
                    window.as_ref(),
                );
                for (from, to) in ranges.iter() {
                    solid_indices_sent += to - from;
                    pass.draw_indexed(gpu_mesh.indices(from, to), gpu_mesh.base_vertex(), instance(slot));
                    draw_calls += 1;
                }
            }
            }
            mark(&mut pass, 0); // solid terrain

            // --- leaves and sprites: the cut-out pass ---
            //
            // Still near to far: they write depth like the solid pass,
            // so the same ordering helps, and by now the solid terrain
            // has already filled the depth buffer in front of most of
            // them.
            //
            // **Only the leaves the mesh built see-through are cut out.**
            // A shader that can `discard` costs the GPU early depth
            // rejection on every draw that uses it, and a canopy is the
            // worst thing to pay that on: layer over layer of fragments,
            // each one shaded before the depth test throws it away. Past
            // the player's see-through canopy line a chunk is meshed with
            // its crowns as shells and says so (`MeshBuffers::leaves_solid`),
            // and its leaves went out with the solid pass above, in the
            // same draw as the terrain they sit on. This used to be a
            // distance measured here -- 0.45 of the view -- which could
            // move a chunk's leaves between pipelines but not take the
            // insides out of its trees; see `lod::leaves_see_through_at`.
            //
            // Leaves and sprites share this pipeline and sit in adjacent
            // index ranges, so a chunk near enough for both goes out as
            // **one** draw over the two of them (`cutout_range`). Near the
            // player -- which is where the trees and the grass both are --
            // that is half the cutout calls in the frame, for an `if`.
            //
            // Sprites cannot take the leaves' treatment. A leaf texture is
            // three-quarters solid and a filled hole reads as shade; a tuft
            // of grass is nine-tenths empty, and drawn without the cutout it
            // is a solid green square in the air. What they get instead is a
            // distance of their own, and it is the player's to set. A field
            // is a tuft every three columns -- much the densest thing in the
            // world, and much the least worth drawing at range, where each
            // one is a couple of pixels the fog is already washing out.
            // Loose stones ride in the same range for the same reason.
            // **A depth prepass for this pass would be a loss, and the
            // reason is the same measurement.** The classic cure for
            // alpha-tested foliage is to lay the depth down first with a
            // cheap shader so the colour pass shades each pixel once. That
            // buys pixels, and pixels are not what this pass is spending:
            // drawing the same scene at a quarter of the pixels took it from
            // 1.79 ms to 1.36, and replacing the whole fragment shader with a
            // flat colour (`FrameParams::speck_hunt`) took it to 1.56. What
            // is left is triangles and their setup -- and a prepass sends
            // every one of them a second time. The order is already right:
            // the solid terrain has written its depth above, and the cut-out
            // sub-draws are listed near to far.
            //
            // **Inside `opt::cutout_prepass`'s line, in two goes.** The
            // discard costs this pass its early depth *write*: a leaf face
            // behind the nearest one is shaded whenever it is drawn first,
            // and inside a crown -- faces in every cell, drawn in the
            // mesher's order rather than the eye's -- that is most of them.
            // So the near cut-out lays its depth down alone, alpha-tested
            // (`CutoutPrepass::depth`), and is then shaded where its depth
            // is (`LessEqual`, no write): once a pixel. The triangles are
            // sent twice, which is why it has a line; the far canopy is
            // small and already fails the depth test.
            //
            // **Off by default, because on a desktop it buys nothing, and
            // that is measured.** The owner's wood at ULTRA (1920x1080, MSAA
            // 8, soft shadows, GTX 1050 Ti, the GPU otherwise idle), the
            // cut-out stage with the line at 0 / 3 / 6 / everywhere: 5.91 /
            // 5.77 / 5.91 / 6.38 ms; at LOW 1.59 against 1.55. The prepass
            // does what it says -- on a 33-chunk oak wood offline it takes
            // the fragments the cut-out shades from 1.34 a pixel to 0.51 from
            // the floor and from 4.74 to 0.85 from over the crowns
            // (`draw_scene`'s overdraw line) -- and the pass does not get
            // cheaper, so near-leaf shading is not what it waits on. Kept as a
            // switch for the device it was really written for: a tile-based
            // GPU, where an alpha test is what turns off the hardware's own
            // hidden-surface removal, and which a desktop cannot stand in for.
            //
            // **Two other ways to cheapen the near leaf fragment lost the same
            // way**, on the same seat: four shadow taps instead of eight on
            // the cut-out, 5.93 ms, and one, 6.26, against 6.13; and the cut
            // made by alpha-to-coverage instead of `discard` (alpha exactly
            // nought or one, so the same hard hole), 6.40. Both were taken out.
            // What does move the pass is what it is sent: the stones' second
            // band (`relief_chunks` 8 to 4) 6.10 to 5.34, MSAA 8 to 4 6.10 to
            // 5.72 -- settings, the player's to give up.
            let mut bound_cutout = false;
            fn bind_terrain<'a>(
                pass: &mut wgpu::RenderPass<'a>,
                (globals, textures): (&'a wgpu::BindGroup, &'a wgpu::BindGroup),
                shadow: Option<&'a wgpu::BindGroup>,
            ) {
                pass.set_bind_group(0, globals, &[]);
                pass.set_bind_group(1, textures, &[]);
                if let Some(group) = shadow {
                    pass.set_bind_group(2, group, &[]);
                }
            }
            let terrain_groups = (&self.globals_bind_group, &self.texture_bind_group);
            if cutout_draws > 0 {
                let near = prepass_draws.min(cutout_draws);
                if near > 0 {
                    pass.set_pipeline(&self.cutout_prepass.depth);
                    bind_terrain(&mut pass, terrain_groups, None);
                    pass.multi_draw_indexed_indirect(&self.indirect, cutout_at, near);
                    pass.set_pipeline(cutout_shade_pipeline);
                    bind_terrain(&mut pass, terrain_groups, shadow_group);
                    pass.multi_draw_indexed_indirect(&self.indirect, cutout_at, near);
                    draw_calls += 2;
                }
                pass.set_pipeline(cutout_pipeline);
                bind_terrain(&mut pass, terrain_groups, shadow_group);
                bound_cutout = true;
                if near < cutout_draws {
                    pass.multi_draw_indexed_indirect(&self.indirect, cutout_at + u64::from(near) * sub_draw, cutout_draws - near);
                    draw_calls += 1;
                }
            }
            if !self.multi_draw {
                // One draw a chunk: the near ones twice over first, then
                // the rest the one-draw way, as the list above does.
                let ranges: Vec<(usize, bool, std::ops::Range<u32>, i32)> = draw_order
                    .iter()
                    .enumerate()
                    .filter_map(|(slot, (distance, _, mesh, _))| {
                        let range = cutout_range(
                            (mesh.solid_indices, mesh.twig_from, mesh.leaf_end, mesh.sprite_end),
                            mesh.leaves_solid,
                            *distance <= sprite_limit,
                        );
                        (!range.is_empty()).then(|| {

                            (slot, *distance <= prepass_limit, mesh.indices(range.start, range.end), mesh.base_vertex())
                        })
                    })
                    .collect();
                for (_, _, range, _) in &ranges {
                    cutout_indices_sent += range.end - range.start;
                }
                let near: Vec<_> = ranges.iter().filter(|r| r.1).collect();
                if !near.is_empty() {
                    for (pipeline, shadow) in [(&self.cutout_prepass.depth, None), (cutout_shade_pipeline, shadow_group)] {
                        pass.set_pipeline(pipeline);
                        bind_terrain(&mut pass, terrain_groups, shadow);
                        for (slot, _, range, base) in &near {
                            pass.draw_indexed(range.clone(), *base, instance(*slot));
                            draw_calls += 1;
                        }
                    }
                }
                for (slot, _, range, base) in ranges.iter().filter(|r| !r.1) {
                    if !bound_cutout {
                        pass.set_pipeline(cutout_pipeline);
                        bind_terrain(&mut pass, terrain_groups, shadow_group);
                        bound_cutout = true;
                    }
                    pass.draw_indexed(range.clone(), *base, instance(*slot));
                    draw_calls += 1;
                }
                if !near.is_empty() {
                    bound_cutout = true;
                }
            }

            mark(&mut pass, 1); // leaves and sprites, the cutout passes

            // Anything after those passes has to rebind the solid
            // pipeline before drawing with it again.
            if bound_cutout {
                pass.set_pipeline(solid_pipeline);
                pass.set_bind_group(0, &self.globals_bind_group, &[]);
                pass.set_bind_group(1, &self.texture_bind_group, &[]);
            }

            // --- the sky ---
            //
            // After the opaque terrain, so the depth test throws away
            // every pixel the world already covers; before anything
            // blended, so water and the mining cracks composite over it.
            // **Not drawn under the speck hunt, and that is the whole
            // trick.** The sky pass fills every pixel whose depth is
            // still far away -- which is exactly what a crack is -- so
            // drawing it paints the holes over in the very act of
            // looking for them. Tried the other way round once, with
            // the sky forced flat black so the frame would be black
            // edge to edge: the count went to nought and stayed there
            // even with the fix switched off, because every hole was
            // being filled by the sky before the screenshot. Left out,
            // a hole is the white clear colour and nothing else is.
            //
            // The price is that the sky's own share of the frame is
            // white too, so a seat for this has to be one where the
            // terrain fills the view. See `FrameParams::speck_hunt`.
            match &self.sky_target {
                _ if params.speck_hunt => {}
                // Already drawn, small: stretch it over the gap.
                Some((_, blit)) => {
                    pass.set_pipeline(&self.sky_blit_pipeline);
                    pass.set_bind_group(0, blit, &[]);
                }
                // Full scale: straight into the frame, as it always was.
                None => {
                    pass.set_pipeline(&self.sky_pipeline);
                    pass.set_bind_group(0, &self.globals_bind_group, &[]);
                    pass.set_bind_group(1, &self.cloud_bind_group, &[]);
                    if let Some(volume) = &self.cloud_volume {
                        pass.set_bind_group(2, volume.bind_group(), &[]);
                    }
                }
            }
            pass.draw(0..3, 0..1);
            draw_calls += 1;
            mark(&mut pass, 2); // sky

            // Back to the terrain pipeline for what follows -- and the
            // shadow's group again, because the sky's pipeline had a
            // different layout and a bind group does not survive that.
            pass.set_pipeline(solid_pipeline);
            pass.set_bind_group(0, &self.globals_bind_group, &[]);
            pass.set_bind_group(1, &self.texture_bind_group, &[]);
            if let Some(group) = shadow_group {
                pass.set_bind_group(2, group, &[]);
            }

            // Entities share the terrain's vertex format and bind
            // groups, so they slot in here with no state change beyond
            // the buffers and the pipeline.
            //
            // **The cutout pipeline, not the solid one.** What is in
            // this buffer is falling blocks and animals, and the animals
            // are the reason: the hoof tile on the deer, the sheep and
            // the wolf is drawn with a silhouette, thirty-one of its two
            // hundred and fifty-six texels being empty. `fs_solid`
            // neither discards nor blends, so those texels come out as
            // opaque black -- a hoof in a black box. The cost is early-Z
            // on a few hundred triangles, which is nothing next to the
            // terrain that keeps it.
            //
            // **The rain is no longer here**, and the note that used to
            // say it was is worth correcting rather than deleting: it
            // was eight sliding sheets, then four hundred hashed quads
            // in this very buffer, and it is a particle now with a
            // blended pass of its own (`particles.wgsl`). A comment that
            // names the wrong reason for a pipeline is how the right
            // reason gets "simplified" away.
            if let Some(mesh) = entity_mesh {
                if !mesh.is_empty() {
                    pass.set_pipeline(cutout_pipeline);
                    pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                    // Already measured from the frame's origin -- this
                    // geometry is built on the CPU every rebuild, so it
                    // needs no offset of its own. The pipeline still
                    // expects a buffer in the slot.
                    pass.set_vertex_buffer(1, self.zero_offset.slice(..));
                    pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..mesh.index_count, 0, 0..1);
                    draw_calls += 1;
                    pass.set_pipeline(solid_pipeline);
                    pass.set_vertex_buffer(1, self.chunk_offsets.slice(..));
                }
            }

            // **The models' shadowed twins on a shadowed frame**, and the
            // shadow's group bound for each of them by name: a model that
            // read no shadow stood in full sun in the shade of the tree
            // beside it. See `ModelReceivers`.
            let receivers = self.model_receivers.as_ref().filter(|_| shadow_group.is_some());

            // Dropped items: their own pipeline and vertex format, so
            // they go after the entities that share the terrain's.
            if let Some(items) = item_mesh {
                if !items.is_empty() {
                    pass.set_pipeline(receivers.map_or(&self.item_pipeline, |r| &r.item));
                    pass.set_bind_group(0, &self.globals_bind_group, &[]);
                    pass.set_bind_group(1, &self.texture_bind_group, &[]);
                    if let (Some(_), Some(group)) = (receivers, shadow_group) {
                        pass.set_bind_group(2, group, &[]);
                    }
                    pass.set_vertex_buffer(0, items.vertex_buffer.slice(..));
                    pass.set_index_buffer(items.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..items.index_count, 0, 0..1);
                    draw_calls += 1;
                }
            }

            if let Some(actors) = actor_mesh {
                if !actors.is_empty() {
                    pass.set_pipeline(receivers.map_or(&self.actor_pipeline, |r| &r.actor));
                    pass.set_bind_group(0, &self.globals_bind_group, &[]);
                    pass.set_bind_group(1, &self.player_skin_bind_group, &[]);
                    if let (Some(_), Some(group)) = (receivers, shadow_group) {
                        pass.set_bind_group(2, group, &[]);
                    }
                    pass.set_vertex_buffer(0, actors.vertex_buffer.slice(..));
                    pass.set_index_buffer(actors.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..actors.index_count, 0, 0..1);
                    draw_calls += 1;
                }
            }

            // The line round the silhouette of what the crosshair is on
            // (`engine::outline`): after every opaque thing the target can
            // stand behind, so the mask is the part of it that can be seen.
            if let Some(outline) = outline_mesh {
                draw_calls += crate::engine::outline::draw(&mut pass, &self.outline, outline, &self.globals_bind_group, &self.texture_bind_group);
            }

            // The cracks on the block being mined: quads lying exactly
            // on the surface (a depth bias, not an offset, keeps them
            // in front of it), which *multiply* the face already drawn
            // there rather than covering it. See
            // `crack_pipeline`. Depth is tested and not written, so they
            // lie on the face without fighting it and the water pass
            // below still composites correctly over them.
            //
            // After the terrain and before the water, which is where a
            // multiply has to go: over the block it damages, under
            // anything that has to be seen through.
            if let Some(cracks) = break_mesh {
                if !cracks.is_empty() {
                    pass.set_pipeline(&self.crack_pipeline);
                    pass.set_bind_group(0, &self.globals_bind_group, &[]);
                    pass.set_bind_group(1, &self.texture_bind_group, &[]);
                    pass.set_vertex_buffer(0, cracks.vertex_buffer.slice(..));
                    // Built from the frame's origin like the rest of the
                    // per-frame geometry; the slot still has to be full.
                    pass.set_vertex_buffer(1, self.zero_offset.slice(..));
                    pass.set_index_buffer(cracks.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..cracks.index_count, 0, 0..1);
                    draw_calls += 1;
                }
            }

            // The prints in the ground, for the cracks' reason and at the
            // cracks' place: they multiply the ground already drawn, so they
            // come after it and before the water, which blends over a print
            // on a river bank as it does over the bank. The shadowed twin on
            // a shadowed frame, which is what takes their relief away in a
            // shadow. See `engine::tracks`.
            if let Some(prints) = track_mesh.filter(|mesh| !mesh.is_empty() && !params.speck_hunt) {
                match (shadowed, shadow_group) {
                    (Some(map), Some(group)) => {
                        pass.set_pipeline(&map.track);
                        pass.set_bind_group(2, group, &[]);
                    }
                    _ => pass.set_pipeline(&self.track_pipeline),
                }
                pass.set_bind_group(0, &self.globals_bind_group, &[]);
                pass.set_bind_group(1, &self.texture_bind_group, &[]);
                pass.set_vertex_buffer(0, prints.vertex_buffer.slice(..));
                pass.set_index_buffer(prints.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..prints.index_count, 0, 0..1);
                draw_calls += 1;
            }

            // The particles with water between them and the eye, before
            // the water, so the water is blended over them the way it is
            // over the bed. Drawn after it, they were drawn *on* it: the
            // blended pass writes no depth, so nothing stopped a raindrop
            // over a lake from landing on top of the lake's underside.
            // See `Particles::behind_water_first`.
            if let Some(particles) = particle_mesh.filter(|_| !params.speck_hunt && particles_behind_water > 0) {
                pass.set_pipeline(&self.particle_pipeline);
                pass.set_bind_group(0, &self.globals_bind_group, &[]);
                pass.set_bind_group(1, &self.ui_texture_bind_group, &[]);
                pass.set_vertex_buffer(0, particles.vertex_buffer.slice(..));
                pass.set_index_buffer(particles.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..particles_behind_water, 0, 0..1);
                draw_calls += 1;
            }

            mark(&mut pass, 3); // entities, items, other players, cracks

            // --- the break before the water (`engine::reflection`) ---
            //
            // At the steps that read the screen: the world drawn so far is
            // in `before_water` and the depth buffer, both stored. The mirror
            // is drawn now, from under the water, into its own picture; the
            // copy writes what the water's ray marches through; and the pass
            // goes on with the same attachments loaded, so everything after
            // this line is drawn exactly as it was.
            //
            // **After everything that writes depth and before the water**,
            // so the ray sees the world the water lies in and not the water:
            // a lake that mirrors itself is a lake of its own colour.
            if before_water.is_some() {
                drop(pass);
                if let (Some(_), Some((solid, cutout))) = (mirror_plane, &self.mirror_pipelines) {
                    if let Some(mut mirror) = self.reflection.mirror_pass(&mut encoder) {
                        // Every chunk the frame draws, whole: the faces the
                        // eye's own groups left out (`solid_ranges_facing`)
                        // face a different eye from under the water.
                        mirror.set_bind_group(0, &self.reflection.mirror_globals_bind, &[]);
                        mirror.set_bind_group(1, &self.texture_bind_group, &[]);
                        mirror.set_vertex_buffer(0, self.arena.vertex_buffer.slice(..));
                        mirror.set_vertex_buffer(1, self.chunk_offsets.slice(..));
                        mirror.set_index_buffer(self.arena.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                        mirror.set_pipeline(solid);
                        for (slot, (_, _, mesh, _)) in draw_order.iter().enumerate() {
                            let end = if mesh.leaves_solid { mesh.twig_from } else { mesh.solid_indices };
                            if end > 0 {
                                mirror.draw_indexed(mesh.indices(0, end), mesh.base_vertex(), instance(slot));
                                draw_calls += 1;
                            }
                        }
                        mirror.set_pipeline(cutout);
                        for (slot, (distance, _, mesh, _)) in draw_order.iter().enumerate() {
                            let range = cutout_range(
                                (mesh.solid_indices, mesh.twig_from, mesh.leaf_end, mesh.sprite_end),
                                mesh.leaves_solid,
                                *distance <= sprite_limit,
                            );
                            if !range.is_empty() {
                                mirror.draw_indexed(mesh.indices(range.start, range.end), mesh.base_vertex(), instance(slot));
                                draw_calls += 1;
                            }
                        }
                    }
                }
                self.reflection.copy_scene(&mut encoder, &self.globals_bind_group, world_view);
                draw_calls += 1;
                let water_colour = match &self.msaa_view {
                    Some(samples) => wgpu::RenderPassColorAttachment {
                        view: samples,
                        resolve_target: Some(world_view),
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Discard },
                    },
                    None => wgpu::RenderPassColorAttachment {
                        view: world_view,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    },
                };
                pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("water pass"),
                    color_attachments: &[Some(water_colour)],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.depth_view.attachment,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Discard }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });

                // --- the shine (`engine::shine`) ---
                //
                // Straight after the copy, so the ice and the metal mirror
                // the world it holds and the water is blended over them as
                // over the bed. The chunks that hold a shiny picture, near
                // enough to show one (`shine::REACH`), over their own depth;
                // every other face of them is thrown away in `fs_shine`'s
                // first instructions. The solid range and the cut-out one
                // after it, because ice is drawn with the leaves
                // (`types::is_cutout`); whole, as the mirror draws it:
                // the faces the eye's groups leave out are culled anyway, and
                // the chunks are few.
                if let Some(shine) = self.shine_pipeline.as_ref().filter(|_| !params.speck_hunt) {
                    let reach = crate::engine::shine::REACH * crate::engine::shine::REACH;
                    let mut bound = false;
                    for (slot, (distance, _, mesh, _)) in draw_order.iter().enumerate() {
                        let end = mesh.leaf_end;
                        if !mesh.shines || end == 0 || *distance > reach {
                            continue;
                        }
                        if !bound {
                            pass.set_pipeline(shine);
                            pass.set_bind_group(0, &self.globals_bind_group, &[]);
                            pass.set_bind_group(1, &self.texture_bind_group, &[]);
                            pass.set_bind_group(2, &self.reflection.bind_group, &[]);
                            pass.set_vertex_buffer(0, self.arena.vertex_buffer.slice(..));
                            pass.set_vertex_buffer(1, self.chunk_offsets.slice(..));
                            pass.set_index_buffer(self.arena.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                            bound = true;
                        }
                        pass.draw_indexed(mesh.indices(0, end), mesh.base_vertex(), instance(slot));
                        draw_calls += 1;
                    }
                }
            }

            // --- transparent pass ---
            //
            // Last, so everything it blends over has already been drawn:
            // terrain, falling blocks and other players. Sorted
            // far-to-near, because with blending the draw order *is* the
            // composite order -- two lakes at different distances come
            // out wrong if the near one is blended in first.
            //
            // The same list the opaque pass used, walked backwards: it is
            // already sorted near to far, and far to near is exactly what
            // this pass wants.
            let mut bound_transparent = false;
            if water_draws > 0 {
                pass.set_pipeline(&self.transparent_pipeline);
                pass.set_bind_group(0, &self.globals_bind_group, &[]);
                pass.set_bind_group(1, &self.texture_bind_group, &[]);
                pass.set_bind_group(2, &self.reflection.bind_group, &[]);
                pass.set_vertex_buffer(0, self.arena.vertex_buffer.slice(..));
                pass.set_index_buffer(self.arena.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.set_vertex_buffer(1, self.chunk_offsets.slice(..));
                pass.multi_draw_indexed_indirect(&self.indirect, water_at, water_draws);
                draw_calls += 1;
            }
            for (slot, (_, _, mesh, _)) in draw_order.iter().enumerate().rev().filter(|_| !self.multi_draw) {
                if mesh.sprite_end >= mesh.num_indices {
                    continue; // no water in this chunk
                }
                if !bound_transparent {
                    pass.set_pipeline(&self.transparent_pipeline);
                    pass.set_bind_group(0, &self.globals_bind_group, &[]);
                    pass.set_bind_group(1, &self.texture_bind_group, &[]);
                    pass.set_bind_group(2, &self.reflection.bind_group, &[]);
                    // Entities, other players and the mining cracks each
                    // have buffers of their own and any of them may have
                    // drawn since the solid pass, so the shared terrain
                    // buffers are bound again here. Once per frame, not
                    // once per chunk.
                    pass.set_vertex_buffer(0, self.arena.vertex_buffer.slice(..));
                    pass.set_index_buffer(
                        self.arena.index_buffer.slice(..),
                        wgpu::IndexFormat::Uint32,
                    );
                    pass.set_vertex_buffer(1, self.chunk_offsets.slice(..));
                    bound_transparent = true;
                }
                pass.draw_indexed(mesh.indices(mesh.sprite_end, mesh.num_indices), mesh.base_vertex(), instance(slot));
                draw_calls += 1;
            }

            mark(&mut pass, 4); // blended water

            // Particles, before the hand and after everything solid:
            // they are blended, so they have to come after what they
            // are blended over.
            if let Some(particles) = particle_mesh.filter(|_| !params.speck_hunt) {
                if particles.index_count > particles_behind_water {
                    pass.set_pipeline(&self.particle_pipeline);
                    pass.set_bind_group(0, &self.globals_bind_group, &[]);
                    pass.set_bind_group(1, &self.ui_texture_bind_group, &[]);
                    pass.set_vertex_buffer(0, particles.vertex_buffer.slice(..));
                    pass.set_index_buffer(
                        particles.index_buffer.slice(..),
                        wgpu::IndexFormat::Uint32,
                    );
                    // ...and the rest after it. See above.
                    pass.draw_indexed(particles_behind_water..particles.index_count, 0, 0..1);
                    draw_calls += 1;
                }
            }

            // --- the heat haze, between the world and the glass ---
            //
            // **The pass is broken here and nowhere else.** Everything
            // above is the world, and it has been resolved into the haze's
            // texture; everything below -- the hand, the vignette, the
            // hotbar, every menu -- is on the glass and must not shimmer,
            // so it is drawn after the world is read back bent, in a pass
            // of its own onto the real target. Rejected: bending the
            // finished frame at the scene blit, which is free of a second
            // pass but bends the interface with it -- a hotbar that
            // wobbles in a desert -- and does not exist at full size,
            // where the frame is drawn straight into the swapchain.
            //
            // The new pass has the same attachments the old one had, so
            // the hand's and the interface's pipelines (built for this
            // sample count and this depth format) are valid in it. Its
            // depth is cleared: the hand is drawn into a narrowed depth
            // range in front of everything (`HAND_DEPTH_SLICE`) and needs
            // only to occlude itself.
            //
            // **After the particles, not before them.** The glass pass
            // starts with a cleared depth buffer, and the particles used
            // to be drawn into it: every puff of smoke and every spark
            // behind a wall or under a roof was drawn on top of the wall
            // ("оно рисует частицы, которых не видно"). The sun's shafts
            // below learned this first and break after the particles for
            // the same reason; the haze breaks at the same place now, and
            // a puff of smoke in the column over a fire shimmers with it,
            // which is what smoke in hot air does.
            if let Some(haze) = self.heat_haze.as_ref().filter(|_| hazy) {
                drop(pass);
                // The shafts, from the world before it is bent: a pass of
                // their own, before the one that puts the world back.
                if let (Some(fx), Some(world)) = (self.sun_fx.as_ref(), hazy_world.as_ref()) {
                    fx.draw_shafts(&mut encoder, Some(world));
                    draw_calls += 1;
                }
                let glass = match &self.msaa_view {
                    Some(samples) => wgpu::RenderPassColorAttachment {
                        view: samples,
                        resolve_target: Some(view),
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Discard },
                    },
                    None => wgpu::RenderPassColorAttachment {
                        view,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    },
                };
                pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("heat haze and glass pass"),
                    color_attachments: &[Some(glass)],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.depth_view.attachment,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                haze.draw(&mut pass);
                draw_calls += 1;
                if let (Some(fx), Some(world)) = (self.sun_fx.as_ref(), hazy_world.as_ref()) {
                    fx.add_shafts(&mut pass, world);
                    draw_calls += 1;
                }
            }

            // --- the player's own hand ---
            //
            // After everything in the world and before everything on the
            // glass, which is exactly where a view model belongs: it is
            // occluded by nothing and occludes nothing, and the crosshair
            // and the hotbar still sit on top of it.
            //
            // The narrowed depth range is what keeps it out of the walls;
            // see `HAND_DEPTH_SLICE` for the reasoning and for the two
            // alternatives it was chosen over. The viewport is put back
            // immediately afterwards -- the interface below does not test
            // depth and would not notice, but a viewport left narrowed is
            // the kind of state that the *next* thing drawn here will
            // notice, at a distance, months from now.
            // --- the sun in the eye, between the world and the glass ---
            //
            // **The shafts break the pass here, after the particles**, where
            // the haze does too: the glass pass starts with a cleared depth
            // buffer, and a particle drawn into it would show through every
            // wall. Everything above is the world and goes into the shafts'
            // texture; the pass after it puts the world back with the shafts
            // added, and the glare goes over that.
            if let Some(fx) = self.sun_fx.as_ref().filter(|_| shafts && !hazy) {
                drop(pass);
                fx.draw_shafts(&mut encoder, None);
                draw_calls += 1;
                let glass = match &self.msaa_view {
                    Some(samples) => wgpu::RenderPassColorAttachment {
                        view: samples,
                        resolve_target: Some(view),
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Discard },
                    },
                    None => wgpu::RenderPassColorAttachment {
                        view,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    },
                };
                pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("sun rays and glass pass"),
                    color_attachments: &[Some(glass)],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.depth_view.attachment,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                fx.compose(&mut pass);
                draw_calls += 1;
            }
            // The glare and the ghosts: in the eye, so over the world and
            // its shafts, and under the hand and the interface.
            if let Some(fx) = self.sun_fx.as_ref().filter(|_| sun_sprites) {
                fx.draw_sprites(&mut pass, &self.globals_bind_group, &self.cloud_bind_group, sun_ghosts);
                draw_calls += 1;
            }

            // The player's own arms, in the hand's slice: the world's
            // projection and the figures' pipeline and skins, but nearer
            // than anything in the world, as the thing they hold is. The
            // screen's arms and, past the hand-over, the figure's own with
            // what its fists hold (`OwnBody::build_arms_into`): whatever is
            // in the hands is drawn here at every look, so no wall cuts a
            // hand, however near -- Minecraft's view model.
            //
            // **Out of the sun's shadow map**, they and what they hold: they
            // are a view model (`OwnBody::build_hands_into`), drawn nowhere
            // near where they are in the world, and the map read at where
            // they are drawn found the player's own head and chest in front
            // of them -- dark wedges across both arms that moved with every
            // turn of the look. Their light is the light where the body
            // stands, as the light word already says.
            if let Some(arms) = arms_mesh.filter(|mesh| !mesh.is_empty() && !params.speck_hunt) {
                let (width, height) = (self.config.width as f32, self.config.height as f32);
                pass.set_viewport(0.0, 0.0, width, height, 0.0, HAND_DEPTH_SLICE);
                // **The torso's depth first, and none of its colour**
                // (`own_trunk_depth_pipeline`): an arm the torso is in front
                // of is behind it here as it is in the world.
                if let Some(trunk) = own_trunk_mesh.filter(|mesh| !mesh.is_empty()) {
                    pass.set_pipeline(&self.own_trunk_depth);
                    pass.set_bind_group(0, &self.globals_bind_group, &[]);
                    pass.set_bind_group(1, &self.player_skin_bind_group, &[]);
                    pass.set_vertex_buffer(0, trunk.vertex_buffer.slice(..));
                    pass.set_index_buffer(trunk.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..trunk.index_count, 0, 0..1);
                    draw_calls += 1;
                }
                pass.set_pipeline(&self.actor_pipeline);
                pass.set_bind_group(0, &self.globals_bind_group, &[]);
                pass.set_bind_group(1, &self.player_skin_bind_group, &[]);
                pass.set_vertex_buffer(0, arms.vertex_buffer.slice(..));
                pass.set_index_buffer(arms.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..arms.index_count, 0, 0..1);
                draw_calls += 1;
                // ...and what the right fist holds, in the same slice.
                if let Some(held) = own_held_mesh.filter(|mesh| !mesh.is_empty()) {
                    pass.set_pipeline(cutout_pipeline);
                    pass.set_bind_group(1, &self.texture_bind_group, &[]);
                    if let Some(group) = shadow_group {
                        pass.set_bind_group(2, group, &[]);
                    }
                    pass.set_vertex_buffer(0, held.vertex_buffer.slice(..));
                    pass.set_vertex_buffer(1, self.zero_offset.slice(..));
                    pass.set_index_buffer(held.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..held.index_count, 0, 0..1);
                    draw_calls += 1;
                }
                if let Some(items) = own_item_mesh.filter(|mesh| !mesh.is_empty()) {
                    pass.set_pipeline(&self.item_pipeline);
                    pass.set_bind_group(1, &self.texture_bind_group, &[]);
                    pass.set_vertex_buffer(0, items.vertex_buffer.slice(..));
                    pass.set_index_buffer(items.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..items.index_count, 0, 0..1);
                    draw_calls += 1;
                }
                pass.set_viewport(0.0, 0.0, width, height, 0.0, 1.0);
            }

            if let Some(hand) = hand_mesh.filter(|_| !params.speck_hunt) {
                if !hand.is_empty() {
                    let (width, height) = (self.config.width as f32, self.config.height as f32);
                    pass.set_viewport(0.0, 0.0, width, height, 0.0, HAND_DEPTH_SLICE);
                    // Out of the sun's map while the eye's own figure is in
                    // it (`hand_reads_the_sun`).
                    let receivers = receivers.filter(|_| hand_reads_the_sun(own_figure_casts));
                    pass.set_pipeline(receivers.map_or(&self.hand_pipeline, |r| &r.hand));
                    pass.set_bind_group(0, &self.globals_bind_group, &[]);
                    // The *interface's* texture group: a held thing is a
                    // sixteen-texel picture magnified to a quarter of the
                    // screen, the one case where the always-nearest sampler
                    // is right and the terrain's filtered one is a smear.
                    // See `build_ui_sampler`.
                    pass.set_bind_group(1, &self.ui_texture_bind_group, &[]);
                    if let (Some(_), Some(group)) = (receivers, shadow_group) {
                        pass.set_bind_group(2, group, &[]);
                    }
                    pass.set_vertex_buffer(0, hand.vertex_buffer.slice(..));
                    pass.set_index_buffer(hand.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..hand.index_count, 0, 0..1);
                    draw_calls += 1;
                    pass.set_viewport(0.0, 0.0, width, height, 0.0, 1.0);
                }
            }

            // The interface, and none of it under the speck hunt: a
            // hotbar drawn over the lower third of the frame is a third
            // of the evidence painted out.
            if !params.speck_hunt {
            pass.set_pipeline(&self.overlay_pipeline);
            pass.set_bind_group(0, &self.globals_bind_group, &[]);
            pass.set_vertex_buffer(0, self.overlay_buffer.slice(..));
            pass.draw(0..overlay.len() as u32, 0..1);
            draw_calls += 1;

            // The UI layer: hotbar, debug panel, menus. Drawn last and
            // unconditionally -- what belongs on screen is the caller's
            // decision, and gating it here once meant the pause screen
            // disappeared if you opened it while the world was still
            // loading.
            // The *stored* count, not the slice's length. On a frame
            // with no rebuild the slice is whatever the caller kept
            // around, and the buffer holds the last upload -- the count
            // taken then is the one that matches what is in it.
            if self.hotbar_vertex_count > 0 {
                pass.set_pipeline(&self.hotbar_pipeline);
                pass.set_bind_group(0, &self.globals_bind_group, &[]);
                pass.set_bind_group(1, &self.ui_texture_bind_group, &[]);
                pass.set_bind_group(2, &self.map_paper.bind_group, &[]);
                pass.set_vertex_buffer(0, self.hotbar_buffer.slice(..));
                pass.draw(0..self.hotbar_vertex_count, 0..1);
                draw_calls += 1;
            }
            }
            mark(&mut pass, 5); // the hand, crosshair, hotbar, panels
        }

        // The GPU's own answer, copied out on the same encoder as the
        // pass it measures.
        if let Some(timing) = &mut gpu_timing {
            // Whether the shadow pass *ran*, not whether there are
            // shadows: on a frame that reads the kept picture its queries
            // were never written, and an unwritten query cannot be resolved.
            timing.resolve(&mut encoder, self.sky_target.is_some(), shadow_drawn, clouds_marched, near_drawn.is_some(), spare_drawn);
        }

        // The frame, stretched over the window. Last of everything,
        // because it copies the finished picture -- interface, hand and
        // all -- and because the swapchain is not touched by any pass
        // before it.
        //
        // **One pass, three vertices, no depth**: the cost is a read of
        // the scene texture and a write of the window, which is the
        // price of the pixels that were never shaded. Measured on a GTX
        // 1050 Ti, a 1600x900 window at 70%: the same frame drawn in a
        // real 1120x630 window costs 0.407 ms of GPU time and drawn
        // here costs 0.429, so the blit is **0.022 ms** -- against the
        // 0.243 ms that not drawing the other half of the pixels saved.
        if let Some((_, bind_group)) = &self.scene {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene blit"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &surface_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        // Not `Clear`: the triangle covers every pixel
                        // of the window, so clearing first is a whole
                        // screen written twice for nothing.
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.scene_blit_pipeline);
            pass.set_bind_group(0, bind_group, &[]);
            pass.draw(0..3, 0..1);
            draw_calls += 1;
        }

        // **The Rust mods' passes**, over the finished window: after the
        // blit, so a mod sees the frame the player sees, whatever the
        // resolution scale. See `engine::mod_pass` for why here and not
        // inside the world.
        if let Some(passes) = &mut self.mod_passes {
            draw_calls += passes.apply(&self.device, &self.queue, &mut encoder, output.texture(), &surface_view);
        }

        self.draw_calls_last_frame = draw_calls;
        self.solid_indices_last_frame = solid_indices_sent;
        self.solid_indices_in_view_last_frame = solid_indices_in_view;
        self.cutout_indices_last_frame = cutout_indices_sent;
        // Everything since `render` began. This subtracted the acquire time,
        // from when the wait for the swapchain was inside `render`; since
        // `acquire` moved out to the top of the frame the subtraction took a
        // two-millisecond wait off a third of a millisecond of work, and the
        // F3 line read `encode=0.000` over the time nine hundred draw calls
        // were costing.
        self.encode_time_last_frame = started.elapsed();

        let handover = std::time::Instant::now();
        self.last_submission = Some(self.queue.submit(std::iter::once(encoder.finish())));

        // **Before `present`, because after it the texture is gone.**
        // Taken at most once per run and only when asked for, so the
        // stall it causes is a stall in a run nobody is timing.
        if let Some(path) = self.pending_shot.take() {
            match crate::engine::capture::write_png(
                &self.device,
                &self.queue,
                output.texture(),
                self.config.format,
                // The *window*, because what is read back here is the
                // swapchain: at a scaled resolution the frame has
                // already been stretched into it, and asking for the
                // frame's own size would copy the top-left corner of
                // the window and call it a screenshot.
                self.size.width,
                self.size.height,
                &path,
            ) {
                Ok(()) => println!("wrote {}", path.display()),
                Err(e) => eprintln!("could not take the screenshot: {e}"),
            }
        }

        output.present();
        self.present_time_last_frame = handover.elapsed();

        if let Some(timing) = &mut gpu_timing {
            timing.after_submit(&self.device);
        }
        self.gpu_timing = gpu_timing;
        // The scratch buffer goes back where it came from, capacity and
        // all -- that is the whole point of taking it rather than
        // building a fresh one.
        self.overlay_scratch = overlay;
    }
}

/// The interface vertex, as the card reads it.
///
/// `pub(crate)` for one reason: `ui::snapshot`'s colour check builds the
/// same pipeline to hold the harness to the card, and a second copy of
/// this array is a second thing that can quietly drift from the shader.
pub(crate) const HOTBAR_ATTRS: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Uint32, 3 => Float32x4];

const OVERLAY_ATTRS: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4];

/// Screen-space overlay geometry: the crosshair, and the loading bar
/// shown while the world under the player streams in.
#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
pub struct OverlayVertex {
    pub position: [f32; 2],
    pub color: [f32; 4],
}

/// Half the diagonal of a chunk's footprint, in blocks.
///
/// What has to be added to any distance test done against a chunk's
/// *centre* before it can be used to decide that none of the chunk is
/// near enough to matter. 16x16 across, so the corner is 8*sqrt(2) out.
const CHUNK_RADIUS: f32 = 11.32;

/// Enough room for the crosshair, the loading screen's backdrop, bar
/// frame and fill, and the four bands of the hurt vignette.
const MAX_OVERLAY_VERTICES: usize = 128;

/// Two thin bars in NDC. The vertex shader divides x by the aspect ratio,
/// so this is authored as if the viewport were square.
fn push_quad(v: &mut Vec<OverlayVertex>, x0: f32, y0: f32, x1: f32, y1: f32, color: [f32; 4]) {
    for position in [
        [x0, y0],
        [x1, y0],
        [x1, y1],
        [x0, y0],
        [x1, y1],
        [x0, y1],
    ] {
        v.push(OverlayVertex { position, color });
    }
}

/// Builds this frame's overlay.
///
/// `loading` is `Some(progress 0..1)` while the world around the player
/// is still streaming in. There's no font pipeline in the game, so the
/// loading screen is geometry: a dimming backdrop, a bar frame and a
/// fill that grows. That's enough to answer the only question the player
/// has ("is it stuck, or is it working?") without a glyph atlas.
#[cfg(test)]
pub fn overlay_vertices(loading: Option<f32>, aspect: f32, hurt: f32) -> Vec<OverlayVertex> {
    let mut v = Vec::with_capacity(MAX_OVERLAY_VERTICES);
    overlay_into(&mut v, loading, aspect, hurt);
    v
}

/// The same, into a buffer that already exists. See `overlay_scratch`.
///
/// `hurt` is 0 (fine) to 1 (about to die) and draws the vignette; see
/// `vignette` for what it is and why it is at the edges.
fn overlay_into(v: &mut Vec<OverlayVertex>, loading: Option<f32>, aspect: f32, hurt: f32) {
    v.clear();

    if let Some(progress) = loading {
        let progress = progress.clamp(0.0, 1.0);
        // Backdrop, drawn wide enough to cover the screen after the
        // aspect divide in the vertex shader.
        push_quad(v, -4.0, -4.0, 4.0, 4.0, [0.02, 0.03, 0.05, 0.72]);

        const HALF_W: f32 = 0.34;
        const HALF_H: f32 = 0.022;
        const BORDER: f32 = 0.006;
        // Frame.
        push_quad(
            v,
            -HALF_W - BORDER,
            -HALF_H - BORDER,
            HALF_W + BORDER,
            HALF_H + BORDER,
            [0.85, 0.88, 0.92, 0.85],
        );
        // Trough.
        push_quad(v, -HALF_W, -HALF_H, HALF_W, HALF_H, [0.06, 0.08, 0.11, 0.95]);
        // Fill.
        if progress > 0.0 {
            let right = -HALF_W + 2.0 * HALF_W * progress;
            push_quad(v, -HALF_W, -HALF_H, right, HALF_H, [0.42, 0.78, 0.45, 1.0]);
        }
        return;
    }

    // **No crosshair** ("убери прицел"). What is aimed at is already
    // drawn where it is -- the outline round the block, the crack on it --
    // and a cross in the middle of the picture was one more thing on top of
    // the world that said nothing the outline did not. It was white with a
    // dark rim and a hole in the middle; if it ever comes back, it goes
    // *over* the vignette, which must never hide it.
    //
    // **It came back as a choice, and not here**: a dot, off unless the
    // player turns ТОЧКА В ЦЕНТРЕ on (`ClientSettings::centre_dot`), drawn
    // with the HUD (`hud::centre_dot`) -- whose pass comes after this one,
    // so the vignette is under it -- and taken away with the HUD by Tab and
    // by an open screen, which an overlay mark here could not have been.
    vignette(v, aspect, hurt);
}

/// Darkens the edges of the screen as health goes.
///
/// Four bands, each fading from the edge inward, drawn in a colour that
/// is nearly black with just enough red in it to read as blood rather
/// than as night. The corners are covered by two bands at once and so
/// come out darkest, which is what a vignette wants anyway.
///
/// **Why the edges rather than the whole screen.** A wash over
/// everything is a filter over the game; a vignette closes the *view*
/// in, which is what being badly hurt does. It also leaves the middle of
/// the screen -- where the crosshair, the thing being aimed at, and any
/// oncoming trouble are -- exactly as legible as it was.
///
/// Nothing at all above two thirds health: a permanent frame around the
/// picture stops being information and becomes the picture.
fn vignette(v: &mut Vec<OverlayVertex>, aspect: f32, hurt: f32) {
    /// How far in the darkness reaches, as a fraction of the half-height.
    const REACH: f32 = 0.62;
    const COLOUR: [f32; 3] = [0.26, 0.01, 0.02];

    let hurt = if hurt.is_finite() { hurt.clamp(0.0, 1.0) } else { 0.0 };
    if hurt <= 0.0 {
        return;
    }
    // Eased, so the first sign of it is a hint at the corners rather
    // than a band appearing.
    let alpha = hurt * hurt * 0.86;
    let outer = [COLOUR[0], COLOUR[1], COLOUR[2], alpha];
    let inner = [COLOUR[0], COLOUR[1], COLOUR[2], 0.0];

    // Authored as if the viewport were square, so the x edges sit at
    // ±aspect: the shader divides x by it. Reaching past them costs
    // nothing and guarantees no bright seam at the very edge.
    let x = aspect.max(0.1) + 0.05;
    let reach_x = REACH * aspect.max(0.1);

    // (x0, y0, x1, y1, which two corners are the *outer* edge)
    let bands: [(f32, f32, f32, f32, bool, bool); 4] = [
        // left, right: the gradient runs along x.
        (-x, -1.05, -x + reach_x, 1.05, true, false),
        (x - reach_x, -1.05, x, 1.05, true, true),
        // top, bottom: along y.
        (-x, 1.0 - REACH, x, 1.05, false, true),
        (-x, -1.05, x, -1.0 + REACH, false, false),
    ];
    for (x0, y0, x1, y1, along_x, flipped) in bands {
        let (near, far) = if flipped { (inner, outer) } else { (outer, inner) };
        // Corner order matches `push_quad`: (x0,y0) (x1,y0) (x1,y1)
        // twice more for the second triangle.
        let colour_at = |x: f32, y: f32| if along_x {
            if x == x0 { near } else { far }
        } else if y == y0 {
            near
        } else {
            far
        };
        for (px, py) in [
            (x0, y0),
            (x1, y0),
            (x1, y1),
            (x0, y0),
            (x1, y1),
            (x0, y1),
        ] {
            v.push(OverlayVertex {
                position: [px, py],
                color: colour_at(px, py),
            });
        }
    }
}

/// Which presentation mode to ask the surface for.
///
/// `AutoNoVsync` takes whatever the backend offers first, which need not
/// be the mode "vsync off" actually means: Mailbox still queues finished
/// frames and hands them on in order, where Immediate sends each one
/// straight out. Asking for Immediate by name says what is wanted rather
/// than hoping the automatic choice agrees.
///
/// **Measured neutral.** This was tried against the half of a frame that
/// goes into submit-and-present, on the theory that the queueing was
/// what cost it; present came out at 0.256-0.285 ms either way, against
/// 0.258-0.284 before. The fixed cost is the submission itself, not the
/// policy for handing frames to the compositor. Kept because it is the
/// more honest request, not because it made anything faster.
///
/// Falls back through Mailbox to whatever the surface will take.
fn choose_present_mode(vsync: bool, available: &[wgpu::PresentMode]) -> wgpu::PresentMode {
    let supports = |mode| available.contains(&mode);
    if vsync {
        return wgpu::PresentMode::AutoVsync;
    }
    for mode in [wgpu::PresentMode::Immediate, wgpu::PresentMode::Mailbox] {
        if supports(mode) {
            return mode;
        }
    }
    wgpu::PresentMode::AutoNoVsync
}

/// The small texture the sky is drawn into, and the bind group that
/// reads it back. `None` at full scale, where the sky goes straight
/// into the frame as it always did.
///
/// See `sky_blit.wgsl` for why this exists at all.
fn create_sky_target(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    scale: u32,
) -> Option<(wgpu::TextureView, wgpu::BindGroup)> {
    if scale <= 1 {
        return None;
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("sky target"),
        size: wgpu::Extent3d {
            // At least one pixel each way: a window dragged to nothing
            // must not ask for a zero-sized texture.
            width: (config.width / scale).max(1),
            height: (config.height / scale).max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: config.format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sky blit bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    Some((view, bind_group))
}

/// Whether a frame of `frame` pixels shown in a window of `window`
/// needs a texture of its own to be drawn into.
///
/// Only when it is actually smaller. **The equal case is the one that
/// matters**: it is every desktop, and answering it `true` would add a
/// full-screen read and write to a frame that had nothing to gain from
/// one, in the name of a setting the player left alone.
fn scene_target_needed(frame: crate::platform::Size, window: crate::platform::Size) -> bool {
    let window = window.non_zero();
    frame.width < window.width || frame.height < window.height
}

/// The texture the frame is drawn into when it is smaller than the
/// window, and the bind group the blit reads it through.
///
/// `None` when the frame is the window, which is every desktop at the
/// default: then the passes draw into the swapchain directly and there
/// is no copy at all.
///
/// `COPY_SRC` as well as the two it obviously needs, because
/// `PRIMITIVE_SHOT` reads the frame back -- and on a phone, where this
/// is the path that runs, a screenshot is the only way to see anything
/// at all.
fn create_scene_target(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
    window: crate::platform::Size,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
) -> Option<(wgpu::TextureView, wgpu::BindGroup)> {
    let frame = crate::platform::Size::new(config.width, config.height);
    if !scene_target_needed(frame, window) {
        return None;
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene target"),
        size: wgpu::Extent3d {
            width: config.width.max(1),
            height: config.height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        // One. When the main pass multisamples it resolves *into* this
        // texture, exactly as it resolves into the swapchain at full
        // size -- see the `resolve_target` in `render`.
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: config.format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene blit bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    Some((view, bind_group))
}

/// What sample counts this machine will really render at.
///
/// **The adapter's answers, kept rather than the answer.** The sample
/// count used to be decided once, in `GraphicsState::new`, with the
/// adapter still in hand; now the settings row can ask for another one
/// at any point in the session and the adapter is long gone. Three
/// small copied values are what stands in for it -- see
/// `choose_sample_count`, which is still where the decision is made.
#[derive(Clone, Copy)]
struct SampleSupport {
    colour: wgpu::TextureFormatFeatureFlags,
    depth: wgpu::TextureFormatFeatureFlags,
    adapter_specific: bool,
}

impl SampleSupport {
    fn count_for(&self, requested: u32) -> u32 {
        choose_sample_count(requested, self.colour, self.depth, self.adapter_specific)
    }
}

/// Samples a pixel in the main pass, as the renderer actually settled
/// it -- 0 while no renderer has said, which is every test and every
/// headless tool.
///
/// **An atomic, for `opt::BLOCK_SHADE`'s reason and one more.** The
/// anti-aliasing row has to show what the frame is *drawn* at rather
/// than what the file asked for: a card with no eight-sample depth
/// format silently gives four, and a row reading `8x` on it is the one
/// kind of lie a graphics menu must not tell -- the player turns a knob
/// up, sees the number rise, sees no change in the picture, and
/// concludes the setting does nothing. The menu has no renderer to ask
/// (a `MenuContext` is settings, worlds and a layout), and threading
/// one through every screen for one row would be a far larger change
/// than the row.
static SAMPLES_IN_FORCE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// What the main pass is drawing at, or `None` where no window has been
/// opened. See `SAMPLES_IN_FORCE`.
pub fn samples_in_force() -> Option<u32> {
    match SAMPLES_IN_FORCE.load(std::sync::atomic::Ordering::Relaxed) {
        0 => None,
        count => Some(count),
    }
}

fn set_samples_in_force(count: u32) {
    SAMPLES_IN_FORCE.store(count, std::sync::atomic::Ordering::Relaxed);
}

/// The sample count the main pass will actually use.
///
/// `requested` is the setting; the two flag sets are what the adapter
/// reports for the swapchain format and for the depth format. The answer
/// is the largest power of two not above the request that *both*
/// formats can be rendered at and that the colour format can be
/// resolved from -- one attachment at a count the other lacks is a
/// pass that fails validation, and a colour target with no resolve is
/// a frame nobody can present.
///
/// Falls *down*, never up, and never below one: one sample is plain
/// rendering and needs no flag, so a machine with no multisampling at
/// all still gets a frame. A count above eight is treated as eight --
/// no desktop driver this has been tried on offers sixteen for a depth
/// format, and the setting's own clamp already stops there.
///
/// `adapter_specific` says whether the device was created with
/// `TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES` (see
/// `format_feature_features`). Without it the flags are a promise the
/// device will not keep: only one and four are creatable, and 2 or 8
/// chosen from the flags is a validation panic at the depth texture.
fn choose_sample_count(
    requested: u32,
    colour: wgpu::TextureFormatFeatureFlags,
    depth: wgpu::TextureFormatFeatureFlags,
    adapter_specific: bool,
) -> u32 {
    let resolvable = colour.contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE);
    [8, 4, 2]
        .into_iter()
        .find(|&count| {
            count <= requested
                && resolvable
                && (adapter_specific || count == 4)
                && colour.sample_count_supported(count)
                && depth.sample_count_supported(count)
        })
        .unwrap_or(1)
}

/// The sample count each image the main pass *resolves into* was made
/// under: the scene target, and -- when there is no scene target and the
/// pass resolves straight into the window -- the swapchain's images.
///
/// **An image that has taken one multisampled count's resolves is not
/// handed to another's.** On an Adreno 710 (Vulkan, the owner's phone)
/// that is the whole of the anti-aliasing bug: stepping the row 2x to 4x,
/// or 4x to 2x, tore every frame after it into striped tiles -- the
/// interface with it, since it is drawn in the same pass -- and 4x to 2x
/// put the wrong colours in them as well. Starting at either count was
/// clean, 1x to either was clean, and so was everything the frame's own
/// state could be suspected of: waiting for the GPU to go idle before the
/// old targets were let go, never letting go of them at all (so no
/// memory could be reused), storing the sample buffer instead of
/// discarding it. Each of those was put on the device behind a switch and
/// each tore the same. Making the *resolve target* again was the one
/// thing that cleared it, at 70% (the scene target) and at 100% (the
/// swapchain), so the driver keeps something about an image from the
/// first count that resolved into it and the image cannot be trusted
/// with a second. Nothing in the API says that, which is why it is
/// written down here.
///
/// Rejected: always resolving into a texture of our own and blitting it
/// to the window, which would have made the scene target the only
/// resolve target there is and needed no second half -- but it is a
/// whole-screen copy on every frame of every machine at full size, to
/// spare a swapchain rebuild on the frame somebody presses a row.
/// Rejected too: refusing to step between two multisampled counts on
/// this GPU, which is the bug declared a setting.
///
/// The heat haze's texture is the third image the pass can resolve into
/// and needs no entry: it is already rebuilt whenever its count differs
/// (`HeatHaze::samples`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ResolvedUnder {
    scene: u32,
    swapchain: u32,
}

impl ResolvedUnder {
    /// Whether the scene target has to be made again before the pass
    /// draws at `count`. Any change, 1x included: the scene target is
    /// the pass's colour attachment at one sample and its resolve target
    /// at more, and one fresh texture on a row press costs nothing worth
    /// telling the two apart for.
    fn scene_is_stale(self, count: u32) -> bool {
        self.scene != count
    }

    /// Whether the swapchain has to be configured again before the pass
    /// draws at `count`. Only where it is a resolve target at all --
    /// with a scene target the swapchain only ever takes the blit, and a
    /// reconfigure is a blink of the window for nothing.
    fn swapchain_is_stale(self, count: u32, has_scene_target: bool) -> bool {
        !has_scene_target && self.swapchain != count
    }
}

/// The multisampled colour target, or `None` at one sample, where the
/// pass draws straight into the swapchain and needs no second texture.
///
/// The swapchain's own format, so the resolve is a plain average and
/// not a conversion; sized off the config like the depth buffer, and
/// rebuilt wherever it is.
fn create_msaa_view(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
    sample_count: u32,
) -> Option<wgpu::TextureView> {
    if sample_count <= 1 {
        return None;
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("msaa colour target"),
        size: wgpu::Extent3d {
            width: config.width.max(1),
            height: config.height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format: config.format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    Some(texture.create_view(&wgpu::TextureViewDescriptor::default()))
}

/// The frame's configuration as the *swapchain* wants it: everything
/// the frame is drawn with, at the size of the window.
///
/// **The swapchain is always the window, whatever the game draws at**,
/// and that was not the first attempt. Configuring the swapchain itself
/// smaller and letting the display stretch it is the trick that costs
/// nothing when it works -- no extra pass, no extra texture, the
/// compositor was going to scale something anyway. It was measured, in
/// a 1600x900 window on a GTX 1050 Ti, against the same scene drawn at
/// a real 1120x630 window:
///
/// ```text
///                              gpu     solid  cutout  sky     fps
/// 1120x630 window              0.407   0.159  0.169   0.037  1187
/// 1120x630 swapchain in a
///   1600x900 window            1.939   0.704  0.884   0.204   102
/// ```
///
/// Three times *worse* than drawing every pixel, and the giveaway is
/// that every pass inflated by the same factor, sky and interface
/// included: the mismatched swapchain takes a present path that stalls
/// about seven milliseconds a frame, the card idles, it clocks down,
/// and everything it does afterwards is slow. Whether a phone's
/// compositor would do better is exactly the kind of thing that cannot
/// be checked without a phone on the desk, so it is not what ships.
fn surface_config(
    config: &wgpu::SurfaceConfiguration,
    window: crate::platform::Size,
) -> wgpu::SurfaceConfiguration {
    let window = window.non_zero();
    wgpu::SurfaceConfiguration {
        width: window.width,
        height: window.height,
        ..config.clone()
    }
}

/// The share of a window's pixels to draw, for a setting and the window
/// it is being applied to.
///
/// `None` -- the automatic choice -- is answered here rather than
/// remembered, so that a window which changes size (a phone rotated, or
/// an activity handing over a real surface after starting with a
/// placeholder) gets an answer about the window it actually has.
fn scale_for(setting: Option<f32>, window: crate::platform::Size) -> f32 {
    let window = window.non_zero();
    setting.unwrap_or_else(|| {
        crate::settings::auto_resolution_scale(window.width.saturating_mul(window.height))
    })
}

/// How big the frame is actually drawn, for a window of `window` and a
/// resolution scale of `scale`.
///
/// **Each axis rounded to the nearest whole pixel, and nothing else.**
/// The first version of this rounded both axes down to an even number,
/// on the theory that even extents divide nicely and scale cleanly; the
/// test below measured what that theory cost and it was the wrong
/// trade. 1220x2712 at 0.75 came out 914x2034 -- an aspect of 0.44936
/// against the window's 0.44985, out by more than a pixel in a thousand
/// -- and the divisibility it was buying was imaginary, because the sky
/// is drawn at a *third* of the frame (`sky_scale`) and an even number
/// is not divisible by three either.
///
/// Rounding to nearest leaves the aspect out by at most half a pixel
/// on one axis. The camera and the interface are laid out against the
/// *window's* aspect (`GraphicsState::aspect`), so what is left of that
/// shift stretches the finished frame by a fraction of a pixel on its
/// way to the glass, and what it does not do is move a button away from
/// the thumb aiming at where it is drawn.
pub(crate) fn render_size(window: crate::platform::Size, scale: f32) -> crate::platform::Size {
    let window = window.non_zero();
    // A scale that is not a number at all cannot reach here through the
    // settings (see `ClientSettings::clamp`), and this is the line that
    // would configure a swapchain with the result if one ever did.
    if !scale.is_finite() || scale >= 1.0 {
        return window;
    }
    let scale = scale.max(0.1);
    let side = |value: u32| ((value as f32 * scale).round() as u32).max(1);
    crate::platform::Size::new(side(window.width), side(window.height))
}

/// The main pass's depth buffer, at the pass's sample count: a
/// multisampled colour attachment with a single-sample depth beside it
/// is a validation error, so the two are made from the same number.
fn create_depth_view(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
    sample_count: u32,
) -> DepthViews {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth texture"),
        size: wgpu::Extent3d {
            width: config.width.max(1),
            height: config.height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format: depth_format(),
        // Read by the water's copy at the steps that read the screen, and
        // by nothing at the others: see `reflection::depth_usage`.
        usage: crate::engine::reflection::depth_usage(crate::engine::opt::water_reflections()),
        view_formats: &[],
    });
    DepthViews { attachment: texture.create_view(&wgpu::TextureViewDescriptor::default()), read: depth_read_view(&texture) }
}

/// The main pass's depth buffer, as the pass and as the water's copy see it.
pub(crate) struct DepthViews {
    /// Depth and stencil, for the attachment.
    pub attachment: wgpu::TextureView,
    /// Depth alone, for a shader to read (`reflection::Targets`).
    pub read: wgpu::TextureView,
}

/// A view of a depth buffer a shader can read: its depth aspect alone. A
/// `texture_depth_2d` cannot be bound to a view of depth and stencil both,
/// and the frame's buffer has a stencil since the outline (`opt::depth_format`).
pub(crate) fn depth_read_view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() })
}

/// The size of the terrain's globals block, for the mirror's own copy of it
/// (`reflection::Targets`).
pub(crate) fn globals_size() -> u64 {
    std::mem::size_of::<Globals>() as u64
}

#[cfg(test)]
#[path = "renderer_tests.rs"]
mod tests;

/// The rack through the real GPU.
///
/// The reference renderer in `ui::snapshot` shows what the *mesher*
/// builds; this shows what the *shader* does to it -- the same
/// `shader.wgsl`, the same texture array with its mips, the same
/// anisotropic sampler and the same `crisp_uv` path the game runs. It
/// exists because a texture bug was reported that the reference
/// renderer could not reproduce, which meant the bug lived on exactly
/// the stretch of the pipeline nothing could look at.
#[cfg(test)]
#[path = "renderer_offscreen_repro_tests.rs"]
pub(crate) mod offscreen_repro;

/// The sun's shadows, photographed and timed offscreen -- through the
/// game's own shadow code, not a copy of it.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/primitive_client/shots-review/shadows \
///     cargo test -p primitive_client --release --lib \
///     what_the_shadows_look_like -- --ignored --nocapture
///
/// SHADOW_BEFORE_WGSL=<a copy of shader.wgsl from before shadows> \
///     cargo test -p primitive_client --release --lib \
///     what_the_shadows_cost -- --ignored --nocapture
/// ```
///
/// A real piece of world -- the flattest savanna near spawn on seed 1337,
/// fifteen chunks square so the whole shadow radius is loaded -- is
/// meshed by the real mesher and uploaded into a real `Arena`. The shadow
/// pass is `ShadowPass::draw`, the pipelines are `ShadowMap`'s, the light
/// is `LightView` from a real `Sky`. What is written out here is only the
/// camera pass, and it copies the game's pipeline state the way
/// `draw_terrain_as` does.
///
/// **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the
/// crate's own directory, and a relative one lands somewhere nobody looks.
#[cfg(test)]
#[path = "renderer_shadow_tools_tests.rs"]
mod shadow_tools;

/// The lighting quality setting, photographed and timed offscreen --
/// through the game's own shaders compiled for each step, its own `Sky`
/// and `Fog`, its own shadow map, and real generated world.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/primitive_client/shots-review/lighting \
///     cargo test -p primitive_client --release --lib \
///     what_the_lighting_looks_like -- --ignored --nocapture
///
/// LIGHTING_BEFORE_DIR=<a directory holding shader.wgsl and sky.wgsl from before the setting> \
///     cargo test -p primitive_client --release --lib \
///     what_the_lighting_costs -- --ignored --nocapture
/// ```
///
/// **Four places, because the look has to hold in all of them**: the
/// flattest savanna near spawn on seed 1337 (open ground and lone trees,
/// where warm light and cool shade are easiest to judge), a forest, snow,
/// and the mouth of a real cave found in the hills -- the one place the
/// sunset must *not* reach. `LIGHTING_SCENES=savanna,cave` narrows the run.
///
/// Unlike the shadow tool this draws the **sky and the fog**, because half
/// of what the setting changes is the sky, and the other half is the
/// agreement between the sky and the distance: a picture without both
/// could not show the one fault the shared horizon exists to prevent.
///
/// **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the
/// crate's own directory.
#[cfg(test)]
#[path = "renderer_lighting_tools_tests.rs"]
mod lighting_tools;

/// A mountain at every detail level, through the real shader. A child of
/// this module only so it can fill the private `Globals`; see the file.
#[cfg(test)]
#[path = "lod_repro.rs"]
mod lod_repro;

/// The atlas split at a phone's 256 layers an array, drawn beside the atlas
/// whole and timed. A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "atlas_split_repro.rs"]
mod atlas_split_repro;

/// A render distance of twenty-four and the sea from inside it, through
/// `offscreen_repro::draw_scene` at the player's own settings. A child for
/// the reason `lod_repro` is; see the file.
#[cfg(test)]
#[path = "view_distance_repro.rs"]
mod view_distance_repro;

/// Where to stand to photograph the sun's glare, ghosts and shafts. A child
/// for the reason `haze_repro` is: it borrows `view_distance_repro`'s world.
#[cfg(test)]
#[path = "sun_fx_repro.rs"]
mod sun_fx_repro;

/// Which band of the world the solid pass's triangles are actually in,
/// after the fog cull and the frustum. A child for the reason `lod_repro`
/// is, and a sibling of `view_distance_repro`, whose world it borrows.
#[cfg(test)]
#[path = "lod_bands_repro.rs"]
mod lod_bands_repro;

/// Why the picture reads as plastic: the world at four hours from four
/// bearings, through the real passes. A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "look_repro.rs"]
mod look_repro;

/// The grade photographed: five seats a player stands in, with it and
/// without it, through the real passes. A child for the reason `lod_repro`
/// is.
#[cfg(test)]
#[path = "grade_repro.rs"]
mod grade_repro;

/// A grassy slope of the landforms near, middle and far under a low sun,
/// through the real passes: how the lips read. A child for the reason
/// `lod_repro` is.
#[cfg(test)]
#[path = "terrain_repro.rs"]
mod terrain_repro;

/// The ground's own variation held to the world: the same at forty million
/// blocks as at the same place in its period, and one field across the seams
/// of chunks and quads. A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "ground_repro.rs"]
mod ground_repro;

/// The planet photographed: the horizon's curve, the dunes, the ice, the
/// date line and the overview from above, and what the curve costs. A child
/// for the reason `lod_repro` is.
#[cfg(test)]
#[path = "planet_repro.rs"]
mod planet_repro;

/// The generator's ground photographed: the sand's layers beside whole sand,
/// a planet's clay beds in a bank, its rocky coasts. A child for the reason
/// `lod_repro` is.
#[cfg(test)]
#[path = "gen_repro.rs"]
mod gen_repro;

/// A planet's drainage networks photographed from the ground, in both
/// editions (`worldgen::Edition`). A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "catchment_repro.rs"]
mod catchment_repro;
/// A fjord and a volcano photographed from the ground (`worldgen::glacial`,
/// `worldgen::volcanoes`). A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "icefire_repro.rs"]
mod icefire_repro;

/// The ground's say over a planet's cover photographed from the ground: a
/// river's gallery through steppe, a bog in a closed hollow
/// (`worldgen::lie`). A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "ground_cover_repro.rs"]
mod ground_cover_repro;

/// The heat haze photographed over a desert at noon and over a campfire,
/// before and after the haze pass. A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "haze_repro.rs"]
mod haze_repro;

/// A meadow's seams between its blocks and the lips of its cuts, from where a
/// player stands. A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "seams_repro.rs"]
mod seams_repro;

/// The eye swept through a whole y, for lines level with it while jumping.
#[cfg(test)]
#[path = "jump_lines_repro.rs"]
mod jump_lines_repro;

#[cfg(test)]
#[path = "popin_repro.rs"]
mod popin_repro;

/// Blood, chips, sparks, smoke and rain photographed through the frame's
/// own origin-relative matrices. A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "particle_repro.rs"]
mod particle_repro;

/// Animals, dropped things, other players and the hand, lit beside the
/// terrain at every lighting step. A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "model_light_repro.rs"]
mod model_light_repro;

/// The small cross over a tuft of grass, a flower and a fire, taken apart
/// one term at a time. A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "cross_top_repro.rs"]
mod cross_top_repro;

/// Fire, char, standing torches, pits and soot, photographed. A child for
/// the reason `lod_repro` is.
#[cfg(test)]
#[path = "fire_repro.rs"]
mod fire_repro;

#[cfg(test)]
#[path = "dripstone_repro.rs"]
mod dripstone_repro;

/// The cave's forms past the spikes, a tufa spring, a sea grotto, bare
/// karst and icicles under an eave, before and after.
#[cfg(test)]
#[path = "cave_forms_repro.rs"]
mod cave_forms_repro;

/// The forest floor, the birch wood and the wild plants, before and after
/// the floor and the crowns changed. A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "flora_repro.rs"]
mod flora_repro;
#[cfg(test)]
#[path = "meadow_repro.rs"]
mod meadow_repro;
/// A lawn dug into, a fern in a gale, a prickly pear tree and a planet's
/// plains and borders, before and after the round that fixed them.
#[cfg(test)]
#[path = "break_repro.rs"]
mod break_repro;
/// Part blocks beside whole ones, snow in layers, a meadow a stone was taken
/// off and two waters from inside, before and after the round that fixed
/// them. A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "part_block_repro.rs"]
mod part_block_repro;
/// The plants' shapes, the tall grass, the five new plants and the forest
/// floor, before and after. A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "plants_repro.rs"]
mod plants_repro;
/// One fern from two blocks and eight, open and under leaves, before and
/// after it was redrawn from a photograph. A child for the reason
/// `lod_repro` is.
#[cfg(test)]
#[path = "fern_repro.rs"]
mod fern_repro;

/// Hop hanging under a bough and earth dug into, before and after. A child
/// for the reason `lod_repro` is.
#[cfg(test)]
#[path = "bine_repro.rs"]
mod bine_repro;

/// Stones, sticks and flint lying on the ground, flat and with a thickness
/// (`engine::relief`). A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "relief_repro.rs"]
mod relief_repro;

/// Every lode in every rock it lies in, and a planet's gossan and float
/// (`lode`). A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "lode_repro.rs"]
mod lode_repro;

/// A wood at every transparent-leaf distance, photographed and timed. A child
/// for the reason `lod_repro` is.
#[cfg(test)]
#[path = "leaf_distance_repro.rs"]
mod leaf_distance_repro;

/// Where a frame goes: the whole renderer run headless over a generated
/// world, timed by the GPU's own stamps and the encode clock. A child so it
/// can reach `render`'s state the way the repros do.
#[cfg(test)]
#[path = "frame_bench.rs"]
mod frame_bench;

/// Every kind of tree, alone, photographed. A child for the reason
/// `lod_repro` is.
#[cfg(test)]
#[path = "tree_repro.rs"]
mod tree_repro;

/// Leaf litter lying flush on the turf, photographed and counted for
/// z-fighting. A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "litter_repro.rs"]
mod litter_repro;

/// Water where the generator put it -- the sea, the shallows, a river, a
/// cave lake -- from above and from under the lid. A child for the reason
/// `lod_repro` is.
/// What a resolution scale does to the size of the frame, and what it
/// is not allowed to do to anything else.
#[cfg(test)]
#[path = "renderer_resolution_scale_tests.rs"]
mod resolution_scale;

#[cfg(test)]
#[path = "water_repro.rs"]
pub(crate) mod water_repro;

/// Ice, metal and a polished floor with the shine off and on, at noon and at
/// sunset (`engine::shine`). A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "block_shine_repro.rs"]
mod block_shine_repro;

#[cfg(test)]
#[path = "surfacing_repro.rs"]
mod surfacing_repro;

/// The two-by-two drying rack in each facing, bare and hung, through the
/// chunk mesher. A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "rack_repro.rs"]
mod rack_repro;

/// The lean-to in each facing, walked round, through the chunk mesher. A
/// child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "lean_to_repro.rs"]
mod lean_to_repro;

/// A wild hive on a trunk, walked round, through the chunk mesher. A child
/// for the reason `lod_repro` is.
#[cfg(test)]
#[path = "hive_repro.rs"]
mod hive_repro;

/// Every animal from the same angles, and the lean into a turn, through the
/// real shader. A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "animal_repro.rs"]
mod animal_repro;

/// **A raft on a lake with two people aboard**, through the game's own
/// pipelines: the chunk mesher's lake and shore, the water through the
/// blended pass, the raft through the entity list the network fills, and a
/// rower and a passenger through the actor pipeline, put on the deck by the
/// same `RemotePlayers::ride` the frame loop calls.
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir cargo test --release -p primitive_client --lib \
///     what_a_raft_looks_like_with_people_aboard -- --ignored --nocapture
/// ```
///
/// **Its own frame rather than `model_light_repro`'s**, because that one
/// draws no blended range -- it is about models in the light, and a lake
/// there would be a basin with nothing in it -- and a raft floating over an
/// empty pit says nothing about whether it sits on its water. What is drawn
/// here is `render`'s order for the four things in the picture: solid
/// terrain, cut-outs, the sky, the entities, other players, then the water
/// over all of it.
///
/// **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the
/// crate's own directory, and a relative one lands there.
#[cfg(test)]
#[path = "renderer_raft_repro_tests.rs"]
mod raft_repro;

/// Plants, fire and blocks near and far at anisotropy off, 4 and 16, side by
/// side and under a loupe. A child for the reason `lod_repro` is.
#[cfg(test)]
#[path = "aniso_repro.rs"]
mod aniso_repro;

/// A birch's foot and the soils, from where a player stands. A child for
/// the reason `lod_repro` is.
#[cfg(test)]
#[path = "report_repro.rs"]
mod report_repro;
