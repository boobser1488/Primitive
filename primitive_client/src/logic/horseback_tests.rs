use super::*;
use primitive_shared::types::{BLOCK_AIR, BLOCK_GRASS};

fn flat(x: i32, y: i32, z: i32) -> Option<BlockId> {
    if x.abs() > 200 || z.abs() > 200 {
        return None;
    }
    Some(if y <= 19 { BLOCK_GRASS } else { BLOCK_AIR })
}

fn state(id: EntityId, feet: DVec3, yaw: f32) -> EntityState {
    let species = primitive_shared::animals::Species::Horse;
    EntityState {
        id,
        kind: EntityKind::Animal {
            species,
            yaw,
            hurt: 0.0,
            attitude: primitive_shared::protocol::Attitude::Easy,
            growth: u8::MAX,
            tack: horse::TACK_RIDDEN | horse::TACK_SADDLE,
            glance: 0,
        },
        x: feet.x,
        y: feet.y + f64::from(species.height() * 0.5),
        z: feet.z,
    }
}

#[test]
fn a_galloping_prediction_is_not_pulled_back_toward_a_server_a_round_trip_behind() {
    let mut ride = Horseback::new(7, DVec3::new(0.5, 20.0, 0.5), 0.0, horse::GALLOP_SECONDS, Fettle::FRESH);
    let gallop = Horseback::reins_from_keys(1.0, 0.0, true, false, false);
    for _ in 0..180 {
        ride.predict(gallop, &flat, 1.0 / 60.0);
    }
    // The server, a round trip (a fifth of a second) behind along the line.
    let behind = ride.feet() - DVec3::new(f64::from(horse::GALLOP) * 0.2, 0.0, 0.0);
    ride.server_saw(&[state(7, behind, 0.0)]);
    let before = ride.feet().x;
    ride.predict(gallop, &flat, 1.0 / 60.0);
    assert!(ride.feet().x > before, "the gallop was pulled back toward the server");
    // ...and across the line, the same error is eased out.
    let aside = ride.feet() + DVec3::new(0.0, 0.0, 0.5);
    ride.server_saw(&[state(7, aside, 0.0)]);
    let z = ride.feet().z;
    ride.predict(gallop, &flat, 1.0 / 60.0);
    assert!(ride.feet().z > z + 0.02, "a sideways error was not eased");
}

#[test]
fn a_stopped_horse_comes_to_where_the_server_has_it() {
    let mut ride = Horseback::new(7, DVec3::new(0.5, 20.0, 0.5), 0.0, horse::GALLOP_SECONDS, Fettle::FRESH);
    ride.server_saw(&[state(7, DVec3::new(1.5, 20.0, 0.5), 0.3)]);
    for _ in 0..120 {
        ride.predict(Reins::SLACK, &flat, 1.0 / 60.0);
    }
    assert!((ride.feet().x - 1.5).abs() < 0.05, "a standing horse stayed at {}", ride.feet().x);
    // A horse the server has somewhere else entirely is put there.
    ride.server_saw(&[state(7, DVec3::new(30.5, 20.0, 0.5), 0.0)]);
    ride.predict(Reins::SLACK, &flat, 1.0 / 60.0);
    assert!((ride.feet().x - 30.5).abs() < 0.01);
}

#[test]
fn the_reins_go_up_on_change_and_while_asking_and_once_more_when_let_go() {
    let mut ride = Horseback::new(7, DVec3::new(0.5, 20.0, 0.5), 0.0, horse::GALLOP_SECONDS, Fettle::FRESH);
    let t0 = Instant::now();
    ride.predict(Reins::SLACK, &flat, 0.016);
    assert!(ride.rein_message(t0).is_none(), "slack reins were sent before anything was asked");
    ride.predict(Horseback::reins_from_keys(1.0, 0.0, false, false, false), &flat, 0.016);
    assert!(ride.rein_message(t0).is_some(), "the first ask was not sent");
    assert!(ride.rein_message(t0 + Duration::from_millis(100)).is_none(), "sent every frame");
    assert!(ride.rein_message(t0 + REIN_RESEND).is_some(), "not sent again while asking");
    ride.predict(Reins::SLACK, &flat, 0.016);
    assert!(ride.rein_message(t0 + REIN_RESEND).is_some(), "letting go was not sent");
    assert!(ride.rein_message(t0 + REIN_RESEND * 3).is_none(), "slack reins sent forever");
}

