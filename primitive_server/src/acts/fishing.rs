//! Fishing, and the traps that fish while nobody watches.
//!
//! A cast, a bite, a strike and a reel, with the rules in
//! `logic::fishing` and `primitive_shared::fishing`; here is what they need
//! from the world -- what kind of water the float landed in, how cold it
//! is, what lives there and how lively it is -- and what a catch puts in
//! the pack. Snares, pans and pit covers fill on the same clock, so they
//! are here beside the line rather than beside the blocks they are made of.

use crate::*;

/// The air at a cell of water, in degrees: what stands in for how cold the
/// water is when fishing asks (`fishing::cold_factor`). The climate's number,
/// so a lake in a snowfield is slow to fish for the reason a player standing
/// at it is cold.
pub(crate) fn water_c_at(ctx: &Arc<Context>, at: (i32, i32, i32), weather: primitive_shared::weather::Weather) -> f32 {
    let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
    climate::Ambient::of(
        &ctx.world,
        &fires,
        (at.0 as f32 + 0.5, at.1 as f32, at.2 as f32 + 0.5),
        ctx.clock.world_days(),
        weather,
    )
    .temperature_c
}

/// **A rod thrown.** See `logic::fishing` and `primitive_shared::fishing`
/// for the rules; this is the throw, the rolls and the refusals.
///
/// `power` is how long the player held the rod back, as
/// `fishing::cast_power` scores it. Where the float lands is worked out here
/// from the player's own transform and the same arc the client drew
/// (`fishing::cast_target`) -- **the client does not say where its float
/// went**, so a cast cannot be aimed anywhere the server did not already
/// believe the player was looking.
///
/// **The refusals are sent, and a client that did its sums shows its own
/// first.** The client walks the same arc through its own chunks and says
/// "too small" in the player's language without sending anything
/// (`cast_refusal` in the client); these English lines are for the cast it
/// could not judge -- a chunk it has not got, or a float that landed
/// somewhere its own arc did not.
pub(crate) fn cast_line(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, power: f32) {
    use primitive_shared::fishing;
    let (eye, look, slot, bait, rod_left) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        // The rod has to be in hand. A `CastLine` from a player holding a
        // stone is a client that has drifted or one that is lying, and
        // either way it is not a cast.
        if state.inventory.block_in(slot).map(primitive_shared::types::block_kind)
            != Some(primitive_shared::types::BLOCK_FISHING_ROD)
        {
            drop(state);
            send_line(handle, None);
            return;
        }
        let eye = (
            state.position.0 as f32,
            state.position.1 as f32 + primitive_shared::geometry::EYE_HEIGHT,
            state.position.2 as f32,
        );
        // The client camera's own basis, as `throw_from_slot` uses.
        let look = (
            state.yaw.cos() * state.pitch.cos(),
            state.pitch.sin(),
            state.yaw.sin() * state.pitch.cos(),
        );
        // How much of the rod is left, for where its line parts
        // (`fishing::line_limit`). Read at the cast: a rod does not wear
        // while it waits.
        let rod_left = state.inventory.slots().get(slot).copied().flatten().map_or(1.0, |stack| stack.condition());
        (eye, look, slot, bait_for(&state.inventory, slot), rod_left)
    };
    // **Every way out of here sends the float back as gone.** The client
    // drew a float the moment it threw, from its own copy of the arc; if
    // this side does not agree there is a cast, the picture has to be taken
    // away, or the player is left watching a float over a line nobody is
    // holding.
    let refuse = |why: Option<primitive_shared::notice::Notice>| {
        if let Some(what) = why {
            handle.send(ServerMessage::Notice { what });
        }
        send_line(handle, None);
    };
    let Some(at) = fishing::cast_target(eye, look, power, |x, y, z| ctx.world.cached_block(x, y, z)) else {
        refuse(Some(primitive_shared::notice::Notice::CastShort));
        return;
    };
    let Some(block) = ctx.world.cached_block(at.0, at.1, at.2) else {
        refuse(None);
        return;
    };
    let Some(spot) = fishing::survey(|x, y, z| ctx.world.cached_block(x, y, z), at) else {
        refuse(None);
        return;
    };
    let kind = water_kind(ctx, at, block);
    let habitat = habitat_at(ctx, at, kind);
    let moment = fishing_moment(ctx, at);
    // The fish the server has swimming near the float: what a player saw
    // rise there, and what makes casting at the rise worth it
    // (`fishing::shoal_factor`). Counted before the fishing lock is taken,
    // for the lock order `step_fishing` keeps.
    let fish_near = swimmers_near(ctx, (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5), fishing::SHOAL_REACH).len();
    let now = Instant::now();
    let mut fishing_state = ctx.fishing.lock().unwrap_or_else(|e| e.into_inner());
    let taken = fishing_state.pressure_at(at, now);
    let Some(mean) = fishing::rod_wait_seconds(spot, kind, moment, taken, fish_near, bait.map(|(_, bait)| bait)) else {
        let why = if spot.holds_fish() {
            primitive_shared::notice::Notice::TooShallowToFish
        } else {
            primitive_shared::notice::Notice::NoFishHere
        };
        drop(fishing_state);
        refuse(Some(why));
        return;
    };
    let bite_in = fishing_state.roll_wait(mean);
    let liveliness = liveliness_of(mean);
    fishing_state.cast(
        handle.id,
        crate::logic::fishing::Cast {
            float: at,
            slot,
            bite_in,
            mean,
            bait,
            hooked: None,
            habitat,
            taken,
            rod_left,
            phase: crate::logic::fishing::Phase::Settling(fishing::SETTLE_SECONDS),
            reeling: false,
            liveliness,
            joined_at: handle.joined_at,
        },
    );
    let cast = fishing_state.cast_of(handle.id);
    drop(fishing_state);
    // **The throw, for everybody watching**: the rod they saw drawn back
    // (`Gesture::digging`, while the client wound up) whips forward. Only a
    // cast that went in: a refused one never reached the water, and the
    // thrower was told why in words.
    handle
        .state
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .gesture
        .made(primitive_shared::protocol::Action::Cast);
    if let Some(cast) = cast {
        send_line(handle, Some(&cast));
    }
}

