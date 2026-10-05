use super::tests::sample_chunks;
use super::*;
use crate::types::{block_kind, BlockId};

/// Every ore cell in a sample of the world, with the height it was
/// found at.
///
/// **Chunks spread out rather than a solid block of them**, and that
/// is the whole reason this takes a step. Ore is in *places* now:
/// copper under high ground, tin in districts a few hundred blocks
/// across. A solid block of chunks small enough to generate inside a
/// test is about three hundred blocks across, which is one place --
/// so it measures whatever happens to be at the origin of that seed
/// and calls it the world. Two of the three seeds these tests use
/// have low country round their origin, and a solid sample of either
/// reports that copper does not exist.
///
/// The same number of chunks, laid out a `step` apart, costs the
/// same and sees a footprint `step` times wider.
fn ore_cells(seed: u32, across: i32, step: i32) -> Vec<(BlockId, i32)> {
    let gen = WorldGen::new(seed);
    let mut found = Vec::new();
    for cx in 0..across {
        for cz in 0..across {
            let pos = ChunkPos::new((cx - across / 2) * step, (cz - across / 2) * step);
            let chunk = gen.generate_chunk(pos);
            for y in 0..CHUNK_SIZE_Y {
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        let id = block_kind(chunk.get(x, y, z));
                        if matches!(
                            id,
                            BLOCK_COAL_ORE | BLOCK_COPPER_ORE | BLOCK_TIN_ORE | BLOCK_IRON_ORE
                        ) {
                            found.push((id, y as i32));
                        }
                    }
                }
            }
        }
    }
    found
}

fn mean_depth(cells: &[(BlockId, i32)], ore: BlockId) -> f32 {
    let heights: Vec<i32> = cells
        .iter()
        .filter(|&&(id, _)| id == ore)
        .map(|&(_, y)| y)
        .collect();
    heights.iter().sum::<i32>() as f32 / heights.len().max(1) as f32
}

/// The four, in the order the ages meet them.
const ORES: [(BlockId, &str); 4] = [
    (BLOCK_COAL_ORE, "coal"),
    (BLOCK_COPPER_ORE, "copper"),
    (BLOCK_TIN_ORE, "tin"),
    (BLOCK_IRON_ORE, "iron"),
];

/// How far along one level a miner walks between veins.
///
/// A straight tunnel at a fixed height, which is what a player
/// actually digs once they are down: they do not sample the world
/// uniformly, they follow a level and look at the walls. Counted in
/// *rock* traversed rather than blocks of distance, because a
/// tunnel that crosses a cave or the open air has not been dug.
///
/// Returns, per ore, the mean rock walked per vein met and the mean
/// number of cells of it the tunnel then cut through -- the road and
/// the reward. `None` where the level held none of that ore at all,
/// which is itself the answer.
fn walk_a_level(gen: &WorldGen, y: i32) -> [Option<(f32, f32)>; 4] {
    /// How long a tunnel, and how many of them. Long enough to cross
    /// several of anything the generator draws at region scale --
    /// a hundred blocks of tunnel would measure one hillside.
    const SPAN: i32 = 3000;
    const LINES: i32 = 16;
    /// How much barren rock ends a vein. Two cells of one ore either
    /// side of a gap this wide are two finds, not one; without it a
    /// blob the tunnel clips twice counts as two veins and every
    /// road comes out half as long as it is.
    const APART: i32 = 8;

    let mut rock = 0u64;
    let mut veins = [0u64; 4];
    let mut cells = [0u64; 4];
    for line in 0..LINES {
        // Prime-ish stride so the lines are not all through the same
        // stripe of every low-frequency field in the generator.
        let gz = line * 373 - 3000;
        let mut gap = [i32::MAX; 4];
        for gx in -SPAN / 2..SPAN / 2 {
            let height = gen.height_at(gx, gz);
            let surface = gen.surface_at(gx, gz, height);
            if y <= BEDROCK_TOP || y > height - surface.soil || gen.is_cave(gx, y, gz) {
                continue; // not rock: there is nothing to dig here
            }
            rock += 1;
            let here = gen.ore_at(gx, y, gz, height);
            for (i, &(ore, _)) in ORES.iter().enumerate() {
                if here == Some(ore) {
                    if gap[i] >= APART {
                        veins[i] += 1;
                    }
                    cells[i] += 1;
                    gap[i] = 0;
                } else {
                    gap[i] = gap[i].saturating_add(1);
                }
            }
        }
    }
    std::array::from_fn(|i| {
        (veins[i] > 0).then(|| {
            (
                rock as f32 / veins[i] as f32,
                cells[i] as f32 / veins[i] as f32,
            )
        })
    })
}

