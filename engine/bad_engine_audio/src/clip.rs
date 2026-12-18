//! A decoded sound, and the random numbers that choose between them.
//!
//! **This was `synth`, and the synthesiser is gone.** Every sound effect
//! of the game this came out of used to be a recipe -- noise through
//! resonances, run three times with three seeds -- and recordings were
//! laid over them one by one. The player's order was to make every sound
//! a real recording under CC0 and to delete what was generated, so the
//! filters, envelopes, modes and grains went with the recipes. What is
//! left is what recordings still need: the clip they decode into
//! ([`crate::vorbis`], [`crate::wav`]), and the generator the mixer and a
//! game's own soundscape use to pick a variant and jitter a pitch.
//!
//! The music (`music`) is still composed at run time and uses [`Rng`]
//! from here; it synthesises its own voices and never touched the recipe
//! building blocks.

/// A finished sound: mono, 16-bit, at the device's sample rate.
///
/// 16-bit rather than `f32`, and mono rather than stereo, because four
/// hundred clips live in memory for the whole session and halving them
/// costs nothing anybody can hear. It is also exactly what `hound` writes,
/// so a game's export and the played sound are the same bytes. Position
/// and panning happen at playback, where the listener is, so a stereo clip
/// would be a picture of a stereo field the mixer is about to overwrite.
#[derive(Debug, Clone)]
pub struct Clip {
    pub samples: Vec<i16>,
    pub sample_rate: u32,
}

impl Clip {
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    /// No samples at all -- what a decoder refuses to hand back, and what a
    /// replacement file of nothing would otherwise become.
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// How long it lasts. Printed at startup and held under a limit by the
    /// tests, so a recording cannot quietly become a ten-second one.
    pub fn seconds(&self) -> f32 {
        self.samples.len() as f32 / self.sample_rate.max(1) as f32
    }

    /// Resamples to `rate`, through the cubic in [`hermite`].
    ///
    /// Every recording is stored at the rate it was cut at (24 kHz for the
    /// newer ones, 44.1 or 48 for the older) and the device runs at
    /// whatever it runs at, so this runs once per file at startup.
    ///
    /// **It was linear**, on the argument that a straight line is audibly
    /// imperfect only on a pure tone. Most of the recordings are 24 kHz
    /// going up to 44.1 or 48, and upsampling by a straight line leaves an
    /// image of everything above 6 kHz folded up into the octave above
    /// it -- on rain, wind and a fire, which are nearly all treble, that
    /// is a fizz laid over the sound. The cubic leaves a fraction of it
    /// (see `cubic_resampling_follows_the_curve_better_than_a_straight_line`)
    /// for a handful of multiplies, paid once, at load.
    pub fn resampled(&self, rate: u32) -> Clip {
        if rate == self.sample_rate || self.samples.is_empty() {
            return self.clone();
        }
        let ratio = self.sample_rate as f64 / rate as f64;
        let out_len = ((self.samples.len() as f64) / ratio).round().max(1.0) as usize;
        let mut samples = Vec::with_capacity(out_len);
        for i in 0..out_len {
            let at = i as f64 * ratio;
            let index = (at as usize).min(self.samples.len() - 1);
            let frac = (at - index as f64) as f32;
            let value = hermite(&self.samples, index, frac);
            samples.push(value.round().clamp(i16::MIN as f32, i16::MAX as f32) as i16);
        }
        Clip { samples, sample_rate: rate }
    }

    /// Resampled for the device, and with its two ends taken to zero.
    ///
    /// **Thirty-seven of the 610 recordings start away from zero** --
    /// cut at the front of a hit, which is where a hit should be cut --
    /// by up to 1.5% of full scale. A voice starting on that sample is a
    /// step, and a step is a click on top of the sound. A millisecond's
    /// ramp in is shorter than any attack the ear can hear as one, and
    /// two out makes the same promise at the far end for a resource
    /// pack's file, which nobody has measured.
    pub fn ready_for(&self, rate: u32) -> Clip {
        let mut clip = self.resampled(rate);
        let len = clip.samples.len();
        let fade_in = ((rate as usize) / 1000).min(len / 4).max(1);
        let fade_out = ((rate as usize) / 500).min(len / 4).max(1);
        for (n, sample) in clip.samples.iter_mut().take(fade_in).enumerate() {
            *sample = (f32::from(*sample) * n as f32 / fade_in as f32) as i16;
        }
        for (n, sample) in clip.samples.iter_mut().rev().take(fade_out).enumerate() {
            *sample = (f32::from(*sample) * n as f32 / fade_out as f32) as i16;
        }
        clip
    }
}

