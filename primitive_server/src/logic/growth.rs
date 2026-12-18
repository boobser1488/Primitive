//! What grows back, and what grows in a field.
//!
//! ## The one thing it started as
//!
//! A picked berry bush fills again. That was the whole mechanic when this
//! file was written, and it is the difference between a world a player
//! can live in and a world they strip: without it, food is a finite
//! resource lying on the ground, and the correct way to play is to walk
//! outwards forever.
//!
//! It was deliberately not farming then -- no seed, no tilled soil, no
//! crop stage and no hoe, because every one of those is a system and the
//! thing a player wanted from the first of them was "the bush I found
//! last week still has berries on it". The field came later and goes
//! through the same machine: what grows into what is `types::ripens_into`,
//! and a crop is one more row in it. What a crop adds on top is below.
//!
//! ## How it finds work, and why it is not a queue
//!
//! Picking a bush notifies this mechanic, so the common case costs one
//! push and one deadline. That alone would be enough on a server that
//! never restarts -- and every server restarts. A bush picked before a
//! shutdown would come back bare and stay bare forever, which is the
//! worst failure this could have: it is invisible, it is permanent, and
//! it makes the world quietly poorer every time the process stops.
//!
//! So there is a second source of work: **a sample of cells near the
//! players**, a few dozen a tick, chosen at random. Anything bare it
//! stumbles on gets a deadline like any other. That covers restarts,
//! worlds edited by hand, bushes placed by a plugin, and anything else
//! nobody thought of -- and it costs a fixed handful of block reads per
//! tick whatever the world is doing, which is the property the
//! `CellMechanic` budget exists to guarantee.
//!
//! The sample is the same trick every game of this shape uses for
//! growing things, and it is here for the reason it is there: work
//! proportional to *where the players are* rather than to how much world
//! has ever existed.
//!
//! ## What a crop asks of the place it is in
//!
//! A crop used to be the bush's clock with the soil on it, and that made
//! a field something you put wherever there was grass to till: nothing
//! about *where* decided anything except how fast. Three things decide it
//! now, and each is a question a farmer actually asks.
//!
//! - **Is there water?** A liquid cell within [`WATER_REACH`] blocks of
//!   the tilled earth, level with it or one below ([`watered`]). A dry
//!   field still grows, [`DRY_FIELD_FACTOR`] times slower: slow enough
//!   that a field beside a river is plainly better and a channel dug from
//!   one is worth an afternoon, not so slow that a field on a hill is a
//!   mistake rather than a trade.
//! - **Is it warm enough?** Every crop has an air temperature below which
//!   it does not grow at all ([`min_growing_c`]): wheat is hardy and
//!   cotton is not. Below it the clock *stops* rather than resetting, so
//!   a cold night costs a night and not the crop.
//! - **Is it freezing?** At its own frost line ([`frost_kills_at_c`] --
//!   six below for wheat, freezing for the warm crops) a crop that is still growing dies
//!   and leaves `types::BLOCK_WITHERED_CROP` standing in the furrow. That
//!   is what turns the season into a decision: sow in spring, reap before
//!   the autumn nights, and a field sown at the end of summer is a bet.
//!
//! The temperature is the server's own air (`climate::Ambient::of`,
//! through [`Soil::air_c`]) -- the number a player standing in the field
//! would be sampled at, with the biome, the altitude, the season, the
//! hour, the rain, a roof and any fire nearby already in it. Nothing here
//! computes weather, and two weather systems that disagreed where a
//! player could see both would be worse than either. It also means that a
//! fire kept burning beside a field on a frosty night keeps the frost off
//! it, which is what orchard growers did with smudge pots, and that a
//! roof over a seedbed keeps the night sky's chill off; both are things a
//! player can work out, and neither needed a line of its own.
//!
//! ## Why the weather is looked at rather than read once
//!
//! A deadline set once, the way the bush's is, cannot see a frost: the
//! coldest hour is the one before dawn, and a deadline that fell at noon
//! would sail straight through it. Asking every growing cell every tick
//! is the per-cell-per-tick shape this file exists to avoid. So a crop is
//! *looked at* every [`LOOK_SECONDS`], give or take a quarter. The
//! pre-dawn chill lasts a few real minutes at the default day length and a
//! look every fifteen seconds cannot miss it, while a field of two
//! hundred cells costs about a dozen looks a second. What a look decides
//! is how fast the crop grows until the next one -- its *pace* -- so a
//! channel that is filled in, or a warm spell that ends, is felt within
//! seconds rather than at the next stage.
//!
//! ## What the wild does on its own
//!
//! "сделай рост трав деревьев и прочего": a meadow a player had cut stayed
//! cut, a clearing stayed a clearing for as long as the world lasted, and
//! the only wild thing that ever came back was the berry on a bush. Three
//! things grow now, all found by the same sample and none of them on a
//! clock of their own, so what they cost is a roll per sampled cell:
//!
//! - **A plant sows the ground round it** ([`offspring`]): grass and flowers
//!   into the open, a fern and a bilberry into the shade, a tall plant as a
//!   shoot that grows into its two cells. Only onto its own ground, under the
//!   light it wants, in air warm enough ([`GREEN_UP_C`]), never thicker than
//!   a meadow grows ([`CROWD`]) and never beside anything a player built.
//! - **A tree drops a seedling into a gap** ([`SEEDLING_ONE_IN`]): rarely,
//!   under open sky, with room round it, and it goes on the young tree's
//!   clock like any sapling the world planted.
//! - **Bare earth greens over** where turf touches it in the open.
//! - **Mown turf grows back** (`garden::MOWN`), on a clock of its own like
//!   the fallow's, and only in warm air.
//!
//! **A pot is its own earth** (`garden`): anything growing in one grows at
//! the pace its feed gives it, faster fed and slower overfed, whatever the
//! valley the pot stands in.
//!
//! What none of them may do is the rule the young tree already keeps: grow
//! into a player's things. They fill air and nothing else, and they refuse a
//! cell a build stands beside.

use std::collections::HashMap;

use primitive_shared::protocol::BlockChange;
use primitive_shared::types::{
    block_kind, branch_width, can_grow_on, has_full_top, is_branch, is_cross, is_flat, is_leafy,
    is_liquid, is_plant_shoot, is_plant_top, plant_partner, plant_shoot, ripens_into, BlockId, BLOCK_AIR,
    BLOCK_APPLE_LEAVES, BLOCK_APPLE_LEAVES_PICKED, BLOCK_BARE_BUSH, BLOCK_BASALT, BLOCK_BERRY_BUSH, BLOCK_BILBERRY,
    BLOCK_BILBERRY_BARE, BLOCK_BIRCH_LEAVES, BLOCK_BIRCH_LOG, BLOCK_BRACKEN, BLOCK_CATTAIL, BLOCK_CLAY,
    BLOCK_COBBLESTONE, BLOCK_COTTON_PLANT, BLOCK_COTTON_SEEDS, BLOCK_DIRT, BLOCK_DRY_GRASS, BLOCK_DRY_TURF,
    BLOCK_FARMLAND, BLOCK_FERN, BLOCK_FIREWEED, BLOCK_FLOWER, BLOCK_GRANITE, BLOCK_GRASS, BLOCK_GRAVEL,
    BLOCK_ICE, BLOCK_LEAVES, BLOCK_LIMESTONE, BLOCK_LOG, BLOCK_MAPLE_LEAVES, BLOCK_MUD, BLOCK_NEST,
    BLOCK_NETTLE, BLOCK_PEAT, BLOCK_PLANTAIN, BLOCK_SAND, BLOCK_SANDSTONE, BLOCK_SANDY_SOIL, BLOCK_SEEDS,
    BLOCK_SNOW, BLOCK_STONE, BLOCK_STRAWBERRY, BLOCK_STRAWBERRY_BARE, BLOCK_SUNDEW, BLOCK_TALL_GRASS,
    BLOCK_WHEAT, BLOCK_WITHERED_CROP, CHUNK_SIZE_Y,
};
use primitive_shared::worldgen::{stem_of, tree_stage_cells, young_tree_variant, GROWN_FOOT, TREE_STAGES};

use crate::logic::falling::BlockWorld;
use crate::logic::rng::Rng;

/// Where a growing thing is.
type Cell = (i32, i32, i32);

/// The ground a thing grows in and the air over it, asked of whatever
/// owns the world.
///
/// **A trait rather than a `&World`, and a second parameter rather than
/// a field**, for the reason `BlockWorld` is one: this mechanic is
/// handed a view of the world by its caller and owns nothing, so it can
/// be tested against a flat fixture with no generator in it at all. The
/// implementation the server passes reads `WorldGen::fertility_at`,
/// which is a pure function of the seed and the place -- see
/// `worldgen::Fertility` -- and `climate::Ambient::of` for the air.
///
/// **One trait for both, not a `Soil` and an `Air`.** They are asked by
/// the same caller, of the same world, in the same step, and every test
/// that wants one wants the other; two trait objects would be a second
/// parameter on every call for no second implementer. The water is not
/// on here at all, because it is blocks -- `BlockWorld` already answers
/// it, and a fixture tests it by putting water down.
pub trait Soil {
    /// The multiplier on how long a crop takes here: below one is good
    /// ground, above one is poor. See `Fertility::growth_factor`.
    fn growth_factor(&self, gx: i32, gz: i32) -> f32;

    /// The temperature of the air in this cell, in the degrees `body`
    /// uses, or `None` if nobody has it loaded.
    ///
    /// `None` holds a crop exactly where it is -- neither growing nor
    /// freezing -- because a field nobody has loaded is not having a
    /// mild night, and answering it with a guess would be a guess that
    /// kills a crop.
    fn air_c(&self, gx: i32, gy: i32, gz: i32) -> Option<f32>;
}

/// Ground that is the same everywhere, under air that is the same
/// everywhere. What the tests use, and what a caller that has no
/// generator can pass.
pub struct EvenSoil;

impl EvenSoil {
    /// The air over it: a mild day, warm enough for every crop there is
    /// and nowhere near a frost.
    pub const AIR_C: f32 = 20.0;
}

impl Soil for EvenSoil {
    fn growth_factor(&self, _gx: i32, _gz: i32) -> f32 {
        1.0
    }

    fn air_c(&self, _gx: i32, _gy: i32, _gz: i32) -> Option<f32> {
        Some(Self::AIR_C)
    }
}

/// How long a picked bush takes to come back, in seconds.
///
/// Three in-game days at the default clock, give or take the jitter
/// below. The number is chosen against what a player *does*: an evening
/// of mining is about two thirds of it, so a bush picked on the way out
/// is *not* worth anything on the way back -- and a player who stands
/// over one waiting is wasting an evening, which is the right answer to
/// standing over one.
///
/// **Half again on what it was**, and the half is the whole point. At
/// two days a camp beside four bushes was a larder that refilled itself
/// faster than one person could empty it, so the answer to hunger was
/// to *stay where the bushes are* -- which is the opposite of what
/// foraging is meant to do. At three it is worth walking on: the food
/// you have not eaten is over the hill, and the food that keeps is the
/// food you cooked. See `worldgen::Biome::berry_spacing`, which was
/// thinned in the same pass and for the same reason.
pub const REGROW_SECONDS: f32 = 1800.0;

/// How long a crop spends in each of its stages, in seconds -- on
/// watered ground, in air warm enough for it.
///
/// Nine hundred a stage, so seed to harvest is half an hour of play --
/// about two game days at the default day length. Deliberately longer
/// than one evening and shorter than a session: a field you planted has
/// to be a reason to come back, and one that is not ready by the time
/// you have built the house around it is a field nobody plants twice.
///
/// Those are the *best* half hour. A dry field, a cool night and thin
/// soil each stretch it, and that stretch is where the decisions are.
pub const CROP_STAGE_SECONDS: f32 = 900.0;

/// How long a tired furrow has to lie bare to be rested, in seconds.
///
/// **One crop's time on good ground** -- two stages, half an hour. So two
/// fields sown in turn, one growing while the other rests, give a harvest
/// every half hour at full pace; one field cropped without a break gives
/// one every forty-five minutes (`wildfire::TIRED_FIELD_FACTOR`); and ash
/// skips the wait. The three-field rotation of the Middle Ages rested a
/// third of the land a year for the same arithmetic. Shorter, and resting
/// is free and nobody feels the tiredness; much longer, and a second field
/// is the only answer, which is not a decision.
pub const FALLOW_SECONDS: f32 = CROP_STAGE_SECONDS * 2.0;

/// How long a young tree spends in each of its shapes before it grows into
/// the next, in seconds -- see `worldgen::tree_stage_cells`.
///
/// **Forty minutes a stage, so a sapling is a grown tree in two hours.**
/// Long against a crop's quarter hour, because a tree is a thing a player
/// plants or finds and comes *back* to, not a thing that grows while they
/// watch: fast enough that a clearing cut beside a camp fills in again in an
/// evening of play, slow enough that the first saplings of a world are still
/// saplings when a player has made an axe. On the bush's flat clock, not a
/// crop's -- no water, no warmth, no soil -- for the reason the bush gives:
/// it is the world's own growth, and a rule for hurrying it would be a rule
/// with nothing to decide about.
pub const TREE_STAGE_SECONDS: f32 = 2400.0;

