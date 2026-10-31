//! Fire as the server owns it: wildfire and the trees it leaves standing
//! burnt, lightning and what it sets alight, the pit kilns and what comes
//! out of them, and the firepit a player strikes.
//!
//! The rules of burning are in `logic::fire`, `logic::wildfire` and
//! `logic::pits`; this is where their outcomes become blocks, drops and
//! news, and how far that news reaches.

use crate::*;

/// How far the news of a kiln or a pile carries, in blocks.
///
/// Across a camp, not across a server: a kiln going out is news for the
/// person who built it and whoever stands beside it, and a line in every
/// chat about somebody else's pots would be the line nobody reads.
pub(crate) const PIT_NEWS_REACH: f32 = 48.0;

/// One tick of the pit kilns and log piles: burns them, and sends what
/// changed to whoever can see it and what happened to whoever is near.
/// How far a line about wood catching fire carries, in blocks: the pits'
/// reach, for the pits' reason -- the people who can see the smoke.
pub(crate) const WILDFIRE_NEWS_REACH: f32 = 24.0;

/// One tick of `logic::wildfire`: the hearths the fire map has alight and
/// where everybody is go in; block changes, news and smoke come out.
///
/// The fire map's lock is taken and let go before the wildfire's, and the
/// wildfire's is let go before anything is announced -- `notify_mechanics`
/// takes both. Two locks held at once anywhere else in this file are held
/// in that order or not at all.
pub(crate) fn step_wildfire(ctx: &Arc<Context>, players: &[(PlayerId, (f32, f32, f32))], dt: f32) {
    let (hearths, smouldering, flames) = {
        let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
        let smouldering = fires.smouldering_cells();
        // **How big each open fire's flame is** (`campfire::flame_for`),
        // from the two numbers only this map has: what is left to burn and
        // how hot it is.
        let hearths = fires.burning_cells();
        let flames: Vec<primitive_shared::campfire::Flame> = hearths
            .iter()
            .map(|&at| {
                primitive_shared::campfire::flame_for(
                    fires.fuel_left(at).unwrap_or(0.0),
                    fires.degrees(at),
                    smouldering.contains(&at),
                )
            })
            .collect();
        (hearths, smouldering, flames)
    };
    // **The fuel, passed through to the smoke** (`wildfire::SMOULDER_SMOKE`),
    // and onto the open hearths' blocks for the plume and the flame every
    // client draws (`campfire::Flame`): written only where the block
    // disagrees with the fire, so a fire burning one fuel all evening is a
    // handful of edits -- caught, stacked, running low -- not one a tick.
    for (&at, &flame) in hearths.iter().zip(&flames) {
        let Some(block) = ctx.world.cached_block(at.0, at.1, at.2) else {
            continue;
        };
        let wanted = primitive_shared::campfire::with_flame(block, flame);
        if wanted != block && ctx.world.set_block(at.0, at.1, at.2, wanted) {
            ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
            broadcast_block(ctx, at, wanted);
        }
    }
    let feet: Vec<(f32, f32, f32)> = players.iter().map(|&(_, at)| at).collect();
    let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
    // The rafts' wind, off the same clock: see `raft::wind` on why it is a
    // function of the hour rather than a thing the server rolls.
    let wind = primitive_shared::raft::wind(ctx.clock.world_days(), weather).vector();
    let stepped = {
        let mut wildfire = ctx.wildfire.lock().unwrap_or_else(|e| e.into_inner());
        wildfire.set_weather(weather, wind);
        // ...and the day of the year, which is how dry the country is
        // (`wildfire::seasoning`). The same clock the animals grow by.
        wildfire.set_calendar(ctx.clock.world_days());
        wildfire.set_smouldering(smouldering);
        wildfire.step(&*ctx.world, &hearths, &feet, dt, simulation::DEFAULT_TICK_BUDGET)
    };
    // **What lay on a cell that burnt away comes off it** (`collapse_unsupported`,
    // as for a player's edit and an upheaval's). The fire was the one edit
    // that did not ask: a bush or a twig with ash, snow or litter on it
    // burnt to nothing, and the cover stayed where it was -- the "floating
    // patches of ash" a player on itch found in 1.5.1.
    let mut changes = stepped.changes;
    let mut fallen = Vec::new();
    for change in &changes {
        ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
        notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
        fallen.extend(collapse_unsupported(ctx, change.global_x, change.global_y, change.global_z));
    }
    changes.extend(fallen);
    if !changes.is_empty() {
        broadcast_changes(ctx, changes);
    }
    // **What a burnt twig held comes down** -- the limbs past it, by the
    // felling's own rule that a piece of a tree with nothing under it falls
    // (`felling::fell`), and then the leaves the fall left with no wood
    // (`wildfire::drop_unsupported_leaves`). After the wildfire's lock is
    // let go, for the reason at the top: the felling tells the mechanics.
    // A burning limb that falls lands alight (`felling` lays the wood it
    // was), and the wildfire adopts it where it lies.
    for &at in &stepped.burnt_through {
        if fell_tree(ctx, at, None) > 0 {
            let fallen = crate::logic::wildfire::drop_unsupported_leaves(&*ctx.world, at);
            for change in &fallen {
                ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
                notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
            }
            if !fallen.is_empty() {
                broadcast_changes(ctx, fallen);
            }
        }
    }
    // ...and **a tree whose fire is out snaps or goes over** (`snag`,
    // `felling::burnt_tree`), after the twigs: what a twig held is down by
    // then, and the tree that is left is the one that is asked about.
    settle_burnt_trees(ctx, &stepped.wood_out);
    if stepped.news.is_empty() {
        return;
    }
    for handle in ctx.registry.handles() {
        let feet = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
        for &(at, text) in &stepped.news {
            let (dx, dy, dz) = (
                at.0 as f32 + 0.5 - feet.0 as f32,
                at.1 as f32 + 0.5 - feet.1 as f32,
                at.2 as f32 + 0.5 - feet.2 as f32,
            );
            if dx * dx + dy * dy + dz * dz <= WILDFIRE_NEWS_REACH * WILDFIRE_NEWS_REACH {
                handle.send(ServerMessage::Chat {
                    from: None,
                    username: "server".to_string(),
                    text: text.to_string(),
                });
            }
        }
    }
}

