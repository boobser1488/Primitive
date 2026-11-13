//! **What the water mirrors, past one colour** -- the GPU side of
//! `water::Reflections`, the row ОТРАЖЕНИЯ В ВОДЕ: the owner's "отражения
//! должны отражать небо и мир, а не просто цвет".
//!
//! Three pictures, each one step's, and the water's pipeline that reads them
//! (`fs_water` in shader.wgsl):
//!
//! * **The sky** (`Sky` and up): its upper half, taken each frame by the
//!   sky's own shader into a picture `DOME_SIZE` big (`fs_sky_dome`), so the
//!   clouds and the sun the player sees are the ones the lake shows. The
//!   screen's own sky could not be used *alone*: a lake looked down into
//!   mirrors the sky behind and above the camera, which no pixel of the
//!   frame holds. At the Full step the frame's sky is read first wherever
//!   it holds the direction, and the dome is the fallback (`water_frame_sky`
//!   in shader.wgsl): the dome is drawn by the flat deck (`sky_in`) while
//!   the High sky is the marched volume, so its clouds were soft *and* not
//!   the clouds over the lake.
//! * **The screen** (`Screen` and up): the main pass is broken before the
//!   water, and one full-screen triangle copies the world drawn so far, with
//!   each pixel's distance from the eye (`reflection.wgsl`). The water's ray
//!   marches through that; where it leaves the frame it falls back to the sky.
//! * **The mirror** (`Full`): the solid and cut-out world drawn again from
//!   under the water, mirrored in one plane (`plane_for`), at half the size
//!   each way, with the plane as its near clip (`mirror_view_proj`) so
//!   nothing under the water stands in front of what is over it.
//!
//! **Every picture is bound at every step**, a texel of nothing where a step
//! does not take it (`Targets::new`): one layout and one pipeline for the
//! water whatever the row says, so stepping the row rebuilds pictures and
//! never the layout the frame's other pipelines were made against.
//!
//! Rejected, for the mirror:
//!
//! * **A fragment `discard` under the plane** for the clip. A second variant
//!   of every terrain entry point, and the solid one is the one that must
//!   never discard (early depth). The oblique near plane clips the same
//!   triangles before a fragment exists, with the shader untouched.
//! * **A mirror for every water height in view.** One plane a frame: the
//!   water in front of the eye (`plane_for`). A pond up the hill is not on
//!   it and is drawn by the screen's ray instead (`MIRROR_SLACK`).
//! * **Mirrored winding on the GPU.** A mirror turns every triangle over,
//!   which would want pipelines culling the other face; turning the picture
//!   left for right as well turns them back (`mirror_view_proj`), and the
//!   water reads it back turned (`fs_water`), so the terrain's own pipelines
//!   draw it with their own culling.
//!
//! **Bad Engine's since step 8b-2d-ii-b**, moved from a game's
//! `engine/reflection.rs` with `reflection.wgsl` and the row itself
//! (`Reflections`, out of its `water.rs`). The frame's depth format and the
//! mirror's resolution arrive as values (`TargetsFor`, the pipelines'
//! `depth`); what a cell of water is -- its surface height -- is asked of a
//! closure (`plane_for`). The water's colour and murk stay that game's.

use glam::{DVec3, Mat4, Vec3, Vec4};

