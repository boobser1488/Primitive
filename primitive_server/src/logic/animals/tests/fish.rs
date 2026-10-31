//! The water's animals: the tests of `fish.rs`. A child of
//! `animals::tests`, so the meadows and the helpers above are in scope.

use super::*;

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
