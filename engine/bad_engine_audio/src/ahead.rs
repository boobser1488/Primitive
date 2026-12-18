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

use crate::mixer::Shared;
use crate::music::Composer;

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
    ///
    /// **Not `Iterator::next`, though it reads like one**: the tap never
    /// ends -- a starved ring is a fade, not the end of the music -- and an
    /// `Option` to unwrap on every frame of the device callback is a branch
    /// that can only ever go one way.
    #[allow(clippy::should_implement_trait)]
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
    // Made here and moved in, so that a book the composer refuses is
    // refused on the thread that started the sound rather than in a
    // thread whose panic nobody would see but as silence.
    let mut composer = Composer::new(shared.book, rate, seed);
    let spawned = std::thread::Builder::new()
        .name("music".to_string())
        .spawn(move || {
            crate::priority::raise_for_music();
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
#[path = "ahead_tests.rs"]
mod tests;
