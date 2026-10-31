//! The senses -- sight, hearing, the wind -- and what an animal makes of
//! what it noticed: the tests of the senses in `mind.rs`. A child of
//! `animals::tests`, so the meadows and the helpers above are in scope.

use super::*;
// Helpers of the sibling sections, which these tests stand in the same
// places as: the wood and the shore of the birds, the swing of the pack.
use super::birds::{shore, wood};
use super::hunter::swing;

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
pub(super) fn noticed_at(species: Species, speed: f32, behind: bool, sure: bool) -> f32 {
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
pub(super) const NOMINAL_SPRINT_SPEED_FOR_TESTS: f32 = primitive_shared::animals::NOMINAL_SPRINT_SPEED;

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
