//! Arms: the bow and what it shoots, the shield, and the club.
//!
//! ## Why a fight needed three more things in it
//!
//! Until these, every fight in the game was the same fight: close to
//! reach, swing, take what came back, swing again. The spear made the
//! reach a decision and the knife made the rhythm one (see `combat`),
//! but nothing let a player *not* be in the exchange -- nothing reached
//! further than a haft, and nothing stood between a person and a blow
//! but the armour they had already put on.
//!
//! * **The bow** is the fight you do not have to be in. It costs the
//!   thing every other weapon gives away free -- time before the blow,
//!   and arms that tire of holding it -- and it asks the question no
//!   spear does: *how far is that deer, and which way is the wind?*
//! * **The shield** is the blow you do not have to take, and it is only
//!   worth what it covers. It turns what comes at the front and nothing
//!   that comes round the side, it tires the arm that holds it up, it
//!   slows the walk, and a heavy enough blow knocks it aside. So raising
//!   it is a bet about where the next blow is coming from.
//! * **The club** is the answer to the shield: heavy, slow, blunt, and
//!   what knocks a shield arm down. Without one a raised shield has one
//!   counter (going round it), and one counter is an answer, not a
//!   decision.
//!
//! ## Why the ids are here and not in `types`
//!
//! Sixteen ids from 870, all of them in this one file, re-exported by
//! `types` as every other block is. The ids live beside the numbers that
//! make them what they are -- a bow's draw, an arrowhead's bite, a
//! shield's cover -- so a new arrowhead is one place to read and not a
//! hunt through a twelve-thousand-line table.
//!
//! ## What is here and what is not
//!
//! Here: what each thing *is* -- numbers and predicates, no state. How an
//! arrow flies is `archery`; where a blow lands on a body is `hit`; what
//! a landed blow does to a person is `injury`, and to an animal the
//! server's `animals::wounds`.

use crate::types::{block_kind, BlockId, VARIANT_MASK, VARIANT_SHIFT};

// ---- the ids: 870..=885 ----

/// **A simple bow**: a stave of wood strung with sinew. The first thing in
/// the game that kills at a distance, and the first reason to keep the
/// sinew off a carcass for something other than a handle.
pub const BLOCK_BOW: BlockId = 870;
/// **A composite bow**: wood backed with sinew and faced with bone, glued.
/// Draws harder and throws further -- and costs a bench, a bone and resin,
/// which is what "later" means in a game where later is a place.
pub const BLOCK_COMPOSITE_BOW: BlockId = 871;

// The five heads. **What an arrow is, is its head**: the shaft is a stick
// and the fletching is feathers, and neither changes what the arrow does
// when it arrives. So the ladder is here, in the heads, exactly as the
// spears' ladder is in theirs (`types::BLOCK_BONE_SPEAR`).
pub const BLOCK_FLINT_ARROWHEAD: BlockId = 872;
pub const BLOCK_BONE_ARROWHEAD: BlockId = 873;
pub const BLOCK_COPPER_ARROWHEAD: BlockId = 874;
pub const BLOCK_BRONZE_ARROWHEAD: BlockId = 875;
pub const BLOCK_IRON_ARROWHEAD: BlockId = 876;

// ...and the five arrows made from them. One picture between the five and
// one between the five heads, told apart by colour (`arrow_tint`), on the
// garments' terms: at hotbar size the difference between two arrows *is*
// the colour of three texels at the tip.
pub const BLOCK_FLINT_ARROW: BlockId = 877;
pub const BLOCK_BONE_ARROW: BlockId = 878;
pub const BLOCK_COPPER_ARROW: BlockId = 879;
pub const BLOCK_BRONZE_ARROW: BlockId = 880;
pub const BLOCK_IRON_ARROW: BlockId = 881;

