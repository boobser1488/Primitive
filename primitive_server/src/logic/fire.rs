//! Fires: what is burning, for how much longer, and what puts them out.
//!
//! ## The furnace that is not a furnace
//!
//! Smelting used to be a recipe you could run standing in a field, and
//! the note in `crafting` said so plainly: the fire was "implied". The
//! honest alternative was a furnace -- a block with an inside, a fuel
//! slot, a burn timer and a screen to watch it in -- and none of that is
//! about metal.
//!
//! What is here instead is a fire that is a *place*: a block you build,
//! light with flint, feed with whatever burns, and lose to the rain. The
//! interface to it is standing next to it (see `crafting::Station`).
//! There is no screen, no fuel slot and nothing to watch, and yet every
//! one of the things the furnace was for is here -- fuel that runs out,
//! a reason to gather wood, and a structure worth building a roof over.
//!
//! ## Why the state lives here rather than in the block id
//!
//! A block id has three spare bits, and eight levels of "how much fuel
//! is left" would have fitted in them -- saved for free, replicated for
//! free, and no file of its own. It was the first design and it is
//! wrong for one reason: **every change to it is a block update**. A
//! fire burning down through eight levels sends eight `BlockUpdate`s to
//! every player who can see it, and worse, every one of those is an edit
//! to the world overlay, so a lit campfire would make the autosave
//! rewrite `edits.bin` for as long as it burned. That is exactly the
//! bug the water simulation was fixed for in 1.4.
//!
//! So the fuel is a number in a map here, keyed by position like a
//! chest's contents, and the *only* thing that reaches the world is the
//! moment a fire goes out.
//!
//! ## Why it is saved
//!
//! Because a fire is a place with state, and a player who logs out
//! beside one that is nearly out should not log back in beside one with
//! a full load. `fires.bin`, its own file with its own version, for the
//! reason chests have one: a world saved before fires existed simply has
//! no such file, which reads as "nothing is burning", which is right.
//!
//! ## The heat
//!
//! A fire here is TerraFirmaCraft's firepit: it has a **temperature**, and
//! the temperature is what a batch asks for (`hearth::needs_degrees`).
//! Four things decide it, and each is a rule a player can hold:
//!
//! * **What is burning.** Every fuel burns at a heat as well as for a time
//!   (`hearth::fuel_degrees`); the fire climbs towards the heat of its
//!   hottest fuel, and no higher.
//! * **What it is built as.** A kiln's walls and a bloomery's shaft add
//!   their draught (`hearth::Kind::draught`).
//! * **The rain.** A fire the rain reaches aims three hundred degrees
//!   lower -- TerraFirmaCraft's figure -- *and* burns its fuel faster, as
//!   it always did here. So a wet fire stops pouring metal long before it
//!   goes out, which is the warning.
//! * **Time.** The temperature climbs and falls at a rate rather than
//!   jumping, so a fire has to come up to heat, and a fire that has gone
//!   out is still hot for a while -- and still cooking what it is hot
//!   enough for.
//!
//! ### Why the fuel is a list of loads
//!
//! TerraFirmaCraft keeps one number of burn time and one of temperature,
//! and the temperature is whatever it burnt *last*. Here that would be an
//! exploit in one move: a fire with twenty minutes of wood in it and one
//! lump of charcoal thrown on top burns all twenty minutes at charcoal's
//! heat. It only works in TerraFirmaCraft because its fire takes the next
//! item only when the last is gone. Here a hotter fuel has to go on at
//! once -- otherwise a player who lights a kiln for copper watches the
//! laid kindling burn for four minutes before the charcoal in the slot is
//! touched -- and so what is in the fire has to be kept apart.
//!
//! The rejected third way was one number of fuel and a running average of
//! temperature, weighted by seconds. It cannot be gamed, but it cannot be
//! read either: a fire whose heat is a blend of everything ever put in it
//! is a fire nobody can predict, and the gauge is only worth drawing if a
//! player can say what it will do next. Loads, burnt hottest first, say
//! exactly that: the fire is as hot as the hottest thing still in it.
//!
//! ### What is saved, and why
//!
//! * **The loads**, because they are what the player put there. Losing
//!   them to a restart would turn a kiln full of charcoal into a kiln of
//!   laid kindling that pours nothing.
//! * **The temperature**, because it costs a float and without it every
//!   restart is a minute of cold hearths with every batch stalled.
//! * **Not the embers** of fires that have gone out. A minute of cooling
//!   lost to a restart is not worth a file format.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use primitive_shared::hearth::Kind;
use primitive_shared::protocol::BlockChange;
use primitive_shared::types::{
    is_burning, BlockId,
};
use primitive_shared::weather::Weather;

