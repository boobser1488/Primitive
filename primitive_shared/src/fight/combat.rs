//! What a punch costs and what it can reach.
//!
//! ## Why any of it is shared
//!
//! The two sides ask different questions about the same swing. The
//! client asks "is there anyone under the crosshair worth sending a
//! message about, and has enough time passed since the last one" -- it
//! has to, or every frame with the button held would be a packet. The
//! server asks "was that swing possible", and refuses it otherwise.
//!
//! Both questions are answered from the numbers below, so a swing the
//! client thought was fair is one the server accepts. When they were
//! allowed to drift the failure was silent and horrible: a player at the
//! edge of their own reach swings, sees nothing happen, and has no way
//! to find out that the server measured the distance differently.
//!
//! ## Why a hit is worth so much less than a fall
//!
//! Falling is the thing in this world that kills you. A drop of eighteen
//! blocks is fatal from full health; a punch is a thirteenth of it, so
//! a fight is a long series of decisions and a cliff is one. Making the
//! two comparable would turn every mountain into scenery and every
//! meeting into a duel, and neither is the game this is.
//!
//! ## What the server still decides
//!
//! Everything that matters. The client sends "I swung at that player",
//! carrying no damage figure and no position: the server checks that
//! both are alive, that they are actually within reach *by its own copy
//! of their positions*, and that the attacker is not swinging faster
//! than a person can. A client that lies about any of it is asking for
//! something the server already knows the answer to.

use crate::types::BlockId;

/// How far a swing carries, in blocks: from the eye to the nearest point
/// of the body it lands on, which is what the client's ray measures
/// (`aimed_at`), and between the two players' feet on the server, which
/// is what it tracks.
///
/// **Three, an arm and a step.** It was four and a half, and the owner
/// said what that looked like from the other side: a boar or a person
/// struck from a distance at which nobody's arm could have touched them,
/// so a fight was decided by who clicked first rather than who closed the
/// gap. A metre and a half of shoulder-to-fist plus the lean of a swing
/// is under three blocks from the eye; the rest is forgiveness for a
/// target that is moving.
pub const MELEE_REACH: f32 = 3.0;

/// How far a hand reaches to break, place or use a block, from the eye to
/// the face the ray meets -- the client's raycast (`INTERACT_RANGE`) and
/// the root of the server's limits (`AntiCheatSettings::max_reach`,
/// `block_within_reach`).
///
/// **Three and a half.** Six was a floor built out from under yourself
/// without moving; four still let a player dig the block beside the one
/// they meant from a step back. Three and a half is the cell at arm's
/// length and the one past it, so a player stands where they are working.
/// It is longer than a punch because a block does not move and a body
/// does: a punch's reach is how far the fist goes, a block's is how far
/// you can lean over to it.
pub const BLOCK_REACH: f32 = 3.5;

/// What the server allows past [`BLOCK_REACH`].
///
/// The server measures to the *centre* of the cell, up to 0.87 past the
/// face the player clicked, from the last position it accepted, which is
/// up to a network update stale. Less than this and the honest click at
/// the edge of reach is refused -- a block that comes back a round trip
/// after it broke.
pub const BLOCK_REACH_SLACK: f32 = 1.5;

/// Whether a block whose centre is at `centre` is within a hand's reach of
/// an eye at `eye`, both in world coordinates. The one definition the
/// server's use, pile and mark checks share, so none of them can be
/// stricter than the client's raycast.
pub fn block_within_reach(eye: (f64, f64, f64), centre: (f64, f64, f64)) -> bool {
    let (dx, dy, dz) = ((centre.0 - eye.0) as f32, (centre.1 - eye.1) as f32, (centre.2 - eye.2) as f32);
    let distance_squared = dx * dx + dy * dy + dz * dz;
    let limit = BLOCK_REACH + BLOCK_REACH_SLACK;
    distance_squared.is_finite() && distance_squared <= limit * limit
}

/// The margin the server allows on top of that.
///
/// Two players moving toward each other are each a fraction of a second
/// stale in the other's view, and the whole of that error lands on this
/// measurement. Without a margin the honest swings that get refused are
/// exactly the ones thrown in a chase.
pub const REACH_TOLERANCE: f32 = 1.5;

/// How long fly agaric smeared on a point keeps working, in seconds.
///
/// Five, which is what the player asked for and is also the right
/// number for what it is: long enough that the animal is still losing
/// health while it decides whether to charge again, short enough that
/// nobody stands back and waits for a poisoned boar to fall over. What
/// it takes in that time is `logic::animals::POISON_PER_SECOND` -- about
/// a third of the thrust that delivered it.
///
/// Shared rather than kept on the server because the client has to be
/// able to say what the paste is worth before a player spends two
/// toadstools on it.
pub const POISON_SECONDS: f32 = 5.0;

/// How long fly agaric in a wound makes a *person* ill, in seconds: the
/// sickness a bad pond gives (`body::SICKNESS_PER_SECOND`), felt at once,
/// through `Vitals::envenom`.
///
/// **Forty**: two points of health, and forty seconds in which nothing
/// mends -- which on a person in a fight is what the paste is for. It is
/// longer than an animal's five (`POISON_SECONDS`) because the rate is a
/// stomach's, a twentieth of a point a second, where an animal's is a
/// wound's; the two are the same paste measured in two bodies.
pub const PERSON_POISON_SECONDS: f32 = 40.0;

