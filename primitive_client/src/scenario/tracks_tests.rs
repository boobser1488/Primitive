//! **Tracks, played**: a walk over snow, sand and turf; a second player
//! finding the first one's trail; a trail melting; a deer, a horse, an
//! ostrich, a fox and two snakes crossing open ground; a hunter following a
//! deer's prints to the deer; and a snowfield too trampled to draw whole.
//! See `primitive_shared::tracks` for the rules and `engine::tracks` for the
//! drawing.

use super::*;
use crate::ui::keybinds::Action;
use primitive_shared::animals::Species;
use primitive_shared::protocol::{EntityId, EntityKind};
use primitive_shared::tracks::{strength, Print, Shape};
use primitive_shared::types as t;

/// Every print this client holds, with its age.
fn prints(s: &Scenario) -> Vec<(Print, f32)> {
    s.sim.tracks.all().collect()
}

/// Walks the player toward `to`, steering each frame, until within half a
/// block of it or `seconds` have gone. Whether it got there.
fn walk_to(s: &mut Scenario, to: (f64, f64), seconds: f32) -> bool {
    s.hold(Action::Forward);
    let mut there = false;
    for _ in 0..(seconds / FRAME) as usize {
        let feet = s.feet();
        let (dx, dz) = (to.0 - feet.x, to.1 - feet.z);
        if dx.hypot(dz) < 0.5 {
            there = true;
            break;
        }
        s.face(dz.atan2(dx) as f32);
        s.frame();
    }
    s.release(Action::Forward);
    there
}

/// A picture of the ground round `at`, from `back` behind and `up` above it,
/// looking along +x: what a person sees of a trail ahead of them.
fn photograph(s: &mut Scenario, at: DVec3, back: f64, up: f64, name: &str) {
    photograph_from(s, at, at + DVec3::new(-back, up, 0.0), name);
}

/// A picture of `at` from `from`, the player left where they stand.
fn photograph_from(s: &mut Scenario, at: DVec3, from: DVec3, name: &str) {
    let kept = (s.camera.position, s.camera.yaw, s.camera.pitch);
    let dir = (at - from).as_vec3().normalize();
    s.camera.position = from;
    s.camera.yaw = dir.z.atan2(dir.x);
    s.camera.pitch = dir.y.asin();
    s.shot(name);
    (s.camera.position, s.camera.yaw, s.camera.pitch) = kept;
}

/// `Scenario::fill` a row at a time, for a field bigger than the client holds.
///
/// A row at a time because a field of a few thousand cells sent as one edit
/// is a few thousand block messages at once, more than a client's queue
/// holds, and the ones that fall off are cells the client never hears about.
/// And only the chunks this client holds are filled through it: the rest are
/// laid on the server alone and reach the client with the chunk, when it
/// walks near enough to be sent it -- a scenario's client keeps three chunks
/// round it, and a deer runs further than that.
fn lay(s: &mut Scenario, from: (i32, i32), to: (i32, i32), block: t::BlockId) {
    for z in from.1.min(to.1)..=from.1.max(to.1) {
        let mut near = Vec::new();
        for x in from.0.min(to.0)..=from.0.max(to.0) {
            if s.chunks.is_loaded(ChunkPos::from_world(x, z)) {
                near.push(((x, GROUND, z), block));
            } else {
                s.server().place_block(x, GROUND, z, block);
            }
        }
        if !near.is_empty() {
            s.build(&near);
        }
    }
}

fn animal_at(s: &Scenario, id: EntityId) -> Option<DVec3> {
    s.entities.get(&id).filter(|e| matches!(e.kind, EntityKind::Animal { .. })).map(|e| DVec3::new(e.x, e.y, e.z))
}