/// **What a water surface gives back of what is over it**: the row
/// ОТРАЖЕНИЯ В ВОДЕ, and the step `WATER_REFLECT` is compiled into the
/// terrain shader at (a game's `opt::water_reflections`).
///
/// Four steps in one row rather than an on/off row and a quality row
/// beside it, for the reason `lamp_shadow::FireShadows` is one row: "off"
/// is the bottom of the same scale, and a quality row that does nothing
/// while its switch is off is a row a player steps and sees nothing move.
///
/// What each step is -- the owner's four, after "отражения должны отражать
/// небо и мир, а не просто цвет" -- and what it adds over the one below
/// (`engine::reflection` has the passes, and what each was measured at):
///
/// * `Off` (ВЫКЛ) -- one colour by Fresnel: the horizon's, as the water
///   had at its plainest. Arithmetic on the fragment, nothing read.
/// * `Sky` (НЕБО) -- the real sky, clouds, sun and stars, in the mirrored
///   direction: one small picture of the sky's upper half taken each frame
///   by the sky's own shader (`reflection::DOME_SIZE`), one fetch a
///   fragment, and the sun's glitter on it.
/// * `Screen` (ЭКРАН) -- what is on the screen, mirrored: a ray marched
///   through the world as it was drawn before the water, falling back to
///   the sky where it leaves the frame. A break in the main pass and a
///   copy of its colour and depth.
/// * `Full` (ПОЛНОЕ) -- the world drawn again, mirrored in the water's
///   plane, into a picture of its own at half the size; the screen's ray
///   and then the sky wherever the water is not on that plane.
///
/// **A phone is offered the first two only** (`offered`): the two above
/// them break a tile renderer's pass and store and reload every tile of
/// colour and depth -- the cost `heat_haze` is refused there for -- and the
/// last draws the world twice. They would fit its texture units
/// (`a_phone_with_the_gles_minimum_can_bind_every_array` counts them): the
/// reason is the frame, not the binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reflections {
    Off,
    Sky,
    /// **`full` in a file is this step and not the one now called that**:
    /// a file written before there were four steps said `full` for "the
    /// sky with the sun on it", which was the desktop's default, and the
    /// desktop's default is now this. Read as the top step, every desktop
    /// that never touched the row would have started drawing the world
    /// twice on the day it updated.
    #[default]
    #[serde(alias = "full")]
    Screen,
    /// Written `world`, for the reason `Screen` reads `full`.
    #[serde(rename = "world")]
    Full,
}

impl Reflections {
    /// Every step, cheapest first, as the row walks them.
    pub const ALL: [Reflections; 4] = [Reflections::Off, Reflections::Sky, Reflections::Screen, Reflections::Full];

    /// The number the shader's `WATER_REFLECT` is compiled at.
    pub fn level(self) -> u32 {
        match self {
            Reflections::Off => 0,
            Reflections::Sky => 1,
            Reflections::Screen => 2,
            Reflections::Full => 3,
        }
    }

    /// The steps this build offers: all four on a desktop, and on a phone
    /// the two that leave its pass alone. See the type's note.
    pub fn offered() -> &'static [Reflections] {
        Self::offered_on(cfg!(target_os = "android"))
    }

    /// `offered`, for either kind of device, so a desktop test can hold
    /// the phone's answer.
    pub fn offered_on(phone: bool) -> &'static [Reflections] {
        if phone {
            &Self::ALL[..2]
        } else {
            &Self::ALL
        }
    }

    /// The default for either kind of device: the sky on a phone and the
    /// screen on a desktop, the owner's two.
    pub fn default_on(phone: bool) -> Reflections {
        if phone {
            Reflections::Sky
        } else {
            Reflections::Screen
        }
    }

    /// The nearest step at or under this one that a device offers: a phone
    /// handed a desktop's file draws the sky, not a pass it never offered.
    pub fn offered_or_below(self, phone: bool) -> Reflections {
        let offered = Self::offered_on(phone);
        *offered.iter().rev().find(|step| step.level() <= self.level()).unwrap_or(&offered[0])
    }

    /// Walked, not wrapped, for the reason `Setting::Lighting` gives, over
    /// what this build offers.
    pub fn step(self, delta: i32) -> Self {
        self.step_on(delta, cfg!(target_os = "android"))
    }

    /// `step`, for either kind of device.
    pub fn step_on(self, delta: i32, phone: bool) -> Self {
        let offered = Self::offered_on(phone);
        let here = self.offered_or_below(phone);
        let at = offered.iter().position(|step| *step == here).unwrap_or(0) as i32;
        offered[(at + delta).clamp(0, offered.len() as i32 - 1) as usize]
    }

    /// Whether the sky's upper half is taken into a picture each frame.
    pub fn takes_the_sky(self) -> bool {
        self.level() >= Reflections::Sky.level()
    }

    /// Whether the frame breaks its pass before the water and copies the
    /// world drawn so far, which is what the screen's ray reads.
    pub fn reads_the_screen(self) -> bool {
        self.level() >= Reflections::Screen.level()
    }

    /// Whether the world is drawn a second time, mirrored.
    pub fn draws_the_mirror(self) -> bool {
        self == Reflections::Full
    }
}

