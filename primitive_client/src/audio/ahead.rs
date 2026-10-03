//! The music, written ahead of the speaker on a thread of its own.
//!
//! ## Why the composer left the callback
//!
//! [`Composer::next`] used to be called once a sample *inside* the device
//! callback, and the callback has a deadline of one device period -- ten
//! milliseconds on WASAPI, two or three on a phone. The composer is cheap
//! on average (a microsecond a frame in a debug build, 22 times faster
//! than real time) and not in its worst case: measured on the owner's
//! machine in a debug build, the heaviest callback took 184% to 226% of
//! its own period with the machine idle, and 748% beside four busy
//! threads -- the composer starting a piece, a note, a drone, all inside
//! one buffer. A callback that misses its deadline is not slow music; it
//! is the device playing nothing for a moment, and a stream of those
//! moments is the "stutters, crackles and clicks" the owner reported.
//!
//! Taken out of the callback alone, it took the underruns beside a full
//! load from 44 a minute to 12 (the rest were the thread itself, see
//! `priority`); and it is what keeps a debug build, a phone, or a
//! composer that one day does more, from ever putting its cost back on
//! the device's deadline.
//!
//! So the composer runs here, on its own thread, a second and a half
//! ahead of the speaker, into a ring the callback only copies out of.
//! The callback's cost for the music is now one atomic load and a copy a
//! frame, whatever the composer is doing; and the composer can be late
//! by most of a second -- a compile on every core, a debug build, a
//! garbage-collecting phone -- before anybody hears it.
//!
//! ## Three ways it could have been done
//!
//! * **Keep it in the callback and make it cheaper.** It is already
//!   cheap in release; the problem is the worst case, not the average,
//!   and a debug build or a loaded machine moves the worst case past a
//!   deadline nobody controls. Cheaper only moves the line.
//! * **Render each piece whole, in advance.** A piece is up to two and a
//!   half minutes -- 26 MB of stereo `f32` at 44.1 kHz -- and a mood
//!   change would have to throw it away and wait for the next one.
//! * **A ring and a thread** (this). Bounded memory (half a megabyte),
//!   bounded latency for a mood change (the ring's length, against the
//!   three seconds a mood change fades over anyway), and the callback's
//!   work independent of what is being played.
//!
//! ## When the ring runs dry anyway
//!
//! The callback does not leave a hole: it holds the last frame it had
//! and takes it to nothing over [`STARVED_FADE`], then brings the music
//! back over the same distance when frames arrive. A hole is a click at
//! each end; this is a dip nobody can place. Every frame the callback
//! wanted and did not have is counted, and the count is in the F3 line.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use super::mixer::Shared;
use super::music::Composer;

/// How long a starved callback takes to fade the music out, and a fed
/// one to bring it back, in seconds.
///
/// Five milliseconds is under anything the ear hears as an envelope and
/// over anything it hears as a step.
pub const STARVED_FADE: f32 = 0.005;

/// How often the writer wakes to top the ring up.
///
/// A twentieth of the ring's length: the composer is never more than
/// this far from full, and a thread that sleeps fifty times a second
/// costs nothing a phone's battery can see.
const NAP: Duration = Duration::from_millis(25);

/// How long the writer sleeps while the game is off the screen. Nothing
/// is consumed then, so there is nothing to do but notice coming back.
const SUSPENDED_NAP: Duration = Duration::from_millis(200);

/// A single-producer, single-consumer ring of stereo frames.
///
/// **One `AtomicU64` a frame, the two sides' `f32` bits packed into
/// it**, so there is no `unsafe` here and no way for the callback to
/// read half a frame. The two counters only ever grow; a slot is a
/// counter masked by the length, which is a power of two.
pub struct Ring {
    frames: Box<[AtomicU64]>,
    mask: usize,
    /// Frames ever written, and ever read. Written by one side each.
    written: AtomicUsize,
    read: AtomicUsize,
}

impl Ring {
    /// Room for at least `frames`, rounded up to a power of two.
    pub fn new(frames: usize) -> Ring {
        let len = frames.max(2).next_power_of_two();
        Ring {
            frames: (0..len).map(|_| AtomicU64::new(0)).collect(),
            mask: len - 1,
            written: AtomicUsize::new(0),
            read: AtomicUsize::new(0),
        }
    }

