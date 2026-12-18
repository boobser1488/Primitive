//! Standing on a raft, and rowing one: the client's half of `raft`.
//!
//! ## Three clients look at one raft three ways
//!
//! **The rower** predicts it. Their keys move the raft on the frame they are
//! pressed, through the same `raft::step` the server runs, and the server's
//! raft -- a round trip behind -- only eases the prediction toward itself
//! (`Steering::predict`). A rower who waited for the server would feel every
//! stroke arrive a tenth of a second late, and a rower who took the server's
//! raft as it arrived would be pulled back a stroke's length twenty times a
//! second: the rubber band this module exists not to have.
//!
//! **A passenger** stands on the raft the snapshots draw. They are carried by
//! it from one frame to the next (`Riding::carry_player`), walk about on it
//! with the ordinary collider (`physics::Player::decks`), and tell the server
//! where on the deck they are rather than where in the world
//! (`ClientMessage::Deck`) -- so the server can put them on *its* raft.
//!
//! **Everyone else** sees the passenger on the deck. A remote player's
//! position arrives in the same tick's snapshot as the raft, already worked
//! out from it by the server, so their place on the deck is read off the
//! snapshot's raft and put onto the raft as it is drawn this frame
//! (`deck_place`). Interpolating the rider and the raft separately, the way
//! every other body is, eases the two at different rates and the rider slides
//! about the deck of a raft going in a straight line.

use std::time::{Duration, Instant};

use primitive_shared::protocol::{ClientMessage, EntityId, EntityKind};
use primitive_shared::raft::{self, Body, Oars, Wind};
use primitive_shared::types::BlockId;

/// How far above a deck a body may be and still be riding it.
///
/// A jump. A player who jumps on a moving raft lands on the raft, not in the
/// water behind it, which means they are carried while in the air; higher
/// than a jump is somebody falling past it from a cliff.
pub const ABOARD_ABOVE: f32 = 2.0;
/// How long the rower's raft takes to ease most of the way to the server's,
/// in seconds.
///
/// Long enough that a correction is a drift nobody feels under their feet,
/// short enough that a raft the prediction got wrong -- a shore the client had
/// not loaded, a wind a clock tick apart -- is where the server has it within
/// a second.
pub const CORRECTION_SECONDS: f32 = 0.4;
/// Differences smaller than this, in blocks, are not corrected at all: the
/// prediction and the server always disagree by a little, and chasing that
/// little every frame is a tremble.
pub const CORRECTION_DEAD_ZONE: f32 = 0.02;
/// Past this, in blocks, the prediction is abandoned for the server's raft.
/// Nothing a stroke can do puts the two this far apart; a teleport, or a raft
/// that was stopped by something only the server knew about, can.
pub const SNAP_BEYOND: f32 = 3.0;
/// How often the oars are sent while the rower keeps pulling. The server lets
/// go of oars it has not heard about for a second (`rafts::OARS_TIMEOUT`), so
/// four times inside that.
pub const ROW_RESEND: Duration = Duration::from_millis(250);
/// How often the sail's angle is sent while a hand is dragging it.
///
/// **Slower than the mouse and faster than the eye.** A message per frame is
/// a hundred and forty a second up a socket for a control that takes a second
/// to use; a message per quarter second would draw the yard on everyone
/// else's screen in four steps. At thirty a second the angle is absolute
/// (`ClientMessage::Trim`), so what the drops cost is nothing at all.
pub const TRIM_RESEND: Duration = Duration::from_millis(33);
/// How long this client keeps showing the angle its own hand asked for after
/// the hand comes off it.
///
/// **A round trip and a little.** Dropped the instant the button comes up,
/// the yard would flick back to the angle the last snapshot carried -- which
/// is where it was *before* the drag -- and then forward again when the
/// server's answer landed: a control that springs back at the end of every
/// use. Held for ever instead, a sail somebody else braced would never be
/// seen to move. So it is held exactly as long as the answer takes, and if
/// the server refused the trim (a player who walked away from the mast
/// mid-drag) the yard goes back where it belongs a breath later, which is
/// what a refused prediction is supposed to look like.
pub const TRIM_HOLD: Duration = Duration::from_millis(600);
/// How much of a turn a full sweep of the mouse is worth, in radians per
/// unit of accumulated look -- the same units the camera turns in.
///
/// **The same hand movement that would have turned the head through a right
/// angle braces the yard from square to hard round**, so the gesture is
/// learned from the one the player already has. Any finer and trimming a
/// sail is a chore across the mousepad; any coarser and the angle cannot be
/// set, only thrown.
pub const TRIM_PER_LOOK: f32 = raft::SAIL_MAX_ANGLE / std::f32::consts::FRAC_PI_2;