/// **The burnt trees round `wood_out` whose fire is out, settled**: each
/// snapped to a snag with bare branches, or gone over off its stump, by the
/// fate its foot gives it (`primitive_shared::snag`) -- what a wood looks like
/// after a fire, rather than a field of black poles.
///
/// The cells written in place go out as any edit does; the fall is
/// `bring_down`, a felled tree's. **The players' cells are kept clear** of
/// where it comes to rest (`felling::burnt_tree`): a tree nobody cut that
/// came down on somebody walking through the ash would be the world choosing
/// whom to kill. One who walks into the lane while it falls is crushed as
/// under any felled tree.
pub(crate) fn settle_burnt_trees(ctx: &Arc<Context>, wood_out: &[(i32, i32, i32)]) {
    use primitive_shared::geometry::{PLAYER_HALF_WIDTH, PLAYER_HEIGHT};
    use primitive_shared::types::BLOCK_AIR;
    if wood_out.is_empty() {
        return;
    }
    // Every cell a body stands in, and a cell round it: a player takes a
    // step in the second a tree is in the air.
    let mut bodies: std::collections::HashSet<(i32, i32, i32)> = std::collections::HashSet::new();
    for handle in ctx.registry.handles() {
        let (px, py, pz) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
        if !px.is_finite() || !py.is_finite() || !pz.is_finite() {
            continue;
        }
        let reach = f64::from(PLAYER_HALF_WIDTH) + 1.0;
        let (x0, x1) = ((px - reach).floor() as i32, (px + reach).floor() as i32);
        let (z0, z1) = ((pz - reach).floor() as i32, (pz + reach).floor() as i32);
        let (y0, y1) = (py.floor() as i32, (py + f64::from(PLAYER_HEIGHT)).floor() as i32 + 1);
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    bodies.insert((x, y, z));
                }
            }
        }
    }
    let mut asked: std::collections::HashSet<(i32, i32, i32)> = std::collections::HashSet::new();
    for &at in wood_out {
        // The cell itself, or -- a twig burnt to air -- the wood beside it.
        let around = std::iter::once(at).chain(
            [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)]
                .into_iter()
                .map(move |(dx, dy, dz)| (at.0 + dx, at.1 + dy, at.2 + dz)),
        );
        for cell in around {
            if !asked.insert(cell) {
                continue;
            }
            let look = |x, y, z| ctx.world.cached_block(x, y, z);
            let Some(burnt) = felling::burnt_tree(cell, look, |c| bodies.contains(&c)) else {
                continue;
            };
            if !ctx.wildfire.lock().unwrap_or_else(|e| e.into_inner()).settle(burnt.foot) {
                continue;
            }
            let mut changes: Vec<BlockChange> = Vec::new();
            for &((x, y, z), block) in &burnt.dressed {
                if ctx.world.set_block(x, y, z, block) {
                    changes.push(BlockChange { global_x: x, global_y: y, global_z: z, block_id: block });
                }
            }
            {
                let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
                for change in &changes {
                    sim.on_block_changed(change.global_x, change.global_y, change.global_z);
                }
            }
            for change in &changes {
                notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
            }
            ctx.metrics.block_edits.fetch_add(changes.len() as u64, Ordering::Relaxed);
            if !changes.is_empty() {
                broadcast_changes(ctx, changes);
            }
            let Some((stump, plan)) = burnt.fall else {
                continue;
            };
            // Where leaves the fire never reached may still hang off what
            // came down: round the middle of it, as far as it reached.
            let (low, high) = plan.cleared.iter().fold(
                ((i32::MAX, i32::MAX, i32::MAX), (i32::MIN, i32::MIN, i32::MIN)),
                |(lo, hi), &c| ((lo.0.min(c.0), lo.1.min(c.1), lo.2.min(c.2)), (hi.0.max(c.0), hi.1.max(c.1), hi.2.max(c.2))),
            );
            if bring_down(ctx, stump, plan, None) == 0 {
                continue;
            }
            let middle = ((low.0 + high.0) / 2, (low.1 + high.1) / 2, (low.2 + high.2) / 2);
            let reach = ((high.0 - low.0).max(high.1 - low.1).max(high.2 - low.2) / 2
                + primitive_shared::wildfire::LEAF_HOLD_REACH)
                .min(primitive_shared::worldgen::BRANCH_REACH + primitive_shared::wildfire::LEAF_HOLD_REACH);
            let fallen = primitive_shared::wildfire::unsupported_leaves(look, middle, reach);
            let mut leaves: Vec<BlockChange> = Vec::new();
            for (x, y, z) in fallen {
                if ctx.world.set_block(x, y, z, BLOCK_AIR) {
                    leaves.push(BlockChange { global_x: x, global_y: y, global_z: z, block_id: BLOCK_AIR });
                }
            }
            for change in &leaves {
                ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
                notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
            }
            if !leaves.is_empty() {
                broadcast_changes(ctx, leaves);
            }
        }
    }
}

