use super::*;

/// A strip of three cells, two layers each, with one pass of give: the
/// smallest piece every rule can be shown on.
fn strip() -> Piece {
    Piece::from_rows(&["222"], |_, _| 1)
}

/// A hand that never skips and never slips, so a test about one rule is not
/// a test about the dice.
fn steady() -> Hand {
    Hand { hand_ms: 10, lift_ms: 40, first_ms: 100, skip_ms: 0, slip: 0.0, limit_ms: 60_000 }
}

fn stroke(cells: &[u8], from: u32, every: u32) -> Stroke {
    Stroke { touches: cells.iter().enumerate().map(|(i, &cell)| Touch { cell, at: from + i as u32 * every }).collect() }
}

#[test]
fn a_pass_takes_a_layer_then_thins_then_breaks() {
    let mut piece = strip();
    assert_eq!(piece.pass(0, 1), Pass::Took);
    assert_eq!(piece.pass(0, 1), Pass::Took);
    assert!(piece.cell(0).unwrap().is_clean());
    assert_eq!(piece.pass(0, 1), Pass::Thinned);
    assert!(piece.cell(0).unwrap().is_thin());
    assert_eq!(piece.pass(0, 1), Pass::Broke);
    assert!(piece.cell(0).unwrap().is_broken());
    assert_eq!(piece.pass(0, 1), Pass::Missed, "a spoiled cell was worked again");
}

#[test]
fn a_cell_with_no_give_breaks_on_the_first_pass_past_clean() {
    let mut piece = Piece::from_rows(&["1"], |_, _| 0);
    assert_eq!(piece.pass(0, 1), Pass::Took);
    assert_eq!(piece.pass(0, 1), Pass::Broke);
}

#[test]
fn a_slip_on_the_last_layer_cuts_into_what_is_under_it() {
    let mut piece = Piece::from_rows(&["1"], |_, _| 1);
    assert_eq!(piece.pass(0, 2), Pass::Thinned, "a double bite on one layer left the cell clean");
}

#[test]
fn a_skipped_pass_takes_nothing() {
    let mut piece = strip();
    assert_eq!(piece.pass(1, 0), Pass::Skipped);
    assert_eq!(piece.cell(1).unwrap().left, 2);
}

#[test]
fn the_outline_is_read_off_the_rows_and_gaps_are_not_the_piece() {
    let piece = Piece::from_rows(&[".1.", "232"], |_, _| 0);
    assert_eq!((piece.width, piece.height), (3, 2));
    assert!(!piece.holds(0) && piece.holds(1) && !piece.holds(2));
    assert_eq!(piece.cell(4).unwrap().start, 3);
    assert_eq!(piece.tally().cells, 4);
    assert_eq!(piece.tally().start, 8);
}

#[test]
fn only_cells_that_share_an_edge_or_a_corner_touch() {
    let piece = Piece::from_rows(&["111", "111", "111"], |_, _| 0);
    let at = |x, y| piece.index(x, y).unwrap();
    assert!(piece.touching(at(1, 1), at(0, 0)));
    assert!(piece.touching(at(1, 1), at(2, 1)));
    assert!(!piece.touching(at(0, 0), at(2, 0)), "a stroke may jump a cell");
    assert!(!piece.touching(at(1, 1), at(1, 1)), "a cell touches itself");
    // ...and the right end of a row does not touch the left end of the next.
    assert!(!piece.touching(at(2, 0), at(0, 1)));
}

#[test]
fn an_honest_run_replays_to_the_piece_the_worker_drew() {
    // The client's side: one touch at a time, as the finger made them.
    let mut drawn = Worker::new(strip(), steady(), 7);
    for (i, cell) in [0u8, 1, 2].into_iter().enumerate() {
        drawn.touch(cell, 200 + i as u32 * 80).unwrap();
    }
    drawn.lift();
    drawn.touch(2, 600).unwrap();
    drawn.touch(1, 680).unwrap();
    // The server's: the same touches in one message.
    let strokes = [stroke(&[0, 1, 2], 200, 80), stroke(&[2, 1], 600, 80)];
    let judged = replay(strip(), steady(), 7, &strokes, 1_000).expect("an honest run was refused");
    assert_eq!(judged.piece, drawn.piece, "the server judged a different piece from the one drawn");
}

#[test]
fn a_run_claiming_more_time_than_the_server_has_seen_is_refused() {
    let strokes = [stroke(&[0, 1, 2], 4_000, 80)];
    assert_eq!(replay(strip(), steady(), 1, &strokes, 1_000).unwrap_err(), Refusal::Ahead);
    // ...and the same run is fine once the clock has caught up with it.
    assert!(replay(strip(), steady(), 1, &strokes, 4_200).is_ok());
}

#[test]
fn a_stroke_faster_than_a_hand_is_refused() {
    let strokes = [stroke(&[0, 1, 2], 200, 3)];
    assert_eq!(replay(strip(), steady(), 1, &strokes, 1_000).unwrap_err(), Refusal::Rushed);
}