/// **The ground a print is kept by is the ground that keeps it**: a person
/// walking east over a strip of snow, then of sand, then onto the meadow,
/// leaves bare prints on the first two -- left and right in turn, pointing
/// the way they went -- and nothing on the turf.
#[test]
fn a_walk_over_snow_and_sand_leaves_prints_and_the_turf_beyond_keeps_none() {
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    s.server().set_time_of_day(0.5);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.fill((x0 + 2, GROUND, z - 2), (x0 + 9, GROUND, z + 2), t::BLOCK_SNOW);
    s.fill((x0 + 10, GROUND, z - 2), (x0 + 17, GROUND, z + 2), t::BLOCK_SAND);
    s.seconds(0.5);
    let start = s.feet();
    for step in 0..6 {
        let x = f64::from(x0) + 4.5 * f64::from(step + 1) + 0.5;
        assert!(walk_to(&mut s, (x, f64::from(z) + 0.5), 6.0), "never got to x = {x}, stuck at {:?}", s.feet());
        // Turned round, from a little ahead and to the side of the walker:
        // the trail as it is laid behind them, one picture a few strides.
        let behind = DVec3::new(x - 2.5, f64::from(GROUND + 1), start.z);
        photograph_from(&mut s, behind, behind + DVec3::new(5.0, 2.6, 1.8), &format!("tracks/walk_{step}"));
    }
    assert!(walk_to(&mut s, (f64::from(x0 + 28) + 0.5, f64::from(z) + 0.5), 10.0));
    s.seconds(0.6);
    let seen = prints(&s);
    let on = |lo: i32, hi: i32| seen.iter().filter(|(p, _)| p.x >= lo && p.x <= hi).count();
    assert!(on(x0 + 2, x0 + 9) >= 6, "{} prints on eight blocks of snow", on(x0 + 2, x0 + 9));
    assert!(on(x0 + 10, x0 + 17) >= 6, "{} prints on eight blocks of sand", on(x0 + 10, x0 + 17));
    assert_eq!(on(x0 + 18, x0 + 60), 0, "the meadow kept a print");
    assert_eq!(on(x0 - 20, x0 + 1), 0, "the meadow before the snow kept a print");
    assert!(seen.iter().all(|(p, _)| p.shape() == Some(Shape::Bare)), "a bare foot left something else");
    assert!(seen.iter().any(|(p, _)| p.is_left()) && seen.iter().any(|(p, _)| !p.is_left()), "one foot only");
    assert!(seen.iter().all(|(p, _)| p.forward().0 > 0.8), "a print pointing other than east: {seen:?}");
    assert_eq!(s.server().tracks().len(), seen.len(), "the server and the client hold different prints");
    // From above the snow, close and to the side, for the relief.
    photograph(&mut s, DVec3::new(f64::from(x0 + 6), f64::from(GROUND + 1), start.z), 1.6, 1.3, "tracks/snow_close");
    photograph(&mut s, DVec3::new(f64::from(x0 + 14), f64::from(GROUND + 1), start.z), 1.6, 1.3, "tracks/sand_close");
}

/// **Boots leave a boot's print**: the same walk on sand in leather boots is
/// a line of shod prints, and the feet are read off what the player wears.
#[test]
fn a_player_in_boots_leaves_a_shod_print_where_a_bare_foot_left_a_bare_one() {
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.fill((x0 + 2, GROUND, z - 2), (x0 + 14, GROUND, z + 2), t::BLOCK_SAND);
    s.give(t::BLOCK_LEATHER_BOOTS, 1);
    let slot = (0..primitive_shared::inventory::SLOTS)
        .find(|&i| s.inventory.block_in(i) == Some(t::BLOCK_LEATHER_BOOTS))
        .expect("boots");
    s.send(ClientMessage::Equip { slot: slot as u8 });
    let worn = s.until(3.0, |s| s.equipment.in_slot(primitive_shared::equipment::Slot::Feet).is_some());
    assert!(worn, "the boots never went on");
    assert!(walk_to(&mut s, (f64::from(x0 + 16) + 0.5, f64::from(z) + 0.5), 10.0));
    s.seconds(0.6);
    let seen = prints(&s);
    assert!(seen.len() >= 8, "{} prints on thirteen blocks of sand", seen.len());
    assert!(seen.iter().all(|(p, _)| p.shape() == Some(Shape::Shod)), "a booted foot left a bare print");
    photograph(&mut s, DVec3::new(f64::from(x0 + 8), f64::from(GROUND + 1), f64::from(z) + 0.5), 2.0, 1.6, "tracks/shod_close");
}

