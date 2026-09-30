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
    BLOCK_BILBERRY_BARE, BLOCK_DRY_GRASS, BLOCK_DUNG, BLOCK_FERN, BLOCK_FIBER, BLOCK_GRASS, BLOCK_HEATHER,
    BLOCK_LEAF_HANDFUL, BLOCK_PLANTAIN, BLOCK_PLANTER, BLOCK_POTTED_PLANT, BLOCK_STRAWBERRY, BLOCK_STRAWBERRY_BARE,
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

/// Is this turf mown?
#[inline]
pub fn is_mown(id: BlockId) -> bool {
    block_kind(id) == BLOCK_GRASS && id & MOWN != 0
}

/// This turf mown, or `None` for anything that is not unmown turf.
#[inline]
pub fn mown(id: BlockId) -> Option<BlockId> {
    (block_kind(id) == BLOCK_GRASS && id & MOWN == 0).then_some(id | MOWN)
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
mod tests {
    use super::*;
    use crate::types::{BLOCK_DIRT, BLOCK_FLOWER, BLOCK_STONE};

    const SHADE: WiltAir = WiltAir { temperature_c: 18.0, sun: false, wet: false, damp: false };

    fn steps_to_die(air: WiltAir) -> u64 {
        let mut plant = rooted(BLOCK_FLOWER).unwrap();
        for step in 1..10_000 {
            plant = wilted(plant, step, air);
            if plant == BLOCK_WITHERED_CROP {
                return step;
            }
        }
        panic!("a flower out of the ground in {air:?} never died");
    }

    #[test]
    fn mowing_turf_takes_the_blades_and_keeps_the_turf() {
        let cut = mown(BLOCK_GRASS).expect("turf could not be mown");
        assert!(is_mown(cut));
        assert_eq!(block_kind(cut), BLOCK_GRASS, "mown turf stopped being turf");
        assert_eq!(mown(cut), None, "mown turf was mown again");
        assert_eq!(regrown(cut), BLOCK_GRASS);
        assert!(crate::types::is_known_block(cut), "mown turf is an id the anti-cheat refuses");
        assert_eq!(mown(BLOCK_DIRT), None);
        // ...and on a lip, which stays the lip it was.
        for quarters in 1..crate::dig::SLICES {
            let lip = crate::dig::lowered(BLOCK_GRASS, quarters);
            let cut = mown(lip).expect("a lip could not be mown");
            assert!(crate::dig::is_turf_lip(cut), "a mown lip stopped being a lip");
            assert_eq!(crate::dig::left(cut), crate::dig::left(lip), "mowing a lip changed its height");
            assert!(crate::types::is_known_block(cut), "a mown lip is an id the anti-cheat refuses");
            assert_eq!(regrown(cut), lip);
        }
    }

    #[test]
    fn a_blade_gathers_what_it_mows_and_a_hand_does_not() {
        assert_eq!(mowing_yield(None), None, "a bare hand gathered cut grass");
        assert_eq!(mowing_yield(Some(BLOCK_STONE)), None, "a stone gathered cut grass");
        assert_eq!(mowing_yield(Some(crate::types::BLOCK_FLINT_KNIFE)), Some((BLOCK_FIBER, 1)));
        assert!(mow_seconds(None).unwrap() < crate::types::break_seconds_with(BLOCK_GRASS, None).unwrap());
    }

    #[test]
    fn a_plant_dug_up_is_rooted_and_goes_back_into_the_ground_plain() {
        let dug = rooted(BLOCK_FLOWER).unwrap();
        assert!(is_rooted(dug));
        assert!(!is_rooted(BLOCK_FLOWER), "a flower in the world counts as dug up");
        assert_eq!(planted(dug), BLOCK_FLOWER);
        assert!(plantable(dug));
        assert!(!plantable(BLOCK_FLOWER), "a cut flower can be planted");
        assert!(plantable(BLOCK_STONE), "a stone stopped being placeable for want of a root");
        assert!(crate::types::is_known_block(dug), "a dug-up flower is an id the anti-cheat refuses");
        for stage in FIRST_STAGE..=LAST_STAGE {
            let id = block_kind(dug) | (BlockId::from(stage) << VARIANT_SHIFT);
            assert!(crate::types::is_known_block(id), "a flower at stage {stage} is refused");
        }
        assert_eq!(rooted(crate::types::BLOCK_WHEAT), None, "grain was dug up as a plant");
        assert_eq!(rooted(crate::types::BLOCK_FIREWEED), None, "half a tall plant was dug up");
    }

    #[test]
    fn a_plant_out_of_the_ground_wilts_faster_in_the_sun_and_slower_in_the_cold_and_the_wet() {
        let shade = steps_to_die(SHADE);
        let sun = steps_to_die(WiltAir { sun: true, ..SHADE });
        let hot_sun = steps_to_die(WiltAir { sun: true, temperature_c: 30.0, ..SHADE });
        let cool = steps_to_die(WiltAir { temperature_c: 8.0, ..SHADE });
        let cold = steps_to_die(WiltAir { temperature_c: -5.0, ..SHADE });
        let wet = steps_to_die(WiltAir { wet: true, ..SHADE });
        assert!(hot_sun < sun && sun < shade, "hot sun {hot_sun}, sun {sun}, shade {shade}");
        assert!(shade < cool && cool < cold, "shade {shade}, cool {cool}, cold {cold}");
        assert!(shade < wet, "the rain did not keep a clod: shade {shade}, wet {wet}");
        // A day and three quarters in the shade: seven steps of four a day.
        assert_eq!(shade, u64::from(LAST_STAGE));
    }

    #[test]
    fn a_pot_fed_once_grows_faster_and_one_fed_three_times_grows_slower_than_plain_earth() {
        let plain = BLOCK_PLANTER;
        let once = fed(plain, 1).unwrap();
        let twice = fed(once, 1).unwrap();
        let thrice = fed(twice, 1).unwrap();
        assert!(growth_factor(fertility(once)) < growth_factor(fertility(plain)));
        assert!(growth_factor(fertility(twice)) < growth_factor(fertility(once)));
        assert!(growth_factor(fertility(thrice)) > growth_factor(fertility(plain)), "an overfed pot was not slower");
        assert!(harvest(fertility(twice), 2) > 2, "a fed pot gave no more");
        assert!(harvest(fertility(thrice), 2) < 2, "an overfed pot gave no less");
        assert_eq!(harvest(fertility(thrice), 1), 1, "an overfed pot gave nothing");
        // A harvest spends a dose, so an overfed pot comes back by cropping.
        assert_eq!(fertility(after_harvest(thrice)), 2);
        assert_eq!(fed(pot_at(MOST_FERTILITY), 1), None, "a full pot took more");
        assert_eq!(fed(BLOCK_DIRT, 1), None, "dirt was fed as a pot");
        for level in 0..=MOST_FERTILITY {
            assert!(crate::types::is_known_block(pot_at(level)), "a pot at {level} is refused");
        }
    }

    #[test]
    fn a_carried_pot_keeps_its_plant_and_its_earth() {
        let pot = potted(BLOCK_FLOWER, 2);
        assert_eq!(potted_contents(&pot), Some((BLOCK_FLOWER, 2)));
        let nonsense = crate::inventory::Stack::worn(BLOCK_POTTED_PLANT, 1, potted_word(BLOCK_STONE, 1));
        assert_eq!(potted_contents(&nonsense), None, "a pot of stone was read as a potted plant");
    }
}
