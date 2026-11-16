//! **The block outline, the cracks and the lean-to, through the real passes.**
//!
//! ```text
//! GPU_REPRO_DIR=C:/abs/shots OUTLINE_TAG=before cargo test -p primitive_client --lib \
//!     what_the_outline_looks_like -- --ignored --nocapture
//! GPU_REPRO_DIR=C:/abs/shots OUTLINE_TAG=before cargo test -p primitive_client --lib \
//!     what_a_lean_to_looks_like_by_day_and_by_moon -- --ignored --nocapture
//! ```
//!
//! Written for "контур выделенного блока рисуется по одной грани на сторону
//! и не учитывает углы", "контур мебели должен идти по модели", "мерцание
//! наложенных текстур" and "лунный свет проходит сквозь шалаш". The outline
//! is drawn by the actor pipeline and the cracks by the crack pipeline, and
//! neither is in `draw_scene`, so this rides `model_light_repro`'s rig, which
//! draws both the way `render` does -- the terrain, then the cracks multiplied
//! into it, then the actor mesh the outline rides in -- at the reporting
//! player's ninety-five degrees.
//!
//! **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the
//! crate's own directory.

use super::*;
use crate::logic::mining::Mining;
use primitive_shared::types::{
    bed_half, faced, BLOCK_BARREL, BLOCK_BRICKS, BLOCK_CHAIR, BLOCK_CHEST, BLOCK_COBBLESTONE, BLOCK_DRYING_RACK,
    BLOCK_IRON_AXE, BLOCK_IRON_PICKAXE, BLOCK_JUG, BLOCK_STOOL, BLOCK_TABLE, BLOCK_WORKBENCH,
};

/// The reporting player's lens.
const FOV: f32 = 95.0;
const SIZE: (u32, u32) = (1280, 720);
/// Golden hour is where the outline was photographed; a little after noon
/// shows a face in its own colour.
const DAY: f32 = 0.45;

/// The stone the owner's photograph is of, with bricks beside it.
const STONE_AT: (i32, i32, i32) = (6, 4, 6);

/// The furniture, along a row.
fn furniture() -> Vec<(&'static str, (i32, i32, i32), BlockId)> {
    vec![
        ("table", (3, 4, 14), BLOCK_TABLE),
        ("chair", (6, 4, 14), faced(BLOCK_CHAIR, Facing::South)),
        ("bed", (9, 4, 14), bed_half(Facing::South, false)),
        ("chest", (12, 4, 14), faced(BLOCK_CHEST, Facing::South)),
        ("barrel", (15, 4, 14), BLOCK_BARREL),
        ("jug", (18, 4, 14), BLOCK_JUG),
        ("stool", (21, 4, 14), BLOCK_STOOL),
        ("rack", (24, 4, 14), faced(BLOCK_DRYING_RACK, Facing::North)),
        ("workbench", (27, 4, 14), faced(BLOCK_WORKBENCH, Facing::South)),
        ("campfire", (24, 4, 20), primitive_shared::types::BLOCK_CAMPFIRE),
    ]
}

/// Where the two-by-two rack's near bottom is ("когда пытаешься сломать
/// сушилку, её обводка выглядит как маленькая сушилка").
const BIG_RACK: (i32, i32, i32) = (30, 4, 14);

/// The lowest cell of a bine of hop three long, under a leaf ("коллизия больше
/// самой лианы").
const BINE_FOOT: (i32, i32, i32) = (18, 5, 20);

/// Where the lean-to's mouth is, and which way it faces.
const HUT_MOUTH: (i32, i32, i32) = (8, 4, 26);

fn scene() -> Vec<((i32, i32, i32), BlockId)> {
    let mut placed = vec![
        (STONE_AT, BLOCK_COBBLESTONE),
        ((STONE_AT.0 - 1, 4, STONE_AT.2), BLOCK_BRICKS),
        ((STONE_AT.0 - 1, 5, STONE_AT.2), BLOCK_BRICKS),
        // A wall the stone is part of, for the outline of a block whose
        // neighbours hide most of it.
        ((STONE_AT.0 + 4, 4, STONE_AT.2), BLOCK_COBBLESTONE),
        ((STONE_AT.0 + 5, 4, STONE_AT.2), BLOCK_COBBLESTONE),
        ((STONE_AT.0 + 6, 4, STONE_AT.2), BLOCK_COBBLESTONE),
        ((STONE_AT.0 + 4, 5, STONE_AT.2), BLOCK_COBBLESTONE),
        ((STONE_AT.0 + 5, 5, STONE_AT.2), BLOCK_COBBLESTONE),
        ((STONE_AT.0 + 6, 5, STONE_AT.2), BLOCK_COBBLESTONE),
    ];
    for (_, at, block) in furniture() {
        placed.push((at, block));
        if primitive_shared::types::is_bed(block) {
            placed.push(((at.0, at.1, at.2 - 1), bed_half(Facing::South, true)));
        }
    }
    placed.extend(primitive_shared::types::rack_cells(BIG_RACK, Facing::North));
    for dy in 0..3 {
        placed.push(((BINE_FOOT.0, BINE_FOOT.1 + dy, BINE_FOOT.2), primitive_shared::types::BLOCK_HOP));
    }
    placed.push(((BINE_FOOT.0, BINE_FOOT.1 + 3, BINE_FOOT.2), primitive_shared::types::BLOCK_LEAVES));
    placed.extend(primitive_shared::lean_to::cells_from_mouth(HUT_MOUTH, Facing::South));
    placed
}

