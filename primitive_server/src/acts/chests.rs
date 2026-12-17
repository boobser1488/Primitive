//! Containers: chests, the hearth's tray, the racks, and everything a
//! gesture inside one can do.
//!
//! A chest is the first thing in this world two players can be inside at
//! once, and every function here is shaped by that: a client is never
//! told "your move succeeded", it is told what the container holds now,
//! and so is everyone else standing at it. `Roles` says what each slot of
//! a container will take, so a shift-click and a drag ask the same
//! question and cannot disagree.

use crate::*;

// ---- chests ----
//
// A chest is the first thing in this world that two players can be
// inside at once, and everything below is shaped by that. The client is
// never told "your move succeeded"; it is told what the chest contains
// now, and so is everyone else standing at it. A snapshot cannot drift,
// and two people taking from the same slot at the same moment end up
// with one of them getting it and both of them seeing that.
//
// What the server checks, every single gesture: that the player has a
// chest open, that the cell still holds one, and that they are still
// near enough to reach it. A client that skips the open, walks away
// mid-gesture, or names a slot that does not exist is asking questions
// this already has answers to -- and the answer is silence.

/// How far a player may be from a chest and still use it.
///
/// The block-editing reach with the same slack a swing gets: the player
/// moves between the click and the message arriving, and a chest that
/// slams shut because you stepped back half a block is a chest nobody
/// keeps anything in.
pub(crate) fn chest_reach(ctx: &Arc<Context>) -> f32 {
    ctx.settings.anticheat.max_reach + 1.5
}

/// Whether a player standing at `from` may use the chest at `at`.
///
/// Both halves matter and they fail differently: out of range means the
/// player walked off, and no chest there means it was broken (possibly
/// by someone else) while the screen was open.
/// Whether a container still stands at `at`: asked by the chest gestures
/// under the chests' lock (`Chests::edit_standing`), the second time, after
/// `chest_in_use` asked it before the lock.
pub(crate) fn still_standing(ctx: &Arc<Context>, at: containers::ChestPos) -> bool {
    ctx.world.cached_block(at.0, at.1, at.2).is_some_and(primitive_shared::types::is_container)
}

pub(crate) fn chest_in_use(ctx: &Arc<Context>, from: (f32, f32, f32), at: containers::ChestPos) -> bool {
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    let (dx, dy, dz) = (centre.0 - from.0, centre.1 - from.1, centre.2 - from.2);
    let distance_squared = dx * dx + dy * dy + dz * dz;
    if !distance_squared.is_finite() || distance_squared > chest_reach(ctx).powi(2) {
        return false;
    }
    // **A thing set down is not a chest to look into**: its store is how it
    // is kept, not a lid. Taken back by hand (`pick_up_set_down`), and a
    // client that asked to open one would be a client moving forty stacks
    // into a knife.
    ctx.world.cached_block(at.0, at.1, at.2).is_some_and(|block| {
        primitive_shared::types::is_container(block) && !primitive_shared::types::is_set_down(block)
    })
}

/// A player asking to open the chest they are looking at.
pub(crate) fn open_chest(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: containers::ChestPos,
) {
    let position = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        state.position
    };
    // **A rack is opened at its anchor**, whichever of its four cells was
    // clicked (`types::rack_anchor`): the frame is one thing, and its
    // contents hang on the ridge rather than in a cell. A lone cell from an
    // older save is its own anchor, so nothing there changes.
    let at = match ctx.world.cached_block(at.0, at.1, at.2) {
        Some(block) if primitive_shared::rack::is_rack(block) => primitive_shared::types::rack_anchor(at, block),
        _ => at,
    };
    if !chest_in_use(ctx, primitive_shared::geometry::narrow(position), at) {
        return;
    }
    unseal_ruin_chest(ctx, at);
    // **Asked before the screen is opened**, so a mod that refuses is a
    // lock rather than a screen that closes itself half a second later.
    // With nothing held, which is why the position was read and the lock
    // let go above.
    let block = ctx.world.cached_block(at.0, at.1, at.2).unwrap_or(0);
    if !container_opened(ctx, handle.id, at, block) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::WillNotOpen });
        return;
    }
    let left = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.open_chest.replace(at)
    };
    // **The one they were at, if they are somehow at another already.** The
    // client shuts its screen before it opens the next (`CloseChest`), so
    // this is nearly always nothing; a lid left up by the message that never
    // came is a chest standing open with nobody at it for ever.
    if let Some(left) = left.filter(|&left| left != at) {
        tell_chest_lid(ctx, left);
    }
    tell_chest_lid(ctx, at);
    send_chest_state(ctx, handle, at);
}