/// Damage from one bare-handed hit.
///
/// Fourteen swings to kill someone at full health, which is a fight
/// rather than an ambush: long enough that the player being hit has time
/// to run, hit back, or get somewhere the attacker cannot follow.
pub const MELEE_DAMAGE: f32 = 1.5;

/// Seconds between swings.
///
/// The client waits this long before sending another and the server
/// refuses anything faster (less a little slack for jitter), so holding
/// the button down is a steady rhythm rather than as many hits per
/// second as the frame rate allows.
pub const MELEE_COOLDOWN_SECS: f32 = 0.6;

/// How much early the server will still accept a swing.
///
/// The client's clock and the server's do not agree, and the disagreement
/// is one-sided in a way that matters: a swing sent exactly on the
/// cooldown arrives having spent the network latency in flight, so it is
/// *late* by the server's reckoning, never early. This exists for the
/// jitter around that, and is deliberately small.
pub const COOLDOWN_SLACK_SECS: f32 = 0.08;

/// How long a swing with this in hand takes, in seconds.
///
/// **One number for every weapon was one decision the player never
/// made.** A spear and a knife cost the same to swing, so the spear --
/// which hits harder and reaches further -- was simply better, and
/// picking a weapon was picking the newest one. What a knife is *for*
/// is being quick, and that could not be said until this existed.
///
/// The three shapes, and the argument for each:
///
/// * **A spear is slow.** It is a thrust with two metres of haft: the
///   weight that makes it hurt is the weight that makes it late. It is
///   the one weapon where a miss is expensive.
/// * **A knife is fast**, and that is the whole of what it offers in a
///   fight: half again the strokes for well under half the damage. It
///   is what you fight with when the thing is already on top of you.
/// * **An axe is slower than a fist** and hits like the tool it is. It
///   is not a weapon and this is where that is written down.
///
/// Everything else with a tier -- a pick, a shovel -- swings at the
/// bare-handed rate, because it is a bare-handed swing with something in
/// the way. What has no tier and no place above swings at its own weight
/// ([`improvised_swing`]): a handful of berries is a fist, and a log is a
/// heave.
pub fn swing_seconds(held: Option<BlockId>) -> f32 {
    use crate::types::{block_kind, is_weapon};
    let Some(held) = held else {
        return MELEE_COOLDOWN_SECS;
    };
    if is_weapon(held) {
        return SPEAR_COOLDOWN_SECS;
    }
    if crate::arms::is_club(held) {
        return CLUB_COOLDOWN_SECS;
    }
    match block_kind(held) {
        crate::types::BLOCK_FLINT_KNIFE
        | crate::types::BLOCK_COPPER_KNIFE
        | crate::types::BLOCK_BRONZE_KNIFE
        | crate::types::BLOCK_IRON_KNIFE => KNIFE_COOLDOWN_SECS,
        crate::types::BLOCK_STONE_AXE
        | crate::types::BLOCK_COPPER_AXE
        | crate::types::BLOCK_BRONZE_AXE
        | crate::types::BLOCK_IRON_AXE => AXE_COOLDOWN_SECS,
        _ => improvised_swing(Some(held)),
    }
}

/// How far a swing with this in hand carries, in blocks.
///
/// **The haft is the reach, and the material is not.** All four spears
/// reach the same distance because a spear is a stick with a point on
/// it: a better point goes in deeper (see `hunting_damage`), it does not
/// grow the shaft. A knife is shorter than a fist's swing is generous,
/// and that is the price of its speed.
///
/// This is the number a hunter feels before any other: it is the
/// difference between killing a boar and being reached by one.
pub fn reach_with(held: Option<BlockId>) -> f32 {
    use crate::types::{block_kind, is_weapon};
    let Some(held) = held else {
        return MELEE_REACH;
    };
    if is_weapon(held) {
        return SPEAR_REACH;
    }
    match block_kind(held) {
        crate::types::BLOCK_FLINT_KNIFE
        | crate::types::BLOCK_COPPER_KNIFE
        | crate::types::BLOCK_BRONZE_KNIFE
        | crate::types::BLOCK_IRON_KNIFE => KNIFE_REACH,
        _ => MELEE_REACH,
    }
}

