use super::*;

#[test]
fn what_cannot_be_broken_is_a_short_and_deliberate_list() {
    // A solid block with no break time is one the player can aim at
    // and swing at forever, so each one has to be a decision rather
    // than an oversight. Rock, ore and standing timber are the
    // decision. Cobblestone is not on the list because it is loose
    // rock you stacked yourself, and a fallen log is not because
    // gathering deadfall is picking something up.
    //
    // The list grew when ore did, and that is the *point* of ore:
    // every entry on it is now something a tool opens rather than
    // something nothing opens -- see the next test, which checks
    // exactly that.
    let unbreakable: Vec<&str> = ALL_BLOCK_IDS
        .iter()
        .filter(|&&(id, _)| is_collidable(id) && break_seconds(id).is_none())
        .map(|&(_, name)| name)
        .collect();
    assert_eq!(
        unbreakable,
        [
            "stone",
            "log",
            "birch_log",
            "coal_ore",
            "copper_ore",
            "tin_ore",
            "iron_ore",
            // ...and the three rocks under the soil, each a tool's job:
            // flint for sandstone and limestone, copper for granite.
            "sandstone",
            "limestone",
            "granite",
            "travertine",
            // ...and slag laid as a wall, which is glassy stone and a
            // pick's work like the rock it was smelted out of. See
            // `BLOCK_SLAG`.
            "slag",
            // ...and the rusty cap over a lode, a rotten rock but a rock:
            // a pick's work. See `BLOCK_GOSSAN`.
            "gossan",
            // ...and the floor of the world, which needs bronze.
            "basalt",
            // ...and the thick piece of an experimental tree, which is
            // a standing trunk by another name. See `BLOCK_BOUGH`.
            "bough",
            // ...and the two stones of a reef, which are limestone in
            // colour and want limestone's pick. See `BLOCK_BRAIN_CORAL`.
            "brain_coral",
            "fire_coral",
            // ...and a piece of a palm's trunk, which is a bough in
            // every rule but its bark. See `BLOCK_PALM_TRUNK`.
            "palm_trunk",
            // ...and a drowned snag in a swamp pool, a bough that stands
            // in water: timber, and an axe's. See `BLOCK_DROWNED_BOUGH`.
            "drowned_bough",
            // ...and the fir's and the saxaul's standing trunks, which are
            // the oak's in every rule. See `BLOCK_FIR_LOG`.
            "fir_log",
            "saxaul_log",
            // ...and the ten rocks `ground` added, each a tool's job as
            // the older three are -- flint, copper or bronze by its row.
            "shale",
            "chalk",
            "dolomite",
            "marble",
            "quartzite",
            "gneiss",
            "diorite",
            "gabbro",
            "andesite",
            "tuff",
            // ...and the pine's and the willow's trunks, the oak's again.
            "pine_log",
            "willow_log",
            // ...and every other bark's bough, a standing trunk as the
            // oak's bough is. See `OWN_BARK`.
            "fir_bough",
            "saxaul_bough",
            "pine_bough",
            "willow_bough",
            // ...and the anvil, the one workshop that wants a pick. A
            // slab of cast bronze on a stump is not a bench you lift.
            // See `BLOCK_ANVIL`.
            "anvil",
        ]
    );
}

#[test]
fn everything_hands_cannot_open_is_opened_by_some_tool() {
    // The rule that keeps the list above from being a list of dead
    // ends: a block hands cannot break has to be reachable with
    // *some* tool in the game, or it is scenery.
    //
    // There is no longer an exception. Standing timber used to be
    // one -- unbreakable by anything, because the only tool was a
    // pick -- and the axe is what closed it. Every solid block in
    // the world now comes apart for somebody.
    //
    // **Every tool in the game, not only the flint three.** Iron ore
    // asks for copper now, so a list of flint tools would report the
    // one deliberately gated block in the world as scenery -- which
    // is the opposite of what this test is for. Reading the block
    // table also means a tool added later is covered without anybody
    // remembering to add it here.
    let tools: Vec<BlockId> = crate::blocks::BLOCKS
        .iter()
        .filter(|b| b.tool.is_some())
        .map(|b| b.id)
        .collect();
    for &(id, name) in ALL_BLOCK_IDS {
        if !is_collidable(id) || break_seconds(id).is_some() {
            continue;
        }
        assert!(
            tools.iter().any(|&t| is_breakable_with(id, Some(t))),
            "{name} cannot be broken by anything at all"
        );
    }
}

