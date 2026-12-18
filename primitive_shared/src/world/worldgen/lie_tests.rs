//! The land cover following the ground, held to what the module note
//! promises: a gallery along a river through dry country, a bog in the floor
//! of a closed hollow and not on its rim, and no other world touched.

use super::super::catchments::NODE;
use super::super::{Biome, Edition, PlanetSize, Preset, WorldGen, Zone, SEA_LEVEL};
use super::*;

/// A small planet of the newest edition, cut nowhere: asked in the planet's
/// own blocks.
fn drained(seed: u32) -> WorldGen {
    WorldGen::planet_only(seed, Preset::Normal, Zone::Temperate, PlanetSize::Small).in_edition(Edition::Catchments)
}

/// The rows of nodes a test walks: every fourth row of one row of drainage
/// regions -- the one from the equator to forty-five degrees north on a
/// small planet, the tropics, the dry belt and the warm temperate country --
/// between two latitudes, as node indices.
///
/// **One row of regions and no more**, round the whole lap: a region is
/// seconds of work in a release build (`catchments::what_one_region_costs`)
/// and a test that walked every latitude built forty of them a seed, which
/// was a quarter of an hour on six threads. Eight regions a seed, shared by
/// every test here through the process's store, is what a debug run can pay.
fn node_rows(gen: &WorldGen, band: (f64, f64)) -> Vec<i32> {
    (-64..0)
        .step_by(4)
        .filter(|&iz| {
            let degrees = gen.degrees_north(iz * NODE).abs();
            (band.0..band.1).contains(&degrees)
        })
        .collect()
}

/// The seeds every test here walks: two, for the reason `node_rows` gives.
const SEEDS: [u32; 2] = [1337, 4242];

/// **The desert poplar grows only by water in dry country**: on the banks
/// of the dry belt's channels some trees are poplars, and every column a
/// poplar would root in is in a gallery with the climate's own rain under
/// `POPLAR_DRY` -- while the banks of wet country keep their oaks and
/// willows.
#[test]
fn the_poplar_grows_only_by_water_in_dry_country() {
    let (mut dry_banks, mut wet_banks, mut far) = ((0usize, 0usize), (0usize, 0usize), 0usize);
    for seed in SEEDS {
        let gen = drained(seed);
        let lap = gen.circumference().unwrap();
        for iz in node_rows(&gen, (10.0, 56.0)) {
            for ix in 0..lap / NODE {
                for k in 0..16 {
                    let roll = super::super::hash2(ix * 31 + k, iz, 0x9091A);
                    let px = ix * NODE + (roll % NODE as u32) as i32;
                    let pz = iz * NODE + ((roll >> 8) % NODE as u32) as i32;
                    let height = gen.height_on_planet(px, pz);
                    if height <= SEA_LEVEL + 2 || height < gen.water_level_at(px, pz) {
                        continue;
                    }
                    let poplar = gen.poplar_at(px, pz, height);
                    let near = gen.catchment_reach(px, pz).is_some_and(|reach| reach.distance <= NEAR);
                    let dry = gen.humidity(px, pz) < POPLAR_DRY;
                    if poplar && near && dry_banks.0 < 3 {
                        println!("a poplar bank at {px},{pz}, {height} high");
                    }
                    if poplar {
                        let gallery = gen.lay(px, pz, height).map_or(0.0, |lay| lay.gallery);
                        assert!(gallery >= POPLAR_GALLERY, "a poplar off the water at {px},{pz}: gallery {gallery}");
                        assert!(dry, "a poplar in wet country at {px},{pz}");
                    }
                    if !near {
                        far += usize::from(poplar);
                        continue;
                    }
                    let bank = if dry { &mut dry_banks } else { &mut wet_banks };
                    bank.0 += usize::from(poplar);
                    bank.1 += 1;
                }
            }
        }
    }
    println!("poplar banks (poplar columns, columns): dry {dry_banks:?}, wet {wet_banks:?}; on the watersheds {far}");
    assert!(dry_banks.0 >= 10, "too few poplar banks in dry country: {dry_banks:?}");
    assert_eq!(wet_banks.0, 0, "a poplar on a wet country's bank");
}

/// A column's biome with the ground's say and without it.
fn both_biomes(gen: &WorldGen, px: i32, pz: i32) -> (Biome, Biome) {
    (gen.biome_on_planet(px, pz), without_the_ground(|| gen.biome_on_planet(px, pz)))
}

