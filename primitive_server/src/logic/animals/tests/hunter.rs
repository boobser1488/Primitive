//! Cover, memory, the pack and the charge: the tests of `hunter.rs` and of
//! the half of `mind.rs` that runs from it. A child of `animals::tests`, so
//! the meadows and the helpers above are in scope.

use super::*;

#[test]
fn deer_detour_round_beds_but_can_escape_across_them_and_avoid_spines() {
    use primitive_shared::types::BLOCK_FARMLAND;
    let world = meadow(12);
    let mut animals = Animals::seeded(61);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).unwrap();
    let deer = animals.find(id).unwrap();
    assert!(way_is_open(&world, deer, 0.0));
    world.put(1, 20, 0, BLOCK_FARMLAND);
    assert_ne!(open_heading(&world, deer, 0.0), 0.0);
    assert_eq!(clear_run(&world, deer, 0.0, 2.0), 2.0);
    world.put(1, 21, 0, primitive_shared::opuntia::CUTTING);
    assert_eq!(clear_run(&world, deer, 0.0, 2.0), 0.0);
}

// ---- cover, memory, the pack and the charge ----

/// A stand of leaves three high, five by five, at `x0..=x0+4`,
/// `z0..=z0+4`. Solid: a deer cannot get into it, which is what
/// makes it a thing to run *to* and then *round*.
fn copse(world: &TestWorld, x0: i32, z0: i32) {
    use primitive_shared::types::BLOCK_LEAVES;
    for z in z0..=z0 + 4 {
        for x in x0..=x0 + 4 {
            for y in 21..=23 {
                world.put(x, y, z, BLOCK_LEAVES);
            }
        }
    }
}

/// The shortest signed turn from `from` to `to`, in radians.
pub(super) fn swing(from: f32, to: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let delta = (to - from).rem_euclid(TAU);
    if delta > PI {
        delta - TAU
    } else {
        delta
    }
}

#[test]
fn a_fleeing_deer_makes_for_the_trees_and_stops_once_it_is_out_of_sight() {
    // **Part one: where it runs.** A bolt used to be straight away
    // from the player and nothing else. Here the player is due west
    // of the deer, so straight away is due east across open grass --
    // and there is a copse off to the north-east. The deer should
    // set off for the copse, which is a heading a player cannot
    // pre-aim down.
    let world = meadow(40);
    copse(&world, 4, 5);
    let mut animals = Animals::seeded(61);
    let id = animals.spawn(Species::Deer, (3.5, 21.0, 0.5)).expect("deer");
    let hunter = player((0.5, 21.0, 0.5));
    let mut ticks = 0;
    while animals.find(id).expect("alive").mind != Mind::Flee {
        animals.step(&world, &hunter, 0.05, NOON);
        ticks += 1;
        assert!(ticks < 60, "it never noticed a person three blocks away");
    }
    let deer = animals.find(id).expect("alive");
    assert!(deer.cover.is_some(), "it saw no cover in a copse five blocks off");
    // A second and a quarter. It was a second when a frightened deer could
    // be facing the person and running for the trees in the same tick; now
    // it checks and comes round before it goes (`motion::turn`,
    // `brake_for_turn`), and at one second it was a hand short of the line
    // on its way north-east -- the direction this asks about, a stride
    // later.
    for _ in 0..25 {
        animals.step(&world, &hunter, 0.05, NOON);
    }
    let deer = animals.find(id).expect("alive");
    assert!(
        deer.at().2 > 2.0,
        "it ran straight down the line instead of for the trees: {:?}",
        deer.at()
    );

    // **Part two: when it stops.** A deer that cannot be seen
    // through a wall of leaves gives up running after
    // `HIDDEN_SECONDS`, even with the player well inside its
    // awareness. The same pen, the same distances, and a player who
    // stands on top of the wall -- and so can see over it -- keeps
    // it running: the difference between the two is the line of
    // sight and nothing else.
    let penned = |player_at: (f32, f32, f32)| -> bool {
        use primitive_shared::types::BLOCK_LEAVES;
        let world = meadow(40);
        // A leafy pen, eight by eight inside, walls two high.
        for i in -1..=8 {
            for y in 21..=22 {
                world.put(i, y, -1, BLOCK_LEAVES);
                world.put(i, y, 8, BLOCK_LEAVES);
                world.put(-1, y, i, BLOCK_LEAVES);
                world.put(8, y, i, BLOCK_LEAVES);
            }
        }
        let mut animals = Animals::seeded(62);
        let id = animals.spawn(Species::Deer, (4.0, 21.0, 4.0)).expect("deer");
        {
            let deer = animals.animals.iter_mut().find(|a| a.id == id).expect("alive");
            deer.mind = Mind::Flee;
            deer.target = Some(1);
            deer.next_thought = 0.5;
        }
        let hunter = player(player_at);
        // Ten seconds: three to be hidden for, and time for the
        // thought that notices.
        for _ in 0..200 {
            animals.step(&world, &hunter, 0.05, NOON);
            if animals.find(id).expect("alive").mind != Mind::Flee {
                return true;
            }
        }
        false
    };
    // Six blocks off, on the ground, behind the leaves: inside a
    // deer's awareness, outside its sight.
    assert!(
        penned((-4.0, 21.0, 4.0)),
        "a deer that could not be seen for ten seconds never stopped running"
    );
    // ...and standing on the wall, looking down into the pen.
    assert!(
        !penned((-1.5, 23.0, 4.0)),
        "a deer in plain view of somebody six blocks away gave up and grazed"
    );
}


/// A leafy canopy at y = 24 over the square from `(x0, z0)` to
/// `(x0 + 8, z0 + 8)`, with nothing under it: shade to stand in, and
/// nothing an animal has to walk round to get there.
fn awning(world: &TestWorld, x0: i32, z0: i32) {
    use primitive_shared::types::BLOCK_LEAVES;
    for z in z0..=z0 + 8 {
        for x in x0..=x0 + 8 {
            world.put(x, 24, z, BLOCK_LEAVES);
        }
    }
}