/// Ore over a wide, sparse sample of the world.
///
/// Returns the rock walked and how much of each ore was in it.
///
/// Columns every `step` blocks out to `reach`, rather than every
/// cell of a solid block of chunks -- and that is not a shortcut,
/// it is the only honest way to count this world. Ore is in
/// *places* now: a block of chunks small enough to generate inside
/// a test is about three hundred blocks across, which is one place,
/// and counting ore in it answers "what is under this hill" rather
/// than "what is in this world". Ask it of a seed whose origin
/// happens to be a plain and it reports that copper does not exist.
/// The sparse grid gives up the vein structure -- which no count
/// needs -- and buys a footprint four thousand blocks across.
fn ore_over_the_world(seed: u32, reach: i32, step: i32) -> (u64, [u64; 4]) {
    let gen = WorldGen::new(seed);
    let mut rock = 0u64;
    let mut found = [0u64; 4];
    let mut gz = -reach;
    while gz <= reach {
        let mut gx = -reach;
        while gx <= reach {
            let height = gen.height_at(gx, gz);
            let surface = gen.surface_at(gx, gz, height);
            for y in (BEDROCK_TOP + 1)..=(height - surface.soil) {
                if gen.is_cave(gx, y, gz) {
                    continue; // a hole is not rock, and holds no ore
                }
                rock += 1;
                let Some(ore) = gen.ore_at(gx, y, gz, height) else {
                    continue;
                };
                if let Some(i) = ORES.iter().position(|&(id, _)| id == ore) {
                    found[i] += 1;
                }
            }
            gx += step;
        }
        gz += step;
    }
    (rock, found)
}

/// How far from where a player wakes up the nearest cell of each ore
/// is, in blocks.
///
/// Columns every `step` blocks, so it is the nearest *sampled*
/// column and reads a little long -- a vein missed by the grid is a
/// vein this says is further away than it is. That bias is the safe
/// direction for both the measurement and the test that uses it.
fn how_far_from_home(gen: &WorldGen, reach: i32, step: i32) -> [Option<i32>; 4] {
    let (home_x, home_z) = gen.spawn_column();
    let mut nearest = [i32::MAX; 4];
    let mut dz = -reach;
    while dz <= reach {
        let mut dx = -reach;
        while dx <= reach {
            let away = ((dx * dx + dz * dz) as f64).sqrt() as i32;
            // Nothing further out than the reach, so a square grid
            // does not report a corner as a find at `reach`.
            if away > reach || nearest.iter().all(|&n| n <= away) {
                dx += step;
                continue;
            }
            // Planet coordinates for everything but `height_at`: the
            // private accessors all read the planet (`on_planet`), and a
            // world cut from anywhere but the planet's origin measured
            // the ore of some other place.
            let (gx, gz) = gen.on_planet(home_x + dx, home_z + dz);
            let height = gen.height_on_planet(gx, gz);
            let surface = gen.surface_at(gx, gz, height);
            for y in (BEDROCK_TOP + 1)..=(height - surface.soil) {
                if gen.is_cave(gx, y, gz) {
                    continue;
                }
                let Some(ore) = gen.ore_at(gx, y, gz, height) else {
                    continue;
                };
                if let Some(i) = ORES.iter().position(|&(id, _)| id == ore) {
                    nearest[i] = nearest[i].min(away);
                }
            }
            dx += step;
        }
        dz += step;
    }
    std::array::from_fn(|i| (nearest[i] < i32::MAX).then_some(nearest[i]))
}

