use super::*;
#[path = "animals/tests/december_probe.rs"]
mod december_probe;

/// Midday, for the tests that do not care what time it is.
///
/// Most of them: the clock only reaches the part of the mind that
/// decides how much an unbothered animal moves about. Anything being
/// chased behaves the same at any hour, which is the point of it
/// being a hunt rather than a schedule.
const NOON: f32 = 0.5;
use crate::logic::falling::tests::TestWorld;
use primitive_shared::types::{BLOCK_AIR, BLOCK_STONE};

/// A flat world of grass at y = 20, air above, out to `span` either
/// side of the origin.
fn meadow(span: i32) -> TestWorld {
    let world = TestWorld::default();
    for z in -span..=span {
        for x in -span..=span {
            world.put(x, 20, z, BLOCK_GRASS);
            for y in 21..30 {
                world.put(x, y, z, BLOCK_AIR);
            }
        }
    }
    world
}

fn player(at: (f32, f32, f32)) -> Vec<(primitive_shared::protocol::PlayerId, (f32, f32, f32))> {
    vec![(1, at)]
}

#[test]
fn a_runner_crossing_the_date_line_keeps_one_continuous_gait_for_the_herd() {
    use primitive_shared::types::BlockId;
    struct Ring;
    impl BlockWorld for Ring {
        fn block(&self, _: i32, y: i32, _: i32) -> Option<BlockId> {
            Some(if y <= 20 { BLOCK_GRASS } else { BLOCK_AIR })
        }
        fn set(&self, _: i32, _: i32, _: i32, _: BlockId) { unreachable!() }
        fn wrap(&self) -> primitive_shared::wrap::Wrap { primitive_shared::wrap::Wrap::round(1024, 0) }
    }
    let mut herd = Animals::seeded(5);
    // Four blocks/s, crossing during the third gait window.
    for tick in 0..30 {
        let x = (1020.0 + tick as f32 * 0.2).rem_euclid(1024.0);
        herd.step(&Ring, &player((x, 21.0, 0.5)), 0.05, NOON);
        assert_eq!(herd.tracks.len(), 1);
        if tick >= 16 {
            assert!((herd.tracks[0].speed - 4.0).abs() < 0.01, "tick {tick}: {:?}", herd.tracks[0]);
        }
    }
}

#[test]
fn a_stunned_wolf_cannot_bite_its_quarry_until_it_recovers() {
    let mut herd = Animals::seeded(5);
    let id = herd.spawn(Species::Wolf, (0.5, 21.0, 0.5)).unwrap();
    let prey = herd.spawn(Species::Deer, (1.0, 21.0, 0.5)).unwrap();
    let mut seen = herd.survey(0.05).0.remove(0);
    seen.quarry = Some((prey, (1.0, 21.0, 0.5)));
    let wolf = herd.find_mut_for_test(id).unwrap();
    wolf.quarry = Some(prey);
    wolf.yaw = 0.0;
    wolf.gore_cooldown = 0.0;
    wolf.wounds.take(primitive_shared::injury::Part::Head, 20.0);
    assert!(bite(wolf, &seen).is_none());
    wolf.wounds.step(wounds::DAZED_SECONDS + 0.01);
    assert_eq!(bite(wolf, &seen).unwrap().at, prey);
}

#[test]
fn a_boar_can_reach_the_same_player_on_either_side_of_the_date_line() {
    let mut herd = Animals::seeded(5);
    let id = herd.spawn(Species::Boar, (1023.75, 21.0, 0.5)).unwrap();
    let boar = herd.find_mut_for_test(id).unwrap();
    boar.target = Some(1);
    boar.yaw = 0.0;
    boar.turn_rate = 0.0;
    boar.gore_cooldown = 0.0;
    let people = [(1, (0.25, 21.0, 0.5)), (1, (1024.25, 21.0, 0.5))];
    assert_eq!(gore(boar, &people, &[], 0.05).unwrap().victim, 1);
    assert!(gore(boar, &people, &[], 0.05).is_none(), "one player was hit twice");
}

/// **A palm is a tree to a monkey.** Its trunk is a branch to every other
/// rule and its crown is fronds, and the monkey that lives in the palm grove
/// stood frightened at the foot of one -- see `is_palm`.
#[test]
fn a_frightened_monkey_goes_up_a_palm_as_it_goes_up_any_trunk() {
    let world = meadow(8);
    for y in 21..27 {
        world.put(2, y, 0, primitive_shared::types::BLOCK_PALM_TRUNK);
    }
    world.put(2, 27, 0, primitive_shared::types::BLOCK_PALM_FRONDS);
    let mut animals = Animals::seeded(5);
    let id = animals.spawn(Species::Monkey, (1.55, 21.0, 0.5)).expect("a monkey");
    let monkey = animals.find_mut_for_test(id).expect("the monkey");
    monkey.yaw = 0.0;
    monkey.mind = Mind::Flee;
    assert_eq!(climbing(monkey, &world), Some(TRUNK_CLIMB_SPEED), "a frightened monkey against a palm did not climb it");
    monkey.position = (2.5, 27.0, 0.5);
    assert_eq!(climbing(monkey, &world), Some(TRUNK_CLIMB_SPEED), "a monkey in a palm's crown let go of it");
    // ...and played, up a palm as the generator grows one -- leaning a cell
    // sideways at each bend, which a monkey going straight up its column let
    // go of and fell from: kept frightened at the foot of it, it is in the
    // crown a few seconds later.
    let world = meadow(8);
    let palm = primitive_shared::worldgen::palm_cells(0x0802, (0, 1));
    for &((dx, dy, dz), block) in &palm {
        world.put(6 + dx, 20 + dy, dz, block);
    }
    let crown = palm.iter().map(|&((_, dy, _), _)| 20 + dy).max().expect("a palm") as f64;
    let mut animals = Animals::seeded(5);
    let id = animals.spawn(Species::Monkey, (5.55, 21.0, 0.5)).expect("a monkey");
    let mut heights = Vec::new();
    for _ in 0..160 {
        assert!(animals.scare(id, (-6.0, 21.0, 0.5)), "a monkey would not be frightened");
        animals.step(&world, &player((-6.0, 21.0, 0.5)), 0.05, 0.5);
        heights.push(animals.pose(id).map(|p| (p.centre.1 * 10.0).round() / 10.0));
    }
    assert!(
        heights.last().copied().flatten().is_some_and(|y| y > crown - 2.0),
        "a frightened monkey at the foot of a palm whose crown is at {crown} never got up into it: {heights:?}"
    );
}

#[test]
fn a_frightened_monkey_goes_up_the_trunk_it_is_against_and_a_calm_one_comes_down() {
    // **The whole of the climb, as the two answers `climbing` gives.**
    // What makes a troop safe in the palms is not a speed and not an
    // altitude: it is that the timber it is touching holds it up while
    // it has a reason to be up, and lets it down when it has not. See
    // `climbing` for why this is not the bird's target altitude.
    let world = meadow(8);
    for y in 21..27 {
        world.put(2, y, 0, primitive_shared::types::BLOCK_LOG);
    }
    let mut animals = Animals::seeded(5);
    let id = animals.spawn(Species::Monkey, (1.55, 21.0, 0.5)).expect("a monkey");
    let up = {
        let monkey = animals.find_mut_for_test(id).expect("the monkey");
        // Facing the trunk, half a stride off it: the hand is on the wood.
        monkey.yaw = 0.0;
        monkey.mind = Mind::Flee;
        climbing(monkey, &world)
    };
    assert_eq!(up, Some(TRUNK_CLIMB_SPEED), "a frightened monkey against a trunk did not climb it");
    let down = {
        let monkey = animals.find_mut_for_test(id).expect("the monkey");
        monkey.mind = Mind::Idle;
        climbing(monkey, &world)
    };
    assert_eq!(down, Some(-TRUNK_DESCEND_SPEED), "a calm monkey stayed up the tree");
    // ...and out on the grass, with nothing to hold, it falls like
    // everything else -- which is what makes the grove a place rather
    // than a height.
    let loose = {
        let monkey = animals.find_mut_for_test(id).expect("the monkey");
        monkey.position = (-4.0, 21.0, -4.0);
        monkey.mind = Mind::Flee;
        climbing(monkey, &world)
    };
    assert_eq!(loose, None, "a monkey climbed thin air");
    // Nothing else in the world does any of this.
    for &species in Species::ALL.iter().filter(|s| !s.climbs()) {
        let other = animals.spawn(species, (1.55, 21.0, 0.5));
        let Some(other) = other else { continue };
        let animal = animals.find_mut_for_test(other).expect("the animal");
        animal.yaw = 0.0;
        animal.mind = Mind::Flee;
        assert_eq!(climbing(animal, &world), None, "a {} climbed a tree", species.name());
    }
}

/// The distance between two points on the ground.
fn apart(a: (f32, f32, f32), b: (f32, f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.2 - b.2).powi(2)).sqrt()
}

/// A meadow with a one-block bench across it at `x = at`.
///
/// The commonest shape in the world: worldgen is full of
/// single-block terraces, and anything that cannot get up one spends
/// its life walking into them.
fn meadow_with_a_step(span: i32, at: i32) -> TestWorld {
    let world = meadow(span);
    for z in -span..=span {
        for x in at..=span {
            world.put(x, 21, z, BLOCK_GRASS);
        }
    }
    world
}

/// **A death the world deals leaves a body**, the same as one a spear
/// deals. The poison tick took health below nothing and nothing asked
/// whether that was a death, so a lion beaten to half a point ran off,
/// "died" of the paste, walked on at minus three and was forgotten
/// with no carcass anywhere -- and a fall, a fire or held breath killed
/// through `hurt` and threw the death away.
#[test]
fn an_animal_the_poison_finishes_off_leaves_a_body_to_find() {
    let world = meadow(20);
    let mut animals = Animals::seeded(5);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    if let Some(deer) = animals.animals.iter_mut().find(|a| a.id == id) {
        deer.health = 0.2;
        deer.poison_for = primitive_shared::combat::POISON_SECONDS;
    }
    for _ in 0..100 {
        animals.step(&world, &player((15.0, 21.0, 15.0)), 0.05, NOON);
    }
    assert!(animals.find(id).is_none(), "a deer poisoned past nothing is still walking about");
    let fallen = animals.take_fallen();
    assert!(
        fallen.iter().any(|death| death.species == Species::Deer),
        "it died and nobody was told to lay a body: {fallen:?}"
    );
}

#[test]
fn an_animal_that_dies_in_a_fire_leaves_a_body_to_find() {
    let world = meadow(20);
    let mut animals = Animals::seeded(5);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    world.put(0, 21, 0, primitive_shared::types::BLOCK_CAMPFIRE_LIT);
    if let Some(deer) = animals.animals.iter_mut().find(|a| a.id == id) {
        deer.health = 0.1;
    }
    for _ in 0..20 {
        animals.step(&world, &player((15.0, 21.0, 15.0)), 0.05, NOON);
    }
    assert!(animals.find(id).is_none(), "the deer stood in the fire and lived");
    let fallen = animals.take_fallen();
    assert!(
        fallen.iter().any(|death| death.species == Species::Deer),
        "it burned and nobody was told to lay a body: {fallen:?}"
    );
}

/// **The bug this test was written for.** An animal walked into a
/// one-block bench, rose a fifth of a block, fell back, and did it
/// again for as long as anybody watched -- so a deer could be penned
/// in by a kerb and the world read as a set of corridors.
///
/// The cause was one line: the vertical move clears `on_ground` the
/// instant the animal leaves the floor, and the climb below it was
/// gated on `on_ground`. So the first tick of a scramble made the
/// second tick impossible.
#[test]
fn an_animal_gets_up_a_one_block_step() {
    let world = meadow_with_a_step(20, 4);
    let mut animals = Animals::seeded(3);
    let id = animals
        .spawn(Species::Deer, (0.5, 21.0, 0.5))
        .expect("deer");
    // Pointed at the step and told to run at it: a player behind it
    // is the least contrived way to get a deer to go somewhere.
    for _ in 0..400 {
        animals.step(&world, &player((-6.0, 21.0, 0.5)), 0.05, NOON);
        if animals.find(id).is_some_and(|a| a.at().1 >= 22.0) {
            break;
        }
    }
    let deer = animals.find(id).expect("the deer vanished");
    assert!(
        deer.at().1 >= 22.0,
        "it never got up the step -- still at y={:.2}, x={:.2}",
        deer.at().1,
        deer.at().0
    );
}

/// **A field wall of dry stone holds a flock at one cell high**, where a
/// bench of earth the same height is a step (the test above): its cope
/// stones are not a place an animal puts its feet (`build::bars_animals`).
#[test]
fn a_finished_dry_stone_wall_one_cell_high_is_not_climbed() {
    use primitive_shared::build;
    use primitive_shared::types::{BLOCK_PEBBLE, BLOCK_STONE};
    let mut wall = BLOCK_PEBBLE;
    for _ in 0..4 {
        wall = build::lay(wall, BLOCK_PEBBLE, false, BLOCK_STONE, false).expect("a course").result;
    }
    assert!(build::bars_animals(wall));
    let world = meadow(20);
    for z in -20..=20 {
        world.put(4, 21, z, wall);
    }
    let mut animals = Animals::seeded(3);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    for _ in 0..400 {
        animals.step(&world, &player((-6.0, 21.0, 0.5)), 0.05, NOON);
    }
    let deer = animals.find(id).expect("the deer vanished");
    assert!(deer.at().1 < 22.0 && deer.at().0 < 4.0, "the deer got over the wall to {:?}", deer.at());
}

/// ...and it does it as a scramble rather than a teleport. A whole
/// block in one tick, with the client interpolating between them, is
/// an animal appearing a metre higher up.
#[test]
fn getting_up_a_step_takes_more_than_one_tick() {
    let world = meadow_with_a_step(20, 4);
    let mut animals = Animals::seeded(3);
    let id = animals
        .spawn(Species::Deer, (0.5, 21.0, 0.5))
        .expect("deer");
    let mut ticks_off_the_floor = 0;
    for _ in 0..400 {
        animals.step(&world, &player((-6.0, 21.0, 0.5)), 0.05, NOON);
        let Some(deer) = animals.find(id) else { break };
        if deer.at().1 > 21.05 && deer.at().1 < 21.95 {
            ticks_off_the_floor += 1;
        }
        if deer.at().1 >= 22.0 {
            break;
        }
    }
    assert!(
        ticks_off_the_floor >= 3,
        "the climb took {ticks_off_the_floor} tick(s) -- that is a teleport, not a step"
    );
}

