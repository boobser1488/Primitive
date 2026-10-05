//! **A slope's lips, and what is put down on them or felled across them.**
//!
//! "сушилки, кровати и прочие 3D-модели нельзя нормально ставить на плавные
//! переходы", "ставить блоки на плавные переходы можно, но будет искажение
//! рендера и блок левитирует", and a tree that vanished from its stump and
//! was lying in the grass in the same tick. Each is played here the way a
//! player meets it: by hand, through the real client and server, and asked
//! of what the player sees and walks into.

use super::*;
use primitive_shared::dig::lowered;
use primitive_shared::types as t;

/// The lowest drawn corner, the collider's floor and the aim box's floor of
/// whatever stands in `cell`, read through the mesh, `for_each_block_box` and
/// `block_box_for_aim_near` with the scenario's world round it.
fn floors(s: &Scenario, cell: (i32, i32, i32)) -> (f32, f32, f32) {
    let (drawn, _) = s.drawn_bounds((cell.0, cell.1 - 1, cell.2), (cell.0, cell.1, cell.2)).expect("nothing drawn there");
    let block = s.block(cell).expect("not loaded");
    let near = |dx: i32, dy: i32, dz: i32| s.block((cell.0 + dx, cell.1 + dy, cell.2 + dz)).unwrap_or(t::BLOCK_AIR);
    let mut collided = f32::MAX;
    primitive_shared::geometry::for_each_block_box(block, cell.0, cell.1, cell.2, near, |min, _| {
        collided = collided.min(min[1]);
    });
    let (aimed, _) =
        primitive_shared::geometry::block_box_for_aim_near(block, cell.0, cell.1, cell.2, false, near).expect("cannot be aimed at");
    (drawn[1], collided, aimed[1])
}

/// A strip of lips across the field, `quarters` high, from `x0` to `x1`
/// (inclusive) and three either side of `z`.
/// Every vertex the mesh draws in the column of `cell`, from the floor of the
/// cell under it to two cells over it, in 1024ths of a block.
fn column_vertices(s: &Scenario, cell: (i32, i32, i32)) -> Vec<[i32; 3]> {
    let pos = ChunkPos::from_world(cell.0, cell.2);
    let mesh = s.mesh(pos);
    let origin = [pos.x as f32 * 16.0, 0.0, pos.z as f32 * 16.0];
    let mut out: Vec<[i32; 3]> = mesh
        .vertices
        .iter()
        .map(|v| [v.position[0] + origin[0], v.position[1], v.position[2] + origin[2]])
        .filter(|p| {
            p[0] > cell.0 as f32 + 1e-3
                && p[0] < cell.0 as f32 + 1.0 - 1e-3
                && p[2] > cell.2 as f32 + 1e-3
                && p[2] < cell.2 as f32 + 1.0 - 1e-3
                && p[1] >= (cell.1 - 1) as f32
                && p[1] <= (cell.1 + 3) as f32
        })
        .map(|p| p.map(|c| (c * 1024.0).round() as i32))
        .collect();
    out.sort();
    out
}

/// What is in `a` and not in `b`, as multisets.
fn only_in(a: &[[i32; 3]], b: &[[i32; 3]]) -> Vec<[i32; 3]> {
    let mut rest = b.to_vec();
    a.iter()
        .filter(|p| match rest.iter().position(|q| q == *p) {
            Some(i) => {
                rest.swap_remove(i);
                false
            }
            None => true,
        })
        .copied()
        .collect()
}

/// Looks at the middle of a lip's real top, `top` of a block over its floor,
/// and says it is the lip that is aimed at.
fn look_at_lip(s: &mut Scenario, lip: (i32, i32, i32), top: f64) {
    s.look_at(glam::DVec3::new(f64::from(lip.0) + 0.5, f64::from(lip.1) + top, f64::from(lip.2) + 0.5));
    assert_eq!(s.aimed().map(|(cell, _)| cell), Some(lip), "the lip at {lip:?} is not what is aimed at");
}

