//! Every animal from the same angles, and the lean into a turn, through the
//! real shader.
//!
//! ```text
//! GPU_REPRO_DIR=C:/abs/shots/animals ANIMAL_TAG=before cargo test -p primitive_client --lib \
//!     animal_repro -- --ignored --nocapture
//! ```
//!
//! Written for "животные слишком сильно наклоняются при повороте", "у овцы
//! какая-то чёрная хрень на ногах" and "переделай модели животных": three
//! complaints that can only be argued over with pictures taken the same way
//! before and after. Every picture is named `<tag>_<species>_<view>.png`, so
//! two runs with two tags lay side by side file for file.
//!
//! On a patch of the real turf, meshed by the real mesher, through
//! `fs_cutout` -- the entry point the game draws animals with -- at the
//! reporting player's lens (95 degrees) and filtering (anisotropy 16).
//!
//! **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the
//! crate's own directory.

use super::offscreen_repro::draw_terrain_as;
use super::*;
use crate::logic::animal_model::{build, Motion};
use crate::logic::chunk_manager::ChunkManager;
use glam::Vec3;
use primitive_shared::animals::Species;
use primitive_shared::lighting::LightMap;
use primitive_shared::types::{
    Chunk, ChunkPos, BLOCK_AIR, BLOCK_GRASS, BLOCK_STONE, CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
};

const SKY: wgpu::Color = wgpu::Color { r: 0.62, g: 0.72, b: 0.86, a: 1.0 };

/// One patch of turf, meshed once, so every picture stands on the same
/// ground and two pictures differ only by the animal in them.
fn turf(textures: &TextureManager) -> (Vec<crate::engine::mesh::Vertex>, Vec<u32>) {
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
            blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
        }
    }
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    (mesh.vertices.clone(), mesh.indices[..mesh.sprite_end as usize].to_vec())
}

/// The turf with one animal on it, facing +X, its centre where the server
/// would put it: feet on the grass plus half its height.
fn scene(
    ground: &(Vec<crate::engine::mesh::Vertex>, Vec<u32>),
    textures: &TextureManager,
    species: Species,
    motion: Motion,
) -> (Vec<crate::engine::mesh::Vertex>, Vec<u32>, Vec3) {
    let centre = Vec3::new(8.5, 2.0 + species.height() * 0.5, 8.5);
    let (mut vertices, mut indices) = ground.clone();
    let (mut v, mut idx) = (Vec::new(), Vec::new());
    build(species, centre, 0.0, motion, &textures.face_layers(), (15, 0), &mut v, &mut idx);
    let base = vertices.len() as u32;
    vertices.extend(v);
    indices.extend(idx.iter().map(|i| i + base));
    (vertices, indices, centre)
}

fn setup() -> Option<(&'static (wgpu::Device, wgpu::Queue), String, String, TextureManager)> {
    let Some(gpu) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return None;
    };
    let Ok(dir) = std::env::var("GPU_REPRO_DIR") else {
        println!("set GPU_REPRO_DIR to keep the pictures");
        return None;
    };
    let _ = std::fs::create_dir_all(&dir);
    let tag = std::env::var("ANIMAL_TAG").unwrap_or_else(|_| "now".to_string());
    // **The models and the pictures are read from a folder at run time**, as
    // the game reads them (`models::load`): a model or a sheet edited between
    // two runs is photographed without a rebuild, and `ANIMAL_ASSETS` naming
    // a copy of the old folder photographs the "before" from the same binary.
    let assets = std::env::var("ANIMAL_ASSETS")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets")));
    crate::logic::models::load(&assets);
    let textures = TextureManager::load(&gpu.0, &gpu.1, &assets, 16).expect("textures load");
    Some((gpu, dir, tag, textures))
}

