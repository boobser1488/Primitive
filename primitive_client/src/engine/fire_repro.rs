//! **Fire, photographed**: what the fire work of this release looks like
//! through the real terrain shader, at noon and at night, with nobody at a
//! keyboard.
//!
//! ```text
//! GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/shots/fire \
//!     cargo test -p primitive_client --lib \
//!     what_fire_leaves_in_the_world -- --ignored --nocapture
//! ```
//!
//! One row of the camp, left to right: a campfire with planks laid on it
//! (the black block of the report), boards and a log alight, the char they
//! leave, a standing torch alight and one burnt out, a pit kiln holding a
//! brick, a mould, a jug and a pot, the same pit under its first armful of
//! fibre, a cobble ceiling at each stage of soot over three posts, and a
//! furrow with ash dug into it beside one without.
//!
//! Particles and the smoke fog are not in these pictures: they are not
//! terrain, and the tests in `particles` and `fog` hold them.
//!
//! **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the crate's
//! own directory, and a relative one lands there.

use super::*;
use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
use crate::engine::sky::Sky;
use crate::logic::chunk_manager::ChunkManager;
use crate::settings::ClientSettings;
use glam::Vec3;
use primitive_shared::lighting::LightMap;
use primitive_shared::pit::Stage;
use primitive_shared::types::{
    oriented, Axis, BlockId, Chunk, BLOCK_AIR, BLOCK_BRICK_RAW, BLOCK_BURNING_LOG, BLOCK_BURNING_PLANKS,
    BLOCK_CAMPFIRE_LIT, BLOCK_CHARRED_LOG, BLOCK_CHARRED_PLANKS, BLOCK_COBBLESTONE, BLOCK_DIRT, BLOCK_FARMLAND,
    BLOCK_GRASS, BLOCK_JUG_RAW, BLOCK_MOULD_RAW, BLOCK_PLANKS, BLOCK_STANDING_TORCH, BLOCK_STANDING_TORCH_LIT,
    BLOCK_STANDING_TORCH_OUT, BLOCK_STONE, BLOCK_VESSEL_RAW, CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
};
use primitive_shared::worldgen::WorldGen;

const SIZE: (u32, u32) = (1280, 720);

/// The top of the ground: things stand in y = 3.
const GROUND: usize = 3;

/// A pit's pottery, by where it is in the scene.
const POTTERY: [BlockId; 4] = [BLOCK_BRICK_RAW, BLOCK_MOULD_RAW, BLOCK_JUG_RAW, BLOCK_VESSEL_RAW];

fn scene(textures: &TextureManager) -> Vec<(ChunkPos, MeshBuffers)> {
    let mut chunks = ChunkManager::new(8);
    let centre = ChunkPos::new(0, 0);
    for cz in -1..=1 {
        for cx in -1..=1 {
            let pos = ChunkPos::new(cx, cz);
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
                    blocks[Chunk::index(x, 1, z)] = BLOCK_DIRT;
                    blocks[Chunk::index(x, 2, z)] = BLOCK_GRASS;
                }
            }
            if pos == centre {
                let mut put = |x: usize, y: usize, z: usize, block: BlockId| blocks[Chunk::index(x, y, z)] = block;
                // The report: planks laid on a campfire.
                put(1, GROUND, 8, BLOCK_CAMPFIRE_LIT);
                put(1, GROUND + 1, 8, BLOCK_PLANKS);
                // Alight, and what is left.
                put(3, GROUND, 8, BLOCK_BURNING_PLANKS);
                put(4, GROUND, 8, oriented(BLOCK_BURNING_LOG, Axis::X));
                put(3, GROUND, 10, BLOCK_CHARRED_PLANKS);
                put(4, GROUND, 10, oriented(BLOCK_CHARRED_LOG, Axis::X));
                // Standing torches.
                put(6, GROUND, 8, BLOCK_STANDING_TORCH);
                put(6, GROUND + 1, 8, BLOCK_STANDING_TORCH_LIT);
                put(7, GROUND, 10, BLOCK_STANDING_TORCH);
                put(7, GROUND + 1, 10, BLOCK_STANDING_TORCH_OUT);
                // Two pits: pottery, and pottery under an armful of fibre.
                for x in [9usize, 11] {
                    put(x, 2, 8, BLOCK_AIR);
                    put(x, 1, 8, BLOCK_STONE);
                }
                put(9, 2, 8, Stage::Pottery { pieces: 4, fired: false }.block());
                put(11, 2, 8, Stage::Fibre(1).block());
                // Soot: a row of cobble at stages nought to three.
                for (stage, x) in [12usize, 13, 14, 15].into_iter().enumerate() {
                    put(x, GROUND, 11, primitive_shared::wildfire::with_soot(BLOCK_COBBLESTONE, stage as u8));
                }
                // A furrow with ash, and one without.
                put(13, 2, 6, primitive_shared::wildfire::dressed(BLOCK_FARMLAND).unwrap());
                put(14, 2, 6, BLOCK_FARMLAND);
            }
            chunks.insert(Chunk { pos, blocks });
        }
    }
    for x in [9, 11] {
        chunks.note_pit_pottery((x, 2, 8), POTTERY.to_vec());
    }
    let mut light = LightMap::new();
    for cz in -1..=1 {
        for cx in -1..=1 {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }
    let generator = WorldGen::new(0);
    let layers = textures.face_layers();
    let mut meshes = Vec::new();
    for cz in -1..=1 {
        for cx in -1..=1 {
            let pos = ChunkPos::new(cx, cz);
            let mut cache = Box::<Neighbourhood>::default();
            cache.fill(pos, &chunks, &light);
            cache.set_pottery(chunks.pit_pottery_in(pos));
            let mut out = MeshBuffers::default();
            build_mesh(pos, &cache, &layers, &generator, &mut out);
            meshes.push((pos, out));
        }
    }
    meshes
}