/// A player hitting `cell`, as far into the swing as `share` of it, with the
/// box fitted as `hands` fits it: the settle (and the old per-part frames,
/// under `PART_FRAMES`) in the actor mesh, the cracks for the break mesh, and
/// the faces the outline is drawn round.
fn hitting(
    world: &World,
    textures: &TextureManager,
    placed: &[((i32, i32, i32), BlockId)],
    cell: (i32, i32, i32),
    share: f32,
) -> Overlay {
    let block = placed.iter().find(|(at, _)| *at == cell).map_or(BLOCK_AIR, |&(_, b)| b);
    let near = |x: i32, y: i32, z: i32| placed.iter().find(|(at, _)| *at == (x, y, z)).map_or(BLOCK_AIR, |&(_, b)| b);
    let mut mining = Mining::new();
    // Whatever tool gets into it: the outline is drawn only round a block
    // that is being worked.
    let tool = [None, Some(BLOCK_IRON_AXE), Some(BLOCK_IRON_PICKAXE)]
        .into_iter()
        .find(|&tool| primitive_shared::types::break_seconds_with(block, tool).is_some())
        .flatten();
    let seconds = primitive_shared::dig::swing_seconds_made(block, tool, primitive_shared::quality::Quality::PLAIN).unwrap_or(1.0);
    mining.update(Some((cell, block)), true, seconds * share, tool, primitive_shared::quality::Quality::PLAIN);
    let before = std::env::var("OUTLINE_TAG").as_deref() == Ok("before");
    mining.fit_outline(|cell, block| {
        // The box a bine was aimed at before `plant_spot::bine_strands`: the
        // box of the spot's cross, never under half a block across.
        if before && primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_HOP {
            let (mut lo, mut hi) = primitive_shared::plant_spot::spot([cell.0, cell.1, cell.2], block).bounds();
            for axis in [0, 2] {
                if hi[axis] - lo[axis] < 0.5 {
                    let middle = (lo[axis] + hi[axis]) * 0.5;
                    lo[axis] = (middle - 0.25).clamp(0.0, 0.5);
                    hi[axis] = lo[axis] + 0.5;
                }
            }
            let c = [cell.0 as f32, cell.1 as f32, cell.2 as f32];
            return Some(([c[0] + lo[0], c[1] + lo[1], c[2] + lo[2]], [c[0] + hi[0], c[1] + hi[1], c[2] + hi[2]]));
        }
        primitive_shared::geometry::block_box_for_aim_near(block, cell.0, cell.1, cell.2, false, |dx, dy, dz| near(cell.0 + dx, cell.1 + dy, cell.2 + dz))
    });
    // `OUTLINE_TAG=before` is the outline as it was before `fit_rack`: each
    // cell of a big rack outlined as the one-cell frame.
    if !before {
        mining.fit_rack(|at| Some(near(at.0, at.1, at.2)));
    }
    let (mut av, mut ai) = (Vec::new(), Vec::new());
    mining.build_overlay_into(ORIGIN, None, &mut av, &mut ai);
    let (mut cv, mut ci) = (Vec::new(), Vec::new());
    if let Some(stage) = mining.break_stage() {
        mining.build_break_mesh_into(ORIGIN, textures.break_layer(stage), &textures.face_layers(), None, &mut cv, &mut ci);
    }
    let (mut ov, mut oi) = (Vec::new(), Vec::new());
    mining.build_outline_into(ORIGIN, None, &mut ov, &mut oi);
    let _ = world;
    (av, ai, cv, ci, ov, oi)
}

/// What `hitting` builds: the actor mesh, the cracks and the outline's faces.
type Overlay = (
    Vec<crate::net::remote_players::ActorVertex>,
    Vec<u32>,
    Vec<Vertex>,
    Vec<u32>,
    Vec<crate::engine::outline::OutlineVertex>,
    Vec<u32>,
);

fn shoot(
    rig: &Rig,
    device: &wgpu::Device,
    world: &World,
    overlay: &Overlay,
    camera: (Vec3, Vec3),
    time: f32,
    path: &str,
) -> image::RgbaImage {
    let empty = Geometry::default();
    let mut models = models(device, &empty);
    models.actor = upload(device, &overlay.0, &overlay.1);
    if !overlay.3.is_empty() {
        models.cracks = Some(upload(device, &overlay.2, &overlay.3));
    }
    if !overlay.5.is_empty() {
        models.outline = Some(upload(device, &overlay.4, &overlay.5));
    }
    rig.frame(Look::After, Quality::High, false, world, &models, camera, time);
    let shot = rig.read();
    shot.save(path).expect("write png");
    println!("  {path}");
    shot
}

