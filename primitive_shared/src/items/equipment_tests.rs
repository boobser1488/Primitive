use super::*;
use crate::types::*;

/// Dresses the four garment slots. The back is always empty here --
/// a rucksack is worn and is not a garment, so it can change none of
/// the numbers these tests are about.
fn set(blocks: [Option<BlockId>; GARMENT_SLOTS]) -> Worn {
    let mut pieces = [None; SLOTS];
    for (i, block) in blocks.iter().enumerate() {
        pieces[i] = block.and_then(garment);
    }
    Worn::total(pieces)
}

#[test]
fn fur_is_the_warm_coat_you_can_have_on_the_third_night_and_it_costs_you_to_wear_it() {
    // The whole argument for a fourth material, in one test. Fur has
    // to sit between leather and wool on warmth -- otherwise it is
    // either pointless or it makes the tannery pointless -- and it
    // has to be *worse* than both at moving about, because what it
    // costs is the only reason a player ever takes it off.
    let fur = garment(BLOCK_FUR_CLOAK).expect("fur is worn");
    let leather = garment(BLOCK_LEATHER_TUNIC).expect("leather is worn");
    let wool = garment(BLOCK_WOOL_TUNIC).expect("wool is worn");

    assert!(
        leather.insulation < fur.insulation && fur.insulation < wool.insulation,
        "fur must be warmer than leather and cooler than wool"
    );
    // Rain: the hair carries water off a fur better than a fleece
    // holds it out, and worse than a tanned skin does. That
    // ordering is what makes fur the coat for a wet cold and wool
    // the coat for a dry one.
    assert!(
        wool.shed_rain < fur.shed_rain && fur.shed_rain < leather.shed_rain,
        "fur must shed better than wool and worse than leather"
    );
    // Stiffness: a raw pelt is the bulkiest thing anybody wears
    // before metal.
    assert!(fur.bulk > leather.bulk && fur.bulk > wool.bulk);
    // ...and weight, which is the cost the water will collect. See
    // `load::buoyancy` -- a fur cloak is most of what sinks a
    // swimmer who forgot to take it off.
    let heavy = |b| crate::blocks::definition(b).weight;
    assert!(
        heavy(BLOCK_FUR_CLOAK) > heavy(BLOCK_LEATHER_TUNIC) * 2.0,
        "an untanned skin has to weigh what an untanned skin weighs"
    );
}

/// The three full sets, for the comparisons the materials exist to
/// make.
fn full_leather() -> Worn {
    set([
        Some(BLOCK_LEATHER_CAP),
        Some(BLOCK_LEATHER_TUNIC),
        Some(BLOCK_LEATHER_LEGGINGS),
        Some(BLOCK_LEATHER_BOOTS),
    ])
}

fn full_wool() -> Worn {
    set([
        Some(BLOCK_WOOL_CAP),
        Some(BLOCK_WOOL_TUNIC),
        Some(BLOCK_WOOL_LEGGINGS),
        Some(BLOCK_WOOL_BOOTS),
    ])
}

fn full_iron() -> Worn {
    set([
        Some(BLOCK_IRON_HELM),
        Some(BLOCK_IRON_CUIRASS),
        Some(BLOCK_IRON_GREAVES),
        Some(BLOCK_IRON_BOOTS),
    ])
}

fn full_cloth() -> Worn {
    set([
        Some(BLOCK_CLOTH_CAP),
        Some(BLOCK_CLOTH_TUNIC),
        Some(BLOCK_CLOTH_TROUSERS),
        Some(BLOCK_CLOTH_WRAPS),
    ])
}

#[test]
fn a_tarred_coat_sheds_the_rain_nearly_as_metal_does_and_reeks_where_leather_does_not() {
    let tarred = garment(BLOCK_TARRED_TUNIC).expect("a garment");
    let leather = garment(BLOCK_LEATHER_TUNIC).expect("a garment");
    let bronze = garment(BLOCK_BRONZE_CUIRASS).expect("a garment");
    assert!(tarred.shed_rain > leather.shed_rain + 0.3);
    assert!(tarred.shed_rain >= bronze.shed_rain - 0.05, "the tar kept out less rain than bronze");
    assert!(tarred.insulation <= leather.insulation, "the tar made the hide warmer");
    assert!(reek(BLOCK_TARRED_TUNIC) > 1.0 && reek(BLOCK_LEATHER_TUNIC) == 1.0);
}

