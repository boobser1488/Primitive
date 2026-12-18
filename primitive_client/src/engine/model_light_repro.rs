//! **Models in the light**: whether the things standing in the world that
//! are not the world -- an animal, a dropped barrel, somebody else, the
//! thing in the player's own hand -- are lit by the sun the ground under
//! them is lit by, and whether a barrel is a barrel.
//!
//! ```text
//! MODEL_LIGHT_BEFORE_DIR=<a directory holding the old actor.wgsl and hand.wgsl> \
//! GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/shots/model-light \
//!     cargo test -p primitive_client --release --lib \
//!     what_models_look_like_in_the_light -- --ignored --nocapture
//!
//! MODEL_LIGHT_BEFORE_DIR=<same> cargo test -p primitive_client --release --lib \
//!     what_lit_models_cost -- --ignored --nocapture
//! ```
//!
//! Written for the report "освещение не работает на 3д модели, у предметов
//! нету 3д модели только блок или текстура". The lighting step's colours --
//! a golden key, a cool sky fill, the moonlit floor, the shoulder -- live in
//! `shade_lit` in `shader.wgsl`, and a model is lit by them only if the
//! pipeline that draws it runs that function. So the question is put to
//! every pipeline that draws a model, in one frame, beside terrain wearing
//! the same pictures: a barrel standing as a block next to a barrel dropped
//! on the grass, a deer on the same grass, a player in the shadow of a wall,
//! and the hand in the corner of the frame -- at golden hour and at sunset,
//! with the shadows off and on.
//!
//! **Before and after, from one binary.** The shaders other players and the
//! hand were drawn with before are gone from the tree, so
//! `MODEL_LIGHT_BEFORE_DIR` names a copy of them; with it every picture is
//! taken both ways and the cost is timed interleaved. The geometry half of
//! "before" is not a copy: `Entities::build_meshes_as` and
//! `Hand::build_into_as` with `carried_models: false` take the arms every
//! block without a model still takes, which are the arms a barrel took.
//!
//! A child of `renderer` for the reason `lod_repro` is: it fills the private
//! `Globals` and builds the private `DynamicMesh`.
//!
//! **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the
//! crate's own directory, and a relative one lands there.

use super::*;
use crate::engine::lighting::Quality;
use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood, Vertex};
use crate::engine::shadow::{LightView, ShadowMap};
use crate::logic::chunk_manager::ChunkManager;
use crate::logic::entities::Entities;
use crate::net::remote_players::RemotePlayers;
use primitive_shared::animals::Species;
use primitive_shared::lighting::LightMap;
use primitive_shared::protocol::{EntityKind, EntityState};
use primitive_shared::types::{
    bed_half, BlockId, Chunk, Facing, BLOCK_AIR, BLOCK_BARREL, BLOCK_BED, BLOCK_COBBLESTONE,
    BLOCK_DIRT, BLOCK_GRASS, BLOCK_JUG, BLOCK_SAND, BLOCK_STONE, BLOCK_TABLE, CHUNK_SIZE_X,
    CHUNK_SIZE_Z, CHUNK_VOLUME,
};
use primitive_shared::worldgen::WorldGen;
use wgpu::util::DeviceExt;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
/// For the fog: eight chunks puts its start well past the scene, so nothing
/// in these pictures is hazed and a colour is the light's and not the fog's.
const RENDER_DISTANCE: i32 = 8;
/// The player's field of view.
const FOV_DEGREES: f32 = 90.0;
/// The grass is the top of cell y = 3, so everything stands at four.
const GROUND: f32 = 4.0;
/// The corner of the nine chunks, which is also the render origin.
const ORIGIN: Vec3 = Vec3::new(-16.0, 0.0, -16.0);
/// Where the other player stands: in the shadow of the wall at golden hour.
const FIGURE: Vec3 = Vec3::new(3.2, GROUND, 13.5);

/// The blocks of the middle chunk, in its own coordinates, which for chunk
/// (0, 0) are the world's.
fn features() -> Vec<(usize, usize, usize, BlockId)> {
    let mut out = Vec::new();
    // A wall three high along the west edge. The sun sets in the west, so
    // at golden hour its shadow lies east across the first eight blocks.
    for z in 6..=16usize.min(CHUNK_SIZE_Z - 1) {
        for y in 4..=6 {
            out.push((1, y, z, BLOCK_COBBLESTONE));
        }
    }
    // The reference row, out of the shadow: the same pictures the dropped
    // things wear, standing as blocks.
    out.push((10, 4, 5, BLOCK_STONE));
    out.push((11, 4, 5, BLOCK_BARREL));
    out.push((12, 4, 5, BLOCK_JUG));
    out.push((13, 4, 5, BLOCK_TABLE));
    out.push((14, 4, 5, bed_half(Facing::South, false)));
    out.push((14, 4, 4, bed_half(Facing::South, true)));
    // Sand, which is where a warm light shows first.
    for x in 9..=13 {
        for z in 13..=15 {
            out.push((x, 3, z, BLOCK_SAND));
        }
    }
    out
}

struct World {
    arena: crate::engine::arena::Arena,
    meshes: HashMap<ChunkPos, GpuMesh>,
    light: LightMap,
    /// The blocks, for what asks the world rather than draws it: the ground
    /// under the feet of the body under the eye.
    chunks: ChunkManager,
}

fn world(device: &wgpu::Device, queue: &wgpu::Queue, textures: &TextureManager) -> World {
    world_with(device, queue, textures, &[])
}

/// `world`, with more blocks set in the middle chunk -- a body on the grass,
/// for `what_a_player_holds_and_how_a_body_lies`.
fn world_with(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    extra: &[(usize, usize, usize, BlockId)],
) -> World {
    world_leaving_out(device, queue, textures, extra, &[])
}

/// `world_with`, meshed leaving these chests' lids out, as a chunk mesh does
/// while the frame is drawing them (`Neighbourhood::set_swung_lids`).
fn world_leaving_out(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    extra: &[(usize, usize, usize, BlockId)],
    lids: &[(i32, i32, i32)],
) -> World {
    let placed: Vec<((i32, i32, i32), BlockId)> =
        features().into_iter().chain(extra.iter().copied()).map(|(x, y, z, block)| ((x as i32, y as i32, z as i32), block)).collect();
    world_of(device, queue, textures, &placed, lids)
}

/// The nine chunks of grass with these blocks set anywhere in them, in world
/// cells, and none of `features` -- for a tool that builds its own scene
/// (`outline_repro`).
fn world_of(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    placed: &[((i32, i32, i32), BlockId)],
    lids: &[(i32, i32, i32)],
) -> World {
    let mut chunks = ChunkManager::new(16);
    for cz in -1..=1 {
        for cx in -1..=1 {
            let pos = ChunkPos::new(cx, cz);
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
                    blocks[Chunk::index(x, 1, z)] = BLOCK_DIRT;
                    blocks[Chunk::index(x, 2, z)] = BLOCK_DIRT;
                    blocks[Chunk::index(x, 3, z)] = BLOCK_GRASS;
                }
            }
            for &((gx, gy, gz), block) in placed {
                let (x, z) = (gx - cx * CHUNK_SIZE_X as i32, gz - cz * CHUNK_SIZE_Z as i32);
                if (0..CHUNK_SIZE_X as i32).contains(&x) && (0..CHUNK_SIZE_Z as i32).contains(&z) && gy >= 0 {
                    blocks[Chunk::index(x as usize, gy as usize, z as usize)] = block;
                }
            }
            chunks.insert(Chunk { pos, blocks });
        }
    }
    let columns: Vec<ChunkPos> = (-1..=1).flat_map(|cz| (-1..=1).map(move |cx| ChunkPos::new(cx, cz))).collect();
    meshed_world(device, queue, textures, chunks, &columns, &columns, &WorldGen::new(0), lids)
}

/// `chunks` lit over `lit` and meshed over `meshed`, uploaded the way the
/// game uploads them: a `World` for the rig.
#[allow(clippy::too_many_arguments)]
fn meshed_world(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    chunks: ChunkManager,
    lit: &[ChunkPos],
    meshed: &[ChunkPos],
    generator: &WorldGen,
    lids: &[(i32, i32, i32)],
) -> World {
    let mut light = LightMap::new();
    for &pos in lit {
        light.load_chunk(&chunks, pos);
    }
    let layers = textures.face_layers();
    let mut arena = crate::engine::arena::Arena::new(device, std::mem::size_of::<Vertex>() as u64);
    let mut meshes = HashMap::new();
    for &pos in meshed {
        let mut cache = Neighbourhood::default();
        cache.fill(pos, &chunks, &light);
        cache.set_swung_lids(lids.to_vec());
        let mut buffers = MeshBuffers::default();
        build_mesh(pos, &cache, &layers, generator, &mut buffers);
        if buffers.indices.is_empty() {
            continue;
        }
        // `GraphicsState::set_chunk_mesh`, field for field.
        let (vertex_block, index_block) = arena
            .upload_terrain(device, queue, &buffers.vertices, &buffers.indices)
            .expect("the scene fits the arena");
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
    World { arena, meshes, light, chunks }
}

/// The entity list as the network would leave it: an animal in the sun, one
/// in the shade, and a row of dropped things, all at rest.
fn settled_entities() -> Entities {
    let item = |id: u64, x: f32, z: f32, block: BlockId| EntityState {
        id,
        x: f64::from(x),
        // The server rests an item's centre half its side above the floor.
        y: f64::from(GROUND + 0.15),
        z: f64::from(z),
        kind: EntityKind::Item { block, count: 1 },
    };
    let animal = |id: u64, species: Species, x: f32, z: f32| EntityState {
        id,
        x: f64::from(x),
        y: f64::from(GROUND + species.height() * 0.5),
        z: f64::from(z),
        kind: EntityKind::Animal { species, yaw: 0.0, hurt: 0.0, attitude: primitive_shared::protocol::Attitude::Easy, growth: u8::MAX, tack: 0, glance: 0 },
    };
    let states = vec![
        // In the sun, beside the reference row.
        animal(1, Species::Deer, 15.0, 10.5),
        item(2, 10.5, 8.5, BLOCK_BARREL),
        item(3, 11.5, 8.5, BLOCK_JUG),
        item(4, 12.7, 8.5, BLOCK_TABLE),
        item(5, 14.2, 8.5, BLOCK_BED),
        // In the wall's shadow.
        item(6, 3.5, 9.5, BLOCK_BARREL),
        animal(7, Species::Boar, 4.5, 11.5),
    ];
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    // Twice in one place: that is how the client learns a thing has come to
    // rest, and a resting sprite lies down over a quarter of a second.
    entities.apply_snapshot(1, &states);
    entities.apply_snapshot(2, &states);
    std::thread::sleep(std::time::Duration::from_millis(300));
    entities
}

/// Somebody standing at `FIGURE`, turned to face `eye`.
fn posed_player(eye: Vec3) -> RemotePlayers {
    let mut players = RemotePlayers::default();
    let to = FIGURE - eye;
    let yaw = to.z.atan2(to.x);
    let forward = Vec3::new(yaw.cos(), 0.0, yaw.sin());
    // `pose_for_a_photograph` stands the figure four blocks along the
    // camera's facing from the feet it is handed.
    players.pose_for_a_photograph(FIGURE - forward * 4.0, yaw);
    players
}

fn upload<V: bytemuck::Pod>(device: &wgpu::Device, vertices: &[V], indices: &[u32]) -> DynamicMesh {
    let buffer = |label: &str, contents: &[u8], usage: wgpu::BufferUsages| {
        if contents.is_empty() {
            device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: 0, usage, mapped_at_creation: false })
        } else {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage })
        }
    };
    DynamicMesh {
        vertex_buffer: buffer("model light vertices", bytemuck::cast_slice(vertices), wgpu::BufferUsages::VERTEX),
        index_buffer: buffer("model light indices", bytemuck::cast_slice(indices), wgpu::BufferUsages::INDEX),
        vertex_capacity: std::mem::size_of_val(vertices),
        index_capacity: std::mem::size_of_val(indices),
        index_count: indices.len() as u32,
    }
}

/// Everything a frame draws that is not terrain, as the game's own builders
/// leave it on the CPU, in the order `lib.rs` calls them.
#[derive(Default)]
struct Geometry {
    entity: (Vec<Vertex>, Vec<u32>),
    item: (Vec<crate::engine::item_model::ItemVertex>, Vec<u32>),
    actor: (Vec<crate::net::remote_players::ActorVertex>, Vec<u32>),
    hand: (Vec<crate::logic::hand::HandVertex>, Vec<u32>),
    /// What casts the players' shadows (`renderer::Scene::figure_shadow_mesh`).
    figures: (Vec<crate::net::remote_players::ActorVertex>, Vec<u32>),
    /// The player's own arms, drawn with the hand (`renderer::Scene::arms_mesh`),
    /// and what their right fist holds (`own_held_mesh`, `own_item_mesh`).
    arms: (Vec<crate::net::remote_players::ActorVertex>, Vec<u32>),
    held: (Vec<Vertex>, Vec<u32>),
    held_items: (Vec<crate::engine::item_model::ItemVertex>, Vec<u32>),
    /// The eye's own torso and legs as depth alone in the hand's slice
    /// (`renderer::Scene::own_trunk_mesh`).
    trunk: (Vec<crate::net::remote_players::ActorVertex>, Vec<u32>),
    /// Whether the player's own figure is among `figures`
    /// (`renderer::Scene::own_figure_casts`).
    own_figure: bool,
}

#[allow(clippy::too_many_arguments)]
fn geometry(
    textures: &TextureManager,
    world: &World,
    entities: &Entities,
    players: &RemotePlayers,
    eye: Vec3,
    held: BlockId,
    carried_models: bool,
) -> Geometry {
    let layers = textures.face_layers();
    let mut g = Geometry::default();
    entities.build_meshes_as(
        ORIGIN,
        &layers,
        &world.light,
        Some(textures),
        carried_models,
        &mut g.entity.0,
        &mut g.entity.1,
        &mut g.item.0,
        &mut g.item.1,
    );
    crate::net::remote_players::build_held_items_into(
        players,
        ORIGIN,
        &layers,
        &world.light,
        Some(textures),
        &mut g.entity.0,
        &mut g.entity.1,
        &mut g.item.0,
        &mut g.item.1,
    );
    crate::net::remote_players::build_actor_mesh_into(players, None, ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
    crate::logic::hand::Hand::new().build_into_as(
        true,
        Some(held),
        &layers,
        Some(textures),
        crate::logic::entities::sampled_light(eye.as_dvec3(), &world.light),
        None,
        carried_models,
        &mut g.hand.0,
        &mut g.hand.1,
    );
    g.figures = g.actor.clone();
    g
}

struct Models {
    entity: DynamicMesh,
    item: DynamicMesh,
    actor: DynamicMesh,
    hand: DynamicMesh,
    figures: DynamicMesh,
    arms: DynamicMesh,
    held: DynamicMesh,
    held_items: DynamicMesh,
    trunk: DynamicMesh,
    /// The breaking cracks, through the crack pipeline, for `outline_repro`.
    cracks: Option<DynamicMesh>,
    /// The faces the selection outline is drawn round (`engine::outline`),
    /// for `outline_repro`.
    outline: Option<DynamicMesh>,
    own_figure: bool,
}

fn models(device: &wgpu::Device, g: &Geometry) -> Models {
    Models {
        entity: upload(device, &g.entity.0, &g.entity.1),
        item: upload(device, &g.item.0, &g.item.1),
        actor: upload(device, &g.actor.0, &g.actor.1),
        hand: upload(device, &g.hand.0, &g.hand.1),
        figures: upload(device, &g.figures.0, &g.figures.1),
        arms: upload(device, &g.arms.0, &g.arms.1),
        held: upload(device, &g.held.0, &g.held.1),
        held_items: upload(device, &g.held_items.0, &g.held_items.1),
        trunk: upload(device, &g.trunk.0, &g.trunk.1),
        cracks: None,
        outline: None,
        own_figure: g.own_figure,
    }
}

/// Which code draws the models in a frame.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Look {
    /// Other players and the hand through the shaders they had
    /// (`MODEL_LIGHT_BEFORE_DIR`), dropped items with no shadowed twin, and
    /// a block with a model of its own dropped and held as a sprite or a
    /// cube.
    Before,
    /// This build.
    After,
}

impl Look {
    fn name(self) -> &'static str {
        match self {
            Look::Before => "before",
            Look::After => "after",
        }
    }
}

/// The actor and hand pipelines as `GraphicsState::new` built them before
/// they were lit like the ground: their own shaders, the same at every step.
struct Legacy {
    actor: wgpu::RenderPipeline,
    hand: wgpu::RenderPipeline,
}

fn legacy(device: &wgpu::Device, layout: &wgpu::PipelineLayout, dir: &str, multisample: wgpu::MultisampleState) -> Legacy {
    let module = |file: &str| {
        let path = format!("{dir}/{file}");
        let source = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(file), source: wgpu::ShaderSource::Wgsl(source.into()) })
    };
    let (actor, hand) = (module("actor.wgsl"), module("hand.wgsl"));
    // Their descriptors were `model_pipeline`'s in every field that
    // matters -- opaque, depth written, the actor culled and the hand not --
    // so that function builds them, with their old entry points. The old
    // actor shader reads four of the vertex's five attributes, which a
    // pipeline allows.
    Legacy {
        actor: model_pipeline(
            device,
            "legacy actor",
            layout,
            &actor,
            ("vs_main", "fs_main"),
            crate::net::remote_players::ActorVertex::layout(),
            Some(wgpu::Face::Back),
            FORMAT,
            multisample,
        ),
        hand: model_pipeline(
            device,
            "legacy hand",
            layout,
            &hand,
            ("vs_main", "fs_main"),
            crate::logic::hand::HandVertex::layout(),
            None,
            FORMAT,
            multisample,
        ),
    }
}

