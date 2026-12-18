//! The test world as a new player meets it (`showcase`): the paddock north
//! of the plaza, its horses broken and waiting, one of them bare with a
//! saddle in the chest at the gate.
//!
//! **Played from the gate, against the horses the server put there** -- not
//! a horse a scenario spawned beside itself, which is what every other
//! riding scenario does and what would pass with the paddock empty. What
//! this one says is that a player who opens the test world can walk in, put
//! a saddle on and ride, and that nothing about how the world was stocked
//! (parked, unparked when the player came near, kept and tame) leaves the
//! server and the client disagreeing about where the horse is.

use super::*;
use primitive_shared::showcase;
use primitive_shared::types as t;

/// The yaw from where the player stands to `(x, z)`.
fn toward(s: &Scenario, x: f64, z: f64) -> f32 {
    let feet = s.feet();
    ((z - feet.z) as f32).atan2((x - feet.x) as f32)
}

/// Walks, or rides, at `(x, z)` until within `within` of it, steering every
/// frame. Answers whether it got there.
fn go_to(s: &mut Scenario, (x, z): (f64, f64), within: f64, seconds: f32) -> bool {
    s.hold(Action::Forward);
    let frames = (seconds / FRAME) as usize;
    let mut there = false;
    for _ in 0..frames {
        let feet = s.feet();
        if (feet.x - x).hypot(feet.z - z) <= within {
            there = true;
            break;
        }
        let yaw = toward(s, x, z);
        s.face(yaw);
        s.frame();
    }
    s.release_all();
    there
}

