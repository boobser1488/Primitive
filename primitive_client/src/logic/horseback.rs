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
//!
//! ## Why "along it only when slow" was not enough
//!
//! "Когда на лошади еду меня телепортирует." Along the line nothing was eased
//! at speed at all, so anything that made the server's horse go a different
//! distance than this one -- and three things do -- piled up, unbounded,
//! until the prediction was `SNAP_BEYOND` (four blocks) from the server's
//! horse and was thrown onto it: a rider put four blocks back, at a gallop,
//! again and again. Measured against a server in
//! `a_ride_against_a_slow_server_a_hitching_client_or_a_slow_wire_never_jumps`,
//! twenty seconds of riding:
//!
//! * **a server whose ticks overrun** steps its world by the tick it meant to
//!   take (`MissedTickBehavior::Delay`), so at four fifths of the wall's pace
//!   its horse gallops at 8.8 while this one galloped at 11: 26 jumps of up
//!   to 4.2 blocks;
//! * **a client frame that hitches** is clamped to a tenth of a second, so a
//!   frame of 0.4 s lost 0.3 s of gallop the server did not lose: 26 jumps of
//!   up to 6.7;
//! * **a 150 ms wire** puts the server's horse 0.3 s of gallop behind as a
//!   matter of course -- 3.3 blocks -- and the turns of a bend took it over
//!   the four: 14 jumps of 4.3.
//!
//! Two things answer them, and the measured numbers after are zero jumps in
//! every one. **The prediction runs at the server's pace** (`pace`): the
//! server's ticks heard against this client's own clock, over the last two
//! seconds, say how many server seconds go by a client second, and the horse
//! is stepped by that many. A slow server's horse is ridden slow, which is
//! the truth of it, and a frame the clamp shortened is made good over the
//! next two seconds instead of being a gap. **And the along-track error is
//! eased at any speed past a lead the wire can explain** (`LEAD_SECONDS`):
//! the prediction may be ahead of the server by what a round trip covers,
//! and never needs to be behind it; what is beyond either is eased, not
//! snapped. The snap is measured on what is left over too, so a slow wire
//! is no longer a teleport by its lag alone.
//!
//! Rejected: **velocity on the animal's snapshot**, the raft's answer, for
//! the wire's sake (above); and **easing the whole along-track error at
//! speed**, which is the rubber band the module note is about -- a gallop
//! held a round trip back.
//!
//! ## Why the horse is not on the walker's clock
//!
//! The pace made good what the clamp took from a frame -- but at a half
//! again at the most (`PACE_RANGE`), and the easing took up the rest at
//! `EASE_ALONG` of the *clamped* step: a twentieth of the error a frame,
//! however much longer than a sixtieth the frame had really been. One
//! hitch it could absorb; a *run* of long frames lost ground to the
//! server's horse faster than both together could give it back, the
//! server's horse drew away down the line to `SNAP_BEYOND`, and the rider
//! was thrown onto it -- four blocks and more, again and again. The
//! nightly scenarios on a machine full of other builds threw the rider
//! 4.37 to 4.86 blocks four nights in four; frames four sixtieths long, made
//! the same on every run (`a_rider_whose_frames_run_four_times_long_...`),
//! threw it 5.1; and `run`, whose clamp is a tenth, does the same to a
//! phone in a run of frames past a quarter of a second
//! (`a_run_of_long_frames_or_a_long_stall_never_throws_the_rider`).
//!
//! **The horse is carried by the frame's own length** (`predict`'s `took`),
//! a server tick at a time when it is long (`STEP_MOST`), up to
//! `LONGEST_FRAME`. The clamp was never the horse's to need: it is there so
//! that a walker, whom this client moves and the server only checks, is not
//! put through the floor or billed for speed by one long frame. The horse
//! is the server's, which moved it by the wall the whole time; carried the
//! same way, it is where that horse is, and the eye moves exactly as far
//! as a long frame moved everything else in the world. The rider's
//! transforms then cover what the server's horse covered in the same wall
//! time, which is what the anticheat's rider budget (`MOUNTED_SPEED`)
//! already allowed -- it is not loosened by a hair, and nothing on the
//! server changed. The pace stays, for what it was first for: a server
//! slower than the wall, and the time a frame past `LONGEST_FRAME` loses.
//!
//! Rejected: **a ceiling on the pace raised to what the frames say**
//! (`took / dt`). It mends a steady run of long frames and keeps the clock
//! that lost the time: the pace is an average over two seconds, so frames
//! that come long and short by turns -- a phone's -- were ridden at the
//! average, short of the wall on the long ones and held to a half again on
//! the short. And **a stronger easing** -- the error put right faster --
//! moves the horse onto the server's without its turn: in a bend the
//! prediction would be dragged along a curve it had not yet steered.

