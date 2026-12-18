//! What the server does with animals between the herd and the player:
//! the dung they leave, the haystack they eat, a player tending one, a
//! player hitting one, the carcass that is left and the butchering of it
//! (on the ground or in the pack), the rats that come to a larder, and the
//! animals a test world is stocked with.
//!
//! The herd itself -- where animals walk and why -- is `logic::animals`.
//! This module is the other side of `animals::Edit`: what an animal does
//! to the world, applied by the one owner of the world.
//!
//! `butchering_tests` also holds the world-and-a-player harness
//! (`a_hunter`, `hold`, `on_the_ground`, `errors`, `FLOOR`) the other
//! gesture tests stand on, which is why it is `pub(crate)`.

use crate::*;

/// The hour a saved world was left at, if it kept one.
///
/// `None` for a world saved before this existed, which is every world
/// there was until now: that reads as "no opinion", and the caller
/// falls back to the setting a new world starts at. An unreadable or
/// nonsensical file reads the same way rather than refusing to open the
/// world -- a corrupted clock is not worth a save nobody can get into.
/// The clock file holds the world's age in days, hour in the fraction
/// -- unwrapped, so the seasons survive a restart. A file written before
/// the calendar existed holds a bare hour, which reads as day zero.
/// **The test world's animals**: the paddock's broken horses and one of
/// every land animal in the menagerie (`showcase::paddock_horses`,
/// `showcase::menagerie`), put down kept and parked (`Animals::park_kept`).
/// Answers how many were put down.
///
/// **Per species, and only for a species nobody keeps.** The chests' rule
/// is "only when the store is empty", and for animals that rule is wrong in
/// both directions: a herd file holding one sheep a player tamed would have
/// stopped the horses ever arriving, and a menagerie restocked on every
/// start would breed a second wolf into its pit each time the world opened.
/// So the paddock is filled when there is no kept horse anywhere, and a pit
/// when there is no kept animal of its kind: a player who rode every horse
/// off and lost them gets a paddock again, and one who kept them has theirs.
///
/// **Tame, all of them, and that is a bookkeeping word for most.** Taming
/// files an animal under the kept ceiling (`MAX_KEPT`) rather than the
/// meadow's (`MAX_ANIMALS`), so twenty-seven pits do not use up the wild
/// animals a player meets on the walk out; and it is what parks a kept
/// animal rather than forgetting it when nobody is near. What a wolf *does*
/// is unchanged -- only the horse, the sheep and the boar have a mind for
/// people as keepers (`tend_thought`) -- so a "tame" wolf in its pit is a
/// wolf, and the pit is what holds it. Unfed, each goes wild again over a
/// few days, as any kept animal does; the next start puts its kind back.
pub(crate) fn stock_the_test_world_animals(herd: &mut animals::Animals, today: f32) -> usize {
    use primitive_shared::animals::Species;
    use primitive_shared::husbandry::Keeping;
    let kept_at = |at: (f32, f32, f32)| Keeping {
        trust: 1.0,
        tame: true,
        home: Some(at),
        hunger: 0.0,
        well_fed: primitive_shared::husbandry::WELL_FED_DAYS,
        ..Keeping::wild()
    };
    let mut stocked = 0;
    if herd.kept_of(Species::Horse) == 0 {
        for horse in primitive_shared::showcase::paddock_horses() {
            let gear = primitive_shared::horse::Gear {
                saddle: horse.saddled,
                bags: horse.bags.then(primitive_shared::inventory::Inventory::new),
                rides: 0,
            };
            herd.park_kept(Species::Horse, horse.at, horse.yaw, kept_at(horse.at), Some(gear), today);
            stocked += 1;
        }
    }
    for (species, at) in primitive_shared::showcase::menagerie() {
        if herd.kept_of(species) > 0 {
            continue;
        }
        let id = herd.park_kept(species, at, 0.0, kept_at(at), None, today);
        if species == Species::Ostrich {
            herd.give_nest(id, primitive_shared::showcase::ostrich_nest(), true);
        }
        stocked += 1;
    }
    stocked
}

/// Leaves a pat of dung beside a player who is due, if there is anywhere to
/// put one.
///
/// **Beside the feet, never under them.** A block written into the cell a
/// player is standing in is a body inside a block, which the collider pushes
/// out of and the anticheat then corrects -- a jolt for something that should
/// pass unnoticed. A neighbouring cell of air over ground that holds a roof
/// (`blocks_the_sky`, so not water, a fire or a doorway) is enough; with none,
/// nothing is left and the debt waits for the next survey.
pub(crate) fn leave_dung(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, feet: (i32, i32, i32)) {
    use primitive_shared::types::{blocks_the_sky, is_air, BLOCK_DUNG};
    let spot = [(1, 0), (0, 1), (-1, 0), (0, -1)].into_iter().map(|(dx, dz)| (feet.0 + dx, feet.1, feet.2 + dz)).find(|&(x, y, z)| {
        ctx.world.cached_block(x, y, z).is_some_and(is_air)
            && ctx.world.cached_block(x, y - 1, z).is_some_and(blocks_the_sky)
    });
    let Some(at) = spot else {
        return;
    };
    if !ctx.world.set_block(at.0, at.1, at.2, BLOCK_DUNG) {
        return;
    }
    broadcast_block(ctx, at, BLOCK_DUNG);
    handle.state.lock().unwrap_or_else(|e| e.into_inner()).vitals.went();
}

/// Leaves a pat of dung beside a kept animal standing at `feet`.
///
/// **`leave_dung`'s rule, and for its reason**: beside the feet, on ground
/// that holds a roof, never in the cell the body is in -- there it would be
/// an animal standing inside a block. With nowhere to put it, nothing is
/// left: a flock packed wall to wall in a pen of bare stone is a pen with
/// nowhere to foul, and that is not worth a special case.
///
/// **This is the dung the field was waiting for** (`manure_the_furrow_under`):
/// a pen put on a tired strip for a few days leaves it dunged where the flock
/// stood, and the pats are cleared into the furrows. Rejected: dung as an
/// item carried from the pen, for `BLOCK_DUNG`'s reason -- carried muck is a
/// way to foul somebody's house.
pub(crate) fn lay_animal_dung(ctx: &Arc<Context>, feet: (f64, f64, f64)) {
    use primitive_shared::types::{blocks_the_sky, is_air, BLOCK_DUNG};
    let (x, y, z) = (feet.0.floor() as i32, feet.1.floor() as i32, feet.2.floor() as i32);
    let spot = [(1, 0), (0, 1), (-1, 0), (0, -1)].into_iter().map(|(dx, dz)| (x + dx, y, z + dz)).find(|&(x, y, z)| {
        ctx.world.cached_block(x, y, z).is_some_and(is_air)
            && ctx.world.cached_block(x, y - 1, z).is_some_and(blocks_the_sky)
    });
    let Some(at) = spot else {
        return;
    };
    if ctx.world.set_block(at.0, at.1, at.2, BLOCK_DUNG) {
        broadcast_block(ctx, at, BLOCK_DUNG);
    }
}

/// One bite out of the haystack at `at`: a stack of one fewer, and nothing
/// once the last is eaten (`types::haystack_holding`). A cell that is not a
/// stack any more -- broken between the step and now -- is left alone; the
/// sheep ate from a stack that was there when it ate.
/// Is this a piece of meat a fox would take? Anything the diet counts as
/// meat (`food::Group::Meat`): raw or cooked, dried or salted, a fish or a
/// haunch. A fox is not particular.
pub(crate) fn is_meat(block: primitive_shared::types::BlockId) -> bool {
    primitive_shared::food::group(block) == Some(primitive_shared::food::Group::Meat)
}

