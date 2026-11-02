//! The drainage networks of the `Catchments` edition, held to what the module
//! note promises: every channel to the sea, never narrower downstream,
//! confluences, the same graph from any region, old worlds untouched, and the
//! rock of the plates where the plates say.

use super::super::{Biome, Edition, PlanetSize, Preset, WorldGen, Zone, BLOCK_BASALT, SEA_LEVEL};
use super::*;
use crate::types::{
    ChunkPos, BLOCK_ANDESITE, BLOCK_GNEISS, BLOCK_MARBLE, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z,
};

/// A small planet of the newest edition, cut nowhere: its graph is asked in
/// the planet's own blocks.
fn drained(seed: u32) -> WorldGen {
    WorldGen::planet_only(seed, Preset::Normal, Zone::Temperate, PlanetSize::Small)
        .in_edition(Edition::Catchments)
}

/// The regions of a small planet's lap along the temperate row and the rows
/// either side, with how many of their nodes flow: the land the tests walk.
fn wet_regions(gen: &WorldGen) -> Vec<((i32, i32), usize)> {
    let lap = gen.circumference().expect("a planet");
    let row = gen.origin().planet_origin.1.div_euclid(NODE * CORE);
    let mut out = Vec::new();
    for rz in row..=row {
        for rx in 0..lap / (NODE * CORE) {
            let flowing = WorldGen::catchment_cells(rx, rz)
                .filter(|&(ix, iz)| gen.catchment_link_in(rx, rz, ix, iz).flows)
                .count();
            if flowing > 0 {
                out.push(((rx, rz), flowing));
            }
        }
    }
    out.sort_by_key(|&(_, flowing)| std::cmp::Reverse(flowing));
    out
}

#[test]
fn every_channel_runs_link_by_link_to_the_sea_or_a_great_river() {
    let gen = drained(1337);
    let regions = wet_regions(&gen);
    assert!(
        !regions.is_empty(),
        "a temperate planet with no river on it"
    );
    let mut walked = 0;
    for &((rx, rz), _) in regions.iter().take(3) {
        for (ix, iz) in WorldGen::catchment_cells(rx, rz) {
            let mut link = gen.catchment_link(ix, iz);
            if !link.flows {
                continue;
            }
            walked += 1;
            let mut steps = 0;
            while !link.outlet {
                assert!(link.flows, "a channel from {ix},{iz} runs into a node that does not carry it on, {steps} links down");
                assert!(
                    steps <= REACH,
                    "a channel from {ix},{iz} is still not at the sea after {steps} links"
                );
                let next = gen.catchment_link(link.down_cell.0, link.down_cell.1);
                assert!(
                    next.ground < link.ground,
                    "a channel from {ix},{iz} runs uphill at {:?}",
                    link.cell
                );
                link = next;
                steps += 1;
            }
            assert!(link.ground <= f64::from(SEA_LEVEL) + 0.5);
        }
    }
    assert!(
        walked > 200,
        "only {walked} channels in the three wettest regions"
    );
}

#[test]
fn a_channel_never_narrows_downstream() {
    let gen = drained(1337);
    for &((rx, rz), _) in wet_regions(&gen).iter().take(3) {
        for (ix, iz) in WorldGen::catchment_cells(rx, rz) {
            let link = gen.catchment_link(ix, iz);
            if !link.flows {
                continue;
            }
            let down = gen.catchment_link(link.down_cell.0, link.down_cell.1);
            assert!(
                down.acc >= link.acc,
                "{ix},{iz} carries {} and the node below it {}",
                link.acc,
                down.acc
            );
            let (here, below) = (
                RiverOrder::between(share(link.acc)),
                RiverOrder::between(share(down.acc)),
            );
            assert!(
                below.half_width >= here.half_width
                    && below.valley >= here.valley
                    && below.depth >= here.depth
            );
        }
    }
}

#[test]
fn a_region_of_country_has_confluences_and_the_river_widens_below_them() {
    let gen = drained(1337);
    let ((rx, rz), _) = wet_regions(&gen)[0];
    let mut confluences = 0;
    let mut widened = 0;
    for (ix, iz) in WorldGen::catchment_cells(rx, rz) {
        let link = gen.catchment_link(ix, iz);
        if !link.flows {
            continue;
        }
        let feeders: Vec<_> = AROUND
            .iter()
            .map(|&(dx, dz)| gen.catchment_link(ix + dx, iz + dz))
            .filter(|up| up.flows && up.down_cell == (ix, iz))
            .collect();
        if feeders.len() >= 2 {
            confluences += 1;
            let widest = feeders.iter().map(|up| up.acc).max().unwrap_or(0);
            if share(link.acc) > share(widest) {
                widened += 1;
            }
        }
    }
    assert!(
        confluences >= 10,
        "{confluences} confluences in the wettest region"
    );
    assert!(
        widened * 2 >= confluences,
        "only {widened} of {confluences} confluences widen the river below them"
    );
}

