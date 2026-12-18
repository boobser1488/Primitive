use super::*;
use crate::handwork::{replay, Stroke, Touch, Worker};
use crate::inventory::{Inventory, Stack};
use crate::types::{BLOCK_FLINT_KNIFE, BLOCK_IRON_KNIFE, BLOCK_LEATHER};

fn deer(seed: u32) -> Piece {
    lay_out(seed, BLOCK_HIDE)
}

/// Every cell of a piece, scraped by a patient hand: one short stroke per
/// layer, each a tap on the cell, a third of a second apart. What a careful
/// player does, done exactly.
fn patient(piece: &Piece) -> Vec<Stroke> {
    let mut strokes = Vec::new();
    let mut at = 400;
    for (index, cell) in piece.cells.iter().enumerate() {
        for _ in 0..cell.left {
            strokes.push(Stroke { touches: vec![Touch { cell: index as u8, at }] });
            at += 300;
        }
    }
    strokes
}

/// The careless one: the whole hide raked end to end, row after row, three
/// times over, at a brisk drag -- whatever the cells under the knife have
/// left on them.
fn careless(piece: &Piece) -> Vec<Stroke> {
    let mut strokes = Vec::new();
    let mut at = 400;
    for _ in 0..3 {
        for y in 0..piece.height {
            let cells: Vec<u8> = (0..piece.width).filter_map(|x| piece.index(x, y)).filter(|&i| piece.holds(i)).collect();
            // A row with a gap in it is two strokes, as a knife lifted over
            // the gap would be.
            let mut run: Vec<Touch> = Vec::new();
            for cell in cells {
                if run.last().is_some_and(|last| !piece.touching(last.cell, cell)) {
                    strokes.push(Stroke { touches: std::mem::take(&mut run) });
                    at += 60;
                }
                run.push(Touch { cell, at });
                at += 70;
            }
            strokes.push(Stroke { touches: run });
            at += 60;
        }
    }
    strokes
}

#[test]
fn a_hide_is_thick_over_the_back_and_thin_at_the_belly() {
    for seed in 0..40 {
        let piece = deer(seed);
        let at = |x, y| piece.cell(piece.index(x, y).unwrap()).copied().unwrap();
        // The spine's cells are never thinner than the legs'.
        assert!(at(3, 2).start >= at(0, 0).start, "seed {seed}: a leg thicker than the back");
        assert!(at(3, 2).start >= 2, "seed {seed}: a back one pass thick");
        // The legs and the belly edge never forgive a pass past clean.
        assert_eq!(at(0, 0).give, 0, "seed {seed}: a leg with give");
    }
}

#[test]
fn no_two_seeds_lay_out_the_same_hide() {
    let distinct: std::collections::HashSet<Vec<u8>> =
        (0..20).map(|seed| deer(seed).cells.iter().map(|cell| cell.start * 2 + cell.give).collect()).collect();
    assert!(distinct.len() >= 18, "only {} of twenty hides were different", distinct.len());
}

#[test]
fn the_three_skins_are_three_shapes() {
    assert_eq!(lay_out(1, BLOCK_HIDE).tally().cells, 36);
    assert_eq!(lay_out(1, BLOCK_BEAR_HIDE).tally().cells, 36);
    assert_eq!(lay_out(1, BLOCK_PELT).tally().cells, 20);
    assert!(lay_out(1, BLOCK_BEAR_HIDE).tally().start > lay_out(1, BLOCK_HIDE).tally().start, "a bear's hide was no fattier");
}

#[test]
fn a_patient_scraping_is_clean_whole_and_judged_well() {
    for seed in 0..10 {
        let piece = deer(seed);
        let strokes = patient(&piece);
        let judged = replay(piece, hand(0.0), seed, &strokes, WORK_MS).expect("a patient run was refused");
        let judgement = judge(&judged.piece);
        assert_eq!(judgement.holes, 0, "seed {seed}: the patient hand tore it");
        assert!(judgement.accuracy > 0.99, "seed {seed}: a clean hide judged at {}", judgement.accuracy);
        assert!(!judgement.ruined);
    }
}

#[test]
fn raking_the_whole_hide_end_to_end_tears_it() {
    let mut torn = 0;
    for seed in 0..10 {
        let piece = deer(seed);
        let strokes = careless(&piece);
        let judged = replay(piece, hand(0.0), seed, &strokes, WORK_MS).expect("a careless run is still a run");
        let judgement = judge(&judged.piece);
        assert!(judgement.holes > 0, "seed {seed}: three rakes over a belly left it whole");
        torn += u32::from(judgement.ruined);
    }
    assert!(torn >= 5, "raking a hide three times ruined only {torn} of ten");
}

#[test]
fn an_untouched_hide_is_worth_nothing_and_a_half_scraped_one_part() {
    let piece = deer(3);
    assert_eq!(judge(&piece).accuracy, 0.0);
    let mut half = piece.clone();
    for index in 0..half.cells.len() as u8 {
        if half.cell(index).is_some_and(|cell| cell.start >= 2) {
            half.pass(index, 1);
        }
    }
    let worth = judge(&half).accuracy;
    assert!(worth > 0.1 && worth < 0.8, "a half-scraped hide judged at {worth}");
}

#[test]
fn too_many_holes_make_a_hide_scrap() {
    assert_eq!(holes_to_ruin(36), 5);
    assert_eq!(holes_to_ruin(20), 3);
    let mut piece = deer(1);
    let edges: Vec<u8> = (0..piece.cells.len() as u8).filter(|&i| piece.cell(i).is_some_and(|c| c.present && c.give == 0)).take(5).collect();
    for &cell in &edges[..4] {
        for _ in 0..5 {
            piece.pass(cell, 1);
        }
    }
    assert!(!judge(&piece).ruined, "four holes made scrap");
    for _ in 0..5 {
        piece.pass(edges[4], 1);
    }
    assert!(judge(&piece).ruined, "five holes in a deer's hide were still a hide");
}

