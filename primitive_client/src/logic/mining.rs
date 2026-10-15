//! Breaking a block takes time, and you can see it happening.
//!
//! ## The state
//!
//! Holding the button accumulates progress against the targeted block's
//! hardness. Looking away, or letting go, throws that progress away --
//! there is deliberately no memory of a half-mined block, because a
//! player who returns to one and finds it half done cannot tell that
//! from a bug.
//!
//! ## The animation
//!
//! Two overlays, drawn by two different pipelines, because they are two
//! different kinds of thing:
//!
//! * **The selection outline** is flat untextured geometry -- four thin
//!   bars around each face -- and rides with the other players on the
//!   actor pipeline.
//! * **The cracks** are `break.0.png` .. `break.4.png` laid over the
//!   block's own texture: one quad per face, sampling the same texture
//!   array the terrain does, blended by the transparent pipeline (which
//!   tests depth without writing it, so the overlay sits on the surface
//!   instead of fighting it).
//!
//! Cracks used to be geometry too -- a star of dark bars per face. It
//! needed no art, and it looked like a star of dark bars. A texture is
//! what makes damage read as damage, and it costs nothing here: the
//! stages are five more layers in an array that already has a hundred,
//! so there is no second sampler, no second bind group and no shader of
//! their own.

use std::time::Instant;

use primitive_shared::types::{break_seconds_with, BlockId};

use crate::net::remote_players::ActorVertex;
use crate::ui::lang::Msg;

/// Half-thickness of the selection outline.
const OUTLINE_THICKNESS: f32 = 0.012;
/// How far the selection outline floats off the block's surface.
///
/// Without it the outline and the block face are exactly coplanar and
/// z-fight; with too much it visibly detaches at a shallow angle. A few
/// thousandths of a block is comfortably inside a texel.
///
/// **Only the outline.** The cracks used to be lifted by this too, and
/// that is what "the damage sits on a cushion of air" was: a few
/// thousandths of a block is nothing seen head-on and a visible gap seen
/// along the face, because the further the surface recedes the more
/// screen distance those same thousandths cover. They are drawn exactly
/// on the face now and win the depth test by a bias in the pipeline
/// instead -- which moves the *comparison* rather than the geometry, so
/// there is nothing left to see a gap in. See `crack_pipeline`.
const SURFACE_OFFSET: f32 = 0.004;

const OUTLINE_COLOR: [f32; 3] = [0.03, 0.03, 0.04];

/// How long a block takes to settle after the server says it is there.
///
/// **Short on purpose.** A builder places a row of blocks as fast as
/// they can tap, and an animation that outlasts the next placement
/// stacks into a flicker across the whole wall. A sixth of a second is
/// long enough to be seen and gone before the hand has moved.
const SETTLE: std::time::Duration = std::time::Duration::from_millis(160);

/// How far outside its cell the outline starts before it draws in.
///
/// A tenth of a block. Larger reads as an explosion where a block was
/// laid; smaller is not an animation, it is a flicker. It shrinks to
/// the cell rather than growing out of it because what happened is a
/// thing arriving in a place, not a thing bursting out of one.
const SETTLE_OVERSHOOT: f32 = 0.1;

/// The colour it settles in: the outline's own, lightened.
///
/// Not white. A white flash on a dark wall at night is the brightest
/// thing on the screen for a sixth of a second, and a player laying a
/// hundred blocks would be looking at a strobe.
const SETTLE_COLOR: [f32; 3] = [0.62, 0.60, 0.54];

/// A box as its (min, max) corners, in world space.
type Corners = ([f32; 3], [f32; 3]);

/// Progress against one block.
#[derive(Default)]
pub struct Mining {
    /// The cell being mined, and what is in it.
    target: Option<((i32, i32, i32), BlockId)>,
    /// 0..1.
    progress: f32,
    /// The cell that has just been laid, what went in it, and when the
    /// server said so. See `note_placed`.
    settling: Option<((i32, i32, i32), BlockId, Instant)>,
    /// A cell this player has asked for and the server has not answered
    /// yet. See `await_placement`.
    awaiting: Option<((i32, i32, i32), BlockId)>,
    /// A cairn this player piled that the server has just agreed to, and
    /// that has not yet been asked a name. See `take_piled_cairn`.
    piled_cairn: Option<(i32, i32, i32)>,
    /// The box the outline and the cracks go on, and the cell it was fitted
    /// to, when the world round the target decides it. See `fit_outline`.
    outline: Option<((i32, i32, i32), Corners)>,
    /// Whether the dig under way lifts the thing whole (`garden::uproots`),
    /// and whether the caller wants the next one to. See `set_careful`.
    careful: bool,
    careful_wanted: bool,
    /// A careful dig just started, not yet told to the server.
    uproot_begun: Option<(i32, i32, i32)>,
    /// Whether the last dig to finish was a careful one.
    finished_carefully: bool,
    /// The turf this hold of the button has mown. See `update`.
    mown_this_hold: Vec<(i32, i32, i32)>,
    /// The last refusal said, and when: see `refuse`.
    refusal_said: Option<(Msg, Instant)>,
}

/// How long the same refusal waits before it is said again, in seconds:
/// a hold of the button against a trunk says it once, and so does a
/// second and a third click, but a player who has gone away and come back
/// to the same tree with the same axe is told again.
pub const REFUSAL_REPEAT_SECS: f32 = 6.0;