/// A meadow of three by three chunks that the server's own wildfire can
/// burn: grass over dirt over stone, and whatever a test plants on it.
///
/// The fire is `primitive_server::logic::wildfire` -- the code the server
/// runs, stepped twenty times a second -- so a picture of this world is a
/// picture of what the rules leave, not of what somebody thought they
/// would.
#[derive(Default)]
pub(super) struct Meadow {
    blocks: std::cell::RefCell<std::collections::HashMap<(i32, i32, i32), BlockId>>,
}

impl Meadow {
    fn ground(y: i32) -> BlockId {
        match y {
            0 => BLOCK_STONE,
            1 => BLOCK_DIRT,
            2 => BLOCK_GRASS,
            _ => BLOCK_AIR,
        }
    }

    pub(super) fn get(&self, x: i32, y: i32, z: i32) -> BlockId {
        self.blocks.borrow().get(&(x, y, z)).copied().unwrap_or_else(|| Self::ground(y))
    }

    /// Every grown tree the generator plants, in the bark its leaves say,
    /// with its foot on the meadow at `(x, z)`.
    pub(super) fn plant(&self, x: i32, z: i32, variant: u32, leaves: BlockId) {
        let cells = primitive_shared::worldgen::tree_stage_cells(3, variant, leaves, |_, _| 0).expect("a grown tree");
        for ((dx, dy, dz), id) in cells {
            self.blocks.borrow_mut().insert((x + dx, 2 + dy, z + dz), id);
        }
    }

    fn chunks(&self) -> ChunkManager {
        let mut chunks = ChunkManager::new(8);
        for cz in -1..=1 {
            for cx in -1..=1 {
                let pos = ChunkPos::new(cx, cz);
                let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        for y in 0..48 {
                            let (gx, gz) = (cx * CHUNK_SIZE_X as i32 + x as i32, cz * CHUNK_SIZE_Z as i32 + z as i32);
                            blocks[Chunk::index(x, y, z)] = self.get(gx, y as i32, gz);
                        }
                    }
                }
                chunks.insert(Chunk { pos, blocks });
            }
        }
        chunks
    }

    pub(super) fn meshes(&self, textures: &TextureManager) -> Vec<(ChunkPos, MeshBuffers)> {
        let chunks = self.chunks();
        let mut light = LightMap::new();
        for cz in -1..=1 {
            for cx in -1..=1 {
                light.load_chunk(&chunks, ChunkPos::new(cx, cz));
            }
        }
        let generator = WorldGen::new(0);
        let layers = textures.face_layers();
        let mut meshes = Vec::new();
        for cz in -1..=1 {
            for cx in -1..=1 {
                let pos = ChunkPos::new(cx, cz);
                let mut cache = Box::<Neighbourhood>::default();
                cache.fill(pos, &chunks, &light);
                let mut out = MeshBuffers::default();
                build_mesh(pos, &cache, &layers, &generator, &mut out);
                meshes.push((pos, out));
            }
        }
        meshes
    }

    /// What is standing, by name: the numbers the picture is checked by.
    pub(super) fn census(&self) -> std::collections::BTreeMap<&'static str, usize> {
        let mut counts = std::collections::BTreeMap::new();
        for (&(_, y, _), &id) in self.blocks.borrow().iter() {
            if y > 2 && id != BLOCK_AIR {
                *counts.entry(primitive_shared::types::block_name(id)).or_default() += 1;
            }
        }
        counts
    }
}