use crate::logic::falling::BlockWorld;

/// Its own version, independent of the world's. See the note above.
///
/// 2: a fire remembers what it is burning and how hot it is. Version 1
/// files are still read -- see `Fires::load` -- because a world whose
/// fires all came back cold and empty after an update would be a world
/// whose player lost a kiln full of charcoal to a version number.
const SAVE_FORMAT_VERSION: u32 = 2;

/// Where a fire is, in global block coordinates.
pub type FirePos = (i32, i32, i32);

/// How long a freshly lit fire burns on what it was built from.
///
/// Four minutes, which is a bit under half an in-game day at the default
/// clock. Long enough to smelt a pack of ore or cook an evening's meat
/// without standing over it; short enough that a fire you want *tomorrow*
/// is a fire you have to think about fuel for.
pub const INITIAL_FUEL_SECONDS: f32 = 240.0;

/// The most fuel a fire will hold.
///
/// A cap rather than a bottomless pit, because without one a player with
/// a stack of coal makes an eternal fire in one gesture and the whole
/// mechanic evaporates. Twenty minutes is two in-game days: enough to
/// leave a fire going while you go mining, not enough to forget it
/// exists.
pub const MAX_FUEL_SECONDS: f32 = 1200.0;

/// How hot a fire burns on what it was laid with.
///
/// A fire is laid of sticks over whatever branch was to hand, which burns
/// like birch -- warm enough to cook, to make charcoal and to fire a pot
/// in a kiln, and nowhere near metal. Cooler than the sticks themselves
/// ([`primitive_shared::hearth::fuel_degrees`]), because a laid fire is
/// kindling under wood rather than kindling alone, and because a laid
/// kiln that could forge iron before anyone had fed it would make the
/// fuel slot optional.
pub const LAID_FIRE_C: f32 = 650.0;

/// How fast a fire climbs towards the heat of what it is burning, in
/// degrees a second.
///
/// **Faster than TerraFirmaCraft's** (twenty a second, one a tick), and in
/// proportion: this world's batches take seconds where its take minutes.
/// A wood fire is at cooking heat in seven seconds and at its own heat in
/// twenty-five; a charcoal fire needs three quarters of a minute to reach
/// copper. Long enough that a fire has to catch; short enough that
/// "wait for it to come up" is a breath and not a chore.
pub const RISE_PER_SECOND: f32 = 30.0;

/// How fast a fire falls, towards what it is now burning or towards cold.
///
/// **Half the rise**, where TerraFirmaCraft has the two equal. Its firepit
/// has no stones; this one is a ring of them, and a kiln is clay walls,
/// and both hold heat after the flame is gone. A charcoal fire that runs
/// out is still hot enough for copper for a few seconds, still cooking
/// supper for a minute and a half -- which is what makes letting a fire go
/// out between batches a thing a player can decide to do.
pub const FALL_PER_SECOND: f32 = 15.0;

/// How much cooler the rain makes a fire it can reach, in degrees, at
/// full storm.
///
/// TerraFirmaCraft's three hundred. It sits beside the old rule rather
/// than replacing it -- wet fuel still burns away faster, see
/// `WET_BURN_MULTIPLIER` -- because the two say different things. The
/// faster burn is "this fire will go out"; the cooling is "this fire has
/// stopped working", and it comes first, so a player sees the batch stall
/// while there is still time to put a roof over it.
pub const RAIN_COOLING_C: f32 = 300.0;

/// One helping of fuel in a fire: seconds of it left, and how hot it
/// burns.
type Load = (f32, f32);

/// One burning fire.
#[derive(Debug, Clone)]
struct Fire {
    /// What is in it, **hottest first**. See "Why the fuel is a list of
    /// loads" at the top of the file. Loads of equal heat are merged, so
    /// a fire fed on one fuel is one entry however long it burns.
    loads: Vec<Load>,
    /// How hot it is now.
    degrees: f32,
    /// What the hearth adds, from the block last time it was readable.
    /// Kept rather than read every time because a fire in an evicted
    /// chunk goes on burning, and forgetting that it was a kiln would
    /// cool it for no reason.
    draught: f32,
    /// Whether rain reached it on the last tick. For the screen, which
    /// says so; not saved, because the next tick works it out again.
    exposed: bool,
    /// Seconds of green or wet fuel still burning in it
    /// (`hearth::burns_green`): what makes it smoke thick and soot the
    /// ceiling fast (`Fires::smouldering_cells`).
    ///
    /// **Beside the loads rather than in them**, because a load is a heat
    /// and green wood burns at `GREEN_HEAT` of what the same wood seasoned
    /// does -- which is some other seasoned fuel's heat, so the two merge
    /// into one load and the load cannot say which was which. Burnt down
    /// with the fire, second for second. Not saved: a restart forgets a
    /// minute of heavy smoke, which is the whole of what is lost.
    smouldering: f32,
    /// Seconds of fir, pine or resin still burning in it
    /// (`smoking::smokes_bitter`): what makes the smoke of a rack over it
    /// bitter. Beside the loads for `smouldering`'s reason -- a pine log's
    /// heat is an oak log's -- and burnt down and unsaved the same way.
    resinous: f32,
}