/// A raft as this client sees it this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RaftPose {
    pub id: EntityId,
    /// Where it is drawn and stood on this frame.
    pub now: Body,
    /// Where the latest snapshot put it: the same instant as every remote
    /// player's position in the latest player snapshot.
    pub latest: Body,
}

/// The raft an entity is, at a position.
pub fn body_of(kind: EntityKind, at: glam::DVec3) -> Option<Body> {
    let EntityKind::Raft { yaw, vx, vz, spin, sail, sail_angle, .. } = kind else {
        return None;
    };
    Some(Body { x: at.x, y: at.y as f32, z: at.z, yaw, vx, vz, spin, sail, sail_angle })
}

/// A point standing on a deck, carried from where the deck was to where it is.
pub fn carry(from: &Body, to: &Body, point: glam::DVec3) -> glam::DVec3 {
    glam::DVec3::from(to.world_of(from.local_of(point.to_array())))
}

/// How far a deck turned between two poses, the short way round.
pub fn turned(from: &Body, to: &Body) -> f32 {
    use std::f32::consts::{PI, TAU};
    let delta = (to.yaw - from.yaw).rem_euclid(TAU);
    if delta > PI {
        delta - TAU
    } else {
        delta
    }
}

/// Whether a place in a deck's frame is on it: over the timber, and between
/// the planks and a jump above them.
fn on_deck(local: [f32; 3]) -> bool {
    Body::over_deck(local, raft::DECK_SLACK) && (-0.05..=ABOARD_ABOVE).contains(&local[1])
}

/// The deck a pair of feet is on, this frame, and where on it.
pub fn deck_under(feet: glam::DVec3, decks: &[RaftPose]) -> Option<(EntityId, [f32; 3])> {
    decks.iter().find_map(|pose| {
        let local = pose.now.local_of(feet.to_array());
        on_deck(local).then_some((pose.id, local))
    })
}

/// Where on a raft's deck a remote player the latest snapshot put at `target`
/// is standing, if they are on one.
///
/// Read off the raft *in that snapshot*, which is the raft the server carried
/// them with (`rafts::tick`) -- so it is the place they are standing and not
/// a place smeared by however far the raft has been drawn since.
pub fn deck_place(target: glam::DVec3, decks: &[RaftPose]) -> Option<(EntityId, [f32; 3])> {
    decks.iter().find_map(|pose| {
        let local = pose.latest.local_of(target.to_array());
        on_deck(local).then_some((pose.id, local))
    })
}

/// The oars a pair of movement axes asks for: forward and back is the stroke,
/// left and right is the turn. Both from -1 to 1, a thumb's or a key's.
///
/// **The keys that walk are the keys that row.** A phone has a stick and no
/// spare buttons, and a keyboard's rowing keys would be four more bindings to
/// learn for a thing that is, like walking, a direction.
pub fn oars_from_axes(forward: f32, right: f32, breathless: bool) -> Oars {
    let scale = if breathless { raft::TIRED_STROKE } else { 1.0 };
    Oars { stroke: forward * scale, turn: right * scale }.clamped()
}

/// The raft the local player is rowing, ahead of the server.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Steering {
    pub id: EntityId,
    /// Where this client has it: the server's raft plus the strokes the
    /// server has not heard yet.
    pub body: Body,
    /// What the rower's keys are asking for, this frame.
    pub oars: Oars,
}

