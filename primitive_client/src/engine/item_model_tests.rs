use super::*;

fn shipped(path: &str) -> RgbaImage {
    let bytes = crate::embedded::texture(path).expect("a picture this build ships");
    image::load_from_memory(bytes).expect("a PNG").to_rgba8()
}

/// **A bow comes apart into a stave without its string, and a string
/// tied at the stave's ends**: the string is what is drawn back, so
/// the stave must not keep a straight copy of it, and the composite
/// bow's horn tips -- on the same diagonal -- must stay on the stave.
#[test]
fn a_bow_comes_apart_into_a_stave_without_its_string_tied_at_the_staves_ends() {
    for path in ["arms/bow.png", "arms/composite_bow.png"] {
        let image = shipped(path);
        let parts = BowParts::from_image(&image).expect("a bow with a string");
        let whole = ItemModel::from_image(&image);
        let n = image.width() as f32;
        // The string ran the diagonal; none of it is left on the stave.
        let on_stave = |x: f32, y: f32| {
            let p = [(x + 0.5) / n - 0.5, 0.5 - (y + 0.5) / n];
            parts.stave.quads.iter().any(|q| {
                let (lo, hi) = q.corners.iter().fold(([f32::MAX; 2], [f32::MIN; 2]), |(lo, hi), c| {
                    ([lo[0].min(c[0]), lo[1].min(c[1])], [hi[0].max(c[0]), hi[1].max(c[1])])
                });
                q.corners.iter().all(|c| c[2] == q.corners[0][2])
                    && p[0] > lo[0] && p[0] < hi[0] && p[1] > lo[1] && p[1] < hi[1]
            })
        };
        for x in 5..=10 {
            assert!(!on_stave(x as f32, n - 1.0 - x as f32), "{path}: the string at column {x} is still on the stave");
        }
        assert!(parts.stave.quads.len() < whole.quads.len(), "{path}: nothing was taken off the stave");
        // Tied at the ends of the diagonal, a stave's width from the
        // corners, and kept on the stave.
        let [upper, lower] = parts.nocks;
        assert!(upper[0] > 0.25 && upper[1] > 0.25, "{path}: the upper nock is at {upper:?}");
        assert!(lower[0] < -0.25 && lower[1] < -0.25, "{path}: the lower nock is at {lower:?}");
        for nock in [upper, lower] {
            let (x, y) = ((nock[0] + 0.5) * n - 0.5, (0.5 - nock[1]) * n - 0.5);
            assert!(on_stave(x, y), "{path}: the nock at {nock:?} is not on the stave");
        }
        assert!(parts.belly > 0.2 && parts.belly < 0.45, "{path}: the stave stands {} off the string", parts.belly);
        assert_eq!(parts.string.quads.len(), 6, "{path}: the string is not one texel");
    }
}

/// **The string goes back with the draw, from both nocks to one point,
/// and the arrow on it points at the stave**: the geometry of a drawn
/// bow is where it says it is, before any of it is turned into a hand.
#[test]
fn a_drawn_string_runs_from_both_nocks_to_the_fingers_and_the_arrow_points_past_the_stave() {
    let parts = BowParts::from_image(&shipped("arms/bow.png")).unwrap();
    let arrow = ItemModel::from_image(&shipped("arms/flint_arrow.png"));
    let reach = |pull: f32| {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        parts.append_drawn(Mat4::IDENTITY, pull, 0, Some((&arrow, 1, 0.9, 1.0)), 15, 0, &mut vertices, &mut indices);
        vertices
    };
    let belly = Vec3::new(BOW_BELLY_AXIS[0], BOW_BELLY_AXIS[1], 0.0);
    let back = |vertices: &[ItemVertex]| vertices.iter().map(|v| -Vec3::from(v.position).dot(belly)).fold(f32::MIN, f32::max);
    let at_rest = reach(0.0);
    let drawn = reach(0.5);
    assert!(back(&drawn) > back(&at_rest) + 0.45, "a full draw took the string back {} from {}", back(&drawn), back(&at_rest));
    // The arrow's point is past the back of the stave at a full draw.
    let ahead = drawn.iter().filter(|v| v.packed >> 16 == 1).map(|v| Vec3::from(v.position).dot(belly)).fold(f32::MIN, f32::max);
    assert!(ahead > parts.belly, "the drawn arrow's point is {ahead} out, behind the stave at {}", parts.belly);
    let point = parts.nock_point(0.5);
    assert!((point - parts.string_middle()).length() > 0.49, "the fingers are at {point}");
}

