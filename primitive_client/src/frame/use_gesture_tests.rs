use super::{swallow_expected, use_gesture, UseGesture};
use primitive_shared::types::{
    BLOCK_BREAD, BLOCK_CHEST, BLOCK_COBBLESTONE, BLOCK_FLINT, BLOCK_KILN, BLOCK_STONE,
};

/// Food in your hand is eaten by using it.
///
/// **What the player asked for, in as many words**: "сделай
/// возможность есть взяв в руку, а не через HUD". Eating hung on a
/// key and, on a phone, on resting a finger on a hotbar slot -- a
/// gesture on the interface for something the hand does. The hand
/// was already making the right gesture and it did nothing at all,
/// because food is not a block and placing a loaf is not a thing.
#[test]
fn using_bread_that_is_in_your_hand_eats_it_instead_of_doing_nothing() {
    assert_eq!(use_gesture(None, Some(BLOCK_BREAD)), UseGesture::Eat);
    // ...and aiming at ordinary ground changes nothing: what is
    // eaten is what is held, not what is looked at.
    assert_eq!(
        use_gesture(Some(BLOCK_STONE), Some(BLOCK_BREAD)),
        UseGesture::Eat,
    );
}

/// A chest opens even when you are carrying your dinner.
///
/// **The collision this order exists to settle.** If food took the
/// gesture first, the only way to open a chest while holding bread
/// would be to put the bread down -- and it would land on the
/// ground in front of the chest, which is the exact argument the
/// container branch was written with in the first place. A player
/// who walks to a chest holding dinner meant the chest.
#[test]
fn using_a_chest_with_food_in_hand_opens_the_chest() {
    assert_eq!(
        use_gesture(Some(BLOCK_CHEST), Some(BLOCK_BREAD)),
        UseGesture::Open,
    );
}

/// A rack clicked with kelp in hand opens its screen, for the chest's
/// reason: kelp is food, and a frond eaten at the rack it was carried to
/// is a rack nobody can load without emptying their hands first. Asked
/// of a cell of the rack of two by two with goods already hanging on it,
/// because a loaded rack is a different id from a bare one.
#[test]
fn a_rack_clicked_with_kelp_in_hand_opens_rather_than_eating_the_kelp() {
    use primitive_shared::types::{rack_cells, with_rack_goods, Facing, BLOCK_KELP_FROND};
    for (_, cell) in rack_cells((0, 64, 0), Facing::North) {
        let loaded = with_rack_goods(cell, 0b11);
        assert_eq!(use_gesture(Some(cell), Some(BLOCK_KELP_FROND)), UseGesture::Open);
        assert_eq!(use_gesture(Some(loaded), Some(BLOCK_KELP_FROND)), UseGesture::Open);
    }
}

/// Striking flint on a kiln still lights it rather than opening it.
///
/// The one exception a hearth carries, and it survived the rewrite:
/// a hearth is a container, so a use opens it -- but the striker in
/// hand means the gesture is about the fire and not about what is
/// inside.
#[test]
fn striking_flint_on_a_kiln_is_still_about_the_fire() {
    assert_eq!(
        use_gesture(Some(BLOCK_KILN), Some(BLOCK_FLINT)),
        UseGesture::Hearth,
    );
    assert_eq!(
        use_gesture(Some(BLOCK_KILN), Some(BLOCK_BREAD)),
        UseGesture::Open,
    );
}

