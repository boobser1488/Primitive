use super::*;
use crate::types as t;

/// A share of a full tank, in per cent.
fn per_cent(units: f32) -> f32 {
    units / MAX_STAMINA * 100.0
}

#[test]
fn a_stone_costs_about_three_per_cent_and_a_log_about_ten() {
    let stone = per_cent(effort(Some(t::BLOCK_PEBBLE)));
    let log = per_cent(effort(Some(t::BLOCK_LOG)));
    let stick = per_cent(effort(Some(t::BLOCK_STICK)));
    let fist = per_cent(effort(None));
    assert!((2.5..3.5).contains(&stone), "a pebble costs {stone}%");
    assert!((9.0..11.0).contains(&log), "a log costs {log}%");
    assert!(stick > stone && stick < log, "a stick costs {stick}%, between a stone's {stone} and a log's {log}");
    assert!(fist > 0.0 && fist < stone, "a fist costs {fist}%");
}

#[test]
fn every_blow_costs_something_and_none_costs_more_than_the_dearest() {
    for def in crate::blocks::BLOCKS {
        let cost = per_cent(effort(Some(def.id)));
        assert!(cost.is_finite() && cost > 0.0, "{} costs {cost}%", def.name);
        assert!(cost <= 15.0 + 1e-3, "a blow with {} costs {cost}% of the tank", def.name);
    }
}

#[test]
fn a_throw_costs_in_proportion_to_how_hard_and_a_tap_costs_nothing() {
    let whole = effort(Some(t::BLOCK_PEBBLE));
    assert_eq!(throw_effort(t::BLOCK_PEBBLE, 1.0), whole);
    assert!((throw_effort(t::BLOCK_PEBBLE, 0.5) - whole * 0.5).abs() < 1e-6);
    assert_eq!(throw_effort(t::BLOCK_PEBBLE, 0.0), 0.0);
    assert_eq!(throw_effort(t::BLOCK_PEBBLE, 40.0), whole);
    assert_eq!(throw_effort(t::BLOCK_PEBBLE, f32::NAN), 0.0);
}

#[test]
fn a_blow_with_no_breath_for_it_is_half_a_blow_and_never_none() {
    let cost = effort(Some(t::BLOCK_PEBBLE));
    assert_eq!(strength(MAX_STAMINA, cost), 1.0);
    assert_eq!(strength(cost, cost), 1.0);
    assert_eq!(strength(0.0, cost), TIRED_STRENGTH);
    assert_eq!(strength(cost * 0.9, cost), TIRED_STRENGTH);
    assert_eq!(TIRED_STRENGTH, 0.5);
    // What costs nothing is never weak; a nonsense tank is an empty one.
    assert_eq!(strength(0.0, 0.0), 1.0);
    assert_eq!(strength(f32::NAN, cost), TIRED_STRENGTH);
    assert_eq!(strength(0.0, f32::NAN), 1.0);
}
