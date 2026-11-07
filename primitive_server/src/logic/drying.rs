//! Hides on racks, and the weather they cure in.
//!
//! ## Why this is a mechanic and not a recipe
//!
//! Every other transformation in this game is instantaneous: the craft
//! menu is a promise that if you are holding these things and standing
//! in the right place, you get that thing. That is the right shape for
//! tying fibre round a stick and for pouring an ingot, and it is the
//! wrong shape for curing a skin -- which is days of *doing nothing in
//! particular*, in weather that is neither wet nor freezing, somewhere
//! you can come back to.
//!
//! Making it a recipe would flatten the one process in the world whose
//! whole content is waiting somewhere suitable. So instead:
//!
//! - skins go on a rack (see [`primitive_shared::rack`], which is where
//!   the two slots live);
//! - the rack watches the sky;
//! - leather is what is in the tray when you come back.
//!
//! ## What "suitable" means
//!
//! Two conditions, and each of them is a real one rather than a number
//! chosen to make the wait longer:
//!
//! - **Rain stops it.** A skin left out in the wet does not dry, it
//!   rots -- and here the progress simply pauses, because a mechanic
//!   that silently destroyed several hours of a player's time for going
//!   inside during a storm would be a mechanic nobody uses twice.
//! - **Cold slows it.** Below freezing nothing moves at all; the
//!   warmer it is the faster it goes, up to a cap. That is what makes a
//!   tannery a thing you site rather than a block you place: the sunny
//!   bank by the river genuinely cures faster than the tundra.
//!
//! Both are read off the same climate sample the player's own
//! temperature comes from ([`crate::climate`]), so there is one answer
//! to "what is the weather like here" and the rack and the player agree
//! about it. Both also *reach the player now*: they ride along with the
//! rack's screen as a [`primitive_shared::protocol::RackState`], which
//! is the difference between a process that has rules and a process
//! whose rules anybody can find out about.
//!
//! ## Why the skins are not stored here
//!
//! They are in the container store with the chests
//! ([`crate::containers`]), and only the *progress* is here -- the same
//! split [`crate::smelting`] makes, for the same reason. A rack is a
//! container now, so opening it, moving a stack in or out, spilling when
//! the block breaks and being saved are all the chest's code, unchanged
//! and already tested. What is left over is one float per rack, which is
//! what this module is.
//!
//! Unlike the hearth's, that float **is** saved: a batch in a kiln is
//! fourteen seconds and starting it again is nothing, and twelve minutes
//! of drying thrown away by a server restart is an evening.
//!
//! ## The smoke
//!
//! A larder rack in the smoke of a smouldering fire -- under a roof, or in a
//! shed the smoke fills -- does not dry what hangs on it: it smokes it, and
//! a clean fire straight under the frame cooks it. The rules and the
//! reasons are `primitive_shared::smoking`; what is here is the reading of
//! the fires round a rack ([`Drying::smoke_at`]) and the shares of a
//! piece's time each way (`Frame::earned`), which decide what comes off.
//!
//! ## Cost
//!
//! **Nothing per tick per rack.** Racks are stepped on an interval
//! ([`STEP_INTERVAL_SECS`]) rather than every tick, and a step is one
//! climate sample and one addition per *loaded* rack -- a rack in a
//! chunk nobody has is not stepped at all, and picks up where it left
//! off when somebody comes back. That last part is deliberate and it is
//! also honest: drying is something that happens at a camp, and a camp
//! is somewhere a player is.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use primitive_shared::rack::{self, CURE_SECONDS};
use primitive_shared::smoking::{self, Earned, Smoke};
use primitive_shared::types::BlockId;
use primitive_shared::weather::Weather;

use crate::logic::climate::Ambient;
use crate::logic::containers::Chests;
use crate::logic::fire::Fires;
use crate::logic::world::World;

/// Where a rack is, in global block coordinates.
pub type RackPos = (i32, i32, i32);

/// How far from a rack a fire smokes it, from the middle of each cell:
/// three blocks and a half, which is the fire in the frame's legs, the fire
/// dug in a pit beside it, and the hearth across a small shed -- and not
/// the camp's cooking fire ten paces off.
pub const SMOKE_REACH: f32 = 3.5;

