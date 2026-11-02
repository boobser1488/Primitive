//! **The rubble a dig leaves and the pebbles on a path**: "вместо крошки
//! породы сделай глыбы и им модели. еще для камушков модели сделай".
//!
//! ```text
//! GPU_REPRO_DIR=C:/absolute/dir cargo test -p primitive_client --lib \
//!     boulder:: -- --ignored --nocapture
//! ```
//!
//! * `what_lumps_and_pebbles_look_like` -- pebbles of five rocks lying in
//!   their cells, lumps and pebbles of the same rocks dropped, a lump in the
//!   hand; close and from where a player stands. Run on the tree before a
//!   change and after it, into two directories: the scene and every eye are
//!   fixed, so a pair differs in the change alone.
//! * `what_the_three_lumps_look_like` -- the three shapes of a lump side by
//!   side in four rocks, and every rock's lump icon at eight times.
//! * `how_big_a_pebble_lies` -- the pebble cell's stones at the size they
//!   are, at three quarters of it, at the old relief's scale, and the relief
//!   itself (`mesh::STONES_FOR_TEST`), one binary.
//! * `what_a_stone_is_dressed_in` -- the same stones in the rock's face and
//!   in its cobble.
//!
//! **Give `GPU_REPRO_DIR` an absolute directory.**

use super::*;
use crate::engine::mesh::{StoneLayout, StonesForTest, STONES_FOR_TEST};
use primitive_shared::ground::ROCKS;

fn out_dir() -> String {
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    out
}

fn lump(r: usize) -> BlockId {
    primitive_shared::build::handful_of(ROCKS[r].cobble).expect("cobble comes in handfuls")
}

/// Entities at rest at these places, ids as given.
fn lying_still(items: &[(u64, f32, f32, BlockId)]) -> Entities {
    let states: Vec<EntityState> = items
        .iter()
        .map(|&(id, x, z, block)| EntityState {
            id,
            x: f64::from(x),
            y: f64::from(GROUND + 0.15),
            z: f64::from(z),
            kind: EntityKind::Item { block, count: 1 },
        })
        .collect();
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    entities.apply_snapshot(1, &states);
    entities.apply_snapshot(2, &states);
    std::thread::sleep(std::time::Duration::from_millis(400));
    entities
}

/// Pictures side by side, in a row.
fn row_of(shots: &[image::RgbaImage]) -> image::RgbaImage {
    let (w, h) = (shots[0].width(), shots[0].height());
    let mut sheet = image::RgbaImage::from_pixel(w * shots.len() as u32 + 8 * (shots.len() as u32 - 1), h, image::Rgba([255, 0, 0, 255]));
    for (i, shot) in shots.iter().enumerate() {
        image::imageops::replace(&mut sheet, shot, i64::from(i as u32 * (w + 8)), 0);
    }
    sheet
}

/// The common stone, limestone, granite, basalt and chalk: grey, cream,
/// pink, near black and white, so a rock that did not come through shows.
const ROCKS_SHOWN: [usize; 5] = [0, 2, 3, 4, 6];

