//! A meadow drawn as a meadow: the low blades that cover open turf between
//! the tufts, as thick as the world grows them (`Density`) and as far out as
//! the player's graphics step draws them (`Reach`).
//!
//! ## What was wrong
//!
//! A tuft of grass is a block (`types::BLOCK_TALL_GRASS`): the server
//! generates it, a player pulls it up for fibre, and a plain holds one every
//! few columns because that is how many a meadow's worth of fibre should
//! be. Drawn alone, that is what the owner saw -- "трава стоит отдельными
//! пучками": a green floor with clumps standing on it, where a real meadow
//! is a pile of blades you cannot see the ground through.
//!
//! ## Three ways to thicken it
//!
//! * **More tufts in the world.** The generator could lay a tuft on every
//!   turf. It would also make every meadow ten times the fibre, every
//!   pasture a solid wall of blocks for the animals' paths and the mining
//!   ray to thread, and a server stream and save that much fatter -- for a
//!   picture. A picture is the client's business.
//! * **A texture on the turf's top.** Free, and flat: from standing height a
//!   painted blade is a stripe on the floor, and it does not stand up
//!   against the sky at the brow of a hill, which is most of what makes grass
//!   read as grass.
//! * **Blades the mesher adds and nobody else knows about (chosen).** Short
//!   crossed quads on open turf, a few to a cell at a jittered spot and a
//!   random turn, drawn with the tufts in the cut-out pass. The world is
//!   unchanged: nothing here can be mined, collided with, aimed at or sent.
//!   What it costs is triangles and fill, so it is a graphics step
//!   (`Reach`) with a ring round the player it is drawn in.
//!
//! ## Where it grows thick
//!
//! Turf only, and **thick where the sky reaches it**. The share of a cell's
//! blades is read off the sky light in the cell above the turf: a meadow
//! under open sky is fifteen and gets the whole share, the eaves of a wood a
//! little less, and the floor under a closed canopy -- eleven or less --
//! a sprinkling, which is the "реже в лесу под пологом" the owner asked for
//! and needs no knowledge of woods at all. The savanna's dry turf grows
//! straw-coloured blades; bare sand, gravel and stone grow none, and the dry
//! country's sandy soil a few dry ones.
//!
//! ## Where it does not grow at all
//!
//! **In a cell something else stands in**, and **on mown turf**. The mesher
//! used to lay blades over turf with "air or a plant" over it, so every
//! flower, bush and tuft had a lawn growing through its stems -- "трава
//! растёт внутри других растений". Only air now; and a cell beside a tall
//! plant or a bush grows two fifths of its share ([`SHADED_SHARE`]). Mown
//! turf (`garden::MOWN`) is the server's: a player's mow, or the root ball
//! of a tuft pulled out of it, and it grows none until the turf grows back.
//!
//! ## Where it stops
//!
//! The mesher lays blades in chunks within `Reach::mesh_line`; **the
//! vertex shader sinks them into the ground** toward `Reach::fade_line`,
//! measured from the eye, so the edge of the lawn is grass getting shorter
//! rather than a ring where it ends. Every chunk the fade can reach is
//! inside the mesh line whichever corner of its chunk the player stands in
//! (`the_blades_are_meshed_everywhere_they_can_still_be_seen`).

use primitive_shared::types::{self, BlockId};

use crate::engine::mesh::{cell_hash, pack_light, Vertex};
use crate::engine::sway::{reach_bits, COVER_BIT};

/// How thick the turf's own blades grow: **the world's, not the player's**
/// since it was chosen on the new-world form (`primitive_shared::meadow`).
/// Re-exported here because every caller of the mesher already says
/// `meadow::Density`.
pub use primitive_shared::meadow::Density;

/// How far from the eye the turf's blades are drawn: the graphics half of
/// what used to be one step (`settings::Graphics::grass_reach`).
///
/// **Its own enum rather than a number of blocks**, because the three lines
/// are the three a density step used to carry, and the costs measured
/// beside `Density::clumps` were taken at exactly those lines. The aliases
/// are the old step's names: a settings file written before the split says
/// `grass_density = "off"` on a phone, and that phone must go on drawing no
/// blades -- read as anything else it would be paying for a meadow nobody
/// asked it to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reach {
    /// No blades at all, whatever the world grows: the tufts alone.
    Off,
    #[serde(alias = "sparse")]
    Near,
    #[default]
    #[serde(alias = "thick")]
    Middle,
    #[serde(alias = "lush")]
    Far,
}

