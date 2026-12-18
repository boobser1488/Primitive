//! **A block of earth the bar showed and the server did not have.**
//!
//! «я взял блок земли, он будто был только у клиента ... может быть ставил
//! в траву, а может и на гравий» -- and the server answered "у вас этого
//! нет". The client predicts nothing of the pack: it draws the last snapshot
//! the server sent (`logic::inventory`). So a bar that is wrong is a snapshot
//! that never arrived, and the one way a snapshot did not arrive was a full
//! queue: the server's queue to a player refuses what does not fit
//! (`PlayerHandle::send`), the chunk pump used to fill it to the brim while
//! the client was walking into new country, and the pack sent after a block
//! was set down -- the one that said it was spent -- was refused with the
//! flag that says it is owed already taken down. Nothing sent it again. The
//! bar went on showing the block, and the next click at the grass or the
//! gravel was "you are not carrying that".
//!
//! What is mended, and what each assertion here stands for: a refused pack
//! is owed until it goes (`send_inventory`, `resend_owed`), the chunks leave
//! room in the queue for play (`connection::PLAY_HEADROOM`), and a refusal
//! for want of the thing in the hand sends the pack as it really is.
//!
//! The queue is made to refuse by a door on the server
//! (`Server::fall_behind_named`), because a really full queue cannot be held
//! full from a test -- the writer drains it on another thread -- and what is
//! tested is what the server does with a refusal, which the door is exactly.

use super::*;
use primitive_shared::notice::Notice;
use primitive_shared::types as t;

fn told(s: &Scenario, what: Notice) -> bool {
    s.heard_any(|m| matches!(m, ServerMessage::Notice { what: w } if *w == what))
}

/// Where the pack this client draws and the pack the server holds differ,
/// square by square; empty when they are the same pack.
fn where_the_packs_differ(s: &Scenario) -> Vec<String> {
    let server = s.server().player_inventory().expect("nobody is connected");
    let squares = server.slots().len().max(s.inventory.slots().len());
    (0..squares)
        .filter_map(|i| {
            let drawn = s.inventory.slots().get(i).copied().flatten();
            let held = server.slots().get(i).copied().flatten();
            (drawn != held).then(|| {
                let name = |stack: Option<primitive_shared::inventory::Stack>| {
                    stack.map(|stack| format!("{} x{}", t::block_name(stack.block), stack.count))
                };
                format!("square {i}: drawn {:?}, held {:?}", name(drawn), name(held))
            })
        })
        .collect()
}

/// Sets the earth in the hand down on the top of `on`, and waits for the
/// server to have it in the cell over it.
fn set_earth_on(s: &mut Scenario, on: (i32, i32, i32)) {
    let over = (on.0, on.1 + 1, on.2);
    s.look_at_face(on, (0, 1, 0));
    s.use_aimed();
    let laid = s.until(3.0, |s| s.server().block_at(over.0, over.1, over.2) == Some(t::BLOCK_DIRT));
    assert!(laid, "the earth never went down on {}", s.block(on).map_or("nothing", t::block_name));
}

