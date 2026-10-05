
#[test]
fn a_grub_is_a_mouthful_raw_and_a_meal_roasted_and_costs_a_queasy_half_minute_raw() {
    use crate::types::{BLOCK_GRUB, BLOCK_ROASTED_GRUBS};
    let raw = nutrition(BLOCK_GRUB).expect("a grub is food");
    let roast = nutrition(BLOCK_ROASTED_GRUBS).expect("roasted grubs are food");
    assert!(roast > raw, "the fire did nothing for them");
    assert!(roast < nutrition(crate::types::BLOCK_COOKED_FISH).unwrap(), "a handful of insects beats a fish");
    assert!(sickness_seconds(BLOCK_GRUB) > 0.0, "eating a live grub costs nothing");
    assert_eq!(sickness_seconds(BLOCK_ROASTED_GRUBS), 0.0, "the fire did not make them safe");
}
use super::*;
use crate::types::{BLOCK_COBBLESTONE, BLOCK_STONE_PICKAXE};

#[test]
fn only_food_is_food() {
    assert!(is_food(BLOCK_BERRIES));
    assert!(is_food(BLOCK_COOKED_MEAT));
    assert!(!is_food(BLOCK_COBBLESTONE));
    assert!(!is_food(BLOCK_STONE_PICKAXE));
    assert_eq!(nutrition(BLOCK_COBBLESTONE), None);
}

#[test]
fn a_root_is_worth_digging_up_and_worth_roasting() {
    // The same shape the meat has: poor as it comes out of the
    // ground, most of a meal after a fire. If this ever stops
    // holding, the root becomes a berry with extra steps.
    let raw = nutrition(crate::types::BLOCK_ROOT).expect("a root is food");
    let roasted = nutrition(BLOCK_ROASTED_ROOT).expect("a roasted root is food");
    assert!(roasted >= raw * 4.0, "roasting {raw} into {roasted} is not worth a fire");
    assert!(
        roasted < nutrition(BLOCK_COOKED_MEAT).expect("meat"),
        "a root should not beat a haunch"
    );
}

#[test]
fn a_toadstool_can_be_eaten_and_should_not_be() {
    // Every half of the trap. It has to *look* edible -- the pack
    // must offer it, the gesture must go through -- and it has to
    // cost something real when it does.
    assert!(is_food(BLOCK_TOADSTOOL), "the game would refuse to let anybody eat it");
    assert!(worth_eating(MAX_NOURISHMENT, BLOCK_TOADSTOOL), "even a full player can");
    assert_eq!(nutrition(BLOCK_TOADSTOOL), None, "it fed somebody");

    let cost = harm(BLOCK_TOADSTOOL).expect("a toadstool harms");
    assert!(cost.health > 0.0 && cost.health < 20.0, "it should hurt, not kill outright");
    // It empties rather than fills, and cannot take a stomach below
    // empty.
    assert!(after_eating(MAX_NOURISHMENT, BLOCK_TOADSTOOL) < MAX_NOURISHMENT);
    assert_eq!(after_eating(0.0, BLOCK_TOADSTOOL), 0.0);

    // ...and the mushroom beside it is still plain food.
    assert!(harm(BLOCK_MUSHROOM).is_none(), "the edible one poisons people");
}

#[test]
fn drying_beats_raw_and_never_beats_the_fire() {
    // The rack's place at the table: well above eating the cut raw
    // -- or nobody would wait twelve minutes -- and below the
    // cooked one, or the campfire becomes a lamp.
    let raw = nutrition(BLOCK_RAW_MEAT).expect("meat is food");
    let dried = nutrition(BLOCK_DRIED_MEAT).expect("dried meat is food");
    let cooked = nutrition(BLOCK_COOKED_MEAT).expect("cooked meat is food");
    assert!(dried >= raw * 2.0, "drying {raw} into {dried} is not worth the wait");
    assert!(dried < cooked, "the rack beat the fire");
}

#[test]
fn the_fire_is_worth_four_animals() {
    // The one ratio the whole feature turns on. If cooking ever
    // stops being worth several times the raw meat, the campfire
    // becomes a lamp and hunger becomes a bar rather than a reason
    // to build anything.
    let raw = nutrition(BLOCK_RAW_MEAT).expect("meat is food");
    let cooked = nutrition(BLOCK_COOKED_MEAT).expect("cooked meat is food");
    assert!(cooked >= raw * 3.0, "cooking {raw} into {cooked} is not worth a fire");
}

