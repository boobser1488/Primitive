//! The player's own shield and bow, and what a blow on them just did --
//! ahead of the server.
//!
//! ## What is predicted, and why
//!
//! The server decides whether the shield was up when a blow arrived, how
//! long the string was drawn, and where an arrow went (`logic::fight` and
//! `logic::arrows` there). What this side does is make each of those feel
//! immediate:
//!
//! * **the shield** goes up on the frame the key does -- the walk slows,
//!   the tank starts to drain, the arm comes up on screen -- and the server
//!   is told in the same frame, so the two agree within a round trip;
//! * **the draw** grows on screen as the button is held, and the arrow
//!   leaves the string when it is let go, **flown here** by the same
//!   `archery::Flight` the server flies: the one this player loosed is in
//!   the air on the frame the fingers open, not a round trip later
//!   (`flights`), and the server's copy of that one shot is not drawn
//!   while ours is (`entities::Entities::set_own_arrows`);
//! * **a blow taken** (`ServerMessage::Struck`) dazes the head, knocks the
//!   shield arm down, shoves the body and jolts the view at once -- the
//!   limp's argument: a correction twenty times a second is a player being
//!   dragged, not a player reeling.
//!
//! What is not predicted is the blow itself: whether it lands is the
//! server's, and the view does not flinch before the server says it did.

use std::time::{Duration, Instant};

use glam::Vec3;
use primitive_shared::archery::{Flight, Landed};
use primitive_shared::arms;
use primitive_shared::injury::Part;
use primitive_shared::protocol::{ClientMessage, ServerMessage};
use primitive_shared::types::BlockId;

/// How long the view's jolt from a blow lasts, in seconds.
pub const JOLT_SECONDS: f32 = 0.35;

/// How long another body's flinch lasts, in seconds.
pub const FLINCH_SECONDS: f32 = 0.3;

/// What a drawn bow leaves of the walk: an archer at full draw steps, and
/// does not stride.
pub const DRAWN_PACE: f32 = 0.55;

/// How long an arrow this client loosed is drawn stuck where it landed
/// before the server's own copy is trusted to be there, in seconds. Past a
/// round trip on any connection anybody plays on.
const LANDED_SHOWN: f32 = 1.0;

/// An arrow this player loosed, flown here ahead of the server.
#[derive(Debug, Clone, Copy)]
pub struct Predicted {
    pub flight: Flight,
    pub block: BlockId,
    /// Seconds since it stopped, if it has.
    pub landed: Option<f32>,
    /// Where it is drawn from, less where it is: where the arrow on the
    /// drawn bow in the hand was (`hand::loosed_from`), turned into the
    /// world. See [`Predicted::drawn_at`].
    pub from: glam::DVec3,
    /// Which shot this is, counted from one this session: what the server's
    /// copy of it is paired with (`entities::Entities::set_own_arrows`).
    pub shot: u32,
}

/// How long a loosed arrow takes to leave the bow's place on the screen
/// for its own flight, in seconds.
const LEAVES_THE_BOW: f32 = 0.12;

impl Predicted {
    /// **Where this arrow is drawn: leaving the bow, not the crosshair.**
    /// A flight starts on the line of sight, a little ahead of the eye
    /// (`archery::NOCK_AHEAD`), because that is where it has to go -- and
    /// an arrow flying straight away from the eye is seen end-on, a dot of
    /// fletching shrinking into the crosshair. So the moment the fingers
    /// open, the arrow that vanished off the string had nothing on the
    /// screen to have become. It is drawn from where the arrow on the
    /// drawn bow was (`hand::loosed_from`) instead, and closes onto its own
    /// flight within [`LEAVES_THE_BOW`] -- four blocks out -- so it is seen
    /// to leave the bow, and is where it really is long before it could hit anything.
    /// Only the picture: the flight, and what it hits, are the flight's.
    pub fn drawn_at(&self) -> glam::DVec3 {
        let at = glam::DVec3::new(self.flight.at.0, self.flight.at.1, self.flight.at.2);
        let t = (self.flight.age / LEAVES_THE_BOW).clamp(0.0, 1.0);
        let left = 1.0 - t * t * (3.0 - 2.0 * t);
        at + self.from * f64::from(left)
    }
}

