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
    drained_in(seed, Edition::Catchments)
}

/// `drained` in an edition: the great rivers' tests run on the globe too.
fn drained_in(seed: u32, edition: Edition) -> WorldGen {
    WorldGen::planet_only(seed, Preset::Normal, Zone::Temperate, PlanetSize::Small).in_edition(edition)
}

/// The seeds and editions the great rivers' graph is held to: two small
/// planets, as a cylinder and as a globe (`trunks`, "On a globe").
const RIVER_PLANETS: [(u32, Edition); 4] =
    [(1337, Edition::Catchments), (42, Edition::Catchments), (1337, Edition::Globe), (42, Edition::Globe)];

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
            assert!(link.outlet);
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
    // **Without the cave forms** (`cave_forms`), which every planet grows in
    // its caves whatever its edition -- a choice of their own, made after
    // these prints were taken, which moved the third of them. What is held
    // here is that the editions keep apart, not that the caves stand still.
    let gen = WorldGen::planet_only(1337, Preset::Normal, Zone::Temperate, PlanetSize::Small).with_cave_forms(false);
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
    // Taken again when a lip of any ground was let hold what roots in it
    // (`types::can_grow_on`): this chunk is dry country, and its bushes
    // stood on a whole block each beside the sand's lips. A content change
    // every edition takes, as the cave forms are; the other five did not
    // move.
    0x1c29_7b82_d10a_f1dd,
    0xa49a_5da2_b570_eb04,
];

/// **Every edition before the newest draws its chunks to the block as it
/// did**: the first edition to the prints taken before the drainage
/// networks, and the `Catchments` edition to the prints taken off the
/// generator the commit before the `Globe` edition was added (`Edition`,
/// ordered). The globe changed the gates from `==` to `>=` and gave the
/// caches a third key; either done wrong is a world with edits in it whose
/// unexplored chunks no longer meet its explored ones.
#[test]
fn every_older_edition_draws_its_chunks_to_the_block_as_before() {
    let first = WorldGen::planet_only(1337, Preset::Normal, Zone::Temperate, PlanetSize::Small).with_cave_forms(false);
    let second = first.clone().in_edition(Edition::Catchments);
    let prints = |gen: &WorldGen| HELD_CHUNKS.iter().map(|&(x, z)| print(gen, ChunkPos::new(x, z))).collect::<Vec<u64>>();
    let (first, second) = (prints(&first), prints(&second));
    assert_eq!(first, FIRST_EDITION_PRINTS, "a first-edition planet's chunks moved");
    assert_eq!(second, CATCHMENTS_EDITION_PRINTS, "a Catchments planet's chunks moved");
}

/// Taken off `globe-measure` merged into `worldgen-all-fix` (90a0a0e2), the
/// last commit with two editions. The first, second, fourth and sixth are
/// the first edition's own prints: the networks moved nothing in them.
const CATCHMENTS_EDITION_PRINTS: [u64; 6] = [
    0xdc44_c348_64a9_c790,
    0x0e9b_4791_6f43_268d,
    0xfe6c_bb06_5913_bbe6,
    0xadd1_c781_cda2_0cf1,
    // Taken again with the first edition's fifth, for the plants on lips of
    // dry ground (`types::can_grow_on`): the same chunk, the same bushes.
    0x87eb_4783_59ac_3c6e,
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
    // The planet's great rivers first, which a world builds once, and then
    // one region on top of them, which a player walking in finds.
    let started = std::time::Instant::now();
    let fresh = drained(9);
    std::hint::black_box(fresh.trunk_nodes());
    let great = started.elapsed();
    let started = std::time::Instant::now();
    std::hint::black_box(fresh.catchment_link(rx * CORE, rz * CORE));
    println!("the planet's great rivers from nothing: {great:?}; one region on them: {:?}", started.elapsed());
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
    // **The great rivers over the whole planet, in both editions**: the
    // broad country and the great river's channel cut into it -- the waves'
    // zero lines, or the continents' drainage -- thirty-two blocks a pixel
    // from pole to pole.
    let (w, h) = (2048u32, 1024u32);
    for (edition, gen) in [("waves", &old), ("catchments", &new)] {
        let south = -3 * lap / 8;
        let points: Vec<(i32, i32)> = (0..h as i32)
            .flat_map(|j| (0..w as i32).map(move |i| (i * lap / w as i32, south + j * lap / w as i32)))
            .collect();
        let pixels: Vec<u8> = super::in_parallel(&points, |&(px, pz)| planet_pixel(gen, px, pz))
            .into_iter()
            .flatten()
            .collect();
        save_map(&format!("planet_rivers_{edition}.png"), w, h, pixels);
    }
}

/// One pixel of the planet's river map: the sea by depth, the land by
/// height, and a great river's channel bright.
fn planet_pixel(gen: &WorldGen, px: i32, pz: i32) -> [u8; 3] {
    let ground = gen.broad_ground(px, pz);
    if ground <= f64::from(SEA_LEVEL) {
        let depth = ((f64::from(SEA_LEVEL) - ground) / 60.0).clamp(0.0, 1.0);
        return [(20.0 * (1.0 - depth)) as u8 + 8, (70.0 * (1.0 - depth)) as u8 + 20, (150.0 - 60.0 * depth) as u8];
    }
    let channel = if gen.catchments() {
        gen.network_cut(Network::Trunk, px, pz, ground).1.channel
    } else {
        gen.river(&super::super::landforms::LANDFORM_RIVERS[0], px, pz, ground).channel
    };
    if channel > 0.2 {
        return [30, 110, 255];
    }
    let rise = ((ground - f64::from(SEA_LEVEL)) / 160.0).clamp(0.0, 1.0);
    [(70.0 + 150.0 * rise) as u8, (140.0 + 60.0 * rise - 80.0 * rise * rise) as u8, (60.0 + 140.0 * rise) as u8]
}

/// **Everything the edition draws, on one map**: the whole small planet pole
/// to pole and the wettest region of it, eight kilometres at eight blocks a
/// pixel -- the region the valleys' relief maps draw -- coloured by the
/// biome the column really gets (the currents' climate and the ground's say
/// in it, `gyres` and `lie`), shaded by the real ground (valleys, deltas,
/// troughs, cones), the rivers, the lakes and the deltas bright, the ice's
/// country paled by how much of it lay under the ice, the volcanoes' rock
/// dark. The four lines were drawn apart, on four branches; this is the one
/// picture that says they agree. `PRIMITIVE_MAP_DIR` for the folder.
#[test]
#[ignore = "a picture: writes PNGs to target/tfc_worldgen"]
fn draw_the_whole_edition() {
    let gen = drained(map_seed());
    let lap = gen.circumference().unwrap();
    let ((rx, rz), _) = wet_regions(&gen)[0];
    let (x0, z0) = (rx * CORE * NODE, rz * CORE * NODE);
    println!("region {rx},{rz} at {x0},{z0}");
    let pole = lap / 4;
    for (name, (ox, oz), (w, h), scale) in [
        ("whole_planet.png", (0, -pole), (1024, 512), lap / 1024),
        ("whole_region.png", (x0, z0), (1024, 1024), 8),
    ] {
        // One row and one column past the edge, for the shading.
        let points: Vec<(i32, i32)> =
            (0..=h).flat_map(|j| (0..=w).map(move |i| ((ox + i * scale).rem_euclid(lap), oz + j * scale))).collect();
        let cells = super::in_parallel(&points, |&(x, z)| whole_cell(&gen, x, z));
        let at = |i: i32, j: i32| cells[(j * (w + 1) + i) as usize];
        let mut pixels = Vec::with_capacity((w * h * 3) as usize);
        for j in 0..h {
            for i in 0..w {
                let (height, colour, shaded) = at(i, j);
                let shade = if shaded {
                    let fall = (at(i + 1, j).0 - height) + (at(i, j + 1).0 - height);
                    (1.0 + 2.2 * fall as f32 / scale as f32).clamp(0.45, 1.5)
                } else {
                    1.0
                };
                pixels.extend(colour.map(|c| (f32::from(c) * shade).clamp(0.0, 255.0) as u8));
            }
        }
        save_map(name, w as u32, h as u32, pixels);
    }
}

