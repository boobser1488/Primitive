/// **The ambient floor is a floor, and the shader has to keep
/// taking it as one.**
///
/// `direct + fill + ambient` is what this line used to be, and it
/// reads as obviously right: a little light everywhere, added to
/// whatever else there is. By day the difference is invisible --
/// noon is fifty times the floor. At midnight it was more than half
/// of everything: measured on an open meadow with the player's own
/// settings, the ground came out at 13.5 levels of 255, of which
/// this term was 7.1 and the moon was 4.8. So *the night constant
/// could not reach half of what the player could see*, and "make
/// the night darker" was asked for twice and answered in the wrong
/// place both times.
///
/// Read as source rather than run on a GPU, in the same way and for
/// the same reason as `the_solid_entry_point_does_not_discard`: the
/// property is one expression in a shading language, and a test
/// that needs an adapter is a test that does not run in CI.
#[test]
fn the_ambient_floor_is_taken_as_a_floor_and_not_added_on_top() {
    let source = include_str!("shader.wgsl");
    assert!(
        // `light_floor` is `AMBIENT_COLOR` at the Simple step and a
        // colour at the same luminance past it -- see `MOONLIT_FLOOR`.
        source.contains("max(direct + fill, globals.fog_params.z * light_floor)"),
        "the ambient is no longer taken as the floor it is documented to be",
    );
    assert!(
        !source.contains("direct + fill + globals.fog_params.z"),
        "the ambient is being added to the light again, which is what made midnight bright",
    );
}

/// A big correction is a jump; a small one is a glide.
///
/// **Both halves matter and they pull opposite ways.** Easing hides
/// the thousandths of drift between two clocks running the same day
/// at the same rate, which is what a sync usually is. Easing a
/// *large* delta -- a session that has just begun, a window that
/// was paused for a minute -- is the sun visibly sliding across the
/// sky, which is what the player reported as "заметно
/// подстраивается под игровое время". A jump nobody can see beats a
/// slide everybody can.
/// The hour and the calendar are one number on this side, as on the
/// server: when the hour wraps past midnight between syncs, the day turns
/// with it, or the season would jump back for two seconds every night.
#[test]
fn the_calendar_carries_the_day_across_midnight() {
    // A hundred-second day: a hundredth of it is a second.
    let mut sky = Sky::new(0.99, 100.0);
    sky.on_time_sync(0.99, 7.99);
    assert!((sky.world_days() - 7.99).abs() < 1e-5);
    // Two syncs a second apart walk the hour over midnight.
    for (hour, days) in [(0.0, 8.0), (0.01, 8.01)] {
        for _ in 0..60 {
            sky.tick(1.0 / 60.0);
        }
        sky.on_server_sync(hour, days, 0);
    }
    sky.tick(1.0 / 60.0);
    assert!((sky.world_days() - 8.01).abs() < 1e-3, "day 8 should have begun: {}", sky.world_days());
    assert!(sky.time_of_day < 0.02, "the hour did not wrap: {}", sky.time_of_day);
    // ...and a sync whose `world_days` has rounded to the next day while
    // its hour is still before midnight is read as the day it is.
    let mut sky = Sky::new(0.5, 100.0);
    sky.on_time_sync(0.999_99, 13.0);
    assert!((sky.world_days() - 12.999_99).abs() < 1e-4, "read as {}", sky.world_days());
}

/// A sky a server has spoken to, and how many seconds of the day it is
/// from `days`.
fn seconds_off(sky: &Sky, days: f64, day: f32) -> f32 {
    ((f64::from(sky.world_days()) - days) * f64::from(day)) as f32
}

#[test]
fn a_sky_never_runs_further_than_one_sync_past_the_servers_last_word() {
    let day = 900.0;
    let mut sky = Sky::new(0.5, day);
    sky.on_time_sync(0.5, 3.5);
    // The server says nothing more for ten seconds.
    for _ in 0..600 {
        sky.tick(1.0 / 60.0);
    }
    let ran = seconds_off(&sky, 3.5, day);
    assert!(
        (ran - primitive_shared::protocol::TIME_SYNC_SECONDS).abs() < 0.01,
        "a sky with no word for ten seconds ran {ran:.2} s past the last one"
    );
}

#[test]
fn a_sky_ahead_of_a_slow_server_stands_still_rather_than_going_back() {
    let day = 900.0;
    let mut sky = Sky::new(0.5, day);
    sky.on_time_sync(0.5, 3.5);
    for _ in 0..120 {
        sky.tick(1.0 / 60.0);
    }
    // Two seconds on, the server has kept only one.
    let one = 3.5 + 1.0 / f64::from(day);
    sky.on_server_sync(one.fract() as f32, one as f32, 0);
    let mut last = sky.world_days();
    for _ in 0..120 {
        sky.tick(1.0 / 60.0);
        assert!(sky.world_days() >= last, "the sun went backwards onto a slow server");
        last = sky.world_days();
    }
    assert!(seconds_off(&sky, one, day) <= primitive_shared::protocol::TIME_SYNC_SECONDS + 1e-3);
}

