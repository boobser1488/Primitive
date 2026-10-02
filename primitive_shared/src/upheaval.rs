//! The ground moving on its own: a slope that slides, a roof that sags, a
//! shake that comes up out of the mountains. The rules both sides agree on;
//! the clocks and the blocks are the server's (`logic::upheaval` there).
//!
//! ## What the owner asked for
//!
//! > «Постепенное изменение ландшафта со временем (случайные оползни,
//! > просадки породы, землетрясения).»
//!
//! and the house rule that decides every argument about it: **a mechanic
//! should create a decision, not a chore** -- and certainly not a
//! punishment. A hill that falls on a house without a word is a world being
//! unfair to somebody who built in it. A hill that cracks at the crown,
//! drops pebbles and rustles for two game hours first, and that a row of
//! trees on it would have held, is a reason to choose where to build.
//!
//! ## Three events, one shape
//!
//! Every event here has the same three parts, and the parts are the whole
//! design:
//!
//! 1. **A cause a player can read before anything happens.** Long rain or a
//!    thaw for a slope ([`slide_risk`]); a span at the very edge of what
//!    holds for a roof ([`cave_risk`]); mountains and old faults for a quake
//!    ([`quake_chance`]).
//! 2. **A warning, always, and always first.** A cracked sod and a trickle
//!    of pebbles ([`SLIDE_LEAD_DAYS`]); dust off the ceiling and a creak
//!    ([`CAVE_LEAD_DAYS`]); a rumble and a tremor under the feet
//!    ([`QUAKE_LEAD_SECONDS`]). The server sends the warning again every few
//!    seconds while it stands, so a player who walks up late still sees it.
//! 3. **Something that would have stopped it.** Roots and stone set in a
//!    slope ([`Slope::roots`], [`Slope::anchors`]); a prop under a roof (the
//!    collapse rule's own `PROP_REACH`, unchanged); not building under a
//!    cliff at all.
//!
//! ## Dice, but dice a test can read
//!
//! `wildfire` refuses dice for a fire beside a wall, because "is my wall
//! safe" has to have an answer. An earthquake is not a wall: it is the one
//! thing in the game that is *supposed* to arrive unannounced by anything
//! but itself. So there are rolls here -- but **every roll is a hash of the
//! world's seed, the place and the hour** ([`roll`]), never a random number
//! generator's next value. Two servers given the same world, the same edits
//! and the same clock make the same slope slide in the same hour; a
//! scenario can say which; and the order the server happens to look at the
//! chunks in decides nothing.
//!
//! What the dice are rolled *against* is the world's state -- how soaked the
//! slope is, how wide the roof, whether a prop stands under it -- so a
//! player who changes the state changes the odds, and that is the whole of
//! what they can do about it.
//!
//! ## What a player's buildings risk
//!
//! Written down because it is the argument most likely to be reopened:
//!
//! * **Nothing a player built of built materials is ever moved or broken by
//!   an event directly.** A landslide moves loose earth -- dirt, turf,
//!   clay, sand and gravel -- whoever piled it; a rockfall lets go of the
//!   world's own rock at a cliff edge; a crack opens only through ground
//!   that is all the world's own. Planks, logs, cobble, brick and stone a
//!   player laid stay where they were laid.
//! * **But what moves can land on them.** The earth off a slope comes down
//!   the face and lies where it lands, against a wall, in a doorway, on a
//!   roof; and it lands on anybody standing there through the same crush
//!   path a cave roof does. That is the cost of building under a loose
//!   cliff: a day's digging out, or worse if you ignored two hours of
//!   pebbles.
//! * **A sagging roof is a dig nobody made**: the roof cell that goes goes
//!   exactly as if somebody had dug the cell under it, and the collapse rule
//!   that already decides what follows a dig decides what follows this.
//!   A floor of planks over the hole is judged as planks always were.
//!
//! Rejected: *buildings are immune*. A slope that slid round a house and
//! left it standing on a pillar of untouched turf would make the mechanic
//! scenery -- there would be no reason to build anywhere but under the
//! cliff. Rejected: *events destroy what they hit*. A quake that broke a
//! wall a player spent an evening on, with nothing they could have done,
//! is the world punishing them for having built.
//!
//! ## Unloaded ground waits
//!
//! An event happens only in loaded chunks, the same rule the wildfire and
//! the crops keep. It is not "caught up" when a chunk loads, deliberately:
//! a slope that slid while nobody was within a view's distance slid with no
//! warning anybody could have seen, and catching it up on arrival would be a
//! player walking home to a buried house and no chance to have stopped it.
//! The world beyond the players is held still, which is also what keeps the
//! cost of this proportional to where people are rather than to how much
//! world has ever been walked.

