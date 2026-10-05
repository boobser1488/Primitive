use super::*;
use primitive_shared::inventory::Stack;
use primitive_shared::types::{faced, Facing, BLOCK_SET_DOWN};

const AT: SodPos = (5, primitive_shared::showcase::GROUND_Y + 1, -3);
/// Noon on the world's first day: the sun at its height.
const NOON: f32 = 0.5;

fn fair() -> Ambient {
    Ambient { temperature_c: FULL_AT_C, ..Ambient::default() }
}

#[test]
fn peat_in_the_sun_dries_and_in_the_rain_gets_wetter() {
    let sunny = rate(&fair(), Weather::Clear, NOON);
    assert!(sunny > OPEN_AIR, "a sod in the noon sun dried no faster than one in a shed: {sunny}");
    let mut rained_on = fair();
    rained_on.getting_wet = true;
    let rain = rate(&rained_on, Weather::Rain, NOON);
    let storm = rate(&rained_on, Weather::Storm, NOON);
    assert!(rain < 0.0, "rain did not take the drying back: {rain}");
    assert!(storm < rain, "a storm soaked no more than a shower: {storm} against {rain}");
}

#[test]
fn peat_under_a_roof_dries_slower_than_in_the_open_and_the_rain_does_not_reach_it() {
    let mut roofed = fair();
    roofed.sheltered = true;
    let open = rate(&fair(), Weather::Clear, NOON);
    let inside = rate(&roofed, Weather::Clear, NOON);
    assert!(inside > 0.0, "a sod under a roof did not dry at all");
    assert!(inside < open, "a roof dried it as fast as the sun: {inside} against {open}");
    assert!(rate(&roofed, Weather::Storm, NOON) > 0.0, "the storm got under the roof");
}

#[test]
fn snow_and_frost_stop_it_without_soaking_it() {
    let mut snowed_on = fair();
    snowed_on.temperature_c = -6.0;
    snowed_on.getting_wet = true;
    assert_eq!(rate(&snowed_on, Weather::Rain, NOON), 0.0, "a sod under snow moved");
    let mut frost = fair();
    frost.temperature_c = -6.0;
    assert_eq!(rate(&frost, Weather::Clear, NOON), 0.0, "a frozen sod dried");
}

#[test]
fn the_sun_and_the_wind_are_what_the_open_adds() {
    // Midnight has no sun, so it dries slower than noon on the same day.
    let night = rate(&fair(), Weather::Clear, 0.0);
    let noon = rate(&fair(), Weather::Clear, NOON);
    assert!(night > 0.0 && night < noon, "night {night}, noon {noon}");
    assert!(noon <= OPEN_AIR + SUN + WIND + 1e-6);
}

#[test]
fn a_sod_is_wet_then_half_dried_then_a_brick_and_back_to_wet_past_the_middle() {
    assert_eq!(stage(0.0), BLOCK_PEAT);
    assert_eq!(stage(HALF - 0.01), BLOCK_PEAT);
    assert_eq!(stage(HALF), BLOCK_DRYING_PEAT);
    assert_eq!(stage(1.0), BLOCK_DRIED_PEAT);
}

#[test]
fn a_sod_set_down_in_fair_weather_turns_half_dried_and_then_into_fuel() {
    let (world, mut chests) = a_sod_lying_at(AT);
    let fires = Fires::new();
    let mut peat = Peat::new();
    peat.lay(AT, BLOCK_PEAT);
    peat.set_progress(AT, HALF - 0.001);
    let changed = step_a_while(&mut peat, &world, &fires, &mut chests, Weather::Clear);
    assert_eq!(changed, vec![AT], "nobody was told the sod had turned");
    assert_eq!(chests.contents(AT).block_in(0), Some(BLOCK_DRYING_PEAT));

    peat.set_progress(AT, 0.999);
    step_a_while(&mut peat, &world, &fires, &mut chests, Weather::Clear);
    assert_eq!(chests.contents(AT).block_in(0), Some(BLOCK_DRIED_PEAT), "the sod never became fuel");
    assert_eq!(peat.progress_at(AT), None, "a brick was left on the drying list");
}

#[test]
fn a_half_dried_sod_in_the_rain_goes_back_to_a_wet_one() {
    let (world, mut chests) = a_sod_lying_at(AT);
    chests.edit(AT, |store| {
        store.take_slot(0);
        store.put_in_slot(0, Stack::new(BLOCK_DRYING_PEAT, 1));
    });
    let fires = Fires::new();
    let mut peat = Peat::new();
    peat.lay(AT, BLOCK_DRYING_PEAT);
    peat.set_progress(AT, HALF + 0.001);
    // The test world's sky is open over the sod, so a storm reaches it.
    step_a_while(&mut peat, &world, &fires, &mut chests, Weather::Storm);
    let now = chests.contents(AT).block_in(0);
    // A sod the generator put under something would not be rained on;
    // the cell is open sky by construction (see `a_sod_lying_at`).
    assert_eq!(now, Some(BLOCK_PEAT), "the storm left a half-dried sod half dried");
    assert!(peat.progress_at(AT).is_some_and(|p| p < HALF));
}

