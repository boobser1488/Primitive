//! Fishing, on the server: which cells are traps and what goes into them,
//! and who has a line in the water.
//!
//! The rules both sides agree on -- what water holds a fish, what a trap
//! and a rod each want of it, how the hour and the sky move a bite -- are in
//! `primitive_shared::fishing`, with the argument for having exactly these
//! two ways. This is the part only the authority has: the clock, the rolls
//! and the list of where the traps are.
//!
//! ## Where a trap's fish are, and where the trap is
//!
//! **The fish are in the block**, in the variant (`types::trap_catch`), so a
//! full trap is full on the wire, in the save and after a crash with no file
//! of its own for the count. **Which cells are traps is here**, in a set
//! saved to `traps.bin`, because the clock has to find them and the world
//! cannot be asked: a scan of the loaded chunks for traps four times a day is
//! the hundred million cells `logic::carrion` already declined to walk to
//! find, usually, nothing.
//!
//! A trap joins the way a carcass does -- through `notify_mechanics`, so
//! setting one is the edit that lists it -- and a trap this server has never
//! heard of (one from a world saved before the file, or one set by a mod)
//! joins the first time anything happens in its cell.
//!
//! ## A trap nobody is near still fishes
//!
//! **Unlike a carcass, which keeps where nobody has loaded it.** Rot that
//! stops out of sight is a favour; a trap that stops out of sight is a trap
//! that only works while you stand beside it, which is the one thing a trap
//! is for not doing. So a step that finds a trap's chunk unloaded is *owed*
//! ([`OWED_STEPS_MAX`]), and rolled the next time the chunk is there -- in
//! the water it is in then, which is the only water there is to ask.
//!
//! ## A line in the water
//!
//! A cast is held here, by player, and is not saved: a line does not outlive
//! the session of the hand holding it. It lands its fish on its own when the
//! roll comes up, and it ends when the fisher lets go of it -- another slot
//! in the hand, a walk away past `fishing::CAST_HOLDS`, the float's cell no
//! longer water, the player gone. Each of those is a rule the client
//! mirrors to stop drawing the float, from the same shared function.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use primitive_shared::animals::Species;
use primitive_shared::fishing::{Size, Strike, TRAP_HOLDS};
use primitive_shared::protocol::{BlockChange, PlayerId};
use primitive_shared::types::{block_kind, trap_catch, trap_holding, BlockId, BLOCK_FISH_TRAP};
use primitive_shared::{saltpan, snare};
use serde::{Deserialize, Serialize};

use crate::logic::rng::Rng;

/// What the place a set thing stands in is like, for one step of the clock:
/// the three things this list steps, each asking its own question of the
/// world (the tick's `fill_traps` asks it).
///
/// **One list for all three, and not a list each.** A snare and a salt pan
/// are set and walked away from exactly as a fish trap is -- they fill on the
/// rot clock, they must go on filling in a chunk nobody has loaded, and they
/// join the list when they are set -- and the list, its file and its owed
/// steps are already that. A second and third `traps.bin` would be the same
/// code twice more with a different block in it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Setting {
    /// A fish trap: the chance of a fish this step (`fishing::trap_chance`).
    Water(f32),
    /// A snare: the chance of a hare this step (`snare::catch_chance`).
    Ground(f32),
    /// A salt pan: the sky over it this step (`saltpan::step`).
    Sky { rained_on: bool, roofed: bool, air_c: f32 },
}

/// Is this something the list steps: a fish trap, a snare, a salt pan?
pub fn is_listed(block: BlockId) -> bool {
    block_kind(block) == BLOCK_FISH_TRAP || snare::is_snare(block) || saltpan::is_pan(block)
}

/// Its own version, independent of the world's.
const SAVE_FORMAT_VERSION: u32 = 1;

/// Where a trap is, in world cells.
pub type TrapPos = (i32, i32, i32);

/// **How many steps a trap out of sight is owed, at most**: three days.
///
/// Enough that a trap left by a camp a player walked away from for a long
/// evening is as full on their return as if they had stayed. Not unbounded,
/// because an owed count is a promise kept in a file, and a trap on a server
/// nobody visited for a year owes nothing a cap of three days would not
/// already have filled.
pub const OWED_STEPS_MAX: u8 = 12;

