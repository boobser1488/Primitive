use super::*;
use primitive_shared::types::ALL_BLOCK_IDS;

/// Every item file built in, read: its row's name and its parts.
fn every_item() -> Vec<(&'static str, &'static PartsModel)> {
    crate::logic::models::item_rows()
        .map(|row| (row, crate::logic::models::item(row).expect("listed, so read")))
        .collect()
}

/// A model built with a layer for every picture: the shape, for the tests
/// that ask about nothing else.
fn shape(parts: &PartsModel) -> ItemModel {
    parts.build(|_| Some(1), |_| true).expect("every picture has a layer")
}

fn block_of(row: &str) -> primitive_shared::types::BlockId {
    ALL_BLOCK_IDS.iter().find(|(_, name)| *name == row).map(|&(id, _)| id).unwrap_or_else(|| panic!("{row} is no row"))
}

#[test]
fn at_least_forty_items_are_built_of_parts_and_each_is_a_row_of_the_block_table() {
    let rows: Vec<&str> = every_item().iter().map(|(row, _)| *row).collect();
    for row in &rows {
        block_of(row);
    }
    assert!(rows.len() >= 40, "{} items have a model of parts: {rows:?}", rows.len());
}

#[test]
fn every_item_file_reads_and_has_boxes() {
    for (path, text) in crate::embedded::MODELS.iter().filter(|(p, _)| p.starts_with(FOLDER)) {
        let parts = Document::parse(text).and_then(|doc| parts_of(&doc)).unwrap_or_else(|e| panic!("{path}: {e}"));
        assert!(!parts.boxes.is_empty(), "{path} is empty");
        assert!(!shape(&parts).quads.is_empty(), "{path} draws nothing");
    }
}

/// **Closed, and wound outward**: the faces' area vectors add to nothing (no
/// hole), and the volume the divergence theorem reads off the quads is the
/// boxes' own -- positive, so every face points out. A box wound inside out
/// takes its volume off instead of adding it.
#[test]
fn every_item_model_is_a_closed_surface_facing_outward() {
    for (row, parts) in every_item() {
        let model = shape(parts);
        let mut area = Vec3::ZERO;
        let mut volume = 0.0f32;
        for quad in &model.quads {
            let c = quad.corners.map(Vec3::from);
            for (a, b, d) in [(c[0], c[1], c[2]), (c[0], c[2], c[3])] {
                let cross = (b - a).cross(d - a);
                area += cross * 0.5;
                volume += a.dot(cross) / 6.0;
            }
        }
        let boxes: f32 = parts
            .boxes
            .iter()
            .map(|b| (0..3).map(|a| (b.to[a] - b.from[a]) / 16.0).product::<f32>())
            .sum();
        assert!(area.length() < 1e-5, "{row} has a hole: its faces add to {area}");
        assert!((volume - boxes).abs() < boxes * 1e-3 + 1e-7, "{row} encloses {volume} where its boxes are {boxes}: a box is wound inside out");
    }
}

#[test]
fn every_haft_and_every_spear_is_gripped_inside_its_handle() {
    use crate::logic::player_model::Grip;
    for (row, parts) in every_item() {
        let grip = Grip::of(block_of(row), true);
        let held_by_a_handle = matches!(grip, Grip::Haft | Grip::Spear);
        if held_by_a_handle || parts.boxes.iter().any(|b| b.handle) {
            assert!(parts.grip.is_some(), "{row} has no `grip` locator");
            assert!(parts.grip_in_handle(), "{row}'s grip {:?} is in no box of its `handle` group", parts.grip);
        }
    }
}

#[test]
fn no_item_model_costs_more_than_three_hundred_triangles() {
    for (row, parts) in every_item() {
        let triangles = shape(parts).triangles();
        assert!(triangles <= 300, "{row} is {triangles} triangles");
    }
}

