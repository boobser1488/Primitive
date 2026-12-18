use super::*;
use crate::notice::Notice;
use crate::types::{is_known_block, BLOCK_JUG, BLOCK_STICK};

#[test]
fn every_full_churn_reads_back_what_was_put_in_it() {
    for stage in [Stage::Milk, Stage::Come, Stage::Buttermilk] {
        for measures in 1..=HOLDS {
            let c = Contents { stage, measures };
            let id = full(c);
            assert_eq!(contents(id), Some(c), "{c:?} came back as {:?}", contents(id));
            assert!(is_valid(id) && is_known_block(id), "{c:?} is an id the game writes");
        }
    }
}

#[test]
fn an_empty_churn_holds_nothing_and_carries_no_bits() {
    assert_eq!(contents(BLOCK_CHURN), None);
    assert!(is_known_block(BLOCK_CHURN));
    assert!(!is_known_block(BLOCK_CHURN | (1 << crate::types::VARIANT_SHIFT)), "an empty churn with a count is invented");
    assert!(!is_known_block(BLOCK_CHURN_FULL | (3 << crate::types::WOOD_LOW_SHIFT)), "a fourth stage is invented");
}

#[test]
fn a_bowl_of_milk_pours_one_measure_and_leaves_the_bowl() {
    let Gesture::Pour { churn, hand } = gesture(BLOCK_CHURN, Some(BLOCK_BOWL_MILK), false) else { panic!("refused") };
    assert_eq!(contents(churn), Some(Contents { stage: Stage::Milk, measures: 1 }));
    assert_eq!(hand, Hand::Becomes(BLOCK_BOWL));
}

#[test]
fn a_jug_pours_only_what_there_is_room_for_and_keeps_the_rest() {
    let three = full(Contents { stage: Stage::Milk, measures: 3 });
    let jug = crate::dairy::jug_of_milk(4);
    let Gesture::Pour { churn, hand } = gesture(three, Some(jug), false) else { panic!("refused") };
    assert_eq!(contents(churn).map(|c| c.measures), Some(HOLDS));
    assert_eq!(hand, Hand::Becomes(crate::dairy::jug_of_milk(3)), "three milkings stay in the jug");
    assert_eq!(gesture(churn, Some(jug), false), Gesture::Refused(Notice::ChurnFull));
}

#[test]
fn an_empty_hand_at_milk_is_the_dasher_and_crouched_it_tips_the_milk_out() {
    let milk = full(Contents { stage: Stage::Milk, measures: 2 });
    assert_eq!(gesture(milk, None, false), Gesture::Stroke);
    assert!(works_by_holding(milk, None, false));
    assert_eq!(gesture(milk, None, true), Gesture::Pour { churn: BLOCK_CHURN, hand: Hand::Kept });
    assert!(!works_by_holding(milk, None, true), "a crouched hand is tipping, not churning");
    assert!(!works_by_holding(milk, Some(BLOCK_STICK), false));
}

#[test]
fn a_full_churn_is_forty_strokes_and_one_milking_is_ten() {
    assert_eq!(Contents { stage: Stage::Milk, measures: HOLDS }.strokes_needed(), 40);
    assert_eq!(Contents { stage: Stage::Milk, measures: 1 }.strokes_needed(), STROKES_A_MEASURE);
}

#[test]
fn the_butter_comes_and_is_lifted_out_leaving_the_buttermilk() {
    let milk = full(Contents { stage: Stage::Milk, measures: 4 });
    let come = come(milk);
    assert_eq!(contents(come).map(|c| c.stage), Some(Stage::Come));
    let Gesture::Lift { churn, pats } = gesture(come, None, false) else { panic!("the butter did not come out") };
    assert_eq!(pats, 2, "four milkings are two pats");
    assert_eq!(contents(churn), Some(Contents { stage: Stage::Buttermilk, measures: 4 }));
    assert!(!works_by_holding(churn, None, false), "buttermilk is not churned again");
}

#[test]
fn one_milking_still_gives_a_pat_and_three_give_two() {
    assert_eq!(butter_from(1), 1);
    assert_eq!(butter_from(2), 1);
    assert_eq!(butter_from(3), 2);
    assert_eq!(butter_from(4), 2);
}

#[test]
fn the_buttermilk_is_dipped_a_bowl_at_a_time_and_the_last_bowl_empties_the_churn() {
    let mut churn = full(Contents { stage: Stage::Buttermilk, measures: 2 });
    for left in [1u8, 0] {
        let Gesture::Pour { churn: next, hand } = gesture(churn, Some(BLOCK_BOWL), false) else { panic!("not dipped") };
        assert_eq!(hand, Hand::Becomes(BLOCK_BOWL_BUTTERMILK));
        assert_eq!(contents(next).map_or(0, |c| c.measures), left);
        churn = next;
    }
    assert_eq!(churn, BLOCK_CHURN);
}

#[test]
fn a_bowl_cannot_dip_buttermilk_from_under_butter_that_has_not_been_lifted() {
    let come = full(Contents { stage: Stage::Come, measures: 2 });
    assert_eq!(gesture(come, Some(BLOCK_BOWL), false), Gesture::Refused(Notice::ChurnLiftButterFirst));
    assert_eq!(gesture(come, Some(BLOCK_BOWL_MILK), false), Gesture::Refused(Notice::ChurnEmptyItFirst));
}

#[test]
fn buttermilk_is_dipped_or_tipped_and_a_bare_hand_standing_is_told_so() {
    let left = full(Contents { stage: Stage::Buttermilk, measures: 3 });
    assert_eq!(gesture(left, None, false), Gesture::Refused(Notice::ChurnDipOrTip));
    assert_eq!(gesture(left, None, true), Gesture::Pour { churn: BLOCK_CHURN, hand: Hand::Kept });
}

#[test]
fn anything_else_in_the_hand_is_refused_and_said() {
    assert_eq!(gesture(BLOCK_CHURN, Some(BLOCK_STICK), false), Gesture::Refused(Notice::ChurnWillNotTake));
    assert_eq!(gesture(BLOCK_CHURN, Some(BLOCK_JUG), false), Gesture::Refused(Notice::ChurnWillNotTake));
    assert_eq!(gesture(BLOCK_CHURN, None, false), Gesture::Nothing);
}

#[test]
fn butter_feeds_like_a_haunch_and_keeps_longer_than_the_milk_it_came_from() {
    use crate::food;
    let butter = food::nutrition(BLOCK_BUTTER).expect("butter is food");
    let milk = food::nutrition(BLOCK_BOWL_MILK).expect("milk is food");
    assert!(butter > milk * 1.5, "a pat ({butter}) is worth more than a bowl ({milk})");
    assert!(food::is_perishable(BLOCK_BUTTER), "butter goes off in the end");
    let lasts = |b| food::rot_every(b) as f32 / f32::from(food::rot_per_step(b).max(1));
    assert!(lasts(BLOCK_BUTTER) > lasts(BLOCK_BOWL_MILK), "butter keeps longer than milk");
    let buttermilk = food::nutrition(BLOCK_BOWL_BUTTERMILK).expect("buttermilk is food");
    assert!(buttermilk < milk, "the fat went into the butter");
    assert_eq!(food::served_in(BLOCK_BOWL_BUTTERMILK), Some(BLOCK_BOWL), "the bowl comes back");
}
