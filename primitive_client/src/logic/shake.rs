//! Camera motion that is not the player moving: the running bob, the
//! jolt of taking a hit, and the ground itself shaking.
//!
//! Both come out as a small offset added to the eye when the view matrix
//! is built, and *only* there. The break/place ray and the transform
//! sent to the server both read `Camera::position`, which this never
//! touches -- otherwise a cosmetic wobble would become aim wander, and a
//! player standing still would stream movement updates forever.
//!
//! ## Two different shapes
//!
//! **The stride** is periodic and predictable: a figure-of-eight traced
//! by the head, at a rate tied to how far the player has walked. It has
//! to be steady, because it is on screen continuously and anything
//! random reads as a fault.
//!
//! **Damage** is the opposite: a sharp kick that decays. It is measured
//! in *trauma* rather than amplitude, and the offset goes as the square
//! of it, which is the standard trick -- the shake fades away smoothly
//! instead of stopping dead while still visibly moving.
//!
//! **A recoil is a third shape, and it is neither of those.** A pick
//! meeting a rock face and a fall arriving at the floor are one push in
//! one direction, over in a fraction of a second; the trauma shake with
//! a smaller number in front of it would rattle the view, which reads as
//! the player being hit by their own tool. So [`Kick`] has a direction
//! and no oscillation at all: the view dips, and comes back. See
//! [`Shake::on_landing`].
//!
//! ## Walking bobs too now, and that is a setting
//!
//! It used to bob only while sprinting, on the argument that a bob on
//! screen essentially always is what makes head bob unpopular. The
//! argument is real and the conclusion was wrong: a walk with a
//! perfectly still head is the thing that makes a first-person game
//! read as a camera on rails rather than as a person. So a walk bobs at
//! `WALK_SHARE` of the sprint, and the players who cannot stand it get
//! the number itself -- `ClientSettings::view_bob`, zero for off.
//!
//! **Driven by distance, not by a clock**, and that is the bug this
//! shape exists to avoid: a bob advanced by `dt` goes on bobbing while
//! the player leans into a wall and goes nowhere, which is the classic
//! version of this effect done wrong. `speed * dt` is zero against a
//! wall, so the stride stops where the feet do.

use glam::Vec3;

/// Peak sideways travel of the head while sprinting, in blocks.
///
/// The four `RUN_` amplitudes below are all the sprint's, at
/// `view_bob = 1`. A walk takes `WALK_SHARE` of them and the setting
/// takes its own fraction of that, so what is on screen by default is
/// well under any of these numbers -- which is worth knowing before
/// reading one of them as "how much the view moves".
const RUN_SWAY: f32 = 0.070;
/// Peak vertical travel. Half the sway, so the head traces a flattened
/// figure of eight rather than a circle.
const RUN_BOB: f32 = 0.045;
/// Peak roll while sprinting, in radians (about 1.4 degrees).
///
/// The tilt, not the travel, is what a player actually sees. Six
/// centimetres of head movement against terrain metres away is nearly
/// pure parallax; a degree of roll moves every pixel on screen.
const RUN_ROLL: f32 = 0.024;
/// Peak pitch while sprinting -- the nod at each footfall.
const RUN_PITCH: f32 = 0.010;
/// Radians of stride phase per block travelled.
///
/// At the 8.8 blocks per second of a sprint this is about one and a
/// quarter strides a second, which is a run rather than a jog.
const RUN_PHASE_PER_BLOCK: f32 = 0.90;
/// How fast the bob winds up and down when you start or stop running.
/// Instant would snap the view; this takes about a fifth of a second.
const RUN_BLEND_PER_SEC: f32 = 6.0;
/// How much of the sprint's bob a walk gets.
///
/// **Not the whole of it, and not a tenth of it.** The sprint bob is
/// tuned to be felt -- it is the tell that says the stamina bar is
/// draining -- and a walk that bobbed as hard would leave the sprint
/// with nothing left to say. Half and a little more is enough for the
/// step to be *there* while still being obviously the quieter of the
/// two, which is the whole reason a walking bob is worth having: the
/// difference between the two gaits is information.
const WALK_SHARE: f32 = 0.55;