/// What a container at `at` is, and what its fire is doing.
///
/// One function, because the two facts travel together in every message
/// about a container and working them out twice is how a hearth ends up
/// drawn as a chest.
pub(crate) fn describe_container(
    ctx: &Arc<Context>,
    at: containers::ChestPos,
    contents: &primitive_shared::inventory::Inventory,
) -> (
    primitive_shared::protocol::ContainerKind,
    Option<primitive_shared::protocol::HearthState>,
    Option<primitive_shared::protocol::RackState>,
) {
    use primitive_shared::protocol::{ContainerKind, HearthState, RackState};
    let block = ctx.world.cached_block(at.0, at.1, at.2).unwrap_or(0);
    if primitive_shared::rack::is_rack(block) {
        // **Every lock taken and let go before the next.** The tick loop
        // holds the fires, the chests and the racks at once, in that
        // order; this runs on a connection thread, and taking any two of
        // them the other way round would be the deadlock that only
        // happens on a busy server. Nothing here needs two at a time.
        let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
        // The room's smoke first and on its own, for the reason above.
        let room = ctx.wildfire.lock().unwrap_or_else(|e| e.into_inner()).smoke_at(at);
        let (ambient, smoke) = {
            let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
            let ambient = crate::climate::Ambient::of(
                &ctx.world,
                &fires,
                (at.0 as f32 + 0.5, at.1 as f32, at.2 as f32 + 0.5),
                ctx.clock.world_days(),
                weather,
            );
            let smoke = drying::Drying::smoke_at(&ctx.world, &fires, at, ambient.sheltered, room);
            (ambient, smoke)
        };
        let progress = {
            let racks = ctx.drying.lock().unwrap_or_else(|e| e.into_inner());
            racks.progress_at(at)
        };
        // **A frame with nothing on it reports nothing**, because that
        // is what the next step will find as well -- see `Drying::step`,
        // which drops the progress of an empty rack. A frame with a skin
        // on it and a full tray reports how far along that skin is: the
        // wait is kept, and a bar sitting at ninety-nine per cent over
        // the words "the tray is full" is the screen saying exactly what
        // to do about it.
        let on_the_frame = contents.block_in(primitive_shared::rack::HIDE_SLOT);
        let progress = match on_the_frame.and_then(primitive_shared::rack::cures_into) {
            Some(_) => progress,
            None => 0.0,
        };
        return (
            ContainerKind::Rack,
            None,
            Some(RackState {
                progress,
                // **The pace the step will use**, smoke and all
                // (`Drying::pace`), so the minutes under the bar are the
                // smoke's minutes on a smoking rack and not the sun's.
                rate: drying::Drying::pace(
                    &ambient,
                    weather,
                    smoke,
                    on_the_frame.unwrap_or(primitive_shared::types::BLOCK_AIR),
                )
                .rate,
                wet: ambient.getting_wet || (weather.is_wet() && !ambient.sheltered),
                near_fire: ambient.near_fire,
            }),
        );
    }
    // A jug has nothing going on inside it but what is in it: no fire and
    // no weather, so only its kind travels, which is what gives it a
    // one-slot screen rather than forty squares with some seeds in one.
    if primitive_shared::types::opens_as_vessel(block) {
        return (ContainerKind::Vessel, None, None);
    }
    // A bundle or a pot: its squares, and nothing else going on in it.
    if let Some(slots) = primitive_shared::cache::holder_slots(block) {
        return (ContainerKind::Cache { slots: slots as u8 }, None, None);
    }
    let Some(kind) = primitive_shared::hearth::Kind::of(block) else {
        return (ContainerKind::Chest, None, None);
    };
    let (fuel_left, degrees, wet) = {
        let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
        (
            fires.fuel_left(at).unwrap_or(0.0),
            fires.degrees(at),
            fires.is_wet(at),
        )
    };
    let progress = {
        let smelting = ctx.smelting.lock().unwrap_or_else(|e| e.into_inner());
        smelting.progress(at, contents, kind)
    };
    (
        ContainerKind::Hearth(kind),
        Some(HearthState {
            fuel_left,
            progress: progress.fraction(),
            degrees,
            // The heat the batch is held to, from the same function the
            // tick holds it to -- so the line on the gauge is the line.
            needs: progress.needs,
            wet,
        }),
        None,
    )
}

/// Sends one player what is in a chest.
pub(crate) fn send_chest_state(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: containers::ChestPos,
) {
    let inventory = {
        let chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        chests.contents(at)
    };
    let (kind, hearth, rack) = describe_container(ctx, at, &inventory);
    handle.send(ServerMessage::ChestState {
        global_x: at.0,
        global_y: at.1,
        global_z: at.2,
        inventory,
        kind,
        hearth,
        rack,
    });
}

/// Sends it to *everyone* standing at that chest.
///
/// The reason two players can share one: whoever changed it is told the
/// same way everyone else is, so there is one code path and no chance of
/// the mover seeing something the others do not.
pub(crate) fn broadcast_chest_state(ctx: &Arc<Context>, at: containers::ChestPos) {
    // A body's contents are also what it is drawn wearing, and *that* is
    // for everybody who can see it, watching or not. Every gesture that
    // changes what is in a container ends here, which is why it is asked
    // here and not at each of them.
    tell_body_worn(ctx, at);
    // ...and a thing set down is drawn as what is in it, on the same terms
    // -- the rot clock turning a loaf in one ends here too.
    tell_set_down(ctx, at);
    // **Nobody looking, nothing to send.** Asked first because building
    // the message is the expensive half -- a forty-slot snapshot cloned
    // per watcher, and for a rack a climate sample as well -- and the
    // racks call this every two seconds for every frame in a loaded
    // chunk, which is mostly frames nobody is standing at.
    let watched = ctx.registry.handles().iter().any(|handle| {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.open_chest == Some(at)
    });
    if !watched {
        return;
    }
    let inventory = {
        let chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        chests.contents(at)
    };
    let (kind, hearth, rack) = describe_container(ctx, at, &inventory);
    for handle in ctx.registry.handles() {
        let watching = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            state.open_chest == Some(at)
        };
        if watching {
            handle.send(ServerMessage::ChestState {
                global_x: at.0,
                global_y: at.1,
                global_z: at.2,
                inventory: inventory.clone(),
                kind,
                hearth,
                rack,
            });
        }
    }
}

/// Shuts the screen of everyone who has this chest open.
///
/// Called when the block goes. Leaving them looking at a chest that no
/// longer exists is how a player puts something into nothing.
pub(crate) fn close_chest_for_everyone(ctx: &Arc<Context>, at: containers::ChestPos) {
    for handle in ctx.registry.handles() {
        let watching = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.open_chest == Some(at) {
                state.open_chest = None;
                true
            } else {
                false
            }
        };
        if watching {
            handle.send(ServerMessage::ChestClosed);
            container_closed(ctx, handle.id, at);
        }
    }
    // The lid comes down for everyone watching it, which is not the same
    // set: the block may have gone, and then there is nothing to draw a lid
    // on and this says nothing (`tell_chest_lid`).
    tell_chest_lid(ctx, at);
}