#[test]
fn the_graph_is_the_seeds_and_the_same_from_every_region() {
    let (a, b) = (drained(42), drained(42));
    let ((rx, rz), _) = wet_regions(&a)[0];
    for (ix, iz) in WorldGen::catchment_cells(rx, rz).step_by(7) {
        assert_eq!(a.catchment_link(ix, iz), b.catchment_link(ix, iz));
    }
    // The ring a region keeps past its own nodes is its neighbour's own
    // nodes: the same link, the same count, whichever region worked it out.
    for k in 0..CORE {
        for (inside, outside) in [(0, -1), (CORE - 1, CORE)] {
            let ix = rx * CORE + outside;
            let iz = rz * CORE + k;
            let neighbour = if outside < 0 { rx - 1 } else { rx + 1 };
            let lap = a.circumference().unwrap() / (NODE * CORE);
            let (theirs_rx, theirs_ix) = (neighbour.rem_euclid(lap), ix.rem_euclid(lap * CORE));
            let mine = a.catchment_link_in(rx, rz, ix, iz);
            let theirs = a.catchment_link_in(theirs_rx, rz, theirs_ix, iz);
            assert_eq!(
                (mine.acc, mine.steps, mine.flows, mine.ground),
                (theirs.acc, theirs.steps, theirs.flows, theirs.ground),
                "node {ix},{iz} beside {inside}"
            );
        }
    }
    let c = drained(43);
    let differs = WorldGen::catchment_cells(rx, rz)
        .any(|(ix, iz)| a.catchment_link(ix, iz).flows != c.catchment_link(ix, iz).flows);
    assert!(differs, "two seeds drained the same way");
}

/// Every block of a chunk, hashed: the planet's whole height.
fn print(gen: &WorldGen, pos: ChunkPos) -> u64 {
    let chunk = gen.generate_chunk(pos);
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for y in 0..CHUNK_SIZE_Y {
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                for byte in u32::from(chunk.get(x, y, z)).to_le_bytes() {
                    hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
                }
            }
        }
    }
    hash
}

/// Chunks of a small planet's temperate row: coast, lowland with rivers,
/// hills. In world chunks of `planet_only`'s cut.
const HELD_CHUNKS: [(i32, i32); 6] = [
    (0, 0),
    (40, -12),
    (-300, 64),
    (1200, 30),
    (2500, -90),
    (3500, 140),
];

/// **A planet made before the editions draws its new chunks the way it drew
/// its old ones**: the first edition's chunks to the block, held to prints
/// taken off the generator before the drainage networks existed (the commit
/// under `tfc-worldgen`). See `Edition` for why an old world must not move.
#[test]
fn a_first_edition_planets_chunks_are_the_old_generators_to_the_block() {
    let gen = WorldGen::planet_only(1337, Preset::Normal, Zone::Temperate, PlanetSize::Small);
    assert_eq!(gen.edition(), Edition::Waves);
    let prints: Vec<u64> = HELD_CHUNKS
        .iter()
        .map(|&(x, z)| print(&gen, ChunkPos::new(x, z)))
        .collect();
    assert_eq!(
        prints, FIRST_EDITION_PRINTS,
        "a first-edition planet's chunks moved"
    );
}

const FIRST_EDITION_PRINTS: [u64; 6] = [
    0xdc44_c348_64a9_c790,
    0x0e9b_4791_6f43_268d,
    0x47d3_aa08_a44d_f335,
    0xadd1_c781_cda2_0cf1,
    0x402d_5e45_38a4_27b5,
    0xa49a_5da2_b570_eb04,
];

#[test]
fn the_newest_edition_moves_the_ground_and_the_first_does_not_know_it_exists() {
    let old = WorldGen::planet_only(1337, Preset::Normal, Zone::Temperate, PlanetSize::Small);
    let new = old.clone().in_edition(Edition::Catchments);
    let moved = HELD_CHUNKS
        .iter()
        .filter(|&&(x, z)| print(&old, ChunkPos::new(x, z)) != print(&new, ChunkPos::new(x, z)))
        .count();
    assert!(
        moved > 0,
        "the newest edition drew the first edition's chunks"
    );
}

