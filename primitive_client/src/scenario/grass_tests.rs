//! **Grass, as a player meets it**: "ещё нашёл проблему с коллизией травы,
//! падением дерева на траву", and "рвёшь высокую траву -- волокна нет".
//!
//! Walked through first, every kind the generator grows, on flat turf and
//! on lips -- and it stopped nobody, lifted nobody and was never corrected,
//! which this holds. What the grass did stop was a *blow*: a sheep or a
//! friend standing in high grass could not be struck
//! (`physics::raycast_blow`). A tree felled into high grass lay under a row
//! of the grass's own tops standing on its logs (`land_trees`). And high
//! grass torn up gave no fibre at all, by either half, by hand or knife.

use super::*;
use primitive_shared::dig::lowered;
use primitive_shared::types as t;

/// A patch of `plant` (both halves of a tall one) over the turf from
/// `from` to `to` on x, three either side of `z`.
fn patch(s: &mut Scenario, (from, to): (i32, i32), z: i32, plant: t::BlockId) {
    let mut cells = Vec::new();
    for x in from..=to {
        for dz in -3..=3 {
            cells.push(((x, GROUND + 1, z + dz), plant));
            let top = if t::is_tall_plant(plant) { plant | t::PLANT_TOP } else { t::BLOCK_AIR };
            cells.push(((x, GROUND + 2, z + dz), top));
        }
    }
    s.build(&cells);
}

#[test]
fn a_sheep_standing_in_long_grass_is_struck_and_not_the_grass_in_front_of_it() {
    use primitive_shared::animals::Species;
    for plant in [t::BLOCK_TALL_GRASS, t::BLOCK_HIGH_GRASS, t::BLOCK_FERN] {
        let mut s = Scenario::new();
        s.server().hold_wild_spawning();
        s.server().console_command("/time noon");
        let (x0, z) = FIELD;
        s.stand_at(feet_on(x0, z));
        patch(&mut s, (x0 + 1, x0 + 4), z, plant);
        s.give(t::BLOCK_STICK, 1);
        s.select(t::BLOCK_STICK);
        s.face(0.0);
        let sheep = s.server().spawn_animal(Species::Sheep, (x0 as f32 + 2.5, GROUND as f32 + 1.0, z as f32 + 0.5)).expect("a sheep");
        assert!(s.until(3.0, |s| s.in_view.iter().any(|e| e.id == sheep)), "the sheep never reached the client");
        let full = s.server().animal_health(sheep).expect("the sheep is alive");
        let mut landed = false;
        for _ in 0..6 {
            let pose = s.server().animal_pose(sheep).expect("the sheep stands");
            s.look_at(DVec3::new(pose.centre.0, pose.centre.1, pose.centre.2));
            s.input.mouse_grabbed = true;
            s.input.breaking = true;
            s.frames(2);
            s.input.breaking = false;
            if s.until(1.5, |s| s.server().animal_health(sheep).is_some_and(|h| h < full)) {
                landed = true;
                break;
            }
        }
        let cut: Vec<_> = (x0 + 1..=x0 + 4).filter(|&x| s.block((x, GROUND + 1, z)) != Some(plant)).collect();
        println!("[blow] {}: landed {landed}, plants cut on the line at x {cut:?}", t::block_name(plant));
        assert!(landed, "six blows at a sheep standing in {} landed on nothing; the plants cut on the way: {cut:?}", t::block_name(plant));
    }
}

/// Where on a plant a player looks to pull it: its stem, a third of the way
/// up the cell, where `plant_spot` stands it.
fn stem(cell: (i32, i32, i32), plant: t::BlockId) -> DVec3 {
    let spot = primitive_shared::plant_spot::spot([cell.0, cell.1, cell.2], plant);
    DVec3::new(
        f64::from(cell.0) + f64::from(spot.middle[0]),
        f64::from(cell.1) + f64::from(spot.height).min(1.0) * 0.35,
        f64::from(cell.2) + f64::from(spot.middle[1]),
    )
}