use serde::{Deserialize, Serialize};

// ---- how often ----

/// How often the ground moves on its own: a world setting, chosen on the
/// new-world form and written beside the seed.
///
/// Three steps rather than a slider, because what a player is choosing is
/// a kind of world, not a number: one where the ground never moves, one
/// where it moves rarely enough to be an event, and one where it moves as
/// often as real ground does on a human scale -- which, in a game where a
/// year is a weekend, is often enough to plan a life around.
///
/// **`Rare` by default**: the owner's choice, and the right one -- a
/// mechanic nobody has met yet should be met as a story and not as weather.
///
/// Serialised by name, for `worldgen::Preset`'s reason: a person reads
/// `world.toml`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Frequency {
    /// Nothing moves. No warnings either: a warning for an event that will
    /// not come is a lie.
    Off,
    #[default]
    Rare,
    /// Four times `Rare`.
    Lifelike,
}

impl Frequency {
    /// Every setting, in the order the form steps through them.
    pub const ALL: &'static [Frequency] = &[Frequency::Off, Frequency::Rare, Frequency::Lifelike];

    /// The multiplier every chance here is scaled by.
    ///
    /// Four for `Lifelike`, not ten: at ten a hilly world after a wet week
    /// is a world whose hills are always on the move, and the warnings stop
    /// being news. Four is a slide most wet weeks in the hills and a quake
    /// most years by the mountains.
    pub fn scale(self) -> f32 {
        match self {
            Frequency::Off => 0.0,
            Frequency::Rare => 1.0,
            Frequency::Lifelike => 4.0,
        }
    }

    /// What `world.toml` and `settings.toml` call it.
    pub fn name(self) -> &'static str {
        match self {
            Frequency::Off => "off",
            Frequency::Rare => "rare",
            Frequency::Lifelike => "lifelike",
        }
    }

    /// The setting a file or a command names. Case-insensitive.
    pub fn parse(name: &str) -> Option<Frequency> {
        Frequency::ALL.iter().copied().find(|f| name.trim().eq_ignore_ascii_case(f.name()))
    }

    /// The next one round, for a form that steps through them.
    pub fn step(self, delta: i32) -> Frequency {
        let count = Frequency::ALL.len() as i32;
        let at = Frequency::ALL.iter().position(|f| *f == self).unwrap_or(0) as i32;
        Frequency::ALL[(((at + delta) % count + count) % count) as usize]
    }
}

// ---- what is told ----

/// Which of the three.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Landslide,
    CaveIn,
    Quake,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Landslide => "landslide",
            Kind::CaveIn => "cave-in",
            Kind::Quake => "quake",
        }
    }

    /// How far away a player hears and sees it, in blocks.
    ///
    /// A slope's pebbles and rustle are a thing of the hillside, not the
    /// valley; a creak in a mine is a thing of the gallery. A quake is felt
    /// as far as [`QUAKE_FELT`] and is told by the server with the strength
    /// each listener feels, so this is its outer edge.
    pub fn heard_within(self) -> f32 {
        match self {
            Kind::Landslide => 64.0,
            Kind::CaveIn => 40.0,
            Kind::Quake => QUAKE_FELT,
        }
    }
}

/// Which half of the event a message is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Stage {
    /// The pebbles, the dust, the rumble: something is coming, here.
    Warning,
    /// It came.
    Event,
}

