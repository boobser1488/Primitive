use super::*;

#[test]
fn a_sideways_log_is_still_a_log_in_almost_every_way() {
    // The whole risk of packing the axis into the id: one predicate
    // that forgets to strip it turns a rotated block into an
    // unknown one, and unknown blocks are invisible, weightless and
    // unbreakable.
    let upright = BLOCK_LOG;
    for axis in [Axis::X, Axis::Z] {
        let lying = oriented(BLOCK_LOG, axis);
        assert_ne!(lying, upright, "{} did not change the id", axis.name());
        assert_eq!(block_kind(lying), BLOCK_LOG);
        assert_eq!(block_axis(lying), axis);
        assert_eq!(block_name(lying), block_name(upright));
        assert_eq!(is_opaque(lying), is_opaque(upright));
        assert_eq!(is_collidable(lying), is_collidable(upright));
        // Break time is the one deliberate exception: a fallen
        // trunk can be gathered by hand and a standing one cannot.
        // See `tool_tests`.
        assert_eq!(block_weight(lying), block_weight(upright));
        assert_eq!(light_opacity(lying), light_opacity(upright));
        assert!(is_placeable(lying));
        assert!(is_known_block(lying));
        assert!(is_targetable(lying));
    }
}

#[test]
fn breaking_a_sideways_log_gives_an_ordinary_one() {
    // Or the inventory would hold three kinds of log and a stack of
    // each -- three slots for one material.
    // One kind of log out of every axis: green, as every cut log is.
    assert_eq!(block_drop(oriented(BLOCK_LOG, Axis::X)), Some(crate::wood::green(BLOCK_LOG)));
    assert_eq!(block_drop(oriented(BLOCK_LOG, Axis::Z)), Some(crate::wood::green(BLOCK_LOG)));
}

#[test]
fn an_id_from_before_orientation_existed_reads_as_upright() {
    // Every block in every save on disk. Axis 0 has to be the
    // default, and it has to be the one that means "standing".
    assert_eq!(block_axis(BLOCK_LOG), Axis::Y);
    assert_eq!(oriented(BLOCK_LOG, Axis::Y), BLOCK_LOG);
    for &(id, name) in ALL_BLOCK_IDS {
        assert_eq!(block_kind(id), id, "{name} collides with the axis bits");
        assert_eq!(block_axis(id), Axis::Y, "{name} reads as rotated");
    }
}

#[test]
fn nothing_but_wood_can_be_turned() {
    // Asking for a rotated stone gives plain stone rather than a
    // second id for the same block.
    assert!(!is_orientable(BLOCK_STONE));
    assert_eq!(oriented(BLOCK_STONE, Axis::X), BLOCK_STONE);
    assert!(is_orientable(BLOCK_LOG));
}

#[test]
fn a_chest_placed_from_each_side_faces_its_placer() {
    // A player standing anywhere round a cell puts a chest down on
    // the floor, and its front must step back toward them. Off the
    // quarter lines as well, because nobody places anything looking
    // exactly along an axis -- the worst of these is 39 degrees from
    // one, which is still a front pointing back at the eye.
    for step in 0..16 {
        let yaw = step as f32 * std::f32::consts::TAU / 16.0 + 0.1;
        let chest = placed(BLOCK_CHEST, yaw, (0, 1, 0));
        assert_eq!(block_kind(chest), BLOCK_CHEST);
        assert!(is_known_block(chest), "a chest put down looking along {yaw} is an invented id");
        let (dx, dz) = block_facing(chest).step();
        let toward = dx as f32 * yaw.cos() + dz as f32 * yaw.sin();
        assert!(
            toward < -0.7,
            "a chest put down looking along {yaw} faces {:?}, away from whoever put it there",
            block_facing(chest)
        );
    }
}

#[test]
fn a_stone_block_never_carries_orientation_bits() {
    // Whatever face it is built against and whichever way the player
    // looks: a turned stone would be a second id for one block, and a
    // second slot in the pack the moment the two meet.
    let clicks = [(0, 1, 0), (0, -1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)];
    for click in clicks {
        for step in 0..8 {
            let yaw = step as f32 * std::f32::consts::FRAC_PI_4;
            assert_eq!(placed(BLOCK_STONE, yaw, click), BLOCK_STONE, "{click:?} at {yaw} turned a stone");
        }
    }
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        assert_eq!(faced(BLOCK_STONE, facing), BLOCK_STONE);
    }
    for bits in 1..=3 {
        assert!(
            !is_known_block(BLOCK_STONE | (bits << ORIENTATION_SHIFT)),
            "a turned stone is an id the server would accept"
        );
    }
}

