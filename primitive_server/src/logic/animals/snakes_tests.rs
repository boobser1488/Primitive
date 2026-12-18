use super::*;
use crate::logic::falling::tests::TestWorld;
use primitive_shared::types::{BLOCK_AIR, BLOCK_GRASS, BLOCK_STONE};

const NOON: f32 = 0.5;

/// A flat world of grass at y = 20 with air above, out to `span` either
/// side: the ground the new animals' tests stand on.
pub(in crate::logic::animals) fn meadow(span: i32) -> TestWorld {
    let world = TestWorld::default();
    for z in -span..=span {
        for x in -span..=span {
            world.put(x, 19, z, BLOCK_STONE);
            world.put(x, 20, z, BLOCK_GRASS);
            for y in 21..32 {
                world.put(x, y, z, BLOCK_AIR);
            }
        }
    }
    world
}

/// Somebody standing far off, so nothing is forgotten and nothing is
/// frightened.
pub(in crate::logic::animals) fn far_off() -> Vec<(PlayerId, (f32, f32, f32))> {
    vec![(1, (-22.0, 21.0, -22.0))]
}

/// A snake on flat ground in the spring, and a player standing
/// `distance` east of it: what it does about them over `seconds`.
fn meet(species: Species, distance: f32, time_of_day: f32, seconds: f32) -> (Animals, EntityId, Vec<Blow>) {
    let world = meadow(24);
    let mut animals = Animals::seeded(7);
    let id = animals.spawn(species, (0.5, 21.0, 0.5)).expect("snake");
    let player = (1, (0.5 + distance, 21.0, 0.5));
    let mut blows = Vec::new();
    let ticks = (seconds / 0.05) as usize;
    for _ in 0..ticks {
        blows.extend(animals.step(&world, &[player], 0.05, time_of_day));
    }
    (animals, id, blows)
}

/// **A grass snake never bites anybody**, and every snake that bites
/// bites whoever stands within its reach -- the python by taking hold.
#[test]
fn a_grass_snake_never_bites_and_every_other_snake_bites_whoever_stands_within_its_reach() {
    let (_, _, blows) = meet(Species::GrassSnake, 0.9, NOON, 10.0);
    assert!(blows.is_empty(), "a grass snake bit somebody: {blows:?}");
    for species in [Species::Adder, Species::SandViper, Species::Cobra, Species::RatSnake] {
        let (_, _, blows) = meet(species, species.provoke_range() * 0.7, NOON, 6.0);
        assert!(blows.iter().any(|b| b.species == species && b.victim == 1), "a {} let a person stand in its reach", species.name());
    }
    let (animals, id, blows) = meet(Species::Python, 1.0, NOON, 3.0);
    assert!(blows.iter().any(|b| b.species == Species::Python), "a python squeezed nobody");
    assert!(animals.find(id).expect("python").grip.is_some(), "a python bit and did not hold");
}

/// **The venoms are three strengths**, and only the three venomous snakes
/// have one: the cobra's the longest and the adder's the shortest.
#[test]
fn the_harmless_snakes_carry_no_venom_and_the_three_venoms_differ_in_strength() {
    for species in [Species::GrassSnake, Species::Python, Species::RatSnake] {
        assert_eq!(species.venom(), 0.0, "a {} is venomous", species.name());
    }
    assert!(Species::Adder.venom() > 0.0);
    assert!(Species::SandViper.venom() > Species::Adder.venom());
    assert!(Species::Cobra.venom() > Species::SandViper.venom());
    // ...and a boot takes most of a sand viper's.
    const { assert!(primitive_shared::animals::SHOD_VENOM < 0.5) };
}

/// **A cobra warns before it strikes**: a person who comes inside its reach
/// and steps out again before `COBRA_PATIENCE` is never bitten, and one who
/// stays is.
#[test]
fn a_cobra_rears_at_a_person_and_strikes_only_one_who_stays() {
    let world = meadow(24);
    let mut animals = Animals::seeded(3);
    let id = animals.spawn(Species::Cobra, (0.5, 21.0, 0.5)).expect("cobra");
    // In for most of a second, out again.
    let mut reared = false;
    for tick in 0..60 {
        let x = if tick < 16 { 2.5 } else { 9.0 };
        let blows = animals.step(&world, &[(1, (0.5 + x, 21.0, 0.5))], 0.05, NOON);
        assert!(blows.is_empty(), "the cobra struck a person who was backing off");
        if let EntityKind::Animal { attitude, .. } = animals.find(id).expect("cobra").state().kind {
            reared |= attitude == Attitude::Warning;
        }
    }
    assert!(reared, "the cobra never spread its hood");
    // In, and staying.
    let mut struck = false;
    for _ in 0..120 {
        struck |= !animals.step(&world, &[(1, (2.5, 21.0, 0.5))], 0.05, NOON).is_empty();
    }
    assert!(struck, "the cobra let a person stand in its reach for six seconds");
}

