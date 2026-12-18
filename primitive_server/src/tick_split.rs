//! **Where a tick's milliseconds went, phase by phase**
//! (`PRIMITIVE_TICK_SPLIT=1`): the server's `[cpu]` line.
//!
//! `Metrics::tick_busy_micros` says how long a tick worked and nothing about
//! on what, and "the server is slow" with a swamp, a forest fire and four
//! players in it has a dozen suspects. This times the tick loop's own phases
//! -- the ones its `// --- ... ---` comments already name -- into one
//! counter each, so a measurement says which of them to read first. It is
//! the client's `PRIMITIVE_CPU_SPLIT` for the other half of the process,
//! and for the same reason: no profiler on this machine, and none on a
//! phone running its world in-process.
//!
//! **Off, it costs a relaxed load a tick and a branch a phase.** On, it is
//! one clock read a phase -- twenty-odd a tick, a microsecond in fifty
//! thousand. Nothing the tick decides reads it, so a run with it on steps
//! the same world as a run without.
//!
//! Rejected: timing each `logic::` system inside itself. The tick's phases
//! are where the locks are taken and the results sent, and a system timed
//! from inside would leave its lock waits and its sending out -- which is
//! exactly the part a slow tick has been found in before (`EntityGrid`).

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use crate::Context;

/// The tick loop's phases, in the order it runs them. A phase is billed
/// from the previous mark to its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickPhase {
    /// The plugins', the owner's rules' and the Rust mods' every-tick hooks.
    Hooks,
    /// Felled trees landing.
    Trees,
    /// The falling blocks and every registered mechanic -- the water.
    Cells,
    /// The sky stepping, and the drought telling it.
    Sky,
    /// Rain into pools, spills soaking away, the year's ice, the bodies on
    /// it, the snow and the rain on the boards.
    Weather,
    /// The ground moving on its own, and the dry summer on the land.
    Ground,
    /// Rafts and whoever stands on them.
    Rafts,
    /// Dropped items and tumbleweeds.
    Items,
    /// Fires, and everything stepped beside them: growth, carrion, the kilns,
    /// the racks, the peat, the walls.
    Fires,
    /// Food going off, the caches, the vermin.
    Food,
    /// The animals, and what their step hands back.
    Animals,
    /// Riders, arrows, prints in the ground.
    Arrows,
    /// The entity grid every snapshot is cut from.
    EntityGrid,
    /// Each player's snapshot and entity update.
    Snapshots,
    /// Each player's body: breath, warmth, the anticheat's bill, the
    /// survival that is not the client's to say.
    Bodies,
    /// Keepalives and the clock's sync.
    Keepalive,
}

impl TickPhase {
    pub const ALL: [TickPhase; 16] = [
        TickPhase::Hooks,
        TickPhase::Trees,
        TickPhase::Cells,
        TickPhase::Sky,
        TickPhase::Weather,
        TickPhase::Ground,
        TickPhase::Rafts,
        TickPhase::Items,
        TickPhase::Fires,
        TickPhase::Food,
        TickPhase::Animals,
        TickPhase::Arrows,
        TickPhase::EntityGrid,
        TickPhase::Snapshots,
        TickPhase::Bodies,
        TickPhase::Keepalive,
    ];

    pub fn name(self) -> &'static str {
        match self {
            TickPhase::Hooks => "hooks",
            TickPhase::Trees => "trees",
            TickPhase::Cells => "cells",
            TickPhase::Sky => "sky",
            TickPhase::Weather => "weather",
            TickPhase::Ground => "ground",
            TickPhase::Rafts => "rafts",
            TickPhase::Items => "items",
            TickPhase::Fires => "fires",
            TickPhase::Food => "food",
            TickPhase::Animals => "animals",
            TickPhase::Arrows => "arrows",
            TickPhase::EntityGrid => "grid",
            TickPhase::Snapshots => "snapshots",
            TickPhase::Bodies => "bodies",
            TickPhase::Keepalive => "keepalive",
        }
    }
}

/// The counters, one a phase, in nanoseconds summed over every tick timed.
/// Nanoseconds and not the busy counter's microseconds: most phases of a
/// quiet tick are under one, and a sum of truncated microseconds is a sum
/// of noughts.
#[derive(Default)]
pub struct TickSplitTotals {
    pub on: std::sync::atomic::AtomicBool,
    pub ticks: AtomicU64,
    pub nanos: [AtomicU64; TickPhase::ALL.len()],
}

impl TickSplitTotals {
    /// Whether the environment asked for the split
    /// (`PRIMITIVE_TICK_SPLIT=1`): read once, when the server starts.
    pub fn from_environment() -> Self {
        let totals = Self::default();
        let on = std::env::var("PRIMITIVE_TICK_SPLIT").is_ok_and(|v| v.trim() == "1");
        totals.on.store(on, Ordering::Relaxed);
        totals
    }

    /// The sums so far, in milliseconds a phase, and the ticks they cover.
    pub fn read(&self) -> (u64, Vec<(&'static str, f64)>) {
        let ticks = self.ticks.load(Ordering::Relaxed);
        let phases = TickPhase::ALL
            .iter()
            .map(|&p| (p.name(), self.nanos[p as usize].load(Ordering::Relaxed) as f64 / 1e6))
            .collect();
        (ticks, phases)
    }

    /// One line: each phase's mean milliseconds a tick, largest first.
    pub fn line(&self) -> String {
        let (ticks, mut phases) = self.read();
        let per = ticks.max(1) as f64;
        phases.sort_by(|a, b| b.1.total_cmp(&a.1));
        let total: f64 = phases.iter().map(|p| p.1).sum::<f64>() / per;
        let parts: Vec<String> = phases
            .iter()
            .filter(|p| p.1 > 0.0)
            .map(|(name, ms)| format!("{name} {:.3}", ms / per))
            .collect();
        format!("[tick] {ticks} ticks, {total:.3} ms/tick: {}", parts.join(" "))
    }
}

/// The running clock of one tick: where the last mark was.
pub(crate) struct TickSplit {
    on: bool,
    at: Instant,
}

impl TickSplit {
    pub(crate) fn new() -> Self {
        TickSplit { on: false, at: Instant::now() }
    }

    /// The tick starts: whether it is timed is asked once, here.
    pub(crate) fn start(&mut self, ctx: &Context) {
        self.on = ctx.metrics.tick_split.on.load(Ordering::Relaxed);
        if self.on {
            self.at = Instant::now();
            ctx.metrics.tick_split.ticks.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Everything since the last mark was `phase`.
    #[inline]
    pub(crate) fn mark(&mut self, ctx: &Context, phase: TickPhase) {
        if self.on {
            let now = Instant::now();
            let spent = now.saturating_duration_since(self.at).as_nanos() as u64;
            ctx.metrics.tick_split.nanos[phase as usize].fetch_add(spent, Ordering::Relaxed);
            self.at = now;
        }
    }
}