/// Trauma added by one point of damage.
///
/// Twenty points is a full health bar, so a hit that nearly kills you
/// tops out the shake while a scratch is a twitch.
const TRAUMA_PER_DAMAGE: f32 = 0.09;
/// Trauma shed per second. A hit is over in about half a second.
const TRAUMA_DECAY_PER_SEC: f32 = 2.2;
/// Offset at full trauma, in blocks.
const TRAUMA_AMPLITUDE: f32 = 0.22;
/// Peak angular kick at full trauma, in radians (about four degrees).
const TRAUMA_ANGLE: f32 = 0.070;
/// How fast the damage shake oscillates. High enough to read as a jolt
/// rather than a sway.
const TRAUMA_RATE: f32 = 27.0;

/// How far the ground's shaking moves the eye at full strength, in blocks,
/// and how far it rolls the view, in radians (about a degree and a half).
///
/// **A fourth shape, and not the damage shake with a smaller number**: a
/// quake is a world event, felt for seconds, and the trauma shake is a
/// half-second jolt at twenty-seven radians a second -- three seconds of
/// that read as the player being hit over and over. A quake is slower and
/// lower: a rumble under the feet at a few cycles a second, with the
/// sideways sway leading and the vertical following, and it does not
/// decay like a blow -- it swells, holds, and dies away over the seconds
/// the server said it lasts (`upheaval::Told::seconds`).
///
/// **Not behind `view_bob`**, for the trauma's reason turned round: the
/// shaking is how a player knows the ground moved, and a setting about
/// walking must not hide it.
const TREMOR_AMPLITUDE: f32 = 0.09;
const TREMOR_ANGLE: f32 = 0.026;
/// Radians of tremor phase a second: about two and a half shakes a second,
/// which is the rate a body on shaking ground is thrown about at.
const TREMOR_RATE: f32 = 15.0;
/// How long the shaking takes to swell and to die away, in seconds.
const TREMOR_EASE: f32 = 0.8;

// **A blow does not move the camera, and that is a decision, not an
// omission.** The recoil was here: a dip of 0.026 rad, a drop of 0.028
// blocks and a third of that in roll, played when the head arrived. It
// felt right for one swing and wrong for the twentieth -- mining is a
// rhythm of blows held down for minutes at a time, and a view that
// flinched on every one of them made a quarry tiring to look at. The
// jolt of landing and the shake of being hurt stay: those are events,
// not a rhythm. If it ever comes back it belongs behind a setting,
// off by default.
//
// What it was for, kept because the argument is still sound and the
// next person will make it again: a pick met a rock face and the only
// thing that moved was the arm, so the player read as a tripod the arm
// was bolted to. A degree and a half of dip, deliberately under the
// four degrees of `TRAUMA_ANGLE`, was the difference between swinging
// a tool and pressing a button. What killed it is the *rate*: three or
// four blows a second, held down for minutes.

/// The jolt of a landing at [`crate::audio::soundscape`]'s loudest fall,
/// in radians (about three degrees), how far it drops the eye, and how
/// long it takes.
///
/// **Twice as long as a blow, and that is the whole of what makes the
/// two read differently.** A tool stopping is an impact; a body arriving
/// is knees giving and straightening, which takes a third of a second
/// whatever the fall was. Shorter and a ten-block drop feels like
/// stubbing a toe.
const LANDING_ANGLE: f32 = 0.052;

