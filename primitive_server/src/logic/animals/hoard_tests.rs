use super::super::snakes::tests::{far_off, meadow};
use super::*;

const NOON: f32 = 0.5;

/// **A turtle walked up to goes into its shell, and the shell takes the
/// blow**: a spear thrust on a hidden turtle does a fraction of what the
/// same thrust does to one with its head out.
#[test]
fn a_turtle_goes_into_its_shell_when_approached_and_a_blow_on_the_shell_barely_passes() {
    let world = meadow(24);
    let mut animals = Animals::seeded(4);
    let hidden = animals.spawn(Species::Turtle, (0.5, 21.0, 0.5)).expect("turtle");
    for _ in 0..40 {
        animals.step(&world, &[(1, (2.0, 21.0, 0.5))], 0.05, NOON);
    }
    let EntityKind::Animal { attitude, .. } = animals.find(hidden).expect("turtle").state().kind else { unreachable!() };
    assert_eq!(attitude, Attitude::Hiding, "a turtle a stride and a half from a person has its head out");
    let before = animals.find(hidden).expect("turtle").health;
    animals.strike(hidden, (1.5, 21.5, 0.5), 3.0, 8.6);
    let shell_took = before - animals.find(hidden).expect("turtle").health;
    let open = animals.spawn(Species::Turtle, (-10.5, 21.0, 0.5)).expect("turtle");
    let before = animals.find(open).expect("turtle").health;
    animals.strike(open, (-9.5, 21.5, 0.5), 3.0, 8.6);
    let open_took = before - animals.find(open).expect("turtle").health;
    assert!(shell_took * 4.0 <= open_took, "the shell took {shell_took:.2} of a thrust that took {open_took:.2} off an open turtle");
}

/// **...and comes out again** once nobody is near.
#[test]
fn a_hidden_turtle_comes_out_when_everybody_has_gone() {
    let world = meadow(24);
    let mut animals = Animals::seeded(4);
    let id = animals.spawn(Species::Turtle, (0.5, 21.0, 0.5)).expect("turtle");
    hide(animals.find_mut_for_test(id).expect("turtle"));
    for _ in 0..((PEEK_SECONDS + 3.0) / 0.05) as usize {
        animals.step(&world, &far_off(), 0.05, NOON);
    }
    let EntityKind::Animal { attitude, .. } = animals.find(id).expect("turtle").state().kind else { unreachable!() };
    assert_ne!(attitude, Attitude::Hiding, "a turtle stayed in its shell with nobody about");
}

/// The first day of `season` in the calendar, for a test that needs one.
fn a_day_in(season: Season) -> f32 {
    (0..4000).map(|d| d as f32 * 0.25).find(|&day| Season::at(day) == season).expect("a year has every season")
}

/// **A squirrel buries nuts in autumn and digs them up in winter.**
#[test]
fn a_squirrel_buries_nuts_in_autumn_and_digs_them_up_in_winter() {
    // A wide meadow: a squirrel foraging for five minutes covers twenty
    // blocks and more, and one that walked off the edge of the fixture
    // fell out of the test.
    let world = meadow(80);
    let mut animals = Animals::seeded(8);
    animals.calendar(a_day_in(Season::Autumn));
    let id = animals.spawn(Species::Squirrel, (0.5, 21.0, 0.5)).expect("squirrel");
    let mut cached = Vec::new();
    // Somebody a long way off on the same meadow: never noticed, and near
    // enough that the squirrel is not forgotten (`DESPAWN_DISTANCE`).
    let watcher = vec![(1, (0.5, 21.0, 60.0))];
    // ...and never thirsty: a meadow with no water in it sends a thirsty
    // animal walking until it finds some, which is off the fixture.
    // ...and kept to its own patch of wood: a squirrel in a meadow with no
    // trees in it wanders off across it, and one that wandered out of
    // everybody's sight was forgotten (`DESPAWN_DISTANCE`) halfway through
    // the test. Where it is does not matter here; that it buries does.
    let slake = |animals: &mut Animals| {
        if let Some(squirrel) = animals.find_mut_for_test(id) {
            squirrel.thirst = 0.0;
            if squirrel.position.0.hypot(squirrel.position.2) > 20.0 {
                squirrel.position = (0.5, 21.0, 0.5);
            }
        }
    };
    for _ in 0..(300.0 / 0.05) as usize {
        slake(&mut animals);
        animals.step(&world, &watcher, 0.05, NOON);
        for edit in animals.take_edits() {
            if let woods::Edit::Cache(cell) = edit {
                world.put(cell.0, cell.1, cell.2, BLOCK_SQUIRREL_CACHE);
                cached.push(cell);
            }
        }
    }
    assert!(cached.len() >= 2, "a squirrel buried {} caches in five autumn minutes", cached.len());
    assert!(animals.find(id).expect("squirrel").caches as usize == cached.len());
    animals.calendar(a_day_in(Season::Winter));
    let mut dug = 0;
    for _ in 0..(400.0 / 0.05) as usize {
        slake(&mut animals);
        animals.step(&world, &watcher, 0.05, NOON);
        for edit in animals.take_edits() {
            if let woods::Edit::Dig(cell) = edit {
                assert!(cached.contains(&cell), "the squirrel dug where nothing was buried");
                world.put(cell.0, cell.1, cell.2, BLOCK_AIR);
                dug += 1;
            }
        }
    }
    assert!(dug >= 1, "a squirrel dug up nothing in a winter");
}
