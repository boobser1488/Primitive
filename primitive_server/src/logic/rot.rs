//! Food going off: the clock, and the pass that runs it over every
//! pack, every chest and every stack lying on the ground.
//!
//! ## What this is for
//!
//! Hunger without rot has a hole in it, and a player finds the hole on
//! the first good evening: one boar is eight cuts, eight cuts cooked is
//! eighty points of bar, and eighty points in a chest is the end of ever
//! having to hunt again. The rules for *what* keeps and for how long are
//! in [`primitive_shared::food`] -- raw meat a day, cooked meat two, a
//! loaf four, dried meat a season and grain for ever, which is the reason
//! to build a rack and to keep the harvest as grain.
//! This module is only the clock that applies them, and the walk over
//! everywhere a stack can be.
//!
//! ## Why a pass on a coarse clock and not a timer per stack
//!
//! A stack's age is three bits in its block id (see `food::rot_stage`),
//! not a timestamp, so there is nothing to compare against a clock per
//! slot. Instead the world's food is aged **one step at a time, all of
//! it together**, [`primitive_shared::food::ROT_STEPS_PER_DAY`] times a
//! day. That is a quarter of a game day between steps -- two and a half
//! real minutes by default -- which is coarse on purpose: the finest
//! thing a player can see is one stage of eight, and stepping finer
//! than the thing being stepped would be spending ticks to move a
//! number nobody can watch.
//!
//! The cost of the pass is what it walks: forty slots per connected
//! player, forty per chest that holds anything, one closure per dropped
//! stack -- and one climate sample per chest and per drop that actually
//! has something perishable in it, which is why the pass looks before
//! it samples. At two and a half minutes apart it does not register.
//!
//! ## Cold keeps
//!
//! Below freezing nothing ages. It is the same temperature the racks
//! stop curing at and it is read off the same sample the player's own
//! warmth comes from ([`crate::logic::climate`]), so the tundra, a
//! winter night and a cave under the snow are all a larder -- and a
//! chest in the cold is a *reason to site a chest*, which is what turns
//! "put food somewhere" into a decision. A player's pack is judged by
//! the ambient already on their state, sampled twice a second for the
//! body; a chest and a drop are sampled where they sit, so a haunch by
//! the hearth goes off at the hearth's temperature and not the night's.
//!
//! **Cool slows it**, between the frost and [`COOL_BELOW_C`]: a stack there
//! ages at half its pace ([`Keeping`]). That is the cellar -- the ground
//! holds the year's average (`climate::earth_shares`), and in temperate
//! country the year's average is cellar-cold. A carcass on the ground is
//! given the same band on its own clock (`carrion`), because "a day is a
//! day" has to mean the same thing for a haunch in a pack and for the animal
//! it was cut from.
//!
//! Rain is deliberately **not** a factor here, though it is for the
//! racks: wet stops drying, and it would be reasonable for wet to
//! hasten rot, but a player has no way to keep a *drop* out of the rain
//! and a mechanic that punishes what cannot be answered is a chore.
//!
//! ## What else it steps: clay drying and wood seasoning
//!
//! Two things change on their own the way food does, slowly and a stage at
//! a time, and both ride this clock rather than one of their own: **raw
//! pottery dries** (`clay`, a stage a day in a pack or a chest, stopped by
//! frost and rain, halved by damp air) and **a green log seasons** (`wood`,
//! a stage every two days in a chest or a pack under a roof, a stage a day
//! in a log pile, stopped by rain). Their stages live in the stack's own id,
//! as a haunch's age does, so this walk over every pack, chest and drop is
//! already the walk they need -- a second clock would be a second walk over
//! the same slots. The look-before-you-sample rule covers them too
//! ([`Rot::holds_changing`]): a chest of seasoned wood and fired pots costs
//! no weather.
//!
//! **...and a plant dug up with its root wilts** (`garden::wilted`) on the
//! same walk and the same terms: its stage is in its id, it goes on in a
//! pack, a chest or lying in the grass, and after the last it is withered
//! stalks. The sun and the heat hurry it; the cool, the frost, the rain and
//! damp country slow it, in `garden`'s own bands -- rain is the one thing
//! here that keeps something rather than stopping it, because a clod in a
//! shower is being watered.
//!
//! **Neither is the food's cellar rule.** Cold keeps meat; it does not keep
//! a pot wet or a log green, so [`Rot::cured`] is handed the world's own
//! step, not the one [`Keeping::clock`] slowed.
//!
//! ## What it does not do
//!
//! - **A chest in a chunk nobody has loaded is not aged.** The same
//!   rule every periodic pass on this server follows, for the same
//!   reason: reading the world through `cached_block` and only through
//!   it is what stops a background step from generating terrain. It is
//!   also the same honesty the racks have -- the world stands still
//!   where nobody is -- and the gift runs the other way from the
//!   racks': meat in a far camp waits for you. Let it.
//! - **The clock's phase is not saved.** A restart loses at most a
//!   quarter of a day of ageing, in the player's favour, and nothing
//!   else: the stage itself is in the id, and the id is what every
//!   container save already writes. A `rot.bin` for one float was not
//!   worth a file format.

