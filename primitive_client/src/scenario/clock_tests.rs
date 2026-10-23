//! The sky a client draws, held against the server's clock on every frame.
//!
//! **"The day runs on the client, not on the server."** The sun, the moon,
//! the stars, the light, the seasons' pictures and the F3 clock are all read
//! off one number on this side (`Sky::world_days`), and that number used to
//! run on the client's own frames and be pulled back toward the server's
//! every two seconds. So a server that stopped -- held still under a phone in
//! a pocket, stalled, too slow for its tick rate -- had a client whose sun ran
//! on and was then hauled backwards across the sky, and a `/time` of a few
//! minutes slid the sun there over a second instead of putting it there.
//!
//! Each scenario here runs the real in-process server on the frame's clock
//! (`ticks_by_hand`) and, on every frame, measures how many seconds of the
//! day the client's sky is ahead of the server's world time. The bounds are
//! what a player could tell: never ahead by more than one sync's worth
//! (`TIME_SYNC_SECONDS`), never running backwards except when somebody set
//! the clock, and back on the server's hour within a few seconds of anything.

use super::*;
use primitive_shared::protocol::TIME_SYNC_SECONDS;

/// One of the server's ticks, in seconds: as finely as its clock moves.
fn tick(s: &Scenario) -> f32 {
    1.0 / s.tick_hz
}

/// How many seconds of the day the sky this client draws is ahead of the
/// server's world time -- behind is negative.
fn ahead(s: &Scenario) -> f32 {
    ((f64::from(s.sky.world_days()) - f64::from(s.server().world_days())) * f64::from(s.welcome.day_length_seconds)) as f32
}

/// What a stretch of frames did to the client's sky against the server's.
#[derive(Debug)]
struct Watched {
    /// The furthest the client's sky ran ahead of the server, in seconds of
    /// the day.
    most_ahead: f32,
    /// ...and fell behind it, as a negative number.
    most_behind: f32,
    /// The largest single step backwards the client's sun took, in seconds
    /// of the day. Nought is a sun that only ever went one way.
    backwards: f32,
}

impl Watched {
    fn new() -> Self {
        Self { most_ahead: f32::MIN, most_behind: f32::MAX, backwards: 0.0 }
    }
}

/// `seconds` of this client's frames, measuring after every one.
fn watch(s: &mut Scenario, seconds: f32, seen: &mut Watched) {
    let day = s.welcome.day_length_seconds;
    for _ in 0..(seconds / FRAME).round() as u32 {
        let before = s.sky.world_days();
        s.frame();
        let gap = ahead(s);
        seen.most_ahead = seen.most_ahead.max(gap);
        seen.most_behind = seen.most_behind.min(gap);
        seen.backwards = seen.backwards.max((before - s.sky.world_days()) * day);
    }
}

#[test]
fn a_client_draws_the_servers_sun_on_every_frame_of_a_minute() {
    let mut s = Scenario::new();
    s.seconds(1.0);
    let mut seen = Watched::new();
    watch(&mut s, 60.0, &mut seen);
    println!("[clock] a minute on the frame's clock: {seen:?}");
    assert!(seen.most_ahead <= tick(&s) + FRAME, "the client's sun ran ahead of the server's: {seen:?}");
    assert!(seen.most_behind >= -0.25, "the client's sun fell behind the server's: {seen:?}");
    assert!(seen.backwards <= 0.0, "the sun went backwards with nobody touching the clock: {seen:?}");
}

#[test]
fn a_server_held_still_holds_the_sun_its_client_draws() {
    // The embedded server held (`Server::set_paused`) while the client goes
    // on drawing -- what a remote server that has stopped looks like from
    // the client, and what the frames between a phone's surface coming back
    // and its server being let go are.
    let mut s = Scenario::new();
    s.seconds(1.0);
    s.server().set_paused(true);
    let held = s.server().world_days();
    let mut seen = Watched::new();
    watch(&mut s, 20.0, &mut seen);
    assert_eq!(s.server().world_days(), held, "the server's hour moved while it was held still");
    println!("[clock] twenty seconds held: {seen:?}");
    assert!(
        seen.most_ahead <= TIME_SYNC_SECONDS + tick(&s),
        "the client's sun ran on past the server's by {:.1} s while the server was held",
        seen.most_ahead
    );

    s.server().set_paused(false);
    let mut back = Watched::new();
    watch(&mut s, 5.0, &mut back);
    println!("[clock] five seconds let go: {back:?}");
    assert!(seen.backwards <= 0.0 && back.backwards <= 0.0, "the sun went backwards: held {seen:?}, let go {back:?}");
    assert!(ahead(&s).abs() <= 0.25, "five seconds after the server was let go the sun is {:.2} s off it", ahead(&s));
}

