use super::*;

#[test]
fn both_tuft_layouts_stay_inside_the_picking_box() {
    let block = primitive_shared::types::BLOCK_WILD_CARROT;
    let mut counts = std::collections::HashSet::new();
    for x in -20..20 {
        let cell = [x, 62, 3];
        let (min, max) = primitive_shared::plant_spot::spot(cell, block).bounds();
        let planes: Vec<_> = tuft_planes(cell, [0.0; 3], block).collect();
        counts.insert(planes.len());
        for point in planes.iter().flatten() {
            for i in 0..3 {
                assert!(point[i] >= min[i] - 1e-5 && point[i] <= max[i] + 1e-5);
            }
        }
    }
    assert_eq!(counts, [2, 4].into_iter().collect());
}
use crate::engine::texture::FaceLayers;
use primitive_shared::types::{
    BLOCK_LEAVES, BLOCK_STONE, BLOCK_WATER, CHUNK_VOLUME,
};

/// Fills a neighbourhood directly, bypassing the world, so these
/// tests exercise the geometry split rather than chunk loading.
pub(super) fn cache_of(fill: impl Fn(i32, i32, i32) -> BlockId) -> Neighbourhood {
    let mut cache = Neighbourhood::default();
    for pz in 0..PADDED_Z {
        for px in 0..PADDED_X {
            for y in 0..CHUNK_SIZE_Y {
                cache.blocks[padded_index(px, y, pz)] = fill(
                    px as i32 - PAD,
                    y as i32,
                    pz as i32 - PAD,
                );
                cache.light[padded_index(px, y, pz)] = 0x0F;
            }
        }
    }
    cache.recompute_ceiling();
    cache
}

pub(super) fn mesh_of(cache: &Neighbourhood) -> MeshBuffers {
    let mut out = MeshBuffers::default();
    build_mesh(ChunkPos::new(0, 0), cache, &FaceLayers::empty_for_test(), &primitive_shared::worldgen::WorldGen::new(0), &mut out);
    out
}

#[test]
fn a_block_with_a_bite_out_of_it_is_drawn_exactly_where_it_is_collided() {
    // **The one property a partial block has to have.** A dug block is
    // one box (`dig::bite_box`), the collider stops at that box
    // (`geometry::block_box`) and the mesher draws it -- and if the two
    // ever part company the player sees a wall they can walk through,
    // or walks into rock that is not there. Both come from the same
    // function, and this is what says the drawing still does.
    //
    // The slack is the hair a part-height cube is grown by, which is
    // why the cube's own faces never crack against the wall beside it
    // (`reach`).
    use primitive_shared::dig;
    const AT: (i32, i32, i32) = (8, 4, 8);
    let slack = BITE * T + 1e-4;
    for side in [
        dig::Side::PosX,
        dig::Side::NegX,
        dig::Side::PosY,
        dig::Side::NegY,
        dig::Side::PosZ,
        dig::Side::NegZ,
    ] {
        let mut block = BLOCK_STONE;
        while let Some(next) = dig::next_bite(block, side) {
            block = next;
            let mesh = mesh_of(&cache_of(|x, y, z| if (x, y, z) == AT { block } else { BLOCK_AIR }));
            assert!(!mesh.vertices.is_empty(), "{side:?} at {block:#x} drew nothing at all");
            let (min, max) = primitive_shared::geometry::block_box(block, AT.0, AT.1, AT.2)
                .expect("a block with rock left in it is collided");
            for v in &mesh.vertices {
                for axis in 0..3 {
                    assert!(
                        v.position[axis] >= min[axis] - slack && v.position[axis] <= max[axis] + slack,
                        "{side:?} at {block:#x}: a vertex at {:?} is outside the box {min:?}..{max:?}",
                        v.position
                    );
                }
            }
            // ...and the whole of the box is drawn, not a face of it:
            // the rock reaches every wall of what a player walks into.
            for axis in 0..3 {
                let lo = mesh.vertices.iter().fold(f32::MAX, |a, v| a.min(v.position[axis]));
                let hi = mesh.vertices.iter().fold(f32::MIN, |a, v| a.max(v.position[axis]));
                assert!(
                    (lo - min[axis]).abs() <= slack && (hi - max[axis]).abs() <= slack,
                    "{side:?} at {block:#x}: axis {axis} is drawn {lo}..{hi} and collided {}..{}",
                    min[axis],
                    max[axis]
                );
            }
        }
    }
}

#[test]
fn a_bite_opens_the_faces_of_the_blocks_round_it() {
    // A wall of stone with one cell quarried from the +X side: the
    // cells beside, above and below the bite share a wall with it that
    // is no longer covered, and each has to draw that wall or the
    // player is looking into a hole with nothing in it. This is the
    // cover byte doing its job -- a dug block hides nothing
    // (`types::is_opaque`) -- and it is the answer that stops a bite
    // being a window through the hillside.
    use primitive_shared::dig;
    const AT: (i32, i32, i32) = (8, 4, 8);
    let wall = |dug: BlockId| {
        move |x: i32, y: i32, z: i32| {
            if (2..14).contains(&x) && (2..8).contains(&y) && (2..14).contains(&z) {
                if (x, y, z) == AT { dug } else { BLOCK_STONE }
            } else {
                BLOCK_AIR
            }
        }
    };
    let solid = mesh_of(&cache_of(wall(BLOCK_STONE))).vertices.len();
    let bitten = dig::next_bite(BLOCK_STONE, dig::Side::PosX).unwrap();
    let opened = mesh_of(&cache_of(wall(bitten))).vertices.len();
    assert!(
        opened > solid,
        "a bite inside a solid wall drew {opened} vertices and the whole wall drew {solid}:              the faces the bite opened were culled"
    );
}

#[test]
fn a_palm_trunk_leans_one_way_and_never_steps_back_toward_its_root() {
    // **"Palm trunks are zigzag staircases."** A palm leans by stepping
    // sideways at one height, and every piece used to be drawn as a post
    // with an arm to each neighbour, so each step was a right-angled Z of
    // bark: up, out a whole cell, up. See `palm::palm_course`.
    //
    // The mechanism, checked on what is emitted: the trunk comes out as
    // boxes, and taken bottom to top their middles must move only toward
    // the lean, never more than a slice's worth at once, never sideways
    // across it, and start over the root and finish under the crown.
    // The generator's own palms (`worldgen::palm_cells`), every height
    // and both bend heights, leaning each way.
    use primitive_shared::types::{block_kind, BLOCK_PALM_TRUNK};
    const ROOT: (i32, i32) = (7, 7);
    const GROUND: i32 = 20;
    for variant in 0u32..32 {
        for lean in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let trunk: Vec<((i32, i32, i32), BlockId)> = primitive_shared::worldgen::palm_cells(variant, lean)
                .into_iter()
                .filter(|(_, id)| block_kind(*id) == BLOCK_PALM_TRUNK)
                .map(|((dx, dy, dz), id)| ((ROOT.0 + dx, GROUND + dy, ROOT.1 + dz), id))
                .collect();
            let top = trunk.iter().map(|((_, y, _), _)| *y).max().expect("a palm has a trunk");
            let crown = trunk.iter().find(|((_, y, _), _)| *y == top).map(|((x, _, z), _)| (*x, *z)).unwrap();
            let out = mesh_of(&cache_of(|x, y, z| {
                trunk.iter().find(|(at, _)| *at == (x, y, z)).map_or(BLOCK_AIR, |(_, id)| *id)
            }));
            // Every box is 24 corners, in emission order.
            assert_eq!(out.vertices.len() % 24, 0, "a palm's trunk is whole boxes");
            let mut boxes: Vec<(f32, f32, f32, f32)> = out
                .vertices
                .chunks(24)
                .map(|corners| {
                    let n = corners.len() as f32;
                    let (mut x, mut y, mut z) = (0.0, 0.0, 0.0);
                    for c in corners {
                        x += c.position[0];
                        y += c.position[1];
                        z += c.position[2];
                    }
                    let (x, y, z) = (x / n, y / n, z / n);
                    let along = (x - (ROOT.0 as f32 + 0.5)) * lean.0 as f32 + (z - (ROOT.1 as f32 + 0.5)) * lean.1 as f32;
                    let across = (x - (ROOT.0 as f32 + 0.5)) * lean.1 as f32 - (z - (ROOT.1 as f32 + 0.5)) * lean.0 as f32;
                    let height = corners.iter().map(|c| c.position[1]).fold(f32::MIN, f32::max)
                        - corners.iter().map(|c| c.position[1]).fold(f32::MAX, f32::min);
                    (y, along, across, height)
                })
                .collect();
            boxes.sort_by(|a, b| a.0.total_cmp(&b.0));
            let name = format!("palm {variant:#x} leaning {lean:?}");
            // Within a sixteenth: the lowest slice's middle is two
            // sixteenths up a trunk that already leans from the ground,
            // and the highest two sixteenths short of the crown.
            assert!(boxes[0].1.abs() < 1.0 / 16.0, "{name} does not stand over its root: {:?}", boxes[0]);
            let last = boxes[boxes.len() - 1];
            let crown_along = (crown.0 - ROOT.0) * lean.0 + (crown.1 - ROOT.1) * lean.1;
            assert!(
                (last.1 - crown_along as f32).abs() < 1.0 / 16.0,
                "{name} ends at {last:?}, not under its crown at {crown_along}"
            );
            for pair in boxes.windows(2) {
                let (below, above) = (pair[0], pair[1]);
                assert!(above.1 >= below.1 - 1e-3, "{name} steps back toward its root: {below:?} then {above:?}");
                assert!(above.1 - below.1 <= 2.5 / 16.0, "{name} jumps sideways: {below:?} then {above:?}");
                assert!(above.2.abs() < 1e-3, "{name} wanders across its lean: {above:?}");
                assert!(above.3 <= 0.26, "{name} has a box that is not a slice of trunk: {above:?}");
            }
        }
    }
}

/// The (min, max) corners of each 24-corner box a model emitted, in order.
fn boxes_of(vertices: &[Vertex]) -> Vec<([f32; 3], [f32; 3])> {
    vertices
        .chunks(24)
        .map(|corners| {
            corners.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), c| {
                let p = c.position;
                ([lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])], [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])])
            })
        })
        .collect()
}

#[test]
fn a_palm_trunk_is_drawn_exactly_where_it_is_walked_into() {
    // **"у пальмы поломаны коллизия она не соответствует модели".** The
    // trunk was drawn along a leaning line and walked into as whole
    // cells. Both come from `palm::trunk_slices` now, and this is what
    // says they agree, on what is emitted against what is collided: every
    // box of bark the mesher draws is a box the collider stops at
    // (`geometry::for_each_block_box`), and there are no others. Every
    // palm height, both bend heights, leaning each way.
    use primitive_shared::types::{block_kind, BLOCK_PALM_TRUNK};
    const ROOT: (i32, i32) = (7, 7);
    const GROUND: i32 = 20;
    let slack = BITE * T + 1e-4;
    for variant in 0u32..32 {
        for lean in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let trunk: Vec<((i32, i32, i32), BlockId)> = primitive_shared::worldgen::palm_cells(variant, lean)
                .into_iter()
                .filter(|(_, id)| block_kind(*id) == BLOCK_PALM_TRUNK)
                .map(|((dx, dy, dz), id)| ((ROOT.0 + dx, GROUND + dy, ROOT.1 + dz), id))
                .collect();
            let at = |x: i32, y: i32, z: i32| trunk.iter().find(|(c, _)| *c == (x, y, z)).map_or(BLOCK_AIR, |(_, id)| *id);
            let drawn = boxes_of(&mesh_of(&cache_of(at)).vertices);
            let mut walked = Vec::new();
            for &((x, y, z), id) in &trunk {
                primitive_shared::geometry::for_each_block_box(
                    id,
                    x,
                    y,
                    z,
                    |dx, dy, dz| at(x + dx, y + dy, z + dz),
                    |min, max| walked.push((min, max)),
                );
            }
            let name = format!("palm {variant:#x} leaning {lean:?}");
            assert_eq!(drawn.len(), walked.len(), "{name} is drawn as {} boxes of bark and walked into as {}", drawn.len(), walked.len());
            for (min, max) in &walked {
                assert!(
                    drawn.iter().any(|(lo, hi)| (0..3).all(|a| (lo[a] - min[a]).abs() <= slack && (hi[a] - max[a]).abs() <= slack)),
                    "{name} is walked into at {min:?}..{max:?}, where no bark is drawn"
                );
            }
        }
    }
}