/// **The one blow that does move the view: an axe biting into a trunk**
/// ("короткая отдача при попадании ... лёгкий толчок камеры"), how far it
/// tips the view back, how far it lifts the eye, and how long it takes.
///
/// Against the decision above, and kept inside what it asked of a recoil
/// that came back: a third of the old one's dip, a seventh of a second, a
/// chop into wood only -- not a pick at a rock face, not a spade, not a
/// knife at grass, so the quarry is as still as it was -- and scaled by the
/// player's own bob setting (`strength`), so whoever turned the bob off has
/// turned this off with it. A felling is a dozen blows, not a shift's
/// rhythm, and the bite is what tells an axe in a trunk from an axe in air.
const CHOP_ANGLE: f32 = 0.009;
const CHOP_RISE: f32 = 0.008;
const CHOP_SECONDS: f32 = 0.14;
const LANDING_DROP: f32 = 0.080;
const LANDING_SECONDS: f32 = 0.34;

/// One push of the view: a direction, and how much of it is left.
///
/// **No oscillation, unlike the trauma shake**, and no random phase: a
/// blow landing is one event with one direction, and the eye reads a
/// sine wave at this size as a wobble rather than as an impact. What it
/// shares with the trauma is the squared decay -- the push eases out
/// instead of being switched off while still visibly displaced.
#[derive(Clone, Copy, Default)]
struct Kick {
    /// 1 the moment it lands, 0 when it is over.
    left: f32,
    /// How many seconds the whole push lasts. Zero means there is none.
    span: f32,
    /// Radians at full: negative dips the view.
    pitch: f32,
    roll: f32,
    /// Blocks at full, along the camera's own up: negative drops the eye.
    rise: f32,
}

impl Kick {
    /// How much of the push is applied this instant, 0..1.
    fn amount(self) -> f32 {
        self.left * self.left
    }

    /// The tilt on screen right now, as a positive size. What two kicks
    /// are compared by; see [`Shake::push`].
    fn tilt(self) -> f32 {
        self.pitch.abs() * self.amount()
    }
}

pub struct Shake {
    /// Advances with distance travelled, not with time, so the bob stays
    /// in step with the stride when the player speeds up or stops.
    run_phase: f32,
    /// 0..1, how much of the stride bob is currently applied: nought
    /// standing, `WALK_SHARE` walking, one sprinting, and easing
    /// between them.
    run_blend: f32,
    /// 0..1, how much damage shake is left.
    trauma: f32,
    /// Advances with time while trauma lasts.
    trauma_phase: f32,
    /// The one-shot push a struck blow or a landing left -- see [`Kick`].
    ///
    /// **One slot and not a list.** Two of these overlapping would need
    /// their directions summed, and what a player would see of the sum
    /// is whichever was bigger; `push` keeps the bigger one and drops
    /// the other, which is the same picture for none of the bookkeeping.
    kick: Kick,
    /// The ground shaking (`tremor`): how hard, 0..1, how long it lasts in
    /// all, how much of that has gone by, and its own phase.
    tremor: f32,
    tremor_span: f32,
    tremor_age: f32,
    tremor_phase: f32,
    /// The player's `view_bob` setting, 0..1.
    ///
    /// **It scales the stride and not the trauma.** Turning the bob off
    /// is a statement about walking, not a request to stop noticing
    /// that something is eating you: a player who set this to zero and
    /// then stopped being told they were being hit would file that as a
    /// second bug.
    strength: f32,
}

impl Shake {
    /// `view_bob` is `ClientSettings::view_bob`: 0..1, zero for off.
    ///
    /// Taken at construction rather than read per frame because there is
    /// no screen that changes it while a world is open -- and a
    /// constructor that demands it is a constructor nobody can forget,
    /// which `Default` would have quietly allowed (at zero, i.e. the
    /// effect silently missing).
    pub fn new(view_bob: f32) -> Self {
        Self {
            run_phase: 0.0,
            run_blend: 0.0,
            trauma: 0.0,
            trauma_phase: 0.0,
            kick: Kick::default(),
            tremor: 0.0,
            tremor_span: 0.0,
            tremor_age: 0.0,
            tremor_phase: 0.0,
            strength: if view_bob.is_finite() {
                view_bob.clamp(0.0, 1.0)
            } else {
                0.0
            },
        }
    }

    /// Adds the jolt for `damage` points of health lost.
    pub fn on_damage(&mut self, damage: f32) {
        if damage <= 0.0 {
            return;
        }
        self.trauma = (self.trauma + damage * TRAUMA_PER_DAMAGE).clamp(0.0, 1.0);
    }

