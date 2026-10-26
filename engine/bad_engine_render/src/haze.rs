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
//!   their smoke), weaker the further off it is and the smaller the fire
//!   (`campfire::Flame::heat`).
//!
//! ## The column is in the world, and the fire is not in it
//!
//! It was a shape on the screen: a smear from where the fire's base was
//! drawn up to where a point two blocks over it was drawn. Seen from the
//! side that is a column; seen from above -- a player tending a fire looks
//! down into it -- the two points land on top of each other and the smear
//! lies over the fire itself, so the stones, the wood and the flame of the
//! hearth were what wobbled, four pixels at a time ("марево сдвигает части
//! модели костра", "слишком сильное"). And it starts at the fire's floor,
//! so even from the side the flame and the top of the ring shimmered.
//!
//! Now each pixel's ray is followed into the world ([`plume_weight`], and
//! `haze.wgsl` line for line): it is bent by how close it passes to the
//! column's axis, and by where along the column it passes -- **from a block
//! and a half over the fire's floor**, over the tallest flame there is
//! (`mesh::flame_shape`), up to [`COLUMN_TOP`]. A ray that meets the fire's
//! own cell or the flame over it is not bent at all: whatever it shows is
//! the fire, or something in front of it. What is left to shimmer is the
//! air over the fire and what is seen through it, and from straight above
//! there is nothing behind that air but the fire, so nothing shimmers.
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

/// ...and over a roaring fire at arm's length, where the eye is closest to
/// it and the air hottest: about a pixel and a half at 1080 lines.
///
/// **It was 0.0040**, four pixels, laid over the fire itself -- and the
/// player called it too strong. Four pixels of wobble on the thing being
/// looked at is a fault in the picture; a pixel and a half on the air over
/// it is heat. A steady fire is two thirds of this, a small one a third
/// (`campfire::Flame::heat`).
pub const PLUME_SHIFT: f32 = 0.0014;

/// Where the shimmering air over a fire starts, in blocks over the floor of
/// the fire's cell: over the top of the tallest flame drawn
/// (`mesh::flame_shape`, a roaring fire's 1.48), so no flame and no stone
/// of the ring is ever in it.
pub const COLUMN_FOOT: f32 = 1.5;

/// ...and where it has thinned to nothing.
pub const COLUMN_TOP: f32 = 3.9;

/// How far from the axis the column reaches, in blocks: a little under the
/// half block of the fire's cell, so a ray that passes the axis close enough
/// to be bent and then goes down would land in the fire's own cell -- which
/// bends nothing.
pub const COLUMN_RADIUS: f32 = 0.45;

/// One fire's heat, as the frame hands it over: the middle of the floor of
/// the fire's cell, in the world, and how strongly it shows (0..1, already
/// faded with distance and scaled by the size of the fire).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Plume {
    pub at: DVec3,
    pub strength: f32,
}

/// The middle of the floor of a fire's cell: what [`Haze::add_plume`] takes.
pub fn plume_base(cell: (i32, i32, i32)) -> DVec3 {
    DVec3::new(f64::from(cell.0) + 0.5, f64::from(cell.1), f64::from(cell.2) + 0.5)
}

/// The point [`in_sight`] is asked about for a fire: the foot of its column.
pub fn plume_sight(cell: (i32, i32, i32)) -> DVec3 {
    plume_base(cell) + DVec3::Y * f64::from(COLUMN_FOOT)
}