/// Writes what an animal did to a cell (`animals::Edit`), with the broadcast
/// and the wake-up every other edit gets -- the water beside a new stick of
/// dam has to be re-examined, or the flow runs on past it until something
/// else nearby moves.
///
/// **Each edit checks the cell again**, because the animal decided on the
/// last thought and the world may have moved since: a stick is laid only on
/// water, a bush is stripped only while it has berries, a carcass is gnawed
/// only while there is a carcass.
pub(crate) fn apply_animal_edit(ctx: &Arc<Context>, edit: logic::animals::Edit) {
    use logic::animals::Edit;
    use primitive_shared::types::{block_kind, is_carcass, is_liquid, BLOCK_AIR, BLOCK_BARE_BUSH, BLOCK_BEAVER_DAM, BLOCK_BERRY_BUSH, BLOCK_WILD_HIVE};
    let (at, next) = match edit {
        // **A stick on moving water.** The water in the cell goes with the
        // cell, as it does under a stone dropped into a lake or a trap set in
        // a stream (`types::BLOCK_FISH_TRAP`): at most one cell's worth, on
        // a front that is thin because it is moving.
        Edit::Dam(at) => {
            if !ctx.world.cached_block(at.0, at.1, at.2).is_some_and(is_liquid) {
                return;
            }
            (at, BLOCK_BEAVER_DAM)
        }
        Edit::Forage(at) => match ctx.world.cached_block(at.0, at.1, at.2) {
            Some(block) if block_kind(block) == BLOCK_BERRY_BUSH => (at, BLOCK_BARE_BUSH),
            Some(block) if block_kind(block) == BLOCK_WILD_HIVE => {
                let honey = primitive_shared::bees::honey_in(block);
                if honey == 0 {
                    return;
                }
                (at, primitive_shared::bees::with_honey(block, honey - 1))
            }
            _ => return,
        },
        // **A cut's worth gone** from a carcass nobody came back for: the
        // stage moves on as if a knife had taken it, and what came off is in
        // the fox. The last cut takes the carcass away.
        Edit::Gnaw(at) => {
            let Some(block) = ctx.world.cached_block(at.0, at.1, at.2).filter(|&b| is_carcass(b)) else {
                return;
            };
            let Some(species) = primitive_shared::animals::Species::of_carcass(block) else {
                return;
            };
            let next = primitive_shared::animals::butchering_stage(block) + 1;
            if next >= species.butchering().len() {
                (at, BLOCK_AIR)
            } else {
                (at, primitive_shared::animals::carcass_at_stage(species, next))
            }
        }
        // **A squirrel's cache**, in an empty cell over earth: a scuff of
        // leaves the cell above the ground, which is what a player finds. A
        // cell somebody has built in since is nobody's cache.
        Edit::Cache(at) => {
            let empty = ctx.world.cached_block(at.0, at.1, at.2) == Some(BLOCK_AIR);
            let earth = ctx.world.cached_block(at.0, at.1 - 1, at.2).is_some_and(primitive_shared::types::is_collidable);
            if !empty || !earth {
                return;
            }
            (at, primitive_shared::types::BLOCK_SQUIRREL_CACHE)
        }
        // ...dug up again by its squirrel, and eaten: only if it is still
        // there -- a player who robbed it first has the nuts.
        Edit::Dig(at) => {
            if !ctx.world.cached_block(at.0, at.1, at.2).is_some_and(|b| block_kind(b) == primitive_shared::types::BLOCK_SQUIRREL_CACHE) {
                return;
            }
            (at, BLOCK_AIR)
        }
        // **An ostrich's scrape with its clutch**, on the cell the flock arrived
        // in, if it is still empty ground.
        Edit::Nest(at, eggs) => {
            let empty = ctx.world.cached_block(at.0, at.1, at.2) == Some(BLOCK_AIR);
            let ground = ctx.world.cached_block(at.0, at.1 - 1, at.2).is_some_and(primitive_shared::types::is_collidable);
            if !empty || !ground {
                return;
            }
            (at, primitive_shared::types::ostrich_nest(eggs))
        }
    };
    if ctx.world.set_block(at.0, at.1, at.2, next) {
        ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
        broadcast_block(ctx, at, next);
        ctx.falling.lock().unwrap_or_else(|e| e.into_inner()).on_block_changed(at.0, at.1, at.2);
        notify_mechanics(ctx, at.0, at.1, at.2);
    }
}

pub(crate) fn bite_the_haystack(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    use primitive_shared::types::{hay_in_stack, haystack_holding};
    if ctx.world.cached_block(at.0, at.1, at.2).and_then(hay_in_stack).is_none() {
        return;
    }
    // **A column of stacks is eaten from its top.** A stack is as tall as
    // the hay left in it (`types::block_layers`), and a stack on a stack --
    // two high is how the showcase builds them -- does not come down into
    // the eighths a bite leaves under it, because a stack is not a drift
    // (`types::adds_to_its_layers`). A bite out of the lower one would hang
    // the upper over a gap that grew a day at a time. The animal reached
    // for the stack it stands at; the bite comes off the top of that
    // stack's column, and the bottom stack is the last to go.
    let mut at = at;
    while ctx.world.cached_block(at.0, at.1 + 1, at.2).and_then(hay_in_stack).is_some() {
        at.1 += 1;
    }
    let Some(left) = ctx.world.cached_block(at.0, at.1, at.2).and_then(hay_in_stack) else {
        return;
    };
    let next = haystack_holding(left.saturating_sub(1));
    if ctx.world.set_block(at.0, at.1, at.2, next) {
        ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
        broadcast_block(ctx, at, next);
        // The last bite leaves air, and whatever stood on the stack falls.
        ctx.falling.lock().unwrap_or_else(|e| e.into_inner()).on_block_changed(at.0, at.1, at.2);
        notify_mechanics(ctx, at.0, at.1, at.2);
    }
}

/// A right click on an animal with something to tend it with
/// (`ClientMessage::TendAnimal`): the animal decides (`Animals::tend`), and
/// the pack pays for what it decided -- one feed, the knife's wear and the
/// wool, a bowl for a bowl of milk.
///
/// **The pack is checked for room before the animal is asked**, for the wool
/// and the milk: a fleece taken off a sheep into a full pack would be wool
/// lost, and the sheep would be bare for three days for nothing.
pub(crate) fn tend_animal(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    target: primitive_shared::protocol::EntityId,
) {
    use primitive_shared::types::{block_kind, is_knife, BLOCK_BOWL, BLOCK_BOWL_MILK, BLOCK_WOOL};
    // **A knife on a horse takes its tack off** (`Animals::unbuckle`). Its
    // own way before the wool's room is checked below: the pack is asked a
    // different question -- room for the bags and their load, not for a
    // fleece -- and a pack full of wool is no reason a saddle cannot come off.
    let knife = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.inventory.block_in(state.selected_slot).is_some_and(is_knife)
    };
    if knife && ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).horse_at(target).is_some() {
        horses::unbuckle(ctx, handle, target);
        return;
    }
    let (eye, held, slot) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        let eye = (
            state.position.0,
            state.position.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT),
            state.position.2,
        );
        let slot = state.selected_slot;
        let held = state.inventory.block_in(slot);
        let room = match held {
            Some(h) if is_knife(h) => state.inventory.has_room_for(BLOCK_WOOL, primitive_shared::husbandry::FLEECE_WOOL),
            // The milk goes where the bowl was if it was the last one, and
            // needs a slot of its own otherwise.
            Some(h) if block_kind(h) == BLOCK_BOWL => {
                state.inventory.count_in(slot) == 1 || state.inventory.has_room_for(BLOCK_BOWL_MILK, 1)
            }
            // **A jug with grain in it** is the same `BLOCK_JUG` id as an
            // empty one (its goods are in its wear), so it is asked of the
            // stack before the ewe is: asked after, a jug of seed held to her
            // would spend the day's milking on nothing.
            Some(h) if primitive_shared::dairy::milks_into(h) => {
                let grain = state
                    .inventory
                    .slots()
                    .get(slot)
                    .copied()
                    .flatten()
                    .is_some_and(|stack| primitive_shared::inventory::jug_contents(&stack).is_some());
                if grain {
                    drop(state);
                    handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::JugNotEmpty });
                    return;
                }
                true
            }
            _ => true,
        };
        if !room {
            drop(state);
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PackFull });
            return;
        }
        (primitive_shared::geometry::narrow(eye), held, slot)
    };
    let tended = {
        let mut animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
        animals.tend(target, eye, held)
    };
    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
    match tended {
        animals::Tended::Refused(why) => {
            drop(state);
            handle.send(ServerMessage::Notice { what: why });
            return;
        }
        animals::Tended::Fed { gentled, tamed } => {
            state.inventory.take_from(slot, 1);
            if gentled {
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::HorseTakesFood });
            }
            // The feed that tamed it is said: see `Notice::AnimalTamed`.
            if tamed {
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::AnimalTamed });
            }
        }
        // The saddle or the bags in the hand went onto the horse.
        animals::Tended::Saddled | animals::Tended::Bagged => {
            state.inventory.take_from(slot, 1);
        }
        animals::Tended::Shorn(wool) => {
            state.inventory.wear_tool(slot);
            state.inventory.add(BLOCK_WOOL, wool);
        }
        // **Into a jug**: the same jug one milking fuller, in its own slot (a
        // jug is one to a slot). That it holds no grain was asked before
        // the ewe was.
        animals::Tended::Milked if held.is_some_and(primitive_shared::dairy::milks_into) => {
            if let Some(Ok(fuller)) = held.map(primitive_shared::dairy::jug_after_milking) {
                state.inventory.retype_slot(slot, fuller);
            }
        }
        animals::Tended::Milked => {
            if state.inventory.count_in(slot) == 1 {
                state.inventory.retype_slot(slot, BLOCK_BOWL_MILK);
            } else {
                state.inventory.take_from(slot, 1);
                state.inventory.add(BLOCK_BOWL_MILK, 1);
            }
        }
    }
    state.inventory_dirty = true;
    drop(state);
    send_inventory(handle);
}

