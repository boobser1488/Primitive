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

/// The heights (world y) of every corner of the upward surface of water
/// drawn over `cell`, highest first: where the surface the eye sees there
/// is. Empty where none is drawn.
fn water_tops_in(s: &Scenario, cell: (i32, i32, i32)) -> Vec<f32> {
    let mut tops: Vec<f32> = surface_corners(s, &[cell]).into_values().flatten().collect();
    tops.sort_by(|a, b| b.total_cmp(a));
    tops.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    tops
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

/// One quarter off the top of `cell` with an empty hand: aimed at its top,
/// held until the server has the next bite, and let go.
fn dig_a_quarter_by_hand(s: &mut Scenario, cell: (i32, i32, i32)) {
    let was = s.server().block_at(cell.0, cell.1, cell.2);
    // At the top the bite has left, not the cell's: aimed at the cell's own
    // top, the line runs over a floor dug half way and on to the far wall.
    let top = was.map_or(1.0, primitive_shared::dig::left);
    s.look_at(DVec3::new(f64::from(cell.0) + 0.5, f64::from(cell.1) + f64::from(top) - 0.02, f64::from(cell.2) + 0.5));
    s.frame();
    assert_eq!(s.aimed().map(|(at, _)| at), Some(cell), "the top of {cell:?} cannot be aimed at from where the player stands");
    s.input.breaking = true;
    let took = s.until(15.0, |s| s.server().block_at(cell.0, cell.1, cell.2) != was);
    s.input.breaking = false;
    s.frames(3);
    assert!(took, "a quarter never came off {cell:?}: {:?}", was.map(t::block_name));
}

#[test]
fn a_trench_dug_from_a_pond_a_quarter_at_a_time_fills_to_its_last_half_dug_cell() {
    // **"Вода часто застревает и не дотекает"**, as the owner met it in
    // `world-3`: a trench of earth dug out of a pond's bank, a quarter at a
    // time with bare hands, the last cell taken only half way down. Its floor
    // is plainly under the pond's surface, and the water used to stop at its
    // edge for good -- while the screen drew the cell full of pond. It holds
    // the pond's water over its floor now (`held::floor`), the server and the
    // screen agree on how much, and the pond stands still once it has come in.
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z0) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0 + 4, z0 + 3));
    // A stone shelf with a pond three by three in it, and earth east of it
    // where the trench goes.
    s.fill((x0 - 1, g - 2, z0 - 2), (x0 + 7, g, z0 + 3), t::BLOCK_STONE);
    s.fill((x0 - 1, g + 1, z0 - 2), (x0 + 7, g + 3, z0 + 3), t::BLOCK_AIR);
    s.fill((x0, g, z0 - 1), (x0 + 2, g, z0 + 1), t::BLOCK_AIR);
    let trench: Vec<(i32, i32, i32)> = (x0 + 3..=x0 + 5).map(|x| (x, g, z0)).collect();
    s.build(&trench.iter().map(|&c| (c, t::BLOCK_DIRT)).collect::<Vec<_>>());
    for x in x0..=x0 + 2 {
        for dz in -1..=1 {
            s.server().place_block(x, g, z0 + dz, t::BLOCK_WATER);
        }
    }
    // On the shelf beside the trench, an empty hand.
    s.stand_at((f64::from(x0 + 4) + 0.5, f64::from(g + 1), f64::from(z0 + 2) + 0.5));
    let empty = (0..crate::logic::inventory::HOTBAR_SLOTS).find(|&slot| s.inventory.block_in(slot).is_none()).expect("an empty square");
    s.input.hotbar_slot = empty;
    s.send(ClientMessage::SelectSlot { slot: empty as u8 });
    s.seconds(2.0);

    // Dug the way a player digs it: the two cells next to the pond right
    // through, a quarter a swing, and the last one half way.
    for (i, &cell) in trench.iter().enumerate() {
        let quarters = if i + 1 == trench.len() { 2 } else { 4 };
        // On the bank beside the cell being dug, so its floor is in sight
        // over the rim however far down it has gone.
        s.stand_at((f64::from(cell.0) + 0.5, f64::from(g + 1), f64::from(z0 + 1) + 0.5));
        s.frames(5);
        for _ in 0..quarters {
            dig_a_quarter_by_hand(&mut s, cell);
        }
    }
    let last = *trench.last().unwrap();
    assert!(
        s.server().block_at(last.0, last.1, last.2).is_some_and(primitive_shared::dig::is_dug),
        "the last cell is not half dug: {:?}",
        s.server().block_at(last.0, last.1, last.2).map(t::block_name)
    );
    // The water's time to come in, then the pictures -- taken before any
    // assertion, so a build without floors that hold water shows what it
    // drew from the same camera.
    s.seconds(20.0);
    let end = DVec3::new(f64::from(last.0) + 0.5, f64::from(g) + 0.6, f64::from(last.2) + 0.5);
    shot_from(&mut s, end + DVec3::new(1.6, 1.5, 1.9), end + DVec3::new(-1.5, 0.0, 0.0), "waterflow/trench_end_half_dug");
    shot_from(&mut s, end + DVec3::new(0.2, 2.6, 0.4), end, "waterflow/trench_end_from_above");

    let held = s.server().held_water_at(last.0, last.1, last.2).unwrap_or(0);
    // Seventy-two eighths of pond over nine cells, two trench cells and a
    // half: the pond stands at about six, and so must the half-dug floor.
    assert!(held > 0, "the half-dug end of the trench holds {held} eighths of the pond: the water stopped at it");
    let pond = fluid::depth(s.server().block_at(x0 + 1, g, z0).unwrap_or(t::BLOCK_AIR));
    assert!(4 + held + 1 >= pond, "the water over the half-dug floor stands at {} eighths beside a pond at {pond}", 4 + held);
    // The screen holds what the server does, and draws water in the cell.
    assert!(s.until(5.0, |s| s.chunks.held_water(last.0, last.1, last.2) == held), "the client was never told what the floor holds");
    s.frames(10);
    assert!(water_drawn_in(&s, last) > 0, "the half-dug floor holds water and none is drawn in its cell");

    // **And it rests**: ten seconds more, and not one change told.
    let heard_before = s.heard.len();
    s.seconds(10.0);
    let told = s.heard[heard_before..]
        .iter()
        .filter(|m| matches!(m, ServerMessage::BlockUpdate(_) | ServerMessage::BlockUpdates(_) | ServerMessage::HeldWater { .. }))
        .count();
    assert_eq!(told, 0, "the pond and its trench at rest were told {told} changes");
    no_corrections(&s);
}

