//! The sun's shadows, as this game takes and draws them.
//!
//! **The numbers are Bad Engine's** since step 8b-2c
//! (`bad_engine_render::shadow`, re-exported here whole): where the picture
//! stands and how it steps with the sun, when it is retaken and in which
//! patches, the spare taken ahead, the near picture, the casters' culling,
//! the settings rows. What is here is what that module cannot hold yet:
//!
//! * **The pictures** ([`ShadowMap`], [`Target`], the spares' textures) and
//!   their caster pipelines, every one of which is an entry point of this
//!   game's `shader.wgsl`; they move with the shader (plan step 8b-2d).
//! * **The switches**, read here and handed to the engine as values:
//!   [`hollow_rock`], and the old signatures of [`leaf_shadow_uniform`],
//!   [`spare_wanted`] and [`near_spare_wanted`], which fill in
//!   `opt::smooth_leaf_shadow`, `opt::sun_spare` and `opt::near_spare` so
//!   every caller calls what it called.
//! * **The tests**, which hold the engine's arithmetic to this game's sun,
//!   settings rows, meshes and pictures (`shadow_tests.rs`).

pub use bad_engine_render::shadow::*;

use glam::Vec3;
// The tests' own: what they read through `super::*` that the engine's
// module imports privately.
#[cfg(test)]
use glam::DVec3;

/// What the sun's pictures and their spares -- main and near -- are made
/// for: drawn into and read. **And copied out, in tests only**, so that a
/// spare taken in strips can be held texel for texel against the picture
/// taken whole (`the_next_step_taken_in_strips_is_the_picture_taken_whole`,
/// `the_next_step_s_near_picture_taken_in_strips_is_the_one_taken_whole`); the
/// game's texture carries no usage it has no use for.
const PICTURE_USAGE: wgpu::TextureUsages = if cfg!(test) {
    wgpu::TextureUsages::RENDER_ATTACHMENT.union(wgpu::TextureUsages::TEXTURE_BINDING).union(wgpu::TextureUsages::COPY_SRC)
} else {
    wgpu::TextureUsages::RENDER_ATTACHMENT.union(wgpu::TextureUsages::TEXTURE_BINDING)
};

/// **The rule `NEAR_SOLID_CASTER_CULL` replaced, for a before from the same
/// binary**: `PRIMITIVE_OPT_HOLLOW_ROCK=1` draws the near picture's solid
/// casters as the main picture's are drawn -- faces turned away from the sun
/// only, picked by direction group -- so the mine's lines are photographed
/// (`what_a_mine_looks_like_in_the_sun`) and what closing the rock costs is
/// read off the `[F3]` line's `shadow` stage, against this build and nothing
/// else. See `opt::hollow_rock`.
pub fn hollow_rock() -> bool {
    crate::engine::opt::hollow_rock()
}

/// What the casters are told about a picture's leaves -- the engine's
/// [`bad_engine_render::shadow::leaf_shadow_uniform`] with this game's
/// switch (`opt::smooth_leaf_shadow`) filled in.
pub fn leaf_shadow_uniform(texel: f32, picture_texels: u32) -> f32 {
    bad_engine_render::shadow::leaf_shadow_uniform(texel, picture_texels, crate::engine::opt::smooth_leaf_shadow())
}

/// Whether a picture of `resolution` texels a side is taken ahead into a
/// spare -- the engine's rule with this game's switch
/// (`PRIMITIVE_OPT_SUN_SPARE=0`) filled in.
pub fn spare_wanted(resolution: u32) -> bool {
    bad_engine_render::shadow::spare_wanted(resolution, crate::engine::opt::sun_spare())
}

/// Whether the near picture of the next step is taken ahead too -- the
/// engine's rule with this game's switches (`PRIMITIVE_OPT_SUN_SPARE=0`,
/// `PRIMITIVE_OPT_NEAR_SPARE=0`) filled in.
pub fn near_spare_wanted(resolution: u32) -> bool {
    bad_engine_render::shadow::near_spare_wanted(resolution, crate::engine::opt::sun_spare(), crate::engine::opt::near_spare())
}

/// [`ShadowMap::patch_clear`]'s shader: one triangle that covers the whole
/// target, at the depth a cleared picture holds (1, nothing in the way).
const PATCH_CLEAR_WGSL: &str = "
@vertex
fn vs_patch_clear(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(index & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 1.0, 1.0);
}
";