/// **At every stage of a draw the string is two whole lengths, each from
/// its own nock to the fingers, and the arrow's nock is on the fingers**:
/// the string never stops short of a tip or of the hand, and every corner
/// of it reads one point of the picture so no level of the picture's mips
/// can thin it into dashes -- "сломана тетива и стрелы".
#[test]
fn the_string_runs_tip_to_fingers_and_the_arrow_sits_on_it_at_every_stage_of_a_draw() {
    let arrow = ItemModel::from_image(&shipped("arms/flint_arrow.png"));
    let belly = Vec3::new(BOW_BELLY_AXIS[0], BOW_BELLY_AXIS[1], 0.0);
    for path in ["arms/bow.png", "arms/composite_bow.png"] {
        let parts = BowParts::from_image(&shipped(path)).unwrap();
        let stave = parts.stave.quads.len() * 4;
        for pull in [0.0, 0.05, 0.125, 0.25, 0.375, 0.5] {
            let (mut vertices, mut indices) = (Vec::new(), Vec::new());
            parts.append_drawn(Mat4::IDENTITY, pull, 0, Some((&arrow, 1, 0.9, 1.0)), 15, 0, &mut vertices, &mut indices);
            let fingers = parts.nock_point(pull);
            let cords = &vertices[stave..stave + 2 * parts.string.quads.len() * 4];
            for (cord, nock) in cords.chunks(cords.len() / 2).zip(parts.nocks) {
                let nock = Vec3::new(nock[0], nock[1], 0.0);
                if (fingers - nock).length() < 1e-4 {
                    continue;
                }
                let along = (fingers - nock).normalize();
                let (low, high) = cord.iter().map(|v| Vec3::from(v.position).dot(along)).fold((f32::MAX, f32::MIN), |(l, h), d| (l.min(d), h.max(d)));
                assert!((low - nock.dot(along)).abs() < 1e-3, "{path} at {pull}: the string stops {} short of its nock", low - nock.dot(along));
                assert!((high - fingers.dot(along)).abs() < 1e-3, "{path} at {pull}: the string stops {} short of the fingers", fingers.dot(along) - high);
                let across = cord.iter().map(|v| (Vec3::from(v.position) - nock - along * (Vec3::from(v.position) - nock).dot(along)).length()).fold(0.0f32, f32::max);
                assert!(across < parts.texel, "{path} at {pull}: the string is {across} off the line from nock to fingers");
                assert!(cord.iter().all(|v| v.uv == cord[0].uv), "{path} at {pull}: the string reads more than one point of its picture");
            }
            // The arrow: its tail on the fingers, its length out along the
            // belly from them.
            let shaft: Vec<Vec3> = vertices.iter().filter(|v| v.packed >> 16 == 1).map(|v| Vec3::from(v.position)).collect();
            assert!(!shaft.is_empty(), "{path} at {pull}: no arrow on the string");
            let tail = shaft.iter().map(|p| p.dot(belly)).fold(f32::MAX, f32::min);
            assert!((tail - fingers.dot(belly)).abs() < 0.02, "{path} at {pull}: the arrow's nock is {} off the string", tail - fingers.dot(belly));
            let side = shaft.iter().map(|p| (p.truncate() - fingers.truncate()).perp_dot(belly.truncate()).abs()).fold(0.0f32, f32::max);
            assert!(side < 0.1, "{path} at {pull}: the arrow wanders {side} off the line of the draw");
        }
    }
}

