//! **"Всё летает"**: what the generator grows, hangs and lays, held to what
//! holds it up -- across every biome a player walks, in a world drawn the way
//! a world is drawn now.
//!
//! The owner's screenshots showed flying hives, flowers on the wrong blocks,
//! plants in the air and a tree standing on a fence. Every one of those is a
//! rule the world already has (`types::needs_support`, `types::support_at`,
//! `types::can_grow_on`, `types::hive_side`) broken by a pass that ran after
//! the one that obeyed it; so this asks the finished chunk, not the pass.
//!
//! Each sample is a chunk with its eight neighbours, so a crown that leans in
//! from the next chunk is judged with the tree it belongs to.

use super::*;
use crate::types::{
    block_kind, block_name, can_grow_on, is_branch, is_canopy, is_cross, is_flat, needs_support, support_at, BlockId,
    BLOCK_AIR, BLOCK_WILD_HIVE,
};

/// A chunk and its eight neighbours, read by world coordinates.
pub(super) struct Patch {
    pub(super) centre: ChunkPos,
    chunks: Vec<Chunk>,
}

impl Patch {
    fn around(gen: &WorldGen, centre: ChunkPos) -> Patch {
        Patch::made(centre, |pos| gen.generate_chunk(pos))
    }

    /// The same, out of any generator: the test world's as well.
    pub(super) fn made(centre: ChunkPos, make: impl Fn(ChunkPos) -> Chunk) -> Patch {
        let chunks = (-1..=1)
            .flat_map(|dz| (-1..=1).map(move |dx| ChunkPos::new(centre.x + dx, centre.z + dz)))
            .map(make)
            .collect();
        Patch { centre, chunks }
    }

    /// The block at a world cell, air off the patch.
    pub(super) fn get(&self, gx: i32, y: i32, gz: i32) -> BlockId {
        if !(0..CHUNK_SIZE_Y as i32).contains(&y) {
            return BLOCK_AIR;
        }
        let pos = ChunkPos::new(gx.div_euclid(CHUNK_SIZE_X as i32), gz.div_euclid(CHUNK_SIZE_Z as i32));
        self.chunks.iter().find(|c| c.pos == pos).map_or(BLOCK_AIR, |c| {
            c.get(gx.rem_euclid(CHUNK_SIZE_X as i32) as usize, y as usize, gz.rem_euclid(CHUNK_SIZE_Z as i32) as usize)
        })
    }

    fn middle(&self) -> &Chunk {
        self.chunks.iter().find(|c| c.pos == self.centre).expect("the middle chunk")
    }
}

/// Up to `want` chunk positions whose middle is in `wanted`, along the
/// climate transect `tests::chunks_in` walks -- the positions, so each can be
/// made with its neighbours.
fn places(gen: &WorldGen, wanted: Biome, want: usize) -> Vec<ChunkPos> {
    let mut out = Vec::new();
    for cz in (-360..360).step_by(4) {
        for cx in (-160..160).step_by(5) {
            let (gx, gz) = (cx * CHUNK_SIZE_X as i32 + 8, cz * CHUNK_SIZE_Z as i32 + 8);
            if gen.biome_at(gx, gz) == wanted {
                out.push(ChunkPos::new(cx, cz));
                if out.len() == want {
                    return out;
                }
            }
        }
    }
    out
}

/// What a trunk's foot must never stand on: what a ruin or a camp is built
/// of. "Дерево на заборе."
fn is_built(block: BlockId) -> bool {
    use crate::types::*;
    crate::wood::is_planks(block)
        || matches!(block_kind(block), BLOCK_COBBLESTONE | BLOCK_STRIPPED_LOG | BLOCK_BUSH_LEAVES | BLOCK_BRICKS | BLOCK_CHEST)
}

/// Whether the log at a cell is the foot of a tree: the logs over it run up
/// into leaves.
fn is_tree(patch: &Patch, (gx, y, gz): (i32, i32, i32)) -> bool {
    let mut top = y;
    while top < y + 20 && holds_leaves(patch.get(gx, top + 1, gz)) {
        top += 1;
    }
    [(0, 1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)]
        .into_iter()
        .any(|(dx, dy, dz)| is_canopy(patch.get(gx + dx, top + dy, gz + dz)))
}

/// Is this wood that a crown can hang from?
fn holds_leaves(block: BlockId) -> bool {
    is_trunk(block) || is_branch(block) || block_kind(block) == crate::types::BLOCK_PALM_TRUNK
}

