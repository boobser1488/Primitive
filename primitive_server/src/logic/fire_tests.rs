use primitive_shared::types::{BLOCK_COAL, BLOCK_LOG, BLOCK_PLANKS, BLOCK_STICK};
use super::*;
use crate::logic::falling::tests::TestWorld;
use primitive_shared::types::{
    BLOCK_AIR, BLOCK_CAMPFIRE, BLOCK_CAMPFIRE_LIT, BLOCK_COBBLESTONE, BLOCK_KILN,
    BLOCK_KILN_LIT,
};

/// A kiln that has burnt out has to come back as a kiln.
///
/// It came back as a campfire until `burnt_out` existed, which is
/// the kind of mistake a second hearth invites and nothing else
/// would have caught: a player's furnace quietly becoming a ring of
/// sticks the first time they walked away from it.
#[test]
fn a_kiln_that_burns_out_is_still_a_kiln() {
    let world = TestWorld::default();
    world.put(AT.0, AT.1, AT.2, BLOCK_KILN_LIT);
    let mut fires = Fires::new();
    fires.on_block_changed(AT.0, AT.1, AT.2);
    fires.step(&world, 0.0, 64);
    let changes = fires.step(&world, INITIAL_FUEL_SECONDS + 1.0, 64);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].block_id, BLOCK_KILN);
    assert_eq!(world.get(AT.0, AT.1, AT.2), BLOCK_KILN);
}

const AT: FirePos = (4, 20, -7);

fn lit_world() -> TestWorld {
    let world = TestWorld::default();
    world.put(AT.0, AT.1, AT.2, BLOCK_CAMPFIRE_LIT);
    world
}

#[test]
fn a_fire_burns_down_and_goes_out() {
    let world = lit_world();
    let mut fires = Fires::new();
    assert!(fires.light(AT));
    assert_eq!(fires.len(), 1);

    // Nothing happens for most of its life.
    let changes = fires.step(&world, INITIAL_FUEL_SECONDS - 1.0, 16);
    assert!(changes.is_empty(), "it went out early");
    assert!(fires.fuel_left(AT).is_some_and(|f| f > 0.0));

    let changes = fires.step(&world, 2.0, 16);
    assert_eq!(changes.len(), 1, "it never went out");
    // ...as a ring burnt out (`campfire::BURNT`), ash where the wood was.
    assert_eq!(changes[0].block_id, BLOCK_CAMPFIRE | primitive_shared::campfire::BURNT);
    assert_eq!(world.get(AT.0, AT.1, AT.2), BLOCK_CAMPFIRE | primitive_shared::campfire::BURNT);
    assert!(fires.is_empty());
}

/// Green wood on the fire is smoke for as long as it burns
/// (`Fires::smoulder`), and not a second longer: the smoulder burns down
/// with the fire, and a fire on dry wood after it smokes as a dry one.
#[test]
fn a_fire_smoulders_while_its_green_wood_burns_and_then_stops() {
    let world = lit_world();
    let mut fires = Fires::new();
    fires.light(AT);
    assert!(fires.smouldering_cells().is_empty(), "a fire laid dry smoulders");
    assert!(fires.feed(AT, 300.0));
    fires.smoulder(AT, 20.0);
    assert_eq!(fires.smouldering_cells(), vec![AT]);
    let _ = fires.step(&world, 10.0, 16);
    assert_eq!(fires.smouldering_cells(), vec![AT], "the green wood burnt away in half its time");
    let _ = fires.step(&world, 11.0, 16);
    assert!(fires.smouldering_cells().is_empty(), "the smoke outlived the green wood");
}

#[test]
fn lighting_a_fire_that_is_already_lit_costs_nothing() {
    // Two players striking the same fire in one tick: the second one
    // must not spend their flint on it.
    let mut fires = Fires::new();
    assert!(fires.light(AT));
    assert!(!fires.light(AT));
    assert_eq!(fires.fuel_left(AT), Some(INITIAL_FUEL_SECONDS));
}

