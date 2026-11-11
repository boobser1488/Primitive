#[test]
fn a_wild_hives_comb_is_collided_against_the_very_wall_its_bits_name() {
    // **"Улей не прикреплён к дереву."** `types::hive_side` is the wall
    // the comb is stuck to -- the trunk is on the other side of it -- and
    // these four arms were turned by two quarters, so a hive whose bits
    // said "north" filled the +z half and left seven sixteenths of air
    // between itself and the bark. The property, in the language of the
    // cell: the box reaches the named wall and stops short of the
    // opposite one.
    use crate::types::{hive_against, Facing};
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let hive = hive_against(crate::bees::hive_holding(crate::bees::HIVE_FULL), facing);
        let mut boxes = Vec::new();
        for_each_block_box(hive, 0, 0, 0, |_, _, _| crate::types::BLOCK_AIR, |a, b| boxes.push((a, b)));
        assert_eq!(boxes.len(), 1, "a hive is one box of comb");
        let (min, max) = boxes[0];
        let (dx, dz) = facing.step();
        let axis = if dx != 0 { 0 } else { 2 };
        let step = if dx != 0 { dx } else { dz };
        // Toward the wall the facing names, the comb is flush with the
        // cell; away from it, it stops half way.
        let (near, far) = if step > 0 { (max[axis], min[axis]) } else { (min[axis], max[axis]) };
        let wall = if step > 0 { 1.0 } else { 0.0 };
        assert!((near - wall).abs() < 1e-6, "a {facing:?} hive does not touch its wall: {min:?}..{max:?}");
        assert!(
            (far - wall).abs() > 0.4,
            "a {facing:?} hive fills its whole cell instead of the half against the trunk: {min:?}..{max:?}"
        );
    }
}

#[test]
fn a_window_lattice_is_a_thin_panel_across_the_middle_of_its_cell_and_is_collided_where_it_is() {
    use crate::types::{lattice_box, placed, BLOCK_WINDOW_LATTICE};
    for yaw in [0.0f32, 1.6, 3.1, -1.6] {
        let lattice = placed(BLOCK_WINDOW_LATTICE, yaw, (0, 1, 0));
        let (min, max) = lattice_box(lattice);
        let thin: Vec<usize> = (0..3).filter(|&a| max[a] - min[a] < 0.2).collect();
        assert_eq!(thin.len(), 1, "a lattice at yaw {yaw} is not a panel: {min:?}..{max:?}");
        let a = thin[0];
        assert!((min[a] + max[a] - 1.0).abs() < 1e-6, "a lattice at yaw {yaw} is not across the middle of its cell");
        let mut collided = Vec::new();
        for_each_block_box(lattice, 0, 0, 0, |_, _, _| crate::types::BLOCK_AIR, |a, b| collided.push((a, b)));
        assert_eq!(collided, vec![(min, max)]);
        assert_eq!(block_box_for_aim(lattice, 0, 0, 0, false), Some((min, max)));
    }
}

#[test]
fn a_prop_set_against_a_wall_leans_on_that_wall_and_is_collided_and_aimed_where_it_stands() {
    use crate::types::{placed, prop_box, BLOCK_PROP};
    // The clicked face's normal points from the wall into the new cell.
    for (normal, wall_side) in [((1, 0, 0), 0usize), ((-1, 0, 0), 0), ((0, 0, 1), 2), ((0, 0, -1), 2)] {
        for yaw in [0.0f32, 1.0, 2.5, -2.0] {
            let prop = placed(BLOCK_PROP, yaw, normal);
            let (min, max) = prop_box(prop);
            // The wall is at -normal: the post touches that face of its cell.
            let touches = if normal.0 + normal.2 > 0 { min[wall_side] == 0.0 } else { max[wall_side] == 1.0 };
            assert!(touches, "a prop clicked onto a wall at {normal:?} (yaw {yaw}) stands at {min:?}..{max:?}");
            let mut collided = Vec::new();
            for_each_block_box(prop, 0, 0, 0, |_, _, _| crate::types::BLOCK_AIR, |a, b| collided.push((a, b)));
            assert_eq!(collided, vec![(min, max)], "collided where it stands");
            assert_eq!(block_box_for_aim(prop, 0, 0, 0, false), Some((min, max)), "aimed at where it stands");
        }
    }
    let floor = placed(BLOCK_PROP, 0.7, (0, 1, 0));
    let (min, max) = prop_box(floor);
    assert!(min[0] > 0.0 && max[0] < 1.0 && min[2] > 0.0 && max[2] < 1.0, "a prop on a floor stands in the middle");
}

use super::*;
use crate::types::{BLOCK_AIR, BLOCK_SNOW, BLOCK_STONE, BLOCK_WATER};

/// The block every one of these tests used before blocks had
/// shapes: a plain solid cube.
const CUBE: BlockId = BLOCK_STONE;

#[test]
fn a_block_at_the_players_feet_overlaps() {
    assert!(block_overlaps_player((0.5, 10.0, 0.5), 0, 10, 0, CUBE));
}

#[test]
fn a_block_at_head_height_overlaps() {
    // Feet at y=10 means the collider spans 10.0..11.8, so the cube
    // at y=11 is inside the player's chest/head.
    assert!(block_overlaps_player((0.5, 10.0, 0.5), 0, 11, 0, CUBE));
}

#[test]
fn the_block_being_stood_on_is_placeable() {
    // Feet exactly on top of the block at y=9 (which spans 9..10).
    assert!(
        !block_overlaps_player((0.5, 10.0, 0.5), 0, 9, 0, CUBE),
        "the floor must not count as inside the player"
    );
}

#[test]
fn a_block_just_above_the_head_is_placeable() {
    // Collider tops out at 11.8, so the cube spanning 12..13 is clear.
    assert!(!block_overlaps_player((0.5, 10.0, 0.5), 0, 12, 0, CUBE));
}

#[test]
fn a_block_flush_against_the_side_is_placeable() {
    // Standing at x=0.5 with half-width 0.3 spans 0.2..0.8, so the
    // cube spanning -1..0 only touches, never overlaps.
    assert!(!block_overlaps_player((0.5, 10.0, 0.5), -1, 10, 0, CUBE));
}

#[test]
fn a_block_the_player_is_clipping_into_overlaps() {
    // Standing at x=0.1: the collider spans -0.2..0.4 and does reach
    // into the cube at x=-1.
    assert!(block_overlaps_player((0.1, 10.0, 0.5), -1, 10, 0, CUBE));
}

#[test]
fn negative_coordinates_behave_the_same() {
    assert!(block_overlaps_player((-7.5, 3.0, -2.5), -8, 3, -3, CUBE));
    assert!(!block_overlaps_player((-7.5, 3.0, -2.5), -8, 1, -3, CUBE));
}

