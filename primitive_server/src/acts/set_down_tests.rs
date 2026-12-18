use crate::acts::creatures::butchering_tests::{a_hunter, hold, on_the_ground, FLOOR};
use super::*;
use primitive_shared::inventory::Stack;
use primitive_shared::types::{
    is_set_down, BLOCK_AIR, BLOCK_BREAD, BLOCK_COPPER_KNIFE, BLOCK_PLANKS, BLOCK_STONE, BLOCK_WATER,
};

/// On the floor, a stride from where the hunter stands.
const SPOT: (i32, i32, i32) = (0, FLOOR + 1, 1);

/// A stone floor under `SPOT` and air in it.
fn a_floor(ctx: &Arc<Context>) {
    assert!(ctx.world.set_block(SPOT.0, SPOT.1 - 1, SPOT.2, BLOCK_STONE));
    assert!(ctx.world.set_block(SPOT.0, SPOT.1, SPOT.2, BLOCK_AIR));
}

// ---- the shore ----

#[test]
fn a_mussel_bed_gives_one_to_a_hand_and_two_to_a_knife_and_then_it_is_bare_rock() {
    use primitive_shared::shore;
    use primitive_shared::types::{BLOCK_MUSSELS, BLOCK_MUSSEL_ROCK};
    // **The whole gesture through the server**, which is the half a unit
    // test of `shore::gather` cannot reach: the cell is written, the pack
    // is filled, and when the last mussel is off the rock the block is a
    // different id -- which is what makes a stripped headland something a
    // player can see (`types::BLOCK_MUSSEL_BED`).
    let take = |held: Option<Stack>, gestures: usize| {
        let (ctx, handle, _rx) = a_hunter();
        a_floor(&ctx);
        assert!(ctx.world.set_block(SPOT.0, SPOT.1, SPOT.2, shore::bed_holding(shore::BED_FULL)));
        hold(&handle, held);
        for _ in 0..gestures {
            use_block(&ctx, &handle, SPOT);
        }
        let got = handle.state.lock().unwrap().inventory.count(BLOCK_MUSSELS);
        (got, ctx.world.cached_block(SPOT.0, SPOT.1, SPOT.2).unwrap())
    };
    let (by_hand, left) = take(None, 1);
    assert_eq!(by_hand, 1, "a hand took {by_hand} mussels");
    assert_eq!(shore::mussels_in(left), shore::BED_FULL - 1, "the rock did not thin");

    let (by_knife, left) = take(Some(Stack::new(BLOCK_COPPER_KNIFE, 1)), 1);
    assert_eq!(by_knife, 2, "a knife took {by_knife} mussels");
    assert_eq!(shore::mussels_in(left), shore::BED_FULL - 2);

    // ...and stripped, with one gesture to spare: the spare one has to
    // give nothing rather than a fifth mussel off a bare rock.
    let (all, left) = take(None, usize::from(shore::BED_FULL) + 1);
    assert_eq!(all, u32::from(shore::BED_FULL), "a bare rock went on giving");
    assert_eq!(left, BLOCK_MUSSEL_ROCK, "the stripped bed kept the crusted rock's picture");
}

#[test]
fn a_crab_taken_with_a_bare_hand_gets_its_claw_in_and_one_taken_with_a_knife_does_not() {
    use primitive_shared::animals::Species;
    // **The smallest decision in the game, checked as health.** A player
    // who reaches into the dark for supper pays half a point for it, and
    // one who swings a knife pays nothing -- because a knife lands from
    // further off than a claw reaches (see the pinch in `strike_entity`).
    let grab = |held: Option<Stack>| {
        let (ctx, handle, _rx) = a_hunter();
        a_floor(&ctx);
        let feet = handle.state.lock().unwrap().position;
        let at = (feet.0 as f32, feet.1 as f32, feet.2 as f32 + 1.0);
        let crab = ctx.animals.lock().unwrap().spawn_at(Species::Crab, at).expect("no crab would come");
        hold(&handle, held);
        let before = handle.state.lock().unwrap().vitals.health();
        attack_animal(&ctx, &handle, crab, None);
        let after = handle.state.lock().unwrap().vitals.health();
        before - after
    };
    let nipped = grab(None);
    assert!(nipped > 0.0, "a crab grabbed bare-handed did not pinch");
    assert!(
        (nipped - Species::Crab.damage()).abs() < 0.01,
        "a pinch cost {nipped} rather than {}",
        Species::Crab.damage()
    );
    assert_eq!(grab(Some(Stack::new(BLOCK_COPPER_KNIFE, 1))), 0.0, "a knife did not keep the claw off");
}

