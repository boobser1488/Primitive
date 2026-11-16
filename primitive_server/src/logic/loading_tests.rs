//! **How long a world takes to open, phase by phase** -- the instrument
//! behind "loading is too slow", run by hand, one phase a process:
//!
//! ```text
//! PRIMITIVE_LOADING_PHASE=new    cargo test --profile quick -p primitive_server --lib loading_tests -- --ignored --nocapture
//! PRIMITIVE_LOADING_PHASE=reopen cargo test ...   (the folder `new` left)
//! PRIMITIVE_LOADING_PHASE=orbit  cargo test ...
//! ```
//!
//! **A process a phase, because the planet's great rivers are kept by the
//! process** (`trunks::shared_drainage`): a world reopened in the process
//! that made it finds them built, and measured 0 ms to open where a game
//! started fresh pays for them again. `new` makes a world the way the menu
//! makes one (the newest edition, the Earth-sized planet, no landing);
//! `reopen` opens the folder it left, as PLAY does a day later. Each is
//! timed through the stages `laid_planet` reports and on to the chunks a
//! player needs: the 3x3 under them, which is what lifts the loading bar
//! (`ChunkManager::spawn_area_progress`), and the default view of six
//! chunks. The chunks are made by the server's own pool (`ChunkService`),
//! nearest first, as a join makes them. `orbit` reads the view from orbit
//! the way `ui::orbit::Orbit::new` does.
//!
//! `PRIMITIVE_LOADING_ORBIT=1` reads the orbit's overview on a thread of
//! its own *while* the world opens, on every core -- what the menu did on
//! PLAY and on LAND, where the globe turns behind the bar (`event_loop`'s
//! `Action::PlayWorld`); `=yield` reads it on one core, as it does now
//! (`Orbit::yield_to_load`).
//! `PRIMITIVE_LOADING_SEED` and `PRIMITIVE_LOADING_SIZE` (small, medium,
//! large, earth) pick another world. Ignored in the suite: a measurement,
//! seconds long, whose numbers are read rather than asserted.

use super::*;
use crate::logic::chunkgen::ChunkService;
use primitive_shared::worldgen::{making, PlanetSize, Preset, Scale, Zone};
use std::time::{Duration, Instant};

/// The default view (`ClientSettings::render_distance_chunks`).
const VIEW: i32 = 6;

fn size() -> PlanetSize {
    match std::env::var("PRIMITIVE_LOADING_SIZE").as_deref() {
        Ok("small") => PlanetSize::Small,
        Ok("medium") => PlanetSize::Medium,
        Ok("large") => PlanetSize::Large,
        _ => PlanetSize::Earth,
    }
}