#[test]
fn time_that_runs_backwards_is_refused() {
    let strokes = [stroke(&[0, 1], 500, 80), stroke(&[2], 300, 0)];
    assert_eq!(replay(strip(), steady(), 1, &strokes, 1_000).unwrap_err(), Refusal::Rushed);
}

#[test]
fn a_tool_laid_down_again_too_soon_is_refused() {
    let strokes = [stroke(&[0], 200, 0), stroke(&[1], 205, 0)];
    assert_eq!(replay(strip(), steady(), 1, &strokes, 1_000).unwrap_err(), Refusal::Rushed);
}

#[test]
fn a_first_touch_before_the_piece_was_seen_is_refused() {
    let strokes = [stroke(&[0], 20, 0)];
    assert_eq!(replay(strip(), steady(), 1, &strokes, 1_000).unwrap_err(), Refusal::Rushed);
}

#[test]
fn a_stroke_off_the_piece_is_refused() {
    let piece = || Piece::from_rows(&["1.1"], |_, _| 0);
    let into_the_gap = [stroke(&[0, 1], 200, 80)];
    assert_eq!(replay(piece(), steady(), 1, &into_the_gap, 1_000).unwrap_err(), Refusal::OffPiece);
    let off_the_grid = [stroke(&[40], 200, 0)];
    assert_eq!(replay(piece(), steady(), 1, &off_the_grid, 1_000).unwrap_err(), Refusal::OffPiece);
}

#[test]
fn a_stroke_that_jumps_a_cell_is_refused() {
    let strokes = [stroke(&[0, 2], 200, 80)];
    assert_eq!(replay(strip(), steady(), 1, &strokes, 1_000).unwrap_err(), Refusal::Jumped);
}

#[test]
fn work_after_the_piece_has_set_is_refused() {
    let hand = Hand { limit_ms: 500, ..steady() };
    let strokes = [stroke(&[0, 1, 2], 400, 80)];
    assert_eq!(replay(strip(), hand, 1, &strokes, 10_000).unwrap_err(), Refusal::Late);
}

#[test]
fn a_run_too_long_to_be_a_run_is_refused_before_it_is_read() {
    let strokes = vec![stroke(&[0], 200, 0); MAX_STROKES + 1];
    assert_eq!(replay(strip(), steady(), 1, &strokes, u32::MAX).unwrap_err(), Refusal::Count);
}

#[test]
fn a_refused_touch_leaves_the_work_as_it_was() {
    let mut worker = Worker::new(strip(), steady(), 1);
    worker.touch(0, 200).unwrap();
    let before = worker.piece.clone();
    assert!(worker.touch(2, 290).is_err(), "a jump was let through");
    assert_eq!(worker.piece, before);
    assert_eq!(worker.on_cell(), Some(0), "the refused touch moved the tool");
    assert!(worker.touch(1, 290).is_ok(), "the next honest touch was refused after a refusal");
}

#[test]
fn a_drag_too_fast_to_bite_skips_the_cells_it_crossed() {
    let hand = Hand { skip_ms: 45, ..steady() };
    let flick = [stroke(&[0, 1, 2], 200, 20)];
    let judged = replay(strip(), hand, 1, &flick, 1_000).unwrap();
    // The cell it was laid on bites; the two it was flicked across do not.
    assert_eq!(judged.piece.cell(0).unwrap().left, 1);
    assert_eq!(judged.piece.cell(1).unwrap().left, 2);
    assert_eq!(judged.piece.cell(2).unwrap().left, 2);
    assert_eq!(judged.skipped, 2);
}

#[test]
fn a_tool_that_always_slips_bites_two_layers_a_pass() {
    let hand = Hand { slip: 1.0, ..steady() };
    let judged = replay(strip(), hand, 1, &[stroke(&[0, 1, 2], 200, 80)], 1_000).unwrap();
    assert!(judged.piece.cells.iter().all(|cell| cell.left == 0 && cell.cut == 0));
    assert_eq!(judged.slipped, 3);
}

#[test]
fn the_slip_is_the_same_on_both_sides_whatever_the_stroke_it_falls_in() {
    let hand = Hand { slip: 0.3, ..steady() };
    let one_stroke = [stroke(&[0, 1, 2, 1, 0], 200, 80)];
    let a = replay(strip(), hand, 99, &one_stroke, 2_000).unwrap();
    let b = replay(strip(), hand, 99, &one_stroke, 2_000).unwrap();
    assert_eq!(a.piece, b.piece);
    assert_eq!(a.slipped, b.slipped);
}

#[test]
fn the_earliest_stamp_is_a_hand_after_the_last_touch_and_a_lift_after_a_lift() {
    let mut worker = Worker::new(strip(), steady(), 1);
    assert_eq!(worker.earliest(true), 100, "the first touch's floor is not the piece being seen");
    worker.touch(0, 300).unwrap();
    assert_eq!(worker.earliest(false), 310);
    worker.lift();
    assert_eq!(worker.earliest(true), 340);
}