#[test]
fn a_sky_behind_the_server_catches_it_up_in_a_couple_of_seconds_without_a_leap() {
    let day = 900.0;
    let mut sky = Sky::new(0.5, day);
    sky.on_time_sync(0.5, 3.5);
    // Four seconds behind: a hitch.
    let ahead = 3.5 + 4.0 / f64::from(day);
    sky.on_server_sync(ahead.fract() as f32, ahead as f32, 0);
    let mut biggest = 0.0f32;
    let mut last = sky.world_days();
    for frame in 0..180 {
        sky.tick(1.0 / 60.0);
        biggest = biggest.max((sky.world_days() - last) * day);
        last = sky.world_days();
        // The server goes on, and says so every two seconds.
        if frame % 120 == 119 {
            let now = ahead + f64::from(frame + 1) / 60.0 / f64::from(day);
            sky.on_server_sync(now.fract() as f32, now as f32, 0);
        }
    }
    let server = ahead + 3.0 / f64::from(day);
    let off = seconds_off(&sky, server, day);
    assert!(off.abs() < 0.1, "three seconds after a four-second hitch the sky is {off:.2} s off");
    assert!(biggest < 0.2, "the sun leapt {biggest:.2} s of the day in one frame catching up");
}

#[test]
fn a_clock_set_on_the_server_is_taken_at_once_however_small() {
    let day = 1800.0;
    let mut sky = Sky::new(0.5, day);
    sky.on_time_sync(0.5, 3.5);
    sky.on_server_sync(0.5, 3.5, 4);
    sky.tick(1.0 / 60.0);
    // Twenty seconds back: drift by size, a jump by the count.
    let set = 3.5 - 20.0 / f64::from(day);
    sky.on_server_sync(set.fract() as f32, set as f32, 5);
    sky.tick(1.0 / 60.0);
    let off = seconds_off(&sky, set, day);
    assert!(off.abs() < 0.01, "a /time twenty seconds back left the sky {off:.2} s off it");
}

/// A sky at `time` of the day on the world's `days`.
fn on_day(time: f32, days: f32) -> Sky {
    let mut sky = Sky::new(time, 900.0);
    sky.on_time_sync(time, days);
    sky
}

#[test]
fn a_moonless_midnight_is_darker_than_one_under_a_full_moon_and_both_are_night() {
    // Day 1 is full and day 5 new (`moon::START`).
    let (full, new) = (on_day(0.0, 1.0), on_day(0.0, 5.0));
    assert!(full.moonlight() > 0.9, "a full moon at midnight gives {}", full.moonlight());
    assert!(new.moonlight() < 0.02, "a new moon at midnight gives {}", new.moonlight());
    assert!(new.sun_intensity() < full.sun_intensity() * 0.5, "the moonless night is not the darker one");
    assert!(new.night_floor() < 0.5 && full.night_floor() > 1.3, "floors {} and {}", new.night_floor(), full.night_floor());
    assert!(full.sun_intensity() < 0.15, "a full moon made a day of the night: {}", full.sun_intensity());
}

#[test]
fn the_full_moon_stands_opposite_the_sun_and_the_new_moon_is_up_by_day() {
    assert!(-on_day(0.0, 1.0).moon_direction().y > 0.9, "the full moon is not high at midnight");
    assert!(-on_day(0.0, 5.0).moon_direction().y < -0.9, "the new moon is up at midnight");
    let noon_near_new = on_day(0.5, 5.5);
    assert!(-noon_near_new.moon_direction().y > 0.8, "the new moon is not up with the sun");
    // ...and a bright moon still under the horizon lights nothing: after
    // sunset on day 2 the waning moon is more than half lit and has not
    // risen, so the start of that night is dark.
    let before_moonrise = on_day(0.8, 2.8);
    assert!(before_moonrise.sun_elevation() < 0.0, "the sun is still up");
    assert!(primitive_shared::moon::illumination(before_moonrise.world_days()) > 0.5, "the moon is not a bright one");
    assert!(-before_moonrise.moon_direction().y < 0.0, "the moon has already risen");
    assert!(before_moonrise.moonlight() < 1e-3, "a moon under the horizon lights the ground: {}", before_moonrise.moonlight());
}

#[test]
fn a_moonless_sky_is_darker_than_one_with_a_full_moon_in_it() {
    let (full, new) = (on_day(0.0, 1.0).clear_sky_color(), on_day(0.0, 5.0).clear_sky_color());
    assert!(new.length() < full.length() * 0.6, "the moonless sky {new:?} is not darker than the full moon's {full:?}");
    // Noon's sky has no moon in it.
    assert_eq!(on_day(0.5, 1.5).clear_sky_color(), on_day(0.5, 5.5).clear_sky_color());
}

#[test]
fn by_day_the_moon_leaves_the_light_as_it_was() {
    for days in [1.5, 5.5, 3.5] {
        let noon = on_day(0.5, days);
        assert!((noon.night_floor() - 1.0).abs() < 1e-6, "the moon moved the floor at noon on day {days}");
    }
    assert!((on_day(0.5, 1.5).sun_intensity() - on_day(0.5, 5.5).sun_intensity()).abs() < 1e-6);
}

#[test]
fn the_sky_glides_onto_a_drift_and_jumps_onto_a_difference() {
    let mut sky = Sky::new(0.30, 900.0);
    sky.on_time_sync(0.305, 0.305);
    assert_eq!(
        sky.time_of_day, 0.30,
        "a five-thousandth correction was jumped rather than eased"
    );

    let mut sky = Sky::new(0.30, 900.0);
    sky.on_time_sync(0.80, 0.80);
    assert!(
        (sky.time_of_day - 0.80).abs() < 1e-6,
        "half a day of correction was eased: the sun slid across the sky"
    );

    // ...and midnight is a seam, not an edge: a hundredth before
    // 0.00 is a hundredth away, not most of a day away.
    let mut sky = Sky::new(0.005, 900.0);
    sky.on_time_sync(0.995, 0.995);
    assert!(
        (sky.time_of_day - 0.005).abs() < 1e-6,
        "a correction across midnight was read as most of a day and jumped"
    );
}

