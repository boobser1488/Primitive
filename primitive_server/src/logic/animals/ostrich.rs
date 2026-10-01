//! The ostrich's nest: who sits on it, when, and what they do to whoever
//! comes near it.
//!
//! ## The decision
//!
//! A flock of ostriches is nothing a person on foot can catch: it sees across
//! the whole savanna (`Species::awareness`) and outruns everything in the
//! world (`Species::run_speed`). What a person *can* reach is the nest -- a
//! scrape in the dry grass with a clutch of eggs in it, six meals apiece and a
//! shell that carries water (`types::BLOCK_OSTRICH_EGG`) -- and the nest is
//! watched.
//!
//! **A pair takes turns on it, the hen by day and the cock by night**, which
//! is the real birds' arrangement and the whole of the mechanic: the one whose
//! watch it is goes to the nest and sits, and the other grazes within sight of
//! it (`OFF_WATCH_RANGE`). The bird on watch that sees somebody come within
//! `NEST_GUARD` of the nest gets up and comes at them, and its kick is the
//! second hardest blow there is and throws a person back (the tick loop's
//! `KICK_SHOVE`). So there are three ways to the eggs, and each is a decision:
//!
//! * **wait for the change of watch** -- at dawn and at dusk the one on the
//!   nest gets up and the other has to walk over from where it was grazing,
//!   and for those few seconds the nest has nobody on it;
//! * **draw the bird off** -- it charges whoever it saw, not whoever is
//!   nearest the eggs, so one person shows themselves on the far side and the
//!   other walks in behind the charge;
//! * **take the kick**, and the eggs, and the walk home.
//!
//! A nest whose eggs are gone is left (`Watch` is dropped the first time the
//! bird finds it empty), and the flock is a flock again.

use super::*;
use primitive_shared::protocol::Attitude;
use primitive_shared::types::{eggs_in_nest, BLOCK_OSTRICH_NEST};

/// **How near a person may come to the nest before the bird on it stands up
/// and comes at them**, in blocks: further than a boar's temper and nearer
/// than a wolf's, so the nest is seen -- the bird sitting on it is two blocks
/// tall -- before it is reached.
pub(super) const NEST_GUARD: f32 = 9.0;

/// How near the nest the bird on watch has to be to be sitting on it.
const ON_THE_NEST: f32 = 1.0;

/// How far from the nest the bird off watch grazes: within sight of it, and
/// near enough that the change of watch is a walk of a few seconds and not a
/// minute.
const OFF_WATCH_RANGE: f32 = 12.0;

/// How many eggs a new scrape is laid with, at the least and the most.
pub(super) const CLUTCH: (u8, u8) = (3, primitive_shared::types::OSTRICH_CLUTCH);

/// A bird's share of a nest: where it is, and whether its watch is the day's
/// or the night's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Watch {
    pub nest: (i32, i32, i32),
    pub by_day: bool,
}

/// Whose watch it is at this hour.
fn on_watch(watch: Watch, time_of_day: f32) -> bool {
    watch.by_day != is_night(time_of_day)
}

/// **Is this bird minding its nest just now?** What its temper reads
/// (`woods::provoke_range`): on watch and at or near the nest, it fights; off
/// watch, or with no nest, it is a bird of the flock and runs like one.
pub(super) fn guarding(animal: &Animal) -> bool {
    animal.watching && animal.nest.is_some()
}

/// **What an ostrich with a nest thinks first.** `true` when it took the
/// thought: going to the nest, sitting on it, or keeping near it off watch.
/// `false` for one with no nest, and for one on watch that has seen somebody
/// at the nest -- whose temper is the shared mind's to work (`think_hunter`,
/// through `guarding` and `woods::provoke_range`).
pub(super) fn think_first(
    animal: &mut Animal,
    figures: &[Figure],
    world: &dyn BlockWorld,
    time_of_day: f32,
) -> bool {
    if animal.species != Species::Ostrich {
        return false;
    }
    let Some(watch) = animal.nest else {
        animal.watching = false;
        return false;
    };
    // **A scrape with nothing in it is not a nest**: robbed, or never laid.
    // One block read a thought for a bird that has one.
    let (nx, ny, nz) = watch.nest;
    let laid = world.block(nx, ny, nz).is_some_and(|b| primitive_shared::types::block_kind(b) == BLOCK_OSTRICH_NEST && eggs_in_nest(b) > 0);
    if !laid {
        animal.nest = None;
        animal.watching = false;
        if animal.attitude == Attitude::Resting {
            animal.attitude = Attitude::Easy;
        }
        return false;
    }
    let mine = on_watch(watch, time_of_day);
    animal.watching = mine;
    let nest = (nx as f32 + 0.5, nz as f32 + 0.5);
    let (dx, dz) = (nest.0 - animal.at().0, nest.1 - animal.at().2);
    let from_nest = dx.hypot(dz);
    if mine {
        // Somebody at the nest: the shared mind has it (see the doc).
        let threatened = figures.iter().any(|f| !f.asleep && (f.at.0 - nest.0).hypot(f.at.2 - nest.1) <= NEST_GUARD);
        if threatened || animal.angry_for > 0.0 {
            if animal.attitude == Attitude::Resting {
                animal.attitude = Attitude::Startled;
            }
            return false;
        }
        if from_nest <= ON_THE_NEST {
            // **On the nest**: down on it, legs folded, head up and watching.
            animal.mind = Mind::Idle;
            animal.attitude = Attitude::Resting;
            animal.velocity = (0.0, 0.0, 0.0);
            animal.next_thought = 1.0;
            return true;
        }
        // To the nest, at a walk: the change of watch is not a hurry, which
        // is the gap in it.
        go_toward(animal, dz.atan2(dx));
        return true;
    }
    if animal.attitude == Attitude::Resting && from_nest <= ON_THE_NEST {
        // Its watch is over: up, and off to graze.
        animal.attitude = Attitude::Easy;
    }
    if from_nest > OFF_WATCH_RANGE {
        go_toward(animal, dz.atan2(dx));
        return true;
    }
    false
}

