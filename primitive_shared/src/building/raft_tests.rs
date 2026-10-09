use super::*;
use crate::types::{BLOCK_SAND, BLOCK_STONE};
use std::f32::consts::{FRAC_PI_2, PI};

/// A lake sixty-four blocks square, one cell deep at y = 10, with a
/// beach of sand round it and stone under both.
fn lake(x: i32, y: i32, z: i32) -> Option<BlockId> {
    let inside = (0..64).contains(&x) && (0..64).contains(&z);
    Some(match y {
        y if y < 10 => BLOCK_STONE,
        10 if inside => fluid::with_depth(fluid::SOURCE_DEPTH),
        10 => BLOCK_SAND,
        _ => BLOCK_AIR,
    })
}

fn afloat(x: f32, z: f32, yaw: f32) -> Body {
    launch([f64::from(x), 10.5, f64::from(z)], yaw, &lake).expect("the middle of a lake has room for a raft")
}

fn run(body: &mut Body, oars: Oars, wind: Wind, seconds: f32) {
    for _ in 0..(seconds * 20.0) as u32 {
        // Hour nought, and the lake is a cell deep: the sea's own
        // circulation is nothing in either (`fluid::current_at`), so
        // every test on this helper measures what it always measured.
        step(body, oars, wind, 0.0, (0.0, 0.0), &lake, 0.05);
    }
}

/// The open sea: water from the surface down past the depth at which
/// the circulation reaches full strength.
fn ocean(_x: i32, y: i32, _z: i32) -> Option<BlockId> {
    Some(match y {
        y if y < -30 => BLOCK_STONE,
        y if y <= 10 => fluid::with_depth(fluid::SOURCE_DEPTH),
        _ => BLOCK_AIR,
    })
}

#[test]
fn a_raft_let_go_in_the_open_sea_ends_up_going_where_the_sea_goes() {
    // **"Добавь течение в море".** The sea is the frame the hull's drag
    // is measured against, so a raft nobody is rowing ends up at the
    // water's own speed rather than stopping dead in water that is
    // itself moving. Two minutes is long enough for the drag to settle
    // (`DRAG_ALONG`), which is the point being made.
    const HOUR: f32 = 3.5;
    let mut raft = launch([1_500.0, 10.5, 900.0], 0.0, &ocean).expect("the open sea has room for a raft");
    for _ in 0..(120.0 * 20.0) as u32 {
        step(&mut raft, Oars::REST, Wind::CALM, HOUR, (0.0, 0.0), &ocean, 0.05);
    }
    let (want_x, want_z) = fluid::current_at(raft.x as f32, raft.z as f32, 31.0, HOUR);
    let wanted = want_x.hypot(want_z);
    assert!(wanted > 0.1, "the test picked a slack-water spot: {wanted}");
    let carried = (raft.vx - want_x).hypot(raft.vz - want_z);
    assert!(
        carried < wanted * 0.2,
        "the raft is going {:?} where the sea goes ({want_x}, {want_z})",
        (raft.vx, raft.vz)
    );
}

/// **"Быстрые реки с течением": a raft on a river goes downstream.** Let
/// go on a river running at a walking pace it is carried at the river's
/// own speed; rowed hard against a rapid it still loses ground, which is
/// what makes a rapid a place to carry a raft round rather than row up.
#[test]
fn a_raft_let_go_on_a_river_drifts_downstream_and_cannot_be_rowed_up_a_rapid() {
    // The lake is one cell deep, so the sea's circulation is nothing and
    // every metre moved is the river's.
    let lazy = (0.7f32, 0.0f32);
    let mut raft = afloat(20.5, 32.5, 0.0);
    let start = raft.x;
    for _ in 0..(60.0 * 20.0) as u32 {
        step(&mut raft, Oars::REST, Wind::CALM, 0.0, lazy, &lake, 0.05);
    }
    assert!((raft.vx - lazy.0).abs() < lazy.0 * 0.2, "a raft let go on a river runs at {} with the river at {}", raft.vx, lazy.0);
    assert!(raft.x > start + 20.0, "a minute on a river carried the raft {} blocks", raft.x - start);

    // Bow upstream into a rapid, both oars pulling.
    let rapid = (3.2f32, 0.0f32);
    let mut raft = afloat(40.5, 32.5, PI);
    let start = raft.x;
    for _ in 0..(20.0 * 20.0) as u32 {
        step(&mut raft, Oars { stroke: 1.0, turn: 0.0 }, Wind::CALM, 0.0, rapid, &lake, 0.05);
    }
    assert!(raft.x > start, "a raft rowed up a rapid made {} blocks against it", start - raft.x);
}

