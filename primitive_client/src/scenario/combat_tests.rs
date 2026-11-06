//! The fight, played: a bow drawn and let go on the use button and on the
//! glass, a shield held up with its key and its button, a blow at a head, a
//! leg and an arm, a thrust lost to a punch in its wind-up -- and two players
//! on one server who have to see the same blow land in the same place.
//!
//! Through the frame's own `frame::arms` and `frame::hands`, the server's own
//! arrows and anticheat, and nothing invented here: see the module note on
//! `scenario` for why a copy of the bow would be a bow the game does not have.

use super::*;
use primitive_shared::arms;
use primitive_shared::injury::Part;
use primitive_shared::types as t;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

/// The eye of a scenario's player, in the world.
fn eye(s: &Scenario) -> DVec3 {
    s.player.eye_position()
}

/// Holds the use button for `seconds`, then lets go: a draw and a loose.
fn draw_and_loose(s: &mut Scenario, seconds: f32) {
    s.press_use(true);
    s.seconds(seconds);
    s.press_use(false);
    s.frames(2);
}

/// The primary button held for `frames` frames, as a mouse held down.
fn swing(s: &mut Scenario, frames: u32) {
    s.input.mouse_grabbed = true;
    s.input.breaking = true;
    s.frames(frames);
    s.input.breaking = false;
}

/// Every `Struck` this client was sent: the part, whether the shield took it,
/// the daze.
fn blows_taken(s: &Scenario) -> Vec<(Part, bool, f32)> {
    s.heard
        .iter()
        .filter_map(|m| match m {
            ServerMessage::Struck { part, blocked, dazed, .. } => {
                Some((Part::from_index(usize::from(*part)).unwrap_or(Part::Torso), *blocked, *dazed))
            }
            _ => None,
        })
        .collect()
}

/// Every flinch this client saw on somebody else.
fn flinches_seen(s: &Scenario, of: primitive_shared::protocol::PlayerId) -> Vec<(Part, bool)> {
    s.heard
        .iter()
        .filter_map(|m| match m {
            ServerMessage::Flinch { player: Some(who), part, blocked, .. } if *who == of => {
                Some((Part::from_index(usize::from(*part)).unwrap_or(Part::Torso), *blocked))
            }
            _ => None,
        })
        .collect()
}

/// An archer on the field with a bow in hand and `arrows` of `arrow`.
pub(super) fn an_archer(s: &mut Scenario, arrow: t::BlockId, arrows: u32) {
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.give(arms::BLOCK_BOW, 1);
    s.give(arrow, arrows);
    s.select(arms::BLOCK_BOW);
}

#[test]
fn an_arrow_drawn_and_let_go_flies_an_arc_and_a_storm_carries_it_downwind() {
    let mut s = Scenario::new();
    an_archer(&mut s, arms::BLOCK_FLINT_ARROW, 4);
    let flight = |s: &mut Scenario, facing: f32| -> Vec<(f64, f64, f64)> {
        s.face(facing);
        s.camera.pitch = 0.15;
        s.frames(2);
        let before = s.inventory.count(arms::BLOCK_FLINT_ARROW);
        draw_and_loose(s, 1.1);
        assert!(s.until(1.0, |s| s.inventory.count(arms::BLOCK_FLINT_ARROW) < before), "the pack never gave up an arrow");
        // The server's arrow, sampled every frame while it flies.
        let mut path = Vec::new();
        for _ in 0..240 {
            s.frame();
            let flying: Vec<_> = s.server().arrows().into_iter().filter(|(_, _, stuck)| !stuck).collect();
            match flying.first() {
                Some((at, _, _)) => path.push(*at),
                None if !path.is_empty() => break,
                None => {}
            }
        }
        path
    };

    // A still morning: an arc -- up off a raised bow, then down, falling
    // faster the longer it flies.
    s.server().console_command("/weather clear");
    let calm_wind = primitive_shared::raft::wind(s.server().world_days(), s.server().weather());
    let across = calm_wind.toward + std::f32::consts::FRAC_PI_2;
    let path = flight(&mut s, across);
    assert!(path.len() > 10, "the arrow was seen in the air for {} frames", path.len());
    let top = path.iter().map(|p| p.1).fold(f64::MIN, f64::max);
    assert!(top > path[0].1 + 0.3, "an arrow loosed upward never rose");
    assert!(path.last().unwrap().1 < top - 0.5, "an arrow never came down");
    let start = path[0];
    let travelled = ((path.last().unwrap().0 - start.0).powi(2) + (path.last().unwrap().2 - start.2).powi(2)).sqrt();
    assert!(travelled > 12.0, "a full draw carried {travelled} blocks");

    // Sideways drift, measured across the line it was shot along, toward
    // where the wind blows.
    let drift = |path: &[(f64, f64, f64)], wind_toward: f32, shot: f32| {
        let end = path.last().unwrap();
        let (dx, dz) = (end.0 - path[0].0, end.2 - path[0].2);
        let (ws, wc) = wind_toward.sin_cos();
        let (ss, sc) = shot.sin_cos();
        // The part of the wind across the shot, and the shot's own sideways.
        let side = (f64::from(-ss), f64::from(sc));
        let wind_side = f64::from(wc) * side.0 + f64::from(ws) * side.1;
        (dx * side.0 + dz * side.1) * wind_side.signum()
    };
    let calm = drift(&path, calm_wind.toward, across);

    s.server().console_command("/weather storm");
    s.seconds(0.2);
    let storm_wind = primitive_shared::raft::wind(s.server().world_days(), s.server().weather());
    let across = storm_wind.toward + std::f32::consts::FRAC_PI_2;
    let path = flight(&mut s, across);
    let stormy = drift(&path, storm_wind.toward, across);
    assert!(stormy > 0.3, "a storm across the shot moved the arrow {stormy} blocks downwind");
    assert!(
        stormy > calm * f64::from(storm_wind.strength / calm_wind.strength.max(1e-3)) * 0.5 || stormy > calm + 0.2,
        "the storm carried it {stormy} and the calm {calm}"
    );
    no_corrections(&s);
}

#[test]
fn the_bow_button_on_the_glass_draws_and_looses_where_the_camera_looks() {
    let mut s = Scenario::new();
    an_archer(&mut s, arms::BLOCK_BONE_ARROW, 2);
    s.face(0.0);
    s.camera.pitch = 0.1;
    s.frames(2);
    // The thumb on BOW, held, and lifted -- no mouse at all.
    s.input.mouse_grabbed = false;
    s.thumbs.draw = true;
    s.seconds(0.6);
    assert!(s.arms.draw_power().is_some_and(|p| p > 0.4), "the bow button drew nothing: {:?}", s.arms.draw_power());
    s.thumbs.draw = false;
    s.frames(2);
    assert!(
        s.until(2.0, |s| !s.server().arrows().is_empty()),
        "the bow button was let go and no arrow flew"
    );
    let (_, velocity, _) = s.server().arrows()[0];
    assert!(velocity[0] > 0.0 && velocity[2].abs() < velocity[0] * 0.2, "the arrow flew {velocity:?}, not where the camera looked");
    no_corrections(&s);
}

#[test]
fn an_arrow_in_a_deers_leg_lames_it() {
    let mut s = Scenario::new();
    an_archer(&mut s, arms::BLOCK_FLINT_ARROW, 3);
    let (x0, z) = FIELD;
    // The string drawn first, and the deer put in front of it after: a deer
    // that watched a person draw a bow at it for a second would be over the
    // next hill, which is the whole point of the leg shot and no part of
    // testing it.
    s.face(0.0);
    s.press_use(true);
    s.seconds(1.0);
    let deer = s
        .server()
        .spawn_animal(primitive_shared::animals::Species::Deer, (x0 as f32 + 5.5, GROUND as f32 + 1.0, z as f32 + 0.5))
        .expect("a deer");
    // Side-on, its legs to the bow (`face_animal`), and aimed and loosed on
    // one frame: a leg is two sixteenths wide, and a deer that turned its
    // head or took a step between the aim and the loose took the arrow in
    // the flank, or not at all.
    s.server().face_animal(deer, std::f32::consts::FRAC_PI_2);
    s.frames(2);
    let pose = s.server().animal_pose(deer).expect("the deer stands");
    // **At a leg, not at the air between them**: an arrow goes into the
    // drawn body (`flesh`) now, and the middle of the hit box's bottom third
    // -- where this used to aim -- is under the deer's belly. The leg nearest
    // the archer, in the bottom third, where `hit::animal_part` says legs are.
    let eye = eye(&s);
    let leg = lumps_of(&pose)
        .into_iter()
        .filter(|&(_, up, _)| up < pose.centre.1 - f64::from(pose.half.1) * 0.4)
        .map(|(x, y, z)| DVec3::new(x, y, z))
        .min_by(|a, b| a.distance(eye).total_cmp(&b.distance(eye)))
        .expect("a deer with no legs");
    s.look_at(aim_for(&s, deer, leg));
    s.press_use(false);
    s.frames(2);
    let lamed = s.until(3.0, |s| s.server().animal_wounds(deer).is_some_and(|w| w.lame() > 0.2));
    assert!(lamed, "an arrow at a deer's legs left it walking: {:?}", s.server().animal_wounds(deer));
    no_corrections(&s);
}

