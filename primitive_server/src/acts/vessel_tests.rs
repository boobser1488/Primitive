use super::*;
use primitive_shared::body::Water;
use primitive_shared::inventory::{
    filled_jug, jug_contents, vessel_store_contents, Stack, JUG_UNITS,
};
use primitive_shared::types::{
    barrel_of, BARREL_DRINK_JUGS, BLOCK_AIR, BLOCK_BARREL, BLOCK_GRAIN, BLOCK_JUG,
    BLOCK_RAW_MEAT, BLOCK_SEEDS, BLOCK_STONE,
};

/// Where every test here puts its barrel or its jug: open air above
/// the generated ground of chunk (0, 0), beside the player.
const AT: (i32, i32, i32) = (3, 200, 3);

/// A stone floor under `AT`, reaching past where any spill can run.
fn floor_under_at(ctx: &Arc<Context>) {
    for x in AT.0 - 4..=AT.0 + 4 {
        for z in AT.2 - 4..=AT.2 + 4 {
            assert!(ctx.world.set_block(x, AT.1 - 1, z, BLOCK_STONE));
        }
    }
}

/// Every eighth of water on the floor round `AT`.
fn water_round_at(ctx: &Arc<Context>) -> u32 {
    let mut total = 0;
    for x in AT.0 - 4..=AT.0 + 4 {
        for z in AT.2 - 4..=AT.2 + 4 {
            total += u32::from(primitive_shared::fluid::depth(ctx.world.cached_block(x, AT.1, z).unwrap_or(BLOCK_AIR)));
        }
    }
    total
}

#[test]
fn a_barrel_of_water_broken_floods_the_floor_by_what_it_held_and_drops_empty() {
    let (ctx, _handle) = a_world_and_a_player();
    floor_under_at(&ctx);
    let full = barrel_of(Water::Fresh, 5);
    assert!(ctx.world.set_block(AT.0, AT.1, AT.2, BLOCK_AIR));
    spawn_block_drop(&ctx, full, AT);
    assert_eq!(water_round_at(&ctx), 5 * logic::water::SPILL_EIGHTHS_PER_JUG, "the floor did not get what the barrel held");
    assert!(!ctx.spills.lock().unwrap().is_empty(), "the spill is not timed to dry");
    let items = ctx.items.lock().unwrap();
    let barrels: u32 = items.iter().filter(|item| item.block == BLOCK_BARREL).map(|item| item.count).sum();
    assert_eq!(barrels, 1, "the staves did not come back as one empty barrel");
}

#[test]
fn a_jug_of_water_set_down_and_knocked_over_wets_its_cell_and_comes_back_empty() {
    use primitive_shared::types::{jug_of, BLOCK_JUG_WATER, BLOCK_SET_DOWN};
    let (ctx, _handle) = a_world_and_a_player();
    floor_under_at(&ctx);
    assert!(ctx.world.set_block(AT.0, AT.1, AT.2, BLOCK_SET_DOWN));
    ctx.chests.lock().unwrap().edit(AT, |store| store.put_in_slot(0, Stack::new(jug_of(Water::Standing), 1)));
    assert!(ctx.world.set_block(AT.0, AT.1, AT.2, BLOCK_AIR));
    // Twice, as the player's break does it: once before the store is
    // spilled and once from the drop. The water goes on the floor once.
    tip_out_water(&ctx, BLOCK_SET_DOWN, AT);
    spawn_block_drop(&ctx, BLOCK_SET_DOWN, AT);
    assert_eq!(water_round_at(&ctx), logic::water::SPILL_EIGHTHS_PER_JUG, "a knocked-over jug spilled the wrong amount");
    let items = ctx.items.lock().unwrap();
    assert!(!items.iter().any(|item| primitive_shared::types::block_kind(item.block) == BLOCK_JUG_WATER), "the jug came back full");
    let jugs: Vec<_> = items.iter().filter(|item| item.block == BLOCK_JUG).collect();
    assert_eq!(jugs.len(), 1, "the jug did not come back");
    assert_eq!(jug_contents(&Stack::worn(jugs[0].block, jugs[0].count, jugs[0].damage)), None, "the empty jug holds something");
}