/// One thing the ground did, as a client is told it
/// (`ServerMessage::Upheaval`).
///
/// **The noise and the shaking only**, on `ServerMessage::Lightning`'s
/// terms: what the event did to the world -- the earth that moved, the roof
/// that fell, the crack -- arrives as ordinary block changes and falling
/// blocks through the paths every other edit takes. A client that missed
/// this misses a rumble and stays right about the world.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Told {
    pub kind: Kind,
    pub stage: Stage,
    /// Where: the crown of the slope, the roof cell, the epicentre.
    pub at: (f32, f32, f32),
    /// How hard this listener feels it, 0..1: the server works it out per
    /// listener from the distance, so two players at one quake are told
    /// one quake felt from two places -- and the same blocks move for both.
    pub strength: f32,
    /// How long the shaking lasts, in seconds; zero for what does not shake.
    pub seconds: f32,
    /// What it is made of: the earth on the slope, the rock of the roof.
    /// What the pebbles and the dust are drawn from and what the sound is.
    pub block: crate::types::BlockId,
}

// ---- dice ----

/// A number in `0..1` that is the same for the same seed, salt and place
/// at the same hour, and unrelated from one to the next.
///
/// SplitMix64's finaliser over the arguments, which is the cheapest thing
/// that passes for independent across neighbouring integers -- and
/// neighbouring integers are exactly what it is fed: adjacent chunks,
/// consecutive hours.
pub fn roll(seed: u32, salt: u32, a: i64, b: i64, c: i64) -> f32 {
    let mut h = u64::from(seed) ^ (u64::from(salt) << 32);
    for part in [a, b, c] {
        h = h.wrapping_add(0x9E37_79B9_7F4A_7C15).wrapping_add(part as u64);
        h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        h ^= h >> 31;
    }
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// The salts, one per question, so the slope's roll and the quake's roll
/// for the same place and hour are not the same number.
pub const SALT_SLIDE: u32 = 0x5117;
pub const SALT_CAVE: u32 = 0xCA7E;
pub const SALT_QUAKE: u32 = 0x9AE5;
pub const SALT_FAULT: u32 = 0xFA17;
pub const SALT_DETAIL: u32 = 0xDE7A;

/// How long one roll stands for, in world days: an hour of the world's
/// clock.
///
/// The hour, because it is the unit a warning is measured in: a slope gets
/// a roll an hour and two hours of warning, so a player who sees the
/// pebbles has the time it takes to walk home and back before the hill
/// goes. Shorter windows are more rolls for the same odds and nothing a
/// player could tell apart.
pub const WINDOW_DAYS: f32 = 1.0 / 24.0;

/// Which window a world time is in.
pub fn window(world_time: f32) -> i64 {
    if !world_time.is_finite() {
        return 0;
    }
    (f64::from(world_time) / f64::from(WINDOW_DAYS)).floor() as i64
}

// ---- the slope ----

/// What a stretch of hillside is, as far as sliding is concerned. The
/// server measures it (`logic::upheaval`); this decides what it means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Slope {
    /// How far the ground falls away below the crown, in blocks, within
    /// two columns of it. Nothing slides off a slope gentler than
    /// [`SLIDE_MIN_DROP`].
    pub drop: i32,
    /// Loose cells at the crown that could go: earth, turf, clay, sand,
    /// gravel, laid by the world or by anyone.
    pub loose: i32,
    /// Tree trunks rooted within [`ROOT_REACH`] of the crown. **The reason
    /// to leave the trees on a hillside**, and the reason a hillside
    /// stripped for timber is the one that slides.
    pub roots: i32,
    /// Stone, logs and stakes set into the slope within the same reach: a
    /// retaining course, a row of piles. Built things that bind earth.
    pub anchors: i32,
}

/// Nothing gentler than this slides: a drop of three blocks within two
/// columns is steeper than one in one, which is where loose earth stops
/// standing by itself in the real world too.
pub const SLIDE_MIN_DROP: i32 = 3;

