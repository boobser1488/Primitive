use super::*;

/// **A body is not a carcass, and bones are not a body.**
///
/// Both halves have teeth. A corpse that answered `is_carcass` would
/// be butchered by a knife into meat and hide, which is a different
/// game; and `BLOCK_REMAINS` inside `rots_where_it_lies` would rot a
/// second time into air, taking everything filed against that cell
/// with it.
#[test]
fn a_body_rots_where_it_lies_and_what_is_left_of_it_does_not() {
    assert!(!is_carcass(BLOCK_CORPSE), "a body can be butchered");
    assert!(crate::animals::Species::of_carcass(BLOCK_CORPSE).is_none());
    assert!(rots_where_it_lies(BLOCK_CORPSE), "a body waits for ever");
    assert!(!rots_where_it_lies(BLOCK_REMAINS), "the bones rot a second time");
    // Every animal still rots on the same pass -- this is the one
    // question it asks, and a carcass falling out of it would be a
    // deer that keeps for ever again.
    assert!(rots_where_it_lies(crate::animals::carcass_at_stage(
        crate::animals::Species::Deer,
        0
    )));
    // Both states are somewhere a player's things can be, which is
    // what the map and the landmark list mean by "a body".
    assert!(is_corpse(BLOCK_CORPSE) && is_corpse(BLOCK_REMAINS));
    assert!(!is_corpse(BLOCK_BACKPACK), "the old bag reads as a body");
}

/// **A body is something to eat and its bones are not.**
///
/// What a hungry wolf with nothing to chase goes to. The first half
/// is the mechanic: a body lying in a wood is meat, and the animal
/// standing over it when the player gets back is the reason to hurry.
/// The second half is what keeps it from becoming furniture -- the
/// bones stand for as long as the world does, and a scavenger drawn
/// to them would post a guard on that cell for ever.
///
/// A bag is not food either: the worlds that still have one standing
/// hold cloth and iron, and a wolf sniffing at luggage is a wolf that
/// cannot tell a person from a rucksack.
#[test]
fn a_body_draws_scavengers_and_bones_and_bags_do_not() {
    assert!(draws_scavengers(BLOCK_CORPSE), "a body in a wood is not worth crossing to");
    assert!(!draws_scavengers(BLOCK_REMAINS), "a wolf crosses a meadow for a skeleton");
    assert!(!draws_scavengers(BLOCK_BACKPACK), "a wolf eats a rucksack");
    assert!(draws_scavengers(crate::animals::carcass_at_stage(
        crate::animals::Species::Deer,
        0
    )));
}

/// **The bag is still a block, and it has to be.**
///
/// Nothing makes a new one (`server::leave_corpse` lays a corpse),
/// but worlds saved before this have bags standing in them with
/// somebody's iron inside. An id that stopped being defined is a cell
/// that loads as the missing-block placeholder with its contents
/// filed against a nothing.
#[test]
fn a_backpack_from_an_older_world_still_loads_and_still_opens() {
    assert!(crate::blocks::is_defined(BLOCK_BACKPACK));
    assert!(is_container(BLOCK_BACKPACK), "an old bag cannot be opened any more");
    assert!(is_breakable(BLOCK_BACKPACK), "an old bag cannot be got into");
    assert!(!is_placeable(BLOCK_BACKPACK), "a bag can be stamped into the world");
    // ...and neither of the new two is placeable either, for the
    // same reason: a player who could put a body down could stamp
    // fake graves across a world.
    assert!(!is_placeable(BLOCK_CORPSE) && !is_placeable(BLOCK_REMAINS));
    assert!(is_container(BLOCK_CORPSE) && is_container(BLOCK_REMAINS));
}

