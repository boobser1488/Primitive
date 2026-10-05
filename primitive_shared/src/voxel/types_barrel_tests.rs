use super::*;
use crate::body::Water;

#[test]
fn a_jug_keeps_its_water_through_being_set_down_and_broken_and_says_which() {
    for kind in [Water::Fresh, Water::Standing, Water::Salt] {
        assert_eq!(
            block_drop(jug_of(kind)),
            Some(jug_of(kind)),
            "a jug of {kind:?} broken on the ground came back as other water"
        );
        assert!(water_label(jug_of(kind)).is_some(), "a jug of {kind:?} does not say what is in it");
    }
    assert_eq!(water_label(jug_of(Water::Standing)), Some("pond water"));
    assert_eq!(water_label(barrel_of(Water::Salt, 3)), Some("sea water"));
    assert_eq!(water_label(BLOCK_BARREL), None, "an empty barrel says it holds water");
    assert_eq!(water_label(BLOCK_JUG), None, "an empty jug says it holds water");
}

#[test]
fn a_barrel_gives_back_every_jug_that_was_poured_into_it() {
    let mut barrel = BLOCK_BARREL;
    for _ in 0..BARREL_JUGS {
        barrel = barrel_after_pouring(barrel, jug_of(Water::Fresh)).expect("room in the barrel");
    }
    assert_eq!(barrel_contents(barrel), Some((Water::Fresh, BARREL_JUGS)));
    assert_eq!(
        barrel_after_pouring(barrel, jug_of(Water::Fresh)),
        None,
        "one jug more than it holds went into a full barrel"
    );
    let mut dipped = 0;
    while let Some((next, jug)) = barrel_after_dipping(barrel) {
        assert_eq!(jug, jug_of(Water::Fresh));
        barrel = next;
        dipped += 1;
    }
    assert_eq!(dipped, BARREL_JUGS, "water was made or lost in the barrel");
    assert_eq!(barrel, BLOCK_BARREL);
}

#[test]
fn a_drink_from_a_barrel_takes_a_jug_and_tastes_of_what_is_in_it() {
    // One drink is one jug off the level -- the same step a dipped jug
    // takes -- so a barrel drunk from by hand runs dry after exactly
    // as many drinks as it holds jugs, and not one more.
    for kind in [Water::Fresh, Water::Standing, Water::Salt] {
        let mut barrel = barrel_of(kind, BARREL_JUGS);
        let mut drinks = 0;
        while let Some((next, swallowed)) = barrel_after_drinking(barrel) {
            assert_eq!(swallowed, kind, "a barrel of {kind:?} was drunk as {swallowed:?}");
            assert_eq!(
                barrel_contents(next).map(|(_, jugs)| jugs),
                barrel_contents(barrel).map(|(_, jugs)| jugs - BARREL_DRINK_JUGS),
                "a drink took something other than the defined amount"
            );
            barrel = next;
            drinks += 1;
        }
        assert_eq!(drinks, BARREL_JUGS / BARREL_DRINK_JUGS, "{kind:?}: the barrel is a well");
        assert_eq!(barrel, BLOCK_BARREL, "a drunk-dry barrel kept its kind of water");
    }
}

#[test]
fn a_barrel_gives_back_every_jug_of_grain_that_was_poured_into_it() {
    use crate::inventory::JUG_UNITS;
    for goods in [BLOCK_GRAIN, BLOCK_SEEDS, BLOCK_MILLET] {
        let mut barrel = BLOCK_BARREL;
        for _ in 0..BARREL_JUGS {
            barrel = barrel_after_pouring_goods(barrel, goods, JUG_UNITS).expect("room in the barrel");
        }
        assert_eq!(barrel_goods(barrel), Some((goods, BARREL_JUGS)));
        assert_eq!(
            barrel_after_pouring_goods(barrel, goods, JUG_UNITS),
            Err(BarrelRefusal::Full),
            "an eighth jug of {goods} went into a full barrel"
        );
        let mut scooped = 0;
        while let Ok((next, out)) = barrel_after_scooping(barrel) {
            assert_eq!(out, goods, "a barrel of {goods} gave back something else");
            barrel = next;
            scooped += 1;
        }
        assert_eq!(scooped, BARREL_JUGS, "grain was made or lost in the barrel");
        assert_eq!(barrel, BLOCK_BARREL, "a barrel scooped dry did not become the empty barrel");
    }
}

