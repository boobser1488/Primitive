//! Made in the hands, anywhere: `Station::Hands`. Most of the table.
//!
//! One line a recipe: `r(index, name, inputs, output)`, then `.returns(..)`
//! for what comes back and `.fails(..)` for a chance of nothing. The index
//! is the recipe's identity on the wire -- see `crafting::RECIPES` before
//! adding a row, which takes the next free one, never a used one.

use super::{r, Row};
use crate::types::*;

pub(super) const ROWS: &[Row] = &[
    // **Split with an axe, and only with one.** This row was a log into four
    // boards by bare hands -- the first thing a player did, before a flint
    // was knapped, and nobody has ever torn a trunk into boards with their
    // fingers. Now a log is split with wedges driven by an axe: a stone
    // axe is the cheapest that will do, a better one stands in for it
    // (`TOOL_LADDERS`), and every split wears it a point. The saw's six
    // boards ("sawn planks") are the metal age's answer to the same log.
    // The other woods' rows say the same.
    r(0, "planks", &[(BLOCK_LOG, 1), (BLOCK_STONE_AXE, 1)], (BLOCK_PLANKS, 4))
        .returns(&[(BLOCK_STONE_AXE, 1)]),

    // **Retired** (`crafting::RETIRED`), with every wood's beam after it:
    // six boards glued back into a whole log, which no glue does -- a log is
    // a tree, felled. It was six boards and not four because of the saw: a
    // log sawn is six ("sawn planks"), and while a beam took four back a saw
    // was a mill, two boards out of nothing every turn. With no beam at all
    // there is no loop to price, and `a_recipe_loop_cannot_multiply_blocks`
    // now says the stronger thing: nothing in the table makes a log.
    r(1, "beam", &[(BLOCK_PLANKS, 6)], (BLOCK_LOG, 1)),

    // The other way round from knapping: a block of cobble broken
    // back down into the stones it was made of.
    //
    // This slot used to make dressed stone out of cobble. Dressed
    // stone cannot be broken by hand any more, so making it was
    // handing the player a block they could place once and never
    // take back -- and the recipe kept its place in the list rather
    // than being removed, because the index into this table is a
    // recipe's identity on the wire.
    r(2, "split cobble", &[(BLOCK_COBBLESTONE, 1)], (BLOCK_PEBBLE, 3)),
    r(3, "mulch", &[(BLOCK_LEAF_HANDFUL, 4)], (BLOCK_DIRT, 1)),
    // "turf" is retired (`crafting::RETIRED`): earth and leaves are not a
    // living sod. Sod is cut with the earth under it.
    r(4, "turf", &[(BLOCK_DIRT, 2), (BLOCK_LEAF_HANDFUL, 2)], (BLOCK_GRASS, 1)),

    // **Sand is dug off a beach or a river bar, or crushed with a hammer.**
    // This row made three sand out of two cobbles by hand -- more sand than
    // stone, out of bare fingers. Crushing rock to grit is real and it is
    // slow, wasteful work: two cobbles to one sand, a hammer worn a point
    // each time, and the hammer is a mason's (`stone hammer`), so a player
    // inland without one still walks to the water for it.
    r(5, "sand", &[(BLOCK_COBBLESTONE, 2), (BLOCK_STONE_HAMMER, 1)], (BLOCK_SAND, 1))
        .returns(&[(BLOCK_STONE_HAMMER, 1)]),

    // The one recipe that turns a block into something that is not
    // one: a stick is drawn as a twig standing in its cell rather
    // than as a cube of wood. Cheap on purpose -- it is the
    // ingredient everything made of wood will want.
    r(6, "sticks", &[(BLOCK_PLANKS, 2)], (BLOCK_STICK, 4)),

    // **Cactus wood snapped into sticks** (`types::BLOCK_CACTUS_LOG`):
    // three, where two oak boards give four -- the ribs are hollow, and a
    // stick of them is half air. What makes a felled prickly pear worth
    // carrying home when it is not burnt where it fell.
    r(7, "cactus sticks", &[(BLOCK_CACTUS_LOG, 1)], (BLOCK_STICK, 3)),

    // **Retired** (`crafting::RETIRED`): eight fibres into a block of
    // earth. It was "the only way to get dirt without digging it", which
    // is exactly what was wrong with it -- string is not soil. Earth is dug.
    r(8, "thatch", &[(BLOCK_FIBER, 8)], (BLOCK_DIRT, 1)),

    // **Retired** (`crafting::RETIRED`): three fibres twisted back into a
    // rooted, living tuft. It was there so a field could be planted again,
    // and a meadow does that by itself -- bare earth beside sod grows over
    // and mown sod grows its grass back (the server's `growth`) -- and a
    // tuft to plant is dug out of a meadow with its root.
    r(9, "grass tuft", &[(BLOCK_FIBER, 3)], (BLOCK_TALL_GRASS | crate::garden::ROOTED_FRESH, 1)),

    // Four loose stones knapped into one block of cobble. The
    // earliest stone in the game: you can pick up enough to build
    // with before you have anything to mine with, which is what
    // makes the first few minutes something other than punching
    // trees.
    r(10, "knapped stone", &[(BLOCK_PEBBLE, 4)], (BLOCK_COBBLESTONE, 1)),

    // Fibre bound around a splinter of wood. The first thing in the
    // game made of two materials, and the reason to pick grass at
    // all before there is any rope to make.
    r(11, "bound sticks", &[(BLOCK_FIBER, 2), (BLOCK_PLANKS, 1)], (BLOCK_STICK, 3)),

    // **Retired** (`crafting::RETIRED`): two flints and two pebbles into
    // two blocks of cobble. Knapping takes stone *off* a flint; it never
    // presses loose stones into a block. Cobble comes out of rock with a
    // pick.
    r(12, "flint knapping", &[(BLOCK_FLINT, 2), (BLOCK_PEBBLE, 2)], (BLOCK_COBBLESTONE, 2)),

    // **The joined chest**: boards let into a pegged frame. This row
    // used to be eight planks by hand, which made a chest the thing a
    // player had before they had a knife; it is now the stone-age
    // chest of the furniture rows (see "---- furniture ----" below for
    // the whole argument), and the nailed one is at the end of the
    // table. Still dear on purpose -- a chest is what stops carrying
    // being a decision, and it should cost a tree and a morning's
    // flint to stop making it.
    r(13, "chest", &[(BLOCK_FRAME, 1), (BLOCK_PLANKS, 6), (BLOCK_PEG, 4)], (BLOCK_CHEST, 1)),

    // Gravel is mostly stone and partly flint, and sifting it is
    // how you get the flint out. Four shovelfuls for one nodule:
    // less than walking a stony shore and picking them up, which
    // is the point -- this is what you do when there is no shore.
    r(14, "sifted gravel", &[(BLOCK_GRAVEL, 4)], (BLOCK_FLINT, 1)),

    // Birch, which is a second wood rather than a variant of the first
    // (see `types::BLOCK_BIRCH_LOG`). Appended rather than filed beside
    // the oak recipes for the reason at the top of this list: the index
    // into it is a recipe's identity on the wire, so inserting in the
    // middle renames every recipe after it.
    r(15, "birch planks", &[(BLOCK_BIRCH_LOG, 1), (BLOCK_STONE_AXE, 1)], (BLOCK_BIRCH_PLANKS, 4))
        .returns(&[(BLOCK_STONE_AXE, 1)]),
    // Retired with "beam", for its reason.
    r(16, "birch beam", &[(BLOCK_BIRCH_PLANKS, 6)], (BLOCK_BIRCH_LOG, 1)),

    // **Retired** (`crafting::RETIRED`): handfuls of dead leaves pressed
    // back into a living crown. What follows is why it was there.
    //
    // Four handfuls pressed into a block of leaves, for the player who
    // wants a hedge or a roof of green. Breaking leaves gives the handful
    // (`types::BLOCK_LEAF_HANDFUL`), so without this row a leaf block
    // would be a thing the world has and a player can never place. Plain
    // oak leaves whatever tree they came from: the handful does not
    // remember its tree, and a birch-leaf hedge is not a decision anyone
    // is waiting to make.
    //
    // This row was "birch mulch", four birch leaves to a dirt. Once every
    // crown gave the same handful it would have been "mulch" twice, and it
    // could not simply go: a row's index is its identity on the wire, so
    // the row was given the new job instead of a new row being added.
    r(17, "bundle leaves", &[(BLOCK_LEAF_HANDFUL, 4)], (BLOCK_LEAVES, 1)),

    // ---- the ages: flint, copper, bronze, iron ----
    //
    // ## Smelting, and the fire that was once implied
    //
    // These recipes shipped without a fire. The note that used to stand
    // here said so plainly -- "smelting is a craft: ore plus fuel makes
    // metal, and the fire is implied" -- and gave the honest reason: a
    // furnace is a block with an inside, a burn timer and a screen to
    // watch it in, and none of that is *about* metal.
    //
    // It still is not, and there is still no furnace. What there is now
    // is a campfire, which is a block you build, light, feed and keep
    // out of the rain, and `Station::Heat` is the whole of the interface
    // to it: stand beside a burning one and the hot recipes light up.
    // No second inventory, no burn timer to watch, no fuel slot -- and
    // yet every one of the things a furnace was supposed to buy is
    // there, because the fuel goes *into the fire* rather than into a
    // recipe, and the fire is a place in the world that can go out.
    //
    // The physics that was already honest stays honest: **copper and tin
    // melt at temperatures a campfire reaches, and iron does not**,
    // which is why the two soft metals cost one coal at the fireside and
    // iron costs three. What a forge really buys is more fuel and more
    // air, and the fuel is the part that can be charged for.
    //
    // **And the metal is finally made into something.** The nine tools
    // at the end of this table are what this little economy was missing:
    // it used to smelt bronze that nothing wanted. See
    // `types::BLOCK_COPPER_KNIFE` for why a metal tool is one step where
    // a flint one is four.
    // ---- the stone age, in four steps ----
    //
    // There used to be one recipe here: two flint, two sticks, three
    // fibre, out came a pickaxe. It was the first tool in the game and it
    // cost one click, which meant the most important object a player ever
    // makes was the cheapest thing in the menu to think about. A tool
    // that appears whole is a tool you *buy*.
    //
    // So it is four steps now, and each one is a real operation somebody
    // actually performed: strike the nodule, whittle the haft, shape the
    // head, bind the two together. The intermediate products are items in
    // their own right, which is what makes the chain a chain rather than
    // a longer ingredient list -- a player with flakes and no fibre has
    // made progress, and can see that they have.
    //
    // **The chicken and the egg is solved by the flake, not by the
    // knife.** Whittling a haft needs an edge, and if that edge had to be
    // the finished knife then the knife would need itself. It does not:
    // the thing that cuts is the waste struck off the nodule in step one.
    // A fresh flake is sharper than any hafted tool and lasts about three
    // cuts, which is why real assemblages are mostly flakes and why this
    // recipe spends one. See `BLOCK_FLINT_FLAKE`.
    //
    // **Flint is knapped and stone is ground, and they are not the same
    // craft.** The table used to make the axe and pick heads out of
    // flint too, and the player said what was wrong with that in one
    // line: flint is knives and spears, because it splits sharp and
    // pierces; an axe is a hard stone, because it has to be *hard*,
    // and a knapped edge shatters the first time it meets a trunk. So
    // the knife head (and the spear's point, which is the same head)
    // is struck off a nodule and can fail in the striking, and the axe
    // and pick heads are a lump of stone ground against another stone
    // until it has a bit -- slow, dull work that cannot fail and needs
    // no flint at all.
    //
    // The numbers, end to end: a knife head is two flakes off a nodule
    // that shatters half the time; an axe head is a cobble and two
    // pebbles, a pick head a cobble and three; and every one of them is
    // lashed to its haft with a *cord*, which is six fibre twisted
    // together, or with a sinew. The cord is the real price -- see
    // `types::BLOCK_CORD` -- and it is the one part of the chain that
    // sends the player to a riverbank rather than to the nearest tuft.
    // Step one: a nodule struck against another stone comes apart
    // into shards with edges on them. Three, because a struck core
    // yields more waste than tool and the waste is the point here.
    //
    // **And a third of the time it comes apart wrong.** A nodule
    // with a flaw in it, or a blow off the platform, is a handful
    // of gravel with no edge on anything: the flint is gone and
    // there are no flakes. Lower than the knife head's chance
    // because striking flakes *off* is the forgiving half of
    // knapping -- it is shaping the piece that is left that breaks
    // it.
    r(18, "flint flakes", &[(BLOCK_FLINT, 1)], (BLOCK_FLINT_FLAKE, 3)).fails(0.35),

    // Step two: a branch pared down with a flake. The flake is
    // consumed -- an edge that thin does not survive the job, and
    // spending it here is what stops a single nodule from arming a
    // player for good.
    r(19, "worked stick", &[(BLOCK_STICK, 1), (BLOCK_FLINT_FLAKE, 1)], (BLOCK_WORKED_STICK, 1)),

    // Step three: the heads. A knife head is a flake with a back put on
    // it, and it is the one head that is *knapped*: struck, thinned,
    // and half the time struck once too often. The axe and the pick
    // heads are ground, not struck -- see below -- and cannot fail.
    // **Half of them break.** Thinning a flake to a blade is the
    // part of knapping that goes wrong: one blow past the last
    // good one and the piece is in two, and neither half has an
    // edge worth hafting. The flakes are spent either way. What
    // that buys is that a knife head is *attempted*, and the second
    // nodule a player picks up is picked up for a reason.
    //
    // One in two rather than worse, because the flakes are cheap
    // (three off a nodule that mostly does not shatter) and a chain
    // that ate five nodules for one blade would be grinding, not
    // knapping. See `Recipe::failure`.
    r(20, "knife head", &[(BLOCK_FLINT_FLAKE, 2)], (BLOCK_FLINT_KNIFE_HEAD, 1)).fails(0.5),

    // **Ground stone.** An axe head is a lump of hard stone rubbed
    // against another stone until it has a bit on it: the cobble is
    // the lump, the pebbles are what it is ground with, and both are
    // used up -- a grindstone wears as fast as the thing on it. No
    // flint anywhere: a knapped axe is the thing this whole rework
    // exists to stop pretending about. Slow in life and cheap here,
    // because the grinding is not where the difficulty of an axe is:
    // the haft, the lashing and the glue are, and those are three
    // further rows.
    // **Pecked from loose stones, and no block of cobble.** Both heads took
    // a cobble, which before a pick could only come from four pebbles
    // pressed into a block ("knapped stone", retired). A ground stone head
    // is a river stone pecked into shape with others, which wear away
    // doing it: three stones an axe head, four a pick's.
    r(21, "axe head", &[(BLOCK_PEBBLE, 3)], (BLOCK_STONE_AXE_HEAD, 1)),

    // The most grinding of the two, because a pick head has to be
    // long enough to reach past your knuckles into the rock, and a
    // point takes longer to bring up than a bit.
    r(22, "pick head", &[(BLOCK_PEBBLE, 4)], (BLOCK_STONE_PICK_HEAD, 1)),

    // Step four: the binding. Head, haft, and a **cord** -- not loose
    // fibre. A handful of grass wound round a joint is what this used to
    // ask for, and it is a thing nobody has ever hafted a tool with:
    // the fibre has to be twisted into a length first, and that twisting
    // is the slow part of the whole business (six fibre a cord, see
    // `types::BLOCK_CORD`). One cord for every stone tool, because the
    // number that used to separate them -- two for a knife, four for an
    // axe -- was a way of saying "an axe is bound harder" that a player
    // read as "an axe costs more grass". What separates them now is the
    // glue: a knife is held in the hand and a lashing is enough for it;
    // an axe is swung, and a lashing alone stops at brush (see
    // `blocks::Tier::Stone` and the glued rows below).
    r(23, "flint knife",
        &[(BLOCK_FLINT_KNIFE_HEAD, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_CORD, 1)],
        (BLOCK_FLINT_KNIFE, 1)),

    // ---- 1.9: the torch ----
    //
    // **A wad of fibre on a stick, and either stick will do.** Two rows
    // rather than one because a recipe names a block and there is no
    // "any stick" to name -- and both are worth having: the raw stick is
    // what a player has in their first minute, the trimmed haft is what
    // they have once there are tools, and neither should be the wrong
    // answer. They cost the same, because the difference between the two
    // sticks is the bark, and a torch does not care about bark.
    //
    // By hand and nowhere near a fire: winding fibre onto a stick is not
    // hot work. What is hot is *lighting* it, and that is a gesture at a
    // burning hearth rather than a row here -- see `use_block`.
    r(24, "torch", &[(BLOCK_STICK, 1), (BLOCK_FIBER, 1)], (BLOCK_TORCH, 1)),
    r(25, "haft torch", &[(BLOCK_WORKED_STICK, 1), (BLOCK_FIBER, 1)], (BLOCK_TORCH, 1)),

    // ...and what a burnt-out one is worth: the stick back, and another
    // wad. The whole point of `BLOCK_TORCH_SPENT` being its own id is
    // that this row exists -- a torch you cannot re-wad is a torch you
    // throw away, and the fibre is the part that burns.
    r(26, "rewad torch", &[(BLOCK_TORCH_SPENT, 1), (BLOCK_FIBER, 1)], (BLOCK_TORCH, 1)),

    // **The same torch, wadded with fungus instead of grass**, and the
    // two rows below are the reason the bracket is in the game at all.
    //
    // Fibre comes off tall grass, and tall grass does not grow in the
    // dead forest, the bog or the deep taiga (see
    // `worldgen::Biome::grass_spacing`) -- which are the three places a
    // player most wants a light. Before this, going into the dark
    // meant remembering to bring the dark's answer with you from a
    // meadow, and forgetting was a walk back rather than a problem to
    // solve. Now the answer grows where the problem is: on the fallen
    // trunks of exactly those woods.
    //
    // The same torch, not a better one. A fungus torch that burned
    // longer would make the fibre row the wrong answer everywhere, and
    // then this would not be a second solution to one problem, it would
    // be a replacement for the first.
    r(27, "fungus torch", &[(BLOCK_STICK, 1), (BLOCK_BRACKET_FUNGUS, 1)], (BLOCK_TORCH, 1)),
    r(28, "fungus rewad", &[(BLOCK_TORCH_SPENT, 1), (BLOCK_BRACKET_FUNGUS, 1)], (BLOCK_TORCH, 1)),

    // The lashed axe: a ground head, a haft and a cord. What comes
    // out is `Tier::Stone` -- brush and deadfall, never a standing
    // trunk -- until it is set in glue (the "glued axe" row below).
    // Named for what it is made of now; it was "flint axe" while
    // the head was flint, and the old name in the menu would have
    // been the old lie in the menu.
    r(29, "stone axe",
        &[(BLOCK_STONE_AXE_HEAD, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_CORD, 1)],
        (BLOCK_STONE_AXE, 1)),

    // The same three tools lashed with sinew instead of cord: one
    // tendon does what six strands of twisted grass do, and it comes
    // off a carcass rather than out of an afternoon on a riverbank --
    // which is the reason to butcher a hare before the first metal.
    // See the copper bench for why every metal haft asks for it
    // outright.
    r(30, "sinewed axe",
        &[(BLOCK_STONE_AXE_HEAD, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_SINEW, 1)],
        (BLOCK_STONE_AXE, 1)),
    r(31, "sinewed pick",
        &[(BLOCK_STONE_PICK_HEAD, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_SINEW, 1)],
        (BLOCK_STONE_PICKAXE, 1)),
    r(32, "sinewed knife",
        &[(BLOCK_FLINT_KNIFE_HEAD, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_SINEW, 1)],
        (BLOCK_FLINT_KNIFE, 1)),

    // ---- the honest tool chain ----
    //
    // See `types::BLOCK_CORD`. Fibre is twisted into cord, a head is
    // ground and lashed, and only a head **wedged** into its haft takes
    // the shock of a tree.
    //
    // **The glue chain used to be here and is gone.** It was: tap a
    // standing trunk with a knife for resin, char a log for coal, cook
    // the two together at a fire, then set the lashed joint in the
    // result. Three items, one gesture and a fire, to buy one rung of
    // the ladder -- and the same rung is bought by driving a wooden peg
    // through the joint, which is one row, wants nothing the player is
    // not already making, and is what actually held a stone axe
    // together. Resin and glue are deleted; ids 137 and 138 are left
    // unused (see `types`).
    // **Six fibre a cord, and fibre is slow.** A tuft gives fibre
    // one time in two (see the server's `spawn_block_drop`) and a
    // reed gives two, so a cord is a dozen tufts or three reeds --
    // which is what makes a riverbank the fibre country and a meadow
    // the place you make do. Kept deliberately dear: the cord is
    // the whole of what a stone tool *costs* once the head is a
    // cobble and two pebbles.
    r(33, "cord", &[(BLOCK_FIBER, 6)], (BLOCK_CORD, 1)),

    // **Four pegs from one worked stick**, and the stick is the dear
    // part: it already cost a flake and a branch. A peg is split off a
    // length of hardwood and shaved to a taper, which is the one
    // woodworking job in this game that yields *several* of a thing --
    // and it has to, because a roof is pegged at every joint and a
    // one-for-one peg would price a shelter out of the stone age. See
    // `types::BLOCK_PEG` for what driving one does.
    r(34, "pegs", &[(BLOCK_WORKED_STICK, 1)], (BLOCK_PEG, 4)),

    // **The lashed tool wedged: the head stops shifting in its seat**,
    // and the tool goes from `Tier::Stone` to `Tier::Flint` -- the
    // first axe that fells a tree and the first pick that breaks stone.
    // The haft is split at the eye, the head driven down it and two
    // pegs driven in beside it, which is how a stone axe was actually
    // held together and why it stops rattling loose.
    //
    // Takes the *finished* lashed tool rather than the parts, so the
    // step is an upgrade to a thing in the hand and not a second
    // parallel way of making an axe -- and the lashing stays on, which
    // is why the picture keeps its cord.
    r(35, "wedged axe", &[(BLOCK_STONE_AXE, 1), (BLOCK_PEG, 2)], (BLOCK_WEDGED_AXE, 1)),
    r(36, "wedged pick", &[(BLOCK_STONE_PICKAXE, 1), (BLOCK_PEG, 2)], (BLOCK_WEDGED_PICKAXE, 1)),

    // The knife's head on a long haft: the same knapped point, because
    // piercing is what flint is for, and a cord, because a point that
    // turns in its seat on the first thrust is a stick. What it is
    // worth is the server's `hunting_damage`.
    r(37, "flint spear",
        &[(BLOCK_FLINT_KNIFE_HEAD, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_CORD, 1)],
        (BLOCK_FLINT_SPEAR, 1)),

    // **The spear before the flint one**, and the reason it exists is
    // the first evening: a bone off the first thing you butcher, a haft
    // and a sinew, no knapping and no failed rolls. It is worse than
    // flint at everything (see `blocks` for the forty thrusts and
    // `hunting_damage` for the thrust itself), which is what makes it a
    // rung rather than a shortcut -- a player who has one still wants
    // the flint one.
    // ---- fly agaric on a point ----
    //
    // **A poison that is one thrust long**, and it is four rows because
    // a recipe names one block: the paste goes on whichever spear you
    // have, and "whichever" is not a thing this table can say.
    //
    // What it costs is two toadstools, which are the one thing in the
    // world that is deliberately *not* food (`food::harm`): a player
    // who has been picking them by mistake all game finally has a use
    // for the pile. What it buys is a few seconds of poison after a hit
    // that lands (see the server's `poison`), which is not enough to
    // kill anything by itself -- it is what you put on before going
    // after a bear, so the fight is a little shorter than the bear
    // expected.
    //
    // The output is the *same spear* with a bit set in its variant
    // field (`types::poisoned`), so the paste survives a save, a chest
    // and a dropped stack, and needed no new item and no new picture.
    // One thrust takes it off again -- the server does that, because
    // the server is what knows the thrust landed.
    r(38, "poison spear",
        &[(BLOCK_FLINT_SPEAR, 1), (BLOCK_TOADSTOOL, 2)],
        (BLOCK_FLINT_SPEAR | POISONED, 1)),
    r(39, "poison bone",
        &[(BLOCK_BONE_SPEAR, 1), (BLOCK_TOADSTOOL, 2)],
        (BLOCK_BONE_SPEAR | POISONED, 1)),
    r(40, "poison copper",
        &[(BLOCK_COPPER_SPEAR, 1), (BLOCK_TOADSTOOL, 2)],
        (BLOCK_COPPER_SPEAR | POISONED, 1)),
    r(41, "poison bronze",
        &[(BLOCK_BRONZE_SPEAR, 1), (BLOCK_TOADSTOOL, 2)],
        (BLOCK_BRONZE_SPEAR | POISONED, 1)),
    r(42, "poison iron",
        &[(BLOCK_IRON_SPEAR, 1), (BLOCK_TOADSTOOL, 2)],
        (BLOCK_IRON_SPEAR | POISONED, 1)),
    r(43, "bone spear",
        &[(BLOCK_BONE, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_CORD, 1)],
        (BLOCK_BONE_SPEAR, 1)),

    // The lashed pick, on the axe's terms: earth and gravel until it
    // is glued. "flint pick" until the head stopped being flint.
    r(47, "stone pick",
        &[(BLOCK_STONE_PICK_HEAD, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_CORD, 1)],
        (BLOCK_STONE_PICKAXE, 1)),

    // Bog iron: many rusty stones crushed to dust, smelted as long as
    // ore is. See `types::BLOCK_RUSTY_STONE`. Listed *after* the ore
    // bloom on purpose: `makes` answers with the first recipe for a
    // block, and the test that walks an ingot back to its ore walks
    // through it.
    r(52, "iron dust", &[(BLOCK_RUSTY_STONE, 4)], (BLOCK_IRON_DUST, 1)),

    // ---- 1.5: the fire, what grows, and what the metal is for ----
    //
    // Appended rather than filed beside their relatives, for the reason
    // at the top of this list: the index into it is a recipe's identity
    // on the wire.
    // The fire itself: a ring of stones and something to burn in it.
    //
    // Deliberately cheap, and deliberately not free. Cobble and
    // sticks are both lying on the ground in the first ten minutes
    // of a world, so a fire is available on the first evening --
    // which is the evening it matters. What it costs is a decision
    // about *where*: it is a block, it stays where you put it, and
    // everything hot you ever do happens next to it.
    r(55, "campfire", &[(BLOCK_COBBLESTONE, 3), (BLOCK_STICK, 4)], (BLOCK_CAMPFIRE, 1)),
    // ...and a ring of the stones lying about, without knocking them into
    // cobble first. The owner, twenty minutes into a game with a friend,
    // went looking for cobble to make a fire and found only pebbles -- and a
    // ring of loose stones round a fire is what a fire ring is. Eight, not
    // the twelve pebbles the cobble row costs: nothing is knapped, the stones
    // are only laid round, and eight close a ring round a fire a block
    // across.
    r(348, "pebble fire", &[(BLOCK_PEBBLE, 8), (BLOCK_STICK, 4)], (BLOCK_CAMPFIRE, 1)),

    // Reeds are a stand of fibre you can cut without stripping a
    // meadow of its grass one tuft at a time. Two for one, which is
    // twice what a tuft gives -- a reed is a metre of stem and a
    // tuft is a handful.
    r(56, "reed fibre", &[(BLOCK_REEDS, 1)], (BLOCK_FIBER, 2)),

    // **Retired** (`crafting::RETIRED`): four reeds into a block of earth.
    // It was the marsh's shortcut to "thatch", and went with it -- a bundle
    // of reeds is a roof ("thatch roof"), never the ground under one. Earth
    // is dug.
    r(57, "reed thatch", &[(BLOCK_REEDS, 4)], (BLOCK_DIRT, 1)),

    // **Salting is by hand**, a haunch rubbed in a handful of salt, and the
    // salt is spent: it went into the meat. Two to a salt, because a
    // handful boiled out of a whole jug covers more than one cut -- and a
    // larder that cost a jug of the sea a haunch would be a chore.
    r(65, "salt meat", &[(BLOCK_RAW_MEAT, 2), (BLOCK_SALT, 1)], (BLOCK_SALTED_MEAT, 2)),
    r(66, "salt fish", &[(BLOCK_RAW_FISH, 2), (BLOCK_SALT, 1)], (BLOCK_SALTED_FISH, 2)),

    // **The standing torch: two hafts end to end, a wad of fibre, and resin
    // worked into the wad.** "Add resin from trees for the torch" -- and the
    // resin is what makes it a *standing* torch rather than a tall one: a
    // wad of grass burns out in forty-five seconds and drowns in the first
    // shower, and a torch stood beside a path has to last an evening and
    // take the weather (`wildfire::TORCH_SECONDS`). Two hafts rather than a
    // long pole of its own, because a pole is a thing the player already
    // knows how to make twice. Resin is scored off a standing trunk with a
    // knife; one lump re-wads a torch that has burnt out, where it stands.
    r(70, "standing torch",
        &[(BLOCK_WORKED_STICK, 2), (BLOCK_FIBER, 1), (BLOCK_RESIN, 1)],
        (BLOCK_STANDING_TORCH, 1)),

    // **Tallow on a stick.** The plain torch is a stick with a wad of
    // dry grass on it; smear the wad with rendered fat and one lump
    // makes two of them. That is what fat was actually for before
    // anybody had oil, and it is the reason to keep the fat off a bear
    // rather than eat it. **And it is a better torch now, not the same
    // one**: tallow-soaked, it burns an evening where grass burns two
    // minutes, sheds the rain and goes on a wall (`types::TARRED`). The
    // fat row used to be "the same torch" so the fibre row was never the
    // wrong answer; the fibre row is now the cheap, quick answer, and the
    // fat is the reason to render a carcass.
    r(71, "fat torch", &[(BLOCK_STICK, 2), (BLOCK_FAT, 1)], (BLOCK_TORCH | TARRED, 2)),

    // **A spent torch re-wadded with tallow**, which is the row the
    // other two wads already had and this one did not: fibre and fungus
    // both re-wad a burnt-out stick, and fat -- the wad worth having --
    // could only be used on fresh sticks. So a player with a pocket of
    // spent torches and a lump of lard had to go and cut wood.
    //
    // One lump for two, the same rate as the fresh recipe, because the
    // saving is meant to be the *stick* and not the fat.
    r(72, "fat rewad", &[(BLOCK_TORCH_SPENT, 2), (BLOCK_FAT, 1)], (BLOCK_TORCH | TARRED, 2)),

    // The hafting. **By hand and away from the fire**, which is the half
    // of the job the forge was hiding: tying a head to a stick wants a
    // dry seat and a length of sinew, not a thousand degrees. It is also
    // the station the flint chain hafts at, and that parallel is the
    // point.
    //
    // **Sinew, not hide, and every metal haft is the same.** A strip of
    // hide was the lashing before there were carcasses; now an animal is
    // butchered and the tendon along its back is what a smith actually
    // lashed a head on with. It also makes the hunt matter to the
    // metalworker: a copper pick needs a deer as well as a mine. Flint
    // tools keep their fibre recipe and gain a sinew one beside it, so
    // the first axe still needs nothing but grass.
    r(78, "copper axe",
        &[(BLOCK_COPPER_AXE_HEAD, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_SINEW, 1)],
        (BLOCK_COPPER_AXE, 1)),
    r(79, "copper pick",
        &[(BLOCK_COPPER_PICK_HEAD, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_SINEW, 1)],
        (BLOCK_COPPER_PICKAXE, 1)),
    r(80, "copper shovel",
        &[(BLOCK_COPPER_SHOVEL_HEAD, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_SINEW, 1)],
        (BLOCK_COPPER_SHOVEL, 1)),
    r(81, "copper hoe",
        &[(BLOCK_COPPER_HOE_HEAD, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_SINEW, 1)],
        (BLOCK_COPPER_HOE, 1)),

    // The kiln itself: clay dug from a riverbank, daubed over a
    // footing of stone.
    //
    // Deliberately expensive in a material that is only found in one
    // place. A campfire is what the world gives you; a kiln is
    // somewhere you went and something you carried back, and that
    // walk is what makes the bronze on the other side of it feel
    // like an age rather than a menu entry.
    r(89, "kiln", &[(BLOCK_CLAY, 8), (BLOCK_COBBLESTONE, 4)], (BLOCK_KILN, 1)),

    // **Mud mortar**, the first there was: clay beaten into sand. This
    // slot made a cube of brickwork out of four bricks, and a wall of
    // bricks is laid now, a course at a time where it stands (`build`);
    // the row kept its place because its place is its name on the wire,
    // and what it makes is the other half of a course.
    r(91, "clay mortar", &[(BLOCK_HANDFUL_CLAY, 2), (BLOCK_HANDFUL_SAND, 1)], (BLOCK_MORTAR, 1)),

    // Sandstone squared along its bedding and laid in courses: two
    // rough blocks to one of bricks, and no fire. See
    // `types::BLOCK_SANDSTONE_BRICKS`.
    r(92, "sand brickwork", &[(BLOCK_SANDSTONE, 2)], (BLOCK_SANDSTONE_BRICKS, 1)),

    // ---- the field ----
    //
    // Three rows, and between them the first food in this world that a
    // player *makes* rather than finds. See `types::BLOCK_SEEDS`.
    // A blade of flint lashed across the end of a haft rather than
    // along it -- which is the only difference between this and a
    // knife, and is exactly the difference between cutting and
    // turning earth.
    //
    // Cheap on purpose. The hoe is not an achievement, it is the
    // thing you need before the interesting part starts, and a
    // player who has knapped one knife has everything this asks for.
    r(93, "hoe",
        &[(BLOCK_FLINT_FLAKE, 2), (BLOCK_WORKED_STICK, 1), (BLOCK_FIBER, 3)],
        (BLOCK_HOE, 1)),

    // The same tool with a bone blade: the digging stick every people
    // without flint had. What a butchered animal leaves that is not
    // food goes into the ground it was hunted on, and a player who
    // settles far from any flint still gets a field.
    r(94, "bone hoe",
        &[(BLOCK_BONE, 2), (BLOCK_WORKED_STICK, 1), (BLOCK_FIBER, 3)],
        (BLOCK_HOE, 1)),

    // **Bread is three steps now, and the middle one is the point.**
    //
    // It used to be two: three grain became dough in the hand, and
    // dough became bread at a fire. The comment on that row said what
    // it was -- threshing, grinding and wetting collapsed together
    // because a quern would have been another block, another station
    // and another screen. That argument is still right about a quern
    // and it was wrong about the water.
    //
    // Grinding is done with a stone the player already carries and the
    // stone comes back, so the step costs a row in the menu and nothing
    // else. What it buys is that **dough needs water**, and water means
    // the jug -- which until now was a thing you filled for thirst and
    // for no other reason in the game. The jug comes back empty, so a
    // baker's loop is: fill at the river, grind, wet, bake.
    // The stone is a tool, not an ingredient.
    r(95, "grind grain", &[(BLOCK_GRAIN, 3), (BLOCK_PEBBLE, 1)], (BLOCK_FLOUR, 2))
        .returns(&[(BLOCK_PEBBLE, 1)]),

    // ...and so is the jug. What is spent is what was in it.
    r(96, "dough", &[(BLOCK_FLOUR, 2), (BLOCK_JUG_WATER, 1)], (BLOCK_DOUGH, 1))
        .returns(&[(BLOCK_JUG, 1)]),

    // ---- pottery, which is to say the copper age ----
    //
    // Five rows, and between them the reason the ceramic age and the
    // copper age are the same age: the pot *is* the smelting equipment.
    // See `types::BLOCK_NATIVE_COPPER`.
    // Thrown wet, by hand, out of five clay. Nothing is fired yet --
    // this is the shape, and it will fall apart in the rain.
    //
    // **Four clay and a sand, and it was five clay.** A crucible is the
    // one pot that is heated to a thousand degrees with metal in it, and
    // pure clay shrinks and cracks long before that; every crucible ever
    // dug up is clay opened with grit. Sand is what lies beside the clay
    // on the same bank, so the temper costs a handful, not a trip.
    r(98, "clay vessel", &[(BLOCK_CLAY, 4), (BLOCK_SAND, 1)], (BLOCK_VESSEL_RAW, 1)),

    // The other half of the pair: a trough of the right size for one
    // ingot. Cheaper than the pot, because it is a shape pressed into
    // a slab rather than a vessel that has to hold molten metal.
    r(100, "ingot mould", &[(BLOCK_CLAY, 3)], (BLOCK_MOULD_RAW, 1)),

    // The shaft: stone lined with fired brick. Built rather than
    // fired, like the kiln -- and expensive in brick, which means it
    // is built by somebody who already has a kiln and has been
    // running it. That is the correct order: pottery, then copper,
    // then the thing that wins iron.
    // Four courses of brick in mortar, as the wall it was built of
    // before a cube of brickwork stopped being a thing in the pack.
    r(102, "bloomery",
        &[(BLOCK_BRICK, 16), (BLOCK_MORTAR, 4), (BLOCK_COBBLESTONE, 8)],
        (BLOCK_BLOOMERY, 1)),

    // ---- the tannery ----
    //
    // Two rows only, and the gap between them is the point: there is no
    // recipe that turns a hide into leather. That is the drying rack's
    // job, and it takes hours of world time in weather that is neither
    // wet nor freezing -- see `primitive_server::drying`. What is here
    // is the frame you build and the things you cut out of what comes
    // off it.
    // Sticks lashed with fibre. Cheap on purpose: a tannery is a row
    // of these, and a rack that cost anything real would mean one
    // rack and a queue.
    //
    // **Six and three since it stands two cells long and two tall**
    // (`types::rack_cells`): two poles to an A at each end and a ridge
    // of two lengths between them, lashed at the crotches and the seam.
    // Still no board and no tool -- a rack is the first thing a hunter
    // builds, and poles and cord are what a hunter has.
    r(104, "drying rack", &[(BLOCK_STICK, 6), (BLOCK_FIBER, 3)], (BLOCK_DRYING_RACK, 1)),

    // ---- what leather is for ----
    //
    // Four garments, and they are the *first* clothing there is, which
    // is why they cost leather and fibre and nothing else. A player who
    // has killed a boar, built a rack and waited has everything they
    // need for a coat, and no metal at all.
    r(105, "hide cap", &[(BLOCK_LEATHER, 2), (BLOCK_FIBER, 1)], (BLOCK_LEATHER_CAP, 1)),
    r(106, "hide tunic", &[(BLOCK_LEATHER, 5), (BLOCK_FIBER, 2)], (BLOCK_LEATHER_TUNIC, 1)),
    r(107, "hide leggings", &[(BLOCK_LEATHER, 4), (BLOCK_FIBER, 2)], (BLOCK_LEATHER_LEGGINGS, 1)),
    r(108, "hide boots", &[(BLOCK_LEATHER, 3), (BLOCK_FIBER, 1)], (BLOCK_LEATHER_BOOTS, 1)),

    // ---- furniture, and the straw before it ----
    //
    // **The straw bed is the important row here**, because it is the
    // one a player can make in their first hour: five handfuls of dry
    // grass and two sticks to hold it, by hand, with no fire and no
    // tools at all. Sleep is a mechanic that must not be gated behind a
    // tech tree -- a player who cannot sleep until they have planks and
    // a tannery is a player who spends their first three nights
    // standing in a hole, which is exactly the night this was added to
    // fix. The bed is the *upgrade*: it takes the whole of a night's
    // tiredness where straw leaves a fifth (see `body::Rest`).
    r(109, "straw bed", &[(BLOCK_FIBER, 5), (BLOCK_STICK, 2)], (BLOCK_STRAW_BED, 1)),
    r(111, "stool", &[(BLOCK_PLANKS, 2), (BLOCK_STICK, 3), (BLOCK_PEG, 3)], (BLOCK_STOOL, 1)),

    // Staves are boards, and before there was iron to hoop a barrel
    // with it was bound with cord. Nothing here needs a bench or a fire:
    // the reason to make one is a camp far from the river, and that camp
    // is usually a first one. No nails, for the reason above.
    r(115, "barrel", &[(BLOCK_PLANKS, 6), (BLOCK_CORD, 2)], (BLOCK_BARREL, 1)),

    // ---- what a raw pelt is for ----
    //
    // **The coat you make on the day you kill something**, and the four
    // rows are two garments with two materials each.
    //
    // Everything above this needs a rack and a wait: a skin becomes
    // leather on the drying rack (`rack::cures_into`) and a player's
    // first cold night comes long before their first tannery. Sinew
    // rather than fibre, because sinew comes off the same animal --
    // this is the one clothing recipe that asks for nothing a meadow
    // grows, which is what makes it the answer in the places that have
    // no meadow.
    //
    // A bear does it in one. Its hide is the biggest single piece of
    // skin in the world, and a player who has killed a bear has earned
    // a coat out of it without going back for a second one.
    //
    // What this deliberately does *not* do is make the tannery
    // pointless: fur is warmer than leather and worse at everything
    // else -- heavier, stiffer, wetter, and it wears out sooner. See
    // `equipment::garment`.
    r(116, "fur hood", &[(BLOCK_PELT, 2), (BLOCK_SINEW, 1)], (BLOCK_FUR_HOOD, 1)),
    r(117, "bear hood", &[(BLOCK_BEAR_HIDE, 1), (BLOCK_SINEW, 1)], (BLOCK_FUR_HOOD, 1)),
    r(118, "fur cloak", &[(BLOCK_PELT, 4), (BLOCK_SINEW, 2)], (BLOCK_FUR_CLOAK, 1)),
    r(119, "bear cloak", &[(BLOCK_BEAR_HIDE, 2), (BLOCK_SINEW, 2)], (BLOCK_FUR_CLOAK, 1)),

    // ---- what wool is for ----
    //
    // The same four slots again, and deliberately *cheaper* than the
    // leather set in everything but the material.
    //
    // Leather costs a hunt, a rack and a wait. Wool costs shearing a
    // sheep, which is a thing a player does on the way past. That is
    // the right way round: wool is not an upgrade over leather, it is a
    // different trade -- much warmer, no protection, and ruined by rain
    // (see `equipment::garment`) -- and a trade the player should be
    // able to take early, while the cold is still the thing most likely
    // to kill them.
    //
    // Fibre in every row for the same reason it is in the leather ones:
    // something has to hold the pieces together, and it is the one
    // material this world has that is thread.
    r(120, "wool cap", &[(BLOCK_WOOL, 2), (BLOCK_FIBER, 1)], (BLOCK_WOOL_CAP, 1)),
    r(121, "wool tunic", &[(BLOCK_WOOL, 5), (BLOCK_FIBER, 2)], (BLOCK_WOOL_TUNIC, 1)),
    r(122, "wool leggings", &[(BLOCK_WOOL, 4), (BLOCK_FIBER, 2)], (BLOCK_WOOL_LEGGINGS, 1)),
    r(123, "wool boots", &[(BLOCK_WOOL, 3), (BLOCK_FIBER, 1)], (BLOCK_WOOL_BOOTS, 1)),

    // ---- what cotton is for ----
    //
    // **Four bolls to a bolt, in the hands.** Spinning and weaving are two
    // crafts and two tools -- a spindle and a loom -- and this row is both
    // of them folded into one, the way threshing, grinding and wetting
    // were once folded into dough. Until there is a loom worth building, a
    // station here would be a block that exists to be stood next to, and
    // standing next to something is not a decision. A loom that arrives
    // later should take this row over and make it cheaper, which is what
    // a tool is for.
    //
    // Four because a ripe plant gives two: a bolt is two plants, and a
    // tunic is ten -- a field, not a patch by the door.
    r(124, "cloth", &[(BLOCK_COTTON, 4)], (BLOCK_CLOTH, 1)),

    // The four garments mirror the wool set's counts exactly -- cloth where
    // the fleece was, fibre for the thread -- so the two sets cost the same
    // to sew and differ only in what they are *for*, which is the
    // comparison a player should be making.
    r(125, "cloth cap", &[(BLOCK_CLOTH, 2), (BLOCK_FIBER, 1)], (BLOCK_CLOTH_CAP, 1)),
    r(126, "cloth tunic", &[(BLOCK_CLOTH, 5), (BLOCK_FIBER, 2)], (BLOCK_CLOTH_TUNIC, 1)),
    r(127, "cloth trousers", &[(BLOCK_CLOTH, 4), (BLOCK_FIBER, 2)], (BLOCK_CLOTH_TROUSERS, 1)),
    r(128, "cloth wraps", &[(BLOCK_CLOTH, 3), (BLOCK_FIBER, 1)], (BLOCK_CLOTH_WRAPS, 1)),

    // ---- the jug ----
    //
    // The pottery chain's third product, and the only one that is not
    // about metal. Thrown wet like the crucible and the mould, and fired
    // in the same kiln -- so a player who has already made a pot to melt
    // copper in has, without knowing it, learned how to cross a desert.
    r(137, "clay jug", &[(BLOCK_CLAY, 4)], (BLOCK_JUG_RAW, 1)),

    // ---- what a felled tree is for ----
    //
    // The same four planks a log gives, from timber that has already had
    // its bark taken off. Appended rather than folded into the `planks`
    // row above it, because a recipe's *index* is its identity on the
    // wire -- see the note on `RECIPES`.
    r(139, "bare planks", &[(BLOCK_STRIPPED_LOG, 1), (BLOCK_STONE_AXE, 1)], (BLOCK_PLANKS, 4))
        .returns(&[(BLOCK_STONE_AXE, 1)]),

    // ---- taking the bark off ----
    //
    // **Where stripped timber comes from now.** It used to be what a
    // felled tree left: the fall took the bark with it. That rule went
    // (see `primitive_server::felling` -- a tree that landed as
    // different wood from the deadfall beside it was a tree that had
    // forgotten what it was), and without these two rows the block and
    // the recipe above it would have had no source at all.
    //
    // Two rows because there are two woods and **one** result, which is
    // the honest part of the old rule kept: once the bark is off there
    // is nothing left to tell an oak from a birch.
    r(140, "strip a log", &[(BLOCK_LOG, 1)], (BLOCK_STRIPPED_LOG, 1)),
    r(141, "strip birch", &[(BLOCK_BIRCH_LOG, 1)], (BLOCK_STRIPPED_LOG, 1)),

    // ---- what a wound is dressed with ----
    //
    // See `injury` for what each one is for. All four rows are `Hands`
    // and all of them are stone-age materials, because a player is hurt
    // long before they have a fire hot enough for anything: a dressing
    // that needed a kiln would be a dressing for the second week, and the
    // wolf comes in the first.
    //
    // **Two bandage rows and one bandage.** Fibre is the first evening's,
    // grass twisted into a strip, and it is dear -- three fibre for one. A
    // bolt of cloth makes three. What the cotton field buys is *more*
    // bandages, not better ones: a bandage stops a cut bleeding or it does
    // not, and a "good" and a "poor" one would be a second item with one
    // correct answer.
    r(144, "bandage", &[(BLOCK_FIBER, 3)], (BLOCK_BANDAGE, 1)),
    r(145, "cloth bandages", &[(BLOCK_CLOTH, 1)], (BLOCK_BANDAGE, 3)),

    // Two sticks with fibre round them -- **loose grass on purpose**, and
    // the one binding in the table that is. The cord rule
    // (`a_cord_is_six_fibre_and_a_reed_bank_is_where_fibre_is`) is about
    // a head that must not work loose from a haft under a blow; a splint
    // is tied once and left alone, and costing it a cord would make the
    // answer to a broken leg dearer than the knife that butchers the boar
    // that broke it.
    r(146, "splint", &[(BLOCK_STICK, 2), (BLOCK_FIBER, 2)], (BLOCK_SPLINT, 1)),

    // The fungus off a fallen trunk, pounded and tied on with a strand.
    // The dark woods grow no grass, so this is also the one dressing a
    // player caught out in the taiga can nearly make there -- one fibre
    // short, which is a thing to have carried in.
    r(147, "poultice", &[(BLOCK_BRACKET_FUNGUS, 1), (BLOCK_FIBER, 1)], (BLOCK_POULTICE, 1)),

    // ---- the raft ----
    //
    // **Worked towards, and the cost is the point.** A raft is the first
    // thing that takes a player where they could not walk, and it was asked
    // for as a hard-won thing: a great many planks, sticks, cords and
    // hides, and a sail and oars besides. So the two parts are made first,
    // each a row of its own -- a sail is four leathers, which is four skins
    // through the drying rack -- and the raft is lashed out of them and a
    // heap of timber, cord and rawhide. Rawhide rather than leather for the
    // lashing, because that is what lashed logs: it shrinks as it dries and
    // pulls the knots tight.
    //
    // **By hand and anywhere, not at the water's edge.** A station for
    // "beside water" was the other shape, and it was rejected. Stations are
    // carried end to end (`Heat`: the client works them out from its chunks
    // and the server from its fire map), and a fourth would be one more
    // fact both sides must agree on -- for a rule the launch already
    // enforces, since a raft only goes onto water. What makes the place
    // matter instead is the weight (`types::BLOCK_RAFT`): lash it in the
    // woods and haul a hundred and fifty kilos to the shore, or carry the
    // timber down first. That is a decision; a menu row that greys out ten
    // metres from a lake is a rule to be discovered.
    //
    // **Two sail rows and one sail**, the bandages' argument: leather from
    // the hunt or cloth from the cotton field, and neither sail is better.
    r(148, "sail", &[(BLOCK_LEATHER, 4), (BLOCK_CORD, 2), (BLOCK_STICK, 2)], (BLOCK_SAIL, 1)),
    r(149, "cloth sail", &[(BLOCK_CLOTH, 4), (BLOCK_CORD, 2), (BLOCK_STICK, 2)], (BLOCK_SAIL, 1)),
    r(150, "oar", &[(BLOCK_PLANKS, 2), (BLOCK_STICK, 2)], (BLOCK_OAR, 1)),
    r(151, "raft",
        &[(BLOCK_PLANKS, 16), (BLOCK_STICK, 8), (BLOCK_CORD, 8), (BLOCK_HIDE, 2), (BLOCK_SAIL, 1),
          (BLOCK_OAR, 2)],
        (BLOCK_RAFT, 1)),

    // ---- the brick, before it is fired ----
    //
    // **A raw state for the one piece of pottery that had none.** The kiln
    // made bricks straight out of clay, which was fine while the kiln was
    // the only fire that fired anything. A pit kiln is fired by what is
    // laid in it (`pit`), and clay in the hand is a block a right click
    // builds with -- so a brick has to be shaped first to be something you
    // can lay in a pit. The kiln's own "bricks" row is left as it was: a
    // player with a kiln need not shape what the kiln shapes for them.
    r(152, "raw bricks", &[(BLOCK_CLAY, 4)], (BLOCK_BRICK_RAW, 4)),

    // ---- the wild plants ----
    //
    // **The meadow's poultice**: two plantain leaves bruised and tied on with
    // a strand, the fungus poultice's dressing from the other end of the
    // country. The fungus grows on fallen trunks in the dark woods; plantain
    // grows where the ground is open and trodden. So a wound is dressed with
    // what is near, and a player learns which is near from where they are --
    // rather than one recipe that sends everybody into the same wood.
    //
    // Appended, not beside the fungus row: a recipe is sent by its place in
    // this table, and one inserted in the middle renumbers everything after.
    r(154, "leaf poultice", &[(BLOCK_PLANTAIN, 2), (BLOCK_FIBER, 1)], (BLOCK_POULTICE, 1)),

    // **A whetstone is a bar of sandstone**, and a block of sandstone is a
    // great many bars; two is the handful a person splits off and rubs flat.
    // It comes back from every hone below, so the cost of the edge is never
    // the stone: it is the metal (`tools::hone`).
    r(156, "whetstone", &[(BLOCK_SANDSTONE, 1)], (BLOCK_WHETSTONE, 2)),

    // **Honing.** A tool and a whetstone, by hand, and the stone comes back.
    // One row a tool because a recipe names one block -- the reason the
    // poison is five rows -- and every one of them is called "hone": the
    // menu draws the tool beside the name, and fourteen names for one
    // gesture would be a vocabulary rather than a label. What a hone does is
    // `tools::hone`, applied by `craft` to the bluntest one in the pack.
    //
    // Not the flint knife, whose edge chips rather than dulls, and not the
    // spears or the hoes (see `tools::edge_swings`).
    r(161, "hone", &[(BLOCK_STONE_AXE, 1), (BLOCK_WHETSTONE, 1)], (BLOCK_STONE_AXE, 1))
        .returns(&[(BLOCK_WHETSTONE, 1)]),
    r(162, "hone", &[(BLOCK_STONE_PICKAXE, 1), (BLOCK_WHETSTONE, 1)], (BLOCK_STONE_PICKAXE, 1))
        .returns(&[(BLOCK_WHETSTONE, 1)]),
    r(163, "hone", &[(BLOCK_WEDGED_AXE, 1), (BLOCK_WHETSTONE, 1)], (BLOCK_WEDGED_AXE, 1))
        .returns(&[(BLOCK_WHETSTONE, 1)]),
    r(164, "hone", &[(BLOCK_WEDGED_PICKAXE, 1), (BLOCK_WHETSTONE, 1)], (BLOCK_WEDGED_PICKAXE, 1))
        .returns(&[(BLOCK_WHETSTONE, 1)]),
    r(165, "hone", &[(BLOCK_COPPER_KNIFE, 1), (BLOCK_WHETSTONE, 1)], (BLOCK_COPPER_KNIFE, 1))
        .returns(&[(BLOCK_WHETSTONE, 1)]),
    r(166, "hone", &[(BLOCK_COPPER_AXE, 1), (BLOCK_WHETSTONE, 1)], (BLOCK_COPPER_AXE, 1))
        .returns(&[(BLOCK_WHETSTONE, 1)]),
    r(167, "hone", &[(BLOCK_COPPER_PICKAXE, 1), (BLOCK_WHETSTONE, 1)], (BLOCK_COPPER_PICKAXE, 1))
        .returns(&[(BLOCK_WHETSTONE, 1)]),
    r(168, "hone", &[(BLOCK_COPPER_SHOVEL, 1), (BLOCK_WHETSTONE, 1)], (BLOCK_COPPER_SHOVEL, 1))
        .returns(&[(BLOCK_WHETSTONE, 1)]),
    r(169, "hone", &[(BLOCK_BRONZE_KNIFE, 1), (BLOCK_WHETSTONE, 1)], (BLOCK_BRONZE_KNIFE, 1))
        .returns(&[(BLOCK_WHETSTONE, 1)]),
    r(170, "hone", &[(BLOCK_BRONZE_AXE, 1), (BLOCK_WHETSTONE, 1)], (BLOCK_BRONZE_AXE, 1))
        .returns(&[(BLOCK_WHETSTONE, 1)]),
    r(171, "hone", &[(BLOCK_BRONZE_PICKAXE, 1), (BLOCK_WHETSTONE, 1)], (BLOCK_BRONZE_PICKAXE, 1))
        .returns(&[(BLOCK_WHETSTONE, 1)]),
    r(172, "hone", &[(BLOCK_IRON_KNIFE, 1), (BLOCK_WHETSTONE, 1)], (BLOCK_IRON_KNIFE, 1))
        .returns(&[(BLOCK_WHETSTONE, 1)]),
    r(173, "hone", &[(BLOCK_IRON_AXE, 1), (BLOCK_WHETSTONE, 1)], (BLOCK_IRON_AXE, 1))
        .returns(&[(BLOCK_WHETSTONE, 1)]),
    r(174, "hone", &[(BLOCK_IRON_PICKAXE, 1), (BLOCK_WHETSTONE, 1)], (BLOCK_IRON_PICKAXE, 1))
        .returns(&[(BLOCK_WHETSTONE, 1)]),

    // ---- the fir and the saxaul ----
    //
    // Appended, for the reason every row is. **Only the rows that make a
    // wood's own timber, and the ones a fire runs.** Every other row that
    // names oak -- a chest, a stool, sticks, mulch, stripping a log -- takes
    // any wood without a row of its own (`takes_other_woods`), which is what
    // a third and a fourth wood would otherwise have cost: a copy of every
    // one of those rows apiece. Boards sawn from a fir are fir boards, so
    // sawing and joining have to name their wood; and a hearth reads its
    // slots by kind (`hearth::next_recipe`), so the charcoal a fire makes
    // out of a wood has to be a row as the birch's is.
    r(175, "fir planks", &[(BLOCK_FIR_LOG, 1), (BLOCK_STONE_AXE, 1)], (BLOCK_FIR_PLANKS, 4))
        .returns(&[(BLOCK_STONE_AXE, 1)]),
    // The beams here are retired with "beam", for its reason.
    r(176, "fir beam", &[(BLOCK_FIR_PLANKS, 6)], (BLOCK_FIR_LOG, 1)),
    r(177, "saxaul planks",
        &[(BLOCK_SAXAUL_LOG, 1), (BLOCK_STONE_AXE, 1)],
        (BLOCK_SAXAUL_PLANKS, 4))
        .returns(&[(BLOCK_STONE_AXE, 1)]),
    r(178, "saxaul beam", &[(BLOCK_SAXAUL_PLANKS, 6)], (BLOCK_SAXAUL_LOG, 1)),

    // Worked sticks, because a pegged joint is a tenon shaved to fit a
    // mortise and a peg through both -- the knife work *is* the joint.
    r(182, "pegged frame", &[(BLOCK_WORKED_STICK, 4), (BLOCK_PEG, 4)], (BLOCK_FRAME, 1)),

    // ...and plain sticks, because a nail holds a butt joint and nothing
    // has to be shaped to take it. What the iron buys is the flint.
    r(183, "nailed frame", &[(BLOCK_STICK, 4), (BLOCK_NAILS, 4)], (BLOCK_FRAME, 1)),

    // Six boards butted at the corners and nailed through: no frame, which
    // is the point of a nail. The joined chest is the "chest" row.
    r(184, "nailed chest", &[(BLOCK_PLANKS, 6), (BLOCK_NAILS, 8)], (BLOCK_CHEST, 1)),

    // ---- fishing ----
    //
    // See `fishing` for the two ways and the ones left out.
    //
    // **A trap is reeds and a cord and nothing else**: no knife, no fire, no
    // metal. What it costs is the riverbank it is set in -- the reeds grow
    // there and the cord is three reeds' fibre -- so the place that pays
    // for a trap is the place it is for. Six, because a basket with a funnel
    // mouth a fish can get into and not out of is most of an armful.
    r(185, "fish trap", &[(BLOCK_REEDS, 6), (BLOCK_CORD, 1)], (BLOCK_FISH_TRAP, 1)),

    // A worked haft for the stiffness a rod needs, two cords of line, and the
    // hook. By hand: tying a line is not a job for a fire.
    r(187, "fishing rod",
        &[(BLOCK_WORKED_STICK, 1), (BLOCK_CORD, 2), (BLOCK_COPPER_HOOK, 1)],
        (BLOCK_FISHING_ROD, 1)),

    // **A frame lashed from cane**, the third way to the one frame. Pegs
    // cost flint and a knife's work, nails cost iron; cane costs a walk to a
    // hot country's river, where it stands already straight and jointed, and
    // cord to tie it. Six, because a cane is lighter than a worked stick and
    // takes doubling at the corners; two cords, because a lashing is most of
    // what holds it. See `types::BLOCK_ARUNDO`.
    r(189, "cane frame", &[(BLOCK_CANE, 6), (BLOCK_CORD, 2)], (BLOCK_FRAME, 1)),

    // **Beeswax on a stick: the fat torch's two rows with the other wad.**
    // Wax is what a torch was dipped in wherever there were bees, and it is
    // the one honest thing the comb of a hive does in a game with no candles
    // and no casting. The same rate as tallow -- one lump, two torches -- and
    // the same tarred torch (`types::TARRED`): a wax torch that burned longer
    // would make the fat row the wrong answer, and the choice here is meant
    // to be *which animal*, the bear or the bees, not which wad is best. See
    // `bees` for what the wax cost.
    r(190, "wax torch", &[(BLOCK_STICK, 2), (BLOCK_BEESWAX, 1)], (BLOCK_TORCH | TARRED, 2)),
    r(191, "wax rewad", &[(BLOCK_TORCH_SPENT, 2), (BLOCK_BEESWAX, 1)], (BLOCK_TORCH | TARRED, 2)),

    // ...and the rod every fishing people with a reed bed made: a cane is
    // straight, light and springy already, where a stick has to be worked
    // to be any of those. The same rod (`BLOCK_FISHING_ROD`), because a
    // rod's wear is its line and hook, not its pole -- what the cane saves
    // is the flint knife's work, and it costs the walk to a hot river.
    r(192, "cane rod",
        &[(BLOCK_CANE, 1), (BLOCK_CORD, 2), (BLOCK_COPPER_HOOK, 1)],
        (BLOCK_FISHING_ROD, 1)),

    // ---- the pine and the willow ----
    //
    // The fir's three rows for each, for the fir's reason: a wood's own
    // timber and a fire's charcoal are the rows a wood cannot share.
    r(193, "pine planks", &[(BLOCK_PINE_LOG, 1), (BLOCK_STONE_AXE, 1)], (BLOCK_PINE_PLANKS, 4))
        .returns(&[(BLOCK_STONE_AXE, 1)]),
    // Retired with "beam".
    r(194, "pine beam", &[(BLOCK_PINE_PLANKS, 6)], (BLOCK_PINE_LOG, 1)),
    r(196, "willow planks",
        &[(BLOCK_WILLOW_LOG, 1), (BLOCK_STONE_AXE, 1)],
        (BLOCK_WILLOW_PLANKS, 4))
        .returns(&[(BLOCK_STONE_AXE, 1)]),
    // Retired with "beam".
    r(197, "willow beam", &[(BLOCK_WILLOW_PLANKS, 6)], (BLOCK_WILLOW_LOG, 1)),

    // **A moss dressing**: two wads of moss for a bandage, where fibre takes
    // three. Dried sphagnum is a field dressing that soaks up more than
    // cotton, and it is what a wet wood gives a hurt player who has no
    // fibre plant near -- the same bandage (`BLOCK_BANDAGE`), because a
    // "moss bandage" with rules of its own would be a second correct answer.
    r(199, "moss dressing", &[(BLOCK_MOSS, 2)], (BLOCK_BANDAGE, 1)),

    // ---- the four workshops ----
    //
    // See `Station::Bench` for what a workshop is and is not, and the
    // furniture rows above for what moved to the bench. At the end of the
    // table because a row's index is its identity on the wire.
    //
    // **Each is built by hand, out of what its trade already handles**, so
    // the workshop arrives in the age its trade does: the bench is a log on
    // pegged legs, the mason's block a slab of knapped stone on a stump, the
    // wheel boards on a pegged spindle with a stone to keep it turning, and
    // the currier's bench a board frame with a hide lashed over it.
    //
    // **And each is a better way, not a gate.** Every row a workshop runs
    // below has a hand row that makes the same thing worse -- more flint,
    // more clay, more leather, grain left in the husk -- except the four
    // pieces of joinery above, which are the "harder things" the player
    // asked a bench to open. Rejected: *a workshop row that yields more
    // boards from a log*. It was the obvious first bonus and it is a mill:
    // six boards a log against "beam" taking four back is two boards out of
    // nothing every turn of the loop. (The saw now does yield six, and no
    // board goes back into a log at all -- see "beam". What a saw is, a
    // bench is not: a tool bought with two ingots, not a place.)
    r(200, "workbench", &[(BLOCK_LOG, 1), (BLOCK_STICK, 4), (BLOCK_PEG, 4)], (BLOCK_WORKBENCH, 1)),
    r(201, "mason block", &[(BLOCK_COBBLESTONE, 4), (BLOCK_LOG, 1)], (BLOCK_MASON_BLOCK, 1)),
    r(202, "potter's wheel",
        &[(BLOCK_PLANKS, 3), (BLOCK_PEG, 2), (BLOCK_COBBLESTONE, 1)],
        (BLOCK_POTTERS_WHEEL, 1)),
    r(203, "leather bench",
        &[(BLOCK_PLANKS, 2), (BLOCK_STICK, 4), (BLOCK_LEATHER, 1), (BLOCK_CORD, 1)],
        (BLOCK_LEATHER_BENCH, 1)),

    // ---- steps, and three roofs built of steps ----
    //
    // **Appended**, for the reason the poultice gives: a row's place is its
    // identity on the wire.
    //
    // **Every step is three quarters of a cell, and costs that**: three
    // boards make four steps and three slabs make two, and
    // nothing is gained or lost by cutting a roof into steps and back. A
    // cheaper step would be a way to multiply boards; a dearer one a reason
    // never to build a staircase.
    //
    // **Three roofs, and each is a decision rather than a tier.** Branches
    // over leaves are the first night's roof out of what the wood drops, and
    // they burn like the canopy they were. Thatch wants a meadow's worth of
    // fibre and a lath, and it takes from a spark faster than anything in a
    // house (`wildfire::fuel`). Tiles want clay and a lit kiln and never
    // burn. The hearth indoors is what decides between them.
    //
    // **By hand, all of them**, the bench's and the mason's block's included.
    // A workshop row is a cheaper way to something the field can already
    // make (`a_workshop_row_is_a_cheaper_way_or_a_piece_of_the_house`), and a
    // step is a board or a cobble set on another: a staircase that waited on
    // a bench would be a gate on getting up a hill, which is the chore a
    // workshop is not allowed to be. A roof is laid where the house is.
    r(214, "plank stairs", &[(BLOCK_PLANKS, 3)], (BLOCK_PLANK_STAIRS, 4)),
    r(215, "stone stairs", &[(BLOCK_COBBLESTONE, 3)], (BLOCK_COBBLESTONE_STAIRS, 4)),
    r(217, "tiled roof", &[(BLOCK_TILE_SLAB, 3)], (BLOCK_TILE_ROOF, 2)),

    // Bundles of dry grass tied onto a stick: fibre is what the meadow's
    // grasses give (`blocks`), and dried grass is what thatch is.
    // Not "thatch": that name is the older fibre-to-soil row, and the
    // client's name table is keyed by it, so two rows would share one
    // translation and the second would never be read.
    r(218, "thatch roof", &[(BLOCK_FIBER, 4), (BLOCK_STICK, 1)], (BLOCK_THATCH_SLAB, 2)),
    r(219, "thatched roof", &[(BLOCK_THATCH_SLAB, 3)], (BLOCK_THATCH_ROOF, 2)),
    r(220, "branch roofing", &[(BLOCK_STICK, 3), (BLOCK_LEAF_HANDFUL, 2)], (BLOCK_BRANCH_SLAB, 2)),
    r(221, "branch roof", &[(BLOCK_BRANCH_SLAB, 3)], (BLOCK_BRANCH_ROOF, 2)),

    // **A pit prop is a post cut from boards**: three of them, by hand, in the
    // gallery it is going to hold up.
    r(222, "pit prop", &[(BLOCK_PLANKS, 3)], (BLOCK_PROP, 2)),

    // **A stake is a stick with a point on it**, and the point is what the
    // flake is for: two sticks and a flake give two stakes, and the flake
    // comes back, because sharpening a pole does not use a flint up.
    r(223, "stakes", &[(BLOCK_STICK, 2), (BLOCK_FLINT_FLAKE, 1)], (BLOCK_STAKE, 2))
        .returns(&[(BLOCK_FLINT_FLAKE, 1)]),

    // **Earth in a fired pot.** The crucible is a pot, and outside a furnace
    // that is all it is; a spadeful of any soil in one is a place to grow
    // what a windowsill grows (`types::grows_in_a_pot`). Any earth, as every
    // row that names dirt takes any (`other_ground`).
    r(224, "planter", &[(BLOCK_VESSEL, 1), (BLOCK_DIRT, 1)], (BLOCK_PLANTER, 1)),

    // **A lattice is slats crossed and lashed**: six sticks and a cord for a
    // window that lets the light in and keeps the wolves out. By hand: it is
    // a thing made in the doorway of the hut it goes in, not at a bench.
    r(225, "window lattice", &[(BLOCK_STICK, 6), (BLOCK_CORD, 1)], (BLOCK_WINDOW_LATTICE, 1)),

    // **The chisel is a flake set square in a handle**, and it is a hand row
    // on purpose: it is the tool that makes the bench rows cheaper, and a
    // tool you had to have a bench to make would arrive after it was wanted.
    r(229, "flint chisel",
        &[(BLOCK_FLINT_FLAKE, 2), (BLOCK_WORKED_STICK, 1), (BLOCK_FIBER, 1)],
        (BLOCK_FLINT_CHISEL, 1)),

    // ---- the one bait that is made ----
    //
    // Feathers and a length of cord, tied to look like something alive. Two
    // to the craft, because the fly is not eaten off the hook and what takes
    // one away is a broken line (`fishing::Bait::keeps`) -- a player who
    // fights well fishes all day on one, and a player who does not is back
    // here. The cord is the price: it is the same cord every stone tool is
    // lashed with, so a fly is a real choice about six fibre.
    //
    // In hand, like the cord itself: knots are not a station's work.
    r(238, "fishing fly", &[(BLOCK_FEATHER, 2), (BLOCK_CORD, 1)], (BLOCK_FISHING_FLY, 2)),

    // ---- what is slung over the shoulders ----
    //
    // **Appended**, for the reason every row above gives: a row's place in
    // this table is its identity on the wire.
    //
    // Six hide, four cord and two worked sticks for the frame, at the
    // tanner's table -- which is where every other piece of leather is
    // cut, and which puts the rucksack squarely after the first big kill
    // rather than on the first afternoon. That is the point of the
    // price: the pack was halved (`inventory::STORAGE_ROWS`), and the
    // ten squares back are meant to be a *journey* -- find the animals,
    // build the tannery, make the cord -- and not a recipe you tick off
    // before breakfast.
    //
    // Rejected: **making it at the workbench out of fibre**. It would
    // have been reachable in the first ten minutes, which makes halving
    // the pack a ten-minute inconvenience instead of a stretch of the
    // game with its own shape.
    // By hand first, and at the tanner's table for two hides less --
    // exactly the shape every garment above has, and for the reason the
    // rule in `a_workshop_row_is_a_cheaper_way_or_a_piece_of_the_house`
    // states: a workshop row that is the *only* way to a thing is a
    // workshop that gates content, and this game's workshops buy
    // material back, not permission.
    r(239, "hide rucksack",
        &[(BLOCK_LEATHER, 8), (BLOCK_CORD, 4), (BLOCK_WORKED_STICK, 2)],
        (BLOCK_RUCKSACK, 1)),

    // ---- the bowl, and what it is for ----
    //
    // **Pinched by hand, and thrown on the wheel for a clay less**, the
    // shape every piece of pottery here has: the wheel buys material back and
    // never permission (`a_workshop_row_is_a_cheaper_way_or_a_piece_of_the_house`).
    // A pinched bowl is the oldest pot there is -- a thumb pressed into a
    // ball of clay -- which is why it is three clay and not the jug's four.
    // The wheel's mini-game makes two from the same two clay for a potter
    // who keeps time (`minigame::Job::Bowl`).
    r(241, "pinched bowl", &[(BLOCK_CLAY, 3)], (BLOCK_BOWL_RAW, 1)),

    // **A turtle's shell, scraped out, is a bowl** -- the same bowl, not a
    // second kind of one: everything a bowl is for (a stew, milk) already
    // asks for `BLOCK_BOWL`, and a shell bowl that the stew row refused would
    // be a bowl in name. What it changes is *when*: a bowl without a kiln, a
    // season before the kiln, for whoever went down to the warm water and
    // opened a turtle. See `types::BLOCK_TURTLE_SHELL`.
    r(244, "shell bowl", &[(BLOCK_TURTLE_SHELL, 1)], (BLOCK_BOWL, 1)),

    // **An ostrich egg, bored at one end with a flake and emptied**: six eggs'
    // worth -- a meal for a camp rather than a person, which is what
    // "one egg feeds several" comes to on this scale (`food`, the egg's
    // row) -- and the shell back as a jug (`types::JUG_SHELL`), the vessel
    // the game already has, in the shell people have carried water in for as
    // long as there have been ostriches. The flake comes back: boring a hole
    // does not use a flint up, the stakes' rule.
    r(245, "blown egg", &[(BLOCK_OSTRICH_EGG, 1), (BLOCK_FLINT_FLAKE, 1)], (BLOCK_EGG, 6))
        .returns(&[(BLOCK_FLINT_FLAKE, 1), (BLOCK_JUG | JUG_SHELL, 1)]),

    // **The hide frame**: four poles lashed into a square at the corners,
    // which is the whole of it and why it costs less than the rack of two by
    // two (six and three) -- one cell, one skin, and a tannery is a row of
    // them in the sun. Appended rather than beside the rack, because a
    // recipe's place in this list is its number on the wire.
    r(247, "hide frame", &[(BLOCK_STICK, 4), (BLOCK_FIBER, 2)], (BLOCK_HIDE_FRAME, 1)),

    // **A cairn**: six loose stones, piled by hand where it stands -- see
    // `types::BLOCK_CAIRN` for why a mark on the map is a heap in the world.
    // Six rather than the four a block of cobble takes, because a cairn has
    // to be *seen* from a distance and a knee-high heap of four is a rock.
    r(248, "cairn", &[(BLOCK_PEBBLE, 6)], (BLOCK_CAIRN, 1)),

    // **A water compass**: an iron nail stroked on a lodestone until it is a
    // needle, laid on a leaf in a bowl the jug's water goes into. The
    // lodestone and the jug come back -- the stone is what magnetises the
    // needle, not what it is made of, so one lodestone found is every
    // compass a household will make (`returns` is for exactly that). A nail
    // rather than an ingot, because an ingot in a hand row is "smelted in a
    // meadow" (`nothing_that_melts_is_offered_at_a_campfire`), and a nail is
    // already iron worked at the anvil: the needle is iron-age by what it
    // is, and the lodestone by where it is found.
    // **By hand: not the forge, not the bench.** A forge row is a batch
    // in a hearth with a heat and a fuel (`hearth`), and nothing here is
    // heated; a bench row must be a cheaper twin of a hand row
    // (`a_workshop_row_is_a_cheaper_way_or_a_piece_of_the_house`), and
    // a compass only at the bench would be a gate.
    r(249, "water compass",
        &[(BLOCK_NAILS, 1), (BLOCK_LODESTONE, 1), (BLOCK_LEAF_HANDFUL, 1), (BLOCK_BOWL, 1),
          (BLOCK_JUG_WATER, 1)],
        (BLOCK_WATER_COMPASS, 1))
        .returns(&[(BLOCK_LODESTONE, 1), (BLOCK_JUG, 1)]),

    // **The barter stall's row, retired with the stall** (`crafting::RETIRED`,
    // `types::RETIRED_STALL`). Kept for its number, which is its identity on
    // the wire and in a mod's hands; it is never offered and never made. What
    // it names as its result is what a stall out of an old save becomes, a
    // chest (`types::retired_as`): the stall's own id is no block any more,
    // and a row naming one would be the only unknown block in the table.
    r(250, "stall", &[(BLOCK_PLANKS, 3), (BLOCK_STICK, 4), (BLOCK_CLOTH, 1)], (BLOCK_CHEST, 1)),

    // ---- building in stages (`build`) ----
    //
    // **Four handfuls packed into a block, by hand, and the block is the
    // common one.** The other way back is to heap them where they go, which
    // keeps their rock; this is the quick way for a recipe that wants a
    // block, and what it costs is the rock. See `build`'s module doc.
    r(251, "pack earth", &[(BLOCK_HANDFUL_EARTH, 4)], (BLOCK_DIRT, 1)),
    r(252, "pack sand", &[(BLOCK_HANDFUL_SAND, 4)], (BLOCK_SAND, 1)),
    r(253, "pack gravel", &[(BLOCK_HANDFUL_GRAVEL, 4)], (BLOCK_GRAVEL, 1)),
    r(254, "pack clay", &[(BLOCK_HANDFUL_CLAY, 4)], (BLOCK_CLAY, 1)),
    r(255, "heap chips", &[(BLOCK_STONE_CHIPS, 4)], (BLOCK_COBBLESTONE, 1)),

    // **Lime mortar**: lime slaked in a jug of water and beaten into sand,
    // four trowels where clay makes one ("clay mortar", in brickwork's old
    // slot). Early walls are clay-mortared because clay is what there is; a
    // town is lime-mortared because lime goes four times as far.
    r(258, "lime mortar",
        &[(BLOCK_QUICKLIME, 1), (BLOCK_HANDFUL_SAND, 3), (BLOCK_JUG_WATER, 1)],
        (BLOCK_MORTAR, 4))
        .returns(&[(BLOCK_JUG, 1)]),

    // **Daub: clay and earth and straw.** Rejected: dung in it, which is what
    // every wattle-and-daub wall from Kent to the Caucasus has had -- dung is
    // not an item here, on purpose (`types::BLOCK_DUNG`), and a daub row
    // would be the one reason to carry it.
    r(259, "daub",
        &[(BLOCK_HANDFUL_CLAY, 1), (BLOCK_HANDFUL_EARTH, 1), (BLOCK_FIBER, 1)],
        (BLOCK_DAUB, 2)),

    // **Cob: earth and clay kneaded with straw.** One lump is one lift of a
    // wall, so a cell of cob is two of these rows -- earth by the handful,
    // which is what a cob house has always been dug out of the ground it
    // stands on.
    r(260, "cob",
        &[(BLOCK_HANDFUL_EARTH, 2), (BLOCK_HANDFUL_CLAY, 1), (BLOCK_FIBER, 1)],
        (BLOCK_COB, 2)),

    // **Sawn, a log is six boards.** One row a wood, because boards are the
    // boards of the log they came from (`own_rows`). By hand and anywhere: a
    // log and a saw are all it takes, and the sawhorse is for joinery, not a
    // toll on boards. Rejected: *seven or eight*, which would make the saw
    // the only way anyone ever made a board -- a tool that answers every
    // question the same way is a tax, and at six a player far from the kiln
    // with an axe in hand still splits the log where it fell.
    r(264, "sawn planks", &[(BLOCK_LOG, 1), (BLOCK_COPPER_SAW, 1)], (BLOCK_PLANKS, 6))
        .returns(&[(BLOCK_COPPER_SAW, 1)]),
    r(265, "sawn birch", &[(BLOCK_BIRCH_LOG, 1), (BLOCK_COPPER_SAW, 1)], (BLOCK_BIRCH_PLANKS, 6))
        .returns(&[(BLOCK_COPPER_SAW, 1)]),
    r(266, "sawn fir", &[(BLOCK_FIR_LOG, 1), (BLOCK_COPPER_SAW, 1)], (BLOCK_FIR_PLANKS, 6))
        .returns(&[(BLOCK_COPPER_SAW, 1)]),
    r(267, "sawn saxaul", &[(BLOCK_SAXAUL_LOG, 1), (BLOCK_COPPER_SAW, 1)], (BLOCK_SAXAUL_PLANKS, 6))
        .returns(&[(BLOCK_COPPER_SAW, 1)]),
    r(268, "sawn pine", &[(BLOCK_PINE_LOG, 1), (BLOCK_COPPER_SAW, 1)], (BLOCK_PINE_PLANKS, 6))
        .returns(&[(BLOCK_COPPER_SAW, 1)]),
    r(269, "sawn willow", &[(BLOCK_WILLOW_LOG, 1), (BLOCK_COPPER_SAW, 1)], (BLOCK_WILLOW_PLANKS, 6))
        .returns(&[(BLOCK_COPPER_SAW, 1)]),

    // **The sawhorse** is two trestles and a beam: boards and pegs, hands and
    // anywhere, stone-age work that waits for a saw. See `minigame::Game::Saw`.
    r(270, "sawhorse", &[(BLOCK_PLANKS, 3), (BLOCK_STICK, 4), (BLOCK_PEG, 4)], (BLOCK_SAWHORSE, 1)),

    // **The honing stone** is a block of sandstone dressed flat on a stump:
    // the whetstone's rock, two blocks of it, rubbed flat on each other by
    // hand. Not the mason's: a workshop row has to be a cheaper way to
    // something the hands make, and nothing else makes one of these. See `minigame::Game::Whet` for why a player builds one
    // when a whetstone in the pack already sharpens.
    r(271, "honing stone", &[(BLOCK_SANDSTONE, 2), (BLOCK_LOG, 1)], (BLOCK_HONING_STONE, 1)),

    // ...and the whetstone's own hone for the four new edges, one row a kind
    // as the others are ("hone").
    r(272, "hone", &[(BLOCK_COPPER_SAW, 1), (BLOCK_WHETSTONE, 1)], (BLOCK_COPPER_SAW, 1))
        .returns(&[(BLOCK_WHETSTONE, 1)]),
    r(273, "hone", &[(BLOCK_BRONZE_SAW, 1), (BLOCK_WHETSTONE, 1)], (BLOCK_BRONZE_SAW, 1))
        .returns(&[(BLOCK_WHETSTONE, 1)]),
    r(274, "hone", &[(BLOCK_IRON_SAW, 1), (BLOCK_WHETSTONE, 1)], (BLOCK_IRON_SAW, 1))
        .returns(&[(BLOCK_WHETSTONE, 1)]),
    r(275, "hone", &[(BLOCK_BRONZE_CHISEL, 1), (BLOCK_WHETSTONE, 1)], (BLOCK_BRONZE_CHISEL, 1))
        .returns(&[(BLOCK_WHETSTONE, 1)]),
    r(278, "rough saddle",
        &[(BLOCK_LEATHER, 5), (BLOCK_CORD, 3), (BLOCK_PLANKS, 2)],
        (BLOCK_SADDLE, 1)),
    r(279, "rough bags", &[(BLOCK_LEATHER, 4), (BLOCK_CORD, 3)], (BLOCK_SADDLEBAGS, 1)),

    // **The lean-to** (`types::BLOCK_LEAN_TO`): a night's roof by hand, from
    // what any wood gives -- sticks for the ridge, the fork and the ribs, a
    // heap of leaves for the thatch and the bed. Dearer than the straw pallet
    // by the roof, and cheap beside a hut, because it is gone in the morning:
    // the price is paid again every night a player sleeps away from home.
    // Twelve and sixteen since it became the hut three cells long it is drawn
    // as (`lean_to`); six and eight bought a tent two cells long.
    r(280, "lean-to", &[(BLOCK_STICK, 12), (BLOCK_LEAF_HANDFUL, 16)], (BLOCK_LEAN_TO, 1)),

    // ---- ten old answers: the larder, the trapline and the pack ----
    //
    // Appended, at the end, for the saddle's reason. Each row's argument is
    // at the module it serves; what is here is what it costs.
    //
    // **A young cheese**, as it was first made: two bowls of milk and a
    // handful of salt, pressed by hand. Retired (`crafting::RETIRED`): a
    // cheese is set in a barrel with rennet now (`dairy`). Kept for its
    // index.
    r(281, "press cheese", &[(BLOCK_BOWL_MILK, 2), (BLOCK_SALT, 1)], (BLOCK_CURD, 1))
        .returns(&[(BLOCK_BOWL, 2)]),

    // **Must**: two combs stirred into a jug of fresh water. The jug is in
    // the must and comes back when the mead is drunk (`food::served_in`); the
    // sea is refused, as it is for dough (`refuses`).
    r(282, "set mead", &[(BLOCK_HONEY, 2), (BLOCK_JUG_WATER, 1)], (BLOCK_JUG_MUST, 1)),

    // **Pemmican**: the rack's meat pounded into fat with a handful of
    // berries. The fat is the price -- it is what a torch is wadded with --
    // and the dried meat is the rack's, so pemmican is a second step on a
    // larder, not a first one.
    r(283, "pemmican",
        &[(BLOCK_DRIED_MEAT, 2), (BLOCK_FAT, 1), (BLOCK_BERRIES, 1)],
        (BLOCK_PEMMICAN, 2)),

    // **A tarred coat**: a leather tunic worked with two lumps of tar. See
    // `equipment::reek` for what it costs to wear.
    r(285, "tar coat", &[(BLOCK_LEATHER_TUNIC, 1), (BLOCK_TAR, 2)], (BLOCK_TARRED_TUNIC, 1)),

    // **A snare**: a noose of cord between two pegs. Cheap on purpose -- a
    // trapline is several, and what limits it is the walk (`snare`).
    r(286, "snare", &[(BLOCK_CORD, 1), (BLOCK_STICK, 2)], (BLOCK_SNARE, 1)),

    // **A pit's cover**: sticks laid across and leaves over them. The pit
    // itself is dug, not crafted (`pitfall`).
    r(287, "pit cover", &[(BLOCK_STICK, 4), (BLOCK_LEAF_HANDFUL, 4)], (BLOCK_PIT_COVER, 1)),

    // **A salt pan**: two blocks of clay puddled flat and rimmed by hand.
    // Unfired, because a pan in the sun on the shore is a bed of clay and
    // not a pot, and a kiln between the player and the first pan would put
    // the sun's salt behind the fire's.
    r(288, "salt pan", &[(BLOCK_CLAY, 2)], (BLOCK_SALT_PAN, 1)),

    // **Snowshoes**: four sticks bent into two frames, laced with cord.
    r(289, "snowshoes", &[(BLOCK_STICK, 4), (BLOCK_CORD, 2)], (BLOCK_SNOWSHOES, 1)),

    // **Nettle cloth**: six strips of bast to a bolt, where four bolls of
    // cotton make one. Dearer because a nettle is a stalk with a strip of
    // fibre in it and a boll is nothing but fibre -- and it is the cloth of
    // the country cotton will not grow in, so the dearer bolt is the one
    // within reach. The bast is a knife's work at the nettle bed (the
    // server's `strip_nettle`).
    r(290, "nettle cloth", &[(BLOCK_NETTLE_BAST, 6)], (BLOCK_CLOTH, 1)),

    // **A haystack is eight hay built up by hand**, with nothing else and
    // nowhere in particular: the work was the cutting and the drying
    // (`rack::HAY_SECONDS`), and a stack that wanted a bench or a cord would
    // be a price on carrying it, not on making it. At the end of the table
    // because a row's index is what the client sends.
    r(293, "haystack", &[(BLOCK_HAY, HAYSTACK_HOLDS as u32)], (BLOCK_HAYSTACK, 1)),

    // **A map**: tanned hide sewn edge to edge and a lump of charcoal to
    // draw with. Two rows, at the end of the table because a row's index
    // is what the client sends.
    //
    // **By hand for three hides, at the currier's bench for two**, which
    // is this game's standing shape for a workshop
    // (`a_workshop_row_is_a_cheaper_way_or_a_piece_of_the_house`): the
    // bench is never a gate, it is the cheaper way. The rejected version
    // was the bench row alone, on the argument that a map is not a thing
    // you improvise at a campfire -- and it would have been the one gate
    // in the game standing in front of *knowing where you are*, which is
    // the worst possible thing to lock: a player lost in the hills cannot
    // walk home to the tannery to find out where home is.
    //
    // What the map costs is not really the hides anyway. It is that the
    // sheet records nothing until it is carried (`trail::Trail`), so a map
    // made late is a map of what you do next -- which is the reason to
    // make one before the long walk rather than after it.
    //
    // Coal rather than ash: ash is a coating a field wants
    // (`wildfire::ASH_DRESSING_FACTOR`) and it is what is left of a fire,
    // where a lump of coal or charcoal (one id, `BLOCK_COAL`) is what a
    // player dug for or built a pit for -- and a mark that does not wash
    // off is charcoal's whole property.
    r(294, "map", &[(BLOCK_LEATHER, 3), (BLOCK_COAL, 1)], (BLOCK_MAP, 1)),

    // ---- the second round of wild plants ----
    //
    // **The steppe's poultice**, for the plantain's reason: a wound is
    // dressed with what grows near it, and on the dry steppe that is yarrow,
    // not the plantain of the trodden wet meadow. The same dressing by a
    // third road; which road is where the player is standing.
    r(296, "herb poultice", &[(BLOCK_YARROW, 2), (BLOCK_FIBER, 1)], (BLOCK_POULTICE, 1)),

    // **A tumbleweed pulled apart is fibre**: three strands of the dry stems,
    // which is the kiln's straw and the torch's wad on a steppe with no
    // meadow grass on it. Less than it would give burnt whole in minutes of
    // cooking; more than it gives as tinder in everything else. Which one is
    // the decision.
    r(297, "tumbleweed tow", &[(BLOCK_TUMBLEWEED, 1)], (BLOCK_FIBER, 3)),

    // ---- the arms (`arms`) ----
    //
    // **A bow is the carcass's second use.** Sinew was the handle's lashing
    // and nothing else; now it is also the string, so the first deer a
    // player butchers is the deer that arms them for the second. The stave
    // is two worked sticks -- the knife's work, as a haft is.
    r(298, "bow", &[(BLOCK_WORKED_STICK, 2), (BLOCK_SINEW, 2)], (crate::arms::BLOCK_BOW, 1)),

    // ...and the composite: the simple bow backed with sinew and bellied
    // with bone, set in resin. **By hand, not at the joiner's bench**: a
    // workshop row is a cheaper way to something a hand can make, and there
    // is no other way to this one -- the bone and the resin are what "later"
    // costs. **Its own bow, not an
    // improvement worked onto the old one** -- the stave is taken apart and
    // built again, so what comes out is new and unworn, and a worn bow is
    // worth turning into one.
    r(299, "composite bow",
        &[(crate::arms::BLOCK_BOW, 1), (BLOCK_BONE, 2), (BLOCK_SINEW, 2), (BLOCK_RESIN, 1)],
        (crate::arms::BLOCK_COMPOSITE_BOW, 1)),

    // **The heads**: knapped, carved or hammered. A flake is two points or a
    // shattered flake, on the knife head's terms but kinder -- a small point
    // is less to get wrong than a blade. A bone is three, carved. An ingot is
    // six, cut and beaten cold with a hammer held for the work (`used_tool`).
    //
    // **Not at the kiln**, where every other metal thing is worked, and the
    // reason is the kiln's own rule: a hearth infers its row from what is in
    // the tray, and a bar alone is already hooks (copper) and nails (iron). A
    // point is small enough to cut off a bar and beat to shape without the
    // fire, and the hammer is what says so -- a bar and a hammer in the pack
    // is a quiver's worth of heads.
    r(300, "flint points", &[(BLOCK_FLINT_FLAKE, 1)], (crate::arms::BLOCK_FLINT_ARROWHEAD, 2))
        .fails(0.3),
    r(301, "bone points", &[(BLOCK_BONE, 1)], (crate::arms::BLOCK_BONE_ARROWHEAD, 3)),
    r(302, "copper points",
        &[(BLOCK_COPPER_INGOT, 1), (BLOCK_STONE_HAMMER, 1)],
        (crate::arms::BLOCK_COPPER_ARROWHEAD, 6))
        .returns(&[(BLOCK_STONE_HAMMER, 1)]),
    r(303, "bronze points",
        &[(BLOCK_BRONZE_INGOT, 1), (BLOCK_STONE_HAMMER, 1)],
        (crate::arms::BLOCK_BRONZE_ARROWHEAD, 6))
        .returns(&[(BLOCK_STONE_HAMMER, 1)]),
    r(304, "iron points",
        &[(BLOCK_IRON_INGOT, 1), (BLOCK_STONE_HAMMER, 1)],
        (crate::arms::BLOCK_IRON_ARROWHEAD, 6))
        .returns(&[(BLOCK_STONE_HAMMER, 1)]),

    // **An arrow is a head, a stick split in two, and a feather each.** The
    // feather is why a bird is worth the chase: without fletching a shaft
    // tumbles, and the grouse off the forest floor is the only place a
    // stone-age hand gets one.
    r(305, "flint arrows",
        &[(crate::arms::BLOCK_FLINT_ARROWHEAD, 2), (BLOCK_STICK, 1), (BLOCK_FEATHER, 2)],
        (crate::arms::BLOCK_FLINT_ARROW, 2)),
    r(306, "bone arrows",
        &[(crate::arms::BLOCK_BONE_ARROWHEAD, 2), (BLOCK_STICK, 1), (BLOCK_FEATHER, 2)],
        (crate::arms::BLOCK_BONE_ARROW, 2)),
    r(307, "copper arrows",
        &[(crate::arms::BLOCK_COPPER_ARROWHEAD, 2), (BLOCK_STICK, 1), (BLOCK_FEATHER, 2)],
        (crate::arms::BLOCK_COPPER_ARROW, 2)),
    r(308, "bronze arrows",
        &[(crate::arms::BLOCK_BRONZE_ARROWHEAD, 2), (BLOCK_STICK, 1), (BLOCK_FEATHER, 2)],
        (crate::arms::BLOCK_BRONZE_ARROW, 2)),
    r(309, "iron arrows",
        &[(crate::arms::BLOCK_IRON_ARROWHEAD, 2), (BLOCK_STICK, 1), (BLOCK_FEATHER, 2)],
        (crate::arms::BLOCK_IRON_ARROW, 2)),

    // **Fly agaric on an arrow**: the spear's paste, one toadstool an arrow
    // rather than two a spear, because an arrow carries it for three hits
    // (`arms::POISON_DOSES`) and the spear for one -- and because an arrow
    // is a thing that is loosed, missed with and lost, where the spear stays
    // in the hand. The same kind of row as the spear's: it works the arrow it
    // takes and hands it back smeared, one arrow at a time, and an arrow that
    // has spent a dose or two is the one it picks first (`worked_slot`).
    r(310, "venom flint",
        &[(crate::arms::BLOCK_FLINT_ARROW, 1), (BLOCK_TOADSTOOL, 1)],
        (crate::arms::BLOCK_FLINT_ARROW | ((crate::arms::POISON_DOSES as BlockId) << VARIANT_SHIFT), 1)),
    r(311, "venom bone",
        &[(crate::arms::BLOCK_BONE_ARROW, 1), (BLOCK_TOADSTOOL, 1)],
        (crate::arms::BLOCK_BONE_ARROW | ((crate::arms::POISON_DOSES as BlockId) << VARIANT_SHIFT), 1)),
    r(312, "venom copper",
        &[(crate::arms::BLOCK_COPPER_ARROW, 1), (BLOCK_TOADSTOOL, 1)],
        (crate::arms::BLOCK_COPPER_ARROW | ((crate::arms::POISON_DOSES as BlockId) << VARIANT_SHIFT), 1)),
    r(313, "venom bronze",
        &[(crate::arms::BLOCK_BRONZE_ARROW, 1), (BLOCK_TOADSTOOL, 1)],
        (crate::arms::BLOCK_BRONZE_ARROW | ((crate::arms::POISON_DOSES as BlockId) << VARIANT_SHIFT), 1)),
    r(314, "venom iron",
        &[(crate::arms::BLOCK_IRON_ARROW, 1), (BLOCK_TOADSTOOL, 1)],
        (crate::arms::BLOCK_IRON_ARROW | ((crate::arms::POISON_DOSES as BlockId) << VARIANT_SHIFT), 1)),

    // **The shields, by the ages.** Boards and a batten, lashed: the stone
    // age's, and it turns most of a wolf. Rawhide shrunk over it: the one the
    // tannery makes worth having. A bronze rim and boss: the one a smith
    // makes. Each is the last with something added, so the ladder is a
    // shield carried up it rather than three shields bought.
    r(315, "wooden shield",
        &[(BLOCK_PLANKS, 3), (BLOCK_WORKED_STICK, 1), (BLOCK_CORD, 1)],
        (crate::arms::BLOCK_WOODEN_SHIELD, 1)),
    r(316, "hide shield",
        &[(crate::arms::BLOCK_WOODEN_SHIELD, 1), (BLOCK_HIDE, 1), (BLOCK_SINEW, 1)],
        (crate::arms::BLOCK_HIDE_SHIELD, 1)),
    r(317, "bound shield",
        &[(crate::arms::BLOCK_HIDE_SHIELD, 1), (BLOCK_BRONZE_INGOT, 2), (BLOCK_STONE_HAMMER, 1)],
        (crate::arms::BLOCK_BOUND_SHIELD, 1))
        .returns(&[(BLOCK_STONE_HAMMER, 1)]),

    // **A club is a log with the knot left on.** The cheapest weapon in the
    // game and the slowest, and the one that knocks a shield aside
    // (`combat::knocks_guard`): what a stone-age hand brings to a fight with
    // somebody who has a shield and it does not.
    r(318, "club", &[(BLOCK_LOG, 1)], (crate::arms::BLOCK_CLUB, 1)),

    // **What a cache is buried in** (`cache`). The bundle is a raw hide and
    // a cord -- the first hunt and an afternoon's twisting, so the first
    // days have one. The pot is a fired crucible with a fired bowl turned
    // over its mouth: two things out of the kiln, so it comes a season later
    // and is dearer, which is what buys the dry and the lid against the
    // boars. Rejected: a pot thrown on the wheel as its own piece of
    // pottery -- a fourth raw pot to dry and fire for a shape the crucible
    // and the bowl already are between them.
    r(319, "hide bundle",
        &[(BLOCK_HIDE, 1), (BLOCK_CORD, 1)],
        (crate::cache::BLOCK_CACHE_BUNDLE, 1)),
    r(320, "lidded pot", &[(BLOCK_VESSEL, 1), (BLOCK_BOWL, 1)], (crate::cache::BLOCK_CACHE_POT, 1)),

    // **Honing on horsetail** (`types::BLOCK_HORSETAIL`): every edge the
    // whetstone keeps, kept on two bundles of scouring rush, which are spent
    // doing it. The same gesture and the same name as the whetstone's rows,
    // so the menu has one word for it; what differs is what comes back --
    // the stone does, the rush does not. **The decision is the walk**: a
    // whetstone is cut once and carried for good, the horsetail is at every
    // stream and gone after the hone. Rejected: horsetail honing worse than
    // the stone -- a hone that half worked would be a whetstone with a
    // penalty, and a player would never choose it.
    r(321, "hone", &[(BLOCK_STONE_AXE, 1), (BLOCK_HORSETAIL, 2)], (BLOCK_STONE_AXE, 1)),
    r(322, "hone", &[(BLOCK_STONE_PICKAXE, 1), (BLOCK_HORSETAIL, 2)], (BLOCK_STONE_PICKAXE, 1)),
    r(323, "hone", &[(BLOCK_WEDGED_AXE, 1), (BLOCK_HORSETAIL, 2)], (BLOCK_WEDGED_AXE, 1)),
    r(324, "hone", &[(BLOCK_WEDGED_PICKAXE, 1), (BLOCK_HORSETAIL, 2)], (BLOCK_WEDGED_PICKAXE, 1)),
    r(325, "hone", &[(BLOCK_COPPER_KNIFE, 1), (BLOCK_HORSETAIL, 2)], (BLOCK_COPPER_KNIFE, 1)),
    r(326, "hone", &[(BLOCK_COPPER_AXE, 1), (BLOCK_HORSETAIL, 2)], (BLOCK_COPPER_AXE, 1)),
    r(327, "hone", &[(BLOCK_COPPER_PICKAXE, 1), (BLOCK_HORSETAIL, 2)], (BLOCK_COPPER_PICKAXE, 1)),
    r(328, "hone", &[(BLOCK_COPPER_SHOVEL, 1), (BLOCK_HORSETAIL, 2)], (BLOCK_COPPER_SHOVEL, 1)),
    r(329, "hone", &[(BLOCK_BRONZE_KNIFE, 1), (BLOCK_HORSETAIL, 2)], (BLOCK_BRONZE_KNIFE, 1)),
    r(330, "hone", &[(BLOCK_BRONZE_AXE, 1), (BLOCK_HORSETAIL, 2)], (BLOCK_BRONZE_AXE, 1)),
    r(331, "hone", &[(BLOCK_BRONZE_PICKAXE, 1), (BLOCK_HORSETAIL, 2)], (BLOCK_BRONZE_PICKAXE, 1)),
    r(332, "hone", &[(BLOCK_IRON_KNIFE, 1), (BLOCK_HORSETAIL, 2)], (BLOCK_IRON_KNIFE, 1)),
    r(333, "hone", &[(BLOCK_IRON_AXE, 1), (BLOCK_HORSETAIL, 2)], (BLOCK_IRON_AXE, 1)),
    r(334, "hone", &[(BLOCK_IRON_PICKAXE, 1), (BLOCK_HORSETAIL, 2)], (BLOCK_IRON_PICKAXE, 1)),
    r(335, "hone", &[(BLOCK_COPPER_SAW, 1), (BLOCK_HORSETAIL, 2)], (BLOCK_COPPER_SAW, 1)),
    r(336, "hone", &[(BLOCK_BRONZE_SAW, 1), (BLOCK_HORSETAIL, 2)], (BLOCK_BRONZE_SAW, 1)),
    r(337, "hone", &[(BLOCK_IRON_SAW, 1), (BLOCK_HORSETAIL, 2)], (BLOCK_IRON_SAW, 1)),
    r(338, "hone", &[(BLOCK_BRONZE_CHISEL, 1), (BLOCK_HORSETAIL, 2)], (BLOCK_BRONZE_CHISEL, 1)),

    // ---- tarring a torch that is already made ----
    //
    // **A fibre torch worked over with what makes a wad last**: a lump of
    // tallow for two, a lump of resin scored off a pine for one, a lump of
    // tar for four. The rows above make tarred torches from bare sticks;
    // these are for the player standing in a cave mouth with a stack of
    // grass torches and a lump of fat, who should not have to unwind them
    // first. A torch already tarred is refused (`refuses`): soaking it
    // again would spend the fat for nothing.
    r(339, "tallow dip", &[(BLOCK_TORCH, 2), (BLOCK_FAT, 1)], (BLOCK_TORCH | TARRED, 2)),
    r(340, "resin torch", &[(BLOCK_TORCH, 1), (BLOCK_RESIN, 1)], (BLOCK_TORCH | TARRED, 1)),
    r(341, "pitch torch", &[(BLOCK_TORCH, 4), (BLOCK_TAR, 1)], (BLOCK_TORCH | TARRED, 4)),

    // ---- a coast's roof and bed ----
    //
    // **Dried seagrass does what the meadow's dry grass does, and only
    // that** (`types::BLOCK_DRIED_SEAGRASS`): a thatch roof and a straw bed,
    // for the same handfuls and the same sticks as the fibre rows above. The
    // same thing they make, not a better one -- the decision is where a
    // player lives, not which roof wins. Rejected: a roof and a bed of seagrass
    // of their own, two more blocks that would draw and sleep exactly like
    // the straw ones. And not cord: eelgrass was never what a rope was
    // twisted from, and the shore keeps its own use only if the meadow's is
    // not also its.
    r(344, "seagrass roof", &[(BLOCK_DRIED_SEAGRASS, 4), (BLOCK_STICK, 1)], (BLOCK_THATCH_SLAB, 2)),
    r(345, "seagrass bed", &[(BLOCK_DRIED_SEAGRASS, 5), (BLOCK_STICK, 2)], (BLOCK_STRAW_BED, 1)),

    // ---- the butcher's table ----
    //
    // **Two logs and a hand's joinery** (`butchery`): a round of end grain
    // for the top, split boards for the legs and the pegs that hold them. In
    // the hands, as the workshops are (`workbench` above): a station is what
    // a camp is built round, and one that needed a bench first would be a
    // table nobody puts up at the far camp where the hares are.
    r(346, "butcher table", &[(BLOCK_LOG, 2), (BLOCK_PLANKS, 2), (BLOCK_PEG, 6)], (BLOCK_BUTCHER_TABLE, 1)),

    // ---- clothing under armour, and over it ----
    //
    // **All five in the hands**, as the rest of the clothes are: a needle of
    // bone and a thong is the whole workshop for a cape, a cloak, a shoe, a
    // quilted coat and a pair of mittens. What each costs is its material,
    // and the materials are what put them at different moments: hay and
    // cord on the second day, raw hide from the first deer, fur from the
    // first fox, wool from the first sheep, cloth from a bolt.
    //
    // The cape is hay because that is what it was -- grass bound to a cord
    // -- and the shoes raw hide rather than leather, because a shoe like
    // this is what was worn before there was a tannery to make a boot.
    r(349, "grass cape", &[(BLOCK_HAY, 6), (BLOCK_CORD, 2)], (BLOCK_GRASS_CAPE, 1)),
    r(350, "wool cloak", &[(BLOCK_WOOL, 6), (BLOCK_CORD, 1)], (BLOCK_WOOL_CLOAK, 1)),
    r(351, "leather shoes", &[(BLOCK_HIDE, 2), (BLOCK_FIBER, 1)], (BLOCK_LEATHER_SHOES, 1)),
    r(352, "quilted jacket", &[(BLOCK_CLOTH, 4), (BLOCK_WOOL, 2), (BLOCK_FIBER, 2)], (BLOCK_QUILTED_JACKET, 1)),
    r(353, "fur mittens", &[(BLOCK_PELT, 1), (BLOCK_SINEW, 1)], (BLOCK_FUR_MITTENS, 1)),

    // ---- the mortar ----
    //
    // **A stone pecked hollow with a pebble, and a second pebble for the
    // pestle** (`mortar`): the first stone-age kitchen tool there is, older
    // than the pot. Two cobbles because the hollow is pecked out of one and
    // the other is spent as the hammerstone's anvil and its chips; the
    // pecking pebble comes back, the pestle stays with the bowl. In the
    // hands, on the first day: the mortar's worth is in what it is near --
    // the meadow's herbs, the heath, the bog -- and a mortar that waited for
    // a workshop would wait for a camp that has already settled.
    r(356, "stone mortar", &[(BLOCK_COBBLESTONE, 2), (BLOCK_PEBBLE, 2)], (crate::mortar::BLOCK_MORTAR_BOWL, 1))
        .returns(&[(BLOCK_PEBBLE, 1)]),

    // ---- the churn ----
    //
    // **A barrel's staves and hoop, narrower and taller, and a dasher on a
    // stick** (`churn`): four boards where the barrel is six, because the
    // tub is a third of the barrel, a cord for the hoop, and the stick the
    // dasher's cross is pegged to. In the hands, as the barrel is: a cooper
    // works with a knife and a mallet, not at a bench.
    r(357, "churn", &[(BLOCK_PLANKS, 4), (BLOCK_CORD, 1), (BLOCK_STICK, 1)], (crate::churn::BLOCK_CHURN, 1)),

    // ---- the spit ----
    //
    // **Three sticks**: two cut where a branch forks, driven in either side
    // of the ring, and a green one peeled for the pole (`spit`). The
    // cheapest thing in the kitchen, and the first day's: the spit's price
    // is the standing at the fire, not the making.
    r(359, "spit", &[(BLOCK_STICK, 3)], (crate::spit::BLOCK_SPIT, 1)),

    // ---- the grindstone ----
    //
    // **A sandstone pecked round, an axle and a crank of wood, and a frame
    // and trough of boards** (`grindstone`): two sandstones because the
    // round is cut from a slab and the waste is most of the second. In the
    // hands, as the mortar is pecked: a workshop row would have needed a
    // hand twin anyway (`a_workshop_row_is_a_cheaper_way_or_a_piece_of_the_house`),
    // and a wheel is one thing made once, not a row a hammer cheapens.
    r(360, "grindstone",
        &[(BLOCK_SANDSTONE, 2), (BLOCK_PLANKS, 3), (BLOCK_STICK, 2)],
        (crate::grindstone::BLOCK_GRINDSTONE, 1)),
];