/// Which set of slot rules the container at `at` plays by.
///
/// **Three containers, one store.** A chest is forty slots that mean
/// nothing in particular; a hearth is seven that mean something (see
/// `primitive_shared::hearth`); a drying rack is two (see
/// `primitive_shared::rack`). Every gesture below asks this once and
/// then follows one set of rules, which is what stops the third kind of
/// container from being a third copy of the chest code.
///
/// A cell nobody has loaded, or one holding something that is not a
/// container at all, reads as a chest -- the harmless answer: the
/// gesture is refused a moment later by `usable_chest`, which is where
/// "is that still a container" belongs.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Roles {
    Chest,
    /// A dead player's body, or the bones it rots to: a chest's rules,
    /// over a chest's forty and -- when the player died wearing a rucksack
    /// -- the rucksack's compartment after them (`CORPSE_COMPARTMENT`).
    ///
    /// **Its own role rather than a chest with a longer limit**, because the
    /// limit is the whole difference and it has to be refused somewhere. A
    /// chest that accepted square forty-five would be a chest whose client
    /// could put things into squares it never draws; a save edited, or a
    /// cell that was a body and is now a chest, would then be a box with a
    /// hidden back room.
    Body,
    Hearth(primitive_shared::hearth::Kind),
    /// A rack, and which of the two: the larder of two by two or the hide
    /// frame (`rack::Trade`). The slots are the same; what goes on the
    /// frame is not.
    Rack(primitive_shared::rack::Trade),
    /// A set-down jug: one slot, loose goods only, a jug's measure of
    /// them. See `inventory::VESSEL_SLOT`.
    Vessel,
    /// A horse's saddlebags: a chest's rules over `horse::BAGS_SLOTS`
    /// squares. Never read off a cell -- the bags are on a horse, not in the
    /// world -- so `roles_at` never answers it; `horses::with_open_bags`
    /// hands it in.
    Bags,
    /// A cache's bundle or pot, open in its hole: a chest's rules over its
    /// own few squares (`cache::holder_slots`). A square past them is the
    /// back room the body's note warns of.
    Cache(usize),
}

pub(crate) fn roles_at(ctx: &Arc<Context>, at: containers::ChestPos) -> Roles {
    let Some(block) = ctx.world.cached_block(at.0, at.1, at.2) else {
        return Roles::Chest;
    };
    if let Some(kind) = primitive_shared::hearth::Kind::of(block) {
        return Roles::Hearth(kind);
    }
    if let Some(trade) = primitive_shared::rack::Trade::of(block) {
        return Roles::Rack(trade);
    }
    if primitive_shared::types::opens_as_vessel(block) {
        return Roles::Vessel;
    }
    if primitive_shared::types::is_corpse(block) {
        return Roles::Body;
    }
    if let Some(slots) = primitive_shared::cache::holder_slots(block) {
        return Roles::Cache(slots);
    }
    Roles::Chest
}

/// May this block be put into that slot of the container at `at`? See
/// `Roles::accepts`, which is the rule once the world has said which
/// container it is.
///
/// Only a mod asks this of a slot (`api_impl`); the server's own paths hold
/// the `Roles` already. Compiled with the mods, so a phone -- whose server
/// has none -- does not build a function nothing calls.
#[cfg(feature = "mods")]
pub(crate) fn container_accepts(
    ctx: &Arc<Context>,
    at: containers::ChestPos,
    slot: usize,
    block: primitive_shared::types::BlockId,
) -> bool {
    roles_at(ctx, at).accepts(slot, block)
}

impl Roles {
    /// May this block be put into that slot of a container playing by
    /// these rules?
    ///
    /// **A chest takes anything anywhere; a hearth does not, and neither
    /// does a rack.** Nothing goes into a hearth's output slots -- they are
    /// where it puts things, and a player who can fill them can jam the
    /// furnace -- only fuel goes in the fuel slot, and nothing but a skin
    /// goes on a frame. Checked here as well as drawn on the client, for the
    /// reason every other rule in this file is checked here: the client is
    /// a request, not an authority.
    pub(crate) fn accepts(self, slot: usize, block: primitive_shared::types::BlockId) -> bool {
        match self {
            // `CHEST_SLOTS`, not the player's own count: a box in the
            // world stayed forty squares when the pack was halved, and
            // validating against the pack would have made the back half
            // of every chest unreachable -- with everything already in
            // it still there and no way to get it out.
            Roles::Chest => slot < primitive_shared::inventory::CHEST_SLOTS,
            // Up to the end of a rucksack's compartment. A body that has
            // none is forty long, and a move into a square it does not have
            // comes back from `put_in_slot` whole and goes back where it
            // came from -- so the length of the body is the rest of the
            // rule, and it is not a second thing to keep true here.
            Roles::Body => slot < primitive_shared::inventory::CORPSE_SLOTS,
            Roles::Bags => slot < primitive_shared::horse::BAGS_SLOTS,
            Roles::Cache(slots) => slot < slots,
            Roles::Hearth(_) => primitive_shared::hearth::accepts(slot, block),
            Roles::Rack(trade) => primitive_shared::rack::accepts_on(trade, slot, block),
            // One slot, and only what a jug in the hand would take -- the
            // same `jug_room` question, so a jug on a shelf is not a way
            // round the rot clock or round a vessel inside a vessel.
            Roles::Vessel => {
                slot == primitive_shared::inventory::VESSEL_SLOT
                    && primitive_shared::inventory::jug_room(None, block) > 0
            }
        }
    }
}

/// Where a shift-click from the pack should land in a hearth.
///
/// Fuel goes to the fuel slot and everything else to the ingredients,
/// which is the only routing a player would ever want and saves them
/// dragging charcoal to a particular square. `None` for a block a hearth
/// has no use for at all -- an ingot, say -- which then stays in the
/// pack rather than being swallowed by a slot it will never leave.
pub(crate) fn hearth_target(contents: &primitive_shared::inventory::Inventory, block: primitive_shared::types::BlockId) -> Option<std::ops::Range<usize>> {
    use primitive_shared::hearth::{FUEL_SLOT, INPUT_SLOTS};
    if primitive_shared::hearth::is_fuel(block) {
        let fuel = FUEL_SLOT..FUEL_SLOT + 1;
        // ...unless the fuel slot is full of something else, in which
        // case it is an ingredient: charcoal is both, and a hearth with
        // a full fuel slot should still take coal to smelt with.
        match contents.block_in(FUEL_SLOT) {
            None => return Some(fuel),
            Some(held) if held == block => return Some(fuel),
            Some(_) => {}
        }
    }
    Some(INPUT_SLOTS)
}