/// **What the straight ridges across the ice of `draw_the_whole_edition`'s
/// region are**, term by term in both editions along a row across two of
/// them: a range's crest standing through the sheet (`ranges` sixty blocks
/// at the crest, the basin and the coast the same in both), which the first
/// edition let down only where its great river's gap crossed it (`gap` 0.99).
#[test]
#[ignore = "a probe: the ridges under the ice of the whole region's map"]
fn probe_ridges_under_the_ice() {
    let gen = drained(map_seed());
    let lap = gen.circumference().unwrap();
    let ((rx, rz), _) = wet_regions(&gen)[0];
    let (x0, z0) = (rx * CORE * NODE, rz * CORE * NODE);
    let old = gen.clone().in_edition(Edition::Waves);
    for j in [700] {
        let z = z0 + j * 8;
        println!("row {j}: {:.1} deg", gen.degrees_north(z));
        for i in (360..460).step_by(4).chain((600..700).step_by(4)) {
            let x = (x0 + i * 8).rem_euclid(lap);
            for (name, g) in [("new", &gen), ("old", &old)] {
                let basin = g.basin(x, z);
                let open = g.open_sea(x, z, basin);
                let highland = g.highland(x, z);
                let base = g.coast_profile(open, basin);
                let land = smoothstep(f64::from(SEA_LEVEL) + 1.0, f64::from(SEA_LEVEL) + 7.0, base);
                let r = g.planet_ranges(x, z, highland, land).unwrap_or_default();
                let (plain, hill) = g.landform(x, z, highland);
                println!(
                    "    {name}: basin {basin:.3} open {open:.3} base {base:.1} highland {highland:.2} ranges {:.1} massif {:.2} piedmont {:.2} gap {:.2} plain {plain:.2} hill {hill:.2} rolling {:.1}",
                    r.height, r.massif, r.piedmont, r.gap, g.rolling(x, z, highland)
                );
            }
            let highland = gen.highland(x, z);
            let ranged = gen.planet_ranges(x, z, highland, 1.0).map_or(0.0, |r| r.height);
            let country = gen.slow_field(x, z, super::super::scale::SLOW_RANGES);
            println!(
                "  i {i}: height {} old {} laid {:.1} ranges {ranged:.1} belt {:.1} glaciation {:.2} cap {:.2} highland {highland:.2} country {country:.2}",
                gen.height_on_planet(x, z),
                old.height_on_planet(x, z),
                gen.laid_land(x, z).0,
                gen.belt_uplift(highland),
                gen.glaciation(x, z),
                gen.polar_cap(x, z),
            );
        }
    }
}

#[test]
#[ignore = "a probe: the wet bank and the ring on the ice"]
fn probe_wet_bank_and_ring() {
    let gen = drained(1337);
    let show = |name: &str, x: i32, z: i32| {
        let trunk = gen.trunk_reach(x, z);
        let branch = gen.catchment_reach(x, z);
        println!(
            "{name} ({x},{z}): height {} water {} laid {:.1} before {:.1} broad {:.1} cap {:.2} delta {} volcanic {:.2} {:?} cirque {:.2} trunk {:?} branch {:?}",
            gen.height_on_planet(x, z),
            gen.water_level_at(x, z),
            gen.laid_land(x, z).0,
            gen.land_before_rivers(x, z).0,
            gen.broad_ground(x, z),
            gen.polar_cap(x, z),
            gen.in_delta(x, z),
            gen.volcanic_cover(x, z),
            gen.volcanic_rock(x, z),
            gen.cirque_cover(x, z),
            trunk.map(|r| (r.distance.round(), (r.share * 100.0).round(), (r.fade * 100.0).round(), r.carve.round())),
            branch.map(|r| (r.distance.round(), (r.share * 100.0).round(), (r.fade * 100.0).round(), r.carve.round())),
        );
    };
    show("line", 51307, 3951);
    let (x, z) = (51307, 3951);
    let land = gen.land_before_rivers(x, z).0;
    let (trunk, tcut) = gen.network_cut(Network::Trunk, x, z, land);
    let after_trunk = gen.cut_graph_order(&trunk, x, z, land, &tcut);
    let (branch, bcut) = gen.network_cut(Network::Branches, x, z, after_trunk);
    let after_branch = gen.cut_graph_order(&branch, x, z, after_trunk, &bcut);
    println!(
        "  land {land:.1} trunk ch {:.2} groove {:.2} bed {:.1} mask {:.2} -> {after_trunk:.1}; branch ch {:.2} groove {:.2} bed {:.1} mask {:.2} carve {:.1} -> {after_branch:.1}; cut_rivers {:?} terrain {}",
        tcut.channel, tcut.groove, tcut.bed, tcut.mask, bcut.channel, bcut.groove, bcut.bed, bcut.mask, bcut.carve,
        gen.cut_rivers(x, z, land), gen.terrain_height(x, z)
    );
    for k in 0..=8 {
        let t = f64::from(k) / 8.0;
        show("toward side", 51307 + ((51165 - 51307) as f64 * t) as i32, 3951 + ((4061 - 3951) as f64 * t) as i32);
    }
    for i in (800..=920).step_by(8) {
        let x = 49152 + i * 8;
        let lake = gen.lake_near(x, 6800).map(|(lake, d2)| (lake.water, d2, gen.lake_reach2(&lake, x, 6800)));
        println!("  lake {lake:?} terrain {} scoured {}", gen.terrain_height(x, 6800), gen.scoured(x, 6800));
    }
}

/// One column of `draw_the_whole_edition`: its height, its colour, and
/// whether the colour is land's, to be shaded by the slope.
fn whole_cell(gen: &WorldGen, x: i32, z: i32) -> (i32, [u8; 3], bool) {
    let height = gen.height_on_planet(x, z);
    let water = gen.water_level_at(x, z);
    if gen.in_delta(x, z) && height >= water - 1 {
        return (height, [120, 110, 70], true);
    }
    if height < water {
        let colour = if water > SEA_LEVEL {
            [120, 205, 240]
        } else if gen.land_before_rivers(x, z).0 > f64::from(SEA_LEVEL) {
            [30, 110, 255]
        } else {
            let depth = (SEA_LEVEL - height).clamp(0, 60) as f32 / 60.0;
            [(20.0 * (1.0 - depth)) as u8 + 8, (70.0 * (1.0 - depth)) as u8 + 20, (150.0 - 60.0 * depth) as u8]
        };
        return (height, colour, false);
    }
    // A great river at a pixel's spacing is seldom stood on by the column
    // the pixel samples; drawn off its own line, as the rivers' map draws it.
    let broad = gen.broad_ground(x, z);
    if gen.network_cut(Network::Trunk, x, z, broad).1.channel > 0.2 {
        return (height, [30, 110, 255], false);
    }
    let biome = gen.biome_from(x, z, height);
    let mut colour = whole_palette(biome);
    let lift = ((height - SEA_LEVEL) as f32 / 160.0).clamp(0.0, 1.0);
    colour = colour.map(|c| (f32::from(c) * (0.85 + 0.35 * lift)).min(255.0) as u8);
    if let Some((rock, _)) = gen.volcanic_rock(x, z) {
        colour = if rock == BLOCK_ANDESITE { [120, 70, 64] } else { [52, 44, 48] };
    } else if biome != Biome::IceSheet {
        let ice = gen.glaciation(x, z) as f32 * 0.35;
        colour = colour.map(|c| (f32::from(c) + (235.0 - f32::from(c)) * ice) as u8);
    }
    (height, colour, true)
}

fn whole_palette(biome: Biome) -> [u8; 3] {
    match biome {
        Biome::Ocean => [34, 64, 118],
        Biome::River => [70, 140, 210],
        Biome::Beach => [226, 210, 150],
        Biome::Desert => [230, 204, 126],
        Biome::Savanna => [184, 176, 92],
        Biome::Plains => [134, 184, 96],
        Biome::Forest => [46, 112, 52],
        Biome::DeadForest => [128, 106, 78],
        Biome::BirchForest => [120, 170, 104],
        Biome::Swamp => [66, 104, 86],
        Biome::Bog => [98, 96, 72],
        Biome::Taiga => [52, 98, 90],
        Biome::Tundra => [182, 192, 186],
        Biome::Mountains => [132, 126, 120],
        Biome::SnowyPeaks => [246, 248, 252],
        Biome::IceSheet => [226, 236, 248],
        Biome::Steppe => [200, 196, 112],
        Biome::Hills => [96, 156, 64],
    }
}

// ---- the great rivers (`trunks`) ----

