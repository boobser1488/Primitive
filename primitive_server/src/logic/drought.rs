//! The dry summer, on the ground: turf going yellow, bare earth cracking,
//! shallow water going down -- and all of it coming back when it rains.
//!
//! When a drought comes and how hard it bites a place is the rules'
//! (`primitive_shared::drought`, a pure function of the seed and the
//! calendar, read here through `BlockWorld::drought`). What the fire, the
//! field and the herd do about it is theirs (`wildfire`, `growth`,
//! `animals`), each asking the same question of the cell in front of it.
//! This is the rest: the part of a drought a player *sees* on the land.
//!
//! ## The shape
//!
//! The snow's and the frost's (`logic::snowfall`, `water::Frost`): once a
//! second a fixed handful of random columns round each player, each a walk
//! down to its top, and one small change where the drought says so. So a
//! meadow yellows over the first hours of a drought a patch at a time
//! rather than in a tick, and greens again the same way after.
//!
//! **Which column goes first is the place's, not the dice's**
//! ([`parch_at`]): a column yellows when the severity passes a threshold
//! hashed from where it is, between the signs and the drought proper. So a
//! meadow in the first day of a dry spell is green with yellow patches that
//! are the same patches every time -- the dry knolls first -- and is all
//! straw by the time the fields start to die. The dice only decide *when*
//! a column is looked at, which is a matter of seconds.
//!
//! ## What goes yellow, and what comes back
//!
//! * **Turf under open sky turns to dry turf**, the savanna's own
//!   (`BLOCK_DRY_TURF`) -- with its lip, if it is one, so a hillside of
//!   quarter steps yellows step by step -- and the green tufts on it to dry
//!   grass. Not under a roof or a canopy: the shade keeps its green, which
//!   is why the ground under a wood is the last thing to go.
//! * **It comes back**, and the rule for what comes back costs nothing to
//!   keep: **dry turf outside the savanna is a drought's**, because the
//!   savanna is the only country the generator lays it in. So when the
//!   drought is over it greens, a patch at a time, faster in the rain.
//!   Rejected: a bit on the block saying "this was green". The turf's
//!   variant field is spent on its lip, and a lip is exactly what a
//!   hillside is made of -- a bit that could not be written on a lip would
//!   leave every slope green in a yellow land.
//! * **Bare earth cracks** (`BLOCK_CRACKED_EARTH`) from the signs on, and
//!   is earth again when the drought is over. The paths, the dug ground,
//!   the edges of the fields: where a player walks, which is where the sign
//!   has to be.
//! * **Shallow water goes down** -- see [`evaporates`].

use primitive_shared::drought::{self, CRACKS, DROUGHT};
use primitive_shared::protocol::BlockChange;
use primitive_shared::types::{
    block_kind, blocks_the_sky, can_grow_on, is_collidable, is_cross, is_flat, is_leafy, is_liquid, BlockId,
    BLOCK_AIR, BLOCK_CRACKED_EARTH, BLOCK_DIRT, BLOCK_DRY_GRASS, BLOCK_DRY_TURF, BLOCK_GRASS, BLOCK_TALL_GRASS,
    CHUNK_SIZE_Y, KIND_MASK,
};
use primitive_shared::weather::Weather;
use primitive_shared::worldgen::Biome;

use crate::logic::falling::BlockWorld;
use crate::logic::rng::Rng;

type Cell = (i32, i32, i32);

/// Seconds between passes.
const INTERVAL: f32 = 1.0;

/// Columns each player's ground is offered a pass: the snow's figure, for
/// the snow's reason -- an open field is half yellow an hour or two of
/// play into a drought proper, not a minute.
const COLUMNS_PER_PLAYER: usize = 64;

/// How far from a player the land is looked at, in blocks: the snow's.
const RADIUS: i32 = 48;
const ABOVE: i32 = 32;
const BELOW: i32 = 32;

/// How likely a looked-at column of a drought's turf is to green, each
/// look, once the drought is over -- and in the rain. A week of green in
/// dry weather, an afternoon of it under a shower.
const GREENS: f32 = 0.08;
const GREENS_IN_RAIN: f32 = 0.5;

/// How likely a looked-at cell of shallow water is to lose an eighth, at
/// the worst of a drought.
///
/// At sixty-four columns a second over a disc of nine thousand, a cell is
/// looked at about every two and a half minutes; a quarter of those looks
/// take an eighth, so a hand-deep puddle is gone in about an hour and a
/// half of play and a ditch a block deep in most of a strong drought. A
/// pond's middle is never touched -- see `evaporates`.
const EVAPORATES: f32 = 0.25;

/// How many cells of water round a shallow cell make it part of a body too
/// big to dry, at its own level, in the five-by-five round it.
const SMALL_WATER: usize = 12;

