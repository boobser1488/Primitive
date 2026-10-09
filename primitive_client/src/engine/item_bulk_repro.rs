//! **Items as plates and as solids, in the three places they are seen**:
//! in this player's hand, in another player's, and lying on the grass.
//! Written for "сделать 3D-модели для большинства предметов"
//! (`item_bulk`).
//!
//! ```text
//! ITEMS_DIR=C:/Users/Admin/Documents/primitive-items \
//!     cargo test -p primitive_client --lib what_items_look_like_held_and_dropped -- --ignored --nocapture
//! ```
//!
//! **Before and after from one binary**: the pack is loaded twice, once
//! inside `item_bulk::with_plates` -- every picture a plate a texel thick,
//! which is what every item was -- and once as it ships, and each is drawn
//! by a rig of its own over the same world, at the same hour, from the same
//! cameras. One sheet a view and eight items a sheet: an item a column, the
//! plates above and the solids below, in the order `ITEMS` lists them.

use super::*;
use primitive_shared::protocol::{Gesture, Outfit, PlayerState, Posture};

const ITEMS: [&str; 16] = [
    "tools/stone_axe.png",
    "tools/copper_knife.png",
    "tools/copper_pickaxe.png",
    "tools/copper_shovel.png",
    "tools/iron_hammer.png",
    "tools/bronze_saw.png",
    "tools/flint_spear.png",
    "arms/club.png",
    "pottery/bowl.png",
    "pottery/vessel.png",
    "food/cooked_meat.png",
    "food/raw_fish.png",
    "food/bread.png",
    "plants/stick.png",
    "tools/cord.png",
    "metal/copper_ingot.png",
];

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

/// The scene without this player's own hand: `geometry` always builds one,
/// and an empty hand is the placeholder cube of air in the corner of every
/// picture that is about somebody else's.
fn without_a_hand(mut g: Geometry) -> Geometry {
    g.hand = Default::default();
    g
}

#[test]
#[ignore = "a tool: needs a GPU; photographs items held and dropped, as plates and as solids, to ITEMS_DIR"]
fn what_items_look_like_held_and_dropped() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("ITEMS_DIR").or_else(|_| std::env::var("GPU_REPRO_DIR")).unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let blocks: Vec<(&str, BlockId)> = ITEMS
        .iter()
        .map(|&path| {
            let block = primitive_shared::types::ALL_BLOCK_IDS
                .iter()
                .map(|&(id, _)| id)
                .find(|&id| crate::engine::texture::model_without_gpu(id).is_some_and(|(_, picture)| picture == path))
                .unwrap_or_else(|| panic!("no item is drawn from {path}"));
            (path.rsplit('/').next().unwrap_or(path).trim_end_matches(".png"), block)
        })
        .collect();
    let plates = crate::engine::item_bulk::with_plates(|| TextureManager::load(device, queue, assets(), 16).expect("textures load"));
    let solids = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &solids);
    let size = (960, 720);
    let rigs = [("plates", Rig::new(device, queue, &plates, assets(), size, 4)), ("solids", Rig::new(device, queue, &solids, assets(), size, 4))];
    let packs = [&plates, &solids];
    let morning = 0.36f32;

    // Every item dropped in one row and left to settle: two snapshots in one
    // place, then the quarter second a sprite takes to lie down.
    let row_z = 14.5f32;
    let dropped_x = |i: usize| 2.5 + i as f32 * 0.9;
    let mut dropped = Entities::default();
    dropped.set_tick_rate(20.0);
    let states: Vec<EntityState> = blocks
        .iter()
        .enumerate()
        .map(|(i, &(_, block))| EntityState {
            id: 7 + i as u64 * 9,
            x: f64::from(dropped_x(i)),
            y: f64::from(GROUND + 0.15),
            z: f64::from(row_z),
            kind: EntityKind::Item { block, count: 1 },
        })
        .collect();
    dropped.apply_snapshot(1, &states);
    dropped.apply_snapshot(2, &states);
    std::thread::sleep(std::time::Duration::from_millis(400));
    let nobody = RemotePlayers::default();
    let nothing = Entities::default();

    let cell = (320u32, 240u32);
    let fit = |shot: &image::RgbaImage| image::imageops::resize(shot, cell.0, cell.1, image::imageops::FilterType::Triangle);
    let mut sheets: Vec<(&str, [Vec<image::RgbaImage>; 2])> =
        vec![("hand", [Vec::new(), Vec::new()]), ("other", [Vec::new(), Vec::new()]), ("ground", [Vec::new(), Vec::new()])];
    for (i, &(name, block)) in blocks.iter().enumerate() {
        for (look, ((tag, rig), textures)) in rigs.iter().zip(packs).enumerate() {
            // This player's hand, looking out over the grass.
            let eye = Vec3::new(6.5, GROUND + 1.62, 18.0);
            let at = Vec3::new(6.5, GROUND + 1.1, 12.0);
            let g = geometry(textures, &world, &nothing, &nobody, eye, block, true);
            rig.frame(Look::After, Quality::Balanced, true, &world, &models(device, &g), (eye, at), morning);
            let hand = hand_corner(&rig.read());
            hand.save(format!("{out}/hand_{name}_{tag}.png")).expect("write png");
            sheets[0].1[look].push(fit(&hand));
            // Somebody else's, from their right side and a little ahead.
            let feet = Vec3::new(9.5, GROUND, 11.5);
            let chest = feet + Vec3::new(0.0, 1.0, 0.0);
            let players = holder(feet, block);
            let (eye, at) = (chest + Vec3::new(0.6, 0.15, 1.0), chest + Vec3::new(0.3, -0.1, 0.25));
            let g = without_a_hand(geometry(textures, &world, &nothing, &players, eye, BLOCK_AIR, true));
            rig.frame(Look::After, Quality::Balanced, true, &world, &models(device, &g), (eye, at), morning);
            let shot = rig.read();
            shot.save(format!("{out}/other_{name}_{tag}.png")).expect("write png");
            sheets[1].1[look].push(fit(&shot));
            // Lying on the grass, from a pace off and a little above.
            let item = Vec3::new(dropped_x(i), GROUND + 0.05, row_z);
            let (eye, at) = (item + Vec3::new(0.1, 0.32, 0.42), item);
            let g = without_a_hand(geometry(textures, &world, &dropped, &nobody, eye, BLOCK_AIR, true));
            rig.frame(Look::After, Quality::Balanced, true, &world, &models(device, &g), (eye, at), morning);
            let shot = rig.read();
            shot.save(format!("{out}/ground_{name}_{tag}.png")).expect("write png");
            sheets[2].1[look].push(fit(&shot));
        }
        println!("  {name}");
    }
    for (view, rows) in &sheets {
        for (page, start) in (0..blocks.len()).step_by(8).enumerate() {
            let end = (start + 8).min(blocks.len());
            let mut sheet = image::RgbaImage::new(cell.0 * (end - start) as u32, cell.1 * 2);
            for (row, shots) in rows.iter().enumerate() {
                for (column, shot) in shots[start..end].iter().enumerate() {
                    image::imageops::replace(&mut sheet, shot, i64::from(column as u32 * cell.0), i64::from(row as u32 * cell.1));
                }
            }
            sheet.save(format!("{out}/sheet_{view}_{}.png", page + 1)).expect("write png");
        }
    }
    let names: Vec<&str> = blocks.iter().map(|(name, _)| *name).collect();
    println!("columns: {}", names.join(", "));
    println!("pictures in {out}");
}