/// **What the rock actually holds.**
///
/// Three numbers per ore, because those are the three a player
/// feels: how much of it there is per thousand blocks of stone, how
/// deep it lies, and how far they walk along a level before meeting
/// a vein of it.
///
/// It asserts nothing on purpose. Ore rarity is the one setting in
/// this generator that everybody has an opinion about and nobody can
/// see: one lucky chamber reads as "ore everywhere" and one barren
/// shaft as "there is no tin in this world". Every argument about it
/// that was settled by looking at a cave wall was settled wrongly.
///
/// ```text
/// cargo test -p primitive_shared --release --lib -- --ignored --nocapture ore_numbers
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn ore_numbers() {
    /// Chunks each side of the origin. 17x17 is a quarter of a
    /// million columns, which is the smallest sample where a feature
    /// covering a tenth of the world is reliably in it.
    const RADIUS: i32 = 8;

    for seed in [1337u32, 7, 99_999] {
        let mut stone = 0u64;
        let mut found = [0u64; 4];
        let mut depth_sum = [0i64; 4];
        let mut bands = [[0u64; 4]; 4];
        for chunk in sample_chunks(seed, RADIUS) {
            for y in 0..CHUNK_SIZE_Y {
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        let id = block_kind(chunk.get(x, y, z));
                        if id == BLOCK_STONE {
                            stone += 1;
                        }
                        let Some(i) = ORES.iter().position(|&(ore, _)| ore == id) else {
                            continue;
                        };
                        // Ore was written over stone, so it counts as
                        // stone as well: "per thousand blocks of
                        // rock" has to mean the rock a miner breaks.
                        stone += 1;
                        found[i] += 1;
                        depth_sum[i] += y as i64;
                        bands[i][(y / 16).min(3)] += 1;
                    }
                }
            }
        }
        println!("--- seed {seed}, {} chunks, {stone} blocks of rock", (RADIUS * 2 + 1).pow(2));
        for (i, (_, name)) in ORES.iter().enumerate() {
            let n = found[i];
            let per_mille = n as f64 * 1000.0 / stone.max(1) as f64;
            let mean = depth_sum[i] as f64 / n.max(1) as f64;
            let share = |b: usize| bands[i][b] as f64 * 100.0 / n.max(1) as f64;
            println!(
                "{name:>7}: {per_mille:6.3} per 1000 rock  mean y {mean:5.1}  \
                 y0-15 {:3.0}%  16-31 {:3.0}%  32-47 {:3.0}%  48+ {:3.0}%",
                share(0),
                share(1),
                share(2),
                share(3),
            );
        }
    }

    // ...and the same question asked of a whole world rather than of
    // one place in it. This is the number to quote: the sweep above
    // is a single 272-block window, and the whole point of the
    // change is that one window is no longer the world.
    for seed in [1337u32, 7, 99_999] {
        let (rock, found) = ore_over_the_world(seed, 2500, 23);
        let per = |i: usize| found[i] as f64 * 1000.0 / rock.max(1) as f64;
        println!(
            "world {seed}: {rock} rock sampled -- per 1000: coal {:.3}, copper {:.3}, tin {:.3}, iron {:.3}",
            per(0),
            per(1),
            per(2),
            per(3),
        );
    }

    // **The country the ore is in**, which is the half of this that
    // moved: how high the land stands (copper reads that) and how
    // much of the map is tin country (tin reads that). Without these
    // two lines a copper number that has collapsed looks like a bug
    // in `ore_at` when it is really a sample window with no hills in
    // it.
    let gen = WorldGen::new(1337);
    let mut heights: Vec<i32> = Vec::new();
    let mut tin_country = 0u32;
    let mut columns = 0u32;
    for gx in (-3000..3000).step_by(29) {
        for gz in (-3000..3000).step_by(29) {
            columns += 1;
            if gen.tin_country(gx, gz) > 0.0 {
                tin_country += 1;
            }
            let height = gen.height_at(gx, gz);
            if height > SEA_LEVEL {
                heights.push(height);
            }
        }
    }
    heights.sort_unstable();
    let at = |p: usize| heights[heights.len() * p / 100];
    println!(
        "land: {:.0}% of the map, height p10 {} p50 {} p90 {} p99 {} max {}",
        heights.len() as f64 * 100.0 / columns as f64,
        at(10),
        at(50),
        at(90),
        at(99),
        heights[heights.len() - 1],
    );
    println!(
        "copper country: p50 land {:.2}, p90 land {:.2}, peak {:.2} of a body",
        WorldGen::copper_country(at(50)),
        WorldGen::copper_country(at(90)),
        WorldGen::copper_country(heights[heights.len() - 1]),
    );
    println!(
        "tin country: {:.0}% of the map",
        tin_country as f64 * 100.0 / columns as f64,
    );

    // ...and the number that decides whether all of this is a
    // journey or a wall: how far the first of each is from the spot
    // the game puts the player down on.
    for seed in [1337u32, 7, 99_999, 4242, 1] {
        let far = how_far_from_home(&WorldGen::new(seed), 1500, 7);
        let line: Vec<String> = ORES
            .iter()
            .enumerate()
            .map(|(i, (_, name))| match far[i] {
                Some(blocks) => format!("{name} {blocks}"),
                None => format!("{name} beyond 1500"),
            })
            .collect();
        println!("seed {seed}: blocks from spawn to the first -- {}", line.join(", "));
    }

    // ...and the road, on the two levels a player actually drives:
    // one in the shallow rock a stone pick can reach, one down in
    // the deep band where the iron is.
    for y in [SEA_LEVEL - 2, SEA_LEVEL - 12] {
        let road = walk_a_level(&gen, y);
        let line: Vec<String> = ORES
            .iter()
            .enumerate()
            .map(|(i, (_, name))| match road[i] {
                Some((blocks, size)) => format!("{name} {blocks:.0} ({size:.1} cells)"),
                None => format!("{name} none"),
            })
            .collect();
        println!("y={y}: rock walked per vein -- {}", line.join(", "));
    }
}

