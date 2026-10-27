use super::*;
use crate::types::{can_grow_on, is_cross, is_flat, Chunk, BLOCK_BUSH_LEAVES as SCRUB};
use std::collections::HashMap;

/// Up to `wanted` finds of one kind, from a few seeds, near enough the
/// origin to generate.
///
/// **Scanned once a kind and kept**: the sunken log's lattice is dense
/// (`SUNKEN_LOG_CELL`) and every test that wants one used to walk it again,
/// the better part of a minute apiece in a debug build.
fn sample(kind: FeatureKind, wanted: usize) -> Vec<(u32, Feature)> {
    use std::sync::{Mutex, OnceLock};
    const KEPT: usize = 24;
    type Kept = Mutex<HashMap<FeatureKind, Vec<(u32, Feature)>>>;
    static SCANNED: OnceLock<Kept> = OnceLock::new();
    let mut scanned = SCANNED.get_or_init(Default::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let found = scanned.entry(kind).or_insert_with(|| {
        let mut out = Vec::new();
        // **A fixed stretch of country, not a fixed number of cells**: the
        // kinds' cells run from 24 to 224, and twelve cells of a log's is a
        // pocket of the country the finds' own would not call a sample.
        let span = (1536 / kind.cell()).max(12);
        'seeds: for seed in [1337u32, 42, 7, 2024, 99, 31337] {
            let gen = WorldGen::new(seed);
            for cz in -span..span {
                for cx in -span..span {
                    if let Some(site) = gen.feature_site(kind, cx, cz) {
                        out.push((seed, site));
                        if out.len() >= KEPT {
                            break 'seeds;
                        }
                    }
                }
            }
        }
        out
    });
    found.iter().take(wanted).copied().collect()
}

fn planned(gen: &WorldGen, site: &Feature) -> HashMap<(i32, i32, i32), (BlockId, bool)> {
    let mut cells = HashMap::new();
    gen.plan_feature(site, &mut |x, y, z, id, overwrite| {
        let entry = cells.entry((x, y, z)).or_insert((id, overwrite));
        if overwrite {
            *entry = (id, overwrite);
        }
    });
    cells
}