#[test]
#[ignore = "a tool: needs a GPU; photographs pebbles lying and dropped, and lumps of rubble dropped and held"]
fn what_lumps_and_pebbles_look_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = out_dir();
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let lying: Vec<((i32, i32, i32), BlockId)> =
        ROCKS_SHOWN.iter().enumerate().map(|(i, &r)| ((5 + i as i32, 4, 8), ROCKS[r].pebble)).collect();
    let world = world_of(device, queue, &textures, &lying, &[]);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 720), 4);
    let mut dropped = Vec::new();
    for (i, &r) in ROCKS_SHOWN.iter().enumerate() {
        dropped.push((300 + i as u64 * 14, 5.5 + i as f32, 10.4, lump(r)));
        dropped.push((307 + i as u64 * 14, 5.5 + i as f32, 11.4, ROCKS[r].pebble));
    }
    let entities = lying_still(&dropped);
    let players = RemotePlayers::default();
    let morning = 0.36f32;
    let views: [(&str, Vec3, Vec3, BlockId); 5] = [
        ("lying_close", Vec3::new(7.5, GROUND + 0.75, 9.7), Vec3::new(7.5, GROUND, 8.5), lump(3)),
        ("lying_play", Vec3::new(7.5, GROUND + 1.62, 12.0), Vec3::new(7.5, GROUND, 8.5), lump(3)),
        ("dropped_close", Vec3::new(7.5, GROUND + 0.8, 12.6), Vec3::new(7.5, GROUND, 10.8), ROCKS[3].pebble),
        ("dropped_play", Vec3::new(7.5, GROUND + 1.62, 14.2), Vec3::new(7.5, GROUND, 10.8), ROCKS[0].pebble),
        ("hand_limestone", Vec3::new(7.5, GROUND + 1.62, 16.0), Vec3::new(7.5, GROUND + 0.6, 10.0), lump(2)),
    ];
    for (name, eye, at, held) in views {
        let g = geometry(&textures, &world, &entities, &players, eye, held, true);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models(device, &g), (eye, at), morning);
        let shot = rig.read();
        shot.save(format!("{out}/{name}.png")).expect("write png");
        hand_corner(&shot).save(format!("{out}/{name}_hand.png")).expect("write png");
    }
    println!("pictures in {out}");
}

/// Granite, limestone, basalt and chalk, across.
const FOUR_ROCKS: [usize; 4] = [3, 2, 4, 6];

#[test]
#[ignore = "a tool: needs a GPU; photographs the three shapes of a lump in four rocks, and every rock's lump icon"]
fn what_the_three_lumps_look_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = out_dir();
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world_of(device, queue, &textures, &[], &[]);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 720), 4);
    // An id that lies as each shape: the shape is the entity's, so the
    // ids are picked for it.
    let mut next = 1000u64;
    let mut id_for = |shape: usize| loop {
        next += 1;
        if crate::engine::mesh::dropped_lump_shape(next) == shape {
            return next;
        }
    };
    let mut items = Vec::new();
    for (i, &r) in FOUR_ROCKS.iter().enumerate() {
        for shape in 0..3 {
            items.push((id_for(shape), 5.5 + i as f32 * 0.9, 9.4 + shape as f32 * 0.9, lump(r)));
        }
    }
    let entities = lying_still(&items);
    let players = RemotePlayers::default();
    let morning = 0.36f32;
    for (name, eye, at) in [
        ("shapes_close", Vec3::new(6.85, GROUND + 0.85, 12.2), Vec3::new(6.85, GROUND, 10.1)),
        ("shapes_side", Vec3::new(9.3, GROUND + 0.4, 10.3), Vec3::new(6.4, GROUND + 0.1, 10.3)),
        ("shapes_play", Vec3::new(6.85, GROUND + 1.62, 15.0), Vec3::new(6.85, GROUND, 10.3)),
    ] {
        let mut g = geometry(&textures, &world, &entities, &players, eye, BLOCK_AIR, true);
        g.hand = Default::default();
        rig.frame(Look::After, Quality::Balanced, true, &world, &models(device, &g), (eye, at), morning);
        rig.read().save(format!("{out}/{name}.png")).expect("write png");
    }
    // **Walked round**, low, from the four sides: a stair hides from one side
    // and shows from the next, so every side is looked at.
    let middle = Vec3::new(6.85, GROUND + 0.1, 10.3);
    let mut around = Vec::new();
    for (dx, dz) in [(0.0, 2.4), (2.4, 0.0), (0.0, -2.4), (-2.4, 0.0)] {
        let eye = middle + Vec3::new(dx, 0.55, dz);
        let mut g = geometry(&textures, &world, &entities, &players, eye, BLOCK_AIR, true);
        g.hand = Default::default();
        rig.frame(Look::After, Quality::Balanced, true, &world, &models(device, &g), (eye, middle), morning);
        around.push(rig.read());
    }
    let top = row_of(&around[..2]);
    let bottom = row_of(&around[2..]);
    let mut sheet = image::RgbaImage::from_pixel(top.width(), top.height() * 2 + 8, image::Rgba([255, 0, 0, 255]));
    image::imageops::replace(&mut sheet, &top, 0, 0);
    image::imageops::replace(&mut sheet, &bottom, 0, i64::from(top.height() + 8));
    sheet.save(format!("{out}/shapes_around.png")).expect("write png");
    // The lump in the hand, one rock a shape round.
    let mut hands = Vec::new();
    for &r in &FOUR_ROCKS[..3] {
        let (eye, at) = (Vec3::new(7.5, GROUND + 1.62, 16.0), Vec3::new(7.5, GROUND + 0.6, 10.0));
        let g = geometry(&textures, &world, &Entities::default(), &players, eye, lump(r), true);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models(device, &g), (eye, at), morning);
        hands.push(hand_corner(&rig.read()));
    }
    row_of(&hands).save(format!("{out}/shapes_in_hand.png")).expect("write png");

    // Every rock's icon at eight times, as the pack draws it: the common
    // stone's is the row's own picture, the rest made at load.
    let scale = 8u32;
    let cell = 16 * scale + 8;
    let mut sheet = image::RgbaImage::from_pixel(cell * 5 + 8, cell * 3 + 8, image::Rgba([46, 46, 52, 255]));
    for (i, rock) in ROCKS.iter().enumerate() {
        let picture = if i == 0 {
            image::load_from_memory(crate::embedded::texture("terrain/stone_chips.png").expect("the lump's picture"))
                .expect("decodes")
                .to_rgba8()
        } else {
            let name = format!("rocks/{}_lump.png", primitive_shared::types::block_name(rock.stone));
            crate::engine::pebble_art::generate(&name, 16).unwrap_or_else(|| panic!("{name} is made"))
        };
        let big = image::imageops::resize(&picture, 16 * scale, 16 * scale, image::imageops::FilterType::Nearest);
        let (x, y) = ((i as u32 % 5) * cell + 8, (i as u32 / 5) * cell + 8);
        image::imageops::overlay(&mut sheet, &big, i64::from(x), i64::from(y));
    }
    sheet.save(format!("{out}/lump_icons_x8.png")).expect("write png");
    println!("pictures in {out}");
}

