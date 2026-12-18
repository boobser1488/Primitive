//! **A block cut short is closed from every side, whatever stands beside
//! it.** "У блоков и слоёв большая проблема с рендером: когда рядом с полным
//! стоит срезанный по горизонтали, у него ломается текстура и он становится
//! прозрачным с той стороны, где другой блок."
//!
//! Every test here asks one question of the mesher's real output: for each
//! point of the surface a player could look at -- the outside of the solid the
//! cells make together, where it is not inside another of them -- does a ray
//! from just in front of it stop on a drawn face, there, facing the eye? A face
//! culled where its neighbour does not cover it is a ray that goes on into the
//! block and out of the other side, which is the hole the player saw.
//!
//! Cases are pairs and stacks: a part block beside a whole one and the other
//! way round, two part blocks of different heights, one beside water, one
//! under a whole block, one bitten from the side with a block set against the
//! cut, one bitten from below on a floor, a turf lip, a layer of snow.

use super::transparency_tests::{cache_of, mesh_of};
use super::*;
use primitive_shared::dig::{self, next_bite, Side};
use primitive_shared::types::{BLOCK_GRASS, BLOCK_SNOW, BLOCK_STONE, BLOCK_WATER};

const C: (i32, i32, i32) = (8, 4, 8);

/// The box a block stands in, in its cell's units, as far as sight is
/// concerned: what is left of a bitten one, the depth of a layer, the whole
/// cell for anything that hides it, nothing for air and water.
fn solid_box(id: BlockId) -> Option<([f32; 3], [f32; 3])> {
    if let Some(part) = dig::part_box(id) {
        return Some(part);
    }
    match cover_of(id) {
        0 => None,
        FULL_COVER => Some(([0.0; 3], [1.0; 3])),
        layers => Some(([0.0; 3], [1.0, f32::from(layers) / f32::from(FULL_COVER), 1.0])),
    }
}

/// A scene: stone floor under y = 4 across the chunk, and `cells` set over it.
fn scene(cells: &[((i32, i32, i32), BlockId)]) -> impl Fn(i32, i32, i32) -> BlockId + '_ {
    move |x, y, z| {
        if let Some(&(_, id)) = cells.iter().find(|(at, _)| *at == (x, y, z)) {
            return id;
        }
        if y < C.1 {
            BLOCK_STONE
        } else {
            BLOCK_AIR
        }
    }
}

/// Where a ray from `from` along `dir` first meets a drawn opaque face that
/// looks back at it, if anywhere within `reach`.
fn first_hit(mesh: &MeshBuffers, from: glam::Vec3, dir: glam::Vec3, reach: f32) -> Option<f32> {
    let solid = &mesh.indices[..mesh.solid_index_count as usize];
    let mut nearest: Option<f32> = None;
    for tri in solid.chunks_exact(3) {
        let [a, b, c] = [tri[0], tri[1], tri[2]].map(|k| glam::Vec3::from(mesh.vertices[k as usize].position));
        let (e1, e2) = (b - a, c - a);
        let p = dir.cross(e2);
        let det = e1.dot(p);
        if det.abs() < 1e-9 {
            continue;
        }
        let inv = 1.0 / det;
        let s = from - a;
        let u = s.dot(p) * inv;
        if !(-1e-5..=1.0 + 1e-5).contains(&u) {
            continue;
        }
        let q = s.cross(e1);
        let v = dir.dot(q) * inv;
        if v < -1e-5 || u + v > 1.0 + 1e-5 {
            continue;
        }
        let t = e2.dot(q) * inv;
        // Facing the eye: the face's own normal points back along the ray.
        if t >= 0.0 && t <= reach && e1.cross(e2).dot(dir) < 0.0 {
            nearest = Some(nearest.map_or(t, |n: f32| n.min(t)));
        }
    }
    nearest
}