/// Where a line is in its life.
///
/// **A line has six states and a strike hooks a fish in two of them**,
/// which is what makes the strike a decision rather than a key to hold:
/// striking while it waits or trembles is striking at nothing and ends the
/// cast, striking on the dip or the take hooks the fish, and reeling means
/// something only in `Fighting`. See `fishing::Bite` for why the bite is
/// three movements and not the one dip it was.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    /// The float is still landing. Seconds left of it.
    Settling(f32),
    /// On the water, waiting. `Cast::bite_in` is counting down.
    Waiting,
    /// **Trembling**: a fish is nosing the bait. Seconds left of it, and
    /// whether it will come to nothing -- decided when it starts, so the
    /// tremble a player watches is the tremble that was rolled.
    Nibbling { left: f32, nothing: bool },
    /// **Half under**: it has the bait. Seconds left of it.
    Dipping(f32),
    /// **Under, and going**: it has turned with the bait. Seconds left
    /// before it is eaten.
    Taking(f32),
    /// On, and being fought.
    Fighting(primitive_shared::fishing::Fight),
}

impl Phase {
    /// The byte the wire carries (`protocol::ServerMessage::Line`).
    ///
    /// A number rather than the enum itself, because the enum holds a
    /// `Fight` -- five floats of server-side state that no client has any
    /// business seeing, and that would pin the fight's shape to the protocol
    /// version the day anybody tunes it.
    ///
    /// **The two new movements are new numbers, appended**, and the dip keeps
    /// the byte it had: a client that knew one "under" reads the dip as
    /// under, and an unknown byte is read as waiting
    /// (`logic::fishing::Phase::of_code` in the client) -- a still float,
    /// never a float that invites a strike at nothing.
    pub fn code(self) -> u8 {
        match self {
            Phase::Settling(_) => 0,
            Phase::Waiting => 1,
            Phase::Dipping(_) => 2,
            Phase::Fighting(_) => 3,
            Phase::Nibbling { .. } => 4,
            Phase::Taking(_) => 5,
        }
    }

    /// Is a fish holding the bait -- will a strike now hook it?
    pub fn is_bitten(self) -> bool {
        matches!(self, Phase::Dipping(_) | Phase::Taking(_))
    }
}

/// A line in the water.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cast {
    /// The cell of water the float is on.
    pub float: (i32, i32, i32),
    /// The pack slot the rod was in when it was cast. Another slot selected
    /// is the rod put down.
    pub slot: usize,
    /// Seconds until a fish takes it.
    pub bite_in: f32,
    /// The average wait this water gives (`fishing::rod_wait_seconds`), kept
    /// so a bite that was missed can be rolled again without surveying the
    /// water a second time -- and so the water is judged as it was when the
    /// line went in, which is the hour the player chose.
    pub mean: f32,
    /// What is on the hook, and the slot it came out of. `None` is a bare
    /// hook, which still fishes (`fishing::BARE_HOOK`).
    pub bait: Option<(usize, primitive_shared::fishing::Bait)>,
    /// Which fish is on it and how big, rolled when the bite comes rather
    /// than at the cast: the roll has to see the bait that is on the hook
    /// *now*, and a cast can outlive several baits.
    pub hooked: Option<(primitive_shared::animals::Species, primitive_shared::fishing::Size)>,
    /// What the water is, to a fish (`fishing::Habitat`), read when the
    /// line went in: a property of the place, so once is enough.
    pub habitat: primitive_shared::fishing::Habitat,
    /// How fished-out the spot was when the line went in: what takes the
    /// big fish first (`fishing::size_odds`).
    pub taken: f32,
    /// How much of the rod's life was left when it was cast, 0..1: where
    /// its line parts (`fishing::line_limit`).
    pub rod_left: f32,
    pub phase: Phase,
    /// Is the hand pulling? `protocol::ClientMessage::Reel`.
    pub reeling: bool,
    /// How well this water fishes, for the client to twitch the float by.
    pub liveliness: u8,
    /// When the fisher's connection began. A player id is a connection
    /// number handed out again once it is free, and a cast must not be
    /// inherited by whoever joins next with the same number.
    pub joined_at: Instant,
}

