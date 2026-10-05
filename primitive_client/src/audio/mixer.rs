//! The mixer: what the audio thread does, and the only place the two
//! threads meet.
//!
//! ## The contract with the audio thread
//!
//! The device callback runs on a thread with a hard deadline -- a few
//! milliseconds, every few milliseconds, forever. Missing it is not slow
//! audio, it is a click, and a click is more noticeable than almost any
//! visual glitch. So the callback is allowed to do exactly three things:
//! arithmetic, reading atomics, and taking one lock that the other side
//! never holds for more than a memcpy.
//!
//! It is **not** allowed to allocate, to block, to call into the
//! operating system, or to touch anything that could be paged out. Every
//! shape in this file follows from that:
//!
//! * Voices are a fixed array, filled and emptied, never grown.
//! * A voice holds an `Arc<Clip>`, so the clip cannot be freed under it
//!   -- and the bank holds one too, so dropping the `Arc` on the audio
//!   thread never actually frees anything.
//! * The music is not composed here: it is copied out of a ring the
//!   composer's own thread keeps a second and a half ahead (see
//!   `ahead`, and the crackle it ended).
//! * Volumes and the underwater flag are atomics, read once per buffer.
//! * New sounds arrive through a queue guarded by a `Mutex` that the
//!   callback takes with `try_lock`. If the game thread happens to be
//!   holding it, the callback simply does not drain this buffer and the
//!   sound starts five milliseconds later. Nobody has ever heard that;
//!   everybody would hear the alternative.
//!
//! ## Where a sound gets placed
//!
//! Distance and direction are worked out on the **game** thread, in
//! [`super::Audio::play_at`], and arrive here as a gain and a pan. That
//! is not laziness about doppler or moving sources -- it is that every
//! clip in the bank is under a second long, and a source that does not
//! move over that time is a source that does not need tracking.
//! The recordings bent that a little -- a frog's croak is a second, a
//! gust or a roll of thunder a few -- and the long ones are exactly the
//! ones that are either unplaced or come from something that sits still. Music
//! and the interface are unplaced by definition.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use super::ahead::{self, Tap};
use super::bank::Bank;
use super::music::Mood;
use super::clip::{hermite, Clip, Rng};
use super::watch::Watch;

/// How many clips can sound at once.
///
/// Reached only by something pathological -- a chunk of gravel
/// collapsing next to a fire in a storm. Past it the quietest voice is
/// dropped, which is both the cheapest choice and the right one.
const MAX_VOICES: usize = 32;

/// Room for voices that have been stolen and are still fading out.
///
/// **A stolen voice used to be removed between one sample and the
/// next**, which is a step the size of whatever it was playing -- a click
/// at exactly the moment the most is going on. It is now given
/// [`STEAL_FADE`] to go, and needs somewhere to be while it does.
const STEAL_ROOM: usize = 8;

/// How long a stolen voice takes to go, in seconds.
const STEAL_FADE: f32 = 0.005;

/// The level nothing leaving the mixer exceeds.
///
/// Below full scale so that the `i16` and `u16` conversions and a
/// resampling device downstream have somewhere to put an overshoot.
const CEILING: f32 = 0.9;

/// How fast the limiter lets go once a peak has passed, in seconds.
///
/// Long enough that the gain does not follow the waveform -- a gain that
/// moves within a cycle is distortion by another name -- and short
/// enough that a thunderclap does not duck the next second of rain.
const LIMITER_RELEASE: f32 = 0.15;

/// How long the limiter holds its gain after a peak before letting go,
/// in seconds: longer than half a cycle of the lowest note anything here
/// plays. Without it the gain crept back up between two peaks of a bass
/// tone and was pulled down again at the next -- measured, 2.3% of
/// movement inside every cycle of a 110 Hz pile-up, which is the
/// waveshaping this replaced, done more slowly.
const LIMITER_HOLD: f32 = 0.025;

/// How many un-started sounds may pile up before new ones are dropped.
///
/// Only reachable if the device has stopped calling back at all, in
/// which case the game should carry on and lose the sounds rather than
/// grow a queue for the rest of the session.
const MAX_QUEUED: usize = 64;