#[test]
fn a_barrel_holds_one_thing_and_says_why_it_refuses_another() {
    use crate::inventory::JUG_UNITS;
    let wheat = barrel_after_pouring_goods(BLOCK_BARREL, BLOCK_GRAIN, JUG_UNITS).unwrap();
    assert_eq!(
        barrel_after_pouring_goods(wheat, BLOCK_MILLET, JUG_UNITS),
        Err(BarrelRefusal::HoldsOtherGoods),
        "millet went into a barrel of wheat"
    );
    assert_eq!(
        barrel_after_pouring_goods(barrel_of(Water::Fresh, 2), BLOCK_SEEDS, JUG_UNITS),
        Err(BarrelRefusal::HoldsWater),
        "seed was poured into water"
    );
    assert_eq!(barrel_after_pouring(wheat, jug_of(Water::Fresh)), None, "water was poured onto grain");
    assert_eq!(barrel_after_dipping(wheat), None, "a jug of water came out of a barrel of grain");
    assert_eq!(barrel_after_drinking(wheat), None, "somebody drank a barrel of grain");
    assert_eq!(
        barrel_after_pouring_goods(BLOCK_BARREL, BLOCK_GRAIN, JUG_UNITS - 1),
        Err(BarrelRefusal::JugNotFull),
        "a part jug raised the level by a whole one"
    );
    assert_eq!(
        barrel_after_pouring_goods(BLOCK_BARREL, BLOCK_SAND, JUG_UNITS),
        Err(BarrelRefusal::NotForABarrel)
    );
    assert_eq!(barrel_after_scooping(BLOCK_BARREL), Err(BarrelRefusal::Empty));
    assert_eq!(barrel_after_scooping(barrel_of(Water::Fresh, 3)), Err(BarrelRefusal::Empty));
    // Dipped dry, it holds nothing, and a barrel of nothing takes water.
    let (dry, _) = barrel_after_scooping(wheat).unwrap();
    assert!(barrel_after_pouring(dry, jug_of(Water::Fresh)).is_some(), "an emptied grain barrel refused water");
}

#[test]
fn every_barrel_of_grain_is_a_block_the_server_accepts_and_no_empty_one_is() {
    for goods in [BLOCK_GRAIN, BLOCK_SEEDS, BLOCK_MILLET] {
        for jugs in 1..=BARREL_JUGS {
            let barrel = barrel_of_goods(goods, jugs).unwrap();
            assert!(is_known_block(barrel), "{goods} x{jugs} is an id the anti-cheat refuses");
            assert!(is_barrel(barrel));
            assert_eq!(barrel_contents(barrel), None, "a barrel of {goods} says it holds water");
        }
        assert_eq!(barrel_of_goods(goods, 0), Some(BLOCK_BARREL));
        let hollow = barrel_of_goods(goods, 1).unwrap() & !VARIANT_MASK;
        assert!(!is_known_block(hollow), "a grain barrel of nothing is a second empty barrel");
    }
}

#[test]
fn a_barrel_cannot_turn_the_sea_into_something_you_can_drink() {
    let river = barrel_after_pouring(BLOCK_BARREL, jug_of(Water::Fresh)).unwrap();
    let spoiled = barrel_after_pouring(river, jug_of(Water::Salt)).unwrap();
    let (_, jug) = barrel_after_dipping(spoiled).unwrap();
    assert_eq!(vessel_water(jug), Water::Salt, "the sea came out of the barrel fresh");
    // Pond water after the sea does not make it better either.
    let still = barrel_after_pouring(spoiled, jug_of(Water::Standing)).unwrap();
    assert_eq!(barrel_contents(still).map(|(kind, _)| kind), Some(Water::Salt));
    // ...but a barrel dipped dry holds nothing, and nothing has no kind.
    let (dry, _) = barrel_after_dipping(barrel_of(Water::Salt, 1)).unwrap();
    assert_eq!(dry, BLOCK_BARREL);
    let fresh_again = barrel_after_pouring(dry, jug_of(Water::Fresh)).unwrap();
    assert_eq!(barrel_contents(fresh_again), Some((Water::Fresh, 1)));
}

#[test]
fn only_a_full_jug_pours_and_every_barrel_is_a_block_the_server_accepts() {
    assert_eq!(barrel_after_pouring(BLOCK_BARREL, BLOCK_JUG), None);
    assert_eq!(barrel_after_pouring(BLOCK_BARREL, BLOCK_STONE), None);
    assert_eq!(barrel_after_pouring(BLOCK_STONE, jug_of(Water::Fresh)), None);
    assert_eq!(barrel_after_dipping(BLOCK_BARREL), None);
    assert_eq!(barrel_after_drinking(BLOCK_BARREL), None);
    assert_eq!(barrel_after_drinking(BLOCK_STONE), None);
    for kind in [Water::Fresh, Water::Standing, Water::Salt] {
        for jugs in 0..=BARREL_JUGS {
            let barrel = barrel_of(kind, jugs);
            assert!(is_known_block(barrel), "{kind:?} x{jugs} is an id the anti-cheat refuses");
            assert!(is_barrel(barrel));
        }
    }
}
