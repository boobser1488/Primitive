//! What a person is wearing, and what it does for them.
//!
//! ## One table, four slots
//!
//! Clothing and armour are not two systems here. They are one set of
//! four slots -- head, chest, legs, feet -- and one row per garment
//! saying what filling a slot with it is worth. A leather tunic and a
//! bronze cuirass differ in the numbers on their rows and in nothing
//! else, which is the whole reason armour is not "clothing plus a damage
//! bonus": a cuirass keeps the rain off exactly as a tunic does, and a
//! tunic turns a boar's tusk exactly as a cuirass does, only worse.
//!
//! That matters for more than tidiness. Every one of the four numbers on
//! a row is read by a *different* system -- protection by combat,
//! insulation by the body's heat balance, weight by the load rules that
//! already decide what a fall costs, bulk by movement -- and a design
//! with two parallel tables would mean each of those four systems asking
//! two questions and adding the answers up. Here they ask
//! [`Worn::total`] once.
//!
//! ## What is deliberately *not* here
//!
//! - **Where the garments are stored.** That is
//!   [`crate::inventory::Equipment`], because it is a container and the
//!   container rules -- swapping, weight, wear -- belong with the other
//!   container.
//! - **How hot the player is.** That is [`crate::body`], which reads
//!   insulation off here and knows nothing about leather.
//! - **How much of a blow lands.** Combat asks [`Worn::absorbed`] and
//!   does the subtraction itself.
//!
//! ## Why the numbers are shaped the way they are
//!
//! Armour is not a flat percentage off the top, because a flat
//! percentage makes the last piece of a set worth exactly as much as the
//! first and turns "do I wear the heavy one" into arithmetic with one
//! answer. Instead:
//!
//! - **Protection is per slot and is subtracted, not scaled.** A helmet
//!   stops a fixed amount of a blow that lands on a head. A blow is
//!   distributed over the slots by `HIT_SHARE`, so a full set stops more
//!   than any one piece and a bare-legged player in a cuirass is exactly
//!   as vulnerable as the fraction of hits that go low.
//! - **Insulation adds up, and the coverage is the point.** Three
//!   quarters of the heat a person loses goes through the trunk and
//!   head, so a cap and a tunic are most of staying warm and boots are a
//!   detail -- until the ground is snow.
//! - **Weight goes through the load system that already exists**, so
//!   plate makes a fall worse for the same reason a full pack does.
//! - **Bulk is the cost that has nothing to do with weight.** Plate does
//!   not merely weigh a lot; it is stiff. Bulk slows you down whether or
//!   not you are carrying anything else, which is what makes a full iron
//!   set a decision rather than an upgrade.

use crate::types::BlockId;

/// Where on a body a garment goes.
///
/// Four for clothing, and every slot has to be worth filling separately: a
/// "belt" slot that only ever holds one item is a slot that is either
/// always full or always empty, and neither is a choice. **The hands and
/// the shoulders came later and earned it**: mittens are warmth paid for in
/// work (`MITTEN_WORK`), and the shoulders hold three cloaks that each
/// answer the weather differently -- over a cuirass, which is what made
/// them a place and not a row on the chest. The first four have two layers
/// each (`Layer`, `LAYERED`).
///
/// **[`Slot::Back`] is the exception that proves the rule.** It holds
/// one thing -- a rucksack -- and it is still a choice, because what it
/// buys is ten squares of pack and what it costs is its own weight, the
/// squares it needs to be carried in before it goes on, and everything
/// in it when you die. It is in this enum rather than in a system of its
/// own for the reason the doc comment at the top of this file gives
/// about armour and clothing: it is a thing you put on a body part, it
/// is stored in [`crate::inventory::Equipment`] beside the others, it
/// goes on and comes off with the same two gestures, it rides the same
/// `Outfit` to every other player, and a parallel one-slot container
/// would have duplicated all four of those.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Slot {
    Head = 0,
    Chest = 1,
    Legs = 2,
    Feet = 3,
    /// What is slung over the shoulders: the rucksack. It stops no blow,
    /// keeps no heat in and sheds no rain, so a "full set" never counts it.
    Back = 4,
    /// Mittens. One layer: nobody wears a glove under a mitten here, and
    /// there is no gauntlet to wear over one.
    Hands = 5,
    /// **A cloak or a cape, over whatever the body has on** -- a cuirass
    /// included. A place of its own and not the body's outer layer,
    /// because a cloak over mail is what anybody with both wore: the
    /// cuirass turns the blow and the cloak keeps the rain and the cold
    /// off the metal. On the outer layer the two would have been one
    /// choice, and "armour or warmth" in the north would have been a
    /// rule rather than a decision about what to carry. It warms and
    /// sheds rain for the trunk (`Slot::place`), not for a part of its
    /// own, and stops nothing.
    Shoulders = 6,
}