#[test]
fn a_raft_in_the_shallows_still_comes_to_a_stop() {
    // ...and the other half: a current in a pond, a river mouth or a
    // bay would drag a moored raft off a shore it was tied to. The lake
    // is one cell deep, which is every water a player builds beside.
    const HOUR: f32 = 3.5;
    let mut raft = afloat(32.5, 32.5, 0.0);
    raft.vx = 1.0;
    for _ in 0..(60.0 * 20.0) as u32 {
        step(&mut raft, Oars::REST, Wind::CALM, HOUR, (0.0, 0.0), &lake, 0.05);
    }
    let speed = raft.vx.hypot(raft.vz);
    assert!(speed < 0.01, "a raft in a pond is still moving at {speed} blocks a second");
}

#[test]
fn a_raft_cannot_be_launched_on_dry_land() {
    assert!(launch([80.5, 10.5, 80.5], 0.0, &lake).is_none(), "a raft was launched onto sand");
    let raft = afloat(32.5, 32.5, 0.0);
    let surface = 10.0 + fluid::surface_height(fluid::with_depth(fluid::SOURCE_DEPTH));
    assert!((raft.y - surface).abs() < 1e-4, "the raft does not float at the surface: {}", raft.y);
}

#[test]
fn a_raft_launched_at_the_waters_edge_is_pushed_out_along_the_look_rather_than_refused() {
    // Aimed at the first cell of water from the western beach, looking
    // out over the lake: the raft goes onto the water beyond it.
    let raft = launch([0.5, 10.5, 32.5], 0.0, &lake).expect("the edge of a lake refused a raft");
    assert!(raft.x - f64::from(HALF_LENGTH) >= 0.0, "the raft is up the beach: {raft:?}");
    // ...and looking back at the beach, there is nowhere to put it.
    assert!(launch([0.5, 10.5, 32.5], PI, &lake).is_none(), "a raft was launched onto the shore");
}

#[test]
fn rowing_moves_the_raft_and_a_sail_downwind_moves_it_faster_than_upwind() {
    let calm_row = {
        let mut raft = afloat(8.0, 32.5, 0.0);
        run(&mut raft, Oars { stroke: 1.0, turn: 0.0 }, Wind::CALM, 6.0);
        raft.x - 8.0
    };
    assert!(calm_row > 6.0, "six seconds at the oars moved the raft {calm_row} blocks");

    let wind_behind = Wind { toward: 0.0, strength: 0.45 };
    let wind_ahead = Wind { toward: PI, strength: 0.45 };
    let sail = |wind: Wind, stroke: f32| {
        let mut raft = afloat(20.0, 32.5, 0.0);
        raft.sail = true;
        run(&mut raft, Oars { stroke, turn: 0.0 }, wind, 6.0);
        raft.x - 20.0
    };
    let downwind = sail(wind_behind, 0.0);
    let upwind = sail(wind_ahead, 0.0);
    assert!(downwind > 6.0, "a fair wind behind the sail moved the raft {downwind} blocks");
    assert!(upwind < 0.0, "a sail held up to a head wind still drove the raft forward: {upwind}");
    assert!(downwind > calm_row, "the sail downwind was no faster than rowing");

    // The decision: into the wind, the sail is worse than furling it.
    let rowing_with_sail_up = sail(wind_ahead, 1.0);
    let rowing_furled = {
        let mut raft = afloat(20.0, 32.5, 0.0);
        run(&mut raft, Oars { stroke: 1.0, turn: 0.0 }, wind_ahead, 6.0);
        raft.x - 20.0
    };
    assert!(
        rowing_furled > rowing_with_sail_up + 1.0,
        "rowing into the wind with the sail up ({rowing_with_sail_up}) was not slower than furled ({rowing_furled})"
    );
}