/// What happened to a line in one step, for the server to act on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CastEvent {
    /// The float has finished landing and is on the water, waiting.
    ///
    /// **Said, and it was not.** The line went from landing to waiting in
    /// silence, so the client's float stayed "landing" until the first bite
    /// -- and a landing float does not twitch, so the liveliness the server
    /// sent with the cast, which is the whole of how a player reads a spot
    /// before anything bites (`logic::fishing::TWITCHES_A_SECOND` in the
    /// client), was never drawn at all.
    Settled,
    /// The float began to tremble: a fish is at the bait.
    Nibbled,
    /// The tremble came to nothing and the float is still again. Nothing
    /// was eaten.
    LeftIt,
    /// The float went half under: a fish has the bait and the strike
    /// window is open.
    Dipped,
    /// ...and under and away: the last of the window.
    Took,
    /// The window closed with no strike. **The bait is gone** -- something
    /// ate it -- and the line goes back to waiting.
    Missed,
    /// The fish is at the bank: which, and how big.
    Landed(primitive_shared::animals::Species, primitive_shared::fishing::Size),
    /// The line parted or the hook pulled out, with this on it.
    Lost(primitive_shared::animals::Species, primitive_shared::fishing::Size),
    /// The fisher let go of it: another slot, a walk away, a drained pond.
    Ended,
    /// A fight is on and the strain has moved.
    Straining,
}

/// The rolls one line may need in one step. See `Fishing::step_casts`.
#[derive(Debug, Clone, Copy)]
struct Rolls {
    wait: f32,
    which: f32,
    size: f32,
    nibble: f32,
    nothing: f32,
}

/// A fish breaking the surface: where (on the surface over it), what, and
/// whether it came clean out. See `Fishing::rises`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rise {
    pub at: (f32, f32, f32),
    pub species: Species,
    pub leap: bool,
}

/// Every trap and every line.
pub struct Fishing {
    /// Trap -> steps of the clock it is owed from while it was not loaded.
    traps: HashMap<TrapPos, u8>,
    /// Cells that changed and have not been looked at. The `CellMechanic`
    /// contract: queued here, never a world read.
    pending: Vec<TrapPos>,
    casts: HashMap<PlayerId, Cast>,
    /// How hard each spot has been fished lately: the count of fish taken
    /// out of it, and when that count was last touched
    /// (`fishing::pressure_factor`).
    ///
    /// **Not saved, and that is a decision.** A spot forgives a fish every
    /// twenty minutes (`fishing::SPOT_RECOVERS_SECONDS`), so the whole life
    /// of an entry is shorter than an evening; a file for it would be a
    /// second save format, a second version number and a second migration,
    /// to make a restart of the server stop forgiving a pool it was going to
    /// forgive anyway. The one thing it buys somebody determined enough to
    /// restart a world between casts is two minutes of fishing.
    pressure: HashMap<TrapPos, (f32, Instant)>,
    dirty: bool,
    rng: Rng,
}

impl Default for Fishing {
    fn default() -> Self {
        Self::new()
    }
}

impl Fishing {
    pub fn new() -> Self {
        Self {
            traps: HashMap::new(),
            pending: Vec::new(),
            casts: HashMap::new(),
            pressure: HashMap::new(),
            dirty: false,
            rng: Rng::from_clock(),
        }
    }

    /// The same, with a stated seed, for a test that wants the same fish
    /// twice.
    pub fn seeded(seed: u64) -> Self {
        Self {
            rng: Rng::seeded(seed),
            ..Self::new()
        }
    }

    /// How long this cast waits for its bite: an exponential round `mean`
    /// seconds, never under `fishing::ROD_SHORTEST_SECONDS`. **Memoryless on
    /// purpose** -- see `cast` -- and rolled here so the line and the trap
    /// draw from one stream.
    pub fn roll_wait(&mut self, mean: f32) -> f32 {
        // 1 - u is in (0, 1], so the logarithm is finite.
        let u = 1.0 - self.rng.next_f32();
        (-u.ln() * mean).max(primitive_shared::fishing::ROD_SHORTEST_SECONDS)
    }

    /// A roll in `0..n`.
    pub fn roll_below(&mut self, n: u32) -> u32 {
        self.rng.below(n)
    }

    /// A roll in `0..1`, for which fish took the bait
    /// (`fishing::rod_species`).
    pub fn roll_unit(&mut self) -> f32 {
        self.rng.next_f32()
    }