#[test]
fn a_barrel_keeps_its_water_level_whatever_it_is_placed_against() {
    // A barrel is the same on every side, so it does not turn -- and
    // its variant field is how many jugs are in it. The placement rule
    // used to give back the bare kind for anything that does not turn,
    // and the bare kind of a barrel is an empty one.
    use crate::body::Water;
    for water in [Water::Fresh, Water::Standing, Water::Salt] {
        for jugs in 1..=BARREL_JUGS {
            let barrel = barrel_of(water, jugs);
            assert!(!has_front(barrel) && !is_orientable(barrel), "a barrel turns");
            for click in [(0, 1, 0), (1, 0, 0), (0, 0, -1)] {
                assert_eq!(placed(barrel, 1.0, click), barrel, "{click:?} emptied a barrel");
            }
            assert_eq!(faced(barrel, Facing::East), barrel);
            assert_eq!(oriented(barrel, Axis::X), barrel);
            assert_eq!(barrel_contents(placed(barrel, 2.0, (1, 0, 0))), Some((water, jugs)));
        }
    }
}

#[test]
fn turning_a_block_keeps_the_rest_of_its_variant_field() {
    // The third bit is a rack's skin and a bed's head. Turning either
    // must not take it away.
    let loaded = rack_with_hide(faced(BLOCK_DRYING_RACK, Facing::North), true);
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let turned = faced(loaded, facing);
        assert!(rack_is_loaded(turned), "turning a rack to {facing:?} took the skin off it");
        assert_eq!(block_facing(turned), facing);
        assert!(is_bed_head(faced(bed_half(Facing::North, true), facing)), "a bed's head became its foot");
    }
}

#[test]
fn nothing_spends_its_variant_field_on_both_a_direction_and_what_it_holds() {
    // **The structural half of "orientation must not clobber state".**
    // A direction takes the low two bits of the field; a barrel's water,
    // a jug's river, a carcass's cuts, a skeleton's animal, a branch's
    // width and a leaf's picked fruit take all three. A block that did
    // both would have its contents rewritten by the way it was put
    // down -- so a block that holds something in the field may not
    // turn, and the day one needs to is the day it needs a field of its
    // own rather than a share of this one.
    for &(id, name) in ALL_BLOCK_IDS {
        if !has_front(id) && !is_orientable(id) {
            continue;
        }
        assert!(!may_carry_variant(id), "{name} turns, and keeps its contents in the same bits");
        assert!(!is_branch(id), "{name} turns, and its width is in the same bits");
        assert_ne!(id, BLOCK_APPLE_LEAVES, "{name} turns, and its fruit is in the same bits");
    }
}