#[test]
fn snowshoes_cost_every_step_off_the_snow_and_hold_in_almost_nothing() {
    let shoes = garment(BLOCK_SNOWSHOES).expect("a garment");
    let boots = garment(BLOCK_LEATHER_BOOTS).expect("a garment");
    assert_eq!(shoes.slot, Slot::Feet);
    assert!(shoes.bulk > boots.bulk, "snowshoes were as easy as boots on bare ground");
    assert!(shoes.insulation < boots.insulation / 3.0, "a lattice of cord kept feet warm");
    // ...and on snow, and only on snow, the stride comes back.
    use crate::types::{surface_drag, surface_drag_shod, BLOCK_GRASS, BLOCK_SNOW};
    assert!(surface_drag_shod(BLOCK_SNOW, true) > surface_drag(BLOCK_SNOW) * 1.5);
    assert_eq!(surface_drag_shod(BLOCK_GRASS, true), surface_drag(BLOCK_GRASS));
    assert_eq!(surface_drag_shod(BLOCK_SNOW, false), surface_drag(BLOCK_SNOW));
}

#[test]
fn cloth_is_cooler_than_bare_skin_in_the_heat_and_wool_is_hotter() {
    // **The reason cloth exists, as three temperatures.** Noon in hot
    // country: a body in a fleece heads for somewhere hotter than the
    // air, a bare one for the air itself, and one in a cotton shirt
    // and a hat for a few degrees under it. If cloth ever comes out
    // level with bare skin, the answer to the savanna is to undress
    // again and there was never a reason to grow any.
    use crate::body::{felt_ambient_shaded, COMFORT_HIGH};
    let noon = 42.0;
    let felt = |w: Worn| felt_ambient_shaded(noon, w.insulation, w.shade, 0.0);
    let bare = felt(Worn::default());
    let cloth = felt(full_cloth());
    let wool = felt(full_wool());
    assert!(
        cloth < bare - 3.0,
        "a full cloth set heads for {cloth:.1} against bare skin's {bare:.1}"
    );
    assert!(wool > bare, "wool heads for {wool:.1} in the heat, no hotter than bare skin");

    // ...and a thin coat in the cold rather than a refrigerator: better
    // than nothing on a cold night, and much worse than leather.
    let night = 5.0;
    let cold = |w: Worn| felt_ambient_shaded(night, w.insulation, w.shade, 0.0);
    assert!(cold(full_cloth()) >= cold(Worn::default()), "a shirt made a cold night colder");
    assert!(cold(full_cloth()) < cold(full_leather()), "cloth is as warm as leather");

    // Shade takes the edge off hot air; it never pulls a body down
    // through the comfortable band, where nothing is meant to happen.
    let just_hot = COMFORT_HIGH + 0.5;
    assert!(felt_ambient_shaded(just_hot, 0.0, full_cloth().shade, 0.0) >= COMFORT_HIGH);

    // ...and nothing but cloth casts any.
    for &(id, name) in ALL_BLOCK_IDS {
        let Some(g) = garment(id) else { continue };
        let cloth = matches!(
            id,
            BLOCK_CLOTH_CAP | BLOCK_CLOTH_TUNIC | BLOCK_CLOTH_TROUSERS | BLOCK_CLOTH_WRAPS
        );
        assert_eq!(g.shade > 0.0, cloth, "{name}: shade is cloth's and only cloth's");
    }
}

#[test]
fn cloth_is_no_armour_fills_every_slot_and_weighs_less_than_wool() {
    // The other side of the trade. A shirt that turned a blow would
    // make leather pointless; a set with a hole in it could not dress
    // anybody; and a cool set that weighed more than a fleece would be
    // a set nobody carried south for the afternoon.
    let worn = full_cloth();
    assert_eq!(worn.protection, 0.0);
    assert_eq!(worn.bulk, 0.0);
    assert_eq!(worn.pieces, GARMENT_SLOTS as u8);
    assert!(
        worn.insulation < full_leather().insulation * 0.5,
        "cloth insulates {:.1}, which is most of leather's {:.1}",
        worn.insulation,
        full_leather().insulation
    );
    assert!(worn.shed_rain < full_leather().shed_rain, "cloth sheds rain like a tanned hide");
    let weight = |b| crate::blocks::definition(b).weight;
    for (cloth, wool, slot) in [
        (BLOCK_CLOTH_CAP, BLOCK_WOOL_CAP, Slot::Head),
        (BLOCK_CLOTH_TUNIC, BLOCK_WOOL_TUNIC, Slot::Chest),
        (BLOCK_CLOTH_TROUSERS, BLOCK_WOOL_LEGGINGS, Slot::Legs),
        (BLOCK_CLOTH_WRAPS, BLOCK_WOOL_BOOTS, Slot::Feet),
    ] {
        assert_eq!(slot_of(cloth), Some(slot));
        assert!(
            weight(cloth) < weight(wool),
            "{} weighs no less than {}",
            block_name(cloth),
            block_name(wool)
        );
    }
}

