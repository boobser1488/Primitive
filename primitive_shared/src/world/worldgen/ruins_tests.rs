use super::*;
use crate::types::{block_axis, is_leafy, is_liquid, Chunk, CHUNK_SIZE_Y};
use std::collections::HashMap;

/// A few ruins off several seeds, with the site each was built from.
/// Several seeds because one seed's numbers are one seed's luck.
fn sample(wanted: usize) -> Vec<(WorldGen, Site)> {
    let mut out = Vec::new();
    for seed in [1337u32, 42, 7, 2024] {
        let gen = WorldGen::new(seed);
        for cz in -3..3 {
            for cx in -3..3 {
                if let Some(site) = gen.ruin_site(cx, cz) {
                    out.push((WorldGen::new(seed), site));
                    if out.len() >= wanted {
                        return out;
                    }
                }
            }
        }
    }
    out
}

/// Every chunk a site's columns fall in, generated the ordinary way.
fn chunks_under(gen: &WorldGen, site: &Site) -> HashMap<ChunkPos, Chunk> {
    let (hx, hz) = site.world_half();
    let mut chunks = HashMap::new();
    for gz in [site.z - hz - RING, site.z + hz + RING] {
        for gx in [site.x - hx - RING, site.x + hx + RING] {
            let (pos, _, _) = ChunkPos::from_global(gx, gz);
            chunks.entry(pos).or_insert_with(|| gen.generate_chunk(pos));
        }
    }
    chunks
}

fn block_at(chunks: &HashMap<ChunkPos, Chunk>, gx: i32, y: i32, gz: i32) -> BlockId {
    let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
    chunks[&pos].get(lx, y as usize, lz)
}

/// What the site says every cell should hold, built in one piece
/// from the column tiles -- the ruin as it would be if there were no
/// such thing as a chunk.
fn planned(gen: &WorldGen, site: &Site) -> HashMap<(i32, i32, i32), (BlockId, bool)> {
    let (hx, hz) = site.world_half();
    let mut cells = HashMap::new();
    for dz in -(hz + RING)..=hz + RING {
        for dx in -(hx + RING)..=hx + RING {
            let (gx, gz) = (site.x + dx, site.z + dz);
            site.build_column(dx, dz, column(gen, gx, gz), &mut |y, id, overwrite| {
                // Later writes win, as they do in `put_block`, except
                // that an into-air write never replaces a planned one.
                let entry = cells.entry((gx, y, gz)).or_insert((id, overwrite));
                if overwrite {
                    *entry = (id, overwrite);
                }
            });
        }
    }
    cells
}

#[test]
fn turning_a_ruin_and_turning_it_back_is_where_it_started() {
    let (_, site) = sample(1).pop().expect("no ruin on any sampled seed");
    for turn in 0..4 {
        for mirror in [false, true] {
            let site = Site { turn, mirror, ..site };
            for v in -5..=5 {
                for u in -5..=5 {
                    let (dx, dz) = site.to_world(u, v);
                    assert_eq!(site.to_local(dx, dz), (u, v), "turn {turn} mirror {mirror}");
                }
            }
        }
    }
}