/// **A wooden shield**: boards pegged across two battens. What a stone-age
/// hand can make, and it turns most of a wolf.
pub const BLOCK_WOODEN_SHIELD: BlockId = 882;
/// **A hide-covered shield**: the wooden one with rawhide shrunk over it.
/// The hide is what stops the boards splitting, which is why it lasts
/// twice as long and turns more.
pub const BLOCK_HIDE_SHIELD: BlockId = 883;
/// **A bound shield**: the hide one with a bronze rim and boss. The rim
/// is what a blow meets, and a blow that meets metal is a blow that
/// stops.
pub const BLOCK_BOUND_SHIELD: BlockId = 884;
/// **A club**: a length of branch with the knot left on the end. Slow,
/// blunt, and the one weapon that knocks a shield aside.
pub const BLOCK_CLUB: BlockId = 885;

/// Every id this file owns, for the tables that list them.
pub const ALL: [BlockId; 16] = [
    BLOCK_BOW,
    BLOCK_COMPOSITE_BOW,
    BLOCK_FLINT_ARROWHEAD,
    BLOCK_BONE_ARROWHEAD,
    BLOCK_COPPER_ARROWHEAD,
    BLOCK_BRONZE_ARROWHEAD,
    BLOCK_IRON_ARROWHEAD,
    BLOCK_FLINT_ARROW,
    BLOCK_BONE_ARROW,
    BLOCK_COPPER_ARROW,
    BLOCK_BRONZE_ARROW,
    BLOCK_IRON_ARROW,
    BLOCK_WOODEN_SHIELD,
    BLOCK_HIDE_SHIELD,
    BLOCK_BOUND_SHIELD,
    BLOCK_CLUB,
];

// ---- bows ----

/// What a bow is worth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bow {
    /// Seconds from the string at rest to full draw.
    pub draw_seconds: f32,
    /// Blocks a second an arrow leaves a full draw at.
    pub speed: f32,
    /// Stamina a second a full draw costs to *hold* -- the whole of what
    /// "holding a bow drawn is tiring" means. In the client's units
    /// (`stamina::MAX_STAMINA` is twenty-two).
    pub hold_cost: f32,
}

/// The bow this is, if it is one.
///
/// **The composite throws a third further and draws a fifth slower, and
/// costs more to hold.** It is better at the one thing a bow is for --
/// reach, and a harder arrival -- and worse at the thing a bow is bad at,
/// which is being ready. A hunter with the simple bow gets the second
/// arrow off sooner.
pub fn bow(id: BlockId) -> Option<Bow> {
    match block_kind(id) {
        BLOCK_BOW => Some(Bow { draw_seconds: 0.9, speed: 36.0, hold_cost: 1.6 }),
        BLOCK_COMPOSITE_BOW => Some(Bow { draw_seconds: 1.1, speed: 48.0, hold_cost: 2.2 }),
        _ => None,
    }
}

#[inline]
pub fn is_bow(id: BlockId) -> bool {
    bow(id).is_some()
}

/// How far a draw held this long has gone, 0..1.
///
/// Straight, and not eased: the string is a spring and a spring's pull
/// grows with how far it is drawn, so the arrow's speed grows with the
/// draw as well -- a quarter-drawn bow is a quarter of the way to the
/// arrow it could throw, and the player reads that off the gauge without
/// a curve to learn.
pub fn draw_power(bow: Bow, held_seconds: f32) -> f32 {
    if !held_seconds.is_finite() || held_seconds <= 0.0 {
        return 0.0;
    }
    (held_seconds / bow.draw_seconds.max(0.05)).clamp(0.0, 1.0)
}

/// Under this much draw, letting go drops the arrow at the feet rather
/// than throwing it: a flick of the string is not a shot, and a tap that
/// loosed a real arrow would make the bow a machine gun.
pub const LEAST_DRAW: f32 = 0.15;

/// How fast an arrow leaves this bow at this draw, in blocks a second.
///
/// Never less than three tenths of the full speed for a draw that counts:
/// even a snatched shot is a shot, and the difference between a snatched
/// one and a full one should be felt at twenty blocks, not at three.
pub fn loose_speed(bow: Bow, power: f32) -> f32 {
    let power = if power.is_finite() { power.clamp(0.0, 1.0) } else { 0.0 };
    bow.speed * (0.3 + 0.7 * power)
}

