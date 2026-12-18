//! Made beside a lit fire of any kind: `Station::Heat`. Cooking, and burning
//! wood down to charcoal.
//!
//! One line a recipe: `r(index, name, inputs, output)`, then `.returns(..)`
//! for what comes back and `.fails(..)` for a chance of nothing. The index
//! is the recipe's identity on the wire -- see `crafting::RECIPES` before
//! adding a row, which takes the next free one, never a used one.

use super::{r, Row};
use crate::types::*;

pub(super) const ROWS: &[Row] = &[
    // **Ore melted in a pot and poured into a mould.**
    //
    // This row used to be "ore plus fuel, at a hot enough fire", and
    // that is not how anybody ever got copper out of rock. The
    // crucible and the mould are the equipment, not the ingredients:
    // both come back (see `Recipe::returns`), and getting the first
    // pair is what the whole clay chain above is for.
    //
    // A campfire will do it. The pot is what concentrates the heat,
    // which is exactly why the pot had to be invented -- and it is
    // also why the kiln is needed to *make* the pot but not to use
    // it.
    //
    // **Three ore and two charcoal, and it was two and one.** Malachite
    // is more than half copper, but ore off a hillside is a lump of rock
    // with the green running through it, and a crucible smelt burnt more
    // charcoal than it held ore -- one to three by weight in the
    // excavated furnaces. What is not copper comes out beside the ingot
    // as slag (`hearth::byproduct`), and the smelt takes two hours of the
    // world rather than eight seconds (`hearth::batch_seconds`).
    r(48, "copper ingot",
        &[(BLOCK_COPPER_ORE, 3), (BLOCK_COAL, 2), (BLOCK_VESSEL, 1), (BLOCK_MOULD, 1)],
        (BLOCK_COPPER_INGOT, 1))
        .returns(&[(BLOCK_VESSEL, 1), (BLOCK_MOULD, 1)]),
    r(49, "tin ingot",
        &[(BLOCK_TIN_ORE, 2), (BLOCK_COAL, 1), (BLOCK_VESSEL, 1), (BLOCK_MOULD, 1)],
        (BLOCK_TIN_INGOT, 1))
        .returns(&[(BLOCK_VESSEL, 1), (BLOCK_MOULD, 1)]),

    // **The recipe the whole of hunger turns on.** Meat over a fire
    // is worth four times meat in the hand (see `food::nutrition`),
    // and there is no other way to get it: this row is why a player
    // builds a fire, keeps it out of the rain, and goes looking for
    // wood at dusk.
    r(58, "cooked meat", &[(BLOCK_RAW_MEAT, 1)], (BLOCK_COOKED_MEAT, 1)),

    // **Every meat cooks into the same cooked meat**, and the four rows
    // that do it are four rows because a recipe takes one list of
    // ingredients, not because the results differ. What differs is the
    // *raw* stage: a hare is a poor mouthful and a bear is the best one
    // in the world (`food::nutrition`), and the fire is what levels
    // them -- which is the honest thing for a fire to do, and it keeps
    // the pack from filling with four kinds of cooked haunch that mean
    // the same thing.
    r(59, "cook hare", &[(BLOCK_HARE_MEAT, 1)], (BLOCK_COOKED_MEAT, 1)),
    r(60, "cook fowl", &[(BLOCK_FOWL_MEAT, 1)], (BLOCK_COOKED_MEAT, 1)),
    r(61, "cook bear", &[(BLOCK_BEAR_MEAT, 1)], (BLOCK_COOKED_MEAT, 1)),
    r(62, "cook wolf", &[(BLOCK_WOLF_MEAT, 1)], (BLOCK_COOKED_MEAT, 1)),

    // **Not cooked meat.** Roasted, a haunch of anybody's is a haunch -- and
    // this one keeps its own name and its own illness in the pack, so a
    // player can never forget which it was. See `types::BLOCK_HUMAN_FLESH`.
    r(63, "roast flesh", &[(BLOCK_HUMAN_FLESH, 1)], (BLOCK_ROAST_HUMAN_FLESH, 1)),

    // **A fish cooks into cooked fish, not cooked meat**, which is the one
    // exception to the four rows above and has a reason: those four are
    // one haunch in four coats, and a fish is not a haunch -- it is a
    // different meal, eaten on a different shore, and the pack is allowed
    // to say so.
    // ---- salt, and what it keeps ----
    //
    // **Salt is boiled out of the sea, in a jug, at a fire**, and the jug
    // comes back (`types::BLOCK_SALT` for why not the solonchak's crust).
    // Only a jug of *sea* water: a river boiled dry leaves a jug with nothing
    // in it -- see `refuses`, which is where the kind of water is asked.
    r(64, "boil salt", &[(BLOCK_JUG_WATER, 1)], (BLOCK_SALT, 1)).returns(&[(BLOCK_JUG, 1)]),

    // **Three grubs make a handful.** One larva on a stone is not a meal
    // and would make the fire a formality; three is what a tuft or two of
    // grass gives, which is the walk this food is worth.
    r(67, "roast grubs", &[(BLOCK_GRUB, 3)], (BLOCK_ROASTED_GRUBS, 1)),
    r(68, "cook fish", &[(BLOCK_RAW_FISH, 1)], (BLOCK_COOKED_FISH, 1)),

    // **One rack of ribs per carcass, and it is the biggest meal in the
    // game.** Fourteen points against the cooked haunch's ten, because
    // it is more meat on more bone -- and it cannot be stockpiled the
    // way haunches can: the animal has exactly one ribcage.
    r(69, "roast ribs", &[(BLOCK_RIBS, 1)], (BLOCK_ROASTED_RIBS, 1)),

    // ---- 1.6: charcoal, the kiln, and brick ----
    //
    // Three rows that between them close the one hole in the ladder:
    // there was no fuel a player could *make*, and no fire hot enough to
    // melt anything. Appended rather than filed beside their relatives,
    // for the reason at the top of this list.
    // **The fuel that comes before mining.** Coal used to be the
    // only fuel there was, and coal is a seam some way underground
    // behind a flint pick -- so the first metal a player smelted was
    // gated on a mine, which is backwards. Charcoal is wood burnt
    // slowly in its own smoke, it is what every furnace in the
    // ancient world ran on, and it comes out of the campfire a
    // player already has on their first evening.
    //
    // Three logs for one, because that is roughly what a charcoal
    // burn actually yields, and because mined coal has to stay worth
    // the walk: a seam is one swing for one lump.
    r(88, "charcoal", &[(BLOCK_LOG, 3)], (BLOCK_COAL, 1)),

    // Baked. A campfire will do it -- bread wants an oven's heat,
    // not a furnace's, and the kiln has enough to do.
    r(97, "bread", &[(BLOCK_DOUGH, 1)], (BLOCK_BREAD, 1)),

    // Native copper is metal already: it wants melting, not
    // smelting, so there is no ore to reduce and no charcoal spent
    // on reducing it. Two nodules to the ingot, the same as ore --
    // what a player saves is the mine, not the pouring.
    r(103, "melt nuggets",
        &[(BLOCK_NATIVE_COPPER, 2), (BLOCK_VESSEL, 1), (BLOCK_MOULD, 1)],
        (BLOCK_COPPER_INGOT, 1))
        .returns(&[(BLOCK_VESSEL, 1), (BLOCK_MOULD, 1)]),

    // ---- armour ----
    //
    // Beaten at a lit hearth rather than cast, which is why the station
    // is `Heat` and not `Forge`: an ingot is already metal, and what
    // turns one into a plate is a fire and a hammer rather than a
    // crucible. The leather in every row is the lining, and it is what
    // keeps armour from being wearable by anybody who has not first
    // learned to tan a skin -- the two chains meet here on purpose.
    r(129, "bronze helm", &[(BLOCK_BRONZE_INGOT, 2), (BLOCK_LEATHER, 1)], (BLOCK_BRONZE_HELM, 1)),
    r(130, "br. cuirass",
        &[(BLOCK_BRONZE_INGOT, 5), (BLOCK_LEATHER, 2)],
        (BLOCK_BRONZE_CUIRASS, 1)),
    r(131, "br. greaves",
        &[(BLOCK_BRONZE_INGOT, 4), (BLOCK_LEATHER, 1)],
        (BLOCK_BRONZE_GREAVES, 1)),
    r(132, "bronze boots", &[(BLOCK_BRONZE_INGOT, 3), (BLOCK_LEATHER, 1)], (BLOCK_BRONZE_BOOTS, 1)),
    r(133, "iron helm", &[(BLOCK_IRON_INGOT, 2), (BLOCK_LEATHER, 1)], (BLOCK_IRON_HELM, 1)),
    r(134, "iron cuirass", &[(BLOCK_IRON_INGOT, 5), (BLOCK_LEATHER, 2)], (BLOCK_IRON_CUIRASS, 1)),
    r(135, "iron greaves", &[(BLOCK_IRON_INGOT, 4), (BLOCK_LEATHER, 1)], (BLOCK_IRON_GREAVES, 1)),
    r(136, "iron boots", &[(BLOCK_IRON_INGOT, 3), (BLOCK_LEATHER, 1)], (BLOCK_IRON_BOOTS, 1)),

    // ---- what a fire does to a root ----
    //
    // The second customer the campfire ever had, and the argument is the
    // one the meat already makes: a root out of the ground is a
    // mouthful, and a root out of a fire is most of a meal (see
    // `food::nutrition`). What it buys that the meat does not is that a
    // player who has killed nothing all day still has a reason to build
    // one.
    //
    // `Heat` rather than `Forge`: this is a root in the embers, not
    // something that has to be melted.
    r(142, "roast a root", &[(BLOCK_ROOT, 1)], (BLOCK_ROASTED_ROOT, 1)),
    r(360, "roast veggies", &[(BLOCK_CARROT, 1), (BLOCK_TURNIP, 1), (BLOCK_ONION, 1)], (BLOCK_ROASTED_ROOT, 2)),

    // **A prickly pear's pad on the embers**: the fire takes the spines off
    // and makes the pad a meal (`opuntia`). The same pad pushed into sand is a
    // new plant, and this recipe is what makes cutting one a choice.
    r(143, "roast a pad", &[(BLOCK_CACTUS, 1)], (BLOCK_ROASTED_PAD, 1)),

    // ---- charcoal, steel and the edge ----
    //
    // Appended for the reason every row is: a recipe travels as its place in
    // this table. See `tools` for the edge and the steel,
    // `hearth::batch_seconds` for how long each of these takes and
    // `hearth::byproduct` for the slag.
    //
    // **Birch chars as oak does.** The campfire row asked for an oak log and
    // nothing else, while the charcoal pit took either -- so the same wood
    // was fuel for a pile and not for a fire, which no charcoal burner would
    // recognise: the birch woods of the north were coaled for iron for a
    // thousand years. A second row is how this table says "either".
    r(155, "birch charcoal", &[(BLOCK_BIRCH_LOG, 3)], (BLOCK_COAL, 1)),
    r(179, "fir charcoal", &[(BLOCK_FIR_LOG, 3)], (BLOCK_COAL, 1)),
    r(180, "saxaul coal", &[(BLOCK_SAXAUL_LOG, 3)], (BLOCK_COAL, 1)),

    // **Porridge: grain and a jug of water at a fire, and nothing else.**
    // Millet is boiled whole, so there is no mill and no dough, and the jug
    // comes back as it does from the dough. Three grains for two bowls,
    // which is the harvest of one ripe head. See `types::BLOCK_WILD_MILLET`
    // for why a second grain, and `food::nutrition` for why it feeds less
    // than bread.
    r(188, "porridge", &[(BLOCK_MILLET, 3), (BLOCK_JUG_WATER, 1)], (BLOCK_MILLET_PORRIDGE, 2))
        .returns(&[(BLOCK_JUG, 1)]),
    // **...and with a pat of butter stirred in, three bowls**: the butter is
    // what a pot of grain is stretched with, as a root stretches the stew's
    // haunch -- a third more out of the same three grains, and the pat is
    // the price. What a churn is for at the fire, beside being eaten off the
    // knife (`churn`).
    r(358, "butter gruel", &[(BLOCK_MILLET, 3), (BLOCK_JUG_WATER, 1), (BLOCK_BUTTER, 1)], (BLOCK_MILLET_PORRIDGE, 3))
        .returns(&[(BLOCK_JUG, 1)]),
    r(195, "pine charcoal", &[(BLOCK_PINE_LOG, 3)], (BLOCK_COAL, 1)),
    r(198, "willow coal", &[(BLOCK_WILLOW_LOG, 3)], (BLOCK_COAL, 1)),

    // **A haunch and a root stewed into two bowls**, the jug given back
    // with its water gone into the pot. What this is against -- the same
    // haunch and root roasted and carried -- is argued at
    // `types::BLOCK_STEW`. Raw meat only: the smaller meats cook into cooked
    // meat and are roasted on the way, which is where a hare is eaten.
    r(246, "stew in bowls",
        &[(BLOCK_RAW_MEAT, 1), (BLOCK_ROOT, 1), (BLOCK_JUG_WATER, 1), (BLOCK_BOWL, 2)],
        (BLOCK_STEW, 2))
        .returns(&[(BLOCK_JUG, 1)]),

    // **Tar is bark cooked with the air kept out**: four strips of birch
    // bark in a fired pot at a fire, and the pot comes back blackened and
    // whole. A pot and a fire, and not a kiln: a birch-bark fire in a pit
    // under a pot is how it was first made, two hundred thousand years
    // before anybody fired a kiln.
    r(284, "distil tar", &[(BLOCK_BIRCH_BARK, 4), (BLOCK_VESSEL, 1)], (BLOCK_TAR, 1))
        .returns(&[(BLOCK_VESSEL, 1)]),

    // **The shore's two, and both are a fire and nothing else.** No
    // workbench, no pot, no station but heat: a mussel opens on the embers
    // and a crab goes on them whole, which is what makes a coast the place a
    // player with nothing can eat on their first evening -- as soon as they
    // have a fire. See `food::sickness_seconds` for the other half of that
    // sentence, which is what happens if they do not wait for one.
    //
    // A *handful* at a time rather than a stack, deliberately: cooking three
    // handfuls is three goes at the fire, the way three haunches are.
    r(291, "cook mussels", &[(BLOCK_MUSSELS, 1)], (BLOCK_COOKED_MUSSELS, 1)),
    r(292, "cook crab", &[(BLOCK_CRAB_MEAT, 1)], (BLOCK_COOKED_CRAB, 1)),
];
