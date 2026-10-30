//! **Water against a wall and water drained away, played** under the
//! anticheat: the two things the owner saw wrong with water's physics.
//!
//! * "наливается в углы через стены" -- a pool beside a wall of whole blocks
//!   filling the corner diagonally across the joint of two of them;
//! * "кувшинки остаются в воздухе если воду слить" -- lily pads left hanging
//!   where a pond was, after it has been let out.
//!
//! The pictures, through the real renderer:
//!
//! ```text
//! PRIMITIVE_SCENARIO_SHOTS=<absolute dir> cargo test -p primitive_client --lib scenario::waterflow_tests -- --nocapture
//! ```

use super::*;
use primitive_shared::fluid;
use primitive_shared::types as t;
use primitive_shared::types::{BlockId, ChunkPos};

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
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

/// How many triangles of water this client draws inside `cell`: the blended
/// range of the cell's chunk, every triangle whose middle is in the cell. A
/// face on the cell's boundary belongs to the cell beside it as much as to
/// this one and is not counted.
fn water_drawn_in(s: &Scenario, cell: (i32, i32, i32)) -> usize {
    let pos = ChunkPos::from_world(cell.0, cell.2);
    let mesh = s.mesh(pos);
    let origin = [pos.x as f32 * 16.0, 0.0, pos.z as f32 * 16.0];
    let low = [cell.0 as f32, cell.1 as f32, cell.2 as f32];
    const E: f32 = 0.02;
    mesh.indices[mesh.sprite_end as usize..]
        .chunks(3)
        .filter(|tri| {
            let mut middle = [0.0f32; 3];
            for &i in tri.iter() {
                let v = mesh.vertices[i as usize].position;
                for k in 0..3 {
                    middle[k] += (v[k] + origin[k]) / 3.0;
                }
            }
            (0..3).all(|k| middle[k] > low[k] + E && middle[k] < low[k] + 1.0 - E)
        })
        .count()
}

/// A block laid by the ordinary right click on the top of the cell under
/// `cell`, and waited for on the server.
fn lay_by_hand(s: &mut Scenario, block: BlockId, cell: (i32, i32, i32)) {
    s.select(block);
    s.look_at_face((cell.0, cell.1 - 1, cell.2), (0, 1, 0));
    s.frame();
    s.use_aimed();
    assert!(
        s.until(5.0, |s| s.server().block_at(cell.0, cell.1, cell.2) == Some(block)),
        "no {} was laid at {cell:?}: the server has {:?}, aimed {:?}",
        t::block_name(block),
        s.server().block_at(cell.0, cell.1, cell.2).map(|b| format!("{} ({b:#x})", t::block_name(b))),
        s.aimed()
    );
}

/// Every cell of a box of the server's world: what "nothing moved" is asked of.
fn the_box(s: &Scenario, from: (i32, i32, i32), to: (i32, i32, i32)) -> Vec<((i32, i32, i32), BlockId)> {
    let mut cells = Vec::new();
    for x in from.0..=to.0 {
        for y in from.1..=to.1 {
            for z in from.2..=to.2 {
                cells.push(((x, y, z), s.server().block_at(x, y, z).expect("the box's chunks are loaded")));
            }
        }
    }
    cells
}

/// The size of the basin of `a_pool_against_a_wall_laid_by_hand_never_fills_the_corners_across_its_joints`.
const BASIN: i32 = 6;
/// The wall runs across the basin's diagonal, where `x + z` is this.
const WALL: i32 = 3;