/// Which way a piece on the frame is going this step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// In the sun and the wind, as a rack always did.
    Drying,
    /// In cold smoke (`smoking::COLD_SMOKE_SECONDS`).
    Smoking,
    /// Over a clean fire under the frame (`smoking::HOT_SMOKE_SECONDS`).
    Cooking,
}

/// One step's pace on a rack: how fast, in the frame's own units (a multiple
/// of ideal drying, as `Drying::rate` has always answered), and which way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pace {
    pub rate: f32,
    pub way: Way,
}

pub use primitive_shared::rack::{cures_into, is_rack};

/// How often the racks are stepped.
///
/// Two seconds. Coarse on purpose: the process takes twelve minutes, so
/// this is three hundred and sixty steps over its life, and a finer
/// interval would be spending ticks to make a number that nobody can see
/// move smoother.
pub const STEP_INTERVAL_SECS: f32 = 2.0;

/// Below this, in the degrees `body` measures in, nothing cures at all.
pub const NO_CURE_BELOW_C: f32 = 0.0;
/// ...and at or above this it goes at full speed.
pub const FULL_CURE_AT_C: f32 = 24.0;

/// How much of a rack's progress a fire beside it is worth.
///
/// A smoking rack is the oldest way of curing a skin there is, and it is
/// the reason a tannery and a hearth are the same camp. Applied as a
/// floor on the temperature term rather than as a multiplier, so a fire
/// makes a tundra workable rather than making a summer meadow twice as
/// fast.
pub const FIRE_FLOOR: f32 = 0.75;

/// Above this humidity the air itself slows a rack that has no fire under
/// it ([`damp_share`]).
///
/// **Six tenths, so the meadow is not touched**: the starting country sits
/// at about half, and every rack time the game was tuned on was tuned there.
/// What is slowed is the wet end of the map -- the swamp, the rainforest, the
/// sea coast -- where anybody who has tried to dry fish in the open knows the
/// flesh sours before it cures.
pub const DAMP_FROM: f32 = 0.6;

/// How much of a rack's pace the dampest air takes away: at humidity one,
/// an unsmoked rack goes at two fifths.
///
/// **This is why smoking exists.** Sun-drying is the dry country's answer;
/// in wet country the peoples who lived off fish -- the salmon coast of
/// the Pacific Northwest, the Baltic -- hung it over a fire, because smoke
/// is heat that dries whatever the air is doing. Here that is the fire
/// already under a rack ([`FIRE_FLOOR`]), which lifts the damp as well: a
/// swamp camp can cure its catch, but only at a hearth, and a hearth wants
/// wood.
pub const DAMP_SLOWS: f32 = 0.6;

/// What share of its pace a rack keeps in air this damp, before the fire.
pub fn damp_share(humidity: f32) -> f32 {
    if !humidity.is_finite() {
        return 1.0;
    }
    let damp = ((humidity - DAMP_FROM) / (1.0 - DAMP_FROM)).clamp(0.0, 1.0);
    1.0 - DAMP_SLOWS * damp
}

/// Its own file beside the chests', on exactly the terms `containers`
/// gives: a world saved before racks existed has no such file, which
/// reads as "no racks", and nothing has to be migrated.
///
/// **v2 is the container.** v1 kept the skin here as well as the
/// progress, because a rack was not a container yet; a v1 file is read
/// and the skins in it handed back to the caller to be put where they
/// live now -- see [`Drying::load`]. Refusing it would be refusing to
/// start; ignoring it would be quietly eating whatever was on the racks.
///
/// **v3 says what the progress belongs to.** v2 kept the fraction alone,
/// and a fraction with no owner was handed to whatever hung on the frame
/// next (see [`Frame`]); a v2 file is read with the owner unknown, which
/// is adopted by whatever is on the frame at the first step -- exactly
/// what v2 believed, and no worse.
///
/// **v4 says how the time was spent** (`Frame::earned`): in the smoke,
/// over the coals, in a resinous smoke. A haunch four days into a smoke
/// that a restart handed back as four days of drying would come off as
/// dried meat. A v3 file is read as all of it drying, which is what v3
/// knew how to do.
const SAVE_FORMAT_VERSION: u32 = 4;

#[derive(Serialize, Deserialize)]
struct SaveFile {
    version: u32,
    /// How far along each rack is, 0..1, the kind of thing it is that far
    /// through (`None`: not known, see [`Frame::on`]), and how much of that
    /// was smoke. A rack with nothing on it has no entry.
    racks: Vec<(RackPos, f32, Option<BlockId>, Earned)>,
}