impl primitive_server::logic::falling::BlockWorld for Meadow {
    fn block(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
        (-16..32).contains(&gx).then_some(())?;
        (-16..32).contains(&gz).then_some(())?;
        (0..48).contains(&gy).then(|| self.get(gx, gy, gz))
    }
    fn set(&self, gx: i32, gy: i32, gz: i32, block: BlockId) {
        self.blocks.borrow_mut().insert((gx, gy, gz), block);
    }
}

/// **A wood on fire, from the first flame to the last**: four grown trees
/// of two barks on a summer meadow, a tuft lit at the foot of the first,
/// and the server's wildfire run over them for twelve minutes. A picture
/// at the start, at two minutes, at five and at twelve, from the same seat,
/// and the census of what stands at each.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Documents/primitive-fire/wildfire \
///     cargo test -p primitive_client --lib a_wood_on_fire_from_start_to_finish -- --ignored --nocapture
/// ```
///
/// Written for the report "после пожара листва остаётся висеть в воздухе,
/// стволы не горят и не падают".
#[test]
#[ignore = "a tool: needs a GPU; burns four trees with the server's wildfire and photographs them"]
fn a_wood_on_fire_from_start_to_finish() {
    use primitive_server::logic::wildfire::Wildfire;
    use primitive_shared::types::{BLOCK_BIRCH_LEAVES, BLOCK_LEAVES};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let mut settings = ClientSettings::default();
    settings.sanitize();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let shader = include_str!("shader.wgsl").replace("\r\n", "\n");

    let meadow = Meadow::default();
    meadow.plant(0, 8, 7, BLOCK_LEAVES);
    meadow.plant(9, 6, 12, BLOCK_BIRCH_LEAVES);
    meadow.plant(17, 9, 3, BLOCK_LEAVES);
    meadow.plant(25, 7, 21, BLOCK_BIRCH_LEAVES);
    let shoot = |name: &str| {
        let meshes = meadow.meshes(&textures);
        let sky = Sky::new(0.42, 900.0);
        let mut camera = Camera::new(glam::DVec3::new(12.5, 9.0, 30.5), SIZE.0 as f32 / SIZE.1 as f32);
        camera.yaw = (-90.0f32).to_radians();
        camera.pitch = (-8.0f32).to_radians();
        camera.fov_y_radians = 90f32.to_radians();
        let picture = super::offscreen_repro::draw_scene(
            device, queue, &textures, &settings, &camera, &sky, &meshes, SIZE, &shader, None, None, false, settings.msaa,
        );
        picture.save(format!("{out}/{name}.png")).expect("write png");
        println!("{name}: {:?}", meadow.census());
    };
    shoot("wood_0_before");
    let mut wildfire = Wildfire::new();
    wildfire.set_calendar(primitive_shared::season::MIDSUMMER_WORLD_TIME);
    let lit = (2, 3, 8);
    meadow.set_lit(lit);
    wildfire.on_block_changed(lit.0, lit.1, lit.2);
    let players = [(12.0f32, 3.0f32, 20.0f32)];
    // What `step_wildfire` on the server does with a step, without the
    // server: every change told to the wildfire, and every piece that burnt
    // through felled (`felling::fell`, the plan written into the meadow as
    // `fell_tree` writes it) with the leaves it left taken down.
    let mut run = |seconds: f32| {
        for _ in 0..(seconds * 20.0) as usize {
            let stepped = wildfire.step(&meadow, &[], &players, 0.05, 256);
            let mut changed: Vec<(i32, i32, i32)> =
                stepped.changes.iter().map(|c| (c.global_x, c.global_y, c.global_z)).collect();
            for at in stepped.burnt_through {
                let look = |x, y, z| primitive_server::logic::falling::BlockWorld::block(&meadow, x, y, z);
                let plan = primitive_server::logic::felling::fell(at, look, None);
                if plan.is_empty() {
                    continue;
                }
                for cell in plan.cleared {
                    meadow.put(cell, BLOCK_AIR);
                    changed.push(cell);
                }
                for (cell, block) in plan.laid {
                    meadow.put(cell, block);
                    changed.push(cell);
                }
                for change in primitive_server::logic::wildfire::drop_unsupported_leaves(&meadow, at) {
                    changed.push((change.global_x, change.global_y, change.global_z));
                }
            }
            for (x, y, z) in changed {
                wildfire.on_block_changed(x, y, z);
            }
        }
    };
    run(120.0);
    shoot("wood_1_two_minutes");
    run(180.0);
    shoot("wood_2_five_minutes");
    run(420.0);
    shoot("wood_3_twelve_minutes");
    println!("pictures in {out}");
}