#[test]
fn foraging_keeps_you_walking_and_will_not_feed_an_evening() {
    // Berries and mushrooms are on purpose a poor meal: a bush that
    // filled you would make the animals scenery.
    let bush = nutrition(BLOCK_BERRIES).expect("berries are food");
    assert!(
        bush * 4.0 < MAX_NOURISHMENT,
        "four handfuls of berries should not be a full stomach"
    );
}

#[test]
fn eating_stops_at_full_and_the_rest_is_wasted() {
    assert_eq!(after_eating(MAX_NOURISHMENT, BLOCK_COOKED_MEAT), MAX_NOURISHMENT);
    assert_eq!(after_eating(MAX_NOURISHMENT - 1.0, BLOCK_BERRIES), MAX_NOURISHMENT);
    assert_eq!(after_eating(0.0, BLOCK_BERRIES), 2.0);
}

#[test]
fn a_full_player_does_not_spend_food_on_nothing() {
    // The rule that stops "my meat vanished and nothing happened",
    // which is the same bug as a craft that eats its ingredients.
    assert!(!worth_eating(MAX_NOURISHMENT, BLOCK_COOKED_MEAT));
    assert!(!worth_eating(MAX_NOURISHMENT - 0.4, BLOCK_BERRIES));
    assert!(worth_eating(MAX_NOURISHMENT - 4.0, BLOCK_BERRIES));
    assert!(!worth_eating(0.0, BLOCK_COBBLESTONE), "stone is not a meal");
}

#[test]
fn idling_is_nearly_free_and_working_is_not() {
    // The claim the whole set of rates exists to make: what makes
    // you hungry is what you did, not how long you were logged in.
    const { assert!(MINING_DRAIN_PER_SECOND > IDLE_DRAIN_PER_SECOND * 3.0) };
    const { assert!(SPRINT_DRAIN_PER_SECOND > IDLE_DRAIN_PER_SECOND * 3.0) };
    // ...and idling alone takes the better part of an hour, which is
    // longer than most sessions and far longer than any one job.
    const {
        assert!(
            MAX_NOURISHMENT / IDLE_DRAIN_PER_SECOND > 30.0 * 60.0,
            "standing still empties the bar too fast to ignore"
        )
    };
}

#[test]
fn starving_gives_you_time_to_do_something_about_it() {
    // On average: long enough to walk to the next valley for food, short
    // enough that a night without any is an ending.
    let seconds = 20.0 / STARVATION_DAMAGE / STARVATION_CHANCE * STARVATION_ROLL_SECONDS;
    assert!(seconds > 5.0 * 60.0, "starvation kills a full player in {seconds}s on average");
    assert!(seconds < 15.0 * 60.0, "starvation takes {seconds}s on average, which is not a threat");
}

// ---- going off ----

/// Everything that ages, for the loops below. Kept as a list here
/// rather than read off `rot_per_step`, so that a row quietly
/// dropped from that table fails a test instead of passing one.
const PERISHABLES: [BlockId; 6] = [
    BLOCK_RAW_MEAT,
    BLOCK_COOKED_MEAT,
    BLOCK_ROASTED_ROOT,
    BLOCK_BERRIES,
    BLOCK_ROOT,
    BLOCK_MUSHROOM,
];

/// How many steps of the clock from fresh to the bin.
fn steps_until_rot(block: BlockId) -> u32 {
    let mut stack = block;
    // Far enough for the slowest thing in the larder: salted and then
    // dried ages on one step in seventy-two (`rot_every`).
    for step in 1..=4096 {
        stack = aged_on(stack, u64::from(step));
        if block_kind(stack) == BLOCK_ROTTEN {
            return step;
        }
    }
    panic!("{} never went off", crate::types::block_name(block));
}