impl Reach {
    pub const ALL: [Reach; 4] = [Reach::Off, Reach::Near, Reach::Middle, Reach::Far];

    /// One step along, held at both ends.
    pub fn step(self, delta: i32) -> Reach {
        let at = Self::ALL.iter().position(|r| *r == self).unwrap_or(2) as i32;
        Self::ALL[(at + delta).clamp(0, Self::ALL.len() as i32 - 1) as usize]
    }

    /// How far from the eye, in blocks, the blades have sunk into the
    /// ground. Nought is none drawn.
    pub fn fade_line(self) -> f32 {
        match self {
            Reach::Off => 0.0,
            Reach::Near => 24.0,
            Reach::Middle => 36.0,
            Reach::Far => 52.0,
        }
    }

    /// The reach the one step drew `density` at before the two were split,
    /// so a photograph a repro took then is the same picture now.
    #[cfg(test)]
    pub fn as_drawn_before(density: Density) -> Reach {
        Reach::ALL[Density::ALL.iter().position(|d| *d == density).unwrap_or(2)]
    }

    /// How far out, in chunks from the player's, a chunk is meshed with its
    /// blades. See `meshes_blades_at`.
    pub fn mesh_line(self) -> f32 {
        if self == Reach::Off {
            return 0.0;
        }
        // A point at the fade line can be in a chunk this far from the
        // player's: the line, plus the half diagonal of the chunk the player
        // stands in and of the chunk the point is in.
        self.fade_line() / 16.0 + std::f32::consts::SQRT_2 + HYSTERESIS
    }
}

/// How far past a line a chunk has to be before it changes, in chunks: the
/// `lod` bands' idea, at half their width -- a chunk of blades is cheap to
/// build, and a wide margin is chunks of blades sunk out of sight.
const HYSTERESIS: f32 = 0.5;

/// Whether a chunk `distance_chunks` from the player's is meshed with the
/// turf's blades, given whether it was last time.
pub fn meshes_blades_at(distance_chunks: f32, reach: Reach, current: bool) -> bool {
    let line = reach.mesh_line();
    if line <= 0.0 {
        return false;
    }
    if current {
        distance_chunks < line + HYSTERESIS
    } else {
        distance_chunks < line - HYSTERESIS
    }
}

/// Which blades a ground grows, and what share of the step's clumps.
///
/// **Turf is the meadow, dry turf the steppe's and savanna's straw, and the
/// dry country's sandy soil a few straw blades.** Everything else -- sand,
/// gravel, stone, snow, bare earth, peat -- grows none: bare earth is where
/// something was dug or trodden, and a lawn on it would say otherwise.
fn grows(ground: BlockId) -> Option<(bool, f32)> {
    use primitive_shared::ground::as_common;
    // **Mown turf grows none** (`garden::MOWN`): stubble until the server
    // says it has grown back. The one thing a player can do to the blades,
    // and the thing that makes them the server's meadow and not only a
    // picture -- see `garden`'s note on "трава не ломается".
    if primitive_shared::garden::is_mown(ground) {
        return None;
    }
    // **Nor a block with a bite out of its side** ("когда ломаю что-то,
    // трава появляется в виде бестелесной текстуры… даже на стыках блока").
    // Dry turf and sandy soil come away a quarter at a time
    // (`dig::digs_in_slices`), and a quarter off a side leaves a top that no
    // longer covers the cell -- but the blades were laid over the whole cell
    // at its full height (`types::stand_drop` lowers them for a top that is
    // lower, not for one that is narrower), so between two swings a clump
    // stood on air where the earth had been, and the cells beside it leaned
    // theirs over the seam into the same air (`Turf::reach` asks this too).
    // A bite from the top keeps its blades: the top is whole, only lower,
    // which the drop already says -- that is the lip of every slope.
    #[cfg(test)]
    let bites_as_before = BITES_AS_BEFORE.with(std::cell::Cell::get);
    #[cfg(not(test))]
    let bites_as_before = false;
    if !bites_as_before
        && primitive_shared::dig::bite(ground)
            .is_some_and(|(side, _)| !matches!(side, primitive_shared::dig::Side::PosY | primitive_shared::dig::Side::NegY))
    {
        return None;
    }
    match as_common(ground) {
        // **Torn turf grows none** (`types::BLOCK_CRACKED_TURF`): the sod
        // has parted along the crown of a slope about to go, and what is
        // over a tear is the tear. Said here by name, where it used to be
        // said only by falling through to the arm at the bottom, because it
        // is the warning's half of the picture -- see `Turf::torn` for the
        // other half, without which this bare cell was hidden behind the
        // knee-high meadow of the cells either side of it.
        types::BLOCK_CRACKED_TURF => None,
        types::BLOCK_GRASS => Some((true, 1.0)),
        types::BLOCK_DRY_TURF => Some((false, 0.8)),
        types::BLOCK_SANDY_SOIL => Some((false, 0.2)),
        _ => None,
    }
}

