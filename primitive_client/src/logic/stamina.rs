//! Stamina: what running and carrying a load cost.
//!
//! ## What it is for
//!
//! Sprinting with no cost is not a choice, it is just a faster default
//! speed with an extra key held down. Stamina turns it into something
//! spent and recovered, and gives carried weight somewhere to bite
//! beyond a slower walk.
//!
//! ## Why it lives on the client
//!
//! For the same reason the inventory does: it only ever restrains the
//! player who owns it. A client that ignored stamina entirely would
//! sprint further, and the server's speed limit -- which is what stops
//! anyone actually moving faster than a sprint -- does not care why the
//! player stopped. Nothing here is worth a round trip.
//!
//! ## Exhaustion
//!
//! Running out does not merely stop the sprint; it locks it out until a
//! decent fraction has come back. Without that the player pumps Shift
//! against an empty bar and moves in stutters, which reads as the
//! controls being broken rather than as being out of breath.
//!
//! ## Jumping
//!
//! A jump is charged as a lump rather than as a rate, because that is
//! what it is: one hard push, and the cost does not depend on how long
//! the key was held. It is what stops bunny-hopping being a free second
//! way to travel -- with only the sprint billed, the fastest way across
//! a world was to hop across it with Shift up, which made the whole
//! system a tax on the one movement that was paying it.
//!
//! The tank is sized so that neither cost feels like a leash: it holds
//! twenty-two seconds of flat-out running, or about a dozen jumps, and
//! spending it entirely on either takes a deliberate effort.

/// A full tank, in seconds of flat-out sprinting while empty-handed.
///
/// Nearly doubled from the twelve it used to be, and the reason is that
/// jumps now draw on the same tank: twelve seconds of sprint was already
/// short enough to be felt, and taking a dozen jumps out of it as well
/// would have left a player walking most of the time. A bigger tank with
/// more drawing on it is a budget; a small one with more drawing on it
/// is a leash.
///
/// **The shared figure** (`breath::MAX_STAMINA`): the server keeps a copy of
/// this tank for the breath a blow and a throw cost (`fight::Fighter::exert`
/// there), and a tank of two sizes would be two tanks.
pub const MAX_STAMINA: f32 = primitive_shared::breath::MAX_STAMINA;

/// What one jump costs, in the same seconds-of-sprint units.
///
/// A twelfth of a full tank. Enough that a run of hops across broken
/// ground is a decision, cheap enough that jumping a fence never is.
pub const JUMP_COST: f32 = 1.8;

/// A pull up a tree, in jumps. See `Stamina::climb_cost`.
pub const CLIMB_COST_JUMPS: f32 = 3.0;

/// Seconds between one pull up a tree and the next, unladen; twice that at
/// capacity.
///
/// **This is what makes a climb slow**, and the breath is what makes it
/// short. A pull is still a jump to the physics -- the same push onto the
/// next bough -- so without a rest a climber with a full tank went up at
/// the pace of their key presses. A second and a half a bough puts the top
/// of a tall oak twenty seconds away, which is a climb.
pub const CLIMB_REST: f32 = 1.5;

/// What a second of digging costs, in the same units.
///
/// Digging is the other thing in this game that is *work*, and it was
/// the one thing that cost nothing: a player with an empty bar could
/// not run and could not jump, and could still take a hillside apart at
/// full speed. Billed by the second of work rather than by the block,
/// so a metre of packed earth costs what it takes and brushing a layer
/// of snow off a path costs almost nothing -- the same figure the
/// cracks and the swing are already paced by.
///
/// A shade under what sprinting costs. Digging is heavier work than
/// running, but it is also the thing a player does for minutes at a
/// time, and a rate that empties the bar during one hole would make the
/// early game a series of rests.
pub const DIG_COST_PER_SECOND: f32 = 0.8;

/// How fast an exhausted player digs.
///
/// Not "cannot dig". Being unable to break the block in front of you is
/// how a player ends up stuck in a hole they dug, and there is no way
/// out of that but waiting. Slower is the honest version of tired, and
/// it is self-correcting: digging at half speed also bills at half the
/// rate, so the bar recovers while the work carries on.
pub const EXHAUSTED_DIG_RATE: f32 = 0.5;

/// Drain per second while sprinting with nothing in your pack.
const SPRINT_DRAIN: f32 = 1.0;
/// Extra drain per second at a full load. Carrying everything you can
/// roughly triples what a sprint costs.
const SPRINT_LOAD_DRAIN: f32 = 2.0;
/// Drain per second from the load alone, standing or walking. Small: a
/// heavy pack is tiring, but standing still has to recover.
const CARRY_DRAIN: f32 = 0.25;