#[test]
fn a_grazing_animal_puts_its_head_down_and_lifts_it_again() {
    // The bout. A deer standing in grass is not a deer with its nose in
    // the ground for the rest of the afternoon: it takes a few mouthfuls
    // and then stands up and looks round, because a head in the grass
    // cannot see a wolf. See `graze`'s feeding branch.
    let world = meadow(40);
    let mut animals = Animals::seeded(91);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    // Out of every sense a deer has and well inside `DESPAWN_DISTANCE`: at
    // ninety blocks a deer that grazed six blocks the wrong way in three
    // minutes was forgotten, and the test asked a missing deer about its
    // head.
    let far = player((0.5, 21.0, 60.0));
    let mut fed = 0;
    let mut looked = 0;
    for _ in 0..4000 {
        animals.step(&world, &far, 0.05, NOON);
        match animals.find(id).expect("alive").attitude_now() {
            primitive_shared::protocol::Attitude::Feeding => fed += 1,
            primitive_shared::protocol::Attitude::Alert => looked += 1,
            _ => {}
        }
    }
    assert!(fed > 0, "it never put its head down in three minutes of grass");
    assert!(looked > 0, "it fed for three minutes without once looking up");
}

#[test]
fn a_running_animal_never_has_its_head_in_the_grass() {
    // `Animal::attitude_now`'s whole job. The decision sites write the
    // attitude and `bolt` is reached from five of them; what this asks is
    // the rule rather than the bookkeeping, so it startles a grazing deer
    // and watches the body rather than the mind.
    let world = meadow(60);
    let mut animals = Animals::seeded(92);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    let hunter = player((6.5, 21.0, 0.5));
    for _ in 0..600 {
        animals.step(&world, &hunter, 0.05, NOON);
        let deer = animals.find(id).expect("alive");
        let speed = deer.velocity.0.hypot(deer.velocity.2);
        if speed > STANDING_STILL {
            assert!(
                !matches!(
                    deer.attitude_now(),
                    primitive_shared::protocol::Attitude::Feeding
                        | primitive_shared::protocol::Attitude::Drinking
                        | primitive_shared::protocol::Attitude::Dozing
                ),
                "it was moving at {speed:.2} blocks a second with its head down"
            );
        }
    }
}

#[test]
fn a_herd_in_the_shade_at_noon_settles_and_the_same_herd_in_the_open_does_not() {
    // See `MIDDAY_REST`: the middle of the day is spent lying up, and
    // only where there is shade to lie up in. The two runs differ by the
    // canopy and by nothing else -- same seed, same ground, same hour --
    // which is what makes the shade the cause rather than the weather.
    let dozing = |shaded: bool| {
        let world = meadow(40);
        if shaded {
            awning(&world, -4, -4);
        }
        let mut animals = Animals::seeded(93);
        let mut ids = Vec::new();
        for (x, z) in [(0.5, 0.5), (2.5, 1.5), (-1.5, 2.5), (1.5, -2.5)] {
            ids.push(animals.spawn(Species::Deer, (x, 21.0, z)).expect("deer"));
        }
        let far = player((0.5, 21.0, 90.0));
        let mut ticks = 0;
        for _ in 0..4000 {
            animals.step(&world, &far, 0.05, NOON);
            ticks += ids
                .iter()
                .filter(|&&id| {
                    animals.find(id).map(Animal::attitude_now)
                        == Some(primitive_shared::protocol::Attitude::Dozing)
                })
                .count();
        }
        ticks
    };
    let under_the_trees = dozing(true);
    let in_the_open = dozing(false);
    assert_eq!(in_the_open, 0, "deer in an open meadow lay up at noon anyway");
    assert!(
        under_the_trees > 0,
        "four deer under a canopy spent three minutes of noon without one of them resting"
    );
}

#[test]
fn a_running_animal_that_turns_hard_loses_speed_doing_it() {
    // See `TURN_COST`. Two deer, both fleeing, one down a straight line
    // and one sent round a right angle half way: the one that turned has
    // to be slower over the same stretch of time, and it has to get its
    // speed back once it is pointing the way it is going again.
    let run = |turn: bool| {
        let world = meadow(80);
        let mut animals = Animals::seeded(94);
        let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
        let far = player((0.5, 21.0, 70.0));
        let mut slowest = f32::MAX;
        for tick in 0..60 {
            if let Some(deer) = animals.find_mut_for_test(id) {
                deer.mind = Mind::Flee;
                deer.next_thought = 1.0;
                // East for the first second and a half, then north --
                // or east the whole way.
                deer.wants_yaw = if turn && tick >= 30 {
                    std::f32::consts::FRAC_PI_2
                } else {
                    0.0
                };
            }
            animals.step(&world, &far, 0.05, NOON);
            if tick >= 30 {
                let deer = animals.find(id).expect("alive");
                slowest = slowest.min(deer.velocity.0.hypot(deer.velocity.2));
            }
        }
        let deer = animals.find(id).expect("alive");
        (slowest, deer.velocity.0.hypot(deer.velocity.2))
    };
    let (straight_slowest, _) = run(false);
    let (turned_slowest, turned_end) = run(true);
    assert!(
        turned_slowest < straight_slowest * 0.9,
        "the one that turned never dropped below {turned_slowest:.2} against {straight_slowest:.2} for the one that did not"
    );
    assert!(
        turned_end > turned_slowest * 1.2,
        "it came out of the turn at {turned_end:.2} and never got its speed back"
    );
}

#[test]
fn a_heavy_animal_takes_longer_to_get_going_than_a_light_one() {
    // See `nimbleness`. Both are set running from a standstill down the
    // same open meadow; what is compared is how much of its own top speed
    // each has after half a second, so the answer is about the body and
    // not about which of them is faster.
    let fraction_after = |species: Species| {
        let world = meadow(60);
        let mut animals = Animals::seeded(95);
        let id = animals.spawn(species, (0.5, 21.0, 0.5)).expect("spawned");
        let far = player((0.5, 21.0, 90.0));
        for _ in 0..10 {
            if let Some(beast) = animals.find_mut_for_test(id) {
                beast.mind = Mind::Flee;
                beast.wants_yaw = 0.0;
                beast.yaw = 0.0;
                beast.next_thought = 1.0;
            }
            animals.step(&world, &far, 0.05, NOON);
        }
        let beast = animals.find(id).expect("alive");
        beast.velocity.0.hypot(beast.velocity.2) / (species.run_speed() * beast.pace)
    };
    let hare = fraction_after(Species::Hare);
    let bear = fraction_after(Species::Bear);
    assert!(
        hare > bear * 1.15,
        "a hare was {hare:.2} of the way to its run in half a second and a bear {bear:.2}"
    );
}

