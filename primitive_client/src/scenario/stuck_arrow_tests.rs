//! Arrows in an animal, played: shot into a deer, carried while it runs,
//! taken down with it as it dies and left in its carcass -- on the body that
//! is drawn at every frame of it.
//!
//! The owner's two: «стрелы попадая в животное могут висеть в воздухе», and
//! «когда животное со стрелой умирает оно падает и стрелы телепортируются а
//! не движутся с ним». Both were the same fault seen twice: the arrow was
//! drawn where the server's snapshot put it -- the server's middle of the
//! animal and its facing, the point turned rigidly with them -- and the
//! animal is drawn by this client, its facing eased, its head nodding,
//! lying, rolling over as it dies. The old drawing is measured beside the
//! new on the same frames: see
//! `the_arrows_in_a_deer_ride_its_body_running_falling_and_lying_dead`.

use super::combat_tests::{aim_for, an_archer, lumps_of};
use super::*;
use primitive_shared::animals::Species;
use primitive_shared::arms;

/// How far outside the drawn body the length of an arrow that went in may
/// be, in blocks: a texel and a hair. The bite is `archery::BITES_IN` past
/// where it met the body, so that length of the shaft is in the animal --
/// through a leg or an ear its point comes out the far side, which is an
/// arrow through it and not one in the air -- and some of it has to touch a
/// drawn box.
const TOLERANCE: f32 = 1.0 / 16.0 + 0.01;

/// How far from the drawn body the bitten length of `arrow` is, at the
/// nearest of five points along it, against `boxes` (each eight corners, as
/// `animal_model::drawn_boxes` gives them).
fn off_the_body(arrow: &crate::logic::entities::SeenArrow, boxes: &[[DVec3; 8]]) -> f32 {
    let shaft = arrow.velocity.normalize_or_zero().as_dvec3();
    (0..=4)
        .map(|n| arrow.at - shaft * (f64::from(primitive_shared::archery::BITES_IN) * f64::from(n) / 4.0))
        .map(|point| {
            boxes
                .iter()
                .map(|b| crate::logic::animal_model::outside_box(&b.map(|c| (c - point).as_vec3()), glam::Vec3::ZERO))
                .fold(f32::INFINITY, f32::min)
        })
        .fold(f32::INFINITY, f32::min)
}

/// The boxes of the carcass in the cell `cell`, as the mesher draws it
/// (`animal_model::fallen_quads`): each part's six faces taken back to the
/// box they close, which a carcass -- lying along a quarter, rolled a
/// quarter -- has square to the world.
fn carcass_boxes(s: &Scenario, cell: (i32, i32, i32)) -> Option<Vec<[DVec3; 8]>> {
    let id = s.server().block_at(cell.0, cell.1, cell.2)?;
    let species = Species::of_carcass(id)?;
    let yaw = crate::logic::animal_model::lying_yaw(id, cell.0, cell.1, cell.2);
    let ground = glam::Vec3::new(cell.0 as f32 + 0.5, cell.1 as f32, cell.2 as f32 + 0.5);
    let mut quads = Vec::new();
    crate::logic::animal_model::fallen_quads(species, primitive_shared::animals::butchering_stage(id), ground, yaw, &mut quads);
    Some(
        quads
            .chunks(6)
            .map(|faces| {
                let points = faces.iter().flatten().map(|p| glam::Vec3::from_array(*p));
                let lo = points.clone().fold(glam::Vec3::splat(f32::MAX), glam::Vec3::min).as_dvec3();
                let hi = points.fold(glam::Vec3::splat(f32::MIN), glam::Vec3::max).as_dvec3();
                std::array::from_fn(|bits| {
                    DVec3::new(
                        if bits & 1 == 0 { lo.x } else { hi.x },
                        if bits & 2 == 0 { lo.y } else { hi.y },
                        if bits & 4 == 0 { lo.z } else { hi.z },
                    )
                })
            })
            .collect(),
    )
}

/// The arrows the server's snapshots put on screen, not this player's own
/// shot still flying ahead of them.
fn theirs(s: &Scenario) -> Vec<crate::logic::entities::SeenArrow> {
    s.sim.arrows_seen().into_iter().filter(|a| a.stuck && !a.own).collect()
}

