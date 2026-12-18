use super::*;
use primitive_shared::food::{rot_stage, ROT_STEPS_PER_DAY};
use primitive_shared::types::{
    block_kind, BLOCK_BREAD, BLOCK_COOKED_MEAT, BLOCK_DRIED_MEAT, BLOCK_GRAIN, BLOCK_RAW_MEAT,
    BLOCK_ROTTEN, BLOCK_STONE,
};
use std::time::Instant;

const AT: ChestPos = (3, 40, -9);

/// A mild evening: warm enough that nothing keeps.
fn mild() -> Ambient {
    Ambient {
        temperature_c: 18.0,
        ..Ambient::default()
    }
}

/// Hard frost.
fn freezing() -> Ambient {
    Ambient {
        temperature_c: -6.0,
        ..Ambient::default()
    }
}

fn a_day_of_steps_from(inventory: &mut Inventory, step: &mut u64) {
    for _ in 0..ROT_STEPS_PER_DAY {
        *step += 1;
        Rot::age_inventory(inventory, *step);
    }
}

#[test]
fn a_pack_of_raw_meat_left_for_a_day_is_a_pack_of_rot() {
    let mut step = 0u64;
    // The headline promise, and the one the constants in `food`
    // were chosen backwards from.
    let mut pack = Inventory::new();
    pack.put_in_slot(2, Stack::new(BLOCK_RAW_MEAT, 5));
    pack.put_in_slot(7, Stack::new(BLOCK_STONE, 12));

    // Part way through the day it is older meat, in the same slot,
    // at the same count -- not rot yet, and not moved.
    assert!(Rot::age_inventory(&mut pack, 0));
    let older = pack.block_in(2).expect("still in its slot");
    assert_eq!(block_kind(older), BLOCK_RAW_MEAT, "it went off after one step");
    assert!(rot_stage(older) > 0, "a step passed and nothing aged");
    assert_eq!(pack.count_in(2), 5);

    for _ in 1..ROT_STEPS_PER_DAY {
        Rot::age_inventory(&mut pack, 0);
    }
    assert_eq!(pack.block_in(2), Some(BLOCK_ROTTEN), "a day passed and it is not rot");
    assert_eq!(pack.count_in(2), 5, "the count changed on the way to rot");
    assert_eq!(pack.count(BLOCK_RAW_MEAT), 0);
    // ...and the stone beside it is stone.
    assert_eq!(pack.block_in(7), Some(BLOCK_STONE));
    assert_eq!(pack.count_in(7), 12);
    // Rot is the end: another day changes nothing.
    a_day_of_steps_from(&mut pack, &mut step);
    assert_eq!(pack.block_in(2), Some(BLOCK_ROTTEN));
    assert!(!Rot::age_inventory(&mut pack, 0), "a pack of rot and stone reported a change");
}

#[test]
fn a_chest_in_the_cold_keeps_meat() {
    // The decision the mechanic exists to create: where the chest
    // is matters. A frozen chest is a larder; a mild one is not.
    let mut chests = Chests::new();
    chests.edit(AT, |contents| {
        contents.put_in_slot(0, Stack::new(BLOCK_RAW_MEAT, 4));
    });
    for _ in 0..ROT_STEPS_PER_DAY * 3 {
        let changed = Rot::age_chests(&mut chests, 0, |_| Some(freezing()));
        assert!(changed.is_empty(), "a frozen chest reported a change");
    }
    assert_eq!(
        chests.contents(AT).block_in(0),
        Some(BLOCK_RAW_MEAT),
        "three days of frost and the meat aged"
    );

    // The thaw. One mild step and it is a step older; a day of
    // them and it is rot, and the chest says so each time so the
    // screen can be redrawn.
    let changed = Rot::age_chests(&mut chests, 0, |_| Some(mild()));
    assert_eq!(changed, vec![AT], "a mild chest did not report the change");
    let older = chests.contents(AT).block_in(0).expect("meat");
    assert_eq!(block_kind(older), BLOCK_RAW_MEAT);
    assert!(rot_stage(older) > 0);
    for _ in 1..ROT_STEPS_PER_DAY {
        Rot::age_chests(&mut chests, 0, |_| Some(mild()));
    }
    assert_eq!(chests.contents(AT).block_in(0), Some(BLOCK_ROTTEN));
    assert_eq!(chests.contents(AT).count_in(0), 4);
}

