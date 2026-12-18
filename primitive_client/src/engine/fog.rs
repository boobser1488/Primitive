//! The fog: what colour distance is, and where it starts.
//!
//! ## Why this is a module rather than four fields
//!
//! Fog is the one piece of this renderer that four other things all have
//! an opinion about, and until this file existed each of them held a
//! piece of it. The sky decided the colour, the settings decided the
//! range, `main` decided what happens under water, and the shaders
//! decided the curve -- and none of them could be read without the other
//! three, because the numbers only make sense together.
//!
//! They are together now. What a caller wants is one question -- *what
//! is the fog this frame* -- and it gets one answer.
//!
//! ## The invariant everything else leans on
//!
//! **The fog colour is what the world fades into, so it has to be what
//! is behind the world.** The frame is cleared to it, the sky's gradient
//! reaches it at the horizon, and the terrain shader mixes all the way
//! to it at `end`. Those three agreeing is the whole reason a limited
//! render distance does not read as a wall: terrain thins out into
//! exactly the colour that was already there.
//!
//! Break the agreement anywhere and the symptom is the same -- a visible
//! line drawn round the edge of the world -- which is why the colour has
//! one definition and three readers rather than three definitions.
//!
//! ## Under water it is not fog at all
//!
//! Air haze is a distance cue, and a player may switch it off. Water is
//! a *medium*: it absorbs red first and keeps absorbing with depth,
//! whether or not anybody wants a distance cue. So the two are separate
//! -- the shader applies absorption before the fog and independently of
//! the toggle -- and what this module supplies for the submerged case is
//! a much nearer range and the colour of the water.
//!
//! ## Under ground there was no distance at all
//!
//! The fade is built for the surface and it starts where the surface
//! needs it: at a render distance of ten, 88 blocks out. **No cave is
//! that big.** Measured on the generator, the longest straight line of
//! open air under ground in 140x140 blocks of seed 1337 is 23 blocks --
//! so the whole of a tunnel lies inside the near field, and the far end
//! of it was drawn at exactly the brightness of the wall two steps away.
//! A corridor with no depth in it, and where the fade *would* have
//! landed, had anything been far enough away, was the colour of the sky.
//!
//! So the colour is taken to black and the range is pulled in, by a
//! fraction that says how far under ground the eye is. Three things
//! about that fraction are deliberate:
//!
//! * **It is measured, not assumed from the height.** A depth threshold
//!   was the first idea and it is wrong in both directions: a ravine cut
//!   through a plain is thirty blocks down and open to the sky, and a
//!   cavern in a mountainside is a hundred blocks up and has never seen
//!   it. What is asked instead is whether anything opaque stands between
//!   the eye and the sky -- `types::blocks_the_sky`, the same rule the
//!   server's `climate::has_roof` shelters a player from rain with.
//! * **It is a share of nine columns, not one.** Asking only about the
//!   cell overhead makes the mouth of a cave a step function: one pace
//!   in and the world outside, which is right there in view through the
//!   opening, goes dark. Nine columns on a ring say *how enclosed* the
//!   place is, and the fade only starts once most of them are shut --
//!   so a cave mouth still looks out at daylight and it is the walk
//!   inward that closes the sky.
//! * **It settles over time.** Even nine columns flicker when a player
//!   walks under a ledge and out again, and a fog colour that flickers
//!   is far more noticeable than one that is slightly late.
//!
//! What this deliberately is *not*: any of volumetric fog, a visibility
//! set, or a light-aware haze that torches push back. All three want the
//! shader to know where a pixel is relative to the openings, which is a
//! per-pixel question needing per-pixel data. This is one colour and two
//! distances a frame, which the shader already takes.

use glam::Vec3;

use crate::engine::sky::Sky;
use crate::engine::water::WaterTint;
use crate::logic::chunk_manager::{ChunkManager, NEIGHBOUR_OFFSETS};
use crate::settings::ClientSettings;
use primitive_shared::types::{blocks_the_sky, CHUNK_SIZE_Y};