impl Fire {
    /// A fire as it is laid: the kindling it was built from, at whatever
    /// heat the hearth still had in it.
    fn laid(degrees: f32) -> Fire {
        Fire {
            loads: vec![(INITIAL_FUEL_SECONDS, LAID_FIRE_C)],
            degrees,
            draught: 0.0,
            exposed: false,
            smouldering: 0.0,
            resinous: 0.0,
        }
    }

    fn fuel(&self) -> f32 {
        self.loads.iter().map(|&(seconds, _)| seconds).sum()
    }

    /// How many seconds of fuel at least this hot are left.
    fn seconds_at_least(&self, degrees: f32) -> f32 {
        self.loads
            .iter()
            .filter(|&&(_, heat)| heat >= degrees)
            .map(|&(seconds, _)| seconds)
            .sum()
    }

    /// Puts fuel in, up to the cap. Answers false if there was no room.
    fn add(&mut self, seconds: f32, degrees: f32) -> bool {
        let room = MAX_FUEL_SECONDS - self.fuel();
        if room <= 0.0 {
            return false;
        }
        let seconds = seconds.min(room);
        match self.loads.iter_mut().find(|(_, heat)| *heat == degrees) {
            Some(load) => load.0 += seconds,
            None => {
                let at = self.loads.partition_point(|&(_, heat)| heat > degrees);
                self.loads.insert(at, (seconds, degrees));
            }
        }
        true
    }

    /// Burns this many seconds away, hottest first.
    fn burn(&mut self, mut seconds: f32) {
        while seconds > 0.0 {
            let Some(first) = self.loads.first_mut() else {
                return;
            };
            if first.0 > seconds {
                first.0 -= seconds;
                return;
            }
            seconds -= first.0;
            self.loads.remove(0);
        }
    }

    /// What it is heading for.
    fn target(&self, rain_cooling: f32) -> f32 {
        let burning = self.loads.first().map_or(0.0, |&(_, heat)| heat);
        let wet = if self.exposed { rain_cooling } else { 0.0 };
        (burning + self.draught - wet).max(0.0)
    }
}

/// One tick of a temperature moving towards where it is heading.
fn approach(degrees: f32, target: f32, dt: f32) -> f32 {
    if degrees < target {
        (degrees + RISE_PER_SECOND * dt).min(target)
    } else {
        (degrees - FALL_PER_SECOND * dt).max(target)
    }
}

/// What one of something is worth as fuel, or `None` if it does not
/// burn.
///
/// The ordering is the only part that matters and it is the real one:
/// coal is worth more than wood, a whole log is worth more than the
/// planks cut from it are individually, and a handful of sticks is what
/// you feed a fire when you have nothing else. Sticks are deliberately
/// poor -- a fire fed on kindling alone is a fire you spend your evening
/// tending.
pub fn fuel_value(block: BlockId) -> Option<f32> {
    // The table moved to the shared crate when the fire grew a fuel
    // slot: the client has to know what that slot will take before it
    // lets a player drag something into it, and a second copy of this
    // list is a fire that accepts a log the server will not burn.
    primitive_shared::hearth::fuel_seconds(block)
}

/// Can this be fed to a fire at all?
#[inline]
pub fn is_fuel(block: BlockId) -> bool {
    fuel_value(block).is_some()
}

