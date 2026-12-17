//! What a right click is: `use_gesture` reads the cell and the hand and
//! names the one thing the press will be -- use, tend, set down, light,
//! eat, drink -- and the meal and the cut are the gestures that take
//! time and can be interrupted.
//!
//! One function names the gesture so that the client's prediction and
//! the message it sends cannot be two different readings of the same
//! click; `swallow_expected` is the same rule asked of a drink.

use crate::*;

/// What a use-gesture claims, in the order the claims are honoured.
///
/// **Written out because the order is the whole of the design**, and it
/// used to live as three `filter`s reading down the frame loop where
/// nothing could check it. Every one of these is somebody's reasonable
/// expectation, and they collide:
///
/// * a **chest** takes the gesture first, whatever is in the hand. The
///   only way to open one otherwise would be to put down what you are
///   carrying, and it would land on the ground in front of the chest.
/// * a **hearth** takes it next, for the same reason, and with one
///   exception of its own: a hearth is a container, so a use opens it --
///   but *striking flint on it* is a gesture about the fire rather than
///   about what is inside, so holding the striker means lighting.
/// * a **carcass** takes it next, whatever is in the hand -- a knife,
///   an axe, or nothing. Which of those it was is the server's
///   decision (`animals::butcher`), and a bare hand is sent on purpose:
///   the server answers it with a hint, and a client that stayed silent
///   would leave the player clicking at a heap that ignores them. It
///   comes before food for the reason the chest does: a player at a
///   dead deer holding their lunch meant the deer.
/// * **apples on a tree** take it next, whatever is in the hand -- the
///   player asked for picking "через пкм … без ломания", and a player at
///   an apple tree holding bread or a stone meant the apples. Placing
///   against the tree is not lost: every leaf round the fruit is still a
///   face to build on.
/// * **food in hand** is eaten. This is the one that was missing, and
///   the player asked for it in as many words: "сделай возможность есть
///   взяв в руку, а не через HUD". It comes after the blocks on purpose
///   -- a player who walks to a chest holding dinner meant the chest.
/// * a **barrel** takes it for a jug in hand -- to pour or dip -- and for
///   an empty hand, to drink from; with anything else in hand it is a thing
///   to build against.
/// * a **jug in hand** opens, after every block above has had its say: a
///   jug at a river fills and at a barrel pours, which is what it was
///   carried there for. Setting one down moved to the modifier -- see
///   [`UseGesture::OpenVessel`].
/// * anything else **places**.
///
/// Eating costs the placement nothing: food is not a block, so
/// `try_place_block` already did nothing whatever with a loaf selected.
/// The gesture was simply idle in the hand that had food in it. Neither
/// does the carcass: a knife is not placeable, so before this branch a
/// right click on one with a knife in hand did nothing at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UseGesture {
    /// Open the container being looked at.
    Open,
    /// Open the anvil or the potter's wheel being looked at: the mini-game
    /// screens (`ui::station_screen`).
    ///
    /// **Before placement, on the chest's terms**, and the argument is the
    /// chest's: the only other way to work at an anvil would be to empty your
    /// hand first -- and at the anvil the thing you are holding is the hammer
    /// it wants. It is asked *after* the container, the hearth and the door,
    /// because none of those is a station and a block that is both does not
    /// exist.
    Station,
    /// **Scrape the skin on the hide frame being looked at** with the knife in
    /// the hand -- or lace one in out of the pack and scrape that
    /// (`ui::scrape_screen`, the server's `open_work`).
    ///
    /// Before `Open`, because a frame is a container and the container's
    /// screen would take the click: with a knife in the hand at a frame, the
    /// knife is the point. A frame is opened to load or empty it with
    /// anything else in the hand, or nothing -- and a knife-holder loading
    /// a skin is loading it anyway, since the work laces one in.
    Scrape,
    /// Build, light, empty or ask after a fire in the ground: a pit kiln
    /// or a log pile, or pottery into an empty pit, or flint at the makings
    /// of a firepit. Everything it does is the server's to decide
    /// (`logic::pits`), so it is a `UseBlock` like the hearth's.
    Pit,
    /// Strike or feed the hearth being looked at.
    Hearth,
    /// Take a cut off the carcass being looked at.
    Butcher,
    /// Work what is aimed at with what is in the hand, where the world
    /// changes and nothing is put down: a knife scoring a standing trunk
    /// for resin, ash dug into a furrow, resin wadded onto a burnt-out
    /// standing torch or a torch lit at one that burns. See `tends`.
    Tend,
    /// Pick the apples off the leaves being looked at, leaving the leaves.
    Pick,
    /// Eat what is in the hand.
    Eat,
    /// Drink from the water being looked at, or fill the vessel in hand
    /// from it.
    Water,
    /// Lie down on the bed, or sit on the stool, being looked at.
    ///
    /// **This gesture did not exist, and so neither did sleep.** The server
    /// has answered a `UseBlock` on a bed or a stool since furniture was
    /// added, and the client never sent one: a right click on a bed with an
    /// empty hand fell through to placing nothing, and with a block in hand
    /// it built on the bed. Before placement for the reason a chest is --
    /// the only other way to use a bed would be to empty your hand first.
    Rest,
    /// Look inside the jug in the hand.
    ///
    /// **It takes the placement's gesture, and the placement moves to
    /// the modifier.** A jug was placeable before it could be opened, so
    /// a right click with one in hand used to set it down -- and "open it
    /// by right-clicking while holding it" is the request this answers.
    /// Opening is what a player does to a jug many times an hour and
    /// setting one on a shelf is what they do once, so the plain click
    /// went to the frequent thing and shift-right-click (or a held tap on
    /// glass) sets it down. The rejected split was by *aim* -- open when
    /// looking at the sky, set down when looking at a block -- which is a
    /// rule a player would only ever discover by accident.
    OpenVessel,
    /// Swing the door being looked at, open or shut, whatever is in the
    /// hand -- and on this screen at once, before the server has said so.
    /// See `door_swing`.
    Swing,
    /// Put what is in the hand into the world.
    Place,
}