#[test]
fn high_grass_torn_up_by_either_half_by_hand_or_with_a_knife_gives_one_strand_of_fibre() {
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let mut torn = Vec::new();
    for (k, (half, knife)) in [(0, false), (1, false), (0, true), (1, true)].into_iter().enumerate() {
        let cell = (x0 + 2, GROUND + 1, z - 3 + 2 * k as i32);
        s.build(&[(cell, t::BLOCK_HIGH_GRASS), ((cell.0, cell.1 + 1, cell.2), t::BLOCK_HIGH_GRASS | t::PLANT_TOP)]);
        s.stand_at(feet_on(x0, cell.2));
        if knife {
            s.give(t::BLOCK_FLINT_KNIFE, 1);
            s.select(t::BLOCK_FLINT_KNIFE);
        }
        let before = s.inventory.count(t::BLOCK_FIBER);
        let aim = (cell.0, cell.1 + half, cell.2);
        s.look_at(stem(aim, t::BLOCK_HIGH_GRASS | if half == 1 { t::PLANT_TOP } else { 0 }));
        assert_eq!(s.aimed().map(|(c, _)| c), Some(aim), "the look did not land on the high grass's {half} half");
        s.input.breaking = true;
        let gone = s.until(6.0, |s| s.block(cell) == Some(t::BLOCK_AIR) && s.block((cell.0, cell.1 + 1, cell.2)) == Some(t::BLOCK_AIR));
        s.input.breaking = false;
        assert!(gone, "the high grass was never torn up by its {half} half: {:?}", s.block(cell).map(t::block_name));
        // What a break gives lies where the plant stood, for a hand to take
        // up (`ClientMessage::PickUp`): everything in reach, taken.
        s.seconds(1.0);
        s.pick_up_round(4.0);
        torn.push(s.inventory.count(t::BLOCK_FIBER) - before);
    }
    println!("[fibre] strands from high grass (lower hand, upper hand, lower knife, upper knife): {torn:?}");
    assert_eq!(torn, vec![1, 1, 1, 1], "high grass torn four ways gave these strands");
    no_corrections(&s);
}

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:#?}", s.corrections);
}

#[test]
fn a_player_standing_in_high_grass_is_struck_by_a_friend_and_not_the_grass() {
    let mut striker = Scenario::new();
    let mut struck = striker.join("struck");
    striker.server().console_command("/time noon");
    let (x0, z) = FIELD;
    striker.stand_at(feet_on(x0, z));
    struck.stand_at(feet_on(x0 + 2, z));
    patch(&mut striker, (x0 + 1, x0 + 4), z, t::BLOCK_HIGH_GRASS);
    striker.until_both(&mut struck, 1.0, |_, _| false);
    let at = struck.feet();
    striker.look_at(DVec3::new(at.x, at.y + 1.1, at.z));
    striker.input.mouse_grabbed = true;
    striker.input.breaking = true;
    striker.frames(2);
    striker.input.breaking = false;
    let landed = striker.until_both(&mut struck, 3.0, |_, s| {
        s.heard.iter().any(|m| matches!(m, ServerMessage::Struck { .. }))
    });
    let cut = striker.block((x0 + 1, GROUND + 1, z)).map(t::block_name);
    assert!(landed, "a punch at a chest in high grass landed on nobody; the grass in front is now {cut:?}");
}

fn plants() -> Vec<(&'static str, t::BlockId)> {
    vec![
        ("bare", t::BLOCK_AIR),
        ("tall_grass", t::BLOCK_TALL_GRASS),
        ("high_grass", t::BLOCK_HIGH_GRASS),
        ("dry_grass", t::BLOCK_DRY_GRASS),
        ("fern", t::BLOCK_FERN),
        ("nettle", t::BLOCK_NETTLE),
        ("bracken", t::BLOCK_BRACKEN),
        ("fireweed", t::BLOCK_FIREWEED),
        ("cattail", t::BLOCK_CATTAIL),
        ("reeds", t::BLOCK_REEDS),
        ("flower", t::BLOCK_FLOWER),
        ("berry_bush", t::BLOCK_BERRY_BUSH),
        ("pebble", t::BLOCK_PEBBLE),
    ]
}

fn lay(s: &mut Scenario, x0: i32, z: i32, plant: t::BlockId, ground: t::BlockId) {
    let mut cells = Vec::new();
    for dx in -2..=12 {
        for dz in -1..=1 {
            cells.push(((x0 + dx, GROUND, z + dz), if (3..=8).contains(&dx) { ground } else { t::BLOCK_GRASS }));
            let p = if (3..=8).contains(&dx) { plant } else { t::BLOCK_AIR };
            cells.push(((x0 + dx, GROUND + 1, z + dz), p));
            let top = if t::is_tall_plant(p) { p | t::PLANT_TOP } else { t::BLOCK_AIR };
            cells.push(((x0 + dx, GROUND + 2, z + dz), top));
            cells.push(((x0 + dx, GROUND + 3, z + dz), t::BLOCK_AIR));
        }
    }
    s.build(&cells);
}

