//! A death and what it leaves: the body that holds everything the player
//! carried and wore, the cell it lies in, and the bags a player is shown
//! the way back to.
//!
//! A body has no despawn clock -- it outlasts a restart -- so the rules
//! about where it may lie and what may be stashed in it are the rules
//! about what a player can lose, and they are kept together for that.

use crate::*;

/// Which cell a dead player's body goes into, given a way to look at the
/// world.
///
/// Pure, and takes the world as a closure, because the interesting cases
/// are all *where somebody died* rather than what the server did next:
/// inside a wall, in water, at the bottom of a hole, on the floor of the
/// world. Each of those is a line here and would be a fixture apiece
/// against a real world.
///
/// `look` answering `None` means "not loaded", and that is a refusal
/// rather than "empty": a block written into a chunk nobody has is a
/// block the world will regenerate over.
///
/// Two passes, and their order is the decision. A body lying on the
/// ground is a body you can see from where you respawned; a body hanging
/// in the air over the ravine that killed you is a second death. So a
/// cell with a floor under it wins over a nearer one without, and only
/// when nothing in reach has a floor does the first free cell take it.
pub(crate) fn corpse_cell(
    at: (f32, f32, f32),
    look: impl Fn(i32, i32, i32) -> Option<primitive_shared::types::BlockId>,
) -> Option<(i32, i32, i32)> {
    use primitive_shared::types::{layer_placement, standing_drop, BLOCK_CORPSE, CHUNK_SIZE_Y};

    if !at.0.is_finite() || !at.1.is_finite() || !at.2.is_finite() {
        return None;
    }
    let (x, z) = (at.0.floor() as i32, at.2.floor() as i32);
    let feet = at.1.floor() as i32;

    // The cell they stood in first, then upwards, then the two below.
    // Up before down because the commonest way to die inside a block is
    // to be crushed or drowned in one, and the commonest way to die over
    // a hole is to fall into it -- in both cases the body wants to be
    // where the player can walk back to, not where they cannot.
    let free = |y: i32| -> bool {
        if y < 0 || y >= CHUNK_SIZE_Y as i32 {
            return false;
        }
        look(x, y, z).is_some_and(|here| layer_placement(here, BLOCK_CORPSE).is_some())
    };
    for want_floor in [true, false] {
        for offset in [0, 1, 2, 3, -1, -2] {
            let y = feet + offset;
            if !free(y) {
                continue;
            }
            // **A lip or a slab is a floor** (`types::standing_drop`), and the
            // body lies on its real top (`geometry::standing_rest`). Asked as
            // `has_full_top`, every generated slope -- which is lipped -- had
            // no floor anywhere, and the body went to whatever cell came first.
            if want_floor && !look(x, y - 1, z).is_some_and(|under| standing_drop(under).is_some()) {
                continue;
            }
            return Some((x, y, z));
        }
    }
    None
}

