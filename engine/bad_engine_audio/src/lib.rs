//! Bad Engine's sound: a device, a mixer in front of it, and a composer
//! that writes music while it plays.
//!
//! Like a renderer it is a device and a pipeline in front of it; unlike
//! one it has almost no state, because a sound is a thing that happens
//! rather than a thing that is.
//!
//! | module     | what it owns                                            |
//! |------------|---------------------------------------------------------|
//! | `clip`     | a decoded sound, and the random numbers that pick one   |
//! | `vorbis`   | an Ogg Vorbis file becoming a clip                      |
//! | `wav`      | WAV in (a replacement) and out (for listening)          |
//! | `music`    | the composer, which writes as it plays, from a game's book |
//! | `ahead`    | the composer's own thread, a second and a half ahead    |
//! | `mixer`    | the audio thread: voices, panning, the master bus       |
//! | `watch`    | noticing that the device ran dry                        |
//! | `priority` | asking the system to run the sound before a compiler    |
//! | `glitch`   | measuring clicks, clipping and gaps in rendered sound   |
//!
//! ## What a game brings, and what it keeps
//!
//! **Every sound is the game's.** Which recording plays for which event,
//! at what level, from where, and what the music is made of -- its
//! phrases and its moods, handed over as a [`music::MotifBook`] -- belong
//! to the game, and so does the decision of what is heard when. What is
//! here is how a clip reaches a speaker: a [`Speaker`] the game hands a
//! clip, a gain, a pan and a pitch ([`mixer::Start`]), placed with
//! [`placement`] against the ears it was last told about.
//!
//! ## Two threads, and the line between them
//!
//! The game thread decides *what* is heard and *from where*; the audio
//! thread decides what the speaker does about it. They share atomics and
//! one small queue, and nothing else. See `mixer` for why that boundary
//! is drawn exactly where it is.
//!
//! ## Failure is silence
//!
//! A machine with no sound card, a device that disappears when a headset
//! is unplugged, a driver that refuses the format -- all of them produce
//! one line on the console and a game that runs. [`Speaker::silent`] is a
//! real, working object whose methods do nothing, so there is no
//! `Option<Speaker>` threaded through a frame loop and no way to forget
//! to check it.

pub mod ahead;
pub mod clip;
pub mod glitch;
pub mod mixer;
pub mod music;
pub mod priority;
pub mod vorbis;
pub mod watch;
pub mod wav;

/// This crate's fingerprint, as compiled into whoever links it: a hash of
/// its own source, features, target and compiler, worked out by the build
/// script every Bad Engine crate shares (`bad_engine_core/abi_stamp.rs`).
/// A game folds it into the number its native mods are checked against,
/// because a layout that moved in here moves under a mod too.
pub const FINGERPRINT: u64 = match u64::from_str_radix(env!("BAD_ENGINE_ABI_FINGERPRINT"), 16) {
    Ok(number) => number,
    Err(_) => panic!("the build script writes sixteen hex digits"),
};

/// The device crate this one is built against, for a game's own bench of
/// the real sound card (its `the_device_on_this_machine`): the same `cpal`
/// with the same per-platform features, so the bench opens the device the
/// game does, and a game names no audio crate of its own.
pub use cpal;

use std::sync::atomic::Ordering;
use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use glam::Vec3;

use clip::Rng;
use mixer::{Mixer, Shared, Start};
use music::MotifBook;

/// The default output device, found and asked for its format, and not yet
/// playing anything.
///
/// **Two steps rather than one `open`**, because a game has work to do
/// between them that needs the rate: a bank of clips is resampled for the
/// device once, on the way in, and never on the way to the speaker -- so
/// the bank is made for this rate before [`Device::start`] puts the mixer
/// on it.
pub struct Device {
    device: cpal::Device,
    config: cpal::StreamConfig,
    sample_format: cpal::SampleFormat,
    /// What the device will run at.
    pub sample_rate: u32,
    pub channels: u16,
    /// What the device is called -- how somebody with two sound cards finds
    /// out which one the game took.
    pub name: String,
}

