use super::*;
use std::collections::HashMap;

/// **A pond is not a coin.**
///
/// The shape was `d2 <= radius * radius`, which is a compass circle,
/// and a player looking at a valley with three of them in it said so
/// in as many words. Nothing else in this generator is a circle --
/// coasts come off a warped field, rivers wander -- and this was the
/// one body of water drawn with a pair of dividers.
///
/// Measured the way an eye judges it: walk out from the middle along
/// sixteen headings and see how far the water goes each way. A
/// circle answers the same number sixteen times; a shore does not.
#[test]
fn a_lake_has_a_shore_rather_than_a_circumference() {
    let gen = WorldGen::new(1337);
    let lakes = lakes_in(&gen, 6);
    assert!(!lakes.is_empty(), "no lakes to look at");
    let mut ragged = 0usize;
    for lake in &lakes {
        let mut reaches = Vec::new();
        for step in 0..16 {
            let angle = step as f64 / 16.0 * std::f64::consts::TAU;
            let (sx, sz) = (angle.cos(), angle.sin());
            let mut last = 0.0f64;
            for out in 1..=(gen.pond_radii().end() + 4) {
                let gx = lake.centre_x + (sx * out as f64).round() as i32;
                let gz = lake.centre_z + (sz * out as f64).round() as i32;
                if gen.water_level_at(gx, gz) == lake.water {
                    last = out as f64;
                }
            }
            reaches.push(last);
        }
        let widest = reaches.iter().cloned().fold(f64::MIN, f64::max);
        let narrowest = reaches.iter().cloned().fold(f64::MAX, f64::min);
        ragged += (widest - narrowest >= 2.0) as usize;
    }
    // Not every one: a small lake in a tight bowl can come out
    // nearly round, and that is a lake rather than a fault. Most of
    // them have to be shaped, which is the claim.
    assert!(
        ragged * 2 >= lakes.len(),
        "only {ragged} of {} lakes have a shore worth the name",
        lakes.len()
    );
}

/// Every accepted lake whose cell lies within `cells` of the origin.
pub(super) fn lakes_in(gen: &WorldGen, cells: i32) -> Vec<Lake> {
    let mut out = Vec::new();
    for cell_z in -cells..=cells {
        for cell_x in -cells..=cells {
            if let Some(lake) = gen.lake_site(cell_x, cell_z) {
                out.push(lake);
            }
        }
    }
    out
}

/// The generated world around a lake, as one lookup.
struct Around {
    chunks: HashMap<(i32, i32), Chunk>,
}

impl Around {
    fn new(gen: &WorldGen, lake: &Lake) -> Self {
        let reach = lake.radius + gen.pond_wobble(lake.radius).ceil() as i32 + 2;
        let mut chunks = HashMap::new();
        // Every chunk the square touches, not its four corners: an Earth
        // pond and its rim are forty blocks across, and a square that wide
        // has a row of chunks between its corners.
        for tz in (lake.centre_z - reach).div_euclid(TILE)..=(lake.centre_z + reach).div_euclid(TILE) {
            for tx in (lake.centre_x - reach).div_euclid(TILE)..=(lake.centre_x + reach).div_euclid(TILE) {
                chunks.entry((tx, tz)).or_insert_with(|| gen.generate_chunk(ChunkPos::new(tx, tz)));
            }
        }
        Self { chunks }
    }

    fn get(&self, gx: i32, y: i32, gz: i32) -> Option<BlockId> {
        let chunk = self.chunks.get(&(gx.div_euclid(TILE), gz.div_euclid(TILE)))?;
        Some(chunk.get(
            gx.rem_euclid(TILE) as usize,
            y as usize,
            gz.rem_euclid(TILE) as usize,
        ))
    }
}

#[test]
fn there_are_lakes_and_none_of_them_lies_below_the_sea() {
    // Both halves. A lake that no combination of the fields ever
    // accepts is a feature in the source and not in the game; a
    // lake at or under the sea's level is the sea, or a river, and
    // both already exist.
    for seed in [1337u32, 42, 7, 2024] {
        let gen = WorldGen::new(seed);
        let lakes = lakes_in(&gen, 20);
        assert!(!lakes.is_empty(), "seed {seed}: not one lake in a 1,900-block square");
        for lake in &lakes {
            assert!(
                lake.water >= LAKE_MIN_WATER,
                "seed {seed}: a lake at {},{} with its surface at {}, which is the sea's country",
                lake.centre_x,
                lake.centre_z,
                lake.water
            );
            assert!(gen.pond_radii().contains(&lake.radius));
            assert!((2..=5).contains(&lake.depth));
        }
        // ...and they are in the blocks, not only in the bookkeeping:
        // water above the sea's level in a generated chunk.
        let lake = &lakes[0];
        let around = Around::new(&gen, lake);
        let bed = gen.height_at(lake.centre_x, lake.centre_z);
        assert!(bed < lake.water, "the middle of the lake is dry");
        assert!(bed > SEA_LEVEL, "seed {seed}: a lake bed at {bed}, below the sea");
        for y in (bed + 1)..=lake.water {
            let id = around.get(lake.centre_x, y, lake.centre_z).expect("generated");
            assert!(
                matches!(block_kind(id), BLOCK_WATER | BLOCK_ICE),
                "seed {seed}: {} at y={y} in the middle of a lake",
                crate::types::block_name(id)
            );
        }
    }
}

