//! The frights an animal is told of: a herd-mate shot, an arrow at its feet,
//! and the run and the watch after being shot at. See `fright`.

use super::super::*;
use crate::logic::falling::tests::TestWorld;
use primitive_shared::types::{BLOCK_AIR, BLOCK_GRASS};

const NOON: f32 = 0.5;
const DT: f32 = 0.05;

/// Grass at y = 20 out to `span` either side of the origin.
fn meadow(span: i32) -> TestWorld {
    let world = TestWorld::default();
    for z in -span..=span {
        for x in -span..=span {
            world.put(x, 20, z, BLOCK_GRASS);
            for y in 21..26 {
                world.put(x, y, z, BLOCK_AIR);
            }
        }
    }
    world
}

fn x_of(animals: &Animals, id: EntityId) -> f32 {
    animals.find(id).expect("forgotten: it ran out past DESPAWN_DISTANCE").at().0
}

/// Three deer grazing round the origin, and an archer forty blocks west of
/// them -- out past everything a deer can see, hear or smell.
fn a_herd(animals: &mut Animals) -> Vec<EntityId> {
    [(0.5, 0.5), (4.5, 3.5), (3.5, -4.5)]
        .into_iter()
        .map(|(x, z)| animals.spawn(Species::Deer, (x, 21.0, z)).expect("deer"))
        .collect()
}

const ARCHER: (f32, f32, f32) = (-40.0, 21.0, 0.5);

/// One arrow into the first deer, from the archer.
fn shoot(animals: &mut Animals, id: EntityId, damage: f32) -> Struck {
    let at = animals.find(id).expect("alive").at();
    let at = (at.0 - 0.3, at.1 + 0.9, at.2);
    let struck = animals.strike(id, (at.0 - 1.0, at.1, at.2), 2.5, damage);
    animals.shot_by(id, Species::Deer, at, 1, ARCHER);
    struck
}

#[test]
fn a_deer_shot_from_out_of_its_sight_takes_the_herd_with_it_away_from_the_archer() {
    let world = meadow(140);
    let mut animals = Animals::seeded(3);
    let herd = a_herd(&mut animals);
    let before: Vec<f32> = herd.iter().map(|&id| x_of(&animals, id)).collect();
    shoot(&mut animals, herd[0], 4.0);
    let archer = [(1, ARCHER)];
    for _ in 0..(6.0 / DT) as usize {
        animals.step(&world, &archer, DT, NOON);
    }
    for (i, &id) in herd.iter().enumerate() {
        let gone = x_of(&animals, id) - before[i];
        assert!(gone > 12.0, "deer {i} went {gone:.1} blocks away from the archer in six seconds");
    }
}

#[test]
fn a_killed_deer_still_alarms_the_herd() {
    let world = meadow(140);
    let mut animals = Animals::seeded(4);
    let herd = a_herd(&mut animals);
    let struck = shoot(&mut animals, herd[0], 1000.0);
    assert!(matches!(struck, Struck::Killed { .. }), "{struck:?}");
    for _ in 0..(1.5 / DT) as usize {
        animals.step(&world, &[(1, ARCHER)], DT, NOON);
    }
    for &id in &herd[1..] {
        assert_eq!(animals.find(id).expect("alive").mind, Mind::Flee, "a herd-mate grazed on beside the kill");
    }
}

#[test]
fn a_herd_shot_into_runs_its_whole_flight_and_not_one_burst() {
    let world = meadow(140);
    let mut animals = Animals::seeded(5);
    let herd = a_herd(&mut animals);
    shoot(&mut animals, herd[0], 4.0);
    for _ in 0..(20.0 / DT) as usize {
        animals.step(&world, &[(1, ARCHER)], DT, NOON);
    }
    for (i, &id) in herd.iter().enumerate() {
        let off = x_of(&animals, id) - ARCHER.0;
        assert!(off > 55.0, "deer {i} stopped {off:.1} blocks from the archer");
    }
}

#[test]
fn a_herd_shot_at_keeps_away_from_a_hunter_walking_after_it_in_the_open() {
    let world = meadow(220);
    let mut animals = Animals::seeded(6);
    let herd = a_herd(&mut animals);
    shoot(&mut animals, herd[0], 4.0);
    for _ in 0..(20.0 / DT) as usize {
        animals.step(&world, &[(1, ARCHER)], DT, NOON);
    }
    // Then he walks after them, straight at the middle of the herd, at a
    // walk: a man in plain view on open grass.
    let mut hunter = ARCHER;
    let mut nearest = f32::INFINITY;
    for _ in 0..(40.0 / DT) as usize {
        let (cx, cz) = herd.iter().fold((0.0, 0.0), |s, &id| {
            let at = animals.find(id).expect("alive").at();
            (s.0 + at.0 / 3.0, s.1 + at.2 / 3.0)
        });
        let (dx, dz) = (cx - hunter.0, cz - hunter.2);
        let d = dx.hypot(dz).max(1e-3);
        hunter = (hunter.0 + dx / d * 4.0 * DT, hunter.1, hunter.2 + dz / d * 4.0 * DT);
        animals.step(&world, &[(1, hunter)], DT, NOON);
        for &id in &herd {
            let at = animals.find(id).expect("alive").at();
            nearest = nearest.min((at.0 - hunter.0).hypot(at.2 - hunter.2));
        }
    }
    assert!(nearest > 20.0, "the herd let the hunter walk to {nearest:.1} blocks of it across open grass");
}

#[test]
fn an_arrow_landing_beside_a_grazing_deer_sends_it_off_away_from_the_shaft() {
    let world = meadow(80);
    let mut animals = Animals::seeded(7);
    let deer = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    let shaft = (2.5, 21.0, 0.5);
    assert_eq!(animals.startle_near(shaft, Some(1)), 1);
    for _ in 0..(2.0 / DT) as usize {
        animals.step(&world, &[(1, ARCHER)], DT, NOON);
    }
    assert_eq!(animals.find(deer).expect("alive").mind, Mind::Flee);
    assert!(x_of(&animals, deer) < -3.0, "it ran to {:.1}, not away from the shaft", x_of(&animals, deer));
}

#[test]
fn an_arrow_landing_a_few_blocks_off_lifts_a_head_and_a_second_one_sends_it() {
    let world = meadow(80);
    let mut animals = Animals::seeded(8);
    let deer = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    animals.startle_near((5.5, 21.0, 0.5), Some(1));
    for _ in 0..(0.6 / DT) as usize {
        animals.step(&world, &[(1, ARCHER)], DT, NOON);
    }
    assert_eq!(animals.find(deer).expect("alive").mind, Mind::Watch, "a shaft five blocks off was not even looked at");
    animals.startle_near((5.5, 21.0, 1.5), Some(1));
    for _ in 0..(0.6 / DT) as usize {
        animals.step(&world, &[(1, ARCHER)], DT, NOON);
    }
    assert_eq!(animals.find(deer).expect("alive").mind, Mind::Flee, "a second shaft beside a watching deer did not send it");
}

#[test]
fn a_boar_is_not_sent_running_by_a_shaft_at_its_feet() {
    let mut animals = Animals::seeded(9);
    let boar = animals.spawn(Species::Boar, (0.5, 21.0, 0.5)).expect("boar");
    assert_eq!(animals.startle_near((1.5, 21.0, 0.5), Some(1)), 0);
    assert!(!animals.is_alarmed(boar));
}