/// **...and the scramble does not stop the walk.** The owner saw animals
/// "trip" on every step: the climb rose in place against the riser, so
/// the stride stopped dead for the length of a climb, block after block.
/// Started a climb's worth of ground early, the deer goes on covering
/// ground while it rises.
#[test]
fn a_deer_running_up_a_step_keeps_its_stride_through_the_climb() {
    let world = meadow_with_a_step(20, 4);
    let mut animals = Animals::seeded(3);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    let (mut stalled, mut longest, mut moving) = (0, 0, false);
    let mut x = 0.5f64;
    for _ in 0..400 {
        animals.step(&world, &player((-6.0, 21.0, 0.5)), 0.05, NOON);
        let Some(deer) = animals.find(id) else { break };
        let now = f64::from(deer.at().0);
        moving |= now - x > 0.05;
        if moving && deer.at().1 < 21.95 {
            stalled = if (now - x).abs() < 0.01 { stalled + 1 } else { 0 };
            longest = longest.max(stalled);
        }
        x = now;
        if deer.at().1 >= 22.0 && now > 5.0 {
            break;
        }
    }
    let deer = animals.find(id).expect("the deer vanished");
    assert!(deer.at().1 >= 22.0, "it never got up the step: {:?}", deer.at());
    assert!(longest <= 1, "it stood {longest} ticks at the riser before it went on");
}

/// **A long animal does not put its head into the wall it walks up to.**
/// Its collider is a square about its middle, and a deer is twice as long
/// as it is wide: it used to stop with its middle at the stone and its
/// head and neck in it -- "звери суют голову в блоки".
#[test]
fn a_deer_walking_at_a_wall_stops_with_its_head_out_of_the_stone() {
    let world = meadow(40);
    for z in -6..=6 {
        for y in 21..=22 {
            world.put(4, y, z, BLOCK_STONE);
        }
    }
    let mut animals = Animals::seeded(41);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("spawned");
    animals.face_for_test(id, 0.0);
    let (_, _, along) = Species::Deer.half_extents();
    let mut buried = 0;
    let mut nearest = f32::MAX;
    for _ in 0..200 {
        animals.step(&world, &player((-6.0, 21.0, 0.5)), 0.05, NOON);
        let Some(deer) = animals.find(id) else { break };
        let (x, y, z) = deer.at();
        let (sin, cos) = deer.yaw.sin_cos();
        let nose = (x + cos * (along - 0.05), y + 1.0, z + sin * (along - 0.05));
        nearest = nearest.min(4.0 - x);
        let cell = world.block(nose.0.floor() as i32, nose.1.floor() as i32, nose.2.floor() as i32);
        buried += usize::from(cell == Some(BLOCK_STONE));
    }
    assert!(nearest < 2.5, "the deer never came near the wall: {nearest:.2} off it");
    assert_eq!(buried, 0, "the deer's head was in the stone for {buried} ticks");
}

/// Two blocks is a wall, and has to stay one: it is what makes a pen
/// possible without a fence block existing.
#[test]
fn two_blocks_is_still_a_wall() {
    let world = meadow(20);
    for z in -20..=20 {
        for x in 4..=20 {
            world.put(x, 21, z, BLOCK_GRASS);
            world.put(x, 22, z, BLOCK_GRASS);
        }
    }
    let mut animals = Animals::seeded(3);
    let id = animals
        .spawn(Species::Deer, (0.5, 21.0, 0.5))
        .expect("deer");
    for _ in 0..400 {
        animals.step(&world, &player((-6.0, 21.0, 0.5)), 0.05, NOON);
    }
    let deer = animals.find(id).expect("the deer vanished");
    assert!(
        deer.at().1 < 22.0,
        "it climbed a two-block wall to y={:.2}",
        deer.at().1
    );
}

#[test]
fn a_bolting_animal_does_not_run_off_the_edge_of_the_world() {
    // A flee heading used to be "directly away from the player" and
    // nothing else, which is right in a field and wrong at the edge
    // of one. Here the player stands between the deer and the middle
    // of the meadow, so straight away from them is over the drop.
    let world = meadow(20);
    let mut animals = Animals::seeded(7);
    let id = animals.spawn(Species::Deer, (17.5, 21.0, 0.5)).expect("deer");
    for _ in 0..200 {
        animals.step(&world, &player((14.0, 21.0, 0.5)), 0.05, NOON);
    }
    let deer = animals.find(id).expect("it fell out of the world");
    assert!(
        deer.at().1 > 20.0,
        "it bolted off the cliff and is at y={}",
        deer.at().1
    );
    assert!(
        deer.at().0 < 21.0,
        "it ran past the edge at x=21: x={}",
        deer.at().0
    );
    // ...and it did actually run, rather than being saved by
    // standing still.
    assert!(
        apart(deer.at(), (17.5, 21.0, 0.5)) > 3.0,
        "it never left: {:?}",
        deer.at()
    );
}

#[test]
fn a_bolting_animal_goes_round_a_wall_rather_than_into_it() {
    let world = meadow(30);
    // A wall across the deer's escape, two blocks high so it cannot
    // be stepped over, with the ends left open.
    for z in -8..=8 {
        for y in 21..=22 {
            world.put(12, y, z, BLOCK_STONE);
        }
    }
    let mut animals = Animals::seeded(8);
    let id = animals.spawn(Species::Deer, (8.5, 21.0, 0.5)).expect("deer");
    for _ in 0..120 {
        animals.step(&world, &player((4.0, 21.0, 0.5)), 0.05, NOON);
    }
    let deer = animals.find(id).expect("alive");
    // It cannot get through the wall, so what it must not do is
    // spend the whole bolt with its nose against it.
    assert!(
        deer.at().2.abs() > 2.0,
        "it ran straight at the wall and stayed there: {:?}",
        deer.at()
    );
}

#[test]
fn one_deer_bolting_takes_the_rest_of_the_herd_with_it() {
    // What a herd is *for*. The third deer never sees the player --
    // it is fifteen metres off, past its own awareness -- and it
    // leaves anyway, because the second one did.
    let world = meadow(60);
    let mut animals = Animals::seeded(9);
    animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    animals.spawn(Species::Deer, (6.5, 21.0, 0.5)).expect("deer");
    let far = animals.spawn(Species::Deer, (12.5, 21.0, 0.5)).expect("deer");

    let mut startled = false;
    for _ in 0..60 {
        animals.step(&world, &player((-3.0, 21.0, 0.5)), 0.05, NOON);
        if animals.find(far).expect("alive").mind == Mind::Flee {
            startled = true;
            break;
        }
    }
    assert!(startled, "the herd stood and watched one of its own bolt");
}

#[test]
fn a_herd_that_has_spread_out_comes_back_together() {
    let world = meadow(60);
    let mut animals = Animals::seeded(10);
    let a = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    let b = animals.spawn(Species::Deer, (10.5, 21.0, 0.5)).expect("deer");
    // Somebody has to be online or the world forgets them, and they
    // must not be able to see him.
    let watcher = player((60.0, 21.0, 60.0));
    // The closest they ever get, rather than where they happen to be
    // at the end: a herd is a pair that keeps coming back to each
    // other, and the instant a run finishes on is a coin toss.
    let mut closest = f32::INFINITY;
    for _ in 0..600 {
        animals.step(&world, &watcher, 0.05, NOON);
        closest = closest.min(apart(
            animals.find(a).expect("alive").at(),
            animals.find(b).expect("alive").at(),
        ));
    }
    assert!(
        closest <= HERD_COMFORT,
        "ten metres apart in an empty field and neither went to look: closest {closest}"
    );
}

#[test]
fn a_beaten_boar_runs_rather_than_dying_where_it_stands() {
    // The one thing a boar used to do that nothing alive does.
    let world = meadow(60);
    let mut animals = Animals::seeded(11);
    let id = animals.spawn(Species::Boar, (4.0, 21.0, 0.5)).expect("boar");
    // Seven tenths of it off: under a third left, which is where
    // `BREAKS_OFF_BELOW` says a fight ends. The armour on a boar's
    // shoulders takes its share of every blow, so what is swung is
    // what has to *land* plus that -- see `Species::hide_armour`.
    //
    // **A fraction of its health rather than ten of its fourteen.**
    // The rule this is about is a fraction (`BREAKS_OFF_BELOW`), and
    // a fixed ten stopped meaning "beaten" the day
    // `animals::TOUGHNESS` multiplied every row in the table: ten off
    // a boar of seventy is a scratch, and the test reported a boar
    // coming back for more at a quarter health when it was standing
    // at six sevenths of it. `blow_taking` is what turns the fraction
    // into a swing, so the hide and `animals::WEAPON_BITE` in front of
    // it are stated once and not here.
    let taken = Species::Boar.blow_taking(Species::Boar.health() * 0.7);
    animals.strike(id, (1.0, 21.6, 0.5), 8.0, taken);

    let at = (1.0, 21.0, 0.5);
    let before = apart(animals.find(id).expect("alive").at(), at);
    let mut charged = false;
    for _ in 0..80 {
        animals.step(&world, &player(at), 0.05, NOON);
        charged |= animals.find(id).expect("alive").mind == Mind::Charge;
    }
    assert!(!charged, "it came back for more at a quarter health");
    let boar = animals.find(id).expect("alive");
    assert!(
        apart(boar.at(), at) > before + 2.0,
        "it broke off and stayed: {before} -> {}",
        apart(boar.at(), at)
    );
}

#[test]
fn a_boar_with_most_of_its_health_still_fights() {
    // The other side of the rule above: breaking off must be what a
    // beaten animal does, not what every animal does the moment it
    // is touched.
    let world = meadow(60);
    let mut animals = Animals::seeded(12);
    let id = animals.spawn(Species::Boar, (4.0, 21.0, 0.5)).expect("boar");
    animals.strike(id, (1.0, 21.6, 0.5), 8.0, 2.0);
    let mut came = false;
    for _ in 0..80 {
        animals.step(&world, &player((1.0, 21.0, 0.5)), 0.05, NOON);
        if animals.find(id).expect("alive").mind == Mind::Charge {
            came = true;
            break;
        }
    }
    assert!(came, "a scratch sent it home");
}

#[test]
fn the_herd_settles_after_dark() {
    // Not sleep -- they still startle -- but a night with the same
    // amount of wandering in it as noon is a clock nothing in the
    // world can tell the time by.
    const MIDNIGHT: f32 = 0.0;
    let idling = |hour: f32| {
        // **The spawner is held off, rather than dodged.** What has
        // to be kept out of this measurement is arrivals -- what the
        // spawner added over the minute was, at night, wolves: they
        // hunted, the deer they found ran, and a test about deer
        // standing still was measuring how well a pack hunts.
        //
        // That used to be arranged geometrically, by standing the
        // watcher 88 blocks off a 32-block meadow so that the whole
        // spawn ring fell on unloaded ground. Two numbers moved when
        // the animals were made rare and it stopped working: the
        // ring is 36 to 72 blocks now (`SPAWN_MIN`), which reaches
        // the meadow from there, and deer walk a fifth faster, so
        // one of them crossed `DESPAWN_DISTANCE` inside the minute
        // and the herd came back five. There is no watcher position
        // that satisfies both any more.
        //
        // So the fixture says what it means: no spawns, and a
        // watcher close enough that nothing is ever forgotten and
        // far enough (fifty blocks, against a deer's awareness of
        // twelve) that nothing is ever frightened.
        let world = meadow(34);
        let mut animals = Animals::seeded(13);
        animals.next_spawn = f32::INFINITY;
        // Twelve and a half apart: outside `HERD_RADIUS`, so six
        // separate deer rather than one herd being pulled together.
        let herd: Vec<EntityId> = (0..6)
            .map(|i| {
                animals
                    .spawn(Species::Deer, (i as f32 * 12.5 - 31.25, 21.0, 0.5))
                    .expect("deer")
            })
            .collect();
        let watcher = player((0.5, 21.0, 50.0));
        let (mut idle, mut total) = (0u32, 0u32);
        for _ in 0..1200 {
            animals.step(&world, &watcher, 0.05, hour);
            assert_eq!(animals.len(), 6, "something spawned or something was forgotten");
            for animal in animals.animals.iter().filter(|a| herd.contains(&a.id)) {
                total += 1;
                idle += u32::from(animal.mind == Mind::Idle);
            }
        }
        f64::from(idle) / f64::from(total)
    };
    let night = idling(MIDNIGHT);
    let day = idling(NOON);
    assert!(
        night > day + 0.15,
        "the herd keeps the same hours all round the clock: {night} at night, {day} by day"
    );
}

#[test]
fn an_animal_that_walks_into_something_thinks_again_soon() {
    // It used to stand against whatever stopped it until its next
    // scheduled thought, which in the middle of a bolt is most of
    // three seconds of a deer pressed into a rock face.
    let world = meadow(20);
    for z in -6..=6 {
        for y in 21..=22 {
            world.put(4, y, z, BLOCK_STONE);
        }
    }
    let mut animals = Animals::seeded(14);
    let id = animals.spawn(Species::Deer, (2.5, 21.0, 0.5)).expect("deer");
    // Point it at the wall and let it walk.
    {
        let deer = animals.animals.iter_mut().find(|a| a.id == id).expect("alive");
        deer.mind = Mind::Wander;
        deer.yaw = 0.0;
        deer.wants_yaw = 0.0;
        deer.next_thought = 5.0;
    }
    for _ in 0..40 {
        animals.step(&world, &player((0.5, 21.0, 60.0)), 0.05, NOON);
    }
    // Two seconds. Without the rethink its heading is whatever it
    // was told to face five seconds ago, because nothing else can
    // change it.
    let deer = animals.find(id).expect("alive");
    assert!(
        !(deer.mind == Mind::Wander && deer.wants_yaw == 0.0),
        "it is still walking into the wall, waiting for a thought three seconds off"
    );
}

#[test]
fn a_wolf_hunts_a_deer_with_no_player_anywhere_near() {
    // **The change that makes these animals a world.** Nobody is
    // watching, nobody is being chased, and the wolf still has
    // something to do -- which is the whole difference between an
    // ecosystem and four kinds of furniture standing in a field.
    let world = meadow(80);
    let mut animals = Animals::seeded(41);
    let wolf = animals.spawn(Species::Wolf, (0.5, 21.0, 0.5)).expect("wolf");
    let deer = animals.spawn(Species::Deer, (12.5, 21.0, 0.5)).expect("deer");
    // Far off, and out of everyone's awareness.
    let watcher = player((0.5, 21.0, 80.0));

    let start = apart(
        animals.find(wolf).expect("alive").at(),
        animals.find(deer).expect("alive").at(),
    );
    let mut hunted = false;
    let mut chased = false;
    let mut deer_ran = false;
    for _ in 0..400 {
        animals.step(&world, &watcher, 0.05, NOON);
        let Some(w) = animals.find(wolf) else { break };
        hunted |= w.quarry == Some(deer);
        chased |= matches!(w.mind, Mind::Chase | Mind::Charge);
        deer_ran |= animals.find(deer).is_none_or(|d| d.mind == Mind::Flee);
    }
    assert!(hunted, "the wolf never noticed the deer");
    assert!(deer_ran, "the deer grazed beside a hunting wolf");
    // ...and it ran rather than only thinking about it. Whether it
    // *caught* the deer is not this test's business -- a deer that
    // gets clean away is a legitimate end to a chase, and which one
    // happens depends on where the two of them started.
    let _ = start;
    assert!(chased, "the wolf never broke into a run after it");
}

