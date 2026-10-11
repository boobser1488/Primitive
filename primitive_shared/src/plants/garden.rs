//! **The meadow a player can cut, a plant dug up whole, and a pot of earth
//! that can be fed and overfed.**
//!
//! Three requests from one evening in the garden, and they are one module
//! because they are one question asked three ways: *what does a player do
//! to a living thing that is not killing it for what it drops?*
//!
//! ## "Почему-то трава не ломается"
//!
//! What would not break was not a block. The meadow is two things drawn
//! together: the tufts, which are blocks the server knows (`BLOCK_TALL_GRASS`,
//! one every few columns, the meadow's fibre), and the low blades between
//! them, which the client's mesher lays on open turf and nobody else knows
//! about (`engine::meadow`). A player swinging at the blades was swinging at
//! the turf under them: a second and a half of cracks on a whole cube, and
//! then the sod came off with nothing in the hand and the grass gone with the
//! earth. A player who pulled a tuft instead watched the blades go on
//! standing in its cell, because the blades had been growing *inside* it.
//! Grass that cannot be cut and grass that does not go when it is pulled are
//! both "the grass does not break".
//!
//! **The answer is a state of the turf, and it is on the server**:
//! [`MOWN`], one variant bit of the turf block. The first swing at a turf is
//! the mow now -- a tuft's quarter second by hand, faster with a knife -- and
//! leaves the turf mown: stubble on top, no blades over it, the sod still on.
//! The second swing lifts the sod as the first one used to. A mown turf grows
//! back on the server's clock in warm air (`logic::growth`), so a cut meadow
//! is a lawn for a day or two and then a meadow again.
//!
//! Weighed and rejected:
//!
//! * **Blades as blocks.** Ten times the fibre in every meadow, every pasture
//!   a wall for the pathfinder and the ray, a chunk stream ten times fatter --
//!   for a picture. The note at the top of `engine::meadow` already said this.
//! * **Cutting the blades on the client alone.** A cut nobody else sees, lost
//!   on the next remesh and never grown back, is not a cut.
//! * **A new kind of block for mown turf.** It would have to be taught every
//!   rule the turf has -- the lips on a slope, the plants that root in it, the
//!   footsteps, the thaw -- where one bit of the turf's own variant leaves
//!   every one of those rules reading the kind they always read. The field is
//!   free on whole turf, and on a lip ([`crate::dig::is_turf_lip`]) the only
//!   side a lip is ever bitten from uses two of its three bits, so the third
//!   is free there too (`dig::bite` strips it).
//!
//! **What a mow gives**: a handful of cut grass -- fibre, which a rack cures to
//! hay (`rack::cures_into`) -- to a blade (`Work::Plant`), and nothing to a bare
//! hand, which tears a meadow and does not gather it. So a knife and a meadow
//! are a winter's hay, paid for in the knife's edge and in the meadow's time
//! to grow back -- a strip cut this morning gives nothing more until the day
//! after tomorrow, which is what makes where to cut a choice.
//!
//! Left for the flock's side, and said so rather than done half: a mown pen
//! still grazes (`animals::is_pasture` asks what may grow on the turf, and a
//! tuft may grow on mown turf). Hay or grazing out of the same strip is the
//! decision that would make it right, and it belongs to the file that keeps
//! the flock.
//!
//! ## A plant dug up with its root
//!
//! Breaking a plant gives what it gives -- berries, fibre, a cut flower.
//! **Held with the sprint key, the same swing takes [`UPROOT_FACTOR`] times as
//! long and lifts the plant whole**, root and clod, into the pack: the plant's
//! own kind with a stage in its variant ([`is_rooted`]). A cut flower is the
//! plain kind and has no root, and planting one is refused; a rooted one is
//! planted as the plain kind again, and the clock stops.
//!
//! **Out of the ground it wilts**, on the rot clock (`logic::rot` on the
//! server, a stage a step at most): faster in heat and in the sun, slower in
//! the shade, in the cold and in wet or damp air ([`wilt_pace`]), and after
//! [`LAST_STAGE`] it is dead -- a handful of withered stalks, which is at least
//! humus for a pot. Seven stages is a day and three quarters in the shade of a
//! temperate afternoon, most of a day carried in the sun, and three and a half
//! in a cool wet week: a bush from the far valley comes home alive if it is
//! carried home, and not if it rides in the pack for the whole trip.
//!
//! ## A pot, and what it is fed
//!
//! The pot is the one the game already had (`BLOCK_PLANTER`, a fired crucible
//! with a spadeful of earth in it); what it grew was always the small plants.
//! What is new is that it is **fed**, and that a pot with a plant in it
//! **travels**:
//!
//! * **Its earth has a fertility** ([`fertility`], the planter's variant, 0 to
//!   [`MOST_FERTILITY`]): ash and a handful of leaves or withered stalks are
//!   one dose, dung cleared off the pot's rim is two. One dose grows what is
//!   in it a quarter faster, two a good deal faster and a berry more at the
//!   harvest; **[`OVERFED`] or more burns it** -- slower than plain earth and
//!   a berry short. Every harvest takes one dose out, so an overfed pot comes
//!   back to good by being cropped, and a fed one wants feeding again.
//! * **Dug up with the sprint key, a pot with a plant in it comes up whole**
//!   (`BLOCK_POTTED_PLANT`): the plant in the stack's word, the earth's
//!   fertility beside it, and **no clock** -- it is in its earth. Put down, it
//!   is the pot and the plant again, wherever there is room for both.
//!
//! So the decisions are the ones the owner asked for: what to carry on a trip
//! (a pot is three kilos and never wilts, a clod weighs nothing and dies in a
//! day), where to keep a garden (a pot on a windowsill, beside the fire's ash,
//! or a bed by the pen the dung falls in), and what to feed the earth -- and
//! how much, because the pot fed three times is worse than the one fed once.