/// Is a use-gesture that would otherwise place something a fire in the
/// ground instead?
///
/// Two cases, and both need more of the world than the aimed block:
///
/// * **Pottery at the floor of an empty pit** -- a raw pot is not
///   placeable, so without this the click did nothing at all. The same
///   question the server asks (`pit::takes_pottery_above`).
/// * **Flint at a cell with sticks or a log lying on it** -- flint *is*
///   placeable, so the plain click sets a nodule down, and it must go on
///   doing that at bare ground. Only where the makings of a firepit lie is
///   the strike a strike; the server says what is missing if not all of it
///   is there.
pub(crate) fn ground_fire_claim(
    chunks: &ChunkManager,
    entities: &crate::logic::entities::Entities,
    aimed: Option<((i32, i32, i32), BlockId)>,
    held: Option<BlockId>,
) -> bool {
    use primitive_shared::types::{block_kind, BLOCK_FLINT, BLOCK_STICK};
    let (Some((cell, _)), Some(held)) = (aimed, held) else {
        return false;
    };
    if primitive_shared::pit::is_raw_pottery(held) {
        return primitive_shared::pit::takes_pottery_above(|x, y, z| chunks.block_at(x, y, z), cell);
    }
    block_kind(held) == BLOCK_FLINT
        && entities.count_lying_in((cell.0, cell.1 + 1, cell.2), |block| {
            block_kind(block) == BLOCK_STICK || primitive_shared::pit::is_log(block)
        }) > 0
}

/// Is this a tree a blaze can be cut into (`types::BLOCK_BLAZE`)?
///
/// The server's own test (`cut_blaze`), and `tap_trunk`'s before it: a
/// trunk that is standing and still has its bark. Asked here only so a
/// gesture the server would ignore is not sent -- and so the modifier
/// falls through to the set-down everywhere else, which is what it means
/// with a knife anywhere but at a tree.
pub(crate) fn blazeable(block: BlockId) -> bool {
    use primitive_shared::types::{block_axis, block_kind, Axis, BLOCK_STRIPPED_LOG};
    primitive_shared::wildfire::fuel(block) == Some(primitive_shared::wildfire::Fuel::Log)
        && block_axis(block) == Axis::Y
        && block_kind(block) != BLOCK_STRIPPED_LOG
}