/// Every point of the outside of `cells` (and of the floor round them) that
/// a player can see, with no drawn face over it. Empty is closed.
fn holes(cells: &[((i32, i32, i32), BlockId)]) -> Vec<String> {
    let fill = scene(cells);
    let mesh = mesh_of(&cache_of(&fill));
    let mut boxes = Vec::new();
    for x in C.0 - 2..=C.0 + 2 {
        for y in C.1 - 2..=C.1 + 2 {
            for z in C.2 - 2..=C.2 + 2 {
                if let Some((min, max)) = solid_box(fill(x, y, z)) {
                    let at = glam::Vec3::new(x as f32, y as f32, z as f32);
                    boxes.push(((x, y, z), at + glam::Vec3::from(min), at + glam::Vec3::from(max)));
                }
            }
        }
    }
    let inside = |p: glam::Vec3| boxes.iter().any(|(_, min, max)| p.cmpgt(*min).all() && p.cmplt(*max).all());
    let mut found = Vec::new();
    // Only the boxes of the cells under test and the floor under them: the
    // edge of the floor is the end of the world, not a hole.
    for (cell, min, max) in boxes.iter().filter(|(cell, _, _)| {
        (cell.0 - C.0).abs() <= 1 && (cell.2 - C.2).abs() <= 1 && cell.1 >= C.1 - 1
    }) {
        for axis in 0..3 {
            for (side, plane) in [(-1.0f32, min[axis]), (1.0, max[axis])] {
                let mut normal = glam::Vec3::ZERO;
                normal[axis] = side;
                let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
                for i in 0..5 {
                    for j in 0..5 {
                        let mut p = glam::Vec3::ZERO;
                        p[axis] = plane;
                        p[a] = min[a] + (max[a] - min[a]) * (0.1 + 0.2 * i as f32);
                        p[b] = min[b] + (max[b] - min[b]) * (0.1 + 0.2 * j as f32);
                        let eye = p + normal * 0.05;
                        if inside(p + normal * 0.01) || inside(eye) {
                            continue;
                        }
                        match first_hit(&mesh, eye, -normal, 0.2) {
                            Some(t) if (t - 0.05).abs() <= 0.02 => {}
                            hit => found.push(format!(
                                "{:#x} at {cell:?}: looking {:?} at {p} the ray {}",
                                fill(cell.0, cell.1, cell.2),
                                -normal,
                                match hit {
                                    Some(t) => format!("stops {t:.3} in, not on the face"),
                                    None => "goes straight through".to_string(),
                                }
                            )),
                        }
                    }
                }
            }
        }
    }
    found
}

fn assert_closed(what: &str, cells: &[((i32, i32, i32), BlockId)]) {
    let found = holes(cells);
    assert!(found.is_empty(), "{what}: {} holes, first {:#?}", found.len(), &found[..found.len().min(6)]);
}

fn lowered_stone(quarters: u8) -> BlockId {
    dig::lowered(BLOCK_STONE, quarters)
}

/// What a face of the scene's cell `C` is drawn with, side by side: its
/// height and how much of its picture it wears, from the vertices of the quad
/// whose corners all lie in the plane `x = x_plane`.
fn side_quads_at(mesh: &MeshBuffers, x_plane: f32) -> Vec<(f32, f32)> {
    mesh.indices[..mesh.solid_index_count as usize]
        .chunks_exact(6)
        .filter_map(|quad| {
            let vs: Vec<&Vertex> = quad.iter().map(|&k| &mesh.vertices[k as usize]).collect();
            if !vs.iter().all(|v| (v.position[0] - x_plane).abs() < 0.01 && (v.position[2] - C.2 as f32).abs() <= 1.01) {
                return None;
            }
            let ys = vs.iter().map(|v| v.position[1]);
            let height = ys.clone().fold(f32::MIN, f32::max) - ys.fold(f32::MAX, f32::min);
            let vv = vs.iter().map(|v| v.uv()[1]);
            let picture = vv.clone().fold(f32::MIN, f32::max) - vv.fold(f32::MAX, f32::min);
            Some((height, picture))
        })
        .collect()
}

#[test]
fn a_lone_stone_and_a_lone_part_block_are_closed() {
    assert_closed("a stone", &[(C, BLOCK_STONE)]);
    for quarters in 1..dig::SLICES {
        assert_closed("a lowered stone", &[(C, lowered_stone(quarters))]);
    }
}

#[test]
fn a_block_lowered_from_the_top_beside_a_whole_one_is_closed_from_both_sides() {
    for quarters in 1..dig::SLICES {
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            assert_closed(
                &format!("{quarters} quarters beside a stone at {dx},{dz}"),
                &[(C, lowered_stone(quarters)), ((C.0 + dx, C.1, C.2 + dz), BLOCK_STONE)],
            );
        }
    }
}

