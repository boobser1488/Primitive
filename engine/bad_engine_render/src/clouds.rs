//! **The cloud layer as a volume**: a slab of air a hundred and fifty blocks
//! deep, marched by the sky's own shader at a quarter of the frame's width
//! and height (a third at Высоко, `march_scale_for`) and laid over the sky --
//! stretched, or (where
//! a game's temporal switch asks) a different sixteenth of the
//! frame's pixels each frame gathered into a picture the frame's size
//! (`fs_cloud_march`, `fs_cloud_resolve` and `fs_sky_volume` in `sky.wgsl`;
//! `History` says why it is gathered).
//!
//! ## Why it is a volume now
//!
//! The deck was a plane cut out of a 2D field: white where the field passed
//! a threshold, a grey step toward the sun, all of it snapped to a grid of
//! twelve-block cells so it would read as pixel art. Seen from under it at
//! any angle but straight up, each cell is a long parallelogram, and the
//! edge of every cloud came out as a staircase of half-transparent bands --
//! the "наркотские" clouds a friend of the owner named, and the reason the
//! owner asked for them to be "объемными". A plane has no belly to be dark
//! and no top to be lit, so no amount of shading on it reads as a cloud.
//!
//! ## What was weighed
//!
//! * **Billboards** (a sprite a cloud, sorted and blended). Cheap where the
//!   clouds are few, and every one of them is a flat card that turns to
//!   follow the eye: from under a deck the player sees the cards' edges
//!   crossing, and a sunset cannot light a card from the side. A sky of
//!   them is also hundreds of blended quads over the frame, which is the
//!   one cost a tile-based phone pays most for.
//! * **Marching at full resolution.** The picture this file draws, at
//!   sixteen times the pixels. The quarter-size march already costs about
//!   half a millisecond looking up into a bank on a GTX 1050 Ti; two million
//!   rays would be eight, and clouds are soft: a quarter-size picture
//!   with a linear stretch loses nothing a player can find. Terrain edges
//!   stay sharp anyway, because the sky is still drawn at full size into
//!   whatever the terrain left -- only the clouds' own picture is small.
//! * **Cloud blocks** (voxels in the world, as another block game does).
//!   They would be the world's own cubes, and the owner's request is the
//!   opposite of that: soft, irregular, realistic. They would also be
//!   meshes to stream, light and shadow two hundred blocks up over every
//!   chunk a player can see.
//!
//! ## Where the volume is drawn, and where the deck still is
//!
//! On a GLES device the deck stays: the phone is a first-class target and
//! its GPU has no half millisecond to spare. The deck is not the old deck,
//! though -- the grid is gone, and with it the staircase (see `deck_at` in
//! `sky.wgsl`). A game's switch may force either path for a
//! measurement ([`path_for`]'s `forced`).
//!
//! **Bad Engine's since step 8b-2d-i**, moved whole from a game's
//! `engine/clouds.rs`. The game's three switches -- which path, the march's
//! scale, the gather -- arrive as values (`forced`, `forced_scale`,
//! `asked`); the measurements below were taken in that game, and its tests
//! (`clouds_tests.rs`, which draw its world through its renderer) stay
//! with it.
//!
//! **Simple draws the volume too, on Vulkan and D3D12.** It drew the deck
//! at first, because Simple is the step that promises to cost what the game
//! always cost -- and Simple is the step a new player on a desktop starts
//! at, so nobody who had not opened the settings ever saw a cloud with a
//! belly. Priced on the GTX 1050 Ti at 1920x1080 (`what_the_clouds_cost`):
//! the march is 0.23 ms looking out level, which is where a player stands,
//! and 0.50-0.55 ms looking up into a bank; the sky pass with the volume in
//! it is *cheaper* than with the deck (0.84 against 0.90 ms level, 1.15
//! against 1.44 at thirty degrees up), because the deck's own fetches are
//! gone from it. The whole sky costs 0.16-0.22 ms more than the deck's --
//! under the half millisecond the volume was allowed, so the promise holds
//! well enough to show every desktop player the clouds the owner asked for.
//!
//! The water's picture of the sky (`fs_sky_dome`) draws the deck at every
//! step: it is a 512x128 picture of the whole sky smeared by ripples, the
//! deck sits where the volume's base does (one plan, `cloud_plan`), and a
//! second march for a mirror is cost with nothing to show for it.

use std::borrow::Cow;

/// Which cloud layer the sky draws. See the module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloudPath {
    /// The flat deck, inside the sky's own pass: a few fetches a pixel.
    Flat,
    /// The marched volume, a pass of its own at a quarter of the frame.
    Volume,
}

