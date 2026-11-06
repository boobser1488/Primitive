use super::*;
use crate::logic::falling::tests::TestWorld;
use primitive_shared::husbandry::Keeping;
use primitive_shared::types::{BLOCK_AIR, BLOCK_BOWL, BLOCK_FLINT_KNIFE, BLOCK_GRAIN, BLOCK_PLANKS, BLOCK_STONE};

const NOON: f32 = 0.5;
const MIDNIGHT: f32 = 0.0;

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

/// A ring of stone `high` blocks tall, `radius` out from the origin: the
/// pen. Nothing else here makes one -- see `raid_the_pens`.
fn pen(world: &TestWorld, radius: i32, high: i32) {
    for a in -radius..=radius {
        for (x, z) in [(a, -radius), (a, radius), (-radius, a), (radius, a)] {
            for y in 21..21 + high {
                world.put(x, y, z, BLOCK_STONE);
            }
        }
    }
}

fn at(x: f32, z: f32) -> Vec<(PlayerId, (f32, f32, f32))> {
    vec![(1, (x, 21.0, z))]
}

fn holding(animals: &mut Animals, held: Option<primitive_shared::types::BlockId>) {
    animals.player_signs(vec![PlayerSign {
        who: 1,
        facing: 0.0,
        working: false,
        airborne: false,
        low: false,
        wounded: false,
        asleep: false,
        held,
        reek: 1.0,
    }]);
}

/// Tame, at home in the middle of the pen, fed and well.
fn tame_at_home() -> Keeping {
    Keeping { trust: 1.0, tame: true, home: Some((0.5, 21.0, 0.5)), hunger: 0.0, well_fed: 1.0, ..Keeping::wild() }
}

fn run(animals: &mut Animals, world: &TestWorld, players: &[(PlayerId, (f32, f32, f32))], seconds: f32, time: f32) {
    for _ in 0..(seconds / 0.05) as usize {
        animals.step(world, players, 0.05, time);
    }
}

fn tack_of(animals: &Animals, id: EntityId) -> u8 {
    match animals.states().into_iter().find(|s| s.id == id).map(|s| s.kind) {
        Some(EntityKind::Animal { tack, .. }) => tack,
        other => panic!("not an animal: {other:?}"),
    }
}

#[test]
fn a_shorn_sheep_is_sent_shorn_until_its_fleece_is_ready_again() {
    let world = meadow(20);
    let mut animals = Animals::seeded(4);
    let sheep = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("sheep");
    animals.keep_for_test(sheep, tame_at_home());
    assert_eq!(tack_of(&animals, sheep) & horse::TACK_SHORN, 0, "a sheep in full fleece was drawn shorn");
    assert_eq!(animals.tend(sheep, (2.0, 22.6, 0.5), Some(BLOCK_FLINT_KNIFE)), Tended::Shorn(husbandry::FLEECE_WOOL));
    assert_ne!(tack_of(&animals, sheep) & horse::TACK_SHORN, 0, "a sheep sheared a moment ago looks unshorn");
    // Grain-fed, the fleece is back in three days (`FLEECE_DAYS_WELL_FED`).
    animals.calendar(0.0);
    for day in 1..=3 {
        animals.calendar(day as f32);
        animals.step(&world, &at(2.0, 0.5), 0.05, NOON);
        let eye = animals.position(sheep).map(|p| (p.0 + 1.5, 22.6, p.2)).expect("alive");
        let _ = animals.tend(sheep, eye, Some(BLOCK_GRAIN));
    }
    assert!(animals.keeping(sheep).is_some_and(|k| k.fleece_ready()), "the fleece never grew back");
    assert_eq!(tack_of(&animals, sheep) & horse::TACK_SHORN, 0, "a sheep with its fleece back is still drawn shorn");
}

