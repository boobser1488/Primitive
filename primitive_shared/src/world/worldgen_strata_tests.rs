use super::tests::chunk_in;
use super::*;

/// **A shaft driven down crosses the beds in order**: grey stone, then
/// limestone, then sandstone, then the granite basement, each a run of
/// its own and never interleaved. That is what a stratum *is*, and a
/// cave wall cut through them shows the same bands lying flat.
///
/// Read off the world and not off `bedded_rock`, because what is being
/// asked is what the fill loop writes -- the basalt dykes, the ore and
/// the caves all cut the same column, and a bed the rest of the
/// generator wrote over would still pass a test of the arithmetic.
#[test]
fn a_shaft_driven_down_passes_stone_then_limestone_then_sandstone_then_granite() {
    let gen = WorldGen::new(1337);
    let chunks: Vec<Chunk> =
        (-1..2).flat_map(|cx| (-1..2).map(move |cz| (cx, cz))).map(|(cx, cz)| gen.generate_chunk(ChunkPos::new(cx, cz))).collect();
    // A level well inside each bed, and the rock that bed is made of.
    // Not the boundaries: those dip (`bedded_rock`), which is the
    // point of the next test.
    for (y, wanted) in [(SEA_LEVEL - 8, BLOCK_STONE), (SEA_LEVEL - 20, BLOCK_LIMESTONE), (SEA_LEVEL - 34, BLOCK_SANDSTONE), (SEA_LEVEL - 48, BLOCK_GRANITE)] {
        let (mut mine, mut rock) = (0usize, 0usize);
        for chunk in &chunks {
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    let id = block_kind(chunk.get(lx, y as usize, lz));
                    if !is_rock(id) {
                        continue; // a cave, a dyke, an ore body, the soil
                    }
                    rock += 1;
                    mine += usize::from(id == wanted);
                }
            }
        }
        assert!(rock > 500, "hardly any rock at {y} to ask about: {rock}");
        assert!(
            mine * 10 > rock * 8,
            "only {mine} of {rock} rock cells at {y} are {}: the bed is not laid",
            crate::types::block_name(wanted)
        );
    }
}

/// **The beds are the new generator's**, and an older world's new
/// chunks are grey stone under their own upper rock as they always
/// were. See `Scale` for why that is not a preference.
#[test]
fn an_older_worlds_deep_rock_is_still_the_stone_it_was() {
    for scale in [Scale::Regional, Scale::Earth] {
        let gen = WorldGen::with_scale(1337, Preset::Normal, Zone::Temperate, scale);
        let chunk = gen.generate_chunk(ChunkPos::new(4, -7));
        for y in (BEDROCK_TOP + 1) as usize..(SEA_LEVEL - 45) as usize {
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    let id = block_kind(chunk.get(lx, y, lz));
                    assert_ne!(id, BLOCK_LIMESTONE, "{scale:?} grew a bed of limestone at {y}");
                    assert_ne!(id, BLOCK_SANDSTONE, "{scale:?} grew a bed of sandstone at {y}");
                }
            }
        }
    }
}

/// The beds under a column of the test world, by the one road the
/// generator itself takes.
fn beds_of(gen: &WorldGen, gx: i32, gz: i32) -> Beds {
    gen.beds_at(gx, gz, gen.stratum(gx, gz, Biome::Plains, Biome::Plains.surface()).2)
}

/// **A bed dips, it does not lie flat**: the boundary between two beds
/// is at a different height in different columns, or a cave wall is a
/// painted stripe. It dips with the granite line and swells on its own
/// -- see `bedded_rock`.
#[test]
fn a_bed_boundary_dips_rather_than_lying_flat() {
    let gen = WorldGen::new(1337);
    let mut heights = std::collections::BTreeSet::new();
    for step in 0..48 {
        let gx = step * 96;
        let beds = beds_of(&gen, gx, 0);
        let top = (BED_LIMESTONE - 8..=BED_LIMESTONE + 8)
            .find(|&y| WorldGen::bedded_rock(y, beds) != BLOCK_LIMESTONE)
            .expect("the top of the limestone bed");
        heights.insert(top);
    }
    assert!(heights.len() > 2, "the limestone bed lies at {heights:?} everywhere: a sheet, not a bed");
}