// **The colour deep water closes in to used to be a constant here**, one
// teal for every water in the world: `(0.055, 0.154, 0.209)`, and before
// that `(0.10, 0.28, 0.38)` while `fs_sky` painted 55% of it and the
// terrain's murk trended to 55% of it too -- so everything the fog had
// finished with, eighteen blocks out, landed on a colour brighter than what
// was behind it, and the far bed and the underside of the surface stood out
// of the water as flat bright bands with the darker sky between them. The
// 55% was the colour a swimmer had been looking at all along, so it became
// the colour, and both shaders read it unscaled.
//
// It is `water::WaterTint::murk` now -- the water's own colour, at the
// luminance that constant had, so every measurement taken of a temperate
// lake still holds and only the hue moved. What has *not* changed is the
// rule that put the number here in the first place: the fog, the sky pass
// under water and the terrain's murk are one colour or they are bands.

/// Where the underwater fog starts, as a fraction of where it ends.
///
/// Much nearer than the fifth or so air uses. Under water there is no
/// clear near field: the medium is between the eye and everything,
/// including what is an arm's length away.
const UNDERWATER_START: f32 = 0.15;

/// What distance is, under ground.
///
/// Black, and exactly black. The alternative considered was a very dark
/// stone grey, on the theory that a floor of 0.02 or so hides banding in
/// the fade; it does not, because the fade runs into rock that is itself
/// at the ambient floor and the two are within a value of each other.
/// What a non-zero floor does do is show up in the one place the fog
/// colour is not fog -- the frame is cleared to it and the sky's
/// gradient is built from it -- as a grey wash in the gap of a cave
/// mouth, which reads as fog on a clear day.
const UNDERGROUND: Vec3 = Vec3::ZERO;

/// Where the fade ends under ground, in blocks.
///
/// **Twenty-four, and it is short because caves are short.** The first
/// try was forty-eight, on the reasoning that a chamber should have a
/// far side; it does nothing at all. Measured on the generator itself,
/// over every standing spot with rock overhead in 140x140 blocks of
/// seed 1337, **the longest straight line of open air under ground is
/// 23 blocks**. A fade that finishes at 48 finishes past the far wall
/// of every cave in that world -- photographed from the chamber under
/// the mountain, the frame moved by at most 9 values out of 255, on
/// 0.15% of its samples. That is not a mechanic, it is a rounding
/// error.
///
/// At 24 the same corridor (`/tp 30 33 -26`, looking east down 21
/// blocks of tunnel) changes on 40% of its samples, and the far end
/// goes to black while the near floor keeps its texture -- which is the
/// thing that was asked for.
///
/// The floor under the number is the light the player carries. A torch
/// reaches 15 blocks (`MAX_LIGHT`), the fade begins at a third of the
/// range and is quadratic, so at the edge of torchlight it is 18% of
/// the way to black: **what you have lit, you can see.** At 16 -- also
/// photographed -- the tunnel is gone by 12 blocks, which is inside the
/// torchlight, and walking becomes guessing which of three black
/// openings has a floor.
const UNDERGROUND_END: f32 = 24.0;

/// Where it begins, as a fraction of where it ends.
///
/// Later than water's and much earlier than air's. Rock is not a medium
/// -- there is nothing between the eye and the wall two metres away, and
/// dimming it would look like grease on the lens -- but the black has to
/// arrive well before the end or the fade reads as a curtain hung at a
/// fixed distance. A third of 24 is eight blocks, which leaves sixteen
/// of ramp: the near half of a room keeps its texture and the far half
/// goes.
const UNDERGROUND_START: f32 = 0.34;

/// The colour of woodsmoke filling a room: a warm grey, the particles'
/// darkest puff (`particles::SMOKE_GREYS`) lifted to the brightness of a
/// room a fire is lighting. Not black: a smoky hut is a hut you can still
/// see the fire in, dimly.
const SMOKE: Vec3 = Vec3::new(0.30, 0.28, 0.26);

/// How far a player can see through the thickest smoke, in blocks. Four:
/// the other side of a small hut is a shape, and the door is a lighter
/// patch -- which is the thing to find.
const SMOKE_END: f32 = 4.0;

/// The colour of a mist over sodden ground at first light: nearly white
/// and a shade cold, because it is lit by a sun that is not up yet.
const MIST: Vec3 = Vec3::new(0.80, 0.83, 0.86);

