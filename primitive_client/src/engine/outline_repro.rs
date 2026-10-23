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
/// box fitted as `hands` fits it: the outline in the actor mesh and the
/// cracks for the break mesh.
fn hitting(
    world: &World,
    textures: &TextureManager,
    placed: &[((i32, i32, i32), BlockId)],
    cell: (i32, i32, i32),
    share: f32,
) -> (Vec<crate::net::remote_players::ActorVertex>, Vec<u32>, Vec<Vertex>, Vec<u32>) {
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
    let _ = world;
    (av, ai, cv, ci)
}

fn shoot(
    rig: &Rig,
    device: &wgpu::Device,
    world: &World,
    overlay: &(Vec<crate::net::remote_players::ActorVertex>, Vec<u32>, Vec<Vertex>, Vec<u32>),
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
    let empty = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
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
