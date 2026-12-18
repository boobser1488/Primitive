use super::*;
use crate::notice::Notice;
use crate::types::{is_known_block, BLOCK_CAMPFIRE, BLOCK_STICK, BLOCK_STONE};

/// A roast turned a quarter every `every` seconds over a fire of `heat`
/// for `seconds` in all, a tenth of a second at a time.
fn turned_every(heat: f32, every: Option<f32>, seconds: f32) -> Sides {
    let mut sides = [0.0; 4];
    let mut down = 0u8;
    let mut since = 0.0;
    let step = 0.1;
    let mut t = 0.0;
    while t < seconds {
        roast(&mut sides, down, heat, step);
        since += step;
        if let Some(every) = every {
            if since >= every {
                since = 0.0;
                down = (down + 1) % 4;
            }
        }
        t += step;
    }
    sides
}

#[test]
fn every_loaded_spit_reads_back_its_piece_and_the_side_down() {
    for p in 0..PIECES.len() {
        for f in 0..4 {
            let id = loaded(p, f);
            assert_eq!(piece(id), Some(p));
            assert_eq!(facing(id), f);
            assert!(is_valid(id) && is_known_block(id), "row {p} side {f} is an id the game writes");
        }
    }
    assert!(is_known_block(BLOCK_SPIT));
    assert!(!is_known_block(BLOCK_SPIT | (1 << VARIANT_SHIFT)), "a bare spit with a side down is invented");
}

#[test]
fn a_stale_piece_stays_stale_on_the_spit_through_every_turn_and_a_restart() {
    use crate::food::{rot_stage, with_rot_stage, LAST_ROT_STAGE};
    let Gesture::Put(on) = gesture(BLOCK_SPIT, Some(with_rot_stage(BLOCK_RAW_MEAT, 3)), false) else {
        panic!("a stale steak was not put on")
    };
    assert!(is_valid(on) && is_known_block(on), "a stale piece on the spit is an id the game writes");
    let mut id = on;
    for _ in 0..4 {
        id = turned(id);
        assert!(is_valid(id) && id & STALE != 0, "a turn forgot the piece was stale");
    }
    let raw = [0.0; 4];
    let (known, _) = off_the_spit(id, &raw, Some(3)).unwrap();
    assert_eq!((block_kind(known), rot_stage(known)), (BLOCK_RAW_MEAT, 3), "taken off raw, it lost its age");
    // A restart forgets the exact age: the bit says it was old, and it comes
    // off as old as it could have been rather than younger than it was.
    let (forgotten, _) = off_the_spit(id, &raw, None).unwrap();
    assert_eq!(rot_stage(forgotten), LAST_ROT_STAGE);
    // A fresh one is fresh both ways, and a roast is as young as its cooking.
    let Gesture::Put(fresh) = gesture(BLOCK_SPIT, Some(BLOCK_RAW_MEAT), false) else { panic!() };
    assert_eq!(off_the_spit(fresh, &raw, None).unwrap().0, BLOCK_RAW_MEAT);
    let done = [PIECES[0].done * 1.2; 4];
    assert_eq!(off_the_spit(id, &done, Some(3)).unwrap().0, BLOCK_COOKED_MEAT);
}

#[test]
fn a_quarter_turn_four_times_comes_back_round() {
    let mut id = loaded(0, 0);
    for want in [1, 2, 3, 0] {
        id = turned(id);
        assert_eq!(facing(id), want);
    }
    assert_eq!(turned(BLOCK_SPIT), BLOCK_SPIT);
}

#[test]
fn a_spit_stands_over_a_fire_lit_or_not_and_nowhere_else() {
    assert!(stands_over(BLOCK_CAMPFIRE));
    assert!(stands_over(crate::types::BLOCK_CAMPFIRE_LIT));
    assert!(stands_over(crate::types::BLOCK_FIREPIT));
    assert!(!stands_over(BLOCK_STONE));
    assert_eq!(heat_of(BLOCK_CAMPFIRE), 0.0, "a cold fire roasts nothing");
    assert!(heat_of(crate::types::BLOCK_CAMPFIRE_LIT) > 0.0);
}

