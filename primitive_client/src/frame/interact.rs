//! **What a right click in the world asks of the server.**
//!
//! The order the gestures are tried in is the whole of this file, and it
//! is written at each site with the thing it prevents. A door swings
//! before it is sent (a door that waited a round trip sticks, and the
//! player walking through it walks into it); a chest takes the click
//! before a placement (or the only way to use one with something in hand
//! would be to empty your hand first); a fire takes it before a chest's
//! rule, because striking flint on a hearth is not about what is inside
//! it; a modifier means "not that" and lays the thing down.
//!
//! **This is the piece the scenarios used to keep a copy of.** The
//! harness plays right clicks -- a chest opened, a fire struck, a raft
//! planked, a jug filled -- and while the dispatch lived inside a match
//! arm it had to guess the order. Two answers to "what does a right click
//! send" is a scenario passing on the one the game does not use. Now the
//! game and the harness call this.
//!
//! The horse and the animal in front of the block are here too
//! (`right_click_on_an_animal`), for the same reason. What is *not* here is
//! the part that needs the rest of the client: a body on the ground
//! reaching for a dressing, a hand held out to somebody lying down, a raft,
//! a map. Those are in `events::on_mouse_button`, above the call to this,
//! because each of them is about a screen or a body rather than a block.

use std::collections::{HashMap, VecDeque};
use std::time::Instant;

use crate::audio::{self, Audio};
use crate::engine::camera::Camera;
use crate::logic::chunk_manager::ChunkManager;
use crate::logic::inventory::Inventory;
use crate::logic::mining::Mining;
use crate::logic::physics::Player;
use crate::logic::{self, hand, physics};
use crate::net::network;
use crate::settings::ClientSettings;
use crate::ui;
use crate::ui::debug::DebugStats;
use crate::ui::{chest_screen, input, keybinds, station_screen};
use crate::{
    aimed_block, apply_change, blazeable, door_swing, eat_from, ground_fire_claim, set_down_cell,
    swallow_expected, try_place_block, use_gesture, Arrivals, Cut, Meal, MeshQueueSet, UseGesture,
    INTERACT_RANGE,
};
use primitive_shared::protocol::ClientMessage;
use primitive_shared::types::{BlockId, ChunkPos};

/// **A right click on an animal in front of the block**, which takes it
/// before the block does. Answers whether it was taken.
///
/// * **A horse, with nothing to tend it in hand**: a leg up, or -- with the
///   rein key held -- a hand into its saddlebags. Whether it will have you is
///   the server's (`ClientMessage::Mount`), and a wild horse says so; feed, a
///   saddle or the bags in hand go on to the tending below instead.
/// * **Any animal, with something to tend it with in hand** -- feed, a knife,
///   a bowl, tack (`husbandry::is_tending_tool`) -- and nothing else does: a
///   player walking planks past a sheep is building, not asking it anything.
///   What the click does is the server's (`ClientMessage::TendAnimal`).
///
/// **Out of `events::on_mouse_button` so that the scenarios play it.** The
/// harness used to send `Mount` and `TendAnimal` itself, and so every
/// scenario about a horse or a ewe passed whatever the click did: a horse
/// the crosshair could not find, a feed the dispatch handed to the block
/// behind the sheep, would have been a game nobody could tame anything in
/// and a suite that stayed green.
#[allow(clippy::too_many_arguments)]
pub fn right_click_on_an_animal(
    held: Option<BlockId>,
    riding: bool,
    settings: &ClientSettings,
    net: Option<&network::NetworkHandle>,
    camera: &Camera,
    input: &input::InputState,
    chunks: &ChunkManager,
    entities: &logic::entities::Entities,
    debug_stats: &mut DebugStats,
) -> bool {
    let Some(net) = net else {
        return false;
    };
    let tending = held.is_some_and(primitive_shared::husbandry::is_tending_tool);
    let aimed = entities
        .aimed_at(camera.position, camera.forward(), INTERACT_RANGE)
        .filter(|&(_, distance)| physics::raycast_block(chunks, camera.position, camera.forward(), distance).is_none());
    let Some((animal, _)) = aimed else {
        return false;
    };
    if !tending && !riding && entities.species_of(animal) == Some(primitive_shared::animals::Species::Horse) {
        let bags = input.action_down(&settings.keybinds, keybinds::Action::Rein);
        net.send(if bags {
            ClientMessage::OpenBags { horse: animal }
        } else {
            ClientMessage::Mount { horse: animal }
        });
        debug_stats.network_messages_out_this_second += 1;
        return true;
    }
    if tending && primitive_shared::protocol::entity_source(animal) == Some(primitive_shared::protocol::EntitySource::Animal) {
        net.send(ClientMessage::TendAnimal { animal });
        debug_stats.network_messages_out_this_second += 1;
        return true;
    }
    false
}