impl Steering {
    /// Taking the oars of a raft the snapshots have at `server`.
    pub fn new(id: EntityId, server: Body) -> Self {
        Self { id, body: server, oars: Oars::REST }
    }

    /// One frame at the oars: the stroke, then a correction toward the
    /// server's raft as it will be by now.
    ///
    /// `age` is how old the server's raft is -- how long since its snapshot
    /// arrived, and a tick besides -- and the server's raft is carried on by
    /// its own velocity for that long before it is compared. Compared where it
    /// *was*, every correction would pull a raft under way back toward the
    /// stern by the distance it covers in a tick, which is exactly the
    /// rubber band.
    #[allow(clippy::too_many_arguments)]
    pub fn predict<F>(
        &mut self,
        server: Body,
        age: f32,
        oars: Oars,
        trim: Option<f32>,
        wind: Wind,
        // The hour of the world: the sea's circulation is worked out from
        // it on both sides rather than sent (`fluid::current_at`), so a
        // prediction that did not know the hour would drift out of the
        // server's sea and be corrected every tick.
        world_days: f32,
        // The current of the river under the raft, from this client's own
        // generator (`WorldGen::river_current`), for the same reason.
        river: (f32, f32),
        block: &F,
        dt: f32,
    ) where
        F: Fn(i32, i32, i32) -> Option<BlockId>,
    {
        self.oars = oars.clamped();
        // The angle this client's own hand is holding, before the step that
        // pushes against it -- the oars' argument exactly, one control over.
        // Without a hand on it, the server's: another player at the mast is
        // trimming a sail this client only watches.
        self.body.sail_angle = raft::trim_clamped(trim.unwrap_or(server.sail_angle));
        raft::step(&mut self.body, self.oars, wind, world_days, river, block, dt);
        // The server decides whether the sail is up at all: the client has
        // nothing to predict about it.
        self.body.sail = server.sail;
        // **The height is eased to the server's, not taken from it.** It was
        // taken as it came, and the server's waterline moves a tick at a
        // time (`raft::settle`): wherever the water under a raft is not one
        // level -- a river's eighths, a pond somebody is filling -- the
        // rower's deck, and the view it carries, went up and down in steps
        // twenty times a second while a passenger's beside it (`Glide`)
        // rose smoothly (`the_rowers_deck_rises_with_the_water_smoothly_rather_than_a_tick_at_a_time`).
        let blend = 1.0 - (-dt.max(0.0) / CORRECTION_SECONDS).exp();
        self.body.y += (server.y - self.body.y) * blend;
        let guard = shore(&self.body, &server, block);
        if !ease_toward(&mut self.body, server, age, dt, &guard) {
            return;
        }
        self.body.vx += (server.vx - self.body.vx) * blend;
        self.body.vz += (server.vz - self.body.vz) * blend;
        self.body.spin += (server.spin - self.body.spin) * blend;
    }
}

/// Eases a raft drawn ahead of the server toward the server's raft as its own
/// velocity will have carried it by now, `age` seconds after the snapshot.
/// Answers `false` when it was too far out to ease and was put there instead.
///
/// One rule for both ways a raft is drawn ahead (`Steering`, `Glide`), so the
/// rower's raft and the one they are watching settle onto the server the same
/// way and by the same numbers.
///
/// **Each axis of the easing is kept only where the hull fits** (`shore`).
/// The aim is the server's raft carried on by its velocity, and in the tick
/// before the server stops a raft at a bank that velocity is still the full
/// speed -- so the aim was inside the bank, and both rafts drawn ahead were
/// eased into it: the passenger's ran a tenth of a block up the beach and
/// slid back off it over a correction's length, carrying everybody on it,
/// and the rower's, once inside, was a raft that did not fit where it was,
/// which `raft::step` holds still -- the oars stopped answering until the
/// easing had dragged it out again
/// (`a_raft_drawn_ahead_of_the_server_is_never_drawn_into_the_bank_it_stops_at`).
fn ease_toward(body: &mut Body, server: Body, age: f32, dt: f32, fits: &impl Fn(&Body) -> bool) -> bool {
    let age = age.clamp(0.0, 0.5);
    let (tx, tz) = (server.x + f64::from(server.vx * age), server.z + f64::from(server.vz * age));
    let (ex, ez) = (tx - body.x, tz - body.z);
    let off = ex.hypot(ez);
    if off > f64::from(SNAP_BEYOND) || !body.is_sane() {
        *body = server;
        return false;
    }
    let blend = 1.0 - (-dt.max(0.0) / CORRECTION_SECONDS).exp();
    if off > f64::from(CORRECTION_DEAD_ZONE) {
        let eased = Body { x: body.x + ex * f64::from(blend), ..*body };
        if fits(&eased) {
            body.x = eased.x;
        }
        let eased = Body { z: body.z + ez * f64::from(blend), ..*body };
        if fits(&eased) {
            body.z = eased.z;
        }
    }
    let aim = Body { yaw: server.yaw + server.spin * age, ..server };
    let yaw_off = turned(body, &aim);
    if yaw_off.abs() > 0.01 {
        let eased = Body { yaw: (body.yaw + yaw_off * blend).rem_euclid(std::f32::consts::TAU), ..*body };
        if fits(&eased) {
            body.yaw = eased.yaw;
        }
    }
    true
}

