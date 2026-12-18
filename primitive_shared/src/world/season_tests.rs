use super::*;

fn world_day_of(day_of_year: f32) -> f32 {
    day_of_year - WORLD_OPENS_ON_DAY
}

#[test]
fn the_year_turns_through_four_seasons_and_comes_back() {
    // Walk a world from its first day through a whole year, a
    // quarter of a day at a time, and the seasons have to arrive in
    // order, each exactly once, and the year has to end where it
    // began.
    let first = Season::at(0.0);
    let mut seen = vec![first];
    let mut t = 0.0;
    while t < YEAR_DAYS {
        let now = Season::at(t);
        if now != *seen.last().unwrap() {
            assert_eq!(now, seen.last().unwrap().next(), "the seasons ran out of order at day {t}");
            seen.push(now);
        }
        t += 0.25;
    }
    assert_eq!(seen.len(), 5, "a year saw {} seasons: {seen:?}", seen.len() - 1);
    assert_eq!(*seen.last().unwrap(), first, "the year did not come back round");
    assert_eq!(Season::at(YEAR_DAYS), first);
    assert_eq!(Season::at(YEAR_DAYS * 7.0 + 0.3), Season::at(0.3));
}

#[test]
fn a_new_world_opens_at_the_climate_the_generator_describes() {
    // The claim in the module note, as a number: the generator's
    // climate is what a fresh player meets, and summer is three days
    // away.
    assert_eq!(Season::at(0.0), Season::Spring);
    assert_eq!(Season::at(2.9), Season::Spring);
    assert_eq!(Season::at(3.0), Season::Summer);
    // Within a degree or so at the moment the world opens and about
    // two by its first noon -- less than the difference between a
    // meadow and the wood beside it, and on the warm side of zero.
    let opening = ambient_offset_c(0.0);
    assert!(opening.abs() < 1.0, "a new world opens {opening} degrees off the generator");
    let first_noon = ambient_offset_c(0.5);
    assert!(
        (0.0..=2.5).contains(&first_noon),
        "the first noon is {first_noon} degrees off the generator"
    );
    // ...and it is getting warmer, not colder.
    assert!(ambient_offset_c(1.5) > first_noon);
}

#[test]
fn winter_is_colder_than_summer_by_the_offset_at_their_peaks() {
    // At the peaks themselves, not at "noon of the peak day": with a
    // forty-day year the peak falls on a midnight, and a noon half a
    // day away from it is a tenth of a degree short of the number
    // this test is about.
    let summer_noon = world_day_of(MIDSUMMER_DAY_OF_YEAR);
    let winter_noon = world_day_of(MIDWINTER_DAY_OF_YEAR);
    assert_eq!(Season::at(summer_noon), Season::Summer);
    assert_eq!(Season::at(winter_noon), Season::Winter);
    let summer = ambient_offset_c(summer_noon);
    let winter = ambient_offset_c(winter_noon);
    assert!((summer - SUMMER_PEAK_C).abs() < 0.01, "midsummer noon is {summer}");
    assert!((winter - WINTER_TROUGH_C).abs() < 0.01, "midwinter noon is {winter}");
    assert!(
        (summer - winter - (SUMMER_PEAK_C - WINTER_TROUGH_C)).abs() < 0.02,
        "summer and winter are {} apart",
        summer - winter
    );
}

#[test]
fn the_seasons_arrive_as_a_slope_rather_than_a_wall() {
    // The first day of winter must not be a step: a player has to
    // feel it coming. The steepest the cosine gets, at the
    // equinoxes, is eight degrees times two pi over forty days --
    // about a third of a degree every six hours of game time. A wall
    // would be ten degrees in one tick.
    let mut t = 0.0;
    let mut worst = 0.0f32;
    while t < YEAR_DAYS {
        let step = (ambient_offset_c(t + 0.25) - ambient_offset_c(t)).abs();
        worst = worst.max(step);
        t += 0.25;
    }
    assert!(worst < 1.2, "the offset jumped {worst} degrees in a quarter of a day");
    assert!(worst > 0.25, "the offset barely moves: {worst} a quarter-day at its steepest");
}

#[test]
fn a_temperate_rain_falls_as_snow_in_winter_and_as_rain_in_summer() {
    // A cool temperate column: ten degrees at noon on the server's
    // scale, comfortably above the freezing line at the equinox.
    let cool_meadow = crate::weather::SNOW_TEMPERATURE + 0.11;
    let summer = world_day_of(MIDSUMMER_DAY_OF_YEAR);
    let winter = world_day_of(MIDWINTER_DAY_OF_YEAR);
    assert!(!falls_as_snow(cool_meadow, summer), "it snowed on a meadow in midsummer");
    assert!(!falls_as_snow(cool_meadow, 0.5), "it snowed on a meadow the day the world opened");
    assert!(falls_as_snow(cool_meadow, winter), "midwinter rained on a cool meadow");

    // ...and the same shift the other way: the edge of the taiga,
    // just inside the line, thaws in summer.
    let taiga_edge = crate::weather::SNOW_TEMPERATURE - 0.05;
    assert!(falls_as_snow(taiga_edge, 0.5));
    assert!(!falls_as_snow(taiga_edge, summer), "summer did not thaw the taiga's edge");
    // The deep cold does not: a snowfield in July is still one.
    assert!(falls_as_snow(0.0, summer));

    // Ice follows the snow, not a line of its own.
    assert_eq!(water_freezes(cool_meadow, winter), falls_as_snow(cool_meadow, winter));
    assert_eq!(water_freezes(taiga_edge, summer), falls_as_snow(taiga_edge, summer));
}

