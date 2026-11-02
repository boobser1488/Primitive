//! What a player wears, and what a jug carries when it is not carrying
//! water.
//!
//! Equipping, taking off, pouring into and out of a jug: each is a move
//! between the pack and somewhere else that must not make or lose
//! anything on the way, and each ends in `finish_equipment_change`, so
//! the weight, the warmth and the mods hear about it the same way.

use crate::*;

// ---- what a player is wearing ----
//
// Two gestures and nothing else. There is no *moving* a garment between
// slots, because the slot a garment goes in is a fact about the garment
// (see `primitive_shared::equipment::slot_of`) -- so the whole surface
// is "put this on" and "take that off", and neither of them carries a
// destination for a client to get wrong or to lie about.

/// Puts on whatever is in a slot of the player's pack.
///
/// Whatever comes off goes back into the pack, and if it will not fit
/// the swap is refused outright rather than half done. That is the one
/// rule this function actually enforces: **a gesture that cannot be
/// completed must change nothing.** Taking the tunic off first and then
/// discovering there is nowhere to put it is how a player's second-best
/// coat stops existing.
pub(crate) fn equip_from_slot(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    slot: usize,
) {
    let changed: Option<primitive_shared::equipment::Slot> = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        let Some(stack) = state.inventory.slots().get(slot).copied().flatten() else {
            return;
        };
        let Some(body_slot) = primitive_shared::equipment::slot_of(stack.block) else {
            return; // not a garment; the client should not have offered it
        };
        // **The layer is the garment's, like the slot**: a shirt goes under
        // whatever is on the chest and displaces only another shirt, so a
        // shirt can be changed under a cuirass without the cuirass coming
        // off -- realism's one concession here, because taking armour off
        // to change a shirt would be a chore and not a decision.
        let Some(at) = primitive_shared::equipment::position_of(stack.block) else {
            return;
        };
        // Room for what is coming off, checked *before* anything moves.
        // The slot being vacated counts, which is what makes swapping a
        // helmet for a helmet work in a completely full pack.
        let displaced = state.equipment.at(at);
        if let Some(coming_off) = displaced {
            let single = state.inventory.count_in(slot) == 1;
            let room = single || state.inventory.has_room_for(coming_off.block, 1);
            if !room {
                drop(state);
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NoRoomToTakeOff });
                return;
            }
        }
        // Out of the pack first, so the slot is free for the swap.
        let taken = state.inventory.take_slot(slot);
        let Some(taken) = taken else { return };
        // A garment stacks to one, so `take_slot` cannot have handed
        // back more -- but if a future block table says otherwise, the
        // remainder goes back rather than being eaten.
        if taken.count > 1 {
            state.inventory.add(taken.block, taken.count - 1);
        }
        let coming_off = state.equipment.wear(primitive_shared::inventory::Stack::worn(
            taken.block,
            1,
            taken.damage,
        ));
        // **The squares appear before the displaced piece looks for a
        // home.** Putting a rucksack on is the one equip that changes
        // how big the pack is, and doing it after the line below would
        // mean swapping one rucksack for another in a full pack fails
        // for want of a square that was about to exist.
        if body_slot == primitive_shared::equipment::Slot::Back {
            state.inventory.open_backpack();
        }
        if let Some(old) = coming_off {
            let left = state
                .inventory
                .put_in_slot(slot, old)
                .and_then(|rejected| {
                    // The freed slot was taken by something in between,
                    // which cannot happen under one lock -- belt and
                    // braces, and `add` cannot delete anything.
                    let over = state.inventory.add(rejected.block, rejected.count);
                    (over > 0).then_some(rejected.block)
                });
            debug_assert!(left.is_none(), "a displaced garment had nowhere to go");
        }
        state.inventory_dirty = true;
        state.equipment_dirty = true;
        Some(body_slot)
    };
    if let Some(slot) = changed {
        finish_equipment_change(ctx, handle, slot);
    }
}