/// Where a shift-click from the pack should land in a rack.
///
/// The frame, or nowhere. A rack has exactly one slot a player may put
/// anything in and exactly one kind of thing that goes in it, so the
/// gesture is either "put this skin on the frame" or it is not a gesture
/// at all -- and a stone that vanished into a rack would be a stone the
/// player has to fish back out.
pub(crate) fn rack_target(trade: primitive_shared::rack::Trade, block: primitive_shared::types::BlockId) -> Option<std::ops::Range<usize>> {
    use primitive_shared::rack::HIDE_SLOT;
    trade.takes(block).then_some(HIDE_SLOT..HIDE_SLOT + 1)
}

/// Says why a rack refused what was offered to it, **when the reason is that
/// it is the other rack's work** (`rack::refused_for_its_trade`): a skin at
/// the larder, a fish at the frame. Silent for everything else, which is
/// the refusal a stone always got.
pub(crate) fn tell_rack_refused(handle: &Arc<players::PlayerHandle>, roles: Roles, offered: Option<primitive_shared::types::BlockId>) {
    let (Roles::Rack(trade), Some(offered)) = (roles, offered) else {
        return;
    };
    if primitive_shared::rack::refused_for_its_trade(trade, offered) {
        handle.send(ServerMessage::RackRefused { rack: trade });
    }
}

/// One move between a player's pack and the chest they have open.
///
/// `half` is the right-click. `from` and `to` may name either side, so
/// this is also how things are rearranged inside a chest or inside a
/// pack while the screen is up.
pub(crate) fn chest_move(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    from: (Side, u8),
    to: (Side, u8),
    portion: primitive_shared::inventory::Portion,
) {
    // **The saddlebags first**: a player with a horse's bags open is at the
    // bags, and has no chest open (`horses::open_bags` shuts it).
    if horses::with_open_bags(ctx, handle, |pack, bags| {
        container_move(pack, bags, Roles::Bags, (from.0, from.1 as usize), (to.0, to.1 as usize), portion)
    })
    .is_some()
    {
        return;
    }
    let Some(at) = reachable_chest(ctx, handle) else {
        return;
    };
    #[cfg(test)]
    interleave::here("chest_move: the chest was there");
    let (from_side, from_slot) = (from.0, from.1 as usize);
    let (to_side, to_slot) = (to.0, to.1 as usize);
    if from_side == to_side && from_slot == to_slot {
        return;
    }

    // Read once, before either lock: `roles_at` reads the world, and the
    // pure half below must not reach for anything.
    let roles = roles_at(ctx, at);
    // What is being offered to the container, for the one refusal that is
    // said out loud (`tell_rack_refused`). Read before the move, because
    // after it the stack is somewhere else.
    let offered = match (from_side, to_side) {
        (Side::Pack, Side::Chest) => handle.state.lock().unwrap_or_else(|e| e.into_inner()).inventory.block_in(from_slot),
        _ => None,
    };
    let changed = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        // The chest asked for again under its lock (`Chests::edit_standing`):
        // a break between `reachable_chest` and here left this move making a
        // store under air.
        chests
            .edit_standing(at, || still_standing(ctx, at), |chest| {
                container_move(
                    &mut state.inventory,
                    chest,
                    roles,
                    (from_side, from_slot),
                    (to_side, to_slot),
                    portion,
                )
            })
            .unwrap_or(false)
    };

    if changed {
        finish_chest_gesture(ctx, handle, at);
    } else {
        tell_rack_refused(handle, roles, offered);
    }
}

/// The whole of a `ChestMove`, with the world already asked what kind of
/// container this is.
///
/// Pure, so that the rule about which slot may hold what can be tested on
/// two inventories rather than on a server.
pub(crate) fn container_move(
    pack: &mut primitive_shared::inventory::Inventory,
    chest: &mut primitive_shared::inventory::Inventory,
    roles: Roles,
    (from_side, from_slot): (Side, usize),
    (to_side, to_slot): (Side, usize),
    portion: primitive_shared::inventory::Portion,
) -> bool {
    use primitive_shared::inventory::{move_between, split_some_between, Portion};
    // How many a part-move carries, out of the stack it is taken from.
    // `None` is the whole stack, which is not a split: it merges, and it
    // swaps with a different block in the way, where a part refuses one.
    let part = |count: u32| match portion {
        Portion::Whole => None,
        _ => Some(portion.of(count)),
    };
    let allowed = |slot: usize, block: primitive_shared::types::BlockId| roles.accepts(slot, block);
    // **A swap is two moves, and the second one goes into the container
    // too.** Only the first used to be asked: a player lifting supper out
    // of the tray and dropping it on a square of the belt holding sticks
    // got the supper -- and the sticks went into the output tray, which
    // nothing may be put into, and the fire stopped with nowhere to put
    // the next steak. The same on a rack (a stone on the leather peg) and
    // in a jug (an axe inside it). A different block in the way of a move
    // out of a container is fine only if the slot it lands back in takes
    // it; otherwise the gesture does nothing, exactly as a refused drop in
    // does.
    let swap_back_allowed = |target: &primitive_shared::inventory::Inventory| {
        let Some(there) = target.slots().get(to_slot).copied().flatten() else { return true };
        let Some(moving) = chest.slots().get(from_slot).copied().flatten() else { return false };
        // The same food at another quality is a swap, not a merge.
        moving.stacks_with(&there) || (allowed(from_slot, there.block)
            && (roles != Roles::Vessel || there.count <= primitive_shared::inventory::JUG_UNITS))
    };
    match (from_side, to_side) {
        // Within one inventory: the pack's own rules, which
        // already know how to merge, swap and halve.
        (Side::Pack, Side::Pack) => match part(pack.count_in(from_slot)) {
            Some(wanted) => pack.split_some_into(from_slot, to_slot, wanted),
            None => pack.move_or_merge(from_slot, to_slot),
        },
        (Side::Chest, Side::Chest) => {
            // Rearranging inside the container obeys the same
            // rule: sliding ore from an input slot into the
            // output tray is the same jam by another route.
            match chest.block_in(from_slot) {
                Some(block) if allowed(to_slot, block) => {
                    if let Some(wanted) = part(chest.count_in(from_slot)) {
                        chest.split_some_into(from_slot, to_slot, wanted)
                    } else if swap_back_allowed(chest) {
                        chest.move_or_merge(from_slot, to_slot)
                    } else {
                        false
                    }
                }
                _ => false,
            }
        }
        // **Into a set-down jug, all that fits, half or not.**
        // `move_between` would put a whole stack of 128 seeds into
        // the jug's slot, because the store's slot limit is the
        // pack's; the jug's measure is `JUG_UNITS`, and only
        // `pour_into_vessel` knows it. The same pour the jug in the
        // hand gets, so the jug on the shelf is not a bigger jug.
        (Side::Pack, Side::Chest) if roles == Roles::Vessel => {
            to_slot == primitive_shared::inventory::VESSEL_SLOT
                && primitive_shared::inventory::pour_into_vessel(pack, from_slot, chest) > 0
        }
        (Side::Pack, Side::Chest) => {
            // The one gesture a hearth can refuse: what the
            // player is holding has to be something that slot
            // takes. Read before the move, because after it the
            // stack is somewhere else.
            match pack.block_in(from_slot) {
                Some(block) if allowed(to_slot, block) => match part(pack.count_in(from_slot)) {
                    Some(wanted) => split_some_between(pack, from_slot, chest, to_slot, wanted),
                    None => move_between(pack, from_slot, chest, to_slot),
                },
                _ => false,
            }
        }
        (Side::Chest, Side::Pack) => match chest.block_in(from_slot) {
            Some(_) if portion != Portion::Whole => {
                let wanted = portion.of(chest.count_in(from_slot));
                split_some_between(chest, from_slot, pack, to_slot, wanted)
            }
            Some(_) if swap_back_allowed(pack) => {
                move_between(chest, from_slot, pack, to_slot)
            }
            _ => false,
        },
    }
}

