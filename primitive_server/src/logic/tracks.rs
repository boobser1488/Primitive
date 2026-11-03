//! **The prints in the ground, as the server keeps them.**
//!
//! Who walked where is the server's to know -- it has every player's
//! position and every animal's -- so the prints are stamped here, one
//! [`Walker`] per body counting its steps, and kept in memory by chunk until
//! the weather has worn them out. They are never saved: a restart is a
//! clean snowfield, which is what five minutes would have made of it.
//! See `primitive_shared::tracks` for the rules both sides read, and for why
//! a print is the server's and not a client's invention.
//!
//! **What leaves here, and when.** Every print stamped is held for a fifth
//! of a second ([`FLUSH_SECONDS`]) and then sent, in one message a player,
//! to the players who hold its chunk (`Registry::subscribers`) -- never one
//! message a footfall to everybody. A player who is sent a chunk later is
//! sent its prints with it ([`Tracks::in_chunk`]), aged, so a trail found
//! four minutes after the deer is a four-minute trail.

use std::collections::{HashMap, VecDeque};
use primitive_shared::wrap::Row;

use primitive_shared::protocol::{EntityId, PlayerId};
use primitive_shared::tracks::{surface_under, Gait, Print, Walker, LIFETIME};
use primitive_shared::types::{BlockId, ChunkPos};

/// **The most prints the server keeps at once.**
///
/// A person walking leaves five or six prints a second and a deer walking
/// as many, so a dozen animals and a few players on snow for the whole of
/// five minutes is tens of thousands. Each costs some forty bytes kept and
/// twenty sent, and a chunk carries its prints to every player who is sent
/// it: an unbounded store is unbounded memory on the server *and* an
/// unbounded burst on the wire behind every chunk on a busy snowfield.
/// Sixteen thousand is a megabyte at most, and is well over what any one
/// player can see -- the client draws five hundred (`logic::tracks` on the
/// client). Past it the oldest prints go first, wherever they are, which is
/// the order the weather would have taken them in.
pub const MAX_PRINTS: usize = 16_384;

/// **The most prints one chunk keeps.** The same oldest-first rule inside one
/// chunk, so that a herd milling in one corral cannot take the whole store
/// from everybody else's trails, and so that what goes behind a chunk on the
/// wire is never more than a few kilobytes -- about what the chunk itself is.
pub const MAX_IN_CHUNK: usize = 512;

/// **How long fresh prints wait before they are sent.** A fifth of a second:
/// four ticks' prints in one message per player instead of a message every
/// tick -- or, worse, one a footfall, which is what a herd crossing a
/// snowfield would make of a naive send. A print that appears a fifth of a
/// second after the hoof lifted is one nobody sees appear late.
pub const FLUSH_SECONDS: f32 = 0.2;

/// Who a [`Walker`] belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mover {
    Player(PlayerId),
    Animal(EntityId),
}

/// One kept print: what was stamped, and the wear clock's reading when it
/// was.
#[derive(Debug, Clone, Copy)]
struct Kept {
    serial: u64,
    born: f64,
    print: Print,
}

#[derive(Default)]
pub struct Tracks {
    walkers: HashMap<Mover, Walker>,
    chunks: HashMap<ChunkPos, VecDeque<Kept>>,
    /// Every kept print's chunk and serial, oldest first: what the store's
    /// cap takes from. An entry whose print a chunk has already let go (its
    /// own cap, the weather) is skipped when it comes up.
    order: VecDeque<(ChunkPos, u64)>,
    /// Stamped since the last flush.
    fresh: Vec<(ChunkPos, u64)>,
    /// **The wear clock**: seconds of still air's wear since the server
    /// started. Weather runs it faster (`tracks::wear_rate`), so a print's
    /// age is this less the reading when it was stamped -- one subtraction,
    /// and no pass over every print each tick to age it.
    wear: f64,
    serial: u64,
    since_flush: f32,
    count: usize,
    /// Whether the bench's trail has been laid ([`Tracks::lay_bench_trail`]).
    laid: bool,
}

