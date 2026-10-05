//! What carrying things costs.
//!
//! Shared because the two consequences of a load live on opposite sides
//! of the wire: the client slows the player down, and the server hurts
//! them harder when they land. If the two disagreed about what "heavy"
//! meant, a player would be punished for a load they were never shown.
//!
//! Everything here is a pure function of one number -- kilograms -- so
//! that number is the only thing that has to cross the network.

/// The heaviest load a player can move under at all, in kilograms. Past
/// it they stand where they are until something is put down.
///
/// **A hundred and ten, and the pace used to taper instead.** At ninety
/// kilograms the old rule was "slow", and past it the pace only fell
/// towards a floor of fifteen per cent that it reached at two hundred and
/// seventy -- so a player with a quarter of a tonne on their back still
/// walked home, at a crawl, and every load was one trip if they were
/// patient. A person does not carry a quarter of a tonne at any pace: it
/// is dragged, ridden, floated or left. Past this line the answer is the
/// horse's bags, the raft, or two trips -- which is the decision
/// weight was always meant to be.
pub const CARRY_CAPACITY_KG: f32 = 110.0;

/// What a player carries without noticing, in kilograms.
///
/// **Twenty-five: the tools, a day's food, a jug of water.** Below it
/// nothing is slower and nothing costs breath, because a player who felt
/// every stick they picked up would learn to leave sticks lying rather than
/// to plan a haul. Above it the penalties ramp up to their worst at
/// `CARRY_CAPACITY_KG`.
pub const FREE_CARRY_KG: f32 = 25.0;

/// The load past which there is no running and no jumping, in kilograms:
/// forty, a sack of grain on the shoulder.
///
/// Not a slower sprint. A sprint under a sack is a stumble, and a player
/// who could still hop onto a boulder under one would carry a quarry up a
/// cliff a block at a time -- the route the weight was supposed to make
/// them think about.
pub const WALK_ONLY_KG: f32 = 40.0;

/// The load past which a body moves in pulls, in kilograms: seventy, a
/// man's own weight on his back.
///
/// Under it a laden walk is slow and steady. Over it every step is paid
/// out of the breath at [`HAUL_DRAIN_PER_SECOND`], and when the breath is
/// gone the body stops and stands until enough has come back
/// ([`must_rest`]) -- a dozen paces, a rest, a dozen more. That is what
/// carrying a carcass out of a wood is, and it is why the second trip, or
/// the horse, starts to look cheap.
pub const STAGGER_KG: f32 = 70.0;

/// What each second of walking under a staggering load costs the breath,
/// in the client's stamina units (seconds of an unladen sprint), on top of
/// what the load costs anyway.
///
/// Two and a half: a full tank of twenty-two is eight seconds of walking at
/// the staggering pace -- a dozen and a half blocks -- and then the load is
/// set down until half the tank is back (`Stamina::haul`), eight seconds or
/// so, and the next pull is half as long. Four was tried first, with the
/// rest ending at the quarter of a tank an exhausted sprinter waits for:
/// two seconds of walking to every six of standing, a lockout with walking
/// drawn on it. Slower than this and the rest comes so seldom it reads as a
/// slow walk.
pub const HAUL_DRAIN_PER_SECOND: f32 = 2.5;

/// The stages of a load, in the order a player meets them.
///
/// **The stages are the mechanic, and the numbers inside them are not.**
/// A player does not feel "forty-three kilograms"; they feel that they can
/// no longer run. Every consequence -- the pace, the sprint, the jump, the
/// rest, the words on the pack page -- is read off the stage, so the five
/// cannot disagree with each other about where a line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Burden {
    /// Up to [`FREE_CARRY_KG`]: nothing is felt.
    Light,
    /// Up to [`WALK_ONLY_KG`]: slower, and the breath goes faster.
    Laden,
    /// Up to [`STAGGER_KG`]: a walk only -- no sprint, no jump.
    Heavy,
    /// Up to [`CARRY_CAPACITY_KG`]: a few steps, then a forced rest.
    Staggering,
    /// Past [`CARRY_CAPACITY_KG`]: cannot move until something is put down.
    Immovable,
}

/// Which stage a load is at. A weight that is not a number is no weight:
/// the derived rules never strand a player on a NaN.
pub fn burden(kilograms: f32) -> Burden {
    if !kilograms.is_finite() || kilograms <= FREE_CARRY_KG {
        Burden::Light
    } else if kilograms <= WALK_ONLY_KG {
        Burden::Laden
    } else if kilograms <= STAGGER_KG {
        Burden::Heavy
    } else if kilograms <= CARRY_CAPACITY_KG {
        Burden::Staggering
    } else {
        Burden::Immovable
    }
}

/// The pace at the top of each stage, as a fraction of an unladen walk:
/// a laden walk at forty is still most of a walk, a heavy one at seventy
/// two-thirds of it, and the last step before the line is half.
const PACE_AT_WALK_ONLY: f32 = 0.85;
const PACE_AT_STAGGER: f32 = 0.65;
const PACE_AT_CAPACITY: f32 = 0.5;

/// How much worse a landing is at a full load.
const MAX_FALL_MULTIPLIER: f32 = 2.0;

/// How loaded a player is, 0 (nothing felt) to 1 (at capacity).
///
/// Zero up to `FREE_CARRY_KG`, so every consequence that reads it -- the
/// breath, the landing, a climb -- starts where the load starts to be
/// felt. Saturates: past capacity the body does not move at all, which
/// `speed_scale` says, and nothing reads more than "full" here.
pub fn load_fraction(kilograms: f32) -> f32 {
    if !kilograms.is_finite() || kilograms <= FREE_CARRY_KG {
        return 0.0;
    }
    ((kilograms - FREE_CARRY_KG) / (CARRY_CAPACITY_KG - FREE_CARRY_KG)).clamp(0.0, 1.0)
}

