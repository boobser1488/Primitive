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
mod tests {
    use super::*;

    fn test_shared(rate: u32) -> Arc<Shared> {
        Arc::new(Shared::new(Arc::new(Bank::new(rate))))
    }

    /// A tenth of a second of noise to push through the mixer. Made here
    /// rather than picked from the bank: the bank is recordings now, and
    /// decoding four hundred of them to test panning is a slow way to get
    /// one clip.
    fn test_clip(rate: u32) -> Arc<Clip> {
        let mut rng = Rng::new(3);
        let samples = (0..rate as usize / 10).map(|_| (rng.bipolar() * 20_000.0) as i16).collect();
        Arc::new(Clip { samples, sample_rate: rate })
    }

    /// The mood crosses to the audio thread as one byte and comes back
    /// as an enum. A mood added to `mood_index` and forgotten in
    /// `mood_of` would not fail to build -- it would quietly play the
    /// menu's music in a thunderstorm.
    #[test]
    fn every_mood_survives_the_trip_to_the_audio_thread() {
        for mood in [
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
        ] {
            assert_eq!(mood_of(mood_index(mood)), mood);
        }
    }

    fn sine(rate: f32, freq: f32, amplitude: f32, seconds: f32) -> Vec<f32> {
        (0..(rate * seconds) as usize)
            .map(|n| amplitude * (n as f32 * freq / rate * std::f32::consts::TAU).sin())
            .collect()
    }

    /// Anything under the ceiling goes through untouched -- not nearly,
    /// exactly. The curve this replaced took 7% off a sample at half
    /// scale, which is a rasp on every loud moment rather than on the
    /// rare pile-up it was for.
    #[test]
    fn the_limiter_leaves_anything_under_the_ceiling_exactly_alone() {
        let rate = 48_000.0;
        let mut limiter = Limiter::new(rate);
        for x in sine(rate, 220.0, CEILING * 0.99, 0.5) {
            let (l, r) = limiter.run(x, -x);
            assert_eq!(l, x);
            assert_eq!(r, -x);
        }
    }

    /// A pile-up three times too loud comes out under the ceiling, and --
    /// after its first half-cycle -- as the same waveform, quieter: the
    /// gain holds still across a cycle rather than bending the wave.
    /// After a pile-up the level comes back: a limiter that held on would
    /// leave the game quieter for the rest of the session.
    #[test]
    fn the_limiter_lets_go_once_the_pile_up_has_passed() {
        let rate = 48_000.0;
        let mut limiter = Limiter::new(rate);
        for x in sine(rate, 200.0, 3.0, 0.2) {
            limiter.run(x, x);
        }
        assert!(limiter.gain < 0.5);
        for x in sine(rate, 200.0, 0.3, 1.5) {
            limiter.run(x, x);
        }
        assert!(limiter.gain > 0.99, "a second and a half later the gain was {}", limiter.gain);
    }

    #[test]
    fn the_limiter_turns_a_pile_up_down_rather_than_bending_it() {
        let rate = 48_000.0;
        let mut limiter = Limiter::new(rate);
        let input = sine(rate, 110.0, 2.7, 1.0);
        let output: Vec<f32> = input.iter().map(|x| limiter.run(*x, *x).0).collect();
        assert!(output.iter().all(|y| y.abs() <= CEILING));
        // Over the last tenth of a second, output over input is one
        // number wherever the input is far enough from zero to divide by.
        let tail = input.len() - rate as usize / 10;
        let ratios: Vec<f32> = input[tail..]
            .iter()
            .zip(&output[tail..])
            .filter(|(x, _)| x.abs() > 0.5)
            .map(|(x, y)| y / x)
            .collect();
        let low = ratios.iter().copied().fold(f32::MAX, f32::min);
        let high = ratios.iter().copied().fold(f32::MIN, f32::max);
        assert!(high / low < 1.01, "the gain moved {:.1}% inside a cycle", 100.0 * (high / low - 1.0));
    }

    /// A voice stolen for a louder one goes over a few milliseconds
    /// rather than between two samples.
    #[test]
    fn a_stolen_voice_fades_rather_than_vanishing() {
        let rate = 48_000u32;
        let shared = test_shared(rate);
        shared.set_volumes(1.0, 1.0, 0.0);
        // A steady tone as every voice, so that any step in the sum is
        // somebody leaving.
        let tone: Vec<i16> = sine(rate as f32, 100.0, 300.0, 1.0).iter().map(|s| *s as i16).collect();
        let clip = Arc::new(Clip { samples: tone, sample_rate: rate });
        for _ in 0..MAX_VOICES {
            shared.push(Start { clip: clip.clone(), gain: 0.02, pan: 0.0, pitch: 1.0 });
        }
        let mut mixer = Mixer::new(shared.clone(), rate as f32, 1);
        let mut before = vec![0.0f32; 2 * 480];
        mixer.fill(&mut before, 2);
        // One more, louder, which has to take a voice. Silent, so that
        // all the output can do is lose the stolen one.
        let hush = Arc::new(Clip { samples: vec![0; rate as usize], sample_rate: rate });
        shared.push(Start { clip: hush, gain: 1.0, pan: 0.0, pitch: 1.0 });
        let mut after = vec![0.0f32; 2 * 960];
        mixer.fill(&mut after, 2);
        let joined: Vec<f32> = before.iter().chain(&after).step_by(2).copied().collect();
        // What 32 tones at 100 Hz move by in a sample on their own...
        let natural = 32.0 * 0.02 * 300.0 / i16::MAX as f32 * std::f32::consts::TAU * 100.0 / rate as f32;
        let worst = joined.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        assert!(worst < natural * 1.2, "a stolen voice stepped the sum by {worst} (the tones move {natural})");
        assert!(mixer.voices.len() <= MAX_VOICES, "the stolen voice never finished going");
    }

