//! **The mortar on this client**: where every mortar in the loaded world is,
//! how far along the pounding at each is, and the pestle's stroke as it is
//! drawn this frame.
//!
//! What is in a bowl is its block; how many strokes it has had is the
//! server's, told on each one (`ServerMessage::Pounded`). This keeps the last
//! thing heard about each bowl and the stroke it started, and eases the
//! pestle through it.
//!
//! ## The stroke, and why it never snaps
//!
//! A stroke is round the bowl and down, the way a pestle is worked: the foot
//! goes once round the hollow while the shaft stands up off the rim, and the
//! last third of it is the press -- down into what is in the bowl, which is
//! when the crumbs fly and the knock is heard (`PRESS_AT`). Every part of it
//! is weighted by `sin^2`, which is nought *and still* at both ends of the
//! stroke, so a stroke starts out of the rest pose and ends in it without a
//! jerk, and two strokes back to back pass through the rest pose at speed
//! nought between them rather than turning a corner. A stroke heard while
//! one is still going waits for it to end (`queued`) instead of starting
//! over from wherever the pestle is, which is where a snap would come from.
//!
//! ## The churn's dasher, in the same table
//!
//! A churn (`primitive_shared::churn`) is worked the way a mortar is: one
//! arm's rhythm on one cell, counted by the server, told on each stroke in
//! the same message. So its cells and its strokes are kept here beside the
//! pestles', and only the drawing and the noise differ by block
//! ([`is_worked`] says which blocks; `frame::scene` and [`step`] dispatch).
//! The dasher's stroke is straight down and up again ([`dasher_drop`]),
//! eased the pestle's way -- nought and still at both ends.
//!
//! Rejected: **a second table for the churn.** Its cells come and go with
//! the chunks as the mortars' do, its strokes queue as theirs do, and two
//! copies of that bookkeeping would be two places for a chunk forgotten in
//! one of them to leave a dasher standing in the air.
//!
//! Rejected: **a pestle that follows the click.** The server's word is what
//! moves it, for the player pounding as for anybody watching, so what is
//! seen is what was counted -- a click the server refused (too soon after
//! the last, `mortar::STROKE_FLOOR_SECONDS`) moves nothing. On the local
//! server that is the same frame; on a far one it is a round trip, which on
//! a thing that takes most of a second is not felt.

use std::collections::{BTreeSet, HashMap};

use primitive_shared::types::{BlockId, ChunkPos, CHUNK_SIZE_X, CHUNK_SIZE_Z};

use crate::engine::mesh::PestlePose;

/// How long one stroke of the pestle is drawn for: a little under the arm's
/// rhythm (`mortar::STROKE_SECONDS`), so one ends before the next is heard
/// and the pestle rests a moment between them.
pub const STROKE_DRAWN_SECONDS: f32 = primitive_shared::mortar::STROKE_SECONDS * 0.9;

/// Where in a stroke (0 to 1) the pestle presses down into the bowl: the
/// moment the crumbs fly and the knock is heard.
pub const PRESS_AT: f32 = 0.78;

/// How far the foot goes out from where it rests, round the bowl, in cells:
/// a texel. The round is to the west of where the end rests
/// (it rests by the east rim the shaft leans on), so the end, three across,
/// goes out into the middle of a hollow six across and never into a wall.
const ROUND: f32 = 1.0 / 16.0;
/// How high the pestle lifts on its way round, and how far it presses into
/// what is under it at the end, in cells.
const LIFT: f32 = 2.0 / 16.0;
const PRESS: f32 = 1.0 / 16.0;
/// How upright the shaft stands at the top of a stroke, in radians from
/// straight up -- from `PestlePose::REST`'s lean on the rim.
const WORKING_LEAN: f32 = -0.18;

/// One bowl's pounding as this client last heard it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pounding {
    /// Strokes counted, and wanted.
    pub done: u8,
    pub of: u8,
    /// Seconds into the stroke being drawn, if one is.
    pub stroke: Option<f32>,
    /// A stroke was heard while one was being drawn: it starts when that one
    /// ends.
    pub queued: bool,
}

impl Pounding {
    /// How far it is pounded, 0 to 1.
    pub fn ground(&self) -> f32 {
        if self.of == 0 {
            0.0
        } else {
            f32::from(self.done) / f32::from(self.of)
        }
    }
}