/// What lights a fire.
///
/// A nodule of flint, struck against the stones of the ring. Not a
/// flake, which is the sharp waste and not the striker, and not a
/// finished tool -- you do not light a fire with your knife, you light
/// it with the rock the knife was made from. It is also the one thing a
/// player certainly has by the time they can build a fire, since the
/// fire is cobble and sticks and the cobble came out of knapping.
///
/// ## Every strike that lights a fire spends the nodule
///
/// The player: "after striking fire the flint should break". It used to
/// be kept, on the argument that a player out of flint could never light
/// a fire again -- and that argument stopped being true when gravel could
/// be sifted for flint anywhere there is gravel (`crafting`, "sifted
/// gravel"). What spending it buys is the decision the fire was missing:
/// a fire kept fed through the night is a nodule saved, and the nodule
/// is also the knife and the spear.
///
/// Three ways were weighed:
///
/// * **A chance to break per strike.** A roll a player cannot see is a
///   roll they cannot plan around, which is the reason `pit` gives for
///   refusing TerraFirmaCraft's dice; "how many fires is this flint worth"
///   has to have an answer.
/// * **Wear, like a tool's.** Flint stacks, and wear lives on the stack
///   (`Stack::damage`): eight nodules and one of them half-worn are two
///   stacks, the knapping recipes would have to say which they take, and
///   the pile in the pack would stop being a pile.
/// * **One nodule per fire that catches (chosen).** Only once it has
///   caught: a strike refused -- a fire already lit, a pit with nothing to
///   fire, rain on an open kiln -- costs nothing, so the price is for a
///   fire and never for a click. See `spend_striker` on the server.
pub const STRIKER: BlockId = primitive_shared::types::BLOCK_FLINT;

#[derive(Serialize, Deserialize)]
struct SaveFile {
    version: u32,
    /// Where, what is in it, and how hot it is.
    fires: Vec<(FirePos, Vec<Load>, f32)>,
}

/// Just the version, read first so the rest can be read by the right
/// shape. Bincode is positional, and both shapes start with it.
#[derive(Deserialize)]
struct SaveVersion {
    version: u32,
}

/// What version 1 wrote: where, and seconds of fuel.
#[derive(Deserialize)]
struct SaveFileV1 {
    _version: u32,
    fires: Vec<(FirePos, f32)>,
}

/// Every fire that is burning, and how much longer it has.
#[derive(Default)]
pub struct Fires {
    /// Position -> what is burning there.
    burning: HashMap<FirePos, Fire>,
    /// Hearths that have gone out and are still hot: position -> degrees.
    ///
    /// Apart from `burning`, because everything that asks "is there a
    /// fire here" -- warmth, the rain, the scan a recipe runs -- means a
    /// flame, and a cooling kiln is not one. Only the heat is still there,
    /// and the one thing that asks about heat is the hearth's own batch.
    embers: HashMap<FirePos, f32>,
    /// Cells that changed and have not been looked at yet. See the
    /// `CellMechanic` contract: `on_block_changed` may not touch the
    /// world, so all it can do is write the coordinate down.
    pending: Vec<FirePos>,
    /// What the sky is doing, as of the last tick. Rain puts fires out,
    /// which is the whole reason a roof is worth building.
    weather: Weather,
    dirty: bool,
}

