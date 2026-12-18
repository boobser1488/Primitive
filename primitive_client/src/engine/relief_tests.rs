use super::*;
use crate::engine::texture::FaceLayers;
use primitive_shared::types::{
    BLOCK_ASH, BLOCK_FLINT, BLOCK_FLINT_FLAKE, BLOCK_LILY_PAD, BLOCK_NATIVE_COPPER, BLOCK_PEBBLE,
    BLOCK_RUSTY_STONE, BLOCK_SHELL, BLOCK_SNOW_COVER, BLOCK_STICK, BLOCK_STREAM_TIN,
};

const STONES: [BlockId; 8] = [
    BLOCK_STICK,
    BLOCK_PEBBLE,
    BLOCK_FLINT,
    BLOCK_FLINT_FLAKE,
    BLOCK_NATIVE_COPPER,
    BLOCK_RUSTY_STONE,
    BLOCK_STREAM_TIN,
    BLOCK_SHELL,
];

fn name(block: BlockId) -> &'static str {
    primitive_shared::blocks::definition(block).name
}

/// A shape drawn in the test, `#` opaque, for what the shipped pictures
/// happen not to have: a crown interrupted by a notch of rim, a hole in
/// a stone, a stroke running off the picture's edge.
fn awkward() -> Relief {
    let rows = [
        "#######.........",
        "#######.........",
        "#######....###..",
        "###.###....###..",
        "#######....###..",
        "##.####.........",
        "#######.........",
        "................",
        "....#########...",
        "....#########...",
        "....####.####...",
        "....#########...",
        "....#########...",
        "...............#",
        "..............##",
        ".............##.",
    ];
    let mut solid = [[false; GRID]; GRID];
    for (z, row) in rows.iter().enumerate() {
        for (x, c) in row.chars().enumerate() {
            solid[z][x] = c == '#';
        }
    }
    Relief::from_mask(&solid)
}

/// The texels a surface's tops cover, and the height they cover them at.
fn footprint(facets: &[Facet]) -> [[u8; GRID]; GRID] {
    let mut covered = [[0u8; GRID]; GRID];
    for facet in facets.iter().filter(|f| f.face == 0) {
        let (x0, z0) = (facet.corners[0][0] as usize, facet.corners[0][2] as usize);
        let (x1, z1) = (facet.corners[2][0] as usize, facet.corners[2][2] as usize);
        for line in covered.iter_mut().take(z1).skip(z0) {
            for texel in line.iter_mut().take(x1).skip(x0) {
                *texel = facet.corners[0][1] as u8;
            }
        }
    }
    covered
}

/// **The far band gives up the crown and nothing else.** A slab that
/// covered a different set of texels would be a different stone seen
/// from above, and the line it takes over at is four chunks away --
/// near enough that a stone is still a shape rather than a dot.
#[test]
fn a_stone_past_the_default_line_keeps_its_outline_and_loses_its_crown() {
    for (name, relief) in every_model() {
        let whole = footprint(&relief.drawn);
        let slab = footprint(&relief.slab);
        for (z, (line, flat)) in whole.iter().zip(slab.iter()).enumerate() {
            for (x, (&tall, &low)) in line.iter().zip(flat.iter()).enumerate() {
                assert_eq!(
                    tall > 0,
                    low > 0,
                    "{name}: texel {x},{z} is in one silhouette and not the other"
                );
                assert!(low <= 1, "{name}: texel {x},{z} kept a crown in the slab");
            }
        }
        assert!(
            relief.slab.len() < relief.drawn.len(),
            "{name}: the slab is {} quads against {} -- no band is worth a remesh for that",
            relief.slab.len(),
            relief.drawn.len()
        );
        assert!(relief.slab.iter().all(|f| f.corners.iter().all(|c| c[1] <= 1.0)));
    }
}

/// **What the far band is worth, over the things a player walks past.**
/// A stick is a stroke two texels wide and has almost no core to lose
/// (46 quads against 58); a pebble, a flake and a shell are half or
/// better. The number that matters is the sum, because it is what the
/// chunks out there actually send.
#[test]
fn one_tier_is_about_half_the_triangles_of_two() {
    let (mut whole, mut flat) = (0, 0);
    for (_, relief) in every_model() {
        whole += relief.drawn.len();
        flat += relief.slab.len();
    }
    assert!(
        flat * 10 <= whole * 6,
        "the slab band saves too little to be worth its remesh: {flat} quads against {whole}"
    );
}

