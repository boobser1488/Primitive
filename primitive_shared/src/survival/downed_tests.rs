use super::*;

#[test]
fn every_cause_the_server_writes_lands_on_the_row_it_was_argued_for() {
    let cases = [
        ("drowned", Cause::Drowned),
        ("froze to death", Cause::Cold),
        ("died of heatstroke", Cause::Heat),
        ("starved", Cause::Hunger),
        ("died of thirst", Cause::Thirst),
        ("bled to death", Cause::Bleeding),
        ("burned to death", Cause::Burn),
        ("was struck by lightning", Cause::Burn),
        ("choked on smoke", Cause::Smoke),
        ("drank bad water", Cause::Sickness),
        ("ate something they should not have", Cause::Sickness),
        ("fell from a great height", Cause::Fall),
        ("fell onto a stalagmite", Cause::Fall),
        ("was thrown by a horse", Cause::Fall),
        ("was crushed by a falling tree", Cause::Crushed),
        ("was crushed by falling rock", Cause::Crushed),
        ("was crushed by a collapsing roof", Cause::Crushed),
        ("was buried under falling earth", Cause::Crushed),
        ("was pulled down by a wolf", Cause::Wound),
        ("was struck down by alice", Cause::Wound),
        ("ran into sharpened stakes", Cause::Wound),
        ("was stung to death by bees", Cause::Wound),
    ];
    for (words, cause) in cases {
        assert_eq!(Cause::of(words), cause, "{words:?}");
    }
    // Every animal that can kill is a blow.
    for species in crate::animals::Species::ALL {
        assert_eq!(Cause::of(species.death_cause()), Cause::Wound, "{species:?}");
    }
}

#[test]
fn drowning_and_crushing_kill_at_once_and_everything_else_crawls() {
    for cause in Cause::ALL {
        let instant = matches!(cause, Cause::Drowned | Cause::Crushed);
        assert_eq!(Down::new(cause).is_none(), instant, "{cause:?}");
    }
}

#[test]
fn a_broken_body_crawls_slower_and_longer_than_a_bitten_one() {
    let fall = Down::new(Cause::Fall).unwrap();
    let bite = Down::new(Cause::Wound).unwrap();
    assert!(fall.crawl() < bite.crawl());
    assert!(fall.of > bite.of);
    // ...and bleeding out is the shortest of the blood.
    assert!(Down::new(Cause::Bleeding).unwrap().of < bite.of);
}

#[test]
fn every_crawl_is_slower_than_half_a_walk_and_every_timer_is_long_enough_to_decide_in() {
    for cause in Cause::ALL {
        if let Some(profile) = cause.profile() {
            assert!(profile.crawl > 0.0 && profile.crawl < 0.5, "{cause:?} crawls at {}", profile.crawl);
            assert!(profile.seconds >= 10.0, "{cause:?} gives {} s", profile.seconds);
        }
    }
}

#[test]
fn the_condition_that_downed_a_body_is_the_timer_and_everything_else_takes_from_it() {
    assert!(Cause::Hunger.shares_the_bill(Cause::Hunger));
    assert!(Cause::Cold.shares_the_bill(Cause::Cold));
    assert!(Cause::Bleeding.shares_the_bill(Cause::Wound), "a bite's own blood was billed twice");
    assert!(!Cause::Wound.shares_the_bill(Cause::Wound), "a second bite on a downed body cost nothing");
    assert!(!Cause::Burn.shares_the_bill(Cause::Burn), "a body left in the fire burned no faster");
    assert!(!Cause::Fall.shares_the_bill(Cause::Fall));
    assert!(!Cause::Cold.shares_the_bill(Cause::Fall), "a broken leg in the snow did not freeze");
}

#[test]
fn a_bite_takes_seconds_off_the_clock_and_the_clock_runs_out() {
    let mut down = Down::new(Cause::Wound).unwrap();
    assert!(!down.take(5.0));
    assert!((down.left - (30.0 - 5.0 * SECONDS_PER_HEALTH)).abs() < 1e-4);
    assert!(!down.tick(1.0));
    assert!(down.take(100.0));
    assert_eq!(down.fraction_left(), 0.0);
}

#[test]
fn a_dressing_is_a_bandage_or_a_poultice_and_a_splint_is_a_splint() {
    assert!(Rescue::Dressing.by_treatment(Treatment::Bandage));
    assert!(Rescue::Dressing.by_treatment(Treatment::Poultice));
    assert!(!Rescue::Dressing.by_treatment(Treatment::WillowBark), "bark stopped the bleeding");
    assert!(!Rescue::Dressing.by_treatment(Treatment::Splint));
    assert!(Rescue::Splint.by_treatment(Treatment::Splint));
    assert!(!Rescue::Food.by_treatment(Treatment::Bandage));
}

#[test]
fn a_bandage_from_the_ground_goes_on_the_arm_that_is_bleeding() {
    use crate::injury::{Injuries, Kind, Part};
    let mut body = Injuries::default();
    body.inflict(Part::LeftArm, Kind::Bruise, 0.5);
    body.inflict(Part::RightLeg, Kind::Cut, 0.7);
    assert_eq!(part_to_dress(&body, Treatment::Bandage), Part::RightLeg);
    assert_eq!(part_to_dress(&body, Treatment::WillowBark), Part::LeftArm);
    assert_eq!(part_to_dress(&Injuries::default(), Treatment::Splint), Part::Torso);
}

#[test]
fn a_freezing_body_is_let_up_a_degree_past_the_line_and_not_on_it() {
    use crate::body::FREEZING;
    assert!(!Rescue::Warmth.met_by(FREEZING, false));
    assert!(Rescue::Warmth.met_by(FREEZING + TEMPERATURE_MARGIN_C, false));
    assert!(Rescue::Air.met_by(0.0, true));
    assert!(!Rescue::Food.met_by(30.0, true), "food raised a body nobody fed");
}