/// **Why the thing in the hand cannot take this apart**, if the reason is
/// the tool's: the tier the block needs and the tool it is gated by.
///
/// The swing used to say nothing at all. A block the tool cannot finish is
/// not aimed at for mining (`frame::hands`), so the bar never starts and the
/// cracks never appear -- rather than filling and achieving nothing, which is
/// right -- and nothing said why. A player with a lashed stone axe at a
/// standing tree saw a swing that did not land, and the one thing that
/// fells it, the wedged axe (`blocks::Tier::Stone`'s note), was nowhere on
/// the screen.
///
/// `None` for what nothing breaks (water, bedrock) and for what the tool can
/// break: those are not refusals.
pub fn why_it_will_not_break(block: BlockId, held: Option<BlockId>) -> Option<Msg> {
    use primitive_shared::blocks::{definition, Tier, Work};
    let def = definition(block);
    def.hardness?;
    if break_seconds_with(block, held).is_some() {
        return None;
    }
    let tier = primitive_shared::types::tool_tier_against(block, held);
    if tier >= def.needs {
        return None;
    }
    Some(match (def.work, def.needs) {
        (Work::Wood, Tier::Flint) if primitive_shared::wood::is_tree_wood(block) => Msg::TreeNeedsWedgedAxe,
        (Work::Stone, Tier::Stone) => Msg::RockNeedsPick,
        (Work::Stone, Tier::Flint) => Msg::RockNeedsWedgedPick,
        (Work::Stone, Tier::Copper) => Msg::RockNeedsCopperPick,
        (Work::Stone, Tier::Bronze) => Msg::RockNeedsBronzePick,
        _ => Msg::NeedsBetterTool,
    })
}

/// How many cells one hold of the button remembers mowing: a sweep across a
/// meadow longer than this forgets its first cells, which by then are far
/// behind the player. A bound, so a button held for an hour is not a list
/// that grows for an hour.
const MOWN_REMEMBERED: usize = 64;

/// The box a mow is drawn on: the grass standing on the turf, from a
/// sixteenth into its top to a tuft's height over it -- the tuft's own aim
/// box (`geometry::block_target_box`) on the turf's real top, a lip's
/// included. `None` for anything that is not unmown turf.
///
/// **The grass, not the cube.** The swing that mows is aimed at the turf --
/// the blades are the mesher's and no ray stops at them -- and the outline
/// and the cracks went round the whole block of earth, which is exactly what
/// they look like when the earth is coming out. A player could not tell the
/// cut from the dig until the dig was done, and the hold went on into it.
fn mow_box(cell: (i32, i32, i32), block: BlockId) -> Option<Corners> {
    primitive_shared::garden::mown(block)?;
    let top = cell.1 as f32 + primitive_shared::dig::left(block);
    let (mut lo, mut hi) =
        primitive_shared::geometry::block_target_box(primitive_shared::types::BLOCK_TALL_GRASS, cell.0, cell.1 + 1, cell.2)?;
    let sink = cell.1 as f32 + 1.0 - top;
    lo[1] = top - 1.0 / 16.0;
    hi[1] -= sink;
    Some((lo, hi))
}

impl Mining {
    pub fn new() -> Self {
        Self::default()
    }

    /// A refusal to say, if `why` has not been said in the last
    /// `REFUSAL_REPEAT_SECS` -- or something else has been since. Asked every
    /// frame the button is held at a block the tool cannot finish; answers
    /// once.
    pub fn refuse(&mut self, why: Msg, now: Instant) -> Option<Msg> {
        let fresh = self
            .refusal_said
            .is_none_or(|(said, at)| said != why || now.duration_since(at).as_secs_f32() > REFUSAL_REPEAT_SECS);
        if fresh {
            self.refusal_said = Some((why, now));
            Some(why)
        } else {
            None
        }
    }

    /// What the player is currently aimed at, if anything.
    pub fn target(&self) -> Option<(i32, i32, i32)> {
        self.target.map(|(cell, _)| cell)
    }

    pub fn progress(&self) -> f32 {
        self.progress
    }

    /// Fits the outline and the cracks to the target as it stands in the
    /// world, once a frame after `update`.
    ///
    /// **A leaning palm is outlined where it leans.** The box the overlay
    /// used to draw is `geometry::block_target_box`, which sees one block and
    /// no world, and a piece of palm seen that way is an upright post over
    /// the middle of its cell -- a box of cracks beside the bark the player
    /// is hitting. `boxed` is the question asked with the world in reach
    /// (`geometry::block_box_for_aim_near`); anything it answers `None` for
    /// keeps the old box.
    pub fn fit_outline(&mut self, boxed: impl Fn((i32, i32, i32), BlockId) -> Option<Corners>) {
        self.outline = self.target.and_then(|(cell, block)| Some((cell, mow_box(cell, block).or_else(|| boxed(cell, block))?)));
    }

    /// The box the outline and the cracks are drawn on.
    fn target_box(&self, cell: (i32, i32, i32), block: BlockId) -> Option<Corners> {
        match self.outline {
            Some((fitted, boxed)) if fitted == cell => Some(boxed),
            _ => mow_box(cell, block).or_else(|| primitive_shared::geometry::block_target_box(block, cell.0, cell.1, cell.2)),
        }
    }

    /// Throws away any progress. Used when the world changes underneath
    /// the player -- a confirmed break, a respawn, opening the menu.
    pub fn reset(&mut self) {
        self.target = None;
        self.progress = 0.0;
    }