/// The middle of every box of a living animal's body (`flesh::lumps`), in
/// the world, as the server stands it: its pose's middle, turned by its yaw,
/// at its size.
pub(super) fn lumps_of(pose: &primitive_server::logic::animals::Pose) -> Vec<(f64, f64, f64)> {
    let adult = pose.species.half_extents();
    let size = [pose.half.2 / adult.2, pose.half.1 / adult.1, pose.half.0 / adult.0];
    let (sin, cos) = pose.yaw.sin_cos();
    primitive_shared::flesh::lumps(pose.species)
        .unwrap_or(&[])
        .iter()
        .map(|lump| {
            let [along, up, across] = [0, 1, 2].map(|i| lump.at[i] / 16.0 * size[i]);
            (
                pose.centre.0 + f64::from(along * cos - across * sin),
                pose.centre.1 + f64::from(up),
                pose.centre.2 + f64::from(along * sin + across * cos),
            )
        })
        .collect()
}

/// Whether an arrow with its point at `point` and its shaft back along
/// `heading` is in the body of the animal standing as `pose`: the last third
/// of a block of the shaft goes through flesh.
///
/// **The shaft, not the point.** The point is `BITES_IN` past where the
/// arrow met the body -- through an ear, a tine or a leg thinner than that,
/// and out of the far side. An arrow through a deer's ear has its point in
/// the air, and is in the deer.
fn in_the_body(pose: &primitive_server::logic::animals::Pose, point: (f64, f64, f64), heading: [f32; 3]) -> bool {
    let length = f64::from(heading[0].hypot(heading[1]).hypot(heading[2])).max(1e-6);
    let back = 0.35 / length;
    let tail = (
        point.0 - f64::from(heading[0]) * back,
        point.1 - f64::from(heading[1]) * back,
        point.2 - f64::from(heading[2]) * back,
    );
    primitive_shared::flesh::meets(pose.species, tail, point, pose.centre, pose.yaw, pose.half).is_some()
}

/// Where to look to put a full draw's arrow into `target` on `animal`: the
/// flight the server will fly (`archery::Flight`, the bow's full speed, the
/// day's wind), tried at every lift a fiftieth of a block apart, and the
/// lift whose arrow meets the body nearest `target` taken. A scenario that
/// guessed at the drop shot under a deer's belly at twenty blocks; one that
/// took any lift that met the deer put a shot meant for its leg into its
/// flank above it.
pub(super) fn aim_for(s: &Scenario, animal: primitive_shared::protocol::EntityId, target: DVec3) -> DVec3 {
    use primitive_shared::archery::{Flight, Landed};
    let pose = s.server().animal_pose(animal).expect("the animal stands");
    let speed = arms::bow(arms::BLOCK_BOW).expect("a bow").speed;
    let wind = primitive_shared::raft::wind(s.server().world_days(), s.server().weather()).vector();
    let eye = eye(s);
    let meets = |lift: f64| {
        let to = target + DVec3::new(0.0, lift, 0.0) - eye;
        let mut flight = Flight::loose((eye.x, eye.y, eye.z), (to.x as f32, to.y as f32, to.z as f32), speed)?;
        match flight.fly(4.0, wind, |_, _, _| None, |from, to| {
            primitive_shared::flesh::meets(pose.species, from, to, pose.centre, pose.yaw, pose.half).map(|t| ((), t))
        }) {
            Some(Landed::Body { at, .. }) => Some((lift, DVec3::new(at.0, at.1, at.2).distance(target))),
            _ => None,
        }
    };
    let lift = (0..200)
        .filter_map(|n| meets(f64::from(n) * 0.02 - 0.5))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(0.0, |(lift, _)| lift);
    target + DVec3::new(0.0, lift, 0.0)
}

/// **A deer shot from out past its senses takes its herd with it, away from
/// the archer -- and the arrow stands in the deer, not in the air beside
/// it.** The owner's three: «можно расстрелять животное но стадо
/// проигнорирует», «стадо убегает на 50 метров и стоит ждёт», and «стрелы
/// висят в воздухе». Three deer grazing eighteen blocks off, past what a
/// deer sees of a person standing still; one shot in the body. The herd
/// has to be running inside a second and a half, all of it, and still be
/// putting ground between itself and the archer after six; the arrow, once
/// it stops, has to be in the deer's drawn body.
#[test]
fn a_deer_shot_from_out_of_its_sight_takes_its_herd_away_and_the_arrow_stands_in_it() {
    use primitive_shared::animals::Species;
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    s.server().console_command("/weather clear");
    an_archer(&mut s, arms::BLOCK_FLINT_ARROW, 3);
    let (x0, z) = FIELD;
    s.face(0.0);
    s.press_use(true);
    s.seconds(1.2);
    let herd: Vec<_> = [(18.5, 0.5), (21.5, 3.5), (20.5, -3.0)]
        .into_iter()
        .map(|(dx, dz)| {
            s.server()
                .spawn_animal(Species::Deer, (x0 as f32 + dx, GROUND as f32 + 1.0, z as f32 + dz))
                .expect("a deer")
        })
        .collect();
    let shot = herd[0];
    // Its flank to the bow: an arrow into a deer that has turned to face the
    // archer goes into its head, and a deer struck on the head stands dazed
    // (`wounds::DAZED_SECONDS`) -- which is a deer, and not this case.
    //
    // **And the rest of the herd grazing with their backs to the archer,
    // not facing wherever the server's dice put them.** A deer is spawned
    // at a heading drawn from the server's own generator, which is seeded
    // from the clock (`rng::Rng::from_clock`): one run in a dozen or so a
    // herd-mate stood nose to the archer, spent its first second coming
    // round (`GROUND_TURN_ACCEL`) and carrying on a step toward him while it
    // did, and was 1.9 blocks further off a second and a half after the shot
    // where the others were four. Broadside like the shot one was not enough
    // either: the quarter turn left one herd-mate, now and then, exactly
    // the two blocks off it had to beat. That is how a deer turns, and it is
    // not what this is about -- whether the alarm reaches the herd and sends
    // it off -- so the rest of the herd is already facing the way it will
    // run, as deer grazing away from a hunter they have not seen are.
    s.server().face_animal(shot, std::f32::consts::FRAC_PI_2);
    for &deer in &herd[1..] {
        s.server().face_animal(deer, 0.0);
    }
    s.frames(2);
    let pose = s.server().animal_pose(shot).expect("the deer stands");
    // The biggest box of it: the body.
    let body = lumps_of(&pose)
        .into_iter()
        .zip(primitive_shared::flesh::lumps(Species::Deer).expect("a deer's body").iter())
        .max_by(|a, b| {
            let volume = |l: &primitive_shared::flesh::Lump| l.half[0] * l.half[1] * l.half[2];
            volume(a.1).total_cmp(&volume(b.1))
        })
        .map(|((x, y, z), _)| DVec3::new(x, y, z))
        .expect("a deer with a body");
    let archer = s.feet();
    let off = |s: &Scenario, id| {
        s.server().animal_pose(id).map(|p| ((p.centre.0 - archer.x).powi(2) + (p.centre.2 - archer.z).powi(2)).sqrt())
    };
    let before: Vec<_> = herd.iter().map(|&id| off(&s, id).expect("a deer")).collect();
    // Aimed and loosed on one frame, as at the leg.
    s.look_at(aim_for(&s, shot, body));
    s.press_use(false);
    s.frames(2);
    let struck = s.until(3.0, |s| s.server().animal_health(shot).is_none_or(|h| h < Species::Deer.health()));
    assert!(struck, "the arrow never reached the deer");
    // Where the arrow stopped, against the deer as it stood that frame.
    let stopped = s.server().arrows().into_iter().find(|(_, _, stuck)| *stuck);
    if let (Some((at, heading, _)), Some(pose)) = (stopped, s.server().animal_pose(shot)) {
        assert!(in_the_body(&pose, at, heading), "the arrow stopped at {at:?}, in the air beside the deer at {:?}", pose.centre);
        s.look_at(DVec3::new(at.0, at.1, at.2));
        s.frame();
        s.shot("herd_arrows/the_arrow_in_the_deer");
    }
    s.seconds(1.5);
    let running: Vec<_> = herd.iter().map(|&id| off(&s, id).unwrap_or(f64::MAX)).collect();
    for (i, (&now, &was)) in running.iter().zip(&before).enumerate() {
        assert!(now > was + 2.0, "deer {i} was {was:.1} blocks off and is {now:.1} a second and a half after the shot");
    }
    s.look_at(DVec3::new(x0 as f64 + 24.0, GROUND as f64 + 1.5, z as f64));
    s.frame();
    s.shot("herd_arrows/the_herd_running");
    s.seconds(4.5);
    for (i, &id) in herd.iter().enumerate() {
        let now = off(&s, id).unwrap_or(f64::MAX);
        assert!(now > 40.0, "deer {i} stopped {now:.1} blocks from the archer six seconds after the shot");
    }
    no_corrections(&s);
}

