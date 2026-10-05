//! Heat haze: the air shimmering over hot ground and over a fire.
//!
//! ## What it is, on the screen
//!
//! A refraction, not a colour: the finished picture of the world read back
//! a pixel or three off where it was drawn, the offset wandering in a
//! pattern that rises. Two places it shows, because those are the two
//! places a person sees it:
//!
//! * **over hot ground, at the horizon.** Shimmer is the light crossing a
//!   long run of air lying on hot sand, and the longest runs are the ones
//!   that graze the ground far off -- so it is a band at and just under the
//!   horizon, strongest there and gone a little way above it and toward
//!   the feet. Only by day, only out of doors, only where it is hot and
//!   not raining: a desert at noon, a savanna in a heatwave.
//! * **over a fire**: a column a block wide and a couple tall rising off
//!   each lit hearth near the player (the ones `Particles` already keeps for
//!   their smoke), weaker the further off it is.
//!
//! ## Why a band and not the depth buffer
//!
//! Real shimmer grows with the distance the light travels through hot air,
//! and the honest way to know that distance per pixel is depth. The main
//! pass stores no depth (`StoreOp::Discard` -- measured free on a tiler and
//! kept), and storing it again for this would be a cost every frame on every
//! device for an effect that is off on phones and absent most of the time
//! on a desktop. The horizon band is that distance, approximated by where it
//! is longest: a pixel just under the horizon line *is* far ground seen at a
//! grazing angle, and one at the bottom of the screen is the sand at the
//! player's feet. Rejected with it: a world-space pass that ray-marched hot
//! air columns (a cost per pixel to answer a question the band answers for
//! nothing), and particles drawn as distortion sprites (they would need the
//! picture they distort -- the same pass split -- *and* a sprite pipeline).
//!
//! ## What it costs, and when
//!
//! Nothing at all unless the setting is on *and* something is hot enough in
//! view this frame ([`Haze::is_visible`]). Then the main pass is split
//! before the hand: the world is resolved into a texture of its own, and a
//! second pass draws it back through this offset and puts the hand and the
//! interface on top -- which is why the hotbar never wobbles. See
//! `Renderer::render`, and the measurement beside `HazeTarget`.

use glam::{DVec3, Mat4, Vec3, Vec4};

/// The most fires whose heat is drawn at once: the same eight hearths the
/// particles keep (`particles::MAX_HEARTHS`), so every fire with a plume of
/// smoke has a column of shimmer under it and no fire has one without.
pub const MAX_PLUMES: usize = 8;

/// How far off a fire's shimmer is still drawn, in blocks. Past about this
/// a column a block wide is a few pixels, and a few pixels moved by a
/// pixel is noise rather than heat.
pub const PLUME_RANGE: f32 = 28.0;

/// How far a pixel of the ground band is moved at full heat, as a share of
/// the screen's height: about two and a half pixels at 1080 lines. A
/// shimmer has to be seen, not read -- at five pixels the far hills melted.
const GROUND_SHIFT: f32 = 0.0024;

/// ...and over a fire at arm's length, where the eye is closest to it and
/// the air hottest.
const PLUME_SHIFT: f32 = 0.0040;

/// One fire's heat, as the frame hands it over: where it burns, in the
/// world, and how strongly it shows (0..1, already faded with distance).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Plume {
    pub at: DVec3,
    pub strength: f32,
}

/// What is hot this frame. Built by the frame (it knows the weather, the
/// sky, the air and the fires) and drawn by the renderer (it knows the
/// camera and the screen).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Haze {
    /// How hot the ground under the open sky is, 0..1. See [`ground_heat`].
    pub ground: f32,
    pub plumes: [Plume; MAX_PLUMES],
    pub plume_count: usize,
}

impl Haze {
    /// Anything to draw at all. False is the frame drawn exactly as it was
    /// before this file existed -- one pass, no extra texture read.
    pub fn is_visible(&self) -> bool {
        self.ground > 0.01 || self.plumes[..self.plume_count].iter().any(|p| p.strength > 0.01)
    }

    /// Adds a fire, nearest first being the caller's business. Past
    /// [`MAX_PLUMES`] it is dropped.
    pub fn add_plume(&mut self, at: DVec3, strength: f32) {
        if self.plume_count < MAX_PLUMES && strength > 0.01 {
            self.plumes[self.plume_count] = Plume { at, strength: strength.min(1.0) };
            self.plume_count += 1;
        }
    }