/// The clicks that work a thing where it stands, and never put anything
/// down: see `tends`.
#[test]
fn a_knife_at_a_trunk_ash_at_a_furrow_and_resin_at_a_torch_are_not_placements() {
    use primitive_shared::types::{
        oriented, Axis, BLOCK_ASH, BLOCK_FARMLAND, BLOCK_FLINT_KNIFE, BLOCK_LOG, BLOCK_RESIN, BLOCK_STANDING_TORCH,
        BLOCK_STANDING_TORCH_LIT, BLOCK_STANDING_TORCH_OUT, BLOCK_TORCH,
    };
    assert_eq!(use_gesture(Some(BLOCK_LOG), Some(BLOCK_FLINT_KNIFE)), UseGesture::Tend);
    assert_ne!(use_gesture(Some(oriented(BLOCK_LOG, Axis::X)), Some(BLOCK_FLINT_KNIFE)), UseGesture::Tend, "deadfall is scored for resin");
    assert_eq!(use_gesture(Some(BLOCK_FARMLAND), Some(BLOCK_ASH)), UseGesture::Tend);
    assert_eq!(use_gesture(Some(BLOCK_STONE), Some(BLOCK_ASH)), UseGesture::Place, "ash can no longer be laid");
    for torch in [BLOCK_STANDING_TORCH, BLOCK_STANDING_TORCH_OUT] {
        assert_eq!(use_gesture(Some(torch), Some(BLOCK_RESIN)), UseGesture::Tend);
    }
    // A torch at a standing torch alight is lit from it, as at any fire.
    assert_eq!(use_gesture(Some(BLOCK_STANDING_TORCH_LIT), Some(BLOCK_TORCH)), UseGesture::Hearth);
}

/// **A hoe at turf and a peg at a board are worked where they are
/// aimed**: a right click with either was a placement, which an item
/// cannot be, and so nothing at all.
#[test]
fn a_hoe_at_turf_and_a_peg_at_a_board_are_used_on_the_block_and_not_placed() {
    use primitive_shared::types::{BLOCK_COPPER_HOE, BLOCK_DIRT, BLOCK_GRASS, BLOCK_HOE, BLOCK_PEG, BLOCK_PLANKS};
    for hoe in [BLOCK_HOE, BLOCK_COPPER_HOE] {
        assert_eq!(use_gesture(Some(BLOCK_GRASS), Some(hoe)), UseGesture::Tend);
        assert_eq!(use_gesture(Some(BLOCK_DIRT), Some(hoe)), UseGesture::Tend);
        assert_ne!(use_gesture(Some(BLOCK_STONE), Some(hoe)), UseGesture::Tend, "a hoe tills no stone");
    }
    assert_eq!(use_gesture(Some(BLOCK_PLANKS), Some(BLOCK_PEG)), UseGesture::Tend);
    assert_ne!(use_gesture(Some(BLOCK_GRASS), Some(BLOCK_PEG)), UseGesture::Tend, "a peg fastens no turf");
}

/// An unlit torch at a burning fire lights, rather than opening the
/// fire's screen -- and at a cold one it opens it, because there is no
/// flame to take.
#[test]
fn a_torch_held_to_a_burning_fire_is_lit_rather_than_opening_it() {
    use primitive_shared::types::{
        BLOCK_BURNING_LOG, BLOCK_BURNING_PLANKS, BLOCK_CAMPFIRE, BLOCK_CAMPFIRE_LIT, BLOCK_FIREPIT_LIT,
        BLOCK_KILN_LIT, BLOCK_LOG_PILE_LIT, BLOCK_PIT_KILN_LIT, BLOCK_STANDING_TORCH_LIT, BLOCK_TORCH,
    };
    for fire in [
        BLOCK_CAMPFIRE_LIT,
        BLOCK_FIREPIT_LIT,
        BLOCK_KILN_LIT,
        BLOCK_PIT_KILN_LIT,
        BLOCK_LOG_PILE_LIT,
        BLOCK_BURNING_LOG,
        BLOCK_BURNING_PLANKS,
        BLOCK_STANDING_TORCH_LIT,
    ] {
        assert_eq!(use_gesture(Some(fire), Some(BLOCK_TORCH)), UseGesture::Hearth, "fire {fire}");
    }
    assert_eq!(use_gesture(Some(BLOCK_CAMPFIRE), Some(BLOCK_TORCH)), UseGesture::Open);
}