/// Recovery per second when not sprinting and lightly loaded.
///
/// Still faster than a sprint costs -- it has to be, or a chase would be
/// a one-way trip -- but no longer fast enough to refill the bar between
/// two of them. At the 2.2 this replaces, four seconds of standing still
/// put back a third of a tank, so the answer to running out of breath
/// was to pause for a moment and carry on exactly as before, and neither
/// the sprint nor the jump was a cost anyone had to plan around. At 1.3
/// a full tank is the better part of twenty seconds, which is long
/// enough to be a reason to walk.
///
/// The shared figure (`breath::RECOVERY`), for `MAX_STAMINA`'s reason: the
/// server's copy of the tank refills at this, and never faster.
const RECOVERY: f32 = primitive_shared::breath::RECOVERY;
/// How much of the recovery a full load takes away.
///
/// Tuned against `CARRY_DRAIN` rather than picked: what matters is that
/// `RECOVERY * (1 - this) - CARRY_DRAIN` stays comfortably positive at a
/// full load. At 0.8 it was 0.09 a second, which is technically
/// recovering and practically a lockout -- half a minute of standing
/// still before the sprint came back, with nothing on screen explaining
/// why. There is a test for exactly this.
///
/// Lowered along with `RECOVERY`, because it is a *fraction* of it:
/// leaving it at the 0.55 it was would have taken the laden recovery
/// down with the unladen one and put that lockout straight back.
const RECOVERY_LOAD_PENALTY: f32 = 0.40;

/// Fraction that has to come back before sprinting is allowed again.
const RECOVERED_ENOUGH: f32 = 0.25;

/// Fraction that has to come back before a staggering load is picked up
/// again (`haul`). Half, not the sprinter's quarter: a quarter of a tank
/// under a staggering load is two seconds of walking, and a pull that short
/// against a rest three times as long read as being stuck.
const HAUL_RESUMES: f32 = 0.5;

pub struct Stamina {
    current: f32,
    /// Set when the tank empties, cleared once `RECOVERED_ENOUGH` is
    /// back. See the note on exhaustion.
    exhausted: bool,
    /// Seconds before the next pull up a tree may start. See `CLIMB_REST`.
    climb_rest: f32,
    /// Set when the tank empties under a staggering load, cleared once
    /// `HAUL_RESUMES` of it is back. While it is set the body stands
    /// (`load::must_rest`) and the load is down: the recovery is an
    /// unladen one. See `haul`.
    winded: bool,
    /// What the player's hidden comfort is worth to recovery, as the server
    /// last said (`ServerMessage::Body::recovery`). Multiplies `RECOVERY`
    /// and nothing else: comfort is how fast the breath comes *back*, not
    /// what a sprint costs, so a cold camp is a slower rest rather than a
    /// shorter run.
    recovery_scale: f32,
    /// Whether the arms were held up this frame -- a shield raised, a bow at
    /// full draw -- which the next `update` reads and clears. See `strain`.
    straining: bool,
}

impl Default for Stamina {
    fn default() -> Self {
        Self::new()
    }
}

impl Stamina {
    pub fn new() -> Self {
        Self {
            current: MAX_STAMINA,
            exhausted: false,
            winded: false,
            climb_rest: 0.0,
            recovery_scale: 1.0,
            straining: false,
        }
    }

    /// Takes the server's comfort multiplier. Sanitised like everything off
    /// a socket, and held to the range the server's own rule allows, so a
    /// hostile number cannot hand anybody an endless sprint.
    pub fn set_recovery(&mut self, scale: f32) {
        use primitive_shared::comfort::{FASTEST_RECOVERY, SLOWEST_RECOVERY};
        self.recovery_scale = if scale.is_finite() { scale.clamp(SLOWEST_RECOVERY, FASTEST_RECOVERY) } else { 1.0 };
    }

    /// What one pull up a tree costs under this load.
    ///
    /// **Three jumps unladen, and up to three times that at capacity.**
    /// Getting up a tree was a run of free hops from bough to bough -- the
    /// crown of an oak in two seconds, with a pack of stone -- and the player
    /// asked for it to be slow, tiring and heavy: "пусть это тратит стамину
    /// довольно сильно и пусть это будет медленно и зависит от веса". A
    /// climb is a pull with the arms, which is why it is dearer than a jump
    /// on the ground, and the load is lifted with every pull, which is why
    /// it multiplies.
    pub fn climb_cost(kilograms: f32) -> f32 {
        JUMP_COST * CLIMB_COST_JUMPS * (1.0 + 2.0 * primitive_shared::load::load_fraction(kilograms))
    }