#[cfg(test)]
thread_local! {
    /// Set by a tool to grow blades on a block bitten from its side, as the
    /// mesher did -- the "before" of `break_repro`, in the same binary.
    pub(crate) static BITES_AS_BEFORE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Set by a scenario to let the turf beside a tear grow up to its edge,
    /// as it did before `Turf::torn` -- the "before" of the slope's
    /// photographs, in the same binary.
    pub(crate) static TEARS_AS_BEFORE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether this block grows blades at all -- the mesher's one question of
/// every block before it asks anything dearer.
#[inline]
pub(crate) fn may_grow_on(ground: BlockId) -> bool {
    grows(ground).is_some()
}

/// How much of a cell's share the light over it lets grow: the whole under
/// open sky, less at a wood's edge, a sprinkling under a closed crown.
fn open(sky: u8) -> f32 {
    match sky {
        15.. => 1.0,
        14 => 0.8,
        13 => 0.55,
        12 => 0.3,
        _ => 0.12,
    }
}

/// One cell of turf the mesher has found with room over it.
pub(crate) struct Turf {
    /// The turf's cell, in the world: the blades' spots and turns are hashed
    /// from it, so a remesh draws the same meadow.
    pub cell: [i32; 3],
    /// Where the turf's top is, in the chunk's own space: x and z its cell's
    /// corner, y the real top (a lip is lower than its cell).
    pub top: [f32; 3],
    pub ground: BlockId,
    /// The light in the cell over it, packed as the mesher packs it.
    pub light: u8,
    /// The climate's green for this column (`mesh::pack_tint`).
    pub tint: u32,
    /// Whether a tall plant or a bush stands beside the cell over the turf
    /// ([`shades_the_turf`]), which grows it [`SHADED_SHARE`] of a lawn.
    pub shaded: bool,
    /// Which of the eight cells round it are the same lawn -- turf growing
    /// blades, its top at this one's height, open air over it -- and so may
    /// take the half of a clump that leans over the seam. One bit each, in
    /// [`REACH`] order. See [`grow`] for what nought here used to cost.
    pub reach: u8,
    /// Which of the four sides of it are torn turf (`types::BLOCK_CRACKED_TURF`),
    /// in the first four bits of [`REACH`] order: **the sod pulled apart**.
    ///
    /// A tear across the crown of a slope is the warning a landslide gives,
    /// and it is meant to be seen from the crown. Bare of blades itself
    /// (`grows`), it was still the one cell of open ground in a meadow knee
    /// high, and the clumps of the turf either side of it -- a third to
    /// three quarters of a block tall, standing up to its edge -- hid it
    /// from any eye not straight over it: the night check's "before" and
    /// "torn" pictures of `two_players_watch_the_same_slope_crack_shed_and_slide`
    /// differed only in where the blades stood. Turf beside a tear grows
    /// nothing in the half of its cell toward it, which is what a tear in
    /// sod is -- the two lips drawn apart, roots in the air, the grass on
    /// them gone with the ground under it -- and the parting is two blocks
    /// wide, which reads from where a player stands on the crown. What
    /// stands on the far half of a lip has wilted (`grow`), which is what
    /// reads from the foot of the slope, where no gap in grass does.
    ///
    /// Rejected: **the crack drawn over the blades**, a dark band laid on
    /// top of the meadow where the turf is torn. Seen, but seen as a mark on
    /// the picture rather than a thing in the ground, and a band at blade
    /// height is a band hanging in the air once the clumps sink into the
    /// fade line. Rejected too: **the whole of every cell beside a tear
    /// bare**: a three-block bald strip reads as a path, not a crack.
    pub torn: u8,
}

/// The eight cells round a turf, as `(dx, dz)`, in the order of the bits of
/// [`Turf::reach`]: the four sides, -x, +x, -z, +z, and then the four
/// corners.
pub const REACH: [(i32, i32); 8] = [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)];

