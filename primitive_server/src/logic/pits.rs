//! Fires in the ground, on the server: what is in each pit kiln and log
//! pile, how long each has left to burn, and what puts them out.
//!
//! The rules both sides agree on -- the stages, what a pit is, what counts
//! as cover, how long a burn is and why -- are in `primitive_shared::pit`,
//! with TerraFirmaCraft's versions of all three structures. This is the
//! part only the authority has: the clock, the contents and the gestures.
//!
//! ## Why the gestures are decided here and not in `use_block`
//!
//! A pit kiln is built in seventeen right clicks, and each of them has a
//! refusal that has to say *why* -- seven logs, a side open, fired pots
//! still in it, rain. Written inline in the server's use gesture that is
//! a page of branches nobody can test without a socket. So a gesture here
//! is a function of the world, the cell and what is in the hand, and it
//! answers an [`Outcome`]: what left the hand, what goes back to the pack,
//! what the cells became and what the player is told. The server does the
//! pack and the broadcast; everything that could be wrong is here, under
//! unit tests.
//!
//! ## Why the state is its own map and its own file
//!
//! The fires' reasons exactly (`logic::fire`): the counts live in the block
//! id, which the world already saves and sends, and what does not fit in an
//! id -- which pots, which logs, how many seconds -- lives in a map keyed by
//! position, written to `pits.bin` beside the world. A world saved before
//! pits existed has no such file, which reads as "nothing is in any pit",
//! which is right.
//!
//! **Dirty for as long as anything burns.** The fires let their fuel burn
//! down without marking the map, because a fire that comes back after a
//! crash with a few more minutes of wood is a fire nobody notices. A kiln
//! that came back with its whole burn is a kiln whose player was robbed of
//! the minutes they already waited, so while anything is burning the autosave
//! writes the file -- a few dozen bytes a kiln.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use primitive_shared::pit::{
    self, burnt_pile, fires_into, log_pile, log_pile_lit, pile_logs, Stage, CHARCOAL_SECONDS,
    FIBRE_NEEDED, LOGS_NEEDED, OPEN_PILE_SECONDS, PILE_LOGS_MAX, PIT_KILN_SECONDS, POTTERY_MAX,
    RAIN_PUTS_OUT_SECONDS,
};
use primitive_shared::notice::{Notice, Said};
use primitive_shared::protocol::BlockChange;
use primitive_shared::types::{block_kind, BlockId, BLOCK_AIR, BLOCK_ASH, BLOCK_FIBER, BLOCK_LOG, BLOCK_LOG_PILE, BLOCK_LOG_PILE_LIT};
use primitive_shared::weather::Weather;

use crate::logic::falling::BlockWorld;
use crate::logic::fire::STRIKER;

/// An unlit pile of `logs`, drawn in the wood most of its logs are.
///
/// **The block has to say it, because the client never sees the list.** What
/// went into a pile is the server's (`Pile::logs`), and the picture of a pile
/// is the client's; one wood in the id is how a stack of birch comes to look
/// like birch. The most of, and the latest on a tie, so a pile of oak with
/// one birch log on it still reads as oak.
fn pile_in_wood(logs: u8, kinds: &[BlockId]) -> BlockId {
    let woods = &primitive_shared::wood::WOODS;
    let mut count = [0u8; 8];
    let mut best = 0usize;
    for &kind in kinds {
        if let Some(wood) = woods.iter().position(|w| w.log == block_kind(kind)) {
            count[wood] += 1;
            if count[wood] >= count[best] {
                best = wood;
            }
        }
    }
    primitive_shared::types::in_wood(log_pile(logs), best)
}

/// Its own version, independent of the world's.
const SAVE_FORMAT_VERSION: u32 = 1;

/// Where a pit is, in global block coordinates.
pub type PitPos = (i32, i32, i32);

/// How many piles one strike can light through their shared faces.
///
/// A bound on the walk, not a rule a player meets: a charcoal pit of
/// sixty-four piles is a clearing's worth of wood. Past it the rest still
/// catch -- a burning pile lights the piles it touches every tick -- a
/// tick at a time.
const SPREAD_MAX: usize = 64;

/// What is in one kiln.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Kiln {
    /// The pieces on the floor, raw or fired, in the order they went in.
    pottery: Vec<BlockId>,
    /// The logs over the fibre, by kind, so a kiln broken open before it is
    /// lit gives back the birch that went into it and not oak.
    logs: Vec<BlockId>,
    /// Seconds left, and how long the rain has been on it. `None` while it
    /// is being built, or once it has burnt.
    burn: Option<Burn>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Burn {
    left: f64,
    wet: f32,
}

