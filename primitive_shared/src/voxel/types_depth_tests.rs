use super::*;

#[test]
fn how_deep_a_block_is_comes_from_the_table_and_not_from_its_id() {
    // The removal, stated once, and then the exception.
    //
    // Layers are gone from every *id* that is not a liquid: a save
    // written while loose material carried a depth reads back as
    // whole blocks, because the depth field is simply not consulted
    // any more. What replaced it for the handful of blocks that are
    // genuinely not a metre tall is a column in the block table, and
    // the two must not be confused -- one is a property of the cell,
    // the other of the material.
    let half: Vec<&str> = ALL_BLOCK_IDS
        .iter()
        .filter(|&&(id, _)| is_partial(id))
        .map(|&(_, name)| name)
        .collect();
    // The drying rack was on this list while it was a slab. It is a
    // frame standing on end now (`mesh::rack_block`) and takes the
    // whole cell -- which is also what stops it hiding the bottom
    // half of whatever it stands against.
    // The carcasses are two and three eighths high: a heap on the
    // ground, through the same table column. The nest is two as
    // well -- a bowl of twigs on a branch.
    assert_eq!(
        half,
        [
            "backpack",
            "campfire",
            "campfire_lit",
            // ...the jug, five eighths of fired clay: a vessel you
            // set down, not a cube of it.
            "jug",
            "carcass_hare",
            "carcass_deer",
            "carcass_boar",
            "carcass_wolf",
            "carcass_sheep",
            // ...a pat of dung, one eighth. See `BLOCK_DUNG`.
            "dung",
            "carcass_bear",
            "carcass_fowl",
            // ...and the savanna's three, the same heaps.
            "carcass_zebra",
            "carcass_antelope",
            "carcass_lion",
            "carcass_horse",
            // ...and the woods' and the water's, on the same terms.
            "carcass_elk",
            "carcass_fox",
            "carcass_beaver",
            // ...and the newcomers': a fifth bones block, three heaps, a
            // squirrel's scuff of leaves an eighth deep and an
            // ostrich's scrape two.
            "bones_5",
            "carcass_ostrich",
            "carcass_python",
            "carcass_turtle",
            "squirrel_cache",
            "ostrich_nest",
            "nest_eggs",
            "nest",
            // ...and the furniture, none of which fills its
            // cell: straw two eighths, a bed three, a stool four
            // and a table six.
            "straw_bed",
            "bed",
            "stool",
            "table",
            // ...and the chair, whose row is the stool's four eighths:
            // the back above the seat is the model's.
            "chair",
            // ...and the skeleton, two eighths of bone -- in both of
            // its ids (`BLOCK_BONES_2`).
            "bones",
            "bones_2",
            "bones_3",
            "bones_4",
            // ...and the water barrel, seven eighths of staves in
            // all three of its waters and all three of its grains.
            "barrel",
            "barrel_standing",
            "barrel_salt",
            "barrel_grain",
            "barrel_seeds",
            "barrel_millet",
            "cairn",
            // ...and a pit kiln while it holds only pots (two eighths)
            // or fibre (four), and the firepit, a quarter like the
            // campfire it is on every other rule. See `pit`.
            "pit_kiln",
            "pit_kiln_fibre",
            "firepit",
            "firepit_lit",
            // ...and the four workshops, each at the height its work is
            // done at (`BLOCK_WORKBENCH`).
            "workbench",
            "mason_block",
            "potters_wheel",
            "leather_bench",
            // ...and the three roofing slabs, half a cell each
            // (`BLOCK_TILE_SLAB`). A step is a whole cell tall: its
            // shape is two boxes (`geometry::step_boxes`), not a depth.
            "tile_slab",
            "thatch_slab",
            "branch_slab",
            // ...and the anvil, which stands at the height a smith's
            // hand falls to rather than a cell's.
            "anvil",
            "sawhorse",
            "honing_stone",
            // ...and the lean-to, whose row is still the pallet's two
            // eighths: a hut is a model and collides as its thatch
            // (`lean_to::boxes`, `collision_height`), and the row only
            // keeps it from hiding what it stands beside.
            "lean_to",
            // ...and a dead player: the body half a cell, like the
            // bag it replaced, and what is left of it two eighths,
            // like any other skeleton.
            "corpse",
            "remains",
            // ...and the dairy's four barrels, the water barrel's staves
            // with milk, curd or whey in them (`dairy`).
            "barrel_milk",
            "barrel_rennet",
            "barrel_curd",
            "barrel_whey",
            // ...and a pit's cover, an eighth of leaves over a hole, and
            // the salt pan's three states, a tray two eighths deep.
            "pit_cover",
            "salt_pan",
            "salt_pan_brine",
            "salt_pan_salt",
        ],
        "the list of blocks that are not a whole block has changed"
    );

    for &(id, name) in ALL_BLOCK_IDS {
        let expected = crate::blocks::definition(id).thickness;
        assert_eq!(block_layers(id), expected, "{name} is the wrong depth");
        assert_eq!(
            block_height(id),
            expected as f32 / LAYERS_PER_BLOCK as f32,
            "{name} is drawn at the wrong height"
        );
        // ...and the *id* still says nothing about it -- for
        // everything but water, whose depth is the one thing the
        // variant field genuinely still means. That is what makes a
        // save written while loose material had layers load: the
        // bits are there and are simply not read.
        if !is_liquid(id) {
            assert_eq!(
                block_layers(with_layers(id, 3)),
                block_layers(id),
                "{name} took a depth out of its id"
            );
        }
    }
}