/// How far a player can see through the thickest of it, in blocks.
///
/// **Thirty-two, which is a couple of chunks**: far enough to keep
/// walking and near enough that the wood on the other side of a bog is
/// gone. A mist that closed to the smoke's four blocks would be a room
/// out of doors, and a player would stop rather than go on -- and a
/// weather that makes the answer "wait an hour" is a chore rather than a
/// decision.
const MIST_END: f32 = 32.0;

pub(crate) fn storm_cover(sky: &Sky) -> f32 {
    crate::engine::sky::smoothstep(primitive_shared::weather::Weather::Rain.intensity(), 1.0, sky.overcast())
}

/// How far from the eye the ring of columns is asked about the sky, in
/// blocks.
///
/// Six. It has to clear the *width of a cave mouth* -- the whole point
/// of sampling more than one column -- and stop short of the width of a
/// building, because a player standing in their own house is under a
/// roof by every test in this file and would rather not be told the
/// world outside their window is a cave. Six puts the ring outside
/// anything up to about thirteen blocks across, which is a house; a hall
/// bigger than that reads as underground, and looks it.
const SAMPLE_RADIUS: i32 = 6;

/// How much of the ring has to be shut before the sky starts to go.
///
/// Five columns of the nine. Below that the place is a mouth, an
/// overhang or a ledge, all of which are outdoors with something over
/// them, and all of which have daylight in view -- darkening the fog
/// there would darken the daylight, because there is one fog colour per
/// frame and the sky is drawn from it.
const ENCLOSED_FROM: f32 = 0.55;

/// How long the change takes to arrive, as a time constant in seconds.
///
/// Sampled per frame, applied per second: the fraction moves a share of
/// the way each frame, `1 - exp(-dt/tau)`, so a machine at 30 fps and a
/// machine at 300 make the same journey in the same *time*. Doing this
/// per frame instead -- the obvious `f += (target - f) * 0.05` -- ties
/// how fast a cave gets dark to how fast the computer is.
///
/// Three quarters of a second: a walk into a cave darkens over about two
/// seconds, which is slow enough that stepping under a ledge and out
/// again produces nothing worth looking at, and quick enough that it
/// never feels like the game noticed late.
const SETTLE_SECONDS: f32 = 0.75;

/// How far under ground the eye is, between frames.
///
/// Kept by the caller across frames because it is the *only* part of the
/// fog with a memory -- see [`Underground::advance`] for why it has to
/// have one.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Underground {
    fraction: f32,
}

impl Underground {
    /// Looks around, and moves the fraction a frame's worth toward what
    /// it found.
    ///
    /// The sampling is nine columns of at most sixty-three cells, which
    /// is one chunk lookup per column and a walk through memory that is
    /// already hot -- the mesher read the same chunks this frame.
    ///
    /// **Measured rather than assumed: 1.4 us a call**, release build,
    /// standing on open ground so that every one of the nine columns
    /// runs to the top of the world -- the worst case there is, since a
    /// roof stops the walk at the first opaque cell. That is 0.008% of a
    /// frame at 60 fps, which is why this is not budgeted and not run on
    /// an interval. An interval would be a second time constant fighting
    /// the one below it, for a saving too small to find.
    pub fn advance(&mut self, chunks: &ChunkManager, eye: Vec3, dt: f32) -> f32 {
        self.approach(Self::enclosure(chunks, eye), dt)
    }

    /// The smoothing on its own, so a test can drive it without a world.
    fn approach(&mut self, target: f32, dt: f32) -> f32 {
        // Clamped because `dt` is wall time and a frame that waited on a
        // disk, a resume or a breakpoint would otherwise jump the fog
        // straight to its target -- which is the flicker this smoothing
        // exists to prevent, arriving by the back door.
        let dt = dt.clamp(0.0, 1.0);
        let step = 1.0 - (-dt / SETTLE_SECONDS).exp();
        self.fraction += (target.clamp(0.0, 1.0) - self.fraction) * step;
        self.fraction = self.fraction.clamp(0.0, 1.0);
        self.fraction
    }