/// What is in one pile of logs.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Pile {
    logs: Vec<BlockId>,
    burn: Option<PileBurn>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct PileBurn {
    left: f64,
    /// How long a face has been open to the air, running.
    open: f32,
}

/// What a gesture did.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    /// One of this left the hand -- the striker too, when a strike took:
    /// see `fire::STRIKER` for why a nodule is spent on every fire.
    pub spent: Option<BlockId>,
    /// One of this goes back into the pack.
    pub returned: Option<BlockId>,
    /// Cells that changed, and what they became.
    pub wrote: Vec<(PitPos, BlockId)>,
    /// What the player is told.
    pub said: Option<Said>,
}

impl Outcome {
    fn say(said: impl Into<Said>) -> Outcome {
        Outcome {
            said: Some(said.into()),
            ..Outcome::default()
        }
    }
}

/// What a tick did: the cells that changed, and the news for whoever is
/// near each of them.
#[derive(Debug, Default)]
pub struct Stepped {
    pub changes: Vec<BlockChange>,
    pub news: Vec<(PitPos, &'static str)>,
}

#[derive(Serialize, Deserialize)]
struct SaveFile {
    version: u32,
    kilns: Vec<(PitPos, Kiln)>,
    piles: Vec<(PitPos, Pile)>,
}

/// Every pit kiln and log pile with something in it.
#[derive(Default)]
pub struct Pits {
    kilns: HashMap<PitPos, Kiln>,
    piles: HashMap<PitPos, Pile>,
    /// Cells that changed and have not been looked at yet: the
    /// `CellMechanic` contract the fires follow, so a burning kiln the
    /// world was born with (the test world has one) is found and timed.
    pending: Vec<PitPos>,
    weather: Weather,
    dirty: bool,
}

fn change((x, y, z): PitPos, block: BlockId) -> BlockChange {
    BlockChange {
        global_x: x,
        global_y: y,
        global_z: z,
        block_id: block,
    }
}

impl Pits {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn is_empty(&self) -> bool {
        self.kilns.is_empty() && self.piles.is_empty()
    }

    pub fn set_weather(&mut self, weather: Weather) {
        self.weather = weather;
    }

    /// The pottery in a kiln, in the order it went in.
    pub fn pottery(&self, at: PitPos) -> &[BlockId] {
        self.kilns.get(&at).map_or(&[], |kiln| kiln.pottery.as_slice())
    }

    /// Seconds left on a burning kiln.
    pub fn kiln_seconds_left(&self, at: PitPos) -> Option<f64> {
        self.kilns.get(&at).and_then(|kiln| kiln.burn).map(|burn| burn.left)
    }

    /// Seconds left on a burning pile.
    pub fn pile_seconds_left(&self, at: PitPos) -> Option<f64> {
        self.piles.get(&at).and_then(|pile| pile.burn).map(|burn| burn.left)
    }

    /// Puts pottery into a kiln from outside the gestures: the test world's
    /// stock. Refuses what is not pottery and anything past four.
    pub fn stock_kiln(&mut self, at: PitPos, pottery: &[BlockId]) {
        let kiln = self.kilns.entry(at).or_default();
        for &piece in pottery {
            if kiln.pottery.len() < POTTERY_MAX as usize
                && (pit::is_raw_pottery(piece) || fires_into(piece).is_none() && is_fired(piece))
            {
                kiln.pottery.push(piece);
            }
        }
        self.dirty = true;
    }

    /// A cell changed. Queue it; the world is not ours to read here.
    pub fn on_block_changed(&mut self, x: i32, y: i32, z: i32) {
        self.pending.push((x, y, z));
    }

    // ---- the pit kiln ----

