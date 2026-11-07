//! What a lit hearth does while nobody is looking at it.
//!
//! ## The things a furnace has to do
//!
//! * **Burn.** Fuel comes out of the fuel slot one item at a time, and
//!   the fire goes out when there is none left. This replaces the
//!   right-click that used to feed a fire: a hearth with a fuel slot
//!   does not need a gesture, and a gesture that stayed would be a
//!   second way to do one thing.
//! * **Cook.** If what is in the input slots adds up to a batch this
//!   hearth can run, it runs it -- over `hearth::batch_seconds`, not
//!   instantly, because the whole reason a furnace is a place rather
//!   than a menu is that it takes time you can spend elsewhere. **And only
//!   while the fire is hot enough for it** (`hearth::needs_degrees`): a
//!   batch in a fire that is too cool waits, with what it has done kept,
//!   rather than running at any heat because the fire happens to be lit.
//! * **Boil, char and leave ash.** A jug of pond water on the fire boils
//!   into good water; supper left in the tray of a fire hot enough to
//!   char it turns to ash a piece at a time; and every second piece of
//!   fuel leaves an ash. See `primitive_shared::hearth` for why each of
//!   those is the rule it is.
//! * **Say so.** Everything visible -- the flame, the heat, the progress
//!   bar, the slots -- goes to whoever has the screen open, and only to
//!   them.
//!
//! ## Why the state is split in three
//!
//! The contents live with the chests (`logic::containers`), because a
//! hearth is a container and everything already written for chests --
//! opening, moving, spilling on break, saving -- applies unchanged. The
//! fuel and the heat live with the fires (`logic::fire`), because that is
//! what decides whether the block is alight and it was already saved
//! beside the world. What is left lives here, and **none of it is saved**:
//!
//! * the cooking progress, because a batch interrupted by a server
//!   restart starting again is the honest answer and a save format for a
//!   progress bar is not;
//! * how long supper has sat in a charring tray, because a restart that
//!   gives a player thirty more seconds to fetch it harms nobody;
//! * the half of an ash a fire is owed, because half an ash is nothing.

use std::collections::HashMap;

use primitive_shared::hearth::{self, Batch, Kind};
use primitive_shared::inventory::Inventory;

use crate::logic::containers::{ChestPos, Chests};
use crate::logic::fire::Fires;

/// How much fuel of the heat in the slot has to be left before the next
/// item is drawn from it.
///
/// Not zero, and the reason is the block update: a fire that runs to
/// nothing goes *out* (see `Fires::step`), which writes the cold block
/// into the world and tells every client about it. Topping up while
/// there is still a moment left means a hearth with fuel in its slot
/// burns continuously rather than flickering out and being relit twice a
/// minute. See `Fires::wants` for what "of the heat" means.
const TOP_UP_BELOW: f32 = 1.0;

/// How much ash one piece of fuel leaves.
///
/// **TerraFirmaCraft's half**, which it rolls for: a coin per log, one
/// ash on heads. Here it is counted instead -- every second piece, exactly
/// -- because the average is the same, the player cannot tell the
/// difference, and a coin in the middle of a hearth is a coin in the
/// middle of every test of one.
const ASH_PER_FUEL: f32 = 0.5;

/// How often a hearth whose contents did not change still tells whoever
/// is watching it what its fire is doing, in seconds.
///
/// **The gauge has to move on its own**, which is the rack's lesson (see
/// the tick loop) learnt again: a temperature climbs for half a minute
/// without a single slot changing, and a screen told only about changes
/// would show the fire at whatever heat it had when the screen opened.
/// Once a second is as often as a player reads a gauge, and it costs
/// nothing for a hearth nobody has open -- `broadcast_chest_state` asks
/// that first.
const REPORT_EVERY: f32 = 1.0;

/// How near a hearth somebody has to be standing to be its cook, in blocks.
///
/// Four: within arm's reach of the tray and a step or two, which is where
/// a person minding a fire stands -- and near enough that the cook of a
/// supper in the hut is never the neighbour on the other side of the
/// wall.
pub const TENDING_REACH: f32 = 4.0;

/// Somebody who might be minding a fire: where they stand, and the state
/// they would cook in.
///
/// Read by the tick loop under each player's own lock, before the fires
/// and the chests are taken -- the player lock is never taken inside
/// those two (see `heat_within_reach` for the deadlock the other order
/// is), so this is a copy and not a borrow.
#[derive(Debug, Clone, Copy)]
pub struct Cook {
    pub at: (f32, f32, f32),
    pub maker: primitive_shared::quality::Maker,
}

