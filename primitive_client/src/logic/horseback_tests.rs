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
    ride.server_saw(1, 0.05, &[state(7, behind, 0.0)]);
    let before = ride.feet().x;
    ride.predict(gallop, &flat, 1.0 / 60.0);
    assert!(ride.feet().x > before, "the gallop was pulled back toward the server");
    // ...and across the line, the same error is eased out.
    let aside = ride.feet() + DVec3::new(0.0, 0.0, 0.5);
    ride.server_saw(2, 0.05, &[state(7, aside, 0.0)]);
    let z = ride.feet().z;
    ride.predict(gallop, &flat, 1.0 / 60.0);
    assert!(ride.feet().z > z + 0.02, "a sideways error was not eased");
}

#[test]
fn a_stopped_horse_comes_to_where_the_server_has_it() {
    let mut ride = Horseback::new(7, DVec3::new(0.5, 20.0, 0.5), 0.0, horse::GALLOP_SECONDS, Fettle::FRESH);
    ride.server_saw(1, 0.05, &[state(7, DVec3::new(1.5, 20.0, 0.5), 0.3)]);
    for _ in 0..120 {
        ride.predict(Reins::SLACK, &flat, 1.0 / 60.0);
    }
    assert!((ride.feet().x - 1.5).abs() < 0.05, "a standing horse stayed at {}", ride.feet().x);
    // A horse the server has somewhere else entirely is put there.
    ride.server_saw(2, 0.05, &[state(7, DVec3::new(30.5, 20.0, 0.5), 0.0)]);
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
    // Six seconds: a gallop is built a gait at a time (`horse::ACCEL_GALLOP`).
    for _ in 0..360 {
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

/// What a rider felt over a ride: how many frames the horse under them
/// jumped (moved further than its own speed carries it by a fifth of a
/// block), the biggest such jump, and how far the prediction got from the
/// server's horse.
#[derive(Debug, Default)]
struct Felt {
    jumps: usize,
    worst_jump: f64,
    worst_apart: f64,
}

/// The clocks and the wire a ride is had against (`ride_against`).
#[derive(Debug, Clone, Copy)]
struct Against {
    /// Server seconds that go by a wall second: under 1 a server whose
    /// ticks overran.
    pace: f64,
    /// Each way of the wire, in seconds.
    latency: f64,
    /// What a frame takes of the wall...
    frame: f64,
    /// ...but every `hitch_every` frames one took `hitch`.
    hitch_every: usize,
    hitch: f64,
}

impl Against {
    const EVEN: Against = Against { pace: 1.0, latency: 0.02, frame: 1.0 / 60.0, hitch_every: 0, hitch: 0.0 };
}

/// A ride against a server with the clocks and wire of `against`. Galloping,
/// and round a bend for the middle third of it. The server is the server's
/// own rule: `horse::step` a tick at a time on the reins it last heard, and
/// slack reins once they are `REINS_TIMEOUT` (a second) old.
fn ride_against(against: Against, seconds: f64) -> Felt {
    const TICK: f64 = 0.05;
    const REINS_TIMEOUT: f64 = 1.0;
    let Against { pace, latency, frame: ordinary, hitch_every, hitch } = against;
    let start = DVec3::new(0.5, 20.0, 0.5);
    let mut ride = Horseback::new(7, start, 0.0, horse::GALLOP_SECONDS, Fettle::FRESH);
    let mut server = horse::Mount::standing(start.x, start.y, start.z, 0.0, horse::GALLOP_SECONDS);
    let open = |_: i32, y: i32, _: i32| if y <= 19 { Some(BLOCK_GRASS) } else { Some(BLOCK_AIR) };
    // What is on the wire: (wall time sent, reins), and (wall time it
    // arrives, tick, feet, yaw).
    let mut reins_wire: std::collections::VecDeque<(f64, Reins)> = Default::default();
    let mut snaps_wire: std::collections::VecDeque<(f64, u64, DVec3, f32)> = Default::default();
    let mut server_reins = Reins::SLACK;
    let mut reins_age = 0.0f64;
    let mut ticks = 0u64;
    let mut wall = 0.0f64;
    let mut felt = Felt::default();
    let mut frame = 0usize;
    let t0 = Instant::now();
    while wall < seconds {
        frame += 1;
        let took = if hitch_every > 0 && frame.is_multiple_of(hitch_every) { hitch } else { ordinary };
        wall += took;
        // The walker's step, which `run` clamps to a tenth: the measure of
        // a throw below. The horse is handed the whole frame, as `run`
        // hands it (`Horseback::predict`).
        let dt = took.min(0.1) as f32;
        // The server: as many ticks as its pace has run by now.
        while (ticks as f64 + 1.0) * TICK <= wall * pace {
            ticks += 1;
            reins_age += TICK;
            while reins_wire.front().is_some_and(|(at, _)| *at + latency <= wall) {
                server_reins = reins_wire.pop_front().expect("just looked").1;
                reins_age = 0.0;
            }
            let reins = if reins_age > REINS_TIMEOUT { Reins::SLACK } else { server_reins };
            horse::step(&mut server, reins, Fettle::FRESH, &open, TICK as f32);
            snaps_wire.push_back((wall + latency, ticks, DVec3::new(server.x, server.y, server.z), server.yaw));
        }
        while snaps_wire.front().is_some_and(|(at, ..)| *at <= wall) {
            let (_, tick, feet, yaw) = snaps_wire.pop_front().expect("just looked");
            ride.server_saw(tick, TICK as f32, &[state(7, feet, yaw)]);
        }
        let bend = wall > seconds / 3.0 && wall < seconds * 2.0 / 3.0;
        let reins = Horseback::reins_from_keys(1.0, if bend { 0.6 } else { 0.0 }, true, false, false);
        let before = ride.feet();
        let speed = f64::from(ride.body.speed());
        ride.predict(reins, &open, took as f32);
        let moved = (ride.feet() - before).length();
        // What the frame's own stride is: the wall it took, which is what
        // the server's horse had -- or what the frame clock passed on, a
        // little ahead of it, whichever is the longer.
        let carried = speed.max(f64::from(ride.body.speed())) * (f64::from(dt) * 2.5).max(took);
        if moved > carried + 0.2 {
            felt.jumps += 1;
            felt.worst_jump = felt.worst_jump.max(moved - carried);
        }
        if let Some(ClientMessage::Rein { forward, turn, gait, jump, .. }) = ride.rein_message(t0 + Duration::from_secs_f64(wall)) {
            reins_wire.push_back((wall, Reins { forward, turn, gait: Gait::from_wire(gait), jump }));
        }
        felt.worst_apart = felt.worst_apart.max((ride.feet() - DVec3::new(server.x, server.y, server.z)).length());
    }
    felt
}

/// "Когда на лошади еду меня телепортирует." Twenty seconds of gallop, a
/// third of it round a bend, against each of the three things that made the
/// server's horse go a different distance from the rider's: a server whose
/// ticks overran, a client whose frames hitched, and a slow wire. Before,
/// 26, 26 and 14 frames of them threw the rider four to seven blocks (see
/// the module note); never once now, and never further from the server's
/// horse than the lag explains.
#[test]
fn a_ride_against_a_slow_server_a_hitching_client_or_a_slow_wire_never_jumps() {
    // As far ahead as a gallop is let lead the server's horse, and a stride.
    let lead = f64::from(horse::GALLOP * LEAD_SECONDS + LEAD_SLACK) + 0.6;
    let even = Against::EVEN;
    for (name, against, apart) in [
        ("even", even, 1.0),
        ("server at 0.8", Against { pace: 0.8, ..even }, lead),
        ("server at 0.6", Against { pace: 0.6, ..even }, lead),
        ("client hitches 0.4 s every 2 s", Against { hitch_every: 120, hitch: 0.4, ..even }, lead),
        ("a 150 ms wire", Against { latency: 0.15, ..even }, lead),
    ] {
        let felt = ride_against(against, 20.0);
        eprintln!("[ride against] {name}: {felt:?}");
        assert_eq!(felt.jumps, 0, "{name}: the rider was thrown {} times, up to {:.2} blocks", felt.jumps, felt.worst_jump);
        assert!(felt.worst_apart < apart, "{name}: the prediction got {:.2} from the server's horse", felt.worst_apart);
    }
}

#[test]
fn the_prediction_runs_at_the_pace_the_server_s_ticks_are_heard_at() {
    // Four ticks of a twentieth heard four times a second of the client's
    // own clock: a server at four fifths of the wall.
    let mut ride = Horseback::new(7, DVec3::new(0.5, 20.0, 0.5), 0.0, horse::GALLOP_SECONDS, Fettle::FRESH);
    let mut tick = 0;
    for frame in 0..600 {
        ride.predict(Reins::SLACK, &flat, 1.0 / 60.0);
        if frame % 15 == 0 {
            tick += 4;
            ride.server_saw(tick, 0.05, &[]);
        }
    }
    assert!((ride.pace() - 0.8).abs() < 0.03, "a server at 0.8 was ridden at {}", ride.pace());
    // ...and a client whose clock lost time to a clamp is caught up by it.
    let mut ride = Horseback::new(7, DVec3::new(0.5, 20.0, 0.5), 0.0, horse::GALLOP_SECONDS, Fettle::FRESH);
    for tick in 1..=200 {
        // Three frames a tick, but only two of them reach the clock.
        ride.predict(Reins::SLACK, &flat, 1.0 / 60.0);
        ride.predict(Reins::SLACK, &flat, 1.0 / 60.0);
        ride.server_saw(tick, 0.05, &[]);
    }
    assert!(ride.pace() > 1.3, "a clock a third short was ridden at {}", ride.pace());
}

/// A quarter-block lip across the way at x = 3, on the ground at y = 20.
fn lip(x: i32, y: i32, _z: i32) -> Option<BlockId> {
    let top = if x >= 3 { primitive_shared::dig::lowered(BLOCK_GRASS, 1) } else { BLOCK_AIR };
    Some(if y <= 19 {
        BLOCK_GRASS
    } else if y == 20 {
        top
    } else {
        BLOCK_AIR
    })
}

/// A dry-stone course one block high across the way at x = 2, on the ground
/// at y = 20 -- the paddock's wall beside its gate, which a horse walks up.
fn wall(x: i32, y: i32, _z: i32) -> Option<BlockId> {
    Some(if y <= 19 || (y == 20 && x == 2) { BLOCK_GRASS } else { BLOCK_AIR })
}

/// Whether a horse at `feet` has something under it, as the anti-cheat asks
/// of a rider who says so (`ground_under`, at the horse's corners).
fn standing(feet: DVec3, block: &impl Fn(i32, i32, i32) -> Option<BlockId>) -> bool {
    !horse::fits(feet.x, feet.y - 0.02, feet.z, block)
}

/// **"claimed ground contact while ascending over air"**: the server's horse
/// had walked up the paddock's wall beside the gate and this one, a hand to
/// the side, had not. The error up was eased in at once, as an error up
/// always was -- and lifted a horse that was standing on the turf a tenth of
/// a block into the air beside the wall, still saying it stood. The rider's
/// next transform rose, claimed ground, and had none under its hooves; the
/// server took the rider off. The prediction now comes up a step only by
/// stepping onto it, and never says it stands where it does not.
#[test]
fn a_horse_eased_toward_one_up_a_step_never_stands_on_air() {
    let mut ride = Horseback::new(7, DVec3::new(1.1, 20.0, 0.5), 0.0, horse::GALLOP_SECONDS, Fettle::FRESH);
    ride.predict(Reins::SLACK, &wall, 1.0 / 60.0);
    assert!(ride.body.on_ground && standing(ride.feet(), &wall));
    // The server's, up on the wall a little ahead.
    ride.server_saw(1, 0.05, &[state(7, DVec3::new(2.3, 21.0, 0.5), 0.0)]);
    let mut climbed = false;
    for frame in 0..120 {
        let before = ride.feet().y;
        ride.predict(Reins::SLACK, &wall, 1.0 / 60.0);
        let feet = ride.feet();
        assert!(
            !ride.body.on_ground || standing(feet, &wall),
            "frame {frame}: the horse says it stands at {feet:?}, over air"
        );
        assert!(
            !(feet.y > before + 0.05 && ride.body.on_ground && !standing(feet, &wall)),
            "frame {frame}: rose over air saying it stood"
        );
        climbed |= feet.y > 20.9;
    }
    // ...and it does come up: a horse the server has standing on the wall
    // is not left at its foot.
    assert!(climbed, "never came up the wall to the server's horse: at {:?}", ride.feet());
    let feet = ride.feet();
    assert!(
        (feet - DVec3::new(2.3, 21.0, 0.5)).length() < 0.05,
        "a standing horse stopped at {feet:?}, not where the server has it"
    );
}

/// ...and the other way: the prediction up on the wall and the server's
/// horse at its foot. Eased down into the wall, the whole step was refused
/// -- across and along with it -- and a horse that had stopped there stayed
/// a block from the server's for good: "the client's horse stopped 1.06
/// blocks from the server's".
#[test]
fn a_horse_on_a_step_the_server_s_horse_is_not_on_comes_down_to_it() {
    let mut ride = Horseback::new(7, DVec3::new(2.5, 21.0, 0.5), 0.0, horse::GALLOP_SECONDS, Fettle::FRESH);
    ride.predict(Reins::SLACK, &wall, 1.0 / 60.0);
    assert!(ride.body.on_ground && standing(ride.feet(), &wall));
    ride.server_saw(1, 0.05, &[state(7, DVec3::new(1.2, 20.0, 0.5), 0.0)]);
    for frame in 0..120 {
        ride.predict(Reins::SLACK, &wall, 1.0 / 60.0);
        let feet = ride.feet();
        assert!(!ride.body.on_ground || standing(feet, &wall), "frame {frame}: stands on air at {feet:?}");
    }
    let feet = ride.feet();
    assert!(
        (feet - DVec3::new(1.2, 20.0, 0.5)).length() < 0.05,
        "a standing horse stopped at {feet:?}, not where the server has it"
    );
}

/// A bank two blocks high across the way at x = 6: too high to climb.
fn bank(x: i32, y: i32, _z: i32) -> Option<BlockId> {
    Some(if y <= 19 || (y <= 21 && x == 6) { BLOCK_GRASS } else { BLOCK_AIR })
}

/// **"Лошадь иногда отталкивает назад."** Trotted up to a bank it cannot
/// climb, a horse stops dead -- and a stopped horse had the whole of its
/// lag eased in, toward the server's horse a round trip behind and still
/// trotting up: back from the bank against the rider's held key. Pushed on,
/// it stays at the bank; let go, it comes to where the server has it.
#[test]
fn a_horse_stopped_at_a_bank_under_a_held_key_is_not_pulled_back_to_a_server_still_coming() {
    let mut ride = Horseback::new(7, DVec3::new(0.5, 20.0, 0.5), 0.0, horse::GALLOP_SECONDS, Fettle::FRESH);
    let trot = Horseback::reins_from_keys(1.0, 0.0, false, false, false);
    // To the frame it meets the bank at a trot and stops dead.
    let mut frames = 0;
    while ride.body.speed() > 1.0 || frames < 30 {
        ride.predict(trot, &bank, 1.0 / 60.0);
        frames += 1;
        assert!(frames < 600, "never reached the bank: {:?}", ride.feet());
    }
    let at_the_bank = ride.feet();
    assert!(at_the_bank.x > 5.4, "stopped short of the bank at {at_the_bank:?}");
    // The server's, a round trip of a trot behind, still on its way.
    let behind = at_the_bank - DVec3::new(f64::from(horse::TROT) * 0.2, 0.0, 0.0);
    ride.server_saw(1, 0.05, &[state(7, behind, 0.0)]);
    for frame in 0..20 {
        let before = ride.feet().x;
        ride.predict(trot, &bank, 1.0 / 60.0);
        assert!(ride.feet().x >= before - 1e-9, "frame {frame}: pushed on, the horse went back {:.4}", before - ride.feet().x);
    }
    // Let go, it is the horse the server has, to the hair.
    for _ in 0..120 {
        ride.predict(Reins::SLACK, &bank, 1.0 / 60.0);
    }
    assert!((ride.feet().x - behind.x).abs() < 0.05, "a standing horse stayed at {:?}, the server's at {behind:?}", ride.feet());
}

#[test]
fn a_horse_up_a_lip_is_drawn_easing_up_while_its_feet_are_on_it() {
    let mut ride = Horseback::new(7, DVec3::new(0.5, 20.0, 0.5), 0.0, horse::GALLOP_SECONDS, Fettle::FRESH);
    let trot = Horseback::reins_from_keys(1.0, 0.0, false, false, false);
    let mut climbed = None;
    let mut drawn_last = ride.drawn_feet().y;
    for frame in 0..120 {
        let before = ride.feet().y;
        ride.predict(trot, &lip, 1.0 / 60.0);
        let drawn = ride.drawn_feet().y;
        if climbed.is_none() && ride.feet().y > before + 0.2 {
            climbed = Some(frame);
            assert!(ride.view_lag() > 0.15, "the climb was shown whole in one frame");
        }
        assert!(drawn - drawn_last < 0.06, "frame {frame}: what is drawn rose {:.3} in a frame", drawn - drawn_last);
        drawn_last = drawn;
    }
    assert!(climbed.is_some(), "the horse never went up the lip");
    assert!(ride.view_lag().abs() < 1e-3, "the climb is still {} behind a second on", ride.view_lag());
}

/// **"Лошадь дёргается под игроком при поворотах и просто езде, но при
/// поворотах сильнее."** The horse under the eye is drawn in the moving
/// geometry, which is rebuilt on a clock (`DYNAMIC_REBUILD_HZ`) unless the
/// eye is carried by it (`view_is_carried`); the eye and the rider's own
/// figure move every frame. Ridden at a gallop straight and round a bend, at
/// the frame rates a desktop runs at, the horse's head is measured where the
/// rebuilt mesh draws it against where the horse is that frame, as the eye
/// sees it: an angle off the eye, in pixels of a screen 1080 high at a
/// seventy-degree lens.
///
/// Before, on the clock alone, the head slipped back and forth by a frame's
/// travel every other frame -- and in a bend by the frame's turn as well.
#[test]
fn a_ridden_horse_drawn_on_the_frame_clock_never_slips_under_the_eye() {
    use std::time::{Duration, Instant};
    let pixels = |angle: f32| angle / 70f32.to_radians() * 1080.0;
    // The head, in the horse's own frame: ahead of its middle and over its
    // feet, as `animal_model` draws it.
    let head = |body: &Mount| {
        let (fx, fz) = body.forward();
        DVec3::new(body.x + f64::from(fx) * 1.5, body.y + 1.6, body.z + f64::from(fz) * 1.5)
    };
    let eye = |body: &Mount| DVec3::new(body.x, body.y + f64::from(horse::RIDER_LIFT) + 1.3, body.z);
    let mut report = Vec::new();
    for (name, turn) in [("straight", 0.0), ("bend", 1.0)] {
        for hz in [144.0f32, 240.0] {
            for on_horse in [false, true] {
                let mut ride = Horseback::new(7, DVec3::new(0.5, 20.0, 0.5), 0.0, horse::GALLOP_SECONDS, Fettle::FRESH);
                ride.body.vx = horse::GALLOP;
                let reins = Horseback::reins_from_keys(1.0, turn, true, false, false);
                let start = Instant::now();
                let mut built: Option<(Instant, Mount)> = None;
                let (mut worst, mut worst_cm) = (0.0f32, 0.0f32);
                for frame in 0..(hz as usize * 2) {
                    let now = start + Duration::from_secs_f32(frame as f32 / hz);
                    ride.predict(reins, &flat, 1.0 / hz);
                    let body = ride.body;
                    let carried = crate::view_is_carried(false, on_horse);
                    if crate::dynamic_rebuild_due(false, carried, built.map(|(at, _)| at), now) {
                        built = Some((now, body));
                    }
                    let (_, drawn) = built.expect("built on the first frame");
                    if frame < hz as usize {
                        continue;
                    }
                    let at = eye(&body);
                    let (truth, mesh) = ((head(&body) - at).normalize(), (head(&drawn) - at).normalize());
                    worst = worst.max(pixels(truth.angle_between(mesh) as f32));
                    worst_cm = worst_cm.max(((head(&drawn) - head(&body)).length() * 100.0) as f32);
                }
                report.push(format!(
                    "{name} at {hz} Hz, {}: the head drawn up to {worst:.1} px ({worst_cm:.1} cm) off the horse under the eye",
                    if on_horse { "rebuilt every frame" } else { "on the clock, as before" }
                ));
                if on_horse {
                    assert!(worst < 0.05, "{name} at {hz} Hz: the ridden horse slipped {worst:.2} px under the eye");
                } else {
                    // What the test measures is there to be measured.
                    assert!(worst > 1.0, "{name} at {hz} Hz: the clock alone slipped only {worst:.2} px");
                }
            }
        }
    }
    println!("{}", report.join("\n"));
}

/// **A run of long frames, not one hitch**: what threw the rider four to
/// six blocks at a time whenever frames ran past the clamp for a while --
/// the nightly scenarios on a busy machine, a phone in a bad patch. Before,
/// the horse was stepped by the clamped tenth and the pace gave back a half
/// again of it at most, so the server's horse drew away down the line to
/// `SNAP_BEYOND`: in twenty seconds, 60 throws of up to 5.7 blocks on frames
/// of 0.3 s, 40 of up to 6.3 on frames of 0.45 s, and 43 of up to 5.4 where
/// every third frame of a phone's twenty a second took 0.35 s. Carried by
/// the frame's own length, never once -- the 0.45 s frames only once the
/// pace stopped reading a frame's batch of ticks as speed (`server_saw`) --
/// and never further from the server's horse than a frame's gallop and the
/// lead. The stall of half a second is the edge of `LONGEST_FRAME`, held to
/// the same.
#[test]
fn a_run_of_long_frames_or_a_long_stall_never_throws_the_rider() {
    let even = Against::EVEN;
    let ridden = [
        ("frames of 0.2 s", Against { frame: 0.2, ..even }),
        ("frames of 0.3 s", Against { frame: 0.3, ..even }),
        ("frames of 0.45 s", Against { frame: 0.45, ..even }),
        ("frames of 0.05 s and every third 0.35 s", Against { frame: 0.05, hitch_every: 3, hitch: 0.35, ..even }),
        ("a 0.5 s stall every 3 s", Against { hitch_every: 180, hitch: 0.5, ..even }),
    ]
    .map(|(name, against)| {
        let felt = ride_against(against, 20.0);
        eprintln!("[long frames] {name}: {felt:?}");
        (name, against, felt)
    });
    for (name, against, felt) in ridden {
        let lead = f64::from(horse::GALLOP) * (against.frame.max(against.hitch) + f64::from(LEAD_SECONDS)) + f64::from(LEAD_SLACK) + 0.6;
        assert_eq!(felt.jumps, 0, "{name}: the rider was thrown {} times, up to {:.2} blocks", felt.jumps, felt.worst_jump);
        assert!(felt.worst_apart < lead, "{name}: the prediction got {:.2} from the server's horse", felt.worst_apart);
    }
}
