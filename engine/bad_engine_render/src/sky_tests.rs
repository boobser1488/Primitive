use super::*;

/// A day of twenty minutes, a sync every two seconds: the numbers the game
/// this was written for runs, though the clock cares about neither.
const DAY: f32 = 1200.0;
const SYNC: f32 = 2.0;

fn seconds_of_day(clock: &SkyClock) -> f64 {
    f64::from(clock.world_days()) * f64::from(DAY)
}

/// **A clock nobody has spoken to runs at the day's pace** -- the menu's
/// backdrop, a tool's picture -- and a day of it is exactly one turn.
#[test]
fn a_clock_no_server_has_spoken_to_runs_at_the_days_pace() {
    let mut clock = SkyClock::new(0.25, DAY, SYNC);
    for _ in 0..1200 {
        clock.tick(1.0);
    }
    assert!((clock.world_days() - 1.25).abs() < 1e-4, "a day of seconds left it at {}", clock.world_days());
    assert!((clock.time_of_day() - 0.25).abs() < 1e-4, "{}", clock.time_of_day());
}

/// **A synced clock is never more than one sync ahead of the server's
/// word, however long the server is held** -- the client running twenty
/// seconds of sun ahead of a stalled server is the bug this was written
/// against -- and it never runs backwards.
#[test]
fn a_synced_clock_never_runs_more_than_one_sync_past_the_servers_word() {
    let mut clock = SkyClock::new(0.5, DAY, SYNC);
    clock.on_welcome(0.5, 0.5, 0);
    let told = f64::from(clock.world_days());
    let mut last = told;
    for _ in 0..(20 * 60) {
        clock.tick(1.0 / 60.0);
        let now = f64::from(clock.world_days());
        assert!(now >= last, "the clock ran backwards: {last} then {now}");
        last = now;
    }
    let ahead = (last - told) * f64::from(DAY);
    assert!(ahead <= f64::from(SYNC) + 1e-3, "twenty seconds of silence ran it {ahead:.2} seconds past the server's word");
}

/// **A clock somebody set is jumped onto; one that merely drifted is
/// glided to.** A `/time` of a few minutes eased in over a second or two
/// is the sun visibly sliding to where somebody had just put it.
#[test]
fn a_clock_somebody_set_is_jumped_onto_and_a_drifted_one_is_glided_to() {
    let mut clock = SkyClock::new(0.5, DAY, SYNC);
    clock.on_welcome(0.5, 0.5, 3);
    clock.on_server_sync(0.5, 0.5, 3);
    clock.tick(1.0 / 60.0);

    // Five minutes of a twenty-minute day later, the count has moved.
    let later = 0.5 + 0.25;
    clock.on_server_sync(later % 1.0, later, 4);
    clock.tick(1.0 / 60.0);
    assert!((clock.world_days() - later).abs() < 1e-6, "a set clock was not jumped onto: {}", clock.world_days());

    // Three seconds behind the server, the count the same: a glide.
    let drifted = later + 3.0 / DAY;
    let before = seconds_of_day(&clock);
    clock.on_server_sync(drifted % 1.0, drifted, 4);
    clock.tick(1.0 / 60.0);
    let moved = seconds_of_day(&clock) - before;
    assert!(moved < 1.0, "a drift of seconds was jumped across ({moved:.2} seconds in one frame)");
}

/// **The sun's circle, read at the quarter-days**: up at six in the
/// morning, overhead at noon, down at six, under the ground at midnight --
/// and a direction of travel that points down at noon.
#[test]
fn the_sun_rises_at_a_quarter_stands_over_at_a_half_and_sets_at_three_quarters() {
    assert!(sun_elevation(0.25).abs() < 1e-6);
    assert!((sun_elevation(0.5) - 1.0).abs() < 1e-6);
    assert!(sun_elevation(0.75).abs() < 1e-5);
    assert!((sun_elevation(0.0) + 1.0).abs() < 1e-6);
    assert!(sun_direction(0.5).y < -0.9, "the noon sun's light does not travel down: {}", sun_direction(0.5));
    // The full moon stands opposite the sun, and the new moon beside it.
    let opposite = moon_direction(0.5, 0.5).dot(sun_direction(0.5));
    assert!(opposite < 0.0, "the full moon is not across the sky from the sun: {opposite}");
    assert!((moon_direction(0.5, 0.0) - sun_direction(0.5)).length() < 1e-5, "the new moon is not beside the sun");
}

/// **A cover eases toward the weather and stops there**, either way, and a
/// negative step (a clock that ran backwards for a frame) moves nothing.
#[test]
fn a_cover_eases_toward_the_weather_and_stops_on_it() {
    let rising = ease_toward(0.0, 1.0, 1.0 / 12.0, 6.0);
    assert!((rising - 0.5).abs() < 1e-6, "{rising}");
    assert_eq!(ease_toward(0.95, 1.0, 1.0 / 12.0, 6.0), 1.0, "it overshot the weather");
    assert_eq!(ease_toward(0.05, 0.0, 1.0 / 12.0, 6.0), 0.0, "it undershot a clearing sky");
    assert_eq!(ease_toward(0.3, 1.0, 1.0 / 12.0, -5.0), 0.3, "a negative frame moved the sky");
}