/// The file before the progress said how it was earned.
#[derive(Deserialize)]
struct SaveFileV3 {
    /// Read past, as `SaveFileV1`'s is.
    #[allow(dead_code)]
    version: u32,
    racks: Vec<(RackPos, f32, Option<BlockId>)>,
}

/// The file before the progress had an owner.
#[derive(Deserialize)]
struct SaveFileV2 {
    /// Read past, as `SaveFileV1`'s is.
    #[allow(dead_code)]
    version: u32,
    racks: Vec<(RackPos, f32)>,
}

// ---- what a rack file written before racks were containers looks like ----

/// One rack, in the format that kept the skin as well as the progress.
#[derive(Deserialize)]
struct RackV1 {
    raw: BlockId,
    progress: f32,
}

#[derive(Deserialize)]
struct SaveFileV1 {
    /// Read past rather than used: the version has already been decoded
    /// on its own to decide which shape this is, and bincode has to be
    /// told about every field in the order they were written.
    #[allow(dead_code)]
    version: u32,
    racks: Vec<(RackPos, RackV1)>,
}

/// How far along each rack is, as it goes to and comes off the disk.
type SavedProgress = Vec<(RackPos, f32, Option<BlockId>, Earned)>;
/// The skins a rack file written before racks were containers had on
/// its frames, and where they were. See [`Drying::load`].
pub type SavedSkins = Vec<(RackPos, BlockId)>;

/// What one step of the racks changed.
///
/// Two lists rather than one, because two different things want to hear
/// about a rack and they want to hear about different racks. A screen
/// standing open at one has to be told **every** time the bar moves or
/// the reason it is not moving changes -- otherwise it shows one
/// photograph for twelve minutes. A plugin hook is about the *event*,
/// and the event is a skin becoming leather.
#[derive(Debug, Default, PartialEq)]
pub struct Stepped {
    /// Every rack that was looked at and had something curing on it:
    /// what a watching screen needs, whether it moved or the rain
    /// stopped it.
    pub advanced: Vec<RackPos>,
    /// ...and the ones that finished a skin. A subset of `advanced`.
    pub finished: Vec<RackPos>,
}

/// One frame part way through something.
///
/// **The progress is a fraction, so it has to know what it is a fraction
/// of.** It used to be the fraction alone, forgotten only when a step found
/// the frame empty -- and two clicks inside one step's two seconds (the
/// grass off, a salted haunch on) never left it empty, so the grass's nine
/// tenths of three minutes became nine tenths of the haunch's twelve: a
/// larder worked by hanging grass first. Now a step that finds a different
/// kind on the frame from the one the fraction was earned by starts it at
/// nothing, as an empty frame always did.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Frame {
    progress: f32,
    /// The kind (`types::block_kind`) the progress was earned by. By kind,
    /// so a haunch that ages on the frame (its variant bits) keeps its
    /// curing. `None` when nobody knows -- a v2 file, or `set_progress` --
    /// and then the first step adopts whatever is hanging there.
    on: Option<BlockId>,
    /// How much of `progress` was made in the smoke, over the coals and in
    /// a resinous smoke -- in the same units, so a share is this over the
    /// progress. What decides what comes off (`smoking::finished`).
    earned: Earned,
}

/// How far along every rack that is part way through a skin is.
#[derive(Default)]
pub struct Drying {
    progress: HashMap<RackPos, Frame>,
    dirty: bool,
    /// Seconds since the last step. See [`STEP_INTERVAL_SECS`].
    since_step: f32,
    /// How many hides have finished here since the server started.
    /// Not saved and not printed anywhere yet: it is what a test asks
    /// to tell "a skin was banked" from "the numbers moved".
    cured: u64,
}

