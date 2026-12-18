use super::*;
use crate::logic::falling::tests::TestWorld;
use primitive_shared::body::Water;
use primitive_shared::inventory::Stack;
use primitive_shared::types::{
    jug_of, vessel_water, BlockId, BLOCK_ASH, BLOCK_CAMPFIRE_LIT, BLOCK_COAL,
    BLOCK_COOKED_MEAT, BLOCK_COPPER_INGOT, BLOCK_DRIED_PEAT, BLOCK_MOULD, BLOCK_NATIVE_COPPER,
    BLOCK_RAW_MEAT, BLOCK_VESSEL,
};

const AT: ChestPos = (3, 21, 4);

fn campfire() -> impl Fn(ChestPos) -> Option<BlockId> {
    |_| Some(BLOCK_CAMPFIRE_LIT)
}

fn a_campfire_in_the_world() -> TestWorld {
    let world = TestWorld::default();
    world.put(AT.0, AT.1, AT.2, BLOCK_CAMPFIRE_LIT);
    world
}

fn loaded(chests: &mut Chests, slots: &[(usize, BlockId, u32)]) {
    chests.edit(AT, |contents| {
        for &(slot, block, count) in slots {
            contents.put_in_slot(slot, Stack::new(block, count));
        }
    });
}

/// A campfire struck and left to come up to the heat of its kindling.
fn a_fire_come_up_to_heat(world: &TestWorld) -> Fires {
    let mut fires = Fires::new();
    fires.light(AT);
    fires.step(world, 30.0, 16);
    assert_eq!(fires.degrees(AT), crate::logic::fire::LAID_FIRE_C);
    fires
}

/// The fires and the hearths together, a tick at a time, the way the
/// server runs them.
fn run(
    fires: &mut Fires,
    chests: &mut Chests,
    smelting: &mut Smelting,
    world: &TestWorld,
    seconds: f32,
) {
    let mut left = seconds;
    while left > 1e-4 {
        let dt = left.min(0.05);
        fires.step(world, dt, 16);
        smelting.step(fires, chests, campfire(), &[], dt);
        left -= dt;
    }
}

#[test]
fn a_lit_hearth_cooks_what_is_in_it() {
    let world = a_campfire_in_the_world();
    let mut fires = a_fire_come_up_to_heat(&world);
    let mut chests = Chests::new();
    loaded(&mut chests, &[(0, BLOCK_RAW_MEAT, 4)]);

    let mut smelting = Smelting::new();
    // Half a batch: nothing yet.
    smelting.step(&mut fires, &mut chests, campfire(), &[], Kind::Campfire.cook_seconds() * 0.5);
    assert_eq!(
        chests.contents(AT).count_within(hearth::OUTPUT_SLOTS, BLOCK_COOKED_MEAT),
        0,
        "it cooked before the time was up"
    );

    // ...and the rest of it.
    let stepped = smelting.step(&mut fires, &mut chests, campfire(), &[], Kind::Campfire.cook_seconds());
    assert_eq!(stepped.changed, vec![AT], "nobody was told the batch finished");
    assert_eq!(stepped.finished, vec![AT], "the mods were not told the batch finished");
    assert!(
        chests.contents(AT).count_within(hearth::OUTPUT_SLOTS, BLOCK_COOKED_MEAT) > 0,
        "the meat never cooked"
    );
}

/// One batch of meat on a fire, with these people about; what came off.
fn supper_with(cooks: &[Cook]) -> Stack {
    let world = a_campfire_in_the_world();
    let mut fires = a_fire_come_up_to_heat(&world);
    let mut chests = Chests::new();
    loaded(&mut chests, &[(0, BLOCK_RAW_MEAT, 1)]);
    let mut smelting = Smelting::new();
    smelting.step(&mut fires, &mut chests, campfire(), cooks, Kind::Campfire.cook_seconds());
    let contents = chests.contents(AT);
    hearth::OUTPUT_SLOTS
        .filter_map(|slot| contents.slots()[slot])
        .find(|stack| stack.block == BLOCK_COOKED_MEAT)
        .expect("the meat never cooked")
}