use crate::types::{
    block_kind, is_flower, BlockId, BLOCK_AIR, BLOCK_ASH, BLOCK_BARE_BUSH, BLOCK_BERRY_BUSH, BLOCK_BILBERRY,
    BLOCK_BILBERRY_BARE, BLOCK_DRY_GRASS, BLOCK_DRY_TURF, BLOCK_DUNG, BLOCK_FERN, BLOCK_FIBER, BLOCK_GRASS, BLOCK_HEATHER,
    BLOCK_LEAF_HANDFUL, BLOCK_PLANTAIN, BLOCK_PLANTER, BLOCK_POTTED_PLANT, BLOCK_SANDY_SOIL, BLOCK_STRAWBERRY, BLOCK_STRAWBERRY_BARE,
    BLOCK_SUNDEW, BLOCK_TALL_GRASS, BLOCK_THISTLE, BLOCK_WITHERED_CROP, BLOCK_YARROW, VARIANT_MASK, VARIANT_SHIFT,
};

// ---- the mown meadow ----

/// The variant bit that says a turf has been mown: stubble on top, no blades.
///
/// The third bit, which on a turf lip is the one the lip's side code never
/// uses (a lip is bitten from the top, code 2, `dig::Side::PosY`) -- so a
/// mown lip and an unmown one are both lips, and `dig::bite` strips this
/// before it reads the side.
pub const MOWN: BlockId = 0b100 << VARIANT_SHIFT;

/// **Does this ground grow the mesher's blades, and so carry the mown bit?**
///
/// The green turf, and since the steppe's complaint the dry country's three
/// as well: the savanna's dry turf, and the sandy soil (with the laterite and
/// the solonchak that stand in for it, `ground::as_common`) that grows a few
/// straw blades of its own (`engine::meadow`). It used to be the green turf
/// alone, and the dry country then had the green meadow's bug word for word:
/// «трава не имеет коллизии, сломал что то или поставил трава появилась
/// вновь». A dry tuft pulled, a stone lifted, a block set and taken back --
/// the mow under it (`presses_the_turf`) found a ground that could not be
/// mown, left it as it was, and the next remesh grew straw blades in the
/// cell; and a swing at those blades went into the earth under them, because
/// there was nothing to mow. **The same bit, not a second mechanism**: the
/// mow, its clock (`growth::regrow_turf`), the seeding that keeps off stubble
/// and the client's mow under its own break all ask [`is_mown`] and
/// [`mown`], so teaching those two the dry grounds taught every one of them.
#[inline]
pub fn carries_blades(id: BlockId) -> bool {
    matches!(block_kind(id), BLOCK_GRASS | BLOCK_DRY_TURF) || crate::ground::as_common(id) == BLOCK_SANDY_SOIL
}