/// How many places there are. Anything indexing what is worn by place
/// uses this; what indexes a whole worn set, both layers, uses
/// [`POSITIONS`].
pub const SLOTS: usize = 7;

/// How many places have a second layer -- clothing under the outer one:
/// the first four, head to feet. The back, the hands and the shoulders
/// hold one thing each.
pub const LAYERED: usize = 4;

/// **Where a worn thing sits, as one number**: the seven places' outer
/// (or only) layer at their own index, and the four layered places'
/// clothing after them (`SLOTS + slot`). One list rather than two, so a
/// save written when there was one layer is the same list shorter, and
/// `Equipment::sanitize` grows it and moves what was worn into place.
pub const POSITIONS: usize = SLOTS + LAYERED;

/// Every slot, in the order they are drawn and indexed -- head down, the
/// back, and the two added after it (their numbers are their place in
/// the save, so they could not go in the middle).
pub const ALL_SLOTS: [Slot; SLOTS] =
    [Slot::Head, Slot::Chest, Slot::Legs, Slot::Feet, Slot::Back, Slot::Hands, Slot::Shoulders];

/// The position a slot's layer is kept at; the outer layer for a place
/// that has only one.
#[inline]
pub fn position(slot: Slot, layer: Layer) -> usize {
    match layer {
        Layer::Under if slot.index() < LAYERED => SLOTS + slot.index(),
        _ => slot.index(),
    }
}

/// The slot and the layer a position holds, if it is one.
#[inline]
pub fn at_position(position: usize) -> Option<(Slot, Layer)> {
    if position < SLOTS {
        Slot::from_index(position).map(|slot| (slot, Layer::Over))
    } else if position < POSITIONS {
        Slot::from_index(position - SLOTS).map(|slot| (slot, Layer::Under))
    } else {
        None
    }
}

/// Where a wearable block goes: its slot and its layer, as a position.
#[inline]
pub fn position_of(block: BlockId) -> Option<usize> {
    slot_of(block).map(|slot| position(slot, layer_of(block)))
}

impl Slot {
    #[inline]
    pub fn index(self) -> usize {
        self as usize
    }

    /// The slot at an index, if there is one.
    ///
    /// Fallible because the index comes off a socket: a client naming
    /// slot 9 is a client to ignore, not to panic on.
    pub fn from_index(index: usize) -> Option<Slot> {
        ALL_SLOTS.get(index).copied()
    }

    /// What it is called. Not translated -- like block names, this is an
    /// identifier the protocol and the save format use.
    pub fn name(self) -> &'static str {
        match self {
            Slot::Head => "head",
            Slot::Chest => "chest",
            Slot::Legs => "legs",
            Slot::Feet => "feet",
            Slot::Back => "back",
            Slot::Hands => "hands",
            Slot::Shoulders => "shoulders",
        }
    }

    /// The part of the body whose warmth and rain this slot counts
    /// toward: its own, except a cloak's, which is the trunk's -- a cloak
    /// is a third layer over the chest, for the heat and the weather.
    #[inline]
    pub fn place(self) -> Slot {
        match self {
            Slot::Shoulders => Slot::Chest,
            other => other,
        }
    }

    /// What share of an incoming blow this slot takes.
    ///
    /// A body, roughly: the trunk is most of what there is to hit, the
    /// legs are next, and a head is a small target that is worth
    /// covering because of what is behind it rather than because of how
    /// often it is struck.
    ///
    /// The four sum to one, which is checked below. That is what makes
    /// [`Worn::absorbed`] an expected value rather than a number pulled
    /// out of the air: a full set of one material stops exactly that
    /// material's protection, and a partial set stops the share it
    /// actually covers.
    pub fn hit_share(self) -> f32 {
        match self {
            Slot::Head => 0.15,
            Slot::Chest => 0.45,
            Slot::Legs => 0.28,
            Slot::Feet => 0.12,
            // A rucksack is not armour and must not become armour by
            // accident. Zero rather than absent so the four shares still
            // sum to one -- see the test below, which is what makes
            // `Worn::absorbed` an expected value.
            Slot::Back => 0.0,
            // A blow on a hand is a blow on the arm (`covering`), and a
            // mitten turns nothing; a cloak is cloth over whatever turns
            // the blow, and is not armour by accident either.
            Slot::Hands | Slot::Shoulders => 0.0,
        }
    }

    /// What share of the body's heat loss goes through this slot.
    ///
    /// Also sums to one, and for the same reason: a fully clothed player
    /// gets the whole of their garments' insulation and a half-dressed
    /// one gets the half they are wearing. The distribution is not the
    /// same as `hit_share` -- a head loses far more heat than it takes
    /// blows, which is why a hat is the first thing anybody sensible
    /// puts on and the last thing a game usually models.
    pub fn heat_share(self) -> f32 {
        // **Hands are seven parts in a hundred**, taken from the four that
        // were there before the mittens: a bare hand in the cold is a real
        // leak -- a lot of skin and no fat -- and still a small one beside
        // a bare head, which is why a cap is the first thing to make and
        // mittens a late one.
        match self {
            Slot::Head => 0.23,
            Slot::Chest => 0.38,
            Slot::Legs => 0.20,
            Slot::Feet => 0.12,
            Slot::Hands => 0.07,
            // The trunk's, through `place`: a cloak warms the chest it
            // hangs over, and a share of its own would count the trunk
            // twice and break the sum below.
            Slot::Shoulders => 0.0,
            // Zero for `hit_share`'s reason. A pack on your back does
            // keep a little wind off, and saying so here would make a
            // rucksack a warm coat you can also put things in -- one
            // item that is the answer to two questions, which is the
            // shape of feature this game refuses.
            Slot::Back => 0.0,
        }
    }
}

