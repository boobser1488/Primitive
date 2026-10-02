//! **The third round of the ground cover**: high grass in uncut meadows, a
//! meadow you cannot see the ground through, a forest floor of its own wood's
//! litter and moss, five plants for the emptiest countries, and hop hanging
//! off the edges of the woods.
//!
//! ## What was wrong
//!
//! * "Сделай густую растительность, чтобы не было видно земли": half a
//!   meadow's columns held a tuft and the other half were bare turf, and the
//!   blades the mesher lays between them (`engine::meadow`) are a graphics
//!   step a phone has off.
//! * "Сделай нормальный лесной покров -- сейчас в лесу только трава": under a
//!   fir there was nothing but the turf and every fifth column a fern; under
//!   a birch the oak's brown leaves.
//! * "5 новых растений ... для каждого вида местности": the steppe, the
//!   desert, the stream and the tundra had a grass and a flower each.
//!
//! ## What grows now
//!
//! * **High grass** (`types::BLOCK_HIGH_GRASS`) in patches -- one patch of
//!   ground in three is the meadow nobody grazed, thick with it -- and a
//!   stalk here and there everywhere else the tuft grows.
//! * **A second roll for the tuft** in the green open country, so the share
//!   of turf with nothing on it falls from a half to under a fifth
//!   (`a_meadow_hides_its_ground`).
//! * **Litter by the wood overhead**: fir and pine needles under conifers,
//!   birch leaves under birch, the oak's under oak -- the litter's pictures
//!   were already drawn for every wood (`types::carries_wood`) and the floor
//!   was only ever laid in the oak's. And **moss cushions**
//!   (`BLOCK_FOREST_MOSS`), thickest in the taiga.
//! * **Wormwood** on the steppe, **camelthorn** in the desert, **horsetail**
//!   at the water's edge, **cloudberry** on the bog and the tundra, **hop** on
//!   the trunks at the edge of a wood.
//!
//! ## Only on a planet
//!
//! For `features::wild_plant`'s reason: an older world's new chunks come out
//! of the generator it was made with, to the block
//! (`the_planet_moves_no_older_worlds_ground_in_any_zone`). A world made now
//! is a planet (`Scale::Planet`); a landformed world made last week is an
//! older world and keeps its meadows as they grew. Every column is hashed
//! round the lap (`wrap_x`), so a meadow does not change at the seam where
//! the world closes on itself.
//!
//! ## Rejected
//!
//! * **A tuft on every turf.** The blades are there for that, and a world
//!   with a block on every column of every meadow pays for it in the save, in
//!   the stream and in every ray a player's pick is aimed down. Four in five
//!   is the ground hidden from standing height; the fifth is the blades'.
//! * **Litter as a tint on the turf under the crowns** -- right to look at,
//!   and nothing to pick up or burn, as `BLOCK_LEAF_LITTER` already argued.

use super::*;
use crate::types::{
    can_grow_on, in_wood, BLOCK_CAMELTHORN, BLOCK_CLOUDBERRY, BLOCK_FOREST_MOSS, BLOCK_HOP, BLOCK_HORSETAIL,
    BLOCK_LEAF_LITTER, BLOCK_WORMWOOD,
};

/// How many columns square a patch is: the uncut meadow's, and every third
/// round plant's.
const PATCH: i32 = 7;

/// One patch in this many is the meadow nobody grazed.
const UNCUT_SHARE: u32 = 3;

/// Inside an uncut patch, one column in this many is high grass...
const UNCUT_SPACING: u32 = 2;

/// ...and outside one, one in this many.
const STRAY_SPACING: u32 = 16;

/// The tuft's second roll in the green open country: one more column in this
/// many. With the first roll's one in two, two in three columns hold a tuft
/// before the high grass and the flowers take their share of the rest.
const SECOND_TUFT_SPACING: u32 = 3;

/// One cushion of moss per this many shaded columns of each wood.
fn moss_spacing(biome: Biome) -> Option<u32> {
    match biome {
        Biome::Taiga => Some(4),
        Biome::Swamp => Some(6),
        Biome::BirchForest => Some(9),
        Biome::Forest => Some(14),
        _ => None,
    }
}