/// How much longer a stage takes in a field with no water near it.
///
/// Two and a half times, chosen against the decision it has to create.
/// A watered field is ripe in two game days; a dry one takes five, and a
/// season is three -- so a dry field sown in spring comes ripe in the
/// autumn frosts if it comes ripe at all, and the river is worth walking
/// to. Half again was the first number considered and it is a rounding
/// error nobody plans around. Five times would make a dry field
/// pointless, and a field on high ground a mistake rather than a trade.
pub const DRY_FIELD_FACTOR: f32 = 2.5;

/// How far water reaches into a field, in blocks, sideways.
///
/// **Four, and counted as a square rather than a circle**, because the
/// square is what a player can count on the ground: four cells along,
/// four across, diagonals included. A circle of four would leave the
/// corners of a nine-by-nine field dry for a reason nobody could see.
/// Four means a channel down the middle of a field nine wide waters it to
/// both edges, which is the field a person would actually lay out.
pub const WATER_REACH: i32 = 4;

/// The air temperature at and below which a growing crop dies.
///
/// **Two below zero, not zero.** A light frost on a still night bruises
/// and does not kill, and a threshold at exactly freezing would make
/// every spring dawn in the starting meadow -- which sits within a degree
/// or two of zero before sunrise (`climate::PRE_DAWN_CHILL_C`) -- a coin
/// toss on the whole field. Two below is a night a player can see
/// coming: autumn in the meadow, any night in the hills, all of winter.
pub const FROST_C: f32 = -2.0;

/// The air at and below which *this* growing crop dies: [`FROST_C`] for
/// anything the table does not name.
///
/// **A cool-season grass and a warm-season one do not die at the same
/// frost**, and one line for all of them made the choice of crop a choice
/// of speed and nothing else. Wheat shrugs off a hard spring frost -- its
/// growing point sits under the soil until it runs to stalk, and winter
/// wheat lives through the whole of a winter -- so it dies at six below.
/// Cotton and millet are tropical plants that blacken at the first frost
/// there is, so they die at freezing.
///
/// What it makes of the year: wheat can go in early and come out late, and
/// a warm crop in the temperate meadow is a summer crop or a lost one.
/// That is the difference between the crops of the north and the south,
/// and it is why a player who brings cotton seed home has to plan the
/// sowing rather than just the field.
pub fn frost_kills_at_c(block: BlockId) -> f32 {
    match block_kind(block) {
        BLOCK_SEEDS | BLOCK_WHEAT => -6.0,
        BLOCK_COTTON_SEEDS
        | BLOCK_COTTON_PLANT
        | primitive_shared::types::BLOCK_MILLET
        | primitive_shared::types::BLOCK_MILLET_PLANT => 0.0,
        _ => FROST_C,
    }
}

/// How often a growing crop's water and air are looked at, in seconds.
///
/// See the module note for why there is a look at all. Fifteen, jittered
/// by a quarter so a field sown in one sweep does not do all its reads in
/// one tick.
pub const LOOK_SECONDS: f32 = 15.0;

/// The air a crop needs to grow at all, in degrees -- or `None` if this
/// is not a stage of a planted crop.
///
/// Real base temperatures, because the real ones already make the
/// decision this needs: wheat is a crop of cool country and cotton of
/// hot, and the gap between them is the whole reason cotton sends a
/// player south.
pub fn min_growing_c(block: BlockId) -> Option<f32> {
    match block_kind(block) {
        // Wheat is a cool-season grass. It comes up a few degrees above
        // freezing and grows through a chilly spring, which is why it is
        // the crop of the temperate meadow and the first a player can
        // live on -- it stops on a cold night and carries on at dawn.
        BLOCK_SEEDS | BLOCK_WHEAT => Some(4.0),
        // Cotton is a warm-country shrub and does nothing at all in a
        // cool night; sixteen is where it starts. In the starting meadow
        // that is the middle of a summer day and nothing else, so a
        // cotton field there crawls. In the savanna it is most of every
        // day.
        BLOCK_COTTON_SEEDS | BLOCK_COTTON_PLANT => Some(16.0),
        // Millet is a hot-country grass: fourteen, a little under cotton,
        // because it is grown where the nights are cooler than the cotton's
        // too -- the savanna's edge and the steppe. What it buys for the
        // warmth it asks is speed (`ripening_seconds`). See
        // `types::BLOCK_WILD_MILLET`.
        primitive_shared::types::BLOCK_MILLET | primitive_shared::types::BLOCK_MILLET_PLANT => Some(14.0),
        _ => None,
    }
}

/// The air a picked apple tree needs before it sets fruit again, in
/// degrees.
///
/// **Ten, the base a temperate fruit tree's growing season is usually
/// counted from**, and what it does to the year is the decision this is
/// for. A warm day counts and a cold night does not; spring and autumn
/// count their afternoons; a winter counts next to nothing, so a tree
/// picked bare before the cold has little on it until the spring, and what
/// a player gathered in the autumn is what they eat in the winter. The
/// hills, colder at every hour, are slower all year.
///
/// **Cold stops the clock; frost does not kill.** A crop in a frost
/// withers (`FROST_C`), because a crop is the season's one chance. A tree
/// that has been picked has nothing on it to lose, and one killed by every
/// winter would be a tree nobody walks back to in the spring.
///
/// The flat clock was the other choice, and the bush had it until the
/// winter was made a hunter's season (`frost_takes_the_berries`); an orchard
/// that filled at the same rate through a blizzard would make the one tree a
/// player remembers better than the fire they cooked on.
pub const FRUIT_SET_C: f32 = 10.0;

/// The air this block needs to set fruit, or `None` if it is not a tree
/// waiting to. See `FRUIT_SET_C`.
///
/// Not `min_growing_c`, deliberately: that table is what makes a thing a
/// *crop*, and a crop is watered, fertilised and frozen. None of the three
/// is true of a leaf in a canopy -- a picked apple leaf that a frost
/// "withered" would leave dead stalks hanging in a tree.
pub fn fruit_sets_above_c(block: BlockId) -> Option<f32> {
    if block == primitive_shared::types::BLOCK_PALM_FRONDS_PICKED {
        return Some(COCONUT_SET_C);
    }
    // **A picked bilberry and a picked wild strawberry fruit on the apple's
    // terms**: in warm air and not through a winter, and a frost does not
    // kill a shrub with nothing on it. What a forest floor gives in August is
    // what it gives, and a player who strips it in autumn waits for spring.
    //
    // **The bush too, now**, and it used to be the exception -- a flat
    // clock, "the thin larder that is everywhere". A flat clock fruits a
    // bush in the middle of a winter the frost has just stripped it for
    // (`frost_takes_the_berries`), and the player asked for no berries in
    // winter at all.
    // ...and the dog rose, picked: its hips set with the berries' summer.
    if matches!(
        block_kind(block),
        BLOCK_BILBERRY_BARE
            | BLOCK_STRAWBERRY_BARE
            | BLOCK_BARE_BUSH
            | primitive_shared::types::BLOCK_ROSEHIP_BARE
            // ...and the cloudberry, whose whole point is the north's short
            // summer (`types::BLOCK_CLOUDBERRY`).
            | primitive_shared::types::BLOCK_CLOUDBERRY_BARE
    ) {
        return Some(FRUIT_SET_C);
    }
    // ...and a tall plant's shoot, which is not fruit and wants the same
    // kind of wait: it comes up in a spring and not in a snowfall. The
    // lower line is the one a wild plant greens at (`GREEN_UP_C`).
    if is_plant_shoot(block) {
        return Some(GREEN_UP_C);
    }
    // ...and a hive filling, only while its bees fly: they bring the nectar,
    // and a bee does not fly in the cold (`bees::BEES_FLY_C`). The same line
    // that says whether a raid stings, so a hive that is safe to rob is a
    // hive that is not filling.
    if primitive_shared::bees::is_hive(block) && ripens_into(block).is_some() {
        return Some(primitive_shared::bees::BEES_FLY_C);
    }
    // ...and a prickly pear, a pad at a time in warm air and into flower only
    // in hot (`opuntia::grows_above_c`): the second line is its season. Asked
    // here and not as a crop -- a frost does not kill a clump, it takes its
    // fruit (`frost_takes_the_berries`).
    if let Some(needs) = primitive_shared::opuntia::grows_above_c(block) {
        return Some(needs);
    }
    // ...and milk setting in a barrel, which the frost holds and does not
    // spoil (`dairy::SETS_ABOVE_C`). Here and not as a crop for the apple's
    // reason: a crop is watered and killed by the frost, and a barrel of
    // milk is neither.
    if block_kind(block) == primitive_shared::types::BLOCK_BARREL_RENNET {
        return Some(primitive_shared::dairy::SETS_ABOVE_C);
    }
    (block == BLOCK_APPLE_LEAVES_PICKED).then_some(FRUIT_SET_C)
}

/// The air a wild plant needs before it spreads, or a shoot grows, in degrees.
///
/// **Five, the base temperature grassland growth is counted from**, and the
/// line a meadow greens at in spring. Below it nothing is sown: a clearing a
/// player cut in December is still bare in January, and the grass comes back
/// with the warm weeks -- which is what grass does.
pub const GREEN_UP_C: f32 = 5.0;

/// One sampled plant in how many is asked to sow a cell beside it.
///
/// **Forty**, worked out from what a player should see. The sample visits
/// two dozen cells a tick round a player (`SAMPLE_PER_TICK`), twenty ticks a
/// second at the default `tick_rate_hz`, in a box of about fifteen thousand cells of which a meadow's plants
/// are a few hundred: some twenty plants a second are sampled, and at forty
/// half a sowing a second is tried -- most refused by the crowd, the ground or
/// the roll landing on a plant. A cut patch a few strides across has only its
/// rim to be sown from, a few dozen of those plants, and fills in over an
/// hour or so of play beside it -- once its stubble has grown back, since
/// nothing is sown into mown turf (`spread`). Four would fill it while a player stood and
/// watched, which reads as the grass undoing the scythe; four hundred would
/// leave it bare for a session, which reads as grass that does not grow.
const SPREAD_ONE_IN: f32 = 40.0;

/// One sampled leaf in a wood in how many drops a seedling.
///
/// **Rare, because a tree is the slow thing.** A wood's canopy is most of
/// what the sample touches there, so at three thousand a seedling is tried
/// about once a couple of minutes near a player, and nearly always refused:
/// it needs a gap in the crowns overhead and room for a tree round it. What a
/// player notices is that the clearing they cut beside camp has a sapling or
/// two in it after a few evenings -- and grows back as a wood after that,
/// on the young tree's clock (`TREE_STAGE_SECONDS`).
const SEEDLING_ONE_IN: f32 = 3000.0;

/// One sampled cell of bare earth in how many greens over, if it may.
const TURF_ONE_IN: f32 = 40.0;

/// How far a plant sows, in cells, either way.
///
/// Two: a patch creeps outward a stride at a time, rather than seeding the
/// far side of a clearing from the near one.
const SPREAD_REACH: i32 = 2;

/// How many plants any five-by-five patch of ground may hold.
///
/// **Seven of twenty-five, which is under a third** -- about as thick as the
/// generator grows a meadow (`worldgen::Biome::grass_spacing`, a tuft in three
/// columns on a plain). A meadow that only ever thickened would be a lawn of
/// tufts in a few hours, a field a player could no longer see the ground of,
/// and the flowers and the plantain in it crowded out by grass.
///
/// **Any patch, not the patch round the cell being sown.** The first version
/// counted only the five-by-five centred on the new plant, and that bounds
/// nothing: every sowing into a patch with room pushes the patches beside it
/// past seven, and a cut lawn sown over and over came out more than half
/// tufts (`a_cut_meadow_fills_in_over_an_evening_and_stops_short_of_a_lawn`).
/// So a plant goes in only where every patch it would fall into has room
/// (`crowded`).
const CROWD: u8 = 7;

/// How many of one kind may stand within `KIN_REACH` of a new one, for the
/// plants that are worth something -- the berries, the plantain, the sundew
/// and the tall plants.
///
/// **Three**: a stand, not a field. A bilberry that carpeted the floor round
/// the first one a player found would be the berry bush's hedgerow economy
/// again, the thing `worldgen::Biome::berry_spacing` was thinned twice to be
/// rid of.
const KIN: usize = 3;

/// How far `KIN` is counted, in columns: **four, twice what a plant sows
/// across**, so every cell a plant can sow into sees the plant itself and
/// every sibling it has already sown. Counted over the sowing reach alone, a
/// strawberry sowing two columns east did not see the one it had sown two
/// columns west, and one plant grew a patch.
const KIN_REACH: i32 = 2 * SPREAD_REACH;

/// The air a picked palm needs before it sets coconuts again, in degrees.
///
/// **Twenty, not the apple's ten**, because a coconut palm is a tropical
/// tree and fruits all year only where the year is warm. In the tropics
/// that is nearly every hour (the season barely reaches there, see
/// `season::seasonal_swing`); on a warm pocket of a temperate coast a palm
/// picked bare in autumn is bare until summer -- which is the difference
/// between a coast to live on and a coast to visit.
pub const COCONUT_SET_C: f32 = 20.0;

