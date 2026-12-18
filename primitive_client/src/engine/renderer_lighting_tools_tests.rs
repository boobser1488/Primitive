use super::*;
use crate::engine::lighting::Quality;
use crate::engine::mesh::Vertex;
use crate::engine::shadow::{LightView, ShadowMap};
use crate::logic::chunk_manager::ChunkManager;
use primitive_shared::types::{block_kind, blocks_the_sky, BLOCK_AIR, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z};
use primitive_shared::worldgen::{Biome, WorldGen};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Chunks along a side of every scene. Seventeen, so that the render
/// distance below is loaded in every direction from the middle and
/// what the far hills fade into is the fog, not the end of the data.
const SPAN: i32 = 17;

/// Eight chunks: the fog is finished 122 blocks out, inside the 136 the
/// scene reaches. The game's default is six; eight shows a sunset
/// across enough country to judge the distance by.
const RENDER_DISTANCE: i32 = 8;

/// A piece of world on the GPU and the cameras that look at it.
struct Scene {
    name: &'static str,
    arena: crate::engine::arena::Arena,
    meshes: HashMap<ChunkPos, GpuMesh>,
    /// The world position of the scene's first corner, which is also
    /// the render origin every frame is drawn around.
    origin: Vec3,
    /// Scene-relative eye and target: looking west, where the sun
    /// sets, and east, where it rises.
    west: (Vec3, Vec3),
    east: (Vec3, Vec3),
    /// How far under ground the eye is, settled, as the game's own
    /// `fog::Underground` measures it.
    underground: f32,
    /// The blocks the meshes were built from, kept so a shadowed frame can
    /// take the volume the Hard step walks round its own eye, as the game
    /// does (`lamp_shadow::gather`). `None` for a scene that hands
    /// the rig a volume of its own through `Knobs::lamps`.
    ///
    /// **Kept because the tools lied without it**: a frame with no volume
    /// has nothing for the sun to walk and reads the map, so the first
    /// pictures of the Hard step's sun were pictures of the old shadows,
    /// to the third decimal of every edge measured.
    chunks: Option<ChunkManager>,
}

/// Where the most of `wanted` is near spawn, flattest (or, for the
/// hills, roughest) first.
fn most(generator: &WorldGen, wanted: &[Biome], flat: bool) -> Option<(i32, i32)> {
    // **Wider and wider squares round spawn.** The biomes grew to the
    // size of real ones ("как на Земле, сотни км"), and a square three
    // kilometres across can now hold a single biome: every tool that
    // asked for a savanna or a forest found none and drew nothing, or
    // panicked. The first square that holds any of `wanted` answers, at
    // its own spacing, so a biome near spawn is still the one drawn.
    [(3_000, 96), (30_000, 960), (300_000, 9_600)]
        .into_iter()
        .find_map(|(reach, step)| most_within(generator, wanted, flat, reach, step))
}

/// `most` inside one square: `reach` blocks either way of spawn,
/// sampled every `step`.
fn most_within(generator: &WorldGen, wanted: &[Biome], flat: bool, reach: i32, step: usize) -> Option<(i32, i32)> {
    let is = |x: i32, z: i32| wanted.contains(&generator.biome_at(x, z));
    let mut best: Option<((usize, i32), (i32, i32))> = None;
    for gz in (-reach..reach).step_by(step) {
        for gx in (-reach..reach).step_by(step) {
            if !is(gx, gz) {
                continue;
            }
            let (mut count, mut low, mut high) = (0usize, i32::MAX, i32::MIN);
            for dz in (-96..=96).step_by(32) {
                for dx in (-96..=96).step_by(32) {
                    count += usize::from(is(gx + dx, gz + dz));
                    let h = generator.height_at(gx + dx, gz + dz);
                    (low, high) = (low.min(h), high.max(h));
                }
            }
            let relief = high - low;
            let key = (count, if flat { -relief } else { relief });
            if best.is_none_or(|(held, _)| key > held) {
                best = Some((key, (gx, gz)));
            }
        }
    }
    best.map(|(_, at)| at)
}

/// Whether a world cell is open air.
fn air(chunks: &ChunkManager, x: i32, y: i32, z: i32) -> bool {
    (0..CHUNK_SIZE_Y as i32).contains(&y)
        && chunks.column(x, z).is_some_and(|column| block_kind(column.block(y)) == BLOCK_AIR)
}

/// Whether anything opaque stands over a world cell -- the rule the
/// game's own under-ground fog asks.
fn roofed(chunks: &ChunkManager, x: i32, y: i32, z: i32) -> bool {
    chunks
        .column(x, z)
        .is_some_and(|column| ((y + 1)..CHUNK_SIZE_Y as i32).any(|above| blocks_the_sky(column.block(above))))
}

/// A camera two or more blocks inside a cave, looking out of its
/// mouth: a straight tunnel of air at least two high, rock over the
/// first cells, open sky over the sixth. West-facing mouths first, so
/// the sunset is in front of the camera if it is going to leak in.
fn find_mouth(chunks: &ChunkManager, corner: (i32, i32), size: i32) -> Option<(Vec3, Vec3)> {
    let mut any = None;
    for sz in 40..size - 40 {
        for sx in 40..size - 40 {
            let (x, z) = (corner.0 + sx, corner.1 + sz);
            for y in (primitive_shared::worldgen::SEA_LEVEL + 1)..(CHUNK_SIZE_Y as i32 - 4) {
                if !(air(chunks, x, y, z) && air(chunks, x, y + 1, z)) || air(chunks, x, y - 1, z) {
                    continue;
                }
                if !roofed(chunks, x, y + 1, z) {
                    continue;
                }
                for (dx, dz) in [(-1, 0), (0, 1), (0, -1), (1, 0)] {
                    let tunnel = (1..=6).all(|k| air(chunks, x + dx * k, y, z + dz * k) && air(chunks, x + dx * k, y + 1, z + dz * k));
                    let inside = (1..=2).all(|k| roofed(chunks, x + dx * k, y + 1, z + dz * k));
                    if tunnel && inside && !roofed(chunks, x + dx * 6, y + 1, z + dz * 6) {
                        let eye = Vec3::new(sx as f32 + 0.5, y as f32 + 1.62, sz as f32 + 0.5);
                        let at = eye + Vec3::new(dx as f32 * 20.0, 0.5, dz as f32 * 20.0);
                        if dx == -1 {
                            return Some((eye, at));
                        }
                        any = any.or(Some((eye, at)));
                    }
                }
            }
        }
    }
    any
}

fn build(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    generator: &WorldGen,
    name: &'static str,
    at: (i32, i32),
) -> Option<Scene> {
    let first = (
        at.0.div_euclid(CHUNK_SIZE_X as i32) - SPAN / 2,
        at.1.div_euclid(CHUNK_SIZE_Z as i32) - SPAN / 2,
    );
    let corner = (first.0 * CHUNK_SIZE_X as i32, first.1 * CHUNK_SIZE_Z as i32);
    let size = SPAN * CHUNK_SIZE_X as i32;
    let mut chunks = ChunkManager::new(128);
    for dz in 0..SPAN {
        for dx in 0..SPAN {
            chunks.insert(generator.generate_chunk(ChunkPos::new(first.0 + dx, first.1 + dz)));
        }
    }
    let origin = Vec3::new(corner.0 as f32, 0.0, corner.1 as f32);

    let (west, east, underground) = if name == "cave" {
        let Some(mouth) = find_mouth(&chunks, corner, size) else {
            println!("no cave mouth in the hills at {at:?}; skipping the cave");
            return None;
        };
        let mut under = crate::engine::fog::Underground::default();
        let mut settled = 0.0;
        for _ in 0..360 {
            settled = under.advance(&chunks, mouth.0 + origin, 1.0 / 60.0);
        }
        (mouth, mouth, settled)
    } else {
        let middle = (corner.0 + size / 2, corner.1 + size / 2);
        let mut ground = i32::MIN;
        for dz in -3..=3 {
            for dx in -3..=3 {
                ground = ground.max(generator.height_at(middle.0 + dx, middle.1 + dz));
            }
        }
        let up = match name {
            "forest" => 17.0,
            "snow" => 10.0,
            _ => 7.0,
        };
        let (west, east) = (Vec3::new(-60.0, -7.0, 12.0), Vec3::new(60.0, -7.0, -12.0));
        // **Clear of the trees in both directions.** The first run put
        // the savanna's eye inside an acacia's crown, and the pictures
        // looking east were of leaves. Twenty blocks of open air along
        // each ray, raising the eye three blocks at a time until there
        // is -- above the top of the world counts as open.
        let open = |eye: Vec3, toward: Vec3| {
            let step = toward.normalize() * 0.5;
            (0..=40).all(|i| {
                let p = eye + origin + step * i as f32;
                p.y >= CHUNK_SIZE_Y as f32 || air(&chunks, p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32)
            })
        };
        let mut eye = Vec3::new(size as f32 / 2.0 + 0.5, ground as f32 + up, size as f32 / 2.0 + 0.5);
        // Over open water the ground is the sea bed: stand the eye over
        // the surface instead, as a player in a boat would.
        if name == "sea" {
            eye.y = eye.y.max(primitive_shared::worldgen::SEA_LEVEL as f32 + 6.0);
        }
        for _ in 0..8 {
            if open(eye, west) && open(eye, east) {
                break;
            }
            eye.y += 3.0;
        }
        ((eye, eye + west), (eye, eye + east), 0.0)
    };

    let positions: Vec<ChunkPos> =
        (0..SPAN).flat_map(|dz| (0..SPAN).map(move |dx| ChunkPos::new(first.0 + dx, first.1 + dz))).collect();
    let (arena, meshes) = upload_scene(device, queue, textures, generator, &chunks, &positions);
    println!("{name} at {at:?}: {} chunks, eye {:?}, under ground {underground:.2}", meshes.len(), west.0);
    Some(Scene { name, arena, meshes, origin, west, east, underground, chunks: Some(chunks) })
}

/// Lights, meshes and uploads chunks already standing in `chunks`: the
/// half of `build` that does not care where the blocks came from, so a
/// scene built by hand is drawn from exactly the meshes a generated one
/// is.
fn upload_scene(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    generator: &WorldGen,
    chunks: &ChunkManager,
    positions: &[ChunkPos],
) -> (crate::engine::arena::Arena, HashMap<ChunkPos, GpuMesh>) {
    use primitive_shared::lighting::LightMap;
    let mut light = LightMap::new();
    for &pos in positions {
        light.load_chunk(chunks, pos);
    }
    let mut arena = crate::engine::arena::Arena::new(device, std::mem::size_of::<Vertex>() as u64);
    let mut meshes = HashMap::new();
    for &pos in positions {
        let mut cache = crate::engine::mesh::Neighbourhood::default();
        cache.fill(pos, chunks, &light);
        let mut buffers = crate::engine::mesh::MeshBuffers::default();
        crate::engine::mesh::build_mesh(pos, &cache, &textures.face_layers(), generator, &mut buffers);
        if buffers.indices.is_empty() {
            continue;
        }
        // `GraphicsState::set_chunk_mesh`, field for field.
        let (vertex_block, index_block) =
            arena.upload_terrain(device, queue, &buffers.vertices, &buffers.indices).expect("the scene fits the arena");
        let count = buffers.indices.len() as u32;
        meshes.insert(
            pos,
            GpuMesh {
                vertex_block,
                index_block,
                num_indices: count,
                solid_indices: buffers.solid_index_count.min(count),
                leaf_end: buffers.leaf_end.min(count),
                twig_from: buffers.twig_from.min(count),
                sprite_end: buffers.sprite_end.min(count),
                leaves_solid: buffers.leaves_solid,
                shines: buffers.shines,
                solid_groups: buffers.solid_groups.map(|end| end.min(count)),
                up_faces_from: buffers.up_faces_from,
                down_faces_to: buffers.down_faces_to,
                top: buffers.top,
            },
        );
    }
    (arena, meshes)
}

/// What one frame is drawn with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    /// The shaders from before, read from `LIGHTING_BEFORE_DIR` and
    /// compiled for the step `before_step` names.
    Before(Quality),
    /// This build at a step, with the shadows off or on.
    Step(Quality, bool),
    /// Balanced with one of its additions taken back out: an index
    /// into `ABLATIONS`. See `what_the_lighting_costs`.
    Without(usize),
}

/// Balanced with one addition removed, to find where its cost is:
/// `(name, file, from, to)`, `file` 0 for the terrain shader and 1 for
/// the sky. Each replacement is asserted to find its text, so a shader
/// edit that moves one fails the tool rather than timing Balanced
/// twice under two names.
const ABLATIONS: [(&str, usize, &str, &str); 9] = [
    ("without-shoulder", 0, "color = shoulder(color);", "color = color;"),
    ("without-fog-glow", 0, "if (LIGHTING >= 1u && t > 0.0) {", "if (false && t > 0.0) {"),
    ("without-split", 0, "if (LIGHTING >= 1u) {\n        let skylit", "if (false) {\n        let skylit"),
    ("without-sky-glow", 1, "const LIGHTING: u32 = 1u;", "const LIGHTING: u32 = 0u;"),
    // Every terrain addition out at once, the sky and the CPU's
    // colours kept: what is left of the gap is not the terrain's.
    ("terrain-at-simple", 0, "const LIGHTING: u32 = 1u;", "const LIGHTING: u32 = 0u;"),
    // The blocks' own shade taken out, which is the control
    // `what_a_jump_does_to_a_distant_plane` reads the boiling of a far
    // plain against. See `MOTTLE_ABLATION`.
    ("without-mottle", 0, "const BLOCK_VARIATION: f32 = 0.055;", "const BLOCK_VARIATION: f32 = 0.0;"),
    // The ground's own variation compiled out, as the setting does it
    // (`engine::opt::ground_variation`): what the lush and dry patches,
    // the clover and the small mottle cost a frame of open ground.
    ("without-ground", 0, "const GROUND_LOOK: bool = true;", "const GROUND_LOOK: bool = false;"),
    // The water as it was before it was a surface over a volume
    // (`PRIMITIVE_OPT_WATER_LOOK=0`), and the water taken out of the frame
    // altogether -- every blended fragment thrown away before it is shaded
    // -- which is the floor the other two are priced against. See
    // `what_the_water_costs`.
    // (The before is a piece of the shader swapped, not a line: the
    // builder below hands it to `opt::water_as_before` by its first line.)
    ("water-as-before", 0, crate::engine::opt::WATER_LID_START, ""),
    ("without-water", 0, "        sampled = water_glint(in, sampled);\n", "        if (in.translucent != 0u) { discard; }\n"),
];

/// Which entries of [`ABLATIONS`] are the water's.
const WATER_BEFORE_ABLATION: usize = 7;
const NO_WATER_ABLATION: usize = 8;

/// Which entry of [`ABLATIONS`] takes the blocks' own shade out.
const MOTTLE_ABLATION: usize = 5;

impl Mode {
    fn quality(self) -> Quality {
        match self {
            Mode::Before(quality) => quality,
            Mode::Step(quality, _) => quality,
            Mode::Without(_) => Quality::Balanced,
        }
    }

    fn name(self) -> String {
        match self {
            Mode::Before(quality) => format!("before-{}", format!("{quality:?}").to_lowercase()),
            Mode::Without(i) => ABLATIONS[i].0.to_string(),
            Mode::Step(quality, shadows) => {
                let step = format!("{quality:?}").to_lowercase();
                if shadows {
                    format!("{step}+shadows")
                } else {
                    step
                }
            }
        }
    }
}

/// The terrain's solid, cut-out and water pipelines and the sky's,
/// with `LookPipelines`' states.
struct Pipelines {
    solid: wgpu::RenderPipeline,
    cutout: wgpu::RenderPipeline,
    water: wgpu::RenderPipeline,
    sky: wgpu::RenderPipeline,
}