    /// A right click on a pit kiln, or with pottery on the floor of an
    /// empty pit. `at` is the pit's own cell in both cases: the server asks
    /// `pit::takes_pottery_above` of the floor before it calls this.
    pub fn use_kiln(&mut self, world: &dyn BlockWorld, at: PitPos, held: Option<BlockId>) -> Outcome {
        let look = |x, y, z| world.block(x, y, z);
        let Some(block) = world.block(at.0, at.1, at.2) else {
            return Outcome::default();
        };
        let held_kind = held.map(block_kind);
        let Some(stage) = Stage::of(block) else {
            // An empty pit, with pottery in the hand.
            return match held {
                Some(piece) if pit::is_raw_pottery(piece) && block_kind(block) == BLOCK_AIR => {
                    match pit::breach(look, at) {
                        Ok(None) => {}
                        Ok(Some(breach)) => return Outcome::say(breach.says()),
                        Err(pit::Unseen) => return Outcome::default(),
                    }
                    let kiln = self.kilns.entry(at).or_default();
                    *kiln = Kiln::default();
                    // **The piece as it is, dryness and all** (`clay`): how wet
                    // it went in is what the fire judges it by at the end.
                    kiln.pottery.push(piece);
                    self.dirty = true;
                    let wrote = Stage::Pottery { pieces: 1, fired: false }.block();
                    world.set(at.0, at.1, at.2, wrote);
                    Outcome {
                        spent: Some(piece),
                        wrote: vec![(at, wrote)],
                        ..Outcome::default()
                    }
                }
                _ => Outcome::default(),
            };
        };

        let write = |pits: &mut Pits, stage: Stage| -> (PitPos, BlockId) {
            let block = stage.block();
            world.set(at.0, at.1, at.2, block);
            pits.dirty = true;
            (at, block)
        };
        let striking = held_kind == Some(STRIKER);

        match stage {
            Stage::Pottery { pieces, fired } => {
                if let Some(piece) = held.filter(|&piece| pit::is_raw_pottery(piece)) {
                    if fired {
                        return Outcome::say(Notice::TakePotteryOut);
                    }
                    let kiln = self.kilns.entry(at).or_default();
                    if kiln.pottery.len() >= POTTERY_MAX as usize {
                        return Outcome::say(Notice::PitHoldsFour);
                    }
                    kiln.pottery.push(piece);
                    let count = kiln.pottery.len() as u8;
                    let wrote = write(self, Stage::Pottery { pieces: count, fired: false });
                    return Outcome {
                        spent: Some(piece),
                        wrote: vec![wrote],
                        ..Outcome::default()
                    };
                }
                if held.is_some_and(pit::is_fibre) {
                    if fired {
                        return Outcome::say(Notice::TakePotteryOut);
                    }
                    let wrote = write(self, Stage::Fibre(1));
                    return Outcome {
                        spent: Some(BLOCK_FIBER),
                        wrote: vec![wrote],
                        ..Outcome::default()
                    };
                }
                if held.is_none() {
                    // Taking a piece back out: the last one in.
                    let kiln = self.kilns.entry(at).or_default();
                    let returned = kiln.pottery.pop();
                    let left = kiln.pottery.len() as u8;
                    let wrote = if left == 0 {
                        self.kilns.remove(&at);
                        world.set(at.0, at.1, at.2, BLOCK_AIR);
                        self.dirty = true;
                        (at, BLOCK_AIR)
                    } else {
                        write(self, Stage::Pottery { pieces: left, fired })
                    };
                    return Outcome {
                        returned,
                        wrote: vec![wrote],
                        ..Outcome::default()
                    };
                }
                let _ = pieces;
                if held.is_some_and(pit::is_log) || striking {
                    return Outcome::say(Said::new(Notice::PitFibreFirst, &[FIBRE_NEEDED as u32, LOGS_NEEDED as u32]));
                }
                Outcome::default()
            }
            Stage::Fibre(fibre) => {
                if held.is_some_and(pit::is_fibre) {
                    if fibre >= FIBRE_NEEDED {
                        return Outcome::say(Said::new(Notice::PitFibrePacked, &[LOGS_NEEDED as u32]));
                    }
                    let wrote = write(self, Stage::Fibre(fibre + 1));
                    return Outcome {
                        spent: Some(BLOCK_FIBER),
                        wrote: vec![wrote],
                        ..Outcome::default()
                    };
                }
                if let Some(log) = held.filter(|&log| pit::is_log(log)) {
                    if fibre < FIBRE_NEEDED {
                        return Outcome::say(Said::new(Notice::PitFibreBeforeLogs, &[FIBRE_NEEDED as u32, fibre as u32]));
                    }
                    // Green or seasoned, as it is: a pit laid with green wood
                    // does not get hot enough (see the end of the burn).
                    self.kilns.entry(at).or_default().logs = vec![log];
                    let wrote = write(self, Stage::Logs(1));
                    return Outcome {
                        spent: Some(log),
                        wrote: vec![wrote],
                        ..Outcome::default()
                    };
                }
                if striking || held.is_none() {
                    return Outcome::say(Said::new(Notice::PitLitWithFibreAndLogs, &[FIBRE_NEEDED as u32, LOGS_NEEDED as u32, fibre as u32]));
                }
                Outcome::default()
            }
            Stage::Logs(logs) => {
                if let Some(log) = held.filter(|&log| pit::is_log(log)) {
                    if logs >= LOGS_NEEDED {
                        return Outcome::say(Notice::PitFull);
                    }
                    self.kilns.entry(at).or_default().logs.push(log);
                    let wrote = write(self, Stage::Logs(logs + 1));
                    return Outcome {
                        spent: Some(log),
                        wrote: vec![wrote],
                        ..Outcome::default()
                    };
                }
                if striking {
                    if logs < LOGS_NEEDED {
                        return Outcome::say(Said::new(Notice::PitLitWithLogs, &[LOGS_NEEDED as u32, logs as u32]));
                    }
                    return self.light_kiln(world, at);
                }
                if held.is_none() {
                    return Outcome::say(Said::new(Notice::PitLogs, &[logs as u32, LOGS_NEEDED as u32]));
                }
                Outcome::default()
            }
            Stage::Burning => {
                let minutes = self
                    .kiln_seconds_left(at)
                    .map_or(60, |left| (left / 60.0).ceil().max(1.0) as u32);
                Outcome::say(Said::new(Notice::PitBurning, &[minutes]))
            }
        }
    }