/// The variant code a ground bitten from the top carries once mown: the top's
/// side code (`dig::Side::PosY`, 2) with [`MOWN`] over it.
///
/// **Why a bitten dry ground is mown only from the top.** The green turf is
/// only ever bitten from the top (its lip), so the third bit was free on it.
/// The dry grounds are soils and come away a quarter at a time from any of
/// the six sides (`dig::digs_in_slices`), whose codes 4 and 5 already use
/// that bit -- a mown ground bitten from the east would read as one bitten
/// from the north. But a ground bitten from a side grows no blades at all
/// (its top no longer covers the cell, `engine::meadow`), so it has nothing
/// to mow: only the top bite needs the bit, and 6 is a code no side uses.
/// A green lip mown was already exactly this code, so the two agree.
const MOWN_TOP_CODE: BlockId = TOP_CODE | (MOWN >> VARIANT_SHIFT);

/// `dig::Side::PosY`'s code: a bite from the top.
const TOP_CODE: BlockId = 0b010;

/// The variant field's code.
#[inline]
fn variant_code(id: BlockId) -> BlockId {
    (id & crate::types::VARIANT_MASK) >> VARIANT_SHIFT
}

/// Is this turf mown?
#[inline]
pub fn is_mown(id: BlockId) -> bool {
    if !carries_blades(id) {
        return false;
    }
    if id & crate::dig::DUG != 0 {
        return variant_code(id) == MOWN_TOP_CODE;
    }
    id & MOWN != 0
}

/// This turf mown, or `None` for anything that is not unmown turf -- nor a
/// dry ground bitten from a side, which grows no blades to mow
/// ([`MOWN_TOP_CODE`]).
#[inline]
pub fn mown(id: BlockId) -> Option<BlockId> {
    if !carries_blades(id) || is_mown(id) {
        return None;
    }
    if id & crate::dig::DUG != 0 && variant_code(id) != TOP_CODE {
        return None;
    }
    Some(id | MOWN)
}

/// This turf grown back: the bit gone, the lip (if it is one) kept.
#[inline]
pub fn regrown(id: BlockId) -> BlockId {
    if is_mown(id) {
        id & !MOWN
    } else {
        id
    }
}

/// **What a turf is once water has stood on it**, or `None` for anything
/// that is not turf (`ground::is_turf`).
///
/// The blades are the mesher's and grow on any turf with air over it
/// (`engine::meadow`), and water over a cell only hid them: the turf under a
/// flood was never told anything, so the moment the water soaked away or
/// drained off, the whole meadow stood there again in one frame -- "после
/// затопления трава снова появляется". A meadow under water drowns: what
/// comes out of a flood is bare wet earth, greening over again from the
/// turf round it on the wild's clock (`growth::green_up`, which lays
/// stubble first and leaves the blades to the mown turf's own clock).
///
/// **A lip keeps its sod, mown.** The roots in a lip are what hold a slope
/// against running water (`dig::is_turf_lip`); bare earth lowered in its
/// cell is a cut bite, and `logic::water` washes those out. A flood that
/// turned every lip it ran over into earth would then carry the hillside
/// away under it, which is a landslide nobody asked for. So the lip loses
/// its grass and keeps its roots: stubble, on the turf's own clock.
///
/// Rejected: *a drowned bit, or mud.* A bit would be one more state every
/// rule that reads a turf has to learn, for what bare earth already says;
/// mud is the swamp's own ground, with its own plants and its own
/// footsteps, and nothing turns it back into a meadow.
pub fn drowned(id: BlockId) -> Option<BlockId> {
    use crate::types::BLOCK_DIRT;
    if !crate::ground::is_turf(id) {
        return None;
    }
    if crate::dig::is_turf_lip(id) {
        // `None` for a lip already mown: the water writes the cell over it
        // at every eighth it gains or loses, and a change that changes
        // nothing is a packet and a remesh each time.
        return mown(id);
    }
    // A dry turf with a bite out of it is a cut face, not a sod, and the
    // water's own rule for cut faces already decides what becomes of it.
    if crate::dig::bite(id).is_some() {
        return None;
    }
    Some(BLOCK_DIRT)
}