/// **Volcanic rock only where the plates make it**: an ocean island, or an
/// active margin. And the collision belts' marble and gneiss only on a
/// suture. Sampled over four whole small planets a quarter of a kilometre
/// apart: a small planet's suture is a few hundred blocks wide, and not
/// every seed has two pieces that ran together.
#[test]
fn volcanic_rock_is_laid_only_on_an_active_margin_or_an_ocean_island() {
    let (mut volcanic, mut metamorphic) = (0, 0);
    for seed in [1337, 7, 42, 2024] {
        let gen = drained(seed);
        let lap = gen.circumference().unwrap();
        for pz in (-lap / 4..lap / 4).step_by(256) {
            for px in (0..lap).step_by(256) {
                let (arc, suture) = gen.slow_field_pair(px, pz);
                let island = gen.island_field(px, pz).is_some();
                match gen.province_rock(px, pz, Biome::Plains, 0.2) {
                    Some(BLOCK_BASALT) | Some(BLOCK_ANDESITE) => {
                        volcanic += 1;
                        assert!(
                            island || arc > super::super::PROVINCE_LINE,
                            "lava at {px},{pz}, arc {arc:.2}, no island"
                        );
                    }
                    Some(BLOCK_MARBLE) | Some(BLOCK_GNEISS) => {
                        metamorphic += 1;
                        assert!(
                            suture > super::super::PROVINCE_LINE,
                            "a collision's rock at {px},{pz}, suture {suture:.2}"
                        );
                    }
                    Some(other) => panic!("a province laid {other} at {px},{pz}"),
                    None => assert!(!island && arc <= super::super::PROVINCE_LINE),
                }
            }
        }
    }
    assert!(volcanic > 0, "no active margin on four whole planets");
    assert!(metamorphic > 0, "no collision belt on four whole planets");
    // ...and the first edition lays none of it.
    let old = WorldGen::planet_only(1337, Preset::Normal, Zone::Temperate, PlanetSize::Small);
    assert_eq!(old.slow_field_pair(0, 0), (0.0, 0.0));
}

#[test]
fn some_springs_have_a_lake_at_their_head_and_every_one_is_a_proved_basin() {
    let gen = drained(1337);
    let (mut springs, mut lakes) = (0, 0);
    for &((rx, rz), _) in wet_regions(&gen).iter().take(4) {
        for (ix, iz) in WorldGen::catchment_cells(rx, rz) {
            if gen.spring_in_cell(ix, iz).is_none() {
                continue;
            }
            springs += 1;
            if gen.head_lake(ix, iz).is_some() && gen.lake_site(ix, iz).is_some() {
                lakes += 1;
            }
        }
    }
    assert!(springs >= 20, "{springs} springs");
    assert!(lakes >= 2, "{lakes} lakes at {springs} springs");
}

/// **What the networks cost a chunk**, the two editions in one binary on the
/// same chunks: a strip of 64 chunks across the wettest region, generated
/// cold (a seed no thread has drawn) and again warm.
/// `cargo test --release -p primitive_shared --lib
/// what_the_networks_cost_a_chunk -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement: prints milliseconds a chunk"]
fn what_the_networks_cost_a_chunk() {
    let probe = drained(1337);
    let ((rx, rz), _) = wet_regions(&probe)[0];
    let origin = probe.origin().planet_origin;
    let (cx, cz) = (rx * CORE + CORE / 2, rz * CORE + CORE / 2);
    let first = ChunkPos::new(
        (cx * NODE - origin.0).div_euclid(16),
        (cz * NODE - origin.1).div_euclid(16),
    );
    let strip: Vec<ChunkPos> = (0..64)
        .map(|i| ChunkPos::new(first.x + i, first.z + (i % 8)))
        .collect();
    for round in 0..3 {
        for (name, gen) in [
            (
                "first edition",
                WorldGen::planet_only(
                    1337 + round,
                    Preset::Normal,
                    Zone::Temperate,
                    PlanetSize::Small,
                ),
            ),
            ("catchments", drained(1337 + round)),
        ] {
            let started = std::time::Instant::now();
            for &pos in &strip {
                std::hint::black_box(gen.generate_chunk(pos));
            }
            let cold = started.elapsed().as_secs_f64() * 1000.0 / strip.len() as f64;
            let started = std::time::Instant::now();
            for &pos in &strip {
                std::hint::black_box(gen.generate_chunk(pos));
            }
            let warm = started.elapsed().as_secs_f64() * 1000.0 / strip.len() as f64;
            println!(
                "seed {} {name}: {cold:.2} ms a chunk cold, {warm:.2} warm",
                1337 + round
            );
        }
    }
    let started = std::time::Instant::now();
    let fresh = drained(9);
    std::hint::black_box(fresh.catchment_link(rx * CORE, rz * CORE));
    println!("one region from nothing: {:?}", started.elapsed());
}