#[test]
fn only_a_lit_torch_against_the_side_of_a_block_goes_on_the_wall_it_was_put_on() {
    // The wall torch (`BLOCK_WALL_TORCH`): a lit torch clicked on a side
    // becomes one, turned by `placed` so the wall holding it is the
    // block that was clicked, on all four sides; the lit torch in the
    // hand pays for it (`spends`). On a top or a bottom, and unlit or
    // spent anywhere, a torch is the item it always was: nothing goes
    // down, because a torch on a floor is not a thing -- the standing
    // torch is.
    for (clicked, wall) in [((1, 0, 0), (-1, 0, 0)), ((-1, 0, 0), (1, 0, 0)), ((0, 0, 1), (0, 0, -1)), ((0, 0, -1), (0, 0, 1))] {
        for yaw in [0.0f32, 1.6, 3.1, -1.6] {
            let held = on_a_wall(BLOCK_TORCH_LIT | TARRED, clicked).expect("a lit tarred torch on a side is a wall torch");
            let torch = placed(held, yaw, clicked);
            assert_eq!(block_kind(torch), BLOCK_WALL_TORCH);
            assert_eq!(support_at(torch), wall, "clicked {clicked:?} looking {yaw}: held by the wrong side");
            assert!(is_known_block(torch) && is_placeable(torch), "{torch:#x} is an id the anti-cheat refuses");
            assert!(spends(BLOCK_TORCH_LIT | TARRED, torch), "the lit torch does not pay for its wall torch");
            assert!(!spends(BLOCK_TORCH, torch) && !spends(BLOCK_TORCH_SPENT, torch), "an unlit torch paid for a lit one on the wall");
        }
    }
    for clicked in [(0, 1, 0), (0, -1, 0)] {
        assert_eq!(on_a_wall(BLOCK_TORCH_LIT | TARRED, clicked), None, "a torch on a floor or a ceiling became a wall torch");
    }
    for held in [BLOCK_TORCH, BLOCK_TORCH_SPENT, BLOCK_STICK, BLOCK_TORCH | TARRED] {
        assert_eq!(on_a_wall(held, (1, 0, 0)), None, "{} went on a wall", block_name(held));
    }
    // ...and a lit fibre torch does not either: only a tarred wad is
    // worth a bracket.
    assert_eq!(on_a_wall(BLOCK_TORCH_LIT, (1, 0, 0)), None, "a twist of burning grass went on a wall");
    assert!(!is_placeable(BLOCK_TORCH_LIT), "the lit torch is placeable as itself");
    assert!(can_grow_on(BLOCK_WALL_TORCH, BLOCK_COBBLESTONE) && !can_grow_on(BLOCK_WALL_TORCH, BLOCK_AIR));
}

#[test]
fn a_bracket_fungus_put_on_any_side_of_a_trunk_hangs_from_that_trunk() {
    // It faces out of the face that was clicked, not toward the
    // placer: "toward the placer" hung an east- or west-clicked shelf
    // from the air on the placer's side, and the support rule refused
    // it -- a bracket went on two of a trunk's four sides.
    for clicked in [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)] {
        for step in 0..4 {
            let yaw = step as f32 * std::f32::consts::FRAC_PI_2;
            let shelf = placed(BLOCK_BRACKET_FUNGUS, yaw, clicked);
            assert_eq!(
                support_at(shelf),
                (-clicked.0, 0, -clicked.2),
                "a shelf put against the {clicked:?} face while looking along {yaw} hangs from somewhere else"
            );
        }
    }
}

#[test]
fn a_fire_is_still_facing_the_way_it_was_built_after_it_burns() {
    // **Which way it faces and whether it is alight are one field.**
    // A kiln's front rides in the variant bits (`faced`), and so does
    // nothing else about it -- lit and unlit are two block *kinds*.
    // So the two functions that swap one kind for the other have to
    // carry the other fact across, and for two versions they did not:
    // they matched on `block_kind`, which strips the field, and
    // handed back a bare constant, which is north.
    //
    // What a player saw was a furnace they had set with its mouth
    // toward the door swinging round to face north the instant they
    // struck it alight -- and round again when the charcoal ran out.
    for kind in [BLOCK_KILN, BLOCK_BLOOMERY] {
        for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
            let cold = faced(kind, facing);
            let alight = lights_into(cold).expect("a kiln can be lit");
            assert!(is_burning(alight), "{} did not catch", block_name(kind));
            assert_eq!(
                block_facing(alight),
                facing,
                "{} turned {:?} when it was lit",
                block_name(kind),
                block_facing(alight)
            );
            // ...and all the way back round to where it started.
            assert_eq!(burnt_out(alight), Some(cold));
        }
    }
    // A campfire has no front: what it keeps through both directions is
    // its ring's rock, and what changes is its state -- a small fire when
    // struck, and ash in the ring when it goes out (`campfire`).
    let lit = lights_into(BLOCK_CAMPFIRE).expect("a campfire can be lit");
    assert_eq!(block_kind(lit), BLOCK_CAMPFIRE_LIT);
    assert_eq!(crate::campfire::flame_of(lit), Some(crate::campfire::Flame::Kindling));
    assert_eq!(burnt_out(lit), Some(BLOCK_CAMPFIRE | crate::campfire::BURNT));
    // Nothing that was never a fire acquires one.
    assert_eq!(lights_into(BLOCK_STONE), None);
    assert_eq!(burnt_out(BLOCK_STONE), None);
}