#[test]
fn a_sheep_butchered_the_day_it_was_shorn_leaves_a_carcass_with_no_fleece_on_it() {
    for shear in [false, true] {
        let world = meadow(20);
        let mut animals = Animals::seeded(4);
        let sheep = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("sheep");
        animals.keep_for_test(sheep, tame_at_home());
        if shear {
            assert!(matches!(animals.tend(sheep, (2.0, 22.6, 0.5), Some(BLOCK_FLINT_KNIFE)), Tended::Shorn(_)));
        }
        let mut deaths = Vec::new();
        for _ in 0..400 {
            let _ = animals.strike(sheep, (1.5, 22.0, 0.5), 3.0, 100.0);
            animals.step(&world, &at(1.5, 0.5), 0.05, NOON);
            deaths.extend(animals.take_fallen());
            if !deaths.is_empty() {
                break;
            }
        }
        let death = deaths.first().copied().expect("the sheep never came down");
        assert_eq!(death.shorn, shear, "shorn {shear}: the death says {death:?}");
    }
}

#[test]
fn a_kept_flock_does_not_use_up_the_wilds_allowance() {
    let mut animals = Animals::seeded(3);
    for i in 0..MAX_ANIMALS {
        let id = animals.spawn(Species::Sheep, (i as f32, 21.0, 0.5)).expect("the land's cap came early");
        animals.keep_for_test(id, tame_at_home());
    }
    assert!(
        animals.spawn(Species::Deer, (0.5, 21.0, 9.5)).is_some(),
        "sixty tame sheep in a pen kept every wild deer out of the world"
    );
    // ...and the flock has its own ceiling: a tame ewe past it bears
    // nothing, however the wild stand.
    let mut kept = Animals::seeded(5);
    let ewes: Vec<EntityId> = (0..MAX_KEPT)
        .map(|i| {
            let id = kept.spawn(Species::Sheep, (i as f32 * 2.0, 21.0, 0.5)).expect("sheep");
            kept.keep_for_test(id, tame_at_home());
            id
        })
        .collect();
    assert_eq!(kept.bear_young(ewes[0]), None, "a flock bred past its ceiling");
}

#[test]
fn a_player_keeping_a_small_flock_still_meets_wild_animals() {
    let world = meadow(100);
    let mut animals = Animals::seeded(9);
    for i in 0..MAX_ANIMALS_PER_PLAYER + 1 {
        let id = animals.spawn(Species::Sheep, (0.5 + i as f32, 21.0, 0.5)).expect("sheep");
        animals.keep_for_test(id, tame_at_home());
    }
    let flock = animals.len();
    run(&mut animals, &world, &at(0.5, 0.5), 600.0, NOON);
    assert!(animals.len() > flock, "a player with {flock} tame sheep never met anything wild in ten minutes");
}

#[test]
fn a_wild_sheep_comes_to_a_still_hand_holding_grain_and_not_to_one_holding_planks() {
    for (held, comes) in [(BLOCK_GRAIN, true), (BLOCK_PLANKS, false)] {
        let world = meadow(30);
        let mut animals = Animals::seeded(7);
        let sheep = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("sheep");
        holding(&mut animals, Some(held));
        run(&mut animals, &world, &at(9.5, 0.5), 20.0, NOON);
        let p = animals.position(sheep).expect("alive");
        // At the hand, where the lure stops it (`LURE_CLOSE`), and not
        // merely somewhere near after a wander.
        let near = (p.0 - 9.5).hypot(p.2 - 0.5) < LURE_CLOSE + 0.5;
        assert_eq!(near, comes, "holding {held}: did the sheep come to the hand?");
    }
}

#[test]
fn feeding_a_sheep_by_hand_three_times_a_quarter_day_apart_tames_it_and_a_second_feed_at_once_is_refused() {
    let world = meadow(20);
    let mut animals = Animals::seeded(3);
    let sheep = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("sheep");
    let eye = (2.0, 22.6, 0.5);
    animals.calendar(0.0);
    assert_eq!(animals.tend(sheep, eye, Some(BLOCK_GRAIN)), Tended::Fed { tamed: false, gentled: false });
    assert_eq!(animals.tend(sheep, eye, Some(BLOCK_GRAIN)), Tended::Refused(Notice::NotHungry));
    let mut tamed = false;
    for n in 1..=2 {
        animals.calendar(n as f32 * 0.6);
        animals.step(&world, &at(2.0, 0.5), 0.05, NOON);
        let eye = animals.position(sheep).map(|p| (p.0 + 1.5, 22.6, p.2)).expect("still here");
        tamed = animals.tend(sheep, eye, Some(BLOCK_GRAIN)) == Tended::Fed { tamed: true, gentled: false };
    }
    assert!(tamed, "the third feed did not tame it");
    assert!(animals.keeping(sheep).is_some_and(|k| k.tame && k.home.is_some()));
}