fn every_model() -> Vec<(String, Relief)> {
    let layers = FaceLayers::empty_for_test();
    let mut models: Vec<(String, Relief)> = STONES
        .iter()
        .map(|&block| {
            let relief = layers.relief(block).expect("a stone lying on the ground has a thickness");
            (name(block).to_string(), relief.clone())
        })
        .collect();
    models.push(("awkward".into(), awkward()));
    models
}

/// The height map a model was built from, read back off its exact tops.
fn model_heights(relief: &Relief) -> Heights {
    let mut heights = [[0u8; GRID]; GRID];
    for facet in relief.exact.iter().filter(|f| f.face == 0) {
        let (x0, z0) = (facet.corners[0][0] as usize, facet.corners[0][2] as usize);
        let (x1, z1) = (facet.corners[2][0] as usize, facet.corners[2][2] as usize);
        for line in heights.iter_mut().take(z1).skip(z0) {
            for h in line.iter_mut().take(x1).skip(x0) {
                *h = facet.corners[0][1] as u8;
            }
        }
    }
    heights
}

fn height_at(heights: &Heights, x: f32, z: f32) -> u8 {
    let (x, z) = (x.floor() as i32, z.floor() as i32);
    if (0..GRID as i32).contains(&x) && (0..GRID as i32).contains(&z) {
        heights[z as usize][x as usize]
    } else {
        0
    }
}

fn normal_of(corners: &[[f32; 3]; 4]) -> [f32; 3] {
    let e1: [f32; 3] = std::array::from_fn(|a| corners[1][a] - corners[0][a]);
    let e2: [f32; 3] = std::array::from_fn(|a| corners[2][a] - corners[1][a]);
    [
        e1[1] * e2[2] - e1[2] * e2[1],
        e1[2] * e2[0] - e1[0] * e2[2],
        e1[0] * e2[1] - e1[1] * e2[0],
    ]
}

/// The mesher's six directions, in face order.
const NORMALS: [[f32; 3]; 6] =
    [[0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]];

/// A texel behind a side and the one in front of it, in picture texels.
type TexelPair = ([f32; 2], [f32; 2]);

/// Where a side stands and which texel it wears: the level it is the
/// side of, the axis it runs along (0 = x, 1 = z), its extent along it,
/// and for each texel step the texel behind it and the one in front.
fn side_texels(facet: &Facet) -> (u8, Vec<TexelPair>) {
    let n = NORMALS[facet.face as usize];
    let bottom = facet.corners.iter().map(|c| c[1]).fold(f32::MAX, f32::min);
    let level = bottom as u8 + 1;
    let lo: [f32; 2] = [0, 2].map(|a| facet.corners.iter().map(|c| c[a]).fold(f32::MAX, f32::min));
    let hi: [f32; 2] = [0, 2].map(|a| facet.corners.iter().map(|c| c[a]).fold(f32::MIN, f32::max));
    let along = if n[0] != 0.0 { 1 } else { 0 };
    let texels = (lo[along] as i32..hi[along] as i32)
        .map(|step| {
            let mut behind = [lo[0] - 0.5 * n[0], lo[1] - 0.5 * n[2]];
            behind[along] = step as f32 + 0.5;
            (behind, [behind[0] + n[0], behind[1] + n[2]])
        })
        .collect();
    (level, texels)
}

