use super::*;
use primitive_shared::plant_form::form;
use primitive_shared::types::{BLOCK_BRACKEN, BLOCK_FERN, BLOCK_HOP, PLANT_TOP};

const SHAPED: [BlockId; 3] = [BLOCK_FERN, BLOCK_BRACKEN | PLANT_TOP, BLOCK_HOP];

fn cells() -> impl Iterator<Item = [i32; 3]> {
    (-12..12).flat_map(|x| (-12..12).map(move |z| [x, 40 + (x & 1), z]))
}

#[test]
fn every_shape_stays_inside_the_box_it_is_aimed_at() {
    let hang = Hanging { continues_below: true, cells_above: 1 };
    for block in SHAPED {
        for cell in cells() {
            let Some(shape) = shape(cell, block, form(block), hang) else {
                panic!("{} drew no shape", primitive_shared::types::block_name(block));
            };
            let here = spot(cell, block);
            let (lo, hi) = here.bounds();
            let inside = |p: [f32; 3]| (0..3).all(|a| p[a] >= lo[a] - 1e-4 && p[a] <= hi[a] + 1e-4);
            // A fern's fronds stand out over the cells round it, on
            // purpose (the module note): held to their spread from the
            // crown instead, and to the cell's floor and ceiling --
            // under the grass or through a block over the fern would be
            // a frond drawn inside something.
            let fronds = matches!(form(block), Form::Fern(_));
            let spread = |p: [f32; 3]| {
                let off = ((p[0] - here.middle[0]).powi(2) + (p[2] - here.middle[1]).powi(2)).sqrt();
                off <= FROND_SPREAD + 1e-4 && p[1] >= -1e-4 && p[1] <= 1.0 + 1e-4
            };
            for strip in &shape.strips {
                for corner in strip.corners {
                    if fronds {
                        assert!(spread(corner), "a frond of {block} at {cell:?} reaches {corner:?}, past its spread");
                    } else {
                        assert!(inside(corner), "a strip of {block} at {cell:?} reaches {corner:?}, outside {lo:?}..{hi:?}");
                    }
                }
            }
            // A box is on the texel grid, so it may round half a texel
            // past the box's own edge -- never more.
            let slack = 1.0 / 16.0;
            for cube in &shape.cubes {
                for axis in 0..3 {
                    assert!(cube.to[axis] > cube.from[axis], "an empty box in {block}");
                    assert!(
                        cube.from[axis] / 16.0 >= lo[axis] - slack && cube.to[axis] / 16.0 <= hi[axis] + slack,
                        "a box of {block} at {cell:?} runs {:?}..{:?}, outside {lo:?}..{hi:?}",
                        cube.from,
                        cube.to
                    );
                }
            }
        }
    }
}

