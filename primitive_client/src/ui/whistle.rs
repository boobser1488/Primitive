//! **A whistle heard**: the sound, placed where it came from, and a mark at
//! the edge of the screen that points the way for two seconds
//! (`primitive_shared::whistle` for the call itself).
//!
//! ## Why a mark at all, when the sound is placed
//!
//! **A phone has one speaker.** The pan that tells a pair of headphones "to
//! your left" is nothing on a phone held in two hands, and the game is
//! played on phones as much as anywhere. So the ear's answer is drawn too:
//! a chevron at the edge of the view, on the side the whistle came from,
//! pointing out past the edge -- ahead is the top edge, behind the bottom,
//! a whistle off the right shoulder the right edge. It fades in two
//! seconds, and it points at the *place* the whistle was heard from, not at
//! the whistler as they walk on: that is all an ear gets, and the friend
//! who wants to be followed whistles again.
//!
//! Rejected: **a pin on the map, or a marker over the friend's head.** Both
//! answer "where" exactly, for as long as anybody likes, and that is a
//! thing nothing in a stone-age world hands out -- the whistle was asked for
//! as a way to find a friend by ear, not as a waypoint. A direction that
//! fades is an ear's answer; a pin is a satellite's.
//!
//! **Drawn in layout space and never pressed**: the mark has no hit-test,
//! so there is no inverse to keep in step with it (the interface rule in
//! CLAUDE.md). It is placed on an ellipse inset from the edges, so on every
//! aspect it is at the edge the eye is already at.

use glam::DVec3;

use crate::engine::texture::FontAtlas;
use crate::ui::hotbar::HotbarVertex;
use crate::ui::widgets::{Painter, Rect};
use primitive_shared::protocol::PlayerId;

/// How long a whistle's mark stays on the screen, in seconds: in for a
/// fifth of a second, held, and out over the last half.
pub const MARK_SECONDS: f32 = 2.0;

/// How far in from the edges the mark's middle sits, in layout units (a
/// unit is half the window's height): clear of the edge, and clear of the
/// gauges and the belt along the bottom by being on an ellipse rather than
/// in the corners.
const INSET: f32 = 0.16;

/// Half the length of each arm of the chevron, and how thick its dots are.
const ARM: f32 = 0.055;
const DOT: f32 = 0.013;

/// One whistle heard, and how long ago.
#[derive(Debug, Clone, Copy)]
pub struct Heard {
    pub by: PlayerId,
    pub at: DVec3,
    pub age: f32,
}

/// One mark to draw: which way, as a bearing (0 ahead, positive to the
/// right, radians), and how strongly, 0..1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    pub bearing: f32,
    pub alpha: f32,
}

/// The whistles still on the screen, and this player's own clock for the
/// next one (`whistle::COOLDOWN_SECONDS`, which the server keeps too).
#[derive(Debug, Default)]
pub struct Whistles {
    heard: Vec<Heard>,
    /// Seconds until this player may whistle again.
    cooling: f32,
    /// Every whistle heard since the session began, for a scenario to
    /// count: who, from where.
    pub log: Vec<(PlayerId, DVec3)>,
}

impl Whistles {
    /// **A whistle arrived** (`ServerMessage::Whistled`): played where it
    /// came from at the whistler's own pitch, and -- if it is somebody
    /// else's -- marked at the edge of the screen. The whistler hears their
    /// own, the way a person does, and is shown no mark: they know where
    /// they are.
    pub fn hear(&mut self, audio: &crate::audio::Audio, by: PlayerId, at: DVec3, me: PlayerId) {
        audio.play_at_reach(
            crate::audio::Sfx::Whistle,
            at + DVec3::new(0.0, f64::from(primitive_shared::geometry::EYE_HEIGHT), 0.0),
            primitive_shared::whistle::REACH as f32,
            1.0,
            primitive_shared::whistle::pitch_of(by),
        );
        self.log.push((by, at));
        if by != me {
            self.heard.retain(|heard| heard.by != by);
            self.heard.push(Heard { by, at, age: 0.0 });
        }
    }

    /// The clocks, on by `dt`.
    pub fn tick(&mut self, dt: f32) {
        let dt = dt.max(0.0);
        self.cooling = (self.cooling - dt).max(0.0);
        for heard in &mut self.heard {
            heard.age += dt;
        }
        self.heard.retain(|heard| heard.age < MARK_SECONDS);
    }

    /// **The whistle key, pressed**: whether to send one. Kept to the
    /// server's own cooldown here so a held key is not a message a frame
    /// the server has to throw away -- the server's clock is the one that
    /// decides (`acts::calls::whistle`).
    pub fn try_whistle(&mut self) -> bool {
        if self.cooling > 0.0 {
            return false;
        }
        self.cooling = primitive_shared::whistle::COOLDOWN_SECONDS;
        true
    }

    /// What is on the screen, for an eye at `eye` facing `yaw`.
    pub fn marks(&self, eye: DVec3, yaw: f32) -> Vec<Mark> {
        self.heard
            .iter()
            .map(|heard| Mark { bearing: bearing(eye, yaw, heard.at), alpha: fade(heard.age) })
            .filter(|mark| mark.alpha > 0.0)
            .collect()
    }

    /// Whether anything is on the screen: the overlay is rebuilt every
    /// frame while it is, since the mark turns with the view and fades on
    /// the clock alone.
    pub fn is_showing(&self) -> bool {
        !self.heard.is_empty()
    }
}

