//! **The meadow, the forest floors, the water's edge and the steppe at eye
//! level, and every plant up close**, photographed through the real terrain
//! shader -- one tool for the before and the after of the plant shapes, the
//! tall grass, the five new plants and the forest floor.
//!
//! ```text
//! GPU_REPRO_DIR=C:/absolute/dir PLANTS_REPRO_TAG=before DRAW_SCENE_PASS_TIMING=40 \
//!     cargo test --release -p primitive_client --lib \
//!     what_the_plants_look_like -- --ignored --nocapture
//! ```
//!
//! **Before and after are two binaries here, on purpose**, which is the
//! comparison `flora_repro` argues against -- and the reason it is right this
//! time is that what changed *is* the binary: the shapes are drawn by the
//! mesher and what grows where is the generator, and neither can be taken
//! back by hand out of one process the way a plant can be cut out of a chunk.
//! So the file names carry `PLANTS_REPRO_TAG` and the lines it prints carry
//! the numbers the two runs are compared on: the triangles a scene sends and
//! the share of open turf a player can see bare.
//!
//! The plants up close are asked for **by name** (`block_name`), so the
//! same file builds against a world that has not got them yet and draws an
//! empty place where they will stand.
//!
//! With `DRAW_SCENE_PASS_TIMING=<repeats>` set, every scene also prints what
//! its opaque and cut-out passes cost (`offscreen_repro::draw_scene`).
//!
//! **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the crate's
//! own directory, and a relative one lands there.

use super::*;
use crate::engine::meadow::Density;
use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
use crate::engine::sky::Sky;
use crate::logic::chunk_manager::ChunkManager;
use crate::settings::ClientSettings;
use glam::Vec3;
use primitive_shared::lighting::LightMap;
use primitive_shared::season::Season;
use primitive_shared::types::{
    block_kind, block_name, is_branch, is_canopy, is_cross, is_flat, is_leafy, is_liquid, is_palm_crown, BlockId,
    Chunk, BLOCK_AIR, BLOCK_DIRT, BLOCK_GRASS, BLOCK_STONE, BLOCK_WATER, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z,
    CHUNK_VOLUME,
};
use primitive_shared::worldgen::{Biome, Preset, Scale, WorldGen, Zone};

const SIZE: (u32, u32) = (1280, 720);
/// Chunks either side of the middle one.
const HALF: i32 = 3;

fn settings() -> ClientSettings {
    let mut settings = ClientSettings { fov_degrees: 75.0, anisotropy: 16, ..ClientSettings::default() };
    settings.grass_reach = crate::engine::meadow::Reach::default();
    settings.sanitize();
    settings
}

/// The middle of the largest, flattest patch of this biome near the world's
/// zero (`flora_repro::find`'s rule).
fn find(generator: &WorldGen, wanted: Biome) -> Option<(i32, i32)> {
    let mut best: Option<((usize, i32), (i32, i32))> = None;
    for gz in (-3000..3000).step_by(128) {
        for gx in (-3000..3000).step_by(128) {
            if generator.biome_at(gx, gz) != wanted {
                continue;
            }
            let (mut count, mut low, mut high) = (0usize, i32::MAX, i32::MIN);
            for dz in (-48..=48).step_by(12) {
                for dx in (-48..=48).step_by(12) {
                    count += usize::from(generator.biome_at(gx + dx, gz + dz) == wanted);
                    let h = generator.height_at(gx + dx, gz + dz);
                    (low, high) = (low.min(h), high.max(h));
                }
            }
            let key = (count, -(high - low));
            if best.is_none_or(|(held, _)| key > held) {
                best = Some((key, (gx, gz)));
            }
        }
    }
    best.map(|(_, at)| at)
}

fn generate(generator: &WorldGen, at: (i32, i32)) -> Vec<Chunk> {
    let (cx, cz) = (at.0.div_euclid(CHUNK_SIZE_X as i32), at.1.div_euclid(CHUNK_SIZE_Z as i32));
    (-HALF..=HALF)
        .flat_map(|dz| (-HALF..=HALF).map(move |dx| ChunkPos::new(cx + dx, cz + dz)))
        .map(|pos| generator.generate_chunk(pos))
        .collect()
}

fn manager(chunks: &[Chunk]) -> ChunkManager {
    let mut manager = ChunkManager::new(128);
    for chunk in chunks {
        manager.insert(Chunk { pos: chunk.pos, blocks: chunk.blocks.clone() });
    }
    manager
}

fn meshes(textures: &TextureManager, generator: &WorldGen, chunks: &[Chunk], season: Season) -> Vec<(ChunkPos, MeshBuffers)> {
    let positions: Vec<ChunkPos> = chunks.iter().map(|chunk| chunk.pos).collect();
    let blocks = manager(chunks);
    let mut light = LightMap::new();
    for &pos in &positions {
        light.load_chunk(&blocks, pos);
    }
    let layers = textures.face_layers();
    positions
        .iter()
        .map(|&pos| {
            let mut cache = Box::<Neighbourhood>::default();
            cache.fill(pos, &blocks, &light);
            cache.grow_blades(Density::default());
            cache.in_season(season);
            let mut out = MeshBuffers::default();
            build_mesh(pos, &cache, &layers, generator, &mut out);
            (pos, out)
        })
        .collect()
}

fn ground(blocks: &[BlockId], x: usize, z: usize) -> Option<usize> {
    (1..CHUNK_SIZE_Y).rev().find(|&y| {
        let b = blocks[Chunk::index(x, y, z)];
        b != BLOCK_AIR && !is_cross(b) && !is_flat(b) && !is_leafy(b) && !is_branch(b) && !is_liquid(b)
    })
}

