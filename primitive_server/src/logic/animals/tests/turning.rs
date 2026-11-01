//! How a body on legs comes round: the eased turn, the pivot, the strike
//! that waits for the turn to finish, and the flight that holds its line.
//! A child of `animals::tests`, so the meadows and the helpers above are
//! in scope. See `GROUND_TURN_ACCEL` for the model these tests hold.
//!
//! `PRIMITIVE_TURN_TRACE=<absolute dir>` draws each traced run as a
//! top-down picture (`trace::draw`): the path coloured from blue to red
//! by time, the nose drawn every few ticks, the player green and every
//! blow that landed a red cross. A trace is the evidence the owner's
//! "a perfect arc" was looked at and not argued about.

use super::hunter::swing;
use super::*;
use std::f32::consts::{FRAC_PI_2, PI};

/// One tick of one animal, as the trace keeps it.
#[derive(Clone, Copy)]
pub(super) struct Sample {
    pub t: f32,
    pub x: f32,
    pub z: f32,
    pub yaw: f32,
    /// Radians a second, from this tick's yaw and the last one's.
    pub rate: f32,
    pub speed: f32,
    pub mind: Mind,
}

pub(super) struct Trace {
    pub samples: Vec<Sample>,
    pub players: Vec<(f32, f32)>,
    pub blows: Vec<(f32, f32)>,
}

impl Trace {
    fn new() -> Self {
        Self { samples: Vec::new(), players: Vec::new(), blows: Vec::new() }
    }

    fn record(&mut self, t: f32, animal: &Animal, dt: f32) {
        let rate = self.samples.last().map_or(0.0, |last| swing(last.yaw, animal.yaw) / dt);
        self.samples.push(Sample {
            t,
            x: animal.at().0,
            z: animal.at().2,
            yaw: animal.yaw,
            rate,
            speed: animal.velocity.0.hypot(animal.velocity.2),
            mind: animal.mind,
        });
    }

    /// Writes the picture if `PRIMITIVE_TURN_TRACE` names a directory.
    fn draw(&self, name: &str) {
        if let Ok(dir) = std::env::var("PRIMITIVE_TURN_TRACE") {
            trace::draw(self, &std::path::Path::new(&dir).join(format!("{name}.png")));
        }
    }
}

mod trace {
    use super::Trace;

    const SIZE: u32 = 640;

