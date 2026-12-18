//! How cold it is *where a particular player is standing*.
//!
//! ## The one question this module answers
//!
//! [`primitive_shared::body`] knows what being cold does to a person and
//! how fast it happens. It deliberately does not know how cold it is,
//! because that is a question about the world -- the biome, the hour of
//! the day, the time of year, whether it is raining, whether there is a
//! fire two blocks away, whether the player is in a lake, and whether
//! there is a roof over them and walls round them. Every one of those
//! is the server's to answer, and this is where they are added up.
//!
//! ## Why the answer is a sample and not a subscription
//!
//! Temperature is the sort of mechanic that invites a per-frame check
//! per player: what biome, what light, what is nearby. That is exactly
//! the shape the rest of this server avoids, and the reason is the
//! arithmetic -- a hundred players at twenty ticks a second is two
//! thousand of those a second, each of which reads a dozen cells and
//! walks a fire map.
//!
//! So the world's contribution to a player's temperature is worked out
//! on a **slow interval** ([`SAMPLE_INTERVAL_SECS`]) and held between
//! samples, while the *body* keeps drifting toward it every tick. That
//! is not a cheat: the body's time constant is minutes (see
//! `body::BASE_ADJUST_PER_SECOND`), so a world sampled twice a second is
//! sampled roughly two hundred times per meaningful change in the thing
//! it drives. A player who runs from a fire into a snowdrift feels it
//! within half a second, which is well under the time it takes to
//! matter.
//!
//! The sample itself is also cheap by construction: one climate lookup
//! (which the generator has cached per column anyway), one block read at
//! the feet, one at the head, a short walk up for the sky, four short
//! walks sideways for the walls, and one pass over the fires already
//! within range.
//!
//! ## What the numbers mean
//!
//! Everything here is in the degrees `body` uses. The pieces are
//! deliberately *additive* rather than multiplicative, because a player
//! has to be able to reason about them: a fire is worth so many degrees,
//! night takes so many off, rain takes so many more. A product of six
//! factors is a number nobody can predict the sign of.
//!
//! ## The two answers to the cold, and which question each answers
//!
//! **Shelter answers the night. Fire answers the season.** A roof and
//! walls take most of the day/night swing away, because that swing is
//! the sky pulling heat out of the ground and out of you, and a ceiling
//! is between you and the sky. They take nothing off the *season*,
//! because a season is the air itself being colder, and a hut full of
//! winter air is a cold hut -- anyone who has stood in an unheated
//! house in January knows this. What warms the air in a hut is a fire,
//! and a fire in a room warms the room (`HEARTH_ROOM_SHARE`) where the
//! same fire in the open warms the yard of ground round it and nothing
//! further. So: a summer night is survivable under a roof, an autumn
//! night wants walls, a winter night wants a fire behind them, and the
//! player who has all three has *built* their way out of the cold.
//! That is the progression the mechanic exists to create.
//!
//! ## ...and what kind of room
//!
//! For a player, "walls" is more than a count now. The sampler hands in
//! the room they stand in ([`Indoors`], found by `logic::shelters`), and a
//! room's material decides how much of the night it keeps out, a doorway
//! into the wind lets the night back in and blows the fire out of the
//! air, a smoke hole lets part of the hearth's warmth go with the smoke,
//! and the walls hold a dead fire's heat for as long as their mass lets
//! them. See `primitive_shared::shelter` for the rules and the decisions
//! each is for. Everything else that asks about warmth -- a rack, a lake,
//! a larder -- is asked without a room ([`Ambient::of`]) and gets the old
//! count, which is right for them: a hide on a rack does not care which
//! way the door faces, and a walk per rack would be a flood fill per
//! item in every cellar.

use std::sync::Arc;

use primitive_shared::body;
use primitive_shared::raft::Wind;
use primitive_shared::season;
use primitive_shared::shelter::{Reading, Room};
use primitive_shared::types::{blocks_the_sky, CHUNK_SIZE_Y};
use primitive_shared::weather::Weather;

use crate::logic::fire::Fires;
use crate::logic::world::World;

/// How often the world is sampled for one player.
///
/// Twice a second. See the note above for why that is not a compromise.
pub const SAMPLE_INTERVAL_SECS: f32 = 0.5;

/// The temperature of a biome at its most comfortable -- noon, clear
/// sky, sea level, the day the world opened.
///
/// Read off the generator's own climate field rather than off the biome
/// *name*, for the reason the mesher tints foliage from the field: a
/// biome is a classification with edges, and a temperature that stepped
/// at a biome boundary would put a wall of cold across the ground
/// exactly where the player is looking. The field underneath is smooth.
pub const HOTTEST_C: f32 = 44.0;
pub const COLDEST_C: f32 = -12.0;

/// How much colder the middle of the night is than noon.
///
/// A real diurnal range, which is what makes a desert a *desert*: baking
/// by day and freezing by night is the thing about one that kills
/// people, and a game that models only the heat has modelled the
/// postcard.
pub const NIGHT_DROP_C: f32 = 17.0;

/// ...and how much of that a humid place is spared.
///
/// Water holds heat. A swamp barely cools off overnight and a desert
/// loses everything it gained, which is one field of the generator's
/// doing something a second time and costs nothing.
pub const HUMIDITY_EVENS_OUT: f32 = 0.6;

/// How much colder the hours before dawn are than the cosine says.
///
/// **The cosine alone made the night a non-event**, and that is what
/// "make the night cold enough that a house or a fire is mandatory"
/// was about. With a seventeen-degree swing damped by humidity, the
/// starting meadow bottomed out at four degrees at midnight -- sixteen
/// on the skin, cold enough to shiver and never cold enough to matter
/// -- and a player could sleep in the open every night of the year at
/// the cost of a little food. The body's own clock is the reason: it
/// closes the gap to the air over five minutes (`body::BASE_ADJUST`),
/// and a night is seven and a half, so the air has to be *well* below
/// the skin's danger line for long enough that the body gets there.
///
/// A real night is not a cosine either. The ground radiates all night
/// long and the coldest hour is the one before sunrise, not midnight;
/// this term is that radiation, shaped so it is nothing at dusk and
/// all of itself at dawn (see `pre_dawn_chill`). Ten degrees, on top
/// of the swing, puts the starting meadow at about zero before dawn --
/// twelve on bare skin, the edge of the line where the cold starts to
/// cost health -- so with no season on it a night in the open is a
/// *warning* (skin at seventeen by sunrise: Cold, hunger running at
/// double, no blood) and in midwinter the same night, ten degrees
/// lower again, kills a healthy player where they lie. The season is
/// what turns the warning into the verdict, which is the order those
/// two should come in. Measured, not estimated: the numbers are the
/// simulated nights in the tests at the end of this file, run through
/// the real body model at the default clock.
///
/// **Not damped by humidity, deliberately**, although in life it would
/// be. The swing already is, and a second damping on the same field
/// would let a swamp off the night entirely; the pre-dawn hour is cold
/// everywhere, which is what everyone who has slept outside knows.
pub const PRE_DAWN_CHILL_C: f32 = 10.0;