/// **A trail is the world's, not the walker's**: a second player standing by
/// is sent the first one's prints as they are made, and a third who comes
/// along afterwards is sent them with the ground, already aged.
#[test]
fn a_second_player_sees_the_prints_the_first_left_and_a_latecomer_is_sent_them_with_the_ground() {
    let mut host = Scenario::new();
    host.server().hold_wild_spawning();
    let (x0, z) = FIELD;
    host.stand_at(feet_on(x0, z));
    host.fill((x0 + 2, GROUND, z - 2), (x0 + 20, GROUND, z + 2), t::BLOCK_SAND);
    let mut guest = host.join("guest");
    guest.stand_at(feet_on(x0, z + 6));
    assert!(walk_to(&mut host, (f64::from(x0 + 22) + 0.5, f64::from(z) + 0.5), 12.0));
    host.seconds(0.6);
    let made = host.server().tracks();
    assert!(made.len() >= 15, "{} prints on nineteen blocks of sand", made.len());
    let all_seen = guest.until(5.0, |g| g.sim.tracks.len() >= made.len());
    assert!(all_seen, "the guest saw {} of {} prints", guest.sim.tracks.len(), made.len());
    let theirs: Vec<Print> = prints(&guest).into_iter().map(|(p, _)| p).collect();
    for print in &made {
        assert!(theirs.iter().any(|p| Print { age: 0, ..*p } == Print { age: 0, ..*print }), "the guest never saw {print:?}");
    }
    guest.seconds(2.0);
    let mut late = host.join("latecomer");
    late.stand_at(feet_on(x0, z - 6));
    let sent = late.until(5.0, |l| l.sim.tracks.len() >= made.len());
    assert!(sent, "a player who came later was sent {} of {} prints", late.sim.tracks.len(), made.len());
    assert!(prints(&late).iter().all(|(_, age)| *age >= 1.5), "a latecomer was sent the trail as if it were new");
}

/// **A print is plain when it is made, pale by the time it is old, and gone
/// by five minutes** -- on the server and in the client alike, and faded
/// rather than cut. Five minutes is not played: the wear is moved on by hand
/// on both sides, the way a scenario grows a field.
#[test]
fn a_trail_pales_with_age_and_melts_away_by_five_minutes_on_both_sides() {
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    s.server().set_time_of_day(0.45);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.fill((x0 + 2, GROUND, z - 2), (x0 + 14, GROUND, z + 2), t::BLOCK_SNOW);
    assert!(walk_to(&mut s, (f64::from(x0 + 16) + 0.5, f64::from(z) + 0.5), 12.0));
    s.seconds(0.6);
    let mean = |s: &Scenario| {
        let seen = prints(s);
        seen.iter().map(|(_, age)| strength(*age)).sum::<f32>() / seen.len().max(1) as f32
    };
    let look = DVec3::new(f64::from(x0 + 8), f64::from(GROUND + 1), f64::from(z) + 0.5);
    let made = prints(&s).len();
    assert!(made >= 8, "{made} prints on thirteen blocks of snow");
    let fresh = mean(&s);
    assert!(fresh > 0.9, "a new trail was {fresh} plain");
    photograph(&mut s, look, 3.0, 2.2, "tracks/melt_000s");
    let mut last = fresh;
    for (step, seconds) in [(60, 60.0), (150, 90.0), (240, 90.0), (285, 45.0)] {
        s.server().advance_tracks(seconds);
        s.sim.tracks.advance(seconds);
        s.frames(3);
        photograph(&mut s, look, 3.0, 2.2, &format!("tracks/melt_{step:03}s"));
        let now = mean(&s);
        assert_eq!(prints(&s).len(), made, "a print went before five minutes, at {step} s");
        assert!(now < last, "the trail did not pale from {step} s");
        last = now;
    }
    assert!(last < 0.1, "a print four and three quarter minutes old was still {last} plain");
    s.server().advance_tracks(16.0);
    s.sim.tracks.advance(16.0);
    s.seconds(0.6);
    assert!(s.sim.tracks.is_empty(), "{} prints outlived five minutes on the client", s.sim.tracks.len());
    assert!(s.server().tracks().is_empty(), "{} prints outlived five minutes on the server", s.server().tracks().len());
}