/// Is `held` at `block` one of the gestures that work a thing where it
/// stands (`UseGesture::Tend`)? The server's `use_block` decides what each
/// does and refuses what it will not; this has to agree with it only about
/// which clicks are not placements.
///
/// **Every one of them was a placement before**, or nothing: ash is a
/// coating a player can lay, so ash at a furrow would have been laid *on*
/// the furrow; a knife is not placeable, so a knife at a trunk did nothing
/// at all; and resin and a torch at a standing torch went nowhere.
pub(crate) fn tends(block: BlockId, held: BlockId) -> bool {
    use primitive_shared::types::{
        block_axis, block_kind, is_knife, Axis, BLOCK_ASH, BLOCK_RESIN, BLOCK_STANDING_TORCH_LIT,
        BLOCK_STRIPPED_LOG, BLOCK_TORCH,
    };
    use primitive_shared::wildfire::{dressed, fuel, is_standing_torch, Fuel};
    let standing_trunk =
        fuel(block) == Some(Fuel::Log) && block_axis(block) == Axis::Y && block_kind(block) != BLOCK_STRIPPED_LOG;
    // **Feed at a pot is tending it** (`garden::dose`): ash, a handful of
    // leaves, withered stalks. Asked first, because ash at a pot would
    // otherwise be ash laid on its side as a coating.
    if primitive_shared::garden::dose(held).is_some() && block_kind(block) == primitive_shared::types::BLOCK_PLANTER {
        return true;
    }
    // **A hoe at ground it tills, and a peg at timber it fastens**: the two
    // implements (`types::is_implement`), worked where they are aimed and
    // never set down. Neither was asked here, so a right click with either
    // fell through to a placement, which refuses an item -- and nothing went
    // to the server at all: the hoe turned no turf, in a game whose first
    // field starts with it, and the peg pegged no board. The server's half
    // (`use_block`, the hoe and the peg) was there the whole time; the
    // farming scenario (`scenario::farming_tests`) is what found the click
    // never reached it.
    if primitive_shared::types::is_hoe(held) {
        return primitive_shared::ground::tills(block);
    }
    if block_kind(held) == primitive_shared::types::BLOCK_PEG {
        return primitive_shared::types::pegged_form(block).is_some();
    }
    // **A jug of water over a bloodied butcher's table washes it** (the
    // server's `logic::butchery::wash_table`). Only a bloodied one: a jug at a
    // clean table is still the drink a full jug always is.
    if primitive_shared::butchery::is_table(block) {
        return primitive_shared::types::emptied_vessel(held).is_some() && primitive_shared::butchery::blood(block) > 0;
    }
    match block_kind(held) {
        _ if is_knife(held) => standing_trunk,
        BLOCK_ASH => dressed(block).is_some() || primitive_shared::wildfire::is_dressed(block),
        primitive_shared::types::BLOCK_MOSS => primitive_shared::ground::may_grow_moss(block) && !primitive_shared::wood::is_log(block),
        BLOCK_RESIN => is_standing_torch(block),
        BLOCK_TORCH => block_kind(block) == BLOCK_STANDING_TORCH_LIT,
        _ => false,
    }
}

/// The empty cell a thing would be set down in, from where the camera looks:
/// the one over the top of the block the placement ray stops at, if that
/// cell is air and the block has a flat top of any height
/// (`types::set_down_drop`: a lip, a slab, a step's tread). `None` for a
/// side or an underside, for water, and for a riser, a lattice or a post.
///
/// The server asks the same of its own world (`set_down_item`); this is only
/// so a gesture it would refuse is said in words instead of sent.
pub(crate) fn set_down_cell(chunks: &ChunkManager, camera: &Camera) -> Option<(i32, i32, i32)> {
    use primitive_shared::types::{is_air, set_down_drop};
    let (hit, before) = physics::raycast_block(chunks, camera.position, camera.forward(), INTERACT_RANGE)?;
    let over_the_top = before == (hit.0, hit.1 + 1, hit.2);
    let empty = chunks.block_at(before.0, before.1, before.2).is_some_and(is_air);
    let floor = chunks.block_at(hit.0, hit.1, hit.2).and_then(set_down_drop).is_some();
    (over_the_top && empty && floor).then_some(before)
}