#[test]
fn a_pool_against_a_wall_laid_by_hand_never_fills_the_corners_across_its_joints() {
    // A stone basin dug a cell deep into the field, BASIN cells square. The
    // player lays a wall of planks two high across its diagonal -- a run of
    // whole blocks each touching the next only at an edge, so every step of
    // it is an L with a corner diagonally across its joint from the pool --
    // and the near side is filled. Thirty seconds later not one corner
    // behind the wall holds an eighth, on the server or on the screen, and
    // the pool has stood still the whole time.
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z0) = FIELD;
    let g = GROUND;
    let in_basin = |x: i32, z: i32| (0..BASIN).contains(&(x - x0)) && (0..BASIN).contains(&(z - z0));
    let side = |x: i32, z: i32| (x - x0) + (z - z0);
    // On the field beside it first, so the ground is loaded to build in.
    s.stand_at(feet_on(x0 + 5, z0 + BASIN + 2));
    // Stone round it and under it; the basin itself open to the sky.
    s.fill((x0 - 1, g - 2, z0 - 1), (x0 + BASIN, g, z0 + BASIN), t::BLOCK_STONE);
    s.fill((x0 - 1, g + 1, z0 - 1), (x0 + BASIN, g + 3, z0 + BASIN), t::BLOCK_AIR);
    s.fill((x0, g, z0), (x0 + BASIN - 1, g, z0 + BASIN - 1), t::BLOCK_AIR);
    // Standing in the pool's far corner, on the basin's floor, within reach
    // of the whole wall (`combat::BLOCK_REACH`) and with nothing laid
    // between the eye and any cell of it.
    s.stand_at((f64::from(x0) + 0.5, f64::from(g), f64::from(z0) + 0.5));
    s.give(t::BLOCK_PLANKS, 64);
    let wall: Vec<(i32, i32)> = (0..BASIN).flat_map(|dx| (0..BASIN).map(move |dz| (x0 + dx, z0 + dz))).filter(|&(x, z)| side(x, z) == WALL).collect();
    for &(x, z) in &wall {
        lay_by_hand(&mut s, t::BLOCK_PLANKS, (x, g, z));
    }
    // ...and a second course on it, so the pool cannot go over the top:
    // what is under test is the joint, not the wall's height.
    s.build(&wall.iter().map(|&(x, z)| ((x, g + 1, z), t::BLOCK_PLANKS)).collect::<Vec<_>>());
    // Out of the corners to watch them, to the far end of the dry side.
    s.stand_at((f64::from(x0) + 4.5, f64::from(g), f64::from(z0) + 4.5));
    // The near side filled -- full, all but the cells against the wall,
    // which the pool runs into along every joint of it.
    let near: Vec<(i32, i32)> = (0..BASIN).flat_map(|dx| (0..BASIN).map(move |dz| (x0 + dx, z0 + dz))).filter(|&(x, z)| side(x, z) < WALL).collect();
    for &(x, z) in &near {
        if side(x, z) < WALL - 1 {
            s.server().place_block(x, g, z, t::BLOCK_WATER);
        }
    }
    // The corners: every dry cell diagonally across a joint from a pool cell.
    let corners: Vec<(i32, i32, i32)> = (0..BASIN)
        .flat_map(|dx| (0..BASIN).map(move |dz| (x0 + dx, z0 + dz)))
        .filter(|&(x, z)| side(x, z) == WALL + 1 && in_basin(x - 1, z - 1))
        .map(|(x, z)| (x, g, z))
        .collect();
    assert!(!corners.is_empty());

    // Settled first: the cells against the wall filled from the pool.
    let settled = s.until(30.0, |s| near.iter().all(|&(x, z)| s.server().block_at(x, g, z).is_some_and(t::is_liquid)));
    assert!(settled, "the pool never reached the wall");
    s.seconds(10.0);
    let still = the_box(&s, (x0, g, z0), (x0 + BASIN - 1, g + 1, z0 + BASIN - 1));
    let heard_before = s.heard.len();
    // **Thirty seconds of the server's time**, watched.
    let mut wet_corner = None;
    for _ in 0..30 {
        s.seconds(1.0);
        wet_corner = wet_corner.or_else(|| {
            corners.iter().copied().find(|&(x, y, z)| {
                s.server().block_at(x, y, z).is_some_and(|b| fluid::depth(b) > 0) || s.block((x, y, z)).is_some_and(|b| fluid::depth(b) > 0)
            })
        });
    }
    let middle = DVec3::new(f64::from(x0) + 2.0, f64::from(g) + 0.8, f64::from(z0) + 2.0);
    shot_from(&mut s, middle + DVec3::new(4.5, 3.4, 4.5), middle, "waterflow/wall_from_the_dry_side");
    shot_from(&mut s, middle + DVec3::new(-3.2, 2.6, -3.2), middle + DVec3::new(1.0, 0.0, 1.0), "waterflow/wall_from_the_pool");
    let joint = DVec3::new(f64::from(x0) + 2.0, f64::from(g) + 0.5, f64::from(z0) + 2.0);
    shot_from(&mut s, joint + DVec3::new(0.9, 1.6, 0.9), joint, "waterflow/a_corner_from_above");

    assert_eq!(wet_corner, None, "water got across a joint of the wall into the corner behind it");
    for &(x, y, z) in &corners {
        let drawn = water_drawn_in(&s, (x, y, z));
        assert_eq!(drawn, 0, "the corner {:?} is dry and {drawn} triangles of water are drawn in it", (x, y, z));
    }
    let later = the_box(&s, (x0, g, z0), (x0 + BASIN - 1, g + 1, z0 + BASIN - 1));
    let moved: Vec<_> = still.iter().zip(&later).filter(|(a, b)| a != b).map(|(a, b)| (a.0, t::block_name(a.1), t::block_name(b.1))).collect();
    assert!(moved.is_empty(), "the pool against the wall moved on its own: {moved:?}");
    let told = s.heard[heard_before..]
        .iter()
        .filter(|m| matches!(m, ServerMessage::BlockUpdate(_) | ServerMessage::BlockUpdates(_)))
        .count();
    assert_eq!(told, 0, "the server told the client of {told} changes to a pool at rest");

    // **And a swamp's film in a corner**: an eighth of water of its own in
    // the corner across a joint from the pool, the uneven shallow water a
    // swamp lays beside a wall. The drawing kept it to its own height at the
    // joint (`mesh::walled_off_diagonally`); it used to climb to the pool's.
    let (cx, cz) = (x0 + 2, z0 + 2);
    s.server().place_block(cx, g, cz, fluid::with_depth(1));
    assert!(s.until(5.0, |s| s.block((cx, g, cz)).is_some_and(t::is_liquid)), "the client was never told about the film");
    s.frames(10);
    let joint = DVec3::new(f64::from(cx), f64::from(g) + 0.4, f64::from(cz));
    shot_from(&mut s, joint + DVec3::new(0.9, 1.7, 0.9), joint, "waterflow/a_film_in_a_corner_from_above");
    shot_from(&mut s, joint + DVec3::new(1.8, 1.0, 2.2), joint, "waterflow/a_film_in_a_corner_at_eye_level");
    no_corrections(&s);
}