#[test]
fn a_deer_runs_from_a_wolf_the_way_it_runs_from_a_person() {
    let world = meadow(80);
    let mut animals = Animals::seeded(42);
    let deer = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    animals.spawn(Species::Wolf, (8.5, 21.0, 0.5)).expect("wolf");
    let watcher = player((0.5, 21.0, 80.0));
    let mut fled = false;
    for _ in 0..60 {
        animals.step(&world, &watcher, 0.05, NOON);
        fled |= animals.find(deer).is_some_and(|d| d.mind == Mind::Flee);
    }
    assert!(fled, "a deer stood still while a wolf walked up to it");
}

#[test]
fn a_fed_wolf_leaves_the_deer_alone() {
    // The stomach, and it is population control as much as realism: a
    // pack that hunted without pause would clear the spawn radius and
    // leave the player in an empty world for reasons they cannot see.
    let world = meadow(80);
    let mut animals = Animals::seeded(43);
    let wolf = animals.spawn(Species::Wolf, (0.5, 21.0, 0.5)).expect("wolf");
    let deer = animals.spawn(Species::Deer, (6.5, 21.0, 0.5)).expect("deer");
    {
        let w = animals.animals.iter_mut().find(|a| a.id == wolf).expect("alive");
        w.fed_for = Species::Wolf.fed_seconds();
    }
    let watcher = player((0.5, 21.0, 80.0));
    for _ in 0..200 {
        animals.step(&world, &watcher, 0.05, NOON);
        assert!(
            animals.find(wolf).is_some_and(|w| w.quarry.is_none()),
            "a wolf that had just eaten went hunting"
        );
        assert!(animals.find(deer).is_some(), "it ate a second deer on a full stomach");
    }
    // ...and the deer is not spending its life running from something
    // that is not coming.
    assert_ne!(
        animals.find(deer).expect("alive").mind,
        Mind::Flee,
        "the deer is fleeing a wolf that is asleep"
    );
}

#[test]
fn a_hunt_that_lands_kills_the_deer_and_fills_the_wolf() {
    // Set up the moment of the catch directly: the chase itself is
    // the two tests above, and what this one is about is what
    // happens when the teeth arrive.
    //
    // **A meadow the deer cannot outrun the despawner across.** It
    // was eighty blocks with the watcher at the far edge of it, and
    // once the deer ran at 6.9 instead of 6.2 the chase carried it
    // past `DESPAWN_DISTANCE` from the only player -- so the deer
    // vanished, `find` said it was gone, and the test read that as a
    // kill. Forty blocks with the watcher halfway out keeps every
    // corner of it inside ninety-six, and the spawner is held off so
    // nothing else wanders into the chase.
    let world = meadow(40);
    let mut animals = Animals::seeded(44);
    animals.next_spawn = f32::INFINITY;
    let wolf = animals.spawn(Species::Wolf, (0.5, 21.0, 0.5)).expect("wolf");
    let deer = animals.spawn(Species::Deer, (1.6, 21.0, 0.5)).expect("deer");
    {
        let d = animals.animals.iter_mut().find(|a| a.id == deer).expect("alive");
        d.health = 1.0; // one bite from the end
    }
    {
        let w = animals.animals.iter_mut().find(|a| a.id == wolf).expect("alive");
        w.next_thought = 0.0;
    }
    animals.face_for_test(wolf, 0.0); // east, which is where the deer is
    // Outside a wolf's awareness (eighteen) and near enough that
    // nothing in the meadow is ever forgotten.
    let watcher = player((0.5, 21.0, 30.0));
    // **The wolf is pointed at its dinner and allowed to think on the
    // first tick**, which is the difference between staging the
    // moment of the catch and staging a chase and hoping.
    //
    // `bite` needs three things at once -- the quarry inside
    // `BITE_RANGE`, inside `GORE_ARC` of the wolf's nose, and a tick
    // on which this wolf actually thinks, because `seen.quarry` is
    // only gathered on those. A wolf spawned facing a random bearing
    // met all three by luck, and once the deer ran at 6.9 instead of
    // 6.2 the luck ran out: the first pass missed, the chase went on
    // for twenty seconds, and it ended with both of them off the far
    // edge of the meadow. Setting the facing is not weakening the
    // test -- which way an animal happens to have been spawned
    // pointing is exactly what it is not about.
    for _ in 0..120 {
        animals.step(&world, &watcher, 0.05, NOON);
        if animals.find(deer).is_none() {
            break;
        }
    }
    assert!(animals.find(deer).is_none(), "the wolf never closed its jaws");
    let wolf = animals.find(wolf).expect("alive");
    assert!(wolf.fed_for > 0.0, "it made a kill and stayed hungry");
    assert_eq!(wolf.quarry, None, "it is still chasing something that is gone");
    // The kill counts, and it leaves nothing on the ground -- see
    // `settle_bites`.
    let (_, killed, _) = animals.stats();
    assert_eq!(killed, 1);
}

#[test]
fn a_pack_fans_out_and_a_lone_animal_aims_straight() {
    // The bug this test exists for: the first version of the lane
    // gave *every* charge a sideways offset, including a boar's, and
    // a charge aimed two metres to the left of a person arrives with
    // its flank forward and cannot land a blow at all.
    let alone = Neighbours {
        centre: None,
        company: 0,
        alarm: None,
        quarry: None,
        threat: None,
        packmate: None,
        leader: None,
        straggler: None,
    };
    let crowded = Neighbours { company: 2, ..alone };
    let mut animals = Animals::seeded(45);
    let boar = animals.spawn(Species::Boar, (0.5, 21.0, 0.5)).expect("boar");
    let wolf = animals.spawn(Species::Wolf, (0.5, 21.0, 4.5)).expect("wolf");
    let lane_of = |animals: &Animals, id, seen: &Neighbours| {
        pack_lane(animals.find(id).expect("alive"), seen)
    };
    assert_eq!(lane_of(&animals, boar, &crowded), 0.0, "a boar took a lane");
    assert_eq!(lane_of(&animals, wolf, &alone), 0.0, "a lone wolf took a lane");
    // In company it takes one -- which side does not matter, only
    // that it is off the line.
    assert_ne!(lane_of(&animals, wolf, &crowded), 0.0, "a pack ran single file");
}

#[test]
fn a_grazing_animal_walks_toward_something_to_eat() {
    // A wander aimed at nothing is a random walk with an animal drawn
    // on it. This is the same cost and reads as foraging.
    let world = TestWorld::default();
    // Bare stone, so nothing counts as food except the one patch.
    for z in -20..=20 {
        for x in -20..=20 {
            world.put(x, 20, z, BLOCK_STONE);
            for y in 21..30 {
                world.put(x, y, z, BLOCK_AIR);
            }
        }
    }
    // A stand of grass six blocks off, along +X and nowhere else.
    for z in -1..=1 {
        for x in 5..=7 {
            world.put(x, 20, z, BLOCK_GRASS);
            world.put(x, 21, z, primitive_shared::types::BLOCK_TALL_GRASS);
        }
    }
    let mut animals = Animals::seeded(46);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    let heading = {
        let deer = animals.find(id).expect("alive");
        food_heading(&world, deer)
    };
    let heading = heading.expect("it could not find a meadow six metres away");
    // +X is a yaw of zero; the grass is that way and nothing else is.
    assert!(
        heading.cos() > 0.7,
        "it set off away from the only food on the map: yaw {heading}"
    );
}

#[test]
fn a_lone_wolf_follows_and_does_not_bite() {
    // The rule that keeps a predator from making the whole map
    // hostile: what a player sees is one animal, and one animal is
    // something they can walk past.
    let world = meadow(60);
    let mut animals = Animals::seeded(31);
    let id = animals.spawn(Species::Wolf, (4.0, 21.0, 0.5)).expect("wolf");
    let mut blows = Vec::new();
    let mut charged = false;
    for _ in 0..400 {
        blows.extend(animals.step(&world, &player((1.0, 21.0, 0.5)), 0.05, NOON));
        charged |= animals.find(id).expect("alive").mind == Mind::Charge;
    }
    assert!(!charged, "one wolf took on a person by itself");
    assert!(blows.is_empty(), "it bit somebody: {blows:?}");
    // ...and it has not simply wandered off either. It is watching.
    let wolf = animals.find(id).expect("alive");
    assert!(
        apart(wolf.at(), (1.0, 21.0, 0.5)) < Species::Wolf.awareness(),
        "it lost interest entirely: {:?}",
        wolf.at()
    );
}

#[test]
fn two_wolves_are_a_pack_and_a_pack_comes() {
    // The other half. Nothing about either wolf changed -- what
    // changed is that there are two of them.
    let world = meadow(60);
    let mut animals = Animals::seeded(32);
    let id = animals.spawn(Species::Wolf, (4.0, 21.0, 0.5)).expect("wolf");
    animals.spawn(Species::Wolf, (4.0, 21.0, 3.5)).expect("wolf");

    let mut charged = false;
    for _ in 0..200 {
        animals.step(&world, &player((1.0, 21.0, 0.5)), 0.05, NOON);
        if animals.find(id).expect("alive").mind == Mind::Charge {
            charged = true;
            break;
        }
    }
    assert!(charged, "two wolves stood and watched");
}

#[test]
fn a_wolf_that_has_been_hit_does_not_wait_for_help() {
    // Nerve from a grudge rather than from numbers. Without this a
    // lone wolf is something a player can hit for free, which is a
    // predator you farm rather than one you avoid.
    let world = meadow(60);
    let mut animals = Animals::seeded(33);
    let id = animals.spawn(Species::Wolf, (5.0, 21.0, 0.5)).expect("wolf");
    animals.strike(id, (1.0, 21.6, 0.5), 8.0, 1.0);
    let mut charged = false;
    for _ in 0..200 {
        animals.step(&world, &player((1.0, 21.0, 0.5)), 0.05, NOON);
        if animals.find(id).expect("alive").mind == Mind::Charge {
            charged = true;
            break;
        }
    }
    assert!(charged, "a wolf that was speared went back to grazing");
}

#[test]
fn the_spawner_makes_mostly_prey_and_more_wolves_after_dark() {
    let counts = |hour: f32, seed: u64| {
        let mut animals = Animals::seeded(seed);
        let night = is_night(hour);
        let mut wolves = 0;
        for _ in 0..400 {
            // In a meadow: the wolf's country. The savanna's own version
            // of this is `the_savanna_spawns_zebra_antelope_and_lions_and_nothing_from_the_woods`.
            match animals.pick_species(night, primitive_shared::worldgen::Biome::Plains) {
                Some(Species::Wolf) => wolves += 1,
                Some(_) => {}
                None => panic!("nothing spawns"),
            }
        }
        wolves
    };
    let by_day = counts(NOON, 34);
    let by_night = counts(0.0, 34);
    assert!(
        by_night > by_day,
        "the night is no different: {by_day} wolves by day, {by_night} by night"
    );
    assert!(by_night < 200, "more than half of everything alive is a wolf");
}

#[test]
fn a_wood_has_more_wolves_and_bears_than_a_meadow_and_is_still_mostly_prey() {
    // "медведи и волки в лесах очень редкие или их нету вовсе".
    let predators = |biome, night: bool| {
        let mut animals = Animals::seeded(77);
        let mut hunters = 0;
        for _ in 0..2000 {
            if matches!(animals.pick_species(night, biome), Some(Species::Wolf | Species::Bear)) {
                hunters += 1;
            }
        }
        hunters
    };
    use primitive_shared::worldgen::Biome;
    let (wood, meadow) = (predators(Biome::Forest, false), predators(Biome::Plains, false));
    assert!(wood > meadow * 2, "a wood by day has {wood} predators in 2000 against a meadow's {meadow}");
    assert!(wood > 400, "a wood by day is still nearly safe: {wood} predators in 2000");
    let night = predators(Biome::Forest, true);
    assert!(night < 800, "a wood at night is {night} predators in 2000: a siege, not a night");
}

#[test]
fn an_animal_stands_on_the_ground_rather_than_in_it_or_over_it() {
    let world = meadow(20);
    let mut animals = Animals::seeded(1);
    let id = animals.spawn(Species::Deer, (0.5, 25.0, 0.5)).expect("spawned");
    for _ in 0..200 {
        animals.step(&world, &player((0.5, 21.0, 30.0)), 0.05, NOON);
    }
    let deer = animals.find(id).expect("still there");
    assert!(
        (deer.at().1 - 21.0).abs() < 0.01,
        "it settled at y={} rather than on the turf at 21",
        deer.at().1
    );
}

#[test]
fn a_boar_watches_from_a_distance_and_is_left_alone() {
    // **The rule the whole animal turns on.** A boar that charged
    // everything it could see made the wood it stood in impassable:
    // there was no distance at which a player could decide to leave
    // one be. At seven metres it notices you and stops; at three it
    // takes offence.
    let world = meadow(40);
    let mut animals = Animals::seeded(21);
    let id = animals.spawn(Species::Boar, (6.0, 21.0, 0.5)).expect("boar");

    // Five metres away: inside its awareness, outside its patience.
    for _ in 0..200 {
        animals.step(&world, &player((1.0, 21.0, 0.5)), 0.05, NOON);
    }
    let boar = animals.find(id).expect("alive");
    assert_eq!(boar.mind, Mind::Watch, "it charged somebody who kept their distance");
    // ...and it is looking at them rather than wandering off.
    assert!(boar.yaw.cos() < 0.0, "it is watching in the wrong direction");

    // Now walk into it.
    for _ in 0..40 {
        let at = animals.find(id).expect("alive").at();
        animals.step(&world, &player((at.0 - 1.5, at.1, at.2)), 0.05, NOON);
    }
    assert!(
        matches!(
            animals.find(id).expect("alive").mind,
            Mind::Charge | Mind::Recover
        ),
        "it ignored somebody standing on top of it"
    );
}