/// Which of the five a use-gesture is, given what is aimed at and what
/// is held. See [`UseGesture`] for why the order is what it is.
pub(crate) fn use_gesture(aimed: Option<BlockId>, held: Option<BlockId>) -> UseGesture {
    use primitive_shared::types::{block_kind, is_carcass, is_container, is_hearth, BLOCK_FLINT};
    let striking = held.is_some_and(|held| block_kind(held) == BLOCK_FLINT);
    if let Some(block) = aimed {
        // **An unlit torch at any fire is lit from it**, before the pit kiln
        // takes it as fuel and the burning wall is built against: the
        // server's first gesture (`types::lights_a_torch`). A `UseBlock`,
        // the hearth's message, whatever the fire is.
        if held.is_some_and(|held| block_kind(held) == primitive_shared::types::BLOCK_TORCH)
            && primitive_shared::types::lights_a_torch(block)
        {
            return UseGesture::Hearth;
        }
        // A pit kiln or a log pile, with anything or nothing in hand:
        // pottery, fibre and logs go in, flint lights it, an empty hand takes
        // a pot back or asks how long is left. Before placement for the
        // chest's reason -- a log in hand at a kiln is a log for the kiln.
        if primitive_shared::pit::is_pit_kiln(block) || primitive_shared::pit::is_log_pile(block) {
            return UseGesture::Pit;
        }
        // **A spit in the hand at a fire is set up over it** (`spit`), before
        // the hearth's screen the same click would open -- a hearth is a
        // container, and its fuel screen would have taken the click: the one
        // thing a spit is for is to stand over that fire.
        if held.is_some_and(primitive_shared::spit::is_spit) && primitive_shared::spit::stands_over(block) {
            return UseGesture::Place;
        }
        // **A thing set down is taken back, whatever is in the hand**, before
        // its store makes it a chest to open (`is_container`). The server's
        // `pick_up_set_down`.
        if primitive_shared::types::is_set_down(block) {
            return UseGesture::Pick;
        }
        // **A fish trap with fish in it is emptied, whatever is in the
        // hand** -- the server's `empty_trap`, and its argument: a player
        // back at the river is carrying the day. An empty one falls through
        // and is built against like any block, because the empty-handed
        // "nothing in it yet" is said before this is asked
        // (`fishing::trap_notice`).
        if block_kind(block) == primitive_shared::types::BLOCK_FISH_TRAP
            && primitive_shared::types::trap_catch(block) > 0
        {
            return UseGesture::Pick;
        }
        // **A snare or a salt pan with something for the hand**, whatever is
        // in it, on the trap's argument: a hare to take, a robbed snare to
        // set, salt to scrape, the sea to pour in. The rest -- a set snare,
        // a pan still drying -- is said before this is asked
        // (`fishing::set_notice`), and falls through here to be built
        // against like any block.
        if (primitive_shared::snare::is_snare(block) || primitive_shared::saltpan::is_pan(block))
            && logic::fishing::set_notice(block, held).is_none()
        {
            return UseGesture::Pick;
        }
        // **A torch held to a burning fire is about the fire, as flint
        // is.** The report: "the torch is impossible to light, e.g. from a
        // campfire". The server has lit a torch at a burning hearth since
        // torches existed (`use_block`), and it never heard the gesture: a
        // hearth is a container, so the click opened its fuel screen and
        // the only exception here was the striker. The rejected fix was to
        // let the fuel screen light what is dragged over it, which would
        // make lighting a torch a drag instead of the reach of the arm it
        // is.
        let lighting_a_torch = held.is_some_and(|held| block_kind(held) == primitive_shared::types::BLOCK_TORCH)
            && primitive_shared::types::is_burning(block);
        // **A knife at a dead player's body cuts it**, and anything else opens
        // it to take their things: the body is a container first, and a
        // knife is the one thing in the hand that says otherwise. See
        // `animals::cut_body`.
        if block_kind(block) == primitive_shared::types::BLOCK_CORPSE
            && held.is_some_and(primitive_shared::types::is_knife)
        {
            return UseGesture::Butcher;
        }
        // **A mortar takes the click, whatever is in the hand** -- a handful
        // in, the paste out, or a word on why not (`mortar::gesture`): before
        // placement for the chest's reason, or a flower in hand at a bowl
        // would be planted on its rim. A `UseBlock`, the trap's message.
        if primitive_shared::mortar::is_mortar(block) {
            return UseGesture::Pick;
        }
        // ...and so does a churn, for the same reason: a bowl of milk in the
        // hand at a churn would otherwise be set down on its rim
        // (`churn::gesture`).
        if primitive_shared::churn::is_churn(block) {
            return UseGesture::Pick;
        }
        // ...and so does a spit: meat at a spit would be set down beside it.
        if primitive_shared::spit::is_spit(block) {
            return UseGesture::Pick;
        }
        // **A door swings, whatever is in the hand**, before placement for
        // the chest's reason: a player carrying boards home would otherwise
        // board their own door up.
        if primitive_shared::types::is_door(block) {
            return UseGesture::Swing;
        }
        if held.is_some_and(primitive_shared::types::is_knife)
            && primitive_shared::rack::Trade::of(block) == Some(primitive_shared::rack::Trade::Skins)
        {
            return UseGesture::Scrape;
        }
        if is_container(block)
            && !((striking || lighting_a_torch) && primitive_shared::hearth::Kind::of(block).is_some())
        {
            return UseGesture::Open;
        }
        // ...and the two stations with a screen behind them. A wheel is also a
        // workshop the crafting menu asks about by *proximity*, and that is
        // untouched: the menu row is still there, and this is the other way to
        // the same pots (see `minigame`).
        if matches!(
            block_kind(block),
            primitive_shared::types::BLOCK_ANVIL
                | primitive_shared::types::BLOCK_POTTERS_WHEEL
                | primitive_shared::types::BLOCK_SAWHORSE
                | primitive_shared::types::BLOCK_HONING_STONE
        ) {
            return UseGesture::Station;
        }
        if is_hearth(block) {
            return UseGesture::Hearth;
        }
        if is_carcass(block) {
            return UseGesture::Butcher;
        }
        if held.is_some_and(|held| tends(block, held)) {
            return UseGesture::Tend;
        }
        if primitive_shared::types::picks_by_hand(block) {
            return UseGesture::Pick;
        }
        // ...and moss on a stone or a trunk, with an empty hand: see the
        // server's `pick_by_hand`.
        if held.is_none() && primitive_shared::ground::is_mossy(block) {
            return UseGesture::Pick;
        }
        // ...and a palm's trunk with an empty hand, which is shaken for its
        // coconuts: the same reach into a tree, a trunk's height lower. The
        // server decides what comes down (`shake_palm`).
        if held.is_none() && block_kind(block) == primitive_shared::types::BLOCK_PALM_TRUNK {
            return UseGesture::Pick;
        }
        if primitive_shared::body::Rest::of(block).is_some() || primitive_shared::types::is_seat(block) {
            return UseGesture::Rest;
        }
        // **Water, and only for an empty hand or an empty vessel.**
        //
        // The ray has seen lakes since the drinking fix (`aimed_block`),
        // and nothing read the answer: every rule about drinking and
        // filling lived on the server behind a message the client never
        // sent, so a thirsty player clicking at a river still got
        // silence. This is the half that was missing.
        //
        // Narrow on purpose. A player holding stone at the edge of a
        // lake is building, not drinking -- the placement ray goes
        // through water to the bed under it and always did -- and a
        // player holding bread is eating. What is left is the two cases
        // where the water *is* the target: nothing in the hand, or a
        // vessel with room in it.
        // **A barrel, with a jug in hand**, full to pour or empty to dip --
        // **or with nothing in hand, to drink from.** The server decides
        // which (`use_barrel`) from what it believes is held; all this has
        // to know is that a jug at a barrel is not a jug being set down on
        // top of one, and that an empty hand at a barrel is the same
        // thirsty player it is at a pond. With anything else in hand the
        // barrel is a thing to build against, like a table.
        // ...and the dairy's things at any barrel -- milk, rennet, the
        // salt the curd is lifted with (`dairy::works_at_barrel`) -- which
        // would otherwise be set down on the lid.
        if primitive_shared::types::is_barrel(block)
            && held.is_none_or(|held| {
                primitive_shared::types::is_vessel(held) || primitive_shared::dairy::works_at_barrel(held)
            })
        {
            return UseGesture::Water;
        }
        if primitive_shared::types::is_liquid(block)
            && held.is_none_or(|held| {
                primitive_shared::types::filled_vessel(held).is_some()
                    // ...or a raft, which a lake is where it is carried to.
                    // The server launches it (`rafts::launch`).
                    || block_kind(held) == primitive_shared::types::BLOCK_RAFT
                    // ...or a rod, which is cast (`fishing`).
                    || block_kind(held) == primitive_shared::types::BLOCK_FISHING_ROD
            })
        {
            return UseGesture::Water;
        }
    }
    // **A full jug is drunk from, and this is the gesture a player
    // reaches for**: "не получается пить из сосуда с водой". Nothing here
    // refused them -- the eat key was deaf to a jug (see
    // `goes_in_the_mouth`) and the right hand opened the vessel screen
    // instead, which for a jug of water lists what may be poured *in* and
    // is therefore the one screen with nothing in it to do.
    //
    // After every block has had its say, so the jug carried to a river is
    // still filled and the jug carried to a barrel is still poured: those
    // are what it was carried there for, and a drink is what is left when
    // the hand is pointed at nothing in particular.
    if held.is_some_and(goes_in_the_mouth) {
        return UseGesture::Eat;
    }
    // An empty jug in the hand opens. See `UseGesture::OpenVessel` for
    // where setting one down went.
    if held.is_some_and(primitive_shared::types::opens_as_vessel) {
        return UseGesture::OpenVessel;
    }
    UseGesture::Place
}