/// **Every low plant and grass the generator grows, walked through** on a
/// flat meadow and down onto and off a strip of half-block lips: nothing
/// lifts the feet, nothing stops them, the slowest is the nettle's wade, and
/// the server never corrects a step. Measured before anything here changed,
/// and it was already so -- what "the grass's collision" turned out to be was
/// the blow, below; this holds the walking to it.
#[test]
fn walking_through_every_kind_of_grass_and_low_plant_is_never_a_step_a_wall_or_a_correction() {
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z0) = FIELD;
    let mut failures = Vec::new();
    for (ground_name, ground) in [("flat", t::BLOCK_GRASS), ("lips", lowered(t::BLOCK_GRASS, 2))] {
        let mut bare = None;
        for (i, (name, plant)) in plants().into_iter().enumerate() {
            let z = z0 + 4 * i as i32;
            s.stand_at(feet_on(x0, z));
            lay(&mut s, x0, z, plant, ground);
            s.frames(5);
            let before = s.corrections.len();
            let from = s.feet();
            s.face(0.0);
            s.hold(Action::Forward);
            let mut high = f64::MIN;
            for _ in 0..150 {
                s.frame();
                high = high.max(s.feet().y);
            }
            s.release_all();
            s.frames(10);
            let travelled = s.feet().x - from.x;
            let bare = *bare.get_or_insert(travelled);
            let lifted = high - f64::from(GROUND + 1);
            println!("[walk] {ground_name:5} {name:12} travelled {travelled:.2} of {bare:.2}, highest {lifted:+.3}");
            let corrected = &s.corrections[before..];
            if lifted > 1e-3 || travelled < bare * t::surface_drag(plant).min(1.0) as f64 * 0.95 || !corrected.is_empty() {
                failures.push(format!("{ground_name} {name}: travelled {travelled:.2} of {bare:.2}, lifted {lifted:.3}, corrected {corrected:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "walking through plants:\n{}", failures.join("\n"));
}

/// **An oak felled into a stand of high grass, nettle and a meadow's tufts
/// lies on the turf with nothing growing out of it**, for the one who felled
/// it and for a friend watching -- and a stone set by hand into high grass
/// takes the whole plant too. Before: the log was written over the lower
/// half and the upper half stood on it, a row of seed heads on every log,
/// the trunk drawn buried in the meadow.
#[test]
fn a_tree_felled_into_tall_plants_lies_with_no_half_plant_standing_on_it_for_either_player() {
    use super::felling_tests::{fell_and_shoot, real_tree};
    use primitive_shared::worldgen::{Biome, Zone};
    let mut s = Scenario::new();
    let mut friend = s.join("friend");
    s.server().console_command("/time noon");
    let (x0, z0) = FIELD;
    let tree = real_tree(Zone::Temperate, Biome::Forest, 4, |b| t::block_kind(b) == t::BLOCK_LOG);
    let kinds = [("high_grass", t::BLOCK_HIGH_GRASS), ("nettle", t::BLOCK_NETTLE), ("tall_grass", t::BLOCK_TALL_GRASS)];
    for (k, (name, plant)) in kinds.into_iter().enumerate() {
        let root = (x0 + 40 * k as i32, GROUND + 1, z0);
        friend.stand_at(feet_on(root.0 + 8, z0 - 12));
        s.stand_at(feet_on(root.0 + 5, z0 + 15));
        patch(&mut s, (root.0 + 1, root.0 + 14), z0, plant);
        let Some(fall) = fell_and_shoot(&mut s, &tree, root, &format!("grass_fell/{name}")) else {
            panic!("the oak in the {name} never fell");
        };
        // The friend's frames were not run while the feller's were: their
        // picture of the fall starts now, and the logs are theirs when it ends.
        s.until_both(&mut friend, 1.0, |_, f| !f.falls.is_empty());
        s.until_both(&mut friend, 5.0, |_, f| f.falls.is_empty());
        s.until_both(&mut friend, 0.5, |_, _| false);
        assert!(fall.laid.len() >= 5, "the oak in the {name} laid only {} logs", fall.laid.len());
        let mut wrong = Vec::new();
        for &(cell, block) in &fall.laid {
            let over = (cell.0, cell.1 + 1, cell.2);
            for (who, p) in [("server", None), ("feller", Some(&s)), ("friend", Some(&friend))] {
                let at = |c: (i32, i32, i32)| match p {
                    Some(p) => p.block(c),
                    None => s.server().block_at(c.0, c.1, c.2),
                };
                let (here, above) = (at(cell), at(over));
                let half = above.is_some_and(|b| t::is_tall_plant(b) && !fall.laid.iter().any(|&(c, _)| c == over));
                if here != Some(block) || half {
                    wrong.push(format!("{who} at {cell:?}: {:?} under {:?}", here.map(t::block_name), above.map(t::block_name)));
                }
            }
        }
        assert!(wrong.is_empty(), "the oak felled into {name} lies wrong:\n{}", wrong.join("\n"));
    }

    // ...and a stone set into high grass by hand.
    let cell = (x0 + 3, GROUND + 1, z0 + 30);
    s.stand_at(feet_on(x0, cell.2));
    patch(&mut s, (cell.0, cell.0), cell.2, t::BLOCK_HIGH_GRASS);
    s.give(t::BLOCK_COBBLESTONE, 1);
    s.select(t::BLOCK_COBBLESTONE);
    s.look_at(stem(cell, t::BLOCK_HIGH_GRASS));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.block(cell) == Some(t::BLOCK_COBBLESTONE)), "the stone never went into the high grass: {:?}", s.block(cell).map(t::block_name));
    let over = (cell.0, cell.1 + 1, cell.2);
    assert!(
        s.until(2.0, |s| s.block(over) == Some(t::BLOCK_AIR) && s.server().block_at(over.0, over.1, over.2) == Some(t::BLOCK_AIR)),
        "the high grass's top stood on the stone set into it: {:?}",
        s.block(over).map(t::block_name)
    );
    no_corrections(&s);
}

/// **A click at the turf is a small poke, not a tremble**: «если так стоять
/// и кликать по траве, то копьё или другой инструмент дрожит». A click at the
/// grass is a mow, a quarter-second bite, and the blow fitted to it played the
/// arm's whole travel in that time -- the spear's point went from a third of
/// its reach drawn back to a quarter out between two frames, every click
/// (`hand::QUICK_BLOW_REACH`). Played as a player clicks: the button down six
/// frames in every twenty-four, four times, with a spear and with a pick.
#[test]
fn clicking_at_the_turf_with_a_spear_or_a_pick_does_not_jerk_the_tool() {
    for tool in [t::BLOCK_FLINT_SPEAR, t::BLOCK_STONE_PICKAXE] {
        let mut s = Scenario::new();
        s.server().hold_wild_spawning();
        s.server().console_command("/time noon");
        let (x0, z) = FIELD;
        s.stand_at(feet_on(x0, z));
        s.give(tool, 1);
        s.select(tool);
        s.look_at(DVec3::new(f64::from(x0) + 1.5, f64::from(GROUND) + 1.0, f64::from(z) + 0.5));
        s.frames(30);
        s.input.mouse_grabbed = true;
        let (mut worst, mut last): (f32, Option<(f32, f32)>) = (0.0, None);
        for _ in 0..4 {
            for f in 0..24 {
                s.input.breaking = f < 6;
                s.frames(1);
                let held = s.inventory.block_in(s.input.hotbar_slot);
                let now = (s.hand.swing(), s.hand.body_motion(held).thrust);
                if let Some((swing, thrust)) = last {
                    worst = worst.max((now.0 - swing).abs()).max((now.1 - thrust).abs());
                }
                last = Some(now);
            }
        }
        println!("[click] {}: the largest step of the arm between two frames, {worst:.3}", t::block_name(tool));
        assert!(worst < 0.2, "a click at the turf with {} moved the arm {worst:.3} of its travel in one frame", t::block_name(tool));
    }
}

/// **A prickly pear's cutting is walked through and a clump is walked
/// into**: «если идти в росток опунции, то будет так же дёргать». One pad a
/// hand high was a box under the step height, so a walker holding nothing
/// but forward was lifted half a block onto it and dropped off the far side.
/// The feet stay on the sand now, the server agrees with every stride, and
/// the cutting is still under the crosshair for a hand to pull.
#[test]
fn a_cactus_cutting_is_walked_through_without_a_lurch_and_a_clump_still_stops_the_walker() {
    use primitive_shared::opuntia::{at_stage, Stage};
    for stage in [Stage::Cutting, Stage::Pair] {
        let mut s = Scenario::new();
        s.server().hold_wild_spawning();
        let (x0, z) = FIELD;
        s.stand_at(feet_on(x0, z));
        s.face(0.0);
        s.seconds(0.5);
        let cell = (x0 + 3, GROUND + 1, z);
        s.build(&[(cell, at_stage(stage))]);
        s.look_at(DVec3::new(f64::from(cell.0) + 0.5, f64::from(cell.1) + 0.15, f64::from(cell.2) + 0.5));
        assert_eq!(s.aimed().map(|(c, _)| c), Some(cell), "a {stage:?} is not under the crosshair");
        s.face(0.0);
        s.hold(crate::ui::keybinds::Action::Forward);
        let mut highest = 0.0f64;
        for _ in 0..120 {
            s.frames(1);
            highest = highest.max(s.feet().y - f64::from(GROUND + 1));
        }
        s.release(crate::ui::keybinds::Action::Forward);
        let gone = s.feet().x - f64::from(x0);
        println!("[cactus] {stage:?}: the feet rose {highest:.3} and got {gone:.2} blocks");
        assert!(highest < 0.01, "walking at a {stage:?} lifted the feet {highest:.3}");
        if stage == Stage::Cutting {
            assert!(gone > 5.0, "a cutting stopped the walker {gone:.2} blocks out");
        } else {
            assert!(gone < 3.5, "the walker went through a clump of two pads: {gone:.2} blocks");
        }
        no_corrections(&s);
    }
}