/// The shift-click: a whole slot to the other side.
pub(crate) fn chest_quick_move(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    side: Side,
    slot: u8,
) {
    if horses::with_open_bags(ctx, handle, |pack, bags| match side {
        Side::Chest => primitive_shared::inventory::quick_move_between(bags, slot as usize, pack),
        Side::Pack => shift_into_roles(pack, slot as usize, bags, Roles::Bags),
    })
    .is_some()
    {
        return;
    }
    let Some(at) = reachable_chest(ctx, handle) else {
        return;
    };
    let slot = slot as usize;
    let roles = roles_at(ctx, at);
    let changed = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        // Under the lock, for `chest_move`'s reason.
        chests
            .edit_standing(at, || still_standing(ctx, at), |chest| {
                use primitive_shared::inventory::quick_move_between;
                match side {
                    // Out of a container: the same whatever it is. A
                    // shift-click on the output tray is how a player empties
                    // a furnace -- or takes the leather off a rack -- and it
                    // must not be refused because the slot it came from does
                    // not "accept" what is in it.
                    Side::Chest => quick_move_between(chest, slot, &mut state.inventory),
                    // ...and in, routed rather than dropped in the first
                    // slot with room. See `shift_into_roles`.
                    Side::Pack => shift_into_roles(&mut state.inventory, slot, chest, roles),
                }
            })
            .unwrap_or(false)
    };
    if changed {
        finish_chest_gesture(ctx, handle, at);
    } else if side == Side::Pack {
        let offered = handle.state.lock().unwrap_or_else(|e| e.into_inner()).inventory.block_in(slot);
        tell_rack_refused(handle, roles, offered);
    }
}

/// Every stack of one kind across to the other side: the ctrl-click. See
/// `ClientMessage::ChestMoveKind`.
///
/// Each stack goes exactly as its own shift-click would -- out of a
/// container anywhere with room, into one by role -- so this is the same
/// rule as `chest_quick_move` applied to every slot that holds the kind,
/// and a hearth cannot be filled the wrong way round by it.
pub(crate) fn chest_move_kind(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, side: Side, slot: u8) {
    if horses::with_open_bags(ctx, handle, |pack, bags| move_kind(pack, bags, Roles::Bags, side, slot)).is_some() {
        return;
    }
    let Some(at) = reachable_chest(ctx, handle) else {
        return;
    };
    let roles = roles_at(ctx, at);
    let changed = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        // Under the lock, for `chest_move`'s reason.
        chests
            .edit_standing(at, || still_standing(ctx, at), |chest| move_kind(&mut state.inventory, chest, roles, side, slot))
            .unwrap_or(false)
    };
    if changed {
        finish_chest_gesture(ctx, handle, at);
    }
}

/// The whole of a `ChestMoveKind` between a pack and a container: pure, so
/// the chest and the saddlebags share it.
pub(crate) fn move_kind(
    pack: &mut primitive_shared::inventory::Inventory,
    chest: &mut primitive_shared::inventory::Inventory,
    roles: Roles,
    side: Side,
    slot: u8,
) -> bool {
    use primitive_shared::inventory::quick_move_between;
    use primitive_shared::types::block_kind;
    let from: &primitive_shared::inventory::Inventory = match side {
        Side::Chest => chest,
        Side::Pack => pack,
    };
    let Some(kind) = from.block_in(slot as usize).map(block_kind) else {
        return false;
    };
    let mut moved = false;
    // Every square the side being emptied has -- a body's
    // compartment included, for the reason `chest_bulk_move` gives.
    let squares = match side {
        Side::Chest => chest.slots().len(),
        // The pack's own length, rucksack and all: this was `SLOTS`,
        // and a worn rucksack's compartment was skipped.
        Side::Pack => pack.slots().len(),
    };
    for each in 0..squares {
        match side {
            Side::Chest => {
                if chest.block_in(each).map(block_kind) == Some(kind) {
                    moved |= quick_move_between(chest, each, pack);
                }
            }
            Side::Pack => {
                if pack.block_in(each).map(block_kind) == Some(kind) {
                    moved |= shift_into_roles(pack, each, chest, roles);
                }
            }
        }
    }
    moved
}