fn mask(rows: &[&str]) -> (Vec<bool>, usize, usize) {
    let height = rows.len();
    let width = rows[0].len();
    let mut solid = Vec::with_capacity(width * height);
    for row in rows {
        assert_eq!(row.len(), width, "ragged mask");
        solid.extend(row.chars().map(|c| c == '#'));
    }
    (solid, width, height)
}

fn model(rows: &[&str]) -> ItemModel {
    let (solid, width, height) = mask(rows);
    ItemModel::from_mask(&solid, width, height)
}

#[test]
fn an_empty_sprite_has_no_shape() {
    let m = model(&["....", "....", "....", "...."]);
    assert!(m.quads.is_empty(), "empty texture produced geometry");
}

#[test]
fn a_full_square_is_a_box() {
    // Six faces and not one more: the two plates each merge to a
    // single rectangle, and each of the four edges is one run.
    let m = model(&["####", "####", "####", "####"]);
    assert_eq!(m.quads.len(), 6, "a solid sprite should be a plain box");
}

#[test]
fn merging_beats_one_box_per_texel() {
    // The whole reason the greedy sweep is here. Sixteen texels as
    // separate boxes would be 96 quads.
    let m = model(&["####", "####", "####", "####"]);
    assert!(m.quads.len() < 16, "no merging happened at all");
}

#[test]
fn a_hole_gets_a_rim_of_its_own() {
    // Interior edges matter as much as the silhouette: without them
    // you see through the plate into nothing.
    let solid = model(&["####", "#..#", "#..#", "####"]);
    let full = model(&["####", "####", "####", "####"]);
    assert!(
        solid.quads.len() > full.quads.len(),
        "a ring produced no more geometry than a solid square"
    );
}

#[test]
fn every_quad_stays_inside_the_sprite() {
    let m = model(&[".##.", "####", ".##.", "..#."]);
    assert!(!m.quads.is_empty());
    for quad in &m.quads {
        for corner in &quad.corners {
            assert!((-0.5..=0.5).contains(&corner[0]), "x {} left the sprite", corner[0]);
            assert!((-0.5..=0.5).contains(&corner[1]), "y {} left the sprite", corner[1]);
            assert!(corner[2].abs() <= THICKNESS, "z {} is thicker than the plate", corner[2]);
        }
        for uv in &quad.uv {
            assert!((0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]));
        }
    }
}

#[test]
fn every_quad_of_a_model_is_wound_to_face_out_of_the_shape() {
    // The winding is the only thing that says which way a rectangle
    // points -- `append_transformed` reads it and nothing else -- so
    // a strip wound inwards is lit as its own opposite. Because the
    // item pipeline does not cull, nothing disappears to give that
    // away; the top and bottom rims were upside down for exactly
    // that reason, and only the shading showed it.
    //
    // Checked against the mask the model was cut from rather than
    // against a table of expected faces: step half a texel out of a
    // rim along its own normal and you must leave the shape, step
    // half a texel in and you must still be inside it. That holds
    // for a hole in the middle of a sprite as well as for its
    // outline, which a "points away from the centre" test does not.
    let rows = [".##.", "####", "#..#", "..#."];
    let (solid, width, height) = mask(&rows);
    let m = ItemModel::from_mask(&solid, width, height);
    assert!(!m.quads.is_empty());
    let at = |x: f32, y: f32| {
        // Local space back to texels: x runs right, y runs *up*,
        // and image rows run down. See `to_local`.
        let tx = ((x + 0.5) * width as f32).floor();
        let ty = ((0.5 - y) * height as f32).floor();
        if tx < 0.0 || ty < 0.0 || tx >= width as f32 || ty >= height as f32 {
            return false; // off the picture counts as empty
        }
        solid[ty as usize * width + tx as usize]
    };
    for (index, quad) in m.quads.iter().enumerate() {
        let [a, b, c, d] = quad.corners.map(Vec3::from_array);
        let n = (b - a).cross(c - b).normalize();
        let middle = (a + b + c + d) * 0.25;
        if n.z.abs() > 0.5 {
            // A plate: the one at the front of the slab faces
            // front, the one at the back faces back.
            assert_eq!(
                n.z > 0.0,
                middle.z > 0.0,
                "quad {index} is a plate at z {} wound towards {n}",
                middle.z
            );
            continue;
        }
        // A rim, half a texel either side of the edge it stands on.
        let step = Vec3::new(n.x * 0.5 / width as f32, n.y * 0.5 / height as f32, 0.0);
        let inner = middle - step;
        let outer = middle + step;
        assert!(
            at(inner.x, inner.y),
            "quad {index} at {middle} is wound towards {n}, and behind it is empty"
        );
        assert!(
            !at(outer.x, outer.y),
            "quad {index} at {middle} is wound towards {n}, which is into the shape"
        );
    }
}