fn pipelines(
    device: &wgpu::Device,
    (terrain_source, sky_source): (&str, &str),
    (terrain_layout, sky_layout): (&wgpu::PipelineLayout, &wgpu::PipelineLayout),
    samples: u32,
) -> Pipelines {
    let terrain = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("lighting tool terrain shader"),
        source: wgpu::ShaderSource::Wgsl(terrain_source.into()),
    });
    let sky = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("lighting tool sky shader"),
        source: wgpu::ShaderSource::Wgsl(sky_source.into()),
    });
    let multisample = wgpu::MultisampleState { count: samples, mask: !0, alpha_to_coverage_enabled: false };
    let make = |entry: &str, blend: wgpu::BlendState, cull_mode: Option<wgpu::Face>, write: bool| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(entry),
            layout: Some(terrain_layout),
            vertex: wgpu::VertexState {
                module: &terrain,
                entry_point: "vs_main",
                buffers: &[Vertex::layout(), Vertex::instance_layout()],
            },
            fragment: Some(wgpu::FragmentState {
                module: &terrain,
                entry_point: entry,
                targets: &[Some(wgpu::ColorTargetState { format: FORMAT, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })],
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
                depth_write_enabled: write,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample,
            multiview: None,
        })
    };
    let solid = make("fs_solid", wgpu::BlendState::REPLACE, Some(wgpu::Face::Back), true);
    let cutout = make("fs_cutout", wgpu::BlendState::REPLACE, None, true);
    let water = make("fs_cutout", wgpu::BlendState::ALPHA_BLENDING, None, false);
    let sky = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("lighting tool sky"),
        layout: Some(sky_layout),
        vertex: wgpu::VertexState { module: &sky, entry_point: "vs_sky", buffers: &[] },
        fragment: Some(wgpu::FragmentState {
            module: &sky,
            entry_point: "fs_sky",
            targets: &[Some(wgpu::ColorTargetState {
                format: FORMAT,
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
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample,
        multiview: None,
    });
    Pipelines { solid, cutout, water, sky }
}

/// One lighting step's pipelines and shadow map.
struct Step {
    quality: Quality,
    look: Pipelines,
    map: ShadowMap,
    /// What `map` holds, for frames drawn with `Knobs::cached`.
    cache: std::cell::RefCell<crate::engine::shadow::ShadowCache>,
}

struct Rig<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    width: u32,
    height: u32,
    /// The atlas's texels per block, which the terrain shader snaps
    /// its coordinates to -- see `crisp_uv`.
    resolution: f32,
    globals_buffer: wgpu::Buffer,
    globals_bind: wgpu::BindGroup,
    texture_bind: wgpu::BindGroup,
    cloud_bind: wgpu::BindGroup,
    zero_offset: wgpu::Buffer,
    chunk_offsets: wgpu::Buffer,
    steps: Vec<Step>,
    before: Option<Pipelines>,
    /// One set per entry of `ABLATIONS`, built only under
    /// `LIGHTING_ABLATE`.
    without: Vec<Pipelines>,
    target: wgpu::Texture,
    target_view: wgpu::TextureView,
    sample_view: Option<wgpu::TextureView>,
    depth_view: wgpu::TextureView,
    knobs: Knobs,
    /// The volume last taken from a scene's own blocks, and which scene
    /// it was of: taken again only when the eye's corner or the scene
    /// changes, so a timed frame does not time the gathering.
    lamp_cache: std::cell::RefCell<Option<(&'static str, crate::engine::lamp_shadow::Volume)>>,
    /// Which step's map holds which volume's cells, so that a frame
    /// which changed neither does not push them up again. See the
    /// upload in `frame`.
    lamp_uploaded: std::cell::Cell<Option<(Quality, [i32; 3])>>,
}

/// What a tool can set on the rig for the frames that follow, without
/// every other caller of `frame` having to pass it.
#[derive(Default)]
struct Knobs {
    /// The camera's vertical field of view; seventy when unset.
    fov_degrees: std::cell::Cell<Option<f32>>,
    /// The player's latitude the night sky is drawn for
    /// (`Sky::star_uniform`); the equator when unset.
    latitude: std::cell::Cell<Option<f32>>,
    /// The player's cloud setting; the default's when unset. Below
    /// nought, which no setting reaches, even the densest of the field is
    /// cut away: a picture of the stars that is not a picture of cloud.
    cloudiness: std::cell::Cell<Option<f32>>,
    /// `ClientSettings::ambient_occlusion`; the default's when unset.
    ambient_occlusion: std::cell::Cell<Option<f32>>,
    /// Added to the eye and the render origin **as the sun's camera sees
    /// them, and to nothing else**: the same picture, drawn as if the
    /// scene stood this far from the world's zero. What a texel grid
    /// anchored to that zero does forty kilometres out, without
    /// generating forty kilometres of world.
    world_shift: std::cell::Cell<Vec3>,
    /// Read the kept picture through `shadow::ShadowCache`, as the game
    /// does, rather than take a new one on every frame.
    cached: std::cell::Cell<bool>,
    /// Whether that cache is told something that moves is in the world.
    moving_casters: std::cell::Cell<bool>,
    /// The frame clock the cache is handed, in seconds.
    clock: std::cell::Cell<f64>,
    /// Draw under the speck hunt: every face painted by the way it looks
    /// (`speck_colour`), which is how the night tool tells the faces apart.
    speck: std::cell::Cell<bool>,
    /// The three things a smeared shadow could come from, turned one at
    /// a time by `what_a_step_casts_and_a_pale_wall_is_lit`: the filter
    /// taps' spacing and the receivers' normal offset as multiples of
    /// what the game uses, and the map's radius in blocks (the texel is
    /// the radius over the resolution).
    shadow_softness: std::cell::Cell<Option<f32>>,
    shadow_offset: std::cell::Cell<Option<f32>>,
    shadow_radius: std::cell::Cell<Option<f32>>,
    /// Take the picture through the camera the oblique one replaced
    /// (`LightView::turned_with_the_sun`), for a frame drawn both ways.
    turned_grid: std::cell::Cell<bool>,
    /// The fires' volume the shadowed frames hand over, as `render` hands
    /// `GraphicsState::lamp_volume`; none, and they cast nothing.
    lamps: std::cell::RefCell<Option<crate::engine::lamp_shadow::Volume>>,
    /// `shadow::Mode::Hard` rather than Soft for the shadowed frames.
    hard_shadows: std::cell::Cell<bool>,
    /// The world's age in days the frame's sky is synced to, so the moon
    /// stands where that day puts it and the night is that moon's
    /// (`Sky::moon_uniform`); none, and the frames have no moon, as they
    /// had before there was one.
    moon_days: std::cell::Cell<Option<f32>>,
    /// A shooting star put in the sky by hand, as (how far through its fall,
    /// which one): what `Sky::star_uniform` would carry when the clock has
    /// one, without hunting the clock for the second it falls at.
    meteor: std::cell::Cell<Option<(f32, u32)>>,
    /// Whether the crowns are drawn into the shadow picture
    /// (`ShadowPass::cast_leaves`). On, as the game does it.
    cast_leaves: std::cell::Cell<bool>,
    /// Push the volume's cells up on every frame rather than when they
    /// change, which is what this rig did before and what made its
    /// "shadows on" rows a quarter of a megabyte dearer a frame than
    /// the game's. Kept so that cost can be shown rather than asserted.
    push_lamps_every_frame: std::cell::Cell<bool>,
    /// Withhold the fires' volume from a shadowed frame, so that the
    /// Hard step has nothing to walk and every fragment's sun is
    /// decided by the map (`sun_visibility`).
    ///
    /// **What tells the two answers apart in a picture.** A shadow the
    /// walk decided is the same in this frame and the ordinary one; a
    /// shadow the map decided is identical to it. See
    /// `what_a_canopy_casts`.
    no_voxel_sun: std::cell::Cell<bool>,
    /// How many of the volume's fires are handed to the shader -- the
    /// settings row (`lamp_shadow::FireShadows`). All, as the game shipped
    /// it and as every measurement in this file was taken.
    fires: std::cell::Cell<crate::engine::lamp_shadow::FireShadows>,
}

impl<'a> Rig<'a> {
    fn new(device: &'a wgpu::Device, queue: &'a wgpu::Queue, textures: &TextureManager, width: u32, height: u32, samples: u32) -> Self {
        Self::with_ablations(device, queue, textures, width, height, samples, std::env::var("LIGHTING_ABLATE").is_ok())
    }

    /// The same, told outright whether to build the `ABLATIONS`
    /// pipelines -- for a tool that is *about* one ablation rather than
    /// about the cost table, and would otherwise have to set an
    /// environment variable other threads' rigs also read.
    fn with_ablations(
        device: &'a wgpu::Device,
        queue: &'a wgpu::Queue,
        textures: &TextureManager,
        width: u32,
        height: u32,
        samples: u32,
        ablations: bool,
    ) -> Self {
        use wgpu::util::DeviceExt;
        let globals_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lighting tool globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lighting tool globals layout"),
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
        let globals_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lighting tool globals bind"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals_buffer.as_entire_binding() }],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lighting tool texture layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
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
        let texture_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lighting tool texture bind"),
            layout: &texture_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&textures.texture_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&textures.sampler) },
            ],
        });
        let cloud_layout = crate::engine::texture::CloudTexture::bind_group_layout(device);
        let cloud_bind = textures.clouds().bind_group(device, &cloud_layout);
        let terrain_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lighting tool terrain layout"),
            bind_group_layouts: &[&globals_layout, &texture_layout],
            push_constant_ranges: &[],
        });
        let sky_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lighting tool sky layout"),
            bind_group_layouts: &[&globals_layout, &cloud_layout],
            push_constant_ranges: &[],
        });
        let steps = Quality::ALL
            .iter()
            .map(|&quality| Step {
                quality,
                look: pipelines(
                    device,
                    (&quality.specialise(include_str!("shader.wgsl")), &quality.specialise(crate::engine::sky::wgsl())),
                    (&terrain_layout, &sky_layout),
                    samples,
                ),
                map: ShadowMap::new(
                    device,
                    &globals_layout,
                    &texture_layout,
                    FORMAT,
                    depth_format(),
                    samples,
                    crate::engine::shadow::RESOLUTION,
                    (MAX_CHUNK_DRAWS * std::mem::size_of::<[f32; 4]>()) as u64,
                    (MAX_CHUNK_DRAWS * Ranges::MAX * std::mem::size_of::<IndirectDraw>()) as u64,
                    quality,
                    crate::engine::texture::AtlasSplit::ONE,
                    false,
                ),
                cache: Default::default(),
            })
            .collect();
        let before = std::env::var("LIGHTING_BEFORE_DIR").ok().map(|dir| {
            let read = |file: &str| {
                let path = format!("{dir}/{file}");
                std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
            };
            let step = before_step();
            pipelines(
                device,
                (&step.specialise(&read("shader.wgsl")), &step.specialise(&read("sky.wgsl"))),
                (&terrain_layout, &sky_layout),
                samples,
            )
        });
        let without = if ablations {
            ABLATIONS
                .iter()
                .map(|&(name, file, from, to)| {
                    let mut sources = [
                        Quality::Balanced.specialise(include_str!("shader.wgsl")).replace("\r\n", "\n"),
                        Quality::Balanced.specialise(crate::engine::sky::wgsl()).replace("\r\n", "\n"),
                    ];
                    assert!(sources[file].contains(from), "{name}: `{from}` is no longer in the shader");
                    sources[file] = if from == crate::engine::opt::WATER_LID_START {
                        crate::engine::opt::water_as_before(sources[file].as_str().into()).into_owned()
                    } else {
                        sources[file].replacen(from, to, 1)
                    };
                    pipelines(device, (&sources[0], &sources[1]), (&terrain_layout, &sky_layout), samples)
                })
                .collect()
        } else {
            Vec::new()
        };
        let zero_offset = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("lighting tool zero offset"),
            contents: bytemuck::cast_slice(&[[0.0f32; 4]]),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let chunk_offsets = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lighting tool chunk offsets"),
            size: (MAX_CHUNK_DRAWS * std::mem::size_of::<[f32; 4]>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let extent = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let texture = |label: &str, count: u32, format: wgpu::TextureFormat, usage: wgpu::TextureUsages| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: extent,
                mip_level_count: 1,
                sample_count: count,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let target = texture(
            "lighting tool target",
            1,
            FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        let target_view = target.create_view(&Default::default());
        let sample_view = (samples > 1).then(|| {
            texture("lighting tool samples", samples, FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT)
                .create_view(&Default::default())
        });
        let depth_view = texture("lighting tool depth", samples, depth_format(), wgpu::TextureUsages::RENDER_ATTACHMENT)
            .create_view(&Default::default());
        Self {
            device,
            queue,
            width,
            height,
            resolution: textures.resolution as f32,
            globals_buffer,
            globals_bind,
            texture_bind,
            cloud_bind,
            zero_offset,
            chunk_offsets,
            steps,
            before,
            without,
            target,
            target_view,
            sample_view,
            depth_view,
            // `SHADOWS_HARD` draws every tool's shadowed frames the way the
            // Hard step does, which is what the player plays with and what
            // "край размыт" was said of.
            knobs: Knobs {
                hard_shadows: std::cell::Cell::new(std::env::var("SHADOWS_HARD").is_ok()),
                cast_leaves: std::cell::Cell::new(true),
                ..Knobs::default()
            },
            lamp_cache: Default::default(),
            lamp_uploaded: Default::default(),
        }
    }

    /// Forgets every step's kept shadow picture, so that the next frame
    /// drawn with `Knobs::cached` takes one.
    fn forget_shadows(&self) {
        for step in &self.steps {
            step.cache.borrow_mut().forget();
        }
    }

    /// Draws and submits one frame the way `render` orders it: shadow
    /// map, solid terrain, cut-outs, sky, water. Returns the shadow
    /// pass's draw calls, or `None` when it did not run.
    fn frame(&self, mode: Mode, scene: &Scene, (eye, at): (Vec3, Vec3), time_of_day: f32) -> Option<u32> {
        let quality = mode.quality();
        let step = self.steps.iter().find(|s| s.quality == quality).expect("every step is built");
        let settings = crate::settings::ClientSettings { lighting: quality, ..Default::default() };
        let mut sky = crate::engine::sky::Sky::new(time_of_day, 900.0);
        if let Some(days) = self.knobs.moon_days.get() {
            sky.on_time_sync(time_of_day, days);
        }
        let sun = sky.sun_direction();
        let origin = scene.origin;
        // The game's own fog for this frame: range, colour, glow, and
        // the cave's closing-in.
        let mut fog = crate::engine::fog::Fog::for_frame(&settings, &sky, RENDER_DISTANCE, true, None);
        fog.go_underground(scene.underground);
        let aspect = self.width as f32 / self.height as f32;
        let view = glam::Mat4::look_at_rh(eye, at, Vec3::Y);
        let fov = self.knobs.fov_degrees.get().unwrap_or(70.0);
        let projection = glam::Mat4::perspective_rh(fov.to_radians(), aspect, 0.1, 1000.0);
        let view_proj = projection * view;

        let mut globals: Globals = bytemuck::Zeroable::zeroed();
        globals.view_proj = view_proj.to_cols_array_2d();
        globals.camera_pos = [eye.x, eye.y, eye.z, 0.0];
        globals.sun = [sun.x, sun.y, sun.z, sky.sun_intensity()];
        globals.fog_color = [fog.color.x, fog.color.y, fog.color.z, 1.0];
        globals.fog_params = [fog.start, fog.end, settings.ambient_light, aspect];
        let occlusion = self.knobs.ambient_occlusion.get().unwrap_or(settings.ambient_occlusion);
        globals.extra = [settings.block_light_boost, occlusion, 0.0, 1.0];
        globals.texture_params = [self.resolution, 1.0, 0.0, if self.knobs.speck.get() { 1.0 } else { 0.0 }];
        globals.inv_view_proj = view_proj.inverse().to_cols_array_2d();
        // Forty seconds in: a fixed cloud pattern, the same in every
        // picture of a scene.
        globals.sky_params = [time_of_day, self.knobs.cloudiness.get().unwrap_or(settings.cloudiness), 40.0, 0.0];
        globals.render_origin = [origin.x, origin.y, origin.z, 0.0];
        globals.stars = sky.star_uniform(self.knobs.latitude.get());
        if let Some((progress, id)) = self.knobs.meteor.get() {
            globals.stars[1][3] = progress;
            globals.stars[2][3] = id as f32;
        }
        let (sun_colour, fill) = (sky.sun_color_for(quality), sky.fill_color_for(quality));
        globals.sun_color = [sun_colour.x, sun_colour.y, sun_colour.z, 0.0];
        globals.fill_color = [fill.x, fill.y, fill.z, 0.0];
        globals.horizon_glow = fog.glow.to_array();
        globals.sun_haze = fog.haze.to_array();
        globals.glow_dir = glow_dir(sun);

        // The game's schedule when `Knobs::cached` is set -- the kept
        // picture, retaken only when `ShadowCache` says -- and otherwise
        // a new picture on every frame, which is what a still frame timed
        // over and over has to mean.
        let light = matches!(mode, Mode::Step(_, true))
            .then(|| crate::engine::shadow::strength(sun, 0.0))
            .filter(|strength| *strength > 0.0)
            .map(|strength| {
                let shift = self.knobs.world_shift.get();
                let (eye_world, origin_world) = (eye + origin + shift, origin + shift);
                let radius = self.knobs.shadow_radius.get().unwrap_or(crate::engine::shadow::RADIUS);
                if self.knobs.cached.get() {
                    step.cache.borrow_mut().plan(
                        sun,
                        eye_world.as_dvec3(),
                        origin_world,
                        radius,
                        step.map.resolution,
                        strength,
                        self.knobs.moving_casters.get(),
                        self.knobs.clock.get(),
                    )
                } else {
                    crate::engine::shadow::Plan {
                        view: if self.knobs.turned_grid.get() {
                            LightView::turned_with_the_sun(sun, eye_world, origin_world, radius, step.map.resolution, strength)
                        } else {
                            LightView::new(sun, eye_world, origin_world, radius, step.map.resolution, strength)
                        },
                        redraw: true,
                        patches: Vec::new(),
                        swapped: false,
                        near_swap: None,
                        spare: None,
                    }
                }
            });
        if let Some(plan) = &light {
            (globals.shadow_view_proj, globals.shadow_params, globals.shadow_bias) = plan.view.globals(step.map.resolution);
            globals.shadow_params[3] *= self.knobs.shadow_softness.get().unwrap_or(1.0);
            globals.shadow_bias[0] *= self.knobs.shadow_offset.get().unwrap_or(1.0);
        }
        globals.shadow_bias[3] = if self.knobs.hard_shadows.get() { 1.0 } else { 0.0 };
        // The fires, as `render` hands them over: the volume's cells and the
        // nearest fires on every shadowed frame, and none when the knob has
        // no volume -- so every other tool's shadowed frame is drawn with no
        // fire casting, as it was before there were fires to cast.
        let lamps_lit = matches!(mode, Mode::Step(_, true)) && {
            use crate::engine::lamp_shadow::corner_for;
            let knob = self.knobs.lamps.borrow();
            let mut gathered = self.lamp_cache.borrow_mut();
            // A scene that kept its blocks gets the volume round this eye,
            // as `GraphicsState::lamp_volume_wanted` would take it.
            if let (None, Some(chunks)) = (knob.as_ref(), scene.chunks.as_ref()) {
                let corner = corner_for((eye + origin).as_dvec3());
                if gathered.as_ref().map(|(name, volume)| (*name, volume.min)) != Some((scene.name, corner)) {
                    let volume = crate::engine::lamp_shadow::gather_for(corner, plant_shadows_from_env(), |gx, gz, y0, column| match chunks.column(gx, gz) {
                        Some(cells) => {
                            for (dy, slot) in column.iter_mut().enumerate() {
                                *slot = cells.block(y0 + dy as i32);
                            }
                        }
                        None => column.fill(BLOCK_AIR),
                    });
                    *gathered = Some((scene.name, volume));
                }
            }
            // `Knobs::no_voxel_sun` hands over nothing at all, and a
            // zeroed uniform is what tells the shader there is no grid
            // to walk -- so the map answers every fragment.
            let volume = if self.knobs.no_voxel_sun.get() {
                None
            } else {
                knob.as_ref().or_else(|| scene.chunks.as_ref().and(gathered.as_ref().map(|(_, volume)| volume)))
            };
            let uniform: crate::engine::lamp_shadow::LampUniform = match volume {
                Some(volume) => {
                    // **Only when it changed**, as `set_lamp_volume` does
                    // it: a quarter of a megabyte pushed up on every
                    // frame is a quarter of a megabyte the game never
                    // pushes, and it sat inside every timed frame of
                    // `where_the_shadows_spend_the_frame`.
                    let written = self.lamp_uploaded.get();
                    if self.knobs.push_lamps_every_frame.get() || written != Some((step.quality, volume.min)) {
                        step.map.write_lamp_cells(self.queue, &volume.cells, &volume.heights, &volume.lows);
                        self.lamp_uploaded.set(Some((step.quality, volume.min)));
                    }
                    // All unless a tool says otherwise (`Knobs::fires`),
                    // which is what every measurement and every
                    // photograph in this file was taken with: the
                    // settings row (`lamp_shadow::FireShadows`) is the
                    // game's, and a tool that quietly took a cheaper
                    // step would be a picture of a different game.
                    volume.uniform(eye + origin, origin, self.knobs.fires.get())
                }
                None => bytemuck::Zeroable::zeroed(),
            };
            self.queue.write_buffer(&step.map.lamp_buffer, 0, bytemuck::bytes_of(&uniform));
            uniform.volume[3] > 0.0
        };
        if self.knobs.moon_days.get().is_some() {
            globals.moon = sky.moon_uniform();
        }
        self.queue.write_buffer(&self.globals_buffer, 0, bytemuck::bytes_of(&globals));

        let eye_world = eye + origin;
        let mut order: Vec<(f32, [f32; 3], &GpuMesh)> = scene
            .meshes
            .iter()
            .map(|(pos, mesh)| {
                let min = [(pos.x * CHUNK_SIZE_X as i32) as f32, 0.0, (pos.z * CHUNK_SIZE_Z as i32) as f32];
                let dx = min[0] + 8.0 - eye_world.x;
                let dz = min[2] + 8.0 - eye_world.z;
                (dx * dx + dz * dz, min, mesh)
            })
            .collect();
        order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let offsets: Vec<[f32; 4]> = order.iter().map(|(_, min, _)| [min[0] - origin.x, -origin.y, min[2] - origin.z, 0.0]).collect();
        self.queue.write_buffer(&self.chunk_offsets, 0, bytemuck::cast_slice(&offsets));

        let mut encoder = self.device.create_command_encoder(&Default::default());
        let shadow_draws = light.as_ref().filter(|plan| plan.redraw).map(|plan| {
            ShadowPass {
                queue: self.queue,
                map: &step.map,
                globals: &self.globals_bind,
                textures: &self.texture_bind,
                arena: &scene.arena,
                zero_offset: &self.zero_offset,
                multi_draw: self
                    .device
                    .features()
                    .contains(wgpu::Features::MULTI_DRAW_INDIRECT | wgpu::Features::INDIRECT_FIRST_INSTANCE),
                chunks: &scene.meshes,
                mode: if self.knobs.hard_shadows.get() {
                    crate::engine::shadow::Mode::Hard
                } else {
                    crate::engine::shadow::Mode::Soft
                },
                cast_leaves: self.knobs.cast_leaves.get(),
                plants: plant_shadows_from_env(),
            }
            .draw(&mut encoder, &plan.view, eye_world, origin, None, None, None)
        });
        {
            let clear = wgpu::LoadOp::Clear(wgpu::Color {
                r: f64::from(fog.color.x),
                g: f64::from(fog.color.y),
                b: f64::from(fog.color.z),
                a: 1.0,
            });
            let colour = match &self.sample_view {
                Some(samples) => wgpu::RenderPassColorAttachment {
                    view: samples,
                    resolve_target: Some(&self.target_view),
                    ops: wgpu::Operations { load: clear, store: wgpu::StoreOp::Discard },
                },
                None => wgpu::RenderPassColorAttachment {
                    view: &self.target_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: clear, store: wgpu::StoreOp::Store },
                },
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("lighting tool main pass"),
                color_attachments: &[Some(colour)],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            let look = match mode {
                Mode::Before(_) => self.before.as_ref().expect("LIGHTING_BEFORE_DIR names the old shaders"),
                Mode::Without(i) => &self.without[i],
                Mode::Step(..) => &step.look,
            };
            // The shadowed pair when there is a sun casting or a fire to,
            // as `render` chooses.
            let shadowed = matches!(mode, Mode::Step(_, true)) && (light.is_some() || lamps_lit);
            let (solid, cutout, group) = if shadowed {
                (&step.map.solid, &step.map.cutout, Some(&step.map.bind_group))
            } else {
                (&look.solid, &look.cutout, None)
            };
            pass.set_vertex_buffer(0, scene.arena.vertex_buffer.slice(..));
            pass.set_vertex_buffer(1, self.chunk_offsets.slice(..));
            pass.set_index_buffer(scene.arena.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            for (pipeline, cut) in [(solid, false), (cutout, true)] {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &self.globals_bind, &[]);
                pass.set_bind_group(1, &self.texture_bind, &[]);
                if let Some(group) = group {
                    pass.set_bind_group(2, group, &[]);
                }
                for (slot, (_, min, mesh)) in order.iter().enumerate() {
                    if cut {
                        if mesh.sprite_end > mesh.solid_indices {
                            pass.draw_indexed(mesh.indices(mesh.solid_indices, mesh.sprite_end), mesh.base_vertex(), instance(slot));
                        }
                        continue;
                    }
                    let ranges = solid_ranges_facing(
                        eye_world.into(),
                        *min,
                        &mesh.solid_groups,
                        (mesh.up_faces_from, mesh.down_faces_to),
                        None,
                    );
                    for (from, to) in ranges.iter() {
                        pass.draw_indexed(mesh.indices(from, to), mesh.base_vertex(), instance(slot));
                    }
                }
            }
            // The sky, full size: an upper bound on what the step
            // costs there, since the game's default draws it at a
            // ninth of the pixels.
            pass.set_pipeline(&look.sky);
            pass.set_bind_group(0, &self.globals_bind, &[]);
            pass.set_bind_group(1, &self.cloud_bind, &[]);
            pass.draw(0..3, 0..1);
            // Water, far to near, as `render` blends it.
            pass.set_pipeline(&look.water);
            pass.set_bind_group(0, &self.globals_bind, &[]);
            pass.set_bind_group(1, &self.texture_bind, &[]);
            pass.set_vertex_buffer(0, scene.arena.vertex_buffer.slice(..));
            pass.set_vertex_buffer(1, self.chunk_offsets.slice(..));
            pass.set_index_buffer(scene.arena.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            for (slot, (_, _, mesh)) in order.iter().enumerate().rev() {
                if mesh.num_indices > mesh.sprite_end {
                    pass.draw_indexed(mesh.indices(mesh.sprite_end, mesh.num_indices), mesh.base_vertex(), instance(slot));
                }
            }
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        shadow_draws
    }

    fn read(&self) -> image::RgbaImage {
        let (width, height) = (self.width, self.height);
        let bytes_per_row = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lighting tool readback"),
            size: u64::from(bytes_per_row * height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            self.target.as_image_copy(),
            wgpu::ImageCopyBuffer {
                buffer: &readback,
                layout: wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(bytes_per_row), rows_per_image: Some(height) },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit(std::iter::once(encoder.finish()));
        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv().expect("map never completed").expect("map failed");
        let data = slice.get_mapped_range();
        let image = image::RgbaImage::from_fn(width, height, |x, y| {
            let at = (y * bytes_per_row + x * 4) as usize;
            image::Rgba([data[at], data[at + 1], data[at + 2], 255])
        });
        drop(data);
        readback.unmap();
        image
    }
}

/// The average of each two-by-two block, for the comparison sheets.
fn half(image: &image::RgbaImage) -> image::RgbaImage {
    image::RgbaImage::from_fn(image.width() / 2, image.height() / 2, |x, y| {
        let mut sum = [0u32; 4];
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            for (total, value) in sum.iter_mut().zip(image.get_pixel(x * 2 + dx, y * 2 + dy).0) {
                *total += u32::from(value);
            }
        }
        image::Rgba(sum.map(|total| (total / 4) as u8))
    })
}

/// Four pictures on one sheet at half size: Simple top left, Balanced
/// top right, High bottom left, High with shadows bottom right.
fn sheet(shots: &[image::RgbaImage]) -> image::RgbaImage {
    let small: Vec<image::RgbaImage> = shots.iter().map(half).collect();
    let (w, h) = (small[0].width(), small[0].height());
    let mut sheet = image::RgbaImage::new(w * 2, h * 2);
    for (i, shot) in small.iter().enumerate() {
        let (ox, oy) = ((i as u32 % 2) * w, (i as u32 / 2) * h);
        for (x, y, pixel) in shot.enumerate_pixels() {
            sheet.put_pixel(ox + x, oy + y, *pixel);
        }
    }
    sheet
}

/// Mean luminance in levels of 255, and mean red less blue: how bright
/// a picture is, and how warm.
fn tone(image: &image::RgbaImage) -> (f64, f64) {
    let (mut luma, mut warmth) = (0.0, 0.0);
    for pixel in image.pixels() {
        let [r, g, b, _] = pixel.0.map(f64::from);
        luma += 0.2126 * r + 0.7152 * g + 0.0722 * b;
        warmth += r - b;
    }
    let count = f64::from(image.width() * image.height());
    (luma / count, warmth / count)
}

/// Which scenes to build, and where.
fn places(generator: &WorldGen) -> Vec<(&'static str, (i32, i32))> {
    let wanted = std::env::var("LIGHTING_SCENES").ok();
    let chosen = |name: &str| wanted.as_ref().is_none_or(|list| list.split(',').any(|w| w.trim() == name));
    let mut places = Vec::new();
    for (name, biomes, flat) in [
        ("savanna", &[Biome::Savanna][..], true),
        ("forest", &[Biome::Forest, Biome::BirchForest][..], true),
        ("snow", &[Biome::Tundra, Biome::SnowyPeaks, Biome::Taiga][..], true),
        ("cave", &[Biome::Mountains][..], false),
    ] {
        if !chosen(name) {
            continue;
        }
        match most(generator, biomes, flat) {
            Some(at) => places.push((name, at)),
            None => println!("no {name} within three kilometres of spawn on seed 1337"),
        }
    }
    places
}

#[test]
#[ignore = "a tool: needs a GPU; writes pictures of every lighting step to GPU_REPRO_DIR"]
fn what_the_lighting_looks_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 4).expect("textures load");
    let generator = WorldGen::new(1337);
    let rig = Rig::new(device, queue, &textures, 1280, 720, 4);
    // Dawn and morning looking east, into the sunrise; the rest looking
    // west, into the sunset -- and golden hour once more with the sun
    // at the camera's back, which is where the colour of lit faces
    // against shaded ones shows best.
    #[derive(Clone, Copy)]
    enum Side {
        West,
        East,
    }
    let times = [
        ("1_dawn", 0.255, Side::East),
        ("2_morning", 0.30, Side::East),
        ("3_noon", 0.5, Side::West),
        ("4_golden", 0.70, Side::West),
        ("5_golden_sun_behind", 0.70, Side::East),
        ("6_sunset", 0.745, Side::West),
        ("7_dusk", 0.765, Side::West),
        ("8_night", 0.0, Side::West),
    ];
    let modes = [
        Mode::Step(Quality::Simple, false),
        Mode::Step(Quality::Balanced, false),
        Mode::Step(Quality::High, false),
        Mode::Step(Quality::High, true),
    ];
    for (name, at) in places(&generator) {
        let Some(scene) = build(device, queue, &textures, &generator, name, at) else {
            continue;
        };
        for (when, t, side) in times {
            let camera = match side {
                Side::West => scene.west,
                Side::East => scene.east,
            };
            let shots: Vec<image::RgbaImage> = modes
                .iter()
                .map(|&mode| {
                    rig.frame(mode, &scene, camera, t);
                    let shot = rig.read();
                    shot.save(format!("{out}/{}_{when}_{}.png", scene.name, mode.name())).expect("write png");
                    shot
                })
                .collect();
            sheet(&shots).save(format!("{out}/sheet_{}_{when}.png", scene.name)).expect("write png");
            let line: Vec<String> = modes
                .iter()
                .zip(&shots)
                .map(|(mode, shot)| {
                    let (luma, warmth) = tone(shot);
                    format!("{} luma {luma:.1} warmth {warmth:+.1}", mode.name())
                })
                .collect();
            println!("{} {when}: {}", scene.name, line.join(" | "));
        }
    }
    println!("pictures in {out}");
}

/// **HIGH's light and shadows at five hours, as they were and as they are.**
///
/// ```text
/// HIGH_LIGHT_TAG=after GPU_REPRO_DIR=C:/absolute/dir \
///     cargo test -p primitive_client --lib what_high_looks_like -- --ignored --nocapture
/// ```
///
/// The forest (crowns and their shadows) and the snow (the palest ground
/// there is) at noon, an hour before sunset with the sun at the camera's
/// back, sunset, dusk and midnight under a full moon, and the campfire of
/// `what_a_fire_casts_at_night` with a torch beside it at midnight -- all
/// with the shadows on the Hard step, HIGH's, in Balanced light (HIGH's
/// until Vivid) and in Vivid. Run on a build with the shader from before
/// put in place of this one and on this one, with `HIGH_LIGHT_TAG` naming
/// which: the old build's Balanced pictures are HIGH as it was, this
/// build's Vivid ones HIGH as it is, and this build's Balanced ones the
/// shadows' change alone.
///
/// `HIGH_LIGHT_OTHERS` adds MEDIUM's frame (Simple, no shadows) and
/// ULTRA's (High on the Soft step) at every hour: the two presets Vivid
/// was not to touch, compared byte for byte between the two builds.
#[test]
#[ignore = "a tool: needs a GPU; photographs HIGH's light at five hours to GPU_REPRO_DIR"]
fn what_high_looks_like() {
    use primitive_shared::types::{Chunk, BLOCK_CAMPFIRE_LIT, BLOCK_STONE, BLOCK_TORCH, CHUNK_VOLUME};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("HIGH_LIGHT_TAG").unwrap_or_else(|_| "this".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 4).expect("textures load");
    let generator = WorldGen::new(1337);
    let rig = Rig::new(device, queue, &textures, 1280, 720, 4);
    // The shadows' step goes with each mode: HIGH's is Hard, ULTRA's Soft.
    let mut modes = vec![(Mode::Step(Quality::Balanced, true), true), (Mode::Step(Quality::Vivid, true), true)];
    if std::env::var("HIGH_LIGHT_OTHERS").is_ok() {
        modes.extend([(Mode::Step(Quality::Simple, false), false), (Mode::Step(Quality::High, true), false)]);
    }
    let label = |(mode, hard): (Mode, bool)| if hard { format!("{}-hard", mode.name()) } else { mode.name() };
    // A full moon, so midnight has the moon's light to show and not only
    // the floor under it.
    rig.knobs.moon_days.set(Some(1.0));
    if std::env::var("LIGHTING_SCENES").is_err() {
        std::env::set_var("LIGHTING_SCENES", "forest,snow");
    }
    for (name, at) in places(&generator) {
        let Some(scene) = build(device, queue, &textures, &generator, name, at) else {
            continue;
        };
        let hours = [
            ("1_noon", 0.5f32, true),
            ("2_low_sun", 0.70, false),
            ("3_sunset", 0.745, true),
            ("4_dusk", 0.765, true),
            ("5_night_moon", 0.0, true),
        ];
        for (when, t, west) in hours {
            let camera = if west { scene.west } else { scene.east };
            for &(mode, hard) in &modes {
                rig.knobs.hard_shadows.set(hard);
                rig.frame(mode, &scene, camera, t);
                let shot = rig.read();
                let (luma, warmth) = tone(&shot);
                let name = label((mode, hard));
                println!("{tag} {} {when} {name}: luma {luma:.1} warmth {warmth:+.1}", scene.name);
                shot.save(format!("{out}/{tag}_{}_{when}_{name}.png", scene.name)).expect("write png");
            }
        }
    }
    // The campfire at midnight, with a torch stood on the floor beside it.
    let block_at = |x: i32, y: i32, z: i32| match (x, y, z) {
        _ if y < 64 => BLOCK_STONE,
        (24, 64, 24) => BLOCK_CAMPFIRE_LIT,
        (19, 64, 27) => BLOCK_TORCH,
        (26, 64..=66, 24) => BLOCK_STONE,
        (22..=26, 64..=66, 20) => BLOCK_STONE,
        _ => BLOCK_AIR,
    };
    let mut chunks = ChunkManager::new(64);
    let mut positions = Vec::new();
    for cz in 0..4 {
        for cx in 0..4 {
            let pos = ChunkPos::new(cx, cz);
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    for y in 0..72 {
                        let (wx, wz) = (cx * CHUNK_SIZE_X as i32 + x as i32, cz * CHUNK_SIZE_Z as i32 + z as i32);
                        blocks[Chunk::index(x, y, z)] = block_at(wx, y as i32, wz);
                    }
                }
            }
            chunks.insert(Chunk { pos, blocks });
            positions.push(pos);
        }
    }
    let (arena, meshes) = upload_scene(device, queue, &textures, &generator, &chunks, &positions);
    let scene = Scene { name: "campfire", arena, meshes, origin: Vec3::ZERO, west: (Vec3::ZERO, Vec3::X), east: (Vec3::ZERO, Vec3::X), underground: 0.0, chunks: None };
    let (eye, at) = (Vec3::new(23.5, 70.0, 31.5), Vec3::new(24.5, 64.0, 22.5));
    let corner = crate::engine::lamp_shadow::corner_for(eye.as_dvec3());
    let volume = crate::engine::lamp_shadow::gather(corner, |gx, gz, y0, column| match chunks.column(gx, gz) {
        Some(cells) => {
            for (dy, slot) in column.iter_mut().enumerate() {
                *slot = cells.block(y0 + dy as i32);
            }
        }
        None => column.fill(BLOCK_AIR),
    });
    *rig.knobs.lamps.borrow_mut() = Some(volume);
    for &(mode, hard) in &modes {
        rig.knobs.hard_shadows.set(hard);
        rig.frame(mode, &scene, (eye, at), 0.0);
        let shot = rig.read();
        let (luma, warmth) = tone(&shot);
        let name = label((mode, hard));
        println!("{tag} campfire 5_night_torch {name}: luma {luma:.1} warmth {warmth:+.1}");
        shot.save(format!("{out}/{tag}_campfire_5_night_torch_{name}.png")).expect("write png");
    }
    rig.knobs.hard_shadows.set(false);
    rig.knobs.moon_days.set(None);
    println!("pictures in {out}");
}