/// How long this block takes to become the next thing, if it becomes
/// anything.
///
/// The one place the growing things differ, and they differ only in the
/// number: *what* each turns into is `types::ripens_into`, which both
/// sides of the socket can read.
fn ripening_seconds(block: BlockId) -> Option<f32> {
    ripens_into(block)?;
    Some(match block_kind(block) {
        BLOCK_BARE_BUSH => REGROW_SECONDS,
        // The bush's clock -- but counted only in warm air, so in the
        // year it is slower than the bush and stops for the winter. See
        // `FRUIT_SET_C`. `ripens_into` has already said this is a picked
        // leaf and not the canopy round it.
        BLOCK_APPLE_LEAVES => REGROW_SECONDS,
        // ...and a picked palm, on the same clock in warmer air.
        primitive_shared::types::BLOCK_PALM_FRONDS => REGROW_SECONDS,
        // **A robbed nest too**, which `ripens_into` has always said and
        // this never did: the nest fell through to the crop's fifteen
        // minutes and refilled twice as fast as the comment beside it
        // promised. With nests now three times rarer (`worldgen`'s
        // `NEST_SPACING`), a nest you can empty every quarter of an hour
        // is still a henhouse -- just a smaller one.
        BLOCK_NEST => REGROW_SECONDS,
        // ...and a raided hive, a comb at a time on the bush's clock in warm
        // air (`fruit_sets_above_c`): a hive stripped to the comb is full
        // again in three of the bush's waits, which is most of a season --
        // what the bees are paid for being robbed. See `bees`.
        primitive_shared::types::BLOCK_WILD_HIVE => REGROW_SECONDS,
        // ...and the two berries of the forest floor, and a tall plant's
        // shoot: the world's own growth, on the world's clock, counted in
        // warm air (`fruit_sets_above_c`).
        BLOCK_BILBERRY_BARE | BLOCK_STRAWBERRY_BARE => REGROW_SECONDS,
        // ...and the dog rose, on the bush's clock.
        primitive_shared::types::BLOCK_ROSEHIP_BARE => REGROW_SECONDS,
        // ...and the cloudberry.
        primitive_shared::types::BLOCK_CLOUDBERRY_BARE => REGROW_SECONDS,
        // **A mussel is the slowest thing that comes back here**, and it is
        // the bush's clock multiplied rather than a number of its own, so
        // that the property which has to hold -- a mussel comes back slower
        // than a berry -- is written as a multiple instead of being two
        // constants that happen to be in the right order. See
        // `shore::REGROW_STEPS` for what the multiple buys.
        // **Both ids**, and the bare one is the one that matters: a rock
        // somebody has stripped is exactly the thing that must not come
        // back at a berry's pace. Named rather than left to the default
        // arm, which is the crop's clock -- a quarter of an hour, and a
        // headland worked out this morning full again by lunchtime.
        primitive_shared::types::BLOCK_MUSSEL_BED | primitive_shared::types::BLOCK_MUSSEL_ROCK => {
            REGROW_SECONDS * primitive_shared::shore::REGROW_STEPS as f32
        }
        BLOCK_FIREWEED | BLOCK_CATTAIL | BLOCK_NETTLE | BLOCK_BRACKEN => REGROW_SECONDS,
        primitive_shared::types::BLOCK_ARUNDO => REGROW_SECONDS,
        // **A prickly pear, a pad on the bush's clock**, counted only in warm
        // air (`fruit_sets_above_c`): a cutting is a grown clump in three of
        // the bush's waits, most of a desert summer's week of play, and a
        // grown clump flowers and fruits in two more -- the same wait a bush
        // makes for its berries, on a plant that also has to be grown first.
        primitive_shared::types::BLOCK_CACTUS => REGROW_SECONDS,
        // Milk with rennet in it, setting: half a day at the default day
        // length (`dairy::SETS_IN_DAYS`), counted only above freezing
        // (`fruit_sets_above_c`).
        primitive_shared::types::BLOCK_BARREL_RENNET => {
            primitive_shared::types::DEFAULT_DAY_SECONDS * primitive_shared::dairy::SETS_IN_DAYS
        }
        // **Millet ripens in six tenths of wheat's time**, which is the
        // other half of its bargain: it wants warm air (`min_growing_c`),
        // and in warm air it is the quick crop. Not half -- a grain that
        // ripened twice as fast as wheat for three to a head would out-feed
        // bread even with porridge's smaller bowl.
        primitive_shared::types::BLOCK_MILLET | primitive_shared::types::BLOCK_MILLET_PLANT => CROP_STAGE_SECONDS * 0.6,
        _ => CROP_STAGE_SECONDS,
    })
}

/// Is this one of the stages of a planted crop?
///
/// The question fertility, water and frost all ask, and it is asked of
/// the *stage* rather than of a list of crops. **It is the warmth table,
/// deliberately**: a crop that could be planted without saying what air
/// it needs would be a crop that grows through a blizzard, and the test
/// `every_stage_of_a_sown_crop_says_what_warmth_it_needs` holds the table
/// to every block that stands in a field and ripens.
fn is_crop(block: BlockId) -> bool {
    min_growing_c(block).is_some()
}

/// Is there water close enough to this tilled earth to keep it wet?
///
/// `gy` is the level of the earth itself, not of the crop on it. Water
/// counts at that level -- a channel dug beside the field and filled --
/// or one below it, which is a river whose surface sits a step under its
/// bank. Two below is a well, not a field's water.
///
/// Ice is not liquid, so a frozen channel waters nothing; that costs no
/// rule of its own, because nothing grows in air cold enough to freeze
/// one.
///
/// Public because the hoe asks it too: the moment earth is turned is the
/// moment a farmer learns whether it is wet (`lib.rs`, `field_note`).
pub fn watered(world: &dyn BlockWorld, gx: i32, gy: i32, gz: i32) -> bool {
    (gy - 1..=gy).any(|y| {
        (-WATER_REACH..=WATER_REACH).any(|dx| {
            (-WATER_REACH..=WATER_REACH)
                .any(|dz| world.block(gx + dx, y, gz + dz).is_some_and(is_liquid))
        })
    })
}

/// ...and how much of that is random, as a fraction.
///
/// A quarter, so a hedgerow picked in one sweep does not come back in
/// one instant. Bushes ripening in lockstep is the sort of thing that
/// makes a world read as a spreadsheet.
const REGROW_JITTER: f32 = 0.25;

/// How many cells the random sample looks at per tick, at most.
///
/// Independent of the budget the queue gets, because the two are
/// different kinds of work: the queue is bounded by what players did and
/// the sample is bounded by nothing at all. A few dozen block reads a
/// tick is nothing next to the falling-sand simulation next to it.
const SAMPLE_PER_TICK: usize = 24;

/// How far from a player the sample reaches, in blocks.
///
/// About a chunk and a half. Far enough that bushes come back before you
/// walk back to them, near enough that the reads land in chunks that are
/// certainly loaded.
const SAMPLE_RADIUS: f32 = 20.0;

/// One thing on the clock.
#[derive(Debug, Clone, Copy)]
struct Ripening {
    /// The exact plant and stage that earned this progress.
    block: BlockId,
    /// Seconds of growing left, at full pace.
    left: f32,
    /// How many seconds of growing each second is worth, as of the last
    /// look: one for a watered crop in warm air, a fraction for a dry
    /// one, nothing in air too cold for it. Always one for what the world
    /// planted itself.
    pace: f32,
    /// Seconds until the next look. Infinite for a bush or a nest, which
    /// fill on the flat clock whatever the weather -- see
    /// `the_ground_does_not_hurry_what_the_world_planted_itself`.
    look_in: f32,
    /// Seconds this crop has stood in a drought with no water near it
    /// (`drought::PARCHED_SECONDS`). Back to nought the first look that
    /// finds water -- a jug carried out in the afternoon is the afternoon
    /// saved -- and the crop withers when it runs out.
    parched: f32,
    /// Seconds since the last look: what a thirsty crop has been thirsty
    /// for when the next one finds it so.
    since_look: f32,
}

/// What a look at a growing crop found.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Look {
    /// Growing, at this pace until the next look.
    Growing(f32),
    /// Growing at this pace, in a drought, with no water near it: the
    /// parched clock runs (`Ripening::parched`).
    Thirsty(f32),
    /// Too cold to grow, but still dry. Pause both clocks.
    Dormant,
    /// Park the stage until its chunk is available again.
    Unloaded,
    /// Killed by frost where it stands.
    Frozen,
    /// Harvested, dug up, built over or replaced by another plant.
    Gone,
}

/// Looks at one growing crop: is it still there, is it frozen, and how
/// fast is it growing.
// Sample nearby shade on the growth clock, not every tick. A single
// canopy slows photosynthesis; a solid roof stops it. Don't count a
// prickly pear's own upper pads as a roof.
fn growing_light(world: &dyn BlockWorld, (x, y, z): Cell) -> f32 {
    let mut light = 1.0;
    for dy in 1..=8 {
        let Some(b) = world.block(x, y + dy, z) else { break };
        if b == BLOCK_AIR || block_kind(b) == primitive_shared::types::BLOCK_CACTUS {
            continue;
        }
        if is_leafy(b) || is_branch(b) {
            light = 0.55;
        } else if primitive_shared::types::is_opaque(b) {
            return 0.0;
        }
    }
    light
}

fn look(world: &dyn BlockWorld, soil: &dyn Soil, at: Cell, expected: BlockId) -> Look {
    let Some(here) = world.block(at.0, at.1, at.2) else {
        return Look::Unloaded;
    };
    if here != expected || ripens_into(here).is_none() {
        return Look::Gone;
    }
    // **A picked apple tree asks the air and nothing else** -- no water,
    // no soil, no frost. Asked before the crop's questions, although the
    // crop table would answer "not a crop" anyway, so that nobody adds a
    // warmth row for it there and has a frost wither a canopy.
    if let Some(needs) = fruit_sets_above_c(here) {
        let warm = soil
            .air_c(at.0, at.1, at.2)
            .is_some_and(|air| air.is_finite() && air >= needs);
        if warm && block_kind(here) == primitive_shared::types::BLOCK_CACTUS {
            let light = growing_light(world, at);
            // Pads can establish in partial shade, but flowers need direct sun.
            let flowering = needs >= primitive_shared::opuntia::FLOWERS_C;
            return Look::Growing(if flowering && light < 1.0 { 0.0 } else { light });
        }
        return Look::Growing(if warm { 1.0 } else { 0.0 });
    }
    // **A mussel bed asks the sea bed round it and nothing else.** No air
    // temperature, no soil, no frost -- it is under water, and the one thing
    // that decides whether it fills is whether a starfish is working it
    // (`shore::starfish_stall`). Asked before the crop's questions for the
    // canopy's reason: so that nobody adds a warmth row for it in the crop
    // table and has a frost kill a rock.
    if primitive_shared::shore::is_bed(here) {
        let stalled = primitive_shared::shore::starfish_stall(|dx, dy, dz| {
            world.block(at.0 + dx, at.1 + dy, at.2 + dz)
        });
        return Look::Growing(if stalled { 0.0 } else { 1.0 });
    }
    let Some(needs) = min_growing_c(here) else {
        return Look::Growing(1.0);
    };
    let air = soil.air_c(at.0, at.1, at.2).filter(|c| c.is_finite());
    // Frost first: air below the frost line is also below every crop's
    // minimum, and a crop in it has to die rather than merely wait. The
    // line is the crop's own (`frost_kills_at_c`).
    if air.is_some_and(|c| c <= frost_kills_at_c(here)) {
        return Look::Frozen;
    }
    if air.is_none_or(|c| c < needs) {
        if world.drought(at.0, at.1, at.2) >= primitive_shared::drought::DROUGHT && !watered(world, at.0, at.1 - 1, at.2) {
            return Look::Dormant;
        }
        return Look::Growing(0.0);
    }
    let light = growing_light(world, at);
    if watered(world, at.0, at.1 - 1, at.2) {
        return Look::Growing(light);
    }
    // **A drought on a field with no water near it** (`drought`): from the
    // signs on, slower than a dry field already is, by as much again as the
    // drought is hard -- a field in a dry spell gives less -- and from the
    // drought proper, thirsty, which is a field that dies if nobody waters
    // it within the afternoon. A watered field does not notice: the river
    // is what a drought is a reason to farm beside.
    let severity = world.drought(at.0, at.1, at.2);
    let pace = light / (DRY_FIELD_FACTOR * (1.0 + severity.clamp(0.0, 1.0)));
    if severity >= primitive_shared::drought::DROUGHT {
        Look::Thirsty(pace)
    } else {
        Look::Growing(pace)
    }
}

// Old worlds have four columns, without the plant identity. Preserve
// those timers until the corresponding cell is first seen.
#[derive(Clone, Copy)]
struct SavedClock {
    block: Option<BlockId>,
    seconds: f32,
}