/// A log, fibre, flint or an empty hand at a pit kiln or a log pile goes
/// *into* it, and never builds on top of it.
///
/// Without this a log in hand at a kiln with seven logs on it was a
/// placement: a log block laid over the pit, which smothers the kiln it
/// was carried there to finish.
#[test]
fn a_log_at_a_pit_kiln_goes_into_the_kiln_rather_than_onto_it() {
    use primitive_shared::pit::{log_pile, Stage};
    use primitive_shared::types::{BLOCK_FIBER, BLOCK_LOG};
    for block in [Stage::Fibre(8).block(), Stage::Logs(7).block(), Stage::Burning.block(), log_pile(3)] {
        for held in [Some(BLOCK_LOG), Some(BLOCK_FIBER), Some(BLOCK_FLINT), Some(BLOCK_BREAD), None] {
            assert_eq!(use_gesture(Some(block), held), UseGesture::Pit, "block {block} with {held:?}");
        }
    }
}

/// A knife at a carcass is a cut, and not a placement that does
/// nothing.
///
/// **The bug this order prevents**: a knife is not placeable, so
/// before the carcass had a claim of its own, right-clicking one
/// with a knife in hand fell through to `Place` and did nothing --
/// the server never heard about it. The bare hand is sent too, so
/// the server can say why nothing came off.
#[test]
fn a_knife_at_a_carcass_is_a_cut_and_not_a_placement() {
    use primitive_shared::animals::carcass_at_stage;
    use primitive_shared::animals::Species;
    use primitive_shared::types::{BLOCK_CARCASS_DEER, BLOCK_FLINT_KNIFE};
    assert_eq!(
        use_gesture(Some(BLOCK_CARCASS_DEER), Some(BLOCK_FLINT_KNIFE)),
        UseGesture::Butcher,
    );
    assert_eq!(use_gesture(Some(BLOCK_CARCASS_DEER), None), UseGesture::Butcher);
    // Half-butchered is still a carcass: the stage lives in the
    // variant bits and the claim has to look past them.
    assert_eq!(
        use_gesture(Some(carcass_at_stage(Species::Deer, 2)), Some(BLOCK_FLINT_KNIFE)),
        UseGesture::Butcher,
    );
    // ...and a player at a dead deer holding lunch meant the deer.
    assert_eq!(
        use_gesture(Some(BLOCK_CARCASS_DEER), Some(BLOCK_BREAD)),
        UseGesture::Butcher,
    );
}

/// A right click on apples picks them, whatever is in the hand, and a
/// right click on the leaves round them does not.
///
/// **What the player asked for**: picking "через пкм … без ломания".
/// Before this, a right click on a fruiting leaf with a stone in hand
/// put the stone on the tree, and with bread in hand ate the bread --
/// the apple could only be had by breaking the leaf.
#[test]
fn a_right_click_on_apples_picks_them_whatever_is_in_the_hand() {
    use primitive_shared::types::{
        BLOCK_APPLE_LEAVES, BLOCK_APPLE_LEAVES_FRUIT, BLOCK_APPLE_LEAVES_PICKED,
    };
    for held in [None, Some(BLOCK_BREAD), Some(BLOCK_COBBLESTONE), Some(BLOCK_FLINT)] {
        assert_eq!(
            use_gesture(Some(BLOCK_APPLE_LEAVES_FRUIT), held),
            UseGesture::Pick,
            "apples with {held:?} in hand were not picked"
        );
    }
    // The leaves themselves -- bare, or picked and filling -- are
    // something to build against, as they always were.
    for leaves in [BLOCK_APPLE_LEAVES, BLOCK_APPLE_LEAVES_PICKED] {
        assert_eq!(use_gesture(Some(leaves), Some(BLOCK_COBBLESTONE)), UseGesture::Place);
        assert_eq!(use_gesture(Some(leaves), Some(BLOCK_BREAD)), UseGesture::Eat);
    }
}

/// Everything that is not one of the four still goes in the world.
#[test]
fn using_a_block_that_is_not_food_still_places_it() {
    assert_eq!(
        use_gesture(Some(BLOCK_STONE), Some(BLOCK_COBBLESTONE)),
        UseGesture::Place,
    );
    assert_eq!(use_gesture(None, None), UseGesture::Place);
}