impl Tracks {
    pub fn new() -> Self {
        Self::default()
    }

    /// Wears every print by `seconds` of `weather`.
    pub fn wear(&mut self, seconds: f32, weather: primitive_shared::weather::Weather) {
        self.wear += f64::from(seconds * primitive_shared::tracks::wear_rate(weather));
    }

    /// **Moves time on for the prints alone**, by `seconds` of still air: the
    /// door a scenario takes to see five minutes of melting without playing
    /// five minutes (`Server::advance_tracks`), the way `advance_growth`
    /// grows a field.
    pub fn advance(&mut self, seconds: f32) {
        self.wear += f64::from(seconds.max(0.0));
        self.expire();
    }

    /// Moves `who` to `feet` and stamps whatever prints its feet leave.
    ///
    /// `gait` `None` is a body that leaves none (a fish, a snake); `grounded`
    /// false is one in the air, in the water or in a saddle. Each footfall
    /// is put on the ground under it by [`surface_under`] at the body's own
    /// height, so a foot that lands on turf, on stone, on a step or in a
    /// puddle leaves nothing and the next one on sand does.
    #[allow(clippy::too_many_arguments)]
    pub fn walk(
        &mut self,
        who: Mover,
        feet: (f64, f64, f64),
        dt: f32,
        grounded: bool,
        gait: Option<Gait>,
        wrap: primitive_shared::wrap::Wrap,
        block_at: impl Fn(i32, i32, i32) -> Option<BlockId>,
    ) {
        let Some(gait) = gait else {
            self.walkers.remove(&who);
            return;
        };
        let walker = self.walkers.entry(who).or_insert_with(|| Walker::new((feet.0, feet.2)));
        let mut falls = Vec::new();
        // The near way round a planet from where it last was, so a step over
        // the date line is a step and not a lap.
        let last = walker.last();
        let x = wrap.near(feet.0, Row::of(feet.2), last.0);
        walker.step((x, feet.2), dt, grounded, &gait, |fall| falls.push(fall));
        for fall in falls {
            let at = (wrap.wrap(fall.x, Row::of(fall.z)), feet.1, fall.z);
            let Some((cell, _, _)) = surface_under(at, &block_at) else {
                continue;
            };
            let print = Print::at((at.0, at.2), cell, fall.forward, gait.shape, gait.print, fall.foot, 0.0);
            self.keep(print);
        }
    }