#[test]
fn the_tropics_barely_have_a_winter_and_the_temperate_zone_keeps_the_one_it_was_tuned_for() {
    // The temperate world and the test world are what every seasonal
    // number was measured in, and they must not move.
    assert_eq!(seasonal_swing(Some(45.0)), 1.0);
    assert_eq!(seasonal_swing(Some(-45.0)), 1.0);
    assert_eq!(seasonal_swing(None), 1.0);
    assert_eq!(seasonal_swing(Some(f32::NAN)), 1.0);
    // A tropical midwinter is under two degrees colder than the
    // generator's climate, where a temperate one is ten.
    let winter = world_day_of(MIDWINTER_DAY_OF_YEAR) + 0.5;
    let tropical_winter = ambient_offset_c(winter) * seasonal_swing(Some(8.0));
    assert!(tropical_winter > -2.1, "a tropical midwinter is {tropical_winter} degrees");
    // ...so a warm coast's rain stays rain all year, while the same
    // column at forty-five would see snow in midwinter.
    let cool_meadow = crate::weather::SNOW_TEMPERATURE + 0.11;
    assert!(!falls_as_snow_with_swing(cool_meadow, winter, seasonal_swing(Some(8.0))));
    assert_eq!(
        falls_as_snow_with_swing(cool_meadow, winter, seasonal_swing(Some(45.0))),
        falls_as_snow(cool_meadow, winter)
    );
    // The swing grows away from the equator and never runs away.
    let mut before = seasonal_swing(Some(0.0));
    for degrees in 1..=90 {
        let here = seasonal_swing(Some(degrees as f32));
        assert!(here >= before && here <= 1.25, "{degrees} degrees swings {here} after {before}");
        before = here;
    }
}

/// **Permafrost is what the generator may freeze, and nothing else.**
/// The two lines used to be one number -- the yearly mean -- and that is
/// why a northern lake was frozen solid in a country whose thermometer
/// read twenty degrees at noon in July. [`water_never_thaws`] is the
/// colder of the two, by exactly the summer's share of the year.
#[test]
fn permafrost_is_colder_than_freezing_by_a_whole_summer() {
    let summer = world_day_of(MIDSUMMER_DAY_OF_YEAR);
    // The two lines, in the generator's 0..1 units, at forty-five
    // degrees where the swing is one.
    let freezing = crate::weather::SNOW_TEMPERATURE;
    let permafrost = freezing + snow_line_shift(summer);
    assert!(
        permafrost < freezing - 0.10,
        "permafrost is only {:.3} colder than freezing",
        freezing - permafrost
    );
    // A column between the two lines is the whole mechanic: frozen in
    // winter, open in summer, and never the generator's business.
    let between = (freezing + permafrost) * 0.5;
    assert!(!water_never_thaws(between, 1.0), "a seasonal bay was called permafrost");
    assert!(water_freezes(between, world_day_of(MIDWINTER_DAY_OF_YEAR)), "it did not close in winter");
    assert!(!water_freezes(between, summer), "it did not open in summer");
    // ...and below the permafrost line nothing opens it, all year.
    let polar = permafrost - 0.05;
    assert!(water_never_thaws(polar, 1.0));
    for tenth in 0..120 {
        let t = tenth as f32 * 0.1;
        assert!(water_freezes(polar, t), "permafrost opened on day {t}");
    }
}

/// The swing reaches the ice as well as the air: a tropical lagoon has a
/// winter of about two degrees, and no amount of it puts a lid on the
/// water that a temperate pond of the same climate would grow.
#[test]
fn a_tropical_winter_freezes_nothing_a_temperate_one_would() {
    let winter = world_day_of(MIDWINTER_DAY_OF_YEAR);
    let cool = crate::weather::SNOW_TEMPERATURE + 0.11;
    assert!(water_freezes_with_swing(cool, winter, seasonal_swing(Some(45.0))));
    assert!(!water_freezes_with_swing(cool, winter, seasonal_swing(Some(8.0))));
    // ...and the plain form is the temperate one, to the digit, so
    // everything measured at forty-five degrees still holds.
    assert_eq!(
        water_freezes_with_swing(cool, winter, seasonal_swing(Some(45.0))),
        water_freezes(cool, winter)
    );
}

#[test]
fn a_nonsense_time_is_spring_with_no_offset() {
    // The number crosses a save and a socket.
    assert_eq!(Season::at(f32::NAN), Season::at(0.0));
    assert_eq!(ambient_offset_c(f32::NAN), 0.0);
    assert_eq!(ambient_offset_c(f32::INFINITY), 0.0);
    assert_eq!(snow_line_shift(f32::NAN), 0.0);
    assert_eq!(day_number(f32::NAN), 1);
    assert_eq!(day_number(-3.0), 1);
    assert_eq!(day_number(0.99), 1);
    assert_eq!(day_number(13.5), 14);
}

#[test]
fn a_time_before_the_world_began_is_still_a_season() {
    // `/time` can wind the clock back; `rem_euclid` rather than `%`
    // is what keeps a negative day from being a fifth season.
    for t in [-0.5f32, -3.0, -YEAR_DAYS + 0.01, -YEAR_DAYS, -100.25] {
        let day = day_of_year(t);
        assert!((0.0..YEAR_DAYS).contains(&day), "day {t} fell at {day} in the year");
        assert!(ambient_offset_c(t).is_finite());
    }
    assert_eq!(Season::at(-YEAR_DAYS), Season::at(0.0));
}