/// "У папоротника не анимируется верхняя часть": the fronds of a fern and
/// of a bracken's top carry a reach, rising toward their tips, and still
/// wear the piece of the picture they wore stiff; a bracken's stalk bends
/// from where the cross under it left off.
#[test]
fn a_ferns_fronds_bend_in_the_wind_and_wear_the_picture_they_always_did() {
    use crate::engine::mesh::{rooted_at, PART_UV_BIT};
    use crate::engine::sway::{SWAY_SHIFT, SWAY_STEPS};
    let art = Art { shape: 300, tip: 301, tint: 0 };
    let reach_of = |v: &Vertex| (v.uv >> SWAY_SHIFT) & SWAY_STEPS;
    for block in [BLOCK_FERN, BLOCK_BRACKEN | PLANT_TOP] {
        for cell in cells().take(40) {
            let drawn = shape(cell, block, form(block), Hanging::default()).unwrap();
            let (mut swaying, mut stiff) = (Vec::new(), Vec::new());
            emit(&drawn, [0.0; 3], &art, 0xF0, rooted_at(block), &mut swaying, &mut Vec::new());
            emit(&drawn, [0.0; 3], &art, 0xF0, None, &mut stiff, &mut Vec::new());
            assert!(swaying.iter().all(|v| v.uv & PART_UV_BIT != 0), "a frond of {block} kept a coordinate with no room for the wind");
            assert!(swaying.iter().any(|v| reach_of(v) > 0), "no frond of {block} at {cell:?} moves in a wind");
            for (bent, still) in swaying.iter().zip(&stiff) {
                let (a, b) = (bent.uv(), still.uv());
                assert!((a[0] - b[0]).abs() <= 0.5 / 64.0 + 1e-6 && (a[1] - b[1]).abs() <= 0.5 / 64.0 + 1e-6, "{block}: {a:?} against {b:?}");
                assert_eq!(bent.tex_layer(), still.tex_layer());
            }
            // Further out along a frond is further from the root, never
            // nearer -- its drooping tip too, which is lower than its knee
            // and used to sway less than it (`Strip::along`).
            for frond in swaying[..drawn.strips.len() * 4].chunks(PIECES * 2 * 4) {
                let foot = Vec3::from(frond[0].position);
                let mut along: Vec<(f32, u32)> =
                    frond.iter().map(|v| (Vec3::from(v.position).distance(foot), reach_of(v))).collect();
                along.sort_by(|a, b| a.0.total_cmp(&b.0));
                assert!(along.windows(2).all(|w| w[1].1 + 1 >= w[0].1), "{block}: a reach fell out along a frond");
                let tip = along.last().unwrap().1;
                assert!(tip > along[0].1, "{block} at {cell:?}: the tip of a frond sways no further than its foot");
            }
        }
    }
    // The stalk's foot in the upper cell carries what the cross under it
    // carries at its top: one stalk, no kink at the seam.
    let top = BLOCK_BRACKEN | PLANT_TOP;
    let root = rooted_at(top).unwrap();
    assert_eq!(
        crate::engine::sway::reach_bits(root.reach(0.0)),
        crate::engine::sway::reach_bits(rooted_at(BLOCK_BRACKEN).unwrap().reach(1.0))
    );
}

/// **"Листья растут из одной точки."** Every frond of a fern left one
/// point at its middle, and a clump read as a pinwheel pinned to the grass.
/// Each leaves its own bud now, on a ring round the crown a hand across --
/// near it, on the ground, and no two from the same place.
#[test]
fn a_ferns_fronds_leave_a_ring_round_its_crown_and_not_one_point() {
    for cell in cells() {
        let fern = shape(cell, BLOCK_FERN, form(BLOCK_FERN), Hanging::default()).unwrap();
        // Four fronds of six pieces at the fewest: below that a fern is
        // a few sticks and not a clump.
        assert!(fern.strips.len() >= 24, "a fern of {} pieces", fern.strips.len());
        let middle = spot(cell, BLOCK_FERN).middle;
        let feet: Vec<[f32; 3]> = fern.strips.chunks(PIECES * 2).map(|frond| frond[0].corners[0]).collect();
        for rib in &feet {
            let off = ((rib[0] - middle[0]).powi(2) + (rib[2] - middle[1]).powi(2)).sqrt();
            assert!(
                (0.04..0.16).contains(&off) && rib[1] < 0.1,
                "a frond of the fern at {cell:?} starts at {rib:?}, {off} off its crown"
            );
        }
        for (i, a) in feet.iter().enumerate() {
            for b in &feet[i + 1..] {
                let apart = ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
                assert!(apart > 0.03, "two fronds of the fern at {cell:?} leave one point: {a:?} and {b:?}");
            }
        }
    }
}