impl SavedClock {
    fn parse(line: &str) -> Option<(Cell, Self)> {
        let mut fields = line.split_whitespace();
        let cell = (fields.next()?.parse().ok()?, fields.next()?.parse().ok()?, fields.next()?.parse().ok()?);
        let seconds: f32 = fields.next()?.parse().ok()?;
        let block = fields.next().map(str::parse).transpose().ok()?;
        (fields.next().is_none() && seconds.is_finite() && seconds >= 0.0).then_some((cell, Self { block, seconds }))
    }

    fn row(self, (x, y, z): Cell) -> String {
        let seconds = self.seconds;
        match self.block {
            Some(block) => format!("{x} {y} {z} {seconds} {block}\n"),
            None => format!("{x} {y} {z} {seconds}\n"),
        }
    }

    fn for_block(self, block: BlockId) -> Option<f32> {
        self.block.is_none_or(|saved| saved == block).then_some(self.seconds)
    }
}

/// What is growing, and where to look for more.
pub struct Growth {
    /// Cell -> what is left of its growing, and how fast it is going.
    ripening: HashMap<Cell, Ripening>,
    /// Cells that changed and have not been looked at.
    pending: Vec<Cell>,
    /// Where the players are, as of the last tick. The sample walks out
    /// from these. Written once a tick by the caller rather than read
    /// from the registry, because a `CellMechanic` is handed a world and
    /// nothing else -- and giving it the player registry would make
    /// every mechanic able to reach every player.
    watching: Vec<(f32, f32, f32)>,
    /// Root -> seconds until the young tree standing on it grows its next
    /// shape. Its own map rather than a row in `ripening`, because growing
    /// is not one block becoming another: it is a tree rebuilt, and none of
    /// the crop's looks apply.
    young: HashMap<Cell, f32>,
    /// Tired furrow -> seconds of lying bare it still needs before it is
    /// rested ([`FALLOW_SECONDS`]). Its own map for the young tree's reason:
    /// nothing grows here, the ground just gets better, and none of a
    /// crop's looks apply.
    ///
    /// Not saved, and it need not be: the sample finds a tired furrow again
    /// after a restart and starts it over, which costs a player at most one
    /// fallow's wait -- and the flag itself is in the block, which is saved.
    resting: HashMap<Cell, f32>,
    /// Mown turf -> seconds until it has grown back
    /// (`garden::MOWN_REGROW_SECONDS`). Its own map for the fallow's reason,
    /// and not saved for it either: the bit is in the block, and the sample
    /// finds a mown cell again after a restart and starts its wait over.
    mown: HashMap<Cell, f32>,
    /// Crop -> how long it had stood thirsty in a drought, read back from the
    /// save and waiting for the sample to find the crop again
    /// (`Ripening::parched`, `load_parched`).
    ///
    /// **Saved, unlike the fallow and the mown turf**, and for a reason those
    /// do not have: their waits only cost a player time if they are lost,
    /// and a lost thirst *gives* a field time. A restart halfway through a
    /// drought used to hand every dry field a fresh afternoon -- on a small
    /// server with a friend, a button that put the drought off. Not derived
    /// from the drought's calendar instead, because the calendar knows when
    /// the drought began and not when the field was last watered; a field
    /// watered an hour before the restart would have come back as dry as one
    /// nobody had touched.
    parched_carry: HashMap<Cell, SavedClock>,
    /// Crop, sapling or bush -> the seconds of its stage it still had to
    /// grow, read back from the save and waiting for the sample to find it
    /// again (`Ripening::left`, `load_ripening`).
    ///
    /// **Saved, because a stage is longer than a sitting.** The stage is
    /// in the block and its clock was only in memory, so every restart
    /// began the stage again: a sapling's forty minutes (`TREE_STAGE_SECONDS`)
    /// never ran out for a player who played in half-hours, and a field
    /// sown before a quit was a field sown again after it.
    left_carry: HashMap<Cell, SavedClock>,
    rng: Rng,
}

impl Default for Growth {
    fn default() -> Self {
        Self::new()
    }
}

impl Growth {
    pub fn new() -> Self {
        Self {
            ripening: HashMap::new(),
            pending: Vec::new(),
            watching: Vec::new(),
            young: HashMap::new(),
            resting: HashMap::new(),
            mown: HashMap::new(),
            parched_carry: HashMap::new(),
            left_carry: HashMap::new(),
            rng: Rng::from_clock(),
        }
    }

    /// The same, with a stated seed. Tests want a world where the same
    /// bush ripens at the same moment twice.
    pub fn seeded(seed: u64) -> Self {
        Self {
            rng: Rng::seeded(seed),
            ..Self::new()
        }
    }

    /// Writes every field's thirst in a drought (`Ripening::parched`, and
    /// what is still waiting to be found again after the last restart), a
    /// line a crop, to `parched.txt`. Text for `upheaval.txt`'s reason. A
    /// world with no thirsty field writes nothing -- and clears the file, so
    /// the end of a drought is not undone by the last save made during it.
    pub fn save_parched(&self, dir: &std::path::Path) -> std::io::Result<usize> {
        let mut rows: Vec<_> = self
            .ripening
            .iter()
            .filter(|(_, r)| r.parched > 0.0)
            .map(|(&c, r)| (c, SavedClock { block: Some(r.block), seconds: r.parched }))
            .chain(self.parched_carry.iter().map(|(&c, &p)| (c, p)))
            .collect();
        rows.sort_by_key(|(c, _)| *c);
        let path = dir.join("parched.txt");
        if rows.is_empty() {
            crate::stores::unput(&path)?;
            return Ok(0);
        }
        std::fs::create_dir_all(dir)?;
        let text: String = rows.iter().map(|&(cell, clock)| clock.row(cell)).collect();
        crate::stores::put(&path, text)?;
        Ok(rows.len())
    }

    /// Reads them back, to be handed to each crop as the sample finds it.
    /// A missing file is no field thirsty.
    pub fn load_parched(&mut self, dir: &std::path::Path) -> std::io::Result<usize> {
        let text = match std::fs::read_to_string(dir.join("parched.txt")) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        self.parched_carry.extend(text.lines().filter_map(SavedClock::parse).filter(|(_, clock)| clock.seconds > 0.0));
        Ok(self.parched_carry.len())
    }

    /// Writes how much of its stage every growing thing has left, a line
    /// each, to `ripening.txt`, beside the thirst and on the same terms
    /// (`save_parched`). See `left_carry` for why.
    pub fn save_ripening(&self, dir: &std::path::Path) -> std::io::Result<usize> {
        let mut rows: Vec<_> = self
            .ripening
            .iter()
            .filter(|(_, r)| r.left.is_finite())
            .map(|(&c, r)| (c, SavedClock { block: Some(r.block), seconds: r.left.max(0.0) }))
            .chain(self.left_carry.iter().map(|(&c, &l)| (c, l)))
            .collect();
        rows.sort_by_key(|(c, _)| *c);
        let path = dir.join("ripening.txt");
        if rows.is_empty() {
            crate::stores::unput(&path)?;
            return Ok(0);
        }
        std::fs::create_dir_all(dir)?;
        let text: String = rows.iter().map(|&(cell, clock)| clock.row(cell)).collect();
        crate::stores::put(&path, text)?;
        Ok(rows.len())
    }

    /// Reads them back, to be handed to each thing as the sample finds it.
    /// A missing file is nothing part-grown.
    pub fn load_ripening(&mut self, dir: &std::path::Path) -> std::io::Result<usize> {
        let text = match std::fs::read_to_string(dir.join("ripening.txt")) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        self.left_carry.extend(text.lines().filter_map(SavedClock::parse));
        Ok(self.left_carry.len())
    }

    /// How many things are waiting to grow. Reported in `/stats`.
    pub fn pending(&self) -> usize {
        self.ripening.len() + self.pending.len()
    }

    pub fn ripening(&self) -> usize {
        self.ripening.len()
    }

    /// Where to sample from this tick.
    pub fn watch(&mut self, points: Vec<(f32, f32, f32)>) {
        self.watching = points;
    }

    /// A cell changed; look at it next step.
    pub fn on_block_changed(&mut self, gx: i32, gy: i32, gz: i32) {
        self.pending.push((gx, gy, gz));
    }

    /// One tick: adopt what changed, sample for what was missed, look at
    /// the crops that are due a look, and grow whatever is ready.
    pub fn step(
        &mut self,
        world: &dyn BlockWorld,
        soil: &dyn Soil,
        dt: f32,
        budget: usize,
    ) -> Vec<BlockChange> {
        // `drain(..).take(budget)` looks like the same thing and is
        // not: the drain removes *everything* whatever the take
        // consumes, so a budget of sixty-four silently threw away five
        // thousand queued cells. Draining exactly the prefix is the
        // whole of the fix.
        let batch: Vec<Cell> = self
            .pending
            .drain(..budget.min(self.pending.len()))
            .collect();
        for at in batch {
            self.consider(world, soil, at);
        }
        let sown = self.sample(world, soil);

        let mut grown = self.grow_young_trees(world, soil, dt);
        grown.extend(self.rest_furrows(world, dt));
        grown.extend(self.regrow_turf(world, soil, dt));
        grown.extend(sown);
        if self.ripening.is_empty() {
            return grown;
        }

        let mut ready = Vec::new();
        // Killed where it stands -- by a frost or by a drought -- and left as
        // dead stalks in the furrow.
        let mut withered = Vec::new();
        // The generator is borrowed apart from the map so the closure can
        // jitter the next look while `retain` holds the map.
        let rng = &mut self.rng;
        self.ripening.retain(|&at, growing| {
            growing.look_in -= dt;
            growing.since_look += dt;
            if growing.look_in <= 0.0 {
                let since = std::mem::take(&mut growing.since_look);
                match look(world, soil, at, growing.block) {
                    Look::Dormant => growing.pace = 0.0,
                    Look::Unloaded => {
                        let block = Some(growing.block);
                        self.left_carry.insert(at, SavedClock { block, seconds: growing.left });
                        if growing.parched > 0.0 {
                            self.parched_carry.insert(at, SavedClock { block, seconds: growing.parched });
                        }
                        return false;
                    }
                    Look::Growing(pace) => {
                        growing.pace = pace;
                        growing.parched = 0.0;
                    }
                    Look::Thirsty(pace) => {
                        growing.pace = pace;
                        growing.parched += since;
                        if growing.parched >= primitive_shared::drought::PARCHED_SECONDS {
                            withered.push(at);
                            return false;
                        }
                    }
                    Look::Frozen => {
                        withered.push(at);
                        return false;
                    }
                    Look::Gone => {
                        self.pending.push(at);
                        return false;
                    }
                }
                growing.look_in =
                    LOOK_SECONDS * rng.range(1.0 - REGROW_JITTER, 1.0 + REGROW_JITTER);
            }
            growing.left -= dt * growing.pace;
            if growing.left > 0.0 || growing.pace == 0.0 {
                return true;
            }
            ready.push((at, growing.block));
            false
        });

        let mut changes: Vec<BlockChange> = withered
            .into_iter()
            .filter_map(|(x, y, z)| {
                // Still in its furrow. A dead crop whose field was dug
                // away in the same instant is not worth dead stalks
                // hanging in the air; the collapse pass has it.
                let under = world.block(x, y - 1, z)?;
                if !can_grow_on(BLOCK_WITHERED_CROP, under) {
                    return None;
                }
                world.set(x, y, z, BLOCK_WITHERED_CROP);
                Some(BlockChange {
                    global_x: x,
                    global_y: y,
                    global_z: z,
                    block_id: BLOCK_WITHERED_CROP,
                })
            })
            .collect();

        for ((x, y, z), expected) in ready {
            // Still the thing that was growing, and still standing on
            // something that can hold what it grows into. Between the
            // deadline being set and now, a player may have dug the
            // ground out from under it or built a wall through it, and
            // writing a bush over whatever is there instead would be
            // worse than losing the bush.
            let Some(here) = world.block(x, y, z) else {
                // Nests and other flat clocks have no periodic look.
                self.left_carry.insert((x, y, z), SavedClock { block: Some(expected), seconds: 0.0 });
                continue;
            };
            if here != expected {
                self.pending.push((x, y, z));
                continue;
            }
            let Some(grown) = ripens_into(here) else { continue };
            let Some(under) = world.block(x, y - 1, z) else { continue };
            if !can_grow_on(grown, under) {
                continue;
            }
            // **A shoot grows into two cells, and only into air.** The upper
            // half goes into the cell over it (`types::plant_partner`), and a
            // shoot under a roof, a branch or a player's shelf stays a shoot
            // rather than growing through it -- the young tree's rule. It
            // comes off the clock, and the sample finds it again and gives it
            // another wait; a shoot that asked every tick would be a queue
            // that never empties under every overhang in the world.
            let top = plant_partner((x, y, z), grown);
            if let Some(((tx, ty, tz), _)) = top {
                if world.block(tx, ty, tz) != Some(BLOCK_AIR) {
                    continue;
                }
            }
            world.set(x, y, z, grown);
            changes.push(BlockChange {
                global_x: x,
                global_y: y,
                global_z: z,
                block_id: grown,
            });
            // **The ash is spent on the harvest it fed.** A crop come ripe --
            // one that grows into nothing further -- takes the dressing out of
            // its furrow, so the next sowing wants ash again. See
            // `wildfire::ASH_DRESSING_FACTOR`.
            //
            // **...and an undressed furrow is left tired by it**
            // (`wildfire::after_harvest`): the next crop there is slower
            // until the ground has lain bare a while or had ash dug in. See
            // `wildfire::TIRED_FIELD_FACTOR`.
            let spent = (is_crop(here) && ripens_into(grown).is_none())
                .then(|| primitive_shared::wildfire::after_harvest(under))
                .flatten()
                .filter(|&spent| spent != under);
            if let Some(spent) = spent {
                world.set(x, y - 1, z, spent);
                changes.push(BlockChange {
                    global_x: x,
                    global_y: y - 1,
                    global_z: z,
                    block_id: spent,
                });
            }
            if let Some(((tx, ty, tz), top)) = top {
                world.set(tx, ty, tz, top);
                changes.push(BlockChange {
                    global_x: tx,
                    global_y: ty,
                    global_z: tz,
                    block_id: top,
                });
            }
        }
        // **What grew is looked at again, because nothing else will.** The
        // write above goes to the world directly and no edit path hears of
        // it, so a seed that came up used to wait for a player to wander
        // near enough for `sample` to find its second stage. Queued rather
        // than put on the clock here, so `consider` decides it on the same
        // terms as everything else: a harvest at the end of the line is
        // looked at once and dropped.
        self.pending.extend(
            changes
                .iter()
                .map(|change| (change.global_x, change.global_y, change.global_z)),
        );
        grown.extend(changes);
        grown
    }