#[test]
fn a_chest_nobody_has_loaded_is_left_as_it_was() {
    // The same rule the racks keep, and the same reason: a pass
    // that reads only the cache cannot generate terrain, and the
    // world stands still where nobody is.
    let mut chests = Chests::new();
    chests.edit(AT, |contents| {
        contents.put_in_slot(0, Stack::new(BLOCK_RAW_MEAT, 1));
    });
    for _ in 0..ROT_STEPS_PER_DAY * 3 {
        assert!(Rot::age_chests(&mut chests, 0, |_| None).is_empty());
    }
    assert_eq!(chests.contents(AT).block_in(0), Some(BLOCK_RAW_MEAT));
}

#[test]
fn a_chest_of_stone_costs_no_weather() {
    // The look-before-you-sample rule: a chest with nothing
    // perishable in it must not pay for a climate sample, because
    // most chests are that chest.
    let mut chests = Chests::new();
    chests.edit(AT, |contents| {
        contents.put_in_slot(0, Stack::new(BLOCK_STONE, 30));
        // Grain, not dried meat and not bread: since the larder learned
        // salting and the loaf learned to go stale, both go off
        // (`food::rot_every`), and a chest with either in it is a chest
        // the weather is asked about. Grain is what keeps.
        contents.put_in_slot(1, Stack::new(BLOCK_GRAIN, 6));
    });
    let mut samples = 0;
    let changed = Rot::age_chests(&mut chests, 0, |_| {
        samples += 1;
        Some(mild())
    });
    assert_eq!(samples, 0, "the weather was sampled over a chest of stone");
    assert!(changed.is_empty());
}

#[test]
fn the_racks_dried_meat_outlasts_the_hunt() {
    let mut step = 0u64;
    // The whole argument for building a rack: what came off it
    // keeps. A pack of dried meat, grain, bread and a cooked haunch is
    // stepped for a month, and the haunch and the loaf are gone --
    // the loaf in four days, which is why the harvest is kept as grain.
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::new(BLOCK_DRIED_MEAT, 8));
    pack.put_in_slot(1, Stack::new(BLOCK_GRAIN, 3));
    pack.put_in_slot(2, Stack::new(BLOCK_COOKED_MEAT, 2));
    pack.put_in_slot(3, Stack::new(BLOCK_BREAD, 2));
    for _ in 0..30 {
        a_day_of_steps_from(&mut pack, &mut step);
    }
    // Still dried meat after a month, older but nowhere near rot: it ages
    // on one step in twenty-four, where the hunt it came from ages on
    // every one, and salting it first buys three times longer again
    // (`food::rot_every`).
    assert_eq!(
        pack.block_in(0).map(primitive_shared::types::block_kind),
        Some(BLOCK_DRIED_MEAT),
        "the rack's meat went off"
    );
    assert_eq!(pack.count_in(0), 8);
    assert_eq!(pack.block_in(1), Some(BLOCK_GRAIN), "the grain went off");
    assert_eq!(pack.block_in(2), Some(BLOCK_ROTTEN), "a cooked haunch kept for a month");
    assert_eq!(pack.block_in(3), Some(BLOCK_ROTTEN), "a loaf kept for a month");
    pack.take_slot(2);
    pack.take_slot(3);
    // ...and once everything left is what keeps, the pass has
    // nothing to say -- which is what stops it marking every chest
    // dirty and resending every pack four times a day for ever. The
    // dried meat comes out first: it keeps, but not for ever, so on the
    // steps it ages on the pass does have something to say.
    pack.take_slot(0);
    assert!(!Rot::age_inventory(&mut pack, 1));
}