/// **A great river runs to the sea of its own land, and no further**: from
/// every node a great river is drawn from, every link downstream is land and
/// draws a great river, the country it carries only grows, and the walk ends
/// at a node of the sea -- reached across land from where it began, so on
/// the coast of the land it rose on. The first cut of this edition laid its
/// great rivers as a wave's lines across the whole planet, and they came
/// ashore on the next island where they had left the last.
#[test]
fn every_great_river_runs_to_the_sea_of_its_own_land_and_never_across_one() {
    for (seed, edition) in RIVER_PLANETS {
        let gen = drained_in(seed, edition);
        let nodes = gen.trunk_nodes();
        let mut rivers = 0;
        let mut mouths = std::collections::HashSet::new();
        for (start, &(_, sea, drawn, _)) in nodes.iter().enumerate() {
            if !drawn {
                continue;
            }
            rivers += 1;
            assert!(!sea, "seed {seed}: a great river drawn from the sea at node {start}");
            let mut at = start;
            let mut links = 0;
            loop {
                let (down, sea, drawn, area) = nodes[at];
                if sea {
                    mouths.insert(at);
                    break;
                }
                assert!(drawn, "seed {seed}: the great river from node {start} stops on land at {at}");
                let next = down.expect("land that drains nowhere");
                assert!(
                    nodes[next].3 > area,
                    "seed {seed}: the country under a great river shrank at {next}"
                );
                at = next;
                links += 1;
                assert!(links < nodes.len(), "seed {seed}: a great river in a ring from {start}");
            }
        }
        assert!(rivers >= 40, "seed {seed}: only {rivers} links of great river on a planet");
        assert!(mouths.len() >= 4, "seed {seed}: the great rivers reach the sea at {} places", mouths.len());
    }
}

/// **The polar cap is not country a river runs over, nor a range stands
/// through**: on a grid over the whole of two small planets, every column
/// in the cap's broad sheet has no great river's channel cut into it, and
/// its ground stands no higher than the sheet's dome at
/// the pole and a hummock. The great river's lattice took every node of an
/// ice-capped continent for land and ran a channel two hundred blocks wide
/// across the white (`trunks::ON_THE_CAP`), and the sheet, a lid a few
/// blocks over the sea at its front, left the ranges' crests standing
/// through it as straight walls sixty blocks tall (`laid_land`'s burial).
#[test]
fn the_polar_ice_has_no_river_on_it_and_no_range_through_it() {
    const HUMMOCK: f64 = 12.0;
    for seed in [1337, 42] {
        let gen = drained(seed);
        let lap = gen.circumference().unwrap();
        let pole = lap / 4;
        let points: Vec<(i32, i32)> = (0..128).flat_map(|j| (0..256).map(move |i| (i * lap / 256, -pole + j * lap / 256))).collect();
        let found = in_parallel(&points, |&(x, z)| {
            if gen.polar_cap(x, z) < 1.0 {
                return None;
            }
            let ground = gen.land_before_rivers(x, z).0;
            // The great rivers only: the networks' brooks are a drainage
            // region a sample here, and the cut they are let go by is the
            // same line of `network_cut`.
            let channel = gen.network_cut(Network::Trunk, x, z, ground).1.channel;
            Some(((x, z), ground, channel))
        });
        let capped: Vec<_> = found.into_iter().flatten().collect();
        assert!(capped.len() > 1000, "seed {seed}: only {} columns under the cap", capped.len());
        let top = f64::from(SEA_LEVEL) + 2.0 + super::super::planet::ICE_DOME + HUMMOCK;
        let highest = capped.iter().map(|&(_, ground, _)| ground).fold(f64::MIN, f64::max);
        println!("seed {seed}: {} columns under the cap, the highest {highest:.1}", capped.len());
        for &(at, ground, channel) in &capped {
            assert!(channel <= 0.0, "seed {seed}: a river's channel ({channel:.2}) on the ice at {at:?}");
            assert!(ground <= top, "seed {seed}: ground at {ground:.1} stands through the ice at {at:?}");
        }
    }
}

/// **No great river lies on open water between two shores**: along every
/// link of every great river, open sea (the broad country four blocks under
/// the sea's level and more, as a chunk reads it) is only ever on a mouth's
/// own link -- the last one, from the coast out to its node in the sea --
/// and on no other link for more than one sample in a row: a cove or a
/// lagoon a river runs through a bend of, never a strait it crosses.
/// Sampled every thirty-two blocks of every link of two small planets.
#[test]
fn no_great_river_cell_lies_in_the_sea_between_two_lands() {
    no_great_river_crosses_open_sea(&RIVER_PLANETS[..2]);
}

/// `no_great_river_cell_lies_in_the_sea_between_two_lands` on two small
/// globes, the country read as a chunk reads it. Red in step 2c on seed
/// 1337: a link ended on a speck of land with deep sea thirty blocks off
/// its line, because the strait check snapped its points to walked columns
/// that fell between the slow lattice's points. The lattice lies in
/// longitude now and the check snaps in it (`trunks`, the strait check).
#[test]
fn no_great_river_on_a_globe_lies_in_the_sea_between_two_lands() {
    no_great_river_crosses_open_sea(&RIVER_PLANETS[2..]);
}

fn no_great_river_crosses_open_sea(planets: &[(u32, Edition)]) {
    // The broad country at a point of a link, as a chunk reads it: off the
    // slow lattice's blend, on a globe too. Its blend lay on the walked grid
    // until step 3, and half a planet from home it read a node of the sea
    // (36.9, exact) as land forty blocks higher (76.8); in longitude it is
    // the field's own at every distance from home.
    let ground = |gen: &WorldGen, x: f64, z: f64| {
        let (gx, gz) = (gen.trunk_column(x, z), z.round() as i32);
        gen.broad_ground(gx, gz)
    };
    for &(seed, edition) in planets {
        let gen = drained_in(seed, edition);
        let (mut sampled, mut at_sea, mut lagoons) = (0, 0, 0);
        for (from, to, _) in gen.trunk_links() {
            // A link is in the lattice's frame (`trunks`, "On a globe"):
            // its length is the ground's, east-west by its row's parallel,
            // and a point of it is read at its row's column.
            let squash = gen.trunk_squash(from.1);
            let length = ((to.0 - from.0) * squash).hypot(to.1 - from.1);
            let steps = (length / 32.0).ceil() as i32;
            // The link's own end is where it meets the next; a link that
            // ends in the sea is a mouth, and may run out to its node.
            let ends_at_sea = ground(&gen, to.0, to.1) <= f64::from(SEA_LEVEL) + 0.5;
            let mut run = 0;
            for s in 0..=steps {
                let t = f64::from(s) / f64::from(steps.max(1));
                let (x, z) = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
                let ground = ground(&gen, x, z);
                sampled += 1;
                if ground < f64::from(SEA_LEVEL) - 4.0 {
                    at_sea += 1;
                    run += 1;
                    if !ends_at_sea && run == 1 {
                        lagoons += 1;
                    }
                    assert!(
                        ends_at_sea || run < 2,
                        "seed {seed}: a great river crosses open sea at {x:.0},{z:.0} on a link that goes on to land at {to:?}"
                    );
                } else {
                    run = 0;
                }
            }
        }
        assert!(sampled > 1000, "seed {seed}: {sampled} samples");
        println!("seed {seed} {edition:?}: {at_sea} of {sampled} samples of great river at sea, {lagoons} of them single samples on a link between lands");

    }
}

/// **The great rivers grow out of their basins**: a planet has great rivers
/// at the widest the Earth's orders have, where a basin drains tens of
/// square kilometres, and many more at the narrow end where one has just
/// begun -- the widths follow the country, they are not one width laid down.
#[test]
fn the_great_rivers_grow_with_their_basins_to_the_widest_at_the_biggest() {
    let gen = drained(1337);
    let links = gen.trunk_links();
    let widest = links.iter().map(|&(_, _, km2)| km2).fold(0.0, f64::max);
    let narrow = links.iter().filter(|&&(_, _, km2)| km2 < 3.0 * super::super::trunks::START_KM2).count();
    let wide = links.iter().filter(|&&(_, _, km2)| km2 >= super::super::trunks::FULL_KM2).count();
    println!("{} links, the biggest basin {widest:.0} km2, {narrow} narrow, {wide} at full width", links.len());
    assert!(wide >= 3, "only {wide} links of great river at its full width; the biggest basin is {widest:.1} km2");
    assert!(narrow > wide, "{narrow} narrow links against {wide} wide: the widths do not follow the country");
}

/// **The networks fall into the great rivers**: of the channels of the
/// wettest regions, some end at a great river's line (an outlet that is not
/// the sea), and every one of those ends on the river's water.
#[test]
fn the_networks_brooks_fall_into_the_great_rivers() {
    let gen = drained(1337);
    let mut into_great = 0;
    for &((rx, rz), _) in wet_regions(&gen).iter().take(3) {
        for (ix, iz) in WorldGen::catchment_cells(rx, rz) {
            let link = gen.catchment_link(ix, iz);
            if !link.flows {
                continue;
            }
            let down = gen.catchment_link(link.down_cell.0, link.down_cell.1);
            if down.outlet && down.ground > f64::from(SEA_LEVEL) + 0.5 {
                into_great += 1;
                let (x, z) = link.to;
                let lap = gen.circumference().unwrap();
                let reach = gen
                    .trunk_reach((x.round() as i32).rem_euclid(lap), z.round() as i32)
                    .expect("a mouth with no great river at it");
                let half = RiverOrder::trunk_between(reach.share).half_width;
                assert!(
                    reach.distance < half,
                    "a brook ends {:.0} blocks from a great river {half:.0} wide",
                    reach.distance
                );
            }
        }
    }
    assert!(into_great >= 5, "only {into_great} channels fall into a great river");
}