struct Step {
    quality: Quality,
    look: LookPipelines,
    map: ShadowMap,
    receivers: ModelReceivers,
}

struct Rig<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    width: u32,
    height: u32,
    resolution: f32,
    flame_layer: f32,
    globals_buffer: wgpu::Buffer,
    globals_bind: wgpu::BindGroup,
    /// The globals the near picture's casters are drawn through, as the
    /// game's `near_globals_buffer`.
    near_globals_buffer: wgpu::Buffer,
    near_globals_bind: wgpu::BindGroup,
    /// Whether the near picture (`shadow::NearCache`) is drawn and read:
    /// on, as in the game, unless `SHADOW_NEAR=0`.
    near: std::cell::Cell<bool>,
    texture_bind: wgpu::BindGroup,
    ui_texture_bind: wgpu::BindGroup,
    skin_bind: wgpu::BindGroup,
    cloud_bind: wgpu::BindGroup,
    zero_offset: wgpu::Buffer,
    chunk_offsets: wgpu::Buffer,
    steps: Vec<Step>,
    legacy: Option<Legacy>,
    target: wgpu::Texture,
    target_view: wgpu::TextureView,
    sample_view: Option<wgpu::TextureView>,
    depth_view: wgpu::TextureView,
    /// Where the render origin stands. `ORIGIN` unless a picture is about
    /// the origin itself -- `what_the_hand_holds_wherever_the_origin_stands`.
    origin: std::cell::Cell<Vec3>,
    /// The torch in the photographer's own hand, in light levels
    /// (`FrameParams::carried_light`): nought unless a picture asks for it.
    carried_light: std::cell::Cell<f32>,
    /// **Timing the shadow pass alone**: when set, each frame also encodes
    /// the pass this many times on its own, waits for it, and leaves the
    /// milliseconds one took in `shadow_ms` -- with the players' figures
    /// (`cast_figures`) or without, so a before and an after are one binary
    /// on one scene.
    shadow_repeats: std::cell::Cell<u32>,
    cast_figures: std::cell::Cell<bool>,
    shadow_ms: std::cell::Cell<f64>,
    /// ...and the near picture's pass the same number of times, after it,
    /// into `near_ms` (`mine_seam::what_the_near_picture_costs_over_real_ground`).
    near_ms: std::cell::Cell<f64>,
    /// Seconds on the clock the fire is animated by (`sky_params.z`): a
    /// fixed forty unless a picture wants another frame of the flicker.
    clock: std::cell::Cell<f32>,
    /// The vertical field of view, in degrees: `FOV_DEGREES` unless a
    /// picture is of what a player sees at the game's own default.
    fov: std::cell::Cell<f32>,
    /// The Hard step (`shadow::Mode::Hard`): the terrain walks the voxel
    /// volume toward the sun and the map answers only where the walk cannot
    /// -- past the volume, or through a cell a model stands in. Soft when
    /// unset, which is what every picture in this file was taken at.
    hard: std::cell::Cell<bool>,
    /// What the plants cast (`ClientSettings::plant_shadows`).
    plants: std::cell::Cell<crate::engine::shadow::PlantShadows>,
    /// The world's day, which places the moon (`Sky::on_time_sync`):
    /// `None` is the frame with no moon at all, which every picture here but
    /// `outline_repro`'s night was taken with.
    moon_days: std::cell::Cell<Option<f32>>,
    /// The fires' walk as the game hands it over (`scene.rs`, then
    /// `render`'s `lamps_lit`): the volume gathered round the eye at either
    /// step and with the sun up or down, its nearest so many fires read, and
    /// the terrain drawn through the shadowed pipelines whenever there are
    /// any -- by night too. `None`, which every picture here but
    /// `light_rect_repro`'s was taken with, keeps the volume to the Hard
    /// step by day with every fire in it.
    fires: std::cell::Cell<Option<crate::engine::lamp_shadow::FireShadows>>,
}

/// The map's side in texels: `SHADOW_RES` or the platform's default --
/// the player's own settings file says 8192
/// (`ClientSettings::shadow_resolution`), and a staircase on a shadow's edge
/// is a matter of texels, so a picture of it has to be taken at his.
fn map_resolution() -> u32 {
    std::env::var("SHADOW_RES").ok().and_then(|v| v.parse().ok()).unwrap_or(crate::engine::shadow::RESOLUTION)
}

/// How far the shadows reach, in blocks: `SHADOW_RADIUS` or the default
/// (`ClientSettings::shadow_distance`, which the player has at 192).
fn map_radius() -> f32 {
    std::env::var("SHADOW_RADIUS").ok().and_then(|v| v.parse().ok()).unwrap_or(crate::engine::shadow::RADIUS)
}

impl<'a> Rig<'a> {
    fn new(
        device: &'a wgpu::Device,
        queue: &'a wgpu::Queue,
        textures: &TextureManager,
        assets: &std::path::Path,
        (width, height): (u32, u32),
        samples: u32,
    ) -> Self {
        let multisample = wgpu::MultisampleState { count: samples, mask: !0, alpha_to_coverage_enabled: false };
        let globals_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("model light globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("model light globals layout"),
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
            label: Some("model light globals bind"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals_buffer.as_entire_binding() }],
        });
        let near_globals_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("model light near globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let near_globals_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("model light near globals bind"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: near_globals_buffer.as_entire_binding() }],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("model light texture layout"),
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
        let atlas_bind = |label: &str, sampler: &wgpu::Sampler| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &texture_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&textures.texture_view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
                ],
            })
        };
        let texture_bind = atlas_bind("model light textures", &textures.sampler);
        // The hand's pass reads the atlas through the always-nearest
        // interface sampler, as `render` binds it.
        let ui_texture_bind = atlas_bind("model light ui textures", &textures.ui_sampler);
        let skin_bind = player_skin(device, queue, assets, &textures.sampler, &texture_layout, crate::engine::texture::AtlasSplit::ONE);
        let cloud_layout = crate::engine::texture::CloudTexture::bind_group_layout(device);
        let cloud_bind = textures.clouds().bind_group(device, &cloud_layout);
        let terrain_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("model light terrain layout"),
            bind_group_layouts: &[&globals_layout, &texture_layout],
            push_constant_ranges: &[],
        });
        let sky_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("model light sky layout"),
            bind_group_layouts: &[&globals_layout, &cloud_layout],
            push_constant_ranges: &[],
        });
        // `LookPipelines::new` wants a surface's configuration for its
        // format and nothing else.
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: FORMAT,
            width,
            height,
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 1,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: vec![],
        };
        // The game's own constructors for everything that is this build:
        // a copy of their descriptors here would be a copy free to differ.
        use crate::engine::texture::AtlasSplit;
        // The water's layout, which `LookPipelines` builds the water over;
        // this tool draws none.
        let (water_layout, _) = crate::engine::reflection::for_a_tool(device, &globals_layout, &texture_layout, FORMAT);
        let steps = Quality::ALL
            .iter()
            .map(|&quality| {
                let look = LookPipelines::new(device, &config, &terrain_layout, &sky_layout, &water_layout, multisample, quality, AtlasSplit::ONE, None);
                let map = ShadowMap::new(
                    device,
                    &globals_layout,
                    &texture_layout,
                    FORMAT,
                    depth_format(),
                    samples,
                    map_resolution(),
                    (MAX_CHUNK_DRAWS * std::mem::size_of::<[f32; 4]>()) as u64,
                    (MAX_CHUNK_DRAWS * Ranges::MAX * std::mem::size_of::<IndirectDraw>()) as u64,
                    quality,
                    AtlasSplit::ONE,
                    false,
                );
                let receivers = ModelReceivers::new(device, &globals_layout, &texture_layout, &map, FORMAT, multisample, quality, AtlasSplit::ONE);
                Step { quality, look, map, receivers }
            })
            .collect();
        let legacy = std::env::var("MODEL_LIGHT_BEFORE_DIR").ok().map(|dir| legacy(device, &terrain_layout, &dir, multisample));
        let zero_offset = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("model light zero offset"),
            contents: bytemuck::cast_slice(&[[0.0f32; 4]]),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let chunk_offsets = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("model light chunk offsets"),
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
        let target = texture("model light target", 1, FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
        let target_view = target.create_view(&Default::default());
        let sample_view = (samples > 1)
            .then(|| texture("model light samples", samples, FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default()));
        let depth_view =
            texture("model light depth", samples, depth_format(), wgpu::TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default());
        Self {
            device,
            queue,
            width,
            height,
            resolution: textures.resolution as f32,
            flame_layer: textures.flame_layer() as f32,
            carried_light: std::cell::Cell::new(0.0),
            shadow_repeats: std::cell::Cell::new(0),
            cast_figures: std::cell::Cell::new(true),
            shadow_ms: std::cell::Cell::new(0.0),
            near_ms: std::cell::Cell::new(0.0),
            clock: std::cell::Cell::new(40.0),
            fov: std::cell::Cell::new(FOV_DEGREES),
            hard: std::cell::Cell::new(false),
            plants: std::cell::Cell::new(crate::engine::shadow::PlantShadows::default()),
            globals_buffer,
            globals_bind,
            near_globals_buffer,
            near_globals_bind,
            near: std::cell::Cell::new(std::env::var("SHADOW_NEAR").map_or(true, |v| v.trim() != "0")),
            texture_bind,
            ui_texture_bind,
            skin_bind,
            cloud_bind,
            zero_offset,
            chunk_offsets,
            steps,
            legacy,
            target,
            target_view,
            sample_view,
            depth_view,
            origin: std::cell::Cell::new(ORIGIN),
            moon_days: std::cell::Cell::new(None),
            fires: std::cell::Cell::new(None),
        }
    }

    fn view_proj(&self, (eye, at): (Vec3, Vec3)) -> glam::Mat4 {
        glam::Mat4::perspective_rh(self.fov.get().to_radians(), self.width as f32 / self.height as f32, 0.05, 1000.0)
            * glam::Mat4::look_at_rh(eye - self.origin.get(), at - self.origin.get(), Vec3::Y)
    }

    /// One frame, in the order `render` draws one: the shadow map, solid
    /// terrain, cut-outs, the sky, the entities, dropped items, other
    /// players, and the hand in its slice of the depth range.
    #[allow(clippy::too_many_arguments)]
    fn frame(&self, look: Look, quality: Quality, shadows: bool, world: &World, models: &Models, camera: (Vec3, Vec3), time_of_day: f32) {
        let step = self.steps.iter().find(|s| s.quality == quality).expect("every step is built");
        let (eye, _) = camera;
        let settings = crate::settings::ClientSettings { lighting: quality, ..Default::default() };
        let mut sky = crate::engine::sky::Sky::new(time_of_day, 900.0);
        if let Some(days) = self.moon_days.get() {
            sky.on_time_sync(time_of_day, days);
        }
        let sun = sky.sun_direction();
        let fog = crate::engine::fog::Fog::for_frame(&settings, &sky, RENDER_DISTANCE, true, None);
        let aspect = self.width as f32 / self.height as f32;
        let eye_rel = eye - self.origin.get();
        let view_proj = self.view_proj(camera);

        let mut globals: Globals = bytemuck::Zeroable::zeroed();
        globals.view_proj = view_proj.to_cols_array_2d();
        globals.camera_pos = [eye_rel.x, eye_rel.y, eye_rel.z, 0.0];
        globals.sun = [sun.x, sun.y, sun.z, sky.sun_intensity()];
        globals.fog_color = [fog.color.x, fog.color.y, fog.color.z, 1.0];
        globals.fog_params = [fog.start, fog.end, settings.ambient_light, aspect];
        globals.extra = [settings.block_light_boost, settings.ambient_occlusion, 0.0, 1.0];
        globals.texture_params = [self.resolution, 1.0, self.carried_light.get(), 0.0];
        globals.inv_view_proj = view_proj.inverse().to_cols_array_2d();
        globals.sky_params = [time_of_day, settings.cloudiness, self.clock.get(), 0.0];
        let origin = self.origin.get();
        globals.render_origin = [origin.x, origin.y, origin.z, 0.0];
        globals.hand_view_proj = glam::Mat4::perspective_rh(HAND_FOV_Y, aspect, 0.01, 4.0).to_cols_array_2d();
        globals.anim = [
            self.flame_layer,
            crate::engine::texture::FLAME_FRAMES as f32,
            crate::engine::texture::FLAME_FPS,
            crate::engine::texture::ANIMATED_LAYERS as f32,
        ];
        let (sun_colour, fill) = (sky.sun_color_for(quality), sky.fill_color_for(quality));
        globals.sun_color = [sun_colour.x, sun_colour.y, sun_colour.z, 0.0];
        globals.fill_color = [fill.x, fill.y, fill.z, 0.0];
        globals.horizon_glow = fog.glow.to_array();
        globals.sun_haze = fog.haze.to_array();
        globals.glow_dir = glow_dir(sun);
        if self.moon_days.get().is_some() {
            globals.moon = sky.moon_uniform();
        }
        let light = shadows
            .then(|| crate::engine::shadow::strength(sun, 0.0))
            .filter(|strength| *strength > 0.0)
            .map(|strength| LightView::new(sun, eye, self.origin.get(), map_radius(), step.map.resolution, strength));
        if let Some(light) = &light {
            (globals.shadow_view_proj, globals.shadow_params, globals.shadow_bias) = light.globals(step.map.resolution);
        }
        // Written whether or not the sun casts, as `render` writes it: the
        // fires read it at night.
        globals.shadow_bias[3] = if self.hard.get() { 1.0 } else { 0.0 };
        self.queue.write_buffer(&self.globals_buffer, 0, bytemuck::bytes_of(&globals));
        // The Hard step's voxel walk, as `GraphicsState::set_lamp_volume`
        // hands it over: the volume round this eye from the scene's own
        // blocks. A zeroed uniform tells the shader there is no grid, which is
        // what every Soft picture here was drawn with.
        let near = light
            .as_ref()
            .filter(|_| self.near.get())
            .and_then(|light| crate::engine::shadow::NearCache::default().plan(light, true, eye - self.origin.get(), step.map.resolution));
        if let Some(near) = &near {
            let near_globals = Globals { shadow_view_proj: near.view.view_proj.to_cols_array_2d(), ..globals };
            self.queue.write_buffer(&self.near_globals_buffer, 0, bytemuck::bytes_of(&near_globals));
        }
        let fires = self.fires.get();
        let mut lamps: crate::engine::lamp_shadow::LampUniform = if (light.is_some() && self.hard.get()) || (shadows && fires.is_some()) {
            use crate::engine::lamp_shadow::{corner_for, FireShadows};
            let volume = crate::engine::lamp_shadow::gather_for(corner_for(eye.as_dvec3()), self.plants.get(), |gx, gz, y0, column| {
                match world.chunks.column(gx, gz) {
                    Some(cells) => {
                        for (dy, slot) in column.iter_mut().enumerate() {
                            *slot = cells.block(y0 + dy as i32);
                        }
                    }
                    None => column.fill(BLOCK_AIR),
                }
            });
            step.map.write_lamp_cells(self.queue, &volume.cells, &volume.heights, &volume.lows);
            volume.uniform(eye, self.origin.get(), fires.unwrap_or(FireShadows::All))
        } else {
            bytemuck::Zeroable::zeroed()
        };
        if let Some(near) = &near {
            lamps.near = near.uniform;
        }
        self.queue.write_buffer(&step.map.lamp_buffer, 0, bytemuck::bytes_of(&lamps));

        let mut order: Vec<(f32, [f32; 3], &GpuMesh)> = world
            .meshes
            .iter()
            .map(|(pos, mesh)| {
                let min = [(pos.x * CHUNK_SIZE_X as i32) as f32, 0.0, (pos.z * CHUNK_SIZE_Z as i32) as f32];
                let (dx, dz) = (min[0] + 8.0 - eye.x, min[2] + 8.0 - eye.z);
                (dx * dx + dz * dz, min, mesh)
            })
            .collect();
        order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let offsets: Vec<[f32; 4]> = order.iter().map(|(_, min, _)| [min[0] - origin.x, -origin.y, min[2] - origin.z, 0.0]).collect();
        self.queue.write_buffer(&self.chunk_offsets, 0, bytemuck::cast_slice(&offsets));

        let figures = self.cast_figures.get().then_some(&models.figures);
        if let (Some(light), repeats @ 1..) = (&light, self.shadow_repeats.get()) {
            self.device.poll(wgpu::Maintain::Wait);
            let started = std::time::Instant::now();
            let mut encoder = self.device.create_command_encoder(&Default::default());
            for _ in 0..repeats {
                ShadowPass {
                    queue: self.queue,
                    map: &step.map,
                    globals: &self.globals_bind,
                    textures: &self.texture_bind,
                    arena: &world.arena,
                    zero_offset: &self.zero_offset,
                    multi_draw: self
                        .device
                        .features()
                        .contains(wgpu::Features::MULTI_DRAW_INDIRECT | wgpu::Features::INDIRECT_FIRST_INSTANCE),
                    chunks: &world.meshes,
                    mode: if self.hard.get() { crate::engine::shadow::Mode::Hard } else { crate::engine::shadow::Mode::Soft },
                    cast_leaves: true,
                    plants: self.plants.get(),
                }
                .draw(&mut encoder, light, eye, self.origin.get(), Some(&models.entity), figures, None);
            }
            self.queue.submit([encoder.finish()]);
            self.device.poll(wgpu::Maintain::Wait);
            self.shadow_ms.set(started.elapsed().as_secs_f64() * 1000.0 / f64::from(repeats));
            if let Some(near) = &near {
                let pass = ShadowPass {
                    queue: self.queue,
                    map: &step.map,
                    globals: &self.globals_bind,
                    textures: &self.texture_bind,
                    arena: &world.arena,
                    zero_offset: &self.zero_offset,
                    multi_draw: self
                        .device
                        .features()
                        .contains(wgpu::Features::MULTI_DRAW_INDIRECT | wgpu::Features::INDIRECT_FIRST_INSTANCE),
                    chunks: &world.meshes,
                    mode: if self.hard.get() { crate::engine::shadow::Mode::Hard } else { crate::engine::shadow::Mode::Soft },
                    cast_leaves: true,
                    plants: self.plants.get(),
                };
                // One submit a pass: the near pass writes its sub-draws into
                // one buffer, and many passes in one encoder would all read
                // the last writing.
                let started = std::time::Instant::now();
                for _ in 0..repeats {
                    let mut encoder = self.device.create_command_encoder(&Default::default());
                    pass.draw_near(&mut encoder, &near.view, &self.near_globals_bind, eye, self.origin.get(), Some(&models.entity), figures, None);
                    self.queue.submit([encoder.finish()]);
                }
                self.device.poll(wgpu::Maintain::Wait);
                self.near_ms.set(started.elapsed().as_secs_f64() * 1000.0 / f64::from(repeats));
            }
        }
        let mut encoder = self.device.create_command_encoder(&Default::default());
        if let Some(light) = &light {
            let pass = ShadowPass {
                queue: self.queue,
                map: &step.map,
                globals: &self.globals_bind,
                textures: &self.texture_bind,
                arena: &world.arena,
                zero_offset: &self.zero_offset,
                multi_draw: self
                    .device
                    .features()
                    .contains(wgpu::Features::MULTI_DRAW_INDIRECT | wgpu::Features::INDIRECT_FIRST_INSTANCE),
                chunks: &world.meshes,
                mode: if self.hard.get() { crate::engine::shadow::Mode::Hard } else { crate::engine::shadow::Mode::Soft },
                cast_leaves: true,
                plants: self.plants.get(),
            };
            pass.draw(&mut encoder, light, eye, self.origin.get(), Some(&models.entity), figures, None);
            if let Some(near) = &near {
                pass.draw_near(&mut encoder, &near.view, &self.near_globals_bind, eye, self.origin.get(), Some(&models.entity), figures, None);
            }
        }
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
                label: Some("model light main pass"),
                color_attachments: &[Some(colour)],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    // The outline's mark, as `render` clears it.
                    stencil_ops: crate::engine::outline::has_stencil()
                        .then_some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }),
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            // `render`'s `light.is_some() || lamps_lit`.
            let group = (light.is_some() || lamps.volume[3] > 0.0).then_some(&step.map.bind_group);
            let (solid, cutout) = match group {
                Some(_) => (&step.map.solid, &step.map.cutout),
                None => (&step.look.chunk_pipeline, &step.look.cutout_pipeline),
            };
            pass.set_vertex_buffer(0, world.arena.vertex_buffer.slice(..));
            pass.set_vertex_buffer(1, self.chunk_offsets.slice(..));
            pass.set_index_buffer(world.arena.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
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
                    let ranges = solid_ranges_facing(eye.into(), *min, &mesh.solid_groups, (mesh.up_faces_from, mesh.down_faces_to), None);
                    for (from, to) in ranges.iter() {
                        pass.draw_indexed(mesh.indices(from, to), mesh.base_vertex(), instance(slot));
                    }
                }
            }
            pass.set_pipeline(&step.look.sky_pipeline);
            pass.set_bind_group(0, &self.globals_bind, &[]);
            pass.set_bind_group(1, &self.cloud_bind, &[]);
            pass.draw(0..3, 0..1);
            // The cracks where `render` draws them: over the terrain, tested
            // against its depth and multiplied into it (`crack_pipeline`).
            if let Some(cracks) = &models.cracks {
                draw_mesh(&mut pass, cracks, &step.look.crack_pipeline, &self.globals_bind, &self.texture_bind, None, Some(&self.zero_offset));
            }

            // What draws each kind of model, and whether it reads the shadow:
            // `render`'s choice for this build, and the old pipelines for
            // the look before -- which had no shadowed model at all.
            let legacy = || self.legacy.as_ref().expect("MODEL_LIGHT_BEFORE_DIR names the old shaders");
            let shadowed = if look == Look::After { group } else { None };
            let item = shadowed.map_or(&step.look.item_pipeline, |_| &step.receivers.item);
            let actor = match look {
                Look::Before => &legacy().actor,
                Look::After => shadowed.map_or(&step.look.actor_pipeline, |_| &step.receivers.actor),
            };
            let hand = match look {
                Look::Before => &legacy().hand,
                Look::After => shadowed
                    .filter(|_| crate::engine::renderer::hand_reads_the_sun(models.own_figure))
                    .map_or(&step.look.hand_pipeline, |_| &step.receivers.hand),
            };
            let hand_group = shadowed.filter(|_| crate::engine::renderer::hand_reads_the_sun(models.own_figure));
            // Each draw names its pipeline, its groups and its buffers in
            // full, so none of them depends on what the one before it left
            // bound -- which is a question about wgpu, not about the light.
            let globals = &self.globals_bind;
            draw_mesh(&mut pass, &models.entity, cutout, globals, &self.texture_bind, group, Some(&self.zero_offset));
            draw_mesh(&mut pass, &models.item, item, globals, &self.texture_bind, shadowed, None);
            draw_mesh(&mut pass, &models.actor, actor, globals, &self.skin_bind, shadowed, None);
            // The outline where `render` draws it: after the figures, before
            // the hand's slice.
            if let Some(outline) = &models.outline {
                crate::engine::outline::draw(&mut pass, &step.look.outline, outline, globals, &self.texture_bind);
            }
            pass.set_viewport(0.0, 0.0, self.width as f32, self.height as f32, 0.0, HAND_DEPTH_SLICE);
            // The arms and what they hold, out of the sun's map: see
            // `renderer`'s own arms pass.
            let (plain_actor, plain_item) = match look {
                Look::Before => (actor, item),
                Look::After => (&step.look.actor_pipeline, &step.look.item_pipeline),
            };
            let unshadowed = if look == Look::After { None } else { shadowed };
            // The torso's depth before the arms, as `render` lays it.
            if look == Look::After && !models.arms.is_empty() {
                draw_mesh(&mut pass, &models.trunk, &step.look.own_trunk_depth, globals, &self.skin_bind, None, None);
            }
            draw_mesh(&mut pass, &models.arms, plain_actor, globals, &self.skin_bind, unshadowed, None);
            draw_mesh(&mut pass, &models.held, cutout, globals, &self.texture_bind, group, Some(&self.zero_offset));
            draw_mesh(&mut pass, &models.held_items, plain_item, globals, &self.texture_bind, unshadowed, None);
            draw_mesh(&mut pass, &models.hand, hand, globals, &self.ui_texture_bind, hand_group, None);
        }
        self.queue.submit(std::iter::once(encoder.finish()));
    }

    fn read(&self) -> image::RgbaImage {
        let (width, height) = (self.width, self.height);
        let bytes_per_row = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("model light readback"),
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

/// One dynamic mesh, with everything it needs bound in full.
#[allow(clippy::too_many_arguments)]
fn draw_mesh<'p>(
    pass: &mut wgpu::RenderPass<'p>,
    mesh: &'p DynamicMesh,
    pipeline: &'p wgpu::RenderPipeline,
    globals: &'p wgpu::BindGroup,
    atlas: &'p wgpu::BindGroup,
    shadow: Option<&'p wgpu::BindGroup>,
    offsets: Option<&'p wgpu::Buffer>,
) {
    if mesh.is_empty() {
        return;
    }
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, globals, &[]);
    pass.set_bind_group(1, atlas, &[]);
    if let Some(shadow) = shadow {
        pass.set_bind_group(2, shadow, &[]);
    }
    pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
    if let Some(offsets) = offsets {
        pass.set_vertex_buffer(1, offsets.slice(..));
    }
    pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
    pass.draw_indexed(0..mesh.index_count, 0, 0..1);
}

