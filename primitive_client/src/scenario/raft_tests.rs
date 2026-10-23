//! **A raft, as the one aboard it feels it**: "на плоту игрок не
//! поворачивается вместе с ним", and "игрок должен иметь возможность
//! смотреть в любую сторону и, например, видеть своё тело сзади".
//!
//! Played on a pool deep enough for the sea's circulation to carry what
//! floats on it (`raft::sea_drift`), with the anticheat on: the raft out of
//! the pack, the player onto its stern and at the oars, a stroke and a turn
//! held until it has come right round, a look turned once round over the
//! shoulder, and the oars rested while the current carries it -- asked a
//! frame at a time where the view and the body face against the deck they
//! stand on.

use super::*;
use crate::logic::player_pose::shortest_turn;
use primitive_shared::protocol::EntityId;
use primitive_shared::raft::Body;
use primitive_shared::types as t;

/// How deep the pool is, in cells: past `fluid::CURRENT_FROM` by enough for
/// the circulation to be felt at better than half its strength.
const DEPTH: i32 = 22;
/// Its side, in cells.
const SIDE: i32 = 13;

/// The pool, east of `x0` and either side of `z`, its water level with the
/// field: the raft floats where the player walks.
///
/// Poured a layer at a time from the bottom: the whole pool at once is more
/// block changes than the server streams to a client inside `build`'s wait.
fn sea(s: &mut Scenario, x0: i32, z: i32) {
    let half = SIDE / 2;
    for y in GROUND - DEPTH + 1..=GROUND {
        s.fill((x0, y, z - half), (x0 + SIDE - 1, y, z + half), t::BLOCK_WATER);
    }
}

/// The raft out of the pack onto the pool by the game's own right click, and
/// its id once this client draws it.
fn launch(s: &mut Scenario, cell: (i32, i32, i32)) -> EntityId {
    s.give(t::BLOCK_RAFT, 1);
    s.select(t::BLOCK_RAFT);
    s.look_at_face(cell, (0, 1, 0));
    s.use_aimed();
    assert!(s.until(5.0, |s| !s.rafts().is_empty()), "the raft never reached the water: {:?}", s.notice);
    s.rafts()[0].id
}

/// The player on the stern and at the oars: stood on the deck, the deck
/// told to the server by the frame's own carry and settle, and the oars
/// asked for -- what a click on the timber sends (`frame::events`).
fn take_the_oars(s: &mut Scenario, raft: EntityId) {
    let deck = s.rafts().iter().find(|pose| pose.id == raft).expect("the raft").now;
    let stern = deck.world_of([-0.9, 0.0, 0.0]);
    s.stand_at((stern[0], stern[1], stern[2]));
    assert!(s.until(3.0, |s| s.aboard().is_some_and(|(id, _)| id == raft)), "the player never stood on the deck");
    // A frame or two for the deck to reach the server (`Riding::deck_message`).
    s.seconds(0.3);
    s.send(ClientMessage::UseRaft { raft });
    assert!(s.until(5.0, |s| s.rowing().is_some_and(|steering| steering.id == raft)), "the oars were never handed over");
    s.seconds(0.5);
}

/// The raft under the feet as it was drawn this frame.
fn deck(s: &Scenario) -> Body {
    s.aboard().expect("off the raft").1
}

/// Where the view and the body face against the deck, this frame, in
/// radians: nought is the bow.
fn against_the_deck(s: &Scenario) -> (f32, f32) {
    let yaw = deck(s).yaw;
    let body = s.own_body.pose().expect("a body under the eye").yaw;
    (shortest_turn(yaw, s.camera.yaw), shortest_turn(yaw, body))
}

#[derive(Debug, Default)]
struct Held {
    frames: usize,
    /// How far the deck turned, in all.
    turned: f32,
    /// The furthest the view strayed from where it began on the deck.
    view: f32,
    /// The furthest the body was from the bow.
    body: f32,
}