#[test]
fn two_players_see_one_arrow_turned_by_a_shield_and_the_next_one_in_the_back() {
    let mut archer = Scenario::new();
    let mut target = archer.join("target");
    let (x0, z) = FIELD;
    target.stand_at(feet_on(x0 + 8, z));
    an_archer(&mut archer, arms::BLOCK_FLINT_ARROW, 6);
    target.give(arms::BLOCK_WOODEN_SHIELD, 1);
    // The target faces the archer and holds the shield up with its button.
    target.face(std::f32::consts::PI);
    target.thumbs.guard = true;
    target.frames(5);
    assert!(target.arms.is_guarding(), "the shield button raised nothing");
    let target_id = target.welcome.your_id;
    let chest = |t: &Scenario| DVec3::new(t.feet().x, t.feet().y + 1.2, t.feet().z);

    archer.look_at(chest(&target));
    archer.press_use(true);
    archer.until_both(&mut target, 1.0, |_, _| false);
    archer.press_use(false);
    let turned = archer.until_both(&mut target, 3.0, |_, t| !blows_taken(t).is_empty());
    assert!(turned, "an arrow at a raised shield reached nobody");
    let (_, blocked, _) = blows_taken(&target)[0];
    assert!(blocked, "the shield was up and facing the arrow and did not take it");
    assert!(
        archer.until_both(&mut target, 1.0, |a, _| !flinches_seen(a, target_id).is_empty()),
        "the archer never saw the arrow land"
    );
    assert!(flinches_seen(&archer, target_id)[0].1, "the archer saw a hit where the target felt a shield");

    // The target turns their back, shield still up: the next arrow goes in.
    target.face(0.0);
    target.frames(5);
    let health_before = target.health;
    archer.look_at(chest(&target));
    archer.press_use(true);
    archer.until_both(&mut target, 1.0, |_, _| false);
    archer.press_use(false);
    let hit = archer.until_both(&mut target, 3.0, |_, t| blows_taken(t).len() >= 2);
    assert!(hit, "the second arrow reached nobody");
    let (part, blocked, _) = blows_taken(&target)[1];
    assert!(!blocked, "a shield turned an arrow in the back");
    assert!(archer.until_both(&mut target, 2.0, |_, t| t.health < health_before), "an arrow in the back cost nothing");
    // ...and the archer saw it land where the target felt it.
    assert!(archer.until_both(&mut target, 1.0, |a, _| flinches_seen(a, target_id).len() >= 2));
    let seen = flinches_seen(&archer, target_id)[1];
    assert_eq!(seen, (part, false), "the archer saw the arrow land somewhere the target did not feel it");
    no_corrections(&archer);
    no_corrections(&target);
}

#[test]
fn a_spear_at_the_head_dazes_and_one_at_the_shin_lames_and_both_players_see_where() {
    let mut striker = Scenario::new();
    let mut struck = striker.join("struck");
    let (x0, z) = FIELD;
    striker.stand_at(feet_on(x0, z));
    struck.stand_at(feet_on(x0 + 3, z));
    struck.face(std::f32::consts::PI);
    striker.give(t::BLOCK_FLINT_SPEAR, 1);
    striker.select(t::BLOCK_FLINT_SPEAR);
    let struck_id = struck.welcome.your_id;
    // Both sides agree where the other is before anyone swings.
    striker.until_both(&mut struck, 1.0, |_, _| false);

    let head = DVec3::new(struck.feet().x, struck.feet().y + 1.62, struck.feet().z);
    striker.look_at(head);
    swing(&mut striker, 2);
    let landed = striker.until_both(&mut struck, 3.0, |_, s| !blows_taken(s).is_empty());
    assert!(landed, "a thrust at a head in reach landed on nobody");
    let (part, _, dazed) = blows_taken(&struck)[0];
    assert_eq!(part, Part::Head, "a thrust at the head landed on the {part:?}");
    assert!(dazed > 0.0, "a spear in the head dazed nobody");
    assert!(struck.arms.is_dazed(struck.now()), "the struck player's own client did not reel");
    assert!(striker.until_both(&mut struck, 1.0, |a, _| !flinches_seen(a, struck_id).is_empty()));
    assert_eq!(flinches_seen(&striker, struck_id)[0].0, Part::Head, "the striker saw the head blow land elsewhere");

    // A second, at the shin, when the spear is ready again.
    striker.until_both(&mut struck, 1.2, |_, _| false);
    let shin = DVec3::new(struck.feet().x, struck.feet().y + 0.4, struck.feet().z - 0.1);
    striker.look_at(shin);
    swing(&mut striker, 2);
    let landed = striker.until_both(&mut struck, 3.0, |_, s| blows_taken(s).len() >= 2);
    assert!(landed, "the thrust at the shin landed on nobody");
    let (part, _, _) = blows_taken(&struck)[1];
    assert!(matches!(part, Part::LeftLeg | Part::RightLeg), "a thrust at the shin landed on the {part:?}");
    assert!(
        striker.until_both(&mut struck, 2.0, |_, s| s.body.injuries.speed_factor() < 1.0),
        "a speared shin left the walk as it was"
    );
    no_corrections(&striker);
    no_corrections(&struck);
}

/// Where the last snapshot this client heard put the one other player on the
/// field.
fn seen_at(s: &Scenario) -> Option<DVec3> {
    s.remote.iter().next().map(|other| other.target_pos)
}

/// **A blow that lands throws the one struck back**, away from the striker,
/// a block or so -- on the struck player's own screen, on the server, and so
/// on the striker's screen too -- and the anticheat corrects neither of them
/// for it (`AntiCheat::credit_shove`). "бой выглядит странно: игроков не
/// отталкивает". A punch and an axe.
#[test]
fn a_blow_that_lands_throws_the_one_struck_back_and_nobody_is_corrected() {
    for held in [None, Some(t::BLOCK_STONE_AXE)] {
        let mut striker = Scenario::new();
        let mut struck = striker.join("struck");
        let (x0, z) = FIELD;
        striker.stand_at(feet_on(x0, z));
        struck.stand_at(feet_on(x0 + 2, z));
        struck.face(std::f32::consts::PI);
        if let Some(axe) = held {
            striker.give(axe, 1);
            striker.select(axe);
        }
        striker.until_both(&mut struck, 1.0, |_, _| false);
        let before = struck.feet();
        striker.look_at(DVec3::new(before.x, before.y + 1.1, before.z));
        swing(&mut striker, 2);
        let landed = striker.until_both(&mut struck, 3.0, |_, s| !blows_taken(s).is_empty());
        assert!(landed, "a blow at a chest in reach landed on nobody ({held:?})");
        striker.until_both(&mut struck, 1.0, |_, _| false);
        let after = struck.feet();
        let thrown = after.x - before.x;
        assert!(thrown > 0.6, "a blow with {held:?} threw the one struck {thrown:.2} blocks back");
        assert!(thrown < 2.5, "a blow with {held:?} threw the one struck {thrown:.2} blocks");
        assert!((after.z - before.z).abs() < 0.3, "the knock was not away from the striker");
        // ...and the striker sees them where they were thrown.
        let seen = seen_at(&striker).expect("the striker never saw the one struck");
        assert!((seen.x - after.x).abs() < 0.3, "the striker sees the one struck at {seen:?}, and they are at {after:?}");
        no_corrections(&striker);
        no_corrections(&struck);
    }
}