/// Chooses a cell, claims it, and puts `contents` in it -- as one
/// operation, with the chest map held for all three.
///
/// Returns where the body went and whatever would not fit in it.
///
/// ## Why the lock spans the whole of it
///
/// **This was three steps with nothing joining them, and the gap
/// between them destroyed things.** The old shape was: read the world to
/// pick a free cell, write the block into it, take the chest lock,
/// and assign. `World::set_block` answers `true` for any cell in range --
/// it is a write, not a compare-and-swap -- so nothing anywhere in that
/// sequence noticed that somebody else had claimed the cell in between.
///
/// Two players dying in the same cell on the same tick is not exotic: it
/// is a cave-in, a lava flow, a fall down the same shaft, a fight. Both
/// read the cell as free, both wrote the block, and then the second
/// `*inventory = contents` overwrote the first player's pack with the
/// second's. Everything the first player owned stopped existing, with no
/// error anywhere and nothing in the log.
///
/// Holding `chests` across the choice is what closes it. The lock is not
/// protecting the chest map here so much as being *used* as the one lock
/// that serialises the whole gesture -- the world has no lock of its own
/// that spans a read and a write, and inventing a second one would mean
/// two locks taken in an order every future caller has to get right. The
/// hold is a few microseconds of map lookups; the alternative was a
/// compare-and-swap on the world, which is a larger change to the one
/// structure every other system on the server reads through.
///
/// ## Why it merges rather than assigns
///
/// Belt and braces, and cheap. With the lock held the second player will
/// find the cell taken and go elsewhere, so the merge should never have
/// anything to do -- but "should never" is exactly what the old code
/// assumed, and `*inventory = contents` is a statement that *deletes*
/// when the assumption is wrong. `add` cannot delete anything: what does
/// not fit comes back as leftovers and is dropped on the ground by the
/// caller, which is the same fallback a body that could not be placed at
/// all already used.
pub(crate) fn stash_corpse(
    chests: &mut containers::Chests,
    contents: &primitive_shared::inventory::Inventory,
    position: (f32, f32, f32),
    look: impl Fn(i32, i32, i32) -> Option<primitive_shared::types::BlockId>,
    place: impl FnOnce(i32, i32, i32) -> bool,
) -> Option<(containers::ChestPos, primitive_shared::inventory::Inventory)> {
    use primitive_shared::inventory::Inventory;

    let at = corpse_cell(position, &look)?;
    if !place(at.0, at.1, at.2) {
        return None;
    }
    let mut leftovers = Inventory::new();
    chests.edit(at, |inventory| {
        // **Laid in whole when the cell is empty, which is every death
        // there has ever been.** Merging by `add_worn` re-deals: it tops up
        // matching stacks and then fills the first free square, so a pack
        // arranged square by square arrived arranged by nothing -- and a
        // body's rucksack compartment, which `add_worn` into a forty-square
        // box has no squares for, arrived in the body's forty or not at
        // all. An empty cell has nothing an assignment could delete, which
        // is the one objection the note above makes to it.
        if inventory.is_empty() {
            *inventory = contents.clone();
            return;
        }
        // The belt-and-braces merge: make room for a compartment first,
        // so a second body's rucksack is not squeezed into the first's
        // forty and out into the leftovers.
        if contents.has_compartment() && !inventory.has_compartment() {
            let mut grown = primitive_shared::inventory::Inventory::body(true);
            for (square, stack) in inventory.slots().iter().enumerate() {
                if let Some(stack) = *stack {
                    grown.put_in_slot(square, stack);
                }
            }
            *inventory = grown;
        }
        for stack in contents.slots().iter().flatten() {
            // `add_worn`, not `add`: the body a player leaves where they
            // died holds *their* tools, and `add` puts a pristine one in
            // the slot. Dying with three nearly-spent pickaxes and
            // walking back to collect three new ones is a repair bench
            // whose only cost is a respawn.
            let left = inventory.add_worn(stack.block, stack.count, stack.damage);
            if left > 0 {
                leftovers.add_worn(stack.block, left, stack.damage);
            }
        }
    });
    Some((at, leftovers))
}