/// Whether a raft drawn ahead of the server may be put at a pose: where the
/// hull fits (`raft::fits`) -- **but only while this client's world agrees
/// with the server's about the raft.** A raft drawn where its hull does not
/// fit, or a server raft that does not fit in this client's copy of the
/// world, is this client's world being out of date (a chunk not here yet, a
/// block the server has not heard about), and a test against it would hold
/// the raft off the server's for as long as that lasted. Then anything goes,
/// as it did before there was a test at all.
fn shore<'a, F>(body: &Body, server: &Body, block: &'a F) -> impl Fn(&Body) -> bool + 'a
where
    F: Fn(i32, i32, i32) -> Option<BlockId>,
{
    let fits = |b: &Body| raft::fits(b.x, b.y, b.z, b.yaw, block);
    let agreed = fits(body) && fits(server);
    move |b: &Body| !agreed || raft::fits(b.x, b.y, b.z, b.yaw, block)
}

/// A raft nobody on this client is rowing, as it is drawn and stood on: carried
/// on from its last snapshot by the velocity that snapshot gave it, and eased
/// toward where that snapshot says it will be by now.
///
/// **Carried forward, not interpolated behind**, and the difference is what a
/// passenger feels. A raft used to be drawn the way every entity is
/// (`Entity::drawn`): eased from the second-last snapshot to the last over one
/// tick, and then *held* until the next one came. A snapshot a few
/// milliseconds late is invisible on a deer. On a raft it is the deck stopping
/// under the feet and lurching on when the snapshot lands -- and the view is
/// carried by that deck (`Riding::carry_player`), so the whole world stuttered
/// round a passenger who was standing still. Over a real socket
/// (`over_a_socket`), 27 of 239 frames under way covered less than half the
/// distance of the frames around them, and the passenger's view trembled by
/// 3.8 cm, while the rower's predicted raft beside it did neither.
///
/// A raft's velocity is in its snapshot, so its path between two of them is
/// known and not guessed, and it changes smoothly -- thrust, drag, the wind --
/// everywhere but at a shore, where it stops. So the velocity is taken as it
/// comes rather than eased: eased, a raft that had struck a bank would run on
/// into it for a correction's length.
///
/// Rejected: interpolating further behind, a tick or two of buffer, which is
/// the usual cure. It puts every passenger's world another tick in the past,
/// and a snapshot later than the buffer still holds the deck -- a debug server
/// that is making chunks runs late by more than any buffer worth having.
/// Rejected too: predicting with `raft::step` as the rower does. A passenger
/// does not know the rower's turn, and a step without it decelerates between
/// snapshots, to be pulled forward again at every one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glide {
    pub body: Body,
}

impl Glide {
    pub fn new(from: Body) -> Self {
        Self { body: from }
    }