    /// Strikes a full kiln.
    fn light_kiln(&mut self, world: &dyn BlockWorld, at: PitPos) -> Outcome {
        let look = |x, y, z| world.block(x, y, z);
        match pit::breach(look, at) {
            Ok(None) => {}
            Ok(Some(breach)) => return Outcome::say(breach.says()),
            Err(pit::Unseen) => return Outcome::default(),
        }
        // Refused rather than lit and drowned: striking a kiln in the rain
        // is spending sixteen armfuls on twenty seconds, and the player
        // asked for none of that.
        if self.weather.is_wet() && pit::open_to_the_sky(look, at) {
            return Outcome::say(Notice::RainOnPit);
        }
        let kiln = self.kilns.entry(at).or_default();
        if kiln.pottery.is_empty() {
            return Outcome::say(Notice::NothingToFire);
        }
        kiln.burn = Some(Burn {
            left: PIT_KILN_SECONDS,
            wet: 0.0,
        });
        let lit = Stage::Burning.block();
        world.set(at.0, at.1, at.2, lit);
        self.dirty = true;
        Outcome {
            // The nodule is spent on a strike that took, and only then --
            // every refusal above returned before it. See `fire::STRIKER`.
            spent: Some(STRIKER),
            wrote: vec![(at, lit)],
            said: Some(Notice::PitAlight.into()),
            ..Outcome::default()
        }
    }

    // ---- the log pile ----

    /// Lays one log as a new pile.
    pub fn lay_pile(&mut self, world: &dyn BlockWorld, at: PitPos, held: Option<BlockId>) -> Outcome {
        let Some(log) = held.filter(|&log| pit::is_log(log)) else {
            return Outcome::default();
        };
        if !pit::pile_fits(|x, y, z| world.block(x, y, z), at) {
            return Outcome::say(Notice::PileNeedsFloor);
        }
        // The log as it is, green or seasoned: a pile is where green wood
        // seasons (`season_piles`), and what it gives back is what it made
        // of the logs.
        self.piles.insert(
            at,
            Pile {
                logs: vec![log],
                burn: None,
            },
        );
        let block = pile_in_wood(1, &[log]);
        world.set(at.0, at.1, at.2, block);
        self.dirty = true;
        Outcome {
            spent: Some(log),
            wrote: vec![(at, block)],
            ..Outcome::default()
        }
    }

    /// A right click on a pile.
    pub fn use_pile(&mut self, world: &dyn BlockWorld, at: PitPos, held: Option<BlockId>) -> Outcome {
        let Some(block) = world.block(at.0, at.1, at.2) else {
            return Outcome::default();
        };
        let Some(logs) = pile_logs(block) else {
            return Outcome::default();
        };
        if block_kind(block) == BLOCK_LOG_PILE_LIT {
            let covered = pit::pile_covered(|x, y, z| world.block(x, y, z), at) == Ok(true);
            if !covered {
                return Outcome::say(
                    Notice::PileOpen,
                );
            }
            let minutes = self
                .pile_seconds_left(at)
                .map_or(60, |left| (left / 60.0).ceil().max(1.0) as u32);
            return Outcome::say(Said::new(Notice::CharcoalBurning, &[minutes]));
        }
        if let Some(log) = held.filter(|&log| pit::is_log(log)) {
            if logs >= PILE_LOGS_MAX {
                return Outcome::say(Said::new(Notice::PileHolds, &[PILE_LOGS_MAX as u32]));
            }
            let pile = self.piles.entry(at).or_default();
            if pile.logs.is_empty() {
                pile.logs = vec![BLOCK_LOG; logs as usize];
            }
            pile.logs.push(log);
            let wrote = pile_in_wood(logs + 1, &pile.logs);
            world.set(at.0, at.1, at.2, wrote);
            self.dirty = true;
            return Outcome {
                spent: Some(log),
                wrote: vec![(at, wrote)],
                ..Outcome::default()
            };
        }
        if held.map(block_kind) == Some(STRIKER) {
            let wrote = self.light_piles(world, at);
            return Outcome {
                // Spent only if something caught: a strike at a pile that is
                // already alight lights nothing and costs nothing.
                spent: (!wrote.is_empty()).then_some(STRIKER),
                said: Some(Said::new(Notice::PileAlight, &[OPEN_PILE_SECONDS as u32])),
                wrote,
                ..Outcome::default()
            };
        }
        Outcome::default()
    }

