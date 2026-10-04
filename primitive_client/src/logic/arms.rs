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
//!   (`flights`), and the server's copy is not drawn while ours is;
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
}

/// What this side told the server this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Order {
    Guard(bool),
    Draw(bool),
    /// Let go, along the look.
    Loose,
}

impl Order {
    /// The message, with the look for a loose.
    pub fn message(self, look: Vec3) -> ClientMessage {
        match self {
            Order::Guard(up) => ClientMessage::Guard { up },
            Order::Draw(drawing) => ClientMessage::Draw { drawing },
            Order::Loose => ClientMessage::Loose { aim: [look.x, look.y, look.z] },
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
}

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
            && wants.shield.is_some()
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
    pub fn loosed(&mut self, eye: glam::DVec3, look: Vec3, bow: BlockId, power: f32, arrow: BlockId) {
        let Some(bow) = arms::bow(bow) else { return };
        if let Some(flight) = Flight::loose((eye.x, eye.y, eye.z), (look.x, look.y, look.z), arms::loose_speed(bow, power)) {
            // The view's own axes: -z is the look, as the hand is drawn.
            let forward = look.normalize_or_zero();
            let right = forward.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
            let up = right.cross(forward);
            let v = crate::logic::hand::loosed_from();
            let from = (right * v.x + up * v.y - forward * v.z).as_dvec3();
            self.flights.push(Predicted { flight, block: arrow, landed: None, from });
        }
    }

    /// Flies this player's own arrows one frame against the world as this
    /// side has it. Bodies are the server's to hit: an arrow of ours that
    /// reached somebody is drawn going on until the server's says where it
    /// went, which is a frame or two.
    pub fn fly(&mut self, dt: f32, wind: (f32, f32), block_at: impl Fn(i32, i32, i32) -> Option<BlockId> + Copy) {
        for predicted in &mut self.flights {
            if let Some(age) = predicted.landed.as_mut() {
                *age += dt;
                continue;
            }
            let landed = predicted.flight.fly(dt, wind, block_at, |_, _| None::<((), f32)>);
            match landed {
                Some(Landed::Block { at, .. }) => {
                    predicted.flight.at = at;
                    predicted.landed = Some(0.0);
                }
                Some(Landed::Lost) => predicted.landed = Some(LANDED_SHOWN),
                _ => {}
            }
        }
        self.flights.retain(|p| p.landed.is_none_or(|age| age < LANDED_SHOWN));
    }

    /// Whether any arrow of ours is still in the air, predicted -- while one
    /// is, the server's copies of this player's flying arrows are not drawn.
    pub fn has_flights(&self) -> bool {
        self.flights.iter().any(|p| p.landed.is_none())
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
mod tests {
    use super::*;
    use crate::logic::stamina::Stamina;
    use primitive_shared::arms::{BLOCK_BOW, BLOCK_FLINT_ARROW, BLOCK_WOODEN_SHIELD};

    fn at(now: Instant, seconds: f32) -> Instant {
        now + Duration::from_secs_f32(seconds)
    }

    fn bow_wants(draw: bool) -> Wants {
        Wants { draw, bow: Some(BLOCK_BOW), arrow: Some(BLOCK_FLINT_ARROW), ..Wants::default() }
    }

    #[test]
    fn holding_the_button_draws_and_letting_go_looses() {
        let now = Instant::now();
        let mut arms = Arms::default();
        let mut stamina = Stamina::new();
        assert_eq!(arms.step(0.016, now, bow_wants(true), &mut stamina), vec![Order::Draw(true)]);
        for i in 0..60 {
            assert!(arms.step(0.016, at(now, i as f32 * 0.016), bow_wants(true), &mut stamina).is_empty());
        }
        assert!(arms.draw_power().unwrap() > 0.9, "a second on the string drew {:?}", arms.draw_power());
        assert_eq!(arms.step(0.016, at(now, 1.0), bow_wants(false), &mut stamina), vec![Order::Loose]);
        assert!(arms.draw_power().is_none());
    }

    #[test]
    fn a_flick_of_the_string_is_let_down_not_shot() {
        let now = Instant::now();
        let mut arms = Arms::default();
        let mut stamina = Stamina::new();
        arms.step(0.016, now, bow_wants(true), &mut stamina);
        assert_eq!(arms.step(0.016, at(now, 0.016), bow_wants(false), &mut stamina), vec![Order::Draw(false)]);
    }

    #[test]
    fn a_draw_held_too_long_shakes_and_tires_and_the_arms_give_out() {
        let now = Instant::now();
        let mut arms = Arms::default();
        let mut stamina = Stamina::new();
        arms.step(0.016, now, bow_wants(true), &mut stamina);
        let mut loosed = false;
        let mut swayed = false;
        for i in 0..(60 * 10) {
            let orders = arms.step(1.0 / 60.0, at(now, i as f32 / 60.0), bow_wants(true), &mut stamina);
            stamina.update(1.0 / 60.0, 0.0, false);
            swayed |= arms.sway() != (0.0, 0.0);
            if orders.contains(&Order::Loose) {
                loosed = true;
                break;
            }
        }
        assert!(swayed, "a draw held for seconds never shook");
        assert!(loosed, "a draw held for ten seconds never gave out");
        assert!(stamina.current() < crate::logic::stamina::MAX_STAMINA, "holding a full draw cost nothing");
    }

    #[test]
    fn the_shield_comes_up_with_the_key_and_not_while_knocked_aside_or_dazed() {
        let now = Instant::now();
        let mut arms = Arms::default();
        let mut stamina = Stamina::new();
        let wants = Wants { guard: true, shield: Some(BLOCK_WOODEN_SHIELD), ..Wants::default() };
        assert_eq!(arms.step(0.016, now, wants, &mut stamina), vec![Order::Guard(true)]);
        assert!(arms.is_guarding());
        // Knocked aside by a club.
        arms.told(
            &ServerMessage::Struck { part: 2, blocked: true, dazed: 0.0, guard_down: 1.6, shove: [0.0; 3], disarmed: false },
            now,
        );
        assert!(!arms.is_guarding());
        assert!(arms.step(0.016, at(now, 0.5), wants, &mut stamina).is_empty(), "a knocked shield came straight back up");
        assert_eq!(arms.step(0.016, at(now, 1.7), wants, &mut stamina), vec![Order::Guard(true)]);
        // No shield in the belt: nothing to raise.
        let empty = Wants { guard: true, ..Wants::default() };
        assert_eq!(arms.step(0.016, at(now, 1.8), empty, &mut stamina), vec![Order::Guard(false)]);
    }

    /// **A loosed arrow is drawn leaving the bow, and is on its own flight
    /// a moment later.** It used to start on the line of sight, end-on to
    /// the eye: the arrow on the string vanished and nothing flew.
    #[test]
    fn a_loosed_arrow_is_drawn_leaving_the_bow_and_is_on_its_flight_within_a_few_frames() {
        let mut arms = Arms::default();
        let eye = glam::DVec3::new(0.5, 40.5, 0.5);
        arms.loosed(eye, Vec3::X, BLOCK_BOW, 1.0, BLOCK_FLINT_ARROW);
        let open = |_: i32, _: i32, _: i32| Some(primitive_shared::types::BLOCK_AIR);
        arms.fly(1.0 / 60.0, (0.0, 0.0), open);
        let arrow = arms.flights[0];
        let flight = glam::DVec3::new(arrow.flight.at.0, arrow.flight.at.1, arrow.flight.at.2);
        let drawn = arrow.drawn_at();
        // Below the line of sight, where the bow is, and out ahead of the
        // fingers by its own length: the look is +x.
        assert!(drawn.y < flight.y - 0.05 && drawn.x > flight.x + 0.5, "drawn at {drawn} for a flight at {flight}");
        for _ in 0..12 {
            arms.fly(1.0 / 60.0, (0.0, 0.0), open);
        }
        let arrow = arms.flights[0];
        let flight = glam::DVec3::new(arrow.flight.at.0, arrow.flight.at.1, arrow.flight.at.2);
        assert!(arrow.drawn_at().distance(flight) < 1e-6, "still drawn {} off its flight", arrow.drawn_at().distance(flight));
    }

    #[test]
    fn own_arrows_fly_the_servers_flight_and_stop_in_a_wall() {
        let mut arms = Arms::default();
        arms.loosed(glam::DVec3::new(0.5, 40.5, 0.5), Vec3::X, BLOCK_BOW, 1.0, BLOCK_FLINT_ARROW);
        let wall = |x: i32, _: i32, _: i32| Some(if x == 10 { primitive_shared::types::BLOCK_LOG } else { primitive_shared::types::BLOCK_AIR });
        for _ in 0..60 {
            arms.fly(1.0 / 60.0, (0.0, 0.0), wall);
        }
        let arrow = arms.flights.first().expect("the arrow vanished");
        assert!(arrow.landed.is_some(), "the arrow went through the wall");
        assert!((arrow.flight.at.0 - 10.1).abs() < 0.2);
        assert!(!arms.has_flights());
    }
}