/// Whether a use-gesture at `aimed` with `held` in hand is about to be a
/// swallow the player should hear.
///
/// **A guess, made where the hand moves, and on purpose.** Whether a drink
/// happened is the server's answer, and it has no message that says so:
/// the pack or the body changes and nothing else does. Waiting for the
/// thirst bar to rise would put the sound a round trip behind the click,
/// and would miss the sea entirely, which takes water rather than giving
/// it. So the client asks the two things it does know -- is there water
/// in front of the hand, and is this body thirsty enough to take it (the
/// server's own sip of room at the top, `Vitals::drink`) -- and a wrong
/// guess costs one swallow with no drink, once, at the edge of full.
///
/// Only the bare hand: a jug at a river is filled and a jug at a barrel is
/// poured or dipped, and neither is a mouthful.
pub(crate) fn swallow_expected(aimed: Option<BlockId>, held: Option<BlockId>, hydration: f32) -> bool {
    if held.is_some() {
        return false;
    }
    let Some(block) = aimed else {
        return false;
    };
    let water = match primitive_shared::types::barrel_contents(block) {
        Some((kind, _)) => {
            if primitive_shared::types::barrel_after_drinking(block).is_none() {
                return false; // an empty barrel is a hand on dry staves
            }
            kind
        }
        None if primitive_shared::types::is_liquid(block) => {
            // Which water the client cannot tell -- the biome and the flow
            // are the server's to read -- so a pond counts as drinkable,
            // which it is.
            primitive_shared::body::Water::Fresh
        }
        None => return false,
    };
    // The sea is swallowed at any fullness; everything else needs room.
    water == primitive_shared::body::Water::Salt
        || hydration < 1.0 - 1.0 / primitive_shared::body::MAX_HYDRATION
}

