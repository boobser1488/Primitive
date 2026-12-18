use super::*;

#[test]
fn every_row_is_reachable_and_unique() {
    // A duplicate id makes the second row dead, silently.
    for (i, block) in BLOCKS.iter().enumerate() {
        assert_eq!(
            definition(block.id).name,
            block.name,
            "row {i} ({}) is shadowed by an earlier one",
            block.name
        );
        assert_eq!(
            BLOCKS.iter().filter(|b| b.id == block.id).count(),
            1,
            "{} shares its id with another row",
            block.name
        );
        assert_ne!(block.name, "?", "'?' is the placeholder's name");
    }
}

#[test]
fn an_unknown_id_answers_inertly_rather_than_panicking() {
    // Ids arrive over a socket, so this is reachable from outside. A kind
    // no row has: the ten bits of a kind all set. (60 000 was this once,
    // and is a fir twig with bits the wood field owns since kinds are ten
    // bits -- an id `types::is_known_block` refuses, which is where a
    // socket's ids are judged.)
    let unknown = crate::types::KIND_MASK;
    let nonsense = definition(unknown);
    assert_eq!(nonsense.name, "?");
    assert_eq!(nonsense.hardness, None);
    assert!(!nonsense.placeable);
    assert!(!is_defined(unknown));
    assert!(!crate::types::is_known_block(60_000));
}

#[test]
fn a_row_is_self_consistent() {
    for block in BLOCKS {
        assert!(block.opacity <= 15, "{}: opacity is 0..15", block.name);
        assert!(block.emission <= 15, "{}: emission is 0..15", block.name);
        assert!(block.weight >= 0.0, "{}: negative weight", block.name);
        assert!(block.drag > 0.0, "{}: drag stops you dead", block.name);
        // Grip scales friction *and* acceleration, so zero is a
        // surface a player can neither speed up nor slow down on --
        // which is not ice, it is a conveyor belt with no way off.
        // Above one is the other end: a floor that stops you faster
        // than stopping.
        assert!(
            block.grip > 0.0 && block.grip <= 1.0,
            "{}: grip is 0..1, exclusive of 0",
            block.name
        );
        // A tier on a block nothing can break is a rule that never
        // fires -- it reads as "this needs a bronze pick" and means
        // "this never gives way to anything".
        if block.needs != Tier::Hand {
            assert!(
                block.hardness.is_some(),
                "{}: needs a {:?} tool and then cannot be broken by one",
                block.name,
                block.needs
            );
        }
        // A tool is a thing you hold, not a thing you dig.
        if block.tool.is_some() {
            assert_eq!(block.shape, Shape::Item, "{}: a tool is an item", block.name);
            assert_eq!(block.hardness, None, "{}: a tool is not mined", block.name);
            assert!(!block.placeable, "{}: a tool is not placed", block.name);
        }
        if block.matter == Matter::Liquid {
            assert!(!block.placeable, "{}: a liquid is not placed", block.name);
            // Water itself is not mined. What stands in it is: a stem
            // of kelp is liquid by its row (`types::BLOCK_KELP`) and
            // is still a plant a player cuts, and a kelp forest that
            // could not be cut would be scenery with a drop table.
            if !crate::types::stands_in_water(block.id) {
                assert_eq!(block.hardness, None, "{}: a liquid is not mined", block.name);
            } else if crate::types::is_branch(block.id) {
                // ...and drowned wood is wood (`types::BLOCK_DROWNED_BOUGH`):
                // a snag's foot asks the axe a standing bough asks,
                // whether or not a pool stands round it.
                assert!(block.hardness.is_some(), "{}: a snag in a pool that cannot be cut", block.name);
            } else {
                assert!(block.hardness.is_some(), "{}: a plant in the sea that cannot be cut", block.name);
                assert_eq!(block.needs, Tier::Hand, "{}: a tool gate on something under water", block.name);
            }
        }
    }
}

#[test]
fn nothing_needs_a_tool_that_cannot_be_made() {
    // The rule that keeps `Tier`'s unused upper rungs honest. Copper,
    // bronze and iron are still in the enum because the metals are
    // still in the game, but nothing is made of them yet -- so a
    // block asking for one of those tiers is a block nobody can ever
    // open, which is the difference between a locked door and a
    // painted one.
    //
    // This is not a check that some tool exists somewhere: it is a
    // check that a tool exists *for that kind of work*. A row saying
    // "rock, bronze tier" would pass a tier-only test and still be
    // unbreakable, because the only bronze thing in the game would be
    // an ingot.
    for block in BLOCKS {
        if block.needs == Tier::Hand {
            continue;
        }
        let opened_by = BLOCKS.iter().find(|tool| {
            tool.tool.is_some_and(|tier| tier >= block.needs)
                && (block.work == Work::Any || tool.work == block.work)
        });
        assert!(
            opened_by.is_some(),
            "{} needs a {:?} tool for {:?} and no such tool exists",
            block.name,
            block.needs,
            block.work
        );
    }
}