#[test]
fn a_fern_is_four_to_six_long_nearly_straight_fronds_cut_to_their_picture() {
    // "Переделай папоротник, чтобы он был как на фото", then
    // "папоротник слишком маленький и листья не должны так сильно
    // загибаться": a clump of fronds each about a block long, leaving
    // the crown at a slant, straight for two thirds of its length and
    // its tip at most a little under its highest point. The first fern
    // drawn to the photograph was half a block across and bent its tips
    // back down to the grass. One whose strip is wider than the
    // picture's outline wears empty picture past its pinnae; and the old
    // palm-crown fern cost 30 to 42 pieces, so a redrawn one that costs
    // more is the photograph bought with the frame.
    for cell in cells() {
        let drawn = shape(cell, BLOCK_FERN, form(BLOCK_FERN), Hanging::default()).unwrap();
        let fronds = drawn.strips.len() / (PIECES * 2);
        assert_eq!(drawn.strips.len() % (PIECES * 2), 0, "a fern at {cell:?} with half a frond");
        assert!((4..=6).contains(&fronds), "a fern at {cell:?} of {fronds} fronds");
        assert!(drawn.strips.len() <= 42, "a fern at {cell:?} of {} pieces", drawn.strips.len());
        let middle = spot(cell, BLOCK_FERN).middle;
        let out = |p: [f32; 3]| ((p[0] - middle[0]).powi(2) + (p[2] - middle[1]).powi(2)).sqrt();
        let mut tallest = 0.0f32;
        for frond in drawn.strips.chunks(PIECES * 2) {
            // The rachis at its four knots: the first corner of each
            // piece's first half, and the last piece's far end.
            let mut rib: Vec<[f32; 3]> = frond.iter().step_by(2).map(|s| s.corners[0]).collect();
            rib.push(frond[(PIECES - 1) * 2].corners[1]);
            let top = rib.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
            let tip = rib[PIECES];
            let length: f32 = rib.windows(2).map(|w| Vec3::from(w[1]).distance(Vec3::from(w[0]))).sum();
            assert!(length > 0.7, "a frond of the fern at {cell:?} is {length} long: {rib:?}");
            assert!(top > rib[0][1] + 0.2, "a frond of the fern at {cell:?} never rises: {rib:?}");
            tallest = tallest.max(top);
            assert!(out(tip) > out(rib[0]) + 0.45, "a frond of the fern at {cell:?} does not reach out: {rib:?}");
            // At most a texel and a half under the top: a gentle droop,
            // never the tip back down at the grass.
            assert!(tip[1] >= top - 1.5 / 16.0, "the tip of a frond of the fern at {cell:?} drops: {rib:?}");
            // Straight for its first two thirds: the second piece turns
            // from the first by no more than a few degrees.
            let dir = |a: usize| (Vec3::from(rib[a + 1]) - Vec3::from(rib[a])).normalize();
            assert!(dir(0).dot(dir(1)) > 10f32.to_radians().cos(), "a frond of the fern at {cell:?} bends early: {rib:?}");
            for strip in frond {
                // The rachis is the picture's column 7 and the edges
                // are inside the outline, never past column 15.
                assert!((strip.uv[0][0] - RACHIS_U).abs() < 1e-6 && (strip.uv[1][0] - RACHIS_U).abs() < 1e-6);
                for uv in [strip.uv[2], strip.uv[3]] {
                    let reach = (uv[0] - RACHIS_U).abs() * 16.0;
                    assert!(reach <= FROND_OUTLINE[0] + 1e-4 && uv[0] >= 0.0 && uv[0] <= 15.0 / 16.0 + 1e-6);
                }
            }
        }
        // Knee high: the steepest frond of a clump stands at least half a
        // block over the grass.
        assert!(tallest > 0.45, "the fern at {cell:?} stands {tallest} high");
    }
}