#[test]
fn a_cool_cellar_keeps_every_food_twice_as_long() {
    let cellar = Ambient {
        temperature_c: 9.0,
        ..Ambient::default()
    };
    assert_eq!(Keeping::of(&cellar), Keeping::Cool);
    assert_eq!(Keeping::of(&mild()), Keeping::Warm);
    assert_eq!(Keeping::of(&freezing()), Keeping::Frozen);

    // How many of the world's steps each food lasts, warm and cool.
    let lasts = |block, keeping: Keeping| {
        let mut pack = Inventory::new();
        pack.add(block, 1);
        let mut step = 0u64;
        while !pack.slots().iter().flatten().any(|s| s.block == BLOCK_ROTTEN) {
            step += 1;
            assert!(step < 10_000, "{block} never went off");
            if let Some(own) = keeping.clock(step) {
                Rot::age_inventory(&mut pack, own);
            }
        }
        step
    };
    // The fresh meat and the salted, which ages only on every fourth
    // step: skipping odd steps would have left the salted one as fast
    // in the cellar as out of it.
    for food in [BLOCK_RAW_MEAT, BLOCK_COOKED_MEAT, primitive_shared::types::BLOCK_SALTED_MEAT] {
        let warm = lasts(food, Keeping::Warm);
        let cool = lasts(food, Keeping::Cool);
        assert!(
            cool >= warm * 2 - 2 && cool <= warm * 2 + 2,
            "{food} lasted {warm} steps warm and {cool} in the cellar"
        );
    }
}

#[test]
fn items_on_the_ground_rot_like_items_in_a_pack() {

    // Or the grass is the best larder in the game.
    let mut items = Items::new();
    let now = Instant::now();
    assert!(items.spawn(BLOCK_RAW_MEAT, 3, (0.5, 40.0, 0.5), (0.0, 0.0, 0.0), None, now));
    assert!(items.spawn(BLOCK_STONE, 2, (4.5, 40.0, 0.5), (0.0, 0.0, 0.0), None, now));

    let mut samples = 0;
    for _ in 0..ROT_STEPS_PER_DAY {
        Rot::age_items(&mut items, 0, |_| {
            samples += 1;
            mild()
        });
    }
    assert_eq!(samples, ROT_STEPS_PER_DAY as usize, "the stone was sampled for weather");
    let meat = items
        .iter()
        .find(|item| item.count == 3)
        .expect("the meat is still on the ground");
    assert_eq!(meat.block, BLOCK_ROTTEN, "a day on the ground and it is not rot");
    assert_eq!(meat.position, (0.5, 40.0, 0.5), "ageing moved it");
    let stone = items.iter().find(|item| item.count == 2).expect("the stone");
    assert_eq!(stone.block, BLOCK_STONE);

    // ...and in the frost it lies there as it was.
    let mut frozen = Items::new();
    frozen.spawn(BLOCK_RAW_MEAT, 1, (0.5, 40.0, 0.5), (0.0, 0.0, 0.0), None, now);
    for _ in 0..ROT_STEPS_PER_DAY * 3 {
        assert_eq!(Rot::age_items(&mut frozen, 0, |_| freezing()), 0);
    }
    assert_eq!(frozen.iter().next().expect("meat").block, BLOCK_RAW_MEAT);
}