#[test]
fn a_shovel_digs_loose_ground_twice_as_fast_and_rock_not_at_all() {
    // The whole of what a shovel is, in one test, because it is the
    // one tool in the game whose value is a *speed* rather than a
    // gate -- see `BLOCK_COPPER_SHOVEL`.
    //
    // Both halves matter. Twice as fast is the reason to carry one;
    // no use on rock is the reason it is not simply a better pick.
    for loose in [BLOCK_DIRT, BLOCK_SAND, BLOCK_GRAVEL, BLOCK_SNOW, BLOCK_ASH] {
        let with_shovel = break_seconds_with(loose, Some(BLOCK_COPPER_SHOVEL))
            .unwrap_or_else(|| panic!("{} cannot be dug at all", block_name(loose)));
        let by_hand = break_seconds(loose)
            .unwrap_or_else(|| panic!("{} cannot be dug by hand", block_name(loose)));
        let copper = crate::blocks::Tier::Copper.speed() / crate::blocks::Tier::Hand.speed();
        assert!(
            (by_hand / with_shovel - 2.0 * copper).abs() < 1e-3,
            "{}: a copper shovel is {:.2} times a hand, not twice copper's {copper:.2}",
            block_name(loose),
            by_hand / with_shovel
        );
        // **A pick digs it as a hand does.** This used to say the
        // opposite -- a pick dug soil at its own tier, "the promise that
        // made a shovel safe to add" -- and the promise was the bug: an
        // iron pick out-dug a copper shovel, so the shovel was the pick's
        // poor relation rather than the tool for the ground. See
        // `types::trade_of`.
        assert_eq!(
            break_seconds_with(loose, Some(BLOCK_COPPER_PICKAXE)),
            Some(by_hand),
            "a pick digs {} faster than a hand",
            block_name(loose)
        );
    }
    // A shovel is no use on rock, and no use on a standing trunk.
    assert!(
        !is_breakable_with(BLOCK_STONE, Some(BLOCK_COPPER_SHOVEL)),
        "a shovel opens rock"
    );
    assert_eq!(
        break_seconds_with(BLOCK_LOG, Some(BLOCK_COPPER_SHOVEL)),
        break_seconds_with(BLOCK_LOG, None),
        "a shovel fells a tree faster than a fist"
    );
    // ...and no other tool of the same metal is any use in a hole: the
    // ground is the shovel's work and nobody else's.
    for tool in [BLOCK_COPPER_AXE, BLOCK_COPPER_KNIFE] {
        assert_eq!(
            break_seconds_with(BLOCK_DIRT, Some(tool)),
            break_seconds(BLOCK_DIRT),
            "{} digs faster than a hand",
            block_name(tool)
        );
    }
}

#[test]
fn both_hoes_till_and_nothing_else_does() {
    // `is_implement` is what the server asks before turning turf
    // into a field, and it is a list precisely so that a second hoe
    // cannot be forgotten -- which is exactly the bug a copper hoe
    // that tilled nothing would have been.
    assert!(is_implement(BLOCK_HOE), "the flint hoe stopped tilling");
    assert!(is_implement(BLOCK_COPPER_HOE), "the copper hoe does not till");
    for not_a_hoe in [
        BLOCK_COPPER_SHOVEL,
        BLOCK_COPPER_AXE,
        BLOCK_COPPER_KNIFE,
        BLOCK_COPPER_HOE_HEAD,
        BLOCK_DIRT,
    ] {
        assert!(
            !is_implement(not_a_hoe),
            "{} tills a field",
            block_name(not_a_hoe)
        );
    }
    // The metal is the whole reason to make one: a flint blade
    // lashed to a stick is what breaks first in a field.
    assert!(
        tool_durability(BLOCK_COPPER_HOE) > tool_durability(BLOCK_HOE),
        "a copper hoe wears out no slower than a flint one"
    );
}