#[test]
fn a_worn_knife_set_down_lies_in_its_cell_and_comes_back_to_the_hand_as_worn() {
    let (ctx, handle, _rx) = a_hunter();
    a_floor(&ctx);
    hold(&handle, Some(Stack::worn(BLOCK_COPPER_KNIFE, 1, 7)));

    set_down_item(&ctx, &handle, SPOT);

    let cell = ctx.world.cached_block(SPOT.0, SPOT.1, SPOT.2).unwrap();
    assert!(is_set_down(cell), "the knife was not set down: the cell holds {cell}");
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_COPPER_KNIFE), 0, "the knife is still in the hand");
    let stored = ctx.chests.lock().unwrap().contents(SPOT);
    let lying = stored.slots().iter().flatten().copied().collect::<Vec<_>>();
    assert_eq!(lying, [Stack::worn(BLOCK_COPPER_KNIFE, 1, 7)], "what lies in the cell is not the knife that was held");

    use_block(&ctx, &handle, SPOT);

    assert_eq!(ctx.world.cached_block(SPOT.0, SPOT.1, SPOT.2), Some(BLOCK_AIR), "the knife was taken and the cell kept");
    let state = handle.state.lock().unwrap();
    let back = state.inventory.slots().iter().flatten().find(|stack| stack.block == BLOCK_COPPER_KNIFE).copied();
    assert_eq!(back, Some(Stack::worn(BLOCK_COPPER_KNIFE, 1, 7)), "the ground mended the knife, or kept it");
    assert!(ctx.chests.lock().unwrap().take(SPOT).is_none(), "a store was left behind in an empty cell");
}

#[test]
fn one_loaf_of_a_stack_is_set_down_and_the_rest_stays_in_the_hand() {
    let (ctx, handle, _rx) = a_hunter();
    a_floor(&ctx);
    hold(&handle, Some(Stack::new(BLOCK_BREAD, 5)));

    set_down_item(&ctx, &handle, SPOT);

    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_BREAD), 4);
    assert_eq!(ctx.chests.lock().unwrap().contents(SPOT).count(BLOCK_BREAD), 1);
}

#[test]
fn nothing_is_set_down_on_water_into_a_taken_cell_over_nothing_or_as_a_block() {
    let refused = |why: &str, prepare: &dyn Fn(&Arc<Context>), held: Stack| {
        let (ctx, handle, _rx) = a_hunter();
        a_floor(&ctx);
        prepare(&ctx);
        let before = ctx.world.cached_block(SPOT.0, SPOT.1, SPOT.2);
        hold(&handle, Some(held));
        set_down_item(&ctx, &handle, SPOT);
        assert_eq!(ctx.world.cached_block(SPOT.0, SPOT.1, SPOT.2), before, "{why}: the cell changed");
        assert_eq!(handle.state.lock().unwrap().inventory.count(held.block), held.count, "{why}: it was spent");
    };
    let knife = Stack::new(BLOCK_COPPER_KNIFE, 1);
    refused("on water", &|ctx| assert!(ctx.world.set_block(SPOT.0, SPOT.1, SPOT.2, BLOCK_WATER)), knife);
    refused("into stone", &|ctx| assert!(ctx.world.set_block(SPOT.0, SPOT.1, SPOT.2, BLOCK_STONE)), knife);
    refused("over air", &|ctx| assert!(ctx.world.set_block(SPOT.0, SPOT.1 - 1, SPOT.2, BLOCK_AIR)), knife);
    refused("a plank", &|_| {}, Stack::new(BLOCK_PLANKS, 3));
}

