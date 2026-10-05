//! A meadow drawn as a meadow: the low blades that cover open turf between
//! the tufts, as thick as the player's graphics step allows.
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
//!   (`Density`) with a ring round the player it is drawn in.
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
//! The mesher lays blades in chunks within `Density::mesh_line`; **the
//! vertex shader sinks them into the ground** toward `Density::fade_line`,
//! measured from the eye, so the edge of the lawn is grass getting shorter
//! rather than a ring where it ends. Every chunk the fade can reach is
//! inside the mesh line whichever corner of its chunk the player stands in
//! (`the_blades_are_meshed_everywhere_they_can_still_be_seen`).

use primitive_shared::types::{self, BlockId};

use crate::engine::mesh::{cell_hash, pack_light, Vertex};
use crate::engine::sway::{reach_bits, COVER_BIT};

/// How thick the turf's own blades are drawn. A graphics step: see
/// `settings::Graphics`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Density {
    /// The tufts alone, as the game drew grass before.
    Off,
    Sparse,
    #[default]
    Thick,
    Lush,
}

impl Density {
    pub const ALL: [Density; 4] = [Density::Off, Density::Sparse, Density::Thick, Density::Lush];

    /// One step along, held at both ends.
    pub fn step(self, delta: i32) -> Density {
        let at = Self::ALL.iter().position(|d| *d == self).unwrap_or(2) as i32;
        Self::ALL[(at + delta).clamp(0, Self::ALL.len() as i32 - 1) as usize]
    }

    /// How many blade clumps an open cell of turf holds, on average.
    ///
    /// **Measured, not guessed** (`CHANGELOG.md`, "Луг стал лугом"): on a
    /// GTX 1050 Ti at 1920x1080, world `night`, the cut-out pass is 1.25 ms
    /// with the blades off, 1.44 sparse, 1.69 thick and 1.96 lush -- the
    /// cost grows faster than the triangles, because what is paid for is
    /// the alpha-cut pixels near the eye. `Sparse` is a lawn with the ground
    /// showing through it, `Thick` a hayfield, `Lush` a meadow nobody has
    /// grazed.
    pub fn clumps(self) -> f32 {
        match self {
            Density::Off => 0.0,
            Density::Sparse => 1.0,
            Density::Thick => 2.2,
            Density::Lush => 3.5,
        }
    }

    /// How far from the eye, in blocks, the blades have sunk into the
    /// ground. Nought is none drawn.
    pub fn fade_line(self) -> f32 {
        match self {
            Density::Off => 0.0,
            Density::Sparse => 24.0,
            Density::Thick => 36.0,
            Density::Lush => 52.0,
        }
    }