/// **The arrows in a deer stay in the body that is drawn**, from the frame
/// they go in: while it bolts and turns with its head nodding, through every
/// frame of its death fall, and in its carcass after -- never more than a
/// texel off a drawn box. One shot into its head, a second loosed at its
/// flank as it goes (which may miss a running deer, or kill it), and a death
/// three seconds on if the arrows have not done it.
///
/// The old drawing -- where the snapshot puts the arrow -- is measured on
/// the same frames and printed beside the new (`Entities::arrows_as_sent`):
/// on the run this was written from, an arrow in the head was 0.47 of a
/// block off the drawn deer while it lived and 0.75 through its fall (the
/// arrow standing where the deer had stood while the body rolled away from
/// under it), against nought for the arrow put on its part.
#[test]
fn the_arrows_in_a_deer_ride_its_body_running_falling_and_lying_dead() {
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    s.server().console_command("/weather clear");
    an_archer(&mut s, arms::BLOCK_FLINT_ARROW, 8);
    let (x0, z) = FIELD;
    s.face(0.0);
    let lumps = primitive_shared::flesh::lumps(Species::Deer).expect("a deer's body");
    let lump_at = |s: &Scenario, deer, pick: fn(&primitive_shared::flesh::Lump) -> f32| {
        let pose = s.server().animal_pose(deer).expect("the deer stands");
        lumps_of(&pose)
            .into_iter()
            .zip(lumps.iter())
            .max_by(|a, b| pick(a.1).total_cmp(&pick(b.1)))
            .map(|((x, y, z), _)| DVec3::new(x, y, z))
            .expect("a deer with a body")
    };
    // **A fresh deer for every arrow that breaks.** A flint head breaks in
    // flesh on the server's own roll (`Arrows::breaks`), seeded from the
    // clock, and a deer that took a broken arrow is running: one run in five
    // ended here with nothing in the deer. A broken shot's deer is taken out
    // of the way -- far off, and dead, so its flight raises nobody -- and
    // the next stands where it stood.
    let mut deer = None;
    for _ in 0..4 {
        s.press_use(true);
        s.seconds(1.0);
        let fresh = s
            .server()
            .spawn_animal(Species::Deer, (x0 as f32 + 6.5, GROUND as f32 + 1.0, z as f32 + 0.5))
            .expect("a deer");
        // Its right flank to the archer: the flank a carcass lies with up
        // (`flesh::in_carcass`), so what goes in stays in.
        s.server().face_animal(fresh, std::f32::consts::FRAC_PI_2);
        s.frames(2);
        // The foremost box: the head -- the part that nods, goes down to the
        // grass, and is turned on the neck.
        s.look_at(aim_for(&s, fresh, lump_at(&s, fresh, |l| l.at[0])));
        s.frame();
        s.press_use(false);
        s.frames(2);
        if s.until(2.0, |s| !theirs(s).is_empty()) {
            deer = Some(fresh);
            break;
        }
        s.server().put_animal(fresh, (f64::from(x0) - 60.0, f64::from(GROUND) + 1.0, f64::from(z)));
        s.server().kill_animal(fresh);
    }
    let deer = deer.expect("four arrows at a deer's head and none stopped in it");
    let mut worst: Vec<(&str, f32, usize)> = Vec::new();
    // ...and the old drawing, the snapshot's place, on the same frames: not
    // held to anything, written out beside the new so the two are one run.
    let mut sent: Vec<(&str, f32)> = Vec::new();
    let mut measure = |s: &Scenario, phase: &'static str, boxes: &[[DVec3; 8]]| {
        for arrow in s.sim.arrows_as_sent() {
            let off = off_the_body(&arrow, boxes);
            match sent.iter_mut().find(|w| w.0 == phase) {
                Some(w) => w.1 = w.1.max(off),
                None => sent.push((phase, off)),
            }
        }
        for arrow in theirs(s) {
            let off = off_the_body(&arrow, boxes);
            match worst.iter_mut().find(|w| w.0 == phase) {
                Some(w) => {
                    w.1 = w.1.max(off);
                    w.2 += 1;
                }
                None => worst.push((phase, off, 1)),
            }
            assert!(
                off <= TOLERANCE,
                "an arrow {phase} is {off:.3} of a block off the deer's drawn body: {arrow:?}"
            );
        }
    };
    // **A picture from beside the deer**, wherever it has run to: the eye
    // put three blocks off its middle on the archer's side and a little up
    // for the one frame the picture is taken, and given back after -- the
    // archer stays where the shots were made from.
    let mut aim = None;
    let photograph = |s: &mut Scenario, aim: &mut Option<DVec3>, name: &str| {
        if let Some(boxes) = s.sim.animal_boxes(deer) {
            *aim = Some(boxes.iter().flatten().fold(DVec3::ZERO, |a, &c| a + c) / (boxes.len() * 8) as f64);
        }
        let Some(middle) = *aim else { return };
        let (position, yaw, pitch) = (s.camera.position, s.camera.yaw, s.camera.pitch);
        let away = (s.player.eye_position() - middle) * DVec3::new(1.0, 0.0, 1.0);
        let eye = middle + away.normalize_or_zero() * 3.0 + DVec3::Y * 1.2;
        let dir = (middle - eye).as_vec3().normalize();
        s.camera.position = eye;
        s.camera.yaw = dir.z.atan2(dir.x);
        s.camera.pitch = dir.y.asin();
        s.shot_live(name);
        (s.camera.position, s.camera.yaw, s.camera.pitch) = (position, yaw, pitch);
    };

    // Every frame from the first arrow in: dazed, then bolting, turning
    // and nodding -- a second arrow drawn and loosed at its body on the way,
    // which may kill it -- and, three seconds on, killed if it is not dead
    // yet; then every frame of the fall, from the death to the block. Dead
    // is when the server has no living deer and this client is still
    // drawing one.
    let (mut ran, mut fell, mut cell) = (0, 0, None);
    for frame in 0..(180 + ((primitive_shared::protocol::DEATH_FALL_SECONDS + 1.0) * 60.0) as u32) {
        let alive = s.server().animal_pose(deer).is_some();
        match frame {
            0 => s.press_use(true),
            54 if alive => s.look_at(aim_for(&s, deer, lump_at(&s, deer, |l| l.half[0] * l.half[1] * l.half[2]))),
            55 => s.press_use(false),
            180 if alive => s.server().kill_animal(deer),
            _ => {}
        }
        s.frame();
        let dying = s.server().animal_pose(deer).is_none();
        match s.sim.animal_boxes(deer) {
            Some(boxes) if !dying => {
                measure(&s, "alive", &boxes);
                ran += 1;
                if ran % 15 == 1 {
                    photograph(&mut s, &mut aim, &format!("stuck_arrows/alive_{ran:03}"));
                }
            }
            Some(boxes) => {
                measure(&s, "falling", &boxes);
                if fell % 3 == 0 {
                    photograph(&mut s, &mut aim, &format!("stuck_arrows/fall_{:03}", fell / 3));
                }
                fell += 1;
            }
            None => {
                // The body is gone and the carcass is laid: the arrows are in
                // the block's cell now, and measured against what the mesher
                // draws there. A cell round each arrow, not its own: a deer
                // lies longer than its cell, and an arrow in its head is in
                // the next one along.
                let laid = theirs(&s).into_iter().find_map(|a| {
                    let (x, y, z) = (a.at.x.floor() as i32, a.at.y.floor() as i32, a.at.z.floor() as i32);
                    (0..27).map(|n| (x + n % 3 - 1, y + n / 3 % 3 - 1, z + n / 9 - 1)).find(|&c| carcass_boxes(&s, c).is_some())
                });
                if laid.is_some() {
                    cell = laid;
                    break;
                }
            }
        }
    }
    let arrows = theirs(&s).len();
    assert!(arrows >= 1, "no arrow went into the deer's carcass");
    assert!(fell > 20, "the deer's fall lasted {fell} frames");
    assert!(ran > 20, "the deer was alive with an arrow in it for {ran} frames");
    let cell = cell.unwrap_or_else(|| panic!("the deer never became a carcass with an arrow in it: {:?}", s.server().arrows()));
    // Lying dead: a second of the carcass.
    for frame in 0..60 {
        s.frame();
        let boxes = carcass_boxes(&s, cell).expect("the carcass is gone");
        measure(&s, "in the carcass", &boxes);
        if frame == 30 {
            photograph(&mut s, &mut aim, "stuck_arrows/carcass");
        }
    }
    assert_eq!(theirs(&s).len(), arrows, "an arrow fell out of the deer as it went down: {:?}", s.server().arrows());
    println!("[stuck arrows] worst off the body, in blocks, by phase (frames x arrows): {worst:?}");
    println!("[stuck arrows] drawn where the snapshot puts them, as before: {sent:?}");
}
