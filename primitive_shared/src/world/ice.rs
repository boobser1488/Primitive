//! **Ice that grows a layer at a time, and gives way under what stands on
//! it**: what a sheet of it is, how thick the cold makes it, and what it
//! takes to break.
//!
//! ## What this is for
//!
//! "Make ice form in patches, whole areas, not single dots. Ice formation
//! must depend on temperature, terrain, surrounding structures and fire
//! nearby. Ice must form in layers that grow with time to a full block. The
//! thinner the ice layer, the easier it must break under a heavy load, jumps
//! and other impacts."
//!
//! Until this a cell of surface water became a whole block of ice in one
//! step, at a random column's turn (`logic::water::Frost`), and a bay
//! closed as freckles that took the rest of the season to join up. A block
//! of ice a metre thick that appeared in an instant was also the one ice
//! there was: a player could not tell a rink from a skin of it, because
//! there were no skins.
//!
//! ## What a sheet is
//!
//! **A kind of its own, [`BLOCK_ICE_SHEET`], with how many eighths thick it
//! is in the variant** (1 to 7; eight eighths is [`BLOCK_ICE`], the block
//! the world already has, and the generator's permafrost is still that).
//! **Hung from the top of its cell**, because ice grows downward from the
//! surface: the top of a sheet is where the lid of a full block is, a body
//! on it stands at the same height whatever its thickness, and a sheet
//! that thickens does not lift a player standing on it into the next cell
//! or sink them into its own growth. A thin sheet is therefore a lid with
//! water -- and, at the shore, the picture of water -- under it in the same
//! cell, which is what a frozen pond is.
//!
//! The box is [`sheet_box`] and goes through `dig::part_box`, the one
//! question the collider, the mesher and the aim already put to a cell that
//! holds part of a block (a bite out of the underside leaves exactly this
//! shape), so none of them needed to learn about ice.
//!
//! Weighed and rejected:
//!
//! * **A bite of `BLOCK_ICE` from below** (`dig::bite`, as snow's layers are
//!   a bite from the top). The shape is right and the arithmetic is
//!   quarters: three sheets between water and a block is a lake that closes
//!   in four steps, and the odd-eighth trick snow uses (`dig::snow_eighths`)
//!   needs the variant's third bit, which the bite spends on its face. And
//!   ice would have become something a pick *quarries* -- a bite is an
//!   invitation to dig it -- where a sheet gives nothing and a block is
//!   still the block it was.
//! * **A depth in the variant of `BLOCK_ICE` itself**, as water has
//!   (`types::has_depth`). Every full block of ice in every world already
//!   written has the field at nought, "all of it", so it would load; but
//!   `has_depth` is a question asked by the fluid, the layer economy and
//!   the placement rules, and answering yes for ice would have made a sheet
//!   a thing that can be poured onto, merged with and fallen into.
//! * **Eight kinds, one a thickness.** Seven of the thousand and twenty-four
//!   for what a number says, and a `matches!` on ice would be a list of
//!   eight.
//! * **The water's own cell keeping its water and the ice a bit on it**
//!   (the "waterlogged" bit `mesh::part_in_water` weighs and refuses): the
//!   sixteen bits are spent, and a sheet that breaks becomes a cell of water
//!   anyway.
//! * **A sheet in the cell above the water**, standing on it. The simplest
//!   shape (a short block on the floor of its cell, as snow is) and the
//!   wrong place: a full block of ice would then be a block above the
//!   lake, so a lake would rise by a whole cell as it froze and a bay
//!   would be walked at head height over the waterline.
//!
//! ## How thick the cold makes it
//!
//! **Not a counter in each cell: a number the cold gives, that the ice is
//! moved one step towards.** [`target_eighths`] is how thick ice would be
//! in a place that has been this far under the freezing line, and the server
//! (`logic::water::Frost`) thickens a sheet an eighth when it is thinner
//! than that, thins it an eighth when it is thicker (past a margin, so a cell
//! on the line does not strobe), and leaves it otherwise. So the world
//! keeps no clock for each cell -- there is nothing to save, nothing to lose
//! to a chunk that was unloaded, and a spring is exactly a winter run
//! backwards -- and the ice a deep frost makes is thicker than a first
//! night's, which is what the season already does to the line.
//!
//! The curve is a square root, [`FULL_AT_C`]: it is the thickness of ice on a
//! real pond, which grows with the square root of the degree-days of frost
//! because the ice it has already made is what slows the next of it.
//!
//! What moves the line for a particular cell are the *biases* below -- a
//! smooth field of cold (`cold_field`), the depth of the water under it, how
//! sheltered from the wind it is, how much open water is round it, whether it
//! is moving, and any fire within a few blocks (`fire_warms_c`). All of them
//! are degrees, added to how far under the line the season already is; a
//! sheet is thick where the sum is large.
//!
//! ## What it takes to break
//!
//! [`capacity_kg`]: the weight a sheet carries is **the square of its
//! thickness**, which is how a plate in bending behaves (a beam's strength
//! goes with the square of its depth) and is the reason a double thickness
//! is four times the person. [`gives_way`] weighs it against what is
//! pressing on it, and what presses is a mass times [`landing_factor`]: a
//! body standing is its weight, a push off to jump is [`JUMP_FACTOR`] times
//! that, and a landing is a few times over for every block it came down
//! (a boot dropped onto ice is a force, not a weight). So the same sheet
//! carries a walker, lets go under a walker with a full pack, breaks under a
//! jump and under a fall, and a block of it carries everything.
//!
//! Rejected: **a roll of the dice by thickness.** A player reads a sheet by
//! its thickness -- the picture is what they have -- and a rule they cannot
//! read from the picture is luck. The numbers are fixed, so it is a
//! decision: this is thick enough to walk on, that is thick enough to carry
//! a pack, and that one you do not jump on.