/// Tree roots, and columns, near the channels and on the watersheds of
/// country the climate alone makes `dry` (steppe, or desert): `(near, far)`,
/// each `(trees, columns)`. Near is within `NEAR` blocks of a channel's middle
/// line; far is where no channel of the network reaches.
const NEAR: f64 = 40.0;
fn trees_by_the_water(dry: Biome) -> ((usize, usize), (usize, usize)) {
    let (mut near, mut far) = ((0, 0), (0, 0));
    for seed in SEEDS {
        let gen = drained(seed);
        let lap = gen.circumference().unwrap();
        for iz in node_rows(&gen, (12.0, 56.0)) {
            for ix in 0..lap / NODE {
                // A sample of country round each node: a few columns on a
                // jittered grid, near and far.
                for k in 0..12 {
                    let roll = super::super::hash2(ix * 31 + k, iz, 0x5EED);
                    let px = ix * NODE + (roll % NODE as u32) as i32;
                    let pz = iz * NODE + ((roll >> 8) % NODE as u32) as i32;
                    let height = gen.height_on_planet(px, pz);
                    if height <= SEA_LEVEL + 2 || height < gen.water_level_at(px, pz) {
                        continue;
                    }
                    let (with, without) = both_biomes(&gen, px, pz);
                    if without != dry {
                        continue;
                    }
                    let tree = usize::from(gen.tree_at(px, pz, with));
                    match gen.catchment_reach(px, pz) {
                        Some(reach) if reach.distance <= NEAR => {
                            near.0 += tree;
                            near.1 += 1;
                        }
                        None => {
                            far.0 += tree;
                            far.1 += 1;
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    (near, far)
}

#[test]
fn trees_grow_denser_within_forty_blocks_of_a_river_in_steppe_than_on_the_watershed() {
    let ((near_trees, near), (far_trees, far)) = trees_by_the_water(Biome::Steppe);
    println!("steppe: {near_trees} trees in {near} columns by the water, {far_trees} in {far} on the watersheds");
    assert!(near >= 40 && far >= 400, "too little steppe to say: {near} near, {far} far");
    let (near_rate, far_rate) = (near_trees as f64 / near as f64, far_trees as f64 / far as f64);
    assert!(near_rate > 0.02, "a gallery is a wood: {near_rate:.4} roots a column");
    assert!(near_rate > 5.0 * far_rate, "by the water {near_rate:.4}, on the watershed {far_rate:.4}");
}

#[test]
fn a_desert_river_runs_through_a_ribbon_of_green() {
    let mut by_the_water = (0usize, 0usize);
    for seed in SEEDS {
        let gen = drained(seed);
        let lap = gen.circumference().unwrap();
        for iz in node_rows(&gen, (10.0, 40.0)) {
            for ix in 0..lap / NODE {
                // Columns scattered over the node's cell, kept where they
                // stand on a channel's floodplain: past its bank, within a
                // brook's gallery of it by the network's own reckoning, and
                // a block or two over the water.
                for k in 0..24 {
                    let roll = super::super::hash2(ix * 31 + k, iz, 0xDE5E);
                    let px = ix * NODE + (roll % NODE as u32) as i32;
                    let pz = iz * NODE + ((roll >> 8) % NODE as u32) as i32;
                    let Some(reach) = gen.catchment_reach(px, pz) else { continue };
                    let half = BROOK.half_width + (RIVER.half_width - BROOK.half_width) * reach.share;
                    if reach.fade < 0.9 || reach.distance < half + 1.0 || reach.distance > half + 8.0 {
                        continue;
                    }
                    let height = gen.height_on_planet(px, pz);
                    if height <= SEA_LEVEL + 2 || height > SEA_LEVEL + 4 || height < gen.water_level_at(px, pz) {
                        continue;
                    }
                    let (with, without) = both_biomes(&gen, px, pz);
                    if without == Biome::Desert && gen.sand_sea(px, pz) <= 0.0 {
                        by_the_water.1 += 1;
                        by_the_water.0 += usize::from(with != Biome::Desert);
                    }
                }
            }
        }
    }
    println!("{} of {} desert banks green", by_the_water.0, by_the_water.1);
    assert!(by_the_water.1 >= 10, "too few desert rivers to say: {}", by_the_water.1);
    assert!(by_the_water.0 * 4 >= by_the_water.1 * 3, "{} of {} desert banks green", by_the_water.0, by_the_water.1);
}

/// The pits of a planet's broad country between two latitudes: nodes of land
/// whose eight neighbours none of them is lower. `(x, z)` in planet blocks.
fn pits(gen: &WorldGen, band: (f64, f64)) -> Vec<(i32, i32)> {
    let lap = gen.circumference().unwrap();
    let mut out = Vec::new();
    for iz in node_rows(gen, band) {
        for ix in 0..lap / NODE {
            let link = gen.catchment_link(ix, iz);
            if !link.outlet && link.down_cell == link.cell && link.ground > f64::from(SEA_LEVEL) + 6.0 {
                out.push((link.from.0.round() as i32, link.from.1.round() as i32));
            }
        }
    }
    out
}

#[test]
fn a_closed_basins_floor_is_bog_or_marsh_more_often_than_its_rim() {
    let (mut floor, mut rim) = ((0usize, 0usize), (0usize, 0usize));
    let mut count = 0;
    for seed in SEEDS {
        let gen = drained(seed);
        for (x, z) in pits(&gen, (0.0, 66.0)) {
            count += 1;
            let tally = |px: i32, pz: i32, into: &mut (usize, usize)| {
                let height = gen.height_on_planet(px, pz);
                if height <= SEA_LEVEL + 2 || height < gen.water_level_at(px, pz) {
                    return;
                }
                into.1 += 1;
                into.0 += usize::from(matches!(gen.biome_on_planet(px, pz), Biome::Bog | Biome::Swamp));
            };
            for k in 0..16 {
                let angle = f64::from(k) * std::f64::consts::TAU / 16.0;
                let at = |radius: f64| (x + (radius * angle.cos()) as i32, z + (radius * angle.sin()) as i32);
                for radius in [12.0, 36.0] {
                    let (px, pz) = at(radius);
                    tally(px, pz, &mut floor);
                }
                let (px, pz) = at(2.5 * f64::from(NODE));
                tally(px, pz, &mut rim);
            }
        }
    }
    println!("{count} pits: floor {}/{} bog or marsh, rim {}/{}", floor.0, floor.1, rim.0, rim.1);
    assert!(floor.1 >= 100 && rim.1 >= 100, "too few hollows to say");
    let (floor_rate, rim_rate) = (floor.0 as f64 / floor.1 as f64, rim.0 as f64 / rim.1 as f64);
    // Not most floors: half of these hollows lie in the dry belt, whose
    // floors are dry (`lie::SUMP_ARID`).
    assert!(floor_rate > 2.5 * rim_rate && floor_rate > 0.08, "floor {floor_rate:.3}, rim {rim_rate:.3}");
}

#[test]
fn the_ground_has_no_say_on_a_first_edition_planet() {
    let old = WorldGen::planet_only(1337, Preset::Normal, Zone::Temperate, PlanetSize::Small).in_edition(Edition::Waves);
    let lap = old.circumference().unwrap();
    for i in 0..64 {
        let (px, pz) = (i * lap / 64, (i % 8 - 4) * 512 + old.origin().planet_origin.1);
        assert_eq!(old.lay(px, pz, old.height_on_planet(px, pz)), None);
    }
}

/// How the ground changes the biomes of the newest edition: the share of
/// each biome of land with and without it, over the temperate and dry rows
/// of a few small planets. For tuning by hand.
#[test]
#[ignore = "a probe: prints the biome shares with and without the ground's say"]
fn probe_the_ground_cover() {
    use std::collections::BTreeMap;
    let (mut with, mut without) = (BTreeMap::new(), BTreeMap::new());
    let mut land = 0usize;
    let mut relief = Vec::new();
    for seed in SEEDS {
        let gen = drained(seed);
        let lap = gen.circumference().unwrap();
        for iz in node_rows(&gen, (0.0, 70.0)) {
            for ix in 0..lap / NODE {
                let (px, pz) = (ix * NODE + 37, iz * NODE + 91);
                let height = gen.height_on_planet(px, pz);
                if height <= SEA_LEVEL + 2 || height < gen.water_level_at(px, pz) {
                    continue;
                }
                land += 1;
                let (a, b) = both_biomes(&gen, px, pz);
                *with.entry(format!("{a:?}")).or_insert(0usize) += 1;
                *without.entry(format!("{b:?}")).or_insert(0usize) += 1;
                let lie = gen.catchment_lie(px, pz);
                relief.push(f64::from(height) - lie.ground);
            }
        }
    }
    relief.sort_by(f64::total_cmp);
    let q = |p: f64| relief[((relief.len() - 1) as f64 * p) as usize];
    println!("{land} land columns; relief over the broad country p10 {:.1} p50 {:.1} p90 {:.1}", q(0.1), q(0.5), q(0.9));
    for (name, n) in &without {
        println!("{name:>12}: {:5.1}% -> {:5.1}%", 100.0 * *n as f64 / land as f64, 100.0 * *with.get(name).unwrap_or(&0) as f64 / land as f64);
    }
    for (name, n) in &with {
        if !without.contains_key(name) {
            println!("{name:>12}:   new -> {:5.1}%", 100.0 * *n as f64 / land as f64);
        }
    }
}

/// The colour of a biome on the land-cover maps: the overview's, so the
/// maps read as the planet's own.
fn cover_colour(gen: &WorldGen, px: i32, pz: i32) -> [u8; 3] {
    let height = gen.height_on_planet(px, pz);
    let water = gen.water_level_at(px, pz);
    if height < water {
        return if water > SEA_LEVEL { [90, 190, 235] } else if gen.biome_on_planet(px, pz) == Biome::River { [30, 110, 255] } else { [20, 50, 120] };
    }
    let cell = super::super::PlanetCell {
        latitude: 0.0,
        longitude: 0.0,
        height,
        land: true,
        biome: gen.biome_on_planet(px, pz),
        temperature: 0.5,
        rainfall: 0.5,
        rocky: false,
    };
    super::super::overview_colour(&cell)
}

/// **The land cover of one stretch of country with and without the
/// ground's say**: `PRIMITIVE_MAP_AT="x,z"` planet blocks of a small planet
/// of seed `PRIMITIVE_MAP_SEED` (1337), eight kilometres a side at eight
/// blocks a pixel and two kilometres at two, as `cover_<scale>_before.png`
/// and `cover_<scale>_after.png`, north up.
#[test]
#[ignore = "a picture: writes PNGs to target/worldgen_climate"]
fn draw_the_ground_cover_with_and_without_the_ground() {
    let seed = std::env::var("PRIMITIVE_MAP_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1337);
    let gen = drained(seed);
    let at = std::env::var("PRIMITIVE_MAP_AT").expect("PRIMITIVE_MAP_AT=\"x,z\" in planet blocks");
    let (x, z) = at.split_once(',').map(|(a, b)| (a.trim().parse::<i32>().unwrap(), b.trim().parse::<i32>().unwrap())).unwrap();
    let tag = std::env::var("PRIMITIVE_MAP_TAG").unwrap_or_default();
    for (scale, side) in [(8, 1024), (2, 1024)] {
        let (ox, oz) = (x - scale * side / 2, z - scale * side / 2);
        for (when, off) in [("before", true), ("after", false)] {
            let mut pixels = Vec::with_capacity((side * side * 3) as usize);
            for j in 0..side {
                for i in 0..side {
                    let (px, pz) = (ox + i * scale, oz + (side - 1 - j) * scale);
                    pixels.extend(if off { without_the_ground(|| cover_colour(&gen, px, pz)) } else { cover_colour(&gen, px, pz) });
                }
            }
            super::super::gyres::tests::save_map(&format!("cover{tag}_{scale}_{when}.png"), side as u32, side as u32, pixels);
        }
    }
}

/// Places worth a map or a photograph: for small planets, the nodes of a
/// river through country the climate alone makes steppe or desert, and the
/// pits whose floors the ground makes a bog. Printed in planet blocks and in
/// the world blocks of `planet_only`'s cut.
#[test]
#[ignore = "a probe: prints where the galleries and the bogs are"]
fn probe_where_the_galleries_and_bogs_are() {
    for seed in SEEDS {
        let gen = drained(seed);
        let origin = gen.origin().planet_origin;
        let lap = gen.circumference().unwrap();
        let mut shown = (0, 0);
        for iz in node_rows(&gen, (10.0, 60.0)) {
            for ix in 0..lap / NODE {
                let link = gen.catchment_link(ix, iz);
                let (x, z) = (link.from.0.round() as i32, link.from.1.round() as i32);
                if link.flows && link.acc >= 20 && shown.0 < 6 {
                    let (ax, az) = (link.to.0 - link.from.0, link.to.1 - link.from.1);
                    let (px, pz) = (x - (az * 0.4) as i32, z + (ax * 0.4) as i32);
                    let (with, without) = both_biomes(&gen, px, pz);
                    if matches!(without, Biome::Steppe | Biome::Desert) && with != without {
                        shown.0 += 1;
                        println!("seed {seed} river through {without:?} at planet {x},{z} world {},{} flows {ax:.0},{az:.0}", x - origin.0, z - origin.1);
                    }
                }
                if !link.outlet && link.down_cell == link.cell && shown.1 < 6 {
                    if let (Biome::Bog | Biome::Swamp, before) = both_biomes(&gen, x, z) {
                        shown.1 += 1;
                        println!("seed {seed} {before:?} hollow at planet {x},{z} world {},{} ground {:.0}", x - origin.0, z - origin.1, link.ground);
                    }
                }
            }
        }
    }
}
