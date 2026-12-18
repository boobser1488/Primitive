use std::cell::Cell as Shared;

use primitive_shared::types::{
    BLOCK_APPLE_LEAVES_FRUIT, BLOCK_BERRY_BUSH, BLOCK_COTTON_RIPE, BLOCK_DIRT, BLOCK_FARMLAND,
    BLOCK_GRASS, BLOCK_ICE, is_birch_wood, BLOCK_STONE, BLOCK_WATER, BLOCK_WHEAT_RIPE, ALL_BLOCK_IDS,
};

use super::*;
use crate::logic::falling::tests::TestWorld;

const AT: Cell = (5, 21, 5);

#[test]
fn everything_that_grows_back_and_is_not_a_crop_keeps_the_bushs_clock() {
    // **The default arm is the crop's**, and a thing that ripens
    // without being named in `ripening_seconds` falls into it without
    // a word: the robbed nest did, and refilled on a field's fifteen
    // minutes for as long as nests existed, while the comment on
    // `ripens_into` promised the bush's half hour. So the rule is asked
    // of the whole table rather than of the ones somebody remembered.
    for &(id, _) in ALL_BLOCK_IDS.iter() {
        if ripens_into(id).is_none() || is_crop(id) {
            continue;
        }
        // **The mussel bed is the one thing slower than the bush**, and
        // it is named here rather than let through, because "slower than
        // the bush" is the whole of what a shore is worth
        // (`shore::REGROW_STEPS`): if it ever falls back to the default
        // arm, a stripped headland fills in half an hour and a coast
        // stops being a place to walk.
        if primitive_shared::shore::is_bed(id) {
            assert_eq!(
                ripening_seconds(id),
                Some(REGROW_SECONDS * primitive_shared::shore::REGROW_STEPS as f32),
                "a mussel came back at a berry's pace"
            );
            continue;
        }
        // **Milk setting in a barrel is not a thing growing back**: it is on
        // the dairy's half a day (`dairy::SETS_IN_DAYS`), named so that it
        // cannot fall to the crop's arm either.
        if primitive_shared::types::block_kind(id) == primitive_shared::types::BLOCK_BARREL_RENNET {
            assert_eq!(
                ripening_seconds(id),
                Some(primitive_shared::types::DEFAULT_DAY_SECONDS * primitive_shared::dairy::SETS_IN_DAYS)
            );
            continue;
        }
        assert_eq!(
            ripening_seconds(id),
            Some(REGROW_SECONDS),
            "{} grows back on a crop's clock",
            primitive_shared::types::block_name(id)
        );
    }
}

/// A stripped mussel bed on the floor of the shallows with water over it,
/// and whatever `beside` is in the cell a block away.
fn a_bare_bed_with(beside: BlockId) -> TestWorld {
    let world = TestWorld::default();
    for dz in -4..=4 {
        for dx in -4..=4 {
            world.put(AT.0 + dx, AT.1, AT.2 + dz, BLOCK_STONE);
            world.put(AT.0 + dx, AT.1 + 1, AT.2 + dz, BLOCK_WATER);
        }
    }
    world.put(AT.0, AT.1, AT.2, primitive_shared::shore::bed_holding(0));
    world.put(AT.0 + 2, AT.1 + 1, AT.2, beside);
    world
}

#[test]
fn a_stripped_mussel_bed_fills_a_mussel_at_a_time_and_a_starfish_beside_it_stops_it_dead() {
    // **The other half of the mechanic**, and the half no unit test of
    // `shore` can reach: whether the growth pass looks at a bed at all,
    // what clock it puts it on, and whether it reads the sea bed round it
    // before it lets one fill. See `look`.
    let step_a_day = |world: &TestWorld| {
        let mut growth = Growth::seeded(3);
        growth.on_block_changed(AT.0, AT.1, AT.2);
        growth.step(world, &EvenSoil, 0.0, 64);
        // Twice the wait for one mussel, jitter and all.
        let wait = REGROW_SECONDS * primitive_shared::shore::REGROW_STEPS as f32;
        for _ in 0..8 {
            growth.step(world, &EvenSoil, wait * 0.3, 64);
        }
        primitive_shared::shore::mussels_in(world.get(AT.0, AT.1, AT.2))
    };
    let quiet = a_bare_bed_with(BLOCK_WATER);
    let grown = step_a_day(&quiet);
    assert!(grown > 0, "a bare bed left alone for days grew nothing");
    // ...and one at a time: a rock that came back full in one step would
    // make the walk along the headland pointless.
    assert!(
        grown < primitive_shared::shore::BED_FULL || primitive_shared::shore::BED_FULL == 1,
        "a bed refilled all at once"
    );

    let worked = a_bare_bed_with(primitive_shared::types::BLOCK_STARFISH);
    assert_eq!(step_a_day(&worked), 0, "a starfish two blocks off did not stop the bed");
}

/// A sapling the generator would have planted at `AT`, on a lawn with
/// room all round it.
fn world_with_a_sapling() -> TestWorld {
    let world = TestWorld::default();
    for dz in -7..=7 {
        for dx in -7..=7 {
            world.put(AT.0 + dx, AT.1 - 1, AT.2 + dz, BLOCK_GRASS);
        }
    }
    let variant = young_tree_variant(AT.0, AT.2);
    for ((dx, dy, dz), id) in tree_stage_cells(0, variant, BLOCK_LEAVES, |_, _| 0).unwrap() {
        world.put(AT.0 + dx, AT.1 - 1 + dy, AT.2 + dz, id);
    }
    world
}

fn stem_at(world: &TestWorld) -> (usize, u8) {
    let stem = (0..20).take_while(|&dy| is_branch(world.get(AT.0, AT.1 + dy, AT.2))).count();
    (stem, branch_width(world.get(AT.0, AT.1, AT.2)).unwrap_or(0))
}

#[test]
fn a_sapling_grows_its_next_shape_after_a_trees_wait_and_not_before() {
    let world = world_with_a_sapling();
    let mut growth = Growth::seeded(11);
    let planted = stem_at(&world);
    growth.on_block_changed(AT.0, AT.1, AT.2);
    growth.step(&world, &EvenSoil, 0.0, 64);
    // Under the soonest the jitter allows: nothing yet.
    growth.step(&world, &EvenSoil, TREE_STAGE_SECONDS * 0.7, 64);
    assert_eq!(stem_at(&world), planted, "a sapling grew before its time");
    // Past the latest: a taller stem on a wider foot.
    let changes = growth.step(&world, &EvenSoil, TREE_STAGE_SECONDS * 0.6, 64);
    let grown = stem_at(&world);
    assert!(
        grown.0 > planted.0 && grown.1 >= planted.1,
        "a sapling of {planted:?} is {grown:?} after a whole stage"
    );
    assert!(!changes.is_empty(), "the tree grew and nobody was told");
}

#[test]
fn a_sapling_left_long_enough_becomes_a_grown_tree_and_stops() {
    let world = world_with_a_sapling();
    let mut growth = Growth::seeded(12);
    growth.on_block_changed(AT.0, AT.1, AT.2);
    growth.step(&world, &EvenSoil, 0.0, 64);
    for _ in 0..(TREE_STAGES as usize + 2) {
        growth.step(&world, &EvenSoil, TREE_STAGE_SECONDS * 1.3, 64);
    }
    let (stem, foot) = stem_at(&world);
    assert!(foot >= GROWN_FOOT, "after every stage the tree stands on a foot of {foot}, {stem} tall");
    assert!(growth.young.is_empty(), "a grown tree is still on the clock");
    // Grown means grown: another long wait changes nothing.
    let before = stem_at(&world);
    growth.on_block_changed(AT.0, AT.1, AT.2);
    growth.step(&world, &EvenSoil, 0.0, 64);
    growth.step(&world, &EvenSoil, TREE_STAGE_SECONDS * 3.0, 64);
    assert_eq!(stem_at(&world), before, "a grown tree grew again");
}

#[test]
fn a_sapling_under_a_roof_waits_rather_than_growing_through_it() {
    let world = world_with_a_sapling();
    // A slab of stone five above the ground, over the whole lawn: the
    // next shape's stem would have to go through it.
    for dz in -7..=7 {
        for dx in -7..=7 {
            world.put(AT.0 + dx, AT.1 + 4, AT.2 + dz, BLOCK_STONE);
        }
    }
    let planted = stem_at(&world);
    let mut growth = Growth::seeded(13);
    growth.on_block_changed(AT.0, AT.1, AT.2);
    growth.step(&world, &EvenSoil, 0.0, 64);
    for _ in 0..4 {
        growth.step(&world, &EvenSoil, TREE_STAGE_SECONDS * 1.3, 64);
    }
    assert_eq!(stem_at(&world), planted, "a sapling grew into a roof");
    assert_eq!(world.get(AT.0, AT.1 + 4, AT.2), BLOCK_STONE, "the roof was eaten");
}

/// Ground of a stated quality, for the fertility tests, under the
/// even soil's mild air.
struct Ground(f32);

impl Soil for Ground {
    fn growth_factor(&self, _gx: i32, _gz: i32) -> f32 {
        self.0
    }

    fn air_c(&self, _gx: i32, _gy: i32, _gz: i32) -> Option<f32> {
        Some(EvenSoil::AIR_C)
    }
}

/// Ordinary ground under air of a stated temperature, which a test
/// may change between steps -- a cold night, and then the morning.
struct Air(Shared<f32>);

impl Air {
    fn at(degrees: f32) -> Self {
        Air(Shared::new(degrees))
    }
}

impl Soil for Air {
    fn growth_factor(&self, _gx: i32, _gz: i32) -> f32 {
        1.0
    }

    fn air_c(&self, _gx: i32, _gy: i32, _gz: i32) -> Option<f32> {
        Some(self.0.get())
    }
}

/// Where the channel runs: two cells along from the crop, level with
/// the tilled earth, which is well inside `WATER_REACH`.
const CHANNEL: Cell = (AT.0 + 2, AT.1 - 1, AT.2);

/// A crop standing in tilled earth, with or without the channel.
fn field(crop: BlockId, water: bool) -> TestWorld {
    let world = TestWorld::default();
    world.put(AT.0, AT.1 - 1, AT.2, BLOCK_FARMLAND);
    world.put(AT.0, AT.1, AT.2, crop);
    if water {
        world.put(CHANNEL.0, CHANNEL.1, CHANNEL.2, BLOCK_WATER);
    }
    world
}

/// A seed planted in watered earth.
fn world_with_a_planted_seed() -> TestWorld {
    field(BLOCK_SEEDS, true)
}

/// Notices the crop, then lets `seconds` go by in forty ticks -- small
/// enough that the looks inside them happen, which one giant step
/// would not show.
fn grow_for(growth: &mut Growth, world: &TestWorld, soil: &dyn Soil, seconds: f32) -> Vec<BlockChange> {
    growth.on_block_changed(AT.0, AT.1, AT.2);
    let mut changes = growth.step(world, soil, 0.0, 64);
    for _ in 0..40 {
        changes.extend(growth.step(world, soil, seconds / 40.0, 64));
    }
    changes
}

fn here(world: &TestWorld) -> BlockId {
    world.get(AT.0, AT.1, AT.2)
}

#[test]
fn a_crop_on_river_silt_beats_the_same_crop_on_thin_ground() {
    // **What fertility is worth, as one comparison.** The same seed
    // in the same weather, in two soils: the good one is ready and
    // the poor one is not. If this ever comes out equal, fertility
    // has become a number with no effect -- which is exactly what a
    // mechanic like this decays into.
    let plant = |factor: f32| {
        let world = world_with_a_planted_seed();
        let mut growth = Growth::seeded(7);
        growth.on_block_changed(AT.0, AT.1, AT.2);
        growth.step(&world, &Ground(factor), 0.0, 64);
        // A stage and a bit: enough for ordinary ground and for
        // rich, not enough for thin.
        growth.step(&world, &Ground(factor), CROP_STAGE_SECONDS * 1.2, 64);
        world.get(AT.0, AT.1, AT.2)
    };
    assert_eq!(
        plant(primitive_shared::worldgen::Fertility::Rich.growth_factor()),
        BLOCK_WHEAT,
        "a crop on rich ground did not come up"
    );
    assert_eq!(
        plant(primitive_shared::worldgen::Fertility::Poor.growth_factor()),
        BLOCK_SEEDS,
        "thin ground grew a crop as fast as silt"
    );
}