/// **What each step costs, measured rather than argued.**
///
/// The savanna scene, two cameras (into the sunset and away from it),
/// noon and golden hour -- the hour the glow and the shadows are both
/// working -- through every mode interleaved in rounds, so whatever the
/// card's temperature does over the run it does to all of them. Each
/// frame is timed from the first command recorded to the GPU reporting
/// everything done, at 1920x1080 and four samples, the desktop default,
/// with the sky drawn at full size (an upper bound: the game draws it at
/// a ninth of the pixels by default).
#[test]
#[ignore = "a tool: needs a GPU; times the frame at every lighting step, shadows off and on"]
fn what_the_lighting_costs() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 4).expect("textures load");
    let generator = WorldGen::new(1337);
    // A savanna where the world has one, a forest where it does not: since
    // the biomes grew to the size of real ones a temperate world can have
    // no savanna for hundreds of kilometres, and this panicked.
    let (name, at) = most(&generator, &[Biome::Savanna], true)
        .map(|at| ("savanna", at))
        .or_else(|| most(&generator, &[Biome::Forest, Biome::BirchForest], true).map(|at| ("forest", at)))
        .expect("a savanna or a forest within three hundred kilometres of spawn");
    let scene = build(device, queue, &textures, &generator, name, at).expect("the scene builds");
    println!("timing over the {name} at {at:?}");
    let rig = Rig::new(device, queue, &textures, 1920, 1080, 4);
    let mut modes = vec![
        Mode::Step(Quality::Simple, false),
        Mode::Step(Quality::Balanced, false),
        Mode::Step(Quality::High, false),
        Mode::Step(Quality::Simple, true),
        Mode::Step(Quality::Balanced, true),
        Mode::Step(Quality::High, true),
    ];
    if !rig.without.is_empty() {
        // Where Balanced's cost is: Simple, Balanced, and Balanced with
        // each addition taken out in turn. The shadows are left off --
        // the question is the colour's price, not the map's.
        modes = vec![Mode::Step(Quality::Simple, false), Mode::Step(Quality::Balanced, false)];
        modes.extend((0..rig.without.len()).map(Mode::Without));
    } else if rig.before.is_some() {
        modes.insert(0, Mode::Before(before_step()));
    } else {
        println!("LIGHTING_BEFORE_DIR not set: timing this build's steps only");
    }
    // `LIGHTING_COST_TURNED` times the shadow map's two layouts against
    // each other in one binary: High with shadows through the oblique
    // picture and through the turned camera it replaced
    // (`Knobs::turned_grid`), each with the shadow pass's draw calls.
    let mut turned = vec![false; modes.len()];
    // `LIGHTING_COST_HIGH` times HIGH's light as it was against as it is,
    // in one binary, both on the Hard step: Balanced with the shadows and
    // Vivid with them (`what_high_looks_like`).
    if std::env::var("LIGHTING_COST_HIGH").is_ok() {
        rig.knobs.hard_shadows.set(true);
        modes = vec![Mode::Step(Quality::Balanced, true), Mode::Step(Quality::Vivid, true)];
        turned = vec![false; modes.len()];
    }
    if std::env::var("LIGHTING_COST_TURNED").is_ok() {
        modes = vec![Mode::Step(Quality::High, false), Mode::Step(Quality::High, true), Mode::Step(Quality::High, true)];
        turned = vec![false, false, true];
    }
    let (rounds, frames) = (8, 30);
    for (view, camera) in [("into_the_sunset", scene.west), ("sun_behind", scene.east)] {
        for (when, t) in [("noon", 0.5f32), ("golden", 0.70)] {
            for (i, mode) in modes.iter().enumerate() {
                rig.knobs.turned_grid.set(turned[i]);
                for _ in 0..10 {
                    rig.frame(*mode, &scene, camera, t);
                    device.poll(wgpu::Maintain::Wait);
                }
            }
            let mut samples: Vec<Vec<f64>> = vec![Vec::new(); modes.len()];
            let mut draws = vec![0u64; modes.len()];
            for _ in 0..rounds {
                for (i, mode) in modes.iter().enumerate() {
                    rig.knobs.turned_grid.set(turned[i]);
                    for _ in 0..frames {
                        let started = std::time::Instant::now();
                        draws[i] += u64::from(rig.frame(*mode, &scene, camera, t).unwrap_or(0));
                        device.poll(wgpu::Maintain::Wait);
                        samples[i].push(started.elapsed().as_secs_f64() * 1000.0);
                    }
                }
            }
            rig.knobs.turned_grid.set(false);
            let line: Vec<String> = modes
                .iter()
                .zip(samples.iter_mut())
                .enumerate()
                .map(|(i, (mode, times))| {
                    times.sort_by(f64::total_cmp);
                    format!(
                        "{}{} {:.3} ms (p90 {:.3}, {} shadow draws a frame)",
                        mode.name(),
                        if turned[i] { " turned" } else { "" },
                        times[times.len() / 2],
                        times[times.len() * 9 / 10],
                        draws[i] / (rounds * frames) as u64
                    )
                })
                .collect();
            println!("{view} {when}: {}", line.join(" | "));
        }
    }
}

/// **What the water costs, as it is and as it was**, on a coast.
///
/// ```text
/// cargo test -p primitive_client --lib what_the_water_costs -- --ignored --nocapture
/// ```
///
/// Three frames of open sea at Balanced, the step a phone runs, with the
/// shadows off: the water as it is (the water lid), as it was
/// (`PRIMITIVE_OPT_WATER_LOOK=0`, `opt::water_as_before`), and with every
/// water fragment thrown away before it is shaded -- the floor, so the
/// difference to it is what the water's shading costs, and the difference
/// between the first two is what this round added to it. Interleaved round
/// by round, medians of the wall clock to the GPU's last word, as
/// `what_the_lighting_costs` times its steps and for its reasons; one
/// binary, one device, one mesh.
#[test]
#[ignore = "a tool: needs a GPU; times the water as it is, as it was, and without it"]
fn what_the_water_costs() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 4).expect("textures load");
    let generator = WorldGen::new(1337);
    // **Open water, not a beach**: the first try stood on the beach the
    // biome map names and the frame was sand with two ponds in it, which
    // timed the sand. The first column round spawn with twelve blocks of sea
    // under it and the same a chunk and a half off in every direction, as
    // `water_repro` finds its sea.
    let sea = primitive_shared::worldgen::SEA_LEVEL;
    let (sx, sz) = generator.spawn_column();
    let deep = |x: i32, z: i32| generator.height_at(x, z) <= sea - 12;
    let at = (0..4000)
        .map(|i| {
            let (ring, step) = (1 + i / 64, i % 64);
            let a = step as f32 * std::f32::consts::TAU / 64.0;
            (sx + (a.cos() * ring as f32 * 16.0) as i32, sz + (a.sin() * ring as f32 * 16.0) as i32)
        })
        .find(|&(x, z)| [(0, 0), (24, 0), (-24, 0), (0, 24), (0, -24)].iter().all(|(dx, dz)| deep(x + dx, z + dz)))
        .expect("open water round spawn");
    let scene = build(device, queue, &textures, &generator, "sea", at).expect("the scene builds");
    let rig = Rig::with_ablations(device, queue, &textures, 1920, 1080, 4, true);
    let modes = [
        Mode::Step(Quality::Balanced, false),
        Mode::Without(WATER_BEFORE_ABLATION),
        Mode::Without(NO_WATER_ABLATION),
    ];
    let eye = scene.west.0;
    // Along the shore both ways, and down into the water off it: the last
    // is the frame most of whose pixels are water.
    let views = [
        ("west", scene.west),
        ("east", scene.east),
        ("down_west", (eye, eye + Vec3::new(-20.0, -14.0, 6.0))),
        ("down_east", (eye, eye + Vec3::new(20.0, -14.0, -6.0))),
    ];
    let (rounds, frames) = (8, 30);
    for (view, camera) in views {
        for mode in modes {
            for _ in 0..10 {
                rig.frame(mode, &scene, camera, 0.5);
                device.poll(wgpu::Maintain::Wait);
            }
        }
        let mut samples: Vec<Vec<f64>> = vec![Vec::new(); modes.len()];
        for _ in 0..rounds {
            for (i, mode) in modes.iter().enumerate() {
                for _ in 0..frames {
                    let started = std::time::Instant::now();
                    rig.frame(*mode, &scene, camera, 0.5);
                    device.poll(wgpu::Maintain::Wait);
                    samples[i].push(started.elapsed().as_secs_f64() * 1000.0);
                }
            }
        }
        let medians: Vec<f64> = samples
            .iter_mut()
            .map(|times| {
                times.sort_by(f64::total_cmp);
                times[times.len() / 2]
            })
            .collect();
        println!(
            "{view:>10}: now {:.3} ms | before {:.3} ms | no water {:.3} ms  =>  water now {:.3}, before {:.3}, added {:+.3} ms",
            medians[0],
            medians[1],
            medians[2],
            medians[0] - medians[2],
            medians[1] - medians[2],
            medians[0] - medians[1],
        );
        if std::env::var("GPU_REPRO_DIR").is_ok() {
            let out = std::env::var("GPU_REPRO_DIR").unwrap();
            for (i, mode) in modes.iter().enumerate() {
                rig.frame(*mode, &scene, camera, 0.5);
                rig.read().save(format!("{out}/cost_{view}_{i}.png")).expect("write png");
            }
        }
    }
}

/// The luminance of an sRGB pixel in levels of 255 -- the encoded
/// value, which is what the eye compares on a screen.
fn screen_luma(pixel: &image::Rgba<u8>) -> f32 {
    0.2126 * f32::from(pixel[0]) + 0.7152 * f32::from(pixel[1]) + 0.0722 * f32::from(pixel[2])
}

/// Where the shadow and night tools look: west along the scene's own
/// camera, and steeply down in front of it at the ground the trees
/// stand on, where a canopy's shadow lies.
fn ground_views(scene: &Scene) -> [(&'static str, (Vec3, Vec3)); 2] {
    let (eye, _) = scene.west;
    [("west", scene.west), ("down", (eye, eye + Vec3::new(-14.0, -16.0, 5.0)))]
}

/// **Shimmer, counted as what changes between frames in which nothing
/// moved.**
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/primitive_client/shots-review/shadow-shimmer \
/// LIGHTING_SCENES=savanna,forest \
///     cargo test -p primitive_client --release --lib \
///     what_the_shadows_do_between_frames -- --ignored --nocapture --test-threads=1
/// ```
///
/// The player's own settings -- High, shadows on, a field of view of
/// ninety, anisotropy sixteen, no occlusion -- a camera that stands
/// still, and a sun that moves at the game's own rate: a 900-second day
/// at sixty frames a second. Between two such frames the true change in
/// the picture is a hair of lambert and a shadow a hundredth of a block
/// longer, which across the edge's own softness is well under a level of
/// 255. So a pixel that changes by three levels or more is the renderer
/// and not the world, and the count of them is the shimmer as a number.
///
/// Each case is drawn three ways: without shadows (the floor the count
/// should come down to), with them, and with them *as if forty
/// kilometres from the world's zero* (`Knobs::world_shift`) -- a texel
/// grid that turns with the sun about some fixed point moves under a
/// player the faster the further from that point they stand.
///
/// Written per case: the first frame, the pair of consecutive frames
/// that changed most (the later frame, and the difference sixteen times
/// over), and a map of how often each pixel changed -- black never,
/// white on every frame. The map is where the shimmer is: an edge that
/// crawls is a thin bright line, a canopy's lace a bright field. Beside
/// them, from the first frames, what the shadow took (`_taken`, four
/// times over) and how much of the shade is deep rather than lace.
#[test]
#[ignore = "a tool: needs a GPU; draws consecutive frames under a moving sun and counts what changed"]
fn what_the_shadows_do_between_frames() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");
    let generator = WorldGen::new(1337);
    let (width, height) = (1280u32, 720u32);
    let rig = Rig::new(device, queue, &textures, width, height, 4);
    rig.knobs.fov_degrees.set(Some(90.0));
    rig.knobs.ambient_occlusion.set(Some(0.0));
    // The game's own schedule for the picture: kept, and retaken when
    // `ShadowCache` says.
    rig.knobs.cached.set(true);
    const DAY_SECONDS: f32 = 900.0;
    const FPS: f32 = 60.0;
    const FRAMES: usize = 90;
    let far = Vec3::new(40_000.0, 0.0, -40_000.0);
    for (name, at) in places(&generator) {
        if name == "cave" {
            continue;
        }
        let Some(scene) = build(device, queue, &textures, &generator, name, at) else {
            continue;
        };
        for (view, camera) in ground_views(&scene) {
            for (when, start) in [("morning", 0.36f32), ("noon", 0.5)] {
                let mut firsts = Vec::new();
                for (label, mode, shift) in [
                    ("plain", Mode::Step(Quality::High, false), Vec3::ZERO),
                    ("shadows", Mode::Step(Quality::High, true), Vec3::ZERO),
                    ("shadows_far", Mode::Step(Quality::High, true), far),
                ] {
                    rig.knobs.world_shift.set(shift);
                    rig.forget_shadows();
                    let mut flips = vec![0u32; (width * height) as usize];
                    let (mut changed_total, mut absolute, mut passes) = (0usize, 0.0f64, 0usize);
                    let mut worst: Option<(usize, usize, image::RgbaImage, image::RgbaImage)> = None;
                    let mut previous: Option<image::RgbaImage> = None;
                    for frame in 0..FRAMES {
                        let t = start + frame as f32 / (DAY_SECONDS * FPS);
                        rig.knobs.clock.set(f64::from(frame as u32) / f64::from(FPS));
                        passes += usize::from(rig.frame(mode, &scene, camera, t).is_some());
                        let shot = rig.read();
                        match previous.take() {
                            None => firsts.push(shot.clone()),
                            Some(before) => {
                                let mut changed = 0usize;
                                for (i, (a, b)) in before.pixels().zip(shot.pixels()).enumerate() {
                                    let d = (screen_luma(a) - screen_luma(b)).abs();
                                    absolute += f64::from(d);
                                    if d >= 3.0 {
                                        changed += 1;
                                        flips[i] += 1;
                                    }
                                }
                                changed_total += changed;
                                if worst.as_ref().is_none_or(|w| changed > w.0) {
                                    worst = Some((changed, frame, before, shot.clone()));
                                }
                            }
                        }
                        previous = Some(shot);
                    }
                    let pairs = (FRAMES - 1) as f64;
                    let stem = format!("{out}/{}_{view}_{when}_{label}", scene.name);
                    let Some((changed, frame, a, b)) = &worst else { continue };
                    image::GrayImage::from_fn(width, height, |x, y| {
                        let d = (screen_luma(a.get_pixel(x, y)) - screen_luma(b.get_pixel(x, y))).abs();
                        image::Luma([(d * 16.0).min(255.0) as u8])
                    })
                    .save(format!("{stem}_worst_diff.png"))
                    .expect("write png");
                    b.save(format!("{stem}_worst_frame.png")).expect("write png");
                    image::GrayImage::from_fn(width, height, |x, y| {
                        let share = f64::from(flips[(y * width + x) as usize]) / pairs;
                        image::Luma([(share * 255.0).min(255.0) as u8])
                    })
                    .save(format!("{stem}_flips.png"))
                    .expect("write png");
                    println!(
                        "{} {view} {when} {label}: {:.0} pixels a frame changed by 3+ levels (worst {changed}, frame {frame}), \
                         mean |change| {:.4}, shadow pass on {passes} of {FRAMES} frames",
                        scene.name,
                        changed_total as f64 / pairs,
                        absolute / (pairs * f64::from(width * height)),
                    );
                }
                let (plain, shadowed) = (&firsts[0], &firsts[1]);
                let stem = format!("{out}/{}_{view}_{when}", scene.name);
                plain.save(format!("{stem}_plain.png")).expect("write png");
                shadowed.save(format!("{stem}_shadows.png")).expect("write png");
                let (mut shaded, mut deep) = (0usize, 0usize);
                let taken = image::GrayImage::from_fn(width, height, |x, y| {
                    let (p, s) = (screen_luma(plain.get_pixel(x, y)), screen_luma(shadowed.get_pixel(x, y)));
                    if p > 20.0 && p - s > 0.1 * p {
                        shaded += 1;
                        deep += usize::from(p - s > 0.45 * p);
                    }
                    image::Luma([((p - s).max(0.0) * 4.0).min(255.0) as u8])
                });
                taken.save(format!("{stem}_taken.png")).expect("write png");
                println!(
                    "{} {view} {when}: {shaded} pixels in shade, {:.1}% of them deep",
                    scene.name,
                    100.0 * deep as f64 / shaded.max(1) as f64
                );
            }
        }
    }
    println!("pictures in {out}");
}

/// **What the shadows cost over ten seconds of play, rather than over
/// one frame drawn again and again.**
///
/// ```text
/// cargo test -p primitive_client --release --lib \
///     what_the_shadows_cost_while_the_world_moves -- --ignored --nocapture --test-threads=1
/// ```
///
/// A frame that takes the shadow picture costs what it always did, and
/// `what_the_lighting_costs` times that frame. What `shadow::ShadowCache`
/// changed is *how many* frames take it, which a still frame repeated
/// cannot show. So this plays a sequence on the savanna: five seconds of
/// walking at 4.3 blocks a second, then five of standing and turning,
/// under a sun moving at the default day's rate, at 1920x1080 with four
/// samples and the player's High step. Four ways, interleaved in rounds
/// after one uncounted warm-up: no shadows; shadows with a new picture on
/// every frame, which is what the game did before the cache; shadows
/// through the cache; and the cache told that something moving is in the
/// world, which retakes the picture thirty times a second.
#[test]
#[ignore = "a tool: needs a GPU; times ten seconds of walking and looking under a moving sun"]
fn what_the_shadows_cost_while_the_world_moves() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");
    let generator = WorldGen::new(1337);
    let place = most(&generator, &[Biome::Savanna], true).expect("a savanna near spawn");
    let scene = build(device, queue, &textures, &generator, "savanna", place).expect("the savanna builds");
    let rig = Rig::new(device, queue, &textures, 1920, 1080, 4);
    rig.knobs.fov_degrees.set(Some(90.0));
    const FPS: f64 = 60.0;
    const FRAMES: u32 = 600;
    let (eye, target) = scene.west;
    let ahead = Vec3::new(target.x - eye.x, 0.0, target.z - eye.z).normalize();
    let camera_at = |frame: u32| -> (Vec3, Vec3) {
        let seconds = f64::from(frame) / FPS;
        let down = Vec3::new(0.0, -3.0, 0.0);
        if seconds < 5.0 {
            let here = eye + ahead * (4.3 * seconds) as f32;
            (here, here + ahead * 20.0 + down)
        } else {
            // Half a radian a second, turning on the spot.
            let here = eye + ahead * 21.5;
            let (sin, cos) = (((seconds - 5.0) * 0.5) as f32).sin_cos();
            let look = Vec3::new(ahead.x * cos - ahead.z * sin, 0.0, ahead.x * sin + ahead.z * cos);
            (here, here + look * 20.0 + down)
        }
    };
    // (what, shadows, kept picture, something moving)
    let ways = [
        ("no shadows", false, false, false),
        ("a new picture every frame", true, false, false),
        ("the kept picture", true, true, false),
        ("the kept picture, something moving", true, true, true),
    ];
    let rounds = 4;
    let mut times = vec![Vec::<f64>::new(); ways.len()];
    let mut passes = vec![0usize; ways.len()];
    for round in 0..=rounds {
        for (i, &(_, shadows, cached, moving)) in ways.iter().enumerate() {
            rig.knobs.cached.set(cached);
            rig.knobs.moving_casters.set(moving);
            rig.forget_shadows();
            for frame in 0..FRAMES {
                let t = 0.36 + (f64::from(frame) / (900.0 * FPS)) as f32;
                rig.knobs.clock.set(f64::from(frame) / FPS);
                let started = std::time::Instant::now();
                let drew = rig.frame(Mode::Step(Quality::High, shadows), &scene, camera_at(frame), t);
                device.poll(wgpu::Maintain::Wait);
                if round > 0 {
                    times[i].push(started.elapsed().as_secs_f64() * 1000.0);
                    passes[i] += usize::from(drew.is_some());
                }
            }
        }
    }
    let seconds = f64::from(rounds * FRAMES) / FPS;
    for (i, (what, ..)) in ways.iter().enumerate() {
        let mean = times[i].iter().sum::<f64>() / times[i].len() as f64;
        let mut sorted = times[i].clone();
        sorted.sort_by(f64::total_cmp);
        println!(
            "{what}: mean {mean:.3} ms, median {:.3}, p90 {:.3}; shadow pass {:.1} times a second",
            sorted[sorted.len() / 2],
            sorted[sorted.len() * 9 / 10],
            passes[i] as f64 / seconds
        );
    }
}

/// The lighting step the shaders in `LIGHTING_BEFORE_DIR` are compiled
/// for: `LIGHTING_BEFORE_STEP`, and Simple when it is unset -- the step
/// the lighting setting's own measurement compared against.
fn before_step() -> Quality {
    match std::env::var("LIGHTING_BEFORE_STEP").as_deref() {
        Ok("balanced") => Quality::Balanced,
        Ok("high") => Quality::High,
        _ => Quality::Simple,
    }
}

