//! **A grouse put up and chased, and the bodies animals leave**, met on foot.
//!
//! "Птицы падают, тормозят в воздухе, крылья машут неправильно, летают
//! слишком медленно и слишком низко, их можно поймать рукой" and "некоторые
//! туши висят над землёй, и коллизия у них странная": both played the way a
//! player meets them -- walking up on a bird in a field and running after it
//! swinging, and walking up to what a kill left and into it, onto it and
//! clicking at it.
//!
//! `PRIMITIVE_SCENARIO_SHOTS` writes what the player saw: the grouse from the
//! moment it went up, and each carcass from the side and from above with the
//! box it is walked into (yellow) and outlined by (green) drawn over it, and
//! in red the box every carcass had before, the cell's slab.

use super::*;
use primitive_shared::animals::Species;
use primitive_shared::protocol::{Attitude, EntityKind, EntityState};
use primitive_shared::types as t;

/// Where this client has an animal, and what its body is doing.
fn seen(s: &Scenario, id: primitive_shared::protocol::EntityId) -> Option<(DVec3, Attitude)> {
    match s.entities.get(&id) {
        Some(EntityState { kind: EntityKind::Animal { attitude, .. }, x, y, z, .. }) => Some((DVec3::new(*x, *y, *z), *attitude)),
        _ => None,
    }
}

/// A picture from `from` at `at`, the player left where they stand, the bird as
/// this client is drawing it this frame (`Scenario::shot_live`).
fn photograph(s: &mut Scenario, from: DVec3, at: DVec3, name: &str) {
    let kept = (s.camera.position, s.camera.yaw, s.camera.pitch);
    let dir = (at - from).as_vec3().normalize();
    s.camera.position = from;
    s.camera.yaw = dir.z.atan2(dir.x);
    s.camera.pitch = dir.y.asin();
    s.shot_live(name);
    (s.camera.position, s.camera.yaw, s.camera.pitch) = kept;
}

/// **A grouse that has seen you go up is gone.** A player walks at one across
/// the field -- in front of it, where it sees them coming -- until it goes up,
/// then sprints after it, turning to keep it dead ahead, and from the moment
/// it has been in the air three quarters of a second throws a punch four times
/// a second for the rest of six. The server takes every punch it is sent and
/// measures it as it measures any blow (`Animals::strike`): not one of them may
/// land. (The burst itself, the first instant off the ground, is the one moment
/// a hand that has crept up to its feet may have it -- the server's
/// `a_bird_in_the_air_cannot_be_run_down_and_struck` holds that line.) And what went up was a flight, seen from the ground: over
/// the trees (`logic::animals::FLIGHT_HEIGHT`), faster than the player runs,
/// with its wings out the whole time it was in the air -- never a folded bird
/// coming down.
#[test]
fn a_grouse_that_sees_you_coming_goes_up_over_the_trees_and_no_punch_reaches_it() {
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    s.server().hold_wild_spawning();
    let (x0, z) = FIELD;
    let ground = (GROUND + 1) as f32;
    let id = s.server().spawn_animal(Species::Fowl, (x0 as f32 + 16.5, ground, z as f32 + 0.5)).expect("no room for a grouse");
    // Facing the way the player will come from: its eyes are on them.
    s.server().face_animal(id, std::f32::consts::PI);
    s.stand_at(feet_on(x0, z));
    s.face(0.0);
    s.seconds(1.0);
    s.hold(Action::Forward);
    let flushed = s.until(8.0, |s| seen(s, id).is_some_and(|(_, attitude)| attitude == Attitude::Flying));
    assert!(flushed, "the grouse never went up with a player walking at it");
    let from = s.feet();
    let (went, _) = seen(&s, id).expect("the grouse");
    println!("[birds] it went up with the player {:.1} blocks off", (went - from).length());
    s.hold(Action::Sprint);
    let mut peak = 0.0f64;
    let mut fastest = 0.0f64;
    // Measured over half a second: a position heard a snapshot at a time
    // steps, and a frame's step over a frame's time is not a speed.
    let mut track: Vec<DVec3> = Vec::new();
    let mut folded_in_the_air = 0;
    let mut aloft_frames = 0;
    for frame in 0..360 {
        let Some((at, attitude)) = seen(&s, id) else { break };
        let ahead = at - s.feet();
        s.face((ahead.z as f32).atan2(ahead.x as f32));
        let height = at.y - f64::from(ground);
        if height > 0.5 {
            aloft_frames += 1;
        }
        if aloft_frames >= 45 && frame % 15 == 0 {
            s.send(ClientMessage::AttackEntity { target: id });
        }
        peak = peak.max(height);
        track.push(at);
        if track.len() > 30 {
            let before = track[track.len() - 31];
            fastest = fastest.max((at - before).with_y(0.0).length() * 2.0);
        }
        if height > 1.0 && attitude != Attitude::Flying {
            folded_in_the_air += 1;
        }
        if [10, 30, 60, 120].contains(&frame) {
            let eye = s.placed_eye();
            photograph(&mut s, eye, at, &format!("birds/grouse_{:03}", frame));
        }
        s.frames(1);
    }
    s.release_all();
    s.seconds(0.5);
    assert!(s.server().animal_position(id).is_some(), "a punch brought the grouse down out of the air");
    println!("[birds] peak {peak:.1} blocks over the field, fastest {fastest:.1} blocks a second");
    assert!(peak > 7.0, "the grouse only went {peak:.1} blocks up");
    assert!(fastest > f64::from(primitive_shared::animals::NOMINAL_SPRINT_SPEED) * 1.5, "the grouse only flew at {fastest:.1}");
    assert_eq!(folded_in_the_air, 0, "the grouse was in the air with its wings folded for {folded_in_the_air} frames");
}

