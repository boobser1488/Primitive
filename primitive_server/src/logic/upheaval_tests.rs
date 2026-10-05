use super::*;
use crate::logic::falling::tests::TestWorld;
use primitive_shared::types::{BLOCK_LOG, BLOCK_PROP, BLOCK_STONE};

const SEED: u32 = 20261001;
const DAY: f32 = 1800.0;

fn flat(_: i32, _: i32) -> i32 {
    20
}
fn untouched(_: i32, _: i32, _: i32) -> bool {
    false
}

/// A steep bare hillside: turf over dirt, a crown at y 20 for x <= 0,
/// falling away to y 12 for x >= 1, stone under everything.
fn hillside() -> TestWorld {
    let world = TestWorld::default();
    for x in -12..=12 {
        for z in -12..=12 {
            let top = if x <= 0 { 20 } else { 12 };
            for y in 0..=top {
                let block = if y == top {
                    BLOCK_GRASS
                } else if y + 4 >= top {
                    BLOCK_DIRT
                } else {
                    BLOCK_STONE
                };
                world.put(x, y, z, block);
            }
        }
    }
    world
}

fn ground(world: &TestWorld) -> Ground<'_> {
    Ground { world, height: &flat, edited: &untouched }
}

/// Runs the ground forward an hour at a time for `hours`, looking every
/// second of the last few of each, and collects every message told.
fn run(upheaval: &mut Upheaval, world: &TestWorld, from_day: f32, hours: usize) -> (Vec<(f32, Told)>, Vec<BlockChange>) {
    let mut falling = FallingBlocks::new();
    let mut told = Vec::new();
    let mut changes = Vec::new();
    let g = ground(world);
    let around = [(0, 20, 0)];
    for hour in 0..hours {
        for tick in 0..4 {
            let day = from_day + hour as f32 / 24.0 + tick as f32 / 96.0;
            upheaval.set_soak(1.0);
            let out = upheaval.pass(&g, &mut falling, &around, 1, day, Weather::Storm, DAY, 0.1);
            told.extend(out.told.into_iter().map(|t| (day, t)));
            changes.extend(out.changes);
            changes.extend(falling.ground_all(world));
        }
    }
    (told, changes)
}

#[test]
fn a_soaked_bare_slope_slides_and_the_earth_lands_below() {
    let world = hillside();
    let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
    let (told, _) = run(&mut upheaval, &world, 20.0, 24 * 40);
    let slides = told.iter().filter(|(_, t)| t.kind == Kind::Landslide && t.stage == Stage::Event).count();
    assert!(slides > 0, "forty soaked days on a bare cliff and it never slid");
    // Something lies on the low ground in front of the cliff that was
    // not there: the spoil.
    let landed = (-12..=12).any(|z| (1..=3).any(|x| world.get(x, 13, z) == BLOCK_DIRT));
    assert!(landed, "the slope went and nothing landed below it");
}

#[test]
fn the_warning_always_comes_before_the_slide() {
    let world = hillside();
    let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
    let (told, _) = run(&mut upheaval, &world, 20.0, 24 * 40);
    let mut events = 0;
    for (day, event) in told.iter().filter(|(_, t)| t.stage == Stage::Event) {
        events += 1;
        let lead = match event.kind {
            Kind::Landslide => SLIDE_LEAD_DAYS,
            Kind::CaveIn => CAVE_LEAD_DAYS,
            Kind::Quake => QUAKE_LEAD_SECONDS / DAY,
        };
        let warned = told.iter().any(|(warned_at, w)| {
            w.stage == Stage::Warning
                && w.kind == event.kind
                && (w.at.0 - event.at.0).abs() < 0.01
                && (w.at.2 - event.at.2).abs() < 0.01
                && day - warned_at >= lead * 0.75
        });
        assert!(warned, "{:?} at {:?} on day {day} came with no warning before it", event.kind, event.at);
    }
    assert!(events > 0, "nothing happened to check");
}

#[test]
fn trees_on_the_slope_mean_fewer_slides_from_the_same_dice() {
    let count = |wooded: bool| {
        let world = hillside();
        if wooded {
            for z in (-12..=12).step_by(3) {
                for x in [-3, -1] {
                    for y in 21..=24 {
                        world.put(x, y, z, BLOCK_LOG);
                    }
                }
            }
        }
        let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
        let (told, _) = run(&mut upheaval, &world, 20.0, 24 * 60);
        told.iter().filter(|(_, t)| t.kind == Kind::Landslide && t.stage == Stage::Warning).count()
    };
    let (bare, wooded) = (count(false), count(true));
    assert!(bare > 0, "the bare slope never even warned");
    assert!(wooded < bare, "the wooded slope warned {wooded} times, the bare one {bare}");
}