/// **Nothing that stands on the floor stands on a floor that is not
/// whole.** Everything held from below is drawn from the floor of its
/// own cell, which is the top of a *whole* block under it; on a slab, a
/// step, a campfire, a drift, a bitten block or a heap of handfuls that
/// floor is air, and the thing hangs over it. Asked of every id there
/// is against one of each.
#[test]
fn nothing_held_from_below_stands_on_a_top_that_is_not_whole() {
    let dirt_bitten_on_top = crate::dig::next_bite(BLOCK_DIRT, crate::dig::Side::PosY).expect("dirt bites");
    let dirt_bitten_on_a_side = crate::dig::next_bite(BLOCK_DIRT, crate::dig::Side::PosX).expect("dirt bites");
    let grounds = [
        BLOCK_TILE_SLAB,
        faced(BLOCK_PLANK_STAIRS, Facing::North),
        faced(BLOCK_TILE_ROOF, Facing::East),
        BLOCK_CAMPFIRE,
        dirt_bitten_on_top,
        dirt_bitten_on_a_side,
        crate::dig::heaped(BLOCK_DIRT),
        faced(BLOCK_DOOR, Facing::North),
        BLOCK_PROP,
        BLOCK_WINDOW_LATTICE,
    ];
    let mut wrong = Vec::new();
    for id in 0..=u16::MAX {
        let id = id as BlockId;
        // A lean-to's footing is asked of its whole ground row where it
        // is put down, not cell by cell (see its arm in `can_grow_on`).
        if !is_known_block(id) || !needs_support(id) || support_at(id) != (0, -1, 0) || crate::lean_to::is_lean_to(id) {
            continue;
        }
        for ground in grounds {
            // The top half of a door stands on its own lower half,
            // which is the one thing it stands on (`door_partner`).
            if is_door(id) && is_door(ground) {
                continue;
            }
            // A flat thing on a top dug down is not drawn from its own
            // floor but on that top (`rest_drop`), so it stands over
            // nothing: snow and ash on a lip, which this list refused
            // until every winter hillside was green -- and a pebble, a
            // flint or a stick on one, which it refused until every
            // stone on a slope kept a step of its own
            // (`worldgen::lips`).
            if is_flat(id) && rest_drop(id, ground) > 0.0 {
                continue;
            }
            // ...and a plant on a top dug down, which is drawn on that top
            // too (`stand_drop`): a tuft on a turf lip always, and a bush on
            // a lip of sand or dry turf since a desert's plants stopped
            // keeping a step each (`can_grow_on`). Kelp is not lowered and
            // is not let off.
            if is_cross(id) && matches!(crate::dig::bite(ground), Some((crate::dig::Side::PosY, _))) && stand_drop(id, ground, BLOCK_AIR) > 0.0 {
                continue;
            }
            // ...and the snow on a step, which is drawn on the tread and the
            // riser's top (`drift::on_the_tread`, `mesh::step_cover`), not
            // from its own cell's floor: a roof of steps under snow.
            if crate::dig::fallen_snow(id) == Some(0) && crate::drift::on_a_step(ground) {
                continue;
            }
            // ...and a thing set down by hand, which is drawn on the slab,
            // the lip or the step's tread at its real height
            // (`geometry::set_down_rest`), not from its own cell's floor.
            if is_set_down(id) && set_down_drop(ground).is_some_and(|drop| drop > 0.0) {
                continue;
            }
            // ...and a thing that stands on legs, on a lip or a slab at its
            // real height (`geometry::standing_rest`).
            if is_standing_model(id) && standing_drop(ground).is_some_and(|drop| drop > 0.0) {
                continue;
            }
            // ...and a spit over a fire: its forked sticks are driven into
            // the ground either side of the ring, down through the fire's
            // own cell (`mesh::spit_block`), so it stands on the ground and
            // not on the low ring under it.
            if crate::spit::is_spit(id) {
                continue;
            }
            if can_grow_on(id, ground) {
                wrong.push(format!("{} ({id}) on {} ({ground})", block_name(id), block_name(ground)));
            }
        }
    }
    wrong.dedup_by(|a, b| a.split(' ').next() == b.split(' ').next());
    assert!(wrong.is_empty(), "these stand over air:\n  {}", wrong.join("\n  "));
}

