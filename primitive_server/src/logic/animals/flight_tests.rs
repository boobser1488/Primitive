//! **What a player sees of a bird in the air**, measured the way they see
//! it: from the ground, chasing it, watching it cross a clearing.
//!
//! "Птицы падают, тормозят в воздухе, летают слишком медленно и слишком
//! низко, их можно поймать рукой." Every test in `animals_tests` about the
//! flight held -- the turn rate, the climb rate, the jerk -- while a player
//! sprinting after a flushed grouse punched it out of the air. Those tests
//! held the *shape* of a flight; these hold what it is *for*: a bird that
//! has gone up is gone, at the height and the pace of a real one its size.

use super::*;
use crate::logic::falling::tests::TestWorld;
use primitive_shared::types::BLOCK_AIR;

const NOON: f32 = 0.5;

/// How far behind a flushed bird the watcher keeps, in blocks.
const WATCHING_FROM: f32 = 40.0;
const DT: f32 = 0.05;

/// Grass at y = 20 with sky to y = 60: room for a bird to be as high as a
/// real one flies, which `meadow`'s lid at 29 is not.
fn open_country(span: i32) -> TestWorld {
    let world = TestWorld::default();
    for z in -span..=span {
        for x in -span..=span {
            world.put(x, 20, z, BLOCK_GRASS);
            for y in 21..60 {
                world.put(x, y, z, BLOCK_AIR);
            }
        }
    }
    world
}

/// One tick of a flight, as the trace keeps it.
#[derive(Debug, Clone, Copy)]
struct Sample {
    t: f32,
    height: f32,
    across: f32,
    rise: f32,
    up: bool,
    /// How long it has been off the ground this flight, in seconds.
    aloft_for: f32,
    reach: f32,
    wings: bool,
    mind: Mind,
    /// Where the bird is and which way it faces, and where the player is.
    at: (f32, f32, f32),
    yaw: f32,
    me: (f32, f32),
}

/// Where a trace is written for the before-and-after plots, when asked:
/// `PRIMITIVE_FLIGHT_TRACE=<dir>`. One CSV a flight.
fn write_trace(name: &str, samples: &[Sample]) {
    let Ok(dir) = std::env::var("PRIMITIVE_FLIGHT_TRACE") else { return };
    let _ = std::fs::create_dir_all(&dir);
    let mut text = String::from("t,height,across,rise,up,reach,wings,mind,x,z,yaw,px,pz\n");
    for s in samples {
        text.push_str(&format!(
            "{:.2},{:.3},{:.3},{:.3},{},{:.3},{},{:?},{:.2},{:.2},{:.2},{:.2},{:.2}\n",
            s.t,
            s.height,
            s.across,
            s.rise,
            u8::from(s.up),
            s.reach,
            u8::from(s.wings),
            s.mind,
            s.at.0,
            s.at.2,
            s.yaw,
            s.me.0,
            s.me.1
        ));
    }
    let _ = std::fs::write(std::path::Path::new(&dir).join(format!("{name}.csv")), text);
}

/// A player walks at a bird from `start` blocks off until it goes up, then
/// sprints after it flat out for `seconds`, always straight at where it is.
/// What comes back is the bird's flight, and how near the player's eye came
/// to its box at every tick (`Animal::distance_to_box`, the server's own
/// measure of a blow).
fn chase(species: Species, start: f32, bearing: f32, seconds: f32, seed: u64, pursue: bool) -> Vec<Sample> {
    const WALK: f32 = primitive_shared::animals::NOMINAL_SPRINT_SPEED / 1.6;
    const SPRINT: f32 = primitive_shared::animals::NOMINAL_SPRINT_SPEED;
    const EYE: f32 = 1.62;
    let world = open_country(120);
    let mut animals = Animals::seeded(seed);
    let id = animals.spawn(species, (0.5, 21.0, 0.5)).expect("a bird");
    // Settled, nobody about.
    let mut me = (0.5 + start * bearing.cos(), 21.0f32, 0.5 + start * bearing.sin());
    for _ in 0..40 {
        animals.step(&world, &[(1, me)], DT, NOON);
    }
    let mut aloft_for = 0.0;
    let mut flushed = false;
    let mut samples = Vec::new();
    let mut t = 0.0;
    for _ in 0..((seconds + 10.0) / DT) as usize {
        let Some(bird) = animals.find(id) else {
            println!("the {} is gone at {t:.2}", species.name());
            break;
        };
        let at = bird.at();
        let (dx, dz) = (at.0 - me.0, at.2 - me.2);
        let gap = dx.hypot(dz).max(1e-3);
        let pace = match (flushed, pursue) {
            (false, _) => WALK,
            (true, true) => SPRINT,
            // Flushed it and watched it go: kept in sight, a long way back --
            // out of its awareness, and inside the distance an animal is
            // forgotten at, which a duck would fly out of in five seconds.
            (true, false) => if gap > WATCHING_FROM { gap - WATCHING_FROM } else { 0.0 },
        };
        let step = if pursue || !flushed { (pace * DT).min(gap) } else { pace };
        me = (me.0 + dx / gap * step, me.1, me.2 + dz / gap * step);
        animals.step(&world, &[(1, me)], DT, NOON);
        let Some(bird) = animals.find(id) else { break };
        if !flushed && matches!(bird.mind, Mind::Flee) {
            flushed = true;
        }
        if flushed {
            let up = !bird.on_ground && !bird.afloat && !bird.wet;
            aloft_for = if up { aloft_for + DT } else { 0.0 };
            samples.push(Sample {
                t,
                height: bird.at().1 - 21.0,
                across: bird.velocity.0.hypot(bird.velocity.2),
                rise: bird.velocity.1,
                up,
                aloft_for,
                reach: bird.distance_to_box((me.0, me.1 + EYE, me.2)),
                wings: bird.wings_open(),
                mind: bird.mind,
                at: bird.at(),
                yaw: bird.yaw,
                me: (me.0, me.2),
            });
            t += DT;
            if t > seconds {
                break;
            }
        }
    }
    samples
}