/// Everything the shadow pass owns on the GPU. Built when the setting
/// goes on and dropped when it goes off, so a player who never turns it
/// on never pays for the sixteen megabytes of depth texture either.
pub struct ShadowMap {
    pub(crate) fixed_hard: bool,
    /// Kept alive for `view`, which is all anyone draws into.
    _texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub resolution: u32,
    /// The near picture ([`NearCache`]): the same world, from the same sun,
    /// over the few dozen blocks round the player at several times the
    /// density. Its own offsets and sub-draws, because both pictures can be
    /// taken in one frame and a buffer written twice before a submit holds
    /// only the second writing.
    _near_texture: wgpu::Texture,
    pub near_view: wgpu::TextureView,
    pub near_offsets: wgpu::Buffer,
    pub near_indirect: wgpu::Buffer,
    /// Group 2 of the shadowed terrain pipelines: the depth picture and
    /// the comparison sampler it is read through.
    pub bind_group: wgpu::BindGroup,
    /// Solid terrain into the depth picture: back faces only. See the
    /// module note on acne for why that is the whole fix.
    pub solid_caster: wgpu::RenderPipeline,
    /// Solid terrain into the near picture: every face, the lit ones pushed
    /// behind themselves, so that rock is not hollow where the player looks
    /// at it. See [`NEAR_SOLID_CASTER_CULL`].
    pub near_solid_caster: wgpu::RenderPipeline,
    /// Leaves and the entities, cut out by their texture's alpha and
    /// drawn from both sides -- see [`LEAF_CASTER_CULL`] for why a canopy
    /// needs both.
    pub cutout_caster: wgpu::RenderPipeline,
    /// The same, **without the cut-out**: a leaf fills its cell. What the
    /// Hard step draws its crowns with; see [`leaf_caster_is_cut_out`].
    pub whole_leaf_caster: wgpu::RenderPipeline,
    /// The cut-out again, drawn from both sides: the animals and the
    /// falling blocks. See [`ENTITY_CASTER_CULL`].
    pub entity_caster: wgpu::RenderPipeline,
    /// The players -- everybody else's figure and the player's own, whole --
    /// in their own vertex format, from both sides like the animals. See
    /// `vs_shadow_actor`.
    pub actor_caster: wgpu::RenderPipeline,
    /// Grass, flowers, ferns and crops, when [`PlantShadows::All`] asks: see
    /// `vs_shadow_plant` for why not the leaves' pipeline.
    pub plant_caster: wgpu::RenderPipeline,
    /// **A part of a picture put back to nothing** before it is taken again
    /// alone (`Plan::patches`): one triangle over the whole picture at the
    /// clear's own depth, written whatever was there, inside the scissor.
    /// A render pass can only clear all of its target, and the point of a
    /// part is not to.
    pub patch_clear: wgpu::RenderPipeline,
    /// The terrain's own two pipelines, reading the shadow.
    pub solid: wgpu::RenderPipeline,
    pub cutout: wgpu::RenderPipeline,
    /// `cutout` over the depth `renderer::CutoutPrepass::depth` laid down:
    /// `LessEqual`, no depth write. See `opt::cutout_prepass`.
    pub cutout_shade: wgpu::RenderPipeline,
    /// The prints in the ground on a shadowed frame (`fs_track_shadowed`):
    /// their relief is the sun's, and goes where the sun does.
    pub track: wgpu::RenderPipeline,
    /// Where each caster chunk is, one entry per draw -- the shadow
    /// pass's own copy of `chunk_offsets`, because it draws a different
    /// set of chunks from the camera's in a different order.
    pub offsets: wgpu::Buffer,
    /// The shadow pass's sub-draws, for the same reason.
    pub indirect: wgpu::Buffer,
    /// Which cells round the player stop a fire's light, and the fires
    /// nearest the eye: group 2's other two bindings. See
    /// `engine::lamp_shadow`.
    pub lamp_cells: wgpu::Texture,
    pub lamp_heights: wgpu::Texture,
    pub lamp_buffer: wgpu::Buffer,
    /// The texture the sun's next step is taken into, where the picture is
    /// big enough for that to pay ([`spare_wanted`]); `None` elsewhere, and
    /// then the step is the whole picture on one frame, as it always was.
    pub spare: Option<SparePicture>,
}