#[test]
fn forward_and_a_turn_key_together_are_the_whole_of_each_and_a_half_pushed_stick_is_half() {
    let half = std::f32::consts::FRAC_1_SQRT_2;
    assert_eq!(Horseback::axes(half, half, 1.0), (1.0, 1.0), "W and D are not a full gallop and a full turn");
    assert_eq!(Horseback::axes(1.0, 0.0, 0.5), (0.5, 0.0), "a half-pushed stick rides at full");
    assert_eq!(Horseback::axes(0.0, 0.0, 1.0), (0.0, 0.0));
    // Under a rider holding both, the gallop is the gallop.
    let mut ride = Horseback::new(7, DVec3::new(0.5, 20.0, 0.5), 0.0, horse::GALLOP_SECONDS, Fettle::FRESH);
    let (forward, turn) = Horseback::axes(half, half, 1.0);
    let reins = Horseback::reins_from_keys(forward, turn, true, false, false);
    let mut top: f32 = 0.0;
    for _ in 0..240 {
        ride.predict(reins, &flat, 1.0 / 60.0);
        top = top.max(ride.body.speed());
    }
    assert!(top > horse::GALLOP * 0.95, "steering at a gallop held the horse to {top:.1}");
}

#[test]
fn getting_down_asked_at_a_trot_stops_the_horse_and_then_puts_the_rider_down() {
    // The owner could not get off: the key worked only with the horse
    // already standing, and at a trot it was a walk and nothing more.
    let mut ride = Horseback::new(7, DVec3::new(0.5, 20.0, 0.5), 0.0, horse::GALLOP_SECONDS, Fettle::FRESH);
    let trot = Horseback::reins_from_keys(1.0, 0.0, false, false, false);
    for _ in 0..120 {
        ride.predict(trot, &flat, 1.0 / 60.0);
    }
    let t0 = Instant::now();
    ride.ask_down(t0);
    assert!(ride.down_message(t0).is_none(), "asked to get down off a trotting horse");
    // Still holding nothing: the reins are slack while the rider waits,
    // whatever the keys say, and the server is told so.
    let mut said = None;
    for frame in 0..180 {
        ride.predict(trot, &flat, 1.0 / 60.0);
        if let Some(message) = ride.down_message(t0 + Duration::from_millis(frame * 16)) {
            said = Some((frame, message));
            break;
        }
    }
    let (frame, message) = said.expect("the horse never stood for the rider to get down");
    assert!(matches!(message, ClientMessage::Dismount));
    assert!(ride.body.speed() < 0.05, "said with the horse still moving at {}", ride.body.speed());
    let at = t0 + Duration::from_millis(frame * 16);
    assert!(ride.down_message(at + Duration::from_millis(100)).is_none(), "said every frame");
    assert!(ride.down_message(at + DOWN_RESEND).is_some(), "not said again when nothing came of it");
    // Pushing on calls it off.
    ride.call_off_down();
    assert!(ride.down.is_none() && ride.down_message(at + DOWN_RESEND * 3).is_none());
}

#[test]
fn forward_is_a_trot_with_sprint_a_gallop_and_with_the_walk_key_a_walk() {
    assert_eq!(Horseback::reins_from_keys(1.0, 0.0, false, false, false).gait, Gait::Trot);
    assert_eq!(Horseback::reins_from_keys(1.0, 0.0, true, false, false).gait, Gait::Gallop);
    assert_eq!(Horseback::reins_from_keys(1.0, 0.0, true, true, false).gait, Gait::Walk);
}
