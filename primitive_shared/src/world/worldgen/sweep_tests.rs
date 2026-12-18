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
///
/// **Eight seconds, not six, for the workspace's run beside it.** The
/// dearest world of both sweeps is the Earth-sized globe landed at
/// (-30, -179.95), a mark 450 km out to sea: 1.2 s of landing search (the
/// ball's rings out to the coast, some eight thousand columns) and 1.2 s of
/// spawn search (one drainage region, what every world's search costs, the
/// Small planet's included), 2.4 s with this sweep alone in a debug build
/// on four cores (2026-11-04). In the release gate's `cargo test
/// --workspace`, four test threads with the crate's other tests beside the
/// two sweeps, the same world took 2.54 s and 3.74 s: 6.3 s, 2.6 times its
/// idle cost, and red at six. Eight is 3.3 times the idle worst, and the
/// island the landing used to take (a spawn search reading 30 s of sea) is
/// still four times past it. Rejected: billing the landing search apart,
/// which would hide a landing that searched the whole quarter lap.
const CUT_BUDGET: std::time::Duration = std::time::Duration::from_secs(8);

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
fn sweep_one(edition: Edition, seed: u32, size: PlanetSize, landing: Option<(f64, f64)>) -> (Vec<String>, String) {
    let mut wrong = Vec::new();
    let started = std::time::Instant::now();
    let gen = WorldGen::laid_new_in(edition, seed, Preset::Normal, Zone::Temperate, Scale::Planet, size, landing);
    let cut = started.elapsed();
    // **A globe's seam is found before the clock too**, and timed apart:
    // the server finds it once, when it writes the new world's origin
    // (`WorldOrigin::seam`), before it searches for the spawn -- and
    // counted in, the spawn search would be billed for a grid of the whole
    // planet the first time it read a column through the cut.
    let started = std::time::Instant::now();
    let _ = gen.seam();
    let seamed = started.elapsed();
    // **The planet's great rivers are made before the clock starts**, and
    // timed apart: they are the planet's, one lattice over the whole of it
    // (`trunks`), made once a process for every world of the seed and size
    // and not by the search -- 4.1 s of a debug build for the Large planet
    // alone, 3 of the 6 the budget is, on a machine with nothing else on it.
    // Counted in, the budget measured the lattice and the threads this sweep
    // runs side by side, and said nothing about whether the search walks
    // too far, which is what it is for: the landing on the sea went 13 s to
    // 97 s.
    let started = std::time::Instant::now();
    let _ = gen.trunk_nodes();
    let drained = started.elapsed();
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
        let wrapped = ChunkPos::new(wrap.wrap_block(pos.x * size_x, crate::wrap::Row::chunk(pos.z)).div_euclid(size_x), pos.z);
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
    let off_the_mark = match (edition, landing) {
        (Edition::Globe, Some(mark)) => {
            // The planet as the landing reads it: see `woken_off_the_mark`.
            let judged = WorldGen::laid_at(seed, Preset::Normal, Zone::Temperate, Zone::Temperate.degrees(), Scale::Planet, size, false).in_edition(edition);
            let (off, nearest) = woken_off_the_mark(&gen, &judged, mark, (sx, sz));
            if off > nearest * 1.25 + 4_000.0 {
                wrong.push(format!(
                    "the landing at {mark:?} woke the player {:.0} km off the mark, where dry ground stands {:.0} km off it",
                    off / 1000.0,
                    nearest / 1000.0
                ));
            }
            format!(" {:.0} km off the mark (dry ground {:.0} km)", off / 1000.0, nearest / 1000.0)
        }
        _ => String::new(),
    };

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
    let line = ChunkPos::new(wrap.west(crate::wrap::Row::chunk(centre.z)).div_euclid(size_x), centre.z);
    let over = Patch::made(line, make);
    for fault in faults(&over).into_iter().chain(lone_blocks(&over)).chain(seam_cliffs(&over)) {
        wrong.push(format!("at the date line: {fault}"));
    }

    let record = format!(
        "seed {seed:>10} {size:<6?} {edition:?} landing {landing:<22} cut {cut:>8.1?} seam {seamed:>8.1?} rivers {drained:>8.1?} search {searched:>8.1?} chunk {per_chunk:>7.1?}  spawn ({sx},{sz}) at {:>5.1} deg, {:<12} ground top {ground_high} ({} over the sea), {} faults{off_the_mark}",
        latitude,
        biome.name(),
        ground_high - SEA_LEVEL,
        wrong.len(),
        landing = format!("{landing:?}"),
    );
    (wrong.into_iter().map(|w| format!("seed {seed} {size:?} {landing:?}: {w}")).collect(), record)
}