/// What the hands want this frame, read off the keys, the buttons on the
/// glass and the pack by the frame (`frame::arms`).
#[derive(Debug, Clone, Copy, Default)]
pub struct Wants {
    /// The guard is held: the shield key, the shield button, or the use
    /// button with the shield itself in the hand.
    pub guard: bool,
    /// The draw is held: the use button (or the bow's own button) with a
    /// bow in the hand.
    pub draw: bool,
    /// A shield in the belt, and what it is.
    pub shield: Option<BlockId>,
    /// A bow in the hand, and what it is.
    pub bow: Option<BlockId>,
    /// An arrow anywhere in the pack.
    pub arrow: Option<BlockId>,
    /// A swing is under way: the shield waits for it (`fight::Fighter::raise`).
    pub swinging: bool,
    /// What is in the hand, if it is a thing a hand can throw
    /// (`throwing::throwable`).
    pub throwable: Option<BlockId>,
    /// Anything at all in the hand: what the drop key has to let fall.
    pub holding: bool,
    /// The selected square of the bar, which is what a drop comes out of.
    pub slot: usize,
    /// The drop key is held (Q): a level. With a thing that flies in the
    /// hand the hold is the throw's charge and letting go is the throw
    /// (`Arms::step`); with anything else the press is the drop it always
    /// was.
    pub drop_held: bool,
    /// The sprint key is held with it: the whole stack, let fall, as the
    /// shift-click always was -- never thrown.
    pub whole_stack: bool,
    /// A thumb is on the act button as the throw: a level, the drop key's
    /// hold under a thumb (`platform::touch::ActOnGlass::Throw`).
    pub throw_held: bool,
}

/// What this side told the server this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Order {
    Guard(bool),
    Draw(bool),
    /// Let go, along the look.
    Loose,
    /// Throw one of what is in the hand, along the look, at this much of a
    /// whole throw (`throwing::charge`).
    Throw(f32),
    /// Let fall at the feet what is in this square -- one, or the whole
    /// stack -- as the drop key always did (`ClientMessage::DropSlot`).
    Drop { slot: usize, whole_stack: bool },
}

impl Order {
    /// The message, with the look for a loose or a throw.
    pub fn message(self, look: Vec3) -> ClientMessage {
        match self {
            Order::Guard(up) => ClientMessage::Guard { up },
            Order::Draw(drawing) => ClientMessage::Draw { drawing },
            Order::Loose => ClientMessage::Loose { aim: [look.x, look.y, look.z] },
            Order::Throw(power) => ClientMessage::Throw { aim: [look.x, look.y, look.z], power },
            Order::Drop { slot, whole_stack } => ClientMessage::DropSlot { slot: slot as u8, whole_stack },
        }
    }
}

