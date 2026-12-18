//! **Every item built of parts, in the four places it is looked at**: in
//! this player's hand, in another player's, lying on the grass, and close
//! from the side where a plate would have been a line. Written for
//! "не нужно утолщение, нужны полноценные 3D-модели" (`logic::item_parts`).
//!
//! ```text
//! ITEMS_DIR=C:/Users/Admin/Documents/primitive-items-3d \
//!     cargo test -p primitive_client --lib what_items_built_of_parts_look_like -- --ignored --nocapture
//! ```
//!
//! One sheet a view, eight items a row, in the order the files are built in
//! (`embedded::MODELS`); each shot is also written on its own.

use super::*;
use primitive_shared::protocol::{Gesture, Outfit, PlayerState, Posture};

/// Somebody else holding `block`, facing +X so the right hand is toward +Z,
/// a moment after they took it out.
fn holder(feet: Vec3, block: BlockId) -> RemotePlayers {
    let mut outfit = Outfit::BARE;
    outfit.holding = block;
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
        arms: 0,
        moved_at: 0,
        skin: 0,
        free_look: false,
    };
    let mut players = RemotePlayers::default();
    players.set_tick_rate(20.0);
    players.apply_snapshot(1, &[state], None);
    players.apply_snapshot(2, &[state], None);
    for _ in 0..60 {
        players.tick(1.0 / 120.0);
    }
    players
}

/// The scene without this player's own hand.
fn without_a_hand(mut g: Geometry) -> Geometry {
    g.hand = Default::default();
    g
}

#[test]
#[ignore = "a tool: needs a GPU; photographs every item built of parts held, dropped and close, to ITEMS_DIR"]
fn what_items_built_of_parts_look_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("ITEMS_DIR").or_else(|_| std::env::var("GPU_REPRO_DIR")).unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    // `ITEMS=bow,composite_bow` photographs those rows alone: a redrawn
    // model wants its own before and after, not every item in the game.
    let only = std::env::var("ITEMS").ok();
    let blocks: Vec<(&str, BlockId)> = crate::logic::models::item_rows()
        .filter(|row| only.as_deref().is_none_or(|only| only.split(',').any(|o| o == *row)))
        .map(|row| {
            let block = primitive_shared::types::ALL_BLOCK_IDS
                .iter()
                .find(|(_, name)| *name == row)
                .map(|&(id, _)| id)
                .unwrap_or_else(|| panic!("{row} is no row"));
            (row, block)
        })
        .collect();
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let size = (960, 720);
    let rig = Rig::new(device, queue, &textures, assets(), size, 4);
    let morning = 0.36f32;

    // Every item dropped in two rows and left to settle.
    let place = |i: usize| (2.5 + (i % 16) as f32 * 0.8, 13.6 + (i / 16) as f32 * 0.9);
    let mut dropped = Entities::default();
    dropped.set_tick_rate(20.0);
    let states: Vec<EntityState> = blocks
        .iter()
        .enumerate()
        .map(|(i, &(_, block))| {
            let (x, z) = place(i);
            EntityState {
                id: 7 + i as u64 * 9,
                x: f64::from(x),
                y: f64::from(GROUND + 0.15),
                z: f64::from(z),
                kind: EntityKind::Item { block, count: 1 },
            }
        })
        .collect();
    dropped.apply_snapshot(1, &states);
    dropped.apply_snapshot(2, &states);
    std::thread::sleep(std::time::Duration::from_millis(400));
    let nobody = RemotePlayers::default();
    let nothing = Entities::default();

    let cell = (240u32, 180u32);
    let fit = |shot: &image::RgbaImage| image::imageops::resize(shot, cell.0, cell.1, image::imageops::FilterType::Triangle);
    let views = ["hand", "other", "ground", "side"];
    let mut sheets: Vec<Vec<image::RgbaImage>> = vec![Vec::new(); views.len()];
    for (i, &(name, block)) in blocks.iter().enumerate() {
        // This player's hand, looking out over the grass.
        let eye = Vec3::new(6.5, GROUND + 1.62, 18.0);
        let at = Vec3::new(6.5, GROUND + 1.1, 12.0);
        let g = geometry(&textures, &world, &nothing, &nobody, eye, block, true);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models(device, &g), (eye, at), morning);
        let hand = hand_corner(&rig.read());
        // Somebody else's, from their right side and a little ahead.
        let feet = Vec3::new(9.5, GROUND, 11.5);
        let chest = feet + Vec3::new(0.0, 1.0, 0.0);
        let players = holder(feet, block);
        let (eye, at) = (chest + Vec3::new(0.6, 0.15, 1.0), chest + Vec3::new(0.3, -0.1, 0.25));
        let g = without_a_hand(geometry(&textures, &world, &nothing, &players, eye, BLOCK_AIR, true));
        rig.frame(Look::After, Quality::Balanced, true, &world, &models(device, &g), (eye, at), morning);
        let other = rig.read();
        // Lying on the grass, from a pace off and a little above...
        let (x, z) = place(i);
        let item = Vec3::new(x, GROUND + 0.05, z);
        let (eye, at) = (item + Vec3::new(0.1, 0.32, 0.42), item);
        let g = without_a_hand(geometry(&textures, &world, &dropped, &nobody, eye, BLOCK_AIR, true));
        rig.frame(Look::After, Quality::Balanced, true, &world, &models(device, &g), (eye, at), morning);
        let ground = rig.read();
        // ...and close, low, from its side: the view a plate was a line in.
        let (eye, at) = (item + Vec3::new(0.5, 0.16, 0.12), item + Vec3::new(0.0, 0.08, 0.0));
        rig.frame(Look::After, Quality::Balanced, true, &world, &models(device, &g), (eye, at), morning);
        let side = rig.read();
        for (v, shot) in [hand, other, ground, side].iter().enumerate() {
            shot.save(format!("{out}/{}_{name}.png", views[v])).expect("write png");
            sheets[v].push(fit(shot));
        }
        println!("  {name}");
    }
    let columns = 8usize;
    for (v, shots) in sheets.iter().enumerate() {
        let rows = shots.len().div_ceil(columns);
        let mut sheet = image::RgbaImage::new(cell.0 * columns as u32, cell.1 * rows as u32);
        for (k, shot) in shots.iter().enumerate() {
            let (c, r) = ((k % columns) as u32, (k / columns) as u32);
            image::imageops::replace(&mut sheet, shot, i64::from(c * cell.0), i64::from(r * cell.1));
        }
        sheet.save(format!("{out}/sheet_{}.png", views[v])).expect("write png");
    }
    let names: Vec<&str> = blocks.iter().map(|(name, _)| *name).collect();
    println!("in order, eight a row: {}", names.join(", "));
    println!("pictures in {out}");
}