#[test]
fn a_thrust_whose_wind_up_is_punched_is_lost() {
    let mut spearman = Scenario::new();
    let mut boxer = spearman.join("boxer");
    let (x0, z) = FIELD;
    spearman.stand_at(feet_on(x0, z));
    boxer.stand_at(feet_on(x0 + 2, z));
    boxer.face(std::f32::consts::PI);
    spearman.give(t::BLOCK_FLINT_SPEAR, 1);
    spearman.select(t::BLOCK_FLINT_SPEAR);
    spearman.until_both(&mut boxer, 1.0, |_, _| false);
    let boxer_full = boxer.health;

    // The spear is drawn back...
    spearman.look_at(DVec3::new(boxer.feet().x, boxer.feet().y + 1.1, boxer.feet().z));
    boxer.look_at(DVec3::new(spearman.feet().x, spearman.feet().y + 1.1, spearman.feet().z));
    spearman.input.mouse_grabbed = true;
    spearman.input.breaking = true;
    spearman.frame();
    spearman.input.breaking = false;
    // ...and the boxer's fist lands before the point is out.
    swing(&mut boxer, 1);
    spearman.until_both(&mut boxer, 1.5, |_, _| false);
    assert!(!blows_taken(&spearman).is_empty(), "the punch never reached the spearman");
    assert_eq!(boxer.health, boxer_full, "a thrust struck in its wind-up still landed");
    no_corrections(&spearman);
    no_corrections(&boxer);
}

#[test]
fn a_poisoned_arrow_makes_a_player_ill_and_what_falls_out_has_a_dose_fewer() {
    let mut archer = Scenario::new();
    let mut target = archer.join("target");
    let (x0, z) = FIELD;
    target.stand_at(feet_on(x0 + 6, z));
    let smeared = arms::with_doses(arms::BLOCK_IRON_ARROW, arms::POISON_DOSES);
    an_archer(&mut archer, smeared, 1);
    archer.until_both(&mut target, 0.5, |_, _| false);
    archer.look_at(DVec3::new(target.feet().x, target.feet().y + 1.1, target.feet().z));
    archer.press_use(true);
    archer.until_both(&mut target, 1.0, |_, _| false);
    archer.press_use(false);
    let hit = archer.until_both(&mut target, 3.0, |_, t| !blows_taken(t).is_empty());
    assert!(hit, "the poisoned arrow reached nobody");
    let ill = archer.server().sick_for_of("target").unwrap_or(0.0);
    assert!(ill > 0.0, "fly agaric in the wound made nobody ill");
    // What fell at the target's feet goes into their pack as they stand on
    // it: the same arrow with a dose spent -- unless it broke.
    target.seconds(1.5);
    let carried: Vec<u8> = target
        .inventory
        .slots()
        .iter()
        .flatten()
        .filter(|stack| t::block_kind(stack.block) == arms::BLOCK_IRON_ARROW)
        .map(|stack| arms::arrow_doses(stack.block))
        .collect();
    assert!(
        carried.is_empty() || carried == vec![arms::POISON_DOSES - 1],
        "the arrow came back with {carried:?} doses on it"
    );
    no_corrections(&archer);
}

/// The arrows a client draws this frame: in the air, and all of them.
fn arrows_drawn(s: &Scenario) -> (usize, usize) {
    let seen = s.sim.arrows_seen();
    (seen.iter().filter(|a| !a.stuck).count(), seen.len())
}

/// **"Из лука летит 2 стрелы"**: one shot is one arrow -- in the archer's
/// pack, in the server's world, on the archer's screen from the string to
/// the ground, and on a second player's screen watching it. The archer's
/// own is flown ahead of the server (`logic::arms`) and the server's copy
/// is the same arrow; drawing both, for any frame of the flight or of the
/// landing, is the second arrow the owner saw.
#[test]
fn one_shot_is_one_arrow_in_the_pack_on_the_server_and_on_both_screens() {
    let mut archer = Scenario::new();
    let mut watcher = archer.join("watcher");
    an_archer(&mut archer, arms::BLOCK_FLINT_ARROW, 5);
    let (x0, z) = FIELD;
    watcher.stand_at(feet_on(x0, z + 4));
    watcher.face(0.0);
    archer.face(0.0);
    archer.camera.pitch = 0.12;
    archer.until_both(&mut watcher, 0.3, |_, _| false);
    let before = archer.inventory.count(arms::BLOCK_FLINT_ARROW);

    archer.press_use(true);
    archer.until_both(&mut watcher, 1.1, |_, _| false);
    archer.press_use(false);
    // Frame by frame from the fingers opening until well after it is in the
    // ground: the most arrows each screen drew at once, and whether the bow
    // carried one while its own was still in the air.
    let (mut most_flying, mut most_drawn, mut watcher_most, mut flew) = (0, 0, 0, 0);
    let mut on_the_string_in_flight = false;
    for frame in 0..(4.0 / FRAME) as usize {
        archer.until_both(&mut watcher, FRAME, |_, _| false);
        let (flying, drawn) = arrows_drawn(&archer);
        let (_, watched) = arrows_drawn(&watcher);
        if flying > 0 {
            flew += 1;
            let bow = archer.hand.body_motion(Some(arms::BLOCK_BOW)).bow;
            on_the_string_in_flight |= bow.is_some_and(|b| b.arrow.is_some());
        }
        if flying > 1 || drawn > 1 || watched > 1 {
            println!("frame {frame}: archer drew {flying} flying of {drawn}, watcher {watched}; server {:?}", archer.server().arrows());
        }
        most_flying = most_flying.max(flying);
        most_drawn = most_drawn.max(drawn);
        watcher_most = watcher_most.max(watched);
    }
    let taken = before - archer.inventory.count(arms::BLOCK_FLINT_ARROW);
    assert!(flew > 10, "the archer saw the arrow in the air for {flew} frames");
    assert_eq!(archer.server().arrows().len(), 1, "one shot put {} arrows in the server's world", archer.server().arrows().len());
    assert_eq!(taken, 1, "one shot took {taken} arrows from the pack");
    assert_eq!(most_flying, 1, "the archer saw {most_flying} arrows in the air from one shot");
    assert_eq!(most_drawn, 1, "the archer saw {most_drawn} arrows at once from one shot, flying or stuck");
    assert_eq!(watcher_most, 1, "the watcher saw {watcher_most} arrows at once from one shot");
    assert!(!on_the_string_in_flight, "the bow showed an arrow on its string while the one it loosed was still flying");
    no_corrections(&archer);
    no_corrections(&watcher);
}

// ---------------------------------------------------------------- throwing

/// The drop key held for a whole throw and let go (`throwing::FULL_CHARGE_SECONDS`
/// and a little over, for the frame the release is read on), with `other`
/// kept stepping beside it.
fn whole_throw(s: &mut Scenario, other: &mut Scenario) {
    s.hold(Action::Drop);
    s.until_both(other, primitive_shared::throwing::FULL_CHARGE_SECONDS + 0.05, |_, _| false);
    s.release(Action::Drop);
}