/// **Every animal from the same six places**: a quarter in front and above,
/// side on a quarter of a stride into a walk, low at its legs -- where the
/// sheep's "black stuff" was -- head on, a quarter behind, and from twenty
/// blocks at a standing player's eye, which is what a herd is seen from.
///
/// **Framed off the drawn model, not the species' numbers**: the camera is
/// put at a distance that makes the animal's own bounding box fill the
/// picture, so a frog and an elk are both the subject of theirs, and a
/// before and an after of one species stand at the same distance only if
/// the two models are the same size -- which is itself worth seeing.
#[test]
#[ignore = "a tool: needs a GPU; writes every animal from six angles to GPU_REPRO_DIR"]
fn what_every_animal_looks_like() {
    let Some(((device, queue), dir, tag, textures)) = setup() else {
        return;
    };
    let ground = turf(&textures);
    let quarter_stride = std::f32::consts::FRAC_PI_4 / 2.0;
    let only = std::env::var("ANIMAL_ONLY").ok();
    // How far the camera stands, in half-diagonals of the animal's box.
    let distance: f32 = std::env::var("ANIMAL_DISTANCE").ok().and_then(|d| d.parse().ok()).unwrap_or(1.45);
    for &species in Species::ALL {
        if only.as_deref().is_some_and(|only| !only.split(',').any(|name| name == species.name())) {
            continue;
        }
        let walking = Motion { speed: species.walk_speed(), walked: quarter_stride, ..Default::default() };
        // The drawn animal's box, standing: its middle and its half-size.
        let (standing, _, centre) = scene(&(Vec::new(), Vec::new()), &textures, species, Motion::default());
        let (low, high) = standing.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), v| {
            let p = Vec3::from(v.position);
            (lo.min(p), hi.max(p))
        });
        let middle = (low + high) * 0.5 - centre;
        let reach = ((high - low).length() * 0.5).max(0.2);
        let toward = |x: f32, y: f32, z: f32| middle + Vec3::new(x, y, z).normalize() * reach * distance;
        let views: [(&str, Motion, Vec3, Vec3); 6] = [
            ("quarter", Motion::default(), toward(0.75, 0.42, -0.65), middle),
            ("side", walking, toward(0.0, 0.12, -1.0), middle),
            ("legs", Motion::default(), toward(0.45, -0.02, -1.0) - Vec3::Y * reach * 0.3, middle - Vec3::Y * reach * 0.35),
            ("front", Motion::default(), toward(1.0, 0.18, -0.12), middle),
            ("back", Motion::default(), toward(-0.8, 0.45, -0.6), middle),
            (
                "far",
                Motion::default(),
                Vec3::new(14.0, 3.6 - species.height() * 0.5, -14.0),
                middle,
            ),
        ];
        // What only one animal has: a sheep shorn, a horse saddled and a
        // stallion, from the quarter in front.
        use primitive_shared::horse::{TACK_BAGS, TACK_HALTER, TACK_RIDDEN, TACK_SADDLE, TACK_SHORN, TACK_STALLION};
        let quarter = toward(0.75, 0.42, -0.65);
        let extra: Vec<(&str, Motion, Vec3, Vec3)> = match species {
            Species::Sheep => vec![("shorn", Motion { tack: TACK_SHORN, ..Default::default() }, quarter, middle)],
            Species::Horse => vec![
                ("tack", Motion { tack: TACK_SADDLE | TACK_BAGS | TACK_HALTER, ..Default::default() }, quarter, middle),
                ("stallion", Motion { tack: TACK_STALLION, ..Default::default() }, quarter, middle),
                (
                    "ridden",
                    Motion { tack: TACK_SADDLE | TACK_BAGS | TACK_HALTER | TACK_RIDDEN, ..Default::default() },
                    quarter,
                    middle,
                ),
                ("unsaddled_halter", Motion { tack: TACK_HALTER, ..Default::default() }, toward(1.0, 0.18, -0.12), middle),
            ],
            _ => Vec::new(),
        };
        for (view, motion, eye, look) in views.into_iter().chain(extra) {
            let (vertices, indices, centre) = scene(&ground, &textures, species, motion);
            let picture = draw_terrain_as(
                device, queue, &textures, &vertices, &indices, &[], &[],
                centre + eye, centre + look, SKY, "fs_cutout", 1,
            );
            let _ = picture.save(format!("{dir}/{tag}_{}_{view}.png", species.name()));
        }
        // **What it leaves on the ground**: the carcass at every cut, and the
        // skeleton nobody came back for -- the models the mesher bakes into a
        // chunk, from the quarter in front and from above.
        let lying = [
            ("carcass_0", Some(0)),
            ("carcass_1", Some(1)),
            ("carcass_2", Some(2)),
            ("bones", None),
        ];
        for (view, stage) in lying {
            let floor = Vec3::new(8.5, 2.0, 8.5);
            let (mut vertices, mut indices) = ground.clone();
            let (mut v, mut idx) = (Vec::new(), Vec::new());
            let layers = textures.face_layers();
            match stage {
                Some(stage) => {
                    crate::logic::animal_model::build_fallen(species, floor, 0.6, stage, &layers, (15, 0), &mut v, &mut idx)
                }
                None => crate::logic::animal_model::build_bones(species, floor, 0.6, &layers, (15, 0), &mut v, &mut idx),
            }
            let base = vertices.len() as u32;
            vertices.extend(v);
            indices.extend(idx.iter().map(|i| i + base));
            let eye = floor + Vec3::new(0.75, 0.9, -0.65).normalize() * reach * distance * 1.2;
            let picture = draw_terrain_as(
                device, queue, &textures, &vertices, &indices, &[], &[],
                eye, floor + Vec3::Y * 0.2, SKY, "fs_cutout", 1,
            );
            let _ = picture.save(format!("{dir}/{tag}_{}_{view}.png", species.name()));
        }
    }
    println!("animal pictures in {dir}");
}