#[test]
fn ash_dug_into_thin_ground_grows_a_crop_as_fast_as_ordinary_ground_and_is_spent_on_the_harvest() {
    // The same poor ground twice, once dressed with ash: after a stage
    // and a bit the dressed seed is up and the plain one is not. Then
    // it ripens, and the furrow under the ripe crop is plain earth.
    let plant = |ash: bool| {
        let world = world_with_a_planted_seed();
        if ash {
            let under = world.get(AT.0, AT.1 - 1, AT.2);
            world.put(AT.0, AT.1 - 1, AT.2, primitive_shared::wildfire::dressed(under).unwrap());
        }
        let ground = Ground(1.5);
        let mut growth = Growth::seeded(7);
        growth.on_block_changed(AT.0, AT.1, AT.2);
        growth.step(&world, &ground, 0.0, 64);
        growth.step(&world, &ground, CROP_STAGE_SECONDS * 1.2, 64);
        (world.get(AT.0, AT.1, AT.2), world, growth)
    };
    assert_eq!(plant(false).0, BLOCK_SEEDS, "thin ground came up without ash");
    let (up, world, mut growth) = plant(true);
    assert_eq!(up, BLOCK_WHEAT, "ash did nothing for thin ground");
    assert!(primitive_shared::wildfire::is_dressed(world.get(AT.0, AT.1 - 1, AT.2)), "the ash was spent before the harvest");
    for _ in 0..4 {
        growth.step(&world, &Ground(1.5), CROP_STAGE_SECONDS, 64);
    }
    assert_eq!(world.get(AT.0, AT.1, AT.2), BLOCK_WHEAT_RIPE);
    assert!(
        !primitive_shared::wildfire::is_dressed(world.get(AT.0, AT.1 - 1, AT.2)),
        "the dressing outlived the harvest it fed"
    );
}

#[test]
fn a_furrow_cropped_without_ash_is_slower_until_it_has_lain_fallow() {
    // Ripen a crop on plain ground: the furrow under it is tired.
    let world = world_with_a_planted_seed();
    let ground = Ground(1.0);
    let mut growth = Growth::seeded(7);
    growth.on_block_changed(AT.0, AT.1, AT.2);
    growth.step(&world, &ground, 0.0, 64);
    for _ in 0..4 {
        growth.step(&world, &ground, CROP_STAGE_SECONDS, 64);
    }
    assert_eq!(here(&world), BLOCK_WHEAT_RIPE);
    let under = world.get(AT.0, AT.1 - 1, AT.2);
    assert!(primitive_shared::wildfire::is_tired(under), "a harvest off undressed ground left it fresh");

    // The same seed sown again straight away is behind one sown in rested
    // ground after a stage and a bit.
    let sow_on = |furrow: BlockId| {
        let world = world_with_a_planted_seed();
        world.put(AT.0, AT.1 - 1, AT.2, furrow);
        let mut growth = Growth::seeded(7);
        growth.on_block_changed(AT.0, AT.1, AT.2);
        growth.step(&world, &ground, 0.0, 64);
        growth.step(&world, &ground, CROP_STAGE_SECONDS * 1.2, 64);
        here(&world)
    };
    assert_eq!(sow_on(primitive_shared::wildfire::rested(under)), BLOCK_WHEAT);
    assert_eq!(sow_on(under), BLOCK_SEEDS, "a tired furrow grew as fast as a rested one");

    // Reaped and left bare, it rests -- after the fallow, not before.
    world.put(AT.0, AT.1, AT.2, BLOCK_AIR);
    growth.on_block_changed(AT.0, AT.1, AT.2);
    growth.step(&world, &ground, 0.0, 64);
    growth.step(&world, &ground, FALLOW_SECONDS * 0.5, 64);
    assert!(primitive_shared::wildfire::is_tired(world.get(AT.0, AT.1 - 1, AT.2)), "rested in half the fallow");
    growth.step(&world, &ground, FALLOW_SECONDS, 64);
    assert!(
        !primitive_shared::wildfire::is_tired(world.get(AT.0, AT.1 - 1, AT.2)),
        "a bare furrow never rested"
    );
}

#[test]
fn the_ground_does_not_hurry_what_the_world_planted_itself() {
    // A bush and a nest are the world's own larder, and they fill
    // on the flat clock wherever they stand: a hedgerow that came
    // back faster in a good valley would be a rule with no way to
    // notice it and nothing to decide about.
    let world = TestWorld::default();
    world.put(AT.0, AT.1 - 1, AT.2, BLOCK_GRASS);
    world.put(AT.0, AT.1, AT.2, BLOCK_BARE_BUSH);
    let mut rich = Growth::seeded(11);
    rich.on_block_changed(AT.0, AT.1, AT.2);
    rich.step(&world, &Ground(0.1), 0.0, 64);
    assert_eq!(
        world.get(AT.0, AT.1, AT.2),
        BLOCK_BARE_BUSH,
        "the bush filled the instant it was queued"
    );
    rich.step(&world, &Ground(0.1), REGROW_SECONDS * 0.5, 64);
    assert_eq!(
        world.get(AT.0, AT.1, AT.2),
        BLOCK_BARE_BUSH,
        "the best ground in the world hurried a wild bush"
    );
}

#[test]
fn a_planted_seed_becomes_a_crop_and_then_a_harvest() {
    // Two stages, one machine. The bush was the only thing that grew
    // when this file was written, and its answer was written into
    // three separate places here; the crop is the second thing, and
    // it goes through the same path because that answer moved to
    // `types::ripens_into`.
    let world = world_with_a_planted_seed();
    let mut growth = Growth::new();
    growth.on_block_changed(AT.0, AT.1, AT.2);
    growth.step(&world, &EvenSoil, 0.0, 64);
    assert_eq!(growth.ripening(), 1, "a planted seed is not growing");

    let changes = growth.step(&world, &EvenSoil, CROP_STAGE_SECONDS * 2.0, 64);
    assert_eq!(changes.len(), 1);
    assert_eq!(world.get(AT.0, AT.1, AT.2), BLOCK_WHEAT, "the seed did not come up");

    // ...and the second stage goes the same way.
    growth.on_block_changed(AT.0, AT.1, AT.2);
    growth.step(&world, &EvenSoil, 0.0, 64);
    growth.step(&world, &EvenSoil, CROP_STAGE_SECONDS * 2.0, 64);
    assert_eq!(world.get(AT.0, AT.1, AT.2), BLOCK_WHEAT_RIPE, "it never ripened");

    // Ripe is the end of it: a field left standing does not turn
    // into anything else.
    growth.on_block_changed(AT.0, AT.1, AT.2);
    growth.step(&world, &EvenSoil, 0.0, 64);
    assert_eq!(growth.ripening(), 0, "ripe wheat is still on the clock");
}

/// The test above tells the machine about the new stage by hand, and
/// the game never did: nothing that writes a grown crop reports the
/// change, so a field came up green and then waited for somebody to
/// walk within reach of the sample before its second stage started.
/// A player who sowed and went to the hills came back to stalks.
#[test]
fn a_crop_that_came_up_goes_on_ripening_without_being_told() {
    let world = world_with_a_planted_seed();
    let mut growth = Growth::new();
    growth.on_block_changed(AT.0, AT.1, AT.2);
    growth.step(&world, &EvenSoil, 0.0, 64);
    growth.step(&world, &EvenSoil, CROP_STAGE_SECONDS * 2.0, 64);
    assert_eq!(world.get(AT.0, AT.1, AT.2), BLOCK_WHEAT, "the seed did not come up");

    // Nobody says anything, and nobody is standing near it.
    growth.step(&world, &EvenSoil, 0.0, 64);
    growth.step(&world, &EvenSoil, CROP_STAGE_SECONDS * 2.0, 64);
    assert_eq!(world.get(AT.0, AT.1, AT.2), BLOCK_WHEAT_RIPE, "the field stopped at green stalks");
}

#[test]
fn a_cotton_field_goes_from_seed_to_bolls_through_the_same_machine() {
    // The second crop, and it is two rows in `ripens_into` and one in
    // `min_growing_c` -- nothing in this file had to learn its name
    // to grow it. If this goes red and the wheat test above does not,
    // one of those rows is missing.
    let world = field(BLOCK_COTTON_SEEDS, true);
    let mut growth = Growth::seeded(3);
    grow_for(&mut growth, &world, &EvenSoil, CROP_STAGE_SECONDS * 1.3);
    assert_eq!(here(&world), BLOCK_COTTON_PLANT, "the cotton seed did not come up");
    grow_for(&mut growth, &world, &EvenSoil, CROP_STAGE_SECONDS * 1.3);
    assert_eq!(here(&world), BLOCK_COTTON_RIPE, "the cotton never opened its bolls");
    growth.on_block_changed(AT.0, AT.1, AT.2);
    growth.step(&world, &EvenSoil, 0.0, 64);
    assert_eq!(growth.ripening(), 0, "ripe cotton is still on the clock");
}

#[test]
fn a_field_with_no_water_near_it_grows_two_and_a_half_times_slower() {
    // **The river, as one comparison.** The same seed, the same
    // soil, the same air; one has a channel beside it. A stage and a
    // third brings the watered one up and leaves the dry one in the
    // ground -- and the dry one is slow, not barren: given its two
    // and a half times, it comes up too.
    let grow = |water: bool, seconds: f32| {
        let world = field(BLOCK_SEEDS, water);
        let mut growth = Growth::seeded(7);
        grow_for(&mut growth, &world, &EvenSoil, seconds);
        here(&world)
    };
    assert_eq!(grow(true, CROP_STAGE_SECONDS * 1.3), BLOCK_WHEAT, "a watered field did not come up");
    assert_eq!(
        grow(false, CROP_STAGE_SECONDS * 1.3),
        BLOCK_SEEDS,
        "a field with no water near it grew as fast as one beside a channel"
    );
    assert_eq!(
        grow(false, CROP_STAGE_SECONDS * DRY_FIELD_FACTOR * 1.3),
        BLOCK_WHEAT,
        "a dry field never grew at all -- dry is meant to be slow, not barren"
    );
}

#[test]
fn water_reaches_four_blocks_across_and_one_below_the_field_and_no_further() {
    // What a player has to be able to count on the ground. Earth at
    // the level of `AT` minus one, and water put down in one place
    // at a time.
    let wet = |dx: i32, dy: i32, dz: i32, what: BlockId| {
        let world = TestWorld::default();
        world.put(AT.0 + dx, AT.1 - 1 + dy, AT.2 + dz, what);
        watered(&world, AT.0, AT.1 - 1, AT.2)
    };
    assert!(wet(1, 0, 0, BLOCK_WATER), "a channel beside the furrow did not water it");
    assert!(wet(4, 0, 4, BLOCK_WATER), "the corner of the reach is dry -- it is a square, not a circle");
    assert!(wet(-4, -1, 0, BLOCK_WATER), "a river a step below its bank did not water the bank");
    assert!(!wet(5, 0, 0, BLOCK_WATER), "water five blocks off reached the field");
    assert!(!wet(0, -2, 1, BLOCK_WATER), "water two below the field reached it");
    assert!(!wet(1, 0, 0, BLOCK_ICE), "a frozen channel watered a field");
    assert!(!wet(1, 0, 0, BLOCK_STONE));
}

