//! What a hand does to the world: the right click (`use_block`) and
//! everything it can turn into -- drinking, filling a jug, eating,
//! picking fruit, tapping a trunk, working a barrel, setting a thing
//! down and taking it back up, picking up what lies on the ground and
//! gathering a harvest into the pack.
//!
//! They share one module because they share one question, asked in one
//! order: what is in the hand, what is in the cell, and which of the two
//! decides. A gesture split from that order is a gesture that answers
//! it differently from the one beside it.

use crate::*;

/// Whether the head of a player standing at `feet` is under water.
///
/// **Extracted so there is one answer to it.** The tick loop asks this
/// to run the breath clock and `PlayersApi::is_submerged` asks it for a
/// mod, and two copies of the rule would be two copies of the twelve per
/// cent at the top of a full cell that is water and does not look like
/// it -- which is the part that took a player drowning on the sea floor
/// to find. See `fluid::covers_with_above`.
pub(crate) fn head_under_water(ctx: &Arc<Context>, feet: (f64, f64, f64)) -> bool {
    head_under_water_at(ctx, feet, primitive_shared::geometry::EYE_HEIGHT)
}

/// `head_under_water` for a head `eye_height` over the feet: a crawling
/// body's is `downed::CRAWL_EYE`, and asking at a standing one is how a
/// downed player lay in shallow water without drowning.
///
/// **The feet in `f64`**, as they are kept: the cell the eye is in is a
/// floor of the position, and an `f32` a few million blocks out -- the far
/// side of an Earth-sized planet -- rounds to the next column as often as
/// not, which is a player drowning in the air beside a pool or breathing
/// under it.
pub(crate) fn head_under_water_at(ctx: &Arc<Context>, feet: (f64, f64, f64), eye_height: f32) -> bool {
    let eye = (feet.0, feet.1 + f64::from(eye_height), feet.2);
    let cell = (
        eye.0.floor() as i32,
        eye.1.floor() as i32,
        eye.2.floor() as i32,
    );
    // **Through the water a cell holds** (`World::wet_block`): a head in a
    // flooded torch's cell is under the flood, not in a pocket of air the
    // torch kept.
    ctx.world
        .wet_block(cell.0, cell.1, cell.2)
        .is_some_and(|block| {
            let above = ctx
                .world
                .wet_block(cell.0, cell.1 + 1, cell.2)
                .unwrap_or(primitive_shared::types::BLOCK_AIR);
            primitive_shared::fluid::covers_with_above(block, above, (eye.1 - eye.1.floor()) as f32)
        })
}

/// Is the water past the waist of a body standing at `feet`?
///
/// **The line the client's own physics swims at** (`physics::SWIM_DEPTH`,
/// half a body): past it there is more water than legs and a player swims
/// rather than walks, and a figure drawn by a different rule would be a
/// swimmer everybody else sees wading, or a wader they see swimming. Asked
/// at one point, the middle of the body, with the cell over it for the
/// twelve per cent at the top of a full cell (`head_under_water`).
pub(crate) fn waist_in_water(ctx: &Arc<Context>, feet: (f64, f64, f64)) -> bool {
    let waist = feet.1 + f64::from(primitive_shared::geometry::PLAYER_HEIGHT * 0.5);
    let cell = (feet.0.floor() as i32, waist.floor() as i32, feet.2.floor() as i32);
    ctx.world.wet_block(cell.0, cell.1, cell.2).is_some_and(|block| {
        let above = ctx
            .world
            .wet_block(cell.0, cell.1 + 1, cell.2)
            .unwrap_or(primitive_shared::types::BLOCK_AIR);
        primitive_shared::fluid::covers_with_above(block, above, (waist - waist.floor()) as f32)
    })
}

/// Moves the selected hotbar slot, and says so.
///
/// The client's own key press and `PlayersApi::set_selected_slot` come
/// through here together, so a mod watching `HeldSlotChanged` hears its
/// own change as well as the player's -- an event that fired for one and
/// not the other would be an event a mod could not trust.
pub(crate) fn select_slot(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    slot: usize,
) {
    let slot = slot.min(primitive_shared::inventory::HOTBAR_SLOTS - 1);
    let (changed, block) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let changed = state.selected_slot != slot;
        state.selected_slot = slot;
        (changed, state.inventory.block_in(slot))
    };
    if changed {
        held_slot_changed(ctx, handle.id, slot, block);
    }
}

/// Empties a full jug into the player.
///
/// The empty jug comes back, which is the whole reason a jug is worth
/// making: a mouthful from a river is a mouthful, and a jug is a
/// mouthful you can carry and then keep. Nothing is spent unless the
/// drink actually did something -- a jug emptied at full hydration is an
/// item destroyed, which is the same class of bug as a craft that
/// consumes its ingredients and produces nothing.
pub(crate) fn drink_from_slot(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    slot: usize,
    becomes_empty: primitive_shared::types::BlockId,
) {
    let drank = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        // Room for the empty one, **before the water is credited**. A
        // pack with no room keeps the full jug rather than losing it --
        // the player is thirsty, not robbed.
        //
        // This used to run *after* `drink`, and the order was the whole
        // bug: `drink` is not a question, it fills the meter. So a
        // player whose pack was full drank the jug, kept the jug, and
        // could click it again -- an unlimited water supply, available
        // exactly when a player is most likely to be carrying a full
        // pack. A slot holding one jug is always fine, because emptying
        // it frees the slot the empty one goes back into.
        let single = state.inventory.count_in(slot) == 1;
        if !single && !state.inventory.has_room_for(becomes_empty, 1) {
            return;
        }
        // **What the jug was filled from**, which it has carried in its
        // own id since it was dipped (see `types::vessel_water`). A jug
        // of pond water is still pond water a week later and in
        // somebody else's chest.
        let kind = primitive_shared::types::vessel_water(
            state.inventory.block_in(slot).unwrap_or(becomes_empty),
        );
        if !state
            .vitals
            .drink_water(kind, primitive_shared::body::JUG_HYDRATION)
        {
            return;
        }
        state.inventory.take_from(slot, 1);
        let left = state.inventory.add(becomes_empty, 1);
        debug_assert_eq!(left, 0, "an emptied jug had nowhere to go");
        state.inventory_dirty = true;
        state.gesture.made(primitive_shared::protocol::Action::Drink);
        true
    };
    if drank {
        send_inventory(handle);
        send_body(handle);
        // Two litres less to carry.
        refresh_carried_weight(handle);
        fire_plugin_hook(
            ctx,
            "on_drink",
            vec![plugins::Value::Int(handle.id as i64)],
            None,
        );
    }
}

