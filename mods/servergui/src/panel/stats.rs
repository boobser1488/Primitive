//! The graphs: the server's counters, sampled once a second, as series over
//! the last ten minutes.
//!
//! The server keeps running totals (ticks, microseconds busy, bytes); a
//! rate is two samples and a division, the way the `[stats]` line works it
//! out (`stats_loop`). Nothing is added to the server to draw these but the
//! two byte counters it did not have.

use std::collections::VecDeque;

use primitive_server::admin::Sample;

/// Ten minutes of one sample a second.
pub const POINTS: usize = 600;

/// One graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Series {
    Tps,
    /// Milliseconds a tick worked, on average over the second.
    TickMs,
    Players,
    Chunks,
    Animals,
    Items,
    Arrows,
    MemoryMb,
    NetInKbs,
    NetOutKbs,
    WaterQueue,
    Fires,
}

impl Series {
    pub const ALL: [Series; 12] = [
        Series::Tps,
        Series::TickMs,
        Series::Players,
        Series::Chunks,
        Series::Animals,
        Series::Items,
        Series::Arrows,
        Series::MemoryMb,
        Series::NetInKbs,
        Series::NetOutKbs,
        Series::WaterQueue,
        Series::Fires,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Series::Tps => "ticks per second",
            Series::TickMs => "tick time, ms",
            Series::Players => "players",
            Series::Chunks => "loaded chunks",
            Series::Animals => "animals",
            Series::Items => "items on the ground",
            Series::Arrows => "arrows",
            Series::MemoryMb => "memory, MB",
            Series::NetInKbs => "network in, KB/s",
            Series::NetOutKbs => "network out, KB/s",
            Series::WaterQueue => "water queue",
            Series::Fires => "fires",
        }
    }
}

/// One second's worth, worked out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub secs: f64,
    pub tps: f32,
    pub tick_ms: f32,
    pub budget_ms: f32,
    pub players: f32,
    pub chunks: f32,
    pub animals: f32,
    pub items: f32,
    pub arrows: f32,
    pub memory_mb: Option<f32>,
    pub net_in_kbs: f32,
    pub net_out_kbs: f32,
    pub water_queue: f32,
    pub fires: f32,
}

impl Point {
    pub fn get(&self, series: Series) -> Option<f32> {
        Some(match series {
            Series::Tps => self.tps,
            Series::TickMs => self.tick_ms,
            Series::Players => self.players,
            Series::Chunks => self.chunks,
            Series::Animals => self.animals,
            Series::Items => self.items,
            Series::Arrows => self.arrows,
            Series::MemoryMb => return self.memory_mb,
            Series::NetInKbs => self.net_in_kbs,
            Series::NetOutKbs => self.net_out_kbs,
            Series::WaterQueue => self.water_queue,
            Series::Fires => self.fires,
        })
    }
}

#[derive(Default)]
pub struct Stats {
    last: Option<Sample>,
    pub points: VecDeque<Point>,
}

impl Stats {
    /// A new sample; a point once there are two to divide.
    pub fn push(&mut self, sample: Sample, memory: Option<u64>) {
        if let Some(prev) = &self.last {
            let seconds = (sample.secs - prev.secs).max(1e-3);
            let ticks = sample.ticks.saturating_sub(prev.ticks);
            let water = sample.queues.iter().filter(|(name, _)| *name == "water").map(|(_, n)| *n).sum::<usize>();
            self.points.push_back(Point {
                secs: sample.secs,
                tps: (ticks as f64 / seconds) as f32,
                tick_ms: if ticks == 0 {
                    0.0
                } else {
                    sample.tick_busy_micros.saturating_sub(prev.tick_busy_micros) as f32 / ticks as f32 / 1000.0
                },
                budget_ms: sample.tick_budget_ms,
                players: sample.players as f32,
                chunks: sample.loaded_chunks as f32,
                animals: sample.animals as f32,
                items: sample.items as f32,
                arrows: sample.arrows as f32,
                memory_mb: memory.map(|b| b as f32 / (1024.0 * 1024.0)),
                net_in_kbs: (sample.bytes_in.saturating_sub(prev.bytes_in) as f64 / seconds / 1024.0) as f32,
                net_out_kbs: (sample.bytes_out.saturating_sub(prev.bytes_out) as f64 / seconds / 1024.0) as f32,
                water_queue: water as f32,
                fires: sample.fires as f32,
            });
            if self.points.len() > POINTS {
                self.points.pop_front();
            }
        }
        self.last = Some(sample);
    }

    /// A series' values, oldest first, the seconds beside them.
    pub fn series(&self, series: Series) -> Vec<(f64, f32)> {
        self.points.iter().filter_map(|p| p.get(series).map(|v| (p.secs, v))).collect()
    }

    pub fn latest(&self) -> Option<&Point> {
        self.points.back()
    }
}
