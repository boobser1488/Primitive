//! What the crosshair is on, and what pressing at it asks the server.
//!
//! The block, the face, the animal or the player under the crosshair;
//! the break, the dig and the blow that follow; a block placed, the fire
//! within reach of a recipe, and the transform (and what is held) sent
//! while all of it happens. The client predicts all of these and decides
//! none of them.

use crate::*;

/// Who a blow is aimed at.
///
/// Players before animals, which is the order a swing should resolve in:
/// a person in front of a deer takes the blow, and a deer in front of a
/// wall stops the wall coming apart.
#[derive(Clone, Copy)]
pub(crate) enum Aimed {
    Player(PlayerId),
    Animal(primitive_shared::protocol::EntityId),
}

/// Sends a blow that has just landed.
///
/// Nothing is decided here. How often a blow comes is `hand::Strikes`'s,
/// and reach, damage and whether the target is still alive are the
/// server's, judged against its own positions on arrival.
///
/// **With the look it landed on**: which way the eye was pointed when the
/// blow went in. The server casts it at its own copy of the target and says
/// where on the body it landed (`hit`); nothing else about the blow is the
/// client's to say.
pub(crate) fn send_blow(target: Aimed, look: Vec3, net: &network::NetworkHandle, debug_stats: &mut DebugStats) {
    let aim = [look.x, look.y, look.z];
    net.send(match target {
        Aimed::Player(target) => ClientMessage::AttackAimed { target, aim },
        Aimed::Animal(target) => ClientMessage::AttackEntityAimed { target, aim },
    });
    debug_stats.network_messages_out_this_second += 1;
}

/// The animal under the crosshair that a blow with `held` would reach.
///
/// The twin of `player_under_crosshair`, and it asks the one thing the
/// server cannot: line of sight. The server knows where everything is
/// and nothing about what is between them.
pub(crate) fn animal_under_crosshair(
    entities: &logic::entities::Entities,
    chunks: &ChunkManager,
    camera: &Camera,
    held: Option<primitive_shared::types::BlockId>,
) -> Option<primitive_shared::protocol::EntityId> {
    use primitive_shared::combat;

    let forward = camera.forward();
    // The weapon decides how far the swing carries: a spear is two
    // metres of haft, a knife an arm's length. See `combat::reach_with`.
    let (target, distance) =
        entities.aimed_at(camera.position, forward, combat::reach_with(held))?;
    if physics::raycast_blow(chunks, camera.position, forward, distance).is_some() {
        return None;
    }
    Some(target)
}

/// The player under the crosshair that a blow with `held` would reach.
///
/// Whether anyone is there *at all*, not whether a punch is due: the
/// caller keeps mining out of the way on it, and the wall behind someone
/// must not quietly start coming apart in the gaps between swings.
///
/// Line of sight is decided here and not trusted by the server, which
/// knows how far apart two players are and nothing about what is between
/// them. The rate used to be decided here as well, against a `last_swing`
/// instant; it is `hand::Strikes` now, because a thrust that lands late
/// has to be timed from when it started and not from when it was sent.
pub(crate) fn player_under_crosshair(
    players: &RemotePlayers,
    chunks: &ChunkManager,
    camera: &Camera,
    held: Option<primitive_shared::types::BlockId>,
) -> Option<PlayerId> {
    use primitive_shared::combat;

    let forward = camera.forward();
    let (target, distance) =
        players.aimed_at(camera.position, forward, combat::reach_with(held))?;
    // Whatever the ray meets first wins. A punch that lands through a
    // wall is the sort of thing a player remembers about a game -- and one
    // that cannot land through grass is too (`physics::raycast_blow`).
    if physics::raycast_blow(chunks, camera.position, forward, distance).is_some() {
        return None;
    }
    Some(target)
}