/// The cubic through the four samples around `index + frac`, in the
/// clip's own `i16` units: Catmull-Rom, the four-point Hermite every
/// resampler that is not a filter bank uses. Off the end of the clip
/// counts as silence, and the sample before the first repeats it -- a
/// clip's first sample is where it starts, not a step up from zero.
#[inline]
pub fn hermite(samples: &[i16], index: usize, frac: f32) -> f32 {
    let x0 = f32::from(samples[index.saturating_sub(1)]);
    let x1 = f32::from(samples[index]);
    let x2 = f32::from(samples.get(index + 1).copied().unwrap_or(0));
    let x3 = f32::from(samples.get(index + 2).copied().unwrap_or(0));
    let c1 = 0.5 * (x2 - x0);
    let c2 = x0 - 2.5 * x1 + 2.0 * x2 - 0.5 * x3;
    let c3 = 0.5 * (x3 - x0) + 1.5 * (x1 - x2);
    ((c3 * frac + c2) * frac + c1) * frac + x1
}

/// The random number generator: which variant plays, how much a pitch is
/// jittered, where a bee is heard from.
///
/// xorshift64*, which is four instructions. `rand` would be a dependency
/// carried into the binary for this and nothing else. The music uses one
/// too, on the audio thread, where allocating or locking is not allowed
/// and a generator with eight bytes of state is the only kind welcome.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        // Any non-zero state will do; xorshift is dead at zero.
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform in 0..1.
    #[inline]
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u32 << 24) as f32
    }

    /// Uniform in -1..1.
    #[inline]
    pub fn bipolar(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }

    /// Uniform in `low..high`.
    #[inline]
    pub fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }

    /// One of `count`, uniformly. Zero if asked for nothing, so a caller
    /// indexing an empty table gets an index rather than a panic.
    #[inline]
    pub fn below(&mut self, count: usize) -> usize {
        if count == 0 {
            0
        } else {
            (self.next_u64() % count as u64) as usize
        }
    }

    /// True with probability `chance`.
    #[inline]
    pub fn chance(&mut self, chance: f32) -> bool {
        self.unit() < chance
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(seed: u64, len: usize) -> Vec<f32> {
        let mut rng = Rng::new(seed);
        (0..len).map(|_| rng.bipolar()).collect()
    }

    #[test]
    fn the_same_seed_gives_the_same_numbers_and_a_different_one_does_not() {
        assert_eq!(noise(7, 400), noise(7, 400), "a seeded pick has to be reproducible");
        assert_ne!(noise(7, 400), noise(8, 400));
    }

    #[test]
    fn cubic_resampling_follows_the_curve_better_than_a_straight_line() {
        // A 5 kHz tone cut at 24 kHz, the way most of the recordings are,
        // played at 44.1.
        let tone = |rate: f32, n: usize| 12_000.0 * (n as f32 * 5_000.0 / rate * std::f32::consts::TAU).sin();
        let samples: Vec<i16> = (0..2_400).map(|n| tone(24_000.0, n) as i16).collect();
        let clip = Clip { samples: samples.clone(), sample_rate: 24_000 };
        let cubic = clip.resampled(44_100);
        let ratio = 24_000.0 / 44_100.0;
        let (mut cubic_error, mut line_error) = (0.0f64, 0.0f64);
        for (i, got) in cubic.samples.iter().enumerate().take(4_000).skip(10) {
            let at = i as f64 * ratio;
            let index = at as usize;
            let frac = (at - index as f64) as f32;
            let line = f32::from(samples[index]) + (f32::from(samples[index + 1]) - f32::from(samples[index])) * frac;
            let truth = tone(44_100.0, i);
            cubic_error += f64::from(f32::from(*got) - truth).powi(2);
            line_error += f64::from(line - truth).powi(2);
        }
        assert!(
            cubic_error < line_error * 0.3,
            "the cubic was off by {:.0} where a line was off by {:.0}",
            cubic_error.sqrt(),
            line_error.sqrt()
        );
    }

    #[test]
    fn a_clip_ready_to_play_starts_and_ends_at_silence() {
        let clip = Clip { samples: vec![10_000; 4_410], sample_rate: 44_100 };
        let ready = clip.ready_for(44_100);
        assert_eq!(ready.samples[0], 0);
        assert!(ready.samples[ready.samples.len() - 1].abs() < 300);
        // ...and nothing in between moves by more than a ramp's step.
        let worst = ready.samples.windows(2).map(|w| (w[1] - w[0]).abs()).max().unwrap_or(0);
        assert!(worst <= 10_000 / 44 + 1, "a ready clip still stepped by {worst}");
    }

    #[test]
    fn resampling_keeps_the_duration() {
        let samples = noise(5, 11_025).into_iter().map(|v| (v * 16_000.0) as i16).collect();
        let clip = Clip { samples, sample_rate: 44_100 };
        let up = clip.resampled(48_000);
        assert!((up.seconds() - clip.seconds()).abs() < 0.001);
        let down = clip.resampled(22_050);
        assert!((down.seconds() - clip.seconds()).abs() < 0.001);
    }
}