    /// Advances mining by one frame.
    ///
    /// `aim` is what the ray hit this frame, `holding` whether the break
    /// button is down, and `tool` whatever is in the selected slot.
    /// Returns the cell to break once it is finished, exactly once.
    ///
    /// The tool is passed in rather than remembered because it can
    /// change mid-swing -- a player may spin the wheel onto a pick with
    /// the button held -- and the honest answer is that the block being
    /// worked on gets easier from that frame on, which is what happens
    /// if the number is re-read every frame.
    pub fn update(
        &mut self,
        aim: Option<((i32, i32, i32), BlockId)>,
        holding: bool,
        dt: f32,
        tool: Option<BlockId>,
        quality: primitive_shared::quality::Quality,
    ) -> Option<(i32, i32, i32)> {
        // **One hold of the button cuts the grass and stops.** The mow is
        // the first swing at a turf and the sod the second (`dig::next_bite`),
        // and a held button used to roll from one straight into the other: a
        // quarter second of cracks, a second and a half more, and the grass
        // went the way it always had -- with the earth under it. That is
        // what "трава не ломается" was the second time, the mow being there
        // all along and lost inside the hold. So a turf this hold has mown is
        // not a target again until the button comes up; the sod is a second
        // press, which is what the design always said it was. A sweep of the
        // held button across a meadow mows every cell it passes and lifts
        // none -- the scythe, which is what a player sweeping a meadow wants.
        //
        // Rejected: a pause after the mow before the dig may start. It is the
        // same roll into the sod, later, and a player holding the button to
        // "break the grass" holds it for as long as the grass has not
        // obviously gone -- which is longer than any pause worth having.
        if !holding {
            self.mown_this_hold.clear();
        }
        // Water, air, and anything this tool cannot get into, is not a
        // target at all, however long you hold the button on it.
        let minable = aim
            .filter(|(_, block)| break_seconds_with(*block, tool).is_some())
            .filter(|(cell, _)| !self.mown_this_hold.contains(cell));
        if !holding || minable.is_none() {
            self.reset();
            return None;
        }

        // Aiming somewhere new starts over -- but still makes this
        // frame's progress, so holding the button never wastes the frame
        // the aim settled on.
        // ...and so does letting go of the sprint key half way through a
        // careful dig, or taking hold of it half way through a plain one:
        // the two are different digs with different ends, and a bar that
        // carried over would finish one as the other.
        if minable != self.target || self.careful != self.careful_wanted {
            self.target = minable;
            self.progress = 0.0;
            self.careful = self.careful_wanted;
            if self.careful {
                self.uproot_begun = minable.map(|(cell, _)| cell);
            }
        }

        // `?` would do, and would read as "this is a lookup". It is
        // not: the lines above have already advanced the timer, and the
        // early return is a decision rather than a missing value.
        #[allow(clippy::question_mark)]
        let Some((cell, block)) = self.target else {
            return None;
        };
        // **One swing, not one block.** A rock or a soil comes away a
        // quarter at a time now (`dig::swing_seconds`), so the bar fills
        // four times for one block and each filling sends one slice. The
        // total is the same second-count it always was, which is what
        // keeps a copper pick worth exactly what it was worth -- and the
        // arithmetic is in `dig` rather than here, because the server
        // bills the stamina off the same number.
        //
        // The target changes id with every slice, so the `minable !=
        // self.target` test above resets the bar for the next one by
        // itself: there is no per-slice state in this struct at all.
        #[allow(clippy::question_mark)]
        let Some(seconds) = primitive_shared::dig::swing_seconds_made(block, tool, quality) else {
            return None;
        };
        // **A careful dig is the same swing, `UPROOT_FACTOR` times over**
        // (`garden`): the time the server holds the finish to, from the start
        // it was told (`logic::garden::uproot` there).
        let seconds = if self.careful { seconds * primitive_shared::garden::UPROOT_FACTOR } else { seconds };

        self.progress += dt / seconds.max(0.01);
        if self.progress < 1.0 {
            return None;
        }
        // Finished. Clear immediately so a held button does not send a
        // second break for the same cell before the server answers.
        self.finished_carefully = self.careful;
        if !self.careful && primitive_shared::garden::mown(block).is_some() {
            if self.mown_this_hold.len() >= MOWN_REMEMBERED {
                self.mown_this_hold.remove(0);
            }
            self.mown_this_hold.push(cell);
        }
        self.reset();
        Some(cell)
    }

    /// Whether the next swing is a careful one: the sprint key held at a
    /// plant that can be dug up whole, or a pot with a plant in it
    /// (`garden::uproots`). Said every frame before [`Mining::update`], by
    /// the caller that can see the cell over the target -- a pot is dug up
    /// whole only with something growing in it.
    pub fn set_careful(&mut self, careful: bool) {
        self.careful_wanted = careful;
    }

    /// The cell a careful dig has just started on, once: what the server is
    /// told so it can hold the finish to the time (`ClientMessage::Uproot`).
    pub fn take_uproot_begun(&mut self) -> Option<(i32, i32, i32)> {
        self.uproot_begun.take()
    }

    /// Whether the dig [`Mining::update`] last finished was a careful one,
    /// and so is sent as an `Uproot` and not as a break.
    pub fn finished_carefully(&self) -> bool {
        self.finished_carefully
    }

    /// Which stage of cracks the damage has reached, if any.
    ///
    /// Discrete rather than a smooth fade: stages read as damage
    /// accumulating, where a texture fading in reads as the block being
    /// shaded. The last stage holds until the block gives.
    pub fn break_stage(&self) -> Option<usize> {
        self.target?;
        if self.progress <= 0.0 {
            return None;
        }
        let stage = (self.progress * crate::engine::texture::BREAK_STAGES as f32) as usize;
        Some(stage.min(crate::engine::texture::BREAK_STAGES - 1))
    }

    /// Appends the selection outline to an actor mesh.
    ///
    /// Does nothing when there is no target, so the caller can call it
    /// unconditionally.
    /// Notes that a cell has just become a block, so it can be drawn
    /// settling into place.
    ///
    /// **Told by the server, not by the click.** This client does not
    /// predict edits at all -- see the comment on `try_place_block`:
    /// the world changes when a `BlockUpdate` says it has, which is
    /// what keeps the view honest when the anti-cheat refuses one. An
    /// animation started on the tap would play just as happily for a
    /// block that was never placed, and the one time it lied would be
    /// the one time the player needed to know.
    ///
    /// Only one cell is remembered. A builder laying a row is placing
    /// them faster than the animation lasts, and a queue of them would
    /// draw a wall of pulsing outlines -- which is the opposite of
    /// "should not get in the way of building".
    pub fn note_placed(&mut self, cell: (i32, i32, i32), block: BlockId, at: Instant) {
        self.settling = Some((cell, block, at));
    }

    /// Remembers a cell this player has asked for.
    ///
    /// One, and the newest wins. A builder tapping down a row has the
    /// previous request answered before they finish the next, and a
    /// queue would only matter on a link slow enough that the animation
    /// is the least of it.
    pub fn await_placement(&mut self, cell: (i32, i32, i32), block: BlockId) {
        self.awaiting = Some((cell, block));
    }