#[test]
fn each_tool_opens_its_own_work_and_nobody_elses() {
    // The set, stated as what is and is not possible. Every line is
    // a thing a player will try in their first hour.
    //
    // Bare hands: no rock, no ore, no standing tree.
    for block in [
        BLOCK_STONE,
        BLOCK_COAL_ORE,
        BLOCK_COPPER_ORE,
        BLOCK_TIN_ORE,
        BLOCK_IRON_ORE,
        BLOCK_LOG,
        BLOCK_BIRCH_LOG,
    ] {
        assert!(!is_breakable_with(block, None), "{} by hand", block_name(block));
    }
    // A flint pick opens rock and everything in it **except iron**,
    // which is the one place in the game where a tier is a gate
    // rather than a speed. That exception is the whole shape of the
    // metal age: copper is not a better pick, it is the only pick
    // that reaches the next material.
    for block in [
        BLOCK_STONE,
        BLOCK_COAL_ORE,
        BLOCK_COPPER_ORE,
        BLOCK_TIN_ORE,
    ] {
        assert!(
            is_breakable_with(block, Some(BLOCK_WEDGED_PICKAXE)),
            "{} with a glued pick",
            block_name(block)
        );
    }
    assert!(
        !is_breakable_with(BLOCK_IRON_ORE, Some(BLOCK_WEDGED_PICKAXE)),
        "flint opens iron ore, so copper is a formality"
    );
    assert!(
        is_breakable_with(BLOCK_IRON_ORE, Some(BLOCK_COPPER_PICKAXE)),
        "copper does not open iron ore, which is the only thing it is for"
    );
    // ...and it is still miserable with copper. The gate is a gate;
    // what makes iron a material rather than an expedition is bronze.
    let iron = break_seconds_with(BLOCK_IRON_ORE, Some(BLOCK_COPPER_PICKAXE)).unwrap();
    let stone = break_seconds_with(BLOCK_STONE, Some(BLOCK_COPPER_PICKAXE)).unwrap();
    assert!(iron > stone * 2.0, "iron ore should punish a soft edge");
    let with_bronze = break_seconds_with(BLOCK_IRON_ORE, Some(BLOCK_BRONZE_PICKAXE)).unwrap();
    assert!(with_bronze < iron * 0.75, "bronze does not repay the alloying");

    // The axe opens standing timber, and only the axe does.
    for wood in [BLOCK_LOG, BLOCK_BIRCH_LOG] {
        assert!(
            is_breakable_with(wood, Some(BLOCK_WEDGED_AXE)),
            "{} with an axe",
            block_name(wood)
        );
        for wrong in [BLOCK_WEDGED_PICKAXE, BLOCK_FLINT_KNIFE] {
            assert!(
                !is_breakable_with(wood, Some(wrong)),
                "{} felled by a {}",
                block_name(wood),
                block_name(wrong)
            );
        }
    }
    // ...and the pick is no use on a tree, nor the axe on a rock. Not
    // *slower* -- no use at all. A swing that achieves something
    // eventually would make the tools a tax rather than a choice.
    assert!(!is_breakable_with(BLOCK_STONE, Some(BLOCK_WEDGED_AXE)));
    assert!(!is_breakable_with(BLOCK_STONE, Some(BLOCK_FLINT_KNIFE)));

    // The knife is the odd one: what it opens, hands already could.
    // What it buys is speed on growing things, and nothing else does.
    for plant in [BLOCK_TALL_GRASS, BLOCK_LEAVES, BLOCK_BIRCH_LEAVES] {
        let by_hand = break_seconds(plant).unwrap();
        let cut = break_seconds_with(plant, Some(BLOCK_FLINT_KNIFE)).unwrap();
        assert!(cut < by_hand, "{} is no faster with a knife", block_name(plant));
        assert_eq!(
            break_seconds_with(plant, Some(BLOCK_WEDGED_PICKAXE)),
            Some(by_hand),
            "{} gave way to a pickaxe",
            block_name(plant)
        );
    }

    // Work nobody needs a tool for is still one trade's work, and only
    // that trade's tool is better at it than a hand (`types::trade_of`):
    // sawn wood is the axe's and broken stone the pick's. **It used to
    // take the tier from any of them -- "a haft is a haft"** -- and then
    // the best pick was the best tool for every plank and every hole in
    // the game.
    let planks = break_seconds(BLOCK_PLANKS).unwrap();
    assert!(break_seconds_with(BLOCK_PLANKS, Some(BLOCK_WEDGED_AXE)).unwrap() < planks, "an axe is no help on a board");
    assert_eq!(break_seconds_with(BLOCK_PLANKS, Some(BLOCK_WEDGED_PICKAXE)), Some(planks), "a pick saws a board");
    let cobble = break_seconds(BLOCK_COBBLESTONE).unwrap();
    assert!(break_seconds_with(BLOCK_COBBLESTONE, Some(BLOCK_WEDGED_PICKAXE)).unwrap() < cobble, "a pick is no help on a cobble");
    assert_eq!(break_seconds_with(BLOCK_COBBLESTONE, Some(BLOCK_WEDGED_AXE)), Some(cobble), "an axe breaks stone");
    // None of the three is any better than a hand in a hole.
    for tool in [BLOCK_WEDGED_PICKAXE, BLOCK_WEDGED_AXE, BLOCK_FLINT_KNIFE] {
        assert_eq!(
            break_seconds_with(BLOCK_DIRT, Some(tool)),
            break_seconds(BLOCK_DIRT),
            "{} digs a hole faster than a hand",
            block_name(tool)
        );
    }
}