#[test]
fn tin_is_an_expedition_from_every_spawn_and_never_on_the_doorstep() {
    // **The two halves of "rare and far", each a bound.** Tin nearer
    // than `NOT_WITHIN` is the bronze age as a stroll to the next
    // valley, which is what eight seeds out of eight used to be (69 to
    // 222 blocks); tin further than `WITHIN` is a world with no bronze
    // age a player will ever find. Copper gets the same pair on a
    // shorter scale: past the hill a player wakes on, not over the
    // horizon. See `far_tin_country` and `COPPER_CLEAR`.
    //
    // Measured when this was written, blocks from spawn to the first
    // tin and the first copper: 816/158, 546/144, 511/346, 353/129,
    // 612/126, 388/121, 431/158, 594/177 on the eight seeds below.
    const NOT_WITHIN: i32 = 300;
    const WITHIN: i32 = 1000;
    for seed in [1337u32, 7, 99_999, 4242, 1, 42, 2024, 99] {
        let gen = WorldGen::new(seed);
        // A run against an older generator (`PRIMITIVE_TEST_SCALE`) has
        // no home ground and no far districts to hold to anything.
        if !gen.scale().landformed() {
            return;
        }
        let far = how_far_from_home(&gen, WITHIN, 9);
        let [_, copper, tin, _] = far;
        let tin = tin.unwrap_or_else(|| panic!("no tin within {WITHIN} blocks of world {seed}'s spawn"));
        assert!(tin >= NOT_WITHIN, "tin {tin} blocks from world {seed}'s spawn: bronze is not an expedition");
        let copper = copper.unwrap_or_else(|| panic!("no copper within {WITHIN} blocks of world {seed}'s spawn"));
        assert!(
            (COPPER_CLEAR as i32..500).contains(&copper),
            "copper {copper} blocks from world {seed}'s spawn: under the camp, or over the horizon"
        );
        println!("seed {seed}: tin {tin}, copper {copper}");
    }
}

#[test]
fn an_earth_world_keeps_its_old_tin_districts() {
    // The other half of "only for new worlds": the far districts and
    // the cleared home ground are the landforms' alone, so an Earth
    // world's chunks still being generated beside its saved ones find
    // tin where the saved ones did.
    let earth = WorldGen::with_scale(1337, Preset::Normal, Zone::Temperate, Scale::Earth);
    let landforms = WorldGen::with_scale(1337, Preset::Normal, Zone::Temperate, Scale::Landforms);
    let (mut earth_near, mut new_near) = (false, false);
    for dz in (-(TIN_CLEAR as i32)..TIN_CLEAR as i32).step_by(13) {
        for dx in (-(TIN_CLEAR as i32)..TIN_CLEAR as i32).step_by(13) {
            if f64::from(dx).hypot(f64::from(dz)) >= TIN_CLEAR {
                continue;
            }
            let (ex, ez) = earth.on_planet(dx, dz);
            earth_near |= earth.tin_country(ex, ez) > 0.0;
            let (lx, lz) = landforms.on_planet(dx, dz);
            new_near |= landforms.tin_country(lx, lz) > 0.0;
        }
    }
    assert!(earth_near, "an Earth world lost the districts round its origin");
    assert!(!new_near, "a new world has tin country on the home ground");
}