/// The second sun picture: see `ShadowCache`, "The next step, taken ahead".
pub struct SparePicture {
    /// Kept alive for `view`.
    _texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    /// Group 2 with this texture for the sun's picture, for the frame it
    /// becomes the picture ([`ShadowMap::swap_spare`]).
    bind_group: wgpu::BindGroup,
    /// Where each caster chunk of a strip is: `ShadowMap::offsets` for the
    /// spare.
    pub offsets: wgpu::Buffer,
    /// The next step's near picture, where it is taken ahead too
    /// ([`near_spare_wanted`]).
    pub near: Option<NearSparePicture>,
}

/// The second near picture: see `ShadowCache`, "The near picture, taken
/// ahead".
///
/// **Four bind groups between the two spares, not two.** Group 2 holds the
/// main picture *and* the near one, and either pair can change places
/// alone, so every pairing is made once: the map's own group is (picture,
/// near), the spare's (spare, near), and here (picture, near spare) and
/// (spare, near spare). A swap is then handles changing places, as it was
/// with one spare; a bind group made on the swap frame was the other way,
/// and is a driver allocation on the one frame this exists to keep cheap.
pub struct NearSparePicture {
    /// Kept alive for `view`.
    _texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    /// Its strips' caster offsets, because they are drawn in the frame the
    /// near picture's own patches and the main spare's strips are.
    pub offsets: wgpu::Buffer,
    /// Group 2 with the sun's picture and this near one.
    with_picture: wgpu::BindGroup,
    /// ...and with the main spare and this near one.
    with_spare: wgpu::BindGroup,
}

/// Which of the map's pictures a pass draws into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// The sun's picture the receivers read.
    Main,
    /// The near picture ([`NearCache`]).
    Near,
    /// The next step's, taken ahead ([`ShadowMap::spare`]).
    Spare,
    /// The next step's near picture, taken ahead ([`SparePicture::near`]).
    NearSpare,
}

impl Target {
    /// Whether it is a near picture, drawn with the near casters and at the
    /// near picture's size.
    pub fn is_near(self) -> bool {
        matches!(self, Self::Near | Self::NearSpare)
    }
}

