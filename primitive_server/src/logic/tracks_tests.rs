use super::*;
use primitive_shared::tracks::Shape;
use primitive_shared::types::{BLOCK_AIR, BLOCK_GRASS, BLOCK_SAND};
use primitive_shared::weather::Weather;
use primitive_shared::wrap::Wrap;

/// Sand under x < 0, turf from x = 0 east, the ground's top at y = 64.
fn ground(x: i32, y: i32, _z: i32) -> Option<BlockId> {
    Some(match y {
        63 if x < 0 => BLOCK_SAND,
        63 => BLOCK_GRASS,
        _ => BLOCK_AIR,
    })
}

fn walk_east(tracks: &mut Tracks, who: Mover, gait: Gait, from: f64, to: f64) {
    let dt = 0.05;
    let mut x = from;
    while x < to {
        x += f64::from(gait.walk) * f64::from(dt);
        tracks.walk(who, (x, 64.0, 0.5), dt, true, Some(gait), Wrap::default(), ground);
    }
}

#[test]
fn a_walk_from_sand_onto_turf_leaves_prints_on_the_sand_only() {
    let mut tracks = Tracks::new();
    walk_east(&mut tracks, Mover::Player(1), Gait::person(false, false), -20.0, 20.0);
    let prints = tracks.all();
    assert!(prints.len() > 15, "{} prints on twenty blocks of sand", prints.len());
    assert!(prints.iter().all(|p| p.x < 0), "a print on the turf");
    assert!(prints.iter().all(|p| p.shape() == Some(Shape::Bare)));
}

#[test]
fn a_snake_crossing_sand_leaves_nothing() {
    let mut tracks = Tracks::new();
    let snake = Gait::of(primitive_shared::animals::Species::Python, 1.0);
    assert!(snake.is_none());
    let dt = 0.05;
    for i in 0..400 {
        let x = -20.0 + f64::from(i) * 0.05;
        tracks.walk(Mover::Animal(7), (x, 64.0, 0.5), dt, true, snake, Wrap::default(), ground);
    }
    assert!(tracks.is_empty());
}

#[test]
fn prints_are_sent_in_batches_by_chunk_and_once() {
    let mut tracks = Tracks::new();
    walk_east(&mut tracks, Mover::Player(1), Gait::person(true, false), -30.0, -1.0);
    let batch = tracks.take_fresh();
    let sent: usize = batch.values().map(Vec::len).sum();
    assert_eq!(sent, tracks.len());
    // Twenty-nine blocks of sand cross two chunks.
    assert_eq!(batch.len(), 2, "{:?}", batch.keys().collect::<Vec<_>>());
    assert!(tracks.take_fresh().is_empty(), "a print was sent twice");
}

#[test]
fn a_chunk_sent_later_carries_its_prints_with_the_wear_they_have() {
    let mut tracks = Tracks::new();
    walk_east(&mut tracks, Mover::Player(1), Gait::person(false, false), -14.0, -2.0);
    tracks.wear(60.0, Weather::Clear);
    tracks.wear(20.0, Weather::Rain);
    let prints = tracks.in_chunk(ChunkPos::from_world(-5, 0));
    assert!(!prints.is_empty());
    for print in prints {
        assert!((print.age_seconds() - 120.0).abs() < 0.2, "aged {}", print.age_seconds());
    }
}

#[test]
fn five_minutes_of_wear_takes_every_print_and_a_storm_takes_them_sooner() {
    let mut tracks = Tracks::new();
    walk_east(&mut tracks, Mover::Player(1), Gait::person(false, false), -14.0, -2.0);
    tracks.advance(290.0);
    assert!(!tracks.is_empty(), "gone before five minutes");
    tracks.advance(10.0);
    assert!(tracks.is_empty(), "{} prints outlived five minutes", tracks.len());

    let mut stormy = Tracks::new();
    walk_east(&mut stormy, Mover::Player(1), Gait::person(false, false), -14.0, -2.0);
    stormy.wear(61.0, Weather::Storm);
    assert!(stormy.take_fresh().is_empty() && stormy.is_empty(), "a storm left prints a minute");
}

#[test]
fn the_store_and_each_chunk_let_their_oldest_prints_go_first() {
    let mut tracks = Tracks::new();
    let print = |i: u32, x: i32| Print::at((f64::from(x) + 0.5, 0.5), 63, (1.0, 0.0), Shape::Paw, 0.12, (i % 4) as u8, 0.0);
    for i in 0..(MAX_IN_CHUNK as u32 + 40) {
        tracks.keep(Print { fx: (i % 256) as u8, ..print(i, 3) });
    }
    assert_eq!(tracks.in_chunk(ChunkPos::from_world(3, 0)).len(), MAX_IN_CHUNK);
    // Spread over many chunks, past the whole store's cap.
    for i in 0..(MAX_PRINTS as u32 + 100) {
        tracks.keep(print(i, 16 * (1 + (i % 2000) as i32)));
    }
    assert_eq!(tracks.len(), MAX_PRINTS);
    // The crowded chunk was stamped first and is gone first.
    assert!(tracks.in_chunk(ChunkPos::from_world(3, 0)).is_empty());
}

#[test]
fn the_benchs_trail_is_laid_once_the_ground_in_front_of_the_player_is_there() {
    // The only test that reads the variable; set before and left set, since
    // nothing else in this binary asks for it.
    std::env::set_var("PRIMITIVE_TRACKS_LAID", "500");
    let mut tracks = Tracks::new();
    let unloaded = |_: i32, _: i32, _: i32| None;
    tracks.lay_bench_trail((0.5, 64.0, 0.5), Wrap::default(), unloaded);
    assert!(tracks.is_empty(), "a trail was laid over ground that is not there");
    let sand = |_: i32, y: i32, _: i32| Some(if y == 63 { BLOCK_SAND } else { BLOCK_AIR });
    tracks.lay_bench_trail((0.5, 64.0, 0.5), Wrap::default(), sand);
    assert_eq!(tracks.len(), 500);
    tracks.lay_bench_trail((0.5, 64.0, 0.5), Wrap::default(), sand);
    assert_eq!(tracks.len(), 500, "the trail was laid twice");
}