#[test]
fn water_let_onto_a_terrace_of_quarter_lips_lies_on_the_turf_and_not_a_cell_above_it() {
    // **The water over a lip hung in the air**: a lip a quarter high was a
    // wall to the flow, so water that ran onto one stood in the cell over it
    // -- on that cell's floor, three quarters of a block above the turf it
    // was running over, drawn as a slab of water floating over the meadow.
    // Water let into a walled well floored with quarter lips, and with a
    // strip of bare stone floor along one side of it, lies on the turf now,
    // in the lips' own cells (`held::floor`), level with the water over the
    // stone beside it -- which is the same water, a quarter deeper.
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z0) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0 + 2, z0 + 6));
    // The well: four across, a course of stone round it over the terrace,
    // so what is let in stays on it and an eye on the rim sees in.
    s.fill((x0 - 1, g - 2, z0 - 1), (x0 + 4, g + 2, z0 + 3), t::BLOCK_STONE);
    s.fill((x0 - 1, g + 3, z0 - 1), (x0 + 6, g + 6, z0 + 5), t::BLOCK_AIR);
    let lip = primitive_shared::dig::lowered(t::BLOCK_GRASS, 1);
    let terrace: Vec<(i32, i32, i32)> = (x0..=x0 + 2).flat_map(|x| (z0..=z0 + 2).map(move |z| (x, g + 1, z))).collect();
    let strip: Vec<(i32, i32, i32)> = (z0..=z0 + 2).map(|z| (x0 + 3, g + 1, z)).collect();
    s.build(&terrace.iter().map(|&c| (c, lip)).collect::<Vec<_>>());
    s.fill((x0 + 3, g + 1, z0), (x0 + 3, g + 1, z0 + 2), t::BLOCK_AIR);
    s.fill((x0, g + 2, z0), (x0 + 3, g + 2, z0 + 2), t::BLOCK_AIR);
    s.seconds(1.0);
    // Four cells of water let in along the middle row, a cell over the
    // terrace and the strip: thirty-two eighths.
    // Level over the lips' tops (two eighths up) and the stone strip, the
    // surface stands at about four: two eighths over each lip, four over
    // the stone.
    const LET_IN: u32 = 32;
    for dx in 0..=3 {
        s.server().place_block(x0 + dx, g + 2, z0 + 1, t::BLOCK_WATER);
    }
    // Until it has stood still for five seconds: what is looked at is the
    // water at rest, not a step of it on the way.
    let reading = |s: &Scenario| -> Vec<u8> {
        let mut cells: Vec<u8> = terrace.iter().map(|&(x, y, z)| s.server().held_water_at(x, y, z).unwrap_or(0)).collect();
        cells.extend(strip.iter().map(|&(x, y, z)| s.server().block_at(x, y, z).map_or(0, fluid::depth)));
        cells
    };
    let mut last = reading(&s);
    let mut still = 0.0;
    for _ in 0..90 {
        s.seconds(1.0);
        let now = reading(&s);
        still = if now == last { still + 1.0 } else { 0.0 };
        last = now;
        if still >= 5.0 {
            break;
        }
    }
    println!("[lips] at rest after waiting: {last:?} (nine lips, then the three stone cells)");
    assert!(still >= 5.0, "the water over the lips never came to rest: {last:?}");
    let middle = DVec3::new(f64::from(x0) + 2.0, f64::from(g) + 1.3, f64::from(z0) + 1.5);
    // At a standing eye's height on the rim, a step back from its edge.
    shot_from(&mut s, DVec3::new(f64::from(x0) + 5.5, f64::from(g + 3) + 1.62, f64::from(z0) + 4.5), middle, "waterflow/water_on_quarter_lips");
    shot_from(&mut s, middle + DVec3::new(0.3, 3.6, 0.6), middle, "waterflow/water_on_quarter_lips_from_above");
    // Low over the water, inside the well, along the lips toward the strip.
    let low = DVec3::new(f64::from(x0) + 0.3, f64::from(g) + 1.95, f64::from(z0) + 0.3);
    shot_from(&mut s, low, DVec3::new(f64::from(x0) + 3.0, f64::from(g) + 1.3, f64::from(z0) + 2.5), "waterflow/water_on_quarter_lips_low");

    let over: Vec<_> = terrace
        .iter()
        .map(|&(x, y, z)| ((x, y + 1, z), s.server().block_at(x, y + 1, z).map_or(0, fluid::depth)))
        .filter(|&(_, d)| d > 0)
        .collect();
    assert!(over.is_empty(), "water stands a cell over the lips, on that cell's floor: {over:?}");
    let in_lips: u32 = terrace.iter().map(|&(x, y, z)| u32::from(s.server().held_water_at(x, y, z).unwrap_or(0))).sum();
    let on_stone: u32 = strip.iter().map(|&(x, y, z)| u32::from(s.server().block_at(x, y, z).map_or(0, fluid::depth))).sum();
    println!("[lips] {in_lips} eighths over the lips, {on_stone} over the stone, {LET_IN} let in");
    assert_eq!(in_lips + on_stone, LET_IN, "water was made or lost: {in_lips} over the lips and {on_stone} over the stone");
    let stone_level = strip.iter().map(|&(x, y, z)| s.server().block_at(x, y, z).map_or(0, fluid::depth)).max().unwrap_or(0);
    let turf_top = g as f32 + 1.25;
    for &cell in &terrace {
        let held = s.server().held_water_at(cell.0, cell.1, cell.2).unwrap_or(0);
        assert_eq!(s.chunks.held_water(cell.0, cell.1, cell.2), held, "the client holds other water at {cell:?} than the server");
        assert!(held > 0 && 2 + held + 1 >= stone_level, "the lip at {cell:?} holds {held} eighths beside water {stone_level} deep on the stone");
        assert!(water_drawn_in(&s, (cell.0, cell.1 + 1, cell.2)) == 0, "water is drawn a cell over the lip at {cell:?}");
        // **Drawn where it is**: a surface at the lip's top and the water
        // over it, clear of the turf -- not at the cell's floor, not inside
        // the turf. Its corners are averaged with the water round them, so
        // within an eighth (0.11) of the cell's own level.
        let level = f32::from(2 + held);
        let expected = cell.1 as f32 + level / 8.0 * (1.0 - fluid::SURFACE_DROP);
        let tops = water_tops_in(&s, cell);
        println!("[lips] {cell:?} server {held} client {} surface corners {tops:?} expected {expected}", s.chunks.held_water(cell.0, cell.1, cell.2));
        assert!(!tops.is_empty(), "the lip at {cell:?} holds {held} eighths and no surface is drawn over it");
        for y in tops {
            assert!(
                (y - expected).abs() < 0.12 && y > turf_top + 0.05,
                "the water over the lip at {cell:?} is drawn at {y}: expected {expected}, the turf's top is {turf_top}"
            );
        }
    }
    // **One surface, not a staircase of flat cells**: wherever two cells of
    // the pool meet at a corner, they meet at one height. Drawn flat at its
    // own level, each lip met the next in a step, and between two cells of
    // water no wall is drawn -- the step was a slot down to the dry turf,
    // photographed as a dry stripe across the pool.
    let corners = surface_corners(&s, &terrace.iter().chain(&strip).copied().collect::<Vec<_>>());
    for (at, heights) in &corners {
        let (low, high) = heights.iter().fold((f32::MAX, f32::MIN), |(l, h), &y| (l.min(y), h.max(y)));
        assert!(high - low < 1e-3, "the pool's surface parts at the corner {at:?}: {heights:?}");
    }
    no_corrections(&s);
}