/// Digs a pat of dung cleared from `at` into the furrow under it, if there is
/// one: the furrow is dressed, exactly as ash dresses it
/// (`wildfire::dressed`), and a tired one is rested by the same stroke.
///
/// **Muck is what a field was fed with before anything else was**, and the
/// dung already existed with nothing to do (`types::BLOCK_DUNG`). It stays
/// no item -- carrying it about would be a way to foul somebody's house --
/// so the only dung a field gets is dung dropped on it, and a body that is
/// due waits for the open air (`comfort::goes_now`). Where a player goes is
/// now a choice with a use: the fallow strip beside the wheat, rather than
/// the doorstep, where it is filth to everybody's comfort.
///
/// Rejected: dung fertilising the ground it lies on by itself, on a clock.
/// It would be a second fallow timer beside the one the furrow already has,
/// and a pat nobody clears is filth that nobody chose to put to use.
pub(crate) fn manure_the_furrow_under(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    let below = (at.0, at.1 - 1, at.2);
    let Some(ground) = ctx.world.cached_block(below.0, below.1, below.2) else {
        return;
    };
    // ...or into a pot it was lying on: two doses of feed
    // (`garden::dose`), the richest a pot is given -- and the one a pot
    // stood in a pen for a few days earns.
    let Some(field) = primitive_shared::wildfire::dressed(ground).or_else(|| {
        primitive_shared::garden::fed(ground, primitive_shared::garden::dose(primitive_shared::types::BLOCK_DUNG)?)
    }) else {
        return;
    };
    if !ctx.world.set_block(below.0, below.1, below.2, field) {
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    notify_mechanics(ctx, below.0, below.1, below.2);
    broadcast_block(ctx, below, field);
}

/// A swing at something that is not a player.
///
/// The reach and the cooldown are the same ones a punch at a player
/// uses, because it is the same swing -- see `melee_attack`. What is
/// different is what a tool is worth: an animal is the one thing in the
/// world where the *edge* matters rather than the tier, so a knife hits
/// harder than a fistful of dirt.
pub(crate) fn attack_animal(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    target: primitive_shared::protocol::EntityId,
    aim: Option<[f32; 3]>,
) {
    use primitive_shared::combat;

    let (from, damage, poison, reach, in_hand) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        let now = Instant::now();
        // **The weapon's own rhythm, not one rhythm for all of them.**
        // A knife swings half again as often as a fist and a spear
        // rather less often, so the refusal here has to ask what is in
        // the hand -- read before the check rather than after it, which
        // is the whole of the change. See `combat::swing_seconds`.
        // ...and what a struck arm leaves of it (`combat::swing_seconds_hurt`).
        let held = state.inventory.block_in(state.selected_slot);
        let arm = state.vitals.arm_hurt();
        let ready = state.last_swing.is_none_or(|last| {
            now.saturating_duration_since(last).as_secs_f32()
                >= combat::swing_seconds_hurt(held, arm) - combat::COOLDOWN_SLACK_SECS
        });
        if !ready {
            return;
        }
        state.last_swing = Some(now);
        // A wind-up the client announced has set the figure swinging already
        // (`fight::wind_up`); asked before `lands`, which takes it.
        let shown = state.fight.winding(now, held);
        // **A wind-up struck before it lands is a blow lost**, and a dazed
        // head strikes nothing: the swing's time is spent either way. See
        // `fight::Fighter::lands`.
        if state.fight.lands(now, held).is_err() {
            return;
        }
        // Seen by everybody near, hit or miss: the arm moved either way --
        // from the wind-up, or from here for a client that announced none.
        if !shown {
            state.gesture.made(primitive_shared::protocol::Action::Strike);
        }
        // The blow's breath, as at a person (`melee_attack`).
        let cost = primitive_shared::breath::effort(held);
        let recovery = state.vitals.recovery();
        let tired = state.fight.exert(now, recovery, cost);
        handle.send(ServerMessage::Exerted { spent: cost });
        (
            (
                state.position.0,
                state.position.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT),
                state.position.2,
            ),
            // ...less what a broken arm cannot put behind it. See
            // `injury::BROKEN_ARM_STRENGTH`.
            hunting_damage(held) * state.vitals.strength_factor() * tired,
            // **Fly agaric on the point, if there is any.** The paste
            // lives in the weapon's own id (`types::is_poisoned`), so
            // this is a question about what is in the hand and nothing
            // else -- read here, inside the lock that already has the
            // pack open.
            if held.is_some_and(primitive_shared::types::is_poisoned) {
                primitive_shared::combat::POISON_SECONDS
            } else {
                0.0
            },
            combat::reach_with(held),
            // Carried out of the lock for the crab: what is in the hand
            // decides whether a claw can reach the hand back (see below).
            held,
        )
    };

    // **The owner's rules** (`game::rules::may_strike_animal`): the swing's
    // time is spent, as a miss's is, and nothing has touched the animal.
    // A raft is not an animal, and a rule about blows is not asked about one.
    if primitive_shared::protocol::entity_source(target) != Some(primitive_shared::protocol::EntitySource::Raft) {
        if let Some(why) = game::rules::may_strike_animal(ctx, handle, target) {
            game::rules::tell_refused(handle, &why);
            return;
        }
    }

    // **A raft takes the same swing** -- the same cooldown and the same
    // reach, spent above -- and is not an animal: no edge matters, no paste
    // is spent and no blade is worn on timber. See `rafts::strike`.
    if primitive_shared::protocol::entity_source(target)
        == Some(primitive_shared::protocol::EntitySource::Raft)
    {
        rafts::strike(ctx, handle, target, primitive_shared::geometry::narrow(from), reach);
        return;
    }

    let (struck, species, part) = {
        let mut animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
        let species = animals
            .species_index(target)
            .and_then(|i| primitive_shared::animals::Species::ALL.get(i as usize).copied());
        // **Where the blow lands, off the server's own copy of the animal**
        // and the direction the client was looking (`hit`). A blow sent
        // without a look lands where it always did: on the animal, nowhere
        // in particular.
        let part = aim.and_then(|aim| animals.aimed_part(target, from, (aim[0], aim[1], aim[2])));
        let struck = match part {
            Some(part) => animals.strike_on(target, primitive_shared::geometry::narrow(from), reach, damage, poison, part),
            None => animals.strike_poisoned(target, primitive_shared::geometry::narrow(from), reach, damage, poison),
        };
        (struck, species, part)
    };
    // The owner's rules hear a blow that landed, with the lock let go.
    if let (Some(species), false) = (species, matches!(struck, animals::Struck::Missed)) {
        let killed = matches!(struck, animals::Struck::Killed { .. });
        game::rules::animal_hurt(ctx, Some(handle), target, species, damage, killed);
    }
    // The flinch, for everybody watching: the animal jerks away from where
    // it was struck.
    if let (Some(part), false) = (part, matches!(struck, animals::Struck::Missed)) {
        logic::fight::broadcast_near(
            ctx,
            from,
            ServerMessage::Flinch { player: None, entity: Some(target), part: part.index() as u8, blocked: false },
        );
    }

    // **A crab pinches the hand that closes on it**, and only a hand: with
    // anything in it the blow lands from further off than a claw reaches.
    //
    // Here rather than in `Animals`, because what comes back out of a blow
    // has to reach the player who threw it, and the animals module is given
    // player *positions* and not player handles -- the same line `raid` is
    // on the other side of. It is not a `Blow` either: a `Blow` is something
    // an animal decided to do on its own tick, and this is the answer to a
    // gesture, in the same breath as the gesture.
    //
    // **Killed or not, it pinches** -- what it takes is the grab reaching
    // it, and a swing that missed reached nothing. A crab killed outright
    // still got its claw in first, and the alternative -- a nip only when
    // the crab survives -- would make the whole mechanic vanish on the
    // player's first morning, because a fist kills a crab in one. Half a
    // point is what the first evening on a beach costs; see `Species::Crab`.
    if species == Some(primitive_shared::animals::Species::Crab)
        && in_hand.is_none()
        && !matches!(struck, animals::Struck::Missed)
    {
        let nip = primitive_shared::animals::Species::Crab.damage();
        let how = primitive_shared::animals::Species::Crab.death_cause();
        let outcome = strike_player(ctx, handle, nip, how, primitive_shared::injury::Blow::Claw);
        if !matches!(outcome, survival::Outcome::Unchanged) {
            report_vitals(ctx, handle, outcome);
        }
    }
    // **And one thrust takes it off.** The spear keeps its wear and
    // loses its paste, which is the whole of what "one use" means --
    // done here rather than in `Animals` because the pack is the
    // server's and the animal knows nothing about it. Only a blow that
    // landed spends it: smearing a toadstool onto the air would be a
    // way to lose two of them to a misjudged reach.
    if poison > 0.0 && !matches!(struck, animals::Struck::Missed) {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        if let Some(block) = state.inventory.block_in(slot) {
            let clean = primitive_shared::types::unpoisoned(block);
            if clean != block {
                state.inventory.retype_slot(slot, clean);
                state.inventory_dirty = true;
            }
        }
    }
    // A blow costs the blade, the same as a swing at a block costs the
    // pick -- and only when it lands, so swinging at the air is free.
    if !matches!(struck, animals::Struck::Missed) {
        let wear = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let slot = state.selected_slot;
            let wear = state.inventory.wear_tool(slot);
            state.inventory_dirty |= !matches!(wear, primitive_shared::inventory::Wear::None);
            wear
        };
        match wear {
            primitive_shared::inventory::Wear::None => {}
            primitive_shared::inventory::Wear::Worn => send_inventory(handle),
            primitive_shared::inventory::Wear::Broke => {
                send_inventory(handle);
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::ToolBroke });
            }
        }
    }
    // A kill leaves nothing *here*. The body goes down for
    // `animals::FALL_SECONDS` and the tick loop lays the carcass where it came
    // to rest (`Animals::take_fallen`): laying it now, where the blow landed,
    // was a carcass under a deer that was still falling -- and a second one
    // when the fall ended.
}

