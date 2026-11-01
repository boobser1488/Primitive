use super::*;
use crate::types::{BLOCK_GRASS, BLOCK_STONE, BLOCK_WATER};
use std::collections::HashMap;

/// A world of a grass floor at y = 19 with what a test puts on it, and
/// nothing loaded past sixty blocks out.
struct Ground(HashMap<(i32, i32, i32), BlockId>);

impl Ground {
    fn flat() -> Ground {
        Ground(HashMap::new())
    }
    fn at(&self, x: i32, y: i32, z: i32) -> Option<BlockId> {
        if x.abs() > 60 || z.abs() > 60 {
            return None;
        }
        if let Some(&b) = self.0.get(&(x, y, z)) {
            return Some(b);
        }
        Some(if y <= 19 { BLOCK_GRASS } else { BLOCK_AIR })
    }
}

fn ride(ground: &Ground, body: &mut Mount, reins: Reins, seconds: f32) {
    let block = |x, y, z| ground.at(x, y, z);
    for _ in 0..(seconds / 0.05) as usize {
        step(body, reins, Fettle::FRESH, &block, 0.05);
    }
}

fn on(gait: Gait) -> Reins {
    Reins { forward: 1.0, turn: 0.0, gait, jump: false }
}

#[test]
fn a_galloping_horse_outruns_a_sprinting_player_and_a_bear_and_a_walk_does_not() {
    let ground = Ground::flat();
    let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    // Four seconds: a gallop is built a gait at a time (`gait_acceleration`).
    ride(&ground, &mut body, on(Gait::Gallop), 4.0);
    assert!(body.speed() > crate::animals::NOMINAL_SPRINT_SPEED * 1.5, "a gallop is {}", body.speed());
    assert!(body.speed() > crate::animals::Species::Bear.run_speed());
    let mut walking = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    ride(&ground, &mut walking, on(Gait::Walk), 3.0);
    // A walking player is 4.3 (`NOMINAL_SPRINT_SPEED` over the sprint's
    // one and a half): a horse at a walk is one somebody can lead.
    assert!(walking.speed() < crate::animals::NOMINAL_SPRINT_SPEED / 1.5, "a walk is {}", walking.speed());
}

#[test]
fn a_gallop_spends_its_wind_and_then_is_a_trot_and_standing_gives_it_back() {
    let ground = Ground::flat();
    let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    // Round and round, so the ground never runs out.
    let circling = Reins { turn: 0.6, ..on(Gait::Gallop) };
    ride(&ground, &mut body, circling, GALLOP_SECONDS + 5.0);
    assert!(body.wind < GALLOP_RESUME, "half a minute of gallop left {} wind", body.wind);
    assert!(body.speed() <= TROT + 0.3, "a blown horse still galloped at {}", body.speed());
    ride(&ground, &mut body, Reins::SLACK, 10.0);
    assert!(body.wind >= 4.9, "ten seconds' rest gave back {}", body.wind);
}

#[test]
fn a_hungry_horse_will_not_gallop() {
    let ground = Ground::flat();
    let block = |x, y, z| ground.at(x, y, z);
    let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    let hungry = Fettle { will_gallop: false, ..Fettle::FRESH };
    for _ in 0..60 {
        step(&mut body, on(Gait::Gallop), hungry, &block, 0.05);
    }
    assert!(body.speed() <= TROT + 0.01);
}

#[test]
fn a_heavy_load_slows_it_to_a_walk_and_a_light_one_not_at_all() {
    assert_eq!(load_factor(0.0), 1.0);
    assert_eq!(load_factor(EASY_LOAD_KG), 1.0);
    assert!((load_factor(HEAVY_LOAD_KG) * GALLOP - WALK).abs() < 1e-4);
    assert!(load_factor(100.0) < 1.0 && load_factor(100.0) > load_factor(150.0));
    assert_eq!(load_factor(f32::NAN), 1.0);
}

#[test]
fn it_walks_up_a_step_and_the_step_costs_it_pace() {
    let mut ground = Ground::flat();
    for z in -3..=3 {
        for x in 5..20 {
            ground.0.insert((x, 20, z), BLOCK_STONE);
        }
    }
    let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    let block = |x, y, z| ground.at(x, y, z);
    let mut before = 0.0;
    for _ in 0..200 {
        let y = body.y;
        let speed = body.speed();
        step(&mut body, on(Gait::Gallop), Fettle::FRESH, &block, 0.05);
        if body.y > y + 0.5 {
            before = speed;
            break;
        }
    }
    assert!(body.y >= 21.0 - 1e-3, "it never got up the step: {}", body.y);
    assert!(body.speed() < before * 0.8, "the step cost nothing: {} then {}", before, body.speed());
}