/// The cells of the middle chunk whose crown reaches no wood within a tree's
/// reach, through other leaves.
fn floating_leaves(patch: &Patch) -> Vec<(i32, i32, i32)> {
    use std::collections::{HashMap, VecDeque};
    let (ox, oz) = ((patch.centre.x - 1) * CHUNK_SIZE_X as i32, (patch.centre.z - 1) * CHUNK_SIZE_Z as i32);
    let side = 3 * CHUNK_SIZE_X as i32;
    let mut reached: HashMap<(i32, i32, i32), u8> = HashMap::new();
    let mut queue = VecDeque::new();
    for gx in ox..ox + side {
        for gz in oz..oz + side {
            for y in 1..CHUNK_SIZE_Y as i32 {
                // Wood, and a leaf set on solid ground: a hedge, a bush, a
                // block somebody set down -- held by what it stands on.
                let block = patch.get(gx, y, gz);
                let grounded = is_canopy(block) && crate::types::has_full_top(patch.get(gx, y - 1, gz));
                if holds_leaves(block) || grounded {
                    reached.insert((gx, y, gz), 0);
                    queue.push_back((gx, y, gz));
                }
            }
        }
    }
    // How far into a crown a leaf can be from the wood it hangs on: a big
    // oak's crown, and an old tree's, stand out further than any tree here.
    const REACH: u8 = 8;
    while let Some((x, y, z)) = queue.pop_front() {
        let d = reached[&(x, y, z)];
        if d >= REACH {
            continue;
        }
        // **Through edges and corners as well as faces**: a saxaul's crown
        // and a palm's are drawn airy on purpose, leaf beside leaf on the
        // diagonal, and a crown that touches at a corner is one crown to
        // the eye.
        for (dx, dy, dz) in (-1..=1).flat_map(|dx| (-1..=1).flat_map(move |dy| (-1..=1).map(move |dz| (dx, dy, dz)))) {
            let next = (x + dx, y + dy, z + dz);
            if reached.contains_key(&next) || !is_canopy(patch.get(next.0, next.1, next.2)) {
                continue;
            }
            reached.insert(next, d + 1);
            queue.push_back(next);
        }
    }
    let middle = patch.middle();
    let (mx, mz) = (patch.centre.x * CHUNK_SIZE_X as i32, patch.centre.z * CHUNK_SIZE_Z as i32);
    let mut floating = Vec::new();
    for y in 1..CHUNK_SIZE_Y {
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                let at = (mx + x as i32, y as i32, mz + z as i32);
                if is_canopy(middle.get(x, y, z)) && !reached.contains_key(&at) {
                    floating.push(at);
                }
            }
        }
    }
    floating
}

/// A planet world for a biome, in the zone `tests::world_for` lays it in: the
/// third round grows on planets only (`flora`).
fn planet_for(seed: u32, biome: Biome) -> WorldGen {
    let zone = match biome {
        Biome::Savanna => Zone::Tropics,
        Biome::Desert => Zone::DryBelt,
        Biome::Taiga | Biome::Tundra | Biome::Bog | Biome::SnowyPeaks => Zone::North,
        _ => Zone::Temperate,
    };
    WorldGen::with_scale(seed, Preset::Normal, zone, Scale::Planet)
}

/// Everything wrong with one sample, as lines a person can read.
pub(super) fn faults(patch: &Patch) -> Vec<String> {
    let mut faults = Vec::new();
    let middle = patch.middle();
    let (mx, mz) = (patch.centre.x * CHUNK_SIZE_X as i32, patch.centre.z * CHUNK_SIZE_Z as i32);
    for y in 1..CHUNK_SIZE_Y as i32 - 1 {
        for z in 0..CHUNK_SIZE_Z as i32 {
            for x in 0..CHUNK_SIZE_X as i32 {
                let block = middle.get(x as usize, y as usize, z as usize);
                if block == BLOCK_AIR {
                    continue;
                }
                let (gx, gz) = (mx + x, mz + z);
                // Held up by what `support_at` names, and that is a thing
                // `can_grow_on` says can hold it: a tuft on turf, moss under
                // a crown, a bracket on bark.
                if needs_support(block) {
                    let (sx, sy, sz) = support_at(block);
                    let holder = patch.get(gx + sx, y + sy, gz + sz);
                    if !can_grow_on(block, holder) {
                        faults.push(format!(
                            "{} at ({gx},{y},{gz}) is held by {}",
                            block_name(block),
                            block_name(holder)
                        ));
                    }
                }
                // A plant's cell is the plant's: nothing grows in the cell of
                // a plant but the plant -- a cross or a flat thing standing on
                // another cross is a plant growing out of a plant, unless the
                // rules above said the one holds the other.
                if (is_cross(block) || is_flat(block)) && needs_support(block) {
                    let under = patch.get(gx, y - 1, gz);
                    if is_cross(under) && support_at(block) == (0, -1, 0) && !can_grow_on(block, under) {
                        faults.push(format!("{} at ({gx},{y},{gz}) grows out of {}", block_name(block), block_name(under)));
                    }
                }
                // A hive is stuck to the trunk it names, and to nothing else.
                if block_kind(block) == BLOCK_WILD_HIVE {
                    let (dx, dz) = crate::types::hive_side(block).step();
                    let bark = patch.get(gx + dx, y, gz + dz);
                    if !is_trunk(bark) {
                        faults.push(format!("a hive at ({gx},{y},{gz}) hangs on {}", block_name(bark)));
                    }
                }
                // A tree's trunk stands on the ground, never on what was
                // built. A tree is a run of logs with a crown at its top: a
                // log in a wall is a wall, and stands on what walls do.
                if crate::wood::is_log(block) && !holds_leaves(patch.get(gx, y - 1, gz)) && is_tree(patch, (gx, y, gz)) {
                    let foot = patch.get(gx, y - 1, gz);
                    if is_built(foot) {
                        faults.push(format!("a {} at ({gx},{y},{gz}) stands on {}", block_name(block), block_name(foot)));
                    }
                }
            }
        }
    }
    for (gx, y, gz) in floating_leaves(patch) {
        faults.push(format!("{} at ({gx},{y},{gz}) reaches no wood", block_name(patch.get(gx, y, gz))));
    }
    faults
}

