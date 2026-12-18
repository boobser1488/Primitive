//! The bird and its nest, and the gull: tests of `flight.rs`, beside the ones
//! in `flight_tests.rs`. A child of `animals::tests`, so the meadows and the
//! helpers above are in scope.

use super::*;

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
pub(super) fn wood(span: i32) -> TestWorld {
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
    // A predator flushing the bird at dawn is not evidence it woke
    // to forage. Give this clock test the one bird it describes.
    animals.hold_spawning();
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
        // Follow at the same unobtrusive distance. From a fixed lookout
        // a bird flying away could cross the 96-block unloading radius
        // and disappear from this test with all its health intact.
        let at = animals.find(id).expect("alive").at();
        animals.step(&world, &player((at.0, 21.0, at.2 + 70.0)), 0.05, NOON);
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
pub(super) fn shore(span: i32) -> TestWorld {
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