#[test]
fn a_lake_is_a_closed_basin_or_it_would_drain_on_the_first_tick() {
    // **The property that makes a lake possible at all.** Water is
    // conserved and flows: a cell of it with air beside it at its
    // own level, or under it, runs out. So every cell of lake water
    // has to have ground or water on all four sides at its own
    // height and under it -- which is also what "the rim is at or
    // above the surface on every side" means, cell by cell.
    //
    // Checked in the generated blocks rather than in the heights,
    // because the heights are not the world: a cave that opened a
    // bank one cell under the surface would pass any test on the
    // height field and drain the lake into the hill all the same.
    let mut cells_checked = 0usize;
    let mut lakes_checked = 0usize;
    for seed in [1337u32, 42, 7, 2024] {
        let gen = WorldGen::new(seed);
        for lake in lakes_in(&gen, 10).iter().take(12) {
            let around = Around::new(&gen, lake);
            lakes_checked += 1;
            let reach = lake.radius + gen.pond_wobble(lake.radius).ceil() as i32 + 1;
            for gz in (lake.centre_z - reach)..=(lake.centre_z + reach) {
                for gx in (lake.centre_x - reach)..=(lake.centre_x + reach) {
                    for y in (SEA_LEVEL + 1)..=lake.water {
                        if around.get(gx, y, gz) != Some(BLOCK_WATER) {
                            continue;
                        }
                        cells_checked += 1;
                        for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, -1, 0)] {
                            let beside = around
                                .get(gx + dx, y + dy, gz + dz)
                                .expect("the lake and its rim are inside the generated chunks");
                            assert_ne!(
                                beside,
                                BLOCK_AIR,
                                "seed {seed}: lake water at {gx},{y},{gz} has air at \
                                 {},{},{} -- it drains on the first tick",
                                gx + dx,
                                y + dy,
                                gz + dz
                            );
                        }
                    }
                }
            }
        }
    }
    assert!(lakes_checked >= 8, "only {lakes_checked} lakes to check");
    assert!(cells_checked > 500, "only {cells_checked} cells of lake water in {lakes_checked} lakes");
}

#[test]
fn a_lake_bed_is_silt_or_sand_and_never_turf() {
    // A pond over grass is the thing a player looks straight down
    // at from the bank. The bed gets what the sea's shallows get --
    // sand at the edge, silt in the middle, clay or gravel where
    // the deposit field says -- and never the meadow's own turf.
    let gen = WorldGen::new(2024);
    let mut checked = 0;
    for lake in lakes_in(&gen, 10).iter().take(10) {
        let around = Around::new(&gen, lake);
        for gz in (lake.centre_z - lake.radius)..=(lake.centre_z + lake.radius) {
            for gx in (lake.centre_x - lake.radius)..=(lake.centre_x + lake.radius) {
                let height = gen.height_at(gx, gz);
                if height >= lake.water {
                    continue;
                }
                // Any rock's gravel or sand is gravel or sand (`ground`).
                let bed = crate::ground::as_common(around.get(gx, height, gz).expect("generated"));
                checked += 1;
                assert!(
                    matches!(bed, BLOCK_SAND | BLOCK_DIRT | BLOCK_CLAY | BLOCK_GRAVEL),
                    "a lake bed of {} at {gx},{height},{gz}",
                    crate::types::block_name(bed)
                );
            }
        }
    }
    assert!(checked > 100, "only {checked} cells of lake bed to look at");
}

#[test]
fn a_lake_is_the_same_lake_from_a_cold_thread_as_from_a_warm_one() {
    // A lake spans up to four chunks, and each of them decides its
    // own cells from the shared judgement. A cold thread -- a fresh
    // memo -- has to arrive at the same blocks as a warm one, or a
    // lake regenerated after eviction would come back with a
    // different rim and pour out.
    let gen = WorldGen::new(1337);
    let lake = lakes_in(&gen, 10)[0];
    let pos = ChunkPos::new(lake.centre_x.div_euclid(TILE), lake.centre_z.div_euclid(TILE));
    let warm = gen.generate_chunk(pos);
    let cold = std::thread::spawn(move || WorldGen::new(1337).generate_chunk(pos))
        .join()
        .expect("cold generation panicked");
    assert_eq!(warm.blocks, cold.blocks, "the lake memo changed the world");
}

/// How common lakes actually are.
///
/// ```text
/// cargo test -p primitive_shared --lib -- --ignored --nocapture how_many_lakes_there_are
/// ```
#[test]
#[ignore = "a measurement, not an assertion -- run it explicitly"]
fn how_many_lakes_there_are() {
    for seed in [1337u32, 42, 7, 2024] {
        let gen = WorldGen::new(seed);
        let cells = 20;
        let candidates = (2 * cells + 1) * (2 * cells + 1);
        let lakes = lakes_in(&gen, cells);
        let chunks = candidates as f64 * (gen.pond_cell() * gen.pond_cell()) as f64 / (TILE * TILE) as f64;
        let mut radii = vec![0usize; *gen.pond_radii().end() as usize + 1];
        for lake in &lakes {
            radii[lake.radius as usize] += 1;
        }
        println!(
            "seed {seed}: {} lakes of {candidates} cells ({:.1}%), one per {:.0} chunks; radii {:?}",
            lakes.len(),
            lakes.len() as f64 * 100.0 / candidates as f64,
            chunks / lakes.len().max(1) as f64,
            &radii[3..]
        );
    }
}