/// **What the water at `at` is, to a fish** (`fishing::Habitat`): its kind,
/// and the cold and the silt its colour is drawn from
/// (`worldgen::water_climate_of`) -- read off the column the float is in, at
/// the surface of the water there, so the fish follow the colour the player
/// is looking at.
pub(crate) fn habitat_at(
    ctx: &Arc<Context>,
    at: (i32, i32, i32),
    kind: primitive_shared::body::Water,
) -> primitive_shared::fishing::Habitat {
    // The surface of the column: the survey counted the depth down from it.
    let mut top = at.1;
    while top - at.1 < 32
        && ctx.world.cached_block(at.0, top + 1, at.2).is_some_and(primitive_shared::types::is_liquid)
    {
        top += 1;
    }
    let (chill, silt) = ctx.world.water_climate(at.0, at.2, top);
    primitive_shared::fishing::Habitat { kind, chill, silt }
}

/// **The hour and the sky at `at`, as a fish feels them**
/// (`fishing::Moment`): the clock, the weather and the weather that is
/// coming, the air at the water and the season.
///
/// One function for the rod and the rising fish, so the two can never read
/// the sky differently -- which is the whole promise of a rise.
pub(crate) fn fishing_moment(ctx: &Arc<Context>, at: (i32, i32, i32)) -> primitive_shared::fishing::Moment {
    let (weather, coming) = {
        let sky = ctx.sky.lock().unwrap_or_else(|e| e.into_inner());
        (sky.weather(), sky.coming())
    };
    primitive_shared::fishing::Moment {
        time_of_day: ctx.clock.time_of_day(),
        weather,
        coming,
        water_c: water_c_at(ctx, at, weather),
        season: primitive_shared::season::Season::at(ctx.clock.world_days()),
    }
}

/// Every swimmer within `reach` of `at`, as the server has them.
pub(crate) fn swimmers_near(
    ctx: &Arc<Context>,
    at: (f32, f32, f32),
    reach: f32,
) -> Vec<(primitive_shared::animals::Species, (f32, f32, f32))> {
    let animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
    primitive_shared::animals::Species::ALL
        .iter()
        .filter(|species| species.swims())
        .flat_map(|&species| animals.positions_of(species).into_iter().map(move |p| (species, p)))
        .filter(|&(_, p)| {
            let p = primitive_shared::geometry::narrow(ctx.world.wrap().beside(primitive_shared::geometry::wide(p), primitive_shared::geometry::wide(at)));
            let (dx, dy, dz) = (p.0 - at.0, p.1 - at.1, p.2 - at.2);
            dx * dx + dy * dy + dz * dz <= reach * reach
        })
        .collect()
}

/// **How good this water looks, as a byte**, for the float to twitch by.
///
/// The client has no numbers on the screen and is not given one: what it
/// gets is how often to make the float shiver, and a player reads "this is
/// a good spot" off a busy float exactly the way they read it off a real
/// one. Half a minute for a bite is a lively spot (255); three minutes is a
/// dead one (0).
pub(crate) fn liveliness_of(mean_seconds: f32) -> u8 {
    let good = (180.0 - mean_seconds) / 150.0;
    (good.clamp(0.0, 1.0) * 255.0) as u8
}