fn lip_strip(s: &Scenario, (x0, x1): (i32, i32), z: i32, quarters: u8) {
    for x in x0..=x1 {
        for dz in -3..=3 {
            s.server().place_block(x, GROUND, z + dz, lowered(t::BLOCK_GRASS, quarters));
        }
    }
}

#[test]
fn a_rack_and_a_bed_put_down_on_lips_stand_on_the_lips_drawn_walked_into_and_aimed_at_alike() {
    use crate::engine::mesh::MODELS_ON_THEIR_OWN_FLOOR;
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.server().console_command("/time noon");
    lip_strip(&s, (x0 + 1, x0 + 7), z, 2);
    s.stand_at(feet_on(x0, z));
    let lip_top = g as f32 + 0.5;

    // The rack, by hand onto the lip.
    s.give(t::BLOCK_DRYING_RACK, 1);
    s.select(t::BLOCK_DRYING_RACK);
    let rack = (x0 + 3, g + 1, z);
    look_at_lip(&mut s, (rack.0, g, rack.2), 0.5);
    s.use_aimed();
    assert!(
        s.until(3.0, |s| s.block(rack).is_some_and(primitive_shared::rack::is_rack)),
        "the rack never went down on the lip: {:?}",
        s.notice.as_ref().map(|n| &n.0)
    );
    // ...and the bed beside it.
    s.give(t::BLOCK_BED, 1);
    s.select(t::BLOCK_BED);
    let bed = (x0 + 2, g + 1, z - 2);
    look_at_lip(&mut s, (bed.0, g, bed.2), 0.5);
    s.use_aimed();
    assert!(
        s.until(3.0, |s| s.block(bed).is_some_and(t::is_bed)),
        "the bed never went down on the lip: {:?}",
        s.notice.as_ref().map(|n| &n.0)
    );
    s.look_at(glam::DVec3::new(f64::from(x0 + 4), f64::from(g) + 1.0, f64::from(z) - 0.5));
    s.frames(3);

    // The model is the same drawing a lip's drop lower, every vertex of it:
    // the ones the two meshes do not share are the model's, before and after.
    MODELS_ON_THEIR_OWN_FLOOR.with(|c| c.set(true));
    s.shot("slope/rack_and_bed_on_lips_before");
    let before: Vec<Vec<[i32; 3]>> = [rack, bed].iter().map(|&cell| column_vertices(&s, cell)).collect();
    MODELS_ON_THEIR_OWN_FLOOR.with(|c| c.set(false));
    s.shot("slope/rack_and_bed_on_lips_after");

    for ((what, cell), before) in [("rack", rack), ("bed", bed)].into_iter().zip(before) {
        let after = column_vertices(&s, cell);
        let (was, is) = (only_in(&before, &after), only_in(&after, &before));
        assert!(!was.is_empty(), "the {what} did not move");
        let mut lowered: Vec<[i32; 3]> = was.iter().map(|p| [p[0], p[1] - 512, p[2]]).collect();
        let mut is = is;
        lowered.sort();
        is.sort();
        assert_eq!(is, lowered, "the {what} is not its own drawing half a block lower");
        let (_, collided, aimed) = floors(&s, cell);
        assert!((collided - lip_top).abs() < 1e-4, "the {what} is walked into from {collided}, the lip's top is {lip_top}");
        assert!((aimed - lip_top).abs() < 1e-4, "the {what} is aimed at from {aimed}, the lip's top is {lip_top}");
    }
    // The rack's other cells and the bed's head stand at the same drop.
    for cell in [(rack.0, rack.1 + 1, rack.2), (bed.0, bed.1, bed.2)] {
        let block = s.block(cell).expect("not loaded");
        let near = |dx: i32, dy: i32, dz: i32| s.block((cell.0 + dx, cell.1 + dy, cell.2 + dz)).unwrap_or(t::BLOCK_AIR);
        assert_eq!(primitive_shared::geometry::standing_rest(block, near), 0.5, "{cell:?} stands at another height");
    }

    // A bed half on a lip and half on ground of another height is refused,
    // and the player is told why: a lip three quarters high in the turf and
    // beside the half-high strip, so whichever way the head goes it is on
    // ground of another height.
    let edge = (x0 + 1, g + 1, z + 4);
    s.server().place_block(edge.0, g, edge.2, lowered(t::BLOCK_GRASS, 3));
    assert!(s.until(2.0, |s| s.block((edge.0, g, edge.2)).is_some_and(primitive_shared::dig::is_dug)), "the lone lip never arrived");
    s.stand_at(feet_on(x0, z + 2));
    s.give(t::BLOCK_BED, 1);
    s.select(t::BLOCK_BED);
    look_at_lip(&mut s, (edge.0, g, edge.2), 0.75);
    s.use_aimed();
    s.seconds(0.5);
    let said = crate::settings::ClientSettings::default()
        .language
        .text(crate::ui::lang::Msg::Notice(primitive_shared::notice::Notice::BedUneven))
        .to_string();
    assert!(!s.block(edge).is_some_and(t::is_bed), "a bed went down with one half on a lip and one on the turf");
    assert_eq!(s.notice.as_ref().map(|n| n.0.clone()), Some(said), "the player was not told the ground is not level");
    no_corrections(&s);
}