/// **Nothing the generator grows, hangs or lays floats, stands on what cannot
/// hold it, or stands on what was built**, in a chunk of every biome a player
/// walks on a planet, which is what a world made now is (`Scale::Planet`),
/// each judged with its neighbours -- and in one more of the five biomes most
/// of a world is, drawn by the landforms. One of each and not more: each
/// sample is nine chunks made, and the test was a quarter of an hour of the
/// suite at two.
#[test]
fn nothing_the_generator_grows_or_hangs_floats_or_stands_on_what_cannot_hold_it() {
    use Biome::*;
    let mut seen = 0;
    let mut all = Vec::new();
    for biome in [Plains, Forest, BirchForest, Taiga, Swamp, Bog, Tundra, Steppe, Savanna, Desert, Hills, River, Mountains, Beach, DeadForest] {
        let gen = super::tests::world_for(4242, biome);
        let planet = planet_for(4242, biome);
        let on_the_landforms = matches!(biome, Plains | Forest | Taiga | Steppe | Desert);
        for (gen, want, label) in [(&planet, 1, "planet"), (&gen, usize::from(on_the_landforms), "landforms")] {
            if want == 0 {
                continue;
            }
            for centre in places(gen, biome, want) {
                let patch = Patch::around(gen, centre);
                seen += 1;
                for fault in faults(&patch) {
                    all.push(format!("{label} {}: {fault}", biome.name()));
                }
            }
        }
    }
    assert!(seen >= 15, "only {seen} samples found");
    assert!(all.is_empty(), "{} faults, the first of them:\n{}", all.len(), all.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
}

/// **...and nothing in the test world either**, which is where a player
/// tries every mechanic first and where the owner's screenshots of flying
/// hives and a tree on a fence came from. Every plot, each with its
/// neighbours.
#[test]
fn nothing_the_test_world_lays_floats_or_stands_on_what_cannot_hold_it() {
    let mut all = Vec::new();
    for cz in -4..=4 {
        for cx in -5..=5 {
            let patch = Patch::made(ChunkPos::new(cx, cz), crate::showcase::generate_chunk);
            for fault in faults(&patch) {
                all.push(format!("plot ({cx},{cz}): {fault}"));
            }
        }
    }
    assert!(all.is_empty(), "{} faults, the first of them:\n{}", all.len(), all.iter().take(80).cloned().collect::<Vec<_>>().join("\n"));
}

/// **The ground of a meadow is hidden**: of the turf a player can see the top
/// of, under a fifth is bare -- where it was half before the third round
/// (`flora::grows_second_tuft`, `grows_high_grass`).
#[test]
fn a_meadow_hides_its_ground() {
    let gen = planet_for(4242, Biome::Plains);
    let (mut bare, mut open) = (0usize, 0usize);
    for chunk in super::tests::chunks_in(&gen, Biome::Plains, 6) {
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                let Some(y) = (1..CHUNK_SIZE_Y - 1).rev().find(|&y| block_kind(chunk.get(x, y, z)) == crate::types::BLOCK_GRASS)
                else {
                    continue;
                };
                let over = chunk.get(x, y + 1, z);
                if over == BLOCK_AIR {
                    bare += 1;
                    open += 1;
                } else if is_cross(over) || is_flat(over) {
                    open += 1;
                }
            }
        }
    }
    assert!(open > 500, "only {open} columns of open turf");
    let share = bare as f64 / open as f64;
    assert!(share < 0.2, "{:.0}% of a meadow's turf is bare", share * 100.0);
}

