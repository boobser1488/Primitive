//! The seal on a jug, on the server: putting one on, breaking one, and the
//! two things that tip an open jug out -- a throw and a fall.
//!
//! What a seal is, what it keeps and what breaks it are the rules in
//! `primitive_shared::seal`. The slow half -- food going off at a quarter of
//! its pace, the heat running a wax seal, water going to the air -- rides the
//! rot clock (`logic::rot`), which already walks every pack, chest, drop and
//! cache; the swim that softens a clay seal rides the pack's own soaking
//! (`wet::weather_inventory`). What is here is what a player *does*.
//!
//! ## Why the pack and not the world
//!
//! A seal goes on in the pack, by dropping the lump on the jug -- the pour's
//! gesture (`pour_into_jug`), on glass the same drag -- and comes off in the
//! pack or in the hand. Rejected: **sealing a jug set down, with the lump in
//! the hand.** It is a second place to do the same thing, and the one place a
//! phone is worst at: aiming a tap at a jug on the floor with the right square
//! held. The jug in the pack is one finger.

use std::sync::Arc;

use primitive_shared::inventory::Stack;
use primitive_shared::notice::Notice;
use primitive_shared::protocol::{BlockChange, ServerMessage};
use primitive_shared::seal::{self, Refusal, Seal};

use crate::net::players;
use crate::Context;

/// `ClientMessage::SealJug`: one lump out of `from` onto the jug in `jug`.
///
/// Both slots read from the server's own pack; nothing is taken unless the
/// seal goes on, and the refusal says why when there is a why a player can
/// do something about -- an empty jug, a must still working. A lump dropped
/// on something that is not a jug at all is the client's mistake and says
/// nothing.
pub(crate) fn seal_jug(handle: &Arc<players::PlayerHandle>, from: usize, jug: usize) {
    let outcome = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() || from == jug {
            return;
        }
        let slots = state.inventory.slots();
        let (Some(lump), Some(vessel)) = (slots.get(from).copied().flatten(), slots.get(jug).copied().flatten()) else {
            return;
        };
        let Some(with) = Seal::of_sealant(lump.block) else {
            return;
        };
        match seal::sealed_with(&vessel, with) {
            Ok(sealed) => {
                // **One lump, one jug.** A sealed jug stacks to one, and the
                // whole stack used to be sealed and put back into its one
                // slot: three jugs of water went in and one sealed jug came
                // out, the slot's refusal of the other two thrown away. Now
                // the lump seals the jug on top; the rest stay open where
                // they were, and a pack with no room for the sealed one is
                // told so and keeps its lump.
                let one = Stack::worn(sealed.block, 1, sealed.damage);
                if vessel.count > 1 {
                    if state.inventory.take_from(jug, 1) != 1 {
                        return;
                    }
                    if state.inventory.add_worn(one.block, one.count, one.damage) > 0 {
                        let back = state.inventory.put_in_slot(jug, Stack::worn(vessel.block, 1, vessel.damage));
                        debug_assert!(back.is_none(), "an open jug did not go back on its own stack");
                        drop(state);
                        handle.send(ServerMessage::Notice { what: Notice::PackFull });
                        return;
                    }
                } else {
                    // Emptied and refilled, for `pour_into_jug`'s reason: a
                    // slot that already holds a stack keeps its own wear word.
                    state.inventory.take_slot(jug);
                    let rejected = state.inventory.put_in_slot(jug, one);
                    debug_assert!(rejected.is_none(), "a sealed jug did not fit its own slot");
                }
                state.inventory.take_from(from, 1);
                state.inventory_dirty = true;
                Ok(())
            }
            Err(why) => Err(why),
        }
    };
    match outcome {
        Ok(()) => {
            crate::send_inventory(handle);
            refresh_weight(handle);
        }
        Err(Refusal::Empty) => {
            handle.send(ServerMessage::Notice { what: Notice::NothingToSeal });
        }
        Err(Refusal::StillWorking) => {
            handle.send(ServerMessage::Notice { what: Notice::MustStillWorking });
        }
        Err(Refusal::NotAVessel) => {}
    }
}