/// **The lean into a turn, head on**, at the server's own turn rate
/// (`animals::TURN_RATE`, 3.5 radians a second): a sheep walking, a deer
/// and a horse at a canter, and a horse at a full gallop. Head on because a
/// bank is a roll about the animal's length -- from beside it is a handful
/// of pixels, from in front it is the whole picture. Each turning picture
/// has a straight-running twin, so what the lean added is the difference.
#[test]
#[ignore = "a tool: needs a GPU; writes animals turning, head on, to GPU_REPRO_DIR"]
fn how_far_an_animal_leans_into_a_turn() {
    let Some(((device, queue), dir, tag, textures)) = setup() else {
        return;
    };
    let ground = turf(&textures);
    let canter = |species: Species| (species.walk_speed() + species.run_speed()) * 0.5;
    let cases = [
        ("sheep_walking", Species::Sheep, Species::Sheep.walk_speed()),
        ("deer_canter", Species::Deer, canter(Species::Deer)),
        ("horse_canter", Species::Horse, canter(Species::Horse)),
        ("horse_gallop", Species::Horse, Species::Horse.run_speed()),
    ];
    for (name, species, speed) in cases {
        for (turn_name, turning) in [("straight", 0.0), ("turning", 3.5)] {
            let motion = Motion { speed, walked: 0.4, turning, ..Default::default() };
            let (vertices, indices, centre) = scene(&ground, &textures, species, motion);
            let reach = species.length().max(species.height());
            // In front of its nose (it faces +X), at its own middle height.
            let eye = centre + Vec3::new(reach * 1.6, reach * 0.05, 0.0);
            let picture = draw_terrain_as(
                device, queue, &textures, &vertices, &indices, &[], &[],
                eye, centre, SKY, "fs_cutout", 1,
            );
            let _ = picture.save(format!("{dir}/{tag}_lean_{name}_{turn_name}.png"));
        }
    }
    println!("lean pictures in {dir}");
}