/// Whether the eat key has anything to do with this, in hand.
///
/// **"Не получается пить из сосуда с водой".** Food and a full jug both
/// go in the mouth by the same key, and the server has always known it:
/// `eat_from_slot` hands a filled vessel straight to `drink_from_slot`,
/// for the reason written there -- from the player's side it is one
/// gesture. The client asked a narrower question, `food::is_food`, which
/// is nutrition or harm; water is neither, so the key did nothing at all
/// with a jug of water in hand and the server never heard about it.
///
/// The two halves of the rule are named from the same two functions the
/// server uses, so they cannot drift apart again: a new drinkable vessel
/// is drinkable here the day it is added there.
pub(crate) fn goes_in_the_mouth(held: BlockId) -> bool {
    primitive_shared::food::is_food(held) || primitive_shared::types::emptied_vessel(held).is_some()
}

pub(crate) fn eat_from(slot: Option<usize>, inventory: &Inventory, meal: &mut Option<Meal>, hand: &mut hand::Hand) {
    if meal.is_some() {
        return;
    }
    let Some((slot, block)) = slot.and_then(|slot| Some((slot, inventory.block_in(slot)?))) else {
        return;
    };
    if !goes_in_the_mouth(block) {
        return;
    }
    let drinking = primitive_shared::types::emptied_vessel(block).is_some();
    hand.gesture(if drinking { protocol_action::Drink } else { protocol_action::Eat });
    *meal = Some(Meal { slot, block, started: Instant::now(), drinking });
}

/// The message a number key sends while the pointer is over a slot of an
/// open screen: that slot swapped with the matching square of the bar.
/// `None` when no screen is open, nothing is under the pointer, the key is
/// not a number, or the slot already is that square.
pub(crate) fn hover_swap(
    code: KeyCode,
    pack_screen: &inventory_screen::InventoryScreen,
    chest: &chest_screen::ChestScreen,
) -> Option<ClientMessage> {
    use primitive_shared::protocol::Side;
    let square = ui::input::hotbar_slot_for(code).filter(|square| *square < ui::hotbar::MAX_SLOTS)?;
    if chest.is_open() {
        // A jug held open is not a container the server has; its moves
        // are the jug's own messages, and a number key is not one of them.
        if chest.held_vessel().is_some() {
            return None;
        }
        let (side, slot) = chest.hovered()?;
        if (side, slot) == (Side::Pack, square) {
            return None;
        }
        return Some(ClientMessage::ChestMove { from: (side, slot as u8), to: (Side::Pack, square as u8), half: false });
    }
    if pack_screen.open {
        let slot = pack_screen.hovered_slot()?;
        return (slot != square).then_some(ClientMessage::MoveSlots { from: slot as u8, to: square as u8 });
    }
    None
}

/// A mouthful being taken: the hand is at the mouth, and the food goes to the
/// server when the gesture is done.
///
/// **"Сделай задержку при поедании чтобы это не было мгновенно."** Eating
/// was the key going down and the bar filling on the same frame, so a stack
/// of berries was emptied into a player mid-fight at the speed of a key
/// repeat. Now a mouthful takes what the hand's lift takes
/// (`player_model::EAT_SECONDS`, a drink `DRINK_SECONDS`) -- the same seconds
/// everybody watching sees -- and a second press while chewing does nothing.
///
/// **Held on the client, not refused by the server.** A server-side rate
/// limit was the other choice; what a modified client buys by skipping the
/// wait is a second or two, never food it did not have, and a limit would
/// have turned a laggy honest client's mouthful into a refusal.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Meal {
    pub(crate) slot: usize,
    pub(crate) block: BlockId,
    pub(crate) started: Instant,
    pub(crate) drinking: bool,
}

impl Meal {
    pub(crate) fn seconds(&self) -> f32 {
        if self.drinking {
            logic::player_model::DRINK_SECONDS
        } else {
            logic::player_model::EAT_SECONDS
        }
    }