#[test]
fn a_ctrl_click_sends_every_stack_of_one_kind_into_the_chest_and_nothing_else() {
    // "Сделай сочетания клавиш для работы в хранилищах".
    use primitive_shared::protocol::Side;
    use primitive_shared::types::{BLOCK_BERRIES, BLOCK_CHEST, BLOCK_COBBLESTONE};
    let (ctx, handle) = a_world_and_a_player();
    let chest = (AT.0 + 1, AT.1, AT.2);
    assert!(ctx.world.set_block(chest.0, chest.1, chest.2, BLOCK_CHEST));
    let cobble_slot = {
        let mut state = handle.state.lock().unwrap();
        state.inventory = primitive_shared::inventory::Inventory::new();
        let stack = primitive_shared::types::stack_limit(BLOCK_COBBLESTONE);
        state.inventory.add(BLOCK_COBBLESTONE, stack * 3);
        state.inventory.add(BLOCK_BERRIES, 5);
        (0..primitive_shared::inventory::SLOTS)
            .find(|&s| state.inventory.block_in(s) == Some(BLOCK_COBBLESTONE))
            .expect("cobble in the pack")
    };
    open_chest(&ctx, &handle, chest);
    chest_move_kind(&ctx, &handle, Side::Pack, cobble_slot as u8);
    let state = handle.state.lock().unwrap();
    assert_eq!(state.inventory.count(BLOCK_COBBLESTONE), 0, "a stack of cobble stayed in the pack");
    assert_eq!(state.inventory.count(BLOCK_BERRIES), 5, "the berries went with the cobble");
    let chests = ctx.chests.lock().unwrap();
    let stored = chests.contents(chest);
    let in_chest: u32 = (0..primitive_shared::inventory::SLOTS)
        .filter(|&s| stored.block_in(s) == Some(BLOCK_COBBLESTONE))
        .map(|s| stored.count_in(s))
        .sum();
    assert_eq!(in_chest, primitive_shared::types::stack_limit(BLOCK_COBBLESTONE) * 3);
}

/// Both gestures used to stop at the fortieth square, so whatever was in a
/// worn rucksack's compartment stayed on the player's back.
#[test]
fn a_ctrl_click_and_store_all_reach_into_the_rucksack_too() {
    use primitive_shared::protocol::Side;
    use primitive_shared::types::{BLOCK_BERRIES, BLOCK_CHEST, BLOCK_COBBLESTONE};
    let (ctx, handle) = a_world_and_a_player();
    let chest = (AT.0 + 1, AT.1, AT.2);
    assert!(ctx.world.set_block(chest.0, chest.1, chest.2, BLOCK_CHEST));
    let fill = |handle: &Arc<players::PlayerHandle>, kind| {
        let mut state = handle.state.lock().unwrap();
        state.inventory = primitive_shared::inventory::Inventory::new();
        state.inventory.open_backpack();
        // The forty squares full of berries, so the cobble lands in the
        // compartment after them.
        state.inventory.add(BLOCK_BERRIES, primitive_shared::types::stack_limit(BLOCK_BERRIES) * primitive_shared::inventory::SLOTS as u32);
        state.inventory.add(kind, 3);
        (primitive_shared::inventory::SLOTS..primitive_shared::inventory::MAX_SLOTS)
            .find(|&s| state.inventory.block_in(s) == Some(kind))
            .expect("the cobble is not in the rucksack")
    };
    let in_rucksack = fill(&handle, BLOCK_COBBLESTONE);
    open_chest(&ctx, &handle, chest);
    chest_move_kind(&ctx, &handle, Side::Pack, in_rucksack as u8);
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_COBBLESTONE), 0, "a ctrl-click left the rucksack's cobble behind");
    ctx.chests.lock().unwrap().edit(chest, |c| {
        *c = primitive_shared::inventory::Inventory::chest();
        true
    });
    fill(&handle, BLOCK_COBBLESTONE);
    {
        // The berries out again, or they would fill the chest first.
        let mut state = handle.state.lock().unwrap();
        for s in 0..primitive_shared::inventory::SLOTS {
            let n = state.inventory.count_in(s);
            state.inventory.take_from(s, n);
        }
    }
    chest_bulk_move(&ctx, &handle, true);
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_COBBLESTONE), 0, "store-all left the rucksack's cobble behind");
}