/// Takes a piece off and puts it in the pack.
pub(crate) fn unequip_slot(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    slot: usize,
) {
    // A position (`equipment::position`): a slot's outer layer at its own
    // index, the clothing under it past `equipment::SLOTS`.
    let Some((body_slot, layer)) = primitive_shared::equipment::at_position(slot) else {
        return; // an index off the end of the body
    };
    let changed = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        // **Nothing at the layer asked for: the other layer of the same
        // place.** A square shows the outer layer, or the clothing when
        // nothing is over it, and a click on it asks for the outer one; a
        // click on its corner asks for the clothing. Either way the answer
        // is what the player sees there, and the client need not know
        // which layer it is drawing to ask for it.
        let other = match layer {
            primitive_shared::equipment::Layer::Over => {
                primitive_shared::equipment::position(body_slot, primitive_shared::equipment::Layer::Under)
            }
            primitive_shared::equipment::Layer::Under => body_slot.index(),
        };
        let slot = if state.equipment.at(slot).is_some() { slot } else { other };
        let Some(worn) = state.equipment.at(slot) else {
            return;
        };
        // **A rucksack with anything in it stays on.** The ten squares
        // it lends vanish the moment it comes off, and there is no good
        // answer to "where do the stacks in them go" -- see
        // `Inventory::close_backpack`, which argues the three bad ones.
        // Refused here, before anything moves, so the player gets a line
        // of text and a pack exactly as they left it.
        //
        // Asked against a *trial* copy rather than against the real one,
        // because `close_backpack` shortens the pack when it succeeds
        // and the piece still has to find a square afterwards.
        if body_slot == primitive_shared::equipment::Slot::Back {
            let mut trial = state.inventory.clone();
            if !trial.close_backpack() {
                drop(state);
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::EmptyRucksackFirst });
                return;
            }
            // ...and the square it lands in has to be one of the body's
            // own. `has_room_for` below counts the rucksack's ten as
            // room, which for every other garment is true and here is
            // the one case where it is not: they are about to stop
            // existing.
            if (0..primitive_shared::inventory::SLOTS)
                .all(|square| state.inventory.block_in(square).is_some())
            {
                drop(state);
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PackFull });
                return;
            }
        }
        // Same rule as above: nowhere to put it means nothing happens,
        // rather than a garment that stops existing.
        if !state.inventory.has_room_for(worn.block, 1) {
            drop(state);
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PackFull });
            return;
        }
        let Some(taken) = state.equipment.take_at(slot) else {
            return;
        };
        // Through `put_in_slot` into the first free square rather than
        // `add`, because `add` merges by block and a part-worn garment
        // must not merge with a fresh one -- the wear is on the stack.
        let mut placed = false;
        for square in 0..primitive_shared::inventory::SLOTS {
            if state.inventory.block_in(square).is_none() {
                state.inventory.put_in_slot(square, taken);
                placed = true;
                break;
            }
        }
        if !placed {
            // `has_room_for` said there was room, so this is
            // unreachable -- and if it ever is reached, the garment goes
            // back on rather than nowhere.
            state.equipment.wear(taken);
            return;
        }
        // **Last, and only once the rucksack itself has a square.** The
        // squares go away here rather than at the check above, because
        // between the two the piece has to be put somewhere and the
        // `!placed` arm puts it back on -- shortening the pack before
        // that would leave a player wearing a rucksack whose squares
        // were gone.
        if body_slot == primitive_shared::equipment::Slot::Back {
            let closed = state.inventory.close_backpack();
            debug_assert!(closed, "a rucksack that was empty a moment ago is not");
        }
        state.inventory_dirty = true;
        state.equipment_dirty = true;
        true
    };
    if changed {
        finish_equipment_change(ctx, handle, body_slot);
    }
}

// ---- what a jug carries when it is not carrying water ----
//
// Two gestures, and they are each other's inverse: pour a stack of dry
// goods into an empty jug, and tip the jug back out into the pack.
// What is in the jug lives in the slot's `damage` field -- see
// `inventory::jug_contents`, which is also where the encoding and the
// two designs it beat are written down.
//
// **Both of them are re-decided here from the server's own copy of the
// pack**, exactly as `equip_from_slot` is. The client offers the
// gesture, which means the client has already asked all three
// questions; asking them again costs two table lookups and is the
// difference between a rule and a suggestion. A client that skipped
// them would otherwise pour meat into a jug and stop its rot clock (see
// `types::pours` for why that is the one thing this must not allow).

