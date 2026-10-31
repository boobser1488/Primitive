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
/// ground from the thrower's feet, whether anything was ever in the air for
/// it (a drop is never in the air as a throw), and how fast it was going
/// across the ground the first frame the server had it in the air -- the
/// speed out of the hand, less only a tick of drag, and none of gravity.
struct Landed {
    at: (f64, f64, f64),
    far: f64,
    flew: bool,
    across_speed: f32,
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
    let mut across_speed = None;
    let mut shots = 0;
    for frame in 0..(4.0 / FRAME) as usize {
        s.until_both(watcher, FRAME, |_, _| false);
        flew |= !nothing_flying(s);
        if let Some((_, v, _)) = s.server().arrows().into_iter().find(|(_, _, stuck)| !stuck) {
            across_speed.get_or_insert((v[0] * v[0] + v[2] * v[2]).sqrt());
        }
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
    Landed { at: lying[0], far: across(feet, lying[0]), flew, across_speed: across_speed.unwrap_or(0.0) }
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
    // The gauge, half way: up from the first frame of the hold, a tap's
    // worth of it still short of the mark where a drop becomes a throw.
    thrower.hold(Action::Drop);
    thrower.until_both(&mut watcher, 0.05, |_, _| false);
    let tap_gauge = thrower.arms.throw_charge().expect("a tap's worth of hold showed no gauge");
    assert!(tap_gauge < primitive_shared::throwing::DROPS_BELOW, "a tap's worth of hold read {tap_gauge}, past the drop's mark");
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

/// **"Разброс до 3° на полном броске."** Twenty whole throws from one spot
/// along one look: on the server, every one leaves the hand within
/// `throwing::SCATTER_DEGREES` of the look across the ground, and they do
/// not all go one way -- the stones come down along a fan, not on one spot.
/// The angle is the server's dice: this client sent the same aim twenty
/// times. The watcher's frames of the first three are `throw_fan/NN_MM`.
#[test]
fn twenty_whole_throws_stray_no_more_than_three_degrees_and_not_all_to_one_spot() {
    let mut thrower = Scenario::new();
    let mut watcher = thrower.join("watcher");
    let (x0, z) = FIELD;
    thrower.stand_at(feet_on(x0, z));
    // Behind the thrower's shoulder, looking down the throw.
    watcher.stand_at(feet_on(x0 - 4, z + 2));
    thrower.give(t::BLOCK_PEBBLE, 20);
    thrower.select(t::BLOCK_PEBBLE);
    thrower.face(0.0);
    thrower.camera.pitch = 0.15;
    watcher.look_at(DVec3::new(f64::from(x0) + 8.0, f64::from(GROUND) + 2.0, f64::from(z) + 0.5));
    thrower.until_both(&mut watcher, 0.5, |_, _| false);
    let look = thrower.camera.yaw;

    let mut strays = Vec::new();
    let mut landed = Vec::new();
    for throw in 0..20 {
        thrower.hold(Action::Drop);
        thrower.until_both(&mut watcher, primitive_shared::throwing::FULL_CHARGE_SECONDS + 0.05, |_, _| false);
        thrower.release(Action::Drop);
        // The server's copy, the first frame it is in the air: which way it
        // left across the ground. Gravity has had at most a tick at it, and
        // gravity does not turn a throw sideways.
        let mut heading = None;
        let mut last = None;
        for frame in 0..(3.0 / FRAME) as usize {
            thrower.until_both(&mut watcher, FRAME, |_, _| false);
            let flying: Vec<_> = thrower.server().arrows().into_iter().filter(|(_, _, stuck)| !stuck).collect();
            if let Some((at, velocity, _)) = flying.first() {
                heading.get_or_insert(velocity[2].atan2(velocity[0]));
                last = Some(*at);
            } else if heading.is_some() {
                break;
            }
            if throw < 3 && frame % 3 == 0 && frame < 60 {
                watcher.shot(&format!("throw_fan/{:02}_{:02}", throw + 1, frame / 3));
            }
        }
        let heading = heading.unwrap_or_else(|| panic!("throw {throw} never left the hand"));
        let off = (heading - look).to_degrees();
        strays.push(off);
        landed.push(last.expect("a throw in the air was never where it was"));
        // The rest between throws, and a little.
        thrower.until_both(&mut watcher, 0.3, |_, _| false);
    }
    let widest = strays.iter().map(|o| o.abs()).fold(0.0f32, f32::max);
    let (low, high) = strays.iter().fold((f32::MAX, f32::MIN), |(l, h), &o| (l.min(o), h.max(o)));
    let sideways: Vec<f64> = landed.iter().map(|at| at.2 - (f64::from(z) + 0.5)).collect();
    let (near, far) = sideways.iter().fold((f64::MAX, f64::MIN), |(l, h), &o| (l.min(o), h.max(o)));
    println!("strays across the ground, degrees: {strays:.2?}");
    println!("where they came down, across the throw: {near:.2}..{far:.2} blocks");
    // A whole throw is three degrees at most, and a breath of slack for the
    // wind's one tick at it before it was seen.
    assert!(widest <= primitive_shared::throwing::SCATTER_DEGREES + 0.3, "a whole throw strayed {widest} degrees across the ground");
    assert!(high - low > 0.5, "twenty whole throws all left along one line: {low}..{high} degrees");
    assert!(far - near > 0.2, "twenty whole throws came down on one line: {near:.2}..{far:.2} across");
    assert_eq!(thrower.inventory.count(t::BLOCK_PEBBLE), 0, "twenty throws and pebbles left in the pack");
    no_corrections(&thrower);
    no_corrections(&watcher);
}

// ---------------------------------------------------------------- breath

/// The primary button held for two frames at `at`: a blow, as a mouse
/// clicks it.
fn strike_at(s: &mut Scenario, other: &mut Scenario, at: DVec3) {
    s.look_at(at);
    s.input.mouse_grabbed = true;
    s.input.breaking = true;
    s.until_both(other, 2.0 * FRAME, |_, _| false);
    s.input.breaking = false;
}

/// An empty square of the bar chosen: a bare fist.
fn empty_handed(s: &mut Scenario) {
    let slot = (0..crate::logic::inventory::HOTBAR_SLOTS)
        .find(|&slot| s.inventory.block_in(slot).is_none())
        .expect("no empty square on the bar");
    s.input.hotbar_slot = slot;
    s.send(ClientMessage::SelectSlot { slot: slot as u8 });
    s.frames(3);
}

/// What the server holds is left in `s`'s tank, and what `s`'s own bar
/// shows, both in the tank's units.
fn breath(s: &Scenario) -> (f32, f32) {
    (s.server().breath_named(&s.name).expect("the player is not on the server"), s.stamina.current())
}

/// **"Бросок и удар тратят выносливость по весу предмета."** A whole throw
/// of a pebble and a punch at a friend each take their `breath::effort` out
/// of the tank the server keeps -- and the bar on the player's own screen
/// drops by what the server said, not by a guess of its own. A tap at the
/// feet takes nothing. The anticheat corrects nobody for any of it.
#[test]
fn a_throw_and_a_blow_take_their_breath_on_the_server_and_the_bar_shows_it() {
    use primitive_shared::breath::{effort, MAX_STAMINA};
    let mut thrower = Scenario::new();
    let mut friend = thrower.join("friend");
    let (x0, z) = FIELD;
    thrower.stand_at(feet_on(x0, z));
    friend.stand_at(feet_on(x0 + 2, z));
    friend.face(std::f32::consts::PI);
    thrower.give(t::BLOCK_PEBBLE, 3);
    thrower.select(t::BLOCK_PEBBLE);
    thrower.face(-std::f32::consts::FRAC_PI_2);
    thrower.camera.pitch = 0.0;
    thrower.until_both(&mut friend, 1.0, |_, _| false);
    let (server_full, bar_full) = breath(&thrower);
    assert!(server_full > MAX_STAMINA - 0.01 && bar_full > MAX_STAMINA - 0.01, "the tank was not full to begin: {server_full} {bar_full}");

    // A tap at the feet: no breath, here or there.
    thrower.hold(Action::Drop);
    thrower.until_both(&mut friend, FRAME, |_, _| false);
    thrower.release(Action::Drop);
    thrower.until_both(&mut friend, 0.5, |_, _| false);
    let (server_tap, bar_tap) = breath(&thrower);
    assert!(server_tap > MAX_STAMINA - 0.01 && bar_tap > MAX_STAMINA - 0.01, "a tap at the feet cost breath: {server_tap} {bar_tap}");

    // A whole throw, away from the friend.
    thrower.hold(Action::Drop);
    thrower.until_both(&mut friend, primitive_shared::throwing::FULL_CHARGE_SECONDS + 0.05, |_, _| false);
    thrower.release(Action::Drop);
    let billed = thrower.until_both(&mut friend, 1.0, |s, _| s.stamina.current() < MAX_STAMINA - 0.1);
    let (server_thrown, bar_thrown) = breath(&thrower);
    let cost = effort(Some(t::BLOCK_PEBBLE));
    println!("a whole throw of a pebble: server {server_thrown:.2}, bar {bar_thrown:.2}, of {MAX_STAMINA}; it costs {cost:.2}");
    assert!(billed, "the bar never showed the throw's breath");
    // Breath comes back while the throw is in the air: what is left is the
    // throw's cost below full, less a second of a resting body's at most.
    assert!(server_thrown < MAX_STAMINA - cost * 0.3, "the server's tank barely moved for a whole throw: {server_thrown}");
    assert!((server_thrown - bar_thrown).abs() < 0.6, "the server holds {server_thrown} and the bar shows {bar_thrown}");

    // A punch at the friend's chest, once the tank has filled again.
    empty_handed(&mut thrower);
    let filled = thrower.until_both(&mut friend, 6.0, |s, _| s.stamina.current() >= MAX_STAMINA - 1e-3);
    assert!(filled, "the tank never filled again");
    thrower.until_both(&mut friend, 0.6, |_, _| false);
    let chest = friend.feet() + DVec3::new(0.0, 1.1, 0.0);
    let before = thrower.server().health_named("friend").unwrap();
    strike_at(&mut thrower, &mut friend, chest);
    let landed = thrower.until_both(&mut friend, 1.0, |s, _| s.server().health_named("friend").unwrap() < before);
    assert!(landed, "a punch at a friend's chest a step away landed nowhere");
    thrower.until_both(&mut friend, 0.1, |_, _| false);
    let (server_struck, bar_struck) = breath(&thrower);
    let punch = effort(None);
    println!("a punch: server {server_struck:.2}, bar {bar_struck:.2}; it costs {punch:.2}");
    assert!(server_struck < MAX_STAMINA - punch * 0.5, "the server's tank did not move for a punch: {server_struck}");
    assert!(bar_struck < MAX_STAMINA - punch * 0.5, "the bar did not show the punch: {bar_struck}");
    assert!((server_struck - bar_struck).abs() < 0.3, "the server holds {server_struck} and the bar shows {bar_struck}");
    no_corrections(&thrower);
    no_corrections(&friend);
}

/// **"При нулевой выносливости бросок и удар вдвое слабее."** The same
/// whole throw from the same eye, with a full tank and then with none: the
/// breathless one comes down about half as far. The same punch at the same
/// chest, fresh and then breathless: the breathless one takes half. Neither
/// is refused. The watcher's frames of the two throws are
/// `throw_tired/{fresh,tired}_NN`.
#[test]
fn out_of_breath_a_throw_carries_half_as_far_and_a_blow_lands_half_as_hard() {
    let mut thrower = Scenario::new();
    let mut friend = thrower.join("friend");
    let (x0, z) = FIELD;
    thrower.stand_at(feet_on(x0, z));
    friend.stand_at(feet_on(x0 + 5, z + 9));
    thrower.give(t::BLOCK_PEBBLE, 4);
    thrower.select(t::BLOCK_PEBBLE);
    thrower.camera.pitch = 0.0;
    thrower.until_both(&mut friend, 0.5, |_, _| false);

    // East with a full tank; west with none.
    thrower.face(0.0);
    friend.look_at(DVec3::new(f64::from(x0) + 4.5, f64::from(GROUND) + 1.8, f64::from(z) + 0.5));
    thrower.until_both(&mut friend, 0.8, |_, _| false);
    let fresh = hold_and_let_go(&mut thrower, &mut friend, t::BLOCK_PEBBLE, 1.05, "fresh");
    thrower.face(std::f32::consts::PI);
    friend.look_at(DVec3::new(f64::from(x0) - 3.5, f64::from(GROUND) + 1.8, f64::from(z) + 0.5));
    thrower.until_both(&mut friend, 0.8, |_, _| false);
    thrower.server().exhaust_named(&thrower.name);
    thrower.until_both(&mut friend, 0.1, |_, _| false);
    assert!(thrower.stamina.current() < 0.2, "the bar did not empty: {}", thrower.stamina.current());
    let tired = hold_and_let_go(&mut thrower, &mut friend, t::BLOCK_PEBBLE, 1.05, "tired");
    println!(
        "a whole throw: {:.2} blocks fresh, {:.2} out of breath; out of the hand at {:.2} and {:.2} across the ground",
        fresh.far, tired.far, fresh.across_speed, tired.across_speed
    );
    assert!(fresh.flew && tired.flew, "a throw was let fall rather than thrown");
    // Half the speed out of the hand, which is the rule -- the up-and-down
    // of the stray (`SCATTER_DEGREES`) does not touch the speed across the
    // ground by more than a cosine of three degrees.
    let speed = tired.across_speed / fresh.across_speed;
    assert!((0.45..0.56).contains(&speed), "out of breath a throw left at {:.2}, a fresh one at {:.2}", tired.across_speed, fresh.across_speed);
    // ...and about half as far. A throw straight out from the eye carries
    // in proportion to its speed; the stray tips a whole throw up to three
    // degrees up or down, which moves where a fresh stone lands by a block
    // either way, hence the room.
    let ratio = tired.far / fresh.far;
    assert!((0.3..0.7).contains(&ratio), "out of breath a throw carried {:.2} of a fresh one's {:.2}", tired.far, fresh.far);

    // The punch: fresh, then breathless, at the same chest.
    empty_handed(&mut thrower);
    friend.stand_at(feet_on(x0 + 2, z));
    friend.face(std::f32::consts::PI);
    thrower.face(0.0);
    let filled = thrower.until_both(&mut friend, 25.0, |s, _| s.stamina.current() >= primitive_shared::breath::MAX_STAMINA - 1e-3);
    assert!(filled, "the tank never filled again");
    thrower.until_both(&mut friend, 0.6, |_, _| false);
    let punch = |thrower: &mut Scenario, friend: &mut Scenario| {
        let chest = friend.feet() + DVec3::new(0.0, 1.1, 0.0);
        let before = thrower.server().health_named("friend").unwrap();
        strike_at(thrower, friend, chest);
        let landed = thrower.until_both(friend, 1.0, |s, _| s.server().health_named("friend").unwrap() < before);
        assert!(landed, "a punch at a chest a step away landed nowhere");
        thrower.until_both(friend, 0.1, |_, _| false);
        before - thrower.server().health_named("friend").unwrap()
    };
    let hard = punch(&mut thrower, &mut friend);
    // Back where it stood (the blow threw it back), and the swing's rest.
    friend.stand_at(feet_on(x0 + 2, z));
    friend.face(std::f32::consts::PI);
    thrower.until_both(&mut friend, 1.0, |_, _| false);
    thrower.server().exhaust_named(&thrower.name);
    thrower.until_both(&mut friend, 2.0 * FRAME, |_, _| false);
    let weak = punch(&mut thrower, &mut friend);
    println!("a punch: {hard:.3} fresh, {weak:.3} out of breath");
    assert!((weak / hard - 0.5).abs() < 0.08, "out of breath a punch took {weak:.3}, fresh {hard:.3}");
    no_corrections(&thrower);
    no_corrections(&friend);
}

/// **"Пусть метается далеко"**, played: a flint spear wound back for a whole
/// second and let go at forty degrees across the open field, under the
/// anticheat, with a friend watching from the side. It stands in the turf
/// thirty to forty blocks out in still air (`throwing::SPEAR_SPEED`; the
/// day's wind carries it on or holds it back), point down along the way it
/// came; where this client drew it coming down is where the server
/// stood it, to within the stray the server rolls and the client never knows
/// (`throwing::SCATTER_DEGREES`: three degrees, two blocks at that range);
/// and walked out to, it is pulled up by the haft and is in the
/// pack again -- with nothing corrected on the way there and back.
///
/// `PRIMITIVE_SCENARIO_SHOTS` keeps the thrower's eye through the wind-up and
/// the throw (`spear_throw/eye_NN`) and the watcher's view of the flight
/// (`spear_throw/side_NN`).
#[test]
fn a_spear_thrown_at_forty_degrees_stands_thirty_to_forty_blocks_out_and_comes_back_up() {
    let mut thrower = Scenario::new();
    let mut watcher = thrower.join("watcher");
    let (x0, z) = FIELD;
    thrower.stand_at(feet_on(x0, z));
    watcher.stand_at(feet_on(x0 + 17, z + 16));
    thrower.give(t::BLOCK_FLINT_SPEAR, 1);
    thrower.select(t::BLOCK_FLINT_SPEAR);
    thrower.face(0.0);
    thrower.camera.pitch = 40f32.to_radians();
    watcher.look_at(thrower.feet() + DVec3::new(17.0, 4.0, 0.0));
    thrower.until_both(&mut watcher, 0.8, |_, _| false);
    let feet = thrower.feet();
    let flags = thrower.server().anticheat_flags();

    // A whole second's hold, and let go.
    thrower.hold(Action::Drop);
    for i in 0..(1.05 / FRAME) as usize {
        thrower.until_both(&mut watcher, FRAME, |_, _| false);
        if i % 12 == 0 {
            thrower.shot(&format!("spear_throw/eye_{:02}", i / 12));
        }
    }
    thrower.release(Action::Drop);

    // Flown, and where each side has it come down.
    let mut predicted = None;
    let mut stood = None;
    let mut shots = 0;
    for frame in 0..(5.0 / FRAME) as usize {
        thrower.until_both(&mut watcher, FRAME, |_, _| false);
        if frame < 6 {
            thrower.shot(&format!("spear_throw/eye_after_{frame:02}"));
        }
        if frame % 6 == 0 && frame < 150 {
            shots += 1;
            watcher.shot(&format!("spear_throw/side_{shots:02}"));
        }
        if predicted.is_none() {
            predicted = thrower.arms.flights.iter().find(|f| f.block == t::BLOCK_FLINT_SPEAR && f.landed.is_some()).map(|f| f.flight.at);
        }
        stood = thrower.server().arrows().into_iter().find(|(_, _, stuck)| *stuck).map(|(at, _, _)| at);
        if predicted.is_some() && stood.is_some() {
            break;
        }
    }
    let predicted = predicted.expect("this client never drew the spear come down");
    let stood = stood.expect("the spear is not standing anywhere on the server");
    let far = across(feet, stood);
    // **The band is for still air**: the field has the day's wind in it
    // (`raft::wind`), which the spear feels as an arrow does
    // (`archery::WIND_PUSH`) -- two seconds in the air is up to several
    // blocks of push in a storm. So the throw this player made is flown
    // again by the shared arithmetic with the wind taken out, and that carry
    // is held to the band; the one the server flew is held to the one this
    // client drew, wind and all.
    let still_air = {
        let (s, c) = 40f32.to_radians().sin_cos();
        let eye = (feet.x, feet.y + f64::from(primitive_shared::geometry::EYE_HEIGHT), feet.z);
        let mut flight = primitive_shared::archery::Flight::loose(eye, (c, s, 0.0), primitive_shared::throwing::SPEAR_SPEED).expect("a throw");
        let ground = |_: i32, y: i32, _: i32| Some(if y <= GROUND { t::BLOCK_DIRT } else { t::BLOCK_AIR });
        match flight.fly(10.0, (0.0, 0.0), ground, |_, _| None::<((), f32)>) {
            Some(primitive_shared::archery::Landed::Block { at, .. }) => across(feet, at),
            other => panic!("a still-air throw came down as {other:?}"),
        }
    };
    assert!((30.0..=40.0).contains(&still_air), "a whole throw at forty degrees in still air carries {still_air:.1} blocks");
    let wind = primitive_shared::raft::wind(thrower.server().world_days(), thrower.server().weather());
    let off = ((predicted.0 - stood.0).powi(2) + (predicted.1 - stood.1).powi(2) + (predicted.2 - stood.2).powi(2)).sqrt();
    // The stray the server rolls, at the range the spear went, and half a
    // block for the bite into the turf and the ground's slope under it: twenty
    // runs came between half a block and 1.85, and the edge of the cone at
    // forty blocks is 2.1.
    let stray = far * f64::from(primitive_shared::throwing::SCATTER_DEGREES.to_radians().tan()) + 0.5;
    assert!(off < stray, "drawn coming down {off:.2} blocks from where the server stood it, more than the stray's {stray:.2} ({predicted:?} against {stood:?})");
    println!(
        "a whole spear throw at forty degrees stood {far:.1} blocks out ({still_air:.1} in still air, wind {:?}), {off:.2} from where this client drew it coming down",
        wind.vector()
    );
    assert!(far > 20.0, "a whole throw stood {far:.1} blocks out");
    // In the turf, not lying on it: its point under the grass's top.
    assert!(stood.1 < f64::from(GROUND + 1), "the spear's point is at {:.2}, above the turf", stood.1);
    assert_eq!(thrower.inventory.count(t::BLOCK_FLINT_SPEAR), 0, "the spear is still in the pack");
    // The watcher sees it standing there too, as a spear and not a drop.
    watcher.until_both(&mut thrower, 0.5, |_, _| false);
    let seen = watcher.sim.arrows_seen().into_iter().any(|a| a.stuck && a.block == t::BLOCK_FLINT_SPEAR);
    assert!(seen, "the watcher does not see the spear standing in the turf");
    watcher.shot("spear_throw/side_standing");

    // Walked out to -- stood beside, the way `stand_at` does -- and pulled up
    // by the haft that stands out of the turf.
    let beside = feet_on((stood.0 - 1.5).floor() as i32, (stood.2 + 0.0).floor() as i32);
    thrower.stand_at(beside);
    thrower.until_both(&mut watcher, 1.2, |_, _| false);
    let haft = DVec3::new(stood.0, stood.1, stood.2) + DVec3::new(-0.45, 0.6, 0.0);
    thrower.pick_up_at(haft);
    let back = thrower.until(3.0, |s| s.inventory.count(t::BLOCK_FLINT_SPEAR) == 1);
    assert!(back, "the spear standing in the turf was not pulled up; under the crosshair: {:?}", thrower.pick_up_hint());
    assert!(thrower.server().arrows().is_empty(), "the spear is still standing on the server after it was pulled up");
    no_corrections(&thrower);
    assert_eq!(thrower.server().anticheat_flags(), flags, "the anticheat flagged the throw");
}