/// A right click on a block that was neither a placement nor a chest.
///
/// Fire, water, the hoe, and the knife: strike a spark into a laid
/// hearth, drink from or fill a jug at a river, till turf, and take a
/// cut off a carcass. What happens is decided entirely here, from the
/// block and from what the server believes is in the player's hand --
/// the message carries neither, because a client that could name the
/// *effect* could light a fire with an empty hand, or skin a deer with
/// one.
pub(crate) fn use_block(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
) {
    use primitive_shared::types::{is_burning, is_hearth, lights_into};

    let (feet, held, _slot, dead) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        (
            state.position,
            state.inventory.block_in(state.selected_slot),
            state.selected_slot,
            state.vitals.is_dead(),
        )
    };
    if dead {
        return;
    }
    // A hand's reach to a block (`combat::block_within_reach`), the one
    // the client's crosshair offers. It used to be a punch's reach with a
    // punch's margin, which was the same number while a punch reached
    // four and a half; with the punch brought down to three it would have
    // refused the chest the crosshair had just lit. A spear in the hand
    // still does not open a chest from further off: reaching a lever is an
    // arm, not a weapon.
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    if !primitive_shared::combat::block_within_reach(
        (feet.0, feet.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT), feet.2),
        primitive_shared::geometry::wide(centre),
    ) {
        // A door the client has already swung on its own screen is put back
        // the way it really hangs (`swing_door`): refused in silence, the
        // player's door would stay open for them and shut for everyone else.
        unswing_door(ctx, handle, at);
        return;
    }

    let Some(block) = ctx.world.cached_block(at.0, at.1, at.2) else {
        return; // a cell nobody has loaded
    };

    // **An unlit torch at any fire takes the flame from it**, first and
    // whatever the fire is: a hearth, a kiln, a pit kiln or a log pile
    // burning, a burning wall, a standing torch alight
    // (`types::lights_a_torch`). It used to be two branches further down,
    // one for hearths and one for standing torches, and a torch held to a
    // burning house or a firing pit kiln did nothing -- or, at a kiln, fed
    // the kiln. A torch is lit *from* a fire rather than struck: the wad is
    // dry grass, which takes from a flame far more readily than from a
    // spark. Nothing is spent but the wad's forty-five seconds.
    if held.is_some_and(|held| primitive_shared::types::block_kind(held) == primitive_shared::types::BLOCK_TORCH)
        && primitive_shared::types::lights_a_torch(block)
    {
        // A wet wad does not take the flame (`wet`), and says so rather
        // than falling through to feeding the fire with the torch.
        if held.is_some_and(primitive_shared::wet::will_not_light) {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::TorchWet });
            return;
        }
        let (slot, lit) = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let slot = state.selected_slot;
            let lit = state.inventory.light_torch(slot, primitive_shared::types::BLOCK_TORCH_LIT);
            // The pack changed, so the owner hears it (`send_inventory`):
            // unmarked, the torch lit here stayed unlit in the hand on the
            // player's own screen until something else changed the pack.
            state.inventory_dirty |= lit;
            (slot, lit)
        };
        if lit {
            held_slot_changed(ctx, handle.id, slot, Some(primitive_shared::types::BLOCK_TORCH_LIT));
            crate::send_inventory(handle);
        }
        return;
    }

    // ---- the gestures that need nothing in hand ----
    //
    // **These come before the empty-hand guard, and that ordering is the
    // whole of a bug this had.** Everything below the guard needs a
    // *tool*: a hoe to till with, a striker to light a fire with, a jug
    // to fill. Taking leather off a rack and drinking from a river need
    // neither, and a player doing either would naturally have empty
    // hands -- so a guard placed before them meant the answer to "take
    // the leather off" was silence unless you happened to be holding
    // something.

    // **A door swings**, whatever is in the hand: a player carrying boards
    // home opens the door with them in their arms, and a door that wanted an
    // empty hand would be a door that wanted the pack rearranged first. See
    // `swing_door`.
    if primitive_shared::types::is_door(block) {
        if !swing_door(ctx, at, block) {
            unswing_door(ctx, handle, at);
        }
        return;
    }

    // **Not from the ground.** A downed body can drink from the river and
    // strike a spark into the hearth beside it -- those are what the crawl
    // is for -- but it cannot climb into a bed or onto a chair, and letting
    // it would put a body with a clock on it into the one posture that
    // passes the night.
    if (primitive_shared::body::Rest::of(block).is_some() || primitive_shared::types::is_seat(block)) && {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.vitals.is_downed()
    } {
        return;
    }

    // **Lying down**, which needs nothing in hand and belongs up here
    // with the other empty-handed gestures for exactly that reason.
    if let Some(rest) = primitive_shared::body::Rest::of(block) {
        lie_down(ctx, handle, at, rest);
        return;
    }

    // ...and sitting, which is the same gesture at a smaller piece of
    // furniture and is deliberately *not* the same mechanic. Sitting
    // does not pass time and does not lock the player: it is a slow
    // trickle off the tiredness meter while they stay put, which is
    // what somebody at a fire between jobs is doing. See
    // `body::sitting_recovery`. A stool or a chair (`types::is_seat`).
    if primitive_shared::types::is_seat(block) {
        sit_down(ctx, handle, at, block);
        return;
    }

    // **A fish trap with fish in it**, emptied into the pack with whatever
    // is in the hand -- a player coming back to a trap is carrying the day's
    // things, and a trap that wanted an empty hand would be a trap that
    // wanted the pack rearranged first. An empty one says so. See
    // `empty_trap`.
    if primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_FISH_TRAP {
        empty_trap(ctx, handle, at, block);
        return;
    }
    // **A snare with a hare in it, or one a fox has robbed**, whatever is in
    // the hand, on the trap's argument: see `tend_snare`.
    if primitive_shared::snare::is_snare(block) {
        tend_snare(ctx, handle, at, block);
        return;
    }
    // **A mortar**: a handful in, a stroke of the pestle with the empty hand
    // that holds it, or the paste out (`use_mortar`). Up here with the other
    // gestures an empty hand makes, for the reason the rack's leather is.
    if primitive_shared::mortar::is_mortar(block) {
        use_mortar(ctx, handle, at, block, held);
        return;
    }
    // **A churn**, the mortar's arrangement: milk in from a bowl or a jug,
    // a stroke of the dasher with the empty hand, the butter lifted out
    // (`use_churn`).
    if primitive_shared::churn::is_churn(block) {
        use_churn(ctx, handle, at, block, held);
        return;
    }
    // **A spit**, the same arrangement: a piece on, a quarter turn, the
    // piece off (`use_spit`).
    if primitive_shared::spit::is_spit(block) {
        use_spit(ctx, handle, at, block, held);
        return;
    }
    // **A salt pan**, filled from a jug of the sea or scraped: `tend_pan`.
    if primitive_shared::saltpan::is_pan(block) {
        tend_pan(ctx, handle, at, block);
        return;
    }

    // **A thing set down is taken back**, with whatever is in the hand: the
    // hand that laid a knife on a stone is usually holding the next thing.
    if primitive_shared::types::is_set_down(block) {
        pick_up_set_down(ctx, handle, at);
        return;
    }

    // **Feed into a pot** -- ash, a handful of leaves, withered stalks --
    // aimed at the pot or at what grows in it (`logic::garden::feed_pot`).
    // Before the picking below: a hand holding ash out to a berry bush in a
    // pot is feeding it, and it used to pick the berries. Before the field's
    // ash as well, which asks only about tilled earth and says nothing to a
    // pot.
    if logic::garden::feed_pot(ctx, handle, at, block, held) {
        return;
    }

    // **Apples, picked off the tree by hand.** Up here with the other
    // gestures that need nothing in hand, because an empty hand is exactly
    // what somebody reaching into a tree has.
    // ...and **moss, scraped off a stone or a trunk by an empty hand**
    // (`ground::scraped`): the same take into the pack, what is left the bare
    // block. An empty hand only, so a mossy log still strips under an axe.
    if primitive_shared::types::picks_by_hand(block) || (held.is_none() && primitive_shared::ground::is_mossy(block)) {
        pick_by_hand(ctx, handle, at, block, held);
        return;
    }

    // **A palm, shaken by its trunk**, with the empty hand that shakes a
    // tree. The coconuts hang a trunk's height up, and climbing to pick
    // them is one way; this is the other, and what it costs is where the
    // nut lands -- on the ground under the crown, where it rolls, and on a
    // beach that is sometimes the sea.
    if held.is_none()
        && primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_PALM_TRUNK
    {
        shake_palm(ctx, at);
        return;
    }

    // **A barrel**: pour the full jug in hand into it, dip the empty one,
    // or drink from it with nothing in hand. Not water to the world -- the
    // ray stops at its staves -- so it is asked about by name rather than
    // falling into the river below, and it comes before the tool guard
    // because a bare hand is one of the three.
    if primitive_shared::types::is_barrel(block) {
        use_barrel(ctx, handle, at, block, held);
        return;
    }

    // **A raft, launched.** Before the water's own gestures, because a raft
    // in the hand at a lake is not a thirsty player: it is what they carried
    // there. See `rafts::launch`.
    if primitive_shared::types::is_liquid(block)
        && held.is_some_and(|held| {
            primitive_shared::types::block_kind(held) == primitive_shared::types::BLOCK_RAFT
        })
    {
        rafts::launch(ctx, handle, at);
        return;
    }

    // **A rod at the water is not a use at all any more**, and this branch
    // stays to say so: the throw is held and let go
    // (`ClientMessage::CastLine`), so a plain use with a rod in hand must
    // fall through to nothing rather than on to the water's own gestures.
    // Without this, a player holding a rod at a lake would drink from it,
    // which is what happened the first time the cast moved off `UseBlock`.
    if primitive_shared::types::is_liquid(block)
        && held.is_some_and(|held| {
            primitive_shared::types::block_kind(held) == primitive_shared::types::BLOCK_FISHING_ROD
        })
    {
        return;
    }

    // Water: fill a jug if there is one in hand, and drink from it if
    // there is not.
    if primitive_shared::types::is_liquid(block) {
        // **What kind of water this is** -- see `water_kind`. It decides
        // what the mouthful is worth and what it costs afterwards, and
        // a jug carries the answer away with it.
        //
        // **A cave lake is clean to drink, and only to drink.** Water that
        // came down through the rock is what a well taps, and that is the
        // reason to carry a jug down to one (`worldgen::cave_water`). It is
        // decided here rather than in `water_kind`, because the rod and the
        // trap ask that too, and a pool no light reaches that bit at a
        // river's rate would be the best fishing in the world.
        let kind = match water_kind(ctx, at, block) {
            primitive_shared::body::Water::Standing if ctx.world.cave_water_at(at.0, at.1, at.2) => {
                primitive_shared::body::Water::Fresh
            }
            kind => kind,
        };
        if held.and_then(primitive_shared::types::filled_vessel).is_some() {
            fill_vessel(ctx, handle, primitive_shared::types::jug_of(kind));
            return;
        }
        // A mouthful, straight from the river. Less than a jug (see
        // `body::DRINK_HYDRATION`), which is what keeps a jug worth
        // making for somebody standing at a lake.
        let drank = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let drank = state
                .vitals
                .drink_water(kind, primitive_shared::body::DRINK_HYDRATION);
            if drank {
                state.gesture.made(primitive_shared::protocol::Action::Drink);
            }
            drank
        };
        if drank {
            send_body(handle);
            warn_about_water(handle, kind);
        }
        return;
    }

    // **A carcass.** Before the empty-hand guard on purpose, and for
    // the opposite reason to the two gestures above: a bare hand on a
    // carcass does nothing, and the player has to be *told* that,
    // because a heap that ignores a click reads as a heap that cannot
    // be used. The decision -- knife, wrong tool, no tool -- is in the
    // shared crate; see `animals::butcher`.
    //
    // **On a butcher's table, and with how good a blade** (`butchery`): the
    // table under the carcass and the make of the knife in hand are what the
    // cut is told beyond the carcass and the kind of thing held
    // (`animals::Cutting`).
    let cutting = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let quality = state
            .inventory
            .slots()
            .get(state.selected_slot)
            .copied()
            .flatten()
            .map(|stack| stack.quality())
            .unwrap_or_default();
        let table = ctx.world.cached_block(at.0, at.1 - 1, at.2).filter(|&b| primitive_shared::butchery::is_table(b));
        primitive_shared::animals::Cutting { quality, table }
    };
    if let Some(outcome) = primitive_shared::animals::butcher_with(block, held, cutting) {
        butcher_carcass(ctx, handle, at, block, outcome, cutting.table.map(|table| ((at.0, at.1 - 1, at.2), table)));
        return;
    }
    // **A jug of water over a bloodied butcher's table washes it**
    // (`logic::butchery::wash_table`). A clean table and a jug is a drink,
    // which the client never sends here.
    if primitive_shared::butchery::is_table(block) && logic::butchery::wash_table(ctx, handle, at, block, held) {
        return;
    }
    // ...and a dead player's body, with a knife. The same doing as a
    // carcass -- the cut at the butcher's feet, the knife worn -- and the
    // body's things stay where they are: its last cut leaves the bones,
    // which are the same container. See `animals::cut_body`.
    if primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_CORPSE
        && held.is_some_and(primitive_shared::types::is_knife)
    {
        if let Some(outcome) = primitive_shared::animals::cut_body(block, held) {
            butcher_carcass(ctx, handle, at, block, outcome, None);
        }
        return;
    }

    // **Fires in the ground: a pit kiln or a log pile.** Before the tool
    // guard, because two of their gestures are empty-handed -- taking a pot
    // back out, asking how long is left -- and everything they do is
    // decided in `logic::pits`, which answers what left the hand and what
    // the player is told.
    if primitive_shared::pit::is_pit_kiln(block) || primitive_shared::pit::is_log_pile(block) {
        pit_gesture(ctx, handle, held, |pits, held| {
            if primitive_shared::pit::is_pit_kiln(block) {
                pits.use_kiln(&*ctx.world, at, held)
            } else {
                pits.use_pile(&*ctx.world, at, held)
            }
        });
        return;
    }
    // ...and pottery held at the floor of an empty pit, which starts one:
    // «Кладутся в низ предметы для обжога». The cell used is the floor the
    // player is looking at, and the pit is the air over it.
    if held.is_some_and(primitive_shared::pit::is_raw_pottery)
        && primitive_shared::pit::takes_pottery_above(|x, y, z| ctx.world.cached_block(x, y, z), at)
    {
        pit_gesture(ctx, handle, held, |pits, held| pits.use_kiln(&*ctx.world, (at.0, at.1 + 1, at.2), held));
        return;
    }

    // Everything past here is a gesture with a tool in it.
    let Some(held) = held else { return };

    // **Tapping a trunk for resin, back.** It went with the glue, on the
    // argument that a gesture whose yield no recipe wants teaches a dead
    // end; the standing torch wants it now. See `tap_trunk`.
    if primitive_shared::types::is_knife(held) {
        if let Some(outcome) = tap_trunk(ctx, handle, at, block) {
            if let Err(said) = outcome {
                handle.send(ServerMessage::Notice { what: said });
            }
            return;
        }
    }

    // **A lump of resin at a standing torch that has burnt out** lights it
    // again where it stands: the wad is what burns, and the pole is fine.
    // Either cell of the torch, because a player aims at the pole as often
    // as at the knot a head higher.
    if primitive_shared::types::block_kind(held) == primitive_shared::types::BLOCK_RESIN
        && primitive_shared::wildfire::is_standing_torch(block)
    {
        let top = if primitive_shared::wildfire::is_standing_torch_top(block) { at } else { (at.0, at.1 + 1, at.2) };
        let lit = ctx
            .wildfire
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .rewad_torch(&*ctx.world, top);
        if lit {
            spend_held(ctx, handle);
            ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
            notify_mechanics(ctx, top.0, top.1, top.2);
            broadcast_block(ctx, top, primitive_shared::types::BLOCK_STANDING_TORCH_LIT);
        }
        return;
    }

    // A harvested patch can be transplanted onto bare stone. Reuse the
    // worldgen bit so scraping and persistence work identically.
    if primitive_shared::types::block_kind(held) == primitive_shared::types::BLOCK_MOSS && !primitive_shared::wood::is_log(block) {
        let grown = primitive_shared::ground::with_moss(block);
        if grown != block && ctx.world.set_block(at.0, at.1, at.2, grown) {
            spend_held(ctx, handle);
            ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
            notify_mechanics(ctx, at.0, at.1, at.2);
            broadcast_block(ctx, at, grown);
        }
        return;
    }

    // **Ash dug into a field.** See `wildfire::ASH_DRESSING_FACTOR` for why
    // this is what ash is for.
    if primitive_shared::types::block_kind(held) == primitive_shared::types::BLOCK_ASH {
        if let Some(field) = primitive_shared::wildfire::dressed(block) {
            if ctx.world.set_block(at.0, at.1, at.2, field) {
                spend_held(ctx, handle);
                ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
                notify_mechanics(ctx, at.0, at.1, at.2);
                broadcast_block(ctx, at, field);
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::AshDugIn });
            }
            return;
        }
        if primitive_shared::wildfire::is_dressed(block) {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::FurrowHasAsh });
            return;
        }
    }

    // **The peg.** Driven into boards, and only into boards: what it
    // fastens is a joint (see `types::pegged_form`). A pegged board
    // holds itself up whatever it spans and ends the span its
    // neighbours are measured across, which is the whole answer to a
    // roof that will otherwise come down -- see
    // `falling::Looseness::Built`.
    //
    // Before the hoe, because both are implements and the hoe's own
    // test is about the ground: a peg held over a meadow tilled it for
    // exactly as long as `is_implement` was the only question asked.
    if primitive_shared::types::block_kind(held) == primitive_shared::types::BLOCK_PEG {
        let Some(fastened) = primitive_shared::types::pegged_form(block) else {
            return;
        };
        if !ctx.world.set_block(at.0, at.1, at.2, fastened) {
            return;
        }
        let (slot, left) = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let slot = state.selected_slot;
            state.inventory.take_from(slot, 1);
            (slot, state.inventory.block_in(slot))
        };
        held_slot_changed(ctx, handle.id, slot, left);
        send_inventory(handle);
        refresh_carried_weight(handle);
        ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
        notify_mechanics(ctx, at.0, at.1, at.2);
        broadcast_block(ctx, at, fastened);
        return;
    }

    // What a hoe makes a field of is the ground's question (`ground::tills`):
    // turf, bare earth, the savanna's dry ground and turf, and the fertile
    // soils -- the steppe's black earth, not the taiga's podzol.
    if primitive_shared::types::is_hoe(held) && primitive_shared::ground::tills(block)
    {
        // Room to grow. Tilling under a floor gives a field that can
        // never be planted, which reads as the hoe not working.
        let above = ctx.world.cached_block(at.0, at.1 + 1, at.2);
        if !above.is_some_and(primitive_shared::types::is_air) {
            return;
        }
        if !ctx
            .world
            .set_block(at.0, at.1, at.2, primitive_shared::types::BLOCK_FARMLAND)
        {
            return;
        }
        ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
        notify_mechanics(ctx, at.0, at.1, at.2);
        broadcast_block(ctx, at, primitive_shared::types::BLOCK_FARMLAND);
        // **The soil says what it is when it is turned, and only
        // then.** Fertility decides how fast a crop grows here (see
        // `worldgen::Fertility`), and a mechanic a player cannot
        // perceive is a mechanic that does not exist -- but a permanent
        // readout would be another number on the screen. The moment a
        // spadeful of earth is turned over is exactly when a farmer
        // learns this, so it is said once, in the place they are
        // looking, and never again.
        //
        // Only the two ends of the soil are named; ordinary ground says
        // nothing about itself, because most of the world is ordinary.
        //
        // ...and whether the earth is wet, which is the other half of what
        // a farmer learns with a spade in their hand. A field with no water
        // within `growth::WATER_REACH` grows two and a half times slower
        // (`growth::DRY_FIELD_FACTOR`), and a player who cannot see that
        // happening would put every field in the wrong place.
        //
        // **Said when the news changes, not every spadeful.** The soil was
        // the only thing said, and only at its two ends, because a line
        // that appears every time is a line nobody reads. Water is worth
        // saying either way, which put a line under every cell: a
        // nine-by-nine field was eighty-one lines of chat. So the same
        // news to the same player within `FIELD_NOTE_REPEAT_SECS` is not
        // repeated. The next cell of the same field says nothing; a
        // different field, or the same one once the channel reaches it,
        // does.
        let note = field_note(
            ctx.world.fertility_at(at.0, at.2),
            logic::growth::watered(&*ctx.world, at.0, at.1, at.2),
        );
        let news = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let news = match state.field_note {
                Some((said, when)) => {
                    said != note || when.elapsed().as_secs_f32() > FIELD_NOTE_REPEAT_SECS
                }
                None => true,
            };
            if news {
                state.field_note = Some((note, Instant::now()));
            }
            news
        };
        // To the log, where it always went, and in the player's words.
        if news {
            handle.send(ServerMessage::Said { said: note.into(), to_log: true });
        }
        return;
    }

    // **A firepit, struck where it lies.** Flint at the ground with three
    // sticks and a log lying on it -- see `strike_firepit`. Before the
    // hearth guard, because the ground is not a hearth yet.
    if !is_hearth(block) && primitive_shared::types::block_kind(held) == fire::STRIKER {
        strike_firepit(ctx, handle, at);
        return;
    }

    if !is_hearth(block) {
        return;
    }

    // **Feeding by hand is gone.** A hearth has a fuel slot now (see
    // `primitive_shared::hearth`), and a gesture that put a log into a
    // fire without opening it would be a second way to do one thing --
    // with its own rules about what counts as fuel, its own cap, and its
    // own message when the cap is reached. What is left of the right
    // click is lighting, which is the one thing that is *not* about the
    // inside of the fire.
    if is_burning(block) {
        return;
    }

    // Lighting. A nodule of flint struck against the ring of stones --
    // see `fire::STRIKER` for why it is the nodule rather than a flake
    // or a finished knife.
    if primitive_shared::types::block_kind(held) != fire::STRIKER {
        return;
    }
    // **Wet fuel in the slot does not catch** (`wet`). The strike is refused
    // before the flint is spent, and the player is told why: a hearth that
    // took the spark and burned nothing would be a nodule gone for a fire
    // that never was. An empty slot is still the laid fire it always was.
    let fuel = ctx
        .chests
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contents(at)
        .block_in(primitive_shared::hearth::FUEL_SLOT);
    // **...nor does a fire with the water over its embers** (`held`): a ring
    // standing in a flood is wet sticks under water whatever the slot holds,
    // and the spark is refused as it is for wet fuel -- which is what the
    // laid sticks in it are.
    let flooded = primitive_shared::held::level(block, ctx.world.held_water(at.0, at.1, at.2).unwrap_or(0))
        >= primitive_shared::wildfire::EMBERS_EIGHTHS;
    if flooded || fuel.is_some_and(primitive_shared::wet::will_not_light) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::FuelWet });
        return;
    }
    if !ctx
        .fires
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .light(at)
    {
        return; // somebody else struck it in the same tick
    }
    let Some(alight) = lights_into(block) else {
        return; // already burning, which the branch above handled
    };
    if !ctx.world.set_block(at.0, at.1, at.2, alight) {
        // Out of bounds, which cannot happen for a cell that just read
        // as a campfire -- and if it ever does, the fire has to be
        // forgotten again rather than left burning in a map with nothing
        // under it.
        ctx.fires
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .extinguish(at);
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    // **The nodule is spent**, where it used to be kept. See
    // `fire::STRIKER` for the decision and the two it was chosen over.
    spend_striker(ctx, handle);
    notify_mechanics(ctx, at.0, at.1, at.2);
    broadcast_block(ctx, at, alight);
    game::rules::fire_lit(ctx, Some(handle), at);
}

