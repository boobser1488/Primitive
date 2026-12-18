use crate::acts::creatures::butchering_tests::{a_hunter, errors, hold, on_the_ground, FLOOR};
use super::*;
use primitive_shared::animals::Species;
use primitive_shared::crafting::RECIPES;
use primitive_shared::inventory::Stack;
use primitive_shared::types::{
    tool_durability, BlockId, BLOCK_BRONZE_KNIFE, BLOCK_COPPER_KNIFE,
    BLOCK_FIBER, BLOCK_FLINT, BLOCK_FLINT_FLAKE, BLOCK_FLINT_KNIFE, BLOCK_FLINT_SPEAR,
    BLOCK_IRON_KNIFE, BLOCK_PEBBLE, BLOCK_SEEDS, BLOCK_TALL_GRASS, BLOCK_WEDGED_AXE,
};

fn index_of(name: &str) -> usize {
    RECIPES
        .iter()
        .position(|r| r.name == name)
        .unwrap_or_else(|| panic!("no recipe called {name:?}"))
}

fn count_in_pack(handle: &Arc<players::PlayerHandle>, block: BlockId) -> u32 {
    handle.state.lock().unwrap().inventory.count(block)
}

/// How worn the thing in the hand is.
fn wear_of_held(handle: &Arc<players::PlayerHandle>) -> u32 {
    handle.state.lock().unwrap().inventory.slots()[0]
        .expect("nothing in the hand")
        .damage
}


#[test]
fn knapping_on_the_server_shatters_some_of_the_flint_and_says_so() {
    // The die lives in `craft_for` and nowhere else, so this is the
    // one place it can be seen rolling. Sixty-four blows at a
    // thirty-five per cent chance: the odds of all of them landing
    // are under one in a hundred billion, and of all of them
    // shattering under one in ten to the twenty-ninth, so both
    // counts being non-zero is a certainty and not a flake.
    let (ctx, handle, mut rx) = a_hunter();
    handle.state.lock().unwrap().inventory.add(BLOCK_FLINT, 64);

    let crafts = craft_for(&ctx, &handle, index_of("flint flakes"), 64);

    assert_eq!(crafts.ran(), 64, "a shattered nodule stopped the run");
    assert!(crafts.made > 0, "sixty-four nodules and not one came apart clean");
    assert!(crafts.failed > 0, "sixty-four nodules and not one shattered");
    assert_eq!(count_in_pack(&handle, BLOCK_FLINT), 0, "a shattered nodule was given back");
    assert_eq!(
        count_in_pack(&handle, BLOCK_FLINT_FLAKE),
        3 * crafts.made,
        "the flakes do not match the blows that landed"
    );
    // ...and the player was told, in the channel every refusal uses.
    let said = errors(&mut rx);
    assert!(
        said.iter().any(|e| e.contains("Shattered")),
        "flint vanished without a word: {said:?}"
    );

    // A row with no chance on it never fails, however many times it
    // is run: pecking a stone head is not knapping.
    handle.state.lock().unwrap().inventory.add(BLOCK_PEBBLE, 24);
    let ground = craft_for(&ctx, &handle, index_of("axe head"), 8);
    assert_eq!(ground, Crafts { made: 8, failed: 0, told: false });
    assert_eq!(count_in_pack(&handle, primitive_shared::types::BLOCK_STONE_AXE_HEAD), 8);
    assert!(errors(&mut rx).is_empty(), "pecking stone said something");
}

#[test]
fn a_branch_a_stone_and_a_log_hurt_an_animal_more_than_a_fist_and_less_than_a_spear() {
    // The owner's complaint was that a log or a branch did next to nothing:
    // each was the fist's 1.5. Now each is its own shape and weight
    // (`combat::Heft`), and the spear is still the thing to hunt with.
    use primitive_shared::types::{BLOCK_BERRIES, BLOCK_LOG, BLOCK_STICK, BLOCK_STONE_PICKAXE};
    let fist = hunting_damage(None);
    let spear = hunting_damage(Some(BLOCK_FLINT_SPEAR));
    for thing in [BLOCK_STICK, BLOCK_PEBBLE, BLOCK_LOG] {
        let blow = hunting_damage(Some(thing));
        assert!(blow > fist * 1.3, "{} hits a deer for {blow}", primitive_shared::types::block_name(thing));
        assert!(blow < spear / 3.0, "{} hunts like a spear", primitive_shared::types::block_name(thing));
    }
    assert!(hunting_damage(Some(BLOCK_LOG)) > hunting_damage(Some(BLOCK_STICK)));
    // ...and what was a fist is still one, and a tool is where it was.
    assert_eq!(hunting_damage(Some(BLOCK_BERRIES)), fist);
    assert_eq!(hunting_damage(Some(BLOCK_STONE_PICKAXE)), fist * 1.5);
}

