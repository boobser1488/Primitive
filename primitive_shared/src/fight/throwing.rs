//! Throwing what is in the hand: a stone, a stick, a bone, a knife.
//!
//! ## Why a throw at all
//!
//! Until this, the only thing in the game that reached past an arm was the
//! bow, and the bow is a long way up the ladder: sinew, a stave, a bench
//! for the good one, and arrows to knap. The first evening -- a pebble in
//! the hand and a hare across the clearing, a wolf that has not yet closed
//! -- had nothing in it at a distance. A stone thrown is the oldest weapon
//! there is, and it asks the bow's question at a tenth of the bow's reach:
//! *how far is it, and is it worth what I am throwing?* -- because what is
//! thrown is gone from the hand until somebody walks out and picks it up.
//!
//! ## One flight, the arrow's
//!
//! A thrown thing flies exactly the arithmetic an arrow does
//! (`archery::Flight`): the same gravity, the same drag, the same wind, the
//! same fixed steps -- so the client that threw it, the server that decides
//! what it hit, and every other client watching agree on where it is, for
//! the reason the arrow's note gives. What differs is only how fast it
//! leaves the hand ([`Throw::speed`]) and what it does when it arrives:
//! **it falls**, and lies where it fell as the thing it was, to be picked
//! up the way anything dropped is.
//!
//! ## How hard: a hold of the drop key
//!
//! There is one key for a thing leaving the hand, and how long it is held
//! is how hard it goes ([`charge`], [`speed_at`]): a tap is the drop at the
//! feet it always was, a second is the whole throw. There used to be two
//! keys -- Q let a thing fall, F threw it as hard as an arm goes -- and so
//! a stone tossed to the next tree was not a throw the game had. The hold
//! is the one number the client says that the server cannot check, and the
//! server holds it to a whole throw (`fight::throw` there).
//!
//! ## A blade sticks
//!
//! A thrown thing used to *fall*, always: into a block it came back off the
//! face and lay on the ground. For a stone that is right. A knife or an axe
//! thrown at a trunk does not bounce off it -- it goes in point first and
//! stays, and the player asked for exactly that. So [`sticks`] says when:
//! **a blade, thrown hard enough, into something it can bite** -- wood,
//! earth, sand, snow, turf -- and **never into stone**: a knife thrown at a
//! rock rings and falls, and that is a choice, not a rule that cannot be
//! worked round (throw it at the tree beside it). Rejected: *a chance to
//! stick, rolled* -- the throw was the player's skill (the aim, the hold), and
//! a dice roll on top of it would be the bow's breaking roll again, for a
//! thing that is not meant to be spent. A blade that sticks is not worn by it
//! either; it is pulled out as it went in (`ClientMessage::PickUp`).
//!
//! ## A spear flies point first, far, and stands where it lands
//!
//! Everything else here is flung by a hand and tumbles. A spear is thrown by
//! the whole body along its own length, and it is built to fly point first:
//! it leaves at the arm's whole speed ([`SPEAR_SPEED`]) rather than at what
//! its weight leaves a flick of the wrist, it does not turn over in the air
//! (`Throw::spin` is nought, and the client lays it along its flight), and
//! it is [`SPEAR_LENGTH`] long wherever it is drawn. Where it lands it goes
//! in and stands, as a knife does, into wood and earth alike ([`sticks`]).
//!
//! ## What is not thrown
//!
//! Anything that is a whole block -- a log, a stone, a chest -- and
//! anything heavier than [`MOST_THROWN_KG`]: those are carried, not
//! thrown, and a log lobbed across a clearing would be a siege engine. Nor
//! an arrow (that is the bow's), nor a lit torch (a flame landing in dry
//! grass is the wildfire's question, not this one's), nor anything the
//! world is in the middle of turning into something else
//! (`types::is_passing_state`).

use crate::types::BlockId;

/// The heaviest thing a hand throws, in the pack's kilograms: a smith's
/// hammer and an oar, and not a pack or a jug of water.
pub const MOST_THROWN_KG: f32 = 1.5;