#[test]
fn a_raft_stops_at_a_shore() {
    let mut raft = afloat(56.0, 32.5, 0.0);
    run(&mut raft, Oars { stroke: 1.0, turn: 0.0 }, Wind::CALM, 20.0);
    assert!(raft.x + f64::from(HALF_LENGTH) <= 64.0 + 1e-3, "the raft ran up the beach: {raft:?}");
    assert!(raft.x + f64::from(HALF_LENGTH) > 63.0, "the raft stopped short of the shore: {raft:?}");
    assert!(fits(raft.x, raft.y, raft.z, raft.yaw, &lake), "the raft ended inside the bank");
    // And it cannot be turned into the bank it is against.
    run(&mut raft, Oars { stroke: 1.0, turn: 1.0 }, Wind::CALM, 5.0);
    assert!(fits(raft.x, raft.y, raft.z, raft.yaw, &lake), "turning pushed the raft into the bank");
}

#[test]
fn a_raft_left_alone_drifts_downwind_but_slowly() {
    let mut raft = afloat(32.5, 32.5, FRAC_PI_2);
    run(&mut raft, Oars::REST, Wind { toward: 0.0, strength: 1.0 }, 10.0);
    let moved = raft.x - 32.5;
    assert!(moved > 0.05, "an unattended raft did not drift with a storm: {moved}");
    assert!(moved < 2.0, "an unattended raft with its sail down raced off: {moved}");
}

#[test]
fn a_point_on_the_deck_stays_on_the_deck_as_the_raft_moves_and_turns() {
    let mut raft = afloat(32.5, 32.5, 0.3);
    let rider = [0.8, 0.0, -0.4];
    for _ in 0..40 {
        step(&mut raft, Oars { stroke: 1.0, turn: 1.0 }, Wind::CALM, 0.0, (0.0, 0.0), &lake, 0.05);
        let world = raft.world_of(rider);
        let back = raft.local_of(world);
        for axis in 0..3 {
            assert!((back[axis] - rider[axis]).abs() < 1e-3, "{back:?} is not {rider:?}");
        }
    }
    assert!(Body::over_deck(rider, 0.0));
    assert!(!Body::over_deck([HALF_LENGTH + 0.5, 0.0, 0.0], DECK_SLACK));
}

#[test]
fn the_wind_is_one_wind_for_everyone_at_the_same_hour_and_veers_rather_than_jumps() {
    for day in [0.0f32, 1.3, 17.25, 300.9] {
        assert_eq!(wind(day, Weather::Rain), wind(day, Weather::Rain));
        let (a, b) = (wind(day, Weather::Clear), wind(day + 0.001, Weather::Clear));
        let turned = (a.toward - b.toward).rem_euclid(std::f32::consts::TAU);
        let turned = turned.min(std::f32::consts::TAU - turned);
        assert!(turned < 0.05, "the wind swung {turned} radians in a minute and a half");
        assert!(wind(day, Weather::Storm).strength > wind(day, Weather::Clear).strength);
    }
    // ...and it never stops veering smoothly, not only at four chosen
    // hours: a step in the noise that was blended straight rather than
    // eased would pass the four above and flick on every whole hour
    // between them.
    let mut worst: f32 = 0.0;
    let mut day = 0.0f32;
    while day < 40.0 {
        let (a, b) = (wind(day, Weather::Storm), wind(day + 0.001, Weather::Storm));
        let turned = (a.toward - b.toward).rem_euclid(std::f32::consts::TAU);
        worst = worst.max(turned.min(std::f32::consts::TAU - turned));
        day += 0.001;
    }
    assert!(worst < 0.05, "somewhere in forty days the wind jumped {worst} radians in a minute and a half");
}