#[test]
fn a_field_whose_channel_is_filled_in_slows_down() {
    // The water is looked at while the crop grows, not only when it
    // was sown: a player who fills the channel in has changed the
    // field, and a crop that kept the river's pace for the rest of
    // its stage would be a crop that remembered water it no longer
    // had.
    let world = world_with_a_planted_seed();
    let mut growth = Growth::seeded(7);
    growth.on_block_changed(AT.0, AT.1, AT.2);
    growth.step(&world, &EvenSoil, 0.0, 64);
    world.put(CHANNEL.0, CHANNEL.1, CHANNEL.2, BLOCK_DIRT);
    for _ in 0..40 {
        growth.step(&world, &EvenSoil, CROP_STAGE_SECONDS * 1.3 / 40.0, 64);
    }
    assert_eq!(
        here(&world),
        BLOCK_SEEDS,
        "the field kept a river's pace after its water was filled in"
    );
}

#[test]
fn a_crop_in_air_too_cold_for_it_waits_and_then_carries_on() {
    // **Cold stops the clock; it does not reset it.** Three whole
    // stages of air a degree above freezing -- below wheat's four,
    // above the frost -- and the seed has not moved but is still
    // growing. Then the morning comes, and what is left of the stage
    // is all that is left: it does not start again from the sowing.
    let world = world_with_a_planted_seed();
    let air = Air::at(1.0);
    let mut growth = Growth::seeded(7);
    grow_for(&mut growth, &world, &air, CROP_STAGE_SECONDS * 3.0);
    assert_eq!(here(&world), BLOCK_SEEDS, "wheat grew in air colder than it can grow in");
    assert_eq!(growth.ripening(), 1, "a cold night took the crop off the clock");

    air.0.set(EvenSoil::AIR_C);
    for _ in 0..40 {
        growth.step(&world, &air, CROP_STAGE_SECONDS * 1.3 / 40.0, 64);
    }
    assert_eq!(here(&world), BLOCK_WHEAT, "the warm morning did not pick up where the night stopped");
}

#[test]
fn cotton_wants_warmer_air_than_wheat_does() {
    // The decision cotton exists to make, as temperatures: a cool
    // day in the meadow grows wheat and does nothing for cotton, and
    // a warm one grows both.
    let grow = |crop: BlockId, degrees: f32| {
        let world = field(crop, true);
        let mut growth = Growth::seeded(9);
        grow_for(&mut growth, &world, &Air::at(degrees), CROP_STAGE_SECONDS * 1.3);
        here(&world)
    };
    assert_eq!(grow(BLOCK_SEEDS, 10.0), BLOCK_WHEAT, "wheat would not grow on a cool day");
    assert_eq!(grow(BLOCK_COTTON_SEEDS, 10.0), BLOCK_COTTON_SEEDS, "cotton grew on a cool day");
    assert_eq!(grow(BLOCK_COTTON_SEEDS, 24.0), BLOCK_COTTON_PLANT, "cotton would not grow on a warm one");
}

#[test]
fn millet_sits_out_a_day_wheat_grows_on_and_outruns_wheat_on_a_hot_one() {
    // Millet's whole bargain as two temperatures: the meadow's cool day
    // grows wheat and leaves millet in the furrow, and on a hot day the
    // millet comes up in the time the wheat is still a seed.
    use primitive_shared::types::{BLOCK_MILLET, BLOCK_MILLET_PLANT};
    let grow = |crop: BlockId, degrees: f32, seconds: f32| {
        let world = field(crop, true);
        let mut growth = Growth::seeded(9);
        grow_for(&mut growth, &world, &Air::at(degrees), seconds);
        here(&world)
    };
    assert_eq!(grow(BLOCK_MILLET, 10.0, CROP_STAGE_SECONDS * 1.3), BLOCK_MILLET, "millet grew on a cool day");
    assert_eq!(grow(BLOCK_SEEDS, 10.0, CROP_STAGE_SECONDS * 1.3), BLOCK_WHEAT, "wheat would not grow on a cool day");
    let quick = CROP_STAGE_SECONDS * 0.8;
    assert_eq!(grow(BLOCK_MILLET, 24.0, quick), BLOCK_MILLET_PLANT, "millet was no quicker than wheat");
    assert_eq!(grow(BLOCK_SEEDS, 24.0, quick), BLOCK_SEEDS, "wheat kept up with millet");
}

#[test]
fn a_drought_withers_a_field_with_no_water_and_spares_a_watered_one() {
    // The brief's "урожай без полива гибнет": the same seed, the same
    // drought, a channel or none. An afternoon and a half of the drought
    // proper and the dry one is dead stalks, the watered one is growing.
    let grow = |water: bool, severity: f32| {
        let world = field(BLOCK_SEEDS, water);
        world.set_drought(severity);
        let mut growth = Growth::seeded(11);
        grow_for(&mut growth, &world, &EvenSoil, primitive_shared::drought::PARCHED_SECONDS * 1.6);
        here(&world)
    };
    assert_eq!(grow(false, 1.0), BLOCK_WITHERED_CROP, "a dry field lived through a drought");
    assert_eq!(grow(true, 1.0), BLOCK_SEEDS, "a watered field died in a drought");
    // The signs alone slow a dry field and do not kill it.
    assert_eq!(grow(false, primitive_shared::drought::DROUGHT - 0.1), BLOCK_SEEDS, "the signs killed a field");
}

#[test]
fn unloading_a_field_preserves_growth_and_thirst_without_ticking_it() {
    let world = field(BLOCK_SEEDS, false);
    world.set_drought(1.0);
    let mut growth = Growth::seeded(11);
    grow_for(&mut growth, &world, &EvenSoil, 180.0);
    let before = growth.ripening[&AT];
    assert!(before.parched > 0.0);
    world.missing_cell(AT.0, AT.1, AT.2);
    growth.step(&world, &EvenSoil, 900.0, 64);
    assert_eq!(growth.ripening(), 0);
    world.load_cell(AT.0, AT.1, AT.2);
    growth.consider(&world, &EvenSoil, AT);
    let after = growth.ripening[&AT];
    assert_eq!(after.parched, before.parched);
    assert_eq!(after.left, before.left);
}

#[test]
fn a_cool_night_pauses_growth_but_only_water_relieves_drought() {
    let world = field(BLOCK_COTTON_SEEDS, false);
    world.set_drought(1.0);
    let mut growth = Growth::seeded(15);
    grow_for(&mut growth, &world, &Air::at(25.0), 180.0);
    let before = growth.ripening[&AT];
    assert!(before.parched > 0.0);
    grow_for(&mut growth, &world, &Air::at(8.0), LOOK_SECONDS * 3.0);
    assert_eq!(growth.ripening[&AT].parched, before.parched);
    world.put(CHANNEL.0, CHANNEL.1, CHANNEL.2, BLOCK_WATER);
    grow_for(&mut growth, &world, &Air::at(8.0), LOOK_SECONDS * 3.0);
    assert_eq!(growth.ripening[&AT].parched, 0.0);
}