impl Device {
    /// The system's default output and the format it prefers, or why
    /// there is none.
    pub fn default_output() -> Result<Device, String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "no output device".to_string())?;
        let name = device.name().unwrap_or_else(|_| "unnamed".to_string());
        let supported = device
            .default_output_config()
            .map_err(|e| format!("no usable output format: {e}"))?;
        let sample_format = supported.sample_format();
        let config = supported.config();
        Ok(Device {
            sample_rate: config.sample_rate.0,
            channels: config.channels,
            device,
            config,
            sample_format,
            name,
        })
    }

    /// Starts the mixer on the device, and the composer for `music` on its
    /// own thread, and lets the speaker go.
    pub fn start(self, music: &'static MotifBook) -> Result<Speaker, String> {
        let rate = self.sample_rate;
        let channels = self.channels;
        let shared = Arc::new(Shared::new(music));
        // Seeded from the rate and the channel count rather than from
        // the clock: two runs on the same machine hear the same first
        // piece, which is what makes "the music did something odd"
        // reportable.
        let mixer = Mixer::new(shared.clone(), rate as f32, (rate as u64) << 4 | channels as u64);

        let stream = open_stream(&self.device, &self.config, self.sample_format, mixer, true, |_| {})?;

        stream
            .play()
            .map_err(|e| format!("could not start the output stream: {e}"))?;

        Ok(Speaker {
            shared: Some(shared),
            stream: Some(stream),
            sample_rate: rate,
            channels,
            device_name: self.name,
        })
    }
}

/// The sound, as a game sees it: where a clip is handed over and the
/// knobs on the way out.
///
/// Deliberately not `Clone`: the stream must be dropped exactly once, on
/// the thread that made it, and there is exactly one of these.
pub struct Speaker {
    /// `None` when there is no working device -- see the module note.
    shared: Option<Arc<Shared>>,
    /// Kept alive. Dropping it stops the device, and pausing it is how
    /// the game goes quiet in a pocket -- see [`Speaker::set_suspended`].
    stream: Option<cpal::Stream>,
    /// What the device ended up running at, for a debug overlay.
    pub sample_rate: u32,
    pub channels: u16,
    /// What the device is called. Printed once at startup, which is how
    /// somebody with two sound cards finds out which one the game took.
    pub device_name: String,
}

impl Speaker {
    /// A `Speaker` that does nothing, for a machine with no output.
    pub fn silent() -> Speaker {
        Speaker {
            shared: None,
            stream: None,
            sample_rate: 0,
            channels: 0,
            device_name: "none".to_string(),
        }
    }

    /// The activity has gone off the screen, or come back.
    ///
    /// ## Why sound needs telling at all
    ///
    /// Because nothing else tells it. On Android the frame loop blocks
    /// while there is no surface -- it has to, or the game burns a core
    /// in the player's pocket -- but the audio callback belongs to the
    /// system and goes on being called at its own rate. What it plays
    /// is the last state the mixer was left in, so the music and the
    /// world's weather carry on over the phone call the player answered,
    /// out of an app that is not on the screen. Two players called it
    /// "the game keeps playing in the background".
    ///
    /// ## Why both the flag and the stream
    ///
    /// The flag is the guarantee and the pause is the saving. Pausing
    /// the stream is what stops the device waking the CPU every few
    /// milliseconds, and it goes through `cpal` to a backend whose
    /// `pause` may be a no-op; the flag reaches the mixer, which is
    /// this crate's own code and cannot decline. A failure to pause is
    /// reported and otherwise survivable: a silent stream that still
    /// runs costs battery, and a game that shouted over a call costs a
    /// player.
    pub fn set_suspended(&self, suspended: bool) {
        let Some(shared) = &self.shared else {
            return;
        };
        shared.set_suspended(suspended);
        // One line, because this is a thing that happens on a device
        // and nowhere else: whether the sound really stopped when the
        // player took a call is a question answered by `adb logcat`,
        // and an unanswerable question is how it came to be wrong in
        // the first place.
        println!(
            "[sound] {} the activity leaving the screen",
            if suspended { "quiet for" } else { "back after" }
        );
        let Some(stream) = &self.stream else {
            return;
        };
        // Two error types for one question, so each is turned into a
        // sentence where it is known and only the sentence travels.
        let trouble = if suspended {
            stream.pause().err().map(|e| e.to_string())
        } else {
            stream.play().err().map(|e| e.to_string())
        };
        if let Some(e) = trouble {
            eprintln!(
                "sound could not be {}: {e}",
                if suspended { "paused" } else { "resumed" }
            );
        }
    }

    /// Is anything actually going to come out?
    pub fn is_running(&self) -> bool {
        self.shared.is_some()
    }

    /// Where the ears are. Called once a frame from the camera.
    pub fn set_listener(&self, position: glam::DVec3, right: Vec3) {
        if let Some(shared) = &self.shared {
            shared.set_listener(position, right);
        }
    }