/// What share of its blades a turf beside a tall plant or a bush grows.
///
/// **Thinner, not bare.** A fireweed or a berry bush is a clump the meadow
/// runs up to; bare ground round every one would be a ring nobody sees in a
/// real field, and the whole lawn beside it would be the lattice again.
/// Two fifths is a meadow thinning into the foot of something taller.
pub const SHADED_SHARE: f32 = 0.4;

/// Does this, standing beside a turf, thin the blades on it? A tall plant
/// (both its cells are one stalk), a bush, a young tree's wood, a cactus --
/// what stands over a meadow and takes its light and its water.
pub(crate) fn shades_the_turf(id: BlockId) -> bool {
    use primitive_shared::types::{
        block_kind, is_branch, is_tall_plant, BLOCK_BARE_BUSH, BLOCK_BERRY_BUSH, BLOCK_CACTUS, BLOCK_ROSEHIP_BARE,
        BLOCK_ROSEHIP_BUSH,
    };
    is_tall_plant(id)
        || is_branch(id)
        || matches!(
            block_kind(id),
            BLOCK_BERRY_BUSH | BLOCK_BARE_BUSH | BLOCK_ROSEHIP_BUSH | BLOCK_ROSEHIP_BARE | BLOCK_CACTUS
        )
}

/// The two pictures, green and straw.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Blades {
    pub green: u32,
    pub dry: u32,
}

/// How tall a clump stands, in blocks, and how wide it is.
///
/// **Knee-high, and it was ankle-high.** The first clumps stood a quarter to
/// half a block and were as wide as a boot, and photographed from a
/// player's eye they were the turf's own picture with a few darker marks on
/// it -- the owner's "отдельные пучки" all over again, only smaller. A
/// meadow is grass as tall as the player's shin that hides the ground a few
/// steps off, which is half a block and more.
const HEIGHT: (f32, f32) = (0.35, 0.72);
const WIDTH: (f32, f32) = (0.55, 0.85);
/// The most clumps one cell is given, whatever the step.
const MOST: u32 = 4;