#[test]
fn a_block_at_your_feet_is_inside_you_whatever_it_is_made_of() {
    // Laying material in the cell your feet are in used to be the
    // commonest placement in the game, and it worked because a
    // layer was shorter than a step. Nothing is any more, so the
    // cell your feet are in is refused for everything alike --
    // which is the rule the hitbox always had for whole blocks.
    let feet = (0.5, 10.0, 0.5);
    for id in [CUBE, BLOCK_SNOW, crate::types::BLOCK_SAND] {
        assert!(
            block_overlaps_player(feet, 0, 10, 0, id),
            "{} could be built into a player",
            crate::types::block_name(id)
        );
    }
}

/// A rack is walked past, not walked round.
///
/// **Its height was right and its footprint was the whole cell.**
/// The uprights do run floor to ceiling -- that argument is in
/// `blocks.rs` and is not the one that was wrong -- but the frame
/// is two and a half sixteenths deep, and collision was sixteen.
/// A tanner could not step past their own rack: a square of poles
/// they could see straight through stopped them like stone.
///
/// The test is on the *gap*, not on the numbers: what a player
/// cares about is that there is room beside it in its own cell, and
/// that the room is on the side the frame is not.
#[test]
fn there_is_room_to_walk_past_a_drying_rack_in_its_own_cell() {
    use crate::types::{faced, Facing, BLOCK_DRYING_RACK};

    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let rack = faced(BLOCK_DRYING_RACK, facing);
        let (min, max) = block_box(rack, 0, 0, 0).expect("a rack is solid");

        // Full height, unchanged: this is the half that was right.
        assert!(
            (max[1] - min[1] - 1.0).abs() < 1e-6,
            "{facing:?}: the rack stopped being a full-height frame",
        );

        let across_x = max[0] - min[0];
        let across_z = max[2] - min[2];
        // One axis is the frame and the other is the way past it.
        let (thin, wide) = if across_x < across_z {
            (across_x, across_z)
        } else {
            (across_z, across_x)
        };
        assert!(
            (wide - 1.0).abs() < 1e-6,
            "{facing:?}: the frame stopped spanning its cell, {wide} across",
        );
        assert!(
            thin < 0.3,
            "{facing:?}: the frame is {thin} deep, which is not something to squeeze past",
        );
        // ...and the room left over is worth having.
        //
        // **It is not a doorway, and this assertion used to say it
        // was.** It asked that `1.0 - thin` clear 0.6, a player's
        // width, as though the free part of the cell were one
        // piece -- and it is not: the frame stands in the *middle*,
        // so the 0.84 left over is two strips of about 0.42 each
        // and nobody walks through a rack. That reading was wrong
        // about what the fix buys.
        //
        // What it buys is walking *along* one. A player hugging the
        // frame stands most of the way into its cell instead of
        // stopping at the cell wall, which is where a full-cell box
        // left them -- so the number that matters is the clearance
        // from each wall to the poles, on both sides, because a
        // rack is approached from both. See the client's
        // `a_row_of_drying_racks_can_be_walked_along_rather_than_only_faced`,
        // which is the same property with a player actually walking.
        let axis = if across_x < across_z { 0 } else { 2 };
        for (side, clear) in [("near", min[axis]), ("far", 1.0 - max[axis])] {
            assert!(
                clear > 0.35,
                "{facing:?}: only {clear} of the cell is free on the {side} side, \
                 which is not enough of it to be worth walking into",
            );
        }
    }
}

/// ...and the four rotations are four different doorways.
///
/// A box that ignored the facing would pass the test above four
/// times over and still be at right angles to the rack a player is
/// looking at, which is worse than no fix: the wall would be
/// somewhere the poles are not.
#[test]
fn turning_a_rack_turns_the_thing_you_walk_into() {
    use crate::types::{faced, Facing, BLOCK_DRYING_RACK};

    let north = block_box(faced(BLOCK_DRYING_RACK, Facing::North), 0, 0, 0).unwrap();
    let east = block_box(faced(BLOCK_DRYING_RACK, Facing::East), 0, 0, 0).unwrap();
    let thin_on_z = (north.1[2] - north.0[2]) < (north.1[0] - north.0[0]);
    let thin_on_x = (east.1[0] - east.0[0]) < (east.1[2] - east.0[2]);
    assert!(
        thin_on_z && thin_on_x,
        "a quarter turn did not move which axis the frame stands across",
    );
}

/// **Nothing is a floor that has no whole floor at the top of its cell.**
///
/// `types::has_full_top` is the one question everything that rests on
/// the block below asks -- a tuft, a torch, a drift of snow, a knife set
/// down, the snowfall -- and all of them are drawn from the floor of
/// their own cell, which is the top of the cell under them. A step
/// answered yes (collidable, eight layers by its row), and a drift of
/// snow landed on a roof of steps as a sheet at the height of the
/// ridge, hanging over every tread with nothing under it.
///
/// Asked of the boxes the collider stands on, standing alone: at the
/// top of the cell, every sixteenth of the square is under a box that
/// reaches it.
#[test]
fn nothing_is_a_floor_that_has_no_whole_floor_at_the_top_of_its_cell() {
    let mut wrong = Vec::new();
    for id in 0..=u16::MAX {
        let id = id as BlockId;
        if !crate::types::is_known_block(id) || !crate::types::has_full_top(id) {
            continue;
        }
        // Tree wood, left out on purpose: see `has_full_top`.
        if is_branch(id) || block_kind(id) == BLOCK_PALM_TRUNK {
            continue;
        }
        let mut boxes = Vec::new();
        for_each_block_box(id, 0, 0, 0, |_, _, _| BLOCK_AIR, |min, max| boxes.push((min, max)));
        let mut bare = 0;
        for i in 0..16 {
            for k in 0..16 {
                let (x, z) = ((i as f32 + 0.5) / 16.0, (k as f32 + 0.5) / 16.0);
                let held = boxes
                    .iter()
                    .any(|(min, max)| max[1] >= 1.0 - 1e-4 && (min[0]..=max[0]).contains(&x) && (min[2]..=max[2]).contains(&z));
                if !held {
                    bare += 1;
                }
            }
        }
        if bare > 0 {
            wrong.push(format!("{} ({id}): {bare} of 256 sixteenths of its top are air", crate::types::block_name(id)));
        }
    }
    assert!(wrong.is_empty(), "things stood on these hang over air:\n  {}", wrong.join("\n  "));
}

#[test]
fn a_player_can_stand_on_the_lower_half_of_a_step() {
    // The middle of a body over the tread with its front short of the
    // riser: the tread has to be deeper than half a body, which is how
    // a stair is stood on anywhere.
    const { assert!(STEP_TREAD > PLAYER_HALF_WIDTH) };
    use crate::types::{faced, Facing, BLOCK_PLANK_STAIRS};
    let boxes = step_boxes(faced(BLOCK_PLANK_STAIRS, Facing::North), |_, _, _| BLOCK_AIR);
    let [tread, riser] = [boxes.boxes[0], boxes.boxes[1]];
    assert!(tread.1[1] <= 0.5 && riser.0[1] >= 0.5);
    let depth = (0..3).filter(|&a| a != 1).map(|a| riser.0[a].max(1.0 - riser.1[a])).fold(0.0_f32, f32::max);
    assert!(depth > PLAYER_HALF_WIDTH, "a tread {depth} deep is shallower than half a body");
}

