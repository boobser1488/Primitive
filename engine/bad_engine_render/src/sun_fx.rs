//! **The sun in the eye**: the glare round it, the ghosts a lens throws
//! across the frame, and the shafts of light it sends through a crown or
//! past the edge of a ridge ("добавь эффекты от солнца — блики там и
//! прочее").
//!
//! Three things, each a step of one row (СОЛНЦЕ, [`SunEffects`]) and each
//! dearer than the one before it:
//!
//! * **The glare** -- a soft warm bloom round the disc, drawn *over*
//!   everything, so the rim of a leaf or a ridge against the sun is eaten
//!   into by it the way a bright light eats into what stands in front of it
//!   in a photograph. Stronger and warmer at the horizon. One quad.
//! * **The flare** -- six faint ghosts, hexagons and discs, on the line from
//!   the sun through the middle of the screen, while the sun itself is in
//!   the frame and not covered. Six quads in the same draw.
//! * **The rays** -- a radial smear of the bright sky toward the sun over a
//!   quarter-size copy of the frame, added back. Shafts come out of every
//!   gap a crown or a cloud deck leaves, which is the one thing that makes a
//!   wood at evening read as a wood at evening. A pass of its own, and the
//!   world resolved into a texture to feed it, so High and Ultra only.
//!
//! The sun's path on water is not here: `shader.wgsl` already lays it
//! (`WATER_GLITTER`, through the water's own Fresnel), and a second one
//! drawn on the screen would be a second sun on the lake.
//!
//! ## Covered or not: three ways of asking, and why this one
//!
//! The flare has to go out when the sun goes behind a tree and come back
//! when it comes out, smoothly -- a ghost shining through a mountain is the
//! bug that makes the whole effect read as a sticker.
//!
//! * **The depth buffer at the sun's pixel.** What every engine does, and
//!   not available here: the main pass stores no depth (`renderer.rs`, "Nothing
//!   reads this buffer after the pass") because on a tile-based phone the
//!   store is a copy of the whole buffer out of tile memory, and multisampled
//!   depth cannot be read on GLES at all. Turning the store back on for a
//!   flare would be paying the phone's price for a desktop effect.
//! * **An occlusion query.** Asynchronous, a frame or two late, boolean on
//!   GLES (no count, so no half-covered sun), and a readback to manage.
//! * **The blocks, from the CPU, and the cloud from the sky's own
//!   arithmetic -- chosen.** A handful of rays from the eye over the sun's
//!   disc through the loaded chunks ([`seen_through`]): an opaque block stops
//!   one, a leaf lets some of it through, so a sun in a crown flickers to
//!   the strength the leaves leave rather than off and on. A few hundred
//!   block reads a frame. The cloud is worked out where the ghosts are
//!   placed, in `vs_sun_fx`, through `deck_at` -- the very function the
//!   deck is drawn with, so a flare cannot shine through a cloud the player
//!   can see. What neither sees is a figure or an animal in front of the
//!   sun, which is a blink nobody would miss.
//!
//! The rays need no such test: they *are* a picture of what covers the
//! sun, built from the frame itself, so a ridge in front of a low sun
//! makes shafts past its edge rather than putting them out.
//!
//! ## What turns them off
//!
//! Under water (the sky there is the lid), under weather (rain and the
//! overcast take the sun out of the sky -- see [`Conditions`]), in a mist
//! or smoke that has pulled the view in, and in a cave, where the blocks
//! cover the sun and the rays fade with how far underground the eye is.
//! At night the moon gets the glare only, faint and cold, and never ghosts
//! or shafts: a moon is not bright enough to flare a lens.
//!
//! ## What it costs
//!
//! Measured in `CHANGELOG.md` under the entry that added it; the shape of it
//! is: the glare and the flare are one draw of seven quads with a trivial
//! fragment, nothing at all while the sun is out of view; the rays are the
//! heat haze's price (a resolve into a texture and a pass break) plus a
//! quarter-size pass of 28 taps, paid only while the sun is near the frame.

