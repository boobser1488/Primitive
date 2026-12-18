//! Finds places in a world worth standing in, and prints their
//! coordinates.
//!
//! ## Why this exists
//!
//! `PRIMITIVE_TEST_SPAWN=<x>,<z>` puts a player anywhere in any world,
//! and the question it leaves is *which x and which z*. The answer used
//! to be "walk around until you find something", which is the hand-run
//! experiment CLAUDE.md refuses: the next person who needs a picture of
//! a bog at the edge of a wood has to go looking again, and the picture
//! they come back with is of a different bog.
//!
//! So the generator is asked instead. It knows where the rivers are,
//! where the ground breaks into a face, where the copper shows and where
//! a cave opens, and it knows it in a second without a window.
//!
//! ```text
//! cargo run --release -p primitive_shared --example scout -- 1337 temperate 24
//! ```
//!
//! Seed, zone, and how many chunks out from the origin to look. What
//! comes out is a handful of columns per kind of place, best first, in
//! the form `PRIMITIVE_TEST_SPAWN` takes.
//!
//! ## What it is not
//!
//! Not a test and not a check: it asserts nothing and nothing depends on
//! it. It is the map-reading half of the screenshot tools, next to
//! `WorldGen::dump_the_world_to_pngs`, which answers "does this world
//! read as a world" where this one answers "where in it should the
//! camera stand".

use primitive_shared::types::{
    self, BlockId, BLOCK_AIR, BLOCK_CLAY, BLOCK_COPPER_ORE, BLOCK_FLINT, BLOCK_GRAVEL,
    BLOCK_PEAT, BLOCK_PEBBLE, BLOCK_SNOW, BLOCK_WATER, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z,
};
use primitive_shared::types::ChunkPos;

use primitive_shared::worldgen::{Biome, Preset, Scale, WorldGen, Zone, SEA_LEVEL};

/// One place, with the number that decides whether it beats another one
/// of the same kind.
struct Spot {
    score: f32,
    x: i32,
    z: i32,
    y: i32,
    note: String,
    /// For a homestead: the water column it was found by, so the bank
    /// can be measured against the water's real surface afterwards.
    water: Option<(i32, i32)>,
}

/// The kinds of place worth photographing, in the order the shot list
/// wants them.
const KINDS: [&str; 11] = [
    "homestead", "vista", "river", "shore", "marsh", "lake", "snow", "cliff", "cave", "copper", "shingle",
];

