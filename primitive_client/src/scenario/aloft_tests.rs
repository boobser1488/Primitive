//! **A monkey up a palm and a gull in the air, shot at and thrown at.**
//!
//! The manual said of both that nothing reaches them -- "в кроне, куда в
//! этом мире не достаёт ничто: лука здесь нет", "в воздухе чайку не достать" --
//! and it was written before the bow and the throw. An arrow and a thrown
//! thing meet every living animal whose box their path crosses
//! (`Animals::arrow_meets`), wherever it is; whether anything stands in the
//! way is the world's to say, and these play it: a real palm, a monkey
//! frightened up it, a gull put up off the grass, and the player's own bow
//! and arm, aimed the way a player aims -- ahead of a moving bird, above a
//! far one for the drop.

use super::*;
use primitive_shared::animals::Species;
use primitive_shared::arms;
use primitive_shared::types as t;

/// How many frames back the speed of an animal is read over: a fifth of a
/// second, so that the server's ticks -- three frames each -- do not read as
/// a bird that stops and leaps.
const TRACKED: usize = 12;

/// One frame on, and where the animal is on the server and how fast it is
/// going over the last `TRACKED` frames.
fn moving(s: &mut Scenario, id: primitive_shared::protocol::EntityId, track: &mut Vec<DVec3>) -> Option<(DVec3, DVec3)> {
    s.frame();
    let at = s.server().animal_pose(id)?.centre;
    track.push(DVec3::new(at.0, at.1, at.2));
    let now = *track.last()?;
    let back = track.len().saturating_sub(TRACKED + 1);
    let frames = (track.len() - 1 - back).max(1);
    Some((now, (now - track[back]) / (frames as f64 * f64::from(FRAME))))
}

/// Where to look to put something leaving the eye at `speed` into the animal:
/// ahead of it by the time the flight takes, and up by the low arc that
/// lands on it -- the arc a player learns, and not a straight line with the
/// drop added, which falls short past a dozen blocks. `None` when the animal
/// is out of reach of that speed altogether.
fn lead(s: &mut Scenario, id: primitive_shared::protocol::EntityId, speed: f64, track: &mut Vec<DVec3>) -> Option<DVec3> {
    let (at, velocity) = moving(s, id, track)?;
    let eye = s.player.eye_position();
    let g = f64::from(primitive_shared::archery::GRAVITY);
    let mut target = at;
    let mut aim = None;
    for _ in 0..4 {
        let off = target - eye;
        let across = off.with_y(0.0).length().max(0.01);
        let root = speed.powi(4) - g * (g * across * across + 2.0 * off.y * speed * speed);
        if root < 0.0 {
            return None;
        }
        let pitch = ((speed * speed - root.sqrt()) / (g * across)).atan();
        let flight = across / (speed * pitch.cos());
        let flat = off.with_y(0.0) / across;
        aim = Some(eye + flat + DVec3::new(0.0, pitch.tan(), 0.0));
        target = at + velocity * flight;
    }
    aim
}

