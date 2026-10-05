use super::*;

fn lawn(ground: BlockId, sky: u8, density: Density) -> (Vec<Vertex>, Vec<u32>) {
    let (mut vertices, mut sprites) = (Vec::new(), Vec::new());
    for x in 0..16 {
        for z in 0..16 {
            let turf = Turf { cell: [x, 40, z], top: [x as f32, 41.0, z as f32], ground, light: sky, tint: 7, shaded: false, reach: 0xFF };
            grow(&turf, density, Blades { green: 5, dry: 6 }, &mut vertices, &mut sprites);
        }
    }
    (vertices, sprites)
}

fn clumps(density: Density, ground: BlockId, sky: u8) -> usize {
    // Two quads a clump, six indices a quad.
    lawn(ground, sky, density).1.len() / 12
}

#[test]
fn each_step_is_thicker_than_the_one_before_it() {
    let counts: Vec<usize> = Density::ALL.iter().map(|&d| clumps(d, types::BLOCK_GRASS, 15)).collect();
    assert_eq!(counts[0], 0, "off drew blades");
    for pair in counts.windows(2) {
        assert!(pair[1] > pair[0], "a step drew no more than the one below it: {counts:?}");
    }
    // ...and each is about what it says: a chunk of open turf.
    for (d, n) in Density::ALL.iter().zip(&counts) {
        let expected = d.clumps() * 256.0;
        assert!((*n as f32 - expected).abs() <= expected * 0.15 + 2.0, "{d:?}: {n} clumps against {expected}");
    }
}

#[test]
fn a_meadow_is_thick_the_wood_floor_thin_and_stone_bare() {
    let meadow = clumps(Density::Thick, types::BLOCK_GRASS, 15);
    let wood = clumps(Density::Thick, types::BLOCK_GRASS, 10);
    assert!(wood * 4 < meadow, "under a canopy {wood} against {meadow} in the open");
    for bare in [types::BLOCK_STONE, types::BLOCK_SAND, types::BLOCK_GRAVEL, types::BLOCK_DIRT, types::BLOCK_SNOW] {
        assert_eq!(clumps(Density::Lush, bare, 15), 0, "blades on {}", types::block_name(bare));
    }
    let steppe = clumps(Density::Thick, types::BLOCK_DRY_TURF, 15);
    let desert = clumps(Density::Thick, types::BLOCK_SANDY_SOIL, 15);
    assert!(steppe > desert * 3 && desert > 0, "dry turf {steppe}, sandy soil {desert}");
}

/// "Трава появляется в виде бестелесной текстуры": a quarter dug off the
/// side of dry turf or sandy soil leaves no lawn standing on the air where
/// it was -- and none to lean over the seam into it -- while a top lowered
/// by a bite from above keeps its blades, as every lip of a slope does.
#[test]
fn a_block_dug_from_its_side_grows_no_blades_over_the_hole() {
    use primitive_shared::dig::{lowered, next_bite, Side};
    for ground in [types::BLOCK_DRY_TURF, types::BLOCK_SANDY_SOIL] {
        assert!(clumps(Density::Lush, ground, 15) > 0, "{ground}: no blades to take away");
        for side in [Side::PosX, Side::NegX, Side::PosZ, Side::NegZ] {
            let mut bitten = ground;
            while let Some(next) = next_bite(bitten, side) {
                bitten = next;
                assert_eq!(clumps(Density::Lush, bitten, 15), 0, "{ground} bitten from {side:?}: {bitten:#x} grew blades");
                assert!(!may_grow_on(bitten), "{bitten:#x} counted as lawn for the clumps beside it");
            }
        }
        assert!(clumps(Density::Lush, lowered(ground, 3), 15) > 0, "{ground} lowered from the top lost its blades");
    }
}