/// What one garment is worth.
///
/// Every field is *per garment*, before its slot's share is applied. So
/// a row reads as "what this would be worth if a person were made
/// entirely of this slot", which is the only reading under which two
/// rows can be compared at a glance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Garment {
    pub slot: Slot,
    /// Under or over, in its slot. Filled from [`layer_of`], so the table
    /// below says each garment's numbers and that function says where it
    /// sits, and neither can be forgotten when a row is added.
    pub layer: Layer,
    /// Points of damage this stops, before the slot's share.
    ///
    /// Subtracted rather than scaled -- see the module note. Against the
    /// four-point punch a player throws, a full leather set turns a
    /// third of it and a full iron set nearly all of it, which is what
    /// armour is for and why nobody in history wore it for fun.
    pub protection: f32,
    /// How much warmth it holds in, in the same units
    /// [`crate::body`] measures the world's cold in: degrees of ambient
    /// chill this garment offsets, before the slot's share.
    ///
    /// Metal is *worse* than leather here and that is not a balance
    /// decision, it is what metal is: it conducts, it has no loft, and a
    /// steel cuirass over a bare chest in the cold is a refrigerator.
    /// The consequence in play is the interesting part -- the best
    /// armour is the worst clothing, so the far north is somewhere you
    /// go dressed rather than armed.
    pub insulation: f32,
    /// How much of the rain it keeps off, 0..1.
    ///
    /// Wet clothing stops insulating (see [`crate::body`]), so this is
    /// what decides whether a shower is an inconvenience or an
    /// emergency. Leather sheds; metal sheds completely and then holds
    /// the cold against you, which the insulation figure already says.
    pub shed_rain: f32,
    /// How much it gets in the way, 0..1, independent of its weight.
    ///
    /// Summed over the worn set and turned into a speed multiplier by
    /// [`Worn::mobility`]. This is the cost that a pack does not have:
    /// you can put a pack down.
    pub bulk: f32,
    /// Degrees of hot air it keeps off the skin, before the slot's share:
    /// shade, and a way for sweat to go. Zero for everything but loose
    /// cloth. See [`crate::body::felt_ambient_shaded`] for what it does and
    /// why it is not insulation run backwards.
    pub shade: f32,
}