/// A loaded world and a player standing at `AT`, full of water.
fn a_world_and_a_player() -> (Arc<Context>, Arc<players::PlayerHandle>) {
    let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
    let chunk = ctx.world.generate(ChunkPos { x: 0, z: 0 });
    ctx.world.insert(chunk);
    (ctx, a_player())
}

fn a_player() -> Arc<players::PlayerHandle> {
    let (tx, rx) = tokio::sync::mpsc::channel(64);
    let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel(8);
    // Kept alive: a dropped receiver closes the queue and every `send`
    // below would count as a drop.
    std::mem::forget((rx, chunk_rx));
    let at = (AT.0 as f32 + 0.5, AT.1 as f32, AT.2 as f32 + 0.5);
    Arc::new(players::PlayerHandle::new(
        1,
        "potter".to_string(),
        "127.0.0.1:1".parse().unwrap(),
        tx,
        chunk_tx,
        10_000,
        primitive_shared::geometry::wide(at),
        crate::logic::anticheat::AntiCheat::new(
            crate::settings::AntiCheatSettings::default(),
            8,
            primitive_shared::geometry::wide(at),
        ),
    ))
}

fn thirsty(handle: &Arc<players::PlayerHandle>) {
    handle.state.lock().unwrap().vitals.set_hydration(0.0);
}

#[test]
fn drinking_from_a_fresh_barrel_quenches_thirst_and_lowers_it_by_one_drink() {
    let (ctx, handle) = a_world_and_a_player();
    thirsty(&handle);
    let barrel = barrel_of(Water::Fresh, 4);
    assert!(ctx.world.set_block(AT.0, AT.1, AT.2, barrel));

    use_barrel(&ctx, &handle, AT, barrel, None);

    assert_eq!(
        ctx.world.cached_block(AT.0, AT.1, AT.2),
        Some(barrel_of(Water::Fresh, 4 - BARREL_DRINK_JUGS)),
        "the barrel did not go down by the defined amount"
    );
    let state = handle.state.lock().unwrap();
    assert_eq!(
        state.vitals.hydration(),
        primitive_shared::body::JUG_HYDRATION,
        "a drink from a barrel was not worth the jug it cost"
    );
    assert_eq!(state.vitals.illness_owed(), 0.0, "river water from a barrel made somebody ill");
}

#[test]
fn an_empty_barrel_gives_nothing_to_drink() {
    let (ctx, handle) = a_world_and_a_player();
    thirsty(&handle);
    assert!(ctx.world.set_block(AT.0, AT.1, AT.2, BLOCK_BARREL));

    use_barrel(&ctx, &handle, AT, BLOCK_BARREL, None);

    assert_eq!(ctx.world.cached_block(AT.0, AT.1, AT.2), Some(BLOCK_BARREL));
    assert_eq!(handle.state.lock().unwrap().vitals.hydration(), 0.0, "water out of nothing");
}

#[test]
fn a_full_player_at_a_barrel_leaves_the_water_in_it() {
    // The ordering `drink_from_barrel` is written in: the barrel goes
    // down first and comes back up when the body says no. Got wrong,
    // a sated player clicking a barrel pours it on the ground.
    let (ctx, handle) = a_world_and_a_player();
    let barrel = barrel_of(Water::Fresh, 2);
    assert!(ctx.world.set_block(AT.0, AT.1, AT.2, barrel));

    use_barrel(&ctx, &handle, AT, barrel, None);

    assert_eq!(ctx.world.cached_block(AT.0, AT.1, AT.2), Some(barrel), "a jug was poured away");
}