#[test]
fn the_wind_boxes_the_compass_and_does_not_come_round_again_on_a_timetable() {
    // The fault this replaces: two sine waves have a period, and a
    // period is a timetable a player learns. "The crossing you cannot
    // make at noon is the one you can always make at dusk" is the thing
    // that must not be true.
    let toward = |day: f32| wind(day, Weather::Clear).toward;
    let mut sectors = [false; 8];
    let mut day = 0.0f32;
    while day < 60.0 {
        sectors[(toward(day) / std::f32::consts::TAU * 8.0) as usize % 8] = true;
        day += 0.01;
    }
    assert!(sectors.iter().all(|&seen| seen), "in sixty days the wind never blew from some quarters: {sectors:?}");
    // No period worth having: the same hour of two different days, and
    // of two different weeks, is not the same wind. A sine pair with a
    // period of a day or a week would fail at whichever it had.
    for span in [1.0f32, 2.0, 7.0] {
        let mut same = 0;
        for step in 0..200 {
            let day = step as f32 * 0.17;
            let apart = (toward(day) - toward(day + span)).abs();
            if apart.min(std::f32::consts::TAU - apart) < 0.1 {
                same += 1;
            }
        }
        assert!(same < 60, "the wind {span} days later was the same wind {same} times in 200");
    }
}

#[test]
fn the_wind_brings_calms_and_squalls_rather_than_one_steady_breeze() {
    // A wind that is always three quarters of a gale is weather
    // wallpaper. What makes it an event is that it drops to nothing and
    // gets up again, and that neither is on a timetable.
    let mut calm = 0;
    let mut squall = 0;
    let mut day = 0.0f32;
    while day < 30.0 {
        let strength = wind(day, Weather::Clear).strength;
        if strength < 0.12 {
            calm += 1;
        }
        if strength > 0.55 {
            squall += 1;
        }
        day += 0.01;
    }
    assert!(calm > 50, "in thirty days there were {calm} sampled moments of calm");
    assert!(squall > 50, "in thirty days there were {squall} sampled moments of hard wind");
}

#[test]
fn a_storms_wind_is_always_harder_than_a_fair_days_at_the_same_hour() {
    // The lull multiplies the weather rather than being added to it, so
    // the three skies keep their order at every hour -- including the
    // hours the lull is at one end of itself. Added, a gust under a
    // clear sky would out-blow a lull under a storm, and "it is blowing
    // a gale" would stop meaning anything about the sky.
    let mut day = 0.0f32;
    while day < 20.0 {
        let (clear, rain, storm) = (
            wind(day, Weather::Clear).strength,
            wind(day, Weather::Rain).strength,
            wind(day, Weather::Storm).strength,
        );
        assert!(clear < rain && rain < storm, "at day {day}: clear {clear}, rain {rain}, storm {storm}");
        assert!((0.0..=1.0).contains(&storm), "a storm's wind is off the scale at {storm}");
        day += 0.013;
    }
}

#[test]
fn a_sail_braced_across_the_wind_catches_it_and_a_sail_along_the_wind_does_not() {
    // The player's own words for what the angle is for: "поперёк ветра
    // ловит его, вдоль -- не ловит".
    let following = Wind { toward: 0.0, strength: 1.0 };
    let sailed = |angle: f32| {
        let mut raft = afloat(20.0, 32.5, 0.0);
        raft.sail = true;
        raft.sail_angle = angle;
        run(&mut raft, Oars::REST, following, 6.0);
        raft.x - 20.0
    };
    let square = sailed(0.0);
    let braced = sailed(SAIL_MAX_ANGLE);
    assert!(square > 6.0, "a sail square across a following wind moved the raft {square} blocks");
    assert!(braced < square * 0.4, "bracing the yard along the wind still drove the raft {braced} blocks of {square}");
}

