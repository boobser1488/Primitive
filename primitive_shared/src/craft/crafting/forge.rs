//! Made beside a kiln: `Station::Forge` (`types::BLOCK_KILN`). Firing,
//! melting and casting -- the fire that is hot enough.
//!
//! One line a recipe: `r(index, name, inputs, output)`, then `.returns(..)`
//! for what comes back and `.fails(..)` for a chance of nothing. The index
//! is the recipe's identity on the wire -- see `crafting::RECIPES` before
//! adding a row, which takes the next free one, never a used one.

use super::{r, Row};
use crate::types::*;

pub(super) const ROWS: &[Row] = &[
    // ...and the three metal ones, forged rather than cast, for exactly
    // the reason the knife is (see the note over "copper knife"): a
    // point is nothing but its thin part, and what cools in a mould is
    // coarse where it is thinnest.
    //
    // **A cord rather than a sinew, and that is not decoration.** The
    // metal knives are an ingot, a haft and a sinew; with the same
    // three the spear would be the *same recipe* as the knife, and a
    // hearth loaded with them would make whichever row came first --
    // which is exactly what happened, and what
    // `the_only_recipes_that_shadow_each_other_are_the_ones_that_should`
    // caught. A cord is also what the flint spear is bound with, for
    // the reason written there: a point that turns in its seat on the
    // first thrust is a stick.
    r(44, "copper spear",
        &[(BLOCK_COPPER_INGOT, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_CORD, 1)],
        (BLOCK_COPPER_SPEAR, 1)),
    r(45, "bronze spear",
        &[(BLOCK_BRONZE_INGOT, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_CORD, 1)],
        (BLOCK_BRONZE_SPEAR, 1)),
    r(46, "iron spear",
        &[(BLOCK_IRON_INGOT, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_CORD, 1)],
        (BLOCK_IRON_SPEAR, 1)),

    // **Four to one, five out, and it was three to one with a loss.**
    // Three to one is a quarter tin: bell metal, which rings and
    // shatters, and it made tin the dearest thing in the bronze age by
    // a factor the history never had. Tool bronze was eight to twelve
    // per cent. Ten per cent here would be nine copper ingots in one
    // pot, which is a pour no crucible in this world holds and a first
    // bronze nobody reaches; four and one is a fifth tin, the hard end
    // of working bronze, and what the pot can take. The metal is
    // conserved -- five in, five out -- because nothing about a
    // mixture creates metal and nothing about this one loses it.
    //
    // At the kiln rather than at a campfire, and that is the one
    // place this world's fires are ranked by anything but heat:
    // melting a metal that is already metal is easy, and getting the
    // *proportion* right is not. An alloy poured at the wrong
    // temperature is a lump of the wrong thing.
    r(50, "bronze ingot",
        &[(BLOCK_COPPER_INGOT, 4), (BLOCK_TIN_INGOT, 1), (BLOCK_VESSEL, 1), (BLOCK_MOULD, 1)],
        (BLOCK_BRONZE_INGOT, 5))
        .returns(&[(BLOCK_VESSEL, 1), (BLOCK_MOULD, 1)]),

    // The nine metal tools. Each is an ingot, a haft and a strap of
    // hide, worked at the fire -- one step, where a flint tool is four,
    // because casting *is* one step and knapping is not. See
    // `types::BLOCK_COPPER_KNIFE`.
    //
    // The metal cost climbs with the size of the head and not with the
    // age: a knife is one ingot at every tier and a pick is three. What
    // makes iron expensive is that iron ore is thirteen seconds of
    // hardness behind a copper pick, not that its recipes ask for more.
    //
    // The hide is what ties the age to the animals. Fibre held a flint
    // head on; it will not hold a metal one, and the strap comes off a
    // deer or a boar -- so a player who wants bronze has to have hunted
    // something bigger than a hare.
    // **The knife stays whole, and it is not an oversight.** A cast
    // edge is a bad edge: metal that cools in a mould is coarse and
    // brittle where it is thinnest, and a blade is nothing but its thin
    // part. What you do to a blade is beat it -- hammering closes the
    // grain and hardens it, which is the one thing casting cannot do.
    // So the knife is forged from the bar in a single row at the fire,
    // and the four things that are *mass* rather than edge -- an axe, a
    // pick, a shovel, a hoe -- are poured. See the copper bench below.
    r(73, "copper knife",
        &[(BLOCK_COPPER_INGOT, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_SINEW, 1)],
        (BLOCK_COPPER_KNIFE, 1)),

    // ---- 1.9: the copper bench ----
    //
    // **Two rows where there was one**, and the mould is the reason.
    // What comes out of a mould is a *casting*; a casting is not a tool
    // until it is on a stick. The single row asked for a worked stick
    // and a strap of hide and never showed you the piece they were
    // binding, which made them read as a tax on the ingot rather than
    // as the second half of a job. See `types::BLOCK_COPPER_AXE_HEAD`.
    //
    // **Why the crucible is in three of these four rows and not the
    // fourth**, which is the part that looks arbitrary and is not.
    // A hearth is not told which recipe to run: it *infers* one from
    // what is loaded into it (see `hearth::next_recipe`), and two
    // recipes with the same load are one recipe -- the second is
    // unreachable for ever, silently. Four castings that all read
    // "some copper and a mould" would be one casting. So each has to
    // ask for something the others do not, and the honest difference
    // between them is size: an axe, a pick and a shovel are poured from
    // a crucible, and a hoe blade is a finger of metal that goes
    // straight into the mould.
    //
    // That leaves a clean ladder -- hoe, shovel, axe, pick -- where each
    // asks for everything the one below it asks for and more, which is
    // exactly the relation the hearth already uses to tell a bronze axe
    // from an iron one. Load one ingot for a hoe blade and three for a
    // pick.
    //
    // The crucible and the mould both come back, as they do from every
    // other pour. **The metal price is unchanged**: a copper axe was two
    // ingots and is two ingots, a pick was three and is three. This
    // changes what the recipe *shows*, not what it charges.
    r(74, "hoe casting", &[(BLOCK_COPPER_INGOT, 1), (BLOCK_MOULD, 1)], (BLOCK_COPPER_HOE_HEAD, 1))
        .returns(&[(BLOCK_MOULD, 1)]),
    r(75, "shovel casting",
        &[(BLOCK_COPPER_INGOT, 1), (BLOCK_VESSEL, 1), (BLOCK_MOULD, 1)],
        (BLOCK_COPPER_SHOVEL_HEAD, 1))
        .returns(&[(BLOCK_VESSEL, 1), (BLOCK_MOULD, 1)]),
    r(76, "axe casting",
        &[(BLOCK_COPPER_INGOT, 2), (BLOCK_VESSEL, 1), (BLOCK_MOULD, 1)],
        (BLOCK_COPPER_AXE_HEAD, 1))
        .returns(&[(BLOCK_VESSEL, 1), (BLOCK_MOULD, 1)]),
    r(77, "pick casting",
        &[(BLOCK_COPPER_INGOT, 3), (BLOCK_VESSEL, 1), (BLOCK_MOULD, 1)],
        (BLOCK_COPPER_PICK_HEAD, 1))
        .returns(&[(BLOCK_VESSEL, 1), (BLOCK_MOULD, 1)]),
    r(82, "bronze knife",
        &[(BLOCK_BRONZE_INGOT, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_SINEW, 1)],
        (BLOCK_BRONZE_KNIFE, 1)),
    r(83, "bronze axe",
        &[(BLOCK_BRONZE_INGOT, 2), (BLOCK_WORKED_STICK, 1), (BLOCK_SINEW, 1)],
        (BLOCK_BRONZE_AXE, 1)),
    r(84, "bronze pick",
        &[(BLOCK_BRONZE_INGOT, 3), (BLOCK_WORKED_STICK, 1), (BLOCK_SINEW, 1)],
        (BLOCK_BRONZE_PICKAXE, 1)),
    r(85, "iron knife",
        &[(BLOCK_IRON_INGOT, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_SINEW, 2)],
        (BLOCK_IRON_KNIFE, 1)),
    r(86, "iron axe",
        &[(BLOCK_IRON_INGOT, 2), (BLOCK_WORKED_STICK, 1), (BLOCK_SINEW, 2)],
        (BLOCK_IRON_AXE, 1)),
    r(87, "iron pick",
        &[(BLOCK_IRON_INGOT, 3), (BLOCK_WORKED_STICK, 1), (BLOCK_SINEW, 2)],
        (BLOCK_IRON_PICKAXE, 1)),

    // Clay fired hard. Four at a time because a kiln is loaded and
    // lit, not fed one brick at a time.
    r(90, "bricks", &[(BLOCK_CLAY, 4)], (BLOCK_BRICK, 4)),

    // ...and hardened. The kiln's real job, and the reason a player
    // builds one before they have any metal to put in it.
    //
    // **No charcoal in it any more.** The lump used to be an
    // ingredient, from before a fire had a temperature: it was the only
    // way to say "this needs a hot fire". The fuel slot says that now
    // (`hearth::needs_degrees`), and a pot that ate a lump of charcoal
    // as if it were clay was an ingredient nobody could have put in a
    // pot. What firing costs instead is the kiln's time
    // (`hearth::batch_seconds`, four minutes a piece now) and the wood that burns through them.
    r(99, "fire vessel", &[(BLOCK_VESSEL_RAW, 1)], (BLOCK_VESSEL, 1)),
    r(101, "fire mould", &[(BLOCK_MOULD_RAW, 1)], (BLOCK_MOULD, 1)),
    r(138, "fire jug", &[(BLOCK_JUG_RAW, 1)], (BLOCK_JUG, 1)),

    // ...and fired in a kiln as well as in a pit, because a raw brick a
    // kiln refused would be a brick a player shaped for a kiln they
    // already had and could not use.
    r(153, "fire bricks", &[(BLOCK_BRICK_RAW, 4)], (BLOCK_BRICK, 4)),

    // **Cementation: a bar packed in charcoal in a closed kiln until the
    // carbon has gone into it.** Two charcoal a bar, because the packing is
    // burnt through, and five minutes of kiln, a working day of the world.
    // In the kiln rather than the bloomery: a bloom wants a draught and a bar
    // wants to be shut away from one, and a closed clay box is what a kiln
    // already is. What comes out is steel that is still soft -- the hardness
    // is the quench, in the tool rows under this one.
    r(157, "steel", &[(BLOCK_IRON_INGOT, 1), (BLOCK_COAL, 2)], (BLOCK_STEEL_INGOT, 1)),

    // **Forged from steel and quenched.** The iron tools' own rows, with
    // steel bars where the iron was and a jug of water to plunge the edge
    // into. What comes out is the *iron* tool with its hardened bit set
    // (`tools::HARDENED`) -- the same axe, steeled, which is what a steeled
    // axe is -- and the jug comes back empty. Any water quenches: a smith's
    // brine was salt on purpose.
    //
    // Rejected: a separate quench row taking a finished iron tool. A hearth
    // counts its ingredients by kind and hands back fresh stacks, so it
    // would mend the tool's wear on the way through, and a player would
    // steel a worn-out axe to get a new one.
    r(158, "steel knife",
        &[(BLOCK_STEEL_INGOT, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_SINEW, 2), (BLOCK_JUG_WATER, 1)],
        (BLOCK_IRON_KNIFE | crate::tools::HARDENED, 1))
        .returns(&[(BLOCK_JUG, 1)]),
    r(159, "steel axe",
        &[(BLOCK_STEEL_INGOT, 2), (BLOCK_WORKED_STICK, 1), (BLOCK_SINEW, 2), (BLOCK_JUG_WATER, 1)],
        (BLOCK_IRON_AXE | crate::tools::HARDENED, 1))
        .returns(&[(BLOCK_JUG, 1)]),
    r(160, "steel pick",
        &[(BLOCK_STEEL_INGOT, 3), (BLOCK_WORKED_STICK, 1), (BLOCK_SINEW, 2), (BLOCK_JUG_WATER, 1)],
        (BLOCK_IRON_PICKAXE | crate::tools::HARDENED, 1))
        .returns(&[(BLOCK_JUG, 1)]),

    // ---- joinery: the frame, and nails for the iron age ----
    //
    // See "---- furniture ----" above for what a frame is for and why there
    // are two ways to make one. At the end of the table because a row's
    // index is its identity on the wire.
    //
    // **A dozen nails to a bar**, drawn out and cut at a kiln at a forging
    // heat, as a knife is. A dozen rather than more because a nail is a
    // real piece of iron -- a hand-cut nail weighed as much as a coin did --
    // and a bar that nailed a whole house would make the choice between a
    // nailed frame and a knife no choice at all.
    //
    // **A bar alone, and that is what a kiln loaded with a bar alone
    // makes.** Every other iron row at the kiln asks for the bar *and*
    // something (coal to steel it, a haft and cord for a knife), so they are
    // supersets of this one and `hearth::next_recipe` prefers them the
    // moment the rest is in; a player loading a bar and then its haft has
    // the whole of a forty-five second batch to do it in. Rejected: a second
    // ingredient only to keep nails out of the kiln's way -- a pebble for an
    // "anvil" -- which would be a thing to carry that stands for nothing.
    r(181, "nails", &[(BLOCK_IRON_INGOT, 1)], (BLOCK_NAILS, 12)),

    // **Four hooks from an ingot, at the forge.** A hook is a bent wire,
    // hammered, and the one thing about a rod that copper is needed for; a
    // whole ingot a rod would price fishing against a knife. A load of one
    // bar and nothing else, as the nails are, so the copper knife and spear
    // -- which load the same bar and more -- are supersets the hearth
    // prefers once the rest is in (`hearth::next_recipe`).
    r(186, "copper hooks", &[(BLOCK_COPPER_INGOT, 1)], (BLOCK_COPPER_HOOK, 4)),

    // **Tiles are fired straight from clay, in the kiln**, the way the kiln's
    // own bricks row fires them: a tile is a thin brick, and a pit kiln's
    // pots are not what a roof is laid from. Rejected: a raw tile to shape
    // by hand and fire in either kiln, as the raw brick is. It is one more
    // row, one more picture and one more item in a pack for a roof that
    // wants a kiln's heat to shed rain anyway.
    //
    // **Tempered with sand**, as a thin sheet of clay has to be or it cracks
    // in the firing -- and that sand is also what keeps this row apart from
    // the kiln's bricks. A hearth reads its recipe off the tray
    // (`hearth::the_only_recipes_that_shadow_each_other_are_the_ones_that_should`),
    // and clay alone in the tray would have been bricks or tiles by how many
    // lumps a player happened to load.
    r(216, "roof tiles", &[(BLOCK_CLAY, 2), (BLOCK_SAND, 1)], (BLOCK_TILE_SLAB, 2)),

    // The metal two, on the metal tools' own terms: an ingot and a haft, at
    // the kiln, in one step. Two ingots, because a hammer is all head -- the
    // whole of it is the mass, where a knife is an edge.
    //
    // **No sinew, and that is not a saving, it is a joint.** Every other
    // metal head in the table is *lashed* on, because an axe or a pick is
    // pulled away from its haft by the work. A hammer is driven *into* its
    // haft by every blow: the eye is drifted through the head and the haft
    // wedged in it, and a strip of tendon round the outside would do nothing
    // at all. The same is true of a chisel, whose tang is driven into a
    // handle. It also keeps their loads their own -- a hearth infers its
    // recipe from the tray, and a hammer lashed like an axe would have been
    // *the same load as the bronze axe* and so unmakeable for ever. See
    // `hearth::next_recipe`.
    r(227, "bronze hammer",
        &[(BLOCK_BRONZE_INGOT, 2), (BLOCK_WORKED_STICK, 1)],
        (BLOCK_BRONZE_HAMMER, 1)),
    r(228, "iron hammer",
        &[(BLOCK_IRON_INGOT, 2), (BLOCK_WORKED_STICK, 1)],
        (BLOCK_IRON_HAMMER, 1)),
    r(230, "bronze chisel",
        &[(BLOCK_BRONZE_INGOT, 1), (BLOCK_WORKED_STICK, 1)],
        (BLOCK_BRONZE_CHISEL, 1)),

    // **Five ingots and a stump.** The most expensive thing in the bronze age
    // and it makes nothing by itself -- what it buys is the mini-game
    // (`minigame`), where a smith who strikes well gets more out of a bar
    // than the kiln's flat row ever gives. Built in bronze and paid off in
    // iron, which is a reason to keep going rather than a number going up.
    r(231, "anvil", &[(BLOCK_BRONZE_INGOT, 5), (BLOCK_LOG, 1)], (BLOCK_ANVIL, 1)),

    // Fired in the kiln like the pot and the jug, for the reason their rows
    // give: clay that has not been fired is clay.
    r(243, "fire bowl", &[(BLOCK_BOWL_RAW, 1)], (BLOCK_BOWL, 1)),

    // **Lime: limestone or chalk burnt in the kiln.** A kiln and not a
    // campfire, because lime wants the heat a kiln holds for hours -- and the
    // walk to white ground, which is what the decision between clay mortar
    // and lime mortar is made of.
    r(256, "burn limestone", &[(BLOCK_LIMESTONE, 1)], (BLOCK_QUICKLIME, 2)),
    r(257, "burn chalk", &[(BLOCK_CHALK, 1)], (BLOCK_QUICKLIME, 2)),
    // ...and a coast's own lime: shells and starfish are the same stuff as
    // chalk, a lot less of it at a time. They are here because both now come
    // off the sea floor into the pack, and a drop that can be neither set
    // down (each is a cell of water with something in it) nor made into
    // anything only piles up. Four to one where a block of chalk gives two,
    // so the coast is a way to lime without the walk to white ground, not a
    // better one.
    r(342, "burn shells", &[(BLOCK_SHELL, 4)], (BLOCK_QUICKLIME, 1)),
    r(343, "burn starfish", &[(BLOCK_STARFISH, 4)], (BLOCK_QUICKLIME, 1)),
    // ...and the cave's: **a piece of dripstone burns to three where a
    // block of limestone gives two.** Not more lime in a spike than in a
    // block -- calcite is the carbonate clean, snapped off by hand in a
    // second, where the block wants a pick and burns with its bed's clay in
    // it. So the white ground is one way to lime and a wet cave the better
    // one, and the cave is dark, far and cuts whoever drops into it: a
    // decision, not a shortcut (`dripstone`'s module note).
    r(354, "burn calcite", &[(BLOCK_CALCITE, 1)], (BLOCK_QUICKLIME, 3)),
    // ...and the spring's rock, which is limestone laid down again and
    // burns like it.
    r(355, "burn tufa", &[(BLOCK_TRAVERTINE, 1)], (BLOCK_QUICKLIME, 2)),

    // ---- the saw and the edge ----
    //
    // **A saw is two ingots of blade in a bow of two sticks**, drawn thin at
    // the kiln like the hammers. Two plain sticks and not a worked haft,
    // because a hearth knows its recipe by the tray (`hearth::next_recipe`):
    // two bars and a worked stick is already the hammer, and a saw loaded the
    // same way would have come out of the fire as one. What it buys is wood: six boards a log where the
    // axe splits four, and no board goes back into a log (see "beam"). Its
    // rows name the copper saw and take any saw above it (`TOOL_LADDERS`),
    // and it comes back a point more worn from each log (`used_tool`).
    r(261, "copper saw", &[(BLOCK_COPPER_INGOT, 2), (BLOCK_STICK, 2)], (BLOCK_COPPER_SAW, 1)),
    r(262, "bronze saw", &[(BLOCK_BRONZE_INGOT, 2), (BLOCK_STICK, 2)], (BLOCK_BRONZE_SAW, 1)),
    r(263, "iron saw", &[(BLOCK_IRON_INGOT, 2), (BLOCK_STICK, 2)], (BLOCK_IRON_SAW, 1)),

    // **The cleaver: two bars of bronze forged into a broad blade** on a
    // worked haft (`butchery`). Forged, for the knife's reason -- an edge that
    // is beaten, not poured -- and bound with sinew, as every metal head is.
    // **Two sinews, where the axe takes one**, because a hearth knows its
    // recipe by its tray (`hearth::next_recipe`): two bars, a haft and a sinew
    // is already the bronze axe, the same load, and the axe's row is first --
    // a cleaver loaded that way would have come out of the fire an axe for
    // ever. Two sinews is the axe's tray and more, so the cleaver is the
    // richer of the two and a tray of one sinew still makes the axe; and a
    // heavy blade is bound the harder for being swung at bone. Rejected: a
    // cord, which made it the spear's richer twin and is what no metal tool
    // here is bound with.
    r(347, "bronze cleaver",
        &[(BLOCK_BRONZE_INGOT, 2), (BLOCK_WORKED_STICK, 1), (BLOCK_SINEW, 2)],
        (BLOCK_BRONZE_CLEAVER, 1)),
];