/// The screen's copy (`reflection.wgsl`): one full-screen triangle that
/// copies the world drawn before the water, with each pixel's distance from
/// the eye. [`copy_source`] fits its depth declaration to the frame's.
pub const REFLECTION_WGSL: &str = include_str!("reflection.wgsl");

/// The sky's picture: `DOME_SIZE` in sky.wgsl, held to it by a test.
pub const DOME_SIZE: (u32, u32) = (512, 128);
/// What the copy writes as the distance of a pixel of sky: further than
/// anything on the screen (`SKY_DISTANCE` in reflection.wgsl, past
/// `SCREEN_SKY` in shader.wgsl).
pub const SKY_DISTANCE: f32 = 60000.0;
/// The mirror's picture against the frame's, each way, at the default
/// resolution ([`MirrorResolution::Half`]): a quarter of the pixels is a
/// quarter of the mirrored world's shading. What the row РАЗРЕШЕНИЕ
/// ОТРАЖЕНИЙ chooses is [`MirrorResolution::shrink`]; this is its default.
pub const MIRROR_SHRINK: u32 = 2;

/// **How sharp the mirrored world is** -- the row РАЗРЕШЕНИЕ ОТРАЖЕНИЙ, the
/// owner's "разрешение отражений в настройку ... максимальное разрешение
/// сделай таким чтобы было без размытий". Only the `Full` step of
/// ОТРАЖЕНИЯ В ВОДЕ draws a mirror, so only it reads this; the sky's picture
/// and the screen's copy are what they were at every resolution.
///
/// * `Quarter` -- a sixteenth of the pixels: a reflection a block wide is
///   one texel smeared over four pixels each way.
/// * `Half` -- the default, and what the mirror always was (`MIRROR_SHRINK`).
/// * `Full` -- one texel a pixel, **and no blur at all**: the water reads
///   the mirror at `clip_position / size` (`fs_water`), which at the
///   frame's own size is the middle of a texel to the last bit, so the
///   linear filter that softened the half picture hands back one texel
///   untouched. The uv carries no ripple, so a calm lake's shore is the
///   shore's own pixels, mirrored.
///
///   **That was not the whole of "без размытий"**, and the owner said so:
///   "включил максимальные по итогу такая же мыльная каша". What most of a
///   lake mirrors is the sky, and the sky came from the dome -- the flat
///   deck's soft clouds, not the volume over the lake (ablated: the dome
///   at four times the texels moved no pixel of a lake from a hill by more
///   than two levels; reading the frame's own sky drew the clouds
///   overhead, edge for edge). And what the mirror read was graded twice,
///   once by its own pipeline and once by the lid, a tenth of the colour
///   taken out of every tree in the water. Both are `fs_water`'s now, at
///   this step only: `water_frame_sky` and `ungrade` in shader.wgsl.
///
/// **Priced on the GTX 1050 Ti** (`what_reflections_look_like` with
/// `DRAW_SCENE_REFLECTION_TIMING=40`, `REFLECT_ONLY=marsh_standing`,
/// 1280x720, MSAA 4x, the mirror's own pass; 2026-11-02, with eight
/// compilers of other branches on the machine): see `MIRROR_COSTS`. The
/// medians wandered 3.6 to 5.7 ms between runs at every resolution, so
/// the numbers kept are the best of forty, three runs each, and the gap
/// between them is the finding: **the pass is geometry, not pixels.** It
/// draws the whole world a second time, and a sixteenth of the pixels
/// (`Quarter`) costs what a quarter does; every pixel (`Full`) is about
/// half a millisecond more. So `Quarter` buys nothing on this card and is
/// there for a tile GPU, where pixels are what a pass pays for.
/// (The lake from a hill was the seat first meant here; looking down at
/// a lake from a rise, its water shows only the sky at every step, so it
/// prices a mirror with nothing in it.)
///
/// Rejected: **a resolution for the sky's picture too.** `DOME_SIZE` is a
/// constant of sky.wgsl's own (`fs_sky_dome` reads its pixel against it),
/// and the dome is 512 by 128 whatever the screen -- at the horizon it is a
/// texel to every 0.7 degree, finer than any ripple shows. Making it a
/// setting is a second module of the sky for nothing a player could see.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MirrorResolution {
    Quarter,
    #[default]
    Half,
    Full,
}

