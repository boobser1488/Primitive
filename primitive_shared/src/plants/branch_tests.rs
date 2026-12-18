use super::*;
use crate::types::{branch, BLOCK_AIR, BLOCK_DIRT, BLOCK_LEAVES};

/// A knot, a limb and a trunk foot, each with the wood a player sees.
#[test]
fn a_piece_of_branch_is_a_post_along_its_wood_and_an_arm_to_each_neighbour() {
    // Joined to nothing: a knot, as wide as it is, in the middle.
    let knot: Vec<WoodBox> = wood_boxes(branch(4), joins(|_, _, _| BLOCK_AIR)).collect();
    assert_eq!(knot.len(), 1);
    assert_eq!(knot[0].bounds(), ([6.0 / 16.0; 3], [10.0 / 16.0; 3]));

    // A limb along x between two thicker pieces: one bar from face to face.
    let limb = |dx: i32, dy: i32, dz: i32| if dy == 0 && dz == 0 && dx != 0 { branch(12) } else { BLOCK_AIR };
    let bar: Vec<WoodBox> = wood_boxes(branch(8), joins(limb)).collect();
    assert_eq!(bar.len(), 1, "a straight limb grew arms: {bar:?}");
    assert_eq!(bar[0].bounds(), ([0.0, 0.25, 0.25], [1.0, 0.75, 0.75]));

    // A trunk's foot on dirt with a twig out of its side: the post stands
    // on the floor, and the arm is the twig's width, not the trunk's.
    let foot = |dx: i32, dy: i32, dz: i32| match (dx, dy, dz) {
        (0, -1, 0) => BLOCK_DIRT,
        (0, 1, 0) => branch(10),
        (1, 0, 0) => branch(2),
        _ => BLOCK_AIR,
    };
    let boxes: Vec<WoodBox> = wood_boxes(branch(12), joins(foot)).collect();
    assert_eq!(boxes.len(), 2);
    assert_eq!(boxes[0].bounds(), ([2.0 / 16.0, 0.0, 2.0 / 16.0], [14.0 / 16.0, 1.0, 14.0 / 16.0]));
    assert_eq!(boxes[1].from, [14.0, 7.0, 7.0]);
    assert_eq!(boxes[1].to, [16.0, 9.0, 9.0]);
}

#[test]
fn a_twig_snaps_in_a_bare_hand_quicker_than_leaves_strip_and_a_bough_does_not() {
    // "возможность ломать тонкие ветки руками".
    use crate::types::{break_seconds, break_seconds_with, BLOCK_STICK};
    let leaves = break_seconds(BLOCK_LEAVES).expect("leaves come away by hand");
    for width in [2, 4, 6] {
        let twig = branch(width);
        let seconds = break_seconds_with(twig, None).unwrap_or_else(|| panic!("a twig {width} wide refused a bare hand"));
        // In the table's own units: `types::work_slowdown` charges a
        // branch three times and a leaf twice, on the player's word,
        // and what this test holds is the table's ordering under it.
        let table = seconds / crate::types::work_slowdown(twig);
        let leaves_table = leaves / crate::types::work_slowdown(BLOCK_LEAVES);
        assert!(table < leaves_table, "a twig {width} wide took {table}s by hand in the table, longer than leaves ({leaves_table}s)");
        assert_eq!(crate::blocks::definition(twig).drop, Some(BLOCK_STICK), "a twig gave something but a stick");
    }
    assert_eq!(break_seconds_with(branch(8), None), None, "a bough came apart in a bare hand");
}

#[test]
fn a_stem_under_leaves_runs_up_into_them() {
    let stem = |dx: i32, dy: i32, dz: i32| match (dx, dy, dz) {
        (0, -1, 0) => BLOCK_DIRT,
        (0, 1, 0) => BLOCK_LEAVES,
        _ => BLOCK_AIR,
    };
    let boxes: Vec<WoodBox> = wood_boxes(branch(4), joins(stem)).collect();
    assert_eq!(boxes[0].bounds().1[1], 1.0, "the stem stopped short of the leaves over it");
}