/// **Does `over`, lying on a turf, keep the grass under it pressed flat?**
///
/// The server asks it of whatever a player has just broken, and mows the
/// turf under it (`net::connection`). The mesher grows its blades on any
/// turf with air over it (`engine::meadow`), so without this the moment a
/// rock came away a lawn stood where it had lain -- "под камнями появляется
/// трава, когда их ломаю".
///
/// Rejected: *the generator mowing every turf it lays a stone on.* It is
/// the same answer a break earlier, and the generator's output is held to
/// the block by the tests that keep an old world's new chunks seamless
/// against its old ones (`landforms_tests`, `planet_tests`): a bit changed
/// under every boulder of every world is a seam nobody can see and every
/// one of those tests can.
///
/// **Anything but a coating.** It was "a block with a full top" once, which
/// caught the boulder and the trunk and missed everything a player picks up
/// off the ground -- a pebble, a lump of flint, a stone set down. Then it
/// was "anything but a plant", on the argument that a tuft or a flower *is*
/// the meadow and pulling one leaves the meadow -- and what that left was
/// the owner's report word for word: «если что-то ломаю, например цветок,
/// траву, камень, на этом месте сразу возникает трава, которая ничего не
/// даёт при ломании». A flower pulled, a fern cut, a twig or a bush taken
/// off the turf left a full lawn of the mesher's blades in the same frame:
/// grass that looked like a plant, stood where nothing had grown, and gave
/// nothing to the swing that went at it, because what that swing mows is
/// the turf. A plant's roots and a branch's weight take the grass under
/// them as surely as a stone does, so every one of them leaves stubble now,
/// greening back on the turf's own clock (`MOWN_REGROW_SECONDS`). A tuft
/// asks too, and finds its turf already mown by its own root ball.
///
/// Ash and a cover of snow lie on the grass rather than on its roots, and a
/// swept path is still a lawn: those two alone leave it as it was.
pub fn presses_the_turf(over: BlockId) -> bool {
    use crate::types::{hides_the_floor, is_air, is_liquid};
    !is_air(over) && !is_liquid(over) && !hides_the_floor(over)
}

/// How long a mown turf takes to grow back, in seconds of warm air: two of
/// the bush's days (`growth::REGROW_SECONDS`, 1800), which is an hour of play.
///
/// **Long enough to be a lawn, short enough to be a meadow again by the next
/// trip.** A cut that grew back in minutes would make the stubble a flicker
/// and the mow pointless as a clearing; one that took a season would make
/// hay-making strip a pasture for the rest of the year.
pub const MOWN_REGROW_SECONDS: f32 = 3600.0;

/// What a mow yields, cut with `held`: a handful of cut grass to a blade that
/// cuts growing things (`Work::Plant` -- a knife), nothing to a hand or to
/// anything else. See the module note for why the hand gets nothing.
pub fn mowing_yield(held: Option<BlockId>) -> Option<(BlockId, u32)> {
    let cuts = held.is_some_and(|held| {
        let row = crate::blocks::definition(held);
        row.tool.is_some() && row.work == crate::blocks::Work::Plant
    });
    cuts.then_some((BLOCK_FIBER, 1))
}

/// How long a mow takes with `held`: a tuft's time (`BLOCK_TALL_GRASS`), which
/// is what the blades on a turf are.
pub fn mow_seconds(held: Option<BlockId>) -> Option<f32> {
    crate::types::break_seconds_with(BLOCK_TALL_GRASS, held)
}

// ---- a plant dug up with its root ----

/// How many times as long a careful dig takes as an ordinary one.
pub const UPROOT_FACTOR: f32 = 3.0;

/// The first stage of a rooted plant: just out of the ground.
pub const FIRST_STAGE: u8 = 1;
/// ...as the bits it is written in, for a table that has to name a rooted
/// plant as a constant (the tuft twisted from fibre, `crafting`).
pub const ROOTED_FRESH: BlockId = (FIRST_STAGE as BlockId) << VARIANT_SHIFT;
/// The last stage before it is dead.
pub const LAST_STAGE: u8 = 7;