/// **A conifer's floor is its needles and a birch's its pale leaves**: the
/// litter under a crown is the litter of that crown's wood.
#[test]
fn the_litter_under_a_crown_is_that_woods_own() {
    use crate::types::{furniture_wood, BLOCK_LEAF_LITTER};
    let mut checked = 0;
    for biome in [Biome::Taiga, Biome::BirchForest, Biome::Forest] {
        let gen = planet_for(4242, biome);
        for chunk in super::tests::chunks_in(&gen, biome, 3) {
            let blocks = &chunk.blocks;
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    for y in 1..CHUNK_SIZE_Y - 30 {
                        let litter = chunk.get(x, y, z);
                        if block_kind(litter) != BLOCK_LEAF_LITTER {
                            continue;
                        }
                        let Some(crown) = flora::canopy_over(blocks, x as i32, y as i32 - 1, z as i32) else { continue };
                        let wood = crate::wood::WOODS.iter().position(|w| w.leaves == block_kind(crown)).unwrap_or(0);
                        assert_eq!(
                            furniture_wood(litter),
                            wood,
                            "{} under {} in a {}",
                            block_name(litter),
                            block_name(crown),
                            biome.name()
                        );
                        checked += 1;
                    }
                }
            }
        }
    }
    assert!(checked > 100, "only {checked} cells of litter under a crown");
}

/// **Each of the five new plants grows in its own country** and hop hangs on
/// the woods' trunks.
#[test]
fn each_plant_of_the_third_round_grows_in_its_own_country() {
    use crate::types::{BLOCK_CAMELTHORN, BLOCK_CLOUDBERRY, BLOCK_FOREST_MOSS, BLOCK_HIGH_GRASS, BLOCK_HOP, BLOCK_WORMWOOD};
    for (plant, biome) in [
        (BLOCK_WORMWOOD, Biome::Steppe),
        (BLOCK_CAMELTHORN, Biome::Desert),
        (BLOCK_CLOUDBERRY, Biome::Bog),
        (BLOCK_FOREST_MOSS, Biome::Taiga),
        (BLOCK_HIGH_GRASS, Biome::Plains),
        (BLOCK_HOP, Biome::Forest),
    ] {
        let gen = planet_for(4242, biome);
        let count: usize = super::tests::chunks_in(&gen, biome, 12).iter().map(|c| super::tests::count_of(c, plant)).sum();
        assert!(count > 0, "twelve chunks of {} and not one {}", biome.name(), block_name(plant));
    }
}

/// **Litter lies on bare ground under a crown, and on nothing else.** One
/// decoration a cell, and fallen leaves are a decoration of the ground: the
/// cell under a litter is ground with a level top it rests on -- turf, or a
/// turf lip of a lipped slope (`types::coating_rests_at`) -- and no plant
/// stands under or over it. Written beside the fix for "опад на траве --
/// баг рендера", which turned out to be the drawing of the turf under it
/// (`ground::turf_may_wrap`) and not the placing; this holds the placing to
/// what was assumed while looking.
#[test]
fn litter_lies_on_bare_ground_and_never_with_a_plant() {
    use crate::types::{coating_rests_at, BLOCK_LEAF_LITTER};
    let mut all = Vec::new();
    let mut checked = 0;
    for biome in [Biome::Taiga, Biome::BirchForest, Biome::Forest, Biome::Swamp] {
        let gen = planet_for(4242, biome);
        for centre in places(&gen, biome, 2) {
            let patch = Patch::around(&gen, centre);
            let middle = patch.middle();
            let (mx, mz) = (centre.x * CHUNK_SIZE_X as i32, centre.z * CHUNK_SIZE_Z as i32);
            for y in 1..CHUNK_SIZE_Y as i32 - 1 {
                for z in 0..CHUNK_SIZE_Z as i32 {
                    for x in 0..CHUNK_SIZE_X as i32 {
                        let litter = middle.get(x as usize, y as usize, z as usize);
                        if block_kind(litter) != BLOCK_LEAF_LITTER {
                            continue;
                        }
                        checked += 1;
                        let (gx, gz) = (mx + x, mz + z);
                        let (under, over) = (patch.get(gx, y - 1, gz), patch.get(gx, y + 1, gz));
                        if coating_rests_at(under).is_none() || !can_grow_on(litter, under) || is_cross(under) || is_flat(under) {
                            all.push(format!("{} at ({gx},{y},{gz}) lies on {} ({under:#x})", block_name(litter), block_name(under)));
                        }
                        if is_cross(over) || is_flat(over) {
                            all.push(format!("{} at ({gx},{y},{gz}) has {} over it", block_name(litter), block_name(over)));
                        }
                    }
                }
            }
        }
    }
    assert!(checked > 100, "only {checked} cells of litter");
    assert!(all.is_empty(), "{} faults of {checked} litter, the first of them:\n{}", all.len(), all.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
}