/// Is this a block worked by strokes -- a mortar or a churn -- whose cell
/// this table keeps?
pub fn is_worked(block: BlockId) -> bool {
    primitive_shared::mortar::is_mortar(block)
        || primitive_shared::churn::is_churn(block)
        || primitive_shared::grindstone::is_grindstone(block)
}

/// **Is a use held at `block` with `held` in the hand the work itself** --
/// the pestle at a bowl of raw handfuls, the dasher in a churn of milk --
/// rather than a click? The one question the hands (`frame::hands`), the
/// click (`interact::right_click_on_the_world`) and the glass's WORK button
/// all ask, so the three can never disagree about what holding does.
pub fn worked_by_holding(block: BlockId, held: Option<BlockId>, crouched: bool) -> bool {
    let pestle = held.is_none() && !crouched && primitive_shared::mortar::contents(block).is_some_and(|c| !c.ground);
    pestle
        || primitive_shared::churn::works_by_holding(block, held, crouched)
        || primitive_shared::spit::turns_by_holding(block, held, crouched)
        || primitive_shared::grindstone::turns_by_holding(block, held)
}

/// What keeps a count going across a change of the block: the same thing
/// being worked. A handful more in a bowl is the same bowl being pounded,
/// a milking more in a churn the same churning; paste, butter, an empty
/// cell or another thing in it is not.
fn work_of(block: BlockId) -> Option<(BlockId, usize)> {
    use primitive_shared::{churn, mortar};
    if let Some(c) = mortar::contents(block).filter(|c| !c.ground) {
        return Some((mortar::BLOCK_MORTAR_LOADED, c.grind));
    }
    churn::contents(block).filter(|c| c.stage == churn::Stage::Milk).map(|_| (churn::BLOCK_CHURN_FULL, 0))
}

/// Every mortar and churn in the loaded world, and the strokes at each.
#[derive(Default)]
pub struct Mortars {
    /// Found as a chunk comes in (`PackedChunk::cells_where`) and kept true by
    /// every edit that lands, for `ChunkManager::bodies`' reason: the frame
    /// draws each without walking the world for them.
    cells: BTreeSet<(i32, i32, i32)>,
    pounding: HashMap<(i32, i32, i32), Pounding>,
    /// **Every grindstone's wheel: its angle and how fast it turns**, in
    /// radians and turns a second. Kept apart from the strokes, which
    /// come and go, because a wheel let go coasts to a stop and then stands
    /// where it stopped -- a wheel snapped back to nought when its last
    /// stroke was forgotten would jump a part of a turn.
    spins: HashMap<(i32, i32, i32), (f32, f32)>,
}

/// How long a grindstone's wheel takes to come up to the crank's speed, or
/// down from it, in seconds: the time constant of its ease. A heavy stone
/// does not start or stop at once, and a quarter of a second is a wheel a
/// hand can see gather speed and run down.
pub const WHEEL_EASE_SECONDS: f32 = 0.35;

/// What a stroke threw this frame: the cell, and whether the press landed
/// this frame (crumbs and the knock).
pub type Pressed = (i32, i32, i32);

impl Mortars {
    /// A chunk came in: the mortars in it, found.
    pub fn found_in(&mut self, pos: ChunkPos, found: impl IntoIterator<Item = (i32, i32, i32)>) {
        self.forget(pos);
        self.cells.extend(found);
    }

    /// A chunk went: its mortars with it.
    pub fn forget(&mut self, pos: ChunkPos) {
        let (x0, z0) = (pos.x * CHUNK_SIZE_X as i32, pos.z * CHUNK_SIZE_Z as i32);
        let inside = |&(x, _, z): &(i32, i32, i32)| x >= x0 && x < x0 + CHUNK_SIZE_X as i32 && z >= z0 && z < z0 + CHUNK_SIZE_Z as i32;
        self.cells.retain(|c| !inside(c));
        self.pounding.retain(|c, _| !inside(c));
        self.spins.retain(|c, _| !inside(c));
    }

    /// A cell changed to `block`. A bowl emptied, ground or broken starts its
    /// count again: the strokes were for what was in it.
    pub fn changed(&mut self, cell: (i32, i32, i32), was: BlockId, block: BlockId) {
        if is_worked(block) {
            self.cells.insert(cell);
        } else {
            self.cells.remove(&cell);
            self.spins.remove(&cell);
        }
        // A handful more is the same bowl being worked, a milking more the
        // same churning; anything else is not (`work_of`).
        let same_work = work_of(block).is_some() && work_of(was) == work_of(block);
        if !same_work {
            if let Some(p) = self.pounding.get_mut(&cell) {
                // Let the stroke being drawn finish; the count is over.
                p.done = 0;
                p.of = 0;
                p.queued = false;
            }
        }
    }

