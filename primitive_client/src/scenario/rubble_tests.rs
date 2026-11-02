//! **Rubble dug out, played**: a cell of granite cobble taken apart with a
//! pick, what it drops lying in the hole as lumps of granite -- stones, in
//! their rock, not a picture of grit -- and every one of them picked up.
//! "вместо крошки породы сделай глыбы и им модели": the dig used to drop a
//! heap of grey grit, one picture for every rock.
//!
//! The pictures, through the real renderer:
//!
//! ```text
//! PRIMITIVE_SCENARIO_SHOTS=<absolute dir> cargo test -p primitive_client --lib scenario::rubble_tests -- --nocapture
//! ```

use super::*;
use primitive_shared::protocol::EntityKind;
use primitive_shared::types as t;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

/// The lumps of rubble this client draws lying about: their ids and what
/// each is.
fn lumps_lying(s: &Scenario) -> Vec<(u64, t::BlockId)> {
    s.in_view
        .iter()
        .filter_map(|e| match e.kind {
            EntityKind::Item { block, .. } if t::block_kind(block) == t::BLOCK_STONE_CHIPS => Some((e.id, block)),
            _ => None,
        })
        .collect()
}

#[test]
fn granite_cobble_dug_out_lies_as_granite_lumps_and_every_one_is_picked_up() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let cell = (x0 + 1, GROUND, z);
    let granite = primitive_shared::ground::ROCKS[3];
    let lump = primitive_shared::build::handful_of(granite.cobble).expect("cobble comes in handfuls");
    s.stand_at(feet_on(x0, z));
    s.build(&[(cell, granite.cobble)]);
    s.give(t::BLOCK_STONE_PICKAXE, 1);
    s.select(t::BLOCK_STONE_PICKAXE);
    s.look_at_face(cell, (0, 1, 0));
    s.input.breaking = true;
    let dug = s.until(60.0, |s| s.block(cell) == Some(t::BLOCK_AIR));
    s.input.breaking = false;
    assert!(dug, "the dig never finished: {:?}", s.block(cell).map(t::block_name));
    s.seconds(0.8);

    // **What lies there is granite lumps**, drawn as lumps: four quarters of
    // a heap of granite cobble, each a lump of granite and not of the common
    // stone, and each a model of its own rather than its icon cut into a
    // plate.
    let lying = lumps_lying(&s);
    let on_server = s.server().count_on_the_ground(lump);
    assert_eq!(on_server, 4, "a cell of cobble left {on_server} lumps on the ground");
    assert!(!lying.is_empty(), "the client draws no lump where the server has {on_server}");
    assert!(lying.iter().all(|&(_, block)| block == lump), "a lump is not granite: {:?}", lying.iter().map(|&(_, b)| b).collect::<Vec<_>>());
    assert!(crate::engine::mesh::has_carried_model(lump), "a lump is drawn as its icon, not as a stone");
    // Which of the three stones each is, is its id's (`mesh::dropped_lump_shape`,
    // and `mesh_stone_tests` for the shapes): four quarters falling into one
    // hole lie as one stack, so a dig shows one stone here.
    s.shot("rubble/lying");

    // ...and every one of them picked up, bent down for.
    s.pick_up_round(3.5);
    let got = s.until(5.0, |s| s.inventory.count(lump) >= 4);
    assert!(got, "a cell of granite cobble gave {} lumps to the pack", s.inventory.count(lump));
    // `count` asks the kind; the rock is in the id, so every stack is asked.
    let other: Vec<t::BlockId> = s
        .inventory
        .slots()
        .iter()
        .flatten()
        .filter(|stack| t::block_kind(stack.block) == t::BLOCK_STONE_CHIPS && stack.block != lump)
        .map(|stack| stack.block)
        .collect();
    assert!(other.is_empty(), "a lump came back in the pack as another rock's: {other:?}");
    assert!(s.until(2.0, |s| lumps_lying(s).is_empty()), "lumps still drawn on the ground after they were picked up");
    no_corrections(&s);
}