/// **"вторая ступень слишком маленькая"**: the two halves of a step are
/// one step twice -- the riser as deep as the tread in front of it and
/// as tall as it, for every kind, facing and shape. The upper half was
/// five sixteenths deep against the tread's eleven, a ledge a third the
/// size of the step under it.
#[test]
fn the_upper_half_of_a_step_is_as_big_a_step_as_the_lower() {
    use crate::types::{faced, Facing, BLOCK_PLANK_STAIRS};
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let boxes = step_boxes(faced(BLOCK_PLANK_STAIRS, facing), |_, _, _| BLOCK_AIR);
        let [tread, riser] = [boxes.boxes[0], boxes.boxes[1]];
        let rise = |b: ([f32; 3], [f32; 3])| b.1[1] - b.0[1];
        let run = |b: ([f32; 3], [f32; 3])| (b.1[0] - b.0[0]).min(b.1[2] - b.0[2]);
        // What of the tread shows in front of the riser.
        let open = run(tread) - run(riser);
        assert!((rise(tread) - rise(riser)).abs() < 1e-6, "{facing:?}: rises {} and {}", rise(tread), rise(riser));
        assert!((open - run(riser)).abs() < 1e-6, "{facing:?}: a tread {open} deep under a riser {} deep", run(riser));
    }
}

/// **Every riser in a flight meets the riser beside it face to face**,
/// along a straight flight and round both corners of an L, for every
/// facing and both ways of turning.
///
/// "у ступенек странная ... модель": the corner of two flights was a
/// straight step like its row, so at an outside corner its riser stood
/// out past the other flight by the depth of a tread, and at an inside
/// corner a riser-sized hole opened where the two flights should have
/// met. Asked of what is walked into, which
/// `a_step_is_drawn_exactly_where_it_is_walked_into` holds to what is
/// drawn: on every face two steps share, the risers touching it from one
/// side cover exactly what the risers touching it from the other do.
#[test]
fn the_risers_of_a_flight_meet_face_to_face_along_it_and_round_its_corners() {
    use crate::types::{faced, is_step, Facing, BLOCK_PLANK_STAIRS};
    use std::collections::HashMap;
    let facings = [Facing::North, Facing::East, Facing::South, Facing::West];
    // What of the risers of the step at `cell` touches its side `dir`,
    // as intervals across the face (the other horizontal axis).
    let touching = |world: &HashMap<(i32, i32), BlockId>, cell: (i32, i32), dir: (i32, i32)| {
        let near = |dx: i32, dy: i32, dz: i32| {
            if dy != 0 {
                return BLOCK_AIR;
            }
            world.get(&(cell.0 + dx, cell.1 + dz)).copied().unwrap_or(BLOCK_AIR)
        };
        let (axis, across) = if dir.0 != 0 { (0, 2) } else { (2, 0) };
        let plane = if dir.0 + dir.1 > 0 { 1.0 } else { 0.0 };
        let mut spans: Vec<(f32, f32)> = step_boxes(world[&cell], near)
            .iter()
            .filter(|(min, _)| min[1] >= 0.5)
            .filter(|(min, max)| if plane > 0.5 { max[axis] >= 1.0 } else { min[axis] <= 0.0 })
            .map(|(min, max)| (min[across], max[across]))
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Adjacent spans are one span.
        let mut merged: Vec<(f32, f32)> = Vec::new();
        for (lo, hi) in spans {
            match merged.last_mut() {
                Some(last) if lo <= last.1 + 1e-6 => last.1 = last.1.max(hi),
                _ => merged.push((lo, hi)),
            }
        }
        merged
    };
    for facing in facings {
        let (fx, fz) = facing.step();
        let (bx, bz) = (-fx, -fz);
        for turn in [1, 3] {
            let other = facings[((facing.quarters() + turn) % 4) as usize];
            let (ox, oz) = other.step();
            // A flight of `facing` running along its side, ending at the
            // corner (0, 0); and a flight of `other` leaving the corner
            // along `facing`'s back (outside: the other flight's risers
            // meet this one's at the back) or its front (inside).
            for (name, leave) in [("outside", (bx, bz)), ("inside", (fx, fz))] {
                let mut world = HashMap::new();
                // The first flight runs away from the corner toward the
                // side the second flight rises to at an outside corner,
                // and away from it at an inside one: the two flights'
                // high sides meet inside the L or outside it.
                let run = if name == "outside" { (-ox, -oz) } else { (ox, oz) };
                for k in 0..3 {
                    world.insert((run.0 * k, run.1 * k), faced(BLOCK_PLANK_STAIRS, facing));
                }
                for k in 1..4 {
                    world.insert((leave.0 * k, leave.1 * k), faced(BLOCK_PLANK_STAIRS, other));
                }
                for (&cell, &id) in &world {
                    assert!(is_step(id));
                    for dir in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let beside = (cell.0 + dir.0, cell.1 + dir.1);
                        if !world.contains_key(&beside) {
                            continue;
                        }
                        let here = touching(&world, cell, dir);
                        let there = touching(&world, beside, (-dir.0, -dir.1));
                        let close = here.len() == there.len()
                            && here.iter().zip(&there).all(|(a, b)| (a.0 - b.0).abs() < 1e-5 && (a.1 - b.1).abs() < 1e-5);
                        assert!(
                            close,
                            "{facing:?} turning to {other:?}, {name} corner: the risers at {cell:?} meet the ones at {beside:?} as {here:?} against {there:?}"
                        );
                    }
                }
            }
        }
    }
}

/// **A standing torch is walked into at its pole.** It used to be its whole
/// cell, a metre-wide invisible pillar round a stick.
#[test]
fn a_standing_torch_is_walked_into_at_its_pole_not_its_cell() {
    use crate::types::{BLOCK_STANDING_TORCH, BLOCK_STANDING_TORCH_LIT};
    for (kind, top) in [(BLOCK_STANDING_TORCH, 1.0), (BLOCK_STANDING_TORCH_LIT, 0.5)] {
        let mut boxes = Vec::new();
        for_each_block_box(kind, 0, 0, 0, |_, _, _| BLOCK_AIR, |min, max| boxes.push((min, max)));
        assert_eq!(boxes.len(), 1);
        let (min, max) = boxes[0];
        assert!(max[0] - min[0] < 0.4 && max[2] - min[2] < 0.4, "{kind}: the collider is wider than a pole");
        assert!((max[1] - top).abs() < 1e-6, "{kind}: the collider is {} tall", max[1]);
    }
}