/// Who cooked what came off this hearth: whoever is standing nearest it,
/// within [`TENDING_REACH`], at the moment the batch is done.
///
/// **A hearth has no maker -- the fire does the work -- so this decides
/// who it is**, and three people were candidates:
///
/// * **Whoever put the food in**, remembered on the hearth. It is the
///   first answer and it is wrong about what cooking is: loading a spit
///   and walking off to the mine is not cooking, and the supper that
///   came off unattended was nobody's work. It also needs a memory per
///   hearth threaded through four different gestures (a drag, a
///   shift-click, a move-all, a sort), each of which could forget it.
/// * **Whoever takes it out.** Judged at the tray, hours later, by a
///   person who may have slept in between: a supper cooked by a starving
///   cook comes out fine because a rested one lifted it off -- and the
///   whole tray is one stack by then, so the taker's roll lands on meat
///   they never saw cook. The judgement has to be made when the work is.
/// * **Whoever is minding the fire when it comes off** (this). One
///   moment, one place in the code, and a decision for the player rather
///   than a chore: stay by the fire and the meat is as good as the cook
///   is today -- which, tired and cold, can be *worse* than plain -- or
///   leave it and it comes out unmarked, exactly as it always did.
///
/// Nearest rather than "best of those present", so two people at one
/// fire cannot choose the rested one's roll by standing still.
pub fn cook_at(cooks: &[Cook], at: ChestPos) -> Option<primitive_shared::quality::Maker> {
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    cooks
        .iter()
        .map(|cook| {
            let (dx, dy, dz) = (cook.at.0 - centre.0, cook.at.1 - centre.1, cook.at.2 - centre.2);
            ((dx * dx + dy * dy + dz * dz).sqrt(), cook.maker)
        })
        .filter(|&(distance, _)| distance <= TENDING_REACH)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, maker)| maker)
}

/// What one hearth is doing, for the screen.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Progress {
    /// Seconds of the current batch already done.
    pub cooked: f32,
    /// Seconds one batch takes here, or zero if nothing is cooking.
    pub batch: f32,
    /// How hot the batch wants the fire, or zero if there is no batch.
    pub needs: f32,
}

impl Progress {
    /// How far along, 0..1. Zero when nothing is cooking.
    pub fn fraction(self) -> f32 {
        if self.batch <= 0.0 {
            return 0.0;
        }
        (self.cooked / self.batch).clamp(0.0, 1.0)
    }
}

/// What a tick of the hearths did, for the tick loop to pass on.
#[derive(Debug, Default)]
pub struct Stepped {
    /// Hearths whose contents changed: fuel drawn, a batch done, a jug
    /// boiled, a piece of supper charred. Everyone watching one is sent
    /// its contents.
    pub changed: Vec<ChestPos>,
    /// Of those, the ones that finished a batch.
    ///
    /// **Apart from `changed`**, because the mods' `SmeltingFinished` is
    /// about a batch coming out and not about a log going in. When the two
    /// were one list, every piece of fuel a hearth drew told every mod that
    /// something had been smelted.
    pub finished: Vec<ChestPos>,
    /// Hearths whose contents did not change but whose fire did, once a
    /// second, so the gauge on an open screen moves. See [`REPORT_EVERY`].
    pub warming: Vec<ChestPos>,
}

/// Every hearth that is part way through a batch.
#[derive(Default)]
pub struct Smelting {
    progress: HashMap<ChestPos, f32>,
    /// Seconds cooked food has sat in a tray hot enough to char it.
    scorch: HashMap<ChestPos, f32>,
    /// The fraction of an ash each fire has earned and not yet made.
    ash_owed: HashMap<ChestPos, f32>,
    /// Seconds since the gauges were last sent.
    since_report: f32,
    stepped: Stepped,
}

impl Smelting {
    pub fn new() -> Self {
        Self::default()
    }

    /// How far along the hearth at `at` is, and how hot it needs to be.
    pub fn progress(&self, at: ChestPos, contents: &Inventory, kind: Kind) -> Progress {
        let cooked = self.progress.get(&at).copied().unwrap_or(0.0);
        match hearth::next_batch(kind, contents) {
            Some(batch) => Progress {
                cooked,
                batch: batch.seconds(kind),
                needs: batch.degrees(),
            },
            None => Progress {
                cooked,
                batch: 0.0,
                needs: 0.0,
            },
        }
    }