/// What [`MirrorResolution`] costs, measured: (resolution, the mirror's
/// pass in ms) on the GTX 1050 Ti -- see the type's note for the frame.
pub const MIRROR_COSTS: [(MirrorResolution, f32); 3] =
    [(MirrorResolution::Quarter, 2.5), (MirrorResolution::Half, 2.5), (MirrorResolution::Full, 3.0)];

impl MirrorResolution {
    /// Every resolution, coarsest first, as the row walks them.
    pub const ALL: [MirrorResolution; 3] = [MirrorResolution::Quarter, MirrorResolution::Half, MirrorResolution::Full];

    /// How many of the frame's pixels a side of one mirror texel is.
    pub fn shrink(self) -> u32 {
        match self {
            MirrorResolution::Quarter => 4,
            MirrorResolution::Half => MIRROR_SHRINK,
            MirrorResolution::Full => 1,
        }
    }

    /// Walked, not wrapped, as every quality row is (`Setting::Lighting`).
    pub fn step(self, delta: i32) -> Self {
        let at = Self::ALL.iter().position(|r| *r == self).unwrap_or(1) as i32;
        Self::ALL[(at + delta).clamp(0, Self::ALL.len() as i32 - 1) as usize]
    }

    /// The mirror's picture for a frame of `size`: never a zero side, and a
    /// frame an odd number of pixels wide rounds up rather than losing its
    /// last column.
    pub fn picture_size(self, size: (u32, u32)) -> (u32, u32) {
        (size.0.div_ceil(self.shrink()).max(1), size.1.div_ceil(self.shrink()).max(1))
    }
}
/// How far under the water's plane the mirror still draws, in blocks: the
/// bank's foot at the waterline is in the reflection, the bed a block under
/// it is not.
const CLIP_SLACK: f32 = 0.02;
/// What the screen's copy is: a colour and a distance in blocks, which an
/// eight-bit channel cannot hold.
const SCENE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// `WaterProbe` in shader.wgsl, byte for byte.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ProbeUniform {
    /// x: the mirror's plane from the render origin; y: one when a mirror
    /// was drawn this frame; zw: the frame's size in pixels.
    pub plane: [f32; 4],
}

/// The water's group 2: the three pictures, their sampler and the probe,
/// at the numbers past the shadows' (`water_sky` in shader.wgsl).
pub fn layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let picture = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("water reflection layout"),
        entries: &[
            picture(6),
            picture(7),
            picture(8),
            wgpu::BindGroupLayoutEntry {
                binding: 9,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 10,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    })
}

/// **The water's pipeline layout**: the terrain's globals, the atlas as the
/// split lays it out (`texture_layout` must come from
/// `AtlasSplit::layout_entries`, as every pipeline over the atlas does), and
/// the reflection's group.
pub fn water_pipeline_layout(
    device: &wgpu::Device,
    globals_layout: &wgpu::BindGroupLayout,
    texture_layout: &wgpu::BindGroupLayout,
    reflection_layout: &wgpu::BindGroupLayout,
) -> wgpu::PipelineLayout {
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("water pipeline layout"),
        bind_group_layouts: &[globals_layout, texture_layout, reflection_layout],
        push_constant_ranges: &[],
    })
}

