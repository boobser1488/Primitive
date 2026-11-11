//! **The tick loop's clock, taken out of the wall and given to the
//! caller.** With a [`TickPacer`] installed a tick loop runs a tick when it
//! is asked for one and not a tick more; without it, nothing changes and
//! the interval is still the wall's ([`crate::schedule`]).
//!
//! Why it exists: a scripted test that is a real client playing a real
//! server counts its own time in frames. Left to the wall, the two clocks
//! are the same only on an idle machine: put half a dozen builds beside
//! it and the client's sixty frames take three seconds of wall while the
//! server ticks sixty times into them, so the world ages three times as
//! fast as the player does. What that looked like was a handful of
//! scenarios out of seventy going red per run, never the same ones -- a
//! downed player who "died before the clock ran out", a horse that threw
//! its rider before the rider had finished getting on. Tied to the frames
//! instead, the simulation is the same length on a free machine and a
//! loaded one, and only the wall time the whole run takes differs.
//!
//! Rejected: making the test's own waits longer. A timeout raised until
//! it is never hit is not a fixed test, it is a slower flaky one -- and it
//! does nothing at all about the *other* direction, a world that has aged
//! further than the player by the time the assertion is read.
//!
//! Rejected: a virtual clock inside the server, with every `Instant::now`
//! behind it. That is the pure answer and it is the whole server: the
//! anticheat, the item despawns, the keepalives and every mod's idea of
//! time. This moves one number -- how often the tick body runs -- and a
//! tick body that steps by its tick's duration, not by what the wall says
//! passed, needs nothing else.

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// Ticks asked for, and ticks run.
pub struct TickPacer {
    /// Ticks asked for and not yet run. A semaphore because the tick
    /// loop waits for one *asynchronously*: a condvar here would park a
    /// runtime worker thread between ticks.
    asked: tokio::sync::Semaphore,
    /// Ticks the loop has finished, and a way for a caller on an
    /// ordinary thread to wait for the number to reach what it asked
    /// for. A condvar here for the mirror image of the reason above: the
    /// waiter is a test's frame, which is not async at all.
    done: Mutex<u64>,
    grew: Condvar,
}

impl Default for TickPacer {
    fn default() -> Self {
        Self::new()
    }
}

impl TickPacer {
    pub fn new() -> Self {
        Self {
            asked: tokio::sync::Semaphore::new(0),
            done: Mutex::new(0),
            grew: Condvar::new(),
        }
    }

    /// **Asks for `n` more ticks.** The asks pile up, so a caller may run
    /// ahead and catch up later; what it may not do is let the pile grow
    /// without reading it, or the world it asserts about is a second
    /// behind the world it drove.
    pub fn ask(&self, n: u32) {
        self.asked.add_permits(n as usize);
    }

    /// **The tick loop's wait**: resolves once a tick has been asked for,
    /// and takes the ask. `false` when the pacer is closed, which is the
    /// loop's cue to stop.
    ///
    /// Safe to race in a `select!` against a shutdown: the ask is taken
    /// in the same poll that finds it, so a branch that loses takes
    /// nothing.
    pub async fn next(&self) -> bool {
        match self.asked.acquire().await {
            // Taken for good: the count of ticks run is the answer, and
            // handing the permit back would let the same ask be spent twice.
            Ok(permit) => {
                permit.forget();
                true
            }
            Err(_) => false,
        }
    }

    /// Counts one tick as run, and wakes whoever is waiting for the count.
    pub fn finished_one(&self) {
        *self.done.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        self.grew.notify_all();
    }

    /// Waits until the tick loop has run `n` ticks in all, and says
    /// whether it did before `cap` of **wall** time ran out.
    ///
    /// The cap is not a timing assertion, it is the difference between a
    /// test that fails and a test that hangs: a server that has stopped
    /// answering would otherwise take the whole suite down with it, and
    /// a suite that never finishes tells nobody anything. Every number a
    /// test asserts on is counted in ticks and frames; the cap only
    /// decides how long a broken server is given to prove it is broken.
    pub fn wait_for(&self, n: u64, cap: Duration) -> bool {
        let deadline = Instant::now() + cap;
        let mut done = self.done.lock().unwrap_or_else(|e| e.into_inner());
        while *done < n {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (guard, _) = self.grew.wait_timeout(done, left).unwrap_or_else(|e| e.into_inner());
            done = guard;
        }
        true
    }
}

/// Counts the tick as run however the loop's iteration ends -- including
/// the `continue` a paused server takes. A tick that was asked for and
/// silently not counted is a caller waiting for a number that will never
/// come, which is a hang rather than a failure.
pub struct TickFinish<'a>(pub &'a TickPacer);

impl Drop for TickFinish<'_> {
    fn drop(&mut self) {
        self.0.finished_one();
    }
}

#[cfg(test)]
#[path = "pacer_tests.rs"]
mod tests;
