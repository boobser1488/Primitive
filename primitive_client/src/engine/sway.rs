//! The wind in the grass: plants and leaves bend with the world's wind, in
//! the vertex shader.
//!
//! ## Where the bending is done
//!
//! Three places were weighed:
//!
//! * **Rebuilding the plants' vertices on the CPU each frame.** Exact and
//!   shader-free, and it is the one thing a chunk mesh is built never to
//!   do: the meshes are made once on a worker and live in one arena
//!   (`engine::arena`), and a meadow is the densest geometry in the world.
//!   A frame that rewrote it would be a frame spent uploading grass.
//! * **Moving the picture instead of the geometry** -- a scroll of the
//!   texture coordinate on a plant's upper texels. Free of any geometry at
//!   all, and wrong in the way that matters: the silhouette stays still, so
//!   a meadow in a gale is a meadow of motionless blades with something
//!   crawling inside each one.
//! * **An offset in the vertex shader (chosen).** The mesher writes, on
//!   every vertex of a plant, how far above its root that vertex stands
//!   (`Vertex::swaying`); the shader bends it by that much along the wind.
//!   A root has nought and stays exactly where the mesher put it -- which is
//!   the one property this whole module is built around, and the one the
//!   tests hold: **the base of a stem never moves**. The cost is a branch
//!   every vertex of the terrain takes and nearly every vertex fails, and a
//!   dozen multiplies on the few that pass. **Measured**: a GTX 1050 Ti at
//!   1920x1080 in a storm, the meadow at its thickest -- the cut-out pass
//!   1.968 ms still and 1.978 in the full wind, the solid pass 0.663 and
//!   0.665. A hundredth of a millisecond, inside the noise.
//!
//! ## Why the push is a function of the world position and nothing else
//!
//! A leaf block's faces are merged into rectangles and share corners with
//! their neighbours. If a vertex's bend depended on anything but where it
//! is -- which cell it came from, which face it is on -- two faces meeting
//! at one corner would bend it two ways and the canopy would open cracks
//! with the sky showing through. A bend that is a smooth function of the
//! world position gives every copy of a corner the same answer. What makes
//! two tufts a block apart *not* swing in step is that the function is not
//! slow: the flutter's two waves are a few blocks long, so a block's
//! difference in position is a large difference in phase.
//!
//! ## What the wind is made of
//!
//! * **A steady lean** in the direction the world's wind blows
//!   (`raft::wind`, the wind the rain slants in, the clouds run with and the
//!   sail fills with), as strong as it blows.
//! * **A gust**, a long wave running down-wind across the meadow at a walk:
//!   the lean deepens under it and eases behind it, so a squall is seen
//!   *coming* over the grass before it arrives. This is the picture the
//!   owner asked for ("порыв проходит по лугу волной").
//! * **A flutter**, two short waves at angles to each other, which is what
//!   keeps neighbouring tufts from moving as one sheet.
//!
//! All three are phases a frame hands the shader (`Breeze::uniform`), worked
//! out here in double precision from the render origin and the clock. The
//! shader only ever adds a small local position to them, so a meadow a
//! million blocks from spawn sways as smoothly as one at it, and no GPU is
//! asked for the sine of a six-digit number.
//!
//! ## Rejected
//!
//! * **A wind of the renderer's own**, a time-based wobble that ignores the
//!   weather. It would be a screensaver: grass thrashing on a still morning
//!   says nothing, and the owner's words were that the strength comes from
//!   the world's wind. Here a calm is a calm.
//! * **Leaves bent as hard as grass.** A leaf block is a branch's worth of
//!   leaves on a trunk that does not move; bent a quarter of a block the
//!   crowns wobbled like jelly and parted from their logs. They get a
//!   shiver (`LEAF_REACH`), which is what a canopy in wind looks like from
//!   the ground.

use primitive_shared::raft::Wind;

/// How much a player has asked the wind to move things.
///
/// **Three steps, and the top one is the world as it blows.** There is no
/// step past the world's wind: a setting that exaggerated it would be a
/// setting that lied about the weather, and the wind here is information
/// -- which way the fire will run, which way to sail. `Gentle` is for a
/// player who finds a moving meadow tiring to look at, and `Off` is the
/// picture the game had before and the frame it cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sway {
    Off,
    Gentle,
    #[default]
    Full,
}