/// Takes one of whatever is in the selected slot out of the hand, and tells
/// the client: the pack, the hand, the weight.
pub(crate) fn spend_held(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let (slot, left) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        state.inventory.take_from(slot, 1);
        state.inventory_dirty = true;
        (slot, state.inventory.block_in(slot))
    };
    held_slot_changed(ctx, handle.id, slot, left);
    send_inventory(handle);
    refresh_carried_weight(handle);
}

/// **A monkey has reached somebody's hand**: one of what is in it goes, and
/// they are told so.
///
/// One, and out of the *hand* rather than out of the pack, which is the whole
/// of what makes the theft answerable. The monkey came at what it could see
/// (`animals::raid` reads `PlayerSign::held`), so what it takes is the thing
/// the player was holding out -- and the defence is the obvious one: put the
/// food away, or do not stand in the grove eating.
///
/// **Not the stack.** A troop that emptied a slot would be a troop that costs
/// a morning's smoking in one touch, and the player would have no way to
/// learn the rule before it had already been expensive. One at a time is a
/// mechanic that teaches itself: the first monkey is a curiosity, the third
/// is a decision about where the stores live.
///
/// A hand with nothing in it costs nothing, and that is not a special case
/// worth avoiding -- the monkey decided a fraction of a second ago, against a
/// sign that is a tick old, and a player who put the apple away in that
/// fraction has earned it.
pub(crate) fn rob_the_hand(
    ctx: &Arc<Context>,
    who: primitive_shared::protocol::PlayerId,
    thief: primitive_shared::protocol::EntityId,
) {
    // Which monkey is not read yet, and the argument is in `rob_the_hand`'s
    // own doc: nothing is carried away that can be recovered. It is taken
    // because the day something is -- a monkey that drops what it stole when
    // it is killed -- the tick loop already knows which one to ask.
    let _ = thief;
    let Some(handle) = ctx.registry.get(who) else {
        return;
    };
    let (slot, taken, left) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        let Some(held) = state.inventory.block_in(slot).filter(|&b| primitive_shared::food::is_food(b)) else {
            return;
        };
        state.inventory.take_from(slot, 1);
        state.inventory_dirty = true;
        (slot, held, state.inventory.block_in(slot))
    };
    let _ = taken;
    held_slot_changed(ctx, handle.id, slot, left);
    send_inventory(&handle);
    refresh_carried_weight(&handle);
    handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::MonkeyTakesIt });
}

/// How long a scored trunk takes to bleed again, in seconds.
///
/// Ten minutes: a player who wants a torch for every night taps a stand of
/// trees and not one trunk over and over, and a camp in the steppe with two
/// trees in sight has to carry its resin in. See `tap_trunk`.
pub(crate) const RESIN_REGROW_SECONDS: f32 = 600.0;

/// A knife on a standing trunk: a lump of resin into the pack, if this cell
/// of trunk has not been scored in the last `RESIN_REGROW_SECONDS`.
///
/// `None` when the block is not a standing trunk, so the knife's other uses
/// go on; `Some(Err)` is a refusal with the reason.
///
/// **The trunk is not changed**, and that is the difference from the tap
/// that went with the glue, which took the bark off the block. A stripped
/// cell in a standing tree is a cell the felling has to recognise as the
/// same tree, and a pale ring round every trunk a player has tapped is a
/// forest that looks damaged for good. So the wound is remembered on the
/// server instead, and forgotten at a restart -- which costs a restart's
/// worth of extra resin, and nobody a thing.
pub(crate) fn tap_trunk(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) -> Option<Result<(), primitive_shared::notice::Notice>> {
    use primitive_shared::types::{block_axis, block_kind, Axis, BLOCK_RESIN, BLOCK_STRIPPED_LOG};
    let standing = primitive_shared::wildfire::fuel(block) == Some(primitive_shared::wildfire::Fuel::Log)
        && block_axis(block) == Axis::Y
        && block_kind(block) != BLOCK_STRIPPED_LOG;
    if !standing {
        return None;
    }
    let bleeding = ctx
        .wildfire
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .score_trunk(at, RESIN_REGROW_SECONDS);
    if !bleeding {
        return Some(Err(primitive_shared::notice::Notice::TrunkScored));
    }
    // **A birch and a willow give their bark, and the rest their resin.**
    // Neither is a resinous tree -- the pitch a torch is wadded with bleeds
    // out of a conifer, and a birch's white bark is what tar is cooked from
    // (`crafting`, "distil tar"), a willow's what a bruise is bound with
    // (`injury::Treatment::WillowBark`). The same cut, the same ten minutes
    // before the trunk gives again: the difference is which tree the
    // player walked to, which is the whole of what makes a birch wood and a
    // river's willows two places.
    //
    // Rejected: bark *and* resin off every trunk. A knife that took two
    // things off one tree would make the tree a second answer to the
    // question the other trees already answer.
    let taken = match block_kind(block) {
        primitive_shared::types::BLOCK_BIRCH_LOG => primitive_shared::types::BLOCK_BIRCH_BARK,
        primitive_shared::types::BLOCK_WILLOW_LOG => primitive_shared::types::BLOCK_WILLOW_BARK,
        _ => BLOCK_RESIN,
    };
    let (spare, slot, held) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let spare = state.inventory.add(taken, 1);
        state.inventory_dirty = true;
        let slot = state.selected_slot;
        let _ = state.inventory.wear_tool(slot);
        (spare, slot, state.inventory.block_in(slot))
    };
    if spare > 0 {
        let feet = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
        ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
            taken,
            spare,
            (feet.0, (feet.1 + 0.5), feet.2),
            (0.0, 0.0, 0.0),
            None,
            Instant::now(),
        );
    }
    held_slot_changed(ctx, handle.id, slot, held);
    send_inventory(handle);
    refresh_carried_weight(handle);
    Some(Ok(()))
}