/// The shield and the bow in this player's hands. See the module note.
#[derive(Debug, Default)]
pub struct Arms {
    /// The shield is up, as far as this side knows.
    guarding: bool,
    /// Until when the shield arm is knocked aside.
    guard_down_until: Option<Instant>,
    /// Until when the head is ringing.
    dazed_until: Option<Instant>,
    /// Seconds the string has been drawn, if it is.
    drawing: Option<f32>,
    /// The bow the draw is on.
    drawn_bow: Option<BlockId>,
    /// The use button last frame, for the edge a draw starts on.
    was_down: bool,
    /// Own arrows in the air, ahead of the server.
    pub flights: Vec<Predicted>,
    /// Shots loosed so far, for `Predicted::shot`.
    shots: u32,
    /// The last blow on this body, for the view: where, whether the shield
    /// took it, and seconds since.
    pub jolt: Option<(Part, bool, f32)>,
    /// A shove still to be put on the body's velocity, once.
    pub shove: Option<Vec3>,
    /// Arrow impacts heard, for the sound: where, and what it went into.
    pub impacts: Vec<(Vec3, u8)>,
    /// The phase of the arms' tremble at a draw held too long.
    tremble: f32,
    /// A blow got through since the frame last asked. See `take_fresh_blow`.
    fresh: bool,
    /// ...and one the shield took.
    fresh_block: bool,
    /// The draw button is down on a bow with no arrow, and has been said so.
    empty_press: bool,
    /// When the last throw left the hand, for the wait between throws
    /// (`throwing::THROW_SECONDS`) and the shield that waits for the arm.
    last_throw: Option<Instant>,
    /// The drop key or the thumb on the act button as the throw, last
    /// frame: for the edges the throw is charged and let go on.
    throw_was_down: bool,
    /// A throw being charged: seconds the key has been held, and what is
    /// in the hand being wound back. See `step`.
    charging: Option<(f32, BlockId)>,
    /// Breath the server says this player's blows and throws have cost and
    /// the tank has not yet been billed for (`ServerMessage::Exerted`). See
    /// `take_exerted`.
    exerted: f32,
    /// What the tank was last reported to the server as, and when
    /// (`report_breath`).
    breath_said: Option<(f32, Instant)>,
}

/// How often the tank is reported to the server while it is not full
/// (`ClientMessage::Breath`), in seconds. Four times a second: the server
/// holds a blow to the last word it heard, so the word is never more than a
/// quarter of a second of breathing behind the tank.
pub const BREATH_REPORT_SECONDS: f32 = 0.25;

impl Arms {
    pub fn is_dazed(&self, now: Instant) -> bool {
        self.dazed_until.is_some_and(|until| now < until)
    }

    pub fn is_guarding(&self) -> bool {
        self.guarding
    }

    /// How far the string is drawn, 0..1, if it is.
    pub fn draw_power(&self) -> Option<f32> {
        let (held, bow) = (self.drawing?, arms::bow(self.drawn_bow?)?);
        Some(arms::draw_power(bow, held))
    }

    /// Seconds past full draw, for the tremble and the gauge.
    pub fn held_past_full(&self) -> f32 {
        match (self.drawing, self.drawn_bow.and_then(arms::bow)) {
            (Some(held), Some(bow)) => (held - bow.draw_seconds).max(0.0),
            _ => 0.0,
        }
    }

    /// The aim's sway at a draw held too long, as (yaw, pitch) offsets in
    /// radians: what the view is turned by this frame (`arms::hold_sway`).
    pub fn sway(&self) -> (f32, f32) {
        let amplitude = arms::hold_sway(self.held_past_full());
        if amplitude <= 0.0 {
            return (0.0, 0.0);
        }
        // Two rates that do not line up, so the point wanders rather than
        // circling: a tired arm, not a metronome.
        (amplitude * (self.tremble * 5.3).sin(), amplitude * 0.7 * (self.tremble * 7.9).sin())
    }

    /// Whether the shield arm is free to come up now: not dazed, not
    /// knocked aside, not drawing, not mid-swing -- the server's rule
    /// (`fight::Fighter::raise`), asked here first so the arm does not come
    /// up on screen for the server to put down.
    fn may_raise(&self, now: Instant, wants: &Wants) -> bool {
        !self.is_dazed(now)
            && self.guard_down_until.is_none_or(|until| now >= until)
            && self.drawing.is_none()
            && !wants.swinging
            && !self.throwing(now)
            && wants.shield.is_some()
    }

    /// Whether the arm is still going over from a throw: half the wait
    /// between throws, the time the server holds the shield down for after
    /// one (`fight::Fighter::throws`).
    fn throwing(&self, now: Instant) -> bool {
        self.last_throw
            .is_some_and(|at| now.saturating_duration_since(at).as_secs_f32() < primitive_shared::throwing::THROW_SECONDS * 0.5)
    }