#[test]
fn a_herd_left_alone_for_five_minutes_stays_together_and_never_stands_in_itself() {
    // The two halves of what a herd is, and they pull against each other:
    // cohesion without spacing is a heap on one block, spacing without
    // cohesion is four animals that wander off in four directions. Both,
    // for five minutes of nobody watching. See `HERD_COMFORT` and
    // `PERSONAL_SPACE`.
    let world = meadow(80);
    let mut animals = Animals::seeded(96);
    let ids: Vec<EntityId> = [(0.5, 0.5), (3.5, 1.5), (-2.5, 2.5), (1.5, -3.5), (-3.5, -1.5)]
        .iter()
        .map(|&(x, z)| animals.spawn(Species::Deer, (x, 21.0, z)).expect("deer"))
        .collect();
    // Forty blocks off: three times a deer's awareness, so nothing here
    // has ever heard of them, and well inside `DESPAWN_DISTANCE`, so a
    // herd that drifts a few dozen blocks over five minutes is still a
    // herd rather than an empty list.
    let far = player((0.5, 21.0, 40.0));
    let mut widest: f32 = 0.0;
    let mut closest = f32::MAX;
    for _ in 0..6000 {
        animals.step(&world, &far, 0.05, NOON);
        let at: Vec<(f32, f32, f32)> = ids.iter().map(|&id| animals.find(id).expect("alive").at()).collect();
        for (i, a) in at.iter().enumerate() {
            for b in &at[i + 1..] {
                widest = widest.max(apart(*a, *b));
                closest = closest.min(apart(*a, *b));
            }
        }
    }
    assert!(
        widest < HERD_RADIUS * 2.0,
        "the herd spread to {widest:.1} blocks across, which is not a herd"
    );
    // The bodies are the floor, not the steering: see `Animals::unstack`.
    // Half a block is inside `PERSONAL_SPACE`, which is the rule about
    // where a deer *wants* to stand, and outside the sum of two half
    // widths, which is the rule about where one *can*.
    assert!(
        closest > 0.6,
        "two deer got within {closest:.2} blocks of each other, which is one deer drawn twice"
    );
}

#[test]
fn nothing_alive_ever_ends_up_inside_a_block() {
    // The promise every other rule here is written on top of: five
    // minutes of a mixed field going about its business -- walking,
    // grazing, drinking, fleeing a person who keeps moving -- and at no
    // tick is any animal standing in something solid. Broken ground with
    // steps, a pond and a copse to run into, because the ways into a
    // block are the climb, the water and the swerve.
    let world = meadow_with_a_lake(60, 34);
    for z in -8..=8 {
        for x in 10..=20 {
            world.put(x, 21, z, BLOCK_GRASS);
        }
    }
    copse(&world, -20, -14);
    let mut animals = Animals::seeded(97);
    for (species, x, z) in [
        (Species::Deer, 0.5, 0.5),
        (Species::Deer, 2.5, 2.5),
        (Species::Sheep, -4.5, 1.5),
        (Species::Hare, 5.5, -3.5),
        (Species::Boar, -8.5, -4.5),
        (Species::Wolf, 12.5, 6.5),
    ] {
        let feet = surface_under(&world, x, 40.0, z).expect("ground") as f32;
        animals.spawn(species, (x, feet, z)).expect("spawned");
    }
    for tick in 0..6000 {
        // A player walking a slow circle, so something is always being
        // startled and something is always going back to grazing.
        let angle = tick as f32 * 0.004;
        let walker = player((angle.cos() * 14.0, 21.0, angle.sin() * 14.0));
        animals.step(&world, &walker, 0.05, tick as f32 / 2000.0);
        for animal in &animals.animals {
            assert!(
                fits(&world, animal.position, animal.species),
                "a {} was inside the world at {:?} on tick {tick}",
                animal.species.name(),
                animal.position
            );
        }
    }
}

#[test]
fn a_wolf_catches_a_deer_it_surprises_and_never_one_that_saw_it_coming() {
    // The hunt has to be winnable and it has to be losable, and the fact
    // that decides which is the one every other rule about wolves is
    // built on: **a deer at a full run is faster than a wolf at a full
    // run** (7.2 against 6.3), so the only hunt that ever lands is one
    // the deer did not see starting. A wolf that has closed to two blocks
    // eats; two animals both flat out down the same line have a gap that
    // grows, whatever the turn cost and the acceleration do to either of
    // them.
    let world = meadow(90);
    let mut animals = Animals::seeded(98);
    let deer = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    animals.spawn(Species::Wolf, (-1.5, 21.0, 0.5)).expect("wolf");
    let far = player((0.5, 21.0, 70.0));
    let mut eaten = false;
    for _ in 0..4000 {
        animals.step(&world, &far, 0.05, NOON);
        if animals.find(deer).is_none() {
            eaten = true;
            break;
        }
    }
    assert!(eaten, "a wolf two blocks behind a deer never caught it");

    // ...and the chase it does not win. Both running east, neither with
    // anything to decide, which is what the last stretch of every chase
    // comes down to.
    let world = meadow(90);
    let mut animals = Animals::seeded(99);
    let deer = animals.spawn(Species::Deer, (4.5, 21.0, 0.5)).expect("deer");
    let wolf = animals.spawn(Species::Wolf, (0.5, 21.0, 0.5)).expect("wolf");
    let far = player((0.5, 21.0, 70.0));
    let gap = |animals: &Animals| {
        apart(animals.find(deer).expect("alive").at(), animals.find(wolf).expect("alive").at())
    };
    let mut opened = gap(&animals);
    for _ in 0..100 {
        for (id, mind) in [(deer, Mind::Flee), (wolf, Mind::Chase)] {
            if let Some(beast) = animals.find_mut_for_test(id) {
                beast.mind = mind;
                beast.wants_yaw = 0.0;
                beast.next_thought = 1.0;
            }
        }
        animals.step(&world, &far, 0.05, NOON);
        opened = gap(&animals);
    }
    assert!(
        opened > 4.0,
        "five seconds of a straight chase left the wolf {opened:.1} blocks back, having started four"
    );
}