/// Pictures at half size on one sheet, two to a row, in the order given.
fn sheet(shots: &[&image::RgbaImage]) -> image::RgbaImage {
    let (w, h) = (shots[0].width() / 2, shots[0].height() / 2);
    let rows = (shots.len() as u32).div_ceil(2);
    let mut sheet = image::RgbaImage::new(w * 2, h * rows);
    for (i, shot) in shots.iter().enumerate() {
        let small = image::imageops::resize(*shot, w, h, image::imageops::FilterType::Triangle);
        image::imageops::replace(&mut sheet, &small, i64::from((i as u32 % 2) * w), i64::from((i as u32 / 2) * h));
    }
    sheet
}

/// The lower right of a frame, where the hand is, twice the size and nearest
/// neighbour, so a held model can be judged texel by texel.
fn hand_corner(shot: &image::RgbaImage) -> image::RgbaImage {
    let (x, y) = (shot.width() * 11 / 20, shot.height() * 9 / 20);
    let corner = image::imageops::crop_imm(shot, x, y, shot.width() - x, shot.height() - y).to_image();
    image::imageops::resize(&corner, corner.width() * 2, corner.height() * 2, image::imageops::FilterType::Nearest)
}

/// The mean colour of a small square of the picture around where a world
/// point lands, and its warmth (red less blue). Supporting numbers for the
/// pictures, not a replacement for looking at them: the square can catch
/// the background at a silhouette's edge.
fn probe(rig: &Rig, shot: &image::RgbaImage, camera: (Vec3, Vec3), point: Vec3) -> Option<[f64; 4]> {
    let clip = rig.view_proj(camera) * (point - rig.origin.get()).extend(1.0);
    if clip.w <= 0.0 {
        return None;
    }
    let (x, y) = ((clip.x / clip.w * 0.5 + 0.5) * rig.width as f32, (0.5 - clip.y / clip.w * 0.5) * rig.height as f32);
    let (mut sum, mut count) = ([0.0f64; 3], 0.0f64);
    for dy in -3..=3 {
        for dx in -3..=3 {
            let (px, py) = (x as i32 + dx, y as i32 + dy);
            if px < 0 || py < 0 || px >= rig.width as i32 || py >= rig.height as i32 {
                continue;
            }
            let pixel = shot.get_pixel(px as u32, py as u32).0;
            for c in 0..3 {
                sum[c] += f64::from(pixel[c]);
            }
            count += 1.0;
        }
    }
    (count > 0.0).then(|| [sum[0] / count, sum[1] / count, sum[2] / count, (sum[0] - sum[2]) / count])
}

/// Each view holds something different in the hand, so the frames show
/// several held models.
///
/// **`by_the_wall` is beside the wall's shadow and not in it**: the wall runs
/// to z fifteen and that eye stands at sixteen and a half, which the first run
/// showed as a table in the hand lit like the lawn under it -- right, and no
/// evidence about the hand's shadow either way. `under_the_wall` is the view
/// that is: the eye at z eleven and a head's height, well under the line the
/// wall's top throws at golden hour, and so the point the hand looks its
/// shadow up at (`HELD_BELOW_EYE`) with it, beside the barrel dropped there.
const VIEWS: [(&str, Vec3, Vec3, BlockId); 4] = [
    ("wide", Vec3::new(9.5, 6.4, 19.5), Vec3::new(9.0, 4.2, 8.5), BLOCK_BARREL),
    ("drops", Vec3::new(12.4, 5.2, 11.8), Vec3::new(12.4, 4.2, 7.0), BLOCK_JUG),
    ("by_the_wall", Vec3::new(2.6, 5.4, 16.5), Vec3::new(6.5, 4.3, 9.5), BLOCK_TABLE),
    ("under_the_wall", Vec3::new(3.2, 5.2, 11.0), Vec3::new(9.0, 4.3, 8.5), BLOCK_BARREL),
];

fn assets() -> &'static std::path::Path {
    std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"))
}

#[test]
#[ignore = "a tool: needs a GPU; photographs models beside the terrain before and after, shadows off and on"]
fn what_models_look_like_in_the_light() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    // The photograph hook's own knob, read once by the pose code: one figure.
    std::env::set_var("PRIMITIVE_POSE_PLAYERS", "1");
    // Sixteen, the player's anisotropy.
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let entities = settled_entities();
    let rig = Rig::new(device, queue, &textures, assets(), (1280, 720), 4);
    let looks: Vec<Look> = if rig.legacy.is_some() {
        vec![Look::Before, Look::After]
    } else {
        println!("MODEL_LIGHT_BEFORE_DIR not set: photographing this build only");
        vec![Look::After]
    };
    let modes = [(Quality::Balanced, false), (Quality::Balanced, true), (Quality::High, true)];
    let times = [("golden", 0.70f32), ("sunset", 0.745)];
    // What the numbers are about: a model, and terrain wearing the same
    // picture or standing in the same light.
    let probes: [(&str, Vec3); 7] = [
        ("barrel block", Vec3::new(11.5, 4.45, 5.95)),
        ("dropped barrel", Vec3::new(10.5, 4.12, 8.5)),
        ("barrel in shade", Vec3::new(3.5, 4.12, 9.5)),
        ("grass by it", Vec3::new(10.0, 4.0, 9.6)),
        ("deer", Vec3::new(15.0, 4.0 + Species::Deer.height() * 0.55, 10.5)),
        ("player", FIGURE + Vec3::new(0.0, 1.1, 0.0)),
        ("boar in shade", Vec3::new(4.5, 4.0 + Species::Boar.height() * 0.5, 11.5)),
    ];
    for (view, eye, at, held) in VIEWS {
        let players = posed_player(eye);
        let built: Vec<(Look, Models)> = looks
            .iter()
            .map(|&look| (look, models(device, &geometry(&textures, &world, &entities, &players, eye, held, look == Look::After))))
            .collect();
        for (when, t) in times {
            let mut shots: HashMap<(Look, usize), image::RgbaImage> = HashMap::new();
            for (look, models) in &built {
                for (m, (quality, shadows)) in modes.iter().enumerate() {
                    rig.frame(*look, *quality, *shadows, &world, models, (eye, at), t);
                    let shot = rig.read();
                    let mode = format!("{}{}", format!("{quality:?}").to_lowercase(), if *shadows { "+shadows" } else { "" });
                    shot.save(format!("{out}/{view}_{when}_{mode}_{}.png", look.name())).expect("write png");
                    hand_corner(&shot).save(format!("{out}/hand_{view}_{when}_{mode}_{}.png", look.name())).expect("write png");
                    let line: Vec<String> = probes
                        .iter()
                        .filter_map(|(name, point)| {
                            probe(&rig, &shot, (eye, at), *point).map(|[r, g, b, warm]| format!("{name} ({r:.0},{g:.0},{b:.0}) warm {warm:+.0}"))
                        })
                        .collect();
                    println!("{view} {when} {mode} {}: {}", look.name(), line.join(" | "));
                    shots.insert((*look, m), shot);
                }
            }
            // Before on the left and after on the right; Balanced above,
            // Balanced with the shadows below.
            let ordered: Vec<&image::RgbaImage> = [0usize, 1]
                .iter()
                .flat_map(|&m| looks.iter().map(move |&look| (look, m)))
                .filter_map(|key| shots.get(&key))
                .collect();
            sheet(&ordered).save(format!("{out}/sheet_{view}_{when}.png")).expect("write png");
        }
    }
    println!("pictures in {out}");
}

/// **What lighting the models like the ground costs, measured.**
///
/// Two cameras at golden hour -- the wide one, where the models are a small
/// part of the frame, and one a few paces from the other player, standing in
/// the wall's shadow with the hand in shadow too, where they are as much of it
/// as they are going to be -- at Balanced without shadows and High with them,
/// before and after interleaved in rounds so whatever the card's temperature
/// does it does to both. Each frame is timed from the first command to the
/// GPU reporting everything done, at 1920x1080 and four samples, the desktop
/// default. The geometry is this build's in both looks, so what differs is the
/// shading; the geometry's own price is the CPU line at the end.
#[test]
#[ignore = "a tool: needs a GPU and MODEL_LIGHT_BEFORE_DIR; times models lit the old way and the new"]
fn what_lit_models_cost() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    std::env::set_var("PRIMITIVE_POSE_PLAYERS", "1");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let entities = settled_entities();
    let rig = Rig::new(device, queue, &textures, assets(), (1920, 1080), 4);
    if rig.legacy.is_none() {
        println!("MODEL_LIGHT_BEFORE_DIR not set: nothing to compare against");
        return;
    }
    let cameras = [
        ("wide", VIEWS[0].1, VIEWS[0].2, BLOCK_BARREL),
        // Under the wall and not beside it -- see `VIEWS` for the first run's
        // eye, which stood past the wall's end in the sun.
        ("close_in_shadow", Vec3::new(3.4, 5.2, 12.0), FIGURE + Vec3::new(0.0, 1.0, 0.0), BLOCK_JUG),
    ];
    let (rounds, frames) = (8, 30);
    for (name, eye, at, held) in cameras {
        let players = posed_player(eye);
        let models = models(device, &geometry(&textures, &world, &entities, &players, eye, held, true));
        for (quality, shadows) in [(Quality::Balanced, false), (Quality::High, true)] {
            let looks = [Look::Before, Look::After];
            for look in looks {
                for _ in 0..10 {
                    rig.frame(look, quality, shadows, &world, &models, (eye, at), 0.70);
                    device.poll(wgpu::Maintain::Wait);
                }
            }
            let mut samples: Vec<Vec<f64>> = vec![Vec::new(); looks.len()];
            for _ in 0..rounds {
                for (i, look) in looks.iter().enumerate() {
                    for _ in 0..frames {
                        let started = std::time::Instant::now();
                        rig.frame(*look, quality, shadows, &world, &models, (eye, at), 0.70);
                        device.poll(wgpu::Maintain::Wait);
                        samples[i].push(started.elapsed().as_secs_f64() * 1000.0);
                    }
                }
            }
            let medians: Vec<(f64, f64)> = samples
                .iter_mut()
                .map(|times| {
                    times.sort_by(f64::total_cmp);
                    (times[times.len() / 2], times[times.len() * 9 / 10])
                })
                .collect();
            println!(
                "{name} {quality:?}{}: before {:.3} ms (p90 {:.3}) | after {:.3} ms (p90 {:.3}) | {:+.3} ms",
                if shadows { "+shadows" } else { "" },
                medians[0].0,
                medians[0].1,
                medians[1].0,
                medians[1].1,
                medians[1].0 - medians[0].0
            );
        }
        // The geometry, on the CPU: what `lib.rs` rebuilds every frame, with
        // the models and without them.
        for carried in [false, true] {
            let runs = 2000;
            let started = std::time::Instant::now();
            let mut vertices = 0;
            for _ in 0..runs {
                let g = geometry(&textures, &world, &entities, &players, eye, held, carried);
                vertices = g.entity.0.len() + g.item.0.len() + g.actor.0.len() + g.hand.0.len();
            }
            println!(
                "{name} cpu, carried models {carried}: {:.1} us a frame for {vertices} vertices",
                started.elapsed().as_secs_f64() * 1e6 / f64::from(runs)
            );
        }
    }
}