/// The thrown things a client draws this frame: (flying, all), and how far
/// over each in the air is turned.
fn thrown_drawn(s: &Scenario) -> (usize, usize, Vec<f32>) {
    let seen: Vec<_> = s.sim.arrows_seen().into_iter().filter(|a| a.is_thrown()).collect();
    let flying: Vec<f32> = seen.iter().filter(|a| !a.stuck).map(|a| a.turned).collect();
    (flying.len(), seen.len(), flying)
}

/// **A throw, played by two people**: a stick thrown along the look leaves
/// the pack, flies the arrow's arc on the server, is one stick on the
/// thrower's screen and one on a watcher's -- turning over end on end as it
/// goes -- comes down on the grass as a stick lying there, and is the
/// thrower's again when they walk up to it and bend for it. The watcher's frames of the
/// flight are `throw/flight_NN` under `PRIMITIVE_SCENARIO_SHOTS`.
#[test]
fn a_thrown_stick_flies_an_arc_turning_over_and_lies_where_it_fell_until_it_is_picked_up() {
    let mut thrower = Scenario::new();
    let mut watcher = thrower.join("watcher");
    let (x0, z) = FIELD;
    thrower.stand_at(feet_on(x0, z));
    // Off to the side of the throw, looking across its path.
    watcher.stand_at(feet_on(x0 + 5, z + 7));
    watcher.face(-std::f32::consts::FRAC_PI_2);
    watcher.camera.pitch = 0.12;
    thrower.give(t::BLOCK_STICK, 2);
    thrower.select(t::BLOCK_STICK);
    thrower.face(0.0);
    thrower.camera.pitch = 0.35;
    thrower.until_both(&mut watcher, 0.3, |_, _| false);

    whole_throw(&mut thrower, &mut watcher);
    let mut path = Vec::new();
    let (mut most_thrower, mut most_watcher, mut watcher_turns) = (0, 0, Vec::new());
    let mut shots = 0;
    for frame in 0..(3.0 / FRAME) as usize {
        thrower.until_both(&mut watcher, FRAME, |_, _| false);
        let flying: Vec<_> = thrower.server().arrows().into_iter().filter(|(_, _, stuck)| !stuck).collect();
        if let Some((at, _, _)) = flying.first() {
            path.push(*at);
        }
        let (_, drawn, _) = thrown_drawn(&thrower);
        let (in_air, seen, turns) = thrown_drawn(&watcher);
        most_thrower = most_thrower.max(drawn);
        most_watcher = most_watcher.max(seen);
        if let Some(&turn) = turns.first() {
            watcher_turns.push(turn);
        }
        if in_air > 0 && frame % 3 == 0 {
            shots += 1;
            watcher.shot(&format!("throw/flight_{shots:02}"));
        }
        if path.len() > 3 && flying.is_empty() && !thrower.server().items_of(t::BLOCK_STICK).is_empty() {
            break;
        }
    }
    assert_eq!(thrower.inventory.count(t::BLOCK_STICK), 1, "the throw did not take one stick from the pack");
    assert!(path.len() > 10, "the stick was in the server's air for {} frames", path.len());
    let top = path.iter().map(|p| p.1).fold(f64::MIN, f64::max);
    assert!(top > path[0].1 + 0.2, "a stick thrown upward never rose");
    let start = path[0];
    let end = *path.last().unwrap();
    let carried = ((end.0 - start.0).powi(2) + (end.2 - start.2).powi(2)).sqrt();
    assert!(carried > 4.0 && carried < 14.0, "a thrown stick carried {carried} blocks");
    assert!(end.0 > start.0 + 3.0 && (end.2 - start.2).abs() < 1.0, "the stick flew from {start:?} to {end:?}, not where the thrower looked");
    // One stick on each screen, turning over as it went.
    assert_eq!(most_thrower, 1, "the thrower saw {most_thrower} sticks from one throw");
    assert_eq!(most_watcher, 1, "the watcher saw {most_watcher} sticks from one throw");
    assert!(watcher_turns.len() > 8, "the watcher saw the stick in the air for {} frames", watcher_turns.len());
    let turned = watcher_turns.windows(2).filter(|w| (w[1] - w[0]).abs() > 0.01).count();
    assert!(turned > watcher_turns.len() / 2, "the stick did not turn over in the air: {watcher_turns:?}");

    // Down on the grass, as a stick lying there: on the server and on the
    // watcher's screen, and on the near side of nothing it went into.
    let lying = thrower.server().items_of(t::BLOCK_STICK);
    assert_eq!(lying.len(), 1, "the stick is not on the ground: {lying:?}");
    let seen_lying = watcher.until_both(&mut thrower, 1.0, |w, _| {
        w.entities.values().any(|e| matches!(e.kind, primitive_shared::protocol::EntityKind::Item { block, .. } if t::block_kind(block) == t::BLOCK_STICK))
    });
    assert!(seen_lying, "the watcher never saw the stick lying on the grass");
    watcher.until_both(&mut thrower, 0.6, |_, _| false);
    watcher.shot("throw/landed");
    let rest = thrower.server().items_of(t::BLOCK_STICK)[0];
    assert!(rest.1 > f64::from(GROUND) + 0.5 && rest.1 < f64::from(GROUND) + 2.0, "the stick came to rest at {rest:?}");
    // **On past where it struck the grass, and not far** -- the owner:
    // "физика приземления предмета странная и не реалистичная". It used to
    // lie still the tick it met the ground, a hand back from where it hit
    // (`throwing::rebound_off`); it hops and skids on the way it was going,
    // a block or two, as a stick does.
    // Not back along its flight is the property: the old rest was
    // BOUNCES_BACK behind the strike, four tenths of a block back. How far
    // forward rides on the throw's stray (`SCATTER_DEGREES`): this one comes
    // down steep, and a steep blow grips most of the run away, so from a
    // hundredth of a block to a block or two. `end` is the last frame of
    // the flight, not the strike, so a hair either way.
    let skid = rest.0 - end.0;
    assert!(skid > -0.05 && skid < 3.0, "the stick went {skid:.2} blocks on from where it struck the grass");

    // Walked up to and bent down for, it is the thrower's again.
    thrower.stand_at((rest.0 - 1.5, f64::from(GROUND + 1), rest.2));
    thrower.pick_up_at(DVec3::new(rest.0, rest.1, rest.2));
    let back = thrower.until_both(&mut watcher, 3.0, |s, _| s.inventory.count(t::BLOCK_STICK) == 2);
    assert!(back, "the thrown stick was never picked up again");
    no_corrections(&thrower);
    no_corrections(&watcher);
}

