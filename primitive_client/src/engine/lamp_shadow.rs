//! What each of this game's blocks is to a fire's light and the sun's walk,
//! and the volume gathered with it.
//!
//! **The volume, the walk and the uniform are Bad Engine's** since step
//! 8b-2c-ii (`bad_engine_render::lamp_shadow`, re-exported here whole). It
//! asks a classifier what a cell does to the light; the answers are this
//! game's blocks and its plant-shadows row, and they are here: [`stopping`],
//! `is_part_of_a_block`, [`is_wildfire_flame`] -- and [`gather`] and
//! [`gather_for`], which hand them to the engine's `Volume::gather_with` the
//! way `Volume::gather` and `gather_for` used to call them.

pub use bad_engine_render::lamp_shadow::*;

use primitive_shared::types::{branch_width, is_leafy, is_opaque, light_emission, BlockId};

use crate::engine::shadow::PlantShadows;
// What the tests read through `super::*` that the engine's module imports
// privately.
#[cfg(test)]
use glam::Vec3;
#[cfg(test)]
use primitive_shared::types::BLOCK_AIR;

/// Reads the blocks of the volume whose lowest corner is `min`, with the
/// plants at their default: the tests and the tools, which have no settings.
/// The game asks [`gather_for`].
#[cfg(test)]
pub fn gather(min: [i32; 3], column: impl FnMut(i32, i32, i32, &mut [BlockId])) -> Volume {
    gather_for(min, PlantShadows::default(), column)
}

/// The volume whose lowest corner is `min`, with the plants cast the way
/// `plants` says -- the engine's `Volume::gather_with` over this game's
/// blocks.
///
/// **A wildfire's flames light but do not cast** ([`is_wildfire_flame`]).
pub fn gather_for(min: [i32; 3], plants: PlantShadows, column: impl FnMut(i32, i32, i32, &mut [BlockId])) -> Volume {
    Volume::gather_with(
        min,
        |block| {
            let level = light_emission(block);
            (stopping(block, plants), if is_wildfire_flame(block) { 0 } else { level })
        },
        column,
    )
}

/// What a cell does to the light: see [`STOPS_ALL`], [`STOPS_SUN`] and
/// [`ASKS_THE_MAP`] -- the plants the way the player asked
/// (`shadow::PlantShadows`), so the walk and the map agree about them: a crown
/// turned off is air to both, and a tuft turned on is handed to the map, which
/// has its blades.
pub fn stopping(block: BlockId, plants: PlantShadows) -> u8 {
    use primitive_shared::types::{is_cross, is_flat};
    if is_opaque(block) {
        STOPS_ALL
    } else if branch_width(block).is_some_and(|width| width >= 8) {
        STOPS_SUN
    } else if is_leafy(block) {
        if plants.crowns_cast() {
            STOPS_SUN
        } else {
            0
        }
    } else if crate::engine::mesh::drawn_as_model(block) && (plants.sprites_cast() || !(is_cross(block) || is_flat(block))) {
        // A sprite is left out unless the player asked for plants' shadows:
        // it is not in the map's picture otherwise, and asking the map about
        // it would be a lookup for nothing on every blade of a meadow.
        ASKS_THE_MAP
    } else if is_part_of_a_block(block) {
        ASKS_THE_MAP
    } else {
        0
    }
}

/// A block drawn in the solid pass that does not fill its cell: a slab, a
/// turf lip, a floor dug down, a wall part way up, a step, a hearth half a
/// cell high. **Not opaque** (`types::is_opaque` says why each of them
/// must not be), so the walk took every one of them for air.
///
/// **The bug it is for**: at the Hard step a roof of slabs threw no shadow at
/// all within the thirty-two blocks round the player -- the posts under it
/// did, the roof did not -- and the Soft step, which asks the map everywhere,
/// drew the same roof's shadow on the same ground
/// (`what_layers_plants_and_caves_cast`, `slab_roof`). The lips the generator
/// lays along every slope and a bitten wall were the same air to the walk. The map has all of them: they are solid
/// geometry, drawn by the solid caster. So the walk hands a ray that meets
/// one to the map, as it does a model's cell -- rather than stopping it
/// (`STOPS_SUN`), which would cast a whole cell for a slab half a cell deep,
/// the thing `ASKS_THE_MAP` was written to avoid.
///
/// Liquids are not here: water lets the light through, and the map does not
/// draw it.
fn is_part_of_a_block(block: BlockId) -> bool {
    use primitive_shared::types::{collision_depth, is_cross, is_flat, is_liquid, is_partial, is_step};
    !is_liquid(block)
        && !is_cross(block)
        && !is_flat(block)
        && (is_partial(block) || primitive_shared::dig::is_part(block) || is_step(block) || collision_depth(block).is_some())
}

/// **Whether a block is a wildfire's flame** -- a burning crown, a burning
/// tuft or turf, a burning trunk or wall -- rather than a fire somebody lit
/// and keeps: a hearth, a kiln, a torch.
///
/// A wildfire's flames still light the world through the flood fill; they
/// are only left out of the fires that throw a shadow. "fps 90 → 60 → 45 →
/// 20 and back": a wood alight is hundreds of burning cells inside the
/// volume (a crown alone is eighty), so every frame of it filled all
/// [`MAX_LAMPS`] slots, and the shader marched sixteen rays -- four each at
/// the Soft step -- through every lit fragment on the screen, the cost
/// [`FireShadows`] tabulates for a worst-case camp, for as long as the wood
/// burned. Measured on the `night` world, a GTX 1050 Ti, 1600x900, standing
/// over four lightning strikes in a dry wood: the GPU's frame went from 5.8
/// to 10.3 ms as the fire spread, the solid and cut-out passes carrying all
/// of it (78-89 fps); with the flames left out the same fire holds it at
/// 6.0-6.5 ms (125-137 fps). And nothing was bought by it: a blaze lights from every side at
/// once, and the pillar-shadows of one flame are washed out by the next.
///
/// Rejected: **casting only the nearest few once the volume is crowded.**
/// Which fires are nearest changes with every cell that catches or goes out,
/// so the shadows would jump from one flame to another across the floor
/// several times a second -- a flicker paid for at full price. And a hearth
/// in a burning village would lose its shadow to a burning roof beside it.
pub fn is_wildfire_flame(block: BlockId) -> bool {
    use primitive_shared::types::{
        block_kind, BLOCK_BURNING_GRASS, BLOCK_BURNING_LEAVES, BLOCK_BURNING_LOG, BLOCK_BURNING_PLANKS,
    };
    matches!(
        block_kind(block),
        BLOCK_BURNING_LEAVES | BLOCK_BURNING_GRASS | BLOCK_BURNING_LOG | BLOCK_BURNING_PLANKS
    )
}

#[cfg(test)]
#[path = "lamp_shadow_tests.rs"]
mod tests;