    /// **`PRIMITIVE_TRACKS_LAID=<n>`: n prints laid round the first player
    /// there is**, once, as if people and animals had crossed the ground in
    /// front of them over the last five minutes -- the newest nearest.
    ///
    /// The bench's world, and a photograph's: a frame cost measured with five
    /// hundred prints on the screen needs five hundred prints there in a world
    /// nobody is walking in, and a phone cannot be walked
    /// ("Measuring, not guessing" in CLAUDE.md). The prints are laid by the
    /// game's own [`Walker`] along rows either side of the player, so they
    /// are spaced and turned the way a walk would put them; six shapes in
    /// turn, one a row.
    pub fn lay_bench_trail(
        &mut self,
        around: (f64, f64, f64),
        wrap: primitive_shared::wrap::Wrap,
        block_at: impl Fn(i32, i32, i32) -> Option<BlockId>,
    ) {
        use primitive_shared::animals::Species;
        if self.laid {
            return;
        }
        let Some(wanted) = std::env::var("PRIMITIVE_TRACKS_LAID").ok().and_then(|v| v.trim().parse::<usize>().ok()) else {
            self.laid = true;
            return;
        };
        // **Not until the ground in front of the player is there.** The first
        // tick a player is in, their chunks are still being made and every
        // cell reads as unloaded: laid then, the whole trail fell through
        // the world and the bench measured an empty snowfield.
        let ahead = ((around.0.floor() as i32), (around.1.floor() as i32), (around.2.floor() as i32 + 12));
        if [around.2.floor() as i32, ahead.2].iter().any(|&z| block_at(ahead.0, ahead.1 - 1, z).is_none()) {
            return;
        }
        let gaits = [
            Some(Gait::person(false, false)),
            Gait::of(Species::Deer, 1.0),
            Some(Gait::person(true, false)),
            Gait::of(Species::Horse, 1.0),
            Gait::of(Species::Wolf, 1.0),
            Gait::of(Species::Fowl, 1.0),
        ];
        let mut laid = Vec::new();
        let mut row = 0;
        while laid.len() < wanted && row < 200 {
            let Some(gait) = gaits[row % gaits.len()] else {
                row += 1;
                continue;
            };
            // Rows either side of the player in turn, nearest first, so
            // whichever way the sun throws their shadow it falls across a
            // trail -- the photograph the bench world exists for as well.
            let side = if row % 2 == 0 { 1.0 } else { -1.0 };
            let z = around.2 + side * (2.0 + (row / 2) as f64 * 1.4);
            let (from, step) = if (row / 2) % 2 == 0 { (around.0 - 24.0, 1.0) } else { (around.0 + 24.0, -1.0) };
            let mut walker = Walker::new((from, z));
            let dt = 0.05;
            for tick in 1..=((48.0 / (f64::from(gait.walk) * f64::from(dt))) as usize) {
                let x = from + step * f64::from(gait.walk) * f64::from(dt) * tick as f64;
                walker.step((x, z), dt, true, &gait, |fall| laid.push((fall, gait)));
            }
            row += 1;
        }
        laid.truncate(wanted);
        let total = laid.len().max(1);
        let mut kept = 0;
        for (index, (fall, gait)) in laid.into_iter().enumerate() {
            let x = wrap.wrap(fall.x, Row::of(fall.z));
            let column = (x.floor() as i32, fall.z.floor() as i32);
            let Some(feet) = (-8..=4).rev().find_map(|dy| {
                let y = around.1.floor() as i32 + dy;
                let block = block_at(column.0, y, column.1)?;
                (block != primitive_shared::types::BLOCK_AIR)
                    .then(|| (x, f64::from(primitive_shared::tracks::print_height(y, block)), fall.z))
            }) else {
                continue;
            };
            let Some((cell, _, _)) = surface_under(feet, &block_at) else {
                continue;
            };
            // The newest in the rows nearest the player, the oldest four and a
            // half minutes old at the back, so a picture shows every age.
            let age = 270.0 * index as f32 / total as f32;
            self.keep(Print::at((x, fall.z), cell, fall.forward, gait.shape, gait.print, fall.foot, age));
            kept += 1;
        }
        // **Done only once something was laid.** Where the player first
        // stands on their feet is not always where they stay -- a scenario's
        // player is set down on the plaza and then walked to the snow, and a
        // saved player is put back where they were a moment after joining --
        // and a trail laid over turf is a trail of nothing that never comes
        // again. One line says where it went, so a measurement taken with it
        // says on its face what was on the screen.
        if kept > 0 {
            self.laid = true;
            println!("[tracks] laid {kept} prints round ({:.0}, {:.0}, {:.0})", around.0, around.1, around.2);
        }
    }

    /// Forgets the walkers of everybody `here` says is gone.
    pub fn forget(&mut self, here: impl Fn(&Mover) -> bool) {
        self.walkers.retain(|who, _| here(who));
    }