#[test]
fn a_door_is_drawn_exactly_where_it_is_walked_into() {
    // The rack's lesson, kept for the door: the slab is written at its
    // north and turned by the mesher's count of quarters, and the box a
    // player walks into is turned by `Facing`'s -- which run opposite
    // ways. Every facing, open and shut, both halves: the one box drawn is
    // the one box collided.
    use primitive_shared::types::{door_partner, door_swung, faced, Facing, BLOCK_DOOR};
    let slack = BITE * T + 1e-4;
    let (cell, top_cell) = ((7, 20, 7), (7, 21, 7));
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        for open in [false, true] {
            let mut lower = faced(BLOCK_DOOR, facing);
            if open {
                lower = door_swung(lower);
            }
            let (_, top) = door_partner(cell, lower).unwrap();
            let at = |x: i32, y: i32, z: i32| match (x, y, z) {
                c if c == cell => lower,
                c if c == top_cell => top,
                _ => BLOCK_AIR,
            };
            let drawn = boxes_of(&mesh_of(&cache_of(at)).vertices);
            assert_eq!(drawn.len(), 2, "{facing:?} open {open}: a door drawn as {} boxes", drawn.len());
            for (c, id) in [(cell, lower), (top_cell, top)] {
                let (min, max) = primitive_shared::geometry::block_box(id, c.0, c.1, c.2).unwrap();
                assert!(
                    drawn.iter().any(|(lo, hi)| (0..3).all(|a| (lo[a] - min[a]).abs() <= slack && (hi[a] - max[a]).abs() <= slack)),
                    "{facing:?} open {open}: walked into at {min:?}..{max:?}, drawn at {drawn:?}"
                );
            }
        }
    }
}

#[test]
fn a_doors_back_face_is_lit_from_the_side_its_boards_stand_against() {
    // The boards stand at one edge of the cell, and the face on that
    // edge looks into the neighbour there; the other broad face looks
    // back through the cell. Asked of the collider, which the test above
    // holds to the drawing, so a turn got backwards shows up here as a
    // door lit from the wrong room.
    use primitive_shared::types::{faced, Facing, BLOCK_DOOR};
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let door = faced(BLOCK_DOOR, facing);
        let (min, max) = primitive_shared::geometry::block_box(door, 0, 0, 0).unwrap();
        let middle = [(min[0] + max[0]) * 0.5 - 0.5, (min[2] + max[2]) * 0.5 - 0.5];
        let (bx, bz) = door_face_offset(door, true);
        assert!(bx as f32 * middle[0] > 0.3 || bz as f32 * middle[1] > 0.3, "{facing:?}: boards at {middle:?}, back face looks to {bx},{bz}");
        assert_eq!(door_face_offset(door, false), (-bx, -bz), "{facing:?}: the two faces look the same way");
    }
}

#[test]
fn a_step_is_drawn_exactly_where_it_is_walked_into() {
    // The door's test, for a step: drawn through `turned_from_north`,
    // collided through `Facing::quarters`, and the two count opposite
    // ways. A step that disagreed would be walked up where its riser is
    // drawn.
    // Every kind of step, not only the roof it was written for: the
    // wooden and cobbled stairs are the ones a player walks up.
    use primitive_shared::types::{
        faced, Facing, BLOCK_BRANCH_ROOF, BLOCK_COBBLESTONE_STAIRS, BLOCK_PLANK_STAIRS, BLOCK_THATCH_ROOF,
        BLOCK_TILE_ROOF,
    };
    // **And every neighbour that bends it** (`geometry::StepShape`): a
    // step turned each way behind it and in front of it, and the same
    // with a flight carrying straight on past the turn. The corner is
    // decided from the neighbours on both sides of this comparison, so
    // this is the one place that says the two decide it alike: the boxes
    // drawn in the cell are the boxes collided in it, none missing and
    // none extra.
    let slack = BITE * T + 1e-4;
    let cell = (7, 20, 7);
    let every = [BLOCK_PLANK_STAIRS, BLOCK_COBBLESTONE_STAIRS, BLOCK_TILE_ROOF, BLOCK_THATCH_ROOF, BLOCK_BRANCH_ROOF];
    let facings = [Facing::North, Facing::East, Facing::South, Facing::West];
    let same = |a: ([f32; 3], [f32; 3]), b: ([f32; 3], [f32; 3])| {
        (0..3).all(|k| (a.0[k] - b.0[k]).abs() <= slack && (a.1[k] - b.1[k]).abs() <= slack)
    };
    let inside = |(lo, hi): &([f32; 3], [f32; 3])| {
        (0..3).all(|k| {
            let c = [cell.0, cell.1, cell.2][k] as f32;
            lo[k] >= c - slack && hi[k] <= c + 1.0 + slack
        })
    };
    let mut shapes = std::collections::HashSet::new();
    for (kind, facing) in every.into_iter().flat_map(|kind| facings.map(|f| (kind, f))) {
        let step = faced(kind, facing);
        let (fx, fz) = facing.step();
        // Offsets round the step and what stands there; nothing else.
        let mut around: Vec<Vec<((i32, i32), BlockId)>> = vec![Vec::new()];
        for by in 0..4 {
            let other = faced(kind, facings[((facing.quarters() + by) % 4) as usize]);
            for (ox, oz) in [(-fx, -fz), (fx, fz)] {
                around.push(vec![((ox, oz), other)]);
                // ...with a flight going on past the turn, either side.
                for side in [(fz, fx), (-fz, -fx)] {
                    around.push(vec![((ox, oz), other), (side, step)]);
                }
            }
        }
        for neighbours in around {
            let at = |x: i32, y: i32, z: i32| {
                if (x, y, z) == cell {
                    return step;
                }
                neighbours
                    .iter()
                    .find(|((dx, dz), _)| (x, y, z) == (cell.0 + dx, cell.1, cell.2 + dz))
                    .map_or(BLOCK_AIR, |&(_, id)| id)
            };
            let drawn: Vec<_> = boxes_of(&mesh_of(&cache_of(at)).vertices).into_iter().filter(inside).collect();
            let mut walked = Vec::new();
            primitive_shared::geometry::for_each_block_box(
                step,
                cell.0,
                cell.1,
                cell.2,
                |dx, dy, dz| at(cell.0 + dx, cell.1 + dy, cell.2 + dz),
                |min, max| walked.push((min, max)),
            );
            shapes.insert(walked.len());
            assert_eq!(drawn.len(), walked.len(), "{kind} {facing:?} beside {neighbours:?}: drawn {drawn:?}, walked into {walked:?}");
            for &w in &walked {
                assert!(
                    drawn.iter().any(|&d| same(d, w)),
                    "{kind} {facing:?} beside {neighbours:?}: walked into at {w:?}, drawn at {drawn:?}"
                );
            }
        }
    }
    // An inside corner is three boxes: were no neighbour ever to bend a
    // step, this test would pass for nothing.
    assert!(shapes.contains(&3), "no inside corner was ever made: {shapes:?}");
}

/// **A running stream's lid meets the fall at its end, at the fall's top.**
/// "Дырки и неестественные изгибы" on running water: a stream thins
/// eighth by eighth to a ledge and pours over it. The cell over the drop is
/// a fall's front, drawn to `1 - SURFACE_DROP` (`fluid::drawn_top`), and the
/// corners beside it used to average it as the eighth or two it holds -- the
/// stream's lid bent down to under the column's top, and since the faces
/// between two cells of water are never drawn, the bed showed through the
/// slot.
#[test]
fn a_running_stream_meets_the_top_of_its_fall_with_no_slot_between() {
    use primitive_shared::fluid::{with_depth, SURFACE_DROP};
    use primitive_shared::types::BLOCK_AIR;
    const Y: i32 = 20;
    // Depths along x, eighths: a stream running from x = 2 to the ledge at
    // x = 9, where the floor drops away.
    let depth = |x: i32| -> Option<u8> { (2..=9).contains(&x).then(|| (10 - x).clamp(2, 8) as u8) };
    let cache = cache_of(|x, y, z| {
        let floor = if x >= 9 { Y - 3 } else { Y - 1 };
        if y <= floor {
            return BLOCK_STONE;
        }
        if y == Y && (6..=8).contains(&z) {
            if let Some(d) = depth(x) {
                return with_depth(d);
            }
        }
        if y == Y && !(6..=8).contains(&z) && x < 9 {
            return BLOCK_STONE;
        }
        BLOCK_AIR
    });
    let mut out = MeshBuffers::default();
    build_mesh(ChunkPos::new(0, 0), &cache, &FaceLayers::empty_for_test(), &primitive_shared::worldgen::WorldGen::new(0), &mut out);
    let lids: Vec<[[f32; 3]; 3]> = out.indices[out.sprite_end as usize..]
        .chunks(3)
        .map(|tri| std::array::from_fn(|k| out.vertices[tri[k] as usize].position))
        .filter(|tri: &[[f32; 3]; 3]| {
            tri.iter().all(|p| p[1] > Y as f32 && p[1] < Y as f32 + 1.0)
                && tri.iter().all(|p| (6.0..=9.0).contains(&p[2]))
        })
        .collect();
    assert!(!lids.is_empty(), "the stream drew no lid");
    // Every lid corner on the ledge's line stands at the fall's drawn top.
    let fall_top = Y as f32 + 1.0 - SURFACE_DROP;
    let on_ledge: Vec<f32> = lids.iter().flatten().filter(|p| (p[0] - 9.0).abs() < 1e-4).map(|p| p[1]).collect();
    assert!(!on_ledge.is_empty(), "no lid reaches the ledge");
    for h in &on_ledge {
        assert!((h - fall_top).abs() < 1e-4, "the stream's lid meets the fall at {h}, the fall's top is {fall_top}");
    }
}

/// **The log a trunk of pieces stands on wears bark on top, not its cut
/// end.** "Стык у берёзы": on a slope the generator puts the log of the
/// trunk's bark in the ground cell under its foot (`worldgen::lips`), a
/// flare two sixteenths wider than the piece on it each way -- and its top
/// wore the end grain, a ring of tan with a dark rim round every birch's
/// foot. A log with nothing on it, or a piece of another wood, is still cut.
#[test]
fn the_log_under_a_trunk_of_pieces_wears_bark_on_top_and_only_a_bare_log_shows_its_cut() {
    use primitive_shared::types::{birch_branch, branch, BLOCK_AIR, BLOCK_BIRCH_LOG, BLOCK_LOG};
    let textures = FaceLayers::numbered_for_test();
    let vertex_layer = |block: BlockId, face: usize| textures.layer_for_face(block, face) & (MAX_TEXTURE_LAYERS - 1);
    let tops_wearing = |log: BlockId, above: BlockId, layer: u32| {
        let cache = cache_of(|x, y, z| match (x, y, z) {
            (_, 0..=19, _) => BLOCK_STONE,
            (7, 20, 7) => log,
            (7, 21, 7) => above,
            _ => BLOCK_AIR,
        });
        let mut out = MeshBuffers::default();
        build_mesh(ChunkPos::new(0, 0), &cache, &textures, &primitive_shared::worldgen::WorldGen::new(0), &mut out);
        // The corners of the log's top: at its height, inside its column.
        out.vertices
            .iter()
            .filter(|v| v.tex_layer() == layer && (v.position[1] - 21.0).abs() < 1e-4)
            .filter(|v| (7.0..=8.0).contains(&v.position[0]) && (7.0..=8.0).contains(&v.position[2]))
            .count()
    };
    for (log, own, other) in [(BLOCK_BIRCH_LOG, birch_branch(12), branch(12)), (BLOCK_LOG, branch(12), birch_branch(12))] {
        let (cut, bark) = (vertex_layer(log, 0), vertex_layer(log, 2));
        assert_ne!(cut, bark, "the fixture gives log {log}'s top and side one layer");
        assert_eq!(tops_wearing(log, own, cut), 0, "log {log} under its own piece still shows its cut end");
        assert!(tops_wearing(log, own, bark) >= 4, "log {log} under its own piece has no bark on top");
        assert!(tops_wearing(log, BLOCK_AIR, cut) >= 4, "a bare log {log} lost its cut end");
        assert!(tops_wearing(log, other, cut) >= 4, "log {log} under another wood's piece lost its cut end");
    }
}