    /// How many traps this server knows of. Reported in `/stats`-shaped
    /// places and read by the tests.
    pub fn traps(&self) -> usize {
        self.traps.len()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// A cell changed. Queued; the world is not ours to read here.
    pub fn on_block_changed(&mut self, gx: i32, gy: i32, gz: i32) {
        self.pending.push((gx, gy, gz));
    }

    /// Reconciles the queue against the world: a trap joins, and a cell that
    /// stopped being one -- lifted, broken, built over -- leaves.
    ///
    /// Every tick, on a budget, as the carrion's is: the queue is every edit
    /// in the world and nearly none of them are traps.
    pub fn reconcile(&mut self, budget: usize, mut block_at: impl FnMut(TrapPos) -> Option<BlockId>) {
        let batch: Vec<TrapPos> = self.pending.drain(..budget.min(self.pending.len())).collect();
        for at in batch {
            let Some(block) = block_at(at) else { continue };
            match (is_listed(block), self.traps.contains_key(&at)) {
                (true, false) => {
                    self.traps.insert(at, 0);
                    self.dirty = true;
                }
                (false, true) => {
                    self.traps.remove(&at);
                    self.dirty = true;
                }
                _ => {}
            }
        }
    }

    /// One step of the rot clock over every trap. Hands back the traps that
    /// changed, as the blocks to write.
    ///
    /// `read` answers what is in the cell and what the place is like for
    /// whatever is set there ([`Setting`]): `None` for a chunk nobody has
    /// loaded, which is owed the step rather than skipped -- a snare and a
    /// salt pan on the same terms as a fish trap, because each is a thing
    /// set and walked away from.
    pub fn step_traps(&mut self, mut read: impl FnMut(TrapPos) -> Option<(BlockId, Setting)>) -> Vec<BlockChange> {
        let mut changes = Vec::new();
        let mut gone = Vec::new();
        let rng = &mut self.rng;
        for (&at, owed) in self.traps.iter_mut() {
            let Some((block, setting)) = read(at) else {
                if *owed < OWED_STEPS_MAX {
                    *owed += 1;
                    self.dirty = true;
                }
                continue;
            };
            if !is_listed(block) {
                gone.push(at);
                continue;
            }
            let steps = 1 + u32::from(*owed);
            if *owed > 0 {
                *owed = 0;
                self.dirty = true;
            }
            let mut now = block;
            for _ in 0..steps {
                now = match (block_kind(now), setting) {
                    (BLOCK_FISH_TRAP, Setting::Water(chance)) => {
                        let fish = trap_catch(now);
                        if fish < TRAP_HOLDS && rng.chance(chance) {
                            trap_holding(fish + 1)
                        } else {
                            now
                        }
                    }
                    (_, Setting::Ground(chance)) if snare::is_snare(now) => snare::step(now, chance, rng.next_f32()),
                    (_, Setting::Sky { rained_on, roofed, air_c }) if saltpan::is_pan(now) => {
                        saltpan::step(now, rained_on, roofed, air_c)
                    }
                    // A setting that does not fit the thing -- the world
                    // changed between the read and here -- changes nothing.
                    _ => now,
                };
            }
            if now != block {
                changes.push(BlockChange {
                    global_x: at.0,
                    global_y: at.1,
                    global_z: at.2,
                    block_id: now,
                });
            }
        }
        for at in gone {
            self.traps.remove(&at);
            self.dirty = true;
        }
        changes
    }

    /// Puts a line in the water for `player`, replacing any they had.
    ///
    /// A second cast is a new roll, and that costs nothing and buys nothing:
    /// the wait is memoryless (`fishing::rod_wait_seconds`), so recasting
    /// does not hurry a bite and sitting on a cast does not slow one.
    pub fn cast(&mut self, player: PlayerId, cast: Cast) {
        self.casts.insert(player, cast);
    }

    /// Ends the wait on `player`'s line, if it is waiting or still landing:
    /// the next step brings a fish to the bait. For `Server::hurry_bite`.
    pub fn hurry(&mut self, player: PlayerId) -> bool {
        let Some(cast) = self.casts.get_mut(&player) else {
            return false;
        };
        match cast.phase {
            Phase::Waiting | Phase::Settling(_) => {
                cast.bite_in = 0.0;
                true
            }
            _ => false,
        }
    }

    /// Takes the line out of the water, if there was one.
    pub fn reel_in(&mut self, player: PlayerId) -> Option<Cast> {
        self.casts.remove(&player)
    }

    /// Everyone with a line in the water.
    pub fn fishers(&self) -> Vec<PlayerId> {
        self.casts.keys().copied().collect()
    }

    pub fn cast_of(&self, player: PlayerId) -> Option<Cast> {
        self.casts.get(&player).copied()
    }

    /// How much has been taken out of the spot a float is in, with the time
    /// since it was last fished forgiven (`fishing::pressure_recovered`).
    pub fn pressure_at(&self, float: (i32, i32, i32), now: Instant) -> f32 {
        let key = primitive_shared::fishing::spot_key(float);
        self.pressure.get(&key).map_or(0.0, |&(taken, when)| {
            primitive_shared::fishing::pressure_recovered(taken, now.saturating_duration_since(when).as_secs_f32())
        })
    }

    /// One more fish out of this spot.
    ///
    /// **Counted where the float was and not where the player stood**, so a
    /// fisher who casts from one rock into three different bays tires three
    /// bays, and one who stands in three places casting into the same hole
    /// tires the hole.
    pub fn fish_taken(&mut self, float: (i32, i32, i32), now: Instant) {
        let key = primitive_shared::fishing::spot_key(float);
        let taken = (self.pressure_at(float, now) + 1.0).min(primitive_shared::fishing::SPOT_HOLDS);
        self.pressure.insert(key, (taken, now));
        // A spot that has come all the way back is forgotten, so an hour of
        // somebody walking a coastline does not leave a map entry a cell.
        self.pressure.retain(|_, &mut (taken, when)| {
            primitive_shared::fishing::pressure_recovered(taken, now.saturating_duration_since(when).as_secs_f32()) > 0.0
        });
    }

    /// How many spots are being rested. For the tests and for `/stats`.
    pub fn tired_spots(&self) -> usize {
        self.pressure.len()
    }

    /// **The strike.** What it does depends on the phase, and refusing is
    /// half of what it is for -- see `fishing::Strike`.
    pub fn strike(&mut self, player: PlayerId) -> Strike {
        let Some(cast) = self.casts.get_mut(&player) else {
            return Strike::NotFishing;
        };
        match cast.phase {
            // Down: the hook goes in, and what is on it was decided when it
            // came to the bait. The dip and the take hook alike -- the take
            // is not a better strike, only the last one there is.
            Phase::Dipping(_) | Phase::Taking(_) => {
                let Some((species, size)) = cast.hooked else {
                    cast.phase = Phase::Waiting;
                    return Strike::TooEarly;
                };
                let limit = primitive_shared::fishing::line_limit(cast.rod_left);
                cast.phase = Phase::Fighting(primitive_shared::fishing::Fight::sized(species, size, limit));
                cast.reeling = false;
                Strike::Hooked
            }
            // **Striking at a tremble is pulling the bait out of the fish's
            // mouth**: the fish is gone and the float comes out of the water,
            // exactly as a strike at nothing does. The bait stays on the
            // hook -- nothing ate it -- which is what makes the mistake cheap
            // enough to learn from and dear enough to learn.
            //
            // Rejected: a strike on the tremble that hooks the fish some of
            // the time. A strike that is sometimes right at the wrong moment
            // teaches nothing; the float has three movements so that one of
            // them is always wrong and two are always right.
            Phase::Nibbling { .. } | Phase::Waiting | Phase::Settling(_) => {
                self.casts.remove(&player);
                Strike::TooEarly
            }
            // Already on: a second tap is not a second strike.
            Phase::Fighting(_) => Strike::NotFishing,
        }
    }

    /// Which way the hand is, while a fish is on.
    pub fn reel(&mut self, player: PlayerId, pulling: bool) {
        if let Some(cast) = self.casts.get_mut(&player) {
            cast.reeling = pulling;
        }
    }

    /// Counts every line down. `holds` is asked of each first -- is the
    /// fisher still there, still holding the rod, still near the float, is
    /// the float still on water -- and a line it says no to is gone.
    ///
    /// `takes` is asked when a wait runs out: which fish came to the bait
    /// and how big, out of the water as it is *now*
    /// (`fishing::rod_species`, `fishing::size_odds`), given a roll for each.
    /// `None` there means nothing in this water wants what is on the hook,
    /// and the wait starts again -- the float sits, which is the honest
    /// picture of a berry on a hook in a sea of cod.
    ///
    /// Answers what happened to each line, for the caller to act on.
    pub fn step_casts(
        &mut self,
        dt: f32,
        mut holds: impl FnMut(PlayerId, &Cast) -> bool,
        mut takes: impl FnMut(PlayerId, &Cast, f32, f32) -> Option<(Species, Size)>,
    ) -> Vec<(PlayerId, Cast, CastEvent)> {
        use primitive_shared::fishing::{bite_of, Fought};
        let mut events = Vec::new();
        // The rolls a step might need, drawn before the map is walked: the
        // random stream cannot be reached from inside `retain`, and a fixed
        // number of rolls per line in a fixed order is a stream that does
        // not depend on what order a hash map happens to be in.
        //
        // The same goes for the rolls that decide *which* fish and how big:
        // the caller answers those from the world (`rod_species`), and it
        // cannot reach into this rng while this is borrowed.
        let mut rolls: HashMap<PlayerId, Rolls> = HashMap::new();
        let means: Vec<(PlayerId, f32)> = self.casts.iter().map(|(&player, cast)| (player, cast.mean)).collect();
        for (player, mean) in means {
            let rolled = Rolls {
                wait: self.roll_wait(mean),
                which: self.roll_unit(),
                size: self.roll_unit(),
                nibble: self.roll_unit(),
                nothing: self.roll_unit(),
            };
            rolls.insert(player, rolled);
        }
        self.casts.retain(|&player, cast| {
            if !holds(player, cast) {
                events.push((player, *cast, CastEvent::Ended));
                return false;
            }
            let rolled = rolls.get(&player).copied().unwrap_or(Rolls {
                wait: cast.mean,
                which: 0.5,
                size: 0.5,
                nibble: 0.5,
                nothing: 1.0,
            });
            match cast.phase {
                Phase::Settling(left) => {
                    let left = left - dt;
                    if left > 0.0 {
                        cast.phase = Phase::Settling(left);
                    } else {
                        cast.phase = Phase::Waiting;
                        events.push((player, *cast, CastEvent::Settled));
                    }
                    true
                }
                Phase::Waiting => {
                    cast.bite_in -= dt;
                    if cast.bite_in > 0.0 {
                        return true;
                    }
                    // Something has come to the bait. Which fish is decided
                    // now, and the float only trembles if something will
                    // take it.
                    cast.hooked = takes(player, cast, rolled.which, rolled.size);
                    let Some((species, _)) = cast.hooked else {
                        cast.bite_in = rolled.wait;
                        return true;
                    };
                    let bite = bite_of(species);
                    // **The tremble's length is rolled round the fish's
                    // own**, a third either way, so it can be learned ("the
                    // school pecks a long time") and cannot be counted ("two
                    // seconds and strike").
                    cast.phase = Phase::Nibbling {
                        left: bite.nibble * (0.7 + 0.6 * rolled.nibble),
                        nothing: rolled.nothing < bite.nothing,
                    };
                    events.push((player, *cast, CastEvent::Nibbled));
                    true
                }
                Phase::Nibbling { left, nothing } => {
                    let left = left - dt;
                    if left > 0.0 {
                        cast.phase = Phase::Nibbling { left, nothing };
                        return true;
                    }
                    match cast.hooked.filter(|_| !nothing) {
                        Some((species, _)) => {
                            cast.phase = Phase::Dipping(bite_of(species).dip);
                            events.push((player, *cast, CastEvent::Dipped));
                        }
                        // Nosed it and swam off. The bait is untouched and
                        // the wait starts again.
                        None => {
                            cast.phase = Phase::Waiting;
                            cast.hooked = None;
                            cast.bite_in = rolled.wait;
                            events.push((player, *cast, CastEvent::LeftIt));
                        }
                    }
                    true
                }
                Phase::Dipping(left) => {
                    let left = left - dt;
                    if left > 0.0 {
                        cast.phase = Phase::Dipping(left);
                        return true;
                    }
                    let take = cast.hooked.map_or(1.0, |(species, _)| bite_of(species).take);
                    cast.phase = Phase::Taking(take);
                    events.push((player, *cast, CastEvent::Took));
                    true
                }
                Phase::Taking(left) => {
                    let left = left - dt;
                    if left > 0.0 {
                        cast.phase = Phase::Taking(left);
                        return true;
                    }
                    // Too slow: it ate the bait and went. The line stays in
                    // the water and waits again.
                    cast.phase = Phase::Waiting;
                    cast.hooked = None;
                    cast.bite_in = rolled.wait;
                    let spent = cast.bait;
                    // The event spends the old bait. The live float now
                    // fishes bare, except for a fly, which is reusable.
                    if let Some((_, bait)) = cast.bait.filter(|(_, b)| !b.keeps()) {
                        cast.bait = None;
                        let old = cast.mean;
                        cast.mean = (old * bait.appeal() / primitive_shared::fishing::BARE_HOOK)
                            .min(primitive_shared::fishing::ROD_LONGEST_SECONDS);
                        if old > 0.0 { cast.bite_in *= cast.mean / old; }
                        cast.liveliness = crate::liveliness_of(cast.mean);
                    }
                    events.push((player, Cast { bait: spent, ..*cast }, CastEvent::Missed));
                    true
                }
                Phase::Fighting(mut fight) => {
                    let fought = fight.step(dt, cast.reeling);
                    cast.phase = Phase::Fighting(fight);
                    let (species, size) = cast.hooked.unwrap_or((Species::Fish, Size::Middling));
                    match fought {
                        Fought::On => {
                            events.push((player, *cast, CastEvent::Straining));
                            true
                        }
                        Fought::Landed => {
                            events.push((player, *cast, CastEvent::Landed(species, size)));
                            false
                        }
                        Fought::Lost => {
                            events.push((player, *cast, CastEvent::Lost(species, size)));
                            false
                        }
                    }
                }
            }
        });
        events
    }

    /// **Which of these fish break the surface in the next `dt`**, at this
    /// moment: each one near enough the top rises at `fishing::rise_rate`,
    /// and some of the rises are leaps (`fishing::leap_share`).
    ///
    /// `surface_over` answers where the top of the water is over a fish, or
    /// `None` if it is further under than `fishing::RISE_DEPTH` -- a fish on
    /// the bottom of a deep lake makes no ring. **Only fish that are there**:
    /// the caller hands in the swimmers the server actually has, so a ring
    /// on the water is a fish under it, and casting at it is casting at a
    /// fish (`fishing::shoal_factor`).
    pub fn rises(
        &mut self,
        dt: f32,
        moment: primitive_shared::fishing::Moment,
        fish: &[(Species, (f32, f32, f32))],
        surface_over: impl Fn((f32, f32, f32)) -> Option<f32>,
    ) -> Vec<Rise> {
        let per_second = primitive_shared::fishing::rise_rate(moment) / 60.0;
        let mut rises = Vec::new();
        for &(species, at) in fish {
            if !self.rng.chance(per_second * dt) {
                continue;
            }
            let Some(top) = surface_over(at) else { continue };
            let leap = self.rng.chance(primitive_shared::fishing::leap_share(species, moment));
            rises.push(Rise { at: (at.0, top, at.2), species, leap });
        }
        rises
    }

    fn save_path(dir: &Path) -> PathBuf {
        dir.join("traps.bin")
    }

    /// Writes the traps out, atomically, the way the carrion is written.
    pub fn save(&mut self, dir: &Path) -> std::io::Result<usize> {
        std::fs::create_dir_all(dir)?;
        let mut traps: Vec<(TrapPos, u8)> = self.traps.iter().map(|(&at, &owed)| (at, owed)).collect();
        // Stable bytes for the same world.
        traps.sort_by_key(|&(at, _)| at);
        let count = traps.len();
        let bytes = bincode::serialize(&SaveFile {
            version: SAVE_FORMAT_VERSION,
            traps,
        })
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let final_path = Self::save_path(dir);
        crate::stores::put(&final_path, &bytes)?;
        self.dirty = false;
        Ok(count)
    }

    /// Reads them back. **A missing or unreadable file lists no traps**, and
    /// the fish already in them stay in them -- they are in the world -- so
    /// what is lost is only the clock until something next happens in each
    /// cell. The carrion's bargain: a smaller catch, never a world that will
    /// not start.
    pub fn load(&mut self, dir: &Path) -> std::io::Result<usize> {
        let bytes = match std::fs::read(Self::save_path(dir)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        let Ok(save) = bincode::deserialize::<SaveFile>(&bytes) else {
            return Ok(0);
        };
        if save.version != SAVE_FORMAT_VERSION {
            return Ok(0);
        }
        self.traps = save
            .traps
            .into_iter()
            .map(|(at, owed)| (at, owed.min(OWED_STEPS_MAX)))
            .collect();
        self.dirty = false;
        Ok(self.traps.len())
    }
}

#[derive(Serialize, Deserialize)]
struct SaveFile {
    version: u32,
    traps: Vec<(TrapPos, u8)>,
}

#[cfg(test)]
#[path = "fishing_tests.rs"]
mod tests;