/// Can this kind be dug up whole and planted again?
///
/// **The small plants a person can lift with a clod of earth**: the turf's
/// grasses, the flowers and herbs, the berries of the forest floor and the
/// berry bush. Not a tall plant, whose two cells are one stalk and would come
/// up as half of one; not a crop, which is sown and not transplanted; not a
/// tree, which is a sapling's business; not a cactus or kelp, which live where
/// no pack goes. None of these spends its variant on anything, which is what
/// lets the stage live there.
pub fn transplantable(id: BlockId) -> bool {
    let kind = block_kind(id);
    crate::ground::is_grass(kind)
        || is_flower(kind)
        || matches!(
            kind,
            BLOCK_TALL_GRASS
                | BLOCK_DRY_GRASS
                | BLOCK_YARROW
                | BLOCK_THISTLE
                | BLOCK_HEATHER
                | BLOCK_PLANTAIN
                | BLOCK_SUNDEW
                | BLOCK_FERN
                | BLOCK_BILBERRY
                | BLOCK_BILBERRY_BARE
                | BLOCK_STRAWBERRY
                | BLOCK_STRAWBERRY_BARE
                | BLOCK_BERRY_BUSH
                | BLOCK_BARE_BUSH
        )
}

/// Is this a plant out of the ground with its root on -- a stage in its
/// variant?
#[inline]
pub fn is_rooted(id: BlockId) -> bool {
    transplantable(id) && id & VARIANT_MASK != 0
}

/// The stage of a rooted plant, [`FIRST_STAGE`] to [`LAST_STAGE`]; nought
/// for anything else.
#[inline]
pub fn wilt_stage(id: BlockId) -> u8 {
    if is_rooted(id) {
        ((id & VARIANT_MASK) >> VARIANT_SHIFT) as u8
    } else {
        0
    }
}

/// `plant` just dug up: its kind at the first stage. `None` for anything that
/// cannot be.
#[inline]
pub fn rooted(plant: BlockId) -> Option<BlockId> {
    transplantable(plant).then(|| block_kind(plant) | (BlockId::from(FIRST_STAGE) << VARIANT_SHIFT))
}

/// What goes into the ground when this is planted: the plant as the world
/// holds it, its clock stopped. Anything that is not rooted comes back as it
/// was.
#[inline]
pub fn planted(id: BlockId) -> BlockId {
    if is_rooted(id) {
        block_kind(id)
    } else {
        id
    }
}

/// **A cut plant has no root.** Planting a transplantable kind needs the
/// rooted one; the plain kind in a pack is a harvest -- a flower picked, a
/// bush's brushwood -- and putting it in the ground would make the careful dig
/// pointless for every plant whose harvest is itself.
#[inline]
pub fn plantable(id: BlockId) -> bool {
    !transplantable(id) || is_rooted(id)
}

/// How much of its life out of the ground this still has: 1 just dug up,
/// falling a seventh a stage. One for anything that is not rooted.
#[inline]
pub fn life_left(id: BlockId) -> f32 {
    match wilt_stage(id) {
        0 => 1.0,
        stage => f32::from(LAST_STAGE + 1 - stage) / f32::from(LAST_STAGE),
    }
}

/// The word for how a rooted plant is doing, for the name under the pointer
/// (the client's `names::condition`): four bands of the seven stages, each
/// saying first that it has its root -- which is what tells it from the cut
/// plant of the same name beside it in the pack. `None` for anything that is
/// not rooted.
pub fn label(id: BlockId) -> Option<&'static str> {
    Some(match wilt_stage(id) {
        0 => return None,
        1 | 2 => "rooted, fresh",
        3 | 4 => "rooted, wilting",
        5 | 6 => "rooted, withering",
        _ => "rooted, nearly dead",
    })
}

/// The weather over a rooted plant, as far as its wilting cares.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WiltAir {
    /// The air, in degrees.
    pub temperature_c: f32,
    /// Whether the sun is on it: `climate::Ambient::sun_c` above nought.
    pub sun: bool,
    /// Whether rain or water is on it.
    pub wet: bool,
    /// Whether the country is damp: the swamp's end of the humidity field.
    pub damp: bool,
}