#[test]
fn a_sprite_running_to_the_edge_still_has_sides() {
    // Off the picture counts as empty, or a stroke touching the
    // border would have an open end.
    let m = model(&["##", "##"]);
    // Two plates plus four rims.
    assert_eq!(m.quads.len(), 6);
}

#[test]
fn one_lone_texel_is_a_complete_little_box() {
    let m = model(&["....", ".#..", "....", "...."]);
    assert_eq!(m.quads.len(), 6, "a single texel should be closed on all sides");
}

#[test]
fn a_drawn_sprite_costs_tens_of_quads_rather_than_hundreds() {
    // A diagonal stroke across a 16x16 tile: the shape most item
    // textures actually are. Per-texel boxes would be ~200 quads.
    let mut rows = Vec::new();
    for y in 0..16u32 {
        let mut row = String::new();
        for x in 0..16u32 {
            row.push(if x.abs_diff(y) <= 1 { '#' } else { '.' });
        }
        rows.push(row);
    }
    let refs: Vec<&str> = rows.iter().map(|r| r.as_str()).collect();
    let m = model(&refs);
    assert!(
        m.quads.len() < 120,
        "a simple stroke came to {} quads",
        m.quads.len()
    );
    assert!(m.quads.len() > 8, "a stroke needs more than a plate");
}

#[test]
fn the_two_plates_face_opposite_ways() {
    // Read back out of the light word, which is where the shader
    // reads it: the plates are the first two quads emitted, and
    // untransformed they must come out +Z and -Z. A plate lit as
    // its own reverse is the sprite equivalent of a box drawn
    // inside out.
    let m = model(&["##", "##"]);
    let (mut v, mut i) = (Vec::new(), Vec::new());
    m.append(&mut v, &mut i, [0.0, 0.0, 0.0], 1.0, 0.0, 0, 15, 0);
    assert_eq!(faces_of(&v)[0..2], [4, 5], "the plates are not back to back");
}

#[test]
fn appending_places_the_model_where_it_is_told() {
    let m = model(&["##", "##"]);
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    m.append(&mut vertices, &mut indices, [10.0, 20.0, 30.0], 0.5, 0.0, 7, 15, 0);
    assert_eq!(indices.len(), m.triangles() * 3);
    for vertex in &vertices {
        assert!((vertex.position[0] - 10.0).abs() <= 0.3);
        assert!((vertex.position[1] - 20.0).abs() <= 0.3);
        assert!((vertex.position[2] - 30.0).abs() <= 0.3);
        assert_eq!(vertex.packed >> 16, 7, "the texture layer was lost");
    }
}