/// Lays this cell's blades, if it grows any. Two crossed quads a clump, into
/// the sprite range (`MeshBuffers`), rooted on the turf.
pub(crate) fn grow(turf: &Turf, density: Density, pictures: Blades, vertices: &mut Vec<Vertex>, sprites: &mut Vec<u32>) {
    let Some((green, share)) = grows(turf.ground) else {
        return;
    };
    let sky = turf.light & 0x0F;
    let shade = if turf.shaded { SHADED_SHARE } else { 1.0 };
    let wanted = density.clumps() * share * open(sky) * shade;
    if wanted <= 0.0 {
        return;
    }
    let hash = cell_hash(turf.cell[0], turf.cell[1] ^ 0x3E4D, turf.cell[2]);
    // The whole part always, the fraction by a roll: 1.8 is one clump
    // everywhere and a second in four cells of five.
    let roll = ((hash >> 24) & 0xFF) as f32 / 256.0;
    let count = ((wanted.floor() as u32) + u32::from(roll < wanted.fract())).min(MOST);
    #[cfg(test)]
    let tears_as_before = TEARS_AS_BEFORE.with(std::cell::Cell::get);
    #[cfg(not(test))]
    let tears_as_before = false;
    let torn = |bit: usize| !tears_as_before && turf.torn & (1 << bit) != 0;
    // **On a lip of the tear the grass has wilted** (`Turf::torn`): its
    // roots were in the sod that parted, and the straw picture is what is
    // left standing. A gap in a meadow is read from the crown and from
    // nowhere further: from the slope's foot, looking along the grass, the
    // night check's general view of the slope showed no difference with
    // the lips standing back, because the crack's own picture is a pixel
    // high across a cell at that angle and the blades in front close any
    // gap over it. The colour of a band of blades is seen past the blades
    // in front of it, and it runs right across the crown where the tear is.
    let wilted = (0..4).any(torn);
    let (layer, tint) = if green && !wilted { (pictures.green, turf.tint) } else { (pictures.dry, 0) };
    let packed = pack_light(sky, (turf.light >> 4) & 0x0F, 3, 0);
    for clump in 0..count {
        let h = cell_hash(turf.cell[0].wrapping_add(clump as i32 * 7919), turf.cell[1], turf.cell[2] ^ 0x51ED);
        let unit = |shift: u32| ((h >> shift) & 0xFF) as f32 / 255.0;
        let height = HEIGHT.0 + (HEIGHT.1 - HEIGHT.0) * unit(0);
        let width = WIDTH.0 + (WIDTH.1 - WIDTH.0) * unit(8);
        let half = width * 0.5;
        // **Across the seam where the lawn goes on, inside the cell where it
        // does not.** A clump turned any way reaches no further than its
        // half width from its middle. Every clump used to be kept that far in
        // from all four edges, so not one blade in the meadow ever crossed
        // the line between two blocks, and the band either side of it -- a
        // fifth to a half of a block, on a clump two thirds of a block wide
        // -- was the bare turf of both: "стыки между блоками остаются без
        // травы", a grid of bare lines across every lawn, drawn by the
        // blades that were meant to hide the grid. Where the cell across a
        // side is the same lawn at the same height (`Turf::reach`), the
        // middle may go right up to that side, and the half that leans over
        // it stands on the neighbour's turf, which is where a blade
        // standing there would have stood anyway. Against anything else --
        // a wall, a drop, a lip a quarter lower, a flower's cell -- it is
        // still kept in: a blade through the side of the next block is the
        // fault `cross_planes` insets its tufts against, and a blade over a
        // drop stands in the air.
        let open = |bit: usize| turf.reach & (1 << bit) != 0;
        // ...and away from a tear by the half of the cell next to it
        // (`Turf::torn`): the blades reach no nearer the tear than the
        // middle of their own cell. A cell with a tear on both sides of an
        // axis has no half left and grows nothing.
        let span = |low: bool, high: bool, torn_low: bool, torn_high: bool, roll: f32| {
            let from = if torn_low { 0.5 + half } else if low { 0.0 } else { half };
            let to = if torn_high { 0.5 - half } else if high { 1.0 } else { 1.0 - half };
            (from <= to).then_some(from + (to - from) * roll)
        };
        let (Some(along_x), Some(along_z)) =
            (span(open(0), open(1), torn(0), torn(1), unit(16)), span(open(2), open(3), torn(2), torn(3), unit(24)))
        else {
            continue;
        };
        let mut middle = [along_x, along_z];
        // ...and at a corner the diagonal cell has a say as well: a clump in
        // the corner of a lawn whose diagonal is a wall reaches into it
        // between two open sides. Pulled back along z, which is enough --
        // a middle kept in along either axis cannot reach the diagonal.
        let lean = |c: f32| if c < half { 0 } else if c > 1.0 - half { 1 } else { 2 };
        let (sx, sz) = (lean(middle[0]), lean(middle[1]));
        if sx < 2 && sz < 2 && !open(4 + sx + 2 * sz) {
            // ...along x where z is held off a tear: kept in along z, a
            // clump held to the far half of its cell would be put back in
            // the near one. Held off a tear along both, it has nowhere to go.
            let kept_in = |c: f32| c.clamp(half, 1.0 - half);
            if !(torn(2) || torn(3)) {
                middle[1] = kept_in(middle[1]);
            } else if !(torn(0) || torn(1)) {
                middle[0] = kept_in(middle[0]);
            } else {
                continue;
            }
        }
        let turn = unit(4) * std::f32::consts::FRAC_PI_2;
        let (sin, cos) = turn.sin_cos();
        let top = reach_bits(height) | COVER_BIT;
        for (dx, dz) in [(cos, sin), (-sin, cos)] {
            let base = vertices.len() as u32;
            let a = [turf.top[0] + middle[0] - dx * half, turf.top[2] + middle[1] - dz * half];
            let b = [turf.top[0] + middle[0] + dx * half, turf.top[2] + middle[1] + dz * half];
            let y = turf.top[1];
            for (corner, uv, reach) in [
                ([a[0], y, a[1]], [0.0, 1.0], COVER_BIT),
                ([b[0], y, b[1]], [1.0, 1.0], COVER_BIT),
                ([b[0], y + height, b[1]], [1.0, 0.0], top),
                ([a[0], y + height, a[1]], [0.0, 0.0], top),
            ] {
                vertices.push(Vertex::tinted(corner, uv, layer, packed, tint).swaying(reach));
            }
            sprites.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
}

#[cfg(test)]
#[path = "meadow_tests.rs"]
mod tests;
