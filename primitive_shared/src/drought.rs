//! Drought: the summer the rain does not come.
//!
//! ## What the owner asked for
//!
//! > «Засуха.»
//!
//! Weeks without rain, oftener in the steppe and the dry belt than in the
//! forest, at the end of summer. The soil dries, a field nobody waters dies
//! or gives little, the grass goes yellow, fires catch easier and run
//! faster, the animals gather at whatever water is left -- and the water
//! itself goes down. And before any of it, signs: hot days one after
//! another, the earth cracking, the low clouds that do not come.
//!
//! The decisions it is for: **store water, water the garden, take the herd
//! to the river, cut a break before the fire.** Each one costs something a
//! player would rather spend elsewhere, and each one is a bet on how long
//! the dry will last.
//!
//! ## A season, not a coin
//!
//! The same argument `season` makes and `wildfire::seasoning` repeats: a dry
//! spell that arrived on a roll of the sky's dice is one nobody could
//! prepare for. So a drought is **a pure function of the world's seed and
//! its calendar** ([`spell`], [`severity`]): every year of a world has a
//! summer that is dry or is not, decided by the seed, and how hard it bites
//! a place is decided by the place. The server and the client compute the
//! same number, a scenario can name the day it starts, and a world that is
//! saved and loaded has the same summer it would have had.
//!
//! ## One spell for the sky, a severity for the ground
//!
//! The sky is one sky (`weather`'s argument for that is still right), so
//! **the spell is the world's**: while it lasts the sky does not roll rain
//! anywhere ([`spell_active`]). What is not the world's is what a dry
//! fortnight does to a place. The same rainless days are a drought on the
//! steppe and nothing much under the trees, because a forest holds water
//! and a steppe does not. That is [`severity`]: the spell's strength against
//! the place's [`dryness`], so a weak spell is a drought only in dry
//! country and a strong one reaches the woods. That is the whole of "oftener
//! in the steppe, rarer in the forest", in one comparison.
//!
//! ## Dryness of a place, and the planet's belts
//!
//! [`dryness`] is **the one function that says how drought-prone a place
//! is**, from the two numbers every column already carries: how warm and
//! how wet the generator made it. The planet's climate belts are being laid
//! by latitude elsewhere, and they arrive here through those same two
//! numbers -- a dry belt is a band of low humidity and high warmth -- so
//! nothing in this file has to learn what a latitude is. If the belts ever
//! want a say of their own (a monsoon coast that is wet on average and
//! still fails some summers), this is the function they change and the
//! only one.

use crate::upheaval::roll;

/// How drought-prone a place is, 0..1, from the generator's temperature and
/// humidity at it (both on its 0..1 scale).
///
/// **Humidity first and warmth second**: a cold dry place is tundra, where
/// a dry summer is a short one and nothing much grows to lose, and a hot
/// wet one is a jungle that does not fail. Dry and warm is the steppe, the
/// savanna and the desert's edge, and that is where droughts are.
///
/// The humidity end-points are the generator's own lines: a column at the
/// desert line (`CLIMATE_DRY`) is as dry as anywhere, and one a little past
/// the forest line (`CLIMATE_WET`) is not dry at all -- a closed wood holds
/// its water through any summer the seed can draw.
pub fn dryness(temperature: f32, humidity: f32) -> f32 {
    if !temperature.is_finite() || !humidity.is_finite() {
        return 0.0;
    }
    let wet_end = crate::worldgen::CLIMATE_WET + 0.05;
    let dry_end = crate::worldgen::CLIMATE_DRY;
    let parched = ((wet_end - humidity) / (wet_end - dry_end)).clamp(0.0, 1.0);
    let warm = ((temperature - crate::worldgen::CLIMATE_FREEZING)
        / (crate::worldgen::CLIMATE_HOT - crate::worldgen::CLIMATE_FREEZING))
        .clamp(0.0, 1.0);
    parched * (0.5 + 0.5 * warm)
}