#[test]
fn a_quarter_turn_of_yaw_sends_x_to_z() {
    // `append` is a wrapper around `append_transformed` now, and the
    // one thing that wrapper can get wrong is the sign of the
    // rotation -- glam turns about +Y where the hand-written loop
    // this replaced turned about -Y. Nothing crashes if it is
    // flipped; every dropped item simply spins backwards, which is
    // exactly the kind of thing nobody notices for a month.
    let m = model(&["##", "##"]);
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    m.append(
        &mut vertices,
        &mut indices,
        [0.0, 0.0, 0.0],
        2.0,
        std::f32::consts::FRAC_PI_2,
        0,
        15,
        0,
    );
    // The corner that sat at +x before the turn is now at +z.
    let far_z = vertices
        .iter()
        .map(|v| v.position[2])
        .fold(f32::MIN, f32::max);
    assert!(far_z > 0.9, "a quarter turn did not carry +x round to +z");
    let far_x = vertices
        .iter()
        .map(|v| v.position[0])
        .fold(f32::MIN, f32::max);
    assert!(far_x < 0.2, "the model is still facing the way it started");
}

/// Face order is the mesher's: 0 +Y, 1 -Y, 2 +X, 3 -X, 4 +Z, 5 -Z.
const NORMALS: [Vec3; 6] = [
    Vec3::new(0.0, 1.0, 0.0),
    Vec3::new(0.0, -1.0, 0.0),
    Vec3::new(1.0, 0.0, 0.0),
    Vec3::new(-1.0, 0.0, 0.0),
    Vec3::new(0.0, 0.0, 1.0),
    Vec3::new(0.0, 0.0, -1.0),
];

/// The face index every emitted quad is carrying, read back out of
/// the light word the way the shader reads it.
fn faces_of(vertices: &[ItemVertex]) -> Vec<u8> {
    vertices
        .chunks_exact(4)
        .map(|quad| ((quad[0].packed >> 10) & 7) as u8)
        .collect()
}

#[test]
fn every_face_of_a_turned_item_carries_the_direction_it_actually_points() {
    // **The bug this is here for.** The face index is what the
    // shader turns into a normal and a lambert term, and it used to
    // be written straight out of the model -- before the transform
    // that turns the thing. A dropped item spins, so every one of
    // them was lit by which side of the plate you were looking at
    // rather than by where it pointed: front plate a fixed 0.55 of
    // the sun, back plate a fixed 0.35, and no change at all as the
    // item came round. The same fault as the animal whose shading
    // was welded to its body.
    //
    // Checked against the *emitted geometry*, not against a table of
    // what the rotation ought to do -- the winding is what the GPU
    // reads, and arithmetic verified by its own arithmetic proves
    // nothing.
    let m = model(&[".##.", "####", "#..#", "..#."]);
    for eighth in 0..8 {
        let yaw = eighth as f32 * std::f32::consts::TAU / 8.0;
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        m.append(&mut vertices, &mut indices, [3.0, 4.0, 5.0], 0.4, yaw, 0, 15, 0);
        for quad in vertices.chunks_exact(4) {
            let corners: Vec<Vec3> =
                quad.iter().map(|v| Vec3::from_array(v.position)).collect();
            let wound = (corners[1] - corners[0]).cross(corners[2] - corners[1]);
            let claimed = NORMALS[((quad[0].packed >> 10) & 7) as usize];
            assert!(
                wound.normalize().dot(claimed) > 0.7,
                "at yaw {yaw} a quad wound towards {wound} says it faces {claimed}"
            );
        }
    }
}

