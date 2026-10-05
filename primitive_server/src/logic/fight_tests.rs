use super::*;
use primitive_shared::arms::{BLOCK_BOW, BLOCK_CLUB, BLOCK_WOODEN_SHIELD};
use primitive_shared::types::BLOCK_FLINT_SPEAR;

fn at(now: Instant, seconds: f32) -> Instant {
    now + Duration::from_secs_f32(seconds)
}

#[test]
fn a_shield_held_up_takes_a_blow_from_the_front_and_not_from_behind() {
    let victim = (0.0, 40.0, 0.0);
    let shield = Some((3, BLOCK_WOODEN_SHIELD));
    let from_front = Aimed::from((3.0, 41.0, 0.0));
    let from_behind = Aimed::from((-3.0, 41.0, 0.0));
    let from_side = Aimed::from((0.0, 41.0, 3.0));
    let front = shield_takes(shield, victim, 0.0, &from_front, 3.0).expect("the shield let a blow through its face");
    assert!(front.through < 3.0 && front.through > 0.0, "the shield turned {}", 3.0 - front.through);
    assert!(!front.knocked, "a spear's weight knocked a shield aside");
    assert!(shield_takes(shield, victim, 0.0, &from_behind, 3.0).is_none(), "a shield turned a blow in the back");
    assert!(shield_takes(shield, victim, 0.0, &from_side, 3.0).is_none(), "a shield turned a blow round its edge");
    assert!(shield_takes(None, victim, 0.0, &from_front, 3.0).is_none(), "a lowered shield turned a blow");
    assert!(shield_takes(shield, victim, 0.0, &Aimed::default(), 3.0).is_none(), "a blow from nowhere met a shield");
}

#[test]
fn a_club_and_a_blow_heavier_than_the_shield_knock_it_aside() {
    let victim = (0.0, 40.0, 0.0);
    let shield = Some((0, BLOCK_WOODEN_SHIELD));
    let club = Aimed { held: Some(BLOCK_CLUB), ..Aimed::from((3.0, 41.0, 0.0)) };
    assert!(shield_takes(shield, victim, 0.0, &club, 3.6).unwrap().knocked);
    let bear = Aimed::from((3.0, 41.0, 0.0));
    assert!(shield_takes(shield, victim, 0.0, &bear, 12.0).unwrap().knocked);
    let boar = Aimed { shoves: true, ..Aimed::from((3.0, 40.5, 0.0)) };
    let taken = shield_takes(shield, victim, 0.0, &boar, 4.0).unwrap();
    let shove = taken.shove.expect("a boar's charge on a shield moved nobody");
    assert!(shove.0 < 0.0, "the boar knocked its victim towards itself");
    assert!(taken.knocked);
}

#[test]
fn a_wind_up_struck_before_it_lands_loses_the_blow() {
    let now = Instant::now();
    let spear = Some(BLOCK_FLINT_SPEAR);
    let mut fighter = Fighter::default();
    fighter.wind_up(now);
    fighter.hurt(at(now, 0.2));
    assert_eq!(fighter.lands(at(now, 0.42), spear), Err(Refused::Interrupted));
    // The next one, begun after the blow, lands.
    fighter.wind_up(at(now, 1.5));
    assert_eq!(fighter.lands(at(now, 1.92), spear), Ok(()));
}

#[test]
fn a_client_that_never_says_it_is_winding_up_is_judged_as_though_it_did() {
    let now = Instant::now();
    let spear = Some(BLOCK_FLINT_SPEAR);
    let mut fighter = Fighter::default();
    fighter.hurt(at(now, 0.3));
    assert_eq!(fighter.lands(at(now, 0.5), spear), Err(Refused::Interrupted));
}

#[test]
fn a_fist_has_no_wind_up_to_interrupt() {
    let now = Instant::now();
    let mut fighter = Fighter::default();
    fighter.hurt(now);
    assert_eq!(fighter.lands(now, None), Ok(()));
}

#[test]
fn a_dazed_head_cannot_strike_guard_or_draw() {
    let now = Instant::now();
    let mut fighter = Fighter::default();
    fighter.daze(now, combat::DAZED_SECONDS);
    assert_eq!(fighter.lands(at(now, 0.5), None), Err(Refused::Dazed));
    assert!(!fighter.raise(at(now, 0.5)));
    assert!(!fighter.begin_draw(at(now, 0.5), BLOCK_BOW));
    assert!(fighter.raise(at(now, combat::DAZED_SECONDS + 0.1)), "the daze never wore off");
}

#[test]
fn a_swing_lowers_the_shield_and_it_waits_for_the_arm_to_come_back() {
    let now = Instant::now();
    let spear = Some(BLOCK_FLINT_SPEAR);
    let mut fighter = Fighter::default();
    assert!(fighter.raise(now));
    fighter.wind_up(at(now, 0.1));
    assert!(!fighter.is_guarding(), "a thrust began behind a raised shield");
    assert_eq!(fighter.lands(at(now, 0.52), spear), Ok(()));
    assert!(!fighter.raise(at(now, 0.7)), "the shield came up with the spear still out");
    assert!(fighter.raise(at(now, 1.2)));
}

#[test]
fn a_knocked_shield_arm_stays_down_for_its_time() {
    let now = Instant::now();
    let mut fighter = Fighter::default();
    fighter.raise(now);
    fighter.knock_guard(now, arms::KNOCKED_SECONDS);
    assert!(!fighter.is_guarding());
    assert!(!fighter.raise(at(now, 1.0)));
    assert!(fighter.raise(at(now, arms::KNOCKED_SECONDS + 0.1)));
}

#[test]
fn a_draw_is_timed_by_the_server_and_a_hit_spoils_it() {
    let now = Instant::now();
    let mut fighter = Fighter::default();
    assert!(fighter.begin_draw(now, BLOCK_BOW));
    let (bow, held) = fighter.loose(at(now, 0.5), Some(BLOCK_BOW)).expect("a drawn bow did not loose");
    assert_eq!(bow, BLOCK_BOW);
    assert!((held - 0.5).abs() < 0.01);
    fighter.begin_draw(now, BLOCK_BOW);
    fighter.hurt(at(now, 0.3));
    assert!(fighter.loose(at(now, 0.6), Some(BLOCK_BOW)).is_none(), "a struck archer still loosed");
    // A bow put away mid-draw looses nothing.
    fighter.begin_draw(now, BLOCK_BOW);
    assert!(fighter.loose(at(now, 0.6), None).is_none());
    // Held until the arms gave out: nothing.
    fighter.begin_draw(now, BLOCK_BOW);
    assert!(fighter.loose(at(now, 30.0), Some(BLOCK_BOW)).is_none());
}