    #[test]
    fn a_queued_sound_is_heard_and_then_stops() {
        let rate = 22_050;
        let shared = test_shared(rate);
        shared.set_volumes(1.0, 1.0, 0.0);
        let clip = test_clip(rate);
        let frames = clip.len();
        shared.push(Start { clip, gain: 1.0, pan: 0.0, pitch: 1.0 });

        let mut mixer = Mixer::new(shared, rate as f32, 1);
        let mut out = vec![0.0f32; frames * 2];
        mixer.fill(&mut out, 2);
        assert!(out.iter().any(|s| s.abs() > 0.01), "nothing was heard");

        // The voice has run out; the next buffer is silent.
        let mut after = vec![0.0f32; 256];
        mixer.fill(&mut after, 2);
        assert!(after.iter().all(|s| s.abs() < 1e-6), "the voice never ended");
    }

    /// A game that is off the screen makes no sound.
    ///
    /// **Android does not do this for us.** The activity is suspended,
    /// the frame loop blocks, and the audio callback goes on being
    /// called by the system: whatever was playing when the player
    /// answered the phone goes on playing over the call. This is the
    /// half of the fix that cannot fail -- the stream is paused as
    /// well, but a `pause` that a backend quietly ignores would leave
    /// the music on, and the mixer is our own code.
    ///
    /// The buffer is *written* silent rather than left alone: what a
    /// callback hands over is whatever was last in that memory, so a
    /// mixer that returned early without touching it would hand the
    /// speaker a repeating fragment of the last music it made.
    #[test]
    fn a_game_that_is_off_the_screen_makes_no_sound() {
        let rate = 22_050;
        let shared = test_shared(rate);
        shared.set_volumes(1.0, 1.0, 0.0);
        let clip = test_clip(rate);
        let frames = clip.len();
        shared.push(Start { clip, gain: 1.0, pan: 0.0, pitch: 1.0 });
        let mut mixer = Mixer::new(shared.clone(), rate as f32, 1);

        let mut heard = vec![0.0f32; 64];
        mixer.fill(&mut heard, 2);
        assert!(heard.iter().any(|s| s.abs() > 0.01), "nothing was heard to begin with");

        shared.set_suspended(true);
        let mut pocket = vec![7.0f32; 64];
        mixer.fill(&mut pocket, 2);
        assert!(
            pocket.iter().all(|s| *s == 0.0),
            "the game went on playing while it was off the screen",
        );

        // ...and it is all still there when the player comes back: the
        // voice was held, not dropped.
        shared.set_suspended(false);
        let mut back = vec![0.0f32; frames * 2];
        mixer.fill(&mut back, 2);
        assert!(
            back.iter().any(|s| s.abs() > 0.01),
            "the sound never came back after the call",
        );
    }

    /// Panning hard left must leave the right channel empty, or
    /// positional audio is decorative.
    #[test]
    fn panning_reaches_the_ends() {
        let rate = 22_050;
        let shared = test_shared(rate);
        shared.set_volumes(1.0, 1.0, 0.0);
        let clip = test_clip(rate);
        shared.push(Start { clip: clip.clone(), gain: 1.0, pan: -1.0, pitch: 1.0 });

        let mut mixer = Mixer::new(shared, rate as f32, 1);
        let mut out = vec![0.0f32; clip.len() * 2];
        mixer.fill(&mut out, 2);
        let left: f32 = out.iter().step_by(2).map(|s| s.abs()).sum();
        let right: f32 = out.iter().skip(1).step_by(2).map(|s| s.abs()).sum();
        assert!(left > 0.01, "nothing on the left");
        assert!(right < 1e-6, "hard left leaked {right} into the right");
    }

    /// More sounds than there are voices must not grow the voice list,
    /// allocate, or fail to play the loud ones.
    #[test]
    fn the_voice_cap_holds() {
        let rate = 22_050;
        let shared = test_shared(rate);
        shared.set_volumes(1.0, 1.0, 0.0);
        for i in 0..MAX_QUEUED * 2 {
            let clip = test_clip(rate);
            shared.push(Start {
                clip,
                gain: 0.1 + (i % 8) as f32 * 0.1,
                pan: 0.0,
                pitch: 1.0,
            });
        }
        let mut mixer = Mixer::new(shared.clone(), rate as f32, 1);
        let mut out = vec![0.0f32; 512];
        mixer.fill(&mut out, 2);
        assert!(mixer.voices.len() <= MAX_VOICES);
        assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        assert!(shared.dropped.load(Ordering::Relaxed) > 0, "the cap never bit");
    }

    /// A mono device gets the sum rather than the left channel, and a
    /// four-channel one gets silence in the two it is not using rather
    /// than whatever was in the buffer.
    #[test]
    fn odd_channel_counts_are_filled_sensibly() {
        let rate = 22_050;
        for channels in [1usize, 2, 4] {
            let shared = test_shared(rate);
            shared.set_volumes(1.0, 1.0, 0.0);
            let clip = test_clip(rate);
            shared.push(Start { clip, gain: 1.0, pan: 1.0, pitch: 1.0 });
            let mut mixer = Mixer::new(shared, rate as f32, 1);
            let mut out = vec![9.0f32; channels * 300];
            mixer.fill(&mut out, channels);
            assert!(out.iter().all(|s| s.abs() <= 1.0), "{channels} channels leaked");
            if channels > 2 {
                assert!(
                    out.chunks(channels).all(|f| f[2..].iter().all(|s| *s == 0.0)),
                    "the spare channels were left dirty"
                );
            }
        }
    }
}
