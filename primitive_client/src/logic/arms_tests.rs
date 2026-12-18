use super::*;
use crate::logic::stamina::Stamina;
use primitive_shared::arms::{BLOCK_BOW, BLOCK_FLINT_ARROW, BLOCK_WOODEN_SHIELD};

fn at(now: Instant, seconds: f32) -> Instant {
    now + Duration::from_secs_f32(seconds)
}

fn bow_wants(draw: bool) -> Wants {
    Wants { draw, bow: Some(BLOCK_BOW), arrow: Some(BLOCK_FLINT_ARROW), ..Wants::default() }
}

#[test]
fn holding_the_button_draws_and_letting_go_looses() {
    let now = Instant::now();
    let mut arms = Arms::default();
    let mut stamina = Stamina::new();
    assert_eq!(arms.step(0.016, now, bow_wants(true), &mut stamina), vec![Order::Draw(true)]);
    for i in 0..60 {
        assert!(arms.step(0.016, at(now, i as f32 * 0.016), bow_wants(true), &mut stamina).is_empty());
    }
    assert!(arms.draw_power().unwrap() > 0.9, "a second on the string drew {:?}", arms.draw_power());
    assert_eq!(arms.step(0.016, at(now, 1.0), bow_wants(false), &mut stamina), vec![Order::Loose]);
    assert!(arms.draw_power().is_none());
}

#[test]
fn a_flick_of_the_string_is_let_down_not_shot() {
    let now = Instant::now();
    let mut arms = Arms::default();
    let mut stamina = Stamina::new();
    arms.step(0.016, now, bow_wants(true), &mut stamina);
    assert_eq!(arms.step(0.016, at(now, 0.016), bow_wants(false), &mut stamina), vec![Order::Draw(false)]);
}

#[test]
fn a_draw_held_too_long_shakes_and_tires_and_the_arms_give_out() {
    let now = Instant::now();
    let mut arms = Arms::default();
    let mut stamina = Stamina::new();
    arms.step(0.016, now, bow_wants(true), &mut stamina);
    let mut loosed = false;
    let mut swayed = false;
    for i in 0..(60 * 10) {
        let orders = arms.step(1.0 / 60.0, at(now, i as f32 / 60.0), bow_wants(true), &mut stamina);
        stamina.update(1.0 / 60.0, 0.0, false);
        swayed |= arms.sway() != (0.0, 0.0);
        if orders.contains(&Order::Loose) {
            loosed = true;
            break;
        }
    }
    assert!(swayed, "a draw held for seconds never shook");
    assert!(loosed, "a draw held for ten seconds never gave out");
    assert!(stamina.current() < crate::logic::stamina::MAX_STAMINA, "holding a full draw cost nothing");
}

#[test]
fn the_shield_comes_up_with_the_key_and_not_while_knocked_aside_or_dazed() {
    let now = Instant::now();
    let mut arms = Arms::default();
    let mut stamina = Stamina::new();
    let wants = Wants { guard: true, shield: Some(BLOCK_WOODEN_SHIELD), ..Wants::default() };
    assert_eq!(arms.step(0.016, now, wants, &mut stamina), vec![Order::Guard(true)]);
    assert!(arms.is_guarding());
    // Knocked aside by a club.
    arms.told(
        &ServerMessage::Struck { part: 2, blocked: true, dazed: 0.0, guard_down: 1.6, shove: [0.0; 3], disarmed: false },
        now,
    );
    assert!(!arms.is_guarding());
    assert!(arms.step(0.016, at(now, 0.5), wants, &mut stamina).is_empty(), "a knocked shield came straight back up");
    assert_eq!(arms.step(0.016, at(now, 1.7), wants, &mut stamina), vec![Order::Guard(true)]);
    // No shield in the belt: nothing to raise.
    let empty = Wants { guard: true, ..Wants::default() };
    assert_eq!(arms.step(0.016, at(now, 1.8), empty, &mut stamina), vec![Order::Guard(false)]);
}

/// **A loosed arrow is drawn leaving the bow, and is on its own flight
/// a moment later.** It used to start on the line of sight, end-on to
/// the eye: the arrow on the string vanished and nothing flew.
#[test]
fn a_loosed_arrow_is_drawn_leaving_the_bow_and_is_on_its_flight_within_a_few_frames() {
    let mut arms = Arms::default();
    let eye = glam::DVec3::new(0.5, 40.5, 0.5);
    arms.loosed(eye, Vec3::X, BLOCK_BOW, 1.0, BLOCK_FLINT_ARROW, crate::logic::hand::loosed_from());
    let open = |_: i32, _: i32, _: i32| Some(primitive_shared::types::BLOCK_AIR);
    arms.fly(1.0 / 60.0, (0.0, 0.0), open);
    let arrow = arms.flights[0];
    let flight = glam::DVec3::new(arrow.flight.at.0, arrow.flight.at.1, arrow.flight.at.2);
    let drawn = arrow.drawn_at();
    // Below the line of sight, where the bow is, and out ahead of the
    // fingers by its own length: the look is +x.
    assert!(drawn.y < flight.y - 0.05 && drawn.x > flight.x + 0.5, "drawn at {drawn} for a flight at {flight}");
    for _ in 0..12 {
        arms.fly(1.0 / 60.0, (0.0, 0.0), open);
    }
    let arrow = arms.flights[0];
    let flight = glam::DVec3::new(arrow.flight.at.0, arrow.flight.at.1, arrow.flight.at.2);
    assert!(arrow.drawn_at().distance(flight) < 1e-6, "still drawn {} off its flight", arrow.drawn_at().distance(flight));
}

#[test]
fn own_arrows_fly_the_servers_flight_and_stop_in_a_wall() {
    let mut arms = Arms::default();
    arms.loosed(glam::DVec3::new(0.5, 40.5, 0.5), Vec3::X, BLOCK_BOW, 1.0, BLOCK_FLINT_ARROW, crate::logic::hand::loosed_from());
    let wall = |x: i32, _: i32, _: i32| Some(if x == 10 { primitive_shared::types::BLOCK_LOG } else { primitive_shared::types::BLOCK_AIR });
    for _ in 0..60 {
        arms.fly(1.0 / 60.0, (0.0, 0.0), wall);
    }
    let arrow = arms.flights.first().expect("the arrow vanished");
    assert!(arrow.landed.is_some(), "the arrow went through the wall");
    assert!((arrow.flight.at.0 - 10.1).abs() < 0.2);
    assert!(arms.flights.iter().all(|p| p.landed.is_some()), "an arrow in a wall is still in the air");
}