#[test]
fn the_same_seed_and_hours_move_the_same_ground() {
    let first = {
        let world = hillside();
        let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
        run(&mut upheaval, &world, 20.0, 24 * 20).0
    };
    let second = {
        let world = hillside();
        let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
        run(&mut upheaval, &world, 20.0, 24 * 20).0
    };
    assert_eq!(first, second, "two runs of one world disagreed about what the ground did");
    assert!(!first.is_empty());
}

#[test]
fn a_world_set_to_off_never_moves_or_warns() {
    let world = hillside();
    let mut upheaval = Upheaval::new(SEED, Frequency::Off);
    let (told, changes) = run(&mut upheaval, &world, 20.0, 24 * 40);
    assert!(told.is_empty(), "a world set to off told {told:?}");
    assert!(changes.is_empty());
}

/// A hall four wide in stone, dug: floor at y 10, two high, roof at 12.
fn hall() -> TestWorld {
    let world = TestWorld::default();
    for x in -10..=10 {
        for z in -10..=10 {
            for y in 0..=20 {
                world.put(x, y, z, BLOCK_STONE);
            }
        }
    }
    for x in 0..4 {
        for z in -6..=6 {
            world.put(x, 10, z, BLOCK_AIR);
            world.put(x, 11, z, BLOCK_AIR);
        }
    }
    world
}

fn dig_the_hall(upheaval: &mut Upheaval) {
    for x in 0..4 {
        for z in -6..=6 {
            upheaval.on_block_changed(x, 11, z);
        }
    }
}

#[test]
fn a_hall_at_the_limit_creaks_and_then_its_roof_comes_down() {
    let world = hall();
    let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
    dig_the_hall(&mut upheaval);
    let (told, _) = run(&mut upheaval, &world, 20.0, 24 * 30);
    let warned = told.iter().position(|(_, t)| t.kind == Kind::CaveIn && t.stage == Stage::Warning);
    let fell = told.iter().position(|(_, t)| t.kind == Kind::CaveIn && t.stage == Stage::Event);
    let (Some(warned), Some(fell)) = (warned, fell) else {
        panic!("a four-wide hall stood a month without a creak: {told:?}");
    };
    assert!(warned < fell, "the roof fell before the dust came off it");
    let open_roof = (0..4).any(|x| (-6..=6).any(|z| world.get(x, 12, z) == BLOCK_AIR));
    assert!(open_roof, "the roof was said to have fallen and is all there");
}

#[test]
fn props_hold_a_roof_that_is_creaking() {
    let world = hall();
    // A prop down the middle of the hall, every few cells: the span is
    // two either side and nothing is strained.
    for z in -6..=6 {
        world.put(2, 10, z, BLOCK_PROP);
    }
    let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
    dig_the_hall(&mut upheaval);
    let (told, _) = run(&mut upheaval, &world, 20.0, 24 * 30);
    assert!(
        !told.iter().any(|(_, t)| t.kind == Kind::CaveIn),
        "a propped hall creaked: {:?}",
        told.iter().find(|(_, t)| t.kind == Kind::CaveIn)
    );
    assert!((0..4).all(|x| (-6..=6).all(|z| world.get(x, 12, z) == BLOCK_STONE)));
}

#[test]
fn a_prop_set_while_the_dust_falls_saves_the_roof() {
    let world = hall();
    let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
    dig_the_hall(&mut upheaval);
    let mut falling = FallingBlocks::new();
    let g = ground(&world);
    let around = [(0, 20, 0)];
    // Run until the first creak, then prop the whole hall.
    let mut day = 20.0;
    let mut creaked = false;
    for _ in 0..(24 * 60) {
        let out = upheaval.pass(&g, &mut falling, &around, 1, day, Weather::Clear, DAY, 1.0);
        if out.told.iter().any(|t| t.kind == Kind::CaveIn && t.stage == Stage::Warning) {
            creaked = true;
            break;
        }
        day += 1.0 / 24.0;
    }
    assert!(creaked, "the hall never creaked to be propped");
    for z in -6..=6 {
        world.put(2, 10, z, BLOCK_PROP);
    }
    for _ in 0..8 {
        day += 1.0 / 48.0;
        let out = upheaval.pass(&g, &mut falling, &around, 1, day, Weather::Clear, DAY, 1.0);
        assert!(
            !out.told.iter().any(|t| t.kind == Kind::CaveIn && t.stage == Stage::Event),
            "the roof fell on the props"
        );
    }
    assert!((0..4).all(|x| (-6..=6).all(|z| world.get(x, 12, z) == BLOCK_STONE)));
}

