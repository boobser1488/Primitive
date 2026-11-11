//! When the next tick is due, and the line between a late tick and a
//! process that was not running.

use std::time::{Duration, Instant};

/// A gap between two ticks longer than this was not a slow tick: the
/// process was not running -- a laptop asleep, a phone in a pocket, a
/// debugger's breakpoint.
///
/// Two seconds is forty ticks at twenty a second: no tick a server does is
/// that slow, and treating a real hitch as a pause costs nothing but a
/// burst of catching up not taken. It is the schedule's line between
/// "late" and "away" ([`TickSchedule::woke`]), and a game's line for
/// forgiving its players' silence across the same gap: one number for
/// both, because a gap one of them forgave and the other caught up is a
/// night asleep billed in one place and forgiven in the other.
pub const PAUSE_GAP: Duration = Duration::from_secs(2);

/// When the next tick is due, kept on a grid of `period`s rather than
/// counted from whenever the last one happened to run.
///
/// **A dedicated server on a busy machine ran the world at three quarters
/// speed and said it was fine.** The night check put a compile on every
/// core and watched the server report 12.5 to 17 ticks a second with
/// `busy 0.0-0.3 ms` and `overruns 0` -- the same server on High priority
/// held 20. The work was never late; the *wake* was. The tick loop was a
/// `tokio::time::interval` with `MissedTickBehavior::Delay`, and Delay
/// treats a wake more than five milliseconds late as a missed tick and
/// starts the next period from *now*: every late wake was lost for good,
/// and a scheduler that hands the thread back 15 ms late every time turns
/// 50 ms ticks into 65 ms ones. The world is stepped by the tick's duration
/// whatever the wall says, so growth, fire and animals all ran slow, and
/// snapshots reached clients at 15 Hz against the 20 promised them -- which
/// a client sees as every animal stuttering.
///
/// So a late tick moves the *next* due time by one period from where it was
/// due, not from when it ran: a wake 15 ms late is followed by a tick 35 ms
/// later, and a hitch of half a second is followed by the ten ticks it
/// owed, back to back. **Up to [`PAUSE_GAP`] and no further**: a debt past
/// it is not a slow machine but a stopped process -- a laptop asleep, a
/// phone in a pocket, a debugger -- and is dropped, the grid starting again
/// from now. Catching up a night would be a day of simulation in a burst
/// with nobody there to see it.
///
/// Rejected, the two other behaviours tokio offers:
///
/// * **`Burst`** catches up everything, the night included, unless the
///   loop notices the gap and resets the interval -- the policy then lives
///   half in tokio and half here, and tokio's own five-millisecond "not
///   really late" allowance is a third rule nobody can see.
/// * **`Skip`** keeps the grid and so fixes small late wakes, but drops
///   every tick a hitch longer than a period swallowed: a machine that
///   stalls the server 120 ms twice a second is back at 16 Hz.
///
/// Written as a plain struct over `Instant`s so the arithmetic is tested
/// without a runtime or a wall (`schedule_tests`).
#[derive(Clone, Copy, Debug)]
pub struct TickSchedule {
    due: Instant,
    period: Duration,
}

impl TickSchedule {
    pub fn new(now: Instant, period: Duration) -> Self {
        Self { due: now + period, period }
    }

    /// When the next tick should run. In the past while there is a debt.
    pub fn due(&self) -> Instant {
        self.due
    }

    /// A tick was woken for at `now`: the next one is a period after this
    /// one was *due* -- or, if the loop is further behind than a pause,
    /// a period from now with the debt forgiven.
    pub fn woke(&mut self, now: Instant) {
        self.due += self.period;
        if now.saturating_duration_since(self.due) > PAUSE_GAP {
            self.due = now + self.period;
        }
    }
}

#[cfg(test)]
#[path = "schedule_tests.rs"]
mod tests;
