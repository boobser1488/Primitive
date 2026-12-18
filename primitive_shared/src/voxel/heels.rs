//! **The body behind the eye is part of the player**: the heels and the back
//! of the figure the eye sees of itself, as something the collider keeps out
//! of walls.
//!
//! "Игрок будто висит в воздухе от первого лица, когда стоит у стены или в
//! углу, сильнее присев." The eye's own figure is the one everybody else sees,
//! stood back behind the eye until the top of its chest is just inside a look
//! straight down (`own_body::SHOULDERS_INSIDE_THE_FRAME` in the client): 0.41
//! on the feet, 0.66 crouched, more through a wider frame. The collider is a
//! square 0.3 each way round the eye. So with the back to a wall the figure's
//! heels, calves and back stood a quarter to half a block inside the stone,
//! and the boots, drawn over the wall so as not to vanish
//! (`OwnBody::build_buried_into`), were seen on its face above the floor's
//! seam -- a body hanging in the air.
//!
//! **The player is moved, not the body** ("просто передвигать игрока"):
//! backing toward a wall stops where the figure's heels and back meet it, and
//! a turn that would put them in it steps the player out of it by the wall's
//! side, never back, as any push out of a collision does. At a wall the eye then sees exactly what
//! it sees in a field -- the same pose, stood back by as much, nothing moved
//! against the eye -- from a little further off the wall. Weighed, in the
//! order the owner turned them down:
//!
//! * *The legs sheared forward at a wall*: "ноги странные длинные".
//! * *The whole figure brought forward at a wall*: "поза другая, всё смещено
//!   и заехало".
//! * *The mod's fixed stand-back, a quarter and 0.27*: crouched, a slab of
//!   shoulder across a look straight down.
//! * *A deeper square collider*: a wider box, which a doorway a block across
//!   would not take turned at an angle, and a back a block wide that no
//!   figure has.
//! * **A slim piece of the collider behind the eye, along the way the body
//!   faces** (chosen): the figure's own breadth, from the collider's back
//!   edge to the figure's, and nothing in front or beside.
//!
//! **Pegs, not a box.** A turned rectangle is not a box the engine's sweep
//! can walk, and the box round it is a block wide at forty-five degrees. So
//! the rectangle is kept as [`PEGS`] thin columns -- its four corners and the
//! middle of its back edge -- each a box the sweep walks like any other. A
//! wall is a box at least a cell across, and a rectangle this size meets a
//! box only where one of the pegs does, but for a thin post standing between
//! two of them; that leaves the figure where it always was at a post, with
//! what of it is in the post left out of the world's draw.
//!
//! **What they do**, and the two rules that keep them from ever trapping a
//! body:
//!
//! * They stop a move **backwards** -- a step back against the look
//!   ([`backing`]), on an axis against the way the figure faces on it
//!   ([`Heels::travel`]) -- and nothing else. A body
//!   walking forward into a doorway at a slant trails its heels across the
//!   jamb's line; a body walking forward is never stopped by what is behind
//!   it.
//! * A peg already in something stops nothing: that is the push's business
//!   ([`Heels::way_out`]), and a peg left in a wall by a turn that could not
//!   be pushed out of it must not weld a body to the wall's face -- the
//!   wall's next cell is a box of its own, met at every seam of a slide.
//!
//! **Above a step, never under it** ([`HEELS_LOW`]): a slab, a stair's tread
//! and a fallen log behind the feet are walked back onto by the collider's
//! step-up, as they always were; the pegs stand over them and are lifted with
//! the body. A wall is a block tall and is met above the step.
//!
//! **At one field, and on the client only.** The server never sweeps a
//! player against blocks: it judges a move by its speed, its climb and which
//! way it goes against the facing (`anticheat::check_transform`), and a step
//! out of a wall is a short walk at under half a walk's pace, inside every
//! budget it has -- the backing one included, should the step go out at a
//! slant past its sixty degrees. So nothing here needs the
//! wire, and the server could ask the same answer of these numbers if it ever
//! swept a body. The figure stands further back through a wider frame; the
//! reach is measured at [`REFERENCE_FIELD`], which is also how far back it
//! stands at the default seventy (the stand-back is the same for every field
//! up to ninety, `own_body::NARROWEST_FIELD`). Rejected: *the reach of the
//! player's own field*, passed in by the client -- exact at every slider
//! setting, and a setting of the view that changed where a body may stand,
//! a hundred and twenty degrees keeping it 0.2 further off every wall and
//! leaving a crouch no room to turn in a corridor. Through the owner's
//! ninety-five the figure is 0.026 further back than the pegs, which is a
//! sliver of heel 4 pixels deep on a 540-line frame, drawn over the wall as
//! the whole figure was before.