/// The path for a lighting step on a backend, unless `forced` says
/// otherwise (a game's switch, for a measurement).
///
/// **GLES is one line and a phone is the other.** A GLES device draws the
/// deck at every step: it is where the atlas splits and every pass is priced
/// hardest. A desktop on Vulkan or D3D12 draws the volume at every step (the
/// module says what it costs there). `phone` is a device whose GPU is a
/// phone's whatever it speaks -- see [`default_path_on`].
pub fn path_for(lighting: crate::lighting::Quality, backend: wgpu::Backend, phone: bool, forced: Option<CloudPath>) -> CloudPath {
    forced.unwrap_or_else(|| default_path_on(lighting, backend, phone))
}

/// [`path_for`] on a desktop without the environment, which a test can hold
/// to.
pub fn default_path(lighting: crate::lighting::Quality, backend: wgpu::Backend) -> CloudPath {
    default_path_on(lighting, backend, false)
}

/// [`path_for`] without the environment, on a phone or not.
///
/// **A Vulkan phone draws the deck at the two lower steps, and that is a
/// measurement now.** "A Vulkan phone would get the volume, and that is a
/// measurement nobody has taken" stood here, and the phone the game is
/// played on most speaks Vulkan: on its Adreno 710, at the settings it
/// ships with (Simple, 1898x854, the player standing in the test world),
/// the march was **7.0 ms of a 14.1 ms frame -- 41 frames a second against
/// 52 with the deck** (`PRIMITIVE_OPT_CLOUDS=flat`, same build, same world,
/// one run after the other, 2026-11-16). Half the GPU's frame, for the one
/// thing on the screen a phone player looks at least. The desktop's price
/// was a quarter of a millisecond; a tile-based GPU pays for a second
/// full-screen pass and its blend as it pays for nothing else.
///
/// So the lighting step decides it there, which is what the step was kept
/// in the signature for: Simple and Balanced draw the deck, and a player
/// who turns the lighting up to Vivid or High on a phone has asked for
/// what those cost. Rejected: **the deck on every phone at every step** --
/// the volume is the look the owner asked for, and a phone that can pay
/// should be let; **the march at an eighth of the frame instead** -- still
/// a second pass, and the clouds' edges are already the complaint at a
/// quarter.
pub fn default_path_on(lighting: crate::lighting::Quality, backend: wgpu::Backend, phone: bool) -> CloudPath {
    use crate::lighting::Quality;
    let low = matches!(lighting, Quality::Simple | Quality::Balanced);
    if backend == wgpu::Backend::Gl || (phone && low) {
        CloudPath::Flat
    } else {
        CloudPath::Volume
    }
}

/// The line `sky.wgsl` carries, exactly as written there; see
/// [`specialise`].
const SWITCH: &str = "const CLOUD_VOLUME: u32 = 0u;";

/// The sky's source for `path`: the text as written for the deck, the one
/// constant rewritten for the volume. Only `cloud_cover` reads it -- the
/// glare's question of how much cloud stands in front of the sun -- because
/// the sky itself is two entry points (`fs_sky`, `fs_sky_volume`) and a
/// pipeline picks one; the glare is one entry point that has to ask the
/// cloud the player can see.
pub fn specialise(source: &str, path: CloudPath) -> Cow<'_, str> {
    match path {
        CloudPath::Flat => Cow::Borrowed(source),
        CloudPath::Volume => {
            assert_eq!(source.matches(SWITCH).count(), 1, "sky.wgsl no longer carries `{SWITCH}` exactly once");
            Cow::Owned(source.replacen(SWITCH, "const CLOUD_VOLUME: u32 = 1u;", 1))
        }
    }
}

/// How much smaller than the frame the volume is marched, each way.
///
/// **Four**: a quarter each way is a sixteenth of the rays, and at four
/// the march measured 0.22-0.71 ms at 1920x1080 on a GTX 1050 Ti
/// (`what_the_clouds_cost` in `clouds_tests`), against the half
/// millisecond the volume was allowed. Measured again with the others
/// (the game's scale switch; level, thirty degrees up, overhead):
/// four 0.23 / 0.50 / 0.55 ms, three 0.36 / 0.79 / 0.72, two 1.00 / 1.56 /
/// 1.92 -- three is over the budget looking up, two is three times it.
/// That is the half millisecond Simple and Medium were held to; Высоко has
/// a millisecond, and a third ([`HIGH_MARCH_SCALE`]).
/// The terrain's edge against the sky is drawn at full size regardless.
/// The price was softness: an edge a dozen screen pixels of blur, most of
/// which the sky steepened back (`cloud_edge_sharpened` in `sky.wgsl`) and
/// none of the puffs inside it. Gathered over sixteen frames (`History`)
/// the quarter is only the cost and the picture is the frame's size; that
/// is off by default for its own price (`CloudVolume::gathers`).
pub const MARCH_SCALE: u32 = 4;