#[test]
fn a_charge_runs_at_the_ground_rather_than_at_the_player() {
    // What makes it dodgeable: the boar commits to a patch of earth
    // and cannot steer once it has. A charge that tracked the player
    // is a charge nobody can do anything about but run.
    let world = meadow(60);
    let mut animals = Animals::seeded(22);
    let id = animals.spawn(Species::Boar, (10.0, 21.0, 0.5)).expect("boar");

    // Provoke it from close range, then step aside.
    for _ in 0..30 {
        animals.step(&world, &player((9.0, 21.0, 0.5)), 0.05, NOON);
    }
    assert_eq!(animals.find(id).expect("alive").mind, Mind::Charge);

    // The player is now well off the line of the charge. Half a
    // second of it: the boar should carry on the way it was going
    // and not swing round after them.
    let before = animals.find(id).expect("alive").at();
    for _ in 0..10 {
        animals.step(&world, &player((9.0, 21.0, 12.0)), 0.05, NOON);
    }
    let after = animals.find(id).expect("alive").at();
    // It may *curve* -- a charge steers toward the ground it was
    // aimed at, and an animal that had not finished turning when the
    // charge began still has some of that turn left in it. What it
    // must not do is follow: the player is twelve blocks off the
    // line, and the boar should not have gone appreciably that way.
    assert!(
        (after.2 - before.2).abs() < 3.0,
        "it turned after the player mid-charge: z went from {} to {}",
        before.2,
        after.2
    );
    assert!(
        after.0 < before.0 - 0.5,
        "it did not press on with the charge: x went from {} to {}",
        before.0,
        after.0
    );
}

#[test]
fn a_charge_ends_in_a_pause_that_can_be_hit() {
    // The window the fight happens in. A boar with no recovery is a
    // boar you can only run from.
    let world = meadow(40);
    let mut animals = Animals::seeded(23);
    let id = animals.spawn(Species::Boar, (3.0, 21.0, 0.5)).expect("boar");

    let mut recovered = false;
    for _ in 0..200 {
        animals.step(&world, &player((1.0, 21.0, 0.5)), 0.05, NOON);
        if animals.find(id).expect("alive").mind == Mind::Recover {
            recovered = true;
            break;
        }
    }
    assert!(recovered, "it charged for ever without drawing breath");
}

#[test]
fn hitting_one_starts_a_fight_it_eventually_drops() {
    // A grudge, and an end to it. Without the first, backing off
    // four metres cancels a fight you started; without the second,
    // the only way out of one is to kill the animal.
    let world = meadow(80);
    let mut animals = Animals::seeded(24);
    let id = animals.spawn(Species::Boar, (6.0, 21.0, 0.5)).expect("boar");
    animals.strike(id, (1.0, 21.6, 0.5), 8.0, 1.0);
    assert!(animals.find(id).expect("alive").angry_for > 0.0);

    // Well outside its awareness, and it comes anyway.
    let mut came = false;
    for _ in 0..60 {
        animals.step(&world, &player((1.0, 21.0, 0.5)), 0.05, NOON);
        if animals.find(id).expect("alive").mind == Mind::Charge {
            came = true;
            break;
        }
    }
    assert!(came, "a wounded boar shrugged it off");

    // ...and once the grudge runs out it goes back to being an
    // animal in a field. Fifty metres, not three hundred: past
    // three hundred it is not calm, it is *forgotten* -- see
    // `forget_the_distant` -- and a despawned boar would pass this
    // test for the wrong reason.
    for _ in 0..((Species::Boar.grudge_seconds() / 0.05) as usize + 200) {
        animals.step(&world, &player((50.0, 21.0, 0.5)), 0.05, NOON);
    }
    let boar = animals.find(id).expect("alive");
    assert!(
        matches!(boar.mind, Mind::Idle | Mind::Wander),
        "it is still angry at somebody three hundred metres away: {:?}",
        boar.mind
    );
    assert_eq!(boar.angry_for, 0.0);
}

#[test]
fn a_deer_runs_from_a_player_and_a_boar_comes_at_one() {
    let world = meadow(40);
    let watcher = player((0.5, 21.0, 0.5));

    let mut running = Animals::seeded(2);
    let deer = running.spawn(Species::Deer, (6.5, 21.0, 0.5)).expect("deer");
    // The boar starts inside its own provoking range, because a boar
    // at six metres now watches rather than charges -- which is the
    // point of `a_boar_watches_from_a_distance_and_is_left_alone`.
    let mut charging = Animals::seeded(2);
    let boar = charging.spawn(Species::Boar, (2.6, 21.0, 0.5)).expect("boar");

    let distance = |a: &Animals, id: EntityId| {
        let at = a.find(id).expect("alive").at();
        ((at.0 - 0.5).powi(2) + (at.2 - 0.5).powi(2)).sqrt()
    };
    let deer_before = distance(&running, deer);
    let boar_before = distance(&charging, boar);

    // The *closest* the boar got, not where it ended up: a charge
    // overshoots by three metres, so an animal that ran straight
    // over the player finishes further away than it started. See
    // `start_charge`.
    let mut boar_closest = boar_before;
    for _ in 0..80 {
        running.step(&world, &watcher, 0.05, NOON);
        charging.step(&world, &watcher, 0.05, NOON);
        boar_closest = boar_closest.min(distance(&charging, boar));
    }

    assert!(
        distance(&running, deer) > deer_before + 1.0,
        "the deer did not run"
    );
    assert!(
        boar_closest < boar_before - 1.0,
        "the boar did not come: it got no nearer than {boar_closest} of {boar_before}"
    );
}

#[test]
fn a_boar_that_reaches_you_hurts_you_and_then_waits() {
    let world = meadow(20);
    let mut animals = Animals::seeded(3);
    animals.spawn(Species::Boar, (1.0, 21.0, 0.5)).expect("boar");
    let victim = player((0.5, 21.0, 0.5));

    let mut blows = Vec::new();
    for _ in 0..40 {
        blows.extend(animals.step(&world, &victim, 0.05, NOON));
    }
    assert!(!blows.is_empty(), "a boar standing on somebody did nothing");
    assert_eq!(blows[0].victim, 1);
    assert_eq!(blows[0].damage, Species::Boar.damage());
    // ...and it says what did it, or the death message names the
    // wrong animal.
    assert_eq!(blows[0].species, Species::Boar);

    // ...and then it waits. Two seconds of ticks at a two-second
    // interval is one more blow at the very most -- not forty.
    let mut again = Vec::new();
    for _ in 0..40 {
        again.extend(animals.step(&world, &victim, 0.05, NOON));
    }
    assert!(
        again.len() <= 1,
        "it landed {} more blows in two seconds",
        again.len()
    );
}

#[test]
fn nothing_that_runs_ever_hits_anybody() {
    let world = meadow(20);
    for species in [Species::Hare, Species::Deer] {
        let mut animals = Animals::seeded(4);
        animals.spawn(species, (0.6, 21.0, 0.5)).expect("spawned");
        let victim = player((0.5, 21.0, 0.5));
        let mut blows = Vec::new();
        for _ in 0..200 {
            blows.extend(animals.step(&world, &victim, 0.05, NOON));
        }
        assert!(blows.is_empty(), "a {} attacked somebody", species.name());
    }
}

#[test]
fn hitting_one_enough_times_kills_it_and_leaves_something() {
    let mut animals = Animals::seeded(5);
    let id = animals.spawn(Species::Hare, (0.5, 21.0, 0.5)).expect("hare");
    let from = (0.5, 21.6, 0.5);

    assert_eq!(animals.strike(id, from, 3.0, 1.0), Struck::Hurt);
    assert_eq!(animals.len(), 1);

    // One point a blow until it goes, and the bound is the hare's own
    // health rather than ten: `animals::TOUGHNESS` made a hare twenty
    // points, and ten blows of one left it standing with the test
    // reporting that it never died.
    let mut killed = None;
    for _ in 0..(Species::Hare.health().ceil() as usize + 2) {
        if let Struck::Killed { species, at } = animals.strike(id, from, 3.0, 1.0) {
            killed = Some((species, at));
            break;
        }
    }
    let (species, at) = killed.expect("the hare never died");
    // What it says died is what died, and where it says so is where
    // it stood -- the carcass goes in that cell (`lib::lay_carcass`).
    assert_eq!(species, Species::Hare);
    assert!((at.0 - 0.5).abs() < 1.0 && (at.2 - 0.5).abs() < 1.0);
    assert!(animals.is_empty());
    assert_eq!(animals.stats().1, 1);
    // ...and a swing at a corpse is a miss rather than a second kill.
    assert_eq!(animals.strike(id, from, 3.0, 1.0), Struck::Missed);
}

#[test]
fn a_swing_from_across_the_field_misses() {
    let mut animals = Animals::seeded(6);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    assert_eq!(animals.strike(id, (40.0, 21.6, 40.0), 4.0, 5.0), Struck::Missed);
    assert_eq!(animals.len(), 1, "a missed swing killed it anyway");
}

#[test]
fn a_struck_boar_faces_the_blow_rather_than_turning_its_back() {
    // **What "the animals are stupid" was.** A hit turned everything
    // round -- flee, facing away -- so a boar spent a fight
    // pirouetting: hit, spin away, think, spin back, gore, hit, spin
    // away. It stands its ground now: rocked back, facing whoever
    // landed it, and coming again on the thought after.
    let world = meadow(30);
    let mut animals = Animals::seeded(7);
    let id = animals.spawn(Species::Boar, (4.5, 21.0, 0.5)).expect("boar");
    animals.strike(id, (0.5, 21.6, 0.5), 6.0, 1.0);
    let struck = animals.find(id).expect("alive");
    assert_eq!(struck.mind, Mind::Recover, "it ran from one blow");
    // Facing the player at (0.5, 0.5) from (4.5, 0.5) is facing
    // along -x, which is a yaw of pi.
    let facing = (struck.yaw.cos(), struck.yaw.sin());
    assert!(
        facing.0 < -0.7,
        "it is facing ({:.2}, {:.2}) rather than at the player",
        facing.0,
        facing.1
    );
    // ...and it was shoved, which is what a landed blow has to look
    // like now that it does not spin.
    assert!(struck.velocity.0 > 0.5, "the blow moved nothing");

    // ...and once the flinch is over, a player still in front of it
    // is a player it comes at again -- and a boar it has been hit by
    // is one it comes at wherever they go, for as long as the grudge
    // lasts.
    for _ in 0..((FLINCH_SECONDS / 0.05) as usize + 40) {
        let at = animals.find(id).expect("alive").at();
        animals.step(&world, &player((at.0 - 2.0, at.1, at.2)), 0.05, NOON);
    }
    assert!(
        matches!(
            animals.find(id).expect("alive").mind,
            Mind::Charge | Mind::Recover
        ),
        "a wounded boar did not come back"
    );
}

#[test]
fn a_struck_deer_runs_and_a_beaten_boar_runs_too() {
    // The other half of the rule. Prey never stands, and neither
    // does anything that has had enough: a boar that fought to the
    // death every time would be a boar with no way out of a fight it
    // is losing -- see `BREAKS_OFF_BELOW`.
    let mut animals = Animals::seeded(8);
    let deer = animals.spawn(Species::Deer, (4.5, 21.0, 0.5)).expect("deer");
    animals.strike(deer, (0.5, 21.6, 0.5), 6.0, 1.0);
    assert_eq!(animals.find(deer).expect("alive").mind, Mind::Flee);

    let boar = animals.spawn(Species::Boar, (4.5, 21.0, 8.5)).expect("boar");
    // `blow_taking` puts back what the blow loses on the way in: the
    // armour every hit pays first (`Species::hide_armour`) and the
    // bite it is multiplied by (`animals::WEAPON_BITE`).
    let nearly =
        Species::Boar.blow_taking(Species::Boar.health() * (1.0 - BREAKS_OFF_BELOW) + 0.1);
    animals.strike(boar, (0.5, 21.6, 8.5), 6.0, nearly);
    assert_eq!(
        animals.find(boar).expect("alive").mind,
        Mind::Flee,
        "a boar down to its last third stood and fought"
    );
}

#[test]
fn an_animal_stops_at_the_water_rather_than_walking_over_it() {
    // Buoyancy on its own floats an animal to the surface and leaves
    // it strolling across the top of a lake, because nothing
    // horizontal is in its way -- which from the shore looks exactly
    // like an animal that cannot tell water from ground.
    use primitive_shared::types::BLOCK_WATER;
    let world = meadow(40);
    // A lake filling everything past x = 4.
    for z in -40..=40 {
        for x in 5..40 {
            world.put(x, 20, z, BLOCK_WATER);
            world.put(x, 21, z, BLOCK_WATER);
        }
    }

    let mut animals = Animals::seeded(31);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    // Driven at the water by a player standing on the dry side.
    for _ in 0..400 {
        animals.step(&world, &player((-6.0, 21.0, 0.5)), 0.05, NOON);
    }
    let at = animals.find(id).expect("alive").at();
    assert!(
        at.0 < 6.0,
        "it walked {:.1} blocks out into the lake",
        at.0 - 5.0
    );
}

/// A meadow with a lake filling everything from `edge` eastward.
///
/// Two blocks of water on a stone bed, so its surface (y = 21) is
/// level with the ground an animal stands on beside it -- which is
/// what a pond in a meadow looks like and what the drinking tests
/// want. `meadow_with_a_banked_lake` is the awkward version.
fn meadow_with_a_lake(span: i32, edge: i32) -> TestWorld {
    use primitive_shared::types::BLOCK_WATER;
    let world = meadow(span);
    for z in -span..=span {
        for x in edge..=span {
            world.put(x, 19, z, BLOCK_STONE);
            world.put(x, 20, z, BLOCK_WATER);
            world.put(x, 21, z, BLOCK_WATER);
        }
    }
    world
}