#[test]
fn salt_water_from_a_barrel_does_what_the_sea_does() {
    // Not "makes you thirstier by some amount": *the same* amount and
    // the same illness a swallow of the sea costs, because the barrel
    // is supposed to have no rules of its own. So the answer is
    // compared with the sea's own call on an identical body.
    let (ctx, from_barrel) = a_world_and_a_player();
    let from_the_sea = a_player();
    for handle in [&from_barrel, &from_the_sea] {
        let mut state = handle.state.lock().unwrap();
        state.vitals.set_hydration(primitive_shared::body::MAX_HYDRATION / 2.0);
        // Both unlucky, so the illness is compared rather than two dice.
        state.vitals.catch_the_next_illness();
    }
    let barrel = barrel_of(Water::Salt, 3);
    assert!(ctx.world.set_block(AT.0, AT.1, AT.2, barrel));

    use_barrel(&ctx, &from_barrel, AT, barrel, None);
    from_the_sea
        .state
        .lock()
        .unwrap()
        .vitals
        .drink_water(Water::Salt, primitive_shared::body::JUG_HYDRATION);

    let barrel_state = from_barrel.state.lock().unwrap();
    let sea_state = from_the_sea.state.lock().unwrap();
    assert!(
        barrel_state.vitals.hydration() < primitive_shared::body::MAX_HYDRATION / 2.0,
        "salt from a barrel quenched a thirst"
    );
    assert_eq!(barrel_state.vitals.hydration(), sea_state.vitals.hydration());
    assert_eq!(barrel_state.vitals.illness_owed(), sea_state.vitals.illness_owed());
    assert!(barrel_state.vitals.illness_owed() > 0.0, "the sea from a barrel did not make anyone ill");
    assert_eq!(
        ctx.world.cached_block(AT.0, AT.1, AT.2),
        Some(barrel_of(Water::Salt, 3 - BARREL_DRINK_JUGS))
    );
}

/// A player holding `jug` in the selected slot and nothing else.
fn holding(handle: &Arc<players::PlayerHandle>, jug: Stack) {
    let mut state = handle.state.lock().unwrap();
    state.inventory = primitive_shared::inventory::Inventory::new();
    let slot = state.selected_slot;
    state.inventory.put_in_slot(slot, jug);
}

fn in_hand(handle: &Arc<players::PlayerHandle>) -> Option<Stack> {
    let state = handle.state.lock().unwrap();
    state.inventory.slots()[state.selected_slot]
}

/// **A jug dipped in a lake takes nothing out of the world**, so it can
/// leave no dimple: `fill_vessel` swaps the jug in the pack and never
/// writes the cell. A jug is two litres and the smallest water the world
/// holds is an eighth of a cube, a hundred and twenty-five (see
/// `water::SPILL_EIGHTHS_PER_JUG` for the other direction) -- a jug that
/// took an eighth would drain a pond sixty times faster than it should,
/// and one that took nothing is the true answer to the nearest eighth.
#[test]
fn a_jug_dipped_in_a_lake_leaves_the_lake_as_it_was() {
    use primitive_shared::types::jug_of;
    let (ctx, handle) = a_world_and_a_player();
    floor_under_at(&ctx);
    let full = primitive_shared::fluid::with_depth(primitive_shared::fluid::SOURCE_DEPTH);
    for x in AT.0 - 4..=AT.0 + 4 {
        for z in AT.2 - 4..=AT.2 + 4 {
            assert!(ctx.world.set_block(x, AT.1, z, full));
        }
    }
    let before = water_round_at(&ctx);
    holding(&handle, Stack::new(BLOCK_JUG, 1));
    use_block(&ctx, &handle, AT);
    let jug = in_hand(&handle).map(|s| s.block);
    assert!(jug.is_some_and(|b| b != BLOCK_JUG && [Water::Standing, Water::Fresh, Water::Salt].iter().any(|&w| b == jug_of(w))), "the jug did not fill: {jug:?}");
    assert_eq!(water_round_at(&ctx), before, "dipping a jug took water out of the lake");
    assert_eq!(ctx.world.cached_block(AT.0, AT.1, AT.2), Some(full), "the cell the jug was dipped in changed");
}

