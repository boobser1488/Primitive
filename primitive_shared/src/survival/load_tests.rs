use super::*;

#[test]
fn an_empty_pack_costs_nothing() {
    assert_eq!(load_fraction(0.0), 0.0);
    assert_eq!(speed_scale(0.0), 1.0);
    assert_eq!(fall_multiplier(0.0), 1.0);
}

#[test]
fn a_heavier_pack_is_always_slower_and_always_hurts_more() {
    let mut last_speed = f32::MAX;
    let mut last_fall = 0.0;
    for kg in (0..=400).step_by(5) {
        let speed = speed_scale(kg as f32);
        let fall = fall_multiplier(kg as f32);
        assert!(speed <= last_speed, "speed rose at {kg} kg");
        assert!(fall >= last_fall, "fall damage fell at {kg} kg");
        last_speed = speed;
        last_fall = fall;
    }
}

#[test]
fn a_days_kit_is_not_felt_and_a_third_of_a_tonne_does_not_move() {
    // "сейчас игрок носит чуть-ли не тонны и ему нормально".
    assert_eq!(speed_scale(FREE_CARRY_KG), 1.0, "the tools and a day's food slowed a player down");
    assert_eq!(speed_scale(300.0), 0.0, "three hundred kilograms was still walked home");
    assert!(can_jump(FREE_CARRY_KG) && can_sprint(FREE_CARRY_KG));
}

#[test]
fn each_stage_of_a_load_takes_away_what_it_says() {
    assert_eq!(burden(20.0), Burden::Light);
    assert_eq!(burden(30.0), Burden::Laden);
    assert!(speed_scale(30.0) < 1.0, "thirty kilos did not slow a walk");
    assert!(can_sprint(39.0) && can_jump(39.0), "a laden player lost the run");
    assert_eq!(burden(55.0), Burden::Heavy);
    assert!(!can_sprint(55.0), "a player ran under a sack and a half");
    assert!(!can_jump(55.0), "a player jumped under a sack and a half");
    assert!(!must_rest(55.0, true), "a merely heavy load stopped a player");
    assert_eq!(burden(90.0), Burden::Staggering);
    assert!(speed_scale(90.0) > 0.0, "a staggering load did not move at all");
    assert!(must_rest(90.0, true), "out of breath under ninety kilos, and still walking");
    assert!(!must_rest(90.0, false), "a staggering player with breath left was held");
    assert_eq!(burden(120.0), Burden::Immovable);
    assert_eq!(speed_scale(120.0), 0.0, "a hundred and twenty kilos moved");
}

#[test]
fn the_stages_meet_without_a_step_in_the_pace() {
    // A kilo either side of a line is a kilo, and the pace says so: a
    // jump in it would be a stage felt as a wall rather than a weight.
    for line in [FREE_CARRY_KG, WALK_ONLY_KG, STAGGER_KG] {
        let gap = speed_scale(line - 0.01) - speed_scale(line + 0.01);
        assert!(gap.abs() < 0.01, "the pace steps by {gap} at {line} kg");
    }
}

#[test]
fn a_full_load_is_slow_but_still_moves_and_one_more_stone_stops_it() {
    let scale = speed_scale(CARRY_CAPACITY_KG);
    assert!((scale - PACE_AT_CAPACITY).abs() < 1e-5);
    assert!(scale > 0.0, "a full load must not freeze the player");
    assert_eq!(speed_scale(CARRY_CAPACITY_KG + 1.0), 0.0);
}

#[test]
fn a_full_load_makes_a_fall_hurt_twice_as_much() {
    assert!((fall_multiplier(CARRY_CAPACITY_KG) - MAX_FALL_MULTIPLIER).abs() < 1e-5);
    // And it saturates rather than running away.
    assert!((fall_multiplier(CARRY_CAPACITY_KG * 10.0) - MAX_FALL_MULTIPLIER).abs() < 1e-5);
}

#[test]
fn nonsense_weights_are_refused_rather_than_believed() {
    // This number comes off the wire, so none of it is trusted.
    assert_eq!(sanitize(f32::NAN), 0.0);
    assert_eq!(sanitize(-100.0), 0.0);
    assert_eq!(sanitize(f32::INFINITY), 0.0);
    assert_eq!(sanitize(1e30), MAX_BELIEVABLE_KG);
    assert_eq!(sanitize(50.0), 50.0);

    // And the derived values stay sane whatever they are handed.
    for kg in [f32::NAN, f32::INFINITY, -1.0] {
        assert_eq!(speed_scale(kg), 1.0, "{kg} kg stranded a player");
    }
    for kg in [f32::NAN, f32::INFINITY, -1.0, 1e30] {
        assert!(speed_scale(kg).is_finite());
        assert!(fall_multiplier(kg).is_finite() && fall_multiplier(kg) >= 1.0);
    }
}

#[test]
fn a_stack_of_stone_is_several_trips_and_not_one() {
    // The tuning claim in the docs, kept honest: a slot of stone is
    // storage, and walking off with a whole one is a mistake.
    let stack = crate::types::block_weight(crate::types::BLOCK_STONE) * 128.0;
    let loads = stack / CARRY_CAPACITY_KG;
    assert!(
        (2.0..6.0).contains(&loads),
        "a stack of stone is {loads:.1} loads, which makes weight either pointless or unplayable"
    );
}