/// Cutoff of the muffling filter applied while the player's head is
/// under water.
const SUBMERGED_CUTOFF: f32 = 620.0;

/// One sound waiting to start.
///
/// Positioning is already done -- see the module note -- so this is a
/// clip and three numbers.
pub struct Start {
    pub clip: Arc<Clip>,
    pub gain: f32,
    /// -1 hard left, 0 centre, 1 hard right.
    pub pan: f32,
    /// Playback rate multiplier. The cheapest variation there is, and
    /// the one the ear is least able to spot as a repeat.
    pub pitch: f32,
}

/// State both threads can see.
///
/// Everything here is either an atomic or a mutex the callback only ever
/// `try_lock`s. Volumes are stored as the bits of an `f32` because
/// `AtomicF32` does not exist and a lock for three numbers read once per
/// buffer would be absurd.
pub struct Shared {
    pub bank: Arc<Bank>,
    master: AtomicU32,
    sfx: AtomicU32,
    music: AtomicU32,
    submerged: AtomicBool,
    mood: AtomicU8,
    queue: Mutex<Vec<Start>>,
    /// Bumped on every sound played, and used as the seed that picks a
    /// variant. A counter rather than a shared generator, because the
    /// game thread must not take a lock to make a footstep.
    picks: AtomicU64,
    /// Listener position, as `f64` bits, and its right-hand vector, as `f32`
    /// bits. Atomics rather than a mutex for the same reason as the volumes:
    /// written once a frame, read on every positional sound.
    ///
    /// **The position is `f64`** because a sound is placed by subtracting it
    /// from where the sound is, and two `f32`s ten million blocks out are each
    /// a whole block off: a footstep a block to the left could be heard on the
    /// right.
    listener_at: [AtomicU64; 3],
    listener: [AtomicU32; 3],
    /// Whether the game is off the screen, and therefore whether the
    /// speaker should be saying anything.
    ///
    /// **Android does not stop an app's audio when it stops the app.**
    /// The activity is suspended, the frame loop blocks -- deliberately,
    /// so the phone does not burn a core in a pocket -- and the audio
    /// callback goes on being called by the system at its own rate,
    /// playing the last thing it was told to: the music carries on over
    /// the phone call the player just answered, and the rain of the
    /// world they left goes on raining behind their messages.
    ///
    /// Read by the mixer rather than acted on by stopping the stream
    /// alone, and both are done (see `Audio::set_suspended`). Pausing a
    /// `cpal` stream is the part that saves the battery; this flag is
    /// the part that cannot fail -- a backend whose `pause` is a
    /// no-op still goes quiet.
    suspended: AtomicBool,
    /// How many sounds were thrown away because the queue was full.
    /// Shown in the debug overlay; if it is ever non-zero, audio has
    /// stopped rather than got busy.
    pub dropped: AtomicU32,
    /// How many times the device ran dry because a callback was late,
    /// and for how many milliseconds in all -- see `watch` for why
    /// `dropped` could never see this, and for how it is noticed.
    pub underruns: AtomicU32,
    pub lost_ms: AtomicU32,
    /// The heaviest callback so far, in per cent of the time its own
    /// frames last. Past a hundred, the callback alone missed its
    /// deadline.
    pub heaviest: AtomicU32,
    /// Frames of music the callback wanted before the composer had
    /// written them -- see `ahead`.
    pub music_starved: AtomicU64,
}

#[inline]
fn store_f32(slot: &AtomicU32, value: f32) {
    slot.store(value.to_bits(), Ordering::Relaxed);
}

#[inline]
fn load_f32(slot: &AtomicU32) -> f32 {
    f32::from_bits(slot.load(Ordering::Relaxed))
}

impl Shared {
    pub fn new(bank: Arc<Bank>) -> Shared {
        Shared {
            bank,
            master: AtomicU32::new(1.0f32.to_bits()),
            sfx: AtomicU32::new(1.0f32.to_bits()),
            music: AtomicU32::new(1.0f32.to_bits()),
            submerged: AtomicBool::new(false),
            suspended: AtomicBool::new(false),
            mood: AtomicU8::new(mood_index(Mood::Menu)),
            queue: Mutex::new(Vec::with_capacity(MAX_QUEUED)),
            picks: AtomicU64::new(1),
            listener_at: Default::default(),
            listener: Default::default(),
            dropped: AtomicU32::new(0),
            underruns: AtomicU32::new(0),
            lost_ms: AtomicU32::new(0),
            heaviest: AtomicU32::new(0),
            music_starved: AtomicU64::new(0),
        }
    }