#[test]
fn meat_cooked_with_somebody_minding_the_fire_is_their_work() {
    use primitive_shared::quality::Maker;
    let beside = (AT.0 as f32 + 1.5, AT.1 as f32, AT.2 as f32 + 0.5);
    let rested = supper_with(&[Cook { at: beside, maker: Maker::RESTED }]);
    assert!(rested.quality().is_marked(), "a cook stood at the fire and the meat is nobody's");
    assert!(rested.quality().fraction() > 0.8, "a rested cook made middling meat");
    // ...and a cook who is finished makes worse than a rested one:
    // it is the person, not the fire.
    let spent = Maker { fatigue: 1.0, comfort: 0.0, health: 0.3, hunger: 1.0, ..Maker::RESTED };
    let tired = supper_with(&[Cook { at: beside, maker: spent }]);
    assert!(tired.quality().fraction() < rested.quality().fraction());
}

#[test]
fn meat_left_to_cook_itself_comes_off_unmarked() {
    use primitive_shared::quality::Maker;
    assert!(!supper_with(&[]).quality().is_marked(), "an empty camp cooked a graded supper");
    // Somebody in the world, but not at this fire.
    let far = (AT.0 as f32 + 20.0, AT.1 as f32, AT.2 as f32);
    let meat = supper_with(&[Cook { at: far, maker: Maker::RESTED }]);
    assert!(!meat.quality().is_marked(), "a cook twenty blocks off minded the fire");
}

#[test]
fn the_cook_is_whoever_stands_nearest_the_fire() {
    use primitive_shared::quality::Maker;
    let spent = Maker { fatigue: 1.0, comfort: 0.0, health: 0.3, hunger: 1.0, ..Maker::RESTED };
    let near = (AT.0 as f32 + 1.0, AT.1 as f32, AT.2 as f32 + 0.5);
    let further = (AT.0 as f32 + 3.0, AT.1 as f32, AT.2 as f32 + 0.5);
    let cooks = [Cook { at: further, maker: Maker::RESTED }, Cook { at: near, maker: spent }];
    assert_eq!(cook_at(&cooks, AT), Some(spent), "the better cook's roll was chosen from further off");
}

#[test]
fn a_cold_hearth_does_nothing_at_all() {
    let mut fires = Fires::new();
    let mut chests = Chests::new();
    loaded(&mut chests, &[(0, BLOCK_RAW_MEAT, 4)]);
    let mut smelting = Smelting::new();
    smelting.step(&mut fires, &mut chests, campfire(), &[], 600.0);
    assert_eq!(
        chests.contents(AT).count_within(hearth::OUTPUT_SLOTS, BLOCK_COOKED_MEAT),
        0,
        "an unlit fire cooked"
    );
}

#[test]
fn meat_waits_for_the_fire_to_come_up_to_cooking_heat() {
    // Struck flint is a flame, not a hot fire. A batch put on it at
    // once has to wait for the fire to catch -- and does not lose what
    // it has done while it waits.
    let world = a_campfire_in_the_world();
    let mut fires = Fires::new();
    fires.light(AT);
    let mut chests = Chests::new();
    loaded(&mut chests, &[(0, BLOCK_RAW_MEAT, 1)]);
    let mut smelting = Smelting::new();

    smelting.step(&mut fires, &mut chests, campfire(), &[], Kind::Campfire.cook_seconds() * 2.0);
    assert_eq!(
        chests.contents(AT).count_within(hearth::OUTPUT_SLOTS, BLOCK_COOKED_MEAT),
        0,
        "meat cooked on a fire at {} degrees",
        fires.degrees(AT)
    );

    run(&mut fires, &mut chests, &mut smelting, &world, 20.0);
    assert!(fires.degrees(AT) >= hearth::COOKING_C);
    assert_eq!(
        chests.contents(AT).count_within(hearth::OUTPUT_SLOTS, BLOCK_COOKED_MEAT),
        1,
        "the meat never cooked once the fire was hot"
    );
}

#[test]
fn copper_will_not_pour_on_a_wood_fire_and_does_on_charcoal() {
    // The decision the fuel slot is. The same crucible, the same
    // nuggets, the same campfire: on its kindling it melts nothing
    // however long it is left, and a lump of charcoal in the slot
    // pours the ingot.
    let world = a_campfire_in_the_world();
    let mut fires = a_fire_come_up_to_heat(&world);
    let mut chests = Chests::new();
    loaded(
        &mut chests,
        &[(0, BLOCK_NATIVE_COPPER, 2), (1, BLOCK_VESSEL, 1), (2, BLOCK_MOULD, 1)],
    );
    let mut smelting = Smelting::new();

    run(&mut fires, &mut chests, &mut smelting, &world, 60.0);
    assert_eq!(
        chests.contents(AT).count_within(hearth::OUTPUT_SLOTS, BLOCK_COPPER_INGOT),
        0,
        "copper poured on a wood fire"
    );
    assert_eq!(
        smelting.progress(AT, &chests.contents(AT), Kind::Campfire).needs,
        hearth::COPPER_MELTS_C,
        "the screen would not say what the batch is waiting for"
    );

    loaded(&mut chests, &[(hearth::FUEL_SLOT, BLOCK_COAL, 1)]);
    run(&mut fires, &mut chests, &mut smelting, &world, 60.0);
    assert_eq!(
        chests.contents(AT).count_within(hearth::OUTPUT_SLOTS, BLOCK_COPPER_INGOT),
        1,
        "charcoal did not pour the copper"
    );
}