/// Three quarters of [`mesh::PEBBLES`], near enough on the sixteenth grid.
const THREE_QUARTERS: &[([f32; 2], [f32; 3])] =
    &[([3.0, 4.0], [5.0, 2.0, 5.0]), ([10.0, 8.0], [4.0, 2.0, 3.0]), ([5.0, 11.0], [3.0, 2.0, 3.0])];
/// The stones `terrain/pebble.png` draws, where it draws them: two five
/// across and two three across, two sixteenths high -- the relief's scale.
const RELIEF_SCALE: &[([f32; 2], [f32; 3])] =
    &[([2.0, 3.0], [5.0, 2.0, 5.0]), ([10.0, 3.0], [3.0, 2.0, 3.0]), ([4.0, 10.0], [3.0, 2.0, 3.0]), ([10.0, 8.0], [5.0, 2.0, 5.0])];

#[test]
#[ignore = "a tool: needs a GPU; photographs a pebble cell's stones at three sizes and as the relief they were"]
fn how_big_a_pebble_lies() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = out_dir();
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let rig = Rig::new(device, queue, &textures, assets(), (960, 720), 4);
    let lying: Vec<((i32, i32, i32), BlockId)> = ROCKS_SHOWN
        .iter()
        .enumerate()
        .flat_map(|(i, &r)| [((5 + i as i32, 4, 8), ROCKS[r].pebble), ((5 + i as i32, 4, 6), ROCKS[r].pebble)])
        .collect();
    let players = RemotePlayers::default();
    let morning = 0.36f32;
    let sizes: [(&str, Option<StoneLayout>); 4] = [
        ("1_now", Some(&crate::engine::mesh::PEBBLES)),
        ("2_three_quarters", Some(THREE_QUARTERS)),
        ("3_relief_scale", Some(RELIEF_SCALE)),
        ("4_relief_as_it_was", None),
    ];
    let views = [
        ("close", Vec3::new(7.5, GROUND + 0.6, 9.7), Vec3::new(7.5, GROUND, 8.0)),
        ("play", Vec3::new(7.5, GROUND + 1.62, 12.0), Vec3::new(7.5, GROUND, 7.5)),
    ];
    for (view, eye, at) in views {
        let mut shots = Vec::new();
        for (size, layout) in sizes {
            STONES_FOR_TEST.with(|s| s.set(StonesForTest { pebbles: Some(layout), cobble: false }));
            let world = world_of(device, queue, &textures, &lying, &[]);
            let mut g = geometry(&textures, &world, &Entities::default(), &players, eye, BLOCK_AIR, true);
            g.hand = Default::default();
            rig.frame(Look::After, Quality::Balanced, true, &world, &models(device, &g), (eye, at), morning);
            let shot = rig.read();
            shot.save(format!("{out}/pebble_size_{size}_{view}.png")).expect("write png");
            shots.push(shot);
        }
        // Two by two, at full size: now and three quarters above, the
        // relief's scale and the relief itself below.
        let mut grid = row_of(&shots[..2]);
        let below = row_of(&shots[2..]);
        let mut both = image::RgbaImage::from_pixel(grid.width(), grid.height() * 2 + 8, image::Rgba([255, 0, 0, 255]));
        image::imageops::replace(&mut both, &grid, 0, 0);
        image::imageops::replace(&mut both, &below, 0, i64::from(grid.height() + 8));
        grid = both;
        grid.save(format!("{out}/pebble_sizes_{view}.png")).expect("write png");
    }
    STONES_FOR_TEST.with(|s| s.set(StonesForTest::default()));
    println!("pictures in {out}");
}

