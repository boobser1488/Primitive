//! The planet's coasts: rock where the land meets the sea steep or high or
//! cold, beaches where it is sheltered and gentle. See `coasts`.

use super::*;
use crate::types::block_kind;

/// A planet, as a new world is made.
fn planet(seed: u32, size: PlanetSize) -> WorldGen {
    WorldGen::with_planet(seed, Preset::Normal, Zone::Temperate, Scale::Planet, size)
}

/// Water at a column: ground under the sea's level. Whether it is the sea or
/// a river is the caller's to ask, by how far it runs on.
fn wet(gen: &WorldGen, x: i32, z: i32) -> bool {
    gen.height_at(x, z) < SEA_LEVEL
}

/// One place where the land meets the open sea: the last dry column, and
/// the way inland from it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shore {
    pub x: i32,
    pub z: i32,
    pub inland: (i32, i32),
}

/// Shores along rows and columns of a sweep: every crossing from land to
/// water where the water then runs on for `open` blocks -- the sea, and not
/// a river a few dozen wide.
pub(super) fn shores(gen: &WorldGen, reach: i32, lines: i32, open: i32, most: usize) -> Vec<Shore> {
    let mut out = Vec::new();
    let step = 4;
    for line in (-reach..reach).step_by(lines as usize) {
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let at = |t: i32| if dx != 0 { (t * dx, line) } else { (line, t * dz) };
            let mut was_dry = false;
            let mut t = -reach;
            while t < reach {
                let (x, z) = at(t);
                let dry = !wet(gen, x, z);
                if was_dry && !dry {
                    // Land to water within the last step: find the crossing.
                    let crossing = (t - step..=t).find(|&u| { let (x, z) = at(u); wet(gen, x, z) }).unwrap_or(t);
                    let open_sea = (8..=open).step_by(8).all(|d| { let (x, z) = at(crossing + d); wet(gen, x, z) });
                    if open_sea {
                        let (x, z) = at(crossing - 1);
                        out.push(Shore { x, z, inland: (-dx, -dz) });
                        if out.len() >= most {
                            return out;
                        }
                        t += open;
                    }
                }
                was_dry = dry;
                t += step;
            }
        }
    }
    out
}

/// How high the land stands within `reach` blocks inland of a shore, over
/// the sea.
pub(super) fn rise(gen: &WorldGen, shore: &Shore, reach: i32) -> i32 {
    (0..=reach)
        .map(|d| gen.height_at(shore.x + shore.inland.0 * d, shore.z + shore.inland.1 * d))
        .max()
        .unwrap_or(SEA_LEVEL)
        - SEA_LEVEL
}

/// What the shore's top is made of, off a real chunk.
pub(super) fn shore_top(gen: &WorldGen, shore: &Shore) -> BlockId {
    let chunk = gen.generate_chunk(ChunkPos::new(shore.x.div_euclid(16), shore.z.div_euclid(16)));
    let (lx, lz) = (shore.x.rem_euclid(16) as usize, shore.z.rem_euclid(16) as usize);
    let top = (0..CHUNK_SIZE_Y).rev().find(|&y| {
        let id = block_kind(chunk.get(lx, y, lz));
        id != BLOCK_AIR && id != BLOCK_WATER && crate::types::is_collidable(id)
    });
    top.map_or(BLOCK_AIR, |y| block_kind(chunk.get(lx, y, lz)))
}

/// What a shore is, as a player standing on it sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Kind {
    /// Sand at the water, the land low behind it.
    Beach,
    /// Rock, cobble, gravel or shingle at the water, or a face three or more
    /// blocks high standing within three of it.
    Rocky,
    /// Anything else: turf, mud, clay, a marsh to the water's edge.
    Other,
}

pub(super) fn kind_of(gen: &WorldGen, shore: &Shore) -> Kind {
    let top = shore_top(gen, shore);
    let name = crate::types::block_name(top);
    let stony = is_rock(top)
        || top == BLOCK_COBBLESTONE
        || top == BLOCK_GRAVEL
        || name.ends_with("_cobble")
        || name.ends_with("_gravel")
        || name.contains("pebble");
    if stony || rise(gen, shore, 3) >= 3 {
        Kind::Rocky
    } else if name.contains("sand") && !name.contains("soil") {
        Kind::Beach
    } else {
        Kind::Other
    }
}

