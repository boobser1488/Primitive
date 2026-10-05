use super::super::*;
use super::*;

/// Columns in the water of a river's channel, found along straight walks
/// the way `how_real_the_water_is` finds crossings, with the order they
/// belong to: the middle column of every run of water under the sea's
/// level that is a river and not the sea.
fn channel_columns(gen: &WorldGen, walks: i32, length: i32) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    for line in 0..walks {
        let along_x = line % 2 == 0;
        let offset = (line / 2 - walks / 4) * 3_001 + 211;
        let at = |i: i32| if along_x { (i, offset) } else { (offset, i) };
        let mut run = 0;
        for i in -length / 2..length / 2 {
            let (gx, gz) = at(i);
            if gen.height_at(gx, gz) < SEA_LEVEL {
                run += 1;
                continue;
            }
            if run > 0 {
                let (mx, mz) = at(i - run / 2 - 1);
                let h = gen.height_at(mx, mz);
                if gen.biome_from(mx, mz, h) == Biome::River {
                    out.push((mx, mz));
                }
            }
            run = 0;
        }
    }
    out
}

/// **A river runs downhill, along its channel.** In the middle of every
/// channel crossed on a few walks, a current that is running at all runs
/// along the channel and not across it, and toward the lower country.
#[test]
fn the_current_runs_along_a_river_and_down_the_country() {
    let gen = WorldGen::new(1337);
    let columns = channel_columns(&gen, 8, 12_000);
    let mut running = 0usize;
    for &(gx, gz) in &columns {
        let (vx, vz) = gen.river_current(gx as f32 + 0.5, (SEA_LEVEL - 1) as f32, gz as f32 + 0.5);
        let speed = vx.hypot(vz);
        if speed < 0.05 {
            continue;
        }
        running += 1;
        let (ux, uz) = (f64::from(vx / speed), f64::from(vz / speed));
        // Downhill: the country a river's reach downstream is lower than
        // the country as far upstream.
        let order = gen.river_orders().iter().min_by(|a, b| {
            let far = |o: &RiverOrder| gen.river_field(o, f64::from(gx), f64::from(gz)).abs() / o.frequency;
            far(a).total_cmp(&far(b))
        });
        let Some(order) = order else {
            continue;
        };
        // Along: square to the slope of the field the channel was cut on.
        let (x, z) = (f64::from(gx), f64::from(gz));
        let sx = gen.river_field(order, x + 2.0, z) - gen.river_field(order, x - 2.0, z);
        let sz = gen.river_field(order, x, z + 2.0) - gen.river_field(order, x, z - 2.0);
        let across = (ux * sx + uz * sz).abs() / sx.hypot(sz).max(f64::EPSILON);
        assert!(across < 0.35, "the river at {gx},{gz} runs {across:.2} of the way across its own channel");
        let reach = order.flow.reach;
        let land = |sign: f64| gen.land_before_rivers((f64::from(gx) + ux * reach * sign).round() as i32, (f64::from(gz) + uz * reach * sign).round() as i32).0;
        assert!(
            land(1.0) <= land(-1.0) + 0.5,
            "the river at {gx},{gz} runs uphill: {:.1} downstream against {:.1} up",
            land(1.0),
            land(-1.0)
        );
    }
    assert!(columns.len() >= 20, "only {} river crossings on the walks", columns.len());
    assert!(running * 2 >= columns.len(), "only {running} of {} river crossings are running", columns.len());
}

/// **The current has no seams.** A body moving a twentieth of a block
/// anywhere in or beside a channel feels the current change by a small
/// amount and never jump -- a jump is a swimmer jolted sideways crossing
/// from one column to the next, and a raft astride two columns torn.
#[test]
fn the_current_changes_smoothly_from_place_to_place() {
    let gen = WorldGen::new(1337);
    let columns = channel_columns(&gen, 6, 10_000);
    let mut compared = 0usize;
    for &(gx, gz) in columns.iter().take(40) {
        for step in 0..200 {
            let x = gx as f32 - 5.0 + step as f32 * 0.05;
            for z in [gz as f32 + 0.3, gz as f32 + 0.8] {
                let a = gen.river_current(x, 60.0, z);
                let b = gen.river_current(x + 0.05, 60.0, z);
                let jump = (a.0 - b.0).hypot(a.1 - b.1);
                assert!(jump < 0.25, "the current jumps by {jump} over a twentieth of a block at {x},{z}");
                compared += 1;
            }
        }
    }
    assert!(compared > 1_000, "only {compared} pairs compared");
}

/// **Standing water stands.** The sea (whose circulation is
/// `fluid::current_at`'s), a lake above the sea's level, dry land, an
/// island and the test world carry nothing.
#[test]
fn a_lake_the_sea_and_dry_land_carry_nothing() {
    let gen = WorldGen::new(1337);
    let columns = channel_columns(&gen, 6, 10_000);
    let &(gx, gz) = columns
        .iter()
        .find(|&&(gx, gz)| {
            let (vx, vz) = gen.river_current(gx as f32 + 0.5, 62.0, gz as f32 + 0.5);
            vx.hypot(vz) > 0.1
        })
        .expect("a running river on the walks");
    // The same column asked at a lake's level carries nothing.
    assert_eq!(gen.river_current(gx as f32 + 0.5, (SEA_LEVEL + 6) as f32, gz as f32 + 0.5), (0.0, 0.0));
    // The open sea, a long way out.
    let mut sea = None;
    for x in (0..400_000).step_by(1_000) {
        if gen.height_at(x, 0) < SEA_LEVEL - 30 {
            sea = Some(x);
            break;
        }
    }
    let sea = sea.expect("an ocean within 400 km");
    assert_eq!(gen.river_current(sea as f32 + 0.5, 50.0, 0.5), (0.0, 0.0));
    let test = WorldGen::with_preset(1337, Preset::Test);
    assert_eq!(test.river_current(gx as f32 + 0.5, 62.0, gz as f32 + 0.5), (0.0, 0.0));
}