#[test]
fn planks_held_out_to_a_wild_sheep_leave_it_nobody_s() {
    let mut animals = Animals::seeded(3);
    let sheep = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("sheep");
    assert_eq!(animals.tend(sheep, (2.0, 22.6, 0.5), Some(BLOCK_PLANKS)), Tended::Refused(Notice::DoesNotEatThat));
    assert_eq!(animals.keeping(sheep), None, "shown a plank, it is kept and saved for ever");
}

#[test]
fn a_deer_cannot_be_kept() {
    let mut animals = Animals::seeded(3);
    let deer = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    assert!(matches!(animals.tend(deer, (2.0, 22.6, 0.5), Some(BLOCK_GRAIN)), Tended::Refused(_)));
}

#[test]
fn a_tame_sheep_follows_grain_and_walks_home_when_the_grain_is_put_away() {
    let world = meadow(40);
    let mut animals = Animals::seeded(11);
    let sheep = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("sheep");
    animals.keep_for_test(sheep, tame_at_home());
    holding(&mut animals, Some(BLOCK_GRAIN));
    // Walking away with the sack, which a wild sheep would not follow.
    for step in 0..600 {
        let x = 0.5 + step as f32 * 0.025;
        animals.step(&world, &at(x, 0.5), 0.05, NOON);
    }
    let followed = animals.position(sheep).expect("alive");
    assert!(followed.0 > 9.0, "the tame sheep did not follow the grain: {followed:?}");
    holding(&mut animals, None);
    run(&mut animals, &world, &at(15.5, 0.5), 40.0, NOON);
    let home = animals.position(sheep).expect("alive");
    // Three past the leash, not two: inside it the sheep grazes where it
    // likes and is turned back at the leash, and a turn back is now a stop
    // and a turn on the spot (`motion::turn`) -- half a block of braking
    // further out than the old arc, which began bending the tick it was
    // asked. It was 7.04 at the moment this looks, from fifteen.
    assert!(home.0.hypot(home.2) <= KEPT_LEASH + 3.0, "it did not go home: {home:?}");
}

#[test]
fn a_tame_sheep_does_not_run_from_a_running_player() {
    let world = meadow(40);
    let mut animals = Animals::seeded(5);
    let sheep = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("sheep");
    animals.keep_for_test(sheep, tame_at_home());
    holding(&mut animals, None);
    for step in 0..200 {
        let x = 20.0 - step as f32 * 0.35;
        animals.step(&world, &at(x, 0.5), 0.05, NOON);
        assert_ne!(animals.find(sheep).expect("alive").mind, Mind::Flee, "a tame sheep bolted from its keeper");
    }
}

#[test]
fn a_two_block_wall_holds_a_flock_from_the_grain_outside_and_a_one_block_wall_does_not() {
    for (high, holds) in [(2, true), (1, false)] {
        let world = meadow(30);
        pen(&world, 3, high);
        let mut animals = Animals::seeded(9);
        let sheep = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("sheep");
        animals.keep_for_test(sheep, tame_at_home());
        holding(&mut animals, Some(BLOCK_GRAIN));
        run(&mut animals, &world, &at(9.5, 0.5), 40.0, NOON);
        let p = animals.position(sheep).expect("alive");
        let inside = p.0.abs() < 3.0 && p.2.abs() < 3.0;
        assert_eq!(inside, holds, "a wall {high} high: the sheep ended at {p:?}");
    }
}

#[test]
fn a_kept_sheep_nobody_is_near_is_parked_not_forgotten_and_comes_back_when_somebody_does() {
    let world = meadow(20);
    let mut animals = Animals::seeded(2);
    let kept = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("sheep");
    let wild = animals.spawn(Species::Sheep, (2.5, 21.0, 0.5)).expect("sheep");
    animals.keep_for_test(kept, tame_at_home());
    animals.step(&world, &at(500.0, 500.0), 0.05, NOON);
    assert!(animals.find(wild).is_none() && animals.find(kept).is_none());
    assert_eq!(animals.parked_count(), 1, "the wild one was kept or the kept one forgotten");
    // ...and with nobody online at all, the same.
    animals.step(&world, &[], 0.05, NOON);
    assert_eq!(animals.parked_count(), 1);
    animals.step(&world, &at(10.0, 0.5), 0.05, NOON);
    assert_eq!(animals.parked_count(), 0, "somebody came back and the flock did not");
    assert!(animals.keeping(kept).is_some_and(|k| k.tame), "it came back somebody else's");
}