/// **What somebody else looks like holding a thing, and dead.**
///
/// ```text
/// GPU_REPRO_DIR=<absolute dir> BODY_TAG=before|after \
///     cargo test -p primitive_client --release --lib \
///     what_a_player_holds_and_how_a_body_lies -- --ignored --nocapture
/// ```
///
/// Written for "игрок держит предметы странно и неправильно" and "при смерти
/// тело игрока всё ещё стоит, у трупа нет текстуры игрока". Four figures in the
/// morning sun, each holding one of the four shapes a hand has to hold -- an
/// axe, a spear, a stick and a piece of food -- photographed from the front
/// and from the side of the hand that holds it, at rest and in the middle of
/// what that thing is used for; and a player who has just died, from two
/// sides, over the body the death left.
///
/// Every figure is its own `RemotePlayers` fed real snapshots and stepped by
/// `tick`, so a gesture is where the frame loop would have it and not where a
/// test wrote a phase. Nothing is drawn in the first-person corner.
#[test]
#[ignore = "a tool: needs a GPU; photographs figures holding things, and a dead one, to GPU_REPRO_DIR"]
fn what_a_player_holds_and_how_a_body_lies() {
    use primitive_shared::protocol::{Action, Gesture, Outfit, PlayerState, Posture};
    use primitive_shared::types::{BLOCK_CORPSE, BLOCK_COOKED_MEAT, BLOCK_FLINT_SPEAR, BLOCK_LEATHER_TUNIC, BLOCK_STICK, BLOCK_STONE_AXE};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("BODY_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    // The body the death left, in the column the player fell in -- where
    // `corpse_cell` always puts it. The figure itself is then not drawn (see
    // `build_actor_mesh_into`); before `Posture::Fallen` it stood over it.
    let dead_at = Vec3::new(8.5, GROUND, 1.5);
    let world = world_with(device, queue, &textures, &[(8, 4, 1, BLOCK_CORPSE)]);
    // The client's own record of where bodies lie and what they wear, as the
    // chunk and `ServerMessage::BodyWorn` would leave it: the tunic and the
    // boots are still in it.
    let mut bodies = ChunkManager::new(4);
    {
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        blocks[Chunk::index(8, 4, 1)] = BLOCK_CORPSE;
        bodies.insert(Chunk { pos: ChunkPos::new(0, 0), blocks });
        let mut worn = [BLOCK_AIR; primitive_shared::equipment::POSITIONS];
        worn[primitive_shared::equipment::Slot::Chest.index()] = BLOCK_LEATHER_TUNIC;
        worn[primitive_shared::equipment::Slot::Feet.index()] = primitive_shared::types::BLOCK_LEATHER_BOOTS;
        bodies.note_body_worn((8, 4, 1), worn);
    }
    let rig = Rig::new(device, queue, &textures, assets(), (960, 720), 4);
    let layers = textures.face_layers();
    let morning = 0.36f32;

    // One figure: snapshots as the server sends them, then `seconds` of frames.
    let figure = |at: Vec3, holding, action: Option<Action>, digging: bool, seconds: f32, posture: Posture| {
        let mut outfit = Outfit::BARE;
        outfit.holding = holding;
        outfit.worn[primitive_shared::equipment::Slot::Chest.index()] = BLOCK_LEATHER_TUNIC;
        let mut state = PlayerState {
            id: 7,
            x: f64::from(at.x),
            y: f64::from(at.y),
            z: f64::from(at.z),
            // Facing +X, so the right hand is on the +Z side.
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
            outfit,
            posture,
            gesture: Gesture::default(),
            limp: 0,
            limp_left: false,
            arms: 0, moved_at: 0, skin: 0, free_look: false,
        };
        let mut players = RemotePlayers::default();
        players.set_tick_rate(20.0);
        players.apply_snapshot(1, &[state], None);
        if let Some(action) = action {
            state.gesture.made(action);
        }
        state.gesture.digging = digging;
        players.apply_snapshot(2, &[state], None);
        let frames = (seconds * 120.0).round() as usize;
        for _ in 0..frames {
            players.tick(1.0 / 120.0);
        }
        players
    };
    let shoot = |players: &RemotePlayers, name: &str, eye: Vec3, at: Vec3| {
        let mut g = Geometry::default();
        crate::net::remote_players::build_held_items_into(
            players,
            ORIGIN,
            &layers,
            &world.light,
            Some(&textures),
            &mut g.entity.0,
            &mut g.entity.1,
            &mut g.item.0,
            &mut g.item.1,
        );
        crate::net::remote_players::build_actor_mesh_into(players, Some(&bodies), ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
        let models = models(device, &g);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, at), morning);
        let shot = rig.read();
        shot.save(format!("{out}/{name}_{tag}.png")).expect("write png");
        shot
    };

    let mut sheet_shots = Vec::new();
    let things = [
        ("axe", BLOCK_STONE_AXE, Action::Strike, 0.09f32),
        ("spear", BLOCK_FLINT_SPEAR, Action::Strike, 0.42),
        ("stick", BLOCK_STICK, Action::Strike, 0.09),
        ("food", BLOCK_COOKED_MEAT, Action::Eat, 0.6),
        // ...and the butcher's cleaver (`butchery`), held as an axe is.
        ("cleaver", primitive_shared::types::BLOCK_BRONZE_CLEAVER, Action::Strike, 0.09),
    ];
    for (i, (name, block, action, into)) in things.into_iter().enumerate() {
        let feet = Vec3::new(5.5 + i as f32 * 4.0, GROUND, 11.5);
        let chest = feet + Vec3::new(0.0, 1.05, 0.0);
        let resting = figure(feet, block, None, false, 0.5, Posture::Standing);
        let front = shoot(&resting, &format!("hold_{name}_front"), chest + Vec3::new(2.4, 0.35, 0.25), chest);
        let side = shoot(&resting, &format!("hold_{name}_side"), chest + Vec3::new(0.2, 0.3, 2.4), chest);
        let busy = figure(feet, block, Some(action), false, into, Posture::Standing);
        let doing = shoot(&busy, &format!("use_{name}_side"), chest + Vec3::new(0.2, 0.3, 2.6), chest + Vec3::new(0.2, 0.2, 0.0));
        sheet_shots.push(front);
        sheet_shots.push(side);
        sheet_shots.push(doing);
    }
    // Digging with an axe, a few blows in.
    let feet = Vec3::new(5.5, GROUND, 11.5);
    let chest = feet + Vec3::new(0.0, 1.05, 0.0);
    for (k, seconds) in [0.52f32, 0.6].into_iter().enumerate() {
        let digger = figure(feet, BLOCK_STONE_AXE, None, true, seconds, Posture::Standing);
        shoot(&digger, &format!("dig_axe_{k}_side"), chest + Vec3::new(0.2, 0.3, 2.6), chest);
    }

    // Dead: the player's own snapshot, which is all anybody else is told.
    let dead = figure(dead_at, BLOCK_AIR, None, false, 0.5, Posture::Fallen);
    let body = dead_at + Vec3::new(0.5, 0.4, 0.0);
    let from_side = shoot(&dead, "dead_side", body + Vec3::new(0.3, 1.4, -3.0), body);
    let from_end = shoot(&dead, "dead_end", body + Vec3::new(3.0, 1.6, 0.4), body);
    sheet_shots.push(from_side);
    sheet_shots.push(from_end);

    let refs: Vec<&image::RgbaImage> = sheet_shots.iter().collect();
    sheet(&refs).save(format!("{out}/sheet_{tag}.png")).expect("write png");
    println!("pictures in {out}");
}

/// **The furniture and the four workshops, photographed.** Written for "сделай
/// модели и текстуры для мебели, а то сейчас это просто дерево" and for the
/// workshops that came with it: a row of every piece standing on the grass,
/// facing the camera, at noon and at golden hour, from the front and close.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/shots/furniture \
///     cargo test -p primitive_client --lib what_the_furniture_and_the_workshops_look_like -- --ignored --nocapture
/// ```
///
/// **Before is a second run, not a second look**: the models are read once
/// per process (`models::load`), so `FURNITURE_ASSETS=<a directory holding
/// the old models/>` with `FURNITURE_LOOK=before` draws the pieces from
/// those files instead and names the pictures so. A piece the old directory
/// has no file for -- the chest and the workshops -- is drawn from this
/// build either way.
#[test]
#[ignore = "a tool: needs a GPU; photographs the furniture and the workshops to GPU_REPRO_DIR"]
fn what_the_furniture_and_the_workshops_look_like() {
    use primitive_shared::types::{
        faced, BLOCK_CHAIR, BLOCK_CHEST, BLOCK_LEATHER_BENCH, BLOCK_MASON_BLOCK, BLOCK_POTTERS_WHEEL, BLOCK_STOOL,
        BLOCK_STRAW_BED, BLOCK_WORKBENCH,
    };
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let look = std::env::var("FURNITURE_LOOK").unwrap_or_else(|_| "after".to_string());
    match std::env::var("FURNITURE_ASSETS") {
        Ok(dir) => crate::logic::models::load(std::path::Path::new(&dir)),
        Err(_) => crate::logic::models::load(assets()),
    }
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let south = |block| faced(block, Facing::South);
    let row = [
        (3, 10, south(BLOCK_STOOL)),
        (4, 10, south(BLOCK_CHAIR)),
        (5, 10, BLOCK_TABLE),
        (6, 10, south(BLOCK_CHEST)),
        (7, 9, bed_half(Facing::South, true)),
        (7, 10, bed_half(Facing::South, false)),
        (8, 9, primitive_shared::types::bed_half_of(BLOCK_STRAW_BED, Facing::South, true)),
        (8, 10, primitive_shared::types::bed_half_of(BLOCK_STRAW_BED, Facing::South, false)),
        (10, 10, south(BLOCK_WORKBENCH)),
        (11, 10, south(BLOCK_MASON_BLOCK)),
        (12, 10, south(BLOCK_POTTERS_WHEEL)),
        (13, 10, south(BLOCK_LEATHER_BENCH)),
        // The drying rack, bare and with a skin on, for "сушилка как на
        // фото": two crossed A-frames and a pole laid across them.
        (14, 10, south(primitive_shared::types::BLOCK_DRYING_RACK)),
        (15, 10, primitive_shared::types::rack_with_hide(south(primitive_shared::types::BLOCK_DRYING_RACK), true)),
        // The butcher's table (`butchery`): clean and bare, with the cleaver
        // standing in it and a hare's blood, and soaked through.
        (4, 13, south(primitive_shared::types::BLOCK_BUTCHER_TABLE)),
        (6, 13, primitive_shared::butchery::with_cleaver(primitive_shared::butchery::with_blood(south(primitive_shared::types::BLOCK_BUTCHER_TABLE), 1), true)),
        (8, 13, primitive_shared::butchery::with_cleaver(primitive_shared::butchery::with_blood(south(primitive_shared::types::BLOCK_BUTCHER_TABLE), 3), true)),
    ];
    let extra: Vec<(usize, usize, usize, BlockId)> = row.iter().map(|&(x, z, block)| (x, 4, z, block)).collect();
    let world = world_with(device, queue, &textures, &extra);
    let rig = Rig::new(device, queue, &textures, assets(), (1280, 720), 4);
    let entities = Entities::default();
    let players = RemotePlayers::default();
    let views = [
        ("row", Vec3::new(8.5, 6.2, 15.5), Vec3::new(8.5, 4.4, 9.5)),
        ("furniture", Vec3::new(5.4, 5.7, 13.2), Vec3::new(5.6, 4.4, 10.2)),
        ("workshops", Vec3::new(11.8, 5.8, 13.4), Vec3::new(11.6, 4.5, 10.3)),
        ("from_above", Vec3::new(9.0, 8.5, 13.5), Vec3::new(9.0, 4.3, 9.8)),
        ("chest", Vec3::new(6.2, 5.6, 12.0), Vec3::new(6.5, 4.4, 10.5)),
        ("chest_back", Vec3::new(7.4, 5.8, 8.3), Vec3::new(6.5, 4.4, 10.5)),
        ("racks", Vec3::new(14.2, 5.9, 13.6), Vec3::new(15.0, 4.7, 10.5)),
        ("racks_side", Vec3::new(17.6, 5.7, 12.6), Vec3::new(14.8, 4.6, 10.4)),
        ("racks_end", Vec3::new(18.2, 5.2, 10.5), Vec3::new(14.5, 4.6, 10.5)),
        // From above and east of the workshops, where a low western sun lays
        // their shadows: "верстак и прочие не отбрасывают тень".
        ("shadows_above", Vec3::new(13.0, 9.5, 13.5), Vec3::new(11.5, 4.0, 10.0)),
        // The butcher's tables from where a butcher stands, and close.
        ("butcher", Vec3::new(6.5, 6.4, 16.2), Vec3::new(6.5, 4.8, 13.5)),
        ("butcher_cleaver", Vec3::new(7.4, 6.0, 15.4), Vec3::new(6.5, 5.1, 13.5)),
    ];
    let mut shots = Vec::new();
    for (view, eye, at) in views {
        let models = models(device, &geometry(&textures, &world, &entities, &players, eye, BLOCK_WORKBENCH, true));
        for (when, t) in [("noon", 0.55f32), ("golden", 0.70)] {
            rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, at), t);
            let shot = rig.read();
            shot.save(format!("{out}/{view}_{when}_{look}.png")).expect("write png");
            // The same frame with the sun's map off, and where the two differ
            // painted red: a model that casts shows as a red shape on the
            // grass beside it, one that does not shows nothing there.
            if view == "shadows_above" {
                rig.frame(Look::After, Quality::Balanced, false, &world, &models, (eye, at), t);
                let unshadowed = rig.read();
                let mut diff = shot.clone();
                for (lit, (dark, into)) in unshadowed.pixels().zip(shot.pixels().zip(diff.pixels_mut())) {
                    let drop: i32 = (0..3).map(|c| i32::from(lit[c]) - i32::from(dark[c])).sum();
                    if drop > 24 {
                        *into = image::Rgba([230, 30, 30, 255]);
                    }
                }
                diff.save(format!("{out}/{view}_{when}_{look}_cast.png")).expect("write png");
            }
            if when == "noon" {
                shots.push(shot);
            }
        }
    }
    let refs: Vec<&image::RgbaImage> = shots.iter().collect();
    sheet(&refs).save(format!("{out}/sheet_{look}.png")).expect("write png");
    println!("pictures in {out}");
}

