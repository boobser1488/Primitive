//! The rooms players stand in, remembered, and the warmth each room holds.
//!
//! The rules are `primitive_shared::shelter`'s. What is here is the two
//! things rules cannot keep: a cache of which room a cell is in, so the
//! walk is not paid for twice a second per player, and the warmth a room
//! has soaked up from a fire, so a room can still be warm after the fire
//! has gone out.
//!
//! ## Why a cache, and why this one
//!
//! A room is a flood fill of up to `wildfire::ROOM_MAX_CELLS` cells, each
//! of which asks up to six cells above it whether there is a ceiling: a few
//! thousand block reads, each through a shard lock. The warmth is sampled
//! every `climate::SAMPLE_INTERVAL_SECS` per player, and a player standing
//! in their hut stands in the same cell for minutes. So the answer is kept
//! per cell, with the world's edit count at the time, and thrown away when
//! an edit lands near the room (`World::edited_since`) or when it is older
//! than [`ROOM_TTL`].
//!
//! Rejected: invalidating by listening for block changes. Every mechanic
//! that edits the world would have to say so, and one that forgot -- the
//! fire eating a wall, sand pouring through a roof -- would leave a room
//! sealed that is open. The world's own journal cannot forget.
//!
//! Rejected: surveying on the comfort's slower clock (`comfort::SURVEY_SECONDS`)
//! and no cache. A door shut is warmth the player should feel within the
//! half second everything else about warmth is felt in; four seconds of a
//! draught through a door already shut is a bug report.
//!
//! ## Why the warmth is kept here and not on the player
//!
//! It belongs to the room. A player who lights a fire, goes out for wood
//! and comes back should find the room as warm as the fire and the walls
//! left it -- not as warm as they last felt it, and not cold because they
//! were not there to watch it. So it is kept by room, with the world day it
//! was last true, and decays when it is next asked about (`shelter::afterglow`)
//! rather than on a tick nobody needs.
//!
//! Not saved. It is at most a few minutes of warmth, and a restart that
//! forgets it costs a player a cold quarter of an hour in a room whose fire
//! is out anyway.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use primitive_shared::raft::Wind;
use primitive_shared::shelter::{afterglow, survey, Room};
use primitive_shared::wildfire::ROOM_MAX_RISE;

use crate::logic::world::World;

type Cell = (i32, i32, i32);
type Key = ((i32, i32, i32), u32, u16, u16);

/// How long a cached room is trusted without being looked at again, edits
/// or no edits.
///
/// Half a minute. The edit journal covers every change inside the box the
/// room was found in; this covers the room that was *not* found -- a hall
/// too big to be a room, whose far end is outside any box worth keeping --
/// and anything the journal has forgotten. One walk per player per half
/// minute is nothing.
pub const ROOM_TTL: Duration = Duration::from_secs(30);

/// How far round a cell that is not in a room an edit still matters, in
/// blocks. A roof laid within this of where somebody stands can make the
/// open air they were in a room.
const OPEN_AIR_REACH: i32 = 8;

/// The most cells remembered at once. Past it the cache starts again, which
/// costs one walk per player standing in a room.
const MOST_ROOMS: usize = 4096;

/// The most rooms whose warmth is remembered. Past it the cold ones go.
const MOST_WARM_ROOMS: usize = 1024;

/// Warmth under this is no warmth, and is forgotten.
const COLD: f32 = 0.005;

struct Cached {
    room: Option<Arc<Room>>,
    serial: u64,
    low: Cell,
    high: Cell,
    at: Instant,
}

#[derive(Default)]
pub struct Shelters {
    rooms: HashMap<Cell, Cached>,
    /// Room -> (the share of a hearth's warmth it held, the world day it
    /// held it, how long it holds it).
    warmth: HashMap<Key, (f32, f64, f32)>,
    /// Walks taken, for the tests and the stats: how often the cache failed.
    pub walks: u64,
}

impl Shelters {
    pub fn new() -> Self {
        Self::default()
    }

    /// The room the cell `feet` is in, if it is in one, walked again only
    /// when it has to be.
    pub fn room_at(&mut self, world: &World, feet: Cell) -> Option<Arc<Room>> {
        if let Some(cached) = self.rooms.get(&feet) {
            if cached.at.elapsed() < ROOM_TTL && !world.edited_since(cached.serial, cached.low, cached.high) {
                return cached.room.clone();
            }
        }
        // Taken before the walk, so an edit that lands during it makes the
        // answer stale rather than slipping in under it.
        let serial = world.edit_serial();
        let unloaded = std::cell::Cell::new(false);
        let room = survey(
            |x, y, z| {
                let block = world.cached_block(x, y, z);
                if block.is_none() {
                    unloaded.set(true);
                }
                block
            },
            feet,
        );
        self.walks += 1;
        // **A room that was not found because the world round it was not
        // loaded is not remembered**: it is the answer to a question about
        // blocks nobody has yet, and the edit journal cannot say when they
        // arrive -- loading a chunk is not an edit.
        if unloaded.get() {
            return room.map(Arc::new);
        }
        let top = feet.1 - 1 + ROOM_MAX_RISE + 1;
        let (low, high) = match &room {
            // Two past the walls: the walk looks at the neighbours of what
            // is beyond each gap (`shelter::survey`), and a block laid there
            // changes whether that gap is a smoke hole.
            Some(room) => {
                let (low, high) = room.bounds;
                ((low.0 - 2, feet.1 - 1, low.2 - 2), (high.0 + 2, top, high.2 + 2))
            }
            None => (
                (feet.0 - OPEN_AIR_REACH, feet.1 - 1, feet.2 - OPEN_AIR_REACH),
                (feet.0 + OPEN_AIR_REACH, top, feet.2 + OPEN_AIR_REACH),
            ),
        };
        if self.rooms.len() >= MOST_ROOMS {
            self.rooms.clear();
        }
        let room = room.map(Arc::new);
        self.rooms.insert(feet, Cached { room: room.clone(), serial, low, high, at: Instant::now() });
        room
    }

    /// The share of a hearth's warmth this room still holds on world day
    /// `now`: nought for a room nobody has warmed.
    pub fn warmth(&self, room: &Room, now: f64) -> f32 {
        self.warmth
            .get(&room.key)
            .map(|&(share, then, holds)| afterglow(share, (now - then).max(0.0) as f32, holds))
            .unwrap_or(0.0)
    }

    /// A sample found `hearth` of a fire's warmth in this room: remember
    /// whichever is more, that or what the walls were still holding.
    pub fn warmed(&mut self, room: &Room, wind: Wind, hearth: f32, now: f64) {
        let held = self.warmth(room, now).max(if hearth.is_finite() { hearth.clamp(0.0, 1.0) } else { 0.0 });
        if held < COLD {
            self.warmth.remove(&room.key);
            return;
        }
        if self.warmth.len() >= MOST_WARM_ROOMS && !self.warmth.contains_key(&room.key) {
            self.warmth.retain(|_, &mut (share, then, holds)| afterglow(share, (now - then).max(0.0) as f32, holds) >= COLD);
            if self.warmth.len() >= MOST_WARM_ROOMS {
                return;
            }
        }
        self.warmth.insert(room.key, (held, now, room.holds_days(wind)));
    }
}

#[cfg(test)]
#[path = "shelters_tests.rs"]
mod tests;