    /// What to do with it now: nothing yet, send it, or drop it because the
    /// thing in that slot is no longer the thing being eaten.
    pub(crate) fn due(&self, inventory: &Inventory, now: Instant) -> MealStep {
        if inventory.block_in(self.slot) != Some(self.block) {
            return MealStep::Abandoned;
        }
        if now.saturating_duration_since(self.started).as_secs_f32() >= self.seconds() {
            MealStep::Swallow
        } else {
            MealStep::Chewing
        }
    }
}

/// A cut into a carcass or a body being made: the knife works for
/// [`CUT_SECONDS`], and the cut goes to the server when it is through.
///
/// **"Добавь задержку при разделывании."** A cut was the click and the meat
/// on the ground in the same frame, so a deer came apart as fast as a mouse
/// button repeats -- five clicks, a carcass gone, which is a chore with no
/// time in it rather than the exposed minute at a kill it should be, with the
/// wolves that come to carrion (`Animals`) still out there.
///
/// On the client, like the meal and for the meal's reason (`Meal`): what a
/// modified client buys by skipping the wait is a second a cut, never meat
/// the carcass did not have. Looking away, changing what is in the hand, or
/// the carcass changing under the knife -- another butcher's cut landing --
/// drops the cut rather than sending it at whatever is aimed at now.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Cut {
    pub(crate) cell: (i32, i32, i32),
    pub(crate) block: BlockId,
    pub(crate) slot: usize,
    pub(crate) held: Option<BlockId>,
    pub(crate) started: Instant,
}

/// How long one cut takes. Longer than a mouthful and a good deal longer than
/// a blow: a haunch is jointed, not struck off, and a deer of five cuts is
/// most of ten seconds at the body.
pub(crate) const CUT_SECONDS: f32 = 1.8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CutStep {
    Cutting,
    Through,
    Abandoned,
}