/// Pours everything in `from` that will fit into the jug in `jug`.
///
/// Nothing is destroyed on any path out of this: what does not fit
/// stays in the slot it came from, so a half-filled jug and a
/// part-spent stack is the honest result of pouring twenty units into
/// a sixteen-unit jug.
pub(crate) fn pour_into_jug(handle: &Arc<players::PlayerHandle>, from: usize, jug: usize) {
    let poured = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        // Pouring a slot into itself is not a gesture; it is also the
        // one index pair that would read the source after the jug had
        // already been rewritten.
        if from == jug {
            return;
        }
        let slots = state.inventory.slots();
        let (Some(source), Some(vessel)) = (
            slots.get(from).copied().flatten(),
            slots.get(jug).copied().flatten(),
        ) else {
            return;
        };
        if !primitive_shared::types::pours(source.block) {
            return;
        }
        if primitive_shared::types::block_kind(vessel.block)
            != primitive_shared::types::BLOCK_JUG
        {
            return;
        }
        // Empty, or already holding the same goods -- topping a jug up
        // is the commonest second pour and refusing it would mean
        // tipping it out first. A jug holding *something else* is
        // refused rather than swapped: one number describes one kind of
        // contents, and quietly replacing them is quietly deleting them.
        // The rule itself is `inventory::jug_room`, which a jug set down
        // on a shelf is asked by too -- one answer to "may this go in",
        // wherever the jug is.
        let already = primitive_shared::inventory::jug_contents(&vessel);
        let room = primitive_shared::inventory::jug_room(already, source.block);
        let moved = room.min(source.count);
        if moved == 0 {
            return;
        }
        let now = already.map_or(0, |(_, count)| count) + moved;
        let filled = primitive_shared::inventory::filled_jug(source.block, now);
        // Out of the source first and then straight in, under one lock:
        // there is no moment here where the goods are in neither slot
        // that anything else could observe.
        state.inventory.take_from(from, moved);
        // **Emptied and refilled rather than merged into.**
        // `put_in_slot` on a slot that already holds a jug takes the
        // "same block" arm, and that arm keeps the target's own
        // `damage` and moves nothing -- with a stack limit of one there
        // is no room, so the new contents would be silently dropped.
        // Taking the slot first makes it the empty arm, which writes
        // the whole stack including its `damage`.
        state.inventory.take_slot(jug);
        let rejected = state.inventory.put_in_slot(jug, filled);
        debug_assert!(rejected.is_none(), "a filled jug did not fit its own slot");
        state.inventory_dirty = true;
        true
    };
    if poured {
        send_inventory(handle);
        // The jug is heavier by exactly what went into it. See
        // `Stack::weight`, which is what makes that true.
        refresh_carried_weight(handle);
    }
}

/// Takes what is in the jug in `jug` out into the pack slot `to` -- all of
/// it, or half.
///
/// **The gesture opening a jug needed.** `empty_jug` tips everything into
/// wherever there is room, which is a shift-click; a player looking into a
/// jug of seeds and dragging a handful onto the square beside the hoe
/// wants them *there*, and some of them. What will not fit in `to` stays in
/// the jug.
///
/// `to` must be empty or already hold the same goods. Anything else would
/// be a swap with the inside of a jug, which is two pours at once and the
/// second one unchecked -- an axe swapped into a jug is exactly the vessel
/// inside a vessel `inventory::jug_room` exists to refuse.
///
/// One lock, the slot filled and the jug rewritten together, so there is
/// no moment in which the goods are in both places or in neither.
pub(crate) fn take_from_jug(
    handle: &Arc<players::PlayerHandle>,
    jug: usize,
    to: usize,
    portion: primitive_shared::inventory::Portion,
) {
    use primitive_shared::inventory::{filled_jug, jug_contents, Stack, SLOTS};
    let taken = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() || jug == to || to >= SLOTS {
            return;
        }
        let Some(vessel) = state.inventory.slots().get(jug).copied().flatten() else {
            return;
        };
        let Some((goods, count)) = jug_contents(&vessel) else {
            return; // not a jug, or an empty one
        };
        match state.inventory.slots()[to] {
            None => {}
            Some(there) if there.block == goods => {}
            Some(_) => return,
        }
        // Rounded up, the rule every other half gesture follows: half of
        // one seed is the seed. A said number is never more than is in the
        // jug. Both are `Portion::of`.
        let wanted = portion.of(count);
        if wanted == 0 {
            return;
        }
        let left = state.inventory.put_in_slot(to, Stack::new(goods, wanted));
        let moved = wanted - left.map_or(0, |left| left.count);
        if moved == 0 {
            return;
        }
        // Emptied and refilled rather than merged into, for the reason
        // `pour_into_jug` gives: a stack limit of one leaves no room to
        // merge a new `damage` into.
        state.inventory.take_slot(jug);
        let rejected = state.inventory.put_in_slot(jug, filled_jug(goods, count - moved));
        debug_assert!(rejected.is_none(), "a jug did not fit back into its own slot");
        state.inventory_dirty = true;
        true
    };
    if taken {
        // No weight to refresh: the grain moved from a jug in the pack to
        // a square of the same pack, and weighs what it weighed.
        send_inventory(handle);
    }
}