/// How much of the day the pre-dawn chill takes to lift after sunrise,
/// as a fraction of a full day.
///
/// A fifth of a day is a little under five hours of game time -- gone
/// by mid-morning. Without a thaw the term would vanish at the instant
/// of sunrise, and a step of ten degrees at 06:00 is a wall a player
/// can feel and cannot explain.
pub const MORNING_THAW: f32 = 0.2;

/// How much the rain takes off.
pub const RAIN_CHILL_C: f32 = 5.0;

/// **How hard falling snow wets a body, against rain**, at or under
/// [`DRY_SNOW_C`]: next to nothing. Dry snow at a frost lands on a coat as
/// powder and is shaken off it; what it leaves is a damp collar after an
/// hour, not a soaking after five seconds.
///
/// It was rain's, whole: "snow and rain both wet", so a snowfall soaked a
/// player through in the time rain does, a soaked coat keeps nothing out
/// (`body::felt_ambient`), and in the owner's world a hungry player was
/// downed by the cold a minute or so into the first snowfall of a winter --
/// the season's whole decision (go out in the snow or not) answered by a
/// number nobody could see. Rejected: **no wetting at all from snow.** Snow
/// that melts on a body is water, and a coat is wet after a fall of wet snow
/// or a snowfall stood in by a fire ([`WET_SNOW_SOAKS`]).
pub const DRY_SNOW_SOAKS: f32 = 0.004;

/// ...and at or over [`WET_SNOW_C`]: wet snow, which melts as it lands --
/// soaks, but slower than rain, being less water on the same coat.
pub const WET_SNOW_SOAKS: f32 = 0.6;

/// The air, in degrees, at and under which falling snow is dry.
pub const DRY_SNOW_C: f32 = -2.0;

/// ...and at and over which it is wet snow, melting where it lands. A fire's
/// warmth counts (`Ambient::of`): a snowfall over a campfire melts on
/// whoever sits at it.
pub const WET_SNOW_C: f32 = 2.0;

/// **How hard snow falling in air this warm wets a body**, against rain: from
/// [`DRY_SNOW_SOAKS`] to [`WET_SNOW_SOAKS`] across [`DRY_SNOW_C`] to
/// [`WET_SNOW_C`], in a straight line -- the wet snow of a thaw is the dry
/// snow of a frost with the water coming into it a degree at a time.
pub fn snow_soaks(air_c: f32) -> f32 {
    if !air_c.is_finite() {
        return DRY_SNOW_SOAKS;
    }
    let wet = ((air_c - DRY_SNOW_C) / (WET_SNOW_C - DRY_SNOW_C)).clamp(0.0, 1.0);
    DRY_SNOW_SOAKS + (WET_SNOW_SOAKS - DRY_SNOW_SOAKS) * wet
}
/// ...and a storm, which is the rain plus the wind.
pub const STORM_CHILL_C: f32 = 11.0;

/// How much colder it is under water.
///
/// Swimming is the fastest way to get cold in this game, which is what
/// it is in life. Applied as a floor rather than an offset -- see
/// [`Ambient::of`] -- because a lake in a desert is not a hot lake.
pub const WATER_C: f32 = 12.0;

/// ...and how much of a soaking a swimmer gets, per second in the water.
pub const WETTING_PER_SECOND: f32 = 0.6;

/// How wet wading gets a body, at most: the legs, and not the rest.
///
/// **Wading was swimming.** The water test was the feet's cell, so a player
/// crossing a ford ankle-deep came out as soaked as one who swam the lake,
/// and the ford -- the reason to walk upstream -- was worth nothing. A body
/// with its head and chest out of the water is wet to the knees: a third of
/// the coat's warmth gone (`body::felt_ambient`), not all of it, and the pack
/// on its back dry (`wet::pack_weather`).
pub const WADING_WETNESS: f32 = 0.35;
/// How fast a player dries off out of the rain, per second.
///
/// Much slower than getting wet, which is both true and the point: a
/// dunk is a decision with a tail on it rather than a state you shrug
/// off by climbing out.
pub const DRYING_PER_SECOND: f32 = 0.045;

/// How much faster than that a wet player dries in hot, dry air, at most.
///
/// Once as fast again: a soaking that lasts twenty seconds in a meadow
/// lasts about twelve in the open desert at noon. Scaled down by the
/// humidity, because what dries a shirt is air with room in it for the
/// water, and a swamp at thirty degrees has none.
///
/// **This works against the river, and that is right.** The lasting
/// good of a dip in hot country is the dip itself -- water takes heat off
/// a body three times as fast as air (`body::WATER_ADJUST_FACTOR`) -- and
/// the wet shirt afterwards (`body::WET_COOLING_C`) is the minute after
/// it, not a way to cross a desert. A soaking that lasted in the heat
/// would make a bucket of water a coat of shade, and nobody would ever
/// need to plan around the noon.
pub const HEAT_DRYING: f32 = 1.0;

/// ...and how many degrees above [`SUN_FROM_C`], sun included, it takes
/// to dry at the whole of [`HEAT_DRYING`].
pub const HEAT_DRYING_SPAN_C: f32 = 20.0;