/// **A knife thrown hard at a tree stays in it**, point first, on the
/// thrower's screen and a watcher's -- and is the thrower's again when they
/// walk up and reach for it. The same knife thrown at a stone wall rings off
/// it and lies on the grass, as every throw did. The watcher's frames are
/// `throw/knife_in_the_wood` under `PRIMITIVE_SCENARIO_SHOTS`.
#[test]
fn a_knife_thrown_hard_at_a_tree_stays_in_it_and_at_a_stone_wall_falls_and_both_are_picked_up_again() {
    let mut thrower = Scenario::new();
    let mut watcher = thrower.join("watcher");
    let (x0, z) = FIELD;
    thrower.stand_at(feet_on(x0, z));
    // A trunk's worth of log seven blocks ahead, and stone beside it -- built
    // once the client stands where it hears about them.
    thrower.fill((x0 + 7, GROUND + 1, z - 3), (x0 + 7, GROUND + 5, z + 3), t::BLOCK_LOG);
    thrower.fill((x0 + 7, GROUND + 1, z + 8), (x0 + 7, GROUND + 5, z + 14), t::BLOCK_STONE);
    watcher.stand_at(feet_on(x0 + 4, z + 6));
    watcher.face(-std::f32::consts::FRAC_PI_2);
    watcher.camera.pitch = 0.1;
    thrower.give(t::BLOCK_IRON_KNIFE, 2);
    thrower.select(t::BLOCK_IRON_KNIFE);
    thrower.face(0.0);
    thrower.camera.pitch = 0.0;
    thrower.until_both(&mut watcher, 0.3, |_, _| false);

    whole_throw(&mut thrower, &mut watcher);
    let stuck = thrower.until_both(&mut watcher, 3.0, |s, _| s.server().arrows().iter().any(|(_, _, stuck)| *stuck));
    assert!(stuck, "the knife never stuck in the tree: {:?}", thrower.server().arrows());
    assert_eq!(thrower.inventory.count(t::BLOCK_IRON_KNIFE), 1, "the throw did not take one knife from the pack");
    let (at, heading, _) = thrower.server().arrows()[0];
    assert!(at.0 > f64::from(x0 + 7) && heading[0] > 0.9, "the knife is at {at:?} pointing {heading:?}, not into the trunk");
    assert!(thrower.server().items_of(t::BLOCK_IRON_KNIFE).is_empty(), "the knife that stuck also lay on the ground");

    // One knife, in the wood, on each screen -- not turning over.
    thrower.until_both(&mut watcher, 1.0, |_, _| false);
    for (who, s) in [("thrower", &thrower), ("watcher", &watcher)] {
        let seen: Vec<_> = s.sim.arrows_seen().into_iter().filter(|a| a.is_thrown()).collect();
        assert_eq!(seen.len(), 1, "the {who} saw {} knives from one throw", seen.len());
        assert!(seen[0].stuck, "the {who} saw the knife still in the air");
    }
    watcher.shot("throw/knife_in_the_wood");
    // ...and from two blocks off, looking at it: the picture a player has
    // when they walk up to reach for it.
    let point = DVec3::new(at.0, at.1, at.2);
    watcher.stand_at((at.0 - 1.6, f64::from(GROUND + 1), at.2 + 1.6));
    watcher.look_at(point);
    watcher.until_both(&mut thrower, 0.3, |_, _| false);
    watcher.shot("throw/knife_in_the_wood_close");

    // The act of reaching for it: looked at, and E.
    let middle = DVec3::new(at.0 - f64::from(heading[0]) * 0.3, at.1 - f64::from(heading[1]) * 0.3, at.2 - f64::from(heading[2]) * 0.3);
    thrower.stand_at((f64::from(x0 + 5), f64::from(GROUND + 1), z as f64 + 0.5));
    thrower.pick_up_at(middle);
    let back = thrower.until_both(&mut watcher, 3.0, |s, _| s.inventory.count(t::BLOCK_IRON_KNIFE) == 2);
    assert!(back, "the knife was never pulled out of the trunk");
    assert!(thrower.server().arrows().is_empty(), "the knife is in the pack and in the tree");

    // The same throw at stone: it falls.
    thrower.stand_at(feet_on(x0, z + 11));
    thrower.face(0.0);
    thrower.camera.pitch = 0.0;
    thrower.until_both(&mut watcher, 0.3, |_, _| false);
    whole_throw(&mut thrower, &mut watcher);
    let lies = thrower.until_both(&mut watcher, 3.0, |s, _| !s.server().items_of(t::BLOCK_IRON_KNIFE).is_empty());
    assert!(lies, "the knife thrown at stone was not on the ground");
    assert!(thrower.server().arrows().is_empty(), "a knife stuck in stone: {:?}", thrower.server().arrows());
    no_corrections(&thrower);
    no_corrections(&watcher);
}

/// **A hive hit from a distance**: a pebble stirs the bees and knocks nothing
/// down; a thrown axe shakes combs out of the hive, to lie at the foot of the
/// tree and be picked up, and the swarm stings the thrower who stood near.
/// What it weighs is how much falls, what it hurts is how angry they are
/// (`bees::thrown_at`). The frames are `throw/hive_hit` under
/// `PRIMITIVE_SCENARIO_SHOTS`.
#[test]
fn a_pebble_thrown_at_a_hive_only_stirs_it_and_a_thrown_axe_shakes_the_honey_down_and_stings_the_thrower() {
    use primitive_shared::bees::{hive_holding, honey_in, HIVE_FULL};
    let mut s = Scenario::new();
    let summer = (0..400)
        .map(|q| q as f32 * 0.25)
        .find(|&day| primitive_shared::season::Season::at(day) == primitive_shared::season::Season::Summer)
        .expect("a year with no summer");
    s.server().set_world_days(summer + 2.5);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    // A trunk six blocks off, a full hive on its near side, the comb against
    // the bark.
    let trunk = x0 + 6;
    let hive = (trunk - 1, GROUND + 2, z);
    let comb = primitive_shared::types::hive_against(hive_holding(HIVE_FULL), primitive_shared::types::Facing::East);
    s.build(&[
        ((trunk, GROUND + 1, z), t::BLOCK_LOG),
        ((trunk, GROUND + 2, z), t::BLOCK_LOG),
        ((trunk, GROUND + 3, z), t::BLOCK_LOG),
        (hive, comb),
    ]);
    s.face(0.0);
    s.camera.pitch = 0.0;
    s.give(t::BLOCK_PEBBLE, 3);
    s.give(t::BLOCK_IRON_AXE, 1);
    s.select(t::BLOCK_PEBBLE);
    s.seconds(0.3);

    // A pebble thrown as hard as an arm goes: a sting, and every comb still there.
    let health = s.health;
    let mut other = s.join("watcher");
    other.stand_at(feet_on(x0 + 20, z + 12));
    whole_throw(&mut s, &mut other);
    let stung = s.until_both(&mut other, 3.0, |s, _| s.health < health);
    assert!(stung, "the bees did not sting a thrower standing five blocks from the hive");
    assert_eq!(s.block(hive).map(honey_in), Some(HIVE_FULL), "a pebble knocked honey out of the hive");
    assert!(s.server().items_of(primitive_shared::types::BLOCK_HONEY).is_empty(), "a comb fell for a pebble");

    // A thrown axe, at the same hive: combs come down, the hive is left with
    // what it held less what fell, and the thrower is stung for a raid.
    let health = s.health;
    //
    // **Rested, and aimed up**: the pebble cost breath, and a tired arm
    // throws an axe at half speed, into the grass short of the hive; an axe
    // at eleven blocks a second drops more than a block over six. Both
    // are what a player does with an axe in the hand.
    s.select(t::BLOCK_IRON_AXE);
    s.seconds(6.0);
    s.camera.pitch = 0.22;
    whole_throw(&mut s, &mut other);
    let shaken = s.until_both(&mut other, 4.0, |s, _| s.block(hive).is_some_and(|b| honey_in(b) < HIVE_FULL));
    assert!(shaken, "a thrown axe did not shake the hive: arrows {:?}, axes on the ground {:?}, hive {:?}", s.server().arrows(), s.server().items_of(t::BLOCK_IRON_AXE), s.block(hive));
    let left = s.block(hive).map(honey_in).unwrap();
    s.until_both(&mut other, 1.0, |_, _| false);
    // Counted by what is in the stacks: two combs that fell together may lie
    // as one stack of two, which is how this went red one run in four on a
    // loaded machine when it counted the stacks.
    let fallen = s.server().count_on_the_ground(primitive_shared::types::BLOCK_HONEY);
    assert_eq!(u32::from(HIVE_FULL - left), fallen, "{left} combs left in the hive and {fallen} on the ground");
    assert!(s.health < health, "a raid from five blocks stung nobody");
    // The watcher walks up and looks at what is left of the hive and at what
    // lies below it.
    other.stand_at(feet_on(x0 + 3, z + 4));
    other.look_at(DVec3::new(f64::from(hive.0) + 0.5, f64::from(hive.1) - 0.3, f64::from(hive.2) + 0.5));
    other.until_both(&mut s, 0.4, |_, _| false);
    other.shot("throw/hive_hit");

    // The honey is there to be picked up.
    let at = s.server().items_of(primitive_shared::types::BLOCK_HONEY)[0];
    s.stand_at((at.0 - 1.5, f64::from(GROUND + 1), at.2));
    s.pick_up_at(DVec3::new(at.0, at.1, at.2));
    let got = s.until(3.0, |s| s.inventory.count(primitive_shared::types::BLOCK_HONEY) >= 1);
    assert!(got, "the comb that fell was not picked up: it lay at {at:?}, now {:?}, feet {:?}", s.server().items_of(primitive_shared::types::BLOCK_HONEY), s.feet());
    no_corrections(&s);
}