    /// One tick of every hearth with any heat in it.
    ///
    /// Takes the two stores rather than reaching for them, because the
    /// lock order matters: the tick loop holds the fire map and the
    /// container store together in exactly one place, which is the only
    /// way to be sure it is always the same order.
    pub fn step(
        &mut self,
        fires: &mut Fires,
        chests: &mut Chests,
        block_at: impl Fn(ChestPos) -> Option<primitive_shared::types::BlockId>,
        cooks: &[Cook],
        dt: f32,
    ) -> Stepped {
        self.stepped = Stepped::default();
        // **Every hearth with heat in it, not only the burning ones.** A
        // kiln that has just burnt through its fuel is still hot, and the
        // batch in it is still cooking if it is hot enough -- see
        // `Fires::heated_cells`. A copy of the list, because feeding one
        // takes the fire map mutably.
        let heated: Vec<ChestPos> = fires.heated_cells();
        for &at in &heated {
            let Some(block) = block_at(at) else {
                continue; // the chunk is not loaded; it is nobody's business
            };
            let Some(kind) = Kind::of(block) else {
                continue; // a fire map entry for something that is not a hearth
            };
            let contents = chests.contents(at);
            self.feed_from_slot(fires, chests, at, &contents);
            let degrees = fires.degrees(at);
            self.cook(chests, at, kind, &contents, degrees, cooks, dt);
            self.char_supper(chests, at, &contents, degrees, dt);
        }
        // A hearth that has gone cold is not cooking, charring or owed
        // anything, and none of it is kept: relighting starts the batch
        // again, which is what happens to a pot left to go cold.
        //
        // **Burning *or* hot, not hot alone.** A fire struck a moment ago
        // is alight at nought degrees -- it has not caught yet -- and the
        // first version of this asked only about the heat, so the half an
        // ash owed for the first log it drew was thrown away on the same
        // tick it was earned, and a fire fed from cold never made ash.
        let alive = |at: &ChestPos| fires.fuel_left(*at).is_some() || fires.degrees(*at) > 0.0;
        self.progress.retain(|at, _| alive(at));
        self.scorch.retain(|at, _| alive(at));
        self.ash_owed.retain(|at, _| alive(at));

        self.since_report += dt;
        if self.since_report >= REPORT_EVERY {
            self.since_report = 0.0;
            let changed = &self.stepped.changed;
            self.stepped.warming = heated.into_iter().filter(|at| !changed.contains(at)).collect();
        }
        std::mem::take(&mut self.stepped)
    }

    /// Draws one item out of the fuel slot when the fire wants it.
    ///
    /// Asked of the copy the tick already took, and only then of the
    /// store, so a hearth whose slot has nothing the fire wants -- which is
    /// nearly every hearth on nearly every tick -- costs no edit at all.
    fn feed_from_slot(
        &mut self,
        fires: &mut Fires,
        chests: &mut Chests,
        at: ChestPos,
        contents: &Inventory,
    ) {
        let Some(fuel) = contents.block_in(hearth::FUEL_SLOT) else {
            return;
        };
        let (Some(seconds), Some(degrees)) = (hearth::fuel_seconds(fuel), hearth::fuel_degrees(fuel))
        else {
            return;
        };
        if !fires.wants(at, degrees, TOP_UP_BELOW) {
            return;
        }
        // Re-checked inside the edit: the copy is from the top of this
        // tick, and the fire is only fed if the item is really still there
        // to be spent.
        let fed = chests.edit(at, |contents| {
            if contents.block_in(hearth::FUEL_SLOT) != Some(fuel)
                || !fires.feed_with(at, seconds, degrees)
            {
                return false;
            }
            contents.take_from(hearth::FUEL_SLOT, 1);
            true
        });
        if !fed {
            return;
        }
        // **What it was fed is the smoke's business** (`Fires::smoulder`):
        // the fire map keeps heats, and a green log's heat is a lesser
        // seasoned fuel's, so the fuel is told to it here, where it is known.
        if hearth::burns_green(fuel) {
            fires.smoulder(at, seconds);
        }
        // ...and so is whether it was a needle tree's: the rack over it
        // smokes bitter (`smoking::smokes_bitter`).
        if primitive_shared::smoking::smokes_bitter(fuel) {
            fires.resin(at, seconds);
        }
        self.stepped.changed.push(at);

        let owed = self.ash_owed.entry(at).or_insert(0.0);
        *owed += ASH_PER_FUEL;
        if *owed >= 1.0 {
            *owed -= 1.0;
            // Into the ash slot, or nowhere if it is full: a hearth whose
            // ash nobody empties has ash blowing off it, which is what a
            // real one does, and nothing stops.
            chests.edit(at, |contents| {
                contents.add_within(
                    hearth::ASH_SLOT..hearth::ASH_SLOT + 1,
                    primitive_shared::types::BLOCK_ASH,
                    1,
                )
            });
        }
    }