#[test]
fn a_fields_thirst_in_a_drought_outlives_a_restart() {
    // Most of an afternoon dry, a save, a restart: the field does not come
    // back with a fresh afternoon -- the rest of the old one kills it.
    let world = field(BLOCK_SEEDS, false);
    world.set_drought(1.0);
    let mut growth = Growth::seeded(13);
    grow_for(&mut growth, &world, &EvenSoil, primitive_shared::drought::PARCHED_SECONDS * 0.8);
    assert_eq!(here(&world), BLOCK_SEEDS);
    let dir = std::env::temp_dir().join(format!("primitive-parched-{}", std::process::id()));
    assert_eq!(growth.save_parched(&dir).expect("saved"), 1);
    let mut restarted = Growth::seeded(14);
    restarted.load_parched(&dir).expect("loaded");
    grow_for(&mut restarted, &world, &EvenSoil, primitive_shared::drought::PARCHED_SECONDS * 0.4);
    assert_eq!(here(&world), BLOCK_WITHERED_CROP, "a restart gave the dry field a fresh afternoon");
    // ...and with the drought over and no field thirsty, the file goes.
    assert_eq!(restarted.save_parched(&dir).expect("saved"), 0);
    assert!(!dir.join("parched.txt").exists(), "the end of the drought left the thirst on disk");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn replacing_wheat_with_cotton_starts_a_new_clock_even_with_a_backlog() {
    for budget in [0, 64] {
        let world = field(BLOCK_SEEDS, true);
        let mut growth = Growth::seeded(13);
        let air = Air::at(25.0);
        grow_for(&mut growth, &world, &air, CROP_STAGE_SECONDS * 0.7);
        assert_eq!(here(&world), BLOCK_SEEDS);
        world.put(AT.0, AT.1, AT.2, BLOCK_COTTON_SEEDS);
        growth.on_block_changed(AT.0, AT.1, AT.2);
        growth.step(&world, &air, CROP_STAGE_SECONDS * 0.6, budget);
        assert_eq!(here(&world), BLOCK_COTTON_SEEDS, "cotton inherited wheat's progress, budget {budget}");
        for _ in 0..14 {
            growth.step(&world, &air, CROP_STAGE_SECONDS * 0.1, 64);
            if here(&world) != BLOCK_COTTON_SEEDS {
                break;
            }
        }
        assert_eq!(here(&world), BLOCK_COTTON_PLANT);
    }
}

#[test]
fn a_replacement_after_loading_does_not_inherit_progress_or_drought() {
    let dir = std::env::temp_dir().join(format!("primitive-resow-{}", std::process::id()));
    let world = field(BLOCK_SEEDS, true);
    let mut growth = Growth::seeded(13);
    grow_for(&mut growth, &world, &EvenSoil, CROP_STAGE_SECONDS * 0.7);
    growth.ripening.get_mut(&AT).unwrap().parched = 60.0;
    growth.save_ripening(&dir).unwrap();
    growth.save_parched(&dir).unwrap();
    let mut loaded = Growth::seeded(14);
    loaded.load_ripening(&dir).unwrap();
    loaded.load_parched(&dir).unwrap();
    world.put(AT.0, AT.1, AT.2, BLOCK_COTTON_SEEDS);
    loaded.consider(&world, &EvenSoil, AT);
    assert_eq!(loaded.ripening[&AT].parched, 0.0);
    grow_for(&mut loaded, &world, &Air::at(25.0), CROP_STAGE_SECONDS * 0.6);
    assert_eq!(here(&world), BLOCK_COTTON_SEEDS);

    let (x, y, z) = AT;
    std::fs::write(dir.join("ripening.txt"), format!("{x} {y} {z} 1\n")).unwrap();
    let mut legacy = Growth::seeded(15);
    legacy.load_ripening(&dir).unwrap();
    grow_for(&mut legacy, &world, &Air::at(25.0), 2.0);
    assert_eq!(here(&world), BLOCK_COTTON_PLANT);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_stage_part_grown_before_a_restart_is_not_grown_again_after_it() {
    // Most of a stage, a save, a restart, and the rest of it: the crop is
    // a stage on. The stage's clock used to be in memory only, so every
    // restart began it again -- and a sapling's forty minutes never ran
    // out for a player who played in half-hours.
    let world = field(BLOCK_SEEDS, true);
    let mut growth = Growth::seeded(13);
    grow_for(&mut growth, &world, &EvenSoil, CROP_STAGE_SECONDS * 0.7);
    assert_eq!(here(&world), BLOCK_SEEDS, "the premise: the stage is not over before the save");
    let dir = std::env::temp_dir().join(format!("primitive-ripening-{}", std::process::id()));
    assert!(growth.save_ripening(&dir).expect("saved") >= 1);
    let mut restarted = Growth::seeded(14);
    restarted.load_ripening(&dir).expect("loaded");
    grow_for(&mut restarted, &world, &EvenSoil, CROP_STAGE_SECONDS * 0.6);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(here(&world), BLOCK_WHEAT, "a restart began the stage again");
}

#[test]
fn a_drought_field_is_saved_by_water_brought_in_time() {
    // Watered within the afternoon, the parched clock starts again: the
    // jug carried out is the field kept.
    let world = field(BLOCK_SEEDS, false);
    world.set_drought(1.0);
    let mut growth = Growth::seeded(12);
    grow_for(&mut growth, &world, &EvenSoil, primitive_shared::drought::PARCHED_SECONDS * 0.7);
    assert_eq!(here(&world), BLOCK_SEEDS);
    world.put(CHANNEL.0, CHANNEL.1, CHANNEL.2, BLOCK_WATER);
    grow_for(&mut growth, &world, &EvenSoil, LOOK_SECONDS * 3.0);
    world.put(CHANNEL.0, CHANNEL.1, CHANNEL.2, BLOCK_AIR);
    grow_for(&mut growth, &world, &EvenSoil, primitive_shared::drought::PARCHED_SECONDS * 0.7);
    assert_eq!(here(&world), BLOCK_SEEDS, "watering in the afternoon did not reset the field's thirst");
}

#[test]
fn frost_withers_a_growing_crop_and_spares_a_ripe_one() {
    // Every stage that is still growing dies in a frost and leaves
    // its dead stalks standing, told to the clients like any other
    // change -- and the dead stalks are on no clock of their own.
    for crop in [BLOCK_SEEDS, BLOCK_WHEAT, BLOCK_COTTON_SEEDS, BLOCK_COTTON_PLANT] {
        let name = primitive_shared::types::block_name(crop);
        let world = field(crop, true);
        let mut growth = Growth::seeded(5);
        growth.on_block_changed(AT.0, AT.1, AT.2);
        let changes = growth.step(&world, &Air::at(frost_kills_at_c(crop) - 1.0), 0.0, 64);
        assert_eq!(here(&world), BLOCK_WITHERED_CROP, "{name} lived through a frost");
        assert_eq!(changes.len(), 1, "the frost was not sent to anybody");
        assert_eq!(changes[0].block_id, BLOCK_WITHERED_CROP);
        growth.on_block_changed(AT.0, AT.1, AT.2);
        growth.step(&world, &EvenSoil, 0.0, 64);
        assert_eq!(growth.ripening(), 0, "the dead stalks of {name} are growing");
    }

    // A harvest already in is not a crop still growing.
    for ripe in [BLOCK_WHEAT_RIPE, BLOCK_COTTON_RIPE] {
        let world = field(ripe, true);
        let mut growth = Growth::seeded(5);
        grow_for(&mut growth, &world, &Air::at(FROST_C - 10.0), CROP_STAGE_SECONDS * 2.0);
        assert_eq!(
            here(&world),
            ripe,
            "frost took a ripe {} that was waiting to be reaped",
            primitive_shared::types::block_name(ripe)
        );
    }

    // ...and a cold night that stays above the line is a night, not
    // a frost.
    let world = world_with_a_planted_seed();
    let mut growth = Growth::seeded(5);
    grow_for(&mut growth, &world, &Air::at(FROST_C + 0.5), CROP_STAGE_SECONDS);
    assert_eq!(here(&world), BLOCK_SEEDS, "a chilly night above the frost line killed a crop");
}

#[test]
fn wheat_lives_through_a_frost_that_blackens_cotton_and_millet() {
    let frost = Air::at(-3.0);
    for (crop, survives) in [
        (BLOCK_SEEDS, true),
        (BLOCK_WHEAT, true),
        (BLOCK_COTTON_SEEDS, false),
        (BLOCK_COTTON_PLANT, false),
        (primitive_shared::types::BLOCK_MILLET, false),
        (primitive_shared::types::BLOCK_MILLET_PLANT, false),
    ] {
        let world = field(crop, true);
        let mut growth = Growth::seeded(5);
        growth.on_block_changed(AT.0, AT.1, AT.2);
        growth.step(&world, &frost, 0.0, 64);
        let name = primitive_shared::types::block_name(crop);
        if survives {
            assert_eq!(here(&world), crop, "{name} died in three degrees of frost");
        } else {
            assert_eq!(here(&world), BLOCK_WITHERED_CROP, "{name} lived through three degrees of frost");
        }
    }
    // Every warm crop dies no lower than the default line, and wheat no
    // higher: the table only ever moves a crop the way its season says.
    assert!(frost_kills_at_c(BLOCK_COTTON_PLANT) > FROST_C);
    assert!(frost_kills_at_c(BLOCK_WHEAT) < FROST_C);
}

#[test]
fn every_stage_of_a_sown_crop_says_what_warmth_it_needs() {
    // `is_crop` is the warmth table, so a crop added without a row in
    // it would be a crop that ignores the water, the soil and the
    // frost alike. Anything that ripens and stands in tilled earth
    // and nowhere wilder is a sown crop; every one of those needs a
    // row, and nothing else may have one.
    for &(id, name) in ALL_BLOCK_IDS {
        let sown = ripens_into(id).is_some()
            && can_grow_on(id, BLOCK_FARMLAND)
            && !can_grow_on(id, BLOCK_GRASS);
        assert_eq!(
            sown,
            min_growing_c(id).is_some(),
            "{name} is {}a sown crop and {} a warmth it needs",
            if sown { "" } else { "not " },
            if min_growing_c(id).is_some() { "has" } else { "has no" },
        );
    }
}

#[test]
fn a_crop_whose_field_was_dug_out_does_not_grow() {
    // The same guard the bush has: between the deadline being set
    // and it coming due, a player may have taken the ground away.
    let world = world_with_a_planted_seed();
    let mut growth = Growth::new();
    growth.on_block_changed(AT.0, AT.1, AT.2);
    growth.step(&world, &EvenSoil, 0.0, 64);
    world.put(AT.0, AT.1 - 1, AT.2, BLOCK_STONE);
    let changes = growth.step(&world, &EvenSoil, CROP_STAGE_SECONDS * 2.0, 64);
    assert!(changes.is_empty(), "it grew out of bare rock");
    assert_eq!(world.get(AT.0, AT.1, AT.2), BLOCK_SEEDS);
}

#[test]
fn a_raided_hive_fills_again_a_comb_at_a_time_in_warm_air_and_not_in_the_cold() {
    use primitive_shared::bees::{hive_holding, honey_in, HIVE_FULL};
    // Hung in air on a trunk beside it, as the generator hangs one: the
    // cell under a hive is where the bees go in, and it must still fill.
    let three_waits = REGROW_SECONDS * (1.0 + REGROW_JITTER) * 3.3;
    for (air, fills) in [(20.0, true), (5.0, false)] {
        let world = TestWorld::default();
        world.put(AT.0 + 1, AT.1, AT.2, BLOCK_LOG);
        world.put(AT.0, AT.1, AT.2, hive_holding(0));
        let mut growth = Growth::seeded(9);
        // One wait: some honey and not all of it -- the comb at a time.
        grow_for(&mut growth, &world, &Air::at(air), REGROW_SECONDS * (1.0 + REGROW_JITTER) * 1.05);
        if fills {
            assert!(
                (1..HIVE_FULL).contains(&honey_in(here(&world))),
                "one wait left a hive holding {}",
                honey_in(here(&world))
            );
        }
        grow_for(&mut growth, &world, &Air::at(air), three_waits);
        let honey = honey_in(here(&world));
        if fills {
            assert_eq!(honey, HIVE_FULL, "a raided hive did not fill in a warm season");
        } else {
            assert_eq!(honey, 0, "a hive filled while its bees could not fly");
        }
    }
}

/// A picked apple leaf in a canopy: more leaves under it, and nothing
/// that is soil or water anywhere near.
fn world_with_a_picked_apple_tree() -> TestWorld {
    let world = TestWorld::default();
    world.put(AT.0, AT.1 - 1, AT.2, BLOCK_APPLE_LEAVES);
    world.put(AT.0, AT.1, AT.2, BLOCK_APPLE_LEAVES_PICKED);
    world
}

#[test]
fn a_picked_apple_tree_fruits_again_after_the_bushs_time_and_not_before() {
    // The two halves of "comes back": not while the clock is still
    // running, even at the soonest the jitter allows, and by the
    // latest it allows, fruit -- told to the clients like any other
    // change.
    let world = world_with_a_picked_apple_tree();
    let mut growth = Growth::seeded(21);
    growth.on_block_changed(AT.0, AT.1, AT.2);
    growth.step(&world, &EvenSoil, 0.0, 64);
    assert_eq!(growth.ripening(), 1, "a picked apple leaf is not on the clock");

    let soonest = REGROW_SECONDS * (1.0 - REGROW_JITTER) * 0.99;
    for _ in 0..40 {
        growth.step(&world, &EvenSoil, soonest / 40.0, 64);
    }
    assert_eq!(
        here(&world),
        BLOCK_APPLE_LEAVES_PICKED,
        "the apples were back before the bush's clock could have run"
    );

    let rest = (REGROW_SECONDS * (1.0 + REGROW_JITTER) - soonest) * 1.05;
    let mut changes = Vec::new();
    for _ in 0..40 {
        changes.extend(growth.step(&world, &EvenSoil, rest / 40.0, 64));
    }
    assert_eq!(here(&world), BLOCK_APPLE_LEAVES_FRUIT, "the picked tree never fruited again");
    assert_eq!(changes.len(), 1, "the fruit was not sent to anybody");
    assert_eq!(changes[0].block_id, BLOCK_APPLE_LEAVES_FRUIT);
}

#[test]
fn a_picked_apple_tree_waits_out_the_cold_and_is_not_killed_by_frost() {
    // A winter's worth of hard frost: no fruit, no dead stalks, and
    // still on the clock. Then a cool day that is no frost but below
    // the fruit's warmth, which is still a wait. Then summer.
    let world = world_with_a_picked_apple_tree();
    let air = Air::at(FROST_C - 8.0);
    let mut growth = Growth::seeded(22);
    grow_for(&mut growth, &world, &air, REGROW_SECONDS * 3.0);
    assert_eq!(
        here(&world),
        BLOCK_APPLE_LEAVES_PICKED,
        "a picked apple tree fruited in a frost, or withered in one"
    );
    assert_eq!(growth.ripening(), 1, "a winter took the tree off the clock");

    air.0.set(FRUIT_SET_C - 1.0);
    grow_for(&mut growth, &world, &air, REGROW_SECONDS * 3.0);
    assert_eq!(here(&world), BLOCK_APPLE_LEAVES_PICKED, "apples set in air too cool to set them");

    air.0.set(EvenSoil::AIR_C);
    grow_for(&mut growth, &world, &air, REGROW_SECONDS * 1.3);
    assert_eq!(here(&world), BLOCK_APPLE_LEAVES_FRUIT, "the summer did not bring the apples back");
}

#[test]
fn an_apple_leaf_that_never_bore_fruit_never_will() {
    // **The count a tree is grown with is the count it keeps.** The
    // sample walks the canopy round a player a cell at a time, and
    // when every bare apple leaf ripened it turned a tree of six
    // apples into a tree of forty. Told about the cell and sampled
    // round it for a long while, a plain leaf stays a leaf.
    let world = TestWorld::default();
    world.put(AT.0, AT.1, AT.2, BLOCK_APPLE_LEAVES);
    let mut growth = Growth::seeded(23);
    growth.watch(vec![(AT.0 as f32, AT.1 as f32, AT.2 as f32)]);
    growth.on_block_changed(AT.0, AT.1, AT.2);
    for _ in 0..400 {
        growth.step(&world, &EvenSoil, REGROW_SECONDS * 0.05, 64);
    }
    assert_eq!(growth.ripening(), 0, "a plain apple leaf went on the clock");
    assert_eq!(here(&world), BLOCK_APPLE_LEAVES, "a plain apple leaf grew apples");
}

fn world_with_a_picked_bush() -> TestWorld {
    let world = TestWorld::default();
    world.put(AT.0, AT.1 - 1, AT.2, BLOCK_GRASS);
    world.put(AT.0, AT.1, AT.2, BLOCK_BARE_BUSH);
    world
}

/// Runs enough ticks for anything with a deadline to reach it.
fn wait_it_out(growth: &mut Growth, world: &TestWorld) -> Vec<BlockChange> {
    let mut changes = Vec::new();
    for _ in 0..40 {
        changes.extend(growth.step(world, &EvenSoil, REGROW_SECONDS * 0.1, 64));
    }
    changes
}

#[test]
fn a_nest_due_while_unloaded_does_not_restart_its_wait() {
    let world = TestWorld::default();
    world.put(AT.0, AT.1 - 1, AT.2, BLOCK_LOG);
    world.put(AT.0, AT.1, AT.2, BLOCK_NEST);
    let mut growth = Growth::seeded(1);
    growth.consider(&world, &EvenSoil, AT);
    world.missing_cell(AT.0, AT.1, AT.2);
    assert!(wait_it_out(&mut growth, &world).is_empty());
    assert_eq!(here(&world), BLOCK_NEST);
    world.load_cell(AT.0, AT.1, AT.2);
    growth.on_block_changed(AT.0, AT.1, AT.2);
    growth.step(&world, &EvenSoil, 0.05, 64);
    assert_eq!(here(&world), primitive_shared::types::BLOCK_NEST_EGGS);
}

#[test]
fn a_picked_bush_fills_again() {
    let world = world_with_a_picked_bush();
    let mut growth = Growth::seeded(1);
    growth.on_block_changed(AT.0, AT.1, AT.2);

    // Not immediately: a bush that came back the moment you picked
    // it would make the berries a button rather than a place.
    let soon = growth.step(&world, &EvenSoil, 1.0, 64);
    assert!(soon.is_empty(), "it came back at once");
    assert_eq!(world.get(AT.0, AT.1, AT.2), BLOCK_BARE_BUSH);

    let changes = wait_it_out(&mut growth, &world);
    assert_eq!(changes.len(), 1, "it never came back");
    assert_eq!(changes[0].block_id, BLOCK_BERRY_BUSH);
    assert_eq!(world.get(AT.0, AT.1, AT.2), BLOCK_BERRY_BUSH);
    assert_eq!(growth.ripening(), 0);
}

#[test]
fn a_hedgerow_does_not_ripen_in_lockstep() {
    // Twenty bushes picked in one sweep have to come back over a
    // spread of time, or a world reads as a spreadsheet.
    let world = TestWorld::default();
    let mut growth = Growth::seeded(4242);
    for i in 0..20 {
        world.put(i, 20, 0, BLOCK_GRASS);
        world.put(i, 21, 0, BLOCK_BARE_BUSH);
        growth.on_block_changed(i, 21, 0);
    }
    growth.step(&world, &EvenSoil, 0.05, 64);
    assert_eq!(growth.ripening(), 20);

    // Step in slices and count how many distinct slices produced a
    // bush. If they were all on the same deadline this is one.
    let mut slices_with_a_bush = 0;
    for _ in 0..40 {
        if !growth.step(&world, &EvenSoil, REGROW_SECONDS * 0.05, 64).is_empty() {
            slices_with_a_bush += 1;
        }
    }
    assert!(
        slices_with_a_bush > 2,
        "all twenty came back in {slices_with_a_bush} slice(s)"
    );
}

#[test]
fn the_sample_finds_a_bush_nobody_told_it_about() {
    // The restart case, and the reason the sample exists: a bush
    // picked before a shutdown would otherwise stay bare forever.
    let world = world_with_a_picked_bush();
    let mut growth = Growth::seeded(7);
    growth.watch(vec![(AT.0 as f32, AT.1 as f32, AT.2 as f32)]);

    // No notification at any point -- only the sample. Three
    // minutes of ticks: the sample is a safety net rather than a
    // search, and finding one particular cell in the volume around
    // a player is meant to take a while.
    for _ in 0..4000 {
        growth.step(&world, &EvenSoil, 0.05, 64);
        if growth.ripening() > 0 {
            break;
        }
    }
    assert_eq!(growth.ripening(), 1, "the sample never found it");
}

#[test]
fn a_hard_frost_strips_every_berry_and_the_cold_keeps_it_bare() {
    // The winter as a hunter's season: a bush, a bilberry and a
    // strawberry in full fruit, a frost, and a player standing among
    // them. Everything drops, and nothing comes back while it is cold.
    let world = TestWorld::default();
    let plants = [
        (0, BLOCK_BERRY_BUSH, BLOCK_BARE_BUSH),
        (1, BLOCK_BILBERRY, BLOCK_BILBERRY_BARE),
        (2, BLOCK_STRAWBERRY, BLOCK_STRAWBERRY_BARE),
    ];
    for (x, fruit, _) in plants {
        world.put(x, 20, 0, BLOCK_GRASS);
        world.put(x, 21, 0, fruit);
    }
    let mut growth = Growth::seeded(11);
    growth.watch(vec![(1.0, 21.0, 0.0)]);
    let frost = Air::at(FROST_C - 1.0);
    for _ in 0..6000 {
        growth.step(&world, &frost, 0.05, 64);
    }
    for (x, fruit, bare) in plants {
        assert_eq!(world.get(x, 21, 0), bare, "{fruit} kept its berries through a frost");
    }
    // A whole regrowth in the cold, and still bare.
    for _ in 0..40 {
        growth.step(&world, &frost, REGROW_SECONDS * 0.1, 64);
    }
    for (x, _, bare) in plants {
        assert_eq!(world.get(x, 21, 0), bare, "a berry set again in the frost");
    }
}

#[test]
fn the_frost_leaves_the_rose_hips() {
    // The same frost that strips a berry bush beside it: the dog rose
    // keeps its hips, which is what it is for.
    use primitive_shared::types::BLOCK_ROSEHIP_BUSH;
    let world = TestWorld::default();
    world.put(0, 20, 0, BLOCK_GRASS);
    world.put(0, 21, 0, BLOCK_BERRY_BUSH);
    world.put(1, 20, 0, BLOCK_GRASS);
    world.put(1, 21, 0, BLOCK_ROSEHIP_BUSH);
    let mut growth = Growth::seeded(13);
    growth.watch(vec![(0.5, 21.0, 0.0)]);
    let frost = Air::at(FROST_C - 1.0);
    for _ in 0..6000 {
        growth.step(&world, &frost, 0.05, 64);
    }
    assert_eq!(world.get(0, 21, 0), BLOCK_BARE_BUSH, "the frost missed the berry bush, so it proved nothing");
    assert_eq!(world.get(1, 21, 0), BLOCK_ROSEHIP_BUSH, "the frost took the rose hips");
}

#[test]
fn a_picked_dog_rose_fruits_again_in_warm_air() {
    use primitive_shared::types::{BLOCK_ROSEHIP_BARE, BLOCK_ROSEHIP_BUSH};
    let world = TestWorld::default();
    world.put(AT.0, AT.1 - 1, AT.2, BLOCK_GRASS);
    world.put(AT.0, AT.1, AT.2, BLOCK_ROSEHIP_BARE);
    let mut growth = Growth::seeded(14);
    growth.on_block_changed(AT.0, AT.1, AT.2);
    wait_it_out(&mut growth, &world);
    assert_eq!(world.get(AT.0, AT.1, AT.2), BLOCK_ROSEHIP_BUSH, "a picked dog rose never set hips again");
}

#[test]
fn a_cool_night_above_the_frost_line_leaves_the_berries_alone() {
    let world = TestWorld::default();
    world.put(0, 20, 0, BLOCK_GRASS);
    world.put(0, 21, 0, BLOCK_BERRY_BUSH);
    let mut growth = Growth::seeded(12);
    growth.watch(vec![(0.0, 21.0, 0.0)]);
    let chilly = Air::at(FROST_C + 3.0);
    for _ in 0..6000 {
        growth.step(&world, &chilly, 0.05, 64);
    }
    assert_eq!(world.get(0, 21, 0), BLOCK_BERRY_BUSH, "a bush dropped its berries above freezing");
}

#[test]
fn the_sample_costs_nothing_when_nobody_is_playing() {
    // An empty server must not be doing block reads in a loop.
    let world = world_with_a_picked_bush();
    let mut growth = Growth::seeded(7);
    for _ in 0..100 {
        growth.step(&world, &EvenSoil, 0.05, 64);
    }
    assert_eq!(growth.ripening(), 0, "the sample ran with nobody watching");
}

#[test]
fn a_bush_that_was_dug_up_does_not_come_back() {
    // Between the deadline and the moment it fires, a player can dig
    // the ground out or build through the cell. Writing a bush over
    // whatever is there instead is worse than losing the bush.
    let world = world_with_a_picked_bush();
    let mut growth = Growth::seeded(3);
    growth.on_block_changed(AT.0, AT.1, AT.2);
    growth.step(&world, &EvenSoil, 0.05, 64);
    assert_eq!(growth.ripening(), 1);

    world.put(AT.0, AT.1, AT.2, BLOCK_STONE);
    let changes = wait_it_out(&mut growth, &world);
    assert!(changes.is_empty(), "a bush grew inside a block of stone");
    assert_eq!(world.get(AT.0, AT.1, AT.2), BLOCK_STONE);
}

#[test]
fn a_bush_left_hanging_in_the_air_does_not_come_back() {
    let world = world_with_a_picked_bush();
    let mut growth = Growth::seeded(3);
    growth.on_block_changed(AT.0, AT.1, AT.2);
    growth.step(&world, &EvenSoil, 0.05, 64);
    // The soil under it is gone.
    world.put(AT.0, AT.1 - 1, AT.2, BLOCK_STONE);
    let changes = wait_it_out(&mut growth, &world);
    assert!(changes.is_empty(), "a bush ripened on bare rock");
}

#[test]
fn nothing_but_a_bare_bush_is_ever_queued() {
    let world = TestWorld::default();
    world.put(0, 20, 0, BLOCK_DIRT);
    world.put(0, 21, 0, BLOCK_BERRY_BUSH); // already full
    world.put(1, 21, 0, BLOCK_STONE);
    let mut growth = Growth::seeded(1);
    growth.on_block_changed(0, 21, 0);
    growth.on_block_changed(1, 21, 0);
    growth.on_block_changed(9, 9, 9); // air
    growth.step(&world, &EvenSoil, 0.05, 64);
    assert_eq!(growth.ripening(), 0);
}

#[test]
fn the_queue_respects_its_budget() {
    let world = TestWorld::default();
    let mut growth = Growth::seeded(1);
    for i in 0..5000 {
        growth.on_block_changed(i, 30, 0);
    }
    growth.step(&world, &EvenSoil, 0.05, 32);
    assert_eq!(growth.pending(), 5000 - 32);
}

/// Turf a cell under `AT` and out to `size` either way, under open sky.
fn a_lawn(size: i32) -> TestWorld {
    let world = TestWorld::default();
    for dz in -size..=size {
        for dx in -size..=size {
            world.put(AT.0 + dx, AT.1 - 1, AT.2 + dz, BLOCK_GRASS);
        }
    }
    world
}

/// Asks the plant at `from` to sow `times` times, and says what came up.
fn sow(growth: &mut Growth, world: &TestWorld, soil: &dyn Soil, from: Cell, times: usize) -> Vec<BlockChange> {
    (0..times).filter_map(|_| growth.spread(world, soil, from)).collect()
}

#[test]
fn a_tuft_of_grass_sows_the_open_turf_round_it() {
    let world = a_lawn(4);
    world.put(AT.0, AT.1, AT.2, BLOCK_TALL_GRASS);
    let mut growth = Growth::seeded(31);
    let sown = sow(&mut growth, &world, &EvenSoil, AT, 400);
    assert!(!sown.is_empty(), "four hundred tries and the grass sowed nothing");
    for change in &sown {
        assert_eq!(change.block_id, BLOCK_TALL_GRASS);
        assert!(
            (change.global_x - AT.0).abs() <= SPREAD_REACH && (change.global_z - AT.2).abs() <= SPREAD_REACH,
            "grass sowed itself {} columns off",
            (change.global_x - AT.0).abs().max((change.global_z - AT.2).abs())
        );
        assert_eq!(world.get(change.global_x, change.global_y - 1, change.global_z), BLOCK_GRASS);
    }
}

#[test]
fn a_cut_meadow_fills_in_over_an_evening_and_stops_short_of_a_lawn() {
    // **What `CROWD` promises, as a field.** One tuft in the middle of a
    // bare lawn thirteen wide, and every plant asked to sow over and over:
    // the patch fills, and no five-by-five of it ever holds more than
    // `CROWD` -- so the thirteen-by-thirteen, which nine such patches
    // cover, holds nine times that at most. Never a carpet a player cannot
    // see the ground through.
    let world = a_lawn(6);
    world.put(AT.0, AT.1, AT.2, BLOCK_TALL_GRASS);
    let mut growth = Growth::seeded(32);
    for _ in 0..60 {
        for dz in -6..=6 {
            for dx in -6..=6 {
                let at = (AT.0 + dx, AT.1, AT.2 + dz);
                if world.get(at.0, at.1, at.2) == BLOCK_TALL_GRASS {
                    growth.spread(&world, &EvenSoil, at);
                }
            }
        }
    }
    let tufts = (-6..=6)
        .flat_map(|dz| (-6..=6).map(move |dx| (dx, dz)))
        .filter(|&(dx, dz)| world.get(AT.0 + dx, AT.1, AT.2 + dz) == BLOCK_TALL_GRASS)
        .count();
    assert!(tufts >= 169 / 8, "a whole season of sowing left {tufts} tufts on 169 cells of turf");
    assert!(tufts <= 9 * CROWD as usize, "the meadow grew into a lawn: {tufts} tufts on 169 cells");
    // ...and the promise itself, patch by patch.
    for cz in -4..=4 {
        for cx in -4..=4 {
            let patch = (-2..=2)
                .flat_map(|dz| (-2..=2).map(move |dx| (dx, dz)))
                .filter(|&(dx, dz)| world.get(AT.0 + cx + dx, AT.1, AT.2 + cz + dz) == BLOCK_TALL_GRASS)
                .count();
            assert!(patch <= CROWD as usize, "a five-by-five of the meadow holds {patch} tufts");
        }
    }
}

#[test]
fn a_tuft_sows_nothing_into_a_strip_mown_round_it_until_the_stubble_has_grown_back() {
    // The tufts came back on a strip a player had just cleared within
    // minutes, sown from the ones left standing, while the turf under them
    // was still stubble: grass that "appears by itself". The meadow grows
    // back first, on its own clock; the plants follow.
    use primitive_shared::garden::mown;
    let world = TestWorld::default();
    for dz in -4..=4 {
        for dx in -4..=4 {
            world.put(AT.0 + dx, AT.1 - 1, AT.2 + dz, mown(BLOCK_GRASS).unwrap());
        }
    }
    world.put(AT.0, AT.1, AT.2, BLOCK_TALL_GRASS);
    let mut growth = Growth::seeded(33);
    let sown = sow(&mut growth, &world, &EvenSoil, AT, 400);
    assert!(sown.is_empty(), "a tuft sowed {} tufts into stubble", sown.len());
    // ...and the same strip grown back takes them again.
    for dz in -4..=4 {
        for dx in -4..=4 {
            world.put(AT.0 + dx, AT.1 - 1, AT.2 + dz, BLOCK_GRASS);
        }
    }
    assert!(!sow(&mut growth, &world, &EvenSoil, AT, 400).is_empty(), "a grown-back meadow was never sown");
}

#[test]
fn nothing_is_sown_under_a_roof_beside_a_players_floor_or_into_a_frost() {
    let tuft = || {
        let world = a_lawn(4);
        world.put(AT.0, AT.1, AT.2, BLOCK_TALL_GRASS);
        world
    };
    // A slab of stone overhead: a cave, a house.
    let roofed = tuft();
    for dz in -4..=4 {
        for dx in -4..=4 {
            roofed.put(AT.0 + dx, AT.1 + 3, AT.2 + dz, BLOCK_STONE);
        }
    }
    let mut growth = Growth::seeded(33);
    assert!(sow(&mut growth, &roofed, &EvenSoil, AT, 400).is_empty(), "grass grew under a roof");

    // Planks laid in the turf round the tuft: nothing comes up against them.
    let floored = tuft();
    let planks = [(1, 1), (-2, 0), (0, -2), (2, -1)];
    for (dx, dz) in planks {
        floored.put(AT.0 + dx, AT.1 - 1, AT.2 + dz, primitive_shared::types::BLOCK_PLANKS);
    }
    for change in sow(&mut growth, &floored, &EvenSoil, AT, 400) {
        for (dx, dz) in planks {
            assert!(
                (change.global_x - AT.0 - dx).abs() > 1 || (change.global_z - AT.2 - dz).abs() > 1,
                "grass came up against a player's floor at ({}, {})",
                change.global_x,
                change.global_z
            );
        }
    }

    // A hard frost: not a blade.
    let frozen = tuft();
    assert!(sow(&mut growth, &frozen, &Air::at(0.0), AT, 400).is_empty(), "grass was sown in a frost");
}

#[test]
fn a_fern_spreads_in_the_shade_of_a_canopy_and_grass_does_not() {
    // The forest floor's rule, from the growth side: what the generator
    // plants under a wood is what grows back there.
    let shaded = |plant: BlockId| {
        let world = a_lawn(4);
        for dz in -6..=6 {
            for dx in -6..=6 {
                world.put(AT.0 + dx, AT.1 + 5, AT.2 + dz, BLOCK_LEAVES);
            }
        }
        world.put(AT.0, AT.1, AT.2, plant);
        let mut growth = Growth::seeded(34);
        sow(&mut growth, &world, &EvenSoil, AT, 400).len()
    };
    assert_eq!(shaded(BLOCK_TALL_GRASS), 0, "grass spread under a closed canopy");
    assert!(shaded(BLOCK_FERN) > 0, "a fern would not spread in the shade it lives in");
    // ...and a fern in the open stays where it is.
    let world = a_lawn(4);
    world.put(AT.0, AT.1, AT.2, BLOCK_FERN);
    let mut growth = Growth::seeded(35);
    assert!(sow(&mut growth, &world, &EvenSoil, AT, 400).is_empty(), "a fern spread into full sun");
}

#[test]
fn a_berry_sows_a_picked_shrub_and_a_stand_stays_a_stand() {
    let world = a_lawn(4);
    world.put(AT.0, AT.1, AT.2, BLOCK_STRAWBERRY);
    let mut growth = Growth::seeded(36);
    let sown = sow(&mut growth, &world, &EvenSoil, AT, 2000);
    assert!(!sown.is_empty(), "a wild strawberry never spread");
    assert!(sown.iter().all(|c| c.block_id == BLOCK_STRAWBERRY_BARE), "a sown strawberry came up in fruit");
    assert!(sown.len() < KIN, "one strawberry sowed a patch of {} -- a larder, not a find", sown.len() + 1);
}

#[test]
fn a_nettle_shoot_grows_into_two_cells_and_waits_under_a_ceiling() {
    use primitive_shared::types::{plant_shoot, PLANT_TOP};
    let open = a_lawn(1);
    open.put(AT.0, AT.1, AT.2, plant_shoot(BLOCK_NETTLE));
    let mut growth = Growth::seeded(37);
    let changes = grow_for(&mut growth, &open, &EvenSoil, REGROW_SECONDS * 1.4);
    assert_eq!(here(&open), BLOCK_NETTLE, "the shoot never grew");
    assert_eq!(open.get(AT.0, AT.1 + 1, AT.2), BLOCK_NETTLE | PLANT_TOP, "a nettle grew without its upper half");
    assert!(changes.iter().any(|c| c.block_id == BLOCK_NETTLE | PLANT_TOP), "the upper half was not sent");

    let under = a_lawn(1);
    under.put(AT.0, AT.1, AT.2, plant_shoot(BLOCK_NETTLE));
    under.put(AT.0, AT.1 + 1, AT.2, BLOCK_STONE);
    let mut growth = Growth::seeded(38);
    grow_for(&mut growth, &under, &EvenSoil, REGROW_SECONDS * 1.4);
    assert_eq!(here(&under), plant_shoot(BLOCK_NETTLE), "a shoot under a stone grew anyway");
    assert_eq!(under.get(AT.0, AT.1 + 1, AT.2), BLOCK_STONE, "a nettle grew through a stone");

    // ...and not in the cold: a shoot comes up in spring.
    let cold = a_lawn(1);
    cold.put(AT.0, AT.1, AT.2, plant_shoot(BLOCK_NETTLE));
    let mut growth = Growth::seeded(39);
    grow_for(&mut growth, &cold, &Air::at(GREEN_UP_C - 3.0), REGROW_SECONDS * 3.0);
    assert_eq!(here(&cold), plant_shoot(BLOCK_NETTLE), "a shoot grew in air too cold to green in");
}

#[test]
fn a_picked_bilberry_fruits_again_in_warm_air_and_waits_out_the_cold() {
    let world = a_lawn(1);
    world.put(AT.0, AT.1, AT.2, BLOCK_BILBERRY_BARE);
    let air = Air::at(FRUIT_SET_C - 2.0);
    let mut growth = Growth::seeded(40);
    grow_for(&mut growth, &world, &air, REGROW_SECONDS * 2.0);
    assert_eq!(here(&world), BLOCK_BILBERRY_BARE, "bilberries set in air too cool for fruit");
    air.0.set(EvenSoil::AIR_C);
    grow_for(&mut growth, &world, &air, REGROW_SECONDS * 1.4);
    assert_eq!(here(&world), BLOCK_BILBERRY, "a picked bilberry never fruited again");
}

#[test]
fn a_tree_drops_a_seedling_into_a_gap_and_the_seedling_grows_in_its_parents_bark() {
    // A birch leaf high over a wide lawn: the seedling that comes up is a
    // birch sapling standing on turf under open sky, it is on the young
    // tree's clock at once, and it grows into a birch.
    let world = a_lawn(10);
    let leaf = (AT.0, AT.1 + 9, AT.2);
    world.put(leaf.0, leaf.1, leaf.2, BLOCK_BIRCH_LEAVES);
    let mut growth = Growth::seeded(41);
    let mut planted = Vec::new();
    for _ in 0..50 {
        planted = growth.seed_tree(&world, &EvenSoil, leaf);
        if !planted.is_empty() {
            break;
        }
    }
    let foot = planted
        .iter()
        .filter(|c| is_branch(c.block_id))
        .min_by_key(|c| c.global_y)
        .expect("fifty tries and no seedling in an open lawn");
    let root = (foot.global_x, foot.global_y, foot.global_z);
    assert_eq!(world.get(root.0, root.1 - 1, root.2), BLOCK_GRASS, "a seedling rooted in something but turf");
    assert!(planted.iter().filter(|c| is_branch(c.block_id)).all(|c| is_birch_wood(c.block_id)), "a birch dropped an oak");
    assert!(young_root(&world, root), "the seedling is not a young tree the clock can grow");

    growth.step(&world, &EvenSoil, 0.0, 64);
    for _ in 0..(TREE_STAGES as usize + 2) {
        growth.step(&world, &EvenSoil, TREE_STAGE_SECONDS * 1.3, 64);
    }
    let foot = world.get(root.0, root.1, root.2);
    assert!(
        branch_width(foot).is_some_and(|w| w >= GROWN_FOOT) && is_birch_wood(foot),
        "the seedling grew into {} and not a grown birch",
        primitive_shared::types::block_name(foot)
    );
}

#[test]
fn a_seedling_never_comes_up_under_the_crowns_or_in_a_frost() {
    let world = a_lawn(10);
    for dz in -10..=10 {
        for dx in -10..=10 {
            world.put(AT.0 + dx, AT.1 + 9, AT.2 + dz, BLOCK_LEAVES);
        }
    }
    let mut growth = Growth::seeded(42);
    for _ in 0..200 {
        assert!(growth.seed_tree(&world, &EvenSoil, (AT.0, AT.1 + 9, AT.2)).is_empty(), "a seedling grew in deep shade");
    }
    let open = a_lawn(10);
    open.put(AT.0, AT.1 + 9, AT.2, BLOCK_LEAVES);
    for _ in 0..200 {
        assert!(growth.seed_tree(&open, &Air::at(0.0), (AT.0, AT.1 + 9, AT.2)).is_empty(), "a seedling grew in a frost");
    }
}

#[test]
fn bare_earth_beside_turf_greens_in_the_open_and_not_indoors() {
    let dug = (AT.0, AT.1 - 1, AT.2);
    let world = a_lawn(2);
    world.put(dug.0, dug.1, dug.2, BLOCK_DIRT);
    assert!(green_up(&world, &EvenSoil, dug).is_some(), "a dug patch in a meadow never greened");
    // Stubble, not a finished meadow in one frame: the blades wait for the
    // mown turf's own clock.
    assert!(
        primitive_shared::garden::is_mown(world.get(dug.0, dug.1, dug.2)),
        "bare earth greened straight into a knee-high meadow"
    );

    let indoors = a_lawn(2);
    indoors.put(dug.0, dug.1, dug.2, BLOCK_DIRT);
    indoors.put(AT.0, AT.1 + 2, AT.2, primitive_shared::types::BLOCK_PLANKS);
    assert!(green_up(&indoors, &EvenSoil, dug).is_none(), "an earth floor under a roof grew turf");

    let alone = TestWorld::default();
    alone.put(dug.0, dug.1, dug.2, BLOCK_DIRT);
    assert!(green_up(&alone, &EvenSoil, dug).is_none(), "earth with no turf beside it greened out of nothing");
}

#[test]
fn a_birch_sapling_grows_into_a_birch_in_white_bark() {
    let world = TestWorld::default();
    for dz in -7..=7 {
        for dx in -7..=7 {
            world.put(AT.0 + dx, AT.1 - 1, AT.2 + dz, BLOCK_GRASS);
        }
    }
    let variant = young_tree_variant(AT.0, AT.2);
    for ((dx, dy, dz), id) in tree_stage_cells(0, variant, BLOCK_BIRCH_LEAVES, |_, _| 0).unwrap() {
        world.put(AT.0 + dx, AT.1 - 1 + dy, AT.2 + dz, id);
    }
    // Every leaf picked off first: the bark alone has to say "birch".
    for dy in 0..8 {
        for dz in -2..=2 {
            for dx in -2..=2 {
                if world.get(AT.0 + dx, AT.1 + dy, AT.2 + dz) == BLOCK_BIRCH_LEAVES {
                    world.put(AT.0 + dx, AT.1 + dy, AT.2 + dz, BLOCK_AIR);
                }
            }
        }
    }
    let mut growth = Growth::seeded(43);
    growth.on_block_changed(AT.0, AT.1, AT.2);
    growth.step(&world, &EvenSoil, 0.0, 64);
    for _ in 0..(TREE_STAGES as usize + 2) {
        growth.step(&world, &EvenSoil, TREE_STAGE_SECONDS * 1.3, 64);
    }
    let foot = world.get(AT.0, AT.1, AT.2);
    assert!(branch_width(foot).is_some_and(|w| w >= GROWN_FOOT), "a birch sapling stopped growing");
    let oak = (0..20)
        .flat_map(|dy| (-4..=4).flat_map(move |dz| (-4..=4).map(move |dx| (dx, dy, dz))))
        .filter(|&(dx, dy, dz)| {
            let b = world.get(AT.0 + dx, AT.1 + dy, AT.2 + dz);
            is_branch(b) && !is_birch_wood(b)
        })
        .count();
    assert_eq!(oak, 0, "a birch grew {oak} pieces of oak");
}

#[test]
fn one_bush_is_only_queued_once() {
    // A player who clicks a bare bush repeatedly must not be able to
    // pile up deadlines for it -- or, worse, reset the one it has.
    let world = world_with_a_picked_bush();
    let mut growth = Growth::seeded(9);
    for _ in 0..50 {
        growth.on_block_changed(AT.0, AT.1, AT.2);
    }
    growth.step(&world, &EvenSoil, 0.05, 64);
    assert_eq!(growth.ripening(), 1);
}

/// How long, in steps of a hundredth of the bush's wait, a picked bush
/// standing in `ground` takes to fill.
fn steps_to_fill(ground: BlockId) -> usize {
    let world = TestWorld::default();
    world.put(AT.0, AT.1 - 1, AT.2, ground);
    world.put(AT.0, AT.1, AT.2, BLOCK_BARE_BUSH);
    let mut growth = Growth::seeded(810);
    growth.on_block_changed(AT.0, AT.1, AT.2);
    for step in 0..1000 {
        growth.step(&world, &EvenSoil, REGROW_SECONDS / 100.0, 64);
        if world.get(AT.0, AT.1, AT.2) == BLOCK_BERRY_BUSH {
            return step;
        }
    }
    panic!("a bush in {ground:#x} never filled");
}

#[test]
fn a_bush_in_a_fed_pot_fills_sooner_and_one_in_an_overfed_pot_later_than_in_plain_earth() {
    use primitive_shared::garden::{pot_at, OVERFED};
    let plain = steps_to_fill(pot_at(0));
    let fed = steps_to_fill(pot_at(2));
    let overfed = steps_to_fill(pot_at(OVERFED));
    assert!(fed < plain, "feeding the pot did not hurry the bush: {fed} against {plain}");
    assert!(overfed > plain, "an overfed pot did not slow the bush: {overfed} against {plain}");
    // ...and a pot of plain earth is plain earth: the wild bush's pace.
    let wild = steps_to_fill(BLOCK_GRASS);
    assert_eq!(plain, wild, "a plain pot was not the ground's pace");
}

#[test]
fn mown_turf_grows_back_in_warm_air_and_waits_out_the_cold() {
    use primitive_shared::garden::{is_mown, mown, MOWN_REGROW_SECONDS};
    let world = TestWorld::default();
    let turf = (AT.0, AT.1 - 1, AT.2);
    world.put(turf.0, turf.1, turf.2, mown(BLOCK_GRASS).unwrap());
    let air = Air::at(-2.0);
    let mut growth = Growth::seeded(811);
    growth.on_block_changed(turf.0, turf.1, turf.2);
    growth.step(&world, &air, 0.0, 64);
    for _ in 0..40 {
        growth.step(&world, &air, MOWN_REGROW_SECONDS * 0.05, 64);
    }
    assert!(is_mown(world.get(turf.0, turf.1, turf.2)), "a meadow mown in the frost grew back in it");
    air.0.set(15.0);
    for _ in 0..40 {
        growth.step(&world, &air, MOWN_REGROW_SECONDS * 0.05, 64);
    }
    assert_eq!(world.get(turf.0, turf.1, turf.2), BLOCK_GRASS, "a mown meadow never grew back in warm air");
    // ...and not before its wait is up.
    let early = TestWorld::default();
    early.put(turf.0, turf.1, turf.2, mown(BLOCK_GRASS).unwrap());
    let mut growth = Growth::seeded(812);
    growth.on_block_changed(turf.0, turf.1, turf.2);
    growth.step(&early, &EvenSoil, 0.0, 64);
    for _ in 0..10 {
        growth.step(&early, &EvenSoil, MOWN_REGROW_SECONDS * 0.05, 64);
    }
    assert!(is_mown(early.get(turf.0, turf.1, turf.2)), "a mown meadow grew back in half its wait");
}

/// The dry country's grounds are mown by the green turf's bit
/// (`garden::carries_blades`), so they must be on its clock too: a savanna
/// strip cut today is a lawn of stubble for its wait and then straw again,
/// not straw at the next remesh and not stubble for ever.
#[test]
fn mown_dry_turf_and_sandy_soil_grow_back_on_the_meadows_own_clock() {
    use primitive_shared::garden::{is_mown, mown, MOWN_REGROW_SECONDS};
    use primitive_shared::types::{BLOCK_DRY_TURF, BLOCK_LATERITE, BLOCK_SANDY_SOIL};
    for ground in [BLOCK_DRY_TURF, BLOCK_SANDY_SOIL, BLOCK_LATERITE] {
        let world = TestWorld::default();
        let turf = (AT.0, AT.1 - 1, AT.2);
        world.put(turf.0, turf.1, turf.2, mown(ground).unwrap());
        let mut growth = Growth::seeded(814);
        growth.on_block_changed(turf.0, turf.1, turf.2);
        growth.step(&world, &EvenSoil, 0.0, 64);
        for _ in 0..10 {
            growth.step(&world, &EvenSoil, MOWN_REGROW_SECONDS * 0.05, 64);
        }
        assert!(is_mown(world.get(turf.0, turf.1, turf.2)), "{ground}: mown dry ground grew back in half its wait");
        for _ in 0..40 {
            growth.step(&world, &EvenSoil, MOWN_REGROW_SECONDS * 0.05, 64);
        }
        assert_eq!(world.get(turf.0, turf.1, turf.2), ground, "{ground}: mown dry ground never grew back");
    }
}

#[test]
fn nothing_greens_under_water_neither_the_stubble_nor_the_bare_earth() {
    use primitive_shared::garden::{is_mown, mown, MOWN_REGROW_SECONDS};
    let water = primitive_shared::fluid::with_depth(primitive_shared::fluid::SOURCE_DEPTH);
    let world = a_lawn(2);
    let stubble = (AT.0, AT.1 - 1, AT.2);
    let earth = (AT.0 + 1, AT.1 - 1, AT.2);
    world.put(stubble.0, stubble.1, stubble.2, mown(BLOCK_GRASS).unwrap());
    world.put(earth.0, earth.1, earth.2, BLOCK_DIRT);
    for (x, y, z) in [stubble, earth] {
        world.put(x, y + 1, z, water);
    }
    assert!(green_up(&world, &EvenSoil, earth).is_none(), "earth under water greened over");
    let mut growth = Growth::seeded(813);
    growth.on_block_changed(stubble.0, stubble.1, stubble.2);
    growth.step(&world, &EvenSoil, 0.0, 64);
    for _ in 0..60 {
        growth.step(&world, &EvenSoil, MOWN_REGROW_SECONDS * 0.05, 64);
    }
    assert!(is_mown(world.get(stubble.0, stubble.1, stubble.2)), "mown turf grew its blades back under water");
}

// ---- the prickly pear ----

fn world_with_a_prickly_pear(stage: primitive_shared::opuntia::Stage) -> TestWorld {
    let world = TestWorld::default();
    world.put(AT.0, AT.1 - 1, AT.2, BLOCK_SAND);
    world.put(AT.0, AT.1, AT.2, primitive_shared::opuntia::at_stage(stage));
    world
}

fn opuntia_here(world: &TestWorld) -> Option<primitive_shared::opuntia::Stage> {
    primitive_shared::opuntia::stage(here(world))
}

#[test]
fn shade_slows_the_field_and_the_pear_waits_for_sun_to_flower() {
    use primitive_shared::opuntia::Stage;
    let air = Air::at(27.0);
    for (world, shaded) in [(world_with_a_planted_seed(), 0.55), (world_with_a_prickly_pear(Stage::Cutting), 0.55),
                            (world_with_a_prickly_pear(Stage::Grown), 0.0)] {
        for (cover, expected) in [(BLOCK_STONE, 0.0), (BLOCK_LEAVES, shaded), (BLOCK_AIR, 1.0)] {
            world.put(AT.0, AT.1 + 3, AT.2, cover);
            assert!(matches!(look(&world, &air, AT, here(&world)), Look::Growing(rate) if rate == expected));
        }
    }
}

#[test]
fn a_planted_pad_grows_a_pad_at_a_time_in_warm_air_and_waits_out_the_cool() {
    use primitive_shared::opuntia::{Stage, PAD_GROWS_C};
    // **A pad a player sets in the sand becomes a clump** -- the whole of
    // how a stand is made -- a pad per wait, in warm air only: a cool
    // spell stops the clock and does not kill it.
    let world = world_with_a_prickly_pear(Stage::Cutting);
    let air = Air::at(PAD_GROWS_C - 3.0);
    let mut growth = Growth::seeded(41);
    grow_for(&mut growth, &world, &air, REGROW_SECONDS * 3.0);
    assert_eq!(opuntia_here(&world), Some(Stage::Cutting), "a pad grew in air too cool for it");
    assert_eq!(growth.ripening(), 1, "the cool took the pad off the clock");
    air.0.set(PAD_GROWS_C + 2.0);
    for want in [Stage::Pair, Stage::Young, Stage::Grown] {
        grow_for(&mut growth, &world, &air, REGROW_SECONDS * 1.3);
        assert_eq!(opuntia_here(&world), Some(want), "the pad did not grow its next pad in a wait");
    }
}

#[test]
fn a_grown_clump_flowers_and_fruits_only_in_the_heat_and_stops_at_its_fruit() {
    use primitive_shared::opuntia::{Stage, FLOWERS_C, PAD_GROWS_C};
    // Warm enough to grow pads, not to flower: a temperate summer's day.
    let world = world_with_a_prickly_pear(Stage::Grown);
    let air = Air::at(PAD_GROWS_C + 4.0);
    let mut growth = Growth::seeded(42);
    grow_for(&mut growth, &world, &air, REGROW_SECONDS * 4.0);
    assert_eq!(opuntia_here(&world), Some(Stage::Grown), "a clump flowered out of season");
    // The desert's summer.
    air.0.set(FLOWERS_C + 6.0);
    grow_for(&mut growth, &world, &air, REGROW_SECONDS * 1.3);
    assert_eq!(opuntia_here(&world), Some(Stage::Flowering), "the heat did not flower the clump");
    grow_for(&mut growth, &world, &air, REGROW_SECONDS * 1.3);
    assert_eq!(opuntia_here(&world), Some(Stage::Fruiting), "the flowers did not set fruit");
    // ...and a clump in fruit waits to be picked: nothing further, and off
    // the clock.
    grow_for(&mut growth, &world, &air, REGROW_SECONDS * 6.0);
    assert_eq!(opuntia_here(&world), Some(Stage::Fruiting), "a clump grew past its fruit");
    assert_eq!(growth.ripening(), 0, "a clump in fruit is still on the clock");
}

#[test]
fn a_frost_takes_a_clumps_fruit_and_leaves_the_clump_standing() {
    use primitive_shared::opuntia::Stage;
    for stage in [Stage::Flowering, Stage::Fruiting] {
        let world = world_with_a_prickly_pear(stage);
        assert!(frost_takes_the_berries(&world, &Air::at(FROST_C - 2.0), AT).is_some(), "{stage:?} came through a frost");
        assert_eq!(opuntia_here(&world), Some(Stage::Grown), "the frost took more than the fruit");
    }
    let bare = world_with_a_prickly_pear(Stage::Grown);
    assert!(frost_takes_the_berries(&bare, &Air::at(FROST_C - 2.0), AT).is_none());
    assert_eq!(opuntia_here(&bare), Some(Stage::Grown), "a frost killed a clump");
}

#[test]
fn a_grown_clump_drops_pads_into_a_stand_no_taller_than_three_and_no_thicker_than_five() {
    use primitive_shared::opuntia::{at_stage, is_grown, Stage};
    use primitive_shared::types::BLOCK_CACTUS;
    // A desert floor of sand round a grown clump, asked to drop a pad
    // many more times than the sampler would ever ask it: it spreads, as
    // a clump does, and stops at a stand.
    let world = TestWorld::default();
    for dz in -4..=4 {
        for dx in -4..=4 {
            world.put(AT.0 + dx, AT.1 - 1, AT.2 + dz, BLOCK_SAND);
        }
    }
    world.put(AT.0, AT.1, AT.2, at_stage(Stage::Grown));
    let mut growth = Growth::seeded(43);
    let dropped = (0..4000).filter_map(|_| growth.spread(&world, &EvenSoil, AT)).count();
    assert!(dropped > 0, "a grown clump never dropped a pad");
    let mut stand = 0;
    for dy in -1..=3 {
        for dz in -4..=4 {
            for dx in -4..=4 {
                let b = world.get(AT.0 + dx, AT.1 + dy, AT.2 + dz);
                if block_kind(b) != BLOCK_CACTUS {
                    continue;
                }
                stand += 1;
                let under = world.get(AT.0 + dx, AT.1 + dy - 1, AT.2 + dz);
                assert!(primitive_shared::types::can_grow_on(b, under), "a pad rooted on {under:#x}, which does not hold it");
                assert!(
                    block_kind(under) != BLOCK_CACTUS || is_grown(under),
                    "a pad rooted on a clump that is still growing"
                );
            }
        }
    }
    assert!(stand <= OPUNTIA_STAND, "a stand of {stand} cells, where a clump stops at {OPUNTIA_STAND}");

    // ...and a stand already as tall as a stand grows puts nothing on top.
    let tall = TestWorld::default();
    tall.put(AT.0, AT.1 - 1, AT.2, BLOCK_SAND);
    for dy in 0..OPUNTIA_TALLEST {
        tall.put(AT.0, AT.1 + dy, AT.2, at_stage(Stage::Grown));
    }
    let top = (AT.0, AT.1 + OPUNTIA_TALLEST - 1, AT.2);
    for _ in 0..4000 {
        growth.spread(&tall, &EvenSoil, top);
    }
    assert_eq!(
        block_kind(tall.get(AT.0, AT.1 + OPUNTIA_TALLEST, AT.2)),
        BLOCK_AIR,
        "a stand grew a cell taller than {OPUNTIA_TALLEST}"
    );
}

// ---- the prickly pear tree ----

fn sand_round_the_root() -> TestWorld {
    let world = TestWorld::default();
    for dz in -7..=7 {
        for dx in -7..=7 {
            world.put(AT.0 + dx, AT.1 - 1, AT.2 + dz, BLOCK_SAND);
        }
    }
    world
}

#[test]
fn a_bare_shrub_on_the_sand_lifts_onto_a_stem_in_warm_air_and_not_in_the_cold_or_in_fruit() {
    use primitive_shared::opuntia::{at_stage, Stage, PAD_GROWS_C};
    let world = sand_round_the_root();
    world.put(AT.0, AT.1, AT.2, at_stage(Stage::Grown));
    assert!(lift_a_shrub(&world, &Air::at(PAD_GROWS_C - 4.0), AT).is_empty(), "a shrub lifted in the cold");
    world.put(AT.0, AT.1, AT.2, at_stage(Stage::Fruiting));
    assert!(lift_a_shrub(&world, &Air::at(PAD_GROWS_C + 8.0), AT).is_empty(), "a shrub in fruit lifted out of its season");
    world.put(AT.0, AT.1, AT.2, at_stage(Stage::Grown));
    let lifted = lift_a_shrub(&world, &Air::at(PAD_GROWS_C + 8.0), AT);
    assert!(!lifted.is_empty(), "a bare shrub in warm air never lifted");
    assert!(is_branch(world.get(AT.0, AT.1, AT.2)), "the shrub's cell is not a stem");
    assert_eq!(world.get(AT.0, AT.1 + 1, AT.2), at_stage(Stage::Grown), "the clump is not on the stem");
    assert!(young_root(&world, AT), "a lifted shrub is not a young tree the server grows");
}

#[test]
fn a_lifted_shrub_grows_slowly_into_a_grown_prickly_pear_tree_only_in_warm_air_and_stops() {
    use primitive_shared::opuntia::PAD_GROWS_C;
    let world = sand_round_the_root();
    let variant = young_tree_variant(AT.0, AT.2);
    for ((dx, dy, dz), id) in primitive_shared::opuntia::tree_cells(0, variant, |_, _| 0).unwrap() {
        world.put(AT.0 + dx, AT.1 - 1 + dy, AT.2 + dz, id);
    }
    let planted = stem_at(&world);
    let air = Air::at(PAD_GROWS_C - 4.0);
    let mut growth = Growth::seeded(51);
    growth.on_block_changed(AT.0, AT.1, AT.2);
    growth.step(&world, &air, 0.0, 64);
    for _ in 0..6 {
        growth.step(&world, &air, TREE_STAGE_SECONDS * OPUNTIA_TREE_SLOWER * 1.3, 64);
    }
    assert_eq!(stem_at(&world), planted, "a prickly pear grew in the cold");
    // ...and an oak's wait is not enough for it.
    air.0.set(PAD_GROWS_C + 8.0);
    growth.step(&world, &air, TREE_STAGE_SECONDS * 1.2, 64);
    assert_eq!(stem_at(&world), planted, "a prickly pear grew on an oak's clock");
    for _ in 0..(TREE_STAGES as usize + 3) {
        growth.step(&world, &air, TREE_STAGE_SECONDS * OPUNTIA_TREE_SLOWER * 1.3, 64);
    }
    let (_, foot) = stem_at(&world);
    assert!(foot >= GROWN_FOOT, "after every stage the prickly pear stands on a foot of {foot}");
    assert!(growth.young.is_empty(), "a grown prickly pear is still on the clock");
    let crown = (-3..=3)
        .flat_map(|dz| (-3..=3).flat_map(move |dx| (0..8).map(move |dy| (dx, dy, dz))))
        .filter(|&(dx, dy, dz)| block_kind(world.get(AT.0 + dx, AT.1 + dy, AT.2 + dz)) == primitive_shared::types::BLOCK_CACTUS)
        .count();
    assert_eq!(crown, 1, "a grown prickly pear with {crown} crowns: its crown is the one clump on its trunk");
}

#[test]
fn milk_with_rennet_sets_into_curd_in_half_a_day_and_the_frost_holds_it() {
    use primitive_shared::dairy;
    use primitive_shared::types::{BLOCK_BARREL_CURD, BLOCK_BARREL_RENNET};
    let half_a_day = primitive_shared::types::DEFAULT_DAY_SECONDS * dairy::SETS_IN_DAYS;
    let world = TestWorld::default();
    world.put(AT.0, AT.1 - 1, AT.2, BLOCK_STONE);
    let setting = dairy::barrel(BLOCK_BARREL_RENNET, 6);
    world.put(AT.0, AT.1, AT.2, setting);
    let air = Air::at(-4.0);
    let mut growth = Growth::seeded(77);
    grow_for(&mut growth, &world, &air, half_a_day * 3.0);
    assert_eq!(here(&world), setting, "milk set in the frost");
    air.0.set(8.0);
    grow_for(&mut growth, &world, &air, half_a_day * 0.6);
    assert_eq!(here(&world), setting, "milk set well before half a day");
    grow_for(&mut growth, &world, &air, half_a_day * 0.8);
    assert_eq!(here(&world), dairy::barrel(BLOCK_BARREL_CURD, 6), "renneted milk never set");
}