impl Drying {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.progress.len()
    }

    pub fn is_empty(&self) -> bool {
        self.progress.is_empty()
    }

    pub fn cured_total(&self) -> u64 {
        self.cured
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// How far through the skin on the rack at `at`, 0..1.
    ///
    /// A rack nothing has been laid on has no entry and reads as zero,
    /// which is what an empty frame is: not started.
    pub fn progress_at(&self, at: RackPos) -> f32 {
        self.progress.get(&at).map_or(0.0, |frame| frame.progress)
    }

    /// Sets how far along a rack is.
    ///
    /// Two callers and both of them are outside the game: the test world,
    /// which arrives with skins part way through so that the *end* of the
    /// process is a minute away rather than twelve, and the test hook
    /// that finishes one on demand. Nothing a player does comes through
    /// here -- laying a skin on a frame starts it at nothing, which is
    /// what laying a skin on a frame does.
    pub fn set_progress(&mut self, at: RackPos, progress: f32) {
        let progress = if progress.is_finite() {
            progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.progress.insert(at, Frame { progress, on: None, earned: Earned::default() });
        self.dirty = true;
    }

    /// How the time of the piece on the rack at `at` has been spent so far.
    pub fn earned_at(&self, at: RackPos) -> Earned {
        self.progress.get(&at).map_or(Earned::default(), |frame| frame.earned)
    }

    /// Forgets a rack, because the block holding it is gone.
    ///
    /// What was *on* it is the container store's business -- breaking
    /// the block spills it, the way breaking a chest does. This is the
    /// float.
    pub fn forget(&mut self, at: RackPos) {
        if self.progress.remove(&at).is_some() {
            self.dirty = true;
        }
    }

    /// How fast a rack in these conditions cures, as a multiple of
    /// ideal.
    ///
    /// Pure, and takes the ambient rather than a world, because every
    /// interesting case is a *kind of weather* rather than anything the
    /// server does next -- which is what lets the rules be checked
    /// without a world, a fire map or a chunk.
    pub fn rate(ambient: &Ambient, weather: Weather) -> f32 {
        // Rain stops it dead. Checked first and separately from the
        // temperature, because a warm shower is still a shower.
        if ambient.getting_wet || (weather.is_wet() && !ambient.sheltered) {
            return 0.0;
        }
        let warmth = ((ambient.temperature_c - NO_CURE_BELOW_C)
            / (FULL_CURE_AT_C - NO_CURE_BELOW_C))
            .clamp(0.0, 1.0);
        if ambient.near_fire {
            // Smoke dries whatever the air is doing, which is the whole of
            // what a fire under a rack is for in wet country: the damp is
            // not counted. See `DAMP_SLOWS`.
            warmth.max(FIRE_FLOOR)
        } else {
            warmth * damp_share(ambient.humidity)
        }
    }

    /// One interval's worth of drying, for every rack in a loaded chunk.
    ///
    /// Returns what changed, in two lists -- see [`Stepped`]. This is
    /// the only place that knows a rack moved at all, which is why the
    /// screens are fed from here rather than from the container store's
    /// own idea of "something changed": nothing in the store changes for
    /// twelve minutes.
    ///
    /// A rack that is not in a loaded chunk is skipped entirely and keeps
    /// its progress -- see the note at the top of the module.
    ///
    /// The world is read through `cached_block` and only through it, for
    /// the reason every periodic pass on this server does: a background
    /// step that could trigger terrain generation would be a way to make
    /// the server generate chunks by leaving something somewhere.
    // The tick's own copies of what the locks hold, as `smelting::cook`
    // argues; the room's smoke is a closure because it is the wildfire's,
    // behind a lock this file never takes.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        world: &Arc<World>,
        fires: &Fires,
        chests: &mut Chests,
        weather: Weather,
        time_of_day: f32,
        dt: f32,
        room_smoke: &dyn Fn(RackPos) -> f32,
    ) -> Stepped {
        self.since_step += dt.clamp(0.0, 1.0);
        if self.since_step < STEP_INTERVAL_SECS {
            return Stepped::default();
        }
        let elapsed = self.since_step;
        self.since_step = 0.0;

        let mut stepped = Stepped::default();
        // The container store's own list, filtered to the racks in it.
        // Asking the chests rather than keeping a set of rack positions
        // here is what makes this impossible to get out of step: a skin
        // that reached a frame by *any* route -- a click, a shift-click,
        // a plugin, a world that was loaded off a disk -- is in that
        // store, and there is no second place to remember to update.
        for at in chests.positions() {
            match world.cached_block(at.0, at.1, at.2) {
                None => continue, // nobody has this chunk; leave it be
                Some(block) if is_rack(block) => {}
                Some(_) => {
                    // A chest, or a rack that has been replaced by
                    // something that is not one. Either way there is
                    // nothing here to advance.
                    self.forget(at);
                    continue;
                }
            }
            let contents = chests.contents(at);
            let hanging = contents.block_in(rack::HIDE_SLOT);
            if hanging.and_then(cures_into).is_none() {
                // Nothing on the frame. The progress goes back to
                // nothing rather than waiting: a frame that kept half a
                // skin's worth of drying and applied it to whatever was
                // laid on it next would be handing out leather for a
                // wait that never happened.
                self.forget(at);
                continue;
            }
            // Something else on the frame than the progress was earned by:
            // it starts at nothing. See `Frame` for the larder this closes.
            // Before the full-tray check, so a swap made while the tray is
            // full is not carried over either.
            let kind = hanging.map(primitive_shared::types::block_kind);
            let frame = self.progress.entry(at).or_insert(Frame { progress: 0.0, on: kind, earned: Earned::default() });
            if frame.on != kind {
                // An owner nobody knew is adopted rather than reset: that
                // is a frame read off a v2 file, and what hangs on it is
                // what hung on it when it was saved.
                if frame.on.is_some() {
                    frame.progress = 0.0;
                    frame.earned = Earned::default();
                }
                frame.on = kind;
                self.dirty = true;
            }
            if !Self::tray_takes_something(&contents) {
                // A skin on the frame and no room in the tray. **The
                // progress is kept**, which is the whole difference
                // between a rack that waits for you and a rack that
                // punishes you for not being there: coming back to a
                // full tray must cost the trip, not the twelve minutes.
                // Reported anyway, so the screen can say what is wrong.
                stepped.advanced.push(at);
                continue;
            }
            let ambient = Ambient::of(
                world,
                fires,
                (at.0 as f32 + 0.5, at.1 as f32, at.2 as f32 + 0.5),
                time_of_day,
                weather,
            );
            let raw = hanging.unwrap_or(primitive_shared::types::BLOCK_AIR);
            let smoke = Self::smoke_at(world, fires, at, ambient.sheltered, room_smoke(at));
            let pace = Self::pace(&ambient, weather, smoke, raw);
            // Reported whether it moved or not: "the rain has stopped
            // it" is news to a player standing at the screen, and a rack
            // that only spoke up when it was working would go quiet at
            // exactly the moment there was something to say.
            stepped.advanced.push(at);
            let (done, earned) = {
                let frame = self.progress.entry(at).or_insert(Frame { progress: 0.0, on: kind, earned: Earned::default() });
                if pace.rate > 0.0 {
                    // Per thing on the frame: a bundle of grass is a
                    // minute and a skin is twelve (`rack::cure_seconds`).
                    // The rate is in those units whichever way the piece is
                    // going (`Pace`).
                    let seconds = contents
                        .block_in(rack::HIDE_SLOT)
                        .map_or(CURE_SECONDS, rack::cure_seconds);
                    let before = frame.progress;
                    frame.progress = (frame.progress + pace.rate * elapsed / seconds).min(1.0);
                    let gained = frame.progress - before;
                    match pace.way {
                        Way::Drying => {}
                        Way::Smoking => frame.earned.smoked += gained,
                        Way::Cooking => frame.earned.hot += gained,
                    }
                    if smoke.bitter && pace.way != Way::Drying {
                        frame.earned.bitter += gained;
                    }
                    self.dirty = true;
                }
                // Checked whatever the weather is: a skin that finished
                // in the sun and then had rain fall on it is finished.
                (frame.progress >= 1.0, frame.earned)
            };
            if !done {
                continue;
            }
            // What it comes off as is decided by how its time was spent,
            // not by this step's weather (`smoking::finished`). Done inside
            // the edit, because the frame was read off a copy and a player
            // at the screen may have emptied it between then and now; a
            // tray with no room for *this* product keeps the frame waiting
            // at the end, as a full tray always did.
            let Some(product) = smoking::finished(raw, earned) else {
                continue;
            };
            if chests.edit(at, |contents| rack::complete_as(contents, product)) {
                self.cured += 1;
                self.progress.insert(at, Frame { progress: 0.0, on: kind, earned: Earned::default() });
                self.dirty = true;
                stepped.finished.push(at);
            }
        }
        // Anything whose contents are gone entirely -- taken off by
        // hand, or spilled by the block breaking -- is no longer drying
        // anywhere. Done against the store rather than against the loop
        // above, because the loop only sees loaded chunks and this is
        // true whether anybody is standing there or not.
        let before = self.progress.len();
        self.progress.retain(|at, _| chests.holds_anything(*at));
        if self.progress.len() != before {
            self.dirty = true;
        }
        stepped
    }

    /// Does the tray have room for anything the piece on the frame could
    /// come off as -- dried, smoked or cooked?
    ///
    /// **Any of them, not the dried one alone.** The question used to be
    /// `rack::curing`, which asks about dried meat: a tray holding the last
    /// frame's smoked haunches had no room for dried meat, and the next
    /// haunch in the smoke would have stood still for want of room it did
    /// not need. What it does come off as is settled at the end, and if the
    /// tray cannot take *that*, the frame waits there (`step`).
    fn tray_takes_something(contents: &primitive_shared::inventory::Inventory) -> bool {
        let Some(raw) = contents.block_in(rack::HIDE_SLOT) else {
            return false;
        };
        [rack::cures_into(raw), smoking::smoked_from(raw), smoking::hot_smoked_from(raw)]
            .into_iter()
            .flatten()
            .any(|product| {
                rack::has_room_for(contents, product) || rack::has_room_for(contents, smoking::bittered(product))
            })
    }

    /// The smoke round the rack at `at`: the fires within [`SMOKE_REACH`]
    /// that are level with it or under it, whether it has a roof, and how
    /// thick the smoke of the room it hangs in is (`Wildfire::smoke_at`).
    ///
    /// **Under it or level, never over it**: smoke rises, and a fire on the
    /// floor above a rack smokes the floor above.
    pub fn smoke_at(world: &Arc<World>, fires: &Fires, at: RackPos, roofed: bool, room: f32) -> Smoke {
        // Only a larder smokes: a hide in the smoke is a hide drying by a
        // fire, until the frame learns smoke tanning (`smoking`, "left for
        // later").
        let larder = world.cached_block(at.0, at.1, at.2).and_then(rack::Trade::of) == Some(rack::Trade::Larder);
        if !larder {
            return Smoke::default();
        }
        let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
        let near: Vec<smoking::Fire> = fires
            .within(centre, SMOKE_REACH)
            .filter(|fire| fire.1 <= at.1)
            .filter_map(|fire| {
                let (smouldering, resinous) = fires.smoke_of(fire)?;
                // Straight under the frame: its own column or the one beside
                // it (a rack of two by two is two cells wide), a cell or two
                // down -- the fire in the frame's legs, or dug in under it.
                let under = (1..=smoking::HOT_BELOW).contains(&(at.1 - fire.1))
                    && (fire.0 - at.0).abs() <= 1
                    && (fire.2 - at.2).abs() <= 1;
                Some(smoking::Fire { smouldering, resinous, under })
            })
            .collect();
        if near.is_empty() {
            return Smoke::default();
        }
        Smoke::round(&near, roofed, room)
    }

    /// Which way the piece on a rack is going this step, and how fast.
    ///
    /// **Rain stops all three**: a rack the rain reaches has a wet haunch
    /// and a drowned fire under it, smoke or none. Cold smoke is not slowed
    /// by the frost or the damp -- it is how the north and the wet coasts
    /// kept their fish -- and cooking by nothing but the rain.
    pub fn pace(ambient: &Ambient, weather: Weather, smoke: Smoke, raw: BlockId) -> Pace {
        let rained_on = ambient.getting_wet || (weather.is_wet() && !ambient.sheltered);
        if rained_on {
            return Pace { rate: 0.0, way: Way::Drying };
        }
        // In the frame's own seconds (`rack::cure_seconds`), so the screen
        // turns it into minutes as it always did.
        let in_frame_units = |seconds: f32| rack::cure_seconds(raw) / seconds;
        if smoke.hot && smoking::hot_smoked_from(raw).is_some() {
            return Pace { rate: in_frame_units(smoking::HOT_SMOKE_SECONDS), way: Way::Cooking };
        }
        if smoke.cold > 0.0 && smoking::smoked_from(raw).is_some() {
            return Pace { rate: smoke.cold_pace() * in_frame_units(smoking::COLD_SMOKE_SECONDS), way: Way::Smoking };
        }
        Pace { rate: Self::rate(ambient, weather), way: Way::Drying }
    }

    fn save_path(dir: &Path) -> PathBuf {
        dir.join("racks.bin")
    }

    /// Writes them out. Atomic, like the chests: a temp file and a
    /// rename, so a crash mid-write cannot leave a truncated one.
    pub fn save(&mut self, dir: &Path) -> std::io::Result<usize> {
        std::fs::create_dir_all(dir)?;
        let mut racks: SavedProgress = self
            .progress
            .iter()
            .map(|(&at, frame)| (at, frame.progress, frame.on, frame.earned))
            .collect();
        // Stable bytes for the same world, so a save with nothing
        // changed produces an identical file.
        racks.sort_by_key(|&(at, _, _, _)| at);
        let count = racks.len();
        let bytes = bincode::serialize(&SaveFile {
            version: SAVE_FORMAT_VERSION,
            racks,
        })
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let final_path = Self::save_path(dir);
        crate::stores::put(&final_path, &bytes)?;
        self.dirty = false;
        Ok(count)
    }

    /// Reads them back. A missing file is a world from before racks
    /// existed, which reads as "nothing is drying".
    ///
    /// Answers with the skins that have to be **put back into the
    /// container store**: a v1 file kept them here, and a v1 world
    /// opened by this build would otherwise start with every rack
    /// mysteriously bare. Empty for a v2 file, which is every file this
    /// build writes.
    pub fn load(&mut self, dir: &Path) -> std::io::Result<SavedSkins> {
        let bytes = match std::fs::read(Self::save_path(dir)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        // The version is the first field of both shapes, so it can be
        // read before deciding which shape this is.
        let version: u32 = bincode::deserialize(&bytes)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let (racks, skins): (SavedProgress, SavedSkins) = match version {
            SAVE_FORMAT_VERSION => {
                let save: SaveFile = bincode::deserialize(&bytes)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
                (save.racks, Vec::new())
            }
            3 => {
                let old: SaveFileV3 = bincode::deserialize(&bytes)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
                let racks = old.racks.into_iter().map(|(at, progress, on)| (at, progress, on, Earned::default()));
                (racks.collect(), Vec::new())
            }
            2 => {
                let old: SaveFileV2 = bincode::deserialize(&bytes)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
                let racks = old.racks.into_iter().map(|(at, progress)| (at, progress, None, Earned::default()));
                (racks.collect(), Vec::new())
            }
            1 => {
                let old: SaveFileV1 = bincode::deserialize(&bytes)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
                let mut racks = Vec::new();
                let mut skins = Vec::new();
                for (at, rack) in old.racks {
                    if cures_into(rack.raw).is_none() {
                        continue; // a stone on a rack; it was never drying
                    }
                    racks.push((at, rack.progress, Some(primitive_shared::types::block_kind(rack.raw)), Earned::default()));
                    skins.push((at, rack.raw));
                }
                (racks, skins)
            }
            other => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!(
                        "racks.bin is version {other}, this build reads {SAVE_FORMAT_VERSION}"
                    ),
                ))
            }
        };
        self.progress.clear();
        for (at, progress, on, earned) in racks {
            // Repaired rather than trusted: this comes off a file an
            // operator can edit, and a rack at a progress of NaN is a
            // rack that never finishes. The conservative reading costs a
            // player the wait; the generous one hands them free leather
            // for a corrupt file.
            let progress = if progress.is_finite() {
                progress.clamp(0.0, 1.0)
            } else {
                0.0
            };
            // The shares are repaired as the progress is, and never let past
            // it: a share over the whole is a file somebody wrote by hand.
            let share = |x: f32| if x.is_finite() { x.clamp(0.0, progress) } else { 0.0 };
            let earned = Earned { smoked: share(earned.smoked), hot: share(earned.hot), bitter: share(earned.bitter) };
            self.progress.insert(at, Frame { progress, on, earned });
        }
        // **A migrated file has to be written back.** Nothing else marks
        // this dirty at load, and a rack in an unloaded chunk is never
        // stepped -- so without this the v1 file stays on the disk and
        // the *next* start migrates it again, laying a second skin on
        // every frame over whatever the player had put there. Found by
        // opening a real v1 world and looking at what got saved.
        self.dirty = !skins.is_empty();
        Ok(skins)
    }
}

#[cfg(test)]
#[path = "drying_tests.rs"]
mod tests;