/// **The beds are not all one thickness**, and two neighbouring beds do
/// not swell together. Every boundary used to carry the same `dip`, so
/// the sandstone and the limestone came out fourteen layers thick in
/// every column of every world -- measured, a standard deviation of
/// nought (`probe_beds`) -- and a cave wall showed three parallel bands
/// of one width. See `bedded_rock`.
///
/// What is asserted is what a player can see: a bed that is half again
/// as thick somewhere as it is somewhere else, and thicknesses that do
/// not move in step -- where the sandstone swells the limestone thins.
#[test]
fn the_beds_of_the_deep_rock_are_not_all_one_thickness() {
    let gen = WorldGen::new(1337);
    // **The bed's own extent, and not the cells of its rock.** The two
    // are the same number everywhere except where the clay parting lies
    // (`Beds::at`), and there they are not: a seam of clay on top of
    // the sandstone takes up to three cells out of a count of
    // `bedded_rock(y) == BLOCK_SANDSTONE` while taking nothing out of
    // the *bed*, which is what is being measured here and what a player
    // drives a gallery along. Counted the other way, this test went red
    // on its last assertion -- the thinnest sandstone and the thickest
    // limestone stopped coinciding, for a reason that has nothing to do
    // with whether two beds swell in step.
    let thickness = |gx: i32, gz: i32| {
        let beds = beds_of(&gen, gx, gz);
        let span = |from: i32, to: i32| (BEDROCK_TOP..SEA_LEVEL).filter(|&y| y >= from && y < to).count() as i32;
        (span(beds.granite, beds.sandstone), span(beds.sandstone, beds.limestone))
    };
    let sample: Vec<(i32, i32)> = (0..400).map(|k| thickness((k % 20) * 53 - 500, (k / 20) * 61 - 500)).collect();
    for (which, name) in ["sandstone", "limestone"].iter().enumerate() {
        let pick = |t: &(i32, i32)| if which == 0 { t.0 } else { t.1 };
        let (low, high) = (sample.iter().map(pick).min().unwrap(), sample.iter().map(pick).max().unwrap());
        assert!(high * 2 >= low * 3, "the {name} bed runs {low}..{high} layers: one thickness everywhere");
        assert!(low >= 5, "the {name} bed runs out to {low} layers: a bed nobody can drive a gallery along");
    }
    // ...and out of step: a column where one bed is at its thinnest and
    // the other is not, which a shared dip cannot produce.
    let thinnest = sample.iter().map(|t| t.0).min().unwrap();
    let thickest = sample.iter().map(|t| t.1).max().unwrap();
    assert!(
        sample.iter().any(|&(s, l)| s == thinnest && l == thickest),
        "the sandstone and the limestone never pinch and swell against each other: {sample:?}"
    );
}

/// The first rock cell under the surface of every dry column of a
/// chunk that is in `wanted`, with the column's coordinates. Columns
/// a cave has opened before the rock is reached are skipped: what
/// is being asked is what the rock *is*, not whether it is there.
fn first_rock_under(gen: &WorldGen, chunk: &Chunk, wanted: Biome) -> Vec<(i32, i32, BlockId)> {
    let mut out = Vec::new();
    let origin_x = chunk.pos.x * CHUNK_SIZE_X as i32;
    let origin_z = chunk.pos.z * CHUNK_SIZE_Z as i32;
    for lz in 0..CHUNK_SIZE_Z {
        for lx in 0..CHUNK_SIZE_X {
            let (gx, gz) = (origin_x + lx as i32, origin_z + lz as i32);
            if gen.biome_at(gx, gz) != wanted {
                continue;
            }
            let height = gen.height_at(gx, gz);
            if height <= SEA_LEVEL + 2 || height < gen.water_level_at(gx, gz) {
                continue;
            }
            let mut y = height;
            while y > BEDROCK_TOP {
                let id = block_kind(chunk.get(lx, y as usize, lz));
                if id == BLOCK_AIR {
                    break;
                }
                if is_rock(id) {
                    out.push((gx, gz, id));
                    break;
                }
                y -= 1;
            }
        }
    }
    out
}