/// How many degrees the noon sun adds on bare skin under a clear sky, in
/// hot country.
///
/// **Heat was modelled and never bit.** The air here peaks at 44 in the
/// hottest desert, a bare body heads for the air, and so a desert at noon
/// was Warm at worst: nothing about hot country asked anything of a
/// player -- no shade to find, no hour to wait out, no shirt worth
/// weaving. What was missing is the sun. The air is what a thermometer in
/// the shade reads, and nobody crossing a desert is standing in the shade.
///
/// Fourteen, chosen by running the body model through a clear day from
/// sunrise, standing still, on a day whose noon the season puts two
/// degrees warm (the tests' `no_offset_day`). Measured, not estimated --
/// the desert and savanna tests below are these rows:
///
/// ```text
///                          noon air  heading for  what the day does
/// hot desert (0.90, 0.10)    40.4       54.4      Warm 09:47, heatstroke
///                                                 11:26, dead by afternoon
///   ...under a roof          40.4       40.4      peaks 39.1, Warm, unhurt
///   ...in full cloth         40.4       40.1      peaks 38.0, unhurt
///   ...in full wool          40.4       56.2      heatstroke 11:05, dead
///   ...midsummer, in shade   44.4       44.4      peaks 43.1, unhurt
/// savanna (0.72, 0.55)       30.3       44.3      peaks 40.8, Warm, unhurt
///   ...in cloth              30.3       34.0      peaks 32.6
///   ...midsummer             34.3       48.3      peaks 44.7
/// the test meadow            18.8       18.8      no sun to speak of
/// ```
///
/// The desert's verdict is the whole day stood in the open; a player who
/// walks into shade when the strip says "heatstroke" is out of the damage
/// in twenty seconds (`body`'s
/// `the_sun_arrives_faster_than_the_cold_and_crossing_it_is_still_free`). That is the decision the number exists for: travel in the
/// morning and the evening, rest under a tree at noon, carry water, wear
/// cloth -- each of those is worth one band on the gauge.
///
/// **Straight down, deliberately.** A sun that came in at the hour's
/// angle would cast a tree's shadow west in the morning and east in the
/// afternoon, which is true and is a shade a player cannot find by
/// looking up; "stand under something" is the rule a person can act on,
/// and at noon, when the sun matters, it is also the truth.
pub const SUN_C: f32 = 14.0;

/// The air temperature below which the sun adds nothing.
///
/// **The same sun shines on the meadow, and the meadow is pleasant.** What
/// makes a desert sun dangerous is that the body has nowhere left to put
/// the heat -- the air is already nearly as warm as the skin -- so the sun
/// is scaled by how hot the air already is rather than laid on
/// everywhere. From nothing at twenty-one degrees to all of it at
/// twenty-nine ([`SUN_RAMP_C`]), which is hot country and nowhere else, and
/// which leaves the test meadow's midsummer noon (24.8) with under seven
/// degrees of sun: bare skin heading for 31.5, inside the comfortable
/// band -- the promise `a_temperate_day_is_still_comfortable_in_nothing_but_skin`
/// keeps.
///
/// Rejected: a sun by biome name. A biome is a classification with edges,
/// and a sun that switched on at the savanna's border would be a wall of
/// heat across the grass -- the step the smooth climate field exists to
/// avoid (see [`HOTTEST_C`]).
pub const SUN_FROM_C: f32 = 21.0;

/// ...and how many degrees above that the sun takes to count in full.
pub const SUN_RAMP_C: f32 = 8.0;

/// How warm a fire makes the cell it is in.
///
/// A campfire at your feet is the answer to a cold night, and it has to
/// be a *large* number for that to be true: it must beat a snowfield at
/// midnight, or the first thing a player does when they get cold turns
/// out not to work.
pub const FIRE_C: f32 = 46.0;

/// How far a fire's warmth reaches, in blocks.
///
/// Short. A hearth warms the place you sit at it, not the camp; a fire
/// with a large radius is a fire nobody has to gather round.
pub const FIRE_RANGE: f32 = 5.0;

/// The least a fire is worth anywhere inside an enclosed room it is in
/// reach of, as a fraction of [`FIRE_C`].
///
/// In the open a fire's warmth falls off with distance to nothing at
/// the edge of its range, and that edge is where a cold night still
/// bites -- the far side of the camp is cold, which is what makes
/// people gather. Inside four walls and a roof the heat has nowhere to
/// go, so the same fire warms the whole room: this floor is that. A
/// little over half, which is twenty-five degrees of air and thirty on
/// the skin -- comfortable, anywhere in a hut the fire can reach, in
/// any season. That is the sentence "a house with a fire in it is
/// warm", and it is the whole reward for building one.
pub const HEARTH_ROOM_SHARE: f32 = 0.55;

/// How much of the day/night swing a roof alone keeps out.
///
/// Half. A roof is a ceiling between you and the sky, and the swing is
/// mostly the sky's doing -- but a roof with the wind under it is a
/// lean-to, not a house. It used to be nearly two thirds, back when the
/// roof was the only kind of shelter there was; a lean-to was worth as
/// much as a hut because there was no hut to compare it with.
pub const ROOF_EVENS_OUT: f32 = 0.5;

/// ...and how much a roof *with walls* keeps out.
///
/// Four fifths. Not all of it: an unheated hut is still colder at night
/// than by day, and the fifth that gets in is what a fire is for. The
/// number was chosen against the starting meadow at the equinox: open,
/// it is on the edge of costing health before dawn; under a roof it is
/// cold; behind walls it is cool. Those are three different nights and
/// a player can tell which one they built.
pub const WALLS_EVENS_OUT: f32 = 0.8;

/// How many blocks of cover it takes to shut the day and the night out
/// entirely, counted past the first ([`earth_shares`]).
///
/// **Two, because the daily wave does not get far into the ground.** The
/// depth at which a temperature swing has fallen to a third of itself goes
/// as the square root of its period; for soil and rock it is about twelve
/// centimetres for a day and about two metres for a year. So a hand's depth
/// of earth already hides noon from midnight, and a cellar two blocks down
/// has no hour in it at all.
pub const EARTH_DAILY_BLOCKS: f32 = 2.0;

/// ...and the depth, in blocks past the first, over which the *year's* swing
/// falls by e: the damping depth of the annual wave in soil, which is a
/// little over two metres.
///
/// With it, three blocks of cover keep out about half of summer and winter,
/// six keep out nine tenths, and a deep cave has none of either -- it sits at
/// the place's own average, the mean of every hour of every day of the year.
/// That is why a cave is cool in August and mild in January, and why a
/// root cellar dug into a hillside keeps food: see `rot::COOL_BELOW_C`.
pub const EARTH_ANNUAL_BLOCKS: f32 = 2.2;

/// The average of [`pre_dawn_chill`] over a whole day.
///
/// Worked out from its shape rather than sampled: the square over the
/// half-day of darkness averages a third, which is a sixth of a day, and the
/// straight thaw is half of [`MORNING_THAW`]. A test integrates the function
/// and holds this to it, so reshaping the chill cannot leave a cave at the
/// wrong average.
pub const MEAN_PRE_DAWN_CHILL: f32 = 1.0 / 6.0 + MORNING_THAW * 0.5;