/// `ClientMessage::BreakSeal`: the seal on the jug in `slot` broken, and
/// spent. Anything not sealed is left alone.
pub(crate) fn break_seal(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, slot: usize) {
    let broke = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        let Some(open) = state.inventory.slots().get(slot).copied().flatten().and_then(|stack| seal::broken_open(&stack)) else {
            return;
        };
        state.inventory.take_slot(slot);
        let rejected = state.inventory.put_in_slot(slot, open);
        debug_assert!(rejected.is_none(), "an opened jug did not fit its own slot");
        state.inventory_dirty = true;
        (state.selected_slot == slot).then_some(open.block)
    };
    if let Some(held) = broke {
        crate::held_slot_changed(ctx, handle.id, slot, Some(held));
    }
    crate::send_inventory(handle);
}

/// What a throw does to a jug on its way out of the pack: an open jug of
/// something that runs lands empty, and how many jugs' worth went on the
/// ground is answered for the caller to pour out where it lands. A sealed
/// jug, and everything else, lands as it was.
///
/// **A thrown jug lands on its side**, which is what "проливается, если
/// уронить" is: the water does not wait for the jug to be picked up.
pub(crate) fn thrown(block: primitive_shared::types::BlockId, count: u32, damage: u32) -> (primitive_shared::types::BlockId, u32, u32) {
    if !seal::spills(block) {
        return (block, damage, 0);
    }
    let empty = seal::tipped_out(&Stack::worn(block, count, damage));
    (empty.block, empty.damage, count)
}

/// A fall that hurt: **every open jug of something that runs in the pack
/// tips out**, onto the ground where the player landed. A sealed jug rides
/// the fall. Told once, whatever the number of jugs, because what the player
/// has to learn from it is one thing.
pub(crate) fn tipped_by_a_fall(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let (jugs, feet, selected, held, spilled) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut jugs = 0;
        // **Every jug comes back, if not into its own square.** An empty jug
        // stacks to one (`types::stack_limit`) and a full one did not: three
        // jugs of water tipped back into their one square were one empty
        // jug, and the square's refusal of the other two was thrown away.
        // What the square will not take goes into the pack, and what the
        // pack will not take is set at the player's feet, below.
        let mut refused = Vec::new();
        for slot in 0..state.inventory.slots().len() {
            let Some(stack) = state.inventory.slots()[slot] else {
                continue;
            };
            if !seal::spills(stack.block) {
                continue;
            }
            jugs += stack.count;
            state.inventory.take_slot(slot);
            if let Some(rest) = state.inventory.put_in_slot(slot, seal::tipped_out(&stack)) {
                refused.push(rest);
            }
        }
        let mut spilled = Vec::new();
        for rest in refused {
            let left = state.inventory.add_worn(rest.block, rest.count, rest.damage);
            if left > 0 {
                spilled.push(Stack::worn(rest.block, left, rest.damage));
            }
        }
        if jugs > 0 {
            state.inventory_dirty = true;
        }
        let selected = state.selected_slot;
        (jugs, state.position, selected, state.inventory.block_in(selected), spilled)
    };
    if jugs == 0 {
        return;
    }
    if !spilled.is_empty() {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        for stack in spilled {
            items.spawn_worn(stack.block, stack.count, stack.damage, (feet.0, feet.1 + 0.5, feet.2), (0.0, 0.0, 0.0), None, std::time::Instant::now());
        }
    }
    let cell = (feet.0.floor() as i32, feet.1.floor() as i32, feet.2.floor() as i32);
    pour_on_the_ground(ctx, cell, jugs);
    crate::held_slot_changed(ctx, handle.id, selected, held);
    crate::send_inventory(handle);
    refresh_weight(handle);
    handle.send(ServerMessage::Notice { what: Notice::JugTippedOut });
}

/// `jugs` jugs' worth of water poured out at `at`, the way a knocked-over
/// jug's is (`tip_out_water`): written as shallow water that soaks away.
pub(crate) fn pour_on_the_ground(ctx: &Arc<Context>, at: (i32, i32, i32), jugs: u32) {
    let written = crate::logic::water::spill(
        &*ctx.world,
        at,
        jugs.saturating_mul(crate::logic::water::SPILL_EIGHTHS_PER_JUG),
    );
    if written.is_empty() {
        return;
    }
    ctx.spills.lock().unwrap_or_else(|e| e.into_inner()).spilled(at);
    let changes: Vec<BlockChange> = written
        .into_iter()
        .map(|((x, y, z), block_id)| {
            crate::notify_mechanics(ctx, x, y, z);
            BlockChange { global_x: x, global_y: y, global_z: z, block_id }
        })
        .collect();
    crate::broadcast_changes(ctx, changes);
}

fn refresh_weight(handle: &Arc<players::PlayerHandle>) {
    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
    let kilograms = state.inventory.total_weight();
    state.vitals.set_carried_weight(kilograms);
}