#[test]
fn feeding_it_buys_time_and_stops_at_the_cap() {
    let mut fires = Fires::new();
    fires.light(AT);
    assert!(fires.feed(AT, 300.0));
    assert_eq!(fires.fuel_left(AT), Some(INITIAL_FUEL_SECONDS + 300.0));

    // A stack of coal does not make an eternal fire.
    for _ in 0..40 {
        fires.feed(AT, 300.0);
    }
    assert_eq!(fires.fuel_left(AT), Some(MAX_FUEL_SECONDS));
    assert!(!fires.feed(AT, 300.0), "a full fire took the log anyway");
}

#[test]
fn a_cold_hearth_cannot_be_fed() {
    // Piling wood onto an unlit fire and watching it vanish is the
    // sort of thing a player does once and never trusts again.
    let mut fires = Fires::new();
    assert!(!fires.feed(AT, 300.0));
    assert!(fires.is_empty());
}

#[test]
fn rain_puts_out_what_it_can_reach_and_leaves_the_rest() {
    let sheltered: FirePos = (9, 20, 9);
    let world = lit_world();
    world.put(sheltered.0, sheltered.1, sheltered.2, BLOCK_CAMPFIRE_LIT);
    // A roof one block over the second fire.
    world.put(sheltered.0, sheltered.1 + 1, sheltered.2, BLOCK_COBBLESTONE);

    let mut fires = Fires::new();
    fires.light(AT);
    fires.light(sheltered);
    fires.set_weather(Weather::Storm);

    // Long enough for the exposed one to drown, nowhere near long
    // enough for the sheltered one to burn out.
    let mut changes = Vec::new();
    for _ in 0..100 {
        changes.extend(fires.step(&world, 1.0, 16));
    }
    assert_eq!(changes.len(), 1, "the rain took the wrong number of fires");
    assert_eq!(
        (changes[0].global_x, changes[0].global_y, changes[0].global_z),
        AT,
        "the sheltered fire is the one that died"
    );
    assert!(fires.fuel_left(sheltered).is_some(), "a roof did not keep the rain off");
}

#[test]
fn a_fire_in_clear_weather_is_not_hurried() {
    let world = lit_world();
    let mut wet = Fires::new();
    let mut dry = Fires::new();
    wet.light(AT);
    dry.light(AT);
    wet.set_weather(Weather::Rain);
    wet.step(&world, 10.0, 16);
    dry.step(&world, 10.0, 16);
    assert!(
        wet.fuel_left(AT).unwrap() < dry.fuel_left(AT).unwrap(),
        "rain cost the fire nothing"
    );
}

#[test]
fn a_fire_the_world_no_longer_has_is_forgotten() {
    // Somebody broke it, or a falling block landed on it. Holding
    // the entry would be a fire you could warm your hands at through
    // a wall.
    let world = lit_world();
    let mut fires = Fires::new();
    fires.light(AT);
    world.put(AT.0, AT.1, AT.2, BLOCK_AIR);
    fires.on_block_changed(AT.0, AT.1, AT.2);
    fires.step(&world, 0.05, 16);
    assert!(fires.is_empty());
}

#[test]
fn a_fire_this_server_has_never_seen_is_adopted_rather_than_ignored() {
    // A chunk out of a save written before fires had timers, or one
    // lit by a plugin. Without this it burns forever.
    let world = lit_world();
    let mut fires = Fires::new();
    fires.on_block_changed(AT.0, AT.1, AT.2);
    fires.step(&world, 0.05, 16);
    assert_eq!(fires.len(), 1);
    assert!(fires.fuel_left(AT).is_some_and(|f| f > 0.0));
}

