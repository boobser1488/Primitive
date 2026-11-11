//! The world's clock: an hour of the day and a count of days, moved by the
//! tick and set by hand.
//!
//! Every client derives its sun, its sky and its skylight from what this
//! reads, so everyone sees the same sky at the same moment -- the light is
//! the authority's state, not a local animation. What the reading is sent
//! *as* is the game's (a message of its own, built from [`WorldClock::tick`],
//! [`WorldClock::time_of_day`], [`WorldClock::world_days`] and
//! [`WorldClock::jumps`]); this keeps the numbers.
//!
//! ## Why in the server's crate and not the core
//!
//! The plan's section 3 drew it in the core. It is the authority's alone:
//! a client never advances one -- it eases its own sky toward what the
//! server says (the renderer's `sky::SkyClock`) -- and a type in the core
//! is a type every client links for nothing. It came out of the game's
//! server at step 10a beside the schedule that moves it.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;

/// The world's clock. One per world, shared by everything that reads the
/// hour; moved one tick at a time by the tick loop ([`WorldClock::advance`]).
pub struct WorldClock {
    /// The tick the clock was last set at, and what it read then -- in
    /// *days*, whole days included, never wrapped. Setting the clock
    /// rebases both rather than nudging a running counter, so the clock
    /// keeps advancing smoothly from wherever it was set to. The wrap
    /// happens in `time_of_day`, at the last moment, because seasons are
    /// a function of the day count, and a clock that forgot its days at
    /// midnight left every world on day zero for ever: the seasonal
    /// offset climbed through each day and fell back at midnight, so
    /// mornings were colder than evenings by a few degrees and winter
    /// never came. `f64` because a day is minutes long and a world can
    /// run for years of them.
    ///
    /// **Counted in ticks, and it was counted by the wall.** The origin was
    /// an `Instant`, so the hour went on moving whatever the tick loop did:
    /// through a held world (a server paused because its one player put
    /// the phone away, which says "no clock", and the clock ran), through
    /// a harness whose ticks are its frames ([`crate::pacer`]), and on a
    /// server too slow for its own tick rate. Hunger, growth, fires and the
    /// weather were all billed by the tick; the sun was the one thing that
    /// was not, so a phone taken out of a pocket after ten minutes found
    /// the same food in the belly and a third of a day gone from the sky.
    /// A tick is the world's unit of time, and the hour is one more thing
    /// it moves.
    origin: Mutex<(u64, f64)>,
    day_length_seconds: f32,
    /// One tick, in days: the length of a tick over the length of a day.
    days_per_tick: f64,
    tick: AtomicU64,
    /// How many times the clock has been *set* rather than run -- a
    /// command, a night slept through, a mod, a test's calendar. A game
    /// sends it with every reading so a client can tell a hand on the
    /// clock from its own drift: the one is taken at once, the other
    /// eased.
    jumps: AtomicU32,
}

impl WorldClock {
    /// `start_world_days` is the world's age in days with the hour in the
    /// fraction -- what a game saves of its clock -- and a plain
    /// hour-of-day from an older save reads as day zero, which is what it
    /// always was.
    pub fn new(start_world_days: f32, day_length_seconds: f32, tick_rate_hz: f32) -> Self {
        Self {
            origin: Mutex::new((0, f64::from(start_world_days))),
            day_length_seconds,
            days_per_tick: 1.0 / (f64::from(tick_rate_hz.max(1e-3)) * f64::from(day_length_seconds.max(1e-3))),
            tick: AtomicU64::new(0),
            jumps: AtomicU32::new(0),
        }
    }

    /// How many times the clock has been set rather than run. See `jumps`.
    pub fn jumps(&self) -> u32 {
        self.jumps.load(Ordering::Acquire)
    }

    /// 0.0 = midnight, 0.5 = noon.
    pub fn time_of_day(&self) -> f32 {
        self.world_days_f64().rem_euclid(1.0) as f32
    }

    /// The world's age in days, with the hour of the day in the fraction:
    /// what seasons read.
    pub fn world_days(&self) -> f32 {
        self.world_days_f64() as f32
    }

    fn world_days_f64(&self) -> f64 {
        let origin = *self.origin.lock().unwrap_or_else(|e| e.into_inner());
        self.days_from(origin)
    }

    fn days_from(&self, (set_at, base): (u64, f64)) -> f64 {
        base + self.tick().saturating_sub(set_at) as f64 * self.days_per_tick
    }

    /// Jumps the clock to an hour (a `/time` command).
    /// Sets the hour and keeps the day: "night" is a change of hour, not a
    /// journey through the calendar.
    pub fn set_time_of_day(&self, time_of_day: f32) {
        let mut origin = self.origin.lock().unwrap_or_else(|e| e.into_inner());
        let days = self.days_from(*origin);
        *origin = (self.tick(), days.floor() + f64::from(time_of_day.rem_euclid(1.0)));
        self.jumps.fetch_add(1, Ordering::AcqRel);
    }

    /// Moves the calendar to `world_days`, the hour in the fraction: a
    /// test's way to a winter, and to the week after it, without living
    /// through them. Every system that reads the days sees the jump as
    /// days that went by, the way a night slept through is.
    pub fn set_world_days(&self, world_days: f32) {
        *self.origin.lock().unwrap_or_else(|e| e.into_inner()) = (self.tick(), f64::from(world_days));
        self.jumps.fetch_add(1, Ordering::AcqRel);
    }

    pub fn day_length_seconds(&self) -> f32 {
        self.day_length_seconds
    }

    pub fn tick(&self) -> u64 {
        self.tick.load(Ordering::Relaxed)
    }

    /// One tick on: called by the tick loop and by nothing else, once a
    /// tick that ran. Returns the tick it moved to.
    pub fn advance(&self) -> u64 {
        self.tick.fetch_add(1, Ordering::Relaxed) + 1
    }
}

#[cfg(test)]
#[path = "clock_tests.rs"]
mod tests;