#[test]
fn earth_set_down_while_the_queue_is_full_leaves_the_bar_as_the_server_has_it_and_the_rest_goes_into_grass_and_onto_gravel() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0, z));
    // The owner's pack: handfuls in the first square, the block beside them.
    s.give(t::BLOCK_HANDFUL_EARTH, 3);
    s.give(t::BLOCK_DIRT, 3);
    s.select(t::BLOCK_DIRT);
    let turf = (x0 + 1, g, z - 1);
    let tuft = (x0 + 1, g + 1, z + 1);
    let gravel = (x0 + 2, g, z);
    s.build(&[(tuft, t::BLOCK_TALL_GRASS), (gravel, t::BLOCK_GRAVEL)]);
    s.frames(10);
    assert!(where_the_packs_differ(&s).is_empty(), "the packs differ before anything: {:?}", where_the_packs_differ(&s));

    // One block down while every message to this client is refused.
    s.server().fall_behind_named(&s.name, true);
    set_earth_on(&mut s, turf);
    s.frames(10);
    assert_eq!(
        s.inventory.count(t::BLOCK_DIRT),
        3,
        "the refusal never happened, so this is not the case it is about"
    );

    // ...and the queue has room again: the pack the server holds is drawn.
    s.server().fall_behind_named(&s.name, false);
    let healed = s.until(2.0, |s| where_the_packs_differ(s).is_empty());
    assert!(healed, "the pack the full queue refused was never sent again: {:?}", where_the_packs_differ(&s));
    assert_eq!(s.inventory.count(t::BLOCK_DIRT), 2, "the bar shows earth the server spent");

    // The rest into the long grass and onto the gravel, without a word.
    s.look_at(DVec3::new(f64::from(tuft.0) + 0.5, f64::from(tuft.1) + 0.3, f64::from(tuft.2) + 0.5));
    assert_eq!(s.aimed().map(|(cell, _)| cell), Some(tuft), "not aimed at the grass");
    s.use_aimed();
    let in_grass = s.until(3.0, |s| s.server().block_at(tuft.0, tuft.1, tuft.2) == Some(t::BLOCK_DIRT));
    assert!(in_grass, "the earth never went into the grass");
    set_earth_on(&mut s, gravel);
    s.frames(10);
    assert!(!told(&s, Notice::NotCarryingThat), "told it was not carrying earth the bar showed");
    assert!(where_the_packs_differ(&s).is_empty(), "the packs differ at the end: {:?}", where_the_packs_differ(&s));
    assert_eq!(s.inventory.count(t::BLOCK_DIRT), 0, "earth is left on the bar after all three went down");
    assert_eq!(s.inventory.count(t::BLOCK_HANDFUL_EARTH), 3, "the handfuls beside it were spent");
}

#[test]
fn a_placement_refused_for_want_of_the_block_sends_the_pack_as_it_really_is() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_HANDFUL_EARTH, 2);
    s.select(t::BLOCK_HANDFUL_EARTH);
    s.heard.clear();
    // What a bar showing a block the pack does not hold asks for.
    s.send(ClientMessage::SetBlock { global_x: x0 + 1, global_y: GROUND + 1, global_z: z, block_id: t::BLOCK_DIRT });
    let answered = s.until(2.0, |s| told(s, Notice::NotCarryingThat));
    assert!(answered, "the server did not say why");
    s.frames(5);
    let index = |want: fn(&ServerMessage) -> bool| s.heard.iter().position(want);
    let refused = index(|m| matches!(m, ServerMessage::Notice { what: Notice::NotCarryingThat }));
    let pack = index(|m| matches!(m, ServerMessage::InventoryState { .. }));
    assert!(
        matches!((refused, pack), (Some(r), Some(p)) if p > r),
        "the refusal came without the pack to put the bar straight"
    );
    assert_eq!(s.server().block_at(x0 + 1, GROUND + 1, z), Some(t::BLOCK_AIR), "earth went down out of nothing");
}

/// A swing at a cell that is already air -- broken by somebody else a moment
/// before, or gone before this client heard -- costs the pick nothing. It
/// used to cost a stroke of wear, the same as a swing that broke something.
#[test]
fn breaking_a_cell_that_is_already_air_does_not_wear_the_pick() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_STONE_PICKAXE, 1);
    s.select(t::BLOCK_STONE_PICKAXE);
    s.frames(5);
    let worn = |s: &Scenario| {
        let pack = s.server().player_inventory().expect("nobody is connected");
        pack.slots().iter().flatten().find(|stack| t::block_kind(stack.block) == t::BLOCK_STONE_PICKAXE).map(|stack| stack.damage)
    };
    let before = worn(&s);
    assert!(before.is_some(), "no pick in the pack");
    let air = (x0 + 1, GROUND + 2, z);
    assert_eq!(s.server().block_at(air.0, air.1, air.2), Some(t::BLOCK_AIR), "the cell is not air");
    s.send(ClientMessage::SetBlock { global_x: air.0, global_y: air.1, global_z: air.2, block_id: t::BLOCK_AIR });
    s.frames(10);
    assert_eq!(worn(&s), before, "a swing at air wore the pick");
}