/// A pebble thrown at a person is a blow they feel; a log is not thrown at
/// all, only let fall; and the act button on the glass, held, throws as the
/// key held does.
#[test]
fn a_pebble_thrown_at_a_person_hurts_them_a_log_is_only_let_fall_and_the_glass_throws_too() {
    let mut thrower = Scenario::new();
    let mut target = thrower.join("target");
    let (x0, z) = FIELD;
    thrower.stand_at(feet_on(x0, z));
    target.stand_at(feet_on(x0 + 4, z));
    target.face(std::f32::consts::PI);
    thrower.give(t::BLOCK_PEBBLE, 4);
    thrower.give(t::BLOCK_LOG, 1);
    thrower.select(t::BLOCK_PEBBLE);
    thrower.until_both(&mut target, 0.3, |_, _| false);
    let full = target.health;
    // At the chest, a little high for the drop. Four blocks and not six:
    // a whole throw strays up to three degrees (`throwing::SCATTER_DEGREES`),
    // a fifth of a block at four and a third at six -- off the side of a
    // body, once in a while, and a scenario that hits on a coin is no test.
    let chest = DVec3::new(target.feet().x, target.feet().y + 1.5, target.feet().z);
    thrower.look_at(chest);
    whole_throw(&mut thrower, &mut target);
    let hit = thrower.until_both(&mut target, 2.0, |_, t| !blows_taken(t).is_empty());
    assert!(hit, "a pebble thrown at a person four blocks off reached nobody");
    assert!(thrower.until_both(&mut target, 1.0, |_, t| t.health < full), "a pebble in the chest cost nothing");
    assert!(thrower.until_both(&mut target, 1.0, |s, _| s.inventory.count(t::BLOCK_PEBBLE) == 3));

    // The act button on the glass, as the throw: held a second and lifted
    // is one pebble, as hard as the key's.
    thrower.seconds(1.0);
    thrower.look_at(chest);
    thrower.thumbs.throw = true;
    thrower.until_both(&mut target, primitive_shared::throwing::FULL_CHARGE_SECONDS + 0.05, |_, _| false);
    thrower.thumbs.throw = false;
    let thrown = thrower.until_both(&mut target, 1.0, |s, _| s.inventory.count(t::BLOCK_PEBBLE) == 2);
    assert!(thrown, "the throw on the glass threw nothing: {} pebbles", thrower.inventory.count(t::BLOCK_PEBBLE));
    thrower.until_both(&mut target, 1.0, |_, _| false);
    assert_eq!(thrower.inventory.count(t::BLOCK_PEBBLE), 2, "a thumb held on the glass threw more than once");

    // A log is carried, not thrown: held or not, the key lets it fall at
    // the feet, as it always let anything fall.
    thrower.select(t::BLOCK_LOG);
    thrower.seconds(1.0);
    let feet = thrower.feet();
    whole_throw(&mut thrower, &mut target);
    thrower.until_both(&mut target, 1.0, |_, _| false);
    assert_eq!(thrower.inventory.count(t::BLOCK_LOG), 0, "the key did not let the log go");
    assert!(
        thrower.server().arrows().iter().all(|(_, _, stuck)| *stuck),
        "something flew with a log in the hand: {:?}",
        thrower.server().arrows()
    );
    let log = thrower.server().items_of(t::BLOCK_LOG);
    assert_eq!(log.len(), 1, "the log is not on the ground: {log:?}");
    let off = ((log[0].0 - feet.x).powi(2) + (log[0].2 - feet.z).powi(2)).sqrt();
    assert!(off < 2.5, "a log let fall landed {off} blocks off: thrown, not dropped");
    no_corrections(&thrower);
    no_corrections(&target);
}

// ---- a blow is a wind-up and a blow ----

/// A sheep on the field two and a half blocks ahead of a player holding a
/// stick, looked at in the middle of its body: the scenario, the sheep, and
/// its life before anything was done to it.
fn a_sheep_ahead_of_a_stick() -> (Scenario, primitive_shared::protocol::EntityId, f32) {
    use primitive_shared::animals::Species;
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_STICK, 1);
    s.select(t::BLOCK_STICK);
    s.face(0.0);
    s.frames(10);
    let sheep = s.server().spawn_animal(Species::Sheep, (x0 as f32 + 2.5, GROUND as f32 + 1.0, z as f32 + 0.5)).expect("a sheep");
    // Until this client has been told of it: the crosshair finds only what
    // the client draws.
    assert!(s.until(3.0, |s| s.in_view.iter().any(|e| e.id == sheep)), "the sheep never reached the client");
    let pose = s.server().animal_pose(sheep).expect("the sheep stands");
    s.look_at(DVec3::new(pose.centre.0, pose.centre.1, pose.centre.2));
    s.frame();
    let full = s.server().animal_health(sheep).expect("the sheep is alive");
    (s, sheep, full)
}

/// **"Удар -- это замах и удар, а не «елозит рукой у живота»"**: a stick
/// swung at a sheep with one click, the way a player swings it. Nothing
/// happens to the sheep while the stick is drawn back; the blow lands when
/// it comes down -- the stick's wind-up after the click
/// (`combat::windup_seconds`), which the server times from the
/// `ClientMessage::WindUp` the click sent -- and it takes off the sheep
/// what a stick struck the old way, on the click, takes off another: the
/// server's own sum for a stick on a sheep, on whichever part the blow met
/// (a sheep turns its head, and a head takes half again). Nobody is
/// corrected and the anticheat says nothing.
#[test]
fn a_stick_swung_at_a_sheep_lands_when_it_comes_down_for_what_a_stick_always_did() {
    let stick = Some(t::BLOCK_STICK);
    let windup = primitive_shared::combat::windup_seconds(stick);
    // What a stick takes off a sheep, part by part: the server's sum
    // (`hunting_damage` is a stick's `improvised_damage`, worth what the
    // part is worth, through the sheep's hide).
    let worth: Vec<f32> = Part::ALL
        .iter()
        .map(|&part| {
            let blow = primitive_shared::combat::on_part(part, primitive_shared::combat::improvised_damage(t::BLOCK_STICK));
            primitive_shared::animals::Species::Sheep.hurt_by(blow)
        })
        .collect();
    let a_stick_s = |took: f32| worth.iter().any(|w| (took - w).abs() < w * 0.01);

    // The old blow, as a client that sends it on the click would: what a
    // stick takes off a sheep.
    let (mut old, sheep, full) = a_sheep_ahead_of_a_stick();
    let aim = old.camera.forward();
    old.send(ClientMessage::AttackEntityAimed { target: sheep, aim: [aim.x, aim.y, aim.z] });
    assert!(old.until(2.0, |s| s.server().animal_health(sheep).is_some_and(|h| h < full)), "the old blow landed on nothing");
    let old_took = full - old.server().animal_health(sheep).unwrap_or(full);
    assert!(a_stick_s(old_took), "a stick on the click took {old_took} off a sheep, which is no part's worth of {worth:?}");
    drop(old);

    // The blow as it is swung now.
    let (mut s, sheep, full) = a_sheep_ahead_of_a_stick();
    let flags = s.server().anticheat_flags();
    s.input.mouse_grabbed = true;
    s.input.breaking = true;
    s.frame();
    s.input.breaking = false;
    let mut landed = None;
    for frame in 1..=180u32 {
        s.frame();
        if s.server().animal_health(sheep).is_some_and(|h| h < full) {
            landed = Some(frame as f32 * FRAME);
            break;
        }
    }
    let at = landed.expect("the stick came down on nothing");
    assert!(at >= windup - FRAME, "the sheep was struck {at:.3}s after the click, before the stick came down at {windup:.3}s");
    assert!(at <= windup + 0.3, "the sheep was struck {at:.3}s after the click, long after the stick came down at {windup:.3}s");
    let took = full - s.server().animal_health(sheep).unwrap_or(full);
    assert!(a_stick_s(took), "the stick took {took} off the sheep, which is no part's worth of {worth:?} (on the click: {old_took})");
    // ...and the next blow is not refused for coming too soon after this one.
    s.seconds(primitive_shared::combat::swing_seconds(stick));
    let pose = s.server().animal_pose(sheep).expect("the sheep is still about");
    s.look_at(DVec3::new(pose.centre.0, pose.centre.1, pose.centre.2));
    let before = s.server().animal_health(sheep).unwrap_or(full);
    swing(&mut s, 1);
    assert!(s.until(1.0, |s| s.server().animal_health(sheep).is_some_and(|h| h < before)), "a second blow a swing later was refused");
    assert_eq!(s.server().anticheat_flags(), flags, "the anticheat flagged a blow struck off its wind-up");
    no_corrections(&s);
}