/// **The night up close, at the player's settings, before and after.**
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/primitive_client/shots-review/night-corners \
/// LIGHTING_BEFORE_DIR=<a directory holding shader.wgsl and sky.wgsl from before> \
/// LIGHTING_BEFORE_STEP=high LIGHTING_SCENES=savanna,forest \
///     cargo test -p primitive_client --release --lib \
///     what_the_night_looks_like_up_close -- --ignored --nocapture --test-threads=1
/// ```
///
/// A night report cannot be judged from a noon picture, and a night
/// picture cannot be judged at the brightness it is drawn at: midnight
/// is fifteen levels of 255. So each frame is written twice -- as drawn,
/// and four times brighter (`_x4`), which is not what anyone sees and is
/// where the shape of the light can be looked at.
///
/// **The number that decides it is the light on each way a face can
/// look.** Every view is drawn once more under the speck hunt, which
/// paints each face by its direction (`speck_colour`), and the lit
/// frame's mean luminance is taken over each of the six. At night a face
/// looking down should not be lit better than one looking up, nor a wall
/// facing a sun under the hills better than the ground it stands on.
/// Beside that, the frame's mean luminance, which a softer night must not
/// raise, and the mean step between neighbouring pixels -- how hard the
/// edges are, the textures' own detail included.
///
/// Looking west; east, at the faces that look toward where the sun went
/// down; and east and up, at the undersides of the crowns. The player's
/// High step with no occlusion -- occlusion at the default's 0.45 moved
/// the night frames' neighbour step by about one per cent, so it is not
/// what the corners are. With `LIGHTING_BEFORE_DIR` every frame is also
/// drawn through the old shaders, so before and after come out of one
/// binary.
#[test]
#[ignore = "a tool: needs a GPU; draws the night at the player's settings and measures the light on each face"]
fn what_the_night_looks_like_up_close() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");
    let generator = WorldGen::new(1337);
    let (width, height) = (1280u32, 720u32);
    let rig = Rig::new(device, queue, &textures, width, height, 4);
    rig.knobs.fov_degrees.set(Some(90.0));
    rig.knobs.ambient_occlusion.set(Some(0.0));
    const FACES: [&str; 6] = ["top", "bottom", "+X", "-X", "+Z", "-Z"];
    // `speck_colour`'s six, in face-index order; anything blended at an
    // edge, the sky and the clear colour match none of them.
    let face_of = |pixel: &image::Rgba<u8>| -> Option<usize> {
        let bit = |c: u8| if c >= 250 { Some(1u8) } else if c <= 5 { Some(0u8) } else { None };
        match (bit(pixel[0])?, bit(pixel[1])?, bit(pixel[2])?) {
            (1, 0, 0) => Some(0),
            (0, 1, 0) => Some(1),
            (0, 0, 1) => Some(2),
            (1, 1, 0) => Some(3),
            (1, 0, 1) => Some(4),
            (0, 1, 1) => Some(5),
            _ => None,
        }
    };
    let mut modes = vec![Mode::Step(Quality::High, true)];
    if rig.before.is_some() {
        modes.insert(0, Mode::Before(before_step()));
    } else {
        println!("LIGHTING_BEFORE_DIR not set: drawing this build only");
    }
    for (name, at) in places(&generator) {
        if name == "cave" {
            continue;
        }
        let Some(scene) = build(device, queue, &textures, &generator, name, at) else {
            continue;
        };
        let (eye, _) = scene.west;
        let views = [("west", scene.west), ("east", scene.east), ("east_up", (eye, eye + Vec3::new(40.0, 14.0, -8.0)))];
        for (view, camera) in views {
            for (when, t) in [("midnight", 0.0f32), ("after_sunset", 0.77), ("after_dusk", 0.79)] {
                rig.knobs.speck.set(true);
                rig.frame(Mode::Step(Quality::High, false), &scene, camera, t);
                let faces = rig.read();
                rig.knobs.speck.set(false);
                for &mode in &modes {
                    rig.frame(mode, &scene, camera, t);
                    let shot = rig.read();
                    let stem = format!("{out}/night_{}_{view}_{when}_{}", scene.name, mode.name().replace('+', "_"));
                    shot.save(format!("{stem}.png")).expect("write png");
                    image::RgbaImage::from_fn(width, height, |x, y| {
                        let p = shot.get_pixel(x, y);
                        image::Rgba([p[0].saturating_mul(4), p[1].saturating_mul(4), p[2].saturating_mul(4), 255])
                    })
                    .save(format!("{stem}_x4.png"))
                    .expect("write png");
                    let (mut total, mut steps) = (0.0f64, 0.0f64);
                    let mut per_face = [(0.0f64, 0usize); 6];
                    for y in 0..height {
                        for x in 0..width {
                            let here = screen_luma(shot.get_pixel(x, y));
                            total += f64::from(here);
                            if x + 1 < width && y + 1 < height {
                                steps += f64::from((screen_luma(shot.get_pixel(x + 1, y)) - here).abs());
                                steps += f64::from((screen_luma(shot.get_pixel(x, y + 1)) - here).abs());
                            }
                            if let Some(face) = face_of(faces.get_pixel(x, y)) {
                                per_face[face].0 += f64::from(here);
                                per_face[face].1 += 1;
                            }
                        }
                    }
                    let top = per_face[0].0 / per_face[0].1.max(1) as f64;
                    let by_face: Vec<String> = FACES
                        .iter()
                        .zip(per_face)
                        .filter(|(_, (_, count))| *count >= 500)
                        .map(|(face, (sum, count))| {
                            let mean = sum / count as f64;
                            format!("{face} {mean:.1} (x{:.2} of the tops)", mean / top.max(0.01))
                        })
                        .collect();
                    let pixels = f64::from(width * height);
                    println!(
                        "night {} {view} {when} {}: mean luma {:.2}, neighbour step {:.3}; {}",
                        scene.name,
                        mode.name(),
                        total / pixels,
                        steps / (2.0 * pixels),
                        by_face.join(", ")
                    );
                }
            }
        }
    }
    println!("pictures in {out}");
}

/// **A campfire's shadows at midnight, through the real shader.**
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir cargo test -p primitive_client --release --lib \
///     what_a_fire_casts_at_night -- --ignored --nocapture
/// ```
///
/// The report was a picture of a lamp in a dark room with a hard spoke of
/// shadow off every edge, and a camp that had none (`engine::lamp_shadow`).
/// A lit campfire on a stone floor, a pillar three high two cells east of
/// it and a wall five long four cells north, drawn with the shadows off,
/// Hard and Soft. Each shadowed frame is divided by the frame with them off
/// along two lines of floor straight out from the fire at the same
/// distances -- east, past the pillar, and west, past nothing -- so what is
/// printed is the fire's shadow alone: the flood fill and the floor's
/// texture are the same in both frames and divide out. Behind the pillar
/// should come down toward `LAMP_BLOCKED_SHARE`, the open side should stay
/// at one. Every frame is written as drawn and four times brighter (`_x4`),
/// which is where the shape of a night picture can be looked at.
#[test]
#[ignore = "a tool: needs a GPU; writes a campfire and its shadows to GPU_REPRO_DIR"]
fn what_a_fire_casts_at_night() {
    use crate::engine::lamp_shadow;
    use primitive_shared::types::{Chunk, BLOCK_CAMPFIRE_LIT, BLOCK_STONE, CHUNK_VOLUME};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 4).expect("textures load");
    let (width, height) = (1280u32, 720u32);
    let rig = Rig::new(device, queue, &textures, width, height, 4);
    let generator = WorldGen::new(1337);

    let block_at = |x: i32, y: i32, z: i32| match (x, y, z) {
        _ if y < 64 => BLOCK_STONE,
        (24, 64, 24) => BLOCK_CAMPFIRE_LIT,
        (26, 64..=66, 24) => BLOCK_STONE,
        (22..=26, 64..=66, 20) => BLOCK_STONE,
        _ => BLOCK_AIR,
    };
    let mut chunks = ChunkManager::new(64);
    let mut positions = Vec::new();
    for cz in 0..4 {
        for cx in 0..4 {
            let pos = ChunkPos::new(cx, cz);
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    for y in 0..72 {
                        let (wx, wz) = (cx * CHUNK_SIZE_X as i32 + x as i32, cz * CHUNK_SIZE_Z as i32 + z as i32);
                        blocks[Chunk::index(x, y, z)] = block_at(wx, y as i32, wz);
                    }
                }
            }
            chunks.insert(Chunk { pos, blocks });
            positions.push(pos);
        }
    }
    let (arena, meshes) = upload_scene(device, queue, &textures, &generator, &chunks, &positions);
    let scene = Scene { name: "campfire", arena, meshes, origin: Vec3::ZERO, west: (Vec3::ZERO, Vec3::X), east: (Vec3::ZERO, Vec3::X), underground: 0.0, chunks: None };

    // South of the fire and above it, looking down across it to the pillar
    // and the wall.
    let (eye, at) = (Vec3::new(23.5, 70.0, 31.5), Vec3::new(24.5, 64.0, 22.5));
    let volume = lamp_shadow::gather(lamp_shadow::corner_for(eye.as_dvec3()), |gx, gz, y0, column| match chunks.column(gx, gz) {
        Some(cells) => {
            for (dy, slot) in column.iter_mut().enumerate() {
                *slot = cells.block(y0 + dy as i32);
            }
        }
        None => column.fill(BLOCK_AIR),
    });
    println!("the volume holds {} fire(s)", volume.lamps.len());
    *rig.knobs.lamps.borrow_mut() = Some(volume);

    let view_proj = glam::Mat4::perspective_rh(70f32.to_radians(), width as f32 / height as f32, 0.1, 1000.0)
        * glam::Mat4::look_at_rh(eye, at, Vec3::Y);
    // The mean brightness of the five-by-five pixels round where a point
    // lands, or `None` off the picture.
    let luma_at = |shot: &image::RgbaImage, p: Vec3| -> Option<f32> {
        let clip = view_proj * p.extend(1.0);
        let ndc = clip.truncate() / clip.w;
        let (x, y) = ((ndc.x * 0.5 + 0.5) * width as f32, (0.5 - ndc.y * 0.5) * height as f32);
        if clip.w <= 0.0 || !(2.0..width as f32 - 2.0).contains(&x) || !(2.0..height as f32 - 2.0).contains(&y) {
            return None;
        }
        let (x, y) = (x as u32, y as u32);
        let mut sum = 0.0;
        for dy in 0..5 {
            for dx in 0..5 {
                sum += screen_luma(shot.get_pixel(x + dx - 2, y + dy - 2));
            }
        }
        Some(sum / 25.0)
    };
    let brighter = |shot: &image::RgbaImage| {
        image::RgbaImage::from_fn(shot.width(), shot.height(), |x, y| {
            image::Rgba(shot.get_pixel(x, y).0.map(|c| c.saturating_mul(4)))
        })
    };

    let mut off: Option<image::RgbaImage> = None;
    for (name, mode, hard) in [
        ("off", Mode::Step(Quality::High, false), false),
        ("hard", Mode::Step(Quality::High, true), true),
        ("soft", Mode::Step(Quality::High, true), false),
    ] {
        rig.knobs.hard_shadows.set(hard);
        rig.frame(mode, &scene, (eye, at), 0.0);
        let shot = rig.read();
        shot.save(format!("{out}/campfire_{name}.png")).expect("write png");
        brighter(&shot).save(format!("{out}/campfire_{name}_x4.png")).expect("write png");
        let Some(plain) = off.as_ref() else {
            off = Some(shot);
            continue;
        };
        for cells in [3.0f32, 4.0, 5.0, 6.0] {
            let share = |p: Vec3| Some(luma_at(&shot, p)? / luma_at(plain, p)?.max(1.0));
            let (behind, open) = (
                share(Vec3::new(24.5 + cells, 64.001, 24.5)),
                share(Vec3::new(24.5 - cells, 64.001, 24.5)),
            );
            let text = |s: Option<f32>| s.map_or("off the picture".to_string(), |s| format!("x{s:.2}"));
            println!("  {name}: {cells} cells out, behind the pillar {}, the open side {}", text(behind), text(open));
        }
    }
}

/// **What each step of the fires' shadows row costs**, on a camp with
/// more hearths in it than the shader will look at.
///
/// ```text
/// cargo test -p primitive_client --release --lib \
///     what_the_fires_shadows_cost -- --ignored --nocapture
/// ```
///
/// The row is a *count* -- how many of the nearest fires are handed to
/// the shader (`lamp_shadow::FireShadows`) -- and the shader pays for it
/// on every lit fragment, so the scene has to be one where a lot of the
/// screen is lit by fire: a stone floor at midnight with forty-nine
/// hearths on it in a grid and pillars between them to cast. The eye is
/// low and among them, which is where a player sits.
///
/// What it answered on a GTX 1050 Ti at 1920x1080 with four samples --
/// a deliberately worst case, and read as one:
///
/// ```text
///              fires    hard      over OFF     soft      over OFF
/// OFF          0        2.131                  2.033
/// ONE          1        4.201     +2.07        8.563     +6.53
/// A FEW        4        5.567     +3.44       13.442    +11.41
/// ALL          16       7.984     +5.85       18.039    +16.01
/// ```
///
/// Sixteen fires are under three times the cost of one, not sixteen,
/// because a fire that cannot beat one already seen is never walked to
/// (`lamp_visibility`); and the Soft edge is four rays, which is where
/// its fourfold slope comes from.
///
/// Four rows at the Hard edge and four at the Soft, because a Soft ray
/// is four rays (`lamp_visibility`) and the row's cost is therefore
/// about four times as steep there. `off` is the floor: with no fire
/// handed over, a night frame has no reason to be in the shadowed
/// pipelines at all (`render`, `lamps_lit`), which is the step's real
/// saving and the reason it is not merely "one fewer loop".
///
/// Wall clock rather than the GPU timer, as `where_the_shadows_spend_the_frame`
/// does it and for its reason: the median of several hundred frames on a
/// still scene is steadier than a timestamp pair, and every row here is
/// the same scene from the same camera with one number changed.
#[test]
#[ignore = "a tool: needs a GPU; prices each step of the fires' shadows row"]
fn what_the_fires_shadows_cost() {
    use crate::engine::lamp_shadow::{self, FireShadows};
    use primitive_shared::types::{Chunk, BLOCK_CAMPFIRE_LIT, BLOCK_STONE, CHUNK_VOLUME};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 4).expect("textures load");
    let (width, height) = (1920u32, 1080u32);
    let rig = Rig::new(device, queue, &textures, width, height, 4);
    let generator = WorldGen::new(1337);

    // A hearth every five blocks over a stone floor, with a pillar
    // between each pair: twenty-four fires, half again what the shader
    // will ever look at, so that the steps really are choosing.
    // Seven by seven of them, which is what a step of five over
    // thirty-one blocks comes to.
    let block_at = |x: i32, y: i32, z: i32| {
        let camp = (10..=40).contains(&x) && (10..=40).contains(&z);
        match (x, y, z) {
            _ if y < 64 => BLOCK_STONE,
            _ if camp && y == 64 && x % 5 == 0 && z % 5 == 0 => BLOCK_CAMPFIRE_LIT,
            _ if camp && (64..=66).contains(&y) && x % 5 == 2 && z % 5 == 2 => BLOCK_STONE,
            _ => BLOCK_AIR,
        }
    };
    let mut chunks = ChunkManager::new(64);
    let mut positions = Vec::new();
    for cz in 0..4 {
        for cx in 0..4 {
            let pos = ChunkPos::new(cx, cz);
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    for y in 0..72 {
                        let (wx, wz) = (cx * CHUNK_SIZE_X as i32 + x as i32, cz * CHUNK_SIZE_Z as i32 + z as i32);
                        blocks[Chunk::index(x, y, z)] = block_at(wx, y as i32, wz);
                    }
                }
            }
            chunks.insert(Chunk { pos, blocks });
            positions.push(pos);
        }
    }
    let (arena, meshes) = upload_scene(device, queue, &textures, &generator, &chunks, &positions);
    let scene = Scene { name: "camp", arena, meshes, origin: Vec3::ZERO, west: (Vec3::ZERO, Vec3::X), east: (Vec3::ZERO, Vec3::X), underground: 0.0, chunks: None };
    let (eye, at) = (Vec3::new(25.5, 66.0, 34.0), Vec3::new(25.5, 64.5, 18.0));
    let volume = lamp_shadow::gather(lamp_shadow::corner_for(eye.as_dvec3()), |gx, gz, y0, column| match chunks.column(gx, gz) {
        Some(cells) => {
            for (dy, slot) in column.iter_mut().enumerate() {
                *slot = cells.block(y0 + dy as i32);
            }
        }
        None => column.fill(BLOCK_AIR),
    });
    println!("the volume holds {} fire(s); {width}x{height}, four samples, midnight", volume.lamps.len());
    *rig.knobs.lamps.borrow_mut() = Some(volume);

    let (rounds, frames) = (6, 40);
    for hard in [true, false] {
        rig.knobs.hard_shadows.set(hard);
        let mut floor = 0.0f64;
        for step in FireShadows::ALL {
            rig.knobs.fires.set(step);
            rig.knobs.cached.set(true);
            rig.forget_shadows();
            // The warm-up fills the kept shadow picture, so none of the
            // timed frames is the one that takes it -- the game's own
            // frames do not take it either (`ShadowCache`).
            for _ in 0..10 {
                rig.knobs.clock.set(0.0);
                rig.frame(Mode::Step(Quality::High, true), &scene, (eye, at), 0.0);
                device.poll(wgpu::Maintain::Wait);
            }
            let mut times = Vec::new();
            for round in 0..rounds {
                for frame in 0..frames {
                    rig.knobs.clock.set(f64::from(round * frames + frame) / 60.0);
                    let started = std::time::Instant::now();
                    rig.frame(Mode::Step(Quality::High, true), &scene, (eye, at), 0.0);
                    device.poll(wgpu::Maintain::Wait);
                    times.push(started.elapsed().as_secs_f64() * 1000.0);
                }
            }
            times.sort_by(f64::total_cmp);
            let median = times[times.len() / 2];
            if step == FireShadows::Off {
                floor = median;
            }
            println!(
                "{} {step:?} ({} fires): {median:.3} ms (p90 {:.3}), over OFF {:+.3} ms",
                if hard { "hard" } else { "soft" },
                step.lamps(),
                times[times.len() * 9 / 10],
                median - floor,
            );
        }
    }
    rig.knobs.fires.set(FireShadows::All);
    rig.knobs.cached.set(false);
}

/// **The night under each phase of the moon, and the moon itself.**
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir cargo test -p primitive_client --release --lib \
///     what_the_moon_looks_like -- --ignored --nocapture
/// ```
///
/// "Сделай фазы луны" (`primitive_shared::moon`). At midnight on four days
/// of a world's first month -- waxing gibbous, full, waning gibbous, new --
/// the savanna scene is drawn twice: once looking up at where the moon is,
/// to see that its lit side faces the sun below the horizon and its shape
/// is the phase, and once over the ground, whose mean brightness is printed
/// with the moonlight: how much darker the moonless night is than the full.
/// The ground frame is written four times brighter too (`_x4`), which is
/// where a night picture's shape can be looked at.
#[test]
#[ignore = "a tool: needs a GPU; writes the night under each phase of the moon to GPU_REPRO_DIR"]
fn what_the_moon_looks_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 4).expect("textures load");
    let generator = WorldGen::new(1337);
    let rig = Rig::new(device, queue, &textures, 1280, 720, 4);
    // The owner's field of view, and a mid-northern latitude, so the
    // moon is the size a player sees it and the stars turn as they do
    // in most of a planet's land.
    rig.knobs.fov_degrees.set(Some(95.0));
    rig.knobs.latitude.set(Some(45.0));
    textures.clouds().paint_stars(queue, 1337);
    let Some((name, at)) = places(&generator).into_iter().next() else {
        println!("no scene to draw the night over");
        return;
    };
    let Some(scene) = build(device, queue, &textures, &generator, name, at) else {
        println!("the {name} scene did not build");
        return;
    };
    let brighter = |shot: &image::RgbaImage| {
        image::RgbaImage::from_fn(shot.width(), shot.height(), |x, y| image::Rgba(shot.get_pixel(x, y).0.map(|c| c.saturating_mul(4))))
    };
    for (label, days) in [("waxing_gibbous", 0.0f32), ("full", 1.0), ("waning_gibbous", 2.0), ("new", 5.0)] {
        rig.knobs.moon_days.set(Some(days));
        let mut sky = crate::engine::sky::Sky::new(0.0, 900.0);
        sky.on_time_sync(0.0, days);
        let eye = scene.west.0;
        let to_moon = -sky.moon_direction();
        rig.frame(Mode::Step(Quality::High, false), &scene, (eye, eye + to_moon * 10.0), 0.0);
        rig.read().save(format!("{out}/moon_{label}_sky.png")).expect("write png");
        // Over the ground, and a little up, so the sky the moon is in is
        // in the same picture as the ground it lights.
        let (from, toward) = scene.west;
        let toward = from + (toward - from).normalize() + Vec3::new(0.0, 0.18, 0.0);
        rig.frame(Mode::Step(Quality::High, false), &scene, (from, toward), 0.0);
        let ground = rig.read();
        ground.save(format!("{out}/moon_{label}_ground.png")).expect("write png");
        brighter(&ground).save(format!("{out}/moon_{label}_ground_x4.png")).expect("write png");
        println!(
            "{label} (day {days}): lit {:.2}, moon {:.2} up, moonlight {:.2}, floor x{:.2}, ground luma {:.1}",
            primitive_shared::moon::illumination(days),
            to_moon.y,
            sky.moonlight(),
            sky.night_floor(),
            tone(&ground).0
        );
    }
    rig.knobs.moon_days.set(None);
    rig.knobs.fov_degrees.set(None);
    rig.knobs.latitude.set(None);
    println!("pictures in {out}");
}

/// The moment within half a day of `day` at which the moon stands
/// highest with the sun at least `sun_below` under the horizon (as a
/// sine), or, when it is never up in the dark -- the new moon -- the
/// moment it is highest at all. As the hour, and the sky at it.
fn best_hour_for_the_moon(day: f32, sun_below: f32) -> (f32, crate::engine::sky::Sky) {
    let sky_at = |when: f32| {
        let mut sky = crate::engine::sky::Sky::new(when.rem_euclid(1.0), 900.0);
        sky.on_time_sync(when.rem_euclid(1.0), when);
        sky
    };
    let hours = (0..400).map(|i| day - 0.5 + i as f32 / 400.0);
    let in_the_dark = hours
        .clone()
        .filter(|&h| sky_at(h).sun_elevation() < -sun_below)
        .max_by(|&a, &b| (-sky_at(a).moon_direction().y).total_cmp(&-sky_at(b).moon_direction().y))
        .filter(|&h| -sky_at(h).moon_direction().y > 0.05);
    let hour = in_the_dark.unwrap_or_else(|| {
        hours.max_by(|&a, &b| (-sky_at(a).moon_direction().y).total_cmp(&-sky_at(b).moon_direction().y)).unwrap_or(0.0)
    });
    (hour.rem_euclid(1.0), sky_at(hour))
}

/// **The moon through a month, through the sky shader.**
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir cargo test -p primitive_client --lib \
///     what_the_moon_looks_like_through_a_month -- --ignored --nocapture
/// ```
///
/// "Сделай нормальную луну с фазами." The eight nights of a month from
/// the new moon, each drawn at the moment of that night the moon stands
/// highest with the sun nine degrees down -- the way a player would find
/// it -- through a narrow lens so its sixteen pixels are big, in one row:
/// `moon_month.png`. The first is the new moon, and shows the sky it is
/// not in. For each, the share of the face the picture lights is printed
/// beside the share the month says (`moon::illumination`), counted off
/// the picture as pixels brighter than any earthshine.
///
/// **One a night and not sixteen steps.** The first strip took the
/// month in half days, and every other moon in it was a pale disc in a
/// daylit sky: half the phases are only up in the dark at one end of a
/// night or the other, and a step of half a day lands on the wrong end.
#[test]
#[ignore = "a tool: needs a GPU; writes the moon through a month to GPU_REPRO_DIR"]
fn what_the_moon_looks_like_through_a_month() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 4).expect("textures load");
    textures.clouds().paint_stars(queue, 1337);
    let side = 320u32;
    let rig = Rig::new(device, queue, &textures, side, side, 1);
    rig.knobs.fov_degrees.set(Some(9.0));
    rig.knobs.cloudiness.set(Some(-1.0));
    rig.knobs.latitude.set(Some(45.0));
    let scene = bare_sky(device);
    let mut strip = image::RgbaImage::new(side * 8, side);
    for k in 0..8u32 {
        // Day 5 is the new moon (`moon::START`); a month is eight days.
        let day = 5.0 + k as f32;
        let (hour, sky) = best_hour_for_the_moon(day, 0.15);
        rig.knobs.moon_days.set(Some(sky.world_days()));
        let to_moon = -sky.moon_direction();
        rig.frame(Mode::Step(Quality::High, false), &scene, (Vec3::ZERO, to_moon * 10.0), hour);
        let shot = rig.read();
        // The lit share, off the picture: the disc is every pixel
        // brighter than the sky round it, and lit is brighter than any
        // earthshine. Only meaningful where the moon is up in the dark.
        let luma = |p: &image::Rgba<u8>| 0.2126 * f32::from(p.0[0]) + 0.7152 * f32::from(p.0[1]) + 0.0722 * f32::from(p.0[2]);
        let corner = luma(shot.get_pixel(2, 2));
        let (mut disc, mut lit) = (0u32, 0u32);
        for p in shot.pixels() {
            let l = luma(p);
            if l > corner + 6.0 {
                disc += 1;
            }
            if l > corner + 70.0 {
                lit += 1;
            }
        }
        let wanted = primitive_shared::moon::illumination(sky.world_days());
        println!(
            "{k:2}: day {:.2} hour {hour:.3}, moon {:.0} deg up, sun {:.0} deg: month says {wanted:.2} lit, picture {:.2} ({lit}/{disc}), shader's mirror {:.2}",
            sky.world_days(),
            to_moon.y.asin().to_degrees(),
            sky.sun_elevation().asin().to_degrees(),
            lit as f32 / disc.max(1) as f32,
            crate::engine::moon_face::lit_share(&crate::engine::moon_face::face(to_moon, sky.moon_light())),
        );
        let (ox, oy) = (k * side, 0);
        for (x, y, p) in shot.enumerate_pixels() {
            strip.put_pixel(ox + x, oy + y, *p);
        }
    }
    strip.save(format!("{out}/moon_month.png")).expect("write png");
    rig.knobs.moon_days.set(None);
    println!("pictures in {out}");
}

/// **Two worlds' night skies, at the same hour from the same place.**
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir cargo test -p primitive_client --lib \
///     what_two_worlds_night_skies_look_like -- --ignored --nocapture
/// ```
///
/// "Сделай привязку звёзд на небе к зерну мира." Midnight of the new
/// moon (day 5) with no cloud, at latitude 45, through the owner's
/// ninety-five degrees at 1920x1080: looking north and up, where the
/// pole star is half way up the sky with its pointer, and looking south
/// and up, where the band crosses. Once for seed 1337 and once for 2024
/// (`night_<seed>_north.png`, `..._south.png`), and the pole at latitude
/// 10 and 70 for the first seed, to see it stand at the latitude.
#[test]
#[ignore = "a tool: needs a GPU; writes two seeds' night skies to GPU_REPRO_DIR"]
fn what_two_worlds_night_skies_look_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 4).expect("textures load");
    let rig = Rig::new(device, queue, &textures, 1920, 1080, 1);
    rig.knobs.fov_degrees.set(Some(95.0));
    rig.knobs.cloudiness.set(Some(-1.0));
    rig.knobs.moon_days.set(Some(5.0));
    let scene = bare_sky(device);
    let north = Vec3::new(0.0, 0.62, -1.0);
    let south = Vec3::new(0.0, 0.62, 1.0);
    for seed in [1337u32, 2024] {
        textures.clouds().paint_stars(queue, seed);
        for (latitude, toward, label) in [(45.0f32, north, "north"), (45.0, south, "south"), (10.0, Vec3::new(0.0, 0.25, -1.0), "north_lat10"), (70.0, Vec3::new(0.0, 1.6, -1.0), "north_lat70")] {
            if seed != 1337 && latitude != 45.0 {
                continue;
            }
            rig.knobs.latitude.set(Some(latitude));
            rig.frame(Mode::Step(Quality::High, false), &scene, (Vec3::ZERO, toward * 10.0), 0.0);
            rig.read().save(format!("{out}/night_{seed}_{label}.png")).expect("write png");
        }
    }
    rig.knobs.latitude.set(None);
    rig.knobs.moon_days.set(None);
    println!("pictures in {out}");
}

