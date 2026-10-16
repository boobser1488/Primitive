//! The throw, played: the drop key held for as long as the throw should
//! carry, and let go -- by the frame's own arms (`frame::arms`,
//! `logic::arms`), against the real server and its anticheat, with a
//! second player standing off to the side watching the stones go.
//!
//! What a player has to find true, each one a test: a tap of the key puts a
//! stone at their feet exactly as it always did, and a longer hold throws it
//! further; and the server, which never saw the key, throws it no harder
//! than a whole throw whatever the client claims.

use super::*;
use primitive_shared::types as t;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected {}: {:?}", s.name, s.corrections);
}

/// Across the ground, from `a` to `b`.
fn across(a: DVec3, b: (f64, f64, f64)) -> f64 {
    ((b.0 - a.x).powi(2) + (b.2 - a.z).powi(2)).sqrt()
}

/// What is lying on the server's ground now that was not in `before`.
fn new_on_the_ground(s: &Scenario, block: t::BlockId, before: &[(f64, f64, f64)]) -> Vec<(f64, f64, f64)> {
    s.server()
        .items_of(block)
        .into_iter()
        .filter(|p| before.iter().all(|q| (p.0 - q.0).abs() + (p.1 - q.1).abs() + (p.2 - q.2).abs() > 0.05))
        .collect()
}

/// Nothing thrown is in the server's air.
fn nothing_flying(s: &Scenario) -> bool {
    s.server().arrows().iter().all(|(_, _, stuck)| *stuck)
}

/// What one throw did: where it came to rest, how far that is across the
/// ground from the thrower's feet, and whether anything was ever in the air
/// for it (a drop is never in the air as a throw).
struct Landed {
    at: (f64, f64, f64),
    far: f64,
    flew: bool,
}

/// The drop key held for `seconds` (one frame, for nothing) and let go, the
/// watcher stepped beside it; then waited out until what left the hand is
/// lying still on the server's ground. The watcher's frames of the flight
/// go under `PRIMITIVE_SCENARIO_SHOTS` as `throw_hold/<name>_NN`.
fn hold_and_let_go(s: &mut Scenario, watcher: &mut Scenario, block: t::BlockId, seconds: f32, name: &str) -> Landed {
    let before = s.server().items_of(block);
    let feet = s.feet();
    s.hold(Action::Drop);
    if seconds > 0.0 {
        s.until_both(watcher, seconds, |_, _| false);
    } else {
        s.until_both(watcher, FRAME, |_, _| false);
    }
    s.release(Action::Drop);
    let mut flew = false;
    let mut shots = 0;
    for frame in 0..(4.0 / FRAME) as usize {
        s.until_both(watcher, FRAME, |_, _| false);
        flew |= !nothing_flying(s);
        if frame % 3 == 0 && frame < 90 {
            shots += 1;
            watcher.shot(&format!("throw_hold/{name}_{shots:02}"));
        }
        if frame > 30 && nothing_flying(s) && !new_on_the_ground(s, block, &before).is_empty() {
            break;
        }
    }
    // A thing let fall is an item in the air of its own until it lands: give
    // it the time a drop takes to come to rest.
    s.until_both(watcher, 1.0, |_, _| false);
    let lying = new_on_the_ground(s, block, &before);
    assert_eq!(lying.len(), 1, "a hold of {seconds} s left {} new {} on the ground", lying.len(), t::block_name(block));
    Landed { at: lying[0], far: across(feet, lying[0]), flew }
}