    /// Whether a throw may leave the hand now, by this side's clock: the
    /// server's rule (`fight::Fighter::may_throw`) asked first, so nothing
    /// is sent -- and nothing flies on this screen -- that the server would
    /// refuse.
    pub fn may_throw(&self, now: Instant) -> bool {
        !self.is_dazed(now)
            && self.drawing.is_none()
            && self
                .last_throw
                .is_none_or(|at| now.saturating_duration_since(at).as_secs_f32() >= primitive_shared::throwing::THROW_SECONDS)
    }

    /// How much of a whole throw the hold so far is, from the frame the key
    /// went down: what the gauge at the crosshair draws (`hud::line_gauge`),
    /// the bow's draw's own gauge.
    ///
    /// **From the first frame, a tap's worth included.** It used to answer
    /// nothing under `throwing::DROPS_BELOW`, on the argument that a tap is
    /// the drop and there is nothing to show -- and a seventh of a second of
    /// a hold the screen did not answer read as a gauge that "не всегда
    /// появляется". The gauge marks the line instead (`LineGauge::drops_below`):
    /// a hold let go short of it is seen to have been a drop.
    pub fn throw_charge(&self) -> Option<f32> {
        let (held, _) = self.charging?;
        Some(primitive_shared::throwing::charge(held))
    }

    /// Whether a throw is being wound back at all, a tap's worth or more:
    /// the breath is held while it is (`stamina::Stamina::hold_breath`).
    pub fn is_charging(&self) -> bool {
        self.charging.is_some()
    }

    /// The breath the server has said this player's blows and throws cost
    /// since the frame last asked: the tank is billed it, and the tank shows
    /// it. **The server's figure, not one worked out here**: the cost and
    /// whether a blow was a tired one are the server's (`fight::Fighter::exert`
    /// there), so the bar draws what was spent and not what this side
    /// expected to spend.
    pub fn take_exerted(&mut self) -> f32 {
        std::mem::take(&mut self.exerted)
    }

    /// The tank, reported to the server (`ClientMessage::Breath`) if a
    /// report is due: every [`BREATH_REPORT_SECONDS`] while it is not full,
    /// and once more when it fills, then nothing until it is spent again.
    /// The server can only take a report as lowering its own copy, so
    /// sending one is never a way to more breath.
    pub fn report_breath(&mut self, now: Instant, left: f32) -> Option<ClientMessage> {
        let full = primitive_shared::breath::MAX_STAMINA;
        let due = match self.breath_said {
            None => left < full,
            Some((said, at)) => {
                now.saturating_duration_since(at).as_secs_f32() >= BREATH_REPORT_SECONDS && (left < full || said < full)
            }
        };
        if !due || !left.is_finite() {
            return None;
        }
        self.breath_said = Some((left, now));
        Some(ClientMessage::Breath { left })
    }

    /// A throw being charged is let down without a throw: the hands were
    /// taken off it (`frame::arms::step`).
    pub fn let_down_throw(&mut self) {
        self.charging = None;
    }