/// Where a dead animal's carcass goes, if anywhere.
///
/// The cell at its feet, or the first free cell under it that has
/// something solid to lie on -- at most three down, which is the height
/// an animal can be off the ground in the middle of a hop or a knock
/// back. `None` if there is no such cell: the animal died in water, in
/// mid-air over a pit, or standing in a doorway somebody has already
/// filled.
///
/// "Free" is air or the two decorative shapes you walk through -- a tuft
/// of grass, a flower, a pebble. A carcass has to be able to land on a
/// meadow, and a meadow is mostly tufts; a rule that wanted bare air
/// under every deer would put most of them back into the old heap. A
/// torch or a campfire is not free: it is a thing somebody placed, and
/// a boar does not get to put it out by dying on it.
///
/// A pure function of a lookup so it can be tested against a closure
/// rather than a `World`; `lay_carcass` hands it the chunk cache.
pub(crate) fn carcass_cell(
    at: (f32, f32, f32),
    block_at: impl Fn(i32, i32, i32) -> Option<primitive_shared::types::BlockId>,
) -> Option<(i32, i32, i32)> {
    use primitive_shared::blocks::{definition, Shape};
    use primitive_shared::types::{has_full_top, is_air};

    // **Water counts as free, and that is the whole of the fix for a body
    // in the shallows.** A cell of water is not air, so a deer shot while
    // wading found no cell at all and went straight to the heap: the player
    // saw a carcass turn into meat and guts the instant it touched the water
    // ("в воде туши сразу падают в мясо и потраха"), with the hide, the
    // sinew and the bone lost with it. On a bed it can be reached and cut up
    // like any other, and the water closes over it again when it is gone.
    //
    // Deep water still gives the heap: a body with nothing under it within
    // three cells has nothing to lie on, and a carcass floating in open sea
    // would need a body that floats, which is `logic::rafts`' machinery and
    // not a block.
    let free = |block: primitive_shared::types::BlockId| {
        is_air(block)
            || primitive_shared::types::is_liquid(block)
            || matches!(definition(block).shape, Shape::Cross | Shape::Flat)
    };
    let (x, z) = (at.0.floor() as i32, at.2.floor() as i32);
    // A hair up, so an animal resting exactly on a block boundary --
    // which is where a standing one is -- reads as *in* the cell above
    // the floor rather than in the floor.
    let feet = (at.1 + 0.01).floor() as i32;
    // **On a whole floor**, which is what the carcass is drawn lying on:
    // the floor of its own cell. It asked only for something solid, and a
    // slab, a step, a campfire or a drift of snow is solid with its top
    // short of the cell's -- a boar killed on a stair lay on the air over
    // the tread. Where there is no whole floor the meat goes to the heap,
    // the answer this already gives over water.
    (0..=3).map(|down| feet - down).find_map(|y| {
        let here = block_at(x, y, z)?;
        let under = block_at(x, y - 1, z)?;
        (free(here) && has_full_top(under)).then_some((x, y, z))
    })
}