    /// Whether the game is off the screen. Read by the composer's thread,
    /// which has nothing to write for while nobody is listening.
    pub fn is_suspended(&self) -> bool {
        self.suspended.load(Ordering::Relaxed)
    }

    /// The mood the game last asked for.
    pub fn mood(&self) -> Mood {
        mood_of(self.mood.load(Ordering::Relaxed))
    }

    /// Tells the sound whether there is anybody to hear it.
    pub fn set_suspended(&self, suspended: bool) {
        self.suspended.store(suspended, Ordering::Relaxed);
    }

    pub fn set_volumes(&self, master: f32, sfx: f32, music: f32) {
        store_f32(&self.master, master.clamp(0.0, 1.0));
        store_f32(&self.sfx, sfx.clamp(0.0, 1.0));
        store_f32(&self.music, music.clamp(0.0, 1.0));
    }

    pub fn set_submerged(&self, submerged: bool) {
        self.submerged.store(submerged, Ordering::Relaxed);
    }

    pub fn set_mood(&self, mood: Mood) {
        self.mood.store(mood_index(mood), Ordering::Relaxed);
    }

    /// Where the ears are, and which way is right. The forward vector is
    /// not needed: panning only cares about the left-right axis, and
    /// front-back is not something two speakers can express anyway.
    pub fn set_listener(&self, position: glam::DVec3, right: glam::Vec3) {
        for (slot, value) in self.listener_at.iter().zip(position.to_array()) {
            slot.store(value.to_bits(), Ordering::Relaxed);
        }
        store_f32(&self.listener[0], right.x);
        store_f32(&self.listener[1], right.y);
        store_f32(&self.listener[2], right.z);
    }

    pub fn listener(&self) -> (glam::DVec3, glam::Vec3) {
        let at = |axis: usize| f64::from_bits(self.listener_at[axis].load(Ordering::Relaxed));
        (
            glam::DVec3::new(at(0), at(1), at(2)),
            glam::Vec3::new(
                load_f32(&self.listener[0]),
                load_f32(&self.listener[1]),
                load_f32(&self.listener[2]),
            ),
        )
    }

    /// A fresh generator for picking one of a sound's variants.
    pub fn pick_rng(&self) -> Rng {
        Rng::new(self.picks.fetch_add(1, Ordering::Relaxed))
    }

    /// Hands a sound to the audio thread.
    ///
    /// Silently drops it if the queue has backed up -- see [`MAX_QUEUED`].
    pub fn push(&self, start: Start) {
        let Ok(mut queue) = self.queue.lock() else {
            // Poisoned means the audio thread panicked while holding it,
            // which it cannot -- there is no `unwrap` inside the lock.
            // If it somehow happens, losing sounds is the right failure.
            return;
        };
        if queue.len() >= MAX_QUEUED {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        }
        queue.push(start);
    }
}

/// A mood as one byte, because that is what an atomic can hold and the
/// game thread and the audio thread do not share anything bigger.
///
/// The two functions are each other's inverse and
/// `every_mood_survives_the_trip_to_the_audio_thread` says so: a mood
/// added to one and forgotten in the other would arrive as the menu's
/// music, which is the sort of thing that gets shipped.
fn mood_index(mood: Mood) -> u8 {
    match mood {
        Mood::Menu => 0,
        Mood::Day => 1,
        Mood::Night => 2,
        Mood::Cave => 3,
        Mood::Rain => 4,
        Mood::Peril => 5,
        Mood::Storm => 6,
        Mood::Sea => 7,
        Mood::Forest => 8,
        Mood::Hearth => 9,
    }
}

fn mood_of(index: u8) -> Mood {
    match index {
        1 => Mood::Day,
        2 => Mood::Night,
        3 => Mood::Cave,
        4 => Mood::Rain,
        5 => Mood::Peril,
        6 => Mood::Storm,
        7 => Mood::Sea,
        8 => Mood::Forest,
        9 => Mood::Hearth,
        _ => Mood::Menu,
    }
}