use std::sync::Arc;

use primitive_shared::food::{self, ROT_STEPS_PER_DAY};
use primitive_shared::{clay, wood};
use primitive_shared::inventory::{Inventory, Stack};
use primitive_shared::types::BLOCK_AIR;

use crate::logic::climate::Ambient;
use crate::logic::containers::{ChestPos, Chests};
use crate::logic::items::{Item, Items};

/// At or below this, in the degrees `body` measures in, nothing ages.
///
/// Zero, the same line `drying::NO_CURE_BELOW_C` draws: freezing is
/// freezing, and a player who has learned that the rack stops in the
/// frost should be able to guess that the meat does too.
pub const KEEPS_BELOW_C: f32 = 0.0;

/// At or below this, and above [`KEEPS_BELOW_C`], food ages at **half** its
/// pace: a step of the clock in two passes over it.
///
/// **Twelve, because of the rule of ten.** The things that spoil food are
/// living things, and like most of life they slow by about half for every
/// ten degrees colder: meat on a summer's evening at twenty-odd degrees and
/// meat in a cellar at eight to ten differ by that half, which is the whole
/// reason cellars were dug. Twelve puts a temperate root cellar -- the
/// year's average of a meadow, eight or nine degrees, which is what the
/// ground holds (`climate::earth_shares`) -- inside the line with room to
/// spare, and keeps a cellar in the tropics outside it, where the ground's
/// average is twenty-five and salt and the rack are the only larder there is.
///
/// That split is the decision. In the north a hole in a hillside is a
/// larder; in the south it is a hole, and the salt has to be fetched.
///
/// Rejected: a continuous rate, ten per cent slower per degree. It is the
/// truer curve, and it needs a remainder carried per stack, which is the
/// field `food`'s note on ageing already refused. Two bands a player can
/// name -- "the frost keeps it, the cellar slows it" -- are also two things
/// a player can plan around, where a curve is a number they cannot see.
pub const COOL_BELOW_C: f32 = 12.0;

/// How the weather where a stack sits treats it on a step of the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keeping {
    /// Frozen: nothing ages.
    Frozen,
    /// Cellar-cool: ages on every second step.
    Cool,
    /// Everything else: ages at its own pace.
    Warm,
}

impl Keeping {
    pub fn of(ambient: &Ambient) -> Keeping {
        if ambient.temperature_c <= KEEPS_BELOW_C {
            Keeping::Frozen
        } else if ambient.temperature_c <= COOL_BELOW_C {
            Keeping::Cool
        } else {
            Keeping::Warm
        }
    }

    /// The step of the food's own clock this step of the world's is, or
    /// `None` if the food does not age on it at all.
    ///
    /// **Cool halves the step number rather than skipping odd steps**, and
    /// that difference is the bug it avoids: the larder ages on every
    /// fourth, twenty-fourth or seventy-second step (`food::rot_every`),
    /// all of them even, so "skip the odd ones" would slow the fresh meat
    /// and leave the salted meat exactly where it was. Halving the count
    /// slows every food by the same half.
    pub fn clock(self, step: u64) -> Option<u64> {
        match self {
            Keeping::Frozen => None,
            Keeping::Warm => Some(step),
            Keeping::Cool => step.is_multiple_of(2).then_some(step / 2),
        }
    }
}

/// The clock. One per server, owned by the tick loop the way its
/// rainfall is, because it is a counter and nothing else has any
/// business reading it.
#[derive(Default)]
pub struct Rot {
    /// Seconds since the last step.
    since: f32,
    /// How many steps this pass has taken, which is what tells the larder
    /// from the hunt: a salted haunch ages on one step in four and a dried
    /// one on one in twenty-four (`food::rot_every`), and a pass that asked
    /// `food::aged` alone aged everything on every step -- so drying bought
    /// nothing at all, and a month in a pack turned the rack's meat to rot.
    step: u64,
}