/// How fast an arm throws, in blocks a second, before what it is throwing
/// slows it -- see [`Throw::speed`].
pub const ARM_SPEED: f32 = 24.0;

/// What the arm itself weighs in the throw, in the pack's kilograms: the
/// thing thrown is sped up together with the hand that throws it, so a
/// pebble does not leave at an impossible speed for weighing nothing.
pub const ARM_KG: f32 = 0.3;

/// **How long a spear is, butt to point, in blocks**: two -- a hunting spear
/// is about two metres and a person 1.8 (`geometry::PLAYER_HEIGHT`, a block a
/// metre), so a spear stood on its butt is a hand taller than the one who
/// carries it. What `combat::SPEAR_REACH` already called "two metres of
/// haft".
///
/// **One number for every place a spear is drawn**: in the eye's fist, in a
/// figure's, on the ground, in the air and standing in a trunk -- each
/// scales the model to it (the client's `item_model::spear_scale`). Every
/// other held thing is sized by its picture's texels (`EYE_ITEM_SCALE`, a
/// knife beside an axe), and that is what made the spear too small to be
/// one: a picture corner to corner is under a block and a half of texels, so
/// the spear came out about one block long in the hand and under half a
/// block on the ground. Rejected, **a bigger picture frame for the spear**:
/// the frame is the icon's, and every pose that reads a model's corners
/// would have had to learn a second size.
pub const SPEAR_LENGTH: f32 = 2.0;

/// **How fast a whole throw of a spear leaves the hand**, in blocks a second:
/// the arm's own speed ([`ARM_SPEED`]), not what [`throwable`]'s rule leaves
/// for a thing of its weight -- eleven, which carried a spear eight blocks.
///
/// The rule is for a thing flung by the hand alone, where the arm is most of
/// what is sped up ([`ARM_KG`]). A javelin is thrown by the stride, the hips
/// and the shoulder, along its own length, and its weight is a small part of
/// what the body moves. A hunter's spear without a thrower carries thirty to
/// fifty metres: about twenty metres a second at release, under the real
/// gravity. The game's arc is half as steep again (`archery::GRAVITY` is
/// fifteen against 9.8, so that a range is drawn the eye can follow), so the
/// same carry wants the speed by the square root of that -- twenty-four --
/// and at twenty-four, with the arrow's drag, a whole throw from the eye at
/// forty degrees comes down **thirty-four blocks** out on flat ground,
/// thirty-two at thirty degrees and thirty-four at forty-five
/// (`a_whole_spear_throw_at_forty_degrees_carries_thirty_to_forty_blocks`).
///
/// Against the bow: the simple bow looses at thirty-six and the composite at
/// forty-eight (`arms::bow`), so a spear goes about half as far as an arrow,
/// once, and has to be walked out to and pulled up before it goes again.
pub const SPEAR_SPEED: f32 = ARM_SPEED;

/// The share of a spear's thrust (`tools::SPEAR_THRUST` and its point) that
/// it takes off an animal when it arrives at a whole throw's speed: a half.
///
/// **About what an arrow of the same point does**: a flint spear's thrust is
/// twenty-two and a half, so a whole throw is eleven and a quarter where a
/// flint arrow at full draw is twelve (`arms::Head::bite`); iron is seventeen
/// against seventeen, bone nine against nine and a half. A spear thrown used
/// to be a stick of its weight -- three, the cap of a blow on a person, a
/// seventh of its thrust -- and a deer hit square by one walked off.
/// Rejected, **the whole thrust**: then the throw would hit as hard as the
/// haft driven by the hunter's weight, from thirty blocks, and the thrust --
/// the spear's reason, and the fight a boar asks for -- would be the worse
/// way to use it.
pub const THROWN_SPEAR_SHARE: f32 = 0.5;

/// Seconds between throws.
///
/// **Slower than a punch** (`combat::MELEE_COOLDOWN_SECS`, 0.6): a throw is
/// a wind-back and a follow-through, and a handful of pebbles is not a
/// sling. The client waits it, and the server refuses faster
/// (`fight::Fighter::throws`), less the swing's slack.
pub const THROW_SECONDS: f32 = 0.7;

