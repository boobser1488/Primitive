use super::*;
use primitive_shared::tracks::Shape;
use primitive_shared::types::{BLOCK_AIR, BLOCK_GRASS, BLOCK_SAND, BLOCK_SNOW_COVER, BLOCK_STONE};

fn world(x: i32, y: i32, _z: i32) -> Option<BlockId> {
    Some(match (x, y) {
        (0, 63) => BLOCK_SAND,
        (1, 63) => BLOCK_GRASS,
        (2, 63) => BLOCK_SAND,
        (2, 64) => BLOCK_STONE,
        (3, 63) => BLOCK_GRASS,
        (3, 64) => BLOCK_SNOW_COVER,
        _ => BLOCK_AIR,
    })
}

fn build(prints: &[Print]) -> (Vec<TrackVertex>, Vec<u32>) {
    let drawn: Vec<(Print, f32)> = prints.iter().map(|p| (*p, 10.0)).collect();
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    build_into(
        &drawn,
        glam::Vec3::new(0.0, 60.0, 0.0),
        world,
        &LightMap::new(),
        &FaceLayers::empty_for_test(),
        primitive_shared::wrap::Wrap::default(),
        &mut vertices,
        &mut indices,
    );
    (vertices, indices)
}

fn at(x: i32, y: i32, foot: u8) -> Print {
    Print::at((f64::from(x) + 0.5, 0.5), y, (0.0, -1.0), Shape::Bare, 0.36, foot, 10.0)
}

#[test]
fn a_print_on_sand_lies_flat_on_its_top_and_one_on_turf_or_under_stone_is_not_drawn() {
    let (vertices, indices) = build(&[at(0, 63, 0), at(1, 63, 0), at(2, 63, 0)]);
    assert_eq!((vertices.len(), indices.len()), (4, 6), "only the open sand's print is drawn");
    for v in &vertices {
        assert!((v.position[1] - 4.0).abs() < 1e-5, "a corner at {:?}, not on the sand's top", v.position);
    }
    let xs: Vec<f32> = vertices.iter().map(|v| v.position[0]).collect();
    let spread = xs.iter().cloned().fold(f32::MIN, f32::max) - xs.iter().cloned().fold(f32::MAX, f32::min);
    assert!((spread - 0.36).abs() < 0.01, "a print 0.36 across was {spread}");
}

#[test]
fn a_print_on_a_snow_cover_lies_on_the_cover() {
    let (vertices, _) = build(&[at(3, 64, 0)]);
    assert_eq!(vertices.len(), 4);
    assert!(vertices.iter().all(|v| (v.position[1] - 4.0).abs() < 1e-5));
}

#[test]
fn two_feet_on_the_same_patch_leave_one_visible_print() {
    let (v, _) = build(&[at(0, 63, 1), at(0, 63, 0)]);
    assert_eq!(v.len(), 4);
    assert_eq!(v[0].axes, build(&[at(0, 63, 1)]).0[0].axes);
}

#[test]
fn a_right_foot_is_the_left_one_mirrored_and_both_point_the_way_they_went() {
    let (left, _) = build(&[at(0, 63, 0)]);
    let (right, _) = build(&[at(0, 63, 1)]);
    // Walking north (-z): the toe (v = 0) is to the north of the heel.
    let toe = left.iter().find(|v| v.uv == [0.0, 0.0]).expect("a corner at the toe");
    let heel = left.iter().find(|v| v.uv == [0.0, 1.0]).expect("a corner at the heel");
    assert!(toe.position[2] < heel.position[2], "the toe pointed back the way it came");
    assert_eq!(left[0].axes[2..], right[0].axes[2..], "the two feet ran different ways along the trail");
    assert_eq!(left[0].axes[0], -right[0].axes[0], "a right foot drawn unmirrored");
    // The left foot's picture starts on the walker's left -- the west.
    assert!(toe.position[0] < 0.5, "the left foot's left edge was east of its middle");
}

#[test]
fn a_print_carries_its_two_layers_and_how_plain_it_still_is() {
    let (vertices, _) = build(&[at(0, 63, 0)]);
    let (shade, normal) = FaceLayers::empty_for_test().track(Shape::Bare);
    assert_eq!(vertices[0].layers, shade | (normal << 16));
    assert_ne!(shade, normal);
    let plain = (vertices[0].look >> 8) & 255;
    let wanted = (primitive_shared::tracks::strength(10.0) * 255.0).round() as u32;
    assert_eq!(plain, wanted);
}

/// **A print at the lip of a drop lies on the ground, not over the air**,
/// and one at the edge of ground that goes on lies where it fell.
///
/// "След на краю блока может висеть в воздухе": a foot that came down at the
/// edge of the sand drew half its print out over the air beside the cell.
/// West of the sand here is air; east of it is turf, a whole top at the
/// same height.
#[test]
fn a_print_at_the_lip_of_a_drop_lies_on_its_ground_and_one_beside_level_ground_where_it_fell() {
    let edge = |x: f64| Print::at((x, 0.5), 63, (0.0, -1.0), Shape::Bare, 0.36, 0, 10.0);
    let (over_air, _) = build(&[edge(0.02)]);
    assert_eq!(over_air.len(), 4);
    let west = over_air.iter().map(|v| v.position[0]).fold(f32::MAX, f32::min);
    assert!(west >= -1e-4, "a print at the sand's west lip reaches {west} out over the air");
    let (beside_turf, _) = build(&[edge(0.98)]);
    let east = beside_turf.iter().map(|v| v.position[0]).fold(f32::MIN, f32::max);
    // A print is kept to a few hundredths (`Print::at`); moved, it would
    // stop at the cell's edge, 1.0.
    assert!(east > 1.1, "a print by level turf was moved in: its east edge is at {east}");
}