#[test]
fn all_four_ores_are_actually_in_the_ground() {
    // **The failure this exists for is silent.** A threshold tuned
    // one point too high does not break anything -- it ships a world
    // with no tin in it, and a bronze age nobody can enter. That was
    // a remote possibility while every ore was thinly everywhere. It
    // is a live one now that each of them is somewhere: "rare" is
    // one bad constant away from "absent", and nothing in the game
    // says which of the two it got.
    //
    // So: floors, per ore, over a four-thousand-block square of
    // three different worlds. The floors are about a fifth of what
    // was measured, because this is a guard against a mechanism that
    // stopped working, not a second copy of the tuning -- see
    // `ore_numbers` for the numbers themselves.
    for seed in [1337u32, 7, 99_999] {
        let (rock, found) = ore_over_the_world(seed, 2000, 31);
        let per = |i: usize| found[i] as f64 * 1000.0 / rock.max(1) as f64;
        println!(
            "seed {seed}: {rock} rock -- coal {:.3}, copper {:.3}, tin {:.3}, iron {:.3} \
             per 1000",
            per(0),
            per(1),
            per(2),
            per(3),
        );
        // Copper's floor is 0.10, and it was 0.20. The measure is per
        // thousand of *all* rock, and the 256-block world put forty-four
        // more blocks of deep stone under every column, where copper
        // never forms (`copper_country` reads the surface): the same
        // copper, divided by a bigger number. Coal, tin and iron did
        // not move because they live where the new rock is.
        //
        // **0.05 now, for the same kind of reason.** Copper is the metal
        // of the hills, and when the land was worn flatter (`unworn` in
        // `terrain_height`) the mountain line went from fourteen per
        // cent of the land to six: less upland, so less copper in the
        // whole world, with the copper *per upland rock* unchanged
        // (`copper_is_in_the_hills_and_the_meadow_under_them_has_none`
        // reads 1.8 per thousand). Measured after: 0.103, 0.111 and
        // 0.075 on these three seeds, the last being the flattest world
        // of the four the biome tests use. Thinning the field further to
        // hold the old floor was tried (0.57 for 0.62) and moved the
        // flattest seed by four thousandths: it is a fact about the map,
        // not the mineral field.
        //
        // **Tin's 0.015, and it was 0.02**, for the matching reason: tin
        // is district times shallow rock, and the shallow band is seven
        // layers thinner. The flattest seed read 0.017 with the district
        // threshold at 0.50 and exactly 0.017 again at 0.45 -- its
        // districts were already saturated, so what it lacks is shallow
        // rock under them, not a looser field.
        //
        // **And 0.010, from 0.015**, when the land was reshaped again
        // (`worldgen::scale`) and the same three seeds read 0.026, 0.053
        // and 0.014 for tin (copper 0.083, 0.177, 0.131). The field did
        // not move; the flattest seed lost a little more shallow rock
        // under its districts. 0.014 is rare, and this test is for
        // absent.
        for (i, floor) in [0.40, 0.05, 0.010, 0.25].into_iter().enumerate() {
            assert!(
                per(i) >= floor,
                "{} is at {:.3} per 1000 rock in world {seed}, under the floor of {floor}",
                ORES[i].1,
                per(i),
            );
        }
        // ...and the opposite failure: rock that is more ore than
        // rock. One in twenty-five was what the world used to hold
        // per *hundred*; this is the line past which the underground
        // is a jewellery box again.
        let total: u64 = found.iter().sum();
        assert!(
            total * 100 < rock,
            "{total} ore cells in {rock} of rock -- the underground is a jewellery box"
        );
    }
}

#[test]
fn all_four_are_within_a_walk_of_where_a_player_wakes_up() {
    // **Rare has to mean far, not absent.** Every rule in `ore_at`
    // is a gate -- a depth, a height of ground, a district -- and
    // gates multiply: three of them tuned a little tight is a world
    // where the nearest tin is over the horizon and the game has no
    // bronze age in it, with nothing anywhere saying so.
    //
    // Six hundred blocks is the bound because it is a walk a player
    // takes: minutes, not an expedition, and well inside the ground
    // one world's chunks cover. The measured distances are a third
    // of it (see `ore_numbers`), so this fails when a gate has shut
    // rather than when a seed was unlucky.
    //
    // **A thousand for tin, and only tin.** In a world with landforms
    // tin is an expedition on purpose (`far_tin_country`): none within
    // `TIN_CLEAR` of the spawn, and the nearest measured at 424 to 782
    // blocks. Six hundred would fail on the seeds where the far
    // districts lie as they were meant to; the other three stay a walk.
    for seed in [1337u32, 7, 99_999, 4242, 1] {
        let far = how_far_from_home(&WorldGen::new(seed), 1000, 11);
        for (i, (_, name)) in ORES.iter().enumerate() {
            let bound = if ORES[i].0 == BLOCK_TIN_ORE { 1000 } else { 600 };
            assert!(
                far[i].is_some_and(|blocks| blocks <= bound),
                "no {name} within {bound} blocks of where world {seed} puts a player down"
            );
        }
        println!("seed {seed}: {far:?}");
    }
}