/// A thrown thing's blow is this times the square root of its momentum, in
/// the pack's kilograms and blocks a second -- before the cap, which is
/// what the same thing does swung (`combat::person_damage`).
pub const THROWN_HIT: f32 = 0.9;

/// How far back along its flight a thrown thing comes to rest from the
/// point where it met a block, in blocks: off the face it hit and into the
/// air beside it, so the drop that is left falls to the ground rather than
/// starting inside the wall.
pub const BOUNCES_BACK: f64 = 0.4;

/// How far a thrown thing turns over for every block it goes, in radians: a
/// little over a turn in ten blocks, so a pebble at twenty blocks a second
/// spins about twice a second and a stick at eleven once and a bit. Only
/// drawn -- by how far along it is, on every client alike (the client's
/// `entities::turned_over`).
pub const TURNS_PER_BLOCK: f32 = 0.6;

/// Seconds the drop key is held for a whole throw (`charge`).
///
/// **A second, the owner's figure**: long enough that the three throws a
/// player reaches for -- a stone at the feet, one to the next tree, one as
/// far as it goes -- are three different holds a hand can tell apart, and
/// short enough that the far one is still a throw and not an aim held
/// while a wolf closes.
pub const FULL_CHARGE_SECONDS: f32 = 1.0;

/// Under this much of a whole throw, a throw is no throw: what is in the
/// hand is let fall at the feet as the drop key always let it
/// (`ClientMessage::DropSlot`) -- no flight, no blow, no breath spent.
///
/// **This is how a tap stays a drop.** The key that throws is the key that
/// drops (Q; there used to be a second one, F, for the throw alone), and a
/// tap is never shorter than a frame: without a floor, every drop would
/// have been a little throw from the eye, with a blow in it and a cost
/// for it. A seventh of a second is longer than any tap and shorter than
/// any hold a player means.
pub const DROPS_BELOW: f32 = 0.15;

/// How fast the weakest throw leaves the hand, in blocks a second: the
/// drop's own push, two and a fifth along the look and a little under one
/// and a half up (`Items::spawn` on the server), so the throw just past
/// [`DROPS_BELOW`] goes about as far as the drop just under it, and the
/// hold reads as one dial from the feet to [`Throw::speed`] with no step in
/// it.
pub const LEAST_SPEED: f32 = 2.6;

/// How much of a whole throw a hold of the drop key is: in proportion to
/// the seconds held, and a whole throw at [`FULL_CHARGE_SECONDS`]. Not a
/// number is nothing.
pub fn charge(held_seconds: f32) -> f32 {
    if !held_seconds.is_finite() {
        return 0.0;
    }
    (held_seconds / FULL_CHARGE_SECONDS).clamp(0.0, 1.0)
}

/// How fast a throw at `power` of a whole one (0..1) leaves the hand, for
/// a thing whose whole throw is `full`: from [`LEAST_SPEED`] at nothing to
/// `full` at a whole throw, in a straight line.
///
/// **In speed and not in reach**, because speed is the one number the
/// arrow's flight takes, and the hand the one thing that decides it. The
/// reach follows the speed by the flight's own arithmetic -- about as its
/// square for a lob, and in proportion for a throw from the eye straight
/// out -- which is the hold getting dearer at its far end, as an arm does.
///
/// A power past 1 is a whole throw and never more (the server's half of
/// the rule: a client cannot send a stronger arm than it has), and one
/// that is not a number is the weakest.
pub fn speed_at(full: f32, power: f32) -> f32 {
    let power = if power.is_finite() { power.clamp(0.0, 1.0) } else { 0.0 };
    let full = full.max(LEAST_SPEED);
    LEAST_SPEED + (full - LEAST_SPEED) * power
}