/// How drought-prone a place is, knowing what the place is: `dryness`, and
/// **nought on the ice sheet below freezing.**
///
/// The cap is the driest air the planet has -- the poles are deserts under
/// the ice (`worldgen::planet::PLANET_RAIN_BY_LATITUDE`) -- so by the two
/// numbers alone the sheet came out half as drought-prone as a steppe, and
/// a dry spell over the world was a "drought" on a field of ice where
/// nothing grows to wither and no water runs to fail. Nothing there dries
/// out: what water there is, is frozen.
pub fn dryness_in(biome: crate::worldgen::Biome, temperature: f32, humidity: f32) -> f32 {
    if biome == crate::worldgen::Biome::IceSheet && temperature < crate::worldgen::CLIMATE_FREEZING {
        return 0.0;
    }
    dryness(temperature, humidity)
}

/// A year's dry spell: when it starts, how long it runs, how strong it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spell {
    /// World time it starts at (days, hour in the fraction).
    pub start: f32,
    /// How many days it lasts.
    pub days: f32,
    /// 0..1: how dry a summer this is.
    pub strength: f32,
}

impl Spell {
    pub fn end(&self) -> f32 {
        self.start + self.days
    }

    pub fn contains(&self, world_time: f32) -> bool {
        world_time >= self.start && world_time < self.end()
    }
}

/// Which year of the world a time is in, counting the one it opened in as
/// nought.
pub fn year_of(world_time: f32) -> i64 {
    if !world_time.is_finite() {
        return 0;
    }
    ((world_time + crate::season::WORLD_OPENS_ON_DAY) / crate::season::YEAR_DAYS).floor() as i64
}

/// This year's dry spell, if the seed gave it one.
///
/// **Never in the year the world opened.** The first summer is the one a
/// player builds their first field in, and a drought then teaches them the
/// drought before it teaches them the field -- the reason `weather` does not
/// open a world in the rain.
///
/// Four years in five have one; how strong it is is even across the range,
/// so most are a drought on the steppe only and one year in a few reaches
/// the meadow. It starts in the second half of summer -- days fifteen to
/// eighteen of the year, midsummer being fifteen -- and a strong spell runs
/// longer than a weak one: two and a half days to six and a half, which at
/// the default day is one evening of play to most of a weekend.
pub fn spell(seed: u32, year: i64) -> Option<Spell> {
    if year <= 0 {
        return None;
    }
    let dice = |n: i64| roll(seed, SALT_DROUGHT, year, n, 0);
    if dice(0) >= SPELL_CHANCE {
        return None;
    }
    let strength = MIN_STRENGTH + (1.0 - MIN_STRENGTH) * dice(1);
    let year_start = year as f32 * crate::season::YEAR_DAYS - crate::season::WORLD_OPENS_ON_DAY;
    let start = year_start + START_DAY + START_SPREAD * dice(2);
    Some(Spell { start, days: 2.5 + 4.0 * strength, strength })
}

const SALT_DROUGHT: u32 = 0xD207;
/// How many years in a hundred have a dry spell.
pub const SPELL_CHANCE: f32 = 0.8;
/// The weakest spell there is; a weaker one would be no spell at all.
pub const MIN_STRENGTH: f32 = 0.15;
/// The first day of the year a spell can start on, and how many days after
/// it the latest can.
pub const START_DAY: f32 = 15.0;
pub const START_SPREAD: f32 = 3.0;

/// The spell standing over the world at this time, if one is.
pub fn spell_at(seed: u32, world_time: f32) -> Option<Spell> {
    spell(seed, year_of(world_time)).filter(|s| s.contains(world_time))
}

/// Is the world's sky held dry at this time? See the module note: the sky
/// is one, and while the spell lasts it rolls no rain anywhere.
pub fn spell_active(seed: u32, world_time: f32) -> bool {
    spell_at(seed, world_time).is_some()
}

/// How long a spell takes to reach its full bite, in days.
///
/// **The signs are this ramp.** A day and a half of hot clear weather with
/// the earth cracking before the grass goes and the fields start to die:
/// long enough for a player who reads the signs to dig the channel, and
/// short enough that one who does not is caught.
pub const RAMP_DAYS: f32 = 1.5;

