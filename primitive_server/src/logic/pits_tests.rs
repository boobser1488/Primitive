use super::*;
use crate::logic::falling::tests::TestWorld;
use primitive_shared::types::{
    BLOCK_BIRCH_LOG, BLOCK_COAL, BLOCK_DIRT, BLOCK_FLINT, BLOCK_JUG, BLOCK_JUG_RAW, BLOCK_STONE, BLOCK_VESSEL,
    BLOCK_VESSEL_RAW,
};

const AT: PitPos = (3, 20, -4);

/// A piece laid out until it is bone-dry: what fires whole.
fn dry(raw: BlockId) -> BlockId {
    primitive_shared::clay::with_dryness(raw, primitive_shared::clay::Dryness::BoneDry)
}

/// A field of dirt with a one-deep hole at `AT`.
fn pit_world() -> TestWorld {
    let world = TestWorld::default();
    for x in AT.0 - 3..=AT.0 + 3 {
        for z in AT.2 - 3..=AT.2 + 3 {
            world.put(x, AT.1 - 1, z, BLOCK_DIRT);
            if (x, z) != (AT.0, AT.2) {
                world.put(x, AT.1, z, BLOCK_DIRT);
            }
        }
    }
    world
}

/// Builds a kiln the way a player does: every right click, in order.
fn build(pits: &mut Pits, world: &TestWorld, pottery: &[BlockId], fibre: u8, logs: u8) {
    for &piece in pottery {
        let outcome = pits.use_kiln(world, AT, Some(piece));
        assert_eq!(outcome.spent, Some(piece), "the pottery was refused: {:?}", outcome.said);
    }
    for _ in 0..fibre {
        let outcome = pits.use_kiln(world, AT, Some(BLOCK_FIBER));
        assert_eq!(outcome.spent, Some(BLOCK_FIBER), "fibre was refused: {:?}", outcome.said);
    }
    for _ in 0..logs {
        let outcome = pits.use_kiln(world, AT, Some(BLOCK_LOG));
        assert_eq!(outcome.spent, Some(BLOCK_LOG), "a log was refused: {:?}", outcome.said);
    }
}

#[test]
fn a_pit_kiln_with_pottery_eight_fibre_and_eight_logs_fires_its_pottery_after_fifteen_minutes_and_not_a_minute_before() {
    let world = pit_world();
    let mut pits = Pits::new();
    build(&mut pits, &world, &[dry(BLOCK_VESSEL_RAW), dry(BLOCK_JUG_RAW)], 8, 8);
    assert_eq!(Stage::of(world.get(AT.0, AT.1, AT.2)), Some(Stage::Logs(8)));

    let lit = pits.use_kiln(&world, AT, Some(BLOCK_FLINT));
    assert_eq!(lit.spent, Some(BLOCK_FLINT), "a strike that lit the kiln did not spend the nodule");
    assert_eq!(Stage::of(world.get(AT.0, AT.1, AT.2)), Some(Stage::Burning), "{:?}", lit.said);

    // Fourteen minutes, in the ticks a server takes and then all at
    // once: neither may fire anything.
    for _ in 0..600 {
        pits.step(&world, 0.05, 64);
    }
    pits.step(&world, PIT_KILN_SECONDS - 60.0 - 30.0, 64);
    assert_eq!(Stage::of(world.get(AT.0, AT.1, AT.2)), Some(Stage::Burning), "it finished a minute early");
    assert_eq!(pits.pottery(AT), [dry(BLOCK_VESSEL_RAW), dry(BLOCK_JUG_RAW)]);

    // The last minute and one tick more: six hundred twentieths of a
    // second summed in floating point come to thirty only to within a
    // rounding, so the kiln may end on the tick after the fifteenth
    // minute -- as it would on a server -- and the test does not bet on
    // which side of the line the rounding fell.
    let stepped = pits.step(&world, 60.0 + 0.05, 64);
    assert_eq!(
        Stage::of(world.get(AT.0, AT.1, AT.2)),
        Some(Stage::Pottery { pieces: 2, fired: true }),
        "fifteen minutes went by and nothing was fired"
    );
    assert_eq!(stepped.changes.len(), 1, "the fired kiln was not announced");
    assert_eq!(pits.pottery(AT), [BLOCK_VESSEL, BLOCK_JUG]);

    // The fibre and the logs are gone, and the pots come out by hand.
    let first = pits.use_kiln(&world, AT, None);
    assert_eq!(first.returned, Some(BLOCK_JUG));
    let second = pits.use_kiln(&world, AT, None);
    assert_eq!(second.returned, Some(BLOCK_VESSEL));
    assert_eq!(world.get(AT.0, AT.1, AT.2), BLOCK_AIR, "the empty pit is not a hole again");
}