/// A column of the patch to stand in, shaded or open as asked, with a
/// clear look north along the floor; with `water`, one with water in that
/// look -- the edge of a river or a pool.
fn stand(chunks: &[Chunk], shaded: bool, water: bool) -> Option<Vec3> {
    let clear = |b: BlockId| b == BLOCK_AIR || is_cross(b) || is_flat(b);
    let side = 2 * HALF + 1;
    let origin = chunks[0].pos;
    // The whole patch as one map of columns, the middle chunk's first: the
    // look north may cross a chunk's edge, and a river bank is not always in
    // the middle chunk.
    let at = |gx: i32, y: usize, gz: i32| -> BlockId {
        let (cx, cz) = (gx.div_euclid(16) - origin.x, gz.div_euclid(16) - origin.z);
        if !(0..side).contains(&cx) || !(0..side).contains(&cz) {
            return BLOCK_AIR;
        }
        chunks[(cz * side + cx) as usize].blocks[Chunk::index(gx.rem_euclid(16) as usize, y, gz.rem_euclid(16) as usize)]
    };
    let column_ground = |gx: i32, gz: i32| -> Option<usize> {
        (1..CHUNK_SIZE_Y).rev().find(|&y| {
            let b = at(gx, y, gz);
            b != BLOCK_AIR && !is_cross(b) && !is_flat(b) && !is_leafy(b) && !is_branch(b) && !is_liquid(b)
        })
    };
    let middle = chunks[chunks.len() / 2].pos;
    let (mx, mz) = (middle.x * 16 + 8, middle.z * 16 + 8);
    let mut spots: Vec<(i32, i32)> = (-40..=40).flat_map(|dz| (-40..=40).map(move |dx| (mx + dx, mz + dz))).collect();
    spots.sort_by_key(|&(x, z)| (x - mx).abs() + (z - mz).abs());
    spots.into_iter().find_map(|(x, z)| {
        let g = column_ground(x, z)?;
        if g + 4 >= CHUNK_SIZE_Y {
            return None;
        }
        let shade = (g + 2..(g + 29).min(CHUNK_SIZE_Y)).any(|y| {
            let b = at(x, y, z);
            is_canopy(b) && !is_palm_crown(b)
        });
        if shade != shaded || !(1..=2).all(|dy| clear(at(x, g + dy, z))) {
            return None;
        }
        // A clear look north at eye height: the first five cells and the
        // cells either side of the first two, so the camera is not pressed
        // against a trunk.
        if !(1..=5).all(|k| clear(at(x, g + 2, z - k)) && clear(at(x, g + 3, z - k))) {
            return None;
        }
        if !(1..=2).all(|k| clear(at(x - 1, g + 2, z - k)) && clear(at(x + 1, g + 2, z - k))) {
            return None;
        }
        let run = (1..=12).filter(|&k| clear(at(x, g + 2, z - k))).count();
        let wet = (2..=9).any(|k| (g.saturating_sub(2)..=g + 1).any(|y| at(x, y, z - k) == BLOCK_WATER));
        (run >= 10 && wet == water).then(|| Vec3::new(x as f32 + 0.5, g as f32 + 2.62, z as f32 + 0.5))
    })
}

/// **Where the first "before" run stood**: the middle chunk only, a clear run
/// north at eye height and nothing more asked. Kept so the "after" can be
/// photographed from exactly where the "before" binary photographed --
/// `PLANTS_REPRO_FIRST_EYES=1` -- since that binary cannot be asked again.
fn first_stand(chunks: &[Chunk], shaded: bool, water: bool) -> Option<Vec3> {
    let middle = &chunks[chunks.len() / 2];
    let clear = |b: BlockId| b == BLOCK_AIR || is_cross(b) || is_flat(b);
    let shaded_in = |blocks: &[BlockId], x: usize, g: usize, z: usize| {
        (g + 2..(g + 29).min(CHUNK_SIZE_Y)).any(|y| {
            let b = blocks[Chunk::index(x, y, z)];
            is_canopy(b) && !is_palm_crown(b)
        })
    };
    let mut spots: Vec<(usize, usize)> =
        (1..CHUNK_SIZE_Z - 1).flat_map(|z| (1..CHUNK_SIZE_X - 1).map(move |x| (x, z))).collect();
    spots.sort_by_key(|&(x, z)| (x as i32 - 8).abs() + (z as i32 - 12).abs());
    spots.into_iter().find_map(|(x, z)| {
        let blocks = &middle.blocks;
        let g = ground(blocks, x, z)?;
        if g + 3 >= CHUNK_SIZE_Y || shaded_in(blocks, x, g, z) != shaded {
            return None;
        }
        if !(1..=2).all(|dy| clear(blocks[Chunk::index(x, g + dy, z)])) {
            return None;
        }
        let run = (1..=10.min(z)).filter(|&k| clear(blocks[Chunk::index(x, g + 2, z - k)])).count();
        let wet = (1..=8.min(z)).any(|k| (g.saturating_sub(2)..=g + 1).any(|y| blocks[Chunk::index(x, y, z - k)] == BLOCK_WATER));
        (run >= 8 && wet == water)
            .then(|| Vec3::new((middle.pos.x * 16) as f32 + x as f32 + 0.5, g as f32 + 2.62, (middle.pos.z * 16) as f32 + z as f32 + 0.5))
    })
}

/// Of the turf a player could see the top of -- open ground with air or a
/// plant over it -- the share with nothing standing on it, in the middle
/// five chunks by five. What "the ground can't be seen" is measured by.
fn bare_share(chunks: &[Chunk]) -> (f64, usize) {
    let (mut bare, mut open) = (0usize, 0usize);
    let side = 2 * HALF + 1;
    for (i, chunk) in chunks.iter().enumerate() {
        let (cx, cz) = (i as i32 % side, i as i32 / side);
        if (cx - HALF).abs() > 2 || (cz - HALF).abs() > 2 {
            continue;
        }
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                let Some(g) = ground(&chunk.blocks, x, z) else { continue };
                if g + 1 >= CHUNK_SIZE_Y || block_kind(chunk.blocks[Chunk::index(x, g, z)]) != BLOCK_GRASS {
                    continue;
                }
                let over = chunk.blocks[Chunk::index(x, g + 1, z)];
                if over == BLOCK_AIR {
                    bare += 1;
                    open += 1;
                } else if is_cross(over) || is_flat(over) {
                    open += 1;
                }
            }
        }
    }
    (if open == 0 { 0.0 } else { bare as f64 / open as f64 }, open)
}

fn triangles(meshes: &[(ChunkPos, MeshBuffers)]) -> (usize, usize) {
    meshes.iter().fold((0, 0), |(solid, rest), (_, m)| {
        let total = m.indices.len() / 3;
        let cut = (m.sprite_end as usize).saturating_sub(m.solid_index_count as usize) / 3;
        (solid + total - cut, rest + cut)
    })
}

/// A block by its name, or `None` in a build that does not have it yet.
fn named(name: &str) -> Option<BlockId> {
    (1..1024u16).find(|&id| block_name(id) == name)
}

/// Every plant asked for, on a lawn, in rows: the ground, then the plant,
/// and the top half where the plant is two tall.
fn lawn(rows: &[&[&str]]) -> Vec<Chunk> {
    const GROUND: usize = 3;
    let mut chunks = Vec::new();
    for cz in -1..=1 {
        for cx in -1..=1 {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
                    blocks[Chunk::index(x, 1, z)] = BLOCK_DIRT;
                    blocks[Chunk::index(x, 2, z)] = BLOCK_GRASS;
                }
            }
            if (cx, cz) == (0, 0) {
                for (r, row) in rows.iter().enumerate() {
                    let z = 4 + 3 * r;
                    for (i, name) in row.iter().enumerate() {
                        let x = 1 + 2 * i;
                        let Some(plant) = named(name) else {
                            println!("no {name} in this build");
                            continue;
                        };
                        place(&mut blocks, x, GROUND, z, plant);
                    }
                }
            }
            chunks.push(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
    }
    chunks
}