/// One tick of `logic::lightning`: a bolt, when the storm has one due.
///
/// **Once a minute at the most, and nothing at all when the sky is not a
/// storm** -- the first line of `Storm::step` is the weather. What it
/// costs when a bolt *is* due is a few hundred block reads (see
/// `Storm::draw`) and one message to everybody in earshot.
///
/// The storm's lock is taken twice, briefly, and never while a player's
/// is held: the metal a player is carrying is read between the two. Held
/// across, it would be the one place in this file where the storm and a
/// player state are locked together, and the rule here is that two locks
/// are held in one order or not at all.
pub(crate) fn step_lightning(ctx: &Arc<Context>, players: &[(PlayerId, (f32, f32, f32))], dt: f32) {
    let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
    let due = {
        let mut storm = ctx.storm.lock().unwrap_or_else(|e| e.into_inner());
        storm.step(weather, dt)
    };
    if !due || players.is_empty() {
        return;
    }
    // **What each player is holding**, which is the one thing about them
    // the sky cares about: an iron axe in the open is worth six blocks of
    // height (`lightning::METAL`). Read before the storm's lock is taken
    // again, and only on the tick a bolt is due -- a lock per player once
    // a minute.
    let metal: Vec<bool> = players
        .iter()
        .map(|&(id, _)| {
            let Some(handle) = ctx.registry.get(id) else {
                return false;
            };
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let held = state.inventory.block_in(state.selected_slot);
            matches!(
                primitive_shared::types::tool_tier(held),
                primitive_shared::blocks::Tier::Copper
                    | primitive_shared::blocks::Tier::Bronze
                    | primitive_shared::blocks::Tier::Iron
            )
        })
        .collect();
    let at = {
        let mut storm = ctx.storm.lock().unwrap_or_else(|e| e.into_inner());
        // One bolt near one player, chosen at random: a storm that threw
        // one at everybody at once would be a storm whose danger scaled
        // with how many people were logged in.
        let who = storm.pick(players.len());
        storm.draw(&*ctx.world, players[who].1, metal[who])
    };
    let Some(at) = at else {
        return;
    };
    strike(ctx, at);
}

