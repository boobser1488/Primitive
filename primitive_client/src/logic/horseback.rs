//! Riding a horse: the client's half of `horse`.
//!
//! **The rower's prediction, on legs** (`riding::Steering`). The rider's keys
//! move this client's horse on the frame they are pressed, through the same
//! `horse::step` the server runs; the server's horse, a round trip behind,
//! only eases the prediction toward itself. The rider's body is the predicted
//! saddle, the drawn horse is the predicted horse (`Entities::set_ridden`), and
//! the reins go up the wire on change and every quarter second while they ask
//! for anything (`rein_message`) -- the oars' rhythm (`riding::ROW_RESEND`).
//!
//! ## Why the correction is not the raft's
//!
//! The raft's easing extrapolates the server's raft by the velocity the
//! snapshot carries. An animal's snapshot carries no velocity (a byte of
//! tack, a yaw and a position -- `EntityKind::Animal`), and adding three
//! floats to every animal in the world for the one being ridden would be the
//! wire paying for a rider it mostly does not have. So the correction is split
//! by direction instead: **across the horse and up, eased in at once** --
//! those are the errors a rider feels as a slide -- and **along it only when
//! the horse has slowed**, because along its line of travel a galloping
//! prediction is *meant* to be ahead of a server a round trip behind, and
//! pulling it back would be the rubber band. A horse that has stopped is where
//! the server says, to the hair, within a second.

use std::time::{Duration, Instant};

use glam::DVec3;
use primitive_shared::horse::{self, Fettle, Gait, Mount, Reins};
use primitive_shared::protocol::{ClientMessage, EntityId, EntityKind, EntityState};
use primitive_shared::types::BlockId;

/// How often the reins are sent again while they ask for anything.
pub const REIN_RESEND: Duration = Duration::from_millis(250);
/// How fast an error across the horse or up is eased out, per second.
pub const EASE_ACROSS: f32 = 6.0;
/// ...and along it, once the horse has slowed below `SLOW`.
pub const EASE_ALONG: f32 = 3.0;
/// Under this, blocks a second, the along-track error is eased too.
pub const SLOW: f32 = 1.5;
/// Past this far from the server's horse the prediction is thrown away and
/// the horse put where the server has it: a blocked gate, a death, a teleport.
pub const SNAP_BEYOND: f32 = 4.0;
/// How often "get down" is said again while the rider is still up, once the
/// horse has stopped: see `Horseback::down_message`.
pub const DOWN_RESEND: Duration = Duration::from_millis(1000);
/// The longest "get down" waits for the horse to have settled under the
/// rider before it is said anyway, so long as the horse has as good as
/// stopped: see `Horseback::settled`.
pub const DOWN_WAITS_AT_MOST: Duration = Duration::from_millis(3000);

/// The horse this client is riding, ahead of the server.
#[derive(Debug, Clone)]
pub struct Horseback {
    pub horse: EntityId,
    /// The predicted body.
    pub body: Mount,
    /// What the server last said the horse has in it for the ride.
    pub fettle: Fettle,
    /// The server's horse as the last snapshot had it: feet and yaw.
    server: Option<(DVec3, f32)>,
    /// The reins last sent, and when.
    sent: Option<(Reins, Instant)>,
    /// The last reins asked for, for the jump's edge.
    asked: Reins,
    /// **The rider has asked to get down**, and when it was last said.
    ///
    /// A latch, and not the key read on the frame it went down: getting off
    /// used to need the rein key pressed *while* the horse stood, so a rider
    /// who pressed it at a trot got a walk and nothing else, and pressing it
    /// again at the right moment was a thing to learn by accident -- the
    /// owner found dismounting "unclear or impossible". Asked once now, the
    /// reins go slack, the horse comes to a stand under the rider, and the
    /// rider is put down beside it; pushing on calls it off.
    down: Option<(Instant, Option<Instant>)>,
    /// Whether the rider has been told how to get down on this ride.
    pub told_how_down: bool,
}

impl Horseback {
    /// On a horse whose feet are at `feet`, facing `yaw`.
    pub fn new(horse: EntityId, feet: DVec3, yaw: f32, wind: f32, fettle: Fettle) -> Self {
        Self {
            horse,
            body: Mount::standing(feet.x, feet.y, feet.z, yaw, wind),
            fettle,
            server: None,
            sent: None,
            asked: Reins::SLACK,
            down: None,
            told_how_down: false,
        }
    }

    /// The rider asks to get down: see `down`.
    pub fn ask_down(&mut self, now: Instant) {
        self.down.get_or_insert((now, None));
    }

    /// ...and thinks better of it.
    pub fn call_off_down(&mut self) {
        self.down = None;
    }