/// A plant into a lawn, as the world would hold it: two cells of a tall one,
/// a pot under one that goes in a pot's place, a trunk and leaves for one
/// that climbs.
fn place(blocks: &mut [BlockId], x: usize, y: usize, z: usize, plant: BlockId) {
    if block_name(plant) == "planter" {
        blocks[Chunk::index(x, y, z)] = plant;
        if let Some(flower) = named("poppy") {
            blocks[Chunk::index(x, y + 1, z)] = flower;
        }
        return;
    }
    // A bine hangs from a leaf: three cells of it under one, off the ground.
    if block_name(plant) == "hop" {
        blocks[Chunk::index(x, y + 4, z)] = primitive_shared::types::BLOCK_LEAVES;
        for dy in 1..4 {
            blocks[Chunk::index(x, y + dy, z)] = plant;
        }
        return;
    }
    if let Some((above, top)) = primitive_shared::types::plant_partner((0, 0, 0), plant) {
        blocks[Chunk::index(x, y, z)] = plant;
        blocks[Chunk::index(x, y + above.1 as usize, z)] = top;
        return;
    }
    blocks[Chunk::index(x, y, z)] = plant;
}

#[test]
#[ignore = "a tool: needs a GPU; photographs the meadow, the forest floors, the water's edge, the steppe and the plants"]
fn what_the_plants_look_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("PLANTS_REPRO_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let settings = settings();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let shader = include_str!("shader.wgsl").replace("\r\n", "\n");
    let draw = |meshes: &[(ChunkPos, MeshBuffers)], eye: Vec3, yaw: f32, pitch: f32| {
        let mut camera = Camera::new(eye.as_dvec3(), SIZE.0 as f32 / SIZE.1 as f32);
        camera.yaw = yaw.to_radians();
        camera.pitch = pitch.to_radians();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let sky = Sky::new(0.45, 900.0);
        super::offscreen_repro::draw_scene(device, queue, &textures, &settings, &camera, &sky, meshes, SIZE, &shader, None, None, false, settings.msaa)
    };
    let save = |image: &image::RgbaImage, name: &str| {
        image.save(format!("{out}/{name}_{tag}.png")).expect("write png");
        println!("wrote {name}_{tag}.png");
    };
    let temperate = WorldGen::with_scale(1337, Preset::Normal, Zone::Temperate, Scale::Planet);
    let dry = WorldGen::with_scale(1337, Preset::Normal, Zone::DryBelt, Scale::Planet);

    // **One frame thrown away first**: the first scene drawn paid for the
    // pipelines and the atlas's first touch, and its pass timing came out ten
    // times the rest.
    let warm = meshes(&textures, &temperate, &lawn(&[&["fern"]]), Season::Summer);
    let _ = draw(&warm, Vec3::new(8.0, 5.0, 12.0), -90.0, -20.0);

    let north = WorldGen::with_scale(1337, Preset::Normal, Zone::North, Scale::Planet);
    let scenes: [(&str, &[&WorldGen], Biome, bool, bool); 10] = [
        ("meadow", &[&temperate], Biome::Plains, false, false),
        ("forest_broadleaf", &[&temperate], Biome::Forest, true, false),
        ("forest_birch", &[&temperate], Biome::BirchForest, true, false),
        ("forest_conifer", &[&north, &temperate], Biome::Taiga, true, false),
        ("water_edge", &[&temperate], Biome::Plains, false, true),
        ("swamp_edge", &[&temperate], Biome::Swamp, false, true),
        ("steppe", &[&dry, &temperate], Biome::Steppe, false, false),
        ("desert", &[&dry], Biome::Desert, false, false),
        ("bog", &[&north], Biome::Bog, false, false),
        ("tundra", &[&north], Biome::Tundra, false, false),
    ];
    // The first run's scenes and cameras, for an "after" taken where the
    // first "before" was (`first_stand`).
    let first = std::env::var("PLANTS_REPRO_FIRST_EYES").is_ok();
    let first_scenes: [(&str, &[&WorldGen], Biome, bool, bool); 8] = [
        ("meadow", &[&temperate], Biome::Plains, false, false),
        ("forest_broadleaf", &[&temperate], Biome::Forest, true, false),
        ("forest_birch", &[&temperate], Biome::BirchForest, true, false),
        ("forest_conifer", &[&temperate], Biome::Taiga, true, false),
        ("water_edge", &[&temperate], Biome::River, false, true),
        ("swamp_edge", &[&temperate], Biome::Swamp, false, true),
        ("steppe", &[&dry], Biome::Steppe, false, false),
        ("desert", &[&dry], Biome::Desert, false, false),
    ];
    let scenes: &[(&str, &[&WorldGen], Biome, bool, bool)] = if first { &first_scenes } else { &scenes };
    for &(name, generators, biome, shaded, water) in scenes {
        let Some((generator, at)) = generators.iter().find_map(|g| find(g, biome).map(|at| (*g, at))) else {
            println!("{name}: no {} near the world's zero", biome.name());
            continue;
        };
        let chunks = generate(generator, at);
        let stand = if first { first_stand } else { stand };
        let Some(eye) = stand(&chunks, shaded, water).or_else(|| stand(&chunks, !shaded, water)) else {
            println!("{name} at {at:?}: nowhere to stand");
            continue;
        };
        let meshed = meshes(&textures, generator, &chunks, Season::Summer);
        let (solid, cut) = triangles(&meshed);
        let (bare, open) = bare_share(&chunks);
        println!(
            "[{tag}] {name} at {at:?}, eye {eye:?}: {solid} opaque + {cut} cut-out triangles; {:.1}% of {open} open turf bare",
            bare * 100.0
        );
        save(&draw(&meshed, eye, -90.0, -10.0), name);
    }

    // Every plant up close: the old shapes and the new ones side by side.
    let rows: [&[&str]; 3] = [
        &["tall_grass", "high_grass", "fern", "bracken", "cattail", "fireweed", "yarrow", "thistle"],
        &["heather", "bilberry", "berry_bush", "rosehip_bush", "wormwood", "camelthorn", "planter", "forest_moss"],
        &["horsetail", "bluebell", "poppy", "cornflower", "cloudberry", "hop", "nettle", "flower"],
    ];
    // ...and the first run's rows, in the first run's places.
    let first_rows: [&[&str]; 3] = [
        &["tall_grass", "high_grass", "fern", "bracken", "cattail", "fireweed", "yarrow", "thistle"],
        &["heather", "bilberry", "berry_bush", "rosehip_bush", "wormwood", "juniper", "camelthorn", "planter"],
        &["horsetail", "meadowsweet", "bluebell", "poppy", "cloudberry", "hop", "nettle", "flower"],
    ];
    let plants = lawn(if first { &first_rows } else { &rows });
    let meshed = meshes(&textures, &temperate, &plants, Season::Summer);
    let (solid, cut) = triangles(&meshed);
    println!("[{tag}] lawn: {solid} opaque + {cut} cut-out triangles");
    save(&draw(&meshed, Vec3::new(8.0, 5.2, 17.5), -90.0, -18.0), "plants_row");
    save(&draw(&meshed, Vec3::new(5.0, 4.4, 8.6), -90.0, -24.0), "plants_close_a");
    save(&draw(&meshed, Vec3::new(10.0, 4.4, 11.6), -90.0, -24.0), "plants_close_b");
    println!("pictures in {out}");
}