/// What the heat did to the jugs in one container on a step of the rot
/// clock: wax seals that ran, and open jugs the air emptied.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Weathered {
    pub ran: bool,
    pub softened: bool,
    pub dried: bool,
}

impl Weathered {
    pub fn any(self) -> bool {
        self.ran || self.softened || self.dried
    }
}

/// One step of the rot clock's weather over the jugs in `inventory`, in air
/// at `temperature_c`, with `wet` saying whether rain or water reaches it --
/// never for a pack, which the swim soaks on its own sample. Every jug
/// rewritten in its own slot.
pub fn weather_jugs(inventory: &mut primitive_shared::inventory::Inventory, temperature_c: f32, wet: bool) -> Weathered {
    let mut news = Weathered::default();
    for slot in 0..inventory.slots().len() {
        let Some(stack) = inventory.slots()[slot] else {
            continue;
        };
        if !seal::weathers(&stack) {
            continue;
        }
        let next = if let Some(open) = seal::given_way(&stack, temperature_c, wet) {
            if seal::seal_of(stack.block) == Some(Seal::Clay) {
                news.softened = true;
            } else {
                news.ran = true;
            }
            open
        } else if let Some(drier) = seal::evaporated(&stack, temperature_c) {
            news.dried |= primitive_shared::types::block_kind(drier.block) == primitive_shared::types::BLOCK_JUG;
            drier
        } else {
            continue;
        };
        inventory.take_slot(slot);
        if let Some(left) = inventory.put_in_slot(slot, next) {
            inventory.add_worn(left.block, left.count, left.damage);
        }
    }
    news
}

/// The same over one stack, for a drop on the ground and a cache.
pub fn weather_jug(stack: Stack, temperature_c: f32, wet: bool) -> Option<Stack> {
    if !seal::weathers(&stack) {
        return None;
    }
    seal::given_way(&stack, temperature_c, wet).or_else(|| seal::evaporated(&stack, temperature_c))
}

#[cfg(test)]
mod tests {
    use super::*;
    use primitive_shared::body::Water;
    use primitive_shared::inventory::Inventory;
    use primitive_shared::types::{jug_of, BLOCK_JUG, BLOCK_JUG_WATER};

    #[test]
    fn a_seal_costs_one_lump_and_breaking_it_gives_nothing_back() {
        use crate::butchering_tests::a_hunter;
        use primitive_shared::types::BLOCK_BEESWAX;
        let (ctx, handle, _rx) = a_hunter();
        {
            let mut state = handle.state.lock().unwrap();
            state.inventory.put_in_slot(0, Stack::new(jug_of(Water::Fresh), 1));
            state.inventory.put_in_slot(1, Stack::new(BLOCK_BEESWAX, 2));
            state.selected_slot = 0;
        }
        seal_jug(&handle, 1, 0);
        {
            let state = handle.state.lock().unwrap();
            assert_eq!(state.inventory.count(BLOCK_BEESWAX), 1, "a seal took other than one lump of wax");
            assert_eq!(seal::seal_of(state.inventory.block_in(0).unwrap()), Some(Seal::Wax));
        }
        break_seal(&ctx, &handle, 0);
        let state = handle.state.lock().unwrap();
        assert_eq!(state.inventory.block_in(0), Some(jug_of(Water::Fresh)), "the seal broke into something other than the jug");
        assert_eq!(state.inventory.count(BLOCK_BEESWAX), 1, "breaking the seal gave the wax back");
        assert_eq!(state.inventory.total_items(), 2, "breaking a seal made or lost something");
    }

    /// Every jug in the pack and on the ground, whatever is in it.
    fn jugs_everywhere(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, besides: u32) -> u32 {
        let in_pack = handle.state.lock().unwrap().inventory.total_items() - besides;
        let on_ground: u32 = ctx.items.lock().unwrap().iter().map(|item| item.count).sum();
        in_pack + on_ground
    }