#[test]
fn a_wet_pot_in_a_chest_is_bone_dry_in_two_days_and_frost_and_rain_hold_it() {
    use primitive_shared::types::BLOCK_VESSEL_RAW;
    let dried_after = |ambient: Ambient, days: u32| {
        let mut chest = Inventory::new();
        chest.put_in_slot(4, Stack::new(BLOCK_VESSEL_RAW, 3));
        for step in 1..=u64::from(ROT_STEPS_PER_DAY * days) {
            Rot::cure_inventory(&mut chest, step, &ambient);
        }
        assert_eq!(chest.count_in(4), 3, "drying moved the pots or lost some");
        clay::dryness(chest.block_in(4).expect("the pots"))
    };
    assert_eq!(dried_after(mild(), 1), clay::Dryness::LeatherHard);
    assert_eq!(dried_after(mild(), 2), clay::Dryness::BoneDry, "two days in a chest and still not dry");
    assert_eq!(dried_after(freezing(), 5), clay::Dryness::Wet, "a pot dried in the frost");
    let rained_on = Ambient { getting_wet: true, ..mild() };
    assert_eq!(dried_after(rained_on, 5), clay::Dryness::Wet, "a pot dried in the rain");
    let swamp = Ambient { humidity: 1.0, ..mild() };
    assert_eq!(dried_after(swamp, 2), clay::Dryness::LeatherHard, "damp air did not slow it");
}

#[test]
fn the_cellar_that_keeps_meat_is_the_cellar_that_ripens_cheese() {
    assert_eq!(primitive_shared::ferment::CELLAR_BELOW_C, COOL_BELOW_C);
    assert_eq!(primitive_shared::ferment::STILL_BELOW_C, KEEPS_BELOW_C);
}

#[test]
fn a_young_cheese_in_a_cellar_chest_is_cheese_in_a_week_and_rot_in_a_warm_day() {
    use primitive_shared::types::{BLOCK_CHEESE, BLOCK_CURD};
    let after = |ambient: Ambient, days: u32| {
        let mut chest = Inventory::new();
        chest.put_in_slot(2, Stack::new(BLOCK_CURD, 2));
        for step in 1..=u64::from(ROT_STEPS_PER_DAY * days) {
            Rot::cure_inventory(&mut chest, step, &ambient);
        }
        assert_eq!(chest.count_in(2), 2, "the cheeses moved or went missing");
        chest.block_in(2).expect("the cheeses")
    };
    let cellar = Ambient { temperature_c: 8.0, ..Ambient::default() };
    // A week (`ferment::CURD_STEPS_IN_A_CELLAR`), and still young a day short of it.
    assert_eq!(block_kind(after(cellar, 6)), BLOCK_CURD, "a young cheese ripened in six days");
    assert_eq!(after(cellar, 7), BLOCK_CHEESE);
    assert_eq!(after(mild(), 1), BLOCK_ROTTEN);
    assert_eq!(block_kind(after(freezing(), 9)), BLOCK_CURD, "a curd changed in the frost");
}

#[test]
fn a_must_by_the_fire_is_mead_by_the_next_day_even_in_the_rain() {
    use primitive_shared::types::{BLOCK_JUG_MEAD, BLOCK_JUG_MUST};
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::new(BLOCK_JUG_MUST, 1));
    let wet_evening = Ambient { getting_wet: true, ..mild() };
    for step in 1..=u64::from(ROT_STEPS_PER_DAY) {
        Rot::cure_inventory(&mut pack, step, &wet_evening);
    }
    assert_eq!(pack.block_in(0), Some(BLOCK_JUG_MEAD));
}