#[test]
fn raw_meat_goes_off_in_a_day_bread_in_four_and_grain_never_does() {
    // The two lifetimes `ROT_STEPS_PER_DAY` is derived from, and the
    // claim the rack's whole existence rests on.
    assert_eq!(steps_until_rot(BLOCK_RAW_MEAT), ROT_STEPS_PER_DAY, "raw meat is not a day");
    assert_eq!(
        steps_until_rot(BLOCK_COOKED_MEAT),
        ROT_STEPS_PER_DAY * 2,
        "cooked meat is not two days"
    );
    // ...and the fire buys real time: cooked outlasts raw.
    assert!(steps_until_rot(BLOCK_COOKED_MEAT) > steps_until_rot(BLOCK_RAW_MEAT));

    // A loaf goes stale in four days: the decision is to keep the
    // grain and bake as it is eaten, not to bake the winter in autumn.
    assert_eq!(steps_until_rot(BLOCK_BREAD), ROT_STEPS_PER_DAY * 4, "bread is not four days");
    assert!(steps_until_rot(BLOCK_BREAD) > steps_until_rot(BLOCK_COOKED_MEAT), "bread went off as fast as a roast");

    // What is dry, or was dried for the purpose, keeps for ever --
    // the grain and the flour the loaf came from above all. Dried meat
    // left this loop for `the_larder_keeps_longer_the_more_was_done_to_it`.
    for keeps in [
        crate::types::BLOCK_GRAIN,
        crate::types::BLOCK_FLOUR,
        crate::types::BLOCK_DRIED_PEAT,
        BLOCK_TOADSTOOL,
        BLOCK_ROTTEN,
    ] {
        let mut stack = keeps;
        for _ in 0..ROT_STEPS_PER_DAY * 30 {
            stack = aged(stack);
        }
        assert_eq!(stack, keeps, "{} went off", crate::types::block_name(keeps));
        assert!(!is_perishable(keeps));
        assert_eq!(rot_stage(keeps), 0);
    }
}

#[test]
fn the_larder_keeps_longer_the_more_was_done_to_it() {
    use crate::types::{
        BLOCK_DRIED_FISH, BLOCK_DRIED_SALTED_FISH, BLOCK_DRIED_SALTED_MEAT, BLOCK_RAW_FISH, BLOCK_SALTED_FISH,
        BLOCK_SALTED_MEAT,
    };
    // Raw < salted < dried < salted and dried, for a haunch and a fish
    // alike -- the order the salt and the rack are worth fetching in.
    for [raw, salted, dried, both] in [
        [BLOCK_RAW_MEAT, BLOCK_SALTED_MEAT, BLOCK_DRIED_MEAT, BLOCK_DRIED_SALTED_MEAT],
        [BLOCK_RAW_FISH, BLOCK_SALTED_FISH, BLOCK_DRIED_FISH, BLOCK_DRIED_SALTED_FISH],
    ] {
        let lives = [raw, salted, dried, both].map(steps_until_rot);
        assert!(lives.windows(2).all(|w| w[0] < w[1]), "{}: lifetimes out of order {lives:?}", crate::types::block_name(raw));
        // ...and the salt is worth much more than a cooked meal's day.
        assert!(steps_until_rot(salted) > steps_until_rot(BLOCK_COOKED_MEAT), "salting bought less than the fire");
    }
}

#[test]
fn a_slow_food_ages_only_on_its_own_steps() {
    use crate::types::BLOCK_DRIED_SALTED_MEAT;
    // Between its steps a stack is left exactly as it was: the slow
    // larder is slow because most passes skip it, not because a stage
    // is split.
    assert_eq!(aged_on(BLOCK_DRIED_SALTED_MEAT, 5), BLOCK_DRIED_SALTED_MEAT);
    assert_eq!(aged_on(BLOCK_DRIED_SALTED_MEAT, 71), BLOCK_DRIED_SALTED_MEAT);
    assert_eq!(rot_stage(aged_on(BLOCK_DRIED_SALTED_MEAT, 72)), 1);
    // ...and raw meat ages on every one.
    assert_eq!(rot_stage(aged_on(BLOCK_RAW_MEAT, 5)), 2);
}