    /// Counts down every young tree, and grows the ones whose time is up.
    /// A tree that is still young afterwards goes back on the clock; one
    /// that could not grow -- no room, or not loaded -- tries again after
    /// another stage's wait rather than every tick.
    /// Runs the fallow clock: a tired furrow that has lain bare for
    /// [`FALLOW_SECONDS`] is rested. One that was sown in the meantime, dug
    /// up, dressed or otherwise stopped being a bare tired furrow comes off
    /// the clock without a change -- the sample will find it again if it
    /// is ever bare and tired once more.
    fn rest_furrows(&mut self, world: &dyn BlockWorld, dt: f32) -> Vec<BlockChange> {
        let mut due = Vec::new();
        self.resting.retain(|&at, left| {
            *left -= dt;
            if *left > 0.0 {
                return true;
            }
            due.push(at);
            false
        });
        due.into_iter()
            .filter_map(|(x, y, z)| {
                let here = world.block(x, y, z)?;
                if !primitive_shared::wildfire::is_tired(here) || world.block(x, y + 1, z) != Some(BLOCK_AIR) {
                    return None;
                }
                let rested = primitive_shared::wildfire::rested(here);
                world.set(x, y, z, rested);
                Some(BlockChange {
                    global_x: x,
                    global_y: y,
                    global_z: z,
                    block_id: rested,
                })
            })
            .collect()
    }

    /// Runs the mown turf's clock: a mown turf whose wait is up grows back,
    /// **in warm air and under open air only** -- the same warmth the wild's
    /// sowing asks ([`GREEN_UP_C`]), and nothing laid over it but air or a
    /// plant. A turf due in the cold waits another look and asks again, so a
    /// meadow cut in the autumn is stubble until the spring; one with a
    /// floor laid over it comes off the clock, and the sample finds it again
    /// if the floor goes.
    fn regrow_turf(&mut self, world: &dyn BlockWorld, soil: &dyn Soil, dt: f32) -> Vec<BlockChange> {
        let mut due = Vec::new();
        self.mown.retain(|&at, left| {
            *left -= dt;
            if *left > 0.0 {
                return true;
            }
            due.push(at);
            false
        });
        let mut grown = Vec::new();
        for (x, y, z) in due {
            let Some(here) = world.block(x, y, z) else { continue };
            if !primitive_shared::garden::is_mown(here) {
                continue;
            }
            let Some(over) = world.block(x, y + 1, z) else { continue };
            if !(over == BLOCK_AIR || is_cross(over)) {
                continue;
            }
            if !warm_enough(soil, (x, y + 1, z)) {
                self.mown.insert((x, y, z), LOOK_SECONDS * 4.0);
                continue;
            }
            let back = primitive_shared::garden::regrown(here);
            world.set(x, y, z, back);
            grown.push(BlockChange { global_x: x, global_y: y, global_z: z, block_id: back });
        }
        grown
    }

    fn grow_young_trees(&mut self, world: &dyn BlockWorld, soil: &dyn Soil, dt: f32) -> Vec<BlockChange> {
        let mut ready = Vec::new();
        self.young.retain(|&at, left| {
            *left -= dt;
            if *left > 0.0 {
                return true;
            }
            ready.push(at);
            false
        });
        let mut changes = Vec::new();
        for at in ready {
            // **A prickly pear grows only in warm air** -- the pads' own line
            // (`opuntia::PAD_GROWS_C`): a stage that came due on a cold night
            // waits for the next wait rather than growing.
            let cold = is_opuntia_root(world, at)
                && !soil.air_c(at.0, at.1, at.2).is_some_and(|air| air.is_finite() && air >= primitive_shared::opuntia::PAD_GROWS_C);
            if !cold {
                changes.extend(grow_young_tree(world, at));
            }
            if young_root(world, at) {
                let jitter = self.rng.range(1.0 - REGROW_JITTER, 1.0 + REGROW_JITTER);
                self.young.insert(at, tree_stage_seconds(world, at) * jitter);
            }
        }
        changes
    }

    /// Puts a cell on the clock if it grows and is not on it already.
    fn consider(&mut self, world: &dyn BlockWorld, soil: &dyn Soil, at: Cell) {
        // A cell nobody has loaded says nothing. Dropping it rather than
        // re-queueing is deliberate: the sample will find it again once
        // somebody is standing near enough for it to matter, and a queue
        // that retries unloaded cells forever is a queue that never
        // empties.
        let Some(block) = world.block(at.0, at.1, at.2) else {
            return;
        };
        if let Some(previous) = self.ripening.get(&at) {
            if previous.block == block {
                return;
            }
            self.ripening.remove(&at);
        }
        let carried_left = self.left_carry.remove(&at);
        let carried_thirst = self.parched_carry.remove(&at).and_then(|saved| saved.for_block(block));
        // A young tree's root goes on its own clock. Asked first and by the
        // blocks round it, because the same twig high in a crown is only
        // wood.
        if is_branch(block) && young_root(world, at) {
            if !self.young.contains_key(&at) {
                let jitter = self.rng.range(1.0 - REGROW_JITTER, 1.0 + REGROW_JITTER);
                self.young.insert(at, tree_stage_seconds(world, at) * jitter);
            }
            return;
        }
        // A tired furrow with nothing on it goes on the fallow clock. Bare
        // means air: a crop sown into it is the furrow being worked again,
        // and a furrow that rested under wheat would not be resting.
        //
        // **An empty cell asks about the furrow under it**, because that is
        // the cell a harvest changes: a reaped crop is an edit to the cell
        // over the ground, and without this the fallow would start whenever
        // the sample next wandered past rather than at the harvest. Asked
        // here rather than by queueing the cell below on every edit, which
        // doubled the queue for the one edit in thousands that is a reaping.
        let furrow = if block == BLOCK_AIR { (at.0, at.1 - 1, at.2) } else { at };
        let ground = if furrow == at { Some(block) } else { world.block(furrow.0, furrow.1, furrow.2) };
        // **Mown turf goes on its own clock** and grows back (`garden`): the
        // cell itself, or the turf under an empty cell -- a tuft pulled is an
        // edit to the cell over the turf, and the mow it left is under it.
        if ground.is_some_and(primitive_shared::garden::is_mown) {
            if !self.mown.contains_key(&furrow) {
                let jitter = self.rng.range(1.0 - REGROW_JITTER, 1.0 + REGROW_JITTER);
                self.mown.insert(furrow, primitive_shared::garden::MOWN_REGROW_SECONDS * jitter);
            }
            return;
        }
        if ground.is_some_and(primitive_shared::wildfire::is_tired) {
            if !self.resting.contains_key(&furrow)
                && world.block(furrow.0, furrow.1 + 1, furrow.2) == Some(BLOCK_AIR)
            {
                let jitter = self.rng.range(1.0 - REGROW_JITTER, 1.0 + REGROW_JITTER);
                self.resting.insert(furrow, FALLOW_SECONDS * jitter);
            }
            return;
        }
        // **Whatever grows, not whichever bush.** The table lives in
        // `types::ripens_into`, so a second growing thing -- the crop --
        // is a row there rather than a third copy of this test.
        let Some(seconds) = ripening_seconds(block) else {
            return;
        };
        let jitter = self.rng.range(1.0 - REGROW_JITTER, 1.0 + REGROW_JITTER);
        let crop = is_crop(block);
        // A picked apple tree is *looked at* like a crop, because its pace
        // is the air's (`look`), and *planted* like a bush, because the
        // ground under a canopy does not hurry it -- see the soil below.
        // **...and a mussel bed, which is looked after for the canopy's
        // reason and not the crop's.** What decides a bed's pace is whether a
        // starfish is lying on the rock beside it (`look`), and that changes
        // *while it grows*: somebody drops one there, or knocks one off. A
        // thing whose pace is set once at the start and never asked again is
        // a bed that goes on filling with a starfish sitting on it -- which
        // is what happened, and what
        // `a_stripped_mussel_bed_fills_a_mussel_at_a_time_and_a_starfish_beside_it_stops_it_dead`
        // is red about. `look_in` is `INFINITY` for anything not on this
        // list, which is the whole of the trap: the pace is a constant and
        // nothing ever contradicts it.
        let looked_after =
            crop || fruit_sets_above_c(block).is_some() || primitive_shared::shore::is_bed(block);
        // **The ground the thing is standing in.** A crop takes two
        // thirds of the time on river silt and half again as long on
        // thin dry ground -- see `worldgen::Fertility`. Applied when
        // the deadline is *set*, so a player cannot speed a field up by
        // carrying soil to it after planting, and so the cost is one
        // lookup per cell that starts growing rather than one per tick.
        //
        // Only what a player planted. A bush and a nest are on the flat
        // clock: they are the world's own larder, and making the wild
        // ones fill faster in a good valley would be a rule with no way
        // to notice it and nothing to decide about it.
        //
        // The water and the air are *not* read here, unlike the soil,
        // because unlike the soil they change under a field that is
        // already growing -- see `look`.
        // **A pot is its own earth** (`garden`): what grows in one grows at
        // the pace its feed gives it -- faster fed, slower overfed -- and not
        // at the pace of the valley the pot happens to stand in, which is a
        // hut's floor's business and not the plant's. Everything in a pot,
        // the bush as well as the crop: a pot fed for its berries is the
        // point of feeding it.
        let pot = world
            .block(at.0, at.1 - 1, at.2)
            .filter(|&under| block_kind(under) == primitive_shared::types::BLOCK_PLANTER);
        let soil_factor = if let Some(pot) = pot {
            primitive_shared::garden::growth_factor(primitive_shared::garden::fertility(pot))
        } else if crop {
            // ...and whether ash was dug into it, read when the deadline is
            // set for the soil's reason. See `wildfire::ASH_DRESSING_FACTOR`.
            let dressed = world
                .block(at.0, at.1 - 1, at.2)
                .is_some_and(primitive_shared::wildfire::is_dressed);
            let ash = if dressed { primitive_shared::wildfire::ASH_DRESSING_FACTOR } else { 1.0 };
            // ...and whether the last crop tired it. Read at sowing for the
            // same reason: resting a furrow under a crop already in it would
            // be resting nothing.
            let tired = world
                .block(at.0, at.1 - 1, at.2)
                .is_some_and(primitive_shared::wildfire::is_tired);
            let worn = if tired { primitive_shared::wildfire::TIRED_FIELD_FACTOR } else { 1.0 };
            soil.growth_factor(at.0, at.2) * ash * worn
        } else {
            1.0
        };
        self.ripening.insert(
            at,
            Ripening {
                block,
                // A known stage keeps its original jitter. Only legacy rows
                // lack an identity and need the fresh-stage cap.
                left: {
                    let fresh = seconds * jitter * soil_factor;
                    match carried_left {
                        Some(saved) if saved.block == Some(block) => saved.seconds,
                        Some(saved) if saved.block.is_none() => saved.seconds.min(fresh),
                        _ => fresh,
                    }
                },
                // A crop is looked at before it grows at all: its first
                // look is due now, in this same step, so a seed sown
                // into a frost withers the tick it is noticed instead of
                // growing for fifteen seconds first.
                pace: if looked_after { 0.0 } else { 1.0 },
                look_in: if looked_after { 0.0 } else { f32::INFINITY },
                // A thirst carried over a restart, if this crop had one.
                parched: carried_thirst.unwrap_or(0.0),
                since_look: 0.0,
            },
        );
    }