/// What a block is when worn, if it is anything.
///
/// `None` for every block that is not a garment, which is nearly all of
/// them -- so this doubles as "may this go in an equipment slot", and
/// the server asks exactly that before accepting a client's request to
/// put something on.
pub fn garment(block: BlockId) -> Option<Garment> {
    use crate::types::*;
    let layer = layer_of(block);
    let g = |slot, protection, insulation, shed_rain, bulk| {
        Some(Garment {
            slot,
            layer,
            protection,
            insulation,
            shed_rain,
            bulk,
            shade: 0.0,
        })
    };
    // A garment that stops nothing and gets in nobody's way, and keeps
    // the sun off. A second constructor rather than a sixth argument on
    // every row, because the zeros would be most of every row.
    let loose = |slot, insulation, shed_rain, shade| {
        Some(Garment {
            slot,
            layer,
            protection: 0.0,
            insulation,
            shed_rain,
            bulk: 0.0,
            shade,
        })
    };
    match crate::types::block_kind(block) {
        // ---- leather ----
        //
        // The first thing anybody makes, and it is *clothing*: it stops
        // a little, it keeps a lot of heat in, it sheds a shower, and it
        // weighs nothing worth mentioning. A player in full leather is
        // not armoured, they are dressed -- which is what the far north
        // asks of them and what a boar does not care about.
        BLOCK_LEATHER_CAP => g(Slot::Head, 1.0, 7.0, 0.55, 0.00),
        BLOCK_LEATHER_TUNIC => g(Slot::Chest, 1.6, 9.0, 0.60, 0.01),
        BLOCK_LEATHER_LEGGINGS => g(Slot::Legs, 1.2, 8.0, 0.55, 0.01),
        BLOCK_LEATHER_BOOTS => g(Slot::Feet, 1.0, 6.0, 0.70, 0.00),

        // ---- wool ----
        //
        // **The warmest clothing there is, and the worst in the rain.**
        //
        // Leather is the compromise: warm enough, sheds a shower, turns
        // a little. Wool is the extreme at both ends. A full set holds
        // in about half again what leather does -- which is the
        // difference between the tundra being survivable and not -- and
        // stops nothing at all, because a jumper is not armour and
        // pretending otherwise would make leather pointless.
        //
        // `shed_rain` is the number that matters and it is deliberately
        // terrible. Wet clothing stops insulating (see `crate::body`),
        // so a player crossing the north in wool is warm right up until
        // the weather turns and then is in more trouble than if they
        // had worn leather. That is the decision the material exists to
        // create: the best coat in the game is the one you cannot wear
        // in the rain, and what a player does about that -- a leather
        // cap over the top, a fire, a roof, waiting -- is a plan rather
        // than a stat.
        //
        // No bulk worth counting. It is cloth.
        BLOCK_WOOL_CAP => g(Slot::Head, 0.0, 11.0, 0.10, 0.00),
        BLOCK_WOOL_TUNIC => g(Slot::Chest, 0.0, 14.0, 0.10, 0.01),
        BLOCK_WOOL_LEGGINGS => g(Slot::Legs, 0.0, 12.0, 0.10, 0.01),
        BLOCK_WOOL_BOOTS => g(Slot::Feet, 0.0, 9.0, 0.05, 0.00),

        // ---- cloth ----
        //
        // **The coolest thing to wear, and the only garment that is better
        // than nothing in the heat.** Every other row here holds warmth in,
        // and holding warmth in is exactly wrong in a savanna at noon (see
        // `body::HEAT_TRAP_SCALE`). The answer to hot country used to be to
        // take everything off, which is not a decision, it is undressing.
        // Cloth keeps the sun off (`shade`) and holds in next to nothing, so
        // in hot air a full set is a few degrees *cooler* than bare skin
        // while wool is a couple hotter.
        //
        // What it costs is everything else. No protection -- it is a shirt.
        // A third of leather's warmth, so a player in cloth on a northern
        // night is barely dressed. It sheds little rain. The choice a player
        // carries south is cloth for the day and something warmer in the
        // pack for the night, which is how deserts have always been crossed.
        //
        // **Only cloth casts shade.** A leather cap keeps sun off a head as
        // well, and was considered; but a hide does not breathe, and what it
        // keeps off it keeps in under it. Giving every hat shade would make
        // every set a desert set and the choice would be gone.
        //
        // The shade is heaviest on the head, because a hat is the oldest
        // answer to the sun there is, and lightest on the feet.
        BLOCK_CLOTH_CAP => loose(Slot::Head, 2.0, 0.15, 7.0),
        BLOCK_CLOTH_TUNIC => loose(Slot::Chest, 3.0, 0.20, 5.0),
        BLOCK_CLOTH_TROUSERS => loose(Slot::Legs, 3.0, 0.15, 4.0),
        BLOCK_CLOTH_WRAPS => loose(Slot::Feet, 2.0, 0.10, 2.0),

        // ---- fur ----
        //
        // **The skin with the hair still on, and the first coat anybody
        // owns.** Warmer than leather and nearly as warm as wool,
        // because that is what fur is; it sheds rain better than wool
        // and worse than a tanned hide, because the hair carries water
        // off and the skin under it was never worked. It stops about
        // what leather stops -- a hide is a hide.
        //
        // What it costs is the interesting half, and both costs are
        // real. The **bulk** is four times the leather tunic's: a raw
        // pelt over the shoulders is stiff, and a player in fur walks
        // slower than one in a shirt. The **weight** (in `blocks`) is
        // the other, and it is the one the north will not forgive --
        // untanned skin is heavy, and heavy is what sinks a swimmer now
        // (see `load::buoyancy`). Wearing a bear across a river is a
        // decision with a wrong answer in it.
        //
        // So the ladder has a rung it was missing. Fur is the coat you
        // have on the third night, leather is the coat you make when
        // there is a tannery, and wool is the coat you cross the tundra
        // in -- and each is better than the next at exactly one thing.
        BLOCK_FUR_HOOD => g(Slot::Head, 1.0, 10.0, 0.45, 0.03),
        // On the shoulders now, over whatever the chest has on, and so no
        // longer armour: it stopped a point and a half when it was the
        // only thing on the chest, and over a cuirass that would be a fur
        // cuirass. Warmth, rain and the stiffness are what it is for.
        BLOCK_FUR_CLOAK => g(Slot::Shoulders, 0.0, 13.0, 0.50, 0.04),

        // ---- cloaks and capes, over everything ----
        //
        // **The grass cape is the first thing that keeps the rain off**,
        // and it is what the man in the Ötztal ice had on: grass bound to a
        // cord at the neck, the thatch of a roof worn on a back. It sheds
        // three quarters of a shower -- more than any hide but the tarred
        // one -- and holds in next to nothing, so the first wet night is a
        // choice between it and the fur and not something only a tannery
        // answers. Made of hay and cord, which a player has on the second
        // day.
        //
        // **The wool cloak is the warmest single thing** and the worst in
        // the rain, wool's whole argument on the shoulders: over a tunic it
        // is the north's coat, and in a shower it is a wet blanket. Over a
        // grass cape it cannot go -- one cloak at a time -- so the
        // shoulders are a choice between dry and warm, the same choice the
        // chest's two layers already ask and one the player can make with
        // a pack: carry the other.
        BLOCK_GRASS_CAPE => g(Slot::Shoulders, 0.0, 4.0, 0.75, 0.02),
        BLOCK_WOOL_CLOAK => g(Slot::Shoulders, 0.0, 12.0, 0.15, 0.02),

        // ---- leather shoes ----
        //
        // Hide gathered round the foot with a thong, the shoe people wore
        // for most of history: less than a boot in every number and made
        // of raw hide, before there is a tannery. Over wraps, like any
        // shoe; snow and rain get in at the top.
        BLOCK_LEATHER_SHOES => g(Slot::Feet, 0.5, 4.0, 0.40, 0.00),

        // ---- the quilted jacket ----
        //
        // **What makes the layer under armour worth thinking about.**
        // Cloth quilted thick over wool: it turns a blow by itself about
        // as well as a hide tunic, and under a cuirass it is the padding
        // that is the difference between a blow stopped and a blow stopped
        // on a rib. Warm, so in the south under bronze it is the wrong
        // thing to have on -- the shirt is cooler and turns nothing.
        BLOCK_QUILTED_JACKET => g(Slot::Chest, 2.5, 8.0, 0.20, 0.02),

        // ---- mittens ----
        //
        // Fur, hair inward, one pouch for the fingers. Warm -- the only
        // thing that covers the hands -- and what they cost is the hands:
        // see [`MITTEN_WORK`].
        BLOCK_FUR_MITTENS => g(Slot::Hands, 0.0, 14.0, 0.40, 0.00),

        // ---- bronze ----
        //
        // Real protection and the first of the two costs that come with
        // it: it is heavy, it is stiff, and it is a poorer coat than the
        // leather it replaced.
        BLOCK_BRONZE_HELM => g(Slot::Head, 3.4, 2.0, 0.95, 0.04),
        BLOCK_BRONZE_CUIRASS => g(Slot::Chest, 5.0, 2.5, 1.00, 0.09),
        BLOCK_BRONZE_GREAVES => g(Slot::Legs, 4.0, 2.0, 0.95, 0.07),
        BLOCK_BRONZE_BOOTS => g(Slot::Feet, 3.0, 1.5, 0.95, 0.04),

        // ---- iron ----
        //
        // The end of the ladder, and the most expensive thing in the
        // game to walk around in. A full set turns nearly everything and
        // costs about a fifth of your speed, most of your warmth, and
        // enough weight to make a survivable fall lethal.
        BLOCK_IRON_HELM => g(Slot::Head, 4.6, 1.5, 0.95, 0.05),
        BLOCK_IRON_CUIRASS => g(Slot::Chest, 6.8, 2.0, 1.00, 0.11),
        BLOCK_IRON_GREAVES => g(Slot::Legs, 5.4, 1.5, 0.95, 0.08),
        BLOCK_IRON_BOOTS => g(Slot::Feet, 4.2, 1.0, 0.95, 0.05),

        // ---- tar ----
        //
        // **A leather tunic that sheds rain as a cuirass does, and stinks.**
        // Worked with birch tar, the hide takes no water: nearly the metal's
        // `shed_rain`, so the pack under it stays dry through a downpour
        // (`wet::PACK_SOAKS_AT`) and the coat keeps its warmth when wool
        // would have lost it. A little less warm than the plain tunic,
        // because tar stiffens a hide and a stiff hide holds less air.
        //
        // What it costs is the nose of everything in the wood: see [`reek`].
        // The coat that keeps a traveller dry is the coat a deer smells from
        // across a valley, so the tarred coat is for the crossing and the
        // plain one is for the hunt -- and a player carries both, or chooses.
        BLOCK_TARRED_TUNIC => g(Slot::Chest, 1.6, 8.0, 0.97, 0.02),

        // ---- snowshoes ----
        //
        // **Fast on snow and clumsy everywhere else.** The whole of what a
        // snowshoe does is the drift it keeps a foot on top of
        // (`types::surface_drag_shod`), and that is not a number in this
        // table: it is the snow's drag lifted, in the physics. What is here is
        // the price. Bulk, because a frame a yard long on each foot is a
        // thing you walk round -- a tenth off every step on bare ground,
        // "mal de raquette" -- and next to no warmth, because a lattice of
        // cord is not a boot. So the feet are the one slot where a player in
        // the north chooses between warm and fast, and the snow decides which
        // was right.
        BLOCK_SNOWSHOES => g(Slot::Feet, 0.0, 1.0, 0.05, 0.10),

        _ => None,
    }
}

