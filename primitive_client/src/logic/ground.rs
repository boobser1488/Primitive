//! What a player sees, hears and feels when the ground moves
//! (`ServerMessage::Upheaval`): the pebbles and the rustle off a slope
//! about to go, the dust and the creak off a sagging roof, the rumble
//! before a quake and the shaking of it.
//!
//! **One function for the frame and the scenario both**, so a scenario that
//! asserts two players felt the same quake asserts on what the game does
//! with the message rather than on a copy of it (`Scenario::frame` reads the
//! same arm). What the event did to the world is not here at all: it came as
//! block changes and falling blocks, by the paths every edit takes.
//!
//! ## The sounds
//!
//! Recordings the game already has, played lower -- the rule in the memory
//! of this project that sound is a disturbed thing and not a struck note:
//!
//! * **A quake's rumble is the thunder, an octave and more down**, and flat
//!   rather than placed: the ground is under the listener, not over there.
//! * **A slope's warning is the rustle of the grass, slowed**, under the
//!   pebbles; its fall is the crumble of its own earth, low and loud.
//! * **A roof's creak is the stone's crumble played fast and quiet** -- the
//!   tick of rock taking load -- and its fall the same crumble slowed.

use glam::DVec3;
use primitive_shared::upheaval::{Kind, Stage, Told};

use crate::audio::bank::Material;
use crate::audio::Sfx;

/// How far from a slide or a fallen roof the ground is still felt under the
/// feet, in blocks: a little shake for whoever is right beside it.
const FELT_NEAR: f64 = 14.0;

/// What a quake's rumble before the shock does to the view, as a share of
/// the shock: the warning a body feels before the eye is sure.
const RUMBLE_SHARE: f32 = 0.22;

/// Sees, hears and feels one thing the ground did, from `listener`.
pub fn told(
    told: &Told,
    listener: DVec3,
    shake: &mut crate::logic::shake::Shake,
    particles: &mut crate::engine::particles::Particles,
    audio: &crate::Audio,
) {
    let at = DVec3::new(f64::from(told.at.0), f64::from(told.at.1), f64::from(told.at.2));
    let strength = if told.strength.is_finite() { told.strength.clamp(0.0, 1.0) } else { 0.0 };
    let near = 1.0 - ((at - listener).length() / FELT_NEAR).min(1.0);
    let material = Material::of(told.block);
    match (told.kind, told.stage) {
        (Kind::Quake, Stage::Warning) => {
            shake.tremor(strength * RUMBLE_SHARE, told.seconds.max(1.0));
            audio.play_flat(Sfx::Thunder, 0.4 + 0.6 * strength, 0.32);
        }
        (Kind::Quake, Stage::Event) => {
            shake.tremor(strength, told.seconds);
            audio.play_flat(Sfx::Thunder, 0.5 + 0.5 * strength, 0.26);
            audio.play_flat(Sfx::Crumble(Material::Stone), 0.6 * strength, 0.5);
        }
        (Kind::Landslide, Stage::Warning) => {
            particles.pebbles(at, told.block);
            audio.play_at(Sfx::Rustle, at, 0.7, 0.55);
            audio.play_at(Sfx::Crumble(material), at, 0.25, 1.3);
        }
        (Kind::Landslide, Stage::Event) => {
            audio.play_at(Sfx::Crumble(material), at, 1.0, 0.45);
            audio.play_at(Sfx::Thunder, at, 0.5, 0.7);
            if near > 0.0 {
                shake.tremor(0.35 * near as f32, 1.5);
            }
        }
        (Kind::CaveIn, Stage::Warning) => {
            particles.ceiling_dust(at, told.block);
            audio.play_at(Sfx::Crumble(Material::Stone), at, 0.3, 1.7);
        }
        (Kind::CaveIn, Stage::Event) => {
            audio.play_at(Sfx::Crumble(material), at, 1.0, 0.55);
            if near > 0.0 {
                shake.tremor(0.4 * near as f32, 1.2);
            }
        }
    }
}