/// What the right click is pointed at.
///
/// **Water counts here and nowhere else.** Everything else that casts a
/// ray -- mining, placing, the crack overlay -- must pass straight
/// through a lake to the bed under it; the right click is the one
/// gesture whose answer *is* the lake, because drinking from a river is
/// a right click at a river. See `geometry::block_box_for_aim` for what
/// this cost while it was not true: every drinking rule on the server
/// was unreachable, and the game simply did nothing when a thirsty
/// player clicked at water.
pub(crate) fn aimed_block(chunks: &ChunkManager, camera: &Camera) -> Option<((i32, i32, i32), BlockId)> {
    // **Under water the right click looks through the water**, the pick's
    // way (`aimed_block_to_mine`). A swimmer's ray began in water and stopped
    // at the first cell of it, so a fish trap an arm's length away on the
    // bed could not be emptied from beside it -- the click drank the lake.
    // Only when nothing solid is in reach is the water itself the answer,
    // so a drink is still a click away from the surface as it always was.
    let eye = camera.position;
    let submerged = chunks
        .block_at(eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32)
        .is_some_and(primitive_shared::types::is_liquid);
    if submerged {
        if let Some(hit) = aimed_block_for(chunks, camera, false) {
            return Some(hit);
        }
    }
    aimed_block_for(chunks, camera, true)
}

/// What the swing is pointed at: the same ray, **blind to water**.
///
/// ## The bug this exists to end
///
/// A player reported that nothing can be broken under water. It could not,
/// and the cause is one flag two gestures were sharing. Water was let into
/// the aim ray so that a right click at a river could be a drink -- the
/// comment on [`aimed_block`] says so -- and the pick was aiming down the
/// same ray. Under water, or across the surface of a lake from the bank,
/// that ray stops at the first cell of water; `is_breakable_with` then
/// throws the water away because water is not a thing a pick gets through,
/// and the frame ends with no target at all. No cracks, no progress bar,
/// nothing sent: a player swinging at stone they are standing on, with the
/// game doing nothing and saying nothing.
///
/// The two gestures want opposite answers from the same ray, which is why
/// this is two calls and not a cleverer filter. The right click's answer to
/// "what is in front of me" genuinely *is* the lake. The pick's answer never
/// is -- a ray that stopped at water could not reach the bed under it, and
/// the bed is the whole of what is down there worth breaking.
pub(crate) fn aimed_block_to_mine(chunks: &ChunkManager, camera: &Camera) -> Option<((i32, i32, i32), BlockId)> {
    aimed_block_for(chunks, camera, false)
}

/// Which face of that block the swing is landing on: the step from the
/// block struck to the empty cell in front of it, which is what
/// `dig::Side::from_normal` reads.
///
/// **The same ray, run again, and only on the frame a swing lands.** The
/// alternative is threading the face through `Mining::update` and every
/// one of its forty test call sites, for a value the bar itself has no use
/// for -- what the bar counts is seconds against a block, and which way
/// the digger is facing is not part of that. A raycast is a few dozen cell
/// lookups and this runs once per slice, not once per frame -- and once a
/// frame only while the button is down at a ground that carries blades, where
/// the face decides whether the swing is a mow (`dig::mows`, `frame::hands`).
pub(crate) fn aimed_face_to_mine(chunks: &ChunkManager, camera: &Camera) -> Option<(i8, i8, i8)> {
    let (hit, before) = physics::raycast_block_for(
        chunks,
        camera.position,
        camera.forward(),
        INTERACT_RANGE,
        false,
    )?;
    Some((
        (before.0 - hit.0) as i8,
        (before.1 - hit.1) as i8,
        (before.2 - hit.2) as i8,
    ))
}

pub(crate) fn aimed_block_for(
    chunks: &ChunkManager,
    camera: &Camera,
    include_liquid: bool,
) -> Option<((i32, i32, i32), BlockId)> {
    // **A body is aimed at by its figure**, before the cells the ray walks
    // (`body_in_the_way`): the figure is twice the length of its cell and
    // lies out of it, and a click at what was on screen has to be a click
    // at the body. Anything solid nearer than the figure still wins -- a
    // body behind a wall is behind the wall -- and water does not: a body
    // on the bed of a pool is opened from its bank, where a click at the
    // water in front of it used to be a drink.
    if let Some((distance, cell)) = body_in_the_way(chunks, camera.position, camera.forward(), INTERACT_RANGE) {
        let nearer = physics::raycast_block_for(chunks, camera.position, camera.forward(), distance, false);
        if nearer.is_none_or(|(at, _)| at == cell) {
            if let Some(block) = chunks.block_at(cell.0, cell.1, cell.2) {
                return Some((cell, block));
            }
        }
    }
    let (hit, _) = physics::raycast_block_for(
        chunks,
        camera.position,
        camera.forward(),
        INTERACT_RANGE,
        include_liquid,
    )?;
    let block = chunks.block_at(hit.0, hit.1, hit.2)?;
    Some((hit, block))
}

