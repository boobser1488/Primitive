use super::*;
use primitive_shared::inventory::Stack;
use primitive_shared::rack::{HIDE_SLOT, LEATHER_SLOT};
use primitive_shared::types::{BLOCK_HIDE, BLOCK_LEATHER};

fn fair() -> Ambient {
    Ambient {
        temperature_c: FULL_CURE_AT_C,
        getting_wet: false,
        near_fire: false,
        sheltered: false,
        in_water: false,
        // The sun and how fast a wet player dries: nothing a rack
        // reads, so whatever a calm, mild day says.
        ..Ambient::default()
    }
}

#[test]
fn damp_country_slows_a_rack_and_a_fire_under_it_does_not_care() {
    let swamp = Ambient {
        humidity: 1.0,
        ..fair()
    };
    let meadow = Ambient {
        humidity: 0.55,
        ..fair()
    };
    assert_eq!(Drying::rate(&meadow, Weather::Clear), Drying::rate(&fair(), Weather::Clear), "the meadow was slowed");
    let open = Drying::rate(&swamp, Weather::Clear);
    assert!(
        open < Drying::rate(&meadow, Weather::Clear) * 0.5,
        "a swamp rack dried at {open}, not much slower than a meadow's"
    );
    let smoked = Drying::rate(&Ambient { near_fire: true, ..swamp }, Weather::Clear);
    assert!(smoked > open * 1.5, "a fire under a swamp rack was worth nothing: {smoked} against {open}");
}

fn a_frame_with(hides: u32) -> Chests {
    let mut chests = Chests::new();
    chests.edit(AT, |contents| {
        contents.put_in_slot(HIDE_SLOT, Stack::new(BLOCK_HIDE, hides));
    });
    chests
}

const AT: RackPos = (4, 12, -7);

#[test]
fn rain_stops_it_and_does_not_spoil_it() {
    // Both halves. A shower must pause the process rather than
    // destroying several hours of somebody's evening, and it must
    // actually pause it rather than being decoration.
    let mut wet = fair();
    wet.getting_wet = true;
    assert_eq!(Drying::rate(&wet, Weather::Rain), 0.0);
    assert!(Drying::rate(&fair(), Weather::Clear) > 0.0);
    // ...and under a roof the rain is somebody else's.
    let mut inside = fair();
    inside.sheltered = true;
    assert!(Drying::rate(&inside, Weather::Rain) > 0.0);
}

#[test]
fn the_cold_slows_it_and_a_fire_answers_the_cold() {
    let mut tundra = fair();
    tundra.temperature_c = -10.0;
    assert_eq!(Drying::rate(&tundra, Weather::Clear), 0.0);

    let mut smoked = tundra;
    smoked.near_fire = true;
    let rate = Drying::rate(&smoked, Weather::Clear);
    assert!(rate >= FIRE_FLOOR, "a fire in a tundra bought nothing: {rate}");

    // ...and a fire in a warm meadow is not a second speed-up: the
    // floor is a floor rather than a bonus.
    let mut warm_and_smoked = fair();
    warm_and_smoked.near_fire = true;
    assert!(Drying::rate(&warm_and_smoked, Weather::Clear) <= 1.0);
}

#[test]
fn the_rate_is_monotonic_in_warmth() {
    let mut last = -1.0;
    for degrees in [-5.0f32, 0.0, 6.0, 12.0, 18.0, 24.0, 40.0] {
        let mut ambient = fair();
        ambient.temperature_c = degrees;
        let rate = Drying::rate(&ambient, Weather::Clear);
        assert!(rate >= last, "{degrees} degrees cured slower than the step below it");
        assert!((0.0..=1.0).contains(&rate));
        last = rate;
    }
}

#[test]
fn a_finished_frame_swaps_one_skin_for_one_piece_of_leather() {
    // The whole of the mechanic, without a world: the progress is
    // pushed to the end the way the test hook does it, and the next
    // step is what banks it.
    let mut chests = a_frame_with(3);
    let mut drying = Drying::new();
    drying.set_progress(AT, 1.0);

    let contents = chests.contents(AT);
    assert!(rack::curing(&contents).is_some());
    assert!(chests.edit(AT, rack::complete));

    let after = chests.contents(AT);
    assert_eq!(after.count_in(HIDE_SLOT), 2, "it took more than one skin");
    assert_eq!(after.count_in(LEATHER_SLOT), 1);
    assert_eq!(after.count(BLOCK_LEATHER), 1);
}