use super::*;

const LUMA: Vec3 = Vec3::new(0.2126, 0.7152, 0.0722);

fn at(time: f32) -> Sky {
    Sky::new(time, 600.0)
}

/// **The property the whole design rests on.** Both light colours
/// carry hue and nothing else, so turning coloured light on changed
/// what the world looks like without changing how bright it is. A
/// colour that drifted off luminance one would be a brightness
/// change smuggled in as a colour change -- which is exactly the
/// kind of thing that gets "fixed" later by turning the ambient up.
#[test]
fn both_light_colours_carry_hue_and_not_brightness() {
    for step in 0..48 {
        let sky = at(step as f32 / 48.0);
        for (what, colour) in [("sun", sky.sun_color()), ("fill", sky.fill_color())] {
            let luminance = colour.dot(LUMA);
            assert!(
                (luminance - 1.0).abs() < 1e-3,
                "{what} at {step}/48 has luminance {luminance}",
                what = what
            );
            assert!(colour.min_element() > 0.0, "{what} went negative");
            assert!(colour.is_finite(), "{what} is not a number");
        }
    }
}

/// Sunrise is orange, noon is nearly white, and night is cool. If
/// these three stop being true the sky is still lit -- just lit by
/// nothing in particular, which is where this started.
#[test]
fn the_light_is_warm_low_down_and_cool_after_dark() {
    let warmth = |c: Vec3| c.x - c.z;

    // Walk the day and take the extremes rather than guessing which
    // hour is which: the elevation curve is the thing under test,
    // and hard-coding a time here would test the constant instead.
    let mut warmest = f32::MIN;
    let mut coolest = f32::MAX;
    let mut noon = 0.0;
    for step in 0..96 {
        let sky = at(step as f32 / 96.0);
        let w = warmth(sky.sun_color());
        warmest = warmest.max(w);
        coolest = coolest.min(w);
        if sky.sun_elevation() > 0.9 {
            noon = w;
        }
    }
    assert!(warmest > 0.7, "nothing in the day was warm (best {warmest})");
    assert!(coolest < -0.2, "nothing was cool (best {coolest})");
    assert!(
        noon.abs() < 0.25,
        "the midday sun is tinted {noon}, which is a filter rather than a sun"
    );
}

/// The property `both_light_colours_carry_hue_and_not_brightness`
/// holds, at every step: the warmer key and the cooler fill change
/// what colour the world is and never how bright, so turning the
/// setting up moved the exposure of the game by nothing.
#[test]
fn every_lighting_step_changes_the_colour_of_the_light_and_not_its_brightness() {
    use crate::engine::lighting::Quality;
    for quality in Quality::ALL {
        for step in 0..96 {
            let sky = at(step as f32 / 96.0);
            for (what, colour) in [("sun", sky.sun_color_for(quality)), ("fill", sky.fill_color_for(quality))] {
                let luminance = colour.dot(LUMA);
                assert!(
                    (luminance - 1.0).abs() < 1e-3,
                    "{quality:?} {what} at {step}/96 has luminance {luminance}"
                );
                assert!(colour.min_element() > 0.0 && colour.is_finite(), "{quality:?} {what} at {step}/96 is {colour}");
            }
        }
    }
}

/// Warm is what was asked for; a yellow filter over noon is not.
#[test]
fn the_noon_sun_is_warm_and_not_a_filter_at_every_step() {
    use crate::engine::lighting::Quality;
    let noon = at(0.5);
    for quality in Quality::ALL {
        let sun = noon.sun_color_for(quality);
        let warmth = sun.x - sun.z;
        assert!(warmth > 0.0, "{quality:?}: the noon sun is cool ({sun})");
        assert!(warmth < 0.25, "{quality:?}: the noon sun is tinted {warmth}, which is a filter");
    }
    // ...and past Simple the fill is cooler than the key, which is
    // the whole of what makes a shaded face read as shade.
    for quality in [Quality::Balanced, Quality::Vivid, Quality::High] {
        let (sun, fill) = (noon.sun_color_for(quality), noon.fill_color_for(quality));
        assert!(fill.z - fill.x > sun.z - sun.x + 0.2, "{quality:?}: the shade is not cooler than the sun");
    }
}

/// The flat noon sky the player asked for survives every step; what
/// the setting changes is the evening.
#[test]
fn the_noon_sky_is_the_same_flat_blue_at_every_step() {
    use crate::engine::lighting::Quality;
    for quality in Quality::ALL {
        assert_eq!(at(0.5).sky_color_for(quality), at(0.5).sky_color(), "{quality:?} repainted noon");
        assert_eq!(at(0.5).horizon_glow(quality).w, 0.0, "{quality:?} put a sunset at noon");
    }
}

