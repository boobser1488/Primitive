//! **The globe, played** (`docs/world/sphere_plan.md`, step 4): a walk round
//! the eightieth parallel, a raft rowed over the seam, and the two players
//! either side of the date line -- on a Small globe, made by the scenario's
//! own server the way a new world is (`ServerSettings::world_edition`), with
//! the anticheat on.
//!
//! A globe's rows are rings of their parallels (`Wrap::rings_about_home`):
//! the server keeps every row's x in the ring centred on home, and the
//! generator cuts each ring at the seam, under the sea (`WorldGen::seam`).
//! These are the two lines a player can cross that a cylinder does not have.

use super::planet_tests::{either_side_of_the_line, no_corrections, over_the_line, planet_settings_in, Line};
use super::*;
use primitive_shared::types as t;
use primitive_shared::worldgen::Edition;
use primitive_shared::wrap::Row;

fn globe_settings() -> primitive_server::settings::ServerSettings {
    planet_settings_in(Some(Edition::Globe))
}

/// The world z of a parallel, from the globe's own poles (`Wrap::poles`):
/// north is the lesser z.
fn z_of(wrap: primitive_shared::wrap::Wrap, degrees_north: f64) -> i32 {
    let (north, south) = wrap.poles().expect("a globe");
    let equator = (north + south) / 2.0;
    (equator - degrees_north / 90.0 * (south - north) / 2.0).round() as i32
}

/// **Walking east round the eightieth parallel comes home in a fifth of the
/// equator's walk.** The row there is a ring of its parallel, `cos 80°` of
/// the equator to a chunk -- on the cylinder it was the whole lap -- and a
/// player who goes a ring east is back where they set out: the server keeps
/// them in its range at every leg, the ground under their feet at the end
/// is the ground they left, and the last stretch is walked for real over
/// the date line at eighty degrees with never a correction.
///
/// **Time-scaled**: the ring is ten kilometres of ice, two hours of walking.
/// The legs between are teleports a quarter of the ring each, every one a
/// real one the anticheat judges (`Scenario::stand_at`), and what is
/// checked at each is what the walk would have to keep: where the server
/// has the player against where the client walked them.
#[test]
fn walking_east_round_the_eightieth_parallel_comes_home_in_a_fifth_of_the_equators_walk() {
    let wrap = Line::find_in(Edition::Globe, 0).wrap;
    let z = z_of(wrap, 80.0);
    let line = Line::find_in(Edition::Globe, z);
    let row = Row::of_block(z);
    let ring = wrap.ring(row).expect("a ring");
    let equator = wrap.circumference().expect("a planet");
    let share = f64::from(ring) / f64::from(equator);
    // The parallel through the row's middle, which is what a ring is
    // reckoned at: a row is sixteen blocks of z, and up here the parallel
    // shrinks six blocks for every block north.
    let (north, south) = wrap.poles().expect("a globe");
    let middle = f64::from(z.div_euclid(16) * 16 + 8);
    let latitude = ((north + south) / 2.0 - middle) / ((south - north) / 2.0) * std::f64::consts::FRAC_PI_2;
    assert!(
        (f64::from(ring) - latitude.cos() * f64::from(equator)).abs() <= f64::from(t::CHUNK_SIZE_X as i32),
        "the ring at eighty degrees is {ring} blocks, {share:.3} of the equator's {equator}: not its parallel"
    );
    assert!((0.15..0.2).contains(&share), "a walk round eighty degrees is {share:.3} of the equator's, not a fifth");

    let mut s = Scenario::with(globe_settings());
    assert_eq!(s.net.wrap, wrap, "the client's globe is not the server's");
    let ground = |x: f64| f64::from(line.gen.height_at(wrap.wrap_block(x.floor() as i32, row), z).max(primitive_shared::worldgen::SEA_LEVEL)) + 1.0;
    // Forty blocks off home, so no leg lands on the date line itself, half
    // a ring round: a teleport there is a coin toss between the two ends
    // of the range, which is the harness's question and not the walk's.
    let start = 40.5;
    s.stand_at((start, ground(start), f64::from(z) + 0.5));
    let around = |s: &Scenario| -> Vec<Option<t::BlockId>> {
        let (x, y) = (s.feet().x.floor() as i32, s.feet().y.floor() as i32);
        (-2..=2).flat_map(|dx| (-3..=1).map(move |dy| (x + dx, y + dy))).map(|(x, y)| s.block((x, y, z))).collect()
    };
    let before = around(&s);
    for leg in 1..=4 {
        let x = start + f64::from(ring) * f64::from(leg) / 4.0;
        s.stand_at((x, ground(x), f64::from(z) + 0.5));
        let server = s.server().position_named("scenario").expect("the server has the player");
        assert_eq!(server.0, wrap.wrap(server.0, Row::of(server.2)), "leg {leg}: the server kept an x outside its row's range");
        assert!(
            (wrap.near(server.0, Row::of(server.2), s.feet().x) - s.feet().x).abs() < 1.5,
            "leg {leg}: the server has the player at {server:?}, not beside the client's {:?}",
            s.feet()
        );
    }
    let server = s.server().position_named("scenario").expect("the server has the player");
    assert!((server.0 - start).abs() < 1.5, "a ring east, the server has the player at {server:?}, not home at {start}");
    assert_eq!(around(&s), before, "a ring east, the ground under the feet is not the ground left");

    // The last stretch walked, over the date line at eighty degrees.
    line.lay_walkway(&mut s, 2);
    s.stand_at(line.feet(f64::from(line.east - 20) + 0.5));
    s.face(0.0);
    s.hold(Action::Forward);
    let over = s.until(25.0, |s| s.feet().x > f64::from(line.east + 20));
    s.release_all();
    s.seconds(0.5);
    assert!(over, "never got over the line at eighty degrees: at {:?}", s.feet());
    no_corrections(&s);
}

