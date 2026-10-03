//! **The pre-flight sweep: many worlds, the same few promises.**
//!
//! Every other worldgen test holds one property over the world it was
//! written for -- one seed, one size, one zone -- and the day the world grew
//! to 384 blocks and its ranges stood half again as tall, every one of them
//! still held. What none of them asked is whether the promises a player
//! meets in his first minute hold *everywhere at once*: on each size of
//! planet, landed at the equator, in the dry belt, at the ice and on the
//! date line, from several seeds. That is the question an owner asks before
//! a friend joins a new world, and this is its answer:
//!
//! * a new world is cut in a time a loading bar can stand;
//! * the player is put down on dry ground, standing on something, with room
//!   for a body, in a time a loading bar can stand;
//! * nothing round them floats or stands on what cannot hold it
//!   (`flora_tests::faults`, the rule the owner's screenshots of flying
//!   hives wrote), and no block of ground hangs alone in the air;
//! * no ground stands within a margin of the ceiling;
//! * a chunk seam -- the date line's included -- is not a step the ground
//!   either side of it does not take.
//!
//! The fast half runs with the suite; `sweep_every_planet_size_and_latitude`
//! is the whole sweep, ignored because it is a few minutes of debug
//! generation, and is what was run before the owner played.

use super::flora_tests::{faults, Patch};
use super::*;
use crate::types::{block_name, has_full_top, is_canopy, is_collidable, is_liquid, BlockId, BLOCK_AIR};

/// Where a world is landed from orbit, and why each: the default cut, the
/// equator, the dry belt, the temperate west, the north, the polar edge
/// (clamped to 72 by the landing), the far south, and the date line from
/// both sides.
const LANDINGS: [Option<(f64, f64)>; 9] = [
    None,
    Some((0.0, 20.0)),
    Some((24.0, -40.0)),
    Some((48.0, 120.0)),
    Some((63.0, 30.0)),
    Some((85.0, 0.0)),
    Some((-55.0, -70.0)),
    Some((-30.0, -179.95)),
    Some((61.3, 179.97)),
];

/// How long a cut and a spawn search may take, in debug, on a machine with
/// other builds on it. The release game is many times faster; this is the
/// line past which a loading bar would be a hang.
const CUT_BUDGET: std::time::Duration = std::time::Duration::from_secs(6);

/// The cell a body stands in at this column, searched up from the ground the
/// way `World::standing_height` searches, and what it stands on.
fn standing(patch: &Patch, gx: i32, gz: i32, from: i32) -> Option<(i32, BlockId)> {
    let room = |gy: i32| !is_collidable(patch.get(gx, gy, gz)) && !is_collidable(patch.get(gx, gy + 1, gz));
    (from.max(1)..CHUNK_SIZE_Y as i32 - 2).find(|&gy| room(gy) && is_collidable(patch.get(gx, gy - 1, gz))).map(|gy| (gy, patch.get(gx, gy - 1, gz)))
}

/// The highest cell of ground in a column (collidable, not a canopy, not
/// wood) -- what a seam is measured on.
fn ground_top(patch: &Patch, gx: i32, gz: i32) -> i32 {
    (1..CHUNK_SIZE_Y as i32)
        .rev()
        .find(|&gy| {
            let b = patch.get(gx, gy, gz);
            (is_collidable(b) || is_liquid(b)) && !is_canopy(b) && !crate::wood::is_log(b) && !crate::types::is_branch(b)
        })
        .unwrap_or(0)
}