#[test]
#[ignore = "a tool: needs a GPU; photographs the same stones in the rock's face and in its cobble"]
fn what_a_stone_is_dressed_in() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = out_dir();
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let rig = Rig::new(device, queue, &textures, assets(), (960, 720), 4);
    let lying: Vec<((i32, i32, i32), BlockId)> =
        FOUR_ROCKS.iter().enumerate().map(|(i, &r)| ((5 + i as i32, 4, 8), ROCKS[r].pebble)).collect();
    let mut items = Vec::new();
    for (i, &r) in FOUR_ROCKS.iter().enumerate() {
        items.push((2000 + i as u64, 5.5 + i as f32, 10.0, lump(r)));
    }
    let entities = lying_still(&items);
    let players = RemotePlayers::default();
    let morning = 0.36f32;
    for (view, eye, at) in [
        ("close", Vec3::new(7.0, GROUND + 0.95, 11.9), Vec3::new(7.0, GROUND, 9.0)),
        ("play", Vec3::new(7.0, GROUND + 1.62, 13.0), Vec3::new(7.0, GROUND, 8.8)),
    ] {
        let mut shots = Vec::new();
        for (dress, cobble) in [("face", false), ("cobble", true)] {
            STONES_FOR_TEST.with(|s| s.set(StonesForTest { pebbles: None, cobble }));
            let world = world_of(device, queue, &textures, &lying, &[]);
            let g = geometry(&textures, &world, &entities, &players, eye, lump(FOUR_ROCKS[0]), true);
            rig.frame(Look::After, Quality::Balanced, true, &world, &models(device, &g), (eye, at), morning);
            let shot = rig.read();
            shot.save(format!("{out}/dressed_in_{dress}_{view}.png")).expect("write png");
            shots.push(shot);
        }
        row_of(&shots).save(format!("{out}/dressed_{view}.png")).expect("write png");
    }
    STONES_FOR_TEST.with(|s| s.set(StonesForTest::default()));
    println!("pictures in {out}");
}