#[test]
fn a_meadow_lies_on_limestone_or_chalk_a_desert_on_sandstone_and_a_mountain_on_its_hard_rocks() {
    // The world used to be one stone from the beach to the summit,
    // and a dig told you nothing about where you were. Each of the
    // three is checked in the biome it belongs to, on every dry
    // column of a chunk there, and the bar is "every one of them"
    // rather than "most": a plain with a patch of granite under it
    // is a plain whose rock lies about where you are.
    // ...and since `ground`, each country's rock is one of a few: a
    // meadow may lie on chalk, a desert on quartzite, a mountain on
    // gneiss, marble or diorite -- never a rock of another country.
    use crate::types::{BLOCK_CHALK, BLOCK_DIORITE, BLOCK_GNEISS, BLOCK_MARBLE, BLOCK_QUARTZITE};
    for (biome, rocks) in [
        (Biome::Plains, &[BLOCK_LIMESTONE, BLOCK_CHALK][..]),
        (Biome::Forest, &[BLOCK_LIMESTONE, BLOCK_CHALK][..]),
        (Biome::Desert, &[BLOCK_SANDSTONE, BLOCK_QUARTZITE][..]),
        (Biome::Mountains, &[BLOCK_GRANITE, BLOCK_GNEISS, BLOCK_MARBLE, BLOCK_DIORITE][..]),
    ] {
        // Each biome in the zone it is at home in: the desert in the
        // dry belt.
        let gen = super::tests::world_for(1337, biome);
        let chunk = chunk_in(&gen, biome).unwrap_or_else(|| panic!("no {} to dig in", biome.name()));
        let found = first_rock_under(&gen, &chunk, biome);
        assert!(found.len() > 20, "only {} columns of {} to check", found.len(), biome.name());
        for (gx, gz, id) in found {
            // ...or shale in a vale, where the landforms put the soft
            // rock (`WorldGen::stratum`, `landforms::hardness`).
            let (px, pz) = gen.on_planet(gx, gz);
            let vale = gen.scale().landformed() && gen.rock_region(px, pz) < -0.25;
            assert!(
                rocks.contains(&id) || (vale && id == crate::types::BLOCK_SHALE && biome != Biome::Desert),
                "the rock under {} at {gx},{gz} is {}",
                biome.name(),
                crate::types::block_name(id)
            );
        }
    }
}

#[test]
fn every_new_rock_is_the_upper_rock_of_some_country() {
    // Each of `ground`'s ten rocks has a country (`stratum`), and a rock
    // with none would be a block the world never lays. Gabbro is the
    // root of a basalt dyke rather than a country's skin, and is asked
    // of the line that makes it.
    let gen = WorldGen::new(1337);
    let mut seen = std::collections::HashSet::new();
    for &biome in Biome::ALL {
        for gx in (-6000..6000).step_by(97) {
            for gz in (-6000..6000).step_by(89) {
                seen.insert(gen.stratum(gx, gz, biome, biome.surface()).0);
            }
        }
    }
    for rock in crate::ground::NEW_ROCKS {
        if rock == crate::types::BLOCK_GABBRO {
            const { assert!(WorldGen::GABBRO_BELOW > BEDROCK_TOP && WorldGen::GABBRO_BELOW < WorldGen::DEEP) };
            continue;
        }
        assert!(seen.contains(&rock), "no country lies on {}", crate::types::block_name(rock));
    }
}