/// **Which bait goes on the hook**, and the slot it will be spent from.
///
/// The bait nearest the rod in the hotbar, counting outwards from the rod's
/// own slot. **A rule rather than a screen**: putting the worms beside the
/// rod and the meat at the far end is how a player says "fish for what the
/// worms catch", and it is done by dragging one stack, in the pack they
/// already have open, with nothing new drawn anywhere. The alternatives
/// weighed were a bait slot on the inventory screen (a screen, for one
/// item), the best bait for the water (which takes the decision away, and
/// the decision is the feature) and asking every cast (a dialogue in the
/// middle of a throw).
pub(crate) fn bait_for(
    inventory: &primitive_shared::inventory::Inventory,
    rod_slot: usize,
) -> Option<(usize, primitive_shared::fishing::Bait)> {
    let hotbar = primitive_shared::inventory::HOTBAR_SLOTS;
    let mut order: Vec<usize> = (0..hotbar).collect();
    order.sort_by_key(|&slot| slot.abs_diff(rod_slot));
    order.into_iter().find_map(|slot| {
        let block = inventory.block_in(slot)?;
        Some((slot, primitive_shared::fishing::Bait::of_block(block)?))
    })
}

/// What the line is doing, to the hand holding it.
pub(crate) fn send_line(handle: &Arc<players::PlayerHandle>, cast: Option<&crate::logic::fishing::Cast>) {
    let (float, phase, strain, liveliness, run) = match cast {
        Some(cast) => {
            // The strain as a share of what parts *this* line, so a worn
            // rod's gauge fills sooner (`fishing::Fight::tension`).
            let (strain, run) = match cast.phase {
                crate::logic::fishing::Phase::Fighting(fight) => {
                    ((fight.tension() * 255.0) as u8, (fight.running() * 255.0) as u8)
                }
                _ => (0, 0),
            };
            (Some(cast.float), cast.phase.code(), strain, cast.liveliness, run)
        }
        None => (None, 0, 0, 0, 0),
    };
    handle.send(ServerMessage::Line {
        float,
        phase,
        strain,
        liveliness,
        run,
    });
}

/// The fish out of a trap and into the pack, and the trap left set.
///
/// Whatever does not fit falls at the player's feet, as the resin off a
/// trunk does: the trap is emptied either way, because a trap that stayed
/// full for want of room in a pack would stop fishing for a reason the
/// player standing at it cannot see.
pub(crate) fn empty_trap(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) {
    use primitive_shared::types::{trap_catch, BLOCK_FISH_TRAP};
    let caught = trap_catch(block);
    if caught == 0 {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::TrapEmpty });
        return;
    }
    // Over the full trap that was read, or two hands empty it twice.
    if !ctx.world.replace_block(at.0, at.1, at.2, block, BLOCK_FISH_TRAP) {
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    notify_mechanics(ctx, at.0, at.1, at.2);
    broadcast_block(ctx, at, BLOCK_FISH_TRAP);
    land_fish(ctx, handle, u32::from(caught));
}

/// Takes away every pit cover somebody heavy is standing on, if there is a
/// hole under it (`pitfall::gives_way`), and says so to everybody.
///
/// **The cell the feet are in, read a hair below them**: a cover is an
/// eighth of a block deep, so a deer standing on one has its feet an eighth
/// above the cell's floor, inside the cover's cell. Only that cell -- a body
/// is not asked about the four it overlaps, because a trap that caught
/// whatever brushed its edge would be a trap nobody could walk round.
pub(crate) fn collapse_pit_covers(ctx: &Arc<Context>, feet: impl Iterator<Item = (f32, f32, f32)>) {
    let mut written = Vec::new();
    for at in feet {
        let (x, y, z) = (at.0.floor() as i32, (at.1 - 0.05).floor() as i32, at.2.floor() as i32);
        let (Some(cover), Some(below)) = (ctx.world.cached_block(x, y, z), ctx.world.cached_block(x, y - 1, z)) else {
            continue;
        };
        if !primitive_shared::pitfall::gives_way(cover, below) {
            continue;
        }
        if !ctx.world.set_block(x, y, z, primitive_shared::types::BLOCK_AIR) {
            continue;
        }
        ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
        notify_mechanics(ctx, x, y, z);
        written.push(primitive_shared::protocol::BlockChange { global_x: x, global_y: y, global_z: z, block_id: primitive_shared::types::BLOCK_AIR });
    }
    if !written.is_empty() {
        broadcast_changes(ctx, written);
    }
}