    /// Where the ears were last put, and which way is right -- `None` from
    /// a silent speaker, which has nowhere to keep them.
    pub fn listener(&self) -> Option<(glam::DVec3, Vec3)> {
        self.shared.as_ref().map(|shared| shared.listener())
    }

    /// The three buses, as fractions: everything, the effects under it,
    /// and the music under it.
    pub fn set_volumes(&self, master: f32, sfx: f32, music: f32) {
        if let Some(shared) = &self.shared {
            shared.set_volumes(master, sfx, music);
        }
    }

    /// Whether the listener's head is under water, which muffles
    /// everything coming from the world.
    pub fn set_submerged(&self, submerged: bool) {
        if let Some(shared) = &self.shared {
            shared.set_submerged(submerged);
        }
    }

    /// What the music should be about, as an index into the book's moods.
    /// Cheap to call every frame.
    pub fn set_mood(&self, mood: usize) {
        if let Some(shared) = &self.shared {
            shared.set_mood(mood);
        }
    }

    /// A fresh generator for picking one of a sound's variants and
    /// jittering it -- a counter rather than a shared generator, because
    /// the game thread must not take a lock to make a footstep. `None`
    /// from a silent speaker: nothing is going to play, so nothing need
    /// be picked.
    pub fn pick_rng(&self) -> Option<Rng> {
        self.shared.as_ref().map(|shared| shared.pick_rng())
    }

    /// Hands a sound to the audio thread, already placed. Nothing, from a
    /// silent speaker.
    pub fn push(&self, start: Start) {
        if let Some(shared) = &self.shared {
            shared.push(start);
        }
    }

    /// One line for a debug panel: what the game is playing through,
    /// and whether anything has been lost on the way.
    ///
    /// A dropped count above zero means the device stopped answering --
    /// which a player experiences as the sound simply going away, and
    /// which is otherwise invisible. It is the whole reason the counter
    /// exists.
    pub fn status(&self) -> String {
        let Some(shared) = self.shared.as_ref() else {
            return "silent".to_string();
        };
        let dropped = shared.dropped.load(Ordering::Relaxed);
        let underruns = shared.underruns.load(Ordering::Relaxed);
        let starved = shared.music_starved.load(Ordering::Relaxed);
        let mut line = format!("{} {} Hz x{}", self.device_name, self.sample_rate, self.channels);
        if dropped > 0 {
            line += &format!("   {dropped} dropped");
        }
        // **The two counts a player's crackle shows up in**, and the only
        // two: the device ran dry (a late callback), or the music did (a
        // late composer). Both zero and still crackling is something
        // after the game -- a driver, a Bluetooth link.
        if underruns > 0 {
            line += &format!(
                "   {underruns} underruns ({} ms)",
                shared.lost_ms.load(Ordering::Relaxed)
            );
        }
        if starved > 0 {
            line += &format!("   music starved {} ms", starved * 1000 / u64::from(self.sample_rate.max(1)));
        }
        line += &format!("   cb {}%", shared.heaviest.load(Ordering::Relaxed));
        line
    }
}

/// How loud a sound at `offset` from the ears is, and where it sits
/// between the speakers.
///
/// **Full volume within [`NEAR`], falling as one over distance past it,
/// and gone at [`HEARING`].** Inverse distance rather than inverse square:
/// the square law is right for a point in a free field and wrong for a
/// game, where it makes a pick four blocks away as quiet as one through a
/// wall and leaves the world silent past eight. The linear taper on top
/// takes the last of it to zero at the edge instead of cutting off a
/// sound that is still audible, which is a click nobody can explain.
///
/// **Pan never reaches the end.** A sound exactly to the right is 80%
/// right, because a real one still reaches the far ear, and a hard-panned
/// footstep in headphones is a sound inside the head. And a sound at the
/// ears -- the block being dug, a step -- is centred, faded in over the
/// first block and a half, so digging straight down does not flick
/// between the speakers with every wobble of the camera.
pub fn placement(offset: Vec3, right: Vec3) -> (f32, f32) {
    let distance = offset.length();
    if distance >= HEARING {
        return (0.0, 0.0);
    }
    let falloff = NEAR / distance.max(NEAR);
    let taper = 1.0 - distance / HEARING;
    let gain = falloff * taper;
    let pan = if distance > 1e-3 {
        let side = offset.dot(right.normalize_or_zero()) / distance;
        side * 0.8 * (distance / 1.5).min(1.0)
    } else {
        0.0
    };
    (gain, pan.clamp(-1.0, 1.0))
}