/// How far from the crown roots and anchors count, in blocks, sideways.
///
/// Four: a tree's roots spread about as wide as its crown, and a crown
/// here is two or three blocks out from the trunk. Further and one tree
/// would hold a whole hillside; nearer and a tree had to stand on the very
/// lip to count, which is not where trees stand.
pub const ROOT_REACH: i32 = 4;

/// How soaked the ground has to be before anything slides, 0..1.
///
/// A third: the ground after an afternoon's rain. A shower does nothing;
/// what slides is a hillside after a wet day, and the warning comes while
/// it is still raining or just after -- which is when a player is indoors
/// looking at their walls anyway.
pub const SOAK_THRESHOLD: f32 = 0.35;

/// How likely this slope is to go in a window when it is rolled for, 0..1.
///
/// Steepness times wetness, divided by what holds it. **The divisor is the
/// mechanic**: a tree in reach takes away more than a third, two take away
/// more than half, and a slope with four trunks on it has a quarter of a
/// bare one's risk -- `trees_on_a_slope_hold_it`. A stone course or a row
/// of piles counts for more than a tree, because it was put there to hold
/// and a tree was not.
pub fn slide_risk(slope: &Slope, soak: f32) -> f32 {
    if slope.drop < SLIDE_MIN_DROP || slope.loose <= 0 || !soak.is_finite() || soak < SOAK_THRESHOLD {
        return 0.0;
    }
    let steep = ((slope.drop - SLIDE_MIN_DROP + 1) as f32 / 6.0).clamp(0.0, 1.0);
    let wet = ((soak - SOAK_THRESHOLD) / (1.0 - SOAK_THRESHOLD)).clamp(0.0, 1.0);
    let held = 1.0 + ROOT_HOLD * slope.roots.max(0) as f32 + ANCHOR_HOLD * slope.anchors.max(0) as f32;
    (steep * wet / held).clamp(0.0, 1.0)
}

/// What one trunk in reach divides a slope's risk by, beyond the first one.
pub const ROOT_HOLD: f32 = 0.6;
/// ...and one stone or pile set into it.
pub const ANCHOR_HOLD: f32 = 0.8;

/// The chance a loaded chunk rolls for its worst slope in one window, at
/// full risk and `Rare`.
///
/// One in a hundred and twenty-five. A soaked chunk of steep bare hillside
/// stays soaked for a dozen windows after a wet day, so it slides about one
/// wet day in ten on `Rare` -- and the chunk a player is looking at is one
/// of a few dozen like it within a view, which is a slide somewhere in the
/// hills most wet days and almost never on the one slope a player watches.
pub const SLIDE_PER_WINDOW: f32 = 0.008;

/// The chance a slope of this risk slides in a window, at this setting.
pub fn slide_chance(risk: f32, frequency: Frequency) -> f32 {
    (risk * SLIDE_PER_WINDOW * frequency.scale()).clamp(0.0, 1.0)
}

/// How long the cracked sod and the pebbles come before the slope goes, in
/// world days: two hours of the world's clock, two and a half minutes of
/// play at the default day. Long enough to walk out from under it and to
/// get a tree in; not so long that the warning is a thing to wait out.
pub const SLIDE_LEAD_DAYS: f32 = 2.0 / 24.0;

/// How fast the ground soaks under rain, per world day, as a share of what
/// it has left to take; a storm twice that.
pub const SOAK_PER_DAY: f32 = 4.0;
/// How fast it dries when the rain stops, per world day, as a share of
/// what it holds. Slower than it soaks: the hill stays dangerous for most
/// of a day after the rain.
pub const DRY_PER_DAY: f32 = 1.5;

/// The ground's wetness after `days` of this weather, from `soak`.
///
/// Exponential both ways, so a long rain saturates rather than overflowing
/// and a dry spell empties it gently rather than at once.
pub fn soak_after(soak: f32, weather: crate::weather::Weather, days: f32) -> f32 {
    let soak = if soak.is_finite() { soak.clamp(0.0, 1.0) } else { 0.0 };
    if !days.is_finite() || days <= 0.0 {
        return soak;
    }
    match weather {
        crate::weather::Weather::Clear => soak * (-DRY_PER_DAY * days).exp(),
        wet => {
            let rate = SOAK_PER_DAY * if wet == crate::weather::Weather::Storm { 2.0 } else { 1.0 };
            1.0 - (1.0 - soak) * (-rate * days).exp()
        }
    }
}