use glam::{DVec3, Mat4, Vec3};

/// The shafts' shader: the bright sky smeared toward the sun at a quarter
/// of the frame's size, and the two ways of adding it back. Public so a
/// game's tests can hold it to a phone's GLSL and to the `SunFx` block the
/// sky's own sun-effect entry points declare (`SunUniform`).
pub const SUN_RAYS_WGSL: &str = include_str!("sun_rays.wgsl");

/// The СОЛНЦЕ row: how much of the sun reaches the lens. Each step keeps
/// everything the one before it drew.
///
/// **Written into a game's settings file by variant name, in lower case**
/// (`sun_effects = "rays"`), which is why the derive and the rename moved
/// with the enum and why neither is to be touched: a renamed variant is a
/// player's saved setting that no longer parses, and a file that does not
/// parse is a game that starts with every setting forgotten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SunEffects {
    /// Nothing: the sky's own disc and halo, as before this existed.
    Off,
    /// The bloom round the sun. One quad.
    Glare,
    /// ...and the ghosts across the frame. The same draw.
    Flare,
    /// ...and the shafts. A pass of its own.
    Rays,
}

impl SunEffects {
    pub const ALL: [SunEffects; 4] = [SunEffects::Off, SunEffects::Glare, SunEffects::Flare, SunEffects::Rays];

    /// Walked, not wrapped, as every graded row is: pressing past the top
    /// does not drop the picture to nothing.
    pub fn step(self, delta: i32) -> Self {
        let at = Self::ALL.iter().position(|step| *step == self).unwrap_or(1) as i32;
        Self::ALL[(at + delta).clamp(0, Self::ALL.len() as i32 - 1) as usize]
    }

    pub fn flare(self) -> bool {
        self >= SunEffects::Flare
    }

    pub fn rays(self) -> bool {
        self >= SunEffects::Rays
    }
}

/// How many ghosts the flare throws. `SUN_GHOSTS` in `sky.wgsl` is the
/// same number; `the_ghost_count_is_the_shader_s` holds them together.
pub const GHOSTS: u32 = 6;

// **How much of a cell a ray toward the sun gets through is the game's to
// say**, and the walk below asks for it as a number -- 1 for air, 0 for a
// wall, between for a leaf or a fence -- not for a block. Three ways of
// asking were weighed:
//
// * *A trait over the block type* (`impl Light for MyBlock`): every caller
//   imports it, and a bound lands on a function whose only question is a
//   float.
// * *A column of the block table* (`BlockTable`'s way, for the light): a
//   column nobody else reads. Which share a leaf lets through is this
//   effect's taste -- a crown drawn see-through is a lattice with sky in
//   it, and a sun behind one thickness glints -- not a fact about the
//   block the light, the mesher and the collision would all want.
// * **A closure that answers with the share (chosen).** The
//   classification stays where the blocks are, the call is one the
//   optimiser sees through (the walk is a few hundred reads a frame), and
//   a test stands stone in with `0.0`.

/// The sun's disc as the sky draws it, in radians from its centre to its
/// rim (`smoothstep(0.042, 0.032, d)` in `fs_sky`): where the occlusion
/// rays are spread and where the cloud is asked about.
pub const DISC_RADIUS: f32 = 0.037;

/// How much of the light from `toward` reaches `eye` through the world,
/// 0..1: the mean over a ray at the disc's centre and six round its rim,
/// each walked cell by cell through `block` for `reach` blocks or out of
/// the top of the world.
///
/// `block` answers with the share of that cell's light which gets through
/// it (see the note above), and `None` for a column that is not loaded,
/// which is open sky: nothing is drawn there either. The eye's own cell is
/// skipped -- a head in a bush is not a bush in front of the sun.
pub fn seen_through(eye: DVec3, toward: Vec3, reach: f32, top: i32, block: impl Fn(i32, i32, i32) -> Option<f32>) -> f32 {
    let toward = toward.normalize_or_zero();
    if toward == Vec3::ZERO {
        return 0.0;
    }
    let side = toward.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
    let up = side.cross(toward);
    let mut total = ray(eye, toward, reach, top, &block);
    for k in 0..6 {
        let angle = k as f32 * std::f32::consts::TAU / 6.0;
        let offset = (side * angle.cos() + up * angle.sin()) * (DISC_RADIUS * 0.8);
        total += ray(eye, (toward + offset).normalize(), reach, top, &block);
    }
    total / 7.0
}