    /// One frame: on by the server's velocity, then toward the server's raft as
    /// it will be `age` seconds after its snapshot.
    ///
    /// **Tested against the shore** (`raft::fits`, through `shore`), an axis
    /// at a time as `raft::step` moves one. It was not, on the argument that
    /// a glide is never more than a snapshot's age ahead of a raft the server
    /// has already stopped and is eased back out of the bank before anyone
    /// sees it go in. They saw it: a tenth of a block up the beach at a
    /// rower's pace, more behind a late snapshot or under sail, and then a
    /// slide back off it over a correction's length with every passenger
    /// carried along -- a raft that ran aground and was pushed off again
    /// each time it touched a bank.
    pub fn advance<F>(&mut self, server: Body, age: f32, dt: f32, block: &F)
    where
        F: Fn(i32, i32, i32) -> Option<BlockId>,
    {
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        self.body.vx = server.vx;
        self.body.vz = server.vz;
        self.body.spin = server.spin;
        self.body.sail = server.sail;
        // Nothing to predict about a sail nobody here has a hand on, and
        // taken as it comes rather than eased for the reason the velocity is:
        // somebody at that mast braced the yard, and a yard that swung there
        // over half a second would be a control with lag drawn onto it.
        self.body.sail_angle = server.sail_angle;
        let guard = shore(&self.body, &server, block);
        let on = Body { x: self.body.x + f64::from(self.body.vx * dt), ..self.body };
        if guard(&on) {
            self.body.x = on.x;
        }
        let on = Body { z: self.body.z + f64::from(self.body.vz * dt), ..self.body };
        if guard(&on) {
            self.body.z = on.z;
        }
        let on = Body { yaw: (self.body.yaw + self.body.spin * dt).rem_euclid(std::f32::consts::TAU), ..self.body };
        if guard(&on) {
            self.body.yaw = on.yaw;
        }
        // The waterline settles on the server a step at a time (`raft::settle`),
        // and a deck that took those steps as they came would jolt whoever is
        // standing on it.
        let blend = 1.0 - (-dt / CORRECTION_SECONDS).exp();
        self.body.y += (server.y - self.body.y) * blend;
        ease_toward(&mut self.body, server, age, dt, &guard);
    }
}

/// What to tell the server about the local player's feet this frame.
#[derive(Debug, Clone)]
pub enum DeckTransform {
    /// Not on a raft: the ordinary world transform is the caller's to send.
    NotAboard,
    /// On a raft, and nothing about it has changed enough to say.
    Quiet,
    /// On a raft: send this.
    Send(ClientMessage),
}

/// The local player's raft, across frames.
#[derive(Debug, Default)]
pub struct Riding {
    /// The deck the feet were on at the end of the last frame, as it was then.
    aboard: Option<(EntityId, Body)>,
    /// How far that deck turned in the last `carry_player`. See
    /// `turned_this_frame`.
    turned: f32,
    /// How far it carried the feet in the last `carry_player`. See
    /// `shifted_this_frame`.
    shifted: glam::DVec3,
    /// The oars last sent, and when.
    last_row: Option<(Instant, Oars)>,
    /// The sail angle this client's own hand is asking for: which raft, the
    /// angle, and when the hand last moved it. See [`TRIM_HOLD`].
    trim: Option<(EntityId, f32, Instant)>,
    /// The angle last sent, for which raft, and when.
    last_trim: Option<(Instant, EntityId, f32)>,
    /// The deck transform last sent: when, where on the deck, and the look.
    last_deck: Option<(Instant, EntityId, [f32; 3], f32, f32)>,
}

impl Riding {
    /// The raft the feet are on, if any. Only the tests ask: the frame reads
    /// the deck through `carry`, which needs the body as well as the id.
    #[cfg(test)]
    pub fn aboard(&self) -> Option<EntityId> {
        self.aboard.map(|(id, _)| id)
    }

    /// Whether the feet ended the last frame on a deck, which is whether the
    /// view is being carried: the frame rebuilds the moving geometry on every
    /// frame that is (`dynamic_rebuild_due`).
    pub fn is_aboard(&self) -> bool {
        self.aboard.is_some()
    }

