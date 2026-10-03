//! What grows and what burns: `g.plants()` and `g.fire()`.
//!
//! Both are **cells of the world**, not objects of their own: a crop's
//! stage is which block stands in its cell (`types::ripens_into` is the
//! whole of what grows into what), and a fire is a hearth block whose lit
//! form is in the cell and whose fuel is in `Context::fires`. So every
//! change here is a block change through `World::set_block` -- announced,
//! saved, heard by the growth clock and the fires -- and nothing here keeps
//! a copy of either.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use primitive_shared::types::{self, BlockId};

use super::World;
use crate::Context;

// ------------------------------------------------------------ plants

/// Crops, bushes and everything else that grows a step at a time. From
/// `g.plants()`.
pub struct Plants<'a> {
    pub(super) ctx: &'a Arc<Context>,
}

/// Where a plant is in its growing: `now` steps grown out of `of`.
///
/// Wheat is three forms -- seeds, the green plant, the ripe one -- so seeds
/// are `0 of 2` and ripe wheat `2 of 2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stage {
    pub now: u32,
    pub of: u32,
}

impl Stage {
    /// Дозрело ли (дальше не растёт). / Whether it has grown as far as it grows.
    pub fn is_ripe(self) -> bool {
        self.now == self.of
    }
}

/// The longest chain of growing anything has: a guard on the walks below,
/// so a table that ever grew a loop would answer wrongly rather than hang.
const LONGEST: u32 = 16;

/// What grows *into* each kind -- `ripens_into` turned round, built once.
///
/// **By kind, from `ALL_BLOCK_IDS`**, so the stages a hive or a mussel bed
/// keep in their variant bits (a comb at a time) are one stage here: they
/// fill rather than grow, and their "stage" is how full they are, which is
/// theirs to say (`bees::honey_in`).
fn grown_from() -> &'static HashMap<BlockId, BlockId> {
    static FROM: OnceLock<HashMap<BlockId, BlockId>> = OnceLock::new();
    FROM.get_or_init(|| {
        types::ALL_BLOCK_IDS
            .iter()
            .filter_map(|&(id, _)| types::ripens_into(id).map(|next| (types::block_kind(next), id)))
            .collect()
    })
}

impl Plants<'_> {
    fn world(&self) -> World<'_> {
        World { ctx: self.ctx }
    }

    /// Стадия роста в клетке; `None` — тут ничего не растёт. / How far
    /// the plant in a cell has grown; `None` if nothing there grows.
    pub fn stage(&self, x: i32, y: i32, z: i32) -> Option<Stage> {
        let block = self.world().block(x, y, z).id();
        stage_of(block)
    }

    /// Вырасти на шаг. / Grows it one step, as the growth clock would.
    /// False if nothing there grows or it is already ripe.
    pub fn grow(&self, x: i32, y: i32, z: i32) -> bool {
        let block = self.world().block(x, y, z).id();
        match types::ripens_into(block) {
            Some(next) => self.world().set_block(x, y, z, next),
            None => false,
        }
    }

    /// Поставить стадию: 0 — только посажено. / Sets how far it has grown:
    /// 0 is just planted, `stage().of` is ripe. False if nothing there grows
    /// or the stage is past ripe.
    pub fn set_stage(&self, x: i32, y: i32, z: i32, stage: u32) -> bool {
        let block = self.world().block(x, y, z).id();
        let Some(now) = stage_of(block) else { return false };
        if stage > now.of {
            return false;
        }
        // Back to the first form, then forward: the only walk the table
        // offers in both directions.
        let mut at = block;
        for _ in 0..now.now {
            match grown_from().get(&types::block_kind(at)) {
                Some(&earlier) => at = earlier,
                None => break,
            }
        }
        for _ in 0..stage {
            match types::ripens_into(at) {
                Some(next) => at = next,
                None => break,
            }
        }
        at == block || self.world().set_block(x, y, z, at)
    }

    /// Собрать урожай: выпадает то же, что при ломании, остаётся то же
    /// (у куста — голый куст). / Harvests it as a hand would: what breaking
    /// it drops is on the ground, and what breaking it leaves stands in the
    /// cell -- a picked bush stays a bush. False if there is nothing ripe here.
    ///
    /// **The break's own two calls** (`spawn_block_drop`, `block_residue`),
    /// so a harvest by a rule and one by a player cannot give different
    /// things -- which a rule that dropped "wheat" by name would, the day
    /// the table gave seeds back with it.
    pub fn harvest(&self, x: i32, y: i32, z: i32) -> bool {
        let block = self.world().block(x, y, z).id();
        if !stage_of(block).is_some_and(Stage::is_ripe) {
            return false;
        }
        let left = types::block_residue(block);
        if !self.world().set_block(x, y, z, left) {
            return false;
        }
        crate::spawn_block_drop(self.ctx, block, (x, y, z));
        true
    }
}