#[test]
fn a_hares_bursts_zigzag() {
    // The hare is caught by cutting it off, and cutting it off
    // means knowing where it will be. Each burst is aimed
    // `HARE_DODGE` off the straight-away line, alternating sides,
    // so the line to cut is never the one it just ran down.
    assert_bursts_zigzag(Species::Hare, 63, 40);
}

/// **The antelope swerves as the hare does**, through the one predicate
/// (`Species::zigzags`) rather than a second `== Hare` beside the first.
/// A wider meadow, because an antelope's burst covers half as much ground
/// again as a hare's.
#[test]
fn an_antelopes_bursts_zigzag_as_a_hares_do() {
    assert_bursts_zigzag(Species::Antelope, 64, 60);
}

fn assert_bursts_zigzag(species: Species, seed: u64, span: i32) {
    // The player is kept five blocks *outside* the animal -- on the
    // far side of it from the origin -- so it flees back and forth
    // through the middle of the meadow and never off the edge.
    let world = meadow(span);
    let mut animals = Animals::seeded(seed);
    let id = animals.spawn(species, (0.5, 21.0, 0.5)).expect("spawned");
    let mut offsets: Vec<f32> = Vec::new();
    let mut last_heading = f32::NAN;
    for _ in 0..400 {
        let at = animals.find(id).expect("alive").at();
        let out = (at.0 * at.0 + at.2 * at.2).sqrt().max(0.01);
        let hunter = (at.0 + at.0 / out * 5.0, 21.0, at.2 + at.2 / out * 5.0);
        animals.step(&world, &player(hunter), 0.05, NOON);
        let hare = animals.find(id).expect("alive");
        if hare.mind == Mind::Flee
            && (last_heading.is_nan() || (hare.wants_yaw - last_heading).abs() > 1e-3)
        {
            last_heading = hare.wants_yaw;
            let away = (hare.at().2 - hunter.2).atan2(hare.at().0 - hunter.0);
            offsets.push(swing(away, hare.wants_yaw));
        }
    }
    assert!(offsets.len() >= 4, "only {} bursts in twenty seconds: {offsets:?}", offsets.len());
    for pair in offsets.windows(2) {
        assert!(
            pair[0].signum() != pair[1].signum(),
            "two bursts in a row swerved the same way: {offsets:?}"
        );
    }
    for offset in &offsets {
        assert!(
            (offset.abs() - HARE_DODGE).abs() < 0.2,
            "a burst was {offset:.2} rad off the line rather than about {HARE_DODGE}: {offsets:?}"
        );
    }
}

#[test]
fn a_herd_struck_twice_at_the_same_water_grazes_somewhere_else() {
    // **The decision, on its own.** An animal standing where it was
    // hurt walks away from the spot rather than standing over it,
    // ahead of the herd and ahead of the grass.
    let world = meadow(60);
    let mut animals = Animals::seeded(64);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    {
        let deer = animals.animals.iter_mut().find(|a| a.id == id).expect("alive");
        deer.remember_danger((4.5, 0.5)); // four blocks east
        deer.mind = Mind::Idle;
        deer.next_thought = 0.0;
    }
    animals.step(&world, &player((0.5, 21.0, 70.0)), 0.05, NOON);
    let deer = animals.find(id).expect("alive");
    assert_eq!(deer.mind, Mind::Wander, "it stood where it had been hurt");
    assert!(
        deer.wants_yaw.cos() < -0.7,
        "it set off toward the place it was hurt: yaw {}",
        deer.wants_yaw
    );

    // **The herd.** Three deer at a watering place, one of them
    // struck twice from the same spot. All three remember, the two
    // blows are one memory held twice as long, and over the next
    // half minute the herd's middle never comes back to the water.
    let world = meadow(60);
    let mut animals = Animals::seeded(65);
    let herd = [
        animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer"),
        animals.spawn(Species::Deer, (2.5, 21.0, 0.5)).expect("deer"),
        animals.spawn(Species::Deer, (0.5, 21.0, 2.5)).expect("deer"),
    ];
    let from = (-2.0, 21.6, 0.5);
    assert_eq!(animals.strike(herd[0], from, 8.0, 1.0), Struck::Hurt);
    assert_eq!(animals.strike(herd[0], from, 8.0, 1.0), Struck::Hurt);
    for id in herd {
        let deer = animals.find(id).expect("alive");
        assert_eq!(deer.dangers.len(), 1, "two blows in one place are two memories");
        assert!(
            deer.dangers[0].left > DANGER_MEMORY,
            "struck twice, remembered no longer than once: {}",
            deer.dangers[0].left
        );
    }
    // Nobody about -- past a deer's awareness, inside despawn range.
    let watcher = player((0.5, 21.0, 70.0));
    let water = (0.5, 21.0, 0.5);
    let mut nearest = f32::INFINITY;
    for tick in 0..(40 * 20) {
        animals.step(&world, &watcher, 0.05, NOON);
        // The first ten seconds are the bolt and the regathering;
        // what is being asked is where they settle.
        if tick < 10 * 20 {
            continue;
        }
        let (mut sx, mut sz) = (0.0, 0.0);
        for id in herd {
            let at = animals.find(id).expect("alive").at();
            sx += at.0;
            sz += at.2;
        }
        nearest = nearest.min(apart((sx / 3.0, 21.0, sz / 3.0), water));
    }
    assert!(
        nearest > DANGER_RADIUS * 0.4,
        "the herd came back to graze where it was shot at: its middle came within {nearest:.1}"
    );
}