/// Simple adds nothing; the glow belongs to a low sun and nowhere
/// else; the halo belongs to the top step.
#[test]
fn the_sunset_glow_is_a_low_sun_and_nothing_else() {
    use crate::engine::lighting::Quality;
    use primitive_shared::weather::Weather;
    let sunset = at(0.75);
    assert_eq!(sunset.horizon_glow(Quality::Simple), glam::Vec4::ZERO);
    assert_eq!(sunset.sun_haze(Quality::Simple), glam::Vec4::ZERO);
    assert_eq!(sunset.sun_haze(Quality::Balanced), glam::Vec4::ZERO, "the halo is a High purchase");
    assert!(sunset.sun_haze(Quality::High).truncate().length() > 0.1, "High has no halo at sunset");

    let glow = sunset.horizon_glow(Quality::Balanced);
    assert!(glow.w > 0.6, "sunset has almost no glow: {glow}");
    assert!(glow.x > glow.y && glow.y > glow.z, "the sunset glow is not orange: {glow}");
    assert_eq!(at(0.0).horizon_glow(Quality::Balanced).w, 0.0, "midnight glows");

    // Weather is the first thing to take it.
    let mut storm = at(0.75);
    storm.set_weather(Weather::Storm);
    for _ in 0..400 {
        storm.tick(0.05);
        storm.time_of_day = 0.75;
    }
    assert!(storm.horizon_glow(Quality::Balanced).w < 0.01, "a storm kept its sunset");
    assert!(storm.sun_haze(Quality::High).truncate().length() < 0.01, "a storm kept its halo");
}

/// The whole reason the evening sky changed: Simple paints every
/// direction orange while the sun sets, and past it the side away
/// from the sun keeps a colour of its own.
#[test]
fn the_evening_sky_away_from_the_sun_is_not_orange() {
    use crate::engine::lighting::Quality;
    let sunset = at(0.75);
    let simple = sunset.sky_color_for(Quality::Simple);
    let balanced = sunset.sky_color_for(Quality::Balanced);
    assert!(simple.x > simple.z * 2.0, "the Simple sunset is no longer the orange this was measured against");
    assert!(balanced.z >= balanced.x, "the sky behind a Balanced sunset is orange: {balanced}");
}

/// Overcast has no beam to be warm. The colour goes with the
/// brightness rather than leaving a grey sky lit by an orange sun,
/// which is the arrangement that reads as a bug.
#[test]
fn a_storm_takes_the_colour_out_of_the_light() {
    let mut clear = at(0.25);
    let mut storm = at(0.25);
    storm.set_weather(primitive_shared::weather::Weather::Storm);
    // The overcast figure is eased, so it has to be given time to
    // arrive -- see `set_weather`.
    for _ in 0..2000 {
        clear.tick(0.05);
        storm.tick(0.05);
    }
    let spread = |c: Vec3| c.max_element() - c.min_element();
    assert!(
        spread(storm.sun_color()) < spread(clear.sun_color()) + 1e-3,
        "a storm was more strongly coloured than a clear sky"
    );
}

/// The light never jumps, and least of all at sunset.
///
/// **It used to jump hardest exactly there.** The curve is written
/// in two halves, one for the sun above the horizon and one for
/// below, and they were built from different numbers: the lower
/// half faded from 0.35 down to the night floor, the upper climbed
/// from the *night floor* up to noon. So the instant the sun
/// touched zero the light fell to 0.09 and the next instant it was
/// back at 0.35 -- a hole in the daylight, a fifth of a second wide
/// at this game's day length, at the one moment a player is looking
/// at the sky. Reported as "the evening darkens too abruptly".
///
/// Asserted as a bound on the step rather than as a value, because
/// the value is a design decision and the smoothness is not. A
/// thousand samples is one every 0.9 seconds of real time at the
/// default day length; a step of a twentieth across one of those is
/// already a visible change, and the old seam was five times that.
#[test]
fn the_daylight_never_steps_and_the_worst_of_it_is_not_at_sunset() {
    const SAMPLES: usize = 1000;
    const MOST: f32 = 0.05;

    let light_at = |t: f32| Sky::new(t, 900.0).clear_sun_intensity();

    let mut worst = (0.0_f32, 0.0_f32);
    let mut previous = light_at(0.0);
    for i in 1..=SAMPLES {
        let t = i as f32 / SAMPLES as f32;
        let now = light_at(t);
        let step = (now - previous).abs();
        if step > worst.1 {
            worst = (t, step);
        }
        previous = now;
    }
    assert!(
        worst.1 <= MOST,
        "the light steps by {} at {} of the day, which reads as a flicker",
        worst.1,
        worst.0,
    );

    // ...and specifically not at the horizon, which is where the
    // two halves meet and where the seam was.
    let before = light_at(0.749);
    let at = light_at(0.750);
    let after = light_at(0.751);
    assert!(
        before >= at && at >= after,
        "the light rises again at sunset: {before} then {at} then {after}",
    );
}

#[test]
fn noon_is_bright_and_midnight_is_not() {
    let noon = Sky::new(0.5, 600.0);
    let midnight = Sky::new(0.0, 600.0);
    assert!(noon.sun_intensity() > 0.9);
    assert!(midnight.sun_intensity() < 0.15);
    assert!(noon.sun_elevation() > 0.99);
    assert!(midnight.sun_elevation() < -0.99);
}

#[test]
fn the_sun_is_overhead_at_noon() {
    let noon = Sky::new(0.5, 600.0);
    // Light travels downward at noon.
    assert!(noon.sun_direction().y < -0.9);
}