#[test]
fn a_hall_one_short_of_the_limit_never_creaks() {
    let world = hall();
    for z in -6..=6 {
        world.put(3, 10, z, BLOCK_STONE);
        world.put(3, 11, z, BLOCK_STONE);
    }
    let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
    dig_the_hall(&mut upheaval);
    let (told, _) = run(&mut upheaval, &world, 20.0, 24 * 60);
    assert!(!told.iter().any(|(_, t)| t.kind == Kind::CaveIn), "a three-wide hall creaked");
}

#[test]
fn a_quake_rumbles_first_and_then_shakes_and_both_are_felt_by_distance() {
    let world = hillside();
    let mut upheaval = Upheaval::new(SEED, Frequency::Rare);
    let g = ground(&world);
    let around = [(0, 20, 0), (60, 12, 0)];
    let start = upheaval.start_quake(&g, &around, (0, 0), 0.8, 20.0, DAY);
    let rumble = start.told.iter().find(|t| t.kind == Kind::Quake).expect("no rumble");
    assert_eq!(rumble.stage, Stage::Warning);
    let mut falling = FallingBlocks::new();
    // Twelve seconds of rumble is this much of a day.
    let early = upheaval.pass(&g, &mut falling, &around, 1, 20.0 + 1.0 / DAY, Weather::Clear, DAY, 1.0);
    assert!(!early.told.iter().any(|t| t.stage == Stage::Event), "it shook before the rumble had run");
    let later = upheaval.pass(&g, &mut falling, &around, 1, 20.0 + 13.0 / DAY, Weather::Clear, DAY, 1.0);
    let shake = later.told.iter().find(|t| t.kind == Kind::Quake && t.stage == Stage::Event).expect("it never shook");
    let near = for_listener(shake, (0.5, 21.0, 0.5)).expect("the near player felt nothing");
    let far = for_listener(shake, (60.5, 13.0, 0.5)).expect("the far player felt nothing");
    assert!(near.strength > far.strength, "felt {} near and {} far", near.strength, far.strength);
    assert!(for_listener(shake, (1000.0, 13.0, 0.0)).is_none(), "a quake was felt a kilometre off");
}

#[test]
fn a_quake_breaks_rock_off_a_natural_cliff_and_not_off_a_wall() {
    // A stone cliff: stone to 20 for x <= 0, to 12 beyond.
    let world = TestWorld::default();
    for x in -40..=40 {
        for z in -40..=40 {
            let top = if x <= 0 { 20 } else { 12 };
            for y in 0..=top {
                world.put(x, y, z, BLOCK_STONE);
            }
        }
    }
    let g = ground(&world);
    let mut upheaval = Upheaval::new(SEED, Frequency::Rare);
    let around = [(0, 20, 0)];
    upheaval.start_quake(&g, &around, (0, 0), 1.0, 20.0, DAY);
    let mut falling = FallingBlocks::new();
    let out = upheaval.pass(&g, &mut falling, &around, 1, 20.0 + 13.0 / DAY, Weather::Clear, DAY, 1.0);
    let fallen = out.changes.iter().filter(|c| c.block_id == BLOCK_AIR && c.global_x == 0).count();
    assert!(fallen > 0, "a quake by a stone cliff shook nothing off it");

    // The same cliff, every cell of it somebody's: nothing comes off.
    let world = TestWorld::default();
    for x in -40..=40 {
        for z in -40..=40 {
            let top = if x <= 0 { 20 } else { 12 };
            for y in 0..=top {
                world.put(x, y, z, BLOCK_STONE);
            }
        }
    }
    let everything = |_: i32, _: i32, _: i32| true;
    let g = Ground { world: &world, height: &flat, edited: &everything };
    let mut upheaval = Upheaval::new(SEED, Frequency::Rare);
    upheaval.start_quake(&g, &around, (0, 0), 1.0, 20.0, DAY);
    let out = upheaval.pass(&g, &mut falling, &around, 1, 20.0 + 13.0 / DAY, Weather::Clear, DAY, 1.0);
    assert!(
        out.changes.iter().all(|c| c.global_x != 0 || c.block_id != BLOCK_AIR),
        "a quake broke a built wall: {:?}",
        out.changes
    );
}