/// Takes the nodule a fire was just struck with out of the hand.
///
/// Called only once the fire has caught -- after the block is written --
/// so a strike refused for any reason (a fire already lit, rain, a pit
/// with nothing in it) costs nothing, which is the one rule that keeps
/// spending a striker from being a tax on clicking. See `fire::STRIKER`.
pub(crate) fn spend_striker(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let spent = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        if state.inventory.block_in(slot).map(primitive_shared::types::block_kind) != Some(fire::STRIKER) {
            None
        } else {
            state.inventory.take_from(slot, 1);
            state.inventory_dirty = true;
            Some((slot, state.inventory.block_in(slot)))
        }
    };
    let Some((slot, left)) = spent else {
        return;
    };
    held_slot_changed(ctx, handle.id, slot, left);
    send_inventory(handle);
    refresh_carried_weight(handle);
}

/// Swaps an empty vessel in the selected slot for a full one.
///
/// Split out of `use_block` because it is the only branch there that
/// changes the *pack* rather than the world, and because the two rules
/// it has to get right -- spend the empty one only if the full one fits,
/// and only ever one at a time -- are the same two rules every other
/// gesture in this file that turns one item into another has to get
/// right.
/// What kind of water is in this cell: a stream, a pond, or the sea.
///
/// **Three questions, in the order that answers them cheapest.** The
/// biome says which body of water this is -- the sea is salt, a river
/// is running -- and it is the generator's own answer, so a channel a
/// player dug from a river is not a river. What catches that is the
/// second test: water that is *flowing* (a cell holding less than a
/// full block, see `fluid::is_flowing`) is water that is moving, and
/// moving water is fresh wherever it is. Everything else -- a lake, a
/// puddle, a flooded shaft -- is standing.
///
/// The rule a player learns from it is the true one: drink from
/// something that is going somewhere.
pub(crate) fn water_kind(
    ctx: &Arc<Context>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) -> primitive_shared::body::Water {
    use primitive_shared::body::Water;
    use primitive_shared::worldgen::Biome;
    match ctx.world.biome_at(at.0, at.2) {
        Biome::Ocean | Biome::Beach => Water::Salt,
        Biome::River => Water::Fresh,
        _ if primitive_shared::fluid::is_flowing(block) => Water::Fresh,
        _ => Water::Standing,
    }
}

pub(crate) fn fill_vessel(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    full: primitive_shared::types::BlockId,
) {
    let filled = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        // **A jug with grain in it is not dipped.** The swap below takes
        // the jug out of its slot and puts a jug of water in, and the grain
        // that rode in the old jug's `damage` went with it -- the barrel's
        // `exchange_in_hand` already refused this, and the river did not.
        let holding_goods = state
            .inventory
            .slots()
            .get(slot)
            .copied()
            .flatten()
            .and_then(|stack| primitive_shared::inventory::jug_contents(&stack))
            .is_some();
        if holding_goods {
            drop(state);
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::JugNotEmpty });
            return;
        }
        let single = state.inventory.count_in(slot) == 1;
        if !single && !state.inventory.has_room_for(full, 1) {
            drop(state);
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PackFull });
            return;
        }
        if state.inventory.take_from(slot, 1) == 0 {
            return;
        }
        let left = state.inventory.add(full, 1);
        debug_assert_eq!(left, 0, "a filled jug had nowhere to go");
        state.inventory_dirty = true;
        true
    };
    if filled {
        send_inventory(handle);
        // Two litres more to carry, which is the cost of the decision.
        refresh_carried_weight(handle);
        let _ = ctx;
    }
}

/// Takes what grows on a cell -- the apples on an apple tree -- into the
/// pack, and leaves the plant standing to grow them again.
///
/// **Exactly what breaking the cell gives, and exactly what breaking it
/// leaves** (`types::block_drop`, `block_drop_count`, `block_residue`), so
/// a right click and a punch can never disagree about how many apples a
/// leaf holds or what it turns into. What differs is where the apple goes:
/// into the hand that picked it rather than onto the ground below, which
/// is the difference between picking an apple and knocking one down.
///
/// **A full pack leaves the apple on the tree**, and says so. Dropping it at
/// the player's feet instead was not taken: an apple that falls out of a
/// right click is an apple to go down on your knees for, which is the chore
/// picking was asked for to remove -- and the tree would be picked bare
/// into a pack that took nothing.
///
/// The cell is written first and put back if the pack refuses, for the
/// reason `use_barrel` gives: a cell is one value, and nobody is told about
/// either write until both have held.
pub(crate) fn pick_by_hand(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
    held: Option<primitive_shared::types::BlockId>,
) {
    use primitive_shared::types::{block_drop, block_drop_count, block_residue};

    // **A mussel bed is a pick of its own, and the only one the hand's
    // contents change**: an edge prises a clump off where fingers take them
    // one at a time (`shore::gather`). Before the moss, because a bed has no
    // `block_drop` at all -- what it gives is decided by what is on it and
    // what is holding it, which is the one thing `block_drop` cannot say.
    if primitive_shared::shore::is_bed(block) {
        let Some((left, count)) = primitive_shared::shore::gather(block, held) else {
            return;
        };
        return finish_pick(ctx, handle, at, block, primitive_shared::types::BLOCK_MUSSELS, count, left);
    }
    // **A prickly pear's fruit, off its rims** (`opuntia::pick`): the fruit,
    // and the clump left standing bare. A pick of its own because the break
    // gives the pads as well -- cutting a clump is its end, picking is not --
    // and the row's drop is the pad. A bare hand is pricked for it, the
    // nettle's bargain (`sting_from_nettle`): a knife takes the fruit off
    // without holding it.
    if let Some((fruit, count, left)) = primitive_shared::opuntia::pick(block) {
        finish_pick(ctx, handle, at, block, fruit, count, left);
        if ctx.world.cached_block(at.0, at.1, at.2) == Some(left) {
            sting_from_nettle(handle, block, held);
        }
        return;
    }
    // Moss is a pick of its own: what comes off is a wad of moss and what is
    // left is the block without it, where breaking it would give the log.
    let (fruit, count, left) = match primitive_shared::ground::scraped(block) {
        Some(bare) => (primitive_shared::types::BLOCK_MOSS, 1, bare),
        None => {
            let Some(fruit) = block_drop(block) else {
                return;
            };
            (fruit, u32::from(block_drop_count(block)), block_residue(block))
        }
    };
    finish_pick(ctx, handle, at, block, fruit, count, left);
}

/// Writes one pick into the world: what comes away goes into the pack, what
/// is left stands in the cell, and everything that has to hear about it does.
///
/// **Split out of `pick_by_hand` for the mussel bed**, which decides its own
/// `fruit`, `count` and `left` out of `shore::gather` -- three answers the
/// block tables cannot give, because they depend on what is in the hand. The
/// half that follows, including the put-it-back if the pack is full, is the
/// same for an apple, a wad of moss and a handful of mussels, and one copy of
/// it is what stops the day somebody fixes the full-pack bug in two of three.
#[allow(clippy::too_many_arguments)]
pub(crate) fn finish_pick(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
    fruit: primitive_shared::types::BlockId,
    count: u32,
    left: primitive_shared::types::BlockId,
) {
    // **A bush in a pot gives what its earth makes of it**
    // (`logic::garden::pot_yield`): a berry more out of a fed pot, one fewer
    // out of a burnt one. The dose it costs is spent once the pick has gone
    // into the pack, below -- a full pack puts the berries back and costs the
    // pot nothing.
    let count = logic::garden::pot_yield(ctx, at, count);
    // **Over the bush that was read, or not at all** (`World::replace_block`):
    // two hands on one bush in the same instant both read it laden, both
    // wrote it bare, and both went home with the berries.
    if !ctx.world.replace_block(at.0, at.1, at.2, block, left) {
        return;
    }
    let picked = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.inventory.has_room_for(fruit, count) {
            let spare = state.inventory.add(fruit, count);
            debug_assert_eq!(spare, 0, "an apple the pack had room for did not go in");
            state.inventory_dirty = true;
            true
        } else {
            false
        }
    };
    if !picked {
        // Put back only over what this wrote (`World::replace_block`): a
        // change somebody made since is theirs, and writing the old block
        // over it would hand back what they just took.
        ctx.world.replace_block(at.0, at.1, at.2, left, block);
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PackFull });
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    // The growth mechanic hears about the picked leaf here, and that is
    // what starts it filling again.
    notify_mechanics(ctx, at.0, at.1, at.2);
    broadcast_block(ctx, at, left);
    logic::garden::spend_pot(ctx, at);
    send_inventory(handle);
    refresh_carried_weight(handle);
}

/// Shakes the palm whose trunk is at `at`: one cluster of coconuts comes
/// down out of its crown, as an item where it hung, and the frond it hung
/// in is left to fruit again.
///
/// **One cluster a shake, not the whole crown.** A crown that emptied at a
/// touch would make picking pointless and the palm a vending machine; one at
/// a time is the same count a player gets by climbing, paid for in nuts
/// chased down a beach instead of in a climb.
///
/// The crown is found the way the palm grew it: up the trunk one piece at a
/// time, straight up or one column across (`worldgen::place_palm`), and the
/// nuts hang beside the top piece. What comes down and what is left are the
/// break's own answers (`block_drop`, `block_residue`), so a shake, a pick
/// and a felling all agree about a cluster.
pub(crate) fn shake_palm(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    use primitive_shared::types::{
        block_drop, block_drop_count, block_kind, block_residue, BLOCK_PALM_COCONUTS, BLOCK_PALM_TRUNK,
    };
    const STEPS: [(i32, i32); 9] = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];
    let is_trunk = |(x, y, z): (i32, i32, i32)| {
        ctx.world.cached_block(x, y, z).is_some_and(|b| block_kind(b) == BLOCK_PALM_TRUNK)
    };
    let mut top = at;
    for _ in 0..felling::MAX_TRUNK {
        match STEPS.iter().map(|&(dx, dz)| (top.0 + dx, top.1 + 1, top.2 + dz)).find(|&c| is_trunk(c)) {
            Some(next) => top = next,
            None => break,
        }
    }
    let mut cluster = None;
    'search: for dy in (-1..=1).rev() {
        for &(dx, dz) in &STEPS {
            let cell = (top.0 + dx, top.1 + dy, top.2 + dz);
            if let Some(block) = ctx.world.cached_block(cell.0, cell.1, cell.2) {
                if block_kind(block) == BLOCK_PALM_COCONUTS {
                    cluster = Some((cell, block));
                    break 'search;
                }
            }
        }
    }
    let Some((cell, block)) = cluster else {
        return;
    };
    let Some(nut) = block_drop(block) else {
        return;
    };
    let left = block_residue(block);
    // Over the cluster that was found, for `finish_pick`'s reason.
    if !ctx.world.replace_block(cell.0, cell.1, cell.2, block, left) {
        return;
    }
    ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
        nut,
        u32::from(block_drop_count(block)),
        (f64::from(cell.0 as f32 + 0.5), f64::from(cell.1 as f32 + 0.5), f64::from(cell.2 as f32 + 0.5)),
        (0.0, 0.0, 0.0),
        None,
        Instant::now(),
    );
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    notify_mechanics(ctx, cell.0, cell.1, cell.2);
    broadcast_block(ctx, cell, left);
}