/// One of `plant` per this many columns of `biome`, or `None` where it does
/// not grow. **The table is where each plant's message lives**:
///
/// * **wormwood** -- the dry steppe first, then the savanna's dry edge and a
///   dry hillside: where it stands, the ground is dry and the rats are near
///   (`vermin::repellent_slot`);
/// * **camelthorn** -- the desert, and the savanna's sand: the brushwood of
///   country with no tree in it;
/// * **horsetail** -- the wet edge of fresh water in every green country,
///   and the swamp's open ground: where it stands, a stream is near;
/// * **cloudberry** -- the bog first, then the tundra, then a taiga
///   clearing: the north's summer fruit, in the north alone.
fn third_spacing(plant: BlockId, biome: Biome, waterline: bool) -> Option<u32> {
    use Biome::*;
    match (plant, biome) {
        (BLOCK_WORMWOOD, Steppe) => Some(14),
        (BLOCK_WORMWOOD, Savanna) => Some(60),
        (BLOCK_WORMWOOD, Hills) => Some(110),
        (BLOCK_WORMWOOD, Plains) => Some(260),
        (BLOCK_CAMELTHORN, Desert) => Some(30),
        (BLOCK_CAMELTHORN, Savanna) => Some(70),
        (BLOCK_HORSETAIL, Plains | Forest | BirchForest | Hills | Taiga | Swamp | River) if waterline => Some(5),
        (BLOCK_HORSETAIL, Swamp) => Some(30),
        (BLOCK_HORSETAIL, River) => Some(18),
        (BLOCK_CLOUDBERRY, Bog) => Some(12),
        (BLOCK_CLOUDBERRY, Tundra) => Some(22),
        (BLOCK_CLOUDBERRY, Taiga) => Some(120),
        _ => None,
    }
}

/// **The canopy over a column**, if there is one: the lowest leaf within a
/// tall tree's height of the ground, of any living crown but a palm's --
/// `under_canopy`'s rule, answering which crown it found.
pub(super) fn canopy_over(blocks: &[BlockId], lx: i32, height: i32, lz: i32) -> Option<BlockId> {
    let top = (height + 28).min(CHUNK_SIZE_Y as i32 - 1);
    (height + 2..=top).find_map(|y| {
        let block = blocks[Chunk::index(lx as usize, y as usize, lz as usize)];
        (crate::types::is_canopy(block) && !crate::types::is_palm_crown(block)).then_some(block)
    })
}

/// The wood whose litter lies under a crown of `leaves`: its own, for the
/// woods that have a crown of their own, and the oak's for the oak-timbered
/// crowns (apple, maple), which drop broad brown leaves too.
fn litter_wood(leaves: BlockId) -> usize {
    crate::wood::WOODS.iter().position(|w| w.leaves == block_kind(leaves)).unwrap_or(0)
}

impl WorldGen {
    /// Whether this world grows the third round at all. See the module note.
    pub(super) fn grows_third_round(&self) -> bool {
        self.scale == Scale::Planet
    }

    /// **A third round plant for a column**, or `None`: the four of open
    /// country rolled in patches, as `wild_plant` rolls the second round, and
    /// the forest's moss under a crown.
    pub(super) fn third_plant(
        &self,
        biome: Biome,
        ground: BlockId,
        (gx, gz): (i32, i32),
        shaded: bool,
        waterline: bool,
    ) -> Option<BlockId> {
        if !self.grows_third_round() {
            return None;
        }
        let gx = self.wrap_x(gx);
        if shaded {
            let spacing = moss_spacing(biome)?;
            return (can_grow_on(BLOCK_FOREST_MOSS, ground)
                && hash2(gx, gz, self.seed.wrapping_add(0x3055_0000)).is_multiple_of(spacing))
            .then_some(BLOCK_FOREST_MOSS);
        }
        for (plant, salt) in [
            (BLOCK_HORSETAIL, 0x4057_0000u32),
            (BLOCK_CLOUDBERRY, 0xC10D_0000),
            (BLOCK_CAMELTHORN, 0xCA3E_0000),
            (BLOCK_WORMWOOD, 0x3033_0000),
        ] {
            let Some(spacing) = third_spacing(plant, biome, waterline) else { continue };
            if !can_grow_on(plant, ground) {
                continue;
            }
            let seed = self.seed.wrapping_add(salt);
            // In patches, `wild_plant`'s way: one patch in four holds the
            // plant, four times as thick, so a country's count is the same
            // and it stands in stands.
            let patch = hash2(gx.div_euclid(PATCH), gz.div_euclid(PATCH), seed ^ 0x7A7C_4000);
            if !patch.is_multiple_of(4) {
                continue;
            }
            if hash2(gx, gz, seed).is_multiple_of((spacing / 4).max(2)) {
                return Some(plant);
            }
        }
        None
    }