#[test]
fn a_palm_trunk_shows_its_cut_end_only_where_nothing_of_the_palm_goes_on() {
    // **"добавь palm_top это спил как у log".** A palm's trunk is drawn in
    // slices, and a leaning one shows a sliver of each slice's top at every
    // step of its lean: were every top and bottom face the cut, the trunk
    // would be banded like a stack of coins. The cut belongs at the root,
    // on the top of a palm whose crown was taken, and on both sides of a
    // piece broken out -- and not on a ledge, across a step or under the
    // crown. Every palm height, both bend heights, leaning each way; and a
    // straight trunk broken through.
    use primitive_shared::types::{block_kind, BLOCK_PALM_TRUNK};
    const ROOT: (i32, i32) = (7, 7);
    const GROUND: i32 = 20;
    use primitive_shared::types::{BLOCK_PALM_COCONUTS, BLOCK_PALM_FRONDS};
    let textures = FaceLayers::numbered_for_test();
    // **Masked to what a vertex carries.** The numbered fixture gives the
    // palm's top 356 * 7 + 1, and a vertex keeps nine bits of it: compared
    // whole, no vertex ever wore the cut, and "a crowned palm is not cut on
    // top" passed for nothing. And no picture of the palm may share a
    // masked number with the cut, or the count would be someone else's.
    let vertex_layer = |block: BlockId, face: usize| textures.layer_for_face(block, face) & (MAX_TEXTURE_LAYERS - 1);
    let (cut_top, cut_bottom) = (vertex_layer(BLOCK_PALM_TRUNK, 0), vertex_layer(BLOCK_PALM_TRUNK, 1));
    for block in [BLOCK_PALM_TRUNK, BLOCK_PALM_FRONDS, BLOCK_PALM_COCONUTS] {
        for face in 0..crate::engine::texture::SLOTS {
            if block != BLOCK_PALM_TRUNK || face >= 2 {
                let other = vertex_layer(block, face);
                assert!(other != cut_top && other != cut_bottom, "the fixture gives block {block} face {face} the cut's layer {other}");
            }
        }
    }
    let slack = BITE * T + 1e-4;
    // The height of every face that wears the cut facing up, and of every
    // one that wears it facing down, lowest first. Read vertex by vertex
    // and four corners to a face, not four vertices at a time from the
    // start: a crown's fronds are not all quads, and one of them ahead of
    // the trunk put every later "quad" across two faces.
    let cuts = |at: &dyn Fn(i32, i32, i32) -> BlockId| {
        let mut out = MeshBuffers::default();
        build_mesh(ChunkPos::new(0, 0), &cache_of(at), &textures, &primitive_shared::worldgen::WorldGen::new(0), &mut out);
        let heights = |layer: u32| {
            let mut corners: Vec<f32> = out.vertices.iter().filter(|v| v.tex_layer() == layer).map(|v| v.position[1]).collect();
            corners.sort_by(f32::total_cmp);
            assert_eq!(corners.len() % 4, 0, "a cut face that is not four corners: {corners:?}");
            corners.chunks(4).map(|face| face[0]).collect::<Vec<f32>>()
        };
        (heights(cut_top), heights(cut_bottom))
    };
    let at_heights = |found: &[f32], wanted: &[i32]| {
        found.len() == wanted.len() && found.iter().zip(wanted).all(|(y, w)| (y - *w as f32).abs() <= slack)
    };
    for variant in 0u32..32 {
        for lean in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let palm: Vec<((i32, i32, i32), BlockId)> = primitive_shared::worldgen::palm_cells(variant, lean)
                .into_iter()
                .map(|((dx, dy, dz), id)| ((ROOT.0 + dx, GROUND + dy, ROOT.1 + dz), id))
                .collect();
            let trunk: Vec<((i32, i32, i32), BlockId)> =
                palm.iter().copied().filter(|(_, id)| block_kind(*id) == BLOCK_PALM_TRUNK).collect();
            let foot = trunk.iter().map(|((_, y, _), _)| *y).min().expect("a palm has a trunk");
            let head = trunk.iter().map(|((_, y, _), _)| *y).max().unwrap() + 1;
            let name = format!("palm {variant:#x} leaning {lean:?}");

            let (tops, bottoms) = cuts(&|x, y, z| palm.iter().find(|(c, _)| *c == (x, y, z)).map_or(BLOCK_AIR, |(_, id)| *id));
            assert!(tops.is_empty(), "{name}, crowned, is cut at {tops:?}");
            assert!(at_heights(&bottoms, &[foot]), "{name}, standing on nothing, is cut underneath at {bottoms:?}, not at its root {foot}");

            let (tops, bottoms) = cuts(&|x, y, z| trunk.iter().find(|(c, _)| *c == (x, y, z)).map_or(BLOCK_AIR, |(_, id)| *id));
            assert!(at_heights(&tops, &[head]), "{name}, its crown taken, is cut on top at {tops:?}, not at {head}");
            assert!(at_heights(&bottoms, &[foot]), "{name}, its crown taken, is cut underneath at {bottoms:?}, not at {foot}");
        }
    }

    let straight = primitive_shared::worldgen::palm_cells(0, (1, 0))[0].1;
    let broken = |x: i32, y: i32, z: i32| {
        if (x, z) == ROOT && (GROUND + 1..=GROUND + 6).contains(&y) && y != GROUND + 3 {
            straight
        } else {
            BLOCK_AIR
        }
    };
    let (tops, bottoms) = cuts(&broken);
    assert!(at_heights(&tops, &[GROUND + 3, GROUND + 7]), "a trunk broken through is cut on top at {tops:?}");
    assert!(at_heights(&bottoms, &[GROUND + 1, GROUND + 4]), "a trunk broken through is cut underneath at {bottoms:?}");
}

#[test]
fn a_piece_of_branch_is_drawn_exactly_where_it_is_walked_into() {
    // **"добавь коллизию веткам".** A bough was walked into as its whole
    // cell and a twig not at all, while both were drawn as a post with
    // arms. Both are `branch::wood_boxes` now, drawn by `branch_block` and
    // collided by `geometry::for_each_block_box`, and this is what says
    // the two agree on what is emitted against what is collided: every
    // quad of wood the mesher draws lies on a face of a box the collider
    // stops at, and every box the collider stops at has wood drawn on it.
    // The generator's saplings, young trees and grown trees, on dirt.
    use primitive_shared::types::{is_branch, BLOCK_DIRT, BLOCK_LEAVES};
    const ROOT: (i32, i32) = (8, 8);
    const GROUND: i32 = 20;
    let slack = BITE * T + 1e-4;
    for stage in 0..primitive_shared::worldgen::TREE_STAGES {
        for variant in [0u32, 1, 2, 7, 11, 40] {
            let wood: Vec<((i32, i32, i32), BlockId)> =
                primitive_shared::worldgen::tree_stage_cells(stage, variant, BLOCK_LEAVES, |_, _| 0)
                    .expect("every stage has cells")
                    .into_iter()
                    .filter(|(_, id)| is_branch(*id))
                    .map(|((dx, dy, dz), id)| ((ROOT.0 + dx, GROUND + dy, ROOT.1 + dz), id))
                    .collect();
            let at = |x: i32, y: i32, z: i32| {
                if y <= GROUND {
                    return BLOCK_DIRT;
                }
                wood.iter().rev().find(|(c, _)| *c == (x, y, z)).map_or(BLOCK_AIR, |(_, id)| *id)
            };
            // The dirt's own faces are all at or under its top; wood stands
            // over it.
            let quads: Vec<[[f32; 3]; 4]> = mesh_of(&cache_of(at))
                .vertices
                .chunks_exact(4)
                .map(|q| [q[0].position, q[1].position, q[2].position, q[3].position])
                .filter(|q| q.iter().any(|p| p[1] > GROUND as f32 + 1.0 + 1e-3))
                .collect();
            let mut walked = Vec::new();
            for &((x, y, z), id) in &wood {
                if !(0..16).contains(&x) || !(0..16).contains(&z) || at(x, y, z) != id {
                    continue;
                }
                primitive_shared::geometry::for_each_block_box(id, x, y, z, |dx, dy, dz| at(x + dx, y + dy, z + dz), |min, max| {
                    walked.push((min, max))
                });
            }
            let name = format!("stage {stage} tree {variant:#x}");
            assert!(!walked.is_empty(), "{name} has no wood to walk into");
            let on_a_face = |q: &[[f32; 3]; 4], (min, max): &([f32; 3], [f32; 3])| {
                let inside = q.iter().all(|p| (0..3).all(|a| p[a] >= min[a] - slack && p[a] <= max[a] + slack));
                let flat = (0..3).any(|a| {
                    q.iter().all(|p| (p[a] - min[a]).abs() <= slack) || q.iter().all(|p| (p[a] - max[a]).abs() <= slack)
                });
                inside && flat
            };
            for q in &quads {
                assert!(walked.iter().any(|b| on_a_face(q, b)), "{name} draws wood at {q:?} where nothing is walked into");
            }
            for b in &walked {
                // A limb out of the side of a trunk as wide as its cell has
                // an arm of no length, which nothing can meet.
                if (0..3).any(|a| b.1[a] - b.0[a] < 1e-4) {
                    continue;
                }
                assert!(quads.iter().any(|q| on_a_face(q, b)), "{name} is walked into at {b:?}, where no wood is drawn");
            }
        }
    }
}

#[test]
fn a_palm_crown_reads_each_frond_off_the_cells_round_it() {
    // **"листва пальмы тоже странная".** The crown was cubes of leaf. Each
    // cell is drawn now as what it is in the star the generator grew --
    // the heart, a bunch of coconuts, or a length of a frond running one
    // of eight ways -- and it has only the cells round it to know that by
    // (`CrownPart`). Every palm the generator grows, whole and with every
    // bunch picked, each of whose crown cells has to come out as its place
    // in the star relative to the top of the trunk says.
    use primitive_shared::types::{block_kind, BLOCK_PALM_COCONUTS, BLOCK_PALM_FRONDS, BLOCK_PALM_FRONDS_PICKED, BLOCK_PALM_TRUNK};
    for variant in 0u32..64 {
        for lean in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            for picked in [false, true] {
                let cells: Vec<((i32, i32, i32), BlockId)> = primitive_shared::worldgen::palm_cells(variant, lean)
                    .into_iter()
                    .map(|(c, id)| (c, if picked && id == BLOCK_PALM_COCONUTS { BLOCK_PALM_FRONDS_PICKED } else { id }))
                    .collect();
                let top = cells
                    .iter()
                    .filter(|(_, id)| block_kind(*id) == BLOCK_PALM_TRUNK)
                    .max_by_key(|((_, y, _), _)| *y)
                    .map(|(c, _)| *c)
                    .expect("a palm has a trunk");
                let at = |x: i32, y: i32, z: i32| cells.iter().find(|(c, _)| *c == (x, y, z)).map_or(BLOCK_AIR, |(_, id)| *id);
                for &((x, y, z), id) in &cells {
                    if !matches!(block_kind(id), BLOCK_PALM_FRONDS | BLOCK_PALM_COCONUTS) {
                        continue;
                    }
                    let (dx, dy, dz) = (x - top.0, y - top.1, z - top.2);
                    let expected = if (dx, dy, dz) == (0, 1, 0) {
                        CrownPart::Heart
                    } else if dy == 0 && dx.abs() + dz.abs() == 1 {
                        CrownPart::Bunch { away: (dx, dz) }
                    } else {
                        let length = match (dy, dx.abs().max(dz.abs())) {
                            (1, 1) => FrondLength::Root,
                            (1, _) => FrondLength::Middle,
                            _ => FrondLength::Tip,
                        };
                        CrownPart::Frond { heading: (dx.signum(), dz.signum()), length }
                    };
                    assert_eq!(
                        crown_part(|ox, oy, oz| at(x + ox, y + oy, z + oz)),
                        expected,
                        "palm {variant:#x} leaning {lean:?}{}: the crown cell {:?} from the top of its trunk",
                        if picked { ", picked" } else { "" },
                        (dx, dy, dz)
                    );
                }
            }
        }
    }
}

