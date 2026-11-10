//! **The spit on this client**: where every spit in the loaded world is,
//! how far each side of the piece on it is roasted as last heard, and the
//! turn the piece is drawn at this frame.
//!
//! Which piece is on a spit and which side is down are its block
//! (`primitive_shared::spit`); how far each side is roasted is the server's,
//! told once a second and on every turn (`ServerMessage::Roasting`). This
//! keeps both and eases the piece round to the side the block says is down.
//!
//! ## The turn, and why it never snaps
//!
//! A turn is a block change: the side down goes from one to the next in a
//! frame. Drawn as it is, the roast would jump a quarter round. So the
//! angle drawn is a **spring** on the angle the block says ([`TURN_STIFFNESS`],
//! critically damped): it leaves rest at speed nought, comes to the new
//! side in about the arm's rhythm, and stops there without overshooting --
//! the way a pole turned a notch by hand goes round, and a pole turned on
//! a steady hold goes round steadily, each quarter starting before the last
//! has quite stopped.
//!
//! Rejected: **the angle as a stroke's phase, as the pestle's is.** A turn
//! is not a stroke anybody hears -- it is the block -- and a spit turned by
//! a player out of sight of this one must come round the same way when the
//! chunk is next drawn: the spring needs nothing but the block.

use std::collections::{BTreeSet, HashMap};

use primitive_shared::types::{BlockId, ChunkPos, CHUNK_SIZE_X, CHUNK_SIZE_Z};

type Cell = (i32, i32, i32);

/// How stiff the spring the drawn angle hangs on is, per second squared:
/// critically damped at this, it settles a quarter turn in about two
/// thirds of a second -- a little under the arm's rhythm
/// (`spit::TURN_SECONDS`), so a held button turns it steadily.
pub const TURN_STIFFNESS: f32 = 140.0;

/// How often a drop of fat falls off a piece over a lit fire, on average,
/// in seconds.
const DRIP_EVERY_SECONDS: f32 = 0.7;

#[derive(Debug, Clone, Copy, Default)]
struct Shown {
    /// Quarters round, continuous; the block's side down is the integer it
    /// settles on.
    angle: f32,
    /// Quarters a second.
    speed: f32,
}

/// Every spit in the loaded world, and the roast on each.
#[derive(Default)]
pub struct Spits {
    cells: BTreeSet<Cell>,
    sides: HashMap<Cell, [u8; 4]>,
    shown: HashMap<Cell, Shown>,
    /// Spits turned since the last step: where the creak of the pole goes.
    turned: Vec<Cell>,
    /// A cheap generator for when the fat drips: nothing about it is
    /// anybody's state.
    seed: u32,
}

impl Spits {
    /// A chunk came in: the spits in it, found.
    pub fn found_in(&mut self, pos: ChunkPos, found: impl IntoIterator<Item = Cell>) {
        self.forget(pos);
        self.cells.extend(found);
    }

    /// A chunk went: its spits with it.
    pub fn forget(&mut self, pos: ChunkPos) {
        let (x0, z0) = (pos.x * CHUNK_SIZE_X as i32, pos.z * CHUNK_SIZE_Z as i32);
        let inside = |&(x, _, z): &Cell| x >= x0 && x < x0 + CHUNK_SIZE_X as i32 && z >= z0 && z < z0 + CHUNK_SIZE_Z as i32;
        self.cells.retain(|c| !inside(c));
        self.sides.retain(|c, _| !inside(c));
        self.shown.retain(|c, _| !inside(c));
    }

    /// A cell changed from `was` to `block`.
    pub fn changed(&mut self, cell: Cell, was: BlockId, block: BlockId) {
        use primitive_shared::spit;
        if spit::is_spit(block) {
            self.cells.insert(cell);
        } else {
            self.cells.remove(&cell);
        }
        // A piece off, or a new one on: what was heard was about the old.
        if spit::piece(block).is_none() || spit::piece(was).is_none() {
            self.sides.remove(&cell);
            self.shown.remove(&cell);
            if spit::piece(block).is_some() {
                self.shown.insert(cell, Shown { angle: f32::from(spit::facing(block)), speed: 0.0 });
            }
        } else if spit::facing(block) != spit::facing(was) {
            self.turned.push(cell);
        }
    }

    /// `ServerMessage::Roasting`: how far each side at `at` is.
    pub fn heard(&mut self, at: Cell, sides: [u8; 4]) {
        self.sides.insert(at, sides);
    }