#[test]
fn every_age_is_a_knife_an_axe_and_a_pick() {
    // The shape of the whole tool tree, in one assertion: **each
    // tier is a knife, an axe and a pick.**
    //
    // A tier missing one of the three is a tier a player cannot
    // actually live in -- a bronze age with no bronze knife means
    // going back to a flint one to cut grass, which reads as the
    // metal being unfinished rather than as a choice.
    //
    // **This used to say "and nothing else", and copper broke it.**
    // The argument for the closed set was that a fourth tool in one
    // tier is something the other ages cannot answer, which is how a
    // set quietly becomes a ladder again -- and that argument is
    // about *gates*: a fourth kind of work that only copper could
    // open would shut the other ages out of it. A shovel opens
    // nothing. Loose ground is `Work::Any` and always was; the
    // shovel is twice as quick at it and no other tool got slower
    // (see `types::break_seconds_with`). So the copper age has four
    // tools and every other age can still do everything, which is
    // the property that mattered.
    //
    // What is genuinely unfinished is that there is no bronze or
    // iron shovel, and an iron pick out-digs a copper shovel on
    // soil -- 6.0 against 2.4 doubled. The shovel is a copper-age
    // convenience until somebody draws the other two.
    let tools: Vec<&BlockDef> = BLOCKS.iter().filter(|b| b.tool.is_some()).collect();
    for tier in [Tier::Flint, Tier::Copper, Tier::Bronze, Tier::Iron] {
        let of_tier: Vec<&&BlockDef> =
            tools.iter().filter(|t| t.tool == Some(tier)).collect();
        for kind in [Work::Stone, Work::Wood, Work::Plant] {
            assert_eq!(
                of_tier.iter().filter(|t| t.work == kind).count(),
                1,
                "{tier:?}: {kind:?} is not the work of exactly one tool"
            );
        }
    }
    // Twelve rungs of the ladder, the two lashed stone tools below
    // the first rung -- a `Tier::Stone` axe and pick that a knife
    // does not join, because a knife is flint and flint is knapped,
    // not lashed -- and the one tool that is not a rung of anything.
    assert_eq!(
        tools.iter().filter(|t| t.work != Work::Ground).count(),
        14,
        "four ages of three tools, and the lashed stone age of two"
    );
    assert_eq!(
        tools.iter().filter(|t| t.tool == Some(Tier::Stone)).count(),
        2,
        "the lashed stone age is an axe and a pick"
    );
    assert_eq!(
        tools.iter().filter(|t| t.work == Work::Ground).count(),
        1,
        "more than one shovel, and this test has a claim to make about it"
    );
    for tool in &tools {
        assert_ne!(tool.work, Work::Any, "{} is a tool for nothing", tool.name);
        assert_ne!(tool.tool, Some(Tier::Hand), "{} is a tier that is no tier", tool.name);
    }
}

#[test]
fn a_higher_tier_is_faster_and_never_slower() {
    // What a rung is *worth*, checked rather than assumed. The
    // numbers live in `Tier::speed` and are easy to edit into an
    // ordering that says a bronze pick is worse than a copper one,
    // which no test elsewhere would notice.
    let ladder = [Tier::Hand, Tier::Stone, Tier::Flint, Tier::Copper, Tier::Bronze, Tier::Iron];
    for pair in ladder.windows(2) {
        assert!(
            pair[1].speed() > pair[0].speed(),
            "{:?} is not faster than {:?}",
            pair[1],
            pair[0]
        );
    }
}