/// **The stars where the sky's cube folds**, the owner's «на скринах я могу
/// увидеть прям угол скайбокса», and the band close up, his «полоса
/// галактики слегка с шумом серым».
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir cargo test -p primitive_client --lib \
///     what_the_stars_look_like_where_the_cube_folds -- --ignored --nocapture
/// ```
///
/// Seed 1337 at latitude 45, 1920x1080 at 70 degrees, a moonless midnight:
/// looking straight at the middle of a face of the star picture
/// (`stars_face.png`), at the middle of one of its edges (`stars_edge.png`)
/// and at one of its corners (`stars_corner.png`) -- each the one standing
/// highest over this player's horizon, found through the sky's own frame
/// (`Sky::star_uniform`) -- and the milky band at its highest
/// (`band.png`). Every one with a crop of its middle at three times
/// (`*_x3.png`), nearest-neighbour, where a stretched star or a grain of
/// grey shows as what it is. Run on both sides of a change: the seats are
/// the sky's, so the same file name is the same patch of sky.
#[test]
#[ignore = "a tool: needs a GPU; writes the stars at a cube face, edge and corner, and the band, to GPU_REPRO_DIR"]
fn what_the_stars_look_like_where_the_cube_folds() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 4).expect("textures load");
    let (width, height) = (1920u32, 1080u32);
    let rig = Rig::new(device, queue, &textures, width, height, 1);
    let scene = bare_sky(device);
    for (name, look) in where_the_cube_folds(&rig, queue, &textures) {
        println!("{name}: looking at {look:?}");
        rig.frame(Mode::Step(Quality::High, false), &scene, (Vec3::ZERO, look * 10.0), 0.0);
        let picture = rig.read();
        picture.save(format!("{out}/{name}.png")).expect("write png");
        let (cw, ch) = (width / 6, height / 6);
        let crop = image::imageops::crop_imm(&picture, (width - cw) / 2, (height - ch) / 2, cw, ch).to_image();
        image::imageops::resize(&crop, cw * 3, ch * 3, image::imageops::FilterType::Nearest)
            .save(format!("{out}/{name}_x3.png"))
            .expect("write png");
        if name.starts_with("stars") {
            let shapes = star_shapes(&picture);
            println!("  {} stars measured, median aspect {:.2}", shapes.len(), shapes.get(shapes.len() / 2).copied().unwrap_or(0.0));
        }
    }
    rig.knobs.latitude.set(None);
    rig.knobs.moon_days.set(None);
    println!("pictures in {out}");
}

/// **A star is as round at a corner of the sky's cube as at the middle of
/// one of its faces.** The stars are painted on the six faces of a cube,
/// and a cube face is not equal-angle: toward its corner a cell is
/// squeezed to under half its width and sheared along the diagonal. While
/// the cell was the star, every star there was a slanted parallelogram --
/// the owner's «прям угол скайбокса». Measured as the picture says it: each
/// star's footprint, weighted by its light, has an aspect (the square root
/// of its two second moments' ratio), and the middle one of a seat's stars
/// is held near round at both seats.
#[test]
fn a_star_is_as_round_at_a_cube_corner_as_at_a_face_s_middle() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 4).expect("textures load");
    let rig = Rig::new(device, queue, &textures, 1920, 1080, 1);
    let scene = bare_sky(device);
    let mut middle = Vec::new();
    for (name, look) in where_the_cube_folds(&rig, queue, &textures) {
        if name != "stars_face" && name != "stars_corner" {
            continue;
        }
        rig.frame(Mode::Step(Quality::High, false), &scene, (Vec3::ZERO, look * 10.0), 0.0);
        let shapes = star_shapes(&rig.read());
        assert!(shapes.len() >= 8, "{name}: only {} stars big enough to measure", shapes.len());
        let median = shapes[shapes.len() / 2];
        println!("{name}: {} stars, median aspect {median:.2}", shapes.len());
        assert!(median < 1.25, "{name}: the middle star is {median:.2} times as long as it is wide");
        middle.push(median);
    }
    rig.knobs.latitude.set(None);
    rig.knobs.moon_days.set(None);
    assert!((middle[1] - middle[0]).abs() < 0.15, "a star is {:.2} long at a face's middle and {:.2} at its corner", middle[0], middle[1]);
}

/// The seats of `what_the_stars_look_like_where_the_cube_folds`, with the
/// rig set for them: seed 1337, latitude 45, 70 degrees, a clear midnight
/// at the darkest moon of the month. Each seat is a direction of the sky's
/// own frame -- a face's middle, an edge's, a corner, the band -- taken to
/// the world through the frame's rows (`Sky::star_uniform`), the one of
/// its kind standing highest.
fn where_the_cube_folds(rig: &Rig, queue: &wgpu::Queue, textures: &TextureManager) -> Vec<(&'static str, Vec3)> {
    rig.knobs.fov_degrees.set(Some(70.0));
    rig.knobs.cloudiness.set(Some(-1.0));
    rig.knobs.latitude.set(Some(45.0));
    textures.clouds().paint_stars(queue, 1337);
    let rows_on = |days: f32| {
        let mut sky = crate::engine::sky::Sky::new(0.0, 900.0);
        sky.on_time_sync(0.0, days);
        sky.star_uniform(Some(45.0))
    };
    let days = (0..60).map(|d| d as f32 * 0.5).min_by(|a, b| rows_on(*a)[0][3].total_cmp(&rows_on(*b)[0][3])).unwrap_or(0.0);
    rig.knobs.moon_days.set(Some(days));
    let rows = rows_on(days);
    println!("moon day {days}, moonlight {:.3}", rows[0][3]);
    // The sky's frame turns a world direction into the sky's by its rows,
    // so its columns turn one back.
    let to_world = |s: Vec3| {
        (Vec3::from_slice(&rows[0][..3]) * s.x + Vec3::from_slice(&rows[1][..3]) * s.y + Vec3::from_slice(&rows[2][..3]) * s.z).normalize()
    };
    let highest = |candidates: Vec<Vec3>| candidates.into_iter().map(to_world).max_by(|a, b| a.y.total_cmp(&b.y)).expect("candidates");
    let signs = [-1.0f32, 1.0];
    let faces: Vec<Vec3> = [Vec3::X, Vec3::Y, Vec3::Z].iter().flat_map(|&a| signs.map(|s| a * s)).collect();
    let mut edges = Vec::new();
    for (a, b) in [(Vec3::X, Vec3::Y), (Vec3::Y, Vec3::Z), (Vec3::X, Vec3::Z)] {
        for s in signs {
            for t in signs {
                edges.push(a * s + b * t);
            }
        }
    }
    let corners: Vec<Vec3> = signs.iter().flat_map(|&x| signs.iter().flat_map(move |&y| signs.map(|z| Vec3::new(x, y, z)))).collect();
    let field = crate::engine::stars::StarField::generate(1337);
    let (e1, e2) = (field.band_normal.any_orthonormal_vector(), field.band_normal.cross(field.band_normal.any_orthonormal_vector()));
    let band: Vec<Vec3> = (0..128).map(|i| {
        let a = i as f32 / 128.0 * std::f32::consts::TAU;
        e1 * a.cos() + e2 * a.sin()
    }).collect();
    vec![("stars_face", highest(faces)), ("stars_edge", highest(edges)), ("stars_corner", highest(corners)), ("band", highest(band))]
}

/// The shapes of the stars in the middle half of a night picture: for each
/// patch of pixels standing clear of the sky round it, five pixels or
/// more, the square root of the ratio of its two second moments, weighted
/// by how much light each pixel adds. One for a round star, about 1.7 for
/// a rhombus of sixty degrees, which is what a cell at a cube's corner
/// was. Sorted, so the middle one is the median.
fn star_shapes(picture: &image::RgbaImage) -> Vec<f32> {
    let (w, h) = picture.dimensions();
    let lum = |x: u32, y: u32| {
        let p = picture.get_pixel(x, y);
        (f32::from(p[0]) + f32::from(p[1]) + f32::from(p[2])) / 3.0
    };
    let (x0, y0, x1, y1) = (w / 4, h / 4, w * 3 / 4, h * 3 / 4);
    let mut all: Vec<f32> = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).map(|(x, y)| lum(x, y)).collect();
    all.sort_by(f32::total_cmp);
    let floor = all[all.len() / 2];
    let lit = |x: u32, y: u32| lum(x, y) > floor + 12.0;
    let mut seen = vec![false; (w * h) as usize];
    let mut shapes = Vec::new();
    for y in y0..y1 {
        for x in x0..x1 {
            if seen[(y * w + x) as usize] || !lit(x, y) {
                continue;
            }
            let mut patch = Vec::new();
            let mut stack = vec![(x, y)];
            seen[(y * w + x) as usize] = true;
            let mut edge = false;
            while let Some((px, py)) = stack.pop() {
                patch.push((px, py));
                for (nx, ny) in [(px.wrapping_sub(1), py), (px + 1, py), (px, py.wrapping_sub(1)), (px, py + 1)] {
                    if nx < x0 || ny < y0 || nx >= x1 || ny >= y1 {
                        edge = true;
                        continue;
                    }
                    if !seen[(ny * w + nx) as usize] && lit(nx, ny) {
                        seen[(ny * w + nx) as usize] = true;
                        stack.push((nx, ny));
                    }
                }
            }
            if edge || patch.len() < 5 || patch.len() > 80 {
                continue;
            }
            let weight = |&(px, py): &(u32, u32)| lum(px, py) - floor;
            let total: f32 = patch.iter().map(weight).sum();
            let (mx, my) = patch.iter().fold((0.0, 0.0), |(sx, sy), p| (sx + p.0 as f32 * weight(p), sy + p.1 as f32 * weight(p)));
            let (mx, my) = (mx / total, my / total);
            let (mut xx, mut yy, mut xy) = (0.0f32, 0.0f32, 0.0f32);
            for p in &patch {
                let (dx, dy, k) = (p.0 as f32 - mx, p.1 as f32 - my, weight(p) / total);
                xx += dx * dx * k;
                yy += dy * dy * k;
                xy += dx * dy * k;
            }
            let (mean, spread) = ((xx + yy) / 2.0, (((xx - yy) / 2.0).powi(2) + xy * xy).sqrt());
            shapes.push(((mean + spread) / (mean - spread).max(1e-4)).sqrt());
        }
    }
    shapes.sort_by(f32::total_cmp);
    shapes
}

/// **A shooting star crossing the sky, frame by frame**, the owner's
/// "редкие падающие кометы".
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir cargo test -p primitive_client --lib \
///     what_a_shooting_star_looks_like -- --ignored --nocapture
/// ```
///
/// The night of `what_two_worlds_night_skies_look_like`, looking up and
/// south. The star is put in by hand (`Knobs::meteor`), the first of the
/// shader's ids that falls inside the view, and drawn at five points of its
/// fall (`meteor_<id>_<progress>.png`) beside the same sky without it
/// (`meteor_none.png`); the count of changed pixels says it was drawn.
#[test]
#[ignore = "a tool: needs a GPU; writes a shooting star's fall to GPU_REPRO_DIR"]
fn what_a_shooting_star_looks_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 4).expect("textures load");
    let rig = Rig::new(device, queue, &textures, 1920, 1080, 1);
    rig.knobs.fov_degrees.set(Some(95.0));
    rig.knobs.cloudiness.set(Some(-1.0));
    rig.knobs.moon_days.set(Some(5.0));
    rig.knobs.latitude.set(Some(45.0));
    let scene = bare_sky(device);
    textures.clouds().paint_stars(queue, 1337);
    let view = (Vec3::ZERO, Vec3::new(0.0, 1.4, 1.0) * 10.0);
    let draw = |meteor: Option<(f32, u32)>| {
        rig.knobs.meteor.set(meteor);
        rig.frame(Mode::Step(Quality::High, false), &scene, view, 0.0);
        rig.read()
    };
    // Progress nought, which is "none": not `None`, which would leave the
    // clock's own shooting star in, if day 5 happens to have one.
    let none = draw(Some((0.0, 0)));
    none.save(format!("{out}/meteor_none.png")).expect("write png");
    let changed = |a: &image::RgbaImage, b: &image::RgbaImage| a.pixels().zip(b.pixels()).filter(|(p, q)| p != q).count();
    let mut shown = 0;
    for id in 1..200u32 {
        let middle = draw(Some((0.5, id)));
        if changed(&middle, &none) < 20 {
            continue;
        }
        for progress in [0.1f32, 0.3, 0.5, 0.7, 0.9] {
            let picture = draw(Some((progress, id)));
            println!("  meteor {id} at {progress}: {} pixels changed", changed(&picture, &none));
            picture.save(format!("{out}/meteor_{id}_{progress}.png")).expect("write png");
        }
        shown += 1;
        if shown == 2 {
            break;
        }
    }
    assert!(shown > 0, "no shooting star of two hundred fell inside the view");
    rig.knobs.meteor.set(None);
    rig.knobs.latitude.set(None);
    rig.knobs.moon_days.set(None);
    println!("pictures in {out}");
}

/// An empty scene: no ground at all, so a frame is the sky and nothing
/// else -- what the night-sky tools look at and time.
fn bare_sky(device: &wgpu::Device) -> Scene {
    Scene {
        name: "bare sky",
        arena: crate::engine::arena::Arena::new(device, std::mem::size_of::<Vertex>() as u64),
        meshes: HashMap::new(),
        origin: Vec3::new(0.0, 64.0, 0.0),
        west: (Vec3::ZERO, Vec3::NEG_X),
        east: (Vec3::ZERO, Vec3::X),
        underground: 0.0,
        chunks: None,
    }
}

/// **What the sky pass costs at night, by day, and looking at the moon.**
///
/// ```text
/// cargo test -p primitive_client --lib what_the_night_sky_costs -- --ignored --nocapture
/// ```
///
/// Written before the moon was drawn as a picture and the stars were
/// taken from the world's seed, and run on both sides of that change:
/// the same three views, 1920x1080, the sky drawn full size (the
/// owner's `sky_scale = 1`), twenty draws a submission so the pass and
/// not the submission is what the clock sees, the median of a hundred
/// and fifty. A debug build of the test is fine -- the CPU only waits.
///
/// What it said, before and after, on the development machine:
///
/// ```text
///                              before    after
/// midnight, looking up         0.629     0.709 ms
/// midnight, the horizon        0.527     0.577
/// midnight, at the full moon   0.634     0.713
/// noon, looking up             0.630     0.605
/// ```
///
/// The night pays for one fetch a pixel and three dot products, about
/// eight hundredths of a millisecond at full size, a ninth of that at
/// the default `sky_scale` of 3. The day got cheaper: the fetch is
/// skipped by day, where the old hash was taken on every pixel and
/// multiplied by nought.
#[test]
#[ignore = "a tool: needs a GPU; prints what one full-screen sky pass costs"]
fn what_the_night_sky_costs() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 4).expect("textures load");
    let rig = Rig::new(device, queue, &textures, 1920, 1080, 1);
    let scene = bare_sky(device);
    let step = rig.steps.iter().find(|s| s.quality == Quality::High).expect("the High step is built");
    const DRAWS: u32 = 20;
    for (label, time, days, look) in [
        ("midnight, looking up", 0.0f32, 3.0f32, Vec3::new(0.3, 1.0, -0.4)),
        ("midnight, the horizon", 0.0, 3.0, Vec3::new(1.0, 0.15, 0.0)),
        ("midnight, at the full moon", 0.0, 1.0, Vec3::ZERO),
        ("noon, looking up", 0.5, 3.0, Vec3::new(0.3, 1.0, -0.4)),
    ] {
        rig.knobs.moon_days.set(Some(days));
        let mut sky = crate::engine::sky::Sky::new(time, 900.0);
        sky.on_time_sync(time, days);
        let look = if look == Vec3::ZERO { -sky.moon_direction() } else { look.normalize() };
        rig.frame(Mode::Step(Quality::High, false), &scene, (Vec3::ZERO, look * 10.0), time);
        device.poll(wgpu::Maintain::Wait);
        let mut times = Vec::new();
        for _ in 0..150 {
            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("sky timing"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &rig.target_view,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &rig.depth_view,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                pass.set_pipeline(&step.look.sky);
                pass.set_bind_group(0, &rig.globals_bind, &[]);
                pass.set_bind_group(1, &rig.cloud_bind, &[]);
                for _ in 0..DRAWS {
                    pass.draw(0..3, 0..1);
                }
            }
            let started = std::time::Instant::now();
            queue.submit(std::iter::once(encoder.finish()));
            device.poll(wgpu::Maintain::Wait);
            times.push(started.elapsed().as_secs_f64() * 1000.0 / f64::from(DRAWS));
        }
        times.sort_by(f64::total_cmp);
        println!("{label}: {:.3} ms a pass (p10 {:.3}, p90 {:.3})", times[times.len() / 2], times[times.len() / 10], times[times.len() * 9 / 10]);
    }
    rig.knobs.moon_days.set(None);
}

/// **Uneven sand in the early afternoon: the corners of terraces.**
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir cargo test -p primitive_client --release --lib \
///     what_uneven_sand_looks_like -- --ignored --nocapture
/// ```
///
/// The reports were "есть проблемы с затенением углов ступенчатых
/// рельефов" and, of the Hard shadows on a beach, "край размыт" and "пятна
/// и градиенты". The pyramid in `what_a_step_casts_and_a_pale_wall_is_lit`
/// has straight rings and square corners, and a beach does not: its
/// terraces wander, so a top face has one occluded corner or three, and
/// whatever the corners carry is interpolated inside two triangles. Built
/// by hand from three sines, sand over stone, and drawn from a player's
/// eye four ways -- Simple and High with Hard shadows, each with the
/// occlusion at the default and at nought -- so what the occlusion adds to
/// a picture is a picture of its own.
#[test]
#[ignore = "a tool: needs a GPU; writes uneven sand with and without occlusion to GPU_REPRO_DIR"]
fn what_uneven_sand_looks_like() {
    use primitive_shared::types::{Chunk, BLOCK_SAND, BLOCK_STONE, CHUNK_VOLUME};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");
    let (width, height) = (1280u32, 720u32);
    let rig = Rig::new(device, queue, &textures, width, height, 4);
    rig.knobs.fov_degrees.set(Some(90.0));
    rig.knobs.hard_shadows.set(true);
    let generator = WorldGen::new(1337);

    let ground = |x: i32, z: i32| -> i32 {
        let (x, z) = (x as f32, z as f32);
        let h = (x * 0.31).sin() * 1.6 + (z * 0.23).cos() * 1.4 + ((x + 2.0 * z) * 0.17).sin() * 1.2;
        62 + (h.round() as i32 + 3).clamp(0, 6)
    };
    let mut chunks = ChunkManager::new(64);
    let mut positions = Vec::new();
    for cz in 0..5 {
        for cx in 0..5 {
            let pos = ChunkPos::new(cx, cz);
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    let (wx, wz) = (cx * CHUNK_SIZE_X as i32 + x as i32, cz * CHUNK_SIZE_Z as i32 + z as i32);
                    let top = ground(wx, wz) as usize;
                    for y in 0..=top {
                        blocks[Chunk::index(x, y, z)] = if y + 3 > top { BLOCK_SAND } else { BLOCK_STONE };
                    }
                    // A cliff with an overhang, where the light under a roof
                    // and beside a wall is the flood fill's and the sun's
                    // edge is the shadow's: the place the two could
                    // disagree ("освещение ванильное и новые тени
                    // конфликтуют").
                    let cliff = (30..=31).contains(&wx) && (40..=50).contains(&wz);
                    let roof = (32..=37).contains(&wx) && (40..=50).contains(&wz);
                    if cliff || roof {
                        let from = if cliff { top + 1 } else { 71 };
                        for y in from..=72 {
                            blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
                        }
                    }
                }
            }
            chunks.insert(Chunk { pos, blocks });
            positions.push(pos);
        }
    }
    let (arena, meshes) = upload_scene(device, queue, &textures, &generator, &chunks, &positions);
    let scene = Scene { name: "dunes", arena, meshes, origin: Vec3::ZERO, west: (Vec3::ZERO, Vec3::X), east: (Vec3::ZERO, Vec3::X), underground: 0.0, chunks: Some(chunks) };
    let stand = |x: f32, z: f32| Vec3::new(x, (ground(x.floor() as i32, z.floor() as i32) + 1) as f32 + 1.62, z);
    let views = [
        ("along", stand(40.5, 40.5), Vec3::new(8.0, -2.5, 6.0)),
        ("down", stand(40.5, 40.5), Vec3::new(3.0, -4.0, 2.0)),
        ("against_the_sun", stand(40.5, 40.5), Vec3::new(-8.0, -2.5, 5.0)),
        ("under_the_overhang", stand(44.5, 52.5), Vec3::new(-8.0, -3.0, -6.0)),
    ];
    let occlusion = crate::settings::ClientSettings::default().ambient_occlusion;
    for (view, eye, toward) in views {
        for (name, mode, ao) in [
            ("simple", Mode::Step(Quality::Simple, false), occlusion),
            ("simple_no_ao", Mode::Step(Quality::Simple, false), 0.0),
            ("hard", Mode::Step(Quality::High, true), occlusion),
            ("hard_no_ao", Mode::Step(Quality::High, true), 0.0),
        ] {
            rig.knobs.ambient_occlusion.set(Some(ao));
            rig.frame(mode, &scene, (eye, eye + toward), 13.4 / 24.0);
            rig.read().save(format!("{out}/dunes_{view}_{name}.png")).expect("write png");
        }
    }
    println!("pictures in {out} (occlusion at the default is {occlusion})");
}