/// **A python lets go when it is beaten off**, and not before: the held
/// person is kept where they were seized, and enough blows free them.
#[test]
fn a_python_holds_who_it_seizes_until_it_has_taken_enough_blows() {
    let world = meadow(24);
    let mut animals = Animals::seeded(5);
    let id = animals.spawn(Species::Python, (0.5, 21.0, 0.5)).expect("python");
    let player = (1, (1.5, 21.0, 0.5));
    let mut held = false;
    for _ in 0..40 {
        animals.step(&world, &[player], 0.05, NOON);
        held |= animals.take_holds().iter().any(|&(who, _, _)| who == 1);
    }
    assert!(held, "the python took hold of nobody");
    // Punches: each is what a fist gets through its hide.
    let mut punches = 0;
    while animals.find(id).expect("python").grip.is_some() && punches < 20 {
        animals.strike(id, player.1, 3.0, 1.5);
        punches += 1;
    }
    assert!(animals.find(id).expect("python").grip.is_none(), "twenty punches did not free anybody");
    assert!(punches >= 3, "a python let go after {punches} punches: that is no grip");
    // ...and a spear does it in one.
    let id = animals.spawn(Species::Python, (10.5, 21.0, 0.5)).expect("python");
    let other = (2, (11.5, 21.0, 0.5));
    for _ in 0..40 {
        animals.step(&world, &[other], 0.05, NOON);
    }
    assert!(animals.find(id).expect("python").grip.is_some(), "the second python took hold of nobody");
    animals.strike(id, other.1, 3.0, 8.6);
    assert!(animals.find(id).expect("python").grip.is_none(), "a spear thrust did not free anybody");
}

/// **A sand viper is under the sand by day**, and out after dark.
#[test]
fn a_sand_viper_lies_buried_by_day_and_comes_up_by_night() {
    let world = meadow(24);
    let mut animals = Animals::seeded(9);
    let id = animals.spawn(Species::SandViper, (0.5, 21.0, 0.5)).expect("viper");
    for _ in 0..60 {
        animals.step(&world, &far_off(), 0.05, NOON);
    }
    let EntityKind::Animal { attitude, .. } = animals.find(id).expect("viper").state().kind else { unreachable!() };
    assert_eq!(attitude, Attitude::Hiding, "a sand viper lay on top of the sand at noon");
    for _ in 0..120 {
        animals.step(&world, &far_off(), 0.05, 0.95);
    }
    let EntityKind::Animal { attitude, .. } = animals.find(id).expect("viper").state().kind else { unreachable!() };
    assert_ne!(attitude, Attitude::Hiding, "a sand viper stayed under the sand at midnight");
}

/// **The coils close only on what the python can touch.** A person a floor
/// above it, or the other side of a wall a stride away, is within its reach
/// on the flat and is never seized; the same person in the open beside it is.
#[test]
fn a_python_never_seizes_a_person_behind_a_wall_or_on_the_floor_above_it() {
    // A wall of stone between them, two high, at x = 1.
    let walled = meadow(24);
    for y in 21..23 {
        for z in -2..=2 {
            walled.put(1, y, z, BLOCK_STONE);
        }
    }
    let mut animals = Animals::seeded(5);
    let id = animals.spawn(Species::Python, (0.5, 21.0, 0.5)).expect("python");
    for _ in 0..80 {
        animals.step(&walled, &[(1, (2.1, 21.0, 0.5))], 0.05, NOON);
    }
    assert!(animals.find(id).expect("python").grip.is_none(), "a python seized a person through a wall");

    // A floor of stone over it, and the person standing on it.
    let floored = meadow(24);
    for z in -3..=3 {
        for x in -3..=3 {
            floored.put(x, 23, z, BLOCK_STONE);
        }
    }
    let mut animals = Animals::seeded(5);
    let id = animals.spawn(Species::Python, (0.5, 21.0, 0.5)).expect("python");
    for _ in 0..80 {
        animals.step(&floored, &[(1, (1.3, 24.0, 0.5))], 0.05, NOON);
    }
    assert!(animals.find(id).expect("python").grip.is_none(), "a python seized a person on the floor above it");

    // ...and in the open, beside it, it does.
    let (animals, id, _) = meet(Species::Python, 1.0, NOON, 3.0);
    assert!(animals.find(id).expect("python").grip.is_some(), "a python in the open seized nobody");
}