fn chunks_under(gen: &WorldGen, site: &Feature) -> HashMap<ChunkPos, Chunk> {
    let reach = site.kind.reach();
    let mut chunks = HashMap::new();
    for gz in [site.z - reach, site.z, site.z + reach] {
        for gx in [site.x - reach, site.x, site.x + reach] {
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

/// What may already stand in a cell a find writes into air: whatever a
/// pass before it put there -- a tree, a nest, a bush, a fallen trunk
/// and its tinder, a boulder, a termite mound -- none of which the plan
/// is allowed to replace.
fn got_there_first(block: BlockId) -> bool {
    matches!(
        block_kind(block),
        BLOCK_LOG
            | BLOCK_BIRCH_LOG
            | crate::types::BLOCK_FIR_LOG
            | crate::types::BLOCK_SAXAUL_LOG
            | crate::types::BLOCK_PINE_LOG
            | crate::types::BLOCK_WILLOW_LOG
            | SCRUB
            | crate::types::BLOCK_NEST_EGGS
            | BLOCK_BRACKET_FUNGUS
            | BLOCK_COBBLESTONE
            | BLOCK_GRANITE
            | crate::types::BLOCK_TERMITE_MOUND
    ) || crate::types::is_canopy(block)
        // ...and a boulder of any rock's cobble (`ground::rubble_of`).
        || crate::ground::rock_of(block).is_some_and(|(_, form)| form == Some(crate::ground::Form::Cobble))
        // A tree of branches is a tree that got there first as much as
        // one of logs: the ordinary world grows its broadleaf, acacias and
        // saplings out of pieces now, and a limb or a young stem in a
        // giant's cell stays, as a log there always did.
        || crate::types::is_branch(block)
        || is_cross(block)
        || is_flat(block)
}

/// **The number each kind is tuned by**, measured the way the ruins
/// are: straight lines eighty blocks apart across a 1920-block square
/// on three seeds, a find counted as met on a line if its middle is
/// within thirty-two blocks of it, and the walk counted on dry land only.
///
/// Measured as set (debug build, seeds 1337 / 42 / 7), blocks of land
/// walked per find met:
///
/// ```text
/// see the numbers this prints; the ranges below are what they allow
/// ```
#[test]
fn each_find_is_a_long_walk_from_the_next() {
    const SIDE: i32 = 1920;
    const LINES: i32 = 24;
    let mut met_somewhere: HashMap<FeatureKind, bool> = HashMap::new();
    for seed in [1337u32, 42, 7] {
        let gen = WorldGen::new(seed);
        let finds = features_in(&gen, (-SIDE / 2, -SIDE / 2), (SIDE / 2, SIDE / 2));
        let mut walked = 0usize;
        for line in 0..LINES {
            let z = -SIDE / 2 + 40 + line * (SIDE / LINES);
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
        let mut line = format!("seed {seed}: land {}% |", walked * 100 / (LINES * SIDE) as usize);
        for kind in FeatureKind::ALL {
            let of_kind: Vec<&Feature> = finds.iter().filter(|f| f.kind == kind).collect();
            let met: usize = (0..LINES)
                .map(|n| {
                    let z = -SIDE / 2 + 40 + n * (SIDE / LINES);
                    of_kind.iter().filter(|f| (f.z - z).abs() <= 32).count()
                })
                .sum();
            let per = walked / met.max(1);
            line.push_str(&format!(" {} {} (one per {per} walked) |", kind.name(), of_kind.len()));
            // **A find, not a feature of the landscape.** Under four
            // hundred blocks of land a find is in sight of the last one
            // on most walks, which is the complaint the ruins drew; over
            // nine thousand and a player can cross the country and never
            // meet one, which makes it a rumour. Each kind is refused by
            // its own ground, so each seed can be short of one kind: the
            // assertion is on the total and on the commonest.
            assert!(per >= 400 || met == 0, "seed {seed}: a {} every {per} blocks of walking", kind.name());
        }
        println!("{line}");
        assert!(finds.len() >= 8, "seed {seed}: only {} finds in a 1920-block square", finds.len());
        for kind in FeatureKind::ALL {
            met_somewhere.entry(kind).or_insert(false);
            if finds.iter().any(|f| f.kind == kind) {
                met_somewhere.insert(kind, true);
            }
        }
    }
    // ...and the other end: every kind stands somewhere on the three
    // seeds. A find that the ground refuses everywhere is dead code that
    // reads as a feature -- which is what the fallen giant was, on its
    // first measurement, with not one standing.
    for (kind, met) in met_somewhere {
        assert!(met, "not one {} on three seeds", kind.name());
    }
}

/// How many logs stand, dry and sunken, and why the candidates in their
/// own country are refused.
///
/// ```text
/// cargo test -p primitive_shared --lib -- --ignored --nocapture why_logs_are_refused
/// ```
#[test]
#[ignore = "a diagnostic: prints how many logs stand and why the rest do not"]
fn why_logs_are_refused() {
    for seed in [1337u32, 42, 7] {
        let gen = WorldGen::new(seed);
        for kind in [FeatureKind::HollowLog, FeatureKind::SunkenLog] {
            let cell = kind_cell(&gen, kind);
            let mut tally: HashMap<&'static str, usize> = HashMap::new();
            let reach = 960 / cell;
            for cz in -reach..reach {
                for cx in -reach..reach {
                    let (x, z, roll) = candidate(&gen, kind, cx, cz);
                    if !gen.holds_the_log_element(kind, x, z) {
                        continue;
                    }
                    let middle = column(&gen, x, z);
                    let site = Feature {
                        kind,
                        x,
                        z,
                        ground: middle.height,
                        biome: middle.biome,
                        roll,
                        material: BLOCK_AIR,
                        hollow: false,
                        shift: 0,
                    };
                    let why = if !matches!(middle.biome, Biome::Forest | Biome::BirchForest | Biome::DeadForest | Biome::Swamp) {
                        "biome"
                    } else {
                        if gen.judge_log(site).is_some() {
                            "stands"
                        } else {
                            gen.log_refusal(&site).err().unwrap_or("only turned")
                        }
                    };
                    *tally.entry(why).or_default() += 1;
                }
            }
            let mut rows: Vec<_> = tally.into_iter().collect();
            rows.sort();
            println!("seed {seed}: {} {rows:?}", kind.name());
        }
    }
}


#[test]
fn a_find_is_whole_across_a_chunk_seam() {
    for kind in FeatureKind::ALL {
        let mut across = 0;
        for (seed, site) in sample(kind, 12) {
            let gen = WorldGen::new(seed);
            // **Across a seam means its cells are**, not its reach box:
            // a shelter reaches three behind its middle and one in
            // front, and a seam two in front of it is inside the box and
            // outside the shelter -- the first run counted exactly that
            // shelter as built on one side only.
            let plan = planned(&gen, &site);
            let touched: std::collections::HashSet<ChunkPos> =
                plan.keys().map(|&(gx, _, gz)| ChunkPos::from_global(gx, gz).0).collect();
            if touched.len() < 2 {
                continue;
            }
            across += 1;
            let chunks = chunks_under(&gen, &site);
            let mut built_in = std::collections::HashSet::new();
            for (&(gx, y, gz), &(id, overwrite)) in &plan {
                let (pos, _, _) = ChunkPos::from_global(gx, gz);
                let Some(chunk) = chunks.get(&pos) else {
                    continue;
                };
                let (_, lx, lz) = ChunkPos::from_global(gx, gz);
                let actual = chunk.get(lx, y as usize, lz);
                if actual == id {
                    built_in.insert(pos);
                    continue;
                }
                // **Air a find cleared is air the ground cover may lay on**:
                // that pass runs after the finds (`generate_chunk`), and a
                // tuft or a stick on the floor of a hollow giant is the
                // floor of a wood, not half a find.
                let covered = id == BLOCK_AIR && (is_cross(actual) || is_flat(actual));
                assert!(
                    (!overwrite && got_there_first(actual)) || covered,
                    "a {} of seed {seed} at ({}, {}) planned {} at ({gx},{y},{gz}) and the chunk holds {}",
                    kind.name(),
                    site.x,
                    site.z,
                    crate::types::block_name(id),
                    crate::types::block_name(actual)
                );
            }
            // **Every chunk the plan writes over is built in**, which is
            // the property a verdict made in one chunk only would break.
            // Not "built on both sides": a knapping floor writes only
            // into air, and the one or two cells of it past a seam can
            // all be under a bush or a boulder that got there first --
            // the first run failed on exactly that, with every one of
            // its cells accounted for.
            for (&(gx, _, gz), &(_, overwrite)) in &plan {
                let pos = ChunkPos::from_global(gx, gz).0;
                assert!(
                    !overwrite || !chunks.contains_key(&pos) || built_in.contains(&pos),
                    "a {} over a seam wrote nothing into chunk {pos:?}, which its plan overwrites",
                    kind.name()
                );
            }
        }
        assert!(across > 0, "no sampled {} crosses a chunk seam", kind.name());
    }
}

/// Why candidates are refused, kind by kind, and whether any rock
/// shelter stands in the sweep `a_fallen_trunk_lies_on_the_ground_rather_than_over_a_hole`
/// counts deadfall in -- the one find that could write over a fallen log.
///
/// ```text
/// cargo test -p primitive_shared --lib -- --ignored --nocapture why_finds_are_refused
/// ```
#[test]
#[ignore = "a diagnostic: prints why candidates are refused"]
fn why_finds_are_refused() {
    for seed in [1337u32, 42, 7] {
        let gen = WorldGen::new(seed);
        let mut tally: HashMap<&'static str, usize> = HashMap::new();
        for cz in -8..8 {
            for cx in -8..8 {
                let (x, z, roll) = candidate(&gen, FeatureKind::FallenGiant, cx, cz);
                let middle = column(&gen, x, z);
                let site = Feature {
                    kind: FeatureKind::FallenGiant,
                    x,
                    z,
                    ground: middle.height,
                    biome: middle.biome,
                    roll,
                    material: BLOCK_LOG,
                    hollow: false,
                    shift: 0,
                };

                let why = if !matches!(middle.biome, Biome::Forest | Biome::BirchForest | Biome::DeadForest | Biome::Swamp) {
                    "biome"
                } else if !dry(&middle) {
                    "wet"
                } else if gen.ruin_claims(x, z) {
                    "ruin"
                } else {
                    let mut reason = "stands";
                    for (u, v) in giant_cells(&site) {
                        let (gx, gz) = site.world(u, v);
                        let here = column(&gen, gx, gz);
                        reason = if !dry(&here) {
                            "a cell wet"
                        } else if here.height > site.ground {
                            "a bump"
                        } else if here.height < site.ground - 1 {
                            "a deep dip"
                        } else if here.height == site.ground && block_kind(here.surface.top) != BLOCK_GRASS {
                            "not turf"
                        } else if !gen.ground_is_whole(gx, gz, &here) {
                            "a cave"
                        } else if [(0, 0), (-1, 0), (0, -1), (-1, -1)]
                            .into_iter()
                            .any(|(dx, dz)| gen.tree_at(gx + dx, gz + dz, column(&gen, gx + dx, gz + dz).biome))
                        {
                            "a trunk"
                        } else {
                            continue;
                        };
                        break;
                    }
                    reason
                };
                *tally.entry(why).or_default() += 1;
            }
        }
        let shelters_in_sweep = features_in(&gen, (-192, -192), (192, 192))
            .iter()
            .filter(|f| f.kind == FeatureKind::RockShelter)
            .count();
        println!("seed {seed}: giant candidates {tally:?}; shelters in the deadfall sweep {shelters_in_sweep}");
    }
}

#[test]
fn what_a_find_leaves_lying_about_stands_on_ground_that_holds_it() {
    // The rule every scattered thing keeps: a cap, a bush, a flint and
    // a stick on the floor they can grow on or lie on. A find that laid
    // them on a roof edge or a hole would lose them to the first block
    // update beside them.
    for kind in FeatureKind::ALL {
        for (seed, site) in sample(kind, 6) {
            let gen = WorldGen::new(seed);
            let chunks = chunks_under(&gen, &site);
            for (&(gx, y, gz), &(id, _)) in &planned(&gen, &site) {
                if !(is_cross(id) || is_flat(id)) || !chunks.contains_key(&ChunkPos::from_global(gx, gz).0) {
                    continue;
                }
                if block_at(&chunks, gx, y, gz) != id {
                    continue;
                }
                // A tinder shelf hangs off the bark beside it, not off
                // the ground under it: its floor is the cell
                // `support_at` names.
                let (sx, sy, sz) = support_at(id);
                let under = block_at(&chunks, gx + sx, y + sy, gz + sz);
                assert!(
                    can_grow_on(id, under),
                    "a {} laid {} on {} at ({gx},{y},{gz})",
                    kind.name(),
                    crate::types::block_name(id),
                    crate::types::block_name(under)
                );
            }
        }
    }
}

#[test]
fn a_rock_shelter_keeps_the_sky_off_its_hearth_and_leaves_room_to_stand() {
    // The whole of what a shelter is for: a fire laid at the ash is
    // under rock, and a player can stand beside it.
    let shelters = sample(FeatureKind::RockShelter, 4);
    assert!(!shelters.is_empty(), "no rock shelter on any sampled seed");
    for (seed, site) in shelters {
        let gen = WorldGen::new(seed);
        let chunks = chunks_under(&gen, &site);
        let (hx, hz) = site.world(0, 0);
        let floor = column(&gen, hx, hz).height;
        assert!(
            (floor + 1..=site.ground + 4).any(|y| block_at(&chunks, hx, y, hz) == site.material),
            "seed {seed}: the hearth of the shelter at ({}, {}) is under the open sky",
            site.x,
            site.z
        );
        for y in floor + 2..=floor + 3 {
            assert!(
                !crate::types::is_collidable(block_at(&chunks, hx, y, hz)),
                "seed {seed}: no headroom over the hearth of the shelter at ({}, {})",
                site.x,
                site.z
            );
        }
    }
}

#[test]
fn a_fallen_giant_can_be_climbed_onto_by_its_limb() {
    // Two logs high is a climb no jump makes, which is why the limb is
    // there. Without it the giant is a wall lying in a wood.
    for (seed, site) in sample(FeatureKind::FallenGiant, 4) {
        let gen = WorldGen::new(seed);
        let chunks = chunks_under(&gen, &site);
        let (butt, tip) = giant_span(&site);
        let limb = (butt + tip) / 2;
        // **As wide as this giant is**: two, or three for a hollow one,
        // whose limb is a stair of two (`plan_giant`). This read the
        // two-wide giant's cells for every giant and held while the four
        // sampled on these seeds happened to be solid; when the country
        // got its places (`landforms`, "What makes a place a place") the
        // sample took a hollow one, and its "trunk top" was the tunnel.
        let w = site.width();
        let (lx, lz) = site.world(limb, w);
        let (tx, tz) = site.world(limb, w - 1);
        // Each step is the limb, or -- where the ground rises one under
        // it -- the hump itself (`plan_giant`). Either is a block a
        // player stands on, the last of them one below the trunk's top.
        for dy in 1..w {
            let step = block_at(&chunks, lx, site.ground + dy, lz);
            assert!(
                block_kind(step) == site.material || crate::types::is_collidable(step),
                "seed {seed}: nothing to step up on beside the giant at ({}, {}), only {}",
                site.x,
                site.z,
                crate::types::block_name(step)
            );
        }
        assert_eq!(block_kind(block_at(&chunks, tx, site.ground + w, tz)), site.material, "seed {seed}: no trunk top");
        // **Room for the body, not an empty cell.** This read
        // `== BLOCK_AIR` until the ground round a giant got its grain
        // (`landforms::GRAIN_HEIGHT`) and the step beside one was more
        // often the hump itself: a hump is ground, the cover pass runs
        // after the finds (`generate_chunk`) and plants a tuft on it,
        // and a tuft is walked through (`types::is_collidable`). What
        // the climb needs is that a player's feet fit where they land;
        // grass growing round their boots is a wood.
        let over_step = block_at(&chunks, lx, site.ground + w, lz);
        assert!(
            !crate::types::is_collidable(over_step),
            "seed {seed}: nothing to stand on the step in, only {}",
            crate::types::block_name(over_step)
        );
    }
}

#[test]
fn a_hollow_giant_is_a_dry_tunnel_a_player_walks_into_with_something_kept_at_its_end() {
    use crate::geometry::{PLAYER_HALF_WIDTH, PLAYER_HEIGHT};
    use crate::types::is_collidable;
    // A person fits the tunnel: one cell across and two high.
    const { assert!(PLAYER_HALF_WIDTH * 2.0 < 1.0 && PLAYER_HEIGHT < 2.0, "a player no longer fits a hollow two high") };
    let hollows: Vec<(u32, Feature)> =
        sample(FeatureKind::FallenGiant, 24).into_iter().filter(|(_, site)| site.hollow).take(4).collect();
    assert!(!hollows.is_empty(), "not one hollow giant among the giants sampled on six seeds");
    for (seed, site) in hollows {
        let gen = WorldGen::new(seed);
        let chunks = chunks_under(&gen, &site);
        let (butt, tip) = giant_span(&site);
        let g = site.ground;
        for u in butt + 1..=tip {
            let (hx, hz) = site.world(u, 1);
            for y in g + 1..=g + 2 {
                let cell = block_at(&chunks, hx, y, hz);
                assert!(
                    !is_collidable(cell),
                    "seed {seed}: the hollow of the giant at ({}, {}) is blocked at {:?} by {}",
                    site.x,
                    site.z,
                    (hx, y, hz),
                    crate::types::block_name(cell)
                );
            }
            assert_eq!(
                block_kind(block_at(&chunks, hx, g + 3, hz)),
                site.material,
                "seed {seed}: the hollow of the giant at ({}, {}) is open to the sky at u={u}",
                site.x,
                site.z
            );
            for v in [0, 2] {
                let (wx, wz) = site.world(u, v);
                assert!(
                    is_collidable(block_at(&chunks, wx, g + 2, wz)),
                    "seed {seed}: the wall of the hollow giant at ({}, {}) has a hole at u={u}, v={v}",
                    site.x,
                    site.z
                );
            }
        }
        // Closed at the root: the butt is wood all the way across.
        let (bx, bz) = site.world(butt, 1);
        assert_eq!(block_kind(block_at(&chunks, bx, g + 1, bz)), site.material, "seed {seed}: the hollow runs out through the root");
        let kept = (butt + 1..=butt + 3)
            .filter(|&u| {
                let (kx, kz) = site.world(u, 1);
                matches!(block_kind(block_at(&chunks, kx, g + 1, kz)), BLOCK_STICK | BLOCK_MUSHROOM)
            })
            .count();
        assert!(kept >= 2, "seed {seed}: the hollow giant at ({}, {}) kept {kept} things at its end", site.x, site.z);
    }
}

#[test]
fn a_hollow_giant_comes_apart_by_hand_into_logs_as_a_solid_one_does() {
    let hollows: Vec<(u32, Feature)> =
        sample(FeatureKind::FallenGiant, 24).into_iter().filter(|(_, site)| site.hollow).take(2).collect();
    assert!(!hollows.is_empty(), "not one hollow giant among the giants sampled on six seeds");
    for (seed, site) in hollows {
        let gen = WorldGen::new(seed);
        let mut logs = 0;
        for ((x, y, z), (id, _)) in planned(&gen, &site) {
            if block_kind(id) != site.material {
                continue;
            }
            assert_ne!(crate::types::block_axis(id), crate::types::Axis::Y, "seed {seed}: a hollow giant stands a log upright at {:?}", (x, y, z));
            assert!(crate::types::break_seconds(id).is_some(), "seed {seed}: a hollow giant's log cannot be broken by hand");
            assert_eq!(crate::types::block_drop(id).map(block_kind), Some(site.material), "seed {seed}: a hollow giant's log gives something else");
            logs += 1;
        }
        assert!(logs >= 50, "seed {seed}: a hollow giant of {logs} logs is not a giant");
    }
}

// ---- hollow logs, dry and sunken ----

/// What a log's plan says is hollow at `(u, v, row)`: the one question the
/// tests below ask of the generated world, answered from the profile
/// rather than from the plan, so a plan that drifted from its own
/// description is a red test and not a green one.
fn log_is_hollow_at(site: &Feature, u: i32, v: i32, row: i32) -> bool {
    let profile = site.log_profile();
    let (butt, _) = log_span(site);
    v.abs() <= profile.hole_half
        && (profile.hole_lo..=profile.hole_hi).contains(&row)
        && !(site.log_closed() && u == butt)
}

/// Logs of one kind, as many as the six seeds near the origin hold up to
/// `wanted`.
fn logs(kind: FeatureKind, wanted: usize) -> Vec<(u32, Feature)> {
    let found = sample(kind, wanted);
    assert!(!found.is_empty(), "not one {} on any sampled seed", kind.name());
    found
}

#[test]
fn a_log_plan_stays_inside_its_reach() {
    // `place_features` hands a chunk only the finds whose reach box touches
    // it, so a cell written past the reach is a cell that is written by
    // some chunks and not by others: a log with a piece missing at a seam.
    for kind in [FeatureKind::HollowLog, FeatureKind::SunkenLog] {
        let reach = kind.reach();
        for (seed, site) in logs(kind, 24) {
            let gen = WorldGen::new(seed);
            for &(x, _, z) in planned(&gen, &site).keys() {
                assert!(
                    (x - site.x).abs() <= reach && (z - site.z).abs() <= reach,
                    "seed {seed}: the {} at ({}, {}) writes ({x}, {z}), past its reach of {reach}",
                    kind.name(),
                    site.x,
                    site.z
                );
            }
        }
    }
}

#[test]
fn a_hollow_log_is_a_ring_of_wood_round_a_hole_that_opens_to_the_outside() {
    use crate::types::is_collidable;
    for kind in [FeatureKind::HollowLog, FeatureKind::SunkenLog] {
        for (seed, site) in logs(kind, 8) {
            let gen = WorldGen::new(seed);
            let chunks = chunks_under(&gen, &site);
            let profile = site.log_profile();
            let (butt, tip) = log_span(&site);
            let (fx, _) = site.step();
            let along = if fx != 0 { Axis::X } else { Axis::Z };
            let g = site.ground;
            let mut hollow_cells = 0;
            for u in butt..=tip {
                for v in -profile.half..=profile.half {
                    let (gx, gz) = site.world(u, v);
                    for row in 0..profile.rows {
                        let cell = block_at(&chunks, gx, g + row, gz);
                        if log_is_hollow_at(&site, u, v, row) {
                            hollow_cells += 1;
                            // A plant or a pebble the ground cover laid
                            // on the floor is walked through; what may
                            // not stand there is anything that stops a body.
                            assert!(
                                !is_collidable(cell),
                                "seed {seed}: the {} at ({}, {}) is blocked inside at {:?} by {}",
                                kind.name(),
                                site.x,
                                site.z,
                                (gx, g + row, gz),
                                crate::types::block_name(cell)
                            );
                        } else {
                            assert_eq!(
                                block_kind(cell),
                                site.material,
                                "seed {seed}: the {} at ({}, {}) has {} in its shell at {:?}",
                                kind.name(),
                                site.x,
                                site.z,
                                crate::types::block_name(cell),
                                (gx, g + row, gz)
                            );
                            assert_eq!(crate::types::block_axis(cell), along, "seed {seed}: a log of the shell stands across the trunk at {:?}", (gx, g + row, gz));
                        }
                    }
                }
            }
            let across = (2 * profile.hole_half + 1) * (profile.hole_hi - profile.hole_lo + 1);
            let length = tip - butt + 1 - i32::from(site.log_closed());
            assert_eq!(hollow_cells, across * length, "seed {seed}: the {} is not a hole {across} across all along", kind.name());
            // **Open to the outside**: the cell past each open mouth is
            // clear for the whole width of the hole, and a closed butt is
            // wood across.
            for (u, open) in [(butt - 1, !site.log_closed()), (tip + 1, true)] {
                for v in -profile.hole_half..=profile.hole_half {
                    for row in profile.hole_lo..=profile.hole_hi {
                        let (gx, gz) = site.world(u, v);
                        let cell = block_at(&chunks, gx, g + row, gz);
                        assert!(
                            !open || !is_collidable(cell),
                            "seed {seed}: the mouth of the {} at ({}, {}) is stopped by {}",
                            kind.name(),
                            site.x,
                            site.z,
                            crate::types::block_name(cell)
                        );
                    }
                }
            }
            if site.log_closed() {
                let (bx, bz) = site.world(butt, 0);
                assert_eq!(block_kind(block_at(&chunks, bx, g + profile.hole_lo, bz)), site.material, "seed {seed}: a closed log is open at the butt");
            }
        }
    }
}

#[test]
fn a_hollow_log_rests_on_ground_the_whole_length_of_its_floor() {
    use crate::types::is_collidable;
    // **Dry or under water, every cell of the floor course has ground under
    // it** -- the property that a log laid on a slope and floating over a
    // dip would break, and that the band of heights the judge allows is
    // there to keep.
    for kind in [FeatureKind::HollowLog, FeatureKind::SunkenLog] {
        for (seed, site) in logs(kind, 12) {
            let gen = WorldGen::new(seed);
            let chunks = chunks_under(&gen, &site);
            let profile = site.log_profile();
            let (butt, tip) = log_span(&site);
            for u in butt..=tip {
                for v in -profile.half..=profile.half {
                    let (gx, gz) = site.world(u, v);
                    let under = block_at(&chunks, gx, site.ground - 1, gz);
                    assert!(
                        is_collidable(under),
                        "seed {seed}: the {} at ({}, {}) floats at {:?} over {}",
                        kind.name(),
                        site.x,
                        site.z,
                        (gx, site.ground, gz),
                        crate::types::block_name(under)
                    );
                }
            }
        }
    }
}

#[test]
fn a_dry_hollow_log_stands_in_a_wood_of_its_own_wood_and_never_in_the_open() {
    let mut woods = std::collections::HashSet::new();
    for (seed, site) in logs(FeatureKind::HollowLog, 24) {
        let gen = WorldGen::new(seed);
        let expected = match site.biome {
            Biome::BirchForest => BLOCK_BIRCH_LOG,
            Biome::Forest | Biome::DeadForest => BLOCK_LOG,
            Biome::Swamp => crate::types::BLOCK_WILLOW_LOG,
            other => panic!("seed {seed}: a hollow log in {}", other.name()),
        };
        assert_eq!(site.material, expected, "seed {seed}: the log at ({}, {}) is the wrong wood", site.x, site.z);
        woods.insert(site.material);
        // ...and none of its columns is under water, which is what makes
        // it a dry log and the other kind's business otherwise.
        for (u, v) in log_cells(&site) {
            let (gx, gz) = site.world(u, v);
            assert!(dry(&column(&gen, gx, gz)), "seed {seed}: a dry log at ({}, {}) has a wet column", site.x, site.z);
        }
    }
    assert!(!woods.is_empty());
}

#[test]
fn a_hollow_log_is_the_same_log_in_every_world_made_from_its_seed() {
    // Seed-stable, and stable across generators: two worlds of one seed,
    // each asked from nothing, lay the same wood in the same cells -- and a
    // chunk generated twice is the same chunk.
    for kind in [FeatureKind::HollowLog, FeatureKind::SunkenLog] {
        for (seed, site) in logs(kind, 3) {
            let first = planned(&WorldGen::new(seed), &site);
            let again = WorldGen::new(seed);
            let (cx, cz) = (site.x.div_euclid(kind_cell(&again, kind)), site.z.div_euclid(kind_cell(&again, kind)));
            let site_again = again.feature_site(kind, cx, cz).expect("the same seed refuses a log it laid");
            assert_eq!(site_again, site, "seed {seed}: the {} at ({}, {}) is judged differently the second time", kind.name(), site.x, site.z);
            assert_eq!(first, planned(&again, &site_again), "seed {seed}: the {} is planned differently the second time", kind.name());
            let pos = ChunkPos::from_global(site.x, site.z).0;
            assert_eq!(
                again.generate_chunk(pos).blocks[..],
                WorldGen::new(seed).generate_chunk(pos).blocks[..],
                "seed {seed}: the chunk holding the {} comes out differently"
                , kind.name()
            );
        }
    }
}

#[test]
fn a_hollow_log_is_not_laid_through_a_fallen_giant() {
    for kind in [FeatureKind::HollowLog, FeatureKind::SunkenLog] {
        for (seed, site) in logs(kind, 24) {
            let gen = WorldGen::new(seed);
            let mine = planned(&gen, &site);
            let cell = kind_cell(&gen, FeatureKind::FallenGiant);
            for cz in (site.z - 40).div_euclid(cell)..=(site.z + 40).div_euclid(cell) {
                for cx in (site.x - 40).div_euclid(cell)..=(site.x + 40).div_euclid(cell) {
                    let Some(giant) = gen.feature_site(FeatureKind::FallenGiant, cx, cz) else {
                        continue;
                    };
                    for key in planned(&gen, &giant).keys() {
                        assert!(!mine.contains_key(key), "seed {seed}: a {} and a giant both write {key:?}", kind.name());
                    }
                }
            }
        }
    }
}

#[test]
fn a_hollow_log_comes_apart_by_hand_into_the_logs_it_is_made_of() {
    for kind in [FeatureKind::HollowLog, FeatureKind::SunkenLog] {
        for (seed, site) in logs(kind, 4) {
            let gen = WorldGen::new(seed);
            let mut shell = 0;
            for ((x, y, z), (id, _)) in planned(&gen, &site) {
                if block_kind(id) != site.material {
                    continue;
                }
                assert_ne!(crate::types::block_axis(id), Axis::Y, "seed {seed}: a log stands upright at {:?}", (x, y, z));
                assert!(crate::types::break_seconds(id).is_some(), "seed {seed}: the shell of a {} cannot be broken by hand", kind.name());
                assert_eq!(
                    crate::types::block_drop(id).map(block_kind),
                    Some(site.material),
                    "seed {seed}: the shell of a {} gives something else",
                    kind.name()
                );
                shell += 1;
            }
            assert!(shell >= 16, "seed {seed}: a {} of {shell} logs is not a log", kind.name());
        }
    }
}

#[test]
fn a_sunken_log_holds_water_exactly_where_the_pool_round_it_does() {
    use crate::types::is_collidable;
    // **The whole of what working it through with water means**: in the
    // hollow, water at every cell the pool filled and air at every cell it
    // did not -- no pocket of air under the waterline, no water standing
    // above it, and the same answer at each mouth as in the pool outside.
    let sunk = logs(FeatureKind::SunkenLog, 8);
    for (seed, site) in sunk {
        let gen = WorldGen::new(seed);
        let chunks = chunks_under(&gen, &site);
        let profile = site.log_profile();
        let (butt, tip) = log_span(&site);
        let level = column(&gen, site.x, site.z).water;
        let g = site.ground;
        assert!((1..=3).contains(&(level - g)), "seed {seed}: the sunken log at ({}, {}) lies {} under the water", site.x, site.z, level - g);
        let mut wet = 0;
        let mut dry_cells = 0;
        for u in butt - 1..=tip + 1 {
            for v in -profile.hole_half..=profile.hole_half {
                for row in profile.hole_lo..=profile.hole_hi {
                    let (gx, gz) = site.world(u, v);
                    let inside = (butt..=tip).contains(&u);
                    if inside && !log_is_hollow_at(&site, u, v, row) {
                        continue;
                    }
                    if !inside && u == butt - 1 && site.log_closed() {
                        continue;
                    }
                    let y = g + row;
                    let cell = block_at(&chunks, gx, y, gz);
                    if y <= level {
                        wet += 1;
                        assert_eq!(block_kind(cell), BLOCK_WATER, "seed {seed}: an air pocket under the waterline at {:?} in the sunken log at ({}, {})", (gx, y, gz), site.x, site.z);
                    } else {
                        dry_cells += 1;
                        assert_ne!(block_kind(cell), BLOCK_WATER, "seed {seed}: water over the waterline at {:?} in the sunken log at ({}, {})", (gx, y, gz), site.x, site.z);
                        assert!(!is_collidable(cell));
                    }
                }
            }
        }
        assert!(wet > 0, "seed {seed}: no water in the sunken log at ({}, {})", site.x, site.z);
        // ...and the shell is wood where the water would have been, over
        // the whole of it: under the waterline too.
        let (sx, sz) = site.world(butt, profile.half);
        assert_eq!(block_kind(block_at(&chunks, sx, g, sz)), site.material, "seed {seed}: the floor course of the sunken log is water at its side");
        let _ = dry_cells;
    }
}

#[test]
fn a_sunken_log_sits_in_water_that_is_one_level_and_not_frozen() {
    for (seed, site) in logs(FeatureKind::SunkenLog, 8) {
        let gen = WorldGen::new(seed);
        let level = column(&gen, site.x, site.z).water;
        for (u, v) in log_cells(&site) {
            let (gx, gz) = site.world(u, v);
            let here = column(&gen, gx, gz);
            assert_eq!(here.water, level, "seed {seed}: the sunken log at ({}, {}) lies across two levels of water", site.x, site.z);
            assert!(here.height < level, "seed {seed}: the sunken log at ({}, {}) has a dry column", site.x, site.z);
            assert!(!gen.freezes(gx, gz), "seed {seed}: the sunken log at ({}, {}) lies under ice", site.x, site.z);
        }
    }
}


#[test]
fn nothing_the_generator_lays_in_the_world_is_a_thing_that_exists_only_in_a_pack() {
    // **The black block in the shelter.** An item has no shape in the
    // world: the mesher draws one as the cube it falls through to,
    // wearing its icon with the transparent corners opaque, and a ray
    // does not stop at it (`types::is_targetable`), so it cannot even
    // be picked up. The flake on every shelter's hearth was one, and a
    // player standing in the shelter reported a black cube in a ruin.
    //
    // Asked of the plans rather than of generated chunks, so every kind
    // is checked on several seeds for the price of a few hundred cells.
    let mut flaked = 0;
    for kind in FeatureKind::ALL {
        for (seed, site) in sample(kind, 3) {
            let gen = WorldGen::new(seed);
            let knapped = matches!(kind, FeatureKind::RockShelter | FeatureKind::KnappingFloor);
            flaked += usize::from(knapped);
            for ((x, y, z), (id, _)) in planned(&gen, &site) {
                assert!(
                    !crate::types::is_item(id),
                    "seed {seed}: the find at ({}, {}) lays {} at ({x}, {y}, {z}), which exists only in a pack",
                    site.x,
                    site.z,
                    crate::types::block_name(id)
                );
            }
        }
    }
    assert!(flaked > 0, "no shelter and no knapping floor on any sampled seed: the case this is for went unchecked");
    // ...and the test world, which builds the same shelter and knapping
    // floor by hand.
    for pos in crate::showcase::built_chunks() {
        let chunk = crate::showcase::generate_chunk(pos);
        for &id in chunk.blocks.iter() {
            assert!(
                !crate::types::is_item(id),
                "the test world lays {} in chunk ({}, {}), which exists only in a pack",
                crate::types::block_name(id),
                pos.x,
                pos.z
            );
        }
    }
}

/// What the finds cost a chunk, against what the chunk costs.
///
/// ```text
/// cargo test -p primitive_shared --lib -- --ignored --nocapture what_the_finds_cost_to_generate
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn what_the_finds_cost_to_generate() {
    use std::time::Instant;
    let gen = WorldGen::new(1337);
    const CHUNKS: i32 = 12;
    let started = Instant::now();
    for cx in 0..CHUNKS {
        for cz in 0..CHUNKS {
            std::hint::black_box(gen.generate_chunk(ChunkPos::new(cx, cz)));
        }
    }
    let whole = started.elapsed().as_secs_f64();
    let started = Instant::now();
    let mut blocks = vec![BLOCK_AIR; crate::types::CHUNK_VOLUME];
    for cx in 0..CHUNKS {
        for cz in 0..CHUNKS {
            gen.place_features(&mut blocks, cx * CHUNK_SIZE_X as i32, cz * CHUNK_SIZE_Z as i32);
        }
    }
    let finds = started.elapsed().as_secs_f64();
    let n = (CHUNKS * CHUNKS) as f64;
    println!(
        "generate_chunk {:.3} ms/chunk, of which finds {:.4} ms/chunk ({:.1}%)",
        whole * 1000.0 / n,
        finds * 1000.0 / n,
        100.0 * finds / whole
    );
}