/// Every upward-facing corner of water drawn over `cells`, by the grid point
/// it stands on: the heights two cells meeting at a point give it.
fn surface_corners(s: &Scenario, cells: &[(i32, i32, i32)]) -> std::collections::HashMap<(i32, i32), Vec<f32>> {
    let mut corners: std::collections::HashMap<(i32, i32), Vec<f32>> = std::collections::HashMap::new();
    for &cell in cells {
        let pos = ChunkPos::from_world(cell.0, cell.2);
        let mesh = s.mesh(pos);
        let origin = [pos.x as f32 * 16.0, 0.0, pos.z as f32 * 16.0];
        for tri in mesh.indices[mesh.sprite_end as usize..].chunks(3) {
            let v: Vec<[f32; 3]> = tri
                .iter()
                .map(|&i| {
                    let p = mesh.vertices[i as usize].position;
                    [p[0] + origin[0], p[1], p[2] + origin[2]]
                })
                .collect();
            if !upward(&v) || !v.iter().all(|p| in_column(p, cell)) {
                continue;
            }
            for p in &v {
                let at = (p[0].round() as i32, p[2].round() as i32);
                if (p[0] - at.0 as f32).abs() < 1e-3 && (p[2] - at.1 as f32).abs() < 1e-3 {
                    let list = corners.entry(at).or_default();
                    if !list.iter().any(|&y| (y - p[1]).abs() < 1e-5) {
                        list.push(p[1]);
                    }
                }
            }
        }
    }
    corners
}

/// Is this triangle a piece of a surface -- facing up, or near it -- rather
/// than a wall?
fn upward(v: &[[f32; 3]]) -> bool {
    let (a, b) = ([v[1][0] - v[0][0], v[1][1] - v[0][1], v[1][2] - v[0][2]], [v[2][0] - v[0][0], v[2][1] - v[0][1], v[2][2] - v[0][2]]);
    let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    len > 1e-6 && n[1].abs() / len > 0.9
}

/// Is `p` over the column of `cell`, edges included, and within its height?
fn in_column(p: &[f32; 3], cell: (i32, i32, i32)) -> bool {
    const E: f32 = 1e-3;
    p[0] > cell.0 as f32 - E && p[0] < cell.0 as f32 + 1.0 + E && p[2] > cell.2 as f32 - E && p[2] < cell.2 as f32 + 1.0 + E && p[1] > cell.1 as f32 && p[1] <= cell.1 as f32 + 1.0
}