#[test]
fn every_side_of_a_stone_points_out_of_the_stone_at_every_turn() {
    // **Two bugs this family has already had, both invisible to a check
    // of coordinates.** `push_box` wound +Z and -Z inside out, and the
    // drying rack showed its far poles through its near ones; animals
    // wrote a face index before turning, and were lit welded to their own
    // bodies. So this reads the *emitted vertices* -- the corners the
    // rasteriser gets and the face index the shader makes a normal of --
    // and holds both to the stone itself: the winding's normal is the
    // face index's, and a step along it from the middle of an exact face
    // leaves the stone while a step against it goes in.
    const INSET: f32 = 0.13;
    let texel = (1.0 - 2.0 * INSET) / GRID as f32;
    for (name, relief) in every_model() {
        for cell_x in 0..16 {
            let cell = [cell_x, 7, 3];
            let turn = Relief::turn_of(cell);
            let (mut vertices, mut indices) = (Vec::new(), Vec::new());
            relief.append(cell, [0.0; 3], INSET, 5, 0xFF, crate::engine::lod::StoneDetail::Full, &mut vertices, &mut indices);
            assert_eq!(vertices.len(), relief.drawn.len() * 4, "{name}");
            assert_eq!(indices.len(), relief.drawn.len() * 6, "{name}");
            for quad in vertices.chunks_exact(4) {
                let face = (quad[0].light() >> 10) & 7;
                assert!(quad.iter().all(|v| (v.light() >> 10) & 7 == face), "{name}: a quad of two faces");
                let n = normal_of(&[0, 1, 2, 3].map(|k| quad[k].position));
                let length = n.iter().map(|c| c * c).sum::<f32>().sqrt();
                let along: f32 = (0..3).map(|a| n[a] * NORMALS[face as usize][a]).sum();
                assert!(
                    length > 0.0 && (along - length).abs() <= 1e-3 * length,
                    "{name} at turn {turn}: a quad wound towards {n:?} says it faces {face}"
                );
            }
        }

        // Inside and outside, on the exact surface at every turn,
        // taken back into the picture by the inverse of the turn.
        let heights = model_heights(&relief);
        for turn in 0..4 {
            for facet in &relief.exact {
                let (corners, face) = Relief::placed(facet, [0.0; 3], INSET, turn);
                let middle: [f32; 3] = std::array::from_fn(|a| corners.iter().map(|c| c[a]).sum::<f32>() / 4.0);
                let stone_at = |sign: f32| {
                    let p: [f32; 3] =
                        std::array::from_fn(|a| middle[a] + sign * 0.25 * texel * NORMALS[face as usize][a]);
                    let (mut dx, mut dz) = (p[0] - 0.5, p[2] - 0.5);
                    for _ in 0..turn {
                        (dx, dz) = (-dz, dx);
                    }
                    let (x, z) = ((dx + 0.5 - INSET) / texel, (dz + 0.5 - INSET) / texel);
                    p[1] / texel < height_at(&heights, x, z) as f32
                };
                assert!(stone_at(-1.0), "{name} at turn {turn}: behind a face towards {face} is not stone");
                assert!(!stone_at(1.0), "{name} at turn {turn}: in front of a face towards {face} is stone");
            }
        }
    }
}