#[test]
fn time_wraps_instead_of_running_away() {
    let mut sky = Sky::new(0.99, 10.0);
    sky.tick(1.0);
    assert!((0.0..1.0).contains(&sky.time_of_day), "{}", sky.time_of_day);
}

#[test]
fn weather_arrives_over_seconds_rather_than_between_two_frames() {
    use primitive_shared::weather::Weather;
    let mut sky = Sky::new(0.5, 100_000.0);
    sky.set_weather(Weather::Storm);
    assert_eq!(sky.overcast(), 0.0, "the message is instant, the sky is not");
    sky.tick(1.0);
    let after_a_second = sky.overcast();
    assert!(
        after_a_second > 0.0 && after_a_second < 0.5,
        "a front that arrives in a second is a switch: {after_a_second}"
    );
    for _ in 0..60 {
        sky.tick(0.5);
    }
    assert!((sky.overcast() - 1.0).abs() < 1e-3, "it never got there: {}", sky.overcast());
    // ...and it clears again, rather than only ever getting darker.
    sky.set_weather(Weather::Clear);
    for _ in 0..60 {
        sky.tick(0.5);
    }
    assert!(sky.overcast() < 1e-3, "the storm never lifted: {}", sky.overcast());
}

#[test]
fn a_storm_darkens_the_ground_and_not_only_the_sky() {
    // The half of `set_weather`'s promise that was never written.
    use primitive_shared::weather::Weather;
    let mut clear = Sky::new(0.5, 100_000.0);
    let mut storm = Sky::new(0.5, 100_000.0);
    storm.set_weather(Weather::Storm);
    for _ in 0..120 {
        clear.tick(0.5);
        storm.tick(0.5);
    }
    assert!(
        storm.sun_intensity() < clear.sun_intensity() * 0.7,
        "a storm at noon is as bright as a clear one: {} vs {}",
        storm.sun_intensity(),
        clear.sun_intensity()
    );
    // ...and it is still daylight. A storm is gloomy, not night.
    assert!(storm.sun_intensity() > Sky::new(0.0, 600.0).sun_intensity());
}

#[test]
fn a_rainy_noon_is_not_darker_than_the_night_it_is_blended_over() {
    // The sky colour used to dim the storm grey by an intensity that
    // already had the storm in it. Cheap to get wrong, and it comes
    // out as a noon darker than dusk.
    use primitive_shared::weather::Weather;
    let mut storm = Sky::new(0.5, 100_000.0);
    storm.set_weather(Weather::Storm);
    for _ in 0..120 {
        storm.tick(0.5);
    }
    let midnight = Sky::new(0.0, 600.0);
    let brightness = |c: Vec3| c.x + c.y + c.z;
    assert!(
        brightness(storm.sky_color()) > brightness(midnight.sky_color()) * 2.0,
        "a storm at noon looks like midnight: {:?}",
        storm.sky_color()
    );
}

#[test]
fn a_sync_across_the_midnight_wrap_takes_the_short_way() {
    let mut sky = Sky::new(0.99, 100_000.0);
    sky.on_time_sync(0.01, 0.01);
    for _ in 0..60 {
        sky.tick(1.0 / 60.0);
    }
    // Should have crossed 0.0 forward, not run backwards through noon.
    assert!(
        sky.time_of_day < 0.1 || sky.time_of_day > 0.98,
        "took the long way round: {}",
        sky.time_of_day
    );
}

#[test]
fn dusk_takes_minutes_rather_than_three_quarters_of_one() {
    // **"Ночь быстро наступает".** Two numbers made it: how steeply the
    // light falls once the sun is down (`TWILIGHT_FALL`) and how long a
    // day is (`ServerSettings::day_length_seconds`). Written apart, each
    // looked defensible -- a physically right twilight, a brisk day --
    // and together they were a sunset a player could miss by looking at
    // their inventory. So this holds them against each other, in the
    // seconds somebody actually waits: at the eighth power and a
    // fifteen-minute day it was 45 seconds, and the pair is only right
    // when measured as a pair.
    let day = primitive_server::settings::ServerSettings::default().day_length_seconds;
    // How much of the light between the night floor and dusk is left:
    // one at the moment the sun touches the horizon, nought once the
    // world is down on the floor the moon leaves it (see `MOONLESS`).
    let left = |t: f32| {
        let sky = Sky::new(t, day);
        let night = NIGHT_INTENSITY * (MOONLESS + (FULL_MOON - MOONLESS) * sky.moonlight());
        (sky.clear_sun_intensity() - night) / (DUSK_INTENSITY - night)
    };
    let mut seconds = 0.0f32;
    while seconds < day && left(0.75 + seconds / day) > 0.05 {
        seconds += 1.0;
    }
    // A share of the day rather than seconds: the day has been fifteen,
    // twenty and now thirty minutes long, and the fall of the light
    // stretches with it -- 107 seconds at twenty minutes, 160 at thirty.
    // What has to hold is that it is minutes, never the 45 seconds of
    // a fifteen-minute day at the old power.
    assert!(
        (0.07 * day..=0.10 * day).contains(&seconds) && seconds >= 90.0,
        "dusk lasts {seconds} seconds of a {day}-second day; it was 45 when a player said the night falls too fast"
    );
    // And the ends of the day are where they were: this stretched the
    // middle of the fall, it did not lift the night or dim the noon.
    assert!((Sky::new(0.5, day).clear_sun_intensity() - 1.0).abs() < 1e-6, "noon moved");
    assert!(left(0.0) < 0.001, "midnight is no longer on the floor: {}", left(0.0));
}