/// Pours the jug in hand into a barrel, or dips it full from one.
///
/// Decided by the jug, the way a river decides: a full one pours, an
/// empty one dips, and anything else is not a gesture at a barrel. What
/// the barrel holds afterwards is `types::barrel_after_pouring` and
/// `barrel_after_dipping`, tested there; this is the doing.
///
/// **The barrel is written first and put back if the hand refuses.**
/// The other order -- empty the jug, then find the cell will not take
/// the water -- leaves a jug poured into nothing, and undoing a pack is
/// the harder half: the empty jug `add` produced need not be in the slot
/// the full one left. A cell is one value, so undoing it is writing the
/// old value back, and nobody is told about either write until both have
/// held.
pub(crate) fn use_barrel(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    barrel: primitive_shared::types::BlockId,
    held: Option<primitive_shared::types::BlockId>,
) {
    use primitive_shared::types::{
        barrel_after_dipping, barrel_after_pouring, block_kind, BLOCK_JUG, BLOCK_JUG_WATER,
    };

    // **The dairy first** (`dairy::at_barrel`): a barrel of milk, curd or
    // whey answers every gesture, and milk or rennet at any barrel is the
    // dairy's to take or refuse. Asked before the water's rules because
    // those read a barrel of milk as no water at all -- an empty barrel --
    // and would pour a river over the milk.
    let jug_is_empty = held.is_some_and(|h| block_kind(h) == BLOCK_JUG) && selected_jug_contents(handle).is_none();
    if let Some(answer) = primitive_shared::dairy::at_barrel(barrel, held, jug_is_empty) {
        match answer {
            Ok(done) => work_dairy(ctx, handle, at, barrel, held, done),
            Err(why) => {
                handle.send(ServerMessage::Notice { what: why });
            }
        }
        return;
    }

    // **An empty hand drinks.** It used to be no gesture at all -- "the
    // water is reached with a jug, the way it is carried" -- and that made
    // the barrel the one body of water in the game a thirsty player could
    // stand at and not drink from, while the pond behind it let them.
    let Some(held) = held else {
        // ...unless there is grain in it, which is said rather than being
        // "the barrel is empty" to somebody looking at a full one.
        if primitive_shared::types::barrel_goods(barrel).is_some() {
            refuse_at_barrel(handle, primitive_shared::types::BarrelRefusal::HoldsGrain);
            return;
        }
        drink_from_barrel(ctx, handle, at, barrel);
        return;
    };
    // **A jug with grain in it, or any jug at a barrel of grain**, is the
    // harvest's half of the barrel. Asked of the pack and not of `held`,
    // because `held` is an id and a jug's contents are not in its id: an
    // empty jug and a jug of sixteen seeds are the same `BLOCK_JUG` here.
    // An empty jug at a barrel of *water* is not this and goes on to be
    // dipped below.
    if block_kind(held) == BLOCK_JUG {
        let inside = selected_jug_contents(handle);
        if inside.is_some() || primitive_shared::types::barrel_goods(barrel).is_some() {
            pour_or_scoop_grain(ctx, handle, at, barrel, inside);
            return;
        }
    }
    if block_kind(held) == BLOCK_JUG_WATER && primitive_shared::types::barrel_goods(barrel).is_some() {
        refuse_at_barrel(handle, primitive_shared::types::BarrelRefusal::HoldsGrain);
        return;
    }
    let (next, got) = match block_kind(held) {
        BLOCK_JUG_WATER => match barrel_after_pouring(barrel, held) {
            Some(next) => (next, BLOCK_JUG),
            None => {
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::BarrelFull });
                return;
            }
        },
        BLOCK_JUG => match barrel_after_dipping(barrel) {
            Some((next, full)) => (next, full),
            None => {
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::BarrelEmpty });
                return;
            }
        },
        _ => return,
    };
    // **Over the barrel that was read** (`World::replace_block`): two jugs
    // dipped in the same instant both read the last measure and both came
    // out full.
    if !ctx.world.replace_block(at.0, at.1, at.2, barrel, next) {
        return;
    }
    if !exchange_in_hand(handle, held, got) {
        // Put back only over what this wrote (`World::replace_block`): a
        // change somebody made since is theirs, and writing the old block
        // over it would hand back what they just took.
        ctx.world.replace_block(at.0, at.1, at.2, next, barrel);
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    notify_mechanics(ctx, at.0, at.1, at.2);
    broadcast_block(ctx, at, next);
    send_inventory(handle);
    // Two litres more or less to carry.
    refresh_carried_weight(handle);
}

/// Does what `dairy::at_barrel` decided at a barrel: milk poured or dipped,
/// rennet put in, a young cheese lifted out with salt, whey tipped out.
///
/// In `use_barrel`'s order and for its reason -- **the cell first, put back
/// if the hand refuses** -- because a cell is one value to write back and a
/// pack is not. `notify_mechanics` is what hands a renneted barrel to the
/// growth machine that sets it (`types::ripens_into`).
pub(crate) fn work_dairy(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    barrel: primitive_shared::types::BlockId,
    held: Option<primitive_shared::types::BlockId>,
    done: primitive_shared::dairy::Done,
) {
    use primitive_shared::dairy::Hand;
    if !ctx.world.replace_block(at.0, at.1, at.2, barrel, done.barrel) {
        return;
    }
    let held_ok = match (done.hand, held) {
        (Hand::Kept, _) => true,
        (Hand::Becomes(got) | Hand::SpentFor(got), Some(held)) => exchange_in_hand(handle, held, got),
        (Hand::Spent, Some(held)) => {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let slot = state.selected_slot;
            let still = !state.vitals.is_dead() && state.inventory.block_in(slot) == Some(held);
            let took = still && state.inventory.take_from(slot, 1) > 0;
            state.inventory_dirty |= took;
            took
        }
        (_, None) => false,
    };
    if !held_ok {
        // Put back only over what this wrote, for `use_barrel`'s reason.
        ctx.world.replace_block(at.0, at.1, at.2, done.barrel, barrel);
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    notify_mechanics(ctx, at.0, at.1, at.2);
    broadcast_block(ctx, at, done.barrel);
    if done.hand != Hand::Kept {
        send_inventory(handle);
        refresh_carried_weight(handle);
    }
}

/// Tells a player why the barrel did nothing.
pub(crate) fn refuse_at_barrel(handle: &Arc<players::PlayerHandle>, why: primitive_shared::types::BarrelRefusal) {
    handle.send(ServerMessage::Notice { what: why.notice() });
}

/// What the jug in the selected slot holds, if it is a jug holding
/// anything.
pub(crate) fn selected_jug_contents(
    handle: &Arc<players::PlayerHandle>,
) -> Option<(primitive_shared::types::BlockId, u32)> {
    let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
    let stack = state.inventory.slots().get(state.selected_slot).copied().flatten()?;
    primitive_shared::inventory::jug_contents(&stack)
}

/// Empties the full jug of grain in hand into a barrel, or scoops a jug's
/// measure of grain out of one into the empty jug in hand.
///
/// What the barrel holds afterwards, and every refusal, is
/// `types::barrel_after_pouring_goods` and `barrel_after_scooping`, tested
/// there; this is the doing, in `use_barrel`'s order and for its reason --
/// **the cell first and put back if the pack refuses**, because a cell is
/// one value to write back and a pack is not.
///
/// The pack is checked again under its lock rather than trusted from
/// `inside`: between the look and the write the slot can have changed --
/// another message from the same player, a death -- and a jug that is no
/// longer there must not have been poured.
pub(crate) fn pour_or_scoop_grain(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    barrel: primitive_shared::types::BlockId,
    inside: Option<(primitive_shared::types::BlockId, u32)>,
) {
    use primitive_shared::inventory::{filled_jug, jug_contents, Stack, JUG_UNITS};
    use primitive_shared::types::{barrel_after_pouring_goods, barrel_after_scooping, BLOCK_JUG};

    let (next, jug_after) = match inside {
        Some((goods, units)) => match barrel_after_pouring_goods(barrel, goods, units) {
            Ok(next) => (next, Stack::new(BLOCK_JUG, 1)),
            Err(why) => return refuse_at_barrel(handle, why),
        },
        None => match barrel_after_scooping(barrel) {
            Ok((next, goods)) => (next, filled_jug(goods, JUG_UNITS)),
            Err(why) => return refuse_at_barrel(handle, why),
        },
    };
    // Over the barrel that was read, for `use_barrel`'s reason.
    if !ctx.world.replace_block(at.0, at.1, at.2, barrel, next) {
        return;
    }
    let swapped = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        let still = state
            .inventory
            .slots()
            .get(slot)
            .copied()
            .flatten()
            .filter(|stack| stack.block == BLOCK_JUG && stack.count == 1)
            .map(|stack| jug_contents(&stack));
        if state.vitals.is_dead() || still != Some(inside) {
            false
        } else {
            // Emptied and refilled rather than merged into, for the reason
            // `pour_into_jug` gives: a jug stacks to one, so there is no room
            // to merge a new `damage` into.
            state.inventory.take_slot(slot);
            let rejected = state.inventory.put_in_slot(slot, jug_after);
            debug_assert!(rejected.is_none(), "a jug did not fit back into its own slot");
            state.inventory_dirty = true;
            true
        }
    };
    if !swapped {
        // Put back only over what this wrote (`World::replace_block`): a
        // change somebody made since is theirs, and writing the old block
        // over it would hand back what they just took.
        ctx.world.replace_block(at.0, at.1, at.2, next, barrel);
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    notify_mechanics(ctx, at.0, at.1, at.2);
    broadcast_block(ctx, at, next);
    send_inventory(handle);
    // Sixteen grains more or less to carry.
    refresh_carried_weight(handle);
}

/// Drinks from a barrel with a bare hand.
///
/// One jug off the level and a jug's worth into the player -- see
/// `types::BARREL_DRINK_JUGS` for why exactly that, and not a river's
/// mouthful for nothing. The swallow is `Vitals::drink_water`, the call a
/// river and a jug make, so a barrel of pond water costs what a pond
/// costs and a barrel of the sea makes a player thirstier exactly as the
/// sea does. There is no second set of rules to drift.
///
/// **The barrel is written first and put back if the body refuses**,
/// the order `use_barrel` keeps for the reason written there. Here the
/// refusal is a player who is not thirsty: `drink_water` answers no
/// within a sip of full, and a barrel lowered for a drink nobody took is
/// a jug of water poured on the ground. The other order cannot be undone
/// at all -- water credited to a body does not come back out of it.
pub(crate) fn drink_from_barrel(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    barrel: primitive_shared::types::BlockId,
) {
    let Some((next, kind)) = primitive_shared::types::barrel_after_drinking(barrel) else {
        // The words dipping an empty jug gets, because it is the same
        // discovery.
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::BarrelEmpty });
        return;
    };
    // Over the barrel that was read, for `use_barrel`'s reason.
    if !ctx.world.replace_block(at.0, at.1, at.2, barrel, next) {
        return;
    }
    let drank = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let drank = !state.vitals.is_dead()
            && state
                .vitals
                .drink_water(kind, primitive_shared::body::JUG_HYDRATION);
        if drank {
            state.gesture.made(primitive_shared::protocol::Action::Drink);
        }
        drank
    };
    if !drank {
        // Put back only over what this wrote (`World::replace_block`): a
        // change somebody made since is theirs, and writing the old block
        // over it would hand back what they just took.
        ctx.world.replace_block(at.0, at.1, at.2, next, barrel);
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    notify_mechanics(ctx, at.0, at.1, at.2);
    // The level everybody at the barrel sees drop -- the one piece of
    // feedback a bare-handed drink has that a river does not.
    broadcast_block(ctx, at, next);
    send_body(handle);
    warn_about_water(handle, kind);
    // A jug's worth, told to the mods the way a jug is.
    fire_plugin_hook(
        ctx,
        "on_drink",
        vec![plugins::Value::Int(handle.id as i64)],
        None,
    );
}