#[test]
fn there_is_no_trim_that_sails_a_raft_into_the_wind() {
    // A flat sheet's forward push is cos(angle) of a number that is
    // itself cos(angle) of the head wind, so it is never positive --
    // and a player who could find an angle that was would never furl a
    // sail again, which is half of the raft's decisions gone.
    let head = Wind { toward: PI, strength: 1.0 };
    for step in -12..=12 {
        let angle = step as f32 / 12.0 * SAIL_MAX_ANGLE;
        let mut raft = afloat(32.5, 32.5, 0.0);
        raft.sail = true;
        raft.sail_angle = angle;
        run(&mut raft, Oars::REST, head, 8.0);
        assert!(raft.x <= 32.5 + 1e-3, "a sail at {angle} radians sailed {} blocks into the wind", raft.x - 32.5);
    }
}

#[test]
fn across_the_wind_the_yard_braced_round_is_the_difference_between_going_and_drifting() {
    // The reach, which is where the angle earns its place: with the
    // wind on the beam a square sail feels nothing on its face at all
    // and the raft only slides sideways, while the same sail braced
    // halfway round drives it forward.
    let beam = Wind { toward: FRAC_PI_2, strength: 1.0 };
    let sailed = |angle: f32| {
        let mut raft = afloat(20.0, 24.0, 0.0);
        raft.sail = true;
        raft.sail_angle = angle;
        run(&mut raft, Oars::REST, beam, 6.0);
        raft.x - 20.0
    };
    let square = sailed(0.0);
    let reach = sailed(0.7);
    assert!(square.abs() < 0.5, "a square sail with the wind abeam drove the raft {square} blocks along its own heading");
    assert!(reach > 2.0, "the yard braced round on a beam wind moved the raft {reach} blocks");
}

#[test]
fn a_sail_angle_off_a_socket_cannot_brace_the_yard_through_its_own_mast() {
    assert_eq!(trim_clamped(40.0), SAIL_MAX_ANGLE);
    assert_eq!(trim_clamped(-40.0), -SAIL_MAX_ANGLE);
    assert_eq!(trim_clamped(f32::NAN), 0.0);
    // ...and the rule that moves the raft clamps too, so a body that
    // got an absurd angle past the wire still sails like a braced one
    // rather than filling the world with NaN.
    let wind = Wind { toward: 0.0, strength: 1.0 };
    let sailed = |angle: f32| {
        let mut raft = afloat(20.0, 32.5, 0.0);
        raft.sail = true;
        raft.sail_angle = angle;
        run(&mut raft, Oars::REST, wind, 4.0);
        assert!(raft.is_sane(), "a raft with a {angle} radian sail stopped being a number");
        raft.x - 20.0
    };
    assert!((sailed(40.0) - sailed(SAIL_MAX_ANGLE)).abs() < 1e-3);
}

#[test]
fn a_hand_at_the_mast_reaches_the_sheets_and_one_at_the_stern_does_not() {
    assert!(at_the_sail([MAST_ALONG, 0.0, 0.0]), "standing at the mast is not at the sail");
    assert!(at_the_sail([MAST_ALONG, 1.0, 0.8]), "a jump beside the mast is not at the sail");
    assert!(!at_the_sail(SEAT), "the rower reaches the sheets from the stern by hand");
    assert!(!at_the_sail([-HALF_LENGTH, 0.0, -HALF_WIDTH]), "a corner of the stern is at the sail");
}

#[test]
fn oars_off_a_socket_cannot_row_harder_than_a_pair_of_arms() {
    let wild = Oars { stroke: 40.0, turn: f32::NAN }.clamped();
    assert_eq!(wild, Oars { stroke: 1.0, turn: 0.0 });
    let mut honest = afloat(20.0, 32.5, 0.0);
    let mut liar = honest;
    run(&mut honest, Oars { stroke: 1.0, turn: 0.0 }, Wind::CALM, 3.0);
    run(&mut liar, Oars { stroke: 40.0, turn: 0.0 }, Wind::CALM, 3.0);
    assert_eq!(honest, liar);
}