/// Builds a full kiln of `pottery` and `logs`, lights it and lets it
/// burn its whole time; answers the news it ended with.
fn fire(pits: &mut Pits, world: &TestWorld, pottery: &[BlockId], logs: BlockId) -> &'static str {
    for &piece in pottery {
        pits.use_kiln(world, AT, Some(piece));
    }
    for _ in 0..FIBRE_NEEDED {
        pits.use_kiln(world, AT, Some(BLOCK_FIBER));
    }
    for _ in 0..LOGS_NEEDED {
        let laid = pits.use_kiln(world, AT, Some(logs));
        assert_eq!(laid.spent, Some(logs), "{:?}", laid.said);
    }
    pits.use_kiln(world, AT, Some(BLOCK_FLINT));
    let stepped = pits.step(world, PIT_KILN_SECONDS + 1.0, 64);
    stepped.news.last().map(|&(_, news)| news).expect("the kiln said nothing when it finished")
}

#[test]
fn four_wet_pots_in_a_pit_kiln_come_out_with_some_cracked_and_four_dry_ones_all_whole() {
    // The player's words: fire it wet and "some of it" cracks -- not
    // none and not all. The rolls are a hash of the pit, so this pit
    // always answers the same, and the count is checked against what
    // the same rolls say of each piece.
    let world = pit_world();
    let mut pits = Pits::new();
    let wet = [BLOCK_VESSEL_RAW; 4];
    let news = fire(&mut pits, &world, &wet, BLOCK_LOG);
    let whole = (1..=4).filter(|&i| !primitive_shared::clay::cracks(BLOCK_VESSEL_RAW, pit_roll(AT, i))).count();
    assert!(whole > 0 && whole < 4, "this pit's dice crack {} of 4: pick another AT for the test", 4 - whole);
    assert_eq!(pits.pottery(AT), vec![BLOCK_VESSEL; whole].as_slice(), "the cracked pots were not the ones the dice said");
    assert!(news.contains("cracked"), "nobody was told the pots cracked: {news}");

    let world = pit_world();
    let mut pits = Pits::new();
    let news = fire(&mut pits, &world, &[dry(BLOCK_VESSEL_RAW); 4], BLOCK_LOG);
    assert_eq!(pits.pottery(AT), [BLOCK_VESSEL; 4], "a bone-dry pot cracked");
    assert!(!news.contains("cracked"), "{news}");
}

#[test]
fn a_pit_kiln_laid_with_green_logs_burns_its_time_and_fires_nothing() {
    let world = pit_world();
    let mut pits = Pits::new();
    let green = primitive_shared::wood::green(BLOCK_LOG);
    let news = fire(&mut pits, &world, &[dry(BLOCK_VESSEL_RAW)], green);
    assert_eq!(pits.pottery(AT), [dry(BLOCK_VESSEL_RAW)], "green wood fired a pot");
    assert_eq!(Stage::of(world.get(AT.0, AT.1, AT.2)), Some(Stage::Pottery { pieces: 1, fired: false }));
    assert!(news.contains("green"), "the player was not told why: {news}");
}

#[test]
fn green_logs_in_a_pile_season_in_dry_weather_and_wait_in_the_rain() {
    let mut pits = Pits::new();
    let at = (0, 20, 0);
    let green = primitive_shared::wood::green(BLOCK_LOG);
    pits.piles.insert(at, Pile { logs: vec![green, green], burn: None });
    assert_eq!(pits.green_piles(), vec![at]);
    let every = u64::from(primitive_shared::wood::SEASONS_EVERY_IN_A_PILE);
    // Raining: the caller leaves it out of `dry`, and nothing moves.
    for step in 1..=every * 4 {
        pits.season_piles(step, &[]);
    }
    assert_eq!(pits.piles[&at].logs, vec![green, green], "the rain seasoned the pile");
    // Dry: a stage on each step the clock says, three to seasoned.
    for step in 1..=every * u64::from(primitive_shared::wood::GREENEST) {
        pits.season_piles(step, &[at]);
    }
    assert_eq!(pits.piles[&at].logs, vec![BLOCK_LOG, BLOCK_LOG], "three days in a pile did not season it");
    assert!(pits.green_piles().is_empty());
    // ...and what the pile gives back is the seasoned wood.
    assert_eq!(pits.broken(at, log_pile(2)), vec![(BLOCK_LOG, 1), (BLOCK_LOG, 1)]);
}