#[test]
fn no_box_of_wood_leaves_its_own_cell() {
    // What lets the collider look no further than the cells a body spans
    // for a tree. Every width, every combination of the six joins.
    for width in (2..=16).step_by(2) {
        for mask in 0u32..64 {
            let near = |dx: i32, dy: i32, dz: i32| {
                let face = STEPS.iter().position(|&s| s == (dx, dy, dz));
                match face {
                    Some(face) if mask & (1 << face) != 0 => branch(((face as u8 + 1) * 2).min(16)),
                    _ => BLOCK_AIR,
                }
            };
            for wood in wood_boxes(branch(width), joins(near)) {
                let (min, max) = wood.bounds();
                for a in 0..3 {
                    assert!(min[a] >= 0.0 && max[a] <= 1.0 && min[a] <= max[a], "{wood:?} left its cell");
                }
            }
        }
    }
}

/// A tree of pieces on solid ground, for `holes_in`: `(x, y, z, block)` for
/// every piece; below y = 0 is grass, and `logs` are log cubes.
struct Stand {
    pieces: Vec<((i32, i32, i32), BlockId)>,
    logs: Vec<(i32, i32, i32)>,
}

impl Stand {
    fn at(&self, cell: (i32, i32, i32)) -> BlockId {
        if let Some(&(_, b)) = self.pieces.iter().find(|(c, _)| *c == cell) {
            return b;
        }
        if self.logs.contains(&cell) {
            return crate::types::BLOCK_LOG;
        }
        if cell.1 < 0 {
            crate::types::BLOCK_GRASS
        } else {
            BLOCK_AIR
        }
    }
}

/// Whether the ray from `o` along `d` passes through a cell `opaque` says
/// stops light before it has gone `far`: a grid walk, one cell at a time.
fn stopped(o: [f32; 3], d: [f32; 3], far: f32, opaque: &impl Fn((i32, i32, i32)) -> bool) -> bool {
    let mut cell = [o[0].floor() as i32, o[1].floor() as i32, o[2].floor() as i32];
    let mut next = [0.0f32; 3];
    let mut step = [0i32; 3];
    let mut delta = [f32::INFINITY; 3];
    for a in 0..3 {
        if d[a] > 0.0 {
            step[a] = 1;
            delta[a] = 1.0 / d[a];
            next[a] = ((cell[a] + 1) as f32 - o[a]) / d[a];
        } else if d[a] < 0.0 {
            step[a] = -1;
            delta[a] = -1.0 / d[a];
            next[a] = (cell[a] as f32 - o[a]) / d[a];
        } else {
            next[a] = f32::INFINITY;
        }
    }
    let mut t = 0.0;
    while t < far {
        if opaque((cell[0], cell[1], cell[2])) {
            return true;
        }
        let a = if next[0] < next[1] && next[0] < next[2] { 0 } else if next[1] < next[2] { 1 } else { 2 };
        t = next[a];
        cell[a] += step[a];
        next[a] += delta[a];
    }
    false
}

/// A face `holes_in` shoots at: the axis it is across, the plane it lies in,
/// its extent `[lo, hi]` along the next axis and the one after, and the sign
/// of the way it faces.
type DrawnFace = (usize, f32, [f32; 2], [f32; 2], f32);