    /// Every turning a frame on, toward the side its block says is down.
    pub fn advance(&mut self, dt: f32, facing_of: impl Fn(Cell) -> Option<u8>) {
        let damping = 2.0 * TURN_STIFFNESS.sqrt();
        for &cell in &self.cells {
            let Some(facing) = facing_of(cell) else { continue };
            let shown = self.shown.entry(cell).or_insert(Shown { angle: f32::from(facing), speed: 0.0 });
            // Always forward: the pole is only ever turned one way, so the
            // way to the next side is the short way forward round.
            let mut gap = (f32::from(facing) - shown.angle).rem_euclid(4.0);
            if gap > 3.0 {
                gap -= 4.0;
            }
            // In small steps, so a long frame cannot fling the spring.
            let mut left = dt.min(0.25);
            while left > 0.0 {
                let h = left.min(1.0 / 120.0);
                let pull = TURN_STIFFNESS * gap - damping * shown.speed;
                shown.speed += pull * h;
                let moved = shown.speed * h;
                shown.angle += moved;
                gap -= moved;
                left -= h;
            }
            shown.angle = shown.angle.rem_euclid(4.0);
        }
    }

    /// Whether any piece is still coming round: the frame redraws its moving
    /// geometry every frame while one is (`dynamic_rebuild_due`).
    pub fn moving(&self, facing_of: impl Fn(Cell) -> Option<u8>) -> bool {
        self.shown.iter().any(|(&cell, s)| {
            let Some(facing) = facing_of(cell) else { return false };
            let gap = (f32::from(facing) - s.angle).rem_euclid(4.0);
            s.speed.abs() > 1e-3 || (gap > 1e-3 && gap < 4.0 - 1e-3)
        })
    }

    /// Every spit, with how far each side is roasted (in 255ths of the
    /// char, as heard) and the angle its piece is drawn at, in radians.
    pub fn drawn(&self) -> impl Iterator<Item = (Cell, [u8; 4], f32)> + '_ {
        self.cells.iter().map(|&cell| {
            let sides = self.sides.get(&cell).copied().unwrap_or([0; 4]);
            let angle = self.shown.get(&cell).map_or(0.0, |s| s.angle) * std::f32::consts::FRAC_PI_2;
            (cell, sides, angle)
        })
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    fn roll(&mut self) -> f32 {
        // xorshift: the drips' timing, nothing more.
        let mut x = self.seed.wrapping_add(0x9E37_79B9);
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }
}

/// **Every spit `dt` further on**: the piece comes round toward its side,
/// a pole that was turned creaks, and a piece over a lit fire drips fat
/// into it -- a drop falling, a spark up where it lands, and the sizzle.
///
/// **The sizzle is the fire's own crackle, pitched up and quiet**, for the
/// mortar's reason (sound is recordings, `audio::recorded`): fat on embers
/// is a fire's crackle at a smaller scale, the spit adds the fat. The creak
/// is wood on wood, the pole turning in its fork.
pub fn step(
    chunks: &mut crate::logic::chunk_manager::ChunkManager,
    dt: f32,
    particles: &mut crate::engine::particles::Particles,
    audio: &crate::audio::Audio,
) {
    use crate::audio::{Impact, Material, Sfx};
    use primitive_shared::spit;
    if chunks.spits.is_empty() {
        return;
    }
    let facing = |chunks: &crate::logic::chunk_manager::ChunkManager, (x, y, z): Cell| {
        chunks.block_at(x, y, z).filter(|&b| spit::piece(b).is_some()).map(spit::facing)
    };
    {
        let view: &crate::logic::chunk_manager::ChunkManager = chunks;
        let facings: HashMap<Cell, u8> =
            view.spits.cells.iter().filter_map(|&c| facing(view, c).map(|f| (c, f))).collect();
        chunks.spits.advance(dt, |c| facings.get(&c).copied());
    }
    for cell in std::mem::take(&mut chunks.spits.turned) {
        audio.play_at_block(Sfx::Material(Impact::Step, Material::Wood), cell, 0.22, 1.3);
    }
    let cells: Vec<Cell> = chunks.spits.cells.iter().copied().collect();
    for cell in cells {
        let Some(block) = chunks.block_at(cell.0, cell.1, cell.2) else { continue };
        if spit::piece(block).is_none() {
            continue;
        }
        let under = chunks.block_at(cell.0, cell.1 - 1, cell.2).unwrap_or(primitive_shared::types::BLOCK_AIR);
        let heat = spit::heat_of(under);
        if heat <= 0.0 {
            continue;
        }
        // A drop on average every `DRIP_EVERY_SECONDS`, more over a hotter
        // fire.
        if chunks.spits.roll() > dt * heat / DRIP_EVERY_SECONDS {
            continue;
        }
        let along = chunks.spits.roll() * 0.4 - 0.2;
        let drop_at = glam::DVec3::new(f64::from(cell.0) + 0.5 + f64::from(along), f64::from(cell.1) + 0.42, f64::from(cell.2) + 0.5);
        particles.drip(drop_at, primitive_shared::types::BLOCK_FAT);
        particles.ember((drop_at - glam::DVec3::Y * 0.55).as_vec3());
        audio.play_at_block(Sfx::FireCrackle, cell, 0.3, 1.7);
    }
}

#[cfg(test)]
#[path = "spit_tests.rs"]
mod tests;
