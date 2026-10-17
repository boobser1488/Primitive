use super::*;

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
fn swing(from: f32, to: f32) -> f32 {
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
    for _ in 0..20 {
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

// ---- the bird and its nest ----
//
// The one animal here that lives *somewhere*. See the table at
// `HOME_RANGE` for the states and `NEST_SCAN_INTERVAL` for what the
// one new world search costs.

/// A meadow with sky over it rather than a lid.
///
/// `meadow` fills air only to y = 29, which is *below* the top of the
/// window `nest_near` looks through (`NEST_LIFT` blocks above a
/// bird's feet) -- and an unloaded cell stops that scan, rightly: an
/// animal must not plan a route through terrain that has not arrived.
/// A test on `meadow` would therefore find no nests and prove
/// nothing.
fn wood(span: i32) -> TestWorld {
    let world = TestWorld::default();
    for z in -span..=span {
        for x in -span..=span {
            world.put(x, 20, z, BLOCK_GRASS);
            for y in 21..40 {
                world.put(x, y, z, BLOCK_AIR);
            }
        }
    }
    world
}

/// Plants one tree: a trunk to `crown`, a three-by-three of leaves on
/// top of it, and a nest above the middle of that if there is one --
/// which is exactly the shape `worldgen::place_nests` leaves behind.
fn tree(
    world: &TestWorld,
    at: (i32, i32),
    crown: i32,
    nest: Option<primitive_shared::types::BlockId>,
) {
    use primitive_shared::types::{BLOCK_LEAVES, BLOCK_LOG};
    for y in 21..crown {
        world.put(at.0, y, at.1, BLOCK_LOG);
    }
    for dz in -1..=1 {
        for dx in -1..=1 {
            world.put(at.0 + dx, crown, at.1 + dz, BLOCK_LEAVES);
        }
    }
    if let Some(nest) = nest {
        world.put(at.0, crown + 1, at.1, nest);
    }
}

#[test]
fn a_bird_takes_a_nest_when_it_can_find_one_and_a_bare_crown_when_it_cannot() {
    // **"Creates or uses nests", answered with the half this file is
    // allowed to give.** An animal here never writes a block (the
    // module doc's oldest rule), so a bird does not build: it takes
    // the nest `worldgen` put in a canopy, and settles for a crown
    // when there is no nest to be had. From the outside those are the
    // same behaviour -- a bird that lives in a particular tree.
    use primitive_shared::types::BLOCK_NEST_EGGS;

    // The search is put on the spot rather than waited for, because
    // what is being checked is *which* tree it picks: a bird left to
    // its own timer would have wandered somewhere else first and the
    // answer would be about the wander. See `NEST_SCAN_INTERVAL` for
    // the timer, and the tests below for the behaviour.
    let bare = wood(40);
    tree(&bare, (10, 0), 26, None);
    let mut animals = Animals::seeded(101);
    let id = animals.spawn(Species::Fowl, (0.5, 21.0, 0.5)).expect("a bird");
    let bird = animals.find(id).expect("alive");
    assert_eq!(
        nest_near(&bare, bird),
        Some((10.5, 0.5)),
        "it walked past the only tree in the meadow"
    );

    // ...and a real nest beats a bare crown at any distance inside
    // the range, which is the ordering the mechanic lives on: a bird
    // crosses the whole search radius for a nest rather than
    // settling for the tree it is already standing under.
    let nested = wood(40);
    tree(&nested, (10, 0), 26, None);
    tree(&nested, (0, -15), 26, Some(BLOCK_NEST_EGGS));
    let bird = animals.find(id).expect("alive");
    assert_eq!(
        nest_near(&nested, bird),
        Some((0.5, -14.5)),
        "it took the nearer crown over a nest it could see"
    );

    // An empty meadow has nowhere to nest, and the honest answer is
    // to say so rather than to invent a home on the turf: a bird
    // nesting in the open is a bird a player trips over.
    let empty = wood(40);
    let bird = animals.find(id).expect("alive");
    assert_eq!(nest_near(&empty, bird), None, "it nested in a field");
}

#[test]
fn a_bird_carried_off_by_a_fright_flies_back_to_its_nest_and_lands() {
    // **The state the player asked for by name.** A bird that has
    // been flushed is somewhere it did not choose; once nothing is in
    // sight the first thing it does is go home, at a cruise
    // (`Mind::Homing`), and *land* -- which is not a state of its own,
    // just the altitude spring with nothing keeping it up.
    //
    // Where the home came from is the test above; this one starts
    // from a bird that has one and thirty blocks to cover.
    let world = wood(80);
    let mut animals = Animals::seeded(102);
    let id = animals.spawn(Species::Fowl, (30.5, 21.0, 0.5)).expect("a bird");
    {
        let bird = animals.animals.iter_mut().find(|a| a.id == id).expect("alive");
        bird.home = Some((0.5, 0.5));
        bird.next_thought = 0.0;
    }
    // Far enough off to be nothing to a bird (awareness is eleven)
    // and near enough that it is not despawned.
    let watcher = player((0.5, 21.0, 70.0));
    let nest = (0.5, 21.0, 0.5);
    let mut flew = false;
    let mut highest = 21.0f32;
    let mut settled = false;
    for _ in 0..600 {
        animals.step(&world, &watcher, 0.05, NOON);
        let bird = animals.find(id).expect("alive");
        flew |= bird.mind == Mind::Homing;
        highest = highest.max(bird.at().1);
        settled |= apart(bird.at(), nest) <= HOME_RANGE && bird.at().1 < 21.6;
    }
    assert!(flew, "it walked home rather than flying");
    assert!(
        highest > 23.0,
        "it crossed the meadow at {highest:.1} -- that is a bird on foot"
    );
    assert!(
        settled,
        "it never got home and on the ground: it is at {:?}",
        animals.find(id).expect("alive").at()
    );
}

#[test]
fn a_settled_bird_moves_between_perches_instead_of_standing_at_one() {
    // **"Flies between points, not in a straight line to one."** A
    // bird that only ever flew when it was frightened and only ever
    // flew home would make two journeys in its life. The hop is the
    // third and it is the one a player watching a tree actually sees.
    // See `HOP_CHANCE`.
    let world = wood(60);
    let mut animals = Animals::seeded(103);
    let id = animals.spawn(Species::Fowl, (0.5, 21.0, 0.5)).expect("a bird");
    {
        let bird = animals.animals.iter_mut().find(|a| a.id == id).expect("alive");
        bird.home = Some((0.5, 0.5));
    }
    let watcher = player((0.5, 21.0, 70.0));
    let nest = (0.5, 21.0, 0.5);
    let mut flights = 0;
    let mut was = Mind::Idle;
    let mut furthest = 0.0f32;
    for _ in 0..2000 {
        animals.step(&world, &watcher, 0.05, NOON);
        let bird = animals.find(id).expect("alive");
        if bird.mind == Mind::Homing && was != Mind::Homing {
            flights += 1;
        }
        was = bird.mind;
        furthest = furthest.max(apart(bird.at(), nest));
    }
    assert!(
        flights >= 3,
        "a hundred seconds by its own nest and it took off {flights} time(s)"
    );
    // ...and every one of them stayed in its own wood. A hop that
    // took the bird out of sight of the nest would be a wander with
    // wings.
    assert!(
        furthest < HOME_RANGE + HOP_RANGE + 6.0,
        "it got {furthest:.1} blocks from its nest, which is not living there"
    );
}

#[test]
fn a_bird_comes_down_onto_the_canopy_rather_than_onto_the_ground_under_it() {
    // **"Lands on the ground and on objects."** Nothing in the
    // descent knows what it is landing on: `walk` aims a bird with
    // no reason to be up at `surface_under`, which is the first full
    // top below it -- turf, a crown, a roof somebody built. This
    // checks the case that is not the ground, because that is the one
    // a bird hanging in the air over a tree would have failed.
    let world = wood(40);
    // A crown big enough that the bird cannot wander off the side of
    // it in the moment after it lands.
    for dz in -2..=2 {
        for dx in -2..=2 {
            world.put(10 + dx, 26, dz, primitive_shared::types::BLOCK_LEAVES);
        }
    }
    let mut animals = Animals::seeded(104);
    let id = animals.spawn(Species::Fowl, (0.5, 21.0, 0.5)).expect("a bird");
    {
        let bird = animals.animals.iter_mut().find(|a| a.id == id).expect("alive");
        bird.home = Some((10.5, 0.5));
        bird.next_thought = 0.0;
    }
    let watcher = player((0.5, 21.0, 70.0));
    let mut perched = false;
    for _ in 0..600 {
        animals.step(&world, &watcher, 0.05, NOON);
        let bird = animals.find(id).expect("alive");
        perched |= bird.at().1 > 26.5 && bird.mind != Mind::Homing;
    }
    assert!(
        perched,
        "it flew to the tree and stayed in the air over it: {:?}",
        animals.find(id).expect("alive").at()
    );
}

#[test]
fn birds_crossing_a_wood_fly_over_the_canopy_and_never_end_up_inside_it() {
    // **The player's "они врезаются в листву".** The flight is an
    // altitude the bird is pulled toward over whatever is *under* it,
    // and a bird crossing a clearing toward a wood is over the clearing
    // until the moment it is over a crown -- so the first thing that
    // ever told it about the tree was the tree. See `AIR_LOOK_AHEAD`
    // for the look ahead that fixes it and `steer_around` for what a
    // bird does about the one it meets anyway.
    //
    // Five minutes of four birds in a planted wood, with somebody
    // pacing the clearing so they keep being flushed across it. Nothing
    // may ever be inside a block, and the crossings have to happen
    // *over* the canopy rather than round it.
    let world = wood(90);
    for row in -6i32..=6 {
        for column in -6i32..=6 {
            if row == 0 && column == 0 {
                continue;
            }
            // Crowns of three heights, so the look-ahead has to answer
            // a real profile and not one number.
            let crown = 26 + (row + column).rem_euclid(3i32);
            tree(&world, (row * 8, column * 8), crown, (row == 1 && column == 0).then_some(primitive_shared::types::BLOCK_NEST));
        }
    }
    let mut animals = Animals::seeded(1101);
    let mut birds = Vec::new();
    for (i, at) in [(0.5f32, 0.5f32), (3.5, -2.5), (-3.5, 2.5), (2.5, 3.5)].into_iter().enumerate() {
        let id = animals.spawn(Species::Fowl, (at.0, 21.0, at.1)).expect("a bird");
        let bird = animals.animals.iter_mut().find(|a| a.id == id).expect("alive");
        // Homes on four different trees, so the wood is crossed rather
        // than circled.
        bird.home = Some([(8.5, 0.5), (-8.5, 8.5), (16.5, -8.5), (-16.5, -16.5)][i]);
        birds.push(id);
    }
    let mut over_the_crowns = 0;
    for tick in 0..6000 {
        // A person walking a line across the clearing: three blocks a
        // second there and back, which flushes whatever is on the
        // ground near them.
        let walk = ((tick as f32 * 0.05 / 6.0).rem_euclid(2.0) - 1.0).abs() * 40.0 - 20.0;
        animals.step(&world, &player((walk, 21.0, 0.0)), 0.05, NOON);
        // **A bird flushed clean out of the wood is not a failure of this.**
        // A grouse flies at fourteen blocks a second (`Species::flight_speed`),
        // and one put up by the walker at the edge can be past where an
        // animal is forgotten before its fright ends. It must not have
        // *died*: that would be a bird killed by the canopy it hit.
        let died = animals.take_fallen();
        assert!(died.is_empty(), "tick {tick}: a bird died crossing the wood: {died:?}");
        for &id in &birds {
            let Some(bird) = animals.find(id) else { continue };
            assert!(
                fits(&world, primitive_shared::geometry::wide(bird.at()), Species::Fowl),
                "tick {tick}: a bird is inside a block at {:?}",
                bird.at()
            );
            if bird.at().1 > 29.0 {
                over_the_crowns += 1;
            }
        }
    }
    assert!(
        over_the_crowns > 200,
        "the birds spent {over_the_crowns} ticks above the canopy: they are threading between the trunks, not flying over the wood"
    );
}

#[test]
fn a_bird_goes_to_roost_after_dark_and_leaves_the_branch_at_dawn() {
    // **The other half of "бездельничают": there was no hour at which
    // watching a tree told you anything.** A bird kept a grouse's
    // afternoon at midnight -- hop, forage, hop -- so the wood was the
    // same place at every hour. Now the wood fills at dusk and empties
    // at dawn, which is a *reason to be somewhere at a time*, and it is
    // one clock test in `homing`.
    let world = wood(40);
    tree(&world, (0, 0), 26, Some(primitive_shared::types::BLOCK_NEST));
    let mut animals = Animals::seeded(1102);
    let id = animals.spawn(Species::Fowl, (12.5, 21.0, 0.5)).expect("a bird");
    {
        let bird = animals.animals.iter_mut().find(|a| a.id == id).expect("alive");
        bird.home = Some((0.5, 0.5));
        bird.next_thought = 0.0;
    }
    let watcher = player((0.5, 21.0, 70.0));
    const MIDNIGHT: f32 = 0.0;
    // A minute to get home in the dark.
    for _ in 0..1200 {
        animals.step(&world, &watcher, 0.05, MIDNIGHT);
    }
    let home = animals.find(id).expect("alive").home.expect("a nest");
    let at = animals.find(id).expect("alive").at();
    assert!(
        (at.0 - home.0).hypot(at.2 - home.1) <= HOME_REACH && at.1 > 26.0,
        "it is at {at:?} after dark and its tree is at {home:?}: that is not a roost"
    );
    // ...and then it sits there. Three minutes without leaving the
    // crown, and without a single walk.
    let mut walked = 0;
    for _ in 0..3600 {
        animals.step(&world, &watcher, 0.05, MIDNIGHT);
        let bird = animals.find(id).expect("alive");
        let at = bird.at();
        assert!(
            (at.0 - home.0).hypot(at.2 - home.1) <= HOME_RANGE,
            "it left the roost in the night and is at {at:?}"
        );
        if bird.mind == Mind::Wander {
            walked += 1;
        }
    }
    assert_eq!(walked, 0, "a roosting bird spent {walked} ticks wandering");
    // Dawn: it has something to do again.
    let mut stirred = false;
    for _ in 0..3600 {
        animals.step(&world, &watcher, 0.05, NOON);
        let bird = animals.find(id).expect("alive");
        let at = bird.at();
        stirred |= (at.0 - home.0).hypot(at.2 - home.1) > HOME_REACH * 2.0;
    }
    assert!(stirred, "it stayed on the branch all day");
}

#[test]
fn looking_for_a_nest_is_paid_for_by_the_minute_and_not_by_the_tick() {
    // **The cost argument, measured rather than asserted in prose.**
    // The scan is at most twenty-four columns of twelve reads -- see
    // `nest_near` -- and it is paid only by a bird that has no nest,
    // at most once every `NEST_SCAN_INTERVAL` seconds. A bird that
    // has one never pays it again.
    //
    // Counted the only way a test can: by asking the world how many
    // times it was read, with a covey that has nowhere to nest (the
    // worst case -- the search fails and is re-run for ever) against
    // the same covey that has already settled.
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
    const BIRDS: usize = 20;
    const TICKS: usize = 400;
    let lookups_per_tick = |homed: bool| -> f64 {
        let meadow = wood(40);
        let world = Counting { inner: &meadow, lookups: Cell::new(0) };
        let mut animals = Animals::seeded(105);
        for i in 0..BIRDS {
            let at = ((i % 5) as f32 * 2.0 + 0.5, 21.0, (i / 5) as f32 * 2.0 + 0.5);
            let id = animals.spawn(Species::Fowl, at).expect("a bird");
            if homed {
                let bird = animals.animals.iter_mut().find(|a| a.id == id).expect("alive");
                bird.home = Some((at.0, at.2));
            }
        }
        let who = player((0.5, 21.0, 70.0));
        for _ in 0..TICKS {
            animals.step(&world, &who, 0.05, NOON);
        }
        world.lookups.get() as f64 / TICKS as f64
    };
    let settled = lookups_per_tick(true);
    let homeless = lookups_per_tick(false);
    // The bound the doc claims, per bird per tick: 288 reads once
    // every eight seconds at a twentieth of a second a tick.
    let allowed = 288.0 * 0.05 / NEST_SCAN_INTERVAL as f64;
    let extra = (homeless - settled) / BIRDS as f64;
    assert!(
        extra < allowed * 1.5,
        "a bird with nowhere to nest costs {extra:.2} extra lookups a tick against a \
         budget of {allowed:.2} -- the search is not on a timer"
    );
    // ...and the same thing said as the shape of the bill: searching
    // must not be most of what a covey costs.
    assert!(
        homeless < settled * 2.0,
        "a homeless covey costs {homeless:.0} lookups a tick against {settled:.0} settled"
    );
}

/// **A bear spawns in the woods and nowhere else.** The player asked
/// for it in so many words; see `Species::needs_trees` and `wooded`.
#[test]
fn a_bear_will_not_spawn_in_an_open_meadow() {
    let bare = meadow(40);
    assert!(!wooded(&bare, 0.0, 20, 0.0), "an empty meadow counted as a wood");

    // A tree's worth of timber round the same spot, and the answer
    // changes -- which is also the rule for a wood a player planted.
    let planted = meadow(40);
    for dz in -1..=1 {
        for dx in -1..=1 {
            for dy in 1..=4 {
                planted.put(dx, 20 + dy, dz + 3, primitive_shared::types::BLOCK_LOG);
            }
        }
    }
    assert!(wooded(&planted, 0.0, 20, 0.0), "a stand of nine trunks is not a wood");
}

/// **The savanna spawns its own animals -- through the spawner itself.**
/// `Species::lives_in` is the table; this is `populate` asking the world
/// which country a spot is in. A spawner that forgot to ask would put
/// deer under the acacias and lions in the orchard with every shared
/// test still green.
#[test]
fn the_savanna_spawns_zebra_antelope_and_lions_and_nothing_from_the_woods() {
    use primitive_shared::worldgen::Biome;
    // Wider than the furthest a group is placed from the player, so every
    // attempt has turf under it and the only thing deciding is the country.
    let world = meadow(SPAWN_MAX as i32 + GROUP_SPREAD as i32 + 2);
    let spawned = |biome: Option<Biome>, night: bool| -> Vec<Species> {
        world.set_biome(biome);
        let mut animals = Animals::seeded(71);
        let mut seen = Vec::new();
        for _ in 0..300 {
            animals.populate(&world, &player((0.5, 21.0, 0.5)), night);
            seen.extend(animals.animals.drain(..).map(|a| a.species));
        }
        seen
    };
    let savanna_only = |s: &Species| matches!(s, Species::Zebra | Species::Antelope | Species::Lion);
    for night in [false, true] {
        let savanna = spawned(Some(Biome::Savanna), night);
        for species in &savanna {
            assert!(species.lives_in(Biome::Savanna), "a {} spawned on the savanna", species.name());
        }
        for wanted in [Species::Zebra, Species::Antelope, Species::Lion] {
            assert!(
                savanna.contains(&wanted),
                "no {} among {} animals spawned on the savanna (night: {night})",
                wanted.name(),
                savanna.len()
            );
        }
        let meadow = spawned(Some(Biome::Plains), night);
        assert!(meadow.contains(&Species::Deer), "no deer in a meadow (night: {night})");
        assert!(!meadow.iter().any(savanna_only), "the savanna's animals spawned in a meadow");
    }
    // ...more lions after dark, which is the wolf's rule in the other
    // country...
    let lions = |night| spawned(Some(Biome::Savanna), night).iter().filter(|s| **s == Species::Lion).count();
    let (by_day, by_night) = (lions(false), lions(true));
    assert!(by_night > by_day, "the savanna's night is no different: {by_day} lions by day, {by_night} by night");
    // ...and a world that cannot say which country it is keeps the
    // animals it always had (`UNKNOWN_COUNTRY`).
    let unknown = spawned(None, false);
    assert!(!unknown.is_empty() && !unknown.iter().any(savanna_only), "a world with no biome grew lions");
}

/// **A lion does not wait for a second, where a wolf does**
/// (`a_lone_wolf_follows_and_does_not_bite`) -- and about distance it is
/// a boar: it watches somebody who keeps theirs and comes at the one who
/// walks into it. Both halves, because a lion that charged from fifteen
/// blocks would make the savanna unwalkable, and one that never came
/// alone would be a wolf with a mane.
#[test]
fn a_lone_lion_watches_from_a_distance_and_comes_at_a_person_who_walks_up_to_it() {
    let world = meadow(60);
    let mut animals = Animals::seeded(81);
    let id = animals.spawn(Species::Lion, (10.0, 21.0, 0.5)).expect("lion");
    for _ in 0..100 {
        animals.step(&world, &player((1.0, 21.0, 0.5)), 0.05, NOON);
        assert_ne!(
            animals.find(id).expect("alive").mind,
            Mind::Charge,
            "a lion charged somebody nine blocks off"
        );
    }
    let mut charged = false;
    for _ in 0..200 {
        let at = animals.find(id).expect("alive").at();
        animals.step(&world, &player((at.0 - 3.0, 21.0, at.2)), 0.05, NOON);
        if animals.find(id).expect("alive").mind == Mind::Charge {
            charged = true;
            break;
        }
    }
    assert!(charged, "a lone lion three blocks from a person stood and watched, the way a lone wolf does");
}

#[test]
fn a_lion_hunts_a_zebra_with_no_player_anywhere_near() {
    // The wolf's hunt in the other country: nobody watching, and the
    // lion still has something to do, and the zebra knows it.
    let world = meadow(80);
    let mut animals = Animals::seeded(82);
    let lion = animals.spawn(Species::Lion, (0.5, 21.0, 0.5)).expect("lion");
    // Inside the lion's run (`CHASE_FRACTION` of its awareness), so the
    // chase starts rather than the stalk.
    let zebra = animals.spawn(Species::Zebra, (8.5, 21.0, 0.5)).expect("zebra");
    let watcher = player((0.5, 21.0, 80.0));
    let (mut hunted, mut chased, mut ran) = (false, false, false);
    for _ in 0..400 {
        animals.step(&world, &watcher, 0.05, NOON);
        let Some(l) = animals.find(lion) else { break };
        hunted |= l.quarry == Some(zebra);
        chased |= matches!(l.mind, Mind::Chase | Mind::Charge);
        ran |= animals.find(zebra).is_none_or(|z| z.mind == Mind::Flee);
    }
    assert!(hunted, "the lion never noticed the zebra");
    assert!(chased, "the lion never broke into a run after it");
    assert!(ran, "the zebra grazed beside a hunting lion");
}

/// **A lion keeps off a lit fire after dark, and comes without one** --
/// the wolves' test for the savanna's night animal, alone, because a
/// lion does not need the pair a wolf does to come in at all.
#[test]
fn a_lion_keeps_off_a_lit_fire_at_night_and_comes_without_one() {
    use primitive_shared::types::BLOCK_CAMPFIRE_LIT;
    const MIDNIGHT: f32 = 0.0;
    let night = |hearth: bool| -> (bool, f32) {
        let world = meadow(60);
        let at = (0.5, 21.0, 0.5);
        let fire = (-1.5, 21.0, 0.5);
        if hearth {
            world.put(-2, 21, 0, BLOCK_CAMPFIRE_LIT);
        }
        let mut animals = Animals::seeded(83);
        let id = animals.spawn(Species::Lion, (4.5, 21.0, 0.5)).expect("lion");
        let (mut charged, mut nearest_the_fire) = (false, f32::INFINITY);
        for _ in 0..300 {
            animals.step(&world, &player(at), 0.05, MIDNIGHT);
            let lion = animals.find(id).expect("alive");
            charged |= lion.mind == Mind::Charge;
            nearest_the_fire = nearest_the_fire.min(apart(lion.at(), fire));
        }
        (charged, nearest_the_fire)
    };
    let (charged, nearest) = night(true);
    assert!(!charged, "a lion charged somebody standing by a lit fire");
    assert!(nearest >= FIRE_RADIUS - 0.5, "a lion came within {nearest:.1} of a lit fire after dark");
    let (charged, _) = night(false);
    assert!(charged, "with no fire at all, a lion four blocks off did not come");
}

/// **A kill left lying draws the wolves, and a fed wolf lets you
/// be.** Two properties in one test because they are one mechanic:
/// the wolf crosses the meadow to the carcass, and once it has fed
/// it stops being the thing that comes at you.
///
/// The player stands far enough off to be out of the wolf's
/// awareness (eighteen), because a person in reach outranks
/// carrion, which is the rule this must not accidentally break.
#[test]
fn a_hungry_wolf_crosses_a_field_to_a_carcass_and_stops_hunting_once_it_has_fed() {
    let world = meadow(40);
    let carcass = (8, 21, 0);
    world.put(
        carcass.0,
        carcass.1,
        carcass.2,
        primitive_shared::animals::carcass_at_stage(Species::Deer, 0),
    );
    let mut animals = Animals::seeded(11);
    animals.spawn(Species::Wolf, (0.0, 21.0, 0.0)).expect("a wolf");
    let where_it_is = |animals: &Animals| {
        let state = animals.states()[0];
        (state.x as f32, state.y as f32, state.z as f32)
    };
    let start = where_it_is(&animals);
    let kill = (carcass.0 as f32 + 0.5, carcass.1 as f32, carcass.2 as f32 + 0.5);
    let who = player((60.0, 21.0, 60.0));
    // **The nearest it ever got, not where it ended up.** A wolf that
    // has eaten is a wolf with nothing to do, and a wolf with nothing
    // to do wanders -- at two and a half blocks a second, which over
    // the twenty seconds after the meal is most of a meadow. Reading
    // the final position was asking "did it stay by the carcass",
    // which is not the mechanic and was only ever true by luck about
    // which way the wander happened to point.
    let mut nearest = apart(start, kill);
    for _ in 0..400 {
        animals.step(&world, &who, 0.05, NOON);
        nearest = nearest.min(apart(where_it_is(&animals), kill));
    }
    assert!(
        nearest < apart(start, kill),
        "the wolf ignored a carcass ten blocks away: it started at {start:?} and never \
         came nearer than {nearest:.1}"
    );
    assert!(nearest < 3.0, "the wolf never reached the carcass: {nearest:.1} at best");
    // ...and it ate: a wolf that walked over its dinner and left is
    // not what `carcass_near` is for.
    assert!(
        animals.animals[0].fed_for > 0.0,
        "it reached the carcass and went away hungry"
    );
    // ...and the carcass is still there. A wolf feeds beside a kill;
    // it does not delete a player's deer while they fetch a knife.
    assert!(
        primitive_shared::types::is_carcass(
            world.block(carcass.0, carcass.1, carcass.2).expect("loaded")
        ),
        "the wolf ate the block"
    );
}


/// **A body draws the wolves, and they leave what is in it alone.**
///
/// The carcass test above, asked of a dead player, because that is the
/// whole of the claim: a body is meat lying in a wood and the animals
/// treat it as such -- and what the player finds when they get back is
/// a wolf standing over their things, not a hole where their things
/// were. The three louder mechanics that were rejected are argued at
/// the call site in `hunt`; the two assertions at the end of this are
/// what would go red if any of them crept in.
///
/// The player stands far enough off to be out of the wolf's awareness
/// (eighteen), because a person in reach outranks carrion -- and here
/// that rule is doing double duty: the *living* player must not be
/// what draws the wolf to their own body.
#[test]
fn a_hungry_wolf_crosses_a_field_to_a_body_and_leaves_what_is_in_it_alone() {
    let world = meadow(40);
    let grave = (8, 21, 0);
    world.put(grave.0, grave.1, grave.2, primitive_shared::types::BLOCK_CORPSE);
    let mut animals = Animals::seeded(11);
    animals.spawn(Species::Wolf, (0.0, 21.0, 0.0)).expect("a wolf");
    let where_it_is = |animals: &Animals| {
        let state = animals.states()[0];
        (state.x as f32, state.y as f32, state.z as f32)
    };
    let start = where_it_is(&animals);
    let body = (grave.0 as f32 + 0.5, grave.1 as f32, grave.2 as f32 + 0.5);
    let who = player((60.0, 21.0, 60.0));
    let mut nearest = apart(start, body);
    for _ in 0..400 {
        animals.step(&world, &who, 0.05, NOON);
        nearest = nearest.min(apart(where_it_is(&animals), body));
    }
    assert!(nearest < 3.0, "the wolf never reached the body: {nearest:.1} at best");
    assert!(
        animals.animals[0].fed_for > 0.0,
        "it reached the body and went away hungry"
    );
    // ...and the body is exactly as it was left. Not eaten, not
    // turned into a carcass somebody could butcher, not hurried on
    // toward bones.
    assert_eq!(
        world.block(grave.0, grave.1, grave.2),
        Some(primitive_shared::types::BLOCK_CORPSE),
        "the wolf changed the body it fed beside",
    );
}

/// **Bones draw nothing.** There is nothing left on a skeleton to
/// smell, and a wolf that crossed a meadow for one would be an animal
/// doing arithmetic rather than being hungry. It matters beyond the
/// flavour: the remains of a player stand for as long as the world
/// does, so anything that drew a scavenger to them would post a guard
/// on that cell for ever.
#[test]
fn the_bones_of_a_dead_player_draw_no_scavengers() {
    let world = meadow(40);
    let grave = (8, 21, 0);
    world.put(grave.0, grave.1, grave.2, primitive_shared::types::BLOCK_REMAINS);
    let mut animals = Animals::seeded(11);
    animals.spawn(Species::Wolf, (0.0, 21.0, 0.0)).expect("a wolf");
    let who = player((60.0, 21.0, 60.0));
    for _ in 0..400 {
        animals.step(&world, &who, 0.05, NOON);
    }
    assert!(
        animals.animals[0].fed_for <= 0.0,
        "a wolf ate a skeleton",
    );
}

// ---- the gull ----

/// A shore: sand at y = 20 for `x < 0`, and the sea for `x >= 0` --
/// sand at 14 under water from 15 to 20 -- with air over both to 50, out
/// to `span`. Every column is `Beach`, for the spawner.
fn shore(span: i32) -> TestWorld {
    use primitive_shared::types::{BLOCK_SAND, BLOCK_WATER};
    let world = TestWorld::default();
    for z in -span..=span {
        for x in -span..=span {
            if x < 0 {
                world.put(x, 20, z, BLOCK_SAND);
            } else {
                world.put(x, 14, z, BLOCK_SAND);
                for y in 15..=20 {
                    world.put(x, y, z, BLOCK_WATER);
                }
            }
            for y in 21..=50 {
                world.put(x, y, z, BLOCK_AIR);
            }
        }
    }
    world.set_biome(Some(primitive_shared::worldgen::Biome::Beach));
    world
}

#[test]
fn a_palm_grove_on_the_sand_fills_with_monkeys_and_crabs_where_a_bare_beach_gets_only_crabs() {
    // **The bug this test exists for, and it would have shipped.** The
    // land spawner's ground test was `is_pasture` -- grass a tuft would
    // grow in -- because for eighteen species "will it stand here" and
    // "is there grass here" were the same question. A beach is sand, so
    // under that test a world had no crabs and no monkeys in it at all,
    // and nothing anywhere said so: the spawner simply returned. See
    // `spawn_ground`, and `wooded`, which had never heard of a palm
    // either.
    use primitive_shared::worldgen::Biome;
    let reach = SPAWN_MAX as i32 + GROUP_SPREAD as i32 + 8;
    let count = |world: &TestWorld| {
        let mut animals = Animals::seeded(91);
        let mut seen: Vec<Species> = Vec::new();
        for _ in 0..4000 {
            animals.populate(world, &player((-6.5, 21.0, 0.5)), false);
            for animal in animals.animals.iter() {
                if !seen.contains(&animal.species) {
                    seen.push(animal.species);
                }
            }
            animals.animals.clear();
        }
        seen
    };
    let bare = shore(reach);
    assert!(bare.biome(0, 0) == Some(Biome::Beach), "the fixture is not a beach");
    let on_bare = count(&bare);
    assert!(on_bare.contains(&Species::Crab), "a beach with no crabs on it: {on_bare:?}");
    assert!(
        !on_bare.contains(&Species::Monkey),
        "a troop of monkeys on a strand with nothing growing on it: {on_bare:?}"
    );

    // ...and the same sand with palms standing in it. Palms, not oaks: a
    // hot shore grows palms, and a palm's trunk is a *branch* to every
    // rule in the game, which is why `wooded` had to be told about it.
    //
    // The grove covers the whole ring the spawner reaches into
    // (`SPAWN_MIN`..`SPAWN_MAX`), because a spot is picked at a random
    // bearing and a copse the size of a copse would be found once in a
    // hundred tries -- which is a test that passes or fails on its seed.
    let grove = shore(reach);
    for dz in (-reach..=reach).step_by(4) {
        for dx in (-reach..-30).step_by(4) {
            for y in 21..27 {
                grove.put(dx, y, dz, primitive_shared::types::BLOCK_PALM_TRUNK);
            }
            grove.put(dx, 27, dz, primitive_shared::types::BLOCK_PALM_FRONDS);
        }
    }
    let in_grove = count(&grove);
    assert!(in_grove.contains(&Species::Monkey), "a palm grove with no troop in it: {in_grove:?}");
}

#[test]
fn gulls_spawn_only_near_the_sea() {
    use primitive_shared::worldgen::Biome;
    let world = shore(SPAWN_MAX as i32 + GROUP_SPREAD as i32 + 8);
    let who = player((-0.5, 21.0, 0.5));
    let spawned = |biome: Option<Biome>| -> Vec<Species> {
        world.set_biome(biome);
        let mut animals = Animals::seeded(81);
        let mut seen = Vec::new();
        for _ in 0..200 {
            animals.populate_shore(&world, &who, false);
            seen.extend(animals.animals.drain(..).map(|a| a.species));
        }
        seen
    };
    assert!(spawned(Some(Biome::Beach)).contains(&Species::Gull), "no gull over a beach in two hundred tries");
    assert!(spawned(Some(Biome::Ocean)).contains(&Species::Gull), "no gull over the sea in two hundred tries");
    for biome in [None, Some(Biome::Plains), Some(Biome::River), Some(Biome::Swamp)] {
        assert!(spawned(biome).is_empty(), "the coast spawner put something in {biome:?}");
    }
    // ...and the meadow's spawner never puts one on turf, even turf on a
    // beach: the flock is the shore's.
    let turf = meadow(SPAWN_MAX as i32 + GROUP_SPREAD as i32 + 2);
    turf.set_biome(Some(Biome::Beach));
    let mut animals = Animals::seeded(82);
    for _ in 0..200 {
        animals.populate(&turf, &player((0.5, 21.0, 0.5)), false);
        assert!(!animals.animals.iter().any(|a| a.species.soars()), "the land's spawner put a gull on the grass");
        animals.animals.clear();
    }
}

#[test]
fn a_flock_over_the_shore_never_grows_past_its_own_allowance() {
    let world = shore(SPAWN_MAX as i32 + GROUP_SPREAD as i32 + 8);
    let mut animals = Animals::seeded(83);
    let who = player((-0.5, 21.0, 0.5));
    let mut most = 0;
    for _ in 0..400 {
        animals.populate_shore(&world, &who, false);
        let gulls = animals.animals.iter().filter(|a| a.species.soars()).count();
        assert!(gulls <= MAX_SEABIRDS_PER_PLAYER, "{gulls} gulls round one player");
        most = most.max(gulls);
    }
    assert!(most >= 2, "a coast never filled with more than {most} gull");
    // ...and a flock takes nothing from the meadow's three.
    let turf = meadow(SPAWN_MAX as i32 + GROUP_SPREAD as i32 + 2);
    let mut on_land = 0;
    for _ in 0..200 {
        animals.populate(&turf, &player((0.5, 21.0, 0.5)), false);
        on_land = animals.animals.iter().filter(|a| !a.species.soars()).count();
    }
    assert!(on_land > 0, "a full flock left no room for a single deer");
}

#[test]
fn a_flying_gull_never_falls_through_or_tunnels_into_terrain() {
    // A cliff across the sand and a stack standing out of the sea -- the
    // two things a gull circling a coast flies into.
    let world = shore(40);
    for z in -40..=40 {
        for x in -12..=-10 {
            for y in 21..33 {
                world.put(x, y, z, BLOCK_STONE);
            }
        }
    }
    for x in 6..9 {
        for z in -2..2 {
            for y in 15..34 {
                world.put(x, y, z, BLOCK_STONE);
            }
        }
    }
    let mut animals = Animals::seeded(84);
    let id = animals.spawn(Species::Gull, (-3.5, 21.0, 0.5)).expect("a gull");
    animals.find_mut_for_test(id).expect("gull").home = Some((0.0, 0.0));
    let nobody = player((-30.0, 21.0, 60.0));
    let (mut flew, mut dived) = (false, false);
    // Where the five minutes went, printed, so a gull that never fishes
    // says whether it was down, off over the sand, or simply unlucky.
    let (mut soaring, mut soaring_over_sea, mut coming_down, mut sitting) = (0, 0, 0, 0);
    // **Ten minutes, not five.** A gull dives on one thought in seven
    // over the sea (`DIVE_CHANCE`), and five minutes held a handful of
    // such thoughts -- enough that a gull which spent a third of a second
    // opening its wings before each take-off (`WINGS_OPEN_SECONDS`) came
    // round to the sea a thought short and never drew the dive. Ten is
    // the same question asked with room for the dice.
    for tick in 0..12000 {
        animals.step(&world, &nobody, 0.05, NOON);
        let gull = animals.find(id).expect("the gull was lost");
        match gull.mind {
            Mind::Soar => {
                soaring += 1;
                if over_water(&world, gull) {
                    soaring_over_sea += 1;
                }
            }
            Mind::Homing => coming_down += 1,
            Mind::Idle | Mind::Wander => sitting += 1,
            _ => {}
        }
        assert!(
            fits(&world, primitive_shared::geometry::wide(gull.at()), Species::Gull),
            "tick {tick}: the gull is inside a block at {:?}",
            gull.at()
        );
        assert!(gull.at().1 > 14.95, "tick {tick}: the gull is under the sea bed at {:?}", gull.at());
        if gull.at().0 < -0.5 {
            assert!(gull.at().1 > 20.95, "tick {tick}: the gull is under the sand at {:?}", gull.at());
        }
        flew |= gull.at().1 > 26.0;
        dived |= gull.dive_for > 0.0;
    }
    println!(
        "gull, 12000 ticks: soaring {soaring} (over the sea {soaring_over_sea}), coming down {coming_down}, sitting {sitting}"
    );
    assert!(flew, "the gull never went up in ten minutes");
    assert!(dived, "the gull never fished in ten minutes over the sea");
}

#[test]
fn a_landed_gull_takes_off_when_a_player_comes_within_its_awareness() {
    let world = shore(40);
    let mut animals = Animals::seeded(85);
    let id = animals.spawn(Species::Gull, (-10.5, 21.0, 0.5)).expect("a gull");
    // Settled on the sand first, at night, with nobody near.
    for _ in 0..40 {
        animals.step(&world, &player((-10.5, 21.0, 60.0)), 0.05, 0.0);
    }
    assert!(animals.find(id).expect("gull").position.1 < 21.3, "the gull was not on the sand to begin with");
    // A roosting gull thinks every six to twelve seconds; the question
    // is what the next thought does, not how long the night's lasts.
    animals.find_mut_for_test(id).expect("gull").next_thought = 0.0;
    let near = Species::Gull.awareness() - 1.5;
    let mut up = false;
    // **Walking up**, at a walk, and stopping there. A person who was
    // simply *put* at that distance and stands still is a still figure,
    // which a gull picks out nearer than this (`Gait::visibility`).
    for tick in 0..100 {
        let off = (near + 12.0 - tick as f32 * 0.05 * 4.3).max(near);
        animals.step(&world, &player((-10.5 - off, 21.0, 0.5)), 0.05, NOON);
        let gull = animals.find(id).expect("gull");
        up |= gull.mind == Mind::Flee && gull.at().1 > 22.0;
    }
    assert!(up, "a gull let somebody walk to {near} blocks off without going up");
}

#[test]
fn a_roosting_flock_lets_a_careful_hunter_nearer_after_dark() {
    let world = shore(40);
    let flushed_at = |hour: f32| -> bool {
        let mut animals = Animals::seeded(86);
        let id = animals.spawn(Species::Gull, (-10.5, 21.0, 0.5)).expect("a gull");
        for _ in 0..40 {
            animals.step(&world, &player((-10.5, 21.0, 60.0)), 0.05, 0.0);
        }
        // Inside a day's awareness and outside a night's -- and thinking
        // now, whatever the settling left its clock at.
        let close = Species::Gull.awareness() * 0.7;
        animals.find_mut_for_test(id).expect("gull").next_thought = 0.0;
        let mut flushed = false;
        for _ in 0..100 {
            animals.step(&world, &player((-10.5 - close, 21.0, 0.5)), 0.05, hour);
            flushed |= animals.find(id).expect("gull").mind == Mind::Flee;
        }
        flushed
    };
    assert!(flushed_at(NOON), "a gull by day let somebody stand inside its awareness");
    assert!(!flushed_at(0.0), "a roosting gull went up off somebody outside half its awareness");
}

#[test]
fn a_fishing_gull_dives_to_the_water_and_climbs_back_out_of_it() {
    let world = shore(40);
    let mut animals = Animals::seeded(88);
    let id = animals.spawn(Species::Gull, (10.5, 30.0, 0.5)).expect("a gull");
    {
        let gull = animals.find_mut_for_test(id).expect("gull");
        gull.home = Some((10.0, 0.0));
        gull.mind = Mind::Soar;
        gull.bound_for = Some((10.0, 0.0));
        // No thinking for the length of the test: only the dive.
        gull.next_thought = 1000.0;
        gull.dive_for = DIVE_SECONDS;
    }
    let nobody = player((-30.0, 21.0, 60.0));
    let mut lowest = f32::MAX;
    for _ in 0..(DIVE_SECONDS / 0.05) as usize {
        animals.step(&world, &nobody, 0.05, NOON);
        let gull = animals.find(id).expect("gull");
        lowest = lowest.min(gull.at().1);
        assert!(!in_liquid(&world, primitive_shared::geometry::wide(gull.at()), Species::Gull), "the gull went into the sea at {:?}", gull.at());
    }
    assert!(lowest < 22.5, "a dive that never came near the water: lowest {lowest:.2}");
    for _ in 0..60 {
        animals.step(&world, &nobody, 0.05, NOON);
    }
    assert!(animals.find(id).expect("gull").position.1 > 26.0, "the gull stayed down on the sea after its dive");
}

#[test]
fn a_gull_that_comes_down_glides_in_and_touches_down_softly() {
    // **"Gulls just fall when they land."** A gull flew in at nine
    // blocks, was called arrived the moment it was over its spot, and
    // the spring pulled it straight down at seven blocks a second with
    // its forward speed gone -- wings folded, falling. Two rules say
    // what a landing is instead, checked on every tick the bird is more
    // than a quarter of a block up (the last quarter is gravity's, as it
    // is for anything stepping off a stair): it never loses more height
    // than it covers across, give or take a flare's sink, and through
    // the last `FLARE_HEIGHT` it never sinks faster than `LANDING_SINK`.
    let world = shore(40);
    let mut animals = Animals::seeded(91);
    let id = animals.spawn(Species::Gull, (-15.5, 30.0, 0.5)).expect("a gull");
    {
        let gull = animals.find_mut_for_test(id).expect("gull");
        gull.home = Some((-15.0, 0.0));
        gull.mind = Mind::Soar;
        gull.bound_for = Some((-15.0, 0.0));
        gull.next_thought = 0.0;
    }
    let nobody = player((-30.0, 21.0, 60.0));
    const DT: f32 = 0.05;
    // The top of the sand, and of the sea beside it: `shore` lays both
    // at the one height, so a gull that drifts onto the water as it
    // touches down has come down on the same level.
    const DOWN: f32 = 21.0;
    let (mut came_in, mut landed) = (false, false);
    let mut last = animals.find(id).expect("gull").position;
    for tick in 0..2400 {
        // After dark, so the flock comes in (`seabird`) and stays down.
        animals.step(&world, &nobody, DT, 0.0);
        let gull = animals.find(id).expect("the gull was lost");
        let now = gull.at();
        came_in |= gull.mind == Mind::Homing;
        let (up, drop) = (last.1 - f64::from(DOWN), last.1 - f64::from(now.1));
        let across = (now.0 - last.0 as f32).hypot(now.2 - last.2 as f32);
        if came_in && up > 0.25 && drop > 0.0 {
            assert!(
                drop <= f64::from(across + LANDING_SINK * DT + 1e-3),
                "tick {tick}: lost {drop:.3} of height covering {across:.3} across, {up:.2} up -- that is a fall"
            );
            if up < f64::from(FLARE_HEIGHT) {
                assert!(
                    drop <= f64::from(LANDING_SINK * DT + 1e-3),
                    "tick {tick}: came through the last block at {:.2} blocks a second",
                    drop / f64::from(DT)
                );
            }
        }
        last = primitive_shared::geometry::wide(now);
        if came_in && gull.mind != Mind::Homing && (now.1 - DOWN).abs() < 0.05 && gull.velocity.1 == 0.0 {
            landed = true;
            break;
        }
    }
    assert!(came_in, "the gull never decided to come down in two minutes of night");
    assert!(landed, "the gull never touched down: {:?}", animals.find(id).expect("gull").position);
}

#[test]
fn a_bird_leaving_its_tree_for_the_ground_glides_down_rather_than_dropping() {
    // The grouse's half of the gull's landing, on the same path: it
    // climbs off the crown, crosses the meadow at its cruise and comes
    // in to its home on the turf. Held to the same two rules -- see
    // `a_gull_that_comes_down_glides_in_and_touches_down_softly`.
    let world = wood(40);
    tree(&world, (10, 0), 26, None);
    let mut animals = Animals::seeded(105);
    let id = animals.spawn(Species::Fowl, (10.5, 27.0, 0.5)).expect("a bird");
    {
        let bird = animals.find_mut_for_test(id).expect("bird");
        // Further than `HOME_RANGE`, so the first thought is to go there.
        bird.home = Some((-10.5, 0.5));
        bird.next_thought = 0.0;
    }
    let watcher = player((0.5, 21.0, 70.0));
    const DT: f32 = 0.05;
    const TURF: f32 = 21.0;
    let (mut flew, mut landed) = (false, false);
    let mut last = animals.find(id).expect("bird").position;
    for tick in 0..1200 {
        animals.step(&world, &watcher, DT, NOON);
        let bird = animals.find(id).expect("the bird was lost");
        let now = bird.at();
        flew |= bird.mind == Mind::Homing;
        // Over the meadow only: over the crown the ground is six blocks
        // higher and "up" would be measured from the wrong floor.
        let over_turf = now.0 < 8.5 || now.0 > 12.5;
        let (up, drop) = (last.1 - f64::from(TURF), last.1 - f64::from(now.1));
        let across = (now.0 - last.0 as f32).hypot(now.2 - last.2 as f32);
        if flew && over_turf && up > 0.25 && drop > 0.0 {
            assert!(
                drop <= f64::from(across + LANDING_SINK * DT + 1e-3),
                "tick {tick}: lost {drop:.3} of height covering {across:.3} across, {up:.2} up -- that is a fall"
            );
            if up < f64::from(FLARE_HEIGHT) {
                assert!(
                    drop <= f64::from(LANDING_SINK * DT + 1e-3),
                    "tick {tick}: came through the last block at {:.2} blocks a second",
                    drop / f64::from(DT)
                );
            }
        }
        last = primitive_shared::geometry::wide(now);
        if flew && bird.on_ground && bird.mind != Mind::Homing && (now.1 - TURF).abs() < 0.05 {
            landed = true;
            break;
        }
    }
    assert!(flew, "it never left the tree");
    assert!(landed, "it never came down on the turf: {:?}", animals.find(id).expect("bird").position);
}

#[test]
fn a_covey_goes_up_off_a_wolf_that_is_not_hunting_it() {
    // **The warning.** A wolf does not hunt a grouse (`Species::hunts`),
    // and a fed one hunts nothing -- and until birds flushed off anything
    // hostile, a covey sat in the grass while one walked by, telling a
    // player watching from the ridge nothing at all.
    let world = meadow(30);
    let mut animals = Animals::seeded(87);
    let bird = animals.spawn(Species::Fowl, (0.5, 21.0, 0.5)).expect("a bird");
    let wolf = animals.spawn(Species::Wolf, (6.5, 21.0, 0.5)).expect("a wolf");
    animals.find_mut_for_test(wolf).expect("wolf").fed_for = 1000.0;
    let far = player((0.5, 21.0, 60.0));
    let mut flushed = false;
    for _ in 0..80 {
        animals.step(&world, &far, 0.05, NOON);
        flushed |= animals.find(bird).is_some_and(|b| b.mind == Mind::Flee);
    }
    assert!(flushed, "a bird sat six blocks from a wolf and told nobody");
}

/// What one player on a coast costs: the meadow's three behind the dunes,
/// with and without a full flock over the beach.
///
/// ```text
/// cargo test -p primitive_server --lib a_shore_with_a_flock_over_it_ticking -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a measurement, not an assertion -- see logic::animals's module doc"]
fn a_shore_with_a_flock_over_it_ticking() {
    use std::cell::Cell;
    use std::time::Instant;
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
        fn biome(&self, x: i32, z: i32) -> Option<primitive_shared::worldgen::Biome> {
            self.inner.biome(x, z)
        }
    }
    let beach = shore(60);
    for z in -60..=60 {
        for x in -60..-20 {
            beach.put(x, 20, z, BLOCK_GRASS);
        }
    }
    let world = Counting { inner: &beach, lookups: Cell::new(0) };
    let who = player((-15.0, 21.0, 0.5));
    for flock in [0usize, MAX_SEABIRDS_PER_PLAYER] {
        let mut animals = Animals::seeded(90);
        // The same animals for the whole run: a spawner filling the
        // shore halfway through measures the spawner.
        animals.next_spawn = f32::INFINITY;
        for i in 0..3 {
            animals.spawn(Species::Deer, (-30.5 - i as f32 * 2.0, 21.0, 0.5));
        }
        for i in 0..flock {
            let id = animals.spawn(Species::Gull, (4.5 + i as f32, 30.0, 0.5)).expect("gull");
            let gull = animals.find_mut_for_test(id).expect("gull");
            gull.home = Some((4.0, 0.0));
            gull.mind = Mind::Soar;
            gull.bound_for = Some((4.0, 0.0));
        }
        const TICKS: usize = 2000;
        world.lookups.set(0);
        let started = Instant::now();
        for _ in 0..TICKS {
            std::hint::black_box(animals.step(&world, &who, 0.05, NOON));
        }
        let ms = started.elapsed().as_secs_f64() * 1000.0 / TICKS as f64;
        println!(
            "shore, {} animals ({flock} gulls): {ms:.4} ms/tick, {:.0} block reads/tick",
            animals.len(),
            world.lookups.get() as f64 / TICKS as f64
        );
    }
}

// ---- what a full field of animals costs ----
//
// Run with:
// cargo test -p primitive_server --release --lib -- --ignored --nocapture herd_of_a_hundred_and_twenty
// ---- the water's animals ----

/// A coast: open water west of x = 0, `depth` blocks deep with its
/// surface in the cell at y = 20, and a meadow at y = 20 east of it.
/// Stone under both, so every column has a floor.
fn coast(span: i32, depth: i32) -> TestWorld {
    use primitive_shared::types::BLOCK_WATER;
    let world = TestWorld::default();
    for z in -span..=span {
        for x in -span..=span {
            for y in 20 - depth - 1..=30 {
                let id = if x < 0 {
                    if y <= 20 - depth {
                        BLOCK_STONE
                    } else if y <= 20 {
                        BLOCK_WATER
                    } else {
                        BLOCK_AIR
                    }
                } else if y < 20 {
                    BLOCK_STONE
                } else if y == 20 {
                    BLOCK_GRASS
                } else {
                    BLOCK_AIR
                };
                world.put(x, y, z, id);
            }
        }
    }
    world
}

fn fish_in(animals: &Animals) -> Vec<&Animal> {
    animals.animals.iter().filter(|a| a.species.swims()).collect()
}

#[test]
fn a_school_is_put_in_water_deep_enough_to_swim_in_and_never_on_the_bank() {
    use primitive_shared::worldgen::Biome;
    let world = coast(FISH_SPAWN_MAX as i32 + 8, 9);
    world.set_biome(Some(Biome::Ocean));
    let mut animals = Animals::seeded(301);
    let players = player((0.5, 21.0, 0.5));
    let mut spawned = 0;
    for _ in 0..400 {
        animals.populate_water(&world, &players);
        for fish in fish_in(&animals) {
            assert!(fish.at().0 < 0.0, "a {} was put on the meadow at {:?}", fish.species.name(), fish.at());
            assert!(
                in_water(&world, primitive_shared::geometry::wide(fish.at()), fish.species),
                "a {} was put half out of the water at {:?}",
                fish.species.name(),
                fish.at()
            );
        }
        spawned += animals.animals.len();
        animals.animals.clear();
    }
    assert!(spawned > 20, "only {spawned} fish in four hundred tries at an open sea");
}

#[test]
fn a_puddle_holds_no_fish_and_only_the_open_sea_holds_a_cod() {
    use primitive_shared::worldgen::Biome;
    let spawned = |depth: i32, biome: Biome| -> Vec<Species> {
        let world = coast(FISH_SPAWN_MAX as i32 + 8, depth);
        world.set_biome(Some(biome));
        let mut animals = Animals::seeded(307);
        let mut seen = Vec::new();
        for _ in 0..600 {
            animals.populate_water(&world, &player((0.5, 21.0, 0.5)));
            seen.extend(animals.animals.drain(..).map(|a| a.species));
        }
        seen
    };
    assert!(spawned(1, Biome::Ocean).is_empty(), "a school in water one block deep");
    let river = spawned(9, Biome::River);
    assert!(river.contains(&Species::Fish), "no school in a deep river");
    assert!(!river.contains(&Species::Cod), "a cod in a river");
    assert!(spawned(9, Biome::Ocean).contains(&Species::Cod), "no cod in nine blocks of sea");
    assert!(!spawned(5, Biome::Ocean).contains(&Species::Cod), "a cod in the surf");
}

#[test]
fn a_trout_a_pike_and_a_herring_are_each_only_in_their_own_water() {
    // **The spawner's half of the map of the water.** `Species::lives_in`
    // is the table and `each_kind_of_water_has_its_own_fish` is the test
    // of the table; this is the thing that actually puts fish in a lake,
    // asked the same question -- because a rule nothing reads is a rule
    // that is not there. The depth is the second half of it: a pike
    // wants three blocks of water (`needs_depth`) and a river two
    // blocks deep is a trout stream and nothing else.
    use primitive_shared::worldgen::Biome;
    let spawned = |depth: i32, biome: Biome| -> Vec<Species> {
        let world = coast(FISH_SPAWN_MAX as i32 + 8, depth);
        world.set_biome(Some(biome));
        let mut animals = Animals::seeded(313);
        let mut seen = Vec::new();
        for _ in 0..600 {
            animals.populate_water(&world, &player((0.5, 21.0, 0.5)));
            seen.extend(animals.animals.drain(..).map(|a| a.species));
        }
        seen
    };
    let river = spawned(4, Biome::River);
    assert!(river.contains(&Species::Trout), "no trout in a river");
    assert!(!river.contains(&Species::Pike), "a pike in running water");
    assert!(!river.contains(&Species::Herring), "a herring up a river");

    let lake = spawned(5, Biome::Plains);
    assert!(lake.contains(&Species::Pike), "no pike in a meadow lake five blocks deep");
    assert!(!lake.contains(&Species::Trout), "a trout in a warm lake");

    // ...and the same meadow with a shallower pond in it is a pond a
    // player wades across: still fish in it, and no pike. (The bank in
    // `coast` puts the water one cell under the number it is given, so
    // this is a pond two blocks deep and the lake above is four.)
    let pond = spawned(3, Biome::Plains);
    assert!(pond.contains(&Species::Fish), "a shallow pond with nothing in it");
    assert!(!pond.contains(&Species::Pike), "a pike in a pond a player can wade across");

    let sea = spawned(4, Biome::Ocean);
    assert!(sea.contains(&Species::Herring), "no herring in the sea off a beach");
    assert!(!sea.contains(&Species::Trout) && !sea.contains(&Species::Pike), "fresh water fish in the sea");

    // A cold country's lake is the trout's as well as the river's, and
    // the taiga is where the two tables were most likely to overlap.
    let taiga = spawned(4, Biome::Taiga);
    assert!(taiga.contains(&Species::Trout), "no trout in a taiga lake");
    assert!(!taiga.contains(&Species::Pike), "a pike in the taiga");
}

#[test]
fn a_shoal_of_herring_swims_nearer_the_surface_than_a_cod_lies_to_the_bed() {
    // The bands, which are the reason the two sea fish are different
    // places rather than two names: a herring is within a spear of the
    // top of the water and a cod is on the shelf under it. See
    // `swimming_band`.
    let (floor, surface) = (10.0, 20.0);
    let (herring_low, herring_high) = swimming_band(Species::Herring, floor, surface);
    let (cod_low, cod_high) = swimming_band(Species::Cod, floor, surface);
    assert!(herring_low > cod_high, "a herring can swim as deep as a cod lies");
    assert!(surface - herring_high < 1.0, "a shoal is not at the surface");
    assert!(cod_low - floor < 1.0, "a cod is not on the bottom");
}

#[test]
fn a_fish_never_leaves_the_water_whatever_frightens_it() {
    // A narrow bay two blocks deep against the bank, and a player who
    // wades back and forth along the waterline: the school bolts at the
    // shore over and over, and not once may a fish's box be anything
    // but water.
    let world = coast(24, 2);
    let mut animals = Animals::seeded(311);
    // Two blocks of water over a floor at y = 18: the cells are 19 and
    // 20, and the school starts just above the floor of the first.
    for i in 0..5 {
        animals.spawn(Species::Fish, (-3.5 - i as f32 * 0.6, 19.2, 0.5)).expect("fish");
    }
    let mut t = 0.0f32;
    for tick in 0..3000 {
        t += 0.05;
        let walker = (0.5 + (t * 0.7).sin() * 2.0, 20.0, (t * 0.3).sin() * 10.0);
        animals.step(&world, &player(walker), 0.05, NOON);
        for fish in fish_in(&animals) {
            assert!(
                in_water(&world, primitive_shared::geometry::wide(fish.at()), fish.species),
                "tick {tick}: a fish is out of the water at {:?}",
                fish.at()
            );
        }
    }
    assert_eq!(fish_in(&animals).len(), 5, "a fish died in its own water");
}

#[test]
fn a_fish_that_sees_a_swimmer_leaves_and_its_school_goes_with_it() {
    let world = coast(40, 9);
    let mut animals = Animals::seeded(313);
    let school: Vec<EntityId> = (0..4)
        .map(|i| animals.spawn(Species::Fish, (-20.5 + i as f32 * 0.7, 15.5, 0.5)).expect("fish"))
        .collect();
    // Settle, with nobody near.
    for _ in 0..40 {
        animals.step(&world, &player((30.5, 21.0, 30.5)), 0.05, NOON);
    }
    let middle = |animals: &Animals| {
        let fish = fish_in(animals);
        let n = fish.len() as f32;
        (fish.iter().map(|f| f.at().0).sum::<f32>() / n, fish.iter().map(|f| f.at().2).sum::<f32>() / n)
    };
    let before = middle(&animals);
    // A swimmer two blocks off the first fish, level with it.
    let swimmer = (before.0 + 2.0, 14.6, before.1);
    // Counted over the whole run rather than read at the end: a fish
    // that bolted in the first second is six blocks off by the last
    // tick, has thought again, and is drifting back to its school --
    // which is the behaviour, and a check of the last tick alone
    // reported it as a fish that never ran.
    let mut bolted = std::collections::HashSet::new();
    for _ in 0..40 {
        animals.step(&world, &player(swimmer), 0.05, NOON);
        for id in &school {
            if animals.find(*id).is_some_and(|f| f.mind == Mind::Flee) {
                bolted.insert(*id);
            }
        }
    }
    let fled = bolted.len();
    assert!(fled >= 3, "only {fled} of a school of four bolted from a swimmer beside it");
    let after = middle(&animals);
    let (d0, d1) = (
        ((before.0 - swimmer.0).powi(2) + (before.1 - swimmer.2).powi(2)).sqrt(),
        ((after.0 - swimmer.0).powi(2) + (after.1 - swimmer.2).powi(2)).sqrt(),
    );
    assert!(d1 > d0 + 2.0, "the school is {d1:.1} from the swimmer, having been {d0:.1}");
}

#[test]
fn a_fish_left_on_dry_land_dies_of_it() {
    let world = meadow(12);
    let mut animals = Animals::seeded(317);
    let id = animals.spawn(Species::Fish, (0.5, 21.0, 0.5)).expect("fish");
    let limit = ((crate::logic::survival::BREATH_SECONDS + 5.0) / 0.05) as usize;
    for _ in 0..limit {
        animals.step(&world, &player((4.5, 21.0, 0.5)), 0.05, NOON);
        if animals.find(id).is_none() {
            return;
        }
    }
    panic!("a fish lay on a meadow for {} seconds and lived", limit as f32 * 0.05);
}

#[test]
fn the_sea_keeps_its_own_count_and_leaves_the_land_its_three() {
    use primitive_shared::worldgen::Biome;
    let world = coast(SPAWN_MAX as i32 + GROUP_SPREAD as i32 + 4, 9);
    world.set_biome(Some(Biome::Ocean));
    let mut animals = Animals::seeded(331);
    let players = player((0.5, 21.0, 0.5));
    for _ in 0..800 {
        animals.populate(&world, &players, false);
        animals.populate_water(&world, &players);
    }
    let (land, sea): (Vec<&Animal>, Vec<&Animal>) = animals.animals.iter().partition(|a| !a.species.swims());
    assert!(!land.is_empty() && !sea.is_empty(), "{} on land and {} in the sea", land.len(), sea.len());
    // The land's allowance decides whether a group may start, and the
    // group then arrives whole (`animals::MAX_GROUP`).
    assert!(
        land.len() < MAX_ANIMALS_PER_PLAYER + primitive_shared::animals::MAX_GROUP,
        "{} animals on land for one player",
        land.len()
    );
    assert!(sea.len() <= MAX_FISH_PER_PLAYER, "{} fish for one player", sea.len());
    // ...and a full sea did not stop the land filling, which is the
    // reason there are two counts.
    assert!(land.len() >= MAX_ANIMALS_PER_PLAYER, "the fish took the meadow's allowance");
}

#[test]
fn a_fish_out_of_sight_is_forgotten_before_a_deer_at_the_same_distance() {
    let mut animals = Animals::seeded(337);
    let far = (FISH_DESPAWN_DISTANCE + DESPAWN_DISTANCE) * 0.5;
    let fish = animals.spawn(Species::Fish, (-far, 15.5, 0.5)).expect("fish");
    let deer = animals.spawn(Species::Deer, (0.5 + far, 21.0, 0.5)).expect("deer");
    animals.forget_the_distant(&player((0.5, 21.0, 0.5)));
    assert!(animals.find(fish).is_none(), "a fish {far} blocks off is still simulated");
    assert!(animals.find(deer).is_some(), "a deer {far} blocks off was forgotten");
}

#[test]
#[ignore = "a measurement, not an assertion -- see logic::animals's module doc"]
fn herd_of_a_hundred_and_twenty_animals_ticking() {
    herd_benchmark("provoked, next to a player", (0.5, 21.0, 0.5));
}

#[test]
#[ignore = "a measurement, not an assertion -- see logic::animals's module doc"]
fn herd_of_a_hundred_and_twenty_animals_grazing_unwatched() {
    // The common case a server actually spends most of its time in:
    // a full field, nobody provoked, nobody fleeing, a player only
    // close enough to keep the herd from being despawned. This is
    // the scenario `survey`'s per-tick full neighbour scan was
    // computing and throwing away nineteen ticks out of twenty --
    // see the doc comment on `survey`.
    herd_benchmark("calm, player at the edge of despawn range", (0.5, 21.0, 55.0));
}

// ---- the senses ----

/// A figure for the pure perception tests: a person moving at `speed`,
/// in the open, by day, standing, whole.
fn figure_at(at: (f32, f32, f32), speed: f32) -> Figure {
    let gait = Gait::of_speed(speed);
    Figure { who: 1, at, loudness: gait.loudness(), visibility: gait.visibility(), facing: None, wounded: false, asleep: false, held: None, reek: 1.0, mounted: false }
}

/// The furthest a person moving at `speed` is noticed by one of these,
/// on open ground by day in still air, straight ahead of it or straight
/// behind: stepping in a quarter of a block at a time from far off.
fn noticed_at(species: Species, speed: f32, behind: bool, sure: bool) -> f32 {
    let world = meadow(50);
    let mut animals = Animals::seeded(1);
    let id = animals.spawn(species, (0.5, 21.0, 0.5)).expect("spawned");
    animals.face_for_test(id, if behind { std::f32::consts::PI } else { 0.0 });
    let animal = animals.find(id).expect("alive");
    let mut distance = 45.0;
    while distance > 0.0 {
        let mut rays = u32::MAX;
        let seen = perceive(&world, animal, &figure_at((0.5 + distance, 21.0, 0.5), speed), (0.0, 0.0), 1.0, &mut rays);
        if seen == Perception::Sure || (!sure && seen == Perception::Maybe) {
            return distance;
        }
        distance -= 0.25;
    }
    0.0
}

/// A walled room nine blocks across, on the meadow, open to the sky.
fn storeroom() -> TestWorld {
    let world = meadow(30);
    for i in -5..=5 {
        for y in 21..=22 {
            for (x, z) in [(i, -5), (i, 5), (-5, i), (5, i)] {
                world.put(x, y, z, BLOCK_STONE);
            }
        }
    }
    world
}

/// The share of ticks this species, alone in `storeroom`, spends with
/// a wall beside it.
fn time_by_the_wall(species: Species, seed: u64) -> f32 {
    let world = storeroom();
    let mut animals = Animals::seeded(seed);
    let id = animals.spawn(species, (0.5, 21.0, 0.5)).expect("spawned");
    let (mut beside, ticks) = (0, 3600);
    // Somebody in the world, or there is nobody for it to exist
    // near; far enough off and behind stone that it never knows.
    let away = player((0.5, 21.0, -26.0));
    for _ in 0..ticks {
        animals.step(&world, &away, 0.05, NOON);
        let at = animals.find(id).expect("alive").at();
        assert!(at.0.abs() < 5.0 && at.2.abs() < 5.0, "it got out of a closed room");
        beside += usize::from(walls_beside(&world, at).iter().any(|&w| w));
    }
    beside as f32 / ticks as f32
}

#[test]
fn a_rat_in_a_room_spends_most_of_its_time_against_a_wall() {
    // A cell by the wall is 32 of the room's 81, so an animal that
    // went anywhere at random would be there about two fifths of the
    // time. The hare is the check that the room is not simply small.
    for seed in [1, 2, 3] {
        let rat = time_by_the_wall(Species::Rat, seed);
        let hare = time_by_the_wall(Species::Hare, seed);
        assert!(rat > 0.75, "seed {seed}: a rat was by a wall only {:.0}% of the time", rat * 100.0);
        assert!(rat > hare, "seed {seed}: a rat hugged the wall no more than a hare ({rat:.2} vs {hare:.2})");
    }
}

#[test]
fn a_rat_notices_a_still_person_nearer_than_a_hare_and_has_a_blind_side() {
    // It used to be nine blocks either way: scent alone, with no front
    // and no back. See `Species::nose` on the rat.
    let front = noticed_at(Species::Rat, 0.0, false, false);
    let back = noticed_at(Species::Rat, 0.0, true, false);
    assert!(back < front, "a rat knew a person behind it as well as one in front ({back} vs {front})");
    assert!(front <= noticed_at(Species::Hare, 0.0, false, false), "a rat sees further than a hare");
    assert!(front < primitive_shared::combat::SPEAR_REACH, "a rat bolts before a spear can reach it ({front})");
}

#[test]
fn a_running_player_is_noticed_at_more_than_twice_the_distance_of_a_creeping_one() {
    // **The stalk, as a number.** It used to be a radius: a deer knew a
    // sprinter and a creeper at the same twelve blocks. Checked on every
    // animal that walks, facing the person and with its back to them --
    // and through the simulation for the deer, with a person really
    // running round it and really creeping, so the gait is the one the
    // server reads off positions and not one a test handed in.
    for &species in Species::ALL.iter().filter(|s| !s.swims()) {
        for behind in [false, true] {
            let running = noticed_at(species, NOMINAL_SPRINT_SPEED_FOR_TESTS, behind, false);
            let creeping = noticed_at(species, 1.5, behind, false);
            assert!(
                running > creeping * 2.0,
                "a {} {} notices a sprinter at {running} and a creeper at {creeping}",
                species.name(),
                if behind { "facing away" } else { "facing the person" }
            );
        }
    }

    let first_noticed = |speed: f32| -> f32 {
        let world = meadow(50);
        let mut best = 0.0f32;
        for distance in (4..=30).rev() {
            let distance = distance as f32;
            let mut animals = Animals::seeded(3);
            let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
            let mut noticed = false;
            for tick in 0..60 {
                // Round the deer at `distance`, at `speed`, so the range
                // stays put while the feet move.
                let angle = tick as f32 * 0.05 * speed / distance;
                let at = (0.5 + distance * angle.cos(), 21.0, 0.5 + distance * angle.sin());
                animals.step(&world, &player(at), 0.05, NOON);
                noticed |= matches!(animals.find(id).expect("alive").mind, Mind::Flee | Mind::Watch);
            }
            if noticed {
                best = distance;
                break;
            }
        }
        best
    };
    let (running, creeping) = (first_noticed(NOMINAL_SPRINT_SPEED_FOR_TESTS), first_noticed(1.5));
    assert!(
        running > creeping * 2.0,
        "in the meadow a deer noticed a sprinter at {running} blocks and a creeper at {creeping}"
    );
}

/// A sprint, for the tests: the shared crate's figure.
const NOMINAL_SPRINT_SPEED_FOR_TESTS: f32 = primitive_shared::animals::NOMINAL_SPRINT_SPEED;

#[test]
fn cover_and_darkness_shorten_sight_and_a_torch_undoes_the_dark() {
    let world = meadow(40);
    let mut animals = Animals::seeded(2);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    animals.face_for_test(id, 0.0);
    let still = (0.5 + 6.0, 21.0, 0.5);
    let players = player(still);
    let visibility = |animals: &mut Animals, world: &TestWorld, night: bool| {
        animals.figures(world, &players, 0.05, night)[0].visibility
    };
    let open_day = visibility(&mut animals, &world, false);
    let open_night = visibility(&mut animals, &world, true);
    world.put(6, 21, 0, primitive_shared::types::BLOCK_TALL_GRASS);
    let grass_day = visibility(&mut animals, &world, false);
    world.put(6, 21, 0, BLOCK_AIR);
    animals.carrying_fire(vec![1]);
    let torch_night = visibility(&mut animals, &world, true);
    world.put(6, 21, 0, primitive_shared::types::BLOCK_TALL_GRASS);
    assert!(open_night < open_day * 0.6, "the dark hid nothing: {open_night} against {open_day}");
    assert!(grass_day < open_day * 0.6, "tall grass hid nothing: {grass_day} against {open_day}");
    assert!(torch_night > open_night * 2.0, "a torch in the dark is not the brightest thing there");
    // ...and a still figure in the grass six blocks off, by day, is one a
    // deer does not see, where one on bare ground at the same place is.
    let deer = animals.find(id).expect("alive");
    let mut rays = u32::MAX;
    let hidden = Figure { visibility: grass_day, ..figure_at(still, 0.0) };
    let plain = Figure { visibility: open_day, ..figure_at(still, 0.0) };
    assert_eq!(perceive(&world, deer, &plain, (0.0, 0.0), 1.0, &mut rays), Perception::Sure);
    assert_ne!(perceive(&world, deer, &hidden, (0.0, 0.0), 1.0, &mut rays), Perception::Sure);
}

#[test]
fn a_hunter_who_comes_from_downwind_gets_nearer_than_one_who_comes_upwind() {
    // **The wind, as a decision.** The same creep through the same grass
    // toward the same deer, from its tail: with the wind blowing from the
    // hunter to the deer the scent arrives long before the hunter does,
    // and with the wind at the hunter's face it does not arrive at all.
    let approach = |wind: (f32, f32)| -> f32 {
        let world = meadow(50);
        for z in -3..=3 {
            for x in -45..=45 {
                world.put(x, 21, z, primitive_shared::types::BLOCK_TALL_GRASS);
            }
        }
        let mut animals = Animals::seeded(12);
        animals.feel_wind(wind);
        let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
        let mut distance = 30.0f32;
        while distance > 1.0 {
            // Tail to the hunter, every tick: this is about the nose and the
            // ears, and a deer that turned to look would be about the eyes.
            animals.face_for_test(id, 0.0);
            if let Some(deer) = animals.find_mut_for_test(id) {
                deer.position = (0.5, 21.0, 0.5);
                deer.next_thought = deer.next_thought.min(0.5);
            }
            animals.step(&world, &player((0.5 - distance, 21.0, 0.5)), 0.05, NOON);
            if matches!(animals.find(id).expect("alive").mind, Mind::Flee | Mind::Watch) {
                return distance;
            }
            distance -= 1.5 * 0.05;
        }
        0.0
    };
    // Blowing +x: from the hunter (at -x) to the deer.
    let downwind = approach((0.6, 0.0));
    let upwind = approach((-0.6, 0.0));
    assert!(
        downwind > upwind * 2.0,
        "with the wind behind the hunter the deer knew at {downwind:.1} blocks, into it at {upwind:.1}"
    );
}

#[test]
fn a_deer_winds_a_hunter_in_a_tarred_coat_from_further_off_than_one_in_leather() {
    // The same downwind creep as above, once in plain leather and once in
    // the tarred coat that keeps the rain out (`equipment::reek`).
    let approach = |reek: f32| -> f32 {
        let world = meadow(50);
        for z in -3..=3 {
            for x in -45..=45 {
                world.put(x, 21, z, primitive_shared::types::BLOCK_TALL_GRASS);
            }
        }
        let mut animals = Animals::seeded(12);
        animals.feel_wind((0.6, 0.0));
        let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
        let mut distance = 45.0f32;
        while distance > 1.0 {
            animals.face_for_test(id, 0.0);
            if let Some(deer) = animals.find_mut_for_test(id) {
                deer.position = (0.5, 21.0, 0.5);
                deer.next_thought = deer.next_thought.min(0.5);
            }
            animals.player_signs(vec![PlayerSign {
                who: 1,
                facing: 0.0,
                working: false,
                airborne: false,
                low: false,
                wounded: false,
                asleep: false,
                held: None,
                reek,
            }]);
            animals.step(&world, &player((0.5 - distance, 21.0, 0.5)), 0.05, NOON);
            if matches!(animals.find(id).expect("alive").mind, Mind::Flee | Mind::Watch) {
                return distance;
            }
            distance -= 1.5 * 0.05;
        }
        0.0
    };
    let leather = approach(1.0);
    let tarred = approach(primitive_shared::equipment::TAR_REEK);
    assert!(
        tarred > leather * 1.3,
        "the deer knew the tarred coat at {tarred:.1} blocks and the leather at {leather:.1}"
    );
}

#[test]
fn a_herd_member_that_could_not_see_or_hear_the_player_bolts_when_one_that_could_does() {
    // The second deer is behind a wall of stone from the player and too
    // far off to smell or hear a person standing still -- and it goes
    // anyway, because it hears the first one go.
    let world = meadow(60);
    for z in -6..=6 {
        for y in 21..=24 {
            world.put(6, y, z, BLOCK_STONE);
        }
    }
    let mut animals = Animals::seeded(14);
    let near = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    let hidden = animals.spawn(Species::Deer, (9.5, 21.0, 0.5)).expect("deer");
    animals.face_for_test(near, std::f32::consts::PI);
    let who = (-5.0, 21.0, 0.5);
    {
        let far = animals.find(hidden).expect("alive");
        assert!(!sees(&world, far, player_eye(who)), "the wall does not hide the player");
        let figure = figure_at(who, 0.0);
        let mut rays = u32::MAX;
        assert_eq!(perceive(&world, far, &figure, (0.0, 0.0), 1.0, &mut rays), Perception::Nothing);
    }
    let mut bolted = false;
    for _ in 0..80 {
        animals.step(&world, &player(who), 0.05, NOON);
        if animals.find(hidden).expect("alive").mind == Mind::Flee {
            bolted = true;
            break;
        }
    }
    assert!(bolted, "the deer behind the wall grazed on while its herd ran");
}

#[test]
fn a_deer_that_hears_something_far_off_lifts_its_head_before_it_runs() {
    // The stalker's warning: a walk heard from the edge of its hearing is a
    // maybe, and a maybe is a look -- `Mind::Watch`, facing the sound.
    let world = meadow(40);
    let mut animals = Animals::seeded(15);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    animals.face_for_test(id, 0.0);
    // It does not think again until the walker's gait has been read.
    animals.find_mut_for_test(id).expect("deer").next_thought = 1.0;
    // Behind it, at the far edge of its hearing for a walk, walking to and
    // fro across its tail -- inside the blind wedge the whole way.
    let distance = Species::Deer.hearing() * 0.85;
    let mut watched = false;
    for tick in 0..60 {
        let t = tick as f32 * 0.05 * 4.3;
        let across = if (t / 10.0) as i32 % 2 == 0 { t % 10.0 - 5.0 } else { 5.0 - t % 10.0 };
        let at = (0.5 - distance, 21.0, 0.5 + across);
        animals.step(&world, &player(at), 0.05, NOON);
        let deer = animals.find(id).expect("alive");
        if deer.mind == Mind::Flee && !watched {
            panic!("it bolted from a maybe without looking up first");
        }
        watched |= deer.mind == Mind::Watch;
    }
    assert!(watched, "it never lifted its head at a walker {distance:.1} blocks behind it");
}

#[test]
fn a_deer_flees_round_a_wall_rather_than_into_it() {
    // A wall across its line of escape with a gap at one end only: the
    // way out is along the wall to the open end, and a deer that took the
    // first open swerve went into the closed corner and stood there.
    let world = meadow(40);
    for z in -12..=6 {
        for y in 21..=23 {
            world.put(12, y, z, BLOCK_STONE);
        }
    }
    // ...and the closed end turned back toward the player, making a
    // pocket.
    for x in 6..=12 {
        for y in 21..=23 {
            world.put(x, y, -12, BLOCK_STONE);
        }
    }
    let mut animals = Animals::seeded(16);
    let id = animals.spawn(Species::Deer, (9.5, 21.0, -3.5)).expect("deer");
    let mut stuck = 0;
    let mut longest_stuck = 0;
    let mut escaped = false;
    for tick in 0..240 {
        // The player walks after it.
        let at = animals.find(id).expect("alive").at();
        let hunter = (at.0 - 5.0, 21.0, at.2);
        animals.step(&world, &player(hunter), 0.05, NOON);
        let deer = animals.find(id).expect("alive");
        let speed = deer.velocity.0.hypot(deer.velocity.2);
        if deer.mind == Mind::Flee && speed < 0.5 && tick > 10 {
            stuck += 1;
            longest_stuck = longest_stuck.max(stuck);
        } else {
            stuck = 0;
        }
        if deer.at().0 > 13.0 {
            escaped = true;
            break;
        }
    }
    assert!(escaped, "the deer never got round the wall: {:?}", animals.find(id).expect("alive").at());
    assert!(longest_stuck < 20, "it stood against the wall for {} ticks", longest_stuck);
}

#[test]
fn a_herd_follows_its_leader_rather_than_milling_about_its_middle() {
    // The leader is walked off across the meadow; the herd goes with it.
    let world = meadow(60);
    let mut animals = Animals::seeded(17);
    let leader = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    let followers: Vec<EntityId> = [(3.5, 1.0), (1.5, 4.0), (-2.5, 2.5)]
        .iter()
        .map(|&(x, z)| animals.spawn(Species::Deer, (x, 21.0, z)).expect("deer"))
        .collect();
    let far = player((0.5, 21.0, 58.0));
    for _ in 0..600 {
        if let Some(deer) = animals.find_mut_for_test(leader) {
            // It has decided to go east, and nothing changes its mind.
            deer.mind = Mind::Wander;
            deer.wants_yaw = 0.0;
            deer.next_thought = 1.0;
        }
        animals.step(&world, &far, 0.05, NOON);
    }
    let front = animals.find(leader).expect("alive").at();
    assert!(front.0 > 20.0, "the leader did not get anywhere: {front:?}");
    for id in followers {
        let at = animals.find(id).expect("alive").at();
        assert!(
            apart(at, front) < HERD_FOLLOW * 3.0,
            "a follower was left {:.1} blocks behind at {at:?}",
            apart(at, front)
        );
        assert!(apart(at, front) > PERSONAL_SPACE * 0.5, "a follower is standing in its leader");
    }
}

#[test]
fn wolves_of_one_pack_stay_within_sixteen_blocks_of_each_other() {
    let world = meadow(60);
    let mut animals = Animals::seeded(18);
    let pack: Vec<EntityId> = (0..5)
        .map(|i| animals.spawn(Species::Wolf, (i as f32 * 2.0, 21.0, (i % 2) as f32 * 3.0)).expect("wolf"))
        .collect();
    for &id in &pack {
        // Fed, so this is about the pack and not about a hunt.
        animals.find_mut_for_test(id).expect("wolf").fed_for = 10_000.0;
    }
    let far = player((0.5, 21.0, 58.0));
    let mut widest = 0.0f32;
    for tick in 0..2400 {
        animals.step(&world, &far, 0.05, NOON);
        if tick < 200 {
            continue;
        }
        for &a in &pack {
            for &b in &pack {
                widest = widest.max(apart(animals.find(a).expect("alive").at(), animals.find(b).expect("alive").at()));
            }
        }
    }
    assert!(widest <= 16.0, "two wolves of one pack were {widest:.1} blocks apart");
}

#[test]
fn a_pack_comes_at_a_person_who_turns_their_back_and_waits_on_one_who_does_not() {
    let charged_within = |facing: f32| -> Option<usize> {
        let world = meadow(50);
        let mut animals = Animals::seeded(19);
        // Nine or ten blocks off: inside what a wolf sees and smells of a
        // person standing still, and past the six it comes from anyway.
        let pack: Vec<EntityId> = [(-8.5, -1.5), (-9.0, 1.5), (-9.5, 0.0)]
            .iter()
            .map(|&(x, z)| animals.spawn(Species::Wolf, (x, 21.0, z)).expect("wolf"))
            .collect();
        for &id in &pack {
            animals.face_for_test(id, 0.0);
        }
        for tick in 0..40 {
            animals.player_signs(vec![PlayerSign {
                who: 1,
                facing,
                working: false,
                airborne: false,
                low: false,
                wounded: false,
                asleep: false,
                held: None,
                reek: 1.0,
            }]);
            animals.step(&world, &player((0.5, 21.0, 0.5)), 0.05, NOON);
            if pack.iter().any(|&id| animals.find(id).expect("alive").mind == Mind::Charge) {
                return Some(tick);
            }
        }
        None
    };
    // Facing the pack (it is at -x) it walks its ring; back to it, it comes.
    assert!(charged_within(std::f32::consts::PI).is_none(), "a pack charged somebody looking straight at it");
    assert!(charged_within(0.0).is_some(), "a pack at ten blocks let somebody stand with their back to it");
}

#[test]
fn a_lone_wolf_does_not_wait_for_company_when_the_person_is_bleeding() {
    let world = meadow(60);
    let mut animals = Animals::seeded(20);
    let id = animals.spawn(Species::Wolf, (4.0, 21.0, 0.5)).expect("wolf");
    let mut charged = false;
    for _ in 0..200 {
        animals.player_signs(vec![PlayerSign { who: 1, facing: 0.0, working: false, airborne: false, low: false, wounded: true, asleep: false, held: None, reek: 1.0 }]);
        animals.step(&world, &player((1.0, 21.0, 0.5)), 0.05, NOON);
        charged |= animals.find(id).expect("alive").mind == Mind::Charge;
    }
    assert!(charged, "one wolf watched a wounded person and did nothing");
}

#[test]
fn a_bear_comes_at_somebody_on_its_ground_and_goes_home_past_the_edge_of_it() {
    let world = meadow(60);
    let mut animals = Animals::seeded(21);
    let id = animals.spawn(Species::Bear, (0.5, 21.0, 0.5)).expect("bear");
    // Inside its ground, outside the distance anything else would charge
    // from.
    let trespasser = player((7.5, 21.0, 0.5));
    assert!(7.0 > Species::Bear.provoke_range());
    let mut charged = false;
    for _ in 0..120 {
        animals.step(&world, &trespasser, 0.05, NOON);
        charged |= animals.find(id).expect("alive").mind == Mind::Charge;
    }
    assert!(charged, "a bear let somebody stand on its ground");

    // Now it is far from its den, angry, after somebody further off still.
    {
        let bear = animals.find_mut_for_test(id).expect("bear");
        bear.position = (f64::from(TERRITORY_LEASH + 6.0), 21.0, 0.5);
        bear.angry_for = 30.0;
        bear.next_thought = 0.0;
    }
    let before = apart(animals.find(id).expect("alive").at(), (0.5, 21.0, 0.5));
    for _ in 0..100 {
        animals.step(&world, &player((TERRITORY_LEASH + 12.0, 21.0, 0.5)), 0.05, NOON);
    }
    let after = apart(animals.find(id).expect("alive").at(), (0.5, 21.0, 0.5));
    assert!(after < before - 2.0, "a bear past the edge of its ground kept going: {before:.1} -> {after:.1}");
}

#[test]
fn a_lion_has_a_range_and_walks_back_into_it() {
    // **A lion keeps ground the way a bear does**, and that is what gives
    // the savanna places in it: a waterhole is somewhere you can cross at
    // one hour and not at another, and a player who walked into a pride's
    // range can walk back out of it the way they came. See
    // `Species::keeps_territory`, where the boar's case is argued and
    // turned down.
    //
    // The savanna, not a meadow: a lion is spawned wherever it is put,
    // but its den is where it was first found (`Animals::spawn`), and the
    // ground under it has to be somewhere a lion can stand.
    let world = meadow(80);
    let mut animals = Animals::seeded(23);
    let id = animals.spawn(Species::Lion, (0.5, 21.0, 0.5)).expect("lion");
    assert_eq!(
        animals.find(id).expect("alive").home,
        Some((0.5, 0.5)),
        "a lion was given no den to keep"
    );
    // Dragged out past the leash, angry, with somebody further off still:
    // it gives up and goes home rather than following.
    {
        let lion = animals.find_mut_for_test(id).expect("lion");
        lion.position = (f64::from(TERRITORY_LEASH + 6.0), 21.0, 0.5);
        lion.angry_for = 30.0;
        lion.next_thought = 0.0;
    }
    let before = apart(animals.find(id).expect("alive").at(), (0.5, 21.0, 0.5));
    for _ in 0..200 {
        animals.step(&world, &player((TERRITORY_LEASH + 14.0, 21.0, 0.5)), 0.05, NOON);
    }
    let after = apart(animals.find(id).expect("alive").at(), (0.5, 21.0, 0.5));
    assert!(
        after < before - 2.0,
        "a lion past the edge of its range kept after them: {before:.1} -> {after:.1}"
    );
}

#[test]
fn a_bird_in_flight_never_jerks_pivots_or_falls() {
    // **"They fly like FPV drones, and sometimes they just fall."** A
    // covey flushed again and again by somebody walking round it, and a
    // gull working a shore, sampled every tick in the air: the sideways
    // and along-track pull is bounded, the turn rate is bounded, the climb
    // and the sink are bounded, and the vertical speed never changes at
    // anything like gravity -- which is what falling is.
    let check = |world: &TestWorld, animals: &mut Animals, ids: &[EntityId], walker: &dyn Fn(usize) -> (f32, f32, f32), ticks: usize| -> usize {
        const DT: f32 = 0.05;
        let mut last: Vec<Option<(Animal2, bool)>> = vec![None; ids.len()];
        let mut airborne_ticks = 0;
        for tick in 0..ticks {
            animals.step(world, &player(walker(tick)), DT, NOON);
            for (i, &id) in ids.iter().enumerate() {
                let Some(bird) = animals.find(id) else { continue };
                let now = Animal2 { v: bird.velocity, yaw: bird.yaw };
                let up = !bird.on_ground && !in_liquid(world, primitive_shared::geometry::wide(bird.at()), bird.species) && bird.dive_for <= 0.0;
                if let Some((before, was_up)) = last[i] {
                    if up && was_up {
                        airborne_ticks += 1;
                        let dv = (now.v.0 - before.v.0).hypot(now.v.2 - before.v.2) / DT;
                        // A wing's pull and a bank's, at most: a flush pulls
                        // as hard as the take-off run (`TAKE_OFF_ACCEL`).
                        let most = TAKE_OFF_ACCEL.max(WING_ACCEL) + AIR_TURN_ACCEL + 0.5;
                        assert!(dv <= most, "tick {tick}: a {} changed its speed across at {dv:.1} blocks/s2", bird.species.name());
                        let turn = swing(before.yaw, now.yaw).abs() / DT;
                        assert!(turn <= AIR_TURN_MOST + 0.05, "tick {tick}: a {} turned at {turn:.2} rad/s in the air", bird.species.name());
                        assert!(now.v.1.abs() <= FLIGHT_SPEED + 1e-3, "tick {tick}: vertical speed {:.2}", now.v.1);
                        // Down never at more than a wing lets it (falling is
                        // gravity's twenty-two); up as hard as a flush bursts
                        // (`FLUSH_ACCEL`).
                        let dvy = (now.v.1 - before.v.1) / DT;
                        assert!(
                            -dvy <= LIFT_ACCEL + 0.5 && dvy <= FLUSH_ACCEL + 0.5,
                            "tick {tick}: a {} changed its climb at {dvy:.1} blocks/s2 -- gravity is {GRAVITY}",
                            bird.species.name()
                        );
                    }
                }
                last[i] = Some((now, up));
            }
        }
        airborne_ticks
    };

    let world = wood(40);
    let mut animals = Animals::seeded(22);
    let covey: Vec<EntityId> = (0..3)
        .map(|i| animals.spawn(Species::Fowl, (i as f32 * 1.5, 21.0, 0.5)).expect("bird"))
        .collect();
    // Round and round the covey at a walk, twelve blocks out, stepping in
    // through it every so often.
    let walker = |tick: usize| {
        let t = tick as f32 * 0.05;
        let radius = if (t as usize / 8).is_multiple_of(2) { 12.0 } else { 3.0 };
        (radius * (t * 4.3 / 12.0).cos(), 21.0, radius * (t * 4.3 / 12.0).sin())
    };
    let flown = check(&world, &mut animals, &covey, &walker, 2400);
    assert!(flown > 100, "the covey was only in the air for {flown} ticks");

    let shore_world = shore(40);
    let mut gulls = Animals::seeded(23);
    let gull = gulls.spawn(Species::Gull, (10.5, 30.0, 0.5)).expect("gull");
    {
        let bird = gulls.find_mut_for_test(gull).expect("gull");
        bird.home = Some((10.0, 0.0));
        bird.mind = Mind::Soar;
        bird.bound_for = Some((10.0, 0.0));
    }
    let nobody = |_| (-30.0, 21.0, 60.0);
    let soared = check(&shore_world, &mut gulls, &[gull], &nobody, 2400);
    assert!(soared > 500, "the gull was only in the air for {soared} ticks");
}

#[test]
fn no_bird_ends_up_inside_a_block_over_five_simulated_minutes() {
    // **The promise everything above is allowed to move within.** The
    // climb-and-glide, the slope's lift, the traded speed and the weave
    // all push a bird off the line it used to fly, and every one of them
    // is a new way to end up inside a crown or under the sand. Five
    // minutes of each, at every tick, for the two species that fly --
    // and with the ground deliberately made of the things they fly into:
    // a wood for the covey, a cliff and a sea stack for the gull.
    let check = |world: &TestWorld, animals: &mut Animals, ids: &[EntityId], walker: &dyn Fn(usize) -> (f32, f32, f32)| {
        let mut aloft = 0;
        for tick in 0..6000 {
            animals.step(world, &player(walker(tick)), 0.05, NOON);
            for &id in ids {
                let Some(bird) = animals.find(id) else { continue };
                assert!(
                    fits(world, primitive_shared::geometry::wide(bird.at()), bird.species),
                    "tick {tick}: a {} is inside a block at {:?}",
                    bird.species.name(),
                    bird.at()
                );
                if !bird.on_ground {
                    aloft += 1;
                }
            }
        }
        aloft
    };

    let wood = wood(40);
    let mut animals = Animals::seeded(91);
    let covey: Vec<EntityId> = (0..3)
        .map(|i| animals.spawn(Species::Fowl, (i as f32 * 1.5, 21.0, 0.5)).expect("bird"))
        .collect();
    // Walked round and through, so the covey is flushed again and again
    // and spends the five minutes crossing the trees rather than sitting.
    let walker = |tick: usize| {
        let t = tick as f32 * 0.05;
        let radius = if (t as usize / 8).is_multiple_of(2) { 12.0 } else { 3.0 };
        (radius * (t * 0.36).cos(), 21.0, radius * (t * 0.36).sin())
    };
    let flown = check(&wood, &mut animals, &covey, &walker);
    assert!(flown > 300, "the covey was only off the ground for {flown} bird-ticks");

    let shore = shore(40);
    for z in -40..=40 {
        for x in -12..=-10 {
            for y in 21..33 {
                shore.put(x, y, z, BLOCK_STONE);
            }
        }
    }
    for x in 6..9 {
        for z in -2..2 {
            for y in 15..34 {
                shore.put(x, y, z, BLOCK_STONE);
            }
        }
    }
    let mut gulls = Animals::seeded(92);
    let flock: Vec<EntityId> = (0..3)
        .map(|i| gulls.spawn(Species::Gull, (-3.5 + i as f32, 21.0, 0.5)).expect("a gull"))
        .collect();
    for &id in &flock {
        gulls.find_mut_for_test(id).expect("gull").home = Some((0.0, 0.0));
    }
    let nobody = |_: usize| (-30.0, 21.0, 60.0);
    let soared = check(&shore, &mut gulls, &flock, &nobody);
    assert!(soared > 3000, "the flock was only off the ground for {soared} bird-ticks");
}

#[test]
fn a_flock_of_gulls_keeps_a_loose_formation() {
    // **Together, and not in a line.** Two failures are being held off at
    // once and they pull opposite ways: a flock whose birds each keep
    // their own circle over their own patch drifts apart until it is six
    // gulls who happen to share a beach, and a flock that all aims at one
    // point is a heap of boxes in the same cubic metre. What is wanted is
    // the middle -- they share a centre (`seabird`) and no two of them
    // share a line, because each flies its own radius and its own hand
    // (`circling`).
    let world = shore(40);
    let mut animals = Animals::seeded(93);
    let flock: Vec<EntityId> = (0..5)
        .map(|i| animals.spawn(Species::Gull, (-4.5 + i as f32 * 1.5, 21.0, 0.5)).expect("a gull"))
        .collect();
    for &id in &flock {
        let gull = animals.find_mut_for_test(id).expect("gull");
        gull.home = Some((0.0, 0.0));
        gull.mind = Mind::Soar;
        gull.bound_for = Some((0.0, 0.0));
    }
    let nobody = player((-30.0, 21.0, 60.0));
    let (mut widest, mut closest) = (0.0f32, f32::MAX);
    // The mean gap over the first minute and over the last, which is the
    // question "is it still a flock": a flock that is quietly dispersing
    // passes every instant and fails this.
    let (mut early, mut early_n, mut late, mut late_n) = (0.0f32, 0u32, 0.0f32, 0u32);
    let mut headings_spread = 0.0f32;
    for tick in 0..3600 {
        animals.step(&world, &nobody, 0.05, NOON);
        if tick % 20 != 0 {
            continue;
        }
        let birds: Vec<(f32, f32, f32)> = flock
            .iter()
            .filter_map(|&id| animals.find(id))
            .map(|gull| (gull.at().0, gull.at().2, gull.yaw))
            .collect();
        assert_eq!(birds.len(), flock.len(), "tick {tick}: the flock lost a bird");
        for (i, a) in birds.iter().enumerate() {
            for b in &birds[i + 1..] {
                let gap = (a.0 - b.0).hypot(a.1 - b.1);
                widest = widest.max(gap);
                closest = closest.min(gap);
                if tick < 1200 {
                    early += gap;
                    early_n += 1;
                } else if tick >= 2400 {
                    late += gap;
                    late_n += 1;
                }
            }
        }
        // How spread the headings are: the length of the mean facing is
        // one when every bird points the same way and nought when they
        // are all round the compass.
        let (sx, sz) = birds.iter().fold((0.0, 0.0), |(sx, sz), b| (sx + b.2.cos(), sz + b.2.sin()));
        headings_spread = headings_spread.max(1.0 - (sx / 5.0f32).hypot(sz / 5.0));
    }
    let (early, late) = (early / early_n as f32, late / late_n as f32);
    println!(
        "flock of five: widest {widest:.1}, closest {closest:.2}, mean gap {early:.1} -> {late:.1}, heading spread {headings_spread:.2}"
    );
    // **Together**: a gull's whole range is `GULL_RANGE` of its shore and
    // the circles are laid over one another, so the average pair is a
    // circle's width apart and not a coast's.
    assert!(late < GULL_RANGE, "the flock averaged {late:.1} blocks apart -- that is a coastline, not a flock");
    // ...and it is not quietly coming undone: the last minute is no
    // wider than the first, give or take a circle.
    assert!(late < early + SOAR_RADIUS, "the flock spread from {early:.1} to {late:.1} blocks apart");
    // **Loose**: several blocks between them on average, never all on one
    // heading, and never stacked in one cell.
    assert!(late > 3.0, "the flock flew as one bird: a mean gap of {late:.1} blocks");
    assert!(headings_spread > 0.3, "every gull in the flock flew the same heading");
}

/// What `a_bird_in_flight_never_jerks_pivots_or_falls` keeps of a tick.
#[derive(Clone, Copy)]
struct Animal2 {
    v: (f32, f32, f32),
    yaw: f32,
}

#[test]
fn the_sight_rays_keep_to_their_budget_however_many_animals_are_looking() {
    let world = meadow(40);
    let mut animals = Animals::seeded(24);
    for i in 0..MAX_ANIMALS {
        animals.spawn(Species::Deer, ((i % 8) as f32 * 2.5 - 10.0, 21.0, (i / 8) as f32 * 2.5 - 10.0));
    }
    const TICKS: u64 = 100;
    for tick in 0..TICKS {
        let t = tick as f32 * 0.05;
        animals.step(&world, &player((14.0 * t.cos(), 21.0, 14.0 * t.sin())), 0.05, NOON);
    }
    assert!(
        animals.rays_cast <= TICKS * RAYS_PER_TICK as u64,
        "{} rays in {TICKS} ticks against a budget of {RAYS_PER_TICK} a tick",
        animals.rays_cast
    );
    assert!(animals.rays_cast > 0, "nothing ever looked");
}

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
