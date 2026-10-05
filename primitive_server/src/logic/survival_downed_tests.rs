use super::*;
use primitive_shared::downed::{Cause, OVERKILL, RAISED_HEALTH, SECONDS_PER_HEALTH};
use primitive_shared::types::{BLOCK_BANDAGE, BLOCK_BREAD, BLOCK_SPLINT};

/// Runs a downed body's clock at 20 Hz until it gets up, dies, or
/// `seconds` pass. Answers the outcome that ended it, if one did.
fn lie_for(vitals: &mut Vitals, seconds: f32) -> Outcome {
    let mut t = 0.0;
    while t < seconds {
        let outcome = vitals.step_downed(0.05);
        if outcome != Outcome::Unchanged {
            return outcome;
        }
        t += 0.05;
    }
    Outcome::Unchanged
}

#[test]
fn the_overkill_line_is_one_whole_bar_of_health() {
    assert_eq!(OVERKILL, MAX_HEALTH, "downed::OVERKILL has drifted from the server's bar");
}

#[test]
fn a_body_that_gives_out_goes_down_and_is_not_dead() {
    let mut vitals = Vitals::new();
    assert_eq!(vitals.hurt(MAX_HEALTH, "was pulled down by a wolf"), Outcome::Changed);
    assert!(!vitals.is_dead());
    let down = vitals.downed().expect("not down");
    assert_eq!(down.cause, Cause::Wound);
    assert_eq!(vitals.health(), 0.0);
    assert!(vitals.take_downed_report(), "the client was never told it was down");
    assert!(!vitals.take_downed_report(), "told twice");
}

#[test]
fn drowning_a_tree_and_a_blow_a_bar_past_zero_still_kill_at_once() {
    let mut drowned = Vitals::new();
    assert!(matches!(drowned.hurt(MAX_HEALTH, "drowned"), Outcome::Died { .. }));
    let mut crushed = Vitals::new();
    assert!(matches!(crushed.hurt(f32::MAX, "was crushed by a falling tree"), Outcome::Died { .. }));
    let mut cliff = Vitals::new();
    assert!(matches!(cliff.hurt(MAX_HEALTH * 2.0 + 1.0, "fell from a great height"), Outcome::Died { .. }));
    assert!(cliff.is_dead() && cliff.downed().is_none());
}

#[test]
fn a_downed_body_left_alone_dies_when_the_clock_runs_out_with_the_words_that_downed_it() {
    let mut vitals = Vitals::new();
    vitals.hurt(MAX_HEALTH, "fell from a great height");
    let of = vitals.downed().unwrap().of;
    assert_eq!(lie_for(&mut vitals, of - 1.0), Outcome::Unchanged, "died before the clock ran out");
    assert_eq!(
        lie_for(&mut vitals, 2.0),
        Outcome::Died { cause: "fell from a great height".to_string() }
    );
    assert!(vitals.is_dead());
}

#[test]
fn an_animal_still_biting_a_downed_body_finishes_it_sooner() {
    let mut vitals = Vitals::new();
    vitals.hurt(MAX_HEALTH, "was pulled down by a wolf");
    let before = vitals.downed().unwrap().left;
    assert_eq!(vitals.hurt(5.0, "was pulled down by a wolf"), Outcome::Unchanged);
    let after = vitals.downed().unwrap().left;
    assert!((before - after - 5.0 * SECONDS_PER_HEALTH).abs() < 1e-3, "a bite took {} s", before - after);
    let mut bites = 0;
    while !vitals.is_dead() {
        vitals.hurt(5.0, "was pulled down by a wolf");
        bites += 1;
        assert!(bites < 10, "a wolf never finished a downed player");
    }
}

#[test]
fn the_hunger_that_downed_a_body_is_not_billed_twice_but_a_fall_on_top_of_it_is() {
    let mut vitals = Vitals::new();
    vitals.hurt(MAX_HEALTH, "starved");
    let left = vitals.downed().unwrap().left;
    vitals.hurt(1.0, "starved");
    assert_eq!(vitals.downed().unwrap().left, left, "the hunger that was the clock took from the clock");
    vitals.hurt(2.0, "fell from a great height");
    assert!(vitals.downed().unwrap().left < left, "a fall onto a starving body cost nothing");
}

#[test]
fn a_starving_body_on_the_ground_is_raised_by_a_mouthful() {
    let mut vitals = Vitals::new();
    vitals.set_nourishment(0.0);
    vitals.hurt(MAX_HEALTH, "starved");
    assert!(!matches!(vitals.eat(BLOCK_BREAD), Outcome::Unchanged), "the bread was refused");
    assert_eq!(vitals.step_downed(0.05), Outcome::Changed);
    assert!(vitals.downed().is_none());
    assert_eq!(vitals.health(), RAISED_HEALTH);
    assert!(!vitals.is_dead());
}

#[test]
fn a_bandage_raises_a_bitten_body_even_where_the_bite_left_only_a_bruise() {
    let mut vitals = Vitals::new();
    vitals.hurt(MAX_HEALTH, "was gored by a boar");
    assert!(vitals.treat(injury::Part::Head, BLOCK_BANDAGE).is_ok(), "the bandage was refused to a downed body");
    assert_eq!(vitals.step_downed(0.05), Outcome::Changed);
    assert!(vitals.downed().is_none());
}

#[test]
fn the_wrong_help_is_no_help() {
    // A bandage on a body the cold put down, and bread on a broken one.
    let mut cold = Vitals::new();
    cold.set_warmth(body::FREEZING - 5.0, 0.0);
    cold.hurt(MAX_HEALTH, "froze to death");
    assert!(cold.treat(injury::Part::Head, BLOCK_BANDAGE).is_err());
    assert_eq!(cold.step_downed(0.05), Outcome::Unchanged);
    let mut fallen = Vitals::new();
    fallen.set_nourishment(5.0);
    fallen.hurt(MAX_HEALTH, "fell from a great height");
    fallen.eat(BLOCK_BREAD);
    assert_eq!(fallen.step_downed(0.05), Outcome::Unchanged, "bread set a broken leg");
    assert!(fallen.treat(injury::Part::Torso, BLOCK_SPLINT).is_ok());
    assert_eq!(fallen.step_downed(0.05), Outcome::Changed);
}

#[test]
fn a_freezing_body_is_raised_by_the_fire_it_crawled_to() {
    let mut vitals = Vitals::new();
    vitals.set_warmth(body::FREEZING - 4.0, 0.0);
    vitals.hurt(MAX_HEALTH, "froze to death");
    assert_eq!(vitals.step_downed(0.05), Outcome::Unchanged);
    vitals.warm_by(8.0);
    assert_eq!(vitals.step_downed(0.05), Outcome::Changed, "warm again at {}", vitals.temperature());
}

#[test]
fn a_downed_body_does_not_mend_and_letting_go_is_dying_now() {
    let mut vitals = Vitals::new();
    vitals.hurt(MAX_HEALTH, "was pulled down by a wolf");
    vitals.last_damage = Instant::now() - std::time::Duration::from_secs(3600);
    assert_eq!(vitals.regenerate(100.0), Outcome::Unchanged);
    assert_eq!(vitals.health(), 0.0);
    assert_eq!(vitals.give_up(), Outcome::Died { cause: "was pulled down by a wolf".to_string() });
    vitals.respawn();
    assert!(vitals.downed().is_none() && !vitals.is_dead());
    assert_eq!(vitals.give_up(), Outcome::Unchanged, "a standing player gave up");
}
