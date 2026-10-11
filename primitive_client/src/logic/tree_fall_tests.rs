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
    falls.start(fall, start, |_, _| 0, |_| None);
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
    falls.start(fall, start, |_, _| 0, |_| None);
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
    falls.start(a_fall(), start, |_, _| 0, |_| None);
    falls.step(after(start, fall::FALL_SECONDS + GIVE_UP_SECONDS * 0.5), |_| None);
    assert!(!falls.is_empty());
    falls.step(after(start, fall::FALL_SECONDS + GIVE_UP_SECONDS + 0.1), |_| None);
    assert!(falls.is_empty(), "a picture of logs that never came stayed for ever");
}

/// **A tree of branches falls as slim as it stood.** "анимация и падение
/// акации и других деревьев сломаны": every broadleaf the world grows is a
/// trunk of pieces of branch, twelve sixteenths wide at the foot and
/// thinner up it, and the server lays each bough as a whole log. The fall
/// drew each one as that log from its first frame, so a birch's taper and an
/// acacia's crook swelled into a column of whole cubes the moment the axe
/// went through -- and only the laid log's numbers were checked, which were
/// right. Asked of the geometry drawn: as wide as each piece across the
/// trunk while it is in the air, and the whole log once it is down.
#[test]
fn a_trunk_of_branches_is_drawn_as_slim_as_it_stood_until_it_lands_and_as_its_logs_after() {
    use primitive_shared::types::branch;
    let widths = [12u8, 12, 10, 8, 8];
    let mut fall = TreeFall { stump: (0, 10, 0), toward: (1, 0), drop: 0, laid: Vec::new(), falling: Vec::new() };
    let stood: Vec<((i32, i32, i32), BlockId)> = widths.iter().enumerate().map(|(k, &w)| ((0, 11 + k as i32, 0), branch(w))).collect();
    fall.laid = stood.iter().map(|&(cell, _)| (fall.landed_of(cell), oriented(BLOCK_LOG, Axis::X))).collect();
    let start = Instant::now();
    let mut falls = TreeFalls::default();
    let standing: HashMap<_, _> = stood.iter().copied().collect();
    falls.start(fall.clone(), start, |_, _| 0, |cell| standing.get(&cell).copied());
    let drawn = |seconds: f32| {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        falls.build_into(
            after(start, seconds),
            Vec3::ZERO,
            &FaceLayers::empty_for_test(),
            &primitive_shared::lighting::LightMap::new(),
            &mut vertices,
            &mut indices,
        );
        vertices
    };
    // Standing, before it has moved: every side of every post is one of the
    // pieces' own widths from the middle of the column -- none a whole
    // block's.
    let first = drawn(0.0);
    assert!(!first.is_empty(), "nothing drawn on the first frame");
    let mut sides: Vec<u32> = first
        .iter()
        .map(|v| ((v.position[0] - 0.5).abs().max((v.position[2] - 0.5).abs()) * 32.0).round() as u32)
        .collect();
    sides.sort_unstable();
    sides.dedup();
    assert_eq!(sides, vec![8, 10, 12], "the trunk's sides on the first frame, in sixteenths across");
    // In the air, most of the way down: never wider across the trunk than
    // its widest piece. The trunk lies along the line from the pivot.
    let pivot = Vec3::new(1.0, 11.0, 0.5);
    let tipped = primitive_shared::fall::tipped(primitive_shared::fall::TIP_SECONDS * 0.7) as f32;
    let along = Vec3::new(tipped.sin(), tipped.cos(), 0.0);
    // The column's middle, half a block back from the pivot, turned with it.
    let axis = Vec3::new(-0.5 * tipped.cos(), 0.5 * tipped.sin(), 0.0);
    let (mut widest, mut seen) = (0.0f32, 0);
    for v in drawn(primitive_shared::fall::TIP_SECONDS * 0.7) {
        let p = Vec3::from_array(v.position) - pivot;
        let off = p - along * p.dot(along);
        widest = widest.max((off - axis).length());
        seen += 1;
    }
    assert!(seen > 0, "nothing drawn in the air");
    // The corner of the widest post is 12/32 * sqrt 2 off its axis; a whole
    // log's is half a block * sqrt 2, eleven sixteenths and more.
    assert!(widest <= 12.0 / 32.0 * 2f32.sqrt() + 0.01, "the trunk is {} sixteenths off its axis in the air", widest * 16.0);
    // Down: the very logs the server lays, a whole cube each.
    let last = drawn(primitive_shared::fall::FALL_SECONDS);
    for &(cell, _) in &fall.laid {
        let mine: Vec<_> = last
            .iter()
            .filter(|v| (0..3).all(|i| (v.position[i] - [cell.0, cell.1, cell.2][i] as f32 - 0.5).abs() <= 0.5 + 1e-4))
            .collect();
        let span = |i: usize| {
            let lo = mine.iter().map(|v| v.position[i]).fold(f32::MAX, f32::min);
            let hi = mine.iter().map(|v| v.position[i]).fold(f32::MIN, f32::max);
            hi - lo
        };
        assert!((0..3).all(|i| (span(i) - 1.0).abs() < 1e-4), "the log at {cell:?} is not a whole cube on the last frame");
    }
}