/// Lays the player's own body where they fell, with everything they were
/// carrying and wearing still on it.
///
/// ## Why a body and not a bag
///
/// This used to leave a backpack (`types::BLOCK_BACKPACK`, which is
/// still defined because old worlds have bags standing in them). The
/// container underneath is unchanged; what changed is what it is, and
/// the reason is that **a bag is an object the world has no opinion
/// about.** It sat there, perfect, for ever. A body is something the
/// world does something to: it rots, on the same clock as every other
/// piece of meat in the game (`logic::carrion`), and at the end of that
/// it is bones holding the half of the kit rot could not touch
/// (`types::BLOCK_REMAINS`). That turns "walk back for your things" from
/// an errand into a decision with a price on either side -- which is the
/// difference between a mechanic and a formality.
///
/// It is also simply what a player expects to find. The bag was a
/// stand-in for the body, and the question "where did I die" was
/// answered by a picture of luggage.
///
/// ## Why a block and not a heap of drops
///
/// Dropping forty stacks on the ground is the obvious answer and it is
/// the wrong one twice over. Items despawn, so a player who dies far
/// from spawn and has to walk back loses everything by arriving late;
/// and forty entities in one cell is the worst case the item system has,
/// produced by the event most likely to happen to several players at
/// once. A block holds its contents forever, costs one cell, and is
/// already the thing this server knows how to store, save, open, share
/// between two players and spill when broken -- see `containers`. The
/// body is a chest with a different picture on it and no recipe.
///
/// ## Why the pack is emptied even if the block cannot be placed
///
/// The one outcome nothing here may produce is a player who respawns
/// carrying their things *and* a body in the world holding them, which is
/// how a death doubles somebody's stock. So the inventory is taken
/// first, and every path after that is about where it ends up; the worst
/// case is the heap of drops this exists to avoid, not a duplication.
///
/// ## The way back
///
/// A body that holds its contents is only half of making a death a
/// trip rather than a loss: the other half is finding it. A player who
/// fell into a ravine at dusk, respawned a kilometre away and walked back
/// through a forest that all looks the same did not lose their things to
/// the death, they lost them to the forest. So the cell goes on the
/// player's list (`remember_bag`) and down the wire to them alone
/// (`ServerMessage::Landmarks`), and the client draws a mark on the map
/// until it is emptied (`forget_recovered_bags`). There used to be a
/// compass to it on the HUD as well; it was taken out, and the way back is
/// read off the map (see the client's `ui::journal`).
///
/// ## Why anyone may open it
///
/// **There is no lock on a body, and there never was one on the bag
/// either.** This is stated again here because it reads like an
/// oversight and is a decision: the alternative was the owner only, for
/// some minutes, then anybody, and it was rejected for three reasons
/// that each decide it alone.
///
/// * **The server is small and the players are friends.** The commonest
///   person to reach a body before its owner is the friend who was
///   standing beside them when they died, and a lock turns "I've got your
///   things" into "I can't touch them, walk back yourself".
/// * **The location is already private.** Only the owner is told where
///   the body is. Somebody else finding it found it -- by being there --
///   which is a thing that happens in a world, not a rule being bent.
/// * **A timer is a number to wait out, not a decision.** A thief who
///   knows the lock lasts ten minutes waits ten minutes; the owner who is
///   eleven minutes away has been given a countdown instead of a reason
///   to hurry.
///
/// What a lock would have cost in machinery -- an owner and a clock per
/// container, saved, checked on every gesture -- is the smaller reason.
/// The rot is the clock this mechanic has, and it runs against the
/// world rather than against the other players.
/// What a body with these things in it is drawn wearing: for each slot, the
/// first garment among its contents that goes there, or `BLOCK_AIR`.
///
/// **Read off the contents, not remembered from the death**, and that is a
/// decision rather than a shortcut. A record of what was worn would be a
/// second thing to save beside the container and a second thing to keep true
/// as it is looted; and a body drawn in a cuirass somebody already took is a
/// body that lies about the one thing a player walking back to it wants to
/// know. The cost is that a spare helmet carried in the pack can be the one
/// drawn -- which is still a helmet that is really there.
///
/// Rejected: the variant bits of `BLOCK_CORPSE`. There are three of them,
/// and a worn set is four block ids.
pub(crate) fn body_worn(
    contents: &primitive_shared::inventory::Inventory,
) -> [primitive_shared::types::BlockId; primitive_shared::equipment::POSITIONS] {
    let mut worn = [primitive_shared::types::BLOCK_AIR; primitive_shared::equipment::POSITIONS];
    // Over what the container actually has rather than over a player's
    // own count: this is a corpse, which is `CHEST_SLOTS` long, and
    // walking a pack's worth of it would miss a helmet that happened to
    // land past the twentieth square.
    for square in 0..contents.slots().len() {
        let Some(block) = contents.block_in(square) else {
            continue;
        };
        // By position, so a body keeps the shirt under its cuirass as well
        // as the cuirass.
        if let Some(at) = primitive_shared::equipment::position_of(block) {
            if worn[at] == primitive_shared::types::BLOCK_AIR {
                worn[at] = block;
            }
        }
    }
    worn
}