impl Sway {
    /// What the world's wind is multiplied by.
    pub fn amplitude(self) -> f32 {
        match self {
            Sway::Off => 0.0,
            Sway::Gentle => 0.45,
            Sway::Full => 1.0,
        }
    }

    /// One step along, held at both ends, for the reason
    /// `Setting::Lighting` walks rather than wraps.
    pub fn step(self, delta: i32) -> Sway {
        const ALL: [Sway; 3] = [Sway::Off, Sway::Gentle, Sway::Full];
        let at = ALL.iter().position(|s| *s == self).unwrap_or(2) as i32;
        ALL[(at + delta).clamp(0, 2) as usize]
    }
}

/// Where a vertex's reach sits in `mesh::Vertex::uv`, and how many steps it
/// has. **Bits 15..18**: a plain cell coordinate leaves bits 15..28 spare, a
/// fine one uses them (so a model's box never sways), and water reads the
/// word its own way (so the shader asks about water first). Must match
/// `SWAY_SHIFT` and `SWAY_STEPS` in shader.wgsl.
pub const SWAY_SHIFT: u32 = 15;
pub const SWAY_STEPS: u32 = 15;
/// The bit that says a vertex belongs to the turf's low blades
/// (`engine::meadow`), which shrink into the ground toward the edge of the
/// ring they are drawn in rather than stopping at it. Must match
/// `COVER_BIT` in shader.wgsl.
pub const COVER_BIT: u32 = 1 << 19;

/// How far a vertex one whole block above its root is pushed at full
/// strength, in blocks, before the gust and the flutter. A tuft is a
/// quarter to a whole block tall, so a meadow's blades lean a few
/// hundredths to a quarter of a block: seen, and never lying flat.
#[cfg_attr(not(test), allow(dead_code))]
pub const REACH: f32 = 0.22;
/// ...and what a leaf block's corners are given in place of a height: a
/// shiver, not a bend. See the module note.
pub const LEAF_REACH: f32 = 2.0 / 15.0;

/// How much of the push is the steady lean and how much comes with a gust.
#[cfg_attr(not(test), allow(dead_code))]
const LEAN: f32 = 0.35;
#[cfg_attr(not(test), allow(dead_code))]
const GUST: f32 = 0.65;
/// How long a gust is from crest to crest, in blocks, and how fast it runs
/// down-wind, in blocks a second -- a walk, so a squall crossing a meadow
/// can be watched.
const GUST_LENGTH: f64 = 22.0;
const GUST_SPEED: f64 = 6.0;
/// The two flutter waves: which way each runs across the world, how long it
/// is, and how fast it turns over. Neither is along an axis, so rows of
/// tufts on the block grid do not flicker as rows.
const FLUTTER_A: (f64, f64, f64, f64) = (0.8, 0.6, 3.3, 4.1);
const FLUTTER_B: (f64, f64, f64, f64) = (-0.447, 0.894, 4.8, 2.9);
/// How much the flutter changes the push along the wind, and how far it
/// swings a tip across it.
#[cfg_attr(not(test), allow(dead_code))]
const FLUTTER_ALONG: f32 = 0.3;
#[cfg_attr(not(test), allow(dead_code))]
const FLUTTER_ACROSS: f32 = 0.12;
/// How far a bent tip sinks, as a share of the square of how far it leant:
/// a blade bends on an arc, not along a rail.
#[cfg_attr(not(test), allow(dead_code))]
const SINK: f32 = 0.35;

/// The reach a vertex this far above its root carries, in `SWAY_STEPS`.
///
/// Capped at a block: the upper half of a tall plant is one plant with its
/// lower half, and its top bends as far as a tuft's does -- the whole block
/// between them is stalk.
pub fn reach_bits(height_above_root: f32) -> u32 {
    let steps = (height_above_root.clamp(0.0, 1.0) * SWAY_STEPS as f32).round() as u32;
    steps << SWAY_SHIFT
}