/// Tells a player they have just swallowed something that will cost them.
///
/// **Said out loud, once, at the moment of the mistake.** What it costs
/// comes slowly (`body::SICKNESS_PER_SECOND`), and a slow cost nobody was
/// warned about is a bug report rather than a lesson. One copy of the
/// words, because a river and a barrel of the same pond are the same
/// mistake and saying it two ways would make them sound like two.
pub(crate) fn warn_about_water(handle: &Arc<players::PlayerHandle>, kind: primitive_shared::body::Water) {
    // A code, not the sentence: the words are `ui::lang`'s, in the
    // language the player chose. They used to be written out here in
    // English and printed in the banner over a Russian interface.
    let what = match kind {
        primitive_shared::body::Water::Fresh => return,
        primitive_shared::body::Water::Salt => primitive_shared::notice::Notice::SeaWaterIsSalt,
        primitive_shared::body::Water::Standing => primitive_shared::notice::Notice::StaleWater,
    };
    handle.send(ServerMessage::Notice { what });
}

/// Swaps one `gave` in the selected slot for one `got`, if the pack has
/// room for it; `false`, with nothing changed, if not.
///
/// **A jug with something poured into it is not an empty jug here.**
/// Grain rides in the slot's `damage` (`inventory::jug_contents`), and a
/// jug of grain dipped in a barrel would come out a jug of water with the
/// grain simply gone -- contents deleted by a gesture that was only ever
/// about water.
pub(crate) fn exchange_in_hand(
    handle: &Arc<players::PlayerHandle>,
    gave: primitive_shared::types::BlockId,
    got: primitive_shared::types::BlockId,
) -> bool {
    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
    if state.vitals.is_dead() {
        return false;
    }
    let slot = state.selected_slot;
    let Some(stack) = state.inventory.slots().get(slot).copied().flatten() else {
        return false;
    };
    if stack.block != gave {
        return false;
    }
    if primitive_shared::inventory::jug_contents(&stack).is_some() {
        drop(state);
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::JugNotEmpty });
        return false;
    }
    // A slot holding one is always fine, because taking it frees the
    // slot the other goes back into -- the drink's rule.
    let single = state.inventory.count_in(slot) == 1;
    if !single && !state.inventory.has_room_for(got, 1) {
        drop(state);
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PackFull });
        return false;
    }
    if state.inventory.take_from(slot, 1) == 0 {
        return false;
    }
    let left = state.inventory.add(got, 1);
    debug_assert_eq!(left, 0, "a jug taken from its slot had nowhere to go back to");
    state.inventory_dirty = true;
    true
}

/// Eats what is in a slot.
///
/// The slot rather than a block id, because the server's copy of the
/// pack is the real one. Nothing is spent unless it actually did
/// something: a haunch of meat eaten at full is an item destroyed, which
/// is the same class of bug as a craft that consumes its ingredients and
/// produces nothing.
/// Answers whether anything was actually eaten, which is what
/// `FoodApi::eat` reports back to a mod -- and what tells a mod that
/// cancelled its own `PlayerAte` that it was refused.
pub(crate) fn eat_from_slot(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    slot: usize,
) -> bool {
    // **A full jug is drunk rather than eaten.** The same gesture and
    // the same message, because it is the same thing from the player's
    // side -- a thing in your pack that you put in your mouth -- and a
    // second `Drink` message would be a second rate limit, a second
    // reach check and a second place to forget the "is it worth
    // spending" rule below.
    {
        let held = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            state.inventory.block_in(slot)
        };
        if let Some(empty) = held.and_then(primitive_shared::types::emptied_vessel) {
            drink_from_slot(ctx, handle, slot, empty);
            return true;
        }
    }

    // What is about to go in the mouth, read and the lock let go, so the
    // mods can be asked with nothing held.
    let Some(about_to_eat) = ({
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.inventory.block_in(slot)
    }) else {
        return false;
    };
    if !player_ate(ctx, handle.id, about_to_eat, slot) {
        return false;
    }
    // The owner's rules, after the mods and only for food -- a click on a
    // stone is the game's "nothing happened", not a rule's question. The
    // pack is sent back with the refusal: a client that already drew the
    // bite taken is put straight, as a refused edit's cell is.
    if primitive_shared::food::is_food(about_to_eat) {
        if let Some(why) = game::rules::may_eat(ctx, handle, about_to_eat) {
            game::rules::tell_refused(handle, &why);
            send_inventory(handle);
            return false;
        }
    }

    let (ate, outcome) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let Some(stack) = state.inventory.slots().get(slot).copied().flatten() else {
            return false;
        };
        let block = stack.block;
        // **The bowl comes back, so it has to have somewhere to go**, and
        // that is asked before anything is eaten -- the jug's rule
        // (`a_jug_with_nowhere_to_put_the_empty_one_is_not_drunk_for_free`)
        // the other way round: eating first and then finding the pack full
        // would be a bowl that stopped existing. The last stew in a stack
        // leaves its own slot for its bowl. See `food::served_in`.
        let bowl = primitive_shared::food::served_in(block);
        if let Some(bowl) = bowl {
            if stack.count > 1 && !state.inventory.has_room_for(bowl, 1) {
                drop(state);
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NowhereForBowl });
                return false;
            }
        }
        // How well it was cooked, off the stack rather than off the id: a
        // fine loaf and a poor one are the same block (`quality`).
        let outcome = state.vitals.eat_made(block, stack.quality());
        if matches!(outcome, survival::Outcome::Unchanged) {
            // Either it is not food or there is no room for it. Both are
            // "nothing happened", and the client greys the gesture out
            // for the first, so this is not worth an error message.
            return false;
        }
        state.inventory.take_from(slot, 1);
        if let Some(bowl) = bowl {
            let left = state.inventory.add(bowl, 1);
            debug_assert_eq!(left, 0, "the room for the bowl was asked for and is gone");
        }
        state.inventory_dirty = true;
        state.gesture.made(primitive_shared::protocol::Action::Eat);
        (true, outcome)
    };
    if ate {
        // **Said out loud, once, at the moment of the mistake.** The
        // same rule the stale river follows: what illness costs comes
        // slowly (`body::SICKNESS_PER_SECOND`), and a slow cost nobody
        // was warned about is a bug report rather than a lesson.
        let illness = primitive_shared::food::sickness_seconds(about_to_eat);
        if illness > 0.0 {
            use primitive_shared::notice::Notice;
            handle.send(ServerMessage::Notice {
                what: match primitive_shared::types::block_kind(about_to_eat) {
                    primitive_shared::types::BLOCK_TOADSTOOL => Notice::WrongCap,
                    primitive_shared::types::BLOCK_ROTTEN => Notice::MeatTurned,
                    _ => Notice::RawFlesh,
                },
            });
        }
        send_inventory(handle);
        send_nourishment(handle);
        // Weight changed, and weight decides what a fall costs.
        refresh_carried_weight(handle);
        // ...and whatever it did to them, which for one mushroom in this
        // world is take health -- possibly the last of it. Reported
        // through the one path that knows how to announce a death.
        report_vitals(ctx, handle, outcome);
        // The rules hear it eaten, where the mods heard it about to be:
        // a rule's effect is for food that went down, not for a meal the
        // full pack or a full belly then refused.
        game::rules::ate(ctx, handle, about_to_eat);
    }
    ate
}

/// Moves what was poured into a jug into the container store at the cell
/// it has just been set down in.
///
/// `damage` is the jug stack's own field, where its contents lived while
/// it was carried (`inventory::jug_contents`). Called by the placement
/// after the cell has been written, so a refused placement never leaves
/// grain behind in a cell with no jug in it.
///
/// **Whatever was already stored at the cell is spilled first.** A cell
/// only has a store entry while a container stands in it, but not every
/// path that replaces a container empties it -- a mod writing a cell, a
/// tree landing -- and an orphan left there would be read as this jug's
/// contents: forty slots of somebody's chest turning up inside a jug of
/// seeds. Spilled rather than deleted, because it was somebody's.
pub(crate) fn set_down_vessel(ctx: &Arc<Context>, at: containers::ChestPos, damage: u32) {
    let carried = primitive_shared::inventory::Stack::worn(
        primitive_shared::types::BLOCK_JUG,
        1,
        damage,
    );
    let orphan = {
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        let orphan = chests.take(at);
        if let Some((goods, count)) = primitive_shared::inventory::jug_contents(&carried) {
            chests.edit(at, |store| {
                store.put_in_slot(
                    primitive_shared::inventory::VESSEL_SLOT,
                    primitive_shared::inventory::Stack::new(goods, count),
                )
            });
        }
        orphan
    };
    if let Some(orphan) = orphan {
        let centre = (at.0 as f32 + 0.5, at.1 as f32 + 1.0, at.2 as f32 + 0.5);
        spill_inventory(ctx, &orphan, centre);
    }
}

/// The jug that drops out of a cell a jug stood in, with what was in it
/// folded back inside.
///
/// The other half of `set_down_vessel`, and the reason a jug of grain can
/// be set down and picked up again and still be a jug of grain. Called
/// from `spawn_block_drop`, which every way a block turns into an item
/// goes through -- a player's break, a mod's, and the collapse of a jug
/// whose table was taken out from under it -- so no path can drop an empty
/// jug and leave the grain in a store entry nobody can reach.
///
/// Anything in the store a jug could not hold (see
/// `inventory::vessel_store_contents`) is spilled beside it rather than
/// squeezed in or deleted. Anyone looking into the jug is shut out of it
/// first, for the reason `spill_chest` gives.
pub(crate) fn pick_up_vessel(ctx: &Arc<Context>, at: containers::ChestPos) -> primitive_shared::inventory::Stack {
    close_chest_for_everyone(ctx, at);
    let stored = {
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        chests.take(at)
    };
    let Some(mut stored) = stored else {
        return primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_JUG, 1);
    };
    let jug = match primitive_shared::inventory::vessel_store_contents(&stored) {
        Some((goods, count)) => {
            stored.take_slot(primitive_shared::inventory::VESSEL_SLOT);
            primitive_shared::inventory::filled_jug(goods, count)
        }
        None => primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_JUG, 1),
    };
    if !stored.is_empty() {
        let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
        spill_inventory(ctx, &stored, centre);
    }
    jug
}