/// The `BodyWorn` message for a cell, if a body lies there.
pub(crate) fn body_worn_message(ctx: &Arc<Context>, at: (i32, i32, i32)) -> Option<ServerMessage> {
    let block = ctx.world.cached_block(at.0, at.1, at.2)?;
    if primitive_shared::types::block_kind(block) != primitive_shared::types::BLOCK_CORPSE {
        return None;
    }
    let contents = {
        let chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        chests.contents(at)
    };
    Some(ServerMessage::BodyWorn { x: at.0, y: at.1, z: at.2, worn: body_worn(&contents) })
}

/// Tells everyone who has the chunk what the body at `at` is wearing now.
/// Nothing, if no body lies there.
pub(crate) fn tell_body_worn(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    let Some(message) = body_worn_message(ctx, at) else {
        return;
    };
    let (chunk_pos, _, _) = ChunkPos::from_global(at.0, at.2);
    for subscriber in ctx.registry.subscribers(chunk_pos) {
        subscriber.send(message.clone());
    }
}

/// What a dead player's pack and clothes become as a body, and what is left
/// over to be dropped beside it.
///
/// **Square for square, the rucksack included.** A pack's own forty land on
/// the body's squares of the same number, and a worn rucksack's twenty land
/// in the body's compartment after them (`inventory::CORPSE_COMPARTMENT`),
/// in the same order -- so the body a player walks back to is laid out the
/// way their pack was, rucksack and all. It used to be forty squares
/// whatever was worn, and the rucksack's twenty were dealt into whatever
/// was free and the rest spilled on the ground: nothing was deleted, and a
/// player who had packed their rucksack with care found it in the grass.
///
/// Not `add`, anywhere: `add` merges, and a half-worn axe merged into a
/// fresh one loses its wear.
///
/// **The clothes go last, into the first free square: the body's forty
/// first, then the compartment, then the ground.** Forty squares and five
/// garments only runs out when the pack was full to the last square, and
/// the choice then is between a garment in the rucksack's compartment and a
/// garment on the grass. The compartment wins because it is on the body --
/// the grass is where things go missing, and this function exists so that
/// nothing does. What it costs is a helmet in the rucksack's squares, which
/// is a stranger place for a helmet and still a place the player will look.
/// A body without a compartment keeps the old rule: forty, then the ground.
pub(crate) fn body_from_pack(
    pack: &primitive_shared::inventory::Inventory,
    garments: Vec<primitive_shared::inventory::Stack>,
) -> (primitive_shared::inventory::Inventory, Vec<primitive_shared::inventory::Stack>) {
    use primitive_shared::inventory::{Inventory, BACKPACK_RANGE, CORPSE_COMPARTMENT, SLOTS};
    let mut body = Inventory::body(pack.backpack_open());
    let mut homeless = Vec::new();
    for (square, stack) in pack.slots().iter().enumerate() {
        let Some(stack) = *stack else {
            continue;
        };
        let home = if square < SLOTS {
            Some(square)
        } else if BACKPACK_RANGE.contains(&square) {
            Some(CORPSE_COMPARTMENT.start + (square - BACKPACK_RANGE.start))
        } else {
            // Past a worn rucksack's end: a pack no build makes, found
            // first a free square like a garment is.
            None
        };
        match home {
            Some(home) => homeless.extend(body.put_in_slot(home, stack)),
            None => homeless.push(stack),
        }
    }
    let mut overflow = Vec::new();
    for stack in garments.into_iter().chain(homeless) {
        // In index order, so the body's forty before the compartment --
        // see the note above.
        match (0..body.slots().len()).find(|&square| body.block_in(square).is_none()) {
            Some(free) => overflow.extend(body.put_in_slot(free, stack)),
            None => overflow.push(stack),
        }
    }
    (body, overflow)
}

