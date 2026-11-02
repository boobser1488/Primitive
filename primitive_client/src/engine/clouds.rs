//! **The cloud layer as a volume**: a slab of air a hundred and fifty blocks
//! deep, marched by the sky's own shader at a quarter of the frame's width
//! and height and laid back over the sky at full size (`fs_cloud_march` and
//! `fs_sky_volume` in `sky.wgsl`).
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
//! `sky.wgsl`). `PRIMITIVE_OPT_CLOUDS` forces either path for a
//! measurement.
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

/// The path for a lighting step on a backend, unless the environment says
/// otherwise (`opt::clouds`).
///
/// **GLES is the line, not the vendor, nor the lighting step.** The phone
/// this game is played on first reaches wgpu through GLES, which is also
/// where the atlas splits and every pass is priced hardest; a Vulkan phone
/// would get the volume, and that is a measurement nobody has taken, so it
/// is the switch's to ask. The step does not decide it: see the module.
pub fn path_for(lighting: crate::engine::lighting::Quality, backend: wgpu::Backend) -> CloudPath {
    crate::engine::opt::clouds().unwrap_or_else(|| default_path(lighting, backend))
}

// The lighting step is kept in the signature though nothing reads it now:
// it is the one thing that would take the volume away again on a device
// that cannot pay for it, and every caller already has it to hand.

/// [`path_for`] without the environment, which a test can hold to.
pub fn default_path(_lighting: crate::engine::lighting::Quality, backend: wgpu::Backend) -> CloudPath {
    if backend == wgpu::Backend::Gl {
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
/// (`PRIMITIVE_OPT_CLOUD_SCALE`; level, thirty degrees up, overhead):
/// four 0.23 / 0.50 / 0.55 ms, three 0.36 / 0.79 / 0.72, two 1.00 / 1.56 /
/// 1.92 -- three is over the budget looking up, two is three times it.
/// The terrain's edge against the sky is drawn at full size regardless.
/// The price is softness: an edge is a dozen screen pixels of blur, most
/// of which the sky steepens back (`cloud_edge_sharpened` in `sky.wgsl`).
pub const MARCH_SCALE: u32 = 4;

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

/// The march's picture, and the group the sky reads it through.
///
/// **Group 2, bindings 1 and 2**: group 1 is the cloud field the march
/// itself reads, and a texture cannot be sampled in the pass that renders
/// into it, so the picture cannot live beside the field. Binding 0 of
/// group 2 is the sun's block (`vs_sun_fx`), which no sky pipeline binds.
pub struct CloudVolume {
    view: wgpu::TextureView,
    pub bind_group: wgpu::BindGroup,
    pub size: (u32, u32),
}

impl CloudVolume {
    /// The march's size for a frame of `width` x `height`.
    pub fn march_size((width, height): (u32, u32)) -> (u32, u32) {
        let scale = crate::engine::opt::cloud_scale().unwrap_or(MARCH_SCALE);
        (width.div_ceil(scale).max(1), height.div_ceil(scale).max(1))
    }

    pub fn layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cloud volume layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        })
    }

    /// The sky's layout with the volume's group after it: what
    /// `fs_sky_volume` is built against.
    pub fn sky_layout(
        device: &wgpu::Device,
        globals: &wgpu::BindGroupLayout,
        clouds: &wgpu::BindGroupLayout,
        volume: &wgpu::BindGroupLayout,
    ) -> wgpu::PipelineLayout {
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky volume pipeline layout"),
            bind_group_layouts: &[globals, clouds, volume],
            push_constant_ranges: &[],
        })
    }

    /// A picture for a frame of `frame` pixels.
    pub fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, frame: (u32, u32)) -> Self {
        let size = Self::march_size(frame);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cloud march"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: MARCH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        // Linear and clamped: the stretch back up is the whole point of the
        // small picture, and a repeat would wrap the top row's cloud into
        // the bottom row's edge.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cloud march sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cloud volume"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        Self { view, bind_group, size }
    }

    /// The march pipeline: the sky's vertex stage and `fs_cloud_march`, over
    /// the sky's own two groups, into the picture. `sky_shader` is the sky's
    /// module compiled for the lighting step, so the volume catches the
    /// sunset exactly as the deck does.
    pub fn march_pipeline(
        device: &wgpu::Device,
        sky_shader: &wgpu::ShaderModule,
        sky_layout: &wgpu::PipelineLayout,
    ) -> wgpu::RenderPipeline {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cloud march pipeline"),
            layout: Some(sky_layout),
            vertex: wgpu::VertexState { module: sky_shader, entry_point: "vs_sky", buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: sky_shader,
                entry_point: "fs_cloud_march",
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
    }

    /// The march, as a pass of its own before the frame.
    pub fn march<'a>(
        &'a self,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &'a wgpu::RenderPipeline,
        globals: &'a wgpu::BindGroup,
        clouds: &'a wgpu::BindGroup,
        timestamps: Option<wgpu::RenderPassTimestampWrites<'a>>,
    ) {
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
            timestamp_writes: timestamps,
            occlusion_query_set: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, globals, &[]);
        pass.set_bind_group(1, clouds, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
#[path = "clouds_tests.rs"]
mod tests;