/// How far this garment carries its wearer's smell, as a multiplier on an
/// animal's nose (the server's `scent_carry`); one for everything that does
/// not stink.
///
/// **The tarred coat, and only it.** Birch tar is smelled a long way off --
/// it is what a boat yard smells of from the road -- and an animal that
/// winds a person winds the tar first. Half again the reach: a deer that
/// would have caught a walker's scent at twenty blocks downwind catches the
/// tarred one at thirty, so the coat that makes a crossing in the rain safe
/// makes a stalk in it hopeless.
///
/// Rejected: a smell for every garment -- the wolf's fur, the sheep's wool.
/// A number on every row that moves nothing a player could learn is the
/// mark nobody reads; one coat that reeks is a rule.
pub fn reek(block: BlockId) -> f32 {
    match crate::types::block_kind(block) {
        crate::types::BLOCK_TARRED_TUNIC => TAR_REEK,
        _ => 1.0,
    }
}

/// How much further a tarred coat is smelled. See [`reek`].
pub const TAR_REEK: f32 = 1.5;

/// Which slot this block goes in, if any.
///
/// The question the server asks when a client says "wear this": a
/// garment goes in its own slot and nowhere else, so there is no
/// argument about which slot a request meant.
#[inline]
pub fn slot_of(block: BlockId) -> Option<Slot> {
    // **The rucksack is not in the garment table and must not be.**
    // Every row there says what filling a slot is worth in protection,
    // insulation, rain and bulk, and a row of four zeros would make a
    // rucksack count as a piece of a "full set" (`Worn::pieces`) and
    // would put a thing you carry into the table that `body` reads to
    // decide how cold you are. What a rucksack is worth is squares, and
    // squares are `inventory`'s business -- so the only thing this
    // module has to know about it is which slot it goes in.
    if crate::types::block_kind(block) == crate::types::BLOCK_RUCKSACK {
        return Some(Slot::Back);
    }
    garment(block).map(|g| g.slot)
}