    /// Reads what the server said about this player's own arms. Answers
    /// whether the message was one of these.
    pub fn told(&mut self, message: &ServerMessage, now: Instant) -> bool {
        match *message {
            ServerMessage::Struck { part, blocked, dazed, guard_down, shove, disarmed: _ } => {
                let part = Part::from_index(usize::from(part)).unwrap_or(Part::Torso);
                self.jolt = Some((part, blocked, 0.0));
                if dazed > 0.0 && dazed.is_finite() {
                    let until = now + Duration::from_secs_f32(dazed.min(5.0));
                    self.dazed_until = Some(self.dazed_until.map_or(until, |was| was.max(until)));
                    self.guarding = false;
                    self.drawing = None;
                }
                if guard_down > 0.0 && guard_down.is_finite() {
                    self.guard_down_until = Some(now + Duration::from_secs_f32(guard_down.min(5.0)));
                    self.guarding = false;
                }
                // A blow that got through spoils the draw and the wind-up,
                // the server's rule.
                if !blocked {
                    self.drawing = None;
                    self.fresh = true;
                } else {
                    self.fresh_block = true;
                }
                let v = Vec3::new(shove[0], shove[1], shove[2]);
                if v.is_finite() && v.length_squared() > 1e-4 {
                    self.shove = Some(v.clamp_length_max(8.0));
                }
                true
            }
            // **Somebody else's flinch is their body's**, not these arms':
            // the frame hands it to the figure or the animal it happened to
            // (`RemotePlayers::flinch`, `Entities::flinch`), and the struck
            // player's own is the jolt above.
            ServerMessage::Flinch { .. } => true,
            ServerMessage::ArrowStruck { x, y, z, into } => {
                self.impacts.push((Vec3::new(x, y, z), into));
                true
            }
            // What a blow or a throw of this player's cost, sanitised like
            // everything off a socket: a NaN or a negative is nothing spent,
            // and nothing costs more than a tank.
            ServerMessage::Exerted { spent } => {
                if spent.is_finite() && spent > 0.0 {
                    self.exerted = (self.exerted + spent).min(primitive_shared::breath::MAX_STAMINA);
                }
                true
            }
            _ => false,
        }
    }