#[test]
fn a_green_log_seasons_under_a_roof_and_not_out_in_the_open() {
    let green = wood::green(primitive_shared::types::BLOCK_LOG);
    let after = |ambient: Ambient, days: u32| {
        let mut chest = Inventory::new();
        chest.put_in_slot(0, Stack::new(green, 5));
        for step in 1..=u64::from(ROT_STEPS_PER_DAY * days) {
            Rot::cure_inventory(&mut chest, step, &ambient);
        }
        chest.block_in(0).expect("the logs")
    };
    let roofed = Ambient { sheltered: true, ..mild() };
    assert_eq!(after(roofed, 6), primitive_shared::types::BLOCK_LOG, "six days under a roof did not season it");
    assert!(wood::is_green(after(roofed, 5)), "it seasoned faster in a chest than in a pile");
    assert_eq!(after(mild(), 30), green, "a log out in the open seasoned");
    // A chest of dry wood and stone asks the sky nothing.
    let mut chests = Chests::new();
    chests.edit(AT, |c| {
        c.put_in_slot(0, Stack::new(primitive_shared::types::BLOCK_LOG, 8));
    });
    assert!(Rot::age_chests(&mut chests, 8, |_| panic!("the weather was sampled over seasoned wood")).is_empty());
}

#[test]
fn the_clock_steps_four_times_a_day_whatever_the_day_is() {
    // The promise is "raw meat keeps a day", and a day is whatever
    // the server says it is.
    for day in [600.0f32, 60.0, 3600.0] {
        let mut rot = Rot::new();
        let mut steps = 0;
        // Twenty ticks a second, the server's own rate, for one day
        // and a second over -- the second is there so that the
        // rounding of twelve thousand additions of 0.05 cannot leave
        // the last step a hair short of due.
        let ticks = (day * 20.0) as u32 + 20;
        for _ in 0..ticks {
            if rot.due(0.05, day) {
                steps += 1;
            }
        }
        assert_eq!(steps, ROT_STEPS_PER_DAY, "a {day}s day stepped {steps} times");
    }
    // A stalled tick is worth a second and not five: a server that
    // hung must not rot a pack in one frame.
    let mut rot = Rot::new();
    assert!(!rot.due(1000.0, 600.0), "a five-second hang was a whole step");
    // ...and a nonsense day length is not a step every tick.
    let mut broken = Rot::new();
    assert!(!broken.due(0.05, 0.0));
    assert!(!broken.due(0.05, f32::NAN));
}

#[test]
fn a_plant_dug_up_whole_wilts_to_dead_stalks_in_a_pack_faster_in_the_sun_and_slower_in_the_rain() {
    use primitive_shared::garden::{is_rooted, rooted, wilt_stage};
    use primitive_shared::types::{BLOCK_BERRY_BUSH, BLOCK_WITHERED_CROP};
    // How many steps of the clock a bush dug up whole lasts in a pack.
    let lasts = |ambient: Ambient| {
        let mut pack = Inventory::new();
        pack.put_in_slot(4, Stack::new(rooted(BLOCK_BERRY_BUSH).unwrap(), 2));
        for step in 1..200u64 {
            Rot::cure_inventory(&mut pack, step, &ambient);
            assert_eq!(pack.count_in(4), 2, "the bushes moved or went missing");
            let now = pack.block_in(4).expect("the bushes");
            if now == BLOCK_WITHERED_CROP {
                return step;
            }
            assert!(is_rooted(now), "a dug-up bush became {now:#x}");
        }
        panic!("a bush out of the ground never died");
    };
    let shade = lasts(mild());
    let sun = lasts(Ambient { sun_c: 6.0, ..mild() });
    let rain = lasts(Ambient { getting_wet: true, ..mild() });
    let frost = lasts(freezing());
    assert!(sun < shade, "the sun did not hurry it: {sun} against {shade}");
    assert!(rain > shade, "the rain did not keep it: {rain} against {shade}");
    assert!(frost > shade, "the cold did not keep it: {frost} against {shade}");
    // Under two days in the shade, as `garden` promises.
    assert!(shade <= u64::from(ROT_STEPS_PER_DAY) * 2, "a bush lasted {shade} steps in the shade");
    // ...and a step in, it has wilted a stage and is still a plant.
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::new(rooted(BLOCK_BERRY_BUSH).unwrap(), 1));
    Rot::cure_inventory(&mut pack, 1, &mild());
    assert_eq!(wilt_stage(pack.block_in(0).unwrap()), 2);
}
