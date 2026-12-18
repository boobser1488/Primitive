//! The six snakes, met on foot: the cobra's hood backed away from, a python
//! that a person died in, an adder in a pond, a grass snake on a bank. Each
//! is a bug a player could meet, played before it was fixed.

use super::*;
use primitive_shared::animals::Species;
use primitive_shared::protocol::{Attitude, EntityKind, EntityState};
use primitive_shared::types as t;

/// Where this client has an animal, and what its body is doing.
fn seen_animal(s: &Scenario, id: primitive_shared::protocol::EntityId) -> Option<(DVec3, Attitude)> {
    match s.entities.get(&id) {
        Some(EntityState { kind: EntityKind::Animal { attitude, .. }, x, y, z, .. }) => Some((DVec3::new(*x, *y, *z), *attitude)),
        _ => None,
    }
}

/// A picture from `from` at `at`, the player left where they stand.
fn photograph(s: &mut Scenario, from: DVec3, at: DVec3, name: &str) {
    let kept = (s.camera.position, s.camera.yaw, s.camera.pitch);
    let dir = (at - from).as_vec3().normalize();
    s.camera.position = from;
    s.camera.yaw = dir.z.atan2(dir.x);
    s.camera.pitch = dir.y.asin();
    s.shot(name);
    (s.camera.position, s.camera.yaw, s.camera.pitch) = kept;
}

/// **A cobra's hood is a warning a person can take**: one who comes within a
/// stride of a cobra, sees the hood go up and walks off at once is not
/// bitten. It used to bite in the same tick it reared -- 0.38 s in, inside
/// the shared `gore`, which asked only whether the cobra had a target -- and
/// a person who stood there had two cobra venoms in them in five seconds.
#[test]
fn a_cobra_lets_a_person_who_backs_off_at_the_hood_go() {
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    s.server().set_time_of_day(0.5);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.seconds(0.5);
    let name = s.name.clone();
    let cobra = s
        .server()
        .spawn_animal(Species::Cobra, (x0 as f32 + 1.9, (GROUND + 1) as f32, z as f32 + 0.5))
        .expect("no cobra would come");
    let reared = s.until(3.0, |s| seen_animal(s, cobra).is_some_and(|(_, a)| a == Attitude::Warning));
    assert!(reared, "a cobra a stride from a person never spread its hood");
    if let Some((at, _)) = seen_animal(&s, cobra) {
        photograph(&mut s, at + DVec3::new(-1.6, 0.9, 1.4), at + DVec3::new(0.0, 0.4, 0.0), "snakes/the_cobra_rears");
    }
    s.face(std::f32::consts::PI);
    s.hold(crate::ui::keybinds::Action::Forward);
    s.seconds(1.2);
    s.release(crate::ui::keybinds::Action::Forward);
    s.seconds(2.0);
    assert_eq!(s.server().sick_for_named(&name), Some(0.0), "a cobra bit a person who walked off at its hood");
    assert_eq!(s.server().health_named(&name), Some(20.0), "a cobra struck a person who walked off at its hood");
}

/// **A python lets go of a person who dies in its coils**: they come back at
/// the spawn and stay there. It used to go on holding the dead -- the tick
/// loop hands it everybody, dead or alive -- and the first tick after the
/// respawn put the player back in its coils (`hold_the_held`), to be
/// squeezed to death again.
#[test]
fn a_python_lets_go_of_a_person_who_dies_in_its_coils() {
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    s.server().set_time_of_day(0.5);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.seconds(0.5);
    let name = s.name.clone();
    let python = s
        .server()
        .spawn_animal(Species::Python, (x0 as f32 + 1.5, (GROUND + 1) as f32, z as f32 + 0.5))
        .expect("no python would come");
    let held = s.until(6.0, |s| seen_animal(s, python).is_some_and(|(_, a)| a == Attitude::Gripping));
    assert!(held, "a python with a person beside it took no hold");
    let seized = s.server().position_named(&name).expect("the player");
    s.server().hurt_named(&name, 100.0, "was squeezed to death by a python");
    assert!(s.until(5.0, |s| s.dead.is_some()), "the held player did not die");
    // A moment on the death screen, as a player has: the death above came
    // from outside the tick, and a respawn sent in the same frame would be
    // a race no player can run.
    s.seconds(1.0);
    s.send(ClientMessage::Respawn);
    assert!(s.until(5.0, |s| s.dead.is_none()), "never respawned");
    let woke = s.server().position_named(&name).expect("the player");
    assert!((woke.0 - seized.0).hypot(woke.2 - seized.2) > 2.0, "the respawn was beside the python, which proves nothing");
    s.seconds(3.0);
    let now = s.server().position_named(&name).expect("the player");
    assert!(
        (now.0 - woke.0).hypot(now.2 - woke.2) < 1.0,
        "the respawned player was dragged from {woke:?} back to the python at {seized:?}: {now:?}"
    );
    assert!(
        seen_animal(&s, python).is_none_or(|(_, a)| a != Attitude::Gripping),
        "the python is still holding somebody who died in it"
    );
}