#[test]
fn two_part_blocks_of_different_heights_side_by_side_are_closed() {
    for low in 1..dig::SLICES {
        for high in 1..dig::SLICES {
            assert_closed(
                &format!("{low} quarters beside {high}"),
                &[(C, lowered_stone(low)), ((C.0 + 1, C.1, C.2), lowered_stone(high))],
            );
        }
    }
}

#[test]
fn a_part_block_beside_water_is_closed() {
    for quarters in 1..dig::SLICES {
        assert_closed(
            &format!("{quarters} quarters beside water"),
            &[(C, lowered_stone(quarters)), ((C.0 + 1, C.1, C.2), BLOCK_WATER)],
        );
    }
}

#[test]
fn a_block_lowered_from_the_top_keeps_its_top_under_a_whole_block() {
    // The top of a lowered block is inside its own cell, so nothing in the
    // cell above can cover it -- a block set over a dug floor leaves a slot
    // a player sees into, and the top is what they see.
    for quarters in 1..dig::SLICES {
        assert_closed(
            &format!("{quarters} quarters under a stone"),
            &[(C, lowered_stone(quarters)), ((C.0, C.1 + 1, C.2), BLOCK_STONE), ((C.0 + 1, C.1 + 1, C.2), BLOCK_STONE)],
        );
    }
}

#[test]
fn a_block_bitten_from_the_side_keeps_its_cut_face_when_a_block_is_set_against_it() {
    for side in [Side::PosX, Side::NegX, Side::PosZ, Side::NegZ] {
        let (dx, dz) = match side {
            Side::PosX => (1, 0),
            Side::NegX => (-1, 0),
            Side::PosZ => (0, 1),
            _ => (0, -1),
        };
        let mut block = BLOCK_STONE;
        for bites in 1..dig::SLICES {
            block = next_bite(block, side).expect("a stone comes away a quarter at a time");
            assert_closed(
                &format!("{bites} bites from {side:?} with a stone set against the cut"),
                &[(C, block), ((C.0 + dx, C.1, C.2 + dz), BLOCK_STONE)],
            );
            assert_closed(&format!("{bites} bites from {side:?} in the open"), &[(C, block)]);
        }
    }
}

#[test]
fn a_block_bitten_from_below_is_closed_over_its_floor() {
    let mut block = BLOCK_STONE;
    for bites in 1..dig::SLICES {
        block = next_bite(block, Side::NegY).expect("a stone comes away a quarter at a time");
        assert_closed(&format!("{bites} bites from below"), &[(C, block), ((C.0 + 1, C.1, C.2), BLOCK_STONE)]);
    }
}

#[test]
fn a_turf_lip_and_a_layer_of_snow_beside_a_whole_block_are_closed() {
    for quarters in 1..dig::SLICES {
        for id in [dig::lowered(BLOCK_GRASS, quarters), dig::lowered(BLOCK_SNOW, quarters)] {
            assert_closed(
                &format!("{id:#x} beside turf"),
                &[(C, id), ((C.0 + 1, C.1, C.2), BLOCK_GRASS), ((C.0 - 1, C.1, C.2), dig::lowered(BLOCK_GRASS, 3))],
            );
        }
    }
}

#[test]
fn the_face_of_a_whole_block_over_a_part_one_wears_its_picture_unsqueezed() {
    // The whole block's face toward a lowered one is a whole face, and the
    // lowered one's own sides wear as much of the picture as they are tall.
    for quarters in 1..dig::SLICES {
        let h = f32::from(quarters) / f32::from(dig::SLICES);
        let cells = [(C, lowered_stone(quarters)), ((C.0 + 1, C.1, C.2), BLOCK_STONE)];
        let mesh = mesh_of(&cache_of(scene(&cells)));
        for (height, picture) in side_quads_at(&mesh, C.0 as f32 + 1.0).into_iter().chain(side_quads_at(&mesh, C.0 as f32)) {
            if height < 0.99 && height > 0.01 {
                assert!(
                    (picture - height).abs() < 0.02,
                    "a side {height} tall wears {picture} of its picture, beside a stone, at {h}"
                );
            }
        }
    }
}