    /// **Whether a column grows high grass**: thick in an uncut patch of the
    /// green open country and a stalk here and there outside one. Never under
    /// a crown, where the tuft does not grow either.
    pub(super) fn grows_high_grass(&self, biome: Biome, (gx, gz): (i32, i32), shaded: bool) -> bool {
        if !self.grows_third_round() || shaded {
            return false;
        }
        if !matches!(biome, Biome::Plains | Biome::Hills | Biome::Forest | Biome::BirchForest | Biome::River | Biome::Swamp) {
            return false;
        }
        let gx = self.wrap_x(gx);
        let seed = self.seed.wrapping_add(0x4196_0000);
        let uncut = hash2(gx.div_euclid(PATCH), gz.div_euclid(PATCH), seed ^ 0x0C07).is_multiple_of(UNCUT_SHARE);
        let spacing = if uncut { UNCUT_SPACING } else { STRAY_SPACING };
        hash2(gx, gz, seed).is_multiple_of(spacing)
    }

    /// **The tuft's second roll**: one more column in three of the green open
    /// country holds a tuft. See the module note for why not every one.
    pub(super) fn grows_second_tuft(&self, biome: Biome, (gx, gz): (i32, i32), shaded: bool) -> bool {
        self.grows_third_round()
            && !shaded
            && matches!(biome, Biome::Plains | Biome::Hills | Biome::Forest | Biome::BirchForest | Biome::Swamp)
            && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x2DF7_0000)).is_multiple_of(SECOND_TUFT_SPACING)
    }

    /// **The litter under a crown of `crown`**: the wood's own -- needles
    /// under a fir and a pine, pale leaves under a birch -- one column in
    /// two, in every wood with a floor. `None` where the column rolls none.
    pub(super) fn litter_under(&self, biome: Biome, crown: BlockId, ground: BlockId, (gx, gz): (i32, i32)) -> Option<BlockId> {
        if !self.grows_third_round() || !biome.has_forest_floor() {
            return None;
        }
        let litter = in_wood(BLOCK_LEAF_LITTER, litter_wood(crown));
        (can_grow_on(litter, ground) && hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x001E_AF11)).is_multiple_of(2))
            .then_some(litter)
    }

    /// **A bine of hop hanging off the edge of a wood**: in a column beside a
    /// standing trunk, under the crown, with open sky three columns out on
    /// some side -- the edge, where a climber gets its light. Hung from the
    /// lowest leaf over the column down three to five cells, and never to
    /// the ground or through anything: every cell it takes was air.
    pub(super) fn hang_hop(&self, blocks: &mut [BlockId], (lx, height, lz): (i32, i32, i32), (gx, gz): (i32, i32), biome: Biome) {
        if !self.grows_third_round() || !matches!(biome, Biome::Forest | Biome::BirchForest | Biome::Swamp) {
            return;
        }
        let roll = hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x4090_0000));
        if !roll.is_multiple_of(5) {
            return;
        }
        let inside = |x: i32, z: i32| (0..CHUNK_SIZE_X as i32).contains(&x) && (0..CHUNK_SIZE_Z as i32).contains(&z);
        let beside_trunk = [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().any(|(dx, dz)| {
            let (x, z) = (lx + dx, lz + dz);
            inside(x, z)
                && is_trunk(blocks[Chunk::index(x as usize, (height + 2) as usize, z as usize)])
        });
        if !beside_trunk {
            return;
        }
        let at_the_edge = [(3, 0), (-3, 0), (0, 3), (0, -3)].into_iter().any(|(dx, dz)| {
            let (x, z) = (lx + dx, lz + dz);
            inside(x, z) && !under_canopy(blocks, x, height, z)
        });
        if !at_the_edge {
            return;
        }
        let Some(leaf_y) = (height + 3..(height + 28).min(CHUNK_SIZE_Y as i32 - 1)).find(|&y| {
            let block = blocks[Chunk::index(lx as usize, y as usize, lz as usize)];
            crate::types::is_canopy(block) && !crate::types::is_palm_crown(block)
        }) else {
            return;
        };
        let length = 3 + (roll >> 8) as i32 % 3;
        // Never down to the ground: a cell of air is left over the plants.
        let lowest = (leaf_y - length).max(height + 3);
        for y in (lowest..leaf_y).rev() {
            let index = Chunk::index(lx as usize, y as usize, lz as usize);
            if blocks[index] != BLOCK_AIR {
                break;
            }
            blocks[index] = BLOCK_HOP;
        }
    }
}