#[test]
#[ignore = "a probe: prints what a chased bird does, for the before-and-after"]
fn probe_a_chased_bird() {
    for (species, seed, pursue) in [(Species::Fowl, 3, true), (Species::Fowl, 4, true), (Species::Duck, 5, true), (Species::Fowl, 6, false), (Species::Duck, 7, false)] {
        let samples = chase(species, 20.0, std::f32::consts::PI, 12.0, seed, pursue);
        let how = if pursue { "chase" } else { "flush" };
        write_trace(&format!("{how}-{}-{seed}", species.name()), &samples);
        let up: Vec<&Sample> = samples.iter().filter(|s| s.up).collect();
        let peak = up.iter().map(|s| s.height).fold(0.0, f32::max);
        let fastest = up.iter().map(|s| s.across).fold(0.0, f32::max);
        let nearest = up.iter().map(|s| s.reach).fold(f32::MAX, f32::min);
        let slowest_high = up.iter().filter(|s| s.height > 2.0).map(|s| s.across).fold(f32::MAX, f32::min);
        let steepest = up.iter().filter(|s| s.height > 1.5).map(|s| s.rise).fold(0.0, f32::min);
        let airborne = up.len() as f32 * DT;
        let folded = up.iter().filter(|s| !s.wings && s.height > 0.3).count() as f32 * DT;
        println!(
            "{how} {} seed {seed}: airborne {airborne:.1}s peak {peak:.1} fastest {fastest:.1} slowest-high {slowest_high:.1} \
             steepest sink {steepest:.1} nearest eye-to-box {nearest:.2} in the air with wings folded {folded:.2}s",
            species.name()
        );
    }
}

/// Every flush the tests below look at: two birds' worth of seeds, walked
/// up on from eight sides -- in front of it, behind it, across it -- because
/// a bird's eyes are on the sides of its head and where it sees a person from
/// decides how near they get.
fn flushes(species: Species, pursue: bool, seconds: f32) -> Vec<(String, Vec<Sample>)> {
    let mut all = Vec::new();
    for seed in 1..=2u64 {
        for side in 0..8 {
            let bearing = side as f32 * std::f32::consts::FRAC_PI_4;
            let samples = chase(species, 16.0, bearing, seconds, seed * 31 + side, pursue);
            let how = if pursue { "chase" } else { "flush" };
            write_trace(&format!("{how}-{}-{seed}-{side}", species.name()), &samples);
            all.push((format!("{} seed {seed} from {:.0} degrees", species.name(), bearing.to_degrees()), samples));
        }
    }
    all
}