/// A thrust: one whole second, draw, drive and recovery.
///
/// **A second because the player asked for one, and because it is the
/// first number at which a thrust is a commitment.** At 0.9 it was half
/// again a fist, which on screen was a jab: the client's arm used the
/// same third-of-a-second blow for a spear as for a pick, so the point
/// was home and resting for two thirds of the wait and nothing said the
/// spear was slow except that clicking did nothing. Now the hand's
/// thrust is exactly this long (`hand::blow_seconds`), and the wait *is*
/// the animation.
///
/// What it does to the balance, measured against the numbers it meets:
///
/// * **Against a knife** it is two and a half strokes to one, for twice
///   the damage on an animal (`hunting_damage`) and two thirds again the
///   reach. The knife wins a brawl with something already on top of you,
///   which is what it is for.
/// * **Against a boar** (`Species::run_speed` 6.1, four a gore) a boar
///   entering the spear's six blocks is on the hunter in about a second,
///   and the blow lands at the point's full extension, 0.42 s after the
///   click, rather than on it -- see the client's `hand::impact_seconds`.
///   So one thrust lands before it arrives and the second is started
///   with it already goring. The first one has to be aimed, and that is
///   the decision a spear is.
/// * **Against a lion** (three thrusts through its hide, six a bite) it
///   is three seconds of standing your ground, which is what the lion's
///   own comment asks of "a spear and a steady hand". A bear, at under
///   eight thrusts and faster than a sprint, stays the fight you do not
///   pick.
///
/// Fly agaric (`POISON_SECONDS`) is untouched: five seconds of poison is
/// now five thrusts' worth of waiting, which only makes the paste worth
/// more.
pub const SPEAR_COOLDOWN_SECS: f32 = 1.0;
/// A knife: two strokes in the time a fist takes one and a half.
pub const KNIFE_COOLDOWN_SECS: f32 = 0.4;
/// An axe: heavier than a fist and not built for this.
pub const AXE_COOLDOWN_SECS: f32 = 0.85;
/// A club: the slowest thing a hand swings, and the heaviest.
///
/// **Slower than the spear**, and that is the whole of its price: it
/// hits a person harder than anything else (`person_damage`) and it is
/// the one blow that knocks a raised shield aside (`knocks_guard`), and a
/// weapon that did both at a spear's pace would be the only weapon.
pub const CLUB_COOLDOWN_SECS: f32 = 1.15;
/// Two metres of haft, and the reason to carry one.
///
/// Four and a half: a step and a half past a fist. It was six, which
/// with a fist at four and a half was a spear thrown rather than held;
/// brought down with the fist (see `MELEE_REACH`) it keeps the same lead
/// over it, which is what a hunter carries one for.
pub const SPEAR_REACH: f32 = 4.5;
/// An arm and a short blade: a little under a fist's swing, which is the
/// price of its speed (it was 3.6 against a fist's 4.5).
pub const KNIFE_REACH: f32 = 2.75;

/// Where in its own swing a blow with this in hand lands, as a share of
/// the swing: the **wind-up** is everything before it.
///
/// A spear's is the point furthest out (`hand::LUNGE_HIT` on the client,
/// which is this number); anything swung, the head coming down off the top
/// of the swing.
pub const WINDUP_SHARE: f32 = 0.42;

/// How long after the click a blow with this in hand lands, in seconds:
/// the wind-up, a share of the swing (`WINDUP_SHARE`) -- so as long as the
/// thing is heavy, which is what `swing_seconds` already says: a knife a
/// sixth of a second, a fist a quarter, a stick a third, a log well over
/// half of one.
///
/// **Every blow has one.** Only a spear and a club did: everything else
/// landed on the click, its wind-up "inside a frame of network jitter",
/// and on the screen a blow was the arm rubbing at the belly for a tenth
/// of a second with the damage already done -- "удар -- это замах и удар,
/// а не «елозит рукой у живота»". A blow is struck now: drawn back for as
/// long as what is in the hand weighs, and landing when it comes down,
/// where the client sends it and the server takes it. Three ways were
/// weighed:
///
/// * *A wind-up on the screen only*, the blow still landing on the click:
///   a deer that fell before the arm came down.
/// * *The client holding the blow back with the server none the wiser*:
///   the rate is measured between landings and would not notice, but a
///   wind-up the server does not know of is a wind-up nobody can
///   interrupt, and then it is decoration.
/// * **The wind-up the server's** (chosen): the client says when it begins
///   (`ClientMessage::WindUp`), the landing comes a wind-up later, and the
///   rate between landings is the rate it always was -- the damage too.
///
/// **This is the window in which a blow can be lost.** A striker hit while
/// winding up loses the blow -- the server refuses a landing whose wind-up
/// began before a blow on the striker did (`fight` on the server), and the
/// client drops it first so the arm is seen to falter. That is what weight
/// costs beyond its rate: the longer the wind-up, the longer the man with
/// the knife has to get in first -- and now a log swung at a wolf is a
/// promise the wolf can break.
pub fn windup_seconds(held: Option<BlockId>) -> f32 {
    swing_seconds(held) * WINDUP_SHARE
}

/// How much longer every swing takes with a hurt arm, at the worst.
///
/// **Half again, for an arm cut or bruised as badly as it gets**, and a
/// broken one counts as that. A limb that has been struck is a limb that
/// is slower to come up, and a player can see it on the mannequin before
/// they feel it in the rhythm -- which is what makes "fight on with that
/// arm" a question.
pub const HURT_ARM_SLOWS: f32 = 0.5;

/// A swing's length with this in hand and an arm hurt `arm_hurt` (0..1,
/// `injury::Injuries::arm_hurt`).
///
/// **The rate the server refuses faster than**, as well as the rate the
/// client swings at, so the two agree: a client that ignored its own
/// bruised arm would be refused, not believed.
pub fn swing_seconds_hurt(held: Option<BlockId>, arm_hurt: f32) -> f32 {
    let hurt = if arm_hurt.is_finite() { arm_hurt.clamp(0.0, 1.0) } else { 0.0 };
    swing_seconds(held) * (1.0 + HURT_ARM_SLOWS * hurt)
}