use std::collections::VecDeque;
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
/// **How far behind the prediction the server's horse may be along its
/// line before that is eased at speed**, in seconds of the horse's pace: a
/// round trip on a slow wire, a tick, and a frame. Past it the difference is
/// not lag but disagreement (`predict`).
pub const LEAD_SECONDS: f32 = 0.45;
/// ...and the hair either way that is never eased, in blocks: where two
/// clocks happen to sample one stride. The server's horse ahead of this one
/// by more than this is always wrong -- the prediction is the one that heard
/// the reins first -- and is eased at once.
pub const LEAD_SLACK: f32 = 0.3;
/// The span of this client's clock the server's pace is measured over
/// (`Horseback::pace`), and the shortest that is believed.
pub const PACE_WINDOW: f64 = 2.0;
pub const PACE_LEAST_SPAN: f64 = 0.5;
/// How far the pace may go either side of one: a server at a quarter of the
/// wall is a server in trouble, and half again is as fast as a hitch's lost
/// frames are made up -- a gallop at one and a half is still inside what
/// the anticheat lets a rider have for a moment (`MOUNTED_SPEED`'s burst).
pub const PACE_RANGE: (f32, f32) = (0.25, 1.5);
/// A gap between two ticks heard longer than this, in server seconds, is not
/// a pace but a stop -- a client asleep, a server stalled -- and the window
/// starts again from it rather than make up a second of gallop at once.
pub const PACE_GAP: f32 = 0.5;
/// How fast the pace is eased onto what was measured, per second: slow
/// enough that a gallop does not surge on one late packet.
pub const PACE_EASE: f32 = 1.5;
/// **The longest frame the horse is carried through**, in seconds. Past it
/// the frame is not a frame but a stop -- a window dragged, a machine gone
/// to sleep -- the server's horse has gone slack under reins nobody resent
/// (its `REINS_TIMEOUT`, a second), and galloping this one on for all of it
/// would be guessing; it is carried this far, and the snapshots after put
/// it right. The same half second as `PACE_GAP`, which is the same
/// judgement read off the server's ticks rather than this client's frames.
pub const LONGEST_FRAME: f32 = PACE_GAP;
/// The most of a horse's time one `horse::step` is handed while a long
/// frame is carried through: the server's own tick, so a horse carried a
/// third of a second in one frame meets a bank a twentieth at a time, as
/// the server's horse met it, and not in one stride through it.
pub const STEP_MOST: f32 = 0.05;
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
    /// Seconds of this client's own clock the prediction has been stepped
    /// by, as the frame handed them in: what the server's ticks are measured
    /// against.
    clock: f64,
    /// The server's ticks heard, newest last, with the clock each was heard
    /// at: the last `PACE_WINDOW` of them.
    heard: VecDeque<(u64, f64)>,
    /// **Server seconds to a second of this client's clock**, eased: what
    /// the horse is stepped by. See the module note.
    pace: f32,
    /// ...and what the ticks heard last said it is, which `pace` is eased to.
    target_pace: f32,
    /// **How far the drawn horse and the eye on it trail the horse's feet
    /// up a lip**, the walker's own step easing (`physics::StepEase`).
    ///
    /// `horse::step` climbs a lip in one frame -- a quarter of a block, a
    /// half, a whole one -- and the eye went up with it in that frame: over
    /// the generator's slopes, laid a quarter at a time, a trot was a
    /// staircase of jolts four to a block, and the horse in front of the
    /// eye jumped up the same quarter with it. Only what is drawn trails:
    /// the saddle the server is told about and the aim are where the horse
    /// is, as they are for a walker.
    climb: crate::logic::physics::StepEase,
    /// How far round from the horse the rider's look was held last frame,
    /// in radians: what `carry_look` measures this frame's mouse from.
    look: Option<f32>,
    /// **The horse's speed over the last `LEAD_SECONDS` of this client's
    /// clock**, newest last: what the server's horse, a round trip behind,
    /// may still be doing. See "Why a horse stopped under its rider is not
    /// pulled back" in `predict`.
    strides: VecDeque<(f64, f32)>,
}