/// Whether a block may be worn at all.
#[inline]
pub fn is_wearable(block: BlockId) -> bool {
    slot_of(block).is_some()
}

/// Which of a slot's two layers a garment is worn in.
///
/// **Two layers a place, and the garment says which.** Clothing goes on
/// the skin and armour -- or a coat, a pair of boots, a hood -- goes over
/// it, in the same place on the body: a shirt under a cuirass, an arming
/// cap under a helm, footwraps inside boots. A second column of four
/// squares was weighed and turned down: it is the same head twice, and a
/// player who put a cap in the "armour" column would have had to be told
/// why it was refused. Here there is nothing to choose and nothing to be
/// refused -- a cap goes under, a helm goes over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Layer {
    /// Next to the skin: shirts, tunics, trousers, caps, wraps.
    Under,
    /// Over that: armour, cloaks and coats, hoods, boots, snowshoes --
    /// and the rucksack, which is the only thing its slot holds.
    Over,
}

/// Which layer a wearable block goes in. `Over` for anything that is not
/// clothing next to the skin, which is also the answer for a block that is
/// not wearable at all (and that nobody asks about).
pub fn layer_of(block: BlockId) -> Layer {
    use crate::types::*;
    match crate::types::block_kind(block) {
        BLOCK_LEATHER_CAP | BLOCK_WOOL_CAP | BLOCK_CLOTH_CAP => Layer::Under,
        BLOCK_LEATHER_TUNIC | BLOCK_WOOL_TUNIC | BLOCK_CLOTH_TUNIC | BLOCK_QUILTED_JACKET => Layer::Under,
        BLOCK_LEATHER_LEGGINGS | BLOCK_WOOL_LEGGINGS | BLOCK_CLOTH_TROUSERS => Layer::Under,
        // Wool "boots" are felted socks: they go inside a shoe, which is
        // where wool on a foot has always gone.
        BLOCK_WOOL_BOOTS | BLOCK_CLOTH_WRAPS => Layer::Under,
        _ => Layer::Over,
    }
}