impl Fires {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.burning.len()
    }

    pub fn is_empty(&self) -> bool {
        self.burning.is_empty()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn set_weather(&mut self, weather: Weather) {
        self.weather = weather;
    }

    /// How much fuel the fire at `at` has left, if it is burning.
    pub fn fuel_left(&self, at: FirePos) -> Option<f32> {
        self.burning.get(&at).map(Fire::fuel)
    }

    /// How hot the hearth at `at` is, burning or not. Zero for one that
    /// is cold, or that was never a fire.
    pub fn degrees(&self, at: FirePos) -> f32 {
        self.burning
            .get(&at)
            .map(|fire| fire.degrees)
            .or_else(|| self.embers.get(&at).copied())
            .unwrap_or(0.0)
    }

    /// Is the rain getting at the fire at `at`? False for one that is not
    /// burning: the rain on a cold hearth is nobody's concern.
    pub fn is_wet(&self, at: FirePos) -> bool {
        self.burning.get(&at).is_some_and(|fire| fire.exposed)
    }

    /// Every cell that is alight.
    ///
    /// A list rather than an iterator, because the caller that wants it
    /// (`logic::smelting`) goes on to feed some of them, which needs
    /// this map mutably.
    pub fn burning_cells(&self) -> Vec<FirePos> {
        self.burning.keys().copied().collect()
    }

    /// Green or wet fuel went on the fire at `at`: `seconds` of it, which it
    /// smokes through (`Fire::smouldering`). Called by whoever fed it, who
    /// knows what the fuel was; the fire knows only its heat.
    pub fn smoulder(&mut self, at: FirePos, seconds: f32) {
        if let Some(fire) = self.burning.get_mut(&at) {
            fire.smouldering = (fire.smouldering + seconds.max(0.0)).min(MAX_FUEL_SECONDS);
        }
    }

    /// Resinous fuel went on the fire at `at` -- fir, pine, resin -- `seconds`
    /// of it. Called beside [`Fires::smoulder`], by whoever knows the fuel.
    pub fn resin(&mut self, at: FirePos, seconds: f32) {
        if let Some(fire) = self.burning.get_mut(&at) {
            fire.resinous = (fire.resinous + seconds.max(0.0)).min(MAX_FUEL_SECONDS);
        }
    }

    /// How the fire at `at` is burning, as a rack over it sees it: smouldering
    /// and resinous. `None` for a cell that is not alight.
    pub fn smoke_of(&self, at: FirePos) -> Option<(bool, bool)> {
        self.burning.get(&at).map(|fire| (fire.smouldering > 0.0, fire.resinous > 0.0))
    }

    /// Every fire burning green or wet fuel now: the ones that smoke thick
    /// (`wildfire`'s rooms and soot, and the plume the client draws).
    pub fn smouldering_cells(&self) -> Vec<FirePos> {
        self.burning.iter().filter(|(_, fire)| fire.smouldering > 0.0).map(|(&at, _)| at).collect()
    }

    /// Every hearth with any heat in it: the burning ones, and the ones
    /// that have gone out and not yet cooled.
    ///
    /// What `logic::smelting` walks now, where it used to walk only the
    /// burning. A batch asks for a temperature, not a flame, and a kiln
    /// that burnt through its charcoal with the last copper half poured is
    /// still hot enough to finish it -- which is the reason to let a fire
    /// run down rather than feed it to the end.
    pub fn heated_cells(&self) -> Vec<FirePos> {
        self.burning
            .keys()
            .chain(self.embers.keys())
            .copied()
            .collect()
    }

    /// Burns a fire down by hand. Tests only: the real thing happens in
    /// `step`, once a tick, for every fire at once.
    #[cfg(test)]
    pub fn burn_for_test(&mut self, at: FirePos, seconds: f32) {
        if let Some(fire) = self.burning.get_mut(&at) {
            let total = fire.fuel();
            fire.burn(seconds.min(total - 0.01));
        }
    }

    /// Lights a laid fire, or tops up a burning one.
    ///
    /// Returns false if there is nothing to light -- the caller has
    /// already checked the block, but two players can strike the same
    /// fire in the same tick and the second one must not spend their
    /// flint on a fire that is already going.
    pub fn light(&mut self, at: FirePos) -> bool {
        if self.burning.contains_key(&at) {
            return false;
        }
        // **From whatever heat the hearth still has**, and from cold if it
        // has none. Struck flint does not make a hot fire; it makes a
        // flame, and the fire comes up to heat from there -- but a kiln
        // relit a minute after it went out is still most of the way
        // there, and starting it from nothing would make letting a fire
        // go out between batches cost a full warm-up for no reason.
        let warm = self.embers.remove(&at).unwrap_or(0.0);
        self.burning.insert(at, Fire::laid(warm));
        self.dirty = true;
        true
    }

    /// Feeds a burning fire more of what it is already burning hottest.
    /// Returns false if it is already as stoked as it can get, so the
    /// caller does not spend the log.
    ///
    /// A fire that is *not* burning cannot be fed, which is deliberate:
    /// piling wood onto a cold hearth and having it silently vanish is
    /// the sort of thing a player does once and never trusts again.
    ///
    /// **"More of the same"** is what a caller that knows only seconds --
    /// a mod, through `feed_fire` -- can be taken to mean. Guessing a
    /// temperature for it instead would be a mod that feeds a copper fire
    /// and cools it.
    pub fn feed(&mut self, at: FirePos, seconds: f32) -> bool {
        let Some(fire) = self.burning.get(&at) else {
            return false;
        };
        let heat = fire.loads.first().map_or(LAID_FIRE_C, |&(_, heat)| heat);
        self.feed_with(at, seconds, heat)
    }

    /// Feeds a burning fire a fuel that burns this hot. Same refusals as
    /// [`Fires::feed`].
    pub fn feed_with(&mut self, at: FirePos, seconds: f32, degrees: f32) -> bool {
        let Some(fire) = self.burning.get_mut(&at) else {
            return false;
        };
        if !fire.add(seconds, degrees) {
            return false;
        }
        self.dirty = true;
        true
    }

    /// Would the fire at `at` take one more of a fuel this hot?
    ///
    /// **When what it has of that heat is nearly gone.** One rule, and it
    /// covers the three cases a fuel slot actually meets. Charcoal thrown
    /// on a wood fire is taken at once, because there is nothing that hot
    /// in it -- a player loading a kiln for copper is not made to watch the
    /// kindling burn first. A second lump waits for the first, because
    /// the first *is* that hot. And a log waits under a charcoal fire until
    /// the charcoal is nearly out, because the charcoal is hotter than a
    /// log: the wood is the fire's next hour, not a way to cool it now.
    ///
    /// `below` is how many seconds count as "nearly gone"; see
    /// `logic::smelting`, which owns why it is not zero.
    pub fn wants(&self, at: FirePos, degrees: f32, below: f32) -> bool {
        self.burning.get(&at).is_some_and(|fire| {
            fire.fuel() < MAX_FUEL_SECONDS && fire.seconds_at_least(degrees) < below
        })
    }

    /// Forgets a fire without touching the world -- what breaking the
    /// block calls.
    pub fn extinguish(&mut self, at: FirePos) {
        if self.burning.remove(&at).is_some() {
            self.dirty = true;
        }
        // The heat goes too. What calls this is a block being broken or a
        // mod putting the fire out on purpose, and in neither case is there
        // a hearth left to be warm.
        self.embers.remove(&at);
    }

    /// Is there a fire burning within `range` of this point?
    ///
    /// What `crafting::Station::Heat` actually asks. A straight scan of
    /// the map: a world has a handful of fires in it and this is asked
    /// once per craft, not once per tick per player -- and a spatial
    /// index over ten entries would cost more to keep than it saves.
    pub fn any_within(&self, of: (f32, f32, f32), range: f32) -> bool {
        self.within(of, range).next().is_some()
    }

    /// Every fire burning within `range` of a point.
    ///
    /// The same scan, handing back *which* fires rather than only
    /// whether there were any -- because there are two kinds now and
    /// what a recipe asks for is a kind. The map itself deliberately
    /// does not store which: it stores positions and fuel, the same as
    /// it did before the kiln, and the caller that cares looks the cell
    /// up in the world. That keeps the save format the fire map writes
    /// exactly as it was.
    pub fn within(
        &self,
        of: (f32, f32, f32),
        range: f32,
    ) -> impl Iterator<Item = FirePos> + '_ {
        let range_sq = range * range;
        self.burning.keys().copied().filter(move |&(x, y, z)| {
            // From the *centre* of the fire's cell, and to the player's
            // feet: a player standing on the block beside a fire is
            // beside it, and measuring corner to corner would make that
            // depend on which way the two happened to be rounded.
            let dx = x as f32 + 0.5 - of.0;
            let dy = y as f32 + 0.5 - of.1;
            let dz = z as f32 + 0.5 - of.2;
            dx * dx + dy * dy + dz * dz <= range_sq
        })
    }

    /// A cell changed. Queue it; the world is not ours to read here.
    pub fn on_block_changed(&mut self, gx: i32, gy: i32, gz: i32) {
        self.pending.push((gx, gy, gz));
    }

    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    /// One tick. Burns fuel down, drowns what the rain reaches, and
    /// hands back the cells that stopped burning.
    pub fn step(&mut self, world: &dyn BlockWorld, dt: f32, budget: usize) -> Vec<BlockChange> {
        // First, reconcile what the world says with what we think.
        //
        // Two directions, and both are needed. A cell that is a lit fire
        // and is not in the map is one this server has never seen alight
        // -- a chunk loaded from a save written by an older build, or a
        // fire lit by a plugin -- and it gets a fresh load rather than
        // burning forever unnoticed. A cell in the map that is no longer
        // a lit fire has been broken or replaced, and holding its entry
        // would mean a fire you could warm your hands at through a wall
        // of stone.
        // `drain(..).take(budget)` looks like the same thing and is
        // not: the drain removes *everything* whatever the take
        // consumes, so a budget of sixty-four silently threw away five
        // thousand queued cells. Draining exactly the prefix is the
        // whole of the fix.
        let batch: Vec<FirePos> = self
            .pending
            .drain(..budget.min(self.pending.len()))
            .collect();
        for at in batch {
            // A cell nobody has loaded says nothing either way, and
            // guessing is how a fire in an evicted chunk gets put out by
            // a server that cannot see it.
            let Some(block) = world.block(at.0, at.1, at.2) else {
                continue;
            };
            let hearth = Kind::of(block);
            match (is_burning(block), self.burning.contains_key(&at)) {
                (true, false) => {
                    // **Adopted hot.** A cell that is already alight was
                    // burning when the world was last written, and it is
                    // burning now; bringing it back cold would stall every
                    // batch in every hearth of an old save for a minute,
                    // for a fire nobody put out.
                    let draught = hearth.map_or(0.0, Kind::draught);
                    let mut fire = Fire::laid(LAID_FIRE_C + draught);
                    fire.draught = draught;
                    self.embers.remove(&at);
                    self.burning.insert(at, fire);
                    self.dirty = true;
                }
                (false, true) => {
                    // Put out by something other than its fuel. If it is
                    // still a hearth it is still hot.
                    if let Some(fire) = self.burning.remove(&at) {
                        if hearth.is_some() {
                            self.embers.insert(at, fire.degrees);
                        }
                    }
                    self.dirty = true;
                }
                _ => {}
            }
            // A cooling hearth that has been broken or built over is not a
            // hearth any more, and its heat went with it.
            if hearth.is_none() {
                self.embers.remove(&at);
            }
        }

        // The embers cool, and before the early return below: a world
        // whose last fire has just gone out is exactly the world with
        // embers in it and nothing burning.
        self.embers.retain(|_, degrees| {
            *degrees -= FALL_PER_SECOND * dt;
            *degrees > 0.0
        });

        if self.burning.is_empty() {
            return Vec::new();
        }

        // Rain does not put a fire out instantly -- a fire under a
        // downpour dies over a minute or so, not the moment the first
        // drop lands, and a player who sees it guttering has time to
        // build something over it. Expressed as fuel burning faster,
        // which is what wet wood does.
        let weather_multiplier = if self.weather.is_wet() {
            1.0 + WET_BURN_MULTIPLIER * self.weather.intensity()
        } else {
            1.0
        };
        // ...and as a cooler fire, which is what it does first. See
        // `RAIN_COOLING_C`.
        let rain_cooling = RAIN_COOLING_C * self.weather.intensity();

        let mut went_out = Vec::new();
        self.burning.retain(|&at, fire| {
            // The draught from the block, when the block can be read. A
            // fire in an evicted chunk keeps the draught it had.
            if let Some(kind) = world.block(at.0, at.1, at.2).and_then(Kind::of) {
                fire.draught = kind.draught();
            }
            fire.exposed = weather_multiplier > 1.0 && open_to_the_sky(world, at);
            let burnt = dt * if fire.exposed { weather_multiplier } else { 1.0 };
            fire.burn(burnt);
            fire.smouldering = (fire.smouldering - burnt).max(0.0);
            fire.resinous = (fire.resinous - burnt).max(0.0);
            if fire.loads.is_empty() {
                went_out.push((at, fire.degrees));
                return false;
            }
            fire.degrees = approach(fire.degrees, fire.target(rain_cooling), dt);
            true
        });

        if went_out.is_empty() {
            return Vec::new();
        }
        self.dirty = true;
        went_out
            .into_iter()
            .filter_map(|((x, y, z), degrees)| {
                // Only if it is still a fire. Between the fuel running
                // out and this line nothing can have happened -- it is
                // the same tick -- but the map is also reconciled from
                // `pending`, and writing an unlit campfire over whatever
                // a player has since built there would be worse than
                // leaving a stale entry.
                if !world.block(x, y, z).is_some_and(is_burning) {
                    return None;
                }
                // **Whatever it was.** A kiln that has burnt through
                // its charcoal comes back as a kiln; writing a campfire
                // over it -- which is what a hard-coded id did -- would
                // turn a player's furnace into a ring of sticks the
                // first time they left it unattended.
                let cold = world
                    .block(x, y, z)
                    .and_then(primitive_shared::types::burnt_out)?;
                world.set(x, y, z, cold);
                // Out of fuel, not out of heat: it cools from here.
                self.embers.insert((x, y, z), degrees);
                Some(BlockChange {
                    global_x: x,
                    global_y: y,
                    global_z: z,
                    block_id: cold,
                })
            })
            .collect()
    }

    fn save_path(dir: &Path) -> PathBuf {
        dir.join("fires.bin")
    }

    /// Writes them out, atomically, the way the chests are written.
    pub fn save(&mut self, dir: &Path) -> std::io::Result<usize> {
        std::fs::create_dir_all(dir)?;
        let mut fires: Vec<(FirePos, Vec<Load>, f32)> = self
            .burning
            .iter()
            .map(|(&at, fire)| (at, fire.loads.clone(), fire.degrees))
            .collect();
        // Stable bytes for the same world, so a save with nothing
        // changed produces an identical file.
        fires.sort_by_key(|(at, _, _)| *at);
        let count = fires.len();
        let bytes = bincode::serialize(&SaveFile {
            version: SAVE_FORMAT_VERSION,
            fires,
        })
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let final_path = Self::save_path(dir);
        crate::stores::put(&final_path, &bytes)?;
        self.dirty = false;
        Ok(count)
    }

    /// Reads them back. A missing file means nothing is burning, which
    /// is what a world from before fires existed looks like.
    ///
    /// **A file this build cannot read is ignored rather than refused**,
    /// which is the opposite of what the chests do, and deliberately.
    /// Losing a chest is losing everything a player owns; losing the
    /// fuel timers is a fire that comes back with a full load, which the
    /// reconciliation in `step` would have done anyway.
    pub fn load(&mut self, dir: &Path) -> std::io::Result<usize> {
        let bytes = match std::fs::read(Self::save_path(dir)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        let Ok(SaveVersion { version }) = bincode::deserialize::<SaveVersion>(&bytes) else {
            return Ok(0);
        };
        // Off a disk an operator can edit: a fire with `NaN` fuel would
        // burn forever and never report going out.
        let usable = |seconds: f32| seconds.is_finite() && seconds > 0.0;
        let fires: Vec<(FirePos, Fire)> = match version {
            // **Before fires had a temperature.** All that was written was
            // how much fuel was left, and the only fuel a version-1 fire
            // can be said to have is what it was laid with. It was
            // burning, so it comes back hot -- the same answer `step`
            // gives a lit cell it has never seen.
            1 => {
                let Ok(save) = bincode::deserialize::<SaveFileV1>(&bytes) else {
                    return Ok(0);
                };
                save.fires
                    .into_iter()
                    .filter(|&(_, fuel)| usable(fuel))
                    .map(|(at, fuel)| {
                        let mut fire = Fire::laid(LAID_FIRE_C);
                        fire.loads[0].0 = fuel.min(MAX_FUEL_SECONDS);
                        (at, fire)
                    })
                    .collect()
            }
            SAVE_FORMAT_VERSION => {
                let Ok(save) = bincode::deserialize::<SaveFile>(&bytes) else {
                    return Ok(0);
                };
                save.fires
                    .into_iter()
                    .filter_map(|(at, loads, degrees)| {
                        let mut fire = Fire::laid(0.0);
                        fire.loads.clear();
                        // Nothing burns hotter than the hottest hearth on
                        // the hottest fuel, and a file that says otherwise
                        // is a file somebody edited; the fire climbs or
                        // falls to its real heat within the minute anyway.
                        fire.degrees = if degrees.is_finite() {
                            degrees.clamp(0.0, 2000.0)
                        } else {
                            0.0
                        };
                        // Through `add`, so the cap, the merging and the
                        // hottest-first order are the ones a live fire has
                        // rather than whatever the file claims.
                        for (seconds, heat) in loads {
                            if usable(seconds) && heat.is_finite() && heat >= 0.0 {
                                fire.add(seconds, heat);
                            }
                        }
                        (!fire.loads.is_empty()).then_some((at, fire))
                    })
                    .collect()
            }
            _ => return Ok(0),
        };
        self.burning.clear();
        self.embers.clear();
        self.burning.extend(fires);
        self.dirty = false;
        Ok(self.burning.len())
    }
}