/// At or below this, a rooted plant wilts at a quarter of its pace: the cold
/// keeps a clod the way it keeps meat (`rot::KEEPS_BELOW_C`).
pub const WILT_COLD_C: f32 = 0.0;
/// At or below this, half its pace: the cellar's line (`rot::COOL_BELOW_C`).
pub const WILT_COOL_C: f32 = 12.0;
/// At or above this, a stage more a step: a hot afternoon.
pub const WILT_HOT_C: f32 = 26.0;

/// How a rooted plant wilts in this air: it ages on every `every`-th step of
/// the rot clock, by `by` stages.
///
/// * **The sun costs a stage a step**, and so does heat -- a clod in the sun
///   on a hot day loses three stages a step and is dead in a little over two.
/// * **Cool air halves the pace and the cold quarters it**; wet or damp air
///   halves it again. A root ball in the rain is a root ball being watered.
///
/// Two bands and two modifiers rather than a curve, for the rot clock's
/// reason: a remainder per stack has nowhere to live, and "the sun kills it,
/// the shade keeps it, the wet keeps it longer" is a thing a player can plan.
pub fn wilt_pace(air: WiltAir) -> (u64, u8) {
    let mut every: u64 = if air.temperature_c <= WILT_COLD_C {
        4
    } else if air.temperature_c <= WILT_COOL_C {
        2
    } else {
        1
    };
    if air.wet || air.damp {
        every *= 2;
    }
    let mut by = 1;
    if air.sun && air.temperature_c > WILT_COOL_C {
        by += 1;
    }
    if air.temperature_c >= WILT_HOT_C {
        by += 1;
    }
    (every, by)
}

/// A rooted plant one step of the rot clock later, number `step`, in `air`:
/// a stage or more on, or -- past the last -- dead stalks. Anything that is
/// not rooted comes back as it was.
pub fn wilted(id: BlockId, step: u64, air: WiltAir) -> BlockId {
    if !is_rooted(id) {
        return id;
    }
    let (every, by) = wilt_pace(air);
    if !step.is_multiple_of(every) {
        return id;
    }
    let next = wilt_stage(id) + by;
    if next > LAST_STAGE {
        BLOCK_WITHERED_CROP
    } else {
        block_kind(id) | (BlockId::from(next) << VARIANT_SHIFT)
    }
}

/// How long a careful dig takes: [`UPROOT_FACTOR`] times the ordinary one.
/// `None` for anything that cannot be dug up whole, or broken at all.
///
/// `above` is the cell over `block`, for a pot: a pot with a plant in it is
/// dug up whole, at three times the pot's own time.
pub fn uproot_seconds(block: BlockId, above: BlockId, held: Option<BlockId>) -> Option<f32> {
    if !uproots(block, above) {
        return None;
    }
    crate::types::break_seconds_with(block, held).map(|seconds| seconds * UPROOT_FACTOR)
}

/// Does a careful dig at `block` lift something whole? A plant that can be
/// transplanted, and a pot with a plant standing in it.
pub fn uproots(block: BlockId, above: BlockId) -> bool {
    (transplantable(block) && !is_rooted(block)) || (block_kind(block) == BLOCK_PLANTER && pottable(above))
}

// ---- the pot ----

/// The dose at which a pot's earth is burnt rather than fed.
pub const OVERFED: u8 = 3;
/// The most a pot's earth can hold: every value of the variant.
pub const MOST_FERTILITY: u8 = 7;

/// How fed a pot's earth is, 0 to [`MOST_FERTILITY`]; nought for anything
/// that is not a pot.
#[inline]
pub fn fertility(block: BlockId) -> u8 {
    if block_kind(block) == BLOCK_PLANTER {
        ((block & VARIANT_MASK) >> VARIANT_SHIFT) as u8
    } else {
        0
    }
}

/// A pot at this fertility.
#[inline]
pub fn pot_at(level: u8) -> BlockId {
    BLOCK_PLANTER | (BlockId::from(level.min(MOST_FERTILITY)) << VARIANT_SHIFT)
}