#[test]
fn a_cooler_fuel_waits_until_the_fire_is_nearly_out() {
    let mut fires = Fires::new();
    let mut chests = Chests::new();
    fires.light(AT);
    // Peat burns cooler than the laid kindling, so it is the fire's
    // next hour rather than a way to cool it now.
    loaded(&mut chests, &[(hearth::FUEL_SLOT, BLOCK_DRIED_PEAT, 2)]);

    let mut smelting = Smelting::new();
    smelting.step(&mut fires, &mut chests, campfire(), &[], 0.0);
    let in_slot = |chests: &Chests| {
        chests
            .contents(AT)
            .count_within(hearth::FUEL_SLOT..hearth::FUEL_SLOT + 1, BLOCK_DRIED_PEAT)
    };
    assert_eq!(in_slot(&chests), 2, "it ate the fuel while it had plenty");

    // Now run it right down and step again.
    fires.burn_for_test(AT, 1e6);
    smelting.step(&mut fires, &mut chests, campfire(), &[], 0.0);
    assert_eq!(in_slot(&chests), 1, "it did not draw from the fuel slot");
    assert!(
        fires.fuel_left(AT).is_some_and(|left| left > TOP_UP_BELOW),
        "the fire was not topped up"
    );
}

#[test]
fn charcoal_goes_onto_a_wood_fire_at_once() {
    // A player loading a campfire for copper must not watch four
    // minutes of kindling burn before the charcoal in the slot is
    // touched.
    let mut fires = Fires::new();
    let mut chests = Chests::new();
    fires.light(AT);
    loaded(&mut chests, &[(hearth::FUEL_SLOT, BLOCK_COAL, 3)]);
    let mut smelting = Smelting::new();
    smelting.step(&mut fires, &mut chests, campfire(), &[], 0.0);
    smelting.step(&mut fires, &mut chests, campfire(), &[], 0.0);
    assert_eq!(
        chests
            .contents(AT)
            .count_within(hearth::FUEL_SLOT..hearth::FUEL_SLOT + 1, BLOCK_COAL),
        2,
        "one lump went on, or it waited, or it took the whole slot"
    );
}

#[test]
fn every_second_piece_of_fuel_leaves_an_ash() {
    let mut fires = Fires::new();
    let mut chests = Chests::new();
    fires.light(AT);
    loaded(&mut chests, &[(hearth::FUEL_SLOT, BLOCK_COAL, 4)]);
    let mut smelting = Smelting::new();
    for _ in 0..4 {
        smelting.step(&mut fires, &mut chests, campfire(), &[], 0.0);
        fires.burn_for_test(AT, 1e6);
    }
    let contents = chests.contents(AT);
    assert!(contents.block_in(hearth::FUEL_SLOT).is_none(), "the fuel was not all drawn");
    assert_eq!(
        contents.count_within(hearth::ASH_SLOT..hearth::ASH_SLOT + 1, BLOCK_ASH),
        2,
        "four pieces of fuel left the wrong amount of ash"
    );
    assert_eq!(
        contents.count_within(hearth::OUTPUT_SLOTS, BLOCK_ASH),
        0,
        "the ash went into the output tray, where it jams the next batch"
    );
}

#[test]
fn a_jug_of_pond_water_comes_off_the_fire_good_to_drink() {
    let world = a_campfire_in_the_world();
    let mut fires = a_fire_come_up_to_heat(&world);
    let mut chests = Chests::new();
    loaded(&mut chests, &[(0, jug_of(Water::Standing), 1)]);
    let mut smelting = Smelting::new();

    run(&mut fires, &mut chests, &mut smelting, &world, hearth::BOIL_SECONDS * 0.5);
    assert_eq!(
        chests.contents(AT).block_in(0).map(vessel_water),
        Some(Water::Standing),
        "it boiled before the time was up"
    );
    run(&mut fires, &mut chests, &mut smelting, &world, hearth::BOIL_SECONDS);
    assert_eq!(
        chests.contents(AT).block_in(0).map(vessel_water),
        Some(Water::Fresh),
        "boiling did not make the pond water safe, or moved the jug"
    );
}