/// `seconds` of frames, the look turned by `look` radians a second as a
/// hand on the mouse turns it, asking each how far the view strayed on the
/// deck from where the hand has put it and how far the body is off the bow.
fn watch(s: &mut Scenario, seconds: f32, look: f32, mut until: impl FnMut(&Held) -> bool) -> Held {
    let mut held = Held::default();
    let (view_at, _) = against_the_deck(s);
    let mut looked = 0.0f32;
    let mut was = deck(s).yaw;
    for _ in 0..(seconds / FRAME) as usize {
        s.camera.yaw += look * FRAME;
        looked += look * FRAME;
        s.frame();
        let now = deck(s).yaw;
        held.turned += shortest_turn(was, now);
        was = now;
        let (view, body) = against_the_deck(s);
        held.view = held.view.max(shortest_turn(view_at + looked, view).abs());
        held.body = held.body.max(body.abs());
        held.frames += 1;
        if until(&held) {
            break;
        }
    }
    held
}

/// "На плоту игрок не поворачивается вместе с ним." Rowed right round, the
/// rower's view stays where it was on the deck and the body on the stern
/// faces the bow, every frame; a look turned once round over the shoulder
/// leaves the body facing the bow; and with the oars rested, the sea carries
/// the raft and the rower on it as one. Never a correction.
#[test]
fn a_rower_rowed_right_round_and_drifting_turns_with_the_raft_and_looks_round_it_freely() {
    let mut s = Scenario::new();
    s.shoot_own_body = true;
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0 + 1, z));
    sea(&mut s, x0 + 2, z);
    let raft = launch(&mut s, (x0 + 4, GROUND, z));
    take_the_oars(&mut s, raft);
    s.face(deck(&s).yaw);
    s.camera.pitch = -0.35;
    s.seconds(0.5);
    s.shot_live("raft/before-the-turn");

    // A stroke and the turn held, until the raft has come right round.
    s.hold(Action::Forward);
    s.hold(Action::Right);
    let half = watch(&mut s, 20.0, 0.0, |held| held.turned.abs() >= std::f32::consts::FRAC_PI_2);
    s.shot_live("raft/half-way-round");
    let rest = watch(&mut s, 20.0, 0.0, |held| held.turned.abs() >= std::f32::consts::FRAC_PI_2);
    s.release_all();
    let turn = Held {
        frames: half.frames + rest.frames,
        turned: half.turned + rest.turned,
        view: half.view.max(rest.view),
        body: half.body.max(rest.body),
    };
    s.shot_live("raft/after-the-turn");
    eprintln!("[raft] turn: {turn:?} corrections {:?}", s.corrections);
    assert!(turn.turned.abs() >= std::f32::consts::PI, "the raft never came right round: {turn:?}");
    assert!(turn.view < 0.01, "the view strayed {:.3} rad on the deck as the raft came round: {turn:?}", turn.view);
    assert!(turn.body < 0.05, "the body faced {:.3} rad off the bow as the raft came round: {turn:?}", turn.body);
    // ...and the line the server sends the rower of their own figure turned
    // with it: it used to keep the heading the oars were taken at, a change
    // of a fortieth of a radian a tick never adding up to a resend.
    s.seconds(0.5);
    let own = s.remote.own_state().expect("the rower's own line").yaw;
    let server = s.rafts().iter().find(|pose| pose.id == raft).expect("the raft").latest.yaw;
    assert!(shortest_turn(server, own).abs() < 0.06, "the rower's own line faces {own:.3} on a raft at {server:.3}");

    // A look turned once round, over the right shoulder and on behind.
    let look = watch(&mut s, 4.0, std::f32::consts::TAU / 4.0, |_| false);
    eprintln!("[raft] look round: {look:?}");
    assert!(look.view < 0.01, "the look was not the hand's: {look:?}");
    assert!(look.body < 0.05, "the body turned {:.3} rad off the bow under a look round: {look:?}", look.body);
    // ...and stopped behind, looking down at the body's own back.
    let behind = deck(&s).yaw + std::f32::consts::PI;
    s.face(behind);
    s.camera.pitch = -0.6;
    s.seconds(0.5);
    s.shot_live("raft/looking-back-at-the-body");
    let (_, body) = against_the_deck(&s);
    assert!(body.abs() < 0.05, "looking back, the body turned {body:.3} rad off the bow");

    // The oars rested: the sea carries the raft and the rower with it.
    s.face(deck(&s).yaw);
    s.camera.pitch = -0.35;
    let from = deck(&s);
    let drift = watch(&mut s, 6.0, 0.0, |_| false);
    let to = deck(&s);
    let carried = (to.x - from.x).hypot(to.z - from.z);
    eprintln!("[raft] drift: {drift:?}, carried {carried:.2} blocks");
    assert!(carried > 0.3, "the sea never carried the raft: {carried:.2} blocks");
    assert!(drift.view < 0.01 && drift.body < 0.05, "drifting, the rower came apart from the raft: {drift:?}");
    assert!(s.corrections.is_empty(), "the server corrected the rower: {:?}", s.corrections);
}