#[test]
fn digging_out_the_floor_under_a_thing_set_down_drops_the_thing() {
    let (ctx, handle, _rx) = a_hunter();
    a_floor(&ctx);
    hold(&handle, Some(Stack::new(BLOCK_COPPER_KNIFE, 1)));
    set_down_item(&ctx, &handle, SPOT);
    assert!(ctx.world.cached_block(SPOT.0, SPOT.1, SPOT.2).is_some_and(is_set_down));

    assert!(ctx.world.set_block(SPOT.0, SPOT.1 - 1, SPOT.2, BLOCK_AIR));
    collapse_unsupported(&ctx, SPOT.0, SPOT.1 - 1, SPOT.2);

    assert_eq!(ctx.world.cached_block(SPOT.0, SPOT.1, SPOT.2), Some(BLOCK_AIR));
    assert_eq!(on_the_ground(&ctx), [(BLOCK_COPPER_KNIFE, 1)], "the knife went with the floor");
}

/// **"Кровать и другие модели можно заставить левитировать."** A table on
/// a stone floor, and the floor dug out from under it: the table comes down
/// with the floor, as a plant does, rather than standing on air.
#[test]
fn digging_out_the_floor_under_a_table_brings_the_table_down() {
    let (ctx, _handle, _rx) = a_hunter();
    a_floor(&ctx);
    let table = primitive_shared::types::BLOCK_TABLE;
    assert!(ctx.world.set_block(SPOT.0, SPOT.1, SPOT.2, table));

    // A bite off the floor's top is still a floor: the table stays, drawn on
    // the bite (`geometry::standing_rest`).
    let bitten = primitive_shared::dig::lowered(BLOCK_STONE, 3);
    assert!(ctx.world.set_block(SPOT.0, SPOT.1 - 1, SPOT.2, bitten));
    collapse_unsupported(&ctx, SPOT.0, SPOT.1 - 1, SPOT.2);
    assert_eq!(ctx.world.cached_block(SPOT.0, SPOT.1, SPOT.2), Some(table), "a bite off the floor took the table");

    assert!(ctx.world.set_block(SPOT.0, SPOT.1 - 1, SPOT.2, BLOCK_AIR));
    collapse_unsupported(&ctx, SPOT.0, SPOT.1 - 1, SPOT.2);
    assert_eq!(ctx.world.cached_block(SPOT.0, SPOT.1, SPOT.2), Some(BLOCK_AIR), "the table stands on air");
    assert!(!on_the_ground(&ctx).is_empty(), "the table went and dropped nothing");
}

#[test]
fn a_thing_set_down_that_rots_to_nothing_leaves_its_cell_empty() {
    // The rot clock is the one hand that can empty a store, and every
    // change to a store ends at `broadcast_chest_state`.
    let (ctx, handle, _rx) = a_hunter();
    a_floor(&ctx);
    hold(&handle, Some(Stack::new(BLOCK_BREAD, 1)));
    set_down_item(&ctx, &handle, SPOT);
    ctx.chests.lock().unwrap().edit(SPOT, |store| store.take_slot(0));

    broadcast_chest_state(&ctx, SPOT);

    assert_eq!(ctx.world.cached_block(SPOT.0, SPOT.1, SPOT.2), Some(BLOCK_AIR), "an empty set-down cell stayed");
}

#[test]
fn a_thing_set_down_is_not_a_chest_to_open() {
    let (ctx, handle, _rx) = a_hunter();
    a_floor(&ctx);
    hold(&handle, Some(Stack::new(BLOCK_COPPER_KNIFE, 1)));
    set_down_item(&ctx, &handle, SPOT);
    let feet = handle.state.lock().unwrap().position;
    assert!(!chest_in_use(&ctx, primitive_shared::geometry::narrow(feet), SPOT), "a knife on the floor opened like a chest");
}

// ---- rats at what was set down ----
//
// A thing set down keeps itself in the container store (`set_down_item`),
// so the raid that goes through a larder goes through the floor as well:
// these check the whole of that path, from the hand to the cell every
// client is told about, rather than the raid's arithmetic on its own.

