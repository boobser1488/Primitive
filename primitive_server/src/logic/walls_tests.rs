use super::*;
use primitive_shared::types::{BLOCK_AIR, BLOCK_COB, BLOCK_GRASS, BLOCK_LOG, BLOCK_STONE};

const AT: WallPos = (5, primitive_shared::showcase::GROUND_Y + 1, -3);
/// Noon on the world's first day: the sun at its height.
const NOON: f32 = 0.5;

/// A wet lift of cob under an open sky, the peat's test world.
fn a_wet_lift_at(at: WallPos) -> (Arc<World>, BlockId) {
    let world = Arc::new(World::with_preset(7, primitive_shared::worldgen::Preset::Test, 64));
    let pos = primitive_shared::types::ChunkPos::from_global(at.0, at.2).0;
    world.insert(world.generate(pos));
    for y in at.1 + 1..primitive_shared::types::CHUNK_SIZE_Y as i32 {
        world.set_block(at.0, y, at.2, BLOCK_AIR);
    }
    world.set_block(at.0, at.1 - 1, at.2, BLOCK_GRASS);
    let lift = build::lay(BLOCK_AIR, BLOCK_COB, false, BLOCK_STONE, false).unwrap().result;
    world.set_block(at.0, at.1, at.2, lift);
    (world, lift)
}

fn step_a_while(walls: &mut Walls, world: &Arc<World>, weather: Weather) -> Vec<(WallPos, BlockId)> {
    let fires = Fires::new();
    let mut changed = Vec::new();
    for _ in 0..(crate::logic::peat::STEP_INTERVAL_SECS as usize * 2) {
        changed.extend(walls.step(world, &fires, weather, NOON, 1.0));
    }
    changed
}

#[test]
fn a_wet_lift_of_cob_in_fair_weather_dries_into_a_wall_the_next_can_go_on() {
    let (world, lift) = a_wet_lift_at(AT);
    let mut walls = Walls::new();
    walls.lay(AT);
    walls.set_progress(AT, 0.999);
    let changed = step_a_while(&mut walls, &world, Weather::Clear);
    assert_eq!(changed, vec![(AT, build::dried(lift))]);
    assert!(walls.is_empty(), "a dry wall is still on the list");
    assert!(build::lay(build::dried(lift), BLOCK_COB, false, BLOCK_STONE, false).is_ok());
}

#[test]
fn rain_on_a_wet_lift_washes_it_off_and_a_squall_does_not() {
    let (world, lift) = a_wet_lift_at(AT);
    let mut walls = Walls::new();
    walls.lay(AT);
    assert!(step_a_while(&mut walls, &world, Weather::Storm).is_empty(), "a moment's rain took the lift");
    assert!(walls.progress_at(AT).is_some_and(|p| p < 0.0), "the storm did not reach the wall");
    walls.set_progress(AT, WASHES_AT + 0.0001);
    let changed = step_a_while(&mut walls, &world, Weather::Storm);
    assert_eq!(changed, vec![(AT, build::washed(lift))]);
}

#[test]
fn a_wet_log_in_a_wall_dries_in_the_sun_and_the_rain_only_stops_it() {
    let (world, _) = a_wet_lift_at(AT);
    let log = primitive_shared::wet::wetted(BLOCK_LOG);
    world.set_block(AT.0, AT.1, AT.2, log);
    let mut walls = Walls::new();
    walls.lay(AT);
    assert!(step_a_while(&mut walls, &world, Weather::Storm).is_empty(), "rain dried a log");
    assert_eq!(walls.progress_at(AT), Some(0.0), "rain took a log past wet, toward washing it off");
    walls.set_progress(AT, 0.999);
    assert_eq!(step_a_while(&mut walls, &world, Weather::Clear), vec![(AT, BLOCK_LOG)]);
    assert!(walls.is_empty());
}

#[test]
fn a_wet_wall_the_list_forgot_is_found_when_its_chunk_arrives() {
    let (world, lift) = a_wet_lift_at(AT);
    let pos = primitive_shared::types::ChunkPos::from_global(AT.0, AT.2).0;
    let mut walls = Walls::new();
    // The crash: the lift in the world's edits, nothing in `walls.bin`.
    assert_eq!(walls.adopt(world.edits_in(pos)), 1);
    assert_eq!(walls.progress_at(AT), Some(0.0));
    // ...and what is listed keeps where it had got to.
    walls.set_progress(AT, 0.5);
    assert_eq!(walls.adopt(world.edits_in(pos)), 0);
    assert_eq!(walls.progress_at(AT), Some(0.5));
    walls.set_progress(AT, 0.999);
    assert_eq!(step_a_while(&mut walls, &world, Weather::Clear), vec![(AT, build::dried(lift))]);
}

#[test]
fn the_drying_survives_a_save_round_trip() {
    let dir = std::env::temp_dir().join(format!("primitive-walls-{}", std::process::id()));
    let mut walls = Walls::new();
    walls.set_progress(AT, 0.4);
    walls.save(&dir).unwrap();
    let mut back = Walls::new();
    assert_eq!(back.load(&dir).unwrap(), 1);
    assert_eq!(back.progress_at(AT), Some(0.4));
    let _ = std::fs::remove_dir_all(&dir);
}