#[test]
fn turning_an_item_a_quarter_turn_changes_which_way_its_faces_point() {
    // The other half of the same property, and the one a table of
    // model-space indices would still pass: the faces have to
    // actually *move*. An item whose shading never changes as it
    // spins is the plastic look the whole renderer is written
    // against, and it is invisible in a single frame.
    let m = model(&["##", "##"]);
    let build = |yaw: f32| {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        m.append(&mut v, &mut i, [0.0, 0.0, 0.0], 1.0, yaw, 0, 15, 0);
        faces_of(&v)
    };
    let straight = build(0.0);
    let quarter = build(std::f32::consts::FRAC_PI_2);
    assert_ne!(
        straight, quarter,
        "a quarter turn left every face pointing where it did"
    );
    // By emission order, which is exact: the two plates first, then
    // the left, right, top and bottom rims. The plates start out
    // facing ±Z and the side rims ±X; a quarter turn swaps those
    // two pairs over, and the top and bottom rims do not move at
    // all, because the spin is about Y.
    assert_eq!(straight, vec![4, 5, 3, 2, 0, 1]);
    assert_eq!(quarter[4..], [0, 1], "the spin moved the top or the bottom");
    assert!(
        matches!(quarter[0..2], [2, 3] | [3, 2]),
        "the plates ended up facing {:?} rather than along x",
        &quarter[0..2]
    );
    assert!(
        matches!(quarter[2..4], [4, 5] | [5, 4]),
        "the side rims ended up facing {:?} rather than along z",
        &quarter[2..4]
    );
}

#[test]
fn the_foot_of_a_model_is_the_lowest_texel_the_artist_drew() {
    // What a caller needs to stand a sprite on the ground. A picture
    // drawn to the bottom edge of its tile and one drawn in the
    // middle of it are different objects to place, and the
    // difference is the margin -- not anything about the thing.
    let to_the_edge = model(&["....", "....", ".##.", ".##."]);
    let floating = model(&["....", ".##.", ".##.", "...."]);
    assert!((to_the_edge.foot() - -0.5).abs() < 1e-6, "{}", to_the_edge.foot());
    assert!((floating.foot() - -0.25).abs() < 1e-6, "{}", floating.foot());
    // ...and they are the same size, which is the other half of why
    // one scale for both is wrong.
    assert_eq!(to_the_edge.silhouette(), floating.silhouette());
}

#[test]
fn the_vertex_is_the_size_the_pipeline_expects() {
    assert_eq!(std::mem::size_of::<ItemVertex>(), 24);
}

/// "Двойная тетива": the drawn bow kept a dotted line of the painted string
/// along its stave beside the string drawn back to the fingers. The atlas
/// holds the sixteen-texel bow at thirty-two, each pixel of its string a
/// square of four on three diagonals, and the cut took only the middle one.
/// No texel of the string's colour may be left on the stave at any size the
/// atlas keeps a picture at.
#[test]
fn a_bow_cut_from_its_picture_keeps_none_of_its_string_at_any_size() {
    for file in ["arms/bow.png", "arms/composite_bow.png"] {
        let image = image::load_from_memory(crate::embedded::texture(file).expect("shipped")).expect("a PNG").to_rgba8();
        for size in [16u32, 32, 64] {
            let image = image::imageops::resize(&image, size, size, image::imageops::FilterType::Nearest);
            let parts = BowParts::from_image(&image).expect("a bow with a string");
            let n = size as usize;
            let strung = image.get_pixel(n as u32 / 2, n as u32 / 2 - 1).0;
            // Every texel of the stave model's flat faces, back in picture texels.
            let mut left = 0;
            for quad in &parts.stave.quads {
                let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
                for c in &quad.corners {
                    for a in 0..2 {
                        lo[a] = lo[a].min(c[a]);
                        hi[a] = hi[a].max(c[a]);
                    }
                }
                let to_texel = |v: f32| ((v + 0.5) * n as f32).round() as i64;
                for tx in to_texel(lo[0])..to_texel(hi[0]) {
                    for ty in to_texel(lo[1])..to_texel(hi[1]) {
                        let (x, y) = (tx as u32, (n as i64 - 1 - ty) as u32);
                        if x < size && y < size && (x + y) as i64 - (n as i64 - 1) <= 2 && (x + y) as i64 - (n as i64 - 1) >= -2 && image.get_pixel(x, y).0 == strung {
                            left += 1;
                        }
                    }
                }
            }
            assert_eq!(left, 0, "{file} at {size}: {left} texels of the string are still on the stave");
        }
    }
}