/// How much smaller than the frame the volume is marched at Высоко, each
/// way. See [`march_scale_for`].
///
/// **A third.** It was a half for one version, when the march was the
/// even sixteen steps with the billows carved into the rim alone: 0.48-0.99
/// ms against 0.15-0.25 for the quarter. The owner still saw smooth grey
/// bodies and rings of contour lines on lit flanks, and what fixed both --
/// shorter steps inside a cloud, a third light sample, scattering in three
/// octaves (`CLOUD_REFINE`, `CLOUD_LIGHT_TAPS`, `CLOUD_SCATTER_KEEP` in
/// `sky.wgsl`) -- made the half 1.10 / 1.58 / 1.34 ms. Priced on the GTX
/// 1050 Ti at 1920x1080 against the sky as it was before any of it, at the
/// quarter it was marched at (`what_the_clouds_cost`, two runs of twenty
/// rounds, interleaved, medians; the horizon / thirty degrees up /
/// overhead): the third marches in 0.50-0.56 / 0.78-0.99 / 0.63-0.87 ms
/// against 0.15-0.17 / 0.25-0.32 / 0.24-0.33, the sky pass unchanged --
/// 0.33-0.39 / 0.53-0.68 / 0.39-0.55 ms more, inside the millisecond
/// Высоко was allowed on a frame of about 7.7 ms in a forest. The half is
/// 0.8-2.1 ms more, over it. The look was worth more than the
/// resolution: the half with the even march was sharper and still a grey
/// mass, the third with these is a cumulus.
///
/// **Its rims are not the third's.** Stretched, every edge was still a ramp
/// a dozen pixels across (the owner: «края облаков размыты»), so at Высоко
/// a pixel on a rim marches its own coverage at the frame's size
/// (`CLOUD_RIM_STEP` in `sky.wgsl`, 0.45-0.58 ms on the sky pass looking
/// out and up). The march itself stays a third.
pub const HIGH_MARCH_SCALE: u32 = 3;

/// The march's scale for a lighting step, unless the environment says
/// otherwise ([`CloudVolume::scale_for`]).
///
/// **Высоко marches finer than the two steps under it.** Simple and Medium
/// promise to cost what the game always cost, and keep the quarter; High is
/// the step a desktop with a card to spare is set to, and it is where the
/// owner, on a GTX 1050 Ti, called the noon clouds «размыты и будто в низком
/// качестве». A phone never reaches this: GLES draws the deck (`path_for`).
pub fn march_scale_for(lighting: crate::lighting::Quality) -> u32 {
    use crate::lighting::Quality;
    match lighting {
        // Vivid is HIGH's light and HIGH's clouds were Balanced's: the
        // finer march stays ULTRA's, and so does what it costs.
        Quality::Simple | Quality::Balanced | Quality::Vivid => MARCH_SCALE,
        Quality::High => HIGH_MARCH_SCALE,
    }
}

/// The picture the march writes: the clouds' light, premultiplied, and how
/// much of the sky behind they hide. Half floats, because a dusk cloud is a
/// few hundredths of brightness spread over a gradient, and eight bits of
/// it banded.
pub const MARCH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// One side of the cloud noise, in texels.
///
/// **Thirty-two, and generated at load rather than shipped.** It is cut
/// into shapes by the 2D plan before it is ever seen, so its job is the
/// cauliflower of a cumulus's edge and not the cloud's outline -- which a
/// small tile does as well as a large one, with the tile turned and scaled
/// between its two uses. 32^3 is 128 KB; 64^3 would be eight times the
/// memory and the making, and the making is paid by every GPU test that
/// loads the textures, in a debug binary.
pub const NOISE_SIDE: u32 = 32;

/// A 32-bit hash of a lattice point and a seed: enough for a feature
/// point's place and a gradient's direction, and the same on every machine.
fn hash(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = seed ^ 0x9E37_79B9;
    for v in [x as u32, y as u32, z as u32] {
        h ^= v.wrapping_mul(0x85EB_CA6B);
        h = h.rotate_left(13).wrapping_mul(0xC2B2_AE35);
        h ^= h >> 16;
    }
    h
}