/// A cell two strides off the hunter with a stone floor, walls and a
/// roof on every side, so it is as dark as a pantry at night -- and a
/// cell under the open sky is not, which is the lamp rule a raid keeps.
const PANTRY: (i32, i32, i32) = (2, FLOOR + 1, 2);

fn a_pantry_floor(ctx: &Arc<Context>) {
    for y in FLOOR + 1..primitive_shared::types::CHUNK_SIZE_Y as i32 {
        assert!(ctx.world.set_block(PANTRY.0, y, PANTRY.2, BLOCK_AIR));
    }
    assert!(ctx.world.set_block(PANTRY.0, PANTRY.1 - 1, PANTRY.2, BLOCK_STONE));
}

/// Walls and a roof round `PANTRY`, put up after the thing is set down
/// (setting down is a reach and not a sight line, but a closed box has
/// no top to set anything on).
fn close_the_pantry(ctx: &Arc<Context>) {
    let (x, y, z) = PANTRY;
    for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, 1, 0)] {
        assert!(ctx.world.set_block(x + dx, y + dy, z + dz, BLOCK_STONE));
    }
    let mut lights = std::collections::HashMap::new();
    assert!(
        light_for_vermin(ctx, &mut lights, PANTRY) < primitive_shared::vermin::LIGHT_KEEPS_THEM_OUT,
        "the test pantry is lit, so nothing in it could ever be raided"
    );
}

fn a_rat_beside_the_pantry(ctx: &Arc<Context>) {
    let at = (PANTRY.0 as f32 + 0.5, PANTRY.1 as f32, PANTRY.2 as f32 + 1.5);
    let born = ctx.animals.lock().unwrap().spawn_at(primitive_shared::animals::Species::Rat, at);
    assert!(born.is_some(), "no rat would come");
}

/// `seconds` of the server's vermin clock, a second at a time, with the
/// hunter standing where they stand -- and every container it changed
/// told about, the way the tick loop tells it.
fn let_the_night_run(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, vermin: &mut logic::vermin::Vermin, seconds: u32) {
    let feet = primitive_shared::geometry::narrow(handle.state.lock().unwrap().position);
    for _ in 0..seconds {
        for at in step_vermin(ctx, vermin, &[(handle.id, feet)], 1.0) {
            broadcast_chest_state(ctx, at);
        }
    }
}

#[test]
fn a_rat_beside_meat_set_down_in_a_dark_room_eats_it_within_two_raids() {
    use primitive_shared::types::BLOCK_COOKED_MEAT;
    let (ctx, handle, _rx) = a_hunter();
    ctx.clock.set_time_of_day(0.0);
    a_pantry_floor(&ctx);
    hold(&handle, Some(Stack::new(BLOCK_COOKED_MEAT, 1)));
    set_down_item(&ctx, &handle, PANTRY);
    assert!(ctx.world.cached_block(PANTRY.0, PANTRY.1, PANTRY.2).is_some_and(is_set_down), "the meat was never set down");
    close_the_pantry(&ctx);
    a_rat_beside_the_pantry(&ctx);

    let mut vermin = logic::vermin::Vermin::new();
    let_the_night_run(&ctx, &handle, &mut vermin, 2 * logic::vermin::PASS_SECONDS as u32 + 1);

    // The cell, not only the store: the block is what every client draws,
    // and an eaten haunch left as an empty set-down cell would be an
    // invisible thing nobody could put anything in.
    assert_eq!(ctx.world.cached_block(PANTRY.0, PANTRY.1, PANTRY.2), Some(BLOCK_AIR), "the meat is still on the floor");
    assert_eq!(ctx.chests.lock().unwrap().contents(PANTRY).count(BLOCK_COOKED_MEAT), 0);
}