    pub fn capacity(&self) -> usize {
        self.mask + 1
    }

    /// Frames waiting to be read.
    #[cfg(test)]
    pub fn available(&self) -> usize {
        self.written
            .load(Ordering::Acquire)
            .wrapping_sub(self.read.load(Ordering::Acquire))
    }

    /// Fills whatever room there is from `make`, and says how much.
    /// Producer side only.
    pub fn fill(&self, mut make: impl FnMut() -> (f32, f32)) -> usize {
        let written = self.written.load(Ordering::Relaxed);
        let read = self.read.load(Ordering::Acquire);
        let room = self.capacity() - written.wrapping_sub(read);
        for i in 0..room {
            let (left, right) = make();
            let packed = u64::from(left.to_bits()) | u64::from(right.to_bits()) << 32;
            self.frames[written.wrapping_add(i) & self.mask].store(packed, Ordering::Relaxed);
        }
        // Release: every frame above is visible before the count that
        // says it is there.
        self.written
            .store(written.wrapping_add(room), Ordering::Release);
        room
    }

    /// The next frame, if there is one. Consumer side only.
    #[inline]
    pub fn pop(&self) -> Option<(f32, f32)> {
        let read = self.read.load(Ordering::Relaxed);
        if self.written.load(Ordering::Acquire) == read {
            return None;
        }
        let packed = self.frames[read & self.mask].load(Ordering::Relaxed);
        self.read.store(read.wrapping_add(1), Ordering::Release);
        Some((
            f32::from_bits(packed as u32),
            f32::from_bits((packed >> 32) as u32),
        ))
    }
}

/// The callback's end of the music: the ring, and what to do when it is
/// empty.
pub struct Tap {
    ring: Arc<Ring>,
    /// The last frame played, held while starving -- see the module note.
    last: (f32, f32),
    level: f32,
    step: f32,
    /// Frames the callback wanted and the ring did not have.
    pub starved: u64,
    /// Whether anything has arrived yet. The first callback can come
    /// before the composer's first top-up, and a wait for music that has
    /// never started is not music running dry -- counting it put a few
    /// milliseconds of "starved" on the F3 line of every launch.
    fed: bool,
}

impl Tap {
    pub fn new(ring: Arc<Ring>, rate: f32) -> Tap {
        Tap {
            ring,
            last: (0.0, 0.0),
            // Starts fed: the composer opens with seconds of rest, and a
            // fade-in over the first five milliseconds of silence would
            // be a fade of nothing.
            level: 1.0,
            step: 1.0 / (STARVED_FADE * rate).max(1.0),
            starved: 0,
            fed: false,
        }
    }

    /// One stereo frame of music.
    #[inline]
    pub fn next(&mut self) -> (f32, f32) {
        match self.ring.pop() {
            Some(frame) => {
                self.last = frame;
                self.level = (self.level + self.step).min(1.0);
                self.fed = true;
            }
            None => {
                self.starved += u64::from(self.fed);
                self.level = (self.level - self.step).max(0.0);
            }
        }
        (self.last.0 * self.level, self.last.1 * self.level)
    }
}

/// Starts the composer on its own thread and hands back the callback's
/// end of it.
///
/// The thread ends by itself when the [`Tap`] is dropped -- which is when
/// the stream that owns the mixer goes -- because it is the only other
/// holder of the ring and it checks. If the thread cannot be started at
/// all the tap is still a tap: it starves, fades to nothing, and the game
/// is quiet rather than broken.
pub fn start(shared: Arc<Shared>, rate: f32, seed: u64) -> Tap {
    // A second and a half at 44.1 or 48 kHz: 65536 frames, half a
    // megabyte. Long enough that the composer would have to stall for
    // over a second to be heard; short enough that a mood change is not
    // waiting behind a minute of the old one.
    let ring = Arc::new(Ring::new((rate * 1.3) as usize));
    let tap = Tap::new(ring.clone(), rate);
    let spawned = std::thread::Builder::new()
        .name("music".to_string())
        .spawn(move || {
            super::priority::raise_for_music();
            let mut composer = Composer::new(rate, seed);
            write(&ring, &shared, &mut composer);
        });
    if let Err(e) = spawned {
        eprintln!("no music: the composer's thread would not start: {e}");
    }
    tap
}