/// How much faster wet wood burns away, at full storm intensity.
///
/// Six, so a fire caught in a downpour with a full initial load has
/// about forty seconds rather than four minutes. Long enough to notice
/// and do something about; short enough that "it is raining" is a fact
/// about your evening rather than a detail.
const WET_BURN_MULTIPLIER: f32 = 6.0;

/// Can the rain get at this cell?
///
/// Straight up, and only straight up: a roof one block above a fire
/// keeps it alight, and an overhang two cells to the side does not. Rain
/// that fell at an angle would be more honest and would also mean a
/// player could never be sure whether the shelter they built works,
/// which is the one thing a shelter has to be.
///
/// Bounded by the height of the world, so a fire under a mountain costs
/// a few dozen cell reads once a tick rather than a search.
fn open_to_the_sky(world: &dyn BlockWorld, at: FirePos) -> bool {
    let (x, y, z) = at;
    for above in (y + 1)..(primitive_shared::types::CHUNK_SIZE_Y as i32) {
        // A cell nobody has loaded is treated as open. It is the safe
        // way round: the alternative is a fire that never goes out
        // because the column over it happened to be evicted.
        let Some(block) = world.block(x, above, z) else {
            continue;
        };
        // Anything that fills its cell is a roof. A tuft of grass or a
        // stone lying on a ledge is not, which is right: you cannot
        // shelter under a daisy.
        if primitive_shared::types::is_collidable(block) {
            return false;
        }
    }
    true
}

#[cfg(test)]
#[path = "fire_tests.rs"]
mod tests;