/// **A skilled archer's aim at a bird on the wing**: where it will be, on
/// the circle it is flying, when an arrow loosed now gets there -- and where
/// to look to put the arrow's real flight there, drop, drag and wind and all.
///
/// The bird's circle is read off the last half second of where it was: the
/// middle and the turn of the circle through three of those points
/// (`circling`), and its climb or sink as a straight line. The arrow is the
/// server's own `archery::Flight`, flown a step at a time until it is as far
/// out as the bird will be; the aim is moved by however far that flight
/// came down from the bird, until it comes down on it.
///
/// «Двенадцать стрел в чайку в воздухе, и ни одна не вошла.» The straight
/// lead `lead` takes -- the bird's speed of the last fifth of a second, the
/// arc without drag -- was good enough for a gull's standing box, which was
/// a hand bigger than the gull every way. Once an arrow had to meet the
/// gull that is drawn (`flesh::lumps_aloft`), a circling bird that had
/// turned a tenth of its circle while the arrow flew was a miss by more
/// than it is wide. The game keeps the gull its true size; the archer here
/// aims the way a good one does.
fn lead_on_the_wing(s: &mut Scenario, id: primitive_shared::protocol::EntityId, speed: f32, track: &mut Vec<DVec3>) -> Option<DVec3> {
    use primitive_shared::archery::{Flight, STEP};
    let (now, velocity) = moving(s, id, track)?;
    let eye = s.player.eye_position();
    let wind = primitive_shared::raft::wind(s.server().world_days(), s.server().weather()).vector();
    let ahead = |t: f64| circling(track).map_or(now + velocity * t, |predict| predict(t));
    // Where an arrow aimed at `aim` is once it is as far out across the
    // ground as `target`, and how long it took.
    let fly = |aim: DVec3, target: DVec3| -> Option<(DVec3, f64)> {
        let dir = aim - eye;
        let mut flight = Flight::loose((eye.x, eye.y, eye.z), (dir.x as f32, dir.y as f32, dir.z as f32), speed)?;
        let reach = (target - eye).with_y(0.0).length();
        for step in 1..240 {
            let previous = DVec3::new(flight.at.0, flight.at.1, flight.at.2);
            flight.fly(STEP, wind, |_, _, _| None, |_, _| None::<((), f32)>);
            let at = DVec3::new(flight.at.0, flight.at.1, flight.at.2);
            if (at - eye).with_y(0.0).length() >= reach {
                // Compare at the target's range, not at the end of the
                // simulation step: its overshoot can exceed the whole bird.
                let start = (previous - eye).with_y(0.0).length();
                let end = (at - eye).with_y(0.0).length();
                let fraction = ((reach - start) / (end - start).max(1e-9)).clamp(0.0, 1.0);
                return Some((previous.lerp(at, fraction), (f64::from(step - 1) + fraction) * f64::from(STEP)));
            }
        }
        None
    };
    let mut t = (now - eye).length() / f64::from(speed);
    let mut aim = now;
    for _ in 0..5 {
        let target = ahead(t);
        aim = target;
        let mut took = t;
        for _ in 0..5 {
            let (arrived, time) = fly(aim, target)?;
            aim += target - arrived;
            took = time;
        }
        t = took;
    }
    Some(aim)
}