use crate::collider::{for_each_overlap, overlaps_any, sweep_axis, BodyBoxes, Cells, Corner, CONTACT_SKIN};
use crate::geometry::{PLAYER_HALF_WIDTH, PLAYER_STEP_HEIGHT};

/// **The field the reach is measured at**, radians of the frame's height:
/// ninety degrees, the narrowest the figure is stood back for, so the same
/// as the default seventy.
pub const REFERENCE_FIELD: f32 = std::f32::consts::FRAC_PI_2;

/// **How far behind the eye the figure on its feet reaches**, at
/// [`REFERENCE_FIELD`]: the back of its chest, and its heels with it, 0.532
/// (`own_body`'s `the_heels_are_the_figure_s_own_back_at_the_reference_field`
/// holds this to the figure). Stood back 0.407, and a quarter of a block deep.
///
/// **Not the pack.** A rucksack stands 0.19 further out of the back (0.72),
/// at the chest's height, where the chest itself hides it from the eye at
/// every look; what of it is in a wall is drawn over the wall as before
/// (`OwnBody::build_buried_into`), behind the chest. Rejected: the reach
/// with a pack on -- a player who carries one, which is every player past
/// the first evening, kept a fifth of a block further off every wall for a
/// thing they never see.
pub const HEELS_REACH: f32 = 0.532;

/// **...and crouched**: the thighs, folded back under the chest, 0.766 -- a
/// crouch is stood further back, its eye lower under the same frame edge.
pub const HEELS_REACH_CROUCHED: f32 = 0.766;

/// **How far either side of the way the body faces the pegs stand**: the
/// chest's half breadth, six sixteenths over two, and the sleeve over it --
/// the widest anything but the arms is behind the collider (0.203). The arms
/// are drawn over the world wherever they are (`OwnBody::build_arms_into`).
pub const HEELS_HALF_SPAN: f32 = 0.203;

/// **Where the pegs start up the body, over the feet**: just over a step,
/// so nothing walked up onto behind is ever met by them.
pub const HEELS_LOW: f32 = PLAYER_STEP_HEIGHT + 0.01;

/// **Where they end**: the top of the figure's chest behind the eye, on the
/// feet and crouched. The head is not drawn, so a ledge over the head
/// behind is nothing to the figure.
pub const HEELS_HIGH: f32 = 21.0 / 16.0;
pub const HEELS_HIGH_CROUCHED: f32 = 1.07;

/// How thick a peg is either way: a hair, so the pegs stand where the
/// figure's corners do.
pub const PEG_HALF: f32 = 1.0 / 64.0;

/// **How near straight back a move has to be to be a step back**
/// ([`backing`]), as a cosine: sixty degrees either side of it.
///
/// Judged on the whole move and not axis by axis, and that is the point of
/// it. Axis by axis, a strafe along a corridor with the look a degree off
/// square across it went "back" on the corridor's axis by a hair, and the
/// figure's heels, a twentieth too deep for a corridor a block wide, stopped
/// the player at its mouth. A strafe is not a step back, and the figure that
/// goes into a wall by it is stepped out of the way once in
/// ([`Heels::way_out`]). Sixty and not ninety, so a strafe a few degrees
/// behind square is a strafe too; backing off at a slant, S with A or D, is
/// forty-five and is still a step back.
pub const BACKING_ARC: f32 = 0.5;