/// **How far a globe's landing woke its player from the mark**, on the
/// ball, in blocks, and how far from the mark the nearest dry ground off
/// the ice stands, found by a scan of its own: rings a fortieth of the
/// waking distance apart, each sampled as finely. The mark is taken as the
/// landing search takes it, short of the ice at seventy-two degrees.
///
/// A landing in the sea has to move, and how far is the sea's business;
/// what it must not do is pass over the nearest land to wake on land twice
/// as far. The Earth's mark at thirty south woke the player 17 degrees off
/// it (step 4c's sweep), past ground the scan here finds far nearer.
///
/// **The dry ground is read on `judged`, the planet as the landing reads
/// it** -- the unlaid world, its origin at column nought -- and not on the
/// world that was laid. A globe's local fields (a hill, the coast's fine
/// wander) are read on the walked grid, and the grid is centred on the
/// world's own origin (`planet::longitude_lap`): a point of the ball off
/// the origin's row is another column of those fields in every world laid
/// somewhere else, by the origin's longitude times the change of the
/// parallel -- at the Earth's seventy-second parallel half a lap from the
/// date line, three blocks east for every block north. So the coast round
/// a mark is not one coast: in each world it is the coast that world's
/// origin makes it. What a landing can be held to is the ground under its
/// own first footstep in the world laid there, which is the unlaid world's
/// column at the same point (`landed_near`; it is why a landing keeps its
/// place). Read on the laid world, the Earth's mark at (85, 0), clamped to
/// 72, had dry ground 3-4 km off it -- ground that is the sea in a world
/// laid on it: no landing nearer than 25 km had a dry first footstep, and
/// the scan on the unlaid world says so, 25 km (seed 4242).
///
/// **Nor is an ocean island dry ground here**, for the reason the landing
/// passes them by: the spawn search never wakes a player on one
/// (`spawn_quality`). Counted, the scan found an island three hundred
/// blocks across 33 km off the Large planet's mark at thirty south, and a
/// landing that took it read 30 s of sea round it for somewhere to wake.
fn woken_off_the_mark(gen: &WorldGen, judged: &WorldGen, mark: (f64, f64), spawn: (i32, i32)) -> (f64, f64) {
    let lap = gen.lap().expect("a planet");
    let radius = f64::from(lap.circumference()) / std::f64::consts::TAU;
    let (lat0, lon0) = (mark.0.clamp(-72.0, 72.0).to_radians(), mark.1.to_radians());
    let (lat1, lon1) = gen.coordinates_of(spawn.0, spawn.1).expect("a planet's coordinates");
    let (lat1, lon1) = (lat1.to_radians(), lon1.to_radians());
    let arc = ((lat1 - lat0) / 2.0).sin().powi(2) + lat0.cos() * lat1.cos() * ((lon1 - lon0) / 2.0).sin().powi(2);
    let off = 2.0 * radius * arc.sqrt().min(1.0).asin();
    // The point `distance` blocks from the mark on bearing `bearing`.
    let at = |distance: f64, bearing: f64| -> (f64, f64) {
        let d = distance / radius;
        let lat = (lat0.sin() * d.cos() + lat0.cos() * d.sin() * bearing.cos()).asin();
        let lon = lon0 + (bearing.sin() * d.sin() * lat0.cos()).atan2(d.cos() - lat0.sin() * lat.sin());
        (lat.to_degrees(), (lon.to_degrees() + 540.0).rem_euclid(360.0) - 180.0)
    };
    let dry = |(lat, lon): (f64, f64)| {
        let (px, pz) = judged.column_at(lap, lat, lon);
        judged.coarse_ground(px, pz) > SEA_LEVEL + 1
            && judged.polar_cap(px, pz) <= 0.0
            && !judged.with_exact_slow(px, pz, || judged.on_island(px, pz))
    };
    let step = (off / 40.0).max(256.0);
    let nearest = (0..=40)
        .map(|i| f64::from(i) * step)
        .take_while(|&d| d <= off)
        .find(|&d| {
            let bearings = ((std::f64::consts::TAU * d / step).ceil() as u32).max(1);
            (0..bearings).any(|b| dry(at(d, f64::from(b) * std::f64::consts::TAU / f64::from(bearings))))
        })
        .unwrap_or(off);
    (off, nearest)
}

