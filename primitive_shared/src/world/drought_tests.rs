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