/// Builds the device stream around a mixer, in whichever sample format
/// the device speaks.
///
/// `raise` lifts the callback's thread on its first call -- see
/// `priority` for the cpal bug that makes that the game's job, and for
/// what it was worth -- and `after` sees every buffer once it is mixed:
/// nothing in a game; a bench of the real device uses it to keep the
/// speaker silent.
///
/// **The buffer is the driver's own.** Asking WASAPI for forty
/// milliseconds instead of its default (about twenty-two) was tried as a
/// fix for the same crackle and measured beside the others, under a load
/// on every core: 14 underruns a minute with it, 12 without -- nothing,
/// against none at all once the thread was raised. A larger buffer only
/// moves the line a starved thread has to cross, and adds its length to
/// every footstep's latency; a raised thread is not starved.
pub fn open_stream(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    sample_format: cpal::SampleFormat,
    mut mixer: Mixer,
    raise: bool,
    mut after: impl FnMut(&mut [f32]) + Send + 'static,
) -> Result<cpal::Stream, String> {
    let channels = config.channels as usize;
    let mut first = true;
    let mut callback = move |data: &mut [f32]| {
        if first {
            // Once, so it is not a cost any later callback pays.
            first = false;
            if raise {
                priority::raise_for_device();
            }
        }
        mixer.fill(data, channels);
        after(data);
    };
    let on_error = |e| eprintln!("sound device error: {e}");
    // The scratch buffer for the formats that are not `f32`. Sized
    // on the first callback and never again -- the device asks for
    // the same length every time.
    let mut scratch: Vec<f32> = Vec::new();
    let built = match sample_format {
        cpal::SampleFormat::F32 => {
            device.build_output_stream(config, move |data: &mut [f32], _| callback(data), on_error, None)
        }
        cpal::SampleFormat::I16 => device.build_output_stream(
            config,
            move |data: &mut [i16], _| {
                scratch.resize(data.len(), 0.0);
                callback(&mut scratch);
                for (out, sample) in data.iter_mut().zip(&scratch) {
                    *out = (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                }
            },
            on_error,
            None,
        ),
        cpal::SampleFormat::U16 => device.build_output_stream(
            config,
            move |data: &mut [u16], _| {
                scratch.resize(data.len(), 0.0);
                callback(&mut scratch);
                for (out, sample) in data.iter_mut().zip(&scratch) {
                    // Unsigned is signed with the zero point moved
                    // to the middle of the range.
                    let signed = (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i32;
                    *out = (signed + i16::MAX as i32 + 1) as u16;
                }
            },
            on_error,
            None,
        ),
        other => return Err(format!("unsupported sample format {other:?}")),
    };
    built.map_err(|e| format!("could not open the output stream: {e}"))
}

/// Within this many blocks a sound is at its full level.
pub const NEAR: f32 = 3.0;

/// Past this many blocks nothing is heard: a fire at the edge of a
/// clearing, not one across the valley.
pub const HEARING: f32 = 40.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_further_away_is_never_louder() {
        let right = Vec3::X;
        let mut previous = f32::MAX;
        for step in 0..100 {
            let distance = step as f32 * 0.5;
            let (gain, _) = placement(Vec3::new(0.3, 0.1, distance), right);
            assert!(gain <= previous + 1e-6, "{distance} blocks was louder than the step before");
            previous = gain;
        }
    }

    #[test]
    fn a_sound_close_by_is_at_full_level_and_one_past_hearing_is_silent() {
        let (near, _) = placement(Vec3::new(0.0, -1.0, 1.0), Vec3::X);
        assert!(near > 0.9, "a block at the feet played at {near}");
        assert_eq!(placement(Vec3::new(0.0, 0.0, HEARING + 1.0), Vec3::X).0, 0.0);
    }

    #[test]
    fn a_sound_on_the_left_is_heard_on_the_left_but_never_only_there() {
        let right = Vec3::new(0.0, 0.0, 1.0);
        let (_, left) = placement(-right * 10.0, right);
        let (_, rightward) = placement(right * 10.0, right);
        assert!(left < -0.5 && left > -1.0, "left pan was {left}");
        assert!(rightward > 0.5 && rightward < 1.0, "right pan was {rightward}");
        let (_, ahead) = placement(Vec3::new(10.0, 0.0, 0.0), right);
        assert!(ahead.abs() < 1e-3, "straight ahead panned {ahead}");
    }

    #[test]
    fn the_block_being_dug_does_not_swing_between_the_speakers() {
        let (_, pan) = placement(Vec3::new(0.2, -0.5, 0.0), Vec3::X);
        assert!(pan.abs() < 0.15, "a block under the feet panned {pan}");
    }
}
