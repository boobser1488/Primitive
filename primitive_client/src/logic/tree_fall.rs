//! **Felled trees in the air**: the client's half of `fall` -- the pieces
//! drawn turning over, the logs the server lays held back until the picture
//! has them down, and the picture let go on the frame the chunk mesh draws
//! them.
//!
//! ## The handover
//!
//! Three things have to happen on one frame for the trunk not to blink: the
//! fall is over (`fall::is_over`), the server's logs are in the world, and
//! the chunk mesh that draws them is the one on screen. The first is this
//! client's clock; the second arrives over the wire when the server's tick
//! comes; the third waits on the mesher, which is rationed
//! (`streaming_budget`) and lands a chunk a frame or more after its edit.
//! So:
//!
//! * a log that arrives **before** its picture is down is held
//!   ([`TreeFalls::hold`]) and written when it is ([`TreeFalls::release`]) --
//!   or the trunk would be on the ground and in the air at once;
//! * the picture **stays** in its last pose, which is exactly the logs
//!   (`fall::TreeFall::laid_pose`), until the mesh holding every log it laid
//!   is on screen ([`TreeFalls::step`]) -- or the trunk would be gone for the
//!   frames between the edit and the mesh.
//!
//! The chest's lid hands over between the frame and the mesh the same way
//! (`ChunkManager::note_meshed_lids`); this is the same idea for a tree.
//!
//! A fall whose logs never come -- a lane somebody built into while the tree
//! was in the air, its log dropped as timber at the stump (`lib::land_trees`)
//! -- is let go [`GIVE_UP_SECONDS`] after it lands.

use std::collections::HashMap;
use std::time::Instant;

use glam::{DVec3, Mat4, Vec3};
use primitive_shared::fall::{self, Pose, TreeFall};
use primitive_shared::lighting::LightMap;
use primitive_shared::protocol::BlockChange;
use primitive_shared::types::{BlockId, ChunkPos};

use crate::engine::mesh::Vertex;
use crate::engine::texture::FaceLayers;

/// How long after a fall is down its picture waits for logs that have not
/// come before it is let go.
pub const GIVE_UP_SECONDS: f32 = 2.0;

type Cell = (i32, i32, i32);

/// One tree in the air.
struct Falling {
    fall: TreeFall,
    started: Instant,
    /// Each piece's tint, worked out once when the fall began: the laid logs
    /// first, in `fall.laid`'s order, then `fall.falling`.
    tints: Vec<u32>,
    /// Logs the server wrote before the picture had them down.
    held: Vec<BlockChange>,
    /// Each laid cell that is in the world now, and the version of its chunk
    /// whose mesh draws it.
    landed: HashMap<Cell, (ChunkPos, u64)>,
    /// **Each piece's model, built once** -- the laid logs as the blocks they
    /// will be, then the rest as they stood -- in its own cell's space, on
    /// the first frame that draws it. A frame only moves them: the tree is
    /// one thing turning, and building a crown of two hundred leaves again on
    /// every frame would be the cost of two hundred blocks a frame.
    models: std::cell::RefCell<Vec<(Vec<Vertex>, Vec<u32>)>>,
}

impl Falling {
    fn seconds(&self, now: Instant) -> f32 {
        now.saturating_duration_since(self.started).as_secs_f32()
    }

    fn lays(&self, change: &BlockChange) -> bool {
        let cell = (change.global_x, change.global_y, change.global_z);
        self.fall.laid.iter().any(|&(at, block)| at == cell && block == change.block_id)
    }
}

/// Every tree this client is watching come down.
#[derive(Default)]
pub struct TreeFalls {
    falls: Vec<Falling>,
    #[cfg(test)]
    keeping: bool,
}

impl TreeFalls {
    pub fn is_empty(&self) -> bool {
        self.falls.is_empty()
    }

    /// A tree has begun to fall (`ServerMessage::TreeFall`). `tint` is what
    /// the world would tint a block at a cell (`mesh::tint_in_the_world`).
    pub fn start(&mut self, fall: TreeFall, now: Instant, tint: impl Fn(BlockId, Cell) -> u32) {
        let tints = fall.laid.iter().chain(fall.falling.iter()).map(|&(cell, block)| tint(block, cell)).collect();
        self.falls.push(Falling { fall, started: now, tints, held: Vec::new(), landed: HashMap::new(), models: Default::default() });
    }

    /// **Is this change a log of a tree still in the air?** Then it is kept
    /// here until the picture has it down, and the caller does not write it.
    pub fn hold(&mut self, change: &BlockChange, now: Instant) -> bool {
        #[cfg(test)]
        let keeping = self.keeping;
        #[cfg(not(test))]
        let keeping = false;
        for falling in &mut self.falls {
            if (keeping || !fall::is_over(falling.seconds(now))) && falling.lays(change) {
                falling.held.push(*change);
                return true;
            }
        }
        false
    }

