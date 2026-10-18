use super::*;
use crate::logic::falling::tests::TestWorld;
use primitive_shared::husbandry::Keeping;
use primitive_shared::types::{BLOCK_AIR, BLOCK_COPPER_ORE, BLOCK_SADDLE, BLOCK_SADDLEBAGS, BLOCK_STONE};

const NOON: f32 = 0.5;
const RIDER: PlayerId = 1;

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

/// Somebody standing well off, so nothing is forgotten for being far
/// from everybody (`forget_the_distant`) and nothing is near enough to
/// be frightened of them.
fn watcher() -> Vec<(PlayerId, (f32, f32, f32))> {
    vec![(9, (-40.0, 21.0, -40.0))]
}

fn tame() -> Keeping {
    Keeping { trust: 1.0, tame: true, home: Some((0.5, 21.0, 0.5)), hunger: 0.0, well_fed: 1.0, ..Keeping::wild() }
}

fn gentled() -> Keeping {
    Keeping { trust: 1.0, tame: false, hunger: 0.0, ..Keeping::wild() }
}

/// Standing a stride off its flank, where a rider gets on from.
fn beside(animals: &Animals, horse: EntityId) -> (f32, f32, f32) {
    let p = animals.position(horse).expect("the horse is gone");
    (p.0 + 1.2, p.1, p.2)
}

fn saddled_horse(animals: &mut Animals) -> EntityId {
    let horse = animals.spawn(Species::Horse, (0.5, 21.0, 0.5)).expect("a horse");
    animals.keep_for_test(horse, tame());
    animals.gear_for_test(horse).expect("gear").saddle = true;
    animals.face_for_test(horse, 0.0);
    horse
}

/// `seconds` of riding with `reins` sent every quarter second, as a
/// client does: answers the horse's fastest speed over the ground.
fn ride(animals: &mut Animals, world: &TestWorld, horse: EntityId, reins: Option<horse::Reins>, seconds: f32) -> f32 {
    let mut fastest = 0.0f32;
    for tick in 0..(seconds / 0.05) as usize {
        if let Some(reins) = reins.filter(|_| tick % 5 == 0) {
            assert!(animals.rein(horse, RIDER, reins), "the reins went to nobody");
        }
        let at = animals.ridden_by(RIDER).map(|(_, body, _)| body.saddle());
        let players: Vec<(PlayerId, (f32, f32, f32))> =
            at.map(|s| vec![(RIDER, (s[0] as f32, s[1] as f32, s[2] as f32))]).unwrap_or_default();
        animals.step(world, &players, 0.05, NOON);
        if let Some((_, body, _)) = animals.ridden_by(RIDER) {
            fastest = fastest.max(body.speed());
        }
    }
    fastest
}

fn gallop() -> Option<horse::Reins> {
    Some(horse::Reins { forward: 1.0, turn: 0.0, gait: horse::Gait::Gallop, jump: false })
}

#[test]
fn a_wild_horse_will_not_be_got_on_and_a_gentled_one_throws_its_rider_until_it_is_broken() {
    let world = meadow(40);
    let mut animals = Animals::seeded(11);
    let horse = animals.spawn(Species::Horse, (0.5, 21.0, 0.5)).expect("a horse");
    assert!(matches!(animals.mount(horse, RIDER, beside(&animals, horse)), Mounting::Refused(_)), "a wild horse let a stranger on");
    animals.keep_for_test(horse, gentled());
    let mut tries = 0;
    let broke = loop {
        tries += 1;
        assert!(tries <= husbandry::THROW_CHANCES.len(), "still throwing its rider after {tries} tries");
        match animals.mount(horse, RIDER, beside(&animals, horse)) {
            Mounting::Riding { broke, .. } => break broke,
            Mounting::Thrown { .. } => {
                // Too soon, and it will not be tried at all.
                assert!(matches!(animals.mount(horse, RIDER, beside(&animals, horse)), Mounting::Refused(_)));
                for _ in 0..((husbandry::SETTLE_SECONDS + 0.5) / 0.05) as usize {
                    animals.step(&world, &watcher(), 0.05, NOON);
                }
            }
            Mounting::Refused(why) => panic!("a gentled horse refused a try: {why:?}"),
        }
    };
    assert!(broke, "the ride that stayed on did not say it broke the horse");
    assert!(animals.keeping(horse).is_some_and(|k| k.tame && k.home.is_some()), "a broken horse is not tame");
    assert!(matches!(animals.mount(horse, 2, beside(&animals, horse)), Mounting::Refused(_)), "two riders on one horse");
}