/// **How much a ray from `eye` along `dir` is bent by the column over a
/// fire whose cell's floor is centred on `base`**, 0..1 -- the shader's
/// `plume_weight`, line for line, so a test can ask what a pixel does.
///
/// Nought when the ray meets the fire's own cell or the flame over it (the
/// box a block wide from the floor to [`COLUMN_FOOT`]): what it shows is the
/// fire, or something in front of the fire, and neither is behind hot air.
/// Otherwise the weight is the column's at the point where the ray passes
/// nearest its axis: full on the axis, nothing at [`COLUMN_RADIUS`], rising
/// in over the bottom third of the column and thinning out over its top
/// two fifths.
///
/// **Built for the tests alone**: the frame's own copy is the shader's, fed
/// the same three numbers through the block (`HazeUniform::column`), so the
/// column a test asks about and the column a player sees are one column.
#[cfg(test)]
pub fn plume_weight(eye: Vec3, dir: Vec3, base: Vec3) -> f32 {
    let lo = base - Vec3::new(0.5, 0.0, 0.5);
    let hi = base + Vec3::new(0.5, COLUMN_FOOT, 0.5);
    // A ray level to an axis divides by nought; a millionth instead keeps
    // the slab test finite on both sides of the shader, where a nought
    // times an infinity is a NaN with no agreed answer.
    let dir = Vec3::select(dir.abs().cmplt(Vec3::splat(1e-6)), Vec3::splat(1e-6), dir);
    let inv = Vec3::ONE / dir;
    let t0 = (lo - eye) * inv;
    let t1 = (hi - eye) * inv;
    let near = t0.min(t1).max_element();
    let far = t0.max(t1).min_element();
    if near <= far && far > 0.0 {
        return 0.0;
    }
    let o = eye - base;
    let a = dir.x * dir.x + dir.z * dir.z;
    if a < 1e-6 {
        return 0.0;
    }
    let t = -(o.x * dir.x + o.z * dir.z) / a;
    if t <= 0.0 {
        return 0.0;
    }
    let (dx, dz) = (o.x + dir.x * t, o.z + dir.z * t);
    let across = (1.0 - (dx * dx + dz * dz) / (COLUMN_RADIUS * COLUMN_RADIUS)).max(0.0);
    let up = (o.y + dir.y * t - COLUMN_FOOT) / (COLUMN_TOP - COLUMN_FOOT);
    across * smoothstep(0.0, 0.35, up) * (1.0 - smoothstep(0.6, 1.0, up))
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
        // The column is followed per pixel in the world (`plume_weight`), so
        // the shader is handed a way back from the screen into it -- the
        // inverse of the camera -- and the eye, and each fire where it is.
        out.inverse_view_proj = view_proj.inverse().to_cols_array_2d();
        out.eye = [eye.x, eye.y, eye.z, 0.0];
        let mut count = 0usize;
        for plume in &self.plumes[..self.plume_count] {
            // Measured from the origin in f64 and only then narrowed, for
            // `Camera::eye_from`'s reason: a million blocks out an f32 world
            // position has sixteenths between its neighbours.
            let base = (plume.at - origin.as_dvec3()).as_vec3();
            out.plumes[count] = [base.x, base.y, base.z, plume.strength.clamp(0.0, 1.0)];
            count += 1;
        }
        out.screen = [aspect, count as f32, PLUME_SHIFT, 0.0];
        out.column = [COLUMN_FOOT, COLUMN_TOP, COLUMN_RADIUS, 0.0];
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
    /// The camera's view and projection inverted, about the render origin:
    /// a pixel's ray into the world.
    pub inverse_view_proj: [[f32; 4]; 4],
    /// xyz: the eye, from the render origin. w: spare.
    pub eye: [f32; 4],
    /// x: [`COLUMN_FOOT`], y: [`COLUMN_TOP`], z: [`COLUMN_RADIUS`], w:
    /// spare. Handed over rather than written into the shader a second
    /// time, so `plume_weight` and the shader cannot drift apart.
    pub column: [f32; 4],
    /// xyz: the middle of the floor of a fire's cell, from the render
    /// origin. w: how strongly its air bends, 0..1.
    pub plumes: [[f32; 4]; MAX_PLUMES],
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

    /// The horizon is mid-screen when the look is level, and a fire is
    /// handed to the shader where it is in the world, from the render
    /// origin. A sign wrong here is a band across the sky, or a column
    /// standing over some other block.
    #[test]
    fn the_band_lies_on_the_horizon_and_the_fire_is_where_it_burns() {
        let camera = crate::engine::camera::Camera::new(DVec3::new(0.5, 65.6, 0.5), 16.0 / 9.0);
        let origin = Vec3::new(0.0, 64.0, 0.0);
        let view_proj = camera.view_proj_about(origin);
        let forward = camera.forward();
        let mut haze = Haze { ground: 1.0, ..Haze::default() };
        haze.add_plume(plume_base((5, 64, 0)), 1.0);
        let block = haze.uniform(view_proj, origin, camera.eye_from(origin), forward, 16.0 / 9.0, 1.0);
        assert!((block.ground[1] - 0.5).abs() < 0.02, "the horizon of a level look is at {}", block.ground[1]);
        assert_eq!(block.screen[1], 1.0);
        assert_eq!(block.plumes[0], [5.5, 0.0, 0.5, 1.0]);
        // The inverse takes a point on the screen back to where it is.
        let inverse = Mat4::from_cols_array_2d(&block.inverse_view_proj);
        let far = inverse * Vec4::new(0.0, 0.0, 1.0, 1.0);
        let ahead = (far.truncate() / far.w - Vec3::from_slice(&block.eye[..3])).normalize();
        assert!(ahead.dot(forward) > 0.999, "the middle of the screen looks along {ahead}, not {forward}");
    }

    /// **The fire is never bent, only the air over it.** The report: the
    /// haze "сдвигает части модели костра" -- a player looking down at a
    /// fire they were tending saw its stones and its flame wobble, because
    /// the column was a smear on the screen that, seen from above, lay over
    /// the fire itself. Every ray here that meets the fire's own cell, or
    /// the flame standing over it, from above, from the side and from
    /// between, is bent by nothing; a ray through the air two blocks over
    /// it is.
    #[test]
    fn a_ray_that_meets_the_fire_or_its_flame_is_not_bent_and_one_through_the_air_over_it_is() {
        let base = Vec3::new(0.5, 0.0, 0.5);
        // Into the fire: straight down, down at a slant from every side,
        // level into its flame, and at the top of its tallest flame.
        let fire_rays: [(Vec3, Vec3); 6] = [
            (Vec3::new(0.5, 1.62, 0.5), Vec3::new(0.01, -1.0, 0.01)),
            (Vec3::new(0.5, 2.0, 2.5), Vec3::new(0.0, -1.0, -1.0)),
            (Vec3::new(2.5, 2.0, 0.5), Vec3::new(-1.0, -0.8, 0.0)),
            (Vec3::new(-1.5, 2.6, -1.5), Vec3::new(1.0, -1.2, 1.0)),
            (Vec3::new(0.5, 0.9, 4.0), Vec3::new(0.0, 0.0, -1.0)),
            (Vec3::new(0.5, 1.45, 4.0), Vec3::new(0.0, 0.0, -1.0)),
        ];
        for (eye, dir) in fire_rays {
            let weight = plume_weight(eye, dir.normalize(), base);
            assert_eq!(weight, 0.0, "a ray from {eye} along {dir} meets the fire and is bent by {weight}");
        }
        // Through the air: level, two and a half blocks over the floor, past
        // the axis.
        let through = plume_weight(Vec3::new(0.5, 2.5, 4.0), Vec3::new(0.0, 0.0, -1.0), base);
        assert!(through > 0.8, "the air over the fire bends a ray through it by only {through}");
        // ...and a ray passing a block to one side is not in the column.
        let beside = plume_weight(Vec3::new(1.5, 2.5, 4.0), Vec3::new(0.0, 0.0, -1.0), base);
        assert_eq!(beside, 0.0, "a ray a block off the fire is bent by {beside}");
    }

    /// The shader bends the same column `plume_weight` here describes: it
    /// is handed the column's numbers in its block and keeps none of its
    /// own, so the column the tests check is the column the player sees.
    #[test]
    fn the_shader_bends_the_same_column_the_rules_here_describe() {
        let wgsl = include_str!("haze.wgsl");
        assert!(!wgsl.contains("const COLUMN"), "haze.wgsl keeps a column of its own");
        for field in ["haze.column.x", "haze.column.y", "haze.column.z"] {
            assert!(wgsl.contains(field), "haze.wgsl does not read {field}");
        }
        let block = Haze::default().uniform(Mat4::IDENTITY, Vec3::ZERO, Vec3::ZERO, Vec3::Z, 1.0, 0.0);
        assert_eq!(block.column, [COLUMN_FOOT, COLUMN_TOP, COLUMN_RADIUS, 0.0]);
    }

    /// **No particle is drawn after the haze clears the depth buffer.** The
    /// glass pass the haze opens starts with a cleared depth, and the
    /// particles used to be drawn into it -- every puff of smoke and every
    /// spark behind a wall or under a roof showed through it ("рисует
    /// частицы, которых не видно"). The pass order is the mechanism, so the
    /// pass order is what is held: the particles' draw comes before the
    /// haze's pass begins, in `Renderer::render`.
    #[test]
    fn the_particles_are_drawn_before_the_haze_breaks_the_pass_and_clears_the_depth() {
        let source = include_str!("renderer.rs");
        let draws: Vec<usize> =
            source.match_indices("pass.draw_indexed(particles_behind_water..particles.index_count").map(|(at, _)| at).collect();
        let haze_pass = source.find("label: Some(\"heat haze and glass pass\")").expect("the haze's pass");
        assert_eq!(draws.len(), 1, "the particles after the water are drawn in {} places", draws.len());
        assert!(draws[0] < haze_pass, "the particles are drawn after the haze clears the depth buffer");
    }

    /// **Never more than a pixel and a half, at 1080 lines**, over the
    /// biggest fire there is, at arm's length: four pixels was "слишком
    /// сильное".
    #[test]
    fn the_hottest_fire_moves_a_picture_no_more_than_a_pixel_and_a_half() {
        let roaring = primitive_shared::campfire::Flame::Roaring.heat();
        let pixels = PLUME_SHIFT * roaring * plume_strength(1.0) * 1080.0;
        assert!(pixels <= 1.6, "a roaring fire bends the picture {pixels} pixels");
        let small = PLUME_SHIFT * primitive_shared::campfire::Flame::Kindling.heat() * 1080.0;
        assert!(small < pixels * 0.5, "a small flame shimmers as much as a roaring one");
    }
}