/// **An adder in a pond makes for the bank**, as everything that is not a
/// water animal does. A snake's thought (`snakes::think_first`) is taken
/// before the shared one's "in the water: get out of it", and for the four
/// dry-land snakes it said nothing about water: one knocked off a bank by a
/// blow, or born at the edge of one, wandered about in the pond on whatever
/// heading it last had.
#[test]
fn an_adder_in_a_pond_makes_for_the_bank() {
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    s.server().set_time_of_day(0.6);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0 - 10, z));
    s.fill((x0, GROUND - 1, z - 3), (x0 + 6, GROUND, z + 3), t::BLOCK_WATER);
    s.seconds(0.5);
    let adder = s
        .server()
        .spawn_animal(Species::Adder, (x0 as f32 + 1.2, GROUND as f32 - 0.5, z as f32 + 0.5))
        .expect("no adder would come");
    let in_water = |s: &Scenario| {
        s.server().animal_position(adder).is_some_and(|p| {
            s.block((p.0.floor() as i32, (p.1 - 0.3).floor() as i32, p.2.floor() as i32)).is_some_and(t::is_liquid)
        })
    };
    s.seconds(1.0);
    assert!(in_water(&s), "the adder was never in the pond: {:?}", s.server().animal_position(adder));
    // A block and a bit from the west bank, at a snake's swim: the bank
    // first is ten seconds or so, and wandering about is never.
    let out = s.until(25.0, |s| !in_water(s));
    if let Some((at, _)) = seen_animal(&s, adder) {
        photograph(&mut s, at + DVec3::new(-2.2, 1.8, 1.6), at, "snakes/the_adder_out_of_the_pond");
    }
    assert!(out, "an adder in a pond was still in it after 25 s: {:?}", s.server().animal_position(adder));
}

/// **A grass snake on the bank goes into the water**, away from the person
/// coming at it -- what the guide says it does. It used to run straight away
/// and round anything wet (`bolt`), so one on the edge of a pond slid off
/// along the bank and never went in.
#[test]
fn a_grass_snake_on_a_bank_slides_off_into_the_water() {
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    s.server().set_time_of_day(0.5);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.fill((x0 + 6, GROUND - 1, z - 3), (x0 + 12, GROUND, z + 3), t::BLOCK_WATER);
    s.seconds(0.5);
    let snake = s
        .server()
        .spawn_animal(Species::GrassSnake, (x0 as f32 + 4.5, (GROUND + 1) as f32, z as f32 + 0.5))
        .expect("no grass snake would come");
    s.seconds(0.5);
    s.face(0.0);
    s.hold(crate::ui::keybinds::Action::Forward);
    // Two strides closer, and still outside the hiss (`CORNERED`): near
    // enough that a person standing still is felt as well as one walking.
    s.seconds(0.4);
    s.release(crate::ui::keybinds::Action::Forward);
    let in_water = |s: &Scenario| {
        s.server().animal_position(snake).is_some_and(|p| {
            s.block((p.0.floor() as i32, (p.1 - 0.3).floor() as i32, p.2.floor() as i32)).is_some_and(t::is_liquid)
        })
    };
    let went = s.until(12.0, in_water);
    if let Some((at, _)) = seen_animal(&s, snake) {
        photograph(&mut s, at + DVec3::new(-2.0, 1.6, 1.2), at, "snakes/the_grass_snake_in_the_pond");
    }
    assert!(went, "a grass snake on the bank of a pond did not go into it: {:?}", s.server().animal_position(snake));
}