#[test]
fn a_frond_picture_keeps_its_pinnae_inside_the_outline_its_strip_is_cut_to() {
    // The strip wears `FROND_OUTLINE` of the picture at each knot and
    // nothing past it: a pinna drawn wider than the outline is a pinna
    // cut off square in the middle of a frond. Read from the picture the
    // game ships, so redrawing it without `tools/textures/draw_fern.py` is caught.
    let png = crate::embedded::texture("plants/fern_frond.png").expect("the frond picture is embedded");
    let picture = image::load_from_memory(png).expect("the frond picture decodes").to_rgba8();
    assert_eq!(picture.dimensions(), (16, 16));
    let outline = |s: f32| -> f32 {
        let knot = (s * PIECES as f32).min(PIECES as f32 - 1e-4);
        let k = knot.floor() as usize;
        let t = knot - k as f32;
        FROND_OUTLINE[k] + (FROND_OUTLINE[k + 1] - FROND_OUTLINE[k]) * t
    };
    for y in 0..16u32 {
        // The row's narrower edge, out along the frond: its top.
        let s = (16 - y) as f32 / 16.0;
        for x in 0..16u32 {
            if picture.get_pixel(x, y)[3] == 0 {
                continue;
            }
            let reach = (x as f32 + if x as f32 >= RACHIS_U * 16.0 { 1.0 } else { 0.0 } - RACHIS_U * 16.0).abs();
            assert!(
                reach <= outline(s) + 1e-4,
                "texel ({x}, {y}) of the frond picture reaches {reach} texels from the rachis, past the outline's {}",
                outline(s)
            );
        }
    }
}

#[test]
fn a_brackens_fronds_leave_from_the_top_of_a_stalk_that_reaches_them() {
    // **"Папоротник висит в воздухе."** The bracken's top cell drew its
    // fronds from almost half way up with nothing under them, and the
    // stalk below ends at its own ceiling: a gap of daylight under every
    // bracken's leaves. Every frond must leave from the top of a stalk
    // that stands on the cell's floor.
    let top = BLOCK_BRACKEN | PLANT_TOP;
    for cell in cells() {
        let drawn = shape(cell, top, form(top), Hanging::default()).unwrap();
        let stalk = drawn.cubes.first().expect("a bracken's top with no stalk");
        assert_eq!(stalk.from[1], 0.0, "the stalk of a bracken at {cell:?} does not stand on its floor");
        for frond in drawn.strips.chunks(6) {
            let rib = frond[0].corners[0];
            assert!(
                rib[1] * 16.0 <= stalk.to[1] + 1.0,
                "a frond of the bracken at {cell:?} leaves at {} sixteenths, over a stalk {} tall",
                rib[1] * 16.0,
                stalk.to[1]
            );
        }
    }
}

#[test]
fn a_bine_runs_through_its_cell_floor_and_ends_in_a_tip() {
    let cell = [5, 60, 9];
    let running = vine(cell, Hanging { continues_below: true, cells_above: 1 });
    let below = vine([5, 59, 9], Hanging { continues_below: false, cells_above: 2 });
    assert_eq!(below.strips.len(), running.strips.len());
    for (a, last) in running.strips.iter().zip(&below.strips) {
        // The foot of each strand in the upper cell is the top of the same
        // strand in the lower one, which runs to the floor in its tip.
        assert_eq!([a.corners[0][0], a.corners[0][2]], [last.corners[3][0], last.corners[3][2]]);
        assert_eq!((a.corners[0][1], last.corners[3][1], last.corners[0][1]), (0.0, 1.0, 0.0));
        assert!(!a.tip && last.tip);
    }
}