    /// Lights a pile and every unlit pile joined to it through its faces.
    fn light_piles(&mut self, world: &dyn BlockWorld, from: PitPos) -> Vec<(PitPos, BlockId)> {
        let mut wrote = Vec::new();
        let mut queue = vec![from];
        while let Some(at) = queue.pop() {
            if wrote.len() >= SPREAD_MAX {
                break;
            }
            let Some(block) = world.block(at.0, at.1, at.2) else {
                continue;
            };
            if block_kind(block) != BLOCK_LOG_PILE {
                continue;
            }
            let logs = pile_logs(block).unwrap_or(1);
            let lit = log_pile_lit(logs);
            world.set(at.0, at.1, at.2, lit);
            let pile = self.piles.entry(at).or_default();
            if pile.logs.is_empty() {
                pile.logs = vec![BLOCK_LOG; logs as usize];
            }
            pile.burn = Some(PileBurn {
                left: CHARCOAL_SECONDS,
                open: 0.0,
            });
            wrote.push((at, lit));
            for (dx, dy, dz) in NEIGHBOURS {
                queue.push((at.0 + dx, at.1 + dy, at.2 + dz));
            }
        }
        self.dirty = true;
        wrote
    }

    // ---- seasoning ----

    /// Every unlit pile with a green log in it, for the slow clock to look
    /// at the weather over: `logic::rot` asks this, samples the sky over
    /// each with no lock held, and hands the answers to [`Self::season_piles`].
    pub fn green_piles(&self) -> Vec<PitPos> {
        self.piles
            .iter()
            .filter(|(_, pile)| pile.burn.is_none() && pile.logs.iter().any(|&log| primitive_shared::wood::is_green(log)))
            .map(|(&at, _)| at)
            .collect()
    }

    /// One step of the world's slow clock over the piles in `dry`: each green
    /// log in them one stage further seasoned, on the steps
    /// `wood::SEASONS_EVERY_IN_A_PILE` says. `dry` is the piles the rain is
    /// not falling on this step and whose chunk somebody has; a pile being
    /// rained on waits, and one nobody has loaded is where it was.
    ///
    /// **The logs are in the pile's own list** (`Pile::logs`), which is
    /// already saved in `pits.bin` and already what breaking a pile gives
    /// back -- so a pile's seasoning costs no new file, no new field and no
    /// new message: the block is the same pile, the logs in it are drier.
    pub fn season_piles(&mut self, step: u64, dry: &[PitPos]) -> usize {
        if !step.is_multiple_of(u64::from(primitive_shared::wood::SEASONS_EVERY_IN_A_PILE)) {
            return 0;
        }
        let mut seasoned = 0;
        for at in dry {
            let Some(pile) = self.piles.get_mut(at).filter(|pile| pile.burn.is_none()) else {
                continue;
            };
            for log in pile.logs.iter_mut() {
                let next = primitive_shared::wood::season_a_stage(*log);
                if next != *log {
                    *log = next;
                    seasoned += 1;
                }
            }
        }
        if seasoned > 0 {
            self.dirty = true;
        }
        seasoned
    }

    // ---- breaking ----

    /// A pit kiln or a pile has been broken. Forgets it, and answers what
    /// comes out of it -- the pottery, the fibre and the logs that went in,
    /// as they are. What was burning is burnt: a lit kiln gives back its
    /// pottery unfired and nothing else, a lit pile gives nothing.
    pub fn broken(&mut self, at: PitPos, block: BlockId) -> Vec<(BlockId, u32)> {
        let mut out: Vec<(BlockId, u32)> = Vec::new();
        if let Some(stage) = Stage::of(block) {
            let kiln = self.kilns.remove(&at).unwrap_or_default();
            for piece in kiln.pottery {
                out.push((piece, 1));
            }
            if stage != Stage::Burning {
                if stage.fibre() > 0 {
                    out.push((BLOCK_FIBER, u32::from(stage.fibre())));
                }
                let logs = stage.logs() as usize;
                let mut kinds = kiln.logs;
                kinds.resize(logs, BLOCK_LOG);
                for log in kinds {
                    out.push((log, 1));
                }
            }
            self.dirty = true;
        } else if let Some(logs) = pile_logs(block) {
            let pile = self.piles.remove(&at).unwrap_or_default();
            if block_kind(block) == BLOCK_LOG_PILE {
                let mut kinds = pile.logs;
                kinds.resize(logs as usize, BLOCK_LOG);
                for log in kinds {
                    out.push((log, 1));
                }
            }
            self.dirty = true;
        }
        out
    }