/// **The water, drawn**: what the transparent pipeline always was -- blended,
/// writing no depth, culling nothing so a swimmer sees the lid's underside --
/// through `fs_water` and over the water's layout.
pub fn water_pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    multisample: wgpu::MultisampleState,
    depth: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("water pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: "vs_main",
            buffers: &[crate::vertex::terrain_layout(), crate::vertex::terrain_instance_layout()],
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: "fs_water",
            targets: &[Some(wgpu::ColorTargetState {
                format,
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
            format: depth,
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample,
        multiview: None,
    })
}

/// **The sky's picture, taken**: the sky's own module and layout, the
/// vertex stage that covers the target and `fs_sky_dome`.
pub fn dome_pipeline(
    device: &wgpu::Device,
    sky_module: &wgpu::ShaderModule,
    sky_layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sky dome pipeline"),
        layout: Some(sky_layout),
        vertex: wgpu::VertexState { module: sky_module, entry_point: "vs_sky_dome", buffers: &[] },
        fragment: Some(wgpu::FragmentState {
            module: sky_module,
            entry_point: "fs_sky_dome",
            targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    })
}

/// **The mirrored world's two pipelines**, solid and cut-out: the terrain's
/// own entry points over the terrain's own layout -- the atlas split's,
/// handed in -- at one sample, into the mirror's picture.
pub fn mirror_pipelines(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    chunk_layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    depth: wgpu::TextureFormat,
) -> (wgpu::RenderPipeline, wgpu::RenderPipeline) {
    let pipeline = |label, entry_point, cull_mode| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(chunk_layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: "vs_main",
                buffers: &[crate::vertex::terrain_layout(), crate::vertex::terrain_instance_layout()],
            },
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point,
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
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
                format: depth,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        })
    };
    (
        pipeline("mirrored solid pipeline", "fs_solid", Some(wgpu::Face::Back)),
        pipeline("mirrored cutout pipeline", "fs_cutout", None),
    )
}

/// `reflection.wgsl` for a depth buffer of `samples`: the one declaration
/// that differs between a multisampled frame's depth and a plain one.
pub fn copy_source(samples: u32) -> std::borrow::Cow<'static, str> {
    let source = REFLECTION_WGSL;
    if samples > 1 {
        std::borrow::Cow::Owned(source.replacen("var depth: texture_depth_2d;", "var depth: texture_depth_multisampled_2d;", 1))
    } else {
        std::borrow::Cow::Borrowed(source)
    }
}

/// **The pictures one frame size and one step need**, the bind group the
/// water reads them through, and the screen's copy pipeline.
pub struct Targets {
    pub level: Reflections,
    samples: u32,
    dome: wgpu::TextureView,
    /// The world drawn before the water: where a multisampled pass
    /// resolves, or what a plain one draws into (`Targets::world_view`).
    resolved: Option<wgpu::TextureView>,
    scene: Option<wgpu::TextureView>,
    copy: Option<(wgpu::RenderPipeline, wgpu::BindGroup)>,
    mirror: Option<(wgpu::TextureView, wgpu::TextureView)>,
    mirror_globals: wgpu::Buffer,
    pub mirror_globals_bind: wgpu::BindGroup,
    probe: wgpu::Buffer,
    pub bind_group: wgpu::BindGroup,
}

/// What `Targets::new` is built from.
pub struct TargetsFor<'a> {
    pub level: Reflections,
    /// The frame's colour format: the sky's picture, the world resolved
    /// before the water and the mirror are all drawn by pipelines that also
    /// draw the frame.
    pub format: wgpu::TextureFormat,
    pub size: (u32, u32),
    pub samples: u32,
    /// The main pass's depth, made with `TEXTURE_BINDING` when the step
    /// reads the screen (`depth_usage`). Only those steps read it.
    pub depth: Option<&'a wgpu::TextureView>,
    pub globals_layout: &'a wgpu::BindGroupLayout,
    pub layout: &'a wgpu::BindGroupLayout,
    /// The frame's depth format, which the mirror's own depth is made in.
    pub depth_format: wgpu::TextureFormat,
    /// How big the mirror's picture is against the frame (a game's settings
    /// row); read only at the Full step.
    pub mirror: MirrorResolution,
}