/// A shift-click from the pack into a container with roles.
///
/// Not `quick_move_between`, which fills the first slot with room --
/// in a hearth that is an input slot, so charcoal shift-clicked at a
/// kiln would go in as an *ingredient* and never be burnt, and in a rack
/// it is the frame, so anything at all would land on it. What a player
/// means by the gesture is "put this where it belongs", and where it
/// belongs is a fact about the block.
pub(crate) fn shift_into_roles(
    pack: &mut primitive_shared::inventory::Inventory,
    slot: usize,
    container: &mut primitive_shared::inventory::Inventory,
    roles: Roles,
) -> bool {
    let Some(stack) = pack.slots().get(slot).copied().flatten() else {
        return false;
    };
    let range = match roles {
        // A chest has no roles at all: the first slot with room is
        // exactly where the player means it to go.
        Roles::Chest | Roles::Body => {
            return primitive_shared::inventory::quick_move_between(pack, slot, container)
        }
        Roles::Hearth(_) => hearth_target(container, stack.block),
        Roles::Rack(trade) => rack_target(trade, stack.block),
        Roles::Bags => Some(0..primitive_shared::horse::BAGS_SLOTS),
        Roles::Cache(slots) => Some(0..slots),
        // A jug's slot, capped at a jug's measure -- `add_within` would
        // cap it at a stack. See the same arm in `chest_move`.
        Roles::Vessel => {
            return primitive_shared::inventory::pour_into_vessel(pack, slot, container) > 0
        }
    };
    let Some(range) = range else {
        return false;
    };
    // `add_worn_within`, carrying the stack's `damage`: this was
    // `add_within`, and a worn pick shift-clicked into a campfire came back
    // out of it new -- and a jug of grain came back empty. See
    // `Inventory::add_worn_within`.
    let left = container.add_worn_within(range, stack.block, stack.count, stack.damage);
    let moved = stack.count - left;
    if moved == 0 {
        return false;
    }
    pack.take_from(slot, moved);
    true
}

/// Everything that fits, in one gesture.
///
/// The loop is here rather than on the client for the reason every
/// other chest gesture is: the client would have to send forty
/// messages, the rate limit exists to refuse exactly that, and a
/// transfer that is half applied is worse than one that is refused. It
/// is also the only version that can be *atomic* -- both sides see one
/// answer, with no window in which the pack and the chest disagree.
///
/// What does not fit stays where it is. A player who asks to store
/// everything and has nine slots' worth of room gets nine slots' worth
/// stored, which is what "store what fits" means and what the button
/// says.
pub(crate) fn chest_bulk_move(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    to_chest: bool,
) {
    if horses::with_open_bags(ctx, handle, |pack, bags| bulk_move(pack, bags, Roles::Bags, to_chest)).is_some() {
        return;
    }
    let Some(at) = reachable_chest(ctx, handle) else {
        return;
    };
    let roles = roles_at(ctx, at);
    let changed = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        // Under the lock, for `chest_move`'s reason.
        chests
            .edit_standing(at, || still_standing(ctx, at), |chest| bulk_move(&mut state.inventory, chest, roles, to_chest))
            .unwrap_or(false)
    };
    if changed {
        finish_chest_gesture(ctx, handle, at);
    }
}

/// The whole of a `ChestBulkMove`: pure, for `move_kind`'s reason.
pub(crate) fn bulk_move(
    pack: &mut primitive_shared::inventory::Inventory,
    chest: &mut primitive_shared::inventory::Inventory,
    roles: Roles,
    to_chest: bool,
) -> bool {
    use primitive_shared::inventory::quick_move_between;
    let mut moved = false;
    // Out of a container, every square it has: TAKE ALL at a body
    // stopped at the fortieth, and the rucksack's compartment after
    // it was the one part of a dead player's things the button
    // did not reach.
    // Into one, the same for the pack: STORE ALL stopped at the fortieth
    // square too, and left a worn rucksack full.
    let squares = if to_chest { pack.slots().len() } else { chest.slots().len() };
    for slot in 0..squares {
        moved |= if to_chest {
            shift_into_roles(pack, slot, chest, roles)
        } else {
            quick_move_between(chest, slot, pack)
        };
    }
    moved
}

/// Folds the part-stacks in an open container together.
///
/// **Not offered for a hearth or a rack**, and the reason is the roles:
/// tidying sorts by block and packs from the top, which would shovel the
/// fuel into an ingredient slot and the results back in with the ore --
/// or slide the leather back onto the frame. Their slots mean things; a
/// chest's are forty of the same.
pub(crate) fn chest_sort(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let Some(at) = reachable_chest(ctx, handle) else {
        return;
    };
    // A body tidies like a chest; `sort_all` keeps its rucksack's
    // compartment on its own side of the seam.
    if !matches!(roles_at(ctx, at), Roles::Chest | Roles::Body) {
        return;
    }
    let changed = {
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        // Under the lock, for `chest_move`'s reason.
        chests.edit_standing(at, || still_standing(ctx, at), |chest| chest.sort_all()).unwrap_or(false)
    };
    if changed {
        broadcast_chest_state(ctx, at);
    }
}

/// The container this player has open, if they can still reach it.
pub(crate) fn reachable_chest(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
) -> Option<containers::ChestPos> {
    let (at, position, dead) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        (state.open_chest?, state.position, state.vitals.is_dead())
    };
    if dead || !chest_in_use(ctx, primitive_shared::geometry::narrow(position), at) {
        // Walked off, died, or someone broke it: shut the screen rather
        // than silently ignoring everything they do at it.
        close_chest_for_everyone(ctx, at);
        return None;
    }
    Some(at)
}

/// What every successful gesture ends with: both sides told what they
/// hold now.
pub(crate) fn finish_chest_gesture(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: containers::ChestPos,
) {
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.inventory_dirty = true;
    }
    send_inventory(handle);
    broadcast_chest_state(ctx, at);
    refresh_rack_block(ctx, at);
}