    /// One frame of the shield and the bow. Answers what the server has to
    /// be told.
    ///
    /// **The bow is the rod's button, read as state and not as events**
    /// (`fishing::Hold`'s argument, and for the same phone): held is a
    /// draw, let go is a shot. Drawn past `arms::LONGEST_HOLD` the arms give
    /// out and the arrow goes where it is pointed -- a weak shot at whatever
    /// the sway was on, rather than a string that stays drawn for ever on a
    /// finger that was lifted and never told the glass.
    pub fn step(&mut self, dt: f32, now: Instant, wants: Wants, stamina: &mut crate::logic::stamina::Stamina) -> Vec<Order> {
        let mut orders = Vec::new();
        if let Some((part, blocked, age)) = self.jolt {
            let age = age + dt;
            self.jolt = (age < JOLT_SECONDS).then_some((part, blocked, age));
        }

        // ---- the bow ----
        let tapped = wants.draw && !self.was_down;
        self.was_down = wants.draw;
        let bow = wants.bow.filter(|_| wants.arrow.is_some());
        match (self.drawing, bow) {
            // The bow put away or the arrows run out mid-draw: let down.
            (Some(_), None) => {
                self.drawing = None;
                self.drawn_bow = None;
                orders.push(Order::Draw(false));
            }
            (Some(held), Some(bow)) if Some(bow) != self.drawn_bow => {
                let _ = held;
                self.drawing = None;
                self.drawn_bow = None;
                orders.push(Order::Draw(false));
            }
            (Some(held), Some(bow)) => {
                let full = arms::bow(bow).map_or(1.0, |b| b.draw_seconds);
                if wants.draw && held < full + arms::LONGEST_HOLD && !self.is_dazed(now) {
                    self.drawing = Some(held + dt);
                    self.tremble += dt;
                    // Holding a full draw is what tires the arms; drawing
                    // it is the work of a moment and is not billed.
                    if held >= full {
                        stamina.strain(arms::bow(bow).map_or(0.0, |b| b.hold_cost), dt);
                    }
                    if stamina.is_exhausted() && held >= full {
                        // Out of breath at full draw: the arms give out.
                        self.drawing = None;
                        self.drawn_bow = None;
                        orders.push(Order::Loose);
                    }
                } else {
                    // Let go, or held until the arms gave out: the arrow
                    // goes, if the draw was worth a shot.
                    let power = self.draw_power().unwrap_or(0.0);
                    self.drawing = None;
                    self.drawn_bow = None;
                    if power >= arms::LEAST_DRAW && !self.is_dazed(now) {
                        orders.push(Order::Loose);
                    } else {
                        orders.push(Order::Draw(false));
                    }
                }
            }
            (None, Some(bow)) if tapped && !self.is_dazed(now) => {
                self.drawing = Some(0.0);
                self.drawn_bow = Some(bow);
                self.tremble = 0.0;
                if self.guarding {
                    self.guarding = false;
                    orders.push(Order::Guard(false));
                }
                orders.push(Order::Draw(true));
            }
            _ => {}
        }

        // ---- the throw ----
        // **One key, held: the longer, the further** (`throwing::charge`).
        // The drop key and the thumb on the act button, read as a level for
        // the bow's reason (`fishing::Hold`): held is the arm going back,
        // let go is the throw. A tap is the drop it always was -- under
        // `throwing::DROPS_BELOW` nothing flies -- so the key a player has
        // pressed for years to put a stone down still puts it down.
        //
        // Rejected: **the drop on the press and the throw on a hold past
        // it**, which is what keeping Q exactly as it was would have meant.
        // Every throw would then have dropped a stone first. The press
        // waits for the release to know which it was, which costs a tap a
        // frame and nothing else.
        //
        // Nothing that flies in the hand, or the sprint key with it (the
        // whole stack, which is let fall and never thrown), and the press is
        // the drop at once, as it was.
        let down = wants.drop_held || wants.throw_held;
        let pressed = down && !self.throw_was_down;
        let let_go = !down && self.throw_was_down;
        self.throw_was_down = down;
        // What was being wound back left the hand -- another square
        // chosen, the stack thrown out from the pack -- and the charge goes
        // with it: letting go would throw something the arm never lifted.
        if self.charging.is_some_and(|(_, thing)| wants.throwable != Some(thing)) {
            self.charging = None;
        }
        if pressed {
            match wants.throwable {
                Some(thing) if !wants.whole_stack => self.charging = Some((0.0, thing)),
                _ if wants.drop_held && wants.holding => {
                    orders.push(Order::Drop { slot: wants.slot, whole_stack: wants.whole_stack });
                }
                _ => {}
            }
        } else if let Some((held, _)) = self.charging.as_mut().filter(|_| down) {
            *held += dt;
        }
        if let_go {
            if let Some((held, _)) = self.charging.take() {
                let power = primitive_shared::throwing::charge(held);
                if power < primitive_shared::throwing::DROPS_BELOW {
                    orders.push(Order::Drop { slot: wants.slot, whole_stack: false });
                } else if self.may_throw(now) {
                    // A ringing head, a drawn bow or a throw too soon after
                    // the last, and the hold goes nowhere -- the server's
                    // rule, asked first (`may_throw`).
                    self.last_throw = Some(now);
                    if self.guarding {
                        self.guarding = false;
                        orders.push(Order::Guard(false));
                    }
                    orders.push(Order::Throw(power));
                }
            }
        }

        // ---- the shield ----
        let raise = wants.guard && self.may_raise(now, &wants) && !stamina.is_exhausted();
        if raise {
            if let Some(shield) = wants.shield.and_then(arms::shield) {
                stamina.strain(shield.raise_cost, dt);
            }
        }
        if raise != self.guarding {
            self.guarding = raise;
            orders.push(Order::Guard(raise));
        }
        orders
    }

    /// Puts an arrow this player just loosed in the air, ahead of the server.
    /// `drawn_from` is where the arrow on the drawn bow was, in view space,
    /// less where the flight starts (`hand::loosed_from` for the corner view
    /// model, `own_body::eye_arrow_tip` for the body's own bow): the picture
    /// leaves the bow the eye saw, whichever that was.
    pub fn loosed(&mut self, eye: glam::DVec3, look: Vec3, bow: BlockId, power: f32, arrow: BlockId, drawn_from: Vec3) {
        let Some(bow) = arms::bow(bow) else { return };
        if let Some(flight) = Flight::loose((eye.x, eye.y, eye.z), (look.x, look.y, look.z), arms::loose_speed(bow, power)) {
            // The view's own axes: -z is the look, as the hand is drawn.
            let forward = look.normalize_or_zero();
            let right = forward.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
            let up = right.cross(forward);
            let v = drawn_from;
            let from = (right * v.x + up * v.y - forward * v.z).as_dvec3();
            self.shots += 1;
            self.flights.push(Predicted { flight, block: arrow, landed: None, from, shot: self.shots });
        }
    }

