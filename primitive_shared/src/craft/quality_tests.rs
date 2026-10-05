use super::*;

/// The same roll for everybody, so what moves is the maker.
const MIDDLING_ROLL: f32 = 0.5;

fn wrecked() -> Maker {
    Maker {
        fatigue: 1.0,
        comfort: 0.0,
        health: 0.3,
        hunger: 0.9,
        at_station: false,
        tool: 0.0,
        accuracy: None,
    }
}

#[test]
fn an_unmarked_item_behaves_exactly_as_it_did_before_quality_existed() {
    let plain = Quality::PLAIN;
    assert!(!plain.is_marked(), "an old axe reads as judged");
    assert_eq!(plain.band(), None, "an old axe gets a word under it");
    for scale in [
        durability_scale(plain),
        speed_scale(plain),
        protection_scale(plain),
        nutrition_scale(plain),
    ] {
        assert!(
            (scale - 1.0).abs() < 1e-6,
            "an unjudged item is worth {scale} of itself"
        );
    }
    assert_eq!(keeping_chance(plain), 0.0);
}

#[test]
fn a_rested_maker_at_a_bench_beats_a_wreck_in_a_field_on_the_same_roll() {
    let good = Maker::RESTED.judge(MIDDLING_ROLL);
    let bad = wrecked().judge(MIDDLING_ROLL);
    assert!(
        good > bad,
        "the wreck made a {:?} and the rested smith a {:?}",
        bad.band(),
        good.band()
    );
    assert_eq!(good.band(), Some(Band::Fine));
    assert_eq!(bad.band(), Some(Band::Poor));
}

#[test]
fn every_part_of_the_makers_state_moves_the_piece_on_its_own() {
    let base = Maker::ORDINARY;
    let worse = [
        Maker { fatigue: 1.0, ..base },
        Maker { comfort: 0.0, ..base },
        Maker { health: 0.2, ..base },
        Maker { hunger: 1.0, ..base },
        Maker { at_station: false, ..base },
        Maker { tool: 0.0, ..base },
    ];
    for (index, maker) in worse.iter().enumerate() {
        assert!(
            maker.aim() < base.aim(),
            "input {index} changed for the worse and the piece did not"
        );
    }
}

#[test]
fn the_roll_narrows_for_a_steady_hand_and_opens_for_a_shaking_one() {
    let steady = Maker::RESTED;
    let shaky = wrecked();
    assert!(
        steady.spread() < shaky.spread() / 2.0,
        "a rested maker is as unpredictable as an exhausted one"
    );
    // ...and the point of that: the good maker's worst day still beats
    // the bad maker's best.
    let steady_worst = steady.judge(0.0);
    let shaky_best = shaky.judge(1.0);
    assert!(
        steady_worst > shaky_best,
        "a wreck's luckiest piece ({:?}) beat a rested smith's unluckiest ({:?})",
        shaky_best.band(),
        steady_worst.band()
    );
}

#[test]
fn the_roll_still_decides_something() {
    let maker = Maker::RESTED;
    assert!(
        maker.judge(1.0) > maker.judge(0.0),
        "the same maker makes the same piece every time"
    );
}

#[test]
fn hitting_the_marker_is_half_the_piece_and_never_all_of_it() {
    let struck_true = Maker {
        accuracy: Some(1.0),
        ..wrecked()
    };
    let fumbled = Maker {
        accuracy: Some(0.0),
        ..Maker::RESTED
    };
    assert!(
        struck_true.aim() > wrecked().aim(),
        "playing the mini-game well was worth nothing"
    );
    assert!(
        fumbled.aim() < Maker::RESTED.aim(),
        "playing it badly cost nothing"
    );
    // Neither end swamps the other: a wreck who plays perfectly still
    // does not out-make a rested smith who fumbles badly, because the
    // state is the other half.
    assert!(
        struck_true.aim() < Maker::RESTED.aim(),
        "the mini-game replaced the maker's state instead of joining it"
    );
}

#[test]
fn a_better_tool_lasts_longer_and_a_poor_one_is_still_worth_carrying() {
    let fine = Quality::from_fraction(1.0);
    let poor = Quality::from_fraction(0.0);
    assert!(
        durability_scale(fine) > durability_scale(poor) * 2.0,
        "a fine tool is not worth making"
    );
    assert!(
        durability_scale(poor) > 0.5,
        "a poor tool is not worth making"
    );
    assert!(
        speed_scale(fine) / speed_scale(poor) < 1.3,
        "speed is doing durability's job"
    );
}

#[test]
fn the_bands_are_reachable_and_fine_is_the_rare_one() {
    let mut seen = [0usize; 4];
    // A steady maker rolling across the whole range: the spread of
    // bands a player actually meets.
    for step in 0..=100 {
        let roll = step as f32 / 100.0;
        let band = Maker::ORDINARY.judge(roll).band().expect("a judged piece");
        seen[band as usize] += 1;
    }
    assert!(seen[Band::Plain as usize] > 0, "plain is unreachable");
    assert!(seen[Band::Good as usize] > 0, "good is unreachable");
    assert!(seen[Band::Fine as usize] > 0, "fine is unreachable");
    assert!(
        seen[Band::Fine as usize] < seen[Band::Good as usize],
        "fine is as common as good"
    );
}

#[test]
fn a_judgement_is_only_put_on_what_it_changes() {
    use crate::types::{
        BLOCK_BRICK, BLOCK_COOKED_MEAT, BLOCK_PLANKS, BLOCK_LEATHER_TUNIC, BLOCK_STONE_PICKAXE,
    };
    for block in [BLOCK_LEATHER_TUNIC, BLOCK_STONE_PICKAXE, BLOCK_COOKED_MEAT] {
        assert!(
            takes_quality(block),
            "{} is not judged and quality changes what it does",
            crate::types::block_name(block)
        );
    }
    // ...and the things a judgement would do nothing to but fragment
    // the pack. See the function's own note.
    for block in [BLOCK_BRICK, BLOCK_PLANKS] {
        assert!(
            !takes_quality(block),
            "{} is judged and nothing reads the judgement",
            crate::types::block_name(block)
        );
    }
}

#[test]
fn quality_and_wear_fit_in_one_word_without_touching_each_other() {
    // The longest life any tool has, several times over.
    for wear in [0u32, 1, 500, 100_000] {
        for byte in [0u8, 1, 128, 255] {
            let word = wear | (u32::from(byte) << QUALITY_SHIFT);
            assert_eq!(word & WEAR_MASK, wear);
            assert_eq!((word >> QUALITY_SHIFT) as u8, byte);
        }
    }
}