#[test]
fn the_ages_are_in_the_order_of_their_scarcity() {
    // The economy, as one line of arithmetic. Coal is the fuel
    // everything else needs, so it is commonest; iron is not rare,
    // it is deep and hard; copper is the metal you meet first; tin
    // is scarce, and that scarcity is what makes bronze mean
    // something.
    //
    // Over several worlds, because one seed agreeing with the
    // weights is not the same as the weights being right -- a
    // mountainous world has far more shallow rock than an ocean one,
    // and the ordering has to survive both. Coal against iron is the
    // pair that nearly goes: an ocean world is almost all deep rock,
    // which is the one band where iron competes.
    for seed in [1337u32, 7, 99_999] {
        let (_, found) = ore_over_the_world(seed, 2000, 31);
        let [coal, copper, tin, iron] = found;
        println!("seed {seed}: coal {coal}, iron {iron}, copper {copper}, tin {tin}");
        assert!(coal > iron, "coal {coal} is not the commonest ({iron} iron)");
        assert!(iron > copper, "iron {iron} is rarer than copper {copper}");
        assert!(copper > tin, "copper {copper} is not commoner than tin {tin}");
    }
}

#[test]
fn iron_is_deep_and_copper_is_not() {
    // The reason the progression is a journey rather than a menu: a
    // player working the top of the rock finds copper and tin, and
    // has to go *down* for the next age -- carrying the copper pick
    // that is the only thing that opens iron ore.
    // **Twenty-one chunks at a stride of three, not seven at
    // eleven.** This is a statistic, and halving how much ore the
    // world holds (`ore_at`'s `BODY`) halved the sample under it:
    // the old sweep came back with no copper and no tin, and a mean
    // depth over nothing is zero -- which reads as "copper is at the
    // surface" and failed the test with a sentence about depth that
    // was really about sample size.
    //
    // Denser rather than merely wider, and that is the part worth
    // knowing: at a stride of eleven the sweep reads scattered
    // chunks 176 blocks apart, and a vein is thirty across, so
    // widening it caught more *country* and not more ore. Tin, the
    // scarcest thing in the ground, is what says so first.
    //
    // **Six, and it was three**, when tin was taken out of the ground
    // round every spawn (`far_tin_country`): the sweep reached 480
    // blocks from the origin and the nearest tin of this seed is past
    // 700. The chunks are as dense a sample of the *rock* as before;
    // what the wider stride buys is a district inside it.
    let cells = ore_cells(1337, 21, 6);
    // **A mean over nothing is zero, and zero reads as "at the
    // surface".** Tin is the scarcest thing in the ground, so it is
    // the one that empties out of a sweep first -- and when it did,
    // this test failed with a sentence about depth that was really
    // a sentence about sample size. Say which it is.
    for (ore, name) in [
        (BLOCK_IRON_ORE, "iron"),
        (BLOCK_COPPER_ORE, "copper"),
        (BLOCK_TIN_ORE, "tin"),
    ] {
        assert!(
            cells.iter().any(|(id, _)| *id == ore),
            "no {name} in the sweep at all -- widen it before reading a depth off it"
        );
    }
    let iron = mean_depth(&cells, BLOCK_IRON_ORE);
    let copper = mean_depth(&cells, BLOCK_COPPER_ORE);
    let tin = mean_depth(&cells, BLOCK_TIN_ORE);
    println!("mean height: iron {iron:.1}, copper {copper:.1}, tin {tin:.1}");
    assert!(iron < copper - 2.0, "iron sits at {iron:.1}, copper at {copper:.1}");
    assert!(iron < tin - 2.0, "iron sits at {iron:.1}, tin at {tin:.1}");
    // Nothing near the surface is iron at all.
    assert_eq!(
        cells
            .iter()
            .filter(|&&(id, y)| id == BLOCK_IRON_ORE && y > SEA_LEVEL - 6)
            .count(),
        0,
        "iron ore outcropped above the deep band"
    );
}