#[test]
fn mown_turf_grows_no_blades_and_turf_beside_a_bush_grows_fewer() {
    let mown = primitive_shared::garden::mown(types::BLOCK_GRASS).unwrap();
    assert_eq!(clumps(Density::Lush, mown, 15), 0, "blades grew on mown turf");
    let lip = primitive_shared::garden::mown(primitive_shared::dig::lowered(types::BLOCK_GRASS, 2)).unwrap();
    assert_eq!(clumps(Density::Lush, lip, 15), 0, "blades grew on a mown lip");
    let (mut open, mut shaded) = (0, 0);
    for x in 0..16 {
        for z in 0..16 {
            for (shade, count) in [(false, &mut open), (true, &mut shaded)] {
                let (mut vertices, mut sprites) = (Vec::new(), Vec::new());
                let turf = Turf {
                    cell: [x, 40, z],
                    top: [x as f32, 41.0, z as f32],
                    ground: types::BLOCK_GRASS,
                    light: 15,
                    tint: 7,
                    shaded: shade,
                    reach: 0xFF,
                };
                grow(&turf, Density::Thick, Blades { green: 5, dry: 6 }, &mut vertices, &mut sprites);
                *count += sprites.len();
            }
        }
    }
    assert!(shaded * 2 < open, "turf beside a bush grew {shaded} against {open} in the open");
    assert!(shaded > 0, "turf beside a bush grew nothing at all");
    assert!(shades_the_turf(types::BLOCK_BERRY_BUSH) && shades_the_turf(types::BLOCK_FIREWEED));
    assert!(!shades_the_turf(types::BLOCK_FLOWER) && !shades_the_turf(types::BLOCK_AIR));
}

#[test]
fn a_blade_leans_over_a_seam_only_into_the_same_lawn() {
    // Each of the 256 ways round a turf can be: every vertex of its
    // blades has to stand in its own cell or in one of the cells round it
    // that `reach` says is the same lawn -- never through the side of a
    // wall, over a drop or into a flower's cell (`cross_planes`' fault).
    // On a vertex that lies exactly on a seam, either cell will do.
    for reach in 0..=255u8 {
        for x in -6..6 {
            for z in -6..6 {
                let (mut vertices, mut sprites) = (Vec::new(), Vec::new());
                let turf = Turf {
                    cell: [x, 40, z],
                    top: [x as f32, 41.0, z as f32],
                    ground: types::BLOCK_GRASS,
                    light: 15,
                    tint: 7,
                    shaded: false,
                    reach,
                };
                grow(&turf, Density::Lush, Blades { green: 5, dry: 6 }, &mut vertices, &mut sprites);
                for v in &vertices {
                    let (fx, fz) = (v.position[0] - x as f32, v.position[2] - z as f32);
                    let cells = |f: f32| -> Vec<i32> {
                        [-1, 0, 1].into_iter().filter(|&c| f >= c as f32 - 1e-4 && f <= c as f32 + 1.0 + 1e-4).collect()
                    };
                    let allowed = cells(fx).into_iter().flat_map(|cx| cells(fz).into_iter().map(move |cz| (cx, cz))).any(
                        |(cx, cz)| {
                            (cx, cz) == (0, 0)
                                || REACH.iter().position(|&d| d == (cx, cz)).is_some_and(|bit| reach & (1 << bit) != 0)
                        },
                    );
                    assert!(allowed, "a blade of the cell ({x}, {z}) with reach {reach:#010b} at {:?}", v.position);
                }
            }
        }
    }
}

