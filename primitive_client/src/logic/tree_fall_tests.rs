use super::*;
use primitive_shared::types::{oriented, Axis, BLOCK_LOG};
use std::time::Duration;

fn a_fall() -> TreeFall {
    let log = oriented(BLOCK_LOG, Axis::X);
    TreeFall { stump: (0, 10, 0), toward: (1, 0), drop: 0, laid: vec![((1, 10, 0), log), ((2, 9, 0), log)], falling: Vec::new() }
}

fn change((cell, block): ((i32, i32, i32), BlockId)) -> BlockChange {
    BlockChange { global_x: cell.0, global_y: cell.1, global_z: cell.2, block_id: block }
}

fn after(start: Instant, seconds: f32) -> Instant {
    start + Duration::from_secs_f32(seconds)
}

#[test]
fn a_log_that_arrives_before_its_picture_is_down_is_held_until_it_is() {
    let mut falls = TreeFalls::default();
    let start = Instant::now();
    let fall = a_fall();
    let logs: Vec<BlockChange> = fall.laid.iter().copied().map(change).collect();
    falls.start(fall, start, |_, _| 0);
    let early = after(start, fall::FALL_SECONDS * 0.8);
    assert!(falls.hold(&logs[0], early), "a log came while the trunk was in the air and was not held");
    // Anything else is not the fall's to hold.
    let other = BlockChange { block_id: primitive_shared::types::BLOCK_STONE, ..logs[1] };
    assert!(!falls.hold(&other, early), "a stone in the lane was held as a log");
    assert!(falls.release(early).is_empty(), "a log was let go before the picture had it down");
    let down = after(start, fall::FALL_SECONDS);
    let released: Vec<(i32, i32, i32, BlockId)> =
        falls.release(down).iter().map(|c| (c.global_x, c.global_y, c.global_z, c.block_id)).collect();
    assert_eq!(released, vec![(logs[0].global_x, logs[0].global_y, logs[0].global_z, logs[0].block_id)]);
    // Once it is down, a log is written as it comes.
    assert!(!falls.hold(&logs[1], down), "a log that came after the fall was over was held");
}

#[test]
fn the_picture_stays_until_the_mesh_that_draws_every_log_is_on_screen() {
    let mut falls = TreeFalls::default();
    let start = Instant::now();
    let fall = a_fall();
    let logs: Vec<BlockChange> = fall.laid.iter().copied().map(change).collect();
    falls.start(fall, start, |_, _| 0);
    let down = after(start, fall::FALL_SECONDS + 0.1);
    let pos = ChunkPos::from_global(1, 0).0;
    for log in &logs {
        falls.note_written(log, 7);
    }
    assert!(falls.step(down, |_| Some(6)), "a fall still drawn did not ask for the frame");
    assert!(!falls.is_empty(), "the picture went before the mesh with the logs was on screen");
    assert!(falls.step(down, |p| (p == pos).then_some(7)), "the handover frame was not rebuilt");
    assert!(falls.is_empty(), "the picture stayed over the mesh that draws its logs");
    assert!(!falls.step(down, |_| None), "nothing to draw asked for a rebuild");
}

#[test]
fn a_fall_whose_logs_never_come_is_let_go() {
    let mut falls = TreeFalls::default();
    let start = Instant::now();
    falls.start(a_fall(), start, |_, _| 0);
    falls.step(after(start, fall::FALL_SECONDS + GIVE_UP_SECONDS * 0.5), |_| None);
    assert!(!falls.is_empty());
    falls.step(after(start, fall::FALL_SECONDS + GIVE_UP_SECONDS + 0.1), |_| None);
    assert!(falls.is_empty(), "a picture of logs that never came stayed for ever");
}
