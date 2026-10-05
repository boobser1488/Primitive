use super::*;
use primitive_shared::raft::Body;

fn riggings() -> Vec<Rigging> {
    let wind = |toward: f32| Wind { toward, strength: 0.8 };
    vec![
        Rigging { sail: true, angle: 0.0, wind: wind(0.0), stroke: None, hurt: None },
        Rigging { sail: true, angle: 0.9, wind: wind(2.5), stroke: Some(1.0), hurt: None },
        Rigging { sail: false, angle: -1.1, wind: wind(-1.0), stroke: Some(4.0), hurt: Some(0.5) },
    ]
}

/// The sail's face, in the world, as the model draws it.
fn drawn_normal(yaw: f32, rigging: &Rigging) -> Vec3 {
    let sail = pieces(yaw, rigging)
        .into_iter()
        .find(|p| p.material == Material::Hide && p.half.y > 0.5)
        .expect("a sail");
    (heading(yaw) * sail.turn * Vec3::X).normalize()
}

#[test]
fn every_face_of_the_raft_is_wound_outward_and_lit_as_the_way_it_faces() {
    // The two faults `flatcraft-model-winding` records for the drying
    // rack, asked of every box of a raft at headings that are not quarter
    // turns: a face wound inside out (the near side culled, the far side
    // drawn through it), and a face lit as the way it faced before it was
    // turned.
    let layers = FaceLayers::empty_for_test();
    for rigging in riggings() {
        for yaw in [0.0f32, 0.7, 2.0, 4.4] {
            let body = Body::at_rest(10.0, 5.0, -3.0, yaw);
            let (mut vertices, mut indices) = (Vec::new(), Vec::new());
            build(&body, &rigging, Vec3::ZERO, &layers, (15, 0), &mut vertices, &mut indices);
            let boxes = pieces(yaw, &rigging);
            assert_eq!(vertices.len(), boxes.len() * 24);
            let heading = heading(yaw);
            for (b, piece) in boxes.iter().enumerate() {
                let centre = Vec3::new(body.x as f32, body.y, body.z as f32) + heading * piece.centre;
                for face in 0..6 {
                    let quad = &vertices[b * 24 + face * 4..b * 24 + face * 4 + 4];
                    let p: Vec<Vec3> = quad.iter().map(|v| Vec3::from(v.position)).collect();
                    let wound = (p[1] - p[0]).cross(p[2] - p[0]);
                    let middle = (p[0] + p[1] + p[2] + p[3]) * 0.25;
                    assert!(
                        wound.dot(middle - centre) > 0.0,
                        "face {face} of box {b} ({:?}) is wound inward at yaw {yaw}",
                        piece.material
                    );
                    assert_eq!(
                        nearest_face(wound.normalize()),
                        nearest_face(heading * piece.turn * FACE_NORMALS[face]),
                        "face {face} of box {b} is lit as another direction at yaw {yaw}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_deck_the_model_draws_is_the_deck_a_player_stands_on() {
    let rigging = riggings()[0];
    let floor: Vec<Piece> = pieces(0.0, &rigging)
        .into_iter()
        .filter(|p| matches!(p.material, Material::Planks | Material::Log))
        .collect();
    let highest = floor.iter().map(|p| p.centre.y + p.half.y).fold(f32::MIN, f32::max);
    assert!((highest - raft::FREEBOARD).abs() < 1e-5, "the planks' top is {highest}, not the deck");
    for piece in &floor {
        assert!(piece.centre.x.abs() + piece.half.x <= raft::HALF_LENGTH + 1e-4, "{piece:?} overhangs the bow");
        assert!(piece.centre.z.abs() + piece.half.z <= raft::HALF_WIDTH + 1e-4, "{piece:?} overhangs the side");
        assert!(piece.centre.y - piece.half.y >= -raft::DRAFT, "{piece:?} is deeper than the hull draws");
    }
}

#[test]
fn the_sail_is_drawn_facing_the_way_the_rules_push_the_raft() {
    // **The dial must not lie.** The angle the player braces the yard to
    // is the angle the wind is measured against (`Body::sail_normal`),
    // and it is also the angle this model turns the sail by. They were
    // two numbers once -- the yard squared itself to the wind while the
    // rules knew nothing about a yard -- and the whole of the trim being
    // a decision is that what you see is what is pulling.
    for yaw in [0.0f32, 0.7, 2.0, 4.4] {
        for step in -6..=6 {
            let angle = step as f32 / 6.0 * raft::SAIL_MAX_ANGLE;
            let rigging = Rigging { sail: true, angle, ..riggings()[0] };
            let mut body = Body::at_rest(0.0, 0.0, 0.0, yaw);
            body.sail_angle = angle;
            let (nx, nz) = body.sail_normal();
            let drawn = drawn_normal(yaw, &rigging);
            assert!(
                (drawn.x - nx).abs() < 1e-4 && (drawn.z - nz).abs() < 1e-4,
                "at yaw {yaw} and angle {angle} the sail is drawn facing {drawn} and pushes along ({nx}, {nz})"
            );
        }
    }
}

#[test]
fn the_sail_bellies_downwind_and_is_taken_aback_by_a_head_wind() {
    let sheet = |wind_toward: f32| {
        let rigging = Rigging { sail: true, angle: 0.0, wind: Wind { toward: wind_toward, strength: 1.0 }, stroke: None, hurt: None };
        let boxes = pieces(0.0, &rigging);
        let yard = boxes.iter().find(|p| p.material == Material::Pole && p.half.z > 0.9).expect("a yard");
        let sail = boxes.iter().find(|p| p.material == Material::Hide && p.half.y > 0.5).expect("a sail");
        // How far the sail stands off the yard, along the raft.
        (sail.centre - yard.centre).x
    };
    assert!(sheet(0.0) > 0.1, "a wind from astern did not belly the sail forward");
    assert!(sheet(std::f32::consts::PI) < 0.0, "a head wind bellied the sail forward");
    let furled = pieces(0.0, &Rigging { sail: false, ..riggings()[0] });
    assert!(!furled.iter().any(|p| p.material == Material::Hide && p.half.y > 0.5), "a furled sail is still hoisted");
}

#[test]
fn a_click_at_the_rigging_meets_every_corner_of_the_yard_and_the_sail_at_every_trim() {
    let (centre, half) = rig_box();
    for sail in [true, false] {
        // Every angle the yard can be braced to, and every wind that
        // could be leaning on it there: what can be clicked has to be
        // what is drawn, and both now move it.
        for step in 0..24 {
            let toward = step as f32 / 24.0 * std::f32::consts::TAU;
            let angle = (step as f32 / 23.0 * 2.0 - 1.0) * raft::SAIL_MAX_ANGLE;
            let rigging = Rigging { sail, angle, wind: Wind { toward, strength: 1.0 }, stroke: None, hurt: None };
            let rig: Vec<Piece> = pieces(0.0, &rigging)
                .into_iter()
                .filter(|p| p.centre.y > raft::FREEBOARD + 0.5)
                .filter(|p| p.material == Material::Hide || (p.material == Material::Pole && p.half.z > 0.9))
                .collect();
            assert_eq!(rig.len(), 2, "not a yard and a sail at wind {toward}, trim {angle}");
            for piece in rig {
                for corner in 0..8 {
                    let sign = |bit: usize| if (corner >> bit) & 1 == 1 { 1.0 } else { -1.0 };
                    let local = piece.centre + piece.turn * (piece.half * Vec3::new(sign(0), sign(1), sign(2)));
                    assert!(
                        (local - centre).abs().cmple(half + Vec3::splat(1e-4)).all(),
                        "a corner of the {:?} at {local} is outside what a click meets, wind {toward}, trim {angle}",
                        piece.material
                    );
                }
            }
        }
    }
}

#[test]
fn oars_nobody_is_pulling_lie_aboard_and_pulled_oars_put_their_blades_in_the_water() {
    let blades = |stroke: Option<f32>| -> Vec<f32> {
        let rigging = Rigging { stroke, ..riggings()[0] };
        pieces(0.0, &rigging)
            .iter()
            .filter(|p| p.material == Material::Board)
            .map(|p| p.centre.y)
            .collect()
    };
    for y in blades(None) {
        assert!(y > 0.0, "a shipped oar's blade is under the water at {y}");
    }
    for phase in [0.0f32, 1.5, 3.0, 4.5] {
        for y in blades(Some(phase)) {
            assert!(y < 0.1, "a pulled oar's blade is in the air at {y}, phase {phase}");
        }
    }
}