#[test]
fn the_upper_rock_is_a_skin_and_no_country_rock_reaches_under_it() {
    // The upper rock is a skin of at most fourteen layers, and what
    // lies under it belongs to the *beds* and not to the country
    // overhead (`bedded_rock`): a desert's quartzite, a down's chalk
    // and a dead forest's tuff stop where the skin stops. Measured
    // from each column's own rock top rather than from the bedrock,
    // because a sea shelf or a river bed is low enough that its skin
    // reaches the floor of the world, and that is the skin doing what
    // it says.
    //
    // **It used to say the deep rock was stone and nothing else**, and
    // that was the whole of the deep rock before the beds. The bed
    // rocks are now the expected answer down here and the ten country
    // rocks are the ones that must never appear -- gabbro excepted,
    // which is the root of a basalt dyke and not a skin at all
    // (`GABBRO_BELOW`).
    let gen = WorldGen::new(4242);
    let (mut stone, mut other) = (0usize, 0usize);
    for cx in -3..3 {
        for cz in -3..3 {
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    // The first rock down from the top of the column.
                    let mut y = CHUNK_SIZE_Y as i32 - 1;
                    while y > BEDROCK_TOP && !is_rock(block_kind(chunk.get(lx, y as usize, lz))) {
                        y -= 1;
                    }
                    let rock_top = y;
                    // Fifteen layers under it -- past the deepest
                    // skin and past the granite line's reach -- to
                    // the bedrock.
                    // The basalt under `BASALT_FROM` is counted as
                    // neither: it is the floor of the world rather
                    // than an upper rock (see `BLOCK_BASALT`), and
                    // the `_` arm below drops it. What this test is
                    // about is that a *skin* of sandstone or
                    // limestone does not reach down here.
                    for y in (BEDROCK_TOP + 1)..(rock_top - 14).min(SEA_LEVEL + 20) {
                        let id = block_kind(chunk.get(lx, y as usize, lz));
                        if matches!(id, BLOCK_STONE | BLOCK_SANDSTONE | BLOCK_LIMESTONE | BLOCK_GRANITE) {
                            stone += 1;
                        } else if crate::ground::NEW_ROCKS.contains(&id) && id != crate::types::BLOCK_GABBRO {
                            other += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(stone > 1000, "hardly any rock deep enough to check: stone={stone}");
    assert_eq!(other, 0, "{other} cells of a country's own rock fifteen layers or more under the rock top");
}

/// **The basalt is a wall to go round, not a floor to be stopped
/// by.** Two numbers say so: there is enough of it in the deep rock
/// to meet while mining, and it takes only a small share of that
/// rock -- so the iron in the roots of the world is still reachable
/// with the pick that finds it. See `WorldGen::is_basalt`.
#[test]
fn basalt_stands_in_the_deep_rock_without_sealing_it_off() {
    let gen = WorldGen::new(90210);
    let (mut basalt, mut deep_rock, mut shallow_basalt) = (0usize, 0usize, 0usize);
    for cx in -2..2 {
        for cz in -2..2 {
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    for y in (BEDROCK_TOP + 1)..=SEA_LEVEL {
                        let block = block_kind(chunk.get(lx, y as usize, lz));
                        if block == BLOCK_BASALT {
                            basalt += 1;
                            if y > WorldGen::DEEP {
                                shallow_basalt += 1;
                            }
                        }
                        if is_rock(block) && y <= WorldGen::DEEP {
                            deep_rock += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(shallow_basalt, 0, "basalt outcropped above the deep rock");
    let share = basalt as f64 / deep_rock.max(1) as f64;
    assert!(
        share > 0.01,
        "only {:.2}% of the deep rock is basalt -- a dyke nobody meets is not a mechanic",
        share * 100.0
    );
    assert!(
        share < 0.25,
        "{:.0}% of the deep rock is basalt -- that is a floor, not a dyke",
        share * 100.0
    );
}

#[test]
fn granite_caps_the_high_country_whatever_the_climate_says() {
    // The granite line: above it every rock cell is granite, in a
    // tundra or a taiga as much as under a peak. A ridge is one
    // rock however its top is painted, and a taiga hill that turned
    // to limestone thirty blocks up would be a boundary drawn by
    // the climate through the inside of a mountain.
    //
    // The high columns are found by sweeping the height field,
    // because a chunk whose middle is merely "mountains" -- which
    // starts twenty-two over the sea -- rarely has ground above the
    // line in it.
    let gen = WorldGen::new(1337);
    let mut chunks = std::collections::BTreeSet::new();
    for gx in (-1500..1500).step_by(23) {
        for gz in (-1500..1500).step_by(29) {
            if gen.height_at(gx, gz) >= SEA_LEVEL + 66 {
                chunks.insert((gx.div_euclid(TILE), gz.div_euclid(TILE)));
            }
        }
    }
    let mut checked = 0;
    for (cx, cz) in chunks.into_iter().take(8) {
        let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
        let (origin_x, origin_z) = (cx * TILE, cz * TILE);
        for lz in 0..CHUNK_SIZE_Z {
            for lx in 0..CHUNK_SIZE_X {
                let height = gen.height_at(origin_x + lx as i32, origin_z + lz as i32);
                // Over the highest the line can wander (`granite_from`
                // is fifty-five above the sea, give or take six).
                for y in (SEA_LEVEL + 62)..=height {
                    let id = block_kind(chunk.get(lx, y as usize, lz));
                    if is_rock(id) {
                        checked += 1;
                        assert_eq!(
                            id,
                            BLOCK_GRANITE,
                            "{} at y={y}, above the granite line",
                            crate::types::block_name(id)
                        );
                    }
                }
            }
        }
    }
    assert!(checked > 50, "only {checked} rock cells above the granite line");
}

#[test]
fn a_stratum_boundary_wanders_rather_than_lying_flat() {
    // The point of the noise: a bed of limestone eleven layers
    // thick everywhere is a sheet, and a sheet is the one thing a
    // stratum must not look like from inside a mine. Over a stretch
    // of one biome the thickness has to take several values, and
    // all of them inside the range the doc comment promises.
    let gen = WorldGen::new(7);
    let turf = Biome::Plains.surface();
    let mut thicknesses = std::collections::BTreeSet::new();
    for gx in (-600..600).step_by(9) {
        for gz in (-600..600).step_by(11) {
            let (rock, depth, _) = gen.stratum(gx, gz, Biome::Plains, turf);
            // Shale only in a vale of a world with landforms: see
            // `WorldGen::stratum`.
            let vale = gen.scale().landformed() && gen.rock_region(gx, gz) < -0.25;
            assert!(
                matches!(rock, BLOCK_LIMESTONE | crate::types::BLOCK_CHALK) || (vale && rock == crate::types::BLOCK_SHALE),
                "a meadow on {}",
                crate::types::block_name(rock)
            );
            assert!((8..=14).contains(&depth), "limestone {depth} layers thick");
            thicknesses.insert(depth);
        }
    }
    assert!(
        thicknesses.len() >= 4,
        "the limestone was only ever {thicknesses:?} layers thick -- a sheet"
    );
    let (rock, depth, _) = gen.stratum(0, 0, Biome::Desert, Biome::Desert.surface());
    assert!(matches!(rock, BLOCK_SANDSTONE | crate::types::BLOCK_QUARTZITE));
    assert!((6..=10).contains(&depth), "sandstone {depth} layers thick");
}

#[test]
fn ore_still_reaches_the_top_of_the_rock() {
    // Copper is a shallow ore -- `copper_country` puts it in the
    // top of the rock -- and the top of the rock is limestone or
    // granite now. Ore that only replaced stone would have moved
    // the first metal in the game a dozen layers down without
    // anybody deciding to; this pins it where it was.
    let gen = WorldGen::new(1337);
    let mut in_upper_rock = 0;
    for cx in -6..6 {
        for cz in -6..6 {
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            for y in (SEA_LEVEL as usize)..CHUNK_SIZE_Y {
                for lz in 0..CHUNK_SIZE_Z {
                    for lx in 0..CHUNK_SIZE_X {
                        if matches!(
                            block_kind(chunk.get(lx, y, lz)),
                            BLOCK_COPPER_ORE | BLOCK_COAL_ORE | BLOCK_TIN_ORE
                        ) {
                            in_upper_rock += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(in_upper_rock > 0, "no ore at all above sea level in 144 chunks");
}