#[test]
fn honey_feeds_better_than_berries_and_does_not_go_off_as_meat_does() {
    use crate::types::BLOCK_HONEY;
    let honey = nutrition(BLOCK_HONEY).expect("honey is food");
    assert!(honey > nutrition(BLOCK_BERRIES).unwrap(), "honey is no better than berries");
    assert!(honey > nutrition(BLOCK_APPLE).unwrap(), "honey is no better than an apple");
    // ...and not better than the fire: the raw foods stay under a cooked meal.
    assert!(honey < nutrition(BLOCK_COOKED_MEAT).unwrap(), "honey beats a cooked haunch");
    assert!(steps_until_rot(BLOCK_RAW_MEAT) <= ROT_STEPS_PER_DAY, "raw meat keeps");
    let mut pot = BLOCK_HONEY;
    for _ in 0..ROT_STEPS_PER_DAY * 30 {
        pot = aged(pot);
    }
    assert_eq!(pot, BLOCK_HONEY, "honey went off in a month");
    assert!(!is_perishable(BLOCK_HONEY));
    assert_eq!(group(BLOCK_HONEY), Some(Group::Plant));
}

#[test]
fn food_is_worth_less_the_older_it_is() {
    for food in PERISHABLES {
        let fresh = nutrition(food).expect("a perishable is food");
        let mut last = fresh;
        for stage in 0..=LAST_ROT_STAGE {
            let stale = with_rot_stage(food, stage);
            assert_eq!(rot_stage(stale), stage);
            let worth = nutrition(stale).expect("still food");
            assert!(
                worth <= last,
                "{} got better with age at stage {stage}",
                crate::types::block_name(food)
            );
            // ...and it never stops being worth the gesture. A thing
            // the pack offers as food and the mouth refuses is a bug
            // report -- see `STALE_WORTH`.
            assert!(
                worth_eating(0.0, stale),
                "{} at stage {stage} is worth {worth}, which the mouth refuses",
                crate::types::block_name(food)
            );
            last = worth;
        }
        let oldest = nutrition(with_rot_stage(food, LAST_ROT_STAGE)).expect("food");
        assert!(oldest < fresh, "age took nothing off");
        assert!(
            oldest >= fresh * STALE_WORTH - 1e-5,
            "age took more than it says it does"
        );
    }
    // Rot itself is not worth anything; it costs.
    assert_eq!(nutrition(BLOCK_ROTTEN), None);
    assert!(harm(BLOCK_ROTTEN).is_some());
}

#[test]
fn an_aged_stack_is_still_the_same_food_to_a_recipe_and_a_mouth() {
    use crate::inventory::{Inventory, Stack};

    let old_meat = with_rot_stage(BLOCK_RAW_MEAT, 5);
    assert_ne!(old_meat, BLOCK_RAW_MEAT, "the stage has to be in the id");
    assert_eq!(block_kind(old_meat), BLOCK_RAW_MEAT);

    // The mouth.
    assert!(is_food(old_meat));
    assert!(nutrition(old_meat).is_some());
    assert!(harm(old_meat).is_none(), "old meat is not poison, rot is");

    // The recipe table: the cooking row has to see meat in a pack
    // that only has old meat in it. This is what `Inventory::count`
    // matching by kind is for -- before it did, a haunch two hours
    // old could not be cooked, which is exactly the moment a player
    // most wants to cook it.
    let cooking = crate::crafting::RECIPES
        .iter()
        .find(|r| r.output.0 == BLOCK_COOKED_MEAT)
        .expect("there is a cooking recipe");
    let mut pack = Inventory::new();
    pack.add(old_meat, 3);
    assert!(crate::crafting::has_ingredients(&pack, cooking), "old meat is not meat to the fire");
    assert_eq!(pack.count(BLOCK_RAW_MEAT), 3);

    // The hearth itself, which is where cooking actually happens:
    // loaded with old meat, it starts the same batch and puts
    // *fresh* cooked meat in the tray.
    let mut hearth = Inventory::new();
    hearth.put_in_slot(crate::hearth::INPUT_SLOTS.start, Stack::new(old_meat, 2));
    let (_, recipe) = crate::hearth::next_recipe(crate::hearth::Kind::Campfire, &hearth)
        .expect("a campfire full of old meat cooks it");
    assert_eq!(recipe.output.0, BLOCK_COOKED_MEAT);
    assert!(crate::hearth::complete(&mut hearth, recipe));
    assert_eq!(hearth.count(BLOCK_COOKED_MEAT), 1);
    assert_eq!(
        hearth.count_within(crate::hearth::OUTPUT_SLOTS, BLOCK_COOKED_MEAT),
        1,
        "the cooked meat did not reach the tray"
    );
    assert_eq!(
        rot_stage(hearth.block_in(crate::hearth::OUTPUT_SLOTS.start).expect("cooked")),
        0,
        "cooking did not reset the clock"
    );
    assert_eq!(hearth.count(BLOCK_RAW_MEAT), 1, "it took the wrong amount of meat");

    // ...and the rack: old meat still dries into meat that keeps.
    assert_eq!(crate::rack::cures_into(old_meat), Some(BLOCK_DRIED_MEAT));

    // The name and the picture are the kind's, whatever the age.
    assert_eq!(crate::types::block_name(old_meat), crate::types::block_name(BLOCK_RAW_MEAT));
    assert_eq!(crate::types::stack_limit(old_meat), crate::types::stack_limit(BLOCK_RAW_MEAT));
}