    /// The trees in the air, as the server described them: for a scenario to
    /// check where they will lie.
    #[cfg(test)]
    pub fn falls(&self) -> impl Iterator<Item = &TreeFall> + '_ {
        self.falls.iter().map(|falling| &falling.fall)
    }

    /// Keep the held logs held, whatever the clock says: for a picture of the
    /// last frame of a fall with nothing under it yet (`scenario::slope_tests`).
    #[cfg(test)]
    pub fn keep_held(&mut self, keep: bool) {
        self.keeping = keep;
    }

    /// The held logs whose trees are down now, to be written.
    pub fn release(&mut self, now: Instant) -> Vec<BlockChange> {
        #[cfg(test)]
        if self.keeping {
            return Vec::new();
        }
        let mut out = Vec::new();
        for falling in &mut self.falls {
            if fall::is_over(falling.seconds(now)) {
                out.append(&mut falling.held);
            }
        }
        out
    }

    /// A change was written into the world, and `version` is its chunk's
    /// version with it: if it is a laid log, the picture of it may go once
    /// a mesh that new is on screen.
    pub fn note_written(&mut self, change: &BlockChange, version: u64) {
        let pos = ChunkPos::from_global(change.global_x, change.global_z).0;
        let cell = (change.global_x, change.global_y, change.global_z);
        for falling in &mut self.falls {
            if falling.lays(change) {
                falling.landed.insert(cell, (pos, version));
            }
        }
    }

    /// Lets go of every fall that is down and drawn by the world now, and
    /// says whether the moving geometry has to be built this frame: while
    /// anything is falling, and on the frame one is let go. `on_screen` is
    /// the version of a chunk's mesh that is drawn (`ChunkManager::mesh_on_screen`).
    pub fn step(&mut self, now: Instant, on_screen: impl Fn(ChunkPos) -> Option<u64>) -> bool {
        let any = !self.falls.is_empty();
        self.falls.retain(|falling| {
            let seconds = falling.seconds(now);
            if !fall::is_over(seconds) {
                return true;
            }
            if seconds > fall::FALL_SECONDS + GIVE_UP_SECONDS {
                return false;
            }
            let drawn = falling.fall.laid.iter().all(|&(cell, _)| {
                falling.landed.get(&cell).is_some_and(|&(pos, version)| on_screen(pos).is_some_and(|v| v >= version))
            });
            !drawn
        });
        any
    }

    /// Every piece of every tree in the air, as terrain vertices round
    /// `origin`, lit by the world where each piece is.
    #[allow(clippy::too_many_arguments)]
    pub fn build_into(
        &self,
        now: Instant,
        origin: Vec3,
        layers: &FaceLayers,
        light: &LightMap,
        vertices: &mut Vec<Vertex>,
        indices: &mut Vec<u32>,
    ) {
        for falling in &self.falls {
            let seconds = falling.seconds(now);
            let mut models = falling.models.borrow_mut();
            if models.is_empty() {
                let pieces = falling.fall.laid.iter().chain(falling.fall.falling.iter());
                for (&(cell, block), &tint) in pieces.zip(falling.tints.iter()) {
                    let mut model: (Vec<Vertex>, Vec<u32>) = (Vec::new(), Vec::new());
                    if !(crate::engine::mesh::has_carried_model(block)
                        && crate::engine::mesh::carried_model(block, layers, &mut model.0, &mut model.1))
                    {
                        crate::engine::mesh::block_cube_model(block, cell, layers, tint, &mut model.0, &mut model.1);
                    }
                    models.push(model);
                }
            }
            let laid = falling.fall.laid.iter().map(|&(cell, block)| (cell, block, falling.fall.laid_pose(cell, seconds)));
            let rest = falling.fall.falling.iter().map(|&(cell, block)| (cell, block, falling.fall.falling_pose(cell, seconds)));
            let over = fall::is_over(seconds);
            let logs = falling.fall.laid.len();
            for (k, ((_, _, pose), model)) in laid.chain(rest).zip(models.iter()).enumerate() {
                if pose.scale <= 0.0 {
                    continue;
                }
                let centre = DVec3::from_array(pose.centre);
                let first = vertices.len();
                crate::engine::mesh::place_carried(
                    &model.0,
                    &model.1,
                    transform(&pose, origin),
                    crate::logic::entities::sampled_light(centre, light),
                    vertices,
                    indices,
                );
                // **A log that is down wears its cell's shade** (`MOTTLED_BIT`),
                // as the mesher draws it: the per-block shade is a fact about
                // a cell, and a piece still moving would drag it across the
                // cells it passes -- so not before, and from then on the frame
                // and the mesh draw the same face.
                if over && k < logs {
                    for vertex in &mut vertices[first..] {
                        vertex.packed |= crate::engine::mesh::MOTTLED_BIT;
                    }
                }
            }
        }
    }
}

/// The pose as a matrix from a block's own cell space (0 to 1) to the frame
/// round `origin`: the cell's middle to the pose's centre, turned and scaled
/// about it. The centre is taken off the origin in `f64` first, so a tree
/// felled ten million blocks out is drawn where it is.
fn transform(pose: &Pose, origin: Vec3) -> Mat4 {
    let centre = (DVec3::from_array(pose.centre) - origin.as_dvec3()).as_vec3();
    let r = pose.rotation;
    let s = pose.scale as f32;
    let column = |c: usize| glam::Vec4::new(r[0][c] as f32 * s, r[1][c] as f32 * s, r[2][c] as f32 * s, 0.0);
    let turned = Mat4::from_cols(column(0), column(1), column(2), centre.extend(1.0));
    turned * Mat4::from_translation(Vec3::splat(-0.5))
}

#[cfg(test)]
#[path = "tree_fall_tests.rs"]
mod tests;