    /// The shader's block for this frame: the horizon's height on the
    /// screen and every fire's column, projected through `view_proj`
    /// about `origin` (`Camera::view_proj_about`).
    pub fn uniform(&self, view_proj: Mat4, origin: Vec3, eye: Vec3, forward: Vec3, aspect: f32, seconds: f32) -> HazeUniform {
        let mut out = HazeUniform::zeroed();
        // The horizon: a point far along the look, levelled. Its height on
        // the screen is where the far ground meets the sky. Looking
        // straight up or down there is none -- the band is then off the
        // screen and costs only the arithmetic that finds that out.
        let level = Vec3::new(forward.x, 0.0, forward.z).normalize_or_zero();
        let horizon = if level == Vec3::ZERO {
            -10.0
        } else {
            screen_v(view_proj, eye + level * 1000.0).unwrap_or(-10.0)
        };
        out.ground = [self.ground.clamp(0.0, 1.0), horizon, seconds % 600.0, GROUND_SHIFT];
        let mut count = 0usize;
        for plume in &self.plumes[..self.plume_count] {
            // Measured from the origin in f64 and only then narrowed, for
            // `Camera::eye_from`'s reason: a million blocks out an f32 world
            // position has sixteenths between its neighbours.
            let base = (plume.at - origin.as_dvec3()).as_vec3();
            let top = base + Vec3::Y * 2.4;
            let side = base + Vec3::new(-forward.z, 0.0, forward.x).normalize_or_zero() * 0.6;
            let (Some(b), Some(t), Some(s)) = (project(view_proj, base), project(view_proj, top), project(view_proj, side)) else {
                continue;
            };
            let half_width = ((s.x - b.x) * aspect).hypot(s.y - b.y).max(0.004);
            let height = (b.y - t.y).max(0.004);
            out.plumes[count] = [b.x, b.y, half_width, height];
            out.plume_strength[count / 4][count % 4] = plume.strength.clamp(0.0, 1.0);
            count += 1;
        }
        out.screen = [aspect, count as f32, PLUME_SHIFT, 0.0];
        out
    }
}

/// A world point (measured from the render origin) on the screen, in the
/// texture's own coordinates -- x right 0..1, y *down* 0..1 -- or `None`
/// behind the eye.
fn project(view_proj: Mat4, point: Vec3) -> Option<glam::Vec2> {
    let clip = view_proj * Vec4::new(point.x, point.y, point.z, 1.0);
    if clip.w <= 0.05 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    Some(glam::Vec2::new(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5))
}

fn screen_v(view_proj: Mat4, point: Vec3) -> Option<f32> {
    project(view_proj, point).map(|p| p.y)
}

/// The heat haze's block, in the order `haze.wgsl` declares it.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct HazeUniform {
    /// x: the ground's heat 0..1, y: the horizon's height on the screen
    /// (0 top, 1 bottom), z: seconds, w: the ground's shift at full heat.
    pub ground: [f32; 4],
    /// x: width over height, y: how many plumes, z: a plume's shift at
    /// full heat, w: spare.
    pub screen: [f32; 4],
    /// xy: a fire's base on the screen, z: its column's half width (in
    /// heights), w: its column's height (in heights).
    pub plumes: [[f32; 4]; MAX_PLUMES],
    /// Each plume's strength, four to a row.
    pub plume_strength: [[f32; 4]; MAX_PLUMES / 4],
}

impl HazeUniform {
    fn zeroed() -> Self {
        bytemuck::Zeroable::zeroed()
    }
}

/// The GPU half: the texture the world is resolved into on a hazy frame,
/// the pipeline that reads it back bent, and the block that says how.
///
/// **Made when the setting is turned on and dropped when it is turned off**
/// (`Renderer::set_heat_haze`): a whole screen of colour is memory a phone
/// with the row off should never hold, and a pipeline compiled at the
/// first hot frame would be a hitch exactly when a player walks out into a
/// desert. Remade when the frame's size or sample count changes, which is
/// when every other attachment is.
///
/// **What a hazy frame costs**, measured on a GTX 1050 Ti at 1920x1080 with
/// 4x MSAA, the `night` world, shadows off, `PRIMITIVE_OPT_HAZE=0` and `=1`
/// alternated from one binary: the frame 9.40 ms against 9.75 (106 fps to
/// 102), the stage between the water and the interface 0.24 ms against
/// 0.52, and the solid and cut-out passes the same to the hundredth. About
/// a third of a millisecond: the extra resolve, the pass break and one
/// screen of reads. A frame with nothing hot pays none of it.
pub struct HazeTarget {
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    uniform_group: wgpu::BindGroup,
    /// The world, resolved, on a hazy frame; read by the haze pass.
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    world_group: wgpu::BindGroup,
    pub samples: u32,
}