/// **Most of a river is a swim, and some of it is a rapid.** Over the
/// channels crossed on long walks, the river's middle runs slower than a
/// swimmer across most of its length -- a river is crossable -- and
/// faster somewhere, or there is no rapid and no decision.
#[test]
fn most_of_a_river_is_calm_and_some_of_it_is_a_rapid() {
    let gen = WorldGen::new(1337);
    let columns = channel_columns(&gen, 16, 20_000);
    let speeds: Vec<f32> = columns
        .iter()
        .map(|&(gx, gz)| {
            let (vx, vz) = gen.river_current(gx as f32 + 0.5, 62.0, gz as f32 + 0.5);
            vx.hypot(vz)
        })
        .collect();
    let rapid = speeds.iter().filter(|&&s| s >= RAPID_SPEED).count();
    let fastest = speeds.iter().copied().fold(0.0f32, f32::max);
    assert!(speeds.len() >= 40, "only {} crossings", speeds.len());
    assert!(rapid * 4 <= speeds.len(), "{rapid} of {} crossings are rapids", speeds.len());
    assert!(rapid >= 1, "not one rapid in {} crossings; the fastest ran at {fastest}", speeds.len());
    assert!(fastest < 4.5, "a river runs at {fastest} blocks a second");
}

/// Both sides of the wire work it out; neither sends it.
#[test]
fn the_same_place_is_the_same_current_on_every_generator_of_the_seed() {
    let a = WorldGen::new(1337);
    let columns = channel_columns(&a, 4, 8_000);
    let b = std::thread::spawn(|| WorldGen::new(1337)).join().expect("a generator");
    for &(gx, gz) in columns.iter().take(20) {
        let (x, z) = (gx as f32 + 0.37, gz as f32 + 0.61);
        assert_eq!(a.river_current(x, 61.0, z), b.river_current(x, 61.0, z));
    }
    assert_eq!(a.river_current(f32::NAN, 61.0, 0.0), (0.0, 0.0));
}

/// How fast the rivers run, by order: the share of crossings that are
/// calm, running and rapid, and the fastest.
///
/// ```text
/// cargo test -p primitive_shared --lib -- --ignored --nocapture how_fast_the_rivers_run
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn how_fast_the_rivers_run() {
    for seed in [1337u32, 7] {
        let gen = WorldGen::new(seed);
        let columns = channel_columns(&gen, 16, 40_000);
        let mut speeds: Vec<f32> = columns
            .iter()
            .map(|&(gx, gz)| {
                let (vx, vz) = gen.river_current(gx as f32 + 0.5, 62.0, gz as f32 + 0.5);
                vx.hypot(vz)
            })
            .collect();
        // ...and by order: the order whose channel a crossing's middle is
        // deepest in.
        for (index, _) in gen.river_orders().iter().enumerate() {
            let mut mine: Vec<f32> = columns
                .iter()
                .filter(|&&(gx, gz)| {
                    let (land, _) = gen.land_before_rivers(gx, gz);
                    let mut height = land;
                    let mut best = (0usize, 0.0f64);
                    for (i, order) in gen.river_orders().iter().enumerate() {
                        let cut = gen.river(order, gx, gz, height);
                        if cut.channel > best.1 {
                            best = (i, cut.channel);
                        }
                        height = gen.cut_order(order, gx, gz, height, &cut);
                    }
                    best.0 == index
                })
                .map(|&(gx, gz)| {
                    let (vx, vz) = gen.river_current(gx as f32 + 0.5, 62.0, gz as f32 + 0.5);
                    vx.hypot(vz)
                })
                .collect();
            mine.sort_by(f32::total_cmp);
            let rapid = mine.iter().filter(|&&s| s >= RAPID_SPEED).count();
            println!(
                "[current] seed {seed} order {index}: {} crossings, {rapid} rapids | p10 {:.2} p50 {:.2} p90 {:.2} max {:.2}",
                mine.len(),
                mine.get(mine.len() / 10).copied().unwrap_or(0.0),
                mine.get(mine.len() / 2).copied().unwrap_or(0.0),
                mine.get(mine.len() * 9 / 10).copied().unwrap_or(0.0),
                mine.last().copied().unwrap_or(0.0)
            );
        }
        speeds.sort_by(f32::total_cmp);
        let share = |low: f32, high: f32| speeds.iter().filter(|&&s| s >= low && s < high).count() as f32 * 100.0 / speeds.len().max(1) as f32;
        let at = |p: f32| speeds.get(((speeds.len().max(1) - 1) as f32 * p) as usize).copied().unwrap_or(0.0);
        println!(
            "[current] seed {seed}: {} crossings | still (<0.1) {:.0}%, lazy (0.1-0.5) {:.0}%, running (0.5-{RAPID_SPEED}) {:.0}%, rapid {:.0}% | p50 {:.2} p90 {:.2} max {:.2}",
            speeds.len(),
            share(0.0, 0.1),
            share(0.1, 0.5),
            share(0.5, RAPID_SPEED),
            share(RAPID_SPEED, f32::MAX),
            at(0.5),
            at(0.9),
            at(1.0)
        );
    }
}