#[test]
fn a_full_jug_of_grain_empties_into_a_barrel_and_an_empty_jug_scoops_it_back() {
    use primitive_shared::types::barrel_goods;
    let (ctx, handle) = a_world_and_a_player();
    assert!(ctx.world.set_block(AT.0, AT.1, AT.2, BLOCK_BARREL));
    holding(&handle, filled_jug(BLOCK_SEEDS, JUG_UNITS));

    use_barrel(&ctx, &handle, AT, BLOCK_BARREL, Some(BLOCK_JUG));
    let poured = ctx.world.cached_block(AT.0, AT.1, AT.2).unwrap();
    assert_eq!(barrel_goods(poured), Some((BLOCK_SEEDS, 1)), "the seed did not go into the barrel");
    assert_eq!(in_hand(&handle), Some(Stack::new(BLOCK_JUG, 1)), "the jug still has seed in it");

    use_barrel(&ctx, &handle, AT, poured, Some(BLOCK_JUG));
    assert_eq!(ctx.world.cached_block(AT.0, AT.1, AT.2), Some(BLOCK_BARREL), "the barrel kept seed it gave out");
    assert_eq!(
        in_hand(&handle).as_ref().and_then(jug_contents),
        Some((BLOCK_SEEDS, JUG_UNITS)),
        "the scooped jug came back short"
    );
}

#[test]
fn a_barrel_refuses_a_part_jug_another_grain_and_water_and_loses_nothing_doing_it() {
    use primitive_shared::types::{barrel_of_goods, jug_of, BLOCK_JUG_WATER, BLOCK_MILLET};
    let (ctx, handle) = a_world_and_a_player();
    let wheat = barrel_of_goods(BLOCK_GRAIN, 3).unwrap();
    assert!(ctx.world.set_block(AT.0, AT.1, AT.2, wheat));

    for jug in [filled_jug(BLOCK_MILLET, JUG_UNITS), filled_jug(BLOCK_GRAIN, 9)] {
        holding(&handle, jug);
        use_barrel(&ctx, &handle, AT, wheat, Some(BLOCK_JUG));
        assert_eq!(ctx.world.cached_block(AT.0, AT.1, AT.2), Some(wheat), "the barrel took {jug:?}");
        assert_eq!(in_hand(&handle), Some(jug), "a refused jug was emptied anyway");
    }
    holding(&handle, Stack::new(jug_of(Water::Fresh), 1));
    use_barrel(&ctx, &handle, AT, wheat, Some(BLOCK_JUG_WATER));
    assert_eq!(ctx.world.cached_block(AT.0, AT.1, AT.2), Some(wheat), "water was poured onto grain");
    assert_eq!(in_hand(&handle).map(|s| s.block), Some(jug_of(Water::Fresh)));

    // A thirsty bare hand at a barrel of grain drinks nothing out of it.
    thirsty(&handle);
    holding(&handle, Stack::new(BLOCK_STONE, 1));
    use_barrel(&ctx, &handle, AT, wheat, None);
    assert_eq!(ctx.world.cached_block(AT.0, AT.1, AT.2), Some(wheat), "somebody drank the grain");
    assert_eq!(handle.state.lock().unwrap().vitals.hydration(), 0.0);

    // ...and grain does not go into water either.
    let river = barrel_of(Water::Fresh, 2);
    assert!(ctx.world.set_block(AT.0, AT.1, AT.2, river));
    holding(&handle, filled_jug(BLOCK_GRAIN, JUG_UNITS));
    use_barrel(&ctx, &handle, AT, river, Some(BLOCK_JUG));
    assert_eq!(ctx.world.cached_block(AT.0, AT.1, AT.2), Some(river), "grain was tipped into water");
    assert_eq!(in_hand(&handle).as_ref().and_then(jug_contents), Some((BLOCK_GRAIN, JUG_UNITS)));
}