    /// How shut in this spot is: the share of the ring with a roof over
    /// it, curved so that a mouth is outdoors and only a closed place is
    /// fully under ground.
    fn enclosure(chunks: &ChunkManager, eye: Vec3) -> f32 {
        let (gx, gy, gz) = (
            eye.x.floor() as i32,
            eye.y.floor() as i32,
            eye.z.floor() as i32,
        );
        let mut roofed = 0u32;
        for (dx, dz) in std::iter::once((0, 0)).chain(
            NEIGHBOUR_OFFSETS
                .iter()
                .map(|(dx, dz)| (dx * SAMPLE_RADIUS, dz * SAMPLE_RADIUS)),
        ) {
            if Self::roofed(chunks, gx + dx, gy, gz + dz) {
                roofed += 1;
            }
        }
        let share = roofed as f32 / (NEIGHBOUR_OFFSETS.len() + 1) as f32;
        // Smoothstep rather than a straight ramp so that the last column
        // to close does not land the fog on full black with one step of
        // a foot: the curve is flat at both ends, which is where the
        // player is standing still and looking.
        let t = ((share - ENCLOSED_FROM) / (1.0 - ENCLOSED_FROM)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Is anything opaque between this cell and the sky?
    ///
    /// The walk goes to the top of the world rather than stopping a
    /// fixed distance up, which is where it differs from
    /// `climate::has_roof` -- and the difference is cost, not meaning.
    /// The server pays for that walk per player per sample and cuts it
    /// off at sixteen; this is one eye once a frame, over a world only
    /// sixty-four cells tall. Cutting it off would say "outdoors" about
    /// the middle of a cavern whose ceiling happens to be high, which is
    /// the one place a player is most sure they are not.
    ///
    /// An unloaded column counts as open sky, the same answer climate
    /// gives and for a stricter reason: the alternative is that terrain
    /// arriving late paints the world black for as long as it takes.
    fn roofed(chunks: &ChunkManager, gx: i32, gy: i32, gz: i32) -> bool {
        let Some(column) = chunks.column(gx, gz) else {
            return false;
        };
        ((gy + 1)..CHUNK_SIZE_Y as i32).any(|y| blocks_the_sky(column.block(y)))
    }
}

/// The fog for one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fog {
    /// What distance is the colour of, and what the frame is cleared to.
    pub color: Vec3,
    /// Where it begins, in blocks.
    pub start: f32,
    /// Where it is complete, in blocks. Terrain past this is exactly
    /// `color`, which is why it can be culled -- see the renderer.
    pub end: f32,
    /// Whether the player has it switched on at all.
    ///
    /// Off means the *air* haze is off. It does not turn off the water,
    /// which is not a preference.
    pub enabled: bool,
    /// Whether the eye is under water.
    pub underwater: bool,
    /// How much of the sky is shut out where the eye is, 0..1.
    ///
    /// Carried on the frame's fog rather than left behind in
    /// `go_underground` because one other answer depends on it: see
    /// `cull_distance`, where the short range a cave gets is exactly
    /// what makes throwing chunks away unsafe.
    underground: f32,
    /// The sunset toward the sun: `Sky::horizon_glow` for the player's
    /// lighting step, or zero where there is no sky to glow.
    ///
    /// **Part of the fog, not only of the sky**, because the fog is what
    /// the world fades into and the sky's horizon has to be the same
    /// colour as the fade in every direction. A glow drawn in the sky and
    /// not in the fog puts a bright band exactly where the terrain ends;
    /// so both shaders take the fog colour and mix this into it by the
    /// same function of direction, and the edge of the world stays
    /// invisible toward the sun as well as away from it.
    pub glow: glam::Vec4,
    /// Light scattered around the sun (`Sky::sun_haze`), added to the fog
    /// colour in the sun's direction for the same reason as `glow`.
    pub haze: glam::Vec4,
}

impl Fog {
    /// The fog for this frame, from the sky, the settings and where the
    /// player's head is.
    /// `underwater` is `None` in the air and `Some(water)` when the head
    /// is in one -- **and which water it is matters**, because the murk is
    /// that water's own colour now and not one teal for the whole world.
    /// See `water::WaterTint::murk`.
    pub fn for_frame(
        settings: &ClientSettings,
        sky: &Sky,
        render_distance_chunks: i32,
        enabled: bool,
        underwater: Option<WaterTint>,
    ) -> Self {
        let submerged = underwater.is_some();
        // Follow the arriving deck rather than snapping the horizon on a
        // weather packet. An ordinary shower still sees the normal skyline.
        let storm = if submerged { 0.0 } else { storm_cover(sky) };
        let (start, end) = if submerged {
            // ...as far as *this* water lets a swimmer see: a reef is
            // clearer than a bog (`WaterTint::clarity`).
            let end = settings.underwater_fog_distance * underwater.map_or(1.0, |water| water.clarity());
            (end * UNDERWATER_START, end)
        } else {
            let (start, end) = settings.fog_range(render_distance_chunks);
            // Let distant chunks arrive behind the rain curtain. Merely
            // moving the end would squeeze the fade into a visible wall.
            (start * Self::low_sun_start(sky, settings.lighting) * (1.0 - 0.55 * storm), end * (1.0 - 0.30 * storm))
        };

        // Under water there is no horizon to glow: the colour is the
        // water's, and a sunset mixed into it would put orange in a lake.
        let (glow, haze) = if submerged {
            (glam::Vec4::ZERO, glam::Vec4::ZERO)
        } else {
            (sky.horizon_glow(settings.lighting), sky.sun_haze(settings.lighting))
        };
        Self {
            // The fair-weather haze is deliberately pale. Under dark
            // clouds that same lift outlined each new ridge in silver.
            color: Self::color(sky, underwater, settings.lighting) * (1.0 - 0.55 * storm),
            start,
            end,
            enabled,
            underwater: submerged,
            underground: 0.0,
            glow,
            haze,
        }
    }