    /// The deck the feet are on and the raft it belongs to, as that raft was
    /// drawn on the last frame -- which is where the sail's dial reads its
    /// heading and its trim from (`ui::hud::sail_gauge`).
    pub fn aboard_raft(&self) -> Option<(EntityId, Body)> {
        self.aboard
    }

    /// Before physics: carries the feet, and the view, from where the deck was
    /// last frame to where it is now.
    ///
    /// **Before the collider runs, not after.** Carried afterwards, the
    /// collider would already have tested the feet against a deck that has
    /// moved out from under them, and the first frame a raft pulls away is a
    /// player dropped a centimetre into it and lifted back out -- a shudder at
    /// every stroke.
    ///
    /// The view turns with the deck, so a rider looking at the far shore keeps
    /// looking at it as the raft comes about rather than having it swing
    /// across their screen.
    pub fn carry_player(&mut self, decks: &[RaftPose], position: &mut glam::DVec3, yaw: &mut f32) {
        self.turned = 0.0;
        self.shifted = glam::DVec3::ZERO;
        let Some((id, then)) = self.aboard else {
            return;
        };
        let Some(pose) = decks.iter().find(|pose| pose.id == id) else {
            self.aboard = None;
            return;
        };
        let carried = carry(&then, &pose.now, *position);
        self.shifted = carried - *position;
        *position = carried;
        let turn = turned(&then, &pose.now);
        *yaw += turn;
        self.turned = turn;
        self.aboard = Some((id, pose.now));
    }

    /// How far the deck under the feet turned in the last `carry_player`, in
    /// radians: what the body is turned by (`OwnBody::carried`), so it
    /// comes about with the raft and not after it. Nought off a deck.
    pub fn turned_this_frame(&self) -> f32 {
        self.turned
    }

    /// How far the deck carried the feet in the last `carry_player`, in
    /// blocks: travel that is the raft's and not a stride of the body's own
    /// (`OwnBody::carried`). Nought off a deck.
    pub fn shifted_this_frame(&self) -> glam::DVec3 {
        self.shifted
    }

    /// After physics: which deck the feet ended up on.
    pub fn settle(&mut self, decks: &[RaftPose], feet: glam::DVec3) {
        self.aboard = deck_under(feet, decks)
            .and_then(|(id, _)| decks.iter().find(|pose| pose.id == id))
            .map(|pose| (pose.id, pose.now));
    }

    /// The raft whose sail is at this player's hand, if any: theirs to brace.
    ///
    /// **At the oars, or standing by the mast** -- the player's own two
    /// cases. The rower reaches the sheets from the stern because a rower is
    /// the one working the raft; anybody else has to walk forward to the
    /// mast, which is what makes a sail something a second person aboard is
    /// *for*. Nothing to trim while the sail is furled.
    ///
    /// The same rule the server checks (`rafts::trim`), which is the point:
    /// the client must not offer a drag the server is going to throw away.
    pub fn sail_at_hand(&self, rowing: Option<EntityId>, feet: glam::DVec3) -> Option<EntityId> {
        let (id, body) = self.aboard?;
        if !body.sail {
            return None;
        }
        (rowing == Some(id) || raft::at_the_sail(body.local_of(feet.to_array()))).then_some(id)
    }

    /// Turns the sail of `raft` by `by` radians and answers where it now is.
    ///
    /// Measured from wherever the yard already is -- this client's own held
    /// angle if it has one, and otherwise the angle the deck under the feet
    /// came with -- so a drag picks the yard up where it was left rather than
    /// snapping it to some middle first.
    pub fn turn_sail(&mut self, raft: EntityId, by: f32, now: Instant) -> f32 {
        let from = match self.trim {
            Some((id, angle, _)) if id == raft => angle,
            _ => self.aboard.filter(|(id, _)| *id == raft).map_or(0.0, |(_, body)| body.sail_angle),
        };
        let angle = raft::trim_clamped(from + if by.is_finite() { by } else { 0.0 });
        self.trim = Some((raft, angle, now));
        angle
    }