/// A coast's box-counting dimension on a grid of cells, `true` land: the
/// slope of how many boxes of 1, 2, 4 and 8 cells hold both land and sea,
/// against the box's size, counting only boxes whose land is of `kind`.
fn box_dimension(cells: &[(bool, bool)], width: usize, height: usize, kind: bool) -> f64 {
    let mut points = Vec::new();
    for size in [1usize, 2, 4, 8] {
        let mut count = 0;
        for by in (0..height).step_by(size) {
            for bx in (0..width).step_by(size) {
                let (mut land, mut sea, mut of_kind) = (0, 0, 0);
                // A box of one cell is the cell and its east and south
                // neighbours: a coast between two cells is in both.
                let span = size.max(2);
                for y in by..(by + span).min(height) {
                    for x in bx..bx + span {
                        let (is_land, rift) = cells[y * width + x % width];
                        if is_land {
                            land += 1;
                            if rift == kind {
                                of_kind += 1;
                            }
                        } else {
                            sea += 1;
                        }
                    }
                }
                if land > 0 && sea > 0 && of_kind * 2 >= land {
                    count += 1;
                }
            }
        }
        points.push(((1.0 / size as f64).ln(), f64::from(count.max(1)).ln()));
    }
    let n = points.len() as f64;
    let (sx, sy) = points.iter().fold((0.0, 0.0), |(a, b), &(x, y)| (a + x, b + y));
    let (mx, my) = (sx / n, sy / n);
    let (num, den) = points.iter().fold((0.0, 0.0), |(a, b), &(x, y)| (a + (x - mx) * (y - my), b + (x - mx).powi(2)));
    num / den
}

/// The coast of a whole small planet's plates, a cell every 128 blocks: land
/// or sea, and whether the land's coast there is a rift's.
fn plate_coasts(gen: &WorldGen) -> (Vec<(bool, bool)>, usize, usize) {
    let lap = gen.circumference().unwrap();
    let layout = gen.plate_layout().unwrap();
    let (width, height) = (lap as usize / 128, lap as usize / 256);
    let south = -3 * lap / 8;
    let points: Vec<(i32, i32)> = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x as i32 * 128, south + y as i32 * 128)))
        .collect();
    let cells = super::in_parallel(&points, |&(x, z)| {
        let (basin, rift) = gen.coast_kind(&layout, x, z);
        (basin > 0.0, rift)
    });
    (cells, width, height)
}

/// **A rift's coast is as ragged as the outer outline's.** The owner, of
/// the overview: "в обводке все гладкое" -- the drifted pieces' coasts were
/// smooth arcs beside the supercontinent's bays and headlands. Measured as a
/// box-counting dimension over the whole of a small planet, boxes of 128 to
/// 1024 blocks: the rift coasts of the newest edition within a tenth of the
/// outline's, and above the first edition's own.
#[test]
fn a_rift_coast_is_as_ragged_as_the_outer_outline() {
    let new = drained(1337);
    let old = WorldGen::planet_only(1337, Preset::Normal, Zone::Temperate, PlanetSize::Small);
    let (cells, width, height) = plate_coasts(&new);
    let (rift, outline) = (box_dimension(&cells, width, height, true), box_dimension(&cells, width, height, false));
    let (cells, width, height) = plate_coasts(&old);
    let (rift_before, outline_before) = (box_dimension(&cells, width, height, true), box_dimension(&cells, width, height, false));
    println!("rift coasts {rift:.3} (first edition {rift_before:.3}), outline {outline:.3} (first edition {outline_before:.3})");
    assert!(rift >= outline - 0.1, "the rift coasts measure {rift:.3} against the outline's {outline:.3}");
    assert!(rift > rift_before + 0.03, "the rift coasts measure {rift:.3}, the first edition's {rift_before:.3}");
}

// ---- building ahead (`foresee_chunk`) ----

