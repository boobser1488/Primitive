//! Clothing under armour: two layers in one place, the shoulders and the
//! hands, and the saves from before there were any of them.

use super::*;
use crate::equipment::{position, Layer, Slot, LAYERED, POSITIONS, SLOTS};
use crate::types::*;

fn dressed(blocks: &[BlockId]) -> Equipment {
    let mut worn = Equipment::new();
    for &block in blocks {
        assert!(worn.wear(Stack::new(block, 1)).is_none(), "{block} displaced something");
    }
    worn
}

#[test]
fn a_shirt_and_a_cuirass_are_worn_in_the_same_place_at_once() {
    let worn = dressed(&[BLOCK_CLOTH_TUNIC, BLOCK_BRONZE_CUIRASS]);
    assert_eq!(worn.in_slot(Slot::Chest).map(|s| s.block), Some(BLOCK_BRONZE_CUIRASS));
    assert_eq!(worn.under_in(Slot::Chest).map(|s| s.block), Some(BLOCK_CLOTH_TUNIC));
    assert_eq!(worn.worn().pieces, 2);
}

#[test]
fn a_second_shirt_displaces_the_first_and_leaves_the_cuirass_on() {
    let mut worn = dressed(&[BLOCK_CLOTH_TUNIC, BLOCK_IRON_CUIRASS]);
    let off = worn.wear(Stack::new(BLOCK_WOOL_TUNIC, 1));
    assert_eq!(off.map(|s| s.block), Some(BLOCK_CLOTH_TUNIC));
    assert_eq!(worn.in_slot(Slot::Chest).map(|s| s.block), Some(BLOCK_IRON_CUIRASS));
    assert_eq!(worn.under_in(Slot::Chest).map(|s| s.block), Some(BLOCK_WOOL_TUNIC));
}

#[test]
fn a_cloak_goes_on_the_shoulders_over_a_cuirass_and_a_shirt() {
    let worn = dressed(&[BLOCK_CLOTH_TUNIC, BLOCK_BRONZE_CUIRASS, BLOCK_WOOL_CLOAK]);
    assert_eq!(worn.in_slot(Slot::Shoulders).map(|s| s.block), Some(BLOCK_WOOL_CLOAK));
    assert_eq!(worn.worn().pieces, 3);
    // ...and it warms: the three of them are warmer than the two.
    let two = dressed(&[BLOCK_CLOTH_TUNIC, BLOCK_BRONZE_CUIRASS]).worn().insulation;
    assert!(worn.worn().insulation > two + 3.0, "a wool cloak over armour added {} degrees", worn.worn().insulation - two);
}

#[test]
fn a_quilted_jacket_under_a_cuirass_turns_more_of_a_blow_than_the_cuirass_alone() {
    use crate::injury::Part;
    let alone = dressed(&[BLOCK_BRONZE_CUIRASS]).protection_on(Part::Torso);
    let padded = dressed(&[BLOCK_QUILTED_JACKET, BLOCK_BRONZE_CUIRASS]).protection_on(Part::Torso);
    assert!(padded > alone + 2.0, "padding added {} to {alone}", padded - alone);
    // ...and a shirt under it adds nothing: a shirt is not padding.
    let shirt = dressed(&[BLOCK_CLOTH_TUNIC, BLOCK_BRONZE_CUIRASS]).protection_on(Part::Torso);
    assert_eq!(shirt, alone);
}

#[test]
fn a_blow_wears_the_cuirass_and_not_the_jacket_under_it() {
    let mut worn = dressed(&[BLOCK_QUILTED_JACKET, BLOCK_BRONZE_CUIRASS]);
    let before = worn.under_in(Slot::Chest).map(|s| s.wear());
    let billed = worn.take_a_blow_on(crate::injury::Part::Torso);
    assert_eq!(billed.len(), 1, "both layers were charged for one blow: {billed:?}");
    assert_eq!(worn.under_in(Slot::Chest).map(|s| s.wear()), before, "the jacket under the cuirass wore");
    // ...and with nothing over it, the jacket is what the blow meets.
    let mut bare = dressed(&[BLOCK_QUILTED_JACKET]);
    assert_eq!(bare.take_a_blow_on(crate::injury::Part::Torso).len(), 1);
    assert_eq!(bare.under_in(Slot::Chest).map(|s| s.wear()), Some(1));
}