#[test]
fn a_thirsty_deer_walks_to_the_lake_and_not_into_it() {
    // **Both halves of the mechanic in one statement.** A deer that
    // never went to water is scenery that happens to be hungry; a
    // deer that walked into the lake to reach the water is the bug
    // the no-swimming rule exists to prevent, arriving through the
    // front door. So: it must get to the bank, it must stop there,
    // and its head must go down (`Mind::Drink`).
    let world = meadow_with_a_lake(40, 5);
    let mut animals = Animals::seeded(71);
    let id = animals.spawn(Species::Deer, (-8.5, 21.0, 0.5)).expect("deer");
    {
        let deer = animals.animals.iter_mut().find(|a| a.id == id).expect("alive");
        deer.thirst = THIRSTY_AT + 5.0;
    }
    // Somebody has to be online or the world forgets the deer, and
    // he must be too far off to be worth running from -- thirst is
    // only ever a thing an unbothered animal does.
    let watcher = player((-8.5, 21.0, 80.0));

    let mut drank = false;
    for _ in 0..600 {
        animals.step(&world, &watcher, 0.05, NOON);
        let deer = animals.find(id).expect("alive");
        assert!(
            !enters_liquid(&world, primitive_shared::geometry::wide(deer.at())),
            "it waded in to drink: {:?}",
            deer.at()
        );
        drank |= deer.mind == Mind::Drink;
    }
    assert!(drank, "a thirsty deer twelve blocks from a lake never went to it");
    let deer = animals.find(id).expect("alive");
    assert!(
        deer.at().0 > 2.0,
        "it never reached the bank at x = 5: x = {:.1}",
        deer.at().0
    );
    // ...and the drink was worth taking: it is no longer thirsty.
    assert!(
        deer.thirst < THIRSTY_AT,
        "it stood at the water for ten seconds and is as thirsty as it was: {:.0}",
        deer.thirst
    );
}

#[test]
fn a_thirsty_animal_runs_from_a_wolf_rather_than_finishing_its_drink() {
    // Thirst must be the *last* thing an animal thinks about. It is
    // reached from `graze` alone, which is only called when there is
    // nothing to run from -- this is the test that says so, because
    // "it is only called from there" is a fact about today's code
    // and the rule is about the animal.
    let world = meadow_with_a_lake(60, 5);
    let mut animals = Animals::seeded(72);
    let deer = animals.spawn(Species::Deer, (2.5, 21.0, 0.5)).expect("deer");
    {
        let d = animals.animals.iter_mut().find(|a| a.id == deer).expect("alive");
        d.thirst = THIRST_CAP;
    }
    let watcher = player((2.5, 21.0, 80.0));
    // Let it get its head down first, so what the wolf interrupts is
    // an actual drink.
    let mut drank = false;
    for _ in 0..200 {
        animals.step(&world, &watcher, 0.05, NOON);
        drank |= animals.find(deer).expect("alive").mind == Mind::Drink;
        if drank {
            break;
        }
    }
    assert!(drank, "it never started drinking, so there is nothing to interrupt");
    animals.spawn(Species::Wolf, (-4.5, 21.0, 0.5)).expect("wolf");
    let mut fled = false;
    for _ in 0..100 {
        animals.step(&world, &watcher, 0.05, NOON);
        let Some(d) = animals.find(deer) else { break };
        fled |= d.mind == Mind::Flee;
    }
    assert!(fled, "it went on drinking with a wolf walking up to it");
}

#[test]
fn an_animal_that_ends_up_in_a_lake_makes_for_the_shore() {
    // **What water used to be to an animal that was in it: nothing
    // at all.** Buoyancy held it at the surface and it went on
    // wandering on whatever heading it last picked, at a third of
    // its speed -- so a deer that was pushed, spawned or chased into
    // a pond milled about in the middle of it until it happened to
    // drift against a bank. It now looks for the nearest dry ground
    // and goes there.
    let world = meadow_with_a_lake(40, 5);
    let mut animals = Animals::seeded(73);
    // Nine blocks out into the water, which is well past drifting
    // distance.
    let id = animals.spawn(Species::Deer, (14.5, 21.0, 0.5)).expect("deer");
    let watcher = player((-8.5, 21.0, 60.0));
    for _ in 0..600 {
        animals.step(&world, &watcher, 0.05, NOON);
        if animals.find(id).is_some_and(|d| d.at().0 < 4.5) {
            break;
        }
    }
    let deer = animals.find(id).expect("it drowned");
    // Dry land, judged by where it is standing rather than by
    // whether the water has it at this instant: a floating body bobs
    // in and out of `enters_liquid` several times a second.
    assert!(
        deer.at().0 < 5.0,
        "it is still out in the lake at {:?} after half a minute",
        deer.at()
    );
    assert!(
        !enters_liquid(&world, primitive_shared::geometry::wide(deer.at())),
        "it got to the shore and stood in the shallows: {:?}",
        deer.at()
    );
}

#[test]
fn an_animal_in_a_pond_climbs_the_bank_to_get_out() {
    // The other half of getting out, and the half that is physics
    // rather than a decision: the bank of a pond whose water sits
    // below the ground beside it is a step, and the step-up in
    // `walk` used to be gated on being *on the ground* -- which a
    // floating animal is not. It knew exactly where the shore was
    // and could not climb it.
    use primitive_shared::types::BLOCK_WATER;
    let world = meadow(24);
    // A bank a block high everywhere west of x = 0...
    for z in -24..=24 {
        for x in -24..0 {
            world.put(x, 21, z, BLOCK_GRASS);
        }
    }
    // ...and a pond east of it, its surface a block below the top of
    // the bank.
    for z in -24..=24 {
        for x in 0..=24 {
            world.put(x, 19, z, BLOCK_STONE);
            world.put(x, 20, z, BLOCK_WATER);
            world.put(x, 21, z, BLOCK_WATER);
        }
    }
    let mut animals = Animals::seeded(74);
    let id = animals.spawn(Species::Deer, (6.5, 21.0, 0.5)).expect("deer");
    let watcher = player((-8.5, 22.0, 60.0));
    for _ in 0..800 {
        animals.step(&world, &watcher, 0.05, NOON);
        if animals
            .find(id)
            .is_some_and(|d| d.at().1 >= 21.9 && d.at().0 < -0.5)
        {
            break;
        }
    }
    let deer = animals.find(id).expect("it drowned");
    assert!(
        deer.at().1 >= 21.9 && deer.at().0 < -0.5,
        "it never got up the bank: {:?}",
        deer.at()
    );
}

#[test]
fn a_blown_animal_runs_slower_than_a_fresh_one() {
    // The point of the wind, stated as the thing a player feels: a
    // chase that has gone on long enough ends with them closing on
    // the animal instead of trailing it at a fixed distance for as
    // long as the map lasts.
    let ran = |stamina: f32| {
        let world = meadow(40);
        let mut animals = Animals::seeded(75);
        let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
        {
            let deer = animals.animals.iter_mut().find(|a| a.id == id).expect("alive");
            deer.stamina = stamina;
        }
        let from = (-4.0, 21.0, 0.5);
        let start = animals.find(id).expect("alive").at();
        for _ in 0..40 {
            animals.step(&world, &player(from), 0.05, NOON);
        }
        apart(animals.find(id).expect("alive").at(), start)
    };
    let fresh = ran(Species::Deer.stamina_seconds());
    let blown = ran(0.0);
    assert!(fresh > 1.0, "the fresh deer never ran at all: {fresh:.1} blocks");
    assert!(
        blown < fresh * 0.8,
        "blown it covered {blown:.1} blocks in two seconds and fresh {fresh:.1} -- \
         which is not a difference anybody could see"
    );
}

#[test]
fn running_costs_an_animal_its_wind_and_standing_about_gives_it_back() {
    // A meter that only ever goes down is an animal that is blown
    // for the rest of its life after one fright, and a meter that
    // comes back as fast as it goes is no meter at all. See
    // `STAMINA_RECOVERS`.
    let world = meadow(40);
    let mut animals = Animals::seeded(76);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    let full = Species::Deer.stamina_seconds();
    let mut lowest = full;
    for _ in 0..60 {
        animals.step(&world, &player((-3.0, 21.0, 0.5)), 0.05, NOON);
        lowest = lowest.min(animals.find(id).expect("alive").stamina);
    }
    assert!(
        lowest < full - 1.0,
        "it bolted for three seconds and spent {:.1} seconds of wind",
        full - lowest
    );
    // ...and then it is left alone, from far enough away that it has
    // nothing to run from.
    for _ in 0..600 {
        animals.step(&world, &player((0.5, 21.0, 80.0)), 0.05, NOON);
    }
    assert_eq!(
        animals.find(id).expect("alive").stamina,
        full,
        "half a minute in an empty field and it has not got its breath back"
    );
}

#[test]
fn a_chase_makes_an_animal_thirsty_faster_than_a_quiet_afternoon() {
    // Why the two meters are the same mechanism: a herd that has
    // been run across a meadow goes to the water sooner than one
    // nobody bothered, which is what tells a hunter who fluffed the
    // stalk where to wait. See `RUNNING_THIRST`.
    let thirst_after = |chased: bool| {
        let world = meadow(40);
        let mut animals = Animals::seeded(77);
        let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
        {
            let deer = animals.animals.iter_mut().find(|a| a.id == id).expect("alive");
            deer.thirst = 0.0;
        }
        let at = if chased {
            (-3.0, 21.0, 0.5)
        } else {
            (0.5, 21.0, 80.0)
        };
        for _ in 0..40 {
            animals.step(&world, &player(at), 0.05, NOON);
        }
        animals.find(id).expect("alive").thirst
    };
    let quiet = thirst_after(false);
    let chased = thirst_after(true);
    assert!(
        chased > quiet * 1.5,
        "two seconds of standing about cost {quiet:.1} seconds of thirst and two \
         seconds of running cost {chased:.1}"
    );
}

#[test]
fn a_drought_makes_a_quiet_herd_thirsty_as_fast_as_a_chased_one() {
    // The waterhole of a dry summer, as a rate: the same deer standing
    // in the same meadow, with and without a drought over it.
    let thirst_after = |severity: f32| {
        let world = meadow(40);
        world.set_drought(severity);
        let mut animals = Animals::seeded(78);
        let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
        {
            let deer = animals.animals.iter_mut().find(|a| a.id == id).expect("alive");
            deer.thirst = 0.0;
        }
        for _ in 0..40 {
            animals.step(&world, &player((0.5, 21.0, 80.0)), 0.05, NOON);
        }
        animals.find(id).expect("alive").thirst
    };
    let ordinary = thirst_after(0.0);
    let parched = thirst_after(1.0);
    assert!(
        parched > ordinary * 2.5,
        "two quiet seconds cost {ordinary:.2} of thirst in an ordinary summer and {parched:.2} in a drought"
    );
}

#[test]
fn animals_walk_up_a_step_and_not_through_a_wall() {
    let world = meadow(20);
    // A wall two blocks high at x = 4, and a single bench at x = -4.
    for z in -20..=20 {
        world.put(4, 21, z, BLOCK_STONE);
        world.put(4, 22, z, BLOCK_STONE);
        world.put(-4, 21, z, BLOCK_STONE);
    }

    // Driven by fleeing a player standing on the other side, which
    // is the most determined an animal ever gets.
    let mut into_the_wall = Animals::seeded(8);
    let id = into_the_wall.spawn(Species::Deer, (2.5, 21.0, 0.5)).expect("deer");
    for _ in 0..300 {
        into_the_wall.step(&world, &player((0.5, 21.0, 0.5)), 0.05, NOON);
    }
    let at = into_the_wall.find(id).expect("alive").at();
    assert!(at.0 < 4.0, "it walked through a wall to x={}", at.0);

    // **And the half this test's name promised and never checked.**
    //
    // It asserted the wall and nothing else for as long as it has
    // existed, which is exactly how an animal that could not get up
    // a one-block bench shipped: the test that was supposed to
    // notice was only ever looking the other way. See
    // `an_animal_gets_up_a_one_block_step`, which is the same
    // statement made on its own so it cannot be half-forgotten
    // again.
    let mut up_the_bench = Animals::seeded(8);
    let id = up_the_bench
        .spawn(Species::Deer, (-2.5, 21.0, 0.5))
        .expect("deer");
    for _ in 0..300 {
        up_the_bench.step(&world, &player((0.5, 21.0, 0.5)), 0.05, NOON);
        if up_the_bench.find(id).is_some_and(|a| a.at().0 < -4.0) {
            break;
        }
    }
    let at = up_the_bench.find(id).expect("alive").at();
    assert!(
        at.0 < -4.0,
        "it never got over the one-block bench -- stopped at x={:.2}, y={:.2}",
        at.0,
        at.1
    );
}

#[test]
fn an_animal_stands_in_an_open_doorway_and_never_in_a_shut_one() {
    // Nothing here opens a door; a door left open is a hole a wolf
    // follows a player through. See `stand_height`.
    use primitive_shared::types::{door_partner, door_swung, faced, Facing, BLOCK_DOOR};
    let world = meadow(20);
    let lower = faced(BLOCK_DOOR, Facing::North);
    let (top_at, top) = door_partner((0, 21, 0), lower).unwrap();
    for (lower, top, open) in [(lower, top, false), (door_swung(lower), door_swung(top), true)] {
        world.put(0, 21, 0, lower);
        world.put(top_at.0, top_at.1, top_at.2, top);
        for species in [Species::Hare, Species::Wolf] {
            assert_eq!(
                fits(&world, (0.5, 21.0, 0.5), species),
                open,
                "a {species:?} in a doorway whose door is {}",
                if open { "open" } else { "shut" }
            );
        }
    }
}

#[test]
fn an_animal_can_walk_over_a_campfire_the_way_a_player_can() {
    // **The bug this test was written for.** A gravity-collision that
    // stops a fall used to snap the animal's feet to
    // `position.1.floor()` -- correct for a full block, whose top
    // always sits on a whole number, and wrong for anything shorter.
    // Climbing past a campfire (a quarter of a block tall) lifted the
    // animal to a height that cleared it, but the very next tick's
    // fall caught the campfire's *actual* top (a quarter-block up)
    // and floored the position straight through it, embedding the
    // animal in the campfire's own cell. From inside a block, the
    // climb that had just worked cannot run again -- it rises "in
    // place", and "in place" was now the obstruction -- so the
    // animal stood there, shoved to a dead stop, for good. See
    // `resting_height`.
    use primitive_shared::types::BLOCK_CAMPFIRE;
    let world = meadow(20);
    for z in -20..=20 {
        world.put(-4, 21, z, BLOCK_CAMPFIRE);
    }
    let mut animals = Animals::seeded(8);
    let id = animals.spawn(Species::Deer, (-2.5, 21.0, 0.5)).expect("deer");
    for i in 0..300 {
        animals.step(&world, &player((0.5, 21.0, 0.5)), 0.05, NOON);
        if i > 20 && animals.find(id).is_some_and(|a| a.at().0 < -4.0) {
            break;
        }
    }
    let at = animals.find(id).expect("alive").at();
    assert!(
        at.0 < -4.0,
        "it never got past the campfire row -- stopped at x={:.2}, y={:.2}",
        at.0,
        at.1
    );
}