impl Rot {
    pub fn new() -> Self {
        Self::default()
    }

    /// How long one step is, in real seconds, for a day of this length.
    ///
    /// Derived from the day rather than fixed, so an operator who makes
    /// the day an hour gets meat that lasts an hour: the promise is
    /// "raw meat keeps a day", and a day is whatever the server says.
    pub fn step_seconds(day_length_seconds: f32) -> f32 {
        // A floor of a second, so a nonsense day length in a settings
        // file (zero, negative, NaN) cannot make every tick a step.
        let day = if day_length_seconds.is_finite() {
            day_length_seconds.max(0.0)
        } else {
            0.0
        };
        (day / ROT_STEPS_PER_DAY as f32).max(1.0)
    }

    /// Has enough time passed for another step?
    ///
    /// `dt` is clamped to a second, as every interval on this server
    /// clamps its own: a frame that took five seconds must not be five
    /// seconds of rot applied at once. The remainder is kept rather
    /// than zeroed, for the reason `water::Rainfall::due` keeps its own
    /// -- a server a hair over its tick budget would otherwise drift
    /// slow for ever.
    pub fn due(&mut self, dt: f32, day_length_seconds: f32) -> bool {
        self.since += dt.clamp(0.0, 1.0);
        let step = Self::step_seconds(day_length_seconds);
        if self.since < step {
            return false;
        }
        self.since = (self.since - step).min(step);
        self.step = self.step.wrapping_add(1);
        true
    }

    /// Is there anything in here that could go off?
    ///
    /// Asked before a climate sample is paid for. Most chests in the
    /// world are stone and tools, and most of the cost of this pass
    /// would otherwise be sampling the weather over them.
    pub fn holds_perishables(inventory: &Inventory) -> bool {
        inventory
            .slots()
            .iter()
            .flatten()
            // ...and what is in a jug, open or sealed (`seal`): the rot
            // reaches in now, so the look before the sample has to.
            .any(|stack| food::is_perishable(stack.block) || primitive_shared::seal::perishable_inside(stack))
    }

    /// Is there anything in here that dries or seasons: raw pottery that is
    /// not bone-dry, a log that is not seasoned?
    pub fn holds_curing(inventory: &Inventory) -> bool {
        // ...and a jug the weather can change: a seal the heat or the rain
        // opens, water the heat takes (`seal::weathers`).
        inventory
            .slots()
            .iter()
            .flatten()
            .any(|stack| Self::cures(stack.block) || primitive_shared::seal::weathers(stack))
    }

    /// Anything a step of this clock could change: food, clay, green wood.
    pub fn holds_changing(inventory: &Inventory) -> bool {
        Self::holds_perishables(inventory) || Self::holds_curing(inventory)
    }

    fn cures(block: primitive_shared::types::BlockId) -> bool {
        clay::is_drying(block)
            || wood::is_green(block)
            || primitive_shared::wet::is_wet(block)
            || primitive_shared::ferment::is_working(block)
            || primitive_shared::garden::is_rooted(block)
    }

    /// What the weather here is to a plant dug up with its root
    /// (`garden::WiltAir`): the air, whether the sun is on it, whether rain
    /// or water is, and whether the country is damp -- the racks' own line
    /// for damp (`drying::damp_share`).
    pub fn wilt_air(ambient: &Ambient) -> primitive_shared::garden::WiltAir {
        primitive_shared::garden::WiltAir {
            temperature_c: ambient.temperature_c,
            sun: ambient.sun_c > 0.0,
            wet: ambient.getting_wet,
            damp: crate::logic::drying::damp_share(ambient.humidity) < 0.75,
        }
    }