/// The writer's whole life: top the ring up, sleep, until nobody reads.
fn write(ring: &Arc<Ring>, shared: &Shared, composer: &mut Composer) {
    // `strong_count == 1` is this thread alone: the tap, and the mixer
    // and the stream around it, are gone.
    while Arc::strong_count(ring) > 1 {
        if shared.is_suspended() {
            std::thread::sleep(SUSPENDED_NAP);
            continue;
        }
        composer.set_mood(shared.mood());
        ring.fill(|| composer.next());
        std::thread::sleep(NAP);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ring_gives_back_exactly_what_was_put_in_and_in_order() {
        let ring = Ring::new(100);
        assert_eq!(ring.capacity(), 128);
        let mut n = 0.0f32;
        assert_eq!(
            ring.fill(|| {
                n += 1.0;
                (n, -n)
            }),
            128
        );
        // Full: nothing more goes in.
        assert_eq!(ring.fill(|| (9.0, 9.0)), 0);
        for expected in 1..=128 {
            let e = expected as f32;
            assert_eq!(ring.pop(), Some((e, -e)));
        }
        assert_eq!(ring.pop(), None);
        // ...and the counters wrapping round the slots changes nothing.
        for round in 0..5 {
            let mut m = round as f32;
            ring.fill(|| {
                m += 0.5;
                (m, m)
            });
            assert_eq!(ring.available(), 128);
            while ring.pop().is_some() {}
        }
    }

    /// A starved callback must neither leave a hole nor jump: the music
    /// goes away over a few milliseconds and comes back the same way.
    #[test]
    fn a_starved_callback_fades_out_rather_than_dropping_to_nothing() {
        let rate = 48_000.0;
        let ring = Arc::new(Ring::new(1024));
        let mut tap = Tap::new(ring.clone(), rate);
        // A loud steady tone, then nothing more written.
        let mut phase = 0.0f32;
        ring.fill(|| {
            phase += 440.0 / rate;
            let s = 0.8 * (phase * std::f32::consts::TAU).sin();
            (s, s)
        });
        let mut out = Vec::new();
        for _ in 0..(1024 + rate as usize / 50) {
            let (l, r) = tap.next();
            out.push(l);
            out.push(r);
        }
        assert!(tap.starved > 0);
        // The largest step anywhere is what a 440 Hz tone makes on its
        // own, not a cut.
        let tone_step = 0.8 * std::f32::consts::TAU * 440.0 / rate;
        let worst = out
            .chunks_exact(2)
            .zip(out.chunks_exact(2).skip(1))
            .map(|(a, b)| (a[0] - b[0]).abs())
            .fold(0.0f32, f32::max);
        assert!(worst <= tone_step * 1.05, "starving stepped by {worst}, the tone by {tone_step}");
        assert!(out[out.len() - 1].abs() < 1e-6, "the music did not fade to nothing");

        // Fed again, it comes back up gradually.
        ring.fill(|| (0.5, 0.5));
        let first = tap.next().0;
        assert!(first < 0.05, "the music came back at {first} in one sample");
    }

    /// The point of the whole module: a composer thread that is held up
    /// for a long time -- here, half a second at a stretch, several times
    /// -- is not heard, because the ring is longer than the stall.
    #[test]
    fn a_composer_that_stalls_for_half_a_second_is_never_heard_to() {
        let rate = 44_100.0;
        let ring = Arc::new(Ring::new((rate * 1.3) as usize));
        let mut tap = Tap::new(ring.clone(), rate);
        let mut composer = Composer::new(rate, 11);
        // The writer's first top-up, as `write` does it.
        ring.fill(|| composer.next());
        // A device asking for ten milliseconds at a time; the writer gets
        // to run every 25 ms of audio -- except during the stalls.
        let period = (rate * 0.010) as usize;
        let mut since_top_up = 0usize;
        let mut stalled_until = 0usize;
        for callback in 0..(10.0 * rate) as usize / period {
            let now = callback * period;
            if callback % 150 == 40 {
                stalled_until = now + (rate * 0.5) as usize;
            }
            for _ in 0..period {
                tap.next();
            }
            since_top_up += period;
            if now >= stalled_until && since_top_up >= (rate * 0.025) as usize {
                ring.fill(|| composer.next());
                since_top_up = 0;
            }
        }
        assert_eq!(tap.starved, 0, "the callback ran dry behind a stalled composer");
    }
}