pub struct DroughtLand {
    since: f32,
    rng: Rng,
}

impl Default for DroughtLand {
    fn default() -> Self {
        Self::new()
    }
}

impl DroughtLand {
    pub fn new() -> Self {
        Self { since: 0.0, rng: Rng::from_clock() }
    }

    /// The same, repeatable, for tests.
    pub fn seeded(seed: u64) -> Self {
        Self { since: 0.0, rng: Rng::seeded(seed) }
    }

    pub fn due(&mut self, dt: f32) -> bool {
        self.since += dt;
        if self.since < INTERVAL {
            return false;
        }
        self.since = (self.since - INTERVAL).min(INTERVAL);
        true
    }

    /// One pass round everybody. Returns what changed; the tick broadcasts it
    /// and tells the mechanics -- the water above all, which has an eighth
    /// less to level.
    pub fn pass(
        &mut self,
        world: &dyn BlockWorld,
        around: &[Cell],
        weather: Weather,
        biome: impl Fn(i32, i32) -> Option<Biome>,
    ) -> Vec<BlockChange> {
        let mut changes = Vec::new();
        let span = (RADIUS * 2 + 1) as u32;
        for &(px, py, pz) in around {
            for _ in 0..COLUMNS_PER_PLAYER {
                let x = px + self.rng.below(span) as i32 - RADIUS;
                let z = pz + self.rng.below(span) as i32 - RADIUS;
                let chance = self.rng.next_f32();
                if let Some(change) = look(world, (x, py, z), weather, chance, &biome) {
                    changes.extend(change);
                }
            }
        }
        changes
    }
}

/// The severity at which this column's turf goes yellow: between the signs
/// and the drought proper, by a hash of where it is -- so the same knolls
/// go first every time.
pub fn parch_at(x: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (z as u32).wrapping_mul(0xC2B2_AE3D) ^ 0xD207;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    let unit = (h & 0xFFFF) as f32 / 65535.0;
    CRACKS + (DROUGHT - CRACKS) * unit
}

/// The top of a column -- the first thing a walk down meets that is not air,
/// a plant or a cover -- and whether open sky is over it.
fn top(world: &dyn BlockWorld, x: i32, near_y: i32, z: i32) -> Option<(i32, BlockId, bool)> {
    let from = (near_y + ABOVE).min(CHUNK_SIZE_Y as i32 - 1);
    let to = (near_y - BELOW).max(1);
    let mut open = true;
    for y in (to..=from).rev() {
        let block = world.block(x, y, z)?;
        if is_liquid(block) {
            return Some((y, block, open));
        }
        if is_leafy(block) {
            open = false;
            continue;
        }
        if !is_collidable(block) || is_cross(block) || is_flat(block) {
            if blocks_the_sky(block) {
                open = false;
            }
            continue;
        }
        return Some((y, block, open));
    }
    None
}

/// The same turf, of the other colour: the lip and its bite kept, the
/// mown bit dropped (a yellowed meadow is yellow stubble or yellow grass
/// alike, and dry turf has no stubble).
fn recoloured(turf: BlockId, to: BlockId) -> BlockId {
    let turf = if primitive_shared::garden::is_mown(turf) { primitive_shared::garden::regrown(turf) } else { turf };
    if primitive_shared::dig::is_dug(turf) {
        (turf & !KIND_MASK) | to
    } else {
        to
    }
}

