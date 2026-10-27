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