/// How fast hands in mittens work, as a share of bare ones: digging,
/// chopping, anything a swing does.
///
/// **Four fifths.** A mitten is one pouch for four fingers, and a grip in
/// one is a fist round a haft and no more -- warm hands that are clumsy.
/// Without a cost they would be a fifth piece of a set that is always
/// worn, which is a slot, not a choice; with it a player in the north
/// takes them off to work and puts them on to walk, and in a long cold
/// job decides which is dearer, the time or the warmth.
pub const MITTEN_WORK: f32 = 0.8;

/// What a worn set adds up to.
///
/// Computed once from four slots and then asked four different
/// questions, so no caller has to know how the shares work.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Worn {
    /// Points of a blow the set stops, already weighted by hit share.
    pub protection: f32,
    /// Degrees of cold the set offsets when dry, weighted by heat share.
    pub insulation: f32,
    /// How much rain the set keeps off, weighted by heat share -- the
    /// same weighting, because what a soaking costs is heat.
    pub shed_rain: f32,
    /// Summed bulk, 0..1-ish.
    pub bulk: f32,
    /// Degrees of hot air the set keeps off, weighted by heat share --
    /// the same weighting, because what shade saves is heat.
    pub shade: f32,
    /// How many slots are filled. Not used by the maths; it is what the
    /// HUD and the `/stats` line report.
    pub pieces: u8,
}

impl Worn {
    /// Adds up whatever is worn, both layers and the cloak, each piece by
    /// its own slot and layer.
    ///
    /// **How two layers add up**, and why each number adds differently:
    /// - *Protection and warmth add.* A quilted jacket under a cuirass is
    ///   the padding that makes the cuirass a cuirass, and a tunic under a
    ///   cloak is two coats.
    /// - *Rain goes through the layers one after another.* What the outer
    ///   one lets through is what reaches the one under it, so a place
    ///   sheds `1 - (1 - outer)(1 - under)`. Wool under a grass cape or a
    ///   tarred coat stays dry -- and wool alone in a shower is as useless
    ///   as it always was. Added rather than multiplied, two layers that
    ///   each shed half would have kept out all of the rain.
    /// - *Shade is the outermost piece's*: what is in the sun is what is
    ///   on top, and a linen shirt under bronze keeps no sun off anybody.
    /// - *Bulk adds*, a stiff thing over a stiff thing being stiffer.
    pub fn total(pieces: impl IntoIterator<Item = Garment>) -> Worn {
        let mut worn = Worn::default();
        // Per place: the share of the rain every layer so far let through,
        // and the outermost layer's shade with how far out it is.
        let mut through = [1.0f32; SLOTS];
        let mut outermost: [Option<(u8, f32)>; SLOTS] = [None; SLOTS];
        for g in pieces {
            let place = g.slot.place();
            worn.protection += g.protection * g.slot.hit_share();
            worn.insulation += g.insulation * place.heat_share();
            through[place.index()] *= 1.0 - g.shed_rain.clamp(0.0, 1.0);
            let depth = match (g.slot, g.layer) {
                (Slot::Shoulders, _) => 2,
                (_, Layer::Over) => 1,
                (_, Layer::Under) => 0,
            };
            if outermost[place.index()].is_none_or(|(d, _)| depth > d) {
                outermost[place.index()] = Some((depth, g.shade));
            }
            worn.bulk += g.bulk;
            worn.pieces += 1;
        }
        for slot in ALL_SLOTS {
            worn.shed_rain += (1.0 - through[slot.index()]) * slot.heat_share();
            if let Some((_, shade)) = outermost[slot.index()] {
                worn.shade += shade * slot.heat_share();
            }
        }
        worn
    }