/// One column looked at.
fn look(
    world: &dyn BlockWorld,
    (x, near_y, z): Cell,
    weather: Weather,
    chance: f32,
    biome: &impl Fn(i32, i32) -> Option<Biome>,
) -> Option<Vec<BlockChange>> {
    let (y, block, open) = top(world, x, near_y, z)?;
    let severity = world.drought(x, y, z);
    let kind = block_kind(block);
    let set = |at: Cell, id: BlockId| {
        world.set(at.0, at.1, at.2, id);
        BlockChange { global_x: at.0, global_y: at.1, global_z: at.2, block_id: id }
    };
    if is_liquid(block) {
        return evaporates(world, (x, y, z), severity, open, chance).then(|| {
            let depth = primitive_shared::fluid::depth(block);
            let less = if depth <= 1 { BLOCK_AIR } else { primitive_shared::fluid::with_depth(depth - 1) };
            vec![set((x, y, z), less)]
        });
    }
    match kind {
        BLOCK_GRASS if open && severity >= parch_at(x, z) => {
            let dry = recoloured(block, BLOCK_DRY_TURF);
            let mut out = Vec::new();
            let over = world.block(x, y + 1, z)?;
            if block_kind(over) == BLOCK_TALL_GRASS {
                out.push(set((x, y + 1, z), BLOCK_DRY_GRASS));
            } else if over != BLOCK_AIR && !can_grow_on(over, dry) {
                // Whatever grows here cannot stand on dry turf: the turf
                // under it keeps its green, which is the plant's shade.
                return None;
            }
            out.push(set((x, y, z), dry));
            Some(out)
        }
        BLOCK_DRY_TURF if severity < CRACKS && biome(x, z) != Some(Biome::Savanna) => {
            let greens = if weather.is_wet() { GREENS_IN_RAIN } else { GREENS };
            if chance >= greens {
                return None;
            }
            let green = recoloured(block, BLOCK_GRASS);
            let mut out = Vec::new();
            let over = world.block(x, y + 1, z)?;
            if block_kind(over) == BLOCK_DRY_GRASS {
                out.push(set((x, y + 1, z), BLOCK_TALL_GRASS));
            } else if over != BLOCK_AIR && !can_grow_on(over, green) {
                return None;
            }
            out.push(set((x, y, z), green));
            Some(out)
        }
        _ if block == BLOCK_DIRT && open && severity >= CRACKS => Some(vec![set((x, y, z), BLOCK_CRACKED_EARTH)]),
        BLOCK_CRACKED_EARTH if severity < CRACKS => {
            let greens = if weather.is_wet() { GREENS_IN_RAIN } else { GREENS };
            (chance < greens).then(|| vec![set((x, y, z), BLOCK_DIRT)])
        }
        _ => None,
    }
}

/// Does this cell of water lose an eighth to the sun on this look?
///
/// **The other side of the rain** (`water::Rainfall`), and kept to the same
/// small terms, because water here is finite and does not run by itself:
/// nothing refills a pond but the sky, so whatever the sun takes is gone
/// until it rains -- which in a drought it does not.
///
/// * **Under open sky, in a drought proper**, and more the worse it is.
/// * **Only water one cell deep** -- a puddle, a ditch, the shallows of a
///   stream -- **and only a small body of it**: fewer than [`SMALL_WATER`]
///   cells of water at its level in the five-by-five round it. A lake's
///   middle and the sea are never touched; their shallow margins are
///   touched only where they are a tongue of water and not an edge of the
///   sea. That is what "ручьи мелеют" is in a world whose water is
///   counted: the stream and the irrigation ditch go down, the lake does
///   not, and a channel dug two deep keeps its water where a shallow one
///   loses it -- which is the decision.
///
/// Rejected: evaporating any surface cell. The sea's surface is most of the
/// open water in the world, and an eighth taken off it is an edit the save
/// has to keep for ever, for a level nobody could see change.
pub fn evaporates(world: &dyn BlockWorld, (x, y, z): Cell, severity: f32, open: bool, chance: f32) -> bool {
    if !open || severity < DROUGHT || chance >= EVAPORATES * severity {
        return false;
    }
    if world.block(x, y - 1, z).is_none_or(is_liquid) {
        return false;
    }
    let mut water = 0;
    for dx in -2..=2 {
        for dz in -2..=2 {
            match world.block(x + dx, y, z + dz) {
                Some(b) if is_liquid(b) => water += 1,
                Some(_) => {}
                // Unloaded beside it: it may be the sea.
                None => return false,
            }
        }
    }
    water < SMALL_WATER
}

