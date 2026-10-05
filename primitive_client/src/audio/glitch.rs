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
mod tests {
    use super::*;

    const ALL: [Mood; 10] = [
        Mood::Menu,
        Mood::Day,
        Mood::Night,
        Mood::Cave,
        Mood::Rain,
        Mood::Storm,
        Mood::Sea,
        Mood::Forest,
        Mood::Hearth,
        Mood::Peril,
    ];

    /// Every mood, one after another and each changed under whatever was
    /// playing, at both rates a device is likely to run at: nothing
    /// appears out of silence in one sample, nothing steps further than
    /// the music's own fastest movement, and nothing reaches full scale.
    ///
    /// Measured before this test existed, over a minute of each mood and
    /// nine minutes of wandering: no step out of silence at all, a largest
    /// step of 0.021 and a peak of 0.21 -- the composer's own output was
    /// never where the crackle came from. This keeps it that way.
    #[test]
    fn no_mood_clicks_or_clips_at_either_rate() {
        for rate in [44_100u32, 48_000] {
            let rendered = wander(&ALL, 20.0, rate, 21);
            let damage = inspect(&rendered, rate as f32);
            assert_eq!(damage.clicks, 0, "{rate} Hz: {damage:?}");
            assert_eq!(damage.clipped, 0, "{rate} Hz: {damage:?}");
            assert!(damage.peak < 0.5, "{rate} Hz peaked at {}", damage.peak);
            assert!(damage.max_jump < 0.05, "{rate} Hz stepped by {}", damage.max_jump);
            assert!(damage.peak > 0.02, "{rate} Hz never played anything");
        }
    }

    #[test]
    #[ignore = "a measurement, printed; run by hand"]
    fn measure_the_music() {
        for rate in [44_100u32, 48_000] {
            for &mood in &ALL {
                let rendered = Composer::render(mood, 60.0, rate, 0xA110_C0DE);
                let d = inspect(&rendered, rate as f32);
                println!("{rate} {mood:?}: {d:?}");
            }
            let mut order = ALL.to_vec();
            order.extend_from_slice(&ALL);
            let wandered = wander(&order, 23.0, rate, 5);
            let d = inspect(&wandered, rate as f32);
            println!("{rate} wander: {d:?}");
        }
    }