/// What a bolt does where it lands: fire, or a burnt patch of turf; a
/// blow to anybody standing in it; and the flash and the crack, which is
/// the one thing with no block behind it.
pub(crate) fn strike(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    use primitive_shared::lightning as rules;
    // **It lights what it hits, and the trunk under it.** The first fuel
    // from the top -- a crown, a tuft, a roof -- takes the flame where the
    // bolt landed, and a trunk or a board within `CROWN_DEPTH` under that
    // takes one too, because a bolt runs down a tree and splits it.
    //
    // It used to light the trunk *only*, skipping everything that flashed
    // to air, and that was most of a wood: a bolt into the edge of a crown,
    // into a crown deeper than five, or into a meadow found no trunk and lit
    // nothing at all -- twelve bolts into a dry forest and not a flame.
    // Leaves and grass burn as blocks now (`wildfire::CROWN_BURN_SECONDS`),
    // so the crown it hits is a fire in its own right.
    let mut lit = false;
    for y in ((at.1 - CROWN_DEPTH).max(0)..=at.1).rev() {
        let Some(block) = ctx.world.cached_block(at.0, y, at.2) else {
            continue;
        };
        let Some(alight) = primitive_shared::wildfire::alight(block) else {
            continue;
        };
        let timber = primitive_shared::wildfire::fuel(block).is_some_and(primitive_shared::wildfire::Fuel::is_timber);
        if (!lit || timber) && ctx.world.set_block(at.0, y, at.2, alight) {
            ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
            // Through the same door every edit goes through, which is
            // what hands the new fire to the wildfire's own clock: it
            // adopts a burning block it has no clock for with a whole
            // burn (`Wildfire::on_block_changed`).
            notify_mechanics(ctx, at.0, y, at.2);
            broadcast_block(ctx, (at.0, y, at.2), alight);
            lit = true;
        }
        if timber {
            break;
        }
    }
    // Nothing burned: the ground is scorched instead, and a burnt patch
    // in a meadow is how a player finds out where the bolt went.
    if !lit {
        if let Some(block) = ctx.world.cached_block(at.0, at.1, at.2) {
            if let Some(bare) = rules::scorched(block) {
                if ctx.world.set_block(at.0, at.1, at.2, bare) {
                    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
                    notify_mechanics(ctx, at.0, at.1, at.2);
                    broadcast_block(ctx, at, bare);
                }
            }
            if !rules::is_left_alone(block) {
                let above = (at.0, at.1 + 1, at.2);
                // **On turf it lights the meadow's blades** rather than
                // laying ash (`wildfire::Fuel::Turf`): the grass a player
                // sees in a meadow is the turf's, and a bolt into a dry one
                // has to be able to start the fire everybody expects of it.
                // In a wet season the one cell burns out to the same ash.
                let left = if primitive_shared::ground::is_turf(block) {
                    primitive_shared::types::BLOCK_BURNING_GRASS
                } else {
                    rules::ASH
                };
                if ctx
                    .world
                    .cached_block(above.0, above.1, above.2)
                    .is_some_and(rules::may_leave_ash)
                    && ctx.world.set_block(above.0, above.1, above.2, left)
                {
                    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
                    notify_mechanics(ctx, above.0, above.1, above.2);
                    broadcast_block(ctx, above, left);
                }
            }
        }
    }
    // **Whoever was standing in it.** Through `strike_player`, like every
    // other blow, so the armour, the mods' veto and the death screen all
    // behave as they do for a boar. Metal armour making it worse was
    // rejected: the decision the mechanic asks for is already carried by
    // what a player *holds* (`lightning::METAL`), and a cuirass that
    // attracted bolts would make the best armour in the game a thing you
    // take off when it rains.
    let centre = (at.0 as f64 + 0.5, at.1 as f64 + 0.5, at.2 as f64 + 0.5);
    for handle in ctx.registry.handles() {
        let feet = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
        let (dx, dy, dz) = (feet.0 - centre.0, feet.1 - centre.1, feet.2 - centre.2);
        let damage = rules::hurt(((dx * dx + dy * dy + dz * dz).sqrt()) as f32);
        if damage <= 0.0 {
            continue;
        }
        let outcome = strike_player(
            ctx,
            &handle,
            damage,
            "was struck by lightning",
            primitive_shared::injury::Blow::Blunt,
        );
        report_vitals(ctx, &handle, outcome);
    }
    // ...and the light and the noise, to everybody who could see or hear
    // it. The client works the delay out from the distance itself: see
    // `ServerMessage::Lightning`.
    for handle in ctx.registry.handles() {
        let feet = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
        let (dx, dz) = (feet.0 - centre.0, feet.2 - centre.2);
        if dx * dx + dz * dz > (rules::HEARD_WITHIN as f64).powi(2) {
            continue;
        }
        handle.send(ServerMessage::Lightning { at: centre });
    }
    if ctx.options.logging {
        say!(ctx.admin.log, "[lightning] {} {} {}", at.0, at.1, at.2);
    }
}