/// How much of the day's swing and of the year's swing a cell's cover keeps
/// out, `(daily, annual)`, each 0..1, from the number of sky-stopping blocks
/// over it.
///
/// **The first block counts for nothing.** It is the roof, and the roof
/// already has its share ([`Shelter::evens_out`]); a hut of one plank over
/// a player's head is not a cellar, and a winter night in one has to stay
/// the cold night `a_roof_and_three_walls_take_the_bite_out_of_the_night`
/// measures. From the second on, every block is thermal mass between the
/// cell and the sky.
///
/// Rejected: counting only earth and rock. It is truer -- planks are poor
/// mass -- but it would need a table of what is "ground" beside the one
/// `blocks_the_sky` already is, and the case it gets wrong is a player who
/// has built three storeys of timber over their larder, who has earned
/// something for it anyway.
pub fn earth_shares(cover: u32) -> (f32, f32) {
    let past_roof = cover.saturating_sub(1) as f32;
    let daily = (past_roof / EARTH_DAILY_BLOCKS).clamp(0.0, 1.0);
    let annual = 1.0 - (-past_roof / EARTH_ANNUAL_BLOCKS).exp();
    (daily, annual)
}

/// How far up the search for a roof goes.
///
/// Sixteen cells. Far enough that a house, a cave and a tree canopy all
/// count; short enough that it is sixteen array reads out of a chunk
/// that is already in cache, on a path taken twice a second per player.
pub const ROOF_SEARCH: i32 = 16;

/// How far sideways the search for a wall goes, in each direction.
///
/// Three. A room a player would call a room has a wall within three
/// cells of where they stand in most directions; a hall with walls six
/// away is a hall, and the draught in it is real. Also the difference
/// between a cave nook and a cave passage: a dead end has three walls
/// close, a corridor has two.
pub const WALL_SEARCH: i32 = 3;

/// How many of the four directions must have a wall for a roofed cell
/// to count as enclosed.
///
/// Three, so a doorway is allowed. Four would make every hut a sealed
/// box, and a player who left the door open to see out would lose the
/// house they built.
pub const WALLS_NEEDED: u32 = 3;

/// How much of the sky a player is under.
///
/// Three states rather than a number, because a player has to be able
/// to *say* which one they are in -- "I am under a roof" and "I am
/// indoors" are things you know, and a shelter coefficient of 0.62 is
/// not. `Roofed` is what a cave mouth, a lean-to and a doorway are;
/// `Enclosed` is a room.
///
/// **There is no walls-without-a-roof tier**, and that was considered.
/// A walled yard keeps the wind off and does nothing about the sky,
/// which is most of the night; a pit in the ground is the same. Giving
/// either a share would make the first "shelter" a player builds a
/// hole, and the roof -- the thing that actually takes the night off
/// -- an upgrade they might never find out about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shelter {
    Open,
    Roofed,
    Enclosed,
}

impl Shelter {
    /// How much of the sky's swing this keeps out, 0..1.
    pub fn evens_out(self) -> f32 {
        match self {
            Shelter::Open => 0.0,
            Shelter::Roofed => ROOF_EVENS_OUT,
            Shelter::Enclosed => WALLS_EVENS_OUT,
        }
    }

    /// Is there anything at all between this player and the sky?
    pub fn has_roof(self) -> bool {
        !matches!(self, Shelter::Open)
    }
}

/// The room a player stands in, as the sampler hands it to
/// [`Ambient::of_player`].
#[derive(Debug, Clone, Copy)]
pub struct Indoors<'a> {
    /// What `Shelters::room_at` found.
    pub room: &'a Room,
    /// The wind now (`raft::wind`): which gaps it blows into.
    pub wind: Wind,
    /// The share of a hearth's warmth the walls are still holding
    /// (`Shelters::warmth`): nought in a room nobody has warmed.
    pub afterglow: f32,
}

/// What the world is doing to one player right now.
///
/// Carried on the player's own state and refreshed on the interval; the
/// tick loop reads it every tick and the sampler writes it twice a
/// second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ambient {
    /// The temperature around them, in degrees.
    pub temperature_c: f32,
    /// Whether anything is falling on them -- rain they are standing out
    /// in, or water they are standing in.
    pub getting_wet: bool,
    /// Whether they are in reach of a fire. Reported so the client's
    /// debug panel can say *why* somebody is warm, and so a plugin can
    /// ask.
    pub near_fire: bool,
    /// Whether there is anything over their head -- `Shelter::has_roof`.
    /// Whether there are walls as well is not carried here: the racks
    /// (`drying`) build this struct by hand and ask only about rain,
    /// and the answer for a player is a call to `shelter_at` away.
    pub sheltered: bool,
    /// Whether their feet are in water.
    pub in_water: bool,
    /// Whether the body is in the water and not only the feet: swimming, as
    /// against wading. What soaks a body through ([`WADING_WETNESS`]) and
    /// the pack on its back (`wet::pack_weather`).
    pub swimming: bool,
    /// Whether rain is reaching them: no roof, no lean-to. Apart from
    /// `getting_wet`, which is the rain *or* the water, because a coat sheds
    /// one and not the other ([`Ambient::step_wetness_dressed`]). Snow
    /// counts: it reaches them as rain does, and wets them as hard as
    /// `soaks` says.
    pub rained_on: bool,
    /// **How hard what is falling on them wets them**, against rain: one for
    /// rain, [`snow_soaks`] of the air for snow. One where nothing falls, so
    /// a struct built by hand with `rained_on` is rain, as it always was.
    pub soaks: f32,
    /// Degrees the sun adds on bare skin where they stand: zero at night,
    /// in rain, in water, under a roof and under a canopy. Apart from
    /// `temperature_c`, never added into it -- see `body::Exposure` for
    /// the two bugs that folding it in would have been.
    pub sun_c: f32,
    /// How fast a wet player dries here, per second: [`DRYING_PER_SECOND`]
    /// in mild air, faster in hot dry air -- see [`HEAT_DRYING`].
    pub drying_per_second: f32,
    /// How damp the country is here, 0 (desert) to 1 (swamp): the climate
    /// field itself, not the weather. Read by the racks, whose drying is
    /// slowed by damp air unless there is a fire under them
    /// (`drying::Drying::rate`).
    pub humidity: f32,
}

impl Default for Ambient {
    fn default() -> Self {
        Self {
            temperature_c: body::NEUTRAL_C,
            getting_wet: false,
            near_fire: false,
            sheltered: false,
            in_water: false,
            swimming: false,
            rained_on: false,
            soaks: 1.0,
            sun_c: 0.0,
            drying_per_second: DRYING_PER_SECOND,
            humidity: 0.5,
        }
    }
}

impl Ambient {
    /// What this sample is to a body: the air, the sun, the water.
    pub fn exposure(&self) -> body::Exposure {
        body::Exposure {
            air_c: self.temperature_c,
            sun_c: self.sun_c,
            in_water: self.in_water,
        }
    }