    /// The jolt of arriving at the floor, `hardness` being 0 for a step
    /// off a kerb and 1 for a fall that is about to cost health.
    ///
    /// **The same number the landing sound is played at**
    /// (`soundscape::LANDING_THRESHOLD` to `LANDING_FULL`), so the thump
    /// and the jolt are one event rather than two effects that each
    /// decided for themselves what counted as a hard landing.
    pub fn on_landing(&mut self, hardness: f32) {
        let hardness = if hardness.is_finite() { hardness.clamp(0.0, 1.0) } else { 0.0 };
        if hardness <= 0.0 {
            return;
        }
        self.push(Kick {
            left: 1.0,
            span: LANDING_SECONDS,
            pitch: -LANDING_ANGLE * hardness,
            roll: 0.0,
            rise: -LANDING_DROP * hardness,
        });
    }

    /// **The ground shaking under the player** for `seconds`, at `strength`
    /// 0..1 -- what the server says this player feels of a quake, from
    /// where they stand (`upheaval::for_listener`).
    ///
    /// A stronger shake replaces a weaker one; a weaker one arriving
    /// during a stronger is a foreshock under the main shock and is not
    /// news. The rumble before a quake and the quake itself are both this,
    /// at their two strengths.
    pub fn tremor(&mut self, strength: f32, seconds: f32) {
        let strength = if strength.is_finite() { strength.clamp(0.0, 1.0) } else { 0.0 };
        let seconds = if seconds.is_finite() { seconds.clamp(0.0, 30.0) } else { 0.0 };
        if strength <= 0.0 || seconds <= 0.0 {
            return;
        }
        if strength >= self.tremor_now() {
            self.tremor = strength;
            self.tremor_span = seconds;
            self.tremor_age = 0.0;
        }
    }

    /// How hard the ground is shaking this instant, 0..1: the strength
    /// eased in over `TREMOR_EASE`, held, and eased out at the end.
    pub fn tremor_now(&self) -> f32 {
        if self.tremor_span <= 0.0 || self.tremor_age >= self.tremor_span {
            return 0.0;
        }
        let ease = TREMOR_EASE.min(self.tremor_span * 0.5).max(0.01);
        let rise = (self.tremor_age / ease).min(1.0);
        let fall = ((self.tremor_span - self.tremor_age) / ease).min(1.0);
        self.tremor * rise.min(fall)
    }

    /// Takes a new push if it is at least as big as what is still on
    /// screen.
    ///
    /// **Both halves of that matter.** A tap on a rock face must not cut
    /// short the jolt of a ten-block fall, or landing hard and carrying
    /// on digging would swallow the landing; and a second blow must not
    /// be swallowed by the tail of the first, or a rhythm of blows would
    /// be one dip and then nothing.
    /// The axe bit into a trunk, `hardness` 0..1 by the head's heft. See
    /// `CHOP_ANGLE`.
    pub fn on_chop(&mut self, hardness: f32) {
        let hardness = if hardness.is_finite() { hardness.clamp(0.0, 1.0) } else { 0.0 } * self.strength;
        if hardness <= 0.0 {
            return;
        }
        self.push(Kick { left: 1.0, span: CHOP_SECONDS, pitch: CHOP_ANGLE * hardness, roll: 0.0, rise: CHOP_RISE * hardness });
    }

    fn push(&mut self, kick: Kick) {
        if kick.tilt() >= self.kick.tilt() {
            self.kick = kick;
        }
    }

    /// How much of the stride bob is on screen this frame, 0..1: the
    /// gait's own blend with the player's setting already in it.
    ///
    /// Its own function because `offset` and `angles` must not be able
    /// to disagree about it. They are two halves of one effect, and a
    /// setting applied to the travel but not to the tilt would turn the
    /// bob *off* into a bob that only rolls.
    fn stride(&self) -> f32 {
        self.run_blend * self.strength
    }