/// Seats round a point, a player's height over the ground: from the four
/// sides and from the corner between each pair, `distance` away.
fn round(target: Vec3, distance: f32, height: f32) -> Vec<(String, Vec3)> {
    let mut seats = Vec::new();
    for (name, (dx, dz)) in [("south", (0.0, 1.0)), ("east", (1.0, 0.0)), ("north", (0.0, -1.0)), ("west", (-1.0, 0.0)), ("corner", (0.7, 0.7))] {
        let eye = Vec3::new(target.x + dx * distance, GROUND + height, target.z + dz * distance);
        seats.push((name.to_string(), eye));
    }
    seats
}

#[test]
#[ignore = "a tool: needs a GPU; photographs the outline and the cracks round a block and the furniture"]
fn what_the_outline_looks_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("OUTLINE_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let rig = Rig::new(device, queue, &textures, assets(), SIZE, 4);
    rig.fov.set(FOV);
    let placed = scene();
    let world = world_of(device, queue, &textures, &placed, &[]);

    // ---- the owner's photograph: a stone's top edge from close above ----
    let edge = Vec3::new(STONE_AT.0 as f32 + 0.8, GROUND + 1.0, STONE_AT.2 as f32 + 1.0);
    let overlay = hitting(&world, &textures, &placed, STONE_AT, 0.0);
    shoot(&rig, device, &world, &overlay, (Vec3::new(edge.x + 0.45, GROUND + 1.62, edge.z + 0.55), edge), DAY, &format!("{out}/outline_{tag}_stone_photo.png"));
    let centre = Vec3::new(STONE_AT.0 as f32 + 0.5, GROUND + 0.5, STONE_AT.2 as f32 + 0.5);
    for (seat, eye) in round(centre, 2.2, 1.62) {
        shoot(&rig, device, &world, &overlay, (eye, centre), DAY, &format!("{out}/outline_{tag}_stone_{seat}.png"));
    }
    // A corner, close, from above and outside it: where three edges meet.
    let corner = Vec3::new(STONE_AT.0 as f32 + 1.0, GROUND + 1.0, STONE_AT.2 as f32 + 1.0);
    shoot(&rig, device, &world, &overlay, (corner + Vec3::new(0.7, 0.6, 0.7), corner), DAY, &format!("{out}/outline_{tag}_stone_corner.png"));
    // A block in a wall, so only some of its faces are seen.
    let wall = (STONE_AT.0 + 5, 5, STONE_AT.2);
    let overlay = hitting(&world, &textures, &placed, wall, 0.0);
    let at = Vec3::new(wall.0 as f32 + 0.5, wall.1 as f32 + 0.5, wall.2 as f32 + 1.0);
    shoot(&rig, device, &world, &overlay, (at + Vec3::new(0.9, 0.5, 1.6), at), DAY, &format!("{out}/outline_{tag}_wall.png"));

    // ---- the furniture: the outline, and the cracks half way ----
    for (name, cell, _) in furniture() {
        let centre = Vec3::new(cell.0 as f32 + 0.5, GROUND + 0.45, cell.2 as f32 + 0.5);
        let overlay = hitting(&world, &textures, &placed, cell, 0.0);
        let eye = centre + Vec3::new(0.9, 0.85, 1.15);
        shoot(&rig, device, &world, &overlay, (eye, centre), DAY, &format!("{out}/outline_{tag}_{name}.png"));
        let cracked = hitting(&world, &textures, &placed, cell, 0.7);
        shoot(&rig, device, &world, &cracked, (eye, centre), DAY, &format!("{out}/cracks_{tag}_{name}.png"));
    }
    // The big rack, aimed at each of its four cells in turn: one outline round
    // the frame, whichever is hit.
    let middle = Vec3::new(BIG_RACK.0 as f32 + 1.0, GROUND + 0.9, BIG_RACK.2 as f32 + 0.5);
    for (n, (cell, _)) in primitive_shared::types::rack_cells(BIG_RACK, Facing::North).into_iter().enumerate() {
        let eye = middle + Vec3::new(1.6, 1.0, 2.4);
        let overlay = hitting(&world, &textures, &placed, cell, 0.0);
        shoot(&rig, device, &world, &overlay, (eye, middle), DAY, &format!("{out}/outline_{tag}_big_rack_{n}.png"));
        let cracked = hitting(&world, &textures, &placed, cell, 0.7);
        shoot(&rig, device, &world, &cracked, (eye, middle), DAY, &format!("{out}/cracks_{tag}_big_rack_{n}.png"));
    }
    // The bine's lowest cell, from a step off and level with it, and from
    // under it.
    let foot = Vec3::new(BINE_FOOT.0 as f32 + 0.5, BINE_FOOT.1 as f32 + 0.5, BINE_FOOT.2 as f32 + 0.5);
    let overlay = hitting(&world, &textures, &placed, BINE_FOOT, 0.0);
    shoot(&rig, device, &world, &overlay, (foot + Vec3::new(0.6, 0.3, 1.9), foot), DAY, &format!("{out}/outline_{tag}_bine.png"));
    shoot(&rig, device, &world, &overlay, (foot + Vec3::new(1.6, 0.2, 0.7), foot), DAY, &format!("{out}/outline_{tag}_bine_side.png"));
    // The hut, aimed at its mouth.
    let overlay = hitting(&world, &textures, &placed, HUT_MOUTH, 0.0);
    let mouth = Vec3::new(HUT_MOUTH.0 as f32 + 0.5, GROUND + 0.6, HUT_MOUTH.2 as f32 + 0.5);
    shoot(&rig, device, &world, &overlay, (mouth + Vec3::new(1.8, 1.0, 2.6), mouth), DAY, &format!("{out}/outline_{tag}_lean_to.png"));
    println!("pictures in {out}");
}