/// The paddock's horse the server has nearest `at`, once it is in the world.
fn paddock_horse_near(s: &mut Scenario, at: (f32, f32, f32)) -> primitive_shared::protocol::EntityId {
    let found = |s: &Scenario| {
        s.entities
            .iter()
            .filter(|(_, e)| matches!(e.kind, primitive_shared::protocol::EntityKind::Animal { species: primitive_shared::animals::Species::Horse, .. }))
            .map(|(id, e)| (*id, (e.x - f64::from(at.0)).hypot(e.z - f64::from(at.2))))
            // Within its leash of home (`KEPT_LEASH`) and a stride.
            .filter(|&(_, d)| d < 7.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    };
    assert!(s.until(15.0, |s| found(s).is_some()), "no horse came into the world at the paddock");
    found(s).expect("just seen")
}

#[test]
fn a_new_player_walks_into_the_test_worlds_paddock_saddles_the_bare_horse_and_rides_it_ten_blocks_uncorrected() {
    let mut s = Scenario::new();
    let bare = showcase::paddock_horses().into_iter().find(|h| !h.saddled).expect("the paddock has no bare horse");
    // Outside the south gate, on the lane: where the walk from the plaza
    // comes in. The gate is in line with the middle of the paddock.
    let gate_x = f64::from(bare.at.0.floor()) + 0.5;
    // The bare horse's home is six cells inside the south fence.
    let gate_z = f64::from(bare.at.2) + 7.0;
    s.stand_at((gate_x, f64::from(GROUND + 1), gate_z));
    let horse = paddock_horse_near(&mut s, bare.at);
    assert!(
        s.server().horse_gear(horse).is_none_or(|g| !g.saddle),
        "the horse found by the bare one's home is wearing a saddle"
    );
    assert!(
        s.server().animal_keeping(horse).is_some_and(|k| k.tame),
        "the paddock's horse is not broken"
    );

    // In through the gate, then up to the horse wherever it has grazed to.
    assert!(go_to(&mut s, (gate_x, gate_z - 3.0), 0.4, 6.0), "never got through the gate: at {:?}", s.feet());
    let reached = {
        let mut reached = false;
        for _ in 0..40 {
            let Some((x, z)) = s.entities.get(&horse).map(|e| (e.x, e.z)) else { break };
            if go_to(&mut s, (x, z), 1.8, 0.25) {
                reached = true;
                break;
            }
        }
        reached
    };
    assert!(reached, "never walked up to the horse: at {:?}, it at {:?}", s.feet(), s.server().animal_position(horse));

    // The saddle out of the chest at the gate would be a click on a chest
    // screen; what is under test is the horse, so it comes from the pack.
    s.give(t::BLOCK_SADDLE, 1);
    s.select(t::BLOCK_SADDLE);
    s.send(ClientMessage::TendAnimal { animal: horse });
    let saddled = s.until(3.0, |s| s.server().horse_gear(horse).is_some_and(|g| g.saddle));
    assert!(saddled, "the saddle did not go on: {:?}", s.heard.iter().rev().take(4).collect::<Vec<_>>());

    // **Turned away from the gate**, the worst a grazing horse can be
    // found: the ride below has to steer it round, which is what a rider
    // does and what the scenario used to get away without.
    s.server().face_animal(horse, -std::f32::consts::FRAC_PI_2);
    s.seconds(0.3);
    s.send(ClientMessage::Mount { horse });
    let on = s.until(3.0, |s| s.horseback.as_ref().is_some_and(|h| h.horse == horse));
    assert!(on, "never got on the horse: {:?}", s.heard.iter().rev().take(4).collect::<Vec<_>>());
    assert_eq!(s.server().player_riding(), Some(horse));
    s.seconds(0.3);

    // Out of the gate and down the field toward the plaza, steered all the
    // way: to the middle of the gap first, so the horse's shoulders clear
    // its posts whichever side of the paddock it was standing, then on.
    //
    // **Steered with the turn keys, as a rider steers** (`Horseback::
    // reins_from_keys`): forward is the horse's own forward, and the look is
    // the rider's head, not the bit. This used to point the camera at the
    // gate and hold forward, which steered nothing -- the wish straight down
    // the look has no turn in it -- and passed only while the horse
    // happened to be facing the gate the moment it was mounted, which is
    // how the server lays it down (`showcase::paddock_horses`, facing
    // south). A horse that had grazed a quarter turn before the player
    // reached it rode off wherever its nose pointed.
    //
    // Ten blocks of riding, counted along the way it went rather than as
    // the crow flies: the horse grazes within a leash of its home, and
    // where it stood decides how much of the ride is the turn for the gate.
    let mut covered = 0.0;
    let mut last = s.feet();
    // A walk inside the paddock, where the turn for the gate is tight; a
    // trot once it is through.
    for (target, within, walk) in [((gate_x, gate_z - 3.5), 0.8, true), ((gate_x, gate_z + 7.0), 0.8, false)] {
        let mut there = false;
        for _ in 0..(12.0 / FRAME) as usize {
            let feet = s.feet();
            covered += (feet - last).length();
            last = feet;
            if (feet.x - target.0).hypot(feet.z - target.1) <= within {
                there = true;
                break;
            }
            let heading = s.horseback.as_ref().expect("fell off").body.yaw;
            let bearing = toward(&s, target.0, target.1);
            let off = (bearing - heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            // The rider looks where the horse is going, so left and right
            // are the horse's.
            s.face(heading);
            let side = s.camera.right_horizontal().dot(Vec3::new(bearing.cos(), 0.0, bearing.sin()));
            s.release_all();
            s.hold(Action::Forward);
            if walk {
                s.hold(Action::Rein);
            }
            if off.abs() > 0.08 {
                s.hold(if side > 0.0 { Action::Right } else { Action::Left });
            }
            s.frame();
        }
        s.release_all();
        assert!(there, "the horse never got to {target:?}: {covered:.1} blocks ridden, at {:?}", s.feet());
    }
    assert!(covered >= 10.0, "rode only {covered:.1} blocks");
    assert!(s.horseback.is_some(), "fell off the horse on the way");
    // **Come to a stand, and then the second a stopped horse is promised**
    // (`horseback`'s module note: "where the server says ... within a
    // second"). It was a flat second and a half, which is exactly how long
    // a trot takes to come down to nothing (`horse::EASE_DOWN`): the
    // assertion fell on the frame the horse stopped, and the along-track
    // error -- eased only once the horse is slow -- had had a third of a
    // second. A ride where the server's horse had walked up the course
    // beside the gate and this one had not (a step's worth of pace lost,
    // `horse::CLIMB_KEEPS`, and the wider line of a turn heard a round trip
    // late) stopped two blocks behind it and was still 0.7 to 1.4 apart on
    // that frame; a second later it is a few hundredths.
    let stood = s.until(3.0, |s| s.horseback.as_ref().is_some_and(|h| h.body.speed() < 0.05));
    assert!(stood, "the horse never came to a stand");
    s.seconds(1.0);
    let server = s.server().animal_position(horse).expect("the horse is gone");
    let client = s.horseback.as_ref().expect("fell off").feet();
    let apart = (client.x - f64::from(server.0)).hypot(client.z - f64::from(server.2));
    assert!(apart < 1.0, "the client's horse stopped {apart:.2} blocks from the server's");
    assert!(s.corrections.is_empty(), "the server corrected the rider: {:#?}", s.corrections);
}

/// Puts the camera at `from`, looking at `at`, while the player stands at
/// `stand` -- the pictures draw the five by five chunks round the player
/// (`shots`), so the player is what decides which of the world is in them.
fn picture(s: &mut Scenario, stand: (f64, f64), from: DVec3, at: DVec3, name: &str) {
    s.stand_at((stand.0, f64::from(GROUND + 1), stand.1));
    s.seconds(1.0);
    let dir = (at - from).as_vec3().normalize();
    s.camera.position = from;
    s.camera.yaw = dir.z.atan2(dir.x);
    s.camera.pitch = dir.y.asin();
    s.shot(name);
}

/// **Pictures of the test world for its owner**, not a check:
/// `PRIMITIVE_SCENARIO_SHOTS=<dir> cargo test -p primitive_client --lib
/// photographs_of_the_test_world -- --ignored`, and again with
/// `PRIMITIVE_SCENARIO_HOUR=0` and a `night` folder for the lamps.
#[test]
#[ignore = "pictures: needs PRIMITIVE_SCENARIO_SHOTS"]
fn photographs_of_the_test_world() {
    let mut s = Scenario::new();
    let g = f64::from(GROUND);
    let night = std::env::var("PRIMITIVE_SCENARIO_HOUR").is_ok_and(|h| h.trim().parse::<f32>().is_ok_and(|h| !(0.25..0.75).contains(&h)));
    if night {
        // The animals are put to bed by the server's clock, not the picture's.
        s.server().set_time_of_day(0.0);
    }
    let prefix = if night { "night/" } else { "" };
    // What a new player sees: the plaza, the chests, and the paddock beyond.
    let (sx, sz) = showcase::spawn_column();
    let eye = DVec3::new(f64::from(sx) + 0.5, g + 2.62, f64::from(sz) + 0.5);
    let yaw = showcase::spawn_yaw();
    let ahead = eye + DVec3::new(f64::from(yaw.cos()) * 40.0, -2.0, f64::from(yaw.sin()) * 40.0);
    picture(&mut s, (f64::from(sx) + 0.5, f64::from(sz) - 16.0), eye, ahead, &format!("{prefix}01_spawn_view"));
    // The paddock from above its south gate, and the track beyond it.
    picture(&mut s, (24.5, -30.0), DVec3::new(24.5, g + 11.0, -24.0), DVec3::new(25.0, g, -40.0), &format!("{prefix}02_paddock"));
    picture(&mut s, (40.5, -28.0), DVec3::new(30.0, g + 18.0, -20.0), DVec3::new(48.0, g, -41.0), &format!("{prefix}03_track"));
    // The north-west corner: wild plants, the hut, the caches, the butts.
    picture(&mut s, (-8.5, -30.0), DVec3::new(-8.0, g + 7.0, -28.0), DVec3::new(-8.0, g + 1.0, -40.0), &format!("{prefix}04_wild_plants"));
    picture(&mut s, (-24.5, -28.0), DVec3::new(-19.0, g + 9.0, -26.0), DVec3::new(-24.0, g + 1.0, -39.0), &format!("{prefix}05_torch_hut"));
    picture(&mut s, (-24.5, -30.0), DVec3::new(-10.0, g + 30.0, -6.0), DVec3::new(-28.0, g, -38.0), &format!("{prefix}06_north_west_ring"));
    // The south edge: the menagerie, the stations, the fishing spot.
    picture(&mut s, (-8.5, 50.0), DVec3::new(-8.0, g + 14.0, 72.0), DVec3::new(-10.0, g - 2.0, 56.0), &format!("{prefix}07_menagerie"));
    picture(&mut s, (40.5, 50.0), DVec3::new(30.0, g + 16.0, 76.0), DVec3::new(46.0, g, 54.0), &format!("{prefix}08_stations_and_fishing"));
}

/// **A world made with no grass has none in it, for the player as for the
/// server.** "густота травы убирает траву из рендера но не из мира": the
/// density only told the client how many blades to draw, and a world made
/// with none kept every tuft -- a thing to pull, to graze and to stop the
/// ray on, standing in a lawn with its blades taken off. Played on the test
/// world's pen, whose four tufts are where a herbivore grazes: made thick
/// they are there, made with none they are not, and the client is told the
/// same cells the server holds.
#[test]
fn a_world_made_with_no_grass_has_no_tufts_for_anybody() {
    let pen_tufts = [(38, GROUND + 1, 24), (42, GROUND + 1, 24), (40, GROUND + 1, 22), (40, GROUND + 1, 26)];
    for (density, grows) in [(primitive_shared::meadow::Density::Thick, true), (primitive_shared::meadow::Density::Off, false)] {
        let mut s = Scenario::with(primitive_server::settings::ServerSettings { grass_density: density, ..scenario_settings() });
        s.stand_at((40.5, f64::from(GROUND + 1), 30.5));
        let arrived = s.until(10.0, |s| pen_tufts.iter().all(|&c| s.block(c).is_some()));
        assert!(arrived, "the pen never arrived");
        for cell in pen_tufts {
            let client = s.block(cell).map(|b| t::block_kind(b) == t::BLOCK_TALL_GRASS);
            let server = s.server().block_at(cell.0, cell.1, cell.2).map(|b| t::block_kind(b) == t::BLOCK_TALL_GRASS);
            assert_eq!(client, Some(grows), "{density:?}: the tuft at {cell:?} is {:?} to the client", s.block(cell).map(t::block_name));
            assert_eq!(server, client, "{density:?}: the server and the client disagree about the tuft at {cell:?}");
        }
    }
}