/// The prints of `shape`, which feet made them, and how big they are. Read
/// by shape and not by place: each animal in the scenario has a foot no other
/// has, and a frightened ostrich does not keep to its own strip.
fn of_shape(s: &Scenario, shape: Shape) -> (usize, Vec<u8>, f32) {
    let mine: Vec<Print> = prints(s).into_iter().map(|(p, _)| p).filter(|p| p.shape() == Some(shape)).collect();
    let mut feet: Vec<u8> = mine.iter().map(|p| p.foot).collect();
    feet.sort_unstable();
    feet.dedup();
    let side = mine.first().map_or(0.0, |p| p.side());
    (mine.len(), feet, side)
}

/// Sends an animal of `species` running east along its own strip of sand, frightened from behind, and answers its id.
fn run_across(s: &mut Scenario, species: Species, x0: i32, z: i32) -> EntityId {
    let at = (x0 as f32 + 4.5, (GROUND + 1) as f32, z as f32 + 0.5);
    let id = s.server().spawn_animal(species, at).unwrap_or_else(|| panic!("no {species:?} would come"));
    s.server().face_animal(id, 0.0);
    assert!(s.until(3.0, |s| animal_at(s, id).is_some()), "the {species:?} never reached the client");
    assert!(s.server().scare_animal(id, (x0 as f32, at.1, at.2)), "a {species:?} would not be frightened");
    id
}

/// **Each animal leaves its own foot, as many as it has**: a deer split
/// hooves on four feet, a ridden horse whole hooves on four, a fox pads on
/// four, an ostrich three-toed feet on two -- each sized by the animal -- and
/// the rider on the horse nothing of their own.
#[test]
fn a_deer_a_horse_an_ostrich_and_a_fox_each_leave_their_own_prints_on_their_own_number_of_feet() {
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    s.server().set_time_of_day(0.5);
    let (x0, z) = FIELD;
    // Four strips of sand, ten blocks apart.
    let strips = [z - 15, z - 5, z + 5, z + 15];
    s.stand_at(feet_on(x0 - 6, z));
    for &zs in &strips {
        lay(&mut s, (x0, zs - 3), (x0 + 60, zs + 3), t::BLOCK_SAND);
    }
    s.seconds(0.5);
    let deer = run_across(&mut s, Species::Deer, x0, strips[0]);
    let ostrich = run_across(&mut s, Species::Ostrich, x0, strips[1]);
    let fox = run_across(&mut s, Species::Fox, x0, strips[2]);
    s.seconds(3.0);
    for (id, name) in [(deer, "deer"), (ostrich, "ostrich"), (fox, "fox")] {
        let at = animal_at(&s, id).expect("the animal is still about");
        photograph(&mut s, at + DVec3::new(-3.0, 0.0, 0.0), 3.5, 2.6, &format!("tracks/{name}_trail"));
    }
    // The horse, ridden along the last strip.
    s.stand_at(feet_on(x0, strips[3]));
    let horse = super::tests::saddled_horse(&mut s, x0, strips[3], false);
    super::tests::mount(&mut s, horse);
    s.hold(Action::Forward);
    s.seconds(4.0);
    s.release_all();
    s.seconds(0.8);
    let at = animal_at(&s, horse).expect("the horse");
    photograph(&mut s, at + DVec3::new(-4.0, -0.0, 3.0), 3.0, 2.8, "tracks/horse_trail");

    // Nobody else walked: the rider was in the saddle the whole way.
    assert!(of_shape(&s, Shape::Bare).0 == 0 && of_shape(&s, Shape::Shod).0 == 0, "the rider left prints of their own");
    for (shape, legs, name) in [(Shape::Cloven, 4, "deer"), (Shape::Claw, 2, "ostrich"), (Shape::Paw, 4, "fox"), (Shape::Hoof, 4, "horse")] {
        let (count, feet, side) = of_shape(&s, shape);
        assert!(count >= 2 * legs, "a running {name} left {count} prints");
        assert_eq!(feet.len(), legs, "a {name} set down feet {feet:?}");
        let species = match name {
            "deer" => Species::Deer,
            "ostrich" => Species::Ostrich,
            "fox" => Species::Fox,
            _ => Species::Horse,
        };
        let wanted = primitive_shared::tracks::Gait::of(species, 1.0).expect("leaves prints").print;
        assert!((side - wanted).abs() < 0.02, "a {name}'s print was {side} across, not its own {wanted}");
    }
}