fn main() {
    // `scout <seed> <zone> map <x> <z> [span]` prints the country round
    // one column instead of searching for places: heights and biomes on
    // a grid, which is what a camera position is chosen from. Finding a
    // river forty blocks away is not the same as knowing which way it
    // runs, and a shot aimed at the wrong side of a hill is a shot of a
    // hill.
    let words: Vec<String> = std::env::args().skip(1).collect();
    if let Some(at) = words.iter().position(|word| word == "map") {
        let seed: u32 = words.first().and_then(|raw| raw.parse().ok()).unwrap_or(1337);
        let zone = words.get(1).and_then(|raw| Zone::parse(raw)).unwrap_or(Zone::Temperate);
        let gen = WorldGen::with_scale(seed, Preset::Normal, zone, Scale::Landforms);
        let x: i32 = words.get(at + 1).and_then(|raw| raw.parse().ok()).unwrap_or(0);
        let z: i32 = words.get(at + 2).and_then(|raw| raw.parse().ok()).unwrap_or(0);
        let span: i32 = words.get(at + 3).and_then(|raw| raw.parse().ok()).unwrap_or(128);
        let cell: i32 = words.get(at + 4).and_then(|raw| raw.parse().ok()).unwrap_or(8);
        map(&gen, x, z, span, cell.max(1));
        return;
    }

    // `scout <seed> <zone> column <x> <z>` prints one column of real
    // blocks, top to bottom. A cave is a hole with a *height*, and no
    // map says where to put the camera inside one.
    if let Some(at) = words.iter().position(|word| word == "column") {
        let seed: u32 = words.first().and_then(|raw| raw.parse().ok()).unwrap_or(1337);
        let zone = words.get(1).and_then(|raw| Zone::parse(raw)).unwrap_or(Zone::Temperate);
        let gen = WorldGen::with_scale(seed, Preset::Normal, zone, Scale::Landforms);
        let x: i32 = words.get(at + 1).and_then(|raw| raw.parse().ok()).unwrap_or(0);
        let z: i32 = words.get(at + 2).and_then(|raw| raw.parse().ok()).unwrap_or(0);
        let chunk = gen.generate_chunk(ChunkPos::new(x.div_euclid(16), z.div_euclid(16)));
        let (lx, lz) = (x.rem_euclid(16) as usize, z.rem_euclid(16) as usize);
        let top = (gen.height_at(x, z) + 4).min(CHUNK_SIZE_Y as i32 - 1);
        println!("# column {x},{z}, ground {}", gen.height_at(x, z));
        for y in (1..=top).rev() {
            let block = chunk.get(lx, y as usize, lz);
            println!("  y={y:>3}  {}", types::block_name(types::block_kind(block)));
        }
        return;
    }

    let mut args = std::env::args().skip(1);
    let seed: u32 = args
        .next()
        .and_then(|raw| raw.parse().ok())
        .unwrap_or(1337);
    let zone = args
        .next()
        .and_then(|raw| Zone::parse(&raw))
        .unwrap_or(Zone::Temperate);
    let reach: i32 = args.next().and_then(|raw| raw.parse().ok()).unwrap_or(16);

    // Landforms, always: it is what a new world is, and the tells this
    // is looking for -- the outcrops, the shingle, the talus at a cave
    // mouth -- are its. See `worldgen::Scale`.
    let gen = WorldGen::with_scale(seed, Preset::Normal, zone, Scale::Landforms);
    println!("# seed {seed}, zone {}, landforms, {reach} chunks out", zone.name());

    let mut found: Vec<(&'static str, Vec<Spot>)> =
        KINDS.iter().map(|kind| (*kind, Vec::new())).collect();

    for cz in -reach..reach {
        for cx in -reach..reach {
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            // One column in nine: the places being looked for are tens
            // of blocks across, and sampling every column costs nine
            // times as long to find the same hill.
            for lz in (1..CHUNK_SIZE_Z - 1).step_by(3) {
                for lx in (1..CHUNK_SIZE_X - 1).step_by(3) {
                    let gx = cx * CHUNK_SIZE_X as i32 + lx as i32;
                    let gz = cz * CHUNK_SIZE_Z as i32 + lz as i32;
                    let column = Column::read(&chunk, lx, lz);
                    judge(&gen, gx, gz, &column, &mut found);
                }
            }
        }
    }

    for (kind, spots) in found.iter_mut() {
        spots.sort_by(|a, b| b.score.total_cmp(&a.score));
        if *kind == "homestead" {
            gentle_banks(&gen, spots);
            spots.sort_by(|a, b| b.score.total_cmp(&a.score));
        }
        // Only places that are not each other: the best hill and the
        // column four along from it are one picture, and a list of six
        // of them is a list of one.
        let mut kept: Vec<&Spot> = Vec::new();
        for spot in spots.iter() {
            if kept
                .iter()
                .any(|other| (other.x - spot.x).abs() < 96 && (other.z - spot.z).abs() < 96)
            {
                continue;
            }
            kept.push(spot);
            if kept.len() == 5 {
                break;
            }
        }
        println!("\n--- {kind} ---");
        if kept.is_empty() {
            println!("  none in this square");
        }
        for spot in kept {
            println!(
                "  PRIMITIVE_TEST_SPAWN={},{}   ground {}   {}",
                spot.x, spot.z, spot.y, spot.note
            );
        }
    }
}

/// **How far above its water a homestead stands, measured on the water.**
///
/// The noise says where a river is but not where its surface is -- a river
/// runs in a channel cut a few blocks into the country, and the height the
/// generator reports for it is its bed. A field is watered from a ditch at
/// its own level or one below (GUIDE, "Вода, тепло и заморозки"), so a yard
/// four blocks over the water is a yard whose field cannot be watered from
/// it, however pretty the bank. So the best few hundred are looked at again
/// with the chunk under their water generated, and scored on the climb from
/// the water's real surface to the yard: a gentle shore beats a cut bank.
///
/// Afterwards and only for the leaders, because a chunk is the expensive
/// thing here and the first pass already paid for one per column it read.
fn gentle_banks(gen: &WorldGen, spots: &mut [Spot]) {
    let mut chunks: std::collections::HashMap<(i32, i32), primitive_shared::types::Chunk> = std::collections::HashMap::new();
    for spot in spots.iter_mut().take(400) {
        let Some((wx, wz)) = spot.water else { continue };
        let key = (wx.div_euclid(16), wz.div_euclid(16));
        let chunk = chunks.entry(key).or_insert_with(|| gen.generate_chunk(ChunkPos::new(key.0, key.1)));
        let (lx, lz) = (wx.rem_euclid(16) as usize, wz.rem_euclid(16) as usize);
        let surface = (0..CHUNK_SIZE_Y).rev().find(|&y| types::block_kind(chunk.get(lx, y, lz)) == BLOCK_WATER);
        let Some(surface) = surface else {
            spot.score -= 100.0;
            continue;
        };
        let rise = spot.y - surface as i32;
        // The steepest step between the yard and the water, two blocks at a
        // time along the line to it: a cut bank is a wall in the picture.
        let (dx, dz) = ((wx - spot.x).signum(), (wz - spot.z).signum());
        let reach = (wx - spot.x).abs().max((wz - spot.z).abs());
        let mut steepest = 0;
        let mut last = gen.height_at(spot.x, spot.z);
        for step in (2..reach).step_by(2) {
            let h = gen.height_at(spot.x + dx * step, spot.z + dz * step).max(surface as i32);
            steepest = steepest.max(last - h);
            last = h;
        }
        spot.score -= (rise - 2).max(0) as f32 * 6.0 + (steepest - 1).max(0) as f32 * 5.0;
        spot.note = format!("{}, {rise} over the water, steepest step {steepest}", spot.note);
    }
}

/// What one column of a generated chunk turned out to hold.
struct Column {
    /// The top of the solid ground, air and water ignored.
    top: i32,
    /// The top of the water over it, if any.
    water: Option<i32>,
    /// What is lying on the ground: gravel, pebbles, flint, snow.
    over: BlockId,
    /// The ground's own top block.
    surface: BlockId,
    /// Air cells between the ground's top and thirty blocks under it:
    /// a cave, or a hole down into one.
    hollow: i32,
    /// Clay and ore anywhere in the column, with the highest cell of
    /// each, because what matters is whether it can be *seen*.
    clay: Option<i32>,
    ore: Option<i32>,
}

impl Column {
    fn read(chunk: &primitive_shared::types::Chunk, lx: usize, lz: usize) -> Column {
        let mut top = 0;
        let mut water = None;
        let mut over = BLOCK_AIR;
        let mut surface = BLOCK_AIR;
        let (mut clay, mut ore) = (None, None);
        for y in (0..CHUNK_SIZE_Y).rev() {
            let block = chunk.get(lx, y, lz);
            let kind = types::block_kind(block);
            if kind == BLOCK_WATER {
                water.get_or_insert(y as i32);
                continue;
            }
            if kind == BLOCK_AIR {
                continue;
            }
            if top == 0 {
                top = y as i32;
                surface = kind;
                // What is standing on it is the cell above, which the
                // loop has already passed: read it back rather than
                // remembering every cell.
                over = types::block_kind(chunk.get(lx, (y + 1).min(CHUNK_SIZE_Y - 1), lz));
            }
            if kind == BLOCK_CLAY {
                clay.get_or_insert(y as i32);
            }
            if kind == BLOCK_COPPER_ORE {
                ore.get_or_insert(y as i32);
            }
        }
        let mut hollow = 0;
        for y in (top - 30).max(1)..top {
            if types::block_kind(chunk.get(lx, y as usize, lz)) == BLOCK_AIR {
                hollow += 1;
            }
        }
        Column {
            top,
            water,
            over,
            surface,
            hollow,
            clay,
            ore,
        }
    }
}

/// Sorts one column into whichever lists it belongs in.
///
/// Each arm scores rather than accepts, because "is this a good place to
/// stand" has no threshold: what is wanted is the best few of whatever
/// the square holds, and a threshold turns a world with no mountains in
/// it into a run that prints nothing.
fn judge(
    gen: &WorldGen,
    gx: i32,
    gz: i32,
    here: &Column,
    found: &mut [(&'static str, Vec<Spot>)],
) {
    let biome = gen.biome_at(gx, gz);
    let dry = here.water.is_none();
    // **A place to live**, which is what the homestead pictures were
    // looked for with: level ground to build on, water a short walk
    // off, a wood within reach and higher country behind. Every other
    // kind here is a place to *look at*; this one has to hold a house,
    // a pen and a field, so flatness is not a bonus but the entry fee --
    // a house on a slope is a house on stilts, and the generator's
    // meadows are rarely level for twenty blocks.
    if dry && here.top > SEA_LEVEL && here.top < SEA_LEVEL + 14 {
        let ground = gen.height_at(gx, gz);
        let mut low = ground;
        let mut high = ground;
        for dz in (-10..=10).step_by(5) {
            for dx in (-10..=10).step_by(5) {
                let h = gen.height_at(gx + dx, gz + dz);
                low = low.min(h);
                high = high.max(h);
            }
        }
        let rough = (high - low) as f32;
        if rough <= 3.0 {
            let is_water = |x: i32, z: i32| {
                gen.height_at(x, z) < SEA_LEVEL || matches!(gen.biome_at(x, z), Biome::River)
            };
            let water = [14, 20, 26, 34].iter().find_map(|r| {
                [(*r, 0, "E"), (-*r, 0, "W"), (0, *r, "S"), (0, -*r, "N")]
                    .into_iter()
                    .find(|(dx, dz, _)| is_water(gx + dx, gz + dz))
                    .map(|(_, _, way)| (*r, way))
            });
            let wood = [30, 45, 60]
                .iter()
                .flat_map(|r| [(*r, 0), (-*r, 0), (0, *r), (0, -*r)])
                .filter(|(dx, dz)| {
                    matches!(gen.biome_at(gx + dx, gz + dz), Biome::Forest | Biome::BirchForest | Biome::Taiga)
                })
                .count() as f32;
            let hills = [80, 110]
                .iter()
                .flat_map(|r| [(*r, 0), (-*r, 0), (0, *r), (0, -*r), (*r, *r), (-*r, -*r), (*r, -*r), (-*r, *r)])
                .map(|(dx, dz)| gen.height_at(gx + dx, gz + dz) - ground)
                .max()
                .unwrap_or(0)
                .max(0) as f32;
            let meadow = f32::from(matches!(biome, Biome::Plains | Biome::Steppe)) * 10.0;
            if let Some((reach, way)) = water {
                let (dx, dz) = match way {
                    "E" => (reach, 0),
                    "W" => (-reach, 0),
                    "S" => (0, reach),
                    _ => (0, -reach),
                };
                if let Some((_, spots)) = found.iter_mut().find(|(name, _)| *name == "homestead") {
                    spots.push(Spot {
                        score: meadow + wood * 3.0 + hills.min(30.0) - rough * 4.0 - reach as f32 * 0.3,
                        x: gx,
                        z: gz,
                        y: ground,
                        note: format!(
                            "{} -- level to {rough:.0}, water {reach} {way}, wood {wood:.0}/12, hills +{hills:.0}",
                            biome.name()
                        ),
                        water: Some((gx + dx, gz + dz)),
                    });
                }
            }
        }
    }

    let mut push = |kind: &str, score: f32, note: String| {
        if let Some((_, spots)) = found.iter_mut().find(|(name, _)| *name == kind) {
            spots.push(Spot {
                score,
                x: gx,
                z: gz,
                y: here.top,
                note,
                water: None,
            });
        }
    };

    // How the ground around this column lies, which is most of what
    // makes a place worth standing in: a view wants a long way down and
    // nothing in the way, a cliff wants the drop to be close.
    let ring: Vec<i32> = [16, 32, 64]
        .iter()
        .flat_map(|r| {
            [(*r, 0), (-*r, 0), (0, *r), (0, -*r), (*r, *r), (-*r, -*r)]
                .into_iter()
                .map(|(dx, dz)| gen.height_at(gx + dx, gz + dz))
        })
        .collect();
    let lowest = ring.iter().copied().min().unwrap_or(here.top);
    let highest = ring.iter().copied().max().unwrap_or(here.top);
    let near: Vec<i32> = [3, 5, 8]
        .iter()
        .flat_map(|r| {
            [(*r, 0), (-*r, 0), (0, *r), (0, -*r)]
                .into_iter()
                .map(|(dx, dz)| gen.height_at(gx + dx, gz + dz))
        })
        .collect();
    let near_low = near.iter().copied().min().unwrap_or(here.top);

    // Water within sight, which is what turns a hill into a valley.
    let mut water_near = false;
    for r in [24, 48, 80] {
        for (dx, dz) in [(r, 0), (-r, 0), (0, r), (0, -r), (r, r), (-r, -r), (r, -r), (-r, r)] {
            if gen.height_at(gx + dx, gz + dz) <= SEA_LEVEL {
                water_near = true;
            }
        }
    }

    if dry && here.top > SEA_LEVEL + 6 {
        // A vista is height over the country round it, not height over
        // the sea: a plateau whose neighbours are as high is a field.
        let fall = (here.top - lowest) as f32;
        let blocked = (highest - here.top).max(0) as f32;
        let score = fall - blocked * 1.5 + if water_near { 14.0 } else { 0.0 };
        push(
            "vista",
            score,
            format!("{} -- falls {fall:.0} blocks, water {water_near}", biome.name()),
        );
    }

    // A bank over a river, which is the picture the wide shot wants and
    // the one the `vista` score keeps giving the sea instead: a river is
    // a line through country rather than an edge of it, so what is asked
    // for is water *close* and land on both sides of it.
    if dry && here.top > SEA_LEVEL + 8 {
        let mut river = None;
        for r in [12, 24, 40, 64] {
            for (dx, dz) in [(r, 0), (-r, 0), (0, r), (0, -r), (r, r), (-r, -r), (r, -r), (-r, r)] {
                if matches!(gen.biome_at(gx + dx, gz + dz), Biome::River) {
                    river.get_or_insert(r);
                }
            }
        }
        if let Some(reach) = river {
            // Green country rather than bare rock: what makes a river
            // valley read as one is the wood on the far bank.
            let green = f32::from(matches!(
                biome,
                Biome::Forest | Biome::BirchForest | Biome::Plains | Biome::Hills | Biome::Steppe
            )) * 14.0;
            push(
                "river",
                (here.top - SEA_LEVEL) as f32 + green - reach as f32 * 0.2,
                format!("{} -- river {reach} blocks off, bank {} above the sea", biome.name(), here.top - SEA_LEVEL),
            );
        }
    }

    if dry && matches!(biome, Biome::Beach) && here.top >= SEA_LEVEL && here.top < SEA_LEVEL + 6 {
        // A beach worth photographing has some land behind it: a sand
        // bar with sea on both sides photographs as a puddle.
        let behind = (highest - SEA_LEVEL).max(0) as f32;
        push("shore", behind, format!("beach, land behind rises {behind:.0}"));
    }

    if matches!(biome, Biome::Bog | Biome::Swamp) {
        // The edge rather than the middle: standing water against the
        // wood it soaked is the picture, and the middle of a bog is a
        // flat brown field.
        let edge = [24, 48]
            .iter()
            .flat_map(|r| [(*r, 0), (-*r, 0), (0, *r), (0, -*r)])
            .filter(|(dx, dz)| !matches!(gen.biome_at(gx + dx, gz + dz), Biome::Bog | Biome::Swamp))
            .count() as f32;
        let peat = f32::from(here.surface == BLOCK_PEAT || here.over == BLOCK_PEAT) * 6.0;
        // **Standing water or it is not a marsh in a picture.** Every
        // bog this found without it came back as a photograph of a
        // brown field: the water is what says "wet" from twenty blocks
        // away, and the peat under it says nothing at all.
        push(
            "marsh",
            edge + peat + f32::from(here.water.is_some()) * 30.0,
            format!("{} -- {edge:.0} of eight samples are out of it", biome.name()),
        );
    }

    // A lake: standing water well above the sea with land all round it.
    // The sea is excluded by the height of the water itself, which is
    // what `LAKE_MIN_WATER` means in the generator.
    if let Some(surface) = here.water.filter(|level| *level > SEA_LEVEL + 3) {
        let rim = (highest - surface).max(0) as f32;
        push(
            "lake",
            rim + f32::from(matches!(biome, Biome::Forest | Biome::Hills | Biome::Taiga)) * 8.0,
            format!("{} -- water at {surface}, rim {rim:.0} above", biome.name()),
        );
    }

    if dry && (here.over == BLOCK_SNOW || matches!(biome, Biome::SnowyPeaks | Biome::Tundra)) {
        // Snow on a slope, not snow on a plain: the picture is the
        // hillside, and a white field is a white rectangle.
        let slope = (here.top - near_low) as f32;
        push(
            "snow",
            slope + f32::from(here.over == BLOCK_SNOW) * 10.0,
            format!("{} -- slope {slope:.0} in eight blocks", biome.name()),
        );
    }

    if dry {
        // A cut in the ground: the steeper and the nearer the better,
        // because what is being photographed is the *section* -- turf,
        // soil, clay, stone -- and a gentle slope shows none of it.
        //
        // **Measured against the ground and not against `top`**, which
        // is the highest block in the column and therefore the top of
        // whatever tree is standing on it. The first version used
        // `top`, called every wood a cliff, and sent the camera to a
        // flat meadow eight times running.
        let drop = (gen.height_at(gx, gz) - near_low) as f32;
        if drop >= 6.0 {
            let clay = here.clay.map_or(0.0, |y| {
                // Clay that is above the bottom of the drop is clay in
                // the face rather than clay under the field.
                f32::from(y as f32 > near_low as f32) * 10.0
            });
            push(
                "cliff",
                drop + clay,
                format!(
                    "{} -- drops {drop:.0} within eight blocks{}",
                    biome.name(),
                    if clay > 0.0 { ", clay in the face" } else { "" }
                ),
            );
        }
    }

    if dry && here.hollow >= 4 {
        // A hole in the hill. The talus round a mouth is the
        // generator's own tell (see `tells_tests`), so rubble on the
        // ground beside a hollow column is what says "this opens".
        let talus = f32::from(matches!(here.over, BLOCK_GRAVEL | BLOCK_PEBBLE)) * 12.0;
        let ore = here.ore.map_or(0.0, |_| 6.0);
        let clay = here.clay.map_or(0.0, |_| 4.0);
        push(
            "cave",
            here.hollow as f32 + talus + ore + clay,
            format!(
                "{} -- {} air cells under the surface{}{}",
                biome.name(),
                here.hollow,
                if talus > 0.0 { ", broken rock at the mouth" } else { "" },
                if ore > 0.0 { ", copper in the column" } else { "" }
            ),
        );
    }

    if here.surface == BLOCK_COPPER_ORE || here.over == BLOCK_COPPER_ORE {
        let slope = (here.top - near_low) as f32;
        push("copper", slope + 20.0, format!("{} -- copper showing", biome.name()));
    }

    if dry && matches!(here.over, BLOCK_FLINT | BLOCK_GRAVEL | BLOCK_PEBBLE) {
        // Shingle is only a picture beside water: the same gravel in
        // the middle of a meadow is a grey patch.
        let beside_water = here.top <= SEA_LEVEL + 3 || water_near;
        push(
            "shingle",
            f32::from(beside_water) * 10.0 + f32::from(here.over == BLOCK_FLINT) * 6.0,
            format!("{} -- {} on the ground", biome.name(), types::block_name(here.over)),
        );
    }
}

/// The country round one column, as two grids: heights, and a letter a
/// biome. Eight blocks a cell, so a screenful is a few hundred blocks.
fn map(gen: &WorldGen, cx: i32, cz: i32, span: i32, cell: i32) {
    let cell_size = cell;
    let half = span / 2;
    println!("# heights, {cell_size} blocks a cell, centre {cx},{cz} marked +");
    print!("        ");
    for dx in (-half..=half).step_by(cell_size as usize) {
        print!("{:>4}", cx + dx);
    }
    println!();
    for dz in (-half..=half).step_by(cell_size as usize) {
        print!("{:>7} ", cz + dz);
        for dx in (-half..=half).step_by(cell_size as usize) {
            let height = gen.height_at(cx + dx, cz + dz);
            if dx == 0 && dz == 0 {
                print!("{height:>3}+");
            } else {
                print!("{height:>4}");
            }
        }
        println!();
    }
    println!("
# biomes, first letters");
    for dz in (-half..=half).step_by(cell_size as usize) {
        print!("{:>7} ", cz + dz);
        for dx in (-half..=half).step_by(cell_size as usize) {
            let name = gen.biome_at(cx + dx, cz + dz).name();
            print!("{:>4}", &name[..name.len().min(3)]);
        }
        println!();
    }
}