/// Puts the skin on the rack, or takes it off -- **on the block**.
///
/// A drying rack is drawn as a frame with a hide stretched in it when it
/// has one and as a bare frame when it does not (see
/// `mesh::rack_block`), and which of the two is a bit on the block id
/// (`types::RACK_LOADED`). That bit is what a *chunk* carries, so it is
/// the only part of a container's contents anybody can see from across
/// the camp -- and the whole reason a tannery reads as a tannery rather
/// than as a row of identical frames.
///
/// Called after everything that can change what is on a frame: a
/// player's gesture, and the step that turns a skin into leather. Cheap
/// enough for both -- it compares the two ids and writes nothing when
/// they agree, which is every call but the two that matter.
pub(crate) fn refresh_rack_block(ctx: &Arc<Context>, at: containers::ChestPos) {
    let Some(block) = ctx.world.cached_block(at.0, at.1, at.2) else {
        return;
    };
    if !primitive_shared::rack::is_rack(block) {
        return;
    }
    let contents = {
        let chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        chests.contents(at)
    };
    // **A rack of four cells says what hangs on it in its own bits**
    // (`types::rack_goods`): two a cell, four a column, an index into
    // `rack::HANGING`. The near column shows what was hung and the far one
    // what has come off dry (`rack::columns_showing`), so a player across
    // the camp can see a rack of red strips turn dark from the far end.
    //
    // A lone cell from an older save has nowhere to put four bits and keeps
    // the one it always had: `RACK_LOADED`, "there is a skin on it". A hide
    // frame says one thing more, that the skin has cured and is waiting in
    // the tray (`types::HIDE_CURED`), so a frame is drawn bare only when
    // there is nothing on it to take.
    let whole = primitive_shared::types::rack_whole(at, block, |cell| ctx.world.cached_block(cell.0, cell.1, cell.2));
    #[cfg(test)]
    crate::interleave::here("refresh_rack_block: the cells were read");
    let mut changes = Vec::new();
    if whole {
        let (near, far) = primitive_shared::rack::columns_showing(&contents);
        let anchor = primitive_shared::types::rack_anchor(at, block);
        for (cell, shape) in primitive_shared::types::rack_cells(anchor, primitive_shared::types::block_facing(block)) {
            let column = if primitive_shared::types::rack_is_far(shape) { far } else { near };
            let bits = if primitive_shared::types::rack_is_top(shape) { column >> 2 } else { column & 0b11 };
            let wanted = primitive_shared::types::with_rack_goods(shape, bits);
            // **Only over a cell that still is this rack's, as it was read**
            // (`World::replace_block`). This was a plain write, and a break
            // landing between the read above and here took the four cells
            // and dropped the rack -- and the repaint then wrote all four
            // back with the goods on them: a rack on the ground and the same
            // rack standing. A cell taken since is left as it is.
            let Some(there) = ctx.world.cached_block(cell.0, cell.1, cell.2) else {
                continue;
            };
            if there == wanted || primitive_shared::types::rack_shape(there) != shape {
                continue;
            }
            if !ctx.world.replace_block(cell.0, cell.1, cell.2, there, wanted) {
                continue;
            }
            changes.push(BlockChange { global_x: cell.0, global_y: cell.1, global_z: cell.2, block_id: wanted });
        }
    } else {
        let raw = contents
            .block_in(primitive_shared::rack::HIDE_SLOT)
            .and_then(primitive_shared::rack::cures_into)
            .is_some();
        let cured = contents.block_in(primitive_shared::rack::LEATHER_SLOT).is_some();
        let wanted = primitive_shared::types::hide_frame_showing(block, raw, cured);
        if wanted == block {
            return;
        }
        // Over the frame as it was read, for the four cells' reason above.
        if !ctx.world.replace_block(at.0, at.1, at.2, block, wanted) {
            return;
        }
        changes.push(BlockChange { global_x: at.0, global_y: at.1, global_z: at.2, block_id: wanted });
    }
    if changes.is_empty() {
        return;
    }
    // Through the ordinary broadcast, so the cells are remeshed for
    // everyone who can see them -- the same path a placed block takes.
    broadcast_changes(ctx, changes);
}

/// Forgets how far along a rack was, because the block is gone.
///
/// **The skins are not this function's business any more.** They are in
/// the container store, so breaking a rack spills them exactly the way
/// breaking a chest spills a chest -- see `spill_chest`, which the break
/// path calls first. What is left is the float, and a float against a
/// cell that is now air is a number that would be handed to whatever
/// gets built there next.
pub(crate) fn forget_rack(ctx: &Arc<Context>, at: drying::RackPos) {
    let mut racks = ctx.drying.lock().unwrap_or_else(|e| e.into_inner());
    racks.forget(at);
}

/// Fills a ruin's chest the first time anybody touches it, and never again.
///
/// The generator puts the chest in the terrain, and what is in it is a
/// pure function of the seed and the cell (`worldgen::ruin_chest_loot`);
/// this is where the two meet. **The seal is a world edit**: the chest's
/// own block written back over itself, so from this moment the cell is
/// one somebody has touched and the question is never asked of it again.
/// A chest emptied by a player is therefore empty for good, and a chest a
/// player built never had a seal to break. See the note in
/// `worldgen::ruins` for the two stores this was not put in, and why.
///
/// Called from every door into a chest -- opening it, breaking it (from
/// the connection *before* the cell is overwritten, because afterwards
/// the cell is edited and the chest would spill nothing), and a mod
/// looking inside -- and cheap on all of them: a cell anybody has built
/// or opened stops at the edit lookup, and a chest nowhere near a ruin at
/// one hash and a subtraction.
///
/// Under the chest lock the whole way, so two players opening the same
/// ruin in the same tick cannot both find it sealed and stock it twice.
/// The two files are saved separately, and a crash between them is the
/// one hole: the edit without the contents is a ruin chest found empty,
/// and the contents without the edit are a chest stocked once more --
/// both of them a handful of flint.
pub(crate) fn unseal_ruin_chest(ctx: &Arc<Context>, at: containers::ChestPos) {
    let Some(block) = ctx.world.cached_block(at.0, at.1, at.2) else {
        return;
    };
    if primitive_shared::types::block_kind(block) != primitive_shared::types::BLOCK_CHEST {
        return;
    }
    let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
    if chests.holds_anything(at) || ctx.world.is_edited(at.0, at.1, at.2) {
        return;
    }
    let Some(loot) = primitive_shared::worldgen::ruin_chest_loot(ctx.world.generator(), at) else {
        return;
    };
    // The same chest written over itself, which is what marks it opened --
    // and only over the chest that was read (`World::replace_block`), so a
    // break that landed in between is not answered with loot in a store
    // that no chest stands over.
    if !ctx.world.replace_block(at.0, at.1, at.2, block, block) {
        return;
    }
    chests.edit(at, |inventory| *inventory = loot);
}