/// **The hand reaching for the thing in the crosshair**: a drop on the
/// ground or an arrow stuck in a block, within a hand's reach of the eye
/// and with nothing solid between (`Entities::aimed_pickup`). Answers whether
/// there was one to reach for -- and so whether the gesture was taken.
///
/// The pick-up key's, always; and the use button's -- a right click, a tap
/// on the glass -- when the crosshair is on a thing rather than on the
/// ground under it (`events::on_mouse_button`), so a phone, which has no
/// keys, picks things up with the gesture it does everything else with.
///
/// **The only way anything reaches the pack from the ground.** It used to be
/// walking over it, and that is gone: see `items` on the server. What the
/// server says back is the pack, and the sound of the thing taken up where
/// it lay (`ServerMessage::PickedUp`, `frame::arms::picked_up`) -- not here,
/// so a reach that found nothing, or a full pack, makes no sound at all.
pub fn pick_up_aimed(
    net: &network::NetworkHandle,
    camera: &Camera,
    chunks: &ChunkManager,
    entities: &logic::entities::Entities,
    debug_stats: &mut DebugStats,
) -> bool {
    let Some(entity) = aimed_pickup(camera, chunks, entities) else {
        return false;
    };
    net.send(ClientMessage::PickUp { entity });
    debug_stats.network_messages_out_this_second += 1;
    true
}

/// **The use button on a thing in the crosshair** -- a drop on the ground,
/// an arrow in a tree -- which takes it up before the ground under it is
/// used. The tap on the glass is this same click, so a phone, with no
/// pick-up key, takes things up the way it does everything else. Answers
/// whether it was taken.
///
/// **Except flint at the makings of a fire**: struck at sticks and a log
/// lying on the ground it lights them (`ground_fire_claim`), and the
/// crosshair is on the sticks. Here rather than in `events` so that the
/// scenarios' right click (`Scenario::use_aimed`) is the game's.
pub fn right_click_on_a_thing_lying(
    held: Option<BlockId>,
    net: &network::NetworkHandle,
    camera: &Camera,
    chunks: &ChunkManager,
    entities: &logic::entities::Entities,
    debug_stats: &mut DebugStats,
) -> bool {
    !ground_fire_claim(chunks, entities, aimed_block(chunks, camera), held) && pick_up_aimed(net, camera, chunks, entities, debug_stats)
}

/// **Is the modifier and the click at `block` the cleaver's gesture**
/// (`ClientMessage::Cleaver`)? A butcher's table with a cleaver standing in
/// it, whatever is held -- the hand takes it -- or an empty table with a
/// cleaver in the hand. The server decides which way it goes; this has to
/// agree with it only about when there is a way at all, so the act button
/// on glass stands exactly when its tap would do something.
pub fn cleaver_at_table(block: BlockId, held: Option<BlockId>) -> bool {
    use primitive_shared::butchery::{has_cleaver, is_cleaver, is_table};
    is_table(block) && (has_cleaver(block) || held.is_some_and(is_cleaver))
}

/// What the pick-up gesture would reach for: see `pick_up_aimed`.
///
/// **A tuft of grass in front of it is not in the way.** A thing dropped in
/// a meadow lies in the cell a tuft stands in as often as not, and the
/// block ray stops at the tuft -- it is something a hand can pull -- so
/// "nothing between" asked as the animals ask it found the grass between
/// the eye and every stone lying in it. What is in the way is something a
/// body would bump into (`types::is_collidable`).
pub fn aimed_pickup(camera: &Camera, chunks: &ChunkManager, entities: &logic::entities::Entities) -> Option<primitive_shared::protocol::EntityId> {
    entities
        .aimed_pickup(camera.position, camera.forward(), INTERACT_RANGE)
        .filter(|&(_, distance)| {
            physics::raycast_block(chunks, camera.position, camera.forward(), distance)
                .and_then(|(cell, _)| chunks.block_at(cell.0, cell.1, cell.2))
                .is_none_or(|block| !primitive_shared::types::is_collidable(block))
        })
        .map(|(id, _)| id)
}

