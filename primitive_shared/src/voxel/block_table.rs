//! The game's answers to the engine's questions about a block, asked once
//! per id: the [`BlockTable`] the light reads instead of calling `types`'
//! predicates for every cell (`docs/engine/bad_engine_plan.md`, coupling a).
//!
//! **The predicates stay the authority.** `is_opaque`, `light_opacity` and
//! the rest are where every exception is written down and argued -- the
//! shut door, the step, the pot of earth, the lean-to's roof -- and they
//! are what the rest of the game keeps calling. This file only copies
//! their answers into rows, and the test beside it holds every one of the
//! 65,536 rows to them; a predicate changed without the table noticing is
//! a test that goes red, not a cave that lights differently.

use std::sync::OnceLock;

use bad_engine_core::{BlockFacts, BlockTable};

use crate::types::{
    block_kind, is_collidable, is_cutout, is_liquid, is_opaque, is_translucent, light_emission, light_opacity,
    BlockId, MAX_LIGHT,
};

/// The table, filled the first time anything asks.
pub fn block_table() -> &'static BlockTable {
    static TABLE: OnceLock<BlockTable> = OnceLock::new();
    TABLE.get_or_init(|| BlockTable::filled(facts_of))
}

/// One id's row, from the predicates.
pub fn facts_of(id: BlockId) -> BlockFacts {
    BlockFacts::default()
        .with_opacity(light_opacity(id))
        .with_emission(light_emission(id))
        .with_opaque(is_opaque(id))
        .with_cutout(is_cutout(id))
        .with_translucent(is_translucent(id))
        .with_liquid(is_liquid(id))
        .with_collidable(is_collidable(id))
        .with_holds_light(holds_light(id))
}

/// **Which blocks hold light**, and on which side they are shut: the light
/// engine's rule (`bad_engine_voxel::lighting`, where the three ways of
/// lighting the cell beside a slope's lip are weighed) applied to this
/// game's blocks. A block that stops all light but does not fill its cell
/// -- a bite, a lowered turf, a slab, a layer of snow, a step -- holds it.
/// `Some(side)` is the side it covers whole, as the index of the step out
/// of the cell through it in the light's order (+x, -x, +y, -y, +z, -z).
///
/// Not the shut door, which is a thin board the way a bite is a thin rock
/// but is a wall with a room on each side of it: see `types::light_opacity`
/// for why its cell is dark.
pub fn holds_light(id: BlockId) -> Option<u8> {
    if is_opaque(id) || light_opacity(id) < MAX_LIGHT {
        return None;
    }
    // The side the rock is pushed against is the one opposite the side it
    // was eaten from (`dig::bite_box`).
    if let Some((side, _)) = crate::dig::bite(id) {
        use crate::dig::Side;
        return Some(match side {
            Side::PosX => 1,
            Side::NegX => 0,
            Side::PosY => 3,
            Side::NegY => 2,
            Side::PosZ => 5,
            Side::NegZ => 4,
        });
    }
    if crate::types::is_partial(id) || crate::types::is_step(id) {
        // A slab, a layer and every shape of step stand on the whole floor
        // of their cell and nowhere cover a whole side
        // (`geometry::step_pose_boxes`: the tread is the lower half in all
        // of them).
        return Some(3);
    }
    None
}

/// **Rows for the kinds a mod has just added.** The table is usually
/// filled before any mod is loaded -- in a test binary, one scenario loads
/// a mod after dozens of others have lit worlds -- and until a mod claims
/// a kind the game answers for it as the unknown block. Every id of each
/// kind (all the values its variant bits take) is asked again.
///
/// Called by the loader after a mod's content has run, on the host's side
/// of the boundary, because the mod's own code writes into its own copy of
/// this crate's statics and only the block rows are shared with the host.
pub fn refresh(kinds: &[BlockId]) {
    let table = block_table();
    for id in 0..=BlockId::MAX {
        if kinds.contains(&block_kind(id)) {
            table.amend(id, facts_of(id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The table is the predicates, for every id.** What the light used
    /// to ask the predicates cell by cell it now reads from the table, so
    /// the world lights byte for byte as it did exactly when every row
    /// agrees. Ids a mod could claim are left to the mod test below: a
    /// test elsewhere in this binary may be adding one while this runs.
    #[test]
    fn the_block_table_agrees_with_the_predicates_it_replaces_for_every_id() {
        let table = block_table();
        let mut wrong = Vec::new();
        for id in 0..=BlockId::MAX {
            if crate::rustmod::MOD_KINDS.contains(&block_kind(id)) {
                continue;
            }
            let row = table.get(id);
            let checks = [
                ("opacity", row.opacity() == light_opacity(id)),
                ("emission", row.emission() == light_emission(id)),
                ("opaque", row.is_opaque() == is_opaque(id)),
                ("cutout", row.is_cutout() == is_cutout(id)),
                ("translucent", row.is_translucent() == is_translucent(id)),
                ("liquid", row.is_liquid() == is_liquid(id)),
                ("collidable", row.is_collidable() == is_collidable(id)),
                ("holds light", row.holds_light() == holds_light(id)),
            ];
            for (what, same) in checks {
                if !same {
                    wrong.push(format!("{id} ({}): {what}", crate::types::block_name(id)));
                }
            }
        }
        assert!(wrong.is_empty(), "{} rows disagree, the first: {:?}", wrong.len(), &wrong[..wrong.len().min(20)]);
    }

    /// The light's own constants and the game's are one number.
    #[test]
    fn the_engine_and_the_game_agree_on_the_brightest_light() {
        assert_eq!(MAX_LIGHT, bad_engine_core::MAX_LIGHT);
    }
}