/// **...and at the ground it is the same blow** ("для ломания блока и для
/// удара по существу одно и то же движение"): the button held on the turf
/// in front of the feet with a stick, the first bite comes away when a blow
/// comes down -- its time spent and the first wind-up after it, not the
/// moment its time is up (`Mining::set_blow`, `hand::dig_blow_seconds`) --
/// and the next bite on the blow after, with no corrections and nothing for
/// the anticheat.
#[test]
fn a_stick_at_the_ground_takes_each_bite_as_a_blow_comes_down() {
    let stick = Some(t::BLOCK_STICK);
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_STICK, 1);
    s.select(t::BLOCK_STICK);
    s.frames(10);
    let cell = (x0 + 2, GROUND, z);
    let block = s.block(cell).expect("the ground is there");
    s.look_at_face(cell, (0, 1, 0));
    s.frame();
    assert_eq!(s.aimed().map(|(at, _)| at), Some(cell), "the crosshair is not on the turf");
    let bite = primitive_shared::dig::swing_seconds(block, stick).expect("a stick gets into turf");
    let blow = crate::logic::hand::dig_blow_seconds(stick, Some(bite));
    let first = bite + blow * crate::logic::hand::impact_at(stick);
    let flags = s.server().anticheat_flags();
    s.input.mouse_grabbed = true;
    s.input.breaking = true;
    let mut gone = None;
    for frame in 1..=600u32 {
        s.frame();
        if s.block(cell) != Some(block) {
            gone = Some(frame as f32 * FRAME);
            break;
        }
    }
    s.input.breaking = false;
    let at = gone.expect("the turf never gave");
    assert!(at >= first - 2.0 * FRAME, "the first bite came away at {at:.3}s, before the blow came down at {first:.3}s");
    assert!(at <= first + 0.3, "the first bite came away at {at:.3}s, long after the blow came down at {first:.3}s");
    s.frames(20);
    assert_eq!(s.server().anticheat_flags(), flags, "the anticheat flagged a bite taken on a blow");
    no_corrections(&s);
}

/// **A rider shoots and throws past their own horse.** A wolf at the
/// forefeet is aimed at from the saddle a little way down and ahead -- and
/// the horse under the rider is a box from its hooves to above its head,
/// reaching nearly two blocks forward of the saddle. The arrow and the
/// stone used to meet that box at once: the rider's own horse took the
/// arrow, a "стрела в собственную лошадь" that no other archer would ever
/// see, and the shot at the wolf went nowhere.
#[test]
fn a_rider_shoots_and_throws_at_the_ground_ahead_and_never_hits_their_own_horse() {
    use crate::ui::keybinds::Action;
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    s.server().console_command("/weather clear");
    an_archer(&mut s, arms::BLOCK_FLINT_ARROW, 2);
    s.give(t::BLOCK_PEBBLE, 2);
    let (x0, z) = FIELD;
    let horse = super::tests::saddled_horse(&mut s, x0, z, false);
    super::tests::mount(&mut s, horse);
    let whole = s.server().animal_health(horse).expect("the horse");
    // Three blocks ahead of the saddle, on the ground: where a wolf at the
    // horse's forefeet would be.
    let ahead = |s: &Scenario| DVec3::new(s.feet().x + 3.0, f64::from(GROUND) + 1.2, s.feet().z);
    s.select(arms::BLOCK_BOW);
    let mark = ahead(&s);
    s.look_at(mark);
    s.frame();
    s.shot("rider/aimed_at_the_ground_ahead");
    draw_and_loose(&mut s, 1.0);
    let stuck = s.until(3.0, |s| s.server().arrows().iter().any(|(_, _, stuck)| *stuck));
    assert_eq!(s.server().animal_health(horse), Some(whole), "the rider's arrow went into their own horse");
    assert!(stuck, "the arrow aimed at the ground ahead never stuck in it: {:?}", s.server().arrows());
    s.select(t::BLOCK_PEBBLE);
    let before = s.server().items_of(t::BLOCK_PEBBLE).len();
    let mark = ahead(&s);
    s.look_at(mark);
    s.hold(Action::Drop);
    s.seconds(0.6);
    s.release(Action::Drop);
    let lying = s.until(3.0, |s| s.server().items_of(t::BLOCK_PEBBLE).len() > before);
    assert_eq!(s.server().animal_health(horse), Some(whole), "the rider's stone struck their own horse");
    assert!(lying, "the stone thrown at the ground ahead never came to lie on it");
    assert!(s.horseback.is_some(), "the rider came off the horse");
    no_corrections(&s);
}

/// **The arrow in a deer lies in its carcass**, in the flank it lies with
/// up, where it went in -- «стрелы остаются на туше». It used to fall out
/// onto the grass the moment the deer died. A deer side-on six blocks off,
/// one arrow into the body, and then its death: the carcass that is laid
/// has the arrow standing in it, and nothing lies on the grass.
#[test]
fn the_arrow_in_a_deer_stands_in_its_carcass_when_it_dies() {
    use primitive_shared::animals::Species;
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    s.server().console_command("/weather clear");
    an_archer(&mut s, arms::BLOCK_FLINT_ARROW, 2);
    let (x0, z) = FIELD;
    s.face(0.0);
    s.press_use(true);
    s.seconds(1.0);
    let deer = s
        .server()
        .spawn_animal(Species::Deer, (x0 as f32 + 6.5, GROUND as f32 + 1.0, z as f32 + 0.5))
        .expect("a deer");
    // Its right flank to the archer: the flank a carcass lies with up
    // (`flesh::in_carcass`).
    s.server().face_animal(deer, std::f32::consts::FRAC_PI_2);
    s.frames(2);
    let pose = s.server().animal_pose(deer).expect("the deer stands");
    let body = lumps_of(&pose)
        .into_iter()
        .zip(primitive_shared::flesh::lumps(Species::Deer).expect("a deer's body").iter())
        .max_by(|a, b| {
            let volume = |l: &primitive_shared::flesh::Lump| l.half[0] * l.half[1] * l.half[2];
            volume(a.1).total_cmp(&volume(b.1))
        })
        .map(|((x, y, z), _)| DVec3::new(x, y, z))
        .expect("a deer with a body");
    s.look_at(aim_for(&s, deer, body));
    s.frame();
    s.press_use(false);
    s.frames(2);
    let in_it = s.until(2.0, |s| s.server().arrows().iter().any(|(_, _, stuck)| *stuck));
    assert!(in_it, "the arrow never stopped");
    // In the living deer first: in its body, and drawn there.
    if let (Some(&(at, heading, _)), Some(pose)) = (s.server().arrows().first(), s.server().animal_pose(deer)) {
        assert!(in_the_body(&pose, at, heading), "the arrow stopped at {at:?}, in the air beside the deer at {:?}", pose.centre);
        s.look_at(DVec3::new(at.0, at.1, at.2));
        s.frame();
        s.shot("herd_arrows/the_arrow_in_the_flank");
    }
    s.server().kill_animal(deer);
    // Down, and laid: `FALL_SECONDS`, and a tick to lay it.
    let laid = s.until(4.0, |s| {
        s.server().arrows().iter().any(|&((x, y, z), _, stuck)| {
            stuck && (-1..=1).any(|dy| {
                s.server()
                    .block_at(x.floor() as i32, y.floor() as i32 + dy, z.floor() as i32)
                    .is_some_and(|b| Species::of_carcass(b).is_some())
            })
        })
    });
    s.seconds(0.5);
    let arrows = s.server().arrows();
    let at = arrows.first().map(|(at, _, _)| *at);
    if let Some(at) = at {
        s.look_at(DVec3::new(at.0, at.1, at.2));
        s.frame();
        s.shot("herd_arrows/the_arrow_in_the_carcass");
    }
    assert!(laid, "no arrow stands in the deer's carcass: {arrows:?}");
    assert_eq!(s.server().count_on_the_ground(arms::BLOCK_FLINT_ARROW), 0, "the arrow fell out onto the grass");
    no_corrections(&s);
}