/// The most a whole throw strays from where it was aimed, in degrees; a
/// throw at `power` of a whole one strays at most `power` of it
/// ([`scattered`]).
///
/// **Three degrees, the owner's figure**: half a block at ten blocks, a
/// block and a half at the far end of a pebble's reach -- enough that a
/// stone across a clearing is a hope and not a sure thing, and that a hare
/// at five blocks is still a hare hit. The bow does not stray (`archery`):
/// the string is let go the same way every time, and a throwing arm at full
/// stretch is not.
///
/// **Nothing for a weak throw**, and in proportion between: a stone tossed
/// to a friend's feet goes where it was tossed, and it is the arm thrown as
/// hard as it goes that loses its line. Rejected, a scatter the same at
/// every strength -- the short throw is the careful one, and a careful
/// throw that missed by as much as a hard one would make the hold a
/// distance and nothing else.
pub const SCATTER_DEGREES: f32 = 3.0;

/// The most a throw at `power` of a whole one strays, in radians: nothing at
/// nothing, [`SCATTER_DEGREES`] at a whole throw, in a straight line.
pub fn scatter_radians(power: f32) -> f32 {
    let power = if power.is_finite() { power.clamp(0.0, 1.0) } else { 0.0 };
    SCATTER_DEGREES.to_radians() * power
}

/// `aim` turned off its line as a throw at `power` turns it: `out` (0..1)
/// is how far out to the edge of [`scatter_radians`], `round` (0..1) which
/// way round the line. Two numbers and not a generator, so that this stays
/// a rule both sides can be asked about and the dice stay the server's own
/// (`fight::throw` rolls them; the client never picks the angle).
///
/// **Even over the disc the cone cuts**, by the square root of `out`: a
/// stray a little off the line is as likely as a stray at the edge, per
/// area, which is what a hand shaking about a point looks like from behind.
/// An aim of no length comes back as it went, and `Flight::loose` refuses
/// it as it always did.
pub fn scattered(aim: (f32, f32, f32), power: f32, out: f32, round: f32) -> (f32, f32, f32) {
    let length = (aim.0 * aim.0 + aim.1 * aim.1 + aim.2 * aim.2).sqrt();
    if !length.is_finite() || length < 1e-6 {
        return aim;
    }
    let d = (aim.0 / length, aim.1 / length, aim.2 / length);
    let out = if out.is_finite() { out.clamp(0.0, 1.0) } else { 0.0 };
    let round = if round.is_finite() { round.clamp(0.0, 1.0) } else { 0.0 };
    let off = scatter_radians(power) * out.sqrt();
    let turn = round * std::f32::consts::TAU;
    // Two directions square to the aim and to each other: across it, by
    // the world's up (or by x, for a throw straight up or down), and over it.
    let cross = |a: (f32, f32, f32), b: (f32, f32, f32)| (a.1 * b.2 - a.2 * b.1, a.2 * b.0 - a.0 * b.2, a.0 * b.1 - a.1 * b.0);
    let unit = |v: (f32, f32, f32)| {
        let l = (v.0 * v.0 + v.1 * v.1 + v.2 * v.2).sqrt();
        (v.0 / l, v.1 / l, v.2 / l)
    };
    let across = if d.1.abs() > 0.99 { unit(cross(d, (1.0, 0.0, 0.0))) } else { unit(cross(d, (0.0, 1.0, 0.0))) };
    let over = cross(across, d);
    let (s, c) = off.sin_cos();
    let (ts, tc) = turn.sin_cos();
    let side = (across.0 * tc + over.0 * ts, across.1 * tc + over.1 * ts, across.2 * tc + over.2 * ts);
    (
        (d.0 * c + side.0 * s) * length,
        (d.1 * c + side.1 * s) * length,
        (d.2 * c + side.2 * s) * length,
    )
}

/// What a throw of one thing is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Throw {
    /// What it weighs, in the pack's kilograms.
    pub weight: f32,
    /// Blocks a second it leaves the hand at.
    pub speed: f32,
    /// Radians a second it turns over in the air as it leaves the hand
    /// ([`TURNS_PER_BLOCK`] at its speed) -- only drawn.
    pub spin: f32,
}

