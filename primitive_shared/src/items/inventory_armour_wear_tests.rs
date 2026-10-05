use super::*;
use crate::quality::Quality;
use crate::types::{BLOCK_IRON_CUIRASS, BLOCK_LEATHER_TUNIC};

/// The bug this is here for: `damage` carries the maker's mark in its
/// top byte, `take_a_blow` compared that whole word against a
/// durability of a few hundred, and a cuirass somebody had spent two
/// days of iron on was gone the first time anything hit them. Every
/// garment in the game that has a life in it is judged when it is
/// made, so this was every set of armour anybody ever forged.
#[test]
fn a_piece_of_armour_somebody_made_survives_the_first_blow_that_lands() {
    for fraction in [0.0, 0.5, 1.0] {
        let mut kit = Equipment::default();
        kit.wear(Stack::new(BLOCK_IRON_CUIRASS, 1).with_quality(Quality::from_fraction(fraction)));
        let after = kit.take_a_blow();
        assert_eq!(
            after.iter().map(|&(_, wear)| wear).collect::<Vec<_>>(),
            vec![Wear::Worn],
            "a cuirass judged at {fraction} came apart on the first blow"
        );
        assert!(
            kit.in_slot(crate::equipment::Slot::Chest).is_some(),
            "the slot is empty after one blow"
        );
    }
}

/// ...and it still wears out, at the end of the life quality gave it.
/// The other half of the same mistake: comparing against the *kind's*
/// durability rather than the piece's threw away
/// `quality::durability_scale`, so a fine tunic and a poor one lasted
/// exactly as long.
#[test]
fn a_finely_made_tunic_takes_more_blows_than_a_poor_one_and_both_wear_out() {
    let blows_until_gone = |fraction: f32| {
        let mut kit = Equipment::default();
        kit.wear(
            Stack::new(BLOCK_LEATHER_TUNIC, 1).with_quality(Quality::from_fraction(fraction)),
        );
        let mut blows = 0u32;
        loop {
            blows += 1;
            let after = kit.take_a_blow();
            assert!(blows < 10_000, "a tunic that never wore out");
            if after.iter().any(|&(_, wear)| wear == Wear::Broke) {
                return blows;
            }
        }
    };
    let poor = blows_until_gone(0.0);
    let fine = blows_until_gone(1.0);
    assert!(fine > poor, "a fine tunic ({fine}) lasted no longer than a poor one ({poor})");
    // ...and the plain one, which is what every piece in every save
    // written before quality existed reads as, is between them.
    let plain = {
        let mut kit = Equipment::default();
        kit.wear(Stack::new(BLOCK_LEATHER_TUNIC, 1));
        let mut blows = 0;
        loop {
            blows += 1;
            if kit.take_a_blow().iter().any(|&(_, wear)| wear == Wear::Broke) {
                break blows;
            }
        }
    };
    assert!(poor < plain && plain < fine, "poor {poor}, plain {plain}, fine {fine}");
}

/// A lit torch is the other place the raw word was compared against a
/// durability. Nothing marks one today -- `light_torch` clears the
/// word -- so this states the property rather than reproducing a
/// failure: a torch burns for its whole life whatever is in the top
/// byte.
#[test]
fn a_torch_burns_for_its_whole_life_whatever_the_maker_did() {
    let lit = crate::types::BLOCK_TORCH_LIT;
    let life = crate::types::tool_durability(lit).expect("a torch with no life in it");
    let mut pack = Inventory::new();
    pack.add_worn(lit, 1, Stack::new(lit, 1).with_quality(Quality::FINEST).damage);
    assert_eq!(pack.burn_torch(0, 1), TorchBurn::Burning, "a fine torch guttered at once");
    assert_eq!(pack.burn_torch(0, life), TorchBurn::WentOut);
}