/// A hand at a snare: the hare laid on the ground where it hung and the
/// snare into the pack, or a robbed snare set again (`snare`).
///
/// **The hare is a carcass in the snare's own cell**, the one a speared hare
/// would have left, and butchered there with a knife: the snare took the
/// chase out of the hunt, not the knife. The snare goes into the pack rather
/// than staying set, because the place it caught in is the place a player
/// may now want to move it from -- and setting it again is one placement.
pub(crate) fn tend_snare(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) {
    use primitive_shared::types::{block_kind, BLOCK_SNARE, BLOCK_SNARE_CAUGHT, BLOCK_SNARE_SPRUNG};
    let now = match block_kind(block) {
        BLOCK_SNARE_CAUGHT => primitive_shared::animals::carcass_at_stage(primitive_shared::animals::Species::Hare, 0),
        BLOCK_SNARE_SPRUNG => BLOCK_SNARE,
        _ => {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::SnareEmpty });
            return;
        }
    };
    // Over the snare that was read, or two hands take one snare twice.
    if !ctx.world.replace_block(at.0, at.1, at.2, block, now) {
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    notify_mechanics(ctx, at.0, at.1, at.2);
    broadcast_block(ctx, at, now);
    if block_kind(block) == BLOCK_SNARE_CAUGHT {
        land_catch(ctx, handle, BLOCK_SNARE, 1);
    }
}

/// A hand at a salt pan: a jug of the sea poured into an empty one, or the
/// crust scraped out of a dry one (`saltpan`).
///
/// A jug of river water is refused and said so, as the boiling row refuses
/// it: fresh water dries to nothing, and a pan that took it would be a day
/// of waiting for a player to find that out.
pub(crate) fn tend_pan(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) {
    use primitive_shared::types::{
        block_kind, vessel_water, BLOCK_JUG, BLOCK_JUG_WATER, BLOCK_SALT, BLOCK_SALT_PAN, BLOCK_SALT_PAN_SALT,
    };
    match block_kind(block) {
        BLOCK_SALT_PAN_SALT => {
            // Over the crust that was read, or two hands scrape it twice.
            if !ctx.world.replace_block(at.0, at.1, at.2, block, BLOCK_SALT_PAN) {
                return;
            }
            ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
            notify_mechanics(ctx, at.0, at.1, at.2);
            broadcast_block(ctx, at, BLOCK_SALT_PAN);
            land_catch(ctx, handle, BLOCK_SALT, primitive_shared::saltpan::YIELD);
        }
        BLOCK_SALT_PAN => {
            let (slot, held) = {
                let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                (state.selected_slot, state.inventory.block_in(state.selected_slot))
            };
            let Some(jug) = held.filter(|&b| block_kind(b) == BLOCK_JUG_WATER) else {
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PanWantsSea });
                return;
            };
            if vessel_water(jug) != primitive_shared::body::Water::Salt {
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PanFreshWater });
                return;
            }
            let brine = primitive_shared::saltpan::brine(0);
            if !ctx.world.replace_block(at.0, at.1, at.2, block, brine) {
                return;
            }
            ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
            notify_mechanics(ctx, at.0, at.1, at.2);
            broadcast_block(ctx, at, brine);
            let (spare, left, feet) = {
                let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                state.inventory.take_from(slot, 1);
                // Into the slot the full one left, if it is empty now; a
                // stack of full jugs keeps its slot and the empty one goes
                // wherever there is room.
                let spare = if state.inventory.block_in(slot).is_none() {
                    state.inventory.put_in_slot(slot, primitive_shared::inventory::Stack::new(BLOCK_JUG, 1)).map_or(0, |s| s.count)
                } else {
                    state.inventory.add(BLOCK_JUG, 1)
                };
                state.inventory_dirty = true;
                (spare, state.inventory.block_in(slot), state.position)
            };
            if spare > 0 {
                ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
                    BLOCK_JUG,
                    spare,
                    (feet.0, feet.1 + 0.5, feet.2),
                    (0.0, 0.0, 0.0),
                    None,
                    Instant::now(),
                );
            }
            held_slot_changed(ctx, handle.id, slot, left);
            send_inventory(handle);
            refresh_carried_weight(handle);
        }
        _ => {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PanDrying });
        }
    }
}

/// `count` raw fish into a player's pack, and what will not fit at their
/// feet. What a trap ends in; a rod lands a *species*, whose drops are
/// whatever that fish is worth -- see `land_catch`.
pub(crate) fn land_fish(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, count: u32) {
    use primitive_shared::types::BLOCK_RAW_FISH;
    let (spare, feet) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let spare = state.inventory.add(BLOCK_RAW_FISH, count);
        state.inventory_dirty = true;
        (spare, state.position)
    };
    if spare > 0 {
        ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
            BLOCK_RAW_FISH,
            spare,
            (feet.0, (feet.1 + 0.5), feet.2),
            (0.0, 0.0, 0.0),
            None,
            Instant::now(),
        );
    }
    send_inventory(handle);
    refresh_carried_weight(handle);
}