    /// Advances the batch, and finishes it if it is done.
    // One hearth's tick, and every argument is the tick's own copy of
    // something a lock already holds; a struct of them would be a type
    // made only to hide a count.
    #[allow(clippy::too_many_arguments)]
    fn cook(
        &mut self,
        chests: &mut Chests,
        at: ChestPos,
        kind: Kind,
        contents: &Inventory,
        degrees: f32,
        cooks: &[Cook],
        dt: f32,
    ) {
        let Some(batch) = hearth::next_batch(kind, contents) else {
            // Nothing to do: the progress goes back to zero rather than
            // waiting, or a hearth would keep half a batch of something
            // it is no longer making and hand it to whatever was loaded
            // next.
            self.progress.remove(&at);
            return;
        };
        if degrees < batch.degrees() {
            // **Too cool: it waits, and keeps what it has done.** Not
            // reset, because the fire dipping for a moment -- a shower, a
            // log going on under charcoal -- is not the batch being taken
            // off the heat, and a player who fixed it should not have to
            // wait the whole batch again.
            return;
        }
        let cooked = self.progress.entry(at).or_insert(0.0);
        *cooked += dt;
        if *cooked < batch.seconds(kind) {
            return;
        }
        *cooked = 0.0;
        // Re-checked inside the edit: `next_batch` was asked of a copy,
        // and between then and now a player at the screen may have taken
        // the ingredients out -- or swapped them for something that wants
        // a hotter fire than this one is.
        // Judged here, as it comes off, out of whoever is minding it: see
        // `cook_at`. The roll is the server's, as every roll is.
        let quality = cook_at(cooks, at)
            .map(|maker| maker.judge(crate::logic::rng::Rng::from_clock().range(0.0, 1.0)));
        if let Some(done) = chests.edit(at, |contents| finish(contents, kind, degrees, quality)) {
            self.stepped.changed.push(at);
            if matches!(done, Batch::Recipe(_)) {
                self.stepped.finished.push(at);
            }
        }
    }

    /// Chars one piece of supper left in the tray of a fire hot enough.
    fn char_supper(
        &mut self,
        chests: &mut Chests,
        at: ChestPos,
        contents: &Inventory,
        degrees: f32,
        dt: f32,
    ) {
        if !hearth::is_charring(contents, degrees) {
            // Taken out, or the fire fell below orange: the clock starts
            // again. A piece that sat twenty-nine seconds on a fire and was
            // rescued is rescued, not owed.
            self.scorch.remove(&at);
            return;
        }
        let sat = self.scorch.entry(at).or_insert(0.0);
        *sat += dt;
        if *sat < hearth::CHAR_SECONDS {
            return;
        }
        *sat = 0.0;
        if chests.edit(at, hearth::char_one) {
            self.stepped.changed.push(at);
        }
    }
}

/// Runs whatever batch the hearth is loaded for *now*, if the fire is hot
/// enough for it, and says which it was.
///
/// **What is loaded now, not what was loaded when it started.** This used
/// to compare the two and then run the new one either way, which is the
/// same thing said twice. What it did not do was ask about heat, and with
/// heat in the rules that is the case that matters: a player who swaps
/// the meat on a wood fire for ore in the last second of the batch must
/// not get an ingot out of a fire that could never have melted it.
fn finish(
    contents: &mut Inventory,
    kind: Kind,
    degrees: f32,
    quality: Option<primitive_shared::quality::Quality>,
) -> Option<Batch> {
    let batch = hearth::next_batch(kind, contents)?;
    if degrees < batch.degrees() {
        return None;
    }
    let done = match batch {
        // **Raw pottery is rolled for, a piece at a time**, against how wet
        // it went in (`clay::crack_chance`). The server's dice, as every
        // roll is; one generator for the batch, so four bricks are four
        // throws and not one throw read four times.
        Batch::Recipe(recipe) if recipe.inputs.iter().any(|&(block, _)| primitive_shared::clay::is_raw_pottery(block)) => {
            let mut dice = crate::logic::rng::Rng::from_clock();
            hearth::complete_fired(contents, recipe, quality, || dice.range(0.0, 1.0)).is_some()
        }
        Batch::Recipe(recipe) => hearth::complete_made(contents, recipe, quality),
        Batch::Boil => hearth::boil(contents),
    };
    done.then_some(batch)
}

#[cfg(test)]
#[path = "smelting_tests.rs"]
mod tests;