/// What a death leaves behind.
///
/// **A carcass where it fell, and the old heap where a carcass cannot
/// lie.** The block goes into the world through the same three calls a
/// tilled field does -- `set_block`, the edit metric, the broadcast --
/// so a carcass is a block change like any other to the mods, the
/// mesher and the save. The heap is kept for the cells `carcass_cell`
/// refuses: an animal that dies over water still leaves its meat,
/// through the item path, rather than leaving nothing because the
/// nicer answer had nowhere to go. The heap is `Species::drops` -- no
/// sinew, no bone -- which is the small price of shooting a deer off a
/// cliff into a lake.
///
/// One function for the three ways an animal dies (a player's blow, a
/// mod's `entity_damage`, a mod's `entity_kill`), because the first
/// version of this lived in `attack_animal` alone and a mod that killed
/// a deer got a heap while a player got a carcass.
pub(crate) fn lay_carcass(ctx: &Arc<Context>, death: animals::Death) {
    let animals::Death { species, at, growth, shorn, yaw, body } = death;
    // The owner's rules hear the death here because every death comes
    // here -- the spear's, the fall's, the fire's -- and nowhere else
    // knows them all. First, because what follows has three ways out.
    game::rules::animal_died(ctx, species, at);
    // **A young one leaves a heap of what it had, not its species' carcass**
    // -- see `youth::leaves_carcass`, which is where the reason lives: the
    // carcass is the adult's, drawn and butchered at the adult's size.
    if !primitive_shared::youth::leaves_carcass(growth) {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        let unshorn = |&(block, _): &(primitive_shared::types::BlockId, u32)| !(shorn && block == primitive_shared::types::BLOCK_WOOL);
        for (block, count) in primitive_shared::youth::drops(species, growth).into_iter().filter(unshorn) {
            items.spawn(
                block,
                count,
                (f64::from(at.0), f64::from(at.1 + 0.5), f64::from(at.2)),
                (0.0, 0.0, 0.0),
                None,
                Instant::now(),
            );
        }
        return;
    }
    // **A fish leaves no carcass** (`Species::carcass`), so it goes straight
    // to the heap: the fish itself, where it died. Asking for a cell first
    // would find one for a fish killed stranded on a bank, and write the
    // air `carcass_at_stage` answers for a species with no body into it.
    let cell = species
        .carcass()
        .and_then(|_| carcass_cell(at, |x, y, z| ctx.world.cached_block(x, y, z)));
    if let Some(cell) = cell {
        // A shorn sheep's carcass starts with its first cut made: the fleece
        // is the sheep's first cut (`Species::butchering`) and it is already
        // off. See `animals::Death::shorn`.
        let carcass = primitive_shared::animals::carcass_at_stage(species, usize::from(shorn));
        // **Along its cell, the way it faced as it fell** unless that is into
        // a wall (`carcass::laid_down`): the box it is walked into is the
        // figure drawn on it, and the figure has to know which way it lies.
        let near = |dx: i32, dy: i32, dz: i32| {
            ctx.world.cached_block(cell.0 + dx, cell.1 + dy, cell.2 + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
        };
        let carcass = primitive_shared::carcass::laid_down(carcass, yaw, near);
        if ctx.world.set_block(cell.0, cell.1, cell.2, carcass) {
            ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
            notify_mechanics(ctx, cell.0, cell.1, cell.2);
            broadcast_block(ctx, cell, carcass);
            // The arrows still in it, into it where they went in -- see
            // `Arrows::into_carcass`. Those on the side it lies on are under
            // it, and go on the grass beside it.
            if let Some(body) = body {
                let quarter = primitive_shared::carcass::quarter_of(carcass);
                let under = ctx.arrows.lock().unwrap_or_else(|e| e.into_inner()).into_carcass(body, species, usize::from(shorn), cell, quarter);
                let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
                for (block, wear, at) in under {
                    items.spawn_worn(block, 1, wear, at, (0.0, 0.0, 0.0), None, Instant::now());
                }
            }
            return;
        }
    }
    // Through the same item path a broken block uses, so it bobs,
    // merges, expires and is picked up by walking over it like
    // everything else.
    let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
    for &(block, count) in species.drops().iter().filter(|(block, _)| !(shorn && *block == primitive_shared::types::BLOCK_WOOL)) {
        items.spawn(
            block,
            count,
            (f64::from(at.0), f64::from(at.1 + 0.5), f64::from(at.2)),
            (0.0, 0.0, 0.0),
            None,
            Instant::now(),
        );
    }
}

/// One cut off a carcass: what a right click on one does.
///
/// The decision -- which cut, what it yields, what the cell holds
/// afterwards -- is `primitive_shared::animals::butcher`, and is tested
/// there; this is the doing. On a butcher's table the yield goes into
/// the pack and only what does not fit falls; elsewhere it goes on the
/// ground at the carcass rather than into the pack, through the same item path a
/// broken block uses, so a full pack is not a reason the cut cannot be
/// made and the meat is where the animal is rather than wherever the
/// player was standing.
///
/// The tool wears one point a cut, through the same call a blow on the
/// animal costs it, and the cut is completed even if that point was the
/// last one: the knife broke *on* the cut, not instead of it, and a cut
/// that vanished with the tool would read as the game taking the meat
/// back.
///
/// `table` is the butcher's table the carcass lies on, where it is and what it
/// is (`butchery`): a carcass finished on it leaves its blood in the grain, a
/// soaked one fouls the meat, and a cleaver standing in it splits the bone and
/// takes that cut's wear instead of the knife.
pub(crate) fn butcher_carcass(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    was: primitive_shared::types::BlockId,
    outcome: primitive_shared::animals::Butchered,
    table: Option<((i32, i32, i32), primitive_shared::types::BlockId)>,
) {
    use primitive_shared::animals::Butchered;

    let (took, next) = match outcome {
        Butchered::NeedsATool => {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NeedsAKnife });
            return;
        }
        Butchered::Cut { took, next } => (took, next),
    };
    // The cut is as old as the body (`carcass::cut_at_age`), whose age on
    // the ground is the carrion map's -- read before the cell changes. On a
    // table soaked through it is a step older again (`butchery::fouls`).
    let age = ctx.carrion.lock().unwrap_or_else(|e| e.into_inner()).age_at(at);
    let age = age.saturating_add(u8::from(table.is_some_and(|(_, table)| primitive_shared::butchery::fouls(table))));
    let took = took.map(|(what, count)| (primitive_shared::carcass::cut_at_age(what, age), count));
    // **Over the carcass the cut was worked out from** (`World::replace_block`):
    // two knives on one carcass in the same instant both read the same stage,
    // both wrote the next, and both took the same cut.
    if !ctx.world.replace_block(at.0, at.1, at.2, was, next) {
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    notify_mechanics(ctx, at.0, at.1, at.2);
    broadcast_block(ctx, at, next);
    // **Blood on the hands**, whatever the carcass lay on (`butchery::GRIME_PER_CUT`).
    // Told at once, as a drink is: the body's own gate waits for a change a
    // crawl adds up to, and a cut's worth is under it.
    handle.state.lock().unwrap_or_else(|e| e.into_inner()).vitals.soil(primitive_shared::butchery::GRIME_PER_CUT);
    send_body(handle);
    // **The table: its blood, and the cleaver standing in it.** The cleaver
    // makes the bone cut when it stands there (`butchery::cleaver_cuts`) and
    // takes that cut's wear; the knife in hand takes the rest. The blood is
    // counted on the last cut, the one that empties the cell
    // (`butchery::after_a_carcass`).
    let mut cleaver_cut = false;
    if let Some((under, before)) = table {
        let mut after = before;
        // A cleaver in the hand makes its own cut and wears itself below.
        let in_hand = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            state.inventory.block_in(state.selected_slot)
        };
        let split = primitive_shared::butchery::has_cleaver(before)
            && took.is_some_and(|(what, _)| primitive_shared::butchery::cleaver_cuts(what))
            && !in_hand.is_some_and(primitive_shared::butchery::is_cleaver);
        if split {
            cleaver_cut = true;
            let (worn, wear) = logic::butchery::wear_standing_cleaver(ctx, under, after);
            after = worn;
            if matches!(wear, primitive_shared::inventory::Wear::Broke) {
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::ToolBroke });
            }
        }
        if next == primitive_shared::types::BLOCK_AIR {
            after = primitive_shared::butchery::after_a_carcass(after);
        }
        if after != before && ctx.world.set_block(under.0, under.1, under.2, after) {
            notify_mechanics(ctx, under.0, under.1, under.2);
            broadcast_block(ctx, under, after);
        }
    }

    // **On the table the cut goes into the pack.** A table is where a
    // butcher stands to work a whole carcass, and with every cut thrown
    // to the floor the owner spent the session bending to pick up a
    // dozen scraps between cuts. On the ground the cut still lands at
    // the feet (below): there the carcass is wherever the animal fell,
    // and a pack filling itself from a kill in a field is meat the
    // player never chose to carry. What the pack has no room for falls
    // as before, so a full pack is still never a reason a cut is lost.
    let took = match (took, table) {
        (Some((block, count)), Some(_)) => {
            let left = {
                let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                let left = state.inventory.add(block, count);
                state.inventory_dirty |= left < count;
                left
            };
            if left < count {
                send_inventory(handle);
                refresh_carried_weight(handle);
            }
            (left > 0).then_some((block, left))
        }
        (took, _) => took,
    };
    if let Some((block, count)) = took {
        // **Out of the carcass and towards the butcher, not into the
        // heap.** The cut used to appear at the middle of the cell, which
        // is *inside* the lying model: a bone showed as a white square
        // under the boar's belly, a hide as a tan one under the wolf,
        // the sinews as yellow specks between the legs, and the player
        // reported them as rendering faults -- reasonably, because
        // nothing about a thing poking out of a dead animal says
        // "pick me up". So the cut is thrown from above the body
        // towards where the butcher stands, and lands at their feet, a
        // step clear of the carcass. The player's position is read and
        // released before the items are locked, in the lock order the
        // rest of the file keeps.
        let feet = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
        let centre = (at.0 as f32 + 0.5, at.2 as f32 + 0.5);
        let (dx, dz) = (feet.0 - f64::from(centre.0), feet.2 - f64::from(centre.1));
        let len = (dx * dx + dz * dz).sqrt();
        let towards = if len > 1e-3 { (dx / len, dz / len) } else { (1.0, 0.0) };
        // The cell beside the carcass on the butcher's side, if it is
        // open: the cut is set down there and falls to the floor beside
        // the animal. Thrown from above the body it came down on the
        // carcass's own collider -- the slab its table row is -- and lay
        // on top of it, inside the model, which is where it started.
        // Against a wall or a chest it falls back to the throw.
        let side = (
            at.0 + towards.0.round() as i32,
            at.1,
            at.2 + towards.1.round() as i32,
        );
        let side_open = ctx
            .world
            .cached_block(side.0, side.1, side.2)
            .is_some_and(|b| !primitive_shared::types::is_collidable(b));
        let (spawn_at, direction) = if side_open {
            ((f64::from(side.0) + 0.5, f64::from(at.1) + 0.5, f64::from(side.2) + 0.5), (0.0, 0.0, 0.0))
        } else {
            ((f64::from(centre.0), f64::from(at.1) + 0.9, f64::from(centre.1)), (towards.0 as f32, 0.3, towards.1 as f32))
        };
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        items.spawn(block, count, spawn_at, direction, None, Instant::now());
    }

    if cleaver_cut {
        return;
    }
    let wear = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        let wear = state.inventory.wear_tool(slot);
        state.inventory_dirty |= !matches!(wear, primitive_shared::inventory::Wear::None);
        wear
    };
    match wear {
        primitive_shared::inventory::Wear::None => {}
        primitive_shared::inventory::Wear::Worn => send_inventory(handle),
        primitive_shared::inventory::Wear::Broke => {
            send_inventory(handle);
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::ToolBroke });
        }
    }
}