#[test]
fn a_barrel_of_grain_broken_spills_every_jug_of_it_beside_the_staves() {
    use primitive_shared::types::barrel_of_goods;
    let (ctx, _handle) = a_world_and_a_player();
    let full = barrel_of_goods(BLOCK_GRAIN, 5).unwrap();
    assert!(ctx.world.set_block(AT.0, AT.1, AT.2, BLOCK_AIR));
    spawn_block_drop(&ctx, full, AT);

    let items = ctx.items.lock().unwrap();
    let grain: u32 = items.iter().filter(|item| item.block == BLOCK_GRAIN).map(|item| item.count).sum();
    assert_eq!(grain, 5 * JUG_UNITS, "a broken barrel of grain lost some of it");
    let barrels: u32 = items.iter().filter(|item| item.block == BLOCK_BARREL).map(|item| item.count).sum();
    assert_eq!(barrels, 1, "the staves did not come back as one empty barrel");
}

#[test]
fn a_jug_set_down_and_broken_drops_the_same_jug_of_grain() {
    let (ctx, _handle) = a_world_and_a_player();
    assert!(ctx.world.set_block(AT.0, AT.1, AT.2, BLOCK_JUG));
    set_down_vessel(&ctx, AT, filled_jug(BLOCK_GRAIN, 12).damage);
    {
        let chests = ctx.chests.lock().unwrap();
        assert_eq!(
            vessel_store_contents(&chests.contents(AT)),
            Some((BLOCK_GRAIN, 12)),
            "setting the jug down lost what was in it"
        );
    }

    assert!(ctx.world.set_block(AT.0, AT.1, AT.2, BLOCK_AIR));
    spawn_block_drop(&ctx, BLOCK_JUG, AT);

    let items = ctx.items.lock().unwrap();
    let jugs: Vec<_> = items.iter().filter(|item| item.block == BLOCK_JUG).collect();
    assert_eq!(jugs.len(), 1, "breaking one jug dropped {} of them", jugs.len());
    assert_eq!(
        jug_contents(&Stack::worn(jugs[0].block, jugs[0].count, jugs[0].damage)),
        Some((BLOCK_GRAIN, 12)),
        "the jug came back empty"
    );
    assert!(
        !items.iter().any(|item| item.block == BLOCK_GRAIN),
        "the grain was spilled beside the jug as well as kept in it"
    );
    assert!(
        !ctx.chests.lock().unwrap().holds_anything(AT),
        "the grain stayed behind in a cell with no jug in it"
    );
}

#[test]
fn a_set_down_jug_takes_a_jugs_measure_and_nothing_that_would_not_pour() {
    // Through the chest gesture a client really sends, because the
    // store's own slot limit is a stack's: without the vessel arm a
    // whole pack slot of seeds would go into a sixteen-unit jug.
    let (ctx, handle) = a_world_and_a_player();
    assert!(ctx.world.set_block(AT.0, AT.1, AT.2, BLOCK_JUG));
    {
        let mut state = handle.state.lock().unwrap();
        state.inventory.put_in_slot(0, Stack::new(BLOCK_SEEDS, 40));
        state.inventory.put_in_slot(1, Stack::new(BLOCK_RAW_MEAT, 3));
    }
    open_chest(&ctx, &handle, AT);
    assert_eq!(handle.state.lock().unwrap().open_chest, Some(AT), "the jug did not open");

    chest_move(&ctx, &handle, (Side::Pack, 0), (Side::Chest, 0), primitive_shared::inventory::Portion::Whole);
    chest_move(&ctx, &handle, (Side::Pack, 1), (Side::Chest, 0), primitive_shared::inventory::Portion::Whole);

    assert_eq!(
        vessel_store_contents(&ctx.chests.lock().unwrap().contents(AT)),
        Some((BLOCK_SEEDS, JUG_UNITS))
    );
    let state = handle.state.lock().unwrap();
    assert_eq!(state.inventory.count(BLOCK_SEEDS), 40 - JUG_UNITS, "seeds were poured into the floor");
    assert_eq!(state.inventory.count(BLOCK_RAW_MEAT), 3, "meat went into a jug on a shelf");
}