/// **A bird through a real flight, frame by frame**, side on: the flight the
/// server flew, read from a trace its tests write (`PRIMITIVE_FLIGHT_TRACE`,
/// `animals_flight_tests`), drawn by the model at sixty frames a second with
/// the wing's phase turned the way the game turns it (`Entity::beat`).
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/frames ANIMAL_TAG=after BIRD_TRACE=C:/abs/flush-fowl-6.csv \
///     BIRD_FROM=1.0 BIRD_FRAMES=12 cargo test -p primitive_client --lib how_a_bird_flies -- --ignored
/// ```
///
/// Written for "крылья машут неправильно": a wing is a thing that moves, and
/// the only honest picture of one is several frames of it. The camera follows
/// the bird at a fixed offset, so what changes from frame to frame is the
/// bird's own pose -- the beat, the glide, the pitch and the legs -- and not
/// where it is.
#[test]
#[ignore = "a tool: needs a GPU; draws a bird through a flight read from BIRD_TRACE"]
fn how_a_bird_flies_frame_by_frame() {
    let Some(((device, queue), dir, tag, textures)) = setup() else {
        return;
    };
    let Ok(trace) = std::env::var("BIRD_TRACE") else {
        println!("set BIRD_TRACE to a flight trace");
        return;
    };
    let species = match std::env::var("ANIMAL_ONLY").as_deref() {
        Ok("duck") => Species::Duck,
        Ok("gull") => Species::Gull,
        _ => Species::Fowl,
    };
    let read = |name: &str, or: f32| std::env::var(name).ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(or);
    let (from, frames, step) = (read("BIRD_FROM", 1.0), read("BIRD_FRAMES", 12.0) as usize, read("BIRD_STEP", 1.0 / 30.0));
    // t, height, across, rise, up, reach, wings
    let rows: Vec<[f32; 7]> = std::fs::read_to_string(&trace)
        .expect("the trace")
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut cells = line.split(',').map(|c| c.trim().parse::<f32>().unwrap_or(0.0));
            let mut row = [0.0; 7];
            for slot in row.iter_mut() {
                *slot = cells.next()?;
            }
            Some(row)
        })
        .collect();
    let at = |t: f32| -> [f32; 7] {
        let i = rows.iter().position(|r| r[0] >= t).unwrap_or(rows.len() - 1).max(1);
        let (a, b) = (rows[i - 1], rows[i]);
        let k = ((t - a[0]) / (b[0] - a[0]).max(1e-4)).clamp(0.0, 1.0);
        let mut out = [0.0; 7];
        for (slot, (x, y)) in out.iter_mut().zip(a.iter().zip(b.iter())) {
            *slot = x + (y - x) * k;
        }
        out
    };
    // The phase, turned from the start of the trace the way the client turns
    // it, a hundred and twenty steps a second.
    let mut beat = 0.0f32;
    let mut walked = 0.0f32;
    let mut t = rows.first().map_or(0.0, |r| r[0]);
    let ground = turf(&textures);
    let mut strip = image::RgbaImage::new(1, 1);
    for frame in 0..frames {
        let when = from + frame as f32 * step;
        while t < when {
            let row = at(t);
            beat = (beat + flight_beat_rate(species, row[2], row[3]) / 120.0).rem_euclid(crate::logic::animal_model::BEAT_WRAP);
            walked += row[2] / 120.0;
            t += 1.0 / 120.0;
        }
        let row = at(when);
        let motion = Motion { speed: row[2], rise: row[3], beat, walked, wings: Some(row[6]), ..Default::default() };
        let centre = Vec3::new(8.5, 2.0 + 1.6, 8.5);
        let (mut vertices, mut indices) = ground.clone();
        let (mut v, mut idx) = (Vec::new(), Vec::new());
        build(species, centre, 0.0, motion, &textures.face_layers(), (15, 0), &mut v, &mut idx);
        let base = vertices.len() as u32;
        vertices.extend(v);
        indices.extend(idx.iter().map(|i| i + base));
        // A quarter in front and a little above, where a wing's stroke is
        // its whole length up and down rather than a line seen edge on.
        let reach = species.length().max(species.height()) * 2.6;
        let eye = centre + Vec3::new(0.75 * reach, 0.35 * reach, -0.6 * reach);
        let picture = draw_terrain_as(device, queue, &textures, &vertices, &indices, &[], &[], eye, centre, SKY, "fs_cutout", 1);
        let _ = picture.save(format!("{dir}/{tag}_{}_flight_{frame:02}.png", species.name()));
        if frame == 0 {
            strip = image::RgbaImage::new(picture.width() * frames as u32, picture.height());
        }
        image::imageops::replace(&mut strip, &picture, i64::from(picture.width() * frame as u32), 0);
        println!("frame {frame}: t {when:.3} speed {:.2} rise {:.2} wings {:.2} beat {beat:.3}", row[2], row[3], row[6]);
    }
    let _ = strip.save(format!("{dir}/{tag}_{}_flight_strip.png", species.name()));
}