/// **No snake leaves a track**: a grass snake frightened across a strip of
/// mud and a python walked over it a hand's breadth a tick both leave the
/// mud as they found it -- the owner's word, and the rule is the species'
/// (`tracks::Gait::of`), so it holds for every snake.
#[test]
fn a_grass_snake_and_a_python_cross_the_mud_and_leave_nothing() {
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    s.server().set_time_of_day(0.5);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0 - 8, z));
    s.fill((x0, GROUND, z - 2), (x0 + 30, GROUND, z + 10), t::BLOCK_MUD);
    s.seconds(0.5);
    let snake = run_across(&mut s, Species::GrassSnake, x0, z);
    let start = animal_at(&s, snake).expect("the snake");
    let python = s
        .server()
        .spawn_animal(Species::Python, (x0 as f32 + 2.5, (GROUND + 1) as f32, z as f32 + 8.5))
        .expect("no python would come");
    for i in 0..240 {
        let x = f64::from(x0) + 2.5 + f64::from(i) * 0.06;
        s.server().put_animal(python, (x, f64::from(GROUND + 1), f64::from(z) + 8.5));
        s.frame();
    }
    s.seconds(0.6);
    let moved = animal_at(&s, snake).map_or(0.0, |at| (at - start).length());
    let python_at = s.server().animal_position(python).expect("the python");
    assert!(moved > 3.0, "the grass snake went {moved} blocks, which proves nothing");
    assert!(f64::from(python_at.0) > f64::from(x0) + 10.0, "the python was not walked across the mud: {python_at:?}");
    assert!(s.server().tracks().is_empty(), "a snake left prints: {:?}", s.server().tracks());
    assert!(s.sim.tracks.is_empty());
    photograph(&mut s, DVec3::new(f64::from(x0 + 10), f64::from(GROUND + 1), f64::from(z) + 4.0), 6.0, 4.0, "tracks/snakes_leave_nothing");
}

/// **Near enough to a deer to have found it**: within a few blocks of the
/// twelve at which a deer notices a person walking toward it
/// (`Species::awareness`) -- which is where one that has been followed sees
/// who is following and bolts again, standing on the end of its own trail in
/// front of them. A tracker going any way but the trail's is no nearer than
/// the `FAR` it started at.
const REACHED: f64 = 15.0;

/// How far off the deer has to have got before the tracking starts.
const FAR: f64 = 25.0;