use crate::types::{block_kind, BlockId, BLOCK_AIR, BLOCK_ICE, BLOCK_ICE_SHEET, VARIANT_MASK, VARIANT_SHIFT};

/// How many eighths of a cell a sheet is at the thickest: one short of
/// [`BLOCK_ICE`], which is the eighth.
pub const SHEET_MAX: u8 = 7;

/// The id of a sheet of ice `eighths` thick.
///
/// Nought is air, which is the caller's to write (a sheet nothing thick is no
/// sheet), and eight or more is the whole block the world already has: a
/// sheet that has grown to fill its cell *is* a block, and there is no
/// second id for it.
#[inline]
pub fn sheet(eighths: u8) -> BlockId {
    match eighths {
        0 => BLOCK_AIR,
        1..=SHEET_MAX => BLOCK_ICE_SHEET | (BlockId::from(eighths) << VARIANT_SHIFT),
        _ => BLOCK_ICE,
    }
}

/// How thick the ice in this cell is, in eighths: 1 to 7 for a sheet, 8 for
/// a block of it, and `None` for anything that is not ice.
///
/// A sheet with nought in its variant is a claim `types::is_known_block`
/// refuses; read here, it is a cell of nothing, and answers `None` rather
/// than a thickness nobody wrote.
#[inline]
pub fn eighths(id: BlockId) -> Option<u8> {
    match block_kind(id) {
        BLOCK_ICE => Some(8),
        BLOCK_ICE_SHEET => match ((id & VARIANT_MASK) >> VARIANT_SHIFT) as u8 {
            0 => None,
            n => Some(n.min(SHEET_MAX)),
        },
        _ => None,
    }
}

/// Is this a sheet, part of a cell, rather than a block?
#[inline]
pub fn is_sheet(id: BlockId) -> bool {
    block_kind(id) == BLOCK_ICE_SHEET
}

/// The box of a sheet in its cell, in cell units, **hung from the top**; `None`
/// for anything that is not one. See the module doc for why from the top.
///
/// A sheet's top is at the cell's top whatever its thickness, so
/// `types::collision_height` (what the ground probe stands a body at) is the
/// whole cell for it, as for a bite out of the underside; the box is what
/// says that the *floor* of the sheet is not the floor of the cell.
#[inline]
pub fn sheet_box(id: BlockId) -> Option<([f32; 3], [f32; 3])> {
    if !is_sheet(id) {
        return None;
    }
    let thick = f32::from(eighths(id)?) / 8.0;
    Some(([0.0, 1.0 - thick, 0.0], [1.0, 1.0, 1.0]))
}

// ---- how much a sheet carries ----

/// Kilograms a sheet one eighth thick carries: a hare, not a hand. The weight
/// of a sheet is this times the square of its thickness ([`capacity_kg`]).
pub const KG_PER_SQUARE_EIGHTH: f32 = 9.0;

/// What a sheet `eighths` thick carries without breaking, in kilograms; a
/// whole block carries anything.
///
/// Chosen so the thicknesses read as decisions to a player of seventy kilograms
/// with a pack of thirty: an eighth or a quarter lets go under anything
/// (9 and 36 kg), three eighths carries a person with nothing on their back
/// (81), four eighths a person with a pack but not a jump (144 against 100
/// standing and 160 pushing off), five a jump (225) and not a fall of two
/// blocks, six a fall of two blocks for a person with nothing on their back
/// (280 against 324) and not with a pack (400), seven that fall with the pack
/// (441) and not a drop off a roof.
#[inline]
pub fn capacity_kg(eighths: u8) -> f32 {
    if eighths >= 8 {
        return f32::INFINITY;
    }
    let t = f32::from(eighths);
    KG_PER_SQUARE_EIGHTH * t * t
}