/// How far under the cell it struck a bolt looks for something that will
/// hold a flame. A crown is four or five blocks deep; the trunk is under
/// it. See `strike`.
pub(crate) const CROWN_DEPTH: i32 = 5;

pub(crate) fn step_pits(ctx: &Arc<Context>, dt: f64) {
    let stepped = {
        let mut pits = ctx.pits.lock().unwrap_or_else(|e| e.into_inner());
        pits.step(&*ctx.world, dt, simulation::DEFAULT_TICK_BUDGET)
    };
    // With the pits' lock let go: `notify_mechanics` takes it.
    for change in &stepped.changes {
        notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
    }
    let cells: Vec<(i32, i32, i32)> = stepped
        .changes
        .iter()
        .map(|change| (change.global_x, change.global_y, change.global_z))
        .collect();
    if !stepped.changes.is_empty() {
        broadcast_changes(ctx, stepped.changes);
    }
    // A kiln that has fired its pottery holds fired pieces now.
    for at in cells {
        tell_pit_pottery(ctx, at);
    }
    if stepped.news.is_empty() {
        return;
    }
    for handle in ctx.registry.handles() {
        let feet = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
        for &(at, text) in &stepped.news {
            let (dx, dy, dz) = (
                at.0 as f32 + 0.5 - feet.0 as f32,
                at.1 as f32 + 0.5 - feet.1 as f32,
                at.2 as f32 + 0.5 - feet.2 as f32,
            );
            if dx * dx + dy * dy + dz * dz <= PIT_NEWS_REACH * PIT_NEWS_REACH {
                handle.send(ServerMessage::Chat {
                    from: None,
                    username: "server".to_string(),
                    text: text.to_string(),
                });
            }
        }
    }
}

/// Does what a gesture at a pit answered: the pack, the world, the words.
///
/// **A refusal is a banner and news is a chat line.** A gesture that
/// changed nothing -- seven logs, a side open, rain -- is the player being
/// told no, which the banner is for; one that did something and has
/// something to say about it goes in the chat, where "in an hour the
/// pottery is fired" can be read again in fifty minutes.
///
/// `paid`: the hand has already given what the gesture spent (`pit_gesture`),
/// which is the only way anything is spent at a pit now.
pub(crate) fn apply_pit_outcome(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    outcome: crate::logic::pits::Outcome,
    paid: bool,
) {
    let changed = paid || outcome.spent.is_some() || outcome.returned.is_some() || !outcome.wrote.is_empty();
    if paid || outcome.returned.is_some() {
        let (slot, left, spill) = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let slot = state.selected_slot;
            let spill = outcome.returned.map_or(0, |piece| state.inventory.add(piece, 1));
            state.inventory_dirty = true;
            (slot, state.inventory.block_in(slot), spill)
        };
        // A full pack leaves the pot at the player's feet rather than in the
        // pit it was just taken out of: the pit has already let it go.
        if let (Some(piece), true) = (outcome.returned, spill > 0) {
            let feet = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
            ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
                piece,
                spill,
                (feet.0, (feet.1 + 0.5), feet.2),
                (0.0, 0.0, 0.0),
                None,
                Instant::now(),
            );
        }
        held_slot_changed(ctx, handle.id, slot, left);
        send_inventory(handle);
        refresh_carried_weight(handle);
    }
    for (at, block) in outcome.wrote {
        ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
        notify_mechanics(ctx, at.0, at.1, at.2);
        broadcast_block(ctx, at, block);
        // After the block, so a client meets the pit before it meets what
        // is in it -- see `ServerMessage::PitPottery`.
        tell_pit_pottery(ctx, at);
    }
    // News to the log and a refusal to the banner, as it always went --
    // but as a code the client says in the player's language, where it was
    // a chat line and an error in English. See `ServerMessage::Said`.
    if let Some(said) = outcome.said {
        handle.send(ServerMessage::Said { said, to_log: changed });
    }
}