/// A sky that has been in `weather` for `seconds`, stepped at thirty
/// frames, starting clear.
fn weathered(weather: primitive_shared::weather::Weather, seconds: f32, mut each: impl FnMut(&Sky)) -> Sky {
    let mut sky = on_day(0.5, 12.5);
    sky.set_weather(weather);
    for _ in 0..(seconds * 30.0) as usize {
        sky.tick(1.0 / 30.0);
        each(&sky);
    }
    sky
}

#[test]
fn the_clouds_close_in_before_the_rain_falls_and_the_rain_stops_before_they_clear() {
    use primitive_shared::weather::Weather;
    let mut first_rain = None;
    let sky = weathered(Weather::Rain, 20.0, |sky| {
        if first_rain.is_none() && sky.rain_arrived() > 0.0 {
            first_rain = Some(sky.overcast());
        }
    });
    let covered = first_rain.expect("rain never arrived in twenty seconds of rain");
    assert!(
        covered >= Weather::Rain.intensity() * 0.45,
        "the first drops fell out of a sky only {covered:.2} overcast"
    );
    assert!((sky.rain_arrived() - 1.0).abs() < 1e-4, "the rain never reached full strength under a closed sky");

    let mut clearing = sky;
    clearing.set_weather(Weather::Clear);
    clearing.tick(1.0 / 30.0);
    assert_eq!(clearing.rain_arrived(), 0.0, "rain went on falling after the weather cleared");
    assert!(clearing.overcast() > 0.4, "the deck vanished with the rain instead of lingering");
}

#[test]
fn the_clouds_run_with_the_wind_and_faster_in_a_storm_than_on_a_fair_day() {
    use primitive_shared::weather::Weather;
    let travelled = |weather: Weather| {
        let mut sky = on_day(0.5, 12.5);
        sky.set_weather(weather);
        let mut sum = glam::Vec2::ZERO;
        let mut path = 0.0;
        let mut last = sky.cloud_drift();
        for _ in 0..(20.0 * 30.0) as usize {
            sky.tick(1.0 / 30.0);
            // Unwrapped, so a step across `CLOUD_WRAP` is not a jump.
            let step = sky.cloud_drift() - last;
            let step = step - (step / CLOUD_WRAP).round() * CLOUD_WRAP;
            sum += step;
            path += step.length();
            last = sky.cloud_drift();
        }
        // The wind a moment in, which is what it was over the run to a
        // few per cent: it veers over hours.
        let wind = primitive_shared::raft::wind(on_day(0.5, 12.5).world_days() + 10.0 / 900.0, weather);
        (sum, path, wind)
    };
    let (fair, fair_path, fair_wind) = travelled(Weather::Clear);
    let (storm, storm_path, storm_wind) = travelled(Weather::Storm);
    assert!(storm_wind.strength > fair_wind.strength, "the storm's wind is no stronger than a fair day's");
    assert!(storm_path > fair_path, "a storm deck moved {storm_path} and a fair one {fair_path}");
    for (moved, path, wind) in [(fair, fair_path, fair_wind), (storm, storm_path, storm_wind)] {
        let expected = (CLOUD_CALM_SPEED + CLOUD_WIND_SPEED * wind.strength) * CLOUD_SCALE * 20.0;
        assert!(
            (path / expected - 1.0).abs() < 0.15,
            "the deck moved {path} in twenty seconds of a wind that carries it {expected}"
        );
        // The drift runs against the wind (the layer is sampled at world
        // plus drift), so the deck itself goes the wind's way.
        let (sin, cos) = wind.toward.sin_cos();
        let along = -moved.normalize().dot(glam::Vec2::new(cos, sin));
        assert!(along > 0.9, "the deck ran {along:.2} along the wind it is blown by");
    }
}

/// **A rain cloud is darker than a fair one, and there is more of it.**
/// Read as source, for the reason the ambient floor's test is: the
/// property is three lines of `sky.wgsl`, and a test that needs an adapter
/// does not run in CI. `sky_repro` has the pictures.
#[test]
fn rain_clouds_are_darker_and_cover_more_of_the_sky_than_fair_ones() {
    let source = crate::engine::sky::wgsl().replace("\r\n", "\n");
    let luma = |v: &str| {
        let parts: Vec<f32> = v.split(',').map(|p| p.trim().parse::<f32>().expect("a number")).collect();
        0.2126 * parts[0] + 0.7152 * parts[1] + 0.0722 * parts[2]
    };
    for name in ["sunlit", "shaded"] {
        let line = source
            .lines()
            .find(|l| l.trim_start().starts_with(&format!("let {name} = mix(")))
            .unwrap_or_else(|| panic!("no `{name}` cloud colour in sky.wgsl"));
        let vectors: Vec<&str> = line.split("vec3<f32>(").skip(1).map(|v| v.split(')').next().unwrap()).collect();
        assert_eq!(vectors.len(), 2, "`{name}` is not a mix of two colours: {line}");
        assert!(line.contains("overcast"), "`{name}` does not follow the weather: {line}");
        assert!(luma(vectors[1]) < luma(vectors[0]) * 0.6, "the {name} side of a rain cloud is not much darker: {line}");
    }
    assert!(
        source.contains("let cover = mix(globals.sky_params.y, 0.94, overcast);"),
        "the deck no longer spreads toward nearly solid under weather"
    );
    assert!(
        source.contains("let drift = vec2<f32>(globals.glow_dir.y, globals.glow_dir.w);"),
        "the deck no longer drifts on the wind the CPU integrates"
    );
}