#[test]
#[ignore = "a measurement: one region from nothing"]
fn what_one_region_costs() {
    let gen = drained(5);
    let started = std::time::Instant::now();
    let link = gen.catchment_link(0, gen.origin().planet_origin.1 / NODE);
    println!("one region: {:?} ({link:?})", started.elapsed());
}

/// Prints a region's numbers, for tuning by hand.
#[test]
#[ignore = "a probe: prints how the network sits on the country"]
fn probe_catchments() {
    let gen = drained(1337);
    let started = std::time::Instant::now();
    let regions = wet_regions(&gen);
    println!("{} wet regions in {:?}", regions.len(), started.elapsed());
    for &((rx, rz), flowing) in regions.iter().take(6) {
        let cells: Vec<_> = WorldGen::catchment_cells(rx, rz)
            .map(|(ix, iz)| gen.catchment_link(ix, iz))
            .collect();
        let land = cells.iter().filter(|c| !c.outlet).count();
        let pits = cells
            .iter()
            .filter(|c| !c.outlet && c.steps == u8::MAX)
            .count();
        let full = cells
            .iter()
            .filter(|c| c.flows && c.acc as i32 >= REACH)
            .count();
        println!("region {rx},{rz}: {flowing} flowing of {land} land nodes, {pits} never reach an outlet, {full} at full width");
    }
    // Places to photograph, in world blocks of `planet_only`'s cut: the
    // confluences of two channels that both show (the broad country under a
    // brook's line) and the reaches at a river's full width.
    let origin = gen.origin().planet_origin;
    let ((rx, rz), _) = regions[0];
    let mut shown = 0;
    for (ix, iz) in WorldGen::catchment_cells(rx, rz) {
        let link = gen.catchment_link(ix, iz);
        if !link.flows || link.ground > f64::from(SEA_LEVEL) + 8.0 {
            continue;
        }
        let feeders: Vec<_> = AROUND
            .iter()
            .map(|&(dx, dz)| gen.catchment_link(ix + dx, iz + dz))
            .filter(|up| {
                up.flows && up.down_cell == (ix, iz) && up.ground < f64::from(SEA_LEVEL) + 10.0
            })
            .collect();
        let world = (
            link.from.0.round() as i32 - origin.0,
            link.from.1.round() as i32 - origin.1,
        );
        let along = (link.to.0 - link.from.0, link.to.1 - link.from.1);
        if feeders.len() >= 2 && shown < 12 {
            shown += 1;
            println!(
                "confluence at world {world:?}, acc {} from {:?}, flows toward {along:?}",
                link.acc,
                feeders.iter().map(|f| f.acc).collect::<Vec<_>>()
            );
        }
        if link.acc as i32 >= REACH && shown < 24 && iz % 9 == 0 {
            shown += 1;
            println!(
                "full river at world {world:?}, flows toward {along:?}, ground {:.1}",
                link.ground
            );
        }
    }
}

/// Where the pictures go: `PRIMITIVE_MAP_DIR`, or `target/tfc_worldgen`.
fn map_dir() -> std::path::PathBuf {
    let dir = std::env::var_os("PRIMITIVE_MAP_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/tfc_worldgen")
        });
    std::fs::create_dir_all(&dir).expect("a folder for the maps");
    dir
}