/// One ray's transmittance, walked through the grid cell by cell
/// (Amanatides and Woo), so a ray that clips the corner of a block meets
/// it and one that passes a pixel beside it does not.
fn ray(eye: DVec3, dir: Vec3, reach: f32, top: i32, block: &impl Fn(i32, i32, i32) -> Option<f32>) -> f32 {
    let dir = dir.as_dvec3();
    let mut cell = eye.floor().as_ivec3();
    let step = glam::IVec3::new(dir.x.signum() as i32, dir.y.signum() as i32, dir.z.signum() as i32);
    let next_edge = |p: f64, c: i32, d: f64| -> f64 {
        if d > 0.0 {
            (f64::from(c) + 1.0 - p) / d
        } else if d < 0.0 {
            (p - f64::from(c)) / -d
        } else {
            f64::INFINITY
        }
    };
    let mut t_max = DVec3::new(next_edge(eye.x, cell.x, dir.x), next_edge(eye.y, cell.y, dir.y), next_edge(eye.z, cell.z, dir.z));
    let t_delta = DVec3::new(1.0 / dir.x.abs(), 1.0 / dir.y.abs(), 1.0 / dir.z.abs());
    let mut through = 1.0f32;
    loop {
        // Out to the nearest wall of the cell.
        let t = if t_max.x < t_max.y && t_max.x < t_max.z {
            cell.x += step.x;
            t_max.x += t_delta.x;
            t_max.x - t_delta.x
        } else if t_max.y < t_max.z {
            cell.y += step.y;
            t_max.y += t_delta.y;
            t_max.y - t_delta.y
        } else {
            cell.z += step.z;
            t_max.z += t_delta.z;
            t_max.z - t_delta.z
        };
        if t > f64::from(reach) || (cell.y >= top && step.y >= 0) || (cell.y < 0 && step.y <= 0) {
            return through;
        }
        match block(cell.x, cell.y, cell.z) {
            None => return through,
            Some(share) => through *= share,
        }
        if through < 0.01 {
            return 0.0;
        }
    }
}

/// What the hour, the weather and the place say about the light, gathered
/// by the caller (`lib.rs`) so [`effects`] can be a function of numbers.
#[derive(Debug, Clone, Copy)]
pub struct Conditions {
    /// Toward the sun, unit length (`-Sky::sun_direction`).
    pub sun_toward: Vec3,
    /// `Sky::sun_elevation`: 0 on the horizon, 1 overhead.
    pub sun_elevation: f32,
    /// Toward the moon, and how much of it there is to see
    /// (`Sky::moonlight`, which is its lit share times how high it stands).
    pub moon_toward: Vec3,
    pub moonlight: f32,
    /// `Sky::overcast` and `Sky::rain_arrived`, 0..1.
    pub overcast: f32,
    pub rain: f32,
    /// How far the view still reaches against what the render distance
    /// gives, 0..1: one in clear air, a fifth in a bog's mist, nearly
    /// nothing in a smoke-filled hut.
    pub air_clear: f32,
    /// How far underground the eye is, 0..1 (`fog::underground_fraction`).
    pub underground: f32,
    pub underwater: bool,
}