/// **"Чем дольше держишь Q, тем дальше бросок."** A pebble let go after no
/// hold, half a second and a second lies further each time; no hold is the
/// old drop key -- nothing in the air, and at the distance a `DropSlot` puts
/// a pebble -- and the gauge at the crosshair fills while the key is down.
#[test]
fn a_longer_hold_of_the_drop_key_throws_further_and_a_tap_is_still_the_drop() {
    let mut thrower = Scenario::new();
    let mut watcher = thrower.join("watcher");
    let (x0, z) = FIELD;
    thrower.stand_at(feet_on(x0, z));
    watcher.stand_at(feet_on(x0 - 6, z + 9));
    thrower.give(t::BLOCK_PEBBLE, 8);
    thrower.select(t::BLOCK_PEBBLE);
    thrower.until_both(&mut watcher, 0.5, |_, _| false);

    // Each throw a different way, so no two pebbles come down where they
    // could be taken for one: east, south, west, north. The watcher stands
    // off to the side of each, nine blocks out, looking across the middle
    // of it, so the thrower and where the stone lands are both in frame.
    let aim = |s: &mut Scenario, w: &mut Scenario, yaw: f32| {
        s.face(yaw);
        s.camera.pitch = 0.0;
        let (along, side) = (DVec3::new(f64::from(yaw.cos()), 0.0, f64::from(yaw.sin())), DVec3::new(-f64::from(yaw.sin()), 0.0, f64::from(yaw.cos())));
        let middle = s.feet() + along * 4.5;
        let stand = middle + side * 9.0;
        w.stand_at(feet_on(stand.x.floor() as i32, stand.z.floor() as i32));
        w.look_at(middle + DVec3::new(0.0, 0.8, 0.0));
        s.until_both(w, 0.8, |_, _| false);
    };

    aim(&mut thrower, &mut watcher, 0.0);
    let tap = hold_and_let_go(&mut thrower, &mut watcher, t::BLOCK_PEBBLE, 0.0, "tap");

    aim(&mut thrower, &mut watcher, std::f32::consts::FRAC_PI_2);
    // The gauge, half way: drawn once the hold is a throw at all.
    thrower.hold(Action::Drop);
    thrower.until_both(&mut watcher, 0.05, |_, _| false);
    assert_eq!(thrower.arms.throw_charge(), None, "a tap's worth of hold already showed the gauge");
    thrower.until_both(&mut watcher, 0.45, |_, _| false);
    let half_gauge = thrower.arms.throw_charge().expect("half a second of the key drew no gauge");
    thrower.release(Action::Drop);
    assert!((half_gauge - 0.5).abs() < 0.08, "the gauge read {half_gauge} at half a second");
    thrower.until_both(&mut watcher, 3.0, |s, _| nothing_flying(s) && s.inventory.count(t::BLOCK_PEBBLE) == 6);
    // ...and the hold measured on its own, now the gauge is read.
    aim(&mut thrower, &mut watcher, std::f32::consts::PI);
    let half = hold_and_let_go(&mut thrower, &mut watcher, t::BLOCK_PEBBLE, 0.5, "half");

    aim(&mut thrower, &mut watcher, -std::f32::consts::FRAC_PI_2);
    let whole = hold_and_let_go(&mut thrower, &mut watcher, t::BLOCK_PEBBLE, 1.0, "whole");

    // The old drop key, sent as it always was, the fifth way: where a pebble
    // let fall from the same eye comes down.
    aim(&mut thrower, &mut watcher, std::f32::consts::FRAC_PI_4);
    let before = thrower.server().items_of(t::BLOCK_PEBBLE);
    let feet = thrower.feet();
    let slot = thrower.input.hotbar_slot as u8;
    thrower.send(ClientMessage::DropSlot { slot, whole_stack: false });
    thrower.until_both(&mut watcher, 2.0, |_, _| false);
    let old = new_on_the_ground(&thrower, t::BLOCK_PEBBLE, &before);
    assert_eq!(old.len(), 1, "the old drop key left {old:?}");
    let old_far = across(feet, old[0]);

    println!(
        "a tap: {:.2} blocks (flew {}), the old drop key {:.2}; half a second {:.2}, a second {:.2}",
        tap.far, tap.flew, old_far, half.far, whole.far
    );
    assert!(!tap.flew, "a tap of the drop key threw the pebble: something was in the server's air");
    assert!((tap.far - old_far).abs() < 0.4, "a tap put the pebble {:.2} off, the old key {old_far:.2}", tap.far);
    assert!(tap.at.1 > f64::from(GROUND) && tap.at.1 < f64::from(GROUND) + 1.5, "the tap's pebble lies at {:?}", tap.at);
    assert!(half.flew && whole.flew, "a held key let the pebble fall rather than throw it");
    assert!(half.far > tap.far + 1.5, "half a second carried {:.2}, a tap {:.2}", half.far, tap.far);
    assert!(whole.far > half.far + 1.5, "a second carried {:.2}, half a second {:.2}", whole.far, half.far);
    assert_eq!(thrower.inventory.count(t::BLOCK_PEBBLE), 3, "five pebbles let go and the pack does not say so");
    no_corrections(&thrower);
    no_corrections(&watcher);
}