/// **A step is aimed at the box round what is walked into**, for every
/// kind and facing: its tread spans the whole cell and its riser reaches
/// the ceiling, so the hull of the two is the cell. Were a step ever cut
/// shorter or narrower than its cell, the outline would stand round air
/// and a ray through the air would break the step -- this goes red first.
#[test]
fn a_step_is_aimed_at_the_hull_of_the_boxes_it_is_walked_into_by() {
    use crate::types::{
        faced, Facing, BLOCK_BRANCH_ROOF, BLOCK_COBBLESTONE_STAIRS, BLOCK_PLANK_STAIRS, BLOCK_THATCH_ROOF,
        BLOCK_TILE_ROOF,
    };
    for kind in [BLOCK_PLANK_STAIRS, BLOCK_COBBLESTONE_STAIRS, BLOCK_TILE_ROOF, BLOCK_THATCH_ROOF, BLOCK_BRANCH_ROOF] {
        for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
            let step = faced(kind, facing);
            let mut hull = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
            for_each_block_box(step, 3, 7, 5, |_, _, _| BLOCK_AIR, |min, max| {
                for a in 0..3 {
                    hull.0[a] = hull.0[a].min(min[a]);
                    hull.1[a] = hull.1[a].max(max[a]);
                }
            });
            let aim = block_box_for_aim(step, 3, 7, 5, false).expect("a step cannot be aimed at");
            assert_eq!(aim, hull, "{kind} {facing:?}: aimed at {aim:?}, walked into within {hull:?}");
        }
    }
}

/// **A step is walked up, from the side it was put down from.** Two
/// boxes, each rise no more than `PLAYER_STEP_HEIGHT`, and the high half
/// away from the placer -- or a flight built by walking up it faces the
/// wrong way and is a wall at every tread.
#[test]
fn a_step_rises_away_from_its_placer_in_half_cells_a_walker_rides() {
    use crate::types::{faced, Facing, BLOCK_THATCH_ROOF, BLOCK_TILE_ROOF};
    for kind in [BLOCK_TILE_ROOF, BLOCK_THATCH_ROOF] {
        for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
            let step = faced(kind, facing);
            let mut boxes = Vec::new();
            for_each_block_box(step, 3, 7, 5, |_, _, _| BLOCK_AIR, |min, max| boxes.push((min, max)));
            assert_eq!(boxes.len(), 2, "{facing:?}: a step is not a tread and a riser");
            let (tread, riser) = (boxes[0], boxes[1]);
            assert!((tread.1[1] - tread.0[1]) <= PLAYER_STEP_HEIGHT, "{facing:?}: the first rise is climbed, not walked");
            assert!((riser.1[1] - tread.1[1]) <= PLAYER_STEP_HEIGHT, "{facing:?}: the second rise is climbed, not walked");
            assert_eq!(riser.1[1], 8.0, "{facing:?}: a step is not a whole cell tall at its back");
            // The high half is on the far side of the cell's middle from
            // the placer, whose side `Facing::step` points at.
            let (sx, sz) = facing.step();
            let middle = ((riser.0[0] + riser.1[0]) * 0.5 - 3.5, (riser.0[2] + riser.1[2]) * 0.5 - 5.5);
            assert!(
                middle.0 * (sx as f32) + middle.1 * (sz as f32) < -0.2,
                "{facing:?}: the high half is at {middle:?}, toward the placer"
            );
        }
    }
}

/// **A shut door is across the back of its cell, an open one is along a
/// side, and the two share the hinge.** Every half, every facing: the
/// shut slab is at the face away from whoever hung it (`Facing::step`
/// points at the placer), open leaves the doorway clear a player's width
/// and more, and the two boxes overlap in exactly one corner column --
/// which is what makes it a door swinging and not a slab jumping round
/// the cell. What is aimed at is what is walked into.
#[test]
fn a_door_swings_about_one_corner_from_the_back_of_its_cell_to_a_side() {
    use crate::types::{door_swung, faced, Facing, BLOCK_DOOR, BLOCK_DOOR_TOP, DOOR_THICKNESS};
    // The doorway an open door leaves is wide enough for a body.
    const { assert!(1.0 - DOOR_THICKNESS > 2.0 * PLAYER_HALF_WIDTH + 0.1) };
    for kind in [BLOCK_DOOR, BLOCK_DOOR_TOP] {
        for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
            let shut = faced(kind, facing);
            let open = door_swung(shut);
            let (lo, hi) = block_box(shut, 0, 0, 0).expect("a shut door is solid");
            let (olo, ohi) = block_box(open, 0, 0, 0).expect("an open door is solid");
            for (a, b) in [(lo, hi), (olo, ohi)] {
                assert!((b[1] - a[1] - 1.0).abs() < 1e-6, "{facing:?}: a door half is not a whole cell tall");
                let thin = (b[0] - a[0]).min(b[2] - a[2]);
                assert!((thin - DOOR_THICKNESS).abs() < 1e-6, "{facing:?}: a door {thin} thick");
            }
            // The back: the middle of the slab is on the far side of the
            // middle of the cell from the placer.
            let (sx, sz) = facing.step();
            let middle = ((lo[0] + hi[0]) * 0.5 - 0.5, (lo[2] + hi[2]) * 0.5 - 0.5);
            assert!(
                middle.0 * (sx as f32) + middle.1 * (sz as f32) < -0.3,
                "{facing:?}: a shut door hangs at {middle:?}, not at the back of its cell"
            );
            // Open is a quarter round: the slab stands along the other axis.
            assert!((hi[0] - lo[0] > 0.5) != (ohi[0] - olo[0] > 0.5), "{facing:?}: opening did not turn the door");
            // ...about one corner the two share.
            let shared = |axis: usize| (hi[axis].min(ohi[axis]) - lo[axis].max(olo[axis])).max(0.0);
            assert!(
                (shared(0) - DOOR_THICKNESS).abs() < 1e-6 && (shared(2) - DOOR_THICKNESS).abs() < 1e-6,
                "{facing:?}: shut {lo:?}..{hi:?} and open {olo:?}..{ohi:?} do not share a hinge"
            );
            for door in [shut, open] {
                assert_eq!(block_target_box(door, 0, 0, 0), block_box(door, 0, 0, 0), "{facing:?}: a door is aimed at somewhere it is not");
            }
        }
    }
}

/// **A leaning palm is walked into at its bark, not across its cells.**
///
/// "у пальмы поломаны коллизия она не соответствует модели": every
/// piece collided as its whole cell while the trunk was drawn along a
/// line leaning out of them. What a piece holds now is its slices
/// (`palm::trunk_slices`), asked with the palm round it -- the generator's
/// own palms, every height and lean -- so a piece is never more than the
/// post it is drawn as, and somewhere a palm leans the boxes lean with it.
#[test]
fn a_leaning_palm_is_walked_into_at_its_bark_and_not_across_its_cells() {
    use crate::types::BLOCK_PALM_TRUNK;
    let mut out_of_the_cell = 0;
    for variant in 0u32..32 {
        for lean in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let cells = crate::worldgen::palm_cells(variant, lean);
            let at = |x: i32, y: i32, z: i32| cells.iter().find(|(c, _)| *c == (x, y, z)).map_or(BLOCK_AIR, |(_, id)| *id);
            for &((x, y, z), id) in &cells {
                if block_kind(id) != BLOCK_PALM_TRUNK {
                    continue;
                }
                let mut boxes = Vec::new();
                for_each_block_box(id, x, y, z, |dx, dy, dz| at(x + dx, y + dy, z + dz), |min, max| boxes.push((min, max)));
                assert!(!boxes.is_empty(), "palm {variant:#x} has a piece at {:?} with nothing to walk into", (x, y, z));
                // Ten sixteenths squared is 0.39 of the cell: the most bark
                // one cell of trunk can hold, however it leans.
                let volume: f32 = boxes.iter().map(|(min, max)| (0..3).map(|a| max[a] - min[a]).product::<f32>()).sum();
                assert!(volume <= 0.4, "palm {variant:#x} collides as {volume} of its cell at {:?}", (x, y, z));
                for (min, max) in &boxes {
                    let (cx, cz) = (x as f32, z as f32);
                    if min[0] < cx || max[0] > cx + 1.0 || min[2] < cz || max[2] > cz + 1.0 {
                        out_of_the_cell += 1;
                    }
                    assert!(min[1] >= y as f32 && max[1] <= y as f32 + 1.0, "a slice of palm left its cell's height");
                }
            }
        }
    }
    assert!(out_of_the_cell > 0, "no palm's boxes lean out of their cells, so they do not follow the drawn lean");
}