#[test]
fn it_does_not_walk_up_two_blocks_and_jumps_one_without_losing_its_pace() {
    let mut ground = Ground::flat();
    for z in -3..=3 {
        ground.0.insert((6, 20, z), BLOCK_STONE);
        ground.0.insert((6, 21, z), BLOCK_STONE);
    }
    let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    ride(&ground, &mut body, on(Gait::Trot), 4.0);
    assert!(body.x < 6.0 - HALF_WIDTH as f64 + 0.01, "it went through a two-block wall to {}", body.x);

    // A single block in the way, jumped at a gallop.
    let mut ground = Ground::flat();
    for z in -3..=3 {
        ground.0.insert((12, 20, z), BLOCK_STONE);
    }
    let block = |x, y, z| ground.at(x, y, z);
    let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    let mut jumped = false;
    let mut slowest_after = f32::MAX;
    for _ in 0..120 {
        // Taken off a stride and a half out, which is where a rider at a
        // gallop has to ask: any later and the forelegs meet the wall.
        let near = body.x > 12.0 - 3.0 - HALF_WIDTH as f64 && body.x < 12.0;
        let reins = Reins { jump: near && !jumped, ..on(Gait::Gallop) };
        jumped |= reins.jump && body.on_ground;
        step(&mut body, reins, Fettle::FRESH, &block, 0.05);
        if body.x > 13.5 {
            slowest_after = slowest_after.min(body.speed());
        }
    }
    assert!(body.x > 14.0, "the jump did not clear the block: {}", body.x);
    assert!(slowest_after > TROT, "clearing it at a jump cost the gallop: {slowest_after}");
}