/// How hard the drought is biting this place at this time, 0..1.
///
/// The spell's strength against the place's dryness: a place feels a spell
/// only where `strength + dryness` passes one, and feels it fully a little
/// past that. Times the ramp, so every drought starts with its signs.
pub fn severity(seed: u32, world_time: f32, dryness: f32) -> f32 {
    let Some(spell) = spell_at(seed, world_time) else {
        return 0.0;
    };
    let ramp = ((world_time - spell.start) / RAMP_DAYS).clamp(0.0, 1.0);
    local_peak(spell.strength, dryness) * ramp
}

/// How hard a spell of this strength can bite a place of this dryness.
pub fn local_peak(strength: f32, dryness: f32) -> f32 {
    if !strength.is_finite() || !dryness.is_finite() {
        return 0.0;
    }
    ((strength + dryness - 1.0) / BITE_SPAN).clamp(0.0, 1.0)
}

/// How far past the line a place has to be to feel a spell fully. A
/// steppe at three quarters dry feels a middling spell fully; a meadow at
/// a third never quite does.
pub const BITE_SPAN: f32 = 0.4;

/// Where on the severity scale things start to happen.
///
/// **Signs** below [`DROUGHT`]: the heat ([`heat_c`]), the clear sky and
/// the cracks in bare earth ([`CRACKS`]). **Drought** from it: the turf
/// yellows, a field without water dies, ponds go down, fires catch easier
/// and the animals go to the water.
pub const CRACKS: f32 = 0.2;
pub const DROUGHT: f32 = 0.5;

/// What stage of a drought a severity is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage {
    None,
    /// Hot days, a clear sky, the earth starting to crack.
    Signs,
    /// The grass yellow, the fields dying, the water going down.
    Drought,
}

impl Stage {
    pub fn of(severity: f32) -> Stage {
        if !severity.is_finite() || severity <= 0.0 {
            Stage::None
        } else if severity < DROUGHT {
            Stage::Signs
        } else {
            Stage::Drought
        }
    }
}

/// How many degrees a drought adds to the air at its worst.
///
/// Five: "hot days one after another" has to be a thing the thermometer
/// says and the body feels -- thirst runs on heat (`body`), so a drought is
/// also a summer in which the jug matters -- and not a heatwave that kills.
/// Not under ground: a cellar is cool in a drought, which is a reason to
/// have one.
pub fn heat_c(severity: f32) -> f32 {
    HEAT_C * severity.clamp(0.0, 1.0)
}
pub const HEAT_C: f32 = 5.0;

/// What a drought does to the heat fuel needs to catch, as a multiplier on
/// the threshold (`wildfire::catch_threshold`).
///
/// **Under half at the worst**: the grass of a drought summer catches from
/// a spark that would only have scorched it in an ordinary August, and the
/// fire runs on because every next tuft is the same. The season's own
/// dryness (`wildfire::seasoning`) is already in the threshold; this is on
/// top of it, because a drought is a dry summer *drier*.
pub fn fire_factor(severity: f32) -> f32 {
    1.0 - (1.0 - FIRE_AT_WORST) * severity.clamp(0.0, 1.0)
}
pub const FIRE_AT_WORST: f32 = 0.45;

/// How much faster an animal grows thirsty in a drought, at the worst.
///
/// Three times, and with it how far it will walk for water
/// ([`water_range_factor`]): the herd that used to drink twice an afternoon
/// at whatever was near walks to the river and stays by it, and so do the
/// wolves. That is the waterhole a player is told is both dangerous and
/// rich.
pub fn thirst_factor(severity: f32) -> f32 {
    1.0 + 2.0 * severity.clamp(0.0, 1.0)
}

/// How much further a thirsty animal looks for water in a drought, at the
/// worst: twice as far.
pub fn water_range_factor(severity: f32) -> f32 {
    1.0 + severity.clamp(0.0, 1.0)
}

/// How long a field without water lasts in a drought before it dies, in
/// seconds of growing time with the drought biting.
///
/// A quarter of a game day at the default clock: an afternoon. A player who
/// waters once in the afternoon keeps the field; one who forgets for a day
/// loses it. Rejected: dying at the first look -- a jug carried to the field
/// five seconds late would be a field lost to timing, which is a chore and
/// not a decision.
pub const PARCHED_SECONDS: f32 = 450.0;