/// **A one-block step of sand in the early afternoon, and a pale wall in
/// the test world where the player stood, at the player's own settings.**
/// The report was "тени поломаны" with a picture of sand terraces, and
/// "ты не починил резкость освещения" with one of a stone ruin at 13:24.
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir cargo test -p primitive_client --lib \
///     what_a_step_casts_and_a_pale_wall_is_lit -- --ignored --nocapture
/// ```
///
/// Two scenes. *Steps*: a stepped pyramid of sand built by hand, a wall
/// one block high every four blocks facing all four ways, so one frame
/// holds walls turned to the sun, walls turned from it and the shadow
/// each casts. *Ruin*: pale walls of cobble, granite and sandstone on a
/// meadow, from a player's eye at the four corners -- built by hand,
/// because the test world round `528, 78, -74`, the F3 position on the
/// second screenshot, is open grass in this generator. *Corner* looks
/// down at the foot of a +x and a -z wall, and for it the tool prints the
/// floor's brightness along a line out from each wall: where the shadow
/// ends against where the geometry says it should, and how many blocks
/// its edge takes to go from dark to lit.
///
/// Every picture prints the mean brightness of each face direction
/// (painted apart by the speck hunt, as `what_the_night_looks_like_up_close`
/// does) and the tops' tenth and ninetieth percentiles, so that a lit top
/// against its sides and against its own shadow is a number. The settings
/// come from `client_settings.toml` beside the workspace, the way
/// `view_distance_repro` reads them. `STEP_VIEWS` picks views by name
/// and `STEP_TIMES` hours (`1324`, `midnight`, `after_dusk`);
/// `LIGHTING_BEFORE_DIR` adds the old shaders, as for the other tools.
/// `STEP_SHADOW_EXPERIMENTS` adds, at 13:24, one shadow knob turned at a
/// time -- the turned grid, the taps drawn together, no normal offset, a
/// map a quarter the radius -- which is how the smeared step was taken
/// apart. On the ruin it prints `probes`: the brightness of a limestone
/// top, its sides in sun and in shade, and the grass at a wall's foot
/// against two blocks out, sampled at points on those very faces.
#[test]
#[ignore = "a tool: needs a GPU; writes pictures of a sand step and a pale wall to GPU_REPRO_DIR"]
fn what_a_step_casts_and_a_pale_wall_is_lit() {
    use primitive_shared::types::{Chunk, BLOCK_SAND, BLOCK_STONE, CHUNK_VOLUME};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let settings = {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../client_settings.toml");
        let mut settings = std::fs::read_to_string(path)
            .ok()
            .map(|text| toml::from_str::<crate::settings::ClientSettings>(&text).expect("the player's settings parse"))
            .unwrap_or_default();
        settings.sanitize();
        settings
    };
    println!(
        "the player's settings: fov {}, anisotropy {}, occlusion {}, msaa {}, shadows {:?}, lighting {:?}",
        settings.fov_degrees, settings.anisotropy, settings.ambient_occlusion, settings.msaa, settings.shadows, settings.lighting
    );
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let (width, height) = (1280u32, 720u32);
    let rig = Rig::new(device, queue, &textures, width, height, settings.msaa.max(1));
    rig.knobs.fov_degrees.set(Some(settings.fov_degrees));
    rig.knobs.ambient_occlusion.set(Some(settings.ambient_occlusion));
    let wanted = std::env::var("STEP_VIEWS").ok();
    let chosen = |name: &str| wanted.as_ref().is_none_or(|list| list.split(',').any(|w| name.contains(w.trim())));

    // The steps: stone under three blocks of sand, a ring wall one block
    // high every four blocks out from the middle.
    let generator = WorldGen::new(1337);
    let ground = |x: i32, z: i32| 62 + (44 - (x - 48).abs().max((z - 48).abs())).max(0) / 4;
    let mut chunks = ChunkManager::new(64);
    let mut positions = Vec::new();
    for cz in 0..6 {
        for cx in 0..6 {
            let pos = ChunkPos::new(cx, cz);
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    let top = ground(cx * CHUNK_SIZE_X as i32 + x as i32, cz * CHUNK_SIZE_Z as i32 + z as i32) as usize;
                    for y in 0..=top {
                        blocks[Chunk::index(x, y, z)] = if y + 3 > top { BLOCK_SAND } else { BLOCK_STONE };
                    }
                }
            }
            chunks.insert(Chunk { pos, blocks });
            positions.push(pos);
        }
    }
    let (arena, meshes) = upload_scene(device, queue, &textures, &generator, &chunks, &positions);
    let stand = |x: f32, z: f32| Vec3::new(x, (ground(x.floor() as i32, z.floor() as i32) + 1) as f32 + 1.62, z);
    let steps = Scene { name: "steps", arena, meshes, origin: Vec3::ZERO, west: (Vec3::ZERO, Vec3::X), east: (Vec3::ZERO, Vec3::X), underground: 0.0, chunks: Some(chunks) };
    // At 13:24 the sun stands toward -x and +z, so the walls facing +x
    // and -z are the shaded ones and cast onto the floor in front of them.
    let step_views = vec![
        ("from_plus_x", stand(78.5, 45.5), Vec3::new(-20.0, -5.0, 3.0)),
        ("from_minus_z", stand(50.5, 17.5), Vec3::new(3.0, -5.0, 20.0)),
        ("from_minus_x", stand(18.5, 50.5), Vec3::new(20.0, -5.0, -3.0)),
        ("from_plus_z", stand(46.5, 79.5), Vec3::new(-3.0, -5.0, -20.0)),
        ("overhead", Vec3::new(70.5, 80.0, 36.5), Vec3::new(0.5, -20.0, 3.0)),
        // Over the lower floor at the corner of a ring, where both a +x
        // wall (x = 53) and a -z wall (z = 44) cast in view: the camera
        // the edge profiles below are measured from.
        ("corner", Vec3::new(55.5, 77.5, 41.5), Vec3::new(-2.0, -5.5, 2.0)),
    ];
    // Where a one-block wall's shadow should end on the floor below it,
    // along the floor from the wall's foot: the wall's height times the
    // sun's horizontal run over its drop, at 13:24.
    let noon_sun = crate::engine::sky::Sky::new(13.4 / 24.0, 900.0).sun_direction();
    // `(name, the middle of the wall's foot, out from the wall, along it,
    // where the shadow should end)`.
    let edges = [
        ("+x wall", Vec3::new(53.0, 72.0, 47.5), Vec3::X, Vec3::Z, noon_sun.x.abs() / noon_sun.y.abs()),
        ("-z wall", Vec3::new(48.5, 72.0, 44.0), Vec3::NEG_Z, Vec3::X, noon_sun.z.abs() / noon_sun.y.abs()),
    ];

    // The ruin: the test world round 528, 78, -74 is open grass in this
    // generator, so the pale walls on the second screenshot are built by
    // hand -- two limestone walls three high meeting in a corner, a
    // sandstone pillar and a low stone wall, on a meadow.
    let mut chunks = ChunkManager::new(64);
    let mut positions = Vec::new();
    for cz in 0..4 {
        for cx in 0..4 {
            let pos = ChunkPos::new(cx, cz);
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    let (wx, wz) = (cx * CHUNK_SIZE_X as i32 + x as i32, cz * CHUNK_SIZE_Z as i32 + z as i32);
                    for y in 0..64 {
                        blocks[Chunk::index(x, y, z)] = match y {
                            63 => primitive_shared::types::BLOCK_GRASS,
                            60..=62 => primitive_shared::types::BLOCK_DIRT,
                            _ => BLOCK_STONE,
                        };
                    }
                    let wall = match (wx, wz) {
                        (18..=25, 24) | (18, 25..=30) => Some((primitive_shared::types::BLOCK_LIMESTONE, 3)),
                        (24, 29) => Some((primitive_shared::types::BLOCK_SANDSTONE, 4)),
                        (22..=25, 19) => Some((BLOCK_STONE, 2)),
                        _ => None,
                    };
                    if let Some((block, high)) = wall {
                        for y in 64..64 + high {
                            blocks[Chunk::index(x, y, z)] = block;
                        }
                    }
                }
            }
            chunks.insert(Chunk { pos, blocks });
            positions.push(pos);
        }
    }
    let (arena, meshes) = upload_scene(device, queue, &textures, &generator, &chunks, &positions);
    let ruin = Scene { name: "ruin", arena, meshes, origin: Vec3::ZERO, west: (Vec3::ZERO, Vec3::X), east: (Vec3::ZERO, Vec3::X), underground: 0.0, chunks: Some(chunks) };
    // From a little above the walls' tops, as the player on the second
    // screenshot stood: inside the corner, where the sunlit +z face of
    // one wall meets the shaded +x face of the other, and outside it,
    // where the -z face is in shade and the -x face in sun.
    let ruin_views = vec![
        ("inside_the_corner", Vec3::new(23.5, 68.4, 29.5), Vec3::new(-4.5, -4.0, -4.5)),
        ("outside_the_corner", Vec3::new(13.5, 68.4, 18.5), Vec3::new(4.5, -4.0, 5.5)),
    ];
    // Points on the ruin by what they are, as `(name, points, the face
    // index they must show)`: a limestone top, the sides in sun and in
    // shade, and the grass at a wall's foot and two blocks out -- which
    // is the occlusion and the shadow together, and the corner that
    // shows at night.
    let grid = |from: Vec3, step_a: Vec3, step_b: Vec3| -> Vec<Vec3> {
        (0..8).flat_map(|i| (0..6).map(move |j| from + step_a * i as f32 + step_b * j as f32)).collect()
    };
    let ruin_probes = |view: &str| -> Vec<(&'static str, Vec<Vec3>, usize)> {
        let top = ("limestone top", grid(Vec3::new(19.2, 67.001, 24.2), Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.12)), 0);
        if view.starts_with("inside") {
            vec![
                top,
                ("side in sun (+z)", grid(Vec3::new(19.5, 64.4, 25.001), Vec3::new(0.75, 0.0, 0.0), Vec3::new(0.0, 0.4, 0.0)), 4),
                ("side in shade (+x)", grid(Vec3::new(19.001, 64.4, 25.3), Vec3::new(0.0, 0.0, 0.55), Vec3::new(0.0, 0.4, 0.0)), 2),
                ("grass at a foot", grid(Vec3::new(19.4, 64.001, 25.02), Vec3::new(0.7, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.03)), 0),
                ("grass two out", grid(Vec3::new(19.4, 64.001, 27.0), Vec3::new(0.7, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.03)), 0),
            ]
        } else {
            vec![
                top,
                ("side in shade (-z)", grid(Vec3::new(18.5, 64.4, 23.999), Vec3::new(0.85, 0.0, 0.0), Vec3::new(0.0, 0.4, 0.0)), 5),
                ("side in sun (-x)", grid(Vec3::new(17.999, 64.4, 24.3), Vec3::new(0.0, 0.0, 0.8), Vec3::new(0.0, 0.4, 0.0)), 3),
                ("grass at a foot", grid(Vec3::new(18.4, 64.001, 23.8), Vec3::new(0.85, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.03)), 0),
                ("grass two out", grid(Vec3::new(18.4, 64.001, 21.8), Vec3::new(0.85, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.03)), 0),
            ]
        }
    };

    const FACES: [&str; 6] = ["top", "bottom", "+X", "-X", "+Z", "-Z"];
    let face_of = |pixel: &image::Rgba<u8>| -> Option<usize> {
        let bit = |c: u8| if c >= 250 { Some(1u8) } else if c <= 5 { Some(0u8) } else { None };
        match (bit(pixel[0])?, bit(pixel[1])?, bit(pixel[2])?) {
            (1, 0, 0) => Some(0),
            (0, 1, 0) => Some(1),
            (0, 0, 1) => Some(2),
            (1, 1, 0) => Some(3),
            (1, 0, 1) => Some(4),
            (0, 1, 1) => Some(5),
            _ => None,
        }
    };
    let mut modes = vec![
        Mode::Step(Quality::Simple, false),
        Mode::Step(Quality::Balanced, false),
        Mode::Step(Quality::High, false),
        Mode::Step(Quality::High, true),
    ];
    if rig.before.is_some() {
        modes.insert(0, Mode::Before(before_step()));
    }
    // `STEP_SHADOW_EXPERIMENTS` adds, at 13:24 and with the shadows on,
    // one knob turned at a time: the filter taps drawn together, the
    // normal offset taken away, and a map a quarter the radius -- a texel
    // a quarter the size -- with and without the taps.
    // `(name, taps' spread, normal offset, radius)`, the three knobs as
    // `Knobs` takes them; a run is a mode with one of those, or none.
    type Experiment<'a> = (&'a str, Option<f32>, Option<f32>, Option<f32>);
    type Run<'a> = (Mode, &'a str, Option<f32>, Option<f32>, Option<f32>);
    let experiments: Vec<Experiment> = if std::env::var("STEP_SHADOW_EXPERIMENTS").is_ok() {
        modes.push(Mode::Step(Quality::Balanced, true));
        // The two starting `turned` are drawn through the camera the
        // oblique one replaced (`Knobs::turned_grid`).
        vec![
            ("turned", None, None, None),
            ("turned_taps_together", Some(0.0), None, None),
            ("taps_together", Some(0.0), None, None),
            ("no_offset", None, Some(0.0), None),
            ("radius_24", None, None, Some(24.0)),
            ("radius_24_taps_together", Some(0.0), None, Some(24.0)),
            // Half the taps' spread and a third of the offset: the
            // candidate the other rows were read toward.
            ("taps_half_offset_third", Some(0.5), Some(1.0 / 3.0), None),
        ]
    } else {
        Vec::new()
    };
    let wanted_times = std::env::var("STEP_TIMES").ok();
    let times: Vec<(&str, f32)> = [("1324", 13.4f32 / 24.0), ("midnight", 0.0), ("after_dusk", 0.79)]
        .into_iter()
        .filter(|(when, _)| wanted_times.as_ref().is_none_or(|list| list.split(',').any(|w| w.trim() == *when)))
        .collect();
    let aspect = width as f32 / height as f32;
    for (scene, views) in [(&steps, step_views), (&ruin, ruin_views)] {
        for (view, eye, toward) in views {
            if !chosen(&format!("{}_{view}", scene.name)) {
                continue;
            }
            let camera = (eye, eye + toward);
            // Where a scene-relative point lands in the picture, as `frame`
            // projects it.
            let view_proj = glam::Mat4::perspective_rh(settings.fov_degrees.to_radians(), aspect, 0.1, 1000.0)
                * glam::Mat4::look_at_rh(camera.0, camera.1, Vec3::Y);
            let pixel_of = |p: Vec3| -> Option<(u32, u32)> {
                let clip = view_proj * p.extend(1.0);
                let ndc = clip.truncate() / clip.w;
                let (x, y) = ((ndc.x * 0.5 + 0.5) * width as f32, (0.5 - ndc.y * 0.5) * height as f32);
                (clip.w > 0.0 && (0.0..width as f32).contains(&x) && (0.0..height as f32).contains(&y)).then_some((x as u32, y as u32))
            };
            for &(when, t) in &times {
                rig.knobs.speck.set(true);
                rig.frame(Mode::Step(Quality::High, false), scene, camera, t);
                let faces = rig.read();
                rig.knobs.speck.set(false);
                let runs: Vec<Run> = modes
                    .iter()
                    .map(|&mode| (mode, "", None, None, None))
                    .chain(
                        experiments
                            .iter()
                            .filter(|_| when == "1324")
                            .map(|&(name, soft, offset, radius)| (Mode::Step(Quality::High, true), name, soft, offset, radius)),
                    )
                    .collect();
                // The frame without shadows, which a shadowed one is
                // divided by to leave the shadow alone -- the floor at a
                // wall's foot is darkened by its occlusion as well.
                let mut unshadowed: Option<image::RgbaImage> = None;
                for (mode, experiment, soft, offset, radius) in runs {
                    rig.knobs.shadow_softness.set(soft);
                    rig.knobs.shadow_offset.set(offset);
                    rig.knobs.shadow_radius.set(radius);
                    rig.knobs.turned_grid.set(experiment.starts_with("turned"));
                    rig.frame(mode, scene, camera, t);
                    let shot = rig.read();
                    rig.knobs.shadow_softness.set(None);
                    rig.knobs.shadow_offset.set(None);
                    rig.knobs.shadow_radius.set(None);
                    rig.knobs.turned_grid.set(false);
                    let name = if experiment.is_empty() { mode.name() } else { format!("{}_{experiment}", mode.name()) };
                    let stem = format!("{out}/{}_{view}_{when}_{}", scene.name, name.replace('+', "_"));
                    shot.save(format!("{stem}.png")).expect("write png");
                    if when == "1324" {
                        // The floor in front of the nearest wall for the
                        // cameras standing on a step, the middle for the
                        // ones looking down.
                        let low = if view.starts_with("from_") { 520 } else { height / 2 - 90 };
                        let (left, top, scale) = (width / 2 - 160, low, 4);
                        image::RgbaImage::from_fn(320 * scale, 180 * scale, |x, y| *shot.get_pixel(left + x / scale, top + y / scale))
                            .save(format!("{stem}_loupe.png"))
                            .expect("write png");
                        if mode == Mode::Step(Quality::High, false) && experiment.is_empty() {
                            unshadowed = Some(shot.clone());
                        }
                        // **What the shadow alone does along a wall's foot.**
                        // The shadowed frame divided by the same frame
                        // without shadows, along thirty-one lines out from
                        // the wall a tenth of a block apart, each a hundredth
                        // of a block at a time: how dark it gets, how light
                        // the floor is right at the foot (a leak), where it
                        // turns half way back to lit against where the
                        // geometry ends it, and -- the smear -- how much that
                        // place wanders from one line to the next. An edge
                        // that follows its wall wanders by nothing.
                        if let (true, Mode::Step(_, true), Some(plain)) = (scene.name == "steps", mode, unshadowed.as_ref()) {
                            for &(edge, foot, out_from_wall, along_wall, geometric) in &edges {
                                let mut crossings = Vec::new();
                                let (mut darkest_sum, mut foot_sum, mut widths) = (0.0f32, 0.0f32, Vec::new());
                                for line in -15..=15 {
                                    let start = foot + along_wall * (line as f32 * 0.1) + Vec3::new(0.0, 0.001, 0.0);
                                    let term: Vec<(f32, f32)> = (0..=100)
                                        .filter_map(|i| {
                                            let out = i as f32 * 0.01;
                                            pixel_of(start + out_from_wall * out)
                                                .filter(|&(x, y)| face_of(faces.get_pixel(x, y)) == Some(0))
                                                .map(|(x, y)| (out, screen_luma(shot.get_pixel(x, y)) / screen_luma(plain.get_pixel(x, y)).max(1.0)))
                                        })
                                        .collect();
                                    if term.len() < 90 {
                                        continue;
                                    }
                                    let lit = term[term.len() - 20..].iter().map(|s| s.1).sum::<f32>() / 20.0;
                                    let darkest = term.iter().map(|s| s.1).fold(f32::MAX, f32::min);
                                    let back = |share: f32| {
                                        let dark_at = term.iter().position(|s| s.1 <= darkest + 1e-4).unwrap_or(0);
                                        term[dark_at..].iter().find(|s| s.1 >= darkest + share * (lit - darkest)).map_or(f32::NAN, |s| s.0)
                                    };
                                    crossings.push(back(0.5));
                                    widths.push(back(0.9) - back(0.1));
                                    darkest_sum += darkest / lit;
                                    foot_sum += term[..3].iter().map(|s| s.1).sum::<f32>() / 3.0 / lit;
                                }
                                if crossings.len() < 10 {
                                    continue;
                                }
                                let n = crossings.len() as f32;
                                let mean = crossings.iter().sum::<f32>() / n;
                                let wander = (crossings.iter().map(|c| (c - mean) * (c - mean)).sum::<f32>() / n).sqrt();
                                let spread = crossings.iter().copied().fold(f32::MIN, f32::max) - crossings.iter().copied().fold(f32::MAX, f32::min);
                                println!(
                                    "  edge {edge} {view} {name}: darkest x{:.2} of lit, at the foot x{:.2}, half way back at {mean:.3} (geometry {geometric:.3}), wanders {wander:.3} (spread {spread:.3}), 10-90 over {:.3} blocks, {} lines",
                                    darkest_sum / n,
                                    foot_sum / n,
                                    widths.iter().sum::<f32>() / n,
                                    crossings.len()
                                );
                            }
                        }
                    }
                    let mut per_face: [Vec<f32>; 6] = Default::default();
                    for (x, y, pixel) in shot.enumerate_pixels() {
                        if let Some(face) = face_of(faces.get_pixel(x, y)) {
                            per_face[face].push(screen_luma(pixel));
                        }
                    }
                    let mean = |values: &[f32]| values.iter().map(|&v| f64::from(v)).sum::<f64>() / values.len().max(1) as f64;
                    // The tops that are not grass: a wall's top on the
                    // meadow, the sand on the steps.
                    let stone_tops: Vec<f32> = shot
                        .enumerate_pixels()
                        .filter(|&(x, y, pixel)| {
                            face_of(faces.get_pixel(x, y)) == Some(0) && i32::from(pixel[1]) <= i32::from(pixel[0].max(pixel[2])) + 6
                        })
                        .map(|(_, _, pixel)| screen_luma(pixel))
                        .collect();
                    // How hard the frame's edges are: the mean step
                    // between neighbouring pixels, as the night tool
                    // measured "the corners show".
                    let mut step_sum = 0.0f64;
                    for y in 0..height - 1 {
                        for x in 0..width - 1 {
                            let here = screen_luma(shot.get_pixel(x, y));
                            step_sum += f64::from((screen_luma(shot.get_pixel(x + 1, y)) - here).abs() + (screen_luma(shot.get_pixel(x, y + 1)) - here).abs());
                        }
                    }
                    let neighbour_step = step_sum / (2.0 * f64::from((width - 1) * (height - 1)));
                    let top = mean(&per_face[0]);
                    let mut tops = per_face[0].clone();
                    tops.sort_by(f32::total_cmp);
                    let share = |q: f32| tops.get(((tops.len() as f32 - 1.0) * q).max(0.0) as usize).copied().unwrap_or(0.0);
                    let line: Vec<String> = FACES
                        .iter()
                        .zip(&per_face)
                        .skip(1)
                        .filter(|(_, values)| values.len() >= 400)
                        .map(|(face, values)| format!("{face} {:.1} (x{:.2})", mean(values), mean(values) / top.max(0.01)))
                        .collect();
                    let stone = mean(&stone_tops);
                    let sides: Vec<String> = FACES
                        .iter()
                        .zip(&per_face)
                        .skip(2)
                        .filter(|(_, values)| values.len() >= 400 && stone_tops.len() >= 400)
                        .map(|(face, values)| format!("{face} x{:.2}", mean(values) / stone.max(0.01)))
                        .collect();
                    println!(
                        "{} {view} {when} {name}: top {top:.1} [p10 {:.1}, p90 {:.1}], {}; stone tops {stone:.1} ({} px), sides of stone tops: {}; neighbour step {neighbour_step:.3}",
                        scene.name,
                        share(0.1),
                        share(0.9),
                        line.join(", "),
                        stone_tops.len(),
                        sides.join(", ")
                    );
                    if scene.name == "ruin" {
                        let measured: Vec<(&str, f32)> = ruin_probes(view)
                            .into_iter()
                            .filter_map(|(what, points, face)| {
                                let seen: Vec<f32> = points
                                    .iter()
                                    .filter_map(|&p| pixel_of(p))
                                    .filter(|&(x, y)| face_of(faces.get_pixel(x, y)) == Some(face))
                                    .map(|(x, y)| screen_luma(shot.get_pixel(x, y)))
                                    .collect();
                                (seen.len() >= 12).then(|| (what, seen.iter().sum::<f32>() / seen.len() as f32))
                            })
                            .collect();
                        let of = |name: &str| measured.iter().find(|m| m.0.starts_with(name)).map(|m| m.1);
                        let listed: Vec<String> = measured.iter().map(|(what, luma)| format!("{what} {luma:.1}")).collect();
                        println!(
                            "  probes {view} {when} {name}: {}; sun side / top x{:.2}, shade side / top x{:.2}, shade / sun x{:.2}, foot / two out x{:.2}",
                            listed.join(", "),
                            of("side in sun").zip(of("limestone top")).map_or(f32::NAN, |(a, b)| a / b),
                            of("side in shade").zip(of("limestone top")).map_or(f32::NAN, |(a, b)| a / b),
                            of("side in shade").zip(of("side in sun")).map_or(f32::NAN, |(a, b)| a / b),
                            of("grass at a foot").zip(of("grass two out")).map_or(f32::NAN, |(a, b)| a / b),
                        );
                    }
                }
            }
        }
    }
    println!("pictures in {out}");
}

/// **The shadows where a player actually stands: on turf and on the
/// things that do not fill their cell.**
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/shots/rock_grass TURF_TAG=before cargo test -p primitive_client --lib \
///     what_the_shadows_on_turf_and_partial_blocks_look_like -- --ignored --nocapture
/// ```
///
/// "исправь рендер теней на траве и не полных блоках". A meadow with a
/// bank of turf climbing it, the lips the generator lays along every
/// slope (`dig::lowered`, a quarter at a time), a course of slabs, a
/// flight of steps, a bitten block and tufts of grass, with a stone
/// pillar to the sun side of all of it so that there is a cast shadow
/// crossing every one of them. Shot from a player's eye, at the hour of
/// the report and at a low sun, with the shadows off and on.
///
/// **The difference picture is the evidence**, as in
/// `what_the_shadows_look_like`: a shadow may only ever take light away,
/// so anything *lighter* is a bug, and acne -- a speckle of shade over
/// ground nothing stands on -- is invisible in the lit picture and plain
/// on black. The tool prints, per view and hour, how many pixels went
/// darker, the deepest drop, and how many went lighter.
#[test]
#[ignore = "a tool: needs a GPU; draws the shadows on turf, lips, slabs and steps"]
fn what_the_shadows_on_turf_and_partial_blocks_look_like() {
    use primitive_shared::types::{
        faced, Chunk, Facing, BLOCK_COBBLESTONE, BLOCK_COBBLESTONE_STAIRS, BLOCK_DIRT,
        BLOCK_GRASS, BLOCK_STONE, BLOCK_TALL_GRASS, BLOCK_TILE_SLAB, CHUNK_VOLUME,
    };
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("TURF_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    // The reporting player's own settings, as `what_a_step_casts` reads
    // them: fov 95 and anisotropy 16 are not the defaults.
    let settings = {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../client_settings.toml");
        let mut settings = std::fs::read_to_string(path)
            .ok()
            .map(|text| toml::from_str::<crate::settings::ClientSettings>(&text).expect("the player's settings parse"))
            .unwrap_or_default();
        settings.sanitize();
        settings
    };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let (width, height) = (1280u32, 720u32);
    let rig = Rig::with_ablations(device, queue, &textures, width, height, settings.msaa.max(1), false);
    rig.knobs.fov_degrees.set(Some(settings.fov_degrees));
    rig.knobs.ambient_occlusion.set(Some(settings.ambient_occlusion));

    // A meadow at 63 with a bank of turf rising in +x, laid the way the
    // generator lays one: each terrace four columns wide and climbed by a
    // ramp of lips a quarter at a time (`worldgen::lips`), so that the
    // risers in the pictures are the quarter-block strips a player
    // actually walks up and not a stair nothing in the world builds.
    // On the flat to the -z of it, the other things that do not fill a
    // cell.
    let generator = WorldGen::new(1337);
    let bank = |x: i32| ((x - 30).max(0) / 4).min(4);
    let within = |x: i32| if x < 30 { 3 } else { ((x - 30) % 4).min(3) };
    let mut chunks = ChunkManager::new(64);
    let mut positions = Vec::new();
    for cz in 0..4 {
        for cx in 0..4 {
            let pos = ChunkPos::new(cx, cz);
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    let (wx, wz) = (cx * CHUNK_SIZE_X as i32 + x as i32, cz * CHUNK_SIZE_Z as i32 + z as i32);
                    let top = 63 + bank(wx);
                    for y in 0..=top as usize {
                        blocks[Chunk::index(x, y, z)] =
                            if y as i32 == top { BLOCK_GRASS } else if y as i32 + 4 > top { BLOCK_DIRT } else { BLOCK_STONE };
                    }
                    // The ramp: the top block of each column but the last
                    // of a terrace stands a quarter, a half or three
                    // quarters up its cell.
                    if wz >= 34 && within(wx) < 3 {
                        blocks[Chunk::index(x, top as usize, z)] =
                            primitive_shared::dig::lowered(BLOCK_GRASS, within(wx) as u8 + 1);
                    }
                    // Tufts on the flat turf, in patches rather than a
                    // lawn: a tuft's own shadow is one of the things
                    // being looked at.
                    if wz >= 34 && (wx + wz * 3) % 7 == 0 && within(wx) == 3 {
                        blocks[Chunk::index(x, top as usize + 1, z)] = BLOCK_TALL_GRASS;
                    }
                    // The partial blocks, on the flat at -z: a course of
                    // slabs, a flight of steps, a bitten cobble and a
                    // whole one beside each for the comparison.
                    let flat = 63;
                    let partial = match (wx, wz) {
                        (24..=31, 26) => Some(BLOCK_TILE_SLAB),
                        (24..=31, 28) => Some(faced(BLOCK_COBBLESTONE_STAIRS, Facing::East)),
                        (24..=31, 30) => Some(primitive_shared::dig::lowered(BLOCK_COBBLESTONE, 2)),
                        (24..=31, 32) => Some(BLOCK_COBBLESTONE),
                        _ => None,
                    };
                    if let Some(block) = partial {
                        if wx <= 31 {
                            blocks[Chunk::index(x, flat as usize + 1, z)] = block;
                        }
                    }
                    // **A pit dug in the meadow**, two blocks deep: the
                    // control for the turf's grass sides
                    // (`ground::turf_wraps_the_side`). A cut face has
                    // earth behind it and must stay earth however green
                    // the hill beside it is, and the only way to know
                    // that is to photograph one.
                    if (20..=25).contains(&wx) && (38..=43).contains(&wz) {
                        for y in top - 1..=top {
                            blocks[Chunk::index(x, y as usize, z)] = BLOCK_AIR;
                        }
                        blocks[Chunk::index(x, top as usize - 2, z)] = BLOCK_GRASS;
                    }
                    // The pillar: three blocks of stone on the sun's side
                    // of everything above, so that every surface in the
                    // pictures has a cast shadow crossing it.
                    if matches!((wx, wz), (20, 24..=34) | (21, 24) | (21, 34)) {
                        for y in 64..67 {
                            blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
                        }
                    }
                }
            }
            chunks.insert(Chunk { pos, blocks });
            positions.push(pos);
        }
    }
    let (arena, meshes) = upload_scene(device, queue, &textures, &generator, &chunks, &positions);
    let scene = Scene {
        name: "turf",
        arena,
        meshes,
        origin: Vec3::ZERO,
        west: (Vec3::ZERO, Vec3::X),
        east: (Vec3::ZERO, Vec3::X),
        underground: 0.0,
        chunks: Some(chunks),
    };
    let eye = |x: f32, z: f32, up: f32| Vec3::new(x, 64.0 + bank(x.floor() as i32) as f32 + up, z);
    let views = [
        // Standing on the meadow looking up the bank, which is where a
        // player sees the lips and the turf's own shade at once.
        ("up_the_bank", eye(27.5, 40.5, 1.62), Vec3::new(14.0, -3.0, -4.0)),
        // On the bank looking back down it: the tops of the lips, and
        // the pillar's shadow running across them.
        ("down_the_bank", eye(43.5, 38.5, 1.62), Vec3::new(-16.0, -4.0, -2.0)),
        // Standing at the brink of the dug pit: the cut face, which must
        // still be earth, with the green bank behind it.
        ("into_the_cut", Vec3::new(18.5, 65.62, 41.5), Vec3::new(10.0, -3.5, 0.0)),
        // Close over the partial blocks, at the height a player's eye is.
        ("over_the_partials", Vec3::new(35.5, 65.6, 29.5), Vec3::new(-10.0, -2.0, 0.0)),
        // Down onto the same, where acne on a flat top is plainest.
        ("onto_the_partials", Vec3::new(34.5, 72.0, 36.5), Vec3::new(-6.0, -9.0, -6.0)),
    ];
    // Noon, a low morning sun with the bank's risers turned away from it,
    // and a low evening sun **on** them -- which is the only hour at
    // which a quarter-block lip casts across the terrace in front of it,
    // and so the only one that can show its shadow drawn a whole cell
    // long instead of a quarter.
    let times = [("1324", 13.4f32 / 24.0), ("low_sun", 0.30), ("evening_sun", 0.72)];
    let luma = |p: &image::Rgba<u8>| (u32::from(p[0]) * 3 + u32::from(p[1]) * 6 + u32::from(p[2])) / 10;
    for (view, from, toward) in views {
        for (when, t) in times {
            let camera = (from, from + toward);
            rig.frame(Mode::Step(Quality::High, false), &scene, camera, t);
            let off = rig.read();
            rig.frame(Mode::Step(Quality::High, true), &scene, camera, t);
            let on = rig.read();
            // **Which of the two answers drew each edge.** The Hard step
            // walks the voxel volume near the player and reads the map
            // where it cannot (`sun_visibility`); withholding the volume
            // makes every fragment ask the map. A ragged edge that
            // straightens here came from the walk, whose unit is a whole
            // cell; one that does not came from the map's texels.
            rig.knobs.no_voxel_sun.set(true);
            rig.frame(Mode::Step(Quality::High, true), &scene, camera, t);
            let map_only = rig.read();
            rig.knobs.no_voxel_sun.set(false);
            map_only.save(format!("{out}/turf_{view}_{when}_{tag}_map_only.png")).expect("write png");
            let mut taken = image::GrayImage::new(on.width(), on.height());
            let (mut darker, mut lighter, mut deepest) = (0usize, 0usize, 0u32);
            for (x, y, lit) in on.enumerate_pixels() {
                let (plain, shaded) = (luma(off.get_pixel(x, y)), luma(lit));
                let drop = plain.saturating_sub(shaded);
                darker += usize::from(drop > 6);
                lighter += usize::from(shaded > plain + 1);
                deepest = deepest.max(drop);
                taken.put_pixel(x, y, image::Luma([(drop * 6).min(255) as u8]));
            }
            off.save(format!("{out}/turf_{view}_{when}_{tag}_off.png")).expect("write png");
            on.save(format!("{out}/turf_{view}_{when}_{tag}_on.png")).expect("write png");
            taken.save(format!("{out}/turf_{view}_{when}_{tag}_taken.png")).expect("write png");
            println!("{view} {when}: {darker} pixels darker (deepest {deepest}), {lighter} lighter");
        }
    }
    println!("pictures in {out}");
}