    /// `ServerMessage::Pounded`: a stroke counted at `at`.
    pub fn heard(&mut self, at: (i32, i32, i32), done: u8, of: u8) {
        let p = self.pounding.entry(at).or_insert(Pounding { done, of, stroke: None, queued: false });
        p.done = done;
        p.of = of;
        if p.stroke.is_some() {
            p.queued = true;
        } else {
            p.stroke = Some(0.0);
        }
    }

    /// Every stroke `seconds` further on. Gives back the bowls whose pestle
    /// pressed down in that time -- where the crumbs and the knock go.
    pub fn advance(&mut self, seconds: f32) -> Vec<Pressed> {
        let mut pressed = Vec::new();
        let press = PRESS_AT * STROKE_DRAWN_SECONDS;
        for (&cell, p) in self.pounding.iter_mut() {
            let Some(t) = p.stroke else { continue };
            let next = t + seconds;
            if t < press && next >= press {
                pressed.push(cell);
            }
            p.stroke = if next < STROKE_DRAWN_SECONDS {
                Some(next)
            } else if p.queued {
                p.queued = false;
                Some(0.0)
            } else {
                None
            };
        }
        // A bowl at rest with no count is nothing to keep.
        self.pounding.retain(|_, p| p.stroke.is_some() || p.of > 0);
        // ...and every grindstone's wheel, eased toward a turn a stroke
        // while a stroke is being drawn and toward rest when none is.
        let ease = 1.0 - (-seconds / WHEEL_EASE_SECONDS).exp();
        for (&cell, p) in &self.pounding {
            if p.of == 0 && p.stroke.is_some() {
                self.spins.entry(cell).or_insert((0.0, 0.0));
            }
        }
        for (cell, (angle, speed)) in self.spins.iter_mut() {
            let driven = self.pounding.get(cell).is_some_and(|p| p.stroke.is_some());
            let target = if driven { 1.0 / primitive_shared::grindstone::TURN_SECONDS } else { 0.0 };
            *speed += (target - *speed) * ease;
            if *speed < 1e-3 && !driven {
                *speed = 0.0;
            }
            *angle = (*angle + *speed * seconds * std::f32::consts::TAU).rem_euclid(std::f32::consts::TAU);
        }
        pressed
    }

    /// The angle a grindstone's wheel stands at, in radians.
    pub fn spin_at(&self, cell: (i32, i32, i32)) -> f32 {
        self.spins.get(&cell).map_or(0.0, |&(angle, _)| angle)
    }

    /// How fast a grindstone's wheel turns, in turns a second.
    pub fn spin_speed(&self, cell: (i32, i32, i32)) -> f32 {
        self.spins.get(&cell).map_or(0.0, |&(_, speed)| speed)
    }

    /// Every mortar and churn, with how far it is worked (0 to 1) and how
    /// far through a stroke it is (0 to 1, or `None` at rest). What a
    /// stroke looks like is the block's: [`pestle_pose`], [`dasher_drop`].
    pub fn drawn(&self) -> impl Iterator<Item = ((i32, i32, i32), f32, Option<f32>)> + '_ {
        self.cells.iter().map(|&cell| {
            let p = self.pounding.get(&cell);
            let ground = p.map_or(0.0, Pounding::ground);
            (cell, ground, p.and_then(|p| p.stroke).map(|t| t / STROKE_DRAWN_SECONDS))
        })
    }

    /// Whether any pestle is moving: the frame redraws its moving geometry
    /// on every frame while one is (`dynamic_rebuild_due`).
    pub fn moving(&self) -> bool {
        self.pounding.values().any(|p| p.stroke.is_some()) || self.spins.values().any(|&(_, speed)| speed > 0.0)
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// How far the bowl at `cell` is pounded, 0 to 1, as last heard.
    pub fn drawn_at(&self, cell: (i32, i32, i32)) -> f32 {
        self.pounding.get(&cell).map_or(0.0, Pounding::ground)
    }
}