/// On Hard the GPU need not compile the soft filter into each receiver.
/// Keep the dynamic path for Soft and for tools that compare both modes
/// with one map: specialising Soft measured no win.
pub(crate) fn receiver_source(text: std::borrow::Cow<'_, str>, fixed_hard: bool) -> std::borrow::Cow<'_, str> {
    if fixed_hard {
        text.replace("globals.shadow_bias.w > 0.5", "true").replace("globals.shadow_bias.w < 0.5", "false").into()
    } else {
        text
    }
}

impl ShadowMap {
    /// Builds the texture and the four pipelines.
    ///
    /// The terrain shader is compiled again here rather than handed in.
    /// This runs once, when the setting is switched on, and a module
    /// passed from `GraphicsState::new` would have to be kept alive on
    /// the struct for the whole session for the sake of a switch most
    /// players never touch.
    ///
    /// **Compiled for the lighting step**, like the terrain's own
    /// pipelines: the shadowed receivers shade with the same `shade_lit`,
    /// and a shadow drawn with Simple's colours on a Balanced frame would
    /// be the one patch of ground lit by a different sun. The step also
    /// decides the filter -- High takes a second ring of taps (see
    /// `sunlit_share`) -- so the map is rebuilt when the step changes.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        globals_layout: &wgpu::BindGroupLayout,
        texture_layout: &wgpu::BindGroupLayout,
        colour_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        sample_count: u32,
        resolution: u32,
        offsets_bytes: u64,
        indirect_bytes: u64,
        lighting: crate::engine::lighting::Quality,
        atlas: crate::engine::texture::AtlasSplit,
        fixed_hard: bool,
    ) -> Self {
        use crate::engine::mesh::Vertex;

        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow map"),
            size: wgpu::Extent3d {
                width: resolution,
                height: resolution,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: PICTURE_USAGE,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let near_resolution = near_resolution(resolution);
        let near_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("near shadow map"),
            size: wgpu::Extent3d { width: near_resolution, height: near_resolution, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: PICTURE_USAGE,
            view_formats: &[],
        });
        let near_view = near_texture.create_view(&wgpu::TextureViewDescriptor::default());
        // **Linear, with a comparison**: the hardware compares the four
        // texels around the point and blends the four answers, which is
        // a 2x2 filtered lookup for the price of one call. Clamped, so a
        // lookup just off the map reads its edge rather than the far side
        // of it.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        // The fires' half (`engine::lamp_shadow`): which cells round the
        // player stop light, and where the nearest fires are. In the same
        // group as the sun's map because they are read by the same entry
        // points and made and dropped by the same setting.
        use crate::engine::lamp_shadow;
        let lamp_side = lamp_shadow::SIDE as u32;
        let lamp_cells = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("lamp shadow cells"),
            size: wgpu::Extent3d { width: lamp_side, height: lamp_side, depth_or_array_layers: lamp_side },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            // Read with `textureLoad`, never filtered: a cell stops light or
            // it does not, and a blend of two cells is a wall made of fog.
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let lamp_view = lamp_cells.create_view(&wgpu::TextureViewDescriptor::default());
        let lamp_heights = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("lamp shadow heights"),
            size: wgpu::Extent3d { width: lamp_side, height: lamp_side, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // Two bytes a column: the row over the highest thing in it, and
            // the row over the lowest. See `lamp_shadow::Volume::lows` for
            // the air under a crown the second one keeps the walk out of.
            format: wgpu::TextureFormat::Rg8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let heights_view = lamp_heights.create_view(&wgpu::TextureViewDescriptor::default());
        let lamp_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lamp shadow lamps"),
            size: std::mem::size_of::<lamp_shadow::LampUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow bind group layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // The near picture, read through the same comparison sampler.
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let bind = |view: &wgpu::TextureView, near_view: &wgpu::TextureView| device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow bind group"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&lamp_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: lamp_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&heights_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(near_view),
                },
            ],
        });
        let bind_group = bind(&view, &near_view);
        // The next step's picture (`ShadowCache`, "The next step, taken
        // ahead"): the same texture again, its own bind group so that the
        // swap is two handles changing places, and its own caster offsets
        // because its strips are drawn in the frame the picture's patches
        // are, and a buffer written twice before a submit holds only the
        // second writing.
        let spare = spare_wanted(resolution).then(|| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("shadow map spare"),
                size: wgpu::Extent3d { width: resolution, height: resolution, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: PICTURE_USAGE,
                view_formats: &[],
            });
            let spare_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let bind_group = bind(&spare_view, &near_view);
            let offsets = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("shadow spare caster offsets"),
                size: offsets_bytes,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            // Its near picture (`ShadowCache`, "The near picture, taken
            // ahead"): the near texture again, and every pairing of it.
            let near = near_spare_wanted(resolution).then(|| {
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("near shadow map spare"),
                    size: wgpu::Extent3d { width: near_resolution, height: near_resolution, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: FORMAT,
                    usage: PICTURE_USAGE,
                    view_formats: &[],
                });
                let near_spare_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                let offsets = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("near shadow spare caster offsets"),
                    size: offsets_bytes,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                NearSparePicture {
                    with_picture: bind(&view, &near_spare_view),
                    with_spare: bind(&spare_view, &near_spare_view),
                    _texture: texture,
                    view: near_spare_view,
                    offsets,
                }
            });
            SparePicture { _texture: texture, view: spare_view, bind_group, offsets, near }
        });

        // **An older shader, for a before-and-after from one binary**: the
        // offscreen tools' `SHADOW_MAP_WGSL=<a copy of shader.wgsl>` builds
        // these pipelines from it, so a change to the shadowed entry points is
        // timed against what it replaced with nothing else different -- not
        // the build, not the scene, not the card's temperature an hour later.
        // Test builds only; the game compiles the text beside this file.
        #[cfg(test)]
        let text: std::borrow::Cow<'static, str> = match std::env::var("SHADOW_MAP_WGSL") {
            Ok(path) => std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}")).into(),
            Err(_) => include_str!("shader.wgsl").into(),
        };
        #[cfg(not(test))]
        let text: std::borrow::Cow<'static, str> = include_str!("shader.wgsl").into();
        let text = crate::engine::opt::terrain_interpolation(receiver_source(text, fixed_hard));
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("chunk shader, for the shadow pipelines"),
            // Graded like the ordinary receivers, or a sunny day with shadows on
            // would be the one picture `PRIMITIVE_OPT_GRADE=0` could not reach.
            // And the near picture's lookups, so its before reaches a block
            // model as well as a figure (`opt::near_shadow`).
            source: wgpu::ShaderSource::Wgsl(crate::engine::opt::graded(crate::engine::opt::near_shadow(atlas.specialise(lighting.specialise(&text))))),
        });

        let caster_primitive = |cull_mode: Option<wgpu::Face>| wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode,
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        };
        let caster_depth = wgpu::DepthStencilState {
            format: FORMAT,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        };
        let solid_caster_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow solid caster layout"),
            bind_group_layouts: &[globals_layout],
            push_constant_ranges: &[],
        });
        let solid_caster_culling = |label: &str, cull_mode: Option<wgpu::Face>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&solid_caster_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: "vs_shadow",
                    buffers: &[Vertex::layout(), Vertex::instance_layout()],
                },
                // Depth and nothing else: no fragment stage at all, so the
                // driver has nothing to run per texel.
                fragment: None,
                primitive: caster_primitive(cull_mode),
                depth_stencil: Some(caster_depth.clone()),
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
            })
        };
        let solid_caster = solid_caster_culling("shadow solid caster", SOLID_CASTER_CULL);
        let near_solid_caster = solid_caster_culling(
            "shadow near solid caster",
            if hollow_rock() { SOLID_CASTER_CULL } else { NEAR_SOLID_CASTER_CULL },
        );
        let textured_caster_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("shadow cutout caster layout"),
                bind_group_layouts: &[globals_layout, texture_layout],
                push_constant_ranges: &[],
            });
        let cutout_caster = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow cutout caster"),
            layout: Some(&textured_caster_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_shadow_cutout",
                buffers: &[Vertex::layout(), Vertex::instance_layout()],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_shadow_cutout",
                targets: &[],
            }),
            primitive: caster_primitive(LEAF_CASTER_CULL),
            depth_stencil: Some(caster_depth.clone()),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        // The same vertex work -- a crown still needs the push behind
        // itself -- and no fragment stage at all, so a leaf fills its cell
        // in the picture. See `leaf_caster_is_cut_out`.
        let whole_leaf_caster = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow whole-leaf caster"),
            layout: Some(&textured_caster_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_shadow_cutout",
                buffers: &[Vertex::layout(), Vertex::instance_layout()],
            },
            fragment: None,
            primitive: caster_primitive(LEAF_CASTER_CULL),
            depth_stencil: Some(caster_depth.clone()),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        // In a module of its own, not in `shader.wgsl`: it reads nothing the
        // terrain declares, and the terrain's text is long enough already to
        // have once been longer than a SPIR-V instruction (CLAUDE.md).
        let clear_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shadow patch clear"),
            source: wgpu::ShaderSource::Wgsl(PATCH_CLEAR_WGSL.into()),
        });
        let clear_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow patch clear layout"),
            bind_group_layouts: &[],
            push_constant_ranges: &[],
        });
        let patch_clear = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow patch clear"),
            layout: Some(&clear_layout),
            vertex: wgpu::VertexState { module: &clear_shader, entry_point: "vs_patch_clear", buffers: &[] },
            fragment: None,
            primitive: caster_primitive(None),
            depth_stencil: Some(wgpu::DepthStencilState {
                depth_compare: wgpu::CompareFunction::Always,
                ..caster_depth.clone()
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        // The animals, from both sides: see `ENTITY_CASTER_CULL`.
        let entity_caster = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow entity caster"),
            layout: Some(&textured_caster_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_shadow_cutout",
                buffers: &[Vertex::layout(), Vertex::instance_layout()],
            },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: "fs_shadow_cutout", targets: &[] }),
            primitive: caster_primitive(ENTITY_CASTER_CULL),
            depth_stencil: Some(caster_depth.clone()),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });

        // The players, from both sides for the animals' reason; depth only,
        // since a figure is whole boxes with no holes to cut.
        let actor_caster = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow actor caster"),
            layout: Some(&solid_caster_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_shadow_actor",
                buffers: &[bad_engine_render::vertex::ActorVertex::layout()],
            },
            fragment: None,
            primitive: caster_primitive(ENTITY_CASTER_CULL),
            depth_stencil: Some(caster_depth.clone()),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });

        // The sprites, from both sides -- a tuft's two planes each have one --
        // and through a vertex stage of their own. See `vs_shadow_plant`.
        let plant_caster = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow plant caster"),
            layout: Some(&textured_caster_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_shadow_plant",
                buffers: &[Vertex::layout(), Vertex::instance_layout()],
            },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: "fs_shadow_plant", targets: &[] }),
            primitive: caster_primitive(None),
            depth_stencil: Some(caster_depth),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });

        // The receivers: the game's `chunk_pipeline` and
        // `cutout_pipeline` state for state, with the shadowed entry
        // points and a third bind group. See `GraphicsState::new` for
        // why each of those states is what it is.
        let receiver_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadowed terrain layout"),
            bind_group_layouts: &[globals_layout, texture_layout, &layout],
            push_constant_ranges: &[],
        });
        let receiver = |label: &str, entry: &str, cull_mode: Option<wgpu::Face>, write: bool, compare: wgpu::CompareFunction| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&receiver_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: "vs_main_shadowed",
                    buffers: &[Vertex::layout(), Vertex::instance_layout()],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: entry,
                    targets: &[Some(wgpu::ColorTargetState {
                        format: colour_format,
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
                    format: depth_format,
                    depth_write_enabled: write,
                    depth_compare: compare,
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: sample_count,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                multiview: None,
            })
        };
        let less = wgpu::CompareFunction::Less;
        let solid = receiver("shadowed chunk pipeline", "fs_solid_shadowed", Some(wgpu::Face::Back), true, less);
        let cutout = receiver("shadowed cutout pipeline", "fs_cutout_shadowed", None, true, less);
        let cutout_shade = receiver(
            "shadowed cutout over its depth",
            "fs_cutout_shadowed",
            None,
            false,
            wgpu::CompareFunction::LessEqual,
        );
        // The prints in the ground, reading the map for how much of the sun's
        // beam reaches each one: the same state as the plain one, so the two
        // are one function (`engine::tracks::pipeline`).
        let track = crate::engine::tracks::pipeline(
            device,
            "shadowed track pipeline",
            &receiver_layout,
            &shader,
            "vs_track",
            "fs_track_shadowed",
            colour_format,
            depth_format,
            wgpu::MultisampleState { count: sample_count, mask: !0, alpha_to_coverage_enabled: false },
        );

        let offsets = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow caster offsets"),
            size: offsets_bytes,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let indirect = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow caster sub-draws"),
            size: indirect_bytes,
            usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let near_offsets = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("near shadow caster offsets"),
            size: offsets_bytes,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let near_indirect = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("near shadow caster sub-draws"),
            size: indirect_bytes,
            usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            fixed_hard,
            _texture: texture,
            view,
            resolution,
            _near_texture: near_texture,
            near_view,
            near_offsets,
            near_indirect,
            bind_group,
            solid_caster,
            near_solid_caster,
            cutout_caster,
            whole_leaf_caster,
            patch_clear,
            entity_caster,
            actor_caster,
            plant_caster,
            solid,
            cutout,
            cutout_shade,
            track,
            offsets,
            indirect,
            lamp_cells,
            lamp_heights,
            lamp_buffer,
            spare,
        }
    }

    /// The picture's texture and the spare's, for a test to read back.
    #[cfg(test)]
    pub fn pictures(&self) -> (&wgpu::Texture, Option<&wgpu::Texture>) {
        (&self._texture, self.spare.as_ref().map(|spare| &spare._texture))
    }

    /// **The spare becomes the picture** (`shadow::Plan::swapped`): the two
    /// textures, their views and their bind groups change places, so every
    /// receiver bound after this reads the step taken ahead, and the old
    /// picture is the one the next step is taken into. Nothing is copied.
    pub fn swap_spare(&mut self) {
        if let Some(spare) = &mut self.spare {
            std::mem::swap(&mut self._texture, &mut spare._texture);
            std::mem::swap(&mut self.view, &mut spare.view);
            std::mem::swap(&mut self.bind_group, &mut spare.bind_group);
            // The near spare's two pairings follow the main pictures.
            if let Some(near) = &mut spare.near {
                std::mem::swap(&mut near.with_picture, &mut near.with_spare);
            }
        }
    }

    /// **The near spare becomes the near picture** (`Plan::near_swap`),
    /// after [`swap_spare`](Self::swap_spare) on the same frame: the two
    /// near textures change places, and every bind group that held the old
    /// near picture changes places with its twin holding the new one.
    pub fn swap_near_spare(&mut self) {
        if let Some(spare) = &mut self.spare {
            if let Some(near) = &mut spare.near {
                std::mem::swap(&mut self._near_texture, &mut near._texture);
                std::mem::swap(&mut self.near_view, &mut near.view);
                std::mem::swap(&mut self.bind_group, &mut near.with_picture);
                std::mem::swap(&mut spare.bind_group, &mut near.with_spare);
            }
        }
    }

    /// The near picture's texture and its spare's, for a test to read back.
    #[cfg(test)]
    pub fn near_pictures(&self) -> (&wgpu::Texture, Option<&wgpu::Texture>) {
        (&self._near_texture, self.spare.as_ref().and_then(|spare| spare.near.as_ref()).map(|near| &near._texture))
    }

    /// Puts a volume's cells into the texture the rays walk, and its columns'
    /// heights into the one the sun's walk skips columns by. See
    /// `lamp_shadow::Volume::cells` and `heights` for the order.
    pub fn write_lamp_cells(&self, queue: &wgpu::Queue, cells: &[u8], heights: &[u8], lows: &[u8]) {
        let side = crate::engine::lamp_shadow::SIDE as u32;
        // The two columns' bytes woven together, which is what an Rg8 texture
        // is: built here rather than kept woven, because the walk's own copy
        // on the CPU reads them as two plain grids and a woven pair would put
        // a stride into every one of its tests.
        let woven: Vec<u8> = heights.iter().zip(lows).flat_map(|(&high, &low)| [high, low]).collect();
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &self.lamp_heights,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &woven,
            wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(side * 2), rows_per_image: None },
            wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
        );
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &self.lamp_cells,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            cells,
            wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(side), rows_per_image: Some(side) },
            wgpu::Extent3d { width: side, height: side, depth_or_array_layers: side },
        );
    }

    /// Opens the depth-only pass into one of the map's pictures (`target`)
    /// -- cleared to nothing when it is taken whole, and kept when only
    /// parts of it are (`whole` false), which
    /// [`patch_clear`](Self::patch_clear) clears a part at a time.
    ///
    /// A spare the map does not have is the main picture: never asked for,
    /// since the cache plans no strips without one (`ShadowCache::set_spare`).
    pub fn begin_pass<'a>(
        &'a self,
        encoder: &'a mut wgpu::CommandEncoder,
        timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'a>>,
        target: Target,
        whole: bool,
    ) -> wgpu::RenderPass<'a> {
        let near_spare = self.spare.as_ref().and_then(|spare| spare.near.as_ref());
        let (label, view) = match (target, &self.spare, near_spare) {
            (Target::Near, _, _) => ("near shadow pass", &self.near_view),
            (Target::Spare, Some(spare), _) => ("spare shadow pass", &spare.view),
            (Target::NearSpare, _, Some(near)) => ("near spare shadow pass", &near.view),
            // Never asked for: the cache plans no near strips without one
            // (`ShadowCache::set_near_spare`), and `draw_near_spare` draws
            // nothing without one. A target of the near picture's size, so
            // a scissor laid out for it is never outside the attachment.
            (Target::NearSpare, _, None) => ("near shadow pass", &self.near_view),
            _ => ("shadow pass", &self.view),
        };
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(wgpu::Operations {
                    load: if whole { wgpu::LoadOp::Clear(1.0) } else { wgpu::LoadOp::Load },
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes,
            occlusion_query_set: None,
        })
    }

    /// Where a direction-group test should put its eye so that it keeps
    /// exactly the faces turned away from the sun -- the ones the main
    /// picture draws -- for a chunk whose corner is at `chunk_min` (world).
    ///
    /// `renderer::solid_ranges_facing` decides which groups an eye can
    /// see; an eye far out along the beam sees precisely the faces whose
    /// normal points along it. Ten thousand blocks is far enough that a
    /// beam component of a sixth of a percent already puts the eye past
    /// a chunk's sixteen blocks, and when a component is smaller than
    /// that both groups on its axis are kept, which is the safe answer.
    pub fn group_eye(direction: Vec3, chunk_min: [f32; 3]) -> [f32; 3] {
        let centre = Vec3::from(chunk_min) + Vec3::new(8.0, 0.0, 8.0);
        (centre + direction * 10_000.0).into()
    }
}

#[cfg(test)]
#[path = "shadow_tests.rs"]
mod tests;