/// Whatever a fish is worth, into the pack, and the rest at the player's
/// feet. `land_fish`'s body for any block, because a rod lands
/// `Species::drops` now and a species may one day drop something that is not
/// a fish.
pub(crate) fn land_catch(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    block: primitive_shared::types::BlockId,
    count: u32,
) {
    let (spare, feet) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let spare = state.inventory.add(block, count);
        state.inventory_dirty = true;
        (spare, state.position)
    };
    if spare > 0 {
        ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
            block,
            spare,
            (feet.0, (feet.1 + 0.5), feet.2),
            (0.0, 0.0, 0.0),
            None,
            Instant::now(),
        );
    }
    send_inventory(handle);
    refresh_carried_weight(handle);
}

/// One step of the rot clock over every trap: `rot::Rot::pass` calls it.
///
/// **Two locks, in the rot pass's order**: the fire map (for the air over
/// the water) and then the traps. The blocks are written with both let go,
/// because `notify_mechanics` takes the traps' lock again.
pub(crate) fn fill_traps(ctx: &Arc<Context>, world_time: f32, weather: primitive_shared::weather::Weather) {
    use logic::fishing::Setting;
    use primitive_shared::{fishing, saltpan, snare};
    // Where everybody is, read before the locks below: a hare keeps off a
    // person (`snare::KEEPS_OFF`), and no player's state is held under the
    // traps' lock.
    let people: Vec<(f32, f32, f32)> = ctx
        .registry
        .handles()
        .iter()
        .map(|h| primitive_shared::geometry::narrow(h.state.lock().unwrap_or_else(|e| e.into_inner()).position))
        .collect();
    let changes = {
        let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
        let mut traps = ctx.fishing.lock().unwrap_or_else(|e| e.into_inner());
        traps.step_traps(|at| {
            let block = ctx.world.cached_block(at.0, at.1, at.2)?;
            let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
            // **A snare**: the cover round it, the snares beside it, and
            // whether anybody is near enough for a hare to smell.
            if snare::is_snare(block) {
                let (mut cover, mut cells, mut neighbours) = (0u32, 0u32, 0u32);
                let reach = snare::COVER_REACH.max(snare::SHARED_RUN);
                for dx in -reach..=reach {
                    for dz in -reach..=reach {
                        if (dx, dz) == (0, 0) {
                            continue;
                        }
                        let (x, z) = (at.0 + dx, at.2 + dz);
                        if dx.abs() <= snare::COVER_REACH && dz.abs() <= snare::COVER_REACH {
                            cells += 1;
                            if (at.1..=at.1 + 1).any(|y| ctx.world.cached_block(x, y, z).is_some_and(snare::is_cover)) {
                                cover += 1;
                            }
                        }
                        if (at.1 - 1..=at.1 + 1).any(|y| ctx.world.cached_block(x, y, z).is_some_and(snare::is_snare)) {
                            neighbours += 1;
                        }
                    }
                }
                let near = people.iter().any(|p| {
                    (p.0 - centre.0).hypot(p.2 - centre.2) < snare::KEEPS_OFF && (p.1 - centre.1).abs() < snare::KEEPS_OFF
                });
                let chance = snare::catch_chance(cover as f32 / cells.max(1) as f32, near, neighbours);
                return Some((block, Setting::Ground(chance)));
            }
            // **A salt pan**: the rain on it, a roof over it, the air.
            if saltpan::is_pan(block) {
                let air = climate::Ambient::of(&ctx.world, &fires, centre, world_time, weather);
                return Some((
                    block,
                    Setting::Sky { rained_on: air.getting_wet, roofed: air.sheltered, air_c: air.temperature_c },
                ));
            }
            let chance = match fishing::trap_water(|x, y, z| ctx.world.cached_block(x, y, z), at) {
                None => 0.0,
                Some((spot, side)) => {
                    let water = ctx
                        .world
                        .cached_block(side.0, side.1, side.2)
                        .unwrap_or(primitive_shared::types::BLOCK_WATER);
                    let air = climate::Ambient::of(
                        &ctx.world,
                        &fires,
                        (side.0 as f32 + 0.5, side.1 as f32, side.2 as f32 + 0.5),
                        world_time,
                        weather,
                    )
                    .temperature_c;
                    fishing::trap_chance(spot, water_kind(ctx, side, water), air)
                }
            };
            Some((block, Setting::Water(chance)))
        })
    };
    let mut written = Vec::with_capacity(changes.len());
    for change in changes {
        if !ctx.world.set_block(change.global_x, change.global_y, change.global_z, change.block_id) {
            continue;
        }
        notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
        written.push(change);
    }
    if !written.is_empty() {
        broadcast_changes(ctx, written);
    }
}