/// Whether this can be thrown, and how.
///
/// **Speed falls with weight, and not in proportion**: the arm is part of
/// what is thrown ([`ARM_KG`]), so a pebble leaves at about twenty blocks a
/// second and carries twenty-five, a bone at seventeen, a stick at eleven
/// and a half -- nine blocks of reach -- and a hammer at ten. The momentum
/// still grows with the weight, which is what makes the heavy throw the
/// hard one.
pub fn throwable(id: BlockId) -> Option<Throw> {
    use crate::blocks::{definition, Matter, Shape};
    use crate::types as t;
    let def = definition(id);
    if def.shape == Shape::Cube || def.shape == Shape::Cross || def.matter != Matter::Solid || def.container {
        return None;
    }
    if crate::arms::is_arrow(id) || t::block_kind(id) == t::BLOCK_TORCH_LIT || t::is_passing_state(id) {
        return None;
    }
    let weight = t::block_weight(id);
    if !weight.is_finite() || weight <= 0.0 || weight > MOST_THROWN_KG {
        return None;
    }
    // **A spear is thrown along itself**: at the arm's whole speed, and not
    // turning over (see `SPEAR_SPEED`).
    if t::is_weapon(id) {
        return Some(Throw { weight, speed: SPEAR_SPEED, spin: 0.0 });
    }
    let speed = ARM_SPEED / (1.0 + weight / ARM_KG).sqrt();
    Some(Throw { weight, speed, spin: speed * TURNS_PER_BLOCK })
}

/// The slowest a blade can arrive at and still stand in what it hit, in
/// blocks a second.
///
/// **Seven**: a knife thrown hard goes at twenty and an axe at eleven, so a
/// whole throw sticks either one, a hold of half a second sticks a knife but
/// not yet an axe, and what is lobbed or let go at the feet (the weakest
/// throw is two and a half) falls over and lies where it fell, as every
/// throw did before.
pub const STICKS_AT: f32 = 7.0;

/// Whether this is a blade that can stand in what it was thrown at: the
/// knives and the axes, of every age -- and the spears.
///
/// **A spear sticks by the knife's rule**, argued with its own numbers: from
/// a whole throw it arrives at about twenty-one blocks a second even at its
/// furthest ([`SPEAR_SPEED`]), three times [`STICKS_AT`], so a spear thrown
/// meaning it goes in, and one let fall at the feet or tossed off a hold of
/// under a fifth of a second does not. Into wood, earth, sand, snow and
/// turf, standing at the angle it came down at; off stone, ringing, to lie
/// at its foot. A spear left standing in a meadow is a mark of where the
/// throw came down that can be seen from where it was thrown, which is what
/// walking out to it wants.
///
/// Rejected, for the spear:
///
/// * **Lodging in an animal and going with it**, as an arrow does
///   (`Where::InAnimal` on the server). Two metres of haft carried by a
///   running deer through trees and over the ground would have to be stopped
///   by every trunk it passed, and posed and lit as a thing of its own, for
///   a hunt that comes to the same: the deer is hurt and the spear is where
///   the deer was struck. It falls there.
/// * **Never sticking**, as before: a spear that came back off the turf it
///   was thrown into and lay flat was the one thing about a thrown spear the
///   eye knew to be wrong.
///
/// Not the hammers, which have no point to go in with.
pub fn is_stuck_blade(id: BlockId) -> bool {
    use crate::types as t;
    t::is_weapon(id)
        || matches!(
        t::block_kind(id),
        t::BLOCK_FLINT_KNIFE
            | t::BLOCK_COPPER_KNIFE
            | t::BLOCK_BRONZE_KNIFE
            | t::BLOCK_IRON_KNIFE
            | t::BLOCK_STONE_AXE
            | t::BLOCK_COPPER_AXE
            | t::BLOCK_BRONZE_AXE
            | t::BLOCK_IRON_AXE
    )
}

/// Whether a thrown `id` arriving at `speed` stands in what it met, `hard`
/// being stone, ore and brick (the arrow's own distinction,
/// `arrows::into_what`). See the note on blades above.
pub fn sticks(id: BlockId, hard: bool, speed: f32) -> bool {
    !hard && speed.is_finite() && speed >= STICKS_AT && is_stuck_blade(id) && throwable(id).is_some()
}