#[test]
fn copper_is_in_the_hills_and_the_meadow_under_them_has_none() {
    // **The first journey the game asks for.** Copper used to be in
    // the rock under wherever the player happened to be standing,
    // which made the answer to "where do I mine" the word "here" and
    // the first age a wait rather than a walk.
    //
    // Measured as a ratio rather than as two numbers, because the
    // absolute density is a tuning knob and this is a test of the
    // *mechanism*: whatever the knob says, the rock under a hill has
    // to hold copper the rock under a plain does not.
    let gen = WorldGen::new(1337);
    let (mut hill, mut hill_rock) = (0u64, 0u64);
    let (mut flat, mut flat_rock) = (0u64, 0u64);
    // **Four kilometres out rather than two, at the same number of
    // samples**, since the Earth's scale: the origin is a mainland coast
    // now, and a coast is low country for a kilometre or two before the
    // hills begin -- two kilometres of it held too little upland rock to
    // compare.
    for gx in (-4000..4000).step_by(62) {
        for gz in (-4000..4000).step_by(62) {
            let height = gen.height_at(gx, gz);
            if height <= SEA_LEVEL {
                continue; // the sea floor is neither
            }
            let surface = gen.surface_at(gx, gz, height);
            // Scaled with the relief (it was +18 and +6): the upland
            // and the low country are fractions of how high the land
            // goes, and the land goes two and a half times higher.
            let uplands = height >= SEA_LEVEL + 40;
            if !uplands && height > SEA_LEVEL + 15 {
                continue; // the ramp itself, which is neither one thing nor the other
            }
            for y in (SEA_LEVEL - 5)..=(height - surface.soil) {
                if gen.is_cave(gx, y, gz) {
                    continue;
                }
                let copper = gen.ore_at(gx, y, gz, height) == Some(BLOCK_COPPER_ORE);
                if uplands {
                    hill_rock += 1;
                    hill += u64::from(copper);
                } else {
                    flat_rock += 1;
                    flat += u64::from(copper);
                }
            }
        }
    }
    let per = |n: u64, rock: u64| n as f64 * 1000.0 / rock.max(1) as f64;
    println!(
        "copper per 1000 shallow rock: uplands {:.2}, low country {:.2}",
        per(hill, hill_rock),
        per(flat, flat_rock),
    );
    assert!(hill_rock > 10_000 && flat_rock > 10_000, "not enough of either country sampled");
    assert!(
        per(hill, hill_rock) > per(flat, flat_rock) * 5.0,
        "the hills hold {:.2} per 1000 and the low country {:.2} -- copper is not a journey",
        per(hill, hill_rock),
        per(flat, flat_rock),
    );
}

#[test]
fn a_vein_of_tin_is_something_you_go_looking_for() {
    // **Tin is the one ore with no clue on the surface.** It is not
    // at a depth and not in a landform: it is in districts, and the
    // only way to know where one is is to have been there. That is
    // what makes the two halves of bronze two expeditions instead of
    // two lines on a shopping list, and it is why this is a test
    // rather than a comment -- a district field that quietly stopped
    // being read would leave tin thinly everywhere, which looks fine
    // and deletes the whole mechanic.
    //
    // Two things have to hold at once: outside the districts there
    // is none, and inside them there is enough to be worth the walk.
    let gen = WorldGen::new(1337);
    let (mut inside, mut inside_rock) = (0u64, 0u64);
    let (mut outside, mut outside_rock) = (0u64, 0u64);
    for gx in (-2000..2000).step_by(31) {
        for gz in (-2000..2000).step_by(31) {
            let height = gen.height_at(gx, gz);
            if height <= SEA_LEVEL {
                continue;
            }
            let surface = gen.surface_at(gx, gz, height);
            let district = gen.tin_country(gx, gz) > 0.0;
            for y in (SEA_LEVEL - 5)..=(height - surface.soil) {
                if gen.is_cave(gx, y, gz) {
                    continue;
                }
                let tin = gen.ore_at(gx, y, gz, height) == Some(BLOCK_TIN_ORE);
                if district {
                    inside_rock += 1;
                    inside += u64::from(tin);
                } else {
                    outside_rock += 1;
                    outside += u64::from(tin);
                }
            }
        }
    }
    println!(
        "tin: {inside} in {inside_rock} of district rock, {outside} in {outside_rock} outside"
    );
    assert_eq!(outside, 0, "there is tin outside the districts, so there is no looking for it");
    assert!(
        inside as f64 * 1000.0 / inside_rock.max(1) as f64 > 0.3,
        "only {inside} tin in {inside_rock} of district rock -- a district with no tin in it \
         is a walk with nothing at the end"
    );
}