/// **A raft rowed in to land is not hurt by the beach; one run onto it
/// before the wind is.** See `RAM_SPEED`: rowing tops out under it, so the
/// commonest collision there is costs nothing, and a hull let fly at a sail's
/// speed takes blows toward `HITS_TO_BREAK` from the bank alone.
#[test]
fn a_raft_rowed_to_the_beach_is_whole_and_one_driven_onto_it_at_speed_is_hurt() {
    let mut rowed = afloat(56.0, 32.0, 0.0);
    let mut blows = 0;
    let mut met = 0.0f32;
    for _ in 0..400 {
        let impact = step(&mut rowed, Oars { stroke: 1.0, turn: 0.0 }, Wind::CALM, 0.0, (0.0, 0.0), &lake, 0.05);
        met = met.max(impact);
        blows += ram_blows(impact);
    }
    assert!(met > 0.0, "the rowed raft never reached the beach");
    assert_eq!(blows, 0, "rowing in to land at {met:.2} b/s cost the raft {blows} blows");

    let mut driven = afloat(61.0, 32.0, 0.0);
    driven.vx = 5.5;
    let mut impact = 0.0;
    for _ in 0..100 {
        impact = step(&mut driven, Oars::REST, Wind::CALM, 0.0, (0.0, 0.0), &lake, 0.05);
        if impact > 0.0 {
            break;
        }
    }
    assert!(ram_blows(impact) >= 2, "a hull run aground at {impact:.2} b/s took {} blows", ram_blows(impact));
    assert!(ram_blows(impact) < HITS_TO_BREAK, "one run onto a beach broke a whole raft");
    // ...and once stopped against it, it is not rammed again every tick.
    let after = step(&mut driven, Oars::REST, Wind::CALM, 0.0, (0.0, 0.0), &lake, 0.05);
    assert_eq!(ram_blows(after), 0, "a raft lying against the bank went on being rammed");
}

/// Whether a point, flat, is somewhere a hull with its waterline at `y`
/// cannot be: what the deck must never be over.
fn over_land<F>(px: f64, pz: f64, y: f32, block: &F) -> bool
where
    F: Fn(i32, i32, i32) -> Option<BlockId>,
{
    let (ix, iz) = (px.floor() as i32, pz.floor() as i32);
    let (fx, fz) = ((px - f64::from(ix)) as f32, (pz - f64::from(iz)) as f32);
    let mut inside = false;
    let clear = column_blocks(ix, iz, y, block, |lo, hi| {
        inside |= (lo[0]..hi[0]).contains(&fx) && (lo[1]..hi[1]).contains(&fz);
    });
    !clear || inside
}

/// How many points of a fine grid over the deck -- a hair inside its edges,
/// so a hull lying flush against a bank is not counted -- are over land.
fn deck_over_land<F>(body: &Body, block: &F) -> usize
where
    F: Fn(i32, i32, i32) -> Option<BlockId>,
{
    let (sin, cos) = body.yaw.sin_cos();
    let mut dry = 0;
    for i in 0..=60 {
        for j in 0..=40 {
            let along = (-HALF_LENGTH + i as f32 * 0.05) * 0.995;
            let across = (-HALF_WIDTH + j as f32 * 0.05) * 0.995;
            let px = body.x + f64::from(along * cos - across * sin);
            let pz = body.z + f64::from(along * sin + across * cos);
            if over_land(px, pz, body.y, block) {
                dry += 1;
            }
        }
    }
    dry
}

/// The lake with its north-east cut off by a coast that runs at a slant,
/// which on a grid of blocks is a staircase -- every coast the generator
/// makes that does not run due north or due east.
fn jagged(x: i32, y: i32, z: i32) -> Option<BlockId> {
    if y == 10 && x + z >= 80 {
        return Some(BLOCK_SAND);
    }
    lake(x, y, z)
}