/// Blocks of ground hanging alone: a cube of rock, soil or sand with air on
/// all six faces. A canopy, wood and anything that is not a cube are a
/// plant's business and `faults` judges those.
fn lone_blocks(patch: &Patch) -> Vec<String> {
    let mut out = Vec::new();
    let (mx, mz) = (patch.centre.x * CHUNK_SIZE_X as i32, patch.centre.z * CHUNK_SIZE_Z as i32);
    for y in 1..CHUNK_SIZE_Y as i32 - 1 {
        for z in mz..mz + CHUNK_SIZE_Z as i32 {
            for x in mx..mx + CHUNK_SIZE_X as i32 {
                let b = patch.get(x, y, z);
                if b == BLOCK_AIR || is_canopy(b) || crate::wood::is_log(b) || crate::types::is_branch(b) || !has_full_top(b) {
                    continue;
                }
                let def = crate::blocks::definition(b);
                if def.shape != crate::blocks::Shape::Cube || def.matter == crate::blocks::Matter::Liquid {
                    continue;
                }
                let alone = [(0, 1, 0), (0, -1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)]
                    .into_iter()
                    .all(|(dx, dy, dz)| patch.get(x + dx, y + dy, z + dz) == BLOCK_AIR);
                if alone {
                    out.push(format!("a lone {} at ({x},{y},{z})", block_name(b)));
                }
            }
        }
    }
    out
}

/// Steps across a line of columns that the ground either side of it does
/// not take, counted on the patch's two chunk seams each way and on four
/// lines through the middles of chunks, which are no seam at all.
///
/// **Counted against the middles, not against nothing.** A steep country
/// steps five blocks between two columns anywhere -- a lip, a crag, a cut
/// bank -- and one of those landing on a seam is luck, not a seam. A seam is
/// a line that steps where the ground beside it does not *more often than
/// any other line*: the date line's own test (`the_ground_steps_over_the_
/// date_line_as_it_steps_anywhere`), on every seam of a patch.
fn seam_cliffs(patch: &Patch) -> Vec<String> {
    let (ox, oz) = ((patch.centre.x - 1) * CHUNK_SIZE_X as i32, (patch.centre.z - 1) * CHUNK_SIZE_Z as i32);
    let side = 3 * CHUNK_SIZE_X as i32;
    let size = CHUNK_SIZE_X as i32;
    let count = |line: i32, out: &mut Vec<String>| {
        let mut n = 0;
        for along in 2..side - 2 {
            for across_x in [true, false] {
                let at = |k: i32| {
                    if across_x {
                        ground_top(patch, ox + line + k, oz + along)
                    } else {
                        ground_top(patch, ox + along, oz + line + k)
                    }
                };
                let (w2, w1, e0, e1) = (at(-2), at(-1), at(0), at(1));
                let step = (w1 - e0).abs();
                let beside = (w2 - w1).abs().max((e0 - e1).abs());
                if step > beside + 3 {
                    n += 1;
                    let (x, z) = if across_x { (ox + line, oz + along) } else { (ox + along, oz + line) };
                    out.push(format!("a step of {step} at ({x},{z}) where the ground beside steps {beside} ({w2},{w1} | {e0},{e1})"));
                }
            }
        }
        n
    };
    let mut seam_steps = Vec::new();
    let seams: usize = [size, 2 * size].into_iter().map(|line| count(line, &mut seam_steps)).sum();
    let mut ignored = Vec::new();
    let middles: usize = [size / 2, size + size / 2, 2 * size + size / 2, size + size / 4].into_iter().map(|line| count(line, &mut ignored)).sum();
    // Two seam lines against four middle ones: the seams may step twice as
    // often as their share of the middles, and six more for a crag that
    // happens to run along one.
    if seams > middles + 6 {
        seam_steps.insert(0, format!("the seams step {seams} times where the middles of the chunks step {middles}"));
        seam_steps
    } else {
        Vec::new()
    }
}

