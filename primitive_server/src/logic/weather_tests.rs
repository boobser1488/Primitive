use super::*;

/// Runs the sky forward, collecting every change it announces.
fn run(sky: &mut Sky, seconds: f32) -> Vec<Weather> {
    let mut changes = Vec::new();
    let mut elapsed = 0.0;
    while elapsed < seconds {
        if let Some(next) = sky.step(1.0) {
            changes.push(next);
        }
        elapsed += 1.0;
    }
    changes
}

#[test]
fn a_new_world_opens_dry() {
    // The first minutes are the ones where a player is learning what
    // everything is. A downpour teaches them the rain first.
    let sky = Sky::seeded(1);
    assert_eq!(sky.weather(), Weather::Clear);
    assert!(sky.remaining() >= SPELL_SECONDS.start);
}

#[test]
fn the_weather_eventually_changes_and_eventually_stops() {
    let mut sky = Sky::seeded(20260817);
    let changes = run(&mut sky, 12.0 * 3600.0);
    assert!(!changes.is_empty(), "half a day and the sky never moved");
    assert!(
        changes.iter().any(|w| w.is_wet()),
        "half a day and it never rained"
    );
    assert!(
        changes.iter().any(|w| !w.is_wet()),
        "it started raining and never stopped"
    );
}

#[test]
fn most_of_a_session_is_dry() {
    // The asymmetry in `roll` stated as the thing it is for. A world
    // that rains half the time makes the fire unbuildable and the
    // weather background noise rather than an event.
    let mut sky = Sky::seeded(7);
    let mut wet_seconds = 0.0;
    for _ in 0..(6 * 3600) {
        sky.step(1.0);
        if sky.weather().is_wet() {
            wet_seconds += 1.0;
        }
    }
    let fraction = wet_seconds / (6.0 * 3600.0);
    assert!(
        fraction < 0.45,
        "it rained {}% of six hours",
        (fraction * 100.0) as i32
    );
    assert!(fraction > 0.0, "six hours without a drop");
}

#[test]
fn the_same_weather_twice_is_not_announced_twice() {
    // Two spells of clear in a row are one clear sky as far as
    // anybody watching is concerned, and a broadcast for it is a
    // message that says nothing.
    let mut sky = Sky::seeded(3);
    let changes = run(&mut sky, 6.0 * 3600.0);
    for pair in changes.windows(2) {
        assert_ne!(pair[0], pair[1], "the same weather was announced twice running");
    }
}

#[test]
fn rain_gives_way_to_clear_rather_than_to_more_rain() {
    let mut sky = Sky::seeded(11);
    sky.set(Weather::Storm);
    sky.release();
    // Wind it to the end of the spell.
    while sky.step(1.0).is_none() {}
    assert_eq!(sky.weather(), Weather::Clear);
}

#[test]
fn an_operator_gets_the_sky_they_asked_for_and_keeps_it() {
    // The whole point of holding it. A command that is overwritten
    // forty seconds later by a countdown that was already running is
    // not a command, it is a suggestion.
    let mut sky = Sky::seeded(99);
    assert!(sky.set(Weather::Storm));
    assert!(sky.is_held());
    run(&mut sky, 4.0 * 3600.0);
    assert_eq!(sky.weather(), Weather::Storm, "the countdown overrode the operator");

    // ...and setting the same weather again is not a change worth
    // telling anybody about.
    assert!(!sky.set(Weather::Storm));

    sky.release();
    assert!(!sky.is_held());
    let changes = run(&mut sky, 6.0 * 3600.0);
    assert!(!changes.is_empty(), "releasing it left the sky stuck");
}

#[test]
fn a_zero_or_negative_tick_changes_nothing() {
    // A server that hitches, or a test that steps by nothing.
    let mut sky = Sky::seeded(5);
    let before = sky.remaining();
    assert!(sky.step(0.0).is_none());
    assert!(sky.step(-4.0).is_none());
    assert_eq!(sky.remaining(), before);
}

#[test]
fn a_dry_spell_holds_the_rain_off_and_ends_in_a_storm() {
    let mut sky = Sky::seeded(31);
    sky.set_dry_spell(true);
    let changes = run(&mut sky, 12.0 * 3600.0);
    assert!(changes.iter().all(|w| !w.is_wet()), "it rained in a drought: {changes:?}");
    assert!(!sky.weather().is_wet());
    sky.set_dry_spell(false);
    assert_eq!(sky.coming().map(|(w, _)| w), Some(Weather::Storm), "the drought did not break in a storm");
    assert!(sky.coming().is_some_and(|(_, s)| s <= BREAKS_WITHIN_SECONDS));
    let changes = run(&mut sky, BREAKS_WITHIN_SECONDS + 1.0);
    assert_eq!(changes.first(), Some(&Weather::Storm));
}

#[test]
fn a_drought_that_starts_or_ends_under_a_held_sky_is_kept_when_the_hold_goes() {
    // Started while held: the shower that was queued is not let fall in
    // the drought when the operator lets go.
    let mut sky = Sky::seeded(41);
    sky.set(Weather::Rain);
    // A storm in the queue, as the countdown could have left one.
    sky.next = Weather::Storm;
    sky.set_dry_spell(true);
    sky.release();
    assert_ne!(sky.coming().map(|(w, _)| w), Some(Weather::Storm), "a storm was left queued in a drought");
    assert!(sky.coming().is_some_and(|(w, _)| !w.is_wet()));

    // Ended while held: the storm that breaks it comes when the hold goes.
    let mut sky = Sky::seeded(42);
    sky.set_dry_spell(true);
    sky.set(Weather::Clear);
    sky.set_dry_spell(false);
    sky.release();
    assert_eq!(sky.coming().map(|(w, _)| w), Some(Weather::Storm), "the drought ended under a held sky and no storm came");
    assert!(sky.coming().is_some_and(|(_, s)| s <= BREAKS_WITHIN_SECONDS));
}

#[test]
fn a_seeded_sky_is_the_same_sky_twice() {
    let mut a = Sky::seeded(1234);
    let mut b = Sky::seeded(1234);
    assert_eq!(run(&mut a, 3.0 * 3600.0), run(&mut b, 3.0 * 3600.0));
}

#[test]
fn the_weather_that_was_coming_is_the_weather_that_comes() {
    // The forecast fishing reads is not a guess about the sky: it is
    // the sky's own next spell, and it arrives when it said it would.
    let mut sky = Sky::seeded(424242);
    for _ in 0..40 {
        let (next, in_seconds) = sky.coming().expect("a free sky knows what is next");
        // Stepped until the spell turns over, which is the countdown
        // jumping back up.
        let mut waited = 0.0;
        loop {
            let before = sky.remaining();
            sky.step(1.0);
            waited += 1.0;
            if sky.remaining() > before || waited > in_seconds + 2.0 {
                break;
            }
        }
        assert!((waited - in_seconds).abs() <= 1.0, "the spell was due in {in_seconds} s and ended after {waited}");
        assert_eq!(sky.weather(), next, "the forecast said {next:?}");
    }
    // Rain is never forecast after rain, which is `roll_after`'s rule
    // asked one spell early.
    let mut wet = Sky::seeded(8);
    wet.set(Weather::Rain);
    wet.release();
    assert_eq!(wet.coming().map(|(w, _)| w), Some(Weather::Clear));
    // ...and an operator's sky has no forecast.
    wet.set(Weather::Storm);
    assert_eq!(wet.coming(), None);
}