#[test]
fn a_wall_laid_against_a_post_meets_the_post_with_no_daylight_between() {
    // **"Доски висят над кладкой, у столбов щели, стены не доходят до
    // балок."** The homestead's pen, laid as a player lays one: a course of
    // dry stone, a hurdle woven on it, a pit prop stood in the middle of its
    // cell at the corners and every third cell. A prop is half a cell
    // across and a wall stops at its own cell's side, so there was a
    // quarter of a cell of daylight between every wall and every post --
    // at the stone and at the hurdle both, either side of the post.
    //
    // Asked of what is drawn: a line of sight straight through the wall's
    // thickness, in the quarter of the post's cell between the post and the
    // wall, either side of it, at the stone's height and at the panel's,
    // from both faces of the wall. Each has to stop on something drawn --
    // solid or cut-out -- or a player is looking through the pen.
    use primitive_shared::build::{dried, lay};
    use primitive_shared::types::{BLOCK_COBBLESTONE, BLOCK_DAUB, BLOCK_PEBBLE, BLOCK_PROP, BLOCK_STAKE, BLOCK_STICK, PROP_CENTRED, STAKE_UPRIGHT};
    let drawn_hit = |mesh: &MeshBuffers, from: glam::Vec3, dir: glam::Vec3| {
        mesh.indices[..mesh.leaf_end as usize].chunks_exact(3).any(|tri| {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|k| glam::Vec3::from(mesh.vertices[k as usize].position));
            let (e1, e2) = (b - a, c - a);
            let p = dir.cross(e2);
            let det = e1.dot(p);
            if det.abs() < 1e-9 {
                return false;
            }
            let s = from - a;
            let u = s.dot(p) / det;
            let q = s.cross(e1);
            let v = dir.dot(q) / det;
            (0.0..=1.0).contains(&u) && v >= 0.0 && u + v <= 1.0 && e2.dot(q) / det >= 0.0
        })
    };
    let mut stone = lay(BLOCK_PEBBLE, BLOCK_PEBBLE, false, BLOCK_COBBLESTONE, true).unwrap().result;
    for _ in 0..3 {
        stone = lay(stone, BLOCK_PEBBLE, false, BLOCK_COBBLESTONE, true).unwrap().result;
    }
    let post = BLOCK_PROP | PROP_CENTRED;
    let mut open = Vec::new();
    for along_x in [true, false] {
        let hurdle = lay(BLOCK_STAKE | STAKE_UPRIGHT, BLOCK_STICK, false, BLOCK_COBBLESTONE, along_x).unwrap().result;
        let daubed = dried(lay(hurdle, BLOCK_DAUB, false, BLOCK_COBBLESTONE, along_x).unwrap().result);
        let (run, across) = if along_x { (0, 2) } else { (2, 0) };
        let step = |n: i32| if along_x { (C.0 + n, C.2) } else { (C.0, C.2 + n) };
        for panel in [hurdle, daubed] {
            let mut cells = Vec::new();
            for n in -1..=1 {
                let (x, z) = step(n);
                cells.push(((x, C.1, z), if n == 0 { post } else { stone }));
                cells.push(((x, C.1 + 1, z), if n == 0 { post } else { panel }));
            }
            let mesh = mesh_of(&cache_of(scene(&cells)));
            for (what, y) in [("stone", C.1 as f32 + 0.5), ("panel", C.1 as f32 + 1.5)] {
                for gap in [0.125f32, 0.875] {
                    for toward in [-1.0f32, 1.0] {
                        let mut from = glam::Vec3::new(C.0 as f32 + 0.5, y, C.2 as f32 + 0.5);
                        from[run] = [C.0, C.1, C.2][run] as f32 + gap;
                        from[across] -= 3.0 * toward;
                        let mut dir = glam::Vec3::ZERO;
                        dir[across] = toward;
                        if !drawn_hit(&mesh, from, dir) {
                            open.push(format!(
                                "{} along {}: daylight beside the post at the {what}, {gap} into its cell",
                                if panel == hurdle { "a hurdle" } else { "a daubed panel" },
                                if along_x { "x" } else { "z" }
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(open.is_empty(), "{} lines of sight through the pen:\n{}", open.len(), open.join("\n"));
}