#[test]
fn every_perishable_stage_is_a_known_block() {
    // The anti-cheat refuses an id `is_known_block` calls invented,
    // and the save relies on the same answer -- so an aged stack in
    // a pack must be a block the game admits to having written. See
    // `types::may_carry_variant`.
    for food in PERISHABLES {
        for stage in 0..=LAST_ROT_STAGE {
            let stale = with_rot_stage(food, stage);
            assert!(
                crate::types::is_known_block(stale),
                "{} at stage {stage} is not a known block",
                crate::types::block_name(food)
            );
            // Age changes nothing about whether it may be put down.
            // Meat may not be, at any age; a mushroom may be, at any
            // age -- and an old mushroom stuck back in the ground
            // and picked again is a fresh one, which is the one
            // place the clock can be turned back. Left that way on
            // purpose: it is a living thing being replanted, it is
            // worth a point and a half at most, and refusing to
            // plant an old mushroom would be a rule nobody could
            // guess.
            assert_eq!(
                crate::types::is_placeable(stale),
                crate::types::is_placeable(food),
                "age changed whether {} can be placed",
                crate::types::block_name(food)
            );
        }
    }
    // ...and the bits mean nothing on what keeps: a stage on a sack of
    // grain is junk off a socket, and is refused like any other junk.
    // (Bread and dried meat are not here any more: both go off, since
    // the larder learned salting and the loaf learned to go stale --
    // see `rot_every`.)
    assert!(!crate::types::is_known_block(crate::types::BLOCK_GRAIN | (3 << VARIANT_SHIFT)));
    assert_eq!(with_rot_stage(crate::types::BLOCK_GRAIN, 4), crate::types::BLOCK_GRAIN, "grain was given an age");
    assert!(crate::types::is_known_block(with_rot_stage(BLOCK_BREAD, 4)), "a stale loaf is an invented id");
}

#[test]
fn rot_stacks_as_high_as_the_food_it_came_from() {
    // A full stack that goes off is rewritten in its slot at the
    // same count. If rot stacked lower than meat, the tail of the
    // stack would have nowhere to go and would silently vanish.
    for food in PERISHABLES {
        assert!(
            crate::types::stack_limit(BLOCK_ROTTEN) >= crate::types::stack_limit(food),
            "a stack of {} would not fit in a stack of rot",
            crate::types::block_name(food)
        );
    }
}

#[test]
fn wet_flour_moulds_where_dry_flour_keeps_and_a_wet_loaf_goes_twice_as_fast() {
    use crate::types::BLOCK_FLOUR;
    use crate::wet::{dried, is_wet, wetted};
    assert!(!is_perishable(BLOCK_FLOUR), "dry flour went off");
    let wet = wetted(BLOCK_FLOUR);
    assert_eq!(steps_until_rot(wet), u32::from(ROT_STAGES), "wet flour is not two days");
    // Aged, it is still wet flour, and a known one.
    let older = aged_on(wet, 0);
    assert!(is_wet(older) && rot_stage(older) == 1 && crate::types::is_known_block(older));
    // ...and dried before it went, it is flour again with no age at all.
    assert_eq!(dried(older), BLOCK_FLOUR);
    assert_eq!(steps_until_rot(wetted(BLOCK_BREAD)) * 2, steps_until_rot(BLOCK_BREAD));
    assert!(is_wet(aged_on(wetted(BLOCK_BREAD), 1)), "a wet loaf dried by going stale");
}