/// A carcass a kill left at `cell`, as `s` sees it: the box it is walked into
/// (`geometry::for_each_block_box`) and the one it is outlined and aimed by.
fn carcass_boxes(s: &Scenario, cell: (i32, i32, i32)) -> (super::corpse_tests::Aabb, super::corpse_tests::Aabb) {
    let block = s.block(cell).expect("the carcass's chunk");
    let near = |dx: i32, dy: i32, dz: i32| s.block((cell.0 + dx, cell.1 + dy, cell.2 + dz)).unwrap_or(t::BLOCK_AIR);
    let mut boxes = Vec::new();
    primitive_shared::geometry::for_each_block_box(block, cell.0, cell.1, cell.2, near, |min, max| boxes.push((min, max)));
    assert_eq!(boxes.len(), 1, "a carcass is {} boxes", boxes.len());
    let outline = primitive_shared::geometry::block_box_for_aim_near(block, cell.0, cell.1, cell.2, false, near).expect("a carcass cannot be aimed at");
    (boxes[0], outline)
}

/// **A carcass lies on the ground, and its box is the animal.** Four animals
/// killed on the field -- a grouse, a deer, a beaver and a ewe -- each
/// turned between two quarters as it fell, and then, for each carcass: the
/// animal drawn on it lies on the grass (its lowest point a hair over it, not
/// a hand), fills the box it is outlined by and stays inside it, and the box
/// it is walked into is that footprint at no more than a step's height. Then
/// a player walks into the deer from its head end along its length: stepped
/// up onto it where its head is drawn, stood on, walked off -- never inside
/// it, never corrected by the server -- and a click at its head, out over the
/// next cell, is a click at the carcass.
#[test]
fn a_carcass_lies_on_the_grass_and_is_walked_into_stood_on_and_clicked_where_it_is_drawn() {
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    s.server().hold_wild_spawning();
    let (x0, _) = FIELD;
    let g = GROUND + 1;
    s.stand_at(feet_on(x0 - 6, 8));
    s.seconds(1.0);
    // Bare earth: a tuft beside a carcass would be measured as part of it,
    // and the meadow's blades drawn over it would hide it in the pictures.
    s.fill((x0 - 3, g, 1), (x0 + 3, g, 15), t::BLOCK_AIR);
    s.fill((x0 - 3, g - 1, 1), (x0 + 3, g - 1, 15), t::BLOCK_DIRT);
    let animals = [(Species::Fowl, 2), (Species::Deer, 6), (Species::Beaver, 10), (Species::Sheep, 13)];
    let mut cells = Vec::new();
    for (species, z) in animals {
        let id = s.server().spawn_animal(species, (x0 as f32 + 0.5, g as f32, z as f32 + 0.5)).expect("no room");
        // Between the quarters, so a carcass laid at the yaw it died at would
        // lie across two cells' diagonals.
        s.server().face_animal(id, 0.7);
        s.server().kill_animal(id);
        // Where it came to rest: the cell it fell in, which is the one it
        // was put down in unless it took a step first.
        let found = |s: &Scenario| {
            (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| (x0 + dx, g, z + dz))).find(|&c| s.block(c).is_some_and(t::is_carcass))
        };
        assert!(s.until(6.0, |s| found(s).is_some()), "the {} left no carcass", species.name());
        cells.push((species, found(&s).expect("a carcass")));
    }
    for &(species, cell) in &cells {
        let block = s.block(cell).expect("carcass");
        assert!(primitive_shared::carcass::is_laid(block), "the {} carcass was not laid along its cell", species.name());
        assert_eq!(primitive_shared::carcass::quarter_of(block), 0, "the {} fell facing 0.7 and lies {}", species.name(), primitive_shared::carcass::quarter_of(block));
        let (collider, outline) = carcass_boxes(&s, cell);
        let (lo, hi) = s.drawn_bounds((cell.0 - 2, cell.1, cell.2 - 2), (cell.0 + 2, cell.1, cell.2 + 2)).expect("no carcass drawn");
        let said = format!("the {} is drawn over {lo:?}..{hi:?}, outlined at {outline:?}, walked into at {collider:?}", species.name());
        assert!(lo[1] - g as f32 <= 0.03, "it hangs {:.3} over the grass: {said}", lo[1] - g as f32);
        for axis in 0..3 {
            assert!(lo[axis] >= outline.0[axis] - 0.05 && hi[axis] <= outline.1[axis] + 0.05, "it is drawn out of its box: {said}");
            assert!(lo[axis] <= outline.0[axis] + 0.1 && hi[axis] >= outline.1[axis] - 0.1, "its box is bigger than it is: {said}");
        }
        assert!(
            (collider.0[0] - outline.0[0]).abs() < 1e-4 && (collider.1[2] - outline.1[2]).abs() < 1e-4,
            "it is walked into somewhere it is not outlined: {said}"
        );
        assert!(collider.1[1] - g as f32 <= primitive_shared::geometry::PLAYER_STEP_HEIGHT, "it is a wall: {said}");
        pictures(&mut s, species, cell);
    }

    // The deer, walked into from its head end along its length.
    let (_, deer) = cells[1];
    let (collider, outline) = carcass_boxes(&s, deer);
    let middle_z = f64::from(collider.0[2] + collider.1[2]) * 0.5;
    s.stand_at((f64::from(outline.1[0]) + 2.0, f64::from(g), middle_z));
    s.face(std::f32::consts::PI);
    s.seconds(0.3);
    // A click at its head, out over the cell beside its own.
    let head = DVec3::new(f64::from(outline.1[0]) - 0.15, f64::from(outline.0[1] + outline.1[1]) * 0.5, middle_z);
    assert!(head.x > f64::from(deer.0 + 1), "the deer's head is not out of its cell: {head:?}");
    s.look_at(head);
    assert_eq!(
        s.aimed().map(|(c, _)| c),
        Some(deer),
        "a click at the deer's head ({head:?}, its box {outline:?}, from {:?}) went past it; carcasses known: {:?}",
        s.camera.position,
        s.chunks.carcass_figures().collect::<Vec<_>>()
    );
    s.face(std::f32::consts::PI);
    s.hold(Action::Forward);
    let top = collider.1[1];
    let mut stood = f32::MIN;
    let mut went_up_at: Option<f64> = None;
    s.until(6.0, |s| {
        let feet = s.feet();
        let over = feet.z as f32 + 0.3 > collider.0[2] && (feet.z as f32) - 0.3 < collider.1[2] && feet.x as f32 - 0.3 < collider.1[0] && feet.x as f32 + 0.3 > collider.0[0];
        if over {
            assert!(feet.y as f32 > top - 0.02, "walking over the deer the player is inside it at {feet:?} ({collider:?})");
            if s.player.grounded {
                stood = stood.max(feet.y as f32);
            }
        }
        if went_up_at.is_none() && feet.y > f64::from(g) + 0.2 {
            went_up_at = Some(feet.x);
        }
        feet.x < f64::from(collider.0[0]) - 1.5
    });
    s.release_all();
    assert!((stood - top).abs() < 0.03, "the player never stood on the deer: highest {stood}, its top {top}");
    let went_up_at = went_up_at.expect("the player never stepped up onto the deer");
    assert!(
        (went_up_at - 0.3 - f64::from(collider.1[0])).abs() < 0.25,
        "the player stepped onto the deer at {went_up_at:.2}, its head ends at {}",
        collider.1[0]
    );
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