#[test]
fn a_parked_flock_comes_back_hungry_for_the_days_it_was_left() {
    let world = meadow(20);
    // Bare earth under it: nothing to graze while nobody watched.
    for z in -20..=20 {
        for x in -20..=20 {
            world.put(x, 20, z, primitive_shared::types::BLOCK_DIRT);
        }
    }
    let mut animals = Animals::seeded(2);
    let sheep = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("sheep");
    animals.keep_for_test(sheep, tame_at_home());
    animals.calendar(0.0);
    animals.step(&world, &at(500.0, 0.5), 0.05, NOON);
    animals.calendar(8.0);
    animals.step(&world, &at(5.0, 0.5), 0.05, NOON);
    let keep = animals.keeping(sheep);
    assert!(!keep.is_some_and(|k| k.tame), "a flock left eight days unfed is still tame: {keep:?}");
}

/// The world's first day of winter, off the calendar.
fn first_winter_day() -> f32 {
    (0..400)
        .map(|q| q as f32 * 0.25)
        .find(|&day| primitive_shared::season::Season::at(day) == primitive_shared::season::Season::Winter)
        .expect("a year with no winter")
}

#[test]
fn a_parked_flock_with_a_haystack_in_its_pen_is_kept_through_the_winter_and_eats_it_down() {
    // The meadow is turf, and it is winter: the grass feeds nobody
    // (`husbandry::grazes`). One sheep has a stack in reach; the other,
    // twenty blocks off, has nothing. Eight days with nobody there.
    use primitive_shared::types::{haystack_holding, HAYSTACK_HOLDS};
    let world = meadow(30);
    let stack = (2, 21, 0);
    world.put(stack.0, stack.1, stack.2, haystack_holding(HAYSTACK_HOLDS));
    let mut animals = Animals::seeded(2);
    let fed = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("sheep");
    let unfed = animals.spawn(Species::Sheep, (20.5, 21.0, 20.5)).expect("sheep");
    animals.keep_for_test(fed, tame_at_home());
    animals.keep_for_test(unfed, Keeping { home: Some((20.5, 21.0, 20.5)), ..tame_at_home() });
    let winter = first_winter_day();
    animals.calendar(winter);
    animals.step(&world, &at(500.0, 0.5), 0.05, NOON);
    assert_eq!(animals.parked_count(), 2);
    animals.calendar(winter + 8.0);
    animals.step(&world, &at(10.0, 10.0), 0.05, NOON);
    let kept = animals.keeping(fed).expect("the fed sheep was forgotten");
    assert!(kept.tame && kept.condition >= husbandry::THRIVING, "a sheep with hay beside it went wild or thin: {kept:?}");
    assert!(!animals.keeping(unfed).is_some_and(|k| k.tame), "a winter pen with no hay kept its sheep tame");
    let bites = animals.take_hay_eaten();
    assert!((6..=9).contains(&bites.len()), "eight days took {} bites of the stack", bites.len());
    assert!(bites.iter().all(|&cell| cell == stack), "a bite came out of somewhere that is not the stack");
}

