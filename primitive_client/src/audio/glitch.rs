//! Instruments for what a speaker does wrong -- clicks, clipping, the
//! device running dry -- pointed at this game's music.
//!
//! Test-only. The instruments are the engine's (`bad_engine_audio::glitch`,
//! which was this file); what is here is the one thing they cannot know,
//! which moods there are, and the tests, which measure the game's music
//! and therefore its book.

pub use bad_engine_audio::glitch::*;

use super::music::{composer, render, Mood, BOOK};

/// Renders the composer the way the game hears it: one mood after
/// another, each for `each` seconds, changed under whatever is playing.
pub fn wander(moods: &[Mood], each: f32, rate: u32, seed: u64) -> Vec<f32> {
    let moods: Vec<usize> = moods.iter().map(|mood| mood.index()).collect();
    bad_engine_audio::glitch::wander(&BOOK, &moods, each, rate, seed)
}

#[cfg(test)]
#[path = "glitch_tests.rs"]
mod tests;
