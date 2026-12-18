//! A random number generator, and the argument for writing one.
//!
//! ## Why not a crate
//!
//! `rand` is the obvious answer and it is a dozen transitive
//! dependencies for what a game's mechanics actually need of it:
//! "pick one of these", "roll a chance", "a number in this range". None
//! of them is cryptography, none of them is a simulation whose results
//! anyone will publish, and none of them is on a hot path -- an animal
//! decides where to walk about once a second.
//!
//! ## Why not the world generator's hash
//!
//! A terrain hash is deterministic *by position*, which is exactly
//! what terrain needs and exactly wrong here: two deer standing in the
//! same cell would make the same decision forever, and a bush picked
//! twice would regrow at the same instant both times. What these want is
//! a stream, not a field.
//!
//! ## Why in the core
//!
//! It came out of the server (Bad Engine step 10a), where every mechanic
//! that rolls a die took one; but nothing in it is the server's -- no
//! clock but the seed's, no world, no player -- and a client that wants
//! a stream (a particle's scatter, a sound's pick) should not link the
//! authority to get one.
//!
//! ## What this is
//!
//! xorshift64*, which is sixty-four bits of state, three shifts and a
//! multiply. It passes the statistical tests anybody would apply to a
//! game's wandering monsters and it is under twenty lines. The one
//! property worth stating: seeded from the clock, so two servers started
//! in the same second do not produce identical weather -- and seedable
//! explicitly, so a test can.

/// A stream of pseudorandom numbers.
///
/// `Copy` deliberately *not* derived: a copy of a generator is a second
/// stream that produces exactly the same numbers, which is a bug that
/// looks like bad luck.
#[derive(Debug, Clone)]
pub struct Rng {
    state: u64,
}

impl Rng {
    /// A generator seeded from the clock.
    ///
    /// Every mechanic that wants one calls this at startup, and they all
    /// land on different states because the nanoseconds differ -- the
    /// counter is there for the case where they do not, which on a
    /// coarse clock is every one of them starting in the same tick.
    pub fn from_clock() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x2545_F491_4F6C_DD1D);
        Self::seeded(nanos ^ COUNTER.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed))
    }

    /// A generator with a stated seed, for tests and for anything that
    /// wants to be repeatable.
    pub fn seeded(seed: u64) -> Self {
        // Zero is the one state xorshift cannot leave, so it is the one
        // seed that must not be taken at face value.
        Self {
            state: if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed },
        }
    }

    /// The next sixty-four bits.
    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A float in 0..1.
    #[inline]
    pub fn next_f32(&mut self) -> f32 {
        // Top 24 bits, which is exactly the mantissa of an f32: taking
        // the low bits of an xorshift is the one way to get a visibly
        // bad sequence out of it.
        (self.next_u64() >> 40) as f32 / (1u32 << 24) as f32
    }

    /// A float in `low..high`. Backwards ranges give `low`, rather than
    /// a value outside both ends.
    #[inline]
    pub fn range(&mut self, low: f32, high: f32) -> f32 {
        if high <= low {
            return low;
        }
        low + self.next_f32() * (high - low)
    }

    /// An integer in `0..n`. Zero for an empty range, so a caller that
    /// indexes with it does not panic on an empty list.
    #[inline]
    pub fn below(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        (self.next_u64() % n as u64) as u32
    }

    /// True with probability `chance`, clamped to 0..1.
    #[inline]
    pub fn chance(&mut self, chance: f32) -> bool {
        self.next_f32() < chance.clamp(0.0, 1.0)
    }

    /// One of these, or `None` if there are none.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        if items.is_empty() {
            return None;
        }
        items.get(self.below(items.len() as u32) as usize)
    }
}

#[cfg(test)]
#[path = "rng_tests.rs"]
mod tests;