#[test]
fn left_unturned_the_side_down_chars_while_the_top_is_still_raw() {
    // A haunch over a steady fire, never touched, until its bottom is coal.
    let p = 0;
    let sides = turned_every(1.0, None, PIECES[p].charred() + 1.0);
    assert_eq!(doneness(p, sides[0]), Doneness::Charred, "the side down did not char: {sides:?}");
    assert_eq!(doneness(p, sides[2]), Doneness::Raw, "the top was not raw when the bottom charred: {sides:?}");
    let (item, _) = roasted(p, &sides);
    assert_eq!(item, PIECES[p].raw, "a piece raw on top came off as anything but raw");
}

#[test]
fn turned_steadily_every_side_is_done_together_and_it_comes_off_fine() {
    // A turn every few seconds, until the slowest side is done.
    let p = 0;
    let mut seconds = 0.0;
    let sides = loop {
        seconds += 1.0;
        let sides = turned_every(1.0, Some(4.0), seconds);
        if sides.iter().all(|&h| doneness(p, h) >= Doneness::Done) {
            break sides;
        }
        assert!(seconds < 600.0, "it never got done");
    };
    assert!(sides.iter().all(|&h| doneness(p, h) == Doneness::Done), "a side charred under steady turning: {sides:?}");
    let (item, quality) = roasted(p, &sides);
    assert_eq!(item, crate::types::BLOCK_COOKED_MEAT);
    assert!(quality.byte() >= DONE_QUALITY, "an even roast came off at {}", quality.byte());
    // Better than the fire's screen would have made it on an ordinary day
    // (`Quality::PLAIN` reads as the middle).
    assert!(
        crate::quality::nutrition_scale(quality) > crate::quality::nutrition_scale(crate::quality::Quality::PLAIN),
        "the spit's roast is no better than the embers'"
    );
}

#[test]
fn a_roaring_fire_chars_a_side_far_sooner_than_embers_do() {
    let p = 6;
    let roaring = heat_of(crate::campfire::with_flame(crate::types::BLOCK_CAMPFIRE_LIT, crate::campfire::Flame::Roaring));
    let embers = heat_of(crate::campfire::with_flame(crate::types::BLOCK_CAMPFIRE_LIT, crate::campfire::Flame::Smouldering));
    let chars_in = |heat: f32| PIECES[p].charred() / heat;
    assert!(chars_in(roaring) * 3.0 < chars_in(embers), "a blaze is not much worse than embers");
}

#[test]
fn a_charred_side_comes_off_cooked_at_the_bottom_of_the_scale() {
    let p = 5;
    let sides = [PIECES[p].charred() + 1.0, PIECES[p].done, PIECES[p].done, PIECES[p].done];
    let (item, quality) = roasted(p, &sides);
    assert_eq!(item, crate::types::BLOCK_COOKED_FISH);
    assert_eq!(quality.byte(), CHARRED_QUALITY);
}

#[test]
fn meat_goes_on_a_bare_spit_an_empty_hand_turns_it_and_a_crouch_takes_it_off() {
    let Gesture::Put(on) = gesture(BLOCK_SPIT, Some(crate::types::BLOCK_RIBS), false) else { panic!("refused") };
    assert_eq!(piece(on), Some(6));
    assert_eq!(gesture(on, None, false), Gesture::Turn);
    assert!(turns_by_holding(on, None, false));
    assert_eq!(gesture(on, None, true), Gesture::Take);
    assert!(!turns_by_holding(on, None, true), "a crouched hand is taking it off, not turning");
}

#[test]
fn what_will_not_roast_and_a_second_piece_are_refused_and_said() {
    assert_eq!(gesture(BLOCK_SPIT, Some(BLOCK_STICK), false), Gesture::Refused(Notice::SpitWillNotTake));
    let on = loaded(0, 0);
    assert_eq!(gesture(on, Some(crate::types::BLOCK_RAW_FISH), false), Gesture::Refused(Notice::SpitHoldsMeat));
    assert_eq!(gesture(on, Some(BLOCK_STICK), false), Gesture::Refused(Notice::SpitTurnOrTake));
    assert_eq!(gesture(BLOCK_SPIT, None, false), Gesture::Nothing);
}