#[test]
fn a_wet_pot_set_down_in_the_sun_turns_leather_hard_and_then_bone_dry() {
    let (world, mut chests) = a_sod_lying_at(AT);
    chests.edit(AT, |store| {
        store.take_slot(0);
        store.put_in_slot(0, Stack::new(primitive_shared::types::BLOCK_JUG_RAW, 1));
    });
    let fires = Fires::new();
    let mut peat = Peat::new();
    peat.lay(AT, primitive_shared::types::BLOCK_JUG_RAW);
    assert_eq!(peat.progress_at(AT), Some(0.0), "a wet pot was not laid out to dry");
    peat.set_progress(AT, HALF - 0.001);
    let changed = step_a_while(&mut peat, &world, &fires, &mut chests, Weather::Clear);
    assert_eq!(changed, vec![AT], "nobody was told the pot had turned");
    let now = chests.contents(AT).block_in(0).expect("the pot");
    assert_eq!(clay::dryness(now), Dryness::LeatherHard);
    assert_eq!(block_kind(now), primitive_shared::types::BLOCK_JUG_RAW, "drying changed what it is");

    peat.set_progress(AT, 0.999);
    step_a_while(&mut peat, &world, &fires, &mut chests, Weather::Clear);
    assert_eq!(clay::dryness(chests.contents(AT).block_in(0).unwrap()), Dryness::BoneDry);
    assert_eq!(peat.progress_at(AT), None, "a bone-dry pot was left on the drying list");
    // ...and a bone-dry one set down again is not laid out at all.
    peat.lay(AT, chests.contents(AT).block_in(0).unwrap());
    assert_eq!(peat.progress_at(AT), None);
}

#[test]
fn damp_air_slows_a_pot_and_leaves_a_sod_alone() {
    let mut swamp = fair();
    swamp.humidity = 1.0;
    let pot = primitive_shared::types::BLOCK_VESSEL_RAW;
    let meadow = rate_for(pot, &fair(), Weather::Clear, NOON);
    let damp = rate_for(pot, &swamp, Weather::Clear, NOON);
    assert!(damp < meadow, "a pot in a swamp dried as fast as in a meadow: {damp} against {meadow}");
    assert_eq!(rate_for(BLOCK_PEAT, &swamp, Weather::Clear, NOON), rate(&swamp, Weather::Clear, NOON), "the bog's own peat was slowed by the bog");
    let mut rained_on = fair();
    rained_on.getting_wet = true;
    assert!(rate_for(pot, &rained_on, Weather::Rain, NOON) < 0.0, "the rain did not take a pot back");
}

#[test]
fn the_drying_survives_a_save_round_trip() {
    let dir = std::env::temp_dir().join(format!("primitive_peat_{}_{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut peat = Peat::new();
    peat.set_progress(AT, 0.37);
    peat.set_progress((1, 2, 3), f32::NAN);
    assert_eq!(peat.save(&dir).expect("save"), 2);

    let mut read = Peat::new();
    assert_eq!(read.load(&dir).expect("load"), 2);
    assert!((read.progress_at(AT).unwrap() - 0.37).abs() < 1e-6, "the drying was lost in the save");
    assert_eq!(read.progress_at((1, 2, 3)), Some(0.0));
    let _ = std::fs::remove_dir_all(&dir);

    let mut none = Peat::new();
    assert_eq!(none.load(&dir).expect("a world with no peat file"), 0);
}

/// A loaded chunk with a sod set down at `at`, open to the sky: every
/// cell above it cleared, so the weather reaches it whatever the
/// generator put there.
fn a_sod_lying_at(at: SodPos) -> (Arc<World>, Chests) {
    let world = Arc::new(World::with_preset(7, primitive_shared::worldgen::Preset::Test, 64));
    let pos = primitive_shared::types::ChunkPos::from_global(at.0, at.2).0;
    world.insert(world.generate(pos));
    for y in at.1 + 1..primitive_shared::types::CHUNK_SIZE_Y as i32 {
        world.set_block(at.0, y, at.2, primitive_shared::types::BLOCK_AIR);
    }
    world.set_block(at.0, at.1 - 1, at.2, primitive_shared::types::BLOCK_GRASS);
    world.set_block(at.0, at.1, at.2, faced(BLOCK_SET_DOWN, Facing::North));
    let mut chests = Chests::new();
    chests.edit(at, |store| store.put_in_slot(0, Stack::new(BLOCK_PEAT, 1)));
    (world, chests)
}

fn step_a_while(peat: &mut Peat, world: &Arc<World>, fires: &Fires, chests: &mut Chests, weather: Weather) -> Vec<SodPos> {
    let mut changed = Vec::new();
    for _ in 0..(STEP_INTERVAL_SECS as usize * 2) {
        changed.extend(peat.step(world, fires, chests, weather, NOON, 1.0));
    }
    changed
}