    /// How much of a blow of `damage` this set turns.
    ///
    /// Never all of it. A floor of `MIN_DAMAGE_THROUGH` gets through
    /// whatever is worn, because armour that made a player immune would
    /// end every fight in the game the moment somebody finished a set --
    /// and because the fraction of a blow that lands between the plates
    /// is the reason a knife was ever worth carrying.
    pub fn absorbed(&self, damage: f32) -> f32 {
        if damage <= 0.0 || !damage.is_finite() {
            return 0.0;
        }
        let through = (damage - self.protection).max(damage * MIN_DAMAGE_THROUGH);
        (damage - through).max(0.0)
    }

    /// What is left of a blow after the set has taken its share.
    #[inline]
    pub fn through(&self, damage: f32) -> f32 {
        (damage - self.absorbed(damage)).max(0.0)
    }

    /// Speed multiplier from bulk alone.
    ///
    /// Weight is *not* in here: weight already slows a player down
    /// through [`crate::load`], which the movement code has consulted
    /// since packs got heavy, and counting it twice would make a full
    /// iron set roughly unplayable rather than merely expensive.
    pub fn mobility(&self) -> f32 {
        (1.0 - self.bulk.clamp(0.0, MAX_BULK)).clamp(MIN_MOBILITY, 1.0)
    }
}

/// Which slots cover a part of the body, and how much of a blow on that
/// part each of them meets.
///
/// **A head is the cap, a trunk and the arms are the tunic, a leg is
/// three quarters the leggings and a quarter the boots.** Sleeves are the
/// tunic's -- every chest garment in the table is cut with them -- and the
/// legs share the boots because a blow on a leg is on the foot about as
/// often as a boot is of a leg. The back carries a pack and covers
/// nothing.
///
/// Read by `inventory::Equipment::protection_on`, which is what an aimed
/// blow meets; see `hit` for where the part comes from.
pub fn covering(part: crate::injury::Part) -> &'static [(Slot, f32)] {
    use crate::injury::Part;
    match part {
        Part::Head => &[(Slot::Head, 1.0)],
        Part::Torso | Part::LeftArm | Part::RightArm => &[(Slot::Chest, 1.0)],
        Part::LeftLeg | Part::RightLeg => &[(Slot::Legs, 0.75), (Slot::Feet, 0.25)],
    }
}

/// What gets through `protection` of a blow of `damage`: the subtraction
/// `Worn::through` does, for a protection that is one part's rather than
/// the set's -- with the same floor, so no single piece makes anybody
/// immune either.
pub fn through_protection(protection: f32, damage: f32) -> f32 {
    if damage <= 0.0 || !damage.is_finite() {
        return 0.0;
    }
    let protection = if protection.is_finite() { protection.max(0.0) } else { 0.0 };
    (damage - protection).max(damage * MIN_DAMAGE_THROUGH)
}

/// The share of any blow that gets past any armour.
///
/// A tenth. Enough that a fight is always a fight; small enough that a
/// full set is worth the walk it cost.
pub const MIN_DAMAGE_THROUGH: f32 = 0.10;

/// Most bulk a set can have, however it is assembled.
pub const MAX_BULK: f32 = 0.45;

/// ...and the floor that leaves on movement.
pub const MIN_MOBILITY: f32 = 0.55;

#[cfg(test)]
#[path = "equipment_tests.rs"]
mod tests;
