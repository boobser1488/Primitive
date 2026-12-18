use super::*;

/// Twenty ticks a second, a day of a hundred seconds: two thousand ticks a day.
fn clock(start_days: f32) -> WorldClock {
    WorldClock::new(start_days, 100.0, 20.0)
}

#[test]
fn a_day_of_ticks_is_one_day_on_the_calendar_and_the_hour_comes_round() {
    let clock = clock(3.25);
    for _ in 0..2000 {
        clock.advance();
    }
    assert_eq!(clock.tick(), 2000);
    assert!((clock.world_days() - 4.25).abs() < 1e-4, "{}", clock.world_days());
    assert!((clock.time_of_day() - 0.25).abs() < 1e-4, "{}", clock.time_of_day());
}

#[test]
fn a_clock_nobody_advances_reads_the_same_however_long_the_wall_runs() {
    // The bug the tick count replaced: an origin taken from the wall moved
    // the hour through a held world.
    let clock = clock(0.5);
    let before = (clock.world_days(), clock.time_of_day());
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert_eq!((clock.world_days(), clock.time_of_day()), before);
}

#[test]
fn setting_the_hour_keeps_the_day_and_is_counted_as_a_jump() {
    let clock = clock(7.9);
    clock.set_time_of_day(0.25);
    assert!((clock.world_days() - 7.25).abs() < 1e-4, "{}", clock.world_days());
    assert_eq!(clock.jumps(), 1);
    // ...and runs on from where it was set, not from where it was.
    for _ in 0..1000 {
        clock.advance();
    }
    assert!((clock.time_of_day() - 0.75).abs() < 1e-4, "{}", clock.time_of_day());
}

#[test]
fn moving_the_calendar_carries_the_hour_in_the_fraction() {
    let clock = clock(0.0);
    clock.advance();
    clock.set_world_days(30.5);
    assert!((clock.world_days() - 30.5).abs() < 1e-4);
    assert!((clock.time_of_day() - 0.5).abs() < 1e-4);
    assert_eq!(clock.jumps(), 1);
}

#[test]
fn the_hour_wraps_at_midnight_but_the_days_never_do() {
    let clock = clock(0.99);
    for _ in 0..40 {
        clock.advance();
    }
    assert!(clock.world_days() > 1.0, "the day count forgot a midnight");
    assert!(clock.time_of_day() < 0.02, "{}", clock.time_of_day());
}