/// **"Их можно поймать рукой", answered.** A player walks up on a grouse and
/// a duck from every side until it goes up, then sprints after it, straight
/// at it, for six seconds.
///
/// **A bird that went up with nobody within a stride and a half of a fist's
/// reach is never in it at all**: the stride and a half is what a sprinting
/// player gains on a bird starting from a standstill in the quarter of a
/// second before its wings have it going faster than they run.
///
/// **A bird somebody walked up to the feet of** -- from behind, where its eyes
/// do not reach (`Species::view_cone`) -- bursts straight up past their face, and
/// for that burst a quick hand can still have it: that is the stalk paying
/// off, and it is the moment the hunt is about (`WINGS_OPEN_SECONDS`). Three
/// quarters of a second off the ground it is out of a fist's reach for good,
/// and a quarter of a second after that out of a spear's.
#[test]
fn a_bird_in_the_air_cannot_be_run_down_and_struck() {
    use primitive_shared::combat::{MELEE_REACH, SPEAR_REACH};
    for species in [Species::Fowl, Species::Duck] {
        for (case, samples) in flushes(species, true, 6.0) {
            let up: Vec<&Sample> = samples.iter().filter(|s| s.up).collect();
            assert!(!up.is_empty(), "the {case} never went up");
            let went_from = samples.iter().find(|s| s.up).map_or(f32::MAX, |s| s.reach);
            for s in &up {
                if s.aloft_for >= 0.75 || went_from > MELEE_REACH + 1.5 {
                    assert!(s.reach > MELEE_REACH, "{case}: a fist reached it {:.2}s into its flight ({:.2} off)", s.aloft_for, s.reach);
                }
                if s.aloft_for >= 1.0 {
                    // (four and a half, from an eye one and a half off the
                    // grass, at a bird going up at seven a second)
                    assert!(s.reach > SPEAR_REACH, "{case}: a spear reached it {:.2}s into its flight ({:.2} off)", s.aloft_for, s.reach);
                }
            }
        }
    }
}

/// **As high and as fast as a real bird its size.** A flushed grouse goes up
/// over the trees (`FLIGHT_HEIGHT`) and away at its flight
/// (`Species::flight_speed`) -- over a sprint by half again, not under it as
/// it was ("летают слишком медленно и слишком низко").
#[test]
fn a_flushed_bird_goes_up_over_the_trees_and_away_faster_than_anybody_runs() {
    let sprint = primitive_shared::animals::NOMINAL_SPRINT_SPEED;
    for species in [Species::Fowl, Species::Duck] {
        for (case, samples) in flushes(species, false, 4.0) {
            let up: Vec<&Sample> = samples.iter().filter(|s| s.up).collect();
            let peak = up.iter().map(|s| s.height).fold(0.0, f32::max);
            let fastest = up.iter().map(|s| s.across).fold(0.0, f32::max);
            assert!(peak > FLIGHT_HEIGHT - CYCLE_LIFT, "{case}: it only went {peak:.1} blocks up");
            assert!(fastest > species.flight_speed() * 0.9, "{case}: it only flew at {fastest:.1}");
            assert!(fastest > sprint * 1.5, "{case}: a sprint is {sprint}, it flew at {fastest:.1}");
            // ...and it was going that fast within a second and a half.
            let going = up.iter().find(|s| s.across > sprint).map_or(f32::MAX, |s| s.aloft_for);
            assert!(going < 1.5, "{case}: it took {going:.2}s in the air to outpace a sprint");
        }
    }
}

/// **"Птицы падают, тормозят в воздухе", answered.** A bird flushed and left
/// alone: its fright ends in mid-air, over open grass with no nest to fly to,
/// and what it does with the height is glide down on open wings at its stall
/// or faster and touch down through the flare. Never folded in the air, never
/// slower than its stall above the flare, never sinking steeper than a glide
/// once nothing is after it, and on the ground in the end.
#[test]
fn a_bird_whose_fright_ends_in_the_air_glides_down_on_open_wings_and_never_hangs() {
    for species in [Species::Fowl, Species::Duck] {
        for (case, samples) in flushes(species, false, 16.0) {
            let stall = min_airspeed(species);
            for s in samples.iter().filter(|s| s.up) {
                if s.height > 0.3 {
                    assert!(s.wings, "{case}: in the air {:.1} up with its wings folded at {:.2}s ({:?})", s.height, s.t, s.mind);
                }
                // Clear of the burst off the ground, which starts from a
                // standstill, and above where it settles to land
                // (`ARRIVAL_HEIGHT`), under which it is let slow.
                if s.aloft_for > 1.0 && s.height > ARRIVAL_HEIGHT + 0.5 {
                    assert!(s.across > stall - 0.3, "{case}: it slowed to {:.2} at {:.1} up ({:?})", s.across, s.height, s.mind);
                }
                if !matches!(s.mind, Mind::Flee) && s.height > ARRIVAL_HEIGHT + 0.5 {
                    let steepest = (s.across * LET_DOWN_SLOPE).max(LANDING_SINK);
                    assert!(-s.rise < steepest + 0.5, "{case}: it came down at {:.2} going across at {:.2}", -s.rise, s.across);
                }
            }
            // ...and down on the grass once the fright is over: it is not
            // asked to stay there, because the open country has nothing in it
            // to keep a bird down.
            let calm = samples.iter().position(|s| s.up && !matches!(s.mind, Mind::Flee));
            let landed = calm.is_some_and(|from| samples[from..].iter().any(|s| !s.up));
            assert!(landed, "{case}: its fright ended in the air and it never came down");
        }
    }
}