    /// Samples the world at a player's position.
    ///
    /// `world_time` is the world's age **in days, with the hour in the
    /// fraction** -- see `season`. The hour is what the night is worked
    /// out from and the whole number is what the season is; one value
    /// carries both so the two can never disagree about what day it
    /// is. A caller that only has an hour (`0.0..1.0`) gets the day the
    /// world opened, which the calendar puts on the last day of spring
    /// with no offset to speak of -- so the clock as it stands today
    /// produces the world the generator describes, and wiring the day
    /// count through changes nothing about a fresh world's first day.
    ///
    /// **Every lookup here is a cached one.** `cached_block` answers
    /// `None` for a chunk nobody has loaded rather than generating it,
    /// which matters for exactly the reason the anti-cheat's ground
    /// check reads the cache: a per-player periodic sample that could
    /// trigger terrain generation would be a way for a client to make
    /// the server generate chunks by standing somewhere.
    ///
    /// A player in an unloaded column -- which happens for a tick or two
    /// after a teleport -- gets the neutral answer rather than a guess,
    /// so nobody freezes because their chunk was late.
    pub fn of(
        world: &Arc<World>,
        fires: &Fires,
        position: (f32, f32, f32),
        world_time: f32,
        weather: Weather,
    ) -> Ambient {
        Self::of_in(world, fires, position, world_time, weather, None, |x, y, z| {
            world.climate_at(x, y, z)
        })
        .0
    }

    /// [`Ambient::of`] for a player, in the room they are in: the sample,
    /// what the health page is told about the place, and the share of a
    /// hearth's warmth the room was given this sample -- for
    /// `Shelters::warmed` to remember once the fire is out.
    pub fn of_player(
        world: &Arc<World>,
        fires: &Fires,
        position: (f32, f32, f32),
        world_time: f32,
        weather: Weather,
        indoors: Option<Indoors<'_>>,
    ) -> (Ambient, Reading, f32) {
        Self::of_in(world, fires, position, world_time, weather, indoors, |x, y, z| {
            world.climate_at(x, y, z)
        })
    }