pub(crate) fn leave_corpse(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    leave_corpse_at(ctx, handle, None);
}

/// [`leave_corpse`], at `at` rather than where the player stands.
///
/// For the one body that is not left where its owner is: a player saved
/// dead with a full pack, joining at the spawn (`profiles::Restored::died_at`).
pub(crate) fn leave_corpse_at(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: Option<(f64, f64, f64)>,
) {
    use primitive_shared::inventory::Inventory;
    use primitive_shared::types::BLOCK_CORPSE;

    // An empty pack leaves nothing behind -- not even a body. Checked
    // before anything is moved: a body with nothing in it is a block the
    // player has to walk back to, break, and find empty, which is worse
    // than no body at all.
    //
    // (A corpse for its own sake, empty, as a marker of where you died,
    // was considered and dropped: the map already marks that, and a world
    // where every bad night leaves a body nobody will ever open is a
    // world littered with rubbish that has to be cleared by hand.)
    let (contents, position, stripped, overflow, yaw) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.inventory.is_empty() && state.equipment.is_empty() {
            return;
        }
        let taken = std::mem::replace(&mut state.inventory, Inventory::new());
        // **What they were wearing is still on the body.** A death that
        // took the pack and left the armour on would make a full iron
        // set the one thing in the world you cannot lose, which is
        // exactly backwards: the armour is the most valuable thing a
        // player owns and losing it is most of what a death costs.
        //
        // Into the same container rather than a second one, because
        // there is nothing about a body that has to know a cuirass was
        // worn rather than carried -- and one container is one thing to
        // walk back to.
        // Every position, both layers: by slot alone the shirt under a
        // cuirass would stay on the dead and be worn again by the living.
        let garments: Vec<primitive_shared::inventory::Stack> = (0..primitive_shared::equipment::POSITIONS)
            .filter_map(|at| state.equipment.take_at(at))
            .collect();
        let stripped = !garments.is_empty();
        state.inventory_dirty = true;
        state.equipment_dirty |= stripped;
        let (body, overflow) = body_from_pack(&taken, garments);
        (body, at.unwrap_or(state.position), stripped, overflow, state.yaw)
    };
    send_inventory(handle);
    if stripped {
        send_equipment(handle);
        refresh_carried_weight(handle);
    }

    // Loaded before anything is decided, for the reason `place_block`
    // gives: reads outside the chunk pump see the cache and nothing
    // else, so an uncached column answers `None` to every question and
    // an edit written into it is an edit the generator will paint over.
    // A player can perfectly well die in a chunk nobody is standing in.
    let (chunk_pos, _, _) = ChunkPos::from_global(position.0.floor() as i32, position.2.floor() as i32);
    if ctx.world.cached(chunk_pos).is_none() {
        let chunk = ctx.world.generate(chunk_pos);
        ctx.world.insert(chunk);
    }
    if !overflow.is_empty() {
        let mut spilled = Inventory::chest();
        for (square, stack) in overflow.into_iter().enumerate() {
            spilled.put_in_slot(square, stack);
        }
        spill_inventory(ctx, &spilled, primitive_shared::geometry::narrow(position));
    }

    // Choosing the cell, claiming it and filling it, all under the one
    // lock. See `stash_corpse` for why that is the fix and not an
    // incidental tidy-up.
    let stashed = {
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        stash_corpse(
            &mut chests,
            &contents,
            primitive_shared::geometry::narrow(position),
            |x, y, z| ctx.world.cached_block(x, y, z),
            // **Laid along its cell, the way the ground round it lets it lie**
            // (`corpse::laid_down`): the box it is walked into is the figure
            // drawn on it, and which way that figure lies is written into the
            // block so every client and this server agree on it.
            |x, y, z| {
                let near = |dx: i32, dy: i32, dz: i32| {
                    ctx.world.cached_block(x + dx, y + dy, z + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
                };
                ctx.world.set_block(x, y, z, primitive_shared::corpse::laid_down(yaw, near))
            },
        )
    };
    let Some((at, leftovers)) = stashed else {
        // Nowhere to put it: buried to the horizon, or at the very top
        // of the world. The heap of drops is the fallback rather than
        // the design, and it is still better than silence.
        spill_inventory(ctx, &contents, primitive_shared::geometry::narrow(position));
        return;
    };
    // Whatever would not fit, which needs a bag already holding
    // something *and* a second body landing in it -- see `stash_corpse`.
    // Drops rather than deletion, on the rule this whole function is
    // built on: the one outcome nothing here may produce is things
    // ceasing to exist.
    if !leftovers.is_empty() {
        spill_inventory(ctx, &leftovers, primitive_shared::geometry::narrow(position));
    }

    let change = BlockChange {
        global_x: at.0,
        global_y: at.1,
        global_z: at.2,
        // What was written, which way it lies and all.
        block_id: ctx.world.cached_block(at.0, at.1, at.2).unwrap_or(BLOCK_CORPSE),
    };
    let (chunk_pos, _, _) = ChunkPos::from_global(at.0, at.2);
    for subscriber in ctx.registry.subscribers(chunk_pos) {
        subscriber.send(ServerMessage::BlockUpdate(change));
    }
    // ...and what the body has on, after the block, so no client is told
    // about clothes on a cell it still thinks is grass.
    tell_body_worn(ctx, at);
    {
        let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
        sim.on_block_changed(at.0, at.1, at.2);
    }
    notify_mechanics(ctx, at.0, at.1, at.2);

    // ...and the way back to it. After the block is in the world and the
    // things are in the block, so the map never marks a cell the tick
    // could find empty and take straight off it again.
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        remember_bag(&mut state.bags, at);
    }
    send_landmarks(ctx, handle);

    if ctx.options.logging {
        say!(ctx.admin.log, 
            "[survival] {}'s body is at ({}, {}, {})",
            handle.username, at.0, at.1, at.2
        );
    }
}