/// **Things set down by hand**, photographed: a row laid on the grass by a
/// player looking north and a row by one looking east, and one thing on top
/// of a block. The report: "добавь возможность ставить любые небольшие
/// предметы на землю, зажав Shift".
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/shots/set-down \
///     cargo test -p primitive_client --lib what_is_set_down_by_hand -- --ignored --nocapture
/// ```
///
/// Built the way the frame builds it: the cells in a `ChunkManager`, what
/// lies in them told to it as `ServerMessage::SetDownItem` would, and drawn by
/// `entities::build_set_down_into`.
#[test]
#[ignore = "a tool: needs a GPU; photographs things set down on the ground to GPU_REPRO_DIR"]
fn what_is_set_down_by_hand() {
    use primitive_shared::types::{
        faced, BLOCK_BONE, BLOCK_BREAD, BLOCK_COPPER_INGOT, BLOCK_COPPER_KNIFE, BLOCK_HIDE, BLOCK_RAW_MEAT,
        BLOCK_SET_DOWN, BLOCK_STONE_AXE,
    };
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let things = [BLOCK_COPPER_KNIFE, BLOCK_STONE_AXE, BLOCK_BREAD, BLOCK_BONE, BLOCK_COPPER_INGOT, BLOCK_RAW_MEAT, BLOCK_HIDE];
    // Two rows, by a player looking north (-z) and one looking east (+x), and
    // a knife on a block of stone at the end of the first.
    let mut laid: Vec<(usize, usize, usize, BlockId, BlockId)> = Vec::new();
    for (i, &thing) in things.iter().enumerate() {
        laid.push((6 + i, 4, 2, faced(BLOCK_SET_DOWN, Facing::toward_viewer(-std::f32::consts::FRAC_PI_2)), thing));
        laid.push((6 + i, 4, 4, faced(BLOCK_SET_DOWN, Facing::toward_viewer(0.0)), thing));
    }
    laid.push((14, 5, 2, faced(BLOCK_SET_DOWN, Facing::toward_viewer(0.0)), BLOCK_COPPER_KNIFE));
    // ...and a knife on each partial top it lies on (`types::set_down_drop`),
    // for "через шифт можно ставить только на полные блоки": a turf lip a
    // quarter down, a slab, and the tread of a stair climbing west.
    let partial = [
        primitive_shared::dig::lowered(primitive_shared::types::BLOCK_GRASS, 1),
        primitive_shared::types::BLOCK_TILE_SLAB,
        faced(primitive_shared::types::BLOCK_PLANK_STAIRS, Facing::West),
    ];
    for (i, _) in partial.iter().enumerate() {
        laid.push((7 + 2 * i, 5, 7, faced(BLOCK_SET_DOWN, Facing::toward_viewer(-std::f32::consts::FRAC_PI_2)), BLOCK_COPPER_KNIFE));
    }
    let mut extra: Vec<(usize, usize, usize, BlockId)> = laid.iter().map(|&(x, y, z, cell, _)| (x, y, z, cell)).collect();
    extra.push((14, 4, 2, BLOCK_STONE));
    for (i, &ground) in partial.iter().enumerate() {
        extra.push((7 + 2 * i, 4, 7, ground));
    }
    let world = world_with(device, queue, &textures, &extra);
    let mut chunks = ChunkManager::new(4);
    {
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        for &(x, y, z, block) in &extra {
            blocks[Chunk::index(x, y, z)] = block;
        }
        chunks.insert(Chunk { pos: ChunkPos::new(0, 0), blocks });
        for &(x, y, z, _, thing) in &laid {
            chunks.note_set_down((x as i32, y as i32, z as i32), thing);
        }
    }
    let layers = textures.face_layers();
    let mut g = Geometry::default();
    crate::logic::entities::build_set_down_into(
        chunks.set_down_laid(),
        ORIGIN,
        &layers,
        &world.light,
        Some(&textures),
        &mut g.entity.0,
        &mut g.entity.1,
        &mut g.item.0,
        &mut g.item.1,
    );
    let models = models(device, &g);
    let rig = Rig::new(device, queue, &textures, assets(), (1280, 720), 4);
    let mut shots = Vec::new();
    for (name, eye, at) in [
        ("above", Vec3::new(9.5, 7.4, 7.2), Vec3::new(9.5, 4.0, 3.0)),
        ("low", Vec3::new(9.5, 5.0, 7.5), Vec3::new(9.5, 4.1, 3.0)),
        ("partial", Vec3::new(9.5, 6.3, 10.0), Vec3::new(9.5, 4.6, 7.0)),
        ("partial_side", Vec3::new(5.0, 5.4, 9.5), Vec3::new(9.5, 4.6, 7.0)),
    ] {
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, at), 0.4);
        let shot = rig.read();
        shot.save(format!("{out}/set_down_{name}.png")).expect("write png");
        shots.push(shot);
    }
    let refs: Vec<&image::RgbaImage> = shots.iter().collect();
    sheet(&refs).save(format!("{out}/set_down_sheet.png")).expect("write png");
    println!("pictures in {out}");
}

/// **A chest opened and shut, frame by frame**, the way the frame loop hands
/// the lid between the chunk mesh and its own geometry -- for "сундук мерцает
/// при анимации".
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/shots/bits \
///     cargo test -p primitive_client --lib how_a_chest_lid_changes_hands_frame_by_frame -- --ignored --nocapture
/// ```
///
/// The chunk mesh on screen is always one of two meshes -- lid in, lid out --
/// and a mesh asked for lands `MESH_LATE` frames later, which is what a
/// worker thread and `streaming_budget` make of an urgent chunk. Two
/// filmstrips: `before`, the rule the frame used to keep (the lid taken the
/// moment the server says open and given back the moment it comes to rest,
/// whatever the mesh on screen is doing), and `after`, `ChunkManager`'s own
/// handover (`note_meshed_lids`). Each frame is the chest, cropped and
/// enlarged; a frame where both draw the lid, or neither does, is marked with
/// a red bar under it.
#[test]
#[ignore = "a tool: needs a GPU; photographs a chest lid opening and shutting frame by frame to GPU_REPRO_DIR"]
fn how_a_chest_lid_changes_hands_frame_by_frame() {
    use primitive_shared::types::{faced, BLOCK_CHEST};
    const MESH_LATE: usize = 3;
    const AT: (i32, i32, i32) = (6, 4, 10);
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    crate::logic::models::load(assets());
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let chest = faced(BLOCK_CHEST, Facing::South);
    let extra = [(AT.0 as usize, AT.1 as usize, AT.2 as usize, chest)];
    let lid_in = world_leaving_out(device, queue, &textures, &extra, &[]);
    let lid_out = world_leaving_out(device, queue, &textures, &extra, &[AT]);
    let rig = Rig::new(device, queue, &textures, assets(), (640, 360), 4);
    let layers = textures.face_layers();
    let camera = (Vec3::new(6.5, 6.4, 13.2), Vec3::new(6.5, 4.6, 10.5));
    let frame = 1.0 / 60.0;
    let (open_at, shut_at, frames) = (4usize, 34usize, 64usize);

    // The frame's side of it: which lid it draws, at what angle, for either
    // rule. `None` is no lid drawn by the frame.
    let mut after = ChunkManager::new(4);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    blocks[Chunk::index(AT.0 as usize, AT.1 as usize, AT.2 as usize)] = chest;
    after.insert(Chunk { pos: ChunkPos::new(0, 0), blocks });
    for (name, handover) in [("before", false), ("after", true)] {
        let mut on_screen_out = false;
        let mut in_flight: Vec<(usize, bool)> = Vec::new();
        let mut old_swing: Option<f32> = None;
        let mut old_open = false;
        let mut strip: Vec<(image::RgbaImage, bool)> = Vec::new();
        for step in 0..frames {
            let told = if step == open_at { Some(true) } else if step == shut_at { Some(false) } else { None };
            // What the frame draws, and which meshes are asked for.
            if handover {
                if let Some(open) = told {
                    if after.note_chest_lid(AT, open) {
                        in_flight.push((MESH_LATE, !after.lids_in(ChunkPos::new(0, 0)).is_empty()));
                    }
                }
            } else if let Some(open) = told {
                old_open = open;
                if open && old_swing.is_none() {
                    old_swing = Some(0.0);
                    in_flight.push((MESH_LATE, true));
                }
            }
            for &(due, out) in &in_flight {
                if due == 0 {
                    on_screen_out = out;
                    if handover {
                        after.note_meshed_lids(ChunkPos::new(0, 0), if out { &[AT] } else { &[] });
                    }
                }
            }
            in_flight.retain(|&(due, _)| due > 0);
            for (due, _) in in_flight.iter_mut() {
                *due -= 1;
            }
            let drawn: Option<f32> = if handover {
                if !after.advance_lids(frame).is_empty() {
                    in_flight.push((MESH_LATE, false));
                }
                after.open_lids().next().map(|(_, _, swing)| swing)
            } else {
                // The old rule: the swing moved from the message on, and
                // the lid was let go of the frame it came to rest.
                if let Some(swing) = old_swing.as_mut() {
                    let step = frame * crate::engine::mesh::LID_OPEN / crate::engine::mesh::LID_SWING_SECONDS;
                    *swing = if old_open {
                        (*swing + step).min(crate::engine::mesh::LID_OPEN)
                    } else {
                        (*swing - step).max(0.0)
                    };
                    if !old_open && *swing <= 0.0 {
                        old_swing = None;
                        in_flight.push((MESH_LATE, false));
                    }
                }
                old_swing
            };
            let mut g = Geometry::default();
            if let Some(angle) = drawn {
                let corner = Vec3::new(AT.0 as f32, AT.1 as f32, AT.2 as f32) - ORIGIN;
                crate::engine::mesh::chest_lid_block(
                    [corner.x, corner.y, corner.z],
                    chest,
                    angle,
                    &layers,
                    15,
                    &mut g.entity.0,
                    &mut g.entity.1,
                );
            }
            let models = models(device, &g);
            let world = if on_screen_out { &lid_out } else { &lid_in };
            rig.frame(Look::After, Quality::Balanced, false, world, &models, camera, 0.55);
            let shot = rig.read();
            let crop = image::imageops::crop_imm(&shot, 200, 90, 240, 200).to_image();
            let lids = usize::from(!on_screen_out) + usize::from(drawn.is_some());
            strip.push((crop, lids != 1));
        }
        let (w, h) = (strip[0].0.width(), strip[0].0.height());
        let columns = 16u32;
        let rows = (strip.len() as u32).div_ceil(columns);
        let mut sheet = image::RgbaImage::from_pixel(w * columns, (h + 6) * rows, image::Rgba([20, 20, 24, 255]));
        let mut wrong = 0;
        for (i, (crop, bad)) in strip.iter().enumerate() {
            let (x, y) = ((i as u32 % columns) * w, (i as u32 / columns) * (h + 6));
            image::imageops::replace(&mut sheet, crop, i64::from(x), i64::from(y));
            if *bad {
                wrong += 1;
                for dx in 0..w {
                    for dy in h..h + 5 {
                        sheet.put_pixel(x + dx, y + dy, image::Rgba([230, 30, 30, 255]));
                    }
                }
            }
        }
        sheet.save(format!("{out}/chest_lid_{name}.png")).expect("write png");
        println!("{name}: {wrong} of {frames} frames drew the lid twice or not at all");
    }
    println!("pictures in {out}");
}

/// **The chest open and shut, the stake standing and driven in, and a rod in
/// the hand**, from the same places every run -- for the reports "проблема с
/// текстурой и у сундука", "сундук внутри не полый", "у кола нету модели" and
/// "удочка повёрнута не так как надо".
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/shots/chest2 CHEST2_TAG=before \
///     cargo test -p primitive_client --lib what_the_chest_the_stake_and_the_rod_look_like -- --ignored --nocapture
/// ```
///
/// The open chest is drawn the way the frame draws it: the chunk meshed with
/// its lid left out (`world_leaving_out`) and the lid standing at `LID_OPEN`
/// (`mesh::chest_lid_block`).
#[test]
#[ignore = "a tool: needs a GPU; photographs the chest, the stake and the rod to GPU_REPRO_DIR"]
fn what_the_chest_the_stake_and_the_rod_look_like() {
    use primitive_shared::protocol::{Gesture, Outfit, PlayerState, Posture};
    use primitive_shared::types::{faced, BLOCK_CHEST, BLOCK_FISHING_ROD, BLOCK_STAKE, STAKE_UPRIGHT};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("CHEST2_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    // `CHEST2_ASSETS=<a directory holding the old models/>` draws the chest
    // from those files: the before half of a before and after.
    match std::env::var("CHEST2_ASSETS") {
        Ok(dir) => crate::logic::models::load(std::path::Path::new(&dir)),
        Err(_) => crate::logic::models::load(assets()),
    }
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let layers = textures.face_layers();
    let shut = (6usize, 4usize, 10usize);
    let open = (8usize, 4usize, 10usize);
    let chest = faced(BLOCK_CHEST, Facing::South);
    let extra = [
        (shut.0, shut.1, shut.2, chest),
        (open.0, open.1, open.2, chest),
        // Stakes: two standing, and two driven into a wall of cobbles on
        // their north.
        (11, 4, 10, BLOCK_STAKE | STAKE_UPRIGHT),
        (12, 4, 11, BLOCK_STAKE | STAKE_UPRIGHT),
        (13, 4, 9, BLOCK_COBBLESTONE),
        (13, 5, 9, BLOCK_COBBLESTONE),
        (14, 4, 9, BLOCK_COBBLESTONE),
        (14, 5, 9, BLOCK_COBBLESTONE),
        (13, 5, 10, faced(BLOCK_STAKE, Facing::North)),
        (14, 4, 10, faced(BLOCK_STAKE, Facing::North)),
        // ...and one driven into a wall on its west, which faces east.
        (12, 5, 13, BLOCK_COBBLESTONE),
        (13, 5, 13, faced(BLOCK_STAKE, Facing::East)),
        // A chest in each of four other woods, which wear their own boards
        // (`texture::WoodPiece::ChestSide`).
        (3, 4, 2, primitive_shared::types::in_wood(chest, 1)),
        (4, 4, 2, primitive_shared::types::in_wood(chest, 2)),
        (5, 4, 2, primitive_shared::types::in_wood(chest, 3)),
        (6, 4, 2, primitive_shared::types::in_wood(chest, 4)),
    ];
    let lid = [(open.0 as i32, open.1 as i32, open.2 as i32)];
    let world = world_leaving_out(device, queue, &textures, &extra, &lid);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 720), 4);

    // Somebody holding a rod, facing +X.
    let feet = Vec3::new(4.5, GROUND, 14.5);
    let mut outfit = Outfit::BARE;
    outfit.holding = BLOCK_FISHING_ROD;
    let state = PlayerState {
        id: 7,
        x: f64::from(feet.x),
        y: f64::from(feet.y),
        z: f64::from(feet.z),
        yaw: 0.0,
        pitch: 0.0,
        on_ground: true,
        outfit,
        posture: Posture::Standing,
        gesture: Gesture::default(),
        limp: 0,
        limp_left: false,
        arms: 0, moved_at: 0, skin: 0, free_look: false,
    };
    let mut players = RemotePlayers::default();
    players.set_tick_rate(20.0);
    players.apply_snapshot(1, &[state], None);
    players.apply_snapshot(2, &[state], None);
    for _ in 0..60 {
        players.tick(1.0 / 120.0);
    }

    let entities = Entities::default();
    let chest_at = |cell: (usize, usize, usize)| Vec3::new(cell.0 as f32 + 0.5, cell.1 as f32 + 0.45, cell.2 as f32 + 0.5);
    let views = [
        ("chests_front", Vec3::new(7.0, 6.1, 13.2), (chest_at(shut) + chest_at(open)) * 0.5),
        ("chest_open_above", Vec3::new(8.5, 6.4, 12.0), chest_at(open)),
        ("chest_open_side", Vec3::new(10.6, 5.6, 11.4), chest_at(open)),
        ("chest_shut_close", Vec3::new(6.9, 5.2, 11.9), chest_at(shut)),
        ("stakes", Vec3::new(12.6, 5.6, 13.4), Vec3::new(12.6, 4.5, 10.3)),
        ("stakes_side", Vec3::new(16.2, 5.3, 11.6), Vec3::new(13.0, 4.6, 10.3)),
        ("chest_woods", Vec3::new(5.0, 5.7, 5.0), Vec3::new(5.0, 4.4, 2.5)),
        ("rod_front", feet + Vec3::new(2.6, 1.4, 0.3), feet + Vec3::new(0.3, 1.2, 0.0)),
        ("rod_side", feet + Vec3::new(0.3, 1.4, 2.8), feet + Vec3::new(0.3, 1.3, 0.0)),
    ];
    let mut shots = Vec::new();
    for (name, eye, at) in views {
        let mut g = geometry(&textures, &world, &entities, &players, eye, BLOCK_FISHING_ROD, true);
        let corner = Vec3::new(open.0 as f32, open.1 as f32, open.2 as f32) - ORIGIN;
        crate::engine::mesh::chest_lid_block(
            [corner.x, corner.y, corner.z],
            chest,
            crate::engine::mesh::LID_OPEN,
            &layers,
            15,
            &mut g.entity.0,
            &mut g.entity.1,
        );
        let models = models(device, &g);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, at), 0.4);
        let shot = rig.read();
        shot.save(format!("{out}/{name}_{tag}.png")).expect("write png");
        if name == "rod_front" {
            hand_corner(&shot).save(format!("{out}/rod_hand_{tag}.png")).expect("write png");
        }
        shots.push(shot);
    }
    let refs: Vec<&image::RgbaImage> = shots.iter().collect();
    sheet(&refs).save(format!("{out}/sheet_{tag}.png")).expect("write png");
    println!("pictures in {out}");
}