    /// Starts the settle if this change is the one that was asked for.
    ///
    /// **Matched rather than assumed, and that is the whole of why this
    /// is not hung on the click.** The world changes for many reasons:
    /// water spreads, fire climbs, crops grow, sand falls, another
    /// player builds across the valley. Animating every cell that
    /// becomes a block would make a flowing river strobe. Animating the
    /// cell *this* player asked for, at the moment the server agrees,
    /// says the one thing worth saying -- "that went where you put it"
    /// -- and says nothing at all when the server refuses.
    /// `at` is handed in rather than read, for the same reason
    /// `build_settle_into` takes one: an animation a sixth of a second
    /// long whose start nobody can name is an animation nobody can
    /// write a test about.
    pub fn confirm_placement(
        &mut self,
        change: &primitive_shared::protocol::BlockChange,
        at: Instant,
    ) {
        let Some((cell, block)) = self.awaiting else {
            return;
        };
        if cell == (change.global_x, change.global_y, change.global_z)
            && block == change.block_id
        {
            self.awaiting = None;
            self.note_placed(cell, block, at);
            // **Asked when the server agrees, not on the tap**, for the
            // settle's reason above: a name typed for a cairn the anticheat
            // refused would be a mark on the map of a heap that is not
            // there.
            if primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_CAIRN {
                self.piled_cairn = Some(cell);
            }
        }
    }

    /// The cairn this player has just piled, once: the frame opens the box
    /// that asks its name (`Chat::open_naming`).
    pub fn take_piled_cairn(&mut self) -> Option<(i32, i32, i32)> {
        self.piled_cairn.take()
    }

    /// How far along the settle is, 0..1, or `None` when there is
    /// nothing settling.
    fn settle_progress(&self, now: Instant) -> Option<f32> {
        let (_, _, at) = self.settling?;
        let elapsed = now.saturating_duration_since(at);
        if elapsed >= SETTLE {
            return None;
        }
        Some(elapsed.as_secs_f32() / SETTLE.as_secs_f32())
    }

    pub fn build_overlay_into(
        &self,
        origin: glam::Vec3,
        vertices: &mut Vec<ActorVertex>,
        indices: &mut Vec<u32>,
    ) {
        self.build_settle_into(origin, Instant::now(), vertices, indices);
        let Some((cell, block)) = self.target else {
            return;
        };
        // The box the ray actually stopped at, not the cell it is in.
        // A metre cube drawn around a blade of grass is a box around
        // mostly nothing, and it lies about what a click will hit.
        let Some((min, max)) = self.target_box(cell, block) else {
            return;
        };
        let size = [max[0] - min[0], max[1] - min[1], max[2] - min[2]];
        let min = [min[0] - origin.x, min[1] - origin.y, min[2] - origin.z];

        for face in 0..6 {
            outline_face(min, size, face, vertices, indices);
        }
    }