    /// The angle this client is holding the sail at, for the frame to draw
    /// and predict with. `None` once the hand has been off it long enough for
    /// the server's answer to have come round -- see [`TRIM_HOLD`].
    pub fn held_trim(&self, now: Instant) -> Option<(EntityId, f32)> {
        self.trim
            .filter(|(_, _, at)| now.saturating_duration_since(*at) < TRIM_HOLD)
            .map(|(id, angle, _)| (id, angle))
    }

    /// The sail angle to send, if it is time to send it: on any change, and
    /// no faster than [`TRIM_RESEND`].
    ///
    /// **Not repeated while nothing is moving**, unlike the oars. The oars
    /// are repeated because the server drops a stroke it has not heard about
    /// for a second, on purpose, so that a client that went away does not row
    /// on by itself; a sail braced and left alone is just a sail, and a raft
    /// whose yard sprang square because its owner stopped touching it would
    /// be a raft nobody could moor rigged.
    pub fn trim_message(&mut self, now: Instant) -> Option<ClientMessage> {
        let (raft, angle) = self.held_trim(now)?;
        let due = match self.last_trim {
            None => true,
            // The raft as well as the angle: braced to the same figure on a
            // second raft, the message still has to go, or the sail the
            // player is actually standing at never moves.
            Some((at, last_raft, last)) => {
                (last_raft != raft || (last - angle).abs() > 1e-3)
                    && now.saturating_duration_since(at) >= TRIM_RESEND
            }
        };
        if !due {
            return None;
        }
        self.last_trim = Some((now, raft, angle));
        Some(ClientMessage::Trim { raft, angle })
    }

    /// The oars to send, if it is time to send them: on any change, and every
    /// `ROW_RESEND` while anyone is pulling.
    pub fn row_message(&mut self, raft: EntityId, oars: Oars, now: Instant) -> Option<ClientMessage> {
        let oars = oars.clamped();
        let due = match self.last_row {
            None => oars.pulling(),
            Some((at, last)) => {
                let changed = (last.stroke - oars.stroke).abs() > 0.05 || (last.turn - oars.turn).abs() > 0.05;
                changed || (oars.pulling() && now.saturating_duration_since(at) >= ROW_RESEND)
            }
        };
        if !due {
            return None;
        }
        self.last_row = Some((now, oars));
        Some(ClientMessage::Row { raft, stroke: oars.stroke, turn: oars.turn })
    }

    /// Where the feet are on the deck, for the server, at the rate and on the
    /// terms the world transform is sent (`maybe_send_transform`): no more
    /// often than `interval`, and not at all while nothing has changed.
    ///
    /// **A rider standing still on a moving raft sends nothing**, because
    /// nothing about them has changed: their place on the deck is the same,
    /// and it is the server that carries them.
    #[allow(clippy::too_many_arguments)]
    pub fn deck_message(
        &mut self,
        feet: glam::DVec3,
        yaw: f32,
        pitch: f32,
        grounded: bool,
        now: Instant,
        interval: Duration,
        sequence: &mut u32,
    ) -> DeckTransform {
        let Some((id, body)) = self.aboard else {
            self.last_deck = None;
            return DeckTransform::NotAboard;
        };
        let local = body.local_of(feet.to_array());
        if let Some((at, last_id, last, last_yaw, last_pitch)) = self.last_deck {
            if now.saturating_duration_since(at) < interval {
                return DeckTransform::Quiet;
            }
            let moved = (0..3).any(|a| (local[a] - last[a]).abs() > 0.01);
            let looked = (yaw - last_yaw).abs() > 0.01 || (pitch - last_pitch).abs() > 0.01;
            if last_id == id && !moved && !looked {
                return DeckTransform::Quiet;
            }
        }
        self.last_deck = Some((now, id, local, yaw, pitch));
        *sequence = sequence.wrapping_add(1);
        DeckTransform::Send(ClientMessage::Deck {
            raft: id,
            x: f64::from(local[0]),
            y: f64::from(local[1]),
            z: f64::from(local[2]),
            yaw,
            pitch,
            on_ground: grounded,
            sequence: *sequence,
        })
    }
}

#[cfg(test)]
#[path = "riding_tests.rs"]
mod tests;