#[test]
fn the_second_wolf_comes_from_the_other_side() {
    // Two wolves, both east of the player and both inside their
    // provoking range. The first (lower id) comes straight in; the
    // second should go *round* -- staying off the player while it
    // does -- and commit from the far side, so that facing one puts
    // your back to the other.
    let world = meadow(60);
    let mut animals = Animals::seeded(66);
    let leader = animals.spawn(Species::Wolf, (5.5, 21.0, 0.5)).expect("wolf");
    let follower = animals.spawn(Species::Wolf, (5.5, 21.0, 2.5)).expect("wolf");
    assert!(follower > leader, "ids are meant to grow with the ordinal");
    let at = (0.5, 21.0, 0.5);
    let bearing = |p: (f32, f32, f32)| (p.2 - at.2).atan2(p.0 - at.0);
    let start = bearing(animals.find(follower).expect("alive").at());

    let mut came_in_from = None;
    let mut closest_on_the_way = f32::INFINITY;
    for _ in 0..400 {
        animals.step(&world, &player(at), 0.05, NOON);
        let wolf = animals.find(follower).expect("alive");
        if wolf.mind == Mind::Charge {
            came_in_from = Some(bearing(wolf.at()));
            break;
        }
        closest_on_the_way = closest_on_the_way.min(apart(wolf.at(), at));
    }
    let from = came_in_from.expect("the second wolf never came in at all");
    let went_round = swing(start, from).abs();
    assert!(
        went_round > 1.5,
        "the second wolf charged from where it stood ({went_round:.2} rad round from \
         its start) instead of working round to the far side"
    );
    // **Stated as a bite it never got, not as a fraction of the
    // ring.** The first leg of the circle always dips inside
    // `CIRCLE_RADIUS`: the wolf turns onto its arc while it is
    // already accelerating, so it drifts across the circle before it
    // is on it, and the drift is a fraction of its run. It was about
    // 1.9 blocks of dip at a run of 7.6; at 8.4 (see
    // `Species::run_speed`) it is about 2.1. The old threshold --
    // `CIRCLE_RADIUS - 2.0` -- was that measurement written down as
    // though it were the rule, so a tenth of a block of extra drift
    // read as a broken mechanic.
    //
    // What the mechanic actually promises is that the wolf works
    // *round* you rather than coming at you, and "coming at you" has
    // a number of its own: `GORE_RANGE`, the reach it bites at.
    // Staying a body's width clear of that all the way round the arc
    // is the property, and it is one that does not move the next
    // time anything gets faster.
    assert!(
        closest_on_the_way > GORE_RANGE + 1.0,
        "it came within a lunge of the player on its way round: {closest_on_the_way:.1} \
         blocks, against a bite at {GORE_RANGE}"
    );
}

#[test]
fn wolves_keep_off_a_lit_fire_at_night() {
    use primitive_shared::types::BLOCK_CAMPFIRE_LIT;
    const MIDNIGHT: f32 = 0.0;
    // A pack of two inside provoking range, a player standing two
    // blocks from a hearth. Three runs of the same night: with the
    // fire, with a torch in hand instead, and with neither. The
    // first two keep the wolves out of the circle; the third is the
    // pack coming in, which is what proves the fire is the reason.
    struct Night {
        charged: bool,
        blows: usize,
        nearest_the_fire: f32,
        nearest_the_player: f32,
    }
    let night = |hearth: bool, torch: bool| -> Night {
        let world = meadow(60);
        let at = (0.5, 21.0, 0.5);
        let fire = (-1.5, 21.0, 0.5);
        if hearth {
            world.put(-2, 21, 0, BLOCK_CAMPFIRE_LIT);
        }
        let mut animals = Animals::seeded(67);
        let pack = [
            animals.spawn(Species::Wolf, (5.5, 21.0, 0.5)).expect("wolf"),
            animals.spawn(Species::Wolf, (5.5, 21.0, 3.5)).expect("wolf"),
        ];
        if torch {
            animals.carrying_fire(vec![1]);
        }
        let mut night = Night {
            charged: false,
            blows: 0,
            nearest_the_fire: f32::INFINITY,
            nearest_the_player: f32::INFINITY,
        };
        for _ in 0..400 {
            night.blows += animals.step(&world, &player(at), 0.05, MIDNIGHT).len();
            for id in pack {
                let wolf = animals.find(id).expect("alive");
                night.charged |= wolf.mind == Mind::Charge;
                night.nearest_the_fire = night.nearest_the_fire.min(apart(wolf.at(), fire));
                night.nearest_the_player =
                    night.nearest_the_player.min(apart(wolf.at(), at));
            }
        }
        night
    };

    let hearth = night(true, false);
    assert!(!hearth.charged, "a wolf charged somebody standing by a lit fire");
    assert_eq!(hearth.blows, 0, "a wolf bit somebody standing by a lit fire");
    assert!(
        hearth.nearest_the_fire >= FIRE_RADIUS - 0.5,
        "a wolf came within {:.1} of a lit fire after dark",
        hearth.nearest_the_fire
    );

    let torch = night(false, true);
    assert!(!torch.charged, "a wolf charged somebody holding a torch");
    assert!(
        torch.nearest_the_player >= FIRE_RADIUS - 0.5,
        "a wolf came within {:.1} of a held torch after dark",
        torch.nearest_the_player
    );

    let dark = night(false, false);
    assert!(dark.charged, "with no fire at all, the pack did not come");
    assert!(
        dark.nearest_the_player < 3.0,
        "with no fire at all, the pack kept its distance: {:.1}",
        dark.nearest_the_player
    );
}

/// What the tick loop would say about somebody lying in a bed -- or
/// standing still, when `asleep` is false.
fn lying(asleep: bool) -> PlayerSign {
    PlayerSign {
        who: 1,
        facing: 0.0,
        working: false,
        airborne: false,
        low: asleep,
        wounded: false,
        asleep,
        held: None,
        reek: 1.0,
    }
}