/// The sentence `husbandry::MANGER_REACH` is written for, made into a
/// world: a pen ten cells across, the stack in one corner, a sheep in
/// each of the other three. Over a five it fed the near corner only.
#[test]
fn a_stack_in_the_corner_of_a_ten_by_ten_pen_reaches_the_sheep_in_every_other_corner() {
    use primitive_shared::types::{haystack_holding, HAYSTACK_HOLDS};
    let world = meadow(40);
    // The pen's floor runs x,z in 0..=9; the stack stands in the corner
    // at the origin, so the far corner is nine cells away on each axis.
    let stack = (0, 21, 0);
    world.put(stack.0, stack.1, stack.2, haystack_holding(HAYSTACK_HOLDS));
    let mut animals = Animals::seeded(11);
    let corners = [(9.5, 0.5), (0.5, 9.5), (9.5, 9.5)];
    let sheep: Vec<_> = corners
        .iter()
        .map(|&(x, z)| {
            let id = animals.spawn(Species::Sheep, (x, 21.0, z)).expect("sheep");
            animals.keep_for_test(id, Keeping { home: Some((x, 21.0, z)), ..tame_at_home() });
            id
        })
        .collect();
    let winter = first_winter_day();
    animals.calendar(winter);
    animals.step(&world, &at(4.0, 4.0), 0.05, NOON);
    // A day and three quarters in one lump, as a night slept through
    // hands the step: past `STACK_AFTER_DAYS`, and winter turf feeds
    // nobody, so every one of them wants the stack.
    animals.calendar(winter + 1.75);
    animals.step(&world, &at(4.0, 4.0), 0.05, NOON);
    let bites = animals.take_hay_eaten();
    assert_eq!(bites.len(), corners.len(), "a corner of the pen did not reach the stack");
    assert!(bites.iter().all(|&cell| cell == stack), "a bite came out of somewhere that is not the stack");
    for (id, place) in sheep.iter().zip(corners) {
        assert!(
            !animals.keeping(*id).is_some_and(|k| k.is_hungry()),
            "the sheep at {place:?} went hungry in a pen with hay in it",
        );
    }
}

/// The week away, and it must not turn on which cell the flock froze in.
/// Both sheep live in the same pen and both are parked; one is parked
/// standing on the stack and one is parked well outside its box, out by
/// the gate. The second used to come back wild and thin.
#[test]
fn a_parked_sheep_is_fed_from_the_stack_at_its_home_and_not_only_from_the_cell_it_froze_in() {
    use primitive_shared::types::{haystack_holding, HAYSTACK_HOLDS};
    let world = meadow(60);
    let stack = (0, 21, 0);
    world.put(stack.0, stack.1, stack.2, haystack_holding(HAYSTACK_HOLDS));
    let home = (0.5, 21.0, 0.5);
    let mut animals = Animals::seeded(12);
    // Sixteen cells out: past `MANGER_REACH` from the stack, so the feet
    // find nothing and only the home does. One sheep to the stack,
    // because a stack holds `HAYSTACK_HOLDS` bites and a second mouth on
    // it would be a test that fails on the arithmetic of the larder
    // rather than on the reach.
    let strayed = animals.spawn(Species::Sheep, (16.5, 21.0, 0.5)).expect("sheep");
    // ...and one that lives out there, which nothing feeds.
    let away = animals.spawn(Species::Sheep, (40.5, 21.0, 40.5)).expect("sheep");
    animals.keep_for_test(strayed, Keeping { home: Some(home), ..tame_at_home() });
    animals.keep_for_test(away, Keeping { home: Some((40.5, 21.0, 40.5)), ..tame_at_home() });
    let winter = first_winter_day();
    animals.calendar(winter);
    animals.step(&world, &at(500.0, 0.5), 0.05, NOON);
    assert_eq!(animals.parked_count(), 2);
    animals.calendar(winter + 8.0);
    animals.step(&world, &at(10.0, 10.0), 0.05, NOON);
    let kept = animals.keeping(strayed).expect("the sheep by the gate was forgotten");
    assert!(
        kept.tame && kept.condition >= husbandry::THRIVING,
        "a sheep parked away from the stack it lives beside came out of the winter wild or thin: {kept:?}",
    );
    assert!(
        !animals.keeping(away).is_some_and(|k| k.tame),
        "a sheep whose home has no hay in it was fed from a pen it does not live in",
    );
    let bites = animals.take_hay_eaten();
    assert!(bites.iter().all(|&cell| cell == stack), "a bite came out of somewhere that is not the stack");
}