    #[test]
    fn a_lump_on_a_stack_of_three_jugs_seals_one_and_loses_none() {
        // Red before the fix: the whole stack was sealed into the one square,
        // and a sealed jug stacks to one -- two jugs went nowhere.
        use crate::butchering_tests::a_hunter;
        use primitive_shared::types::BLOCK_BEESWAX;
        let (ctx, handle, _rx) = a_hunter();
        {
            let mut state = handle.state.lock().unwrap();
            assert!(state.inventory.put_in_slot(0, Stack::new(jug_of(Water::Fresh), 3)).is_none(), "three jugs of water do not stack");
            state.inventory.put_in_slot(1, Stack::new(BLOCK_BEESWAX, 2));
        }
        seal_jug(&handle, 1, 0);
        let state = handle.state.lock().unwrap();
        assert_eq!(state.inventory.count(BLOCK_BEESWAX), 1, "the seal took other than one lump");
        let sealed: u32 = state.inventory.slots().iter().flatten().filter(|s| seal::is_sealed(s.block)).map(|s| s.count).sum();
        assert_eq!(sealed, 1, "one lump sealed {sealed} jugs");
        drop(state);
        assert_eq!(jugs_everywhere(&ctx, &handle, 1), 3, "three jugs went into the seal and a different number came out");
    }

    #[test]
    fn three_jugs_of_water_tipped_out_by_a_fall_come_back_as_three_empty_jugs() {
        // Red before the fix: three empty jugs were put back into the one
        // square that holds one, and the square's refusal was thrown away.
        use crate::butchering_tests::a_hunter;
        let (ctx, handle, _rx) = a_hunter();
        assert!(
            handle.state.lock().unwrap().inventory.put_in_slot(0, Stack::new(jug_of(Water::Fresh), 3)).is_none(),
            "three jugs of water do not stack"
        );
        tipped_by_a_fall(&ctx, &handle);
        assert_eq!(jugs_everywhere(&ctx, &handle, 0), 3, "three jugs fell and a different number got up");
    }

    #[test]
    fn an_empty_jug_and_a_working_must_keep_their_lump() {
        use crate::butchering_tests::a_hunter;
        use primitive_shared::types::{BLOCK_JUG_MUST, BLOCK_RESIN};
        let (_ctx, handle, _rx) = a_hunter();
        {
            let mut state = handle.state.lock().unwrap();
            state.inventory.put_in_slot(0, Stack::new(BLOCK_JUG, 1));
            state.inventory.put_in_slot(1, Stack::new(BLOCK_RESIN, 2));
            state.inventory.put_in_slot(2, Stack::new(BLOCK_JUG_MUST, 1));
        }
        seal_jug(&handle, 1, 0);
        seal_jug(&handle, 1, 2);
        let state = handle.state.lock().unwrap();
        assert_eq!(state.inventory.count(BLOCK_RESIN), 2, "a refused seal spent the resin");
        assert_eq!(state.inventory.block_in(0), Some(BLOCK_JUG));
        assert_eq!(state.inventory.block_in(2), Some(BLOCK_JUG_MUST));
    }

    #[test]
    fn a_thrown_open_jug_lands_empty_and_a_sealed_one_lands_full() {
        let (block, _, jugs) = thrown(jug_of(Water::Fresh), 1, 0);
        assert_eq!((block, jugs), (BLOCK_JUG, 1), "a thrown jug of water kept its water");
        let sealed = seal::sealed_with(&Stack::new(jug_of(Water::Fresh), 1), Seal::Resin).unwrap();
        let (block, _, jugs) = thrown(sealed.block, 1, sealed.damage);
        assert_eq!((block, jugs), (sealed.block, 0), "a sealed jug spilled when it was thrown");
    }

    #[test]
    fn the_heat_runs_wax_and_dries_an_open_jug_and_leaves_resin_alone() {
        let mut pack = Inventory::new();
        let water = Stack::new(jug_of(Water::Fresh), 1);
        pack.put_in_slot(0, seal::sealed_with(&water, Seal::Wax).unwrap());
        pack.put_in_slot(1, seal::sealed_with(&water, Seal::Resin).unwrap());
        pack.put_in_slot(2, water);
        let news = weather_jugs(&mut pack, 40.0, false);
        assert!(news.ran, "a wax seal held at forty degrees");
        assert_eq!(primitive_shared::types::block_kind(pack.block_in(0).unwrap()), BLOCK_JUG_WATER, "the wax ran and the jug is not open");
        assert!(seal::is_sealed(pack.block_in(1).unwrap()), "resin gave way in the heat");
        for _ in 0..seal::EVAPORATES_IN_STEPS {
            weather_jugs(&mut pack, 40.0, false);
        }
        assert_eq!(pack.block_in(2), Some(BLOCK_JUG), "an open jug in a hot day kept its water");
        assert!(seal::is_sealed(pack.block_in(1).unwrap()));
        assert_eq!(seal::opened(pack.block_in(1).unwrap()), Some(jug_of(Water::Fresh)), "water left a sealed jug");
    }
}