/// One world's promises, as lines a person can read; and one line of what
/// it was, for the record.
fn sweep_one(seed: u32, size: PlanetSize, landing: Option<(f64, f64)>) -> (Vec<String>, String) {
    let mut wrong = Vec::new();
    let started = std::time::Instant::now();
    let gen = WorldGen::laid_new(seed, Preset::Normal, Zone::Temperate, Scale::Planet, size, landing);
    let cut = started.elapsed();
    let started = std::time::Instant::now();
    let (sx, sz) = gen.spawn_column();
    let searched = started.elapsed();
    if cut + searched > CUT_BUDGET {
        wrong.push(format!("the cut took {cut:?} and the spawn search {searched:?}"));
    }
    let wrap = gen.wrap();
    let size_x = CHUNK_SIZE_X as i32;
    // Made the way the server makes them: a chunk asked for past the date
    // line is the chunk a lap round.
    let make = |pos: ChunkPos| {
        let wrapped = ChunkPos::new(wrap.wrap_block(pos.x * size_x).div_euclid(size_x), pos.z);
        let mut chunk = gen.generate_chunk(wrapped);
        chunk.pos = pos;
        chunk
    };
    let started = std::time::Instant::now();
    let centre = ChunkPos::new(sx.div_euclid(size_x), sz.div_euclid(CHUNK_SIZE_Z as i32));
    let patch = Patch::made(centre, make);
    let per_chunk = started.elapsed() / 9;

    // The spawn: dry, standing on something, with room -- and out of the
    // trees, a few blocks off the column if a trunk stands on it, as the
    // server puts a player down (`World::spawn_point`).
    let up_a_tree = |x: i32, z: i32| {
        standing(&patch, x, z, gen.spawn_y(x, z) as i32).is_some_and(|(_, under)| crate::wood::is_tree_wood(under))
    };
    let (sx, sz) = (0..=4)
        .flat_map(|r: i32| (-r..=r).flat_map(move |i| [(sx + i, sz - r), (sx + i, sz + r), (sx - r, sz + i), (sx + r, sz + i)]))
        .find(|&(x, z)| !up_a_tree(x, z))
        .unwrap_or((sx, sz));
    let ground = gen.spawn_y(sx, sz) as i32;
    match standing(&patch, sx, sz, ground) {
        None => wrong.push(format!("no room for a body at the spawn ({sx},{sz})")),
        Some((gy, under)) => {
            let feet = patch.get(sx, gy, sz);
            if is_liquid(feet) || is_liquid(under) {
                wrong.push(format!("the spawn ({sx},{gy},{sz}) is in water: feet in {}, on {}", block_name(feet), block_name(under)));
            }
            if gy - ground > 6 {
                wrong.push(format!("the spawn ({sx},{gy},{sz}) stands {} over the ground, on {}", gy - ground, block_name(under)));
            }
        }
    }
    let biome = gen.biome_at(sx, sz);
    let latitude = gen.coordinates_of(sx, sz).map_or(f64::NAN, |(lat, _)| lat);

    // What stands, and what hangs.
    let mut top = 0;
    let mut ground_high = 0;
    for z in 0..CHUNK_SIZE_Z as i32 {
        for x in 0..size_x {
            let (gx, gz) = (centre.x * size_x + x, centre.z * CHUNK_SIZE_Z as i32 + z);
            ground_high = ground_high.max(ground_top(&patch, gx, gz));
            top = top.max((0..CHUNK_SIZE_Y as i32).rev().find(|&y| patch.get(gx, y, gz) != BLOCK_AIR).unwrap_or(0));
        }
    }
    if ground_high > CHUNK_SIZE_Y as i32 - 8 {
        wrong.push(format!("ground stands at {ground_high}, within eight of the ceiling"));
    }
    if top >= CHUNK_SIZE_Y as i32 - 1 {
        wrong.push(format!("something stands in the top cell of the world ({top})"));
    }
    wrong.extend(faults(&patch));
    wrong.extend(lone_blocks(&patch));
    wrong.extend(seam_cliffs(&patch));

    // The date line in this world's row: the chunk on it, with its
    // neighbours either side of the line.
    let line = ChunkPos::new(wrap.west().div_euclid(size_x), centre.z);
    let over = Patch::made(line, make);
    for fault in faults(&over).into_iter().chain(lone_blocks(&over)).chain(seam_cliffs(&over)) {
        wrong.push(format!("at the date line: {fault}"));
    }

    let record = format!(
        "seed {seed:>10} {size:<6?} landing {landing:<22} cut {cut:>8.1?} search {searched:>8.1?} chunk {per_chunk:>7.1?}  spawn ({sx},{sz}) at {:>5.1} deg, {:<12} ground top {ground_high} ({} over the sea), {} faults",
        latitude,
        biome.name(),
        ground_high - SEA_LEVEL,
        wrong.len(),
        landing = format!("{landing:?}"),
    );
    (wrong.into_iter().map(|w| format!("seed {seed} {size:?} {landing:?}: {w}")).collect(), record)
}