#[test]
fn a_right_click_at_either_half_of_a_door_swings_it_whatever_is_in_hand_and_swings_both_halves_here() {
    // The gesture first: open or shut, top or bottom, a hand full of
    // boards or of nothing -- a door is swung, never built against.
    use primitive_shared::types::{
        door_partner, door_swung, faced, ChunkPos, Facing, BLOCK_COBBLESTONE, BLOCK_DOOR, BLOCK_PLANKS,
    };
    let lower = faced(BLOCK_DOOR, Facing::South);
    let (_, top) = door_partner((0, 0, 0), lower).unwrap();
    for block in [lower, top, door_swung(lower), door_swung(top)] {
        for held in [None, Some(BLOCK_COBBLESTONE), Some(BLOCK_PLANKS), Some(BLOCK_DOOR)] {
            assert_eq!(use_gesture(Some(block), held), UseGesture::Swing, "{block} with {held:?}");
        }
    }
    // ...and the prediction is the server's two cells: the half clicked
    // and its partner, and not a stranger's half over it.
    let mut chunks = crate::logic::chunk_manager::ChunkManager::new(4);
    let mut blocks = vec![primitive_shared::types::BLOCK_AIR; primitive_shared::types::CHUNK_VOLUME];
    let at = (3, 40, 3);
    blocks[primitive_shared::types::Chunk::index(3, 40, 3)] = lower;
    blocks[primitive_shared::types::Chunk::index(3, 41, 3)] = top;
    chunks.insert(primitive_shared::types::Chunk { pos: ChunkPos::new(0, 0), blocks });
    let swung = crate::door_swing(&chunks, (at.0, at.1 + 1, at.2), top);
    let cells: Vec<_> = swung.iter().map(|c| ((c.global_x, c.global_y, c.global_z), c.block_id)).collect();
    assert_eq!(cells, vec![((3, 41, 3), door_swung(top)), (at, door_swung(lower))]);
    chunks.apply_block_update(3, 41, 3, door_swung(top));
    assert_eq!(crate::door_swing(&chunks, at, lower).len(), 1, "a stranger's half was swung with the door");
}

#[test]
fn a_right_click_on_a_bed_or_a_stool_rests_whatever_is_in_hand() {
    // **The bug this exists for**: nobody could sleep. The server has
    // answered a use on a bed since beds existed, and the client never
    // sent one -- an empty hand at a bed placed nothing, and a block in
    // hand was built onto the bed. Either half of a bed, any way round.
    use primitive_shared::types::{
        bed_half, Facing, BLOCK_BREAD, BLOCK_COBBLESTONE, BLOCK_STOOL, BLOCK_STRAW_BED, BLOCK_TABLE,
    };
    for block in [
        bed_half(Facing::East, false),
        bed_half(Facing::West, true),
        BLOCK_STRAW_BED,
        BLOCK_STOOL,
        // ...and a chair, any way round: a seat added to the server and
        // not here is a chair a right click builds on.
        primitive_shared::types::faced(primitive_shared::types::BLOCK_CHAIR, Facing::North),
        primitive_shared::types::faced(primitive_shared::types::BLOCK_CHAIR, Facing::West),
    ] {
        for held in [None, Some(BLOCK_COBBLESTONE), Some(BLOCK_BREAD)] {
            assert_eq!(use_gesture(Some(block), held), UseGesture::Rest, "{block} with {held:?}");
        }
    }
    // A table rests nobody, so it is built against like any block.
    assert_eq!(use_gesture(Some(BLOCK_TABLE), Some(BLOCK_COBBLESTONE)), UseGesture::Place);
}