impl Meadow {
    /// A tuft alight at `at`: what a spark or a bolt starts.
    fn set_lit(&self, at: (i32, i32, i32)) {
        self.put(at, primitive_shared::types::BLOCK_BURNING_GRASS);
    }

    pub(super) fn put(&self, at: (i32, i32, i32), block: BlockId) {
        self.blocks.borrow_mut().insert(at, block);
    }
}

/// The fires a camp can hold, side by side on a meadow at night, from where
/// a player sitting at one looks at them: down, a couple of blocks off, at
/// the field of view the player who reported them plays at (90).
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Documents/primitive-fire/camp \
///     cargo test -p primitive_client --lib the_fires_of_a_camp_side_by_side -- --ignored --nocapture
/// ```
///
/// Left to right: what `camp_row` lays out. The same seats before and after
/// a change, so a picture of each is a before-and-after.
#[test]
#[ignore = "a tool: needs a GPU; photographs every state of a campfire and every flame"]
fn the_fires_of_a_camp_side_by_side() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let mut settings = ClientSettings::default();
    settings.sanitize();
    settings.fov_degrees = 90.0;
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let shader = include_str!("shader.wgsl").replace("\r\n", "\n");
    let meadow = Meadow::default();
    for (x, block) in camp_row() {
        meadow.put((x, 3, 8), block);
    }
    let meshes = meadow.meshes(&textures);
    let seats: [(&str, glam::DVec3, f32, f32); 4] = [
        ("row", glam::DVec3::new(8.5, 5.6, 12.5), -90.0, -32.0),
        ("near_left", glam::DVec3::new(3.0, 4.9, 10.2), -90.0, -42.0),
        ("near_right", glam::DVec3::new(11.0, 4.9, 10.2), -90.0, -42.0),
        ("above", glam::DVec3::new(5.0, 5.2, 9.2), -90.0, -68.0),
    ];
    for (hour_name, hour) in [("night", 0.0f32), ("noon", 0.5)] {
        let sky = Sky::new(hour, 900.0);
        for (seat, position, yaw, pitch) in seats {
            let mut camera = Camera::new(position, SIZE.0 as f32 / SIZE.1 as f32);
            camera.yaw = yaw.to_radians();
            camera.pitch = pitch.to_radians();
            camera.fov_y_radians = settings.fov_degrees.to_radians();
            let picture = super::offscreen_repro::draw_scene(
                device, queue, &textures, &settings, &camera, &sky, &meshes, SIZE, &shader, None, None, false,
                settings.msaa,
            );
            picture.save(format!("{out}/{seat}_{hour_name}.png")).expect("write png");
        }
    }
    println!("pictures in {out}");
}

/// Where each fire of `the_fires_of_a_camp_side_by_side` stands, by x, on
/// the meadow's row z = 8.
///
/// 1 a fire laid in a ring of granite, 3 struck in basalt (kindling), 5
/// burning steady in common stone, 7 roaring in sandstone, 9 smouldering
/// green wood in chalk, 11 burnt out in marble; then a tuft, a crown and a
/// trunk alight, each at its own size.
fn camp_row() -> Vec<(i32, BlockId)> {
    use primitive_shared::campfire::{in_rock, with_flame, Flame, BURNT};
    use primitive_shared::types::{BLOCK_BURNING_GRASS, BLOCK_BURNING_LEAVES, BLOCK_CAMPFIRE};
    let rock = |stone: BlockId| primitive_shared::ground::ROCKS.iter().position(|r| r.stone == stone).unwrap();
    use primitive_shared::types::{BLOCK_BASALT, BLOCK_CHALK, BLOCK_GRANITE, BLOCK_MARBLE, BLOCK_SANDSTONE};
    let lit = |stone: BlockId, flame: Flame| with_flame(in_rock(BLOCK_CAMPFIRE_LIT, rock(stone)), flame);
    vec![
        (1, in_rock(BLOCK_CAMPFIRE, rock(BLOCK_GRANITE))),
        (3, lit(BLOCK_BASALT, Flame::Kindling)),
        (5, lit(BLOCK_STONE, Flame::Steady)),
        (7, lit(BLOCK_SANDSTONE, Flame::Roaring)),
        (9, lit(BLOCK_CHALK, Flame::Smouldering)),
        (11, in_rock(BLOCK_CAMPFIRE, rock(BLOCK_MARBLE)) | BURNT),
        (13, BLOCK_BURNING_GRASS),
        (14, BLOCK_BURNING_LEAVES),
        (15, oriented(BLOCK_BURNING_LOG, Axis::Y)),
    ]
}