#[test]
fn a_lone_wolf_comes_for_a_sleeper_in_the_dark_and_leaves_one_alone_by_day() {
    // **The opening the night gives a lone wolf.** One wolf, which by
    // its own rule (`needs_company`) never comes at a standing person
    // alone, three blocks from somebody asleep in the open and looking
    // at them. At midnight it comes; at noon it does not -- and a
    // standing person at midnight is not come for either, which is what
    // proves it is the sleep and not the dark.
    const MIDNIGHT: f32 = 0.0;
    let night = |time: f32, asleep: bool| -> (bool, usize) {
        let world = meadow(40);
        let mut animals = Animals::seeded(71);
        let id = animals.spawn(Species::Wolf, (3.5, 21.0, 0.5)).expect("wolf");
        animals.face_for_test(id, std::f32::consts::PI);
        animals.player_signs(vec![lying(asleep)]);
        let at = (0.5, 21.0, 0.5);
        let (mut charged, mut blows) = (false, 0);
        for _ in 0..300 {
            blows += animals.step(&world, &player(at), 0.05, time).len();
            charged |= animals.find(id).is_some_and(|w| w.mind == Mind::Charge);
        }
        (charged, blows)
    };
    let (charged, blows) = night(MIDNIGHT, true);
    assert!(charged && blows > 0, "a lone wolf left a sleeper in the open alone at midnight");
    let (charged, blows) = night(NOON, true);
    assert!(!charged && blows == 0, "a lone wolf came for a sleeper in broad daylight");
    let (charged, blows) = night(MIDNIGHT, false);
    assert!(!charged && blows == 0, "a lone wolf came for somebody standing awake: its nerve is the pack's");
}

#[test]
fn a_sleeper_by_a_lit_fire_is_not_come_for() {
    // The same lone wolf and the same sleeper at midnight, with a
    // campfire lit two blocks from the bed: the fire has its say before
    // the opening does (`think_hunter`), so nothing bites.
    use primitive_shared::types::BLOCK_CAMPFIRE_LIT;
    let world = meadow(40);
    world.put(-2, 21, 0, BLOCK_CAMPFIRE_LIT);
    let mut animals = Animals::seeded(71);
    let id = animals.spawn(Species::Wolf, (3.5, 21.0, 0.5)).expect("wolf");
    animals.face_for_test(id, std::f32::consts::PI);
    animals.player_signs(vec![lying(true)]);
    let at = (0.5, 21.0, 0.5);
    let mut blows = 0;
    for _ in 0..300 {
        blows += animals.step(&world, &player(at), 0.05, 0.0).len();
        assert_ne!(animals.find(id).expect("alive").mind, Mind::Charge, "a wolf charged a sleeper beside a lit fire");
    }
    assert_eq!(blows, 0, "a wolf bit a sleeper beside a lit fire");
}

#[test]
fn wolves_drawn_to_a_fire_circle_at_the_edge_of_its_light_and_never_step_into_it() {
    // **The picture the fire makes.** A pack of two eighteen blocks off
    // in the dark, a player sitting still by a campfire. The fire is
    // what they see (`FIRE_SEEN_AT_NIGHT`) -- a still person in the dark
    // with no fire is seen from five -- so they come; the fire is what
    // stops them (`FIRE_RADIUS`), so they come to its edge
    // (`FIRE_EDGE`) and walk round it. Stated as three things a player
    // at the fire would notice: they came nearer than they started,
    // they never came into the light, and nothing bit anybody.
    use primitive_shared::types::BLOCK_CAMPFIRE_LIT;
    let world = meadow(60);
    world.put(-2, 21, 0, BLOCK_CAMPFIRE_LIT);
    let fire = (-1.5, 21.0, 0.5);
    let at = (0.5, 21.0, 0.5);
    let mut animals = Animals::seeded(72);
    let pack = [
        animals.spawn(Species::Wolf, (18.5, 21.0, 0.5)).expect("wolf"),
        animals.spawn(Species::Wolf, (18.5, 21.0, 2.5)).expect("wolf"),
    ];
    for id in pack {
        animals.face_for_test(id, std::f32::consts::PI);
    }
    animals.player_signs(vec![lying(false)]);
    let (mut blows, mut nearest, mut came_to_the_edge) = (0, f32::INFINITY, false);
    let mut stalked = false;
    for _ in 0..900 {
        blows += animals.step(&world, &player(at), 0.05, 0.0).len();
        for id in pack {
            let wolf = animals.find(id).expect("alive");
            let off = apart(wolf.at(), fire);
            nearest = nearest.min(off);
            came_to_the_edge |= off <= FIRE_EDGE + 2.5;
            stalked |= wolf.attitude == primitive_shared::protocol::Attitude::Stalking;
        }
    }
    assert_eq!(blows, 0, "a wolf bit somebody sitting by a lit fire");
    assert!(nearest >= FIRE_RADIUS - 0.5, "a wolf came {nearest:.1} blocks from a lit fire after dark");
    assert!(came_to_the_edge, "the pack never came to the edge of the light: nearest {nearest:.1}");
    assert!(stalked, "nothing at the edge of the light was ever seen stalking");
}

#[test]
fn the_night_finds_a_sleeper_only_as_the_odds_say_and_once() {
    // `find_the_sleeper`: nothing at odds of nought, a pair of wolves
    // put down just past a lunge at odds of one -- and not a second pair
    // the same night, however the sleeper's luck is rolled again.
    let world = meadow(40);
    let bed = (0.5, 21.0, 0.5);
    let mut animals = Animals::seeded(73);
    animals.calendar(3.9);
    assert!(animals.find_the_sleeper(&world, bed, 0.0).is_empty(), "the night came at odds of nought");
    let came = animals.find_the_sleeper(&world, bed, 1.0);
    assert_eq!(came.len(), 2, "the night that came was not a pair of wolves: {came:?}");
    for id in &came {
        let wolf = animals.find(*id).expect("put down");
        assert_eq!(wolf.species, Species::Wolf);
        let off = apart(wolf.at(), bed);
        assert!(
            off > Species::Wolf.provoke_range() && off <= SLEEPER_FOUND_DISTANCE.1 + 0.5,
            "a wolf was put down {off:.1} blocks from the bed"
        );
    }
    assert!(animals.find_the_sleeper(&world, bed, 1.0).is_empty(), "the same night came twice");
    animals.calendar(4.9);
    assert_eq!(animals.find_the_sleeper(&world, bed, 1.0).len(), 2, "the next night did not come at all");
}