#[test]
fn an_animal_on_the_tread_of_a_step_stands_on_the_tread() {
    // A step's row is a whole cube, and an animal read it as one: a
    // body over the tread was held at the top of the riser, half a
    // block of air under its hooves, and one coming down onto the tread
    // stopped there. The tread and the riser are what it stands on now,
    // as they are for a player (`geometry::step_boxes`).
    use primitive_shared::geometry::STEP_TREAD;
    use primitive_shared::types::{faced, Facing, BLOCK_PLANK_STAIRS};
    let world = meadow(4);
    // North-facing: the low side is -z, the riser at the back, +z.
    world.put(0, 21, 0, faced(BLOCK_PLANK_STAIRS, Facing::North));
    let frame = Frame { width: 0.4, height: 0.8 };
    let over_tread = (0.5, 0.0, (STEP_TREAD * 0.5) as f64);
    let at = |y: f64| (over_tread.0, y, over_tread.2);
    assert!(fits(&world, at(21.5), frame), "a small body on the tread does not fit on it");
    assert!(!fits(&world, at(21.45), frame), "a body sunk into the tread fits");
    let rest = resting_height(&world, at(21.9), 21.4, frame);
    assert!((rest - 21.5).abs() < 1e-6, "a fall onto the tread came to rest at {rest}");
    // ...and over the riser, the riser's top.
    let over_riser = (0.5, 22.3, 0.5 + (STEP_TREAD * 0.5) as f64);
    assert!(!fits(&world, (over_riser.0, 21.5, over_riser.2), frame), "the riser is walked through");
    let rest = resting_height(&world, over_riser, 21.9, frame);
    assert!((rest - 22.0).abs() < 1e-6, "a fall onto the riser came to rest at {rest}");
}

#[test]
fn the_world_fills_up_near_a_player_and_stops() {
    let world = meadow(100);
    let mut animals = Animals::seeded(9);
    let standing = player((0.5, 21.0, 0.5));
    // Ten minutes of standing about. It used to be three, against a
    // spawner that tried every four seconds; `SPAWN_INTERVAL` is
    // twelve now -- which is most of what "rare" means -- so the
    // same number of attempts takes three times as long. The meadow
    // grew with `SPAWN_MAX` for the same reason.
    for _ in 0..12_000 {
        animals.step(&world, &standing, 0.05, NOON);
    }
    assert!(!animals.is_empty(), "a meadow with nothing in it");
    // **A group arrives whole** (`animals::MAX_GROUP`), so the most one
    // player can have is an allowance one short of full and then the
    // biggest group there is.
    assert!(
        animals.len() < MAX_ANIMALS_PER_PLAYER + primitive_shared::animals::MAX_GROUP,
        "{} animals around one player",
        animals.len()
    );
}

#[test]
fn nothing_spawns_where_a_player_could_not_have_expected_it() {
    // Bare stone, no turf: an animal appearing on a rock face or in
    // a cave is an animal that came from nowhere.
    let world = TestWorld::default();
    for z in -80..=80 {
        for x in -80..=80 {
            world.put(x, 20, z, BLOCK_STONE);
        }
    }
    let mut animals = Animals::seeded(10);
    for _ in 0..4000 {
        animals.step(&world, &player((0.5, 21.0, 0.5)), 0.05, NOON);
    }
    assert!(animals.is_empty(), "{} animals spawned on bare rock", animals.len());
}

#[test]
fn a_herd_does_not_move_in_lockstep() {
    // **What "too scripted" looked like.** Every deer walked at
    // exactly its species' speed, turned at exactly the same rate
    // and bent not at all, so four of them crossing a meadow were
    // one animal drawn four times in formation.
    let mut animals = Animals::seeded(51);
    let mut paces = Vec::new();
    for i in 0..6 {
        let id = animals
            .spawn(Species::Deer, (i as f32 * 3.0 + 0.5, 21.0, 0.5))
            .expect("deer");
        let animal = animals.find(id).expect("alive");
        paces.push(animal.pace);
        assert!(
            (0.9..=1.1).contains(&animal.pace),
            "a deer at {:.2} of its species' speed",
            animal.pace
        );
        assert!(animal.drift.abs() <= 0.25, "it wanders in circles");
    }
    // A spread rather than six identical numbers. Not "all
    // different": two of six landing on the same thousandth is a
    // hash doing its job, and a test that forbade it would be a test
    // about the hash rather than about the herd.
    let distinct: std::collections::HashSet<i32> =
        paces.iter().map(|pace| (pace * 1000.0) as i32).collect();
    assert!(
        distinct.len() >= 4,
        "six deer have {} paces between them",
        distinct.len()
    );
}

#[test]
fn an_idle_animal_looks_about_rather_than_freezing() {
    // A statue with a walk cycle is what an animal that stands
    // perfectly still for ten seconds is.
    let world = meadow(30);
    let mut animals = Animals::seeded(52);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    let watcher = player((0.5, 21.0, 40.0));
    let mut headings = std::collections::HashSet::new();
    for _ in 0..600 {
        animals.step(&world, &watcher, 0.05, NOON);
        if let Some(animal) = animals.find(id) {
            headings.insert((animal.wants_yaw * 20.0) as i32);
        }
    }
    assert!(
        headings.len() > 1,
        "it faced one direction for half a minute"
    );
}

#[test]
fn an_animal_against_a_wall_walks_round_it() {
    // **What "the AI is stupid" looked like.** Blocked meant stop
    // and reschedule a thought, and the thought picked a heading at
    // random -- so an animal that met a wall stood with its nose
    // against it, twitching, and had an even chance of choosing the
    // wall again. Now it looks for a way past before it stops.
    let world = meadow(40);
    // A wall across the animal's path, two blocks high so nothing
    // steps over it.
    for z in -6..=6 {
        for y in 21..=22 {
            world.put(4, y, z, BLOCK_STONE);
        }
    }
    let mut animals = Animals::seeded(41);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("spawned");
    animals.face_for_test(id, 0.0); // straight at the wall

    let mut walked = 0.0f32;
    for _ in 0..200 {
        animals.step(&world, &player((0.5, 21.0, 0.5)), 0.05, NOON);
        if let Some(state) = animals.states().first() {
            walked = walked.max((state.z as f32 - 0.5).abs());
        }
    }
    assert!(
        walked > 1.0,
        "it never went round the wall: {walked:.2} blocks along it"
    );
}

#[test]
fn a_blow_at_the_flank_of_a_long_animal_lands() {
    // **The bug the oriented box fixes.** A deer is 1.7 long and
    // 0.85 wide; the sphere this replaced was sized to its height,
    // so a player standing at the animal's tail -- with the whole of
    // it drawn under their crosshair -- swung at a point the server
    // said was out of reach. What connected on screen missed on the
    // wire, which is exactly what "the hitboxes are wrong" is.
    let mut animals = Animals::seeded(31);
    let id = animals
        .spawn(Species::Deer, (0.0, 21.0, 0.0))
        .expect("spawned");
    animals.face_for_test(id, 0.0); // nose along +x

    // A metre and a half down the animal's own length, at chest
    // height: inside the deer, however you look at it.
    let along = (Species::Deer.length() * 0.5, 21.7, 0.0);
    assert!(
        !matches!(animals.strike(id, along, 0.2, 1.0), Struck::Missed),
        "a blow inside the animal missed"
    );

    // ...and the same distance out to the side is *not* inside it,
    // because the box is the silhouette rather than a bubble.
    let mut animals = Animals::seeded(31);
    let id = animals
        .spawn(Species::Deer, (0.0, 21.0, 0.0))
        .expect("spawned");
    animals.face_for_test(id, 0.0);
    let beside = (0.0, 21.7, Species::Deer.length() * 0.5);
    assert!(
        matches!(animals.strike(id, beside, 0.2, 1.0), Struck::Missed),
        "a blow a metre out to the side connected"
    );
}

#[test]
fn animals_arrive_in_groups_rather_than_one_at_a_time() {
    // **The mechanics were in the code and not in the world.** Deer
    // take their lead from the deer beside them and a wolf will not
    // come in alone -- and none of that could ever happen while the
    // spawner put down one animal at a time on a random bearing.
    //
    // Measured as "how many of this species are standing within
    // sight of another of it", which is what the herd rules actually
    // ask, rather than as a count of spawn calls.
    // Long enough for a few groups to arrive and no longer: given
    // an hour they would wander apart, which is what animals do and
    // not what this is asking about.
    //
    // **Four people standing on the same spot**, and that is the
    // rarity cap rather than a contrivance: one player is allowed
    // three animals (`MAX_ANIMALS_PER_PLAYER`), which a single group
    // can fill on its own, and a sample of one group cannot say
    // anything about whether spawns arrive in groups. Four players'
    // worth of allowance buys three or four groups, which can. It
    // used to say `while animals.len() < 4` against a cap of six;
    // under the new cap that loop never ends.
    let world = meadow(120);
    let mut animals = Animals::seeded(21);
    let crowd: Vec<(primitive_shared::protocol::PlayerId, (f32, f32, f32))> =
        (0..4).map(|i| (i as u64, (0.5, 21.0, 0.5))).collect();
    while animals.len() < 8 {
        animals.step(&world, &crowd, 0.05, NOON);
    }
    animals.step(&world, &crowd, 0.05, NOON);

    // By species, not by `EntityKind`: the kind carries the animal's
    // facing and its hurt flash as well, so comparing kinds compares
    // two deer looking in different directions and finds them
    // different.
    let standing: Vec<(Species, (f32, f32, f32))> = animals
        .states()
        .iter()
        .filter_map(|state| match state.kind {
            primitive_shared::protocol::EntityKind::Animal { species, .. } => {
                Some((species, (state.x as f32, state.y as f32, state.z as f32)))
            }
            _ => None,
        })
        .collect();
    let with_company = standing
        .iter()
        .filter(|(species, at)| {
            standing.iter().any(|(other, other_at)| {
                other == species
                    && other_at != at
                    && (other_at.0 - at.0).hypot(other_at.2 - at.2) < 24.0
            })
        })
        .count();
    assert!(
        with_company * 2 >= standing.len(),
        "only {with_company} of {} animals had one of their own kind anywhere near",
        standing.len()
    );
}

#[test]
fn walking_away_forgets_them() {
    let world = meadow(80);
    let mut animals = Animals::seeded(11);
    animals.spawn(Species::Deer, (0.5, 21.0, 0.5));
    animals.spawn(Species::Hare, (2.5, 21.0, 0.5));
    assert_eq!(animals.len(), 2);

    // The player is now half a world away.
    animals.step(
        &world,
        &player((DESPAWN_DISTANCE * 2.0, 21.0, 0.0)),
        0.05,
        NOON,
    );
    assert!(animals.is_empty());
    assert_eq!(animals.stats().2, 2);
}

#[test]
fn an_empty_server_simulates_nothing() {
    let world = meadow(40);
    let mut animals = Animals::seeded(12);
    animals.spawn(Species::Deer, (0.5, 21.0, 0.5));
    animals.step(&world, &[], 0.05, NOON);
    assert!(animals.is_empty(), "a herd wandering an empty world");
}

#[test]
fn the_count_is_bounded_however_many_people_are_playing() {
    let world = meadow(80);
    let mut animals = Animals::seeded(13);
    // Far more players than the hard cap allows animals for.
    let crowd: Vec<(primitive_shared::protocol::PlayerId, (f32, f32, f32))> = (0..200)
        .map(|i| (i as u64, (0.5, 21.0, 0.5)))
        .collect();
    for _ in 0..20_000 {
        animals.step(&world, &crowd, 0.05, NOON);
    }
    assert!(animals.len() <= MAX_ANIMALS, "{} animals", animals.len());
}

#[test]
fn every_animal_has_its_own_id() {
    let mut animals = Animals::seeded(14);
    for _ in 0..50 {
        animals.spawn(Species::Hare, (0.5, 21.0, 0.5));
    }
    let mut ids: Vec<EntityId> = animals.states().iter().map(|s| s.id).collect();
    ids.sort_unstable();
    let before = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), before, "two animals share an id");
}

#[test]
fn what_crosses_the_wire_is_the_middle_of_the_animal() {
    // The client draws a box around this point, so sending the feet
    // would mean every client had to know every species' height to
    // put it in the right place.
    let mut animals = Animals::seeded(15);
    let id = animals.spawn(Species::Deer, (1.0, 21.0, 2.0)).expect("deer");
    let state = animals.states().into_iter().find(|s| s.id == id).expect("state");
    assert_eq!(state.y as f32, 21.0 + Species::Deer.height() * 0.5);
    match state.kind {
        EntityKind::Animal { species, hurt, .. } => {
            assert_eq!(species, Species::Deer);
            assert_eq!(hurt, 0.0, "an untouched animal is flashing red");
        }
        other => panic!("wrong kind: {other:?}"),
    }
}

#[test]
fn a_struck_animal_flashes_and_stops_flashing() {
    let world = meadow(20);
    let mut animals = Animals::seeded(16);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    animals.strike(id, (0.5, 21.6, 0.5), 3.0, 1.0);
    let flashing = |a: &Animals| match a.states()[0].kind {
        EntityKind::Animal { hurt, .. } => hurt,
        _ => unreachable!(),
    };
    assert!(flashing(&animals) > 0.5, "a struck deer did not flash");
    for _ in 0..40 {
        animals.step(&world, &player((0.5, 21.0, 40.0)), 0.05, NOON);
    }
    assert_eq!(flashing(&animals), 0.0, "it is still flashing a second later");
}

// ---- what the world does to an animal ----

#[test]
fn a_deer_driven_onto_the_stakes_is_heard_where_it_happened_and_only_once_a_flinch() {
    use primitive_shared::types::{placed, BLOCK_STAKE};
    let world = meadow(5);
    world.put(0, 21, 0, placed(BLOCK_STAKE, 0.0, (0, 1, 0)));
    let mut animals = Animals::seeded(30);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    let far = player((0.5, 21.0, 60.0));
    let mut heard = Vec::new();
    for _ in 0..4 {
        if let Some(deer) = animals.find_mut_for_test(id) {
            deer.position = (0.5, 21.0, 0.5);
            deer.velocity = (5.0, 0.0, 0.0);
        }
        animals.step(&world, &far, 0.05, NOON);
        heard.extend(animals.take_staked());
    }
    // Once: the flinch (`hurt_for`) keeps a body among the points from
    // being cut, and so heard, every tick.
    assert_eq!(heard.len(), 1, "a deer run onto the stakes was heard {} times", heard.len());
    let (x, _, z) = heard[0];
    assert!((x - 0.5).abs() < 1.0 && (z - 0.5).abs() < 1.0, "heard at {:?}, not at the stakes", heard[0]);
    assert!(animals.take_staked().is_empty(), "the list was read and not drained");
}