#[test]
fn the_seams_of_a_lawn_are_as_grown_over_as_the_middle_of_its_blocks() {
    // "Стыки между блоками остаются без травы." Every clump used to be
    // kept a half width in from all four sides of its cell, so no blade
    // ever crossed the line between two blocks of one meadow, and the
    // band along every seam was bare: a grid of brown lines drawn by the
    // blades that were laid to hide the grid. Measured here as the
    // property, not the picture: across a lawn, how many blades' feet
    // span each sixteenth of a cell, from one side of it to the other.
    // The sixteenth at the seam has to be grown over about as thickly as
    // the one in the middle.
    let coverage = |reach: u8| {
        let mut spans = [0usize; 16];
        for x in 0..32 {
            for z in 0..32 {
                let (mut vertices, mut sprites) = (Vec::new(), Vec::new());
                let turf = Turf {
                    cell: [x, 40, z],
                    top: [x as f32, 41.0, z as f32],
                    ground: types::BLOCK_GRASS,
                    light: 15,
                    tint: 7,
                    shaded: false,
                    reach,
                };
                grow(&turf, Density::Thick, Blades { green: 5, dry: 6 }, &mut vertices, &mut sprites);
                // The two feet of each quad: its first two vertices.
                for quad in vertices.chunks_exact(4) {
                    let (a, b) = (quad[0].position[0], quad[1].position[0]);
                    let (lo, hi) = (a.min(b), a.max(b));
                    for (k, span) in spans.iter_mut().enumerate() {
                        // The middle of the k-th sixteenth, in this cell
                        // and as the cells either side see it.
                        let at = (k as f32 + 0.5) / 16.0;
                        *span += [-1.0, 0.0, 1.0]
                            .iter()
                            .filter(|&&c| (lo..=hi).contains(&(x as f32 + c + at)))
                            .count();
                    }
                }
            }
        }
        spans
    };
    let lawn = coverage(0xFF);
    let walled = coverage(0);
    println!("[seams] blades over each sixteenth of a cell, a lawn {lawn:?}, walled in {walled:?}");
    let (seam, middle) = (lawn[0].min(lawn[15]), lawn[7].max(lawn[8]));
    assert!(
        seam * 10 >= middle * 7,
        "the seam of a lawn is grown over by {seam} blades against {middle} in the middle of a block: {lawn:?}"
    );
    // ...and the control: kept in on every side, as against a wall, the
    // seam is bare -- the reading finds the fault, or it finds nothing.
    assert!(walled[0] * 4 < walled[7], "kept off every side, the seam still has blades: {walled:?}");
}

#[test]
fn a_blade_is_rooted_where_it_stands_and_only_its_tip_bends() {
    let (vertices, _) = lawn(types::BLOCK_GRASS, 15, Density::Thick);
    for v in &vertices {
        let reach = (v.uv >> crate::engine::sway::SWAY_SHIFT) & crate::engine::sway::SWAY_STEPS;
        assert!(v.uv & COVER_BIT != 0, "a blade that the fade would not sink");
        if (v.position[1] - 41.0).abs() < 1e-4 {
            assert_eq!(reach, 0, "a root that the wind moves");
        } else {
            assert!(reach > 0, "a tip that the wind does not move");
        }
    }
}

#[test]
fn the_same_turf_grows_the_same_blades_every_time_it_is_meshed() {
    assert_eq!(
        lawn(types::BLOCK_GRASS, 15, Density::Thick).0.iter().map(|v| v.position).collect::<Vec<_>>(),
        lawn(types::BLOCK_GRASS, 15, Density::Thick).0.iter().map(|v| v.position).collect::<Vec<_>>()
    );
}

#[test]
fn the_blades_are_meshed_everywhere_they_can_still_be_seen() {
    // The eye anywhere in its chunk, a point on the fade line in any
    // direction: the chunk that point is in must be meshed with blades,
    // coming in fresh (the stricter side of the margin).
    for density in [Density::Sparse, Density::Thick, Density::Lush] {
        let line = density.fade_line();
        for eye in [(0.1, 0.1), (15.9, 15.9), (8.0, 8.0), (0.1, 15.9)] {
            for step in 0..64 {
                let angle = step as f32 / 64.0 * std::f32::consts::TAU;
                let point = (eye.0 + angle.cos() * line, eye.1 + angle.sin() * line);
                let chunk = ((point.0 / 16.0).floor(), (point.1 / 16.0).floor());
                let distance = (chunk.0 * chunk.0 + chunk.1 * chunk.1).sqrt();
                assert!(
                    meshes_blades_at(distance, density, false),
                    "{density:?}: a point on the fade line in a chunk {distance} away is not meshed"
                );
            }
        }
    }
    assert!(!meshes_blades_at(0.0, Density::Off, true));
}