#[test]
fn wool_is_the_warmest_thing_there_is() {
    // The reason the material exists. If a full wool set is not
    // clearly warmer than leather then there is no argument for
    // shearing a sheep, and the far north stays behind the metal
    // chain -- which is exactly the gate wool was added to open.
    let wool = full_wool().insulation;
    let leather = full_leather().insulation;
    let iron = full_iron().insulation;
    assert!(
        wool > leather * 1.3,
        "wool insulates {wool:.1} against leather's {leather:.1}, which is not a reason to bother",
    );
    assert!(iron < leather, "metal should be the worst coat, not the best");
}

#[test]
fn wool_is_no_armour_at_all() {
    // The other half of the trade, and it has to be *zero* rather
    // than merely low: a jumper that turned a blow would make
    // leather pointless, because leather's whole case is that it is
    // the compromise.
    assert_eq!(full_wool().protection, 0.0);
    assert!(full_leather().protection > 0.0);
}

#[test]
fn wool_is_ruined_by_rain_and_leather_is_not() {
    // What makes the choice a decision rather than an upgrade. Wet
    // clothing stops insulating (see `crate::body`), so the warmest
    // set in the game is the one that cannot be worn in the
    // weather -- and a player crossing the north in it needs a plan
    // for when the sky changes.
    let wool = full_wool().shed_rain;
    let leather = full_leather().shed_rain;
    assert!(
        wool < leather * 0.5,
        "wool sheds {wool:.2} against leather's {leather:.2}; it is supposed to soak",
    );
}

#[test]
fn every_slot_can_be_filled_with_wool() {
    // Four garments and four *garment* slots -- `GARMENT_SLOTS`, not
    // `SLOTS`, since the back was added: a rucksack is worn and is
    // not clothing, so a fully dressed player is four pieces and the
    // fifth slot has nothing to do with dressing. A set with a hole
    // in it would be a material that cannot actually dress anybody,
    // and the heat shares would silently under-count.
    assert_eq!(full_wool().pieces, GARMENT_SLOTS as u8);
    for (block, slot) in [
        (BLOCK_WOOL_CAP, Slot::Head),
        (BLOCK_WOOL_TUNIC, Slot::Chest),
        (BLOCK_WOOL_LEGGINGS, Slot::Legs),
        (BLOCK_WOOL_BOOTS, Slot::Feet),
    ] {
        assert_eq!(slot_of(block), Some(slot));
    }
}

#[test]
fn the_shares_are_a_whole_body() {
    // Both distributions have to sum to one, or `absorbed` and the
    // heat balance stop meaning what their documentation says: a
    // full set of one material would stop more (or less) than that
    // material's own protection figure, and nobody comparing two
    // rows would be comparing anything.
    let hits: f32 = ALL_SLOTS.iter().map(|s| s.hit_share()).sum();
    let heat: f32 = ALL_SLOTS.iter().map(|s| s.heat_share()).sum();
    assert!((hits - 1.0).abs() < 1e-5, "hit shares sum to {hits}");
    assert!((heat - 1.0).abs() < 1e-5, "heat shares sum to {heat}");
}

#[test]
fn every_garment_lands_in_its_own_slot() {
    // The rule the server leans on: a request to wear something
    // names a block and nothing else, and the slot is a fact about
    // the block. Two garments claiming one slot would be fine; a
    // garment claiming none would be an item that can be equipped
    // into nowhere.
    for &(id, name) in ALL_BLOCK_IDS {
        let Some(g) = garment(id) else { continue };
        assert_eq!(
            slot_of(id),
            Some(g.slot),
            "{name} disagrees with itself about where it goes"
        );
    }
    // ...and every slot has at least one thing that fills it, or the
    // slot is decoration.
    for slot in ALL_SLOTS {
        assert!(
            ALL_BLOCK_IDS
                .iter()
                .any(|&(id, _)| slot_of(id) == Some(slot)),
            "nothing fits the {} slot",
            slot.name()
        );
    }
}