fn unit(h: u32) -> f32 {
    (h & 0xFFFF) as f32 / 65535.0
}

/// Distance to the nearest feature point, one point a cell on a lattice of
/// `period` cells that wraps -- so the tile repeats without a seam.
/// Inverted and clamped to 0..1: 1 at a point, 0 a cell away, which is the
/// round, puffed shape a cumulus's surface is made of.
fn worley(p: [f32; 3], period: i32, seed: u32) -> f32 {
    let cell = [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32];
    let mut nearest = f32::MAX;
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let c = [cell[0] + dx, cell[1] + dy, cell[2] + dz];
                let w = [c[0].rem_euclid(period), c[1].rem_euclid(period), c[2].rem_euclid(period)];
                let h = hash(w[0], w[1], w[2], seed);
                let at = [
                    c[0] as f32 + unit(h),
                    c[1] as f32 + unit(h >> 8 ^ 0x5bd1),
                    c[2] as f32 + unit(h.rotate_left(16)),
                ];
                let d = (at[0] - p[0]).powi(2) + (at[1] - p[1]).powi(2) + (at[2] - p[2]).powi(2);
                nearest = nearest.min(d);
            }
        }
    }
    (1.0 - nearest.sqrt()).clamp(0.0, 1.0)
}

/// Gradient noise on a wrapping lattice, 0..1.
fn perlin(p: [f32; 3], period: i32, seed: u32) -> f32 {
    let cell = [p[0].floor(), p[1].floor(), p[2].floor()];
    let f = [p[0] - cell[0], p[1] - cell[1], p[2] - cell[2]];
    let fade = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let u = [fade(f[0]), fade(f[1]), fade(f[2])];
    let corner = |dx: i32, dy: i32, dz: i32| {
        let c = [
            (cell[0] as i32 + dx).rem_euclid(period),
            (cell[1] as i32 + dy).rem_euclid(period),
            (cell[2] as i32 + dz).rem_euclid(period),
        ];
        let h = hash(c[0], c[1], c[2], seed);
        // One of twelve edge directions, as the reference noise picks them.
        let g: [f32; 3] = match h % 12 {
            0 => [1.0, 1.0, 0.0],
            1 => [-1.0, 1.0, 0.0],
            2 => [1.0, -1.0, 0.0],
            3 => [-1.0, -1.0, 0.0],
            4 => [1.0, 0.0, 1.0],
            5 => [-1.0, 0.0, 1.0],
            6 => [1.0, 0.0, -1.0],
            7 => [-1.0, 0.0, -1.0],
            8 => [0.0, 1.0, 1.0],
            9 => [0.0, -1.0, 1.0],
            10 => [0.0, 1.0, -1.0],
            _ => [0.0, -1.0, -1.0],
        };
        g[0] * (f[0] - dx as f32) + g[1] * (f[1] - dy as f32) + g[2] * (f[2] - dz as f32)
    };
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let x00 = lerp(corner(0, 0, 0), corner(1, 0, 0), u[0]);
    let x10 = lerp(corner(0, 1, 0), corner(1, 1, 0), u[0]);
    let x01 = lerp(corner(0, 0, 1), corner(1, 0, 1), u[0]);
    let x11 = lerp(corner(0, 1, 1), corner(1, 1, 1), u[0]);
    let v = lerp(lerp(x00, x10, u[1]), lerp(x01, x11, u[1]), u[2]);
    (v * 0.5 + 0.5).clamp(0.0, 1.0)
}

/// The cloud noise, RGBA8, `side` texels a side, x fastest. Every channel
/// tiles.
///
/// * **r** -- the shape: puffs (Worley at four and eight cells) carried on
///   a slow swell (gradient noise at four), the "Perlin-Worley" of the
///   cloud renderers that came before this one. The march takes it away
///   from the plan's density where it is low, which is what makes an edge
///   a row of rounded heads instead of a contour line.
/// * **g, b** -- finer puffs, at eight and sixteen cells: the detail that
///   frays the thin parts of a cloud and leaves its core alone.
/// * **a** -- gradient noise at eight, for whatever wants a softer grain.
pub fn noise_texels(side: u32) -> Vec<u8> {
    let n = side as i32;
    let mut out = Vec::with_capacity((side * side * side * 4) as usize);
    for z in 0..n {
        for y in 0..n {
            for x in 0..n {
                let at = |period: i32| {
                    let s = period as f32 / side as f32;
                    [(x as f32 + 0.5) * s, (y as f32 + 0.5) * s, (z as f32 + 0.5) * s]
                };
                let puffs = worley(at(4), 4, 11) * 0.65 + worley(at(8), 8, 12) * 0.35;
                let swell = perlin(at(4), 4, 13) * 0.7 + perlin(at(8), 8, 14) * 0.3;
                let shape = (puffs * 0.7 + swell * 0.5 - 0.1).clamp(0.0, 1.0);
                let fine = worley(at(8), 8, 15);
                let finer = worley(at(16), 16, 16);
                let grain = perlin(at(8), 8, 17);
                for v in [shape, fine, finer, grain] {
                    out.push((v * 255.0).round() as u8);
                }
            }
        }
    }
    out
}