/// What a person's blow with this in hand takes off another person,
/// before the armour and before where it landed.
///
/// **Heavier weapons hit harder, and slower** -- the other half of
/// `swing_seconds`. It used to be one number for everything, a punch, so
/// a spear against a person was a fist with reach and the knife's speed
/// was its only virtue. Now the price of a slow weapon buys something:
///
/// | in hand | a blow | swing | per second |
/// |---|---|---|---|
/// | fist, a tool, anything soft | 1.5 | 0.6 s | 2.5 |
/// | a stick, a stone, a log | see [`Heft`] | | |
/// | knife | 1.9 | 0.4 s | 4.8 |
/// | axe | 2.6 | 0.85 s | 3.1 |
/// | spear | 3.0 | 1.0 s | 3.0 |
/// | club | 3.6 | 1.15 s | 3.1 |
///
/// The knife still wins a brawl measured in blows a second, which is what
/// it is for; the heavy weapons win the blow that decides it -- a head
/// struck with a club is five and a half points, over a quarter of a body
/// -- and the fight measured in *openings*, which is where a shield and a
/// wind-up make it a different fight.
pub fn person_damage(held: Option<BlockId>) -> f32 {
    use crate::types::{block_kind, is_weapon};
    let Some(id) = held else { return MELEE_DAMAGE };
    if is_weapon(id) {
        return 3.0;
    }
    if crate::arms::is_club(id) {
        return 3.6;
    }
    match block_kind(id) {
        crate::types::BLOCK_FLINT_KNIFE
        | crate::types::BLOCK_COPPER_KNIFE
        | crate::types::BLOCK_BRONZE_KNIFE
        | crate::types::BLOCK_IRON_KNIFE => 1.9,
        crate::types::BLOCK_STONE_AXE
        | crate::types::BLOCK_COPPER_AXE
        | crate::types::BLOCK_BRONZE_AXE
        | crate::types::BLOCK_IRON_AXE => 2.6,
        _ => improvised_damage(id),
    }
}

/// What a thing that is not a weapon is to a swing: the shape of it in the
/// hand, which is what decides how it is swung.
///
/// **Everything that was not a weapon or a tool hit as a fist**, a log and a
/// pebble and a handful of berries alike: "удар бревном, веткой и прочими
/// предметами почти ничего не делает". A player who picked up a branch to
/// meet a wolf with had picked up nothing, and the first evening -- before
/// there is a knife -- had no fight in it but a punch. So a hard thing in the
/// hand now hits by its **shape and its weight**: the shape says how it is
/// swung, and the weight how much is behind it.
///
/// | shape | what | a blow | a swing |
/// |---|---|---|---|
/// | `Bare` | a fist, or anything soft in it: food, cloth, fibre, a plant | 1.5 | 0.6 s |
/// | `Stone` | a hard lump that fits the hand: a pebble, flint, an ingot, a smith's hammer | 2.1 to 2.6 | 0.6 to 0.75 s |
/// | `Stick` | a length of wood or bone: a stick, a bone, a torch, an oar | 2.1 to 2.4 | 0.7 to 0.85 s |
/// | `Heavy` | a whole block of wood or stone, in both arms: a log, a stone | 3.0 to 3.4 | 1.35 to 1.6 s |
///
/// The same figure on a person and on an animal, as a fist's 1.5 is the same
/// on both (the server's `hunting_damage`).
///
/// **The weapons stay above them**, and a test holds it
/// (`no_improvised_thing_hits_like_the_weapon_made_for_it`): a stick is a
/// light club and the club is still the heavier blow, a log hits harder than
/// an axe and swings at little over half its rate, a pebble in a fist is
/// worse than the knife knapped from its kind. What they are for is the
/// evening before the weapon, and the fight nobody planned.
///
/// Rejected: **the weight alone** (`types::block_weight`). The table is what
/// a thing costs to *carry*, in the game's own scale, and it says a bundle of
/// sticks is heavier than a log -- which is true of a pack and nonsense of a
/// swing. The shape decides the class; the weight only moves a thing within
/// it, so an iron ingot is a heavier stone than a pebble and an oar a heavier
/// stick than a bone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heft {
    /// A fist, or a fist round something soft.
    Bare,
    /// A hard lump that fits in the hand: a stone in a fist.
    Stone,
    /// A length of wood or bone, swung by one end: a light club.
    Stick,
    /// A whole block, heaved in both arms: slow, and it lands.
    Heavy,
}