    /// [`Ambient::of`], with the climate field handed in rather than read
    /// off the generator.
    ///
    /// For the tests. The test preset's climate is one value everywhere --
    /// a temperate meadow -- so hot country cannot be stood in there, and
    /// the alternative, a seed hunted for a desert near the origin, would
    /// be a test of that seed rather than of the sun.
    fn of_in(
        world: &Arc<World>,
        fires: &Fires,
        position: (f32, f32, f32),
        world_time: f32,
        weather: Weather,
        indoors: Option<Indoors<'_>>,
        climate: impl Fn(i32, i32, i32) -> (f32, f32),
    ) -> (Ambient, Reading, f32) {
        let neutral = || {
            let ambient = Ambient::default();
            (ambient, Reading { air_c: ambient.temperature_c, ..Reading::default() }, 0.0)
        };
        if !position.0.is_finite() || !position.1.is_finite() || !position.2.is_finite() {
            return neutral();
        }
        let (fx, fy, fz) = (
            position.0.floor() as i32,
            position.1.floor() as i32,
            position.2.floor() as i32,
        );
        let Some(_here) = world.cached_block(fx, fy.clamp(0, CHUNK_SIZE_Y as i32 - 1), fz) else {
            return neutral();
        };
        // A nonsense clock is noon on the day the world opened, and it
        // is decided once so the hour and the season below agree.
        let world_time = if world_time.is_finite() { world_time } else { 0.5 };
        let time_of_day = world_time.rem_euclid(1.0);

        // ---- the biome, as a smooth field ----
        //
        // `climate_at` is normalised 0..1 and already carries the lapse
        // rate, so altitude is in the number before anything here
        // touches it: a peak is cold because it is high, in the same
        // arithmetic that decides whether snow lies on it.
        let (warmth, humidity) = climate(fx, fy, fz);
        let mut degrees = COLDEST_C + (HOTTEST_C - COLDEST_C) * warmth.clamp(0.0, 1.0);

        // ---- the season ----
        //
        // Before shelter, and not damped by it: the season is the air
        // being colder, and a hut full of January is a cold hut. What
        // answers the season is the fire, below. See the module note.
        // Scaled to the latitude: a tropical world's winter is a cool
        // spell, not ten degrees of frost. Exactly the old offset at
        // forty-five and on the test world -- see `season::seasonal_swing`.
        //
        // **Under enough ground the season is the year's average instead**
        // (`earth_shares`). Before this a cave had the open sky's January
        // in it, which made a hole in a hillside no warmer in winter and no
        // cooler in summer than the meadow over it -- the opposite of every
        // cave anyone has stood in, and a cellar worth nothing as a larder.
        //
        // **A room found by the walk is a room**, even where the count of
        // walls within three cells is not -- a hall five across is a house
        // to anybody in it, and the count called its middle a lean-to. It
        // upgrades a roof and never makes one: a player under their own
        // smoke hole has the sky over them, and the rain with it.
        let room = indoors.filter(|i| i.room.is_enclosed());
        // **A lean-to is a roof the count cannot see** (`shelter::is_lean_to`):
        // leaves over sticks, which the light passes and `has_roof` walks
        // straight through, over a body lying in the cell under them. So it
        // is asked by name, and it is a roof -- the rain does not reach, the
        // sun does not either -- that keeps out more of the night than a roof
        // on posts does and less than walls (`LEAN_TO_EVENS_OUT`).
        let lean_to = primitive_shared::shelter::is_lean_to(|x, y, z| world.cached_block(x, y, z), (fx, fy, fz));
        let shelter = match shelter_at(world, fx, fy, fz) {
            Shelter::Roofed if room.is_some() => Shelter::Enclosed,
            Shelter::Open if lean_to => Shelter::Roofed,
            Shelter::Open => Shelter::Open,
            counted => counted,
        };
        let room = room.filter(|_| shelter == Shelter::Enclosed);
        let mut evens_out = room.map_or(shelter.evens_out(), |i| i.room.evens_out(i.wind));
        if lean_to {
            evens_out = evens_out.max(primitive_shared::shelter::LEAN_TO_EVENS_OUT);
        }
        let (earth_daily, earth_annual) = if shelter.has_roof() {
            earth_shares(cover_over(world, fx, fy, fz))
        } else {
            (0.0, 0.0)
        };
        let swing = season::seasonal_swing(world.latitude_degrees(fz));
        let season_now = season::ambient_offset_c(world_time) * swing;
        let season_mean = (season::SUMMER_PEAK_C + season::WINTER_TROUGH_C) * 0.5 * swing;
        degrees += season_now + (season_mean - season_now) * earth_annual;
        // **A drought's hot days** (`drought::heat_c`): the first of its
        // signs, read off the thermometer and felt as thirst. Kept out of a
        // cellar by the same earth that keeps the season out of it -- a cool
        // larder in a dry summer is a reason to have dug one.
        degrees += primitive_shared::drought::heat_c(world.drought_at(fx, fy, fz)) * (1.0 - earth_annual);

        // ---- the hour ----
        //
        // Two terms. A cosine, so dusk is a slope -- peak at noon
        // (`time_of_day` 0.5), trough at midnight -- damped by humidity
        // because water holds heat. And the ground radiating, which is
        // nothing at dusk and everything just before sunrise, because
        // that is when the coldest hour actually is. Both are the sky's
        // doing, so both are what shelter keeps out.
        let humid = 1.0 - HUMIDITY_EVENS_OUT * humidity.clamp(0.0, 1.0);
        // 1 at noon, 0 at midnight.
        let sun = 0.5 - 0.5 * (std::f32::consts::TAU * time_of_day).cos();
        let night = NIGHT_DROP_C * humid * (1.0 - sun)
            + PRE_DAWN_CHILL_C * pre_dawn_chill(time_of_day);
        // Under ground the hour is replaced by its own average, not taken
        // away: the earth over a cellar has soaked up every night as well
        // as every noon, and a cave at the day's *warmest* would be a
        // cave warmer than the meadow averages, which no cave is.
        let night_mean = NIGHT_DROP_C * humid * 0.5 + PRE_DAWN_CHILL_C * MEAN_PRE_DAWN_CHILL;
        let night_here = night * (1.0 - evens_out);
        degrees -= night_here + (night_mean - night_here) * earth_daily;

        // ---- the sun ----
        //
        // Read off the air as it stands *now* -- biome, season, hour --
        // before the rain, the water and the fire, because what the sun
        // needs to know is whether this is hot country at this hour, and
        // a campfire at your feet does not make a meadow a desert.
        // Whether anything is overhead is asked here, with the roof the
        // hour already found and a canopy, which is shade and not
        // shelter (see `has_canopy`); whether it reaches the player
        // through rain or water is decided at the end, once both are
        // known. The walk up for a canopy is only taken when there is a
        // sun to be shaded from, which on most of the map at most hours
        // there is not.
        let overhead_sun = solar_heat_c(degrees, time_of_day);
        let shaded =
            overhead_sun > 0.0 && (shelter.has_roof() || has_canopy(world, fx, fy, fz));

        // ---- the sky ----
        //
        // Only if it can reach you. Rain in a cave is somebody else's
        // rain, and this is the same roof test the hour used.
        //
        // **What is falling *here*, not what the sky is doing.** The same
        // front is a dust storm over hot dry country
        // (`weather::Precipitation`), and dust neither soaks a player nor
        // chills them -- a player caught in one in the desert is hot and
        // gritty, which is the opposite of what a soaking costs them.
        //
        // **And whether it is snow**, at the season's snow line -- the
        // client's own question for its flakes (`falling_on`), so the snow a
        // player sees is the snow they are wet by. It used not to be asked
        // ("snow and rain both wet"), and dry snow at a frost soaked a body
        // as fast as a cloudburst: see [`DRY_SNOW_SOAKS`].
        let snowing = season::falls_as_snow_with_swing(warmth, world_time, swing);
        let falling = primitive_shared::weather::Precipitation::of(weather, snowing, warmth, humidity);
        let raining_on_me = falling.wets() && !shelter.has_roof();
        // The air the sky's own snow melts in, before the fire: what the
        // chill below is.
        let sky_air = degrees;
        if raining_on_me {
            // **Rain chills by the water in it**, a storm by its wind as
            // well; snow by as much water as it is ([`snow_soaks`]), and a
            // blizzard by the same wind. Dry snow on a still day is the
            // frost and nothing more.
            let wind = match weather {
                Weather::Storm => STORM_CHILL_C - RAIN_CHILL_C,
                _ => 0.0,
            };
            let water = match falling {
                primitive_shared::weather::Precipitation::Snow => snow_soaks(sky_air),
                _ => 1.0,
            };
            degrees -= wind + RAIN_CHILL_C * water;
        }

        // ---- the water ----
        //
        // A ceiling rather than an offset: water is a heat sink at a
        // temperature of its own, so a lake in a desert is cold and a
        // lake in a tundra is not *colder* than the tundra. `min` says
        // exactly that in one line.
        let in_water = world
            .cached_block(fx, fy, fz)
            .is_some_and(primitive_shared::types::is_liquid);
        if in_water {
            degrees = degrees.min(WATER_C);
        }
        // The chest's cell as well: a body is two cells, and only one with
        // water at both is in it rather than standing in it.
        let swimming = in_water
            && world
                .cached_block(fx, fy + 1, fz)
                .is_some_and(primitive_shared::types::is_liquid);

        // ---- the fire ----
        //
        // Last, and it wins, which is the design: a fire is the answer
        // to being cold, and an answer that could be outvoted by a
        // storm or a season would not be one. Falls off with distance
        // so that sitting at a hearth and standing across the camp from
        // it are different things -- except in a room, where the heat
        // has nowhere to go and the whole room is warm.
        //
        // The cell the player is standing in is checked first and
        // separately, because a campfire is half a block tall and a
        // player standing *in* one is not near a fire, they are in it --
        // which the burn damage in the tick loop already has an opinion
        // about.
        //
        // In a room found by the walk, the room's share of the fire is
        // what the draught and the smoke hole leave of it
        // (`shelter::Room::heat_kept`), and a fire that has gone out is
        // still worth what the walls are holding of it
        // (`Indoors::afterglow`).
        let hearth_floor = room.map_or(HEARTH_ROOM_SHARE, |i| HEARTH_ROOM_SHARE * i.room.heat_kept(i.wind));
        let mut near_fire = false;
        let feet = (position.0, position.1, position.2);
        let mut fire_share = 0.0f32;
        for (x, y, z) in fires.within(feet, FIRE_RANGE) {
            near_fire = true;
            let (dx, dy, dz) = (
                x as f32 + 0.5 - position.0,
                y as f32 + 0.5 - position.1,
                z as f32 + 0.5 - position.2,
            );
            let distance = (dx * dx + dy * dy + dz * dz).sqrt();
            // Linear falloff to nothing at the edge of the range. Not
            // inverse-square: an inverse-square fire is scalding at one
            // block and useless at three, which is physically right and
            // reads as a fire that does not work.
            let mut share = (1.0 - distance / FIRE_RANGE).clamp(0.0, 1.0);
            if shelter == Shelter::Enclosed {
                share = share.max(hearth_floor);
            }
            fire_share = fire_share.max(share);
        }
        let hearth_given = if near_fire && room.is_some() { hearth_floor } else { 0.0 };
        if let Some(i) = room {
            if i.afterglow.is_finite() {
                fire_share = fire_share.max(i.afterglow.clamp(0.0, 1.0));
            }
        }
        if fire_share > 0.0 && degrees < FIRE_C {
            // The fire pulls toward its own temperature rather than
            // adding to whatever was there: a bonfire in a blizzard is
            // warm, not "blizzard plus forty". And it pulls *from where
            // the air is*, by the share, rather than replacing the air
            // with `FIRE_C * share` when that is higher -- which is what
            // this did, and which made the last block inside a fire's
            // reach on a winter night a strip of exactly zero degrees
            // with the block after it twelve below. The edge of a
            // fire's warmth is the falloff and nothing else, so the
            // curve has to arrive at the air, not at zero.
            degrees += (FIRE_C - degrees) * fire_share;
        }

        // The sun, if it reaches them: not through a roof or a canopy, not
        // through rain cloud, and not into a lake -- the water is the heat
        // sink the section above says it is, and a swimmer under a noon
        // sky is a cool swimmer.
        let sun_c = if shaded || in_water || weather.is_wet() {
            0.0
        } else {
            overhead_sun
        };

        // Snow wets as the air the player stands in melts it -- a fire's
        // included, which is where a snowfall comes down as water on a body.
        let soaks = match falling {
            primitive_shared::weather::Precipitation::Snow => snow_soaks(degrees),
            _ => 1.0,
        };
        let ambient = Ambient {
            temperature_c: degrees,
            getting_wet: raining_on_me || in_water,
            near_fire,
            sheltered: shelter.has_roof(),
            in_water,
            swimming,
            rained_on: raining_on_me,
            soaks,
            sun_c,
            // With the fire in it, which is why sitting at a hearth dries
            // a soaked player -- the thing `body::WET_METABOLIC_LOSS`
            // says a fire is worth doing for.
            drying_per_second: drying_rate(degrees + sun_c, humidity),
            humidity: humidity.clamp(0.0, 1.0),
        };
        let reading = Reading {
            air_c: degrees,
            indoors: room.is_some(),
            draught: room.map_or(0.0, |i| i.room.draught(i.wind)),
            keeps_out: room.map_or(0.0, |i| i.room.keeps_out),
            roof_open: near_fire && room.is_some_and(|i| i.room.roof > 0),
        };
        (ambient, reading, hearth_given)
    }