/// How many bodies a player is shown the way back to.
///
/// Four, and it is the oldest that is forgotten. A player who has died
/// four times without going back has given up on the first trip, and a
/// map spotted with ten old graves hides the one they are actually
/// walking to. **The body itself is not touched**: it is still in the
/// world -- as bones by then -- a find for whoever walks past it, which
/// is what a body nobody came back for is.
///
/// The name is the wire's: `ServerMessage::Landmarks` has carried a
/// field called `bags` since before there were bodies, and renaming a
/// protocol field to rename a picture would be a version bump for
/// nothing.
pub(crate) const MAX_BAGS: usize = 4;

/// Puts a body on a player's list, newest last.
///
/// Dying twice in one cell is one mark -- `stash_corpse` merges into a
/// container already there -- so it is one entry, moved to the end
/// rather than listed twice.
pub(crate) fn remember_bag(bags: &mut Vec<(i32, i32, i32)>, at: (i32, i32, i32)) {
    bags.retain(|&bag| bag != at);
    bags.push(at);
    if bags.len() > MAX_BAGS {
        let over = bags.len() - MAX_BAGS;
        bags.drain(..over);
    }
}

/// Whether a body a player was shown is no longer worth walking to.
///
/// `None` is "that chunk is not loaded", and it is *not* gone: the far
/// side of the world is exactly where a body is, and the chunk it lies
/// in is uncached for as long as nobody stands near it. Taking it off
/// the map for that would take every body off the map the moment the
/// player respawned. A cell that is loaded and is no longer anywhere
/// their things could be was broken, burnt or buried; one that still is
/// and holds nothing has been emptied -- by the owner or by anybody, see
/// `leave_corpse`.
///
/// **Three blocks count as "their things could be in there", and none of
/// the three is padding.** The body becomes bones where it lies
/// (`BLOCK_CORPSE` -> `BLOCK_REMAINS`, two days, `logic::carrion`), and
/// the mark has to survive that: forgetting a grave the moment it rots
/// would take it off the map at exactly the hour the player is hurrying
/// to it, and they would be walking to a cell the client no longer
/// draws. The backpack is the third because worlds saved before this
/// have bags standing in them and profiles listing where they are --
/// dropping it here would clear every old bag off every old map on the
/// first tick after the update.
pub(crate) fn bag_is_gone(block: Option<primitive_shared::types::BlockId>, holds_anything: bool) -> bool {
    use primitive_shared::types::{block_kind, is_corpse, BLOCK_BACKPACK};
    match block {
        None => false,
        Some(block) => {
            let still_somewhere_their_things_are =
                is_corpse(block) || block_kind(block) == BLOCK_BACKPACK;
            !still_somewhere_their_things_are || !holds_anything
        }
    }
}