/// How strongly a mark `age` seconds old is drawn.
fn fade(age: f32) -> f32 {
    let rise = (age / 0.2).clamp(0.0, 1.0);
    let fall = ((MARK_SECONDS - age) / (MARK_SECONDS * 0.5)).clamp(0.0, 1.0);
    rise.min(fall)
}

/// **Which way `at` is from an eye at `eye` facing `yaw`**, across the
/// ground: 0 straight ahead, a quarter turn positive off the right
/// shoulder, half a turn behind. Height is left out -- an ear does not
/// say "above", and the mark is round the edge, not up it.
pub fn bearing(eye: DVec3, yaw: f32, at: DVec3) -> f32 {
    let (dx, dz) = ((at.x - eye.x) as f32, (at.z - eye.z) as f32);
    let (sin, cos) = yaw.sin_cos();
    // `Camera::forward_horizontal` and `right_horizontal`.
    let ahead = dx * cos + dz * sin;
    let right = -dx * sin + dz * cos;
    right.atan2(ahead)
}

/// Where a mark for `bearing` stands, in layout space (y up, x across
/// `-aspect..aspect`): on an ellipse inset from the edges, ahead at the
/// top.
pub fn mark_centre(bearing: f32, aspect: f32) -> (f32, f32) {
    let (sin, cos) = bearing.sin_cos();
    (sin * (aspect - INSET), cos * (1.0 - INSET))
}

/// **The marks, drawn**: a chevron of dots at each, pointing out past the
/// edge the way the whistle came from, a dark one under a pale one so it
/// reads on snow and on night alike.
pub fn build_into(font: FontAtlas, marks: &[Mark], aspect: f32, out: &mut Vec<HotbarVertex>) {
    if marks.is_empty() {
        return;
    }
    let mut p = Painter::onto(font, std::mem::take(out));
    for mark in marks {
        let (cx, cy) = mark_centre(mark.bearing, aspect);
        // Outward, in layout space: the direction the chevron points.
        let (sin, cos) = mark.bearing.sin_cos();
        let out_dir = (sin, cos);
        let side = (cos, -sin);
        for (colour, grow) in [([0.05, 0.05, 0.04, 0.55], 1.6), ([0.96, 0.92, 0.78, 0.95], 1.0)] {
            let dot = DOT * grow;
            for arm in [-1.0f32, 1.0] {
                for step in 0..=4 {
                    let k = step as f32 / 4.0;
                    // From the tip back along each arm.
                    let x = cx + out_dir.0 * ARM * 0.5 - (out_dir.0 * k + side.0 * arm * k) * ARM;
                    let y = cy + out_dir.1 * ARM * 0.5 - (out_dir.1 * k + side.1 * arm * k) * ARM;
                    p.quad(Rect::new(x - dot, y - dot, x + dot, y + dot), [colour[0], colour[1], colour[2], colour[3] * mark.alpha]);
                }
            }
        }
    }
    *out = p.into_vertices();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whistle_ahead_is_marked_at_the_top_and_one_on_the_right_at_the_right_edge() {
        let eye = DVec3::new(10.0, 70.0, 10.0);
        // Facing +x (yaw 0): +x is ahead, +z is to the right.
        let ahead = bearing(eye, 0.0, eye + DVec3::new(40.0, 0.0, 0.0));
        let right = bearing(eye, 0.0, eye + DVec3::new(0.0, 0.0, 40.0));
        let behind = bearing(eye, 0.0, eye + DVec3::new(-40.0, 3.0, 0.0));
        assert!(ahead.abs() < 1e-4, "ahead is a bearing of {ahead}");
        assert!((right - std::f32::consts::FRAC_PI_2).abs() < 1e-4, "right is a bearing of {right}");
        let aspect = 16.0 / 9.0;
        let (x, y) = mark_centre(ahead, aspect);
        assert!(x.abs() < 1e-4 && y > 0.7, "a whistle ahead is marked at ({x}, {y}), not at the top");
        let (x, y) = mark_centre(right, aspect);
        assert!(x > aspect - 0.3 && y.abs() < 1e-4, "a whistle on the right is marked at ({x}, {y})");
        let (_, y) = mark_centre(behind, aspect);
        assert!(y < -0.7, "a whistle behind is marked at height {y}, not at the bottom");
    }

    #[test]
    fn the_mark_turns_with_the_view_and_points_where_the_sound_stays() {
        let eye = DVec3::ZERO;
        let at = DVec3::new(0.0, 0.0, 50.0);
        // Turned a quarter to the right (yaw +pi/2 faces +z), the same
        // whistle is now straight ahead.
        let turned = bearing(eye, std::f32::consts::FRAC_PI_2, at);
        assert!(turned.abs() < 1e-4, "after turning to face it the whistle is at {turned}");
    }

    #[test]
    fn a_mark_fades_in_two_seconds_and_a_second_whistle_is_refused_inside_the_cooldown() {
        let mut whistles = Whistles::default();
        whistles.heard.push(Heard { by: 2, at: DVec3::ZERO, age: 0.0 });
        whistles.tick(0.5);
        assert!(whistles.is_showing());
        whistles.tick(1.6);
        assert!(!whistles.is_showing(), "the mark is still up after two seconds");
        assert!(whistles.try_whistle());
        assert!(!whistles.try_whistle(), "a second whistle went straight after the first");
        whistles.tick(primitive_shared::whistle::COOLDOWN_SECONDS);
        assert!(whistles.try_whistle(), "the cooldown never ran out");
    }
}