/// **The shield, the bow and the arrow, photographed through the real
/// pipeline**: another player with a bound shield up and a spear in the other
/// hand, from the front and the side; one at full draw; arrows stuck in the
/// ground and in flight beside a deer; and the player's own view with the
/// shield raised and with the bow at the eye.
///
/// ```text
/// GPU_REPRO_DIR=<absolute dir> cargo test -p primitive_client --lib \
///     what_the_shield_the_bow_and_the_arrows_look_like -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU; photographs a shield up, a bow drawn and arrows in the world to GPU_REPRO_DIR"]
fn what_the_shield_the_bow_and_the_arrows_look_like() {
    use primitive_shared::arms::{BLOCK_BONE_ARROW, BLOCK_BOUND_SHIELD, BLOCK_BOW, BLOCK_FLINT_ARROW, BLOCK_IRON_ARROW};
    use primitive_shared::protocol::{Arms, Gesture, Outfit, PlayerState, Posture};
    use primitive_shared::types::{BLOCK_FLINT_SPEAR, BLOCK_LEATHER_TUNIC};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 720), 4);
    let layers = textures.face_layers();
    let noon = 0.45f32;

    let figure = |at: Vec3, holding: BlockId, arms: Arms| {
        let mut outfit = Outfit::BARE;
        outfit.holding = holding;
        outfit.worn[primitive_shared::equipment::Slot::Chest.index()] = BLOCK_LEATHER_TUNIC;
        let state = PlayerState {
            id: 7,
            x: f64::from(at.x),
            y: f64::from(at.y),
            z: f64::from(at.z),
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
            outfit,
            posture: Posture::Standing,
            gesture: Gesture::default(),
            limp: 0,
            limp_left: false,
            arms: arms.to_wire(), moved_at: 0, skin: 0, free_look: false,
        };
        let mut players = RemotePlayers::default();
        players.set_tick_rate(20.0);
        players.apply_snapshot(1, &[state], None);
        players.apply_snapshot(2, &[state], None);
        for _ in 0..60 {
            players.tick(1.0 / 120.0);
        }
        players
    };
    let empty = Entities::default();
    let shoot = |players: &RemotePlayers, entities: &Entities, hand: Option<(&crate::logic::hand::Hand, BlockId)>, name: &str, eye: Vec3, at: Vec3| {
        let mut g = Geometry::default();
        entities.build_meshes_as(ORIGIN, &layers, &world.light, Some(&textures), true, &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
        crate::net::remote_players::build_held_items_into(players, ORIGIN, &layers, &world.light, Some(&textures), &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
        crate::net::remote_players::build_actor_mesh_into(players, None, ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
        if let Some((hand, held)) = hand {
            hand.build_into_as(true, Some(held), &layers, Some(&textures), (15, 0), None, true, &mut g.hand.0, &mut g.hand.1);
        }
        let models = models(device, &g);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, at), noon);
        let shot = rig.read();
        shot.save(format!("{out}/{name}.png")).expect("write png");
        shot
    };

    let mut shots = Vec::new();
    let feet = Vec3::new(9.5, GROUND, 11.5);
    let chest = feet + Vec3::new(0.0, 1.05, 0.0);
    let guard = figure(feet, BLOCK_FLINT_SPEAR, Arms { guard: true, shield_index: 2, draw: 0.0 });
    shots.push(shoot(&guard, &empty, None, "arms_shield_up_front", chest + Vec3::new(2.6, 0.3, 0.3), chest));
    shots.push(shoot(&guard, &empty, None, "arms_shield_up_side", chest + Vec3::new(0.3, 0.3, 2.6), chest));
    let archer = figure(feet, BLOCK_BOW, Arms { guard: false, shield_index: 0, draw: 1.0 });
    shots.push(shoot(&archer, &empty, None, "arms_bow_drawn_side", chest + Vec3::new(0.3, 0.3, 2.6), chest));

    // Arrows: two in the grass, one in the air beside a deer.
    let arrow = |id: u64, at: Vec3, velocity: [f32; 3], stuck: bool, block: BlockId| EntityState {
        id,
        x: f64::from(at.x),
        y: f64::from(at.y),
        z: f64::from(at.z),
        kind: EntityKind::Arrow { block, velocity, stuck, shooter: 1, lodged: None },
    };
    let deer_at = Vec3::new(12.5, GROUND + Species::Deer.height() * 0.5, 9.5);
    let states = vec![
        EntityState {
            id: 50,
            x: f64::from(deer_at.x),
            y: f64::from(deer_at.y),
            z: f64::from(deer_at.z),
            kind: EntityKind::Animal { species: Species::Deer, yaw: 0.0, hurt: 0.0, attitude: primitive_shared::protocol::Attitude::Easy, growth: u8::MAX, tack: 0, glance: 0 },
        },
        arrow(51, Vec3::new(10.5, GROUND - 0.1, 8.5), [0.8, -0.6, 0.0], true, BLOCK_FLINT_ARROW),
        arrow(52, Vec3::new(11.0, GROUND - 0.1, 7.6), [0.5, -0.8, 0.3], true, BLOCK_IRON_ARROW),
        arrow(53, Vec3::new(11.0, GROUND + 1.3, 10.8), [30.0, -2.0, 0.0], false, BLOCK_BONE_ARROW),
    ];
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    entities.apply_snapshot(1, &states);
    entities.apply_snapshot(2, &states);
    let middle = Vec3::new(11.0, GROUND + 0.6, 9.0);
    shots.push(shoot(&RemotePlayers::default(), &entities, None, "arms_arrows_in_the_field", middle + Vec3::new(-1.2, 1.4, 3.2), middle));

    // The player's own view: the shield raised, and the bow at full draw.
    let eye = Vec3::new(6.5, GROUND + 1.62, 11.5);
    let ahead = eye + Vec3::new(4.0, -0.3, 0.0);
    let mut hand = crate::logic::hand::Hand::new();
    for _ in 0..30 {
        hand.set_arms(None, Some(BLOCK_BOUND_SHIELD), 1.0 / 60.0);
    }
    shots.push(shoot(&RemotePlayers::default(), &empty, Some((&hand, BLOCK_FLINT_SPEAR)), "arms_first_person_shield", eye, ahead));
    let mut hand = crate::logic::hand::Hand::new();
    for _ in 0..30 {
        hand.set_arms(Some(1.0), None, 1.0 / 60.0);
    }
    shots.push(shoot(&RemotePlayers::default(), &empty, Some((&hand, BLOCK_BOW)), "arms_first_person_bow", eye, ahead));

    let refs: Vec<&image::RgbaImage> = shots.iter().collect();
    sheet(&refs).save(format!("{out}/arms_sheet.png")).expect("write png");
    println!("pictures in {out}");
}

/// **A bow drawn and an arrow loosed, step by step, through the real
/// pipeline**: the player's own bow at a quarter, half and a full draw with
/// the arrow on the string, the moment after the shot with the arrow leaving
/// the bow, somebody else drawing from the side, the front and behind,
/// arrows in the air going up, down and across, the rod in the hand, and a
/// worm in the hand and on the ground.
///
/// ```text
/// GPU_REPRO_DIR=<absolute dir> cargo test -p primitive_client --lib \
///     what_a_drawn_bow_and_a_loosed_arrow_look_like -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU; photographs a bow drawn, an arrow loosed, the rod and the worm to GPU_REPRO_DIR"]
fn what_a_drawn_bow_and_a_loosed_arrow_look_like() {
    use primitive_shared::arms::{BLOCK_BOW, BLOCK_COMPOSITE_BOW, BLOCK_FLINT_ARROW, BLOCK_IRON_ARROW};
    use primitive_shared::protocol::{Arms, Gesture, Outfit, PlayerState, Posture};
    use primitive_shared::types::{BLOCK_FISHING_ROD, BLOCK_LEATHER_TUNIC, BLOCK_WORM};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 720), 4);
    let layers = textures.face_layers();
    let noon = 0.45f32;

    let figure = |at: Vec3, holding: BlockId, draw: f32| {
        let mut outfit = Outfit::BARE;
        outfit.holding = holding;
        outfit.worn[primitive_shared::equipment::Slot::Chest.index()] = BLOCK_LEATHER_TUNIC;
        let state = PlayerState {
            id: 7,
            x: f64::from(at.x),
            y: f64::from(at.y),
            z: f64::from(at.z),
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
            outfit,
            posture: Posture::Standing,
            gesture: Gesture::default(),
            limp: 0,
            limp_left: false,
            arms: Arms { guard: false, shield_index: 0, draw }.to_wire(),
            moved_at: 0,
            skin: 0,
            free_look: false,
        };
        let mut players = RemotePlayers::default();
        players.set_tick_rate(20.0);
        players.apply_snapshot(1, &[state], None);
        players.apply_snapshot(2, &[state], None);
        for _ in 0..90 {
            players.tick(1.0 / 120.0);
        }
        players
    };
    let nobody = RemotePlayers::default();
    let empty = Entities::default();
    let shoot = |players: &RemotePlayers, entities: &Entities, hand: Option<(&crate::logic::hand::Hand, BlockId)>, name: &str, eye: Vec3, at: Vec3| {
        let mut g = Geometry::default();
        entities.build_meshes_as(ORIGIN, &layers, &world.light, Some(&textures), true, &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
        crate::net::remote_players::build_held_items_into(players, ORIGIN, &layers, &world.light, Some(&textures), &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
        crate::net::remote_players::build_actor_mesh_into(players, None, ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
        if let Some((hand, held)) = hand {
            hand.build_into_as(true, Some(held), &layers, Some(&textures), (15, 0), None, true, &mut g.hand.0, &mut g.hand.1);
        }
        let models = models(device, &g);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, at), noon);
        let shot = rig.read();
        shot.save(format!("{out}/{name}.png")).expect("write png");
        shot
    };
    let mut shots = Vec::new();

    // The player's own bow, at rest at the eye, drawn a quarter, a half and
    // all the way, at the world's narrowest usual field and a wide one (the
    // hand has its own projection, so only the world moves between them).
    let eye = Vec3::new(6.5, GROUND + 1.62, 11.5);
    let ahead = eye + Vec3::new(4.0, 0.0, 0.0);
    for fov in [70.0f32, 90.0] {
        rig.fov.set(fov);
        for (stage, bow, draw) in [
            ("rest", BLOCK_BOW, 0.0),
            ("quarter", BLOCK_BOW, 0.25),
            ("half", BLOCK_BOW, 0.5),
            ("full", BLOCK_BOW, 1.0),
            ("composite_full", BLOCK_COMPOSITE_BOW, 1.0),
        ] {
            let mut hand = crate::logic::hand::Hand::new();
            hand.nock(Some(BLOCK_FLINT_ARROW));
            for _ in 0..30 {
                hand.set_arms(Some(draw), None, 1.0 / 60.0);
            }
            let name = format!("bow_fp{fov}_{stage}");
            shots.push(shoot(&nobody, &empty, Some((&hand, bow)), &name, eye, ahead));
        }
    }
    rig.fov.set(FOV_DEGREES);

    // ...and let go: the bow kicks, the string is straight, and the arrow
    // is in the air leaving the bow, a few frames on.
    let look = (ahead - eye).normalize();
    for (name, frames) in [("loose_frame_1", 1), ("loose_frame_3", 3), ("loose_frame_8", 8)] {
        let mut hand = crate::logic::hand::Hand::new();
        hand.nock(Some(BLOCK_FLINT_ARROW));
        for _ in 0..30 {
            hand.set_arms(Some(1.0), None, 1.0 / 60.0);
        }
        hand.loose();
        let mut arms = crate::logic::arms::Arms::default();
        arms.loosed(eye.as_dvec3(), look, BLOCK_BOW, 1.0, BLOCK_FLINT_ARROW, crate::logic::hand::loosed_from());
        for _ in 0..frames {
            hand.set_arms(None, None, 1.0 / 60.0);
            arms.fly(1.0 / 60.0, (0.0, 0.0), |_, _, _| Some(primitive_shared::types::BLOCK_AIR));
        }
        let mut entities = Entities::default();
        entities.set_own_arrows(&arms, 1);
        shots.push(shoot(&nobody, &entities, Some((&hand, BLOCK_BOW)), name, eye, ahead));
    }

    // Somebody else drawing, from the side, the front and behind.
    let feet = Vec3::new(9.5, GROUND, 11.5);
    let chest = feet + Vec3::new(0.0, 1.1, 0.0);
    for (name, draw, eye) in [
        ("bow_other_quarter_left", 0.25, chest + Vec3::new(0.4, 0.2, -2.0)),
        ("bow_other_full_left", 1.0, chest + Vec3::new(0.4, 0.2, -2.0)),
        ("bow_other_full_right", 1.0, chest + Vec3::new(0.4, 0.2, 2.0)),
        ("bow_other_full_front", 1.0, chest + Vec3::new(2.2, 0.3, -0.8)),
        ("bow_other_full_behind", 1.0, chest + Vec3::new(-1.8, 0.6, 0.9)),
        ("bow_other_full_top", 1.0, chest + Vec3::new(0.7, 2.4, 0.0)),
    ] {
        shots.push(shoot(&figure(feet, BLOCK_BOW, draw), &empty, None, name, eye, chest));
    }

    // Arrows in the air: going up, coming down, across -- each should point
    // along its flight -- and one stuck point-down where it fell.
    let arrow = |id: u64, at: Vec3, velocity: [f32; 3], stuck: bool, block: BlockId| EntityState {
        id,
        x: f64::from(at.x),
        y: f64::from(at.y),
        z: f64::from(at.z),
        kind: EntityKind::Arrow { block, velocity, stuck, shooter: 1, lodged: None },
    };
    let states = vec![
        arrow(61, Vec3::new(10.0, GROUND + 2.6, 9.5), [3.0, 30.0, 0.0], false, BLOCK_FLINT_ARROW),
        arrow(62, Vec3::new(11.5, GROUND + 1.8, 9.5), [4.0, -28.0, 0.0], false, BLOCK_IRON_ARROW),
        arrow(63, Vec3::new(12.8, GROUND + 1.4, 9.5), [30.0, 4.0, 0.0], false, BLOCK_FLINT_ARROW),
        arrow(64, Vec3::new(13.8, GROUND - 0.1, 9.5), [0.1, -1.0, 0.0], true, BLOCK_FLINT_ARROW),
    ];
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    entities.apply_snapshot(1, &states);
    entities.apply_snapshot(2, &states);
    let middle = Vec3::new(12.0, GROUND + 1.4, 9.5);
    shots.push(shoot(&nobody, &entities, None, "arrows_up_down_across", middle + Vec3::new(0.0, 0.2, 4.0), middle));

    // The rod in the hand, and the worm in the hand and on the ground.
    let hand = crate::logic::hand::Hand::new();
    shots.push(shoot(&nobody, &empty, Some((&hand, BLOCK_FISHING_ROD)), "rod_fp", eye, ahead));
    let worm = vec![EntityState {
        id: 70,
        x: 8.0,
        y: f64::from(GROUND + 0.15),
        z: 11.5,
        kind: EntityKind::Item { block: BLOCK_WORM, count: 1 },
    }];
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    entities.apply_snapshot(1, &worm);
    entities.apply_snapshot(2, &worm);
    shots.push(shoot(&nobody, &entities, Some((&hand, BLOCK_WORM)), "worm_fp_and_ground", eye, Vec3::new(8.0, GROUND + 0.2, 11.5)));

    let refs: Vec<&image::RgbaImage> = shots.iter().collect();
    sheet(&refs).save(format!("{out}/bow_sheet.png")).expect("write png");
    println!("pictures in {out}");
}

/// **A plant dug up whole, in the hand, on the ground and on the belt**,
/// before and after: "у добытых цельных растений нет корня и земли".
///
/// ```text
/// GPU_REPRO_DIR=<absolute dir> cargo test -p primitive_client --lib \
///     what_a_plant_dug_up_whole_looks_like -- --ignored --nocapture
/// ```
///
/// The hand and the ground go through this rig's real pipelines; "before" is
/// `carried_models: false`, the sprite cut from the plant's icon that a
/// rooted plant was carried as. The belt is the belt's own vertices
/// (`hotbar::build_into`) laid onto the same pictures the atlas was built
/// from, on the CPU -- the interface's pipeline is the one thing this rig
/// does not build -- once as it was (each plant's icon alone) and once as it
/// is now.
#[test]
#[ignore = "a tool: needs a GPU; photographs a plant dug up whole in the hand, on the ground and on the belt"]
fn what_a_plant_dug_up_whole_looks_like() {
    use primitive_shared::garden::{rooted, LAST_STAGE};
    use primitive_shared::types::{block_kind, BLOCK_BERRY_BUSH, BLOCK_FERN, BLOCK_FLOWER, BLOCK_TALL_GRASS, VARIANT_SHIFT};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 720), 4);
    let dying = |plant: BlockId| block_kind(plant) | (BlockId::from(LAST_STAGE - 1) << VARIANT_SHIFT);
    let flower = rooted(BLOCK_FLOWER).unwrap();
    let row: [(BlockId, f32); 5] = [
        (BLOCK_FLOWER, 10.6),
        (flower, 11.4),
        (rooted(BLOCK_TALL_GRASS).unwrap(), 12.2),
        (rooted(BLOCK_FERN).unwrap(), 13.0),
        (dying(BLOCK_BERRY_BUSH), 13.8),
    ];
    let states: Vec<EntityState> = row
        .iter()
        .enumerate()
        .map(|(i, &(block, x))| EntityState {
            id: 100 + i as u64,
            x: f64::from(x),
            y: f64::from(GROUND + 0.15),
            z: 8.5,
            kind: EntityKind::Item { block, count: 1 },
        })
        .collect();
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    entities.apply_snapshot(1, &states);
    entities.apply_snapshot(2, &states);
    std::thread::sleep(std::time::Duration::from_millis(300));
    let eye = Vec3::new(12.2, GROUND + 1.25, 10.4);
    let at = Vec3::new(12.2, GROUND + 0.2, 8.5);
    let noon = 0.5;
    let players = RemotePlayers::default();
    for (held, name) in [(flower, "flower"), (dying(BLOCK_BERRY_BUSH), "bush_wilting")] {
        for (carried, look) in [(false, "before"), (true, "after")] {
            let g = geometry(&textures, &world, &entities, &players, eye, held, carried);
            rig.frame(Look::After, Quality::Balanced, false, &world, &models(device, &g), (eye, at), noon);
            let shot = rig.read();
            shot.save(format!("{out}/dug_up_{name}_{look}.png")).expect("write png");
            hand_corner(&shot).save(format!("{out}/dug_up_{name}_in_hand_{look}.png")).expect("write png");
        }
    }

    // The belt: the picked flower, the same flower dug up, a tuft, a fern,
    // and a bush nearly dead.
    let mut inventory = crate::logic::inventory::Inventory::new();
    for (slot, &(block, _)) in row.iter().enumerate() {
        inventory.put_in_slot(slot, primitive_shared::inventory::Stack::new(block, 1));
    }
    let layers = textures.face_layers();
    // Every picture the belt can wear, by layer: the extras by their place
    // in the list, and the plants by the file `blocks.toml` gives them.
    let mut files: HashMap<u32, String> = HashMap::new();
    for (index, path) in crate::engine::texture::EXTRA_TEXTURES.iter().enumerate() {
        files.insert(layers.extra(index), (*path).to_string());
    }
    for (kind, path) in [
        (BLOCK_FLOWER, "plants/flower.png"),
        (BLOCK_TALL_GRASS, "plants/grass_mesh.png"),
        (BLOCK_FERN, "plants/fern.png"),
        (BLOCK_BERRY_BUSH, "plants/berry_bush.png"),
    ] {
        files.insert(crate::ui::inventory_screen::icon_layer(&layers, kind), path.to_string());
    }
    let pictures: HashMap<u32, image::RgbaImage> = files
        .into_iter()
        .filter_map(|(layer, path)| Some((layer, image::open(assets().join("textures").join(&path)).ok()?.to_rgba8())))
        .collect();
    for (look, with_clods) in [("before", false), ("after", true)] {
        let mut vertices = Vec::new();
        crate::ui::hotbar::build_into(&textures, &inventory, 0, &mut vertices);
        if !with_clods {
            // As it was: the plant's own icon over the whole slot, and no clod.
            vertices = before_the_clods(&vertices, layers.root_clod());
        }
        belt_picture(&vertices, &pictures, 5).save(format!("{out}/dug_up_on_the_belt_{look}.png")).expect("write png");
    }
    println!("pictures in {out}");
}