/// **Where the shadows' milliseconds actually go**, split into the two
/// halves that can be paid separately: taking the picture, and reading
/// it.
///
/// ```text
/// cargo test -p primitive_client --release --lib \
///     where_the_shadows_spend_the_frame -- --ignored --nocapture
/// ```
///
/// `what_the_lighting_costs` times a frame that takes a new picture of
/// the world from the sun on **every** frame, which the game does not
/// do: `ShadowCache` keeps the picture and a still player retakes it
/// about four times a second. So its "shadows on" number is the pass
/// and the lookups added together, and a change that halves one of them
/// is hidden inside it. Three rows here, at each hour and each edge:
///
/// * *off* -- the floor, the unshadowed pipelines;
/// * *kept* -- the shadowed pipelines reading a picture that is not
///   retaken (`Knobs::cached`), which is what all but a handful of the
///   game's frames pay;
/// * *retaken* -- a new picture every frame, which is what the frame
///   that does retake costs.
///
/// `retaken - kept` is the pass, `kept - off` is the lookups, and the
/// two are made cheaper by entirely different means.
#[test]
#[ignore = "a tool: needs a GPU; splits the shadows' cost into the pass and the lookups"]
fn where_the_shadows_spend_the_frame() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 4).expect("textures load");
    let generator = WorldGen::new(1337);
    let (name, at) = most(&generator, &[Biome::Savanna], true)
        .map(|at| ("savanna", at))
        .or_else(|| most(&generator, &[Biome::Forest, Biome::BirchForest], true).map(|at| ("forest", at)))
        .expect("a savanna or a forest within three hundred kilometres of spawn");
    let scene = build(device, queue, &textures, &generator, name, at).expect("the scene builds");
    println!("timing over the {name} at {at:?}");
    let rig = Rig::new(device, queue, &textures, 1920, 1080, 4);
    let (rounds, frames) = (6, 30);
    // `(name, shadows on, the picture kept, the crowns cast)`.
    let rows = [
        ("off", false, false, true, false),
        ("kept", true, true, true, false),
        // The same, with the volume's cells pushed up on every frame as
        // this rig used to push them: what the tool was charging the
        // shadows that the game does not.
        ("kept-pushing", true, true, true, true),
        ("retaken", true, false, true, false),
        // The same retake with the crowns left out of the picture, which
        // prices them: they are drawn from both sides through an
        // alpha-tested shader, and a low sun shears them across many
        // times their own area of the map.
        ("retaken-no-leaves", true, false, false, false),
    ];
    for hard in [false, true] {
        rig.knobs.hard_shadows.set(hard);
        for (view, camera) in [("into_the_sunset", scene.west), ("sun_behind", scene.east)] {
            for (when, t) in [("noon", 0.5f32), ("golden", 0.70)] {
                let mut samples: Vec<Vec<f64>> = vec![Vec::new(); rows.len()];
                let mut draws = vec![0u64; rows.len()];
                for (i, &(_, shadows, cached, leaves, push)) in rows.iter().enumerate() {
                    rig.knobs.cached.set(cached);
                    rig.knobs.cast_leaves.set(leaves);
                    rig.knobs.push_lamps_every_frame.set(push);
                    rig.forget_shadows();
                    // The warm-up also fills the kept picture, so that
                    // none of the timed frames is the one that took it.
                    for _ in 0..10 {
                        rig.knobs.clock.set(0.0);
                        rig.frame(Mode::Step(Quality::High, shadows), &scene, camera, t);
                        device.poll(wgpu::Maintain::Wait);
                    }
                    for round in 0..rounds {
                        for frame in 0..frames {
                            rig.knobs.clock.set(f64::from(round * frames + frame) / 60.0);
                            let started = std::time::Instant::now();
                            draws[i] +=
                                u64::from(rig.frame(Mode::Step(Quality::High, shadows), &scene, camera, t).unwrap_or(0));
                            device.poll(wgpu::Maintain::Wait);
                            samples[i].push(started.elapsed().as_secs_f64() * 1000.0);
                        }
                    }
                }
                rig.knobs.cached.set(false);
                rig.knobs.cast_leaves.set(true);
                rig.knobs.push_lamps_every_frame.set(false);
                let line: Vec<String> = rows
                    .iter()
                    .zip(samples.iter_mut())
                    .enumerate()
                    .map(|(i, ((label, ..), times))| {
                        times.sort_by(f64::total_cmp);
                        format!(
                            "{label} {:.3} ms (p90 {:.3}, {} shadow draws a frame)",
                            times[times.len() / 2],
                            times[times.len() * 9 / 10],
                            draws[i] / (rounds * frames) as u64
                        )
                    })
                    .collect();
                println!("{} {view} {when}: {}", if hard { "hard" } else { "soft" }, line.join(" | "));
            }
        }
    }
    rig.knobs.hard_shadows.set(false);
}

/// **What the workshops, the furniture and the plants cast**, at both
/// steps. The report: "верстак, колода каменотёса, гончарный круг и
/// скорняжный стол не отбрасывают тень".
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir cargo test -p primitive_client --lib \
///     what_models_and_plants_cast -- --ignored --nocapture
/// ```
///
/// A meadow with a row of every workshop, a chest, a table, two drying
/// racks and a door, and in front of them a patch of grass, flowers,
/// ferns and ripe wheat. From above the side a low western sun lays their
/// shadows on, at 13:24 and at the golden hour, for the Soft step and the
/// Hard one. Beside every shadowed frame the same frame with the shadows
/// off, and a third picture that paints red wherever the two differ: **a
/// thing that casts has a red shape on the grass beside it**, and one
/// that does not has none, which is a judgement a grey picture makes hard.
/// `PLANT_SHADOWS=off|trees|all` sets `ClientSettings::plant_shadows`.
#[test]
#[ignore = "a tool: needs a GPU; photographs what models and plants cast, hard and soft"]
fn what_models_and_plants_cast() {
    use primitive_shared::types::{
        faced, rack_with_hide, Chunk, Facing, BLOCK_BERRY_BUSH, BLOCK_CHEST, BLOCK_DIRT, BLOCK_DOOR,
        BLOCK_DRYING_RACK, BLOCK_FERN, BLOCK_FLOWER, BLOCK_GRASS, BLOCK_LEATHER_BENCH, BLOCK_MASON_BLOCK,
        BLOCK_POTTERS_WHEEL, BLOCK_STONE, BLOCK_TABLE, BLOCK_TALL_GRASS, BLOCK_WHEAT_RIPE, BLOCK_WORKBENCH,
        CHUNK_VOLUME,
    };
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let settings = player_settings();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    // `FURNITURE_ASSETS=<a directory holding the old models/>` draws the
    // models from there, for a before picture from this build.
    match std::env::var("FURNITURE_ASSETS") {
        Ok(dir) => crate::logic::models::load(std::path::Path::new(&dir)),
        Err(_) => crate::logic::models::load(assets),
    }
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let (width, height) = (1280u32, 720u32);
    let rig = Rig::new(device, queue, &textures, width, height, settings.msaa.max(1));
    rig.knobs.fov_degrees.set(Some(settings.fov_degrees));
    rig.knobs.ambient_occlusion.set(Some(settings.ambient_occlusion));
    let generator = WorldGen::new(1337);

    let ground = 63usize;
    let south = |block| faced(block, Facing::South);
    // The middle chunk's own coordinates, which for chunk (1, 1) are
    // sixteen on from the world's.
    let row = [
        (3, 8, south(BLOCK_WORKBENCH)),
        (5, 8, south(BLOCK_MASON_BLOCK)),
        (7, 8, south(BLOCK_POTTERS_WHEEL)),
        (9, 8, south(BLOCK_LEATHER_BENCH)),
        (11, 8, south(BLOCK_CHEST)),
        (13, 8, BLOCK_TABLE),
        (4, 5, south(BLOCK_DRYING_RACK)),
        (7, 5, rack_with_hide(south(BLOCK_DRYING_RACK), true)),
    ];
    let plants = [BLOCK_TALL_GRASS, BLOCK_FLOWER, BLOCK_FERN, BLOCK_WHEAT_RIPE, BLOCK_BERRY_BUSH];
    let mut chunks = ChunkManager::new(3);
    let mut positions = Vec::new();
    for cz in 0..3 {
        for cx in 0..3 {
            let pos = ChunkPos::new(cx, cz);
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    for y in 0..=ground {
                        blocks[Chunk::index(x, y, z)] = match ground - y {
                            0 => BLOCK_GRASS,
                            1..=3 => BLOCK_DIRT,
                            _ => BLOCK_STONE,
                        };
                    }
                }
            }
            if (cx, cz) == (1, 1) {
                for (x, z, block) in row {
                    blocks[Chunk::index(x, ground + 1, z)] = block;
                }
                let door = t_door_halves(faced(BLOCK_DOOR, Facing::South));
                blocks[Chunk::index(13, ground + 1, 5)] = door.0;
                blocks[Chunk::index(13, ground + 2, 5)] = door.1;
                for z in 11..14 {
                    for x in 3..13 {
                        blocks[Chunk::index(x, ground + 1, z)] = plants[(x + z) % plants.len()];
                    }
                }
            }
            chunks.insert(Chunk { pos, blocks });
            positions.push(pos);
        }
    }
    let (arena, meshes) = upload_scene(device, queue, &textures, &generator, &chunks, &positions);
    let scene = Scene {
        name: "models_and_plants",
        arena,
        meshes,
        origin: Vec3::ZERO,
        west: (Vec3::ZERO, Vec3::X),
        east: (Vec3::ZERO, Vec3::X),
        underground: 0.0,
        chunks: Some(chunks),
    };
    let floor = ground as f32 + 1.0;
    let camera = (Vec3::new(30.5, floor + 9.0, 33.0), Vec3::new(24.5, floor, 25.0));
    for (when, t) in [("1324", 13.4f32 / 24.0), ("golden", 0.70)] {
        rig.knobs.hard_shadows.set(false);
        rig.frame(Mode::Step(Quality::Balanced, false), &scene, camera, t);
        let unshadowed = rig.read();
        for (case, hard) in [("soft", false), ("hard", true)] {
            rig.knobs.hard_shadows.set(hard);
            rig.frame(Mode::Step(Quality::Balanced, true), &scene, camera, t);
            let shot = rig.read();
            shot.save(format!("{out}/cast_{when}_{case}.png")).expect("write png");
            let mut red = shot.clone();
            for (lit, (dark, into)) in unshadowed.pixels().zip(shot.pixels().zip(red.pixels_mut())) {
                let drop: i32 = (0..3).map(|c| i32::from(lit[c]) - i32::from(dark[c])).sum();
                if drop > 24 {
                    *into = image::Rgba([230, 30, 30, 255]);
                }
            }
            red.save(format!("{out}/cast_{when}_{case}_red.png")).expect("write png");
        }
    }
    rig.knobs.hard_shadows.set(false);
    // The two drying racks up close, with nothing behind them: from the
    // front, three quarters, and end on, where the A of a frame is seen.
    for (name, eye, at) in [
        ("rack_front", Vec3::new(22.0, floor + 1.4, 25.2), Vec3::new(22.0, floor + 0.6, 21.5)),
        ("rack_quarter", Vec3::new(26.2, floor + 1.7, 24.6), Vec3::new(22.5, floor + 0.5, 21.5)),
        ("rack_end", Vec3::new(26.8, floor + 1.0, 21.5), Vec3::new(23.5, floor + 0.55, 21.5)),
        ("rack_above", Vec3::new(21.8, floor + 3.2, 23.8), Vec3::new(22.0, floor + 0.4, 21.5)),
    ] {
        rig.frame(Mode::Step(Quality::Balanced, true), &scene, (eye, at), 13.4 / 24.0);
        rig.read().save(format!("{out}/{name}.png")).expect("write png");
    }
    println!("pictures in {out}");
}

/// **The three reports of one evening, in one scene, at the player's own
/// settings**: "у слоёв с листвой баги, у растений баги с тенями, в
/// пещерах проблемы с тенями".
///
/// ```text
/// PLANT_SHADOWS=all GPU_REPRO_DIR=C:/absolute/dir cargo test -p primitive_client --lib \
///     what_layers_plants_and_caves_cast -- --ignored --nocapture
/// ```
///
/// A meadow with a terrace whose edge is a row of turf lips (a quarter, a
/// half and three quarters high), and on the lips, on the terrace and on
/// the flat ground below it the same row of things: a tuft, a flower, snow,
/// fallen leaves, ash, a fern, fireweed two cells tall. Fallen leaves of
/// every wood, an oak with its litter under it, a plot of sand with three
/// plants on it, a roof of slabs and one of stairs. Beside them a stone
/// hill with a tunnel into a room lit by a fire, the room's sunward wall
/// one block thick. Every view at 13:24, the golden hour and dusk, with the
/// shadows off, at the Hard step and at the Soft one, and again with the
/// plants' shadows at `trees` whatever `PLANT_SHADOWS` says, to tell a
/// plant's own shadow from anything else; and a picture of what each took
/// from the unshadowed frame, red where it took light and cyan where it
/// *gave* it, which a shadow never should. `LAYER_VIEWS` picks views by
/// name; `SHADOW_MAP_WGSL=<an older shader.wgsl>` draws the shadowed frames
/// through it, for a before picture from this binary.
#[test]
#[ignore = "a tool: needs a GPU; photographs leaf layers, plants and a cave in the sun"]
fn what_layers_plants_and_caves_cast() {
    use primitive_shared::dig::lowered;
    use primitive_shared::types::{
        in_wood, BlockId, Chunk, BLOCK_ASH, BLOCK_DIRT, BLOCK_FERN, BLOCK_FIREWEED, BLOCK_FLOWER, BLOCK_GRASS,
        BLOCK_LEAF_LITTER, BLOCK_LEAVES, BLOCK_LOG, BLOCK_SNOW_COVER, BLOCK_STONE,
        BLOCK_TALL_GRASS, CHUNK_VOLUME, PLANT_TOP,
    };
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let settings = player_settings();
    println!(
        "the player's settings: fov {}, anisotropy {}, msaa {}, shadows {:?}, plants {:?} (the tool reads PLANT_SHADOWS: {:?}), lighting {:?}",
        settings.fov_degrees,
        settings.anisotropy,
        settings.msaa,
        settings.shadows,
        settings.plant_shadows,
        plant_shadows_from_env(),
        settings.lighting
    );
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    crate::logic::models::load(assets);
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let (width, height) = (1280u32, 720u32);
    let rig = Rig::new(device, queue, &textures, width, height, settings.msaa.max(1));
    rig.knobs.fov_degrees.set(Some(settings.fov_degrees));
    rig.knobs.ambient_occlusion.set(Some(settings.ambient_occlusion));
    let generator = WorldGen::new(1337);

    const G: usize = 63;
    let row = |x: usize| -> Vec<BlockId> {
        match x % 7 {
            0 => vec![BLOCK_TALL_GRASS],
            1 => vec![BLOCK_FLOWER],
            2 => vec![BLOCK_SNOW_COVER],
            3 => vec![BLOCK_LEAF_LITTER],
            4 => vec![BLOCK_ASH],
            5 => vec![BLOCK_FERN],
            _ => vec![BLOCK_FIREWEED, BLOCK_FIREWEED | PLANT_TOP],
        }
    };
    // Four chunks east to west: the meadow, the hill, and open ground past
    // the hill for its tunnel to take its sky from.
    let mut chunks = ChunkManager::new(4);
    let mut positions = Vec::new();
    for cz in 0..3i32 {
        for cx in 0..4i32 {
            let pos = ChunkPos::new(cx, cz);
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            let mut set = |x: usize, y: usize, z: usize, block: BlockId| blocks[Chunk::index(x, y, z)] = block;
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    for y in 0..=G {
                        set(x, y, z, match G - y {
                            0 => BLOCK_GRASS,
                            1..=3 => BLOCK_DIRT,
                            _ => BLOCK_STONE,
                        });
                    }
                }
            }
            if (cx, cz) == (1, 1) {
                // The terrace: z 1..6 a block up, its edge at z 7 a row of lips.
                for x in 1..15 {
                    for z in 1..7 {
                        set(x, G, z, BLOCK_DIRT);
                        set(x, G + 1, z, BLOCK_GRASS);
                    }
                    let quarters = [2u8, 3, 1][(x - 1) / 5 % 3];
                    set(x, G, 7, BLOCK_DIRT);
                    set(x, G + 1, 7, lowered(BLOCK_GRASS, quarters));
                    for (dy, &b) in row(x).iter().enumerate() {
                        set(x, G + 2 + dy, 7, b);
                        set(x, G + 2 + dy, 5, b);
                        set(x, G + 1 + dy, 9, b);
                    }
                }
                // Fallen leaves of every wood, two cells of each.
                for x in 1..15 {
                    let wood = (x - 1) / 2 % primitive_shared::wood::WOODS.len();
                    set(x, G + 1, 11, in_wood(BLOCK_LEAF_LITTER, wood));
                    set(x, G + 1, 12, in_wood(BLOCK_LEAF_LITTER, wood));
                }
            }
            if (cx, cz) == (1, 2) {
                // An oak with its litter under it.
                for y in G + 1..G + 6 {
                    set(8, y, 4, BLOCK_LOG);
                }
                for x in 5..12 {
                    for z in 1..8 {
                        for y in G + 5..G + 8 {
                            if (x, z) != (8, 4) || y > G + 5 {
                                set(x, y, z, BLOCK_LEAVES);
                            }
                        }
                        if (x, z) != (8, 4) {
                            set(x, G + 1, z, BLOCK_LEAF_LITTER);
                        }
                    }
                }
            }
            if (cx, cz) == (1, 0) {
                // A plot of sand with a tuft, fireweed and a flower on it:
                // pale enough that a plant's shadow is seen to start at
                // its foot or not.
                for x in 2..14 {
                    for z in 5..13 {
                        set(x, G, z, primitive_shared::types::BLOCK_SAND);
                    }
                }
                set(4, G + 1, 9, BLOCK_TALL_GRASS);
                set(7, G + 1, 9, BLOCK_FIREWEED);
                set(7, G + 2, 9, BLOCK_FIREWEED | PLANT_TOP);
                set(10, G + 1, 9, BLOCK_FLOWER);
            }
            if (cx, cz) == (0, 1) {
                // Things short of a whole block: a roof of slabs and one of
                // stairs on stone posts, and a stone wall whose top course
                // is a lip -- beside a wall of snow, which is whole.
                for (x0, z0, roof) in [
                    (3usize, 3usize, primitive_shared::types::BLOCK_TILE_SLAB),
                    (3, 9, primitive_shared::types::faced(primitive_shared::types::BLOCK_COBBLESTONE_STAIRS, primitive_shared::types::Facing::West)),
                ] {
                    for x in x0..x0 + 5 {
                        for z in z0..z0 + 5 {
                            set(x, G + 3, z, roof);
                        }
                    }
                    for (x, z) in [(x0, z0), (x0 + 4, z0), (x0, z0 + 4), (x0 + 4, z0 + 4)] {
                        set(x, G + 1, z, BLOCK_STONE);
                        set(x, G + 2, z, BLOCK_STONE);
                    }
                }
                for z in 2..14 {
                    set(11, G + 1, z, primitive_shared::types::BLOCK_SNOW);
                    set(11, G + 2, z, primitive_shared::types::BLOCK_SNOW);
                    set(13, G + 1, z, BLOCK_STONE);
                    set(13, G + 2, z, lowered(BLOCK_STONE, 2));
                }
            }
            if (cx, cz) == (2, 1) {
                // A stone hill east of the meadow, so its evening shadow
                // falls away from it: x 3..15, twelve high, with grass on
                // top; a tunnel in from +x at z 7..8, and a room x 4..8
                // behind a wall one block thick (x 3) toward the
                // afternoon sun.
                for x in 3..16 {
                    for z in 1..15 {
                        for y in G + 1..G + 12 {
                            set(x, y, z, BLOCK_STONE);
                        }
                        set(x, G + 12, z, BLOCK_GRASS);
                    }
                }
                for x in 4..9 {
                    for z in 4..12 {
                        for y in G + 1..G + 4 {
                            set(x, y, z, BLOCK_AIR);
                        }
                    }
                }
                for x in 9..16 {
                    for z in 7..9 {
                        for y in G + 1..G + 3 {
                            set(x, y, z, BLOCK_AIR);
                        }
                    }
                }
                set(5, G + 1, 5, primitive_shared::types::BLOCK_CAMPFIRE_LIT);
                // ...and a gallery with no fire in it, a block wide, in
                // from +x at z 13: what the sky alone lights, and the few
                // sixteenths of it that reach its far end.
                for x in 4..16 {
                    for y in G + 1..G + 3 {
                        set(x, y, 13, BLOCK_AIR);
                    }
                }
            }
            chunks.insert(Chunk { pos, blocks });
            positions.push(pos);
        }
    }
    let (arena, meshes) = upload_scene(device, queue, &textures, &generator, &chunks, &positions);
    let scene = Scene {
        name: "layers_plants_caves",
        arena,
        meshes,
        origin: Vec3::ZERO,
        west: (Vec3::ZERO, Vec3::X),
        east: (Vec3::ZERO, Vec3::X),
        underground: 0.0,
        chunks: Some(chunks),
    };
    let floor = G as f32 + 1.0;
    let views = [
        ("lips", Vec3::new(24.0, floor + 2.4, 29.5), Vec3::new(24.0, floor + 0.6, 23.0)),
        ("lips_close", Vec3::new(21.5, floor + 1.6, 26.0), Vec3::new(20.5, floor + 0.9, 23.0)),
        ("lips_from_x", Vec3::new(34.0, floor + 2.0, 25.5), Vec3::new(24.0, floor + 0.8, 23.0)),
        ("flower_close", Vec3::new(24.5, floor + 0.9, 26.9), Vec3::new(24.5, floor + 0.35, 25.5)),
        ("lip_flower_close", Vec3::new(24.5, floor + 1.4, 25.2), Vec3::new(24.5, floor + 0.85, 23.5)),
        ("fireweed_foot", Vec3::new(24.2, floor + 1.3, 28.2), Vec3::new(23.2, floor + 0.3, 25.5)),
        ("fern_close", Vec3::new(21.5, floor + 1.0, 27.0), Vec3::new(21.5, floor + 0.4, 25.5)),
        ("sand_plot", Vec3::new(23.5, floor + 1.8, 13.5), Vec3::new(23.5, floor, 9.0)),
        ("partial_roofs", Vec3::new(7.0, floor + 3.5, 35.0), Vec3::new(8.0, floor, 24.0)),
        ("slab_roof", Vec3::new(13.0, floor + 3.0, 13.0), Vec3::new(5.0, floor, 21.0)),
        ("litter", Vec3::new(22.0, floor + 2.5, 31.5), Vec3::new(22.0, floor, 27.5)),
        ("oak", Vec3::new(30.0, floor + 2.6, 45.5), Vec3::new(24.0, floor + 0.5, 37.0)),
        ("cave_tunnel", Vec3::new(46.5, floor + 1.5, 24.0), Vec3::new(38.0, floor + 0.6, 22.0)),
        ("cave_room", Vec3::new(39.8, floor + 1.6, 26.5), Vec3::new(35.5, floor + 0.5, 20.5)),
        ("cave_dark", Vec3::new(46.5, floor + 1.4, 29.5), Vec3::new(37.0, floor + 0.7, 29.5)),
        ("cave_from_outside", Vec3::new(24.0, floor + 5.0, 24.0), Vec3::new(36.0, floor + 2.0, 24.0)),
    ];
    let wanted = std::env::var("LAYER_VIEWS").ok();
    let chosen = |name: &str| wanted.as_ref().is_none_or(|list| list.split(',').any(|w| name.contains(w.trim())));
    let quality = settings.lighting;
    let mut brightened_caves = Vec::new();
    for (view, eye, at) in views.iter().filter(|(view, ..)| chosen(view)) {
        for (when, t) in [("1324", 13.4f32 / 24.0), ("golden", 0.70), ("dusk", 0.725)] {
            let sun = crate::engine::sky::Sky::new(t, 900.0).sun_direction();
            rig.knobs.hard_shadows.set(false);
            rig.frame(Mode::Step(quality, false), &scene, (*eye, *at), t);
            let unshadowed = rig.read();
            unshadowed.save(format!("{out}/{view}_{when}_off.png")).expect("write png");
            for (case, hard, plants) in [("hard", true, None), ("soft", false, None), ("hard_trees", true, Some("trees")), ("soft_trees", false, Some("trees"))] {
                let asked = std::env::var("PLANT_SHADOWS").ok();
                if let Some(plants) = plants {
                    std::env::set_var("PLANT_SHADOWS", plants);
                }
                rig.knobs.hard_shadows.set(hard);
                // The volume is kept by scene and corner, not by which
                // plants it was gathered for.
                *rig.lamp_cache.borrow_mut() = None;
                rig.lamp_uploaded.set(None);
                rig.frame(Mode::Step(quality, true), &scene, (*eye, *at), t);
                let shot = rig.read();
                match asked {
                    Some(asked) => std::env::set_var("PLANT_SHADOWS", asked),
                    None => std::env::remove_var("PLANT_SHADOWS"),
                }
                shot.save(format!("{out}/{view}_{when}_{case}.png")).expect("write png");
                let mut red = shot.clone();
                let (mut darker, mut lighter) = (0usize, 0usize);
                for (lit, (dark, into)) in unshadowed.pixels().zip(shot.pixels().zip(red.pixels_mut())) {
                    let drop: i32 = (0..3).map(|c| i32::from(lit[c]) - i32::from(dark[c])).sum();
                    if drop > 24 {
                        *into = image::Rgba([230, 30, 30, 255]);
                        darker += 1;
                    } else if drop < -24 {
                        *into = image::Rgba([30, 200, 230, 255]);
                        lighter += 1;
                    }
                }
                red.save(format!("{out}/{view}_{when}_{case}_red.png")).expect("write png");
                println!("{view} {when} {case}: sun y {:.3}, {darker} pixels darker, {lighter} lighter", -sun.y);
                // **Under rock a shadow only takes light away.** Outdoors a
                // face beside a wall is rightly lit brighter with the
                // shadows on (`sun_sky`); under the hill it was the sun
                // lighting walls through the rock -- 409 thousand pixels
                // of a room with no fire in it, at dusk.
                if view.starts_with("cave_") && *view != "cave_from_outside" {
                    brightened_caves.push((format!("{view} {when} {case}"), lighter));
                }
            }
        }
    }
    let lit_by_the_hill: Vec<_> = brightened_caves.iter().filter(|(_, lighter)| *lighter > 5_000).collect();
    assert!(lit_by_the_hill.is_empty(), "a cave came out brighter with shadows on: {lit_by_the_hill:?}");
    rig.knobs.hard_shadows.set(false);
    println!("pictures in {out}");
}