    /// **Vivid draws the fog closer at dawn and dusk** (HIGH's step,
    /// `lighting::Quality::Vivid`): what the start of the fade is scaled
    /// by, one at every other step and at every other hour. A low sun
    /// looks through the most air and lights it, so the haze of a morning
    /// stands nearer than the haze of noon; brought in to three fifths of
    /// where it starts at noon at the horizon, and back out by the time the
    /// sun is a fifth of the way up or as far under. **The start only, never
    /// the end**: the end is where the terrain meets the sky the sky shader
    /// draws, and moving it would draw that meeting as a line.
    ///
    /// **Three fifths, not two.** At two fifths the forest's middle
    /// distance went milky at sunset -- the crowns a field away stood in a
    /// pale wash with no shape left in them -- and the owner asked for it a
    /// little weaker: the haze is still there, the crowns are read through it.
    ///
    /// Rejected: doing it in the shader by the sun's height in the globals.
    /// It is one number a frame, and the shader would work it out again on
    /// every fragment; and the sky shader would have to agree, which it
    /// does for free when the CPU hands both the same fog.
    fn low_sun_start(sky: &Sky, lighting: crate::engine::lighting::Quality) -> f32 {
        const NEAREST: f32 = 0.6;
        if !lighting.is_vivid() {
            return 1.0;
        }
        use crate::engine::sky::smoothstep;
        let e = sky.sun_elevation();
        let low = smoothstep(-0.20, -0.02, e) * (1.0 - smoothstep(0.04, 0.20, e));
        1.0 - (1.0 - NEAREST) * low
    }

    /// **Darker the deeper the eye is**, `overhead` cells of water over it
    /// (`WaterTint::light_at_depth`). Only the colour: everything the murk
    /// is mixed with is lit by the same sky through the same water, and the
    /// far bed fades into a darker murk rather than a nearer one. Nothing
    /// in the air.
    pub fn go_deeper(&mut self, overhead: f32) {
        if self.underwater {
            self.color *= WaterTint::light_at_depth(overhead);
        }
    }

    /// Pulls the fade in to where the world actually stops.
    ///
    /// **The fog's job is to be finished before the terrain is.** The
    /// range comes from the render distance the player chose, and that
    /// figure is the radius along the axes; the streamer keeps a *disc*
    /// of that radius measured in whole chunks (see
    /// `ChunkManager::inside`), which reaches a little less far into the
    /// diagonals. Left alone, the fade would still be a tenth from done
    /// where the last chunk ends, and the gap under it is open sky --
    /// the exact line round the edge of the world that the whole module
    /// note is about.
    ///
    /// So the reach is handed in and the fade is clamped to it. It costs
    /// the diagonal corner of the view, which is terrain the player
    /// never had: what was there before this was drawn *past* the fog.
    ///
    /// Under water this does nothing, and should not: that range is
    /// metres of murk rather than a horizon, and it is nearer than any
    /// disc.
    pub fn clamp_to(&mut self, reach_blocks: f32) {
        if !reach_blocks.is_finite() || reach_blocks <= 0.0 || reach_blocks >= self.end {
            return;
        }
        self.end = reach_blocks;
        // The near edge follows, keeping the same shape of fade rather
        // than a fog that starts after it has finished. A band of at
        // least a few blocks, or a step reads as a wall.
        self.start = self.start.min(self.end - 8.0).max(0.0);
    }