/// What the frame is handed: which way the light is and how much of each
/// effect it makes. All zero draws nothing -- the `Default`, which is what
/// every tool that never heard of this hands the renderer.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SunFx {
    /// Lunar glow belongs to the sky behind cutout leaves, not to the lens.
    pub lunar: bool,
    /// Toward the light, unit length.
    pub toward: Vec3,
    /// The glare's colour times its strength.
    pub glare: Vec3,
    /// How far the glare reaches, in screen heights from its centre.
    pub reach: f32,
    /// The ghosts' strength, 0..1.
    pub flare: f32,
    /// The shafts' strength, 0..1...
    pub rays: f32,
    /// ...and their colour, brightest channel at one.
    pub ray_tint: Vec3,
}

/// The glare's colour high in the sky: white with the faintest warmth,
/// because a noon sun is not yellow and the sky's halo next to it is not.
const GLARE_HIGH: Vec3 = Vec3::new(1.00, 0.93, 0.80);
/// ...and on the horizon, the colour of the sky's own sunset glow, so the
/// bloom over a ridge at evening is the same orange as the air round it.
const GLARE_LOW: Vec3 = Vec3::new(1.00, 0.60, 0.28);
/// How bright the bloom is at its centre, high and low. **A quarter of
/// white at noon**, added over a sky already near white there -- enough to
/// eat a few pixels into a leaf against the disc and no more. Nearly twice
/// that at the horizon, where the sun is the brightest thing in a dimming
/// sky and a photograph of it is all glare.
const GLARE_NOON: f32 = 0.22;
const GLARE_LOW_EXTRA: f32 = 0.20;
/// The moon's: cold, and a tenth of the noon sun's at a full moon -- a
/// faint ring, never a bloom.
const GLARE_MOON: Vec3 = Vec3::new(0.62, 0.70, 0.92);
const GLARE_MOON_STRENGTH: f32 = 0.10;

/// Turns the hour, the weather, the place and how much of the sun the
/// blocks leave (`sun_seen`, `moon_seen` -- from [`seen_through`], eased)
/// into what is drawn, for the step the player chose.
pub fn effects(level: SunEffects, sky: &Conditions, sun_seen: f32, moon_seen: f32) -> SunFx {
    if level == SunEffects::Off || sky.underwater {
        return SunFx::default();
    }
    let smooth = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    // The sky: the disc goes out under weather as `fs_sky`'s `through_cloud`
    // does, only faster -- a glare is a *bright* sun, and the dim patch a
    // storm leaves is not one. Squared, so a sky half overcast is a quarter.
    let clear = (1.0 - sky.overcast.clamp(0.0, 1.0)).powi(2) * (1.0 - sky.rain.clamp(0.0, 1.0));
    // The air: whole until the view is pulled in to about half of what the
    // distance gives, gone by a fifth (the bog's mist at its thickest).
    let air = smooth(0.2, 0.55, sky.air_clear);
    let open = clear * air;
    let up = smooth(-0.03, 0.06, sky.sun_elevation);
    if up > 0.0 {
        // How near the horizon: one at sunset, gone by thirty degrees.
        let low = 1.0 - smooth(0.05, 0.5, sky.sun_elevation);
        let seen = sun_seen.clamp(0.0, 1.0);
        let strength = (GLARE_NOON + GLARE_LOW_EXTRA * low) * up * open * seen;
        return SunFx {
            lunar: false,
            toward: sky.sun_toward.normalize_or_zero(),
            glare: GLARE_HIGH.lerp(GLARE_LOW, low) * strength,
            reach: 0.40 + 0.25 * low,
            flare: if level.flare() { up * open * seen } else { 0.0 },
            // Not by `seen`: a ridge in front of a low sun is where the
            // shafts come from. By the cave instead, where the frame is dark
            // stone and a torch-lit wall would otherwise be taken for sky.
            rays: if level.rays() { up * open * (0.45 + 0.55 * low) * (1.0 - sky.underground.clamp(0.0, 1.0)) } else { 0.0 },
            // The glare's own colour, brightest channel at one: the shafts
            // are the same light, and smeared from the sky alone they came
            // out the sky's blue-white even at sunset.
            ray_tint: GLARE_HIGH.lerp(GLARE_LOW, low),
        };
    }
    let moon = sky.moonlight.clamp(0.0, 1.0) * moon_seen.clamp(0.0, 1.0) * open;
    if moon <= 0.0 {
        return SunFx::default();
    }
    SunFx {
        lunar: true,
        toward: sky.moon_toward.normalize_or_zero(),
        glare: GLARE_MOON * (GLARE_MOON_STRENGTH * moon),
        reach: 0.30,
        flare: 0.0,
        rays: 0.0,
        ray_tint: Vec3::ZERO,
    }
}

