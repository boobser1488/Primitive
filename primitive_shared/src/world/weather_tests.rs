use super::*;

#[test]
fn clear_is_the_default_and_the_only_dry_one() {
    assert_eq!(Weather::default(), Weather::Clear);
    assert!(!Weather::Clear.is_wet());
    assert!(Weather::Rain.is_wet());
    assert!(Weather::Storm.is_wet());
}

#[test]
fn a_storm_is_heavier_and_darker_than_rain() {
    assert!(Weather::Storm.intensity() > Weather::Rain.intensity());
    assert!(Weather::Storm.daylight_factor() < Weather::Rain.daylight_factor());
    assert_eq!(Weather::Clear.daylight_factor(), 1.0);
}

#[test]
fn even_a_storm_is_not_night() {
    // A storm that took the daylight to nothing would be a night
    // that arrives at noon, and a player caught in one would have no
    // way to tell it from the sun going down.
    assert!(
        Weather::Storm.daylight_factor() > 0.35,
        "a storm leaves {} of the daylight",
        Weather::Storm.daylight_factor()
    );
}

#[test]
fn the_eased_curve_and_the_stepped_one_are_the_same_curve() {
    // The client darkens the world over a few seconds rather than in
    // the tick the message lands, so it needs this figure for every
    // value between the two states -- and a second copy of the
    // coefficient over there is how the sky and the light come to
    // disagree about how dark a storm is.
    for weather in [Weather::Clear, Weather::Rain, Weather::Storm] {
        assert_eq!(weather.daylight_factor(), daylight_under(weather.intensity()));
    }
    // Monotonic between them, and bounded at both ends.
    assert!(daylight_under(0.25) > daylight_under(0.75));
    assert_eq!(daylight_under(-1.0), daylight_under(0.0));
    assert_eq!(daylight_under(2.0), daylight_under(1.0));
}

#[test]
fn names_survive_a_round_trip() {
    for weather in [Weather::Clear, Weather::Rain, Weather::Storm] {
        assert_eq!(Weather::parse(weather.name()), Some(weather));
    }
    // A typo is a refusal, not silently a clear sky.
    assert_eq!(Weather::parse("rian"), None);
    assert_eq!(Weather::parse(""), None);
    // ...and the words a player is likely to try instead.
    assert_eq!(Weather::parse("SUNNY"), Some(Weather::Clear));
    assert_eq!(Weather::parse(" thunder "), Some(Weather::Storm));
}

#[test]
fn snow_falls_where_the_ground_is_already_white() {
    assert!(falls_as_snow(0.0));
    assert!(falls_as_snow(SNOW_TEMPERATURE - 0.01));
    assert!(!falls_as_snow(SNOW_TEMPERATURE));
    assert!(!falls_as_snow(1.0));
}

/// A desert column, as the generator would report it: hot and dry.
const DESERT: (f32, f32) = (0.9, 0.2);
/// A marsh: warm and as wet as country gets.
const MARSH: (f32, f32) = (0.6, 0.9);
/// A meadow, in the middle of everything.
const MEADOW: (f32, f32) = (0.5, 0.5);

#[test]
fn it_does_not_rain_in_the_desert() {
    // The whole of the complaint. One storm over a world whose
    // generator spent four noise fields deciding this corner of it
    // is sand.
    assert_eq!(
        Precipitation::of(Weather::Storm, false, DESERT.0, DESERT.1),
        Precipitation::Dust
    );
    assert_eq!(
        Precipitation::of(Weather::Rain, false, DESERT.0, DESERT.1),
        Precipitation::Dust
    );
    assert!(!Precipitation::Dust.wets(), "a dust storm put a fire out");
}

#[test]
fn a_cold_desert_is_tundra_and_gets_snow_like_everywhere_else_cold() {
    // The order the questions are asked in, stated as the thing it
    // is for: dry and cold is not desert, it is tundra, and the
    // generator paints it white. Asking "is it dry" first would put
    // a dust storm on a snowfield.
    assert_eq!(
        Precipitation::of(Weather::Storm, true, 0.05, 0.2),
        Precipitation::Snow
    );
}

#[test]
fn rain_falls_where_the_country_is_neither_hot_nor_dry() {
    for (t, h) in [MEADOW, MARSH, (0.9, 0.9)] {
        assert_eq!(Precipitation::of(Weather::Rain, false, t, h), Precipitation::Rain);
    }
    // ...and a clear sky drops nothing anywhere.
    assert_eq!(Precipitation::of(Weather::Clear, false, MARSH.0, MARSH.1), Precipitation::None);
    assert_eq!(Precipitation::of(Weather::Clear, true, 0.0, 0.0), Precipitation::None);
}