impl Cut {
    pub(crate) fn due(&self, aimed: Option<((i32, i32, i32), BlockId)>, slot: usize, held: Option<BlockId>, now: Instant) -> CutStep {
        if aimed != Some((self.cell, self.block)) || slot != self.slot || held != self.held {
            return CutStep::Abandoned;
        }
        if now.saturating_duration_since(self.started).as_secs_f32() >= CUT_SECONDS {
            CutStep::Through
        } else {
            CutStep::Cutting
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MealStep {
    Chewing,
    Swallow,
    Abandoned,
}

/// Turns a gesture on the hotbar into the thing a keyboard would have
/// sent.
///
/// **Choosing a slot is done here and the rest is sent as a key.** The
/// difference is which of them the game already has a path for: the
/// selected slot is a number the client owns outright, while eating and
/// throwing are actions with bindings, a server message and a set of
/// rules about when they are allowed -- all of which exist and none of
/// which should be written a second time for a phone. So the gesture
/// becomes the *key the player has bound*, and everything downstream
/// cannot tell a thumb from a keyboard. Rebinding `E` moves the hold
/// gesture with it, for free.
///
/// The wheel is a wheel for the same reason: `Event::MouseWheel` is
/// already how the bar is stepped, with the wrapping and the clamping
/// written once.
pub(crate) fn hotbar_gesture_event(
    touched: ui::hotbar::Touched,
    input: &mut input::InputState,
    keybinds: &keybinds::Keybinds,
) -> Option<platform::Event> {
    use ui::hotbar::Touched;
    // A key the player has unbound sends nothing, which is what being
    // unbound means. The gesture is still spent -- it did what the
    // binding said, and the binding said nothing.
    let as_key = |action| {
        keybinds.key(action).map(|key| platform::Event::Keyboard {
            key: Some(key),
            // No text: this is a key going down, not a character being
            // typed. See the same note beside the thumb buttons.
            text: platform::Text::default(),
            pressed: true,
            repeat: false,
        })
    };
    match touched {
        Touched::Nothing => None,
        Touched::Pick(slot) => {
            input.hotbar_slot = slot;
            None
        }
        Touched::Step(by) => Some(platform::Event::MouseWheel { lines: by as f32 }),
        // **Never arrives here, and must not become a key if it ever
        // does.** Eating is the one thing the bar reports from
        // `resting` rather than from `handle`, and the frame loop takes
        // it there, where the slot survives into `eat_from`. Turned
        // into a key it would lose the slot and eat from whatever is
        // *selected* instead of from the square under the finger --
        // silently, and only on a phone. The `Throw` arm below has to
        // select the slot first for exactly this reason; the difference
        // is that eating deliberately does not change the selection.
        Touched::Eat(_) => None,
        Touched::Throw(slot) => {
            // The slot thrown from is the slot chosen: `Q` throws from
            // whatever is held, so a flick off a square the player was
            // not holding has to select it first or it would throw the
            // wrong thing. The selection is theirs afterwards, which is
            // also what a keyboard player gets.
            input.hotbar_slot = slot;
            // ...and the key let up again at the frame's end: the drop key
            // held is a throw being charged (`logic::arms`), and a flick is
            // a tap -- the drop, never a throw.
            input.let_up = keybinds.key(keybinds::Action::Drop);
            as_key(keybinds::Action::Drop)
        }
    }
}

#[cfg(test)]
mod drinking_tests {
    use super::goes_in_the_mouth;

    #[test]
    fn a_cut_takes_the_knifes_time_and_looking_away_drops_it() {
        use super::{Cut, CutStep};
        use primitive_shared::types::BLOCK_CARCASS_DEER;
        use std::time::{Duration, Instant};
        let start = Instant::now();
        let at = ((4, 10, 4), BLOCK_CARCASS_DEER);
        let held = Some(primitive_shared::types::BLOCK_FLINT_KNIFE);
        let cut = Cut { cell: at.0, block: at.1, slot: 2, held, started: start };
        assert_eq!(cut.due(Some(at), 2, held, start), CutStep::Cutting, "a cut was instant");
        assert_eq!(cut.due(Some(at), 2, held, start + Duration::from_millis(900)), CutStep::Cutting);
        assert_eq!(cut.due(Some(at), 2, held, start + Duration::from_secs(2)), CutStep::Through, "the knife never got through");
        assert_eq!(cut.due(None, 2, held, start + Duration::from_secs(2)), CutStep::Abandoned, "a cut sent at nothing");
        assert_eq!(cut.due(Some(at), 3, held, start + Duration::from_secs(2)), CutStep::Abandoned, "a cut made with a different hand");
        assert_eq!(cut.due(Some(at), 2, None, start + Duration::from_secs(2)), CutStep::Abandoned);
        assert_eq!(cut.due(Some(at), 2, Some(primitive_shared::types::BLOCK_STONE), start), CutStep::Abandoned);
        let cut_by_someone_else = ((4, 10, 4), BLOCK_CARCASS_DEER | (1 << primitive_shared::types::VARIANT_SHIFT));
        assert_eq!(cut.due(Some(cut_by_someone_else), 2, held, start + Duration::from_secs(2)), CutStep::Abandoned);
    }

    #[test]
    fn a_mouthful_waits_for_the_hand_and_is_dropped_if_the_food_leaves_the_slot() {
        use super::{Meal, MealStep};
        use primitive_shared::types::BLOCK_BERRIES;
        use std::time::{Duration, Instant};
        let mut pack = primitive_shared::inventory::Inventory::new();
        pack.add(BLOCK_BERRIES, 3);
        let slot = (0..40).find(|&s| pack.block_in(s) == Some(BLOCK_BERRIES)).expect("berries in the pack");
        let start = Instant::now();
        let meal = Meal { slot, block: BLOCK_BERRIES, started: start, drinking: false };
        assert_eq!(meal.due(&pack, start), MealStep::Chewing, "eating was instant");
        assert_eq!(meal.due(&pack, start + Duration::from_millis(300)), MealStep::Chewing);
        assert_eq!(meal.due(&pack, start + Duration::from_secs(3)), MealStep::Swallow, "the mouthful never went down");
        pack.take_from(slot, 3);
        assert_eq!(meal.due(&pack, start + Duration::from_secs(3)), MealStep::Abandoned, "food eaten out of an empty slot");
    }
    use primitive_shared::types::{BLOCK_BERRIES, BLOCK_JUG, BLOCK_JUG_WATER, BLOCK_STONE};

    #[test]
    fn the_eat_key_drinks_a_full_jug_and_still_eats_food() {
        // **"Не получается пить из сосуда с водой".** The server would
        // have poured it (`drink_from_slot`); the client decided on
        // `food::is_food` and never sent the message, so the key was
        // dead in the hand that most needed it. Every water a jug can
        // hold, because the kind of water rides in the id's variant
        // (`types::vessel_water`) and a test on one water would have
        // passed while river water stayed undrinkable.
        for water in 0..4u16 {
            let jug = BLOCK_JUG_WATER | (water << primitive_shared::types::VARIANT_SHIFT);
            assert!(goes_in_the_mouth(jug), "a jug of water {water} cannot be drunk");
        }
        assert!(goes_in_the_mouth(BLOCK_BERRIES), "the key stopped being an eat key");
        assert!(!goes_in_the_mouth(BLOCK_JUG), "an empty jug is a gesture that does nothing");
        assert!(!goes_in_the_mouth(BLOCK_STONE), "a stone went in the mouth");
    }
}

#[cfg(test)]
#[path = "use_gesture_tests.rs"]
mod use_gesture_tests;