fn sweep(cases: impl IntoIterator<Item = (u32, PlanetSize, Option<(f64, f64)>)>) {
    sweep_in(Edition::for_new_worlds(), cases);
}

/// `sweep`, every world drawn in `edition`.
fn sweep_in(edition: Edition, cases: impl IntoIterator<Item = (u32, PlanetSize, Option<(f64, f64)>)>) {
    // On threads, as the server generates: a sweep is a few dozen worlds
    // and each is independent of the others.
    let cases: Vec<_> = cases.into_iter().collect();
    // **As many worlds at once as the machine has room for**, not one a
    // core: each world's regions and great rivers are built on threads of
    // their own (`catchments::build_threads`), and a world a core put twice
    // the machine's threads to work -- on the four cores this was measured
    // on, every search timed twice what it costs and the budget measured
    // the crowding.
    let room = std::thread::available_parallelism().map_or(4, |n| n.get()) / super::catchments::build_threads();
    let threads = room.clamp(1, 8);
    let chunks: Vec<Vec<_>> = (0..threads).map(|t| cases.iter().skip(t).step_by(threads).copied().collect()).collect();
    let results: Vec<(Vec<String>, String)> = std::thread::scope(|scope| {
        let handles: Vec<_> = chunks
            .into_iter()
            .map(|mine| scope.spawn(move || mine.into_iter().map(|(seed, size, landing)| sweep_one(edition, seed, size, landing)).collect::<Vec<_>>()))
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

/// **A new globe on every size of planet wakes its player on dry ground**
/// (`docs/world/sphere_plan.md`, step 4): the landing searches read the
/// ball on a globe (`landed_near`, `settled_near_zone`), and the spawn and
/// the chunks round it keep every promise a cylinder's do. One world a
/// size, the four landings of the fast half shared out among them, so each
/// size and each kind of landing is played once.
#[test]
fn a_new_globe_on_every_size_of_planet_wakes_its_player_on_dry_ground_with_nothing_floating_round_them() {
    let landings = [None, Some((0.0, 20.0)), Some((85.0, 0.0)), Some((-30.0, -179.95))];
    sweep_in(Edition::Globe, PlanetSize::ALL.iter().zip(landings).map(|(&size, landing)| (4242u32, size, landing)));
}

#[test]
#[ignore = "the whole sweep: a few minutes of debug generation"]
fn sweep_every_planet_size_and_latitude() {
    let seeds = [1u32, 77, 4242, 2126954344];
    sweep(seeds.into_iter().flat_map(|seed| PlanetSize::ALL.iter().flat_map(move |&size| LANDINGS.map(|landing| (seed, size, landing)))));
}

/// **A planet's rivers run out to the sea too**, not only the landforms'
/// that `rivers_run_out_to_the_sea_and_never_in_a_ring` follows: the great
/// rivers and rivers met round the origin of four worlds of every size of
/// planet, each followed both ways along its own line, reach the sea, run
/// into a wider river or are still running when the walk gives up -- all but
/// one in twenty, the landforms' own bound -- and none runs in a ring.
///
/// **It failed for a year of ranges nobody had walked a river through.**
/// Measured before the gaps (`ranges::water_gap`): 3 of 48 stranded on the
/// small planet (all of them rings under the polar ice, which is no river
/// at all -- `river_ends` no longer starts a walk there), 8 of 47 on the
/// medium, 23 of 37 on the large and 10 of 29 on the Earth-sized; of the
/// ends that stopped, all but four were a range's flank with low country
/// again past its crest (`probe_why_a_planets_rivers_stop`). After: none.
///
/// The brooks are not followed: a brook rises in the hills by design
/// (`landforms::tributary_reach`), and a walk along one is a step of a few
/// blocks over a hundred kilometres. And each line is followed thirty of its
/// spacings rather than the landforms' sixty -- eight hundred kilometres of
/// a great river, still far past anything a player walks -- and each size on
/// a thread of its own, because the large planet alone is half a minute of
/// debug arithmetic.
#[test]
fn a_planets_rivers_run_out_to_the_sea_on_every_size_of_planet() {
    // **Seeds a world of every size is made from quickly.** Making the
    // Earth-sized planet of seed 99 or 7 is close to a minute of debug
    // arithmetic before a river is walked -- its landing search, the same
    // before the gaps as after -- and the probes below, which are run by
    // hand, keep the four the river ends were first measured on.
    const WALKED_SEEDS: [u32; 4] = [1337, 4242, 3, 31337];
    const SMALL_SEEDS: [u32; 8] = [1337, 4242, 3, 31337, 1, 11, 77, 2024];
    use super::landforms_tests::{river_ends_where, End};
    let tallies: Vec<(PlanetSize, u32, u32)> = std::thread::scope(|scope| {
        let walks: Vec<_> = PlanetSize::ALL
            .iter()
            .map(|&size| {
                scope.spawn(move || {
                    let (mut rivers, mut stranded) = (0u32, 0u32);
                    // The small planet's lines round an origin are few --
                    // its great rivers are a lap's few parallels -- so it
                    // walks twice the worlds, which cost it next to nothing.
                    let seeds: &[u32] = if size == PlanetSize::Small { &SMALL_SEEDS } else { &WALKED_SEEDS };
                    for &seed in seeds {
                        let gen = WorldGen::with_planet(seed, Preset::Normal, Zone::Temperate, Scale::Planet, size);
                        for (order, start, [(a, _), (b, _)]) in river_ends_where(&gen, 30.0, 2) {
                            assert!(a != End::Ring && b != End::Ring, "{size:?} seed {seed}: an order-{order} river from {start:?} runs in a ring");
                            rivers += 1;
                            stranded += u32::from(![a, b].iter().any(|end| matches!(end, End::Sea | End::Joins | End::Far)));
                        }
                    }
                    (size, rivers, stranded)
                })
            })
            .collect();
        walks.into_iter().map(|walk| walk.join().expect("a size's walk panicked")).collect()
    });
    println!("rivers stranded: {tallies:?}");
    for (size, rivers, stranded) in tallies {
        assert!(rivers >= 20, "{size:?}: only {rivers} rivers found to follow");
        assert!(stranded * 20 <= rivers, "{size:?}: {stranded} of {rivers} rivers reach neither the sea nor a wider river");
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

#[test]
#[ignore = "a measurement: why a planet's stranded rivers stop"]
fn probe_why_a_planets_rivers_stop() {
    use super::landforms_tests::{ground_for, line_beyond, river_ends_where, End};
    for size in PlanetSize::ALL {
        let mut classes: std::collections::BTreeMap<&str, u32> = Default::default();
        let (mut rivers, mut stranded) = (0u32, 0u32);
        for seed in [1337u32, 4242, 99, 7] {
            let gen = WorldGen::with_planet(seed, Preset::Normal, Zone::Temperate, Scale::Planet, *size);
            for (index, _start, ends) in river_ends_where(&gen, 60.0, 2) {
                if index >= 2 {
                    continue;
                }
                rivers += 1;
                if ends.iter().any(|(end, _)| matches!(end, End::Sea | End::Joins | End::Far)) {
                    continue;
                }
                stranded += 1;
                let order = &gen.river_orders()[index];
                for (k, (end, at)) in ends.iter().enumerate() {
                    let (gx, gz) = (at.0.round() as i32, at.1.round() as i32);
                    let land = ground_for(&gen, order, gx, gz) - SEA_LEVEL as f64;
                    let highland = gen.highland(gx, gz);
                    let ranged = gen.planet_ranges(gx, gz, highland, 1.0).unwrap_or_default();
                    let belt = gen.belt_uplift(highland);
                    let cap = gen.polar_cap(gx, gz);
                    let lat = gen.degrees_north(gz);
                    let way = if k == 0 { 1.0 } else { -1.0 };
                    let beyond = line_beyond(&gen, order, *at, way, 60);
                    let step = (0.02 / order.frequency).clamp(6.0, 400.0);
                    let (mut top, mut massif, mut back, mut sea_after) = (land, ranged.massif, None, None);
                    for (i, p) in beyond.iter().enumerate() {
                        let (px, pz) = (p.0.round() as i32, p.1.round() as i32);
                        let h = gen.land_before_rivers(px, pz).0 - SEA_LEVEL as f64;
                        if back.is_none() {
                            top = top.max(h);
                            let hl = gen.highland(px, pz);
                            massif = massif.max(gen.planet_ranges(px, pz, hl, 1.0).map_or(0.0, |r| r.massif));
                            if h < order.fades.1 {
                                back = Some(i as f64 * step);
                            }
                        } else if sea_after.is_none() && h < 0.5 {
                            sea_after = Some(i as f64 * step);
                        }
                    }
                    let class = if *end == End::Ring {
                        "ring"
                    } else if cap > 0.0 || lat.abs() > 70.0 {
                        "ice"
                    } else if massif > 0.05 && back.is_some() {
                        "range wall, low ground beyond"
                    } else if massif > 0.05 {
                        "range country, high beyond"
                    } else if belt > 5.0 {
                        "belt uplift"
                    } else if back.is_some() {
                        "rise without a range, low beyond"
                    } else {
                        "upland without a range"
                    };
                    *classes.entry(class).or_default() += 1;
                    println!(
                        "{size:?} seed {seed} order {index} end {k} {end:?} at ({gx},{gz}) lat {lat:.1}: land +{land:.0} highland {highland:.2} range h{:.0} massif {:.2} piedmont {:.2} belt {belt:.0} cap {cap:.2}; beyond: top +{top:.0} massif {massif:.2} low again after {back:?} sea after {sea_after:?} -> {class}",
                        ranged.height, ranged.massif, ranged.piedmont
                    );
                }
            }
        }
        println!("== {size:?}: {stranded} of {rivers} stranded; ends by cause {classes:?}");
    }
}

/// **What a river meets where it reaches the sea**: every river and great
/// river that `river_ends` follows to the sea, walked along its own line
/// three blocks at a time from a kilometre and a half inland to the open
/// water, over the ground as it is drawn (`height_on_planet`, the rocky
/// coasts' lift and all). A mouth is open when the water runs on from the
/// river's channel into the sea; shut when a dry sill lies across it.
#[test]
#[ignore = "a measurement: river mouths"]
fn probe_a_planets_river_mouths() {
    use super::landforms_tests::{line_stepped, river_ends_where, End};
    for size in PlanetSize::ALL {
        let (mut mouths, mut shut, mut rocky_shut, mut rocky) = (0u32, 0u32, 0u32, 0u32);
        for seed in [1337u32, 4242, 99, 7] {
            let gen = WorldGen::with_planet(seed, Preset::Normal, Zone::Temperate, Scale::Planet, *size);
            for (index, _start, ends) in river_ends_where(&gen, 60.0, 2) {
                if index >= 2 {
                    continue;
                }
                let order = &gen.river_orders()[index];
                for (k, (end, at)) in ends.iter().enumerate() {
                    if *end != End::Sea {
                        continue;
                    }
                    let way = if k == 0 { 1.0 } else { -1.0 };
                    // Back inland, then out: one line from inland to sea.
                    let mut line: Vec<(f64, f64)> = line_stepped(&gen, order, *at, -way, 500, 3.0);
                    line.reverse();
                    line.push(*at);
                    line.extend(line_stepped(&gen, order, *at, way, 300, 3.0));
                    let heights: Vec<i32> = line.iter().map(|p| gen.height_on_planet(p.0.round() as i32, p.1.round() as i32)).collect();
                    // The sea: the first sample from which thirty in a row
                    // were under the water before any river was cut -- the
                    // sea's own water and not the river's channel.
                    let under: Vec<bool> = line.iter().map(|p| gen.land_before_rivers(p.0.round() as i32, p.1.round() as i32).0 < SEA_LEVEL as f64 - 0.5).collect();
                    let Some(sea) = (0..under.len().saturating_sub(30)).find(|&i| under[i..i + 30].iter().all(|&u| u)) else {
                        continue;
                    };
                    mouths += 1;
                    let wet = |i: usize| heights[i] < SEA_LEVEL;
                    // How far the water runs back inland from the sea, unbroken.
                    let inland = (0..sea).rev().take_while(|&i| wet(i)).count();
                    // ...and whether there is a river's water further in.
                    let river_beyond = (0..sea.saturating_sub(inland)).any(|i| (i..(i + 8).min(sea)).all(wet));
                    let (sx, sz) = (at.0.round() as i32, at.1.round() as i32);
                    let rock = gen.coast_at(sx, sz).rock;
                    rocky += u32::from(rock > 0.5);
                    if inland < 60 && river_beyond {
                        shut += 1;
                        rocky_shut += u32::from(rock > 0.5);
                        let sill_from = sea - inland;
                        let sill: Vec<i32> = (sill_from.saturating_sub(40)..sill_from).rev().take_while(|&i| !wet(i)).map(|i| heights[i] - SEA_LEVEL).collect();
                        println!("{size:?} seed {seed} order {index} mouth at ({sx},{sz}) rock {rock:.2}: water runs {} blocks in from the sea, then a sill {} blocks long, up to +{}", inland * 3, sill.len() * 3, sill.iter().max().unwrap_or(&0));
                    }
                }
            }
        }
        println!("== {size:?}: {shut} of {mouths} mouths shut by a sill ({rocky_shut} of {rocky} on a rocky coast)");
    }
}

/// **Where a new world's spawn search spends its time**: the cut, the
/// planet's great rivers, the first column (its drainage region) and the
/// search, apart. What found the landing on the sea: the Large planet of
/// seed 4242 landed at (0, 20) read 18 at its origin in the newest edition
/// and 98 in the first, which the cut had been searched in.
#[test]
#[ignore = "a probe: where a new world's spawn search spends its time"]
fn probe_spawn_search_cost() {
    for (size, landing) in [(PlanetSize::Large, None), (PlanetSize::Large, Some((0.0, 20.0))), (PlanetSize::Medium, Some((85.0, 0.0)))] {
        let t = std::time::Instant::now();
        let gen = WorldGen::laid_new(4242, Preset::Normal, Zone::Temperate, Scale::Planet, size, landing);
        println!("{size:?} {landing:?} cut {:?}", t.elapsed());
        let (px, pz) = gen.on_planet(0, 0);
        let t = std::time::Instant::now();
        let _ = gen.trunk_nodes();
        println!("  drainage {:?}", t.elapsed());
        let (rx, rz) = gen.region_at(px, pz);
        let ready = |gen: &WorldGen| {
            (-1..=1).flat_map(|dz| (-1..=1).map(move |dx| (dx, dz))).filter(|&(dx, dz)| gen.region_ready(rx + dx, rz + dz)).collect::<Vec<_>>()
        };
        println!("  origin ({px},{pz}) in region ({rx},{rz}), ready before: {:?}", ready(&gen));
        let t = std::time::Instant::now();
        let s = gen.spawn_column();
        println!("  spawn {s:?} {:?}, ready after: {:?}", t.elapsed(), ready(&gen));
        let t = std::time::Instant::now();
        let _ = gen.spawn_column();
        println!("  again, warm {:?}", t.elapsed());
    }
}