/// Movement speed multiplier for a given weight: one when light, falling
/// through the stages, and **zero past capacity**.
///
/// Zero, where it used to be a floor of fifteen per cent "because a player
/// who cannot move cannot get anywhere to put anything down". They do not
/// need to get anywhere: dropping a stack is a keypress where they stand,
/// and the server says why they are stuck the moment they are
/// (`notice::Notice::TooHeavyToMove`). A floor was a quarter of a tonne
/// walked home.
pub fn speed_scale(kilograms: f32) -> f32 {
    let ramp = |from: f32, to: f32, lo: f32, hi: f32| {
        let t = ((kilograms - lo) / (hi - lo)).clamp(0.0, 1.0);
        from + (to - from) * t
    };
    match burden(kilograms) {
        Burden::Light => 1.0,
        Burden::Laden => ramp(1.0, PACE_AT_WALK_ONLY, FREE_CARRY_KG, WALK_ONLY_KG),
        Burden::Heavy => ramp(PACE_AT_WALK_ONLY, PACE_AT_STAGGER, WALK_ONLY_KG, STAGGER_KG),
        Burden::Staggering => ramp(PACE_AT_STAGGER, PACE_AT_CAPACITY, STAGGER_KG, CARRY_CAPACITY_KG),
        Burden::Immovable => 0.0,
    }
}

/// Whether a body under this load can run at all. See [`WALK_ONLY_KG`].
pub fn can_sprint(kilograms: f32) -> bool {
    burden(kilograms) <= Burden::Laden
}

/// Whether a body under this load can jump at all. See [`WALK_ONLY_KG`].
pub fn can_jump(kilograms: f32) -> bool {
    burden(kilograms) <= Burden::Laden
}

/// Whether a body under this load with this breath has to stand and rest.
///
/// Only a staggering one, and only while it is out of breath -- the
/// client's `Stamina::is_winded`, which clears once half the tank is back.
/// A heavy load that is merely slow never stops a player; a staggering one
/// stops them every dozen paces.
pub fn must_rest(kilograms: f32, out_of_breath: bool) -> bool {
    out_of_breath && burden(kilograms) == Burden::Staggering
}

/// Fall damage multiplier for a given weight.
///
/// Mass makes a landing worse, which is the other half of why weight is
/// worth tracking: it turns a heavy haul out of a deep mine into a route
/// choice rather than a straight drop down the shaft.
pub fn fall_multiplier(kilograms: f32) -> f32 {
    1.0 + (MAX_FALL_MULTIPLIER - 1.0) * load_fraction(kilograms)
}

/// The load at which a swimmer stops floating altogether, in kilograms.
///
/// **Forty-five kilos, and the number is the mechanic.** It was half of a
/// ninety-kilo capacity, and is kept where it was when the capacity moved:
/// what floats is a matter of the water, not of the walk. A
/// player with a pack of tools and a day's food floats and swims as
/// they always did; a player hauling three hundred kilograms of stone
/// out of a flooded shaft does not, and has to decide -- between the
/// stone and the far bank -- while the breath meter runs. That is the
/// decision the player asked for when they asked to sink under weight,
/// and it is one they can always undo, because dropping a stack is a
/// keypress.
pub const SWIM_SINK_KG: f32 = 45.0;

/// The load at which floating starts to suffer.
///
/// Eighteen, a fifth of the old capacity: below it nothing about the water has changed at
/// all, which keeps the ordinary swim -- across a river, into a lake --
/// exactly what it was.
pub const SWIM_FREE_KG: f32 = 18.0;

/// How much of the water's lift a player at this weight still gets,
/// 1 (bobs like a cork) to 0 (goes down like the stone they are
/// carrying).
///
/// A straight ramp between the two numbers above. Shared because both
/// sides need it and for the reason the whole file is shared: the
/// client is what makes the player sink and the server is what drowns
/// them for it, and a disagreement would be a death nobody could see
/// coming.
pub fn buoyancy(kilograms: f32) -> f32 {
    if !kilograms.is_finite() || kilograms <= SWIM_FREE_KG {
        return 1.0;
    }
    if kilograms >= SWIM_SINK_KG {
        return 0.0;
    }
    1.0 - (kilograms - SWIM_FREE_KG) / (SWIM_SINK_KG - SWIM_FREE_KG)
}

/// How much harder swimming is at this weight, as a multiplier on what
/// a stroke costs in nourishment.
///
/// One when light, three at the sinking line: swimming loaded is work,
/// and the bar going down is the game saying so before the breath
/// meter has to.
pub fn swim_effort(kilograms: f32) -> f32 {
    1.0 + 2.0 * (1.0 - buoyancy(kilograms))
}

/// The most weight the server will believe from a client.
///
/// Forty slots of the heaviest block at the largest stack size, with
/// room to spare. A client reporting more than this is either broken or
/// lying, and either way the number is not usable.
pub const MAX_BELIEVABLE_KG: f32 = 20_000.0;

/// Clamps a client-reported weight into something usable.
pub fn sanitize(kilograms: f32) -> f32 {
    if !kilograms.is_finite() || kilograms < 0.0 {
        return 0.0;
    }
    kilograms.min(MAX_BELIEVABLE_KG)
}

#[cfg(test)]
#[path = "load_tests.rs"]
mod tests;
