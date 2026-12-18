//! **The screen arm's movements as key frames with easing** -- one system
//! for every blow, gesture and change of slot (`own_body::right_hand`).
//!
//! "Анимации предметов сломаны и выглядят странно": each movement was its
//! own piece of arithmetic -- a blow three hand-written segments, a block
//! set down half a sine, a mouthful a lift curve, a thrust a straight
//! slide -- so no two of them felt alike and none of them could be read as
//! a movement off the page. The owner pointed at the Minecraft mods; what
//! they share, and what this is:
//!
//! * *Better Combat* (ZsoltMolnarrr/BetterCombat, `player_animations/*.json`):
//!   every attack is a list of key frames, each with its own easing, in
//!   three acts -- a wind-up eased in and out to a cocked pose, a strike of
//!   two or three ticks eased *in* so it is fastest at the hit
//!   (`EASEINQUAD`), and a recovery eased back. The strike is a tenth of
//!   the whole; the rest is the wind-up and the way home.
//! * Vanilla's `ItemInHandRenderer`: the arc of a swing on `sqrt(p)` -- out
//!   fast, home slow -- and the turn on `p^2`; the item and the arm in one
//!   pose stack, so the item cannot move in the hand; a change of slot
//!   lowering the old thing and raising the new (`equippedProgress`).
//!
//! Three designs were weighed:
//!
//! * *Each movement its own function of its clock* -- what this replaced.
//!   Every one was right by itself and the set was a museum of curves.
//! * *Key frames of the held thing's own turn in the fist* -- Better
//!   Combat's `rightItem` bone. Rejected: our arm is one straight box with
//!   no wrist drawn, and a tool turning in a fist that does not turn was
//!   the "сосиска" the owner already sent back. A turn the eye sees has to
//!   be the arm's.
//! * **Key frames of the fist's place, the shoulder's place and the arm's
//!   roll about its own length** (chosen): the three things that move an
//!   arm without a wrist, and all three carry what is in the fist with
//!   them as one body (`own_body::OwnBody::build_hands_into`). The fist
//!   says where, the shoulder leaning into a blow says how steeply the arm
//!   -- and the haft -- stands, and the roll is the forearm turning over,
//!   which is what turns an axe's edge onto the wood.

use glam::Vec3;

/// **How a segment runs from the key before to this one** -- the easings
/// Better Combat's animations name (`EASEINQUAD` ...), and no others: each
/// is monotonic, so a segment never goes past its key and comes back
/// (`every_ease_runs_one_way_from_nought_to_one`). An overshoot is a key of
/// its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ease {
    Linear,
    /// Slow away, fastest arriving: a strike, gathering speed to the hit.
    InQuad,
    /// Fastest away, settling in: a wind-up arriving at the top.
    OutQuad,
    InOutQuad,
    /// The sharper out: a jolt off what was struck, over almost at once.
    OutCubic,
    InOutCubic,
}

impl Ease {
    /// `t` (0..1) of the way through the segment in time, as a share of
    /// the way in space.
    pub fn of(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Ease::Linear => t,
            Ease::InQuad => t * t,
            Ease::OutQuad => 1.0 - (1.0 - t) * (1.0 - t),
            Ease::InOutQuad => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - 2.0 * (1.0 - t) * (1.0 - t)
                }
            }
            Ease::OutCubic => 1.0 - (1.0 - t).powi(3),
            Ease::InOutCubic => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - 4.0 * (1.0 - t).powi(3)
                }
            }
        }
    }
}

/// **Where the arm is at one moment of a movement**, as offsets from where
/// it is held: the fist's place and the shoulder's in the view model's
/// space (x right, y up, z back), and the arm's roll about its own length,
/// radians: positive turns the forearm over inwards, so what stands up out
/// of the right fist leans to the left (`player_model::first_person_arm_figure_rolled`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Reach {
    pub fist: Vec3,
    pub shoulder: Vec3,
    pub roll: f32,
}

impl Reach {
    pub const REST: Reach = Reach { fist: Vec3::ZERO, shoulder: Vec3::ZERO, roll: 0.0 };

    pub const fn fist(fist: Vec3) -> Reach {
        Reach { fist, shoulder: Vec3::ZERO, roll: 0.0 }
    }

    fn lerp(self, to: Reach, k: f32) -> Reach {
        Reach { fist: self.fist.lerp(to.fist, k), shoulder: self.shoulder.lerp(to.shoulder, k), roll: self.roll + (to.roll - self.roll) * k }
    }

    /// Two movements at once: a blow struck while a mouthful is held up.
    // Not `impl Add`: a reach is added to another in exactly one place, and
    // an operator on it would invite `-` and `*` that mean nothing for a
    // roll. Public since the client's modules are (`rustmod`), which is all
    // that changed.
    #[allow(clippy::should_implement_trait)]
    pub fn add(self, other: Reach) -> Reach {
        Reach { fist: self.fist + other.fist, shoulder: self.shoulder + other.shoulder, roll: self.roll + other.roll }
    }

    /// The whole of it, bigger or smaller: a long haft swung wider.
    pub fn scaled(self, k: f32) -> Reach {
        Reach { fist: self.fist * k, shoulder: self.shoulder * k, roll: self.roll * k }
    }
}

/// **One key**: where the arm is (`reach`) at `at` of the movement's own
/// clock, arrived at from the key before by `ease`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Key {
    pub at: f32,
    pub reach: Reach,
    pub ease: Ease,
}

pub const fn key(at: f32, reach: Reach, ease: Ease) -> Key {
    Key { at, reach, ease }
}

/// **Where the arm is `t` of the way through `keys`**: before the first key
/// at the first, after the last at the last, and between two the later
/// one's easing of the way from the earlier. The keys are in order of
/// `at`; the first is normally at nought and the last at one.
pub fn sample(keys: &[Key], t: f32) -> Reach {
    let Some(first) = keys.first() else {
        return Reach::REST;
    };
    if t <= first.at {
        return first.reach;
    }
    for pair in keys.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        if t < to.at {
            let span = (to.at - from.at).max(1e-6);
            return from.reach.lerp(to.reach, to.ease.of((t - from.at) / span));
        }
    }
    keys.last().map_or(Reach::REST, |last| last.reach)
}

#[cfg(test)]
#[path = "keyframes_tests.rs"]
mod tests;