#[test]
fn standing_in_a_campfire_burns_an_animal_the_way_it_burns_a_player() {
    // Measured against `survival::BURNING_PER_SECOND` rather than a
    // number written down here a second time, so the two can never
    // quietly disagree.
    use primitive_shared::types::BLOCK_CAMPFIRE_LIT;
    let world = meadow(5);
    world.put(0, 21, 0, BLOCK_CAMPFIRE_LIT);
    let mut animals = Animals::seeded(30);
    let id = animals.spawn(Species::Deer, (0.5, 21.25, 0.5)).expect("deer");
    let before = animals.find(id).expect("alive").health;
    let far = player((0.5, 21.0, 60.0));
    const TICK: f32 = 0.05;
    const TICKS: u32 = 20;
    for _ in 0..TICKS {
        animals.step(&world, &far, TICK, NOON);
    }
    let after = animals.find(id).expect("a second in a campfire should not kill a deer").health;
    let expected = crate::logic::survival::BURNING_PER_SECOND * (TICKS as f32 * TICK);
    let taken = before - after;
    assert!(
        taken > expected * 0.5,
        "a second standing in a lit campfire cost {taken:.2} health, expected about {expected:.2}"
    );
}

#[test]
fn an_animal_standing_on_a_burning_pit_kiln_burns_the_way_a_player_does() {
    // A burning pit fills its cell, so a deer on it has its feet in the
    // air cell over the fire -- which is exactly where a player on one
    // was never burned either. See `survival::touches_fire`.
    use primitive_shared::types::BLOCK_PIT_KILN_LIT;
    let world = meadow(5);
    world.put(0, 20, 0, BLOCK_PIT_KILN_LIT);
    let mut animals = Animals::seeded(30);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    let before = animals.find(id).expect("alive").health;
    let far = player((0.5, 21.0, 60.0));
    const TICK: f32 = 0.05;
    const TICKS: u32 = 20;
    for _ in 0..TICKS {
        animals.step(&world, &far, TICK, NOON);
    }
    let after = animals.find(id).expect("a second on a burning pit should not kill a deer").health;
    let expected = crate::logic::survival::BURNING_PER_SECOND * (TICKS as f32 * TICK);
    let taken = before - after;
    assert!(
        taken > expected * 0.5,
        "a second standing on a burning pit kiln cost {taken:.2} health, expected about {expected:.2}"
    );
}

#[test]
fn falling_a_long_way_hurts_an_animal_and_a_short_hop_does_not() {
    let world = meadow(5);
    for y in 30..35 {
        for x in -5..=5 {
            for z in -5..=5 {
                world.put(x, y, z, BLOCK_AIR);
            }
        }
    }
    let mut animals = Animals::seeded(31);
    let far = player((0.5, 21.0, 60.0));

    // A ten-block drop: comfortably past `SAFE_FALL_BLOCKS` and
    // short of what would kill a deer outright, so the same test
    // can check both that it lost health and that it is still there
    // to have lost it.
    let hurt = animals.spawn(Species::Deer, (0.5, 31.0, 0.5)).expect("deer");
    // A two-block step down: under `SAFE_FALL_BLOCKS`, and should
    // cost nothing at all -- an animal that flinched at every ledge
    // a player walks off without noticing would be unplayable
    // scenery.
    let safe = animals.spawn(Species::Deer, (5.5, 23.0, 4.5)).expect("deer");

    for _ in 0..200 {
        animals.step(&world, &far, 0.05, NOON);
    }

    let after = animals.find(hurt).expect("a ten-block fall should not have killed it");
    assert!(after.health < Species::Deer.health(), "a ten-block fall cost no health");
    assert!(
        (after.at().1 - 21.0).abs() < 0.5,
        "did not land on the floor: y={:.2}",
        after.at().1
    );

    let untouched = animals.find(safe).expect("alive");
    assert_eq!(
        untouched.health,
        Species::Deer.health(),
        "a two-block step down cost health"
    );
}

#[test]
fn an_animal_sealed_under_a_ceiling_of_water_eventually_drowns() {
    // **None of these species swim** (see `walk`'s `BUOYANCY`), so
    // an animal that ends up under water almost always has
    // somewhere to float up to -- except when it genuinely does
    // not: a chamber flooded right up to its own roof has no
    // surface anywhere inside it.
    use primitive_shared::types::BLOCK_WATER;
    let world = TestWorld::default();
    for x in -2..=2 {
        for z in -2..=2 {
            world.put(x, 19, z, BLOCK_STONE);
            for y in 20..25 {
                world.put(x, y, z, BLOCK_WATER);
            }
            world.put(x, 25, z, BLOCK_STONE);
        }
    }
    let mut animals = Animals::seeded(32);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    let before = animals.find(id).expect("alive").health;
    let far = player((0.5, 19.0, 60.0));
    // A minute of game time: `BREATH_SECONDS` to use up its held
    // breath and then some to actually take the damage.
    for _ in 0..(60 * 20) {
        animals.step(&world, &far, 0.05, NOON);
        if animals.find(id).is_none() {
            break; // drowned outright, which also proves the point
        }
    }
    match animals.find(id) {
        None => {} // it did not survive being sealed in
        Some(a) => assert!(
            a.health < before,
            "an animal sealed in a flooded chamber for a minute of game time took \
             no suffocation damage"
        ),
    }
}

// ---- an individual bend, not a shared one ----

#[test]
fn a_wandering_animals_drift_changes_from_one_thought_to_the_next() {
    // **The bug this test was written for.** `Animal::drift`'s own
    // doc comment has said "re-rolled at every thought" since the
    // field was added; the code set it once, from a hash of the
    // id, at `spawn`, and never touched it again. An animal whose
    // bend never changes is not picking its way -- it is walking a
    // slow, permanent circle, the same one every time it wanders --
    // and that is most of what "the whole herd turns together"
    // turned out to be: not one shared random source, but several
    // animals each individually stuck with a single, lifelong bend
    // that happened to point the same general way because they all
    // spawned facing roughly the same direction.
    let world = meadow(20);
    let mut animals = Animals::seeded(33);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    let far = player((0.5, 21.0, 60.0));
    let mut seen = std::collections::HashSet::new();
    for _ in 0..400 {
        animals.step(&world, &far, 0.05, NOON);
        let drift = animals.find(id).expect("alive").drift;
        seen.insert((drift * 1000.0) as i32);
    }
    assert!(
        seen.len() >= 3,
        "this animal's drift took only {} distinct value(s) over twenty seconds of \
         wandering -- it is not being re-rolled",
        seen.len()
    );
}

// ---- what a tick of `survey` costs ----

#[test]
fn a_crowded_flock_only_pays_the_full_neighbour_scan_when_it_actually_thinks() {
    // **The measurement.** `survey` used to work out the herd
    // centre, the nearest quarry and the nearest threat for *every*
    // animal on *every* tick, even though `think` only ever reads
    // them on the one tick in about twenty its own thought is due.
    // A hundred animals close enough together that every one of
    // them has same-species neighbours (so the old code never
    // short-circuited on "nobody nearby") ticked for two seconds --
    // forty ticks at the server's own 0.05s -- would have done the
    // full scan `ANIMALS * TICKS = 4,000` times under the old code.
    //
    // The ceiling here is comfortably above what the fix actually
    // does (about a hundred -- each animal's staggered thought comes
    // due roughly once in these two seconds) and comfortably below
    // what the old code did, so a regression back to "always full"
    // fails it while ordinary variance in when each animal's thought
    // lands does not.
    //
    // The player has to be far enough that nobody is provoked into
    // fleeing: a bolt short-circuits `think` through the panic check
    // *before* the once-a-second gate (see `survey`'s doc comment on
    // `alarm`), which would make this measure how rarely a startled
    // herd thinks rather than how rarely a calm one does.
    let world = meadow(20);
    let mut animals = Animals::seeded(50);
    const ANIMALS: usize = 100;
    for i in 0..ANIMALS {
        // A tight cluster: every deer starts within `HERD_RADIUS` of
        // every other, so `centre` is never `None` for lack of a
        // neighbour -- only ever because the full scan that would
        // have found one was skipped.
        let x = (i % 10) as f32 * 0.6;
        let z = (i / 10) as f32 * 0.6;
        animals.spawn(Species::Deer, (x, 21.0, z));
    }
    let players = player((50.0, 21.0, 50.0));
    const TICK: f32 = 0.05;
    const TICKS: u32 = 40;
    for _ in 0..TICKS {
        animals.step(&world, &players, TICK, NOON);
    }
    let scans = animals.full_neighbour_scans;
    assert!(
        scans > 0,
        "no animal ever got a full neighbour scan -- `centre` can never be read"
    );
    assert!(
        scans < (ANIMALS as u64 * TICKS as u64) / 3,
        "{scans} full scans over {TICKS} ticks of {ANIMALS} animals -- survey is no \
         longer skipping animals that are not about to think (the old code did \
         {} of them)",
        ANIMALS as u64 * TICKS as u64
    );
}

#[test]
fn turning_toward_an_ever_advancing_target_never_loses_its_bearings() {
    // **The bug this test guards against.** `turn_towards` used to
    // return `from + delta`, unwrapped -- so an animal that kept
    // turning the same way, tick after tick, carried its heading
    // further from a single lap every time it did. Combined with
    // `drift` never being re-rolled (see
    // `a_wandering_animals_drift_changes_from_one_thought_to_the_next`),
    // an animal that wandered long enough drove its own heading
    // past the point an f32 can add one tick's turn to it and have
    // the result mean anything -- which reads as an animal spinning
    // in place at a speed nothing asked for.
    //
    // Simulated directly against `turn_towards` rather than through
    // a simulated animal, because the failure is a property of the
    // function's own arithmetic and does not need a world, a
    // species or a clock to show up.
    let mut yaw = 0.0f32;
    let mut target = 0.0f32; // an ever-advancing target, as an unwrapped `wants_yaw` was
    for _ in 0..500_000 {
        target += 0.1; // roughly a full-speed drift's contribution per tick
        yaw = turn_towards(yaw, target, 0.2);
        assert!(
            (0.0..std::f32::consts::TAU).contains(&yaw),
            "yaw escaped a single lap after a long chase: {yaw}"
        );
    }
}

// ---- what a full field of animals costs ----
//
// Run with:
// cargo test -p primitive_server --release --lib -- --ignored --nocapture herd_of_a_hundred_and_twenty
// ---- measurements ----

/// How far off every animal notices a person, by gait, facing them and
/// with its back to them, on open ground by day in still air. "maybe" is
/// where it lifts its head; "sure" is where it goes.
///
/// ```text
/// cargo test -p primitive_server --lib detection_distance_per_species -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a measurement, not an assertion -- see logic::animals's module doc"]
fn detection_distance_per_species_and_gait() {
    let gaits = [("still", 0.0), ("creeping", 1.5), ("walking", 4.3), ("running", NOMINAL_SPRINT_SPEED_FOR_TESTS)];
    println!("{:<10} {:>28} {:>28}", "", "facing (maybe/sure)", "back turned (maybe/sure)");
    for &species in Species::ALL.iter().filter(|s| !s.swims()) {
        let mut line = format!("{:<10}", species.name());
        for behind in [false, true] {
            let cells: Vec<String> = gaits
                .iter()
                .map(|&(_, speed)| {
                    format!("{:.0}/{:.0}", noticed_at(species, speed, behind, false), noticed_at(species, speed, behind, true))
                })
                .collect();
            line.push_str(&format!(" {:>28}", cells.join(" ")));
        }
        println!("{line}");
    }
    println!("(columns: {})", gaits.iter().map(|g| g.0).collect::<Vec<_>>().join(", "));
}

/// How often a deer chased by a walking player gets clear of an obstacle
/// in its way, across seeds: a wall, a pocket, a pond.
///
/// ```text
/// cargo test -p primitive_server --lib fleeing_round_an_obstacle_course -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a measurement, not an assertion -- see logic::animals's module doc"]
fn fleeing_round_an_obstacle_course() {
    type Course = (&'static str, fn(&TestWorld));
    let courses: [Course; 3] = [
        ("wall", |w| {
            for z in -10..=10 {
                for y in 21..=23 {
                    w.put(12, y, z, BLOCK_STONE);
                }
            }
        }),
        // Closed at one end, open at the other: the way out is along the
        // wall, and only one way along it.
        ("pocket", |w| {
            for z in -12..=6 {
                for y in 21..=23 {
                    w.put(12, y, z, BLOCK_STONE);
                }
            }
            for x in 6..=12 {
                for y in 21..=23 {
                    w.put(x, y, -12, BLOCK_STONE);
                }
            }
        }),
        ("pond", |w| {
            for z in -10..=10 {
                for x in 12..=18 {
                    w.put(x, 20, z, primitive_shared::types::BLOCK_WATER);
                }
            }
        }),
    ];
    for ((name, build), plain) in courses.iter().flat_map(|course| [(course, true), (course, false)]) {
        PLAIN_SWERVE.with(|flag| flag.set(plain));
        let (mut clear, mut stuck_ticks) = (0, 0);
        const SEEDS: u64 = 20;
        for seed in 0..SEEDS {
            let world = meadow(50);
            build(&world);
            let mut animals = Animals::seeded(seed);
            let id = animals.spawn(Species::Deer, (9.5, 21.0, (seed % 7) as f32 - 3.0)).expect("deer");
            for _ in 0..300 {
                let at = animals.find(id).expect("alive").at();
                animals.step(&world, &player((at.0 - 5.0, 21.0, at.2)), 0.05, NOON);
                let deer = animals.find(id).expect("alive");
                if deer.mind == Mind::Flee && deer.velocity.0.hypot(deer.velocity.2) < 0.5 {
                    stuck_ticks += 1;
                }
            }
            let at = animals.find(id).expect("alive").at();
            if apart(at, (9.5, 21.0, 0.0)) > 12.0 {
                clear += 1;
            }
        }
        println!(
            "{name} ({}): {clear}/{SEEDS} got more than twelve blocks clear; {:.1} ticks a run stood still while fleeing",
            if plain { "nearest open swerve, before" } else { "escape_heading" },
            stuck_ticks as f32 / SEEDS as f32
        );
    }
    PLAIN_SWERVE.with(|flag| flag.set(false));
}

fn herd_benchmark(label: &str, player_at: (f32, f32, f32)) {
    use std::time::Instant;
    let world = meadow(60);
    let mut animals = Animals::seeded(99);
    let mut n = 0;
    'fill: for x in -6..6 {
        for z in -6..6 {
            for s in Species::ALL {
                animals.spawn(*s, (x as f32 * 4.0 + 0.5, 21.0, z as f32 * 4.0 + 0.5));
                n += 1;
                if n >= MAX_ANIMALS {
                    break 'fill;
                }
            }
        }
    }
    let players = player(player_at);
    const ROUNDS: usize = 5;
    const TICKS: usize = 400;
    let mut best = f64::MAX;
    for _ in 0..ROUNDS {
        let started = Instant::now();
        for _ in 0..TICKS {
            std::hint::black_box(animals.step(&world, &players, 0.05, NOON));
        }
        best = best.min(started.elapsed().as_secs_f64() * 1000.0 / TICKS as f64);
    }
    println!(
        "step ({label}): {best:.4} ms/tick over {} animals ({:.2} us/animal/tick)",
        animals.len(),
        best * 1000.0 / animals.len() as f64
    );
}

