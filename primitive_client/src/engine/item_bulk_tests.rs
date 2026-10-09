use super::*;
use crate::engine::item_model::{ItemModel, THICKNESS};
use crate::engine::texture::model_without_gpu;
use primitive_shared::types::{BlockId, ALL_BLOCK_IDS};

/// The most triangles one item in the pack may cost. The dearest is a
/// turned pot with a handle; the hand draws one of these and a dropped
/// heap a few dozen, against a quarter of a million in the terrain.
const MOST_TRIANGLES: usize = 700;

fn shipped(path: &str) -> image::RgbaImage {
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/textures"));
    image::open(dir.join(path)).expect("a shipped picture").to_rgba8()
}

fn mask(image: &image::RgbaImage) -> Vec<bool> {
    image.pixels().map(|p| p.0[3] >= 128).collect()
}

/// Every model `TextureManager::load` would build: block, name, model,
/// picture.
fn every_model() -> Vec<(BlockId, &'static str, ItemModel, String)> {
    ALL_BLOCK_IDS
        .iter()
        .filter_map(|&(block, name)| model_without_gpu(block).map(|(model, picture)| (block, name, model, picture)))
        .collect()
}

/// The pictures the hand holds most, by file: every one must have come
/// out deeper than a plate.
const HELD_MOST: &[&str] = &[
    "tools/flint_knife.png",
    "tools/copper_knife.png",
    "tools/bronze_knife.png",
    "tools/iron_knife.png",
    "tools/stone_axe.png",
    "tools/copper_axe.png",
    "tools/bronze_axe.png",
    "tools/iron_axe.png",
    "tools/stone_pickaxe.png",
    "tools/copper_pickaxe.png",
    "tools/iron_pickaxe.png",
    "tools/copper_shovel.png",
    "tools/stone_hammer.png",
    "tools/bronze_hammer.png",
    "tools/iron_hammer.png",
    "tools/copper_saw.png",
    "tools/bronze_saw.png",
    "tools/bronze_chisel.png",
    "tools/flint_chisel.png",
    "tools/copper_hoe.png",
    "tools/flint_spear.png",
    "tools/cord.png",
    "tools/flint.png",
    "arms/club.png",
    "pottery/jug.png",
    "pottery/bowl.png",
    "pottery/vessel.png",
    "food/raw_meat.png",
    "food/cooked_meat.png",
    "food/raw_fish.png",
    "food/cooked_fish.png",
    "food/bread.png",
    "food/berries.png",
    "food/egg.png",
    "plants/stick.png",
    "metal/copper_ingot.png",
    "metal/bronze_ingot.png",
    "metal/iron_ingot.png",
    "hide/bone.png",
];

#[test]
fn a_plate_is_quad_for_quad_the_model_every_item_was_before_it_had_depth() {
    for path in ["tools/copper_axe.png", "pottery/jug.png", "food/bread.png", "plants/stick.png"] {
        let image = shipped(path);
        let (w, h) = (image.width() as usize, image.height() as usize);
        let old = ItemModel::from_mask(&mask(&image), w, h);
        let plate = ItemModel::from_image_with(&image, Bulk::Plate);
        assert_eq!(old.quads.len(), plate.quads.len(), "{path}");
        for (a, b) in old.quads.iter().zip(&plate.quads) {
            assert_eq!(a.corners, b.corners, "{path}");
            assert_eq!(a.uv, b.uv, "{path}");
        }
        assert!((plate.half_depth() - THICKNESS * 0.5).abs() < 1e-6);
    }
}

#[test]
fn the_things_held_most_are_deeper_than_a_plate() {
    let models = every_model();
    for &path in HELD_MOST {
        let found: Vec<_> = models.iter().filter(|(_, _, _, picture)| picture == path).collect();
        assert!(!found.is_empty(), "no item is drawn from {path}: renamed, or no longer an item?");
        for (_, name, model, _) in found {
            assert!(
                model.half_depth() > THICKNESS * 0.5 + 1e-4,
                "{name} ({path}) is still a plate a texel thick"
            );
        }
    }
}

#[test]
fn no_item_in_the_pack_costs_more_than_the_ceiling_and_most_cost_far_less() {
    let models = every_model();
    let mut bill: Vec<(usize, usize, &str)> = models
        .iter()
        .map(|(_, name, model, picture)| {
            let image = shipped(picture);
            let plate = ItemModel::from_mask(&mask(&image), image.width() as usize, image.height() as usize);
            (model.quads.len() * 2, plate.quads.len() * 2, *name)
        })
        .collect();
    bill.sort();
    let (now, was): (usize, usize) = bill.iter().fold((0, 0), |(n, w), (a, b, _)| (n + a, w + b));
    println!("{} models: {now} triangles in all, {was} as plates", bill.len());
    for (triangles, plate, name) in bill.iter().rev().take(8) {
        println!("  {name:24} {triangles:4} triangles ({plate} as a plate)");
    }
    let median = bill[bill.len() / 2].0;
    println!("  median {median}");
    for (triangles, _, name) in &bill {
        assert!(*triangles <= MOST_TRIANGLES, "{name} costs {triangles} triangles, over {MOST_TRIANGLES}");
    }
    assert!(median <= 200, "the median item costs {median} triangles");
}