    /// How much damage shake is left, 0..1.
    ///
    /// The frame loop only needs `offset`; this is what the tests assert
    /// on, because "the shake decays and is bounded" is a statement
    /// about the trauma rather than about any one frame's offset.
    #[allow(dead_code)]
    pub fn trauma(&self) -> f32 {
        self.trauma
    }

    /// Advances both effects by one frame.
    ///
    /// `speed` is the player's horizontal speed in blocks per second,
    /// `footed` whether they are on the ground under their own power,
    /// and `running` whether that is a sprint -- the bob is a footfall,
    /// so it stops in mid-air and while swimming, and the two flags are
    /// separate because a walk bobs less than a sprint rather than not
    /// at all.
    ///
    /// `speed` is checked here as well as by the caller, so "a player
    /// pushing into a wall does not bob" is a property of this type on
    /// its own and not of the one line that happens to call it.
    pub fn update(&mut self, dt: f32, speed: f32, footed: bool, running: bool) {
        let dt = dt.clamp(0.0, 0.1);

        let target = if !footed || speed <= 0.1 {
            0.0
        } else if running {
            1.0
        } else {
            WALK_SHARE
        };
        let blend_step = RUN_BLEND_PER_SEC * dt;
        self.run_blend += (target - self.run_blend).clamp(-blend_step, blend_step);
        self.run_blend = self.run_blend.clamp(0.0, 1.0);
        // Phase follows distance, so the stride stays in step with the
        // ground rather than racing ahead while the player slows down --
        // and only while there is a stride to be in step with. A jump
        // and a fall cover ground at speed and take no steps doing it,
        // and a phase that ran on through them would land the player
        // mid-stride from a waveform nothing on screen was moving to.
        if target > 0.0 {
            self.run_phase = (self.run_phase + speed * dt * RUN_PHASE_PER_BLOCK)
                .rem_euclid(std::f32::consts::TAU);
        }

        if self.trauma > 0.0 {
            self.trauma = (self.trauma - TRAUMA_DECAY_PER_SEC * dt).max(0.0);
            self.trauma_phase =
                (self.trauma_phase + TRAUMA_RATE * dt).rem_euclid(std::f32::consts::TAU);
        } else {
            self.trauma_phase = 0.0;
        }

        if self.tremor_span > 0.0 {
            self.tremor_age += dt;
            self.tremor_phase = (self.tremor_phase + TREMOR_RATE * dt).rem_euclid(std::f32::consts::TAU * 64.0);
            if self.tremor_age >= self.tremor_span {
                self.tremor = 0.0;
                self.tremor_span = 0.0;
                self.tremor_age = 0.0;
            }
        }

        // **Straight to zero, and the slot cleared with it.** The push
        // has to end *exactly* at nothing rather than at a millionth of
        // a radian: `push` compares against what is left, and a kick
        // that never quite finished would go on refusing quiet ones for
        // the rest of the session.
        if self.kick.span > 0.0 {
            self.kick.left -= dt / self.kick.span;
            if self.kick.left <= 0.0 {
                self.kick = Kick::default();
            }
        }
    }