/// Throws part or all of a slot into the world in front of the player.
pub(crate) fn drop_from_slot(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    slot: usize,
    whole_stack: bool,
) -> bool {
    // Asked before the stack leaves the pack, and with nothing locked --
    // a mod that refuses this must leave the player holding what they
    // were holding, and a veto that arrived after the take would have
    // to put it back.
    {
        let (block, count) = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let Some(block) = state.inventory.block_in(slot) else {
                return false;
            };
            let count = if whole_stack {
                state.inventory.count_in(slot)
            } else {
                1
            };
            (block, count)
        };
        if !item_dropped(ctx, handle.id, block, count) {
            return false;
        }
    }

    let thrown = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let Some(block) = state.inventory.block_in(slot) else {
            return false;
        };
        // **Read before the stack is taken, and carried to the ground
        // with it.** Wear is a fact about the object; a half-spent axe
        // thrown down and picked back up used to come back new, which
        // is a free repair for two taps. See `items::Item::damage`,
        // which is the field this fills, and `Items::spawn_worn`, which
        // is the door it has to come through.
        let damage = state
            .inventory
            .slots()
            .get(slot)
            .copied()
            .flatten()
            .map_or(0, |stack| stack.damage);
        let want = if whole_stack {
            state.inventory.count_in(slot)
        } else {
            1
        };
        let count = state.inventory.take_from(slot, want);
        if count == 0 {
            return false;
        }
        state.inventory_dirty = true;
        let (x, y, z) = state.position;
        (block, count, damage, (x, y, z), state.yaw, state.pitch)
    };
    let (block, count, damage, position, yaw, pitch) = thrown;

    // Where the player is actually looking, pitch included. Yaw alone
    // threw everything flat out in front regardless of whether you were
    // aiming at your own feet or at the sky, which is the one thing a
    // throw is expected to obey.
    //
    // Same basis as the client camera's `forward`, so the two agree.
    let look = (
        yaw.cos() * pitch.cos(),
        pitch.sin(),
        yaw.sin() * pitch.cos(),
    );

    // **An open jug of water thrown lands on its side** (`seal`): it lands
    // empty and the water goes on the ground where it was thrown. A sealed
    // one lands full.
    let (block_landing, damage_landing, poured) = logic::seals::thrown(block, count, damage);
    let thrown = {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        items.spawn_worn(
            block_landing,
            count,
            damage_landing,
            // From eye height and a little way along the look direction,
            // so it leaves from where the player is aiming rather than
            // from inside them -- and, more to the point, so a throw at
            // a wall one step away does not spawn on the far side of it.
            (
                (position.0 + f64::from(look.0 * 0.4)),
                (position.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT) + f64::from(look.1 * 0.4)),
                (position.2 + f64::from(look.2 * 0.4)),
            ),
            look,
            Some(handle.id),
            Instant::now(),
        )
    };

    if !thrown {
        // The world is at its item cap. The stack is already out of the
        // pack, so it has to go back in: a throw that quietly deletes
        // what it threw is the same bug as a refused placement that
        // still spends the block.
        //
        // **As it went, wear and all, and into the square it left.** This
        // was `add(block, count)`, which makes a new stack: a half-spent
        // pick thrown while the world was at its item cap came back
        // whole -- the same free repair the ground was cured of above, by
        // the one route that did not go through the ground. `put_in_slot`
        // carries the damage; `add_worn` takes whatever that refuses,
        // which needs the square to have been filled in the moment the
        // lock was let go.
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(refused) = state.inventory.put_in_slot(
            slot,
            primitive_shared::inventory::Stack::worn(block, count, damage),
        ) {
            state.inventory.add_worn(refused.block, refused.count, refused.damage);
        }
        drop(state);
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::TooMuchLyingAround });
    } else if poured > 0 {
        // A pace in front, at the feet: where a jug thrown down lands.
        let cell = (
            (position.0 + f64::from(look.0)).floor() as i32,
            position.1.floor() as i32,
            (position.2 + f64::from(look.2)).floor() as i32,
        );
        logic::seals::pour_on_the_ground(ctx, cell, poured);
    }
    send_inventory(handle);
    thrown
}

/// `ClientMessage::SetDown`: lays one of what is in the hand in the empty
/// cell `at`, as a `BLOCK_SET_DOWN` holding it.
///
/// **Every refusal before anything is spent**, the placement's rule: the
/// thing has to be one that is set down (`types::can_be_set_down`), the cell
/// has to be air -- not water, which is where a knife is lost rather than
/// laid, and not a tuft of grass, which a set-down knife would otherwise
/// delete -- and the cell under it has to have a flat top at some height
/// (`types::set_down_drop`: a lip, a slab, a step's tread; not a riser). What a mod's
/// protection says is asked as it is for a block put down, because a claim
/// that stopped building and let a player strew a stranger's house with
/// bones would not be a claim.
///
/// One thing, whatever the stack: a player laying out a table lays it out,
/// and a stack of forty arrows set down as one is a chest with no lid.
pub(crate) fn set_down_item(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32)) {
    use primitive_shared::types::{can_be_set_down, faced, is_air, set_down_drop, Facing, BLOCK_SET_DOWN};
    let (feet, yaw, slot, held, dead) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        (
            state.position,
            state.yaw,
            slot,
            state.inventory.slots().get(slot).copied().flatten(),
            state.vitals.is_dead(),
        )
    };
    if dead {
        return;
    }
    let Some(held) = held.filter(|stack| can_be_set_down(stack.block)) else {
        return;
    };
    // The use gesture's reach, for the use gesture's reason.
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    if !primitive_shared::combat::block_within_reach(
        (feet.0, feet.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT), feet.2),
        primitive_shared::geometry::wide(centre),
    ) {
        return;
    }
    let empty = ctx.world.cached_block(at.0, at.1, at.2).is_some_and(is_air);
    let floor = ctx.world.cached_block(at.0, at.1 - 1, at.2).and_then(set_down_drop).is_some();
    if !empty || !floor {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::SetDownOnSolidGround });
        return;
    }
    // **A carcass carried whole is laid down as the carcass it is**
    // (`carcass::carried_whole`): on a butcher's table, which is what it was
    // carried home for (`butchery`), or on any floor -- drawn, cut, rotting
    // and picked up again as the body it was in the grass, and as old
    // (`carcass::carried_age`, handed to the carrion map below). Not a thing
    // set down in a store: a hare in a box on the table would be a hare no
    // knife could reach.
    let carcass = primitive_shared::carcass::carried_whole(held.block);
    let block = if carcass {
        let near = |dx: i32, dy: i32, dz: i32| {
            ctx.world.cached_block(at.0 + dx, at.1 + dy, at.2 + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
        };
        primitive_shared::carcass::laid_down(primitive_shared::carcass::as_carried(held.block), yaw, near)
    } else {
        faced(BLOCK_SET_DOWN, Facing::toward_viewer(yaw))
    };
    let hook_args = vec![
        plugins::Value::Int(handle.id as i64),
        plugins::Value::Int(at.0 as i64),
        plugins::Value::Int(at.1 as i64),
        plugins::Value::Int(at.2 as i64),
        plugins::Value::Int(block as i64),
    ];
    if !fire_plugin_hook(ctx, "on_block_place", hook_args, Some(vec![at])) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PluginRefused });
        return;
    }
    // Spent, then written, then filled: a cell that refused the write gives
    // the thing back, and a store is never filled for a cell with no block.
    let spent = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let still = state.inventory.slots().get(slot).copied().flatten();
        let same = still.is_some_and(|stack| stack.block == held.block && stack.damage == held.damage);
        let taken = same && state.selected_slot == slot && state.inventory.take_from(slot, 1) == 1;
        if taken {
            state.inventory_dirty = true;
        }
        taken
    };
    if !spent {
        return;
    }
    if !ctx.world.set_block(at.0, at.1, at.2, block) {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.inventory.add_worn(held.block, 1, held.damage);
        state.inventory_dirty = true;
        drop(state);
        send_inventory(handle);
        return;
    }
    // Whatever a store at this cell still held is somebody's: spilled, as
    // `set_down_vessel` spills it, and never read as this thing's.
    let orphan = {
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        let orphan = chests.take(at);
        if !carcass {
            chests.edit(at, |store| {
                store.put_in_slot(0, primitive_shared::inventory::Stack::worn(held.block, 1, held.damage))
            });
        }
        orphan
    };
    if carcass {
        ctx.carrion
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .lay(at, primitive_shared::carcass::carried_age(held.block));
    }
    if let Some(orphan) = orphan {
        spill_inventory(ctx, &orphan, (centre.0, centre.1 + 0.5, centre.2));
    }
    // A sod of peat laid out starts drying; anything else laid here takes the
    // cell off the drying list, whatever lay in it before (`Peat::lay`).
    ctx.peat.lock().unwrap_or_else(|e| e.into_inner()).lay(at, held.block);
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.last_edit = Some(Instant::now());
        state.gesture.made(primitive_shared::protocol::Action::Place);
    }
    notify_mechanics(ctx, at.0, at.1, at.2);
    broadcast_block(ctx, at, block);
    // After the block, so no client meets the knife before the cell it is in.
    // Not for a carcass, which has no store to tell of -- and an empty store
    // is what `tell_set_down` clears a cell for.
    if !carcass {
        tell_set_down(ctx, at);
    }
    let left = handle.state.lock().unwrap_or_else(|e| e.into_inner()).inventory.block_in(slot);
    held_slot_changed(ctx, handle.id, slot, left);
    send_inventory(handle);
    refresh_carried_weight(handle);
}

/// **May this player change the cell at `at` to `block`?** What a mod's
/// protection says of a block put down (`on_block_place`), asked for a change
/// that puts nothing down but writes the cell all the same -- a cleaver driven
/// into a table (`logic::butchery`). Says so to the player when it may not.
pub(crate) fn block_change_allowed(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) -> bool {
    let hook_args = vec![
        plugins::Value::Int(handle.id as i64),
        plugins::Value::Int(at.0 as i64),
        plugins::Value::Int(at.1 as i64),
        plugins::Value::Int(at.2 as i64),
        plugins::Value::Int(block as i64),
    ];
    if !fire_plugin_hook(ctx, "on_block_place", hook_args, Some(vec![at])) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PluginRefused });
        return false;
    }
    true
}

/// A hand taking back what it set down: `UseBlock` at a `BLOCK_SET_DOWN`.
///
/// **Into the pack, and at the feet when there is no room**, the pit's rule
/// for a pot taken out of it: the cell has already let it go, and a refusal
/// that left it lying would be a knife that could only be broken loose.
/// Everything in the store comes out, not only the first slot -- a store
/// only ever holds one thing, and a cell that somehow held more must not
/// keep the rest when the block goes.
pub(crate) fn pick_up_set_down(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32)) {
    use primitive_shared::types::BLOCK_AIR;
    close_chest_for_everyone(ctx, at);
    if !ctx.world.set_block(at.0, at.1, at.2, BLOCK_AIR) {
        return;
    }
    let stored = ctx.chests.lock().unwrap_or_else(|e| e.into_inner()).take(at);
    let (feet, slot, spill) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut spill = Vec::new();
        for stack in stored.iter().flat_map(|stored| stored.slots().iter().flatten()) {
            let left = state.inventory.add_worn(stack.block, stack.count, stack.damage);
            if left > 0 {
                spill.push(primitive_shared::inventory::Stack::worn(stack.block, left, stack.damage));
            }
        }
        state.inventory_dirty = true;
        state.last_edit = Some(Instant::now());
        (state.position, state.selected_slot, spill)
    };
    if !spill.is_empty() {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        for stack in spill {
            items.spawn_worn(
                stack.block,
                stack.count,
                stack.damage,
                (feet.0, (feet.1 + 0.5), feet.2),
                (0.0, 0.0, 0.0),
                None,
                Instant::now(),
            );
        }
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    ctx.falling.lock().unwrap_or_else(|e| e.into_inner()).on_block_changed(at.0, at.1, at.2);
    notify_mechanics(ctx, at.0, at.1, at.2);
    broadcast_block(ctx, at, BLOCK_AIR);
    let left = handle.state.lock().unwrap_or_else(|e| e.into_inner()).inventory.block_in(slot);
    held_slot_changed(ctx, handle.id, slot, left);
    send_inventory(handle);
    refresh_carried_weight(handle);
}