/// The wing's phase rate the client turns a bird's beat at. Its own function
/// so the tool above reads the game's and not a copy.
fn flight_beat_rate(species: Species, speed: f32, rise: f32) -> f32 {
    crate::logic::animal_model::beat_rate(species, speed, rise)
}

/// **Every animal on the move, close up**: a walk and a run (a bird's beat
/// and glide too), a few frames of each through the stride, side on and from
/// a quarter behind at its legs -- where a leg's top swings past the flank,
/// a neck nods past the chest and a tail's root past the rump.
///
/// ```text
/// GPU_REPRO_DIR=D:/primitive-night/animals ANIMAL_TAG=before ANIMAL_ONLY=bear,gull \
///     cargo test -p primitive_client --lib on_the_move_close_up -- --ignored
/// ```
///
/// Written for "перекрывающиеся и дрожащие текстуры на 3D-моделях" on the
/// move: the part of it a standing animal cannot show. Each frame is named
/// `<tag>_<species>_<gait>_<view>_<frame>.png`, so a before and an after lay
/// side by side file for file; `ANIMAL_ASSETS` naming a copy of the old
/// folder takes the "before" from the same binary.
#[test]
#[ignore = "a tool: needs a GPU; writes every animal walking and running, close up, to GPU_REPRO_DIR"]
fn what_every_animal_looks_like_on_the_move_close_up() {
    let Some(((device, queue), dir, tag, textures)) = setup() else {
        return;
    };
    let ground = turf(&textures);
    let only = std::env::var("ANIMAL_ONLY").ok();
    let distance: f32 = std::env::var("ANIMAL_DISTANCE").ok().and_then(|d| d.parse().ok()).unwrap_or(1.05);
    // A stride is `STRIDE` (2) radians of phase a block walked: these are
    // an eighth, three eighths and five eighths of one, so no frame is the
    // legs passing straight under the body.
    let strides = [0.125, 0.375, 0.625].map(|k| k * std::f32::consts::PI);
    for &species in Species::ALL {
        if only.as_deref().is_some_and(|only| !only.split(',').any(|name| name == species.name())) {
            continue;
        }
        let (standing, _, centre) = scene(&(Vec::new(), Vec::new()), &textures, species, Motion::default());
        let (low, high) = standing.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), v| {
            let p = Vec3::from(v.position);
            (lo.min(p), hi.max(p))
        });
        let middle = (low + high) * 0.5 - centre;
        let reach = ((high - low).length() * 0.5).max(0.2);
        let toward = |x: f32, y: f32, z: f32| middle + Vec3::new(x, y, z).normalize() * reach * distance;
        let mut gaits: Vec<(&str, f32, Option<f32>)> =
            vec![("walk", species.walk_speed(), None), ("run", species.run_speed(), None)];
        if species.flies() {
            gaits.push(("fly", 4.0, Some(1.0)));
        }
        // It faces +X: side on from its right, a quarter behind and low,
        // and -- for a head -- a quarter in front at the height of its eye.
        let views = [
            ("side", toward(0.0, 0.1, -1.0), middle),
            ("behind", toward(-0.7, 0.05, -0.7), middle - Vec3::Y * reach * 0.15),
            ("front", toward(0.8, 0.25, -0.55), middle + Vec3::Y * reach * 0.1),
        ];
        for (gait, speed, wings) in &gaits {
            for (frame, walked) in strides.iter().enumerate() {
                let motion = Motion {
                    speed: *speed,
                    walked: *walked,
                    beat: frame as f32 * 0.33,
                    head: if frame == 2 { -0.3 } else { 0.0 },
                    wings: *wings,
                    rise: if wings.is_some() { 1.0 } else { 0.0 },
                    age: 0.4 + frame as f32 * 0.5,
                    ..Default::default()
                };
                let (vertices, indices, centre) = scene(&ground, &textures, species, motion);
                for (view, eye, look) in views {
                    let picture = draw_terrain_as(
                        device, queue, &textures, &vertices, &indices, &[], &[],
                        centre + eye, centre + look, SKY, "fs_cutout", 1,
                    );
                    let _ = picture.save(format!("{dir}/{tag}_{}_{gait}_{view}_{frame}.png", species.name()));
                }
            }
        }
    }
    println!("animals on the move in {dir}");
}