#[test]
fn a_pit_kiln_cannot_be_lit_with_seven_logs() {
    let world = pit_world();
    let mut pits = Pits::new();
    build(&mut pits, &world, &[BLOCK_VESSEL_RAW], 8, 7);
    let struck = pits.use_kiln(&world, AT, Some(BLOCK_FLINT));
    assert_eq!(Stage::of(world.get(AT.0, AT.1, AT.2)), Some(Stage::Logs(7)), "seven logs caught");
    assert!(struck.said.is_some_and(|said| said.numbers.contains(&7)), "the refusal did not say how many");
    // ...and fibre short is the same refusal one step earlier: logs do
    // not go onto seven fibre at all.
    let world = pit_world();
    let mut pits = Pits::new();
    build(&mut pits, &world, &[BLOCK_VESSEL_RAW], 7, 0);
    assert_eq!(pits.use_kiln(&world, AT, Some(BLOCK_LOG)).spent, None, "a log went onto seven fibre");
}

#[test]
fn a_kiln_whose_pit_is_not_enclosed_cannot_be_lit() {
    let world = pit_world();
    let mut pits = Pits::new();
    build(&mut pits, &world, &[BLOCK_VESSEL_RAW], 8, 8);
    // A wall dug away after the logs went on.
    world.put(AT.0 + 1, AT.1, AT.2, BLOCK_AIR);
    let struck = pits.use_kiln(&world, AT, Some(BLOCK_FLINT));
    assert_eq!(Stage::of(world.get(AT.0, AT.1, AT.2)), Some(Stage::Logs(8)), "an open pit caught");
    assert_eq!(struck.said.map(|said| said.what), Some(pit::Breach::Wall.says()));

    // And pottery never goes into a hole with a side open to begin with.
    let open = pit_world();
    open.put(AT.0, AT.1, AT.2 + 1, BLOCK_AIR);
    let mut pits = Pits::new();
    assert_eq!(pits.use_kiln(&open, AT, Some(BLOCK_VESSEL_RAW)).spent, None);
}

#[test]
fn rain_puts_out_an_open_pit_kiln_and_a_roof_two_up_keeps_it_burning() {
    let world = pit_world();
    let mut pits = Pits::new();
    build(&mut pits, &world, &[BLOCK_VESSEL_RAW], 8, 8);
    pits.use_kiln(&world, AT, Some(BLOCK_FLINT));
    pits.set_weather(Weather::Rain);
    let mut news = Vec::new();
    for _ in 0..30 {
        news.extend(pits.step(&world, 1.0, 64).news);
    }
    assert_eq!(
        Stage::of(world.get(AT.0, AT.1, AT.2)),
        Some(Stage::Pottery { pieces: 1, fired: false }),
        "the rain did not put it out, or fired the pottery"
    );
    assert!(news.iter().any(|(_, said)| said.contains("rain")), "nobody was told why");
    assert_eq!(pits.pottery(AT), [BLOCK_VESSEL_RAW], "the pottery was lost with the fire");

    let roofed = pit_world();
    roofed.put(AT.0, AT.1 + 2, AT.2, BLOCK_STONE);
    let mut pits = Pits::new();
    build(&mut pits, &roofed, &[BLOCK_VESSEL_RAW], 8, 8);
    pits.use_kiln(&roofed, AT, Some(BLOCK_FLINT));
    pits.set_weather(Weather::Storm);
    for _ in 0..60 {
        pits.step(&roofed, 1.0, 64);
    }
    assert_eq!(Stage::of(roofed.get(AT.0, AT.1, AT.2)), Some(Stage::Burning), "a roof kept no rain off");
}

#[test]
fn taking_a_wall_away_from_a_burning_kiln_puts_it_out() {
    let world = pit_world();
    let mut pits = Pits::new();
    build(&mut pits, &world, &[BLOCK_VESSEL_RAW], 8, 8);
    pits.use_kiln(&world, AT, Some(BLOCK_FLINT));
    pits.step(&world, 100.0, 64);
    world.put(AT.0, AT.1 - 1, AT.2, BLOCK_AIR);
    let stepped = pits.step(&world, 0.05, 64);
    assert_eq!(Stage::of(world.get(AT.0, AT.1, AT.2)), Some(Stage::Pottery { pieces: 1, fired: false }));
    assert!(!stepped.news.is_empty(), "it went out without a word");
}