    /// Puts a thing this player just threw in the air, ahead of the server:
    /// the arrow's flight at the throw's speed (`throwing::throwable`), drawn
    /// from the hand -- `from_hand` is where the hand is, in view space, less
    /// where the flight starts -- and paired with the server's copy as a shot
    /// is (`entities::Entities::set_own_arrows`).
    ///
    /// `breath` is what is left in the tank as the throw goes: a throw with
    /// less than it costs leaves at half the speed (`breath::strength`), and
    /// the server, which decides, says so by the same rule -- so the stone
    /// drawn here is the one that lands.
    pub fn thrown(&mut self, eye: glam::DVec3, look: Vec3, thing: BlockId, power: f32, breath: f32, from_hand: Vec3) {
        let Some(throw) = primitive_shared::throwing::throwable(thing) else { return };
        let tired = primitive_shared::breath::strength(breath, primitive_shared::breath::throw_effort(thing, power));
        let speed = primitive_shared::throwing::speed_at(throw.speed, power) * tired;
        if let Some(flight) = Flight::loose((eye.x, eye.y, eye.z), (look.x, look.y, look.z), speed) {
            let forward = look.normalize_or_zero();
            let right = forward.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
            let up = right.cross(forward);
            let v = from_hand;
            let from = (right * v.x + up * v.y - forward * v.z).as_dvec3();
            self.shots += 1;
            self.flights.push(Predicted { flight, block: thing, landed: None, from, shot: self.shots });
        }
    }