/// **"Туши висят над землёй также как на столе мясника"**: a hare, a fox and
/// a deer, whole and at their last cut, on a butcher's table and on bare
/// earth, seen from the side -- from a standing player's eye a block and
/// three quarters off, and from level with what they lie on, where a gap
/// under the flank is the whole picture.
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/shots/carcass ANIMAL_TAG=before cargo test -p primitive_client --lib \
///     how_a_carcass_lies_on_a_table_and_on_the_earth -- --ignored --nocapture
/// ```
///
/// Every carcass is a block in a chunk, meshed by the real mesher
/// (`mesh::build_mesh`, which calls `animal_model::build_fallen`) with the
/// table under it, so what is placed is placed the way the game places it.
/// `<tag>_carcass-<species>-<cut>-<table|earth>-<eye|level>.png`.
#[test]
#[ignore = "a tool: needs a GPU; writes carcasses on a table and on the earth to GPU_REPRO_DIR"]
fn how_a_carcass_lies_on_a_table_and_on_the_earth() {
    use primitive_shared::types::{BLOCK_BUTCHER_TABLE, BLOCK_DIRT};
    let Some(((device, queue), dir, tag, textures)) = setup() else {
        return;
    };
    let animals = [(Species::Hare, 4usize), (Species::Fox, 8), (Species::Deer, 12)];
    for cut in ["whole", "last"] {
        let pos = ChunkPos::new(0, 0);
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
                blocks[Chunk::index(x, 1, z)] = BLOCK_DIRT;
            }
        }
        for (species, x) in animals {
            let stage = if cut == "whole" { 0 } else { species.butchering().len() - 1 };
            let carcass = primitive_shared::carcass::with_quarter(primitive_shared::animals::carcass_at_stage(species, stage), 0);
            // On a table in the row at z = 4, and on the earth at z = 11.
            blocks[Chunk::index(x, 2, 4)] = BLOCK_BUTCHER_TABLE;
            blocks[Chunk::index(x, 3, 4)] = carcass;
            blocks[Chunk::index(x, 2, 11)] = carcass;
        }
        let mut chunks = ChunkManager::new(4);
        chunks.insert(Chunk { pos, blocks });
        let mut light = LightMap::new();
        light.load_chunk(&chunks, pos);
        let mut cache = crate::engine::mesh::Neighbourhood::default();
        cache.fill(pos, &chunks, &light);
        let mut mesh = crate::engine::mesh::MeshBuffers::default();
        crate::engine::mesh::build_mesh(pos, &cache, &textures.face_layers(), &primitive_shared::worldgen::WorldGen::new(0), &mut mesh);
        let (vertices, indices) = (mesh.vertices.clone(), mesh.indices[..mesh.sprite_end as usize].to_vec());
        for (species, x) in animals {
            for (place, z, top) in [("table", 4.0f32, 3.0f32), ("earth", 11.0, 2.0)] {
                let at = Vec3::new(x as f32 + 0.5, top + 0.12, z + 0.5);
                // A standing player's eye over the earth's top, and level
                // with what the carcass lies on.
                let views = [
                    ("eye", Vec3::new(x as f32 + 0.5, 2.0 + 1.62, z + 0.5 - 1.75)),
                    ("level", Vec3::new(x as f32 + 0.5, top + 0.06, z + 0.5 - 1.6)),
                ];
                for (view, eye) in views {
                    let picture = draw_terrain_as(device, queue, &textures, &vertices, &indices, &[], &[], eye, at, SKY, "fs_cutout", 1);
                    let _ = picture.save(format!("{dir}/{tag}_carcass-{}-{cut}-{place}-{view}.png", species.name()));
                }
            }
        }
    }
    println!("carcasses in {dir}");
}