/// The lines in the water, once a tick: the ones let go of are gone, the
/// ones a fish is nibbling go under, and the ones that were fought up come
/// into the pack.
///
/// **What "let go of" is**, asked of every line (`logic::fishing`): the
/// fisher still connected -- the same connection, not the next one handed the
/// same number -- alive, with the rod still in the slot it was cast from and
/// that slot still in hand, within `fishing::CAST_HOLDS` of the float, and
/// the float still on water. The client asks the same of its own float.
///
/// **No player's state is held under the traps' lock.** Every edit path
/// ends in `notify_mechanics`, which takes the traps' lock, and some of them
/// get there holding a player; so what each fisher is doing is read first,
/// with the traps let go, and the lines are stepped against that copy.
pub(crate) fn step_fishing(ctx: &Arc<Context>, dt: f32) {
    use crate::logic::fishing::CastEvent;
    use primitive_shared::types::{block_kind, is_liquid, BLOCK_FISHING_ROD};
    let fishers = ctx.fishing.lock().unwrap_or_else(|e| e.into_inner()).fishers();
    if fishers.is_empty() {
        return;
    }
    // Player -> (connection began, eye, slot in hand holding a rod, alive).
    let mut seen = std::collections::HashMap::new();
    for player in fishers {
        let Some(handle) = ctx.registry.get(player) else { continue };
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        let rod = state.inventory.block_in(slot).map(block_kind) == Some(BLOCK_FISHING_ROD);
        let eye = (state.position.0, state.position.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT), state.position.2);
        seen.insert(player, (handle.joined_at, eye, rod.then_some(slot), !state.vitals.is_dead()));
    }
    // What the water holds, asked once per cast that needs it and never
    // under the fishing lock: `rod_species` walks the species table and the
    // biome, and the lock is held while every line in the world is stepped.
    let events = {
        let mut fishing = ctx.fishing.lock().unwrap_or_else(|e| e.into_inner());
        fishing.step_casts(
            dt,
            |player, cast| {
                let Some(&(joined_at, eye, rod_slot, alive)) = seen.get(&player) else {
                    return false;
                };
                joined_at == cast.joined_at
                    && alive
                    && rod_slot == Some(cast.slot)
                    && primitive_shared::fishing::cast_holds(primitive_shared::geometry::narrow(eye), cast.float)
                    && ctx.world.cached_block(cast.float.0, cast.float.1, cast.float.2).is_some_and(is_liquid)
            },
            |_, cast, which, size| {
                let spot = primitive_shared::fishing::survey(|x, y, z| ctx.world.cached_block(x, y, z), cast.float)?;
                let biome = ctx.world.biome_at(cast.float.0, cast.float.2);
                let bait = cast.bait.map(|(_, bait)| bait);
                let species = primitive_shared::fishing::rod_species(biome, spot, cast.habitat, bait, which)?;
                let odds = primitive_shared::fishing::size_odds(spot, cast.habitat, cast.taken, bait);
                Some((species, primitive_shared::fishing::roll_size(odds, size)))
            },
        )
    };
    for (player, cast, event) in events {
        let Some(handle) = ctx.registry.get(player) else { continue };
        match event {
            // The float moving -- a tremble, a dip, the take, a tremble
            // that came to nothing -- and the strain on a fish that is on:
            // each is only the picture changing, and the picture is `Line`.
            // The player has the dip and the take (`fishing::Bite::window`)
            // to strike in.
            CastEvent::Settled
            | CastEvent::Nibbled
            | CastEvent::LeftIt
            | CastEvent::Dipped
            | CastEvent::Took
            | CastEvent::Straining => send_line(&handle, Some(&cast)),
            // The window closed: something ate the bait and went. The line
            // fishes on, barer than it was.
            CastEvent::Missed => {
                spend_bait(ctx, &handle, &cast, false);
                send_line(&handle, Some(&cast));
            }
            CastEvent::Landed(species, size) => {
                // **The fish, in the amount its size is worth**
                // (`fishing::catch_count`), and whatever else it gives -- a
                // fish that one day drops more than meat keeps its other
                // drops whatever its size.
                for &(block, count) in species.drops() {
                    let count = if block == primitive_shared::types::BLOCK_RAW_FISH {
                        primitive_shared::fishing::catch_count(species, size)
                    } else {
                        count
                    };
                    land_catch(ctx, &handle, block, count);
                }
                // ...and what it was, for the client to say in the player's
                // own words. See `ServerMessage::Caught`.
                handle.send(ServerMessage::Caught { species, size: size.code() });
                // The bait went with the fish, and the spot is that much
                // more fished out.
                spend_bait(ctx, &handle, &cast, false);
                ctx.fishing
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .fish_taken(cast.float, Instant::now());
                wear_rod(ctx, &handle, cast.slot, 1);
                send_line(&handle, None);
            }
            // **The line parted.** The fish, the bait and (if it was a fly)
            // the fly go with it -- see `fishing::Bait::keeps`.
            //
            // Nothing is said from here. The client knows a line that was
            // fighting and is now out of the water with no fish in the pack,
            // and it says so in the player's own language
            // (`Msg::FishingLineGone`); an English sentence from the server
            // as well would be the same news twice, in the wrong language
            // second.
            //
            // **...and the rod takes the jolt** (`fishing::snap_shock`): a
            // heavy fish lost is several fish of the rod's life, and a rod
            // that had fewer than that left breaks in the hand -- which
            // `wear_rod` says with the rod's own notice.
            CastEvent::Lost(species, size) => {
                spend_bait(ctx, &handle, &cast, true);
                wear_rod(ctx, &handle, cast.slot, primitive_shared::fishing::snap_shock(species, size));
                send_line(&handle, None);
            }
            CastEvent::Ended => send_line(&handle, None),
        }
    }
}