    /// Appends the crack overlay: the block's six faces, each covered by
    /// the `break.N.png` for the current stage.
    ///
    /// Separate from the outline because it is drawn by a different
    /// pipeline -- these are textured, blended quads that ride with the
    /// terrain shader, and the outline is flat untextured geometry.
    /// `layer` is the texture array layer for the stage; the caller
    /// looks it up, so this module needs nothing from the GPU.
    pub fn build_break_mesh_into(
        &self,
        origin: glam::Vec3,
        layer: u32,
        // The pictures' table, for the one shape that is read out of a
        // picture: a stone's thickness (`engine::relief`). The cracks have to
        // lie on the stone the mesher drew, and that stone is whatever
        // picture was loaded -- a resource pack's pebble included.
        layers: &crate::engine::texture::FaceLayers,
        // How far the lid of the chest under the crosshair is up, if the
        // frame is drawing it up (`ChunkManager::open_lids`). See
        // `model_faces` for why the cracks have to know.
        lid: Option<f32>,
        vertices: &mut Vec<crate::engine::mesh::Vertex>,
        indices: &mut Vec<u32>,
    ) {
        let Some((cell, block)) = self.target else {
            return;
        };
        if self.break_stage().is_none() {
            return;
        }
        // **A flat thing cracks where it lies**, lowered onto a lip under it
        // as the mesher draws it (`types::rest_drop`). The fitted box already
        // knows how far, having been asked with the world round it
        // (`fit_outline`), and a flat box starts at the floor it lies on.
        // ...and a plant, which is drawn on the real top of its ground
        // (`types::stand_drop`) and fitted by the same aim.
        // ...and a body, on the lip it lies on (`types::rests_on_its_ground`).
        let drop = if primitive_shared::types::is_flat(block)
            || primitive_shared::types::is_cross(block)
            || primitive_shared::types::is_corpse(block)
        {
            self.target_box(cell, block).map_or(0.0, |(min, _)| (cell.1 as f32 - min[1]).max(0.0))
        } else {
            0.0
        };
        let at = [
            cell.0 as f32 - origin.x,
            cell.1 as f32 - origin.y - drop,
            cell.2 as f32 - origin.z,
        ];

        // **Cracks go on the shape, not around it.**
        //
        // Everything used to get the six faces of its target box, which
        // is right for a cube and wrong for the two things that are not
        // one. A tuft of grass is two crossed planes inside a cell it
        // very nearly fills, so its box is nearly a whole block: hitting
        // a blade drew a metre cube of cracks standing in the air around
        // it. A stone lying on the ground is a quad two centimetres
        // thick, so its box is a wafer, and the four side faces of that
        // wafer were the crack texture squashed into eight hundredths of
        // its height -- a smear along the ground.
        //
        // Both now take the same corners the mesher drew them with. See
        // `mesh::cross_planes` and `mesh::flat_quad`.
        // **A carcass cracks along the animal, not along its table row.**
        // The row is a slab three eighths high -- what the collider
        // stands on -- but what is drawn is the animal lying on its side
        // (`animal_model::build_fallen`). Cracks drawn on the row's box
        // lay *under* the model as a pale plate in the block's table
        // picture, and a player who hit a boar saw a light square appear
        // beneath it; so the cracks are drawn on the model's own quads,
        // from the same pose and the same yaw the mesher used.
        //
        // **One crack across the whole body, cut and not squeezed** -- the
        // furniture's rule below (`cracks_on_model_face`). Each quad used to
        // get the whole crack picture corner to corner, so a carcass of forty
        // boxes broke out in forty cracks at once, one on every hoof and ear
        // and a full-size one down each flank: "трещины на каждой части".
        // Cut by where each face is, the picture lies across the animal at
        // the scale it has on a block, one blow's damage on one body.
        if let Some(species) = primitive_shared::animals::Species::of_carcass(block) {
            let mut quads = Vec::new();
            crate::logic::animal_model::fallen_quads(
                species,
                primitive_shared::animals::butchering_stage(block),
                glam::Vec3::new(at[0] + 0.5, at[1], at[2] + 0.5),
                crate::logic::animal_model::lying_yaw(block, cell.0, cell.1, cell.2),
                &mut quads,
            );
            for quad in quads {
                cracks_on_model_face(quad.map(|corner| (corner, [0.0; 2])), layer, vertices, indices);
            }
            return;
        }

        // ...and a dead player the same way, for the same reason: a body
        // is the figure lying on its side (`player_model::build_fallen`)
        // and its table row is the low slab underneath it. Not left to
        // `model_faces` below, which asks the *mesher* for a model's
        // quads: what a body is drawn with depends on the cell it lies
        // in, through the yaw hash, and that is an argument the mesher's
        // per-block builders do not take.
        // A body cracks on the figure that fell, lying the way its block
        // says (`corpse`), where it is drawn and walked into.
        if primitive_shared::corpse::lies_along(block) {
            let lie = primitive_shared::corpse::lie_of(block);
            let feet = primitive_shared::corpse::lie_feet(lie);
            let mut quads = Vec::new();
            crate::logic::player_model::dead_body_quads(
                glam::Vec3::new(at[0] + feet[0], at[1] + feet[1], at[2] + feet[2]),
                primitive_shared::corpse::lie_yaw(lie),
                &mut quads,
            );
            for quad in quads {
                cracks_on_model_face(quad.map(|corner| (corner, [0.0; 2])), layer, vertices, indices);
            }
            return;
        }
        if let Some(stage) = crate::logic::player_model::Dead::of(block) {
            let mut quads = Vec::new();
            crate::logic::player_model::fallen_quads(
                stage,
                glam::Vec3::new(at[0] + 0.5, at[1], at[2] + 0.5),
                crate::logic::animal_model::carcass_yaw(cell.0, cell.1, cell.2),
                &mut quads,
            );
            for quad in quads {
                cracks_on_model_face(quad.map(|corner| (corner, [0.0; 2])), layer, vertices, indices);
            }
            return;
        }

        // **A mow cracks the grass, not the earth** (`mow_box`): on the two
        // planes a tuft would stand in on this turf's top, as a tuft being
        // pulled cracks -- the one picture a player already reads as "the
        // grass is being cut".
        if !self.careful && primitive_shared::garden::mown(block).is_some() {
            let top = [at[0], at[1] + primitive_shared::dig::left(block), at[2]];
            for plane in crate::engine::mesh::cross_planes(
                [cell.0, cell.1 + 1, cell.2],
                top,
                primitive_shared::types::BLOCK_TALL_GRASS,
            ) {
                cracks_on_quad(plane, layer, vertices, indices);
            }
            return;
        }
        if primitive_shared::types::is_cross(block) {
            for plane in crate::engine::mesh::cross_planes([cell.0, cell.1, cell.2], at, block) {
                // Once, not once per winding. A plane has no outside and
                // the pass does not cull, so the quad is drawn from
                // either side already -- the second copy was the same
                // triangles in the same place.
                //
                // Harmless while the cracks were blended over the block
                // and merely wasteful. Not harmless now that they
                // multiply: two copies multiply twice, and a tuft of
                // grass came out squared -- markedly darker than every
                // other block at the same damage.
                cracks_on_quad(plane, layer, vertices, indices);
            }
            return;
        }
        // **A stone cracks on its own surface**, top and sides, and not on
        // the flat square it used to be. The exact surface rather than the
        // drawn one: the drawn one leans on the cut-out to hide spans standing
        // in the air, and a crack discards nothing -- it would have darkened
        // the grass beside the stone. See `engine::relief`.
        //
        // **At the picture's scale, not the block's**: the whole crack
        // picture across the stone's picture, as the flat quad had it. Cut by
        // position like a model's part (`cracks_on_model_face`), a stone a
        // quarter of a block across would show a corner of the pattern, and
        // for most stones that corner holds no crack until the last stage.
        if let Some(relief) = layers.relief(block) {
            use crate::engine::relief::Relief;
            let inset = primitive_shared::types::flat_inset(block);
            let turn = Relief::turn_of([cell.0, cell.1, cell.2]);
            // Full brightness, for the reason `cracks_on_face` gives.
            let light = crate::engine::mesh::pack_light(15, 0, 3, 0);
            for facet in &relief.exact {
                let (corners, _) = Relief::placed(facet, at, inset, turn);
                let base = vertices.len() as u32;
                for (corner, uv) in corners.into_iter().zip(facet.uv) {
                    vertices.push(crate::engine::mesh::Vertex::new(corner, [0.0, 0.0], layer, light).with_fine_uv(uv));
                }
                indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
            return;
        }
        if primitive_shared::types::is_flat(block) {
            cracks_on_quad(
                crate::engine::mesh::flat_quad(at, block),
                layer,
                vertices,
                indices,
            );
            return;
        }

        // **A model cracks on its parts.** A table, a bed, a stool, a jug, a
        // barrel are boxes -- boards, legs, a blanket -- and they used to get
        // the cracks of the one box their row is aimed at. The pipeline
        // multiplies and tests depth against what is drawn, so on the parts
        // that box was *cut*: a leg two sixteenths wide showed a sliver of
        // the pattern, a board's edge a strip, and a small part never showed
        // the damage getting worse at all. Asked to choose between cutting
        // the pattern to the part and squeezing it onto it, the player chose
        // squeezing -- so each face ran the crack picture corner to corner.
        //
        // **And then asked for the opposite** ("не сжимай текстуру удаления
        // а обрезай ее"), having seen it: a crack pattern squeezed onto a
        // leg is sixteen texels of damage in two, a smear of dark lines at
        // eight times the density of the same damage on the seat beside it,
        // and the cracks stopped reading as one blow landing on one object.
        // So the crack is cut from its picture exactly as the wood under it
        // is (`cracks_on_model_face`): a thin part shows a sliver of the
        // pattern, and the sliver is at the same scale as everywhere else.
        // The cost the first choice was made to avoid is real and accepted:
        // a part too small to hold a crack shows the damage late.
        if let Some(faces) = model_faces(block, cell, at, lid) {
            for face in faces {
                cracks_on_model_face(face, layer, vertices, indices);
            }
            return;
        }

        let Some((min, max)) = self.target_box(cell, block) else {
            return;
        };
        let size = [max[0] - min[0], max[1] - min[1], max[2] - min[2]];
        // Where the box sits in its own cell, for the crop.
        let within = [min[0] - cell.0 as f32, min[1] - cell.1 as f32, min[2] - cell.2 as f32];
        let min = [min[0] - origin.x, min[1] - origin.y, min[2] - origin.z];
        for face in 0..6 {
            cracks_on_face(min, size, within, face, layer, vertices, indices);
        }
    }
}

/// One face of a model as the mesher drew it: four corners, each with the
/// place in the block's picture it wears.
type ModelFace = [([f32; 3], [f32; 2]); 4];

/// The faces the mesher draws for `block` at `at`, if it draws it as boxes
/// rather than as a cube, a cross or a flat quad -- and `None` otherwise.
///
/// **The mesher's own functions, called again**, for `cross_planes`'s
/// reason: cracks drawn on a copy of a model's shape drift from the model
/// the first time either is edited. Two things the mesher knows are not
/// known here, and neither moves a face a player can see: whether a bed has
/// its other half beside it (the seam it leaves open is inside the bed), and
/// the light, which the crack does not use.
///
/// The picture table is the empty one, because a crack wants the corners
/// and not the pictures: every layer answers zero, and the geometry of no
/// model depends on which layer it wears. Branches are not here: which way
/// a piece reaches is read off its neighbours, which only the mesher has.
///
/// **A chest with its lid up is drawn in two pieces, and cracked in the same
/// two.** The frame draws an open lid itself and the chunk mesh leaves it out
/// (`mesh::Hinged`); asked for the whole chest, this drew the cracks on the
/// lid *shut* -- a lid of cracks lying across the open mouth of the box, over
/// the things the player was looking at inside it. `lid` is the swing the
/// frame is drawing, and the body and the lid come from the same two calls it
/// makes.
fn model_faces(block: BlockId, cell: (i32, i32, i32), at: [f32; 3], lid: Option<f32>) -> Option<Vec<ModelFace>> {
    use crate::engine::mesh;
    use primitive_shared::types as t;
    static LAYERS: std::sync::OnceLock<crate::engine::texture::FaceLayers> = std::sync::OnceLock::new();
    let layers = LAYERS.get_or_init(crate::engine::texture::FaceLayers::empty_for_test);
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    let kind = t::block_kind(block);
    if matches!(kind, t::BLOCK_DRYING_RACK | t::BLOCK_HIDE_FRAME) {
        mesh::rack_block(at, block, mesh::RackColumns::Lone, layers, 0xFF, &mut vertices, &mut indices);
    } else if kind == t::BLOCK_JUG {
        mesh::jug_block(at, block, layers, 0xFF, &mut vertices, &mut indices);
    } else if t::is_barrel(block) {
        mesh::barrel_block(at, block, layers, 0xFF, &mut vertices, &mut indices);
    } else if kind == t::BLOCK_BRACKET_FUNGUS {
        mesh::bracket_block(at, block, layers, 0xFF, &mut vertices, &mut indices);
    } else if primitive_shared::dripstone::is_dripstone(block) {
        mesh::dripstone_block(at, block, layers, 0xFF, &mut vertices, &mut indices);
    } else if kind == t::BLOCK_CACTUS {
        // A prickly pear cracks on its pads, which stand the way its cell
        // turns them (`opuntia::turn_of`) -- the cell is the world's.
        mesh::opuntia_block(at, block, cell, (true, false, None), layers, 0xFF, &mut vertices, &mut indices);
    } else if matches!(kind, t::BLOCK_NEST | t::BLOCK_NEST_EGGS) {
        mesh::nest_block(at, block, layers, 0xFF, &mut vertices, &mut indices);
    } else if kind == t::BLOCK_OSTRICH_NEST {
        mesh::ostrich_nest_block(at, block, layers, 0xFF, &mut vertices, &mut indices);
    } else if kind == t::BLOCK_CAIRN {
        mesh::cairn_block(at, block, layers, 0xFF, &mut vertices, &mut indices);
    } else if let Some(species) = t::species_in_bones(block) {
        crate::logic::animal_model::build_bones(
            species,
            glam::Vec3::new(at[0] + 0.5, at[1], at[2] + 0.5),
            crate::logic::animal_model::lying_yaw(block, cell.0, cell.1, cell.2),
            layers,
            (15, 0),
            &mut vertices,
            &mut indices,
        );
    } else if let (true, Some(angle)) = (kind == t::BLOCK_CHEST, lid) {
        mesh::furniture_block_hinged(at, block, false, mesh::Hinged::Bodied, layers, 0xFF, &mut vertices, &mut indices);
        mesh::chest_lid_block(at, block, angle, layers, 0xFF, &mut vertices, &mut indices);
    } else if primitive_shared::lean_to::is_lean_to(block) {
        // A cell of a lean-to cracks as the box round the thatch it holds:
        // its model is the whole hut, drawn by one cell, and cracks over all
        // fifteen for a blow at one would be a hut breaking where it was not
        // hit.
        return None;
    } else if mesh::is_furniture(block) {
        mesh::furniture_block(at, block, false, layers, 0xFF, &mut vertices, &mut indices);
    } else {
        return None;
    }
    // Every model is written as quads of four corners and six indices. A
    // model that ever is not falls back to the aimed box rather than
    // pairing corners from two different faces.
    if vertices.len() % 4 != 0 || indices.len() != vertices.len() / 4 * 6 {
        return None;
    }
    Some(
        vertices
            .chunks_exact(4)
            .map(|q| [0, 1, 2, 3].map(|n| (q[n].position, q[n].uv())))
            .collect(),
    )
}

/// Cracks over one face of a model, cut from the crack picture by where the
/// face lies in space rather than by the picture it wears.
///
/// **Not the face's own picture coordinates**, though that was the first
/// try: a model's wood is not always cut -- a table top ten sixteenths
/// across wears the whole plank picture -- so cracks following the wood
/// were squeezed wherever the wood was. Read off position instead, the
/// crack is at one scale on every part: the face is measured in blocks
/// along its two widest axes, from the whole block below its lowest corner,
/// exactly as `cracks_on_face` does for a box. See the note in
/// `build_break_mesh_into` for why it used to be stretched instead.
fn cracks_on_model_face(face: ModelFace, layer: u32, vertices: &mut Vec<crate::engine::mesh::Vertex>, indices: &mut Vec<u32>) {
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for (corner, _) in face {
        for axis in 0..3 {
            lo[axis] = lo[axis].min(corner[axis]);
            hi[axis] = hi[axis].max(corner[axis]);
        }
    }
    // The axis the face spans least is the one it faces along; the other
    // two carry the picture, with the vertical one running down the image.
    let facing = (0..3)
        .min_by(|&a, &b| (hi[a] - lo[a]).total_cmp(&(hi[b] - lo[b])))
        .unwrap_or(1);
    let (across, up) = match facing {
        0 => (2, 1),
        2 => (0, 1),
        _ => (0, 2),
    };
    let from = [lo[across].floor(), lo[up].floor()];
    let base = vertices.len() as u32;
    // Full brightness, for the reason `cracks_on_face` gives.
    let light = crate::engine::mesh::pack_light(15, 0, 3, 0);
    // Up the world is up the picture on a wall; on a floor either way reads
    // the same.
    let mut uvs = face.map(|(corner, _)| {
        let v = corner[up] - from[1];
        [corner[across] - from[0], if up == 1 { 1.0 - v } else { v }]
    });
    // **A wall that rises out of the cell its foot is in** -- a carcass's
    // flank, which is the only model face here that does -- turned the top of
    // the picture below nought, where a fine coordinate is clamped and the
    // crack smeared. Lifted by whole pictures, which the picture repeats over,
    // so it is the same crack in the same place.
    let low = uvs.iter().map(|uv| uv[1]).fold(f32::MAX, f32::min);
    if low < -0.01 {
        let lift = (-low).ceil();
        for uv in &mut uvs {
            uv[1] += lift;
        }
    }
    for ((corner, _), uv) in face.into_iter().zip(uvs) {
        // Fine, not whole cells: `Vertex::new` rounds a coordinate to a
        // count of pictures, which turned every part back into the whole
        // picture corner to corner.
        vertices.push(crate::engine::mesh::Vertex::new(corner, [0.0, 0.0], layer, light).with_fine_uv(uv));
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// One face's plane: where its (0,0) corner sits and the two in-plane
/// axes, chosen so `u × v` is the outward normal.
///
/// That handedness is not cosmetic. The actor pipeline culls back faces,
/// so a quad wound the wrong way is invisible -- and with six faces to
/// get right, deriving the winding from a consistent basis is the only
/// way to avoid three of them silently disappearing.
fn face_basis(face: usize) -> ([f32; 3], [f32; 3], [f32; 3], [f32; 3]) {
    match face {
        // origin, u, v, normal
        0 => ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        1 => ([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]),
        2 => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        3 => ([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]),
        4 => ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        _ => ([0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
    }
}

/// Emits one rectangle lying in a block face's plane.
///
/// `corners` are in face-local (u, v) coordinates running 0..1 across the
/// face, listed counter-clockwise as seen from outside.
fn push_face_quad(
    origin: [f32; 3],
    size: [f32; 3],
    face: usize,
    corners: [(f32, f32); 4],
    color: [f32; 3],
    vertices: &mut Vec<ActorVertex>,
    indices: &mut Vec<u32>,
) {
    let (face_origin, u, v, normal) = face_basis(face);
    let base = vertices.len() as u32;
    for (cu, cv) in corners {
        // The unit cube the basis describes, scaled onto the block's
        // own box. An outline that always drew a full cell would frame
        // the empty air above a layer of snow and around a blade of
        // grass, and it would lie about what a click is going to hit.
        let local = [
            face_origin[0] + u[0] * cu + v[0] * cv,
            face_origin[1] + u[1] * cu + v[1] * cv,
            face_origin[2] + u[2] * cu + v[2] * cv,
        ];
        // Flat: an outline and its cracks carry no picture, and the
        // actor pipeline reads that off the texture coordinate. See
        // `ActorVertex::flat`.
        vertices.push(ActorVertex::flat(
            [
                origin[0] + local[0] * size[0] + normal[0] * SURFACE_OFFSET,
                origin[1] + local[1] * size[1] + normal[1] * SURFACE_OFFSET,
                origin[2] + local[2] * size[2] + normal[2] * SURFACE_OFFSET,
            ],
            color,
            normal,
        ));
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// A frame of four thin bars around the edge of one face.
fn outline_face(
    origin: [f32; 3],
    size: [f32; 3],
    face: usize,
    vertices: &mut Vec<ActorVertex>,
    indices: &mut Vec<u32>,
) {
    let t = OUTLINE_THICKNESS;
    let edges = [
        [(0.0, 0.0), (1.0, 0.0), (1.0, t), (0.0, t)],
        [(0.0, 1.0 - t), (1.0, 1.0 - t), (1.0, 1.0), (0.0, 1.0)],
        [(0.0, t), (t, t), (t, 1.0 - t), (0.0, 1.0 - t)],
        [(1.0 - t, t), (1.0, t), (1.0, 1.0 - t), (1.0 - t, 1.0 - t)],
    ];
    for edge in edges {
        push_face_quad(origin, size, face, edge, OUTLINE_COLOR, vertices, indices);
    }
}

/// The same four edges in a colour of the caller's choosing.
///
/// Split out rather than adding a parameter to `outline_face`, because
/// the crosshair's box is one colour by definition and the settle is
/// the only thing that fades.
fn outline_face_in(
    origin: [f32; 3],
    size: [f32; 3],
    face: usize,
    colour: [f32; 3],
    vertices: &mut Vec<ActorVertex>,
    indices: &mut Vec<u32>,
) {
    let t = OUTLINE_THICKNESS;
    let edges = [
        [(0.0, 0.0), (1.0, 0.0), (1.0, t), (0.0, t)],
        [(0.0, 1.0 - t), (1.0, 1.0 - t), (1.0, 1.0), (0.0, 1.0)],
        [(0.0, t), (t, t), (t, 1.0 - t), (0.0, 1.0 - t)],
        [(1.0 - t, t), (1.0, t), (1.0, 1.0 - t), (1.0 - t, 1.0 - t)],
    ];
    for edge in edges {
        push_face_quad(origin, size, face, edge, colour, vertices, indices);
    }
}

impl Mining {
    /// Draws the block that has just been laid, shrinking into its cell.
    ///
    /// Separate from `build_overlay_into` so a test can hand it a clock
    /// rather than reading one: an animation whose only witness is a
    /// person watching for a sixth of a second is an animation nobody
    /// can check twice.
    fn build_settle_into(
        &self,
        origin: glam::Vec3,
        now: Instant,
        vertices: &mut Vec<ActorVertex>,
        indices: &mut Vec<u32>,
    ) {
        let Some(t) = self.settle_progress(now) else {
            return;
        };
        let Some((cell, block, _)) = self.settling else {
            return;
        };
        let Some((min, max)) =
            primitive_shared::geometry::block_target_box(block, cell.0, cell.1, cell.2)
        else {
            return;
        };
        // Eased so most of the travel is in the first half: a linear
        // shrink reads as a box sliding, and this has to read as a
        // thing coming to rest.
        let out = SETTLE_OVERSHOOT * (1.0 - t) * (1.0 - t);
        let size = [
            max[0] - min[0] + out * 2.0,
            max[1] - min[1] + out * 2.0,
            max[2] - min[2] + out * 2.0,
        ];
        let min = [
            min[0] - out - origin.x,
            min[1] - out - origin.y,
            min[2] - out - origin.z,
        ];
        // Fades as it closes, so the last frame of it is already gone
        // rather than snapping off.
        let fade = 1.0 - t;
        let colour = [
            SETTLE_COLOR[0] * fade,
            SETTLE_COLOR[1] * fade,
            SETTLE_COLOR[2] * fade,
        ];
        for face in 0..6 {
            outline_face_in(min, size, face, colour, vertices, indices);
        }
    }
}

/// One face's worth of crack texture, laid over the block.
/// Cracks over four corners given outright, in the order the mesher
/// emitted them, with the texture stretched across.
///
/// The counterpart of `cracks_on_face` for the shapes that are not
/// boxes -- see `build_break_mesh_into`. Exactly on the corners it is
/// given: the pipeline's depth bias is what keeps the quad in front of
/// what it lies on, so there is no offset to get wrong here.
fn cracks_on_quad(
    corners: [[f32; 3]; 4],
    layer: u32,
    vertices: &mut Vec<crate::engine::mesh::Vertex>,
    indices: &mut Vec<u32>,
) {
    let base = vertices.len() as u32;
    // Full brightness, for the same reason as `cracks_on_face`.
    let light = crate::engine::mesh::pack_light(15, 0, 3, 0);
    for (corner, uv) in corners
        .into_iter()
        .zip([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]])
    {
        vertices.push(crate::engine::mesh::Vertex::new(corner, uv, layer, light));
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// `within` is where the box's lowest corner sits inside its cell, 0..1 on
/// each axis.
///
/// **The picture is cut, not stretched**: each corner takes the crack
/// texel at its own place in the cell, so a layer of snow a quarter high
/// shows the bottom quarter of the cracks at full scale rather than the
/// whole picture squashed into a strip. "не сжимай текстуру удаления а
/// обрезай ее" -- a squashed crack is four times as dense one way as the
/// other, and reads as a scribble rather than as damage.
fn cracks_on_face(
    origin: [f32; 3],
    size: [f32; 3],
    within: [f32; 3],
    face: usize,
    layer: u32,
    vertices: &mut Vec<crate::engine::mesh::Vertex>,
    indices: &mut Vec<u32>,
) {
    // The normal the basis also returns is unused here: the quad lies
    // in the face's plane rather than off it. See `SURFACE_OFFSET`.
    let (face_origin, u, v, _) = face_basis(face);
    let base = vertices.len() as u32;
    // Full brightness rather than the block's own light: a crack is
    // meant to be visible on the block you are hitting, and a block
    // being mined in a cave is exactly the case where the light there
    // is zero. The texture is near-black, so a lit overlay still reads
    // as damage rather than as a glow.
    let light = crate::engine::mesh::pack_light(15, 0, 3, face as u8);
    for (cu, cv) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
        // The corner on the unit cube of the box, in the cell, and then
        // along each of the face's two axes -- which are unit axes of the
        // cell, so the dot product picks one coordinate out.
        let unit: [f32; 3] = std::array::from_fn(|i| face_origin[i] + u[i] * cu + v[i] * cv);
        let in_cell: [f32; 3] = std::array::from_fn(|i| within[i] + unit[i] * size[i]);
        let along = |axis: [f32; 3]| -> f32 { (0..3).map(|i| axis[i] * in_cell[i]).sum() };
        // v = 0 is the top of the image, and the face basis runs v
        // upwards, so the two are flipped against each other. Read off the
        // corner's place in the cell rather than in the box: see the note
        // above.
        let uv = [along(u).clamp(0.0, 1.0), (1.0 - along(v)).clamp(0.0, 1.0)];
        vertices.push(
            crate::engine::mesh::Vertex::new(
                // Exactly on the face. See `SURFACE_OFFSET`.
                std::array::from_fn(|i| origin[i] + unit[i] * size[i]),
                [0.0, 0.0],
                layer,
                light,
            )
            // A place in the picture, which `new` would round to a whole
            // one. See `Vertex::with_fine_uv`.
            .with_fine_uv(uv),
        );
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

#[cfg(test)]
#[path = "mining_settle_tests.rs"]
mod settle_tests;

#[cfg(test)]
#[path = "mining_tests.rs"]
mod tests;