/// The nearest dead player's figure on this ray and how far along it, as
/// the cell of the body it is (`ChunkManager::body_figures`).
///
/// "мёртвого игрока нельзя открыть": the box a body is walked into and
/// aimed at by is its cell's, half a block high and one across, and the
/// figure drawn on it is a player lying at full length, hip where the feet
/// were -- the head a block out of the cell to one side and the feet out of
/// it to the other. A click at the head or the chest went past the box into
/// the grass beside it and did nothing, and since everybody aims at the
/// middle of what they see, that was most clicks.
///
/// The box is the figure now (`corpse::lie_box`): which way a body lies is
/// the block's, written by the server, and its box and its figure are one
/// answer. **The ray still asks the figure first**, because it walks cells,
/// and a body's head lies in the cell beside its own -- a ray at the head
/// meets that cell, which holds air, and goes on to the grass behind; the
/// body's cell is never asked. Rejected: **the figure squeezed into its
/// cell** -- a player is not a block long, and a body folded to fit is not
/// the body that fell.
pub(crate) fn body_in_the_way(chunks: &ChunkManager, eye: glam::DVec3, dir: Vec3, reach: f32) -> Option<(f32, (i32, i32, i32))> {
    // ...and every carcass, which lies out of its cell along its length the
    // same way (`ChunkManager::carcass_figures`).
    chunks
        .body_figures()
        .chain(chunks.carcass_figures())
        .filter_map(|(cell, (min, max))| {
            let corner = glam::DVec3::new(f64::from(cell.0), f64::from(cell.1), f64::from(cell.2));
            let from = (eye - corner).as_vec3();
            primitive_shared::geometry::ray_hits_box(from.into(), dir.into(), min, max, reach).map(|distance| (distance, cell))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// Asks the server to remove a block the player has finished mining.
///
/// The inventory is told what we *asked* for, not what we got: the drop
/// is only credited when the server confirms the cell became air. See
/// `inventory` for why that distinction matters.
pub(crate) fn request_break(
    chunks: &ChunkManager,
    cell: (i32, i32, i32),
    net: &network::NetworkHandle,
    debug_stats: &mut DebugStats,
) {
    if chunks.block_at(cell.0, cell.1, cell.2).is_none() {
        return; // the chunk went away mid-swing
    }
    // Nothing is credited here. The server drops what the block yields
    // into the world, and it is picked up by hand (`ClientMessage::PickUp`).
    net.send(ClientMessage::SetBlock {
        global_x: cell.0,
        global_y: cell.1,
        global_z: cell.2,
        block_id: BLOCK_AIR,
    });
    // Remembered for the owner's `on_break_confirmed` (`game::asked`).
    game::asked(cell, None);
    debug_stats.network_messages_out_this_second += 1;
}

/// Asks the server to take one slice off a block the player is quarrying.
///
/// **Not a break, and deliberately a different message.** The cell does
/// not become air, nothing drops and the tool is not worn: what the server
/// does with this is work out the next shape itself and write it back
/// (`net::connection::dig_one_slice`). The client predicts none of it --
/// the block changes when a `BlockUpdate` says it has, which is the rule
/// `request_break` states and for the same reason.
pub(crate) fn request_dig(
    chunks: &ChunkManager,
    cell: (i32, i32, i32),
    face: (i8, i8, i8),
    net: &network::NetworkHandle,
    debug_stats: &mut DebugStats,
) {
    if chunks.block_at(cell.0, cell.1, cell.2).is_none() {
        return; // the chunk went away mid-swing
    }
    net.send(ClientMessage::Dig {
        global_x: cell.0,
        global_y: cell.1,
        global_z: cell.2,
        face,
    });
    debug_stats.network_messages_out_this_second += 1;
}

/// Is a lit campfire close enough to work at -- and which workshops are?
///
/// A cube of cells around the player's feet, of exactly the radius the
/// server measures -- see `types::FIRE_WORKING_RANGE`. A scan rather
/// than an index because the volume is seven cells on a side at three
/// metres, which is under four hundred block lookups once a frame, and
/// an index over "where are the fires" is a structure the client would
/// have to keep in step with every block update for the sake of a
/// question asked sixty times a second.
///
/// The distance test is to the *centre* of the fire's cell and from the
/// player's feet, which is what the server does too: two sides using
/// different corners of the same cell is a metre of disagreement, and a
/// metre is the difference between a recipe the menu offers and one the
/// server refuses.
pub(crate) fn fire_within_reach(chunks: &ChunkManager, feet: Vec3) -> primitive_shared::crafting::Heat {
    use primitive_shared::types::{block_kind, BLOCK_BLOOMERY_LIT, BLOCK_KILN_LIT};
    let mut heat = primitive_shared::crafting::Heat::NONE;
    let range = primitive_shared::types::FIRE_WORKING_RANGE;
    let reach = range.ceil() as i32;
    let (fx, fy, fz) = (
        feet.x.floor() as i32,
        feet.y.floor() as i32,
        feet.z.floor() as i32,
    );
    for dy in -reach..=reach {
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let (x, y, z) = (fx + dx, fy + dy, fz + dz);
                let Some(block) = chunks.block_at(x, y, z) else {
                    continue;
                };
                // A workshop is asked in the same pass and by the same
                // distance, because the server asks it that way too
                // (`heat_within_reach`) -- see `crafting::Station::Bench`.
                let workshop = primitive_shared::crafting::Station::of_workshop(block);
                if workshop.is_none() && !primitive_shared::types::is_burning(block) {
                    continue;
                }
                let (ox, oy, oz) = (
                    x as f32 + 0.5 - feet.x,
                    y as f32 + 0.5 - feet.y,
                    z as f32 + 0.5 - feet.z,
                );
                if ox * ox + oy * oy + oz * oz > range * range {
                    continue;
                }
                // Which fire it is decides which recipes light up. Both
                // are kept looking rather than returning at the first
                // hit: a player standing between a campfire and a kiln
                // has both, and the menu has to say so.
                if let Some(station) = workshop {
                    heat = heat.with_workshop(station);
                    continue;
                }
                match block_kind(block) {
                    BLOCK_KILN_LIT => heat.kiln = true,
                    BLOCK_BLOOMERY_LIT => heat.bloomery = true,
                    _ => heat.fire = true,
                }
            }
        }
    }
    heat
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn try_place_block(
    chunks: &ChunkManager,
    camera: &Camera,
    input: &input::InputState,
    player: &Player,
    others: &[glam::DVec3],
    net: &network::NetworkHandle,
    inventory: &Inventory,
    // Told what was asked for, so that the *confirmation* can be
    // animated. See `Mining::note_placed`: nothing is drawn here,
    // because nothing has happened yet.
    mining: &mut mining::Mining,
    debug_stats: &mut DebugStats,
) -> Option<ui::lang::Msg> {
    let (hit, before) = physics::raycast_block(chunks, camera.position, camera.forward(), INTERACT_RANGE)?;
    // An empty slot places nothing. There is no fallback block: the bar
    // shows what you are carrying, and a slot with nothing in it means
    // exactly that.
    let block_id = inventory.block_in(input.hotbar_slot)?;
    // **Building in stages is asked first** (`build`): a handful onto a
    // heap, a brick onto its wall, a rod into a stake. The cell aimed at if
    // the thing held goes *on* it, the cell in front of it if a new heap or
    // wall starts there -- and the server works out the rest (`Build`), so
    // nothing here says what the cell becomes. Before the placeable test,
    // because a handful, a brick and a lump of cob are items and would stop
    // there; and a stick and a stone are placeable, and put on a stake or a
    // footing stone they are building rather than lying down beside it.
    {
        let aimed = chunks.block_at(hit.0, hit.1, hit.2).unwrap_or(BLOCK_AIR);
        let in_front = chunks.block_at(before.0, before.1, before.2).unwrap_or(BLOCK_AIR);
        let cell = if primitive_shared::build::builds_on(aimed, block_id) {
            Some(hit)
        } else if primitive_shared::build::builds_on(in_front, block_id) {
            Some(before)
        } else {
            None
        };
        if let Some(cell) = cell {
            // A panel is woven across the builder's view, so they face it.
            let forward = camera.forward();
            net.send(ClientMessage::Build {
                global_x: cell.0,
                global_y: cell.1,
                global_z: cell.2,
                along_x: forward.z.abs() >= forward.x.abs(),
            });
            debug_stats.network_messages_out_this_second += 1;
            return None;
        }
    }
    // **A lit torch against the side of a block goes on the wall**
    // (`types::on_a_wall`): the torch in the hand becomes the wall torch,
    // and `placed` below turns it to face out of the face that was clicked.
    // Anywhere else a torch is the item it was, and the line after this
    // places nothing.
    let block_id = primitive_shared::types::on_a_wall(block_id, (before.0 - hit.0, before.1 - hit.1, before.2 - hit.2))
        .unwrap_or(block_id);
    // An item is not a block: there is no cell of the world that could
    // hold a handful of fibre. The server refuses this too, but doing
    // it here means right-clicking with one selected does nothing at
    // all, rather than producing an error message a round trip later.
    if !primitive_shared::types::is_placeable(block_id) {
        return None;
    }
    // A tuft of grass is something you build *through*, not against.
    //
    // Now that a ray stops at one -- it has to, or grass could never be
    // broken -- the cell in front of it is where a block would go, and
    // that is a block hanging in the air with a blade of grass behind
    // it. Anything walk-through is replaced instead, which is both what
    // every other game does and what the player is plainly asking for.
    let aimed_at = chunks.block_at(hit.0, hit.1, hit.2).unwrap_or(BLOCK_AIR);
    //
    // A layer of fallen snow is built through the same way
    // (`types::layer_placement` says why): a block aimed at the top of a
    // drift is pressed into it, onto the ground under it. Put in the cell
    // over the drift instead, it packed the drift into a whole block of
    // snow that never thawed.
    let replaces_target =
        primitive_shared::types::is_cross(aimed_at) || primitive_shared::dig::is_snow_layer(aimed_at);

    let target = if replaces_target { hit } else { before };

    // Which way it lies and which way it looks: along the clicked face's
    // axis for a length of timber, toward the placer for anything with a
    // front, out of the clicked face for a shelf held up from the side.
    // One rule in `types::placed` rather than the two it used to be here,
    // one of which could not hang a bracket fungus on half of a trunk.
    // `before` and `hit` differ by exactly one cell along the face's
    // normal, so the face is the difference.
    let block_id = primitive_shared::types::placed(
        block_id,
        camera.yaw,
        (before.0 - hit.0, before.1 - hit.1, before.2 - hit.2),
    );

    // The same question the server will ask, asked here so a placement
    // it would refuse is never sent.
    let occupying = chunks
        .block_at(target.0, target.1, target.2)
        .unwrap_or(BLOCK_AIR);
    primitive_shared::types::layer_placement(occupying, block_id)?;

    // ...and nothing that needs the ground goes in the air. Refused
    // here as well as on the server so the block never flickers into
    // view only to be taken back a round trip later.
    if primitive_shared::types::needs_support(block_id) {
        // The cell that holds it, which is beneath it for everything but
        // a bracket fungus -- see `types::support_at`.
        let (dx, dy, dz) = primitive_shared::types::support_at(block_id);
        let holding = chunks
            .block_at(target.0 + dx, target.1 + dy, target.2 + dz)
            .unwrap_or(BLOCK_AIR);
        if !primitive_shared::types::can_grow_on(block_id, holding)
            || primitive_shared::opuntia::refuses_planting_on(block_id, holding)
        {
            // **Said, not only refused**: a seed held at turf was a click
            // that did nothing, and the one thing it wanted -- a furrow --
            // was not on the screen.
            use primitive_shared::types::{block_kind, BLOCK_COTTON_SEEDS, BLOCK_FARMLAND, BLOCK_MILLET, BLOCK_SEEDS};
            let sown = matches!(block_kind(block_id), BLOCK_SEEDS | BLOCK_COTTON_SEEDS | BLOCK_MILLET);
            return Some(if sown && block_kind(holding) != BLOCK_FARMLAND {
                ui::lang::Msg::SowInAFurrow
            } else {
                ui::lang::Msg::WillNotGrowThere
            });
        }
    }

    // ...and a torch is not set up with its wad under water: the server's
    // refusal (`wildfire::drowns_where_placed`) asked here so the torch never
    // flickers onto a flooded wall and back into the hand.
    if primitive_shared::wildfire::drowns_where_placed(block_id, target, |x, y, z| chunks.block_at(x, y, z)) == Some(true) {
        return None;
    }

    // ...and a bed needs its second cell, behind the first, on the same
    // terms. The server refuses it with a reason; asked here as well so a
    // bed that cannot go down is never sent. See `types::BED_HEAD`.
    // ...and a lean-to its fourteen, the server's question asked of what this
    // client can see (`lean_to::partners`): free, nobody in them, and a whole
    // floor under the ground row and under the mouth.
    if primitive_shared::lean_to::is_lean_to(block_id) {
        let floored = |(x, y, z): (i32, i32, i32)| {
            chunks.block_at(x, y - 1, z).is_some_and(primitive_shared::types::has_full_top)
        };
        if !floored(target) {
            return None;
        }
        let feet = (player.position.x, player.position.y, player.position.z);
        for (cell, shape) in primitive_shared::lean_to::partners(target, block_id) {
            let free = chunks
                .block_at(cell.0, cell.1, cell.2)
                .is_some_and(|b| primitive_shared::types::layer_placement(b, shape).is_some());
            if !free || (cell.1 == target.1 && !floored(cell)) || block_overlaps_player(feet, cell.0, cell.1, cell.2, shape) {
                return None;
            }
        }
    }
    if let Some((head_at, head)) = primitive_shared::types::bed_partner(target, block_id) {
        let there = chunks.block_at(head_at.0, head_at.1, head_at.2);
        let under = chunks.block_at(head_at.0, head_at.1 - 1, head_at.2).unwrap_or(BLOCK_AIR);
        let free = there.is_some_and(|b| primitive_shared::types::layer_placement(b, head).is_some());
        if !free || !primitive_shared::types::can_grow_on(head, under) {
            return None;
        }
        let feet = (player.position.x, player.position.y, player.position.z);
        if block_overlaps_player(feet, head_at.0, head_at.1, head_at.2, head) {
            return None;
        }
    }
    // ...and a bed's two halves, or a rack's two columns, at one height
    // (`geometry::standing_level`): the server's refusal, said here without
    // the round trip.
    let ground = |x: i32, y: i32, z: i32| chunks.block_at(x, y, z).unwrap_or(BLOCK_AIR);
    if let Some((head_at, _)) = primitive_shared::types::bed_partner(target, block_id) {
        if !primitive_shared::geometry::standing_level([target, head_at], ground) {
            return Some(ui::lang::Msg::Notice(primitive_shared::notice::Notice::BedUneven));
        }
    }
    if primitive_shared::rack::is_rack(block_id) {
        let feet = primitive_shared::types::rack_partners(target, block_id)
            .into_iter()
            .map(|(cell, _)| cell)
            .filter(|cell| cell.1 == target.1)
            .chain(std::iter::once(target));
        if !primitive_shared::geometry::standing_level(feet, ground) {
            return Some(ui::lang::Msg::Notice(primitive_shared::notice::Notice::RackUneven));
        }
    }

    // ...and a door needs the cell over it for its top half, on the same
    // terms again. See `types::BLOCK_DOOR`.
    if let Some((top_at, top)) = primitive_shared::types::door_partner(target, block_id)
        .filter(|_| primitive_shared::types::block_kind(block_id) == primitive_shared::types::BLOCK_DOOR)
    {
        let free = chunks
            .block_at(top_at.0, top_at.1, top_at.2)
            .is_some_and(|b| primitive_shared::types::layer_placement(b, top).is_some());
        if !free {
            return None;
        }
        let feet = (player.position.x, player.position.y, player.position.z);
        if block_overlaps_player(feet, top_at.0, top_at.1, top_at.2, top) {
            return None;
        }
    }

    // Don't place a block inside a player -- yourself included. Looking
    // down and right-clicking would otherwise wall you into the ground.
    // The server enforces this too; checking here means the block never
    // flickers into view only to be taken back a round trip later.
    let feet = (player.position.x, player.position.y, player.position.z);
    if block_overlaps_player(feet, target.0, target.1, target.2, block_id) {
        return None;
    }
    for other in others {
        if block_overlaps_player(
            (other.x, other.y, other.z),
            target.0,
            target.1,
            target.2,
            block_id,
        ) {
            return None;
        }
    }

    // Note: no local prediction. The world only changes when the server
    // confirms it with a `BlockUpdate` -- which is also what keeps the
    // view honest when the server's anti-cheat rejects an edit.
    net.send(ClientMessage::SetBlock {
        global_x: target.0,
        global_y: target.1,
        global_z: target.2,
        block_id,
    });
    // Remembered, not drawn. The settle plays when the server agrees --
    // see `Mining::await_placement`.
    mining.await_placement(target, block_id);
    game::asked(target, Some(block_id));
    debug_stats.network_messages_out_this_second += 1;
    None
}

/// Throttled at `player_update_hz`, and skipped entirely if nothing
/// changed -- no point spamming the server (and every nearby player's
/// snapshot) while standing still staring at a wall.
#[allow(clippy::too_many_arguments)]
pub(crate) fn maybe_send_transform(
    net: &network::NetworkHandle,
    player: &Player,
    camera: &Camera,
    now: Instant,
    // When the place being sent was true on the clock the body moves by --
    // the frame's own, which in the game is `now` and in a scenario is the
    // frame counter while `now` keeps the wall (see `Scenario::frame`).
    taken_at: Instant,
    interval: Duration,
    last_sent_at: &mut Instant,
    last_sent_transform: &mut Option<(glam::DVec3, f32, f32)>,
    sequence: &mut u32,
    debug_stats: &mut DebugStats,
) {
    if now.duration_since(*last_sent_at) < interval {
        return;
    }
    let current = (player.position, camera.yaw, camera.pitch);
    if let Some(prev) = last_sent_transform {
        let moved = prev.0.distance(current.0) > 0.01;
        let turned = (prev.1 - current.1).abs() > 0.01 || (prev.2 - current.2).abs() > 0.01;
        if !moved && !turned {
            return;
        }
    }

    *sequence = stamp_transform(*sequence, taken_at);
    net.send(ClientMessage::UpdateTransform {
        x: current.0.x,
        y: current.0.y,
        z: current.0.z,
        yaw: current.1,
        pitch: current.2,
        on_ground: player.grounded,
        sequence: *sequence,
    });
    debug_stats.network_messages_out_this_second += 1;
    *last_sent_at = now;
    *last_sent_transform = Some(current);
}

/// **The clock a transform is stamped with**: milliseconds since this
/// process first asked, never less than one more than the last stamp
/// (`UpdateTransform::sequence`).
///
/// What another screen plays the walk back on (`PlayerState::moved_at`),
/// and still the strictly increasing number the anti-cheat refuses a replay
/// by. It was a counter, which said that a transform came after the last
/// and not when -- and a walk sampled every 50 to 67 ms by one clock and
/// every 50 by the server's played back as a figure that stopped and
/// lurched (`remote_players::PLAYBACK_MARGIN_MS`).
pub(crate) fn stamp_transform(last: u32, now: Instant) -> u32 {
    static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let epoch = *EPOCH.get_or_init(|| now);
    let ms = now.saturating_duration_since(epoch).as_millis() as u32;
    // From one, so a stamp is never the zero that means "the server's
    // tick" to a watcher (`remote_players::Timeline::moment`).
    ms.max(1).max(last.wrapping_add(1))
}

#[allow(clippy::too_many_arguments)]
/// Re-arms the "wait for the ground" gate after the server has moved
/// the player somewhere.
///
/// **This is the whole of the fix for respawning underground.** The gate
/// exists because an unloaded chunk answers `None` for every cell in it,
/// and the physics reads that as air -- so a player standing where the
/// world has not arrived falls through it. Entering a world holds the
/// simulation until the nine chunks around the player are in, and that
/// has always worked.
///
/// Respawning is the same situation and was not gated. You die a long
/// way from the spawn point, the chunks there were evicted hours ago,
/// and the server's answer -- a correct position, on solid ground -- is
/// handed to a client that already believes the world is ready. Gravity
/// runs while the spawn chunks are still crossing the network: a second
/// of that is eleven blocks, and when the stone finally arrives the
/// player is inside it. `escape_solids` lifts at most 1.2 blocks, so
/// anything deeper stays buried -- and the client then reports that
/// position to the server, which believes it and saves it.
///
/// Same argument for `PositionCorrection`: the anticheat can snap a
/// player across a chunk boundary into terrain that is not loaded here.
/// **A python's hold, as the server says it** (`ServerMessage::Held`): the
/// body kept inside it (`physics::Player::coils`) and the line on the screen
/// that says so, or the line that says it is over. One function for the
/// game's frame and the scenarios', which is what keeps them the same.
pub(crate) fn told_held(
    player: &mut Player,
    language: ui::lang::Language,
    notice: &mut Option<(String, Instant)>,
    at: Option<(f64, f64, f64)>,
    reach: f32,
    freed: f32,
) {
    let was_held = player.coils.is_some();
    player.coils = at.map(|at| logic::physics::Coils {
        at: glam::DVec3::new(at.0, at.1, at.2),
        reach,
        freed,
        pulled_for: player.coils.map_or(0.0, |coils| coils.pulled_for),
    });
    let line = match at {
        Some(_) => language
            .text(ui::lang::Msg::HeldByPython)
            .replace("{pct}", &format!("{:.0}", (freed.clamp(0.0, 1.0) * 100.0).floor())),
        None if was_held => language.text(ui::lang::Msg::PythonLetGo).to_string(),
        None => return,
    };
    *notice = Some((line, Instant::now()));
}

#[cfg(test)]
mod aiming_tests {
    use super::{aimed_block, aimed_block_to_mine, use_gesture, UseGesture};
    use crate::engine::camera::Camera;
    use crate::logic::physics::tests::lake_world;
    use glam::Vec3;
    use primitive_shared::types::{is_liquid, BLOCK_STONE};

    /// A camera in the middle of the test lake -- stone to y = 10, water to
    /// y = 20 -- looking `dir`.
    fn looking(at: Vec3, dir: Vec3) -> Camera {
        let mut camera = Camera::new(at.as_dvec3(), 1.0);
        // The look is built from the angles, so the angles are what has to be
        // set: a forward vector written into the camera would be worked out
        // again from yaw and pitch on the next call and thrown away.
        let dir = dir.normalize();
        camera.yaw = dir.z.atan2(dir.x);
        camera.pitch = dir.y.clamp(-1.0, 1.0).asin();
        assert!((camera.forward() - dir).length() < 1e-4, "the test camera is not looking where it was pointed");
        camera
    }

    #[test]
    fn a_diver_swinging_at_the_lake_bed_is_aiming_at_the_bed_and_not_at_the_water() {
        // **"Под водой нельзя ломать".** The pick and the right click were
        // casting one ray with water switched on, so under water the swing's
        // target was always the first cell of water in front of the player,
        // which `is_breakable_with` then threw away -- no target, no cracks,
        // nothing sent, and no way to tell that from a broken game.
        let chunks = lake_world();
        let down = looking(Vec3::new(8.0, 12.5, 8.0), Vec3::NEG_Y);
        let (cell, block) = aimed_block_to_mine(&chunks, &down).expect("a diver aimed at nothing at all");
        assert_eq!(block, BLOCK_STONE, "the swing found {block} at {cell:?} instead of the bed");
        assert_eq!(cell.1, 9, "the swing found the bed at {cell:?}");

        // ...and at a slant, which is every swing that is not straight down:
        // the ray crosses several cells of water on its way to the bed.
        let slanted = looking(Vec3::new(8.0, 12.5, 8.0), Vec3::new(0.4, -0.9, 0.2));
        let (_, block) = aimed_block_to_mine(&chunks, &slanted).expect("nothing was aimed at through the water");
        assert_eq!(block, BLOCK_STONE, "a slanted swing under water found {block}");
    }

    #[test]
    fn the_right_click_still_sees_the_river_it_was_taught_to_drink_from() {
        // The other side of the same flag, and the reason it cannot simply
        // be turned off: a thirsty player clicking at water has to find
        // water, or every rule the server has about mouthfuls is unreachable
        // again (`aimed_block`).
        let chunks = lake_world();
        let down = looking(Vec3::new(8.0, 22.0, 8.0), Vec3::NEG_Y);
        let (_, block) = aimed_block(&chunks, &down).expect("a right click at a lake met nothing");
        assert!(is_liquid(block), "the right click looked straight through the lake at {block}");
        assert_eq!(use_gesture(Some(block), None), UseGesture::Water, "the lake stopped being a drink");
    }
}