#[test]
fn a_block_put_on_a_lip_packs_the_lip_whole_and_does_not_float_over_it() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.server().console_command("/time noon");
    lip_strip(&s, (x0 + 2, x0 + 4), z, 1);
    // The old way, for the picture: a planks written over a lip by the world,
    // which nothing packs.
    let floating = (x0 + 3, g + 1, z + 2);
    s.server().place_block(floating.0, floating.1, floating.2, t::BLOCK_PLANKS);
    s.stand_at(feet_on(x0, z));
    s.look_at(glam::DVec3::new(f64::from(x0 + 3), f64::from(g) + 0.8, f64::from(z) + 1.0));
    assert!(s.until(3.0, |s| s.block(floating) == Some(t::BLOCK_PLANKS)), "the picture's planks never arrived");
    s.shot("slope/planks_on_a_lip_before");

    s.give(t::BLOCK_PLANKS, 1);
    s.select(t::BLOCK_PLANKS);
    let lip = (x0 + 3, g, z);
    look_at_lip(&mut s, lip, 0.25);
    s.use_aimed();
    let on = (lip.0, lip.1 + 1, lip.2);
    assert!(
        s.until(3.0, |s| s.block(on) == Some(t::BLOCK_PLANKS)),
        "the planks never went down: {:?} over {:?}, notice {:?}",
        s.block(on),
        s.block(lip),
        s.notice.as_ref().map(|n| &n.0)
    );
    assert!(s.until(1.0, |s| s.block(lip) == Some(t::BLOCK_GRASS)), "the lip under the planks is {:?}", s.block(lip).map(t::block_name));
    s.look_at(glam::DVec3::new(f64::from(x0 + 3), f64::from(g) + 0.8, f64::from(z) + 1.0));
    s.frames(2);
    s.shot("slope/planks_on_a_lip_after");
    // Nothing under it but a whole top: no daylight between.
    assert!(t::has_full_top(s.block(lip).unwrap()), "the planks stands over a lowered top");
    no_corrections(&s);
}