/// Where in the `uv` word a plant's corner says **which cell its root is
/// in**, as two bits an axis from the corner's own cell: 1, 2, 3 for one
/// cell back, the same cell, one cell on, and 0 for "not said". Must match
/// `SWAY_ANCHOR_SHIFT` in shader.wgsl. Free on every corner that can sway:
/// bits 25..28 are spare on a coordinate that is not fine (`mesh::Vertex`).
///
/// **Why a plant needs it** ("папоротник и его головка двигаются немного
/// отдельно"). The gust and the two flutters are waves across the world,
/// and the shader read them where each *corner* stood. A tuft is a few
/// hundredths of a block across and never noticed; a fern is a block and a
/// half, so its fronds' tips and its head sat a third of a flutter apart and
/// each went its own way -- one plant swimming in three currents. Read at
/// the root's cell instead, every corner of one plant has one phase, and
/// the plant bends as one piece by its reach alone.
///
/// Rejected: **the phase at `floor(corner)`**, with no bits at all. A
/// fern's fronds cross into the cells round it and a cross's corners lie on
/// its cell's far edges, so one plant was cut into up to nine pieces at the
/// seams -- worse than the drift it replaced. **The turf's blades are left
/// unanchored**: a lawn moving in waves *is* the point of them, and a blade
/// is too small for its tip and root to part.
pub const ANCHOR_SHIFT: u32 = 25;

/// The bits that say where `root` (a cell's corner, local) is from the cell
/// `at` stands in, or 0 if it is further than one cell off.
pub fn anchor_bits(root: [f32; 2], at: [f32; 2]) -> u32 {
    let dx = root[0].floor() - at[0].floor();
    let dz = root[1].floor() - at[1].floor();
    if dx.abs() > 1.0 || dz.abs() > 1.0 || !dx.is_finite() || !dz.is_finite() {
        return 0;
    }
    let code = |d: f32| (d as i32 + 2) as u32;
    (code(dx) << ANCHOR_SHIFT) | (code(dz) << (ANCHOR_SHIFT + 2))
}

/// Where the shader reads the wind's waves for a corner at `local` carrying
/// `anchor` (the four bits at `ANCHOR_SHIFT`): its root cell's middle, or
/// the corner itself when it says nothing. The same sums as `swayed` in
/// shader.wgsl.
#[cfg_attr(not(test), allow(dead_code))]
pub fn held_at(local: [f32; 3], anchor: u32) -> [f32; 3] {
    let (ax, az) = (anchor & 3, (anchor >> 2) & 3);
    if ax == 0 || az == 0 {
        return local;
    }
    [local[0].floor() + ax as f32 - 1.5, local[1], local[2].floor() + az as f32 - 1.5]
}

/// What one frame hands the shader about the wind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Breeze {
    /// The direction the wind blows toward, flat and unit length (x, z).
    pub toward: [f32; 2],
    /// How hard, 0..1, with the player's step already applied.
    pub strength: f32,
    /// The gust's and the two flutters' phases at the render origin, in
    /// radians and wrapped.
    pub phases: [f32; 3],
}

impl Breeze {
    pub const CALM: Breeze = Breeze { toward: [1.0, 0.0], strength: 0.0, phases: [0.0; 3] };

    /// The wind as this frame bends the grass with it.
    ///
    /// `origin` is the render origin (whole blocks), `seconds` a clock that
    /// only counts up (`FrameParams::elapsed_seconds`).
    pub fn at(wind: Wind, sway: Sway, origin: [f64; 3], seconds: f64) -> Breeze {
        let (sin, cos) = wind.toward.sin_cos();
        let toward = [cos, sin];
        let strength = (wind.strength * sway.amplitude()).clamp(0.0, 1.0);
        let tau = std::f64::consts::TAU;
        let wave = |dir: (f64, f64), length: f64, turn: f64| -> f32 {
            let k = tau / length;
            (k * (origin[0] * dir.0 + origin[2] * dir.1) - turn * seconds).rem_euclid(tau) as f32
        };
        let gust_turn = tau / GUST_LENGTH * GUST_SPEED;
        Breeze {
            toward,
            strength,
            phases: [
                wave((f64::from(toward[0]), f64::from(toward[1])), GUST_LENGTH, gust_turn),
                wave((FLUTTER_A.0, FLUTTER_A.1), FLUTTER_A.2, FLUTTER_A.3),
                wave((FLUTTER_B.0, FLUTTER_B.1), FLUTTER_B.2, FLUTTER_B.3),
            ],
        }
    }