/// How long a full draw can be held before the arms give out, in seconds.
///
/// The client lets go by itself here -- a weak shot where the arrow was
/// pointing -- and the server will not take a draw longer than this and a
/// second. **Six seconds**: long enough to wait for a deer to step out
/// from behind a trunk, not long enough to stand at full draw across a
/// clearing until something walks into it.
pub const LONGEST_HOLD: f32 = 6.0;

/// After this long at full draw the aim starts to shake (`hold_sway`).
pub const STEADY_FOR: f32 = 2.0;

/// How far the aim wanders at full draw held `past_full` seconds, in
/// radians of amplitude.
///
/// **The shake is the cost, not a dice roll.** A bow held too long does
/// not throw its arrow somewhere random; the arms tremble and the point
/// moves, and the arrow goes where the point is when the fingers open.
/// So the player can see it -- the view sways -- and can choose to wait
/// for the sway to come back through the deer, which is still a
/// decision, where a hidden spread would only be a penalty.
pub fn hold_sway(past_full: f32) -> f32 {
    if !past_full.is_finite() || past_full <= STEADY_FOR {
        return 0.0;
    }
    ((past_full - STEADY_FOR) / (LONGEST_HOLD - STEADY_FOR)).clamp(0.0, 1.0) * 0.05
}

// ---- arrows ----

/// What an arrowhead is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Head {
    Flint,
    Bone,
    Copper,
    Bronze,
    Iron,
}

impl Head {
    pub const ALL: [Head; 5] = [Head::Flint, Head::Bone, Head::Copper, Head::Bronze, Head::Iron];

    /// What it takes off an animal, at the full speed of a simple bow and
    /// before the hide. See [`arrow_damage`].
    ///
    /// **About half a spear's thrust**, and the spear's own ladder
    /// underneath it (`lib::hunting_damage`): bone below flint, the metals
    /// above. A bow kills at thirty blocks what a spear kills at six, and
    /// it has to take more than one arrow to do it, or the spear is the
    /// weapon nobody carries.
    pub fn bite(self) -> f32 {
        match self {
            Head::Bone => 9.5,
            Head::Flint => 12.0,
            Head::Copper => 13.5,
            Head::Bronze => 15.0,
            Head::Iron => 17.0,
        }
    }

    /// The chance an arrow with this head breaks when it hits something
    /// hard, 0..1.
    ///
    /// **An arrow is a thing you get back**, mostly -- which is what makes
    /// walking out to the deer and pulling it out part of the shot. Flint
    /// and bone shatter; metal bends and is straightened.
    pub fn breaks(self) -> f32 {
        match self {
            Head::Bone => 0.45,
            Head::Flint => 0.35,
            Head::Copper => 0.2,
            Head::Bronze => 0.15,
            Head::Iron => 0.1,
        }
    }

    /// The arrow with this head.
    pub fn arrow(self) -> BlockId {
        match self {
            Head::Flint => BLOCK_FLINT_ARROW,
            Head::Bone => BLOCK_BONE_ARROW,
            Head::Copper => BLOCK_COPPER_ARROW,
            Head::Bronze => BLOCK_BRONZE_ARROW,
            Head::Iron => BLOCK_IRON_ARROW,
        }
    }

    /// The loose head itself.
    pub fn arrowhead(self) -> BlockId {
        match self {
            Head::Flint => BLOCK_FLINT_ARROWHEAD,
            Head::Bone => BLOCK_BONE_ARROWHEAD,
            Head::Copper => BLOCK_COPPER_ARROWHEAD,
            Head::Bronze => BLOCK_BRONZE_ARROWHEAD,
            Head::Iron => BLOCK_IRON_ARROWHEAD,
        }
    }
}