/// **Whether a move of `step` across the ground (`[x, z]`) is a step back**
/// for a player looking along `look` (`[x, z]`, level): within
/// [`BACKING_ARC`] of straight behind the look.
///
/// **The look's, not the figure's.** The keys move the player against the
/// look, and the figure comes round behind it (`player_pose::TURN_FROM`): a
/// player who turned the look forty degrees and pressed A was, against the
/// figure's own facing, stepping back -- and where the figure's heels met a
/// corridor's mouth the strafe stopped dead, and stayed stopped, because a
/// body standing still does not bring its feet round under a look inside
/// the neck's reach. A strafe is a strafe, whichever way the figure faces.
/// Which pegs are in the way is still the figure's ([`Heels::travel`]).
pub fn backing(look: [f32; 2], step: [f32; 2]) -> bool {
    let length = look[0].hypot(look[1]);
    if length < 1e-6 {
        return false;
    }
    let along = (step[0] * look[0] + step[1] * look[1]) / length;
    along < -BACKING_ARC * step[0].hypot(step[1])
}

/// How many pegs the back is kept by.
pub const PEGS: usize = 7;

/// **The most a body is ever stepped out of its heels' way**: the
/// reach crouched, less the collider's half, and a hair. Anything deeper is
/// not a back against a wall but a body inside something, which is the
/// escape's (`physics::escape_solids`).
pub const WAY_OUT_MOST: f32 = HEELS_REACH_CROUCHED - PLAYER_HALF_WIDTH + 0.02;

/// **The figure behind the eye**: which way the body faces, as the figure is
/// drawn facing (`Camera::forward`'s convention: `(cos, 0, sin)`), and
/// whether it is crouched.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heels {
    pub yaw: f32,
    pub crouched: bool,
}

impl Heels {
    /// How far behind the eye the figure reaches ([`HEELS_REACH`]).
    pub fn reach(&self) -> f32 {
        if self.crouched {
            HEELS_REACH_CROUCHED
        } else {
            HEELS_REACH
        }
    }

    /// The way the body faces, level: `[x, z]`.
    pub fn facing(&self) -> [f32; 2] {
        [self.yaw.cos(), self.yaw.sin()]
    }

    /// **The pegs for feet at `feet`**: the corners of the rectangle from the
    /// collider's back edge to the figure's, [`HEELS_HALF_SPAN`] either side,
    /// and the middle of its back edge -- thin columns from [`HEELS_LOW`] to
    /// [`HEELS_HIGH`].
    pub fn pegs(&self, feet: [f32; 3]) -> [(Corner, Corner); PEGS] {
        let [fx, fz] = self.facing();
        // Across, to the body's right.
        let (ax, az) = (-fz, fx);
        let high = if self.crouched { HEELS_HIGH_CROUCHED } else { HEELS_HIGH };
        let spots = [
            (PLAYER_HALF_WIDTH, -HEELS_HALF_SPAN),
            (PLAYER_HALF_WIDTH, HEELS_HALF_SPAN),
            (self.reach(), -HEELS_HALF_SPAN),
            // A slim furniture upright can slip between the spine and
            // either shoulder even though a full block stops all three.
            (self.reach(), -HEELS_HALF_SPAN * 0.5),
            (self.reach(), 0.0),
            (self.reach(), HEELS_HALF_SPAN * 0.5),
            (self.reach(), HEELS_HALF_SPAN),
        ];
        spots.map(|(back, across)| {
            let (x, z) = (feet[0] - fx * back + ax * across, feet[2] - fz * back + az * across);
            (
                [x - PEG_HALF, feet[1] + HEELS_LOW, z - PEG_HALF],
                [x + PEG_HALF, feet[1] + high, z + PEG_HALF],
            )
        })
    }

