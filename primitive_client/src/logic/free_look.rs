//! **Looking about without turning**: a key held (`keybinds::Action::FreeLook`,
//! left Alt) and the mouse turns the head alone.
//!
//! "сделай поворот только головы, зажав Alt, ограничив, чтобы игрок не
//! крутил 360". While the key is down the body -- the way the keys walk,
//! what the figure faces -- stays where it was, and the look goes as far
//! round it as a neck and a pair of shoulders carry a head
//! (`player_pose::FREE_LOOK`, a hundred degrees). Let go, and the view comes
//! back to the body over `RETURN_SECONDS`.
//!
//! ## How it is kept
//!
//! As an **offset of the view from the body**, never as a second camera: the
//! camera's yaw and pitch stay what the eye sees and what the crosshair aims
//! along, so every system that aims -- a dig, a blow, a placement -- aims
//! where the player is looking, which is the point of looking. What changes
//! is the one thing that asked the camera which way the *body* faces: the
//! walk (`steering`, read by `wish_direction`), and the figure's facing
//! (`own_body`, `PlayerState::free_look`).
//!
//! Weighed: *the camera frozen and a head offset kept beside it* -- every
//! one of the dozen places that reads `camera.yaw` to aim would then have
//! to be taught to add the offset, and the first one missed digs the block
//! the body faces rather than the one in the middle of the screen.
//!
//! ## Not on the glass
//!
//! A phone has two thumbs, one on the stick and one on the look, and a held
//! button for this takes one of them off its job. Standing, a look round on
//! a phone already turns only the head -- the body comes round only past
//! `player_pose`'s dead zone of fifty degrees -- which is most of what a
//! free look is for.

use crate::logic::player_pose::{shortest_turn, FREE_LOOK};

/// How long the view takes to come back to the body when the key is let go,
/// in seconds.
pub const RETURN_SECONDS: f32 = 0.2;

#[derive(Debug, Default, Clone, Copy)]
pub struct FreeLook {
    /// The key is held.
    held: bool,
    /// How far the view is from the body, yaw and pitch, in radians.
    offset: (f32, f32),
    /// Where the body faces while the key is held, yaw and pitch: kept, not
    /// worked out from the view, because by the time this is asked the
    /// mouse has already moved the view.
    body: (f32, f32),
    /// Coming back: the offset when the key was let go, and seconds since.
    returning: Option<((f32, f32), f32)>,
}

impl FreeLook {
    /// Whether the head is looking about on its own -- what the server is
    /// told (`ClientMessage::FreeLook`) and the figure draws.
    pub fn is_held(&self) -> bool {
        self.held
    }

    /// The way the body faces and the keys walk, out of the camera's yaw.
    pub fn steering(&self, camera_yaw: f32) -> f32 {
        camera_yaw - self.offset.0
    }

    /// **The body's own look, while the head looks about and while the view
    /// comes back to the body after**, out of the camera's yaw and pitch:
    /// what the figure faces and the arms are held along
    /// (`own_body::LookingAbout`). Nothing once the view is the body's.
    ///
    /// Through the way back too, because the arms wait for the view where
    /// they are: handed nothing at the moment the key was let go, they would
    /// have jumped from the body's side to the middle of a view still
    /// turning back to them.
    pub fn looking_about(&self, yaw: f32, pitch: f32) -> Option<crate::logic::own_body::LookingAbout> {
        (self.held || self.returning.is_some()).then_some(crate::logic::own_body::LookingAbout {
            yaw: yaw - self.offset.0,
            pitch: pitch - self.offset.1,
            held: self.held,
        })
    }

    /// One frame, after the mouse has turned the camera: `held` is the key.
    /// Holds the view inside the body's reach while held, and brings it
    /// back after.
    pub fn step(&mut self, held: bool, dt: f32, yaw: &mut f32, pitch: &mut f32) {
        if held && !self.held {
            // Pressed: the body is where the view is now, or where a view
            // still coming back from the last look said it was.
            self.returning = None;
            self.body = (*yaw - self.offset.0, *pitch - self.offset.1);
        }
        if !held && self.held {
            self.returning = Some((self.offset, 0.0));
        }
        self.held = held;
        if held {
            // Whatever the mouse did this frame, it did to the view alone:
            // the body stays, and the view is held within reach of it.
            let turned = shortest_turn(self.body.0, *yaw).clamp(-FREE_LOOK, FREE_LOOK);
            *yaw = self.body.0 + turned;
            self.offset = (turned, *pitch - self.body.1);
            return;
        }
        if let Some((from, t)) = self.returning {
            let t = (t + dt / RETURN_SECONDS).min(1.0);
            let k = 1.0 - t * t * (3.0 - 2.0 * t);
            let to = (from.0 * k, from.1 * k);
            *yaw += to.0 - self.offset.0;
            *pitch += to.1 - self.offset.1;
            self.offset = to;
            self.returning = (t < 1.0).then_some((from, t));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = 1.0 / 60.0;

    #[test]
    fn a_free_look_turns_the_view_and_not_the_way_the_keys_walk() {
        let mut look = FreeLook::default();
        let (mut yaw, mut pitch) = (0.3f32, 0.0f32);
        look.step(true, FRAME, &mut yaw, &mut pitch);
        yaw += 0.8;
        look.step(true, FRAME, &mut yaw, &mut pitch);
        assert!((yaw - 1.1).abs() < 1e-5, "the view did not turn: {yaw}");
        assert!((look.steering(yaw) - 0.3).abs() < 1e-5, "the walk turned with the head: {}", look.steering(yaw));
    }

    #[test]
    fn a_free_look_never_goes_past_a_hundred_degrees_from_the_body_however_far_the_mouse_goes() {
        let mut look = FreeLook::default();
        let (mut yaw, mut pitch) = (-2.0f32, 0.0f32);
        look.step(true, FRAME, &mut yaw, &mut pitch);
        for (turn, sign) in [(0.4f32, 1.0f32), (0.4, -1.0)] {
            for _ in 0..40 {
                yaw += turn * sign;
                look.step(true, FRAME, &mut yaw, &mut pitch);
                let off = shortest_turn(-2.0, yaw);
                assert!(off.abs() <= FREE_LOOK + 1e-4, "the head is {} degrees round", off.to_degrees());
            }
            let off = shortest_turn(-2.0, yaw);
            assert!((off.abs() - FREE_LOOK).abs() < 1e-4, "the look stopped short of the limit: {off}");
        }
        assert!((100.0 - FREE_LOOK.to_degrees()).abs() < 1.0, "the limit is {} degrees", FREE_LOOK.to_degrees());
    }

    #[test]
    fn letting_go_brings_the_view_back_to_the_body_in_a_fifth_of_a_second() {
        let mut look = FreeLook::default();
        let (mut yaw, mut pitch) = (0.0f32, 0.1f32);
        look.step(true, FRAME, &mut yaw, &mut pitch);
        yaw += 1.2;
        pitch -= 0.5;
        look.step(true, FRAME, &mut yaw, &mut pitch);
        look.step(false, FRAME, &mut yaw, &mut pitch);
        assert!(yaw > 1.0, "the view snapped back at once");
        for _ in 0..(RETURN_SECONDS / FRAME).ceil() as usize {
            look.step(false, FRAME, &mut yaw, &mut pitch);
        }
        assert!(yaw.abs() < 1e-4 && (pitch - 0.1).abs() < 1e-4, "the view came back to {yaw}, {pitch}");
        assert!(look.steering(yaw).abs() < 1e-4);
    }
}