/// **"Заезд на сушу".** Sampled every half block, the deck missed every
/// corner of a staircase coast that fell between two samples: a raft rowed
/// into one at a slant came to rest with a corner of its bow a quarter of a
/// block up the beach -- 27 of these 2,501 points, on real coasts of a real
/// world, before `fits` measured the rectangle itself.
#[test]
fn a_raft_driven_into_a_jagged_shore_never_rests_with_any_of_its_deck_over_land() {
    for yaw in [0.0, 0.3, 0.6, FRAC_PI_2 * 0.5, 1.0, 1.3] {
        for turn in [0.0, 1.0, -1.0] {
            let mut raft = launch([30.5, 10.5, 30.5], yaw, &jagged).expect("the middle of the lake has room");
            for tick in 0..400 {
                step(&mut raft, Oars { stroke: 1.0, turn: if tick > 100 { turn } else { 0.0 } }, Wind::CALM, 0.0, (0.0, 0.0), &jagged, 0.05);
                let dry = deck_over_land(&raft, &jagged);
                assert_eq!(dry, 0, "rowed in at {yaw} turning {turn}, tick {tick}: {dry} points of the deck over land at {raft:?}");
            }
            if turn == 0.0 {
                assert!(raft.x + raft.z > 76.0, "rowed in at {yaw}, the raft never reached the coast: {raft:?}");
            }
        }
    }
}

/// **A bank stops a raft where the bank is, not where the step was.** The
/// server steps a raft twenty times a second and a rower's prediction once a
/// frame; a stopped axis that stayed where its step began left the server's
/// raft a tenth of a block off the bank and the rower's a hundredth, and the
/// rower's was eased back off the bank toward the server's every time it
/// touched -- the shove off the shore a rower felt pulling in to land.
#[test]
fn a_raft_stops_against_a_bank_in_the_same_place_whatever_its_step() {
    let stopped = |dt: f32| {
        let mut raft = afloat(56.0, 32.0, 0.0);
        raft.vx = 2.0;
        for _ in 0..(10.0 / dt) as u32 {
            step(&mut raft, Oars { stroke: 1.0, turn: 0.0 }, Wind::CALM, 0.0, (0.0, 0.0), &lake, dt);
        }
        raft.x
    };
    let (server, rower) = (stopped(0.05), stopped(1.0 / 144.0));
    assert!((server - rower).abs() < 0.005, "the server's raft stopped at {server} and the rower's at {rower}");
    assert!(server + f64::from(HALF_LENGTH) > 64.0 - 0.005, "the raft stopped short of the bank at {server}");
}

/// A raft moored before `fits` was exact may lie with a corner up the bank.
/// It is eased off it on its next step rather than held still for ever as a
/// raft that does not fit where it is -- and a raft truly aground stays put.
#[test]
fn a_raft_left_with_a_corner_up_a_bank_is_eased_off_it_and_one_aground_is_not_moved() {
    let y = afloat(30.5, 30.5, 0.0).y;
    let mut grazing = Body::at_rest(48.0, y, 30.3, 0.0);
    assert!(!fits(grazing.x, grazing.y, grazing.z, grazing.yaw, &jagged), "the test's raft is not over the bank");
    step(&mut grazing, Oars::REST, Wind::CALM, 0.0, (0.0, 0.0), &jagged, 0.05);
    assert!(fits(grazing.x, grazing.y, grazing.z, grazing.yaw, &jagged), "the raft is still up the bank: {grazing:?}");
    assert!((grazing.x - 48.0).hypot(grazing.z - 30.3) <= 0.5 + 1e-6, "the raft was moved too far: {grazing:?}");

    let mut aground = Body::at_rest(80.5, y, 80.5, 0.0);
    let before = aground;
    step(&mut aground, Oars { stroke: 1.0, turn: 0.0 }, Wind::CALM, 0.0, (0.0, 0.0), &jagged, 0.05);
    assert_eq!((aground.x, aground.z), (before.x, before.z), "a raft on dry land was moved");
}