/// **The line under the crosshair on a thing a hand can take**
/// (`hud::pick_up_hint`): «E — поднять», with the key the player actually
/// has on picking up, while `aimed_pickup` finds something -- the same test
/// the key makes, so the line is up exactly when a press would reach.
///
/// `None` with the hands not free to reach (`free`: the frame's own
/// answer -- not dead, not paused, not lying on the ground), with the key
/// unbound -- a player who took it off has said they know -- and on glass,
/// where the act button says PICK UP instead (`touch::ActOnGlass::PickUp`).
///
/// **One function for the frame and the scenarios**, so a test that looks
/// at a heap and reads the line is reading what `run` would have drawn.
pub fn pick_up_hint(
    free: bool,
    camera: &Camera,
    chunks: &ChunkManager,
    entities: &logic::entities::Entities,
    keys: &keybinds::Keybinds,
    language: ui::lang::Language,
    touch: bool,
) -> Option<String> {
    if !free || touch {
        return None;
    }
    let key = keys.key(keybinds::Action::PickUp)?;
    aimed_pickup(camera, chunks, entities)?;
    Some(language.text(ui::lang::Msg::PickUpHint).replace("{key}", keybinds::key_name(key)))
}

/// **Is there a horse at hand**, for the act button on the glass
/// (`platform::touch::HorseAtHand`): ridden, or -- on foot -- in the
/// crosshair, in reach, with nothing between, wearing saddlebags. The same
/// test the click makes (`right_click_on_an_animal`), so the button is there
/// exactly when its tap would reach the bags.
pub fn horse_at_hand(
    riding: bool,
    camera: &Camera,
    chunks: &ChunkManager,
    entities: &logic::entities::Entities,
) -> crate::platform::touch::HorseAtHand {
    use crate::platform::touch::HorseAtHand;
    if riding {
        return HorseAtHand::Riding;
    }
    let bags = entities
        .aimed_at(camera.position, camera.forward(), INTERACT_RANGE)
        .filter(|&(_, distance)| physics::raycast_block(chunks, camera.position, camera.forward(), distance).is_none())
        .is_some_and(|(id, _)| {
            entities.species_of(id) == Some(primitive_shared::animals::Species::Horse)
                && entities.tack_of(id).is_some_and(|tack| tack & primitive_shared::horse::TACK_BAGS != 0)
        });
    if bags {
        HorseAtHand::Bags
    } else {
        HorseAtHand::None
    }
}