/// **A click at a river has to reach the server, and for two
/// versions it did not.**
///
/// The drinking rules -- a mouthful from fresh water, sickness from
/// stale, thirst from salt, a jug filled and carrying the answer
/// away -- were all written, tested and unreachable: the ray was
/// taught to see water and this table was not, so the gesture came
/// out `Place` and a thirsty player clicking at a lake got silence.
///
/// The narrowness is the other half. Water wins only for an empty
/// hand or an empty vessel; a player holding stone at a lake edge is
/// building, and the placement ray goes through water to the bed as
/// it always did.
#[test]
fn a_click_at_water_drinks_or_fills_but_never_stops_a_player_building() {
    use primitive_shared::types::{BLOCK_JUG, BLOCK_STONE, BLOCK_WATER};
    assert_eq!(use_gesture(Some(BLOCK_WATER), None), UseGesture::Water);
    assert_eq!(
        use_gesture(Some(BLOCK_WATER), Some(BLOCK_JUG)),
        UseGesture::Water,
        "a jug at a river is the whole point of carrying one"
    );
    assert_eq!(
        use_gesture(Some(BLOCK_WATER), Some(BLOCK_STONE)),
        UseGesture::Place,
        "a lake is not a reason to refuse a block"
    );
    assert_eq!(
        use_gesture(Some(BLOCK_WATER), Some(primitive_shared::types::BLOCK_BREAD)),
        UseGesture::Eat,
        "bread is not a vessel, and standing at a lake does not stop you eating it"
    );
}

#[test]
fn a_jug_at_a_barrel_pours_or_dips_and_anything_else_builds_against_it() {
    use primitive_shared::types::{
        barrel_of, BLOCK_BARREL, BLOCK_JUG, BLOCK_JUG_WATER, BLOCK_STONE,
    };
    let half_full = barrel_of(primitive_shared::body::Water::Fresh, 3);
    for barrel in [BLOCK_BARREL, half_full] {
        assert_eq!(
            use_gesture(Some(barrel), Some(BLOCK_JUG)),
            UseGesture::Water,
            "an empty jug at a barrel was set down on it instead of dipped"
        );
        assert_eq!(
            use_gesture(Some(barrel), Some(BLOCK_JUG_WATER)),
            UseGesture::Water,
            "a full jug at a barrel was not poured"
        );
        assert_eq!(use_gesture(Some(barrel), Some(BLOCK_STONE)), UseGesture::Place);
        // **An empty hand drinks.** This line used to assert `Place`,
        // on the reading that barrel water is reached with a jug the
        // way it is carried -- which left the barrel the one water a
        // thirsty player could not drink from with a bare hand while
        // the pond beside it let them. Whether there is anything to
        // drink is the server's answer (`use_barrel`), so an empty
        // barrel is sent too and answered in words.
        assert_eq!(
            use_gesture(Some(barrel), None),
            UseGesture::Water,
            "a bare hand at a barrel built against it instead of drinking"
        );
    }
}

#[test]
fn a_jug_at_a_barrel_of_grain_is_a_pour_or_a_scoop_and_a_bare_hand_there_swallows_nothing() {
    // The client cannot see what is in the jug -- that is in the stack's
    // `damage`, and `held` is an id -- so a jug of seed and an empty jug
    // make the same claim at a barrel and the server decides which it
    // is (`use_barrel`). What the client must not do is play a swallow
    // at a heap of grain.
    use primitive_shared::types::{barrel_of_goods, BLOCK_JUG, BLOCK_SEEDS};
    let seed = barrel_of_goods(BLOCK_SEEDS, 4).unwrap();
    assert_eq!(use_gesture(Some(seed), Some(BLOCK_JUG)), UseGesture::Water, "a jug at a barrel of seed was set down on it");
    assert!(!swallow_expected(Some(seed), None, 0.0), "a thirsty hand at a barrel of seed was heard drinking");
}

#[test]
fn a_thing_set_down_is_taken_back_whatever_is_in_the_hand() {
    // Its store would make it a chest to open (`is_container`), and a
    // knife in the hand would be eaten or scored into it; the plain click
    // takes it back, and only the modifier sets another down.
    use primitive_shared::types::{faced, Facing, BLOCK_BREAD, BLOCK_COPPER_KNIFE, BLOCK_SET_DOWN};
    let lying = faced(BLOCK_SET_DOWN, Facing::West);
    for held in [None, Some(BLOCK_BREAD), Some(BLOCK_COPPER_KNIFE)] {
        assert_eq!(use_gesture(Some(lying), held), UseGesture::Pick, "with {held:?} in hand");
    }
}