    /// **How much of a step back of `delta` along `axis` (0 or 2) the heels
    /// let the feet at `feet` make** -- a move the caller has found to be a
    /// step back ([`backing`]), the collider resolving its axes one at a
    /// time: as far as the first peg that is in nothing yet would go before
    /// something stops it (the engine's sweep,
    /// `bad_engine_voxel::collide::sweep_axis`, over this game's boxes), on an
    /// axis it goes back along against the way the figure faces; on the
    /// other all of it.
    pub fn travel<C: Cells>(&self, cells: &C, feet: [f32; 3], delta: f32, axis: usize) -> f32 {
        let facing = self.facing()[if axis == 0 { 0 } else { 1 }];
        if delta == 0.0 || delta * facing >= 0.0 {
            return delta;
        }
        let mut allowed = delta;
        for (min, max) in self.pegs(feet) {
            // A peg already in something is the push's, and stops nothing:
            // the next cell of the same wall is a box of its own, and a peg
            // in a wall's face sliding along it meets one at every seam.
            if overlaps_any(cells, &BodyBoxes, min, max) {
                continue;
            }
            let hit = sweep_axis(cells, &BodyBoxes, min, max, allowed, axis, std::iter::empty());
            if hit.blocked && hit.allowed.abs() < allowed.abs() {
                allowed = hit.allowed;
            }
        }
        allowed
    }

    /// **Which way, and how far, across the ground (`[x, z]`) the feet at
    /// `feet` have to go for no peg to be in anything**: each box a peg is in
    /// left by the shortest of its four sides that does not go back against
    /// the way the body faces, as `physics::escape_solids` leaves a box by
    /// its nearest side. Nothing when no peg is in anything; nothing too when
    /// a box has no such side, when two boxes want opposite ways on one axis,
    /// or when it would take more than [`WAY_OUT_MOST`] -- which is not a
    /// back against a wall. Asked again from where it says, a few times, so a
    /// peg that leaves one box for another is followed out of both.
    ///
    /// **Out by the wall's side, not along the facing.** Along the facing
    /// was the first shape, and a turn on the spot slid the player along the
    /// wall: the figure comes round behind the look (`player_pose::
    /// TURN_FROM`), so for much of a half turn it faces the wall at a slant,
    /// and a step out along a facing sixty degrees off the wall's normal is
    /// a step twice as long, most of it along the wall -- a third of a block
    /// sideways for every half turn, measured, where a quarter straight out
    /// was all it needed.
    pub fn way_out<C: Cells>(&self, cells: &C, feet: [f32; 3]) -> Option<[f32; 2]> {
        let facing = self.facing();
        let mut out = [0.0f32; 2];
        for _ in 0..4 {
            let at = [feet[0] + out[0], feet[1], feet[2] + out[1]];
            let mut more = [0.0f32; 2];
            let mut stuck = false;
            for (min, max) in self.pegs(at) {
                for_each_overlap(cells, &BodyBoxes, min, max, std::iter::empty(), |bmin, bmax, _| {
                    // Each side of the box across the ground: the axis
                    // (0 x, 1 z), which way, and how far.
                    let sides = [
                        (0, 1.0, bmax[0] - min[0]),
                        (0, -1.0, max[0] - bmin[0]),
                        (1, 1.0, bmax[2] - min[2]),
                        (1, -1.0, max[2] - bmin[2]),
                    ];
                    let nearest = sides
                        .into_iter()
                        .filter(|&(axis, sign, _)| sign * facing[axis] > FORWARD_ENOUGH)
                        .min_by(|a, b| a.2.total_cmp(&b.2));
                    let Some((axis, sign, distance)) = nearest else {
                        stuck = true;
                        return;
                    };
                    let wanted = sign * (distance + CONTACT_SKIN);
                    if more[axis] == 0.0 || more[axis].signum() == sign {
                        more[axis] = if more[axis].abs() > wanted.abs() { more[axis] } else { wanted };
                    } else {
                        stuck = true;
                    }
                });
            }
            if stuck {
                return None;
            }
            if more == [0.0, 0.0] {
                return (out != [0.0, 0.0]).then_some(out);
            }
            out = [out[0] + more[0], out[1] + more[1]];
            if out[0].hypot(out[1]) > WAY_OUT_MOST {
                return None;
            }
        }
        None
    }
}

/// How much of the way the body faces a side has to lie along to be a way
/// out of a box ([`Heels::way_out`]): any at all, a hair over square across.
/// A side square across the facing is a step aside, and a body is never
/// stepped aside along a wall for its heels.
const FORWARD_ENOUGH: f32 = 1e-3;

#[cfg(test)]
#[path = "heels_tests.rs"]
mod tests;
