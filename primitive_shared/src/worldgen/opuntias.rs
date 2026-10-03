//! **Prickly pear trees on the sand** (`opuntia`, "the tree"): the young ones
//! and the grown, and now and then an old giant, in the desert and thinly on
//! the dry savanna. The shrubs -- a clump of pads straight on the sand -- are
//! ground cover, laid with the rest of it (`place_ground_cover`); the trees
//! are trees, and are laid as trees are: every root within a tree's reach of
//! the chunk is rolled, so a crown that overhangs the border is drawn by both
//! chunks the same, and a tree is the same tree whichever chunk is made first.
//!
//! **A pass of its own, in a file of its own**, rather than an arm of
//! `place_trees`: that pass is keyed by the biome's one tree (the desert's is
//! the saxaul), and a prickly pear grows beside a saxaul rather than instead
//! of it -- a second roll on its own salt, at its own spacing. It also keeps
//! the change to the generator in one place, where it touches nothing the
//! ground, the water or the other trees are made by.

use super::{hash2, planet, put_block, Biome, ColumnCache, WorldGen};
use crate::types::{is_branch, BLOCK_SAND, BLOCK_SANDY_SOIL, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z};

/// How far round a chunk roots are rolled, in columns: enough that the
/// clearance between two trees (`CLEARANCE`) is judged by every chunk alike.
/// A tree's own cells are one column -- its crown is drawn, not laid
/// (`opuntia::crown_pieces`).
const REACH: i32 = 2;

/// How tall the tallest shape stands over its ground: a giant's four pieces,
/// its crown's clump and the crown drawn over it, with a cell to spare.
const TALLEST: i32 = 10;

/// One prickly pear tree per this many columns, or `None` where none grows.
///
/// **Rarer than the shrubs** (`Biome::cactus_spacing`, 55 and 160): a tree
/// is what a shrub becomes over years, and a desert where every second plant
/// was a tree would have no young ones. On the savanna, rarer again: the
/// grass is the savanna's, and a tree of pads in it is a find.
fn spacing(biome: Biome) -> Option<u32> {
    match biome {
        Biome::Desert => Some(140),
        Biome::Savanna => Some(420),
        _ => None,
    }
}

/// One tree in this many is an old giant, in the desert only.
///
/// **A landmark, so rare**: a few hundred columns apart, a thing to steer by
/// across the dunes. Not on the savanna, where the baobab is the landmark
/// and two would be neither.
const GIANT_ONE_IN: u32 = 9;

/// How far apart two prickly pear trees' roots must be: a giant's crown is
/// drawn over two cells either side of its trunk (`opuntia::CROWN_SIDE`), and
/// two crowns through each other would be two trees in one.
const CLEARANCE: i32 = 7;

impl WorldGen {
    /// The roll a column's prickly pear tree is decided by, on its own salt.
    fn opuntia_roll(&self, gx: i32, gz: i32) -> u32 {
        hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x000B_071A))
    }

    /// Every prickly pear tree rooted within [`REACH`] of this chunk, the
    /// part of it inside the chunk written. See the module note.
    pub(super) fn place_opuntias(&self, blocks: &mut [crate::types::BlockId], origin_x: i32, origin_z: i32, columns: &ColumnCache) {
        for lz in -REACH..CHUNK_SIZE_Z as i32 + REACH {
            for lx in -REACH..CHUNK_SIZE_X as i32 + REACH {
                let (gx, gz) = (origin_x + lx, origin_z + lz);
                let column = columns.at(lx, lz);
                let Some(spacing) = spacing(column.biome) else { continue };
                let roll = self.opuntia_roll(gx, gz);
                if !roll.is_multiple_of(spacing) {
                    continue;
                }
                // **One tree to a patch**: a root with a rolled neighbour
                // nearer than two trees' reach and a lower roll gives way, so
                // no two crowns are drawn through each other. Asked of the
                // rolls alone -- every chunk that can see either root reaches
                // the same verdict.
                let crowded = (-CLEARANCE..=CLEARANCE).any(|dz| {
                    (-CLEARANCE..=CLEARANCE).any(|dx| {
                        let other = self.opuntia_roll(gx + dx, gz + dz);
                        (dx, dz) != (0, 0) && other.is_multiple_of(spacing) && other < roll
                    })
                });
                if crowded {
                    continue;
                }
                // Not in a sand sea, which roots nothing (`planet::SAND_BARE`).
                if column.biome == Biome::Desert && self.sand_sea(gx, gz) > planet::SAND_BARE {
                    continue;
                }
                let ground = column.height;
                // The ground a shrub roots in, and nothing else: no tree on a
                // rock face, under a lake or over a cave's mouth.
                let soil = matches!(crate::ground::as_common(column.surface.top), BLOCK_SAND | BLOCK_SANDY_SOIL);
                if !soil || ground < column.water || ground + TALLEST >= CHUNK_SIZE_Y as i32 {
                    continue;
                }
                if self.is_cave(gx, ground, gz) || self.ruin_claims(gx, gz) {
                    continue;
                }
                // **Mostly young**: two in five a lifted shrub or a short
                // stem, one in five a thicker one, two in five grown --
                // and in the desert, one grown tree in nine an old giant.
                let age = (roll / spacing) % 5;
                let stage = match age {
                    0 => 0,
                    1 => 1,
                    2 => 2,
                    _ if column.biome == Biome::Desert && (roll / spacing / 5).is_multiple_of(GIANT_ONE_IN) => {
                        crate::opuntia::GIANT
                    }
                    _ => 3,
                };
                // The young tree's roll, not the generator's: the server
                // grows a young one by working its shape out again from the
                // root's position alone (`young_tree_variant`).
                let variant = super::young_tree_variant(gx, gz);
                let rise = |dx: i32, dz: i32| columns.at(lx + dx, lz + dz).height - ground;
                let Some(cells) = crate::opuntia::tree_cells(stage, variant, rise) else { continue };
                for ((dx, dy, dz), id) in cells {
                    // Wood overwrites and pads fill air, as every tree does.
                    put_block(blocks, lx + dx, ground + dy, lz + dz, id, is_branch(id));
                }
            }
        }
    }
}