#[test]
fn a_frame_in_fair_weather_finishes_a_skin_and_starts_the_next() {
    // The loop itself, without a socket: a rack in a loaded chunk,
    // stepped until the skin at the end of its cure is banked. The
    // integration test in `tests/body.rs` covers the wiring; this
    // covers what the wiring is wrapped around.
    let mut chests = a_frame_with(2);
    let mut drying = Drying::new();
    drying.set_progress(AT, 0.999);
    let world = a_world_with_a_rack_at(AT);
    let fires = Fires::new();

    let mut finished = Vec::new();
    for _ in 0..8 {
        let stepped = drying.step(&world, &fires, &mut chests, Weather::Clear, 0.5, 1.0);
        finished.extend(stepped.finished);
    }
    assert_eq!(finished, vec![AT], "the skin at the end of its cure never finished");
    let after = chests.contents(AT);
    assert_eq!(after.count_in(HIDE_SLOT), 1, "it took the wrong number of skins");
    assert_eq!(after.count_in(LEATHER_SLOT), 1, "no leather reached the tray");
    // ...and the next skin starts from nothing rather than from the
    // last one's leftovers.
    assert!(drying.progress_at(AT) < 0.5, "the second skin started part way through");
    assert_eq!(drying.cured_total(), 1);
}

#[test]
fn a_full_tray_holds_the_wait_rather_than_spending_it() {
    // The failure this is here for: a skin that finishes while the
    // tray is full used to have its progress dropped on the next
    // step, so emptying the tray started the twelve minutes again.
    let mut chests = a_frame_with(2);
    chests.edit(AT, |contents| {
        contents.put_in_slot(
            LEATHER_SLOT,
            Stack::new(BLOCK_LEATHER, primitive_shared::inventory::MAX_STACK),
        );
    });
    let mut drying = Drying::new();
    drying.set_progress(AT, 0.95);

    let world = a_world_with_a_rack_at(AT);
    let fires = Fires::new();
    // Twice, because one call is worth at most a second however
    // long the frame was -- see the clamp at the top of `step`, which
    // is what stops a stalled server from curing a hide in one tick.
    let mut stepped = Stepped::default();
    for _ in 0..STEP_INTERVAL_SECS.ceil() as usize + 1 {
        stepped = drying.step(&world, &fires, &mut chests, Weather::Clear, 0.5, 1.0);
        if !stepped.advanced.is_empty() {
            break;
        }
    }
    assert_eq!(stepped.advanced, vec![AT], "nobody at the rack was told it had stopped");
    assert!(stepped.finished.is_empty(), "it made leather with no room for it");
    assert!(
        drying.progress_at(AT) >= 0.95,
        "a full tray threw away the wait: {}",
        drying.progress_at(AT)
    );
}

#[test]
fn a_hide_frame_from_an_old_lone_rack_keeps_drying_its_hide() {
    // The frame is the old lone rack under its own id (`World::load`
    // rewrites one into the other in the same cell), and the drying is
    // keyed by the cell: the skin and its progress are where they were,
    // and the next step carries on from there.
    let mut chests = a_frame_with(1);
    let mut drying = Drying::new();
    drying.set_progress(AT, 0.3);
    let world = a_world_with_a_rack_at(AT);
    world.set_block(
        AT.0,
        AT.1,
        AT.2,
        primitive_shared::types::rack_with_hide(primitive_shared::types::BLOCK_HIDE_FRAME, true),
    );
    let fires = Fires::new();
    for _ in 0..STEP_INTERVAL_SECS.ceil() as usize + 1 {
        drying.step(&world, &fires, &mut chests, Weather::Clear, 0.5, 1.0);
    }
    assert!(drying.progress_at(AT) > 0.3, "the frame stopped drying the hide: {}", drying.progress_at(AT));
    assert_eq!(chests.contents(AT).count_in(HIDE_SLOT), 1, "the hide left the frame");
}