#[test]
fn a_half_block_is_short_without_being_a_drift() {
    // The two questions `is_partial` used to answer at once. A
    // campfire is half a block tall -- the mesher has to know -- and
    // it is *not* loose material, so nothing about the layer economy
    // applies to it: it does not fall when the ground goes, it is not
    // placed a layer at a time, and it does not need a whole floor
    // under it.
    for id in [BLOCK_CAMPFIRE, BLOCK_CAMPFIRE_LIT, BLOCK_BACKPACK] {
        assert!(is_partial(id), "{} fills its cell", block_name(id));
        assert!(!is_loose_layer(id), "{} is a drift", block_name(id));
        assert!(!needs_support(id), "{} falls over", block_name(id));
        assert!(!is_opaque(id), "{} hides its own top face", block_name(id));
        // Still something you walk into rather than through, and
        // still something you can stand on.
        assert!(is_collidable(id), "{} is walked through", block_name(id));
        // How short each one is is its own business -- a bag is half
        // a cell and a fire is a quarter of one (see
        // `blocks::QUARTER_BLOCK`) -- so what this checks is that
        // they are short, not that they agree.
        let height = collision_height(id);
        assert!(
            height > 0.0 && height < 1.0,
            "{} is {height} of a cell",
            block_name(id)
        );
        // Nothing is planted on top of one: its top is inside its
        // own cell, so a tuft standing on it would float.
        assert!(!has_full_top(id), "{} is a floor", block_name(id));
    }
}

#[test]
fn asking_for_a_layer_of_anything_gives_the_whole_block() {
    for id in [BLOCK_STONE, BLOCK_PLANKS, BLOCK_SNOW, BLOCK_SAND, BLOCK_ASH, BLOCK_GRAVEL] {
        for depth in 1..LAYERS_PER_BLOCK {
            assert_eq!(with_layers(id, depth), block_kind(id), "{}", block_name(id));
        }
    }
}

#[test]
fn a_legacy_drift_still_loads() {
    // Worlds saved while loose material came in layers have a depth
    // written into the variant field. Rejecting those ids would
    // make every one of those saves unopenable; they are accepted
    // and read as the whole block they are now drawn as.
    // Ash is not here any more: it stopped being a solid at all
    // when it became a powder lying on the ground rather than a
    // block of the stuff. Its legacy bits are still accepted, and
    // that is what the loop below checks; what it no longer has is
    // a collision box.
    for kind in [BLOCK_SNOW, BLOCK_SAND, BLOCK_GRAVEL, BLOCK_DIRT] {
        let legacy = kind | (3 << VARIANT_SHIFT);
        assert!(is_known_block(legacy), "{} would not load", block_name(kind));
        assert_eq!(block_layers(legacy), LAYERS_PER_BLOCK);
        assert_eq!(collision_height(legacy), 1.0);
    }
    // Ash keeps the tolerance without keeping the collision box.
    assert!(is_known_block(BLOCK_ASH | (3 << VARIANT_SHIFT)));
    assert_eq!(collision_height(BLOCK_ASH), 0.0, "ash is walked through now");

    // ...but a depth on something that never had one is still junk.
    // Sandstone and not boards: boards carry soot in the field now
    // (`wildfire::soot`), so three in a plank's field is a black
    // ceiling and not a depth.
    assert!(!is_known_block(BLOCK_SANDSTONE | (3 << VARIANT_SHIFT)));
}

#[test]
fn a_carcass_half_taken_apart_is_still_a_known_carcass() {
    // The stage of butchering lives in the variant field, and the
    // server writes it into the world after every cut. If the id
    // with a stage in it were not a known block, a mod reading the
    // cell would be told nothing is there and a save would come
    // back full of junk -- see `may_carry_variant`.
    for carcass in [
        BLOCK_CARCASS_HARE,
        BLOCK_CARCASS_DEER,
        BLOCK_CARCASS_BOAR,
        BLOCK_CARCASS_WOLF,
        BLOCK_CARCASS_SHEEP,
        BLOCK_CARCASS_ZEBRA,
        BLOCK_CARCASS_ANTELOPE,
        BLOCK_CARCASS_LION,
        BLOCK_CARCASS_HORSE,
        BLOCK_CARCASS_ELK,
        BLOCK_CARCASS_FOX,
        BLOCK_CARCASS_BEAVER,
        BLOCK_CARCASS_OSTRICH,
        BLOCK_CARCASS_PYTHON,
        BLOCK_CARCASS_TURTLE,
    ] {
        for stage in 0..8u16 {
            let staged = carcass | (stage << VARIANT_SHIFT);
            assert!(is_known_block(staged), "{} at stage {stage}", block_name(carcass));
            assert!(is_carcass(staged));
            assert_eq!(block_kind(staged), carcass);
            // It is still a heap on the ground and not a wall: the
            // stage does not change how tall it is.
            assert_eq!(block_layers(staged), block_layers(carcass));
        }
    }
    // ...and it is a carcass the *player* cannot carry: the block
    // is not placeable, so the anti-cheat refuses a client asking
    // to put one down with a stage of its choosing.
    assert!(!is_placeable(BLOCK_CARCASS_DEER));
}