/// **A texel of a bine is a sixteenth of a block, both ways.** "лианы на
/// деревьях растянуты (а точнее их текстура)" was a strand wearing its square
/// picture corner to corner down a quarter-block strip, every texel four times
/// as tall as wide; "текстура лианы выглядит слишком мелко" was the cure for
/// that, the picture four times down the cell, a texel a sixty-fourth. Measured
/// on every strip of every cell from its own corners and coordinates, so a
/// strand that came out any other size, either way, fails here.
#[test]
fn every_texel_of_a_bine_is_a_sixteenth_of_a_block_each_way() {
    for (cell, continues_below) in [([5, 60, 9], true), ([5, 59, 9], false), ([-3, 70, 12], true), ([40, 64, -7], false)] {
        let drawn = vine(cell, Hanging { continues_below, cells_above: 1 });
        assert_eq!(drawn.strips.len(), 2);
        for strip in &drawn.strips {
            let [c0, c1, _, c3] = strip.corners;
            let across = (c1[0] - c0[0]).hypot(c1[2] - c0[2]);
            let down = c3[1] - c0[1];
            // Texels a block, each way.
            let u = (strip.uv[1][0] - strip.uv[0][0]).abs() * 16.0 / across;
            let v = (strip.uv[0][1] - strip.uv[3][1]).abs() * 16.0 / down;
            assert!(
                (u - 16.0).abs() < 1e-3 && (v - 16.0).abs() < 1e-3,
                "a strand at {cell:?} wears {u:.2} texels a block across and {v:.2} down, not sixteen"
            );
        }
    }
}

#[test]
fn a_pot_is_narrower_than_its_cell_and_its_earth_is_where_the_plant_stands() {
    for (from, to, _) in POT_BOXES {
        for axis in [0, 2] {
            assert!(from[axis] >= 2.0 && to[axis] <= 14.0, "a box of the pot reaches its cell's wall: {from:?}..{to:?}");
        }
    }
    let earth = POT_BOXES.iter().find(|b| b.2).expect("earth in the pot");
    assert_eq!(earth.1[1] / 16.0, primitive_shared::types::POT_EARTH);
    let drop = primitive_shared::types::stand_drop(
        primitive_shared::types::BLOCK_FLOWER,
        primitive_shared::types::BLOCK_PLANTER,
        primitive_shared::types::BLOCK_AIR,
    );
    assert!((1.0 - drop - primitive_shared::types::POT_EARTH).abs() < 1e-6, "a flower in a pot stands {drop} down");
}

/// A fern's corners, emitted at `at` as the mesher emits them, with where
/// the wind puts each: read at the corner (`anchored` false, as it was) or
/// at the root the corner names (as it is).
fn fern_in_a_gale(at: [f32; 3], seconds: f64, anchored: bool) -> Vec<([f32; 3], [f32; 3])> {
    use crate::engine::mesh::rooted_at;
    use crate::engine::sway::{Breeze, Sway, ANCHOR_SHIFT, SWAY_SHIFT, SWAY_STEPS};
    use primitive_shared::raft::Wind;
    let art = Art { shape: 300, tip: 301, tint: 0 };
    let drawn = shape([3, 40, 7], BLOCK_FERN, form(BLOCK_FERN), Hanging::default()).unwrap();
    let mut vertices = Vec::new();
    emit(&drawn, at, &art, 0xF0, rooted_at(BLOCK_FERN), &mut vertices, &mut Vec::new());
    let breeze = Breeze::at(Wind { toward: 0.4, strength: 1.0 }, Sway::Full, [0.0; 3], seconds);
    vertices
        .iter()
        .map(|v| {
            let reach = (v.uv >> SWAY_SHIFT) & SWAY_STEPS;
            let anchor = if anchored { (v.uv >> ANCHOR_SHIFT) & 0xF } else { 0 };
            (v.position, breeze.offset_anchored(v.position, reach, anchor))
        })
        .collect()
}