#[test]
fn a_watched_flock_on_winter_turf_goes_to_the_stack_and_one_on_summer_turf_does_not_need_to() {
    use primitive_shared::types::{haystack_holding, HAYSTACK_HOLDS};
    for (day, wants) in [(first_winter_day(), true), (primitive_shared::season::MIDSUMMER_WORLD_TIME, false)] {
        let world = meadow(20);
        world.put(2, 21, 0, haystack_holding(HAYSTACK_HOLDS));
        let mut animals = Animals::seeded(3);
        let sheep = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("sheep");
        animals.keep_for_test(sheep, tame_at_home());
        animals.calendar(day);
        animals.step(&world, &at(4.0, 0.5), 0.05, NOON);
        // A day and three quarters in one lump, as a night slept through
        // hands the step: past `STACK_AFTER_DAYS` without grazing, and
        // short of it with.
        animals.calendar(day + 1.75);
        animals.step(&world, &at(4.0, 0.5), 0.05, NOON);
        let ate = animals.take_hay_eaten().len();
        if wants {
            assert_eq!(ate, 1, "a sheep on winter turf did not go to the stack");
        } else {
            assert_eq!(ate, 0, "a sheep on summer grass ate the winter's hay");
        }
        assert!(!animals.keeping(sheep).is_some_and(|k| k.is_hungry()), "hungry beside a stack on day {day}");
    }
}

#[test]
fn a_tame_sheep_is_sheared_for_wool_once_and_only_again_when_it_has_grown_back() {
    let world = meadow(20);
    let mut animals = Animals::seeded(4);
    let sheep = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("sheep");
    let eye = (2.0, 22.6, 0.5);
    let wild = animals.tend(sheep, eye, Some(BLOCK_FLINT_KNIFE));
    assert!(matches!(wild, Tended::Refused(_)), "a wild sheep stood for the knife");
    animals.keep_for_test(sheep, tame_at_home());
    assert_eq!(animals.tend(sheep, eye, Some(BLOCK_FLINT_KNIFE)), Tended::Shorn(husbandry::FLEECE_WOOL));
    assert!(matches!(animals.tend(sheep, eye, Some(BLOCK_FLINT_KNIFE)), Tended::Refused(_)), "sheared twice");
    animals.calendar(0.0);
    for day in 1..=3 {
        animals.calendar(day as f32);
        animals.step(&world, &at(2.0, 0.5), 0.05, NOON);
        let eye = animals.position(sheep).map(|p| (p.0 + 1.5, 22.6, p.2)).expect("alive");
        assert!(matches!(animals.tend(sheep, eye, Some(BLOCK_GRAIN)), Tended::Fed { .. }));
    }
    let eye = animals.position(sheep).map(|p| (p.0 + 1.5, 22.6, p.2)).expect("alive");
    assert_eq!(animals.tend(sheep, eye, Some(BLOCK_FLINT_KNIFE)), Tended::Shorn(husbandry::FLEECE_WOOL));
}

#[test]
fn a_tame_ewe_with_a_lamb_gives_milk_and_the_lamb_grows_slower_for_it() {
    let world = meadow(30);
    let mut animals = Animals::seeded(6);
    let milked = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("ewe");
    let left = animals.spawn(Species::Sheep, (0.5, 21.0, 12.5)).expect("ewe");
    let eye = (2.0, 22.6, 0.5);
    animals.keep_for_test(milked, tame_at_home());
    animals.keep_for_test(left, Keeping { home: Some((0.5, 21.0, 12.5)), ..tame_at_home() });
    assert!(matches!(animals.tend(milked, eye, Some(BLOCK_BOWL)), Tended::Refused(_)), "milk with no lamb");
    let lamb = animals.bear_young(milked).expect("lamb");
    let other = animals.bear_young(left).expect("lamb");
    assert!(animals.keeping(lamb).is_some_and(|k| k.tame), "a kept ewe's lamb was born wild");
    animals.calendar(0.0);
    let mut milkings = 0;
    for quarter in 1..=4 {
        if animals.tend(milked, animals.position(milked).map(|p| (p.0 + 1.5, 22.6, p.2)).unwrap(), Some(BLOCK_BOWL))
            == Tended::Milked
        {
            milkings += 1;
        }
        animals.calendar(quarter as f32 * 0.25);
        animals.step(&world, &at(6.0, 6.0), 0.05, NOON);
    }
    assert_eq!(milkings, 1, "milked more than once in a day");
    let (slow, fast) = (animals.growth(lamb).unwrap(), animals.growth(other).unwrap());
    assert!(slow < fast, "the milked ewe's lamb grew as fast: {slow} against {fast}");
}