/// **A region built ahead is the region built where it is asked**: the
/// foresight thread's region, node for node, is the one this thread builds
/// from nothing -- so which thread builds a region, and in which order, is
/// only a question of when it is ready. And a chunk that asks for a region
/// built ahead does not wait for it at all.
#[test]
fn a_region_built_ahead_is_the_region_built_where_it_is_asked() {
    let gen = drained(9001);
    let pos = ChunkPos::new(40, -12);
    let (px, pz) = gen.on_planet(pos.x * 16 + 8, pos.z * 16 + 8);
    let (rx, rz) = gen.region_at(px, pz);
    gen.foresee_chunk(pos);
    let started = std::time::Instant::now();
    while !gen.region_ready(rx, rz) {
        assert!(started.elapsed().as_secs() < 1800, "the region ahead was never built");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let _ = super::take_drainage_wait();
    let ahead = gen.region_kept(rx, rz);
    assert_eq!(super::take_drainage_wait(), std::time::Duration::ZERO, "a chunk waited for a region built ahead");
    let here = gen.build_region(rx, rz);
    assert!(*ahead == here, "the region built ahead differs from the one built here");
}

/// **The great rivers are the same whichever thread builds them, after
/// whatever it built before**: one thread builds a planet's lattice cold, a
/// second after building another planet's, and the two are one.
#[test]
fn the_great_rivers_are_the_same_whoever_builds_them_and_in_any_order() {
    let a = std::thread::spawn(|| drained(77).drainage_fresh()).join().unwrap();
    let b = std::thread::spawn(|| {
        std::hint::black_box(drained(78).drainage_fresh());
        drained(77).drainage_fresh()
    })
    .join()
    .unwrap();
    assert!(a == b, "two builds of one planet's great rivers differ");
}

/// **The great rivers are the same on one thread and on every core**, and
/// on three, which shares the runs out unevenly: they are read on every
/// core since a world reopened waited on them under its first chunk
/// (`trunks::great_river_threads`), and handed out a run at a time to
/// whichever thread is free (`in_parallel_on`). Neither may move a river --
/// on the globe as well, whose lattice is read in longitude.
#[test]
fn the_great_rivers_are_the_same_on_one_thread_and_on_every_core() {
    let on = |threads: usize, edition: Edition| {
        std::thread::spawn(move || {
            super::super::trunks::GREAT_RIVER_THREADS.with(|t| t.set(Some(threads)));
            drained_in(77, edition).drainage_fresh()
        })
        .join()
        .unwrap()
    };
    for edition in [Edition::Catchments, Edition::Globe] {
        let one = on(1, edition);
        assert!(one == on(3, edition), "three threads drew other great rivers than one ({edition:?})");
        assert!(one == on(8, edition), "eight threads drew other great rivers than one ({edition:?})");
    }
}

/// **The worst a chunk waits on a drainage region, riding across region
/// borders**: a rider at ten times a horse's gallop (`horse::GALLOP`, eleven
/// blocks a second) along the temperate row, from a kilometre short of one
/// region's border across the whole next region and past the border after
/// it, with the chunks at the front of a view of eight chunks made as the
/// server makes them (`foresee_chunk`, then the chunk). The joining chunks
/// are counted apart: they wait for the planet's great rivers and the region
/// the player stands in, which is the load screen's. `PRIMITIVE_RIDE_SPEED`
/// sets the speed in blocks a second.
/// `cargo test --profile quick -p primitive_shared --lib
/// the_worst_wait_on_a_region_riding_across_its_borders -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement: rides across two region borders in real time"]
fn the_worst_wait_on_a_region_riding_across_its_borders() {
    let gen = drained(4242);
    let speed: f64 = std::env::var("PRIMITIVE_RIDE_SPEED").ok().and_then(|v| v.parse().ok()).unwrap_or(110.0);
    let origin = gen.origin().planet_origin;
    let side = NODE * CORE;
    let border = (origin.0.div_euclid(side) + 2) * side;
    let start = border - 1000 - origin.0;
    let finish = start + 1000 + side + 1500;
    const VIEW: i32 = 8;
    let make = |pos: ChunkPos| {
        let _ = super::take_drainage_wait();
        gen.foresee_chunk(pos);
        std::hint::black_box(gen.generate_chunk(pos));
        super::take_drainage_wait()
    };
    let joined = std::time::Instant::now();
    let first = ChunkPos::new(start.div_euclid(16), 0);
    let mut join_wait = std::time::Duration::ZERO;
    for dz in [-VIEW, 0, VIEW] {
        for dx in -VIEW..=VIEW {
            join_wait += make(ChunkPos::new(first.x + dx, dz));
        }
    }
    println!("joined in {:?}, {join_wait:?} of it on drainage", joined.elapsed());
    let ride = std::time::Instant::now();
    let mut front = first.x + VIEW;
    let (mut worst, mut worst_at, mut made) = (std::time::Duration::ZERO, 0, 0);
    loop {
        let x = start + (ride.elapsed().as_secs_f64() * speed) as i32;
        if x > finish {
            break;
        }
        let wanted = x.div_euclid(16) + VIEW;
        if wanted <= front {
            std::thread::sleep(std::time::Duration::from_millis(5));
            continue;
        }
        // The front as it is now; a column the generator fell behind on is
        // skipped, as a server would by the time it came to it.
        front = wanted;
        for dz in [-VIEW, 0, VIEW] {
            let waited = make(ChunkPos::new(front, dz));
            made += 1;
            if waited > worst {
                worst = waited;
                worst_at = front * 16 + origin.0;
            }
        }
    }
    println!(
        "rode {} blocks at {speed} blocks a second across borders at {} and {}: {made} chunks, the worst waited {worst:?} at planet x {worst_at}",
        finish - start,
        border,
        border + side
    );
    assert!(worst.as_millis() <= 50, "a chunk waited {worst:?} on a region at planet x {worst_at}");
}

// ---- the valleys, the lines and the mouths (`valleys`, `trunks::Mouth`) ----

/// The heading of a piece at `s`, in radians.
fn heading(piece: &super::super::valleys::Piece, s: f64) -> f64 {
    let (a, b) = (piece.at((s - 0.002).max(0.0)), piece.at((s + 0.002).min(1.0)));
    (b.1 - a.1).atan2(b.0 - a.0)
}

fn turn(a: f64, b: f64) -> f64 {
    let d = (b - a).rem_euclid(std::f64::consts::TAU);
    d.min(std::f64::consts::TAU - d)
}

/// **A river reads as a river, not a crack**: the owner's word for the
/// lines of the first cut, which turned at every node of the lattice by up
/// to a hundred and thirty-five degrees in no distance and met their rivers
/// square on. Over the wettest region of a small planet: no line turns more
/// than `TURN` degrees in any sixteen blocks of its length, one stretch meets
/// the next on the same heading, and **every tributary arrives along its
/// river's own heading, downstream** -- the angle between the two where they
/// meet under ten degrees, where the old links met at up to a hundred and
/// thirty-five. Both numbers are printed against the old links'.
#[test]
fn a_river_bends_smoothly_and_its_tributaries_join_it_pointing_downstream() {
    const TURN: f64 = 45.0;
    let gen = drained(1337);
    let ((rx, rz), _) = wet_regions(&gen)[0];
    let (mut worst_bend, mut worst_join, mut old_worst, mut joins) = (0.0f64, 0.0f64, 0.0f64, 0);
    for (ix, iz) in WorldGen::catchment_cells(rx, rz) {
        let link = gen.catchment_link_in(rx, rz, ix, iz);
        if !link.flows {
            continue;
        }
        let spans: Vec<_> = gen.catchment_spans_in(rx, rz, ix, iz).into_iter().flatten().collect();
        for span in &spans {
            let length = span.piece.length();
            let steps = (length / 16.0).ceil().max(1.0) as i32;
            for k in 0..steps {
                let (s0, s1) = (f64::from(k) / f64::from(steps), f64::from(k + 1) / f64::from(steps));
                worst_bend = worst_bend.max(turn(heading(&span.piece, s0), heading(&span.piece, s1)).to_degrees());
            }
        }
        // The old link's turn into the next.
        let below = gen.catchment_link_in(rx, rz, link.down_cell.0, link.down_cell.1);
        if below.flows {
            let into = (link.to.1 - link.from.1).atan2(link.to.0 - link.from.0);
            let out = (below.to.1 - below.from.1).atan2(below.to.0 - below.from.0);
            old_worst = old_worst.max(turn(into, out).to_degrees());
            // Where this node's curve ends, the node below's begins, on the
            // same heading: the confluence, if anything else falls in there.
            let onward = spans.last().expect("a flowing node lays its curve").piece;
            if let Some(next) = gen.catchment_spans_in(rx, rz, link.down_cell.0, link.down_cell.1)[1] {
                let gap = (onward.b.0 - next.piece.a.0).hypot(onward.b.1 - next.piece.a.1);
                assert!(gap < 1e-6, "a curve ends {gap} blocks from the next one's start at {ix},{iz}");
                let join = turn(heading(&onward, 1.0), heading(&next.piece, 0.0)).to_degrees();
                worst_join = worst_join.max(join);
                joins += 1;
            }
        }
    }
    println!("worst bend {worst_bend:.1} deg in 16 blocks, worst join {worst_join:.2} deg over {joins} joins; the old links turned up to {old_worst:.0} deg at a node");
    assert!(joins > 100, "{joins} joins");
    assert!(worst_bend < TURN, "a line turns {worst_bend:.1} degrees in sixteen blocks");
    assert!(worst_join < 10.0, "a channel meets the next stretch at {worst_join:.1} degrees");
}

/// **The ground answers the water**: on the middle line of the channels of
/// the wettest region, the ground stands under its valley's sides -- a
/// column on the line, and the columns a valley's floor and forty blocks
/// more out to either side, square to the line. Sides on another channel or
/// in the sea are not sides, and are skipped.
///
/// **Every wet river's cell, without exception**; and of the dry valleys
/// above them, nine in ten. A dry valley's floor is laid by the broad
/// country (`valleys::Valley`), and the small relief over it -- a down's
/// fold, a hill's hollow -- may stand lower beside it than its floor: a
/// notch in a hillside above a hollow, which is the price of cutting a
/// valley without reading the ground it is cut into. Both numbers printed.
/// A dry line under the ice is not counted: it has no valley of its own
/// there, only the range's trough (`cut_graph_order`).
#[test]
fn every_river_cell_lies_below_its_valley_sides() {
    let gen = drained(1337);
    let ((rx, rz), _) = wet_regions(&gen)[0];
    let lap = gen.circumference().unwrap();
    let column = |x: f64, z: f64| ((x.round() as i32).rem_euclid(lap), z.round() as i32);
    let (mut wet, mut wet_above, mut dry, mut dry_above, mut iced) = (0, 0, 0, 0, 0);
    for (ix, iz) in WorldGen::catchment_cells(rx, rz) {
        for span in gen.catchment_spans_in(rx, rz, ix, iz).into_iter().flatten() {
            for k in 1..4 {
                // The piece's own point is in the line's bent frame: stepped
                // onto the line as a column finds it, the way a brook's
                // mouth steps onto a great river (`trunk_mouth`).
                let (mut x, mut z) = span.piece.at(f64::from(k) / 4.0);
                let mut found = None;
                for _ in 0..5 {
                    let (gx, gz) = column(x, z);
                    let Some(reach) = gen.catchment_reach(gx, gz) else { break };
                    found = Some(reach);
                    if reach.distance < 1.0 {
                        break;
                    }
                    x += reach.toward.0;
                    z += reach.toward.1;
                }
                let Some(reach) = found.filter(|r| r.distance < 2.0) else { continue };
                let (gx, gz) = column(x, z);
                // The rivers end at the ice (`terrain_height`): a line under the
                // cap's fringe is a line the sheet has filled.
                if gen.polar_cap(gx, gz) > 0.0 {
                    continue;
                }
                let line = gen.height_on_planet(gx, gz);
                let half = RiverOrder::between(reach.share).half_width;
                let out = half * 5.0 + 40.0;
                for side in [-1.0, 1.0] {
                    let (sx, sz) = column(x - reach.along.1 * out * side, z + reach.along.0 * out * side);
                    let beside = gen.height_on_planet(sx, sz);
                    let on_water = gen
                        .catchment_reach(sx, sz)
                        .is_some_and(|r| r.distance < 2.0 * RiverOrder::between(r.share).half_width);
                    if beside < SEA_LEVEL || on_water || gen.polar_cap(sx, sz) > 0.0 {
                        continue;
                    }
                    if reach.fade > 0.95 {
                        wet += 1;
                        wet_above += usize::from(beside <= line);
                        if beside <= line && wet_above <= 6 {
                            println!("  wet line {line} at {gx},{gz} (off {:.1}, share {:.2}, fade {:.2}, carve {:.1}, floor {:.1}) side {beside} at {sx},{sz}", reach.distance, reach.share, reach.fade, reach.carve, reach.floor);
                        }
                    } else if gen.trough_ice(gx, gz) > 0.0 {
                        // Under the ice a dry valley gives way to the
                        // range's trough (`cut_graph_order`): the line runs
                        // on whatever the ice left, and is no valley's floor.
                        iced += 1;
                    } else {
                        dry += 1;
                        dry_above += usize::from(beside < line);
                    }
                }
            }
        }
    }
    println!("wet rivers: {wet_above} of {wet} sides no higher than the line; dry valleys: {dry_above} of {dry} under it; {iced} under the ice");
    // The wettest region is a glaciated range: most of its dry lines run
    // under the ice, and are counted apart.
    assert!(wet > 100 && dry + iced > 100, "{wet} wet sides, {dry} dry, {iced} under the ice");
    assert_eq!(wet_above, 0, "a wet river's side stands no higher than its water");
    assert!(dry_above * 10 <= dry, "{dry_above} of {dry} dry valley sides under the line");
}
/// **A river's water never stands higher downstream**: along every stretch
/// of every channel of the wettest region, from its spring to its outlet,
/// the floor of its valley -- what its water or its dry bed lies on -- only
/// falls, stretch by stretch and across every join.
#[test]
fn a_rivers_floor_never_rises_downstream() {
    let gen = drained(1337);
    let floor_at = |span: &Span, s: f64| {
        let share = lerp(span.share.0, span.share.1, s);
        let ground = lerp(span.ground.0, span.ground.1, s);
        let order = RiverOrder::between(share);
        let wet = smoothstep(f64::from(SEA_LEVEL) + order.fades.0, f64::from(SEA_LEVEL) + order.fades.1, ground);
        super::super::valleys::Valley::of(order.half_width, share, ground, wet).floor
    };
    let (mut worst, mut walked) = (0.0f64, 0);
    // **The wettest regions in turn until a hundred and fifty stretches are
    // walked**, not the wettest alone: it is half under the polar cap, and
    // since the cap is where a great river ends (`trunks::ON_THE_CAP`) and
    // its ranges lie buried under the ice, it holds 143 -- the same property,
    // asked of fewer rivers. The next region makes up the count.
    let wettest = wet_regions(&gen);
    let cells = wettest
        .iter()
        .take(3)
        .flat_map(|&((rx, rz), _)| WorldGen::catchment_cells(rx, rz).map(move |(ix, iz)| (rx, rz, ix, iz)));
    for (rx, rz, ix, iz) in cells {
        if walked > 150 {
            break;
        }
        let Some(span) = gen.catchment_spans_in(rx, rz, ix, iz)[1] else { continue };
        let mut last = floor_at(&span, 0.0);
        for k in 1..=16 {
            let here = floor_at(&span, f64::from(k) / 16.0);
            worst = worst.max(here - last);
            last = here;
        }
        let link = gen.catchment_link_in(rx, rz, ix, iz);
        if let Some(next) = gen.catchment_spans_in(rx, rz, link.down_cell.0, link.down_cell.1)[1] {
            worst = worst.max(floor_at(&next, 0.0) - last);
        }
        walked += 1;
    }
    assert!(walked > 150, "{walked} stretches");
    assert!(worst <= 1e-6, "a valley floor rises {worst} blocks downstream");
}

/// **The strait check reads the coast alone, and answers as the broad
/// country did** (`shore_base`): at lattice points of the slow fields over a
/// band of the small planet, the coast's spline is a block or less over the
/// sea exactly where the whole broad country is.
#[test]
fn a_shore_reads_the_same_off_the_coast_alone() {
    let gen = drained(1337);
    let lap = gen.circumference().unwrap();
    let step = super::super::scale::SLOW_STEP;
    let (mut checked, mut wet) = (0, 0);
    let row = gen.origin().planet_origin.1.div_euclid(step);
    for k in -40..40 {
        for i in (0..lap / step).step_by(3) {
            let (gx, gz) = (i * step, (row + k * 7) * step);
            let broad = gen.with_exact_slow_forgotten(gx, gz, || gen.broad_ground(gx, gz));
            let cheap = gen.shore_base(gx, gz);
            let line = f64::from(SEA_LEVEL) + 1.0;
            assert_eq!(broad <= line, cheap <= line, "at {gx},{gz}: broad {broad}, coast alone {cheap}");
            checked += 1;
            wet += usize::from(broad <= line);
        }
    }
    assert!(wet > 100 && wet + 100 < checked, "{wet} of {checked} at sea: not a coast's sample");
}

/// **A planet's great rivers are built in under two seconds** -- the lattice,
/// the flood, the strait check and the mouths -- on the small planet, in the
/// build the tests run (the shared crate optimised, `Cargo.toml`). Nine to
/// fourteen before the strait check read the coast alone.
#[test]
#[ignore = "a measurement: a timing in a suite run six tests at once is the suite's, not the build's"]
fn the_great_rivers_build_in_under_two_seconds_on_the_small_planet() {
    let gen = drained(77);
    let started = std::time::Instant::now();
    let drainage = gen.drainage_fresh();
    let took = started.elapsed();
    println!("the small planet's great rivers in {took:?}");
    std::hint::black_box(drainage);
    assert!(took < std::time::Duration::from_secs(2), "{took:?}");
}

/// **Deltas only where a delta is built**: every one at a great river's
/// mouth with the water for it, on a low coast off an active margin, whose
/// silt outweighs the sea's waves and tide -- and some on two small
/// planets. Measured when this was written: of thirty-six great mouths the
/// river outbuilt the sea at sixteen, as about half the Earth's do (the
/// Nile, the Volga, the Lena, the Danube against the Thames, the Elbe, the
/// Plate), and eight of those had open water off them for a fan; the rest
/// open into an inlet or onto a skerry a link out, and stay estuaries.
#[test]
fn deltas_lie_only_where_the_river_outbuilds_the_sea() {
    use super::super::trunks::{DeltaForm, MouthKind};
    let (mut deltas, mut estuaries, mut plain, mut big) = (0, 0, 0, 0);
    for seed in [1337, 42] {
        let gen = drained(seed);
        let (mouths, _) = gen.trunk_mouths();
        let count = |kind: MouthKind, form: Option<DeltaForm>| {
            mouths.iter().filter(|m| m.flow >= 0.45 && m.kind == kind && form.is_none_or(|f| m.form == f)).count()
        };
        println!(
            "seed {seed}: of {} great mouths, deltas {} (bird's foot {}, lobate {}, cuspate {}), estuaries {}, plain {}",
            mouths.iter().filter(|m| m.flow >= 0.45).count(),
            count(MouthKind::Delta, None),
            count(MouthKind::Delta, Some(DeltaForm::BirdsFoot)),
            count(MouthKind::Delta, Some(DeltaForm::Lobate)),
            count(MouthKind::Delta, Some(DeltaForm::Cuspate)),
            count(MouthKind::Estuary, None),
            count(MouthKind::Plain, None),
        );
        for m in &mouths {
            match m.kind {
                MouthKind::Delta => {
                    deltas += 1;
                    assert!(m.flow >= 0.45 && m.arc < 0.3 && m.coast < 30.0, "seed {seed}: a delta at {m:?}");
                    assert!(m.supply > 0.35 * (m.wave + m.tide), "seed {seed}: a delta the sea outworks {m:?}");
                    assert!(m.rays.len() >= 2 && m.rays[0].0 == 0.0, "seed {seed}: a delta without its channels {m:?}");
                }
                MouthKind::Estuary => {
                    estuaries += 1;
                    assert!(m.flow >= 0.25, "seed {seed}: an estuary on a small river {m:?}");
                }
                MouthKind::Plain => {
                    plain += 1;
                    assert!(m.flow >= 0.25 && m.wave > m.tide, "seed {seed}: a plain mouth kept that is no waves' coast {m:?}");
                }
            }
            if m.flow >= 0.45 {
                big += 1;
            }
        }
        for m in mouths.iter().filter(|m| m.flow >= 0.45) {
            println!(
                "  {:?} {:?} flow {:.2} arc {:.2} coast {:.1} supply {:.2} wave {:.2} tide {:.2} rays {}",
                m.kind, m.form, m.flow, m.arc, m.coast, m.supply, m.wave, m.tide, m.rays.len()
            );
        }
    }
    println!("{deltas} deltas, {estuaries} estuaries, {plain} plain of {big} great mouths");
    assert!(deltas >= 4, "{deltas} deltas on two small planets");
    assert!(estuaries >= 1, "no estuary on two small planets");
}

fn shore(supply: f64, wave: f64, tide: f64) -> super::super::trunks::Shore {
    super::super::trunks::Shore { flow: 0.8, arc: 0.0, low: true, supply, wave, tide }
}

/// **A big river's mouth in a sheltered gulf builds a delta, and the same
/// river on an open stormy coast does not**: the waves take its silt along
/// the shore as fast as it comes, and the coast runs straight past it.
#[test]
fn a_sheltered_mouth_of_a_big_river_has_a_delta_and_an_exposed_one_does_not() {
    use super::super::trunks::{judge_mouth, MouthKind};
    assert_eq!(judge_mouth(shore(0.6, 0.1, 0.1)).kind, MouthKind::Delta);
    assert_eq!(judge_mouth(shore(0.35, 0.9, 0.1)).kind, MouthKind::Plain);
}

/// **A funnel of high tide is an estuary however much the river brings**:
/// the ebb scours every bar the river lays (the Thames, the Severn).
#[test]
fn a_high_tide_funnel_is_an_estuary() {
    use super::super::trunks::{judge_mouth, MouthKind};
    assert_eq!(judge_mouth(shore(0.95, 0.1, 0.8)).kind, MouthKind::Estuary);
}

/// **The waves shape the delta**: still water a bird's foot, some swell a
/// lobe, heavy swell a cusp -- and a steep or active coast none at all.
#[test]
fn the_waves_make_a_delta_a_birds_foot_a_lobe_or_a_cusp() {
    use super::super::trunks::{judge_mouth, DeltaForm, MouthKind, Shore};
    assert_eq!(judge_mouth(shore(0.9, 0.05, 0.1)).form, DeltaForm::BirdsFoot);
    assert_eq!(judge_mouth(shore(0.9, 0.35, 0.1)).form, DeltaForm::Lobate);
    assert_eq!(judge_mouth(shore(0.9, 0.6, 0.1)).form, DeltaForm::Cuspate);
    assert_eq!(judge_mouth(shore(0.9, 0.6, 0.1)).kind, MouthKind::Delta);
    assert_ne!(judge_mouth(Shore { arc: 0.6, ..shore(0.9, 0.05, 0.1) }).kind, MouthKind::Delta);
    assert_ne!(judge_mouth(Shore { low: false, ..shore(0.9, 0.05, 0.1) }).kind, MouthKind::Delta);
}

/// **Every distributary reaches the sea**: walked out along each channel of
/// every delta of two small planets, from the fan's first third to its end
/// in the open sea, there is water across its corridor at every sixteen
/// blocks -- the channel wanders a little about its heading
/// (`delta_column`), so the walk looks across the width it may wander and
/// finds the water there. Its end is laid only where the sea floor is the
/// sea's, and its way only over the sea (`great_mouths`).
#[test]
fn every_distributary_reaches_the_sea() {
    use super::super::trunks::MouthKind;
    let mut walked = 0;
    for seed in [1337, 42] {
        let gen = drained(seed);
        let lap = gen.circumference().unwrap();
        let (mouths, spacing) = gen.trunk_mouths();
        for m in mouths.iter().filter(|m| m.kind == MouthKind::Delta) {
            let base = m.along.1.atan2(m.along.0);
            for &(heading, length) in &m.rays {
                let mut r = 0.3 * m.reach;
                while r <= length {
                    let turned = heading * smoothstep(0.0, 0.6 * m.reach, r);
                    let wander = 0.13 + 8.0 / r;
                    let steps = (2.0 * wander * r / 2.0).ceil() as i32;
                    let water = (0..=steps).any(|k| {
                        let angle = base + turned - wander + 2.0 * wander * f64::from(k) / f64::from(steps);
                        let q = (m.apex.0 + angle.cos() * r, m.apex.1 + angle.sin() * r);
                        let (x, z) = gen.trunk_unbend(spacing, q.0, q.1);
                        gen.height_on_planet((x.round() as i32).rem_euclid(lap), z.round() as i32) < SEA_LEVEL
                    });
                    assert!(water, "seed {seed}: a distributary of the delta at {:?} runs dry {r:.0} of {length:.0} out on heading {heading:.2}", m.apex);
                    walked += 1;
                    r += 16.0;
                }
            }
        }
    }
    assert!(walked > 50, "{walked} steps walked");
}


// ---- the relief maps (`valleys`) ----

/// The seed the relief maps draw: `PRIMITIVE_MAP_SEED`, or 1337.
fn map_seed() -> u32 {
    std::env::var("PRIMITIVE_MAP_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1337)
}

/// One map of relief, `side` pixels square at `scale` blocks a pixel from
/// `(ox, oz)`: the sea by depth, rivers bright, the land by height and
/// **shaded by its slope** from the north-west, so a valley shows as a
/// valley whether or not water is in it. Written beside a raw grid of the
/// heights for the sections.
fn relief_map(gen: &WorldGen, name: &str, (ox, oz): (i32, i32), side: i32, scale: i32) {
    let lap = gen.circumference().unwrap();
    let points: Vec<(i32, i32)> = (0..side + 1)
        .flat_map(|j| (0..side + 1).map(move |i| (ox + i * scale, oz + j * scale)))
        .collect();
    let cells: Vec<(i32, i32)> = super::in_parallel(&points, |&(x, z)| {
        let (x, z) = (x.rem_euclid(lap), z);
        (gen.height_on_planet(x, z), gen.water_level_at(x, z))
    });
    let at = |i: i32, j: i32| cells[(j * (side + 1) + i) as usize];
    let mut pixels = Vec::with_capacity((side * side * 3) as usize);
    for j in 0..side {
        for i in 0..side {
            let (height, water) = at(i, j);
            let (east, south) = (at(i + 1, j).0, at(i, j + 1).0);
            let colour: [f32; 3] = if height < water {
                if water > SEA_LEVEL {
                    [90.0, 190.0, 235.0]
                } else {
                    let depth = (SEA_LEVEL - height).clamp(0, 30) as f32 / 30.0;
                    [20.0 + 30.0 * (1.0 - depth), 70.0 + 90.0 * (1.0 - depth), 150.0 + 80.0 * (1.0 - depth)]
                }
            } else {
                let rise = (height - SEA_LEVEL).clamp(0, 160) as f32 / 160.0;
                let base = [70.0 + 150.0 * rise, 140.0 + 60.0 * rise - 80.0 * rise * rise, 60.0 + 140.0 * rise];
                // Light from the north-west, the slope in blocks a block.
                let (sx, sz) = ((east - height) as f32 / scale as f32, (south - height) as f32 / scale as f32);
                let shade = (1.0 + 2.2 * (sx + sz)).clamp(0.35, 1.6);
                [base[0] * shade, base[1] * shade, base[2] * shade]
            };
            pixels.extend(colour.map(|c| c.clamp(0.0, 255.0) as u8));
        }
    }
    save_map(name, side as u32, side as u32, pixels);
}

/// A height section across a valley: the ground every two blocks from
/// `half` blocks on one side of `(x, z)` to `half` on the other, square to
/// the way `(ax, az)` the water runs, drawn as a profile with the sea's
/// level ruled across it.
fn section(gen: &WorldGen, name: &str, (x, z): (f64, f64), (ax, az): (f64, f64), half: i32) {
    let lap = gen.circumference().unwrap();
    let length = ax.hypot(az);
    let (nx, nz) = (-az / length, ax / length);
    let heights: Vec<i32> = (-half / 2..=half / 2)
        .map(|k| {
            let d = f64::from(k * 2);
            let (gx, gz) = (((x + nx * d).round() as i32).rem_euclid(lap), (z + nz * d).round() as i32);
            gen.height_on_planet(gx, gz)
        })
        .collect();
    let (w, h) = (heights.len() as u32 * 2, 300u32);
    let top = heights.iter().copied().max().unwrap_or(SEA_LEVEL).max(SEA_LEVEL + 10) + 5;
    let bottom = heights.iter().copied().min().unwrap_or(SEA_LEVEL).min(SEA_LEVEL) - 5;
    let y_of = |height: i32| ((top - height) as f32 / (top - bottom) as f32 * (h - 1) as f32) as u32;
    let mut pixels = vec![255u8; (w * h * 3) as usize];
    let mut put = |px: u32, py: u32, c: [u8; 3]| {
        if px < w && py < h {
            let at = ((py * w + px) * 3) as usize;
            pixels[at..at + 3].copy_from_slice(&c);
        }
    };
    let sea = y_of(SEA_LEVEL);
    for (k, &height) in heights.iter().enumerate() {
        let ground = y_of(height);
        for px in [k as u32 * 2, k as u32 * 2 + 1] {
            for py in ground..h {
                put(px, py, if py == ground { [40, 30, 20] } else { [170, 150, 110] });
            }
            for py in sea..ground {
                put(px, py, [60, 120, 230]);
            }
        }
    }
    for px in 0..w {
        put(px, sea, [30, 60, 200]);
    }
    save_map(name, w, h, pixels);
    println!(
        "{name}: {} blocks across, lowest {} highest {} (sea {SEA_LEVEL}): {:?}",
        half * 2,
        heights.iter().min().unwrap(),
        heights.iter().max().unwrap(),
        heights.iter().step_by(10).collect::<Vec<_>>()
    );
}

/// **The relief of the wettest region of a small planet, shaded**, eight
/// kilometres at eight blocks a pixel and two at two, the second at
/// `PRIMITIVE_MAP_DETAIL`; close-ups at `PRIMITIVE_MAP_PLACES`
/// (`name:x,z,side,scale;...`, planet blocks), and sections across valleys
/// at `PRIMITIVE_MAP_SECTIONS` (`name:x,z,ax,az,half;...`). Places, not
/// searches, so a build before a change draws the same ones.
#[test]
#[ignore = "a picture: writes shaded relief maps"]
fn draw_the_relief_maps() {
    let gen = drained(map_seed());
    let ((rx, rz), _) = wet_regions(&gen)[0];
    let (x0, z0) = (rx * CORE * NODE, rz * CORE * NODE);
    let detail = std::env::var("PRIMITIVE_MAP_DETAIL")
        .ok()
        .and_then(|v| v.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))))
        .unwrap_or((x0 + 3072, z0 + 3072));
    relief_map(&gen, "relief_region.png", (x0, z0), 1024, 8);
    relief_map(&gen, "relief_detail.png", detail, 1024, 2);
    for place in std::env::var("PRIMITIVE_MAP_PLACES").unwrap_or_default().split(';').filter(|p| !p.is_empty()) {
        let (name, rest) = place.split_once(':').expect("name:x,z,side,scale");
        let v: Vec<i32> = rest.split(',').map(|n| n.trim().parse().expect("a number")).collect();
        let [x, z, side, scale] = v[..] else { panic!("x,z,side,scale") };
        relief_map(&gen, &format!("{name}.png"), (x - side * scale / 2, z - side * scale / 2), side, scale);
    }
    for cut in std::env::var("PRIMITIVE_MAP_SECTIONS").unwrap_or_default().split(';').filter(|p| !p.is_empty()) {
        let (name, rest) = cut.split_once(':').expect("name:x,z,ax,az,half");
        let v: Vec<f64> = rest.split(',').map(|n| n.trim().parse().expect("a number")).collect();
        let [x, z, ax, az, half] = v[..] else { panic!("x,z,ax,az,half") };
        section(&gen, &format!("{name}.png"), (x, z), (ax, az), half as i32);
    }
}