#[test]
fn a_wounded_wolf_shadows_rather_than_leaves() {
    // Under half its health a wolf stops coming in and falls back to
    // about twelve blocks, where it stays -- facing you. Both under
    // half and under a third, because the third is where a boar
    // breaks off and runs, and a wolf must not do that either: a
    // wolf that leaves is one you beat, and one that shadows is one
    // you still have to deal with.
    //
    // **Stated as what it has left rather than as what came off.**
    // Both thresholds are fractions, and the two blows this used --
    // seven and nine off a wolf of twelve -- stopped being either of
    // them the day `animals::TOUGHNESS` made a wolf sixty: seven off
    // sixty is a wolf at eighty-eight per cent, which comes straight
    // back in, and the test said so.
    for left in [0.48, 0.32] {
        let world = meadow(80);
        let mut animals = Animals::seeded(68);
        let id = animals.spawn(Species::Wolf, (3.5, 21.0, 0.5)).expect("wolf");
        let at = (0.5, 21.0, 0.5);
        let taken = Species::Wolf.blow_taking(Species::Wolf.health() * (1.0 - left));
        assert_eq!(animals.strike(id, (0.5, 21.6, 0.5), 8.0, taken), Struck::Hurt);
        let mut charged = false;
        let mut blows = 0;
        for _ in 0..600 {
            blows += animals.step(&world, &player(at), 0.05, NOON).len();
            charged |= animals.find(id).expect("alive").mind == Mind::Charge;
        }
        assert!(!charged, "a wolf left at {left} of its health came in again");
        assert_eq!(blows, 0, "a wolf left at {left} of its health landed a bite");
        let wolf = animals.find(id).expect("it was forgotten");
        let distance = apart(wolf.at(), at);
        assert!(
            (SHADOW_DISTANCE * 0.6..=SHADOW_DISTANCE * 1.6).contains(&distance),
            "left at {left} of its health it is {distance:.1} blocks off rather than \
             shadowing from about {SHADOW_DISTANCE}"
        );
        assert_eq!(wolf.target, Some(1), "left at {left} of its health, it lost interest");
    }
}

#[test]
fn a_boars_charge_is_a_straight_line_that_can_be_sidestepped() {
    use std::f32::consts::PI;
    let world = meadow(60);
    let mut animals = Animals::seeded(69);
    let id = animals.spawn(Species::Boar, (8.5, 21.0, 0.5)).expect("boar");
    // Already facing the player, so there is no wind-up to wait
    // through and the run is the whole of what is measured.
    animals.face_for_test(id, PI);
    let mut at = (6.0, 21.0, 0.5);
    let mut ticks = 0;
    while animals.find(id).expect("alive").mind != Mind::Charge {
        animals.step(&world, &player(at), 0.05, NOON);
        ticks += 1;
        assert!(ticks < 100, "it never charged somebody two and a half blocks off");
    }
    // Let it come on until it is a block and a half away...
    ticks = 0;
    while animals.find(id).expect("alive").at().0 > at.0 + 1.5 {
        animals.step(&world, &player(at), 0.05, NOON);
        ticks += 1;
        assert!(ticks < 100, "it never got near");
        assert_eq!(animals.find(id).expect("alive").mind, Mind::Charge);
    }
    // ...and step out of its way.
    at = (6.0, 21.0, 2.8);

    let mut blows = 0;
    let mut widest_off_the_line = 0.0f32;
    let mut sharpest_turn = 0.0f32;
    let mut furthest = f32::INFINITY;
    ticks = 0;
    loop {
        let before = animals.find(id).expect("alive").yaw;
        blows += animals.step(&world, &player(at), 0.05, NOON).len();
        let boar = animals.find(id).expect("alive");
        if boar.mind != Mind::Charge {
            break;
        }
        widest_off_the_line = widest_off_the_line.max((boar.at().2 - 0.5).abs());
        sharpest_turn = sharpest_turn.max(swing(before, boar.yaw).abs());
        furthest = furthest.min(boar.at().0);
        ticks += 1;
        assert!(ticks < 100, "the charge never ended");
    }
    assert_eq!(blows, 0, "a sidestep at a block and a half did not clear the tusks");
    assert!(
        widest_off_the_line < 1.0,
        "it bent toward the player mid-charge: {widest_off_the_line:.2} blocks off its line"
    );
    assert!(
        sharpest_turn <= CHARGE_TURN_RATE * 0.05 + 1e-3,
        "it turned {sharpest_turn:.3} rad in one tick while at speed -- a charge that can steer"
    );
    assert!(
        furthest < at.0 - 2.5,
        "it pulled up where the player had been rather than running through: x={furthest:.1}"
    );

    // **The second it spends turning round is the player's.** It is
    // blown and turning, the player is behind it, and a blow there
    // lands harder -- once; the blow itself turns it to face you.
    let boar = animals.find(id).expect("alive");
    assert_eq!(boar.mind, Mind::Recover);
    let eye = (at.0, at.1 + 1.6, at.2);
    assert!(boar.is_turning() && boar.exposed_back(eye), "its back is not to the player");
    let before = boar.health;
    assert_eq!(animals.strike(id, eye, 8.0, 2.0), Struck::Hurt);
    let after = animals.find(id).expect("alive").health;
    // The backstab first, then the hide: a blow on the shoulder of
    // a turning animal is still a blow on its shoulder. See
    // `Species::hurt_by`.
    let landed = Species::Boar.hurt_by(2.0 * BACKSTAB);
    assert!(
        (before - after - landed).abs() < 1e-4,
        "a blow on a turning boar's back took {} rather than {landed}",
        before - after
    );
    let boar = animals.find(id).expect("alive");
    assert!(!boar.exposed_back(eye), "it took a blow in the back and did not turn round");
    assert_eq!(animals.strike(id, eye, 8.0, 2.0), Struck::Hurt);
    let again = animals.find(id).expect("alive").health;
    let plain = Species::Boar.hurt_by(2.0);
    assert!((after - again - plain).abs() < 1e-4, "the second blow was a backstab too");
}