/// The shape of what is in the hand, for a swing (see [`Heft`]).
///
/// Weapons, tools with a tier, and the bow, the shield and the arrows are
/// `Bare` here: they have their own numbers (`swing_seconds`,
/// `person_damage`, the server's `hunting_damage`), and this is only asked
/// about what has none.
pub fn heft(held: Option<BlockId>) -> Heft {
    use crate::blocks::{definition, Matter, Shape, Work};
    use crate::types as t;
    let Some(id) = held else { return Heft::Bare };
    if t::is_weapon(id) || crate::arms::ALL.contains(&t::block_kind(id)) {
        return Heft::Bare;
    }
    let def = definition(id);
    if def.tool.is_some() || def.matter != Matter::Solid {
        return Heft::Bare;
    }
    // **A length and a lump, by name.** Nothing in a row says "long" or
    // "hard": a bone and a lump of beeswax are the same `Shape::Item` of
    // about the same weight, and only one of them is swung by its end; a
    // pebble and a berry are both a thing in a fist, and only one of them
    // is a blow.
    match t::block_kind(id) {
        t::BLOCK_STICK
        | t::BLOCK_WORKED_STICK
        | t::BLOCK_BONE
        | t::BLOCK_CANE
        | t::BLOCK_TORCH
        | t::BLOCK_TORCH_LIT
        | t::BLOCK_TORCH_SPENT
        | t::BLOCK_OAR
        | t::BLOCK_FISHING_ROD => return Heft::Stick,
        t::BLOCK_PEBBLE
        | t::BLOCK_FLINT
        | t::BLOCK_FLINT_FLAKE
        | t::BLOCK_RUSTY_STONE
        | t::BLOCK_LODESTONE
        | t::BLOCK_MALACHITE
        | t::BLOCK_NATIVE_COPPER
        | t::BLOCK_STREAM_TIN
        | t::BLOCK_WHETSTONE
        | t::BLOCK_COAL
        | t::BLOCK_COPPER_INGOT
        | t::BLOCK_TIN_INGOT
        | t::BLOCK_BRONZE_INGOT
        | t::BLOCK_IRON_INGOT
        | t::BLOCK_STEEL_INGOT
        | t::BLOCK_IRON_BLOOM
        | t::BLOCK_BRICK
        | t::BLOCK_COCONUT
        | t::BLOCK_TURTLE_SHELL
        | t::BLOCK_FLINT_KNIFE_HEAD
        | t::BLOCK_STONE_AXE_HEAD
        | t::BLOCK_STONE_PICK_HEAD
        | t::BLOCK_COPPER_AXE_HEAD
        | t::BLOCK_COPPER_PICK_HEAD
        | t::BLOCK_COPPER_SHOVEL_HEAD
        | t::BLOCK_COPPER_HOE_HEAD
        | t::BLOCK_STONE_HAMMER
        | t::BLOCK_BRONZE_HAMMER
        | t::BLOCK_IRON_HAMMER
        | t::BLOCK_FLINT_CHISEL
        | t::BLOCK_BRONZE_CHISEL => return Heft::Stone,
        _ => {}
    }
    // **Any rock's pebble is a pebble** (`ground::stands_in_for`, as the first
    // steps and the recipes already ask it). The list above names the common
    // one only, so the stones lying on granite, chalk or basalt -- most of
    // the stones a player ever picks up -- fell through to `Bare`, threw as
    // soft as a berry, and a hive pelted with them did nothing ("улью
    // насрать что я в него кидаю камни", 2026-10-30).
    if crate::ground::stands_in_for(t::BLOCK_PEBBLE, id) {
        return Heft::Stone;
    }
    // **A whole block of something that holds together**: a log, a plank, a
    // stone, a cobble -- a full cell of it, in both arms. Soil and sand are a
    // heavy armful too, and they are not a blow -- they come apart on what
    // they meet, which is what `falls` already says of them -- and a block
    // of leaves is a bush. Rejected: **`work` as the test** (wood or stone).
    // It says which tool opens a block, and planks and cobbles are opened by
    // any hand, so it called a cobble a handful of berries.
    let whole = def.shape == Shape::Cube && def.thickness == t::LAYERS_PER_BLOCK;
    let holds_together = !def.falls && def.work != Work::Plant && def.weight >= HEAVY_FROM_KG;
    if whole && holds_together {
        return Heft::Heavy;
    }
    Heft::Bare
}

/// The weight a [`Heft`] is measured from, in the pack's kilograms: what an
/// improvised thing's blow grows with the square root of.
const HEFT_FROM_KG: f32 = 0.3;

/// A whole block lighter than this, in the pack's kilograms, is not a heave:
/// a bale of straw or a block of snow is an armful and not a blow.
const HEAVY_FROM_KG: f32 = 0.5;

/// The most a stone in the fist hits for: an axe's blow (2.6), and no more,
/// because the axe is the stone on a haft that was made to be better.
pub const IMPROVISED_STONE_MOST: f32 = 2.6;
/// ...a stick: a third under the club's 3.6, the light club against the
/// heavy one.
pub const IMPROVISED_STICK_MOST: f32 = 2.4;
/// ...and a whole log or stone: past the spear's 3.0 and under the club's
/// 3.6, which is still the heaviest blow a hand can keep up.
pub const IMPROVISED_HEAVY_MOST: f32 = 3.4;

/// What a blow with an improvised thing takes off a body, by [`Heft`] and
/// weight. The table is on [`Heft`].
pub fn improvised_damage(id: BlockId) -> f32 {
    let grows = (crate::types::block_weight(id).max(0.0) / HEFT_FROM_KG).sqrt();
    match heft(Some(id)) {
        Heft::Bare => MELEE_DAMAGE,
        Heft::Stone => (MELEE_DAMAGE * (1.0 + 0.6 * grows)).min(IMPROVISED_STONE_MOST),
        Heft::Stick => (MELEE_DAMAGE * (1.25 + 0.15 * grows)).min(IMPROVISED_STICK_MOST),
        Heft::Heavy => (MELEE_DAMAGE * (1.8 + 0.15 * grows)).min(IMPROVISED_HEAVY_MOST),
    }
}