#[test]
fn the_scan_says_which_fires_rather_than_only_whether() {
    // What `heat_within_reach` is built on. The map stores positions
    // and fuel and deliberately does not know what is burning at
    // each -- the caller looks that up in the world -- so this has
    // to hand back the cells rather than a yes or no, or a kiln and
    // a campfire are the same answer.
    let world = TestWorld::default();
    let hearth = (10, 20, 10);
    let forge = (12, 20, 10);
    world.put(hearth.0, hearth.1, hearth.2, BLOCK_CAMPFIRE_LIT);
    world.put(forge.0, forge.1, forge.2, BLOCK_KILN_LIT);
    let mut fires = Fires::new();
    fires.on_block_changed(hearth.0, hearth.1, hearth.2);
    fires.on_block_changed(forge.0, forge.1, forge.2);
    fires.step(&world, 0.05, 16);

    let standing = (11.5, 20.0, 10.5);
    let mut found: Vec<FirePos> = fires.within(standing, 3.0).collect();
    found.sort();
    assert_eq!(found, [hearth, forge], "one of the two fires went missing");
    // ...and the kinds are the world's to answer, which is the whole
    // arrangement.
    assert_eq!(world.get(forge.0, forge.1, forge.2), BLOCK_KILN_LIT);
    // Far enough off, and neither is in reach.
    assert_eq!(fires.within((40.0, 20.0, 10.5), 3.0).count(), 0);
}

#[test]
fn the_reconciliation_respects_its_budget() {
    // The `CellMechanic` contract: a player hollowing out a hillside
    // queues thousands of cells, and a tick that drains all of them
    // is a tick that takes a second.
    let world = TestWorld::default();
    let mut fires = Fires::new();
    for i in 0..5000 {
        fires.on_block_changed(i, 30, 0);
    }
    fires.step(&world, 0.05, 64);
    assert_eq!(fires.pending(), 5000 - 64);
}

#[test]
fn standing_next_to_a_fire_is_a_question_with_a_radius() {
    let mut fires = Fires::new();
    fires.light((10, 20, 10));
    // Feet on the block beside it.
    assert!(fires.any_within((11.5, 20.0, 10.5), 3.0));
    assert!(fires.any_within((10.5, 20.0, 10.5), 3.0));
    // Across the room.
    assert!(!fires.any_within((20.0, 20.0, 10.5), 3.0));
    // ...and up a ladder.
    assert!(!fires.any_within((10.5, 40.0, 10.5), 3.0));
}

#[test]
fn only_what_actually_burns_is_fuel() {
    assert!(is_fuel(BLOCK_COAL));
    assert!(is_fuel(BLOCK_LOG));
    assert!(is_fuel(BLOCK_STICK));
    assert!(!is_fuel(BLOCK_COBBLESTONE));
    assert!(!is_fuel(primitive_shared::types::BLOCK_WATER));
    // ...and the ordering is the real one.
    assert!(fuel_value(BLOCK_COAL) > fuel_value(BLOCK_LOG));
    assert!(fuel_value(BLOCK_LOG) > fuel_value(BLOCK_PLANKS));
    assert!(fuel_value(BLOCK_PLANKS) > fuel_value(BLOCK_STICK));
}