/// One clip being played.
struct Voice {
    clip: Arc<Clip>,
    /// Fractional read position, so pitch can be anything rather than a
    /// whole number of samples per step.
    at: f64,
    step: f64,
    left: f32,
    right: f32,
    /// Where a stolen voice's fade has got to, and how fast it falls --
    /// zero for a voice nobody has stolen. See [`STEAL_ROOM`].
    level: f32,
    fall: f32,
}

impl Voice {
    /// One sample, or `None` when it has run out.
    ///
    /// **Four-point Hermite rather than linear.** Every pitch here is
    /// jittered by a few per cent, so every voice is resampled on the way
    /// out and the interpolation is heard on all of them. A straight line
    /// between two samples is a filter with a lumpy top end and images of
    /// the treble folded back under it -- grit on a fire's crackle, a
    /// faint hiss on rain. The cubic through four samples costs a few
    /// multiplies more and puts those images well below the line's.
    #[inline]
    fn next(&mut self) -> Option<(f32, f32)> {
        let index = self.at as usize;
        let samples = &self.clip.samples;
        if index + 1 >= samples.len() {
            return None;
        }
        if self.fall > 0.0 {
            self.level -= self.fall;
            if self.level <= 0.0 {
                return None;
            }
        }
        let frac = (self.at - index as f64) as f32;
        let sample = hermite(samples, index, frac) * (self.level / i16::MAX as f32);
        self.at += self.step;
        Some((sample * self.left, sample * self.right))
    }

    /// How loud this voice is overall, for the stealing rule.
    #[inline]
    fn loudness(&self) -> f32 {
        self.left.max(self.right) * self.level
    }
}

/// A peak limiter on everything leaving the mixer.
///
/// ## Why not the curve that was here
///
/// The sum used to go through a soft clipper -- a Pade `tanh`, chosen
/// because a hard `clamp` made a fire beside a gravel collapse buzz. It
/// did not buzz; it bent *everything*. A curve that keeps loud material
/// inside the rails has to start bending well below them, and that one
/// took 7% off a sample at half scale: a footstep over rain over the
/// music was being distorted at levels nowhere near full, which is the
/// rasp the owner heard under the clicks. A waveshaper is distortion by
/// construction; the only question is how much.
///
/// A limiter turns the *gain* down instead, and a gain that moves
/// slowly is not heard as anything but "quieter for a moment". It is
/// exactly linear until a peak would pass [`CEILING`], drops at once to
/// keep that peak under it, holds for [`LIMITER_HOLD`] and recovers over
/// [`LIMITER_RELEASE`].
/// Without look-ahead the first peak of a pile-up is flattened for one
/// half-cycle, which is the price of adding no latency; everything after
/// it is clean.
pub(crate) struct Limiter {
    gain: f32,
    recover: f32,
    hold: u32,
    held: u32,
}

impl Limiter {
    pub(crate) fn new(rate: f32) -> Limiter {
        Limiter {
            gain: 1.0,
            recover: 1.0 - (-1.0 / (LIMITER_RELEASE * rate)).exp(),
            hold: (LIMITER_HOLD * rate) as u32,
            held: 0,
        }
    }

    #[inline]
    pub(crate) fn run(&mut self, left: f32, right: f32) -> (f32, f32) {
        let peak = left.abs().max(right.abs());
        let room = if peak > CEILING { CEILING / peak } else { 1.0 };
        if room < 1.0 && room < self.gain * 1.01 {
            // At or near the limit: a peak, which (re)starts the hold.
            self.gain = self.gain.min(room);
            self.held = self.hold;
        } else if self.held > 0 {
            self.held -= 1;
        } else {
            self.gain += (room - self.gain) * self.recover;
        }
        // The clamp is for a NaN or an infinity, which the gain above
        // cannot fix and a speaker must not be handed.
        let left = (left * self.gain).clamp(-CEILING, CEILING);
        let right = (right * self.gain).clamp(-CEILING, CEILING);
        (left, right)
    }
}