/// The volume a closed, outward-wound surface encloses, by the divergence
/// theorem: the sum of the signed tetrahedra each triangle makes with the
/// origin. Wrong winding is a negative volume, a hole is a volume that
/// depends on where the origin is.
fn enclosed(model: &ItemModel, origin: glam::Vec3) -> f32 {
    model
        .quads
        .iter()
        .map(|quad| {
            let p = quad.corners.map(|c| glam::Vec3::from_array(c) - origin);
            (p[0].dot(p[1].cross(p[2])) + p[0].dot(p[2].cross(p[3]))) / 6.0
        })
        .sum()
}

#[test]
fn every_model_is_closed_wound_outward_and_holds_exactly_its_columns() {
    for (_, name, model, picture) in every_model() {
        let image = shipped(&picture);
        let (w, h) = (image.width() as usize, image.height() as usize);
        let depth = depth_map(&mask(&image), w, h, bulk_for(&picture));
        let columns: f32 = depth
            .iter()
            .filter(|&&d| d > 0)
            .map(|&d| (THICKNESS + f32::from(d - 1) / w as f32) / (w * h) as f32)
            .sum();
        let here = enclosed(&model, glam::Vec3::ZERO);
        let there = enclosed(&model, glam::Vec3::new(0.3, -0.7, 0.2));
        assert!((here - columns).abs() < columns * 1e-3, "{name}: encloses {here}, its columns are {columns}");
        assert!((here - there).abs() < columns * 1e-3, "{name} has a hole: {here} against {there}");
    }
}

#[test]
fn a_turned_jug_is_round_and_its_handle_stays_a_flat_loop() {
    let image = shipped("pottery/jug.png");
    let depth = depth_map(&mask(&image), 16, 16, bulk_for("pottery/jug.png"));
    // Row 6: the body runs x 1..=12, the handle is x 14 on its own.
    let row = &depth[6 * 16..7 * 16];
    assert!(row[6] >= 11 && row[7] >= 11, "the middle of the body is {:?}", &row[..14]);
    assert!(row[1] < row[6] && row[12] < row[6], "the body is not rounder at its middle: {row:?}");
    assert_eq!(row[14], 1, "the handle is a loop, not a ring");
}

#[test]
fn a_knife_is_a_rod_at_the_grip_and_a_plate_at_the_edge() {
    let image = shipped("tools/copper_knife.png");
    let solid = mask(&image);
    let depth = depth_map(&solid, 16, 16, bulk_for("tools/copper_knife.png"));
    let (x0, y0, x1, y1) = drawn(&solid, 16, 16).expect("a knife is drawn");
    let along = |x: usize, y: usize| 0.5 * ((x - x0) as f32 / (x1 - x0) as f32 + (y1 - y) as f32 / (y1 - y0) as f32);
    let mut grip = 0u8;
    for y in 0..16 {
        for x in 0..16 {
            if !solid[y * 16 + x] {
                continue;
            }
            if along(x, y) > 0.6 {
                assert_eq!(depth[y * 16 + x], 1, "the blade is thick at ({x}, {y})");
            } else if along(x, y) < 0.3 {
                grip = grip.max(depth[y * 16 + x]);
            }
        }
    }
    assert!(grip >= 2, "the grip is a plate");
}

#[test]
fn a_stick_two_texels_wide_is_a_rod_two_deep_and_not_a_plank() {
    let image = shipped("plants/stick.png");
    let solid = mask(&image);
    let depth = depth_map(&solid, 16, 16, bulk_for("plants/stick.png"));
    let deepest = depth.iter().copied().max().unwrap_or(0);
    assert!((2..=3).contains(&deepest), "the stick is {deepest} deep");
}

#[test]
fn a_lump_is_deeper_in_its_middle_than_at_its_rim() {
    let image = shipped("food/raw_meat.png");
    let solid = mask(&image);
    let depth = depth_map(&solid, 16, 16, bulk_for("food/raw_meat.png"));
    // (7, 7) is in the middle of the steak, (1, 5) on its rim.
    assert!(depth[7 * 16 + 7] > depth[5 * 16 + 1], "{} against {}", depth[7 * 16 + 7], depth[5 * 16 + 1]);
    assert_eq!(depth[7 * 16 + 7], 5);
}

#[test]
fn sheets_bows_and_arrows_stay_plates() {
    for path in ["hide/leather.png", "hide/feather.png", "arms/bow.png", "arms/flint_arrow.png", "tools/sail.png", "tools/torch.png"] {
        assert_eq!(bulk_for(path), Bulk::Plate, "{path}");
    }
    // ...and a backslashed path from a Windows config is the same path.
    assert_eq!(bulk_for("pottery\\jug.png"), bulk_for("pottery/jug.png"));
}
