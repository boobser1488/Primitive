//! Instruments for what a speaker does wrong: clicks, clipping, and the
//! device running dry.
//!
//! Test-only. Nothing here is heard; it is how "the music stutters,
//! crackles and clicks" was turned into numbers before anything was
//! changed, and how the change is held to them afterwards.

use super::music::{Composer, Mood};

/// What went wrong in a stretch of interleaved stereo.
#[derive(Debug, Default, Clone, Copy)]
pub struct Damage {
    /// The loudest sample, either side.
    pub peak: f32,
    /// The largest step between two neighbouring samples of one side.
    pub max_jump: f32,
    /// Steps out of (near) silence: the signal was quiet for the two
    /// milliseconds before and then moved by more than [`STEP`] in one
    /// sample. That is what a click *is* -- something appearing with no
    /// attack -- and it is a thing music with envelopes never does.
    pub clicks: usize,
    /// The largest such step, and where it was, in seconds.
    pub worst_click: f32,
    pub worst_click_at: f32,
    /// Samples at or past full scale.
    pub clipped: usize,
}

/// A step this large out of silence is audible as a tick on headphones.
pub const STEP: f32 = 0.004;

pub fn inspect(stereo: &[f32], rate: f32) -> Damage {
    let mut damage = Damage::default();
    let window = (rate * 0.002) as usize;
    for side in 0..2 {
        let mut energy = 0.0f64;
        let mut history: std::collections::VecDeque<f32> = std::collections::VecDeque::with_capacity(window + 1);
        let mut previous = 0.0f32;
        for (n, frame) in stereo.chunks_exact(2).enumerate() {
            let x = frame[side];
            damage.peak = damage.peak.max(x.abs());
            if x.abs() >= 1.0 {
                damage.clipped += 1;
            }
            let jump = (x - previous).abs();
            damage.max_jump = damage.max_jump.max(jump);
            if history.len() == window {
                let rms = (energy / window as f64).max(0.0).sqrt() as f32;
                if jump > STEP && rms < jump * 0.1 {
                    damage.clicks += 1;
                    if jump > damage.worst_click {
                        damage.worst_click = jump;
                        damage.worst_click_at = n as f32 / rate;
                    }
                }
            }
            history.push_back(x);
            energy += f64::from(x) * f64::from(x);
            if history.len() > window {
                let gone = history.pop_front().unwrap_or(0.0);
                energy -= f64::from(gone) * f64::from(gone);
            }
            previous = x;
        }
    }
    damage
}

/// Renders the composer the way the game hears it: one mood after
/// another, each for `each` seconds, changed under whatever is playing.
pub fn wander(moods: &[Mood], each: f32, rate: u32, seed: u64) -> Vec<f32> {
    let mut composer = Composer::new(rate as f32, seed);
    let mut out = Vec::new();
    for &mood in moods {
        composer.set_mood(mood);
        for _ in 0..(each * rate as f32) as usize {
            let (l, r) = composer.next();
            out.push(l);
            out.push(r);
        }
    }
    out
}

#[cfg(test)]
#[path = "glitch_tests.rs"]
mod tests;