#[test]
fn an_iron_pick_is_no_faster_than_a_hand_on_earth_sand_or_boards_and_fastest_on_rock() {
    // The owner's report, as it was: «кирка для камня и породы, а не
    // земли и дерева» -- an iron pick went through soil, sand and a plank
    // floor at iron's speed. It is a hand there now, and still the
    // fastest thing in the game on what it is for.
    for block in [BLOCK_DIRT, BLOCK_SAND, BLOCK_GRAVEL, BLOCK_CLAY, BLOCK_PLANKS] {
        assert_eq!(
            break_seconds_with(block, Some(BLOCK_IRON_PICKAXE)),
            break_seconds(block),
            "an iron pick is faster than a hand on {}",
            block_name(block)
        );
    }
    let stone = break_seconds_with(BLOCK_STONE, Some(BLOCK_IRON_PICKAXE)).unwrap();
    assert!(stone < break_seconds_with(BLOCK_STONE, Some(BLOCK_COPPER_PICKAXE)).unwrap());
    // The axe takes the boards and the shovel the ground.
    assert!(break_seconds_with(BLOCK_PLANKS, Some(BLOCK_IRON_AXE)).unwrap() < break_seconds(BLOCK_PLANKS).unwrap());
    assert!(break_seconds_with(BLOCK_SAND, Some(BLOCK_COPPER_SHOVEL)).unwrap() < break_seconds(BLOCK_SAND).unwrap());
}