fn seed() -> u32 {
    std::env::var("PRIMITIVE_LOADING_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(4242)
}

/// The stages `laid_planet` reports, timed: `making::listen` is a plain
/// function, so the instants go through a static.
static STAGES: std::sync::Mutex<Vec<(making::Stage, Instant)>> = std::sync::Mutex::new(Vec::new());

fn heard(stage: making::Stage) {
    STAGES.lock().unwrap().push((stage, Instant::now()));
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// Opens the world in `dir` as `build_context_keyed` does and makes its
/// chunks round the spawn with the server's pool; prints the phases.
fn open(dir: &std::path::Path, label: &str) {
    STAGES.lock().unwrap().clear();
    making::listen(heard);
    let started = Instant::now();
    let world = World::opened(seed(), Preset::Normal, Zone::Temperate, Scale::Planet, size(), None, None, 4096, Some(dir));
    let _ = world.load(dir);
    let opened = Instant::now();
    let stages = std::mem::take(&mut *STAGES.lock().unwrap());
    let mut line = format!("[loading] {label}: open {:.0} ms", ms(opened - started));
    for (i, (stage, at)) in stages.iter().enumerate() {
        let end = stages.get(i + 1).map_or(opened, |next| next.1);
        line.push_str(&format!(" | {} {:.0}", stage.name(), ms(end - *at)));
    }
    let world = Arc::new(world);
    let (sx, sz) = world.spawn_column;
    let at = ChunkPos::from_world(sx as f64, sz as f64);
    let service = ChunkService::start(Arc::clone(&world), 0);
    // No wrapping: a spawn is nowhere near the date line.
    let mut wanted = Vec::new();
    for dx in -VIEW..=VIEW {
        for dz in -VIEW..=VIEW {
            if dx.abs() <= 1 && dz.abs() <= 1 || dx * dx + dz * dz <= VIEW * VIEW {
                wanted.push((ChunkPos::new(at.x + dx, at.z + dz), i64::from(dx * dx + dz * dz)));
            }
        }
    }
    let near: Vec<ChunkPos> = wanted.iter().filter(|(_, d)| *d <= 2).map(|(p, _)| *p).collect();
    let chunks_from = Instant::now();
    service.request_many(wanted.iter().copied());
    let mut near_done = None;
    loop {
        if near_done.is_none() && near.iter().all(|&p| world.cached(p).is_some()) {
            near_done = Some(chunks_from.elapsed());
        }
        if wanted.iter().all(|&(p, _)| world.cached(p).is_some()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let all = chunks_from.elapsed();
    service.stop();
    line.push_str(&format!(
        " || 3x3 {:.0} ms | view of {} chunks {:.0} ms ({} threads) || to the bar's end {:.0} ms",
        ms(near_done.unwrap_or(all)),
        wanted.len(),
        ms(all),
        service.stats().workers.max(std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(2).max(1))),
        ms(opened - started + near_done.unwrap_or(all)),
    ));
    eprintln!("{line}");
}

/// The view from orbit, as `ui::orbit::Orbit::new` reads it on its thread:
/// the planet, its overview a batch of rows at a time (coarse rows first,
/// as `reveal_order` has them), the great rivers, and the names.
fn orbit() -> String {
    use primitive_shared::worldgen::{Edition, Forming, WorldGen};
    const COLUMNS: usize = 256;
    const ROWS: usize = 128;
    let started = Instant::now();
    let gen = WorldGen::planet_only(seed(), Preset::Normal, Zone::Temperate, size()).in_edition(Edition::for_new_worlds());
    let _ = gen.river_lowland();
    // Every sixteenth row, then every eighth...: `ui::orbit::reveal_order`.
    let mut order: Vec<usize> = Vec::new();
    let mut step = 16;
    while step >= 1 {
        for row in (step / 2..ROWS).step_by(step) {
            if !order.contains(&row) {
                order.push(row);
            }
        }
        step /= 2;
    }
    order.extend((0..ROWS).filter(|r| !order.contains(r)).collect::<Vec<_>>());
    let mut all = vec![None; COLUMNS * ROWS];
    let mut whole_planet = None;
    let mut settled = 0;
    // `PRIMITIVE_LOADING_ORBIT=yield`: on one core, as the globe reads
    // while a world is opened under it (`Orbit::yield_to_load`).
    let threads = || usize::from(std::env::var("PRIMITIVE_LOADING_ORBIT").is_ok_and(|v| v == "yield"));
    let formed = gen.planet_overview_forming(COLUMNS, ROWS, (&order, 8), threads, |formed| {
        match formed {
            Forming::Rows(batch, cells) => {
                let _ = gen.planet_great_river_rows(COLUMNS, ROWS, &batch);
                for (i, &row) in batch.iter().enumerate() {
                    for column in 0..COLUMNS {
                        all[row * COLUMNS + column] = Some(cells[i * COLUMNS + column]);
                    }
                }
                // The first pass, every sixteenth row: the whole planet
                // drawn coarse.
                whole_planet.get_or_insert_with(|| started.elapsed());
            }
            Forming::Settled(cells) => {
                settled += cells.len();
                for (row, column, cell) in cells {
                    all[row * COLUMNS + column] = Some(cell);
                }
            }
        }
        true
    });
    assert!(formed, "a planet");
    let rows_done = started.elapsed();
    let map = primitive_shared::worldgen::PlanetMap {
        columns: COLUMNS,
        rows: ROWS,
        cells: all.into_iter().map(|c| c.expect("every row")).collect(),
    };
    let _ = primitive_shared::placenames::label_planet(seed(), &map);
    format!(
        "[loading] orbit: the planet coarse {:.0} ms | every row {:.0} ms ({settled} cells settled by a delta) | names {:.0} ms",
        ms(whole_planet.unwrap_or_default()),
        ms(rows_done),
        ms(started.elapsed() - rows_done),
    )
}

#[test]
#[ignore = "a measurement, seconds long: run by hand with --nocapture"]
fn how_long_a_planet_world_takes_to_make_and_to_open() {
    let dir = std::env::temp_dir().join(format!("primitive-loading-{}-{:?}", seed(), size()));
    let phase = std::env::var("PRIMITIVE_LOADING_PHASE").unwrap_or_else(|_| "new".into());
    // The globe forming behind the bar, on its own thread, as PLAY has it.
    let alongside = std::env::var_os("PRIMITIVE_LOADING_ORBIT").is_some().then(|| std::thread::spawn(orbit));
    match phase.as_str() {
        "orbit" => eprintln!("{}", orbit()),
        "reopen" => open(&dir, "reopened"),
        _ => {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            open(&dir, "new world");
        }
    }
    if let Some(job) = alongside {
        eprintln!("{} (alongside)", job.join().unwrap());
    }
}


/// **A world opened under another seed in the settings is still the world it
/// was**: "поменял сид на нём на 4646, по итогу появился в океане с
/// искажениями и летающим льдом". The first start writes the seed beside the
/// save, a later start with another number keeps the first and says so, and
/// the same number says nothing.
#[test]
fn a_world_keeps_the_seed_it_was_made_with_whatever_the_settings_say_later() {
    let dir = std::env::temp_dir().join(format!("primitive-kept-seed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(kept_seed(&dir, 1337), (1337, None), "a new world did not take the seed it was asked for");
    let (seed, said) = kept_seed(&dir, 4646);
    assert_eq!(seed, 1337, "a new number in the settings moved the ground under a saved world");
    let said = said.expect("the settings' seed was ignored and nobody was told");
    assert!(said.contains("1337") && said.contains("4646"), "the line names neither seed: {said}");
    assert_eq!(kept_seed(&dir, 1337), (1337, None), "the world's own seed was remarked on");
    // ...and a world saved before the file existed is asked of its save: the
    // seed the edits were written under, not the one in the settings today.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let save = SaveFile { version: SAVE_FORMAT_VERSION, seed: 1337, edits: Vec::new() };
    std::fs::write(dir.join("edits.bin"), bincode::serialize(&save).unwrap()).unwrap();
    assert_eq!(World::saved_seed(&dir), Some(1337));
    let (seed, said) = kept_seed(&dir, 4646);
    assert_eq!(seed, 1337, "an older world's save was not asked what it was made with");
    assert!(said.is_some(), "an older world's seed was kept and nobody was told");
    assert_eq!(std::fs::read_to_string(dir.join(SEED_FILE)).unwrap().trim(), "1337");
    let _ = std::fs::remove_dir_all(&dir);
}