/// [`sticks`] asked of the block it met: stone and what is worked as stone
/// (`blocks::Work::Stone`) is hard, everything else is something a blade
/// bites. **The one place that says so**, for the server that decides and
/// the client that draws the throw ahead of it -- two copies of "which blocks
/// are hard" would be a knife that sticks on this side of the wire and rings
/// off on the other.
pub fn sticks_into(id: BlockId, hit: BlockId, speed: f32) -> bool {
    // **Not into a hive**: a knife that went into the comb would be a stuck
    // thing in a block that is itself the thing struck, and what a hit on a hive
    // does (`bees::thrown_at`) is the hit's, not the blade's. It falls at the
    // foot of the tree, like anything thrown at one.
    !crate::bees::is_hive(hit) && sticks(id, crate::blocks::definition(hit).work == crate::blocks::Work::Stone, speed)
}

/// **Where a blade that stuck in `cell` is**: carried on from the cell's wall,
/// where the flight stopped it (`archery::first_block`), to the wood the
/// block really has in it, and [`crate::archery::BITES_IN`] into that.
///
/// The flight stops at the cell's wall, and the wood was not there: a tree
/// thins as it rises (`types::branch_width`, fourteen sixteenths at the foot,
/// then twelve, then ten), so a knife thrown at a trunk above the first cell
/// went in a bite past the wall and stood up to three sixteenths off the bark
/// with daylight between ("доработай втыкание ножа в стволы ... чтобы не
/// висел в воздухе", 2026-10-30). The segment is walked through the block's
/// own boxes (`geometry::for_each_block_box_f64`, what a body collides with)
/// from a block back along the flight, so a full log answers its wall as
/// before. `None` when the line through the cell misses every box -- a throw
/// past a thin post's side -- and the blade has nothing to stick in.
pub fn stuck_point(
    at: (f64, f64, f64),
    heading: (f32, f32, f32),
    cell: (i32, i32, i32),
    block: BlockId,
    near: impl Fn(i32, i32, i32) -> BlockId,
) -> Option<(f64, f64, f64)> {
    let length = (heading.0 * heading.0 + heading.1 * heading.1 + heading.2 * heading.2).sqrt();
    if !length.is_finite() || length < 1e-6 {
        return None;
    }
    let d = (f64::from(heading.0 / length), f64::from(heading.1 / length), f64::from(heading.2 / length));
    // From a block back, past the wall, to two blocks on: the whole cell, from
    // any angle a throw can come at it.
    let from = (at.0 - d.0, at.1 - d.1, at.2 - d.2);
    let to = (at.0 + 2.0 * d.0, at.1 + 2.0 * d.1, at.2 + 2.0 * d.2);
    let mut first: Option<f32> = None;
    crate::geometry::for_each_block_box_f64(block, cell.0, cell.1, cell.2, near, |lo, hi| {
        let hit = crate::archery::segment_meets_box(from, to, (lo[0], lo[1], lo[2]), (hi[0], hi[1], hi[2]));
        if let Some(t) = hit {
            first = Some(first.map_or(t, |f| f.min(t)));
        }
    });
    let t = f64::from(first?) * 3.0;
    let bite = f64::from(crate::archery::BITES_IN);
    Some((from.0 + d.0 * (t + bite), from.1 + d.1 * (t + bite), from.2 + d.2 * (t + bite)))
}

/// What a thrown `id` arriving at `speed` takes off a body -- a person and
/// an animal alike, as a punch is.
///
/// **Never more than the same thing swung** (`combat::person_damage`): a
/// throw gives up the grip for the reach, and a thing that hit harder
/// thrown than held would make every knife a throwing knife and the arm a
/// worse weapon than the air. So a pebble at full speed is about a punch,
/// a bone or a knife a little under two, and a stick or a hammer the blow
/// it would have been in the hand.
///
/// **A soft thing hurts nobody**: a handful of berries, a cap, a hide --
/// what `combat::heft` calls a fist round something soft, and is not a tool
/// or a weapon either. By the momentum alone a berry at twenty-two blocks a
/// second was a point of health, which is a joke and not a throw.
pub fn thrown_damage(id: BlockId, speed: f32) -> f32 {
    if !speed.is_finite() || speed <= 0.0 || is_soft(id) {
        return 0.0;
    }
    let weight = crate::types::block_weight(id).max(0.0);
    let hit = THROWN_HIT * (weight * speed).sqrt();
    hit.min(crate::combat::person_damage(Some(id)))
}