    /// How wet the player should be after `dt` seconds of this.
    ///
    /// Wetness is 0..1 and lives on the player rather than here, because
    /// it has memory: climbing out of a lake does not dry you.
    pub fn step_wetness(&self, wetness: f32, dt: f32) -> f32 {
        self.step_wetness_dressed(wetness, dt, 0.0)
    }

    /// [`Ambient::step_wetness`] in clothes that shed `shed_rain` of the
    /// rain (`equipment::Worn::shed_rain`, 0..1).
    ///
    /// **The coat's shedding was a number nothing read.** Every garment has
    /// said how much rain it keeps off since the clothes were made, and the
    /// rain soaked a player in leather exactly as fast as one in wool -- so
    /// the one thing wool is bad at cost nothing, and the rule the design
    /// note on wool is written around ("the best coat in the game is the one
    /// you cannot wear in the rain") was not true. Now the rain comes through
    /// at what the coat leaves of it. Only the rain: a coat does not keep a
    /// river out, and a swimmer in plate is as wet as a swimmer in nothing.
    ///
    /// **Wading soaks to the knees** ([`WADING_WETNESS`]) and no further; a
    /// body already wetter than that is not dried by standing in a ford.
    pub fn step_wetness_dressed(&self, wetness: f32, dt: f32, shed_rain: f32) -> f32 {
        let dt = dt.clamp(0.0, 1.0);
        let shed = if shed_rain.is_finite() { shed_rain.clamp(0.0, 1.0) } else { 0.0 };
        // Rain soaks more slowly than a lake does, which is the difference
        // between being caught out and going for a swim.
        // ...at what falls here wets ([`Ambient::soaks`]): rain, or snow by
        // how wet it is.
        let soaks = if self.soaks.is_finite() { self.soaks.clamp(0.0, 1.0) } else { 1.0 };
        let rain = if self.rained_on { WETTING_PER_SECOND * 0.35 * (1.0 - shed) * soaks * dt } else { 0.0 };
        let next = if self.swimming {
            wetness + WETTING_PER_SECOND * dt
        } else if self.in_water {
            // A ford in the rain: the legs from the water, the rest from the
            // sky, and neither dries while the other is going on.
            let legs = if wetness < WADING_WETNESS {
                (wetness + WETTING_PER_SECOND * dt).min(WADING_WETNESS)
            } else {
                wetness
            };
            legs + rain
        } else if self.rained_on {
            wetness + rain
        } else if self.getting_wet {
            // Wet with neither water nor rain: a struct a rack built by
            // hand, which says only that it is getting wet. At the rain's
            // pace, as it always was.
            wetness + WETTING_PER_SECOND * 0.35 * dt
        } else {
            // A rate off a struct that the racks build by hand and a
            // save could in principle carry: a nonsense one is the mild
            // day's, never a player who stays wet for ever.
            let drying = if self.drying_per_second.is_finite() {
                self.drying_per_second.max(0.0)
            } else {
                DRYING_PER_SECOND
            };
            wetness - drying * dt
        };
        next.clamp(0.0, 1.0)
    }
}

/// Degrees the sun adds on bare skin in the open, under a clear sky, at
/// this hour, in air this warm. See [`SUN_C`] and [`SUN_FROM_C`].
///
/// The height of the sun is `-cos` of the hour: nothing from dusk (0.75)
/// to sunrise (0.25) -- the two instants `pre_dawn_chill` counts from --
/// and all of it at noon. **Not the hour term's own cosine**, which is
/// one at noon and nothing only at midnight: borrowed, it put half the
/// noon sun on the ground at sunrise and a quarter of it at nine at
/// night.
pub fn solar_heat_c(air_c: f32, time_of_day: f32) -> f32 {
    if !air_c.is_finite() || !time_of_day.is_finite() {
        return 0.0;
    }
    let height = (-(std::f32::consts::TAU * time_of_day).cos()).max(0.0);
    let hot = ((air_c - SUN_FROM_C) / SUN_RAMP_C).clamp(0.0, 1.0);
    SUN_C * height * hot
}