#[test]
fn a_bolt_lights_the_world_for_an_instant_and_then_leaves_it_as_dark_as_it_was() {
    // The flash is the whole of how a bolt is drawn -- no mesh, no
    // pass, no shape in the sky. See `Sky::strike`.
    let mut sky = Sky::new(0.5, 900.0);
    sky.set_weather(primitive_shared::weather::Weather::Storm);
    // Let the front arrive, so the comparison is storm against storm.
    for _ in 0..600 {
        sky.tick(0.05);
    }
    let dark = sky.sun_intensity();
    let grey = sky.sky_color();
    sky.strike();
    assert!(sky.flash() > 0.9, "the flash did not start at full");
    assert!(sky.sun_intensity() > dark, "a bolt did not light the ground");
    assert!(
        sky.sky_color().length() > grey.length(),
        "the cloud the bolt was inside did not light up"
    );
    // ...and it is gone in a fifth of a second, not a second.
    sky.tick(primitive_shared::lightning::FLASH_SECONDS * 0.5);
    assert!(sky.flash() < 0.3, "the flash held its brightness: {}", sky.flash());
    sky.tick(primitive_shared::lightning::FLASH_SECONDS);
    assert_eq!(sky.flash(), 0.0);
    // Back to the storm's own light -- near enough, because the sun
    // itself has moved a fraction of a degree in the meantime.
    assert!(
        (sky.sun_intensity() - dark).abs() < 0.01,
        "the world stayed brighter after the bolt: {} against {dark}",
        sky.sun_intensity()
    );
}

/// **The small sky is enlarged in flat squares, not in ramps.**
///
/// `fs_blit` used to be one linear fetch at the screen's own coordinate,
/// and at MEDIUM's third that is a three-pixel ramp across every edge of
/// the cloud grid: the deck was the one soft thing in a frame of sharp
/// texels. What has to hold is the shape of the arithmetic, worked here
/// as the shader works it: at three screen pixels a texel, the coordinate
/// sits on the texel's centre (one colour) for all but the last screen
/// pixel before the next texel, and the blend happens inside that one.
/// Read as source as well, so the bare fetch cannot come back unnoticed.
#[test]
fn the_small_sky_is_enlarged_in_flat_squares_and_not_in_ramps() {
    let source = bad_engine_render::targets::SKY_BLIT_WGSL.replace("\r\n", "\n");
    assert!(
        !source.contains("textureSample(sky_texture, sky_sampler, in.uv)"),
        "the sky is stretched with a bare linear fetch again"
    );
    assert!(source.contains("fwidth(texel)"), "the ramp is no longer one screen pixel wide");

    // The shader's own expression, for one axis.
    let fetched = |texel: f32, enlarged: f32| {
        let inside = ((texel.fract() - 0.5) * enlarged + 0.5).clamp(0.0, 1.0);
        texel.floor() + inside
    };
    // The three screen pixels between the centres of texels 4 and 5 (the
    // coordinate is shifted by half a texel, so centres are whole
    // numbers): the outer two read one texel each, exactly, and only the
    // one on the edge between them blends.
    let enlarged = 3.0;
    let read: Vec<f32> = (0..3).map(|screen| fetched(4.0 + (screen as f32 + 0.5) / enlarged, enlarged)).collect();
    assert_eq!(read[0], 4.0, "the pixel inside texel 4 blends: {read:?}");
    assert_eq!(read[2], 5.0, "the pixel inside texel 5 blends: {read:?}");
    assert!(read[1] > 4.0 && read[1] < 5.0, "the pixel on the edge does not blend: {read:?}");
    // Not enlarged at all, it is the plain linear coordinate again.
    for texel in [3.1f32, 3.5, 3.9] {
        assert!((fetched(texel, 1.0) - texel).abs() < 1e-6);
    }
}

