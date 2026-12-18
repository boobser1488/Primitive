//! **The smooth globe**: the overview sampled between its cells and laid on
//! a mesh the card blends across, under a sun.
//!
//! What made the pixel globe read as "strange" was not the palette but the
//! squares: a planet is the one thing nobody has seen with a staircase for
//! a coast. Here every corner of a grid on the glass (`draw::mesh`) asks
//! the overview for the colour *between* its four nearest cells
//! (`Orbit::sample`), and the triangles between corners are blended by the
//! card, so a coast is a gradient a few pixels wide at any zoom.
//!
//! The light is a sun, not the lamp over the shoulder the pixel globe picks
//! by: the day side lit by how squarely it faces it, the night side kept
//! dim rather than black (a player picking at dusk still has to see the
//! coast), a warm band where one turns to the other, a sky thickening
//! toward the rim and a glint where the sun is mirrored in open water. The
//! glint is computed at the corners and blended like everything else, so it
//! is a soft patch rather than a point -- what a sea looks like from that
//! far up.

use super::draw::{self, dot, mix, normalise, smoothstep};
use super::{cloud_cover, from_eye, style, to_eye, Disc, Light, Orbit, Painter, Rect, View};

/// How far off the eye the picking sun stands, in degrees, when nobody has
/// said (`Orbit::sun`): enough that the far limb opposite it falls into a
/// thin night, which is what makes the disc read as a ball, and little
/// enough that every place the player can pick is in daylight.
pub(super) const DAY_SUN: f32 = 32.0;

/// How fine the mesh is: corners down the screen. Ninety-six is a corner
/// every seven or eight pixels on a 720-line window, which carries every
/// change of colour but a coast; a coast is cut finer where it runs
/// (`draw::mesh`). A hundred and twenty-eight everywhere cost twice the
/// triangles and still drew the coasts as a saw.
const MESH_DOWN: usize = 96;

/// The night side's own faint light, added to the dimmed ground.
const NIGHT: [f32; 3] = [0.004, 0.007, 0.020];

/// The sun in the eye's frame (`z` toward the eye).
///
/// While the planet forms it goes round it once in forty seconds, as the
/// pixel globe's does; while picking it stands still `Orbit::sun` degrees
/// off the eye, toward the upper left -- the light every map is drawn in.
pub(super) fn sun(orbit: &Orbit, view: View, light: Light, clock: f32) -> [f32; 3] {
    if light.night {
        let turn = clock * std::f32::consts::TAU / 40.0;
        to_eye(view, normalise([turn.sin() * 0.9, 0.35, turn.cos() * 0.9]))
    } else {
        let a = orbit.sun.unwrap_or(DAY_SUN).to_radians();
        normalise([-a.sin() * 0.94, a.sin() * 0.34, a.cos()])
    }
}

/// A colour of the ground lit: `e` the point of the sphere in the eye's
/// frame, `s` the sun, `water` how much of it is open sea, `gloss` how much
/// of a glint the style wants, `air` how much sky at the rim.
pub(super) fn shade(base: [f32; 3], e: [f32; 3], s: [f32; 3], water: f32, gloss: f32, air: f32) -> [f32; 3] {
    let l = dot(e, s);
    // The terminator, a fifth of the way round the ball wide: soft, because
    // a sharp one reads as a shadow painted on, not as a sun going down.
    let day = smoothstep(-0.10, 0.20, l);
    let lit = base.map(|c| c * (0.22 + 0.88 * l.max(0.0).powf(0.85)));
    let night = [base[0] * 0.07 + NIGHT[0], base[1] * 0.07 + NIGHT[1], base[2] * 0.07 + NIGHT[2]];
    let mut c = mix(night, lit, day);
    // The warm band where the day goes.
    let dusk = (-(l / 0.14).powi(2)).exp() * 0.45;
    c = mix(c, [c[0] * 1.3 + 0.05, c[1] * 0.85 + 0.015, c[2] * 0.6], dusk);
    if water > 0.0 && gloss > 0.0 {
        let h = normalise([s[0], s[1], s[2] + 1.0]);
        // The sixty-fourth power, by squaring six times: `powf` at every
        // corner of the sea was a share of the frame worth having back.
        let mut glint = dot(e, h).max(0.0);
        for _ in 0..6 {
            glint *= glint;
        }
        let glint = glint * 0.7 * water * day * gloss;
        c = [c[0] + glint, c[1] + glint * 0.96, c[2] + glint * 0.88];
    }
    let rim = ((0.42 - e[2]) / 0.42).clamp(0.0, 1.0);
    let sky = style::AIR.map(|k| k * (0.10 + 0.90 * day));
    mix(c, sky, rim * rim * 0.6 * air)
}

/// **The air round the planet**: a band just past the rim, fading out,
/// bright on the day side and faint on the night. It starts a little inside
/// the rim, so the edge of the mesh -- a polygon as fine as its grid -- is
/// under a gradient rather than a line.
pub(super) fn halo(p: &mut Painter, disc: Disc, s: [f32; 3], clip: Rect) {
    let k = style::HALO;
    draw::ring(p, disc, (0.985, 1.07), 160, clip, |angle| {
        let toward = angle.cos() * s[0] + angle.sin() * s[1] + 0.35 * s[2];
        let lit = smoothstep(-0.45, 0.35, toward);
        let a = style::HALO_ALPHA * (0.04 + 0.96 * lit);
        ([k[0], k[1], k[2], a], [k[0], k[1], k[2], 0.0])
    });
}

pub(super) fn paint(p: &mut Painter, orbit: &Orbit, view: View, clock: f32, area: Rect, disc: Disc, light: Light) {
    let s = sun(orbit, view, light, clock);
    draw::mesh(p, area, disc, MESH_DOWN, |e| {
        let n = from_eye(view, e);
        let latitude = n[1].clamp(-1.0, 1.0).asin().to_degrees();
        let longitude = n[0].atan2(n[2]).to_degrees();
        let (mut c, sea) = orbit.sample(latitude, longitude);
        let mut water = sea;
        if light.clouds > 0.0 {
            let cover = cloud_cover(orbit, light, clock, n, latitude);
            c = mix(c, style::CLOUD, cover);
            water *= 1.0 - cover;
        }
        let k = shade(c, e, s, water, 1.0, 1.0);
        ([k[0], k[1], k[2], 1.0], sea)
    });
    halo(p, disc, s, area);
}
