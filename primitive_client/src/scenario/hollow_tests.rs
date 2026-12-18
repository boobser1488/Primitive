//! **A hollow log, played**: one the generator laid in a wood, found where a
//! player would find it, looked at and through, broken by hand, carried and
//! laid again, and walked into -- under the anticheat.
//!
//! The pictures, through the real renderer:
//!
//! ```text
//! PRIMITIVE_SCENARIO_SHOTS=<absolute dir> cargo test -p primitive_client --lib scenario::hollow_tests -- --nocapture
//! ```

use super::*;
use primitive_shared::hollow;
use primitive_shared::types as t;
use primitive_shared::types::{Axis, BlockId, ChunkPos, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z};
use primitive_shared::worldgen::{Biome, WorldGen};

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

/// **A hollow log the generator laid**, on a seed's own ground: the first
/// one, nearest the spawn, with open turf on both flanks and both ends to
/// stand on. Returns the seed, the cell and the id.
///
/// Generated rather than built, for the reason every find scenario gives:
/// a log typed in by hand is the log its author imagines, on ground nobody
/// made, and passes while the world lays something else.
fn a_generated_hollow_log() -> (u32, (i32, i32, i32), BlockId) {
    for seed in [1337u32, 42, 7] {
        let gen = WorldGen::new(seed);
        for ring in 0..24i32 {
            for cz in -ring..=ring {
                for cx in -ring..=ring {
                    if cx.abs().max(cz.abs()) != ring {
                        continue;
                    }
                    let (ox, oz) = (cx * CHUNK_SIZE_X as i32, cz * CHUNK_SIZE_Z as i32);
                    if !matches!(gen.biome_at(ox + 8, oz + 8), Biome::Forest | Biome::BirchForest | Biome::DeadForest) {
                        continue;
                    }
                    let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
                    let at = |x: i32, y: i32, z: i32| -> Option<BlockId> {
                        ((1..15).contains(&x) && (1..15).contains(&z) && (1..CHUNK_SIZE_Y as i32 - 3).contains(&y))
                            .then(|| chunk.get(x as usize, y as usize, z as usize))
                    };
                    for y in 2..CHUNK_SIZE_Y as i32 - 4 {
                        for z in 3..13 {
                            for x in 3..13 {
                                let Some(id) = at(x, y, z).filter(|&b| hollow::is_hollow_log(b)) else { continue };
                                // Open round it at its own height and the two
                                // over it, on ground: somewhere to stand on
                                // every side and to see it from.
                                let open = [(1, 0), (-1, 0), (0, 1), (0, -1), (2, 0), (-2, 0), (0, 2), (0, -2)].iter().all(|&(dx, dz)| {
                                    (0..3).all(|dy| at(x + dx, y + dy, z + dz).is_some_and(|b| !t::is_collidable(b)))
                                        && at(x + dx, y - 1, z + dz).is_some_and(t::has_full_top)
                                });
                                if open {
                                    return (seed, (ox + x, y, oz + z), id);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    panic!("no hollow log with room round it near the spawn of three seeds");
}

/// A picture from anywhere: the camera put at `eye` and turned to `at`, and
/// put back after.
fn shot_from(s: &mut Scenario, eye: DVec3, at: DVec3, name: &str) {
    let kept = (s.camera.position, s.camera.yaw, s.camera.pitch);
    let dir = (at - eye).as_vec3().normalize();
    s.camera.position = eye;
    s.camera.yaw = dir.z.atan2(dir.x);
    s.camera.pitch = dir.y.asin();
    s.shot(name);
    (s.camera.position, s.camera.yaw, s.camera.pitch) = kept;
}

#[test]
fn a_hollow_log_in_a_wood_is_broken_by_hand_carried_laid_again_and_walked_into_without_a_correction() {
    let (seed, cell, id) = a_generated_hollow_log();
    let mut s = Scenario::with(primitive_server::settings::ServerSettings {
        world_preset: primitive_shared::worldgen::Preset::Normal,
        world_seed: seed,
        view_distance_chunks: 4,
        ..scenario_settings()
    });
    s.server().console_command("/time noon");
    let along = hollow::axis(id);
    let (ax, az) = if along == Axis::X { (1, 0) } else { (0, 1) };
    // Two cells off its flank, across the log, looking at its side.
    let flank = (cell.0 + 2 * az, cell.1, cell.2 + 2 * ax);
    s.stand_at((f64::from(flank.0) + 0.5, f64::from(flank.1) + 0.2, f64::from(flank.2) + 0.5));
    assert_eq!(s.block(cell), Some(id), "the scenario's world has no hollow log where the generator laid one");

    // **The pictures**: the side, the end ring, and from inside the core
    // looking along it at the day.
    let middle = DVec3::new(f64::from(cell.0) + 0.5, f64::from(cell.1) + 0.5, f64::from(cell.2) + 0.5);
    let (axd, azd) = (f64::from(ax), f64::from(az));
    shot_from(&mut s, middle + DVec3::new(azd * 2.6 + axd * 0.8, 1.1, axd * 2.6 + azd * 0.8), middle, "hollow/side");
    shot_from(&mut s, middle + DVec3::new(axd * 2.2 + azd * 0.5, 0.35, azd * 2.2 + axd * 0.5), middle, "hollow/end_ring");
    shot_from(&mut s, middle + DVec3::new(axd * 0.45, 0.0, azd * 0.45), middle - DVec3::new(axd * 4.0, 0.0, azd * 4.0), "hollow/through_the_core");

    // **Broken by hand**, from the flank: no tool in the hand.
    let empty = (0..crate::logic::inventory::HOTBAR_SLOTS).find(|&slot| s.inventory.block_in(slot).is_none()).expect("an empty square");
    s.input.hotbar_slot = empty;
    s.send(ClientMessage::SelectSlot { slot: empty as u8 });
    s.frames(3);
    let aimed = [0.5f64, 0.9, 0.1].into_iter().any(|up| {
        s.look_at(DVec3::new(f64::from(cell.0) + 0.5, f64::from(cell.1) + up, f64::from(cell.2) + 0.5));
        s.frame();
        s.aimed().map(|(at, _)| at) == Some(cell)
    });
    assert!(aimed, "the hollow log could not be aimed at from its flank: {:?}", s.aimed());
    s.input.breaking = true;
    let mut frames = 0u32;
    while frames < (8.0 / FRAME) as u32 && s.block(cell).is_some_and(hollow::is_hollow_log) {
        s.frame();
        frames += 1;
    }
    s.input.breaking = false;
    assert!(!s.block(cell).is_some_and(hollow::is_hollow_log), "a hollow log would not come apart by hand in eight seconds");
    let took = frames as f32 * FRAME;
    // Rotten wood: quicker by hand than a sound fallen trunk.
    let trunk = t::break_seconds(t::oriented(t::BLOCK_LOG, Axis::X)).expect("a fallen trunk comes apart");
    assert!(took < trunk * 0.6, "a hollow log took {took:.1} s by hand, a sound trunk {trunk:.1} s");

    // **Picked up, as itself, in its own wood.**
    s.seconds(0.6);
    s.pick_up_round(3.0);
    let carried = hollow::carried(id);
    assert!(s.until(3.0, |s| s.inventory.count(carried) >= 1), "the hollow log did not come to the pack");

    // **Laid again**, on the ground where it was, by the ordinary right
    // click aimed at the ground's top, looking along its old axis turned:
    // from the flank, so it lies across the way it lay.
    s.select(carried);
    s.look_at_face((cell.0, cell.1 - 1, cell.2), (0, 1, 0));
    s.frame();
    s.use_aimed();
    assert!(
        s.until(3.0, |s| s.block(cell).is_some_and(hollow::is_hollow_log)),
        "the hollow log was not laid again: {:?}",
        s.block(cell).map(t::block_name)
    );
    let laid = s.block(cell).expect("the cell is loaded");
    let across = if along == Axis::X { Axis::Z } else { Axis::X };
    assert_eq!(hollow::axis(laid), across, "laid from its flank, it does not lie the way the player looked");
    assert_eq!(hollow::log_of(laid), hollow::log_of(id), "laid again in another wood");
    s.shot("hollow/laid_again");

    // **Stood against**: walked into the open end it now shows the player,
    // for two seconds. The core is narrower than a body is tall, so the
    // player stops at the end and is never corrected for trying.
    s.hold(Action::Forward);
    s.seconds(2.0);
    s.release_all();
    s.seconds(0.5);
    let feet = s.feet();
    let inside = |f: DVec3| {
        let (x, z) = (f.x - f64::from(cell.0), f.z - f64::from(cell.2));
        (0.0..1.0).contains(&x) && (0.0..1.0).contains(&z)
    };
    assert!(!inside(feet), "the player walked into the hollow log: feet at {feet:?}, log at {cell:?}");
    let to_log = DVec3::new(middle.x - feet.x, 0.0, middle.z - feet.z).length();
    assert!(to_log < 1.0, "the player stopped short of the hollow log, {to_log:.2} from its middle");
    no_corrections(&s);
}

/// Every cell of a box of the server's world, with the water each holds beside
/// its block: what "nothing moved" is asked of.
fn the_pool(s: &Scenario, from: (i32, i32, i32), to: (i32, i32, i32)) -> Vec<((i32, i32, i32), BlockId, u8)> {
    let mut cells = Vec::new();
    for x in from.0..=to.0 {
        for y in from.1..=to.1 {
            for z in from.2..=to.2 {
                let block = s.server().block_at(x, y, z).expect("the pool's chunks are loaded");
                cells.push(((x, y, z), block, s.server().held_water_at(x, y, z).unwrap_or(0)));
            }
        }
    }
    cells
}

/// Lays a hollow log on the floor of `cell` by the ordinary right click,
/// looking along `yaw` from where the player stands.
fn lay_a_log(s: &mut Scenario, log: BlockId, cell: (i32, i32, i32)) {
    s.select(log);
    s.look_at_face((cell.0, cell.1 - 1, cell.2), (0, 1, 0));
    s.frame();
    s.use_aimed();
    assert!(
        s.until(5.0, |s| s.block(cell).is_some_and(hollow::is_hollow_log)),
        "no hollow log was laid at {cell:?}: {:?}, aimed {:?}",
        s.block(cell).map(t::block_name),
        s.aimed()
    );
}

#[test]
fn a_hollow_log_in_a_pool_holds_the_pools_water_level_and_still_and_breaking_it_leaves_the_pool() {
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z0) = FIELD;
    let y = GROUND;
    let oak = hollow::hollow_log(t::BLOCK_LOG, Axis::X).expect("an oak hollow log");
    s.give(hollow::carried(oak), 2);
    // **A log laid dry in a hollow dug in the field**, from the east, so it
    // lies along x -- and then a pool dug beside its west end, a cell deep,
    // seven along x and five across. The pool comes into the log through
    // its open end.
    let b = (x0 + 7, y, z0 + 2);
    s.stand_at(feet_on(x0 + 8, b.2));
    // The field's tufts off the bank, where a hand reaching for the floor of
    // the hollow would take one instead.
    let mut cleared = vec![(b, t::BLOCK_AIR)];
    for x in x0 - 1..=x0 + 9 {
        for z in z0 - 3..=z0 + 5 {
            cleared.push(((x, y + 1, z), t::BLOCK_AIR));
        }
    }
    s.build(&cleared);
    lay_a_log(&mut s, hollow::carried(oak), b);
    assert_eq!(hollow::axis(s.block(b).unwrap()), Axis::X, "the log laid from the east does not lie along x");
    assert_eq!(s.server().held_water_at(b.0, b.1, b.2), Some(0), "a log laid in a dry hollow holds water");
    let mut dug = Vec::new();
    for x in x0..=x0 + 6 {
        for z in z0..=z0 + 4 {
            dug.push(((x, y, z), t::BLOCK_WATER));
        }
    }
    // Not `build`, which waits for every cell to read as what was put there:
    // the pool starts into the log the tick it arrives, and the cell beside
    // the log is seven eighths before the client hears it was eight.
    for &((x, y, z), block) in &dug {
        s.server().place_block(x, y, z, block);
    }
    assert!(
        s.until(20.0, |s| dug.iter().all(|&(cell, _)| s.block(cell).is_some_and(t::is_liquid))),
        "the client was never told about the pool"
    );
    let filled = s.until(20.0, |s| {
        let held = s.server().held_water_at(b.0, b.1, b.2).unwrap_or(0);
        let pool = primitive_shared::fluid::depth(s.server().block_at(b.0 - 1, b.1, b.2).unwrap_or(t::BLOCK_AIR));
        held > 0 && held.abs_diff(pool) <= 1
    });
    assert!(
        filled,
        "the pool did not fill the log at its end to its own level: the log holds {:?}, the pool beside it {:?}",
        s.server().held_water_at(b.0, b.1, b.2),
        s.server().block_at(b.0 - 1, b.1, b.2).map(t::block_name)
    );
    // Let the pool settle round the water it gave the log.
    s.seconds(10.0);

    // **Laid in the pool, a log is full of the pool** (`held::kept_from`):
    // from the bank south of it, so it lies north-south, both ends in the
    // water.
    let a = (x0 + 3, y, z0 + 2);
    s.stand_at(feet_on(a.0, z0 - 2));
    let pool_here = primitive_shared::fluid::depth(s.server().block_at(a.0, a.1, a.2).unwrap_or(t::BLOCK_AIR));
    // **Sent as the hand at the pool's bed sends it**, not clicked from the
    // bank: a click at a pool's surface is a drink (`UseGesture::Water`), so
    // a log goes into a pool from a swimmer's hand at its bed. What is under
    // test is the server's answer to the placement -- the anticheat, the
    // pack, the water kept -- and that is this message, whoever's hand.
    s.select(hollow::carried(oak));
    s.send(ClientMessage::SetBlock {
        global_x: a.0,
        global_y: a.1,
        global_z: a.2,
        block_id: t::placed(hollow::carried(oak), std::f32::consts::FRAC_PI_2, (0, 1, 0)),
    });
    assert!(
        s.until(5.0, |s| s.block(a).is_some_and(hollow::is_hollow_log)),
        "no hollow log was laid in the pool at {a:?}: {:?}",
        s.block(a).map(t::block_name)
    );
    assert_eq!(s.server().held_water_at(a.0, a.1, a.2), Some(pool_here), "a log laid in the pool does not hold the pool's water");
    assert!(
        s.until(3.0, |s| s.chunks.held_water(a.0, a.1, a.2) == pool_here),
        "the client was never told how full the log is: {} of {pool_here}",
        s.chunks.held_water(a.0, a.1, a.2)
    );
    s.seconds(5.0);

    // The pictures: the pool with its two logs from the bank, and the end of
    // the full one at the waterline.
    let middle = DVec3::new(f64::from(a.0) + 0.5, f64::from(y) + 0.6, f64::from(a.2) + 0.5);
    shot_from(&mut s, middle + DVec3::new(-3.0, 2.2, -3.5), middle, "hollow/in_a_pool");
    shot_from(&mut s, middle + DVec3::new(0.3, 0.55, -2.6), middle, "hollow/in_a_pool_end");
    let bm = DVec3::new(f64::from(b.0) + 0.5, f64::from(y) + 0.6, f64::from(b.2) + 0.5);
    shot_from(&mut s, bm + DVec3::new(-2.2, 1.4, 1.6), bm, "hollow/filled_from_the_pool_end");

    // **Thirty seconds of rest**: not a cell of the pool, the logs or the
    // water in them moves, and nothing about them is told.
    let (low, high) = ((x0 - 1, y - 1, z0 - 1), (x0 + 8, y + 1, z0 + 5));
    let at_rest = the_pool(&s, low, high);
    let heard_before = s.heard.len();
    s.seconds(30.0);
    let later = the_pool(&s, low, high);
    let moved: Vec<_> = at_rest.iter().zip(&later).filter(|(a, b)| a != b).map(|(a, b)| (a.0, (t::block_name(a.1), a.2), (t::block_name(b.1), b.2))).collect();
    assert!(moved.is_empty(), "the pool with hollow logs in it moved on its own in thirty seconds: {moved:?}");
    let told = s.heard[heard_before..]
        .iter()
        .filter(|m| matches!(m, ServerMessage::HeldWater { .. } | ServerMessage::BlockUpdate(_) | ServerMessage::BlockUpdates(_)))
        .count();
    assert_eq!(told, 0, "the server told the client of {told} changes to water at rest");

    // **Broken out of the pool below the waterline, it leaves the pool**
    // (`held::left_behind`), and nothing churns.
    s.stand_at(feet_on(a.0, z0 - 1));
    let empty = (0..crate::logic::inventory::HOTBAR_SLOTS).find(|&slot| s.inventory.block_in(slot).is_none()).expect("an empty square");
    s.input.hotbar_slot = empty;
    s.send(ClientMessage::SelectSlot { slot: empty as u8 });
    s.frames(3);
    let aimed = [0.5f64, 0.85, 0.15].into_iter().any(|up| {
        s.look_at(DVec3::new(f64::from(a.0) + 0.5, f64::from(a.1) + up, f64::from(a.2) + 0.5));
        s.frame();
        crate::aimed_block_to_mine(&s.chunks, &s.camera).map(|(at, _)| at) == Some(a)
    });
    assert!(aimed, "the log in the pool could not be aimed at: {:?}", crate::aimed_block_to_mine(&s.chunks, &s.camera));
    s.input.breaking = true;
    let broke = s.until(10.0, |s| s.server().block_at(a.0, a.1, a.2).is_some_and(|b| !hollow::is_hollow_log(b)));
    s.input.breaking = false;
    assert!(broke, "the log in the pool would not come apart");
    let left = s.server().block_at(a.0, a.1, a.2).unwrap_or(t::BLOCK_AIR);
    assert!(
        t::block_kind(left) == t::BLOCK_WATER && primitive_shared::fluid::depth(left).abs_diff(pool_here) <= 1,
        "breaking a log out of a pool of {pool_here} eighths left {:?}",
        t::block_name(left)
    );
    s.seconds(10.0);
    let one = the_pool(&s, low, high);
    s.seconds(10.0);
    let two = the_pool(&s, low, high);
    assert!(one == two, "the water was still moving twenty seconds after the log was broken out of the pool");

    // **Half full, seen down its core**: a channel dug three cells south of
    // the pool, four eighths deep, a log laid in its middle along it. The
    // surface in the core is at the channel's own height, with no pane at
    // the log's ends and no dry hole in it.
    let (cx, cz) = (x0 + 3, z0 + 9);
    s.stand_at(feet_on(cx + 2, cz));
    let channel: Vec<_> = (cz - 2..=cz + 2).map(|z| ((cx, y, z), primitive_shared::fluid::with_depth(4))).collect();
    for &((x, y, z), block) in &channel {
        s.server().place_block(x, y, z, block);
    }
    assert!(s.until(20.0, |s| channel.iter().all(|&(cell, _)| s.block(cell).is_some_and(t::is_liquid))));
    s.give(hollow::carried(oak), 1);
    s.select(hollow::carried(oak));
    s.send(ClientMessage::SetBlock {
        global_x: cx,
        global_y: y,
        global_z: cz,
        block_id: t::placed(hollow::carried(oak), std::f32::consts::FRAC_PI_2, (0, 1, 0)),
    });
    assert!(s.until(5.0, |s| s.block((cx, y, cz)).is_some_and(hollow::is_hollow_log)), "no log in the channel");
    assert!(s.until(5.0, |s| s.chunks.held_water(cx, y, cz) == 4), "the log in the channel is not half full: {}", s.chunks.held_water(cx, y, cz));
    s.seconds(3.0);
    let log = DVec3::new(f64::from(cx) + 0.5, f64::from(y) + 0.5, f64::from(cz) + 0.5);
    shot_from(&mut s, log + DVec3::new(0.0, 0.25, -1.9), log, "hollow/half_full_down_the_core");
    shot_from(&mut s, log + DVec3::new(1.6, 1.2, -1.8), log, "hollow/half_full_from_the_bank");

    // **Beside a sound lying log of the same wood**, both along x, then both
    // along z: the bark on the flank and the ring at the end are to be the
    // sound log's own, texel for texel (`mesh_hollow_tests`).
    let (px, pz) = (x0 + 12, z0 + 2);
    s.stand_at(feet_on(px + 1, pz - 3));
    let birch = |axis| hollow::hollow_log(t::BLOCK_BIRCH_LOG, axis).expect("a birch hollow log");
    s.build(&[
        ((px, y + 1, pz), t::oriented(t::BLOCK_BIRCH_LOG, Axis::X)),
        ((px + 2, y + 1, pz), birch(Axis::X)),
        ((px, y + 1, pz + 3), t::oriented(t::BLOCK_BIRCH_LOG, Axis::Z)),
        ((px + 2, y + 1, pz + 3), birch(Axis::Z)),
    ]);
    let pair = DVec3::new(f64::from(px) + 1.5, f64::from(y) + 1.5, f64::from(pz) + 0.5);
    shot_from(&mut s, pair + DVec3::new(0.0, 0.9, -3.2), pair, "hollow/beside_a_lying_birch_along_x");
    let pair = DVec3::new(f64::from(px) + 1.5, f64::from(y) + 1.5, f64::from(pz) + 3.5);
    shot_from(&mut s, pair + DVec3::new(0.0, 0.9, -2.6), pair, "hollow/beside_a_lying_birch_along_z");
    no_corrections(&s);
}