/// What a thrown `id` arriving at `speed` takes off an **animal**: a spear's
/// thrust by [`THROWN_SPEAR_SHARE`] and by the share of a whole throw's speed
/// it still had, and for anything else what it takes off a person
/// ([`thrown_damage`]).
///
/// **A person still takes [`thrown_damage`] from a spear** -- three at most,
/// what the spear's thrust is to a person (`combat::person_damage`) and what a
/// flint arrow at full draw is (`arms::PERSON_SHARE`): the hunt's numbers are
/// the hunt's.
pub fn thrown_at_animal(id: BlockId, speed: f32) -> f32 {
    if !crate::types::is_weapon(id) {
        return thrown_damage(id, speed);
    }
    if !speed.is_finite() || speed <= 0.0 {
        return 0.0;
    }
    let thrust = crate::combat::MELEE_DAMAGE * crate::tools::SPEAR_THRUST * crate::tools::spear_head(id);
    thrust * THROWN_SPEAR_SHARE * (speed / SPEAR_SPEED).min(1.0)
}

/// Whether this is soft to a blow: nothing about it is a lump, a length, a
/// tool or a weapon. See [`thrown_damage`].
fn is_soft(id: BlockId) -> bool {
    crate::combat::heft(Some(id)) == crate::combat::Heft::Bare
        && crate::blocks::definition(id).tool.is_none()
        && !crate::types::is_weapon(id)
        && !crate::arms::is_club(id)
}

/// Where a thrown thing that met a block at `at`, going `velocity`, comes
/// to rest: [`BOUNCES_BACK`] back along the way it came.
///
/// Kept for a hit with no cell to go by. A hit on a block goes through
/// [`comes_to_rest_off`], which is what the server uses.
pub fn comes_to_rest(at: (f64, f64, f64), velocity: (f32, f32, f32)) -> (f64, f64, f64) {
    let (x, y, z) = velocity;
    let speed = (x * x + y * y + z * z).sqrt();
    if !speed.is_finite() || speed < 1e-4 {
        return at;
    }
    let back = BOUNCES_BACK / f64::from(speed);
    (at.0 - f64::from(x) * back, at.1 - f64::from(y) * back, at.2 - f64::from(z) * back)
}

/// **Where a thrown thing that met the block in `cell` comes to rest: off the
/// face it hit, not back along its flight.**
///
/// The flight stops [`crate::archery::BITES_IN`] inside the cell, and the old
/// rest went [`BOUNCES_BACK`] back along the way it came. Thrown up in a cave
/// so that it met a side wall at a graze, the way back was nearly straight
/// down and only a few hundredths away from the wall: the drop was left
/// inside the rock, the item physics pushed it out the only way it found --
/// up the wall -- and it slid into the ceiling and was gone ("бросал предметы
/// в пещере наверх ... скользили вверх и исчезали в блоках", 2026-10-30).
///
/// The face is the one the flight crossed into `cell`: the point where it
/// entered, the bite taken off, lies on one of the cell's six faces, and the
/// nearest one is it. The drop is put [`BOUNCES_BACK`] out along that face's
/// normal, in the air in front of it, and from there it falls as any drop.
pub fn comes_to_rest_off(at: (f64, f64, f64), velocity: (f32, f32, f32), cell: (i32, i32, i32)) -> (f64, f64, f64) {
    let Some((entry, axis, out)) = face_entered(at, velocity, cell) else {
        return comes_to_rest(at, velocity);
    };
    let lo = [f64::from(cell.0), f64::from(cell.1), f64::from(cell.2)];
    let mut rest = entry;
    // On the face exactly, then out along its normal.
    rest[axis] = if out < 0.0 { lo[axis] } else { lo[axis] + 1.0 } + out * BOUNCES_BACK;
    (rest[0], rest[1], rest[2])
}

