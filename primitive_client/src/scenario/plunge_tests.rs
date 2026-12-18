//! **Falling into water**: "проработай ... падение в воду". Played with the
//! anticheat on: off a cliff twelve blocks up into a pool five deep the body
//! goes under -- as deep as the fall says, the water slowing it rather than
//! stopping it -- comes up again, and is unhurt; off a cliff into water one
//! cell deep it is hurt (`survival::water_cushion`); and a step off the bank
//! goes in softly where the cliff plunges -- heard, not drawn: going into
//! the water throws no splash ("убери всплески", `Particles::watch_the_body`).

use super::*;
use primitive_shared::types as t;

/// A cliff `height` blocks over the field, and a pool `depth` deep in front
/// of it (its surface at the field's top), in a basin of stone. Answers the
/// feet on the cliff's edge.
fn cliff_and_pool(s: &mut Scenario, x0: i32, z: i32, height: i32, depth: i32) -> (f64, f64, f64) {
    let g = GROUND;
    // Stood beside it first, so the chunks it is built in are the client's.
    s.stand_at(feet_on(x0 - 4, z));
    s.seconds(0.5);
    for y in g - depth - 1..=g {
        s.fill((x0 + 2, y, z - 4), (x0 + 12, y, z + 4), t::BLOCK_STONE);
    }
    for y in g - depth + 1..=g {
        s.fill((x0 + 3, y, z - 3), (x0 + 11, y, z + 3), t::BLOCK_WATER);
    }
    if height > 0 {
        s.fill((x0, g + 1, z - 1), (x0 + 2, g + height, z + 1), t::BLOCK_STONE);
    }
    (x0 as f64 + 2.6, f64::from(g + height + 1), z as f64 + 0.5)
}

/// Walks off the edge east and follows the body down and up: the deepest
/// the feet went under the surface, whether the head went under, and the
/// fastest the body met the water at.
fn walk_off(s: &mut Scenario, edge: (f64, f64, f64), surface: f64) -> (f64, bool) {
    s.stand_at(edge);
    s.face(0.0);
    s.seconds(0.8);
    s.hold(Action::Forward);
    // The trailing heel has to clear the last block; ten frames measured
    // the acceleration from rest rather than whether we actually walked off.
    assert!(s.until(1.5, |s| s.feet().x >= edge.0 + 1.2), "stopped on the bank: {:?}", s.feet());
    s.release(Action::Forward);
    let mut deepest = 0.0f64;
    let mut under = false;
    for _ in 0..(5.0 / FRAME) as u32 {
        s.frame();
        if s.player.in_water {
            deepest = deepest.max(surface - s.feet().y);
            under |= s.player.submerged;
        }
    }
    (deepest, under)
}

/// **Off a cliff into a deep pool: under, up, and unhurt** -- and the
/// picture of the view under the water after it.
#[test]
fn a_jump_from_a_cliff_into_deep_water_goes_under_comes_up_and_is_unhurt() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let surface = f64::from(GROUND + 1);
    let edge = cliff_and_pool(&mut s, x0, z, 12, 5);
    s.stand_at(edge);
    s.seconds(1.0);
    let health = s.health;
    s.face(0.0);
    s.hold(Action::Forward);
    assert!(s.until(1.5, |s| s.feet().x >= edge.0 + 1.2), "stopped on the cliff: {:?}", s.feet());
    s.release(Action::Forward);
    let mut deepest = 0.0f64;
    let mut under = false;
    let mut shot_under = false;
    for _ in 0..(6.0 / FRAME) as u32 {
        s.frame();
        if s.player.in_water {
            deepest = deepest.max(surface - s.feet().y);
            under |= s.player.submerged;
        }
        if !shot_under && s.player.submerged && deepest > 2.5 {
            shot_under = true;
            s.shot("plunge_under_the_water");
        }
    }
    let (_, speed) = s.particles.last_body_splash.expect("no splash when the body hit the water");
    assert!(under, "a fall of twelve blocks into a pool five deep never took the head under");
    assert!(deepest > 2.0, "a fall of twelve blocks went only {deepest:.2} under the surface");
    assert!(speed > crate::engine::particles::PLUNGE_SPEED, "the body hit the water at {speed:.1} b/s");
    let up = s.until(8.0, |s| !s.player.submerged);
    assert!(up, "never came up after the plunge: at {:?}", s.feet());
    s.seconds(1.0);
    assert!(s.health >= health - 0.01, "a jump into a pool five deep cost {:.1} health", health - s.health);
    assert!(s.corrections.is_empty(), "the server corrected the plunge: {:?}", s.corrections);
}

/// **Off a cliff into water a cell deep is a landing on its bed.**
#[test]
fn a_jump_from_a_cliff_into_shallow_water_still_hurts() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let surface = f64::from(GROUND + 1);
    let edge = cliff_and_pool(&mut s, x0, z, 10, 1);
    s.stand_at(edge);
    s.seconds(1.0);
    let health = s.health;
    let _ = walk_off(&mut s, edge, surface);
    s.seconds(1.0);
    assert!(s.health < health - 0.5, "a fall of ten blocks into a cell of water cost {:.2} health", health - s.health);
}

/// **A step off the bank goes in softly and a cliff plunges, and neither
/// throws a splash.** The speed is what the plunge's sound is sized by
/// (`soundscape`); not one particle comes of going in -- the owner had the
/// splashes taken out ("убери всплески").
#[test]
fn a_step_off_the_bank_goes_in_softly_and_neither_it_nor_a_plunge_throws_a_splash() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let surface = f64::from(GROUND + 1);
    let edge = cliff_and_pool(&mut s, x0, z, 0, 4);
    let before = s.specks_thrown();
    let _ = walk_off(&mut s, edge, surface);
    let (_, small) = s.particles.last_body_splash.expect("the step off the bank never reached the water");
    assert!(small < crate::engine::particles::PLUNGE_SPEED, "a step off the bank hit the water at {small:.1} b/s");
    assert_eq!(s.specks_thrown().saturating_sub(before), 0, "going into the water off the bank threw a splash");
}