#[test]
fn no_side_of_a_stone_leaves_its_silhouette_to_the_cut_out() {
    // **The slit of grass down a stone's flank.** A side carried across a
    // line from the first edge to the last -- discarded over transparent
    // texels, hidden inside the stone over opaque ones -- ends where the
    // discard decides beside a side that ends where its triangle does,
    // and the ground shows between them. So every texel a drawn side
    // stands on is an edge of its level: the stone opaque behind it, lower
    // in front. Checked texel by texel against the height map.
    //
    // ...and the other way: every edge the height map has is under a drawn
    // side, or the stone has a hole in its flank.
    for (name, relief) in every_model() {
        let heights = model_heights(&relief);
        let mut shown = std::collections::HashSet::new();
        for facet in relief.drawn.iter().filter(|f| f.face != 0) {
            let (level, texels) = side_texels(facet);
            for (behind, front) in texels {
                let own = height_at(&heights, behind[0], behind[1]);
                let beyond = height_at(&heights, front[0], front[1]);
                assert!(
                    own >= level && beyond < level,
                    "{name}: a side at level {level} stands over texel {behind:?} \
                     (height {own}, beyond it {beyond}), which is not an edge"
                );
                assert!(
                    shown.insert((facet.face, level, behind[0] as i32, behind[1] as i32)),
                    "{name}: two sides stand on the edge of texel {behind:?}"
                );
            }
        }
        for (z, row) in heights.iter().enumerate() {
            for (x, &own) in row.iter().enumerate() {
                for level in 1..=own {
                    for (face, dx, dz) in [(2u8, 1i32, 0i32), (3, -1, 0), (4, 0, 1), (5, 0, -1)] {
                        let beyond = height_at(&heights, x as f32 + 0.5 + dx as f32, z as f32 + 0.5 + dz as f32);
                        if beyond < level {
                            assert!(
                                shown.contains(&(face, level, x as i32, z as i32)),
                                "{name}: the edge of texel ({x}, {z}) facing {face} at level {level} is not drawn"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn no_top_of_a_stone_leaves_its_silhouette_to_the_cut_out() {
    // **The seam along a stone's top edges.** A top drawn over texels it
    // does not stand on -- the whole picture, as the rim's used to be --
    // has its edge wherever the discard decides, once per pixel, while
    // the side under that edge is geometry decided per sample; the ground
    // shows between the two. So every drawn top covers exactly texels of
    // its own level, every texel of every level is under exactly one top,
    // and nothing about a top's outline is left to the alpha.
    for (name, relief) in every_model() {
        let heights = model_heights(&relief);
        let mut covered = [[0u8; GRID]; GRID];
        for facet in relief.drawn.iter().filter(|f| f.face == 0) {
            let level = facet.corners[0][1] as u8;
            let (x0, z0) = (facet.corners[0][0] as usize, facet.corners[0][2] as usize);
            let (x1, z1) = (facet.corners[2][0] as usize, facet.corners[2][2] as usize);
            for (z, line) in covered.iter_mut().enumerate().take(z1).skip(z0) {
                for (x, count) in line.iter_mut().enumerate().take(x1).skip(x0) {
                    assert_eq!(
                        heights[z][x], level,
                        "{name}: a top at level {level} is drawn over texel ({x}, {z}) of height {}",
                        heights[z][x]
                    );
                    *count += 1;
                }
            }
        }
        for z in 0..GRID {
            for x in 0..GRID {
                let wanted = u8::from(heights[z][x] > 0);
                assert_eq!(covered[z][x], wanted, "{name}: texel ({x}, {z}) is under {} tops", covered[z][x]);
            }
        }
    }
}

#[test]
fn a_side_wears_the_texel_it_stands_on() {
    // Along the run, the run's own texels; across the height, inside the
    // one texel and never on its boundary, where the filter takes half of
    // the transparent texel beside it and the cut-out shaves the side.
    for (name, relief) in every_model() {
        for facet in relief.drawn.iter().chain(&relief.exact).filter(|f| f.face != 0) {
            let n = NORMALS[facet.face as usize];
            let across = if n[0] != 0.0 { 0 } else { 1 };
            let us: Vec<f32> = facet.uv.iter().map(|uv| uv[across] * GRID as f32).collect();
            let column = us[0].floor();
            assert!(
                us.iter().all(|&u| u > column && u < column + 1.0),
                "{name}: a side's picture leaves its texel: {us:?}"
            );
            let (_, texels) = side_texels(facet);
            let behind = texels[0].0[across].floor();
            assert_eq!(column, behind, "{name}: a side wears a texel it does not stand on");
            // Along: the run's own texels, and never the boundary at
            // either end, which is where the pale corner hairline was.
            let along = 1 - across;
            let first = texels[0].0[along].floor();
            let last = texels[texels.len() - 1].0[along].floor() + 1.0;
            for uv in facet.uv {
                let a = uv[along] * GRID as f32;
                assert!(a > first && a < last, "{name}: a side's picture reaches past its run: {a} outside {first}..{last}");
            }
        }
    }
}

#[test]
fn a_stone_stands_up_and_a_coating_does_not() {
    for block in STONES {
        assert!(has_relief(block), "{} lies flat", name(block));
    }
    // Ash and snow *are* the floor there, and a lily pad floats.
    for block in [BLOCK_ASH, BLOCK_SNOW_COVER, BLOCK_LILY_PAD] {
        assert!(!has_relief(block), "{} got a thickness", name(block));
    }
    // A pebble is a lump, not a coin: some of it is two texels tall.
    let layers = FaceLayers::empty_for_test();
    let pebble = layers.relief(BLOCK_PEBBLE).unwrap();
    assert!(pebble.drawn.iter().any(|f| f.face == 0 && f.corners[0][1] == 2.0), "a pebble has no crown");
}

#[test]
fn what_the_things_on_the_ground_cost() {
    // Bounded so a picture redrawn with a ragged edge cannot quietly make
    // every stone in the world a hundred triangles: the flat quad was two.
    // 240 since the exact surface is what is drawn -- the flint, two
    // flakes with a notch each, is 216 -- where it was 200 for the
    // surface that leaned on the cut-out (see the module note).
    for (name, relief) in every_model() {
        println!(
            "{name}: {} triangles drawn, {} as it shipped",
            relief.triangles(),
            relief.as_it_shipped().triangles()
        );
        if name != "awkward" {
            assert!(relief.triangles() <= 240, "{name} costs {} triangles", relief.triangles());
        }
    }
}

/// A mask from rows of `#` and `.`, rows first.
fn mask(rows: [&str; GRID]) -> [[bool; GRID]; GRID] {
    rows.map(|row| {
        let mut line = [false; GRID];
        for (texel, c) in line.iter_mut().zip(row.chars()) {
            *texel = c == '#';
        }
        line
    })
}

#[test]
fn a_hung_goods_swatch_holds_no_transparent_texel_of_its_picture() {
    // A strip of jerky is a box, and a box wearing a picture with holes
    // in it shows the holes: the swatch is what makes the strip solid
    // (`Hung`). Half a texel in from every side, so the filter never
    // reaches past it either -- checked by widening it back out and
    // finding only opaque texels under it.
    let fish = mask([
        "................",
        "...........###..",
        ".........######.",
        "........#######.",
        ".......########.",
        "......#######...",
        ".....#######....",
        "....#######.....",
        "...#######......",
        "..######........",
        ".#####..........",
        "###.#...........",
        "##..............",
        "................",
        "................",
        "................",
    ]);
    let hung = Hung::from_mask(&fish);
    let [u0, v0, u1, v1] = hung.swatch.map(|c| c * GRID as f32);
    assert!(u1 > u0 && v1 > v0, "a fish has a piece with no hole in it: {:?}", hung.swatch);
    let (rows, columns) = ((v0 - 0.5).round() as usize..(v1 + 0.5).round() as usize, (u0 - 0.5).round() as usize..(u1 + 0.5).round() as usize);
    for (y, line) in fish.iter().enumerate().take(rows.end).skip(rows.start) {
        for (x, &opaque) in line.iter().enumerate().take(columns.end).skip(columns.start) {
            assert!(opaque, "the swatch {:?} covers the hole at ({x}, {y})", hung.swatch);
        }
    }
}

#[test]
fn a_diagonal_picture_hangs_by_its_lower_left_end_along_its_own_slant() {
    // A fish is drawn corner to corner, tail at the lower left, as a
    // knife is drawn grip there. Hung by the other end it hangs head up;
    // hung plumb along the picture's edge instead of its own slant it
    // sticks out sideways from its cord.
    let mut stroke = [[false; GRID]; GRID];
    for k in 1..15 {
        stroke[15 - k][k] = true;
        stroke[15 - k][k - 1] = true;
    }
    let hung = Hung::from_mask(&stroke);
    assert!(hung.tail[0] < 3.0 && hung.tail[1] > 13.0, "held at {:?}, not the lower left", hung.tail);
    let slant = std::f32::consts::FRAC_1_SQRT_2;
    assert!(
        (hung.down[0] - slant).abs() < 0.05 && (hung.down[1] + slant).abs() < 0.05,
        "hangs along {:?}, not the stroke's own slant toward the upper right",
        hung.down
    );
}

#[test]
fn every_good_a_rack_hangs_has_a_picture_with_a_swatch() {
    // The shipped pictures, as the mesher gets them: a good whose
    // picture yielded nothing would hang nothing, and one whose swatch
    // is a single texel would be a strip of one colour stretched along
    // a box -- the "texture that did not load" look.
    let layers = FaceLayers::empty_for_test();
    for item in primitive_shared::rack::HANGING.iter().flatten().copied().chain([primitive_shared::types::BLOCK_CORD]) {
        let hung = layers.hung(item).unwrap_or_else(|| panic!("{}: a rack hangs it and has no picture for it", name(item)));
        let [u0, v0, u1, v1] = hung.swatch;
        assert!(u1 > u0 && v1 > v0, "{}: no piece of its picture without a hole", name(item));
    }
    // ...and every fish a silhouette to hang by (`mesh::push_hung_silhouette`):
    // one whose picture gave no outline would leave a cord tied to nothing.
    {
        use primitive_shared::types as t;
        for item in [t::BLOCK_RAW_FISH, t::BLOCK_DRIED_FISH, t::BLOCK_SALTED_FISH, t::BLOCK_DRIED_SALTED_FISH, t::BLOCK_SMOKED_FISH] {
            let hung = layers.hung(item).expect("checked above");
            assert!(!hung.relief.drawn.is_empty(), "{}: no silhouette to hang", name(item));
        }
    }
    // And the ones dressed in their swatch (`mesh::Dress`): a frond is
    // a stroke a texel wide and never wears one.
    use primitive_shared::types as t;
    // The smoked strip where the dried sod was: peat hangs on no rack now
    // (`rack::HANGING`), and its picture is read for no ridge.
    for item in [t::BLOCK_LEATHER, t::BLOCK_DRIED_MEAT, t::BLOCK_SALTED_MEAT, t::BLOCK_DRIED_SALTED_MEAT, t::BLOCK_SMOKED_MEAT, t::BLOCK_CORD] {
        let hung = layers.hung(item).expect("checked above");
        let [u0, v0, u1, v1] = hung.swatch.map(|c| c * GRID as f32);
        assert!(u1 - u0 >= 1.0 && v1 - v0 >= 1.0, "{}: swatch {:?} is under two texels a side", name(item), hung.swatch);
    }
}