/// "На плоту игрок не поворачивается вместе с ним", from the shore: a friend
/// watches the rower pull the raft along and round with their look turned
/// over the side. On the friend's screen the rower sits facing the bow of
/// the raft the friend draws, and is never drawn walking -- the deck's
/// travel is the deck's (`RemotePlayers::ride`, `OnDeck`), as it is for the
/// rower's own body (`OwnBody::carried`).
#[test]
fn a_friend_on_the_shore_sees_the_rower_sit_facing_the_bow_and_not_walk() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0 + 1, z));
    sea(&mut s, x0 + 2, z);
    let raft = launch(&mut s, (x0 + 4, GROUND, z));
    let mut friend = s.join("friend");
    friend.shoot_others = true;
    friend.stand_at(feet_on(x0, z + 2));
    take_the_oars(&mut s, raft);
    friend.seconds(0.5);
    // Looking over the starboard side, the way a rower watches the bank.
    s.face(deck(&s).yaw + 1.0);
    s.camera.pitch = -0.2;
    s.hold(Action::Forward);
    s.hold(Action::Right);
    let from = deck(&s);
    let (mut hips, mut walking, mut seen) = (0.0f32, 0.0f32, 0);
    for frame in 0..(4.0 / FRAME) as usize {
        s.frame();
        friend.frame();
        let Some(rower) = friend.remote.iter().next().map(|rower| rower.pose()) else { continue };
        let Some(drawn) = friend.rafts().iter().find(|pose| pose.id == raft).map(|pose| pose.now) else { continue };
        // A second for the seat and the stroke to be under way.
        if frame < (1.0 / FRAME) as usize || rower.posture != primitive_shared::protocol::Posture::Sitting {
            continue;
        }
        seen += 1;
        hips = hips.max(shortest_turn(drawn.yaw, rower.yaw).abs());
        walking = walking.max(rower.speed);
        if frame % 20 == 0 {
            let [x, y, z] = drawn.world_of([0.0, 0.8, 0.0]);
            friend.look_at(DVec3::new(x, y, z));
            friend.shot_live(&format!("raft/rower-from-the-shore-{frame:03}"));
        }
    }
    s.release_all();
    let to = deck(&s);
    let carried = (to.x - from.x).hypot(to.z - from.z);
    eprintln!("[raft] from the shore: hips {hips:.3} rad off the bow, walking {walking:.2} b/s, carried {carried:.2} blocks, {seen} frames");
    assert!(seen > 60, "the friend never saw the rower seated on the raft ({seen} frames)");
    assert!(carried > 1.0, "the raft was never rowed anywhere: {carried:.2} blocks");
    assert!(hips < 0.1, "on the friend's screen the rower sat {hips:.2} rad off the bow");
    assert!(walking < crate::logic::player_pose::STANDING, "on the friend's screen the rower was drawn walking at {walking:.2} blocks a second");
}