    /// Looks at a handful of random cells near the players.
    ///
    /// The safety net described at the top of the file. Cells are picked
    /// in a cube around a player rather than on the surface, because
    /// "the surface" is a question this mechanic would have to ask the
    /// world generator, and a wrong answer to it is a sample that never
    /// finds anything on a hillside.
    fn sample(&mut self, world: &dyn BlockWorld, soil: &dyn Soil) -> Vec<BlockChange> {
        let mut sown = Vec::new();
        if self.watching.is_empty() {
            return sown;
        }
        for _ in 0..SAMPLE_PER_TICK {
            let Some(&(px, py, pz)) = self.rng.pick(&self.watching) else {
                return sown;
            };
            let at = (
                (px + self.rng.range(-SAMPLE_RADIUS, SAMPLE_RADIUS)).floor() as i32,
                // A shorter reach vertically: a player is standing on the
                // ground, and bushes are within a few metres of it.
                (py + self.rng.range(-4.0, 4.0)).floor() as i32,
                (pz + self.rng.range(-SAMPLE_RADIUS, SAMPLE_RADIUS)).floor() as i32,
            );
            if let Some(bare) = frost_takes_the_berries(world, soil, at) {
                sown.push(bare);
            }
            self.consider(world, soil, at);
            sown.extend(self.propagate(world, soil, at));
        }
        sown
    }

    /// What a sampled cell does for the wild round it, if its roll comes up:
    /// a plant sows, a leaf drops a seedling, bare earth greens. See the
    /// module note, "What the wild does on its own".
    ///
    /// **One roll per cell for all three**, each against its own odds, so a
    /// cell costs one draw and one block read whatever it is.
    fn propagate(&mut self, world: &dyn BlockWorld, soil: &dyn Soil, at: Cell) -> Vec<BlockChange> {
        let roll = self.rng.next_f32();
        let Some(here) = world.block(at.0, at.1, at.2) else {
            return Vec::new();
        };
        // **A shrub lifts onto a stem**, now and then, before it is asked to
        // spread: the roll's lowest share is the lift's (`LIFT_ONE_IN`).
        if primitive_shared::opuntia::lifts(here) && roll * LIFT_ONE_IN < 1.0 {
            let lifted = lift_a_shrub(world, soil, at);
            if !lifted.is_empty() {
                self.pending.push(at);
                return lifted;
            }
        }
        if offspring(here).is_some() {
            if roll * SPREAD_ONE_IN < 1.0 {
                return self.spread(world, soil, at).into_iter().collect();
            }
        } else if seeds_trees(here) {
            if roll * SEEDLING_ONE_IN < 1.0 {
                return self.seed_tree(world, soil, at);
            }
        } else if here == BLOCK_DIRT && roll * TURF_ONE_IN < 1.0 {
            let greened = green_up(world, soil, at);
            // Its stubble on the mown clock at once, rather than whenever
            // the sample next happens on it (`green_up`).
            if greened.is_some() {
                self.pending.push(at);
            }
            return greened.into_iter().collect();
        }
        Vec::new()
    }

    /// Sows one cell round the plant at `from`, if the cell the roll lands on
    /// will take it. See [`offspring`] for what is sown, and the constants at
    /// the top for every refusal.
    ///
    /// **One cell tried, not the best of the neighbourhood.** Looking for a
    /// place that would take the seed is a search the size of the patch on
    /// every roll; trying where the seed lands and letting most rolls come to
    /// nothing is what a seed does, and it leaves the rate in `SPREAD_ONE_IN`
    /// honest -- a plant with poor ground round it spreads slowly because most
    /// of its seed falls on it.
    fn spread(&mut self, world: &dyn BlockWorld, soil: &dyn Soil, from: Cell) -> Option<BlockChange> {
        let here = world.block(from.0, from.1, from.2)?;
        let (child, wants) = offspring(here)?;
        let reach = SPREAD_REACH as f32;
        let at = (
            from.0 + self.rng.range(-reach, reach + 1.0).floor() as i32,
            from.1 + self.rng.range(-1.0, 2.0).floor() as i32,
            from.2 + self.rng.range(-reach, reach + 1.0).floor() as i32,
        );
        if world.block(at.0, at.1, at.2)? != BLOCK_AIR {
            return None;
        }
        let under = world.block(at.0, at.1 - 1, at.2)?;
        if !can_grow_on(child, under) {
            return None;
        }
        // **Nothing seeds itself into stubble** (`garden::MOWN`). A tuft may
        // grow on mown turf -- a player may plant one there, and a mown pen
        // still grazes -- but the wild sowing into it put the tufts back on
        // a cut strip within minutes, long before the turf's own clock had
        // grown the blades: the grass that "appears by itself" on ground the
        // player had just cleared. The meadow comes back first, on
        // `MOWN_REGROW_SECONDS`, and its plants after it.
        if primitive_shared::garden::is_mown(under) {
            return None;
        }
        // A cattail keeps to the water's edge, as the generator plants it:
        // its ground rule would take the whole bank up the hill.
        if matches!(block_kind(child), BLOCK_CATTAIL | primitive_shared::types::BLOCK_ARUNDO)
            && !at_the_waters_edge(world, at)
        {
            return None;
        }
        if built_near(world, at) || crowded(world, at, child) {
            return None;
        }
        if block_kind(child) == primitive_shared::types::BLOCK_CACTUS && !room_for_a_pad(world, at, under) {
            return None;
        }
        let fits = match (wants, sky_over(world, at)) {
            (_, Sky::Roofed) => false,
            (Wants::Open, sky) => sky == Sky::Open,
            (Wants::Shade, sky) => sky == Sky::Canopy,
            (Wants::Either, _) => true,
        };
        if !fits || !warm_enough(soil, at) {
            return None;
        }
        world.set(at.0, at.1, at.2, child);
        // A shoot or a picked berry has a wait ahead of it; the queue is how
        // it gets one without waiting for the sample to stumble on it.
        self.pending.push(at);
        Some(BlockChange {
            global_x: at.0,
            global_y: at.1,
            global_z: at.2,
            block_id: child,
        })
    }

    /// Drops a seedling of the tree whose leaf is at `leaf` into a gap within
    /// six columns of it, if there is one where the roll lands.
    ///
    /// **Where a seedling takes**: on turf or bare earth, under open sky --
    /// a gap in the crowns, a clearing, the edge of the wood -- with no wood,
    /// no timber and nothing built within three columns of its root and seven
    /// cells up, which is the room a sapling needs to become a young tree
    /// without its limbs meeting another's. What comes up is the sapling the
    /// generator plants (`worldgen::tree_stage_cells`, stage 0), in the
    /// parent's own leaf and bark -- a birch drops birches -- and it is put on
    /// the young tree's clock at once.
    fn seed_tree(&mut self, world: &dyn BlockWorld, soil: &dyn Soil, leaf: Cell) -> Vec<BlockChange> {
        let Some(parent) = world.block(leaf.0, leaf.1, leaf.2) else {
            return Vec::new();
        };
        let x = leaf.0 + self.rng.range(-6.0, 7.0).floor() as i32;
        let z = leaf.2 + self.rng.range(-6.0, 7.0).floor() as i32;
        // The ground under where it fell: the first thing that is not air,
        // leaf, wood or a plant, no further than a tall tree is tall.
        let mut ground = None;
        for y in (leaf.1 - 24..leaf.1).rev() {
            let Some(block) = world.block(x, y, z) else {
                return Vec::new();
            };
            if block == BLOCK_AIR || is_leafy(block) || is_branch(block) || is_cross(block) || is_flat(block) {
                continue;
            }
            ground = Some((y, block));
            break;
        }
        let Some((ground, soil_block)) = ground else {
            return Vec::new();
        };
        let root = (x, ground + 1, z);
        if !matches!(soil_block, BLOCK_GRASS | BLOCK_DIRT)
            || world.block(root.0, root.1, root.2) != Some(BLOCK_AIR)
            || sky_over(world, root) != Sky::Open
        {
            return Vec::new();
        }
        let crowded = (0..=7).any(|dy| {
            (-3..=3).any(|dz| {
                (-3..=3).any(|dx| {
                    world.block(x + dx, root.1 + dy, z + dz).is_some_and(|b| {
                        is_branch(b) || primitive_shared::wood::is_log(b) || is_built(b)
                    })
                })
            })
        });
        if crowded || !warm_enough(soil, root) {
            return Vec::new();
        }
        let leaves = block_kind(parent);
        let variant = primitive_shared::worldgen::young_tree_variant(x, z);
        let Some(cells) = tree_stage_cells(0, variant, leaves, ground_rise(world, root)) else {
            return Vec::new();
        };
        let place = |(dx, dy, dz): (i32, i32, i32)| (x + dx, ground + dy, z + dz);
        // Every piece of wood into air or a plant, or none of it: half a
        // sapling is a twig standing in the grass.
        let room = cells.iter().filter(|(_, id)| is_branch(*id)).all(|&(at, _)| {
            let (px, py, pz) = place(at);
            world.block(px, py, pz).is_some_and(|b| b == BLOCK_AIR || is_cross(b))
        });
        if !room {
            return Vec::new();
        }
        let mut changes = Vec::new();
        for (at, id) in cells {
            let (px, py, pz) = place(at);
            let free = world
                .block(px, py, pz)
                .is_some_and(|b| b == BLOCK_AIR || (is_branch(id) && is_cross(b)));
            if !free {
                continue;
            }
            world.set(px, py, pz, id);
            changes.push(BlockChange {
                global_x: px,
                global_y: py,
                global_z: pz,
                block_id: id,
            });
        }
        self.pending.push(root);
        changes
    }
}

/// What light a wild plant's seedling needs.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Wants {
    /// Nothing over it but sky: grass, the meadow's flowers, the sun-side
    /// plants.
    Open,
    /// A canopy over it: the fern and the bilberry, the forest floor's own.
    Shade,
    /// Either, and never a roof: bracken, in a light wood and its clearing.
    Either,
}

/// What stands over a cell, all the way up.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Sky {
    /// Air, and nothing that shades.
    Open,
    /// Leaves or wood somewhere over it, and nothing else.
    Canopy,
    /// Anything solid: rock over a cave, a roof, a player's shelf.
    Roofed,
}

/// **Whether the sky reaches a cell, and through what**, read straight up.
///
/// Asked of the blocks because the growth mechanic is handed a world of
/// blocks and not its light (`BlockWorld`), and the blocks answer the one
/// question the light would have been asked for: is this a cave, a house or
/// the forest floor. A plant standing on the column above -- a tuft on a
/// ledge -- shades nothing. A cell nobody has loaded above is taken as sky,
/// because the columns a player stands among are loaded to the top.
fn sky_over(world: &dyn BlockWorld, (x, y, z): Cell) -> Sky {
    let mut canopy = false;
    for above in y + 1..CHUNK_SIZE_Y as i32 {
        match world.block(x, above, z) {
            None => break,
            Some(b) if b == BLOCK_AIR || is_cross(b) || is_flat(b) => {}
            Some(b) if is_leafy(b) || is_branch(b) => canopy = true,
            Some(_) => return Sky::Roofed,
        }
    }
    if canopy {
        Sky::Canopy
    } else {
        Sky::Open
    }
}

/// What a wild plant sows round itself, and the light that needs: `None` for
/// anything that does not spread. A tall plant sows a shoot
/// (`types::PLANT_YOUNG`), a berry sows its picked shrub, which fruits after
/// its wait; everything else sows itself.
///
/// **Not the reeds, the roots, the wild crops or the bushes.** Reeds and
/// roots are placed by where water and shade are, and the ground rule a reed
/// has would take a bed of them up the bank; the wild wheat and cotton are
/// things to find, and a stand that spread would be a field nobody sowed; a
/// berry bush is the larder that was thinned twice.
fn offspring(here: BlockId) -> Option<(BlockId, Wants)> {
    if is_plant_top(here) || is_plant_shoot(here) {
        return None;
    }
    Some(match block_kind(here) {
        BLOCK_TALL_GRASS => (BLOCK_TALL_GRASS, Wants::Open),
        BLOCK_DRY_GRASS => (BLOCK_DRY_GRASS, Wants::Open),
        BLOCK_FLOWER => (BLOCK_FLOWER, Wants::Open),
        // **The four flowers and the yarrow sow themselves as the first
        // flower does**, each into its own light: a drift of poppies is a
        // drift again the summer after it was picked. The bluebell is the
        // fern's kind, and fills the shade.
        kind @ (primitive_shared::types::BLOCK_POPPY
        | primitive_shared::types::BLOCK_CORNFLOWER
        | primitive_shared::types::BLOCK_BUTTERCUP
        | primitive_shared::types::BLOCK_YARROW) => (kind, Wants::Open),
        primitive_shared::types::BLOCK_BLUEBELL => (primitive_shared::types::BLOCK_BLUEBELL, Wants::Shade),
        BLOCK_PLANTAIN => (BLOCK_PLANTAIN, Wants::Open),
        BLOCK_SUNDEW => (BLOCK_SUNDEW, Wants::Open),
        BLOCK_STRAWBERRY | BLOCK_STRAWBERRY_BARE => (BLOCK_STRAWBERRY_BARE, Wants::Open),
        BLOCK_FERN => (BLOCK_FERN, Wants::Shade),
        BLOCK_BILBERRY | BLOCK_BILBERRY_BARE => (BLOCK_BILBERRY_BARE, Wants::Shade),
        BLOCK_BRACKEN => (plant_shoot(BLOCK_BRACKEN), Wants::Either),
        kind @ (BLOCK_FIREWEED
        | BLOCK_NETTLE
        | BLOCK_CATTAIL
        | primitive_shared::types::BLOCK_ARUNDO
        | primitive_shared::types::BLOCK_HIGH_GRASS) => (plant_shoot(kind), Wants::Open),
        // The third round spreads as the herbs do: in the open, each on the
        // ground `can_grow_on` gives it -- the steppe's, the stream's, the
        // desert's, the bog's.
        kind @ (primitive_shared::types::BLOCK_WORMWOOD
        | primitive_shared::types::BLOCK_HORSETAIL
        | primitive_shared::types::BLOCK_CAMELTHORN) => (kind, Wants::Open),
        primitive_shared::types::BLOCK_CLOUDBERRY | primitive_shared::types::BLOCK_CLOUDBERRY_BARE => {
            (primitive_shared::types::BLOCK_CLOUDBERRY_BARE, Wants::Open)
        }
        // **A grown prickly pear drops a pad**, which roots where it lies: on
        // the sand beside it, or up on a clump of its own (`spread` keeps the
        // stand to a clump). A pad that is still growing has none to spare.
        primitive_shared::types::BLOCK_CACTUS if primitive_shared::opuntia::is_grown(here) => {
            (primitive_shared::opuntia::CUTTING, Wants::Open)
        }
        _ => return None,
    })
}

