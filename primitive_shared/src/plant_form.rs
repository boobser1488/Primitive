//! **What shape a plant is drawn in**: the crossed planes a tuft has always
//! been, or one of the four shapes that are not a cross.
//!
//! ## What was wrong
//!
//! "Сделай новые модели растений, не только иксообразные, но и квадратные:
//! папоротники, соцветия, лианы." Every plant in the world was two pictures
//! crossed at right angles -- a fern, a berry bush, a heather, a fireweed's
//! spike -- and from standing height a wood's floor or a moor was a field of
//! the same X in different colours. A fern is fronds arching out of a crown,
//! a bush is a mound of leaves you cannot see through, a yarrow is a flat
//! white head on a stalk; a picture on a plane can say none of those once you
//! walk round it.
//!
//! ## The five shapes
//!
//! * [`Form::Cross`] -- the X, kept for what really is a few thin blades:
//!   the grasses, a sedge, a nettle, a reed.
//! * [`Form::Fern`] -- fronds radiating from the middle, each a bent strip of
//!   a frond picture that rises, arches and droops at the tip.
//! * [`Form::Head`] -- the plant's leaves as the X, and its flowers as small
//!   boxes held up on stalks: an umbel, a spike, a cob, a globe, a panicle.
//! * [`Form::Clump`] -- a low shrub of small cubes, each wearing the plant's
//!   foliage: heather, bilberry, the bushes, the steppe's wormwood.
//! * [`Form::Vine`] -- strands hanging down the cell, joined to the cell above
//!   and below so a bine is one rope from the bough it hangs from.
//!
//! **Only the drawing knows**: the shape is decided here, in the shared crate,
//! so a server-side test can hold the world's plants to it, but nothing a
//! player collides with, aims at or breaks changes. Every shape is built
//! inside the box `plant_spot::Spot::bounds` already gives the plant, so the
//! crosshair and the cracks stay where they were.
//!
//! ## Rejected
//!
//! * **A model file per plant.** Thirty plants, thirty files and an importer,
//!   for shapes that are five rules with a few numbers each.
//! * **Every plant a box shape.** A grass blade is a thin thing, and a box
//!   a sixteenth across is a matchstick; the cross is the right picture for
//!   what is mostly air.

use crate::types::{
    block_kind, is_plant_shoot, is_plant_top, BlockId, BLOCK_BARE_BUSH, BLOCK_BERRY_BUSH, BLOCK_BILBERRY,
    BLOCK_BILBERRY_BARE, BLOCK_BLUEBELL, BLOCK_BRACKEN, BLOCK_BUTTERCUP, BLOCK_CAMELTHORN, BLOCK_CATTAIL,
    BLOCK_CLOUDBERRY, BLOCK_CLOUDBERRY_BARE, BLOCK_CORNFLOWER, BLOCK_FERN, BLOCK_FIREWEED, BLOCK_FLOWER,
    BLOCK_HEATHER, BLOCK_HOP, BLOCK_HORSETAIL, BLOCK_POPPY, BLOCK_ROSEHIP_BARE, BLOCK_ROSEHIP_BUSH, BLOCK_WORMWOOD,
    BLOCK_YARROW,
};

/// The shape a plant is drawn in. See the module note.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Form {
    Cross,
    Fern(Fern),
    Head(Head),
    Clump(Clump),
    Vine,
}

/// How a fern's fronds stand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fern {
    /// The fewest fronds a crown has; a hash adds up to two.
    pub fronds: u8,
    /// How high the arch of a frond rises, as a share of the plant's height.
    pub rise: f32,
    /// How far the frond's middle rises above its foot before it arches: a
    /// bracken's frond is held up on its own stalk and opens almost flat.
    pub lift: f32,
}

/// The flowers of a plant as boxes on stalks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Head {
    /// A flat plate of tiny flowers on a few stalks: yarrow.
    Umbel,
    /// Flowers up the top of the stem: fireweed, bluebell, horsetail's cone.
    Spike,
    /// One long brown sausage on a stalk: the cattail.
    Cob,
    /// One round head on each of a few stalks: poppy, cornflower, buttercup.
    Globe,
    /// A low plant with one berry held over its leaves: cloudberry.
    Berry,
}

/// A shrub of small cubes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clump {
    /// The fewest cubes; a hash adds up to two.
    pub cubes: u8,
    /// The edge of the largest cube, in sixteenths of a block.
    pub size: u8,
    /// How tall the mound stands, as a share of the cell.
    pub height: f32,
    /// Narrower at the top than at the foot: a juniper's cone rather than a
    /// heather's cushion. Nought is a mound.
    pub taper: f32,
}