/// Tips a jug out into the pack.
///
/// What will not fit stays in the jug. The alternative -- refusing the
/// whole gesture unless every unit fits -- reads as a jug that cannot
/// be emptied at all when a player most needs the thing in it, and the
/// alternative to *that* is goods on the floor of a screen with no
/// floor.
pub(crate) fn empty_jug(handle: &Arc<players::PlayerHandle>, slot: usize) {
    let tipped = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        let Some(vessel) = state.inventory.slots().get(slot).copied().flatten() else {
            return;
        };
        let Some((block, count)) = primitive_shared::inventory::jug_contents(&vessel) else {
            return; // not a jug, or an empty one
        };
        // The jug is emptied *first*, and then the goods are offered to
        // the pack. Doing it the other way round means `add` can find
        // room, and then the jug has to be emptied by a second step
        // that has no way of failing but is a second step all the same;
        // this way there is exactly one moment where the goods exist
        // twice and it is inside the same lock as the moment they do
        // not. Whatever `add` hands back goes straight back in below,
        // so no path leaves the pack holding less than it started with.
        state.inventory.take_slot(slot);
        state.inventory.put_in_slot(
            slot,
            primitive_shared::inventory::Stack::new(vessel.block, 1),
        );
        let left = state.inventory.add(block, count);
        if left > 0 {
            // Whatever had nowhere to go goes back in the jug rather
            // than nowhere at all.
            state.inventory.take_slot(slot);
            state
                .inventory
                .put_in_slot(slot, primitive_shared::inventory::filled_jug(block, left));
        }
        state.inventory_dirty = true;
        left < count
    };
    if tipped {
        send_inventory(handle);
        refresh_carried_weight(handle);
    }
}

/// Everything a change of clothes has to update, in one place.
///
/// Three things follow from what a player is wearing: what they are
/// carrying, what they are told they have on, and how heavy they are.
///
/// Two things deliberately need nothing here. **Warmth** is recomputed
/// by the tick loop from the worn set every time, so there is no cached
/// insulation to invalidate. **Speed** is the client's: it reads the
/// same `equipment::Worn::mobility` off the same `EquipmentState` this
/// sends, and the anti-cheat needs no telling because armour can only
/// ever make a player *slower* -- its speed check is an upper bound, and
/// a bound nobody is trying to reach is a bound that stays correct.
///
/// `block` is what is on that part of the body now, or zero for bare --
/// which is what `Event::EquipmentChanged` carries, and is the one thing
/// a mod cannot work out for itself from the fact that something moved.
pub(crate) fn finish_equipment_change(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    slot: primitive_shared::equipment::Slot,
) {
    send_inventory(handle);
    send_equipment(handle);
    refresh_carried_weight(handle);
    let now = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.equipment.in_slot(slot).map(|stack| stack.block)
    };
    equipment_changed(ctx, handle.id, now.unwrap_or(0), slot);
}

/// Pushes the worn set to its owner, if it has changed.
pub(crate) fn send_equipment(handle: &Arc<players::PlayerHandle>) {
    let equipment = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if !state.equipment_dirty {
            return;
        }
        state.equipment_dirty = false;
        state.equipment.clone()
    };
    // Owed again if the queue refused it, for the pack's reason
    // (`send_inventory`): a coat drawn on that the server took off.
    if !handle.send(ServerMessage::EquipmentState { equipment }) {
        handle.state.lock().unwrap_or_else(|e| e.into_inner()).equipment_dirty = true;
    }
}

/// Pouring dry goods into a jug and tipping them back out, and the one
/// rule both halves obey: **nothing ever ceases to exist.**
#[cfg(test)]
#[path = "jug_tests.rs"]
mod jug_tests;

/// Wear travels with the object, wherever the object goes.
#[cfg(test)]
#[path = "wear_tests.rs"]
mod wear_tests;