#[test]
fn a_twig_is_walked_into_at_its_wood_and_aimed_at_along_its_arm() {
    use crate::types::branch;
    // A twig two sixteenths across at the tip of a limb running along +x:
    // a bar from the bough it grows out of to its own knot.
    let near = |dx: i32, dy: i32, dz: i32| if (dx, dy, dz) == (-1, 0, 0) { branch(8) } else { BLOCK_AIR };
    let mut boxes = Vec::new();
    for_each_block_box(branch(2), 5, 10, 5, near, |min, max| boxes.push((min, max)));
    assert!(!boxes.is_empty(), "a twig is walked through");
    for (min, max) in &boxes {
        assert!(max[1] - min[1] <= 2.0 / 16.0 + 1e-6, "a limb's twig stood up as a post: {min:?}..{max:?}");
        assert!(max[2] - min[2] <= 2.0 / 16.0 + 1e-6, "a twig is wider than it is drawn: {min:?}..{max:?}");
    }
    // Aimed at all the way back to the face it joins, and never thinner
    // than a quarter of a cell.
    let (min, max) = block_box_for_aim_near(branch(2), 5, 10, 5, false, near).expect("a twig can be aimed at");
    assert!(min[0] <= 5.0 + 1e-6, "the arm back to the limb cannot be aimed at: {min:?}..{max:?}");
    assert!(max[1] - min[1] >= 0.25 - 1e-6 && max[2] - min[2] >= 0.25 - 1e-6, "a twig is a needle to aim at");
    // ...and a bough alone is its knot, not its cell.
    let (min, max) = block_box(branch(8), 5, 10, 5).expect("a bough stops a body");
    assert!(max[0] - min[0] < 1.0 && max[2] - min[2] < 1.0, "a bough is still its whole cell");
}

#[test]
fn nothing_you_can_walk_through_has_a_box_at_all() {
    for id in [BLOCK_AIR, BLOCK_WATER] {
        assert!(block_box(id, 0, 0, 0).is_none());
        assert!(!block_overlaps_player((0.5, 0.0, 0.5), 0, 0, 0, id));
    }
    let (min, max) = block_box(BLOCK_SNOW, 3, 4, 5).unwrap();
    assert_eq!(min, [3.0, 4.0, 5.0]);
    assert_eq!(max, [4.0, 5.0, 6.0], "snow is a whole block now");
}

#[test]
fn snow_on_a_lip_is_aimed_at_on_the_lip_where_it_is_drawn() {
    use crate::types::{BLOCK_AIR, BLOCK_GRASS, BLOCK_SNOW_COVER};
    for quarters in 1..crate::dig::SLICES {
        let lip = crate::dig::lowered(BLOCK_GRASS, quarters);
        let under = |_: i32, dy: i32, _: i32| if dy == -1 { lip } else { BLOCK_AIR };
        let (min, max) = block_box_for_aim_near(BLOCK_SNOW_COVER, 0, 11, 0, false, under).expect("snow is aimed at");
        let top = 10.0 + f32::from(quarters) / 4.0;
        assert_eq!(min[1], top, "the snow on {quarters} quarters is aimed at above the lip");
        assert!(max[1] > top && max[1] < 11.0, "the snow's box on {quarters} quarters is {min:?}..{max:?}");
    }
    let whole = |_: i32, _: i32, _: i32| BLOCK_GRASS;
    let (min, _) = block_box_for_aim_near(BLOCK_SNOW_COVER, 0, 11, 0, false, whole).unwrap();
    assert_eq!(min[1], 11.0, "snow on whole turf moved");
}

#[test]
fn what_you_aim_at_is_the_size_of_what_is_drawn() {
    use crate::types::{BLOCK_PEBBLE, BLOCK_TALL_GRASS};
    // A blade of grass with a metre cube around it is a selection
    // box around mostly nothing, and it lies about what a click
    // will hit.
    let (min, max) = block_target_box(BLOCK_TALL_GRASS, 0, 0, 0).unwrap();
    assert!(min[0] > 0.0 && max[0] < 1.0, "a tuft filled its whole cell");
    // As tall as this tuft is drawn, and no taller: a box that stops
    // short of the blade cannot be clicked at the top, and one that
    // runs past the cell would be clickable from the block above.
    let drawn = crate::plant_spot::spot([0, 0, 0], BLOCK_TALL_GRASS);
    assert_eq!(max[1], drawn.height, "a tuft is aimed at as tall as it is drawn");
    assert!(max[1] <= 1.0, "a tuft is aimed at above the cell it stands in");
    // A stone lying on the ground is thin, but not so thin that
    // only a ray exactly level with it can hit it.
    let (min, max) = block_target_box(BLOCK_PEBBLE, 0, 0, 0).unwrap();
    assert!(max[1] - min[1] > 0.0 && max[1] - min[1] < 0.2);
    // A block is aimed at exactly as high as it is walked on.
    assert_eq!(
        block_target_box(BLOCK_SNOW, 0, 0, 0).unwrap().1[1],
        block_box(BLOCK_SNOW, 0, 0, 0).unwrap().1[1]
    );
    // ...and a ray goes through what is not there.
    for id in [BLOCK_AIR, BLOCK_WATER] {
        assert!(block_target_box(id, 0, 0, 0).is_none());
    }
}