/// **A deer a long way out walks as smoothly as one at home.** Its feet
/// were an `f32`: ten million blocks out an animal moved a whole block or
/// nothing, so a walking deer stood still and teleported, and a million
/// out it shivered in sixteenths. Run from a player in a meadow, every
/// tick's stride has to be a stride -- no longer than it can run in a
/// tick, and not stuck to a grid -- and the feet have to stay on the grass.
#[test]
fn an_animal_far_from_zero_runs_as_smoothly_as_at_home() {
    for (ox, oz) in [(0, 0), (1_000_000, 1_000_000), (-10_000_000, 10_000_000)] {
        let world = TestWorld::default();
        for z in -40..=40 {
            for x in -40..=40 {
                world.put(ox + x, 20, oz + z, BLOCK_GRASS);
                for y in 21..30 {
                    world.put(ox + x, y, oz + z, BLOCK_AIR);
                }
            }
        }
        let mut animals = Animals::seeded(3);
        let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
        animals.find_mut_for_test(id).expect("deer").position = (f64::from(ox) + 0.5, 21.0, f64::from(oz) + 0.5);
        let chaser = player(((ox - 4) as f32, 21.0, oz as f32));
        let most = f64::from(Species::Deer.run_speed() * 0.05) * 1.25 + 1e-6;
        let mut last = animals.find(id).expect("deer").position;
        let (mut travelled, mut off_grid) = (0.0, 0);
        for tick in 0..200 {
            animals.step(&world, &chaser, 0.05, NOON);
            let Some(deer) = animals.find(id) else { break };
            let now = deer.position;
            let stride = (now.0 - last.0).hypot(now.2 - last.2);
            assert!(stride <= most, "({ox}, {oz}), tick {tick}: a stride of {stride} from {last:?} to {now:?}");
            assert!((now.1 - 21.0).abs() < 0.6, "({ox}, {oz}), tick {tick}: the feet left the grass: {now:?}");
            if stride > 1e-4 && ((stride * 16.0).fract() - 0.5).abs() < 0.45 {
                off_grid += 1;
            }
            travelled += stride;
            last = now;
        }
        assert!(travelled > 5.0, "({ox}, {oz}): the deer never ran ({travelled} blocks)");
        assert!(off_grid > 20, "({ox}, {oz}): the strides were on a grid ({off_grid} off it)");
    }
}

// ---- the young, and the death fall ----

/// Somebody far enough off not to frighten anything and near enough that
/// nothing is forgotten (`DESPAWN_DISTANCE`): with nobody at all, every
/// animal is out of everybody's range and goes on the first tick.
fn far() -> Vec<(primitive_shared::protocol::PlayerId, (f32, f32, f32))> {
    player((0.5, 21.0, 60.0))
}

/// A doe standing in the meadow, settled onto the grass, and the fawn
/// she has just had. The calendar is started so the young can grow.
fn a_doe_and_her_fawn(world: &TestWorld, seed: u64) -> (Animals, EntityId, EntityId) {
    let mut animals = Animals::seeded(seed);
    let doe = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("a doe");
    for _ in 0..10 {
        animals.step(world, &far(), 0.05, NOON);
    }
    animals.calendar(40.0);
    let fawn = animals.bear_young(doe).expect("a fawn");
    (animals, doe, fawn)
}

#[test]
fn a_fawn_grows_into_a_deer_over_the_days_and_not_before() {
    let world = meadow(30);
    let (mut animals, doe, fawn) = a_doe_and_her_fawn(&world, 11);
    assert_eq!(animals.growth(fawn), Some(0.0), "the fawn was born grown");
    assert_eq!(animals.mother_of(fawn), Some(doe), "the fawn does not know its mother");
    let newborn = animals.health(fawn).expect("alive");
    assert!(newborn < Species::Deer.health() * 0.5, "a newborn was as hard to kill as a deer");
    // ...and no second one while she has this one.
    assert_eq!(animals.bear_young(doe), None, "a doe with a fawn had another");

    // A day on: growing, and still young.
    animals.calendar(41.0);
    animals.step(&world, &far(), 0.05, NOON);
    let growth = animals.growth(fawn).expect("alive");
    assert!(growth > 0.2 && growth < 0.3, "a day grew it by {growth}");
    assert!(animals.health(fawn).expect("alive") > newborn, "it grew and got no stronger");

    // Past `GROWN_DAYS`: a deer, on its own, and sent as one.
    animals.calendar(40.0 + youth::GROWN_DAYS + 0.5);
    animals.step(&world, &far(), 0.05, NOON);
    assert_eq!(animals.growth(fawn), Some(youth::GROWN), "the fawn never grew up");
    assert_eq!(animals.mother_of(fawn), None, "a grown deer still has a mother");
    let sent = animals.states().into_iter().find(|s| s.id == fawn).expect("sent");
    assert!(matches!(sent.kind, EntityKind::Animal { growth: u8::MAX, .. }), "a grown deer was sent young");
}

#[test]
fn a_clock_turned_back_grows_nobody_younger() {
    let world = meadow(30);
    let (mut animals, _, fawn) = a_doe_and_her_fawn(&world, 12);
    animals.calendar(42.0);
    animals.step(&world, &far(), 0.05, NOON);
    let grown = animals.growth(fawn).expect("alive");
    animals.calendar(10.0);
    animals.step(&world, &far(), 0.05, NOON);
    assert_eq!(animals.growth(fawn), Some(grown));
}

#[test]
fn a_doe_does_not_leave_her_fawn_behind_when_she_runs() {
    // **The property the young exist for**: a mother that bolts at full
    // speed leaves a fawn at a walk behind her, and the whole cost of the
    // fawn -- the doe is the slow deer -- is gone. See `keep_family`.
    let world = meadow(80);
    let (mut animals, doe, fawn) = a_doe_and_her_fawn(&world, 13);
    let hunter = player((-3.5, 21.0, 0.5));
    let start = animals.find(doe).expect("the doe").at();
    let mut widest = 0.0f32;
    for tick in 0..240 {
        animals.step(&world, &hunter, 0.05, NOON);
        let (Some(d), Some(f)) = (animals.find(doe), animals.find(fawn)) else {
            panic!("one of them is gone");
        };
        // After the first second, when both have got going: the fawn is
        // born a body's width off her flank and takes a moment to fall in.
        if tick > 20 {
            widest = widest.max((d.at().0 - f.at().0).hypot(d.at().2 - f.at().2));
        }
    }
    let at = animals.find(doe).expect("the doe").at();
    let ran = (at.0 - start.0).hypot(at.2 - start.2);
    assert!(ran > 6.0, "the doe never ran ({ran:.1} blocks)");
    assert!(
        widest < youth::MOTHER_LEASH + 1.0,
        "the doe left her fawn {widest:.1} blocks behind while she ran"
    );
}

#[test]
fn a_doe_alone_outruns_a_doe_with_a_fawn() {
    // The other half of the property: the fawn costs her something, or
    // the test above would pass with a fawn as fast as its mother.
    let world = meadow(80);
    let hunter = player((-3.5, 21.0, 0.5));
    let run = |with_fawn: bool| {
        let (mut animals, doe, fawn) = a_doe_and_her_fawn(&world, 14);
        if !with_fawn {
            animals.forget(fawn);
        }
        for _ in 0..80 {
            animals.step(&world, &hunter, 0.05, NOON);
        }
        let at = animals.find(doe).expect("the doe").at();
        (at.0 - 0.5).hypot(at.2 - 0.5)
    };
    let (alone, mothering) = (run(false), run(true));
    assert!(alone > mothering + 2.0, "alone {alone:.1}, with a fawn {mothering:.1}: the fawn cost nothing");
}

#[test]
fn a_young_animal_collides_and_is_struck_as_a_smaller_box() {
    let world = meadow(10);
    let (animals, doe, fawn) = a_doe_and_her_fawn(&world, 15);
    let (d, f) = (animals.find(doe).expect("doe"), animals.find(fawn).expect("fawn"));
    assert!(f.frame().height < d.frame().height * 0.6 && f.frame().width < d.frame().width * 0.6);
    assert!(f.hit_box().1 < d.hit_box().1 * 0.6, "the fawn is struck as a deer");
    // Under a ledge a deer cannot stand beneath: one block of air.
    let low = meadow(4);
    low.put(0, 22, 0, BLOCK_STONE);
    assert!(!fits(&low, (0.5, 21.0, 0.5), d.frame()), "a deer fitted under one block");
    assert!(fits(&low, (0.5, 21.0, 0.5), f.frame()), "a fawn did not fit where it would");
    // ...and a swing from the same place, relative to each, lands on the
    // deer and falls short of the fawn.
    let from = |a: &Animal| (a.at().0 + d.species.length() * 0.5 + 0.2, a.at().1 + 0.5, a.at().2);
    assert!(f.distance_to_box(from(f)) > d.distance_to_box(from(d)) + 0.05, "the fawn is hit a deer's length off");
}

#[test]
fn a_killed_deer_falls_for_a_moment_and_leaves_one_body_where_it_came_to_rest() {
    let world = meadow(20);
    let mut animals = Animals::seeded(16);
    let deer = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("a deer");
    for _ in 0..10 {
        animals.step(&world, &far(), 0.05, NOON);
    }
    // Moving when it dies, so where it fell is not where it was struck.
    let struck_at = animals.find(deer).expect("alive").at();
    animals.find_mut_for_test(deer).expect("alive").velocity = (5.0, 0.0, 0.0);
    let killed = animals.hurt(deer, f32::MAX).expect("a death");
    assert_eq!(killed.at, struck_at);
    // Not a carcass yet: a body, going down, drawn as one.
    assert!(animals.take_fallen().is_empty(), "the carcass came before the fall");
    let body = animals.states().into_iter().find(|s| s.id == deer).expect("the body is still sent");
    assert!(matches!(body.kind, EntityKind::Animal { attitude: primitive_shared::protocol::Attitude::Dying, .. }));
    assert_eq!(animals.health(deer), None, "the dead can still be hurt");
    assert!(matches!(animals.strike(deer, struck_at, 5.0, 3.0), Struck::Missed), "a falling body was struck");

    let mut fallen = Vec::new();
    let mut last = None;
    let mut elapsed = 0.0;
    while elapsed < FALL_SECONDS * 2.0 {
        if let Some(body) = animals.states().into_iter().find(|s| s.id == deer) {
            last = Some(body);
        }
        animals.step(&world, &far(), 0.05, NOON);
        elapsed += 0.05;
        let now = animals.take_fallen();
        if !now.is_empty() {
            assert!(elapsed >= FALL_SECONDS - 0.051, "the body landed after {elapsed:.2}s");
        }
        fallen.extend(now);
    }
    assert_eq!(fallen.len(), 1, "the one deer left {} bodies", fallen.len());
    let rest = fallen[0];
    let last = last.expect("it was drawn falling");
    assert!(rest.at.0 > struck_at.0 + 0.3, "it did not go on sliding as it fell: {:?}", rest.at);
    assert!((f64::from(rest.at.0) - last.x).abs() < 0.2 && (f64::from(rest.at.2) - last.z).abs() < 0.2,
        "the carcass is laid at {:?} and the body was last drawn at ({:.2}, {:.2})", rest.at, last.x, last.z);
    assert!(animals.states().iter().all(|s| s.id != deer), "the body stayed after its carcass");
    assert!(animals.take_deaths().contains(&deer), "nobody was told it went");
}

#[test]
fn a_young_death_is_told_young_so_it_leaves_a_small_heap() {
    let world = meadow(20);
    let (mut animals, _, fawn) = a_doe_and_her_fawn(&world, 17);
    animals.hurt(fawn, f32::MAX).expect("a death");
    let mut fallen = Vec::new();
    for _ in 0..40 {
        animals.step(&world, &far(), 0.05, NOON);
        fallen.extend(animals.take_fallen());
    }
    assert_eq!(fallen.len(), 1);
    assert!(!youth::leaves_carcass(fallen[0].growth), "a newborn's death was told grown");
}

#[test]
fn a_sow_with_a_piglet_does_not_break_off_and_comes_for_whoever_hits_it() {
    let world = meadow(30);
    let mut animals = Animals::seeded(18);
    let sow = animals.spawn(Species::Boar, (0.5, 21.0, 0.5)).expect("a sow");
    for _ in 0..10 {
        animals.step(&world, &far(), 0.05, NOON);
    }
    animals.calendar(40.0);
    let piglet = animals.bear_young(sow).expect("a piglet");
    // A piglet does not fight: it is prey until it is grown.
    assert!(!animals.find(piglet).expect("piglet").fights() && animals.find(sow).expect("sow").fights());
    let from = animals.find(piglet).expect("piglet").at();
    animals.strike(piglet, (from.0 - 1.0, from.1 + 0.4, from.2), 3.0, 0.5);
    assert!(animals.find(sow).expect("sow").angry_for > 0.0, "the sow did not mind her piglet being hit");
    // ...and beaten nearly to nothing, she stands.
    animals.find_mut_for_test(sow).expect("sow").health = Species::Boar.health() * BREAKS_OFF_BELOW * 0.5;
    let at = animals.find(sow).expect("sow").at();
    animals.strike(sow, (at.0 - 1.0, at.1 + 0.4, at.2), 3.0, 0.1);
    assert_ne!(animals.find(sow).expect("sow").mind, Mind::Flee, "a sow with a piglet broke off");
}

// The rest of the herd's tests, a file each beside the module they mostly
// test. They are children of this module rather than of those, so that
// every meadow and helper above is theirs without a path, and so that
// `animals::tests::` still names every one of them.
#[path = "animals/tests/hunter.rs"]
mod hunter;
#[path = "animals/tests/birds.rs"]
mod birds;
#[path = "animals/tests/fish.rs"]
mod fish;
#[path = "animals/tests/senses.rs"]
mod senses;
#[path = "animals/tests/turning.rs"]
mod turning;
// The measurements above read the senses the way their own tests do.
use senses::{noticed_at, NOMINAL_SPRINT_SPEED_FOR_TESTS};