/// **Where the eye sees through a tree of pieces**: every point inside the
/// wood that some ray from outside reaches without first crossing a drawn
/// face turned towards it. Back faces are culled, so a ray that meets only
/// faces seen from behind -- or none -- is a ray the player sees the sky
/// along, through what ought to be bark. A cell `at` says is opaque stops a
/// ray whole.
///
/// Asked of the boxes the mesher draws (`wood_boxes` with their `open`
/// faces left out) rather than of a picture, because a slit two sixteenths
/// wide is a few pixels from one place and nothing from another.
fn holes_in(pieces: &[((i32, i32, i32), BlockId)], at: impl Fn((i32, i32, i32)) -> BlockId) -> Vec<String> {
    let mut faces: Vec<DrawnFace> = Vec::new();
    let mut insides: Vec<([f32; 3], String)> = Vec::new();
    for &((x, y, z), block) in pieces {
        let near = |dx: i32, dy: i32, dz: i32| at((x + dx, y + dy, z + dz));
        for wood in wood_boxes(block, joins(near)) {
            let (from, to) = wood.bounds();
            let lo = [x as f32 + from[0], y as f32 + from[1], z as f32 + from[2]];
            let hi = [x as f32 + to[0], y as f32 + to[1], z as f32 + to[2]];
            for (face, &(axis, positive)) in FACE_AXIS.iter().enumerate() {
                if wood.open & (1 << face) != 0 {
                    continue;
                }
                let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
                let plane = if positive { hi[axis] } else { lo[axis] };
                faces.push((axis, plane, [lo[a], hi[a]], [lo[b], hi[b]], if positive { 1.0 } else { -1.0 }));
            }
            for fx in [0.23f32, 0.5, 0.77] {
                for fy in [0.23f32, 0.5, 0.77] {
                    for fz in [0.23f32, 0.5, 0.77] {
                        let p = [lo[0] + (hi[0] - lo[0]) * fx, lo[1] + (hi[1] - lo[1]) * fy, lo[2] + (hi[2] - lo[2]) * fz];
                        insides.push((p, format!("{block:#x} at {:?}", (x, y, z))));
                    }
                }
            }
        }
    }
    // Directions off every axis and diagonal by an odd amount, so no ray
    // runs exactly along a seam between two boxes.
    let mut dirs = Vec::new();
    for &(dx, dy, dz) in &[
        (1.0f32, 0.031, 0.017),
        (-1.0, 0.023, -0.013),
        (0.019, 0.027, 1.0),
        (-0.021, -0.011, -1.0),
        (0.013, 1.0, 0.029),
        (-0.017, -1.0, 0.011),
        (0.71, 0.37, 0.59),
        (-0.63, 0.41, 0.66),
        (0.58, -0.43, -0.69),
        (-0.61, -0.39, -0.69),
        (0.83, 0.07, -0.55),
        (-0.47, 0.11, 0.87),
    ] {
        let l = (dx * dx + dy * dy + dz * dz).sqrt();
        dirs.push([dx / l, dy / l, dz / l]);
    }
    let opaque = |cell: (i32, i32, i32)| crate::types::is_opaque(at(cell));
    let mut holes = Vec::new();
    for (p, what) in &insides {
        for d in &dirs {
            const FAR: f32 = 24.0;
            let o = [p[0] - d[0] * FAR, p[1] - d[1] * FAR, p[2] - d[2] * FAR];
            let seen = faces.iter().any(|&(axis, plane, ra, rb, sign)| {
                if d[axis] * sign >= 0.0 {
                    return false;
                }
                let t = (plane - o[axis]) / d[axis];
                if !(0.0..FAR).contains(&t) {
                    return false;
                }
                let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
                let (ha, hb) = (o[a] + d[a] * t, o[b] + d[b] * t);
                (ra[0]..=ra[1]).contains(&ha) && (rb[0]..=rb[1]).contains(&hb)
            });
            if !seen && !stopped(o, *d, FAR, &opaque) {
                holes.push(format!("{what}: {p:?} seen along {d:?}"));
            }
        }
    }
    holes
}

/// A column of pieces at `(x, z)`, one width a level from y = 0 up.
fn column(x: i32, z: i32, widths: &[u8]) -> Vec<((i32, i32, i32), BlockId)> {
    widths.iter().enumerate().map(|(y, &w)| ((x, y as i32, z), branch(w))).collect()
}