/// How fast a wet player dries, per second, in air this warm (the sun
/// that reaches them included) and this humid. See [`HEAT_DRYING`].
pub fn drying_rate(felt_air_c: f32, humidity: f32) -> f32 {
    if !felt_air_c.is_finite() || !humidity.is_finite() {
        return DRYING_PER_SECOND;
    }
    let heat = ((felt_air_c - SUN_FROM_C) / HEAT_DRYING_SPAN_C).clamp(0.0, 1.0);
    DRYING_PER_SECOND * (1.0 + HEAT_DRYING * heat * (1.0 - humidity.clamp(0.0, 1.0)))
}

/// Is there a tree over this cell?
///
/// **Shade is not shelter, and this is not `has_roof`.** A canopy keeps
/// the sun off -- anybody who has stood under an oak at noon knows it --
/// and keeps neither the rain nor the night off, because leaves are a
/// sieve for both and the lighting engine says so (`blocks_the_sky`;
/// `a_roof_keeps_the_rain_and_the_night_off`). So a wood is where a player
/// rests at midday and not where they sleep, and the two questions are
/// asked separately rather than one being bent to answer both.
///
/// Any leaf in the column up to [`ROOF_SEARCH`] counts, one as much as a
/// whole crown: a canopy with gaps in it is still where the shade is, and
/// a player has no way to count leaves by looking up. Which blocks are
/// leaves is `types::is_canopy`'s, so a new tree is shade the day it is
/// added. An unloaded column is open sky, as it is for the roof.
fn has_canopy(world: &Arc<World>, gx: i32, gy: i32, gz: i32) -> bool {
    let top = (gy + ROOF_SEARCH).min(CHUNK_SIZE_Y as i32 - 1);
    ((gy + 1)..=top).any(|y| {
        world
            .cached_block(gx, y, gz)
            .is_some_and(primitive_shared::types::is_canopy)
    })
}

/// How much of the pre-dawn chill applies at this hour, 0..1.
///
/// Zero from mid-morning to dusk. From dusk (`0.75`) it rises as the
/// square of the night's progress -- so the first hours of darkness
/// are barely touched and the last are the whole of it -- reaches one
/// at sunrise (`0.25`), and then falls off in a straight line over
/// [`MORNING_THAW`] of a day. The square is the shape of ground that
/// has been radiating for hours rather than minutes; the straight thaw
/// is a choice, and the reason there is a thaw at all is on the
/// constant.
pub fn pre_dawn_chill(time_of_day: f32) -> f32 {
    if !time_of_day.is_finite() {
        return 0.0;
    }
    // 0 at dusk, 1 at sunrise, 2 at the next dusk: half-days, which is
    // why the thaw -- a fraction of a whole day -- is doubled below.
    let night = (time_of_day - 0.75).rem_euclid(1.0) / 0.5;
    if night < 1.0 {
        night * night
    } else {
        (1.0 - (night - 1.0) / (MORNING_THAW * 2.0)).clamp(0.0, 1.0)
    }
}

/// What kind of shelter a cell is in.
///
/// Reads the cache and only the cache; an unloaded column counts as
/// open sky, which is the safe answer -- being told you are sheltered
/// when you are not is how a player freezes in the rain.
pub fn shelter_at(world: &Arc<World>, gx: i32, gy: i32, gz: i32) -> Shelter {
    if !has_roof(world, gx, gy, gz) {
        return Shelter::Open;
    }
    if has_walls(world, gx, gy, gz) {
        Shelter::Enclosed
    } else {
        Shelter::Roofed
    }
}

/// Is there anything solid over this cell?
///
/// Walks up to [`ROOF_SEARCH`] cells, stopping at the first thing that
/// stops light.
fn has_roof(world: &Arc<World>, gx: i32, gy: i32, gz: i32) -> bool {
    let top = (gy + ROOF_SEARCH).min(CHUNK_SIZE_Y as i32 - 1);
    for y in (gy + 1)..=top {
        let Some(block) = world.cached_block(gx, y, gz) else {
            return false;
        };
        if blocks_the_sky(block) {
            return true;
        }
    }
    false
}

/// How many sky-stopping blocks there are over this cell, within
/// [`ROOF_SEARCH`]: the thickness of what lies between it and the weather,
/// for [`earth_shares`].
///
/// Every such block counts, not only an unbroken run from the ceiling up: a
/// cave with a pocket of air in its roof is still under that much rock. An
/// unloaded cell ends the count, as it ends the roof search, and for the same
/// reason -- a guess of shelter is how a player freezes.
fn cover_over(world: &Arc<World>, gx: i32, gy: i32, gz: i32) -> u32 {
    let top = (gy + ROOF_SEARCH).min(CHUNK_SIZE_Y as i32 - 1);
    let mut cover = 0;
    for y in (gy + 1)..=top {
        let Some(block) = world.cached_block(gx, y, gz) else {
            break;
        };
        if blocks_the_sky(block) {
            cover += 1;
        }
    }
    cover
}

/// Are there walls round this cell?
///
/// In each of the four horizontal directions, walks out to
/// [`WALL_SEARCH`] cells looking for something that stops the sky, at
/// **both** the feet and the head: a wall a player can see over is a
/// fence, and a slab floating at head height is a shelf. Anything that
/// does not stop the sky -- a tuft of grass, a torch, a fire, a doorway
/// -- is walked through. [`WALLS_NEEDED`] of the four is a room.
///
/// The same `blocks_the_sky` the roof uses, deliberately: one
/// definition of what keeps the weather out, and it is the lighting
/// engine's own. A hedge of leaves is not a wall for the same reason a
/// canopy is not a roof.
fn has_walls(world: &Arc<World>, gx: i32, gy: i32, gz: i32) -> bool {
    let head = (gy + 1).min(CHUNK_SIZE_Y as i32 - 1);
    let walled_at = |dx: i32, dz: i32, y: i32| {
        (1..=WALL_SEARCH).any(|step| {
            world
                .cached_block(gx + dx * step, y, gz + dz * step)
                .is_some_and(blocks_the_sky)
        })
    };
    let walls = [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .into_iter()
        .filter(|&(dx, dz)| walled_at(dx, dz, gy) && walled_at(dx, dz, head))
        .count() as u32;
    walls >= WALLS_NEEDED
}

// What counts as a roof used to be written out here. It is
// `types::blocks_the_sky` now, because the client came to need the same
// answer -- the fog goes black where the sky cannot be seen -- and two
// copies of "what is a ceiling" would be a game that shelters you from
// the rain in a place it draws as open air. See the note on it.

#[cfg(test)]
#[path = "climate_tests.rs"]
mod tests;