/// **A python's coils go with the body they hold**, as far as the hold lets
/// the body go. They stayed on the point where it took hold while the one
/// held twisted up to `GRIP_HOLD` from it -- and a body pulling against the
/// hold is at its rim the whole time, so a friend saw a ring of coils with
/// nobody in it and the person standing beside it.
#[test]
fn a_python_s_coils_go_with_the_body_they_hold() {
    let world = meadow(24);
    let mut animals = Animals::seeded(5);
    let id = animals.spawn(Species::Python, (0.5, 21.0, 0.5)).expect("python");
    let mut player = (1, (1.5, 21.0, 0.5));
    for _ in 0..40 {
        animals.step(&world, &[player], 0.05, NOON);
    }
    let at = animals.find(id).expect("python").grip.expect("the python took hold of nobody").at;
    // A twist inside the hold: the coils are on the body.
    player.1 = (at.0 as f32 + 0.4, 21.0, at.2 as f32);
    animals.step(&world, &[player], 0.05, NOON);
    let coils = animals.find(id).expect("python").position;
    assert!(
        (coils.0 - f64::from(player.1 .0)).abs() < 0.01 && (coils.2 - at.2).abs() < 0.01,
        "a body 0.4 from where it was seized had the coils at {coils:?}, seized at {at:?}"
    );
    // A pull past it: the coils at the rim, on the side the body is.
    player.1 = (at.0 as f32 + 2.0, 21.0, at.2 as f32);
    animals.step(&world, &[player], 0.05, NOON);
    let coils = animals.find(id).expect("python").position;
    assert!(
        (coils.0 - at.0 - f64::from(GRIP_HOLD)).abs() < 0.01 && (coils.1 - at.1).abs() < 0.01,
        "a body pulling past the hold had the coils at {coils:?}, seized at {at:?}"
    );
}

/// **A python holding somebody in the water shows it**: the coils, not a
/// swimming snake (`Animal::attitude_now`, where being afloat outranked every
/// other pose and hid the hold from everybody looking).
#[test]
fn a_python_holding_somebody_in_the_water_shows_its_coils() {
    let world = meadow(24);
    for z in -4..=4 {
        for x in -4..=4 {
            world.put(x, 18, z, BLOCK_STONE);
            world.put(x, 19, z, primitive_shared::types::BLOCK_WATER);
            world.put(x, 20, z, primitive_shared::types::BLOCK_WATER);
        }
    }
    let mut animals = Animals::seeded(5);
    let id = animals.spawn(Species::Python, (0.5, 19.6, 0.5)).expect("python");
    let player = (1, (1.5, 19.6, 0.5));
    for _ in 0..60 {
        animals.step(&world, &[player], 0.05, NOON);
    }
    let python = animals.find(id).expect("python");
    assert!(python.grip.is_some(), "a python in the water took hold of nobody beside it");
    assert!(python.afloat, "the python was not in the water, which proves nothing");
    let EntityKind::Animal { attitude, .. } = python.state().kind else { unreachable!() };
    assert_eq!(attitude, Attitude::Gripping, "a python holding somebody in the water was shown {attitude:?}");
}

/// **Pulling away gets a person out, slowly.** Every pull against the hold --
/// said by the client (`ClientMessage::Struggle`) or put back by the server
/// -- counts, at most four a second: a person who only
/// pulls is free within about four seconds and not in one.
#[test]
fn a_person_who_keeps_pulling_against_a_python_gets_free_in_a_few_seconds() {
    let world = meadow(24);
    let mut animals = Animals::seeded(5);
    let id = animals.spawn(Species::Python, (0.5, 21.0, 0.5)).expect("python");
    let player = (1, (1.5, 21.0, 0.5));
    for _ in 0..40 {
        animals.step(&world, &[player], 0.05, NOON);
    }
    assert!(animals.find(id).expect("python").grip.is_some(), "the python took hold of nobody");
    let mut seconds = 0.0;
    while animals.find(id).expect("python").grip.is_some() && seconds < 20.0 {
        animals.step(&world, &[player], 0.05, NOON);
        // Pulled back every tick: as hard as anybody can pull.
        animals.struggle(1);
        seconds += 0.05;
    }
    assert!(animals.find(id).expect("python").grip.is_none(), "twenty seconds of pulling did not get anybody out");
    assert!((2.5..=6.0).contains(&seconds), "pulling got a person out in {seconds:.2} s");
}