/// The head on this arrow, if it is an arrow.
pub fn arrow_head(id: BlockId) -> Option<Head> {
    match block_kind(id) {
        BLOCK_FLINT_ARROW => Some(Head::Flint),
        BLOCK_BONE_ARROW => Some(Head::Bone),
        BLOCK_COPPER_ARROW => Some(Head::Copper),
        BLOCK_BRONZE_ARROW => Some(Head::Bronze),
        BLOCK_IRON_ARROW => Some(Head::Iron),
        _ => None,
    }
}

#[inline]
pub fn is_arrow(id: BlockId) -> bool {
    arrow_head(id).is_some()
}

/// Whether this is a loose arrowhead.
#[inline]
pub fn is_arrowhead(id: BlockId) -> bool {
    Head::ALL.iter().any(|head| head.arrowhead() == block_kind(id))
}

/// The speed an arrow's bite is measured at: a simple bow's full draw.
pub const REFERENCE_SPEED: f32 = 36.0;

/// What an arrow arriving at `speed` takes off an animal, before the hide.
///
/// **In proportion to the speed**, not to its square: the square is the
/// physics of a bullet, and it would make the composite bow's arrow
/// nearly twice the simple one's -- which is a new weapon, not a better
/// bow. A third again at a third again the speed is the bow being better
/// at what it does.
pub fn arrow_damage(head: Head, speed: f32) -> f32 {
    if !speed.is_finite() || speed <= 0.0 {
        return 0.0;
    }
    head.bite() * (speed / REFERENCE_SPEED).min(1.6)
}

/// How much of an arrow a *person* takes, against what an animal does.
///
/// A quarter. **The same share the spear has against a person** in
/// `combat::person_damage` -- a flint arrow at full draw is three points,
/// two punches' worth, on a body with twenty; the head, the torso and the
/// armour move it from there. An arrow that killed a person in three
/// would make every meeting on a hill a duel won by whoever saw the other
/// first, which is the one kind of fight this game has no decision in.
pub const PERSON_SHARE: f32 = 0.25;

// ---- poison on arrows ----

/// How many hits one smearing of fly agaric lasts on an arrow.
///
/// **Three, and on the arrow itself**, in its variant field -- the spear's
/// one bit (`types::POISONED`) made a count. An arrow that is pulled out
/// of a deer and shot again still has paste on it, less by one, which is
/// what "the poison is spent over several hits" means for a thing that
/// comes back: the paste goes where the arrow went, and the arrow went
/// into something.
pub const POISON_DOSES: u8 = 3;

/// How many doses of paste are on this arrow.
#[inline]
pub fn arrow_doses(id: BlockId) -> u8 {
    if is_arrow(id) {
        ((id & VARIANT_MASK) >> VARIANT_SHIFT) as u8 & 0b011
    } else {
        0
    }
}

/// The same arrow carrying `doses` doses of paste (capped at
/// [`POISON_DOSES`]); a clean arrow at nought. Anything that is not an
/// arrow comes back unchanged.
#[inline]
pub fn with_doses(id: BlockId, doses: u8) -> BlockId {
    if !is_arrow(id) {
        return id;
    }
    block_kind(id) | ((BlockId::from(doses.min(POISON_DOSES)) << VARIANT_SHIFT) & VARIANT_MASK)
}

/// One dose spent: what an arrow that hit something alive comes back as.
#[inline]
pub fn spend_dose(id: BlockId) -> BlockId {
    with_doses(id, arrow_doses(id).saturating_sub(1))
}

/// Whether the variant field of this kind carries poison doses.
///
/// The arrows, and only them: every other id this file owns is a single
/// thing with nothing about it to remember. Read by `types::may_carry_variant`.
#[inline]
pub fn carries_doses(kind: BlockId) -> bool {
    is_arrow(kind)
}

/// Whether this variant of an arrow is one the game can make: nought to
/// three doses, and never the fourth bit pattern of the field.
#[inline]
pub fn is_known_arrow(id: BlockId) -> bool {
    is_arrow(id) && (id & VARIANT_MASK) >> VARIANT_SHIFT <= BlockId::from(POISON_DOSES)
}