#[test]
fn a_ewe_milks_into_a_jug_and_a_full_jug_is_refused_before_her_milk_is_spent() {
    use primitive_shared::dairy::{jug_of_milk, JUG_MILKINGS};
    use primitive_shared::types::BLOCK_JUG;
    let mut animals = Animals::seeded(7);
    let ewe = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("ewe");
    animals.keep_for_test(ewe, tame_at_home());
    animals.bear_young(ewe).expect("lamb");
    let eye = |a: &Animals| a.position(ewe).map(|p| (p.0 + 1.5, 22.6, p.2)).unwrap();
    assert_eq!(
        animals.tend(ewe, eye(&animals), Some(jug_of_milk(JUG_MILKINGS))),
        Tended::Refused(primitive_shared::notice::Notice::JugFullOfMilk)
    );
    assert_eq!(animals.tend(ewe, eye(&animals), Some(BLOCK_JUG)), Tended::Milked, "the full jug spent her milking");
}

#[test]
fn two_fed_tame_sheep_breed_and_two_hungry_ones_do_not() {
    for fed in [true, false] {
        let world = meadow(30);
        let mut animals = Animals::seeded(12);
        let pair = [
            animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("sheep"),
            animals.spawn(Species::Sheep, (2.5, 21.0, 0.5)).expect("sheep"),
        ];
        let keep = if fed {
            tame_at_home()
        } else {
            Keeping { hunger: husbandry::HUNGRY_AFTER_DAYS, well_fed: 0.0, ..tame_at_home() }
        };
        for id in pair {
            animals.keep_for_test(id, keep);
        }
        animals.calendar(0.0);
        for tenth in 1..=30 {
            animals.calendar(tenth as f32 * 0.1);
            if fed {
                for id in pair {
                    animals.keep_for_test(id, Keeping { home: animals.keeping(id).and_then(|k| k.home), ..tame_at_home() });
                }
            }
            animals.step(&world, &at(8.0, 8.0), 0.05, NOON);
        }
        let flock = animals.kept().len();
        assert_eq!(flock > 2, fed, "fed {fed}: the flock is {flock}");
    }
}

#[test]
fn a_fed_kept_animal_leaves_dung_as_the_days_go_by() {
    let world = meadow(20);
    let mut animals = Animals::seeded(1);
    let sheep = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("sheep");
    animals.keep_for_test(sheep, tame_at_home());
    animals.calendar(0.0);
    animals.calendar(1.0);
    animals.step(&world, &at(4.0, 0.5), 0.05, NOON);
    assert_eq!(animals.take_dung().len(), 2, "a day of a fed sheep is two pats");
}

#[test]
fn a_raid_on_a_meadow_pen_sends_wolves_and_a_two_block_wall_keeps_them_off_the_flock() {
    let world = meadow(40);
    pen(&world, 3, 2);
    let mut animals = Animals::seeded(21);
    let sheep = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("sheep");
    animals.keep_for_test(sheep, tame_at_home());
    let raiders = animals.raid(&world, Species::Sheep, (0.5, 21.0, 0.5));
    assert!(!raiders.is_empty(), "nothing came for the pen");
    assert!(raiders.iter().all(|&id| animals.find(id).is_some_and(|w| w.species.hunts(Species::Sheep))));
    let health = animals.health(sheep).expect("alive");
    run(&mut animals, &world, &at(30.0, 30.0), 60.0, MIDNIGHT);
    assert_eq!(animals.health(sheep), Some(health), "the wolves got into a two-block pen");
}

#[test]
fn a_raid_comes_at_most_once_a_night() {
    let world = meadow(40);
    let mut animals = Animals::seeded(21);
    let sheep = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("sheep");
    animals.keep_for_test(sheep, tame_at_home());
    animals.calendar(3.0);
    let before = animals.len();
    for _ in 0..2000 {
        animals.raid_the_pens(&world, true);
    }
    let first = animals.len() - before;
    assert!(first > 0, "two thousand tries and no raid");
    for _ in 0..2000 {
        animals.raid_the_pens(&world, true);
    }
    assert_eq!(animals.len() - before, first, "a second raid came the same night");
}