    /// Takes the fog under ground by `fraction` (see [`Underground`]).
    ///
    /// A second pass over an already-built fog rather than an argument
    /// to [`for_frame`](Self::for_frame), which is how `clamp_to` works
    /// and for the same reason: what is under ground is a fact about the
    /// *world around the eye*, and `for_frame` is given the sky and the
    /// settings and nothing that could answer it. The offscreen tools in
    /// the renderer build a fog with no world at all, and this way they
    /// do not have to pass a zero they have no opinion about.
    ///
    /// Three things it refuses to do:
    ///
    /// * **Nothing at all with the fog switched off.** The colour is not
    ///   only the fog's: the frame is cleared to it and the sky's whole
    ///   gradient is built from it, so blackening it with the haze
    ///   turned off would black out a clear sky -- and F would have
    ///   stopped being a switch.
    /// * **It never pushes the fade further out.** A player at a render
    ///   distance of two already has fog nearer than this; walking into
    ///   a cave must not hand them extra view.
    /// * **Under water it takes the colour and leaves the range.** The
    ///   water is the medium and it decides how far anything can be
    ///   seen; what the rock decides is that there is no daylight coming
    ///   through the water to be green, which is the difference between
    ///   a flooded cave and a lake at noon.
    pub fn go_underground(&mut self, fraction: f32) {
        if !self.enabled {
            return;
        }
        let fraction = if fraction.is_finite() {
            fraction.clamp(0.0, 1.0)
        } else {
            return;
        };
        self.color = self.color.lerp(UNDERGROUND, fraction);
        // The sunset goes with the daylight it belongs to. Left alone it
        // would be the one colour that survives into a cave, and the far
        // end of a tunnel facing west would glow orange out of the black.
        self.glow.w *= 1.0 - fraction;
        self.haze *= 1.0 - fraction;
        self.underground = fraction;
        if self.underwater {
            return;
        }
        let end = self.end + (self.end.min(UNDERGROUND_END) - self.end) * fraction;
        let start = self.start + (end * UNDERGROUND_START - self.start) * fraction;
        self.end = end;
        self.start = start.min(end - 1.0).max(0.0);
    }

    /// Fills the air with the smoke of a fire in a closed room, by
    /// `thickness` 0..1 (`ServerMessage::Smoke`).
    ///
    /// **Whether or not the haze is switched on**, which is the one way this
    /// is not `go_underground`: smoke is a medium, like water, and a player
    /// who turned distance haze off did not turn off the air they are
    /// choking on -- it is the only warning the room gives before the breath
    /// meter does. It pulls the fade in and never pushes it out, and it
    /// leaves the water alone: a head under water is not in the smoke.
    pub fn fill_with_smoke(&mut self, thickness: f32) {
        if self.underwater || !thickness.is_finite() || thickness <= 0.0 {
            return;
        }
        let thickness = thickness.clamp(0.0, 1.0);
        self.color = self.color.lerp(SMOKE, thickness);
        self.glow.w *= 1.0 - thickness;
        self.haze *= 1.0 - thickness;
        let end = if self.enabled { self.end } else { self.end.max(SMOKE_END * 16.0) };
        let end = end + (end.min(SMOKE_END) - end) * thickness;
        self.end = end;
        self.start = (self.start * (1.0 - thickness)).min(end - 1.0).max(0.0);
        // Off, the shader would not fade at all: smoke turns it on.
        self.enabled = true;
    }