pub(crate) fn spill_chest(ctx: &Arc<Context>, at: containers::ChestPos) {
    close_chest_for_everyone(ctx, at);
    // A mod breaking a ruin chest nobody has opened gets what was in it;
    // the player's break unseals before it writes the cell, which this
    // line could not do for it.
    unseal_ruin_chest(ctx, at);
    let Some(contents) = ({
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        chests.take(at)
    }) else {
        return; // an empty chest has nothing stored and nothing to spill
    };

    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    spill_inventory(ctx, &contents, centre);
}

/// Tips a whole inventory out into the world at a point.
///
/// One dropped stack per slot rather than one per block: forty items
/// popping out of a broken chest is fine, five thousand is a server
/// falling over.
///
/// **Never refused by the item cap** (`Items::spawn_kept`). It used to lose
/// a stack at the cap, "the same answer every other drop gets" -- and on a
/// server where anybody can fill the ground by throwing stones, that was a
/// way to make somebody else's chest, or somebody's body, spill into
/// nothing.
pub(crate) fn spill_inventory(
    ctx: &Arc<Context>,
    contents: &primitive_shared::inventory::Inventory,
    at: (f32, f32, f32),
) {
    let now = Instant::now();
    let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
    for stack in contents.slots().iter().flatten() {
        // Worn as it was: a chest full of half-spent tools broken open used
        // to spill a chest full of new ones.
        items.spawn_kept(stack.block, stack.count, stack.damage, primitive_shared::geometry::wide(at), (0.0, 0.0, 0.0), now);
    }
}

/// **Tells everyone who can see this chest whether its lid is up**, which is
/// whether anybody is standing at it right now.
///
/// Called wherever a player's `open_chest` is set or cleared -- opening,
/// closing, dying, respawning, being made to let go, and leaving the server
/// -- and it works the answer out from the registry rather than being told
/// it. That is the whole of what keeps two players at one chest honest: the
/// second to open it changes nothing, and the first to walk away does not
/// shut the lid in the other one's face.
///
/// Only for a chest. A rack, a hearth and a set-down cell are containers by
/// the same messages (`open_chest`) and have no lid to move.
pub(crate) fn tell_chest_lid(ctx: &Arc<Context>, at: containers::ChestPos) {
    let Some(block) = ctx.world.cached_block(at.0, at.1, at.2) else {
        return;
    };
    if primitive_shared::types::block_kind(block) != primitive_shared::types::BLOCK_CHEST {
        return;
    }
    let open = ctx.registry.handles().iter().any(|handle| {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.open_chest == Some(at)
    });
    let (chunk_pos, _, _) = ChunkPos::from_global(at.0, at.2);
    for subscriber in ctx.registry.subscribers(chunk_pos) {
        subscriber.send(ServerMessage::ChestLid { x: at.0, y: at.1, z: at.2, open });
    }
}

/// **The lids standing open in a chunk**, as the messages that say so: one
/// `ChestLid { open: true }` for every chest in it that somebody is at.
///
/// Sent right behind the chunk (`connection`'s chunk pump), for the reason a
/// body's clothes and a pit's pots are: the chunk carries the chest and not
/// who is standing at it, and a client that has only ever heard of a lid by
/// its opening draws it shut -- which was every chest opened before the
/// watcher walked up, and every chest whose chunk was unloaded and loaded
/// again while somebody stood at it (the client forgets a chunk's lids with
/// the chunk, `ChunkManager::forget_bodies`).
///
/// From the players rather than from the chunk's cells: at most one open
/// chest a player, and a server has a handful of players and a chunk has
/// sixteen thousand cells.
pub(crate) fn open_lids_in(ctx: &Arc<Context>, pos: ChunkPos) -> Vec<ServerMessage> {
    let mut open: Vec<containers::ChestPos> = ctx
        .registry
        .handles()
        .iter()
        .filter_map(|handle| handle.state.lock().unwrap_or_else(|e| e.into_inner()).open_chest)
        .filter(|at| ChunkPos::from_global(at.0, at.2).0 == pos)
        .collect();
    // Two players at one chest are one lid.
    open.sort_unstable();
    open.dedup();
    open.into_iter()
        .filter(|at| {
            ctx.world
                .cached_block(at.0, at.1, at.2)
                .is_some_and(|block| primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_CHEST)
        })
        .map(|at| ServerMessage::ChestLid { x: at.0, y: at.1, z: at.2, open: true })
        .collect()
}

/// What a gesture at an open container may put where. Pure halves of
/// `chest_move` and `chest_quick_move`, driven on two inventories.
#[cfg(test)]
#[path = "container_gesture_tests.rs"]
mod container_gesture_tests;

/// Kelp on the rack of two by two, the way a player does it: the screen
/// opened by a click, the frond shifted onto the frame, the sun, and the
/// strip taken off -- through the calls those gestures take, with a real
/// world, so a refusal anywhere on the way is the test going red.
#[cfg(test)]
#[path = "kelp_rack_tests.rs"]
mod kelp_rack_tests;

/// Who hears about a chest's lid: everybody who can see the chest, and
/// nobody who cannot -- both when it moves and when they arrive.
#[cfg(test)]
#[path = "chest_lid_tests.rs"]
mod chest_lid_tests;