/// **Every pestle `dt` further on**, and for each that pressed down in that
/// time the crumbs out of its bowl and the knock of it.
///
/// **The knock is two sounds the game already has, played as one**: the
/// mason's stone on stone, pitched down for a stone as heavy as a pestle,
/// and under it what is being crushed -- the dull crunch of earth for leaves
/// and petals going to mush, gravel's grit for a rusty stone or charcoal
/// breaking. Sound is recordings now (`audio::recorded`), and a recording of
/// a mortar would be a third clip of the same two noises; what makes these
/// the mortar's is where and how they play, as the float's plop is the
/// hand's splash pitched up.
pub fn step(
    chunks: &mut crate::logic::chunk_manager::ChunkManager,
    dt: f32,
    particles: &mut crate::engine::particles::Particles,
    audio: &crate::audio::Audio,
) {
    use crate::audio::{Material, Sfx};
    if chunks.mortars.is_empty() {
        return;
    }
    for cell in chunks.mortars.advance(dt) {
        let Some(block) = chunks.block_at(cell.0, cell.1, cell.2) else { continue };
        if primitive_shared::churn::is_churn(block) {
            let worked = chunks.mortars.drawn_at(cell);
            churned(cell, block, worked, particles, audio);
            continue;
        }
        if primitive_shared::grindstone::is_grindstone(block) {
            ground_on(cell, block, particles, audio);
            continue;
        }
        let Some(c) = primitive_shared::mortar::contents(block) else {
            // An empty bowl struck: stone on stone and nothing else.
            audio.play_at_block(Sfx::WorkMason, cell, 0.45, 0.8);
            continue;
        };
        let grind = primitive_shared::mortar::GRINDS[c.grind];
        let ground = chunks.mortars.drawn_at(cell);
        // Bits of the leaf early on and of the paste late: what is on top.
        let flying = if ground < 0.5 && !c.ground { grind.raw } else { grind.paste };
        let middle = glam::DVec3::new(f64::from(cell.0) + 0.5, f64::from(cell.1) + 0.3, f64::from(cell.2) + 0.5);
        particles.crumbs(middle, flying);
        audio.play_at_block(Sfx::WorkMason, cell, 0.4, 0.78);
        let crushed = match primitive_shared::types::block_kind(grind.raw) {
            primitive_shared::types::BLOCK_RUSTY_STONE | primitive_shared::types::BLOCK_COAL => Material::Gravel,
            _ => Material::Dirt,
        };
        audio.play_at_block(Sfx::Crumble(crushed), cell, 0.3, 1.25);
    }
}

/// **What moves at a worked cell, drawn**: the pestle and the bowl's
/// contents at a mortar, the dasher and the milk at a churn. The one
/// dispatch the frame and the scenario's camera both call, so the two can
/// never draw a churn differently.
#[allow(clippy::too_many_arguments)]
pub fn draw_moving(
    at: [f32; 3],
    block: BlockId,
    (worked, phase, spin): (f32, Option<f32>, f32),
    layers: &crate::engine::texture::FaceLayers,
    light: u8,
    vertices: &mut Vec<crate::engine::mesh::Vertex>,
    indices: &mut Vec<u32>,
) {
    if primitive_shared::grindstone::is_grindstone(block) {
        crate::engine::mesh::grindstone_moving(at, spin, layers, light, vertices, indices);
    } else if primitive_shared::churn::is_churn(block) {
        crate::engine::mesh::churn_moving(at, block, worked, dasher_drop(phase), layers, light, vertices, indices);
    } else {
        crate::engine::mesh::mortar_moving(at, block, worked, pestle_pose(phase), layers, light, vertices, indices);
    }
}