/// **The fish breaking the surface**, once a tick, near whoever is there to
/// see it: a ring over a swimmer near the top, now and then a fish clean out
/// of the water, told to everybody within `fishing::RISE_SEEN`.
///
/// Off the swimmers the server has, at the rate the rod's own appetite
/// gives (`logic::fishing::Fishing::rises`), so the water a player reads is
/// the water the rod fishes. Per player, because the hour is everybody's
/// but the cold is the water's: a lake in the snow and a lake in the valley
/// at the same dusk rise differently, as they bite differently.
pub(crate) fn step_rises(ctx: &Arc<Context>, dt: f32) {
    use primitive_shared::fishing::{RISE_DEPTH, RISE_SEEN};
    let watchers: Vec<(f32, f32, f32)> = ctx
        .registry
        .handles()
        .iter()
        .map(|handle| {
            let at = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
            (at.0 as f32, at.1 as f32, at.2 as f32)
        })
        .collect();
    if watchers.is_empty() {
        return;
    }
    let swimmers: Vec<(primitive_shared::animals::Species, (f32, f32, f32))> = {
        let animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
        primitive_shared::animals::Species::ALL
            .iter()
            .filter(|species| species.swims())
            .flat_map(|&species| animals.positions_of(species).into_iter().map(move |p| (species, p)))
            .collect()
    };
    if swimmers.is_empty() {
        return;
    }
    let near = |a: (f32, f32, f32), b: (f32, f32, f32), reach: f32| {
        let a = primitive_shared::geometry::narrow(ctx.world.wrap().beside(primitive_shared::geometry::wide(a), primitive_shared::geometry::wide(b)));
        let (dx, dz) = (a.0 - b.0, a.2 - b.2);
        dx * dx + dz * dz <= reach * reach
    };
    // Where the top of the water is over a fish, if it is near enough the
    // top to break it: the column climbed while it is water, and the top
    // cell's own surface.
    let surface_over = |at: (f32, f32, f32)| -> Option<f32> {
        let (x, z) = (at.0.floor() as i32, at.2.floor() as i32);
        let mut y = at.1.floor() as i32;
        let mut top = None;
        while (y as f32) < at.1 + RISE_DEPTH + 1.0 {
            match ctx.world.cached_block(x, y, z) {
                Some(block) if primitive_shared::types::is_liquid(block) => {
                    top = Some(y as f32 + primitive_shared::fluid::surface_height(block));
                    y += 1;
                }
                _ => break,
            }
        }
        // Water all the way up past the reach is a fish too deep to rise;
        // anything but air over the top is ice, or a jetty, and no ring.
        let top = top?;
        let open = ctx.world.cached_block(x, y, z).is_some_and(|block| block == primitive_shared::types::BLOCK_AIR);
        (open && top - at.1 <= RISE_DEPTH).then_some(top)
    };
    let mut rises = Vec::new();
    let mut counted = vec![false; swimmers.len()];
    for &watcher in &watchers {
        // Each fish is rolled once a tick however many people are near it,
        // with the moment of the first of them: two players at one lake must
        // not make its fish rise twice as often.
        let mut mine = Vec::new();
        for (i, &fish) in swimmers.iter().enumerate() {
            if !counted[i] && near(fish.1, watcher, RISE_SEEN) {
                counted[i] = true;
                mine.push(fish);
            }
        }
        if mine.is_empty() {
            continue;
        }
        let cell = (watcher.0.floor() as i32, watcher.1.floor() as i32, watcher.2.floor() as i32);
        let moment = fishing_moment(ctx, cell);
        let rolled = ctx.fishing.lock().unwrap_or_else(|e| e.into_inner()).rises(dt, moment, &mine, surface_over);
        rises.extend(rolled);
    }
    for rise in rises {
        for handle in ctx.registry.handles() {
            let at = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
            if near((at.0 as f32, at.1 as f32, at.2 as f32), rise.at, RISE_SEEN) {
                handle.send(ServerMessage::FishRise { x: rise.at.0, y: rise.at.1, z: rise.at.2, leap: rise.leap });
            }
        }
    }
}