/// The cloud noise as a 3D texture, sampled with the cloud field's own
/// sampler (linear, repeating in all three directions).
pub fn noise_texture(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let size = wgpu::Extent3d { width: NOISE_SIDE, height: NOISE_SIDE, depth_or_array_layers: NOISE_SIDE };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("cloud noise"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        // Data, not colour: the march subtracts these, and a gamma curve
        // would move every cut.
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &noise_texels(NOISE_SIDE),
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(4 * NOISE_SIDE),
            rows_per_image: Some(NOISE_SIDE),
        },
        size,
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// **The order the sixteen rays of a small texel are taken in**, frame by
/// frame: frame `n` marches the full-size pixel whose 4x4 Bayer value is
/// `n % 16` inside every small texel. Bayer rather than row by row, so two
/// frames running mark pixels as far apart as a texel allows -- a camera
/// turning mid-cycle leaves the gaps spread, not a half of every texel
/// a whole cycle old. `ray_jitter` in `sky.wgsl` used this table for the
/// depth along a ray too; that is a 2x2 table now (see there), and this one
/// only says which pixel is marched.
const BAYER: [u32; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];

/// Where frame `count`'s ray stands inside its small texel, in small
/// texels from the texel's centre: one of the sixteen full-size pixel
/// centres a texel covers at `MARCH_SCALE` four.
pub fn ray_offset(count: u64) -> [f32; 2] {
    let phase = (count % 16) as u32;
    let at = BAYER.iter().position(|&b| b == phase).expect("every phase is in the table") as u32;
    let (x, y) = (at % 4, at / 4);
    [(x as f32 + 0.5) / 4.0 - 0.5, (y as f32 + 0.5) / 4.0 - 0.5]
}

/// The block `fs_cloud_march` and `fs_cloud_resolve` read (`CloudFrame` in
/// `sky.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct CloudFrame {
    /// The last frame's view-projection: where a direction stood on the
    /// screen one frame ago.
    last_view_proj: [[f32; 4]; 4],
    /// xy: this frame's ray inside its small texel ([`ray_offset`]); z: 1
    /// where the history may be read; w: 1 where the march is gathered.
    offset: [f32; 4],
    /// xy: the small picture's size; zw: the frame's.
    sizes: [f32; 4],
}

/// The layouts every volume and its pipelines are made against, made once:
/// a bind group is only good for the layout object it was made with.
pub struct CloudLayouts {
    /// Group 2 of the sky: the picture it lays over the clear sky
    /// (bindings 1 and 2).
    pub picture: wgpu::BindGroupLayout,
    /// Group 2 of the march: the frame's block alone (binding 3).
    frame: wgpu::BindGroupLayout,
    /// Group 2 of the gather: the small picture, its sampler, the block and
    /// the history (bindings 1 to 4).
    gather: wgpu::BindGroupLayout,
    /// The sky's pipeline layout with the picture's group after it: what
    /// `fs_sky_volume` is built against.
    pub sky: wgpu::PipelineLayout,
    march: wgpu::PipelineLayout,
    gather_pipeline: wgpu::PipelineLayout,
}

fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

fn frame_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