/// The point a flight entered `cell` by, the bite taken off, and the face it
/// lies on: its axis, and which way out of the cell that face looks. `None`
/// for a flight with no speed to say where it came from.
fn face_entered(at: (f64, f64, f64), velocity: (f32, f32, f32), cell: (i32, i32, i32)) -> Option<([f64; 3], usize, f64)> {
    let (x, y, z) = velocity;
    let speed = (x * x + y * y + z * z).sqrt();
    if !speed.is_finite() || speed < 1e-4 {
        return None;
    }
    let bite = f64::from(crate::archery::BITES_IN) / f64::from(speed);
    let entry = [at.0 - f64::from(x) * bite, at.1 - f64::from(y) * bite, at.2 - f64::from(z) * bite];
    let lo = [f64::from(cell.0), f64::from(cell.1), f64::from(cell.2)];
    // The face nearest the entry point, and which way out of the cell it faces.
    let mut best = (f64::INFINITY, 0usize, 0.0f64);
    for axis in 0..3 {
        for (side, out) in [(lo[axis], -1.0), (lo[axis] + 1.0, 1.0)] {
            let gap = (entry[axis] - side).abs();
            if gap < best.0 {
                best = (gap, axis, out);
            }
        }
    }
    Some((entry, best.1, best.2))
}

/// **The velocity a thrown thing comes off the face it met with**
/// (`comes_to_rest_off` is where): the part square into the face turned
/// round and cut to the landing's rebound, and the part along it scrubbed by
/// the impulse of the blow -- the grip times what the face took out of the
/// square part -- down to nothing and never past it, and then cut again by
/// the tumble. All three are `landing::landing` of the thing thrown against
/// the block it met: a hide flops off a wall, an ingot rings off a rock.
///
/// **It used to come off with nothing**: a stick thrown at ten blocks a
/// second met the grass and was a stick lying still in the next tick, in
/// the air a hand off the ground it then fell straight down onto. A thing
/// that hits the ground at a slant does not stop where it hits -- it hops
/// and skids on in the way it was going -- and the owner saw the stop: "физика
/// приземления предмета странная и не реалистичная". The skid is the item
/// physics' (`items::step_one`), which takes the drop from here.
///
/// **The tumble is not decoration.** Without it a pebble thrown flat at
/// twenty blocks a second skidded seven blocks over the meadow after it came
/// down, a puck on ice, and a whole throw went three times as far as a
/// breathless one half as fast (`out_of_breath_a_throw_carries_half_as_far...`):
/// a skid grows with the square of the speed, the flight only with the speed.
///
/// Rejected: **a reflection with the same rebound on both parts.** A slant
/// throw then keeps four fifths of its speed along the ground, and a pebble
/// lobbed across a clearing rolls on past the far side of it; what the ground
/// takes from a slant blow is friction, which grows with how hard it was
/// struck, not a fixed share.
pub fn rebound_off(thrown: BlockId, met: BlockId, at: (f64, f64, f64), velocity: (f32, f32, f32), cell: (i32, i32, i32)) -> (f32, f32, f32) {
    let Some((_, axis, out)) = face_entered(at, velocity, cell) else {
        return (0.0, 0.0, 0.0);
    };
    let crate::landing::Landing { rebound, grip, tumble } = crate::landing::landing(thrown, met);
    let mut v = [velocity.0, velocity.1, velocity.2];
    // Into the face is against its outward normal.
    let into = (-v[axis] * out as f32).max(0.0);
    v[axis] = into * rebound * out as f32;
    let along = [0, 1, 2].map(|k| if k == axis { 0.0 } else { v[k] });
    let slide = along.iter().map(|s| s * s).sum::<f32>().sqrt();
    if slide > 1e-6 {
        let kept = tumble * (slide - grip * (1.0 + rebound) * into).max(0.0) / slide;
        for (k, s) in along.iter().enumerate() {
            if k != axis {
                v[k] = s * kept;
            }
        }
    }
    (v[0], v[1], v[2])
}

#[cfg(test)]
#[path = "throwing_tests.rs"]
mod tests;
