//! **How far the making of a new world has got**: a stage and a share of
//! it, for a screen to show while a planet is laid and for a dedicated
//! server's log.
//!
//! A new globe is seconds of work before its first chunk -- the landing,
//! the seam under the sea, the planet's great rivers and the search for a
//! place to wake -- and a window that shows nothing for that long reads as
//! a game that hung. The generator reports where it is (`report`); the
//! client's loading screen reads it (`now`) every frame, and a dedicated
//! server prints each stage as it starts (`listen`).
//!
//! **Kept in the process, not sent.** The server a singleplayer world is
//! made by runs inside the client, so the screen reads the very numbers the
//! generator writes. A dedicated server makes its world before it listens,
//! so no client is ever waiting on it over the wire to be told. Rejected: a
//! message in the protocol, which would be a version bump for a screen no
//! remote player can ever be shown.
//!
//! One world is made at a time in a process that shows the screen; tests
//! that make many at once write over each other here, which nothing reads.

use std::sync::Mutex;

/// What the making of a world is doing, in the order it does it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// The landing: where on the planet the world's origin goes.
    Landing,
    /// The seam under the sea (`seam`), a globe's alone.
    Seam,
    /// The planet's great rivers (`trunks`).
    Rivers,
    /// The search for dry ground to wake the first player on.
    Spawn,
    /// The first chunks round the player, which the client counts itself.
    Chunks,
}

impl Stage {
    pub const ALL: [Stage; 5] = [Stage::Landing, Stage::Seam, Stage::Rivers, Stage::Spawn, Stage::Chunks];

    /// For a log line.
    pub fn name(self) -> &'static str {
        match self {
            Stage::Landing => "the landing",
            Stage::Seam => "the seam under the sea",
            Stage::Rivers => "the planet's rivers",
            Stage::Spawn => "a place to wake",
            Stage::Chunks => "the first chunks",
        }
    }
}

/// Where the making is: the stage, and how much of it is done, 0 ..= 1.
static NOW: Mutex<Option<(Stage, f64)>> = Mutex::new(None);

/// Told of every new stage (`listen`).
static LISTENER: Mutex<Option<fn(Stage)>> = Mutex::new(None);

/// The making is at `share` of `stage`. A share never goes back within a
/// stage: the seam's rounds each start where the last left off, but a
/// thread's count read before another's write must not shake the bar.
pub fn report(stage: Stage, share: f64) {
    let started = {
        let Ok(mut now) = NOW.lock() else { return };
        let (next, started) = moved(*now, stage, share);
        *now = Some(next);
        started
    };
    if started {
        if let Some(listen) = LISTENER.lock().ok().and_then(|l| *l) {
            listen(stage);
        }
    }
}

/// Where `report` moves the making from `now`, and whether that began a
/// stage.
fn moved(now: Option<(Stage, f64)>, stage: Stage, share: f64) -> ((Stage, f64), bool) {
    let share = share.clamp(0.0, 1.0);
    match now {
        Some((was, before)) if was == stage => ((stage, before.max(share)), false),
        _ => ((stage, share), true),
    }
}

/// Where the making is, or `None` when no world is being made.
pub fn now() -> Option<(Stage, f64)> {
    NOW.lock().ok().and_then(|now| *now)
}

/// The world is made: nothing to show.
pub fn finish() {
    if let Ok(mut now) = NOW.lock() {
        *now = None;
    }
}

/// `listen` is told of each stage as it begins: a dedicated server's log.
pub fn listen(listen: fn(Stage)) {
    if let Ok(mut l) = LISTENER.lock() {
        *l = Some(listen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The bar never runs backwards within a stage**, and starts again
    /// at a new one.
    /// (On `moved`, not the process's own record: other tests make worlds
    /// beside this one and write there.)
    #[test]
    fn a_stages_share_never_goes_back_and_a_new_stage_starts_from_its_own() {
        let (at, began) = moved(None, Stage::Seam, 0.5);
        assert!(began);
        assert_eq!(moved(Some(at), Stage::Seam, 0.3), ((Stage::Seam, 0.5), false));
        assert_eq!(moved(Some(at), Stage::Rivers, 0.1), ((Stage::Rivers, 0.1), true));
        assert_eq!(moved(None, Stage::Spawn, 7.0).0, (Stage::Spawn, 1.0));
    }
}