    // ---- the clock ----

    /// One tick: burns every lit kiln and pile down, puts out what the
    /// rain or a broken wall reaches, and finishes what has burnt through.
    ///
    /// `dt` is seconds the server has been running since the last call --
    /// the definition of the burn, see `pit::PIT_KILN_SECONDS` -- and it
    /// may be any size: a test hands it a whole burn at once.
    pub fn step(&mut self, world: &dyn BlockWorld, dt: f64, budget: usize) -> Stepped {
        let mut stepped = Stepped::default();
        let look = |x, y, z| world.block(x, y, z);

        // Reconcile what the world says with what the map thinks, on the
        // fires' terms: a lit cell the map has never seen was lit before
        // the map existed -- the test world's -- and gets a whole burn; a
        // cell in the map that is no longer a pit has been replaced.
        let batch: Vec<PitPos> = self.pending.drain(..budget.min(self.pending.len())).collect();
        for at in batch {
            let Some(block) = world.block(at.0, at.1, at.2) else {
                continue;
            };
            if Stage::of(block) == Some(Stage::Burning) {
                let kiln = self.kilns.entry(at).or_default();
                if kiln.burn.is_none() {
                    kiln.burn = Some(Burn { left: PIT_KILN_SECONDS, wet: 0.0 });
                    self.dirty = true;
                }
            } else if !pit::is_pit_kiln(block) && self.kilns.remove(&at).is_some() {
                self.dirty = true;
            }
            if block_kind(block) == BLOCK_LOG_PILE_LIT {
                let pile = self.piles.entry(at).or_default();
                if pile.burn.is_none() {
                    pile.burn = Some(PileBurn { left: CHARCOAL_SECONDS, open: 0.0 });
                    self.dirty = true;
                }
            } else if !pit::is_log_pile(block) && self.piles.remove(&at).is_some() {
                self.dirty = true;
            }
        }

        let dt_f32 = dt as f32;
        let raining = self.weather.is_wet();
        let mut burning = false;

        // ---- kilns ----
        let mut done: Vec<(PitPos, bool, &'static str)> = Vec::new();
        for (&at, kiln) in self.kilns.iter_mut() {
            let Some(burn) = kiln.burn.as_mut() else {
                continue;
            };
            burning = true;
            let Some(block) = world.block(at.0, at.1, at.2) else {
                // Nobody has the chunk: the burn goes on, and the ending
                // waits for somebody to come and see it.
                burn.left = (burn.left - dt).max(0.0);
                continue;
            };
            if Stage::of(block) != Some(Stage::Burning) {
                kiln.burn = None;
                continue;
            }
            // A wall nobody can see (`pit::Unseen`) is not a broken wall.
            if let Ok(Some(breach)) = pit::breach(look, at) {
                done.push((at, false, match breach {
                    pit::Breach::Covered => "the pit kiln went out: something was laid over it and smothered it",
                    _ => "the pit kiln went out: its pit was broken open",
                }));
                continue;
            }
            if raining && pit::open_to_the_sky(look, at) {
                let was = burn.wet;
                burn.wet += dt_f32;
                if burn.wet >= RAIN_PUTS_OUT_SECONDS {
                    done.push((at, false, "the rain put the pit kiln out"));
                    continue;
                }
                if was == 0.0 {
                    stepped.news.push((at, "rain is falling on the pit kiln: it will go out"));
                }
            } else {
                burn.wet = 0.0;
            }
            burn.left -= dt;
            if burn.left <= 0.0 {
                done.push((at, true, "the pit kiln has burnt down: the pottery is fired"));
            }
        }
        for (at, fired, news) in done {
            let Some(kiln) = self.kilns.get_mut(&at) else {
                continue;
            };
            kiln.burn = None;
            // **Green wood never gets the pit hot enough**, the hearth's
            // rule (`hearth::GREEN_HEAT`) for the fire in the ground: more
            // than half the logs green and the burn was a smoky one that
            // fired nothing. Half and not any, so one green log in eight is
            // a mistake the rest of the wood covers -- "on its own" is the
            // rule, not "in any amount".
            let green = kiln.logs.iter().filter(|&&log| primitive_shared::wood::is_green(log)).count();
            let too_green = fired && green * 2 > kiln.logs.len();
            let fired = fired && !too_green;
            let mut news = if too_green {
                "the pit kiln has burnt down, but the wood was green: it never got hot enough, and the pottery is not fired"
            } else {
                news
            };
            kiln.logs.clear();
            if fired {
                // **A wet piece may crack in the fire** (`clay::crack_chance`),
                // each on its own roll. The roll is a hash of the pit and the
                // piece's place in it rather than the server's generator, for
                // `rot::Rot::kept`'s reason: the same pit asked twice answers
                // the same, and a test can say which.
                let before = kiln.pottery.len();
                let mut index = 0u32;
                kiln.pottery.retain(|&piece| {
                    index += 1;
                    !primitive_shared::clay::cracks(piece, pit_roll(at, index))
                });
                if kiln.pottery.len() < before {
                    news = if kiln.pottery.is_empty() {
                        "the pit kiln has burnt down, and every piece went in wet and cracked in the fire"
                    } else {
                        "the pit kiln has burnt down: the pottery is fired, but what went in wet cracked"
                    };
                }
                for piece in kiln.pottery.iter_mut() {
                    if let Some(hard) = fires_into(*piece) {
                        *piece = hard;
                    }
                }
            }
            let block = if kiln.pottery.is_empty() {
                self.kilns.remove(&at);
                BLOCK_AIR
            } else {
                Stage::Pottery {
                    pieces: kiln.pottery.len() as u8,
                    fired,
                }
                .block()
            };
            world.set(at.0, at.1, at.2, block);
            stepped.changes.push(change(at, block));
            stepped.news.push((at, news));
            self.dirty = true;
        }

        // ---- piles ----
        let mut catches: Vec<PitPos> = Vec::new();
        let mut burnt: Vec<(PitPos, BlockId, &'static str)> = Vec::new();
        for (&at, pile) in self.piles.iter_mut() {
            let Some(burn) = pile.burn.as_mut() else {
                continue;
            };
            burning = true;
            let Some(block) = world.block(at.0, at.1, at.2) else {
                burn.left = (burn.left - dt).max(0.0);
                continue;
            };
            if block_kind(block) != BLOCK_LOG_PILE_LIT {
                pile.burn = None;
                continue;
            }
            let logs = pile_logs(block).unwrap_or(1);
            // A burning pile lights the piles it touches: TerraFirmaCraft's
            // spread, and what makes a pit of many piles one burn.
            for (dx, dy, dz) in NEIGHBOURS {
                let next = (at.0 + dx, at.1 + dy, at.2 + dz);
                if world.block(next.0, next.1, next.2).is_some_and(|b| block_kind(b) == BLOCK_LOG_PILE) {
                    catches.push(next);
                }
            }
            // A face nobody has loaded counts as covered, for the kiln's
            // reason: a pile must not burn to ash for a wall it cannot see.
            let covered = pit::pile_covered(look, at).unwrap_or(true);
            if covered {
                burn.open = 0.0;
            } else {
                let was = burn.open;
                burn.open += dt_f32;
                if burn.open >= OPEN_PILE_SECONDS {
                    burnt.push((at, BLOCK_ASH, "a log pile left open to the air has burnt to ash"));
                    continue;
                }
                if was == 0.0 && burn.left < CHARCOAL_SECONDS {
                    stepped.news.push((at, "a burning log pile is open to the air: cover it or it burns to ash"));
                }
            }
            burn.left -= dt;
            if burn.left <= 0.0 {
                let left = burnt_pile(logs, covered);
                let news = if left == BLOCK_ASH {
                    "the log pile has burnt down to ash"
                } else {
                    "the charcoal pit has burnt down: dig the charcoal out"
                };
                burnt.push((at, left, news));
            }
        }
        for (at, block, news) in burnt {
            self.piles.remove(&at);
            world.set(at.0, at.1, at.2, block);
            stepped.changes.push(change(at, block));
            stepped.news.push((at, news));
            self.dirty = true;
        }
        for at in catches {
            for (cell, block) in self.light_piles(world, at) {
                stepped.changes.push(change(cell, block));
            }
        }

        if burning {
            self.dirty = true;
        }
        stepped
    }

    // ---- saving ----

    fn save_path(dir: &Path) -> PathBuf {
        dir.join("pits.bin")
    }

    /// Writes them out, atomically, the way the fires are written.
    pub fn save(&mut self, dir: &Path) -> std::io::Result<usize> {
        std::fs::create_dir_all(dir)?;
        let mut kilns: Vec<(PitPos, Kiln)> = self.kilns.iter().map(|(&at, kiln)| (at, kiln.clone())).collect();
        let mut piles: Vec<(PitPos, Pile)> = self.piles.iter().map(|(&at, pile)| (at, pile.clone())).collect();
        kilns.sort_by_key(|(at, _)| *at);
        piles.sort_by_key(|(at, _)| *at);
        let count = kilns.len() + piles.len();
        let bytes = bincode::serialize(&SaveFile {
            version: SAVE_FORMAT_VERSION,
            kilns,
            piles,
        })
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let final_path = Self::save_path(dir);
        let tmp_path = final_path.with_extension("bin.tmp");
        std::fs::write(&tmp_path, &bytes)?;
        std::fs::rename(&tmp_path, &final_path)?;
        self.dirty = false;
        Ok(count)
    }

    /// Reads them back. A missing file is a world with nothing in any pit.
    ///
    /// **A file this build cannot read is an error, said out loud**, and
    /// not quietly an empty map: a kiln is up to four pots somebody made,
    /// and the chests' rule applies to things a player made. The server
    /// prints it and starts with nothing, rather than refusing the world.
    pub fn load(&mut self, dir: &Path) -> std::io::Result<usize> {
        let bytes = match std::fs::read(Self::save_path(dir)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        let save: SaveFile = bincode::deserialize(&bytes)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        if save.version != SAVE_FORMAT_VERSION {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("pits.bin is version {}, this build reads {SAVE_FORMAT_VERSION}", save.version),
            ));
        }
        // Off a disk an operator can edit: a time that is not a number
        // would burn for ever, and a fifth pot is a pot out of nothing.
        //
        // **No more than a whole burn left, each by its own length.** That
        // is also what carries a save from when both burnt an hour: the
        // seconds left are what was saved, so a kiln a quarter of an hour
        // from done is a quarter of an hour from done, and one lit five
        // minutes before the save -- fifty-five to go under the hour --
        // comes back with a whole burn of today's fifteen and not with
        // fifty-five. Rejected: **scaling the time left by the new length
        // over the old** (55 of 60 becoming 13.75 of 15). It needs to know
        // which rule wrote the file, which the file does not say, and it
        // would shorten a burn that was already shorter than today's whole
        // one -- the kiln a player had nearly waited out, waited out again
        // in a smaller unit.
        let sane = |left: f64, whole: f64| if left.is_finite() { left.clamp(0.0, whole) } else { 0.0 };
        self.kilns = save
            .kilns
            .into_iter()
            .map(|(at, mut kiln)| {
                kiln.pottery.retain(|&piece| pit::is_raw_pottery(piece) || is_fired(piece));
                kiln.pottery.truncate(POTTERY_MAX as usize);
                kiln.logs.retain(|&log| pit::is_log(log));
                kiln.logs.truncate(LOGS_NEEDED as usize);
                if let Some(burn) = kiln.burn.as_mut() {
                    burn.left = sane(burn.left, PIT_KILN_SECONDS);
                    burn.wet = if burn.wet.is_finite() { burn.wet.max(0.0) } else { 0.0 };
                }
                (at, kiln)
            })
            .collect();
        self.piles = save
            .piles
            .into_iter()
            .map(|(at, mut pile)| {
                pile.logs.retain(|&log| pit::is_log(log));
                pile.logs.truncate(PILE_LOGS_MAX as usize);
                if let Some(burn) = pile.burn.as_mut() {
                    burn.left = sane(burn.left, CHARCOAL_SECONDS);
                    burn.open = if burn.open.is_finite() { burn.open.max(0.0) } else { 0.0 };
                }
                (at, pile)
            })
            .collect();
        self.dirty = false;
        Ok(self.kilns.len() + self.piles.len())
    }
}

/// A roll in 0..1 for the `index`th piece in the pit at `at`: one round of
/// the integer hash `rot::Rot::kept` and `minigame::target` use.
fn pit_roll(at: PitPos, index: u32) -> f32 {
    let mut h = (at.0 as u32).wrapping_mul(0x9E37_79B9)
        ^ (at.1 as u32).wrapping_mul(0x85EB_CA6B)
        ^ (at.2 as u32).wrapping_mul(0xC2B2_AE35)
        ^ index.wrapping_mul(0x27D4_EB2F);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    (h % 1000) as f32 / 1000.0
}

/// The six face neighbours.
const NEIGHBOURS: [(i32, i32, i32); 6] = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];

/// Is this a piece of pottery that has been fired -- something a kiln that
/// burnt down leaves in the pit?
fn is_fired(block: BlockId) -> bool {
    use primitive_shared::types::{BLOCK_BRICK_RAW, BLOCK_JUG_RAW, BLOCK_MOULD_RAW, BLOCK_VESSEL_RAW};
    [BLOCK_VESSEL_RAW, BLOCK_MOULD_RAW, BLOCK_JUG_RAW, BLOCK_BRICK_RAW]
        .into_iter()
        .filter_map(fires_into)
        .any(|fired| fired == block_kind(block))
}

#[cfg(test)]
#[path = "pits_tests.rs"]
mod tests;