/// **Where to look**, printed as `draw_the_relief_maps` reads it: the
/// first delta and estuary of the small planet, a gorge -- a channel of the
/// wettest region where the broad country is highest -- and a floodplain,
/// where it is lowest and the river widest.
#[test]
#[ignore = "a probe: prints the places the relief maps are drawn at"]
fn print_the_valley_places() {
    // The broad country under a channel, where, and which way it runs.
    type Spot = (f64, (f64, f64), (f64, f64));
    use super::super::trunks::MouthKind;
    let gen = drained(map_seed());
    let lap = gen.circumference().unwrap();
    let (mouths, spacing) = gen.trunk_mouths();
    let mut places = Vec::new();
    for kind in [MouthKind::Delta, MouthKind::Estuary] {
        if let Some(m) = mouths.iter().find(|m| m.kind == kind) {
            let (x, z) = gen.trunk_unbend(spacing, m.apex.0, m.apex.1);
            let (x, z) = ((x.round() as i32).rem_euclid(lap), z.round() as i32);
            println!("{kind:?} at {x},{z}: {m:?}");
            places.push(format!("{kind:?}:{x},{z},1024,4"));
        }
    }
    let ((rx, rz), _) = wet_regions(&gen)[0];
    let mut gorge: Option<Spot> = None;
    let mut plain: Option<Spot> = None;
    for (ix, iz) in WorldGen::catchment_cells(rx, rz) {
        let Some(span) = gen.catchment_spans_in(rx, rz, ix, iz)[1] else { continue };
        let ground = lerp(span.ground.0, span.ground.1, 0.5);
        let share = lerp(span.share.0, span.share.1, 0.5);
        let at = span.piece.at(0.5);
        let near = span.piece.nearest(at);
        if gen.polar_cap((at.0.round() as i32).rem_euclid(lap), at.1.round() as i32) > 0.0 {
            continue;
        }
        if share > 0.3 && gorge.is_none_or(|(g, _, _)| ground > g) {
            gorge = Some((ground, at, near.along));
        }
        if share > 0.9 && plain.is_none_or(|(g, _, _)| ground < g) && ground > f64::from(SEA_LEVEL) + 2.0 {
            plain = Some((ground, at, near.along));
        }
    }
    let mut sections = Vec::new();
    for (name, found) in [("section_gorge", gorge), ("section_floodplain", plain)] {
        if let Some((ground, (x, z), (ax, az))) = found {
            println!("{name}: broad country {ground:.1} at {x:.0},{z:.0}");
            sections.push(format!("{name}:{:.0},{:.0},{ax:.3},{az:.3},500", x.rem_euclid(f64::from(lap)), z));
            places.push(format!("{}:{:.0},{:.0},512,2", name.replace("section_", "close_"), x.rem_euclid(f64::from(lap)), z));
        }
    }
    println!("PRIMITIVE_MAP_PLACES=\"{}\"", places.join(";"));
    println!("PRIMITIVE_MAP_SECTIONS=\"{}\"", sections.join(";"));
}

