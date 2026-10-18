//! The two halves of low gravity. See `lib.rs` for why there are two.

use glam::{DVec3, Vec3};
use primitive::logic::chunk_manager::ChunkManager;
use primitive::logic::physics::{Player, GRAVITY, JUMP_VELOCITY};
use primitive::rustmod::{player_step, ClientRegistrar};
use primitive_server::anticheat::{AntiCheat, Verdict};
use primitive_server::rustmod::{fall_damage, judge_move, ServerRegistrar};
use primitive_server::world::World;

/// How much of the game's gravity is left.
pub const SHARE: f32 = 0.25;

/// How high a standing jump now goes, in blocks: `v² / 2g` under the
/// gravity that is left. The game's own jump is 1.45; this is 5.8.
pub fn jump_height() -> f32 {
    JUMP_VELOCITY * JUMP_VELOCITY / (2.0 * -GRAVITY * SHARE)
}

pub fn client(registrar: &mut ClientRegistrar) {
    registrar.player_step(step);
}

pub fn server(registrar: &mut ServerRegistrar) {
    registrar.judge_move(judge);
    registrar.fall_damage(landing);
}

/// The client's half: the game's own step, then three quarters of the
/// gravity it applied given back.
///
/// **A wrap and not a copy of the step.** The step is a thousand lines of
/// collider, water, stairs and coils, and a mod that copied it to change
/// one constant would be a mod that broke the next time any of those
/// changed. What gravity did this step is exactly `GRAVITY * dt` on a
/// body in the air and out of the water, so that is what is handed back,
/// and everything else stays the game's.
#[allow(clippy::too_many_arguments)]
fn step(
    player: &mut Player,
    chunks: &ChunkManager,
    others: &[DVec3],
    wish_dir: Vec3,
    look: Vec3,
    jump_pressed: bool,
    jump_held: bool,
    sprinting: bool,
    dt: f32,
    next: &player_step::Next,
) {
    next.call(player, chunks, others, wish_dir, look, jump_pressed, jump_held, sprinting, dt);
    if !player.grounded && !player.in_water && !player.flying {
        player.velocity.y -= GRAVITY * (1.0 - SHARE) * dt;
    }
}

/// The server's half of the body: the same judgement, with the climb a
/// body may make in the air and the time it may hang there as high and as
/// long as a jump now goes.
///
/// The thresholds are this player's own copy (`AntiCheat::settings_mut`),
/// raised for this one call and put back -- so a server running this mod
/// beside another that also wraps the judgement hands it the thresholds it
/// would have had.
#[allow(clippy::too_many_arguments)]
fn judge(
    cheat: &mut AntiCheat,
    x: f64,
    y: f64,
    z: f64,
    on_ground: bool,
    sequence: u32,
    world: &World,
    next: &judge_move::Next,
) -> Verdict {
    let settings = cheat.settings_mut();
    let (ascent, hover) = (settings.max_airborne_ascent, settings.max_hover_seconds);
    // Raised by the share, not set: an operator who allowed a higher
    // climb for some reason of their own keeps that margin, scaled.
    settings.max_airborne_ascent = ascent / SHARE;
    settings.max_hover_seconds = hover / SHARE.sqrt();
    let verdict = next.call(cheat, x, y, z, on_ground, sequence, world);
    let settings = cheat.settings_mut();
    settings.max_airborne_ascent = ascent;
    settings.max_hover_seconds = hover;
    verdict
}

/// What a landing costs: the game's own price for the drop that lands at
/// the same speed under the game's gravity. A fall of `d` under a quarter
/// of the pull ends at the speed of a fall of `d / 4` under the whole of
/// it, and speed at the ground is what breaks a leg.
fn landing(distance: f32, water_depth: u32, kilograms: f32, next: &fall_damage::Next) -> f32 {
    next.call(distance * SHARE, water_depth, kilograms)
}