/// `ClientMessage::ButcherInPack`: the next cut off a carcass carried whole
/// (`carcass::carried_whole`), with the blade in another slot of the pack.
///
/// **The grass's rule, in the pack.** Which cut, what it yields and what the
/// tool does to it are `animals::butcher`'s -- the decision a click on the
/// carcass where it fell goes by -- so a knife takes a hare apart the same
/// way wherever it lies, an axe tears its skin in both places, and the blade
/// wears a point a cut in both. The one difference is where the cut goes:
/// into the pack, where the butcher's hands are, and what the pack has no
/// room for down at the feet -- a full pack is not a reason the cut cannot
/// be made, as it is not in the grass.
pub(crate) fn butcher_in_pack(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, carcass: usize, blade: usize) {
    use primitive_shared::animals::{butcher_with, Butchered, Cutting};
    use primitive_shared::inventory::{Stack, Wear};
    let (wear, spilled, feet) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() || carcass == blade {
            return;
        }
        let slots = state.inventory.slots();
        let (Some(body), Some(tool)) = (slots.get(carcass).copied().flatten(), slots.get(blade).copied().flatten()) else {
            return;
        };
        // Only what can be carried is cut in the pack: anything else in a
        // carcass's place is a pack the client has made up.
        if !primitive_shared::carcass::carried_whole(body.block) {
            return;
        }
        // The blade's make counts in the pack as in the grass
        // (`butchery::poor_blade_leaves`); a pack is no table.
        let Some(outcome) = butcher_with(body.block, Some(tool.block), Cutting { quality: tool.quality(), table: None }) else {
            return;
        };
        let Butchered::Cut { took, next } = outcome else {
            drop(state);
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NeedsAKnife });
            return;
        };
        state.inventory.take_slot(carcass);
        // `next` lies as the body did (`carcass::lying_as`), and in a pack
        // the lie's bits are its age: cut, it is no younger.
        if next != primitive_shared::types::BLOCK_AIR {
            let rejected = state.inventory.put_in_slot(carcass, Stack::new(next, 1));
            debug_assert!(rejected.is_none(), "a carcass did not fit the slot it was cut in");
        }
        let age = primitive_shared::carcass::carried_age(body.block);
        let took = took.map(|(what, count)| (primitive_shared::carcass::cut_at_age(what, age), count));
        let spilled = took.and_then(|(what, count)| {
            let left = state.inventory.add(what, count);
            (left > 0).then_some((what, left))
        });
        let wear = state.inventory.wear_tool(blade);
        // Blood on the hands, as in the grass (`butchery::GRIME_PER_CUT`).
        state.vitals.soil(primitive_shared::butchery::GRIME_PER_CUT);
        state.inventory_dirty = true;
        (wear, spilled, state.position)
    };
    if let Some((what, count)) = spilled {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        items.spawn(what, count, (feet.0, feet.1 + 0.5, feet.2), (0.0, 0.0, 0.0), None, Instant::now());
    }
    send_inventory(handle);
    refresh_carried_weight(handle);
    send_body(handle);
    if matches!(wear, Wear::Broke) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::ToolBroke });
    }
}

/// What a swing at an animal is worth, with that in hand.
///
/// **A knife is the hunting tool**, and this is the only place in the
/// game where `Work::Plant` means something other than cutting grass:
/// what kills an animal is an edge, and the axe and the pick are weight
/// on a stick. A tier multiplies it, so a bronze knife is a real
/// improvement on a flint one -- which is the first reason to want metal
/// that is not about digging.
///
/// The bare-handed figure is the same punch a player throws at another
/// player, so nothing here makes a fist better than it was.
pub(crate) fn hunting_damage(held: Option<primitive_shared::types::BlockId>) -> f32 {
    use primitive_shared::blocks::{definition, Work};
    use primitive_shared::combat::MELEE_DAMAGE;

    let Some(held) = held else { return MELEE_DAMAGE };
    // **The spear, which is the only thing here that is a weapon and
    // not a tool.** It has no tier -- it opens no block -- so the
    // ladder below never sees it, and it is answered by name first.
    //
    // Above every knife, the iron one included, and that is the point
    // of it rather than a number to tune: a knife's stroke is an edge
    // driven by a wrist, and a better metal makes a better edge; a
    // spear's thrust is a flint point with two metres of haft and the
    // hunter's weight behind it, and no metal in the point would make
    // that heavier. Two and a half times the knife's factor at the top
    // of the ladder, so a hunter with a spear does not wish for an iron
    // knife -- the knife is what the carcass is for. What it costs is a
    // knapped head that shatters half the time, a cord, and seventy
    // thrusts before the point is gone (`durability`, in `blocks`).
    if primitive_shared::types::is_weapon(held) {
        // **Four spears now, and the head is what differs**: the point
        // moves the thrust a quarter at a time (`tools::spear_head`, which
        // the thrown spear reads as well).
        let head = primitive_shared::tools::spear_head(held);
        // **A named thrust, and it was a mining speed.** This read
        // `2.5 * Tier::Iron.speed()`: the haft and the hunter multiplied by
        // how fast an iron pick opens rock, so the day the pick was made
        // honest every spear lost a quarter of its thrust. Fifteen is what
        // that came to, kept exactly, and now it is its own number. See
        // `tools::SPEAR_THRUST`.
        return MELEE_DAMAGE * primitive_shared::tools::SPEAR_THRUST * head;
    }
    let def = definition(held);
    // **No tier: a stick, a stone, a log -- or a handful of berries.** It was
    // a fist for all of them, so a branch picked up against a wolf was a
    // punch; now it is the thing's own shape and weight, the same figure a
    // person takes from it (`combat::Heft`).
    let Some(tier) = def.tool else { return primitive_shared::combat::improvised_damage(held) };
    // **An axe is a chopping head on a haft: half again a knife of its
    // metal**, edge and bluntness counted the same way. It fell through to
    // the pick's line below -- "a haft with a stone on the end", 2.25, a
    // third of a flint knife -- and a stone axe took over ten seconds of
    // steady blows to bring a deer down ("топор урон увеличь"). Still under
    // a spear of the same metal, which is what a hunt is for.
    if is_an_axe(held) {
        return MELEE_DAMAGE * 3.0 * primitive_shared::tools::blade_factor(tier, held);
    }
    if def.work == Work::Plant {
        // An edge, and a good one is a better one -- and a blunt one a
        // worse one. The metal's factor is the hunt's own table rather than
        // the mining ladder, for the spear's reason above: see
        // `tools::blade_factor`.
        MELEE_DAMAGE * 2.0 * primitive_shared::tools::blade_factor(tier, held)
    } else {
        // A haft with a stone on the end of it. Better than a fist and
        // not by much.
        MELEE_DAMAGE * 1.5
    }
}