/// How long a swing with an improvised thing takes, in seconds: the fist's
/// for anything `Bare`, and slower the heavier it is.
///
/// **A log is slow, and that is its price**: a heave every second and a
/// half -- slower than the club, the slowest weapon -- so the blow that lands
/// harder than an axe's lands at little over half the axe's rate, and a
/// player who swings a log at a wolf is making a bet on one blow.
pub fn improvised_swing(held: Option<BlockId>) -> f32 {
    let Some(id) = held else { return MELEE_COOLDOWN_SECS };
    let weight = crate::types::block_weight(id).max(0.0);
    match heft(held) {
        Heft::Bare => MELEE_COOLDOWN_SECS,
        Heft::Stone => (MELEE_COOLDOWN_SECS + 0.1 * weight).min(0.75),
        Heft::Stick => (0.7 + 0.1 * weight).min(0.85),
        Heft::Heavy => (1.3 + 0.1 * weight).min(1.6),
    }
}

/// What a blow on the head is worth against the same blow on the body.
///
/// **Half again**, for a person and for an animal alike, and it is the
/// reason to aim: the head is the smallest thing on a body to hit.
pub const HEAD_TAKES: f32 = 1.5;
/// ...and on a limb: a little less than the trunk, because an arm or a
/// leg is mostly not where the life is. What a limb costs is not health;
/// it is the limp and the slower arm (`injury`).
pub const LIMB_TAKES: f32 = 0.8;

/// What a blow of `damage` is worth where it landed.
pub fn on_part(part: crate::injury::Part, damage: f32) -> f32 {
    use crate::injury::Part;
    match part {
        Part::Head => damage * HEAD_TAKES,
        Part::Torso => damage,
        Part::LeftArm | Part::RightArm | Part::LeftLeg | Part::RightLeg => damage * LIMB_TAKES,
    }
}

/// How long a blow on the head leaves a person dazed, in seconds.
///
/// **A second, and only for a blow that got through with some weight** --
/// see `DAZES_FROM`. While dazed a person cannot swing, raise a shield or
/// draw a bow, and walks at [`DAZED_SPEED`]: long enough for the blow
/// after to land, which is what makes a head the target worth aiming at,
/// and short enough that one blow is not a lost fight.
pub const DAZED_SECONDS: f32 = 1.0;
/// ...what a dazed person walks at.
pub const DAZED_SPEED: f32 = 0.6;
/// A blow on the head lighter than this, through the armour, only hurts.
/// A punch dazes nobody who is wearing a cap; a club does.
pub const DAZES_FROM: f32 = 1.2;

/// A blow this heavy on the weapon arm, through the armour, knocks what
/// is in the hand out of it.
///
/// **The right arm**, the one the model holds things in, and a blow of a
/// spear's or a club's weight: a punch on the forearm does not disarm
/// anybody. The thing falls where the person is standing, and it is
/// theirs to pick up if they get the chance -- which is the decision.
pub const DISARMS_FROM: f32 = 2.2;

/// How hard a blow from a person that gets through throws the one it lands
/// on, in blocks a second, away from the striker -- and how much of it is up.
///
/// **A blow moves the body it lands on.** It moved nothing: a fist fight was
/// two figures standing toe to toe, twitching where they were struck, and
/// the owner's word for it was "игроков не отталкивает, они лишь дрыгают
/// ногами да руками". Four blocks a second and a little lift is about a
/// block and a third of ground (the ground's friction and a quarter of a
/// second in the air) -- enough that the next blow has to be stepped into,
/// which makes reach a decision, and not so much that a fight is a game of
/// keeping somebody off a ledge. A boar's charge on a shield is half as hard
/// again (`fight::BOAR_SHOVE`), and that is the order they should come in.
///
/// Rejected: **a push in the server's own hands** (`teleport`, the way an
/// ostrich's kick is put down). A teleport is a step on the victim's screen
/// and a correction of everything they predicted; a velocity is a knock the
/// client feels the way it feels a jump, and the anticheat is told what it
/// will cost (`shove_carries`).
pub const KNOCKBACK: f32 = 4.0;
/// ...and up, so the feet leave the ground for a moment and the friction
/// does not eat the knock in the first frame.
pub const KNOCKBACK_LIFT: f32 = 2.5;

/// How far a shove of `velocity` (blocks a second) can carry a body across
/// the ground, at most: what the server credits the anticheat's budget with
/// when it hands one out, so a knock is never billed as a sprint.
///
/// **An upper bound and deliberately loose**: the time in the air at a
/// gravity softer than the client's, and then the slide at a friction softer
/// than its ground's, plus half a block. The client's physics holds the real
/// distance under it (`a_knock_back_carries_no_further_than_the_server_credits`);
/// what a loose bound costs is half a block of slack a cheat could spend
/// once a blow, which is less than a stride.
pub fn shove_carries(velocity: [f32; 3]) -> f32 {
    let across = velocity[0].hypot(velocity[2]);
    let aloft = 2.0 * velocity[1].max(0.0) / 18.0;
    across * (aloft + 1.0 / 7.0) + 0.5
}

/// Whether a blow knocks a raised shield aside, whatever the shield.
///
/// **A club always does**, and that is the club's reason to exist; so
/// does anything heavier than the shield was made to hold
/// (`arms::Shield::holds`) -- a bear's paw, an elk's hoof. Everything else
/// is turned.
pub fn knocks_guard(held: Option<BlockId>, damage: f32, shield: crate::arms::Shield) -> bool {
    held.is_some_and(crate::arms::is_club) || damage >= shield.holds
}