/// "Некоторые деревья то ли полые -- просвечивают на переходах ствола": the
/// sky through a trunk where it changes width. Every way a trunk of pieces
/// steps -- one column tapering, two and four columns side by side tapering
/// together and unevenly, a limb out of the side, a fork, a flare on a log --
/// is shot at from every side, and no ray may reach the inside of the wood
/// without meeting bark first.
#[test]
fn no_trunk_of_pieces_can_be_seen_through_where_its_width_changes() {
    let mut stands: Vec<(&str, Stand)> = vec![
        ("one column tapering", Stand { pieces: column(0, 0, &[16, 14, 12, 10, 8, 6, 4, 2]), logs: vec![] }),
        ("a flare on a log", Stand { pieces: column(0, 1, &[12, 10, 8]).into_iter().map(|((x, y, z), b)| ((x, y + 1, z - 1), b)).collect(), logs: vec![(0, 0, 0)] }),
    ];
    // Two columns side by side, and four, tapering together, unevenly, and
    // one ending under the other.
    let pairs: [(&str, &[u8], &[u8]); 4] = [
        ("two columns tapering together", &[16, 14, 12, 10], &[16, 14, 12, 10]),
        ("two columns of different widths", &[14, 14, 12, 12], &[12, 10, 10, 8]),
        ("two columns narrowing a level apart", &[16, 14, 12, 10, 8], &[14, 12, 10, 8]),
        ("two columns widening upwards", &[10, 12, 14], &[12, 14, 16]),
    ];
    for (name, a, b) in pairs {
        let mut pieces = column(0, 0, a);
        pieces.extend(column(1, 0, b));
        stands.push((name, Stand { pieces, logs: vec![] }));
    }
    let mut four = column(0, 0, &[16, 14, 12, 10]);
    four.extend(column(1, 0, &[14, 14, 12]));
    four.extend(column(0, 1, &[16, 12, 12, 8]));
    four.extend(column(1, 1, &[14, 12, 10, 10, 8]));
    stands.push(("four columns tapering unevenly", Stand { pieces: four, logs: vec![] }));
    // A limb out of a trunk's side that turns up, and a fork.
    let mut limb = column(0, 0, &[14, 12, 12, 10, 8]);
    limb.extend([((1, 2, 0), branch(10)), ((2, 2, 0), branch(8)), ((2, 3, 0), branch(6)), ((2, 4, 0), branch(4))]);
    stands.push(("a limb turning up", Stand { pieces: limb, logs: vec![] }));
    let mut fork = column(0, 0, &[14, 12]);
    fork.extend([((1, 2, 0), branch(10)), ((-1, 2, 0), branch(10)), ((1, 3, 0), branch(8)), ((-1, 3, 0), branch(8))]);
    stands.push(("a fork", Stand { pieces: fork, logs: vec![] }));

    // A baobab of each height: a bole of the widest pieces side by side,
    // narrowing to twelve at its top, with a swollen ring round its middle.
    for variant in [0u32, 1, 2, 0x10, 0x51] {
        let pieces: Vec<_> = crate::worldgen::baobab_branch_cells(variant, |_, _| 0)
            .into_iter()
            .filter(|&(_, b)| crate::types::is_branch(b))
            .map(|((x, y, z), b)| ((x, y - 1, z), b))
            .collect();
        stands.push(("a baobab", Stand { pieces, logs: vec![] }));
    }

    let mut report = Vec::new();
    for (name, stand) in &stands {
        let holes = holes_in(&stand.pieces, |cell| stand.at(cell));
        if !holes.is_empty() {
            report.push(format!("{name}: {} rays through, the first {}", holes.len(), holes[0]));
        }
    }
    assert!(report.is_empty(), "trunks with holes in them:\n{}", report.join("\n"));
}