    /// Lays a print down as it is, aged by its own `age`: the stamping
    /// above, and the bench's laid trail (`PRIMITIVE_TRACKS_LAID`).
    pub fn keep(&mut self, print: Print) {
        let pos = ChunkPos::from_world(print.x, print.z);
        self.serial += 1;
        let serial = self.serial;
        let born = self.wear - f64::from(print.age_seconds());
        let chunk = self.chunks.entry(pos).or_default();
        chunk.push_back(Kept { serial, born, print: Print { age: 0, ..print } });
        self.count += 1;
        if chunk.len() > MAX_IN_CHUNK {
            chunk.pop_front();
            self.count -= 1;
        }
        self.order.push_back((pos, serial));
        self.fresh.push((pos, serial));
        while self.count > MAX_PRINTS {
            let Some((pos, serial)) = self.order.pop_front() else {
                break;
            };
            if let Some(chunk) = self.chunks.get_mut(&pos) {
                if chunk.front().is_some_and(|kept| kept.serial == serial) {
                    chunk.pop_front();
                    self.count -= 1;
                }
                if chunk.is_empty() {
                    self.chunks.remove(&pos);
                }
            }
        }
    }

    /// Drops every print the weather has worn out. Prints in a chunk are
    /// kept in the order they were stamped, so this pops fronts and costs
    /// nothing for a chunk with nothing to let go.
    fn expire(&mut self) {
        let now = self.wear;
        let mut emptied = Vec::new();
        for (pos, chunk) in &mut self.chunks {
            while chunk.front().is_some_and(|kept| now - kept.born >= f64::from(LIFETIME)) {
                chunk.pop_front();
                self.count -= 1;
            }
            if chunk.is_empty() {
                emptied.push(*pos);
            }
        }
        for pos in emptied {
            self.chunks.remove(&pos);
        }
        // ...and the cap's list of whatever just went. A chunk lets its prints
        // go oldest first, so an entry is still a print exactly while its
        // chunk's oldest is no newer than it -- and what the weather took is
        // at the front of the list, where this stops at the first that is not.
        while let Some(&(pos, serial)) = self.order.front() {
            if self.chunks.get(&pos).is_some_and(|chunk| chunk.front().is_some_and(|kept| kept.serial <= serial)) {
                break;
            }
            self.order.pop_front();
        }
    }

    fn aged(&self, kept: &Kept) -> Print {
        let age = ((self.wear - kept.born).max(0.0) * 10.0).round();
        Print { age: age.min(f64::from(u16::MAX)) as u16, ..kept.print }
    }

    /// **Whether a batch is due**, counting `dt` toward [`FLUSH_SECONDS`].
    pub fn flush_due(&mut self, dt: f32) -> bool {
        self.since_flush += dt;
        if self.since_flush < FLUSH_SECONDS {
            return false;
        }
        self.since_flush = 0.0;
        true
    }

    /// **The prints stamped since the last batch**, by chunk, aged, with the
    /// worn-out ones let go first. What the tick sends to each chunk's
    /// holders.
    pub fn take_fresh(&mut self) -> HashMap<ChunkPos, Vec<Print>> {
        self.expire();
        let mut out: HashMap<ChunkPos, Vec<Print>> = HashMap::new();
        for (pos, serial) in std::mem::take(&mut self.fresh) {
            let Some(chunk) = self.chunks.get(&pos) else {
                continue;
            };
            // The newest are at the back, and a fresh print is one of them.
            if let Some(kept) = chunk.iter().rev().find(|kept| kept.serial == serial) {
                out.entry(pos).or_default().push(self.aged(kept));
            }
        }
        out
    }

    /// Every print in `pos` that has not worn out, aged: what goes behind
    /// the chunk to a player it is sent to.
    pub fn in_chunk(&self, pos: ChunkPos) -> Vec<Print> {
        let Some(chunk) = self.chunks.get(&pos) else {
            return Vec::new();
        };
        chunk
            .iter()
            .filter(|kept| self.wear - kept.born < f64::from(LIFETIME))
            .map(|kept| self.aged(kept))
            .collect()
    }

    /// How many prints are kept.
    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Every kept print, aged. For tests and scenarios.
    pub fn all(&self) -> Vec<Print> {
        let mut out: Vec<Print> = self.chunks.values().flatten().map(|kept| self.aged(kept)).collect();
        out.retain(|print| print.age_seconds() < LIFETIME);
        out
    }
}

#[cfg(test)]
#[path = "tracks_tests.rs"]
mod tests;