    fn line(img: &mut image::RgbImage, a: (i32, i32), b: (i32, i32), colour: [u8; 3]) {
        let (mut x, mut y) = a;
        let (dx, dy) = ((b.0 - a.0).abs(), -(b.1 - a.1).abs());
        let (sx, sy) = (if a.0 < b.0 { 1 } else { -1 }, if a.1 < b.1 { 1 } else { -1 });
        let mut err = dx + dy;
        loop {
            if x >= 0 && y >= 0 && (x as u32) < SIZE && (y as u32) < SIZE {
                img.put_pixel(x as u32, y as u32, image::Rgb(colour));
            }
            if (x, y) == b {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    pub(super) fn draw(trace: &Trace, path: &std::path::Path) {
        let mut xs: Vec<f32> = trace.samples.iter().map(|s| s.x).chain(trace.players.iter().map(|p| p.0)).collect();
        let mut zs: Vec<f32> = trace.samples.iter().map(|s| s.z).chain(trace.players.iter().map(|p| p.1)).collect();
        xs.sort_by(f32::total_cmp);
        zs.sort_by(f32::total_cmp);
        let (x0, x1) = (xs[0] - 2.0, xs[xs.len() - 1] + 2.0);
        let (z0, z1) = (zs[0] - 2.0, zs[zs.len() - 1] + 2.0);
        let span = (x1 - x0).max(z1 - z0);
        let scale = SIZE as f32 / span;
        let to = |x: f32, z: f32| (((x - x0) * scale) as i32, ((z - z0) * scale) as i32);
        let mut img = image::RgbImage::from_pixel(SIZE, SIZE, image::Rgb([250, 250, 246]));
        // A block grid, so a radius can be read off the picture.
        for i in 0..=(span.ceil() as i32) {
            let gx = to(x0.floor() + i as f32, z0);
            let gz = to(x0, z0.floor() + i as f32);
            line(&mut img, (gx.0, 0), (gx.0, SIZE as i32 - 1), [228, 228, 222]);
            line(&mut img, (0, gz.1), (SIZE as i32 - 1, gz.1), [228, 228, 222]);
        }
        let last = trace.samples.last().map_or(1.0, |s| s.t).max(1e-3);
        for (i, pair) in trace.samples.windows(2).enumerate() {
            let k = pair[1].t / last;
            let colour = [(40.0 + 200.0 * k) as u8, 60, (240.0 - 200.0 * k) as u8];
            line(&mut img, to(pair[0].x, pair[0].z), to(pair[1].x, pair[1].z), colour);
            if i % 3 == 0 {
                let s = pair[1];
                let nose = (s.x + s.yaw.cos() * 0.45, s.z + s.yaw.sin() * 0.45);
                line(&mut img, to(s.x, s.z), to(nose.0, nose.1), [colour[0] / 2, 40, colour[2] / 2]);
            }
        }
        for &(px, pz) in &trace.players {
            let (cx, cy) = to(px, pz);
            for d in -3..=3 {
                line(&mut img, (cx - 3, cy + d), (cx + 3, cy + d), [30, 160, 60]);
            }
        }
        for &(bx, bz) in &trace.blows {
            let (cx, cy) = to(bx, bz);
            line(&mut img, (cx - 6, cy - 6), (cx + 6, cy + 6), [220, 20, 20]);
            line(&mut img, (cx - 6, cy + 6), (cx + 6, cy - 6), [220, 20, 20]);
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        img.save(path).expect("the trace picture");
    }
}

const DT: f32 = 0.05;

/// A deer walking east at its own pace, settled, then told to face `to`
/// and held to it: what its body does with the order.
fn walk_then_face(species: Species, mind: Mind, to: f32, seed: u64) -> (Trace, usize) {
    let world = meadow(60);
    let mut animals = Animals::seeded(seed);
    let id = animals.spawn(species, (0.5, 21.0, 0.5)).expect("spawned");
    animals.face_for_test(id, 0.0);
    let far = player((0.5, 21.0, 55.0));
    let mut trace = Trace::new();
    let mut turned_at = 0;
    for tick in 0..140 {
        if let Some(beast) = animals.find_mut_for_test(id) {
            beast.mind = mind;
            beast.drift = 0.0;
            beast.next_thought = 1.0;
            beast.wants_yaw = if tick >= 50 { to } else { 0.0 };
        }
        if tick == 50 {
            turned_at = trace.samples.len();
        }
        animals.step(&world, &far, DT, NOON);
        trace.record(tick as f32 * DT, animals.find(id).expect("alive"), DT);
    }
    (trace, turned_at)
}

// ---- the eased turn ----

#[test]
fn a_turning_animal_gathers_its_turn_rather_than_switching_it_on() {
    // **Angular velocity is a thing a body has, and it takes time to get.**
    // The owner's "turns like a robot" was this: a yaw that went from not
    // turning to two hundred degrees a second between one tick and the
    // next, held it, and stopped dead on the new heading -- a turret. Asked
    // for a quarter turn, the first tick's rate has to be a small part of
    // the most it reaches, and no tick may change the rate by more than
    // `GROUND_TURN_ACCEL` allows.
    for (species, mind) in [(Species::Deer, Mind::Wander), (Species::Deer, Mind::Flee), (Species::Boar, Mind::Wander)] {
        let (trace, from) = walk_then_face(species, mind, FRAC_PI_2, 301);
        trace.draw(&format!("quarter_turn_{}_{mind:?}", species.name()));
        let turn = &trace.samples[from..];
        let peak = turn.iter().map(|s| s.rate.abs()).fold(0.0, f32::max);
        assert!(peak > 0.5, "the {} never turned: {peak:.2} rad/s", species.name());
        let first = turn[0].rate.abs();
        assert!(
            first < peak * 0.35,
            "a {} {mind:?} went from straight to {first:.2} rad/s in one tick, against a peak of {peak:.2}",
            species.name()
        );
        let jolt = turn.windows(2).map(|w| (w[1].rate - w[0].rate).abs()).fold(0.0, f32::max);
        assert!(
            jolt <= GROUND_TURN_ACCEL * nimbleness(species) * DT * 1.05 + 1e-3,
            "a {} {mind:?} changed its turn by {jolt:.2} rad/s in one tick",
            species.name()
        );
        // ...and it eases off onto the heading rather than stopping dead
        // on it: the last tick of the turn is slower than the fastest.
        let landed = turn.iter().position(|s| swing(s.yaw, FRAC_PI_2).abs() < 0.01).expect("it never got there");
        assert!(
            turn[landed].rate.abs() < peak * 0.5,
            "a {} {mind:?} arrived on its heading still turning at {:.2} rad/s",
            species.name(),
            turn[landed].rate
        );
    }
}

#[test]
fn a_running_animal_turns_wider_the_faster_it_goes() {
    // **A turn's radius is set by the feet's grip**, `GROUND_GRIP`: the
    // sideways push a body can put into the ground, which at speed `v`
    // is a turn of `grip / v`. The constant-rate turn was a circle of the
    // same angular speed at a walk and at a run, which is the "perfect
    // arc" -- and at a run a deer swinging round at two hundred degrees a
    // second is pulling two and a half times its weight sideways.
    let (trace, from) = walk_then_face(Species::Deer, Mind::Flee, PI * 0.9, 302);
    trace.draw("reverse_deer_running");
    let pull = trace.samples[from..].iter().map(|s| s.speed * s.rate.abs()).fold(0.0, f32::max);
    assert!(
        pull <= GROUND_GRIP * 1.1,
        "a running deer coming round pulled {pull:.1} blocks/s/s sideways against a grip of {GROUND_GRIP}"
    );
    // ...and it gets round, by slowing: a deer at a run asked to go back
    // the way it came is pointing back within two and a half seconds.
    let back = trace.samples[from..].iter().position(|s| swing(s.yaw, PI * 0.9).abs() < 0.1);
    assert!(back.is_some_and(|i| i as f32 * DT < 2.5), "it never came round: {back:?}");
}

#[test]
fn a_walking_animal_told_to_go_back_turns_round_where_it_stands() {
    // **A pivot, not a circle.** A deer ambling east that decides to go
    // west stops, swings round over its feet and walks off -- it does not
    // walk a loop the width of itself to get there. What is measured is
    // how far to the side of its own line it strays while doing it.
    let (trace, from) = walk_then_face(Species::Deer, Mind::Wander, PI, 303);
    trace.draw("reverse_deer_walking");
    let line_z = trace.samples[from].z;
    let strayed = trace.samples[from..].iter().map(|s| (s.z - line_z).abs()).fold(0.0, f32::max);
    // Half a block: inside the width of its own body. The constant-rate
    // turn walked a loop a block and a half across.
    assert!(strayed < 0.5, "it walked a loop {strayed:.2} blocks wide to turn round");
    // ...and once round it walks on, not stands there.
    let end = trace.samples.last().expect("a trace");
    assert!(end.x < trace.samples[from].x, "it turned round and never walked back: x {:.2}", end.x);
}

#[test]
fn a_turning_animal_s_head_goes_round_before_its_body() {
    // **The head leads.** Told to turn a quarter to its left, a deer's
    // head is already turned that way while its body is still coming
    // round (`Animal::glance`), by more than the body has yet turned in
    // the first ticks; and once the body is on its heading the head is
    // straight again.
    let world = meadow(30);
    let mut animals = Animals::seeded(305);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    animals.face_for_test(id, 0.0);
    let far = player((0.5, 21.0, 28.0));
    for tick in 0..40 {
        if let Some(deer) = animals.find_mut_for_test(id) {
            deer.mind = Mind::Wander;
            deer.drift = 0.0;
            deer.next_thought = 1.0;
            deer.threat_at = None;
            deer.wants_yaw = FRAC_PI_2;
        }
        animals.step(&world, &far, DT, NOON);
        let deer = animals.find(id).expect("alive");
        let head = f32::from(deer.glance()) / 100.0;
        if tick < 4 {
            assert!(head > deer.yaw, "tick {tick}: the head was at {head:.2} off a body turned {:.2} -- not ahead of it", deer.yaw);
        }
    }
    let deer = animals.find(id).expect("alive");
    assert!(deer.glance() == 0, "on its heading, the head is still turned {}", deer.glance());
}

// ---- the boar ----

/// A boar charging a player who sidesteps at a block and a half, and then
/// stands where they stepped to for `seconds`.
fn boar_sidestep(seed: u64, seconds: f32) -> (Trace, Vec<(f32, f32, f32)>) {
    let world = meadow(60);
    let mut animals = Animals::seeded(seed);
    let id = animals.spawn(Species::Boar, (8.5, 21.0, 0.5)).expect("boar");
    animals.face_for_test(id, PI);
    let mut at = (6.0, 21.0, 0.5);
    let mut trace = Trace::new();
    let mut t = 0.0;
    // (when, how far off the nose, how fast the yaw was moving)
    let mut blows = Vec::new();
    let mut sidestepped = false;
    while t < seconds {
        let boar = animals.find(id).expect("alive");
        if !sidestepped && boar.mind == Mind::Charge && boar.at().0 <= at.0 + 1.5 {
            at = (6.0, 21.0, 2.8);
            sidestepped = true;
        }
        let landed = animals.step(&world, &player(at), DT, NOON);
        let boar = animals.find(id).expect("alive");
        trace.record(t, boar, DT);
        trace.players.push((at.0, at.2));
        for _ in landed {
            let toward = (at.2 - boar.at().2).atan2(at.0 - boar.at().0);
            // The rate as the yaw shows it, not as `turn_rate` says: the
            // turn that was there before `turn_rate` meant anything on the
            // ground has to be measurable by the same test.
            let rate = trace.samples.last().map_or(0.0, |s| s.rate.abs());
            blows.push((t, swing(boar.yaw, toward).abs(), rate));
            trace.blows.push((boar.at().0, boar.at().2));
        }
        t += DT;
    }
    (trace, blows)
}

/// A boar facing east with a person standing a block and a half off at
/// `bearing` from its nose, for three seconds: the blows, as
/// `boar_sidestep` reports them.
fn boar_beside(seed: u64, bearing: f32) -> (Trace, Vec<(f32, f32, f32)>) {
    let world = meadow(30);
    let mut animals = Animals::seeded(seed);
    let id = animals.spawn(Species::Boar, (0.5, 21.0, 0.5)).expect("boar");
    animals.face_for_test(id, 0.0);
    let at = (0.5 + bearing.cos() * 1.5, 21.0, 0.5 + bearing.sin() * 1.5);
    let mut trace = Trace::new();
    let mut blows = Vec::new();
    for tick in 0..60 {
        let t = tick as f32 * DT;
        let landed = animals.step(&world, &player(at), DT, NOON);
        let boar = animals.find(id).expect("alive");
        trace.record(t, boar, DT);
        trace.players.push((at.0, at.2));
        for _ in landed {
            let toward = (at.2 - boar.at().2).atan2(at.0 - boar.at().0);
            let rate = trace.samples.last().map_or(0.0, |s| s.rate.abs());
            blows.push((t, swing(boar.yaw, toward).abs(), rate));
            trace.blows.push((boar.at().0, boar.at().2));
        }
    }
    (trace, blows)
}

#[test]
fn a_boar_strikes_only_once_it_has_come_round_to_face_you() {
    // **No blow while it is still swinging.** The owner's boar ran past,
    // came back on an arc and hit while it was still turning -- a gore
    // delivered by a turret. Every blow that lands in eight seconds of a
    // boar working at a player who sidestepped once has to come from a boar
    // pointing at them within `STRIKE_AIM` and turning slower than
    // `STRIKE_SETTLED`; and blows have to land, or the test proves nothing.
    //
    // And the plainest case of it: somebody standing at a boar's shoulder.
    // It winds up to charge by turning on the spot (`CHARGE_AIM`), and the
    // wide arc it used to gore within had the blow land a third of the way
    // round that turn, at full turning speed.
    let check = |what: &str, blows: &[(f32, f32, f32)]| {
        for &(t, off, rate) in blows {
            assert!(off <= STRIKE_AIM + 0.02, "{what}: a blow at {t:.2}s from {off:.2} rad off the nose");
            assert!(rate <= STRIKE_SETTLED + 1e-3, "{what}: a blow at {t:.2}s while turning at {rate:.2} rad/s");
        }
        blows.len()
    };
    let mut landed = 0;
    for seed in [69, 70, 71, 72] {
        let (trace, blows) = boar_sidestep(seed, 8.0);
        trace.draw(&format!("boar_sidestep_{seed}"));
        landed += check(&format!("sidestep, seed {seed}"), &blows);
    }
    assert!(landed > 0, "no boar landed a blow on somebody who sidestepped it once, in eight seconds");
    let mut beside = 0;
    for (seed, bearing) in [(73, FRAC_PI_2), (74, -FRAC_PI_2), (75, PI * 0.75), (76, -PI * 0.6)] {
        let (trace, blows) = boar_beside(seed, bearing);
        trace.draw(&format!("boar_beside_{seed}"));
        beside += check(&format!("beside at {bearing:.2}, seed {seed}"), &blows);
    }
    assert!(beside > 0, "no boar landed a blow on somebody standing at its shoulder for three seconds");
}

#[test]
fn a_boar_that_ran_past_stops_before_it_comes_round() {
    // **Stop, turn, come again.** Past the player and through its mark, a
    // boar digs in and then turns: the swing from its charge heading to
    // facing back is made at a standstill, not carried round an arc at
    // speed. Measured as the fastest it is moving while its nose is
    // between a quarter turn and three quarters off the line it charged.
    // See `motion::turn`: what its grip spends on stopping it cannot spend
    // on turning.
    for seed in [69, 70, 71] {
        let (trace, _) = boar_sidestep(seed, 5.0);
        let charge = trace.samples.iter().position(|s| s.mind == Mind::Charge).expect("it charged");
        let heading = PI;
        let first_out = trace.samples[charge..].iter().position(|s| s.mind != Mind::Charge).expect("ended") + charge;
        let swinging = trace.samples[first_out..]
            .iter()
            .take_while(|s| s.mind != Mind::Charge)
            .filter(|s| {
                let off = swing(heading, s.yaw).abs();
                off > FRAC_PI_2 * 0.5 && off < FRAC_PI_2 * 1.5
            })
            .map(|s| s.speed)
            .fold(0.0, f32::max);
        // Under a walk: a boar shuffling round at a block a second is a boar
        // turning where it stands, and the arc this replaced came round at
        // two and a half.
        let walk = Species::Boar.walk_speed();
        assert!(
            swinging < walk,
            "seed {seed}: it came round at {swinging:.2} blocks/s, faster than its walk of {walk} -- an arc, not a stop and a turn"
        );
    }
}

// ---- the flight ----

/// What a struck deer did: the trace, how many times its run turned back
/// on itself, and how far back toward the blow it came once it had run.
struct Flight {
    trace: Trace,
    reversals: usize,
    came_back: f32,
}

/// A deer in a herd of four, struck once from the west by somebody who
/// then stands where they are, or follows it at a walk; twelve seconds.
fn struck_deer(seed: u64, follow: bool) -> Flight {
    let world = meadow(80);
    let mut animals = Animals::seeded(seed);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    // **A herd, because that is where the dart came from**: alone in a
    // meadow a struck deer ran a ruler line before and after. With its herd
    // back the way it came, it turned round at the end of its run and
    // walked toward the person who had hit it -- see `mind::hold_off`.
    for (x, z) in [(3.5, 2.5), (-1.5, 4.5), (2.5, -3.5)] {
        animals.spawn(Species::Deer, (x, 21.0, z)).expect("deer");
    }
    let mut at = (-1.5, 21.0, 0.5);
    let struck_at = (at.0, at.2);
    let eye = |at: (f32, f32, f32)| (at.0, at.1 + 1.6, at.2);
    // Let it settle where it stands.
    for _ in 0..10 {
        animals.step(&world, &player((0.5, 21.0, 70.0)), DT, NOON);
    }
    assert_eq!(animals.strike(id, eye(at), 8.0, 2.0), Struck::Hurt);
    let mut trace = Trace::new();
    for tick in 0..240 {
        if follow {
            let deer = animals.find(id).expect("alive").at();
            let (dx, dz) = (deer.0 - at.0, deer.2 - at.2);
            let d = dx.hypot(dz).max(1e-3);
            at = (at.0 + dx / d * 4.3 * DT, at.1, at.2 + dz / d * 4.3 * DT);
        }
        animals.step(&world, &player(at), DT, NOON);
        trace.record(tick as f32 * DT, animals.find(id).expect("alive"), DT);
        trace.players.push((at.0, at.2));
    }
    // A reversal: its heading over the last half second against the one
    // half a second before that, more than a right angle apart, while
    // actually moving.
    let heading = |a: &Sample, b: &Sample| (b.z - a.z).atan2(b.x - a.x);
    let mut reversals = 0;
    let mut quiet_until = 0;
    for i in 20..trace.samples.len() {
        if i < quiet_until {
            continue;
        }
        let s = &trace.samples;
        let moved = (s[i].x - s[i - 10].x).hypot(s[i].z - s[i - 10].z) > 0.5
            && (s[i - 10].x - s[i - 20].x).hypot(s[i - 10].z - s[i - 20].z) > 0.5;
        if moved && swing(heading(&s[i - 20], &s[i - 10]), heading(&s[i - 10], &s[i])).abs() > FRAC_PI_2 {
            reversals += 1;
            quiet_until = i + 10;
        }
    }
    // ...and how far back toward the blow it came from the furthest it got,
    // while it was still near enough to mind (`mind::HOLD_OFF_REACH`): three
    // bursts out, fifty blocks off, a herd gathering where it likes is a
    // herd and not a dart.
    let mut furthest = 0.0f32;
    let mut came_back = 0.0f32;
    let minds = Species::Deer.awareness() * super::super::mind::HOLD_OFF_REACH;
    for s in &trace.samples {
        let off = (s.x - struck_at.0).hypot(s.z - struck_at.1);
        if off > minds {
            break;
        }
        furthest = furthest.max(off);
        came_back = came_back.max(furthest - off);
    }
    Flight { trace, reversals, came_back }
}

#[test]
fn a_struck_deer_runs_one_way_and_does_not_dart_back_and_forth() {
    // **A flight is a committed run.** The owner's doe, hit, ran left and
    // right like a thing on a string. Struck once and not frightened by
    // anything new -- the person stands, or follows at a walk the way
    // they were already going -- the run may bend round what is in the way
    // and its herd, and may not turn back on itself; and when the run is
    // over it does not walk back toward the place it was hit. Two blocks of
    // coming back are allowed for the turn at the end of a burst and a
    // herd's jostle.
    for seed in [401, 402, 403, 404] {
        for follow in [false, true] {
            let flight = struck_deer(seed, follow);
            flight.trace.draw(&format!("struck_deer_{seed}_{}", if follow { "followed" } else { "left" }));
            assert!(
                flight.reversals == 0,
                "seed {seed}, followed {follow}: the struck deer turned back on itself {} times in twelve seconds",
                flight.reversals
            );
            assert!(
                flight.came_back < 2.0,
                "seed {seed}, followed {follow}: the struck deer came {:.1} blocks back toward where it was hit",
                flight.came_back
            );
        }
    }
}