impl CloudLayouts {
    pub fn new(device: &wgpu::Device, globals: &wgpu::BindGroupLayout, clouds: &wgpu::BindGroupLayout) -> Self {
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries })
        };
        let picture = layout("cloud picture layout", &[texture_entry(1), sampler_entry(2)]);
        let frame = layout("cloud frame layout", &[frame_entry(3)]);
        let gather = layout("cloud gather layout", &[texture_entry(1), sampler_entry(2), frame_entry(3), texture_entry(4)]);
        let pipeline_layout = |label, group: &wgpu::BindGroupLayout| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[globals, clouds, group],
                push_constant_ranges: &[],
            })
        };
        let sky = pipeline_layout("sky volume pipeline layout", &picture);
        let march = pipeline_layout("cloud march pipeline layout", &frame);
        let gather_pipeline = pipeline_layout("cloud gather pipeline layout", &gather);
        Self { picture, frame, gather, sky, march, gather_pipeline }
    }

    /// The march and the gather, from the sky's module compiled for the
    /// lighting step, so the volume catches the sunset exactly as the deck
    /// does.
    pub fn pipelines(&self, device: &wgpu::Device, sky_shader: &wgpu::ShaderModule) -> CloudPipelines {
        let pipeline = |label, layout, entry_point| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState { module: sky_shader, entry_point: "vs_sky", buffers: &[] },
                fragment: Some(wgpu::FragmentState {
                    module: sky_shader,
                    entry_point,
                    targets: &[Some(wgpu::ColorTargetState {
                        format: MARCH_FORMAT,
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
            })
        };
        CloudPipelines {
            march: pipeline("cloud march pipeline", &self.march, "fs_cloud_march"),
            gather: pipeline("cloud gather pipeline", &self.gather_pipeline, "fs_cloud_resolve"),
        }
    }
}

/// The volume's two passes before the frame.
pub struct CloudPipelines {
    march: wgpu::RenderPipeline,
    gather: wgpu::RenderPipeline,
}

/// **The march gathered over frames into a picture the frame's size**
/// (`fs_cloud_resolve` in `sky.wgsl`): two full-size pictures, each read
/// while the other is written.
///
/// The owner, on a GTX 1050 Ti at Высоко: «днём облака размыты и будто в
/// низком качестве». A quarter-size march is a dozen screen pixels of blur
/// at every edge, and the unsharp ring (`cloud_edge_sharpened`) steepens
/// the coverage without putting back a single puff smaller than a texel.
///
/// What was weighed, with the numbers the module's tools gave
/// (`what_the_clouds_cost`, 1920x1080, level / thirty degrees up /
/// overhead):
///
/// * **this** -- each frame marches one full-size pixel in sixteen, a
///   different one each frame, and lays it into the picture the last
///   frames built, turned with the camera. Sixteen frames still and the
///   picture *is* the full-size march, at the quarter march's cost plus one
///   full-size pass that reads a few texels. Its risks are the temporal
///   ones -- a smear behind a turning camera, a ghost where a cloud has
///   drifted off -- and the history is held inside what the small picture
///   says is there now (`fs_cloud_resolve`), which is what removes both;
/// * **a joint (depth- or alpha-aware) upsample** -- sharper edges from the
///   same sixteenth of the rays, but only edges: a puff narrower than a
///   texel was never marched, and there is nothing to upsample it from. It
///   would sharpen the outline the owner did not complain about and leave
///   the "low quality" inside it;
/// * **a march size per lighting step** (Высоко at a half) -- priced at
///   first at 1.00 / 1.56 / 1.92 ms against 0.23 / 0.50 / 0.55 for the
///   quarter and set aside; priced again side by side with the quarter it
///   added 0.3-0.75 ms and was taken, and Высоко marches at a third now
///   that the march does more a ray ([`HIGH_MARCH_SCALE`]);
/// * **finer erosion noise** -- set aside at first because detail finer
///   than a texel aliases. It was the other half of the softness, though:
///   the owner's cloud was a smooth ramp of density with no heads on it,
///   and a march at the frame's full size drew it just as soft. It is in
///   the density now (`CLOUD_BILLOW` and `CLOUD_FILL` in `sky.wgsl`),
///   faded out where the step is too long to hold it.
///
/// **This stays off by default with both of those in.** It gathers only
/// the quarter (`ray_offset` is the sixteen pixels of a quarter's texel),
/// so at Высоко it would mean going back to the quarter and paying the
/// gather's 0.69-0.89 ms on top -- more than the third costs, for a picture
/// that converges only while the camera is still, with a one-frame ghost
/// where the sky clears, and the dither of sixteen jittered rays on every
/// rim while it converges (`compare_horizon_x2` in the gather's report). The
/// third is as sharp on the first frame and has none of the three.
struct History {
    views: [wgpu::TextureView; 2],
    /// `gather[i]` reads `views[i]` and is drawn into `views[1 - i]`.
    gather: [wgpu::BindGroup; 2],
    /// `sky[i]` lays `views[i]` over the sky.
    sky: [wgpu::BindGroup; 2],
    /// The picture the last gather wrote, which the sky reads.
    current: usize,
}

/// The march's picture, the gathered one where there is one, and the groups
/// the sky reads them through.
///
/// **Group 2, bindings 1 and 2**: group 1 is the cloud field the march
/// itself reads, and a texture cannot be sampled in the pass that renders
/// into it, so the picture cannot live beside the field. Binding 0 of
/// group 2 is the sun's block (`vs_sun_fx`), which no sky pipeline binds.
pub struct CloudVolume {
    view: wgpu::TextureView,
    frame: wgpu::Buffer,
    frame_group: wgpu::BindGroup,
    /// The small picture laid over the sky as it is, where nothing is
    /// gathered.
    small_sky: wgpu::BindGroup,
    history: Option<History>,
    pub size: (u32, u32),
    full: (u32, u32),
    /// Frames marched since the picture was made: the phase of the ray.
    count: u64,
    /// The view-projection the last frame was drawn with; none before the
    /// first, which is a history nobody wrote.
    last_view_proj: Option<glam::Mat4>,
}

impl CloudVolume {
    /// How much smaller than the frame the march is, each way, at a lighting
    /// step: [`march_scale_for`] unless `forced_scale` (a game's switch) says
    /// otherwise.
    pub fn scale_for(lighting: crate::lighting::Quality, forced_scale: Option<u32>) -> u32 {
        forced_scale.unwrap_or_else(|| march_scale_for(lighting))
    }

    /// The march's size for a frame of `width` x `height` at `scale`.
    pub fn march_size((width, height): (u32, u32), scale: u32) -> (u32, u32) {
        (width.div_ceil(scale).max(1), height.div_ceil(scale).max(1))
    }

    /// Whether the volume is gathered over frames: only where the
    /// game's switch asks (`asked`), and never where
    /// the march is already full size.
    ///
    /// **Off by default, for now, on two measurements.** The gather pass
    /// alone costs 0.69-0.89 ms at 1920x1080 on the GTX 1050 Ti
    /// (`what_the_clouds_cost` with `CLOUDS_GATHER_ONLY=1`; the march
    /// 0.22-0.33, the sky pass unchanged at 0.85) -- more than twice the
    /// 0.3 ms the clouds were allowed to grow by. And a sky that clears
    /// from one frame to the next keeps a ghost a frame long (3.1 levels
    /// on average, 52 at worst, `the_history_is_let_go_where_the_sky_behind_a_cloud_is_uncovered`).
    /// What it buys is real: sixteen frames still and the picture is the
    /// full-size march to 0.04 levels, against 0.72 for the stretch, and
    /// the fur of streaks on the crowns is gone. The way down in cost is
    /// the neighbourhood (nine loads a pixel, where the bilinear footprint
    /// is four) and the format (a 16-bit RGBA history read and written at
    /// the frame's size).
    pub fn gathers(asked: Option<bool>, forced_scale: Option<u32>) -> bool {
        asked.unwrap_or(false) && forced_scale != Some(1)
    }

    /// A picture for a frame of `frame` pixels at a lighting step; gathered
    /// over frames when `gather` says so.
    pub fn new(
        device: &wgpu::Device,
        layouts: &CloudLayouts,
        frame: (u32, u32),
        gather: bool,
        lighting: crate::lighting::Quality,
        forced_scale: Option<u32>,
    ) -> Self {
        let scale = Self::scale_for(lighting, forced_scale);
        // The gather's sixteen rays are the sixteen pixels of a quarter's
        // texel (`ray_offset`); at any other scale it would march the wrong
        // ones, so it is the quarter's alone.
        Self::marched_at(device, layouts, frame, gather && scale == MARCH_SCALE, scale)
    }

    /// [`new`](Self::new) at a march `scale` of the caller's: a tool's full-size
    /// march to hold the gathered one to.
    pub fn marched_at(device: &wgpu::Device, layouts: &CloudLayouts, frame: (u32, u32), gather: bool, scale: u32) -> Self {
        let size = Self::march_size(frame, scale);
        let picture = |label, (width, height): (u32, u32)| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: MARCH_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let view = picture("cloud march", size);
        // Linear and clamped: the stretch back up is the whole point of the
        // small picture, and a repeat would wrap the top row's cloud into
        // the bottom row's edge -- and, in the gather, a cloud that left the
        // top of the screen into the bottom of the next frame.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cloud march sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cloud frame"),
            size: std::mem::size_of::<CloudFrame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sky_group = |picture: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("cloud volume"),
                layout: &layouts.picture,
                entries: &[
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(picture) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                ],
            })
        };
        let small_sky = sky_group(&view);
        let frame_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cloud frame"),
            layout: &layouts.frame,
            entries: &[wgpu::BindGroupEntry { binding: 3, resource: frame_buffer.as_entire_binding() }],
        });
        let history = gather.then(|| {
            let views = [picture("cloud history a", frame), picture("cloud history b", frame)];
            let gather_group = |past: &wgpu::TextureView| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("cloud gather"),
                    layout: &layouts.gather,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                        wgpu::BindGroupEntry { binding: 3, resource: frame_buffer.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(past) },
                    ],
                })
            };
            History {
                gather: [gather_group(&views[0]), gather_group(&views[1])],
                sky: [sky_group(&views[0]), sky_group(&views[1])],
                views,
                current: 0,
            }
        });
        Self {
            view,
            frame: frame_buffer,
            frame_group,
            small_sky,
            history,
            size,
            full: frame,
            count: 0,
            last_view_proj: None,
        }
    }

    /// The group the sky reads the clouds through this frame: the gathered
    /// picture the last [`march`](Self::march) wrote, or the small one.
    pub fn bind_group(&self) -> &wgpu::BindGroup {
        match &self.history {
            Some(history) => &history.sky[history.current],
            None => &self.small_sky,
        }
    }

    /// Whether this volume gathers over frames.
    pub fn is_gathered(&self) -> bool {
        self.history.is_some()
    }

    /// Whether this volume is the one a frame of `frame` pixels, gathered or
    /// not as `gather` says and marched at `scale`, would make.
    pub fn fits(&self, frame: (u32, u32), gather: bool, scale: u32) -> bool {
        self.full == frame && self.is_gathered() == gather && self.size == Self::march_size(frame, scale)
    }

    /// The march, and the gather after it where there is one, as passes of
    /// their own before the frame. `view_proj` is the one this frame's
    /// globals were written with; the stamps, where given, open on the
    /// march and close on the gather, so the F3 line's clouds are both.
    #[allow(clippy::too_many_arguments)]
    pub fn march<'a>(
        &'a mut self,
        encoder: &mut wgpu::CommandEncoder,
        queue: &wgpu::Queue,
        pipelines: &'a CloudPipelines,
        globals: &'a wgpu::BindGroup,
        clouds: &'a wgpu::BindGroup,
        view_proj: glam::Mat4,
        timestamps: Option<wgpu::RenderPassTimestampWrites<'a>>,
    ) {
        let gathered = self.history.is_some();
        let offset = if gathered { ray_offset(self.count) } else { [0.0, 0.0] };
        let frame = CloudFrame {
            last_view_proj: self.last_view_proj.unwrap_or(view_proj).to_cols_array_2d(),
            offset: [offset[0], offset[1], f32::from(u8::from(self.last_view_proj.is_some())), f32::from(u8::from(gathered))],
            sizes: [self.size.0 as f32, self.size.1 as f32, self.full.0 as f32, self.full.1 as f32],
        };
        queue.write_buffer(&self.frame, 0, bytemuck::bytes_of(&frame));
        let (open, close) = match &timestamps {
            Some(stamps) => (
                Some(wgpu::RenderPassTimestampWrites {
                    query_set: stamps.query_set,
                    beginning_of_pass_write_index: if gathered && std::env::var_os("CLOUDS_GATHER_ONLY").is_some() { None } else { stamps.beginning_of_pass_write_index },
                    end_of_pass_write_index: if gathered { None } else { stamps.end_of_pass_write_index },
                }),
                gathered.then(|| wgpu::RenderPassTimestampWrites {
                    query_set: stamps.query_set,
                    beginning_of_pass_write_index: if std::env::var_os("CLOUDS_GATHER_ONLY").is_some() { stamps.beginning_of_pass_write_index } else { None },
                    end_of_pass_write_index: stamps.end_of_pass_write_index,
                }),
            ),
            None => (None, None),
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cloud march pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        // Every pixel is written: a ray that meets no cloud
                        // writes nothing-and-clear.
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: open,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&pipelines.march);
            pass.set_bind_group(0, globals, &[]);
            pass.set_bind_group(1, clouds, &[]);
            pass.set_bind_group(2, &self.frame_group, &[]);
            pass.draw(0..3, 0..1);
        }
        if let Some(history) = &mut self.history {
            let past = history.current;
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cloud gather pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &history.views[1 - past],
                    resolve_target: None,
                    // Every pixel is written, so nothing is loaded.
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: close,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&pipelines.gather);
            pass.set_bind_group(0, globals, &[]);
            pass.set_bind_group(1, clouds, &[]);
            pass.set_bind_group(2, &history.gather[past], &[]);
            pass.draw(0..3, 0..1);
            drop(pass);
            history.current = 1 - past;
        }
        self.count = self.count.wrapping_add(1);
        self.last_view_proj = Some(view_proj);
    }
}