    /// What one step of the world's clock, number `step`, makes of a stack
    /// that dries rather than rots, where the weather is `ambient`.
    ///
    /// - **Rain on it stops both.** A pot in a pack in a downpour is not
    ///   drying, and a log in one is not seasoning.
    /// - **Clay dries anywhere above freezing**, a stage every
    ///   [`clay::DRIES_EVERY`] steps, and every twice that in damp country
    ///   (`drying::damp_share` under three quarters -- the swamp's end of
    ///   the map): a swamp camp's pots want a day in the sun.
    /// - **A log seasons only under a roof** (`Ambient::sheltered`), a stage
    ///   every [`wood::SEASONS_EVERY_UNDER_A_ROOF`] steps. A log carried
    ///   about in the open, or lying in the grass, lies in the dew; the log
    ///   pile, which is stepped on its own and faster, is how firewood is
    ///   seasoned outdoors (`pits::Pits::season_piles`).
    pub fn cured(block: primitive_shared::types::BlockId, step: u64, ambient: &Ambient) -> primitive_shared::types::BlockId {
        // **A young cheese and a must work whatever the sky is doing**, and
        // so before the rain's early return: a jug and a pressed curd keep
        // the rain out, and what moves them on is the air (`ferment`). On
        // the world's own step and not the cellar's slowed one -- the
        // cellar's effect on them is `ferment`'s to say, and it says the
        // opposite of what it says for meat: a cheese *ripens* there.
        if primitive_shared::ferment::is_working(block) {
            return primitive_shared::ferment::worked(block, step, ambient.temperature_c);
        }
        // **A plant out of the ground wilts, rain or no rain** -- the rain
        // only slows it (`garden::wilt_pace`) -- and so before the rain's
        // early return, which would have kept a clod alive in every shower.
        // On the world's own step: the cold's slowing is `garden`'s to say,
        // in its own bands, not the cellar's halving meant for meat.
        if primitive_shared::garden::is_rooted(block) {
            return primitive_shared::garden::wilted(block, step, Self::wilt_air(ambient));
        }
        if ambient.getting_wet {
            return block;
        }
        // **Wet things dry where there is warmth to dry them**: a chest by
        // the hearth, a bundle left in the sun (`wet`). On this slow clock
        // for what is not carried -- a pack dries on the player's own sample
        // (`wet::pack_weather`) -- and in one step, because wet is one bit.
        // Not in a cold chest in the shade, which is how a store of tinder
        // stays wet until somebody moves it to the fire.
        if primitive_shared::wet::is_wet(block) {
            return if ambient.near_fire || ambient.sun_c > 0.0 {
                primitive_shared::wet::dried(block)
            } else {
                block
            };
        }
        if clay::is_drying(block) {
            if ambient.temperature_c <= KEEPS_BELOW_C {
                return block;
            }
            let damp = crate::logic::drying::damp_share(ambient.humidity) < 0.75;
            let every = u64::from(clay::DRIES_EVERY) * if damp { 2 } else { 1 };
            return if step.is_multiple_of(every) { clay::drier(block) } else { block };
        }
        if wood::is_green(block) && ambient.sheltered && step.is_multiple_of(u64::from(wood::SEASONS_EVERY_UNDER_A_ROOF)) {
            return wood::season_a_stage(block);
        }
        block
    }

    /// One step of the drying and the seasoning over one container: every
    /// stack that changed rewritten in its own slot at its own count, and
    /// its wear word kept -- a bowl off the wheel carries its maker's grade
    /// there (`quality`). Answers whether anything changed.
    pub fn cure_inventory(inventory: &mut Inventory, step: u64, ambient: &Ambient) -> bool {
        let mut changed = false;
        for slot in 0..inventory.slots().len() {
            let Some(stack) = inventory.slots()[slot] else {
                continue;
            };
            let next = Self::cured(stack.block, step, ambient);
            if next == stack.block {
                continue;
            }
            inventory.take_slot(slot);
            if let Some(left) = inventory.put_in_slot(slot, Stack::worn(next, stack.count, stack.damage)) {
                inventory.add_worn(left.block, left.count, left.damage);
            }
            changed = true;
        }
        changed
    }