#[test]
fn wool_under_a_grass_cape_keeps_dry_and_wool_alone_soaks() {
    let wool = dressed(&[BLOCK_WOOL_TUNIC]).worn().shed_rain;
    let caped = dressed(&[BLOCK_WOOL_TUNIC, BLOCK_GRASS_CAPE]).worn().shed_rain;
    assert!(caped > wool * 4.0, "a cape over wool shed {caped:.2} against {wool:.2}");
    // Through, not added: two layers never shed more than all of it.
    let both = dressed(&[BLOCK_TARRED_TUNIC, BLOCK_GRASS_CAPE, BLOCK_WOOL_TUNIC]).worn().shed_rain;
    assert!(both <= 1.0);
}

#[test]
fn the_shade_is_the_outer_layers_and_a_shirt_under_bronze_keeps_no_sun_off() {
    let shirt = dressed(&[BLOCK_CLOTH_TUNIC]).worn().shade;
    let under_bronze = dressed(&[BLOCK_CLOTH_TUNIC, BLOCK_BRONZE_CUIRASS]).worn().shade;
    assert!(shirt > 0.0);
    assert_eq!(under_bronze, 0.0);
}

#[test]
fn mittens_go_on_the_hands_and_keep_them_warm() {
    let worn = dressed(&[BLOCK_FUR_MITTENS]);
    assert_eq!(worn.in_slot(Slot::Hands).map(|s| s.block), Some(BLOCK_FUR_MITTENS));
    assert!(worn.worn().insulation > 0.5);
    const { assert!(crate::equipment::MITTEN_WORK < 1.0, "mittens cost nothing to work in") };
}

#[test]
fn a_save_from_before_the_layers_loses_nothing_that_was_worn() {
    // Five long, as every save was: a shirt and a fur cloak could only be
    // on the one chest slot there was, and the cloak's place is the
    // shoulders now -- so a save with the cloak on the chest is the case.
    let mut old = Equipment {
        worn: vec![
            Some(Stack::new(BLOCK_WOOL_CAP, 1)),
            Some(Stack::new(BLOCK_FUR_CLOAK, 1)),
            Some(Stack::new(BLOCK_CLOTH_TROUSERS, 1)),
            Some(Stack::new(BLOCK_LEATHER_BOOTS, 1)),
            Some(Stack::new(BLOCK_RUCKSACK, 1)),
        ],
    };
    old.sanitize();
    assert_eq!(old.slots().len(), POSITIONS);
    assert_eq!(old.under_in(Slot::Head).map(|s| s.block), Some(BLOCK_WOOL_CAP));
    assert_eq!(old.in_slot(Slot::Shoulders).map(|s| s.block), Some(BLOCK_FUR_CLOAK));
    assert_eq!(old.under_in(Slot::Legs).map(|s| s.block), Some(BLOCK_CLOTH_TROUSERS));
    assert_eq!(old.in_slot(Slot::Feet).map(|s| s.block), Some(BLOCK_LEATHER_BOOTS));
    assert_eq!(old.in_slot(Slot::Back).map(|s| s.block), Some(BLOCK_RUCKSACK));
    assert_eq!(old.slots().iter().flatten().count(), 5, "a piece was lost or doubled");
}

#[test]
fn a_garment_whose_place_is_taken_stays_where_it_was_rather_than_vanish() {
    // Only a hand-made save can have this: a shirt on the outer chest and
    // another under it. Neither is thrown away.
    let mut odd = Equipment::new();
    odd.worn[Slot::Chest.index()] = Some(Stack::new(BLOCK_CLOTH_TUNIC, 1));
    odd.worn[position(Slot::Chest, Layer::Under)] = Some(Stack::new(BLOCK_WOOL_TUNIC, 1));
    odd.sanitize();
    assert_eq!(odd.slots().iter().flatten().count(), 2);
    // ...and a block that is not a garment at all still goes.
    odd.worn[Slot::Legs.index()] = Some(Stack::new(BLOCK_DIRT, 1));
    odd.sanitize();
    assert_eq!(odd.in_slot(Slot::Legs), None);
}

#[test]
fn every_garment_has_a_position_and_only_the_four_places_have_two() {
    for &(id, name) in ALL_BLOCK_IDS {
        let Some(at) = crate::equipment::position_of(id) else { continue };
        assert!(at < POSITIONS, "{name} at {at}");
        if at >= SLOTS {
            assert!(at - SLOTS < LAYERED, "{name} is under a place with one layer");
        }
    }
}