/// "Лошадь в воде не работает никак." A river two deep is swum, slowly,
/// with the horse's back at the surface, and climbed out of on the far bank
/// -- it used to be a bank the horse would not go down, and a horse that had
/// got into deep water could not get out of it, the step up from the water
/// being tried only from the ground. A ford a block deep is waded, slower
/// than the trot that went into it.
#[test]
fn a_horse_swims_a_river_slowly_climbs_out_the_far_bank_and_wades_a_ford() {
    let mut ground = Ground::flat();
    // A river two deep across x = 8..12, a ford a block deep at x = 20..32.
    for z in -10..=10 {
        for x in 8..12 {
            ground.0.insert((x, 19, z), BLOCK_WATER);
            ground.0.insert((x, 18, z), BLOCK_WATER);
        }
        for x in 20..32 {
            ground.0.insert((x, 19, z), BLOCK_WATER);
        }
    }
    let block = |x, y, z| ground.at(x, y, z);
    let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    let (mut fastest_in, mut lowest, mut swam) = (0.0f32, f64::MAX, false);
    for _ in 0..(12.0 / 0.05) as usize {
        step(&mut body, on(Gait::Trot), Fettle::FRESH, &block, 0.05);
        if body.x > 10.0 && body.x < 11.0 {
            swam |= swimming(body.x, body.y, body.z, &block);
            fastest_in = fastest_in.max(body.speed());
            lowest = lowest.min(body.y);
        }
        if body.x > 14.0 {
            break;
        }
    }
    assert!(swam, "the horse never swam the river");
    assert!(body.x > 14.0 && body.y >= 20.0 - 1e-3, "the horse never got out on the far bank: at {:.2}, {:.2}", body.x, body.y);
    assert!(fastest_in <= SWIMMING + 0.05, "it swam at {fastest_in:.2}, faster than a swim");
    // Afloat, the back at the surface: the hooves the draft under it.
    let surface = 19.0 + f64::from(crate::fluid::surface_height_with_above(BLOCK_WATER, crate::types::BLOCK_AIR));
    assert!(lowest > surface - f64::from(DRAFT) - 0.3, "the horse sank to {lowest:.2} under a surface at {surface:.2}");
    let mut ford = Mount::standing(15.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    ride(&ground, &mut ford, on(Gait::Trot), 1.2);
    let dry = ford.speed();
    for _ in 0..100 {
        if ford.x > 25.0 {
            break;
        }
        step(&mut ford, on(Gait::Trot), Fettle::FRESH, &block, 0.05);
    }
    ride(&ground, &mut ford, on(Gait::Trot), 0.3);
    assert!(ford.x > 25.0 && ford.x < 32.0, "it did not get into the ford: {}", ford.x);
    assert!(!swimming(ford.x, ford.y, ford.z, &block), "a block of water was swum");
    assert!(ford.speed() < dry * 0.7, "wading cost nothing: {} then {}", dry, ford.speed());
}

#[test]
fn a_horse_turns_wider_at_a_gallop_than_at_a_walk() {
    let ground = Ground::flat();
    let turning = |gait| {
        let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
        ride(&ground, &mut body, on(gait), 3.0);
        let before = body.yaw;
        ride(&ground, &mut body, Reins { turn: 1.0, ..on(gait) }, 0.5);
        (body.yaw - before).abs()
    };
    assert!(turning(Gait::Gallop) < turning(Gait::Walk) * 0.7);
}

#[test]
fn a_standing_horse_turns_slower_than_a_walking_one_and_a_galloping_one_slower_still() {
    assert!(turn_rate(0.0) < turn_rate(WALK) * 0.6, "a horse pivots on the spot at {}", turn_rate(0.0));
    assert!(turn_rate(GALLOP) < turn_rate(WALK) * 0.6);
    assert!(turn_rate(TROT) < turn_rate(WALK) && turn_rate(TROT) > turn_rate(GALLOP));
    assert_eq!(turn_rate(f32::NAN), TURN_STANDING);
    // ...and a standing horse asked to turn half way round takes three
    // seconds about it, not one.
    let ground = Ground::flat();
    let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    ride(&ground, &mut body, Reins { turn: 1.0, ..Reins::SLACK }, 1.0);
    assert!(body.yaw < 1.3 && body.yaw > 0.8, "a standing horse turned {} in a second", body.yaw);
}

#[test]
fn a_turn_comes_on_and_goes_off_over_a_moment_rather_than_at_once() {
    // The bug: the rein set the turn, so the horse was turning at its
    // whole rate the frame the key went down and dead straight the frame
    // it came up -- a car's steering wheel on a horse.
    let ground = Ground::flat();
    let block = |x, y, z| ground.at(x, y, z);
    let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    ride(&ground, &mut body, on(Gait::Walk), 3.0);
    let before = body.yaw;
    step(&mut body, Reins { turn: 1.0, ..on(Gait::Walk) }, Fettle::FRESH, &block, 0.05);
    let first = (body.yaw - before).abs();
    let walking = turn_rate(WALK);
    assert!(first < walking * 0.05 * 0.5, "the first frame of a turn was {first} of a whole {}", walking * 0.05);
    ride(&ground, &mut body, Reins { turn: 1.0, ..on(Gait::Walk) }, 1.0);
    assert!((body.turning - walking).abs() < 0.05, "held, the turn never came on: {}", body.turning);
    // Let go: it straightens over a few frames, a little past where the
    // rein was dropped, and then goes straight.
    let dropped = body.yaw;
    step(&mut body, on(Gait::Walk), Fettle::FRESH, &block, 0.05);
    assert!(body.turning > 0.0 && body.yaw != dropped, "the turn stopped the frame the rein was let go");
    ride(&ground, &mut body, on(Gait::Walk), 0.5);
    assert_eq!(body.turning, 0.0, "it never straightened");
    let past = (body.yaw - dropped).rem_euclid(std::f32::consts::TAU);
    assert!(past > 0.05 && past < 0.4, "it turned {past} past the letting go");
}

#[test]
fn a_horse_mounted_where_its_box_does_not_fit_is_put_where_it_does_and_goes() {
    // The owner: "лошадь сама не двигается вообще, когда сижу". The
    // animals' own collider is not this one, so a horse could be got on
    // a sliver into the turf, or against a post this box calls solid --
    // and a body that did not fit where it stood never moved at all.
    let mut ground = Ground::flat();
    let mut sunk = Mount::standing(0.5, 19.97, 0.5, 0.0, GALLOP_SECONDS);
    ride(&ground, &mut sunk, on(Gait::Trot), 2.0);
    assert!(sunk.x > 3.0 && sunk.y >= 20.0 - 1e-3, "a horse a hair in the turf went nowhere: {:?}", (sunk.x, sunk.y));

    // A post through its flank.
    ground.0.insert((1, 20, 1), BLOCK_STONE);
    let mut pinned = Mount::standing(1.2, 20.0, 1.7, 0.0, GALLOP_SECONDS);
    assert!(!fits(pinned.x, pinned.y, pinned.z, &|x, y, z| ground.at(x, y, z)), "the test's post missed the horse");
    ride(&ground, &mut pinned, on(Gait::Trot), 2.0);
    assert!(pinned.x > 3.0, "a horse with a post in its flank went nowhere: {:?}", (pinned.x, pinned.z));
    assert!(fits(pinned.x, pinned.y, pinned.z, &|x, y, z| ground.at(x, y, z)));

    // ...and one walled in on every side still stands.
    let mut walled = Ground::flat();
    for x in -2..=2 {
        for z in -2..=2 {
            for y in 20..=22 {
                if (x, z) != (0, 0) {
                    walled.0.insert((x, y, z), BLOCK_STONE);
                }
            }
        }
    }
    walled.0.insert((0, 21, 0), BLOCK_STONE);
    let mut buried = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    ride(&walled, &mut buried, on(Gait::Trot), 1.0);
    assert_eq!((buried.x, buried.z), (0.5, 0.5), "a buried horse was dragged out through the stone");
}

/// The owner: "на лошади можно въехать в стену головой, если проём
/// маленький, и видеть через стены". The horse is a block and six tenths and
/// fitted a door two blocks high; its rider's head, at two and a half, went
/// into the wall over it. A door three high lets a rider through, and a
/// horse mounted under a low roof is not frozen there (`rider_clear`).
#[test]
fn a_ridden_horse_will_not_carry_its_rider_into_the_wall_over_a_low_door() {
    let door = |high: i32| {
        let mut ground = Ground::flat();
        for z in -3..=3 {
            for y in 20..=24 {
                if z != 0 || y >= 20 + high {
                    ground.0.insert((4, y, z), BLOCK_STONE);
                }
            }
        }
        ground
    };
    let low = door(2);
    let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    assert!(fits(4.5, 20.0, 0.5, &|x, y, z| low.at(x, y, z)), "the test's door is too narrow for the horse itself");
    ride(&low, &mut body, on(Gait::Trot), 3.0);
    assert!(body.x + f64::from(RIDER_HALF_WIDTH) <= 4.0 + 1e-6, "the rider's head went into the lintel: x = {}", body.x);

    let high = door(3);
    let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    ride(&high, &mut body, on(Gait::Trot), 3.0);
    assert!(body.x > 6.0, "a door three blocks high stopped a rider: x = {}", body.x);

    // Mounted under a roof two blocks up, it still walks out from under it.
    let mut stable = Ground::flat();
    for x in -1..=1 {
        for z in -1..=1 {
            stable.0.insert((x, 22, z), BLOCK_STONE);
        }
    }
    let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    assert!(!rider_clear(body.x, body.y, body.z, &|x, y, z| stable.at(x, y, z)));
    ride(&stable, &mut body, on(Gait::Trot), 2.0);
    assert!(body.x > 3.0, "a horse mounted in a low stable was frozen there: x = {}", body.x);
}

/// ...and a jump under a ceiling stops where the rider's head meets it.
#[test]
fn a_ridden_horse_jumping_under_a_ceiling_stops_where_its_riders_head_meets_it() {
    let mut ground = Ground::flat();
    for x in -2..=2 {
        for z in -2..=2 {
            ground.0.insert((x, 23, z), BLOCK_STONE);
        }
    }
    let block = |x, y, z| ground.at(x, y, z);
    let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    let jump = Reins { forward: 0.0, turn: 0.0, gait: Gait::Walk, jump: true };
    let mut top: f64 = 0.0;
    for _ in 0..40 {
        step(&mut body, jump, Fettle::FRESH, &block, 0.05);
        top = top.max(body.y);
    }
    assert!(top + f64::from(RIDER_HEAD) <= 23.0 + 1e-3, "the rider's head went into the ceiling at the top of the jump: {top}");
}

#[test]
fn it_stops_at_the_edge_of_the_world_that_is_loaded() {
    let ground = Ground::flat();
    let mut body = Mount::standing(50.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    ride(&ground, &mut body, on(Gait::Gallop), 4.0);
    assert!(body.x < 61.0, "it galloped off the loaded world to {}", body.x);
}

#[test]
fn a_dead_horse_leaves_its_saddle_its_bags_and_every_stack_in_them() {
    use crate::types::{BLOCK_COPPER_ORE, BLOCK_SADDLE, BLOCK_SADDLEBAGS};
    let mut bags = crate::inventory::Inventory::new();
    assert_eq!(bags.add(BLOCK_COPPER_ORE, 20), 0);
    let gear = Gear { saddle: true, bags: Some(bags), rides: 0 };
    let left = gear.left_behind();
    assert!(left.contains(&(BLOCK_SADDLE, 1, 0)) && left.contains(&(BLOCK_SADDLEBAGS, 1, 0)));
    assert_eq!(left.iter().filter(|(b, _, _)| *b == BLOCK_COPPER_ORE).map(|(_, n, _)| n).sum::<u32>(), 20);
    assert!(gear.load_kg() > 0.0);
    assert_eq!(gear.tack(), TACK_SADDLE | TACK_BAGS);
    assert!(Gear::default().left_behind().is_empty());
}

#[test]
fn a_worn_axe_in_a_dead_horses_bags_comes_out_as_worn_as_it_went_in() {
    use crate::types::BLOCK_COPPER_AXE;
    let mut bags = crate::inventory::Inventory::new();
    assert_eq!(bags.add_worn(BLOCK_COPPER_AXE, 1, 37), 0);
    let gear = Gear { saddle: false, bags: Some(bags), rides: 0 };
    assert!(gear.left_behind().contains(&(BLOCK_COPPER_AXE, 1, 37)), "{:?}", gear.left_behind());
}

#[test]
fn nonsense_reins_are_a_standing_horse_and_nonsense_bodies_do_not_move() {
    let ground = Ground::flat();
    let block = |x, y, z| ground.at(x, y, z);
    let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    let mad = Reins { forward: f32::NAN, turn: f32::INFINITY, gait: Gait::Gallop, jump: false };
    step(&mut body, mad, Fettle::FRESH, &block, 0.05);
    assert!(body.is_sane() && body.speed() == 0.0);
    let mut broken = Mount { x: f64::NAN, ..body };
    step(&mut broken, on(Gait::Gallop), Fettle::FRESH, &block, 0.05);
    assert!(broken.x.is_nan());
    assert_eq!(Gait::from_wire(Gait::Gallop.to_wire()), Gait::Gallop);
    assert_eq!(Gait::from_wire(200), Gait::Walk);
}

/// The generator's slopes are laid a quarter of a block at a time, and a
/// quarter's lip charged a whole step's third had a gallop up the gentlest
/// rise lurch four times a block. A climb costs by the rise (`CLIMB_KEEPS`).
#[test]
fn a_rise_laid_in_quarters_costs_its_pace_by_the_quarter_and_not_by_the_step() {
    let mut ground = Ground::flat();
    for z in -3..=3 {
        for (x, quarters) in [(5, 1u8), (6, 2), (7, 3)] {
            ground.0.insert((x, 20, z), crate::dig::lowered(BLOCK_GRASS, quarters));
        }
        for x in 8..30 {
            ground.0.insert((x, 20, z), BLOCK_GRASS);
        }
    }
    let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    body.vx = GALLOP;
    let block = |x, y, z| ground.at(x, y, z);
    let mut kept = Vec::new();
    for _ in 0..60 {
        let (y, speed) = (body.y, body.speed());
        step(&mut body, on(Gait::Gallop), Fettle::FRESH, &block, 1.0 / 60.0);
        if body.y > y + 0.1 {
            kept.push(body.speed() / speed);
        }
    }
    assert!(body.y >= 21.0 - 1e-3, "it never got up the slope: {}", body.y);
    assert_eq!(kept.len(), 4, "four lips are not four climbs: {kept:?}");
    let quarter = CLIMB_KEEPS.powf(0.25);
    assert!(kept.iter().all(|&k| k > quarter - 0.02), "a quarter's lip cost more than a quarter of a step: {kept:?}");
}

/// **"Её управление слишком казуальное."** A horse goes up a gait at a time
/// (`gait_acceleration`): asked for a gallop from a stand it is walking
/// within the first second, trotting by the second, and at full stretch
/// only after three and a half -- and never at a gallop the moment the key
/// goes down.
#[test]
fn a_horse_asked_for_a_gallop_goes_up_through_its_gaits_and_is_never_there_at_once() {
    let ground = Ground::flat();
    let block = |x, y, z| ground.at(x, y, z);
    let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
    let at = |seconds: f32, body: &mut Mount| {
        let mut speed = Vec::new();
        for _ in 0..(seconds / 0.05).round() as usize {
            step(body, on(Gait::Gallop), Fettle::FRESH, &block, 0.05);
            speed.push(body.speed());
        }
        speed
    };
    let first = at(0.05, &mut body)[0];
    assert!(first > 0.0, "the horse did not answer the first frame of the push");
    let half = *at(0.7, &mut body).last().unwrap();
    assert!((WALK - 0.3..=WALK + 0.5).contains(&half), "three quarters of a second in it goes at {half}, not a walk");
    let second = *at(1.0, &mut body).last().unwrap();
    assert!((TROT - 0.4..=TROT + 1.5).contains(&second), "a second later it goes at {second}, not a trot");
    let full = at(4.0, &mut body);
    let reached = full.iter().position(|&v| v > GALLOP - 0.1).map(|i| 1.75 + (i + 1) as f32 * 0.05);
    let reached = reached.expect("it never got to a full gallop");
    assert!((3.4..=4.4).contains(&reached), "full stretch at {reached} s, where three and three quarters was meant");
}

/// Let go, a galloping horse drops through its gaits over about fifteen
/// blocks; pulled up with the back key it stops in half the ground -- and
/// is not then backing off the far side of nought: back backs it only from
/// a stand, slowly.
#[test]
fn let_go_a_gallop_runs_out_over_fifteen_blocks_pulled_up_over_half_and_only_a_stand_is_backed() {
    let ground = Ground::flat();
    let block = |x, y, z| ground.at(x, y, z);
    let stopping = |reins: Reins| {
        let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
        ride(&ground, &mut body, on(Gait::Gallop), 5.0);
        assert!(body.speed() > GALLOP - 0.2, "never at a gallop: {}", body.speed());
        let from = body.x;
        let mut frames = 0;
        while body.vx > 0.0 && frames < 200 {
            step(&mut body, reins, Fettle::FRESH, &block, 0.05);
            frames += 1;
        }
        (body.x - from, frames as f32 * 0.05, body)
    };
    let (coasted, coast_seconds, _) = stopping(Reins::SLACK);
    let back = Reins { forward: -1.0, ..Reins::SLACK };
    let (pulled, pull_seconds, mut stood) = stopping(back);
    assert!((12.0..=18.0).contains(&coasted), "let go, a gallop ran out over {coasted:.1} blocks in {coast_seconds:.2} s");
    assert!((5.0..=9.0).contains(&pulled), "pulled up, a gallop ran out over {pulled:.1} blocks in {pull_seconds:.2} s");
    assert!(pulled < coasted * 0.6);
    // Stood, the same key backs it -- at a creep that comes on over a
    // moment.
    let x = stood.x;
    step(&mut stood, back, Fettle::FRESH, &block, 0.05);
    assert!(stood.vx < 0.0 && stood.vx > -0.2, "backing came on at {} in a frame", stood.vx);
    for _ in 0..40 {
        step(&mut stood, back, Fettle::FRESH, &block, 0.05);
    }
    assert!((stood.vx + BACKING).abs() < 0.05, "backing at {}", stood.vx);
    assert!(stood.x < x - 1.0, "two seconds of backing went {:.2}", x - stood.x);
}

/// **The faster, the wider** (`turn_radius`): held hard round, a galloping
/// horse draws a circle no tighter than twelve blocks across its middle's
/// path, a trotting one four, and a walking one turns inside two.
#[test]
fn a_galloping_horse_held_hard_round_draws_a_circle_twelve_blocks_out_and_a_walking_one_turns_inside_two() {
    let ground = Ground::flat();
    let block = |x, y, z| ground.at(x, y, z);
    let circle = |gait: Gait| {
        let mut body = Mount::standing(0.5, 20.0, 0.5, 0.0, GALLOP_SECONDS);
        ride(&ground, &mut body, on(gait), 6.0);
        // Back to the middle of the loaded ground, at speed.
        body.x = 0.5;
        body.z = -30.0;
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        let mut turned = 0.0;
        while turned < std::f32::consts::TAU * 1.5 {
            let yaw = body.yaw;
            step(&mut body, Reins { turn: 1.0, ..on(gait) }, Fettle::FRESH, &block, 0.05);
            turned += (body.yaw - yaw).rem_euclid(std::f32::consts::TAU);
            if turned > std::f32::consts::PI {
                lo = [lo[0].min(body.x), lo[1].min(body.z)];
                hi = [hi[0].max(body.x), hi[1].max(body.z)];
            }
        }
        (((hi[0] - lo[0]) + (hi[1] - lo[1])) * 0.25) as f32
    };
    let (walk, trot, gallop) = (circle(Gait::Walk), circle(Gait::Trot), circle(Gait::Gallop));
    println!("held hard round: a walk {walk:.2}, a trot {trot:.2}, a gallop {gallop:.2} blocks from the middle");
    assert!(walk < 2.0, "a walking horse turns on a circle {walk:.2} out");
    assert!((RADIUS_TROT - 0.5..=RADIUS_TROT + 1.0).contains(&trot), "a trotting horse turns on a circle {trot:.2} out");
    assert!(gallop > RADIUS_GALLOP - 0.5, "a galloping horse turned on a circle {gallop:.2} out");
}

/// **A horse on a lip jumps the block beside it, at the server's tick and
/// at the client's frame alike.** Generated country is laid in lips: a turf
/// three quarters high (`dig::lowered`) beside rock or turf a whole block
/// high is a rise of a block and a quarter, and the jump -- "a block and a
/// bit" -- was a block and a quarter only on paper: gravity was taken off
/// before the first step of the rise, so the feet came up `v * dt / 2` short
/// of it, a block and a fifth at sixty frames a second and barely a block at
/// the server's twenty. A ridden horse that met a boulder in the turf stood
/// jumping at it for as long as the rider held the key. Found riding a new world (`newcomer_tests`), stuck thirty blocks
/// from where it was mounted.
#[test]
fn a_horse_standing_on_a_lip_jumps_onto_the_block_beside_it_at_any_frame_rate() {
    for dt in [0.05f32, 1.0 / 60.0, 1.0 / 144.0] {
        let mut ground = Ground::flat();
        for z in -3..=3 {
            for x in -6..6 {
                ground.0.insert((x, 20, z), crate::dig::lowered(BLOCK_GRASS, 3));
            }
            for x in 6..20 {
                ground.0.insert((x, 20, z), BLOCK_STONE);
                ground.0.insert((x, 21, z), BLOCK_GRASS);
            }
        }
        let block = |x, y, z| ground.at(x, y, z);
        // Against the rise, its forelegs at the face of it, as a rider who
        // has walked into it finds the horse.
        let mut body = Mount::standing(6.0 - f64::from(HALF_WIDTH) - 0.01, 20.75, 0.5, 0.0, GALLOP_SECONDS);
        for _ in 0..(3.0 / dt) as usize {
            let reins = Reins { jump: body.on_ground, ..on(Gait::Trot) };
            step(&mut body, reins, Fettle::FRESH, &block, dt);
        }
        assert!(body.y >= 22.0 - 1e-3 && body.x > 7.0, "at {dt} s a step the horse never got up a block and a quarter: at {:.3}, {:.3}", body.x, body.y);

        // ...and a wall two blocks over the lip is still a wall.
        let mut ground = Ground::flat();
        for z in -3..=3 {
            for x in -6..6 {
                ground.0.insert((x, 20, z), crate::dig::lowered(BLOCK_GRASS, 3));
            }
            for y in 20..=22 {
                ground.0.insert((6, y, z), BLOCK_STONE);
            }
        }
        let block = |x, y, z| ground.at(x, y, z);
        let mut body = Mount::standing(6.0 - f64::from(HALF_WIDTH) - 0.01, 20.75, 0.5, 0.0, GALLOP_SECONDS);
        for _ in 0..(3.0 / dt) as usize {
            let reins = Reins { jump: body.on_ground, ..on(Gait::Trot) };
            step(&mut body, reins, Fettle::FRESH, &block, dt);
        }
        assert!(body.x < 6.0, "at {dt} s a step the horse went over a wall two and a quarter blocks high: {:.3}, {:.3}", body.x, body.y);
    }
}