/// Tells a player where the spawn and their bodies are.
pub(crate) fn send_landmarks(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let spawn = ctx.world.spawn_point();
    let bags = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.bags.clone()
    };
    handle.send(ServerMessage::Landmarks {
        spawn: (spawn.0.floor() as i32, spawn.1.floor() as i32, spawn.2.floor() as i32),
        bags,
    });
}

/// Takes the bodies that have been emptied or lost off a player's list.
///
/// **Asked every tick rather than hooked into every way a body can go.**
/// One is emptied by a take-all, by forty single moves, by breaking it,
/// by a fire, by a cave-in, by a mod; a hook in each is a map that marks
/// an empty cell forever the day somebody adds a seventh. The
/// question is a lock, an empty check and -- only for a player who has a
/// body out there -- a map lookup per mark, twenty times a second.
///
/// The player's lock is let go before the chest map is taken, which is
/// the order `leave_corpse` takes them in.
pub(crate) fn forget_recovered_bags(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let bags = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.bags.is_empty() {
            return;
        }
        state.bags.clone()
    };
    let gone: Vec<(i32, i32, i32)> = {
        let chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        bags.into_iter()
            .filter(|&at| bag_is_gone(ctx.world.cached_block(at.0, at.1, at.2), chests.holds_anything(at)))
            .collect()
    };
    if gone.is_empty() {
        return;
    }
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.bags.retain(|bag| !gone.contains(bag));
    }
    send_landmarks(ctx, handle);
}

#[cfg(test)]
mod body_worn_tests {
    use primitive_shared::equipment::Slot;
    use primitive_shared::inventory::{Inventory, Stack};
    use primitive_shared::types::*;

    /// **A body is drawn in what is on it, slot by slot, and in nothing that
    /// is not.** A pack of a pick, a helmet and boots is a body in a helmet
    /// and boots with bare legs and chest; the first helmet of two is the one
    /// drawn, so the picture does not flicker between them as the pack is
    /// sorted; and a body emptied of its clothes is a bare body.
    #[test]
    fn a_body_wears_the_first_garment_for_each_slot_that_is_in_it() {
        let mut contents = Inventory::new();
        contents.put_in_slot(0, Stack::new(BLOCK_STONE_PICKAXE, 1));
        contents.put_in_slot(3, Stack::new(BLOCK_IRON_HELM, 1));
        contents.put_in_slot(5, Stack::new(BLOCK_BRONZE_HELM, 1));
        contents.put_in_slot(9, Stack::new(BLOCK_LEATHER_BOOTS, 1));
        let worn = super::body_worn(&contents);
        assert_eq!(worn[Slot::Head.index()], BLOCK_IRON_HELM);
        assert_eq!(worn[Slot::Feet.index()], BLOCK_LEATHER_BOOTS);
        assert_eq!(worn[Slot::Chest.index()], BLOCK_AIR);
        assert_eq!(worn[Slot::Legs.index()], BLOCK_AIR);
        assert_eq!(super::body_worn(&Inventory::new()), [BLOCK_AIR; primitive_shared::equipment::POSITIONS]);
    }