    /// One step of the clock over one container. Answers whether
    /// anything in it changed.
    ///
    /// Every perishable stack is rewritten **in its own slot at its own
    /// count**: a stack that went off is a stack of rot where the meat
    /// was, not a stack of rot wherever `add` found room. The slot is
    /// where the player left it, and food that jumps around the pack
    /// when it turns is food the player cannot keep an eye on.
    pub fn age_inventory(inventory: &mut Inventory, step: u64) -> bool {
        let mut changed = false;
        for slot in 0..inventory.slots().len() {
            let Some(stack) = inventory.slots()[slot] else {
                continue;
            };
            let next = food::aged_on(stack.block, step);
            if next == stack.block {
                // **What is in a jug goes off as well** -- at its own pace in
                // an open one, a quarter of it under a seal (`seal`). The jug
                // keeps its slot, its count and its seal; only the goods in
                // its word move on.
                if let Some(aged) = primitive_shared::seal::aged_inside(&stack, step) {
                    inventory.take_slot(slot);
                    if let Some(left) = inventory.put_in_slot(slot, aged) {
                        inventory.add_worn(left.block, left.count, left.damage);
                    }
                    changed = true;
                }
                continue;
            }
            // **Something cooked well keeps better**, and the coin is
            // flipped here rather than stored anywhere: the ages
            // themselves are three bits of a block id (`food`, "going
            // off") and a per-stack rate would need a per-stack clock,
            // which is the field that note refused. See
            // `quality::keeping_chance`.
            //
            // The "coin" is a hash of the step and the slot and not a
            // generator, for `minigame::target`'s reason: a stream with
            // state would have to be stepped in the same order on both
            // sides of a restart, and a hash of what the situation
            // already is gives the same answer wherever it is asked.
            if Self::kept(stack, step, slot) {
                continue;
            }
            inventory.take_slot(slot);
            // A slot just emptied takes the whole stack: rot stacks as
            // high as anything that becomes it (there is a test in
            // `food` that says so), and a perishable has no wear to
            // carry over. If that test is ever wrong, the tail goes to
            // `add` rather than to nowhere -- moved is better than gone.
            if let Some(left) = inventory.put_in_slot(slot, Stack::new(next, stack.count)) {
                inventory.add(left.block, left.count);
            }
            changed = true;
        }
        changed
    }

    /// Did this stack's quality carry it past one step of the clock?
    ///
    /// Never for an unjudged stack: `keeping_chance` is zero at the middle
    /// of the scale, so every crumb in every world written before quality
    /// existed goes off exactly as fast as it always did.
    fn kept(stack: Stack, step: u64, slot: usize) -> bool {
        let chance = primitive_shared::quality::keeping_chance(stack.quality());
        if chance <= 0.0 {
            return false;
        }
        // One round of the integer hash `minigame::target` uses.
        let mut h = (step as u32)
            .wrapping_mul(0x9E37_79B9)
            ^ (slot as u32).wrapping_mul(0x85EB_CA6B)
            ^ u32::from(stack.block);
        h ^= h >> 16;
        h = h.wrapping_mul(0x7FEB_352D);
        h ^= h >> 15;
        h = h.wrapping_mul(0x846C_A68B);
        h ^= h >> 16;
        (h % 1000) as f32 / 1000.0 < chance
    }

    /// One step over every chest that holds something perishable.
    ///
    /// `ambient_at` answers the weather over a chest, or `None` for one
    /// in a chunk nobody has loaded -- which is left exactly as it is,
    /// see the note at the top. Answers which chests changed, so the
    /// caller can tell whoever has one open; a chest that only ages is
    /// a chest whose screen has to be redrawn.
    pub fn age_chests(
        chests: &mut Chests,
        step: u64,
        mut ambient_at: impl FnMut(ChestPos) -> Option<Ambient>,
    ) -> Vec<ChestPos> {
        let mut changed = Vec::new();
        for at in chests.positions() {
            // `contents` clones forty slots; done once, and only the
            // ones with something that can change go on to pay for a
            // climate sample.
            if !Self::holds_changing(&chests.contents(at)) {
                continue;
            }
            let Some(ambient) = ambient_at(at) else {
                continue;
            };
            let aged = match Keeping::of(&ambient).clock(step) {
                Some(own) => chests.edit(at, |contents| Self::age_inventory(contents, own)),
                None => false,
            };
            // The world's step, not the cellar's: cold keeps meat, not a
            // wet pot or a green log (see the note at the top).
            let cured = chests.edit(at, |contents| Self::cure_inventory(contents, step, &ambient));
            // ...and the jugs in it: a wax seal by a hearth runs, a clay one
            // in the rain is mud, and open water in the heat goes to the air.
            let weathered = chests.edit(at, |contents| {
                crate::logic::seals::weather_jugs(contents, ambient.temperature_c, ambient.getting_wet).any()
            });
            if aged || cured || weathered {
                changed.push(at);
            }
        }
        changed
    }

    /// One step over every stack on the ground. Answers how many
    /// changed.
    ///
    /// The ground rots by the pack's rules, and not more slowly: a drop
    /// that kept better than a chest would make throwing your dinner in
    /// the grass the right way to store it.
    pub fn age_items(
        items: &mut Items,
        step: u64,
        mut ambient_at: impl FnMut((f32, f32, f32)) -> Ambient,
    ) -> usize {
        items.rewrite_stacks(|item: &Item| {
            if food::is_perishable(item.block) {
                let ambient = ambient_at(primitive_shared::geometry::narrow(item.position));
                let step = Keeping::of(&ambient).clock(step)?;
                return Some(food::aged_on(item.block, step));
            }
            if Self::cures(item.block) {
                let ambient = ambient_at(primitive_shared::geometry::narrow(item.position));
                return Some(Self::cured(item.block, step, &ambient));
            }
            None
        })
    }