/// One right click, once the entities in front of the block have had
/// their say.
#[allow(clippy::too_many_arguments)]
pub fn right_click_on_the_world(
    thumb_quick: bool,
    held: Option<BlockId>,
    settings: &ClientSettings,
    net: Option<&network::NetworkHandle>,
    audio: &Audio,
    player: &Player,
    camera: &Camera,
    body: &ui::hud::BodyGauges,
    entities: &logic::entities::Entities,
    others: &[glam::DVec3],
    input: &input::InputState,
    inventory: &Inventory,
    chunks: &mut ChunkManager,
    light: &mut primitive_shared::lighting::LightMap,
    arrivals: &mut Arrivals,
    urgent: &mut VecDeque<ChunkPos>,
    dirty_set: &mut MeshQueueSet,
    chunk_versions: &mut HashMap<ChunkPos, u64>,
    chest_screen: &mut chest_screen::ChestScreen,
    station_screen: &mut station_screen::StationScreen,
    mining: &mut Mining,
    hand: &mut hand::Hand,
    cut: &mut Option<Cut>,
    meal: &mut Option<Meal>,
    notice: &mut Option<(String, Instant)>,
    debug_stats: &mut DebugStats,
) {
    let aimed = aimed_block(chunks, camera);
    let mut claim = use_gesture(aimed.map(|(_, block)| block), held);
    // **A bowl of raw handfuls with an empty hand is the pestle's**, and the
    // pestle is worked from the hands' frame while the button is held
    // (`frame::hands`, `Hand::pound`): a click here would be a second stroke
    // on top of the one the hands sent this frame. Crouched it is not -- the
    // click takes the handfuls back out (`mortar::gesture`).
    if aimed.is_some_and(|(_, block)| crate::logic::mortar::worked_by_holding(block, held, player.crouched)) {
        return;
    }
    // **The cleaver into the butcher's table, and out of it: the modifier
    // and the click at the table** (`butchery::CLEAVER_IN`) -- with the
    // cleaver in hand at a table with none in it, or with anything at a
    // table with one standing in it. Before the set-down that the modifier
    // otherwise means, because a cleaver laid flat on the very table it is
    // driven into is not a thing anybody means. Only at a table: everywhere
    // else the modifier is still the sprint, the set-down and the blaze, and
    // a cleaver held anywhere else is set down like a knife. On glass it is
    // the act button as well (`touch::ActOnGlass::Cleaver`).
    if let (true, Some((cell, block)), Some(net)) = (
        thumb_quick || input.action_down(&settings.keybinds, keybinds::Action::Sprint),
        aimed,
        net,
    ) {
        if cleaver_at_table(block, held) {
            net.send(ClientMessage::Cleaver {
                global_x: cell.0,
                global_y: cell.1,
                global_z: cell.2,
            });
            debug_stats.network_messages_out_this_second += 1;
            hand.strike(held);
            return;
        }
    }
    // **A blaze: the modifier, a knife, a standing
    // tree** (`types::BLOCK_BLAZE`). Before the set-down
    // that the modifier otherwise means, because a knife
    // aimed at the *side* of a trunk has nowhere to be
    // laid down anyway -- the set-down wants a flat top
    // (`set_down_cell`) -- so what this takes over is a
    // gesture that could only ever answer "not there".
    // The plain click stays what it was: a tap for resin
    // or bark, which is the thing a player does twenty
    // times an evening.
    if let (true, Some((cell, block)), Some(held), Some(net)) = (
        thumb_quick || input.action_down(&settings.keybinds, keybinds::Action::Sprint),
        aimed,
        held,
        net,
    ) {
        if primitive_shared::types::is_knife(held) && blazeable(block) {
            net.send(ClientMessage::Blaze {
                global_x: cell.0,
                global_y: cell.1,
                global_z: cell.2,
            });
            debug_stats.network_messages_out_this_second += 1;
            hand.strike(Some(held));
            return;
        }
    }
    // **Set down, with the modifier held**: anything not
    // built with, one at a time, on the top of a block --
    // the jug's gesture (`UseGesture::OpenVessel`) for
    // everything else a hand carries. First, before the
    // food is eaten and the knife scores a trunk: the
    // modifier is the player saying "not that". The cost
    // is the jug's too: the modifier is the sprint key,
    // so a player running with bread who right-clicks
    // lays the loaf down; the eat key still eats.
    //
    // Not at a thing already set down, which the plain
    // click takes back (`use_gesture`): a knife laid on a
    // knife has nothing to lie on.
    // ...and not a torch held to a fire: Shift and the
    // click there light it, as the plain click does. A
    // torch laid on a burning campfire is a torch nobody
    // meant to put down.
    // **A carcass carried whole is put down with the plain click**
    // (`carcass::carried_whole`): it is a thing a body carries to lay it on
    // a table (`butchery`) or the grass, and nothing else a right click with
    // one in hand could mean -- it is neither placed nor eaten.
    let carcass = held.is_some_and(primitive_shared::carcass::carried_whole);
    let setting_down = held.is_some_and(primitive_shared::types::can_be_set_down)
        && !aimed.is_some_and(|(_, block)| primitive_shared::types::is_set_down(block))
        && claim != UseGesture::Hearth
        && (carcass
            || thumb_quick
            || input.action_down(&settings.keybinds, keybinds::Action::Sprint));
    if setting_down {
        if let Some(net) = net {
            match set_down_cell(chunks, camera) {
                Some(cell) => {
                    net.send(ClientMessage::SetDown {
                        global_x: cell.0,
                        global_y: cell.1,
                        global_z: cell.2,
                    });
                    debug_stats.network_messages_out_this_second += 1;
                }
                // Said here, in the player's language, and
                // never sent: the server would refuse it
                // in English.
                None => {
                    *notice = Some((
                        settings.language.text(ui::lang::Msg::SetDownWhere).to_string(),
                        Instant::now(),
                    ));
                }
            }
        }
        return;
    }
    // **Earth over a bundle or a pot in a hole buries it** (`cache`): the
    // placement, into the cell the holder stands in rather than the one in
    // front of it. Before the plain click opens it as the container it is
    // (`use_gesture`'s `Open`), which is what any other hand still does.
    // Not predicted: the server's answer is one cell, and it comes back as
    // the earth everybody else sees.
    // The holder, or the floor of the hole under it: a thumb aiming into a
    // hole lands on whichever the ray meets first, and both mean the hole.
    let laid_in_a_hole = aimed.and_then(|(cell, block)| {
        let over = (cell.0, cell.1 + 1, cell.2);
        if primitive_shared::cache::is_holder(block) {
            Some(cell)
        } else if chunks.block_at(over.0, over.1, over.2).is_some_and(primitive_shared::cache::is_holder) {
            Some(over)
        } else {
            None
        }
    });
    if let (Some(cell), Some(fill), Some(net)) = (laid_in_a_hole, held, net) {
        if primitive_shared::cache::fills(fill) && primitive_shared::cache::is_hole(|x, y, z| chunks.block_at(x, y, z), cell) {
            net.send(ClientMessage::SetBlock {
                global_x: cell.0,
                global_y: cell.1,
                global_z: cell.2,
                block_id: primitive_shared::types::placed(fill, camera.yaw, (0, 1, 0)),
            });
            debug_stats.network_messages_out_this_second += 1;
            hand.strike(Some(fill));
            return;
        }
    }
    // **A rod in hand takes the press out of this path
    // altogether.** The throw is a hold and a release and
    // the strike is a tap, both of them driven off the
    // button's *state* once a frame (`rod_hold` below),
    // because a press here is an event and a wind-up is a
    // duration. Nothing is sent from here with a rod in
    // hand, and nothing must be: this is where a cast
    // used to turn into a `UseBlock`, and leaving it
    // would mean every throw also drank the lake.
    if held.is_some_and(|held| {
        primitive_shared::types::block_kind(held) == primitive_shared::types::BLOCK_FISHING_ROD
    }) {
        return;
    }
    // **...and so does a bow or a shield**, on the rod's terms: the draw is a
    // hold and the loose a release, the guard a hold, all read off the
    // button's state once a frame (`frame::arms`). A press here would open
    // the chest the arrow was pointed past.
    if held.is_some_and(|held| primitive_shared::arms::is_bow(held) || primitive_shared::arms::is_shield(held)) {
        return;
    }
    // **Fishing: what is said instead of a reach into an
    // empty trap**, in the player's language, from the
    // survey the server makes too -- and never sent. See
    // `logic::fishing`.
    if let Some((cell, block)) = aimed {
        if held.is_none() {
            if let Some(said) =
                logic::fishing::trap_notice(|x, y, z| chunks.block_at(x, y, z), cell, block)
            {
                *notice = Some((settings.language.text(said.msg()).to_string(), Instant::now()));
                return;
            }
        }
        // ...and a snare or a salt pan with nothing to
        // give, whatever is in the hand (`set_notice`).
        if let Some(said) = logic::fishing::set_notice(block, held) {
            *notice = Some((settings.language.text(said.msg()).to_string(), Instant::now()));
            return;
        }
    }
    // **Fires in the ground, where the world decides.**
    // `use_gesture` answers a pit kiln or a pile by its
    // block; these two need the cells round the aim --
    // pottery at the floor of an empty pit, and flint
    // at the sticks and log a firepit is laid from --
    // so they are asked here, and only of what would
    // otherwise be a placement. See `ground_fire_claim`.
    if claim == UseGesture::Place && ground_fire_claim(chunks, entities, aimed, held) {
        claim = UseGesture::Pit;
    }
    // ...and a log laid with the modifier held, which is
    // TerraFirmaCraft's log pile: shift and a right
    // click. Into the cell a placement would have used.
    if claim == UseGesture::Place
        && held.is_some_and(primitive_shared::pit::is_log)
        && (thumb_quick
            || input.action_down(&settings.keybinds, keybinds::Action::Sprint))
    {
        if let (Some((_, before)), Some(net)) = (
            physics::raycast_block(chunks, camera.position, camera.forward(), INTERACT_RANGE),
            net,
        ) {
            net.send(ClientMessage::PileLog {
                global_x: before.0,
                global_y: before.1,
                global_z: before.2,
            });
            debug_stats.network_messages_out_this_second += 1;
            return;
        }
    }
    // **A door swings here first, and is told to the
    // server after.** Everything else a right click does
    // waits for the server's answer; a door that waited
    // a round trip would stick on every server further
    // away than the next room, and the player walking
    // through it would walk into it. The server swings
    // the same two cells (`swing_door`) and puts a door
    // it refused back the way it hangs, so what this
    // predicts is only ever corrected, never kept wrong.
    if let (UseGesture::Swing, Some((cell, block)), Some(net)) =
        (claim, aimed, net)
    {
        let swung = door_swing(chunks, cell, block);
        let opening = primitive_shared::types::door_is_open(swung[0].block_id);
        audio.play_at_block(
            if opening { audio::Sfx::ChestOpen } else { audio::Sfx::ChestClose },
            cell,
            0.9,
            1.0,
        );
        for change in swung {
            apply_change(
                chunks,
                light,
                arrivals,
                urgent,
                dirty_set,
                chunk_versions,
                change,
            );
        }
        net.send(ClientMessage::UseBlock {
            global_x: cell.0,
            global_y: cell.1,
            global_z: cell.2,
        });
        debug_stats.network_messages_out_this_second += 1;
        return;
    }
    // The anvil and the wheel: a question, like a chest's,
    // and the screen opens when the answer comes back. The
    // server decides whether there is a hammer in the hand
    // and how wide the sweet spot is, so a client cannot
    // open a forgiving anvil for itself.
    if let (UseGesture::Station, Some((cell, _)), Some(net)) =
        (claim, aimed, net)
    {
        net.send(ClientMessage::OpenStation {
            global_x: cell.0,
            global_y: cell.1,
            global_z: cell.2,
        });
        station_screen.asked_to_open();
        debug_stats.network_messages_out_this_second += 1;
        return;
    }
    // ...and a knife at a hide frame: the same question, answered with the
    // hide (`WorkOpen`) or a word on why not. The server decides which skin
    // and how much the knife slips.
    if let (UseGesture::Scrape, Some((cell, _)), Some(net)) =
        (claim, aimed, net)
    {
        net.send(ClientMessage::OpenWork {
            global_x: cell.0,
            global_y: cell.1,
            global_z: cell.2,
        });
        station_screen.asked_to_work();
        debug_stats.network_messages_out_this_second += 1;
        return;
    }
    if let (UseGesture::Open, Some((cell, _)), Some(net)) =
        (claim, aimed, net)
    {
        net.send(ClientMessage::OpenChest {
            global_x: cell.0,
            global_y: cell.1,
            global_z: cell.2,
        });
        // A new question: whatever it answers is
        // wanted, even about a chest just shut.
        chest_screen.asked_to_open();
        debug_stats.network_messages_out_this_second += 1;
        // The screen opens when the answer arrives.
        // Everything else waits for that, including
        // the cursor -- see the hand-off in the frame
        // loop.
        return;
    }
    // ...and a fire takes it before a placement too,
    // for exactly the same reason a chest does: the
    // only way to light one otherwise would be to
    // empty your hand first, and the flint you were
    // holding would go on the ground beside it.
    //
    // What the gesture *does* is the server's
    // business entirely -- strike a spark, or feed
    // the fire what is in your hand -- so the
    // message carries neither the effect nor the
    // item. See `ClientMessage::UseBlock`.
    //
    // A carcass goes the same way: the message says
    // *which cell*, and the server decides from what
    // it believes is in the hand whether that is a
    // cut, a ruined skin, or a hint about needing a
    // knife.
    //
    // Water joins them for the same reason: what a
    // click at a river does -- a mouthful, a filled
    // jug, or a warning that the sea is salt -- is
    // decided from the vitals and the water's kind,
    // and both live on the server.
    //
    // A pick goes the same way: whether there is room
    // in the pack for the apple is the server's
    // answer, and a client that predicted the leaves
    // bare would show a tree picked into a full pack.
    // **A cut takes the knife's time.** Held here and
    // sent when it is done (`Cut`), not sent on the
    // click; a second click while cutting is nothing.
    // **A hoe that has nothing to till here says so** (`tends`): at stone,
    // sand or a floor it was a click into nothing, and at turf with
    // something standing over it the server refused it without a word.
    if let (Some(hoe), Some(((x, y, z), block))) = (held, aimed) {
        // Only where the hoe would otherwise till or be set down: a hoe at a
        // bush still picks it, at a bed still lies down.
        if primitive_shared::types::is_hoe(hoe) && matches!(claim, UseGesture::Tend | UseGesture::Place) {
            let why = if !primitive_shared::ground::tills(block) {
                ui::lang::Msg::HoeWantsSoil
            } else {
                ui::lang::Msg::HoeWantsOpenSky
            };
            let open = chunks.block_at(x, y + 1, z).is_some_and(primitive_shared::types::is_air);
            if claim != UseGesture::Tend || !open {
                *notice = Some((settings.language.text(why).to_string(), Instant::now()));
                return;
            }
            hand.till();
        }
    }
    if let (UseGesture::Butcher, Some((cell, block))) = (claim, aimed) {
        if cut.is_none() {
            *cut = Some(Cut { cell, block, slot: input.hotbar_slot, held, started: Instant::now() });
        }
        return;
    }
    if let (
        UseGesture::Hearth
        | UseGesture::Butcher
        | UseGesture::Water
        | UseGesture::Pick
        | UseGesture::Tend
        | UseGesture::Rest
        | UseGesture::Pit,
        Some((cell, _)),
        Some(net),
    ) = (claim, aimed, net)
    {
        // The swallow, heard when the hand moves. See
        // `swallow_expected` for why the client
        // guesses at a sound it cannot be told.
        if claim == UseGesture::Water
            && swallow_expected(
                aimed.map(|(_, block)| block),
                held,
                body.hydration,
            )
        {
            audio.play(audio::Sfx::Drink);
        }
        net.send(ClientMessage::UseBlock {
            global_x: cell.0,
            global_y: cell.1,
            global_z: cell.2,
        });
        debug_stats.network_messages_out_this_second += 1;
        return;
    }
    // **Food in the hand is eaten by using it.**
    // The player asked for this in as many words:
    // "сделай возможность есть взяв в руку, а не
    // через HUD". Eating hung on a key and, on a
    // phone, on resting a finger on the hotbar slot
    // -- a gesture on the interface for something
    // the hand does. Both of those stay; this is the
    // one the hand already makes.
    // **A sealed jug in the hand is opened by using it** (`seal`): the seal
    // broken and spent, and the next use is the jug's own. After every
    // gesture that a block in the crosshair claims -- a chest opens, a fire
    // is fed -- because the jug is only what is in the hand.
    if let (Some(jug), Some(net)) = (held, net) {
        if primitive_shared::seal::is_sealed(jug) {
            net.send(ClientMessage::BreakSeal { slot: input.hotbar_slot as u8 });
            debug_stats.network_messages_out_this_second += 1;
            hand.strike(Some(jug));
            return;
        }
    }
    if claim == UseGesture::Eat {
        eat_from(
            Some(input.hotbar_slot),
            inventory,
            meal,
            hand,
        );
        return;
    }
    // **A jug in the hand opens**, unless the
    // modifier is held -- which is how one is set
    // down now. See `UseGesture::OpenVessel`. Nothing
    // goes to the server: the jug and what is in it
    // are already in the pack snapshot.
    if claim == UseGesture::OpenVessel {
        let setting_down = thumb_quick
            || input.action_down(
                &settings.keybinds,
                keybinds::Action::Sprint,
            );
        if !setting_down {
            chest_screen.show_held_vessel(input.hotbar_slot, inventory);
            return;
        }
    }
    // Placing is still instant; only breaking takes
    // time. Held-to-repeat placement would need its
    // own cooldown, and the server rate-limits edits
    // anyway.
    if let Some(net) = net {
        if let Some(why) = try_place_block(
            chunks,
            camera,
            input,
            player,
            others,
            net,
            inventory,
            mining,
            debug_stats,
        ) {
            *notice = Some((settings.language.text(why).to_string(), Instant::now()));
        }
    }
}
