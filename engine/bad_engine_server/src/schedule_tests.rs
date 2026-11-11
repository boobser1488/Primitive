use super::*;

const PERIOD: Duration = Duration::from_millis(50);

/// Runs the loop's arithmetic for `seconds` of wall, every wake coming
/// `late(i)` after it was asked for and every tick costing a third of a
/// millisecond, and counts the ticks.
fn ticks_in(seconds: u64, late: impl Fn(usize) -> Duration) -> usize {
    let start = Instant::now();
    let end = start + Duration::from_secs(seconds);
    let mut schedule = TickSchedule::new(start, PERIOD);
    let mut now = start;
    let mut ran = 0;
    loop {
        // The loop asks to wake at `due`; a wake asked for in the past
        // is immediate, and either way the scheduler adds its lateness.
        now = now.max(schedule.due()) + late(ran);
        if now > end {
            return ran;
        }
        schedule.woke(now);
        ran += 1;
        now += Duration::from_micros(300);
    }
}

#[test]
fn a_server_whose_every_wake_is_a_few_milliseconds_late_still_runs_twenty_ticks_a_second() {
    // The night check's machine: the thread handed back 3 to 15 ms late,
    // every time. Delay made that 12.5-17 ticks a second.
    let pattern = [3, 8, 15, 12, 5, 9, 15, 4];
    let ran = ticks_in(60, |i| Duration::from_millis(pattern[i % pattern.len()]));
    assert!((1190..=1200).contains(&ran), "{ran} ticks in a minute of late wakes, not 1200");
}

#[test]
fn a_hitch_shorter_than_a_pause_is_made_up_and_does_not_shift_the_grid() {
    // Half a second lost once a second -- a machine paging, a burst of
    // somebody else's work -- and still twenty a second over a minute.
    let ran = ticks_in(60, |i| if i % 20 == 0 { Duration::from_millis(500) } else { Duration::ZERO });
    assert!((1190..=1200).contains(&ran), "{ran} ticks in a minute with a hitch a second, not 1200");
    let start = Instant::now();
    let mut schedule = TickSchedule::new(start, PERIOD);
    schedule.woke(start + PERIOD + Duration::from_millis(500));
    assert_eq!(schedule.due(), start + 2 * PERIOD, "a late tick moved the grid instead of being caught up");
}

#[test]
fn a_night_asleep_is_not_caught_up_in_a_burst_of_ticks() {
    let start = Instant::now();
    let mut schedule = TickSchedule::new(start, PERIOD);
    let morning = start + Duration::from_secs(8 * 3600);
    schedule.woke(morning);
    assert_eq!(schedule.due(), morning + PERIOD, "the night was owed as ticks");
    // ...and a stall just past the pause line is the same.
    let mut schedule = TickSchedule::new(start, PERIOD);
    let after = start + PERIOD + PAUSE_GAP + PERIOD + Duration::from_millis(1);
    schedule.woke(after);
    assert_eq!(schedule.due(), after + PERIOD);
}