#[test]
fn a_better_knife_slips_less_and_a_worn_one_more() {
    let flint = knife_slip(Some(Stack::new(BLOCK_FLINT_KNIFE, 1)));
    let iron = knife_slip(Some(Stack::new(BLOCK_IRON_KNIFE, 1)));
    assert!(iron < flint, "an iron knife slipped as often as flint");
    let life = Stack::new(BLOCK_IRON_KNIFE, 1).life().unwrap();
    let worn = knife_slip(Some(Stack::worn(BLOCK_IRON_KNIFE, 1, life * 9 / 10)));
    assert!(worn > iron, "a worn knife slipped no more than a new one");
    assert!(knife_slip(None) >= flint, "no knife at all slipped less than flint");
}

#[test]
fn a_knife_that_slips_tears_more_of_the_same_patient_work() {
    let (mut steady_holes, mut slipping_holes) = (0, 0);
    for seed in 0..20 {
        let piece = deer(seed);
        let strokes = patient(&piece);
        steady_holes += judge(&replay(piece.clone(), hand(0.0), seed, &strokes, WORK_MS).unwrap().piece).holes;
        slipping_holes += judge(&replay(piece, hand(0.3), seed, &strokes, WORK_MS).unwrap().piece).holes;
    }
    assert!(slipping_holes > steady_holes, "a slipping knife tore no more: {slipping_holes} against {steady_holes}");
}

#[test]
fn a_well_scraped_skin_cures_into_two_leather_and_a_raw_one_into_one() {
    use crate::quality::Quality;
    assert_eq!(leather_from(Quality::PLAIN), 1, "an unscraped skin changed what it gives");
    assert_eq!(leather_from(Quality::from_fraction(0.1)), 1);
    assert_eq!(leather_from(Quality::from_fraction(0.5)), 1);
    assert_eq!(leather_from(Quality::from_fraction(0.7)), 2);
    assert_eq!(leather_from(Quality::FINEST), 2);
}

#[test]
fn the_frame_turns_a_good_skin_into_two_leather() {
    use crate::quality::Quality;
    use crate::rack::{complete, HIDE_SLOT, LEATHER_SLOT};
    let mut frame = Inventory::chest();
    let _ = frame.put_in_slot(HIDE_SLOT, Stack::new(BLOCK_HIDE, 1).with_quality(Quality::from_fraction(0.8)));
    assert!(complete(&mut frame));
    assert_eq!(frame.count_in(LEATHER_SLOT), 2);
    assert_eq!(frame.block_in(LEATHER_SLOT), Some(BLOCK_LEATHER));
    // ...and a raw one, as it always did, into one.
    let mut raw = Inventory::chest();
    let _ = raw.put_in_slot(HIDE_SLOT, Stack::new(BLOCK_HIDE, 1));
    assert!(complete(&mut raw));
    assert_eq!(raw.count_in(LEATHER_SLOT), 1);
}

#[test]
fn a_frame_with_one_free_place_waits_for_both_pieces_of_leather() {
    use crate::inventory::MAX_STACK;
    use crate::quality::Quality;
    use crate::rack::{complete_as, HIDE_SLOT, LEATHER_SLOT};
    let mut frame = Inventory::chest();
    frame.put_in_slot(HIDE_SLOT, Stack::new(BLOCK_HIDE, 1).with_quality(Quality::FINEST));
    frame.put_in_slot(LEATHER_SLOT, Stack::new(BLOCK_LEATHER, MAX_STACK - 1));
    assert!(!complete_as(&mut frame, BLOCK_LEATHER));
    assert_eq!(frame.count_in(HIDE_SLOT), 1);
    frame.take_from(LEATHER_SLOT, 1);
    assert!(complete_as(&mut frame, BLOCK_LEATHER));
    assert_eq!(frame.count_in(LEATHER_SLOT), MAX_STACK);
}

#[test]
fn every_sitting_wears_the_knife_and_holes_wear_it_more() {
    assert_eq!(knife_wear(0), 1);
    assert_eq!(knife_wear(1), 1);
    assert_eq!(knife_wear(4), 3);
}

#[test]
fn the_words_follow_the_work() {
    let mut worker = Worker::new(deer(5), hand(0.0), 5);
    assert_eq!(stage(&worker.piece.tally()), Stage::Fresh);
    assert_eq!(tears(&worker.piece.tally()), Tears::Whole);
    let strokes = patient(&worker.piece);
    for stroke in &strokes {
        for touch in &stroke.touches {
            worker.touch(touch.cell, touch.at).unwrap();
        }
        worker.lift();
    }
    assert_eq!(stage(&worker.piece.tally()), Stage::Clean);
    assert_eq!(suppleness(0), Suppleness::Supple);
    assert_eq!(suppleness(WORK_MS * 7 / 10), Suppleness::Drying);
    assert_eq!(suppleness(WORK_MS * 9 / 10), Suppleness::Stiffening);
    assert_eq!(suppleness(WORK_MS), Suppleness::Stiff);
}

#[test]
fn a_patient_scraping_fits_in_the_time_a_hide_stays_supple() {
    // The busiest hide there is: a bear's, every cell at its thickest.
    for seed in 0..10 {
        let piece = lay_out(seed, BLOCK_BEAR_HIDE);
        let layers = piece.tally().start;
        // A third of a second a pass, as `patient` lays them.
        assert!(400 + layers * 300 <= WORK_MS, "seed {seed}: {layers} passes do not fit");
    }
}