    #[test]
    #[ignore = "a measurement, printed; run by hand"]
    fn measure_the_cost() {
        let rate = 44_100u32;
        let started = std::time::Instant::now();
        let mut total = 0usize;
        for &mood in &ALL {
            total += Composer::render(mood, 20.0, rate, 7).len() / 2;
        }
        let took = started.elapsed().as_secs_f64();
        let audio = total as f64 / rate as f64;
        println!(
            "composer: {audio:.0} s of music in {took:.2} s -- {:.1}x real time, {:.0} ns a frame",
            audio / took,
            took * 1e9 / total as f64
        );
    }
    /// How many recordings start or end away from zero -- a step the
    /// size of that sample when the voice starts or runs out.
    #[test]
    #[ignore = "a measurement, printed; run by hand"]
    fn measure_the_clip_edges() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("assets");
        let (mut files, mut starts, mut ends, mut worst) = (0, 0, 0, 0.0f32);
        for recording in super::super::recorded::RECORDINGS {
            for file in recording.files {
                let Some(bytes) = super::super::recorded::bytes(&assets, file) else { continue };
                let Ok(clip) = super::super::recorded::decode_recording(recording, &bytes, 44_100) else { continue };
                files += 1;
                let first = f32::from(clip.samples[0]).abs() / 32767.0;
                let last = f32::from(*clip.samples.last().unwrap_or(&0)).abs() / 32767.0;
                starts += usize::from(first > STEP);
                ends += usize::from(last > STEP);
                worst = worst.max(first).max(last);
            }
        }
        println!("clips: {files} files, {starts} start and {ends} end more than {STEP} from zero, worst {worst:.3}");
    }

    /// Writes what the owner can listen to, into `PRIMITIVE_AUDIO_EXPORT`
    /// (an absolute directory):
    ///
    /// * `music-before-underruns.wav` -- forty-five seconds of a storm
    ///   piece with the gaps the bench measured under load before the fix
    ///   (44 a minute, 5 to 25 ms each) cut into it, the way a late
    ///   callback cuts them: the device plays nothing, and the music
    ///   resumes where it was. A simulation of the delivery, not a
    ///   recording of the speaker.
    /// * `music-after.wav` -- the same forty-five seconds, as the ring
    ///   delivers them now.
    /// * `pileup-before-softclip.wav` / `pileup-after-limiter.wav` --
    ///   thunder, rain, a fire and a stone being broken, all at once and
    ///   too loud, through the curve that was there and the limiter that
    ///   replaced it.
    #[test]
    #[ignore = "writes files for a person to listen to; run by hand"]
    fn export_before_and_after() {
        let Ok(dir) = std::env::var("PRIMITIVE_AUDIO_EXPORT") else {
            println!("PRIMITIVE_AUDIO_EXPORT is not set; nothing written");
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("cannot make the directory");
        let rate = 44_100u32;
        let write = |name: &str, stereo: &[f32]| {
            let spec = hound::WavSpec { channels: 2, sample_rate: rate, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
            let path = dir.join(name);
            let mut writer = hound::WavWriter::create(&path, spec).expect("cannot write");
            for s in stereo {
                writer.write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).expect("cannot write");
            }
            writer.finalize().expect("cannot finish");
            println!("wrote {}", path.display());
        };

        // The music, louder than the game plays it (the music slider's
        // top), so a gap is not lost under the volume knob.
        let music: Vec<f32> = Composer::render(Mood::Storm, 45.0, rate, 0x5_7012).iter().map(|s| s * 3.0).collect();
        write("music-after.wav", &music);
        let mut rng = super::super::clip::Rng::new(44);
        let mut gapped = Vec::with_capacity(music.len() + rate as usize * 2);
        let gaps_per_frame = 44.0 / 60.0 / rate as f32;
        for frame in music.chunks_exact(2) {
            if rng.chance(gaps_per_frame) {
                let gap = (rng.range(0.005, 0.025) * rate as f32) as usize;
                gapped.extend(std::iter::repeat_n(0.0, gap * 2));
            }
            gapped.extend_from_slice(frame);
        }
        write("music-before-underruns.wav", &gapped);

        // The pile-up.
        use super::super::bank::{Impact, Material, Sfx};
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("assets");
        let bank = super::super::Bank::new(rate);
        bank.load_recordings(&assets);
        let mut pick = super::super::clip::Rng::new(5);
        let layers: Vec<(std::sync::Arc<super::super::clip::Clip>, f32)> = [
            (Sfx::Thunder, 1.6),
            (Sfx::Rain, 1.2),
            (Sfx::FireCrackle, 1.2),
            (Sfx::Material(Impact::Break, Material::Stone), 1.5),
        ]
        .iter()
        .filter_map(|(sfx, gain)| bank.pick(*sfx, &mut pick).map(|clip| (clip, *gain)))
        .collect();
        let length = layers.iter().map(|(c, _)| c.samples.len()).max().unwrap_or(0).min(rate as usize * 6);
        let dry: Vec<f32> = (0..length)
            .map(|n| {
                layers
                    .iter()
                    .map(|(clip, gain)| f32::from(clip.samples.get(n).copied().unwrap_or(0)) / 32767.0 * gain)
                    .sum()
            })
            .collect();
        // The curve that was in the mixer, exactly.
        let soft_clip = |x: f32| {
            let x = x.clamp(-3.0, 3.0);
            x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
        };
        let before: Vec<f32> = dry.iter().flat_map(|x| [soft_clip(*x), soft_clip(*x)]).collect();
        let mut limiter = super::super::mixer::Limiter::new(rate as f32);
        let after: Vec<f32> = dry.iter().flat_map(|x| { let (l, r) = limiter.run(*x, *x); [l, r] }).collect();
        let peak = dry.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        println!("pile-up: {} layers, dry peak {peak:.2}", layers.len());
        write("pileup-before-softclip.wav", &before);
        write("pileup-after-limiter.wav", &after);
    }

    /// The real default output device, the real mixer and composer, for
    /// `PRIMITIVE_AUDIO_BENCH_SECONDS` (30), with
    /// `PRIMITIVE_AUDIO_BENCH_LOAD` busy threads (0) beside it. Writes
    /// silence to the speaker after mixing, so nothing is heard; prints
    /// underruns (after the first two seconds, which are the device
    /// starting), silence lost, the heaviest callback and the callback
    /// thread's priority.
    ///
    /// `PRIMITIVE_AUDIO_BENCH_OLD=1` is the "before": the composer called
    /// a sample at a time inside the callback, and the callback's thread
    /// left where cpal leaves it -- the two things this change took away,
    /// put back, so that both sides of the comparison are one binary on
    /// one machine. `_RAISE=0/1` and `_DRIVER_BUFFER=0/1` (the latter
    /// asking for 40 ms instead) take the parts one at a time.
    #[test]
    #[ignore = "opens the sound card; run by hand"]
    fn the_device_on_this_machine() {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
        use std::sync::Arc;

        let env = |name: &str, default: u64| {
            std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
        };
        let seconds = env("PRIMITIVE_AUDIO_BENCH_SECONDS", 30);
        let load = env("PRIMITIVE_AUDIO_BENCH_LOAD", 0);
        let old = env("PRIMITIVE_AUDIO_BENCH_OLD", 0) == 1;
        // The three parts of "old", one at a time: `_RAISE=0/1` and
        // `_DRIVER_BUFFER=0/1` override the thread and the buffer.
        let raise = env("PRIMITIVE_AUDIO_BENCH_RAISE", u64::from(!old)) == 1;
        let driver_buffer = env("PRIMITIVE_AUDIO_BENCH_DRIVER_BUFFER", 1) == 1;

        let host = cpal::default_host();
        let device = host.default_output_device().expect("no output device");
        let name = device.name().unwrap_or_default();
        let supported = device.default_output_config().expect("no output config");
        let sample_format = supported.sample_format();
        // Forty milliseconds was the buffer tried and rejected -- see
        // `open_stream`. Kept here so that the measurement can be made
        // again.
        let config = if driver_buffer {
            supported.config()
        } else {
            let mut config = supported.config();
            config.buffer_size = cpal::BufferSize::Fixed(config.sample_rate.0 / 25);
            config
        };
        let rate = config.sample_rate.0;
        let channels = config.channels as usize;

        let shared = Arc::new(super::super::mixer::Shared::new(Arc::new(super::super::Bank::new(rate))));
        // The old way's music is the composer in the hook below, so the
        // mixer's own is turned off for it.
        shared.set_volumes(1.0, 1.0, if old { 0.0 } else { 1.0 });
        shared.set_mood(Mood::Day);
        let mixer = super::super::mixer::Mixer::new(shared.clone(), rate as f32, 1);

        let priority = Arc::new(AtomicI32::new(i32::MIN));
        let seen = priority.clone();
        let mut composer = old.then(|| {
            let mut composer = Composer::new(rate as f32, 1);
            composer.set_mood(Mood::Day);
            composer
        });
        let mut first = true;
        let stream = super::super::open_stream(&device, &config, sample_format, mixer, raise, move |data| {
            if first {
                first = false;
                #[cfg(windows)]
                seen.store(super::super::priority::current(), Ordering::Relaxed);
            }
            if let Some(composer) = composer.as_mut() {
                for frame in data.chunks_mut(channels) {
                    let (l, r) = composer.next();
                    frame[0] += l;
                    if channels > 1 {
                        frame[1] += r;
                    }
                }
            }
            data.fill(0.0);
        })
        .expect("no stream");
        stream.play().expect("no play");

        std::thread::sleep(std::time::Duration::from_secs(2));
        let underruns_then = shared.underruns.load(Ordering::Relaxed);
        let lost_then = shared.lost_ms.load(Ordering::Relaxed);

        let stop = Arc::new(AtomicBool::new(false));
        let burners: Vec<_> = (0..load)
            .map(|_| {
                let stop = stop.clone();
                std::thread::spawn(move || {
                    let mut x = 1u64;
                    while !stop.load(Ordering::Relaxed) {
                        for _ in 0..10_000 {
                            x = std::hint::black_box(x.wrapping_mul(6364136223846793005).wrapping_add(1));
                        }
                    }
                })
            })
            .collect();
        std::thread::sleep(std::time::Duration::from_secs(seconds));
        stop.store(true, Ordering::Relaxed);
        for burner in burners {
            let _ = burner.join();
        }
        drop(stream);

        let underruns = shared.underruns.load(Ordering::Relaxed) - underruns_then;
        let lost = shared.lost_ms.load(Ordering::Relaxed) - lost_then;
        println!(
            "[bench] {name} {rate} Hz {:?}, {} {}, {seconds} s, load {load}: \
             {underruns} underruns ({:.1}/min), {lost} ms lost, heaviest callback {}% of its period, \
             music starved {} frames, callback thread priority {}",
            config.buffer_size,
            if cfg!(debug_assertions) { "debug" } else { "release" },
            if old { "OLD" } else { "new" },
            underruns as f64 * 60.0 / seconds as f64,
            shared.heaviest.load(Ordering::Relaxed),
            shared.music_starved.load(Ordering::Relaxed),
            priority.load(Ordering::Relaxed),
        );
    }
}