/// What the main pass's depth buffer has to be made with at `level`: read
/// by the screen's copy at Screen and above, and nothing else below it --
/// a sampled depth buffer can cost a tile renderer its compression, and the
/// steps that do not read it do not pay for it.
pub fn depth_usage(level: Reflections) -> wgpu::TextureUsages {
    if level.reads_the_screen() {
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING
    } else {
        wgpu::TextureUsages::RENDER_ATTACHMENT
    }
}

fn picture(device: &wgpu::Device, label: &str, (width, height): (u32, u32), format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

impl Targets {
    pub fn new(device: &wgpu::Device, at: TargetsFor<'_>) -> Self {
        use wgpu::util::DeviceExt;
        let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        // A texel of nothing for every picture a step does not take: the
        // layout is the same at every step (see the module note).
        let nothing = || picture(device, "no reflection", (1, 1), at.format, wgpu::TextureUsages::TEXTURE_BINDING);
        let dome = if at.level.takes_the_sky() {
            picture(device, "sky dome", DOME_SIZE, at.format, drawn)
        } else {
            nothing()
        };
        let (resolved, scene, copy) = if at.level.reads_the_screen() {
            let resolved = picture(device, "world before the water", at.size, at.format, drawn);
            let scene = picture(device, "world for the water's ray", at.size, SCENE_FORMAT, drawn);
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("water copy shader"),
                source: wgpu::ShaderSource::Wgsl(copy_source(at.samples)),
            });
            let copy_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("water copy layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: false },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Depth,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: at.samples > 1,
                        },
                        count: None,
                    },
                ],
            });
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("water copy bind group"),
                layout: &copy_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&resolved) },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(at.depth.expect("a step that reads the screen reads its depth")),
                    },
                ],
            });
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("water copy pipeline layout"),
                bind_group_layouts: &[at.globals_layout, &copy_layout],
                push_constant_ranges: &[],
            });
            let scene_target = Some(wgpu::ColorTargetState { format: SCENE_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL });
            let frame_target = Some(wgpu::ColorTargetState { format: at.format, blend: None, write_mask: wgpu::ColorWrites::ALL });
            // One sample: the frame keeps its own samples for the water and
            // only the distance is wanted. Otherwise the world goes back on
            // the frame as it is copied (`fs_copy_back`).
            let (entry_point, targets): (&str, Vec<Option<wgpu::ColorTargetState>>) =
                if at.samples > 1 { ("fs_copy", vec![scene_target]) } else { ("fs_copy_back", vec![frame_target, scene_target]) };
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("water copy pipeline"),
                layout: Some(&layout),
                vertex: wgpu::VertexState { module: &module, entry_point: "vs_copy", buffers: &[] },
                fragment: Some(wgpu::FragmentState { module: &module, entry_point, targets: &targets }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
            });
            (Some(resolved), Some(scene), Some((pipeline, bind)))
        } else {
            (None, None, None)
        };
        let mirror = at.level.draws_the_mirror().then(|| {
            // The row's resolution, as the caller read it when it asked for
            // these pictures: a change of the row is new pictures (a game's
            // `rebuild_reflection`, see `GraphicsState::set_mirror_resolution`).
            let size = at.mirror.picture_size(at.size);
            (
                picture(device, "mirrored world", size, at.format, drawn),
                picture(device, "mirrored world depth", size, at.depth_format, wgpu::TextureUsages::RENDER_ATTACHMENT),
            )
        });
        // The mirror's own copy of the frame's globals: the same block with
        // the eye under the water and the mirrored matrix (`mirror_view_proj`).
        let mirror_globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mirrored globals"),
            size: globals_size(),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mirror_globals_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mirrored globals bind group"),
            layout: at.globals_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: mirror_globals.as_entire_binding() }],
        });
        let probe = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("water probe"),
            contents: bytemuck::bytes_of(&ProbeUniform { plane: [0.0, 0.0, at.size.0 as f32, at.size.1 as f32] }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("water reflection sampler"),
            // Round the compass, the sky's picture wraps; nothing else does.
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let (empty_scene, empty_mirror) = (nothing(), nothing());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water reflection bind group"),
            layout: at.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&dome) },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::TextureView(scene.as_ref().unwrap_or(&empty_scene)),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::TextureView(mirror.as_ref().map_or(&empty_mirror, |(view, _)| view)),
                },
                wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::Sampler(&sampler) },
                wgpu::BindGroupEntry { binding: 10, resource: probe.as_entire_binding() },
            ],
        });
        Targets {
            level: at.level,
            samples: at.samples,
            dome,
            resolved,
            scene,
            copy,
            mirror,
            mirror_globals,
            mirror_globals_bind,
            probe,
            bind_group,
        }
    }

    /// Where the main pass draws the world before the water when the step
    /// reads the screen: its resolve target on a multisampled frame, its
    /// target on a plain one. `None` when the pass is not broken.
    pub fn world_before_the_water(&self) -> Option<&wgpu::TextureView> {
        self.resolved.as_ref()
    }

    /// Whether this frame's main pass is broken before the water.
    pub fn breaks_the_pass(&self) -> bool {
        self.copy.is_some()
    }

    /// Whether there is a mirror to draw into.
    pub fn has_mirror(&self) -> bool {
        self.mirror.is_some()
    }

    /// Hands over the plane the mirror was drawn in this frame, or that none
    /// was, and the mirrored globals.
    pub fn write(&self, queue: &wgpu::Queue, plane: Option<f32>, size: (u32, u32), mirror_globals: Option<&[u8]>) {
        let drawn = plane.is_some() && self.mirror.is_some();
        let probe = ProbeUniform { plane: [plane.unwrap_or(0.0), if drawn { 1.0 } else { 0.0 }, size.0 as f32, size.1 as f32] };
        queue.write_buffer(&self.probe, 0, bytemuck::bytes_of(&probe));
        if let (true, Some(bytes)) = (drawn, mirror_globals) {
            queue.write_buffer(&self.mirror_globals, 0, bytes);
        }
    }

    /// **The sky's picture for this frame**, before anything reads it. Its
    /// own small pass: no depth, every texel written.
    pub fn take_sky(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        globals: &wgpu::BindGroup,
        clouds: &wgpu::BindGroup,
    ) {
        if !self.level.takes_the_sky() {
            return;
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sky dome pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.dome,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, globals, &[]);
        pass.set_bind_group(1, clouds, &[]);
        pass.draw(0..3, 0..1);
    }

    /// **The world before the water, copied with its distances**, between
    /// the two halves of the main pass. On a frame of one sample it puts the
    /// world back on `frame` as it goes, since the first half drew it into
    /// `world_before_the_water` instead.
    pub fn copy_scene(&self, encoder: &mut wgpu::CommandEncoder, globals: &wgpu::BindGroup, frame: &wgpu::TextureView) {
        let (Some((pipeline, bind)), Some(scene)) = (&self.copy, &self.scene) else {
            return;
        };
        let attach = |view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
            })
        };
        let attachments = if self.samples > 1 { vec![attach(scene)] } else { vec![attach(frame), attach(scene)] };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("water copy pass"),
            color_attachments: &attachments,
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, globals, &[]);
        pass.set_bind_group(1, bind, &[]);
        pass.draw(0..3, 0..1);
    }

    /// **The mirror's pass**, cleared to nothing -- what it does not cover
    /// is open sky to the water -- for the caller to draw the world into
    /// with the mirrored globals (`mirror_globals_bind`). `None` below Full.
    pub fn mirror_pass<'a>(&'a self, encoder: &'a mut wgpu::CommandEncoder) -> Option<wgpu::RenderPass<'a>> {
        let (view, depth) = self.mirror.as_ref()?;
        Some(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("mirrored world pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        }))
    }
}

/// The size of the terrain's globals block, which the mirror's buffer holds
/// a whole copy of.
fn globals_size() -> u64 {
    std::mem::size_of::<crate::globals::Globals>() as u64
}

/// **The world seen in the water's plane at `plane` (from the render
/// origin)**: the camera's own picture of the world mirrored in it, turned
/// left for right, with the plane for its near clip -- and the eye it is
/// seen from, under the water.
///
/// The near clip is Lengyel's oblique frustum: the projection's depth row
/// replaced so that depth nought is the water's plane itself, which clips
/// everything under it before a fragment is made. Turning the picture left
/// for right after the projection keeps every triangle's winding as the
/// terrain's pipelines cull it (the mirror alone turns them over); the water
/// reads the picture back turned (`fs_water`).
pub fn mirror_view_proj(
    view: Mat4,
    fov_y: f32,
    aspect: f32,
    near: f32,
    far: f32,
    eye: Vec3,
    plane: f32,
) -> (Mat4, Vec3) {
    let mirror = Mat4::from_cols(
        Vec4::new(1.0, 0.0, 0.0, 0.0),
        Vec4::new(0.0, -1.0, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 1.0, 0.0),
        Vec4::new(0.0, 2.0 * plane, 0.0, 1.0),
    );
    let mirrored_view = view * mirror;
    let projection = Mat4::perspective_rh(fov_y, aspect, near, far);
    // The plane, kept side up, in the mirrored camera's own space.
    let keep = Vec4::new(0.0, 1.0, 0.0, -(plane - CLIP_SLACK));
    let clip = mirrored_view.inverse().transpose() * keep;
    let corner = projection.inverse() * Vec4::new(clip.x.signum(), clip.y.signum(), 1.0, 1.0);
    let row = clip * (1.0 / clip.dot(corner));
    let mut columns = projection.to_cols_array_2d();
    for (column, value) in columns.iter_mut().zip(row.to_array()) {
        column[2] = value;
    }
    let oblique = Mat4::from_cols_array_2d(&columns);
    let turned = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    (turned * oblique * mirrored_view, Vec3::new(eye.x, 2.0 * plane - eye.y, eye.z))
}

/// **Which water the Full step mirrors this frame**: the top of the first
/// open water along the look, and failing that the first under the eye,
/// and failing that the nearest round it a little below level -- as a
/// height in the world, the lid's own (a game's `fluid::surface_height`,
/// which `water` answers).
///
/// One plane a frame, the water the player is looking at; every other lid
/// in view falls back to the screen's ray (`MIRROR_SLACK` in shader.wgsl).
/// `None` where there is no open water in reach, and then nothing is
/// mirrored and the pass is not drawn.
pub fn plane_for(water: impl Fn(i32, i32, i32) -> Option<f32>, eye: DVec3, look: Vec3) -> Option<f64> {
    // `water(x, y, z)`: the height of the water's surface in that cell, as a
    // share of the cell, or `None` where the cell holds no water -- a game's
    // blocks and fluid levels, asked once a cell.
    let wet = |x: i32, y: i32, z: i32| water(x, y, z).is_some();
    // The top of a lid in this cell, if it is one.
    let lid = |x: i32, y: i32, z: i32| -> Option<f64> {
        let surface = water(x, y, z)?;
        if wet(x, y + 1, z) {
            return None;
        }
        Some(f64::from(y) + f64::from(surface))
    };
    let walk = |toward: Vec3, reach: f64| -> Option<f64> {
        let toward = toward.normalize_or_zero().as_dvec3();
        let mut travelled = 0.0;
        while travelled < reach {
            let at = eye + toward * travelled;
            let (x, y, z) = (at.x.floor() as i32, at.y.floor() as i32, at.z.floor() as i32);
            if wet(x, y, z) {
                // The ray is in water: its lid is up the column from here.
                let mut top = y;
                while top < y + 64 && wet(x, top + 1, z) {
                    top += 1;
                }
                return lid(x, top, z);
            }
            travelled += 0.5;
        }
        None
    };
    if look.y < 0.05 {
        if let Some(found) = walk(look, 96.0) {
            return Some(found);
        }
    }
    if let Some(found) = walk(Vec3::NEG_Y, 48.0) {
        return Some(found);
    }
    (0..8)
        .filter_map(|bearing| {
            let around = bearing as f32 * std::f32::consts::FRAC_PI_4;
            walk(Vec3::new(around.cos(), -0.25, around.sin()), 64.0)
        })
        .min_by(|a, b| (a - eye.y).abs().total_cmp(&(b - eye.y).abs()))
}