/// The belt as it was drawn before a rooted plant sat on a clod: every clod
/// quad gone, and the plant quad before it grown back to the slot's icon.
fn before_the_clods(vertices: &[crate::ui::hotbar::HotbarVertex], clod: u32) -> Vec<crate::ui::hotbar::HotbarVertex> {
    let quads: Vec<&[crate::ui::hotbar::HotbarVertex]> = vertices.chunks(6).collect();
    let mut out = Vec::new();
    for (i, quad) in quads.iter().enumerate() {
        if quad[0].tex_layer == clod {
            continue;
        }
        if let Some(whole) = quads.get(i + 1).filter(|q| q[0].tex_layer == clod) {
            for (k, v) in quad.iter().enumerate() {
                out.push(crate::ui::hotbar::HotbarVertex { position: whole[k].position, ..*v });
            }
        } else {
            out.extend_from_slice(quad);
        }
    }
    out
}

/// The belt's quads for the first `slots` squares, rasterised from the
/// pictures they wear: nearest texel, alpha over, tint multiplied -- what
/// `hotbar.wgsl` does with them.
fn belt_picture(vertices: &[crate::ui::hotbar::HotbarVertex], pictures: &HashMap<u32, image::RgbaImage>, slots: usize) -> image::RgbaImage {
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for v in vertices {
        for a in 0..2 {
            lo[a] = lo[a].min(v.position[a]);
            hi[a] = hi[a].max(v.position[a]);
        }
    }
    // Only the first `slots` squares: the belt is ten, and five say it.
    let width_all = hi[0] - lo[0];
    hi[0] = lo[0] + width_all * slots as f32 / crate::ui::hotbar::MAX_SLOTS as f32;
    let scale = 1600.0 / (hi[0] - lo[0]);
    let (w, h) = ((hi[0] - lo[0]) * scale, (hi[1] - lo[1]) * scale);
    let mut img = image::RgbaImage::from_pixel(w as u32, h as u32 + 1, image::Rgba([70, 74, 66, 255]));
    for quad in vertices.chunks(6) {
        let left = quad.iter().map(|v| v.position[0]).fold(f32::MAX, f32::min);
        let right = quad.iter().map(|v| v.position[0]).fold(f32::MIN, f32::max);
        let bottom = quad.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
        let top = quad.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
        let picture = pictures.get(&quad[0].tex_layer);
        if picture.is_none() && quad[0].tex_layer != crate::ui::hotbar::UNTEXTURED {
            continue;
        }
        let (px0, px1) = (((left - lo[0]) * scale) as i32, ((right - lo[0]) * scale) as i32);
        let (py0, py1) = (((hi[1] - top) * scale) as i32, ((hi[1] - bottom) * scale) as i32);
        if px1 <= px0 || py1 <= py0 {
            continue;
        }
        for py in py0.max(0)..py1.min(img.height() as i32) {
            for px in px0.max(0)..px1.min(img.width() as i32) {
                let (u, t) = ((px - px0) as f32 / (px1 - px0) as f32, (py - py0) as f32 / (py1 - py0) as f32);
                let texel = match picture {
                    Some(p) => {
                        let tx = ((u * p.width() as f32) as u32).min(p.width() - 1);
                        let ty = ((t * p.height() as f32) as u32).min(p.height() - 1);
                        p.get_pixel(tx, ty).0.map(|c| f32::from(c) / 255.0)
                    }
                    None => [1.0; 4],
                };
                let tint = quad[0].tint;
                let a = texel[3] * tint[3];
                if a <= 0.01 {
                    continue;
                }
                let dst = img.get_pixel_mut(px as u32, py as u32);
                for c in 0..3 {
                    let src = texel[c] * tint[c] * 255.0;
                    dst.0[c] = (f32::from(dst.0[c]) * (1.0 - a) + src * a).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    img
}

/// Another player and the hand at work, photographed frame by frame. A child
/// of this file for its rig, its world and its grass.
#[path = "player_anim_repro.rs"]
mod player_anim_repro;

/// A blow from the side and a crawl that dies, frame by frame. A child of
/// this file for its rig, its world and its grass.
#[path = "combat_repro.rs"]
mod combat_repro;

/// The player's own body seen from inside it. A child of this file for its
/// rig, its world and its grass.
#[path = "first_person_body_repro.rs"]
mod first_person_body_repro;

/// Riding, from the saddle: the horse under the eye frame after frame. A
/// child of this file for its rig and its world.
#[path = "riding_repro.rs"]
mod riding_repro;

/// Every garment in every posture. A child of this file for its rig, its
/// world and its grass.
#[path = "armour_repro.rs"]
mod armour_repro;

/// Every item built of parts, held, dropped and close. A child of this file
/// for its rig, its world and its grass.
#[path = "item_parts_repro.rs"]
mod item_parts_repro;

/// Every skin's face, close, front and three quarters. A child of this
/// file for its rig and its grass.
#[path = "face_repro.rs"]
mod face_repro;

/// **What is in the hand, wherever the render origin happens to stand.**
/// Written for "освещение или что-то другое странно влияет на предметы в
/// руках", the night after the grade and the air's light went in.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/primitive-shots/hud-fix \
///     cargo test -p primitive_client --lib what_the_hand_holds_wherever_the_origin_stands -- --ignored --nocapture
/// HELD_TAG=before PRIMITIVE_OPT_GRADE=0 <the same>      # the grade off
/// ```
///
/// The render origin moves in whole blocks and only once the camera is
/// `ORIGIN_STEP` (64) from it, so a walking player is anywhere from nought
/// to sixty-four blocks from it on any frame. Nothing about the picture may
/// depend on that number, and the hand -- built in view space, with no
/// world position at all -- is the thing most likely to let it in. So each
/// held thing is photographed from one eye, once with the origin under it
/// (the frame after a move) and once sixty blocks off (the frame before
/// one), at noon, dusk, night and in a cave; the two must be the same
/// picture. A sheet per light: near origin above, far below.
#[test]
#[ignore = "a tool: needs a GPU; photographs held things with the render origin near and far, to GPU_REPRO_DIR"]
fn what_the_hand_holds_wherever_the_origin_stands() {
    use primitive_shared::types::{BLOCK_COOKED_MEAT, BLOCK_STONE_AXE, BLOCK_TORCH_LIT};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("HELD_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 4);
    let layers = textures.face_layers();
    let (eye, at) = (Vec3::new(12.4, 5.62, 11.8), Vec3::new(12.4, 4.6, 6.0));
    let near = eye.floor();
    // Sixty blocks, inside the sixty-four the origin waits for.
    let far = near - Vec3::new(44.0, 0.0, 40.0);
    let held = [("axe", BLOCK_STONE_AXE), ("stone", BLOCK_COBBLESTONE), ("torch", BLOCK_TORCH_LIT), ("meat", BLOCK_COOKED_MEAT)];
    // (name, time of day, the light at the eye: sky, block)
    let lights = [("noon", 0.5f32, (15u8, 0u8)), ("dusk", 0.755, (15, 0)), ("night", 0.95, (15, 0)), ("cave", 0.5, (0, 2))];
    let mut worst = 0u8;
    for (when, t, light) in lights {
        let mut rows: Vec<image::RgbaImage> = Vec::new();
        for (where_, origin) in [("near", near), ("far", far)] {
            rig.origin.set(origin);
            for (name, block) in held {
                let mut g = Geometry::default();
                let flame = primitive_shared::types::is_lit_torch(block).then(|| textures.torch_flame_layer());
                crate::logic::hand::Hand::new().build_into_as(
                    true,
                    Some(block),
                    &layers,
                    Some(&textures),
                    light,
                    flame,
                    true,
                    &mut g.hand.0,
                    &mut g.hand.1,
                );
                let models = models(device, &g);
                rig.frame(Look::After, Quality::Balanced, true, &world, &models, (eye, at), t);
                let corner = hand_corner(&rig.read());
                corner.save(format!("{out}/held_{name}_{when}_{where_}_{tag}.png")).expect("write png");
                rows.push(corner);
            }
        }
        // How far apart the same held thing came out, near against far.
        let half = rows.len() / 2;
        for k in 0..half {
            let (a, b) = (&rows[k], &rows[k + half]);
            let differ = a.pixels().zip(b.pixels()).map(|(p, q)| (0..3).map(|c| p.0[c].abs_diff(q.0[c])).max().unwrap_or(0)).max().unwrap_or(0);
            println!("{when} {}: near and far differ by up to {differ} levels", held[k].0);
            worst = worst.max(differ);
        }
        let refs: Vec<&image::RgbaImage> = rows.iter().collect();
        sheet(&refs).save(format!("{out}/held_sheet_{when}_{tag}.png")).expect("write png");
    }
    println!("worst near/far difference {worst}; pictures in {out}");
}

/// **The hand does not know where the render origin is.** The hand is built
/// in view space and sits at the eye, and the render origin is anywhere from
/// nought to sixty-four blocks from the eye depending on how far the player
/// has walked since it last moved -- so nothing about the hand may change
/// with it.
///
/// Written for "освещение странно влияет на предметы в руках": `vs_held` left
/// `shade_cell` at nought, which is the origin, and the air in `shade_lit_sky`
/// measures its depth from `shade_cell`. A held axe was hazed by the walk
/// since the origin moved -- greyed and, with the grade, paled toward the
/// horizon -- up to 64 levels of 255 at sixty blocks, worst in a dark cave,
/// where the hand glowed milky. Photographed by
/// `what_the_hand_holds_wherever_the_origin_stands`.
///
/// The test compares the hand's corner of the frame from one eye, with the
/// origin under the eye and sixty blocks off, in daylight and in a cave. The
/// ground behind the hand is drawn too and moves with the origin by float
/// rounding alone, so a few stray pixels are allowed and a hazed hand --
/// thousands of pixels -- is not.
#[test]
fn the_hand_looks_the_same_wherever_the_render_origin_stands() {
    use primitive_shared::types::BLOCK_STONE_AXE;
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (480, 270), 1);
    let layers = textures.face_layers();
    let (eye, at) = (Vec3::new(12.4, 5.62, 11.8), Vec3::new(12.4, 4.6, 6.0));
    let mut g = Geometry::default();
    for light in [(15u8, 0u8), (0, 2)] {
        g.hand.0.clear();
        g.hand.1.clear();
        crate::logic::hand::Hand::new().build_into_as(true, Some(BLOCK_STONE_AXE), &layers, Some(&textures), light, None, true, &mut g.hand.0, &mut g.hand.1);
        let models = models(device, &g);
        let shots: Vec<image::RgbaImage> = [eye.floor(), eye.floor() - Vec3::new(44.0, 0.0, 40.0)]
            .into_iter()
            .map(|origin| {
                rig.origin.set(origin);
                rig.frame(Look::After, Quality::Balanced, false, &world, &models, (eye, at), 0.5);
                hand_corner(&rig.read())
            })
            .collect();
        let apart = shots[0]
            .pixels()
            .zip(shots[1].pixels())
            .filter(|(p, q)| (0..3).any(|c| p.0[c].abs_diff(q.0[c]) > 4))
            .count();
        let total = (shots[0].width() * shots[0].height()) as usize;
        assert!(
            apart * 200 < total,
            "light {light:?}: {apart} of {total} pixels of the hand's corner changed when the render origin \
             moved sixty blocks from the eye -- something the hand is lit or hazed by is measured from the origin"
        );
    }
    rig.origin.set(ORIGIN);
}

/// **Every torch in the game, photographed**: a standing torch alight and
/// one burnt out against a stone wall, the hand torch dropped in each of its
/// three states beside the standing torch's own item, somebody holding one
/// alight, and one in the photographer's own hand -- at noon and at night,
/// from two paces and from eight.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/primitive-shots/torch \
///     cargo test -p primitive_client --lib what_torches_look_like -- --ignored --nocapture
/// ```
///
/// `TORCH_TAG` names the run (`before`, `after`), and `TORCH_HELD=sprite`
/// holds and drops the hand torch the way it was before it had a model
/// (`carried_models: false`), so the hand's before-and-after is one binary.
/// There is no wall torch to photograph: a torch is never placed on a wall
/// (`blocks.rs`, the torch rows), and the standing torch is the placed one.
#[test]
#[ignore = "a tool: needs a GPU; photographs every torch to GPU_REPRO_DIR"]
fn what_torches_look_like() {
    use primitive_shared::protocol::{Gesture, Outfit, PlayerState, Posture};
    use primitive_shared::types::{
        BLOCK_STANDING_TORCH, BLOCK_STANDING_TORCH_LIT, BLOCK_STANDING_TORCH_OUT, BLOCK_TORCH, BLOCK_TORCH_LIT,
        BLOCK_TORCH_SPENT,
    };
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("TORCH_TAG").unwrap_or_else(|_| "now".to_string());
    let carried_models = std::env::var("TORCH_HELD").map_or(true, |held| held != "sprite");
    std::fs::create_dir_all(&out).expect("output directory");
    // The player's own anisotropy.
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let mut extra = vec![
        (6, 4, 8, BLOCK_STANDING_TORCH),
        (6, 5, 8, BLOCK_STANDING_TORCH_LIT),
        (8, 4, 8, BLOCK_STANDING_TORCH),
        (8, 5, 8, BLOCK_STANDING_TORCH_OUT),
    ];
    // A stone wall behind them, so a flame is seen against something...
    for x in 4..=10 {
        for y in 4..=6 {
            extra.push((x, y, 6, BLOCK_COBBLESTONE));
        }
    }
    // ...and on it a torch alight and one burnt out, facing out of it
    // (south: the wall is behind them, at -z).
    use primitive_shared::types::{faced, Facing, BLOCK_WALL_TORCH, BLOCK_WALL_TORCH_OUT};
    extra.push((9, 5, 7, faced(BLOCK_WALL_TORCH, Facing::North)));
    extra.push((10, 5, 7, faced(BLOCK_WALL_TORCH_OUT, Facing::North)));
    let world = world_with(device, queue, &textures, &extra);
    let layers = textures.face_layers();

    let item = |id: u64, x: f32, z: f32, block: BlockId| EntityState {
        id,
        x: f64::from(x),
        y: f64::from(GROUND + 0.15),
        z: f64::from(z),
        kind: EntityKind::Item { block, count: 1 },
    };
    let drops = vec![
        item(1, 5.5, 10.5, BLOCK_TORCH),
        item(2, 6.5, 10.5, BLOCK_TORCH_LIT),
        item(3, 7.5, 10.5, BLOCK_TORCH_SPENT),
        item(4, 8.7, 10.5, BLOCK_STANDING_TORCH),
    ];
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    entities.apply_snapshot(1, &drops);
    entities.apply_snapshot(2, &drops);
    std::thread::sleep(std::time::Duration::from_millis(300));

    // Somebody facing +X with a lit torch in the right hand (+Z side).
    let holder_feet = Vec3::new(12.5, GROUND, 9.5);
    let mut players = RemotePlayers::default();
    {
        let mut outfit = Outfit::BARE;
        outfit.holding = BLOCK_TORCH_LIT;
        let state = PlayerState {
            id: 7,
            x: f64::from(holder_feet.x),
            y: f64::from(holder_feet.y),
            z: f64::from(holder_feet.z),
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
            outfit,
            posture: Posture::Standing,
            gesture: Gesture::default(),
            limp: 0,
            limp_left: false,
            arms: 0,
            moved_at: 0,
            skin: 0,
            free_look: false,
        };
        players.set_tick_rate(20.0);
        players.apply_snapshot(1, &[state], None);
        players.apply_snapshot(2, &[state], None);
        for _ in 0..60 {
            players.tick(1.0 / 120.0);
        }
    }

    let rig = Rig::new(device, queue, &textures, assets(), (1280, 720), 4);
    let chest = holder_feet + Vec3::new(0.0, 1.05, 0.0);
    let views: [(&str, Vec3, Vec3); 9] = [
        ("wall", Vec3::new(10.6, 5.9, 9.6), Vec3::new(9.6, 5.5, 7.4)),
        ("wall_side", Vec3::new(12.3, 5.6, 7.6), Vec3::new(9.5, 5.6, 7.3)),
        ("above", Vec3::new(6.9, 7.4, 9.0), Vec3::new(6.5, 5.3, 8.5)),
        ("close", Vec3::new(7.0, 5.9, 10.9), Vec3::new(7.0, 5.0, 8.0)),
        ("far", Vec3::new(7.5, 6.0, 17.0), Vec3::new(7.5, 5.0, 8.5)),
        ("head", Vec3::new(7.4, 5.7, 9.4), Vec3::new(6.5, 5.35, 8.5)),
        ("drops", Vec3::new(7.1, 5.2, 12.0), Vec3::new(7.1, 4.1, 10.5)),
        ("holder_front", chest + Vec3::new(2.2, 0.35, 0.3), chest + Vec3::new(0.0, 0.2, 0.2)),
        ("holder_side", chest + Vec3::new(0.2, 0.3, 2.3), chest + Vec3::new(0.0, 0.2, 0.0)),
    ];
    let mut sheet_shots = Vec::new();
    for (when, time, carried) in [("noon", 0.5f32, 0.0f32), ("night", 0.0, 12.0)] {
        rig.carried_light.set(carried);
        for (view, eye, at) in views {
            let mut g = Geometry::default();
            entities.build_meshes_as(
                ORIGIN,
                &layers,
                &world.light,
                Some(&textures),
                carried_models,
                &mut g.entity.0,
                &mut g.entity.1,
                &mut g.item.0,
                &mut g.item.1,
            );
            crate::net::remote_players::build_held_items_into(
                &players,
                ORIGIN,
                &layers,
                &world.light,
                Some(&textures),
                &mut g.entity.0,
                &mut g.entity.1,
                &mut g.item.0,
                &mut g.item.1,
            );
            crate::net::remote_players::build_actor_mesh_into(&players, None, ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
            crate::logic::hand::Hand::new().build_into_as(
                true,
                Some(BLOCK_TORCH_LIT),
                &layers,
                Some(&textures),
                crate::logic::entities::sampled_light(eye.as_dvec3(), &world.light),
                Some(textures.torch_flame_layer() + 2),
                carried_models,
                &mut g.hand.0,
                &mut g.hand.1,
            );
            let models = models(device, &g);
            rig.frame(Look::After, Quality::Balanced, time > 0.2, &world, &models, (eye, at), time);
            let shot = rig.read();
            shot.save(format!("{out}/{view}_{when}_{tag}.png")).expect("write png");
            if view == "close" {
                hand_corner(&shot).save(format!("{out}/hand_{when}_{tag}.png")).expect("write png");
            }
            sheet_shots.push(shot);
        }
    }
    let refs: Vec<&image::RgbaImage> = sheet_shots.iter().collect();
    sheet(&refs).save(format!("{out}/sheet_{tag}.png")).expect("write png");
    println!("pictures in {out}");
}

/// **Arrows in the shade, beside things that are not arrows.**
///
/// ```text
/// GPU_REPRO_DIR=<absolute dir> cargo test -p primitive_client --lib \
///     what_an_arrow_looks_like_in_the_shade -- --ignored --nocapture
/// ```
///
/// Written for "стрелы в любой тени чернеют очень сильно". Each arrow stands
/// beside a dropped stick in the same light: in the grass in the sun, in the
/// grass under a crown, in the trunk, in the side of the wall, in the air
/// under the crown, and at night by a torch. Every arrow and stick is drawn
/// alone over the empty scene, and the line printed for it is the mean
/// brightness of the pixels it changed -- an arrow is a few pixels wide, and
/// a probe square would mostly measure the grass behind it.
#[test]
#[ignore = "a tool: needs a GPU; photographs arrows stuck in the sun, in the shade and by a fire to GPU_REPRO_DIR"]
fn what_an_arrow_looks_like_in_the_shade() {
    use primitive_shared::arms::BLOCK_FLINT_ARROW;
    use primitive_shared::types::{BLOCK_LEAVES, BLOCK_LOG, BLOCK_STANDING_TORCH_LIT, BLOCK_STICK};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    // A crown of leaves on a trunk, east of the wall, and a torch at the
    // wall's foot for the night.
    let mut extra = Vec::new();
    for x in 5..=10 {
        for z in 8..=13 {
            for y in 7..=8 {
                extra.push((x, y, z, BLOCK_LEAVES));
            }
        }
    }
    for y in 4..=6 {
        extra.push((8, y, 11, BLOCK_LOG));
    }
    extra.push((3, 4, 13, BLOCK_STANDING_TORCH_LIT));
    let world = world_with(device, queue, &textures, &extra);
    let rig = Rig::new(device, queue, &textures, assets(), (1280, 720), 4);
    let layers = textures.face_layers();

    let arrow = |at: Vec3, velocity: [f32; 3], stuck: bool| EntityState {
        id: 60,
        x: f64::from(at.x),
        y: f64::from(at.y),
        z: f64::from(at.z),
        kind: EntityKind::Arrow { block: BLOCK_FLINT_ARROW, velocity, stuck, shooter: 1, lodged: None },
    };
    let stick = |at: Vec3| EntityState {
        id: 61,
        x: f64::from(at.x),
        y: f64::from(GROUND + 0.15),
        z: f64::from(at.z),
        kind: EntityKind::Item { block: BLOCK_STICK, count: 1 },
    };
    // (where, the arrow, the stick beside it)
    let cases: Vec<(&str, EntityState, EntityState)> = vec![
        ("grass in the sun", arrow(Vec3::new(11.0, GROUND - 0.1, 12.6), [0.6, -0.8, 0.0], true), stick(Vec3::new(11.1, 0.0, 13.5))),
        ("grass under the crown", arrow(Vec3::new(6.5, GROUND - 0.1, 10.5), [0.6, -0.8, 0.0], true), stick(Vec3::new(6.6, 0.0, 11.4))),
        // The server leaves a stuck arrow's point `archery::BITES_IN` into
        // the cell it hit, so these two points are inside the log and the
        // wall, as a real one's is.
        ("the trunk", arrow(Vec3::new(8.6, 5.2, 11.9), [0.0, -0.1, -1.0], true), stick(Vec3::new(8.6, 0.0, 12.6))),
        ("the wall", arrow(Vec3::new(1.95, 5.0, 12.5), [-1.0, -0.1, 0.0], true), stick(Vec3::new(2.6, 0.0, 12.5))),
        ("the air under the crown", arrow(Vec3::new(7.0, 5.0, 9.5), [30.0, -2.0, 0.0], false), stick(Vec3::new(6.6, 0.0, 9.5))),
    ];
    let shoot = |states: &[EntityState], time: f32, camera: (Vec3, Vec3)| {
        let mut entities = Entities::default();
        entities.set_tick_rate(20.0);
        entities.apply_snapshot(1, states);
        entities.apply_snapshot(2, states);
        let mut g = Geometry::default();
        entities.build_meshes_as(ORIGIN, &layers, &world.light, Some(&textures), true, &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
        let models = models(device, &g);
        rig.frame(Look::After, Quality::Balanced, time > 0.2 && time < 0.8, &world, &models, camera, time);
        rig.read()
    };
    // The mean brightness of what `with` changed over `without`.
    let changed = |with: &image::RgbaImage, without: &image::RgbaImage| {
        let (mut sum, mut n) = (0.0f64, 0.0f64);
        for (a, b) in with.pixels().zip(without.pixels()) {
            if a.0.iter().zip(b.0.iter()).any(|(x, y)| x.abs_diff(*y) > 6) {
                sum += a.0[..3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0;
                n += 1.0;
            }
        }
        sum / n.max(1.0)
    };
    let tag = std::env::var("ARROW_SHADE_TAG").unwrap_or_else(|_| "now".to_string());
    let mut shots = Vec::new();
    // Close enough that an arrow is more than a line of pixels.
    let camera = (Vec3::new(9.8, 5.5, 15.2), Vec3::new(5.8, 4.6, 11.0));
    for (when, time) in [("noon", 0.45f32), ("golden", 0.70)] {
        let empty = shoot(&[], time, camera);
        for (name, a, s) in &cases {
            let lone_arrow = shoot(std::slice::from_ref(a), time, camera);
            let lone_stick = shoot(std::slice::from_ref(s), time, camera);
            println!("{when} {name}: arrow {:.0}, stick {:.0}", changed(&lone_arrow, &empty), changed(&lone_stick, &empty));
        }
        let all: Vec<EntityState> = cases
            .iter()
            .enumerate()
            .flat_map(|(i, (_, a, s))| {
                let (mut a, mut s) = (*a, *s);
                a.id = 100 + i as u64 * 2;
                s.id = 101 + i as u64 * 2;
                [a, s]
            })
            .collect();
        let shot = shoot(&all, time, camera);
        shot.save(format!("{out}/arrows_{when}_{tag}.png")).expect("write png");
        shots.push(shot);
    }
    // Night, by the torch: an arrow in the wall beside it, one in the grass,
    // and a stick.
    let camera = (Vec3::new(6.2, 5.4, 15.0), Vec3::new(2.4, 4.5, 12.4));
    let mut by_the_fire = [
        arrow(Vec3::new(1.95, 5.0, 12.2), [-1.0, -0.1, 0.0], true),
        arrow(Vec3::new(3.6, GROUND - 0.1, 11.8), [0.6, -0.8, 0.0], true),
        stick(Vec3::new(3.9, 0.0, 12.9)),
    ];
    let night = 0.02f32;
    let empty = shoot(&[], night, camera);
    println!(
        "night by the torch: arrow in the wall {:.0}, in the grass {:.0}, stick {:.0}",
        changed(&shoot(&by_the_fire[..1], night, camera), &empty),
        changed(&shoot(&by_the_fire[1..2], night, camera), &empty),
        changed(&shoot(&by_the_fire[2..], night, camera), &empty)
    );
    by_the_fire[1].id = 62;
    by_the_fire[2].id = 63;
    let shot = shoot(&by_the_fire, night, camera);
    shot.save(format!("{out}/arrows_night_{tag}.png")).expect("write png");
    shots.push(shot);
    let refs: Vec<&image::RgbaImage> = shots.iter().collect();
    sheet(&refs).save(format!("{out}/arrows_sheet_{tag}.png")).expect("write png");
    println!("pictures in {out}");
}

/// **A heap of ten things in one cell, in the sun and in the wall's shade,
/// shadows off and on** -- the report "предметы складываются в кучу, и у
/// кучи сломанный свет".
///
/// Two arrangements of the same ten: **as the server used to leave them**,
/// every middle at one point, each thing inside the other nine; and **as it
/// lays them now** (`items::Items::step`'s heap), side by side with a few on
/// top -- the arrangement the server test
/// `ten_things_tipped_out_at_one_point_lie_out_of_each_other_and_two_deep_at_most`
/// settles into, written in here so this tool needs no server. Each is drawn
/// beside one stone alone on the same grass, and the line printed for it is
/// the mean brightness of what the heap and the stone changed over the empty
/// ground: a heap lit like the ground beside it reads near the lone stone.
#[test]
#[ignore = "a tool: needs a GPU; photographs a heap of dropped things, at one point and laid out, to GPU_REPRO_DIR"]
fn what_a_heap_looks_like_in_the_light() {
    use primitive_shared::types::{BLOCK_APPLE, BLOCK_BERRIES, BLOCK_BONE, BLOCK_CLAY, BLOCK_FLINT, BLOCK_HIDE, BLOCK_LOG, BLOCK_STICK};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (1280, 720), 4);
    let layers = textures.face_layers();
    const TEN: [BlockId; 10] =
        [BLOCK_STONE, BLOCK_FLINT, BLOCK_STICK, BLOCK_LOG, BLOCK_DIRT, BLOCK_APPLE, BLOCK_BERRIES, BLOCK_BONE, BLOCK_CLAY, BLOCK_HIDE];
    // Offsets from the cell's middle, in blocks, and the layer: eight on the
    // grass and two blocks on blocks, as the server's heap laid ten things
    // tipped out at one point in `items_tests` (the same kinds, the cubes
    // where its cubes were).
    const LAID: [(f32, f32, u8); 10] = [
        (0.0, 0.0, 0),
        (0.438, -0.105, 0),
        (-0.117, 0.435, 0),
        (0.0, 0.0, 1),
        (0.021, -0.299, 0),
        (-0.448, -0.045, 0),
        (0.403, 0.444, 0),
        (-0.530, -0.531, 0),
        (0.016, -0.300, 1),
        (0.32, -0.679, 0),
    ];
    let heap = |middle: Vec3, laid: bool, first: u64| -> Vec<EntityState> {
        TEN.iter()
            .enumerate()
            .map(|(i, &block)| {
                let (dx, dz, layer) = if laid { LAID[i] } else { (0.0, 0.0, 0) };
                EntityState {
                    id: first + i as u64,
                    x: f64::from(middle.x + dx),
                    y: f64::from(GROUND + 0.15 + 0.3 * f32::from(layer)),
                    z: f64::from(middle.z + dz),
                    kind: EntityKind::Item { block, count: 1 },
                }
            })
            .collect()
    };
    let lone = |at: Vec3, id: u64| EntityState {
        id,
        x: f64::from(at.x),
        y: f64::from(GROUND + 0.15),
        z: f64::from(at.z),
        kind: EntityKind::Item { block: BLOCK_STONE, count: 1 },
    };
    let shoot = |states: &[EntityState], time: f32, shadows: bool, camera: (Vec3, Vec3)| {
        let mut entities = Entities::default();
        entities.set_tick_rate(20.0);
        entities.apply_snapshot(1, states);
        entities.apply_snapshot(2, states);
        std::thread::sleep(std::time::Duration::from_millis(300));
        let mut g = Geometry::default();
        entities.build_meshes_as(ORIGIN, &layers, &world.light, Some(&textures), true, &mut g.entity.0, &mut g.entity.1, &mut g.item.0, &mut g.item.1);
        let models = models(device, &g);
        rig.frame(Look::After, Quality::High, shadows, &world, &models, camera, time);
        rig.read()
    };
    let changed = |with: &image::RgbaImage, without: &image::RgbaImage| {
        let (mut sum, mut n) = (0.0f64, 0.0f64);
        for (a, b) in with.pixels().zip(without.pixels()) {
            if a.0.iter().zip(b.0.iter()).any(|(x, y)| x.abs_diff(*y) > 6) {
                sum += a.0[..3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0;
                n += 1.0;
            }
        }
        (sum / n.max(1.0), n)
    };
    // In the open by the reference row, and in the wall's shadow.
    let places = [
        ("open", Vec3::new(12.5, 0.0, 9.5), Vec3::new(14.5, 0.0, 9.5), (Vec3::new(13.0, 5.6, 11.6), Vec3::new(13.0, 4.2, 9.4))),
        ("wall", Vec3::new(2.5, 0.0, 9.5), Vec3::new(2.5, 0.0, 11.5), (Vec3::new(4.4, 5.6, 11.0), Vec3::new(2.4, 4.2, 10.0))),
    ];
    let mut shots = Vec::new();
    for (when, time) in [("noon", 0.45f32), ("golden", 0.70)] {
        for shadows in [false, true] {
            for (place, middle, alone, camera) in places {
                let empty = shoot(&[], time, shadows, camera);
                let stone = changed(&shoot(&[lone(alone, 90)], time, shadows, camera), &empty);
                for laid in [false, true] {
                    let mut states = heap(middle, laid, 10);
                    let ten = changed(&shoot(&states, time, shadows, camera), &empty);
                    states.push(lone(alone, 90));
                    let shot = shoot(&states, time, shadows, camera);
                    let how = if laid { "laid" } else { "at-one-point" };
                    let mode = if shadows { "shadows" } else { "flat" };
                    println!("{when} {mode} {place} {how}: heap {:.0} over {:.0} px, a stone alone {:.0}", ten.0, ten.1, stone.0);
                    shot.save(format!("{out}/heap_{place}_{when}_{mode}_{how}.png")).expect("write png");
                    shots.push(shot);
                }
            }
        }
    }
    let refs: Vec<&image::RgbaImage> = shots.iter().collect();
    sheet(&refs).save(format!("{out}/heap_sheet.png")).expect("write png");
    println!("pictures in {out}");
}

#[path = "shadow_edges_repro.rs"]
mod shadow_edges;

/// The block outline, the cracks and the lean-to, through this rig. See
/// `outline_repro`.
#[path = "outline_repro.rs"]
mod outline_repro;

/// A mine under the sun, soft, hard and unshadowed. See `mine_seam_repro`.
#[path = "mine_seam_repro.rs"]
mod mine_seam;

/// The owner's snowfield at dawn, edits and all. See `light_rect_repro`.
#[path = "light_rect_repro.rs"]
mod light_rect;

/// Shadow edges across the block models and the animals, up close. See
/// `model_shadow_steps_repro`.
#[path = "model_shadow_steps_repro.rs"]
mod model_shadow_steps;

/// Lumps of rubble and pebbles lying, dropped and held. See `boulder_repro`.
#[path = "boulder_repro.rs"]
mod boulder;

/// The kiln and the bloomery, cold and alight. See `furnace_repro`.
#[path = "furnace_repro.rs"]
mod furnace;

/// **A figure's shadow at its feet on HIGH, before and after «режь».**
///
/// ```text
/// HIGH_LIGHT_TAG=after GPU_REPRO_DIR=C:/absolute/dir \
///     cargo test -p primitive_client --profile quick --lib what_high_does_to_a_figures_shadow -- --ignored --nocapture
/// ```
///
/// The other player stood on the lawn, the shadows on the Hard step, at
/// noon and at golden hour, from two sides, in HIGH's light as it was
/// (Balanced) and as it is (Vivid). Run once on a build of the shader from
/// before the Hard step read every shadow at the ground's texel and once on
/// this one, with `HIGH_LIGHT_TAG` naming which, and the pictures put side
/// by side: the edge of the figure's shadow is smooth in the first and in
/// the lawn's own pixels in the second.
#[test]
#[ignore = "a tool: needs a GPU; photographs a figure's shadow at its feet on the Hard step to GPU_REPRO_DIR"]
fn what_high_does_to_a_figures_shadow() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("HIGH_LIGHT_TAG").unwrap_or_else(|_| "this".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    std::env::set_var("PRIMITIVE_POSE_PLAYERS", "1");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let entities = settled_entities();
    let rig = Rig::new(device, queue, &textures, assets(), (1280, 720), 4);
    rig.hard.set(true);
    let feet = FIGURE + Vec3::new(0.5, 0.0, 0.0);
    let views = [
        ("feet_from_south", feet + Vec3::new(-1.8, 2.6, 3.2), feet + Vec3::new(0.4, 0.0, -0.6)),
        ("feet_from_north", feet + Vec3::new(1.8, 2.6, -3.2), feet + Vec3::new(-0.4, 0.0, 0.6)),
    ];
    for (view, eye, at) in views {
        let players = posed_player(eye);
        let models = models(device, &geometry(&textures, &world, &entities, &players, eye, BLOCK_BARREL, true));
        for (when, t) in [("noon", 0.5f32), ("golden", 0.70)] {
            for quality in [Quality::Balanced, Quality::Vivid] {
                rig.frame(Look::After, quality, true, &world, &models, (eye, at), t);
                let name = format!("{out}/{tag}_figure_{view}_{when}_{}.png", format!("{quality:?}").to_lowercase());
                rig.read().save(&name).expect("write png");
            }
        }
    }
    rig.hard.set(false);
    println!("pictures in {out}");
}