/// The carcass at `cell` from the side and from above, its boxes drawn over
/// it, when `PRIMITIVE_SCENARIO_SHOTS` is set: `туши/<species>.png`.
fn pictures(s: &mut Scenario, species: Species, cell: (i32, i32, i32)) {
    let Ok(dir) = std::env::var("PRIMITIVE_SCENARIO_SHOTS") else { return };
    let (collider, outline) = carcass_boxes(s, cell);
    let origin = glam::Vec3::new(cell.0 as f32, cell.1 as f32, cell.2 as f32);
    let middle = DVec3::new(f64::from(outline.0[0] + outline.1[0]) * 0.5, f64::from(cell.1), f64::from(outline.0[2] + outline.1[2]) * 0.5);
    let reach = f64::from((outline.1[0] - outline.0[0]).max(outline.1[2] - outline.0[2])).max(1.0);
    // What every carcass was walked into and outlined by before: the row's
    // slab, three eighths high, and the aim's whole cell six tenths high.
    let (x, y, z) = (cell.0 as f32, cell.1 as f32, cell.2 as f32);
    let old = ([x, y, z], [x + 1.0, y + if species == Species::Hare { 0.35 } else { 0.6 }, z + 1.0]);
    let kept = (s.camera.position, s.camera.yaw, s.camera.pitch);
    let mut row = Vec::new();
    for view in ["side", "above"] {
        let eye = if view == "side" { middle + DVec3::new(0.25 * reach, 0.55 * reach, -1.35 * reach) } else { middle + DVec3::new(0.0, 1.6 * reach, -0.01) };
        let to = middle + DVec3::new(0.0, 0.25, 0.0) - eye;
        s.camera.position = eye;
        s.camera.yaw = (to.z as f32).atan2(to.x as f32);
        s.camera.pitch = ((to.y / to.length()) as f32).asin();
        let Some(mut shot) = super::shots::render(s, &[]) else { return };
        super::corpse_tests::paint(s, origin, &mut shot, &[], &[], &[(old, [220, 40, 40]), (collider, [240, 200, 40]), (outline, [60, 220, 80])]);
        row.push(shot);
    }
    (s.camera.position, s.camera.yaw, s.camera.pitch) = kept;
    let (w, h) = (row[0].width(), row[0].height());
    let mut sheet = image::RgbaImage::new(w * 2 + 8, h);
    for (i, picture) in row.iter().enumerate() {
        image::imageops::replace(&mut sheet, picture, i64::from(i as u32 * (w + 8)), 0);
    }
    let path = std::path::Path::new(&dir).join(format!("туши/{}.png", species.name()));
    let _ = std::fs::create_dir_all(path.parent().expect("a folder"));
    sheet.save(&path).expect("write png");
    println!("[scenario] {}", path.display());
}