/// **The number the whole feature is tuned by**, measured two ways
/// over a 1920-block square on each of three seeds.
///
/// * **Walking.** Straight lines eighty blocks apart across the
///   square, and a ruin counts as met on a line if its centre is
///   within thirty-two blocks of it -- close enough to see a wall
///   over the grass. Blocks walked *on land* per ruin met is what
///   "every few hundred blocks" means to a player crossing country:
///   the first version counted the sea as walked, and half of the
///   square is sea.
/// * **Neighbours.** The median distance from a ruin to the nearest
///   other one, which is what says they are not in clumps.
///
/// At `CELL` 160, with every rule as strict as it first was, this
/// printed for seed 1337: 21 ruins, one met per 2304 blocks walked
/// (sea included), nearest neighbour median 174 -- five times too
/// rare, which is what `why_ruin_sites_are_refused` was written to
/// explain.
///
/// At `CELL` 128 (three attempts, the round tree guard; debug build):
/// seed 1337 -- 71 ruins, land 49% of the walk, one met per 481 blocks
/// of land, nearest neighbour median 97; seed 42 -- 90, 61%, 385, 106;
/// seed 7 -- 67, 46%, 392, 112. The player found that too many: a wall
/// on the skyline of nearly every walk.
///
/// As set now (`CELL` 192): seed 1337 -- 41 ruins, 729 blocks of land
/// per ruin met, neighbour median 154; seed 42 -- 41, 781, 172; seed 7
/// -- 34, 770, 141. The bounds keep both failures out: under 500 is the
/// crowding the player complained of, over 1300 is the rarity
/// `why_ruin_sites_are_refused` was written to explain.
#[test]
fn ruins_turn_up_several_hundred_blocks_apart_on_every_seed() {
    const SIDE: i32 = 1920;
    const LINES: i32 = 24;
    for seed in [1337u32, 42, 7] {
        let gen = WorldGen::new(seed);
        let ruins = ruins_in(&gen, (-SIDE / 2, -SIDE / 2), (SIDE / 2, SIDE / 2));
        let (mut met, mut walked) = (0usize, 0usize);
        for line in 0..LINES {
            let z = -SIDE / 2 + 40 + line * (SIDE / LINES);
            met += ruins.iter().filter(|r| (r.centre.1 - z).abs() <= 32).count();
            // A step every sixteen blocks, counted as walked only if
            // it is dry land: above the tide, above any lake, and not
            // a river bed.
            let dry = (0..SIDE / 16)
                .filter(|step| {
                    let gx = -SIDE / 2 + step * 16 + 8;
                    let height = gen.height_at(gx, z);
                    height > SEA_LEVEL + 1
                        && height > gen.water_level_at(gx, z)
                        && !matches!(gen.biome_at(gx, z), Biome::Ocean | Biome::Beach | Biome::River)
                })
                .count();
            walked += dry * 16;
        }
        let per_ruin = walked / met.max(1);
        let mut nearest: Vec<i32> = ruins
            .iter()
            .map(|a| {
                ruins
                    .iter()
                    .filter(|b| b.centre != a.centre)
                    .map(|b| {
                        let (dx, dz) = (a.centre.0 - b.centre.0, a.centre.1 - b.centre.1);
                        ((dx * dx + dz * dz) as f64).sqrt() as i32
                    })
                    .min()
                    .unwrap_or(i32::MAX)
            })
            .collect();
        nearest.sort_unstable();
        let median = nearest.get(nearest.len() / 2).copied().unwrap_or(0);
        println!(
            "seed {seed}: {} ruins, land {}% of the walk, one met per {per_ruin} blocks walked on land, nearest neighbour median {median}",
            ruins.len(),
            walked * 100 / (LINES * SIDE) as usize
        );
        assert!(
            (500..=1300).contains(&per_ruin),
            "seed {seed}: a ruin every {per_ruin} blocks of walking, not a long walk and still a find"
        );
        // Four chunks: a ruin whose nearest neighbour is usually
        // closer than that is standing in sight of it, which makes the
        // two a village rather than two finds.
        assert!(median >= 64, "seed {seed}: ruins in clumps, median neighbour {median} blocks");
    }
}

#[test]
fn a_ruin_is_whole_across_a_chunk_seam() {
    let mut across = 0;
    for (gen, site) in sample(6) {
        // Across a seam means the *walls* cross it. The ring can
        // cross a seam the footprint does not, and the ring holds
        // only fallen stones, which this test does not compare -- so
        // a ruin counted by its ring was a ruin with nothing to find
        // on one side, and the first run failed on exactly that.
        let (hx, hz) = site.world_half();
        let spans = ChunkPos::from_global(site.x - hx, site.z - hz).0
            != ChunkPos::from_global(site.x + hx, site.z + hz).0;
        if !spans {
            continue;
        }
        let chunks = chunks_under(&gen, &site);
        across += 1;
        let mut seen = std::collections::HashSet::new();
        for (&(gx, y, gz), &(id, overwrite)) in &planned(&gen, &site) {
            // Air is left out: the ground cover puts a tuft or a
            // pebble in a planned-empty cell after this pass, which is
            // meant to happen. So is a fallen stone, which is written
            // only into air and rightly yields to a bush or a boulder
            // already standing in its cell.
            if id == BLOCK_AIR || !overwrite {
                continue;
            }
            // ...and a turf the site laid on the ground may have been
            // lowered at a rise afterwards (`lips`): the same turf, and
            // lowered the same on both sides of the seam.
            assert_eq!(
                crate::dig::whole(block_at(&chunks, gx, y, gz)),
                id,
                "{:?} at ({gx},{y},{gz}) is not what its site planned",
                site.kind
            );
            seen.insert(ChunkPos::from_global(gx, gz).0);
        }
        assert!(seen.len() >= 2, "a ruin over a seam was built on one side of it only");
    }
    assert!(across > 0, "no sampled ruin crosses a chunk seam");
}