#[test]
fn every_knife_is_a_knife_and_the_hoe_is_not() {
    for knife in [BLOCK_FLINT_KNIFE, BLOCK_COPPER_KNIFE, BLOCK_BRONZE_KNIFE, BLOCK_IRON_KNIFE] {
        assert!(is_knife(knife), "{}", block_name(knife));
    }
    // The hoe shares the knife's `Work::Plant`, which is the trap
    // `is_knife` is a list to avoid.
    assert!(!is_knife(BLOCK_HOE));
    assert!(!is_knife(BLOCK_WEDGED_AXE));
    assert!(!is_knife(BLOCK_FLINT));
}

#[test]
fn water_keeps_its_levels() {
    // The half that stays: a cell of water has a level, and the
    // fluid simulation needs somewhere to keep it.
    assert!(has_depth(BLOCK_WATER));
    for level in 1..LAYERS_PER_BLOCK {
        assert_eq!(block_layers(with_layers(BLOCK_WATER, level)), level);
    }
}

#[test]
fn a_haystack_is_as_tall_as_the_hay_left_in_it_to_the_eye_the_feet_and_the_ray() {
    // The one number every reader of a stack's height takes: the short cube
    // the mesher draws (`block_height`), what a body stands on
    // (`collision_height`, `geometry::block_box`) and the box the crosshair
    // stops at. A full stack is still the whole cell.
    for left in 1..=HAYSTACK_HOLDS {
        let stack = haystack_holding(left);
        let height = f32::from(left) / f32::from(HAYSTACK_HOLDS);
        assert_eq!(hay_in_stack(stack), Some(left));
        assert_eq!(block_height(stack), height, "{left} hay");
        assert_eq!(collision_height(stack), height, "{left} hay");
        let (lo, hi) = crate::geometry::block_box(stack, 3, 10, -4).expect("a stack is walked into");
        assert_eq!((lo, hi), ([3.0, 10.0, -4.0], [4.0, 10.0 + height, -3.0]), "{left} hay");
        let (_, aimed) = crate::geometry::block_target_box(stack, 3, 10, -4).expect("a stack is aimed at");
        assert_eq!(aimed[1], 10.0 + height, "the outline of {left} hay is not where it is drawn");
        let mut boxes = Vec::new();
        crate::geometry::for_each_block_box(stack, 3, 10, -4, |_, _, _| BLOCK_AIR, |lo, hi| boxes.push((lo, hi)));
        assert_eq!(boxes, [(lo, hi)], "the world-aware collider disagrees with the lone box at {left} hay");
        assert_eq!(is_partial(stack), left < HAYSTACK_HOLDS);
    }
}

#[test]
fn an_eaten_haystack_is_not_a_drift_to_be_thickened_merged_or_held_up() {
    // A stack short of its top by what a flock ate is not room for more
    // hay: `adds_to_its_layers` keeps it out of the layer economy.
    let half = haystack_holding(HAYSTACK_HOLDS / 2);
    let full = haystack_holding(HAYSTACK_HOLDS);
    assert!(is_partial(half));
    assert!(!is_loose_layer(half), "an eaten stack was read as a drift");
    assert_eq!(layer_placement(half, full), None, "a whole stack sent into a half one was a free thicken");
    assert_eq!(merge_layers(half, half), None, "two eaten stacks merged into hay neither held");
    assert_eq!(merge_layers(half, full), None);
    assert!(!needs_support(half), "a stack bitten to half began to want a floor a whole one did not");
    // ...and it is not a floor things are set on, as a drift is not: a
    // torch on it would stand on its cell's top, over the eaten eighths.
    assert!(!has_full_top(half));
    assert!(has_full_top(full));
    // ...but snow lies on it, lowered onto the hay that is left.
    assert_eq!(coating_rests_at(half), Some(0.5));
    assert_eq!(rest_drop(BLOCK_SNOW_COVER, half), 0.5);
    // What a stack gives back broken is still the hay in it.
    assert_eq!(block_drop_count(half), HAYSTACK_HOLDS / 2);
}