#[test]
fn a_pond_let_out_through_its_bank_leaves_no_lily_pad_in_the_air() {
    // A pond a cell deep in a stone basin, lily pads lying on it as a
    // swamp's pool has them, and a bank of earth at its east end with a
    // deep pit past it. The player digs the bank out by hand from the dry
    // side; the pond runs into the pit. When it has gone, no pad is left
    // where the water was, and each one is lying on the bed as a pad a
    // player can pick up.
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z0) = FIELD;
    let g = GROUND;
    // On the rim of the pit to come, so the ground is loaded to build in.
    s.stand_at(feet_on(x0 + 6, z0 + 2));
    // The basin: five long and three across, a pit three deep past its end.
    s.fill((x0 - 1, g - 4, z0 - 2), (x0 + 9, g, z0 + 2), t::BLOCK_STONE);
    s.fill((x0 - 1, g + 1, z0 - 2), (x0 + 9, g + 3, z0 + 2), t::BLOCK_AIR);
    s.fill((x0, g, z0 - 1), (x0 + 4, g, z0 + 1), t::BLOCK_AIR);
    s.fill((x0 + 6, g - 3, z0 - 1), (x0 + 8, g, z0 + 1), t::BLOCK_AIR);
    let bank = (x0 + 5, g, z0);
    s.build(&[(bank, t::BLOCK_DIRT)]);
    for x in x0..=x0 + 4 {
        for dz in -1..=1 {
            s.server().place_block(x, g, z0 + dz, t::BLOCK_WATER);
        }
    }
    let pads = [(x0, g + 1, z0 - 1), (x0 + 1, g + 1, z0 + 1), (x0 + 2, g + 1, z0), (x0 + 3, g + 1, z0 - 1), (x0 + 4, g + 1, z0 + 1)];
    s.build(&pads.map(|cell| (cell, t::BLOCK_LILY_PAD)));
    s.seconds(1.0);
    let middle = DVec3::new(f64::from(x0) + 2.5, f64::from(g) + 1.0, f64::from(z0) + 0.5);
    shot_from(&mut s, middle + DVec3::new(-3.0, 3.0, -3.5), middle, "waterflow/pads_on_the_pond");
    for &(x, y, z) in &pads {
        assert_eq!(s.server().block_at(x, y, z), Some(t::BLOCK_LILY_PAD), "a pad on the full pond did not stay on it");
    }

    // **The bank dug out by hand**, from the dry side, until the water has
    // it.
    let empty = (0..crate::logic::inventory::HOTBAR_SLOTS).find(|&slot| s.inventory.block_in(slot).is_none()).expect("an empty square");
    s.input.hotbar_slot = empty;
    s.send(ClientMessage::SelectSlot { slot: empty as u8 });
    s.frames(3);
    // Its face over the pit: a bite out of the side, which the pond takes
    // the rest of (`water::wash_out`). A bite off the top is a heap, and
    // still water leaves a heap where it is.
    s.look_at_face(bank, (1, 0, 0));
    s.frame();
    assert_eq!(s.aimed().map(|(at, _)| at), Some(bank), "the bank cannot be aimed at from where the player stands");
    s.input.breaking = true;
    let opened = s.until(15.0, |s| s.server().block_at(bank.0, bank.1, bank.2) != Some(t::BLOCK_DIRT));
    s.input.breaking = false;
    assert!(opened, "the bank never gave: {:?}", s.server().block_at(bank.0, bank.1, bank.2).map(t::block_name));

    // Until the pond has gone: every cell of it dry or a film, for good.
    let gone = s.until(90.0, |s| {
        (x0..=x0 + 4).all(|x| (-1..=1).all(|dz| s.server().block_at(x, g, z0 + dz).is_some_and(|b| fluid::depth(b) <= 2)))
    });
    assert!(gone, "the pond never ran out through the cut bank");
    s.seconds(3.0);
    shot_from(&mut s, middle + DVec3::new(-3.0, 3.0, -3.5), middle, "waterflow/pads_after_the_pond_ran_out");
    shot_from(&mut s, middle + DVec3::new(0.0, 1.2, -2.6), middle, "waterflow/pads_on_the_bed_close");

    // **No pad in the air**, on the server or on the screen: wherever a pad
    // is, the cell under it is a full cell of water.
    for x in x0 - 1..=x0 + 9 {
        for z in z0 - 2..=z0 + 2 {
            for y in g - 3..=g + 2 {
                let on_server = s.server().block_at(x, y, z) == Some(t::BLOCK_LILY_PAD);
                let on_screen = s.block((x, y, z)) == Some(t::BLOCK_LILY_PAD);
                if on_server || on_screen {
                    let under = s.server().block_at(x, y - 1, z);
                    assert_eq!(
                        under,
                        Some(t::BLOCK_WATER),
                        "a lily pad at {:?} (server {on_server}, screen {on_screen}) lies over {:?}",
                        (x, y, z),
                        under.map(t::block_name)
                    );
                }
            }
        }
    }
    // **And they are gone, as a hand would have left them**: a pad gives
    // nothing when it is broken (its row has no drop, and it is not a thing
    // anybody carries), so a pad the water let go of leaves nothing either --
    // no pad on the bed, and no pad on the ground to be picked up.
    assert_eq!(t::block_drop(t::BLOCK_LILY_PAD), None, "a lily pad gives something when it is broken: this scenario's decision is out of date");
    for &(x, y, z) in &pads {
        assert_eq!(s.server().block_at(x, y, z), Some(t::BLOCK_AIR), "the pad at {:?} is still there", (x, y, z));
        assert_eq!(s.block((x, y, z)), Some(t::BLOCK_AIR), "the screen still has the pad at {:?}", (x, y, z));
        assert_ne!(s.server().block_at(x, y - 1, z), Some(t::BLOCK_LILY_PAD), "the pad at {:?} was laid on the bed", (x, y, z));
    }
    let lying = s.entities.values().any(|e| matches!(e.kind, primitive_shared::protocol::EntityKind::Item { block, .. } if block == t::BLOCK_LILY_PAD));
    assert!(!lying, "a lily pad the water let go of lies on the ground as a thing to carry");    no_corrections(&s);
}