/// **The dasher at the bottom of its stroke**: milk thrown up out of the
/// churn's mouth, and the sound of it.
///
/// **The slosh is the wade's drag through water and a wooden knock, played
/// as one**, for the mortar's reason (sound is recordings,
/// `audio::recorded`): a leg pushed through shallow water is a body of
/// liquid shoved by something flat, which is what a dasher is, pitched up
/// for a tub a knee high; and under it the dull knock of the dasher's cross
/// meeting the floor of the tub. As the butter comes the slosh goes lower
/// and the knock softer -- the milk thickening round the cross is what a
/// churner listens for.
fn churned(
    cell: (i32, i32, i32),
    block: BlockId,
    worked: f32,
    particles: &mut crate::engine::particles::Particles,
    audio: &crate::audio::Audio,
) {
    use crate::audio::{Impact, Material, Sfx};
    let mouth = glam::DVec3::new(f64::from(cell.0) + 0.5, f64::from(cell.1) + 0.8, f64::from(cell.2) + 0.5);
    // Drops of what is in it -- the full churn's top is the milk -- and
    // flecks of the butter as it gathers.
    let thrown = if worked > 0.6 { primitive_shared::churn::BLOCK_BUTTER } else { block };
    particles.crumbs(mouth, thrown);
    audio.play_at_block(Sfx::Wade, cell, 0.5, 1.35 - 0.2 * worked);
    audio.play_at_block(Sfx::Material(Impact::Step, Material::Wood), cell, 0.25 * (1.0 - 0.5 * worked), 0.8 - 0.15 * worked);
}

/// **An edge held to the grindstone on a turn of the crank**: sparks off the
/// wheel where the edge meets it, and the scrape.
///
/// **The scrape is the potter's wheel's hum under gravel's grit, pitched
/// up**, and on a wet stone the wade's drag over it, quiet -- the hiss of
/// the water the wheel carries up -- for the mortar's reason (sound is
/// recordings, `audio::recorded`). A dry stone is louder and brighter, which
/// is the warning a grinder hears before the steel goes blue.
fn ground_on(
    cell: (i32, i32, i32),
    block: BlockId,
    particles: &mut crate::engine::particles::Particles,
    audio: &crate::audio::Audio,
) {
    use crate::audio::{Material, Sfx};
    let wet = primitive_shared::grindstone::water(block) > 0;
    // Where an edge meets the wheel: its north face, a little over the
    // axle, the side a grinder stands at (`mesh::grindstone_moving`). The
    // rim there runs down and toward the grinder.
    let at = glam::DVec3::new(f64::from(cell.0) + 0.5, f64::from(cell.1) + 11.0 / 16.0, f64::from(cell.2) + 3.0 / 16.0);
    particles.sparks(at, glam::Vec3::new(0.0, -0.45, -1.0).normalize(), wet);
    audio.play_at_block(Sfx::WorkWheel, cell, 0.35, 1.4);
    audio.play_at_block(Sfx::Crumble(Material::Gravel), cell, if wet { 0.18 } else { 0.32 }, if wet { 1.6 } else { 1.9 });
    if wet {
        audio.play_at_block(Sfx::Wade, cell, 0.15, 1.7);
    }
}

/// How far the dasher goes down on a stroke, in cells: most of the tub.
pub const DASHER_TRAVEL: f32 = 7.0 / 16.0;

/// **How far down the dasher is `phase` of the way through a stroke** (0
/// to 1), in cells below where it rests: down to the churn's floor and up
/// again, `sin^2`-eased so it leaves rest and comes back to it at speed
/// nought, and two strokes in a row pass through the top without a corner.
pub fn dasher_drop(phase: Option<f32>) -> f32 {
    let Some(p) = phase else { return 0.0 };
    DASHER_TRAVEL * (std::f32::consts::PI * p.clamp(0.0, 1.0)).sin().powi(2)
}

/// **The pestle `phase` of the way through a stroke** (0 to 1), or at rest.
/// See the module note for the shape of it and why it eases.
pub fn pestle_pose(phase: Option<f32>) -> PestlePose {
    let Some(phase) = phase else {
        return PestlePose::REST;
    };
    let p = phase.clamp(0.0, 1.0);
    // Nought and still at both ends.
    let ease = (std::f32::consts::PI * p).sin().powi(2);
    // Once round the bowl.
    let round = std::f32::consts::TAU * p;
    // Up on the way round, down into the bowl at the press, and back.
    let lift = if p < PRESS_AT {
        LIFT * (std::f32::consts::PI * p / PRESS_AT).sin()
    } else {
        -PRESS * (std::f32::consts::PI * (p - PRESS_AT) / (1.0 - PRESS_AT)).sin()
    };
    PestlePose {
        offset: [ROUND * ease * round.cos() - ROUND * ease, lift * ease.sqrt(), ROUND * ease * round.sin()],
        lean: PestlePose::REST.lean + (WORKING_LEAN - PestlePose::REST.lean) * ease,
    }
}

#[cfg(test)]
#[path = "mortar_tests.rs"]
mod tests;