fn go_toward(animal: &mut Animal, heading: f32) {
    animal.mind = Mind::Wander;
    animal.attitude = Attitude::Easy;
    animal.wants_yaw = heading;
    animal.target = None;
    animal.next_thought = 1.0;
}

#[cfg(test)]
mod tests {
    use super::super::snakes::tests::meadow;
    use super::*;

    const NOON: f32 = 0.5;
    const MIDNIGHT: f32 = 0.0;

    /// A scrape with a full clutch at the origin, a hen whose watch is the day
    /// and a cock whose watch is the night, and the world they stand in.
    fn nest_with_a_pair() -> (crate::logic::falling::tests::TestWorld, Animals, EntityId, EntityId) {
        let world = meadow(40);
        world.put(0, 21, 0, primitive_shared::types::ostrich_nest(primitive_shared::types::OSTRICH_CLUTCH));
        let mut animals = Animals::seeded(11);
        let hen = animals.spawn(Species::Ostrich, (0.5, 21.0, 0.5)).expect("hen");
        let cock = animals.spawn(Species::Ostrich, (6.5, 21.0, 0.5)).expect("cock");
        animals.find_mut_for_test(hen).expect("hen").nest = Some(Watch { nest: (0, 21, 0), by_day: true });
        animals.find_mut_for_test(cock).expect("cock").nest = Some(Watch { nest: (0, 21, 0), by_day: false });
        (world, animals, hen, cock)
    }

    /// **The hen sits by day and the cock by night**, and each goes to the
    /// nest when its watch comes round.
    #[test]
    fn an_ostrich_pair_takes_turns_on_the_nest_the_hen_by_day_and_the_cock_by_night() {
        let (world, mut animals, hen, cock) = nest_with_a_pair();
        let nobody = vec![(1, (-38.0, 21.0, -38.0))];
        let sitting = |animals: &Animals, id: EntityId| {
            let bird = animals.find(id).expect("bird");
            let EntityKind::Animal { attitude, .. } = bird.state().kind else { unreachable!() };
            attitude == Attitude::Resting && (bird.at().0 - 0.5).hypot(bird.at().2 - 0.5) <= ON_THE_NEST
        };
        for _ in 0..200 {
            animals.step(&world, &nobody, 0.05, NOON);
        }
        assert!(sitting(&animals, hen), "the hen is not on the nest at noon");
        assert!(!sitting(&animals, cock), "the cock is on the nest at noon");
        for _ in 0..600 {
            animals.step(&world, &nobody, 0.05, MIDNIGHT);
        }
        assert!(sitting(&animals, cock), "the cock is not on the nest at midnight");
        assert!(!sitting(&animals, hen), "the hen is still on the nest at midnight");
    }

    /// **The bird on the nest comes at whoever comes near it**, and kicks the
    /// one it went for -- not somebody else standing well off.
    #[test]
    fn an_ostrich_on_its_nest_charges_the_one_who_came_near_and_not_another() {
        let (world, mut animals, _, _) = nest_with_a_pair();
        let far = (2, (-30.0, 21.0, -30.0));
        for _ in 0..100 {
            animals.step(&world, &[far], 0.05, NOON);
        }
        let near = (1, (6.0, 21.0, 0.5));
        let mut kicked = Vec::new();
        for _ in 0..200 {
            kicked.extend(animals.step(&world, &[near, far], 0.05, NOON));
        }
        assert!(kicked.iter().any(|b| b.victim == 1 && b.species == Species::Ostrich), "nobody near the nest was kicked");
        assert!(kicked.iter().all(|b| b.victim == 1), "the bird kicked somebody who was nowhere near the nest");
    }

    /// **A robbed nest is let go**: once the eggs are gone the pair stop
    /// minding the scrape and are birds of the flock again.
    #[test]
    fn an_ostrich_stops_minding_a_nest_with_no_eggs_in_it() {
        let (world, mut animals, hen, _) = nest_with_a_pair();
        world.put(0, 21, 0, primitive_shared::types::ostrich_nest(0));
        for _ in 0..100 {
            animals.step(&world, &[(1, (-38.0, 21.0, -38.0))], 0.05, NOON);
        }
        assert!(animals.find(hen).expect("hen").nest.is_none(), "the hen still minds an empty scrape");
    }
}
