//! **A `static` a loaded mod shares with its host.**
//!
//! A native mod links the host's crates as ordinary Rust libraries, so the
//! code in it is the host's code -- and every `static` in it is a new one,
//! empty, nobody's. A mod that asked its own copy of a process-wide table
//! would be told the table is empty. So such a static is an [`Adopted`]:
//! it reads its own value until the loader, before calling anything else
//! in the mod, points the mod's copy at the host's ([`Adopted::adopt`]).
//!
//! What this is *not* is a way to find state: everything a mod may touch it
//! is handed, and an adopted static is only for the few pieces of state
//! that genuinely have no owner to hand them over (in the game this came
//! from, one: the table of blocks mods have added).
//!
//! Rejected: **an `OnceLock<&'static T>` set by the loader**. It reads the
//! same, but it cannot be read before it is set, and the host itself -- the
//! one copy nobody adopts -- would have to set its own at startup, in every
//! test, or panic.

use std::sync::atomic::{AtomicPtr, Ordering};

/// A process-wide value this copy of a crate keeps, or reads from its host.
pub struct Adopted<T: 'static> {
    /// This copy's own, read until [`Adopted::adopt`] says otherwise.
    here: T,
    /// The host's, once adopted; null until then.
    there: AtomicPtr<T>,
}

impl<T: 'static> Adopted<T> {
    pub const fn new(here: T) -> Self {
        Self { here, there: AtomicPtr::new(std::ptr::null_mut()) }
    }

    /// The value this copy reads: its own, or -- in a mod, after
    /// [`Adopted::adopt`] -- the host's.
    #[inline]
    pub fn get(&'static self) -> &'static T {
        let p = self.there.load(Ordering::Acquire);
        if p.is_null() {
            &self.here
        } else {
            // SAFETY: only ever set by `adopt`, whose caller promises a
            // value that lives for the rest of the process.
            unsafe { &*p }
        }
    }

    /// Points this copy at `host`'s value, which a host hands out as
    /// `self.get()` from its own copy.
    ///
    /// # Safety
    /// `host` must outlive every reader -- in practice, come from the host
    /// process's own static, with the mod never unloaded.
    pub unsafe fn adopt(&self, host: *const T) {
        self.there.store(host as *mut T, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    static HOST: Adopted<AtomicU32> = Adopted::new(AtomicU32::new(7));
    static MOD: Adopted<AtomicU32> = Adopted::new(AtomicU32::new(0));

    /// **A copy reads its own until adopted, and the host's after**, and a
    /// write through either is then one write: the mod's table and the
    /// host's are the same table, not two that were equal once.
    #[test]
    fn an_adopted_copy_reads_and_writes_the_hosts_value() {
        assert_eq!(MOD.get().load(Ordering::Relaxed), 0);
        // SAFETY: `HOST` is a static of this test binary.
        unsafe { MOD.adopt(HOST.get()) };
        assert_eq!(MOD.get().load(Ordering::Relaxed), 7);
        MOD.get().store(9, Ordering::Relaxed);
        assert_eq!(HOST.get().load(Ordering::Relaxed), 9);
    }
}