/// The drought as one value a consumer can carry: the world's seed, and an
/// operator's hand on it if there is one.
///
/// `held` is `/drought`: an operator (or a scenario) asking for a drought
/// of a given severity everywhere, now, for the reason `/weather` exists --
/// a thing that comes once a year cannot be waited for by somebody checking
/// what it does.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Drought {
    pub seed: u32,
    pub held: Option<f32>,
}

impl Drought {
    /// How hard it bites here and now. A held drought is the same
    /// everywhere, which is what an operator asked for.
    pub fn severity(&self, world_time: f32, temperature: f32, humidity: f32) -> f32 {
        match self.held {
            Some(held) if held.is_finite() => held.clamp(0.0, 1.0),
            Some(_) => 0.0,
            None => severity(self.seed, world_time, dryness(temperature, humidity)),
        }
    }

    /// `severity` knowing what the place is: on the ice sheet below
    /// freezing, none (`dryness_in`).
    pub fn severity_in(&self, world_time: f32, biome: crate::worldgen::Biome, temperature: f32, humidity: f32) -> f32 {
        match self.held {
            Some(held) if held.is_finite() => held.clamp(0.0, 1.0),
            Some(_) => 0.0,
            None => severity(self.seed, world_time, dryness_in(biome, temperature, humidity)),
        }
    }