#[test]
fn no_ruin_stands_in_water_or_hangs_in_the_air() {
    for (gen, site) in sample(6) {
        let chunks = chunks_under(&gen, &site);
        let (hx, hz) = site.world_half();
        for dz in -hz..=hz {
            for dx in -hx..=hx {
                for y in site.floor - 1..=site.floor + ROOM {
                    let block = block_at(&chunks, site.x + dx, y, site.z + dz);
                    assert!(!is_liquid(block), "water in a {:?} at floor {}", site.kind, site.floor);
                }
            }
        }
        // Everything the ruin put up stands on something.
        let (hx, hz) = site.world_half();
        for (&(gx, y, gz), &(id, _)) in &planned(&gen, &site) {
            if id == BLOCK_AIR || block_at(&chunks, gx, y, gz) != id {
                continue;
            }
            // The plugs under a floor are ground: held by the ground
            // beside them, over whatever cave they close, like any
            // other cell of earth over a cave.
            let under_the_floor = y < site.floor
                && (gx - site.x).abs() <= hx
                && (gz - site.z).abs() <= hz;
            if under_the_floor {
                continue;
            }
            assert_ne!(
                block_at(&chunks, gx, y - 1, gz),
                BLOCK_AIR,
                "{:?} block {id} at ({gx},{y},{gz}) hangs over air",
                site.kind
            );
        }
    }
}

#[test]
fn a_ruin_chest_holds_simple_things_and_never_metal() {
    const METALS: [&str; 7] = ["copper", "bronze", "iron", "tin", "gold", "ingot", "ore"];
    let mut chests = 0;
    for (gen, site) in sample(24) {
        let Some(at) = site.chest_at() else { continue };
        let loot = ruin_chest_loot(&gen, at).expect("a ruin's own chest has no loot");
        chests += 1;
        let stacks: Vec<Stack> = loot.slots().iter().flatten().copied().collect();
        assert!((3..=7).contains(&stacks.len()), "{} stacks in a ruin chest", stacks.len());
        for stack in stacks {
            let inside = crate::inventory::jug_contents(&stack).map(|(block, _)| block);
            for block in [Some(stack.block), inside].into_iter().flatten() {
                let name = crate::blocks::definition(block).name;
                assert!(
                    !METALS.iter().any(|metal| name.contains(metal)),
                    "a ruin chest holds {name}: metal is what the hills are for"
                );
                assert!(
                    !crate::food::is_perishable(block),
                    "a ruin chest holds {name}, which would be fresh a year later"
                );
            }
            assert!(stack.count <= crate::types::stack_limit(stack.block));
            assert!(stack.condition() < 1.0 || crate::types::tool_durability(stack.block).is_none(),
                "a tool in a ruin that nobody ever used");
        }
    }
    assert!(chests >= 10, "only {chests} chests to look in");
}