#[test]
fn a_full_set_stops_its_own_protection_figure() {
    // The property that makes the numbers on a row readable: wear
    // four pieces of one material and the set stops exactly what
    // those rows say, weighted by nothing the reader has to work
    // out.
    let iron = set([
        Some(BLOCK_IRON_HELM),
        Some(BLOCK_IRON_CUIRASS),
        Some(BLOCK_IRON_GREAVES),
        Some(BLOCK_IRON_BOOTS),
    ]);
    let expected: f32 = ALL_SLOTS
        .iter()
        .zip([
            BLOCK_IRON_HELM,
            BLOCK_IRON_CUIRASS,
            BLOCK_IRON_GREAVES,
            BLOCK_IRON_BOOTS,
        ])
        .map(|(slot, block)| garment(block).unwrap().protection * slot.hit_share())
        .sum();
    assert!((iron.protection - expected).abs() < 1e-4);
    assert_eq!(iron.pieces, 4);
}

#[test]
fn armour_never_makes_anyone_invulnerable() {
    let iron = set([
        Some(BLOCK_IRON_HELM),
        Some(BLOCK_IRON_CUIRASS),
        Some(BLOCK_IRON_GREAVES),
        Some(BLOCK_IRON_BOOTS),
    ]);
    // A punch, and a boar's charge. Both get through, and both get
    // through by less than they would have.
    for blow in [1.0f32, 4.0, 9.0, 40.0] {
        let through = iron.through(blow);
        assert!(through > 0.0, "a blow of {blow} was stopped entirely");
        assert!(through < blow, "a blow of {blow} was not reduced at all");
        assert!(
            through >= blow * MIN_DAMAGE_THROUGH - 1e-5,
            "less than the floor got through"
        );
    }
}

#[test]
fn more_of_a_set_is_always_better_than_less_of_it() {
    // Not a balance claim -- a monotonicity one. Adding a piece must
    // never make a player easier to hurt, or the equipment screen is
    // a puzzle rather than a decision.
    let none = set([None, None, None, None]);
    let helm = set([Some(BLOCK_BRONZE_HELM), None, None, None]);
    let two = set([Some(BLOCK_BRONZE_HELM), Some(BLOCK_BRONZE_CUIRASS), None, None]);
    assert!(none.protection < helm.protection);
    assert!(helm.protection < two.protection);
    assert!(none.through(6.0) > helm.through(6.0));
    assert!(helm.through(6.0) > two.through(6.0));
}

#[test]
fn the_best_armour_is_the_worst_coat() {
    // The trade the whole design turns on, stated as a test so a
    // later balance pass cannot quietly abolish it: iron protects
    // most and keeps the least heat in. A world where the strongest
    // armour was also the warmest clothing would have no reason for
    // leather to exist past the first hour.
    let leather = set([
        Some(BLOCK_LEATHER_CAP),
        Some(BLOCK_LEATHER_TUNIC),
        Some(BLOCK_LEATHER_LEGGINGS),
        Some(BLOCK_LEATHER_BOOTS),
    ]);
    let iron = set([
        Some(BLOCK_IRON_HELM),
        Some(BLOCK_IRON_CUIRASS),
        Some(BLOCK_IRON_GREAVES),
        Some(BLOCK_IRON_BOOTS),
    ]);
    assert!(iron.protection > leather.protection);
    assert!(leather.insulation > iron.insulation);
    assert!(leather.mobility() > iron.mobility());
    // ...and metal keeps the rain off better, which is the one thing
    // it is unambiguously good at.
    assert!(iron.shed_rain > leather.shed_rain);
}

#[test]
fn nothing_can_be_slowed_to_a_standstill() {
    // Bulk is clamped, so no combination of garments -- including
    // ones a future patch adds -- can produce a player who cannot
    // move. A speed of zero is not a cost, it is a soft lock.
    let absurd = Worn {
        bulk: 10.0,
        ..Worn::default()
    };
    assert!(absurd.mobility() >= MIN_MOBILITY);
    assert!(absurd.mobility() <= 1.0);
}

#[test]
fn a_worn_set_of_nothing_costs_nothing() {
    let bare = Worn::default();
    assert_eq!(bare.mobility(), 1.0);
    assert_eq!(bare.through(7.0), 7.0);
    assert_eq!(bare.pieces, 0);
}