#[test]
fn a_saddled_horse_gallops_faster_than_a_sprint_and_stands_when_the_reins_go_quiet() {
    let world = meadow(120);
    let mut animals = Animals::seeded(12);
    let horse = saddled_horse(&mut animals);
    assert!(matches!(animals.mount(horse, RIDER, beside(&animals, horse)), Mounting::Riding { broke: false, .. }));
    let fastest = ride(&mut animals, &world, horse, gallop(), 4.0);
    assert!(fastest > primitive_shared::animals::NOMINAL_SPRINT_SPEED * 1.5, "a gallop under a rider was {fastest}");
    // Five seconds: let go, a gallop runs out over nearly three of them
    // (`horse::EASE_DOWN`), after the reins the server last heard go stale.
    ride(&mut animals, &world, horse, None, 5.0);
    let (_, body, _) = animals.ridden_by(RIDER).expect("fell off");
    assert!(body.speed() < 0.1, "a horse nobody was asking went on at {}", body.speed());
}

/// **Got down from, a horse stands on the turf and not in it, and goes
/// again when it is got on.** It stood a ten-thousandth into the ground
/// under its rider (`horse::fits` forgives that much), was floored a
/// whole block into it the moment the rider got down, and never moved
/// under a rider again. See `standing_height`.
#[test]
fn a_horse_got_down_from_stands_on_the_turf_and_goes_again_when_it_is_got_on() {
    let world = meadow(120);
    let mut animals = Animals::seeded(15);
    let horse = saddled_horse(&mut animals);
    assert!(matches!(animals.mount(horse, RIDER, beside(&animals, horse)), Mounting::Riding { .. }));
    ride(&mut animals, &world, horse, gallop(), 2.0);
    ride(&mut animals, &world, horse, None, 3.0);
    animals.dismount(horse, RIDER).expect("was riding");
    for _ in 0..40 {
        animals.step(&world, &watcher(), 0.05, NOON);
    }
    let feet = animals.find(horse).expect("the horse").position;
    assert!((feet.1 - 21.0).abs() < 1e-3, "a horse got down from stands at {} on turf whose top is 21", feet.1);
    let before = animals.find(horse).expect("the horse").position;
    assert!(matches!(animals.mount(horse, RIDER, beside(&animals, horse)), Mounting::Riding { .. }), "not got on again");
    let fastest = ride(&mut animals, &world, horse, gallop(), 2.0);
    let after = animals.find(horse).expect("the horse").position;
    assert!(
        fastest > horse::TROT && (after.0 - before.0).hypot(after.2 - before.2) > 5.0,
        "got on again, the horse went {fastest:.1} and from {before:?} to {after:?}"
    );
}

#[test]
fn bareback_a_horse_trots_and_is_never_asked_to_gallop() {
    let world = meadow(120);
    let mut animals = Animals::seeded(13);
    let horse = saddled_horse(&mut animals);
    animals.gear_for_test(horse).expect("gear").saddle = false;
    animals.mount(horse, RIDER, beside(&animals, horse));
    let fastest = ride(&mut animals, &world, horse, gallop(), 4.0);
    assert!(fastest <= horse::TROT + 0.05, "bareback it galloped at {fastest}");
}

#[test]
fn a_heavy_load_in_the_bags_slows_the_gallop() {
    let world = meadow(120);
    let speed_with = |ore: u32| {
        let mut animals = Animals::seeded(14);
        let horse = saddled_horse(&mut animals);
        let mut bags = primitive_shared::inventory::Inventory::new();
        if ore > 0 {
            bags.add(BLOCK_COPPER_ORE, ore);
        }
        animals.gear_for_test(horse).expect("gear").bags = Some(bags);
        animals.mount(horse, RIDER, beside(&animals, horse));
        ride(&mut animals, &world, horse, gallop(), 4.0)
    };
    let (empty, laden) = (speed_with(0), speed_with(64));
    assert!(laden < empty * 0.9, "sixty-four ore cost nothing: {empty} empty, {laden} laden");
}