/// A door's two halves, bottom and top, as `types::door_partner` pairs them.
fn t_door_halves(lower: primitive_shared::types::BlockId) -> (primitive_shared::types::BlockId, primitive_shared::types::BlockId) {
    primitive_shared::types::door_partner((0, 0, 0), lower).map_or((lower, lower), |(_, top)| (lower, top))
}

/// `PLANT_SHADOWS=off|trees|all` for any tool's shadowed frames, as
/// `ClientSettings::plant_shadows` names them; the default otherwise.
fn plant_shadows_from_env() -> crate::engine::shadow::PlantShadows {
    use crate::engine::shadow::PlantShadows;
    match std::env::var("PLANT_SHADOWS").as_deref() {
        Ok("off") => PlantShadows::Off,
        Ok("all") => PlantShadows::All,
        _ => PlantShadows::Trees,
    }
}

/// The settings the player plays with, read from the repository's own
/// `client_settings.toml` -- their field of view and their anisotropy,
/// not the defaults, because a picture taken at the defaults is a
/// picture of a game nobody is running.
fn player_settings() -> crate::settings::ClientSettings {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../client_settings.toml");
    let mut settings = std::fs::read_to_string(path)
        .ok()
        .map(|text| toml::from_str::<crate::settings::ClientSettings>(&text).expect("the player's settings parse"))
        .unwrap_or_default();
    settings.sanitize();
    settings
}

/// A flat plain of one block, `side` chunks along each edge, its surface
/// at `top`: what a distant plane is, with nothing on it to look at but
/// itself.
fn plain(block: primitive_shared::types::BlockId, side: i32, top: i32) -> (ChunkManager, Vec<ChunkPos>) {
    use primitive_shared::types::{Chunk, BLOCK_STONE, CHUNK_VOLUME};
    let mut manager = ChunkManager::new(side);
    let mut positions = Vec::new();
    for cz in 0..side {
        for cx in 0..side {
            let pos = ChunkPos::new(cx, cz);
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    for y in 0..=top as usize {
                        blocks[Chunk::index(x, y, z)] = if y as i32 > top - 3 { block } else { BLOCK_STONE };
                    }
                }
            }
            manager.insert(Chunk { pos, blocks });
            positions.push(pos);
        }
    }
    (manager, positions)
}

/// **"при прыжке на дистанции в плоскости видны искажения": a jump,
/// photographed over a flat plain that runs to the fog.**
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir cargo test --release -p primitive_client --lib \
///     what_a_jump_does_to_a_distant_plane -- --ignored --nocapture
/// ```
///
/// Two hundred and twenty-four blocks of sand, nothing standing on it,
/// the player's own settings, and one camera that does nothing but rise
/// through a jump's arc -- the same yaw, the same pitch, the same x and
/// z. Every frame of the arc is drawn and each compared with the one
/// before it: how many pixels moved by three levels of 255 or more, and
/// how rough each row of the ground is (the standard deviation of
/// luminance along it, which over a flat plain of one material is
/// entirely the renderer's doing).
///
/// The rows are read at fixed heights of the picture, which over a
/// plain is fixed distance: near the bottom is a few blocks away and
/// just under the horizon is a hundred and more.
///
/// **Drawn twice: as the game draws it, and with the blocks' own shade
/// taken out** (`BLOCK_VARIATION`, the ablation named by
/// [`MOTTLE_ABLATION`]). That second row is the control the first is
/// read against -- a per-pixel hash of the cell under the fragment has
/// no mip chain, so where a cell is smaller than a pixel it is sampled
/// far under its own spacing, and every pixel of a far plain draws a
/// different lottery the moment the eye moves.
#[test]
#[ignore = "a tool: needs a GPU; draws a jump over a flat plain and counts what the plane does"]
fn what_a_jump_does_to_a_distant_plane() {
    use primitive_shared::types::BLOCK_SAND;
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let settings = player_settings();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let (width, height) = (1920u32, 1080u32);
    let rig = Rig::with_ablations(device, queue, &textures, width, height, settings.msaa.max(1), true);
    rig.knobs.fov_degrees.set(Some(settings.fov_degrees));
    rig.knobs.ambient_occlusion.set(Some(settings.ambient_occlusion));
    let generator = WorldGen::new(1337);
    let (chunks, positions) = plain(BLOCK_SAND, 14, 63);
    let (arena, meshes) = upload_scene(device, queue, &textures, &generator, &chunks, &positions);
    let stand = Vec3::new(16.5, 64.0, 112.5);
    let scene = Scene {
        name: "plain",
        arena,
        meshes,
        origin: Vec3::ZERO,
        west: (stand, stand),
        east: (stand, stand),
        underground: 0.0,
        chunks: Some(chunks),
    };
    // A jump's rise, as the game's own physics draws it: up 1.25 blocks,
    // fast at the start and slowing to nothing at the top.
    let arc: Vec<f32> = (0..10)
        .map(|i| {
            let t = i as f32 / 9.0;
            1.25 * (1.0 - (1.0 - t) * (1.0 - t))
        })
        .collect();
    // The eye looks along +x, a hair down, so the plain runs from under
    // the feet to the fog and the horizon sits in the upper third.
    let toward = Vec3::new(60.0, -4.0, 0.0);
    // Where to read the ground: fractions of the picture's height,
    // from just under the horizon to a few blocks in front of the feet.
    let rows = [0.56f32, 0.62, 0.70, 0.85];
    let row_luma = |image: &image::RgbaImage, y: u32| -> (f32, Vec<f32>) {
        let values: Vec<f32> = (0..image.width()).map(|x| screen_luma(image.get_pixel(x, y))).collect();
        let mean = values.iter().sum::<f32>() / values.len() as f32;
        let variance = values.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / values.len() as f32;
        (variance.sqrt(), values)
    };
    // **Both rows at the Balanced step**, because that is the step the
    // ablation's pipelines are built at: the first run read High
    // against a Balanced ablation and was measuring the lighting step
    // as much as the hash.
    for (label, mode) in
        [("as_drawn", Mode::Step(Quality::Balanced, false)), ("without_mottle", Mode::Without(MOTTLE_ABLATION))]
    {
        let mut shots: Vec<image::RgbaImage> = Vec::new();
        for (i, &up) in arc.iter().enumerate() {
            let eye = stand + Vec3::Y * (1.62 + up);
            rig.frame(mode, &scene, (eye, eye + toward), 0.5);
            let shot = rig.read();
            if i == 0 || i == arc.len() - 1 {
                shot.save(format!("{out}/jump_{label}_{i}.png")).expect("write png");
            }
            shots.push(shot);
        }
        let mut worst = 0u32;
        let mut changed = vec![0u32; (width * height) as usize];
        for pair in shots.windows(2) {
            let mut count = 0u32;
            for (i, (a, b)) in pair[0].pixels().zip(pair[1].pixels()).enumerate() {
                let apart = (0..3).map(|c| (i32::from(a[c]) - i32::from(b[c])).abs()).max().unwrap_or(0);
                if apart >= 3 {
                    count += 1;
                    changed[i] += 1;
                }
            }
            worst = worst.max(count);
        }
        let share = f64::from(worst) / f64::from(width * height) * 100.0;
        let roughness: Vec<String> = rows
            .iter()
            .map(|&at| {
                let y = (at * height as f32) as u32;
                let (rough, first) = row_luma(&shots[0], y);
                let (_, last) = row_luma(shots.last().expect("frames"), y);
                let moved = last.iter().zip(&first).map(|(a, b)| (a - b).abs()).sum::<f32>() / first.len() as f32;
                format!("row {at:.2}: rough {rough:.2}, moved {moved:.2}")
            })
            .collect();
        // Black never changed, white changed on every step of the arc.
        let steps = arc.len() as u32 - 1;
        let map = image::RgbaImage::from_fn(width, height, |x, y| {
            let v = (changed[(y * width + x) as usize] * 255 / steps) as u8;
            image::Rgba([v, v, v, 255])
        });
        map.save(format!("{out}/jump_{label}_changed.png")).expect("write png");
        println!("{label}: the worst pair of frames moved {share:.2}% of the picture by 3+ levels | {}", roughness.join(" | "));
    }
    println!("pictures in {out}");
}

/// **"тени от листвы мягкие": what a crown throws, and what decides it.**
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir cargo test --release -p primitive_client --lib \
///     what_a_canopy_casts -- --ignored --nocapture
/// ```
///
/// A meadow with four trees standing away from the camera at ten,
/// thirty, sixty-five and ninety-five blocks, and beside each a pillar
/// of whole blocks of exactly the same height -- so that a crown's
/// shadow and a block's lie side by side in one picture, at one
/// distance, under one sun, and the only difference between them is
/// what is casting.
///
/// **And a tall grove behind the camera**, out of the picture and
/// inside the volume the Hard step walks (`lamp_shadow::SIDE`, sixty-four
/// cells about the eye). It is there because the walk ends at the
/// highest thing in the *whole* volume (`Volume::top`): in a wood, a ray
/// has to climb over the tallest crown for sixty-four blocks around
/// before the walk will call it open sky, and a meadow with one small
/// tree on it does not ask that question at all. The first version of
/// this tool had no grove and reported every edge cell-sharp.
///
/// Three frames of each case: the Soft step, the Hard step, and the
/// Hard step with the volume withheld (`Knobs::no_voxel_sun`) so that
/// the map answers everything. **A hard shadow that is identical to the
/// third frame is one the map decided**, and the edge measured under it
/// is the map's edge and not the grid's.
///
/// The number printed is the **edge**: walking the ground out along the
/// sun's run from the caster's foot, how many blocks it takes the
/// luminance to cross from a tenth of the step to nine tenths of it. The
/// grid's answer is a hard 0 or 1 a cell at a time; the map's is a
/// filtered compare over a texel, about a tenth of a block, which up
/// close is a visible gradient.
#[test]
#[ignore = "a tool: needs a GPU; photographs a crown's shadow beside a block's, hard and soft"]
fn what_a_canopy_casts() {
    use primitive_shared::types::{Chunk, BLOCK_DIRT, BLOCK_GRASS, BLOCK_LEAVES, BLOCK_LOG, BLOCK_STONE, CHUNK_VOLUME};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let settings = player_settings();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let (width, height) = (1920u32, 1080u32);
    let rig = Rig::new(device, queue, &textures, width, height, settings.msaa.max(1));
    rig.knobs.fov_degrees.set(Some(settings.fov_degrees));
    rig.knobs.ambient_occlusion.set(Some(settings.ambient_occlusion));
    let generator = WorldGen::new(1337);

    let ground = 63i32;
    let side = 10i32;
    // `(x, z, how high the crown's top stands over the ground)`.
    let trees: [(i32, i32, i32); 4] = [(32, 86, 8), (52, 86, 8), (87, 86, 8), (117, 86, 8)];
    let pillars: [(i32, i32, i32); 4] = [(32, 74, 8), (52, 74, 8), (87, 74, 8), (117, 74, 8)];
    let mut chunks = ChunkManager::new(side);
    let mut positions = Vec::new();
    for cz in 0..side {
        for cx in 0..side {
            let pos = ChunkPos::new(cx, cz);
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    let (wx, wz) = (cx * CHUNK_SIZE_X as i32 + x as i32, cz * CHUNK_SIZE_Z as i32 + z as i32);
                    for y in 0..=ground as usize {
                        blocks[Chunk::index(x, y, z)] = match ground - y as i32 {
                            0 => BLOCK_GRASS,
                            1..=3 => BLOCK_DIRT,
                            _ => BLOCK_STONE,
                        };
                    }
                    // The tall grove behind the camera, which is what
                    // makes the walk have to climb: crowns topping out
                    // twenty-six blocks over the meadow.
                    let mut put = |(tx, tz, high): (i32, i32, i32)| {
                        if (wx, wz) == (tx, tz) {
                            for y in (ground + 1)..=(ground + high - 2) {
                                blocks[Chunk::index(x, y as usize, z)] = BLOCK_LOG;
                            }
                        }
                        let (dx, dz) = (wx - tx, wz - tz);
                        if dx.abs() <= 2 && dz.abs() <= 2 && dx.abs() + dz.abs() <= 3 {
                            for y in (ground + high - 2)..=(ground + high) {
                                if blocks[Chunk::index(x, y as usize, z)] == BLOCK_AIR {
                                    blocks[Chunk::index(x, y as usize, z)] = BLOCK_LEAVES;
                                }
                            }
                        }
                    };
                    for grove_z in [66, 78, 90, 102] {
                        for grove_x in [4, 12] {
                            put((grove_x, grove_z, 26));
                        }
                    }
                    for tree in trees {
                        put(tree);
                    }
                    for (px, pz, high) in pillars {
                        if (wx, wz) == (px, pz) {
                            for y in (ground + 1)..=(ground + high) {
                                blocks[Chunk::index(x, y as usize, z)] = BLOCK_STONE;
                            }
                        }
                    }
                }
            }
            chunks.insert(Chunk { pos, blocks });
            positions.push(pos);
        }
    }
    let (arena, meshes) = upload_scene(device, queue, &textures, &generator, &chunks, &positions);
    let scene = Scene {
        name: "canopy",
        arena,
        meshes,
        origin: Vec3::ZERO,
        west: (Vec3::ZERO, Vec3::X),
        east: (Vec3::ZERO, Vec3::X),
        underground: 0.0,
        chunks: Some(chunks),
    };
    let eye = Vec3::new(22.5, ground as f32 + 1.0 + 1.62, 80.5);
    let camera = (eye, eye + Vec3::new(40.0, -6.0, 3.0));
    let aspect = width as f32 / height as f32;
    let view_proj = glam::Mat4::perspective_rh(settings.fov_degrees.to_radians(), aspect, 0.1, 1000.0)
        * glam::Mat4::look_at_rh(camera.0, camera.1, Vec3::Y);
    let pixel_of = |p: Vec3| -> Option<(u32, u32)> {
        let clip = view_proj * p.extend(1.0);
        let ndc = clip.truncate() / clip.w;
        let (x, y) = ((ndc.x * 0.5 + 0.5) * width as f32, (0.5 - ndc.y * 0.5) * height as f32);
        (clip.w > 0.0 && (0.0..width as f32).contains(&x) && (0.0..height as f32).contains(&y))
            .then_some((x as u32, y as u32))
    };
    // `(name, time of day)`: the sun high, halfway down, and at the
    // golden hour, because the run of a ray is the whole question.
    let hours = [("1324", 13.4f32 / 24.0), ("evening", 0.62), ("golden", 0.70)];
    // `(name, hard, the volume withheld)`.
    let cases = [("soft", false, false), ("hard", true, false), ("hard_map_only", true, true)];
    for (when, t) in hours {
        let sun = crate::engine::sky::Sky::new(t, 900.0).sun_direction();
        let run = Vec3::new(-sun.x / sun.y, 0.0, -sun.z / sun.y);
        let mut shots = Vec::new();
        for (case, hard, map_only) in cases {
            rig.knobs.hard_shadows.set(hard);
            rig.knobs.no_voxel_sun.set(map_only);
            rig.frame(Mode::Step(Quality::High, true), &scene, camera, t);
            let shot = rig.read();
            shot.save(format!("{out}/canopy_{when}_{case}.png")).expect("write png");
            shots.push((case, shot));
        }
        rig.knobs.hard_shadows.set(false);
        rig.knobs.no_voxel_sun.set(false);
        // How far the hard frame and the map-only one differ at all:
        // nought means the walk decided nothing in this frame.
        let (hard_shot, map_shot) = (&shots[1].1, &shots[2].1);
        let differing = hard_shot
            .pixels()
            .zip(map_shot.pixels())
            .filter(|(a, b)| (0..3).any(|c| (i32::from(a[c]) - i32::from(b[c])).abs() >= 2))
            .count();
        println!(
            "{when}: the walk decided {:.1}% of the picture (the rest is the map's)",
            differing as f64 / f64::from(width * height) * 100.0
        );
        for (case, shot) in &shots {
            for (what, casters) in [("leaves", trees), ("stone", pillars)] {
                let edges: Vec<String> = casters
                    .iter()
                    .map(|&(cx, cz, high)| {
                        let foot = Vec3::new(cx as f32 + 0.5, ground as f32 + 1.001, cz as f32 + 0.5);
                        let reach = run.length() * high as f32 + 5.0;
                        let along = run.normalize();
                        let profile: Vec<f32> = (0..400)
                            .filter_map(|i| {
                                let p = foot + along * (reach * i as f32 / 399.0);
                                pixel_of(p).map(|(x, y)| screen_luma(shot.get_pixel(x, y)))
                            })
                            .collect();
                        if profile.len() < 200 {
                            return format!("{}: off the picture", cx);
                        }
                        let step = reach / 399.0;
                        let (low, high_luma) = profile.iter().fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
                        if high_luma - low < 4.0 {
                            return format!("{}: no shadow found", cx);
                        }
                        let at = |share: f32| {
                            let level = low + (high_luma - low) * share;
                            // From the far end back, so the edge found
                            // is the one the shadow *ends* at and not a
                            // dark texel of the grass on the way out.
                            profile.iter().rposition(|v| *v <= level).unwrap_or(0) as f32 * step
                        };
                        let ninety = profile.iter().rposition(|v| *v <= low + (high_luma - low) * 0.9).unwrap_or(0);
                        let ten = profile[..=ninety].iter().rposition(|v| *v <= low + (high_luma - low) * 0.1).unwrap_or(0);
                        let _ = at;
                        format!("{}: {:.3}", cx, (ninety as f32 - ten as f32) * step)
                    })
                    .collect();
                println!("  {when} {case} {what} edge in blocks at x = {}", edges.join(", "));
            }
        }
    }
    println!("pictures in {out}");
}

/// **The night sky, drawn through the real pipeline: before and after.**
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir NIGHT_TAG=after cargo test -p primitive_client --lib \
///     what_the_night_sky_looks_like -- --ignored --nocapture
/// ```
///
/// Written for the horizon extinction, the airglow and the moon's halo
/// (`clear_sky`): a moonless night looking along the horizon and at the
/// zenith, a full moon in view, and dusk. Each picture is
/// `<NIGHT_TAG>_<seat>.png`, so a run before the change and a run after it
/// sit side by side. The mean colour of each is printed: the moonless
/// night's has to stay as dark as it was.
#[test]
#[ignore = "a tool: needs a GPU; writes the night sky's seats to GPU_REPRO_DIR"]
fn what_the_night_sky_looks_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("NIGHT_TAG").unwrap_or_else(|_| "night".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 4).expect("textures load");
    let rig = Rig::new(device, queue, &textures, 1280, 720, 1);
    let scene = bare_sky(device);
    rig.knobs.latitude.set(Some(45.0));
    rig.knobs.cloudiness.set(Some(-1.0));
    textures.clouds().paint_stars(queue, 1337);
    let sky_at = |when: f32| {
        let mut sky = crate::engine::sky::Sky::new(when.rem_euclid(1.0), 900.0);
        sky.on_time_sync(when.rem_euclid(1.0), when);
        sky
    };
    let mean = |shot: &image::RgbaImage| {
        let n = f64::from(shot.width() * shot.height());
        let sum = shot.pixels().fold([0.0f64; 3], |s, p| [s[0] + f64::from(p[0]), s[1] + f64::from(p[1]), s[2] + f64::from(p[2])]);
        [sum[0] / n, sum[1] / n, sum[2] / n]
    };
    // (name, days, time of day, look, field of view)
    let mut seats: Vec<(&str, f32, f32, Vec3, f32)> = Vec::new();
    // Moonless: day 5 at midnight (the other tool's new moon).
    seats.push(("moonless_horizon", 5.0, 0.0, Vec3::new(0.0, 0.09, -1.0).normalize(), 90.0));
    seats.push(("moonless_zenith", 5.0, 0.0, Vec3::new(0.0, 1.0, -0.001).normalize(), 90.0));
    // A full moon, at the moment of day 1 it stands highest in the dark.
    let full_when = (0..400)
        .map(|i| 0.5 + i as f32 / 400.0)
        .filter(|&h| sky_at(h).sun_elevation() < -0.3)
        .max_by(|&a, &b| (-sky_at(a).moon_direction().y).total_cmp(&-sky_at(b).moon_direction().y))
        .unwrap_or(1.0);
    let moon_dir = -sky_at(full_when).moon_direction();
    println!("full moon at {full_when:.3}: moon y {:.2}, moonlight {:.2}", moon_dir.y, sky_at(full_when).moonlight());
    seats.push(("full_moon", full_when, full_when.rem_euclid(1.0), moon_dir, 70.0));
    // Dusk: the sun a few degrees down, looking toward where it set.
    let dusk_when = (0..400)
        .map(|i| 0.5 + i as f32 / 800.0)
        .min_by(|&a, &b| (sky_at(a).sun_elevation() + 0.12).abs().total_cmp(&(sky_at(b).sun_elevation() + 0.12).abs()))
        .unwrap_or(0.75);
    let sun = sky_at(dusk_when).sun_direction();
    println!("dusk at {dusk_when:.3}: sun elevation {:.3}", sky_at(dusk_when).sun_elevation());
    seats.push(("dusk", dusk_when, dusk_when, Vec3::new(-sun.x, 0.12, -sun.z).normalize(), 90.0));
    for (name, days, time, look, fov) in seats {
        rig.knobs.fov_degrees.set(Some(fov));
        rig.knobs.moon_days.set(Some(days));
        rig.frame(Mode::Step(Quality::High, false), &scene, (Vec3::ZERO, look * 10.0), time);
        let shot = rig.read();
        shot.save(format!("{out}/{tag}_{name}.png")).expect("write png");
        let m = mean(&shot);
        println!("{tag} {name}: mean rgb {:.2} {:.2} {:.2}", m[0], m[1], m[2]);
    }
    rig.knobs.fov_degrees.set(None);
    rig.knobs.latitude.set(None);
    rig.knobs.cloudiness.set(None);
    rig.knobs.moon_days.set(None);
    println!("pictures in {out}");
}