/// The shape `block` is drawn in.
///
/// **By the half of the plant, not the plant**: the stalk of a fireweed is a
/// stalk and its top is the spike; a shoot is the stalk's picture at half
/// height, whatever its top will be.
pub fn form(block: BlockId) -> Form {
    let top = is_plant_top(block);
    if is_plant_shoot(block) {
        return Form::Cross;
    }
    match block_kind(block) {
        BLOCK_FERN => Form::Fern(Fern { fronds: 6, rise: 0.75, lift: 0.0 }),
        BLOCK_BRACKEN if top => Form::Fern(Fern { fronds: 4, rise: 0.4, lift: 0.45 }),
        BLOCK_FIREWEED if top => Form::Head(Head::Spike),
        BLOCK_CATTAIL if top => Form::Head(Head::Cob),
        BLOCK_HORSETAIL => Form::Head(Head::Spike),
        BLOCK_YARROW => Form::Head(Head::Umbel),
        BLOCK_BLUEBELL => Form::Head(Head::Spike),
        BLOCK_FLOWER | BLOCK_POPPY | BLOCK_CORNFLOWER | BLOCK_BUTTERCUP => Form::Head(Head::Globe),
        BLOCK_CLOUDBERRY | BLOCK_CLOUDBERRY_BARE => Form::Head(Head::Berry),
        // **Small cubes and more of them.** The first heaps were five or six
        // cubes a third of a block across, and on the steppe a heap of grey
        // ones read as a pile of stones: what makes a shrub a shrub at this
        // size is that light shows between its parts.
        BLOCK_HEATHER => Form::Clump(Clump { cubes: 6, size: 4, height: 0.42, taper: 0.1 }),
        BLOCK_BILBERRY | BLOCK_BILBERRY_BARE => Form::Clump(Clump { cubes: 6, size: 3, height: 0.36, taper: 0.0 }),
        BLOCK_BERRY_BUSH | BLOCK_BARE_BUSH => Form::Clump(Clump { cubes: 7, size: 5, height: 0.72, taper: 0.2 }),
        BLOCK_ROSEHIP_BUSH | BLOCK_ROSEHIP_BARE => Form::Clump(Clump { cubes: 7, size: 5, height: 0.85, taper: 0.3 }),
        BLOCK_WORMWOOD => Form::Clump(Clump { cubes: 7, size: 3, height: 0.55, taper: 0.3 }),
        BLOCK_CAMELTHORN => Form::Clump(Clump { cubes: 6, size: 3, height: 0.45, taper: 0.2 }),
        BLOCK_HOP => Form::Vine,
        _ => Form::Cross,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{plant_shoot, BLOCK_NETTLE, BLOCK_TALL_GRASS, PLANT_TOP};

    #[test]
    fn a_grass_stays_a_cross_and_a_fern_does_not() {
        assert_eq!(form(BLOCK_TALL_GRASS), Form::Cross);
        assert_eq!(form(BLOCK_NETTLE), Form::Cross);
        assert!(matches!(form(BLOCK_FERN), Form::Fern(_)));
    }

    #[test]
    fn a_tall_plant_is_a_stalk_below_and_its_head_above() {
        assert_eq!(form(BLOCK_FIREWEED), Form::Cross);
        assert_eq!(form(BLOCK_FIREWEED | PLANT_TOP), Form::Head(Head::Spike));
        assert_eq!(form(BLOCK_CATTAIL | PLANT_TOP), Form::Head(Head::Cob));
        assert!(matches!(form(BLOCK_BRACKEN | PLANT_TOP), Form::Fern(_)));
        assert_eq!(form(plant_shoot(BLOCK_FIREWEED)), Form::Cross, "a shoot drew a head it has not grown");
    }

    #[test]
    fn a_bush_and_its_picked_bush_are_one_shape() {
        assert_eq!(form(BLOCK_BERRY_BUSH), form(BLOCK_BARE_BUSH));
        assert_eq!(form(BLOCK_BILBERRY), form(BLOCK_BILBERRY_BARE));
        assert_eq!(form(BLOCK_ROSEHIP_BUSH), form(BLOCK_ROSEHIP_BARE));
        assert_eq!(form(BLOCK_CLOUDBERRY), form(BLOCK_CLOUDBERRY_BARE));
    }
}
