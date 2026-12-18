//! A body's signals to other bodies: the whistle (`primitive_shared::whistle`)
//! and the crouch (`Posture::Crouching`).
//!
//! Neither touches the world, and both are about who notices: a whistle is
//! heard by everybody within reach -- friends and deer alike -- and a crouch
//! is the opposite, a body made small and quiet.

use crate::*;
use primitive_shared::wrap::Row;

/// **A whistle, judged and passed on.** Refused inside the cooldown, and
/// silently: the whistler's own client keeps the same clock
/// (`whistle::COOLDOWN_SECONDS`) and never sends one early. Otherwise every
/// player within `whistle::REACH` -- the whistler too, who hears their own --
/// is told who and where (`ServerMessage::Whistled`), and every animal whose
/// ears reach it is startled (`Animals::startle_by_sound`).
///
/// **Allowed to a downed body** (`connection::refused_while_downed`): lying
/// in the grass with a minute left is the moment a whistle is for.
///
/// Answers whether it was passed on, for the tests.
pub(crate) fn whistle(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, now: Instant) -> bool {
    let at = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return false;
        }
        let cooling = state
            .whistled_at
            .is_some_and(|then| now.saturating_duration_since(then).as_secs_f32() < primitive_shared::whistle::COOLDOWN_SECONDS);
        if cooling {
            return false;
        }
        state.whistled_at = Some(now);
        state.position
    };
    let wrap = ctx.world.wrap();
    let message = ServerMessage::Whistled { by: handle.id, at };
    let reach = primitive_shared::whistle::REACH;
    for other in ctx.registry.handles() {
        let near = {
            let state = other.state.lock().unwrap_or_else(|e| e.into_inner());
            // East the short way round on a planet, as the anticheat
            // measures it: a friend over the date line is a stride away.
            let dx = wrap.kept_east_of(at.0, Row::of(at.2), state.position.0, Row::of(state.position.2));
            let (dy, dz) = (state.position.1 - at.1, state.position.2 - at.2);
            dx * dx + dy * dy + dz * dz <= reach * reach
        };
        if near {
            other.send(message.clone());
        }
    }
    ctx.animals
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .startle_by_sound(primitive_shared::geometry::narrow(at), primitive_shared::whistle::LOUDNESS_TO_AN_ANIMAL);
    true
}

/// **Crouched, or stood up**, as the client said (`ClientMessage::Crouch`).
///
/// Kept for the snapshot and the animals (`PlayerSign::low`), and handed to
/// the anticheat, which bills a crouched body against a crouch's pace
/// (`AntiCheat::set_crouching`) -- the one thing that makes the flag cost
/// what it buys.
pub(crate) fn crouch(handle: &Arc<players::PlayerHandle>, down: bool) {
    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
    state.crouching = down;
    state.anticheat.set_crouching(down);
}