#[test]
fn supper_left_on_a_charcoal_fire_turns_to_ash_a_piece_at_a_time_and_a_wood_fire_keeps_it() {
    let cooked = |chests: &Chests| {
        chests.contents(AT).count_within(hearth::OUTPUT_SLOTS, BLOCK_COOKED_MEAT)
    };

    // On the kindling: two minutes, and supper is all still there.
    let world = a_campfire_in_the_world();
    let mut fires = a_fire_come_up_to_heat(&world);
    let mut chests = Chests::new();
    loaded(&mut chests, &[(hearth::OUTPUT_SLOTS.start, BLOCK_COOKED_MEAT, 3)]);
    let mut smelting = Smelting::new();
    run(&mut fires, &mut chests, &mut smelting, &world, 120.0);
    assert_eq!(cooked(&chests), 3, "a wood fire charred the supper");

    // On charcoal: the heat has to come up to orange, and then it
    // costs a piece every half minute -- not the whole stack at once.
    loaded(&mut chests, &[(hearth::FUEL_SLOT, BLOCK_COAL, 1)]);
    let mut waited = 0.0;
    while fires.degrees(AT) < hearth::CHAR_C {
        run(&mut fires, &mut chests, &mut smelting, &world, 1.0);
        waited += 1.0;
        assert!(waited < 60.0, "charcoal never brought the fire to orange");
    }
    run(&mut fires, &mut chests, &mut smelting, &world, hearth::CHAR_SECONDS + 1.0);
    assert_eq!(cooked(&chests), 2, "it charred the wrong number of pieces");
    assert_eq!(
        chests.contents(AT).block_in(hearth::ASH_SLOT),
        Some(BLOCK_ASH),
        "the charred piece left no ash"
    );
}

#[test]
fn a_hearth_that_has_gone_out_finishes_what_it_is_still_hot_enough_for() {
    let world = a_campfire_in_the_world();
    let mut fires = a_fire_come_up_to_heat(&world);
    let mut chests = Chests::new();
    loaded(&mut chests, &[(0, BLOCK_RAW_MEAT, 1)]);
    let mut smelting = Smelting::new();

    // Out of fuel, on the tick it goes out.
    fires.burn_for_test(AT, 1e6);
    run(&mut fires, &mut chests, &mut smelting, &world, 0.1);
    assert!(fires.fuel_left(AT).is_none(), "it did not go out");

    run(&mut fires, &mut chests, &mut smelting, &world, Kind::Campfire.cook_seconds() + 1.0);
    assert_eq!(
        chests.contents(AT).count_within(hearth::OUTPUT_SLOTS, BLOCK_COOKED_MEAT),
        1,
        "the embers of a fire at cooking heat did not finish the meat"
    );
}

#[test]
fn an_open_screen_is_told_the_heat_once_a_second_without_anything_changing() {
    let world = a_campfire_in_the_world();
    let mut fires = a_fire_come_up_to_heat(&world);
    let mut chests = Chests::new();
    let mut smelting = Smelting::new();
    let first = smelting.step(&mut fires, &mut chests, campfire(), &[], 0.5);
    assert!(first.warming.is_empty(), "it reported twice a second");
    let second = smelting.step(&mut fires, &mut chests, campfire(), &[], 0.6);
    assert_eq!(second.warming, vec![AT], "the gauge was never sent");
    assert!(second.finished.is_empty(), "a heat report told the mods something was smelted");
}

#[test]
fn taking_the_ingredients_out_mid_batch_produces_nothing() {
    let world = a_campfire_in_the_world();
    let mut fires = a_fire_come_up_to_heat(&world);
    let mut chests = Chests::new();
    loaded(&mut chests, &[(0, BLOCK_RAW_MEAT, 4)]);

    let mut smelting = Smelting::new();
    smelting.step(&mut fires, &mut chests, campfire(), &[], Kind::Campfire.cook_seconds() * 0.9);
    chests.edit(AT, |contents| {
        contents.take_within(hearth::INPUT_SLOTS, BLOCK_RAW_MEAT, 4);
    });
    smelting.step(&mut fires, &mut chests, campfire(), &[], Kind::Campfire.cook_seconds());
    assert!(
        chests.contents(AT).is_empty(),
        "it made something out of an empty hearth"
    );
}