    /// Whether the horse has come to rest under the rider: stopped, and the
    /// prediction eased onto where the server has it.
    ///
    /// **What "get down" waits for**, and not merely `may_get_down`. Said
    /// while the horse was still creeping -- the prediction easing toward a
    /// server a round trip behind -- the transforms already on their way
    /// still came from the saddle, landed after the server had stood the
    /// rider on the ground, and read to the anti-cheat as a player climbing
    /// a block in the air: a correction on every getting-down at a trot.
    /// Settled, the saddle stops moving and nothing more is sent from it.
    fn settled(&self) -> bool {
        let still = self.body.speed() < 0.05 && self.body.turning.abs() < 0.01;
        let agreed = self.server.is_none_or(|(feet, yaw)| {
            let turn = (yaw - self.body.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            (feet - self.feet()).length() < 0.03 && turn.abs() < 0.01
        });
        still && agreed
    }

    /// `ClientMessage::Dismount`, if it is due: asked, and the horse settled
    /// under the rider (or as good as stopped, after `DOWN_WAITS_AT_MOST`)
    /// -- once, and again every `DOWN_RESEND` for as long as the server has
    /// not said the rider is off.
    pub fn down_message(&mut self, now: Instant) -> Option<ClientMessage> {
        let (asked, said) = self.down?;
        let waited = now.saturating_duration_since(asked) >= DOWN_WAITS_AT_MOST;
        let ready = self.settled() || (waited && self.may_get_down());
        if !ready || said.is_some_and(|at| now.saturating_duration_since(at) < DOWN_RESEND) {
            return None;
        }
        self.down = Some((asked, Some(now)));
        Some(ClientMessage::Dismount)
    }

    /// Where the rider's feet are.
    pub fn rider_feet(&self) -> DVec3 {
        let saddle = self.body.saddle();
        DVec3::new(saddle[0], saddle[1], saddle[2])
    }

    /// Where the horse's feet are.
    pub fn feet(&self) -> DVec3 {
        DVec3::new(self.body.x, self.body.y, self.body.z)
    }

    /// Seconds of gallop left, over the most there can be: the gauge.
    pub fn wind_fraction(&self) -> f32 {
        (self.body.wind / horse::GALLOP_SECONDS).clamp(0.0, 1.0)
    }

    /// The server's word on the wind and the horse, twice a second.
    ///
    /// **The wind is taken when it differs by more than a second**, and not
    /// every time: the client spends it on its frames and the server on its
    /// ticks, and a gauge snapped to a number half a second stale every half
    /// second would twitch. A second apart is a real disagreement -- a hungry
    /// horse, a load put in the bags -- and that is taken at once.
    pub fn told(&mut self, wind: f32, fettle: Fettle) {
        self.fettle = fettle.clamped();
        if wind.is_finite() && (wind - self.body.wind).abs() > 1.0 {
            self.body.wind = wind.clamp(0.0, horse::GALLOP_SECONDS);
        }
    }

    /// The server's horse in a snapshot, if it is there.
    pub fn server_saw(&mut self, states: &[EntityState]) {
        for state in states {
            if state.id != self.horse {
                continue;
            }
            if let EntityKind::Animal { species, yaw, growth, .. } = state.kind {
                let size = primitive_shared::youth::size(primitive_shared::youth::from_wire(growth));
                let feet = DVec3::new(state.x, state.y - f64::from(species.height() * size * 0.5), state.z);
                if feet.is_finite() && yaw.is_finite() {
                    self.server = Some((feet, yaw));
                }
            }
        }
    }

    /// The reins' two axes off the walk's wish: `forward` and `turn` its
    /// parts along and across the look, `strength` how hard a thumb pushes
    /// (`InputState::stick_speed`, 1 on keys).
    ///
    /// **Stretched to the square**, so the larger of the two is the whole of
    /// the push. The wish is a direction of unit length, which is right for
    /// a body on foot -- forward and sideways at once is one step, not two --
    /// and wrong for reins, where they are two hands: W and D together read
    /// as 0.71 of each, so a rider who touched the turn key at a gallop was
    /// slowed to 7.8 blocks a second (`horse::step`'s `pace * forward`, under
    /// the 11 of a gallop) and turned at 0.71 of the rate besides. A rider
    /// steering round a bend at full tilt is what a gallop is for.
    pub fn axes(forward: f32, turn: f32, strength: f32) -> (f32, f32) {
        let most = forward.abs().max(turn.abs());
        if most.is_nan() || most <= 1e-4 {
            return (0.0, 0.0);
        }
        (forward / most * strength, turn / most * strength)
    }

    /// The reins the keys ask for: `forward` and `turn` in -1..1 off the
    /// movement keys or the stick, `gallop` the sprint key, `walk` the walk
    /// key, `jump` the jump key's press.
    ///
    /// **Forward is a trot; with the sprint key a gallop; with the walk key a
    /// walk** (`horse::Gait`'s argument for three). Backing up is always a
    /// walk: a horse is not reversed at a gallop.
    pub fn reins_from_keys(forward: f32, turn: f32, gallop: bool, walk: bool, jump: bool) -> Reins {
        let gait = if walk {
            Gait::Walk
        } else if gallop {
            Gait::Gallop
        } else {
            Gait::Trot
        };
        Reins { forward, turn, gait, jump }.clamped()
    }

    /// One frame of the horse, ahead of the server: `horse::step` with the
    /// rider's reins, then the server's horse eased in. See the module note
    /// for which way each error is eased.
    pub fn predict<F>(&mut self, reins: Reins, block: &F, dt: f32)
    where
        F: Fn(i32, i32, i32) -> Option<BlockId>,
    {
        // A rider getting down has let the reins go: the horse is brought to
        // a stand, and the server's with it, since these are what it is sent.
        let reins = if self.down.is_some() { Reins::SLACK } else { reins };
        self.asked = reins;
        horse::step(&mut self.body, reins, self.fettle, block, dt);
        let Some((server, server_yaw)) = self.server else {
            return;
        };
        let here = self.feet();
        let error = server - here;
        if error.length() > f64::from(SNAP_BEYOND) || !error.is_finite() {
            self.body.x = server.x;
            self.body.y = server.y;
            self.body.z = server.z;
            self.body.yaw = server_yaw;
            self.body.vx = 0.0;
            self.body.vz = 0.0;
            self.body.vy = 0.0;
            self.body.turning = 0.0;
            return;
        }
        let (fx, fz) = self.body.forward();
        let along = error.x * f64::from(fx) + error.z * f64::from(fz);
        // Up only with its feet on the ground: in the air the prediction has
        // jumped a round trip before the server's horse did, and easing the
        // two heights together would flatten every jump into a stumble.
        let up = if self.body.on_ground { error.y } else { 0.0 };
        let across = DVec3::new(error.x - along * f64::from(fx), up, error.z - along * f64::from(fz));
        let k_across = f64::from((EASE_ACROSS * dt).min(1.0));
        let mut step = across * k_across;
        if self.body.speed() < SLOW {
            let k_along = f64::from((EASE_ALONG * dt).min(1.0));
            step += DVec3::new(f64::from(fx), 0.0, f64::from(fz)) * along * k_along;
        }
        // Only where the horse fits: an easing that walked it into a bank
        // would hand the next step a horse inside the ground.
        let (x, y, z) = (self.body.x + step.x, self.body.y + step.y, self.body.z + step.z);
        if horse::fits(x, y, z, block) {
            self.body.x = x;
            self.body.y = y;
            self.body.z = z;
        }
        // The yaw is eased the same way, a little at a time, so a horse the
        // server turned is turned under the rider rather than swapped.
        if self.body.speed() < SLOW {
            let turn = (server_yaw - self.body.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            self.body.yaw = (self.body.yaw + turn * (EASE_ALONG * dt).min(1.0)).rem_euclid(std::f32::consts::TAU);
        }
    }

    /// The reins, if they are due to go up the wire: on any change -- a jump
    /// at once, which is the change that cannot wait -- and every
    /// `REIN_RESEND` while they ask for anything; once more when they go
    /// slack, so the server stops too.
    pub fn rein_message(&mut self, now: Instant) -> Option<ClientMessage> {
        let reins = self.asked;
        let asking = reins.forward.abs() > 0.02 || reins.turn.abs() > 0.02 || reins.jump;
        let due = match self.sent {
            None => asking,
            Some((last, at)) => {
                let changed = (last.forward - reins.forward).abs() > 0.05
                    || (last.turn - reins.turn).abs() > 0.05
                    || last.gait != reins.gait
                    // The jump both ways: pressed at once, and let go at
                    // once, or a horse still told "jump" lands and jumps
                    // again until the next resend.
                    || last.jump != reins.jump;
                // Letting go is a change like any other, so it goes up
                // once; after that slack reins are silence.
                changed || (asking && now.saturating_duration_since(at) >= REIN_RESEND)
            }
        };
        if !due {
            return None;
        }
        self.sent = Some((reins, now));
        Some(ClientMessage::Rein {
            horse: self.horse,
            forward: reins.forward,
            turn: reins.turn,
            gait: reins.gait.to_wire(),
            jump: reins.jump,
        })
    }

    /// Whether the rider may get down now: the horse has as good as stopped.
    /// A rider who stepped off a galloping horse would be a fall nobody asked
    /// for, and a player told to rein in first is told by the horse.
    pub fn may_get_down(&self) -> bool {
        self.body.speed() < SLOW
    }
}

#[cfg(test)]
#[path = "horseback_tests.rs"]
mod tests;