impl SunFx {
    /// A low sun straight ahead, wholly seen and in clear air: what a
    /// game's "force the sun" switch draws whatever the hour and the place,
    /// so the passes can be priced in a bench world at the hour it was saved
    /// at (the game's `opt::sun_force`).
    pub fn forced(forward: Vec3, level: SunEffects) -> SunFx {
        let toward = (forward.normalize_or_zero() + Vec3::Y * 0.12).normalize_or_zero();
        let sky = Conditions {
            sun_toward: toward,
            sun_elevation: 0.15,
            moon_toward: -toward,
            moonlight: 0.0,
            overcast: 0.0,
            rain: 0.0,
            air_clear: 1.0,
            underground: 0.0,
            underwater: false,
        };
        effects(level, &sky, 1.0, 0.0)
    }

    /// The block `sky.wgsl` and `sun_rays.wgsl` read for a frame seen
    /// through `view_proj`, and which of the three it is worth drawing --
    /// or `None` when the light is behind the eye or nothing is left of it.
    /// `height` is the frame's height in pixels, which the ghosts are
    /// drawn on a grid of (`GHOST_PIXEL` in `sky.wgsl`).
    pub fn frame(&self, view_proj: Mat4, aspect: f32, height: f32) -> Option<SunFrame> {
        if self.glare == Vec3::ZERO && self.flare <= 0.0 && self.rays <= 0.0 {
            return None;
        }
        let clip = view_proj * self.toward.extend(0.0);
        // Behind, or so near the edge of the view that the division is
        // noise: nothing of the sun reaches a lens pointed away from it.
        if clip.w <= 1e-3 {
            return None;
        }
        let at = glam::Vec2::new(clip.x, clip.y) / clip.w;
        let off = at.x.abs().max(at.y.abs());
        let smooth = |a: f32, b: f32, x: f32| {
            let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        // The glare lingers while its skirt still reaches into the frame;
        // the ghosts only while the sun is in it -- a flare from a sun off
        // the edge is a real lens's, and it reads as a fault in a game; the
        // shafts while the sun is near enough for them to cross the frame.
        let glare = self.glare * (1.0 - smooth(1.0, 1.0 + self.reach * 2.0, off));
        let flare = self.flare * (1.0 - smooth(0.92, 1.08, off));
        let rays = self.rays * (1.0 - smooth(1.15, 1.9, off));
        let shafts = self.ray_tint * rays;
        let block = SunUniform {
            screen: [at.x, at.y, aspect, height],
            glare: [glare.x, glare.y, glare.z, flare],
            toward: [self.toward.x, self.toward.y, self.toward.z, DISC_RADIUS],
            shape: [self.reach, shafts.x, shafts.y, shafts.z],
        };
        let sprites = glare.max_element() > 1e-3 || flare > 1e-3;
        let shafts = rays > 1e-3;
        (sprites || shafts).then_some(SunFrame { block, sprites, ghosts: flare > 1e-3, rays: shafts })
    }
}

/// One frame's worth of [`SunFx`], projected.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SunFrame {
    pub block: SunUniform,
    /// The glare draw is worth making.
    pub sprites: bool,
    /// ...with the ghosts in it.
    pub ghosts: bool,
    /// The shafts' pass is worth making.
    pub rays: bool,
}