    /// The whole pass, from the tick loop: advances the clock by `dt`
    /// and, on the tick a step falls due, ages every pack, chest and
    /// drop. Answers the chests that changed, for the caller to
    /// broadcast -- the players' packs are sent from here, because the
    /// pack's own dirty flag and `send_inventory` already know how.
    ///
    /// **Lock order.** The player's state is taken alone and let go;
    /// then the fires and the chests, in that order, which is the order
    /// the racks take them; then the fires and the items. Nothing here
    /// holds two of a player's state, the chests and the items at once,
    /// so this pass cannot be the second half of a deadlock with any of
    /// the paths that take them singly.
    pub fn pass(&mut self, ctx: &Arc<crate::Context>, dt: f32) -> Vec<ChestPos> {
        if !self.due(dt, ctx.clock.day_length_seconds()) {
            return Vec::new();
        }

        // ---- the packs ----
        //
        // Judged by the ambient already on the player: it is the number
        // their body is being warmed or chilled by this tick, so the
        // meat in the pack and the person carrying it agree about how
        // cold it is.
        for handle in ctx.registry.handles() {
            let changed = {
                let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                let state = &mut *state;
                let aged = match Keeping::of(&state.ambient).clock(self.step) {
                    Some(step) => Self::age_inventory(&mut state.inventory, step),
                    None => false,
                };
                let cured = Self::cure_inventory(&mut state.inventory, self.step, &state.ambient);
                // **The heat over the jugs in a pack**, and never the wet:
                // the pack is soaked on the body's own sample, by the swim
                // and the coat (`wet::weather_inventory`), and a shower a
                // coat keeps off is not a river at the clay.
                let temperature = state.ambient.temperature_c;
                let weathered = crate::logic::seals::weather_jugs(&mut state.inventory, temperature, false);
                let changed = aged || cured || weathered.any();
                if changed {
                    state.inventory_dirty = true;
                }
                (changed, weathered)
            };
            let (changed, weathered) = changed;
            if weathered.ran {
                handle.send(primitive_shared::protocol::ServerMessage::Notice {
                    what: primitive_shared::notice::Notice::WaxSealRan,
                });
            }
            if weathered.dried {
                handle.send(primitive_shared::protocol::ServerMessage::Notice {
                    what: primitive_shared::notice::Notice::JugDriedOut,
                });
            }
            if changed {
                crate::send_inventory(&handle);
            }
        }

        // The weather and the hour are read once and used for every
        // container, so the chests and the drops are looking at the
        // same sky.
        let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
        // The calendar, not the hour: `Ambient::of` reads the season
        // off the day count.
        let time_of_day = ctx.clock.world_days();

        // ---- the chests ----
        let mut changed_chests = {
            let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
            let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
            Self::age_chests(&mut chests, self.step, |at| {
                // Cache only: a chest in a chunk nobody has is left
                // alone rather than generated for.
                ctx.world.cached_block(at.0, at.1, at.2)?;
                Some(Ambient::of(
                    &ctx.world,
                    &fires,
                    (at.0 as f32 + 0.5, at.1 as f32, at.2 as f32 + 0.5),
                    time_of_day,
                    weather,
                ))
            })
        };

        // ---- the saddlebags ----
        //
        // **A horse's bags are a chest that walks, and they keep no better
        // than one.** They were on no clock at all, so meat, milk and bread
        // carried in them kept for ever, a wet bundle stayed wet and a green
        // log stayed green: a horse was the best larder in the game. Aged by
        // the air where the horse stands, as a chest is by its own. The
        // positions are listed under the animals' lock alone, the air is
        // sampled under the fires' alone and the bags written under the
        // animals' again -- never two at once, for the chests' reason.
        let bagged = ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).bags_to_age(Self::holds_changing);
        if !bagged.is_empty() {
            let airs: Vec<(primitive_shared::protocol::EntityId, Ambient)> = {
                let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                bagged
                    .into_iter()
                    .map(|(id, at)| (id, Ambient::of(&ctx.world, &fires, at, time_of_day, weather)))
                    .collect()
            };
            let step = self.step;
            let changed = ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).edit_bags(&airs, |bags, ambient| {
                let aged = match Keeping::of(ambient).clock(step) {
                    Some(own) => Self::age_inventory(bags, own),
                    None => false,
                };
                let cured = Self::cure_inventory(bags, step, ambient);
                let weathered = crate::logic::seals::weather_jugs(bags, ambient.temperature_c, ambient.getting_wet).any();
                aged || cured || weathered
            });
            for id in changed {
                crate::horses::tell_bags(ctx, id);
            }
        }

        // ---- the log piles ----
        //
        // Green wood stacked in a pile seasons on this clock (`wood`), unless
        // the rain is falling on it this step. The piles are listed with the
        // pits' lock alone, the weather is sampled with the fires' alone, and
        // the pits taken again to write -- never two of them at once.
        if self.step.is_multiple_of(u64::from(wood::SEASONS_EVERY_IN_A_PILE)) {
            let piles = ctx.pits.lock().unwrap_or_else(|e| e.into_inner()).green_piles();
            if !piles.is_empty() {
                let dry: Vec<_> = {
                    let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                    piles
                        .into_iter()
                        .filter(|&at| {
                            // Cache only, as the chests: a pile nobody has
                            // loaded waits where it is.
                            ctx.world.cached_block(at.0, at.1, at.2).is_some()
                                && !Ambient::of(
                                    &ctx.world,
                                    &fires,
                                    (at.0 as f32 + 0.5, at.1 as f32 + 1.0, at.2 as f32 + 0.5),
                                    time_of_day,
                                    weather,
                                )
                                .getting_wet
                        })
                        .collect()
                };
                ctx.pits.lock().unwrap_or_else(|e| e.into_inner()).season_piles(self.step, &dry);
            }
        }

        // ---- the ground ----
        //
        // A drop in an unloaded column gets the neutral answer from
        // `Ambient::of` and ages, which is right: drops only exist near
        // players, and one that has just crossed a chunk edge nobody
        // has yet is not thereby in a fridge.
        {
            let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
            let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
            Self::age_items(&mut items, self.step, |at| {
                Ambient::of(&ctx.world, &fires, at, time_of_day, weather)
            });
            // ...and the jugs lying there: what is inside goes off, a seal
            // gives way in the rain or the heat, water goes to the air. A
            // drop has a wear word, and the jug's goods are in it.
            let step = self.step;
            items.rewrite_worn(|item| {
                let stack = Stack::worn(item.block, item.count, item.damage);
                if !(primitive_shared::seal::weathers(&stack) || primitive_shared::seal::perishable_inside(&stack)) {
                    return None;
                }
                let ambient = Ambient::of(&ctx.world, &fires, primitive_shared::geometry::narrow(item.position), time_of_day, weather);
                let aged = Keeping::of(&ambient)
                    .clock(step)
                    .and_then(|own| primitive_shared::seal::aged_inside(&stack, own))
                    .unwrap_or(stack);
                let next = crate::logic::seals::weather_jug(aged, ambient.temperature_c, ambient.getting_wet).unwrap_or(aged);
                (next != stack).then_some((next.block, next.damage))
            });
        }

        // ---- the caches ----
        //
        // **The ground is a cellar**, and a cache is aged as a chest in it
        // is: by the air the ground holds at its cell (`Ambient::of` reads
        // the earth's share underground), food at its pace or the cellar's,
        // and a jug's seal by the warmth. **The wet reaches a bundle and not
        // a pot** (`cache::keeps_dry`): rain soaks down through a hide in the
        // ground as a river soaks a pack, and a pot's lid keeps it out --
        // which is half of what the pot costs a kiln for. Listed with the
        // caches' lock alone, sampled with the fires' alone, written with the
        // caches' again: never two at once.
        let buried: Vec<crate::logic::caches::CachePos> = {
            let caches = ctx.caches.lock().unwrap_or_else(|e| e.into_inner());
            caches
                .positions()
                .into_iter()
                .filter(|&at| {
                    caches.at(at).is_some_and(|cache| {
                        Self::holds_changing(&cache.contents)
                            || (weather.is_wet() && !primitive_shared::cache::keeps_dry(cache.holder))
                    })
                })
                .collect()
        };
        if !buried.is_empty() {
            let airs: Vec<(crate::logic::caches::CachePos, Ambient)> = {
                let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                buried
                    .into_iter()
                    .filter(|at| ctx.world.cached_block(at.0, at.1, at.2).is_some())
                    .map(|at| {
                        (at, Ambient::of(&ctx.world, &fires, (at.0 as f32 + 0.5, at.1 as f32, at.2 as f32 + 0.5), time_of_day, weather))
                    })
                    .collect()
            };
            let step = self.step;
            let raining = weather.is_wet();
            let mut caches = ctx.caches.lock().unwrap_or_else(|e| e.into_inner());
            for (at, ambient) in airs {
                caches.edit(at, |cache| {
                    let aged = match Keeping::of(&ambient).clock(step) {
                        Some(own) => Self::age_inventory(&mut cache.contents, own),
                        None => false,
                    };
                    let cured = Self::cure_inventory(&mut cache.contents, step, &ambient);
                    let soaked = raining
                        && !primitive_shared::cache::keeps_dry(cache.holder)
                        && primitive_shared::wet::weather_inventory(&mut cache.contents, primitive_shared::wet::PackWeather::Soak);
                    let weathered = crate::logic::seals::weather_jugs(&mut cache.contents, ambient.temperature_c, false).any();
                    aged || cured || soaked || weathered
                });
            }
        }

        // ---- the kills ----
        //
        // On this clock rather than one of its own, because a carcass
        // *is* meat and the promise "a day is a day" should mean the
        // same thing on the ground as in a pack. See `logic::carrion`
        // for where the age is kept and why it is not in the block.
        //
        // The locks are taken and let go one at a time, as everywhere
        // else in this pass: fires with the world to read the cold,
        // then carrion alone to age, then items alone to leave the
        // bones. What comes back is written into the world outside all
        // three -- `set_block` and `broadcast_block` take their own.
        let step = self.step;
        let spoiled = {
            let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
            let mut carrion = ctx.carrion.lock().unwrap_or_else(|e| e.into_inner());
            carrion.step(|at| {
                let block = ctx.world.cached_block(at.0, at.1, at.2)?;
                let ambient = Ambient::of(
                    &ctx.world,
                    &fires,
                    (at.0 as f32 + 0.5, at.1 as f32, at.2 as f32 + 0.5),
                    time_of_day,
                    weather,
                );
                // Rests this step if frozen, and on every other step if
                // cellar-cool: a carcass in a cave is meat in a cave.
                Some((block, Keeping::of(&ambient).clock(step).is_none()))
            })
        };
        for gone in spoiled {
            let at = gone.at;
            // **The skeleton takes the carcass's place**, rather than
            // the cell going to air: what is left of an animal nobody
            // came back for is the part that does not rot, and it stays
            // where the animal fell. Air only if the species is unknown,
            // which is the id-off-a-socket case rather than a real one.
            let becomes = gone.bones.unwrap_or(BLOCK_AIR);
            if !ctx.world.set_block(at.0, at.1, at.2, becomes) {
                continue;
            }
            crate::notify_mechanics(ctx, at.0, at.1, at.2);
            crate::broadcast_block(ctx, at, becomes);
            // **What a body was carrying is filtered after the block has
            // actually changed, and that order is chosen rather than
            // fallen into.** Both orders have a window; they are not
            // worth the same. This way, a write the world refuses leaves
            // an untouched body -- and the gap where the cell is already
            // bones holding leather nobody has taken out yet is a gift
            // to whoever is standing there, measured in microseconds.
            // The other way round, the same refusal would leave a body
            // that looks fresh with the soft half already gone out of
            // it, which is a loss nothing in the game could explain.
            if gone.player_body {
                let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
                if chests.edit(at, crate::logic::carrion::what_the_ground_takes) {
                    // Anyone standing at it is looking at a screen that
                    // is now a lie. The same broadcast a chest that only
                    // *aged* gets, and for the same reason.
                    changed_chests.push(at);
                }
            }
            let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
            for (block, count) in gone.leaves {
                items.spawn(
                    block,
                    count,
                    (f64::from(at.0) + 0.5, f64::from(at.1) + 0.5, f64::from(at.2) + 0.5),
                    (0.0, 0.0, 0.0),
                    None,
                    std::time::Instant::now(),
                );
            }
        }

        // ---- the traps ----
        //
        // On this clock for the carcass's reason: "a day" should be one
        // thing, whether it is the meat going off in a pack or the fish
        // going into a basket in the river. See `logic::fishing`.
        crate::fill_traps(ctx, time_of_day, weather);

        changed_chests
    }
}

#[cfg(test)]
#[path = "rot_tests.rs"]
mod tests;