/// What a player weighs before they put anything on, in kilograms: the figure
/// the pack's `load::CARRY_CAPACITY_KG` is a carrying of. A body is the pack
/// and this.
pub const BODY_KG: f32 = 70.0;

/// How much more than its weight a body presses when it pushes off to jump.
pub const JUMP_FACTOR: f32 = 1.6;

/// How much more than its weight a body presses when it comes down from
/// `blocks` of fall: one for a body at rest, and one and a half more for each
/// block, to a ceiling of nine times -- the force of a stop is the speed it
/// stops from, and past a few blocks a body is not stopped by ice at all.
#[inline]
pub fn landing_factor(blocks: f32) -> f32 {
    if !blocks.is_finite() {
        return 1.0;
    }
    (1.0 + 1.5 * blocks.max(0.0)).min(9.0)
}

/// Does a sheet of this thickness let go under `force_kg` of pressing?
#[inline]
pub fn gives_way(eighths: u8, force_kg: f32) -> bool {
    force_kg.is_finite() && force_kg > capacity_kg(eighths)
}

/// How much of the force that broke one sheet reaches the sheet beside it:
/// cracks run, so a hole in thin ice is wider than a boot, and no wider than
/// the ice that is as thin as the ice that broke.
pub const CRACK_SHARE: f32 = 0.6;

// ---- how thick the cold makes it ----

/// How many degrees under the line ice has to be for a sheet to have filled
/// its cell. The thickness is the square root of how far it is under the line
/// as a share of this ([`target_eighths`]).
pub const FULL_AT_C: f32 = 4.0;

/// How thick ice is, in eighths, in a place `margin_c` degrees under the
/// freezing line: nothing at or above the line, an eighth at once below it, and
/// a block at [`FULL_AT_C`].
#[inline]
pub fn target_eighths(margin_c: f32) -> u8 {
    if !margin_c.is_finite() || margin_c <= 0.0 {
        return 0;
    }
    let share = (margin_c / FULL_AT_C).min(1.0).sqrt();
    ((share * 8.0).ceil() as u8).clamp(1, 8)
}

// ---- what moves the line for one cell ----

/// How many degrees of cold the patch noise adds or takes, at its extreme.
///
/// Three, which is as wide as the season's own line moves in a week or two:
/// across the span of the noise a bay is closed at one end while it is open
/// at the other, and between them is the edge of a patch that creeps.
pub const PATCH_C: f32 = 3.0;

/// How wide, in blocks, the big patches of the cold field are, and the finer
/// grain laid over them ([`cold_field`]).
const PATCH_SCALE: f32 = 26.0;
const GRAIN_SCALE: f32 = 8.0;

/// A smooth field of cold over the world, in `-1 .. 1` and **fixed by the
/// seed**: where it is high, water freezes first and freezes thickest.
///
/// **The reason ice comes in patches.** The freezing line of the season is
/// the same for every column of a bay, so the order a bay closed in used to
/// be the order the dice fell in -- a cell here, a cell there, white freckles
/// that took a season to join. A smooth field makes the cells that
/// freeze a day apart *neighbours*: the cold end of a lake closes first,
/// the edge of the closed part is where the field crosses the line, and it
/// moves as the line does.
///
/// Value noise at two scales, [`PATCH_SCALE`] blocks and [`GRAIN_SCALE`],
/// smoothed with a smoothstep so its derivative is continuous and the edge
/// of a patch does not follow the lattice it was made on. The seed is the
/// world's, so a world's patches are the same ones in every winter and on
/// every client and server that asks.
pub fn cold_field(seed: u64, x: i32, z: i32) -> f32 {
    let big = value_noise(seed, x as f32 / PATCH_SCALE, z as f32 / PATCH_SCALE);
    let fine = value_noise(seed ^ 0x51ED_270B_A5E5_D1CE, x as f32 / GRAIN_SCALE, z as f32 / GRAIN_SCALE);
    (big * 0.75 + fine * 0.25).clamp(-1.0, 1.0)
}