/// The block both shaders read, in the order they declare it (`SunFx` in
/// `sky.wgsl` and `sun_rays.wgsl`).
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SunUniform {
    /// xy: the light on the screen in clip space, z: width over height,
    /// w: the frame's height in pixels.
    pub screen: [f32; 4],
    /// rgb: the glare's colour times its strength, w: the ghosts' strength.
    pub glare: [f32; 4],
    /// xyz: toward the light in the world, w: the disc's radius in radians.
    pub toward: [f32; 4],
    /// x: the glare's reach in screen heights, yzw: the shafts' colour
    /// times their strength.
    pub shape: [f32; 4],
}

/// How much of the light the blocks leave, eased so a sun sliding behind
/// a trunk dims over a few frames rather than in one. Kept by the caller
/// between frames, one for the sun and one for the moon.
#[derive(Debug, Clone, Copy, Default)]
pub struct Sight {
    shown: f32,
}

impl Sight {
    /// About a tenth of a second to close most of the gap: quick enough
    /// that a flare is never seen lagging the trunk it went behind, slow
    /// enough that a sun flickering through a swaying crown glints rather
    /// than strobes.
    pub fn follow(&mut self, seen: f32, dt: f32) -> f32 {
        let rate = (dt.max(0.0) * 14.0).min(1.0);
        self.shown += (seen.clamp(0.0, 1.0) - self.shown) * rate;
        self.shown
    }
}

/// The world, resolved, on a frame with shafts in it, and what makes them.
///
/// **The heat haze's arrangement** (`haze::HazeTarget`): the main pass
/// resolves into `view` instead of the screen, the pass is broken after the
/// particles, the shafts are drawn into a quarter-size texture from it, and
/// a second pass puts the world back with the shafts added before the hand
/// and the interface go on. A frame with the sun out of view draws none of
/// this and is the frame it always was.
pub struct RaysTarget {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    world_group: wgpu::BindGroup,
    rays_view: wgpu::TextureView,
    rays_group: wgpu::BindGroup,
}

/// The GPU half: the block, the glare's pipeline and, on the Rays step, the
/// shafts' targets and pipelines. Made when the row is turned on, dropped
/// when it is turned off, and made again when the sample count or the frame
/// changes size, as `HazeTarget` is.
pub struct SunFxGpu {
    uniform: wgpu::Buffer,
    pub group: wgpu::BindGroup,
    sprites: wgpu::RenderPipeline,
    lunar: wgpu::RenderPipeline,
    frame_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    rays_pipeline: Option<RaysPipelines>,
    rays: Option<RaysTarget>,
    format: wgpu::TextureFormat,
    pub samples: u32,
    pub level: SunEffects,
}

struct RaysPipelines {
    shafts: wgpu::RenderPipeline,
    compose: wgpu::RenderPipeline,
    add: wgpu::RenderPipeline,
}

/// How much smaller than the frame the shafts are drawn, on each axis. A
/// sixteenth of the pixels: the smear is a blur along a line already, and
/// the linear stretch back up is softer than anything it carries.
pub const RAYS_DIVISOR: u32 = 4;