/// **The round trip the whole save exists for**: a tamed sheep in a pen,
/// sheared and part grown back, with a lamb, written and read into a new
/// world -- and put back into it when somebody comes near.
#[test]
fn a_tamed_penned_sheep_comes_back_from_the_save_with_its_fleece_its_home_and_its_lamb() {
    let world = meadow(20);
    pen(&world, 3, 2);
    let mut animals = Animals::seeded(8);
    let ewe = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("ewe");
    animals.keep_for_test(ewe, Keeping { fleece: 0.4, ..tame_at_home() });
    let lamb = animals.bear_young(ewe).expect("lamb");
    let wild = animals.spawn(Species::Deer, (8.5, 21.0, 8.5)).expect("deer");
    let _ = wild;
    let ewe_keep = animals.keeping(ewe).expect("kept");
    let dir = std::env::temp_dir().join(format!("primitive-herd-{}", std::process::id()));
    assert_eq!(animals.save_herd(&dir).expect("written"), 2, "the deer was saved or the flock was not");

    let mut again = Animals::seeded(8);
    assert_eq!(again.load_herd(&dir).expect("read"), 2);
    assert!(again.is_empty(), "loaded straight into the world before anybody was near");
    again.step(&world, &at(4.0, 4.0), 0.05, NOON);
    let kept = again.kept();
    let (new_ewe, _, keep) = kept.iter().copied().find(|&(id, _, k)| {
        k.fleece_ready() == ewe_keep.fleece_ready() && again.growth(id) == Some(youth::GROWN)
    }).expect("the ewe did not come back");
    assert_eq!(keep, ewe_keep, "the ewe came back as somebody else");
    let new_lamb = kept.iter().find(|&&(id, _, _)| id != new_ewe).map(|&(id, _, _)| id).expect("no lamb");
    assert_eq!(again.mother_of(new_lamb), Some(new_ewe), "the lamb came back an orphan");
    assert_eq!(again.growth(new_lamb), animals.growth(lamb));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_herd_file_from_another_version_is_a_world_with_no_kept_animals() {
    let dir = std::env::temp_dir().join(format!("primitive-herd-v-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bytes = bincode::serialize(&HerdFile { version: HERD_FORMAT_VERSION + 1, day: 0.0, animals: Vec::new() }).unwrap();
    std::fs::write(dir.join("herd.bin"), bytes).unwrap();
    assert_eq!(Animals::new().load_herd(&dir).unwrap(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// "Животные крутятся влево-вправо, когда некуда идти": a tame sheep in its
/// pen with the grain held out beyond the fence was aimed at the grain,
/// bumped, swerved along the rails, aimed again a twelfth of a second later
/// and bumped again -- 236 changes of the way it was turning a minute,
/// standing on one spot. It may walk the fence or stand at it; it may not
/// twitch.
#[test]
fn a_penned_sheep_wanting_the_grain_over_the_fence_does_not_twitch_left_and_right() {
    for seed in 1..4u64 {
        let world = meadow(20);
        pen(&world, 3, 2);
        let mut animals = Animals::seeded(seed);
        let sheep = animals.spawn(Species::Sheep, (0.5, 21.0, 0.5)).expect("sheep");
        animals.keep_for_test(sheep, tame_at_home());
        holding(&mut animals, Some(BLOCK_GRAIN));
        let mut last = animals.find(sheep).expect("alive").yaw;
        let (mut reversals, mut sign) = (0, 0.0f32);
        for _ in 0..(60.0 / 0.05) as usize {
            animals.step(&world, &at(6.5, 0.5), 0.05, NOON);
            let yaw = animals.find(sheep).expect("alive").yaw;
            let mut turn = (yaw - last).rem_euclid(std::f32::consts::TAU);
            if turn > std::f32::consts::PI {
                turn -= std::f32::consts::TAU;
            }
            if turn.abs() > 1e-4 {
                if sign != 0.0 && turn.signum() != sign {
                    reversals += 1;
                }
                sign = turn.signum();
            }
            last = yaw;
        }
        assert!(reversals <= 20, "seed {seed}: the sheep changed the way it was turning {reversals} times in a minute at the fence");
    }
}