/// What stage of a drought this player is standing in, for the notices.
pub fn stage_here(world: &dyn BlockWorld, at: (f32, f32, f32)) -> drought::Stage {
    drought::Stage::of(world.drought(at.0.floor() as i32, at.1.floor() as i32, at.2.floor() as i32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::falling::tests::TestWorld;
    use primitive_shared::types::{BLOCK_STONE, BLOCK_WATER};

    fn meadow() -> TestWorld {
        let world = TestWorld::default();
        for x in -20..=20 {
            for z in -20..=20 {
                world.put(x, 9, z, BLOCK_STONE);
                world.put(x, 10, z, BLOCK_GRASS);
            }
        }
        world
    }

    fn passes(land: &mut DroughtLand, world: &TestWorld, weather: Weather, n: usize) {
        for _ in 0..n {
            land.pass(world, &[(0, 11, 0)], weather, |_, _| Some(Biome::Plains));
        }
    }

    #[test]
    fn a_drought_yellows_the_open_turf_and_the_rain_after_it_greens_it() {
        let world = meadow();
        world.put(0, 11, 0, BLOCK_TALL_GRASS);
        world.set_drought(1.0);
        let mut land = DroughtLand::seeded(3);
        passes(&mut land, &world, Weather::Clear, 400);
        let yellow = (-20..=20).flat_map(|x| (-20..=20).map(move |z| (x, z))).filter(|&(x, z)| world.get(x, 10, z) == BLOCK_DRY_TURF).count();
        assert!(yellow > 1200, "a full drought yellowed only {yellow} of 1681 columns");
        if world.get(0, 10, 0) == BLOCK_DRY_TURF {
            assert_eq!(world.get(0, 11, 0), BLOCK_DRY_GRASS, "the tuft stayed green on yellow turf");
        }
        world.set_drought(0.0);
        // Half a look in two greens in the rain; a thousand passes is each
        // column of this field looked at six or seven times.
        passes(&mut land, &world, Weather::Rain, 1000);
        let still = (-20..=20).flat_map(|x| (-20..=20).map(move |z| (x, z))).filter(|&(x, z)| world.get(x, 10, z) == BLOCK_DRY_TURF).count();
        assert!(still < yellow / 4, "the rain left {still} of {yellow} yellow");
    }

    #[test]
    fn the_savannas_own_dry_turf_never_greens() {
        let world = TestWorld::default();
        for x in -20..=20 {
            for z in -20..=20 {
                world.put(x, 10, z, BLOCK_DRY_TURF);
            }
        }
        let mut land = DroughtLand::seeded(4);
        for _ in 0..300 {
            land.pass(&world, &[(0, 11, 0)], Weather::Rain, |_, _| Some(Biome::Savanna));
        }
        assert!((-20..=20).all(|x| (-20..=20).all(|z| world.get(x, 10, z) == BLOCK_DRY_TURF)));
    }

    #[test]
    fn the_signs_crack_bare_earth_before_the_turf_goes() {
        let world = meadow();
        for x in -3..=3 {
            world.put(x, 10, 5, BLOCK_DIRT);
        }
        world.set_drought(CRACKS + 0.01);
        let mut land = DroughtLand::seeded(5);
        passes(&mut land, &world, Weather::Clear, 600);
        assert!((-3..=3).any(|x| world.get(x, 10, 5) == BLOCK_CRACKED_EARTH), "the path never cracked");
        // Barely past the signs: almost all the turf is still green.
        let yellow = (-20..=20).flat_map(|x| (-20..=20).map(move |z| (x, z))).filter(|&(x, z)| world.get(x, 10, z) == BLOCK_DRY_TURF).count();
        assert!(yellow < 100, "the first of the signs yellowed {yellow} columns");
    }

    #[test]
    fn a_shallow_ditch_dries_and_a_deep_one_does_not() {
        let world = meadow();
        // A ditch one deep at z = 0, and one two deep at z = 6, both a line
        // seven long.
        for x in -3..=3 {
            world.put(x, 10, 0, BLOCK_WATER);
            world.put(x, 10, 6, BLOCK_WATER);
            world.put(x, 9, 6, BLOCK_WATER);
            world.put(x, 8, 6, BLOCK_STONE);
        }
        world.set_drought(1.0);
        let shallow: u32 = (-3..=3).map(|x| u32::from(primitive_shared::fluid::depth(world.get(x, 10, 0)))).sum();
        let deep: u32 = (-3..=3).map(|x| u32::from(primitive_shared::fluid::depth(world.get(x, 10, 6)))).sum();
        let mut land = DroughtLand::seeded(6);
        // Looked at hard: every column of the small square every pass.
        for _ in 0..200 {
            for x in -3..=3 {
                for z in [0, 6] {
                    let _ = look(&world, (x, 11, z), Weather::Clear, 0.0, &|_, _| Some(Biome::Plains));
                }
            }
            land.pass(&world, &[], Weather::Clear, |_, _| None);
        }
        let shallow_after: u32 = (-3..=3).map(|x| u32::from(primitive_shared::fluid::depth(world.get(x, 10, 0)))).sum();
        let deep_after: u32 = (-3..=3).map(|x| u32::from(primitive_shared::fluid::depth(world.get(x, 10, 6)))).sum();
        assert!(shallow_after < shallow, "the shallow ditch kept all {shallow} eighths");
        assert_eq!(deep_after, deep, "the deep ditch lost water");
    }

    #[test]
    fn the_shade_keeps_its_green() {
        let world = meadow();
        for x in -2..=2 {
            for z in -2..=2 {
                world.put(x, 15, z, primitive_shared::types::BLOCK_PLANKS);
            }
        }
        world.set_drought(1.0);
        let mut land = DroughtLand::seeded(7);
        passes(&mut land, &world, Weather::Clear, 500);
        assert!((-2..=2).all(|x| (-2..=2).all(|z| world.get(x, 10, z) == BLOCK_GRASS)), "the turf under a roof yellowed");
    }

    #[test]
    fn the_same_knolls_go_first_every_time() {
        for x in -50..50 {
            for z in -50..50 {
                let at = parch_at(x, z);
                assert_eq!(at, parch_at(x, z));
                assert!((CRACKS..=DROUGHT).contains(&at));
            }
        }
    }
}