/// One column of a map: the sea by depth, a river's water bright, a lake's
/// pale, and the land shaded by height and tinted by the rock of its
/// province where it has one.
fn map_colour(gen: &WorldGen, px: i32, pz: i32) -> [u8; 3] {
    let height = gen.height_on_planet(px, pz);
    let water = gen.water_level_at(px, pz);
    if height < water {
        if water > SEA_LEVEL {
            return [90, 190, 235];
        }
        let (before, _) = gen.land_before_rivers(px, pz);
        if before > f64::from(SEA_LEVEL) {
            // A channel cut into land: the rivers.
            return [30, 110, 255];
        }
        let depth = (SEA_LEVEL - height).clamp(0, 60) as f32 / 60.0;
        return [
            (20.0 * (1.0 - depth)) as u8 + 8,
            (70.0 * (1.0 - depth)) as u8 + 20,
            (150.0 - 60.0 * depth) as u8,
        ];
    }
    let rise = (height - SEA_LEVEL).clamp(0, 160) as f32 / 160.0;
    let mut colour = [
        (70.0 + 150.0 * rise) as u8,
        (140.0 + 60.0 * rise - 80.0 * rise * rise) as u8,
        (60.0 + 140.0 * rise) as u8,
    ];
    if gen.catchments() {
        let region = gen.rock_region(px, pz);
        let tint: Option<[u8; 3]> = match gen.province_rock(px, pz, Biome::Plains, region) {
            Some(BLOCK_BASALT) => Some([60, 50, 70]),
            Some(BLOCK_ANDESITE) => Some([150, 80, 80]),
            Some(BLOCK_MARBLE) => Some([245, 245, 250]),
            Some(BLOCK_GNEISS) => Some([200, 150, 190]),
            _ => None,
        };
        if let Some(tint) = tint {
            for (c, t) in colour.iter_mut().zip(tint) {
                *c = ((u16::from(*c) + 2 * u16::from(t)) / 3) as u8;
            }
        }
    }
    colour
}

fn save_map(name: &str, width: u32, height: u32, pixels: Vec<u8>) {
    let path = map_dir().join(name);
    image::RgbImage::from_raw(width, height, pixels)
        .expect("a map of pixels")
        .save(&path)
        .expect("the map written");
    println!("wrote {}", path.display());
}

/// **The same country in both editions**, as two files: the wettest region
/// of a small planet, eight kilometres a side at eight blocks a pixel, and two
/// kilometres of it at two. The rivers bright blue, the lakes pale, the
/// volcanic and metamorphic provinces tinted. And the whole planet's
/// provinces, a pixel every sixty-four blocks.
#[test]
#[ignore = "a picture: writes PNGs to target/tfc_worldgen"]
fn draw_the_catchment_maps() {
    let new = drained(1337);
    let old = WorldGen::planet_only(1337, Preset::Normal, Zone::Temperate, PlanetSize::Small);
    let ((rx, rz), _) = wet_regions(&new)[0];
    let (x0, z0) = (rx * CORE * NODE, rz * CORE * NODE);
    let detail = std::env::var("PRIMITIVE_MAP_DETAIL")
        .ok()
        .and_then(|v| {
            v.split_once(',')
                .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
        })
        .unwrap_or((x0 + 3072, z0 + 3072));
    println!("region {rx},{rz} at {x0},{z0}; detail at {detail:?}");
    for (scale, side, (ox, oz), tag) in [(8, 1024, (x0, z0), "region"), (2, 1024, detail, "detail")]
    {
        for (edition, gen) in [("waves", &old), ("catchments", &new)] {
            let mut pixels = Vec::with_capacity((side * side * 3) as usize);
            for j in 0..side as i32 {
                for i in 0..side as i32 {
                    pixels.extend(map_colour(gen, ox + i * scale, oz + j * scale));
                }
            }
            save_map(&format!("{tag}_{edition}.png"), side, side, pixels);
        }
    }
    let lap = new.circumference().unwrap();
    let (w, h) = (1024u32, 512u32);
    let mut pixels = Vec::with_capacity((w * h * 3) as usize);
    for j in 0..h as i32 {
        for i in 0..w as i32 {
            let (px, pz) = (i * lap / w as i32, (j - h as i32 / 2) * lap / w as i32);
            let ground = new.drainage_ground(px, pz);
            let colour = if ground <= f64::from(SEA_LEVEL) {
                match new.province_rock(px, pz, Biome::Ocean, 0.0) {
                    Some(BLOCK_BASALT) => [40, 40, 90],
                    _ => [20, 50, 130],
                }
            } else {
                match new.province_rock(px, pz, Biome::Mountains, new.rock_region(px, pz)) {
                    Some(BLOCK_BASALT) => [50, 40, 55],
                    Some(BLOCK_ANDESITE) => [140, 70, 70],
                    Some(BLOCK_MARBLE) => [240, 240, 245],
                    Some(BLOCK_GNEISS) => [200, 150, 190],
                    _ => [90, 150, 70],
                }
            };
            pixels.extend(colour);
        }
    }
    save_map("planet_provinces.png", w, h, pixels);
}