/// **A trail leads to the animal that made it.** A deer frightened off a
/// field of sand runs out of sight of the player; the player then
/// follows its prints and nothing else -- the freshest cloven print within
/// a dozen blocks, step after step, which is what a tracker reads off the
/// ground: fresh is dark and it is where the deer went last -- and comes up
/// to the deer.
#[test]
fn a_hunter_follows_a_deers_prints_and_comes_up_to_the_deer() {
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    s.server().set_time_of_day(0.5);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    lay(&mut s, (x0 - 4, z - 48), (x0 + 96, z + 48), t::BLOCK_SAND);
    s.seconds(0.5);
    let deer = run_across(&mut s, Species::Deer, x0, z);
    // Until it has stopped running, far off. A deer that pulls up a dozen
    // blocks away, still in plain sight, is frightened again from where the
    // player stands -- as a player would wave their arms at it -- so the
    // trail is one to follow and not a deer to walk up to.
    let mut quiet = 0;
    let mut frights = 1;
    let mut last = animal_at(&s, deer).expect("the deer");
    for _ in 0..(30.0 / FRAME) as usize {
        s.frame();
        let now = animal_at(&s, deer).expect("the deer");
        quiet = if (now - last).length() < 0.01 { quiet + 1 } else { 0 };
        last = now;
        let away = (now - s.feet()).length();
        if quiet > 60 && away > FAR {
            break;
        }
        if quiet > 60 && frights < 4 {
            let feet = s.feet();
            s.server().scare_animal(deer, (feet.x as f32, feet.y as f32, feet.z as f32));
            frights += 1;
            quiet = 0;
        }
    }
    let gone_to = animal_at(&s, deer).expect("the deer");
    assert!((gone_to - s.feet()).length() > FAR, "the deer stopped {} blocks off, in plain sight", (gone_to - s.feet()).length());
    let start = s.feet();
    photograph(&mut s, start + DVec3::new(3.0, 0.0, 0.0), 2.5, 2.0, "tracks/deer_trail_from_the_start");

    // The tracker: only the prints.
    let mut closest = f64::MAX;
    let mut followed = 0;
    s.hold(Action::Forward);
    for frame in 0..(40.0 / FRAME) as usize {
        let feet = s.feet();
        let ahead = prints(&s)
            .into_iter()
            .filter(|(p, _)| p.shape() == Some(Shape::Cloven))
            .filter(|(p, _)| {
                let (x, z) = p.centre();
                (x - feet.x).hypot(z - feet.z) < 12.0
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((print, _)) = ahead else {
            break;
        };
        let (x, pz) = print.centre();
        if (x - feet.x).hypot(pz - feet.z) > 0.4 {
            s.face((pz - feet.z).atan2(x - feet.x) as f32);
        }
        s.frame();
        followed += 1;
        if let Some(at) = animal_at(&s, deer) {
            closest = closest.min((at - s.feet()).length());
        }
        if frame % 120 == 0 {
            s.shot_live(&format!("tracks/tracking_{:02}", frame / 120));
        }
        if closest < REACHED {
            break;
        }
    }
    s.release_all();
    assert!(followed > 60, "the tracker found no trail to follow");
    assert!(closest < REACHED, "following the prints never brought the hunter within {closest} blocks of the deer");
}

/// **No more than five hundred are drawn, and the oldest are the ones left
/// out**: eight hundred prints of every age laid on a snowfield reach the
/// client whole, and what it draws is the five hundred freshest.
#[test]
fn a_trampled_snowfield_draws_five_hundred_prints_and_lets_the_oldest_go() {
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0 + 20, z - 12));
    lay(&mut s, (x0, z - 10), (x0 + 39, z + 9), t::BLOCK_SNOW);
    let laid: Vec<Print> = (0..800)
        .map(|i| {
            let (x, zz) = (x0 as f64 + (i % 40) as f64 + 0.5, z as f64 - 10.0 + (i / 40) as f64 + 0.5);
            Print::at((x, zz), GROUND, (1.0, 0.0), Shape::ALL[i % 6], 0.3, (i % 4) as u8, (i as f32 * 0.35) % 290.0)
        })
        .collect();
    s.server().lay_tracks(&laid);
    assert!(s.until(5.0, |s| s.sim.tracks.len() >= laid.len()), "{} of {} prints reached the client", s.sim.tracks.len(), laid.len());
    let eye = (s.camera.position.x, s.camera.position.z);
    let drawn = s.sim.tracks.drawn(eye);
    assert_eq!(drawn.len(), crate::logic::tracks::MAX_DRAWN);
    let oldest_drawn = drawn.iter().map(|d| d.1).fold(0.0, f32::max);
    for (print, age) in prints(&s) {
        if !drawn.iter().any(|d| d.0 == print) {
            assert!(age >= oldest_drawn - 0.05, "a print aged {age} was left out for one aged {oldest_drawn}");
        }
    }
    // ...and what is built for the card is five hundred quads.
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    crate::engine::tracks::build_into(
        &drawn,
        glam::Vec3::new(x0 as f32, GROUND as f32, z as f32),
        |x, y, z| s.chunks.block_at(x, y, z),
        &s.light,
        &crate::engine::texture::FaceLayers::empty_for_test(),
        s.sim.tracks.wrap(),
        &mut vertices,
        &mut indices,
    );
    assert_eq!(indices.len(), 6 * crate::logic::tracks::MAX_DRAWN);
    photograph(&mut s, DVec3::new(f64::from(x0 + 20), f64::from(GROUND + 1), f64::from(z)), 14.0, 9.0, "tracks/trampled_snowfield");
}