#[test]
fn a_tool_is_not_a_block() {
    for pick in [BLOCK_WEDGED_PICKAXE, BLOCK_WEDGED_AXE, BLOCK_FLINT_KNIFE] {
        assert!(is_item(pick), "{} is not an item", block_name(pick));
        assert!(!is_placeable(pick));
        assert!(!is_collidable(pick));
        // Holding one does not make you better at holding it.
        assert_eq!(break_seconds_with(pick, Some(pick)), None);
    }
    // Anything that is not a tool digs like a bare hand, including a
    // pocketful of dirt.
    assert_eq!(
        break_seconds_with(BLOCK_DIRT, Some(BLOCK_SAND)),
        break_seconds(BLOCK_DIRT)
    );
}

#[test]
fn smelting_and_alloying_have_recipes_that_lead_somewhere() {
    // Every ore has to end up as something, or digging it is a
    // hobby. Checked as a chain rather than recipe by recipe: ore ->
    // ingot -> pick, with coal in the middle, is the actual claim.
    use crate::crafting::RECIPES;
    let makes = |output: BlockId| RECIPES.iter().find(|r| r.output.0 == output);
    for (ore, ingot) in [
        (BLOCK_COPPER_ORE, BLOCK_COPPER_INGOT),
        (BLOCK_TIN_ORE, BLOCK_TIN_INGOT),
        (BLOCK_IRON_ORE, BLOCK_IRON_INGOT),
    ] {
        let recipe = makes(ingot).expect("no smelting recipe");
        // **Followed back rather than looked up.** Iron does not
        // come out of its ore in one step any more -- the shaft
        // yields a bloom and the bloom is worked down to metal (see
        // `crafting`'s bloomery rows) -- so what this checks is that
        // the ore is somewhere *behind* the ingot, however many
        // steps back that is.
        let mut behind: Vec<BlockId> =
            recipe.inputs.iter().map(|&(b, _)| b).collect();
        let mut reached = false;
        for _ in 0..4 {
            if behind.contains(&ore) {
                reached = true;
                break;
            }
            behind = behind
                .iter()
                .filter_map(|&b| makes(b))
                .flat_map(|r| r.inputs.iter().map(|&(b, _)| b))
                .collect();
        }
        assert!(reached, "{} does not lead back to its ore", block_name(ingot));
        assert!(
            recipe.inputs.iter().any(|&(b, _)| b == BLOCK_COAL),
            "{} is smelted without fuel",
            block_name(ingot)
        );
    }
    let bronze = makes(BLOCK_BRONZE_INGOT).expect("no bronze");
    assert!(bronze.inputs.iter().any(|&(b, _)| b == BLOCK_COPPER_INGOT));
    assert!(bronze.inputs.iter().any(|&(b, _)| b == BLOCK_TIN_INGOT));
    // The chain now stops at the ingot: nothing is forged. What the
    // test still insists on is that every *tool* can be made, which
    // is the half a player cannot do without.
    for tool in [BLOCK_WEDGED_PICKAXE, BLOCK_WEDGED_AXE, BLOCK_FLINT_KNIFE] {
        assert!(makes(tool).is_some(), "{} cannot be made", block_name(tool));
    }
}

#[test]
fn digging_is_something_you_spend_time_on() {
    // Nothing is instant, and nothing takes so long that a player
    // would think the game had stopped responding. Five seconds was
    // the limit of what read as work rather than as a hang; the player
    // asked for every block to take twice as long (`work_slowdown`),
    // and ten is that limit doubled -- the bar is moving the whole
    // time, which is what separates slow work from a frozen game.
    for &(id, name) in ALL_BLOCK_IDS {
        let Some(seconds) = break_seconds(id) else { continue };
        assert!(seconds > 0.0, "{name} breaks instantly");
        assert!(seconds <= 10.0, "{name} takes {seconds}s by hand");
    }
    // Picking something up off the ground is not digging.
    assert!(break_seconds(BLOCK_PEBBLE).unwrap() < 0.5);
    assert!(break_seconds(BLOCK_STICK).unwrap() < 0.5);
}