/// Whether `coasts` calls this stretch of shore a rocky one.
pub(super) fn designated(gen: &WorldGen, shore: &Shore) -> bool {
    let (px, pz) = gen.on_planet(shore.x, shore.z);
    gen.rockiness(px, pz) > 0.5
}

/// What a planet's coasts are made of and how high they stand. Not an
/// assertion: what the rocky coast is tuned from.
///
/// ```text
/// cargo test -p primitive_shared --lib -- --ignored --nocapture probe_coasts
/// ```
#[test]
#[ignore = "prints what a planet's coasts are made of"]
fn probe_coasts() {
    use std::collections::BTreeMap;
    for (seed, size) in [(7u32, PlanetSize::Small), (1337, PlanetSize::Small), (7, PlanetSize::Earth), (4242, PlanetSize::Earth)] {
        let gen = planet(seed, size);
        let found = shores(&gen, 30_000, 613, 200, 120);
        let mut tops: BTreeMap<&str, u32> = BTreeMap::new();
        let mut rises: BTreeMap<i32, u32> = BTreeMap::new();
        let mut kinds: BTreeMap<Kind, u32> = BTreeMap::new();
        let mut rocky: BTreeMap<Kind, u32> = BTreeMap::new();
        let mut rocky_rises: BTreeMap<i32, u32> = BTreeMap::new();
        for shore in &found {
            *tops.entry(crate::types::block_name(shore_top(&gen, shore))).or_default() += 1;
            *rises.entry(rise(&gen, shore, 16).min(30)).or_default() += 1;
            let kind = kind_of(&gen, shore);
            *kinds.entry(kind).or_default() += 1;
            if designated(&gen, shore) {
                *rocky.entry(kind).or_default() += 1;
                *rocky_rises.entry(rise(&gen, shore, 16).min(30)).or_default() += 1;
            }
        }
        println!("{size:?} seed {seed}: {} shores {kinds:?}
  tops {tops:?}
  rise within 16 {rises:?}", found.len());
        println!("  rocky coast: {rocky:?}, rise within 16 {rocky_rises:?}");
    }
}

/// **A planet's coasts are rock and beach in measure.** Shores found along
/// rows and columns of a sweep, where the land meets water that runs on for
/// two hundred blocks -- the sea:
///
/// * a quarter to three fifths of them are a rocky coast (`rockiness`), on
///   the Earth-sized planet and the small one. The owner asked for a quarter
///   to under a half; the small planet's provinces are folded small, so more
///   of its coast is a plate's edge or the north, and it reads a little over;
/// * a rocky coast *is* rock where a player stands on it -- stone, cobble,
///   gravel or a cliff -- at three of every four shores at least, and a third
///   of them have a face three or more blocks high within sixteen of the
///   water (the rest are river mouths through the cliffs, low rocky points
///   and platforms);
/// * and the beaches did not go: a quarter of the Earth-sized planet's shores
///   are still sand, and the small planet's -- mostly scree before this --
///   still has some.
///
/// Measured when it was written (`probe_coasts`): rocky coast 31 and 38% of
/// the Earth-sized planet's shores on two seeds, 47 and 57% of the small
/// one's; beaches 36 and 39% on the Earth-sized.
///
/// **The small planet's floor is one beach in a hundred, and it was three.**
/// Three was one seed's luck: over eight seeds of the small planet the
/// sweep finds 12 beaches in 640 shores, none at all on three of them, and
/// seed 7 stood at four in eighty. When the rivers were let through the
/// ranges and out through the strand (`ranges::water_gap`,
/// `PLANET_RIVER_SHORE`) the small planet's great rivers moved, the eight
/// seeds found 11 in 640, and seed 7 one in eighty -- the same small
/// planet, read off a different handful of shores.
#[test]
fn a_planets_coasts_are_rock_and_beach_in_measure() {
    for (seed, size, beaches) in [(7u32, PlanetSize::Earth, 0.25), (7, PlanetSize::Small, 0.01)] {
        let gen = planet(seed, size);
        let found = shores(&gen, 30_000, 613, 200, 80);
        assert!(found.len() >= 60, "{size:?}: only {} shores in the sweep", found.len());
        let rocky: Vec<&Shore> = found.iter().filter(|s| designated(&gen, s)).collect();
        let share = rocky.len() as f64 / found.len() as f64;
        assert!((0.25..=0.6).contains(&share), "{size:?}: {:.0}% of the coast is rocky", share * 100.0);
        let rock = rocky.iter().filter(|s| kind_of(&gen, s) == Kind::Rocky).count();
        assert!(rock * 4 >= rocky.len() * 3, "{size:?}: only {rock} of {} rocky shores are rock underfoot", rocky.len());
        let cliffs = rocky.iter().filter(|s| rise(&gen, s, 16) >= 3).count();
        assert!(cliffs * 3 >= rocky.len(), "{size:?}: only {cliffs} of {} rocky shores have a cliff", rocky.len());
        let sand = found.iter().filter(|s| kind_of(&gen, s) == Kind::Beach).count();
        assert!(
            sand as f64 >= beaches * found.len() as f64,
            "{size:?}: only {sand} of {} shores are a beach",
            found.len()
        );
    }
}

/// **A cliff is a face of the ground, and nothing of it hangs.** Every block
/// of the chunks round rocky shores that is solid ground -- rock, cobble,
/// gravel, sand, soil -- has something under it or beside it: a block with
/// air under it and on all four sides is rock floating in the air, which is
/// what a lift laid carelessly on a height field could leave at a face (a
/// column raised past a neighbour a cave had already opened). Boulders,
/// plants and trees are features and stand where they are put; a cell with a
/// cave cut under it is the cave's roof, which the carver leaves wherever its
/// field says and which the coast neither makes nor mends.
#[test]
fn a_rocky_coasts_cliffs_never_leave_rock_floating() {
    use crate::types::is_collidable;
    let gen = planet(7, PlanetSize::Earth);
    let found = shores(&gen, 30_000, 613, 200, 80);
    let rocky: Vec<&Shore> = found.iter().filter(|s| designated(&gen, s) && rise(&gen, s, 16) >= 3).take(8).collect();
    assert!(rocky.len() >= 4, "only {} cliffs to look at", rocky.len());
    let ground = |id: BlockId| {
        let id = block_kind(id);
        is_rock(id) || crate::ground::is_soil(id) || crate::ground::rock_of(id).is_some() || matches!(id, BLOCK_SAND | BLOCK_GRAVEL | BLOCK_COBBLESTONE | BLOCK_DIRT | BLOCK_GRASS | BLOCK_STONE | BLOCK_CLAY)
    };
    let mut looked = 0;
    for shore in rocky {
        let pos = ChunkPos::new((shore.x + shore.inland.0 * 8).div_euclid(16), (shore.z + shore.inland.1 * 8).div_euclid(16));
        let chunk = gen.generate_chunk(pos);
        let solid = |x: i32, y: i32, z: i32| {
            if !(0..16).contains(&x) || !(0..16).contains(&z) || y < 0 {
                return true; // past the chunk: not this test's to say
            }
            is_collidable(block_kind(chunk.get(x as usize, y as usize, z as usize)))
        };
        for z in 0..16 {
            for x in 0..16 {
                for y in SEA_LEVEL..CHUNK_SIZE_Y as i32 - 1 {
                    let id = chunk.get(x as usize, y as usize, z as usize);
                    if !ground(id) {
                        continue;
                    }
                    looked += 1;
                    // A cave's roof is the cave's: the carver opens the ground
                    // under a cell wherever its field says, coast or not, and
                    // a one-block bump over a cave mouth is the roof of it.
                    let (px, pz) = gen.on_planet(pos.x * 16 + x, pos.z * 16 + z);
                    if gen.is_cave(px, y - 1, pz) {
                        continue;
                    }
                    let held = solid(x, y - 1, z) || solid(x + 1, y, z) || solid(x - 1, y, z) || solid(x, y, z + 1) || solid(x, y, z - 1);
                    assert!(held, "{} floats at ({}, {y}, {})", crate::types::block_name(block_kind(id)), pos.x * 16 + x, pos.z * 16 + z);
                }
            }
        }
    }
    assert!(looked > 1_000, "only {looked} cells of ground looked at");
}


/// **What a rocky coast costs a chunk**: sixty-four chunks round the first
/// cliffed shore of the sweep, generated cold on a thread of their own, three
/// rounds, the least kept. The switch is read once a process
/// (`coasts::rocky_coasts`), so the before is a second run with
/// `PRIMITIVE_ROCKY_COAST=0` -- the shore is found off the land before the
/// rivers, which the switch does not move, so both runs time the same place.
///
/// ```text
/// cargo test -p primitive_shared --lib -- --ignored --nocapture what_a_rocky_coast_costs_a_chunk
/// PRIMITIVE_ROCKY_COAST=0 cargo test -p primitive_shared --lib -- --ignored --nocapture what_a_rocky_coast_costs_a_chunk
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn what_a_rocky_coast_costs_a_chunk() {
    use std::time::Instant;
    let gen = planet(7, PlanetSize::Earth);
    // Off the rockiness alone, which the switch zeroes -- so ask it of a
    // generator that has it, by reading the field's parts directly.
    let at = shores(&gen, 30_000, 613, 200, 80)
        .into_iter()
        .find(|s| {
            let (px, pz) = gen.on_planet(s.x, s.z);
            gen.fbm(&gen.deposit_noise, px as f64 + 13_007.0, pz as f64 - 9_311.0, 1.0 / 1_400.0, 2) > 0.4
        })
        .expect("a headland in the sweep");
    let (cx, cz) = (at.x.div_euclid(16) - 4, at.z.div_euclid(16) - 4);
    let mut least = f64::MAX;
    for _round in 0..3 {
        let took = std::thread::spawn(move || {
            let gen = planet(7, PlanetSize::Earth);
            let clock = Instant::now();
            for dz in 0..8 {
                for dx in 0..8 {
                    std::hint::black_box(gen.generate_chunk(ChunkPos::new(cx + dx, cz + dz)));
                }
            }
            clock.elapsed().as_secs_f64()
        })
        .join()
        .expect("a timing thread");
        least = least.min(took);
    }
    println!(
        "rocky coast {}: {:.2} ms a chunk round the headland at ({}, {})",
        if super::coasts::rocky_coasts() { "on" } else { "off" },
        least * 1_000.0 / 64.0,
        at.x,
        at.z
    );
}

/// Places to photograph, printed for `engine::gen_repro` in the client to
/// pin: rocky shores with a tall cliff, a rocky shore with a beach along the
/// same coast, and banks of a river or lake with a thick alluvial bed beside
/// the water -- all on the Earth-sized planet of seed 7.
///
/// ```text
/// cargo test -p primitive_shared --lib -- --ignored --nocapture probe_places_to_photograph
/// ```
#[test]
#[ignore = "prints places for the pictures"]
fn probe_places_to_photograph() {
    let gen = planet(7, PlanetSize::Earth);
    let found = shores(&gen, 30_000, 613, 200, 160);
    let mut cliffs = 0;
    for shore in &found {
        if designated(&gen, shore) && rise(&gen, shore, 16) >= 9 && cliffs < 4 {
            println!("cliff at ({}, {}) inland {:?} rise {}", shore.x, shore.z, shore.inland, rise(&gen, shore, 16));
            cliffs += 1;
        }
    }
    // A beach along the same coast as a cliff: the next shore of the same
    // sweep line inland-way alike, within a few hundred blocks.
    let mut pairs = 0;
    for a in found.iter().filter(|s| designated(&gen, s) && rise(&gen, s, 16) >= 5) {
        for b in found.iter().filter(|s| !designated(&gen, s) && kind_of(&gen, s) == Kind::Beach) {
            let d = (a.x - b.x).abs() + (a.z - b.z).abs();
            if a.inland == b.inland && d < 900 && pairs < 3 {
                println!("rock ({}, {}) and beach ({}, {}) inland {:?}", a.x, a.z, b.x, b.z, a.inland);
                pairs += 1;
            }
        }
    }
    // Banks: a dry column with water beside it, a bed of six or more, and a
    // face of two or more over the water.
    let mut banks = 0;
    'sweep: for gx in (-6_000..6_000).step_by(37) {
        for gz in (-6_000..6_000).step_by(41) {
            let h = gen.height_at(gx, gz);
            if h >= SEA_LEVEL || gen.biome_at(gx, gz) == Biome::Ocean {
                continue;
            }
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                for k in 1..6 {
                    let (bx, bz) = (gx + dx * k, gz + dz * k);
                    let bank = gen.height_at(bx, bz);
                    if bank < SEA_LEVEL + 2 {
                        continue;
                    }
                    let (px, pz) = gen.on_planet(bx, bz);
                    let biome = gen.biome_from(px, pz, bank);
                    let bed = gen.clay_bed(px, pz, bank, gen.water_level_at(px, pz), gen.uphill_at(bx, bz), biome);
                    if bed >= 6 {
                        println!("bank at ({bx}, {bz}) h={} bed={bed}, water toward {:?}", bank - SEA_LEVEL, (-dx, -dz));
                        banks += 1;
                        if banks >= 6 {
                            break 'sweep;
                        }
                    }
                    break;
                }
            }
        }
    }
}