/// What colour to draw an arrow's (or an arrowhead's) icon.
///
/// Five share one picture, and the difference is the head -- the same
/// multiply the spears use (`types::spear_tint`), and `None` for flint,
/// which is what the picture was drawn as.
pub fn arrow_tint(id: BlockId) -> Option<[f32; 3]> {
    let head = arrow_head(id).or_else(|| Head::ALL.into_iter().find(|h| h.arrowhead() == block_kind(id)))?;
    match head {
        Head::Flint => None,
        Head::Bone => Some([0.95, 0.90, 0.78]),
        Head::Copper => Some([0.92, 0.60, 0.40]),
        Head::Bronze => Some([0.90, 0.72, 0.38]),
        Head::Iron => Some([0.72, 0.76, 0.82]),
    }
}

// ---- shields ----

/// What a shield is worth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shield {
    /// The share of a blow from the front it turns, 0..1.
    pub stops: f32,
    /// A blow this heavy (before the shield) knocks the shield arm aside:
    /// the shield comes down for [`KNOCKED_SECONDS`] and cannot be raised.
    pub holds: f32,
    /// Stamina a second it costs to hold up.
    pub raise_cost: f32,
    /// Stamina a blow taken on it costs -- the arm absorbing it.
    pub block_cost: f32,
    /// What the walk is multiplied by while it is up.
    pub slows: f32,
}

/// The shield this is, if it is one.
///
/// **Better shields turn more, hold heavier blows, cost more to hold and
/// slow the walk more.** That last pair is the price the bound shield
/// pays for the first pair, and it is what keeps the wooden one worth
/// carrying after bronze: a light shield is up sooner and longer.
pub fn shield(id: BlockId) -> Option<Shield> {
    match block_kind(id) {
        BLOCK_WOODEN_SHIELD => Some(Shield { stops: 0.65, holds: 4.0, raise_cost: 0.5, block_cost: 1.5, slows: 0.72 }),
        BLOCK_HIDE_SHIELD => Some(Shield { stops: 0.78, holds: 5.5, raise_cost: 0.6, block_cost: 1.3, slows: 0.68 }),
        BLOCK_BOUND_SHIELD => Some(Shield { stops: 0.9, holds: 7.5, raise_cost: 0.8, block_cost: 1.1, slows: 0.62 }),
        _ => None,
    }
}

#[inline]
pub fn is_shield(id: BlockId) -> bool {
    shield(id).is_some()
}

/// The three shields, in the order the wire counts them (`protocol::Arms`).
pub const SHIELDS: [BlockId; 3] = [BLOCK_WOODEN_SHIELD, BLOCK_HIDE_SHIELD, BLOCK_BOUND_SHIELD];

/// Where a shield is in [`SHIELDS`].
pub fn shield_index(id: BlockId) -> Option<u8> {
    SHIELDS.iter().position(|&s| s == block_kind(id)).map(|i| i as u8)
}

/// How long a shield arm that has been knocked aside stays down, in
/// seconds.
///
/// Long enough for the blow after the one that knocked it to land --
/// which is the whole of what a club is for -- and short enough that a
/// player who steps back can have it up again before a second club
/// arrives.
pub const KNOCKED_SECONDS: f32 = 1.6;

/// How far round the front a raised shield covers, as the cosine of the
/// half-angle: sixty degrees either side of where the player faces.
///
/// **A hundred and twenty degrees, and not a hemisphere.** A shield held
/// up in front of a person is a board in front of a person; a blow from
/// the side comes round the edge of it. The number is what makes a wolf
/// working round to your flank (`animals`) a real threat and a pack of
/// two worse than one wolf twice.
pub const GUARD_ARC_COS: f32 = 0.5;

// ---- the club ----

