//! Breath: what a blow and a throw take out of the stamina tank, and what an
//! empty tank leaves of them.
//!
//! ## Why both sides need it
//!
//! The tank itself is the client's (`logic::stamina` there): running,
//! jumping, digging, a shield held up -- all of it only ever restrains the
//! player who owns it, and a client that ignored it would only run further.
//! A blow and a throw are not like that. What they cost decides how hard
//! *somebody else* is hit, so the cost and what an empty tank does to the
//! blow are the server's (`fight::Fighter::exert` there), and the client is
//! told what was spent (`ServerMessage::Exerted`) and draws that. The rules
//! are here so the two sides are one rule: the server spends by it and the
//! client predicts its own throw by it.
//!
//! ## What a blow costs: the body behind it and the weight in the hand
//!
//! [`effort`]: a share of the tank for how much of the body goes into the
//! swing ([`combat::Heft`](crate::combat::Heft)) -- a wrist for a stone in a
//! fist, an arm for a length swung by its end, both arms and the back for a
//! whole block heaved -- and a share more for every kilogram in the hand:
//!
//! ```text
//! effort = (body share of the heft + 2.5% a kilogram) × the tank
//!   fist or soft thing  2%     stone in a fist  2.5%
//!   stick or bone       4%     a whole block    8%
//! ```
//!
//! which puts a pebble (0.15 kg) at about 3% of the tank, a stick at 6.5%,
//! a log (0.9 kg in the pack's kilograms, and a heave) at about 10%, and a
//! fist at 2% -- fifty punches to empty a full tank, a dozen logs.
//!
//! Rejected: **weight alone**. The pack's kilograms are what a thing costs to
//! *carry*, and a log is 0.9 of them and a stick 1.0: by weight alone a log
//! swung in both arms would cost less than a stick flicked in one hand. How
//! much of a body a blow takes is what [`Heft`](crate::combat::Heft) already
//! says, so it says it here too.
//!
//! A throw costs its effort times how hard it was thrown
//! ([`throw_effort`]): the tap that lets a stone fall at the feet costs
//! nothing, and a whole throw what a blow with it would.
//!
//! ## What an empty tank leaves: half
//!
//! [`strength`]: a blow or a throw with less breath left than it costs lands
//! at [`TIRED_STRENGTH`] -- half the damage, half the speed out of the hand
//! -- and is never refused. Being out of breath is slower, not helpless, for
//! the reason an exhausted dig is slower and not stopped (`EXHAUSTED_DIG_RATE`
//! on the client): a wolf at the throat of a player who has just run from it
//! must still be something they can fight.
//!
//! Rejected: **half only at exactly nothing, and in proportion above it**.
//! A tank that is being refilled every frame is never at exactly nothing --
//! it is at nothing for one frame and a crumb a frame later -- so "at zero"
//! would be a lottery of which frame the blow fell on, and a blow from a
//! tank a crumb above it would be as good as a full one. "Less left than
//! this blow costs" is the same rule at zero and a rule a player can feel:
//! the blow you have no breath for is the weak one.

use crate::types::BlockId;

/// A full tank, in seconds of flat-out sprinting while empty-handed. The
/// client's figure (`stamina::MAX_STAMINA` there, which is this), here
/// because the server spends out of the same tank.
pub const MAX_STAMINA: f32 = 22.0;

/// What a resting, unladen body gets back a second, in the same units, at a
/// comfort multiplier of one (`comfort::recovery`). The client's
/// (`stamina::RECOVERY`), here for the server's copy of the tank, which
/// can never come back faster than this times its comfort.
pub const RECOVERY: f32 = 1.3;

/// What is left of a blow or a throw with less breath than it costs: half
/// the damage, half the speed. See the module note.
pub const TIRED_STRENGTH: f32 = 0.5;

/// The share of the tank every kilogram in the hand adds to a blow.
pub const SHARE_PER_KG: f32 = 0.025;

/// The share of the tank the body behind a blow takes, by how the thing in
/// the hand is swung.
pub fn body_share(heft: crate::combat::Heft) -> f32 {
    use crate::combat::Heft;
    match heft {
        // A fist, a fist round something soft -- and a weapon or a tool,
        // which `heft` also calls bare: they have their own swings, and
        // what they add over a fist here is their weight.
        Heft::Bare => 0.02,
        Heft::Stone => 0.025,
        Heft::Stick => 0.04,
        Heft::Heavy => 0.08,
    }
}

/// What one blow with `held` takes out of the tank, in the tank's units.
/// See the module note for the formula and why it is not weight alone.
pub fn effort(held: Option<BlockId>) -> f32 {
    let kilograms = held.map_or(0.0, crate::types::block_weight);
    let kilograms = if kilograms.is_finite() { kilograms.max(0.0) } else { 0.0 };
    ((body_share(crate::combat::heft(held)) + SHARE_PER_KG * kilograms) * MAX_STAMINA).min(DEAREST_BLOW)
}

/// The most one blow costs: fifteen per cent of the tank. **A carcass or an
/// anvil in the hand is still one swing**, and the pack's kilograms of a
/// thing nobody swings would make a single blow with it most of a tank --
/// the formula is for the things a hand closes on, and past a whole block
/// of cobble (fourteen per cent) it would only be counting what is not a
/// weapon.
pub const DEAREST_BLOW: f32 = MAX_STAMINA * 0.15;

/// What a throw of `thing` at `power` of a whole one takes: its blow's
/// [`effort`] times the power. A power that is not a number costs nothing,
/// and one past a whole throw costs a whole throw.
pub fn throw_effort(thing: BlockId, power: f32) -> f32 {
    let power = if power.is_finite() { power.clamp(0.0, 1.0) } else { 0.0 };
    effort(Some(thing)) * power
}

/// What is left of a blow that costs `cost` from a tank holding `left`: all
/// of it, or [`TIRED_STRENGTH`] if there is not breath enough for it.
/// Nothing is never too much.
pub fn strength(left: f32, cost: f32) -> f32 {
    if !cost.is_finite() || cost <= 0.0 || (left.is_finite() && left >= cost) {
        1.0
    } else {
        TIRED_STRENGTH
    }
}

#[cfg(test)]
#[path = "breath_tests.rs"]
mod tests;