/// `ClientMessage::PileLog`: lays the log in the hand as a pile at `at`.
pub(crate) fn pile_log(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32)) {
    let (feet, held, dead) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        (state.position, state.inventory.block_in(state.selected_slot), state.vitals.is_dead())
    };
    if dead {
        return;
    }
    // The use gesture's reach, for the use gesture's reason.
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    if !primitive_shared::combat::block_within_reach(
        (feet.0, feet.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT), feet.2),
        primitive_shared::geometry::wide(centre),
    ) {
        return;
    }
    #[cfg(test)]
    interleave::here("pile_log: the hand was read");
    pit_gesture(ctx, handle, held, |pits, held| pits.lay_pile(&*ctx.world, at, held));
}

/// **A gesture at a pit, paid for before the pit hears of it.** The thing in
/// the hand -- `held`, as the caller read it -- comes out of the selected
/// square first, under the pack's lock and only if it is still there; the
/// pit is asked with it; and it goes back into the square if the pit took
/// nothing.
///
/// Why: the pit was asked first and the square paid after, with the take's
/// answer thrown away. A log swapped out of the hand, or the square changed
/// by another message, in between was a pile laid -- a log in the ground --
/// for a log that never left the pack.
pub(crate) fn pit_gesture(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    held: Option<primitive_shared::types::BlockId>,
    gesture: impl FnOnce(&mut logic::pits::Pits, Option<primitive_shared::types::BlockId>) -> logic::pits::Outcome,
) {
    let taken = match held {
        None => None,
        Some(held) => {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let slot = state.selected_slot;
            let stack = state.inventory.slots().get(slot).copied().flatten().filter(|stack| stack.block == held);
            match stack {
                Some(stack) if state.inventory.take_from(slot, 1) == 1 => {
                    Some((slot, primitive_shared::inventory::Stack::worn(stack.block, 1, stack.damage)))
                }
                // Not in the hand any more: nothing to pay with, nothing done.
                _ => return,
            }
        }
    };
    let mut outcome = gesture(&mut ctx.pits.lock().unwrap_or_else(|e| e.into_inner()), held);
    let paid = outcome.spent.take().is_some();
    if let (false, Some((slot, stack))) = (paid, taken) {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let left = match state.inventory.put_in_slot(slot, stack) {
            Some(refused) => state.inventory.add_worn(refused.block, refused.count, refused.damage),
            None => 0,
        };
        debug_assert_eq!(left, 0, "a thing taken out of the hand a moment ago had no room to go back");
    }
    apply_pit_outcome(ctx, handle, outcome, paid);
}