/// **Every shaped plant alone, from four sides**, one sheet a plant: the
/// plant in the middle of a lawn of its own, walked round at two blocks off
/// from a standing player's eye. Written for "модели растений сломаны": a row
/// of thirty plants photographed from one end hides what one of them does
/// from its other three sides.
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir PLANTS_REPRO_TAG=before \
///     cargo test -p primitive_client --lib every_plant_alone_from_four_sides -- --ignored --nocapture
/// ```
///
/// `PLANTS_ALONE=fern,bracken` draws only those.
#[test]
#[ignore = "a tool: needs a GPU; walks round every shaped plant"]
fn every_plant_alone_from_four_sides() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("PLANTS_REPRO_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    // The reporting player's lens and filtering.
    let settings = ClientSettings { fov_degrees: 95.0, anisotropy: 16, ..settings() };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let shader = include_str!("shader.wgsl").replace("\r\n", "\n");
    let generator = WorldGen::with_scale(1337, Preset::Normal, Zone::Temperate, Scale::Planet);
    const VIEW: (u32, u32) = (640, 360);
    let all = [
        "fern", "bracken", "high_grass", "tall_grass", "heather", "bilberry", "berry_bush", "rosehip_bush", "wormwood",
        "camelthorn", "yarrow", "fireweed", "cattail", "horsetail", "bluebell", "poppy", "cornflower", "cloudberry",
        "hop", "forest_moss", "planter", "flower",
    ];
    let wanted = std::env::var("PLANTS_ALONE").ok();
    for name in all {
        if wanted.as_deref().is_some_and(|w| !w.split(',').any(|n| n == name)) {
            continue;
        }
        let Some(plant) = named(name) else {
            println!("no {name} in this build");
            continue;
        };
        let mut chunks = lawn(&[]);
        let middle = chunks.iter_mut().find(|c| c.pos == ChunkPos::new(0, 0)).expect("middle chunk");
        // **A mound of turf two steps high**, the plant on its top: the cut
        // sides wear the turf's lip and its hanging strands
        // (`mesh::TurfLip`), which a flat lawn never shows.
        for z in 5..12 {
            for x in 5..12 {
                let inner = (6..11).contains(&x) && (6..11).contains(&z);
                middle.blocks[Chunk::index(x, 2, z)] = BLOCK_DIRT;
                middle.blocks[Chunk::index(x, 3, z)] = if inner { BLOCK_DIRT } else { BLOCK_GRASS };
                if inner {
                    middle.blocks[Chunk::index(x, 4, z)] = BLOCK_GRASS;
                }
            }
        }
        place(&mut middle.blocks, 8, 5, 8, plant);
        // ...and the bank itself, from further off: tufts along both brows.
        let bank = name == "tall_grass";
        if bank {
            for k in 5..12 {
                for (x, z, y) in [(k, 5, 4), (5, k, 4), (k, 11, 4), (11, k, 4)] {
                    place(&mut middle.blocks, x, y, z, plant);
                }
            }
        }
        let meshed = meshes(&textures, &generator, &chunks, Season::Summer);
        let mut sheet = image::RgbaImage::new(VIEW.0 * 2, VIEW.1 * 2);
        for (i, yaw) in [-90.0f32, 0.0, 90.0, 180.0].into_iter().enumerate() {
            let (sin, cos) = yaw.to_radians().sin_cos();
            // A plant two cells tall is looked at from further off, at its
            // middle: from the foot of it the loupe sees only its stalk.
            let tall = primitive_shared::types::plant_partner((0, 0, 0), plant).is_some() || name == "hop";
            let target = Vec3::new(8.5, if tall { 6.0 } else { 5.4 }, 8.5);
            let (back, up) = if bank {
                (4.5, -0.6)
            } else if tall {
                (2.8, 0.4)
            } else {
                (1.6, 0.6)
            };
            let eye = target - Vec3::new(cos, 0.0, sin) * back + Vec3::new(0.0, up, 0.0);
            let mut camera = Camera::new(eye.as_dvec3(), VIEW.0 as f32 / VIEW.1 as f32);
            camera.yaw = yaw.to_radians();
            camera.pitch = (if bank || tall { -8.0f32 } else { -24.0 }).to_radians();
            // Narrower than the player's 95 degrees, as a loupe is: at 95 a
            // fern two steps off is fifty pixels tall.
            camera.fov_y_radians = if bank { settings.fov_degrees } else { 50.0f32 }.to_radians();
            let sky = Sky::new(0.45, 900.0);
            let frame = super::offscreen_repro::draw_scene(
                device, queue, &textures, &settings, &camera, &sky, &meshed, VIEW, &shader, None, None, false, settings.msaa,
            );
            image::imageops::replace(&mut sheet, &frame, i64::from(VIEW.0 * (i as u32 % 2)), i64::from(VIEW.1 * (i as u32 / 2)));
        }
        sheet.save(format!("{out}/alone_{name}_{tag}.png")).expect("write png");
        println!("wrote alone_{name}_{tag}.png");
    }
}

/// **Fallen leaves on a forest floor of lips, beside the grass**, from where
/// a player stands: litter on whole turf and on turf lowered a quarter, a
/// half and three quarters (`dig::lowered`, the ramps every generated slope
/// is), tufts and high grass in the cells round it, under a roof of leaves
/// so the meadow's blades are as thin as under a crown. Written for "опад
/// может появиться на траве, и из-за этого баг рендера".
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir PLANTS_REPRO_TAG=before \
///     cargo test -p primitive_client --lib litter_on_a_floor_of_lips -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU; litter on lips and turf beside grass"]
fn litter_on_a_floor_of_lips() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("PLANTS_REPRO_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let settings = ClientSettings { fov_degrees: 95.0, anisotropy: 16, ..settings() };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let shader = include_str!("shader.wgsl").replace("\r\n", "\n");
    let generator = WorldGen::with_scale(1337, Preset::Normal, Zone::Temperate, Scale::Planet);
    let litter = primitive_shared::types::in_wood(primitive_shared::types::BLOCK_LEAF_LITTER, 0);
    let mut chunks = lawn(&[]);
    let middle = chunks.iter_mut().find(|c| c.pos == ChunkPos::new(0, 0)).expect("middle chunk");
    for z in 2..14 {
        for x in 2..14 {
            // A ramp down along x: whole turf, then lips of three, two and
            // one quarters, repeating.
            let quarters = [4u8, 3, 2, 1][x % 4];
            middle.blocks[Chunk::index(x, 2, z)] = primitive_shared::dig::lowered(BLOCK_GRASS, quarters);
            if quarters < 4 {
                middle.blocks[Chunk::index(x, 2, z)] = primitive_shared::dig::lowered(BLOCK_GRASS, quarters);
            }
            let roll = (x * 7 + z * 13) % 5;
            let over = match roll {
                0..=2 => litter,
                3 => named("tall_grass").expect("tall grass"),
                _ => BLOCK_AIR,
            };
            middle.blocks[Chunk::index(x, 3, z)] = over;
            // A roof of leaves high over it: the shade a forest floor is in.
            middle.blocks[Chunk::index(x, 9, z)] = primitive_shared::types::BLOCK_LEAVES;
        }
    }
    if let Some(high) = named("high_grass") {
        place(&mut middle.blocks, 7, 3, 6, high);
    }
    let meshed = meshes(&textures, &generator, &chunks, Season::Summer);
    const VIEW: (u32, u32) = (640, 360);
    let mut sheet = image::RgbaImage::new(VIEW.0 * 2, VIEW.1 * 2);
    for (i, (yaw, back, pitch)) in [(-90.0f32, 3.0, -35.0f32), (0.0, 3.0, -35.0), (90.0, 2.0, -50.0), (180.0, 4.0, -20.0)].into_iter().enumerate() {
        let (sin, cos) = yaw.to_radians().sin_cos();
        let eye = Vec3::new(8.0, 4.62, 8.0) - Vec3::new(cos, 0.0, sin) * back;
        let mut camera = Camera::new(eye.as_dvec3(), VIEW.0 as f32 / VIEW.1 as f32);
        camera.yaw = yaw.to_radians();
        camera.pitch = pitch.to_radians();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let sky = Sky::new(0.45, 900.0);
        let frame = super::offscreen_repro::draw_scene(
            device, queue, &textures, &settings, &camera, &sky, &meshed, VIEW, &shader, None, None, false, settings.msaa,
        );
        image::imageops::replace(&mut sheet, &frame, i64::from(VIEW.0 * (i as u32 % 2)), i64::from(VIEW.1 * (i as u32 / 2)));
    }
    sheet.save(format!("{out}/litter_on_lips_{tag}.png")).expect("write png");
    println!("wrote litter_on_lips_{tag}.png");
}