/// Everything the callback owns.
pub struct Mixer {
    shared: Arc<Shared>,
    voices: Vec<Voice>,
    /// The composer's output, written ahead on its own thread -- see
    /// `ahead` for why it is not composed here any more.
    music: Tap,
    limiter: Limiter,
    watch: Watch,
    /// The two buses' gains as the last buffer ended. A slider moved
    /// between buffers is ramped across the next one rather than
    /// stepped -- a step in gain on a sounding signal is a click.
    sfx_was: f32,
    music_was: f32,
    /// State of the underwater filter, per channel, and how much of it
    /// is currently mixed in. Ramped rather than switched: a filter that
    /// appears between one buffer and the next is a click.
    low_left: f32,
    low_right: f32,
    submerged: f32,
    /// One-pole coefficient for [`SUBMERGED_CUTOFF`] at this rate.
    alpha: f32,
    rate: f32,
}

impl Mixer {
    pub fn new(shared: Arc<Shared>, rate: f32, seed: u64) -> Mixer {
        let dt = 1.0 / rate;
        let rc = 1.0 / (std::f32::consts::TAU * SUBMERGED_CUTOFF);
        Mixer {
            shared: shared.clone(),
            voices: Vec::with_capacity(MAX_VOICES + STEAL_ROOM),
            music: ahead::start(shared.clone(), rate, seed),
            limiter: Limiter::new(rate),
            watch: Watch::new(rate),
            sfx_was: 0.0,
            music_was: 0.0,
            low_left: 0.0,
            low_right: 0.0,
            submerged: 0.0,
            alpha: dt / (rc + dt),
            rate,
        }
    }

    /// Fills one buffer of interleaved frames.
    ///
    /// `channels` is whatever the device asked for: mono gets the sum,
    /// stereo gets the two sides, and anything with more channels gets
    /// the stereo pair in the first two and silence in the rest --
    /// which is wrong for a 5.1 setup and right for the far more common
    /// case of a device that reports four channels and uses two.
    pub fn fill(&mut self, out: &mut [f32], channels: usize) {
        let channels = channels.max(1);
        let frames = out.len() / channels;
        self.watch.arrive(Instant::now(), frames);
        self.mix(out, channels);
        self.watch.leave(Instant::now(), frames);
        // Published once a buffer, for the F3 line.
        let shared = &self.shared;
        shared.underruns.store(self.watch.underruns, Ordering::Relaxed);
        shared.lost_ms.store((self.watch.lost * 1000.0) as u32, Ordering::Relaxed);
        shared.heaviest.store((self.watch.heaviest * 100.0) as u32, Ordering::Relaxed);
        shared.music_starved.store(self.music.starved, Ordering::Relaxed);
    }

    fn mix(&mut self, out: &mut [f32], channels: usize) {
        // **Silence while the game is not on the screen**, and silence
        // written out rather than merely not added: the buffer handed
        // to a callback is whatever was last in that memory, so a
        // mixer that returned without touching it would hand the
        // speaker a repeating fragment of the last frame of music --
        // which is worse than the music it was meant to stop.
        //
        // Nothing is advanced, so what was playing is still exactly
        // where it was when the player took the call.
        if self.shared.suspended.load(Ordering::Relaxed) {
            out.fill(0.0);
            // Silence on purpose is not the device running dry, and a
            // stream paused under the flag stops calling altogether.
            self.watch.restart();
            return;
        }
        self.drain_queue();

        let master = load_f32(&self.shared.master);
        let sfx_gain = load_f32(&self.shared.sfx) * master;
        let music_gain = load_f32(&self.shared.music) * master;
        let submerged_target = if self.shared.submerged.load(Ordering::Relaxed) {
            1.0
        } else {
            0.0
        };
        // A quarter of a second from dry to fully muffled, which is
        // about how long going under actually takes.
        let ramp = 4.0 / self.rate;

        // **The music is not read while it is turned off**, so the piece
        // waits where it was, as it did when the composer ran here and
        // was simply not called. The composer's thread finds the ring
        // full and sleeps.
        let music_on = music_gain > 0.0001 || self.music_was > 0.0001;
        let frames = (out.len() / channels).max(1) as f32;
        let sfx_slope = (sfx_gain - self.sfx_was) / frames;
        let music_slope = (music_gain - self.music_was) / frames;
        let (mut sfx, mut music) = (self.sfx_was, self.music_was);

        for frame in out.chunks_mut(channels) {
            sfx += sfx_slope;
            music += music_slope;
            let (mut left, mut right) = self.voice_frame();
            left *= sfx;
            right *= sfx;

            // Only the sound effects are muffled. Music is not coming
            // from the world, so putting it under water with everything
            // else would be a filter on the soundtrack of a film.
            //
            // The filter runs whether or not it is heard, so that going
            // under starts it from the sound of now rather than from
            // whatever it held the last time the player swam -- a stale
            // state faded in is a thump.
            self.submerged += (submerged_target - self.submerged).clamp(-ramp, ramp);
            self.low_left += self.alpha * (left - self.low_left);
            self.low_right += self.alpha * (right - self.low_right);
            if self.submerged > 0.0001 {
                left += (self.low_left - left) * self.submerged;
                right += (self.low_right - right) * self.submerged;
            }

            if music_on {
                let (music_left, music_right) = self.music.next();
                left += music_left * music;
                right += music_right * music;
            }

            let (left, right) = self.limiter.run(left, right);

            match channels {
                1 => frame[0] = (left + right) * 0.5,
                _ => {
                    frame[0] = left;
                    frame[1] = right;
                    for extra in &mut frame[2..] {
                        *extra = 0.0;
                    }
                }
            }
        }
        self.sfx_was = sfx_gain;
        self.music_was = music_gain;
    }