#[test]
fn a_jug_in_the_hand_opens_unless_a_block_wants_it_first() {
    use primitive_shared::types::{
        BLOCK_BARREL, BLOCK_CHEST, BLOCK_JUG, BLOCK_JUG_WATER, BLOCK_STONE, BLOCK_WATER,
    };
    assert_eq!(use_gesture(None, Some(BLOCK_JUG)), UseGesture::OpenVessel);
    assert_eq!(
        use_gesture(Some(BLOCK_STONE), Some(BLOCK_JUG)),
        UseGesture::OpenVessel,
        "a jug aimed at the floor was set down rather than opened -- setting down is \
         the modifier's now"
    );
    // What the jug was carried to a block *for* wins over opening it.
    assert_eq!(use_gesture(Some(BLOCK_WATER), Some(BLOCK_JUG)), UseGesture::Water);
    assert_eq!(use_gesture(Some(BLOCK_BARREL), Some(BLOCK_JUG)), UseGesture::Water);
    assert_eq!(use_gesture(Some(BLOCK_CHEST), Some(BLOCK_JUG)), UseGesture::Open);
    // ...and a jug on a table is a container like any other.
    assert_eq!(use_gesture(Some(BLOCK_JUG), None), UseGesture::Open);
    assert_ne!(
        use_gesture(None, Some(BLOCK_JUG_WATER)),
        UseGesture::OpenVessel,
        "a jug of water opened: it holds one measure of one river and nothing to look at"
    );
}

/// **A rod at water casts and a trap with fish in it empties**, whatever
/// else the hand or the block would have meant: a rod at a lake is not a
/// thing to place against the lake, and a trap full of fish is not a wall
/// to build a block onto.
#[test]
fn a_rod_at_the_water_casts_and_a_full_trap_is_emptied_before_it_is_built_on() {
    use primitive_shared::types::{
        trap_holding, BLOCK_FISHING_ROD, BLOCK_FISH_TRAP, BLOCK_RAW_FISH, BLOCK_STONE, BLOCK_WATER,
    };
    assert_eq!(use_gesture(Some(BLOCK_WATER), Some(BLOCK_FISHING_ROD)), UseGesture::Water);
    assert_ne!(use_gesture(Some(BLOCK_STONE), Some(BLOCK_FISHING_ROD)), UseGesture::Water, "a cast at stone");
    for held in [None, Some(BLOCK_STONE), Some(BLOCK_RAW_FISH)] {
        assert_eq!(use_gesture(Some(trap_holding(2)), held), UseGesture::Pick, "a full trap with {held:?}");
    }
    assert_ne!(use_gesture(Some(BLOCK_FISH_TRAP), Some(BLOCK_STONE)), UseGesture::Pick, "an empty trap was emptied");
}

#[test]
fn a_swallow_is_heard_only_for_a_bare_hand_at_water_it_can_drink() {
    use primitive_shared::body::Water;
    use primitive_shared::types::{barrel_of, BLOCK_BARREL, BLOCK_JUG, BLOCK_STONE, BLOCK_WATER};
    assert!(swallow_expected(Some(BLOCK_WATER), None, 0.5));
    assert!(swallow_expected(Some(barrel_of(Water::Standing, 2)), None, 0.5));
    assert!(!swallow_expected(Some(BLOCK_BARREL), None, 0.5), "an empty barrel was swallowed");
    assert!(
        !swallow_expected(Some(BLOCK_WATER), Some(BLOCK_JUG), 0.5),
        "filling a jug sounded like drinking"
    );
    assert!(!swallow_expected(Some(BLOCK_STONE), None, 0.5));
    assert!(!swallow_expected(Some(BLOCK_WATER), None, 1.0), "a full player was heard drinking");
    assert!(
        swallow_expected(Some(barrel_of(Water::Salt, 1)), None, 1.0),
        "the sea is swallowed however full the player is, and it should sound like it"
    );
}