/// **A night cloud is a little lighter than the night sky, not a lamp.**
///
/// The deck used to be dimmed by the sun to a fixed third of its noon
/// brightness and no further, while the sky behind it fell twenty-five
/// times over: photographed at 0.92 the clouds were 163 of 255 against a
/// sky of 53 and moonlit sand of 25 -- the brightest thing in a night frame.
/// The shader now scales a cloud by the air's luminance below
/// `CLOUD_DARK_BELOW`. This works the shader's own arithmetic through on
/// the CPU's sky for the two midnights the moon makes, and for the two
/// days the threshold must leave alone, reading the threshold from the
/// source so the two cannot drift apart.
#[test]
fn a_night_cloud_is_a_little_lighter_than_the_night_sky() {
    let source = crate::engine::sky::wgsl().replace("\r\n", "\n");
    assert!(
        source.contains("cloud = cloud * min(air / CLOUD_DARK_BELOW, 1.0);"),
        "the cloud no longer dims with the air after dark"
    );
    assert!(
        source.contains("colour = mix(colour - stars * (amount * edge_on), cloud, amount * edge_on * 0.96);"),
        "the stars show through a night cloud again"
    );
    let threshold: f32 = source
        .lines()
        .find_map(|l| l.strip_prefix("const CLOUD_DARK_BELOW: f32 = "))
        .and_then(|v| v.trim_end_matches(';').parse().ok())
        .expect("sky.wgsl declares CLOUD_DARK_BELOW");
    let settings = crate::settings::ClientSettings::default();
    let air = |sky: &Sky| crate::engine::fog::Fog::for_frame(&settings, sky, 12, true, None).color;
    // A fair cloud's sunlit side through the shader's two scales.
    let cloud_luma = |sky: &Sky| {
        let floor = Vec3::new(0.30, 0.33, 0.42).lerp(Vec3::ONE, sky.sun_intensity().clamp(0.0, 1.0));
        let lit = Vec3::new(1.02, 0.99, 0.95) * floor;
        lit.dot(LUMA) * (air(sky).dot(LUMA) / threshold).min(1.0)
    };
    // The overhead sky the cloud is seen against: the fog colour times
    // the graded zenith tint `fs_sky` takes it to.
    let sky_luma = |sky: &Sky| (air(sky) * Vec3::new(0.57, 0.72, 1.10)).dot(LUMA);

    for (name, sky) in [("a full moon", on_day(0.0, 1.0)), ("a new moon", on_day(0.0, 5.0)), ("0.92", on_day(0.92, 1.92))] {
        let ratio = cloud_luma(&sky) / sky_luma(&sky);
        assert!(
            (1.1..=2.5).contains(&ratio),
            "under {name} a cloud is {ratio:.2} times the sky behind it (cloud {:.4}, sky {:.4})",
            cloud_luma(&sky),
            sky_luma(&sky)
        );
    }
    // The day is not touched: clear noon and a storm at noon keep the
    // scale at one.
    let storm = weathered(primitive_shared::weather::Weather::Storm, 30.0, |_| {});
    for (name, sky) in [("noon", on_day(0.5, 1.5)), ("a storm at noon", storm), ("sunset", on_day(0.745, 1.745))] {
        let lum = air(&sky).dot(LUMA);
        assert!(lum >= threshold, "{name} dims its clouds: the air is {lum:.3}");
    }
}

/// A shooting star is a thing of the dark: none in daylight, none in the
/// dusk, none through cloud -- and some at night, or the rule is a wall.
#[test]
fn shooting_stars_fall_only_in_a_dark_clear_sky() {
    let day = 1200.0f32;
    let mut sky = Sky::new(0.0, day);
    let (mut night, mut dark_seconds) = (0u32, 0.0f32);
    // A whole day from midnight, the server's word every second.
    for second in 0..day as u32 {
        let days = 3.0 + f64::from(second) / f64::from(day);
        sky.on_time_sync(days.fract() as f32, days as f32);
        for _ in 0..60 {
            sky.tick(1.0 / 60.0);
            let dark = sky.sun_elevation() <= METEOR_SUN_BELOW;
            dark_seconds += if dark { 1.0 / 60.0 } else { 0.0 };
            if sky.meteor().is_some() {
                assert!(dark, "a shooting star with the sun at {:.2}", sky.sun_elevation());
                night += 1;
                let clear = sky.overcast;
                sky.overcast = 0.6;
                assert!(sky.meteor().is_none(), "a shooting star through cloud");
                sky.overcast = clear;
            }
        }
    }
    assert!(dark_seconds > 0.0 && night > 0, "no shooting star in {dark_seconds:.0} s of dark");
}

/// Vivid's sun reddens further than Balanced's as it sinks, is the same
/// noon, and its moon and its shade are bluer: the light of the hour drawn
/// harder.
///
/// **Chosen by how high the sun stands, not by the clock.** It was four
/// fixed hours, and the first of them, 0.62, has the sun high enough to be
/// almost noon's colour, where the two steps differ by under a hundredth
/// on purpose (noon is held where it was): the test failed on a property
/// nobody had asked for. Every hour between afternoon and sunset whose sun
/// is under the honey stop (`sun_color_for`) is asked instead.
#[test]
fn the_vivid_sun_reddens_further_as_it_sinks_and_its_moon_is_bluer() {
    use crate::engine::lighting::Quality;
    let red = |c: Vec3| c.x - c.z;
    let mut asked = 0;
    for step in 0..=40 {
        let hour = 0.60 + step as f32 * 0.0035;
        let sky = at(hour);
        let e = sky.sun_elevation();
        if !(0.0..0.45).contains(&e) {
            continue;
        }
        asked += 1;
        let (balanced, vivid) = (sky.sun_color_for(Quality::Balanced), sky.sun_color_for(Quality::Vivid));
        assert!(red(vivid) > red(balanced) + 0.02, "at {hour} (sun {e:.2} up) Vivid's sun {vivid} is not redder than {balanced}");
    }
    assert!(asked >= 5, "only {asked} hours with a low sun between 0.60 and 0.74");
    assert_eq!(at(0.5).sun_color_for(Quality::Vivid), at(0.5).sun_color_for(Quality::Balanced), "noon moved");
    let blue = |c: Vec3| c.z - c.x;
    let night = at(0.0);
    assert!(blue(night.sun_color_for(Quality::Vivid)) > blue(night.sun_color_for(Quality::Balanced)), "the moon is not bluer");
    let shade = |q| blue(at(0.5).fill_color_for(q));
    assert!(shade(Quality::Vivid) > shade(Quality::Balanced), "Vivid's shade is not bluer than Balanced's");
}