    /// Flies this player's own arrows one frame against the world as this
    /// side has it. Bodies are the server's to hit: an arrow of ours that
    /// reached somebody is drawn going on until the server's says where it
    /// went, which is a frame or two.
    ///
    /// **A thrown thing comes back off what it met** (`throwing::comes_to_rest_off`),
    /// where the server will lay it down, rather than standing in the wall
    /// point first -- unless it is a blade that sticks
    /// (`throwing::sticks_into`), which does stand in it.
    pub fn fly(&mut self, dt: f32, wind: (f32, f32), block_at: impl Fn(i32, i32, i32) -> Option<BlockId> + Copy) {
        for predicted in &mut self.flights {
            if let Some(age) = predicted.landed.as_mut() {
                *age += dt;
                continue;
            }
            let landed = predicted.flight.fly(dt, wind, block_at, |_, _| None::<((), f32)>);
            match landed {
                Some(Landed::Block { at, cell }) => {
                    // **A blade that sticks stands where it went in**, as an
                    // arrow does: the server decides by the same rule
                    // (`throwing::sticks_into`), and the knife drawn here is
                    // the one that will be in the trunk.
                    let hit = block_at(cell.0, cell.1, cell.2).unwrap_or(primitive_shared::types::BLOCK_AIR);
                    let speed = predicted.flight.speed();
                    // ...and in the wood the block really has, where the
                    // server stands it (`throwing::stuck_point`): a spear
                    // thrown at a thin trunk stood at its cell's wall here and
                    // jumped into the bark when the server's copy came.
                    let wood = primitive_shared::throwing::stuck_point(at, predicted.flight.velocity, cell, hit, |dx, dy, dz| {
                        block_at(cell.0 + dx, cell.1 + dy, cell.2 + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
                    });
                    let sticks = primitive_shared::throwing::sticks_into(predicted.block, hit, speed);
                    predicted.flight.at = if arms::is_arrow(predicted.block) {
                        at
                    } else if let (true, Some(wood)) = (sticks, wood) {
                        wood
                    } else {
                        primitive_shared::throwing::comes_to_rest_off(at, predicted.flight.velocity, cell)
                    };
                    predicted.landed = Some(0.0);
                }
                Some(Landed::Lost) => predicted.landed = Some(LANDED_SHOWN),
                _ => {}
            }
        }
        self.flights.retain(|p| p.landed.is_none_or(|age| age < LANDED_SHOWN));
    }

    /// Everything back to rest: a respawn, a new world.
    pub fn reset(&mut self) {
        *self = Arms::default();
    }

    /// Whether a blow got through since the last time this was asked: what
    /// interrupts a wind-up (`hand::Strikes::interrupt`).
    pub fn take_fresh_blow(&mut self) -> bool {
        std::mem::take(&mut self.fresh)
    }

    /// Whether the shield took a blow since the last time this was asked:
    /// what shakes it on screen (`hand::Hand::shield_struck`).
    pub fn take_fresh_block(&mut self) -> bool {
        std::mem::take(&mut self.fresh_block)
    }

    /// Whether this is a fresh press of the draw on an empty quiver (`down`)
    /// that has not been told yet; `down` false resets it for the next press.
    pub fn take_empty_press(&mut self, down: bool) -> bool {
        if !down {
            self.empty_press = false;
            return false;
        }
        !std::mem::replace(&mut self.empty_press, true)
    }

    /// What the arms leave of the walk: a ringing head, a shield held up,
    /// a string drawn. Multiplied into the body's pace (`frame::body`), the
    /// limp's way -- the server does not check a slower walk, and a faster
    /// one is what it does check.
    pub fn pace(&self, now: Instant, shield: Option<BlockId>) -> f32 {
        let dazed = if self.is_dazed(now) { primitive_shared::combat::DAZED_SPEED } else { 1.0 };
        let guard = if self.guarding { shield.and_then(arms::shield).map_or(1.0, |s| s.slows) } else { 1.0 };
        let draw = if self.drawing.is_some() { DRAWN_PACE } else { 1.0 };
        dazed * guard * draw
    }

    /// Takes the shove, once.
    pub fn take_shove(&mut self) -> Option<Vec3> {
        self.shove.take()
    }

    /// The view's jolt from the last blow taken, as (yaw, pitch) in radians:
    /// a head knocked back and aside, a body shoved, a leg buckling the view
    /// down, a shield arm rocked. Applied by the frame as the change since
    /// the last frame, like the sway, so it comes back to where the eye was.
    pub fn jolt_offset(&self) -> (f32, f32) {
        let Some((part, blocked, age)) = self.jolt else { return (0.0, 0.0) };
        let k = (std::f32::consts::PI * (age / JOLT_SECONDS).clamp(0.0, 1.0)).sin();
        let (yaw, pitch) = if blocked {
            (0.01, -0.02)
        } else {
            match part {
                Part::Head => (0.06, 0.09),
                Part::Torso => (0.02, 0.03),
                Part::LeftArm => (-0.03, 0.0),
                Part::RightArm => (0.03, 0.0),
                Part::LeftLeg | Part::RightLeg => (0.0, -0.05),
            }
        };
        (yaw * k, pitch * k)
    }
}

/// The first shield in the belt, the rule `fight::shield_in_belt` reads on
/// the server.
pub fn shield_in_belt(inventory: &crate::logic::inventory::Inventory) -> Option<BlockId> {
    (0..primitive_shared::inventory::HOTBAR_SLOTS).find_map(|slot| inventory.block_in(slot).filter(|&b| arms::is_shield(b)))
}

/// The arrow a bow takes next: the rule `fight::arrow_to_loose` reads on the
/// server -- the most paste first, then the pack's order.
pub fn arrow_to_loose(inventory: &crate::logic::inventory::Inventory) -> Option<BlockId> {
    inventory
        .slots()
        .iter()
        .enumerate()
        .filter_map(|(slot, stack)| stack.map(|s| (slot, s.block)))
        .filter(|&(_, block)| arms::is_arrow(block))
        .max_by_key(|&(slot, block)| (arms::arrow_doses(block), std::cmp::Reverse(slot)))
        .map(|(_, block)| block)
}

#[cfg(test)]
#[path = "arms_tests.rs"]
mod tests;
