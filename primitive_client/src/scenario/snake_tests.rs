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