/// «Папоротник и его головка двигаются немного отдельно»: the head, the
/// fronds and the stalk of one fern lean by one wind, each by its reach --
/// the plant bends as one piece rather than its parts drifting apart.
#[test]
fn a_fern_bends_as_one_piece_and_its_head_does_not_drift_off_its_fronds() {
    use crate::engine::sway::{SWAY_SHIFT, SWAY_STEPS};
    let at = [3.0, 40.0, 7.0];
    for frame in 0..24 {
        let seconds = frame as f64 * 0.21;
        let bent = fern_in_a_gale(at, seconds, true);
        // The lean per step of reach is the same for every corner.
        let art = Art { shape: 300, tip: 301, tint: 0 };
        let drawn = shape([3, 40, 7], BLOCK_FERN, form(BLOCK_FERN), Hanging::default()).unwrap();
        let mut vertices = Vec::new();
        emit(&drawn, at, &art, 0xF0, crate::engine::mesh::rooted_at(BLOCK_FERN), &mut vertices, &mut Vec::new());
        let mut per_step: Option<[f32; 2]> = None;
        for (v, (_, offset)) in vertices.iter().zip(&bent) {
            let reach = (v.uv >> SWAY_SHIFT) & SWAY_STEPS;
            if reach == 0 {
                continue;
            }
            // The sideways lean scales with the reach; the sink with its
            // square -- so the sideways part is the one to hold.
            let lean = [offset[0] / reach as f32, offset[2] / reach as f32];
            match per_step {
                None => per_step = Some(lean),
                Some(first) => assert!(
                    (lean[0] - first[0]).abs() < 1e-5 && (lean[1] - first[1]).abs() < 1e-5,
                    "a corner of the fern at {:?} leant {lean:?} a step against {first:?}",
                    v.position
                ),
            }
        }
        assert!(per_step.is_some(), "nothing on the fern moves");
    }
}

/// The before and after, as pictures: the fern from the side in one
/// moment of a gale, its corners bent the old way (left, each corner in
/// its own wind) and the new (right). Grey is the fern standing still.
/// `PRIMITIVE_SCENARIO_SHOTS=<dir> cargo test -p primitive_client --lib
/// fern_sway_before_and_after -- --ignored`
#[test]
#[ignore = "writes pictures; run by hand"]
fn fern_sway_before_and_after() {
    let Ok(dir) = std::env::var("PRIMITIVE_SCENARIO_SHOTS") else { return };
    let size = 320u32;
    let mut picture = image::RgbaImage::from_pixel(size * 2, size, image::Rgba([250, 248, 240, 255]));
    let at = [3.0, 40.0, 7.0];
    for (panel, anchored) in [(0u32, false), (1, true)] {
        let plot = |picture: &mut image::RgbaImage, p: [f32; 3], colour: [u8; 4]| {
            // Side view down the z axis, a block to 120 pixels, magnified
            // bend so the difference reads at a glance.
            let x = (p[0] - at[0] + 0.85) * 160.0;
            let y = size as f32 - (p[1] - at[1] + 0.2) * 220.0;
            for dx in 0..3 {
                for dy in 0..3 {
                    let (px, py) = (x as i32 + dx + (panel * size) as i32, y as i32 + dy);
                    if px >= (panel * size) as i32 && px < ((panel + 1) * size) as i32 && py >= 0 && py < size as i32 {
                        picture.put_pixel(px as u32, py as u32, image::Rgba(colour));
                    }
                }
            }
        };
        for (still, offset) in fern_in_a_gale(at, 3.7, anchored) {
            plot(&mut picture, still, [170, 170, 170, 255]);
            let bent = [still[0] + offset[0] * 3.0, still[1] + offset[1] * 3.0, still[2] + offset[2] * 3.0];
            plot(&mut picture, bent, if anchored { [40, 120, 40, 255] } else { [180, 60, 40, 255] });
        }
    }
    let path = std::path::Path::new(&dir).join("fern_sway_before_and_after.png");
    picture.save(&path).expect("the picture was not written");
    println!("wrote {}", path.display());
}