#[inline]
pub fn is_club(id: BlockId) -> bool {
    block_kind(id) == BLOCK_CLUB
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_id_this_file_owns_is_in_the_combat_range_and_under_the_index() {
        for id in ALL {
            assert!((870..=899).contains(&id), "{id} is outside the range the combat work was given");
            assert!(usize::from(id) < 1024, "{id} is past the block index");
        }
        let mut sorted = ALL.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), ALL.len(), "two arms share an id");
    }

    #[test]
    fn the_composite_bow_throws_further_and_is_slower_to_draw_and_to_hold() {
        let (simple, composite) = (bow(BLOCK_BOW).unwrap(), bow(BLOCK_COMPOSITE_BOW).unwrap());
        assert!(composite.speed > simple.speed);
        assert!(composite.draw_seconds > simple.draw_seconds);
        assert!(composite.hold_cost > simple.hold_cost);
    }

    #[test]
    fn a_longer_draw_throws_harder_up_to_the_full_draw_and_no_further() {
        let bow = bow(BLOCK_BOW).unwrap();
        let quick = loose_speed(bow, draw_power(bow, 0.2));
        let full = loose_speed(bow, draw_power(bow, bow.draw_seconds));
        let held = loose_speed(bow, draw_power(bow, 5.0));
        assert!(quick < full, "a snatched shot is as fast as a full one");
        assert_eq!(full, held, "holding past full draw threw harder");
        assert_eq!(full, bow.speed);
    }

    #[test]
    fn the_aim_is_steady_at_first_and_shakes_when_the_draw_is_held_too_long() {
        assert_eq!(hold_sway(1.0), 0.0);
        assert_eq!(hold_sway(STEADY_FOR), 0.0);
        assert!(hold_sway(STEADY_FOR + 1.0) > 0.0);
        assert!(hold_sway(LONGEST_HOLD) > hold_sway(STEADY_FOR + 1.0));
    }

    #[test]
    fn a_better_head_bites_deeper_and_breaks_less() {
        let order = [Head::Bone, Head::Flint, Head::Copper, Head::Bronze, Head::Iron];
        for pair in order.windows(2) {
            assert!(pair[1].bite() > pair[0].bite(), "{:?} bites no deeper than {:?}", pair[1], pair[0]);
            assert!(pair[1].breaks() < pair[0].breaks(), "{:?} breaks as often as {:?}", pair[1], pair[0]);
        }
    }

    #[test]
    fn poison_on_an_arrow_is_three_doses_spent_one_a_hit() {
        let clean = BLOCK_FLINT_ARROW;
        let smeared = with_doses(clean, POISON_DOSES);
        assert_eq!(arrow_doses(clean), 0);
        assert_eq!(arrow_doses(smeared), 3);
        assert_eq!(block_kind(smeared), clean, "the paste changed what the arrow is");
        let once = spend_dose(smeared);
        let twice = spend_dose(once);
        let thrice = spend_dose(twice);
        assert_eq!((arrow_doses(once), arrow_doses(twice), arrow_doses(thrice)), (2, 1, 0));
        assert_eq!(thrice, clean, "a spent arrow is not a clean arrow");
        assert_eq!(spend_dose(clean), clean);
        assert!(is_known_arrow(smeared) && is_known_arrow(clean));
        assert!(!is_known_arrow(clean | (0b100 << VARIANT_SHIFT)));
        assert_eq!(with_doses(BLOCK_BOW, 3), BLOCK_BOW, "a bow took paste");
    }

    #[test]
    fn a_better_shield_turns_more_and_costs_more_to_carry() {
        let [wood, hide, bound] =
            [BLOCK_WOODEN_SHIELD, BLOCK_HIDE_SHIELD, BLOCK_BOUND_SHIELD].map(|id| shield(id).unwrap());
        assert!(wood.stops < hide.stops && hide.stops < bound.stops);
        assert!(wood.holds < hide.holds && hide.holds < bound.holds);
        assert!(wood.slows > hide.slows && hide.slows > bound.slows, "the heavier shield is not the slower one");
        for s in [wood, hide, bound] {
            assert!(s.stops < 1.0, "a shield that turns everything ends every fight");
        }
    }
}