#[test]
#[ignore = "a tool: needs a GPU; walks round a lean-to by day and under a full moon"]
fn what_a_lean_to_looks_like_by_day_and_by_moon() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("OUTLINE_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let rig = Rig::new(device, queue, &textures, assets(), SIZE, 4);
    rig.fov.set(FOV);
    let placed = scene();
    let world = world_of(device, queue, &textures, &placed, &[]);
    let empty = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mouth = Vec3::new(HUT_MOUTH.0 as f32 + 0.5, GROUND, HUT_MOUTH.2 as f32 + 0.5);
    let middle = mouth + Vec3::new(0.0, 0.7, -1.0);
    let seats = [
        ("mouth", mouth + Vec3::new(0.6, 1.62, 3.2), middle),
        ("left", middle + Vec3::new(-4.0, 1.0, 0.5), middle),
        ("behind", middle + Vec3::new(0.8, 1.0, -4.5), middle),
        ("corner", mouth + Vec3::new(2.6, 1.62, 2.6), middle),
        ("inside", mouth + Vec3::new(0.0, 1.62, 0.3), mouth + Vec3::new(0.0, 0.5, -2.5)),
        ("mouth_low", mouth + Vec3::new(0.3, 1.2, 2.2), mouth + Vec3::new(0.0, 0.6, -1.0)),
        ("above", middle + Vec3::new(2.5, 5.0, 2.5), middle),
    ];
    // A full moon high at midnight (day one: see `what_the_moon_looks_like`),
    // and the same hut at noon. The night shot is also written four times as
    // bright, because a night's picture is mostly the bottom tenth of the
    // range and the eye cannot judge a shadow there.
    rig.moon_days.set(Some(1.0));
    for (when, time) in [("noon", 0.5f32), ("moon", 0.0)] {
        for (seat, eye, at) in seats {
            let shot = shoot(&rig, device, &world, &empty, (eye, at), time, &format!("{out}/lean_to_{tag}_{when}_{seat}.png"));
            // The floor under the canopy against the meadow beside the hut,
            // by numbers: the pictures at night are the bottom tenth of the
            // range, where the eye cannot judge a shade.
            if seat == "mouth_low" {
                let floor = |dx: f32, dz: f32| Vec3::new(mouth.x + dx, GROUND + 0.02, mouth.z + dz);
                let mean = |p: Vec3| probe(&rig, &shot, (eye, at), p).map_or(0.0, |c| (c[0] + c[1] + c[2]) / 3.0);
                let (inside, meadow) = (mean(floor(0.12, -0.5)), mean(floor(0.3, 1.0)));
                let sky = |dz: i32| world.light.sky(HUT_MOUTH.0, HUT_MOUTH.1, HUT_MOUTH.2 + dz);
                println!(
                    "  {when}: the floor under the canopy {inside:.1}, the meadow {meadow:.1} ({:.0}%); sky in the mouth {} and the anchor {}",
                    100.0 * inside / meadow.max(1e-3),
                    sky(0),
                    sky(-1)
                );
            }
            if when == "moon" {
                let bright = image::RgbaImage::from_fn(shot.width(), shot.height(), |x, y| {
                    let p = shot.get_pixel(x, y).0;
                    image::Rgba([p[0].saturating_mul(4), p[1].saturating_mul(4), p[2].saturating_mul(4), 255])
                });
                bright.save(format!("{out}/lean_to_{tag}_{when}_{seat}_x4.png")).expect("write png");
            }
        }
    }
    rig.moon_days.set(None);
    println!("pictures in {out}");
}