/// **A wild hive the generator hung on a planet's tree**, from four sides at
/// its own height. Written for "улей выглядит так, как будто должен быть
/// прикреплён к первому слою дерева, остальные игнорируются": the synthetic
/// trunk of `hive_repro` is a column of whole logs, and a generated tree is
/// not.
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir PLANTS_REPRO_TAG=before \
///     cargo test -p primitive_client --lib a_generated_hive_on_its_tree -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU; finds a generated hive and walks round it"]
fn a_generated_hive_on_its_tree() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("PLANTS_REPRO_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let settings = ClientSettings { fov_degrees: 95.0, anisotropy: 16, ..settings() };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let shader = include_str!("shader.wgsl").replace("\r\n", "\n");
    let generator = WorldGen::with_scale(1337, Preset::Normal, Zone::Temperate, Scale::Planet);
    let wanted = std::env::var("HIVES").ok().and_then(|n| n.parse().ok()).unwrap_or(2usize);
    let mut found = Vec::new();
    'search: for biome in [Biome::Forest, Biome::BirchForest] {
        let Some(at) = find(&generator, biome) else { continue };
        let (cx, cz) = (at.0.div_euclid(16), at.1.div_euclid(16));
        for r in 0..12i32 {
            for dz in -r..=r {
                for dx in -r..=r {
                    if dx.abs().max(dz.abs()) != r {
                        continue;
                    }
                    let pos = ChunkPos::new(cx + dx, cz + dz);
                    let chunk = generator.generate_chunk(pos);
                    for (i, &b) in chunk.blocks.iter().enumerate() {
                        if primitive_shared::bees::is_hive(b) {
                            let (x, y, z) = (i % CHUNK_SIZE_X, i / (CHUNK_SIZE_X * CHUNK_SIZE_Z), (i / CHUNK_SIZE_X) % CHUNK_SIZE_Z);
                            assert_eq!(Chunk::index(x, y, z), i, "the index order this search assumes");
                            found.push((pos, [pos.x * 16 + x as i32, y as i32, pos.z * 16 + z as i32], b));
                            if found.len() >= wanted {
                                break 'search;
                            }
                        }
                    }
                }
            }
        }
    }
    const VIEW: (u32, u32) = (640, 360);
    for (n, (pos, cell, hive)) in found.into_iter().enumerate() {
        println!("hive {n} at {cell:?}: {hive:#x}, toward {:?}", primitive_shared::types::hive_side(hive));
        let chunks: Vec<Chunk> = (-1..=1)
            .flat_map(|dz| (-1..=1).map(move |dx| ChunkPos::new(pos.x + dx, pos.z + dz)))
            .map(|p| generator.generate_chunk(p))
            .collect();
        // The column the hive hangs on, printed: what the trunk is made of
        // from the ground up.
        let (sx, sz) = primitive_shared::types::hive_side(hive).step();
        let trunk = [cell[0] + sx, cell[2] + sz];
        let column = |y: i32| {
            let p = ChunkPos::new(trunk[0].div_euclid(16), trunk[1].div_euclid(16));
            chunks.iter().find(|c| c.pos == p).map_or(BLOCK_AIR, |c| {
                c.blocks[Chunk::index(trunk[0].rem_euclid(16) as usize, y as usize, trunk[1].rem_euclid(16) as usize)]
            })
        };
        for y in (cell[1] - 6)..=(cell[1] + 2) {
            println!("  trunk y {y}: {} ({:#x})", block_name(column(y)), column(y));
        }
        let meshed = meshes(&textures, &generator, &chunks, Season::Summer);
        let mut sheet = image::RgbaImage::new(VIEW.0 * 2, VIEW.1 * 2);
        let target = Vec3::new(cell[0] as f32 + 0.5, cell[1] as f32 + 0.3, cell[2] as f32 + 0.5);
        for (i, yaw) in [-90.0f32, 0.0, 90.0, 180.0].into_iter().enumerate() {
            let (sin, cos) = yaw.to_radians().sin_cos();
            let eye = target - Vec3::new(cos, 0.0, sin) * 3.2 + Vec3::new(0.0, -0.6, 0.0);
            let mut camera = Camera::new(eye.as_dvec3(), VIEW.0 as f32 / VIEW.1 as f32);
            camera.yaw = yaw.to_radians();
            camera.pitch = 8.0f32.to_radians();
            camera.fov_y_radians = 70.0f32.to_radians();
            let sky = Sky::new(0.45, 900.0);
            let frame = super::offscreen_repro::draw_scene(
                device, queue, &textures, &settings, &camera, &sky, &meshed, VIEW, &shader, None, None, false, settings.msaa,
            );
            image::imageops::replace(&mut sheet, &frame, i64::from(VIEW.0 * (i as u32 % 2)), i64::from(VIEW.1 * (i as u32 / 2)));
        }
        sheet.save(format!("{out}/hive_{n}_{tag}.png")).expect("write png");
        println!("wrote hive_{n}_{tag}.png");
    }
}