    /// **A rucksack is on the body too, and it is drawn on the back.**
    /// A death takes the pack and leaves the armour (`leave_corpse`); a
    /// rucksack is neither armour nor loose cargo, and the reason it is
    /// here is that the body a player walks back to has to look like the
    /// player who died. It is also the reason `body_worn` walks the
    /// whole container: a corpse is `CHEST_SLOTS` long, and a rucksack
    /// that landed past a pack's worth of squares would be invisible.
    #[test]
    fn a_body_that_was_wearing_a_rucksack_is_drawn_still_wearing_it() {
        let mut contents = Inventory::chest();
        let last = primitive_shared::inventory::CHEST_SLOTS - 1;
        contents.put_in_slot(last, Stack::new(BLOCK_RUCKSACK, 1));
        let worn = super::body_worn(&contents);
        assert_eq!(worn[Slot::Back.index()], BLOCK_RUCKSACK);
        assert_eq!(worn[Slot::Chest.index()], BLOCK_AIR, "a bag is not a cuirass");
    }
}

#[cfg(test)]
#[path = "rucksack_tests.rs"]
mod rucksack_tests;

/// Where a dead player's things end up.
///
/// The body goes into a cell chosen from where they fell, and every
/// interesting case is a *place to die* rather than anything the server
/// does afterwards -- which is why the chooser takes the world as a
/// closure and this needs no fixture.
/// The way back to a body: what goes on the list and what comes off it.
#[cfg(test)]
#[path = "way_back_tests.rs"]
mod way_back_tests;

#[cfg(test)]
#[path = "corpse_tests.rs"]
mod corpse_tests;

/// A death, from the blow to the bones, on a real server.
///
/// The unit tests above are about *where* a body goes and what the map
/// does with it; this is the whole gesture through the code a player's
/// death actually runs: the pack emptied, the block written, the
/// container filled, the mark sent, the carrion pass finding it, and two
/// days later the soft half gone and the iron still there.
#[cfg(test)]
#[path = "dying_tests.rs"]
mod dying_tests;

#[cfg(test)]
mod saddlebag_rot_tests {
    use super::butchering_tests::{a_hunter, FLOOR};
    use super::*;
    use primitive_shared::types::BLOCK_COOKED_MEAT;

    /// **A horse is not a larder.** The rot clock walked the packs, the
    /// chests, the ground and the kills, and never the saddlebags: meat
    /// carried on a horse kept for ever.
    #[test]
    fn meat_in_a_horses_saddlebags_goes_off_as_it_would_in_a_chest() {
        let (ctx, _handle, _rx) = a_hunter();
        let horse = {
            let mut animals = ctx.animals.lock().unwrap();
            let horse = animals.spawn(primitive_shared::animals::Species::Horse, (4.5, FLOOR as f32 + 1.0, 4.5)).expect("a horse");
            let mut bags = primitive_shared::inventory::Inventory::new();
            assert_eq!(bags.add(BLOCK_COOKED_MEAT, 4), 0);
            let keep = primitive_shared::husbandry::Keeping { trust: 1.0, tame: true, ..Default::default() };
            animals.put_keeping(horse, keep, Some(primitive_shared::horse::Gear { saddle: true, bags: Some(bags), rides: 0 }));
            horse
        };
        let day = ctx.clock.day_length_seconds();
        let seconds = logic::rot::Rot::step_seconds(day) * (primitive_shared::food::ROT_STEPS_PER_DAY as f32 * 2.0 + 1.0);
        let mut rot = logic::rot::Rot::new();
        for _ in 0..(seconds.ceil() as u32) {
            rot.pass(&ctx, 1.0);
        }
        let bags = ctx.animals.lock().unwrap().gear(horse).and_then(|g| g.bags).expect("the bags went");
        let meat = bags.slots().iter().flatten().next().expect("the meat went");
        assert_ne!(meat.block, BLOCK_COOKED_MEAT, "two days in the saddlebags and the meat is as it went in");
    }
}