/// **A raft crosses the seam and its rider never jumps.** The seam is the
/// one line where a globe's ground does not meet itself, and it lies in open
/// sea (`no_land_stands_within_a_kilometre_of_the_seam`); rowed over it, the
/// raft and the rower on it move as a stroke moves them, frame by frame --
/// no step of the cut, the shear, a ring or a lap in either -- and the
/// server's raft is beside the client's on the far side. Never a correction.
#[test]
fn a_raft_crosses_the_seam_and_its_rider_never_jumps() {
    let gen = Line::find_in(Edition::Globe, 0).gen;
    let wrap = gen.wrap();
    let z = 0;
    let row = Row::of_block(z);
    let seam = gen.seam_x(z).expect("a globe has a seam");
    let sea = primitive_shared::worldgen::SEA_LEVEL;
    for x in seam - 40..seam + 40 {
        assert!(gen.height_at(wrap.wrap_block(x, row), z) < sea, "land at {x} beside the seam at {seam}");
    }
    let mut s = Scenario::with(globe_settings());
    // A pier of cobble to stand on, twenty-odd blocks east of the cut --
    // inside the row's range, which begins at the cut (`Wrap::rings_from_
    // cuts`) -- the sea round it as the generator drew it.
    let pier = seam + 24;
    s.stand_at((f64::from(pier) + 0.5, f64::from(sea) + 3.0, f64::from(z) + 0.5));
    s.fill((pier - 1, sea, z - 1), (pier + 1, sea, z + 1), t::BLOCK_COBBLESTONE);
    s.stand_at((f64::from(pier) + 0.5, f64::from(sea) + 1.0, f64::from(z) + 0.5));
    // The water's top cell beside the pier, and a raft on it, bow west
    // (yaw a half turn: `raft::Body::world_of`), to row over the cut and
    // out of the range's west end into its east end.
    let top = (sea - 4..=sea + 1).rev().find(|&y| s.block((pier - 4, y, z)) == Some(t::BLOCK_WATER)).expect("the sea beside the pier");
    let raft = s
        .server()
        .launch_raft([f64::from(pier) - 3.5, f64::from(top) + 1.0, f64::from(z) + 0.5], std::f32::consts::PI)
        .expect("room for a raft");
    assert!(s.until(5.0, |s| s.rafts().iter().any(|pose| pose.id == raft)), "the raft never reached the client");
    let deck = s.rafts().iter().find(|pose| pose.id == raft).expect("the raft").now;
    let stern = deck.world_of([-0.9, 0.0, 0.0]);
    s.stand_at((stern[0], stern[1], stern[2]));
    assert!(s.until(3.0, |s| s.aboard().is_some_and(|(id, _)| id == raft)), "the player never stood on the deck");
    s.seconds(0.3);
    s.send(ClientMessage::UseRaft { raft });
    assert!(s.until(5.0, |s| s.rowing().is_some_and(|steering| steering.id == raft)), "the oars were never handed over");
    s.seconds(0.5);
    s.face(s.aboard().expect("aboard").1.yaw);
    s.hold(Action::Forward);
    let (mut was, mut biggest, mut frames, mut crossed) = (s.feet(), 0.0f64, 0, false);
    for _ in 0..(60.0 / FRAME) as usize {
        s.frame();
        let now = s.feet();
        biggest = biggest.max((now - was).length());
        was = now;
        frames += 1;
        if now.x < f64::from(seam - 20) {
            crossed = true;
            break;
        }
    }
    s.release_all();
    s.seconds(0.5);
    eprintln!("[globe] {frames} frames to cross the seam at {seam}, the biggest step {biggest:.3} blocks, at {:?}", s.feet());
    assert!(crossed, "the raft never crossed the seam at {seam}: at {:?}, corrections {:?}", s.feet(), s.corrections);
    assert!(biggest < 0.5, "the rider jumped {biggest:.3} blocks in a frame crossing the seam");
    let (id, client) = s.aboard().expect("the rider is off the raft past the seam");
    assert_eq!(id, raft);
    let server = s.server().raft_body(raft).expect("the server's raft");
    let apart = (wrap.near(server.x, Row::of(server.z), client.x) - client.x).hypot(client.z - server.z);
    assert!(apart < 1.5, "past the seam the server's raft is {apart:.2} blocks from the client's");
    no_corrections(&s);
}

/// **Two players either side of a globe's date line see each other and the
/// same ground**: `two_players_either_side_of_the_date_line_see_each_other_
/// and_the_same_ground` on a globe, at forty-five degrees, where the line is
/// half the row's ring from home and not half the equator's.
#[test]
fn two_players_either_side_of_a_globes_date_line_see_each_other_and_the_same_ground() {
    let z = z_of(Line::find_in(Edition::Globe, 0).wrap, 45.0);
    either_side_of_the_line(Line::find_in(Edition::Globe, z), globe_settings());
}

/// **A walk, a throw and a ride over a globe's date line are never
/// corrected**: the cylinder's scenario of the same name, on home's own
/// row of the globe every new world is. Here the line is the seam,
/// so the walkway runs out over open sea; the two ends of the range are
/// one ring apart, not one lap.
#[test]
fn a_walk_a_throw_and_a_ride_over_a_globes_date_line_are_never_corrected() {
    over_the_line(Line::find_in(Edition::Globe, 0), globe_settings());
}