/// Prints how one column's height is made, for `PRIMITIVE_PROBE=x,z`.
#[test]
#[ignore = "a probe: prints one column's height term by term"]
fn probe_a_column() {
    let gen = drained(1337);
    let at = std::env::var("PRIMITIVE_PROBE").unwrap_or_else(|_| "59189,3508".into());
    let (x, z) = at.split_once(',').map(|(a, b)| (a.parse::<i32>().unwrap(), b.parse::<i32>().unwrap())).unwrap();
    let (land, island) = gen.land_before_rivers(x, z);
    println!("land {land:.2} island {island} delta {:?}", gen.delta_at(x, z));
    println!("reach {:?}", gen.catchment_reach(x, z));
    println!("trunk reach {:?}", gen.trunk_reach(x, z));
    let (order, cut) = gen.network_cut(Network::Trunk, x, z, land);
    println!("trunk cut channel {:.2} carve {:.2} half {:.1}", cut.channel, cut.carve, order.half_width);
    let after_trunk = gen.cut_order(&order, x, z, land, &cut);
    let (order, cut) = gen.network_cut(Network::Branches, x, z, after_trunk);
    println!("after trunk {after_trunk:.2}; branch cut channel {:.2} groove {:.2} bed {:.2} carve {:.2} mask {:.2} half {:.1}", cut.channel, cut.groove, cut.bed, cut.carve, cut.mask, order.half_width);
    println!("cut_rivers {:?}", gen.cut_rivers(x, z, land));
    println!("terrain {} height {}", gen.terrain_height(x, z), gen.height_on_planet(x, z));
}