/// How many doses of feed this is, put into a pot: ash one, a handful of
/// leaves or of withered stalks one (the humus of the forest floor, and of a
/// plant that died out of the ground), dung two. `None` for anything else.
pub fn dose(feed: BlockId) -> Option<u8> {
    match block_kind(feed) {
        BLOCK_ASH | BLOCK_LEAF_HANDFUL | BLOCK_WITHERED_CROP => Some(1),
        BLOCK_DUNG => Some(2),
        _ => None,
    }
}

/// This pot with `doses` more in it; `None` for anything that is not a pot,
/// and for a pot that can take no more (at [`MOST_FERTILITY`]).
pub fn fed(pot: BlockId, doses: u8) -> Option<BlockId> {
    if block_kind(pot) != BLOCK_PLANTER {
        return None;
    }
    let level = fertility(pot);
    if level >= MOST_FERTILITY {
        return None;
    }
    Some(pot_at(level.saturating_add(doses)))
}

/// Is this pot's earth burnt with too much feed?
#[inline]
pub fn is_overfed(level: u8) -> bool {
    level >= OVERFED
}

/// How long something takes to grow in a pot at this fertility, as a
/// multiplier on its time: a quarter off for one dose, two fifths off for
/// two, and **half as long again when it is overfed** -- the burnt pot is
/// slower than plain earth, not merely no better.
pub fn growth_factor(level: u8) -> f32 {
    match level {
        0 => 1.0,
        1 => 0.75,
        2 => 0.6,
        _ => 1.5,
    }
}

/// What a harvest out of a pot at this fertility comes to, for `count` it
/// would have been in plain earth: one more at two doses, one fewer (but
/// never none) overfed.
pub fn harvest(level: u8, count: u32) -> u32 {
    if is_overfed(level) {
        count.saturating_sub(1).max(1)
    } else if level >= 2 {
        count + 1
    } else {
        count
    }
}

/// Is what breaking this gives a *harvest* -- produce that is not the plant
/// itself, and not the fibre every tuft is -- and so something a pot's earth
/// makes more or less of? A ripe crop's grain and a bush's berries are; a cut
/// flower and a pulled tuft are not.
pub fn is_harvest(broken: BlockId) -> bool {
    crate::types::block_drop(broken).is_some_and(|drop| drop != block_kind(broken) && drop != BLOCK_FIBER)
}

/// The pot after a harvest out of it: a dose spent, whatever it had.
#[inline]
pub fn after_harvest(pot: BlockId) -> BlockId {
    if block_kind(pot) != BLOCK_PLANTER {
        return pot;
    }
    pot_at(fertility(pot).saturating_sub(1))
}

/// Does this grow in a pot? The plants a pot holds (`types::grows_in_a_pot`),
/// as they stand in the world.
#[inline]
pub fn pottable(plant: BlockId) -> bool {
    plant != BLOCK_AIR && crate::types::can_grow_on(plant, BLOCK_PLANTER)
}

// ---- a pot with a plant in it, carried ----

/// The word a pot carried with a plant in it keeps: the plant's whole id in
/// the low sixteen bits, the earth's fertility in the three over them. The
/// top byte is quality's, as on every stack (`quality`).
#[inline]
pub fn potted_word(plant: BlockId, level: u8) -> u32 {
    u32::from(plant) | (u32::from(level.min(MOST_FERTILITY)) << BlockId::BITS)
}

/// A pot carried with this plant in it and its earth at this fertility.
pub fn potted(plant: BlockId, level: u8) -> crate::inventory::Stack {
    crate::inventory::Stack::worn(BLOCK_POTTED_PLANT, 1, potted_word(plant, level))
}

/// What a carried pot holds: the plant, and its earth's fertility. `None` for
/// anything that is not a carried pot, and for one whose word names nothing a
/// pot grows -- a number off a wire or out of an old save.
pub fn potted_contents(stack: &crate::inventory::Stack) -> Option<(BlockId, u8)> {
    if block_kind(stack.block) != BLOCK_POTTED_PLANT {
        return None;
    }
    let plant = (stack.damage & 0xFFFF) as BlockId;
    let level = ((stack.damage >> BlockId::BITS) & 0b111) as u8;
    (pottable(plant) && crate::types::is_known_block(plant)).then_some((plant, level))
}

#[cfg(test)]
#[path = "garden_tests.rs"]
mod tests;