/// **A desert's cacti where a player meets them**: the cactus nearest the
/// middle of the widest desert near the dry-belt world's zero, from seven
/// steps south at a standing player's eye with the reporting player's lens,
/// and then from four sides at two steps. Written for the prickly pear,
/// and written against nothing but the cactus's id, so the binary from
/// before the opuntia photographs the column from the same places.
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir PLANTS_REPRO_TAG=before \
///     cargo test -p primitive_client --lib a_desert_of_cacti -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU; photographs a desert's cacti"]
fn a_desert_of_cacti() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("PLANTS_REPRO_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let settings = ClientSettings { fov_degrees: 95.0, anisotropy: 16, ..settings() };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let shader = include_str!("shader.wgsl").replace("\r\n", "\n");
    let dry = WorldGen::with_scale(1337, Preset::Normal, Zone::DryBelt, Scale::Planet);
    let at = find(&dry, Biome::Desert).expect("no desert near the dry belt's zero");
    let chunks = generate(&dry, at);
    let side = 2 * HALF + 1;
    let origin = chunks[0].pos;
    let block = |gx: i32, y: usize, gz: i32| -> BlockId {
        let (cx, cz) = (gx.div_euclid(16) - origin.x, gz.div_euclid(16) - origin.z);
        if !(0..side).contains(&cx) || !(0..side).contains(&cz) || y >= CHUNK_SIZE_Y {
            return BLOCK_AIR;
        }
        chunks[(cz * side + cx) as usize].blocks[Chunk::index(gx.rem_euclid(16) as usize, y, gz.rem_euclid(16) as usize)]
    };
    const CACTUS: BlockId = 13;
    let middle = chunks[chunks.len() / 2].pos;
    let (mx, mz) = (middle.x * 16 + 8, middle.z * 16 + 8);
    let mut feet = Vec::new();
    for gz in mz - 40..mz + 40 {
        for gx in mx - 40..mx + 40 {
            for y in 1..CHUNK_SIZE_Y {
                if block_kind(block(gx, y, gz)) == CACTUS && block_kind(block(gx, y - 1, gz)) != CACTUS {
                    feet.push((gx, y, gz));
                }
            }
        }
    }
    feet.sort_by_key(|&(x, _, z)| (x - mx).abs() + (z - mz).abs());
    let Some(&(cx, cy, cz)) = feet.first() else {
        println!("not one cactus in the desert at {at:?}");
        return;
    };
    let tall = (cy..CHUNK_SIZE_Y).take_while(|&y| block_kind(block(cx, y, cz)) == CACTUS).count();
    println!("[{tag}] desert at {at:?}: {} stands of cactus; the nearest at {:?}, {tall} cells", feet.len(), (cx, cy, cz));
    let meshed = meshes(&textures, &dry, &chunks, Season::Summer);
    let ground_under = |gx: i32, gz: i32| -> f32 {
        (1..CHUNK_SIZE_Y)
            .rev()
            .find(|&y| {
                let b = block(gx, y, gz);
                b != BLOCK_AIR && !is_cross(b) && !is_flat(b) && block_kind(b) != CACTUS
            })
            .map_or(cy as f32, |y| y as f32 + 1.0)
    };
    let target = Vec3::new(cx as f32 + 0.5, cy as f32 + 0.6 * tall as f32, cz as f32 + 0.5);
    let shoot = |eye: Vec3, yaw: f32, pitch: f32, fov: f32, view: (u32, u32)| {
        let mut camera = Camera::new(eye.as_dvec3(), view.0 as f32 / view.1 as f32);
        camera.yaw = yaw.to_radians();
        camera.pitch = pitch.to_radians();
        camera.fov_y_radians = fov.to_radians();
        let sky = Sky::new(0.45, 900.0);
        super::offscreen_repro::draw_scene(device, queue, &textures, &settings, &camera, &sky, &meshed, view, &shader, None, None, false, settings.msaa)
    };
    // From where a player walking up to it stands: seven steps south.
    let eye = Vec3::new(target.x, ground_under(cx, cz + 7) + 1.62, cz as f32 + 7.5);
    let pitch = ((target.y - eye.y) / 7.0).atan().to_degrees();
    let wide = shoot(eye, -90.0, pitch, settings.fov_degrees, SIZE);
    wide.save(format!("{out}/desert_cacti_{tag}.png")).expect("write png");
    println!("wrote desert_cacti_{tag}.png");
    // ...and from four sides at two and a half steps, through a loupe.
    const VIEW: (u32, u32) = (640, 360);
    let mut sheet = image::RgbaImage::new(VIEW.0 * 2, VIEW.1 * 2);
    for (i, yaw) in [-90.0f32, 0.0, 90.0, 180.0].into_iter().enumerate() {
        let (sin, cos) = yaw.to_radians().sin_cos();
        let back = 1.6 + 0.6 * tall as f32;
        let eye = target - Vec3::new(cos, 0.0, sin) * back + Vec3::new(0.0, 0.5, 0.0);
        let frame = shoot(eye, yaw, -12.0, 50.0, VIEW);
        image::imageops::replace(&mut sheet, &frame, i64::from(VIEW.0 * (i as u32 % 2)), i64::from(VIEW.1 * (i as u32 / 2)));
    }
    sheet.save(format!("{out}/desert_cactus_sides_{tag}.png")).expect("write png");
    println!("wrote desert_cactus_sides_{tag}.png");
}