/// How soaked the ground is by the thaw, 0..1, in a place with this
/// generator temperature at this time of year.
///
/// **The spring thaw is the other half of the brief**, and it is a
/// property of the calendar and the place, not of the sky: the first days
/// of spring, wherever the winter laid snow, the ground is wet from below
/// whatever the weather. It peaks on the first day of the year and is gone
/// by [`THAW_DAYS`]. Ground that never saw snow has no thaw.
pub fn thaw_soak(climate_temperature: f32, world_time: f32) -> f32 {
    let midwinter = world_time - crate::season::day_of_year(world_time) + crate::season::MIDWINTER_DAY_OF_YEAR
        - crate::season::YEAR_DAYS;
    if !crate::season::falls_as_snow(climate_temperature, midwinter) {
        return 0.0;
    }
    let day = crate::season::day_of_year(world_time);
    if day >= THAW_DAYS {
        return 0.0;
    }
    THAW_SOAK * (1.0 - day / THAW_DAYS)
}

/// How long the thaw lasts, in days from the first of spring.
pub const THAW_DAYS: f32 = 5.0;
/// How wet the thaw makes the ground at its height.
pub const THAW_SOAK: f32 = 0.8;

// ---- the roof ----

/// How hard a roof is working, from how wide it is against what its rock
/// holds: `None` for a roof that will stand for ever.
///
/// `span` is the open run under it measured the short way across, as the
/// collapse rule measures it (`falling::span_under`), and `max_span` the
/// widest that rock holds the moment it is dug (`Looseness::max_span`).
///
/// **A span one short of the limit is for ever; the limit itself is not.**
/// That is the whole rule a player learns, and it is the collapse rule's
/// own number moved by one: a stone hall four wide stands the day it is
/// dug -- it always did -- and creaks within a few days; three wide stands
/// as long as the world does. Earth: two wide creaks, one wide is a tunnel.
/// A natural cavern, wider than anything holds, is strained hardest of all
/// -- but its roof is only ever let go by these rolls, which are slow.
pub fn roof_strain(span: i32, max_span: i32) -> Option<u8> {
    if span < max_span {
        None
    } else if span == max_span {
        Some(1)
    } else {
        Some(2)
    }
}

/// How likely a strained roof is to start sagging in a window when rolled
/// for, at `Rare`.
///
/// **A hall somebody dug is not a cavern the world made**, and the two are
/// rolled at different rates: a dug hall at the limit sags in about three
/// game days on `Rare`, so a player who digs one meets the dust in the
/// first week; the world's own caves have stood since the seed was drawn
/// and go a hundred times more slowly, so a cave-in in the wild is a thing
/// a player hears about rather than a thing that happens to every cave.
pub fn cave_risk(strain: u8, dug: bool) -> f32 {
    let strain = match strain {
        0 => return 0.0,
        1 => 0.5,
        _ => 1.0,
    };
    strain * if dug { CAVE_DUG_PER_WINDOW } else { CAVE_WILD_PER_WINDOW }
}

/// See [`cave_risk`]: one window in thirty-six for a dug hall at the limit,
/// which with the strain's half is three days of the world's clock.
pub const CAVE_DUG_PER_WINDOW: f32 = 1.0 / 36.0;
/// ...and the world's own caverns, a hundredth of that.
pub const CAVE_WILD_PER_WINDOW: f32 = 1.0 / 3600.0;

/// The chance a strained roof begins to sag in a window, at this setting.
pub fn cave_chance(strain: u8, dug: bool, frequency: Frequency) -> f32 {
    (cave_risk(strain, dug) * frequency.scale()).clamp(0.0, 1.0)
}

/// How long the dust comes off a sagging roof before it goes, in world
/// days: two hours, for the slope's reason -- long enough to fetch a prop.
pub const CAVE_LEAD_DAYS: f32 = 2.0 / 24.0;