impl SunFxGpu {
    /// Everything for `level` (which must not be `Off`), drawn at `samples`
    /// against the main pass's depth format, into frames of `format`.
    /// `globals` and `clouds` are the sky's two layouts, and `sky_source`
    /// is the sky's WGSL: the glare and the ghosts are the entry points
    /// `vs_sun_fx` and `fs_sun_fx` *in the sky's own shader*, because they
    /// read the cloud deck through the very function the sky draws it with
    /// (`deck_at`), so that a flare cannot shine through a cloud the player
    /// can see.
    ///
    /// **The sky's text is handed in, not included here**, because the sky
    /// is a game's look as much as its shader: its colours, its moon's
    /// picture and its grade are the game's, and an engine that carried
    /// them would carry a game's art. Rejected: moving the sky shader into
    /// this crate along with the sprites and specialising the game's art
    /// into it -- the right end, and the renderer core's (plan step 8b,
    /// the pipeline that compiles the sky is `renderer.rs`'s). What the
    /// entry points need of the text is the contract a test in the game
    /// holds it to: the groups (globals, clouds, this block), the `SunFx`
    /// struct as [`SunUniform`] writes it, and `SUN_GHOSTS` as [`GHOSTS`].
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        samples: u32,
        depth_format: wgpu::TextureFormat,
        globals: &wgpu::BindGroupLayout,
        clouds: &wgpu::BindGroupLayout,
        level: SunEffects,
        sky_source: &str,
    ) -> Self {
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sun fx uniform"),
            size: std::mem::size_of::<SunUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sun fx uniform layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sun fx uniform group"),
            layout: &uniform_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }],
        });
        let multisample = wgpu::MultisampleState { count: samples, mask: !0, alpha_to_coverage_enabled: false };
        // Drawn over whatever is there, tested against nothing and writing
        // no depth: a glare is in the eye, not in the world.
        let over = Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::Always,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        });
        // Added, and the alpha left as it was: light on a lens only ever
        // adds, and the swapchain's alpha is not this pass's to change.
        let additive = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        };
        // The sky's module, compiled as written: the entry points here read
        // neither the lighting step nor the grade, and `deck_at` is the same
        // at every step.
        let sky = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sun fx (sky) shader"),
            source: wgpu::ShaderSource::Wgsl(sky_source.into()),
        });
        let sprites_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sun fx sprites layout"),
            bind_group_layouts: &[globals, clouds, &uniform_layout],
            push_constant_ranges: &[],
        });
        let sprite_pipeline = |label, depth_stencil| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&sprites_layout),
            vertex: wgpu::VertexState { module: &sky, entry_point: "vs_sun_fx", buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &sky,
                entry_point: "fs_sun_fx",
                targets: &[Some(wgpu::ColorTargetState { format, blend: Some(additive), write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil,
            multisample,
            multiview: None,
        });
        let sprites = sprite_pipeline("sun glare and flare", over.clone());
        let lunar = sprite_pipeline("moon glow in sky samples", over.clone().map(|mut depth| {
            depth.depth_compare = wgpu::CompareFunction::Equal;
            depth
        }));
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sun rays frame layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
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
        // Linear and clamped: the shafts' taps land between pixels, and the
        // quarter-size picture is stretched back up through it.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sun rays sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let rays_pipeline = level.rays().then(|| {
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("sun rays shader"),
                source: wgpu::ShaderSource::Wgsl(SUN_RAYS_WGSL.into()),
            });
            let shafts_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("sun rays layout"),
                bind_group_layouts: &[&frame_layout, &uniform_layout],
                push_constant_ranges: &[],
            });
            let back_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("sun rays compose layout"),
                bind_group_layouts: &[&frame_layout, &uniform_layout, &frame_layout],
                push_constant_ranges: &[],
            });
            let shafts = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("sun rays"),
                layout: Some(&shafts_layout),
                vertex: wgpu::VertexState { module: &shader, entry_point: "vs_full", buffers: &[] },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: "fs_rays",
                    targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::REPLACE), write_mask: wgpu::ColorWrites::ALL })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
            });
            let back = |label: &str, entry: &str, blend: wgpu::BlendState| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&back_layout),
                    vertex: wgpu::VertexState { module: &shader, entry_point: "vs_full", buffers: &[] },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: entry,
                        targets: &[Some(wgpu::ColorTargetState { format, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })],
                    }),
                    primitive: wgpu::PrimitiveState::default(),
                    depth_stencil: over.clone(),
                    multisample,
                    multiview: None,
                })
            };
            RaysPipelines {
                compose: back("sun rays compose", "fs_compose", wgpu::BlendState::REPLACE),
                add: back("sun rays add", "fs_rays_add", additive),
                shafts,
            }
        });
        SunFxGpu { uniform, group, sprites, lunar, frame_layout, sampler, rays_pipeline, rays: None, format, samples, level }
    }

    pub fn write(&self, queue: &wgpu::Queue, block: &SunUniform) {
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(block));
    }

    /// The world's texture for a frame of `size` with shafts in it, made on
    /// the first such frame and again when the frame changes size. `None`
    /// on a step without shafts.
    pub fn rays_target(&mut self, device: &wgpu::Device, size: (u32, u32)) -> Option<&RaysTarget> {
        self.rays_pipeline.as_ref()?;
        let size = (size.0.max(1), size.1.max(1));
        if self.rays.as_ref().is_none_or(|target| (target.texture.width(), target.texture.height()) != size) {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("sun rays world"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                // One: a multisampled main pass resolves into it, as it
                // does into the swapchain.
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let small = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("sun rays"),
                size: wgpu::Extent3d {
                    width: size.0.div_ceil(RAYS_DIVISOR),
                    height: size.1.div_ceil(RAYS_DIVISOR),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let rays_view = small.create_view(&wgpu::TextureViewDescriptor::default());
            let world_group = self.frame_group(device, &view);
            let rays_group = self.frame_group(device, &rays_view);
            self.rays = Some(RaysTarget { texture, view, world_group, rays_view, rays_group });
        }
        self.rays.as_ref()
    }

    /// The shafts' target, if one has been made for this frame's size.
    pub fn rays(&self) -> Option<&RaysTarget> {
        self.rays.as_ref()
    }

    /// A texture and the linear sampler, as the shafts read the frame.
    /// Public for the hazy frame, whose world is the haze's texture.
    pub fn frame_group(&self, device: &wgpu::Device, view: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sun rays frame group"),
            layout: &self.frame_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        })
    }

    /// The shafts, from `world` (the haze's texture on a hazy frame, this
    /// target's own when `None`) into the quarter-size texture: a pass of
    /// its own, encoded between the main pass and the one that puts the
    /// world back.
    pub fn draw_shafts(&self, encoder: &mut wgpu::CommandEncoder, world: Option<&wgpu::BindGroup>) {
        let (Some(pipelines), Some(target)) = (&self.rays_pipeline, &self.rays) else { return };
        let world = world.unwrap_or(&target.world_group);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sun rays pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.rays_view,
                resolve_target: None,
                // Every pixel is written: nothing underneath is read.
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&pipelines.shafts);
        pass.set_bind_group(0, world, &[]);
        pass.set_bind_group(1, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// The world back from this target's texture with the shafts added:
    /// the first draw of the second pass on a frame with shafts and no haze.
    pub fn compose<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>) {
        let (Some(pipelines), Some(target)) = (&self.rays_pipeline, &self.rays) else { return };
        pass.set_pipeline(&pipelines.compose);
        pass.set_bind_group(0, &target.world_group, &[]);
        pass.set_bind_group(1, &self.group, &[]);
        pass.set_bind_group(2, &target.rays_group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// The shafts alone, added over a world the haze has already put back.
    /// `world` is the haze's texture, read for what each shaft is seen over.
    pub fn add_shafts<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, world: &'a wgpu::BindGroup) {
        let (Some(pipelines), Some(target)) = (&self.rays_pipeline, &self.rays) else { return };
        pass.set_pipeline(&pipelines.add);
        pass.set_bind_group(0, world, &[]);
        pass.set_bind_group(1, &self.group, &[]);
        pass.set_bind_group(2, &target.rays_group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// The glare, and the ghosts when `ghosts`: one draw, a quad an
    /// instance. `globals` and `clouds` are the sky's own groups.
    pub fn draw_sprites<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, globals: &'a wgpu::BindGroup, clouds: &'a wgpu::BindGroup, ghosts: bool, lunar: bool) {
        pass.set_pipeline(if lunar { &self.lunar } else { &self.sprites });
        pass.set_bind_group(0, globals, &[]);
        pass.set_bind_group(1, clouds, &[]);
        pass.set_bind_group(2, &self.group, &[]);
        pass.draw(0..6, 0..if ghosts { 1 + GHOSTS } else { 1 });
    }
}

#[cfg(test)]
#[path = "sun_fx_tests.rs"]
mod tests;