/// **Where the cracks on a model come through a face in front of them**: the
/// furniture nearly broken, from low and slanting seats and from under it,
/// once with a crack on every face of the model (as it was) and once on the
/// faces that can be seen (`mining::seen_faces`), and the difference between
/// the two four times as strong. Anything in the difference is a crack drawn
/// where no face of it is.
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/shots cargo test -p primitive_client --lib \
///     where_the_cracks_come_through -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU; photographs the cracks on every face and on the seen ones"]
fn where_the_cracks_come_through() {
    use std::sync::atomic::Ordering;
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let rig = Rig::new(device, queue, &textures, assets(), SIZE, 4);
    rig.fov.set(FOV);
    let placed = scene();
    let world = world_of(device, queue, &textures, &placed, &[]);
    let every = &crate::logic::mining::EVERY_FACE_CRACKS;
    for (name, cell, _) in furniture() {
        let centre = Vec3::new(cell.0 as f32 + 0.5, GROUND + 0.4, cell.2 as f32 + 0.5);
        let seats = [
            ("low", centre + Vec3::new(1.1, -0.15, 0.9)),
            ("slant", centre + Vec3::new(1.6, 0.35, 0.3)),
            ("under", Vec3::new(centre.x + 0.05, GROUND + 0.12, centre.z + 1.2)),
        ];
        for (seat, eye) in seats {
            let mut shots = Vec::new();
            for (look, all) in [("every", true), ("seen", false)] {
                every.store(all, Ordering::Relaxed);
                let cracked = hitting(&world, &textures, &placed, cell, 0.9);
                shots.push(shoot(&rig, device, &world, &cracked, (eye, centre), DAY, &format!("{out}/bleed_{name}_{seat}_{look}.png")));
            }
            every.store(false, Ordering::Relaxed);
            let (a, b) = (&shots[0], &shots[1]);
            let mut differ = 0u32;
            let diff = image::RgbaImage::from_fn(a.width(), a.height(), |x, y| {
                let (p, q) = (a.get_pixel(x, y).0, b.get_pixel(x, y).0);
                let d = (0..3).map(|c| (i32::from(p[c]) - i32::from(q[c])).unsigned_abs()).max().unwrap_or(0);
                if d > 6 {
                    differ += 1;
                }
                image::Rgba([(d * 4).min(255) as u8, 0, 0, 255])
            });
            diff.save(format!("{out}/bleed_{name}_{seat}_diff.png")).expect("write png");
            println!("  {name} {seat}: {differ} pixels differ by more than 6 levels");
        }
    }
}

/// **The line round the silhouette against the frames round every part**,
/// from one binary: every shot drawn with `mining::PART_FRAMES` (the outline
/// as it was, a bar along every edge of every part) and without (one thin
/// black line round the outside, `engine::outline`), at 1080p and the
/// reporting player's ninety-five degrees. Each pair is written whole as
/// `pair_<shot>.png`, and the middle of each, at full size, stacked into
/// `cmp.png` -- before on the left, after on the right.
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/shots cargo test -p primitive_client --lib \
///     the_silhouette_against_the_frames_round_every_part -- --ignored --nocapture
/// ```
///
/// Written for "сделай обводку тонкой и черной. сейчас она для всех
/// элементов модели, сделай по контуру". With `OUTLINE_TIMING=<frames>` it
/// also draws one shot that many times with the outline and without,
/// interleaved, and prints the milliseconds a frame each took.
#[test]
#[ignore = "a tool: needs a GPU; photographs the outline as frames round every part and as one line round the silhouette"]
fn the_silhouette_against_the_frames_round_every_part() {
    use std::sync::atomic::Ordering;
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let size = (1920, 1080);
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let rig = Rig::new(device, queue, &textures, assets(), size, 4);
    rig.fov.set(FOV);
    // The scene, with one block standing in front of the barrel for the
    // target seen past an occluder, and a cell of the floor to aim at.
    let occluder = (14, 4, 16);
    let floor = (STONE_AT.0 + 2, 3, STONE_AT.2 + 3);
    let mut placed = scene();
    placed.push((occluder, BLOCK_COBBLESTONE));
    placed.push((floor, primitive_shared::types::BLOCK_GRASS));
    let world = world_of(device, queue, &textures, &placed, &[]);

    let centre_of = |cell: (i32, i32, i32), up: f32| Vec3::new(cell.0 as f32 + 0.5, cell.1 as f32 + up, cell.2 as f32 + 0.5);
    let cell_of = |name: &str| furniture().into_iter().find(|(n, _, _)| *n == name).map(|(_, c, _)| c).expect("in the row");
    // A name, the cell aimed at, the eye and where it looks.
    type Shot = (String, (i32, i32, i32), Vec3, Vec3);
    let mut shots: Vec<Shot> = Vec::new();
    for name in ["chair", "table", "chest", "barrel", "bed", "stool", "workbench"] {
        let cell = cell_of(name);
        let centre = centre_of(cell, 0.45);
        shots.push((name.to_string(), cell, centre + Vec3::new(0.9, 0.85, 1.15), centre));
    }
    // The chair from its side and from behind, where the slats are seen
    // edge on and across.
    let chair = cell_of("chair");
    let chair_centre = centre_of(chair, 0.5);
    shots.push(("chair_side".into(), chair, chair_centre + Vec3::new(1.7, 0.6, -0.2), chair_centre));
    shots.push(("chair_behind".into(), chair, chair_centre + Vec3::new(-0.6, 0.9, -1.6), chair_centre));
    // Far: ten blocks off. Close: under a block away, looking down on it.
    shots.push(("chair_far".into(), chair, chair_centre + Vec3::new(5.5, 2.2, 8.0), chair_centre));
    shots.push(("chair_close".into(), chair, chair_centre + Vec3::new(0.45, 0.55, 0.6), chair_centre));
    let stone = centre_of(STONE_AT, 0.5);
    shots.push(("stone".into(), STONE_AT, stone + Vec3::new(1.4, 1.1, 1.8), stone));
    shots.push(("stone_corner".into(), STONE_AT, stone + Vec3::new(1.2, 1.1, 1.2), stone));
    let wall = (STONE_AT.0 + 5, 5, STONE_AT.2);
    let wall_at = Vec3::new(wall.0 as f32 + 0.5, wall.1 as f32 + 0.5, wall.2 as f32 + 1.0);
    shots.push(("wall".into(), wall, wall_at + Vec3::new(0.9, 0.5, 1.6), wall_at));
    let floor_at = centre_of(floor, 1.0);
    shots.push(("floor".into(), floor, floor_at + Vec3::new(0.6, 1.62, 2.2), floor_at));
    // The barrel half behind the block standing in front of it.
    let barrel = cell_of("barrel");
    let barrel_centre = centre_of(barrel, 0.45);
    shots.push(("barrel_behind_a_block".into(), barrel, barrel_centre + Vec3::new(-0.55, 0.6, 3.6), barrel_centre));
    shots.push(("stone_behind_bricks".into(), STONE_AT, stone + Vec3::new(-2.4, 0.4, 1.3), stone));

    let crop = (960u32, 540u32);
    let mut sheet = image::RgbaImage::new(crop.0 * 2, crop.1 * shots.len() as u32);
    let frames = &crate::logic::mining::PART_FRAMES;
    for (row, (name, cell, eye, at)) in shots.iter().enumerate() {
        let mut pair = image::RgbaImage::new(size.0 * 2, size.1);
        for (column, parts) in [true, false].into_iter().enumerate() {
            frames.store(parts, Ordering::Relaxed);
            let overlay = hitting(&world, &textures, &placed, *cell, 0.0);
            let look = if parts { "before" } else { "after" };
            let shot = shoot(&rig, device, &world, &overlay, (*eye, *at), DAY, &format!("{out}/outline_{look}_{name}.png"));
            image::imageops::replace(&mut pair, &shot, i64::from(size.0) * column as i64, 0);
            let middle = image::imageops::crop_imm(&shot, (size.0 - crop.0) / 2, (size.1 - crop.1) / 2, crop.0, crop.1).to_image();
            image::imageops::replace(&mut sheet, &middle, i64::from(crop.0) * column as i64, i64::from(crop.1) * row as i64);
        }
        frames.store(false, Ordering::Relaxed);
        pair.save(format!("{out}/pair_{name}.png")).expect("write png");
    }
    sheet.save(format!("{out}/cmp.png")).expect("write png");
    println!("pictures in {out}");

    // The price: the chair at arm's length, with the outline and without,
    // interleaved so a machine busy with something else charges both alike.
    if let Some(repeats) = std::env::var("OUTLINE_TIMING").ok().and_then(|v| v.parse::<u32>().ok()) {
        let overlay = hitting(&world, &textures, &placed, chair, 0.0);
        let empty = Geometry::default();
        let mut with = models(device, &empty);
        with.outline = Some(upload(device, &overlay.4, &overlay.5));
        let without = models(device, &empty);
        let camera = (chair_centre + Vec3::new(0.9, 0.85, 1.15), chair_centre);
        let (mut on, mut off) = (0.0f64, 0.0f64);
        for round in 0..6 {
            for (models, total) in [(&with, &mut on), (&without, &mut off)] {
                let start = std::time::Instant::now();
                for _ in 0..repeats {
                    rig.frame(Look::After, Quality::High, false, &world, models, camera, DAY);
                }
                device.poll(wgpu::Maintain::Wait);
                if round > 0 {
                    *total += start.elapsed().as_secs_f64() * 1000.0 / f64::from(repeats);
                }
            }
        }
        println!("  a frame with the outline {:.3} ms, without {:.3} ms ({} frames x 5 rounds, interleaved)", on / 5.0, off / 5.0, repeats);
    }
}