#[test]
fn a_horse_killed_under_its_load_leaves_the_saddle_the_bags_and_every_stack() {
    let mut animals = Animals::seeded(15);
    let horse = saddled_horse(&mut animals);
    let mut bags = primitive_shared::inventory::Inventory::new();
    bags.add(BLOCK_COPPER_ORE, 30);
    animals.gear_for_test(horse).expect("gear").bags = Some(bags);
    animals.hurt(horse, 10_000.0).expect("it did not die");
    let spilled = animals.take_spilled();
    let all: Vec<(primitive_shared::types::BlockId, u32, u32)> = spilled.into_iter().flat_map(|(_, left)| left).collect();
    assert!(all.contains(&(BLOCK_SADDLE, 1, 0)) && all.contains(&(BLOCK_SADDLEBAGS, 1, 0)), "the tack vanished: {all:?}");
    assert_eq!(all.iter().filter(|(b, _, _)| *b == BLOCK_COPPER_ORE).map(|(_, n, _)| n).sum::<u32>(), 30);
}

#[test]
fn a_knife_takes_the_bags_off_a_living_horse_with_their_load_and_then_the_saddle() {
    let mut animals = Animals::seeded(15);
    let horse = saddled_horse(&mut animals);
    let mut bags = primitive_shared::inventory::Inventory::new();
    bags.add(BLOCK_COPPER_ORE, 30);
    animals.gear_for_test(horse).expect("gear").bags = Some(bags);
    let eye = (2.0, 22.6, 0.5);
    // A pack with no room: the bags stay on, load and all.
    let refused = animals.unbuckle(horse, eye, |_| false);
    assert!(matches!(refused, Unbuckled::Refused(Notice::PackCannotTakeBags)), "{refused:?}");
    assert!(animals.gear(horse).is_some_and(|g| g.load_kg() > 0.0), "the load went nowhere");
    // Room: the bags come off first, with every stack in them...
    let Unbuckled::Bags(load) = animals.unbuckle(horse, eye, |_| true) else {
        panic!("the bags did not come off");
    };
    assert_eq!(load.count(BLOCK_COPPER_ORE), 30, "the load was not in the bags that came off");
    assert!(animals.gear(horse).is_some_and(|g| g.saddle && g.bags.is_none()));
    // ...then the saddle, and then there is nothing left.
    assert!(matches!(animals.unbuckle(horse, eye, |_| true), Unbuckled::Saddle));
    assert_eq!(animals.gear(horse).map(|g| g.tack()), Some(0), "the horse still wears something");
    assert!(matches!(animals.unbuckle(horse, eye, |_| true), Unbuckled::Refused(Notice::NothingToUnbuckle)));
    // The saddle goes back on, as it came off.
    assert_eq!(animals.tend(horse, eye, Some(BLOCK_SADDLE)), Tended::Saddled);
}

#[test]
fn nothing_comes_off_a_horse_somebody_is_riding() {
    let mut animals = Animals::seeded(15);
    let horse = saddled_horse(&mut animals);
    assert!(matches!(animals.mount(horse, RIDER, (1.5, 21.0, 0.5)), Mounting::Riding { .. }));
    assert!(matches!(animals.unbuckle(horse, (2.0, 22.6, 0.5), |_| true), Unbuckled::Refused(Notice::SomebodyOnIt)));
    assert!(animals.gear(horse).is_some_and(|g| g.saddle), "the saddle came off under its rider");
}

#[test]
fn a_kept_horse_left_out_in_the_rain_loses_condition_and_one_under_a_roof_does_not() {
    let world = meadow(20);
    // A slab of stone over the second horse's stall.
    for z in 5..=7 {
        for x in 5..=7 {
            world.put(x, 24, z, BLOCK_STONE);
        }
    }
    let mut animals = Animals::seeded(16);
    let out = animals.spawn(Species::Horse, (-5.5, 21.0, -5.5)).expect("a horse");
    let stabled = animals.spawn(Species::Horse, (6.5, 21.0, 6.5)).expect("a horse");
    for horse in [out, stabled] {
        animals.keep_for_test(horse, tame());
    }
    animals.rain(true);
    animals.calendar(0.0);
    animals.calendar(1.0);
    animals.step(&world, &watcher(), 0.05, NOON);
    let condition = |h| animals.keeping(h).expect("kept").condition;
    assert!(
        condition(out) < condition(stabled) - 0.3,
        "the rain cost nothing: {} out, {} under a roof",
        condition(out),
        condition(stabled)
    );
}