    /// How far out, in chunks from the player's, a chunk is meshed with its
    /// blades. See `meshes_blades_at`.
    pub fn mesh_line(self) -> f32 {
        if self == Density::Off {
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
pub fn meshes_blades_at(distance_chunks: f32, density: Density, current: bool) -> bool {
    let line = density.mesh_line();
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
    let (layer, tint) = if green { (pictures.green, turf.tint) } else { (pictures.dry, 0) };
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
        let span = |low: bool, high: bool, roll: f32| {
            let from = if low { 0.0 } else { half };
            let to = if high { 1.0 } else { 1.0 - half };
            from + (to - from) * roll
        };
        let mut middle = [span(open(0), open(1), unit(16)), span(open(2), open(3), unit(24))];
        // ...and at a corner the diagonal cell has a say as well: a clump in
        // the corner of a lawn whose diagonal is a wall reaches into it
        // between two open sides. Pulled back along z, which is enough --
        // a middle kept in along either axis cannot reach the diagonal.
        let lean = |c: f32| if c < half { 0 } else if c > 1.0 - half { 1 } else { 2 };
        let (sx, sz) = (lean(middle[0]), lean(middle[1]));
        if sx < 2 && sz < 2 && !open(4 + sx + 2 * sz) {
            middle[1] = middle[1].clamp(half, 1.0 - half);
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
mod tests {
    use super::*;

    fn lawn(ground: BlockId, sky: u8, density: Density) -> (Vec<Vertex>, Vec<u32>) {
        let (mut vertices, mut sprites) = (Vec::new(), Vec::new());
        for x in 0..16 {
            for z in 0..16 {
                let turf = Turf { cell: [x, 40, z], top: [x as f32, 41.0, z as f32], ground, light: sky, tint: 7, shaded: false, reach: 0xFF };
                grow(&turf, density, Blades { green: 5, dry: 6 }, &mut vertices, &mut sprites);
            }
        }
        (vertices, sprites)
    }

    fn clumps(density: Density, ground: BlockId, sky: u8) -> usize {
        // Two quads a clump, six indices a quad.
        lawn(ground, sky, density).1.len() / 12
    }

    #[test]
    fn each_step_is_thicker_than_the_one_before_it() {
        let counts: Vec<usize> = Density::ALL.iter().map(|&d| clumps(d, types::BLOCK_GRASS, 15)).collect();
        assert_eq!(counts[0], 0, "off drew blades");
        for pair in counts.windows(2) {
            assert!(pair[1] > pair[0], "a step drew no more than the one below it: {counts:?}");
        }
        // ...and each is about what it says: a chunk of open turf.
        for (d, n) in Density::ALL.iter().zip(&counts) {
            let expected = d.clumps() * 256.0;
            assert!((*n as f32 - expected).abs() <= expected * 0.15 + 2.0, "{d:?}: {n} clumps against {expected}");
        }
    }

    #[test]
    fn a_meadow_is_thick_the_wood_floor_thin_and_stone_bare() {
        let meadow = clumps(Density::Thick, types::BLOCK_GRASS, 15);
        let wood = clumps(Density::Thick, types::BLOCK_GRASS, 10);
        assert!(wood * 4 < meadow, "under a canopy {wood} against {meadow} in the open");
        for bare in [types::BLOCK_STONE, types::BLOCK_SAND, types::BLOCK_GRAVEL, types::BLOCK_DIRT, types::BLOCK_SNOW] {
            assert_eq!(clumps(Density::Lush, bare, 15), 0, "blades on {}", types::block_name(bare));
        }
        let steppe = clumps(Density::Thick, types::BLOCK_DRY_TURF, 15);
        let desert = clumps(Density::Thick, types::BLOCK_SANDY_SOIL, 15);
        assert!(steppe > desert * 3 && desert > 0, "dry turf {steppe}, sandy soil {desert}");
    }

    /// "Трава появляется в виде бестелесной текстуры": a quarter dug off the
    /// side of dry turf or sandy soil leaves no lawn standing on the air where
    /// it was -- and none to lean over the seam into it -- while a top lowered
    /// by a bite from above keeps its blades, as every lip of a slope does.
    #[test]
    fn a_block_dug_from_its_side_grows_no_blades_over_the_hole() {
        use primitive_shared::dig::{lowered, next_bite, Side};
        for ground in [types::BLOCK_DRY_TURF, types::BLOCK_SANDY_SOIL] {
            assert!(clumps(Density::Lush, ground, 15) > 0, "{ground}: no blades to take away");
            for side in [Side::PosX, Side::NegX, Side::PosZ, Side::NegZ] {
                let mut bitten = ground;
                while let Some(next) = next_bite(bitten, side) {
                    bitten = next;
                    assert_eq!(clumps(Density::Lush, bitten, 15), 0, "{ground} bitten from {side:?}: {bitten:#x} grew blades");
                    assert!(!may_grow_on(bitten), "{bitten:#x} counted as lawn for the clumps beside it");
                }
            }
            assert!(clumps(Density::Lush, lowered(ground, 3), 15) > 0, "{ground} lowered from the top lost its blades");
        }
    }

    #[test]
    fn mown_turf_grows_no_blades_and_turf_beside_a_bush_grows_fewer() {
        let mown = primitive_shared::garden::mown(types::BLOCK_GRASS).unwrap();
        assert_eq!(clumps(Density::Lush, mown, 15), 0, "blades grew on mown turf");
        let lip = primitive_shared::garden::mown(primitive_shared::dig::lowered(types::BLOCK_GRASS, 2)).unwrap();
        assert_eq!(clumps(Density::Lush, lip, 15), 0, "blades grew on a mown lip");
        let (mut open, mut shaded) = (0, 0);
        for x in 0..16 {
            for z in 0..16 {
                for (shade, count) in [(false, &mut open), (true, &mut shaded)] {
                    let (mut vertices, mut sprites) = (Vec::new(), Vec::new());
                    let turf = Turf {
                        cell: [x, 40, z],
                        top: [x as f32, 41.0, z as f32],
                        ground: types::BLOCK_GRASS,
                        light: 15,
                        tint: 7,
                        shaded: shade,
                        reach: 0xFF,
                    };
                    grow(&turf, Density::Thick, Blades { green: 5, dry: 6 }, &mut vertices, &mut sprites);
                    *count += sprites.len();
                }
            }
        }
        assert!(shaded * 2 < open, "turf beside a bush grew {shaded} against {open} in the open");
        assert!(shaded > 0, "turf beside a bush grew nothing at all");
        assert!(shades_the_turf(types::BLOCK_BERRY_BUSH) && shades_the_turf(types::BLOCK_FIREWEED));
        assert!(!shades_the_turf(types::BLOCK_FLOWER) && !shades_the_turf(types::BLOCK_AIR));
    }

    #[test]
    fn a_blade_leans_over_a_seam_only_into_the_same_lawn() {
        // Each of the 256 ways round a turf can be: every vertex of its
        // blades has to stand in its own cell or in one of the cells round it
        // that `reach` says is the same lawn -- never through the side of a
        // wall, over a drop or into a flower's cell (`cross_planes`' fault).
        // On a vertex that lies exactly on a seam, either cell will do.
        for reach in 0..=255u8 {
            for x in -6..6 {
                for z in -6..6 {
                    let (mut vertices, mut sprites) = (Vec::new(), Vec::new());
                    let turf = Turf {
                        cell: [x, 40, z],
                        top: [x as f32, 41.0, z as f32],
                        ground: types::BLOCK_GRASS,
                        light: 15,
                        tint: 7,
                        shaded: false,
                        reach,
                    };
                    grow(&turf, Density::Lush, Blades { green: 5, dry: 6 }, &mut vertices, &mut sprites);
                    for v in &vertices {
                        let (fx, fz) = (v.position[0] - x as f32, v.position[2] - z as f32);
                        let cells = |f: f32| -> Vec<i32> {
                            [-1, 0, 1].into_iter().filter(|&c| f >= c as f32 - 1e-4 && f <= c as f32 + 1.0 + 1e-4).collect()
                        };
                        let allowed = cells(fx).into_iter().flat_map(|cx| cells(fz).into_iter().map(move |cz| (cx, cz))).any(
                            |(cx, cz)| {
                                (cx, cz) == (0, 0)
                                    || REACH.iter().position(|&d| d == (cx, cz)).is_some_and(|bit| reach & (1 << bit) != 0)
                            },
                        );
                        assert!(allowed, "a blade of the cell ({x}, {z}) with reach {reach:#010b} at {:?}", v.position);
                    }
                }
            }
        }
    }

    #[test]
    fn the_seams_of_a_lawn_are_as_grown_over_as_the_middle_of_its_blocks() {
        // "Стыки между блоками остаются без травы." Every clump used to be
        // kept a half width in from all four sides of its cell, so no blade
        // ever crossed the line between two blocks of one meadow, and the
        // band along every seam was bare: a grid of brown lines drawn by the
        // blades that were laid to hide the grid. Measured here as the
        // property, not the picture: across a lawn, how many blades' feet
        // span each sixteenth of a cell, from one side of it to the other.
        // The sixteenth at the seam has to be grown over about as thickly as
        // the one in the middle.
        let coverage = |reach: u8| {
            let mut spans = [0usize; 16];
            for x in 0..32 {
                for z in 0..32 {
                    let (mut vertices, mut sprites) = (Vec::new(), Vec::new());
                    let turf = Turf {
                        cell: [x, 40, z],
                        top: [x as f32, 41.0, z as f32],
                        ground: types::BLOCK_GRASS,
                        light: 15,
                        tint: 7,
                        shaded: false,
                        reach,
                    };
                    grow(&turf, Density::Thick, Blades { green: 5, dry: 6 }, &mut vertices, &mut sprites);
                    // The two feet of each quad: its first two vertices.
                    for quad in vertices.chunks_exact(4) {
                        let (a, b) = (quad[0].position[0], quad[1].position[0]);
                        let (lo, hi) = (a.min(b), a.max(b));
                        for (k, span) in spans.iter_mut().enumerate() {
                            // The middle of the k-th sixteenth, in this cell
                            // and as the cells either side see it.
                            let at = (k as f32 + 0.5) / 16.0;
                            *span += [-1.0, 0.0, 1.0]
                                .iter()
                                .filter(|&&c| (lo..=hi).contains(&(x as f32 + c + at)))
                                .count();
                        }
                    }
                }
            }
            spans
        };
        let lawn = coverage(0xFF);
        let walled = coverage(0);
        println!("[seams] blades over each sixteenth of a cell, a lawn {lawn:?}, walled in {walled:?}");
        let (seam, middle) = (lawn[0].min(lawn[15]), lawn[7].max(lawn[8]));
        assert!(
            seam * 10 >= middle * 7,
            "the seam of a lawn is grown over by {seam} blades against {middle} in the middle of a block: {lawn:?}"
        );
        // ...and the control: kept in on every side, as against a wall, the
        // seam is bare -- the reading finds the fault, or it finds nothing.
        assert!(walled[0] * 4 < walled[7], "kept off every side, the seam still has blades: {walled:?}");
    }

    #[test]
    fn a_blade_is_rooted_where_it_stands_and_only_its_tip_bends() {
        let (vertices, _) = lawn(types::BLOCK_GRASS, 15, Density::Thick);
        for v in &vertices {
            let reach = (v.uv >> crate::engine::sway::SWAY_SHIFT) & crate::engine::sway::SWAY_STEPS;
            assert!(v.uv & COVER_BIT != 0, "a blade that the fade would not sink");
            if (v.position[1] - 41.0).abs() < 1e-4 {
                assert_eq!(reach, 0, "a root that the wind moves");
            } else {
                assert!(reach > 0, "a tip that the wind does not move");
            }
        }
    }

    #[test]
    fn the_same_turf_grows_the_same_blades_every_time_it_is_meshed() {
        assert_eq!(
            lawn(types::BLOCK_GRASS, 15, Density::Thick).0.iter().map(|v| v.position).collect::<Vec<_>>(),
            lawn(types::BLOCK_GRASS, 15, Density::Thick).0.iter().map(|v| v.position).collect::<Vec<_>>()
        );
    }

    #[test]
    fn the_blades_are_meshed_everywhere_they_can_still_be_seen() {
        // The eye anywhere in its chunk, a point on the fade line in any
        // direction: the chunk that point is in must be meshed with blades,
        // coming in fresh (the stricter side of the margin).
        for density in [Density::Sparse, Density::Thick, Density::Lush] {
            let line = density.fade_line();
            for eye in [(0.1, 0.1), (15.9, 15.9), (8.0, 8.0), (0.1, 15.9)] {
                for step in 0..64 {
                    let angle = step as f32 / 64.0 * std::f32::consts::TAU;
                    let point = (eye.0 + angle.cos() * line, eye.1 + angle.sin() * line);
                    let chunk = ((point.0 / 16.0).floor(), (point.1 / 16.0).floor());
                    let distance = (chunk.0 * chunk.0 + chunk.1 * chunk.1).sqrt();
                    assert!(
                        meshes_blades_at(distance, density, false),
                        "{density:?}: a point on the fade line in a chunk {distance} away is not meshed"
                    );
                }
            }
        }
        assert!(!meshes_blades_at(0.0, Density::Off, true));
    }
}