    /// The two rows of the globals block the shader reads this from.
    ///
    /// `cover_line` rides in the spare slot: how far out, in blocks, the
    /// turf's low blades are drawn (`meadow::Density::fade_line`).
    pub fn uniform(&self, cover_line: f32) -> [[f32; 4]; 2] {
        [
            [self.toward[0], self.toward[1], self.strength, cover_line],
            [self.phases[0], self.phases[1], self.phases[2], 0.0],
        ]
    }

    /// Where a vertex ends up, **the shader's arithmetic done here** so the
    /// tests can hold it to its promises without a GPU. `local` is the
    /// vertex relative to the render origin, `reach` its step count as the
    /// mesher wrote it. Must stay the same sums as `sway_offset` in
    /// shader.wgsl; `the_shader_bends_by_the_numbers_this_file_names` checks
    /// the constants.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn offset(&self, local: [f32; 3], reach: u32) -> [f32; 3] {
        self.offset_anchored(local, reach, 0)
    }

    /// [`Self::offset`] for a corner that names its root's cell
    /// (`ANCHOR_SHIFT`): the waves read there rather than at the corner.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn offset_anchored(&self, local: [f32; 3], reach: u32, anchor: u32) -> [f32; 3] {
        if reach == 0 || self.strength <= 0.0 {
            return [0.0; 3];
        }
        let held = held_at(local, anchor);
        let reach = reach as f32 / SWAY_STEPS as f32 * REACH;
        let d = self.toward;
        let gust = self.gust(held);
        let wave = |w: (f64, f64, f64, f64), phase: f32| {
            let k = std::f32::consts::TAU / w.2 as f32;
            ((held[0] * w.0 as f32 + held[2] * w.1 as f32) * k + phase).sin()
        };
        let flutter = 0.6 * wave(FLUTTER_A, self.phases[1]) + 0.4 * wave(FLUTTER_B, self.phases[2]);
        let push = self.strength * (LEAN + GUST * gust);
        let along = push * (1.0 + FLUTTER_ALONG * flutter);
        let across = self.strength * FLUTTER_ACROSS * flutter;
        [
            reach * (d[0] * along - d[1] * across),
            -reach * SINK * along * along,
            reach * (d[1] * along + d[0] * across),
        ]
    }

    /// How far into a gust a point is, 0 (between gusts) to 1 (under its
    /// crest): the long wave that runs down-wind across a meadow.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn gust(&self, local: [f32; 3]) -> f32 {
        let along = local[0] * self.toward[0] + local[2] * self.toward[1];
        let k = std::f32::consts::TAU / GUST_LENGTH as f32;
        let crest = 0.5 + 0.5 * (along * k + self.phases[0]).sin();
        crest * crest * (3.0 - 2.0 * crest)
    }

    /// The constants the shader has to agree with, by the names it gives
    /// them. See `the_shader_bends_by_the_numbers_this_file_names`.
    #[cfg(test)]
    fn named_constants() -> Vec<(&'static str, f64)> {
        vec![
            ("SWAY_SHIFT", f64::from(SWAY_SHIFT)),
            ("SWAY_ANCHOR_SHIFT", f64::from(ANCHOR_SHIFT)),
            ("SWAY_STEPS", f64::from(SWAY_STEPS)),
            ("COVER_BIT", f64::from(COVER_BIT)),
            ("SWAY_REACH", f64::from(REACH)),
            ("SWAY_LEAN", f64::from(LEAN)),
            ("SWAY_GUST", f64::from(GUST)),
            ("SWAY_GUST_LENGTH", GUST_LENGTH),
            ("SWAY_FLUTTER_ALONG", f64::from(FLUTTER_ALONG)),
            ("SWAY_FLUTTER_ACROSS", f64::from(FLUTTER_ACROSS)),
            ("SWAY_SINK", f64::from(SINK)),
            ("SWAY_A_X", FLUTTER_A.0),
            ("SWAY_A_Z", FLUTTER_A.1),
            ("SWAY_A_LENGTH", FLUTTER_A.2),
            ("SWAY_B_X", FLUTTER_B.0),
            ("SWAY_B_Z", FLUTTER_B.1),
            ("SWAY_B_LENGTH", FLUTTER_B.2),
        ]
    }
}

#[cfg(test)]
#[path = "sway_tests.rs"]
mod tests;