#[test]
fn a_felled_tree_falls_whole_onto_its_slope_and_its_last_frame_is_the_logs_the_server_lays() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.server().console_command("/time noon");
    // A terrace edge east of the tree: three lips down to a field a block
    // lower, the shape `worldgen::lips` gives a hillside.
    for dz in -3..=3 {
        for (dx, quarters) in [(1, 3u8), (2, 2), (3, 1)] {
            s.server().place_block(x0 + dx, g, z + dz, lowered(t::BLOCK_GRASS, quarters));
        }
        for dx in 4..=9 {
            s.server().place_block(x0 + dx, g, z + dz, t::BLOCK_AIR);
            s.server().place_block(x0 + dx, g - 1, z + dz, t::BLOCK_GRASS);
        }
    }
    // Stones on the other three sides, so it can only go east.
    for (dx, dz) in [(-1, 0), (0, -1), (0, 1)] {
        s.server().place_block(x0 + dx, g + 1, z + dz, t::BLOCK_STONE);
    }
    // The tree: a cut at the foot and six logs over it, a crown on top.
    let stump = (x0, g + 1, z);
    for y in g + 2..=g + 7 {
        s.server().place_block(x0, y, z, t::BLOCK_LOG);
    }
    for (dx, dy, dz) in [(1, 6, 0), (-1, 6, 0), (0, 6, 1), (0, 6, -1), (1, 5, 1), (-1, 5, -1), (0, 7, 0)] {
        s.server().place_block(x0 + dx, g + 1 + dy, z + dz, t::BLOCK_LEAVES);
    }
    s.stand_at(feet_on(x0 + 4, z + 9));
    s.look_at(glam::DVec3::new(f64::from(x0) + 3.0, f64::from(g) + 2.5, f64::from(z) + 0.5));
    let top = (x0, g + 7, z);
    assert!(s.until(3.0, |s| s.block(top).is_some_and(primitive_shared::wood::is_log)), "the tree never arrived");
    s.shot("felling/standing");

    s.falls.keep_held(true);
    s.server().place_block(stump.0, stump.1, stump.2, t::BLOCK_AIR);
    s.server().fell(stump.0, stump.1, stump.2);
    assert!(s.until(1.0, |s| !s.falls.is_empty()), "no fall was heard");
    let fall = s.falls.falls().next().expect("a fall").clone();
    assert_eq!(fall.toward, (1, 0), "it went {:?}", fall.toward);
    assert!(s.block(top).is_some_and(t::is_air), "the standing tree was left while it fell");
    // The tree that stood, turned over whole: the trunk at one height, on
    // the lips at the stump's height and out over the step past them.
    let heights: Vec<i32> = fall.laid.iter().map(|((_, y, _), _)| *y).collect();
    assert_eq!(heights, vec![g + 1; 6], "the trunk is not the rigid trunk that stood: {:?}", fall.laid);
    for &(cell, _) in &fall.laid {
        assert!(s.block(fall.stood_at(cell)).is_some_and(t::is_air), "{cell:?} is not drawn from where the trunk stood");
    }

    // The fall, a frame at a time.
    let mut at = 0.0;
    for (k, seconds) in [0.25f32, 0.5, 0.75, 0.95, 1.1, 1.2, 1.35].into_iter().enumerate() {
        s.seconds(seconds - at);
        at = seconds;
        s.shot(&format!("felling/fall_{k}_{seconds:.2}s"));
        for &(cell, block) in &fall.laid {
            assert_ne!(s.block(cell), Some(block), "a log was in the world at {seconds}s, before the trunk came down");
        }
    }
    // The last frame of the picture, the logs held back.
    s.seconds(primitive_shared::fall::FALL_SECONDS - at + 0.1);
    assert!(!s.falls.is_empty(), "the picture let go before the logs were in the world");
    s.shot("felling/last_animated_frame");
    // ...and the first frame with the logs in the world and no picture.
    s.falls.keep_held(false);
    s.frame();
    assert!(s.falls.is_empty(), "the picture stayed after the logs were written");
    s.shot("felling/first_placed_frame");
    for &(cell, block) in &fall.laid {
        assert_eq!(s.block(cell), Some(block), "the server did not lay the log the fall ended on at {cell:?}");
        let pose = fall.laid_pose(cell, primitive_shared::fall::FALL_SECONDS);
        assert_eq!(pose.rotation, primitive_shared::fall::IDENTITY);
        assert_eq!(pose.centre, [f64::from(cell.0) + 0.5, f64::from(cell.1) + 0.5, f64::from(cell.2) + 0.5]);
        // Nothing lies a quarter over a lip: every lip under the trunk is
        // packed whole.
        let under = s.block((cell.0, cell.1 - 1, cell.2)).unwrap();
        assert!(!primitive_shared::dig::is_dug(under), "the log at {cell:?} lies over a lip, {}", t::block_name(under));
    }
    no_corrections(&s);
}

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}