    /// Whether a pull up a tree may start: breath for it, and the rest after
    /// the last one taken.
    pub fn can_climb(&self, kilograms: f32) -> bool {
        !self.exhausted && self.climb_rest <= 0.0 && self.current >= Self::climb_cost(kilograms)
    }

    /// Bills one pull up a tree, and starts the rest before the next.
    pub fn spend_climb(&mut self, kilograms: f32) {
        self.current = (self.current - Self::climb_cost(kilograms)).max(0.0);
        self.climb_rest = CLIMB_REST * (1.0 + primitive_shared::load::load_fraction(kilograms));
        if self.current <= 0.0 {
            self.exhausted = true;
        }
    }

    /// Seconds of sprint left. The HUD draws `fraction`; this is the
    /// absolute figure the tests reason about, the server is told
    /// (`ClientMessage::Breath`) and a throw is judged tired by.
    pub fn current(&self) -> f32 {
        self.current
    }

    pub fn fraction(&self) -> f32 {
        (self.current / MAX_STAMINA).clamp(0.0, 1.0)
    }

    pub fn is_exhausted(&self) -> bool {
        self.exhausted
    }

    /// Whether a sprint may start or continue.
    pub fn can_sprint(&self) -> bool {
        !self.exhausted && self.current > 0.0
    }

    /// Whether there is enough left in the tank to push off with.
    ///
    /// A whole jump's worth, rather than any at all: a jump that goes
    /// half as high because the bar was nearly empty would be a way to
    /// end up stuck in a hole, and one charged for at a fraction of the
    /// height is worse. Either the push is there or it is not.
    pub fn can_jump(&self) -> bool {
        !self.exhausted && self.current >= JUMP_COST
    }

    /// Bills one jump.
    ///
    /// Called after physics, and only for a jump that actually left the
    /// ground -- see `Player::jumped`. Running the tank to nothing here
    /// exhausts the player exactly as sprinting to nothing does, so the
    /// bar behaves the same way whichever spent it.
    pub fn spend_jump(&mut self) {
        self.current = (self.current - JUMP_COST).max(0.0);
        if self.current <= 0.0 {
            self.exhausted = true;
        }
    }

    /// Bills the work of breaking one block.
    ///
    /// `seconds` is how long the swing took -- `types::break_seconds`
    /// for the block, which is the same number the progress bar and the
    /// cracks are paced by, so what the player pays matches what they
    /// watched happen.
    ///
    /// Charged on completion rather than continuously, for the reason
    /// jumps are: a swing that was interrupted did not move any earth,
    /// and being billed for one is the sort of thing a player notices
    /// and cannot explain.
    pub fn spend_dig(&mut self, seconds: f32) {
        // NaN included, which is why this is written out rather than
        // negated: a cost nobody can account for is no cost.
        if seconds.is_nan() || seconds <= 0.0 {
            return;
        }
        self.current = (self.current - seconds * DIG_COST_PER_SECOND).max(0.0);
        if self.current <= 0.0 {
            self.exhausted = true;
        }
    }

    /// Bills `per_second` of a hold for `dt` -- a shield kept up, a bow kept
    /// at full draw -- and stops the breath coming back while it lasts.
    ///
    /// **The stop is the cost, more than the bill.** A shield costs half a
    /// second of sprint a second, which is less than a resting body gets
    /// back; billed alone, holding one up while standing would cost
    /// nothing at all, and "holding it up is tiring" would be a sentence
    /// in a changelog. So a body holding something up does not recover, and
    /// the tank runs down at the hold's own rate for as long as it is held.
    pub fn strain(&mut self, per_second: f32, dt: f32) {
        if !per_second.is_finite() || per_second <= 0.0 || !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.straining = true;
        self.current = (self.current - per_second * dt).max(0.0);
        if self.current <= 0.0 {
            self.exhausted = true;
        }
    }