#[test]
fn the_chest_stands_exactly_where_its_loot_is_asked_for() {
    let mut checked = 0;
    for (gen, site) in sample(8) {
        let Some(at) = site.chest_at() else { continue };
        let chunks = chunks_under(&gen, &site);
        assert_eq!(block_kind(block_at(&chunks, at.0, at.1, at.2)), BLOCK_CHEST, "no chest where the loot is");
        // Every chest the generator wrote round it is a ruin's -- this
        // one's, or a neighbouring ruin's that shares a chunk with it.
        for (pos, chunk) in &chunks {
            for y in 0..CHUNK_SIZE_Y {
                for lz in 0..CHUNK_SIZE_Z {
                    for lx in 0..CHUNK_SIZE_X {
                        if block_kind(chunk.get(lx, y, lz)) == BLOCK_CHEST {
                            let gx = pos.x * CHUNK_SIZE_X as i32 + lx as i32;
                            let gz = pos.z * CHUNK_SIZE_Z as i32 + lz as i32;
                            assert!(
                                ruin_chest_loot(&gen, (gx, y as i32, gz)).is_some(),
                                "a chest at ({gx},{y},{gz}) nobody will ever fill"
                            );
                        }
                    }
                }
            }
        }
        for (dx, dy, dz) in [(1, 0, 0), (0, 1, 0), (0, 0, -1)] {
            assert!(ruin_chest_loot(&gen, (at.0 + dx, at.1 + dy, at.2 + dz)).is_none());
        }
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn a_ruin_and_its_chest_are_the_same_every_time_they_are_generated() {
    let (gen, site) = sample(1).pop().expect("a ruin");
    let (pos, _, _) = ChunkPos::from_global(site.x, site.z);
    let here = gen.generate_chunk(pos);
    let loot = site.chest_at().and_then(|at| ruin_chest_loot(&gen, at));
    // On a fresh thread, so none of this one's remembered tiles or
    // verdicts can make the second answer agree with the first.
    let seed = gen.seed;
    let (there, loot_there) = std::thread::spawn(move || {
        let gen = WorldGen::new(seed);
        let chest = gen.ruin_site(site.x.div_euclid(cell_of(&gen)), site.z.div_euclid(cell_of(&gen))).and_then(|s| s.chest_at());

        (gen.generate_chunk(pos), chest.and_then(|at| ruin_chest_loot(&gen, at)))
    })
    .join()
    .expect("thread");
    assert!(here.blocks == there.blocks, "the same ruin came out two ways");
    assert_eq!(
        loot.map(|l| l.slots().to_vec()),
        loot_there.map(|l| l.slots().to_vec()),
        "the same chest was filled two ways"
    );
}

#[test]
fn no_tree_grows_within_reach_of_a_ruins_walls() {
    let mut wooded = 0;
    for seed in [1337u32, 42, 7, 2024, 99] {
        let gen = WorldGen::new(seed);
        for cz in -6..6 {
            for cx in -6..6 {
                let Some(site) = gen.ruin_site(cx, cz) else { continue };
                if !matches!(site.biome, Biome::Forest | Biome::BirchForest | Biome::Taiga) {
                    continue;
                }
                wooded += 1;
                let chunks = chunks_under(&gen, &site);
                let (hx, hz) = site.world_half();
                for dz in -(hz + RING)..=hz + RING {
                    for dx in -(hx + RING)..=hx + RING {
                        for y in site.floor + 1..CHUNK_SIZE_Y as i32 {
                            let block = block_at(&chunks, site.x + dx, y, site.z + dz);
                            // Bush leaves are the ruin's own, and a bush
                            // rooted in the ring is undergrowth. A crown
                            // is kept off the walls and not off the ring:
                            // the clearing is round (`ruin_claims`), and a
                            // bough over a fallen stone is allowed.
                            let over_the_walls = dx.abs() <= hx && dz.abs() <= hz;
                            let crown = over_the_walls
                                && is_leafy(block)
                                && block_kind(block) != BLOCK_BUSH_LEAVES;
                            let trunk = crate::wood::is_log(block) && block_axis(block) == Axis::Y;
                            assert!(!crown && !trunk, "a tree through a {:?} at seed {seed}", site.kind);
                        }
                    }
                }
                if wooded >= 3 {
                    return;
                }
            }
        }
    }
    assert!(wooded > 0, "no ruin in a wood to check");
}

/// What turns candidates down, counted, so the rate is tuned by the
/// rule that costs the most rather than by guessing.
///
/// ```text
/// cargo test -p primitive_shared --lib -- --ignored --nocapture why_ruin_sites_are_refused
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn why_ruin_sites_are_refused() {
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut total = 0;
    for seed in [1337u32, 42, 7] {
        let gen = WorldGen::new(seed);
        for cz in -6..6 {
            for cx in -6..6 {
                total += 1;
                let key = match gen.judge_ruin_site(cx, cz) {
                    Ok(_) => "accepted".to_string(),
                    Err(Refused::Slope(fall)) => format!("slope {fall}"),
                    Err(other) => format!("{other:?}"),
                };
                *counts.entry(key).or_default() += 1;
            }
        }
    }
    let mut lines: Vec<_> = counts.into_iter().collect();
    lines.sort_by_key(|line| std::cmp::Reverse(line.1));
    for (why, count) in lines {
        println!("{why:>12}: {count} of {total}");
    }
}

#[test]
fn the_test_world_has_no_ruins() {
    let gen = WorldGen::with_preset(1337, Preset::Test);
    assert!(ruins_in(&gen, (-640, -640), (640, 640)).is_empty());
    assert!(!gen.ruin_claims(300, 300));
}

#[test]
fn a_ruin_lays_nothing_on_its_floor_that_exists_only_in_a_pack() {
    // For the reason in `features`'s
    // `nothing_the_generator_lays_in_the_world_is_a_thing_that_exists_only_in_a_pack`:
    // an item in a cell is a black cube nobody can pick up. A ruin's
    // floor is where `litter` goes, and the loot table beside it is
    // full of things it would be tempting to scatter there -- a flake,
    // a cord, a bone -- so the floor is held to what the world can draw.
    for (gen, site) in sample(6) {
        for ((x, y, z), (id, _)) in planned(&gen, &site) {
            assert!(
                !crate::types::is_item(id),
                "the ruin at ({}, {}) lays {} at ({x}, {y}, {z}), which exists only in a pack",
                site.x,
                site.z,
                crate::types::block_name(id)
            );
        }
    }
}

/// What ruins cost chunk generation, from the same chunks.
///
/// ```text
/// cargo test -p primitive_shared --release --lib -- --ignored --nocapture what_the_ruins_cost_a_chunk
/// ```
///
/// The pass and the tree guard timed on their own, inside a sweep of
/// ordinary generation, so the fraction is from one run's conditions.
#[test]
#[ignore = "a measurement, not an assertion"]
fn what_the_ruins_cost_a_chunk() {
    use std::time::Instant;
    let gen = WorldGen::new(1337);
    // **Two sets of chunks, because one of them lies.** An ordinary
    // sweep is mostly chunks no ruin reaches, and there the pass is a
    // subtraction -- the first run of this measured 0.0002 ms and
    // said nothing about what building one costs. So the chunks
    // under ruins are timed on their own as well.
    let sweep: Vec<ChunkPos> = (8..32)
        .flat_map(|cz| (8..32).map(move |cx| ChunkPos::new(cx, cz)))
        .collect();
    let mut under: Vec<ChunkPos> = Vec::new();
    for ruin in ruins_in(&gen, (-1280, -1280), (1280, 1280)) {
        let (hx, hz) = ruin.half;
        for gz in [ruin.centre.1 - hz - RING, ruin.centre.1 + hz + RING] {
            for gx in [ruin.centre.0 - hx - RING, ruin.centre.0 + hx + RING] {
                let pos = ChunkPos::from_global(gx, gz).0;
                if !under.contains(&pos) {
                    under.push(pos);
                }
            }
        }
    }
    for (set, chunks) in [("sweep", &sweep), ("under ruins", &under)] {
    for round in ["cold", "warm"] {
        let (mut whole, mut pass, mut guard) = (0f64, 0f64, 0f64);
        for &pos in chunks.iter() {
            {
                let clock = Instant::now();
                let chunk = gen.generate_chunk(pos);
                whole += clock.elapsed().as_secs_f64();
                let (ox, oz) = (pos.x * CHUNK_SIZE_X as i32, pos.z * CHUNK_SIZE_Z as i32);
                let columns = ColumnCache::build(&gen, ox, oz);
                let mut blocks = chunk.blocks.to_vec();
                let clock = Instant::now();
                gen.place_ruins(&mut blocks, ox, oz, &columns);
                pass += clock.elapsed().as_secs_f64();
                // Every column the tree pass could ask about, which is
                // many more than roll a tree: an upper bound.
                let clock = Instant::now();
                let mut claimed = 0;
                for lz in -OLD_TREE_REACH..CHUNK_SIZE_Z as i32 + OLD_TREE_REACH {
                    for lx in -OLD_TREE_REACH..CHUNK_SIZE_X as i32 + OLD_TREE_REACH {
                        claimed += usize::from(gen.ruin_claims(ox + lx, oz + lz));
                    }
                }
                guard += clock.elapsed().as_secs_f64();
                std::hint::black_box((blocks, claimed));
            }
        }
        let n = chunks.len().max(1) as f64;
        println!(
            "{set}, {round}: {} chunks | generate_chunk {:.3} ms | ruin pass {:.4} ms | guard on every column {:.4} ms",
            chunks.len(),
            whole * 1000.0 / n,
            pass * 1000.0 / n,
            guard * 1000.0 / n
        );
    }
    }
}