/// **A held player is never moved back, is told what holds them, and pulls
/// free**; the friend watching sees the coils round them all the while.
///
/// The hold used to be the server's alone: the held player's client walked
/// on as though nothing held it and was put back every time it got past the
/// hold -- nineteen `PositionCorrection`s in the four and a half seconds it
/// took to pull free, a snap of most of a block four times a second, the
/// only word on the screen the anticheat's "moved back", and the python's
/// coils left on the point where it took hold while the body pulled at the
/// rim beside them. Now the client is told (`ServerMessage::Held`), keeps
/// its body inside the hold, and says when it pulls (`ClientMessage::Struggle`).
#[test]
fn a_held_player_is_never_moved_back_and_pulls_free() {
    use crate::ui::keybinds::Action;
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    host.server().hold_wild_spawning();
    host.server().set_time_of_day(0.5);
    let (x0, z) = FIELD;
    host.stand_at(feet_on(x0, z));
    friend.stand_at(feet_on(x0 + 3, z + 4));
    host.until_both(&mut friend, 0.5, |_, _| false);
    let name = host.name.clone();
    let python = host
        .server()
        .spawn_animal(Species::Python, (x0 as f32 + 1.5, (GROUND + 1) as f32, z as f32 + 0.5))
        .expect("no python would come");
    let held = host.until_both(&mut friend, 6.0, |h, _| seen_animal(h, python).is_some_and(|(_, a)| a == Attitude::Gripping));
    assert!(held, "a python with a person beside it took no hold");
    let seized = host.server().position_named(&name).expect("the host");
    let told = |s: &Scenario| s.player.coils.is_some() && s.notice.as_ref().is_some_and(|(line, _)| line.contains('%'));
    assert!(host.until_both(&mut friend, 1.0, |h, _| told(h)), "the held player was never told they are held: {:?}", host.notice);
    let corrections = host.corrections.len();
    host.face(std::f32::consts::PI);
    host.hold(Action::Forward);
    let mut seconds = 0.0;
    let mut apart = 0.0f64;
    let mut frame = 0;
    while seen_animal(&host, python).is_some_and(|(_, a)| a == Attitude::Gripping) && seconds < 12.0 {
        host.frame();
        friend.frame();
        seconds += FRAME;
        frame += 1;
        // Where the friend draws the held body, and where the coils: after
        // the first half second, so the snapshots have caught up with the
        // first step into the hold.
        if seconds > 0.5 {
            if let (Some(body), Some((coils, _))) = (friend.remote.iter_positions().next(), seen_animal(&friend, python)) {
                apart = apart.max((body.x - coils.x).hypot(body.z - coils.z));
            }
        }
        if frame % 30 == 0 {
            host.shot(&format!("snakes/held_eye_{:02}", frame / 30));
            if let Some((at, _)) = seen_animal(&friend, python) {
                photograph(
                    &mut friend,
                    at + DVec3::new(-2.6, 2.2, 3.0),
                    at + DVec3::new(0.0, 0.6, 0.0),
                    &format!("snakes/held_friend_{:02}", frame / 30),
                );
            }
        }
    }
    assert!(
        host.corrections.len() == corrections,
        "the held player was moved back {} times: {:?}",
        host.corrections.len() - corrections,
        &host.corrections[corrections..]
    );
    assert!((2.5..=8.0).contains(&seconds), "pulling against the coils got a person out in {seconds:.2} s");
    assert!(apart < 0.3, "the friend saw the coils {apart:.2} from the body they held");
    let walked = host.until_both(&mut friend, 3.0, |h, _| {
        h.server().position_named(&name).is_some_and(|p| (p.0 - seized.0).hypot(p.2 - seized.2) > 2.0)
    });
    host.release(Action::Forward);
    assert!(walked, "the freed player still could not walk away");
    assert!(host.player.coils.is_none(), "the freed player is still kept in the coils");
    assert_eq!(host.corrections.len(), corrections, "the freed player was moved back: {:?}", &host.corrections[corrections..]);
}

/// **A python lets a rider go past**, the horse's legs between them. It took
/// hold of the rider at the saddle's height, then the server put them back
/// to the point every few frames while the horse carried them on -- fifteen
/// corrections in a second, then the anticheat's own for speed -- until they
/// were off the horse and on the ground, held by coils hanging a block up
/// in the air where the saddle had been.
#[test]
fn a_python_lets_a_rider_go_past() {
    use crate::ui::keybinds::Action;
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    s.server().set_time_of_day(0.5);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let horse = super::tests::saddled_horse(&mut s, x0, z, false);
    super::tests::mount(&mut s, horse);
    s.seconds(0.5);
    assert!(s.horseback.is_some(), "never got up on the horse");
    // A stride to the side of the line the horse walks, two ahead of it.
    let python = s
        .server()
        .spawn_animal(Species::Python, (x0 as f32 + 4.5, (GROUND + 1) as f32, z as f32 + 1.2))
        .expect("no python would come");
    s.face(0.0);
    s.hold(Action::Forward);
    s.hold(Action::Rein);
    let corrections = s.corrections.len();
    let mut gripped = false;
    for frame in 0..(60 * 4) {
        s.frame();
        gripped |= seen_animal(&s, python).is_some_and(|(_, a)| a == Attitude::Gripping);
        if frame == 50 {
            if let Some((at, _)) = seen_animal(&s, python) {
                photograph(&mut s, at + DVec3::new(-1.0, 3.2, 4.0), at, "snakes/a_rider_goes_past");
            }
        }
    }
    s.release_all();
    assert!(!gripped, "a python took hold of a rider on a horse");
    assert!(s.horseback.is_some(), "the rider was pulled off the horse");
    assert_eq!(s.corrections.len(), corrections, "the rider was moved back: {:?}", &s.corrections[corrections..]);
}

