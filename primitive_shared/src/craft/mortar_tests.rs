use super::*;
use crate::notice::Notice;
use crate::types::{is_known_block, BLOCK_STICK};

#[test]
fn every_loaded_mortar_reads_back_what_was_put_in_it() {
    for grind in 0..GRINDS.len() {
        for count in 1..=HOLDS {
            for ground in [false, true] {
                let c = Contents { grind, count, ground };
                let id = loaded(c);
                assert_eq!(contents(id), Some(c), "{c:?} came back as {:?}", contents(id));
                assert!(is_valid(id) && is_known_block(id), "{c:?} is an id the game writes");
            }
        }
    }
}

#[test]
fn an_empty_mortar_holds_nothing_and_carries_no_bits() {
    assert_eq!(contents(BLOCK_MORTAR_BOWL), None);
    assert!(is_known_block(BLOCK_MORTAR_BOWL));
    assert!(!is_known_block(BLOCK_MORTAR_BOWL | (1 << crate::types::VARIANT_SHIFT)), "an empty mortar with a count is invented");
}

#[test]
fn a_herb_in_an_empty_bowl_goes_in_and_a_second_of_it_joins_the_first() {
    let Gesture::Put(one) = gesture(BLOCK_MORTAR_BOWL, Some(BLOCK_PLANTAIN), false) else { panic!("refused") };
    assert_eq!(contents(one).map(|c| c.count), Some(1));
    let Gesture::Put(two) = gesture(one, Some(BLOCK_PLANTAIN), false) else { panic!("refused") };
    assert_eq!(contents(two).map(|c| c.count), Some(2));
}

#[test]
fn a_bowl_takes_four_handfuls_and_says_so_at_the_fifth() {
    let full = loaded(Contents { grind: 4, count: HOLDS, ground: false });
    assert_eq!(gesture(full, Some(BLOCK_CORNFLOWER), false), Gesture::Refused(Notice::MortarFull));
}

#[test]
fn a_second_kind_is_refused_until_the_first_is_out() {
    let poppies = loaded(Contents { grind: 7, count: 1, ground: false });
    assert_eq!(gesture(poppies, Some(BLOCK_CORNFLOWER), false), Gesture::Refused(Notice::MortarHoldsOther));
}

#[test]
fn a_stick_does_not_go_in_a_mortar_and_the_player_is_told() {
    assert_eq!(gesture(BLOCK_MORTAR_BOWL, Some(BLOCK_STICK), false), Gesture::Refused(Notice::MortarWillNotGrind));
}

#[test]
fn an_empty_hand_at_raw_handfuls_pounds_and_crouching_takes_them_back() {
    let raw = loaded(Contents { grind: 2, count: 3, ground: false });
    assert_eq!(gesture(raw, None, false), Gesture::Stroke);
    assert_eq!(gesture(raw, None, true), Gesture::Take { block: BLOCK_RUSTY_STONE, count: 3 });
}

#[test]
fn an_empty_hand_at_paste_takes_the_paste_out() {
    let paste = ground_up(loaded(Contents { grind: 4, count: 2, ground: false }));
    assert_eq!(gesture(paste, None, false), Gesture::Take { block: BLOCK_DYE_BLUE, count: 2 });
    assert_eq!(gesture(paste, Some(BLOCK_CORNFLOWER), false), Gesture::Refused(Notice::MortarTakePasteFirst));
}

#[test]
fn a_leaf_pounded_is_a_poultice_where_the_hand_needs_two_and_a_strand() {
    // The decision the mortar is: one leaf here against two and a fibre in
    // the hand (`crafting`, "leaf poultice").
    let one_leaf = ground_up(loaded(Contents { grind: 0, count: 1, ground: false }));
    assert_eq!(spilled(one_leaf), Some((BLOCK_POULTICE, 1)));
    let hand = crate::crafting::RECIPES.iter().find(|r| r.name == "leaf poultice").expect("the hand's poultice");
    assert!(hand.inputs.iter().any(|&(b, n)| b == BLOCK_PLANTAIN && n == 2));
}

#[test]
fn a_stone_takes_more_strokes_than_a_petal() {
    let stone = GRINDS[grind_of(BLOCK_RUSTY_STONE).unwrap()].strokes;
    let petal = GRINDS[grind_of(BLOCK_POPPY).unwrap()].strokes;
    assert!(stone >= 2 * petal, "a stone {stone} strokes, a petal {petal}");
}

#[test]
fn four_stones_are_under_a_minute_of_pounding() {
    // The longest bowl there is, at the arm's rhythm: work, not a wait.
    let c = Contents { grind: grind_of(BLOCK_RUSTY_STONE).unwrap(), count: HOLDS, ground: false };
    let seconds = c.strokes_needed() as f32 * STROKE_SECONDS;
    assert!((15.0..60.0).contains(&seconds), "{seconds} s");
}

#[test]
fn every_grind_comes_out_as_something_the_game_knows() {
    for g in GRINDS {
        assert!(is_known_block(g.raw) && is_known_block(g.paste), "{g:?}");
    }
}

#[test]
fn the_strokes_floor_is_under_the_arms_rhythm() {
    assert!(STROKE_FLOOR_SECONDS < STROKE_SECONDS * 0.8);
}