#[test]
fn nonsense_orientation_bits_are_refused() {
    // These arrive from the network: a client picks the axis when it
    // places a block, so the field is under its control.
    let bad_axis = BLOCK_LOG | (3 << ORIENTATION_SHIFT);
    assert!(!is_known_block(bad_axis), "axis 3 has no meaning");
    let turned_stone = BLOCK_STONE | (1 << ORIENTATION_SHIFT);
    assert!(!is_known_block(turned_stone), "stone has no axis to set");
    // ...and the sentinel the mesher uses for unloaded chunks must
    // still be nobody's block.
    assert!(!is_known_block(BlockId::MAX));
}

#[test]
fn a_block_turned_to_face_the_player_is_still_a_block_the_game_wrote() {
    // The client picks the facing from the camera yaw and sends the
    // finished id (`lib.rs`, `place_block`), and the server's
    // anti-cheat refuses anything `is_known_block` calls invented.
    // Three of the four facings failing that test meant three out of
    // four chests refused, at three points each of a twelve-point
    // kick -- so building a camp without walking in a circle first
    // was a disconnect.
    for kind in [BLOCK_CHEST, BLOCK_KILN, BLOCK_BLOOMERY, BLOCK_DRYING_RACK] {
        assert!(has_front(kind), "{} has no front to turn", block_name(kind));
        for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
            let id = faced(kind, facing);
            assert!(
                is_known_block(id),
                "{} facing {facing:?} reads as an invented id",
                block_name(kind)
            );
            assert_eq!(block_facing(id), facing, "the facing did not survive");
            assert_eq!(block_kind(id), kind, "the kind did not survive");
        }
    }
}

#[test]
fn only_a_rack_may_say_it_has_a_skin_on_it() {
    // `RACK_LOADED` is the spare third bit of the field the facing
    // uses. It is a real id on a rack -- the server writes one -- and
    // meaningless anywhere else, including on the other three blocks
    // that have a front.
    let loaded = rack_with_hide(faced(BLOCK_DRYING_RACK, Facing::East), true);
    assert!(is_known_block(loaded));
    assert!(rack_is_loaded(loaded));
    for kind in [BLOCK_CHEST, BLOCK_KILN, BLOCK_BLOOMERY] {
        let bogus = faced(kind, Facing::East) | RACK_LOADED;
        assert!(
            !is_known_block(bogus),
            "{} accepted the rack's flag",
            block_name(kind)
        );
    }
}

#[test]
fn a_bed_is_two_halves_that_find_each_other_from_either_end() {
    // Placing, breaking and lying down all start from one cell and have
    // to arrive at the same other one. A head that pointed at a cell
    // whose foot pointed somewhere else would be a bed one player can
    // break into a pillow on the floor.
    // ...and the straw pallet is the same two halves: a pallet's head
    // that named a plank foot would be a bed nobody could lie across.
    for kind in [BLOCK_BED, BLOCK_STRAW_BED] {
        for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
            let foot = bed_half_of(kind, facing, false);
            let head = bed_half_of(kind, facing, true);
            assert!(is_known_block(foot) && is_known_block(head), "{kind} {facing:?}");
            assert!(is_bed_head(head) && !is_bed_head(foot));
            assert_eq!(block_kind(head), kind);
            assert_eq!(block_facing(head), facing, "the head forgot which way it lies");
            let at = (10, 30, -4);
            let (head_at, want_head) = bed_partner(at, foot).unwrap();
            assert_eq!(want_head, head);
            assert_eq!(bed_partner(head_at, head), Some((at, foot)), "{kind} {facing:?}");
            // The head is the cell *away* from whoever put the bed down,
            // who stands where the front of the foot looks.
            let (dx, dz) = facing.step();
            assert_eq!((head_at.0 - at.0, head_at.2 - at.2), (-dx, -dz));
        }
    }
    assert_eq!(bed_half(Facing::East, true), bed_half_of(BLOCK_BED, Facing::East, true));
    assert_eq!(bed_partner((0, 0, 0), BLOCK_STOOL), None);
}