#[test]
fn every_coconut_hangs_against_the_bark_of_the_top_of_its_trunk() {
    // **"кокосы часто даже не касаются ствола".** Every palm the generator
    // grows -- each height, both bends, every count and first side of
    // bunches, leaning each way -- and every nut each bunch can hang: from
    // what the bunch sees (one column round itself, as at a chunk's edge),
    // the nut has to come within a sixteenth of the bark of the top piece
    // as that piece draws it, and not have its middle inside the bark.
    use primitive_shared::palm::{slices_beside, trunk_slices, TrunkSlice};
    use primitive_shared::types::{block_kind, BLOCK_PALM_COCONUTS, BLOCK_PALM_TRUNK, BLOCK_SAND};
    let (mut nuts, mut worst) = (0usize, 0.0f32);
    for height in 0u32..4 {
        for bend in 0u32..2 {
            for bunches in 0u32..16 {
                let variant = height | bend << 4 | bunches << 10;
                for lean in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                    let cells = primitive_shared::worldgen::palm_cells(variant, lean);
                    let at = |x: i32, y: i32, z: i32| {
                        if y <= 0 {
                            return BLOCK_SAND;
                        }
                        cells.iter().find(|(c, _)| *c == (x, y, z)).map_or(BLOCK_AIR, |(_, id)| *id)
                    };
                    for &((x, y, z), id) in &cells {
                        if block_kind(id) != BLOCK_PALM_COCONUTS {
                            continue;
                        }
                        let CrownPart::Bunch { away } = crown_part(|dx, dy, dz| at(x + dx, y + dy, z + dz)) else {
                            panic!("palm {variant:#x} leaning {lean:?}: the bunch at {:?} is not drawn as one", (x, y, z));
                        };
                        let seen: Vec<TrunkSlice> = slices_beside(away, |dx, dy, dz| {
                            if dx.abs() > 1 || dz.abs() > 1 { BLOCK_AIR } else { at(x + dx, y + dy, z + dz) }
                        })
                        .collect();
                        let (tx, tz) = (x - away.0, z - away.1);
                        assert_eq!(block_kind(at(tx, y, tz)), BLOCK_PALM_TRUNK);
                        // The trunk's bark in the bunch's cell, in sixteenths.
                        let bark: Vec<([f32; 3], [f32; 3])> = trunk_slices(at(tx, y, tz), |dx, dy, dz| at(tx + dx, y + dy, tz + dz))
                            .map(|slice| {
                                let (lo, hi) = slice.bounds();
                                let shift = [-away.0 as f32, 0.0, -away.1 as f32];
                                (std::array::from_fn(|a| (lo[a] + shift[a]) * 16.0), std::array::from_fn(|a| (hi[a] + shift[a]) * 16.0))
                            })
                            .collect();
                        for (centre, radius) in bunch_nuts(away, &seen) {
                            let gap = bark
                                .iter()
                                .map(|(lo, hi)| {
                                    (0..3)
                                        .map(|a| (lo[a] - (centre[a] + radius)).max(centre[a] - radius - hi[a]).max(0.0).powi(2))
                                        .sum::<f32>()
                                        .sqrt()
                                })
                                .fold(f32::MAX, f32::min);
                            let swallowed = bark.iter().any(|(lo, hi)| (0..3).all(|a| lo[a] < centre[a] && centre[a] < hi[a]));
                            assert!(
                                gap <= 1.0 && !swallowed,
                                "palm {variant:#x} leaning {lean:?}: a nut of the bunch at {:?} hanging {away:?} is {gap} sixteenths \
                                 from its bark{}",
                                (x, y, z),
                                if swallowed { ", with its middle inside it" } else { "" }
                            );
                            worst = worst.max(gap);
                            nuts += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(nuts > 1000, "only {nuts} nuts were asked about");
    println!("{nuts} nuts, the furthest {worst} sixteenths from its bark");
}

#[test]
fn palm_fronds_rise_out_of_the_heart_and_droop_to_their_tips_instead_of_standing_as_cubes() {
    // What the crown looks like, on what is emitted: no face of a cube of
    // leaf anywhere in the cutout pass, fronds that reach past three cells
    // from the trunk, and leaf that is on average more than half a cell
    // lower out at the tips than at the heart.
    use primitive_shared::types::{block_kind, BLOCK_PALM_TRUNK};
    const ROOT: (i32, i32) = (7, 7);
    const GROUND: i32 = 20;
    let cells: Vec<((i32, i32, i32), BlockId)> = primitive_shared::worldgen::palm_cells(0x0802, (0, 1))
        .into_iter()
        .map(|((dx, dy, dz), id)| ((ROOT.0 + dx, GROUND + dy, ROOT.1 + dz), id))
        .collect();
    let top = cells
        .iter()
        .filter(|(_, id)| block_kind(*id) == BLOCK_PALM_TRUNK)
        .max_by_key(|((_, y, _), _)| *y)
        .map(|(c, _)| *c)
        .unwrap();
    let out = mesh_of(&cache_of(|x, y, z| cells.iter().find(|(c, _)| *c == (x, y, z)).map_or(BLOCK_AIR, |(_, id)| *id)));
    let cutout = &out.indices[out.solid_index_count as usize..out.sprite_end as usize];
    assert!(!cutout.is_empty(), "the crown drew no leaf");
    let (mut near, mut far, mut reach) = (Vec::new(), Vec::new(), 0.0f32);
    for quad in cutout.chunks(6) {
        let corners: Vec<[f32; 3]> = [quad[0], quad[1], quad[2], quad[5]].iter().map(|&i| out.vertices[i as usize].position).collect();
        for axis in 0..3 {
            let flat = corners.iter().all(|c| (c[axis] - corners[0][axis]).abs() < 1e-4);
            let span = |a: usize| corners.iter().map(|c| c[a]).fold(f32::MIN, f32::max) - corners.iter().map(|c| c[a]).fold(f32::MAX, f32::min);
            let others: Vec<f32> = (0..3).filter(|&a| a != axis).map(span).collect();
            assert!(
                !(flat && others.iter().all(|s| (s - 1.0).abs() < 1e-3)),
                "a face of a cube of leaf is still in the crown: {corners:?}"
            );
        }
        for c in corners {
            let out_from_trunk = ((c[0] - top.0 as f32 - 0.5).powi(2) + (c[2] - top.2 as f32 - 0.5).powi(2)).sqrt();
            reach = reach.max(out_from_trunk);
            let height = c[1] - top.1 as f32;
            if out_from_trunk < 0.6 {
                near.push(height);
            } else if out_from_trunk > 3.0 {
                far.push(height);
            }
        }
    }
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32;
    assert!(reach > 3.2, "the fronds reach only {reach} cells from the trunk");
    assert!(!near.is_empty() && !far.is_empty(), "no leaf at the heart or none at the tips");
    assert!(
        mean(&far) + 0.5 < mean(&near),
        "the fronds do not droop: leaf stands {} over the top piece at the heart and {} at the tips",
        mean(&near),
        mean(&far)
    );
}

/// How much of the sky over its own trunk a palm's crown hides, seen from
/// straight under it: the share of a disc round the top of the trunk that
/// the crown's leaf covers, on a grid of tenths, over every height, lean
/// and bare corner the generator grows -- and how many leaf quads it took.
fn crown_cover(radius: f32) -> (f32, usize) {
    use primitive_shared::types::{block_kind, BLOCK_PALM_TRUNK};
    const ROOT: (i32, i32) = (7, 7);
    const GROUND: i32 = 20;
    let (mut covered, mut asked, mut quads) = (0usize, 0usize, 0usize);
    let mut palms = 0usize;
    for variant in (0u32..64).step_by(5) {
        for lean in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let cells: Vec<((i32, i32, i32), BlockId)> = primitive_shared::worldgen::palm_cells(variant, lean)
                .into_iter()
                .map(|((dx, dy, dz), id)| ((ROOT.0 + dx, GROUND + dy, ROOT.1 + dz), id))
                .collect();
            let top = cells
                .iter()
                .filter(|(_, id)| block_kind(*id) == BLOCK_PALM_TRUNK)
                .max_by_key(|((_, y, _), _)| *y)
                .map(|(c, _)| *c)
                .expect("a palm has a trunk");
            let out = mesh_of(&cache_of(|x, y, z| cells.iter().find(|(c, _)| *c == (x, y, z)).map_or(BLOCK_AIR, |(_, id)| *id)));
            let cutout = &out.indices[out.solid_index_count as usize..out.sprite_end as usize];
            quads += cutout.len() / 6;
            let triangles: Vec<[[f32; 2]; 3]> = cutout
                .chunks(3)
                .map(|t| t.iter().map(|&i| [out.vertices[i as usize].position[0], out.vertices[i as usize].position[2]]))
                .map(|mut corners| [corners.next().unwrap(), corners.next().unwrap(), corners.next().unwrap()])
                .collect();
            let (cx, cz) = (top.0 as f32 + 0.5, top.2 as f32 + 0.5);
            let steps = (radius * 10.0) as i32;
            for iz in -steps..=steps {
                for ix in -steps..=steps {
                    let (px, pz) = (cx + ix as f32 * 0.1, cz + iz as f32 * 0.1);
                    if (px - cx).powi(2) + (pz - cz).powi(2) > radius * radius {
                        continue;
                    }
                    asked += 1;
                    let inside = |[a, b, c]: &[[f32; 2]; 3]| {
                        let side = |p: [f32; 2], q: [f32; 2]| (q[0] - p[0]) * (pz - p[1]) - (q[1] - p[1]) * (px - p[0]);
                        let (s0, s1, s2) = (side(*a, *b), side(*b, *c), side(*c, *a));
                        (s0 >= 0.0 && s1 >= 0.0 && s2 >= 0.0) || (s0 <= 0.0 && s1 <= 0.0 && s2 <= 0.0)
                    };
                    covered += usize::from(triangles.iter().any(inside));
                }
            }
            palms += 1;
        }
    }
    (covered as f32 / asked.max(1) as f32, quads / palms.max(1))
}

#[test]
fn a_palm_crown_hides_most_of_the_sky_over_its_trunk() {
    // **"почему то у них мало листвы".** Seen from the sand under it, a
    // crown was seven fronds a cell wide with the sky between them: 71 per
    // cent of the disc two cells round the trunk covered and 52 of the
    // disc three round, in 108 leaf quads. Eight fronds (`palm_cells`),
    // seven tenths of a cell to a side (`frond_half_width`) and two ranks
    // of leaflets (`frond_block`) made it 96 and 76, in 242.
    let (near, quads) = crown_cover(2.0);
    let (whole, _) = crown_cover(3.0);
    println!("a palm crown covers {:.0}% of the disc two cells round its trunk and {:.0}% of three, in {quads} leaf quads", near * 100.0, whole * 100.0);
    assert!(near >= 0.9, "a palm crown covers only {:.0}% of the sky two cells round its trunk", near * 100.0);
    assert!(whole >= 0.7, "a palm crown covers only {:.0}% of the sky three cells round its trunk", whole * 100.0);
}

#[test]
fn coconuts_hang_as_round_nuts_against_the_trunk_and_a_dropped_one_is_the_same_nut() {
    // **"кокосы надо добавлять как модели".** A bunch was a cube of frond
    // with brown blots in it. It is two or three nuts now, each three
    // boxes crossed through one middle, hanging in the upper half of the
    // cell pressed against the bark and not sunk in it; and a coconut in
    // the hand or on the ground is one of those nuts.
    //
    // **The piece stands on stone.** A lone piece over air with no step
    // beside it is what a bunch takes for the foot of a run whose step is
    // out of its sight (`palm::slices_beside`), and leans its nuts to
    // match; no palm in a world hangs one there -- felling brings it down.
    use primitive_shared::types::{BLOCK_COCONUT, BLOCK_PALM_COCONUTS, BLOCK_PALM_TRUNK, BLOCK_STONE};
    let slack = BITE * T + 1e-4;
    let out = mesh_of(&cache_of(|x, y, z| match (x, y, z) {
        (7, 20, 7) => BLOCK_PALM_TRUNK,
        (8, 20, 7) => BLOCK_PALM_COCONUTS,
        (7, 19, 7) => BLOCK_STONE,
        _ => BLOCK_AIR,
    }));
    // The trunk's slices stand over the middle of their cell; the nuts
    // are the boxes over the face the two cells share and past it.
    let nuts: Vec<([f32; 3], [f32; 3])> = boxes_of(&out.vertices).into_iter().filter(|(lo, hi)| lo[0] + hi[0] > 2.0 * 7.8).collect();
    assert!(nuts.len() >= 6 && nuts.len().is_multiple_of(3), "a bunch is {} boxes, not two or three nuts of three", nuts.len());
    // The trunk's top piece is eight sixteenths wide: its bark is at 7.75,
    // and a nut is pressed into it by at most half a sixteenth.
    for (lo, hi) in &nuts {
        assert!(lo[1] >= 20.4 && hi[1] <= 21.0 + slack, "a nut hangs outside the upper half of its cell: {lo:?}..{hi:?}");
        assert!(lo[0] >= 7.75 - 0.5 * T - slack, "a nut is sunk into the bark of the trunk: {lo:?}");
        assert!(lo[0] <= 8.0, "a nut hangs away from the trunk: {lo:?}");
    }
    for nut in nuts.chunks(3) {
        let longest = |(lo, hi): &([f32; 3], [f32; 3])| (0..3).max_by(|&a, &b| (hi[a] - lo[a]).total_cmp(&(hi[b] - lo[b]))).unwrap();
        let mut axes: Vec<usize> = nut.iter().map(longest).collect();
        axes.sort_unstable();
        assert_eq!(axes, [0, 1, 2], "a nut's three boxes are not crossed on three axes, so it is a crate: {nut:?}");
    }
    // ...and the one in the hand.
    assert!(has_carried_model(BLOCK_COCONUT), "a coconut is carried as its icon");
    let (mut model, mut model_indices) = (Vec::new(), Vec::new());
    assert!(carried_model(BLOCK_COCONUT, &FaceLayers::empty_for_test(), &mut model, &mut model_indices));
    assert_eq!(model.len(), 3 * 24, "a carried coconut is not one nut");
    let (low, high) = extent(&model);
    assert!(low.min_element() >= -slack && high.max_element() <= 1.0 + slack, "a carried coconut leaves its cell: {low}..{high}");
}

#[test]
fn a_stem_of_kelp_is_one_ribbon_from_the_floor_to_its_top() {
    // **"ламинарии не связаны текстурой по вертикали".** Each cell of a
    // stem took its wander and its height from the cell, like a tuft:
    // the lengths stood aside from each other and stopped short of each
    // other. Every length of one stem is now the same two planes, each
    // starting at the height the one under it stops.
    use primitive_shared::types::{BLOCK_KELP, BLOCK_KELP_TOP, BLOCK_TALL_GRASS};
    for (x, z) in [(5, 5), (-3, 12), (100, -40), (7, 0)] {
        let lengths: Vec<[[[f32; 3]; 4]; 2]> = (31..=36)
            .map(|y| cross_planes([x, y, z], [x as f32, y as f32, z as f32], if y == 36 { BLOCK_KELP_TOP } else { BLOCK_KELP }))
            .collect();
        for pair in lengths.windows(2) {
            let (below, above) = (pair[0], pair[1]);
            for plane in 0..2 {
                for corner in 0..4 {
                    assert_eq!(
                        (below[plane][corner][0], below[plane][corner][2]),
                        (above[plane][corner][0], above[plane][corner][2]),
                        "the stem at {x},{z} steps aside between two lengths"
                    );
                }
                assert!(
                    (below[plane][2][1] - above[plane][0][1]).abs() < 1e-5,
                    "the stem at {x},{z} stops at {} and goes on at {}",
                    below[plane][2][1],
                    above[plane][0][1]
                );
            }
        }
    }
    // ...and a tuft of grass still wanders, which is what a meadow is.
    let (low, high) = (cross_planes([5, 31, 5], [5.0, 31.0, 5.0], BLOCK_TALL_GRASS), cross_planes([5, 32, 5], [5.0, 32.0, 5.0], BLOCK_TALL_GRASS));
    assert_ne!((low[0][0][0], low[0][0][2]), (high[0][0][0], high[0][0][2]), "two tufts stand in the same place");
}

#[test]
fn the_kelp_picture_runs_on_from_the_top_of_one_length_to_the_bottom_of_the_next() {
    // The planes meeting is half of a stem that reads as one; the other
    // half is the picture. A length's top row sits under the next
    // length's bottom row -- kelp's under kelp's, and kelp's under the
    // top's -- and every ribbon in one has to go on within a texel in
    // the other, or the seam is drawn into the texture.
    let opaque_row = |name: &str, row: u32| -> Vec<bool> {
        let path = format!("{}/../assets/textures/plants/{name}.png", env!("CARGO_MANIFEST_DIR"));
        let picture = image::open(&path).unwrap_or_else(|e| panic!("{path}: {e}")).to_rgba8();
        (0..picture.width()).map(|x| picture.get_pixel(x, row)[3] > 0).collect()
    };
    let runs_on = |top: &[bool], bottom: &[bool]| {
        let near = |row: &[bool], x: usize| (x.saturating_sub(1)..=(x + 1).min(row.len() - 1)).any(|i| row[i]);
        (0..top.len()).all(|x| (!top[x] || near(bottom, x)) && (!bottom[x] || near(top, x)))
    };
    let kelp_top_row = opaque_row("kelp", 0);
    assert!(kelp_top_row.iter().any(|&o| o), "the top row of kelp is empty");
    assert!(runs_on(&kelp_top_row, &opaque_row("kelp", 15)), "kelp does not run on into the kelp over it");
    assert!(runs_on(&kelp_top_row, &opaque_row("kelp_top", 15)), "kelp does not run on into the top of its stem");
}

#[test]
fn a_fish_trap_in_a_pool_holds_its_water_and_the_water_round_it_draws_no_wall() {
    // **"у ловушки для рыб проблемы с рендером под водой".** The trap is
    // solid to the rules (`types::BLOCK_FISH_TRAP`), so the water round it
    // drew a wall of surface on every face of it -- in the plane of the
    // wicker, blended over it -- and its own cell drew no water: from
    // under the river a basket of blue glass with air in it, and from
    // above a dry hole in the surface. See `trap_in_water`.
    use primitive_shared::types::BLOCK_FISH_TRAP;
    let pool = |x: i32, z: i32| (3..=7).contains(&x) && (3..=7).contains(&z);
    let out = mesh_of(&cache_of(|x, y, z| match y {
        _ if y < 10 => BLOCK_STONE,
        // One in the pool, and one dry on the ground beside it.
        10 if (x, z) == (5, 5) || (x, z) == (12, 12) => BLOCK_FISH_TRAP,
        10 if pool(x, z) => BLOCK_WATER,
        10 if x >= 10 => BLOCK_AIR,
        10 => BLOCK_STONE,
        _ => BLOCK_AIR,
    }));
    let quads_of = |range: &[u32]| -> Vec<Vec<[f32; 3]>> {
        range.chunks(6).map(|q| [q[0], q[1], q[2], q[5]].iter().map(|&i| out.vertices[i as usize].position).collect()).collect()
    };
    let span = |q: &Vec<[f32; 3]>, a: usize| {
        (q.iter().map(|c| c[a]).fold(f32::MAX, f32::min), q.iter().map(|c| c[a]).fold(f32::MIN, f32::max))
    };
    let within = |q: &Vec<[f32; 3]>, cx: f32, cz: f32| {
        let ((x0, x1), (z0, z1)) = (span(q, 0), span(q, 2));
        x0 > cx - 0.01 && x1 < cx + 1.01 && z0 > cz - 0.01 && z1 < cz + 1.01
    };
    let cutout = quads_of(&out.indices[out.solid_index_count as usize..out.sprite_end as usize]);
    for (cx, cz) in [(5.0, 5.0), (12.0, 12.0)] {
        assert!(
            cutout.iter().any(|q| within(q, cx, cz) && span(q, 1).0 > 10.99),
            "the wicker of the trap at {cx},{cz} is not drawn in the cutout pass"
        );
    }
    let blended = quads_of(&out.indices[out.sprite_end as usize..]);
    assert!(
        blended.iter().any(|q| {
            let (y0, y1) = span(q, 1);
            (y1 - y0).abs() < 1e-3 && y0 > 10.5 && y0 < 10.95 && within(q, 5.0, 5.0)
        }),
        "the trap in the pool holds no water: no surface over its cell"
    );
    assert!(!blended.iter().any(|q| within(q, 12.0, 12.0)), "the dry trap on the ground was filled with water");
    for q in &blended {
        let ((x0, x1), (y0, y1), (z0, z1)) = (span(q, 0), span(q, 1), span(q, 2));
        let wall_across_x = (x1 - x0).abs() < 1e-3 && (x0 - 5.0).abs().min((x0 - 6.0).abs()) < 1e-3 && z0 < 5.9 && z1 > 5.1;
        let wall_across_z = (z1 - z0).abs() < 1e-3 && (z0 - 5.0).abs().min((z0 - 6.0).abs()) < 1e-3 && x0 < 5.9 && x1 > 5.1;
        assert!(
            !((wall_across_x || wall_across_z) && y0 < 10.9 && y1 > 10.1),
            "a wall of water is drawn in the plane of the trap's wicker: {q:?}"
        );
    }
}

#[test]
fn a_slab_a_step_a_stool_a_lip_and_a_wall_in_a_pool_hold_its_water_and_stand_in_no_wall_of_it() {
    // **"проработать полностью воду: её стыки с переходами, плитами,
    // ступеньками и прочим".** Every one of these is solid to the flow, so
    // the pool round it drew a wall of surface in the plane of each of its
    // sides -- a pane standing over the slab's top, a basket round the
    // stool -- and its own cell drew no water: a dry square hole in the
    // pool over each. See `part_in_water`. A slab on dry ground beside the
    // pool is still dry.
    use primitive_shared::types::{faced, Facing, BLOCK_PLANK_STAIRS, BLOCK_STOOL, BLOCK_TILE_SLAB, WOOD_LOW_SHIFT};
    let wall = primitive_shared::types::BLOCK_DRY_STONE_WALL | (1 << WOOD_LOW_SHIFT);
    let pool = |x: i32, z: i32| (3..=9).contains(&x) && (3..=9).contains(&z);
    let parts: [((i32, i32), BlockId); 5] = [
        ((4, 4), BLOCK_TILE_SLAB),
        ((6, 4), faced(BLOCK_PLANK_STAIRS, Facing::East)),
        ((8, 4), BLOCK_STOOL),
        ((4, 6), primitive_shared::dig::lowered(BLOCK_STONE, 2)),
        ((6, 6), wall),
    ];
    let out = mesh_of(&cache_of(|x, y, z| match y {
        _ if y < 10 => BLOCK_STONE,
        10 if (x, z) == (12, 12) => BLOCK_TILE_SLAB,
        10 => match parts.iter().find(|(at, _)| *at == (x, z)) {
            Some(&(_, id)) => id,
            None if pool(x, z) => BLOCK_WATER,
            None if x >= 10 => BLOCK_AIR,
            None => BLOCK_STONE,
        },
        _ => BLOCK_AIR,
    }));
    let quads_of = |range: &[u32]| -> Vec<Vec<[f32; 3]>> {
        range.chunks(6).map(|q| [q[0], q[1], q[2], q[5]].iter().map(|&i| out.vertices[i as usize].position).collect()).collect()
    };
    let span = |q: &Vec<[f32; 3]>, a: usize| {
        (q.iter().map(|c| c[a]).fold(f32::MAX, f32::min), q.iter().map(|c| c[a]).fold(f32::MIN, f32::max))
    };
    let within = |q: &Vec<[f32; 3]>, cx: f32, cz: f32| {
        let ((x0, x1), (z0, z1)) = (span(q, 0), span(q, 2));
        x0 > cx - 0.01 && x1 < cx + 1.01 && z0 > cz - 0.01 && z1 < cz + 1.01
    };
    let blended = quads_of(&out.indices[out.sprite_end as usize..]);
    for &((x, z), id) in &parts {
        let (cx, cz) = (x as f32, z as f32);
        let name = primitive_shared::types::block_name(id);
        assert!(
            blended.iter().any(|q| {
                let (y0, y1) = span(q, 1);
                (y1 - y0).abs() < 1e-3 && y0 > 10.5 && y0 < 10.95 && within(q, cx, cz)
            }),
            "the {name} in the pool holds no water: no surface over its cell"
        );
        for q in &blended {
            let ((x0, x1), (y0, y1), (z0, z1)) = (span(q, 0), span(q, 1), span(q, 2));
            let across_x = (x1 - x0).abs() < 1e-3 && (x0 - cx).abs().min((x0 - cx - 1.0).abs()) < 1e-3 && z0 < cz + 0.9 && z1 > cz + 0.1;
            let across_z = (z1 - z0).abs() < 1e-3 && (z0 - cz).abs().min((z0 - cz - 1.0).abs()) < 1e-3 && x0 < cx + 0.9 && x1 > cx + 0.1;
            assert!(
                !((across_x || across_z) && y0 < 10.9 && y1 > 10.1),
                "a wall of water stands in the plane of the {name}'s side: {q:?}"
            );
        }
    }
    assert!(!blended.iter().any(|q| within(q, 12.0, 12.0)), "the dry slab on the ground was filled with water");
}

#[test]
fn a_floor_part_way_up_its_cell_is_drawn_holding_the_water_the_simulation_put_over_it_and_none_it_did_not() {
    // **"у воды проблема с рендером возле плавных переходов"**: a floor dug
    // half way down, a lip, a slab, was drawn full of the water round it
    // while the flow called it a wall -- so the eye saw water that had
    // reached a cell the water never entered. Told what the layer holds
    // (`held::floor`, `Neighbourhood::set_held`), it is drawn holding that,
    // at the level it stands at, and holding nothing where it holds nothing.
    use primitive_shared::dig::lowered;
    use primitive_shared::types::Chunk;
    let floor = lowered(BLOCK_STONE, 2); // its top four eighths up
    let pool = |x: i32, z: i32| (3..=9).contains(&x) && (3..=9).contains(&z);
    let in_the_pool = (5, 5); // holds three: level with the pool's seven
    let beside_the_pool = (10, 6); // the flow has put nothing in it yet
    let walled_in = (12, 12); // stone on every side, holding two
    let mut cache = cache_of(|x, y, z| match y {
        _ if y < 10 => BLOCK_STONE,
        10 if [in_the_pool, beside_the_pool, walled_in].contains(&(x, z)) => floor,
        10 if pool(x, z) => primitive_shared::fluid::with_depth(7),
        10 => BLOCK_STONE,
        _ => BLOCK_AIR,
    });
    let index = |(x, z): (i32, i32)| Chunk::index(x as usize, 10, z as usize) as u32;
    let mut held = vec![(index(in_the_pool), 3), (index(walled_in), 2)];
    held.sort_unstable();
    cache.set_held(held);
    let out = mesh_of(&cache);
    let quads_of = |range: &[u32]| -> Vec<Vec<[f32; 3]>> {
        range.chunks(6).map(|q| [q[0], q[1], q[2], q[5]].iter().map(|&i| out.vertices[i as usize].position).collect()).collect()
    };
    let span = |q: &Vec<[f32; 3]>, a: usize| {
        (q.iter().map(|c| c[a]).fold(f32::MAX, f32::min), q.iter().map(|c| c[a]).fold(f32::MIN, f32::max))
    };
    let within = |q: &Vec<[f32; 3]>, (x, z): (i32, i32)| {
        let ((x0, x1), (z0, z1)) = (span(q, 0), span(q, 2));
        x0 > x as f32 - 0.01 && x1 < x as f32 + 1.01 && z0 > z as f32 - 0.01 && z1 < z as f32 + 1.01
    };
    let surface = |q: &Vec<[f32; 3]>| {
        let (y0, y1) = span(q, 1);
        ((y1 - y0).abs() < 1e-3).then_some(y0)
    };
    let blended = quads_of(&out.indices[out.sprite_end as usize..]);
    let height = |eighths: f32| 10.0 + eighths / 8.0 * (1.0 - primitive_shared::fluid::SURFACE_DROP);
    for (cell, eighths) in [(in_the_pool, 7.0), (walled_in, 6.0)] {
        let tops: Vec<f32> = blended.iter().filter(|q| within(q, cell)).filter_map(surface).filter(|&y| y > 10.5).collect();
        assert!(!tops.is_empty(), "the floor at {cell:?} holds water and none is drawn over it");
        for y in tops {
            assert!(
                (y - height(eighths)).abs() < 0.01,
                "the water over the floor at {cell:?} is drawn at {y}, not at its level of {eighths} eighths ({})",
                height(eighths)
            );
        }
    }
    assert!(
        !blended.iter().any(|q| within(q, beside_the_pool) && surface(q).is_some_and(|y| y > 10.5)),
        "the floor beside the pool is drawn full of water the flow has not put in it"
    );
}

/// **«че за полоска»**: a flooded campfire in a pool, its ring's water level
/// with the pool round it or an eighth under it (the flow levels to within
/// one), is one surface with the pool -- no face of water drawn standing on
/// the edge of its cell, which from above is a dark bar across the pond at
/// the ring.
#[test]
fn a_flooded_fire_in_a_pool_is_one_surface_with_it_and_draws_no_wall_of_water_at_its_edge() {
    use primitive_shared::types::{burnt_out, Chunk, BLOCK_CAMPFIRE_LIT, BLOCK_STANDING_TORCH, BLOCK_WALL_TORCH};
    let ash = burnt_out(BLOCK_CAMPFIRE_LIT).expect("a lit campfire burns out");
    for (fire, ring_held) in [(ash, 8u8), (ash, 7), (BLOCK_STANDING_TORCH, 8), (BLOCK_WALL_TORCH, 7)] {
        let name = primitive_shared::types::block_name(fire);
        let pool = |x: i32, z: i32| (3..=9).contains(&x) && (3..=9).contains(&z);
        let at = (6, 6);
        let mut cache = cache_of(|x, y, z| match y {
            _ if y < 10 => BLOCK_STONE,
            10 if (x, z) == at => fire,
            10 if pool(x, z) => BLOCK_WATER,
            10 => BLOCK_STONE,
            _ => BLOCK_AIR,
        });
        cache.set_held(vec![(Chunk::index(at.0 as usize, 10, at.1 as usize) as u32, ring_held)]);
        let out = mesh_of(&cache);
        let quads: Vec<Vec<[f32; 3]>> = out.indices[out.sprite_end as usize..]
            .chunks(6)
            .map(|q| [q[0], q[1], q[2], q[5]].iter().map(|&i| out.vertices[i as usize].position).collect())
            .collect();
        let span = |q: &Vec<[f32; 3]>, a: usize| {
            (q.iter().map(|c| c[a]).fold(f32::MAX, f32::min), q.iter().map(|c| c[a]).fold(f32::MIN, f32::max))
        };
        // A face of water standing on one of the ring's four edges, above
        // the ring's own quarter.
        let walls: Vec<&Vec<[f32; 3]>> = quads
            .iter()
            .filter(|q| {
                let ((x0, x1), (y0, y1), (z0, z1)) = (span(q, 0), span(q, 1), span(q, 2));
                let on_x = (x1 - x0).abs() < 1e-3 && [at.0 as f32, at.0 as f32 + 1.0].iter().any(|e| (x0 - e).abs() < 1e-3);
                let on_z = (z1 - z0).abs() < 1e-3 && [at.1 as f32, at.1 as f32 + 1.0].iter().any(|e| (z0 - e).abs() < 1e-3);
                let beside = x0 > at.0 as f32 - 0.01 && x1 < at.0 as f32 + 1.01 && z0 > at.1 as f32 - 0.01 && z1 < at.1 as f32 + 1.01;
                (on_x || on_z) && beside && y1 > 10.3 && y1 - y0 > 1e-3
            })
            .collect();
        assert!(walls.is_empty(), "{name} holding {ring_held} in a full pool: a wall of water at its edge {walls:?}");
    }
}

/// **«че за полоска», as the scenario had it**: the pond poured into the
/// basin was still levelling when the picture was taken -- an eighth of a
/// film lying on the full pool over the near half of it -- and on the
/// campfire's row alone the film's edge stood as a pane of water, from the
/// pool's level up to the film's corner, on the near edge of the ring's
/// cell: a sharp dark bar one cell wide across the pond, seen through the
/// surface from above. Everywhere else along that edge the film slopes
/// down to the pool under the air beside it and draws no side
/// (`neighbour_surface`'s surface a level down); there the cell under the
/// air was the ring, which is not water by its id, and its water -- the
/// layer's (`Neighbourhood::floor_water`) -- was not asked. So the film's
/// corners stood over the ring's surface and its wall was drawn.
#[test]
fn a_film_levelling_on_a_pool_meets_a_flooded_fire_in_it_with_no_wall_of_water_at_the_rings_edge() {
    use primitive_shared::types::{burnt_out, Chunk, BLOCK_CAMPFIRE_LIT};
    let ash = burnt_out(BLOCK_CAMPFIRE_LIT).expect("a lit campfire burns out");
    let film = primitive_shared::fluid::with_depth(1);
    for ring_held in [8u8, 7] {
        let pool = |x: i32, z: i32| (3..=9).contains(&x) && (3..=9).contains(&z);
        let at = (6, 6);
        // The film over the pool's near half, up to the ring's row's edge.
        let mut cache = cache_of(|x, y, z| match y {
            _ if y < 10 => BLOCK_STONE,
            10 if (x, z) == at => ash,
            10 | 11 if !pool(x, z) => BLOCK_STONE,
            10 => BLOCK_WATER,
            11 if x < at.0 => film,
            _ => BLOCK_AIR,
        });
        cache.set_held(vec![(Chunk::index(at.0 as usize, 10, at.1 as usize) as u32, ring_held)]);
        let out = mesh_of(&cache);
        let quads: Vec<Vec<[f32; 3]>> = out.indices[out.sprite_end as usize..]
            .chunks(6)
            .map(|q| [q[0], q[1], q[2], q[4], q[5]].iter().map(|&i| out.vertices[i as usize].position).collect())
            .collect();
        let span = |q: &Vec<[f32; 3]>, a: usize| {
            (q.iter().map(|c| c[a]).fold(f32::MAX, f32::min), q.iter().map(|c| c[a]).fold(f32::MIN, f32::max))
        };
        let edge = at.0 as f32;
        let walls: Vec<&Vec<[f32; 3]>> = quads
            .iter()
            .filter(|q| {
                let ((x0, x1), (y0, y1), (z0, z1)) = (span(q, 0), span(q, 1), span(q, 2));
                (x1 - x0).abs() < 1e-3
                    && (x0 - edge).abs() < 1e-3
                    && z0 > at.1 as f32 - 0.01
                    && z1 < at.1 as f32 + 1.01
                    && y1 > 10.5
                    && y1 - y0 > 1e-3
            })
            .collect();
        assert!(walls.is_empty(), "a film beside a ring holding {ring_held}: a wall of water on the ring's edge {walls:?}");
        // ...and the surfaces round the ring's near corners are one sheet:
        // every lid that touches a corner puts it at the same height.
        for corner in [at.1 as f32, at.1 as f32 + 1.0] {
            let heights: Vec<f32> = quads
                .iter()
                .filter(|q| span(q, 0).1 - span(q, 0).0 > 0.5 && span(q, 2).1 - span(q, 2).0 > 0.5)
                .flatten()
                .filter(|c| (c[0] - edge).abs() < 1e-3 && (c[2] - corner).abs() < 1e-3 && c[1] > 10.5)
                .map(|c| c[1])
                .collect();
            assert!(heights.len() > 1, "nothing meets at the ring's corner ({edge}, {corner})");
            let (lo, hi) = heights.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &y| (lo.min(y), hi.max(y)));
            assert!(
                hi - lo < 1e-3,
                "the water round a ring holding {ring_held} meets its corner ({edge}, {corner}) at {heights:?}, not at one height"
            );
        }
    }
}

#[test]
fn a_drowned_snag_is_a_post_standing_in_its_pool_and_not_a_hole_in_it() {
    // **"болотные ветки не заполнены водой и вытесняют ее".** A snag's
    // foot is drowned wood (`types::BLOCK_DROWNED_BOUGH`): the post of
    // bark is drawn, the cell's own water is drawn round it with its
    // surface over it, and the water beside it draws no wall against it.
    use primitive_shared::types::{branch, drowned};
    let pool = |x: i32, z: i32| (3..=7).contains(&x) && (3..=7).contains(&z);
    let out = mesh_of(&cache_of(|x, y, z| match y {
        _ if y < 10 => BLOCK_STONE,
        10 if (x, z) == (5, 5) => drowned(branch(12)),
        10 if pool(x, z) => BLOCK_WATER,
        10 => BLOCK_STONE,
        11 if (x, z) == (5, 5) => branch(8),
        _ => BLOCK_AIR,
    }));
    // The post runs from its foot on the stone to the dry piece over it,
    // so its corners are at the floor of the water cell, inside the snag's
    // column and off the cell's edges -- which nothing else there has.
    let solid = &out.indices[..out.solid_index_count as usize];
    assert!(
        solid.iter().any(|&i| {
            let p = out.vertices[i as usize].position;
            p[0] > 5.05 && p[0] < 5.95 && p[2] > 5.05 && p[2] < 5.95 && (p[1] - 10.0).abs() < 0.01
        }),
        "no bark is drawn in the water"
    );
    let blended = &out.indices[out.sprite_end as usize..];
    let quads: Vec<Vec<[f32; 3]>> = blended
        .chunks(6)
        .map(|q| [q[0], q[1], q[2], q[5]].iter().map(|&i| out.vertices[i as usize].position).collect())
        .collect();
    let span = |q: &Vec<[f32; 3]>, a: usize| {
        (q.iter().map(|c| c[a]).fold(f32::MAX, f32::min), q.iter().map(|c| c[a]).fold(f32::MIN, f32::max))
    };
    assert!(
        quads.iter().any(|q| {
            let ((x0, x1), (y0, y1), (z0, z1)) = (span(q, 0), span(q, 1), span(q, 2));
            (y1 - y0).abs() < 1e-3 && y0 > 10.5 && x0 <= 5.5 && x1 >= 5.5 && z0 <= 5.5 && z1 >= 5.5
        }),
        "the pool has no surface over the snag"
    );
    for q in &quads {
        let ((x0, x1), (y0, y1), (z0, z1)) = (span(q, 0), span(q, 1), span(q, 2));
        let wall_across_x = (x1 - x0).abs() < 1e-3 && (x0 - 5.0).abs().min((x0 - 6.0).abs()) < 1e-3 && z0 < 5.9 && z1 > 5.1;
        let wall_across_z = (z1 - z0).abs() < 1e-3 && (z0 - 5.0).abs().min((z0 - 6.0).abs()) < 1e-3 && x0 < 5.9 && x1 > 5.1;
        assert!(
            !((wall_across_x || wall_across_z) && y0 < 10.9 && y1 > 10.1),
            "the water beside the snag draws a wall against it: {q:?}"
        );
    }
}

#[test]
fn water_faces_go_to_the_transparent_half_and_stone_to_the_opaque_one() {
    // A stone floor with a layer of water on it. The water's top
    // face must not be drawn in the opaque pass -- that is exactly
    // what made lakes look like solid slabs.
    let out = mesh_of(&cache_of(|_, y, _| match y {
        0..=3 => BLOCK_STONE,
        4 => BLOCK_WATER,
        _ => BLOCK_AIR,
    }));

    assert!(out.solid_index_count > 0, "the stone should be solid");
    assert!(
        (out.indices.len() as u32) > out.sprite_end,
        "the water surface should have landed in the blended range"
    );
}

/// **The pass split is an index range and nothing else**, so the
/// range has to be exact.
///
/// `render` draws `[0..solid)` opaque, `[solid..sprite_end)` as
/// cutouts -- both writing depth -- and `[sprite_end..)` blended
/// with depth writes off and back faces kept. A water face that
/// landed in either of the first two would be drawn opaque *and*
/// would write depth, which is a lake as a slab of poured concrete
/// with the world under it cut away; a leaf that landed in the last
/// would stop writing depth and start compositing, which is a
/// canopy that shows the trunk through itself in whatever order the
/// chunks happened to be drawn.
///
/// The test beside this one counts how many vertices carry the flag
/// and neither of those faults changes that count. This walks the
/// indices, which is the thing the draw calls actually use.
#[test]
fn every_index_in_the_blended_range_points_at_water_and_none_outside_it_does() {
    // All four buckets at once: stone, a lid of water on it, a
    // canopy over that and a tuft standing in the open. A scene
    // with an empty bucket proves nothing about the boundary
    // between it and the next.
    let out = mesh_of(&cache_of(|x, y, z| match y {
        0..=3 => BLOCK_STONE,
        4 => BLOCK_WATER,
        5 if (x + z) % 3 == 0 => BLOCK_LEAVES,
        _ => BLOCK_AIR,
    }));
    assert!(out.solid_index_count > 0, "no stone in the scene");
    assert!(out.leaf_end > out.solid_index_count, "no leaves in the scene");
    assert!(
        (out.indices.len() as u32) > out.sprite_end,
        "no water in the scene"
    );

    let translucent =
        |index: &u32| out.vertices[*index as usize].light() & TRANSLUCENT_BIT != 0;
    assert!(
        out.indices[..out.sprite_end as usize].iter().all(|i| !translucent(i)),
        "a water face was drawn by a depth-writing pass"
    );
    assert!(
        out.indices[out.sprite_end as usize..].iter().all(translucent),
        "something that is not water was drawn by the blended pass"
    );
}

#[test]
fn a_chunk_with_no_water_and_no_leaves_is_all_one_range() {
    let out = mesh_of(&cache_of(|_, y, _| if y < 4 { BLOCK_STONE } else { BLOCK_AIR }));
    assert!(out.solid_index_count > 0);
    assert_eq!(
        out.solid_index_count as usize,
        out.indices.len(),
        "solid terrain must not pay for the other two passes"
    );
    assert_eq!(out.sprite_end, out.solid_index_count);
}

#[test]
fn leaves_go_to_the_cutout_range_and_nothing_else_does() {
    // They are a cutout, not a blend: they keep writing depth and
    // need no sorting. But their shader discards, and a shader that
    // can discard costs the GPU early depth rejection for every draw
    // using it -- so they are kept out of the solid range, where the
    // bulk of the triangles are.
    let out = mesh_of(&cache_of(|_, y, _| match y {
        0..=3 => BLOCK_STONE,
        4 => BLOCK_LEAVES,
        _ => BLOCK_AIR,
    }));
    assert!(out.solid_index_count > 0, "the stone should be solid");
    assert!(
        out.sprite_end > out.solid_index_count,
        "the leaves should have their own range"
    );
    assert_eq!(
        out.sprite_end as usize,
        out.indices.len(),
        "there is no water here, so nothing follows the cutout range"
    );
}

#[test]
fn the_three_ranges_are_ordered_and_cover_every_index() {
    // The renderer draws `0..solid`, `solid..sprite_end` and
    // `cutout_end..len`. If those ever stopped being ordered and
    // contiguous, triangles would be drawn twice or not at all.
    let out = mesh_of(&cache_of(|_, y, _| match y {
        0..=3 => BLOCK_STONE,
        4 => BLOCK_LEAVES,
        5 => BLOCK_WATER,
        _ => BLOCK_AIR,
    }));
    assert!(out.solid_index_count <= out.sprite_end);
    assert!(out.sprite_end as usize <= out.indices.len());
    assert!(out.solid_index_count > 0);
    assert!(out.sprite_end > out.solid_index_count, "leaves missing");
    assert!(
        (out.indices.len() as u32) > out.sprite_end,
        "water missing"
    );
    // Every index is a real vertex, whichever range it is in.
    let vertices = out.vertices.len() as u32;
    assert!(out.indices.iter().all(|i| *i < vertices));
}

#[test]
fn only_water_vertices_carry_the_translucent_flag() {
    let out = mesh_of(&cache_of(|_, y, _| match y {
        0..=3 => BLOCK_STONE,
        4 => BLOCK_WATER,
        _ => BLOCK_AIR,
    }));
    let flagged = out
        .vertices
        .iter()
        .filter(|v| v.light() & TRANSLUCENT_BIT != 0)
        .count();
    assert!(flagged > 0, "water should be flagged");
    assert!(flagged < out.vertices.len(), "stone should not be");
}

/// What the depth count costs the mesher, on the worst chunk there
/// is for it: a full column of ocean.
///
/// ```text
/// cargo test -p primitive_client --release --lib
///     what_the_water_depth_scan_costs -- --ignored --nocapture
/// ```
///
/// Here rather than in a comment, because the in-game counter
/// cannot answer it: three identical world loads reported
/// `mesh_time/s` of 4.5, 10.8 and 8.1 ms, which is a spread far
/// wider than anything this could add. A number that noisy is not a
/// measurement, and "it is surely cheap" is not one either.
#[test]
#[ignore]
fn what_the_water_depth_scan_costs() {
    // Sixteen blocks of water over stone: every column is liquid to
    // the top, so every surface cell pays the full walk down.
    let cache = cache_of(|_, y, _| match y {
        0..=3 => BLOCK_STONE,
        4..=19 => BLOCK_WATER,
        _ => BLOCK_AIR,
    });
    // The *minimum* of many runs rather than the mean. A mean on
    // this machine wanders by a fifth of a millisecond between
    // identical runs -- which is the whole size of what is being
    // measured -- because the mean includes every scheduler
    // interruption. The fastest run is the one where nothing else
    // happened, and that is the number a change moves.
    let rounds = 400;
    let mut best = f64::MAX;
    let mut vertices = 0usize;
    for _ in 0..rounds {
        let start = std::time::Instant::now();
        let out = mesh_of(&cache);
        best = best.min(start.elapsed().as_secs_f64() * 1000.0);
        vertices = out.vertices.len();
    }
    println!("ocean chunk: {best:.3} ms per mesh, {vertices} vertices");
}

/// **A water face has to say how much water is under it**, or the
/// sea cannot close over its own bed.
///
/// The bug: `WATER_ALPHA` was one constant applied to every water
/// fragment in the world, so ten blocks of ocean hid what lay under
/// them exactly as poorly as a one-block puddle. Skylight loses
/// three levels per block of water, so a shelving sea bed comes out
/// in hard brightness terraces -- and through a fixed 28% window
/// those terraces read, from a beach, as light dots and short
/// horizontal dashes strewn over dark blue water. Measured on the
/// headland of world `12345`: 142 levels of luminance above the
/// water's own median, against 14 with the bed taken away
/// altogether.
///
/// This checks the number the shader needs, at its source. It is
/// the *depth of the column*, counted from the face's own cell
/// downward -- not the height of the water, not the distance to the
/// bed measured from the surface of the sea.
/// The top corners of the water surface, as `(x, z, y)` for every
/// vertex of a translucent +Y face.
fn surface_corners(out: &MeshBuffers) -> Vec<(f32, f32, f32)> {
    out.vertices
        .iter()
        .filter(|v| v.light() & TRANSLUCENT_BIT != 0 && (v.light() >> 10) & 7 == 0)
        .map(|v| (v.position[0], v.position[2], v.position[1]))
        .collect()
}

/// A shallow cell beside a full one slopes between them: the corners
/// they share sit at the mean of the two heights, and the corners
/// each has to itself sit at its own.
///
/// This is what lets every depth be drawn at its own height without
/// the step-with-a-wall that once forced them all to one: two cells
/// compute a shared corner from the same four cells, so they meet.
#[test]
fn a_shallow_cell_beside_a_full_one_slopes_between_them() {
    use primitive_shared::fluid::{surface_height, with_depth};
    let shallow = with_depth(2);
    let out = mesh_of(&cache_of(move |x, y, z| match (x, y, z) {
        (_, 0..=3, _) => BLOCK_STONE,
        (8, 4, 8) => BLOCK_WATER,
        (9, 4, 8) => shallow,
        _ => BLOCK_AIR,
    }));
    let full = 4.0 + surface_height(BLOCK_WATER);
    let low = 4.0 + surface_height(shallow);
    let between = (full + low) / 2.0;
    let corners = surface_corners(&out);
    assert_eq!(corners.len(), 8, "two water tops, four corners each");
    for (x, _, y) in corners {
        let expected = if x == 8.0 {
            full
        } else if x == 9.0 {
            between
        } else {
            low
        };
        assert!(
            (y - expected).abs() < 1e-5,
            "corner at x={x} drawn at {y}, expected {expected}"
        );
    }
}

/// **Water across the joint of two walls is another body**: a full pool and
/// a film of swamp water diagonally apart, with a whole block on both cells
/// beside them, each keep their own height at the corner they share. The
/// film's corner there was the average of the two -- a spike of water
/// climbing into the corner against both walls, "наливается в углы через
/// стены" -- for water the flow can never move across an edge.
///
/// And with either wall gone they are joined face to face through the gap,
/// one body again, and the corner is their average as it always was.
#[test]
fn a_film_across_the_joint_of_two_walls_keeps_its_own_height_at_the_corner_the_pool_shares() {
    use primitive_shared::fluid::{surface_height, with_depth};
    let film = with_depth(1);
    for wall in [BLOCK_STONE, primitive_shared::types::BLOCK_PLANKS] {
        for (fx, fz) in [(9, 9), (7, 9), (9, 7), (7, 7)] {
            for joined in [false, true] {
                let out = mesh_of(&cache_of(move |x, y, z| match (x, y, z) {
                    (_, 0..=3, _) => BLOCK_STONE,
                    (8, 4, 8) => BLOCK_WATER,
                    (x, 4, z) if (x, z) == (fx, fz) => film,
                    (x, 4, 8) if x == fx => wall,
                    (8, 4, z) if z == fz && !joined => wall,
                    _ => BLOCK_AIR,
                }));
                let full = 4.0 + surface_height(BLOCK_WATER);
                let low = 4.0 + surface_height(film);
                // The corner both cells touch, between them.
                let (jx, jz) = ((fx + 8 + 1) as f32 / 2.0, (fz + 8 + 1) as f32 / 2.0);
                let at_joint: Vec<f32> = surface_corners(&out)
                    .into_iter()
                    .filter(|&(x, z, _)| (x - jx).abs() < 1e-5 && (z - jz).abs() < 1e-5)
                    .map(|(_, _, y)| y)
                    .collect();
                let name = primitive_shared::types::block_name(wall);
                if joined {
                    assert!(
                        at_joint.iter().all(|&y| (y - (full + low) / 2.0).abs() < 1e-5),
                        "{name}, film at ({fx}, {fz}), one wall: the two joined by the gap do not meet at their mean: {at_joint:?}"
                    );
                } else {
                    assert_eq!(at_joint.len(), 2, "{name}, film at ({fx}, {fz}): the pool and the film each have one corner at the joint");
                    assert!(
                        at_joint.iter().any(|&y| (y - full).abs() < 1e-5) && at_joint.iter().any(|&y| (y - low).abs() < 1e-5),
                        "{name}, film at ({fx}, {fz}): across the joint of two walls the pool's corner ({full}) and the film's ({low}) were drawn at {at_joint:?}"
                    );
                }
            }
        }
    }
}

/// A sea is nothing but full cells, and it has not moved: every
/// corner of its surface is exactly where it was before depths were
/// drawn.
#[test]
fn a_sea_of_full_cells_is_still_flat_at_the_old_height() {
    let out = mesh_of(&cache_of(|_, y, _| match y {
        0..=3 => BLOCK_STONE,
        4..=6 => BLOCK_WATER,
        _ => BLOCK_AIR,
    }));
    let expected = 6.0 + (1.0 - primitive_shared::fluid::SURFACE_DROP);
    let corners = surface_corners(&out);
    assert!(!corners.is_empty());
    for (x, z, y) in corners {
        assert!((y - expected).abs() < 1e-6, "sea corner at ({x}, {z}) drawn at {y}");
    }
}

/// A spill an eighth deep is a film, and the cell it sits in reads
/// as wadeable rather than swimmable to everything that asks.
#[test]
fn the_thin_end_of_a_spill_is_drawn_thin_and_waded_not_swum() {
    use primitive_shared::fluid::{covers, surface_height, with_depth};
    let film = with_depth(1);
    assert!(surface_height(film) < 0.2, "one eighth should be ankle deep");
    assert!(covers(film, 0.05), "...but still water at the floor");
    assert!(!covers(film, 0.5), "...and not at the knee");
    let out = mesh_of(&cache_of(move |x, y, z| match (x, y, z) {
        (_, 0..=3, _) => BLOCK_STONE,
        (8, 4, 8) => film,
        _ => BLOCK_AIR,
    }));
    for (_, _, y) in surface_corners(&out) {
        assert!((y - (4.0 + surface_height(film))).abs() < 1e-6);
    }
}

/// A carcass is drawn as the animal lying on its side: more than a
/// box, resting on the ground, no taller than the animal is wide,
/// and no more than a body's length from its cell.
#[test]
fn a_carcass_is_the_animal_lying_on_its_side_and_not_a_box() {
    use primitive_shared::animals::Species;
    use primitive_shared::types::BLOCK_CARCASS_DEER;
    let out = mesh_of(&cache_of(|x, y, z| match (x, y, z) {
        (_, 0..=3, _) => BLOCK_STONE,
        (8, 4, 8) => BLOCK_CARCASS_DEER,
        _ => BLOCK_AIR,
    }));
    // Everything above the stone floor is the carcass.
    let body: Vec<[f32; 3]> =
        out.vertices.iter().map(|v| v.position).filter(|p| p[1] > 4.0 + 1e-6).collect();
    assert!(body.len() > 24, "a carcass of {} vertices is a box", body.len());
    let low = body.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
    let high = body.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
    assert!(low > 4.0 && low < 4.05, "the carcass floats or sinks: lowest point {low}");
    let half = crate::logic::animal_model::half_extents(Species::Deer);
    let standing = 2.0 * half.y;
    let width = 2.0 * half.x;
    assert!(high - low < standing, "the carcass stands: {} tall", high - low);
    assert!(
        (high - low - width).abs() < 0.1,
        "on its side it should be {width} tall, is {}",
        high - low
    );
    for p in &body {
        assert!(
            (p[0] - 8.5).abs() < half.z + 0.6 && (p[2] - 8.5).abs() < half.z + 0.6,
            "a part lies at {p:?}"
        );
    }
}

/// The ground under a carcass is still drawn: the carcass covers
/// nothing, so the floor's top face is emitted as if the cell were
/// air. A carcass that hid it left a hole with the sky in it.
#[test]
fn the_ground_under_a_carcass_is_still_drawn() {
    use primitive_shared::types::BLOCK_CARCASS_BOAR;
    let out = mesh_of(&cache_of(|x, y, z| match (x, y, z) {
        (_, 0..=3, _) => BLOCK_STONE,
        (8, 4, 8) => BLOCK_CARCASS_BOAR,
        _ => BLOCK_AIR,
    }));
    // The floor is one flat sheet: if the cell under the carcass had
    // been left out, the sheet would have a hole in it and the four
    // corners of that hole would be vertices of the +Y faces around
    // it. A whole floor has no vertex at any of them.
    let hole_corners = [(8.0, 8.0), (9.0, 8.0), (8.0, 9.0), (9.0, 9.0)];
    let floor_vertex_at = |x: f32, z: f32| {
        out.vertices.iter().any(|v| {
            (v.light() >> 10) & 7 == 0
                && (v.position[1] - 4.0).abs() < 1e-6
                && (v.position[0] - x).abs() < 1e-6
                && (v.position[2] - z).abs() < 1e-6
        })
    };
    for (x, z) in hole_corners {
        assert!(
            !floor_vertex_at(x, z),
            "the floor has a corner at ({x}, {z}): a hole under the carcass, with the sky in it"
        );
    }
}

/// Once the skin is off, a carcass wears flesh: the picture changes
/// with the stage, so a player can see how far the butchering got.
#[test]
fn a_skinned_carcass_shows_flesh_and_not_fur() {
    use primitive_shared::animals::{carcass_at_stage, Species};
    let whole = mesh_of(&cache_of(|x, y, z| match (x, y, z) {
        (_, 0..=3, _) => BLOCK_STONE,
        (8, 4, 8) => carcass_at_stage(Species::Boar, 0),
        _ => BLOCK_AIR,
    }));
    let skinned = mesh_of(&cache_of(|x, y, z| match (x, y, z) {
        (_, 0..=3, _) => BLOCK_STONE,
        (8, 4, 8) => carcass_at_stage(Species::Boar, 1),
        _ => BLOCK_AIR,
    }));
    let layers = |m: &MeshBuffers| -> std::collections::BTreeSet<u32> {
        m.vertices.iter().filter(|v| v.position[1] > 4.0 + 1e-6).map(|v| v.tex_layer()).collect()
    };
    assert_eq!(whole.vertices.len(), skinned.vertices.len(), "the same animal, differently dressed");
    assert_ne!(layers(&whole), layers(&skinned), "skinning changed nothing on screen");
    assert_eq!(layers(&skinned).len(), 1, "flesh is one picture all over");
}

#[test]
fn a_water_face_carries_the_depth_of_its_own_column() {
    for depth in [1usize, 2, 5, 9] {
        let floor = 4;
        let out = mesh_of(&cache_of(move |_, y, _| {
            if (y as usize) < floor {
                BLOCK_STONE
            } else if (y as usize) < floor + depth {
                BLOCK_WATER
            } else {
                BLOCK_AIR
            }
        }));
        // A flat sea has no sides, so every face here is a lid.
        let depths: std::collections::BTreeSet<u32> = out
            .vertices
            .iter()
            .filter(|v| v.light() & TRANSLUCENT_BIT != 0)
            .map(|v| v.water().1)
            .collect();
        assert_eq!(
            depths,
            [depth as u32].into_iter().collect(),
            "every water face of a {depth}-deep sea should say {depth}"
        );
    }
}

/// **The two words do not trespass on each other.**
///
/// A face of water reads the coordinate word its own way
/// (`WATER_CLIMATE_SHIFT`) and leaves the tint byte alone; everything
/// else reads the byte and leaves the water's bits alone. Said out
/// loud here, because the day somebody gives glass or ice the
/// translucent bit is the day one of those stops being true by
/// accident -- and the symptom would be a pane of glass wearing a
/// sea's colour, or a lake wearing a leaf's.
#[test]
fn nothing_but_water_reads_the_coordinate_word_as_water() {
    let out = mesh_of(&cache_of(|_, y, _| match y {
        0..=3 => BLOCK_STONE,
        4 => BLOCK_WATER,
        5 => BLOCK_LEAVES,
        _ => BLOCK_AIR,
    }));
    let mut water = 0;
    for v in &out.vertices {
        if v.light() & TRANSLUCENT_BIT == 0 {
            continue;
        }
        water += 1;
        let (climate, depth) = v.water();
        assert!(depth <= MAX_WATER_DEPTH, "a water face said its depth was {depth}");
        assert!(climate <= WATER_CLIMATE_MASK);
        assert_eq!(v.tint(), 0, "a face of water wrote a tint byte as well");
        assert_eq!(v.uv & FINE_UV_BIT, 0, "a face of water claimed a fine coordinate");
    }
    assert!(water > 0, "the fixture drew no water");
    // ...and the opaque world still uses the byte for what it
    // always did: a leaf is tinted, and a tint is not a climate.
    assert!(out
        .vertices
        .iter()
        .any(|v| v.light() & TRANSLUCENT_BIT == 0 && v.tint() > 0));
}

#[test]
fn the_flag_does_not_corrupt_the_light_fields_it_sits_next_to() {
    // It shares a word with sky/block light, AO and the face index.
    let packed = pack_light(15, 15, 3, 5) | TRANSLUCENT_BIT;
    assert_eq!(packed & 0xF, 15);
    assert_eq!((packed >> 4) & 0xF, 15);
    assert_eq!((packed >> 8) & 0x3, 3);
    assert_eq!((packed >> 10) & 0x7, 5);
    assert_ne!(packed & TRANSLUCENT_BIT, 0);
}

#[test]
fn every_index_addresses_a_real_vertex() {
    // The two index lists are built against one shared vertex buffer
    // and concatenated; an off-by-one there would be a GPU crash,
    // not a wrong pixel.
    let out = mesh_of(&cache_of(|_, y, _| match y {
        0..=3 => BLOCK_STONE,
        4 => BLOCK_WATER,
        _ => BLOCK_AIR,
    }));
    let count = out.vertices.len() as u32;
    assert!(out.indices.iter().all(|&i| i < count));
    assert_eq!(out.indices.len() % 3, 0, "triangles come in threes");
    assert_eq!(out.solid_index_count % 3, 0, "each split must be on a triangle boundary");
    assert_eq!(out.sprite_end % 3, 0);
    let _ = CHUNK_VOLUME;
}

#[test]
fn a_wild_hive_is_drawn_against_the_bark_it_hangs_on() {
    // **"Улей не прикреплён к дереву."** A hive lives in the air cell
    // beside a trunk and is half a cell of comb inside it
    // (`types::hive_side`), so which half decides whether it is stuck to
    // the tree or hanging a hand's width off it. The mesher wrote the comb
    // into the half *away* from the side the bits name: from either flank
    // there was sky between comb and bark, and the collider
    // (`geometry::block_box`) had it in the same wrong place.
    //
    // Checked on what is emitted, with the trunk in the neighbourhood, for
    // every side a hive can grow on: the drawn comb has to reach the plane
    // it shares with the trunk, and it has to be inside the box a climbing
    // player is stopped by.
    use primitive_shared::types::{hive_against, Facing, BLOCK_LOG};
    // **Every shape a hive takes** (`bees::HiveShape`): the shape is
    // chosen by the cell, so the trunk is moved about the chunk until all
    // four have been drawn and held to the same two rules.
    let mut shapes = std::collections::HashSet::new();
    let slack = BITE * T + 1e-4;
    for trunk in [(8, 6, 8), (5, 6, 11), (11, 7, 4), (4, 5, 4), (12, 6, 12), (7, 8, 3)] {
        for (dx, dz, toward_trunk) in [
            (1i32, 0i32, Facing::West),
            (-1, 0, Facing::East),
            (0, 1, Facing::North),
            (0, -1, Facing::South),
        ] {
            let at = (trunk.0 + dx, trunk.1, trunk.2 + dz);
            let hive = hive_against(
                primitive_shared::bees::hive_holding(primitive_shared::bees::HIVE_FULL),
                toward_trunk,
            );
            let mesh = mesh_of(&cache_of(|x, y, z| {
                if (x, y, z) == at {
                    hive
                } else if (x, z) == (trunk.0, trunk.2) && (1..=10).contains(&y) {
                    BLOCK_LOG
                } else {
                    BLOCK_AIR
                }
            }));
            assert!(!mesh.vertices.is_empty(), "a hive on a {toward_trunk:?} trunk drew nothing");
            // The trunk is cubes on its own cells, so everything drawn inside
            // the hive's cell is comb.
            let comb: Vec<_> = mesh
                .vertices
                .iter()
                .filter(|v| {
                    v.position[0] >= at.0 as f32 - slack
                        && v.position[0] <= at.0 as f32 + 1.0 + slack
                        && v.position[2] >= at.2 as f32 - slack
                        && v.position[2] <= at.2 as f32 + 1.0 + slack
                        && v.position[1] >= at.1 as f32 - slack
                        && v.position[1] <= at.1 as f32 + 1.0 + slack
                })
                .collect();
            assert!(!comb.is_empty(), "nothing was drawn in the hive's own cell");
            let (min, max) = primitive_shared::geometry::block_box(hive, at.0, at.1, at.2)
                .expect("a hive is collided");
            for v in &comb {
                for axis in 0..3 {
                    assert!(
                        v.position[axis] >= min[axis] - slack && v.position[axis] <= max[axis] + slack,
                        "a hive on a {toward_trunk:?} trunk is drawn at {:?}, outside {min:?}..{max:?}",
                        v.position
                    );
                }
            }
            // ...and it touches the bark: the wall it shares with the trunk is
            // the wall the comb reaches. The trunk is one step back from the
            // hive's cell, so that plane is the hive cell's near wall.
            let (axis, step, cell) = if dx != 0 { (0, dx, at.0) } else { (2, dz, at.2) };
            let shared = if step > 0 { cell as f32 } else { cell as f32 + 1.0 };
            let lo = comb.iter().fold(f32::MAX, |a, v| a.min(v.position[axis]));
            let hi = comb.iter().fold(f32::MIN, |a, v| a.max(v.position[axis]));
            let touching = if step > 0 { lo } else { hi };
            assert!(
                (touching - shared).abs() <= slack,
                "a hive on a {toward_trunk:?} trunk is drawn {lo}..{hi} and the bark is at {shared}"
            );
            shapes.insert(format!("{:?}", primitive_shared::bees::hive_shape(at.0, at.1, at.2)));
        }
    }
    assert_eq!(shapes.len(), 4, "only {shapes:?} were drawn");
}

#[test]
fn a_wild_hive_on_a_thinning_bough_reaches_the_bark_at_its_own_height() {
    // **"Улей как будто прикреплён к первому слою дерева, остальные
    // игнорируются."** A planet's tree is a bough that narrows as it
    // rises (`types::branch_width`), and the hive five cells up was
    // drawn against its cell's wall -- where the bark of the thick foot
    // of the tree would be -- with two or three sixteenths of daylight
    // between the comb and the narrower bough it hangs on. For every
    // width a bough is and every side, the comb's back has to stand on
    // the bark's plane.
    use primitive_shared::types::{hive_against, Facing, BLOCK_BOUGH, VARIANT_SHIFT};
    const TRUNK: (i32, i32, i32) = (8, 6, 8);
    let slack = 2.0 * BITE * T + 1e-4;
    for step in 1..=3u16 {
        let bough = BLOCK_BOUGH | (step << VARIANT_SHIFT);
        let width = f32::from(primitive_shared::types::branch_width(bough).expect("a bough has a width"));
        for (dx, dz, toward_trunk) in [
            (1i32, 0i32, Facing::West),
            (-1, 0, Facing::East),
            (0, 1, Facing::North),
            (0, -1, Facing::South),
        ] {
            let at = (TRUNK.0 + dx, TRUNK.1, TRUNK.2 + dz);
            let hive = hive_against(primitive_shared::bees::hive_holding(primitive_shared::bees::HIVE_FULL), toward_trunk);
            let world = |with_hive: bool| {
                mesh_of(&cache_of(|x, y, z| {
                    if with_hive && (x, y, z) == at {
                        hive
                    } else if (x, z) == (TRUNK.0, TRUNK.2) && (1..=8).contains(&y) {
                        bough
                    } else {
                        BLOCK_AIR
                    }
                }))
            };
            // The comb is what the hive adds to the tree's own mesh.
            let bare: std::collections::HashSet<[u32; 3]> =
                world(false).vertices.iter().map(|v| v.position.map(f32::to_bits)).collect();
            let comb: Vec<[f32; 3]> = world(true)
                .vertices
                .iter()
                .map(|v| v.position)
                .filter(|p| !bare.contains(&p.map(f32::to_bits)))
                .collect();
            assert!(!comb.is_empty(), "a hive on a {toward_trunk:?} bough drew nothing");
            let (axis, sign, trunk) = if dx != 0 { (0, dx, TRUNK.0) } else { (2, dz, TRUNK.2) };
            // The bark facing the hive: half the bough's width out of the
            // middle of the trunk's cell, toward the hive.
            let bark = trunk as f32 + 0.5 + sign as f32 * width / 32.0;
            let back = if sign > 0 {
                comb.iter().fold(f32::MAX, |a, p| a.min(p[axis]))
            } else {
                comb.iter().fold(f32::MIN, |a, p| a.max(p[axis]))
            };
            assert!(
                (back - bark).abs() <= slack,
                "a hive on a {width}-wide bough toward {toward_trunk:?} stops at {back}, and the bark is at {bark}"
            );
        }
    }
}

#[test]
fn clearing_resets_the_split_too() {
    // The buffers are pooled and reused; a stale opaque count would
    // draw the previous chunk's water as this chunk's stone.
    let mut out = mesh_of(&cache_of(|_, y, _| if y == 4 { BLOCK_WATER } else { BLOCK_AIR }));
    assert!(!out.indices.is_empty());
    out.clear();
    assert_eq!(out.solid_index_count, 0);
    assert_eq!(out.sprite_end, 0);
    assert!(out.indices.is_empty() && out.vertices.is_empty());
}