#[test]
fn a_server_at_half_its_pace_never_has_its_clients_sun_run_ahead_or_backwards() {
    // A second running and a second held, for half a minute: a server that
    // keeps half the time it should, as an overloaded one does.
    let mut s = Scenario::new();
    s.seconds(1.0);
    let mut seen = Watched::new();
    for _ in 0..15 {
        s.server().set_paused(true);
        watch(&mut s, 1.0, &mut seen);
        s.server().set_paused(false);
        watch(&mut s, 1.0, &mut seen);
    }
    println!("[clock] half a minute at half pace: {seen:?}");
    assert!(seen.backwards <= 0.0, "the sun went backwards on a slow server: {seen:?}");
    assert!(seen.most_ahead <= TIME_SYNC_SECONDS + tick(&s), "the client's sun ran ahead of a slow server: {seen:?}");
}

#[test]
fn a_time_set_on_the_server_is_the_clients_sun_on_the_next_frame() {
    // Forward and back by a hundredth of a day -- eighteen seconds of a
    // thirty-minute day, under the size the client used to tell a jump by --
    // and then across most of the day.
    let mut s = Scenario::new();
    s.seconds(1.0);
    for step in [0.01, -0.01, 0.4] {
        let hour = (s.server().world_days().rem_euclid(1.0) + step).rem_euclid(1.0);
        s.server().console_command(&format!("/time {hour}"));
        s.frames(2);
        let gap = ahead(&s);
        println!("[clock] /time {hour:.3} ({step:+}): {gap:.3} s off on the second frame");
        assert!(
            gap.abs() <= tick(&s) + FRAME,
            "a /time {step:+} of the day left the client's sun {gap:.2} s off the server's on the next frame"
        );
        let mut seen = Watched::new();
        watch(&mut s, 3.0, &mut seen);
        assert!(seen.backwards <= 0.0, "the sun went backwards after the /time it was put at: {seen:?}");
    }
}

#[test]
fn the_clients_calendar_turns_at_midnight_with_the_servers() {
    let mut s = Scenario::new();
    s.seconds(1.0);
    s.server().console_command("/time 0.998");
    let mut seen = Watched::new();
    // 0.002 of a day is 3.6 seconds of a thirty-minute one: across midnight
    // with seconds to spare.
    watch(&mut s, 8.0, &mut seen);
    println!("[clock] across midnight: {seen:?}");
    assert!(s.server().world_days().fract() < 0.5, "the server never reached the next day");
    assert_eq!(s.sky.world_days().floor(), s.server().world_days().floor(), "the client's calendar is on another day");
    assert!(seen.backwards <= 0.0 && seen.most_ahead <= tick(&s) + FRAME && seen.most_behind >= -0.25, "{seen:?}");
}

#[test]
fn long_frames_leave_the_sun_where_the_server_has_it() {
    // Every frame a fifth of a second -- past the tenth `run` clamps the
    // body's step at, which the sky is not clamped by.
    let mut s = Scenario::with_long_frames(super::scenario_settings(), 12);
    s.seconds(1.0);
    let mut seen = Watched::new();
    watch(&mut s, 20.0, &mut seen);
    println!("[clock] long frames: {seen:?}");
    assert!(seen.backwards <= 0.0, "the sun went backwards on long frames: {seen:?}");
    assert!(seen.most_ahead <= tick(&s) + s.took, "the sun ran ahead on long frames: {seen:?}");
    assert!(seen.most_behind >= -0.5, "the sun fell behind on long frames: {seen:?}");
}

#[test]
fn a_client_that_stopped_drawing_picks_the_sun_up_where_the_server_has_it() {
    // The client's frames stop for three seconds -- a hitch, a window
    // dragged -- while the server keeps its own clock and goes on.
    let mut s = Scenario::with_a_server_on_its_own_clock(super::scenario_settings());
    s.seconds(1.0);
    std::thread::sleep(Duration::from_secs(3));
    let mut seen = Watched::new();
    watch(&mut s, 3.0, &mut seen);
    println!("[clock] after a three-second hitch: {seen:?}, now {:.3} s off", ahead(&s));
    assert!(seen.backwards <= 0.0, "the sun went backwards after a hitch: {seen:?}");
    // The server's own wall clock moves between the frame and the reading,
    // so "ahead" is held to a tick and a frame of slack, not to nothing.
    assert!(seen.most_ahead <= tick(&s) + FRAME, "the sun ran ahead of the server after a hitch: {seen:?}");
    assert!(ahead(&s).abs() <= 0.25, "three seconds after a hitch the sun is {:.2} s off the server's", ahead(&s));
}