/// The ground cover that thins only by the crowd, not by its kind: grass,
/// flowers and ferns are what a patch is made of. See `KIN`.
fn is_ground_cover(id: BlockId) -> bool {
    matches!(block_kind(id), BLOCK_TALL_GRASS | BLOCK_DRY_GRASS | BLOCK_FERN | primitive_shared::types::BLOCK_HIGH_GRASS)
        || primitive_shared::types::is_flower(id)
}

/// One plant for the `KIN` count, whichever state it is in.
fn kin_of(id: BlockId) -> BlockId {
    match block_kind(id) {
        BLOCK_BILBERRY_BARE => BLOCK_BILBERRY,
        BLOCK_STRAWBERRY_BARE => BLOCK_STRAWBERRY,
        primitive_shared::types::BLOCK_ROSEHIP_BARE => primitive_shared::types::BLOCK_ROSEHIP_BUSH,
        primitive_shared::types::BLOCK_CLOUDBERRY_BARE => primitive_shared::types::BLOCK_CLOUDBERRY,
        kind => kind,
    }
}

/// Whether a plant at `at` would make any five-by-five patch it falls into
/// hold more than a meadow does, or stand too near too many of `child`'s kind.
/// See `CROWD` and `KIN`. The upper half of a tall plant is not a second plant.
///
/// The plants within `KIN_REACH` are read once, a level either side, into a
/// nine-by-nine grid of counts, and the twenty-five patches that contain `at`
/// are summed from the grid: two hundred and forty-three block reads a try,
/// where asking the world for every patch would be nearly two thousand.
fn crowded(world: &dyn BlockWorld, at: Cell, child: BlockId) -> bool {
    const SIDE: usize = (2 * KIN_REACH + 1) as usize;
    let mut counts = [[0u8; SIDE]; SIDE];
    let mut kin = 0;
    for dy in -1..=1 {
        for dz in -KIN_REACH..=KIN_REACH {
            for dx in -KIN_REACH..=KIN_REACH {
                let Some(b) = world.block(at.0 + dx, at.1 + dy, at.2 + dz) else {
                    continue;
                };
                if !is_cross(b) || is_plant_top(b) {
                    continue;
                }
                counts[(dz + KIN_REACH) as usize][(dx + KIN_REACH) as usize] += 1;
                kin += usize::from(kin_of(b) == kin_of(child));
            }
        }
    }
    if !is_ground_cover(child) && kin >= KIN {
        return true;
    }
    // Every patch with `at` in it, by its centre's offset from `at`.
    let patch = |cx: i32, cz: i32| -> u8 {
        (cz - 2..=cz + 2)
            .flat_map(|z| (cx - 2..=cx + 2).map(move |x| (x, z)))
            .map(|(x, z)| counts[(z + KIN_REACH) as usize][(x + KIN_REACH) as usize])
            .sum()
    };
    (-2..=2).any(|cz| (-2..=2).any(|cx| patch(cx, cz) >= CROWD))
}

/// How many cells of prickly pear one stand may be, counted in the box
/// `KIN_REACH` across and a level either side of the new pad.
///
/// **Five**: a clump of three or four cells, and a pad on top -- a stand a
/// player walks round, not a hedge across the erg. `crowded` does not count
/// it (a clump is not a cross), so it is counted here.
const OPUNTIA_STAND: usize = 5;

/// How tall a stand of prickly pear grows, in cells.
const OPUNTIA_TALLEST: i32 = 3;

/// Whether a pad dropped at `at`, onto `under`, may root: on the sand beside
/// a clump, or on the crown of a grown clump with fewer than
/// `OPUNTIA_TALLEST - 1` cells of stand under it -- and not into a stand
/// that is already `OPUNTIA_STAND` cells.
fn room_for_a_pad(world: &dyn BlockWorld, at: Cell, under: BlockId) -> bool {
    use primitive_shared::types::BLOCK_CACTUS;
    if block_kind(under) == BLOCK_CACTUS {
        if !primitive_shared::opuntia::is_grown(under) {
            return false;
        }
        let stacked = (1..OPUNTIA_TALLEST)
            .take_while(|dy| world.block(at.0, at.1 - dy, at.2).is_some_and(|b| block_kind(b) == BLOCK_CACTUS))
            .count() as i32;
        if stacked >= OPUNTIA_TALLEST - 1 {
            return false;
        }
    }
    let mut stand = 0;
    for dy in -1..=1 {
        for dz in -KIN_REACH..=KIN_REACH {
            for dx in -KIN_REACH..=KIN_REACH {
                stand += usize::from(
                    world.block(at.0 + dx, at.1 + dy, at.2 + dz).is_some_and(|b| block_kind(b) == BLOCK_CACTUS),
                );
            }
        }
    }
    stand < OPUNTIA_STAND
}

/// Whether this is something a player put there.
///
/// **Anything that is not the world's own ground, water, wood or growth.**
/// The world lays turf, earth, sand, snow, gravel, clay, mud, peat, rock and
/// scree, and trees of logs and pieces; everything else in a cell -- planks,
/// a chest, a fire, a wall of dressed stone, tilled earth -- is a build, and a
/// wild plant sown against one is a plant in somebody's floor. Logs count as
/// the world's, because a fallen trunk is, and grass beside a log wall is
/// grass outside a cabin rather than in it.
fn is_built(id: BlockId) -> bool {
    if block_kind(id) == BLOCK_FARMLAND {
        return true;
    }
    if id == BLOCK_AIR || is_cross(id) || is_flat(id) || is_leafy(id) || is_branch(id) || is_liquid(id) {
        return false;
    }
    // Every rock, its rubble and every soil the world lays, and a log of any
    // wood: the ground's own (`ground`), asked of the table rather than
    // added to the list below seventy times.
    if primitive_shared::ground::rock_of(id).is_some()
        || primitive_shared::ground::is_soil(id)
        || primitive_shared::wood::is_log(id)
    {
        return false;
    }
    !matches!(
        block_kind(id),
        BLOCK_GRASS
            | BLOCK_DIRT
            | BLOCK_SAND
            | BLOCK_SNOW
            | BLOCK_ICE
            | primitive_shared::types::BLOCK_ICE_SHEET
            | BLOCK_GRAVEL
            | BLOCK_CLAY
            | BLOCK_MUD
            | BLOCK_PEAT
            | BLOCK_SANDY_SOIL
            | BLOCK_DRY_TURF
            | BLOCK_STONE
            | BLOCK_GRANITE
            | BLOCK_LIMESTONE
            | BLOCK_SANDSTONE
            | BLOCK_BASALT
            | BLOCK_COBBLESTONE
            | BLOCK_LOG
            | BLOCK_BIRCH_LOG
            | primitive_shared::types::BLOCK_FIR_LOG
            | primitive_shared::types::BLOCK_SAXAUL_LOG
            // A prickly pear is the desert's own growth, not a build: called
            // one, it refused every pad it dropped beside itself.
            | primitive_shared::types::BLOCK_CACTUS
    )
}

/// Whether anything built stands in the three-by-three-by-three round a cell.
fn built_near(world: &dyn BlockWorld, (x, y, z): Cell) -> bool {
    (-1..=1).any(|dy| {
        (-1..=1).any(|dz| (-1..=1).any(|dx| world.block(x + dx, y + dy, z + dz).is_some_and(is_built)))
    })
}