    /// Lays the dawn mist of a bog over the view, 0..1
    /// (`weather::dawn_mist`).
    ///
    /// **Smoke's machinery, at a tenth of its strength and in another
    /// colour.** A room full of smoke takes the view to four blocks and
    /// is a warning; a mist takes it to [`MIST_END`], which is far
    /// enough to walk in and near enough that a bog at first light is a
    /// place you can get lost in. Pale and slightly cold rather than
    /// sooty, because what a mist is made of is the air itself.
    ///
    /// Like the smoke it only ever pulls the fade in, and it leaves the
    /// water alone: a head under water is not in the mist either. Unlike
    /// the smoke it does **not** force the fade on for a player who
    /// turned distance haze off -- nothing hangs on a mist (see
    /// `weather::dawn_mist` on why it draws and does not decide), so a
    /// setting somebody chose is left alone.
    pub fn lie_as_mist(&mut self, thickness: f32) {
        if self.underwater || !self.enabled || !thickness.is_finite() || thickness <= 0.0 {
            return;
        }
        let thickness = thickness.clamp(0.0, 1.0);
        self.color = self.color.lerp(MIST, thickness);
        self.glow.w *= 1.0 - 0.5 * thickness;
        let end = self.end + (self.end.min(MIST_END) - self.end) * thickness;
        self.end = end;
        self.start = (self.start * (1.0 - thickness)).min(end - 1.0).max(0.0);
    }

    /// What distance is the colour of.
    ///
    /// Tinted toward the sky rather than being a grey, so distant
    /// terrain dissolves into the horizon instead of into a band. That
    /// is the whole trick to making a limited render distance not look
    /// like one.
    ///
    /// Desaturated a little on the way, because fog is not sky: air
    /// scatters everything, so a long look through it trends toward its
    /// own brightness rather than keeping the sky's colour at full
    /// strength.
    fn color(
        sky: &Sky,
        underwater: Option<WaterTint>,
        lighting: crate::engine::lighting::Quality,
    ) -> Vec3 {
        if let Some(water) = underwater {
            // **As dark as the hour.** This was `UNDERWATER` and nothing
            // else, and everything it is mixed with is not a constant: the
            // bed, the lid and the terrain are lit by the sky, and at
            // midnight they are black. So the murk -- up to 85% of the
            // colour a swimmer sees, and all of the sky pass under water --
            // stayed the teal of noon while the world above went dark, and a
            // lake at night was the brightest thing in it: a glowing cyan
            // box under a black surface. Scaled by how bright the sky is
            // now against a clear day, which is what the fog in the air
            // already follows, and by the same number the weather and the
            // moon move. Noon in plain water is `UNDERWATER`'s luminance
            // exactly, so the day, and every measurement taken of it, is as
            // bright as it was.
            //
            // **And it is this water's colour and not one teal for the
            // world.** `UNDERWATER` was a constant, which meant a swimmer
            // in a peat bog and a swimmer in a glacier lake were in the
            // same water -- the one place a colour by biome shows most,
            // because under water the murk is most of the frame. The hue
            // comes off the same palette the surface is painted from
            // (`water::WaterTint::murk`), which is what stops the lid a
            // swimmer is looking up at being one water and the haze under
            // it another.
            let luma = |c: Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
            let now = luma(sky.sky_color_for(lighting)) / luma(crate::engine::sky::DAY_SKY);
            return water.murk() * now.clamp(0.0, 1.0);
        }

        let sky = sky.sky_color_for(lighting);
        if !crate::engine::opt::grade() {
            // The fog as it was before the grade, for `PRIMITIVE_OPT_GRADE=0`.
            let grey = Vec3::splat(sky.length() / 3f32.sqrt());
            return sky.lerp(grey, 0.15);
        }
        Self::horizon_haze(sky)
    }