// ---- the quake ----

/// The side of the square the world is cut into for quakes, in blocks.
///
/// Half a kilometre: a quake belongs to a country, not a hillside, and a
/// region this big is one range of hills or one plain.
pub const QUAKE_REGION: i32 = 512;

/// How far a quake is felt, in blocks from the epicentre. The strength
/// falls off to nothing at the edge.
pub const QUAKE_FELT: f32 = 192.0;

/// The chance a region shakes in one window, at `Rare`, if it is all
/// mountain and on a fault.
///
/// One in fifteen hundred. A year is nine hundred and sixty windows, so on
/// `Rare` a region of mountains on a fault shakes most years -- a few times
/// in a long game -- and a plain off any fault about once in forty-five.
/// Rare is the brief; `Lifelike` makes the mountains a place where the
/// ground is known to move.
pub const QUAKE_PER_WINDOW: f32 = 1.0 / 1500.0;

/// Is this region on a fault? A fifth of all regions are, by the seed.
///
/// **The other half of "near mountains and faults"**, and invisible until
/// the first quake -- after which the crack it left says so. Rejected: a
/// fault drawn by the generator, a line of broken ground a player could
/// read off the map. It would be honest and it would be terrain, and
/// terrain is the planet agent's; a fault that lives only in the odds is
/// one this module can own.
pub fn on_a_fault(seed: u32, region: (i32, i32)) -> bool {
    roll(seed, SALT_FAULT, i64::from(region.0), i64::from(region.1), 0) < 0.2
}

/// The chance a region shakes in a window, from how rugged it is (0..1,
/// the relief the server measures off the generator's heights) and
/// whether it is on a fault.
pub fn quake_chance(ruggedness: f32, fault: bool, frequency: Frequency) -> f32 {
    let rugged = if ruggedness.is_finite() { ruggedness.clamp(0.1, 1.0) } else { 0.1 };
    let fault = if fault { 1.0 } else { 0.35 };
    (QUAKE_PER_WINDOW * rugged * fault * frequency.scale()).clamp(0.0, 1.0)
}

/// A quake, as the dice drew it for a region and a window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quake {
    /// The column it is centred on.
    pub epicentre: (i32, i32),
    /// How hard, 0.3..1.
    pub magnitude: f32,
    /// Seconds of shaking at the epicentre.
    pub seconds: f32,
    /// Whether it opens a crack, and whether it lets a spring out.
    pub cracks: bool,
    pub spring: bool,
}

/// Where in the region a quake falls, how hard, and what it leaves -- all
/// from the dice, so a test can name them.
pub fn quake_of(seed: u32, region: (i32, i32), window: i64) -> Quake {
    let at = |n: i64| roll(seed, SALT_DETAIL, i64::from(region.0) * 7 + n, i64::from(region.1), window);
    let magnitude = 0.3 + 0.7 * at(1);
    Quake {
        epicentre: (
            region.0 * QUAKE_REGION + (at(2) * QUAKE_REGION as f32) as i32,
            region.1 * QUAKE_REGION + (at(3) * QUAKE_REGION as f32) as i32,
        ),
        magnitude,
        seconds: quake_seconds(magnitude),
        cracks: at(4) < 0.25 + 0.5 * magnitude,
        spring: at(5) < 0.3,
    }
}

/// How long a quake of this magnitude shakes, in seconds: three to seven.
/// "A few seconds, and the world is a little different" -- long enough to
/// be frightened in and not long enough to be bored in.
pub fn quake_seconds(magnitude: f32) -> f32 {
    3.0 + 4.0 * magnitude.clamp(0.0, 1.0)
}

/// How hard a quake of this magnitude is felt this far from its centre,
/// 0..1: full at the epicentre, nothing at [`QUAKE_FELT`].
pub fn felt(magnitude: f32, distance: f32) -> f32 {
    if !distance.is_finite() || distance >= QUAKE_FELT {
        return 0.0;
    }
    let t = 1.0 - (distance / QUAKE_FELT).max(0.0);
    (magnitude.clamp(0.0, 1.0) * t * t).clamp(0.0, 1.0)
}