impl HazeTarget {
    /// A target for a frame of `size` in `format`, drawn at `samples`
    /// against a depth buffer of `depth_format` -- the main pass's own
    /// attachments, so the hand and the interface after it are valid.
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        samples: u32,
        depth_format: wgpu::TextureFormat,
    ) -> Self {
        let size = (size.0.max(1), size.1.max(1));
        // Linear and clamped: a bent read lands between pixels, and one
        // past the edge of the frame takes the edge.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("heat haze sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let world_layout = &device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("heat haze world layout"),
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
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("heat haze world"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            // One: a multisampled main pass resolves into it, as it
            // resolves into the swapchain on a frame with no haze.
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            // COPY_DST for the photographs (`haze_repro`), which put a frame
            // drawn elsewhere in here to bend it.
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let world_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("heat haze world group"),
            layout: world_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("heat haze uniform"),
            size: std::mem::size_of::<HazeUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("heat haze uniform layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let uniform_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("heat haze uniform group"),
            layout: &uniform_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("heat haze shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("haze.wgsl").into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("heat haze pipeline layout"),
            bind_group_layouts: &[world_layout, &uniform_layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("heat haze pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: "vs_haze", buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_haze",
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            // The pass it is drawn in carries the main pass's depth buffer,
            // freshly cleared, for the hand that follows: this writes none
            // of it and is tested against none of it.
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Always,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState { count: samples, mask: !0, alpha_to_coverage_enabled: false },
            multiview: None,
        });
        HazeTarget { pipeline, uniform, uniform_group, texture, view, world_group, samples }
    }

    /// The frame size this was made for: the texture's own, so the two
    /// cannot disagree.
    pub fn size(&self) -> (u32, u32) {
        (self.texture.width(), self.texture.height())
    }

    pub fn write(&self, queue: &wgpu::Queue, block: &HazeUniform) {
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(block));
    }

    /// The world, bent, over the whole frame: three vertices.
    pub fn draw<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.world_group, &[]);
        pass.set_bind_group(1, &self.uniform_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// How hot the ground looks from where the player stands, 0..1.
///
/// **The air the server says the body is in, the place, and the sun.** The
/// air (`shelter::Reading::air_c`) is the one number that already knows the
/// season, the hour and the latitude; but it also knows a campfire, so on
/// its own it would put a desert's shimmer over a meadow beside a hearth.
/// So the band needs the place to be hot ground as well -- sand or straw
/// grass, `hot_ground` -- or the air to be past what any fire next to a
/// player gives (a heatwave on any ground). And it needs the sun: shimmer
/// is sunlight heating the ground, and a desert night is clear. Rain, a
/// roof and the inside of a hill take it away whole.
pub fn ground_heat(air_c: f32, hot_ground: f32, sun: f32, wet: f32, sheltered: f32) -> f32 {
    let warm = smoothstep(24.0, 36.0, air_c) * hot_ground.clamp(0.0, 1.0);
    let scorching = smoothstep(36.0, 44.0, air_c) * 0.6;
    let sun = smoothstep(0.35, 0.85, sun);
    warm.max(scorching) * sun * (1.0 - wet.clamp(0.0, 1.0)) * (1.0 - sheltered.clamp(0.0, 1.0))
}

/// How a fire's shimmer fades with its distance from the eye: whole within
/// a few blocks, gone at [`PLUME_RANGE`].
pub fn plume_strength(distance: f32) -> f32 {
    1.0 - smoothstep(4.0, PLUME_RANGE, distance)
}

/// Whether the air over a fire can be seen from the eye: nothing opaque
/// on the line between them, the fire's own cell and the one over it
/// excepted.
///
/// **A wall between the player and a fire is a wall without a shimmer on
/// it.** The haze is drawn on the screen and knows no depth, so a column
/// over a fire in the next room would bend the wall in front of it. Asked
/// once a frame for at most eight fires, a step every half block: a few
/// dozen block reads.
pub fn in_sight(eye: DVec3, air: DVec3, opaque: impl Fn(i32, i32, i32) -> bool) -> bool {
    let fire = (air.x.floor() as i32, air.y.floor() as i32, air.z.floor() as i32);
    let span = air - eye;
    let steps = (span.length() * 2.0).ceil().max(1.0) as i32;
    (1..steps).all(|i| {
        let at = eye + span * (f64::from(i) / f64::from(steps));
        let cell = (at.x.floor() as i32, at.y.floor() as i32, at.z.floor() as i32);
        let at_fire = cell.0 == fire.0 && cell.2 == fire.2 && (cell.1 == fire.1 || cell.1 == fire.1 - 1);
        at_fire || !opaque(cell.0, cell.1, cell.2)
    })
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A desert at noon shimmers, the same desert at night or in rain
    /// does not, and a meadow beside a campfire does not either** -- the
    /// last being the case the air temperature alone would get wrong.
    #[test]
    fn only_hot_ground_under_a_high_sun_shimmers() {
        let noon_desert = ground_heat(38.0, 1.0, 1.0, 0.0, 0.0);
        assert!(noon_desert > 0.9, "a desert at noon: {noon_desert}");
        assert_eq!(ground_heat(38.0, 1.0, 0.0, 0.0, 0.0), 0.0, "a desert at night");
        assert_eq!(ground_heat(38.0, 1.0, 1.0, 1.0, 0.0), 0.0, "a desert in rain");
        assert_eq!(ground_heat(38.0, 1.0, 1.0, 0.0, 1.0), 0.0, "under a roof");
        assert_eq!(ground_heat(31.0, 0.0, 1.0, 0.0, 0.0), 0.0, "a meadow warmed by a fire beside it");
        assert!(ground_heat(18.0, 1.0, 1.0, 0.0, 0.0) < 0.01, "a desert in winter");
        assert!(ground_heat(42.0, 0.0, 1.0, 0.0, 0.0) > 0.3, "a heatwave on any ground");
    }

    /// A fire behind a wall shimmers nowhere; one in the open does.
    #[test]
    fn a_fire_behind_a_wall_does_not_bend_the_wall() {
        let eye = DVec3::new(0.5, 65.6, 0.5);
        let fire = DVec3::new(6.5, 64.6, 0.5);
        assert!(in_sight(eye, fire, |_, _, _| false));
        assert!(!in_sight(eye, fire, |x, _, _| x == 3), "a wall at x = 3 let the fire be seen");
        assert!(in_sight(eye, fire, |x, y, z| (x, y, z) == (6, 64, 0)), "the fire's own block hid it");
    }

    /// Nothing hot is nothing drawn: the frame takes the single pass it
    /// always did (see `Renderer::render`).
    #[test]
    fn a_cool_frame_with_no_fire_draws_no_haze() {
        assert!(!Haze::default().is_visible());
        let mut fire = Haze::default();
        fire.add_plume(DVec3::new(3.0, 64.0, 3.0), plume_strength(40.0));
        assert!(!fire.is_visible(), "a fire past the range still shimmers");
        fire.add_plume(DVec3::new(3.0, 64.0, 3.0), plume_strength(3.0));
        assert!(fire.is_visible());
    }

    /// The column over a fire stands *over* it on the screen -- its base
    /// where the fire is, its top above -- and the horizon is mid-screen
    /// when the look is level. A sign wrong anywhere here is a shimmer
    /// hanging under the fire, or a band across the sky.
    #[test]
    fn the_column_rises_off_the_fire_and_the_band_lies_on_the_horizon() {
        let camera = crate::engine::camera::Camera::new(DVec3::new(0.5, 65.6, 0.5), 16.0 / 9.0);
        let origin = Vec3::new(0.0, 64.0, 0.0);
        let view_proj = camera.view_proj_about(origin);
        let forward = camera.forward();
        let mut haze = Haze { ground: 1.0, ..Haze::default() };
        haze.add_plume(DVec3::new(0.5, 64.5, 0.5) + forward.as_dvec3() * 5.0, 1.0);
        let block = haze.uniform(view_proj, origin, camera.eye_from(origin), forward, 16.0 / 9.0, 1.0);
        assert!((block.ground[1] - 0.5).abs() < 0.02, "the horizon of a level look is at {}", block.ground[1]);
        assert_eq!(block.screen[1], 1.0);
        let [x, y, half, height] = block.plumes[0];
        assert!((x - 0.5).abs() < 0.02, "the fire straight ahead is drawn at x = {x}");
        assert!(y > 0.5, "a fire below the eye has its base above the horizon ({y})");
        assert!(height > 0.05 && half > 0.01, "the column is {half} wide and {height} tall");
    }
}