#[test]
fn a_calm_field_casts_no_rays_and_a_fleeing_one_casts_few() {
    // The cost of seeing. `sees` is asked once a second per prey
    // animal with a person in range and on one tick in `LOOK_EVERY`
    // per fleeing one -- never for an animal nobody is near. A
    // hundred deer with the player far off must therefore run for
    // two seconds without a single line-of-sight ray, which this
    // checks the only way a test can: by counting the block lookups
    // the world sees and comparing the two conditions.
    use std::cell::Cell;
    struct Counting<'a> {
        inner: &'a TestWorld,
        lookups: Cell<u64>,
    }
    impl BlockWorld for Counting<'_> {
        fn block(&self, x: i32, y: i32, z: i32) -> Option<primitive_shared::types::BlockId> {
            self.lookups.set(self.lookups.get() + 1);
            self.inner.block(x, y, z)
        }
        fn set(&self, x: i32, y: i32, z: i32, block: primitive_shared::types::BlockId) {
            self.inner.set(x, y, z, block)
        }
    }
    let lookups_per_tick = |player_at: (f32, f32, f32)| -> f64 {
        let meadow = meadow(30);
        let world = Counting { inner: &meadow, lookups: Cell::new(0) };
        let mut animals = Animals::seeded(70);
        for i in 0..100 {
            animals.spawn(Species::Deer, ((i % 10) as f32 * 0.6, 21.0, (i / 10) as f32 * 0.6));
        }
        let who = player(player_at);
        for _ in 0..40 {
            animals.step(&world, &who, 0.05, NOON);
        }
        world.lookups.get() as f64 / 40.0
    };
    let calm = lookups_per_tick((50.0, 21.0, 50.0));
    let hunted = lookups_per_tick((-3.0, 21.0, 3.0));
    // Neither is a budget in itself -- the walk and the forage
    // dominate both -- but a herd that is being chased must not cost
    // an order of magnitude more per tick than one that is not, or
    // the rays are not being rationed. (Measured: about 1.4x.)
    assert!(
        hunted < calm * 4.0,
        "a startled herd costs {hunted:.0} lookups a tick against {calm:.0} calm -- \
         the sight checks are not rate-limited"
    );
}


#[test]
fn a_poisoned_thrust_goes_on_hurting_after_the_spear_has_stopped() {
    // **What the fly agaric buys**, and the two halves of it: the
    // paste does nothing on a miss, and on a hit it keeps taking
    // health for a few seconds after the thrust has landed. Its
    // rate is deliberately small (`POISON_PER_SECOND`) -- a poison
    // that killed on its own would make the spear behind it beside
    // the point.
    let world = meadow(10);
    let mut animals = Animals::seeded(4);
    let id = animals
        .spawn(Species::Deer, (0.5, 21.0, 0.5))
        .expect("a deer");

    // A miss, from across the meadow, with the paste on the point.
    let far = (40.0, 21.0, 40.0);
    assert!(matches!(
        animals.strike_poisoned(id, far, 3.0, 1.0, primitive_shared::combat::POISON_SECONDS),
        Struck::Missed
    ));
    let after_miss = animals.health(id).expect("still alive");
    for _ in 0..40 {
        animals.step(&world, &player((-6.0, 21.0, 0.5)), 0.05, NOON);
    }
    assert_eq!(
        animals.health(id),
        Some(after_miss),
        "a swing that missed still poisoned the deer"
    );

    // ...and a hit, from where the deer actually is. Read rather
    // than assumed: it has been wandering for two seconds by now,
    // and a fixed point beside its spawn is a swing at where it
    // used to be -- which is how the first version of this test
    // failed.
    let deer = animals.find(id).expect("the deer is still about").position;
    let close = (deer.0, deer.1 + 1.0, deer.2);
    assert!(!matches!(
        animals.strike_poisoned(id, primitive_shared::geometry::narrow(close), 3.0, 1.0, primitive_shared::combat::POISON_SECONDS),
        Struck::Missed
    ));
    let after_hit = animals.health(id).expect("a deer survives one thrust");
    for _ in 0..40 {
        animals.step(&world, &player((-6.0, 21.0, 0.5)), 0.05, NOON);
    }
    let after_poison = animals.health(id).expect("and survives the poison");
    assert!(
        after_poison < after_hit - 0.5,
        "two seconds of poison took {}, which is nothing",
        after_hit - after_poison
    );

    // ...and it runs out rather than going on for ever.
    for _ in 0..200 {
        animals.step(&world, &player((-6.0, 21.0, 0.5)), 0.05, NOON);
    }
    let settled = animals.health(id).expect("alive");
    for _ in 0..40 {
        animals.step(&world, &player((-6.0, 21.0, 0.5)), 0.05, NOON);
    }
    assert_eq!(
        animals.health(id),
        Some(settled),
        "the poison never wore off"
    );
}

/// **A flushed bird is in the air, and it comes down again.** The
/// whole of the flight mechanic, stated as the two things a player
/// sees. See `FLIGHT_HEIGHT`.
#[test]
fn a_startled_bird_takes_to_the_air_and_lands_when_it_has_calmed_down() {
    let world = meadow(40);
    let mut animals = Animals::seeded(5);
    let id = animals.spawn(Species::Fowl, (0.0, 21.0, 0.0)).expect("a bird");
    // Nothing frightening: it stays on the ground, where everything
    // else in this world stays.
    for _ in 0..200 {
        animals.step(&world, &player((30.0, 21.0, 30.0)), 0.05, NOON);
    }
    let calm = animals.find(id).expect("alive").at().1;
    assert!(
        (calm - 21.0).abs() < 0.6,
        "a bird nobody frightened was at {calm:.1} rather than on the ground"
    );

    // Hit it, which is what `Mind::Flee` is for: it goes up.
    animals.strike(id, (1.0, 21.6, 0.5), 8.0, 0.2);
    let mut highest = calm;
    for _ in 0..40 {
        animals.step(&world, &player((1.0, 21.0, 0.5)), 0.05, NOON);
        highest = highest.max(animals.find(id).expect("alive").at().1);
    }
    assert!(
        highest > 22.5,
        "a flushed bird only reached {highest:.1} -- it never left the ground"
    );

    // ...and once it is calm again it is back down: nothing in this
    // world hovers.
    // The watcher stays inside `DESPAWN_DISTANCE` and outside the
    // bird's awareness: far enough to be forgotten about, near
    // enough that the bird is not forgotten about.
    for _ in 0..400 {
        animals.step(&world, &player((30.0, 21.0, 30.0)), 0.05, NOON);
    }
    let landed = animals.find(id).expect("alive").at().1;
    assert!(landed < 22.0, "the bird never came down: {landed:.1}");
}