/// **"Гриб левитирует."** A mushroom and a toadstool are crosses drawn from
/// the floor of their cell, and both pictures ended their stalk a texel
/// short of the bottom row: every one stood a sixteenth over the ground it
/// grew from. The stalk reaches the bottom row now.
///
/// Asked of **every cross that stands on the ground** and not of the two
/// alone: a cross's quad starts at its cell's floor and its picture's
/// bottom row is that floor, so any of them drawn with air under it is the
/// same float. A hanging thing is held from its top and is left out.
#[test]
fn a_mushroom_stands_on_the_ground_and_not_a_texel_over_it() {
    use primitive_shared::types::{block_kind, block_name, is_cross, is_known_block};
    let named = |name: &str| (0..1024u16).find(|&id| is_known_block(id) && block_name(id) == name);
    let mut asked = Vec::new();
    for line in crate::embedded::BLOCKS_TOML.lines() {
        let Some((name, file)) = line.split_once('=') else { continue };
        let (name, file) = (name.trim(), file.trim());
        // A row with an icon of its own (`{ all = "...", item = "..." }`)
        // is read for the picture that stands in the world, `all`: the
        // mushroom's icon leans like every item and has nothing in its
        // bottom row, which is why it has a picture of its own to grow by.
        let file = match file.strip_prefix('{') {
            Some(table) => match table.split(',').find_map(|kv| kv.trim().strip_prefix("all")) {
                Some(rest) => rest.trim_start().trim_start_matches('=').trim(),
                None => continue,
            },
            None => file,
        };
        let file = file.trim_matches('"');
        if !file.ends_with(".png") || name.contains(['.', '[']) {
            continue;
        }
        let Some(id) = named(name) else { continue };
        if !is_cross(id) || crate::engine::mesh::rooted_at(id).is_some_and(|root| matches!(root, crate::engine::mesh::Root::Top { .. })) {
            continue;
        }
        let Some(png) = crate::embedded::texture(file) else { continue };
        let picture = image::load_from_memory(png).expect("the picture decodes").to_rgba8();
        let bottom = picture.height() - 1;
        asked.push(block_kind(id));
        assert!(
            (0..picture.width()).any(|x| picture.get_pixel(x, bottom)[3] > 0),
            "{name} ({file}): nothing in the bottom row, so it floats over its ground"
        );
    }
    for kind in [primitive_shared::types::BLOCK_MUSHROOM, primitive_shared::types::BLOCK_TOADSTOOL] {
        assert!(asked.contains(&kind), "{} was not asked", block_name(kind));
    }
}

/// **"Папоротник выглядит светлее других растений."** The fern's two
/// pictures -- the frond every frond and a bracken's top wear, and the whole
/// fern past the near line -- are no lighter than the lightest leaf of the
/// plants it grows among. Asked of the pictures and not of a photograph,
/// because the fern and its neighbours go through the same tint, light and
/// grade (`fern_repro::the_fern_among_its_neighbours` measured the rendered
/// fern at 1.19 times its picture and the tufts round it at 1.13 to 1.24), so
/// a picture lighter than all of theirs is a fern lighter than all of them
/// on the screen: 181 of luminance among 99 to 134, at noon in a meadow.
#[test]
fn a_ferns_pictures_are_no_lighter_than_the_leaves_it_grows_among() {
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/textures/plants"));
    // Mean Rec. 709 luminance of a picture's opaque texels.
    let luminance = |file: &str| -> f32 {
        let picture = image::open(dir.join(file)).unwrap_or_else(|e| panic!("{file}: {e}")).to_rgba8();
        let lit: Vec<f32> = picture
            .pixels()
            .filter(|p| p[3] > 127)
            .map(|p| 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]))
            .collect();
        lit.iter().sum::<f32>() / lit.len().max(1) as f32
    };
    // The leaves of a meadow and a wood's floor: no flower's petals, no
    // seed head's straw.
    let neighbours = ["grass_mesh.png", "high_grass.png", "nettle.png", "nettle_top.png", "plantain.png", "bilberry.png", "strawberry.png", "bracken.png"];
    let (lightest, name) = neighbours
        .iter()
        .map(|file| (luminance(file), *file))
        .fold((0.0f32, ""), |best, next| if next.0 > best.0 { next } else { best });
    for fern in ["fern_frond.png", "fern.png"] {
        let own = luminance(fern);
        assert!(own <= lightest, "{fern} is {own:.1} of luminance, lighter than every leaf round it ({name}, the lightest, {lightest:.1})");
    }
}