#[test]
fn liquids_and_air_are_not_mineable() {
    assert!(break_seconds(BLOCK_AIR).is_none());
    assert!(break_seconds(BLOCK_WATER).is_none());
    assert!(block_drop(BLOCK_AIR).is_none());
    assert!(block_drop(BLOCK_WATER).is_none());
}

#[test]
fn worked_wood_takes_longer_than_dirt_which_takes_longer_than_leaves() {
    // The ordering is the whole point of having hardness at all.
    // Stone used to be the top of that scale and is now off it
    // entirely.
    let dirt = break_seconds(BLOCK_DIRT).unwrap();
    let planks = break_seconds(BLOCK_PLANKS).unwrap();
    let leaves = break_seconds(BLOCK_LEAVES).unwrap();
    assert!(planks > dirt, "worked wood should be slower than dirt");
    assert!(dirt > leaves, "dirt should be slower than leaves");
    assert!(break_seconds(BLOCK_STONE).is_none(), "stone needs a tool");
}

#[test]
fn grass_and_stone_drop_something_else() {
    assert_eq!(block_drop(BLOCK_GRASS), Some(BLOCK_DIRT));
    assert_eq!(block_drop(BLOCK_STONE), Some(BLOCK_COBBLESTONE));
    // A trunk gives the same log, green off the stump (`wood::green`).
    assert_eq!(block_drop(BLOCK_LOG), Some(crate::wood::green(BLOCK_LOG)));
}