/// **Nothing of the outline lies inside the target's silhouette, all of it
/// lies along the silhouette, and the silhouette is lined all the way
/// round** -- read off the real passes, for a chair from three sides, a
/// table, a stone by the bricks, a cell of the floor and a barrel half behind
/// a block.
///
/// "Сделай обводку тонкой и черной. Сейчас она для всех элементов модели,
/// сделай по контуру." The outline was a bar along every edge of every part,
/// so most of it lay *inside* the chair's silhouette, across slats and rungs.
/// The silhouette here is what the target adds to the picture (the scene
/// drawn with it against without it), and the line what the outline adds
/// (with the outline against without): no line where the silhouette is
/// solid all round, no line further than the width and a pixel from the
/// silhouette, a line by nearly every pixel of the silhouette's edge that
/// has open ground beside it, and every pixel of it dark.
#[test]
fn nothing_of_the_outline_lies_inside_the_silhouette_and_all_of_it_runs_along_it() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let size = (1280u32, 720u32);
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    // One sample: a pixel either is the target's or is not, and the band's
    // edge is not smeared across the test's thresholds.
    let rig = Rig::new(device, queue, &textures, assets(), size, 1);
    rig.fov.set(FOV);
    let occluder = (14, 4, 16);
    let floor = (STONE_AT.0 + 2, 3, STONE_AT.2 + 3);
    let mut placed = scene();
    placed.push((occluder, BLOCK_COBBLESTONE));
    // **A cell of sand in the turf's floor, not a cell of the turf.** The
    // silhouette is read off pictures with the cell and without it, and
    // without it the hole shows the turf's cut all round -- whose brow is
    // the turf's own green since the cut got its fringe back
    // (`draw_turf_edge.py`). A hole in a meadow edged in the meadow's colour
    // is not a silhouette a threshold can find, and the line round a sound
    // outline read as lying off it. Sand is a floor cell all the same, and
    // differs from everything round it.
    placed.push((floor, primitive_shared::types::BLOCK_SAND));
    let centre_of = |cell: (i32, i32, i32), up: f32| Vec3::new(cell.0 as f32 + 0.5, cell.1 as f32 + up, cell.2 as f32 + 0.5);
    let chair = (6, 4, 14);
    let barrel = (15, 4, 14);
    let stone = centre_of(STONE_AT, 0.5);
    let shots = [
        ("chair", chair, centre_of(chair, 0.45) + Vec3::new(0.9, 0.85, 1.15), centre_of(chair, 0.45)),
        ("chair side", chair, centre_of(chair, 0.5) + Vec3::new(1.7, 0.6, -0.2), centre_of(chair, 0.5)),
        ("chair behind", chair, centre_of(chair, 0.5) + Vec3::new(-0.6, 0.9, -1.6), centre_of(chair, 0.5)),
        ("table", (3, 4, 14), centre_of((3, 4, 14), 0.45) + Vec3::new(0.9, 0.85, 1.15), centre_of((3, 4, 14), 0.45)),
        // The lid over the body: the body's top is pressed against the lid
        // but for a strip along the front, which a mask of the seen faces
        // left out and the line went round, inside the chest.
        ("chest", (12, 4, 14), centre_of((12, 4, 14), 0.45) + Vec3::new(0.9, 0.85, 1.15), centre_of((12, 4, 14), 0.45)),
        ("workbench", (27, 4, 14), centre_of((27, 4, 14), 0.45) + Vec3::new(0.9, 0.85, 1.15), centre_of((27, 4, 14), 0.45)),
        ("stone", STONE_AT, stone + Vec3::new(1.2, 1.1, 1.2), stone),
        ("floor", floor, centre_of(floor, 1.0) + Vec3::new(0.6, 1.62, 2.2), centre_of(floor, 1.0)),
        ("barrel behind a block", barrel, centre_of(barrel, 0.45) + Vec3::new(-0.55, 0.6, 3.6), centre_of(barrel, 0.45)),
    ];
    // Eight levels for the line, which is black on whatever it crosses;
    // twenty-four for the target, so the faint shade a block casts on the
    // grass round its foot is not taken for the block.
    let differ = |a: &image::RgbaImage, b: &image::RgbaImage, x: u32, y: u32, by: u8| {
        let (p, q) = (a.get_pixel(x, y).0, b.get_pixel(x, y).0);
        (0..3).any(|c| p[c].abs_diff(q[c]) > by)
    };
    let mut failures = Vec::new();
    for (name, cell, eye, at) in shots {
        // The target and what stands within two cells of it, so no other
        // piece of furniture in the colour of this one stands behind it and
        // reads as a hole in it. Air in the target's cell, not the target
        // left out: a cell of the floor left out is the generated grass.
        let close = |c: (i32, i32, i32)| (c.0 - cell.0).abs().max((c.1 - cell.1).abs()).max((c.2 - cell.2).abs()) <= 2;
        let around: Vec<_> = placed.iter().copied().filter(|(c, _)| close(*c)).collect();
        let without = |also: bool| -> Vec<((i32, i32, i32), BlockId)> {
            around.iter().map(|&(c, b)| if c == cell || (also && c != cell) { (c, BLOCK_AIR) } else { (c, b) }).collect()
        };
        let alone: Vec<_> = around.iter().map(|&(c, b)| if c == cell { (c, b) } else { (c, BLOCK_AIR) }).collect();
        let with_world = world_of(device, queue, &textures, &around, &[]);
        let without_world = world_of(device, queue, &textures, &without(false), &[]);
        let alone_world = world_of(device, queue, &textures, &alone, &[]);
        let empty_world = world_of(device, queue, &textures, &without(true), &[]);
        let overlay = hitting(&with_world, &textures, &placed, cell, 0.0);
        let draw = |world: &World, outline: bool| {
            let mut models = models(device, &Geometry::default());
            if outline {
                models.outline = Some(upload(device, &overlay.4, &overlay.5));
            }
            rig.frame(Look::After, Quality::High, false, world, &models, (eye, at), DAY);
            rig.read()
        };
        let (plain, lined, bare) = (draw(&with_world, false), draw(&with_world, true), draw(&without_world, false));
        let (single, nothing) = (draw(&alone_world, false), draw(&empty_world, false));
        let (w, h) = size;
        let inside_frame = |x: i32, y: i32| x >= 0 && y >= 0 && x < w as i32 && y < h as i32;
        let target = |x: i32, y: i32| inside_frame(x, y) && differ(&plain, &bare, x as u32, y as u32, 24);
        // The whole silhouette, with nothing in front of the target.
        let whole = |x: i32, y: i32| inside_frame(x, y) && differ(&single, &nothing, x as u32, y as u32, 24);
        let line = |x: i32, y: i32| inside_frame(x, y) && differ(&lined, &plain, x as u32, y as u32, 8);
        // What is open round the target: the pixels neither the target, nor
        // its whole silhouette, nor another block covers, reached from the
        // frame's border. A
        // speck of the target's own picture within the threshold of what is
        // behind it is not open ground, and neither is a gap between slats
        // (where the line is drawn too, but not asked for here).
        let mut outside = vec![false; (w * h) as usize];
        let mut queue: std::collections::VecDeque<(i32, i32)> = std::collections::VecDeque::new();
        for x in 0..w as i32 {
            queue.push_back((x, 0));
            queue.push_back((x, h as i32 - 1));
        }
        for y in 0..h as i32 {
            queue.push_back((0, y));
            queue.push_back((w as i32 - 1, y));
        }
        while let Some((x, y)) = queue.pop_front() {
            // ...and not another block: an edge where a block in front meets
            // the target is the block's edge, and the line is hidden there.
            let other = |x: i32, y: i32| differ(&plain, &single, x as u32, y as u32, 24);
            if !inside_frame(x, y) || outside[(y as u32 * w + x as u32) as usize] || target(x, y) || whole(x, y) || other(x, y) {
                continue;
            }
            outside[(y as u32 * w + x as u32) as usize] = true;
            queue.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
        }
        let open_at = |x: i32, y: i32| inside_frame(x, y) && outside[(y as u32 * w + x as u32) as usize];
        let solid = |x: i32, y: i32| inside_frame(x, y) && !open_at(x, y);
        let near = |x: i32, y: i32, reach: i32, what: &dyn Fn(i32, i32) -> bool| {
            (-reach..=reach).any(|dy| (-reach..=reach).any(|dx| what(x + dx, y + dy)))
        };
        let (mut inside, mut stray, mut pale, mut lined_px, mut edge, mut edge_lined) = (0, 0, 0, 0, 0, 0);
        // What the test saw, for `OUTLINE_TEST_DIR`: the target grey, the
        // line red, an edge pixel with no line by it blue.
        let mut seen = image::RgbaImage::new(w, h);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                if target(x, y) {
                    seen.put_pixel(x as u32, y as u32, image::Rgba([90, 90, 90, 255]));
                }
                if line(x, y) {
                    seen.put_pixel(x as u32, y as u32, image::Rgba([255, 0, 0, 255]));
                    if !near(x, y, 3, &solid) {
                        seen.put_pixel(x as u32, y as u32, image::Rgba([255, 255, 0, 255]));
                    }
                    lined_px += 1;
                    // Inside: the target on every side of it.
                    if near(x, y, 1, &|a, b| !target(a, b)) {
                        // On the silhouette's edge or outside it: fine.
                    } else {
                        inside += 1;
                    }
                    // Further from the target than the line's width (1.33 px
                    // here) and a pixel, measured round: "концы будто
                    // перекрещиваются" -- where two edges of the silhouette
                    // met, each face's mitred rim ran on past the corner, and
                    // the tips stood three and four pixels off the target,
                    // an X at the corner instead of one bend. Square, this
                    // reach let a tip on the diagonal by.
                    let reach = 2.4f32;
                    let r = reach.ceil() as i32;
                    let close = (-r..=r).any(|dy| {
                        (-r..=r).any(|dx| ((dx * dx + dy * dy) as f32).sqrt() <= reach && solid(x + dx, y + dy))
                    });
                    if !close {
                        stray += 1;
                    }
                    let p = lined.get_pixel(x as u32, y as u32).0;
                    if u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]) > 3 * 40 {
                        pale += 1;
                    }
                }
                // The silhouette's edge against what is behind it: a pixel of
                // the target with three pixels in a row beside it that are not
                // the target even with nothing in front of it. Where a block
                // in front cuts the target off, the target goes on behind the
                // block, and that edge is not the silhouette's.
                if target(x, y) {
                    let open = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .any(|&(dx, dy)| (1..=3).all(|k| open_at(x + dx * k, y + dy * k)));
                    if open {
                        edge += 1;
                        if near(x, y, 2, &line) {
                            edge_lined += 1;
                        } else {
                            seen.put_pixel(x as u32, y as u32, image::Rgba([0, 80, 255, 255]));
                        }
                    }
                }
            }
        }
        if let Ok(dir) = std::env::var("OUTLINE_TEST_DIR") {
            std::fs::create_dir_all(&dir).expect("output directory");
            seen.save(format!("{dir}/seen_{}.png", name.replace(' ', "_"))).expect("write png");
            lined.save(format!("{dir}/lined_{}.png", name.replace(' ', "_"))).expect("write png");
        }
        let share = f64::from(edge_lined) / f64::from(edge.max(1));
        println!(
            "  {name}: {lined_px} line pixels, {inside} inside the target, {stray} astray, {pale} pale; {edge_lined} of {edge} edge pixels lined ({:.1}%)",
            share * 100.0
        );
        // A handful inside, for a pixel of the silhouette the test's "target"
        // misses where the target's colour is within eight levels of what is
        // behind it -- a hundredth of the line.
        if inside > lined_px / 100 + 2 || stray > 0 || pale > lined_px / 100 + 2 || share < 0.95 || lined_px == 0 {
            failures.push(name);
        }
    }
    assert!(failures.is_empty(), "the outline is not a line round the silhouette in: {failures:?}");
}