/// The circle a bird is flying, from the last half second of `track`: a
/// prediction of where it is `t` seconds on -- round the circle's middle at
/// the turn it is making, climbing or sinking as it was. `None` while there
/// is not half a second of track, or when the three points are a straight
/// line (no circle to speak of).
///
/// The three points are fifteen frames apart, five of the server's ticks,
/// so that a tick's step does not read as a turn.
fn circling(track: &[DVec3]) -> Option<impl Fn(f64) -> DVec3> {
    const APART: usize = 15;
    let n = track.len();
    if n < 2 * APART + 1 {
        return None;
    }
    let (a, b, c) = (track[n - 1 - 2 * APART], track[n - 1 - APART], track[n - 1]);
    let (ax, az, bx, bz, cx, cz) = (a.x, a.z, b.x, b.z, c.x, c.z);
    let d = 2.0 * (ax * (bz - cz) + bx * (cz - az) + cx * (az - bz));
    if d.abs() < 1e-6 {
        return None;
    }
    let sq = |x: f64, z: f64| x * x + z * z;
    let mx = (sq(ax, az) * (bz - cz) + sq(bx, bz) * (cz - az) + sq(cx, cz) * (az - bz)) / d;
    let mz = (sq(ax, az) * (cx - bx) + sq(bx, bz) * (ax - cx) + sq(cx, cz) * (bx - ax)) / d;
    let radius = (cx - mx).hypot(cz - mz);
    // A turn wider than a hundred blocks is a straight line read badly.
    if radius > 100.0 {
        return None;
    }
    let angle = |p: DVec3| (p.z - mz).atan2(p.x - mx);
    let wrap = |r: f64| (r + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
    let span = f64::from(FRAME) * (2 * APART) as f64;
    let turn = (wrap(angle(b) - angle(a)) + wrap(angle(c) - angle(b))) / span;
    let climb = (c.y - a.y) / span;
    let start = angle(c);
    Some(move |t: f64| {
        let at = start + turn * t;
        DVec3::new(mx + radius * at.cos(), c.y + climb * t, mz + radius * at.sin())
    })
}

/// Whether the animal has been hurt since it had `before`: less health, or
/// none at all.
fn hurt(s: &Scenario, id: primitive_shared::protocol::EntityId, before: f32) -> bool {
    s.server().animal_health(id).is_none_or(|now| now < before)
}

/// How high the animal is over the field, on the server.
fn height(s: &Scenario, id: primitive_shared::protocol::EntityId) -> f64 {
    s.server().animal_pose(id).map_or(0.0, |p| p.centre.1 - f64::from(GROUND + 1))
}

/// What one shot or throw came to: whether it went in, and how high over
/// the field the animal was when it left the hand.
struct Loosed {
    struck: bool,
    height: f64,
}

/// One arrow (`throw` false) or one stone (`throw` true) at `id`: the bow
/// drawn, or the drop key held, for a whole draw with the eye kept on where
/// the animal will be, and let go.
fn loose(s: &mut Scenario, id: primitive_shared::protocol::EntityId, throw: bool) -> Loosed {
    let Some(before) = s.server().animal_health(id) else { return Loosed { struck: true, height: 0.0 } };
    let (speed, hold) = if throw {
        let speed = primitive_shared::throwing::throwable(t::BLOCK_PEBBLE).expect("a pebble is thrown").speed;
        (speed, primitive_shared::throwing::FULL_CHARGE_SECONDS + 0.05)
    } else {
        (arms::REFERENCE_SPEED, 1.0)
    };
    if throw {
        s.hold(Action::Drop);
    } else {
        s.press_use(true);
    }
    let mut track = Vec::new();
    for _ in 0..(hold / FRAME) as usize {
        // The bow is aimed the way a skilled archer aims at a bird
        // (`lead_on_the_wing`); a stone the old way, which is its own case.
        let aim = if throw { lead(s, id, f64::from(speed), &mut track) } else { lead_on_the_wing(s, id, speed, &mut track) };
        if let Some(aim) = aim {
            s.look_at(aim);
        }
    }
    if throw {
        s.release(Action::Drop);
    } else {
        s.press_use(false);
    }
    let up = height(s, id);
    let off = s.server().animal_pose(id).map(|p| DVec3::new(p.centre.0, p.centre.1, p.centre.2) - s.feet());
    let struck = s.until(1.5, |s| hurt(s, id, before));
    println!(
        "[aloft] {} at {:.1} blocks off and {up:.1} up: {}",
        if throw { "a stone" } else { "an arrow" },
        off.map_or(0.0, |o| o.with_y(0.0).length()),
        if struck { "struck" } else { "missed" }
    );
    Loosed { struck, height: up }
}

/// Waits, up to `seconds`, for the animal to be at least `up` over the field
/// and within `reach` across the ground.
fn wait_for(s: &mut Scenario, id: primitive_shared::protocol::EntityId, up: f64, reach: f64, seconds: f32) -> bool {
    s.until(seconds, |s| {
        s.server().animal_pose(id).is_some_and(|p| {
            let at = DVec3::new(p.centre.0, p.centre.1, p.centre.2);
            at.y - f64::from(GROUND + 1) >= up && (at - s.feet()).with_y(0.0).length() <= reach
        })
    })
}

/// A palm on the field `along` blocks east of the player, and a monkey at
/// its foot frightened up it. Answers the monkey once it is in the crown --
/// or as high as it climbs, if it never gets there.
fn monkey_up_a_palm(s: &mut Scenario, along: i32) -> primitive_shared::protocol::EntityId {
    s.server().hold_wild_spawning();
    // **The climb and the strays off the clock.** Both were rolled on dice
    // seeded from it, and eight stones went in on most runs and none on
    // some: red once in a full run, green alone. Seeded, 5 runs of 5 went
    // in. Not proof that nothing else varies: the gull below was seeded
    // the same way and still missed one run in five, so whatever else
    // rolls for a bird on the wing is not these dice.
    s.server().seed_dice(0x000A_10F7);
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let base = (x0 + along, GROUND, z);
    let palm: Vec<_> = primitive_shared::worldgen::palm_cells(0x0802, (0, 1))
        .into_iter()
        .map(|((dx, dy, dz), id)| ((base.0 + dx, base.1 + dy, base.2 + dz), id))
        .collect();
    let crown = palm.iter().map(|&((_, y, _), _)| y).max().expect("a palm");
    s.build(&palm);
    let monkey = s
        .server()
        .spawn_animal(Species::Monkey, (base.0 as f32 - 0.5, (GROUND + 1) as f32, base.2 as f32 + 0.5))
        .expect("no room for a monkey");
    s.server().face_animal(monkey, 0.0);
    // Frightened from where the player stands, and kept frightened: a
    // monkey goes up while it has a reason to (`climbing`), and a person
    // with a bow at the foot of the grove is one.
    let up = s.until(12.0, |s| {
        keep_frightened(s, monkey);
        s.server().animal_pose(monkey).is_some_and(|p| p.centre.1 > f64::from(crown) - 2.0)
    });
    let height = s.server().animal_pose(monkey).map(|p| p.centre.1 - f64::from(GROUND + 1));
    println!("[aloft] the monkey went {height:?} blocks up a palm whose crown is {} up (in it: {up})", crown - GROUND - 1);
    assert!(up, "the monkey never got up into the crown of the palm");
    monkey
}

/// Frightens the monkey again from where the player stands, a few times a
/// second: what a person standing at the foot of the grove is to it.
fn keep_frightened(s: &Scenario, id: primitive_shared::protocol::EntityId) {
    let feet = s.feet();
    s.server().scare_animal(id, (feet.x as f32, feet.y as f32, feet.z as f32));
}

/// A gull put up off the grass by a player walking at it. Answers it once it
/// is well up.
fn gull_in_the_air(s: &mut Scenario) -> primitive_shared::protocol::EntityId {
    // Like the monkey fixture: replay the same flight on every machine.
    s.server().seed_dice(0x000A_10F7);
    s.server().hold_wild_spawning();
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let gull = s
        .server()
        .spawn_animal(Species::Gull, (x0 as f32 + 12.5, (GROUND + 1) as f32, z as f32 + 0.5))
        .expect("no room for a gull");
    s.face(0.0);
    s.hold(Action::Forward);
    let aloft = s.until(8.0, |s| s.server().animal_pose(gull).is_some_and(|p| p.centre.1 > f64::from(GROUND + 4)));
    s.release(Action::Forward);
    s.frames(10);
    println!("[aloft] the gull is {:?} up", s.server().animal_pose(gull).map(|p| p.centre.1 - f64::from(GROUND + 1)));
    assert!(aloft, "the gull never went up, so this is not the case it is about");
    gull
}

/// Shoots or throws at `id` until something goes in while it is at least
/// `up` over the field, `tries` times at most, each try waiting for the
/// animal to be within `reach`. Says which try did it. `frighten` keeps a
/// monkey up its tree between tries.
fn reach(s: &mut Scenario, id: primitive_shared::protocol::EntityId, throw: bool, up: f64, reach: f64, tries: usize, frighten: bool) -> Option<usize> {
    (0..tries).find(|_| {
        if frighten {
            keep_frightened(s, id);
        }
        if !wait_for(s, id, up, reach, 6.0) {
            return false;
        }
        let shot = loose(s, id, throw);
        shot.struck && shot.height >= up
    })
}

#[test]
fn an_arrow_reaches_a_monkey_in_the_crown_of_a_palm() {
    let mut s = Scenario::new();
    let monkey = monkey_up_a_palm(&mut s, 7);
    s.give(arms::BLOCK_BOW, 1);
    s.give(arms::BLOCK_FLINT_ARROW, 6);
    s.select(arms::BLOCK_BOW);
    let shot = reach(&mut s, monkey, false, 4.0, 30.0, 6, true);
    assert!(shot.is_some(), "six arrows at a monkey in a palm's crown and none went in");
}

#[test]
fn a_thrown_stone_reaches_a_monkey_in_the_crown_of_a_palm() {
    let mut s = Scenario::new();
    let monkey = monkey_up_a_palm(&mut s, 5);
    s.give(t::BLOCK_PEBBLE, 8);
    s.select(t::BLOCK_PEBBLE);
    let thrown = reach(&mut s, monkey, true, 4.0, 30.0, 8, true);
    assert!(thrown.is_some(), "eight stones at a monkey in a palm's crown and none struck it");
}

/// **An arrow reaches a gull on the wing.** A stone, played the same way,
/// did not: a dozen at a gull circling ten to fifteen blocks up, none of
/// them in -- a pebble leaves the hand at about twenty blocks a second and
/// tops out a dozen blocks over the thrower, so a circling gull is at the
/// very end of its reach, and three degrees of scatter on a bird a hand
/// across is a miss. Not a test of its own: "it missed a dozen times" is a
/// measurement, and a test that a stone *never* lands would be red the
/// first evening one did.
#[test]
fn an_arrow_reaches_a_gull_in_the_air() {
    let mut s = Scenario::new();
    let gull = gull_in_the_air(&mut s);
    s.give(arms::BLOCK_BOW, 1);
    s.give(arms::BLOCK_FLINT_ARROW, 12);
    s.select(arms::BLOCK_BOW);
    let shot = reach(&mut s, gull, false, 3.0, 30.0, 12, false);
    assert!(shot.is_some(), "twelve arrows at a gull in the air and none went in");
}
