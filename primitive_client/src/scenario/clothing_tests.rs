//! **Clothing under armour, played.**
//!
//! "сделай игроков голыми как в расте. еще хочу чтобы ты сделал одежду и
//! возможность надеть ее под броню". A player starts with nothing on, makes
//! a quilted jacket and a grass cape with their hands, puts the jacket on,
//! a cuirass over it, the cape over both and mittens on the hands -- and a
//! friend standing by sees every one of them on the figure, the jacket's
//! sleeves where the cuirass has none. Then the jacket comes off from under
//! the cuirass, which stays on.

use super::*;
use primitive_shared::equipment::{position, Layer, Slot};
use primitive_shared::types as t;

fn slot_holding(s: &Scenario, kind: t::BlockId) -> Option<usize> {
    (0..primitive_shared::inventory::SLOTS).find(|&i| s.inventory.block_in(i).map(t::block_kind) == Some(kind))
}

/// Puts on what is in the pack of `kind`, as the shift-click does, and
/// waits for the server to say it is on.
fn put_on(s: &mut Scenario, kind: t::BlockId) {
    let slot = slot_holding(s, kind).unwrap_or_else(|| panic!("no {} in the pack", t::block_name(kind)));
    s.send(ClientMessage::Equip { slot: slot as u8 });
    let on = s.until(3.0, |s| s.equipment.slots().iter().flatten().any(|stack| stack.block == kind));
    assert!(on, "{} never went on", t::block_name(kind));
}

#[test]
fn a_naked_player_dresses_puts_armour_and_a_cape_over_it_and_a_friend_sees_every_layer() {
    let mut player = Scenario::new();
    let mut friend = player.join("friend");
    let (x0, z) = FIELD;
    player.stand_at(feet_on(x0, z));
    friend.stand_at(feet_on(x0 + 3, z));

    // ---- naked, as everybody starts ----
    assert!(player.equipment.slots().iter().all(Option::is_none), "a new player started dressed: {:?}", player.equipment.slots());
    let bare = player.equipment.worn();
    assert_eq!(bare.insulation, 0.0);
    player.until_both(&mut friend, 1.0, |_, f| f.remote.iter().next().is_some());

    // ---- made by hand ----
    for (block, count) in [(t::BLOCK_CLOTH, 4), (t::BLOCK_WOOL, 2), (t::BLOCK_FIBER, 2), (t::BLOCK_HAY, 6), (t::BLOCK_CORD, 2)] {
        player.give(block, count);
    }
    assert!(player.until(3.0, |s| s.inventory.count(t::BLOCK_HAY) >= 6), "the makings never arrived");
    super::tests::craft(&mut player, "quilted jacket");
    super::tests::craft(&mut player, "grass cape");
    let made = player.until(5.0, |s| s.inventory.count(t::BLOCK_QUILTED_JACKET) == 1 && s.inventory.count(t::BLOCK_GRASS_CAPE) == 1);
    assert!(made, "the jacket and the cape were not made: {:?}", player.inventory.slots().iter().flatten().map(|s| t::block_name(s.block)).collect::<Vec<_>>());

    // ---- the jacket, then the armour over it ----
    put_on(&mut player, t::BLOCK_QUILTED_JACKET);
    let jacket = player.equipment.worn();
    player.give(t::BLOCK_BRONZE_CUIRASS, 1);
    assert!(player.until(3.0, |s| slot_holding(s, t::BLOCK_BRONZE_CUIRASS).is_some()));
    put_on(&mut player, t::BLOCK_BRONZE_CUIRASS);
    assert_eq!(player.equipment.under_in(Slot::Chest).map(|s| s.block), Some(t::BLOCK_QUILTED_JACKET), "the cuirass took the jacket's place");
    assert_eq!(player.equipment.in_slot(Slot::Chest).map(|s| s.block), Some(t::BLOCK_BRONZE_CUIRASS));
    let armoured = player.equipment.worn();
    assert!(armoured.protection > jacket.protection, "the cuirass over the jacket turned nothing more");

    // ---- the cape over everything, mittens on the hands ----
    put_on(&mut player, t::BLOCK_GRASS_CAPE);
    player.give(t::BLOCK_FUR_MITTENS, 1);
    assert!(player.until(3.0, |s| slot_holding(s, t::BLOCK_FUR_MITTENS).is_some()));
    put_on(&mut player, t::BLOCK_FUR_MITTENS);
    let dressed = player.equipment.worn();
    assert_eq!(dressed.pieces, 4);
    // Warmer at every step, and drier with the cape.
    assert!(jacket.insulation > bare.insulation);
    assert!(dressed.insulation > armoured.insulation + 1.0, "the cape and mittens added {} degrees", dressed.insulation - armoured.insulation);
    assert!(dressed.shed_rain > armoured.shed_rain, "the cape kept off no rain");

    // ---- what the friend sees ----
    let seen = player.until_both(&mut friend, 3.0, |_, f| {
        f.remote.iter().any(|p| {
            let o = p.pose().outfit;
            o.worn_in(Slot::Chest) == t::BLOCK_BRONZE_CUIRASS
                && o.under_in(Slot::Chest) == t::BLOCK_QUILTED_JACKET
                && o.worn_in(Slot::Shoulders) == t::BLOCK_GRASS_CAPE
                && o.worn_in(Slot::Hands) == t::BLOCK_FUR_MITTENS
        })
    });
    assert!(seen, "the friend never saw the jacket, the cuirass, the cape and the mittens together");
    // ...drawn: the figure on the friend's screen carries the jacket's
    // picture (its sleeves, where the cuirass has none) as well as the
    // cuirass's, the cape's and the mittens' -- four materials, four
    // pictures (`player_model::garment_layer`).
    let figure = friend.remote.iter().next().expect("the friend sees the player");
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    let pose = figure.pose();
    crate::logic::player_model::append_rigged(&pose, &figure.rig, glam::Vec3::ZERO, [1.0; 3], &mut vertices, &mut indices);
    for (block, what) in [(t::BLOCK_QUILTED_JACKET, "jacket"), (t::BLOCK_BRONZE_CUIRASS, "cuirass"), (t::BLOCK_GRASS_CAPE, "cape"), (t::BLOCK_FUR_MITTENS, "mittens")] {
        let wanted = crate::logic::player_model::garment_layer(block);
        assert!(
            vertices.iter().any(|v| v.light >> crate::logic::player_model::SKIN_LAYER_SHIFT == wanted),
            "the {what} is not drawn on the figure the friend sees"
        );
    }

    // ---- the jacket off from under the cuirass ----
    player.send(ClientMessage::Unequip { slot: position(Slot::Chest, Layer::Under) as u8 });
    let off = player.until(3.0, |s| s.equipment.under_in(Slot::Chest).is_none() && s.inventory.count(t::BLOCK_QUILTED_JACKET) == 1);
    assert!(off, "the jacket never came off from under the cuirass");
    assert_eq!(player.equipment.in_slot(Slot::Chest).map(|s| s.block), Some(t::BLOCK_BRONZE_CUIRASS), "the cuirass came off with it");
    assert!(player.corrections.is_empty(), "the server corrected the player: {:#?}", player.corrections);
}