/// An axe of any metal, by kind.
pub(crate) fn is_an_axe(held: primitive_shared::types::BlockId) -> bool {
    use primitive_shared::types::{block_kind, BLOCK_BRONZE_AXE, BLOCK_COPPER_AXE, BLOCK_IRON_AXE, BLOCK_STONE_AXE};
    matches!(block_kind(held), BLOCK_STONE_AXE | BLOCK_COPPER_AXE | BLOCK_BRONZE_AXE | BLOCK_IRON_AXE)
}

/// What a person's swing leaves on another person, by what is in the hand.
///
/// **An edge cuts and everything else bruises**, and "an edge" is the same
/// question `hunting_damage` asks: a spear, or a tool whose work is cutting
/// (`Work::Plant` -- the knife, the axe, the hoe's blade). A pick is weight
/// on a stick, and so is a fist.
pub(crate) fn blow_of(held: Option<primitive_shared::types::BlockId>) -> primitive_shared::injury::Blow {
    use primitive_shared::blocks::{definition, Work};
    use primitive_shared::injury::Blow;
    match held {
        Some(block) if primitive_shared::types::is_weapon(block) => Blow::Edge,
        // An arrow driven by hand is still a point.
        Some(block) if primitive_shared::arms::is_arrow(block) => Blow::Edge,
        Some(block) if definition(block).tool.is_some() && definition(block).work == Work::Plant => {
            Blow::Edge
        }
        _ => Blow::Blunt,
    }
}

/// One tick of the vermin: warm the map, look for somewhere to put a rat,
/// and go through the containers near the ones that are already out.
///
/// Answers which containers changed, so the caller can tell whoever has
/// one open -- the same contract `rot::Rot::pass` has.
///
/// **The light is computed once per chunk and thrown away.** A cell's
/// light level costs one chunk's flood fill (`api_impl::chunk_light` says
/// why it is never cached), and a raid can ask about several chests in the
/// same room; the memo below is for the length of one raid and no longer,
/// so nothing here can ever answer with a light level from a torch that
/// has since burned out.
pub(crate) fn step_vermin(
    ctx: &Arc<Context>,
    vermin: &mut logic::vermin::Vermin,
    where_everyone_is: &[(PlayerId, (f32, f32, f32))],
    dt: f32,
) -> Vec<containers::ChestPos> {
    let standing: Vec<(f32, f32)> = where_everyone_is.iter().map(|&(_, at)| (at.0, at.2)).collect();
    vermin.tick(&standing, dt);
    // Nobody about is nobody to steal from, and an empty server must not
    // be paying for a flood fill every twenty seconds.
    if standing.is_empty() {
        return Vec::new();
    }
    let night = ctx.clock.time_of_day().rem_euclid(1.0);
    let night = !(0.25..0.75).contains(&night);

    if vermin.spawn_due(dt) && night {
        make_a_rat(ctx, vermin);
    }

    if !vermin.raid_due(dt) {
        return Vec::new();
    }
    let rats = {
        let animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
        animals.where_the(primitive_shared::animals::Species::Rat)
    };
    if rats.is_empty() {
        return Vec::new();
    }
    let mut lights: std::collections::HashMap<primitive_shared::types::ChunkPos, Vec<u8>> =
        std::collections::HashMap::new();
    let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
    logic::vermin::raid(&mut chests, &rats, |at| light_for_vermin(ctx, &mut lights, at))
}

/// Puts one rat in the darkest lived-in corner there is, if the world
/// will take another.
pub(crate) fn make_a_rat(ctx: &Arc<Context>, vermin: &logic::vermin::Vermin) {
    use primitive_shared::animals::Species;
    let living = {
        let animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
        animals.where_the(Species::Rat).len()
    };
    if logic::vermin::Vermin::room_for_more(living) == 0 {
        return;
    }
    // **One flood fill a chunk, not one a column.** `dark_floor_in` walks
    // up to sixty-four columns of a cell and gives up only when every one
    // of them is lit -- which is exactly what happens to a player who has
    // done the one thing the mechanic asks of them and put a torch in the
    // storeroom. Asking the world about each column on its own meant a
    // chunk decode and a whole-chunk light pass apiece (0.70 ms measured,
    // `lighting::bench_lighting`), so a lit home cost forty-five
    // milliseconds a cell and a world with a few lived-in places stalled
    // the tick for half a second every thirty seconds -- a hitch you
    // earned by defending yourself properly. An eight-block cell covers
    // four chunks at the very most and usually one, so the memo turns
    // sixty-four fills into one or four. It is the same memo
    // `light_for_vermin` keeps for a raid, and it lives exactly as long:
    // one pass, so no answer here can come from a torch that has since
    // burnt out.
    let mut probe = ColumnProbe::new(ctx);
    let at = vermin.somewhere_to_come_out(true, |cell| {
        logic::vermin::dark_floor_in(cell, true, |x, z| probe.standing_room(x, z))
    });
    let Some(at) = at else {
        return;
    };
    let born = {
        let mut animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
        animals.spawn_at(Species::Rat, at)
    };
    if let Some(entity) = born {
        entity_appeared(ctx, entity, at, true);
    }
}

/// Somewhere to stand, column by column, with the chunks it has already
/// looked at kept for the length of one spawner pass.
///
/// The memo is the whole reason this is a struct rather than a function:
/// see `make_a_rat`. `fills` is what the test watches -- the number of
/// light passes actually run, which is the cost, as opposed to the number
/// of columns asked about, which is free.
pub(crate) struct ColumnProbe<'a> {
    ctx: &'a Arc<Context>,
    seen: std::collections::HashMap<
        primitive_shared::types::ChunkPos,
        (Vec<primitive_shared::types::BlockId>, Vec<u8>),
    >,
    fills: usize,
}