fn sweep(cases: impl IntoIterator<Item = (u32, PlanetSize, Option<(f64, f64)>)>) {
    // On threads, as the server generates: a sweep is a few dozen worlds
    // and each is independent of the others.
    let cases: Vec<_> = cases.into_iter().collect();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
    let chunks: Vec<Vec<_>> = (0..threads).map(|t| cases.iter().skip(t).step_by(threads).copied().collect()).collect();
    let results: Vec<(Vec<String>, String)> = std::thread::scope(|scope| {
        let handles: Vec<_> = chunks
            .into_iter()
            .map(|mine| scope.spawn(move || mine.into_iter().map(|(seed, size, landing)| sweep_one(seed, size, landing)).collect::<Vec<_>>()))
            .collect();
        handles.into_iter().flat_map(|h| h.join().expect("a sweep thread")).collect()
    });
    let mut all = Vec::new();
    for (wrong, record) in results {
        println!("{record}");
        all.extend(wrong);
    }
    assert!(all.is_empty(), "{} broken promises, the first of them:\n{}", all.len(), all.iter().take(60).cloned().collect::<Vec<_>>().join("\n"));
}

/// **The fast half: one seed, every size, the equator, the ice and the
/// date line.** Enough to go red the day one of them breaks; the whole
/// grid is below.
#[test]
fn a_new_world_on_every_size_of_planet_wakes_its_player_on_dry_ground_with_nothing_floating_round_them() {
    let landings = [None, Some((0.0, 20.0)), Some((85.0, 0.0)), Some((-30.0, -179.95))];
    sweep(PlanetSize::ALL.iter().flat_map(|&size| landings.map(|landing| (4242u32, size, landing))));
}

#[test]
#[ignore = "the whole sweep: a few minutes of debug generation"]
fn sweep_every_planet_size_and_latitude() {
    let seeds = [1u32, 77, 4242, 2126954344];
    sweep(seeds.into_iter().flat_map(|seed| PlanetSize::ALL.iter().flat_map(move |&size| LANDINGS.map(|landing| (seed, size, landing)))));
}

/// **A planet's rivers run out to the sea too**, not only the landforms'
/// that `rivers_run_out_to_the_sea_and_never_in_a_ring` follows: the same
/// walk along each order's own line, on each size of planet.
#[test]
#[ignore = "a measurement: a planet's rivers, followed to their ends"]
fn probe_a_planets_river_ends() {
    use super::landforms_tests::{river_ends, End};
    for size in PlanetSize::ALL {
        let (mut rivers, mut stranded, mut rings) = (0u32, 0u32, 0u32);
        for seed in [1337u32, 4242, 99, 7] {
            let gen = WorldGen::with_planet(seed, Preset::Normal, Zone::Temperate, Scale::Planet, *size);
            for (order, ends) in river_ends(&gen, 60.0) {
                rings += u32::from(ends.contains(&End::Ring));
                if order < 2 {
                    rivers += 1;
                    stranded += u32::from(!ends.iter().any(|end| matches!(end, End::Sea | End::Joins | End::Far)));
                }
            }
        }
        println!("{size:?}: {stranded} of {rivers} rivers reach neither the sea nor a wider river; {rings} lines in a ring");
    }
}

/// **Landings in the far north and the far south**, on every size of planet
/// and three seeds: where each comes down and what the player wakes on.
/// What `landed_near` walking off the ice was measured with.
#[test]
#[ignore = "a measurement: polar landings"]
fn probe_polar_landings() {
    let mut cases = Vec::new();
    for size in PlanetSize::ALL {
        for seed in [4242u32, 1, 77] {
            for lon in [0.0, 120.0, -90.0] {
                for lat in [85.0, -85.0, 70.0] {
                    cases.push((seed, *size, Some((lat, lon))));
                }
            }
        }
    }
    sweep(cases);
}