#[test]
fn progress_survives_a_save_and_a_reload() {
    let dir = temp_dir("progress");
    let mut drying = Drying::new();
    drying.set_progress(AT, 0.4);
    drying.save(&dir).expect("save");

    let mut read = Drying::new();
    assert!(read.load(&dir).expect("load").is_empty(), "a v2 file had skins in it");
    assert!((read.progress_at(AT) - 0.4).abs() < 1e-6);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_written_by_a_meddler_is_repaired_rather_than_believed() {
    let dir = temp_dir("meddler");
    let bytes = bincode::serialize(&SaveFile {
        version: SAVE_FORMAT_VERSION,
        racks: vec![(AT, f32::NAN, None), ((1, 1, 1), 40.0, None)],
    })
    .expect("serialise");
    std::fs::write(Drying::save_path(&dir), bytes).expect("write");

    let mut read = Drying::new();
    read.load(&dir).expect("load");
    assert_eq!(read.progress_at(AT), 0.0, "a progress of NaN was believed");
    assert_eq!(read.progress_at((1, 1, 1)), 1.0, "a progress of 40 was believed");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_rack_file_from_before_the_screen_hands_its_skins_back() {
    // **The one thing a format change here must not do is eat a
    // hide.** A v1 file kept the skin beside the progress; this
    // build keeps it in the container store, and the migration is
    // the caller's to finish -- so `load` has to say what was on the
    // frames.
    let dir = temp_dir("v1");
    #[derive(Serialize)]
    struct OldRack {
        raw: BlockId,
        progress: f32,
    }
    #[derive(Serialize)]
    struct OldFile {
        version: u32,
        racks: Vec<(RackPos, OldRack)>,
    }
    let bytes = bincode::serialize(&OldFile {
        version: 1,
        racks: vec![
            (AT, OldRack { raw: BLOCK_HIDE, progress: 0.75 }),
            // ...and a rack with a stone on it, which was never
            // drying and must not come back as one.
            ((0, 0, 0), OldRack { raw: primitive_shared::types::BLOCK_STONE, progress: 0.5 }),
        ],
    })
    .expect("serialise");
    std::fs::write(Drying::save_path(&dir), bytes).expect("write");

    let mut read = Drying::new();
    let skins = read.load(&dir).expect("load");
    assert_eq!(skins, vec![(AT, BLOCK_HIDE)], "the skin on the frame was lost");
    assert!((read.progress_at(AT) - 0.75).abs() < 1e-6);
    assert_eq!(read.progress_at((0, 0, 0)), 0.0, "a stone was left drying");
    // ...and it must be written back, or the *next* start reads the
    // v1 file again and lays a second skin on every frame. A rack in
    // an unloaded chunk is never stepped, so nothing else would ever
    // mark this dirty.
    assert!(read.is_dirty(), "a migrated rack file would never be rewritten");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_world_with_no_rack_file_has_no_racks() {
    let dir = temp_dir("missing");
    let _ = std::fs::remove_dir_all(&dir);
    let mut drying = Drying::new();
    assert_eq!(drying.load(&dir).ok(), Some(Vec::new()));
    assert!(drying.is_empty());
}

/// A loaded chunk with a rack standing in it, which is the only
/// thing `step` asks the world for.
fn a_world_with_a_rack_at(at: RackPos) -> Arc<World> {
    let world = Arc::new(World::with_preset(
        7,
        primitive_shared::worldgen::Preset::Test,
        64,
    ));
    let pos = primitive_shared::types::ChunkPos::from_global(at.0, at.2).0;
    let chunk = world.generate(pos);
    world.insert(chunk);
    world.set_block(at.0, at.1, at.2, primitive_shared::types::BLOCK_DRYING_RACK);
    world
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "primitive_racks_{name}_{}_{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

#[test]
fn a_handful_of_grass_dried_most_of_the_way_does_not_cure_the_meat_hung_in_its_place() {
    // **The progress is the rack's, not the thing's, and it is a fraction.**
    // A larder takes grass (three minutes, `rack::HAY_SECONDS`) and meat
    // (twelve, `CURE_SECONDS`), and `step` forgets the progress only when it
    // finds the frame *empty* at a step. Two clicks inside one two-second
    // interval -- the grass off, a salted haunch on -- carry the grass's
    // nine tenths over to the haunch, and twelve minutes of curing are done
    // in a minute and a bit: a larder worked by hanging grass first.
    use primitive_shared::types::{BLOCK_FIBER, BLOCK_SALTED_MEAT};
    let mut chests = Chests::new();
    chests.edit(AT, |contents| {
        contents.put_in_slot(HIDE_SLOT, Stack::new(BLOCK_FIBER, 1));
    });
    let mut drying = Drying::new();
    let world = a_world_with_a_rack_at(AT);
    let fires = Fires::new();
    let mut seconds = 0;
    while drying.progress_at(AT) < 0.9 {
        drying.step(&world, &fires, &mut chests, Weather::Clear, 0.5, 1.0);
        seconds += 1;
        assert!(seconds < 3_600, "the grass never dried: {}", drying.progress_at(AT));
    }

    // Between two steps: the grass taken down, the meat hung up.
    chests.edit(AT, |contents| {
        contents.take_slot(HIDE_SLOT);
        contents.put_in_slot(HIDE_SLOT, Stack::new(BLOCK_SALTED_MEAT, 1));
    });
    for _ in 0..STEP_INTERVAL_SECS.ceil() as usize {
        drying.step(&world, &fires, &mut chests, Weather::Clear, 0.5, 1.0);
    }

    let meat = drying.progress_at(AT);
    let cured = chests.contents(AT).count(primitive_shared::types::BLOCK_DRIED_SALTED_MEAT);
    assert!(
        cured == 0 && meat < 0.1,
        "the haunch hung a moment ago is {meat:.2} of the way cured ({cured} came off) after {seconds} s of grass"
    );
}