#[test]
fn a_deeper_shaft_finds_more_iron() {
    // The decision the deep band is for: another eight blocks of
    // stair is another eight blocks of hauling, and it has to buy
    // something. A flat share through the band would make the choice
    // of depth arbitrary, which is the same as not having it.
    let gen = WorldGen::new(1337);
    let mut iron = [0u64; 2];
    let mut rock = [0u64; 2];
    for gx in (-2000..2000).step_by(31) {
        for gz in (-2000..2000).step_by(31) {
            let height = gen.height_at(gx, gz);
            let surface = gen.surface_at(gx, gz, height);
            for y in (BEDROCK_TOP + 1)..=(height - surface.soil).min(SEA_LEVEL - 6) {
                if gen.is_cave(gx, y, gz) {
                    continue;
                }
                // The deep band, split in half by depth.
                let half = usize::from(y > (BEDROCK_TOP + SEA_LEVEL - 6) / 2);
                rock[half] += 1;
                iron[half] += u64::from(gen.ore_at(gx, y, gz, height) == Some(BLOCK_IRON_ORE));
            }
        }
    }
    let per = |i: usize| iron[i] as f64 * 1000.0 / rock[i].max(1) as f64;
    println!("iron per 1000 rock: roots {:.2}, upper deep {:.2}", per(0), per(1));
    assert!(
        per(0) > per(1) * 1.5,
        "the roots hold {:.2} per 1000 and the top of the deep band {:.2} -- sinking the \
         shaft further buys nothing",
        per(0),
        per(1),
    );
}

#[test]
fn ore_is_always_in_rock_and_never_in_a_hole() {
    // Ore is written where stone was, so every cell of it has to be
    // somewhere stone belonged: under the soil, above the bedrock,
    // and not inside a cave. A vein hanging in a chamber is the
    // classic symptom of an ore pass that ran before the caves were
    // cut.
    let gen = WorldGen::new(1337);
    for cx in -1..=1 {
        for cz in -1..=1 {
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            // **The columns the chunk was built from**, not a surface
            // worked out again beside it. `surface_at` knows the slope
            // rule, the lakes and the peat, but the cache also lays
            // clay and gravel on the banks of standing water, two and
            // three deep -- and a bank the flatter country put in these
            // nine chunks had its ore, rightly, three blocks under a
            // gravel bank that `surface_at` said was four blocks of
            // sand. A second copy of every such rule here would be a
            // second place for them to drift apart.
            let columns = ColumnCache::build(
                &gen,
                cx * CHUNK_SIZE_X as i32,
                cz * CHUNK_SIZE_Z as i32,
            );
            for y in 0..CHUNK_SIZE_Y as i32 {
                for lz in 0..CHUNK_SIZE_Z as i32 {
                    for lx in 0..CHUNK_SIZE_X as i32 {
                        let id = block_kind(chunk.get(lx as usize, y as usize, lz as usize));
                        if !matches!(
                            id,
                            BLOCK_COAL_ORE
                                | BLOCK_COPPER_ORE
                                | BLOCK_TIN_ORE
                                | BLOCK_IRON_ORE
                        ) {
                            continue;
                        }
                        let gx = cx * CHUNK_SIZE_X as i32 + lx;
                        let gz = cz * CHUNK_SIZE_Z as i32 + lz;
                        assert!(y > BEDROCK_TOP, "ore inside the bedrock at y={y}");
                        let column = columns.at(lx, lz);
                        assert!(
                            y <= column.height - column.surface.soil,
                            "ore at y={y} is in the soil of a column {} high, at ({gx}, {gz}): \
                             {} with {} of soil",
                            column.height,
                            column.biome.name(),
                            column.surface.soil,
                        );
                        assert!(!gen.is_cave(gx, y, gz), "ore hanging in a cave at y={y}");
                    }
                }
            }
        }
    }
}

#[test]
fn the_same_seed_puts_the_same_ore_in_the_same_place() {
    let first = ore_cells(4242, 4, 7);
    let second = ore_cells(4242, 4, 7);
    assert_eq!(first, second);
    assert!(!first.is_empty());
    // ...and a different world is a different mine.
    assert_ne!(first, ore_cells(4243, 4, 7));
}