#[test]
fn a_lashed_axe_cuts_brush_and_a_wedged_one_fells_a_tree() {
    // The whole of what the wedge buys, stated against the table: a
    // stone head lashed to a haft is faster than fingers on deadfall
    // and turf and cannot touch a standing trunk or living rock;
    // drive the same head down a split haft, pin it with two pegs,
    // and the trunk comes down and the rock opens. If a lashed tool
    // ever fells a tree, the row between the two is decoration.
    use crate::types::{
        break_seconds_with, is_breakable_with, oriented, Axis, BLOCK_DIRT, BLOCK_WEDGED_AXE,
        BLOCK_WEDGED_PICKAXE, BLOCK_LOG, BLOCK_STONE, BLOCK_STONE_AXE, BLOCK_STONE_PICKAXE, BLOCK_COBBLESTONE,
    };
    let deadfall = oriented(BLOCK_LOG, Axis::X);
    assert!(!is_breakable_with(BLOCK_LOG, Some(BLOCK_STONE_AXE)), "a lashed axe felled a tree");
    assert!(is_breakable_with(BLOCK_LOG, Some(BLOCK_WEDGED_AXE)), "a wedged axe cannot fell a tree");
    assert!(
        break_seconds_with(deadfall, Some(BLOCK_STONE_AXE)).unwrap()
            < break_seconds_with(deadfall, None).unwrap(),
        "a lashed axe is no better than hands on deadfall"
    );
    assert!(!is_breakable_with(BLOCK_STONE, Some(BLOCK_STONE_PICKAXE)), "a lashed pick broke rock");
    assert!(is_breakable_with(BLOCK_STONE, Some(BLOCK_WEDGED_PICKAXE)), "a wedged pick cannot break rock");
    // **On broken stone, not on earth.** This said a lashed pick beat
    // hands on earth, and that was the rule by which an iron pick dug a
    // field faster than a shovel (`types::trade_of`): the ground is the
    // shovel's work, and a pick there is a hand. A cobble is the pick's.
    assert!(
        break_seconds_with(BLOCK_COBBLESTONE, Some(BLOCK_STONE_PICKAXE)).unwrap()
            < break_seconds_with(BLOCK_COBBLESTONE, None).unwrap(),
        "a lashed pick is no better than hands on a cobble"
    );
    assert_eq!(
        break_seconds_with(BLOCK_DIRT, Some(BLOCK_STONE_PICKAXE)),
        break_seconds_with(BLOCK_DIRT, None),
        "a lashed pick digs earth faster than hands"
    );
    // ...and the wedged tool is the old flint tier exactly, so nothing
    // above it in the ladder moved when the rung was split in two.
    assert_eq!(definition(BLOCK_WEDGED_AXE).tool, Some(Tier::Flint));
    assert_eq!(definition(BLOCK_WEDGED_PICKAXE).tool, Some(Tier::Flint));
    assert_eq!(definition(BLOCK_STONE_AXE).tool, Some(Tier::Stone));
    assert_eq!(definition(BLOCK_STONE_PICKAXE).tool, Some(Tier::Stone));
}

#[test]
fn only_things_that_are_picked_leave_anything_behind() {
    // `leaves_behind` is the one field that makes breaking a block
    // not empty its cell, and every entry on this list is a rule the
    // client's prediction has to know about -- which the player
    // otherwise sees as a block that flickers back. So the list is
    // written down here, and adding to it is a decision somebody
    // has to make in this test first.
    //
    // Two now, and they are the same idea twice: a thing you *pick*
    // -- berries off a bush, an apple out of a canopy -- leaves the
    // plant standing, and the plant grows the crop back
    // (`types::ripens_into`). That is what makes a hedgerow and an
    // orchard places to come back to rather than places to strip.
    let residues: Vec<&str> = BLOCKS
        .iter()
        .filter(|b| b.leaves_behind.is_some())
        .map(|b| b.name)
        .collect();
    // ...and three now: a robbed nest is the same idea in a tree.
    // What is picked is the eggs, what stays is the bowl of twigs,
    // and the bird lays in it again.
    // ...and four: a palm's coconuts are the apple's idea on a coast.
    // ...and six: the bilberry and the wild strawberry are the bush's idea
    // on a forest floor and at its edge.
    // ...and seven: the dog rose is the bush's idea in winter.
    // ...and eight: the cloudberry is the bilberry's idea in the tundra.
    assert_eq!(
        residues,
        [
            "palm_coconuts",
            "apple_leaves_fruit",
            "berry_bush",
            "nest_eggs",
            "bilberry",
            "strawberry",
            "rosehip_bush",
            "cloudberry"
        ]
    );
    // ...and what each leaves has to be a real block of the same
    // shape that can stand where it did, or picking would put a hole
    // in the world.
    for picked in [
        BLOCK_BERRY_BUSH,
        BLOCK_APPLE_LEAVES_FRUIT,
        BLOCK_NEST_EGGS,
        BLOCK_PALM_COCONUTS,
        BLOCK_BILBERRY,
        BLOCK_STRAWBERRY,
        BLOCK_ROSEHIP_BUSH,
        BLOCK_CLOUDBERRY,
    ] {
        let bare = definition(picked).leaves_behind.expect("checked above");
        assert_eq!(definition(bare).shape, definition(picked).shape);
        assert!(
            definition(bare).hardness.is_some(),
            "{} cannot be removed once picked",
            definition(bare).name
        );
        // ...and it has to grow back, or picking it is stripping it
        // with extra steps.
        assert_eq!(crate::types::ripens_into(bare), Some(picked));
    }
}
