//! Noticing that the speaker ran dry, from the only place that can.
//!
//! ## Why the old counter could not see it
//!
//! The F3 line's "dropped" counts sounds thrown away because the queue to
//! the audio thread was full -- which only happens when the device stops
//! calling back altogether. A callback that is merely *late* drops
//! nothing: the device plays silence for the moment it waited, the next
//! callback fills the buffer, and the count stays at zero while the
//! player hears a crackle. The owner reported exactly that, and the line
//! that exists to answer "is the sound being lost?" said no.
//!
//! ## How a callback knows it was late
//!
//! By keeping books. A device consumes frames at its rate whether or not
//! anybody is there to supply them, so `elapsed × rate − frames supplied`
//! -- the *lag* -- sits below zero by however much is buffered, creeping
//! slowly with the drift between the sound card's clock and the
//! processor's. When the callback is starved past the end of the buffer,
//! the device plays silence and the lag jumps above anything it has been
//! before, by the length of the gap. That jump is an underrun, on every
//! backend, with no help from the backend.
//!
//! Two simpler rules were rejected:
//!
//! * *A callback asked for more frames than usual.* Exact on WASAPI,
//!   where a request is whatever the buffer has room for, and wrong on
//!   oboe, which asks for the same burst every time however late it is.
//! * *The gap between two callbacks is longer than the audio the first
//!   one supplied.* WASAPI hands out room in ten-millisecond quanta, so a
//!   callback three milliseconds late asks for the same ten and looks
//!   like a three-millisecond gap -- a false alarm on every busy frame.

use std::time::Instant;

/// How far past every previous lag the lag has to jump to count, in
/// seconds. A millisecond is below any gap anybody hears and above the
/// jitter of a clock read.
const TOLERANCE: f64 = 0.001;

/// A gap longer than this is the stream having been stopped -- paused
/// with the activity, a device unplugged and found again -- not a
/// callback being late, and the books start again after it. Without
/// this, a phone taken out of a pocket reported one underrun as long as
/// the time it had spent there.
const STOPPED: f64 = 0.5;

pub struct Watch {
    rate: f64,
    started: Option<Instant>,
    supplied: u64,
    /// The highest lag so far, in seconds, never below zero -- see the
    /// module note.
    highest: f64,
    pub underruns: u32,
    /// Seconds of silence the device played for want of a callback.
    pub lost: f64,
    /// The heaviest callback so far, as its own work over the time the
    /// frames it wrote last: past 1.0 the callback is a deadline missed
    /// all by itself.
    pub heaviest: f32,
    arrived: Option<Instant>,
}

impl Watch {
    pub fn new(rate: f32) -> Watch {
        Watch {
            rate: f64::from(rate),
            started: None,
            supplied: 0,
            highest: 0.0,
            underruns: 0,
            lost: 0.0,
            heaviest: 0.0,
            arrived: None,
        }
    }

    /// A callback has arrived wanting `frames`.
    pub fn arrive(&mut self, now: Instant, frames: usize) {
        let started = *self.started.get_or_insert(now);
        let lag = now.duration_since(started).as_secs_f64() - self.supplied as f64 / self.rate;
        if lag > self.highest + STOPPED {
            self.restart();
            self.arrive(now, frames);
            return;
        }
        if lag > self.highest + TOLERANCE {
            self.underruns += 1;
            self.lost += lag - self.highest;
        }
        self.highest = self.highest.max(lag);
        self.supplied += frames as u64;
        self.arrived = Some(now);
    }

    /// Forgets the books, keeping the counts: the stream stopped (see
    /// [`STOPPED`]) or the game went off the screen and the callback's
    /// silence is on purpose.
    pub fn restart(&mut self) {
        self.started = None;
        self.supplied = 0;
        self.highest = 0.0;
    }

    /// ...and has finished writing them.
    pub fn leave(&mut self, now: Instant, frames: usize) {
        if let Some(arrived) = self.arrived.take() {
            let budget = frames as f64 / self.rate;
            if budget > 0.0 {
                let load = (now.duration_since(arrived).as_secs_f64() / budget) as f32;
                self.heaviest = self.heaviest.max(load);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(start: Instant, seconds: f64) -> Instant {
        start + Duration::from_secs_f64(seconds)
    }

    /// WASAPI's shape: the first callback fills a 22 ms buffer, then one
    /// every 10 ms asks for whatever has been played -- with the wake-up
    /// jittering by a few milliseconds, which is not a fault.
    #[test]
    fn a_device_that_is_answered_in_time_reports_no_underrun() {
        let rate = 44_100.0;
        let start = Instant::now();
        let mut watch = Watch::new(rate);
        watch.arrive(start, 970);
        let mut played = 0.0;
        for n in 1..6_000 {
            // The sound card's clock a little fast, as they are.
            played = n as f64 * 0.010 * 1.000_05;
            let jitter = [0.0, 0.003, 0.0012, 0.004][n % 4];
            watch.arrive(at(start, played + jitter), 441);
        }
        assert!(played > 59.0);
        assert_eq!(watch.underruns, 0, "a minute of jitter and drift read as {} underruns", watch.underruns);
    }

    #[test]
    fn a_callback_starved_past_the_buffer_is_counted_with_its_length() {
        let rate = 48_000.0;
        let start = Instant::now();
        let mut watch = Watch::new(rate);
        // A 20 ms buffer, topped up every 10 ms.
        watch.arrive(start, 960);
        let mut t = 0.0;
        for _ in 0..100 {
            t += 0.010;
            watch.arrive(at(start, t), 480);
        }
        // Held off for 50 ms: the buffer's 20 ms play, then 30 of nothing.
        t += 0.050;
        watch.arrive(at(start, t), 960);
        assert_eq!(watch.underruns, 1);
        assert!((watch.lost - 0.030).abs() < 0.0015, "lost {} s", watch.lost);
        // ...and life after it is not counted again.
        for _ in 0..100 {
            t += 0.010;
            watch.arrive(at(start, t), 480);
        }
        assert_eq!(watch.underruns, 1);
    }

    #[test]
    fn a_stream_paused_in_a_pocket_is_not_an_underrun() {
        let rate = 48_000.0;
        let start = Instant::now();
        let mut watch = Watch::new(rate);
        watch.arrive(start, 960);
        let mut t = 0.0;
        for _ in 0..100 {
            t += 0.010;
            watch.arrive(at(start, t), 480);
        }
        // Ten minutes with no callbacks at all, then life as before.
        t += 600.0;
        watch.arrive(at(start, t), 960);
        for _ in 0..100 {
            t += 0.010;
            watch.arrive(at(start, t), 480);
        }
        assert_eq!(watch.underruns, 0);
        assert_eq!(watch.lost, 0.0);
    }
}