#[test]
fn a_ray_finds_a_box_it_starts_outside_and_misses_one_beside_it() {
    let hit = ray_hits_box([0.0, 0.5, 0.5], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [3.0, 1.0, 1.0], 10.0);
    assert_eq!(hit, Some(2.0));
    // Level with the box but pointing past it.
    assert_eq!(
        ray_hits_box([0.0, 0.5, 5.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [3.0, 1.0, 1.0], 10.0),
        None
    );
    // Parallel to a pair of planes and outside them: the division
    // this method exists to survive.
    assert_eq!(
        ray_hits_box([0.0, 9.0, 0.5], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [3.0, 1.0, 1.0], 10.0),
        None
    );
    // Out of reach.
    assert_eq!(
        ray_hits_box([0.0, 0.5, 0.5], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [3.0, 1.0, 1.0], 1.0),
        None
    );
}

#[test]
fn a_rack_is_aimed_at_where_the_frame_is() {
    // The box a ray stops at is the box the cracks are drawn on, and
    // both have to be the frame rather than the cell it stands in.
    use crate::types::{faced, Facing, BLOCK_DRYING_RACK};

    let north = block_target_box(faced(BLOCK_DRYING_RACK, Facing::North), 0, 10, 0)
        .expect("a rack can be aimed at");
    let east = block_target_box(faced(BLOCK_DRYING_RACK, Facing::East), 0, 10, 0)
        .expect("a rack can be aimed at");
    // Full height and full width, and as deep as the splayed feet of
    // its A-frames -- less than its width, so still turned the way it
    // faces. An outline that was a slab through the ridge cut the feet
    // off the frame it was drawn round.
    assert_eq!(north.0[1], 10.0);
    assert_eq!(north.1[1], 11.0);
    assert!(north.1[0] - north.0[0] > 0.9, "the frame lost its width");
    let deep = north.1[2] - north.0[2];
    assert!((11.0 / 16.0..0.9).contains(&deep), "the outline is {deep} deep, and the feet stand 11/16 apart");
    // ...and a quarter turn swaps the two.
    assert!(east.1[2] - east.0[2] > 0.9);
    assert!(east.1[0] - east.0[0] < 0.9);
    // Both stand inside their own cell.
    for corner in [north, east] {
        for axis in 0..3 {
            assert!(corner.0[axis] >= 0.0 && corner.1[axis] <= 11.0);
        }
    }
}

#[test]
fn what_can_be_stepped_over_is_a_short_and_deliberate_list() {
    // The step height existed because layers did: a drift of snow
    // half a block deep had to be walked over rather than into. Then
    // layers went, and for two versions there was nothing in the
    // world short enough to step onto at all.
    //
    // There is again, and it is three blocks: a campfire and the two
    // states of a body, all half a cell tall. That is the whole point
    // of their being half a cell -- you step over your own hearth
    // and over the body you died in rather than being walled in
    // by either -- so this test is the list, and anything that joins
    // it should have to say so here.
    //
    // The drying rack was the fourth until it stopped being a slab:
    // a frame of poles standing on end with a skin stretched in it
    // is a thing you walk *round*. See `mesh::rack_block`.
    let steppable: Vec<&str> = crate::types::ALL_BLOCK_IDS
        .iter()
        .filter(|&&(id, _)| {
            let height = crate::types::collision_height(id);
            height > 0.0 && height <= PLAYER_STEP_HEIGHT
        })
        .map(|&(_, name)| name)
        .collect();
    // ...and the carcasses, which are low heaps where an animal
    // fell: a thing you step over on the way to butchering it.
    // ...and the nest, full or empty, which is two eighths of twigs
    // on a branch: a player who climbed to it should be able to
    // stand beside it rather than be stopped by it.
    assert_eq!(
        steppable,
        [
            "backpack",
            "campfire",
            "campfire_lit",
            "carcass_hare",
            "carcass_deer",
            "carcass_boar",
            "carcass_wolf",
            "carcass_sheep",
            // ...a pat of dung, an eighth: walked over, and noticed
            // by the comfort of anybody near it rather than by the feet.
            "dung",
            // ...and the two later ones. A bear is half a cell of
            // dead animal and a bird is an eighth: both are things
            // you step over on the way to butchering them.
            "carcass_bear",
            "carcass_fowl",
            // ...and the savanna's three: a zebra is half a cell of
            // dead animal like the bear, an antelope a quarter.
            "carcass_zebra",
            "carcass_antelope",
            "carcass_lion",
            // ...and the horse's, half a cell like the zebra's.
            "carcass_horse",
            // ...and the woods' and the water's, on the same terms.
            "carcass_elk",
            "carcass_fox",
            "carcass_beaver",
            // ...and the newcomers': their bones and their three
            // carcasses, things on the ground to kneel at. (A squirrel's
            // cache and an ostrich's scrape are not here because they are
            // not stepped *onto* at all: they are the ground, walked over
            // -- `types::is_collidable`.)
            "bones_5",
            "carcass_ostrich",
            "carcass_python",
            "carcass_turtle",
            "nest_eggs",
            "nest",
            // ...and the three low pieces of furniture. A bed
            // and a stool are things you step over rather than walk
            // round; a table is waist high and is not on this list,
            // which is the difference between furnishing a room and
            // filling it with obstacles.
            "straw_bed",
            "bed",
            "stool",
            // ...and the chair, whose seat is the stool's height: the
            // back is drawn and aimed at, and a walker steps onto the
            // seat past it rather than stopping at a wall of air.
            "chair",
            // ...and a skeleton, which is the low heap a carcass
            // leaves when nobody came back for it -- both ids of it.
            "bones",
            "bones_2",
            "bones_3",
            "bones_4",
            // ...and a wall one course up, which is a quarter of a cell
            // of bricks, stones or cob: a kerb, walked over on the way to
            // laying the next course (`build`).
            "brick_courses",
            "dry_bricks",
            "dry_stone_wall",
            "cob_wall",
            // ...and the two low stages of a pit kiln, pots and fibre,
            // which sit in a hole a player may walk across rather than
            // fall into; the logs fill it to the rim. And the firepit,
            // lit and cold, which is a campfire's height for a
            // campfire's reason. See `pit`.
            "pit_kiln",
            "pit_kiln_fibre",
            // ...and a pile of one log -- the id with nothing in its count,
            // which is the first log laid. Its height is its logs'
            // (`pit::pile_log_boxes`): one log is a third of a cell and is
            // stepped over; four are two courses and are climbed.
            "log_pile",
            "firepit",
            "firepit_lit",
            // ...and the three roofing slabs, half a cell of tiles,
            // thatch or branches: a slab laid on a floor is a step up,
            // and a roof of them is walked along (`types::BLOCK_TILE_SLAB`).
            "tile_slab",
            "thatch_slab",
            "branch_slab",
            // The lean-to was here while its collider was a pallet of
            // leaves a body walked through the roof over; it is the hut
            // it is drawn as now (`lean_to::boxes`), and its mouth is
            // a cell of thatch and hollow, not a step.
            // ...and a dead player, in both of their states. The
            // body is stood on at half a cell, as the bag was, however
            // high its figure is outlined (`corpse::lie_collider`); the bones
            // two eighths, and a player must be able to step over
            // their own grave: a friend's body walled across a cave
            // mouth would be a door that could not be opened.
            "corpse",
            "remains",
            // ...and a mortar, a stone bowl six sixteenths high
            // (`geometry::model_top`): stepped onto like the stool, not
            // a wall a whole cell high round a bowl that is knee high.
            "mortar_bowl",
            "mortar_loaded",
            // ...and a spit, which stands in a campfire's own cell and is
            // the campfire's step and no higher: its pole lies seven
            // sixteenths up (`geometry::model_top`), its forked sticks
            // outside the ring and not solid (`mesh::spit_block`). A fire
            // with a spit over it walling a player in where the bare fire
            // is stepped over would be the hearth turned into a fence.
            "spit",
            "spit_loaded",
            // ...and a pit's cover, which has to be walked onto as if it
            // were the ground round it -- that is the trap (`pitfall`) --
            // and a salt pan, a tray on the shore stepped into to fill it.
            "pit_cover",
            "salt_pan",
            "salt_pan_brine",
            "salt_pan_salt",
        ]
    );
    const { assert!(PLAYER_STEP_HEIGHT < 1.0) }; // or it walks up walls
}

/// ...and what is *narrower* than its cell is a shorter list still.
///
/// The sibling of
/// `what_can_be_stepped_over_is_a_short_and_deliberate_list`, and
/// it exists for the same reason with the axes turned. "A solid
/// block is as wide as its cell" was true of everything until the
/// rack was drawn as a frame, and nothing in the code said so out
/// loud -- so the collider went on building its own box out of two
/// literal ones and a player was stopped by a metre of air.
///
/// One block today. A second is a decision, and this is where it
/// has to be written down.
#[test]
fn what_stands_narrower_than_its_cell_is_a_short_list() {
    let narrow: Vec<&str> = crate::types::ALL_BLOCK_IDS
        .iter()
        .filter(|&&(id, _)| crate::types::collision_depth(id).is_some())
        .map(|&(_, name)| name)
        .collect();
    // ...and the door's two halves, a slab of boards across one side of
    // the cell: the second decision, written down. See `types::BLOCK_DOOR`.
    // ...and the hide frame, a skin laced into a standing frame of poles
    // (`types::BLOCK_HIDE_FRAME`), a sixteenth and a half deep each side
    // of the middle of its cell.
    assert_eq!(narrow, ["drying_rack", "door", "door_top", "hide_frame"]);

    // ...and nothing else *can* disagree with its model, because
    // nothing else is drawn as anything but a cube of its own
    // height. A tuft of grass and a pebble are `Shape::Cross` and
    // `Shape::Flat`, which `is_collidable` refuses outright: they
    // are aimed at (see `block_target_box`) and never walked into.
    for &(id, name) in crate::types::ALL_BLOCK_IDS {
        if crate::types::is_cross(id) || crate::types::is_flat(id) {
            assert!(
                block_box(id, 0, 0, 0).is_none(),
                "{name} is drawn as something other than a cube and still collides",
            );
        }
    }
}

/// Someone standing four blocks north of the origin, feet on the
/// ground at y = 10.
fn target() -> (f64, f64, f64) {
    (0.0, 10.0, 4.0)
}

#[test]
fn a_ray_down_the_middle_hits_at_the_near_face() {
    // Eye height on both sides, so the ray is level and enters the
    // collider at its near wall: four blocks less the half width.
    let eye = (0.0, 10.0 + f64::from(EYE_HEIGHT), 0.0);
    let distance = ray_hits_player(eye, (0.0, 0.0, 1.0), target(), 10.0)
        .expect("a level shot at chest height missed");
    assert!(
        (distance - (4.0 - PLAYER_HALF_WIDTH)).abs() < 1e-4,
        "entered at {distance}"
    );
}

#[test]
fn a_ray_that_misses_misses() {
    let eye = (0.0, 10.0 + f64::from(EYE_HEIGHT), 0.0);
    assert_eq!(ray_hits_player(eye, (1.0, 0.0, 0.0), target(), 10.0), None);
    assert_eq!(
        ray_hits_player(eye, (0.0, 0.0, -1.0), target(), 10.0),
        None,
        "a ray pointing the other way hit someone behind the player"
    );
    // Level with the feet but a metre to the side.
    assert_eq!(
        ray_hits_player((2.0, 10.9, 0.0), (0.0, 0.0, 1.0), target(), 10.0),
        None
    );
}

#[test]
fn range_is_where_the_ray_stops() {
    // (See `far_from_zero_a_shot_is_aimed_as_it_is_at_home` for the
    // same shot a long way out.)
    let eye = (0.0, 10.0 + f64::from(EYE_HEIGHT), 0.0);
    assert!(ray_hits_player(eye, (0.0, 0.0, 1.0), target(), 4.0).is_some());
    assert_eq!(ray_hits_player(eye, (0.0, 0.0, 1.0), target(), 2.0), None);
}

/// **The same shot, ten million blocks out.** The box used to be built
/// in world `f32`, which has no half-blocks there: a collider 0.6 wide
/// was a whole block or nothing, and a shot that grazed somebody's
/// shoulder at home missed them there, or hit the air beside them.
#[test]
fn far_from_zero_a_shot_is_aimed_as_it_is_at_home() {
    for far in [1_000_000.0, -10_000_000.0] {
        let shift = |(x, y, z): (f64, f64, f64)| (x + far, y, z - far);
        let eye = (0.0, 10.0 + f64::from(EYE_HEIGHT), 0.0);
        let home = ray_hits_player(eye, (0.0, 0.0, 1.0), target(), 10.0);
        assert_eq!(ray_hits_player(shift(eye), (0.0, 0.0, 1.0), shift(target()), 10.0), home);
        // A hair past the shoulder is a miss out there as it is here.
        let past = (f64::from(PLAYER_HALF_WIDTH) + 0.01, 10.9, 0.0);
        assert_eq!(ray_hits_player(shift(past), (0.0, 0.0, 1.0), shift(target()), 10.0), None);
        let inside = (f64::from(PLAYER_HALF_WIDTH) - 0.01, 10.9, 0.0);
        assert!(ray_hits_player(shift(inside), (0.0, 0.0, 1.0), shift(target()), 10.0).is_some());
        // ...and a block is refused beside a player by the same margin.
        let feet = (0.29 + far, 10.0, 0.5 - far);
        assert!(block_overlaps_player(feet, -1 + far as i32, 10, -far as i32, CUBE));
        let feet = (0.31 + far, 10.0, 0.5 - far);
        assert!(!block_overlaps_player(feet, -1 + far as i32, 10, -far as i32, CUBE));
    }
}

#[test]
fn aiming_over_a_head_or_under_a_foot_is_a_miss() {
    // The collider is 1.8 tall, so a shot from three blocks up at a
    // shallow angle passes over it.
    let above = (0.0, 14.0, 0.0);
    assert_eq!(ray_hits_player(above, (0.0, 0.0, 1.0), target(), 10.0), None);
    let below = (0.0, 9.0, 0.0);
    assert_eq!(ray_hits_player(below, (0.0, 0.0, 1.0), target(), 10.0), None);
}

#[test]
fn standing_inside_someone_counts_as_looking_at_them() {
    // Two players in the same cell: whatever way the ray goes, it
    // starts inside the box, and the distance is zero rather than
    // negative or nothing.
    let inside = (0.0, 11.0, 4.0);
    let distance = ray_hits_player(inside, (0.0, 0.0, 1.0), target(), 5.0)
        .expect("a ray starting inside the box missed it");
    assert_eq!(distance, 0.0);
}

#[test]
fn a_ray_along_an_axis_it_is_flush_with_does_not_break_the_maths() {
    // The division by zero this exists to survive: exactly level
    // with a face, pointing along it.
    let flush = (f64::from(PLAYER_HALF_WIDTH), 10.0, 0.0);
    // Whatever the answer is, it must be an answer rather than a
    // panic or a NaN.
    if let Some(d) = ray_hits_player(flush, (0.0, 0.0, 1.0), target(), 10.0) {
        assert!(d.is_finite());
    }
}

#[test]
fn a_plant_is_aimed_at_where_it_is_drawn_and_nowhere_outside_its_cell() {
    // "то, во что целится игрок, совпадает с тем, что нарисовано": the
    // box the crosshair stops at holds every corner of the two planes
    // the mesher draws (`plant_spot`), stays inside the cell, and does
    // not take in the far side of a cell the plant has wandered away from.
    use crate::types::{BLOCK_BERRY_BUSH, BLOCK_FERN, BLOCK_FLOWER, BLOCK_TALL_GRASS};
    let mut missed_the_far_side = 0;
    let mut cells = 0;
    for x in -12..12 {
        for z in -12..12 {
            for plant in [BLOCK_TALL_GRASS, BLOCK_FLOWER, BLOCK_BERRY_BUSH, BLOCK_FERN] {
                let (min, max) = block_target_box(plant, x, 40, z).unwrap();
                let spot = crate::plant_spot::spot([x, 40, z], plant);
                for plane in spot.planes() {
                    for corner in plane {
                        let world = [x as f32 + corner[0], 40.0 + corner[1], z as f32 + corner[2]];
                        for axis in 0..3 {
                            assert!(
                                world[axis] >= min[axis] - 1e-4 && world[axis] <= max[axis] + 1e-4,
                                "{} at ({x}, {z}) is drawn at {world:?}, outside the box aimed at {min:?}..{max:?}",
                                crate::types::block_name(plant)
                            );
                        }
                    }
                }
                assert!(
                    min[0] >= x as f32 && max[0] <= x as f32 + 1.0 && min[2] >= z as f32 && max[2] <= z as f32 + 1.0,
                    "the box of a plant at ({x}, {z}) leaves its cell: {min:?}..{max:?}"
                );
                // A ray straight down through the corner of the cell
                // furthest from where the plant stands.
                let far = [
                    if spot.middle[0] < 0.5 { x as f32 + 0.97 } else { x as f32 + 0.03 },
                    41.5,
                    if spot.middle[1] < 0.5 { z as f32 + 0.97 } else { z as f32 + 0.03 },
                ];
                cells += 1;
                if ray_hits_box(far, [0.0, -1.0, 0.0], min, max, 3.0).is_none() {
                    missed_the_far_side += 1;
                }
            }
        }
    }
    assert!(
        missed_the_far_side * 10 > cells * 9,
        "a click in the empty corner away from a plant took it {} times in {cells}",
        cells - missed_the_far_side
    );
}

/// A world of turf with one cell under the origin replaced, asked by offset.
fn on(ground: BlockId) -> impl Fn(i32, i32, i32) -> BlockId {
    move |dx, dy, dz| {
        if dy == -1 && dx == 0 && dz == 0 {
            ground
        } else if dy < 0 {
            crate::types::BLOCK_GRASS
        } else {
            crate::types::BLOCK_AIR
        }
    }
}

#[test]
fn a_thing_that_stands_on_a_lip_or_a_slab_is_walked_into_and_aimed_at_on_its_real_top() {
    use crate::dig::lowered;
    use crate::types::{BLOCK_CHAIR, BLOCK_GRASS, BLOCK_TABLE, BLOCK_TILE_SLAB, BLOCK_BARREL};
    for thing in [BLOCK_TABLE, BLOCK_CHAIR, BLOCK_BARREL, crate::types::rack_cell(crate::types::Facing::North, false, false)] {
        for (ground, top) in [
            (BLOCK_GRASS, 1.0),
            (lowered(BLOCK_GRASS, 3), 0.75),
            (lowered(crate::types::BLOCK_SAND, 2), 0.5),
            (lowered(crate::types::BLOCK_DIRT, 1), 0.25),
            (BLOCK_TILE_SLAB, 0.5),
        ] {
            let drop = 1.0 - top;
            assert_eq!(standing_rest(thing, on(ground)), drop, "{} on {}", crate::types::block_name(thing), crate::types::block_name(ground));
            assert!(crate::types::can_grow_on(thing, ground), "{} refused on {}", crate::types::block_name(thing), crate::types::block_name(ground));
            let mut floor = f32::MAX;
            for_each_block_box(thing, 0, 0, 0, on(ground), |min, _| floor = floor.min(min[1]));
            assert!((floor - (top - 1.0)).abs() < 1e-6, "{} on {} is walked into from {floor}", crate::types::block_name(thing), crate::types::block_name(ground));
            let (aim, _) = block_box_for_aim_near(thing, 0, 0, 0, false, on(ground)).expect("not aimable");
            assert!((aim[1] - (top - 1.0)).abs() < 1e-6, "{} on {} is aimed at from {}", crate::types::block_name(thing), crate::types::block_name(ground), aim[1]);
        }
    }
}

#[test]
fn a_rack_stands_all_four_cells_at_the_drop_under_the_cell_it_was_put_down_in() {
    use crate::types::{rack_cells, Facing, BLOCK_GRASS};
    let lip = crate::dig::lowered(BLOCK_GRASS, 2);
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let cells = rack_cells((0, 1, 0), facing);
        let world = |x: i32, y: i32, z: i32| {
            if let Some(&(_, block)) = cells.iter().find(|&&(c, _)| c == (x, y, z)) {
                block
            } else if y == 0 {
                lip
            } else if y < 0 {
                BLOCK_GRASS
            } else {
                crate::types::BLOCK_AIR
            }
        };
        for &((x, y, z), block) in &cells {
            let rest = standing_rest(block, |dx, dy, dz| world(x + dx, y + dy, z + dz));
            assert_eq!(rest, 0.5, "the {facing:?} rack's cell at {:?} stands at another height", (x, y, z));
        }
    }
}

#[test]
fn a_bed_or_a_rack_is_put_down_only_where_its_columns_stand_at_one_height() {
    use crate::dig::lowered;
    use crate::types::BLOCK_GRASS;
    let ground = |lip: BlockId| move |x: i32, y: i32, _z: i32| if y == 0 && x == 0 { lip } else if y <= 0 { BLOCK_GRASS } else { crate::types::BLOCK_AIR };
    // Both columns on whole turf, both on the same lip: level.
    assert!(standing_level([(0, 1, 0), (1, 1, 0)], ground(BLOCK_GRASS)));
    let both = |x: i32, y: i32, _z: i32| if y == 0 && (x == 0 || x == 1) { lowered(BLOCK_GRASS, 2) } else if y <= 0 { BLOCK_GRASS } else { crate::types::BLOCK_AIR };
    assert!(standing_level([(0, 1, 0), (1, 1, 0)], both));
    // One on a lip and one on the turf, whatever the lip: not.
    for quarters in 1..=3 {
        assert!(!standing_level([(0, 1, 0), (1, 1, 0)], ground(lowered(BLOCK_GRASS, quarters))), "{quarters} quarters was called level");
    }
}