    /// Sums every active voice and retires the ones that have finished.
    #[inline]
    fn voice_frame(&mut self) -> (f32, f32) {
        let mut left = 0.0;
        let mut right = 0.0;
        let mut i = 0;
        while i < self.voices.len() {
            match self.voices[i].next() {
                Some((l, r)) => {
                    left += l;
                    right += r;
                    i += 1;
                }
                None => {
                    // `swap_remove`: order does not matter and this does
                    // not shift the tail. No allocation either way.
                    self.voices.swap_remove(i);
                }
            }
        }
        (left, right)
    }

    /// Takes whatever the game thread has queued, if it can get the lock.
    fn drain_queue(&mut self) {
        let Ok(mut queue) = self.shared.queue.try_lock() else {
            return;
        };
        let fall = 1.0 / (STEAL_FADE * self.rate).max(1.0);
        for start in queue.drain(..) {
            let sounding = self.voices.iter().filter(|v| v.fall == 0.0).count();
            if sounding >= MAX_VOICES {
                // Steal the quietest, which is the one whose loss is
                // least likely to be noticed. If the new sound is
                // quieter than everything already playing, it is the one
                // that gets dropped.
                let (quietest, loudness) = self
                    .voices
                    .iter()
                    .enumerate()
                    .filter(|(_, v)| v.fall == 0.0)
                    .fold((0, f32::MAX), |(at, min), (i, v)| {
                        let l = v.loudness();
                        if l < min {
                            (i, l)
                        } else {
                            (at, min)
                        }
                    });
                if loudness >= start.gain {
                    continue;
                }
                // Faded, not removed -- see `STEAL_ROOM`.
                self.voices[quietest].fall = fall;
            }
            if self.voices.len() >= MAX_VOICES + STEAL_ROOM {
                // Every spare slot is a voice still fading. Only a
                // queue of dozens of sounds in one buffer gets here, and
                // the newest of them is the one to lose.
                continue;
            }
            // Equal-power panning, as in the music: the cheap square-root
            // law, which is inaudibly different from the cosine one and
            // does not need two trigonometric calls per sound.
            let pan = start.pan.clamp(-1.0, 1.0);
            let step = (start.clip.sample_rate as f64 / self.rate as f64)
                * start.pitch.clamp(0.25, 4.0) as f64;
            self.voices.push(Voice {
                clip: start.clip,
                at: 0.0,
                step,
                left: start.gain * (0.5 - pan * 0.5).sqrt(),
                right: start.gain * (0.5 + pan * 0.5).sqrt(),
                level: 1.0,
                fall: 0.0,
            });
        }
    }
}

#[cfg(test)]
#[path = "mixer_tests.rs"]
mod tests;