/// One of whatever the bait was, out of the pack it was in.
///
/// **A fly is not eaten** (`fishing::Bait::keeps`), so it is taken only when
/// the line parts. Taken by *kind* from the whole pack rather than from the
/// slot it was found in, because a stack that ran out and was topped up from
/// the pack is the same bait to the player.
pub(crate) fn spend_bait(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    cast: &crate::logic::fishing::Cast,
    line_parted: bool,
) {
    let Some((slot, bait)) = cast.bait else { return };
    // **The fly is the exception, and the broken line is the exception to
    // the exception.** A worm is eaten whether the fish is landed or lost;
    // a fly is taken apart by neither, and only goes when it goes into the
    // lake on the end of a parted line. See `fishing::Bait::keeps`.
    if bait.keeps() && !line_parted {
        return;
    }
    let took = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        // **From the slot it was found in while that slot still holds the
        // same bait**, and only then by the bait's own item: one bait is
        // several items now (bilberries are berries to a fish,
        // `Bait::of_block`), and taking `bait.block()` alone left a hook
        // baited with bilberries costing nothing when the pack held none of
        // the red ones.
        let same = state.inventory.block_in(slot).is_some_and(|b| primitive_shared::fishing::Bait::of_block(b) == Some(bait));
        let from = if same { Some(slot) } else {
            state.inventory.slots().iter().position(|s| s.is_some_and(|s| primitive_shared::fishing::Bait::of_block(s.block) == Some(bait)))
        };
        let took = from.is_some_and(|slot| state.inventory.take_from(slot, 1) == 1);
        state.inventory_dirty |= took;
        took
    };
    if took {
        send_inventory(handle);
        refresh_carried_weight(handle);
    }
    let _ = ctx;
}

/// **A fish landed is what wears a rod**, and so is a line that parted: a
/// cast that came to nothing has cost the line nothing.
///
/// `times` fish of its life: one for a landing, more for the jolt of a line
/// parting under a heavy fish (`fishing::snap_shock`). Stopped at the break:
/// a rod that is gone is not worn further, and the slot it left is not the
/// next tool's to pay for.
pub(crate) fn wear_rod(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, slot: usize, times: u32) {
    let wear = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut wear = primitive_shared::inventory::Wear::None;
        for _ in 0..times.max(1) {
            wear = state.inventory.wear_tool(slot);
            if !matches!(wear, primitive_shared::inventory::Wear::Worn) {
                break;
            }
        }
        state.inventory_dirty |= !matches!(wear, primitive_shared::inventory::Wear::None);
        wear
    };
    match wear {
        primitive_shared::inventory::Wear::None => {}
        primitive_shared::inventory::Wear::Worn => send_inventory(handle),
        primitive_shared::inventory::Wear::Broke => {
            send_inventory(handle);
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::LineParted });
        }
    }
    let _ = ctx;
}

/// **The strike**, from the hand. See `fishing::Strike` for the three
/// answers and `logic::fishing::Fishing::strike` for which one this is.
pub(crate) fn strike_line(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let (answer, cast) = {
        let mut fishing = ctx.fishing.lock().unwrap_or_else(|e| e.into_inner());
        let answer = fishing.strike(handle.id);
        (answer, fishing.cast_of(handle.id))
    };
    match answer {
        primitive_shared::fishing::Strike::Hooked => send_line(handle, cast.as_ref()),
        // **The server refusing an impossible strike is the whole of the
        // timing rule.** A client that struck early loses the cast here,
        // whatever it drew -- and is told only by the float going, because
        // an honest client has already said "you struck at nothing" in the
        // player's own language (`Msg::FishingStruckAtNothing`).
        primitive_shared::fishing::Strike::TooEarly => send_line(handle, cast.as_ref()),
        primitive_shared::fishing::Strike::NotFishing => {}
    }
}

/// The hand pulling, or giving line.
pub(crate) fn reel_line(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, pulling: bool) {
    ctx.fishing.lock().unwrap_or_else(|e| e.into_inner()).reel(handle.id, pulling);
}

/// The line out of the water, because the player asked.
pub(crate) fn reel_in_line(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let had = ctx.fishing.lock().unwrap_or_else(|e| e.into_inner()).reel_in(handle.id);
    if had.is_some() {
        send_line(handle, None);
    }
}