/// Whether water lies against the ground a cattail would stand on: one of the
/// four cells beside its floor is liquid. The reed's waterline, asked of the
/// blocks (`worldgen`'s `beside_water` asks it of the columns).
fn at_the_waters_edge(world: &dyn BlockWorld, (x, y, z): Cell) -> bool {
    [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .iter()
        .any(|&(dx, dz)| world.block(x + dx, y - 1, z + dz).is_some_and(is_liquid))
}

/// Whether the air in a cell is warm enough for anything wild to grow. A cell
/// nobody has loaded is not, for `Soil::air_c`'s reason.
fn warm_enough(soil: &dyn Soil, (x, y, z): Cell) -> bool {
    soil.air_c(x, y, z).is_some_and(|air| air.is_finite() && air >= GREEN_UP_C)
}

/// A leaf a seedling can fall from: the oak's, the birch's and the maple's.
///
/// **Not an apple's**: a young tree keeps its leaf and never fruits
/// (`worldgen::fruit_cells` hangs apples only at generation), so a seedling
/// of one would be an apple tree with no apples on it for good. Not an
/// acacia's or a palm's, whose young trees would be an oak's shape.
fn seeds_trees(id: BlockId) -> bool {
    matches!(block_kind(id), BLOCK_LEAVES | BLOCK_BIRCH_LEAVES | BLOCK_MAPLE_LEAVES)
}

/// A berry in a hard frost falls, and the plant stands bare until warm air
/// fruits it again.
///
/// **"убери ягоды зимой вовсе, сделай охоту единственным способом выжить".**
/// Before this a bush that fruited in September was still full in January,
/// so a winter was lived on whatever the woods had kept -- and the woods kept
/// everything. At [`FROST_C`] now the bush, the bilberry and the strawberry
/// drop what they carry, and nothing sets again below [`FRUIT_SET_C`]
/// (`fruit_sets_above_c`), so the berries a player has in the winter are the
/// ones they picked before the first frost and the rest of the winter's food
/// is meat. That is a decision the autumn has to make, which is the point.
///
/// **Frost, not the calendar.** `Season::Winter` was the other reading, and
/// it would strip a tropical bush in a "winter" that never freezes and leave
/// a taiga bush full through a September snowfall. The air is what a berry
/// actually dies of.
///
/// **Found by the sampler, not swept.** A sweep over every loaded bush on
/// the day the frost comes is a spike, and nobody is there to see the bushes
/// nobody is near. The sampler reaches a cell round a player about every
/// half-minute (`SAMPLE_PER_TICK` over the box `SAMPLE_RADIUS` spans), which
/// is sooner than a player walking up to a bush can pick it.
fn frost_takes_the_berries(world: &dyn BlockWorld, soil: &dyn Soil, at: Cell) -> Option<BlockChange> {
    let bare = match block_kind(world.block(at.0, at.1, at.2)?) {
        BLOCK_BERRY_BUSH => BLOCK_BARE_BUSH,
        BLOCK_BILBERRY => BLOCK_BILBERRY_BARE,
        BLOCK_STRAWBERRY => BLOCK_STRAWBERRY_BARE,
        primitive_shared::types::BLOCK_CLOUDBERRY => primitive_shared::types::BLOCK_CLOUDBERRY_BARE,
        // ...and a prickly pear's fruit, and its flowers: a frost takes both,
        // and the clump stands bare until a hot spell flowers it again.
        primitive_shared::types::BLOCK_CACTUS
            if matches!(
                primitive_shared::opuntia::stage(world.block(at.0, at.1, at.2)?),
                Some(primitive_shared::opuntia::Stage::Flowering | primitive_shared::opuntia::Stage::Fruiting)
            ) =>
        {
            primitive_shared::opuntia::at_stage(primitive_shared::opuntia::Stage::Grown)
        }
        // **Not the dog rose.** Its hips hang on through the frost -- they
        // are sweeter after one -- and that is the whole of what the bush is
        // for: the one fruit a winter walk can still find
        // (`types::BLOCK_ROSEHIP_BUSH`). `the_frost_leaves_the_rose_hips` holds it.
        _ => return None,
    };
    let air = soil.air_c(at.0, at.1, at.2)?;
    if !(air.is_finite() && air <= FROST_C) {
        return None;
    }
    world.set(at.0, at.1, at.2, bare);
    Some(BlockChange { global_x: at.0, global_y: at.1, global_z: at.2, block_id: bare })
}

/// Bare earth greening over: a full block of dirt with air or a plant on it,
/// under open sky, beside turf on its own level, with nothing built round
/// it and warm air over it, becomes turf.
///
/// **Beside turf, not merely in the open.** Grass creeps; it does not fall
/// out of the sky onto a dug patch in the middle of a field of earth. And
/// only a *whole* block of dirt: a spadeful laid as a layer is a player's,
/// and so is tilled earth, which is not dirt at all.
fn green_up(world: &dyn BlockWorld, soil: &dyn Soil, at: Cell) -> Option<BlockChange> {
    if world.block(at.0, at.1, at.2)? != BLOCK_DIRT {
        return None;
    }
    let over = world.block(at.0, at.1 + 1, at.2)?;
    if !(over == BLOCK_AIR || is_cross(over)) {
        return None;
    }
    let beside_turf = [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .iter()
        // By kind: the turf's lip on a slope (`dig::is_turf_lip`) is turf
        // to creep from like any other.
        .any(|&(dx, dz)| world.block(at.0 + dx, at.1, at.2 + dz).is_some_and(|b| block_kind(b) == BLOCK_GRASS));
    if !beside_turf || built_near(world, at) || sky_over(world, at) != Sky::Open || !warm_enough(soil, at) {
        return None;
    }
    // **Stubble first, not a meadow.** This laid whole turf, and the mesher
    // grows its full knee-high blades on whole turf the frame it arrives: a
    // patch dug bare, or a flood plain the water had just left, stood as
    // earth for a while and then was a finished meadow in one frame -- "трава
    // появляется сама". Earth greening over is a short green first; the turf
    // goes on the mown clock (`consider`, `MOWN_REGROW_SECONDS`) from here,
    // and the blades come when that is up.
    let green = primitive_shared::garden::mown(BLOCK_GRASS).unwrap_or(BLOCK_GRASS);
    world.set(at.0, at.1, at.2, green);
    Some(BlockChange {
        global_x: at.0,
        global_y: at.1,
        global_z: at.2,
        block_id: green,
    })
}

/// How far the ground under each column round a root stands above the ground
/// under the root: the highest block with a full top within four of it. What
/// every young tree's limbs are grown against (`worldgen::tree_stage_cells`).
fn ground_rise(world: &dyn BlockWorld, (x, y, z): Cell) -> impl Fn(i32, i32) -> i32 + Copy + '_ {
    move |dx: i32, dz: i32| {
        (-4..=4)
            .rev()
            .find(|&dy| {
                world
                    .block(x + dx, y - 1 + dy, z + dz)
                    .is_some_and(|b| has_full_top(b) && !is_branch(b) && !is_leafy(b))
            })
            .unwrap_or(-5)
    }
}

/// Whether this cell is the root of a tree that is still growing: a piece
/// of wood narrower than a grown tree's foot, standing on turf or earth.
///
/// Nothing else in the world is that. A grown tree's foot is `GROWN_FOOT`
/// wide or wider, a limb has air under it, and a player cannot place a
/// piece of branch.
fn young_root(world: &dyn BlockWorld, (x, y, z): Cell) -> bool {
    // **Never a palm.** A palm's trunk is a piece of branch as narrow as a
    // sapling's, and a palm on a warm coast's turf would otherwise be read
    // as a young oak and grown into one overnight.
    world
        .block(x, y, z)
        .filter(|&b| block_kind(b) != primitive_shared::types::BLOCK_PALM_TRUNK)
        .and_then(branch_width)
        .is_some_and(|width| width < GROWN_FOOT)
        && world.block(x, y - 1, z).is_some_and(|under| {
            matches!(block_kind(under), BLOCK_GRASS | BLOCK_DIRT)
                // ...and a prickly pear's on the sand it grew in.
                || (is_opuntia_root(world, (x, y, z))
                    && matches!(primitive_shared::ground::as_common(under), BLOCK_SAND | BLOCK_SANDY_SOIL))
        })
}

/// Whether the piece at a cell is a prickly pear's wood (`opuntia`, "the
/// tree").
fn is_opuntia_root(world: &dyn BlockWorld, (x, y, z): Cell) -> bool {
    world
        .block(x, y, z)
        .and_then(primitive_shared::types::piece_log)
        .is_some_and(|log| log == primitive_shared::types::BLOCK_CACTUS_LOG)
}

/// How long a young tree at a root waits between shapes, in seconds.
///
/// **A prickly pear twice an oak's**: a shrub that became a tree in an
/// evening would be a farm for cactus wood, and an opuntia is a slow plant --
/// the pads come fast, the trunk takes years. Counted only in warm air
/// besides (`grow_young_trees`), so in a desert's winter it does not grow.
fn tree_stage_seconds(world: &dyn BlockWorld, at: Cell) -> f32 {
    if is_opuntia_root(world, at) {
        TREE_STAGE_SECONDS * OPUNTIA_TREE_SLOWER
    } else {
        TREE_STAGE_SECONDS
    }
}

/// See [`tree_stage_seconds`].
const OPUNTIA_TREE_SLOWER: f32 = 2.0;

/// One sampled bare shrub in how many lifts onto a stem, if it may.
///
/// **Rare**: the sampler touches a shrub near a player every half-minute or
/// so, so at four hundred a shrub watched over lifts in a few hours of play,
/// and a stand of shrubs turns into a stand of young trees over days. A shrub
/// a player planted is a tree only if they wait for it.
const LIFT_ONE_IN: f32 = 400.0;

/// A grown shrub on the sand lifted onto a stem of wood: the tree's stage 0
/// (`opuntia::tree_cells`), rooted where the shrub stood, the clump on top of
/// the stem. Only under open sky, in warm air, with the cell over it free;
/// says what changed, and nothing if it did not.
///
/// Rejected: *the shrub's ripening clock* (`types::ripens_into`). That table
/// turns one cell into one cell, and this is two -- the stem where the clump
/// was and the clump a cell up -- which is the young tree's kind of change.
fn lift_a_shrub(world: &dyn BlockWorld, soil: &dyn Soil, (x, y, z): Cell) -> Vec<BlockChange> {
    let (Some(here), Some(under), Some(over)) = (world.block(x, y, z), world.block(x, y - 1, z), world.block(x, y + 1, z)) else {
        return Vec::new();
    };
    let on_sand = matches!(primitive_shared::ground::as_common(under), BLOCK_SAND | BLOCK_SANDY_SOIL);
    let warm = soil.air_c(x, y, z).is_some_and(|air| air.is_finite() && air >= primitive_shared::opuntia::PAD_GROWS_C);
    if !primitive_shared::opuntia::lifts(here) || !on_sand || over != BLOCK_AIR || !warm || sky_over(world, (x, y + 1, z)) != Sky::Open {
        return Vec::new();
    }
    let rise = ground_rise(world, (x, y, z));
    let Some(cells) = primitive_shared::opuntia::tree_cells(0, young_tree_variant(x, z), rise) else {
        return Vec::new();
    };
    let mut changes = Vec::new();
    for ((dx, dy, dz), id) in cells {
        let at = (x + dx, y - 1 + dy, z + dz);
        world.set(at.0, at.1, at.2, id);
        changes.push(BlockChange { global_x: at.0, global_y: at.1, global_z: at.2, block_id: id });
    }
    changes
}

/// Grows the young tree rooted at `(x, y, z)` into its next shape, if there
/// is room for it, and says what changed.
///
/// **Which shape it is now is read off its stem** -- how many pieces stand
/// straight up from the root and how wide the foot is -- against every
/// young shape its column's variant has (`worldgen::stem_of`). The limbs
/// and leaves are not asked: a shoot the ground refused, a leaf a player
/// took, a leaf another crown put in the way would all make an exact match
/// fail, and the stem is what a player would have to cut down to stop a
/// tree growing.
///
/// **It grows only into room.** Every piece of the next shape has to land
/// in air, leaves, a tuft of grass, or where the tree already has that
/// piece, and no piece may come to stand beside wood that is neither the
/// old tree nor the new one -- a young tree under a roof, against a wall or
/// grown into another tree's limbs waits instead. Writing through them was
/// the alternative, and a tree that ate a player's roof over the course of
/// an evening would be the one bug nobody forgives.
///
/// What the old shape had and the new one does not comes out first, and
/// only where the world still holds exactly that block; then the wood goes
/// in, and the leaves into whatever air is left.
fn grow_young_tree(world: &dyn BlockWorld, (x, y, z): Cell) -> Vec<BlockChange> {
    let variant = young_tree_variant(x, z);
    let Some(foot) = world.block(x, y, z).and_then(branch_width) else {
        return Vec::new();
    };
    let stem = (0..16)
        .take_while(|&dy| world.block(x, y + dy, z).is_some_and(is_branch))
        .count() as i32;
    // The ground round the root, for the limbs. See `ground_rise`.
    let rise = ground_rise(world, (x, y, z));
    // The leaf of the wood whose bark the foot is in: a birch's, a willow's.
    // ...and a prickly pear's wood wears pads (`opuntia`, "the tree").
    let opuntia = is_opuntia_root(world, (x, y, z));
    let bark_leaves = if opuntia {
        primitive_shared::types::BLOCK_CACTUS
    } else {
        world
            .block(x, y, z)
            .and_then(primitive_shared::types::piece_log)
            .and_then(primitive_shared::wood::wood_of)
            .map_or(BLOCK_LEAVES, |wood| wood.leaves)
    };
    // The shapes to read the stem against: every tree's stem but the prickly
    // pear's is the oak's in any leaf, and the prickly pear's are its own.
    let shapes = if opuntia { bark_leaves } else { BLOCK_LEAVES };
    let Some(stage) = (0..TREE_STAGES - 1).find(|&s| {
        tree_stage_cells(s, variant, shapes, rise).is_some_and(|cells| stem_of(&cells) == (stem, foot))
    }) else {
        return Vec::new();
    };
    let place = |(dx, dy, dz): (i32, i32, i32)| (x + dx, y - 1 + dy, z + dz);
    let Some(old) = tree_stage_cells(stage, variant, shapes, rise) else {
        return Vec::new();
    };
    // The leaf it grows: whatever leaf its present shape wears, so an apple
    // sapling stays an apple tree. **With its leaves picked off, what its
    // bark says** -- a birch stripped bare is still a birch, and grown in the
    // oak's leaf its white stem would be the one thing the new shape refused
    // to overwrite, and it would never grow again.
    let leaves = old
        .iter()
        .filter(|(_, id)| is_leafy(*id))
        .find_map(|&(at, _)| {
            let (px, py, pz) = place(at);
            world.block(px, py, pz).filter(|&b| is_leafy(b))
        })
        .unwrap_or(bark_leaves);
    let (Some(old), Some(new)) = (
        tree_stage_cells(stage, variant, leaves, rise),
        tree_stage_cells(stage + 1, variant, leaves, rise),
    ) else {
        return Vec::new();
    };
    // **A clump of pads is the shape's whatever its season**: one in flower
    // or fruit where the old shape had a bare one is still the old shape's,
    // to be grown over or taken away -- compared as ids, a clump in fruit was
    // a foreign block in the tree's way and the tree never grew again.
    let same = |a: BlockId, b: BlockId| a == b || (block_kind(a) == primitive_shared::types::BLOCK_CACTUS && block_kind(b) == primitive_shared::types::BLOCK_CACTUS);
    // Later cells win, as they do when a tree is written: wood over leaf.
    let old: HashMap<Cell, BlockId> = old.into_iter().map(|(at, id)| (place(at), id)).collect();
    let new: HashMap<Cell, BlockId> = new.into_iter().map(|(at, id)| (place(at), id)).collect();

    for (&(px, py, pz), &id) in &new {
        let Some(there) = world.block(px, py, pz) else {
            return Vec::new(); // not loaded: come back when it is
        };
        if !is_branch(id) {
            continue;
        }
        let ours = old.get(&(px, py, pz)).is_some_and(|&was| same(was, there));
        if !(there == BLOCK_AIR || is_leafy(there) || is_cross(there) || ours) {
            return Vec::new();
        }
        let beside = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];
        for (dx, dy, dz) in beside {
            let near = (px + dx, py + dy, pz + dz);
            let foreign = world.block(near.0, near.1, near.2).is_some_and(is_branch)
                && !old.get(&near).is_some_and(|&b| is_branch(b))
                && !new.get(&near).is_some_and(|&b| is_branch(b));
            if foreign {
                return Vec::new();
            }
        }
    }

    let mut changes = Vec::new();
    let mut put = |(px, py, pz): Cell, id: BlockId| {
        world.set(px, py, pz, id);
        changes.push(BlockChange {
            global_x: px,
            global_y: py,
            global_z: pz,
            block_id: id,
        });
    };
    for (&at, &id) in &old {
        if !new.contains_key(&at) && world.block(at.0, at.1, at.2).is_some_and(|there| same(id, there)) {
            put(at, BLOCK_AIR);
        }
    }
    for (&at, &id) in new.iter().filter(|(_, id)| is_branch(**id)) {
        if world.block(at.0, at.1, at.2) != Some(id) {
            put(at, id);
        }
    }
    for (&at, &id) in new.iter().filter(|(_, id)| !is_branch(**id)) {
        if world.block(at.0, at.1, at.2).is_some_and(|b| b == BLOCK_AIR || is_cross(b)) {
            put(at, id);
        }
    }
    changes
}

#[cfg(test)]
#[path = "growth_tests.rs"]
mod tests;
