use super::*;

#[test]
fn every_id_this_file_owns_is_in_the_combat_range_and_under_the_index() {
    for id in ALL {
        assert!((870..=899).contains(&id), "{id} is outside the range the combat work was given");
        assert!(usize::from(id) < 1024, "{id} is past the block index");
    }
    let mut sorted = ALL.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), ALL.len(), "two arms share an id");
}

#[test]
fn the_composite_bow_throws_further_and_is_slower_to_draw_and_to_hold() {
    let (simple, composite) = (bow(BLOCK_BOW).unwrap(), bow(BLOCK_COMPOSITE_BOW).unwrap());
    assert!(composite.speed > simple.speed);
    assert!(composite.draw_seconds > simple.draw_seconds);
    assert!(composite.hold_cost > simple.hold_cost);
}

#[test]
fn a_longer_draw_throws_harder_up_to_the_full_draw_and_no_further() {
    let bow = bow(BLOCK_BOW).unwrap();
    let quick = loose_speed(bow, draw_power(bow, 0.2));
    let full = loose_speed(bow, draw_power(bow, bow.draw_seconds));
    let held = loose_speed(bow, draw_power(bow, 5.0));
    assert!(quick < full, "a snatched shot is as fast as a full one");
    assert_eq!(full, held, "holding past full draw threw harder");
    assert_eq!(full, bow.speed);
}

#[test]
fn the_aim_is_steady_at_first_and_shakes_when_the_draw_is_held_too_long() {
    assert_eq!(hold_sway(1.0), 0.0);
    assert_eq!(hold_sway(STEADY_FOR), 0.0);
    assert!(hold_sway(STEADY_FOR + 1.0) > 0.0);
    assert!(hold_sway(LONGEST_HOLD) > hold_sway(STEADY_FOR + 1.0));
}

#[test]
fn a_better_head_bites_deeper_and_breaks_less() {
    let order = [Head::Bone, Head::Flint, Head::Copper, Head::Bronze, Head::Iron];
    for pair in order.windows(2) {
        assert!(pair[1].bite() > pair[0].bite(), "{:?} bites no deeper than {:?}", pair[1], pair[0]);
        assert!(pair[1].breaks() < pair[0].breaks(), "{:?} breaks as often as {:?}", pair[1], pair[0]);
    }
}

#[test]
fn poison_on_an_arrow_is_three_doses_spent_one_a_hit() {
    let clean = BLOCK_FLINT_ARROW;
    let smeared = with_doses(clean, POISON_DOSES);
    assert_eq!(arrow_doses(clean), 0);
    assert_eq!(arrow_doses(smeared), 3);
    assert_eq!(block_kind(smeared), clean, "the paste changed what the arrow is");
    let once = spend_dose(smeared);
    let twice = spend_dose(once);
    let thrice = spend_dose(twice);
    assert_eq!((arrow_doses(once), arrow_doses(twice), arrow_doses(thrice)), (2, 1, 0));
    assert_eq!(thrice, clean, "a spent arrow is not a clean arrow");
    assert_eq!(spend_dose(clean), clean);
    assert!(is_known_arrow(smeared) && is_known_arrow(clean));
    assert!(!is_known_arrow(clean | (0b100 << VARIANT_SHIFT)));
    assert_eq!(with_doses(BLOCK_BOW, 3), BLOCK_BOW, "a bow took paste");
}

#[test]
fn a_better_shield_turns_more_and_costs_more_to_carry() {
    let [wood, hide, bound] =
        [BLOCK_WOODEN_SHIELD, BLOCK_HIDE_SHIELD, BLOCK_BOUND_SHIELD].map(|id| shield(id).unwrap());
    assert!(wood.stops < hide.stops && hide.stops < bound.stops);
    assert!(wood.holds < hide.holds && hide.holds < bound.holds);
    assert!(wood.slows > hide.slows && hide.slows > bound.slows, "the heavier shield is not the slower one");
    for s in [wood, hide, bound] {
        assert!(s.stops < 1.0, "a shield that turns everything ends every fight");
    }
}