#[test]
fn a_stallion_goes_after_a_mare_that_has_strayed_and_a_mare_in_his_place_does_not() {
    // The same herd twice, from the same seed: once with the fourth horse
    // its stallion, once without.
    let closest = |is_stallion: bool| {
        let world = meadow(60);
        let mut animals = Animals::seeded(17);
        // Twelve seconds outlast `SPAWN_INTERVAL` (eight): a spawn drawn
        // halfway through moves the random stream the two runs share, and
        // the comparison is of the stallion, not of what the spawner drew.
        animals.hold_spawning();
        let lead = animals.spawn(Species::Horse, (0.5, 21.0, 0.5)).expect("a horse");
        let _mare = animals.spawn(Species::Horse, (2.5, 21.0, 0.5)).expect("a horse");
        let stray = animals.spawn(Species::Horse, (16.5, 21.0, 16.5)).expect("a horse");
        let fourth = animals.spawn(Species::Horse, (1.5, 21.0, 2.5)).expect("a horse");
        if is_stallion {
            animals.make_stallion_for_test(fourth);
            assert!(animals.is_stallion(fourth) && !animals.is_stallion(lead));
        }
        let gap = |a: &Animals| {
            let (s, m) = (a.position(fourth).expect("the fourth"), a.position(stray).expect("the mare"));
            (s.0 - m.0).hypot(s.2 - m.2)
        };
        let mut nearest = gap(&animals);
        for _ in 0..(12.0 / 0.05) as usize {
            animals.step(&world, &watcher(), 0.05, NOON);
            nearest = nearest.min(gap(&animals));
        }
        nearest
    };
    let (stallion, mare) = (closest(true), closest(false));
    // To within `STRAY` of her and a stride, which is where the herd's own
    // rules take over: he goes to her, not onto her.
    assert!(stallion <= STRAY + 2.5, "the stallion never went for the stray: at best {stallion}");
    assert!(mare > STRAY + 2.5, "a plain mare went after the stray as well: {mare}");
}

#[test]
fn a_saddled_horse_and_its_load_come_back_from_the_herd_file_and_a_version_one_file_still_loads() {
    let mut animals = Animals::seeded(18);
    let horse = saddled_horse(&mut animals);
    let mut bags = primitive_shared::inventory::Inventory::new();
    bags.add(BLOCK_COPPER_ORE, 12);
    animals.gear_for_test(horse).expect("gear").bags = Some(bags);
    let dir = std::env::temp_dir().join(format!("primitive-horse-herd-{}", std::process::id()));
    assert_eq!(animals.save_herd(&dir).expect("written"), 1);
    let mut again = Animals::seeded(19);
    assert_eq!(again.load_herd(&dir).expect("read"), 1);
    let world = meadow(10);
    again.step(&world, &[(RIDER, (2.0, 21.0, 0.5))], 0.05, NOON);
    let back = again.ids().into_iter().find(|&id| again.horse_at(id).is_some()).expect("the horse did not come back");
    let gear = again.gear_for_test(back).expect("gear");
    assert!(gear.saddle, "the saddle did not come back");
    assert_eq!(gear.bags.as_ref().map(|b| b.count(BLOCK_COPPER_ORE)), Some(12), "the load did not come back");

    // The shape before the horse, written as it was written then.
    #[derive(serde::Serialize)]
    struct RecordV1 {
        species: Species,
        position: (f64, f64, f64),
        yaw: f32,
        health: f32,
        growth: f32,
        birth_rest: f32,
        mother: Option<u32>,
        keep: husbandry::Keeping,
        parked_on: Option<f32>,
    }
    #[derive(serde::Serialize)]
    struct FileV1 {
        version: u32,
        day: f32,
        animals: Vec<RecordV1>,
    }
    let old = FileV1 {
        version: 1,
        day: 0.0,
        animals: vec![RecordV1 {
            species: Species::Sheep,
            position: (1.5, 21.0, 1.5),
            yaw: 0.0,
            health: 10.0,
            growth: youth::GROWN,
            birth_rest: 0.0,
            mother: None,
            keep: tame(),
            parked_on: None,
        }],
    };
    std::fs::write(dir.join("herd.bin"), bincode::serialize(&old).unwrap()).unwrap();
    assert_eq!(Animals::seeded(20).load_herd(&dir).expect("read"), 1, "a version-one flock was lost");
    let _ = std::fs::remove_dir_all(&dir);
}