    /// The offset to add to the eye this frame.
    ///
    /// `right` and `up` are the camera's own axes, so the bob sways
    /// across the view rather than along a fixed world axis -- otherwise
    /// running north and running east would look different.
    pub fn offset(&self, right: Vec3, up: Vec3) -> Vec3 {
        let mut offset = Vec3::ZERO;

        let stride = self.stride();
        if stride > 0.0 {
            // Vertical at twice the rate of horizontal: one dip per
            // footfall, one sway per pair of them.
            //
            // **Both are sines of the phase and neither carries a phase
            // offset**, so the whole stride passes through the
            // un-bobbed view at every footfall -- see
            // `the_stride_passes_through_the_still_view_at_every_footfall`.
            // The vertical was a cosine, which is what made this an arc
            // the head swept back and forth rather than the figure of
            // eight the module doc has always claimed: `cos 2p` is
            // `1 - 2 sin^2 p`, a parabola in the sway, and a parabola is
            // not a figure of anything.
            let sway = self.run_phase.sin() * RUN_SWAY;
            let bob = (self.run_phase * 2.0).sin() * RUN_BOB;
            offset += (right * sway + up * bob) * stride;
        }

        if self.trauma > 0.0 {
            // Squared, so the shake eases out instead of being switched
            // off while still visibly moving.
            let amount = self.trauma * self.trauma * TRAUMA_AMPLITUDE;
            let x = self.trauma_phase.sin();
            let y = (self.trauma_phase * 1.7 + 1.3).sin();
            offset += (right * x + up * y) * amount;
        }

        // The recoil rides the camera's own up for the same reason the
        // stride rides its right: a dip has to be a dip whichever way
        // the player is facing.
        if self.kick.span > 0.0 {
            offset += up * (self.kick.rise * self.kick.amount());
        }

        let tremor = self.tremor_now();
        if tremor > 0.0 {
            // Two rates that never line up, so the shaking does not settle
            // into an orbit the eye can follow; the sideways one larger,
            // because ground shakes across before it heaves.
            let phase = self.tremor_phase;
            let across = (phase).sin() * 0.7 + (phase * 2.3 + 0.4).sin() * 0.3;
            let heave = (phase * 1.37 + 1.1).sin() * 0.5;
            offset += (right * across + up * heave) * (tremor * TREMOR_AMPLITUDE);
        }

        offset
    }

    /// The angular offset this frame, as (pitch, yaw, roll) in radians.
    ///
    /// This is the half of the effect the player actually notices; see
    /// `Camera::shake_angles`.
    pub fn angles(&self) -> Vec3 {
        let mut angles = Vec3::ZERO;

        let stride = self.stride();
        if stride > 0.0 {
            // Roll rides *with* the sway rather than a quarter turn
            // ahead of it: the body tilts toward the leg it is standing
            // on, and it is upright at the moment both feet pass.
            //
            // The quarter-turn lead that used to be here made the tilt
            // peak as the head crossed the middle, which is a
            // defensible reading of a stride and has one consequence
            // that is not: the phase where the head is level is then a
            // phase where the view is rolled, so the stride never
            // passes through the picture the crosshair implies. A
            // player who stops walking at that instant sees the world
            // straighten under a still crosshair.
            let roll = self.run_phase.sin() * RUN_ROLL;
            // Pitch nods once per footfall, so at twice the sway rate.
            let pitch = (self.run_phase * 2.0).sin() * RUN_PITCH;
            angles += Vec3::new(pitch, 0.0, roll) * stride;
        }

        let tremor = self.tremor_now();
        if tremor > 0.0 {
            let phase = self.tremor_phase;
            angles += Vec3::new((phase * 1.1 + 0.3).sin() * 0.4, 0.0, (phase * 0.83).sin()) * (tremor * TREMOR_ANGLE);
        }

        if self.trauma > 0.0 {
            let amount = self.trauma * self.trauma * TRAUMA_ANGLE;
            // Three different rates, so the kick does not resolve into a
            // clean circle the eye can follow.
            angles += Vec3::new(
                (self.trauma_phase * 1.3).sin(),
                (self.trauma_phase * 0.9 + 2.1).sin(),
                (self.trauma_phase * 1.6 + 0.7).sin(),
            ) * amount;
        }

        // **Not scaled by the `view_bob` setting**, for the reason the
        // trauma is not: turning the bob off is a statement about
        // *walking*, and a player who turned it off and then stopped
        // being told that their pick had landed or that the floor had
        // arrived would file that as a second bug. No yaw, unlike the
        // trauma: a push that turned the view sideways would read as the
        // mouse having moved.
        if self.kick.span > 0.0 {
            let amount = self.kick.amount();
            angles += Vec3::new(self.kick.pitch * amount, 0.0, self.kick.roll * amount);
        }

        angles
    }
}

#[cfg(test)]
#[path = "shake_tests.rs"]
mod tests;