#[test]
fn an_axe_hurts_an_animal_half_again_what_a_knife_of_its_metal_does_and_less_than_a_spear_of_it() {
    use primitive_shared::types::{BLOCK_COPPER_AXE, BLOCK_IRON_AXE, BLOCK_IRON_SPEAR, BLOCK_STONE_AXE};
    let ratio = hunting_damage(Some(BLOCK_COPPER_AXE)) / hunting_damage(Some(BLOCK_COPPER_KNIFE));
    assert!((ratio - 1.5).abs() < 1e-4, "a copper axe hits {ratio} times a copper knife");
    // The first axe a player makes is no worse at a deer than the first knife.
    assert!(hunting_damage(Some(BLOCK_STONE_AXE)) >= hunting_damage(Some(BLOCK_FLINT_KNIFE)), "a stone axe is weaker than a flint knife");
    assert!(hunting_damage(Some(BLOCK_IRON_AXE)) < hunting_damage(Some(BLOCK_IRON_SPEAR)), "an iron axe out-hunts an iron spear");
}

#[test]
fn a_spear_hurts_more_than_any_knife() {
    // The spear is a weapon and the knives are tools that will do
    // for a hunt: it stands above the whole ladder of them, the iron
    // one included, because a thrust is the haft's weight and no
    // metal in the point adds to that. See `hunting_damage`.
    let spear = hunting_damage(Some(BLOCK_FLINT_SPEAR));
    for knife in [BLOCK_FLINT_KNIFE, BLOCK_COPPER_KNIFE, BLOCK_BRONZE_KNIFE, BLOCK_IRON_KNIFE] {
        assert!(
            spear > hunting_damage(Some(knife)),
            "{} out-hunts a spear",
            primitive_shared::types::block_name(knife)
        );
    }
    assert!(spear > hunting_damage(Some(BLOCK_WEDGED_AXE)), "an axe out-hunts a spear");
    assert!(spear > hunting_damage(None));
    // **A deer used to fall to one thrust, and it does not any
    // more.** This line was `spear >= Species::Deer.health()`, and
    // that was the sentence which made carrying a spear instead of a
    // second tool a decision. `animals::TOUGHNESS` -- five times the
    // health, asked for in those words -- made it seven thrusts, and
    // nothing in `hunting_damage` moved: what a spear is worth is
    // exactly what it was, and what it is worth it against is five
    // times as much.
    //
    // What survives, and what this now says, is the claim the spear
    // exists for: it is far and away the fastest thing a hunter can
    // carry, and a deer is still an animal you take rather than one
    // you wear down. Half a knife's thrusts and under eight of its
    // own; the exact counts are pinned in
    // `animals::tests::what_five_times_the_health_costs_in_blows`,
    // which is where a hunt that has become a chore shows up.
    let thrusts = |damage: f32| Species::Deer.health() / Species::Deer.hurt_by(damage);
    let with_a_spear = thrusts(spear);
    assert!(
        with_a_spear * 2.0 < thrusts(hunting_damage(Some(BLOCK_FLINT_KNIFE))),
        "a spear is {with_a_spear:.1} thrusts on a deer against a flint knife's {:.1}",
        thrusts(hunting_damage(Some(BLOCK_FLINT_KNIFE)))
    );
    assert!(
        with_a_spear < 8.0,
        "a deer takes {with_a_spear:.1} spear thrusts, which is a chore rather than a hunt"
    );

    // ...and it wears like a knife: a thrust that lands costs the
    // point, so seventy thrusts is a spear and then it is a stick.
    assert!(tool_durability(BLOCK_FLINT_SPEAR).is_some(), "a spear never wears out");
    let (ctx, handle, _rx) = a_hunter();
    hold(&handle, Some(Stack::new(BLOCK_FLINT_SPEAR, 1)));
    let id = ctx
        .animals
        .lock()
        .unwrap()
        .spawn(Species::Hare, (0.5, FLOOR as f32 + 1.0, 0.5))
        .expect("a hare");
    handle.state.lock().unwrap().last_swing = None;
    attack_animal(&ctx, &handle, id, None);
    assert!(ctx.animals.lock().unwrap().is_empty(), "one thrust did not kill a hare");
    assert_eq!(wear_of_held(&handle), 1, "the thrust that landed did not wear the point");
}