#[test]
fn a_second_quakes_crack_runs_on_through_the_first_and_stops_at_a_field() {
    // A meadow of turf over earth.
    let world = TestWorld::default();
    for x in -30..=30 {
        for z in -30..=30 {
            for y in 0..=9 {
                world.put(x, y, z, BLOCK_DIRT);
            }
            world.put(x, 10, z, BLOCK_GRASS);
        }
    }
    // Every cell anything ever wrote reads as edited, as the server's
    // world does -- which is the whole of what went wrong.
    let written = std::cell::RefCell::new(HashSet::new());
    let edited = |x: i32, y: i32, z: i32| written.borrow().contains(&(x, y, z));
    let height = |_: i32, _: i32| 10;
    let g = Ground { world: &world, height: &height, edited: &edited };
    let mut first = Vec::new();
    crack(&g, (0, -12), (0.0, 1.0), 24, &mut first);
    written.borrow_mut().extend(first.iter().map(|c| (c.global_x, c.global_y, c.global_z)));
    let mut second = Vec::new();
    crack(&g, (-12, 0), (1.0, 0.0), 24, &mut second);
    let across = second.iter().filter(|c| c.block_id == BLOCK_AIR).map(|c| c.global_x).max();
    assert!(across.is_some_and(|x| x > 4), "the second crack stopped at the first: it reached {across:?}");

    // ...and a field in its way stops it short.
    for x in 3..=6 {
        world.put(x, 10, 8, primitive_shared::types::BLOCK_FARMLAND);
    }
    let mut third = Vec::new();
    crack(&g, (-12, 8), (1.0, 0.0), 24, &mut third);
    assert!(
        third.iter().all(|c| c.global_x < 2),
        "the crack ran into a field: {:?}",
        third.iter().map(|c| c.global_x).max()
    );
}

#[test]
fn a_slide_does_not_take_the_ground_from_under_a_building() {
    let world = hillside();
    // A plank floor laid over the whole crown.
    for x in -12..=0 {
        for z in -12..=12 {
            world.put(x, 21, z, primitive_shared::types::BLOCK_PLANKS);
        }
    }
    let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
    let (told, _) = run(&mut upheaval, &world, 20.0, 24 * 40);
    assert!(told.iter().all(|(_, t)| t.kind != Kind::Landslide), "earth slid out from under a floor");
}

#[test]
fn warnings_and_watched_roofs_survive_a_restart() {
    let world = hall();
    let mut upheaval = Upheaval::new(SEED, Frequency::Lifelike);
    dig_the_hall(&mut upheaval);
    let mut falling = FallingBlocks::new();
    let g = ground(&world);
    upheaval.pass(&g, &mut falling, &[(0, 20, 0)], 1, 20.0, Weather::Clear, DAY, 1.0);
    upheaval.pending.push(Pending {
        kind: Kind::Landslide,
        at: (1, 2, 3),
        due: 21.5,
        block: BLOCK_DIRT,
        toward: (1, 0),
        rolled: 0.001,
        magnitude: 0.0,
        seconds: 0.0,
        cracks: false,
        spring: false,
        torn: vec![(0, 2, 3), (-1, 2, 3)],
    });
    let dir = std::env::temp_dir().join(format!("primitive-upheaval-{}", std::process::id()));
    upheaval.save(&dir).expect("saved");
    // A world set to "rare", and an operator's `/events lifelike` on it.
    upheaval.configured = Frequency::Rare;
    upheaval.set_frequency(Frequency::Lifelike);
    upheaval.save(&dir).expect("saved again");
    // The same world, its setting unchanged: the operator's choice holds.
    let mut back = Upheaval::new(SEED, Frequency::Rare);
    back.load(&dir).expect("loaded");
    // ...and a world whose setting has since been changed to "off" is
    // off, whatever the operator once chose.
    let mut changed = Upheaval::new(SEED, Frequency::Off);
    changed.load(&dir).expect("loaded");
    assert_eq!(changed.frequency(), Frequency::Off, "a choice from the file beat the world's changed setting");
    assert_eq!(changed.frequency_source(), "the world's settings");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(back.pending, upheaval.pending);
    assert_eq!(back.strained, upheaval.strained);
    assert_eq!(back.last_window, upheaval.last_window);
    assert_eq!(back.frequency(), Frequency::Lifelike, "an operator's /events did not outlive the restart");
    assert_eq!(back.frequency_source(), "an operator's /events, saved with the world");
    assert!(!back.strained.is_empty(), "the dug hall was not being watched");
}