/// **What an old save left in a horse's bags is read as what it is now**,
/// as a pack's and a chest's always were (`Inventory::sanitize`): a barter
/// stall carried in saddlebags comes back a chest (`types::retired_as`). The
/// herd file was the one store of things carried that skipped the repair,
/// so a stall packed on a horse before the stall was struck out came back an
/// id with no block -- a square of nothing that could be neither set down
/// nor made into anything.
#[test]
fn a_barter_stall_packed_on_a_horse_in_an_old_save_comes_back_a_chest() {
    use primitive_shared::types::{block_kind, BLOCK_CHEST, RETIRED_STALL};
    let mut animals = Animals::seeded(28);
    let horse = saddled_horse(&mut animals);
    let mut bags = primitive_shared::inventory::Inventory::new();
    assert!(bags.put_in_slot(0, primitive_shared::inventory::Stack::new(RETIRED_STALL, 1)).is_none());
    animals.gear_for_test(horse).expect("gear").bags = Some(bags);
    let dir = std::env::temp_dir().join(format!("primitive-horse-stall-{}", std::process::id()));
    assert_eq!(animals.save_herd(&dir).expect("written"), 1);
    let mut again = Animals::seeded(29);
    assert_eq!(again.load_herd(&dir).expect("read"), 1);
    let _ = std::fs::remove_dir_all(&dir);
    again.step(&meadow(10), &[(RIDER, (2.0, 21.0, 0.5))], 0.05, NOON);
    let back = again.ids().into_iter().find(|&id| again.horse_at(id).is_some()).expect("the horse did not come back");
    let bags = again.gear_for_test(back).expect("gear").bags.clone().expect("the bags");
    let carried: Vec<_> = bags.slots().iter().flatten().map(|s| block_kind(s.block)).collect();
    assert_eq!(carried, vec![BLOCK_CHEST], "the stall in the bags came back as {carried:?}");
}

#[test]
fn a_horse_starved_wild_under_its_bags_does_not_take_the_load_out_of_the_save() {
    // **The herd file is every animal with a keeping, and the tack is
    // only on such an animal while it stays kept.** A tame horse left with
    // nothing to eat goes wild (`Keeping::pass`, `LEAVES_BELOW`) and, its
    // trust gone, is forgotten (`keep_the_kept`: `animal.keep = None`) --
    // with its saddle and its loaded bags still on it. `save_herd` filters
    // on `keep.is_some()`, so the next save writes a world without it, and
    // nothing spills the gear when the keeping goes: thirty kilos of ore
    // and the tack leave the game at the next restart (or the moment it is
    // far enough from everybody to be despawned as the wild horse it is).
    let world = TestWorld::default();
    for z in -10..=10 {
        for x in -10..=10 {
            world.put(x, 20, z, BLOCK_STONE);
            for y in 21..30 {
                world.put(x, y, z, BLOCK_AIR);
            }
        }
    }
    let mut animals = Animals::seeded(21);
    let horse = saddled_horse(&mut animals);
    animals.keep_for_test(horse, Keeping { trust: 0.3, tame: true, hunger: 5.0, well_fed: 0.0, ..tame() });
    let mut bags = primitive_shared::inventory::Inventory::new();
    bags.add(BLOCK_COPPER_ORE, 12);
    animals.gear_for_test(horse).expect("gear").bags = Some(bags);

    animals.calendar(0.0);
    animals.calendar(4.0);
    animals.step(&world, &watcher(), 0.05, NOON);
    // The premise: nobody's horse now.
    assert!(animals.keeping(horse).is_none(), "the starved horse was not forgotten: {:?}", animals.keeping(horse));

    let spilled: u32 = animals
        .take_spilled()
        .into_iter()
        .flat_map(|(_, left)| left)
        .filter(|(block, _, _)| *block == BLOCK_COPPER_ORE)
        .map(|(_, n, _)| n)
        .sum();
    let dir = std::env::temp_dir().join(format!("primitive-horse-wild-{}", std::process::id()));
    animals.save_herd(&dir).expect("written");
    let mut again = Animals::seeded(22);
    again.load_herd(&dir).expect("read");
    again.step(&world, &[(RIDER, (2.0, 21.0, 0.5))], 0.05, NOON);
    let _ = std::fs::remove_dir_all(&dir);
    let saved: u32 = again
        .ids()
        .into_iter()
        .filter_map(|id| again.gear(id))
        .filter_map(|gear| gear.bags.map(|bags| bags.count(BLOCK_COPPER_ORE)))
        .sum();
    assert_eq!(spilled + saved, 12, "the ore went wild with the horse: {spilled} spilled, {saved} came back from the save");
}