#[test]
fn every_drop_is_something_you_can_put_back_or_use() {
    // A drop that can neither be placed nor spent is an item that
    // can only accumulate, which reads as a bug the first time a
    // player tries to use it. An item is allowed to be unplaceable
    // -- that is what makes it an item -- but then a recipe has to
    // want it, or it is the same dead weight by another name.
    for &(id, name) in ALL_BLOCK_IDS {
        let Some(drop) = block_drop(id) else { continue };
        if is_item(drop) {
            // **The exception list is gone.** Bronze and iron used
            // to be smelted and then wait, because the tools they
            // fed had been taken out; the nine metal tools are what
            // closed that. See the matching note in
            // `crafting::tests::every_recipe_is_made_of_real_blocks`.
            //
            // Food counts as spent, because eating is spending: a
            // handful of berries no recipe wants is not dead weight,
            // it is dinner.
            if crate::food::is_food(drop) {
                continue;
            }
            // ...and the two categories 1.7 added, on the same
            // terms. A garment is spent by being worn -- it stops
            // blows until it is gone -- and a jug is spent by being
            // drunk from. Neither is an ingredient and neither is
            // dead weight, which is the distinction this test is
            // actually about.
            if crate::equipment::is_wearable(drop) || is_vessel(drop) {
                continue;
            }
            // ...and what the rack turns into something else is
            // spent by being hung up: a hide is cured, not crafted,
            // now that no haft asks for a strip of it. Fuel is spent
            // by being burned: a brick of dried peat goes into a
            // hearth, not a recipe.
            if crate::rack::cures_into(drop).is_some() || crate::hearth::is_fuel(drop) {
                continue;
            }
            // ...and an implement, which is spent on the world: a
            // hoe on turf, a peg into a joint. Same category as the
            // garment above -- used rather than crafted with -- and
            // the reason it is `is_implement` rather than a name
            // here is that the list lives in one place.
            if is_implement(drop) {
                continue;
            }
            // ...and a dressing, which is spent on a wound: a bandage
            // picked back up is still a bandage waiting for a cut. See
            // `injury::Treatment`.
            if crate::injury::Treatment::of(drop).is_some() {
                continue;
            }
            // ...and a raft, which is spent on the water: it is put
            // down as a boat, not as a block, and breaking one gives it
            // back to be launched again.
            if block_kind(drop) == crate::types::BLOCK_RAFT {
                continue;
            }
            // ...and bait, which is spent on the hook: a worm is eaten
            // by the fish that takes it (`fishing::Bait`), which is the
            // garment's bargain again -- used rather than crafted with.
            if crate::fishing::Bait::of_block(drop).is_some() {
                continue;
            }
            // ...and the dairy's, which are spent at a barrel: a jug of
            // milk poured into it, rennet put in it (`dairy::at_barrel`).
            if matches!(block_kind(drop), crate::types::BLOCK_JUG_MILK | crate::types::BLOCK_RENNET) {
                continue;
            }
            // ...and an instrument, which is read in the hand
            // (`is_instrument`): a compass is spent on nothing.
            if is_instrument(drop) {
                continue;
            }
            // ...and tack, which is put on a horse (`is_tack`).
            if is_tack(drop) {
                continue;
            }
            // ...and daub and cob, which are laid into a wall rather than
            // crafted with (`build::is_laid`).
            if crate::build::is_laid(drop) {
                continue;
            }
            // ...and a half-dried sod of peat, which nothing is made
            // from because it is not finished: it is set down again to
            // finish drying (`BLOCK_DRYING_PEAT`).
            if block_kind(drop) == crate::types::BLOCK_DRYING_PEAT {
                continue;
            }
            // ...and a must or a young cheese, for the same reason: it is
            // not finished, and what finishes it is time (`ferment`).
            if crate::ferment::is_working(drop) {
                continue;
            }
            // ...and what is set on the ground and left to work there: a
            // snare, a pit's cover, a salt pan (`snare`, `pitfall`,
            // `saltpan`) -- spent by the world, as a hoe is.
            if crate::snare::is_snare(drop) || crate::saltpan::is_pan(drop) || block_kind(drop) == BLOCK_PIT_COVER {
                continue;
            }
            // ...and a sealed jug, which is opened rather than made into
            // anything: what comes out of it is the jug it was (`seal`).
            if crate::seal::is_sealed(drop) {
                continue;
            }
            // ...and a dye, which is worked into a garment in the pack rather
            // than crafted with (`dye::apply`).
            if crate::dye::Dye::of_paste(drop).is_some() {
                continue;
            }
            assert!(
                crate::crafting::RECIPES
                    .iter()
                    .any(|r| r.inputs.iter().any(|&(block, _)| block == drop)),
                "{name} drops {}, which nothing can be made from",
                block_name(drop)
            );
            continue;
        }
        // ...and a hare carried whole, which is cut up in the pack rather than
        // made into anything (`carcass::carried_whole`, `butcher_in_pack`).
        if crate::carcass::carried_whole(drop) {
            continue;
        }
        // A block that cannot be set down is held to the item's rule: a
        // recipe has to want it. A shell or a starfish is a cell of water
        // with something in it, so it is never placed (a liquid is not),
        // and what it is spent on is lime.
        assert!(
            is_placeable(drop)
                || crate::crafting::RECIPES
                    .iter()
                    .any(|r| r.inputs.iter().any(|&(block, _)| block == drop)),
            "{name} drops {}, which can neither be placed nor made into anything",
            block_name(drop)
        );
    }
}

#[test]
fn an_item_has_no_place_in_the_world() {
    // The whole definition of `is_item`: carried, never a cell.
    assert!(is_item(BLOCK_FIBER));
    assert!(!is_placeable(BLOCK_FIBER));
    assert!(!is_collidable(BLOCK_FIBER));
    assert!(!is_opaque(BLOCK_FIBER));
    assert_eq!(break_seconds(BLOCK_FIBER), None);
    // ...but it is a real id, so the anti-cheat lets it into an
    // inventory and the client can draw it.
    assert!(is_known_block(BLOCK_FIBER));
    assert_ne!(block_name(BLOCK_FIBER), "unknown");
}

#[test]
fn pulling_up_grass_yields_fibre_rather_than_more_grass() {
    assert_eq!(block_drop(BLOCK_TALL_GRASS), Some(BLOCK_FIBER));
}