/// **A python holding somebody in the water is shown holding them**, and
/// holds them as it does on land. It was shown swimming -- being afloat
/// outranked every other pose (`Animal::attitude_now`) -- so a person seized
/// in a pond saw a snake lying in the water beside them, heard nothing take
/// hold, and a friend who came to help saw nothing to strike at.
#[test]
fn a_python_holding_somebody_in_the_water_is_shown_holding_them() {
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    s.server().set_time_of_day(0.5);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0 - 6, z));
    s.fill((x0 - 3, GROUND - 1, z - 3), (x0 + 4, GROUND, z + 3), t::BLOCK_WATER);
    s.stand_at((x0 as f64 + 0.5, GROUND as f64 - 0.5, z as f64 + 0.5));
    s.seconds(0.5);
    let python = s
        .server()
        .spawn_animal(Species::Python, (x0 as f32 + 2.0, GROUND as f32 - 1.0, z as f32 + 0.5))
        .expect("no python would come");
    let held = s.until(6.0, |s| seen_animal(s, python).is_some_and(|(_, a)| a == Attitude::Gripping));
    if let Some((at, _)) = seen_animal(&s, python) {
        photograph(&mut s, at + DVec3::new(-2.4, 2.4, 2.4), at, "snakes/held_in_the_water");
    }
    assert!(held, "a python beside a person in the water was never seen holding them: {:?}", seen_animal(&s, python));
    assert!(s.player.coils.is_some(), "the person held in the water was never told so");
}

/// **A person in a python's coils cannot climb onto a horse out of them.**
/// The mount used to be granted: the rider was put on the saddle with the
/// coils still round them, and then the server put them back to the point
/// of the hold every time the horse carried them past it -- the snap
/// `a_python_lets_a_rider_go_past` was written against, from the other side.
/// A horse is not a way out of the coils; the knife and the pull are.
#[test]
fn a_person_in_a_python_s_coils_cannot_climb_onto_a_horse_out_of_them() {
    use crate::ui::keybinds::Action;
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    s.server().set_time_of_day(0.5);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    // A friend beside the field, who sees what the server has.
    let mut friend = s.join("friend");
    friend.stand_at(feet_on(x0 + 1, z + 9));
    s.until_both(&mut friend, 0.5, |_, _| false);
    let python = s
        .server()
        .spawn_animal(Species::Python, (x0 as f32 - 1.0, (GROUND + 1) as f32, z as f32 + 0.5))
        .expect("no python would come");
    let held = s.until_both(&mut friend, 6.0, |s, _| seen_animal(s, python).is_some_and(|(_, a)| a == Attitude::Gripping));
    assert!(held, "a python with a person beside it took no hold");
    assert!(s.until_both(&mut friend, 1.0, |s, _| s.player.coils.is_some()), "the held player was never told they are held");
    // The horse brought up beside the held player only now, so the one thing
    // between them and the saddle is the coils: a horse left to graze while
    // the python closed in wandered out of reach, and its refusal proved
    // nothing.
    let feet = s.feet();
    let horse = super::tests::saddled_horse(&mut s, feet.x.floor() as i32, feet.z.floor() as i32, false);
    let corrections = s.corrections.len();
    s.send(ClientMessage::Mount { horse });
    // From beside them and from the held player's eye, every other frame:
    // the snap back to the coils is what this was, and it is a thing seen in
    // motion.
    let filming = std::env::var("PRIMITIVE_SCENARIO_SHOTS").is_ok();
    for frame in 0..(3.0 / FRAME) as usize {
        if frame == (1.0 / FRAME) as usize {
            s.face(0.0);
            s.hold(Action::Forward);
            s.hold(Action::Rein);
        }
        s.frame();
        friend.frame();
        if filming && frame % 2 == 0 {
            let at = DVec3::new(x0 as f64 + 1.0, f64::from(GROUND) + 1.0, z as f64 + 0.5);
            photograph(&mut friend, at + DVec3::new(-1.0, 2.4, 6.5), at, &format!("coils/side_{:03}", frame / 2));
            s.shot(&format!("coils/eye_{:03}", frame / 2));
        }
    }
    s.release_all();
    // On their own feet on the server: a saddle is a block higher than the
    // turf (`horse::RIDER_LIFT`). By name, for the friend is on it too.
    let name = s.name.clone();
    let feet = s.server().position_named(&name).expect("the held player");
    assert!(feet.1 < f64::from(GROUND) + 1.5, "a person held in a python's coils got up on a horse: feet at {feet:?}");
    assert!(s.horseback.is_none(), "the client rode a horse out of the coils");
    assert_eq!(s.corrections.len(), corrections, "the held player was moved back: {:?}", &s.corrections[corrections..]);
}