#[test]
fn a_tuft_gives_fibre_one_time_in_two_and_nothing_else_at_all() {
    // Decided by where the tuft grew, so the meadow cannot be
    // farmed by standing over one cell and breaking the same grass
    // again. Four hundred tufts, three cells apart so no two drops
    // land close enough to be merged.
    //
    // **And no seed.** One tuft in four used to carry one, which
    // made a field something a player already had rather than
    // something they went and found; seed comes off wild wheat now.
    // This is the test that goes red if it ever comes back.
    let (ctx, _handle, _rx) = a_hunter();
    let cells: Vec<(i32, i32, i32)> = (0..20)
        .flat_map(|i| (0..20).map(move |j| (i * 3, FLOOR + 1, j * 3)))
        .collect();
    for &at in &cells {
        spawn_block_drop(&ctx, BLOCK_TALL_GRASS, at);
    }
    let dropped = on_the_ground(&ctx);
    let fibre: u32 = dropped.iter().filter(|(b, _)| *b == BLOCK_FIBER).map(|(_, n)| n).sum();
    let seeds: u32 = dropped.iter().filter(|(b, _)| *b == BLOCK_SEEDS).map(|(_, n)| n).sum();
    let tufts = cells.len() as u32;
    assert!(
        (tufts * 2 / 5..=tufts * 3 / 5).contains(&fibre),
        "{fibre} fibre from {tufts} tufts is not one in two"
    );
    assert_eq!(seeds, 0, "a meadow is still handing out seed");
    for &at in &cells {
        assert_eq!(fibrous(at), fibrous(at));
    }
}

#[test]
fn a_harvest_gives_back_the_seed_it_grew_from() {
    // Through the one function every broken block's drop goes
    // through, a player's break and a mod's alike. Ripe wheat is grain
    // *and* its seed; green wheat is only its seed; ripe cotton is two
    // bolls and a seed; a wild stand of cotton is a boll and a seed.
    use primitive_shared::types::{
        BlockId, BLOCK_COTTON, BLOCK_COTTON_RIPE, BLOCK_COTTON_SEEDS, BLOCK_GRAIN, BLOCK_WHEAT,
        BLOCK_WHEAT_RIPE, BLOCK_WILD_COTTON,
    };
    let dropped = |broken: BlockId| {
        let (ctx, _handle, _rx) = a_hunter();
        spawn_block_drop(&ctx, broken, (0, FLOOR + 1, 0));
        let mut got = on_the_ground(&ctx);
        got.sort();
        got
    };
    let sorted = |mut want: Vec<(BlockId, u32)>| {
        want.sort();
        want
    };
    assert_eq!(
        dropped(BLOCK_WHEAT_RIPE),
        sorted(vec![(BLOCK_GRAIN, 1), (BLOCK_SEEDS, 1)]),
        "ripe wheat did not give its grain and its seed"
    );
    assert_eq!(dropped(BLOCK_WHEAT), vec![(BLOCK_SEEDS, 1)], "green wheat gave more than its seed");
    assert_eq!(
        dropped(BLOCK_COTTON_RIPE),
        sorted(vec![(BLOCK_COTTON, 2), (BLOCK_COTTON_SEEDS, 1)]),
        "ripe cotton did not give two bolls and a seed"
    );
    assert_eq!(
        dropped(BLOCK_WILD_COTTON),
        sorted(vec![(BLOCK_COTTON, 1), (BLOCK_COTTON_SEEDS, 1)]),
        "a wild stand of cotton kept its seed"
    );
}

#[test]
fn turning_earth_says_whether_there_is_water_close_by() {
    // Every soil, both ways: the wet line and the dry line differ, the
    // dry one says so, and the soil's own words are still in it.
    use primitive_shared::worldgen::Fertility;
    for soil in [Fertility::Rich, Fertility::Ordinary, Fertility::Poor] {
        let (wet, dry) = (format!("{:?}", field_note(soil, true)), format!("{:?}", field_note(soil, false)));
        assert_ne!(wet, dry, "a farmer cannot tell a wet field from a dry one");
        assert!(dry.ends_with("Dry"), "{dry:?} does not say the field is dry");
        assert!(wet.ends_with("Watered"), "{wet:?} says a watered field is dry");
    }
    assert!(format!("{:?}", field_note(Fertility::Rich, false)).starts_with("Rich"));
    assert!(format!("{:?}", field_note(Fertility::Poor, true)).starts_with("Thin"));
}