#[test]
fn dust_falls_on_the_sand_the_generator_drew_and_rain_on_the_woods() {
    // **Swept over a real world**, the way `SNOW_TEMPERATURE` was --
    // and for the lesson it records. The thresholds here are derived
    // from the classifier's own, so the two cannot drift; this is
    // the test that says they have not, because a column's *biome*
    // is decided by the surface temperature and what falls on it by
    // `climate_at`, which is the same field with the lapse rate
    // applied, and "near enough" is not a thing a test can assume.
    use crate::worldgen::{Biome, WorldGen, Zone};
    let (mut desert, mut dusty) = (0, 0);
    let (mut wood, mut wet) = (0, 0);
    // **Two worlds, because one has no desert in it.** A world is
    // laid at a latitude (`Zone`), and the temperate one the game
    // opens in has no sand anywhere: sweeping it for deserts finds
    // what sweeping England finds. So the dust is checked where the
    // dust is -- a world in the dry belt -- and the rain where the
    // rain is.
    for (zone, seed) in [(Zone::DryBelt, 4242), (Zone::Temperate, 4242)] {
        let gen = WorldGen::with_zone(seed, crate::worldgen::Preset::Normal, zone);
        for x in (-2400..2400).step_by(29) {
            for z in (-2400..2400).step_by(29) {
                let biome = gen.biome_at(x, z);
                let y = gen.height_at(x, z);
                let (temperature, humidity) = gen.climate_at(x, y, z);
                let falling = Precipitation::of(Weather::Storm, false, temperature, humidity);
                match biome {
                    Biome::Desert => {
                        desert += 1;
                        dusty += usize::from(falling == Precipitation::Dust);
                    }
                    Biome::Forest | Biome::BirchForest | Biome::Swamp => {
                        wood += 1;
                        wet += usize::from(falling == Precipitation::Rain);
                    }
                    _ => {}
                }
            }
        }
    }
    assert!(desert > 20 && wood > 20, "the sweep found {desert} desert and {wood} wooded columns");
    // **Nearly every column rather than every one**, and the gap is
    // the honest part of this test. The classifier reads the climate
    // at the *surface* and this reads `climate_at` at the ground
    // under it, with the lapse rate applied; along the edge where a
    // wood gives way to open country the two disagree by a
    // hundredth, and a hundredth is a column either way. What
    // matters is that the middle of a desert is never rained on and
    // the middle of a wood is never dusted, which is what these two
    // shares say.
    assert!(
        dusty * 10 >= desert * 9,
        "{dusty} of {desert} desert columns got dust; the rest were rained on"
    );
    assert!(
        wet * 100 >= wood * 97,
        "only {wet} of {wood} wooded columns were rained on"
    );
}

#[test]
fn the_wettest_country_takes_the_heaviest_rain_out_of_one_storm() {
    let marsh = local_intensity(Weather::Rain, MARSH.1);
    let meadow = local_intensity(Weather::Rain, MEADOW.1);
    let dry = local_intensity(Weather::Rain, DESERT.1);
    assert!(marsh > meadow && meadow > dry, "{marsh} {meadow} {dry}");
    // Never to nothing and never past a storm's own weight: the
    // figure feeds a particle count and a sound bed.
    assert!(dry > 0.0);
    assert!(local_intensity(Weather::Storm, 1.0) <= Weather::Storm.intensity() * MONSOON_SHARE);
    assert_eq!(local_intensity(Weather::Clear, 1.0), 0.0);
}

#[test]
fn the_mist_lies_on_a_bog_at_dawn_and_nowhere_else() {
    let bog = dawn_mist(0.95, DAWN);
    assert!(bog > 0.0, "a bog at first light had no mist");
    // Thicker on wetter ground...
    assert!(bog > dawn_mist(0.6, DAWN));
    // ...gone on dry ground, and gone by the middle of the day.
    assert_eq!(dawn_mist(0.3, DAWN), 0.0);
    assert_eq!(dawn_mist(0.95, 0.5), 0.0);
    assert_eq!(dawn_mist(0.95, 0.9), 0.0);
    // It eases in and out rather than switching on: a wall of fog
    // appearing between two frames is a bug a player reports.
    assert!(dawn_mist(0.95, DAWN - MIST_HOURS * 0.5) < bog);
    assert!(dawn_mist(0.95, DAWN - MIST_HOURS * 0.5) > 0.0);
}

#[test]
fn a_spell_is_minutes_rather_than_seconds_or_hours() {
    const { assert!(SPELL_SECONDS.start >= 60.0, "showers should not flicker") };
    const { assert!(SPELL_SECONDS.end <= 3600.0, "nobody waits out an hour of rain") };
    const { assert!(SPELL_SECONDS.start < SPELL_SECONDS.end) };
}