/// **A widening channel's bank never jumps**: at one column, a channel's
/// edge as its width grows by a tenth of a block at a time, from a brook's to
/// an estuary's, moves by no more than the width did and a little -- where
/// `river_bank` read alone jumped by a fifth of the width whenever the width
/// changed the lap's whole number of noise cells, a comb of teeth along
/// both banks of every great river (`graph_bank`).
#[test]
fn a_widening_channels_bank_never_jumps() {
    let gen = drained(1337);
    let (mut worst, mut old_worst) = (0.0f64, 0.0f64);
    for (x, z) in [(61_866.0, 3_300.0), (52_130.0, -18_088.0), (12_345.0, 4_321.0)] {
        let mut half = 6.0;
        let (mut last, mut last_old): (Option<f64>, Option<f64>) = (None, None);
        while half < 600.0 {
            let order = RiverOrder { half_width: half, ..RiverOrder::trunk_between(0.5) };
            let edge = gen.graph_bank(&order, x, z, 1.0, 10.0).edge / half;
            let old = gen.river_bank(&order, x, z, 1.0, 10.0, 0.0).edge / half;
            if let (Some(a), Some(b)) = (last, last_old) {
                worst = worst.max((edge - a).abs());
                old_worst = old_worst.max((old - b).abs());
            }
            (last, last_old) = (Some(edge), Some(old));
            half += 0.1;
        }
    }
    println!("the bank's share of its width moved at most {worst:.4} a tenth of a block; read alone, {old_worst:.4}");
    assert!(worst < 0.01, "a bank jumped by {worst:.3} of its width");
}