/// **What the ground takes is the soft half, and the list is the
/// decision.**
///
/// The first assertion is the guard that matters: it names every
/// garment in the game, so *adding* one fails this test and makes
/// somebody decide whether a body left in the rain still has it two
/// days later. Without it a new leather coat would quietly survive
/// the grave that a leather tunic does not, and nothing would say so.
#[test]
fn the_list_of_things_the_ground_takes_from_a_body_is_the_soft_half() {
    let worn: Vec<&str> = ALL_BLOCK_IDS
        .iter()
        .filter(|&&(id, _)| crate::equipment::is_wearable(id))
        .map(|&(_, name)| name)
        .collect();
    assert_eq!(
        worn,
        [
            "leather_cap",
            "leather_tunic",
            "leather_leggings",
            "leather_boots",
            "bronze_helm",
            "bronze_cuirass",
            "bronze_greaves",
            "bronze_boots",
            "iron_helm",
            "iron_cuirass",
            "iron_greaves",
            "iron_boots",
            "wool_cap",
            "wool_tunic",
            "wool_leggings",
            "wool_boots",
            "fur_hood",
            "fur_cloak",
            "cloth_cap",
            "cloth_tunic",
            "cloth_trousers",
            "cloth_wraps",
            // What came with the two layers: hay, wool, raw hide, cloth
            // and fur -- every one of them soft, and the ground's.
            "grass_cape",
            "wool_cloak",
            "leather_shoes",
            "quilted_jacket",
            "fur_mittens",
            // Worn and not a garment -- see `equipment::slot_of`.
            // It is in this list because the list is built from
            // `is_wearable`, which is the right question: anything
            // a player has *on* has to be decided about, whether or
            // not it keeps them warm.
            "rucksack",
            // The tarred coat outlasts the grave and the snowshoes do
            // not: see `rots_with_a_body`.
            "tarred_tunic",
            "snowshoes",
        ],
        "a garment was added or taken away: decide whether the ground takes it,\
         in `rots_with_a_body`, and then say so here"
    );
    for &(id, name) in ALL_BLOCK_IDS {
        if !crate::equipment::is_wearable(id) {
            continue;
        }
        // **The rucksack is decided above and skipped here.** The
        // rule below infers "soft" from `garment_tint`, and a
        // rucksack has no row there -- deliberately, because that
        // table is read by the systems that decide how warm and how
        // protected a player is, and a bag has nothing to say to
        // either (`equipment::slot_of`). Giving it a row to satisfy
        // an inference would also tint its item picture, which is
        // already drawn in leather.
        if block_kind(id) == BLOCK_RUCKSACK {
            assert!(rots_with_a_body(id), "a hide bag outlasts a hide tunic");
            continue;
        }
        // Skin, fleece and cloth go; metal stays. That is the whole
        // of the trade the mechanic offers -- hurry back for the
        // clothes, take the safe road and keep the harness.
        let metal = garment_tint(id) != Some([0.60, 0.40, 0.24]) // leather
            && garment_tint(id) != Some([0.92, 0.89, 0.82]) // wool
            && garment_tint(id) != Some([0.34, 0.28, 0.24]) // fur
            && garment_tint(id) != Some([0.78, 0.76, 0.68]) // cloth
            && block_kind(id) != BLOCK_SNOWSHOES // lacing, see `rots_with_a_body`
            // Tinted for their own material (`garment_tint`) and as soft as
            // any: raw hide, hay and quilted cloth.
            && !matches!(block_kind(id), BLOCK_LEATHER_SHOES | BLOCK_GRASS_CAPE | BLOCK_QUILTED_JACKET);
        assert_eq!(
            rots_with_a_body(id),
            !metal,
            "{name} is on the wrong side of the grave"
        );
    }

    // Food, at every stage of going off, including what it becomes.
    for &(id, name) in ALL_BLOCK_IDS {
        if crate::food::is_food(id) {
            assert!(rots_with_a_body(id), "{name} kept in a body for two days");
        }
    }
    assert!(rots_with_a_body(BLOCK_ROTTEN));
    assert!(rots_with_a_body(crate::food::with_rot_stage(BLOCK_RAW_MEAT, 3)));

    // ...and the things a week of work went into, which is the half
    // that is still there when the player arrives late.
    for keeps in [
        BLOCK_IRON_INGOT,
        BLOCK_IRON_PICKAXE,
        BLOCK_FLINT_KNIFE,
        BLOCK_BRONZE_AXE,
        BLOCK_STONE,
        BLOCK_BONE,
        BLOCK_JUG,
        BLOCK_PLANKS,
        // Wood is *not* soft, and that is deliberate: a log lies in
        // a forest for years, and a stone axe with a rotted handle
        // would be a rule nobody could predict by looking at it.
        BLOCK_LOG,
        BLOCK_STICK,
    ] {
        assert!(
            !rots_with_a_body(keeps),
            "{} rotted in a grave",
            block_name(keeps)
        );
    }

    // An id this has never heard of survives. Wrong in the player's
    // favour on purpose: the failure worth preventing is a patch
    // quietly deleting something valuable because nobody classified
    // it.
    assert!(!rots_with_a_body(60_000));
}

/// **A body on a lip or a slab is walked into and aimed at from its real
/// top**, the height it is drawn at (`rests_on_its_ground`): a quarter down
/// on a lip three quarters high, half on a slab, and on its own cell's floor
/// over a whole top.
#[test]
fn a_body_on_a_lip_or_a_slab_is_walked_into_and_aimed_at_on_it() {
    for body in [BLOCK_CORPSE, BLOCK_REMAINS] {
        for (ground, drop) in [(crate::dig::lowered(BLOCK_GRASS, 3), 0.25), (BLOCK_TILE_SLAB, 0.5), (BLOCK_DIRT, 0.0)] {
            let near = |_: i32, dy: i32, _: i32| if dy == -1 { ground } else { BLOCK_AIR };
            let mut lowest = f32::MAX;
            crate::geometry::for_each_block_box(body, 0, 11, 0, near, |min, _| lowest = lowest.min(min[1]));
            let (aimed, _) = crate::geometry::block_box_for_aim_near(body, 0, 11, 0, false, near).expect("no aim");
            let top = 11.0 - drop;
            let what = format!("{} on {}", block_name(body), block_name(ground));
            assert!((lowest - top).abs() < 1e-5, "{what} is walked into from {lowest}, its ground's top is {top}");
            assert!((aimed[1] - top).abs() < 1e-5, "{what} is aimed at from {}, its ground's top is {top}", aimed[1]);
        }
    }
}