/// How far from its centre a quake shakes rock loose, in blocks.
pub fn quake_reach(magnitude: f32) -> i32 {
    24 + (40.0 * magnitude.clamp(0.0, 1.0)) as i32
}

/// How long the rumble comes before the shake, in seconds of play.
///
/// **Real seconds, not the world's**, unlike the slope's two hours: a
/// foreshock is a thing a body feels and acts on at once -- step back from
/// the cliff, get out of the gallery -- and twelve seconds is enough to do
/// either. At the world's clock it would be an hour of rumbling, which is
/// not how the ground warns.
pub const QUAKE_LEAD_SECONDS: f32 = 12.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_place_and_hour_roll_the_same_number() {
        for i in 0..64 {
            assert_eq!(roll(7, SALT_SLIDE, i, -i, 3), roll(7, SALT_SLIDE, i, -i, 3));
        }
        // ...and a different seed, salt or hour is a different number.
        assert_ne!(roll(7, SALT_SLIDE, 1, 2, 3), roll(8, SALT_SLIDE, 1, 2, 3));
        assert_ne!(roll(7, SALT_SLIDE, 1, 2, 3), roll(7, SALT_CAVE, 1, 2, 3));
        assert_ne!(roll(7, SALT_SLIDE, 1, 2, 3), roll(7, SALT_SLIDE, 1, 2, 4));
    }

    #[test]
    fn the_rolls_are_spread_evenly_and_stay_below_one() {
        // A dice that leaned would make every chance here a different one
        // from the number written beside it.
        let n = 20_000;
        let mut below_a_tenth = 0;
        let mut sum = 0.0;
        for i in 0..n {
            let r = roll(1234, SALT_QUAKE, i, i / 7, i % 13);
            assert!((0.0..1.0).contains(&r), "{r}");
            sum += r;
            if r < 0.1 {
                below_a_tenth += 1;
            }
        }
        let mean = sum / n as f32;
        assert!((mean - 0.5).abs() < 0.02, "the mean roll is {mean}");
        let share = below_a_tenth as f32 / n as f32;
        assert!((share - 0.1).abs() < 0.01, "{share} of rolls fell under a tenth");
    }

    /// A steep bare slope, soaked.
    const BARE: Slope = Slope { drop: 8, loose: 9, roots: 0, anchors: 0 };

    #[test]
    fn trees_on_a_slope_hold_it() {
        // The brief's own sentence: roots hold the earth, so the trees on a
        // hillside are worth leaving.
        let bare = slide_risk(&BARE, 1.0);
        assert!(bare > 0.9, "a steep bare soaked slope is at {bare}");
        let mut last = bare;
        for roots in 1..=4 {
            let wooded = slide_risk(&Slope { roots, ..BARE }, 1.0);
            assert!(wooded < last, "{roots} trees did not lower the risk below {last}");
            last = wooded;
        }
        assert!(last < bare * 0.3, "four trees left {last} of {bare}");
        // ...and stone set in it holds better than a tree, being put there
        // to hold.
        assert!(slide_risk(&Slope { anchors: 1, ..BARE }, 1.0) < slide_risk(&Slope { roots: 1, ..BARE }, 1.0));
    }

    #[test]
    fn a_dry_or_gentle_slope_does_not_slide() {
        assert_eq!(slide_risk(&BARE, SOAK_THRESHOLD - 0.01), 0.0, "a dry slope slid");
        assert_eq!(slide_risk(&Slope { drop: SLIDE_MIN_DROP - 1, ..BARE }, 1.0), 0.0, "a gentle slope slid");
        assert_eq!(slide_risk(&Slope { loose: 0, ..BARE }, 1.0), 0.0, "bare rock slid");
        assert_eq!(slide_chance(1.0, Frequency::Off), 0.0, "a world set to off moved");
    }

    #[test]
    fn rain_soaks_the_ground_and_the_sun_dries_it_more_slowly() {
        use crate::weather::Weather;
        let wet = soak_after(0.0, Weather::Rain, 0.5);
        assert!(wet > SOAK_THRESHOLD, "half a day of rain left the ground at {wet}");
        assert!(soak_after(0.0, Weather::Storm, 0.5) > wet, "a storm soaked no harder than rain");
        // The hill is still dangerous for a while after.
        let after = soak_after(wet, Weather::Clear, 0.25);
        assert!(after > SOAK_THRESHOLD, "a quarter of a day dried the hill to {after}");
        assert!(soak_after(wet, Weather::Clear, 3.0) < SOAK_THRESHOLD, "three dry days left the hill soaked");
        // Never past full, never below empty, whatever the clock does.
        assert!(soak_after(1.0, Weather::Storm, 100.0) <= 1.0);
        assert_eq!(soak_after(0.5, Weather::Rain, -3.0), 0.5);
    }

    #[test]
    fn the_thaw_wets_the_snowy_country_in_the_first_days_of_spring_only() {
        let cold = 0.1;
        let warm = 0.8;
        // World time of the first day of spring of the second year.
        let spring = crate::season::YEAR_DAYS - crate::season::WORLD_OPENS_ON_DAY + 0.5;
        assert!(thaw_soak(cold, spring) > SOAK_THRESHOLD, "the thaw did not soak the snowy country");
        assert_eq!(thaw_soak(warm, spring), 0.0, "the thaw soaked country that never saw snow");
        assert_eq!(thaw_soak(cold, spring + THAW_DAYS + 1.0), 0.0, "the thaw lasted into summer");
    }

    #[test]
    fn a_span_one_short_of_the_limit_stands_for_ever() {
        // Stone holds four the moment it is dug (`Looseness::max_span`).
        assert_eq!(roof_strain(3, 4), None);
        assert_eq!(roof_strain(4, 4), Some(1));
        assert_eq!(roof_strain(9, 4), Some(2));
        assert_eq!(cave_chance(0, true, Frequency::Lifelike), 0.0);
        // A hall a player dug sags far sooner than the world's own caves.
        assert!(cave_risk(1, true) > cave_risk(2, false) * 10.0);
        assert_eq!(cave_chance(2, true, Frequency::Off), 0.0);
    }

    #[test]
    fn quakes_come_where_the_ground_is_rugged_and_faulted() {
        let plain = quake_chance(0.1, false, Frequency::Rare);
        let range = quake_chance(1.0, true, Frequency::Rare);
        assert!(range > plain * 10.0, "the mountains on a fault shake {range}, the plain {plain}");
        assert_eq!(quake_chance(1.0, true, Frequency::Off), 0.0);
        assert!(quake_chance(1.0, true, Frequency::Lifelike) > range);
    }

    #[test]
    fn a_quake_is_strongest_at_its_centre_and_lands_in_its_region() {
        let quake = quake_of(42, (3, -2), 900);
        assert_eq!(quake, quake_of(42, (3, -2), 900), "the same quake drew two ways");
        assert!((0.3..=1.0).contains(&quake.magnitude));
        assert!((3 * QUAKE_REGION..4 * QUAKE_REGION).contains(&quake.epicentre.0));
        assert!((-2 * QUAKE_REGION..-QUAKE_REGION).contains(&quake.epicentre.1));
        assert!(felt(1.0, 0.0) > felt(1.0, 50.0));
        assert!(felt(1.0, 50.0) > felt(1.0, 150.0));
        assert_eq!(felt(1.0, QUAKE_FELT), 0.0);
        assert!((3.0..=7.0).contains(&quake.seconds));
    }

    #[test]
    fn the_setting_reads_back_and_steps_round() {
        for f in Frequency::ALL {
            assert_eq!(Frequency::parse(f.name()), Some(*f));
        }
        assert_eq!(Frequency::default(), Frequency::Rare);
        assert_eq!(Frequency::Lifelike.step(1), Frequency::Off);
        assert_eq!(Frequency::Off.step(-1), Frequency::Lifelike);
        assert_eq!(Frequency::parse("sometimes"), None);
    }
}
