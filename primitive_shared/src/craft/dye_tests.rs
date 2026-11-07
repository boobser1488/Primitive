use super::*;
use crate::mortar::{BLOCK_DYE_BLACK, BLOCK_DYE_BLUE, BLOCK_DYE_RED, BLOCK_DYE_YELLOW};
use crate::types::{garment_tint, is_known_block, BLOCK_IRON_HELM, BLOCK_LEATHER_TUNIC};

#[test]
fn every_garment_of_wool_or_cloth_reads_back_every_dye() {
    for garment in [BLOCK_WOOL_CAP, BLOCK_WOOL_TUNIC, BLOCK_WOOL_CLOAK, BLOCK_CLOTH_TROUSERS, BLOCK_CLOTH_WRAPS] {
        assert_eq!(dye_of(garment), None, "undyed is no dye");
        for dye in Dye::ALL {
            let id = dyed(garment, dye);
            assert_eq!(dye_of(id), Some(dye));
            assert_eq!(block_kind(id), garment, "a dyed tunic is still a tunic");
            assert!(is_known_block(id), "{garment} dyed {dye:?} is an id the game writes");
        }
    }
}

#[test]
fn leather_and_metal_take_no_dye() {
    assert!(apply(BLOCK_LEATHER_TUNIC, BLOCK_DYE_BLUE).is_none());
    assert!(apply(BLOCK_IRON_HELM, BLOCK_DYE_RED).is_none());
    assert!(!is_known_block(BLOCK_LEATHER_TUNIC | (1 << crate::types::VARIANT_SHIFT)));
}

#[test]
fn a_tunic_soaks_up_two_pastes_and_a_cap_one() {
    assert_eq!(apply(BLOCK_WOOL_TUNIC, BLOCK_DYE_YELLOW), Some((dyed(BLOCK_WOOL_TUNIC, Dye::Yellow), 2)));
    assert_eq!(apply(BLOCK_CLOTH_CAP, BLOCK_DYE_YELLOW).map(|(_, n)| n), Some(1));
}

#[test]
fn a_dyed_garment_dyed_again_takes_the_new_colour_and_not_the_same_one_twice() {
    let blue = dyed(BLOCK_WOOL_TUNIC, Dye::Blue);
    assert_eq!(apply(blue, BLOCK_DYE_BLUE), None, "a second bowl of blue changes nothing");
    assert_eq!(apply(blue, BLOCK_DYE_BLACK).map(|(id, _)| dye_of(id)), Some(Some(Dye::Black)));
}

#[test]
fn a_dyed_garment_is_drawn_in_its_dye_and_not_in_its_wool() {
    let undyed = garment_tint(BLOCK_WOOL_TUNIC).expect("wool is tinted");
    let red = garment_tint(dyed(BLOCK_WOOL_TUNIC, Dye::Red)).expect("so is red wool");
    assert_ne!(undyed, red);
    assert_eq!(red, Dye::Red.colour());
}

#[test]
fn the_six_dyes_are_six_colours_told_apart() {
    for (i, a) in Dye::ALL.iter().enumerate() {
        for b in &Dye::ALL[i + 1..] {
            let (x, y) = (a.colour(), b.colour());
            let distance: f32 = (0..3).map(|k| (x[k] - y[k]).abs()).sum();
            assert!(distance > 0.2, "{a:?} and {b:?} are one colour to the eye");
        }
    }
}

#[test]
fn every_paste_is_a_dye_and_back() {
    for dye in Dye::ALL {
        assert_eq!(Dye::of_paste(dye.paste()), Some(dye));
        assert!(is_known_block(dye.paste()));
    }
}