/// **Every stage of a prickly pear, alone on sand, from four sides** -- a
/// cutting, two pads, three, a grown clump, in flower, in fruit, and a stand
/// of three clumps -- and the whole row from a standing player's eye. The
/// close-ups of the opuntia (`primitive_shared::opuntia`): the pads on the
/// texel grid, joined at their edges, the flowers and the fruit on the rims.
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir PLANTS_REPRO_TAG=after \
///     cargo test -p primitive_client --lib every_stage_of_a_prickly_pear -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU; photographs every stage of a prickly pear"]
fn every_stage_of_a_prickly_pear() {
    use primitive_shared::opuntia::{at_stage, Stage};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("PLANTS_REPRO_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let settings = ClientSettings { fov_degrees: 95.0, anisotropy: 16, ..settings() };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let shader = include_str!("shader.wgsl").replace("\r\n", "\n");
    let generator = WorldGen::with_scale(1337, Preset::Normal, Zone::DryBelt, Scale::Planet);
    // A lawn turned to sand: the ground a prickly pear stands on.
    let sand = |mut chunks: Vec<Chunk>| {
        for chunk in &mut chunks {
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    chunk.blocks[Chunk::index(x, 2, z)] = primitive_shared::types::BLOCK_SAND;
                }
            }
        }
        chunks
    };
    let shoot = |meshed: &[(ChunkPos, MeshBuffers)], eye: Vec3, yaw: f32, pitch: f32, fov: f32, view: (u32, u32)| {
        let mut camera = Camera::new(eye.as_dvec3(), view.0 as f32 / view.1 as f32);
        camera.yaw = yaw.to_radians();
        camera.pitch = pitch.to_radians();
        camera.fov_y_radians = fov.to_radians();
        let sky = Sky::new(0.45, 900.0);
        super::offscreen_repro::draw_scene(device, queue, &textures, &settings, &camera, &sky, meshed, view, &shader, None, None, false, settings.msaa)
    };
    let stages: [(&str, &[BlockId]); 7] = [
        ("cutting", &[at_stage(Stage::Cutting)]),
        ("pair", &[at_stage(Stage::Pair)]),
        ("young", &[at_stage(Stage::Young)]),
        ("grown", &[at_stage(Stage::Grown)]),
        ("flowering", &[at_stage(Stage::Flowering)]),
        ("fruiting", &[at_stage(Stage::Fruiting)]),
        ("stand", &[at_stage(Stage::Grown), at_stage(Stage::Fruiting), at_stage(Stage::Young)]),
    ];
    // The row, from where a player walking up to it stands.
    let mut row = sand(lawn(&[]));
    let middle = row.iter_mut().find(|c| c.pos == ChunkPos::new(0, 0)).expect("middle chunk");
    for (i, (_, cells)) in stages.iter().enumerate() {
        for (dy, &cell) in cells.iter().enumerate() {
            middle.blocks[Chunk::index(1 + 2 * i, 3 + dy, 8)] = cell;
        }
    }
    let meshed = meshes(&textures, &generator, &row, Season::Summer);
    shoot(&meshed, Vec3::new(7.5, 4.8, 13.0), -90.0, -12.0, settings.fov_degrees, SIZE)
        .save(format!("{out}/opuntia_row_{tag}.png"))
        .expect("write png");
    println!("wrote opuntia_row_{tag}.png");
    // ...and each alone, walked round at a step and a half through a loupe.
    const VIEW: (u32, u32) = (640, 360);
    for (name, cells) in stages {
        let mut chunks = sand(lawn(&[]));
        let middle = chunks.iter_mut().find(|c| c.pos == ChunkPos::new(0, 0)).expect("middle chunk");
        for (dy, &cell) in cells.iter().enumerate() {
            middle.blocks[Chunk::index(8, 3 + dy, 8)] = cell;
        }
        let meshed = meshes(&textures, &generator, &chunks, Season::Summer);
        let tall = cells.len() as f32;
        let target = Vec3::new(8.5, 3.0 + 0.5 * tall, 8.5);
        let mut sheet = image::RgbaImage::new(VIEW.0 * 2, VIEW.1 * 2);
        for (i, yaw) in [-90.0f32, 0.0, 90.0, 180.0].into_iter().enumerate() {
            let (sin, cos) = yaw.to_radians().sin_cos();
            let back = 1.2 + 1.0 * tall;
            let eye = target - Vec3::new(cos, 0.0, sin) * back + Vec3::new(0.0, 0.6, 0.0);
            let frame = shoot(&meshed, eye, yaw, -18.0, 50.0, VIEW);
            image::imageops::replace(&mut sheet, &frame, i64::from(VIEW.0 * (i as u32 % 2)), i64::from(VIEW.1 * (i as u32 / 2)));
        }
        sheet.save(format!("{out}/opuntia_{name}_{tag}.png")).expect("write png");
        println!("wrote opuntia_{name}_{tag}.png");
    }
}