#[test]
fn a_door_is_two_halves_that_find_each_other_open_or_shut() {
    // The placement, every break path and the swing all start from the
    // cell clicked and have to arrive at the same other one -- and at the
    // same *state*: a shut top over an open bottom is two halves of two
    // doors, and swinging or breaking one must not take the other.
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        for open in [false, true] {
            let mut lower = faced(BLOCK_DOOR, facing);
            if open {
                lower = door_swung(lower);
            }
            assert!(is_known_block(lower), "{facing:?} open {open}");
            assert_eq!(door_is_open(lower), open);
            let at = (-3, 40, 7);
            let (top_at, top) = door_partner(at, lower).unwrap();
            assert_eq!(top_at, (at.0, at.1 + 1, at.2), "the top half is not over the bottom");
            assert!(is_known_block(top) && block_kind(top) == BLOCK_DOOR_TOP);
            assert_eq!((block_facing(top), door_is_open(top)), (facing, open), "the top forgot how it hangs");
            assert_eq!(door_partner(top_at, top), Some((at, lower)));
            // Swung, both halves are still each other's.
            assert_eq!(door_partner(at, door_swung(lower)), Some((top_at, door_swung(top))));
            assert_ne!(door_partner(at, lower).map(|(_, b)| b), Some(door_swung(top)));
            // Hung on a floor, and the top on its own bottom only.
            assert!(can_grow_on(lower, BLOCK_STONE) && !can_grow_on(lower, BLOCK_AIR));
            assert!(!can_grow_on(lower, top), "a door hung on a door");
            assert!(can_grow_on(top, lower) && !can_grow_on(top, door_swung(lower)) && !can_grow_on(top, BLOCK_STONE));
        }
    }
    assert_eq!(door_partner((0, 0, 0), BLOCK_BED), None);
    assert_eq!(door_swung(BLOCK_STONE), BLOCK_STONE);
    // The top is never in a pack: it is written by the placement.
    assert!(is_placeable(BLOCK_DOOR) && !is_placeable(BLOCK_DOOR_TOP));
    assert_eq!(block_drop(BLOCK_DOOR_TOP), Some(BLOCK_DOOR));
}

#[test]
fn a_shut_door_walls_a_room_off_and_an_open_one_does_not() {
    // Light, the sky's shelter and a fire's smoke all ask about the door
    // as a wall: shut it is one, open it is a hole. And neither is a
    // cube that hides the faces beside it.
    let shut = faced(BLOCK_DOOR, Facing::East);
    for door in [shut, door_partner((0, 0, 0), shut).unwrap().1] {
        assert_eq!(light_opacity(door), MAX_LIGHT);
        assert!(blocks_the_sky(door));
        assert_eq!(light_opacity(door_swung(door)), 0);
        assert!(!blocks_the_sky(door_swung(door)));
        assert!(!is_opaque(door) && !is_opaque(door_swung(door)));
        assert!(is_collidable(door) && is_collidable(door_swung(door)));
    }
}

#[test]
fn a_facing_steps_toward_the_player_who_put_it_down() {
    // `Facing::step` is stated rather than derived; this is what it has
    // to agree with. A player at the origin looking along a yaw puts a
    // block down one cell ahead, and its front must step back toward
    // them -- against the direction they look.
    for quarter in 0..4 {
        let yaw = quarter as f32 * std::f32::consts::FRAC_PI_2;
        let looking = (yaw.cos().round() as i32, yaw.sin().round() as i32);
        let (dx, dz) = Facing::toward_viewer(yaw).step();
        assert_eq!((dx, dz), (-looking.0, -looking.1), "yaw of {quarter} quarters");
    }
}

#[test]
fn only_a_bed_may_say_it_is_a_head() {
    // The head bit is the rack's skin bit, and each means nothing on
    // the other -- or on anything else with a front.
    for kind in [BLOCK_CHEST, BLOCK_KILN, BLOCK_DRYING_RACK] {
        let bogus = faced(kind, Facing::West) | BED_HEAD;
        if kind == BLOCK_DRYING_RACK {
            assert!(!is_bed_head(bogus), "a rack read as the head of a bed");
        } else {
            assert!(!is_known_block(bogus), "{} accepted the head bit", block_name(kind));
        }
    }
}

#[test]
fn a_face_normal_names_an_axis() {
    assert_eq!(Axis::of_normal(1, 0, 0), Some(Axis::X));
    assert_eq!(Axis::of_normal(0, -1, 0), Some(Axis::Y));
    assert_eq!(Axis::of_normal(0, 0, -1), Some(Axis::Z));
    assert_eq!(Axis::of_normal(0, 0, 0), None, "no face, no axis");
    assert_eq!(Axis::of_normal(1, 1, 0), None, "a diagonal is not a face");
}