impl<'a> ColumnProbe<'a> {
    pub(crate) fn new(ctx: &'a Arc<Context>) -> ColumnProbe<'a> {
        ColumnProbe { ctx, seen: std::collections::HashMap::new(), fills: 0 }
    }

    /// A place to stand in this column, and how dark it is there.
    ///
    /// `None` for a column in a chunk nobody has loaded, for one with no
    /// floor, and for one whose floor is under water -- a rat is not a
    /// fish, and a vermin spawner that did not say so would put them in
    /// the bottom of the well.
    pub(crate) fn standing_room(&mut self, x: i32, z: i32) -> Option<(f32, u8)> {
        use primitive_shared::types::{is_air, is_liquid, CHUNK_SIZE_Y};
        let (pos, lx, lz) = primitive_shared::types::ChunkPos::from_global(x, z);
        let (blocks, light) = match self.seen.entry(pos) {
            std::collections::hash_map::Entry::Occupied(held) => held.into_mut(),
            std::collections::hash_map::Entry::Vacant(empty) => {
                // A chunk nobody has loaded is not memoised as "missing":
                // it is a handful of columns at the edge of a cell, and
                // holding a `None` for it would mean a second map to say
                // which chunks were absent. Absent chunks cost a cache
                // lookup and nothing else.
                let chunk = self.ctx.world.cached(pos)?;
                let blocks = chunk.to_blocks();
                let light = primitive_shared::lighting::compute_isolated(&blocks);
                self.fills += 1;
                empty.insert((blocks, light))
            }
        };
        // Downwards from the top: the first air over something solid is the
        // floor of whatever room is highest here, which is the floor a player
        // walking about is on.
        for y in (1..CHUNK_SIZE_Y - 1).rev() {
            let here = primitive_shared::types::Chunk::index(lx, y, lz);
            let below = primitive_shared::types::Chunk::index(lx, y - 1, lz);
            let head = primitive_shared::types::Chunk::index(lx, y + 1, lz);
            let (floor, air, over) = (blocks[below], blocks[here], blocks[head]);
            if is_air(floor) || is_liquid(floor) || !is_air(air) || !is_air(over) {
                continue;
            }
            // Whichever of the two is brighter: a torch and the sun both keep
            // rats out, and reading only the block light would make a doorway
            // at noon a nest.
            let packed = light.get(here).copied().unwrap_or(0);
            let lit = (packed & 0x0F).max((packed >> 4) & 0x0F);
            return Some((y as f32, lit));
        }
        None
    }
}

/// The light over one container, memoised by chunk for the length of one
/// raid. See `step_vermin`.
pub(crate) fn light_for_vermin(
    ctx: &Arc<Context>,
    lights: &mut std::collections::HashMap<primitive_shared::types::ChunkPos, Vec<u8>>,
    at: containers::ChestPos,
) -> u8 {
    use primitive_shared::types::CHUNK_SIZE_Y;
    if at.1 < 0 || at.1 >= CHUNK_SIZE_Y as i32 {
        return 0;
    }
    let (pos, lx, lz) = primitive_shared::types::ChunkPos::from_global(at.0, at.2);
    let light = match lights.entry(pos) {
        std::collections::hash_map::Entry::Occupied(held) => held.into_mut(),
        std::collections::hash_map::Entry::Vacant(empty) => {
            let Some(chunk) = ctx.world.cached(pos) else {
                // A chest in a chunk nobody has loaded is not raided at
                // all: `raid` is only ever asked about chests beside a
                // rat, and a rat is in a loaded chunk by definition. A
                // bright answer is the safe one either way.
                return 15;
            };
            empty.insert(primitive_shared::lighting::compute_isolated(&chunk.to_blocks()))
        }
    };
    let packed = light
        .get(primitive_shared::types::Chunk::index(lx, at.1 as usize, lz))
        .copied()
        .unwrap_or(0);
    (packed & 0x0F).max((packed >> 4) & 0x0F)
}

#[cfg(test)]
mod haystack_bite_tests {
    use super::*;
    use primitive_shared::types::{hay_in_stack, haystack_holding, CHUNK_SIZE_Y, HAYSTACK_HOLDS};

    #[test]
    fn a_column_of_haystacks_is_eaten_from_its_top_so_no_stack_hangs_over_an_eaten_one() {
        let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
        ctx.world.insert(ctx.world.generate(ChunkPos::new(0, 0)));
        // High in the air, over whatever the generator put here: nothing in
        // this test ticks, so nothing falls.
        let (x, y, z) = (4, CHUNK_SIZE_Y as i32 - 6, 4);
        let hay = |dy: i32| ctx.world.cached_block(x, y + dy, z).and_then(hay_in_stack);
        assert!(ctx.world.set_block(x, y, z, haystack_holding(HAYSTACK_HOLDS)));
        assert!(ctx.world.set_block(x, y + 1, z, haystack_holding(HAYSTACK_HOLDS)));
        // The flock reaches for the bottom stack, the one it stands at...
        bite_the_haystack(&ctx, (x, y, z));
        bite_the_haystack(&ctx, (x, y, z));
        // ...and the bites come off the top of the column.
        assert_eq!((hay(0), hay(1)), (Some(HAYSTACK_HOLDS), Some(HAYSTACK_HOLDS - 2)));
        for _ in 2..HAYSTACK_HOLDS {
            bite_the_haystack(&ctx, (x, y, z));
        }
        assert_eq!(hay(1), None, "the top stack outlived its hay");
        // With the top stack eaten away, the bottom one is next.
        bite_the_haystack(&ctx, (x, y, z));
        assert_eq!(hay(0), Some(HAYSTACK_HOLDS - 1));
    }
}

/// An animal dies into a carcass, and a carcass comes apart under a
/// knife -- on the server, through the same calls a player's click
/// takes, with a real world and a real pack.
#[cfg(test)]
#[path = "butchering_tests.rs"]
pub(crate) mod butchering_tests;

/// What it costs to look for somewhere to put a rat.
///
/// The spawner's cheap case -- the first column it tries is dark -- was
/// never the interesting one. The expensive case is a player who has lit
/// their storeroom, because that is the one the mechanic *asks* for: then
/// `vermin::dark_floor_in` refuses every column of the cell and the pass
/// pays for all of them. See `make_a_rat`.
#[cfg(test)]
mod vermin_spawn_cost_tests {
    use super::*;

    /// Lighting a room is the answer the game gives you for rats, and it
    /// must not be the answer that makes the server stutter. One cell of
    /// the haunt map is eight blocks square: it lies over one chunk, or
    /// four where it straddles a corner, and the light pass may run that
    /// many times and no more -- however many of its sixty-four columns
    /// the scan has to look at before it gives up.
    #[test]
    fn scanning_a_whole_cell_for_a_rat_lights_each_chunk_once_and_not_each_column() {
        use primitive_shared::haunt::CELL;
        let settings = ServerSettings { world_dir: String::new(), ..ServerSettings::default() };
        let ctx = test_context(settings, RunOptions::embedded());
        let (sx, _, sz) = ctx.world.spawn_point();
        let centre = ChunkPos::from_global(sx.floor() as i32, sz.floor() as i32).0;
        // Generated all round, so no column is cheap for want of a chunk:
        // an absent chunk costs a cache lookup and would hide the bug.
        for dz in -1..=1 {
            for dx in -1..=1 {
                ctx.world.insert(ctx.world.generate(ChunkPos::new(centre.x + dx, centre.z + dz)));
            }
        }
        // A cell sitting on a chunk corner, which is the worst case there
        // is: four chunks under one cell's columns.
        let corner_x = centre.x * primitive_shared::types::CHUNK_SIZE_X as i32;
        let corner_z = centre.z * primitive_shared::types::CHUNK_SIZE_Z as i32;
        let (base_x, base_z) = (corner_x - CELL / 2, corner_z - CELL / 2);
        let mut probe = ColumnProbe::new(&ctx);
        for dz in 0..CELL {
            for dx in 0..CELL {
                probe.standing_room(base_x + dx, base_z + dz);
            }
        }
        assert!(
            probe.fills <= 4,
            "{} light passes for one cell's {} columns -- the memo is not holding",
            probe.fills,
            CELL * CELL
        );
        // ...and it really did straddle a corner, or the four above is a
        // ceiling nothing ever reached.
        assert!(probe.seen.len() > 1, "the cell did not straddle a chunk boundary");
    }
}