/// Flint struck at the ground: a firepit, if three sticks and a log lie on
/// it (`primitive_shared::pit::FIREPIT_STICKS`).
///
/// **TerraFirmaCraft's firepit, without its dice.** Its sticks and log are
/// thrown on the ground and struck, and so are these -- dropped from the
/// pack, lying in the cell over the block the player aims at. It never
/// fails: a fire that catches at random is a chore of re-striking, not a
/// decision. A strike at bare ground says nothing, because that is a
/// player holding flint and clicking at a field; a strike at a cell with
/// *some* of the makings says what is missing.
pub(crate) fn strike_firepit(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32)) {
    use primitive_shared::pit::{is_log, FIREPIT_LOGS, FIREPIT_STICKS};
    use primitive_shared::types::{block_kind, has_full_top, is_air, BLOCK_FIREPIT_LIT, BLOCK_STICK};
    let cell = (at.0, at.1 + 1, at.2);
    let floor = ctx.world.cached_block(at.0, at.1, at.2).is_some_and(has_full_top);
    let empty = ctx.world.cached_block(cell.0, cell.1, cell.2).is_some_and(is_air);
    if !floor || !empty {
        return;
    }
    // **Only dry wood catches** (`wet`): a firepit laid with sticks carried
    // through a river is laid, and it will not light until they have dried.
    // Counted apart so the refusal can say which it is -- "not enough" and
    // "wet" are two different things to go and fix.
    let dry = |block| !primitive_shared::wet::will_not_light(block);
    let is_stick = |block| block_kind(block) == BLOCK_STICK && dry(block);
    let is_dry_log = |block| is_log(block) && dry(block);
    {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        let sticks = items.count_lying_in(cell, is_stick);
        let logs = items.count_lying_in(cell, is_dry_log);
        let wet = items.count_lying_in(cell, |block| {
            (block_kind(block) == BLOCK_STICK || is_log(block)) && !dry(block)
        });
        if sticks == 0 && logs == 0 && wet == 0 {
            return;
        }
        if wet > 0 && (sticks < FIREPIT_STICKS || logs < FIREPIT_LOGS) {
            drop(items);
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::WoodWet });
            return;
        }
        if sticks < FIREPIT_STICKS || logs < FIREPIT_LOGS {
            drop(items);
            handle.send(ServerMessage::Said {
                said: primitive_shared::notice::Said::new(
                    primitive_shared::notice::Notice::FirepitWants,
                    &[FIREPIT_STICKS, FIREPIT_LOGS, sticks, logs],
                ),
                to_log: false,
            });
            return;
        }
        items.take_lying_in(cell, is_stick, FIREPIT_STICKS);
        items.take_lying_in(cell, is_dry_log, FIREPIT_LOGS);
    }
    if !ctx.fires.lock().unwrap_or_else(|e| e.into_inner()).light(cell) {
        return;
    }
    if !ctx.world.set_block(cell.0, cell.1, cell.2, BLOCK_FIREPIT_LIT) {
        ctx.fires.lock().unwrap_or_else(|e| e.into_inner()).extinguish(cell);
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    spend_striker(ctx, handle);
    notify_mechanics(ctx, cell.0, cell.1, cell.2);
    broadcast_block(ctx, cell, BLOCK_FIREPIT_LIT);
    game::rules::fire_lit(ctx, Some(handle), cell);
    // **Lighting a fire is knowing fire**, though no firepit was ever in the
    // pack -- the one door every other discovery comes through
    // (`send_inventory`). The ladder's fire rung is marked by it
    // (`ladder::LADDER`); the unlit kind, because that is what the rung
    // names and what a lit one goes back to.
    let learned = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.discovered.note(primitive_shared::types::BLOCK_FIREPIT)
    };
    if learned {
        send_discovered(handle);
    }
}

/// A pit kiln or a log pile broken: what went into it comes out.
pub(crate) fn spill_pit(ctx: &Arc<Context>, at: (i32, i32, i32), broken: primitive_shared::types::BlockId) {
    let out = ctx.pits.lock().unwrap_or_else(|e| e.into_inner()).broken(at, broken);
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
    for (block, count) in out {
        // Kept, as a chest's contents are (`spill_inventory`): the pots and
        // the logs were put away in it, not dropped.
        items.spawn_kept(block, count, 0, primitive_shared::geometry::wide(centre), (0.0, 0.0, 0.0), Instant::now());
    }
}

/// The `PitPottery` message for a cell, if a pit kiln is there: what is in
/// it, in the order it went in.
pub(crate) fn pit_pottery_message(ctx: &Arc<Context>, at: (i32, i32, i32)) -> Option<ServerMessage> {
    let block = ctx.world.cached_block(at.0, at.1, at.2)?;
    if !primitive_shared::pit::is_pit_kiln(block) {
        return None;
    }
    let pieces = ctx.pits.lock().unwrap_or_else(|e| e.into_inner()).pottery(at).to_vec();
    Some(ServerMessage::PitPottery { x: at.0, y: at.1, z: at.2, pieces })
}

/// Tells everyone who has the chunk what is in the pit kiln at `at` now.
/// Nothing, if there is no pit there -- a client forgets a pit's pottery
/// when the cell stops being a pit, which it hears as a block change.
pub(crate) fn tell_pit_pottery(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    let Some(message) = pit_pottery_message(ctx, at) else {
        return;
    };
    let (chunk_pos, _, _) = ChunkPos::from_global(at.0, at.2);
    for subscriber in ctx.registry.subscribers(chunk_pos) {
        subscriber.send(message.clone());
    }
}

/// Torches lit at a fire and fires struck with flint, through the call a
/// player's click takes, with a real world and a real pack.
#[cfg(test)]
#[path = "fire_gesture_tests.rs"]
mod fire_gesture_tests;