    /// Is the sky held dry? A held drought holds the sky with it when it is
    /// biting; a held zero lets it rain.
    pub fn sky_dry(&self, world_time: f32) -> bool {
        match self.held {
            Some(held) => held > 0.0,
            None => spell_active(self.seed, world_time),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Places on the generator's scale, as the classifier reads them.
    const STEPPE: (f32, f32) = (0.6, 0.45);
    const MEADOW: (f32, f32) = (0.5, 0.52);
    const FOREST: (f32, f32) = (0.5, 0.62);
    const TUNDRA: (f32, f32) = (0.15, 0.3);

    fn dry(place: (f32, f32)) -> f32 {
        dryness(place.0, place.1)
    }

    #[test]
    fn nothing_dries_out_on_the_ice_sheet_below_freezing() {
        use crate::worldgen::{Biome, CLIMATE_FREEZING};
        // The cap's air: the coldest and nearly the driest the climate has.
        let (cold, arid) = (CLIMATE_FREEZING - 0.2, 0.05);
        assert!(dryness(cold, arid) > 0.3, "the place is not dry by its numbers, so this proves nothing");
        assert_eq!(dryness_in(Biome::IceSheet, cold, arid), 0.0, "the ice sheet dries out");
        // ...and only the frozen ice: the same numbers on a tundra are a dry
        // place, and an ice sheet over freezing is not exempt.
        assert_eq!(dryness_in(Biome::Tundra, cold, arid), dryness(cold, arid));
        let thawed = CLIMATE_FREEZING + 0.05;
        assert_eq!(dryness_in(Biome::IceSheet, thawed, arid), dryness(thawed, arid));
        let drought = Drought { seed: 7, held: None };
        for day in (0..2_000).map(|d| d as f32 * 0.5) {
            assert_eq!(drought.severity_in(day, Biome::IceSheet, cold, arid), 0.0, "a drought bit the ice on day {day}");
        }
    }

    #[test]
    fn the_steppe_is_drier_than_the_meadow_and_the_meadow_than_the_forest() {
        assert!(dry(STEPPE) > dry(MEADOW), "steppe {} meadow {}", dry(STEPPE), dry(MEADOW));
        assert!(dry(MEADOW) > dry(FOREST), "meadow {} forest {}", dry(MEADOW), dry(FOREST));
        // Cold and dry is tundra, and a drought there is not much of one.
        assert!(dry(TUNDRA) < dry(STEPPE));
        for place in [STEPPE, MEADOW, FOREST, TUNDRA] {
            assert!((0.0..=1.0).contains(&dry(place)));
        }
        assert_eq!(dryness(f32::NAN, 0.5), 0.0);
    }

    #[test]
    fn droughts_come_oftener_to_the_steppe_than_to_the_forest() {
        // Over many years of one seed, count the summers each place feels.
        let years: usize = 400;
        let felt = |place: (f32, f32)| {
            (1..=years as i64)
                .filter(|&year| spell(77, year).is_some_and(|s| local_peak(s.strength, dry(place)) >= DROUGHT))
                .count()
        };
        let (steppe, meadow, forest) = (felt(STEPPE), felt(MEADOW), felt(FOREST));
        assert!(steppe > meadow && meadow >= forest, "steppe {steppe}, meadow {meadow}, forest {forest} of {years}");
        assert!(steppe > years / 3, "the steppe had a drought only {steppe} summers in {years}");
        assert!(forest < years / 10, "the forest had a drought {forest} summers in {years}");
    }

    #[test]
    fn a_drought_falls_at_the_end_of_summer_and_never_in_the_first_year() {
        assert_eq!(spell(5, 0), None, "a drought in the summer the world opened");
        let mut seen = 0;
        for year in 1..200 {
            let Some(s) = spell(5, year) else { continue };
            seen += 1;
            let day = crate::season::day_of_year(s.start);
            assert!((START_DAY..=START_DAY + START_SPREAD).contains(&day), "a spell started on day {day}");
            assert_eq!(crate::season::Season::at(s.start), crate::season::Season::Summer);
            assert!(s.days >= 2.5 && s.days <= 6.5);
        }
        assert!(seen > 100, "only {seen} dry summers in two hundred years");
    }

    #[test]
    fn the_signs_come_before_the_drought_bites() {
        // Find a strong spell, stand on the steppe through it.
        let (seed, s) = (1..10_000u32)
            .find_map(|seed| spell(seed, 1).filter(|s| s.strength > 0.8).map(|s| (seed, s)))
            .expect("a strong spell somewhere");
        let place = dry(STEPPE);
        assert_eq!(severity(seed, s.start - 0.01, place), 0.0, "the drought bit before its spell");
        let early = severity(seed, s.start + 0.2, place);
        assert_eq!(Stage::of(early), Stage::Signs, "the first hours were {early}, not signs");
        let later = severity(seed, s.start + RAMP_DAYS + 0.1, place);
        assert_eq!(Stage::of(later), Stage::Drought, "a strong spell on the steppe never bit: {later}");
        assert_eq!(severity(seed, s.end() + 0.01, place), 0.0, "the drought outlasted its spell");
        // The sky is dry for the whole of it, everywhere.
        assert!(spell_active(seed, s.start + 0.01));
        assert!(!spell_active(seed, s.end() + 0.01));
    }

    #[test]
    fn a_drought_is_the_same_for_the_same_seed_and_day() {
        for seed in [1u32, 99, 4242] {
            for year in 1..20 {
                assert_eq!(spell(seed, year), spell(seed, year));
            }
        }
        let d = Drought { seed: 3, held: None };
        assert_eq!(d.severity(100.25, STEPPE.0, STEPPE.1), d.severity(100.25, STEPPE.0, STEPPE.1));
    }

    #[test]
    fn a_drought_feeds_the_fire_and_the_thirst() {
        assert_eq!(fire_factor(0.0), 1.0);
        assert!(fire_factor(1.0) < 0.5, "the worst drought left fuel needing {} of its heat", fire_factor(1.0));
        assert!(thirst_factor(1.0) > thirst_factor(0.0));
        assert!(heat_c(1.0) > heat_c(0.3));
        assert_eq!(heat_c(-1.0), 0.0);
    }

    #[test]
    fn an_operator_holds_the_drought_everywhere() {
        let held = Drought { seed: 1, held: Some(0.9) };
        assert_eq!(held.severity(0.0, FOREST.0, FOREST.1), 0.9);
        assert!(held.sky_dry(0.0));
        let lifted = Drought { seed: 1, held: Some(0.0) };
        assert!(!lifted.sky_dry(0.0));
    }
}
