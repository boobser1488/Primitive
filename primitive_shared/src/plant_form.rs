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
//! ## The three shapes
//!
//! * [`Form::Cross`] -- the X, for every plant but two: grasses, flowers,
//!   shrubs, the tall plants' stalks and heads.
//! * [`Form::Fern`] -- fronds rising out of the middle and arching over,
//!   each one strip bent twice along its rachis and wearing the frond
//!   picture, the pinnae drawn in it (`plant_model::fern`).
//! * [`Form::Vine`] -- strands hanging down the cell, joined to the cell above
//!   and below so a bine is one rope from the bough it hangs from.
//!
//! ## Fewer shapes, on purpose
//!
//! "Сделай меньше 3д моделей для растений." For one night there were two more:
//! flowers as boxes on stalks over their leaves (a yarrow's plate, a
//! fireweed's spike, a cattail's cob, a poppy's head) and shrubs as heaps of
//! small cubes in their foliage (heather, bilberry, the bushes, wormwood,
//! camelthorn). Both went back to the cross, because the cross was not wrong
//! for them: a flower's picture already *is* its head on its stalk, drawn by
//! hand at the size it is seen, and a shrub is mostly air and twigs, which is
//! what a picture with holes in it says. The boxes said less -- a head of
//! three one-colour cubes, a bush that read as a dark crate from a step off --
//! and cost ten to forty times the triangles.
//!
//! **What stays is what a cross cannot draw.** A fern is fronds lying out
//! from a crown, nearly flat, and a picture standing on edge shows a fern
//! from the side only -- from above, where a fern is seen from, it is two
//! lines. A bine is a rope through several cells, and a cross per cell is a
//! stack of X's with a seam at every floor.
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
//!   for shapes that are a few rules with a few numbers each.
//! * **Every plant a box shape.** A grass blade is a thin thing, and a box
//!   a sixteenth across is a matchstick; the cross is the right picture for
//!   what is mostly air.

use crate::types::{block_kind, is_plant_shoot, is_plant_top, BlockId, BLOCK_BRACKEN, BLOCK_FERN, BLOCK_HOP};

/// The shape a plant is drawn in. See the module note.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Form {
    Cross,
    Fern(Fern),
    Vine,
}

/// How a fern's fronds stand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fern {
    /// The fewest fronds a crown has; a hash adds up to two.
    pub fronds: u8,
    /// How high the arch of the most upright frond rises over where it
    /// leaves, as a share of the plant's height above that; a frond lying
    /// wider stands lower.
    pub rise: f32,
    /// How far out a frond's arch leans before it bends over, as a share of
    /// its length, for the most upright frond: near nought leaves the crown
    /// straight up, as a fern's young fronds do; a half leaves it at a slant,
    /// as a bracken's held-out frond does.
    pub climb: f32,
    /// How far down the tip comes, as a share of the arch's height: the
    /// photograph's frond hangs its tip below the top of its curve.
    pub tip: f32,
    /// How high up the plant the fronds leave, as a share of its height: a
    /// bracken's are held up on its own stalk, which is drawn up to them,
    /// and open almost flat.
    pub lift: f32,
}

/// The shape `block` is drawn in.
///
/// **By the half of the plant, not the plant**: the stalk of a bracken is a
/// stalk and its top is the fronds; a shoot is the stalk's picture at half
/// height, whatever its top will be.
pub fn form(block: BlockId) -> Form {
    let top = is_plant_top(block);
    if is_plant_shoot(block) {
        return Form::Cross;
    }
    match block_kind(block) {
        BLOCK_FERN => Form::Fern(Fern { fronds: 4, rise: 0.48, climb: 0.35, tip: 0.55, lift: 0.0 }),
        BLOCK_BRACKEN if top => Form::Fern(Fern { fronds: 4, rise: 0.4, climb: 0.45, tip: 0.55, lift: 0.35 }),
        BLOCK_HOP => Form::Vine,
        _ => Form::Cross,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{
        plant_shoot, BLOCK_BERRY_BUSH, BLOCK_FIREWEED, BLOCK_HEATHER, BLOCK_NETTLE, BLOCK_POPPY, BLOCK_TALL_GRASS,
        BLOCK_YARROW, PLANT_TOP,
    };

    #[test]
    fn a_grass_a_flower_and_a_shrub_stay_a_cross_and_a_fern_does_not() {
        // "Сделай меньше 3д моделей": the flowers on stalks and the shrubs
        // of cubes went back to the cross. A form handed to one of them
        // again is a heap of boxes back in every meadow.
        for plant in [BLOCK_TALL_GRASS, BLOCK_NETTLE, BLOCK_POPPY, BLOCK_YARROW, BLOCK_HEATHER, BLOCK_BERRY_BUSH] {
            assert_eq!(form(plant), Form::Cross, "{} is drawn as a model", crate::types::block_name(plant));
        }
        assert_eq!(form(BLOCK_FIREWEED | PLANT_TOP), Form::Cross);
        assert!(matches!(form(BLOCK_FERN), Form::Fern(_)));
        assert_eq!(form(BLOCK_HOP), Form::Vine);
    }

    #[test]
    fn a_tall_plant_is_a_stalk_below_and_its_fronds_above() {
        assert_eq!(form(BLOCK_BRACKEN), Form::Cross);
        assert!(matches!(form(BLOCK_BRACKEN | PLANT_TOP), Form::Fern(_)));
        assert_eq!(form(plant_shoot(BLOCK_BRACKEN)), Form::Cross, "a shoot drew fronds it has not grown");
    }
}