fn stage_of(block: BlockId) -> Option<Stage> {
    let from = grown_from();
    let grows = types::ripens_into(block).is_some();
    let grown = from.contains_key(&types::block_kind(block));
    if !grows && !grown {
        return None;
    }
    let mut now = 0;
    let mut at = types::block_kind(block);
    while let Some(&earlier) = from.get(&at) {
        now += 1;
        at = types::block_kind(earlier);
        if now >= LONGEST {
            break;
        }
    }
    let mut left = 0;
    let mut ahead = block;
    while let Some(next) = types::ripens_into(ahead) {
        left += 1;
        ahead = next;
        if left >= LONGEST {
            break;
        }
    }
    Some(Stage { now, of: now + left })
}

// ------------------------------------------------------------ fire

/// Hearths: a campfire, a firepit, a kiln, a bloomery. From `g.fire()`.
pub struct Fire<'a> {
    pub(super) ctx: &'a Arc<Context>,
}

impl Fire<'_> {
    /// Горит ли огонь в клетке. / Whether the hearth in a cell is alight.
    pub fn is_burning(&self, x: i32, y: i32, z: i32) -> bool {
        let lit = self.ctx.world.cached_block(x, y, z).is_some_and(types::is_burning);
        lit || self.ctx.fires.lock().unwrap_or_else(|e| e.into_inner()).fuel_left((x, y, z)).is_some()
    }

    /// Зажечь очаг (костёр, кострище, печь). / Lights the hearth in a cell,
    /// as a flint struck into it does -- without the flint. False if there
    /// is no unlit hearth there.
    ///
    /// **The strike's own steps** (`use_block`'s lighting): the fires are
    /// told first, then the lit block is written and announced, and a write
    /// that failed puts the fire out again rather than leaving one burning
    /// with nothing in the cell. The rules' `fire_lit` is heard at the end.
    pub fn light(&self, x: i32, y: i32, z: i32) -> bool {
        let at = (x, y, z);
        let Some(block) = self.ctx.world.cached_block(x, y, z) else { return false };
        let Some(alight) = types::lights_into(block) else { return false };
        if !self.ctx.fires.lock().unwrap_or_else(|e| e.into_inner()).light(at) {
            return false;
        }
        if !self.ctx.world.set_block(x, y, z, alight) {
            self.ctx.fires.lock().unwrap_or_else(|e| e.into_inner()).extinguish(at);
            return false;
        }
        self.ctx.metrics.block_edits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        crate::notify_mechanics(self.ctx, x, y, z);
        crate::broadcast_block(self.ctx, at, alight);
        super::rules::fire_lit(self.ctx, None, at);
        true
    }

    /// Потушить. / Puts it out: the hearth goes back to its cold form, with
    /// what was laid in it still there. False if it was not burning.
    pub fn put_out(&self, x: i32, y: i32, z: i32) -> bool {
        let at = (x, y, z);
        let Some(block) = self.ctx.world.cached_block(x, y, z) else { return false };
        let Some(cold) = types::burnt_out(block) else { return false };
        // The fire forgotten and the lock let go before anybody is told,
        // as the mods' `extinguish` does.
        self.ctx.fires.lock().unwrap_or_else(|e| e.into_inner()).extinguish(at);
        if !self.ctx.world.set_block(x, y, z, cold) {
            return false;
        }
        self.ctx.metrics.block_edits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        crate::fire_died(self.ctx, at);
        crate::notify_mechanics(self.ctx, x, y, z);
        crate::broadcast_block(self.ctx, at, cold);
        true
    }

}