#[test]
fn dried_meat_set_down_beside_a_rat_comes_down_a_rung_and_stays_where_it_lay() {
    use primitive_shared::types::{BLOCK_COOKED_MEAT, BLOCK_DRIED_MEAT};
    let (ctx, handle, _rx) = a_hunter();
    ctx.clock.set_time_of_day(0.0);
    a_pantry_floor(&ctx);
    hold(&handle, Some(Stack::new(BLOCK_DRIED_MEAT, 1)));
    set_down_item(&ctx, &handle, PANTRY);
    close_the_pantry(&ctx);
    a_rat_beside_the_pantry(&ctx);

    let mut vermin = logic::vermin::Vermin::new();
    let_the_night_run(&ctx, &handle, &mut vermin, logic::vermin::PASS_SECONDS as u32 + 1);

    assert!(ctx.world.cached_block(PANTRY.0, PANTRY.1, PANTRY.2).is_some_and(is_set_down), "the last piece was eaten, not spoiled");
    // What a client is told lies there is what the store holds now.
    assert!(
        matches!(set_down_item_message(&ctx, PANTRY), Some(ServerMessage::SetDownItem { item: BLOCK_COOKED_MEAT, .. })),
        "the floor does not show the spoiled strip as cooked meat"
    );
}

#[test]
fn a_knife_set_down_beside_a_rat_is_left_where_it_lay() {
    let (ctx, handle, _rx) = a_hunter();
    ctx.clock.set_time_of_day(0.0);
    a_pantry_floor(&ctx);
    hold(&handle, Some(Stack::worn(BLOCK_COPPER_KNIFE, 1, 3)));
    set_down_item(&ctx, &handle, PANTRY);
    close_the_pantry(&ctx);
    a_rat_beside_the_pantry(&ctx);

    let mut vermin = logic::vermin::Vermin::new();
    let_the_night_run(&ctx, &handle, &mut vermin, 3 * logic::vermin::PASS_SECONDS as u32);

    assert!(ctx.world.cached_block(PANTRY.0, PANTRY.1, PANTRY.2).is_some_and(is_set_down), "the knife went");
    let lying = ctx.chests.lock().unwrap().contents(PANTRY).slots().iter().flatten().copied().collect::<Vec<_>>();
    assert_eq!(lying, [Stack::worn(BLOCK_COPPER_KNIFE, 1, 3)], "a rat chewed a knife");
}

#[test]
fn meat_set_down_in_daylight_wilderness_with_no_rat_about_is_untouched() {
    use primitive_shared::types::BLOCK_COOKED_MEAT;
    let (ctx, handle, _rx) = a_hunter();
    ctx.clock.set_time_of_day(0.5);
    a_pantry_floor(&ctx);
    hold(&handle, Some(Stack::new(BLOCK_COOKED_MEAT, 1)));
    set_down_item(&ctx, &handle, PANTRY);

    let mut vermin = logic::vermin::Vermin::new();
    let_the_night_run(&ctx, &handle, &mut vermin, 5 * logic::vermin::PASS_SECONDS as u32);

    assert!(ctx.animals.lock().unwrap().where_the(primitive_shared::animals::Species::Rat).is_empty(), "a rat came out by day");
    assert_eq!(ctx.chests.lock().unwrap().contents(PANTRY).count(BLOCK_COOKED_MEAT), 1, "the meat went with nothing to take it");
}

#[test]
fn a_throw_with_no_direction_keeps_the_knife_in_the_hand() {
    // **`fight::throw` takes the thing out of the pack before it asks
    // whether there is a flight at all.** `finite` lets a zero aim through
    // (it is finite), `Flight::loose` answers `None` for a direction of no
    // length -- and by then the knife is out of the slot, and the `if let`
    // that would have put it in the air simply does nothing. No arrow, no
    // dropped item, no knife: one packet deletes whatever is in the hand.
    let (ctx, handle, _rx) = a_hunter();
    hold(&handle, Some(Stack::worn(BLOCK_COPPER_KNIFE, 1, 3)));
    assert!(primitive_shared::throwing::throwable(BLOCK_COPPER_KNIFE).is_some(), "the fixture needs something throwable");

    crate::logic::fight::throw(&ctx, &handle, [0.0, 0.0, 0.0], 1.0);

    let in_hand = handle.state.lock().unwrap().inventory.count(BLOCK_COPPER_KNIFE);
    let flying = !ctx.arrows.lock().unwrap().is_empty();
    let lying = on_the_ground(&ctx).iter().any(|&(block, _)| block == BLOCK_COPPER_KNIFE);
    assert!(in_hand == 1 || flying || lying, "a throw with no direction deleted the knife");
}