#[test]
fn a_burning_pit_kiln_survives_a_save_with_its_remaining_time() {
    let dir = std::env::temp_dir().join(format!("primitive-pits-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let world = pit_world();
    let mut pits = Pits::new();
    build(&mut pits, &world, &[dry(BLOCK_VESSEL_RAW), dry(BLOCK_JUG_RAW)], 8, 8);
    pits.use_kiln(&world, AT, Some(BLOCK_FLINT));
    // Part of the way through: a third of the burn and a half-second over,
    // so what is saved is no round number.
    pits.step(&world, PIT_KILN_SECONDS / 3.0 + 0.5, 64);
    let left = pits.kiln_seconds_left(AT).expect("burning");
    assert!(left > 0.0 && left < PIT_KILN_SECONDS, "a third of the way through left {left}");
    assert!(pits.is_dirty(), "a burning kiln would not be written");
    assert_eq!(pits.save(&dir).expect("save"), 1);

    let mut restored = Pits::new();
    assert_eq!(restored.load(&dir).expect("load"), 1);
    assert_eq!(restored.kiln_seconds_left(AT), Some(left), "the kiln came back with another whole burn");
    assert_eq!(restored.pottery(AT), [dry(BLOCK_VESSEL_RAW), dry(BLOCK_JUG_RAW)], "the pottery forgot how dry it was");
    restored.step(&world, left + 0.1, 64);
    assert_eq!(restored.pottery(AT), [BLOCK_VESSEL, BLOCK_JUG], "the restored kiln never finished");
    let _ = std::fs::remove_dir_all(&dir);
}

/// **A save from when both burnt an hour keeps what it had left, up to a
/// whole burn of today's.** A kiln saved five minutes from done comes back
/// five minutes from done and is fired when they are up, not a second
/// before; one saved twenty minutes from done -- longer than any burn now --
/// comes back with a whole burn; a log pile the same, by its own length.
#[test]
fn a_burn_saved_under_the_hour_comes_back_with_what_it_had_left_up_to_a_whole_burn() {
    let dir = std::env::temp_dir().join(format!("primitive-pits-hour-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    // A real burning kiln in the world at `AT`, for the loaded map to time.
    let world = pit_world();
    let mut builder = Pits::new();
    build(&mut builder, &world, &[dry(BLOCK_VESSEL_RAW)], 8, 8);
    builder.use_kiln(&world, AT, Some(BLOCK_FLINT));
    assert_eq!(Stage::of(world.get(AT.0, AT.1, AT.2)), Some(Stage::Burning));

    let logs = || vec![BLOCK_LOG; LOGS_NEEDED as usize];
    let far = (AT.0 + 10, AT.1, AT.2);
    let pile = (AT.0 + 20, AT.1, AT.2);
    let old = SaveFile {
        version: SAVE_FORMAT_VERSION,
        kilns: vec![
            (AT, Kiln { pottery: vec![dry(BLOCK_VESSEL_RAW)], logs: logs(), burn: Some(Burn { left: 5.0 * 60.0, wet: 0.0 }) }),
            (far, Kiln { pottery: vec![dry(BLOCK_JUG_RAW)], logs: logs(), burn: Some(Burn { left: 20.0 * 60.0, wet: 0.0 }) }),
        ],
        piles: vec![(pile, Pile { logs: logs(), burn: Some(PileBurn { left: 55.0 * 60.0, open: 0.0 }) })],
    };
    std::fs::write(Pits::save_path(&dir), bincode::serialize(&old).expect("serialize")).expect("write");

    let mut pits = Pits::new();
    assert_eq!(pits.load(&dir).expect("an old pits.bin did not load"), 3);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(pits.kiln_seconds_left(AT), Some(5.0 * 60.0), "five minutes left came back changed");
    assert_eq!(pits.kiln_seconds_left(far), Some(PIT_KILN_SECONDS), "twenty minutes left came back as more than a burn");
    assert_eq!(pits.pile_seconds_left(pile), Some(CHARCOAL_SECONDS), "fifty-five minutes left came back as more than a burn");

    // ...and the kiln five minutes from done is done in five minutes.
    pits.step(&world, 5.0 * 60.0 - 1.0, 64);
    assert_eq!(Stage::of(world.get(AT.0, AT.1, AT.2)), Some(Stage::Burning), "it finished early");
    pits.step(&world, 1.1, 64);
    assert_eq!(pits.pottery(AT), [BLOCK_VESSEL], "the kiln saved five minutes from done never finished");
}

#[test]
fn a_kiln_broken_before_it_is_lit_gives_back_everything_that_went_in() {
    let world = pit_world();
    let mut pits = Pits::new();
    build(&mut pits, &world, &[BLOCK_VESSEL_RAW], 8, 0);
    pits.use_kiln(&world, AT, Some(BLOCK_BIRCH_LOG));
    pits.use_kiln(&world, AT, Some(BLOCK_LOG));
    let mut spilled = pits.broken(AT, world.get(AT.0, AT.1, AT.2));
    spilled.sort();
    let mut wanted = vec![(BLOCK_VESSEL_RAW, 1), (BLOCK_FIBER, 8), (BLOCK_BIRCH_LOG, 1), (BLOCK_LOG, 1)];
    wanted.sort();
    assert_eq!(spilled, wanted);
    assert!(pits.pottery(AT).is_empty());
}

/// A field of dirt with a hole `width` long at `AT`, piled with logs.
fn pile_world(width: i32, logs: u8) -> TestWorld {
    let world = pit_world();
    for dx in 0..width {
        world.put(AT.0 + dx, AT.1, AT.2, log_pile(logs));
    }
    world
}

#[test]
fn a_covered_log_pile_becomes_charcoal_and_an_uncovered_one_burns_to_ash() {
    let covered = pile_world(1, 8);
    let mut pits = Pits::new();
    pits.use_pile(&covered, AT, Some(BLOCK_FLINT));
    assert_eq!(covered.get(AT.0, AT.1, AT.2), log_pile_lit(8));
    // Struck on its open top, then covered well inside the grace.
    pits.step(&covered, 5.0, 64);
    covered.put(AT.0, AT.1 + 1, AT.2, BLOCK_DIRT);
    pits.step(&covered, CHARCOAL_SECONDS - 60.0, 64);
    assert_eq!(covered.get(AT.0, AT.1, AT.2), log_pile_lit(8), "it finished early");
    pits.step(&covered, 60.0, 64);
    assert_eq!(pit::charcoal_in(covered.get(AT.0, AT.1, AT.2)), Some(4), "eight logs made the wrong charcoal");
    assert_eq!(primitive_shared::types::block_drop(covered.get(AT.0, AT.1, AT.2)), Some(BLOCK_COAL));
    assert_eq!(primitive_shared::types::block_drop_count(covered.get(AT.0, AT.1, AT.2)), 4);

    let open = pile_world(1, 8);
    let mut pits = Pits::new();
    pits.use_pile(&open, AT, Some(BLOCK_FLINT));
    let mut news = Vec::new();
    for _ in 0..(OPEN_PILE_SECONDS as i32 + 2) {
        news.extend(pits.step(&open, 1.0, 64).news);
    }
    assert_eq!(open.get(AT.0, AT.1, AT.2), BLOCK_ASH, "an open pile made charcoal");
    assert!(news.iter().any(|(_, said)| said.contains("ash")), "nobody was told why");
}

#[test]
fn lighting_one_pile_lights_the_piles_it_touches() {
    let world = pile_world(3, 4);
    let mut pits = Pits::new();
    let outcome = pits.use_pile(&world, AT, Some(BLOCK_FLINT));
    assert_eq!(outcome.wrote.len(), 3, "the strike did not spread through the pit");
    for dx in 0..3 {
        assert_eq!(world.get(AT.0 + dx, AT.1, AT.2), log_pile_lit(4));
    }
}

#[test]
fn a_pile_takes_logs_up_to_eight_and_gives_back_the_kinds_that_went_in() {
    let world = pit_world();
    let mut pits = Pits::new();
    assert_eq!(pits.lay_pile(&world, AT, Some(BLOCK_BIRCH_LOG)).spent, Some(BLOCK_BIRCH_LOG));
    for _ in 1..PILE_LOGS_MAX {
        assert_eq!(pits.use_pile(&world, AT, Some(BLOCK_LOG)).spent, Some(BLOCK_LOG));
    }
    assert_eq!(pits.use_pile(&world, AT, Some(BLOCK_LOG)).spent, None, "a ninth log went in");
    let spilled = pits.broken(AT, world.get(AT.0, AT.1, AT.2));
    assert_eq!(spilled.len(), 8);
    assert_eq!(spilled[0], (BLOCK_BIRCH_LOG, 1));
}

#[test]
fn a_burning_kiln_the_world_was_born_with_is_timed_rather_than_ignored() {
    let world = pit_world();
    world.put(AT.0, AT.1, AT.2, Stage::Burning.block());
    let mut pits = Pits::new();
    pits.stock_kiln(AT, &[BLOCK_VESSEL_RAW]);
    pits.on_block_changed(AT.0, AT.1, AT.2);
    pits.step(&world, 1.0, 64);
    assert!(pits.kiln_seconds_left(AT).is_some_and(|left| left < PIT_KILN_SECONDS));
}