#[test]
fn a_jug_can_be_emptied_into_the_last_rucksack_square_only_when_worn() {
    use primitive_shared::inventory::{MAX_SLOTS, Portion};
    let handle = a_player();
    holding(&handle, filled_jug(BLOCK_GRAIN, 9));
    take_from_jug(&handle, 0, MAX_SLOTS - 1, Portion::Half);
    {
        let mut state = handle.state.lock().unwrap();
        assert_eq!(state.inventory.count(BLOCK_GRAIN), 0);
        state.inventory.open_backpack();
    }
    take_from_jug(&handle, 0, MAX_SLOTS - 1, Portion::Half);
    let state = handle.state.lock().unwrap();
    assert_eq!(state.inventory.count_in(MAX_SLOTS - 1), 5);
    assert_eq!(jug_contents(&state.inventory.slots()[0].unwrap()), Some((BLOCK_GRAIN, 4)));
}

#[test]
fn a_worn_garment_can_come_off_into_a_rucksack_when_the_main_pack_is_full() {
    use primitive_shared::inventory::SLOTS;
    use primitive_shared::types::{BLOCK_LEATHER_BOOTS, BLOCK_RUCKSACK};
    let (ctx, handle) = a_world_and_a_player();
    let boots = Stack::worn(BLOCK_LEATHER_BOOTS, 1, 7);
    let position = primitive_shared::equipment::position_of(boots.block).unwrap();
    {
        let mut state = handle.state.lock().unwrap();
        state.equipment.wear(Stack::new(BLOCK_RUCKSACK, 1));
        state.equipment.wear(boots);
        state.inventory.open_backpack();
        for slot in 0..SLOTS {
            state.inventory.put_in_slot(slot, Stack::new(BLOCK_STONE, 1));
        }
    }
    unequip_slot(&ctx, &handle, position);
    let state = handle.state.lock().unwrap();
    assert_eq!(state.inventory.slots()[SLOTS], Some(boots));
    assert!(state.equipment.at(position).is_none());
}

#[test]
fn taking_from_a_jug_in_hand_fills_the_chosen_square_and_keeps_the_rest() {
    let handle = a_player();
    {
        let mut state = handle.state.lock().unwrap();
        state.inventory.put_in_slot(0, filled_jug(BLOCK_GRAIN, 9));
        state.inventory.put_in_slot(6, Stack::new(BLOCK_STONE, 1));
    }

    take_from_jug(&handle, 0, 5, primitive_shared::inventory::Portion::Half);
    {
        let state = handle.state.lock().unwrap();
        assert_eq!(state.inventory.slots()[5], Some(Stack::new(BLOCK_GRAIN, 5)), "half of nine is five");
        assert_eq!(jug_contents(&state.inventory.slots()[0].unwrap()), Some((BLOCK_GRAIN, 4)));
    }

    // Onto a square holding something else: that would be swapping the
    // stone into the jug, and nothing happens.
    take_from_jug(&handle, 0, 6, primitive_shared::inventory::Portion::Whole);
    // ...and into the jug's own square, which is no gesture either.
    take_from_jug(&handle, 0, 0, primitive_shared::inventory::Portion::Whole);
    let state = handle.state.lock().unwrap();
    assert_eq!(jug_contents(&state.inventory.slots()[0].unwrap()), Some((BLOCK_GRAIN, 4)));
    assert_eq!(state.inventory.count(BLOCK_GRAIN), 5, "grain was made or lost");
    assert_eq!(state.inventory.count(BLOCK_STONE), 1);
}

#[test]
fn a_said_number_out_of_a_jug_is_that_many_and_never_more_than_it_holds() {
    use primitive_shared::inventory::Portion;
    let handle = a_player();
    handle.state.lock().unwrap().inventory.put_in_slot(0, filled_jug(BLOCK_GRAIN, 9));
    take_from_jug(&handle, 0, 5, Portion::Exactly(2));
    {
        let state = handle.state.lock().unwrap();
        assert_eq!(state.inventory.slots()[5], Some(Stack::new(BLOCK_GRAIN, 2)));
        assert_eq!(jug_contents(&state.inventory.slots()[0].unwrap()), Some((BLOCK_GRAIN, 7)));
    }
    take_from_jug(&handle, 0, 5, Portion::Exactly(50));
    let state = handle.state.lock().unwrap();
    assert_eq!(state.inventory.count(BLOCK_GRAIN), 9, "grain was made or lost");
    assert_eq!(state.inventory.count_in(5), 9, "the rest of the jug did not follow");
}