impl Horseback {
    /// **The rider's look, carried round with the horse and held within
    /// what a body in a saddle can turn** (`player_pose::RIDER_LOOK`): the
    /// neck, and the shoulders twisting on hips that sit the horse's way.
    /// Called once a frame after `predict`, with the horse's yaw before it,
    /// on the camera the mouse has already turned.
    ///
    /// "Крутить головой можно на 360." Nothing held the look at all: a
    /// rider could turn the camera right round behind them, through their
    /// own back -- a wall of rucksack across the screen -- while everybody
    /// else saw the whole figure swing round to sit the horse backwards.
    ///
    /// **At the stop the look stays at the stop**, the way Minecraft holds a
    /// boat's: the mouse pushing further does nothing, and coming back off
    /// it answers at once. Weighed against two others:
    ///
    /// * *The horse turned by the look past the stop* -- rejected: the keys
    ///   steer here (`reins_from_keys`), and a horse that also answered the
    ///   mouse would answer two riders, wheeling under somebody who only
    ///   glanced behind.
    /// * *A soft stop*, the look slowed toward the edge -- rejected: a look
    ///   that moves less than the mouse in the middle of its range is a
    ///   mouse that has lost its feel; a hard edge is one surprise, where it
    ///   belongs.
    ///
    /// **Measured from last frame's held look, not afresh**: a flick of the
    /// mouse past the stop and on round further than the gap behind --
    /// more than two right angles in a frame on a fast mouse -- read afresh
    /// was a look already inside the reach *on the other side*, and the
    /// camera went through the back of the head in one frame.
    pub fn carry_look(&mut self, yaw_before: f32, camera_yaw: &mut f32) {
        use crate::logic::player_pose::{shortest_turn, RIDER_LOOK};
        // **The view turns with the horse**, as it turns with a raft's deck
        // (`Riding::carry_player`): without it the horse came round under a
        // rider whose view stayed put.
        *camera_yaw += shortest_turn(yaw_before, self.body.yaw);
        let wanted = shortest_turn(self.body.yaw, *camera_yaw);
        let wanted = self.look.map_or(wanted, |last| last + shortest_turn(last, wanted));
        let held = wanted.clamp(-RIDER_LOOK, RIDER_LOOK);
        *camera_yaw += held - wanted;
        self.look = Some(held);
    }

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
            clock: 0.0,
            heard: VecDeque::new(),
            pace: 1.0,
            target_pace: 1.0,
            climb: crate::logic::physics::StepEase::default(),
            look: None,
            strides: VecDeque::new(),
        }
    }

    /// Server seconds to a second of this client's clock, as the horse is
    /// being stepped now: what the tests ask.
    #[cfg(test)]
    pub fn pace(&self) -> f32 {
        self.pace
    }

    /// What the ticks heard say the pace is, if they span enough to say.
    fn measured_pace(&self, tick_seconds: f32) -> Option<f32> {
        let (&(first, at), &(last, now)) = (self.heard.front()?, self.heard.back()?);
        let span = now - at;
        if span < PACE_LEAST_SPAN || last <= first {
            return None;
        }
        let pace = (last - first) as f64 * f64::from(tick_seconds) / span;
        Some((pace as f32).clamp(PACE_RANGE.0, PACE_RANGE.1))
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

    /// How far below its feet the horse is drawn, and the eye on it, while
    /// a climb is eased in (`climb`).
    pub fn view_lag(&self) -> f32 {
        self.climb.lag()
    }

    /// Where the horse is drawn: its feet, less the climb not yet shown.
    pub fn drawn_feet(&self) -> DVec3 {
        self.feet() - DVec3::Y * f64::from(self.climb.lag())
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

    /// The server's horse in a snapshot, if it is there; `tick` the server
    /// tick the snapshot was built on, and `tick_seconds` how long one is,
    /// for the pace (`pace`).
    pub fn server_saw(&mut self, tick: u64, tick_seconds: f32, states: &[EntityState]) {
        if self.heard.back().is_none_or(|&(last, _)| tick > last) {
            // **Every tick heard in one frame is one reading**: the newest of
            // them, at the frame's clock. A frame a third of a second long
            // hears six or seven ticks at once, all stamped with the same
            // clock; kept apart, the window began at the *oldest* of a
            // batch and ended at the newest of another, counted the spread
            // of a whole batch as time the server ran while this clock did
            // not -- and rode frames of 0.45 s at a pace of 1.2, a fifth
            // faster than the server's horse, until a bend took the two
            // `SNAP_BEYOND` apart and the rider was thrown onto it every
            // frame after. At sixty frames a second a batch was one tick and
            // nothing showed.
            match self.heard.back_mut() {
                Some(newest) if newest.1 == self.clock => newest.0 = tick,
                _ => {
                    if self.heard.back().is_some_and(|&(last, _)| (tick - last) as f32 * tick_seconds > PACE_GAP) {
                        self.heard.clear();
                    }
                    self.heard.push_back((tick, self.clock));
                }
            }
            while self.heard.len() > 2 && self.heard.front().is_some_and(|&(_, at)| self.clock - at > PACE_WINDOW) {
                self.heard.pop_front();
            }
        }
        if let Some(pace) = self.measured_pace(tick_seconds) {
            self.target_pace = pace;
        }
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
    ///
    /// **`took` is the frame's own length, as the wall had it** -- not the
    /// step the walker is handed, which `run` clamps to a tenth of a second.
    /// See "Why the horse is not on the walker's clock" in the module note.
    pub fn predict<F>(&mut self, reins: Reins, block: &F, took: f32)
    where
        F: Fn(i32, i32, i32) -> Option<BlockId>,
    {
        let dt = if took.is_finite() { took.clamp(0.0, LONGEST_FRAME) } else { 0.0 };
        // A rider getting down has let the reins go: the horse is brought to
        // a stand, and the server's with it, since these are what it is sent.
        let reins = if self.down.is_some() { Reins::SLACK } else { reins };
        self.asked = reins;
        // **At the server's pace** (the module note): the client's clock is
        // what the ticks are measured against, the horse is stepped by what
        // that many server seconds would do.
        if dt > 0.0 {
            self.clock += f64::from(dt);
            self.pace += (self.target_pace - self.pace) * (PACE_EASE * dt).min(1.0);
        }
        let (was, grounded) = (self.body.y, self.body.on_ground);
        // A long frame a server tick at a time (`STEP_MOST`); an ordinary
        // one, shorter than a tick, in one step as it always was.
        let span = dt * self.pace;
        let steps = (span / STEP_MOST).ceil().max(1.0) as u32;
        for _ in 0..steps {
            horse::step(&mut self.body, reins, self.fettle, block, span / steps as f32);
        }
        // A lip climbed this frame: up in one go, from the ground to the
        // ground. A jump leaves the ground and a fall is gravity's own ease.
        let rose = (self.body.y - was) as f32;
        if grounded && self.body.on_ground && rose > 0.01 {
            self.climb.feet_moved(rose);
        }
        if dt > 0.0 {
            self.climb.settle(dt);
            self.strides.push_back((self.clock, self.body.speed()));
            while self.strides.front().is_some_and(|&(at, _)| self.clock - at > f64::from(LEAD_SECONDS)) {
                self.strides.pop_front();
            }
        }
        let Some((server, server_yaw)) = self.server else {
            return;
        };
        let here = self.feet();
        let error = server - here;
        let (fx, fz) = self.body.forward();
        let along = error.x * f64::from(fx) + error.z * f64::from(fz);
        // Up only with its feet on the ground: in the air the prediction has
        // jumped a round trip before the server's horse did, and easing the
        // two heights together would flatten every jump into a stumble.
        let up = if self.body.on_ground { error.y } else { 0.0 };
        let across = DVec3::new(error.x - along * f64::from(fx), up, error.z - along * f64::from(fz));
        // **Along the line, what a round trip does not explain** (the module
        // note): the server's horse may be behind by `LEAD_SECONDS` of the
        // pace and a hair, and never ahead by more than the hair. Slowed, the
        // whole of it, as before -- a standing horse is where the server has
        // it.
        //
        // **Why a horse stopped under its rider is not pulled back.** "Лошадь
        // иногда отталкивает назад." Both of those were read off the speed
        // *now*, and the server's horse is not doing what this one does now:
        // it is a round trip behind, doing what this one did a round trip
        // ago. A horse that trots into a ditch meets the far bank before it
        // has come down, and balks -- a horse in the air climbs nothing --
        // so for a frame it stands; and a standing horse had the whole of
        // its lag eased in, toward a server's horse still trotting up behind
        // it. Against a held key it went back a quarter of a block, measured
        // on a server on its own clock, and crept up to the bank again; in
        // a ford pressed against a bank too high, the same easing shuffled
        // it back a hair every few frames for as long as the key was held;
        // and a horse that had walked up out of the water on the frame
        // before the server's was drawn back over the lip and dropped in
        // again. So **the lag allowed is the pace of the last round trip**
        // (`strides`), which is the pace the server's horse may still be
        // making good, and **the whole error is eased only under a rider
        // who is not asking the horse on**: one being brought to a stand,
        // or standing, is the horse the server has to the hair, and one
        // pushed on against a bank is one the server's horse is about to
        // catch up with.
        //
        // Rejected: **the server's horse's own speed off its snapshots**,
        // which is the truth of whether it is still coming -- but read off
        // two positions a tick apart it is the snapshots' jitter, and it
        // says nothing until a second one has come. And **a longer
        // `LEAD_SECONDS`**: the lag allowed at a steady gallop is right, and
        // it is the speed it was multiplied by that was wrong.
        let recent = self.strides.iter().fold(self.body.speed(), |most, &(_, speed)| most.max(speed));
        let asking_on = reins.forward > 0.05;
        let slow = self.body.speed() < SLOW && !asking_on;
        let lead = f64::from(recent * LEAD_SECONDS + LEAD_SLACK);
        let beyond = if slow {
            along
        } else if along < -lead {
            along + lead
        } else if along > f64::from(LEAD_SLACK) {
            along - f64::from(LEAD_SLACK)
        } else {
            0.0
        };
        let ahead = DVec3::new(f64::from(fx), 0.0, f64::from(fz));
        // **The snap is for what is left over**, not for the lag: measured on
        // the whole error, a gallop on a wire with a 150 ms round trip was
        // four blocks from the server's horse by its lag alone, and was thrown
        // onto it at every bend.
        let wrong = across + ahead * beyond;
        if wrong.length() > f64::from(SNAP_BEYOND) || !error.is_finite() {
            self.body.x = server.x;
            self.body.y = server.y;
            self.body.z = server.z;
            self.body.yaw = server_yaw;
            self.body.vx = 0.0;
            self.body.vz = 0.0;
            self.body.vy = 0.0;
            self.body.turning = 0.0;
            // Standing if the server's horse was standing there, and not
            // otherwise: a horse thrown onto one in the middle of a jump
            // is in the air (see `ease_by` for what saying so costs).
            self.body.on_ground = !horse::fits(server.x, server.y - 0.02, server.z, block);
            return;
        }
        let k_across = f64::from((EASE_ACROSS * dt).min(1.0));
        let k_along = f64::from((EASE_ALONG * dt).min(1.0));
        let step = across * k_across + ahead * beyond * k_along;
        self.ease_by(step, block);
        // The yaw is eased the same way, a little at a time, so a horse the
        // server turned is turned under the rider rather than swapped.
        // Slowed, whatever the reins ask, as it always was: the turn is
        // not what pushed a rider back.
        if self.body.speed() < SLOW {
            let turn = (server_yaw - self.body.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            self.body.yaw = (self.body.yaw + turn * (EASE_ALONG * dt).min(1.0)).rem_euclid(std::f32::consts::TAU);
        }
    }

    /// **The easing's move, made the way a horse moves**: never up off the
    /// ground into the air, up a step only by stepping onto it, and never
    /// saying it stands where it does not.
    ///
    /// It was one move, taken whole where the horse fitted and not at all
    /// where it did not, and an error up was eased in at once like an error
    /// across. The paddock scenario found both halves of that wrong at its
    /// gate, where a horse steered a hand too wide walks up the dry-stone
    /// course beside the gap:
    ///
    /// * **The server's horse up the course and this one not**: the error up,
    ///   eased a tenth of a block a frame, lifted a horse standing on the
    ///   turf into the air beside the course, still saying it stood. A
    ///   transform sent on that frame rose, claimed ground, and had air under
    ///   its hooves -- "claimed ground contact while ascending over air" --
    ///   and the server took the rider off (3 runs in 30). And the frames it
    ///   did not, the horse fell back, was lifted again, and reached the
    ///   course in the air, where `horse::step` does not climb: it balked
    ///   at the foot of what the server's horse had walked up.
    /// * **This one up it and the server's not**: the move down was into the
    ///   course, did not fit, and was refused whole -- the across and along
    ///   with it -- so a horse that stopped there stayed a block from the
    ///   server's for good ("stopped 1.06 blocks from the server's").
    ///
    /// So the move is tried whole; then without its height, which is across
    /// and along as they are and leaves gravity to take the horse down off a
    /// step it was eased over the edge of; and last, if the server's horse is
    /// higher and this one stands, as a step up (`horse::step_up_to`) --
    /// `horse::step`'s own rule, so the horse is eased up only onto what it
    /// could have walked up itself.
    ///
    /// Rejected: **the anti-cheat's ground probe widened for a rider** -- it
    /// was right. The horse it was told about really was in the air and
    /// really was rising; widening the probe would have let a client that
    /// says "on the ground" climb beside any wall. And **the error up not
    /// eased at all**: a horse that came down a step the server's had not
    /// would then never be put back up it short of the four-block snap.
    fn ease_by<F>(&mut self, step: DVec3, block: &F)
    where
        F: Fn(i32, i32, i32) -> Option<BlockId>,
    {
        let (x0, y0, z0) = (self.body.x, self.body.y, self.body.z);
        let (x, z) = (x0 + step.x, z0 + step.z);
        let standing = self.body.on_ground;
        let into_the_air = |y: f64| standing && y > y0 && horse::fits(x, y - 0.02, z, block);
        let whole = y0 + step.y;
        let to = if horse::fits(x, whole, z, block) && !into_the_air(whole) {
            Some(whole)
        } else if horse::fits(x, y0, z, block) {
            Some(y0)
        } else if standing && step.y > 0.0 {
            horse::step_up_to((x0, y0, z0), (x, z), horse::STEP_UP, block)
        } else {
            None
        };
        if let Some(y) = to {
            // A step come up by easing is shown coming up, like one walked.
            if y > y0 + 0.01 {
                self.climb.feet_moved((y - y0) as f32);
            }
            self.body.x = x;
            self.body.y = y;
            self.body.z = z;
        }
        if self.body.on_ground && horse::fits(self.body.x, self.body.y - 0.02, self.body.z, block) {
            self.body.on_ground = false;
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