    /// Bills `dt` of walking under `kilograms`, which costs breath only
    /// under a staggering load (`load::Burden::Staggering`) and then costs
    /// [`HAUL_DRAIN_PER_SECOND`](primitive_shared::load::HAUL_DRAIN_PER_SECOND)
    /// as a hold: nothing comes back while the body is walking under it.
    ///
    /// The other half is the frame's: out of breath under such a load the
    /// body stands (`load::must_rest`), and standing is what lets the
    /// breath back. Together they are the dozen paces and the rest.
    ///
    /// **A rest is the load set down.** Out of breath under it, the body is
    /// `winded` until half the tank is back, and that recovery is billed as
    /// an unladen one: nobody gets their breath back standing under ninety
    /// kilos. Without it the laden recovery made every rest three times
    /// the pull before it.
    pub fn haul(&mut self, kilograms: f32, walking: bool, dt: f32) {
        use primitive_shared::load::{burden, Burden, HAUL_DRAIN_PER_SECOND};
        if burden(kilograms) != Burden::Staggering {
            self.winded = false;
            return;
        }
        if walking && !self.winded {
            self.strain(HAUL_DRAIN_PER_SECOND, dt);
            if self.current <= 0.0 {
                self.winded = true;
            }
        }
    }

    /// Whether the body is standing out of breath under a staggering load.
    pub fn is_winded(&self) -> bool {
        self.winded
    }

    /// The breath held for a frame without anything spent: a throw wound
    /// back (`logic::arms::Arms::throw_charge`). Nothing comes back while
    /// it is held, as nothing does under a shield or a full draw (`strain`)
    /// -- an arm cocked to throw is an arm held up, and a body that could
    /// get its breath back while winding up the throw that spends it would
    /// never throw tired.
    pub fn hold_breath(&mut self) {
        self.straining = true;
    }

    /// Bills a lump of effort all at once -- a blow taken on a shield, and
    /// what the server says a blow or a throw cost
    /// (`ServerMessage::Exerted`).
    pub fn spend(&mut self, amount: f32) {
        if amount.is_nan() || amount <= 0.0 {
            return;
        }
        self.current = (self.current - amount).max(0.0);
        if self.current <= 0.0 {
            self.exhausted = true;
        }
    }

    /// How fast this player digs, as a multiplier on progress.
    pub fn dig_rate(&self) -> f32 {
        if self.exhausted {
            EXHAUSTED_DIG_RATE
        } else {
            1.0
        }
    }

    /// Back to full. Used on respawn and on joining a world.
    pub fn reset(&mut self) {
        self.current = MAX_STAMINA;
        self.exhausted = false;
        self.winded = false;
    }

    /// Advances one frame.
    ///
    /// `load` is 0..1, the carried weight against what the player can
    /// carry at all. `sprinting` is whether they are actually running --
    /// not whether Shift is down, since a sprint that physics refused
    /// should not be billed for.
    pub fn update(&mut self, dt: f32, load: f32, sprinting: bool) {
        let dt = dt.clamp(0.0, 0.1);
        // Winded under a haul, the load is on the ground (`haul`).
        let load = if self.winded { 0.0 } else { load.clamp(0.0, 1.0) };
        self.climb_rest = (self.climb_rest - dt).max(0.0);

        if sprinting {
            self.current -= (SPRINT_DRAIN + SPRINT_LOAD_DRAIN * load) * dt;
        } else if std::mem::take(&mut self.straining) {
            // Arms held up: nothing comes back this frame. See `strain`.
        } else {
            // A load costs something even at rest, but never more than
            // the recovery -- otherwise a heavily laden player can never
            // get their breath back and the game deadlocks.
            //
            // Comfort scales the recovery, and only the recovery: the
            // carry drain is the pack's weight, which a warm room does not
            // lighten. At the slowest (a half) a full load still nets
            // `0.5 * 1.3 * 0.6 - 0.25 = 0.14` a second -- slow, and not
            // the lockout `RECOVERY_LOAD_PENALTY` warns about.
            let recovery = RECOVERY * self.recovery_scale * (1.0 - RECOVERY_LOAD_PENALTY * load);
            self.current += (recovery - CARRY_DRAIN * load) * dt;
        }
        self.current = self.current.clamp(0.0, MAX_STAMINA);

        if self.current <= 0.0 {
            self.exhausted = true;
        } else if self.exhausted && self.fraction() >= RECOVERED_ENOUGH {
            self.exhausted = false;
        }
        if self.winded && self.fraction() >= HAUL_RESUMES {
            self.winded = false;
        }
    }
}

#[cfg(test)]
#[path = "stamina_tests.rs"]
mod tests;