#[test]
#[ignore = "a tool: needs a GPU; photographs fire, char, torches, pits and soot"]
fn what_fire_leaves_in_the_world() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let mut settings = ClientSettings::default();
    settings.sanitize();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let meshes = scene(&textures);
    let shader = include_str!("shader.wgsl").replace("\r\n", "\n");

    let seats: [(&str, Vec3, f32, f32); 3] = [
        ("camp", Vec3::new(8.0, GROUND as f32 + 2.2, 16.5), -90.0, -18.0),
        ("pits", Vec3::new(10.0, GROUND as f32 + 1.2, 9.6), -90.0, -75.0),
        ("soot", Vec3::new(14.0, GROUND as f32 + 1.2, 15.5), -90.0, -10.0),
    ];
    for (hour_name, hour) in [("noon", 0.5f32), ("night", 0.0)] {
        let sky = Sky::new(hour, 900.0);
        for (seat, position, yaw, pitch) in seats {
            let mut camera = Camera::new(position.as_dvec3(), SIZE.0 as f32 / SIZE.1 as f32);
            camera.yaw = yaw.to_radians();
            camera.pitch = pitch.to_radians();
            camera.fov_y_radians = settings.fov_degrees.to_radians();
            let picture = super::offscreen_repro::draw_scene(
                device, queue, &textures, &settings, &camera, &sky, &meshes, SIZE, &shader, None, None, false,
                settings.msaa,
            );
            picture.save(format!("{out}/{seat}_{hour_name}.png")).expect("write png");
        }
    }
    println!("pictures in {out}");
}

/// **A scene laid into a copy of a world, for the game itself to
/// photograph** -- the heat haze and what is drawn after it are the real
/// frame's (`Renderer::render`), which no offscreen tool here draws, so
/// the only true picture of them is the game's own `PRIMITIVE_SHOT`.
///
/// ```text
/// PRIMITIVE_STAGE_WORLD=<a copy of the test world's folder> \
///     cargo test -p primitive_client --lib stage_the_fires_in_a_copy_of_a_world -- --ignored --nocapture
/// ```
///
/// Starts the real server on the folder, lights the plaza's hearth (8, 69,
/// 11) under its plank roof, and lights a second hearth at (14, 69, 4)
/// behind a wall of cobble three high at z = 6 -- then saves and stops.
/// **Never point it at a player's own save**: it writes into the folder.
#[test]
#[ignore = "a tool: writes a scene into the world folder PRIMITIVE_STAGE_WORLD names"]
fn stage_the_fires_in_a_copy_of_a_world() {
    use primitive_shared::types::BLOCK_COBBLESTONE;
    let Ok(dir) = std::env::var("PRIMITIVE_STAGE_WORLD") else {
        println!("PRIMITIVE_STAGE_WORLD is not set; nothing staged");
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let root = dir.parent().expect("a saves folder").to_path_buf();
    let worlds = crate::logic::worlds::Worlds::load(root);
    let world = worlds
        .list()
        .iter()
        .find(|world| world.directory.file_name() == dir.file_name())
        .expect("no world in that folder")
        .clone();
    let settings = ClientSettings::default().singleplayer_server(&world);
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let server = runtime
        .block_on(primitive_server::start(settings, primitive_server::RunOptions::embedded()))
        .expect("start");
    server.place_block(8, 69, 11, BLOCK_CAMPFIRE_LIT);
    for x in 12..=16 {
        for y in 69..=71 {
            server.place_block(x, y, 6, BLOCK_COBBLESTONE);
        }
    }
    server.place_block(14, 69, 4, BLOCK_CAMPFIRE_LIT);
    std::thread::sleep(std::time::Duration::from_secs(3));
    for line in server.console_command("/save") {
        println!("{line}");
    }
    println!("plaza: {:?}, behind the wall: {:?}", server.block_at(8, 69, 11), server.block_at(14, 69, 4));
    server.request_shutdown();
    std::thread::sleep(std::time::Duration::from_secs(1));
}