/// Whether one player is close enough to another to have hit them.
///
/// Takes both positions in the same frame of reference -- feet, in world
/// coordinates -- and is what the server actually runs. The tolerance is
/// included here rather than at the call site so there is exactly one
/// definition of "in reach".
pub fn within_reach(
    attacker: (f64, f64, f64),
    target: (f64, f64, f64),
    held: Option<BlockId>,
) -> bool {
    // Apart in `f64`, then narrowed: two feet a million blocks out are each
    // a sixteenth off in `f32`, and a reach is a few blocks.
    let (dx, dy, dz) = (
        (target.0 - attacker.0) as f32,
        (target.1 - attacker.1) as f32,
        (target.2 - attacker.2) as f32,
    );
    let distance_squared = dx * dx + dy * dy + dz * dz;
    if !distance_squared.is_finite() {
        return false;
    }
    let limit = reach_with(held) + REACH_TOLERANCE;
    distance_squared <= limit * limit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_punch_is_worth_far_less_than_a_cliff() {
        // The whole balance of the thing: a fall is what kills you, and
        // a fight is a series of decisions. Twenty is full health --
        // `survival::MAX_HEALTH`, which lives on the server, because
        // health is the server's business and reach is both sides'.
        let ten_punches = MELEE_DAMAGE * 10.0;
        assert!(ten_punches > 0.0, "a punch is worth nothing at all");
        assert!(ten_punches < 20.0, "ten punches should not be lethal");
    }

    #[test]
    fn reach_is_measured_generously_but_not_infinitely() {
        let here = (0.0, 40.0, 0.0);
        assert!(within_reach(here, (2.0, 40.0, 0.0), None), "a swing at arm's length");
        assert!(
            within_reach(here, (0.0, 42.0, 0.0), None),
            "someone standing on your head is in reach"
        );
        assert!(
            !within_reach(here, (12.0, 40.0, 0.0), None),
            "twelve blocks is not a punch"
        );
        // The margin exists, and it is a margin rather than a licence.
        assert!(within_reach(here, (f64::from(MELEE_REACH + 1.0), 40.0, 0.0), None));
        assert!(!within_reach(here, (f64::from(MELEE_REACH + REACH_TOLERANCE + 0.5), 40.0, 0.0), None));
    }

    #[test]
    fn nonsense_positions_are_out_of_reach_rather_than_a_panic() {
        // These come off the wire on the server's side: a client's own
        // position is whatever it last claimed.
        let here = (0.0, 40.0, 0.0);
        assert!(!within_reach(here, (f64::from(f32::NAN), 40.0, 0.0), None));
        assert!(!within_reach(here, (f64::from(f32::INFINITY), 40.0, 0.0), None));
        assert!(!within_reach((f64::from(f32::NAN), 0.0, 0.0), here, None));
    }

    #[test]
    fn the_slack_on_the_cooldown_cannot_swallow_it() {
        // Slack is for clock jitter. If it ever approached the cooldown
        // itself, the rate limit would stop existing.
        let generous = COOLDOWN_SLACK_SECS * 4.0;
        assert!(
            generous < MELEE_COOLDOWN_SECS,
            "{COOLDOWN_SLACK_SECS}s of slack against a {MELEE_COOLDOWN_SECS}s cooldown"
        );
    }

    #[test]
    fn every_spear_thrust_takes_one_whole_second_poisoned_or_not() {
        // The player's number, and the one the client's arm is timed
        // by. A spear that came out a hair quicker for one material, or
        // for the paste, would be a thrust whose animation ends before
        // the server will take the next one.
        use crate::types::{
            poisoned, BLOCK_BONE_SPEAR, BLOCK_BRONZE_SPEAR, BLOCK_COPPER_SPEAR,
            BLOCK_FLINT_SPEAR, BLOCK_IRON_SPEAR,
        };
        for spear in [
            BLOCK_BONE_SPEAR,
            BLOCK_FLINT_SPEAR,
            BLOCK_COPPER_SPEAR,
            BLOCK_BRONZE_SPEAR,
            BLOCK_IRON_SPEAR,
        ] {
            for held in [spear, poisoned(spear)] {
                assert_eq!(swing_seconds(Some(held)), 1.0, "{held} thrusts in its own time");
            }
        }
        // ...and it is still the slowest thing a hand does, so the
        // spear is not simply better.
        const _: () = assert!(SPEAR_COOLDOWN_SECS > AXE_COOLDOWN_SECS);
        const _: () = assert!(SPEAR_COOLDOWN_SECS > MELEE_COOLDOWN_SECS);
    }

    #[test]
    fn every_reach_is_one_a_body_could_have() {
        // The owner's complaint was a blow landing from where no arm
        // could have touched: these are the bounds a person standing
        // still can be held to, and the order the weapons keep.
        const _: () = assert!(MELEE_REACH >= 2.5 && MELEE_REACH <= 3.0);
        const _: () = assert!(KNIFE_REACH < MELEE_REACH);
        const _: () = assert!(SPEAR_REACH > MELEE_REACH && SPEAR_REACH <= 5.0);
        const _: () = assert!(BLOCK_REACH >= 3.5 && BLOCK_REACH <= 4.0);
        // A click at the face at the very edge is a centre 0.87 further
        // on: the server must still take it.
        let eye = (0.0, 41.62, 0.0);
        let edge = (0.0, 41.62, f64::from(BLOCK_REACH + 0.87));
        assert!(block_within_reach(eye, edge), "the last block the client offers is refused");
        assert!(!block_within_reach(eye, (0.0, 41.62, 6.0)), "six blocks is not a hand");
        assert!(!block_within_reach(eye, (f64::NAN, 0.0, 0.0)));
    }

    #[test]
    fn a_stick_a_stone_and_a_log_each_hit_harder_than_a_fist() {
        // The owner's complaint, as numbers: a log, a branch and a stone
        // were each a punch.
        use crate::types::{BLOCK_BONE, BLOCK_LOG, BLOCK_PEBBLE, BLOCK_STICK, BLOCK_STONE};
        for (thing, shape) in [
            (BLOCK_STICK, Heft::Stick),
            (BLOCK_BONE, Heft::Stick),
            (BLOCK_PEBBLE, Heft::Stone),
            (BLOCK_LOG, Heft::Heavy),
            (BLOCK_STONE, Heft::Heavy),
            (crate::types::BLOCK_PLANKS, Heft::Heavy),
            (crate::types::BLOCK_COBBLESTONE, Heft::Heavy),
        ] {
            assert_eq!(heft(Some(thing)), shape, "{thing} is held as the wrong shape");
            let blow = person_damage(Some(thing));
            assert!(blow > MELEE_DAMAGE * 1.3, "{thing} hits for {blow}, a fist is {MELEE_DAMAGE}");
        }
        // ...and the shapes in their order: the heave above the stick.
        assert!(person_damage(Some(BLOCK_LOG)) > person_damage(Some(BLOCK_STICK)));
    }

    #[test]
    fn a_log_hits_hard_and_swings_slower_than_any_weapon() {
        use crate::types::{BLOCK_LOG, BLOCK_PEBBLE, BLOCK_STICK};
        let log = swing_seconds(Some(crate::types::BLOCK_LOG));
        assert!(log > CLUB_COOLDOWN_SECS, "a log heaves in {log} s, the club in {CLUB_COOLDOWN_SECS}");
        // Hard, and slow enough that it is not simply the better blow: a
        // fist lands more in a second.
        let per_second = person_damage(Some(BLOCK_LOG)) / log;
        assert!(per_second < MELEE_DAMAGE / MELEE_COOLDOWN_SECS, "a log lands {per_second} a second");
        // The light things swing near a fist's rate.
        assert!(swing_seconds(Some(BLOCK_PEBBLE)) <= 0.75);
        assert!(swing_seconds(Some(BLOCK_STICK)) < log);
    }

    #[test]
    fn soft_things_and_tools_still_hit_where_they_did() {
        use crate::types::{
            BLOCK_BERRIES, BLOCK_FIBER, BLOCK_FLINT_KNIFE, BLOCK_FLINT_SPEAR, BLOCK_LEAVES, BLOCK_SAND,
            BLOCK_STONE_AXE, BLOCK_STONE_PICKAXE,
        };
        for soft in [BLOCK_BERRIES, BLOCK_FIBER, BLOCK_LEAVES, BLOCK_SAND] {
            assert_eq!(person_damage(Some(soft)), MELEE_DAMAGE, "{soft} is a blow");
            assert_eq!(swing_seconds(Some(soft)), MELEE_COOLDOWN_SECS);
        }
        // The weapons and the tools, at the numbers they had.
        assert_eq!(person_damage(Some(BLOCK_FLINT_KNIFE)), 1.9);
        assert_eq!(person_damage(Some(BLOCK_STONE_AXE)), 2.6);
        assert_eq!(person_damage(Some(BLOCK_FLINT_SPEAR)), 3.0);
        assert_eq!(person_damage(Some(crate::arms::BLOCK_CLUB)), 3.6);
        assert_eq!(person_damage(Some(BLOCK_STONE_PICKAXE)), MELEE_DAMAGE);
        assert_eq!(swing_seconds(Some(BLOCK_FLINT_KNIFE)), KNIFE_COOLDOWN_SECS);
        assert_eq!(swing_seconds(Some(BLOCK_STONE_PICKAXE)), MELEE_COOLDOWN_SECS);
        assert_eq!(swing_seconds(Some(crate::arms::BLOCK_CLUB)), CLUB_COOLDOWN_SECS);
    }

    #[test]
    fn no_improvised_thing_hits_like_the_weapon_made_for_it() {
        // Every row in the table: whatever it is, held as a blow it is under
        // the club, and nothing improvised swings faster than a fist.
        for def in crate::blocks::BLOCKS {
            let id = def.id;
            let shape = heft(Some(id));
            let blow = improvised_damage(id);
            let swing = improvised_swing(Some(id));
            assert!(blow.is_finite() && blow >= MELEE_DAMAGE, "{} hits for {blow}", def.name);
            assert!(blow < person_damage(Some(crate::arms::BLOCK_CLUB)), "{} out-hits the club", def.name);
            assert!(swing >= MELEE_COOLDOWN_SECS, "{} swings faster than a fist", def.name);
            match shape {
                Heft::Stone => assert!(blow <= 2.6, "{} out-hits the axe", def.name),
                Heft::Stick => assert!(blow <= IMPROVISED_STICK_MOST, "{}", def.name),
                Heft::Heavy => assert!(swing > CLUB_COOLDOWN_SECS, "{} heaves quicker than a club", def.name),
                Heft::Bare => assert_eq!(blow, MELEE_DAMAGE, "{}", def.name),
            }
        }
    }
}