/// A lattice point's value in `-1 .. 1`.
fn lattice(seed: u64, ix: i32, iz: i32) -> f32 {
    let mut h = seed ^ (ix as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (iz as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 32;
    ((h >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
}

fn value_noise(seed: u64, x: f32, z: f32) -> f32 {
    let (fx, fz) = (x.floor(), z.floor());
    let (ix, iz) = (fx as i32, fz as i32);
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let (tx, tz) = (smooth(x - fx), smooth(z - fz));
    let a = lattice(seed, ix, iz);
    let b = lattice(seed, ix + 1, iz);
    let c = lattice(seed, ix, iz + 1);
    let d = lattice(seed, ix + 1, iz + 1);
    let top = a + (b - a) * tx;
    let bottom = c + (d - c) * tx;
    top + (bottom - top) * tz
}

/// Degrees the depth of the water under a surface cell adds (or, for the
/// deep, takes): shallows lose their heat to the bed and the air at once, a
/// deep lake carries a summer's warmth down and gives it back to the surface
/// all winter.
///
/// `depth` is how many cells of water there are from the surface down,
/// counted to [`DEEP_CELLS`].
#[inline]
pub fn depth_c(depth: u32) -> f32 {
    match depth {
        0 | 1 => 1.5,
        2 => 0.8,
        3..=4 => 0.0,
        5..=6 => -1.0,
        _ => -2.0,
    }
}

/// Where counting the depth of a water stops: past it, a lake is deep.
pub const DEEP_CELLS: u32 = 8;

/// Degrees a cell's shore adds: **each of the eight cells round it that is a
/// bank, a wall or a pier rather than water** warms nothing and cools the
/// water -- still, shallow, sheltered from the open water's mixing -- by
/// this much, to [`SHORE_MAX_C`]. A cove has five banks round it and an
/// open bay none.
pub const SHORE_C: f32 = 0.35;
pub const SHORE_MAX_C: f32 = 1.4;

/// Degrees an open surface *loses*: a cell whose eight neighbours are all
/// water has nothing to break the wind and no bank to hold the ice.
pub const OPEN_WATER_C: f32 = -0.5;

/// Degrees moving water loses. A cell with a neighbour that is not a full
/// cell of water -- a film running down to the sea, a spill, a pool still
/// filling -- is a stream, and a stream carries its warmth: "flowing rivers
/// later".
pub const MOVING_WATER_C: f32 = -2.5;

/// The most degrees of shelter from the wind a cell is given, for the cells in
/// the two layers over it, three cells out each way, that a tree, a wall, a
/// hut or a bank above the water fills (`Frost::shelter_c` counts them: forty
/// of the ninety-eight is wholly sheltered). A sheltered pond skins over on a
/// night the open lake does not.
pub const SHELTER_MAX_C: f32 = 1.8;

/// How far from a fire its warmth reaches, in blocks, and how many degrees
/// it takes off the cold *at the fire itself*: a campfire beside a pond keeps
/// the pond open for a few blocks round it ([`fire_warms_c`]).
pub const FIRE_REACH: i32 = 4;
pub const FIRE_C: f32 = 12.0;

/// How much of a fire a lit torch is: it is a flame, and not much of one.
pub const TORCH_SHARE: f32 = 0.25;

/// What a block adds to the heat of its surroundings, as a share of a fire's:
/// nought for everything that is not burning.
#[inline]
pub fn heat_of(id: BlockId) -> f32 {
    let kind = block_kind(id);
    if kind == crate::types::BLOCK_STANDING_TORCH_LIT {
        TORCH_SHARE
    } else if crate::types::lights_a_torch(kind) {
        1.0
    } else {
        0.0
    }
}

/// How many degrees a source of `heat` (see [`heat_of`]) `distance` blocks
/// away takes off the cold: all of [`FIRE_C`] at the fire and nothing at
/// [`FIRE_REACH`] and past it, in a straight line between so the edge of an
/// open patch is a slope and not a cliff.
#[inline]
pub fn fire_warms_c(heat: f32, distance: f32) -> f32 {
    if distance >= FIRE_REACH as f32 + 1.0 {
        return 0.0;
    }
    FIRE_C * heat * (1.0 - distance / (FIRE_REACH as f32 + 1.0)).max(0.0)
}

/// The greatest cold the biases can add, so a pass can refuse a cell that
/// would not freeze even with every one of them in its favour without
/// reading a block round it.
pub const MOST_COLD_C: f32 = PATCH_C + 1.5 + SHORE_MAX_C + SHELTER_MAX_C;

/// How much colder than it is a cell's ice is allowed to stay, in degrees:
/// ice thins only when it is thicker than the cold *and this much more* would
/// make it, so the thaw is a hair behind the freeze and a cell on the line stays
/// whichever it already was (`Frost`'s note on the strobing shore).
pub const THAW_MARGIN_C: f32 = 0.55;

#[cfg(test)]
#[path = "ice_tests.rs"]
mod tests;