/// Every picture a part wears is one the atlas already loads, and the piece
/// of it under every face is opaque -- a face on a transparent margin is a
/// hole the item pass draws as whatever colour the margin bled to.
#[test]
fn every_face_wears_opaque_texels_of_a_picture_the_atlas_already_has() {
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/textures"));
    let toml = std::fs::read_to_string(dir.join("blocks.toml")).expect("blocks.toml");
    let in_atlas = |path: &str| {
        crate::engine::texture::EXTRA_TEXTURES.contains(&path) || toml.contains(&format!("\"{path}\""))
    };
    let mut pictures: std::collections::HashMap<String, image::RgbaImage> = Default::default();
    for (row, parts) in every_item() {
        for part in &parts.boxes {
            for face in &part.faces {
                assert!(in_atlas(&face.texture), "{row}: \"{}\" wears {}, which the atlas does not load", part.name, face.texture);
                let picture = pictures
                    .entry(face.texture.clone())
                    .or_insert_with(|| image::open(dir.join(&face.texture)).expect("a picture").to_rgba8());
                let scale = picture.width() as f32 / 16.0;
                let [a, b, c, d] = face.uv;
                let (x0, x1) = (a.min(c), a.max(c));
                let (y0, y1) = (b.min(d), b.max(d));
                // The texels the face covers: a sliver of one counts.
                let (px0, px1) = ((x0 * scale).floor() as u32, ((x1 * scale).ceil() as u32).max((x0 * scale).floor() as u32 + 1));
                let (py0, py1) = ((y0 * scale).floor() as u32, ((y1 * scale).ceil() as u32).max((y0 * scale).floor() as u32 + 1));
                for y in py0..py1.min(picture.height()) {
                    for x in px0..px1.min(picture.width()) {
                        assert!(
                            picture.get_pixel(x, y).0[3] >= 128,
                            "{row}: \"{}\" wears a transparent texel ({x}, {y}) of {}",
                            part.name,
                            face.texture
                        );
                    }
                }
            }
        }
    }
}

/// The haft runs up the picture's diagonal and the head is at its top
/// right: what every pose tuned on the icons expects (`item_parts`).
#[test]
fn a_tools_handle_runs_from_the_bottom_left_of_its_picture_to_the_top_right() {
    for (row, parts) in every_item() {
        let Some(grip) = parts.grip else { continue };
        let model = shape(parts);
        let (low, high) = model.drawn_box();
        let middle = Vec3::new((low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0, 0.0);
        let block = block_of(row);
        let long = (high[0] - low[0]).min(high[1] - low[1]) > 0.5;
        // A bow is held by the middle of its stave, which is the middle.
        if long && !primitive_shared::arms::is_bow(block) {
            assert!(grip.x < middle.x && grip.y < middle.y, "{row}'s grip {grip} is not below and left of its middle {middle}");
        }
    }
}

/// **Two metres, a thin haft, and a head of its own**: every spear is drawn
/// `throwing::SPEAR_LENGTH` long (`item_model::spear_scale` of its model), its
/// haft one to two sixteenths of a block across at that size -- a haft a hand
/// closes round, not a pole -- and no two of the five the same shape: a
/// knapped leaf lashed on, a bone point bound with sinew, and three cast
/// heads on sockets, told apart by their outline and not only by colour.
#[test]
fn every_spear_is_two_blocks_long_with_a_thin_haft_and_a_head_of_its_own() {
    let spears = ["flint_spear", "bone_spear", "copper_spear", "bronze_spear", "iron_spear"];
    let mut outlines = Vec::new();
    for row in spears {
        let parts = crate::logic::models::item(row).unwrap_or_else(|| panic!("{row} has no model"));
        let model = shape(parts);
        let scale = crate::engine::item_model::spear_scale(&model);
        let length = model.diagonal_length() * scale;
        assert!((length - primitive_shared::throwing::SPEAR_LENGTH).abs() < 1e-3, "{row} is drawn {length} blocks long");
        // The model's own texels are a sixteenth of its frame.
        let haft = parts.boxes.iter().find(|b| b.name == "haft").unwrap_or_else(|| panic!("{row} has no haft"));
        for axis in [0, 2] {
            let across = (haft.to[axis] - haft.from[axis]) / 16.0 * scale * 16.0;
            assert!((1.0..=2.0).contains(&across), "{row}'s haft is {across} sixteenths of a block across");
        }
        // A spear is longer than its holder is tall, by a hand.
        assert!(length > primitive_shared::geometry::PLAYER_HEIGHT, "{row} is shorter than a person");
        let mut outline: Vec<(i32, i32, i32)> = parts
            .boxes
            .iter()
            .filter(|b| b.name != "haft")
            .map(|b| (((b.to[0] - b.from[0]) * 100.0) as i32, (b.from[1] * 100.0) as i32, (b.to[1] * 100.0) as i32))
            .collect();
        outline.sort_unstable();
        outlines.push((row, outline));
    }
    for (i, (a, one)) in outlines.iter().enumerate() {
        for (b, other) in &outlines[i + 1..] {
            assert_ne!(one, other, "{a} and {b} have the same head");
        }
    }
}
