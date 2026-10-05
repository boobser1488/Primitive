//! What a place sounds like, measured: the ambience of a meadow, a wood
//! and a cave rendered through the real mixer from the events the real
//! soundscape asks for.
//!
//! Test-only. It exists because "the wind is too loud and the forest
//! roars" is a claim about a level, and a level is a number.

use std::sync::Arc;

use super::bank::{Bank, Sfx};
use super::clip::Clip;
use super::recorded;

/// Root-mean-square of a stretch of samples, in dB below full scale.
pub fn dbfs(samples: impl IntoIterator<Item = f32>) -> f32 {
    let (mut sum, mut n) = (0.0f64, 0usize);
    for s in samples {
        sum += f64::from(s) * f64::from(s);
        n += 1;
    }
    let rms = (sum / n.max(1) as f64).sqrt();
    (20.0 * rms.max(1e-9).log10()) as f32
}

/// Every recording of `sfx`, decoded as the game decodes it.
pub fn clips(sfx: Sfx, rate: u32) -> Vec<Arc<Clip>> {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("assets");
    let mut out = Vec::new();
    for recording in recorded::RECORDINGS.iter().filter(|r| r.sfx == sfx) {
        for file in recording.files {
            if let Some(bytes) = recorded::bytes(&assets, file) {
                if let Ok(clip) = recorded::decode_recording(recording, &bytes, rate) {
                    out.push(Arc::new(clip));
                }
            }
        }
    }
    out
}

/// A bank with the recordings in it, at `rate`.
pub fn loaded_bank(rate: u32) -> Bank {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("assets");
    let bank = Bank::new(rate);
    bank.load_recordings(&assets);
    bank
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::bank::{Impact, Material};

    #[test]
    #[ignore = "a measurement, printed; run by hand"]
    fn measure_the_ambience_clips() {
        for sfx in [
            Sfx::Wind,
            Sfx::WindBreeze,
            Sfx::WindHowl,
            Sfx::Rustle,
            Sfx::RainTick,
            Sfx::Rain,
            Sfx::Crickets,
            Sfx::Material(Impact::Step, Material::Grass),
            Sfx::Material(Impact::Step, Material::Dirt),
            Sfx::Material(Impact::Dig, Material::Stone),
            Sfx::Material(Impact::Dig, Material::Wood),
        ] {
            for clip in clips(sfx, 44_100) {
                let f: Vec<f32> = clip.samples.iter().map(|s| f32::from(*s) / 32767.0).collect();
                let peak = f.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                println!(
                    "{:<28} {:5.2} s  rms {:6.1} dBFS  peak {:6.1} dBFS",
                    sfx.file_name(),
                    clip.seconds(),
                    dbfs(f.iter().copied()),
                    20.0 * peak.max(1e-9).log10()
                );
            }
        }
    }
}