/// The `SetDownItem` message for a cell, if a hand set something down there:
/// the kind in its store, or air for a store with nothing in it.
pub(crate) fn set_down_item_message(ctx: &Arc<Context>, at: (i32, i32, i32)) -> Option<ServerMessage> {
    use primitive_shared::types::BLOCK_AIR;
    let block = ctx.world.cached_block(at.0, at.1, at.2)?;
    if !primitive_shared::types::is_set_down(block) {
        return None;
    }
    let item = {
        let chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        chests.contents(at).slots().iter().flatten().next().map_or(BLOCK_AIR, |stack| stack.block)
    };
    Some(ServerMessage::SetDownItem { x: at.0, y: at.1, z: at.2, item })
}

/// Tells everyone who has the chunk what lies in the set-down cell at `at`
/// now. Nothing, if nothing was set down there.
///
/// **A cell whose store has gone empty is cleared here**, because this is
/// where every change to a store ends (`broadcast_chest_state`): the rot
/// clock is the one thing that can empty one without a hand, and a loaf
/// that rotted to nothing must not leave an invisible cell nobody can put
/// anything in.
pub(crate) fn tell_set_down(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    use primitive_shared::types::BLOCK_AIR;
    let Some(message) = set_down_item_message(ctx, at) else {
        return;
    };
    if matches!(message, ServerMessage::SetDownItem { item: BLOCK_AIR, .. }) {
        if ctx.world.set_block(at.0, at.1, at.2, BLOCK_AIR) {
            ctx.chests.lock().unwrap_or_else(|e| e.into_inner()).take(at);
            notify_mechanics(ctx, at.0, at.1, at.2);
            broadcast_block(ctx, at, BLOCK_AIR);
        }
        return;
    }
    let (chunk_pos, _, _) = ChunkPos::from_global(at.0, at.2);
    for subscriber in ctx.registry.subscribers(chunk_pos) {
        subscriber.send(message.clone());
    }
}

/// A stack came off the ground.
/// **A hand reaching for one thing**: the drop or the stuck arrow `entity`
/// that the player is looking at (`ClientMessage::PickUp`).
///
/// Measured from the server's own copy of the eye to the thing, at a hand's
/// reach to a block (`combat::block_within_reach`) -- the crosshair's own
/// reach, so nothing the crosshair offers is refused and nothing past it is
/// taken. What the pack has no room for stays where it lay; a thing somebody
/// else took first is simply not there. Whatever went in is said to
/// everybody near (`ServerMessage::PickedUp`), for the sound.
///
/// **There is no other way onto a pack from the ground.** Walking within a
/// step and a half of a drop used to take it -- and an arrow out of a tree,
/// and the sticks a player had thrown down by a firepit the moment they
/// shifted their feet -- so that a field crossed was a field gathered. A
/// person bends down for a thing they want; the rest stays on the ground.
pub(crate) fn pick_up(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, entity: primitive_shared::protocol::EntityId) {
    use primitive_shared::protocol::{entity_source, EntitySource};
    let (eye, dead) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let feet = state.position;
        ((feet.0, feet.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT), feet.2), state.vitals.is_dead())
    };
    if dead {
        return;
    }
    let reachable = |at: (f64, f64, f64)| primitive_shared::combat::block_within_reach(eye, at);
    let taken = match entity_source(entity) {
        Some(EntitySource::Item) => {
            // The items, then the pack: the order the step takes them in, and
            // never both across anything that could call a mod.
            let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
            if !items.position_of(entity).is_some_and(reachable) {
                return;
            }
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            items.pick_up(entity, |block, count, damage| {
                // `add_worn`, not `add`: picking a thing up must not change
                // any fact about it, and wear is a fact about it.
                count - state.inventory.add_worn(block, count, damage)
            })
        }
        Some(EntitySource::Arrow) => {
            let mut arrows = ctx.arrows.lock().unwrap_or_else(|e| e.into_inner());
            // By its point, or -- a spear standing a block up out of the
            // turf -- by the haft the hand closes on (`stands_out_at`).
            let haft = arrows.stands_out_at(entity);
            let Some((block, at)) = arrows.stuck(entity).filter(|&(_, at)| reachable(at) || haft.is_some_and(reachable)) else {
                return;
            };
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            // `add_worn`, as for anything picked up: a knife pulled out of a
            // trunk comes out as worn as it went in.
            if state.inventory.add_worn(block, 1, arrows.stuck_wear(entity)) > 0 {
                return; // no room: it stays in the tree
            }
            arrows.pull_out(entity);
            Some(items::Taken { block, count: 1, at })
        }
        _ => None,
    };
    let Some(taken) = taken.filter(|taken| taken.count > 0) else {
        return;
    };
    handle.state.lock().unwrap_or_else(|e| e.into_inner()).inventory_dirty = true;
    send_inventory(handle);
    logic::fight::broadcast_near(ctx, taken.at, ServerMessage::PickedUp { by: handle.id, block: taken.block, at: taken.at });
    item_picked_up(ctx, handle.id, taken.block, taken.count);
}

/// **Whether a plant broken by a hand goes straight into the pack** rather
/// than onto the ground: a crop, reaped. Wheat, millet and cotton at every
/// stage a hand can take them, wild wheat, and a bush or a cloudberry picked
/// of its berries.
///
/// A field reaped used to be a field of sheaves on the ground, each to be
/// walked over -- and with walking over gone, each to be bent for: forty
/// stalks of wheat would be eighty gestures for one. A reaper's free hand
/// gathers the stalks the other hand cuts, which is what a harvest is. A
/// full pack still lets them fall where they were cut.
pub(crate) fn reaped_into_the_pack(broken: primitive_shared::types::BlockId) -> bool {
    use primitive_shared::types as t;
    matches!(
        t::block_kind(broken),
        t::BLOCK_WHEAT
            | t::BLOCK_WHEAT_RIPE
            | t::BLOCK_WILD_WHEAT
            | t::BLOCK_MILLET_PLANT
            | t::BLOCK_MILLET_RIPE
            | t::BLOCK_COTTON_PLANT
            | t::BLOCK_COTTON_RIPE
            | t::BLOCK_BERRY_BUSH
            | t::BLOCK_CLOUDBERRY
    )
}

/// **Whether a small thing lying on the ground goes straight into the pack**
/// when it is broken: a pebble of any rock, flint and its flakes, a stick, a
/// nodule of native copper, stream tin or malachite, a shell, a starfish --
/// the things `types::can_rest_on` lays flat on a whole floor.
///
/// Breaking one used to leave the same thing lying as a drop where it had
/// lain as a block, to be bent for again with the pick-up key. A newcomer
/// clicked a pebble, saw a pebble still there, and went on clicking: the
/// owner's friend spent ten minutes "digging out" the stones of a meadow
/// that way. A stone taken off the ground is a stone in the hand -- one
/// gesture, as a harvest is (`reaped_into_the_pack`). A full pack still
/// leaves it lying where it was.
///
/// Rejected: **the pick-up key on the block itself** -- a second gesture
/// for the same act, and the click the newcomer actually makes would still
/// have left a stone lying under the crosshair.
pub(crate) fn picked_into_the_pack(broken: primitive_shared::types::BlockId) -> bool {
    use primitive_shared::types as t;
    let kind = t::block_kind(broken);
    primitive_shared::ground::stands_in_for(t::BLOCK_PEBBLE, kind)
        || matches!(
            kind,
            t::BLOCK_STICK
                | t::BLOCK_FLINT
                | t::BLOCK_FLINT_FLAKE
                | t::BLOCK_NATIVE_COPPER
                | t::BLOCK_SHELL
                | t::BLOCK_STREAM_TIN
                | t::BLOCK_MALACHITE
                | t::BLOCK_STARFISH
        )
}

/// Takes what a reaped plant just dropped -- the stacks `dropped`, which
/// `spawn_block_drop` answered (`Items::take_these`) -- into the reaper's
/// pack, and says it as a pick-up where the plant stood. See
/// `reaped_into_the_pack`.
pub(crate) fn gather_the_harvest(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    dropped: &[primitive_shared::protocol::EntityId],
    at: (i32, i32, i32),
) {
    let taken = {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        items.take_these(dropped, |block, count, damage| count - state.inventory.add_worn(block, count, damage))
    };
    let Some(&(first, _)) = taken.first() else {
        return;
    };
    handle.state.lock().unwrap_or_else(|e| e.into_inner()).inventory_dirty = true;
    send_inventory(handle);
    let middle = (f64::from(at.0) + 0.5, f64::from(at.1) + 0.5, f64::from(at.2) + 0.5);
    logic::fight::broadcast_near(ctx, middle, ServerMessage::PickedUp { by: handle.id, block: first, at: middle });
    for (block, count) in taken {
        item_picked_up(ctx, handle.id, block, count);
    }
}

/// How long the same news about a field waits before it is said again,
/// in seconds. A minute: longer than tilling one field takes, shorter
/// than walking to the next one and back.
pub(crate) const FIELD_NOTE_REPEAT_SECS: f32 = 60.0;

/// What turning a spadeful of earth tells a farmer: the soil, when it is
/// worth naming, and whether water is close enough to keep it wet.
///
/// One line rather than two, so the two facts arrive together and the
/// repeat rule is one comparison. The soil keeps the words it always had,
/// because a player who has read "this is rich soil" a hundred times
/// reads it at a glance. Ordinary soil is still said by saying nothing
/// about it -- most of the world is ordinary.
pub(crate) fn field_note(soil: primitive_shared::worldgen::Fertility, watered: bool) -> primitive_shared::notice::Notice {
    use primitive_shared::notice::Notice;
    use primitive_shared::worldgen::Fertility;
    match (soil, watered) {
        (Fertility::Rich, true) => Notice::RichSoilWatered,
        (Fertility::Rich, false) => Notice::RichSoilDry,
        (Fertility::Poor, true) => Notice::ThinSoilWatered,
        (Fertility::Poor, false) => Notice::ThinSoilDry,
        (Fertility::Ordinary, true) => Notice::SoilWatered,
        (Fertility::Ordinary, false) => Notice::SoilDry,
    }
}

/// Drinking, and the rule every gesture that turns one item into another
/// has to obey: **nothing is spent unless the gesture happened, and the
/// gesture does not happen unless what it produces has somewhere to go.**
#[cfg(test)]
#[path = "drinking_tests.rs"]
mod drinking_tests;

/// A jug keeps what is in it wherever it is, and a barrel can be drunk
/// from by hand -- against the real world, the real container store and
/// the real vitals, rather than against the pure rules
/// (`inventory::jug_room`, `types::barrel_after_drinking`) they are built
/// from, because every bug these features could have is in the doing.
#[cfg(test)]
#[path = "vessel_tests.rs"]
mod vessel_tests;

/// Things set down by hand (`BLOCK_SET_DOWN`), through the calls a player's
/// clicks take, with a real world and a real pack.
#[cfg(test)]
#[path = "set_down_tests.rs"]
mod set_down_tests;

/// Apples come off a tree into the hand with a right click, and out of a
/// tree that is felled -- on the server, through the calls a player's
/// click and a player's axe take, with a real world and a real pack.
#[cfg(test)]
#[path = "picking_tests.rs"]
mod picking_tests;

/// Two players acting on one cell, or on one store, in the same instant:
/// whatever the cell or the store held is paid out once.
#[cfg(test)]
#[path = "one_cell_two_hands_tests.rs"]
mod one_cell_two_hands_tests;

/// **Two hands on one thing of several cells**: a bed, a door, a rack, each
/// paid out once whichever of its cells the two players were at.
#[cfg(test)]
#[path = "one_thing_many_cells_tests.rs"]
mod one_thing_many_cells_tests;