    /// **The colour of the horizon at this hour**: the sky's own colour,
    /// paler and greyer, with a touch of the ground's under it.
    ///
    /// It was the sky's colour with fifteen per cent of its saturation taken
    /// out -- a flat grey-blue, nearly the blue of the sky overhead -- and
    /// every distant hill finished on it. That is the one thing the
    /// references do not do. In a Vintage Story landscape the far ridges go
    /// to a pale, milky haze several shades lighter and greyer than the sky
    /// above them, and the haze has a little of the land's colour in it:
    /// warm over a steppe, sage over a forest. A real horizon is that,
    /// because the air at the horizon is a long path lit by the ground as
    /// well as by the sky. Three numbers, each with its reason:
    ///
    /// * `HORIZON_GREY`, how much of the saturation goes -- half, against a
    ///   quarter before it and the fifteenth part before that: the long
    ///   path scatters every colour alike;
    /// * `HORIZON_LIFT`, how much paler -- the same path adds light;
    ///   clamped under one so a noon haze is not white;
    /// * `GROUND_SHARE`, how far the hue leans toward the land's -- at the
    ///   haze's own brightness, so it moves no exposure and a night is no
    ///   lighter for it.
    ///
    /// **The sky follows it.** `fs_sky` paints the sky as this colour times
    /// a fixed blue, so the sky overhead goes a shade paler with it. That is
    /// wanted -- the references' noon skies are a soft blue, not a saturated
    /// one -- and the horizon still meets the terrain exactly, because both
    /// are this colour there.
    ///
    /// Rejected: the biome's own ground colour under the player rather than
    /// one constant. The fog is the horizon's colour, and the horizon is
    /// the average of a hundred biomes' worth of distance, not the one under
    /// the player's feet; and a fog that changed hue at a biome's edge would
    /// drag the whole sky with it as the player crossed a line nobody can
    /// see.
    pub(crate) fn horizon_haze(sky: Vec3) -> Vec3 {
        // Half of the sky's saturation gone. A quarter, as it was, kept the
        // far hills and everything the fog took a clear blue -- the owner:
        // "то что в тумане выглядит часто голубым". Half is still blue first
        // (the test below the grade says so) and reads as haze, not as sky.
        const HORIZON_GREY: f32 = 0.5;
        // Four per cent paler: enough to read as haze against the sky over
        // it, little enough that the distance does not glow.
        const HORIZON_LIFT: f32 = 1.04;
        // The land, as the meadows and forests near spawn average out at
        // noon in linear light (`grade_repro`, the meadow before the grade):
        // an olive a little to the warm side. Only its hue is used.
        const GROUND_AVERAGE: Vec3 = Vec3::new(0.20, 0.24, 0.12);
        // How far toward that hue: a touch, as asked -- a tenth.
        const GROUND_SHARE: f32 = 0.10;
        let luma = |c: Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
        let own = luma(sky);
        let haze = sky.lerp(Vec3::splat(own), HORIZON_GREY);
        let ground = GROUND_AVERAGE * (own / luma(GROUND_AVERAGE));
        (haze.lerp(ground, GROUND_SHARE) * HORIZON_LIFT).min(Vec3::ONE)
    }

    /// How far a chunk may be before none of it can change a pixel.
    ///
    /// Past `end` the fog is complete, and the frame was *cleared* to
    /// the same colour -- so a chunk out there produces exactly what is
    /// already in the buffer. The renderer culls against this, and it is
    /// not a trade: the picture is identical.
    ///
    /// `None` where nothing is invisible at distance. With the fog off
    /// there is no such distance -- under water included, where the murk
    /// still dims the far terrain but no longer lands it on the sky.
    ///
    /// **Under water, with the fog on, there is one now.** It used to be
    /// `None` there as well, because a submerged chunk finished on the fog
    /// colour while the sky behind it was painted at 55% of it, so a culled
    /// chunk would have left a dark hole. The note that said so also said
    /// nothing was lost because the frustum threw almost everything away,
    /// and that part was never true: the frustum reaches the whole streamed
    /// disc, and every chunk in front of a swimmer was drawn to land on one
    /// flat colour eighteen blocks out. With the colours made one
    /// (`UNDERWATER`), what lies past `end` is exactly the sky behind it.
    ///
    /// **And `None` under ground, which is the one that took working
    /// out.** The claim above -- that a chunk past `end` produces what
    /// is already in the buffer -- holds because `end` has always been
    /// at or beyond where the streamed world stops (`clamp_to`), so the
    /// cull threw away nothing that was ever drawn. A cave's range is
    /// twenty-four blocks inside a world loaded to a hundred and sixty,
    /// and there the cull would remove real walls -- and what is behind
    /// a removed wall is not the fog colour. It is the sky pass, which
    /// carries the sun, the moon, the clouds and the stars, and the fog
    /// colour multiplies none of them. The symptom would be a sun-shaped
    /// hole in a rock face, sixty blocks down.
    pub fn cull_distance(&self) -> Option<f32> {
        (self.enabled && self.underground <= 0.0).then_some(self.end)
    }
}

#[cfg(test)]
#[path = "fog_tests.rs"]
mod tests;