#[test]
fn fires_survive_a_restart_with_the_fuel_they_had() {
    let dir = std::env::temp_dir().join(format!("primitive-fires-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let mut fires = Fires::new();
    fires.light(AT);
    fires.feed(AT, 100.0);
    let expected = fires.fuel_left(AT).expect("burning");
    assert!(fires.is_dirty());
    assert_eq!(fires.save(&dir).expect("save"), 1);
    assert!(!fires.is_dirty(), "a save left the map dirty");

    let mut restored = Fires::new();
    assert_eq!(restored.load(&dir).expect("load"), 1);
    assert_eq!(restored.fuel_left(AT), Some(expected));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_world_with_no_fire_file_simply_has_no_fires() {
    let mut fires = Fires::new();
    let nowhere = std::env::temp_dir().join("primitive-fires-that-do-not-exist");
    let _ = std::fs::remove_dir_all(&nowhere);
    assert_eq!(fires.load(&nowhere).expect("a missing file is not an error"), 0);
    assert!(fires.is_empty());
}

/// Steps the fires a tick at a time, the way the server does, and
/// collects what went out.
fn run(fires: &mut Fires, world: &TestWorld, seconds: f32) -> Vec<BlockChange> {
    let mut changes = Vec::new();
    let mut left = seconds;
    while left > 1e-4 {
        let dt = left.min(0.05);
        changes.extend(fires.step(world, dt, 64));
        left -= dt;
    }
    changes
}

const CHARCOAL_C: f32 = 1350.0;

#[test]
fn a_fire_climbs_to_the_heat_of_what_it_burns_and_no_higher() {
    let world = lit_world();
    let mut fires = Fires::new();
    fires.light(AT);
    assert_eq!(fires.degrees(AT), 0.0, "a struck fire started hot");
    run(&mut fires, &world, 1.0);
    let early = fires.degrees(AT);
    assert!(
        early > 0.0 && early < LAID_FIRE_C,
        "it did not climb, or climbed all at once: {early}"
    );
    run(&mut fires, &world, 60.0);
    assert_eq!(fires.degrees(AT), LAID_FIRE_C, "it settled away from its own heat");
}

#[test]
fn a_hotter_fuel_goes_on_at_once_and_a_cooler_one_waits_underneath() {
    let world = lit_world();
    let mut fires = Fires::new();
    fires.light(AT);
    // Nothing that hot is in it, so charcoal is taken now -- not after
    // four minutes of kindling.
    assert!(fires.wants(AT, CHARCOAL_C, 1.0), "charcoal waited behind the kindling");
    assert!(fires.feed_with(AT, 300.0, CHARCOAL_C));
    assert!(!fires.wants(AT, CHARCOAL_C, 1.0), "a second lump went on with the first alight");
    // ...and a fuel cooler than what is burning waits for it.
    assert!(!fires.wants(AT, 600.0, 1.0), "peat went on under a burning fire");

    run(&mut fires, &world, 120.0);
    assert_eq!(fires.degrees(AT), CHARCOAL_C);
    // The charcoal burns first, and the kindling is still there under
    // it -- one lump of charcoal buys three hundred seconds of heat,
    // not the whole fire's worth.
    run(&mut fires, &world, 190.0);
    let left = fires.fuel_left(AT).expect("still burning");
    assert!(
        (225.0..235.0).contains(&left),
        "the kindling burnt with the charcoal: {left} left"
    );
    let now = fires.degrees(AT);
    assert!(
        now < CHARCOAL_C && now > LAID_FIRE_C,
        "it did not start falling back to the kindling's heat: {now}"
    );
}

#[test]
fn a_fire_that_runs_out_stays_hot_for_a_while_and_then_goes_cold() {
    let world = lit_world();
    let mut fires = Fires::new();
    fires.light(AT);
    run(&mut fires, &world, INITIAL_FUEL_SECONDS - 0.5);
    let changes = run(&mut fires, &world, 1.0);
    assert_eq!(changes.len(), 1, "it never went out");

    let warm = fires.degrees(AT);
    assert!(warm > LAID_FIRE_C * 0.9, "it went cold the moment it went out: {warm}");
    assert!(fires.heated_cells().contains(&AT), "the batch has no way to find the heat");
    assert!(fires.fuel_left(AT).is_none(), "embers counted as a flame");
    assert!(
        !fires.any_within((AT.0 as f32 + 0.5, AT.1 as f32, AT.2 as f32 + 0.5), 2.0),
        "embers warm a player like a flame"
    );

    run(&mut fires, &world, LAID_FIRE_C / FALL_PER_SECOND + 1.0);
    assert_eq!(fires.degrees(AT), 0.0);
    assert!(fires.heated_cells().is_empty(), "a cold hearth is still on the list");
}

#[test]
fn relighting_a_warm_hearth_starts_from_its_embers() {
    let world = lit_world();
    let mut fires = Fires::new();
    fires.light(AT);
    run(&mut fires, &world, INITIAL_FUEL_SECONDS + 1.0);
    assert!(fires.fuel_left(AT).is_none());
    let warm = fires.degrees(AT);
    assert!(warm > 0.0);

    world.put(AT.0, AT.1, AT.2, BLOCK_CAMPFIRE_LIT);
    assert!(fires.light(AT));
    assert_eq!(fires.degrees(AT), warm, "a relit hearth started from cold");
}

#[test]
fn rain_cools_an_open_fire_before_it_drowns_it_and_a_roof_keeps_the_heat() {
    let sheltered: FirePos = (9, 20, 9);
    let world = lit_world();
    world.put(sheltered.0, sheltered.1, sheltered.2, BLOCK_CAMPFIRE_LIT);
    world.put(sheltered.0, sheltered.1 + 1, sheltered.2, BLOCK_COBBLESTONE);
    let mut fires = Fires::new();
    for at in [AT, sheltered] {
        fires.light(at);
        fires.feed_with(at, 900.0, CHARCOAL_C);
    }
    run(&mut fires, &world, 60.0);
    assert_eq!(fires.degrees(AT), CHARCOAL_C);

    fires.set_weather(Weather::Storm);
    run(&mut fires, &world, 25.0);
    assert!(fires.fuel_left(AT).is_some(), "the storm put it out before it cooled it");
    assert!(fires.is_wet(AT), "the screen would not say why");
    assert_eq!(
        fires.degrees(AT),
        CHARCOAL_C - RAIN_COOLING_C * Weather::Storm.intensity(),
        "the rain did not cool it by what it should"
    );
    assert!(!fires.is_wet(sheltered));
    assert_eq!(fires.degrees(sheltered), CHARCOAL_C, "a roof did not keep the heat in");
}

#[test]
fn a_kiln_burns_the_same_fuel_hotter_than_a_campfire() {
    let world = lit_world();
    let kiln: FirePos = (12, 20, 10);
    world.put(kiln.0, kiln.1, kiln.2, BLOCK_KILN_LIT);
    let mut fires = Fires::new();
    fires.light(AT);
    fires.light(kiln);
    run(&mut fires, &world, 60.0);
    assert_eq!(fires.degrees(AT), LAID_FIRE_C);
    assert_eq!(fires.degrees(kiln), LAID_FIRE_C + Kind::Kiln.draught());
}

#[test]
fn a_fire_the_world_already_had_alight_is_adopted_hot() {
    // An old save's lit kiln: it was burning, so its batch should not
    // stall for a minute while a fire nobody put out warms up again.
    let world = TestWorld::default();
    world.put(AT.0, AT.1, AT.2, BLOCK_KILN_LIT);
    let mut fires = Fires::new();
    fires.on_block_changed(AT.0, AT.1, AT.2);
    fires.step(&world, 0.05, 16);
    assert_eq!(fires.degrees(AT), LAID_FIRE_C + Kind::Kiln.draught());
}

#[test]
fn fires_survive_a_restart_with_what_they_burn_and_how_hot() {
    let dir = std::env::temp_dir().join(format!("primitive-fires-heat-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let world = lit_world();
    let mut fires = Fires::new();
    fires.light(AT);
    fires.feed_with(AT, 300.0, CHARCOAL_C);
    run(&mut fires, &world, 30.0);
    let (fuel, heat) = (fires.fuel_left(AT).unwrap(), fires.degrees(AT));
    fires.save(&dir).expect("save");

    let mut restored = Fires::new();
    assert_eq!(restored.load(&dir).expect("load"), 1);
    assert_eq!(restored.fuel_left(AT), Some(fuel));
    assert_eq!(restored.degrees(AT), heat, "the fire came back at another heat");
    // ...and it still knows the charcoal from the kindling: a second
    // lump is not wanted, which it would be if the load had been lost.
    assert!(!restored.wants(AT, CHARCOAL_C, 1.0), "the charcoal came back as kindling");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_fire_saved_before_it_had_a_temperature_comes_back_burning_and_hot() {
    let dir = std::env::temp_dir().join(format!("primitive-fires-v1-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Exactly what version 1 wrote: the version, then position and fuel.
    let old = bincode::serialize(&(1u32, vec![(AT, 100.0f32)])).unwrap();
    std::fs::write(dir.join("fires.bin"), old).unwrap();

    let mut fires = Fires::new();
    assert_eq!(fires.load(&dir).expect("load"), 1, "an old fire file was thrown away");
    assert_eq!(fires.fuel_left(AT), Some(100.0));
    assert_eq!(fires.degrees(AT), LAID_FIRE_C);

    let _ = std::fs::remove_dir_all(&dir);
}