/// **Every tree the generator grows, shot through like the stands above**: the
/// trees of a stretch of three worlds (the temperate, the tropics, the dry
/// belt), each joined tree asked `holes_in` against the generated world round
/// it. A tool, because it generates a few hundred chunks:
///
/// ```text
/// cargo test -p primitive_shared --lib where_a_grown_tree_can_be_seen_through -- --ignored --nocapture
/// ```
///
/// `TREE_SCAN_CHUNKS=<n>` scans n by n chunks a world (eight unless it says).
#[test]
#[ignore = "a tool: generates worlds and reports every tree with a hole in it"]
fn where_a_grown_tree_can_be_seen_through() {
    use crate::types::{Chunk, ChunkPos, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z};
    use crate::worldgen::{Preset, WorldGen, Zone};
    use std::collections::{HashMap, HashSet};
    let n: i32 = std::env::var("TREE_SCAN_CHUNKS").ok().and_then(|v| v.parse().ok()).unwrap_or(8);
    let worlds = [
        ("temperate", WorldGen::new(1337)),
        ("tropics", WorldGen::with_zone(1337, Preset::Normal, Zone::Tropics)),
        ("dry belt", WorldGen::with_zone(1337, Preset::Normal, Zone::DryBelt)),
    ];
    let (mut trees, mut holed) = (0usize, 0usize);
    for (name, generator) in &worlds {
        let mut chunks: HashMap<(i32, i32), Chunk> = HashMap::new();
        for cz in -1..=n {
            for cx in -1..=n {
                chunks.insert((cx, cz), generator.generate_chunk(ChunkPos::new(cx, cz)));
            }
        }
        let at = |(x, y, z): (i32, i32, i32)| -> BlockId {
            if !(0..CHUNK_SIZE_Y as i32).contains(&y) {
                return BLOCK_AIR;
            }
            let key = (x.div_euclid(CHUNK_SIZE_X as i32), z.div_euclid(CHUNK_SIZE_Z as i32));
            chunks.get(&key).map_or(BLOCK_AIR, |c| {
                c.get(x.rem_euclid(CHUNK_SIZE_X as i32) as usize, y as usize, z.rem_euclid(CHUNK_SIZE_Z as i32) as usize)
            })
        };
        // Every piece generated, joined into trees through the twenty-six
        // cells round each; a tree reaching the outer ring of chunks is left
        // out, because its pieces past the edge are not there to be drawn.
        let mut pieces: HashSet<(i32, i32, i32)> = HashSet::new();
        for cz in -1..=n {
            for cx in -1..=n {
                for x in 0..CHUNK_SIZE_X as i32 {
                    for z in 0..CHUNK_SIZE_Z as i32 {
                        for y in 0..CHUNK_SIZE_Y as i32 {
                            let cell = (cx * CHUNK_SIZE_X as i32 + x, y, cz * CHUNK_SIZE_Z as i32 + z);
                            if crate::types::is_branch(at(cell)) {
                                pieces.insert(cell);
                            }
                        }
                    }
                }
            }
        }
        let mut seen: HashSet<(i32, i32, i32)> = HashSet::new();
        let mut cells: Vec<_> = pieces.iter().copied().collect();
        cells.sort();
        for start in cells {
            if !seen.insert(start) {
                continue;
            }
            let mut tree = vec![start];
            let mut i = 0;
            while i < tree.len() {
                let (x, y, z) = tree[i];
                i += 1;
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        for dz in -1..=1 {
                            let c = (x + dx, y + dy, z + dz);
                            if pieces.contains(&c) && seen.insert(c) {
                                tree.push(c);
                            }
                        }
                    }
                }
            }
            let edge = |(x, _, z): (i32, i32, i32)| {
                let (cx, cz) = (x.div_euclid(CHUNK_SIZE_X as i32), z.div_euclid(CHUNK_SIZE_Z as i32));
                cx < 0 || cz < 0 || cx >= n || cz >= n
            };
            if tree.iter().any(|&c| edge(c)) {
                continue;
            }
            trees += 1;
            let with: Vec<_> = tree.iter().map(|&c| (c, at(c))).collect();
            let holes = holes_in(&with, at);
            if !holes.is_empty() {
                holed += 1;
                let widths: HashSet<u8> = with.iter().filter_map(|&(_, b)| crate::types::branch_width(b)).collect();
                println!("{name}: tree at {start:?}, {} pieces, widths {widths:?}: {} rays, {}", tree.len(), holes.len(), holes[0]);
            }
        }
    }
    println!("{holed} of {trees} trees can be seen through");
}