/// **The prickly pear as a tree** (`primitive_shared::opuntia`, "the tree"):
/// a shrub on the sand, the lifted shrub and the two young stems, the grown
/// tree, an old giant, a grown tree in flower and in fruit -- each alone on
/// sand from four sides -- then a grown tree before and after it is felled at
/// its foot (the server's own `felling::fell`), and a desert of them from a
/// standing player's eye with the reporting player's lens.
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir PLANTS_REPRO_TAG=tree \
///     cargo test -p primitive_client --lib the_prickly_pear_tree -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU; photographs the prickly pear tree"]
fn the_prickly_pear_tree() {
    use primitive_shared::opuntia::{at_stage, tree_cells, Stage, GIANT};
    type Cells = Vec<((i32, i32, i32), BlockId)>;
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("PLANTS_REPRO_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let settings = ClientSettings { fov_degrees: 95.0, anisotropy: 16, ..settings() };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let shader = include_str!("shader.wgsl").replace("\r\n", "\n");
    let dry = WorldGen::with_scale(1337, Preset::Normal, Zone::DryBelt, Scale::Planet);
    let shoot = |meshed: &[(ChunkPos, MeshBuffers)], eye: Vec3, yaw: f32, pitch: f32, fov: f32, view: (u32, u32)| {
        let mut camera = Camera::new(eye.as_dvec3(), view.0 as f32 / view.1 as f32);
        camera.yaw = yaw.to_radians();
        camera.pitch = pitch.to_radians();
        camera.fov_y_radians = fov.to_radians();
        let sky = Sky::new(0.45, 900.0);
        super::offscreen_repro::draw_scene(device, queue, &textures, &settings, &camera, &sky, meshed, view, &shader, None, None, false, settings.msaa)
    };
    // A lawn turned to sand, the tree's root at (8, 3, 8) in the middle chunk.
    let sand_with = |cells: &[((i32, i32, i32), BlockId)]| {
        let mut chunks = lawn(&[]);
        for chunk in &mut chunks {
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    chunk.blocks[Chunk::index(x, 2, z)] = primitive_shared::types::BLOCK_SAND;
                }
            }
        }
        let middle = chunks.iter_mut().find(|c| c.pos == ChunkPos::new(0, 0)).expect("middle chunk");
        for &((dx, dy, dz), id) in cells {
            let (x, y, z) = (8 + dx, 2 + dy, 8 + dz);
            if (0..16).contains(&x) && (0..16).contains(&z) && y >= 0 {
                middle.blocks[Chunk::index(x as usize, y as usize, z as usize)] = id;
            }
        }
        chunks
    };
    let in_season = |cells: Cells, stage: Stage| -> Cells {
        cells
            .into_iter()
            .map(|(at, id)| (at, if block_kind(id) == primitive_shared::types::BLOCK_CACTUS { at_stage(stage) } else { id }))
            .collect()
    };
    let flat = |_: i32, _: i32| 0;
    let variant = 0x61;
    let shapes: Vec<(&str, Cells)> = vec![
        ("shrub", vec![((0, 1, 0), at_stage(Stage::Grown))]),
        ("young_0_lifted", tree_cells(0, variant, flat).unwrap()),
        ("young_1_stem", tree_cells(1, variant, flat).unwrap()),
        ("young_2_first_limb", tree_cells(2, variant, flat).unwrap()),
        ("tree", tree_cells(3, variant, flat).unwrap()),
        ("giant", tree_cells(GIANT, variant, flat).unwrap()),
        ("tree_flowering", in_season(tree_cells(3, variant, flat).unwrap(), Stage::Flowering)),
        ("tree_fruiting", in_season(tree_cells(3, variant, flat).unwrap(), Stage::Fruiting)),
    ];
    const VIEW: (u32, u32) = (640, 360);
    let sheet_of = |meshed: &[(ChunkPos, MeshBuffers)], tall: f32| {
        let target = Vec3::new(8.5, 3.0 + 0.6 * tall, 8.5);
        let mut sheet = image::RgbaImage::new(VIEW.0 * 2, VIEW.1 * 2);
        for (i, yaw) in [-90.0f32, 0.0, 90.0, 180.0].into_iter().enumerate() {
            let (sin, cos) = yaw.to_radians().sin_cos();
            let back = 2.5 + 1.3 * tall;
            let eye = target - Vec3::new(cos, 0.0, sin) * back + Vec3::new(0.0, 0.8, 0.0);
            let frame = shoot(meshed, eye, yaw, -10.0, 60.0, VIEW);
            image::imageops::replace(&mut sheet, &frame, i64::from(VIEW.0 * (i as u32 % 2)), i64::from(VIEW.1 * (i as u32 / 2)));
        }
        sheet
    };
    for (name, cells) in &shapes {
        // The crown is drawn over the clump's cell by up to two and a half
        // cells (`opuntia::CROWN_TOP`), so a tree is framed that much taller.
        let tall = cells.iter().map(|((_, y, _), _)| *y).max().unwrap_or(1) as f32 + if cells.len() > 1 { 1.5 } else { 0.0 };
        let meshed = meshes(&textures, &dry, &sand_with(cells), Season::Summer);
        sheet_of(&meshed, tall).save(format!("{out}/{name}_{tag}.png")).expect("write png");
        println!("wrote {name}_{tag}.png");
    }

    // A grown tree before and after it is felled at its foot, as the server
    // fells it: the plan's cells cleared and its timber laid.
    let tree = tree_cells(3, variant, flat).unwrap();
    let before = sand_with(&tree);
    let middle_of = |chunks: &[Chunk]| chunks.iter().position(|c| c.pos == ChunkPos::new(0, 0)).expect("middle chunk");
    let standing = before[middle_of(&before)].blocks.clone();
    let look = |x: i32, y: i32, z: i32| -> Option<BlockId> {
        if !(0..16).contains(&x) || !(0..16).contains(&z) || !(0..CHUNK_SIZE_Y as i32).contains(&y) {
            return Some(BLOCK_AIR);
        }
        let id = standing[Chunk::index(x as usize, y as usize, z as usize)];
        Some(if (x, y, z) == (8, 3, 8) { BLOCK_AIR } else { id })
    };
    let plan = primitive_server::logic::felling::fell((8, 3, 8), look, Some((4, 8)));
    let mut after: Vec<Chunk> = before.iter().map(|c| Chunk { pos: c.pos, blocks: c.blocks.clone() }).collect();
    {
        let i = middle_of(&after);
        let blocks = &mut after[i].blocks;
        blocks[Chunk::index(8, 3, 8)] = BLOCK_AIR;
        for &(x, y, z) in &plan.cleared {
            if (0..16).contains(&x) && (0..16).contains(&z) {
                blocks[Chunk::index(x as usize, y as usize, z as usize)] = BLOCK_AIR;
            }
        }
        for &((x, y, z), id) in &plan.laid {
            if (0..16).contains(&x) && (0..16).contains(&z) {
                blocks[Chunk::index(x as usize, y as usize, z as usize)] = id;
            }
        }
        // ...and anything left standing on air, as the collapse takes it.
        for x in 0..16 {
            for z in 0..16 {
                for y in 3..CHUNK_SIZE_Y - 1 {
                    let id = blocks[Chunk::index(x, y, z)];
                    if block_kind(id) == primitive_shared::types::BLOCK_CACTUS && blocks[Chunk::index(x, y - 1, z)] == BLOCK_AIR {
                        blocks[Chunk::index(x, y, z)] = BLOCK_AIR;
                    }
                }
            }
        }
    }
    println!("[{tag}] felled: {} cleared, {} laid, {} spare of {:#x}", plan.cleared.len(), plan.laid.len(), plan.spare, plan.wood);
    let mut pair = image::RgbaImage::new(VIEW.0 * 2, VIEW.1);
    for (i, chunks) in [&before, &after].into_iter().enumerate() {
        let meshed = meshes(&textures, &dry, chunks, Season::Summer);
        let frame = shoot(&meshed, Vec3::new(8.5, 5.5, 16.5), -90.0, -14.0, 70.0, VIEW);
        image::imageops::replace(&mut pair, &frame, i64::from(VIEW.0 * i as u32), 0);
    }
    pair.save(format!("{out}/felling_{tag}.png")).expect("write png");
    println!("wrote felling_{tag}.png");

    // A desert of them: the tallest tree root near the middle of the widest
    // desert near the dry belt's zero, from nine steps south at a standing eye.
    let at = find(&dry, Biome::Desert).expect("no desert near the dry belt's zero");
    let chunks = generate(&dry, at);
    let side = 2 * HALF + 1;
    let origin = chunks[0].pos;
    let block = |gx: i32, y: usize, gz: i32| -> BlockId {
        let (cx, cz) = (gx.div_euclid(16) - origin.x, gz.div_euclid(16) - origin.z);
        if !(0..side).contains(&cx) || !(0..side).contains(&cz) || y >= CHUNK_SIZE_Y {
            return BLOCK_AIR;
        }
        chunks[(cz * side + cx) as usize].blocks[Chunk::index(gx.rem_euclid(16) as usize, y, gz.rem_euclid(16) as usize)]
    };
    let cactus_wood = |b: BlockId| primitive_shared::types::piece_log(b) == Some(primitive_shared::types::BLOCK_CACTUS_LOG);
    let middle = chunks[chunks.len() / 2].pos;
    let (mx, mz) = (middle.x * 16 + 8, middle.z * 16 + 8);
    let mut roots = Vec::new();
    for gz in mz - 44..mz + 44 {
        for gx in mx - 44..mx + 44 {
            for y in 1..CHUNK_SIZE_Y {
                if cactus_wood(block(gx, y, gz)) && !cactus_wood(block(gx, y - 1, gz)) && block(gx, y - 1, gz) != BLOCK_AIR {
                    let tall = (y..CHUNK_SIZE_Y).take_while(|&yy| cactus_wood(block(gx, yy, gz))).count();
                    roots.push((tall, gx, y, gz));
                }
            }
        }
    }
    println!("[{tag}] desert at {at:?}: {} prickly pear trees", roots.len());
    roots.sort_by_key(|&(tall, x, _, z)| (std::cmp::Reverse(tall.min(3)), (x - mx).abs() + (z - mz).abs()));
    let Some(&(_, cx, cy, cz)) = roots.first() else {
        println!("not one prickly pear tree in the desert at {at:?}");
        return;
    };
    let meshed = meshes(&textures, &dry, &chunks, Season::Summer);
    let ground_under = |gx: i32, gz: i32| -> f32 {
        (1..CHUNK_SIZE_Y)
            .rev()
            .find(|&y| {
                let b = block(gx, y, gz);
                b != BLOCK_AIR && !is_cross(b) && !is_flat(b) && block_kind(b) != primitive_shared::types::BLOCK_CACTUS && !is_branch(b)
            })
            .map_or(cy as f32, |y| y as f32 + 1.0)
    };
    let eye = Vec3::new(cx as f32 + 0.5, ground_under(cx, cz + 9) + 1.62, cz as f32 + 9.5);
    let pitch = ((cy as f32 + 2.5 - eye.y) / 9.0).atan().to_degrees();
    shoot(&meshed, eye, -90.0, pitch, settings.fov_degrees, SIZE).save(format!("{out}/desert_{tag}.png")).expect("write png");
    println!("wrote desert_{tag}.png");
}
