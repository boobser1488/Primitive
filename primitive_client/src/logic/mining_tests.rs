use super::*;
use primitive_shared::quality::Quality;
// Planks rather than stone: stone cannot be broken by hand at all now
// (see `types::break_seconds`), so the slowest thing a bare hand can
// still get through is worked wood.
use primitive_shared::types::{BLOCK_DIRT, BLOCK_PLANKS, BLOCK_WATER};

const CELL: (i32, i32, i32) = (3, 4, 5);
const OTHER: (i32, i32, i32) = (9, 4, 5);

/// Mines until it breaks, capped so a bug cannot hang the test.
fn mine_to_completion(mining: &mut Mining, cell: (i32, i32, i32), block: BlockId) -> Option<(i32, i32, i32)> {
    for _ in 0..10_000 {
        if let Some(broken) = mining.update(Some((cell, block)), true, 1.0 / 60.0, None, Quality::PLAIN) {
            return Some(broken);
        }
    }
    None
}

#[test]
fn a_rock_face_waits_for_a_pick_and_then_gives_way() {
    use primitive_shared::types::{BLOCK_WEDGED_AXE, BLOCK_WEDGED_PICKAXE, BLOCK_STONE};
    // Bare-handed, stone is not a target at all: no progress, no
    // cracks, and no half-full bar to make the player think the
    // swing was doing something.
    let mut hands = Mining::new();
    for _ in 0..600 {
        assert_eq!(
            hands.update(Some((CELL, BLOCK_STONE)), true, 1.0 / 60.0, None, Quality::PLAIN),
            None
        );
    }
    assert_eq!(hands.progress(), 0.0);
    assert_eq!(hands.break_stage(), None);

    // With a wedged pick it is ordinary work...
    let mut flint = Mining::new();
    let mut frames = 0;
    let broke = loop {
        frames += 1;
        if let Some(cell) = flint.update(
            Some((CELL, BLOCK_STONE)),
            true,
            1.0 / 60.0,
            Some(BLOCK_WEDGED_PICKAXE),
            Quality::PLAIN,
        ) {
            break cell;
        }
        assert!(frames < 10_000, "a wedged pick never got through stone");
    };
    assert_eq!(broke, CELL);
    assert!(frames > 1, "a wedged pick went through rock instantly");

    // ...and the *wrong* tool is exactly as good as no tool. An axe
    // held against a rock face is a stone on a stick: no progress, no
    // cracks, nothing. The client has to agree with the server about
    // this or it would fill a progress bar the server then refuses.
    let mut axe = Mining::new();
    for _ in 0..600 {
        assert_eq!(
            axe.update(
                Some((CELL, BLOCK_STONE)),
                true,
                1.0 / 60.0,
                Some(BLOCK_WEDGED_AXE),
                Quality::PLAIN,
            ),
            None
        );
    }
    assert_eq!(axe.progress(), 0.0);
}

#[test]
fn an_axe_brings_a_standing_tree_down_and_a_pick_does_not() {
    use primitive_shared::types::{BLOCK_WEDGED_AXE, BLOCK_WEDGED_PICKAXE, BLOCK_LOG};
    let mut hands = Mining::new();
    for _ in 0..600 {
        assert_eq!(
            hands.update(Some((CELL, BLOCK_LOG)), true, 1.0 / 60.0, None, Quality::PLAIN),
            None,
            "a trunk came down to bare hands"
        );
    }
    let mut pick = Mining::new();
    for _ in 0..600 {
        assert_eq!(
            pick.update(
                Some((CELL, BLOCK_LOG)),
                true,
                1.0 / 60.0,
                Some(BLOCK_WEDGED_PICKAXE),
                Quality::PLAIN,
            ),
            None,
            "a pickaxe felled a tree"
        );
    }
    let mut axe = Mining::new();
    assert!(
        (0..10_000).any(|_| axe
            .update(
                Some((CELL, BLOCK_LOG)),
                true,
                1.0 / 60.0,
                Some(BLOCK_WEDGED_AXE),
                Quality::PLAIN,
            )
            .is_some()),
        "an axe never got through a trunk"
    );
}

#[test]
fn swapping_to_a_pick_mid_swing_does_not_lose_the_swing() {
    // The tool is re-read every frame (see `update`), so picking one
    // up while the button is down keeps the progress already made
    // and simply gets faster. Throwing it away would be the more
    // "correct" model and would feel like the game punishing you for
    // improving your equipment.
    use primitive_shared::types::BLOCK_WEDGED_PICKAXE;
    let mut mining = Mining::new();
    for _ in 0..10 {
        mining.update(Some((CELL, BLOCK_PLANKS)), true, 1.0 / 60.0, None, Quality::PLAIN);
    }
    let before = mining.progress();
    assert!(before > 0.0);
    mining.update(
        Some((CELL, BLOCK_PLANKS)),
        true,
        1.0 / 60.0,
        Some(BLOCK_WEDGED_PICKAXE),
        Quality::PLAIN,
    );
    assert!(mining.progress() > before);
}

#[test]
fn a_block_does_not_break_instantly() {
    let mut mining = Mining::new();
    assert_eq!(
        mining.update(Some((CELL, BLOCK_PLANKS)), true, 1.0 / 60.0, None, Quality::PLAIN),
        None,
        "one frame should not break stone"
    );
    assert!(mining.progress() > 0.0, "no progress was made");
    assert!(mining.progress() < 1.0);
}

#[test]
fn holding_long_enough_breaks_it_exactly_once() {
    let mut mining = Mining::new();
    assert_eq!(mine_to_completion(&mut mining, CELL, BLOCK_PLANKS), Some(CELL));
    // The button is still held, but the block is gone; without the
    // reset inside `update` this would fire again every frame until
    // the server's confirmation arrived.
    assert_eq!(mining.update(Some((CELL, BLOCK_PLANKS)), true, 1.0 / 60.0, None, Quality::PLAIN), None);
}

#[test]
fn a_rock_is_taken_apart_in_four_swings_and_the_four_cost_what_one_used_to() {
    // **The bar fills once per slice and the dig is the same length.**
    // A block that comes away in quarters (`dig::SLICES`) fills the bar
    // four times, each in a quarter of the seconds the whole block
    // always cost, and this is the arithmetic that says progression is
    // untouched: the number a copper pick improves on has not moved.
    //
    // The frames are counted rather than the seconds, so a change to
    // either end of `swing_seconds` shows up here as a count that is
    // not four times the slice.
    use primitive_shared::dig;
    use primitive_shared::types::{BLOCK_STONE, BLOCK_WEDGED_PICKAXE};
    const DT: f32 = 1.0 / 600.0;
    let pick = Some(BLOCK_WEDGED_PICKAXE);
    let frames_for = |block: BlockId| {
        let mut mining = Mining::new();
        let mut frames = 0;
        for _ in 0..200_000 {
            frames += 1;
            if mining.update(Some((CELL, block)), true, DT, pick, Quality::PLAIN).is_some() {
                return frames;
            }
        }
        panic!("a swing at {block:#x} never finished");
    };
    let mut block = BLOCK_STONE;
    let mut swings = 0;
    let mut frames = 0;
    loop {
        swings += 1;
        frames += frames_for(block);
        match dig::next_bite(block, dig::Side::PosX) {
            Some(next) => block = next,
            None => break,
        }
    }
    assert_eq!(swings, usize::from(dig::SLICES), "stone came apart in {swings} swings");
    let whole = primitive_shared::types::break_seconds_with(BLOCK_STONE, pick).unwrap();
    let dug = frames as f32 * DT;
    assert!(
        (dug - whole).abs() < 0.05,
        "four swings took {dug}s and the block has always taken {whole}s"
    );
}

#[test]
fn harder_blocks_take_longer() {
    let mut soft = Mining::new();
    let mut hard = Mining::new();
    // Ten frames, not twenty: breaking is twice as quick as it was,
    // and dirt now finishes inside a third of a second -- after
    // which its progress resets and the comparison is between a
    // second attempt and a first.
    for _ in 0..10 {
        soft.update(Some((CELL, BLOCK_DIRT)), true, 1.0 / 60.0, None, Quality::PLAIN);
        hard.update(Some((CELL, BLOCK_PLANKS)), true, 1.0 / 60.0, None, Quality::PLAIN);
    }
    assert!(
        soft.progress() > hard.progress(),
        "dirt ({}) should mine faster than planks ({})",
        soft.progress(),
        hard.progress()
    );
}

#[test]
fn letting_go_throws_the_progress_away() {
    let mut mining = Mining::new();
    for _ in 0..20 {
        mining.update(Some((CELL, BLOCK_PLANKS)), true, 1.0 / 60.0, None, Quality::PLAIN);
    }
    assert!(mining.progress() > 0.0);
    mining.update(Some((CELL, BLOCK_PLANKS)), false, 1.0 / 60.0, None, Quality::PLAIN);
    assert_eq!(mining.progress(), 0.0);
    assert_eq!(mining.target(), None);
}

#[test]
fn looking_at_a_different_block_starts_over() {
    let mut mining = Mining::new();
    for _ in 0..20 {
        mining.update(Some((CELL, BLOCK_PLANKS)), true, 1.0 / 60.0, None, Quality::PLAIN);
    }
    let partway = mining.progress();
    assert!(partway > 0.0);

    mining.update(Some((OTHER, BLOCK_PLANKS)), true, 1.0 / 60.0, None, Quality::PLAIN);
    assert_eq!(mining.target(), Some(OTHER));
    assert!(
        mining.progress() < partway,
        "progress followed the aim across: {} then {}",
        partway,
        mining.progress()
    );
}

#[test]
fn water_cannot_be_mined() {
    let mut mining = Mining::new();
    for _ in 0..600 {
        assert_eq!(mining.update(Some((CELL, BLOCK_WATER)), true, 1.0 / 60.0, None, Quality::PLAIN), None);
    }
    assert_eq!(mining.target(), None, "water should never become a target");
}

#[test]
fn aiming_at_nothing_is_not_a_target() {
    let mut mining = Mining::new();
    assert_eq!(mining.update(None, true, 1.0 / 60.0, None, Quality::PLAIN), None);
    assert_eq!(mining.target(), None);
}

#[test]
fn there_is_no_overlay_without_a_target() {
    let mining = Mining::new();
    let (mut v, mut i) = (Vec::new(), Vec::new());
    mining.build_overlay_into(glam::Vec3::ZERO, None, &mut v, &mut i);
    assert!(v.is_empty() && i.is_empty());
}

#[test]
fn a_fresh_target_is_outlined_but_uncracked() {
    let mut mining = Mining::new();
    mining.update(Some((CELL, BLOCK_PLANKS)), true, 0.0, None, Quality::PLAIN);
    let (mut v, mut i) = (Vec::new(), Vec::new());
    mining.build_overlay_into(glam::Vec3::ZERO, None, &mut v, &mut i);
    // A bar along each of the twelve edges, and every bar a box of six
    // faces of six indices.
    assert_eq!(i.len(), 12 * 6 * 6, "expected only the outline");
    assert!(!v.is_empty());
}

#[test]
fn the_cracks_deepen_as_the_block_gives_way() {
    let mut early = Mining::new();
    let mut late = Mining::new();
    early.update(Some((CELL, BLOCK_PLANKS)), true, 0.05, None, Quality::PLAIN);
    for _ in 0..100 {
        late.update(Some((CELL, BLOCK_PLANKS)), true, 1.0 / 60.0, None, Quality::PLAIN);
    }
    assert!(late.progress() > early.progress());
    assert!(
        late.break_stage() > early.break_stage(),
        "a nearly broken block should be showing a later stage: {:?} then {:?}",
        early.break_stage(),
        late.break_stage()
    );
}

#[test]
fn the_stage_stays_inside_the_textures_that_exist() {
    // `progress` is allowed to overshoot 1.0 by a frame before the
    // block gives, and indexing the texture table with it would be
    // an out-of-range layer -- which is a wrong texture at best.
    let mut mining = Mining::new();
    mining.update(Some((CELL, BLOCK_PLANKS)), true, 0.0, None, Quality::PLAIN);
    assert_eq!(mining.break_stage(), None, "an untouched block is not cracked");

    for progress in [0.01f32, 0.3, 0.7, 0.999, 1.0, 4.0] {
        // Set directly rather than mined up to: `update` would break
        // the block at 1.0 and clear the target, and what is being
        // checked here is the arithmetic, not the state machine.
        mining.progress = progress;
        let stage = mining.break_stage().expect("damage but no stage");
        assert!(
            stage < crate::engine::texture::BREAK_STAGES,
            "progress {progress} asked for stage {stage}"
        );
    }
}

#[test]
fn the_crack_overlay_is_cut_to_each_part_of_a_model_at_one_scale() {
    // **Cut, not squeezed.** The player was once asked, chose squeezed,
    // saw it, and asked for it cut ("не сжимай текстуру удаления а
    // обрезай ее"). So a face wears as much of the crack picture as it
    // is large: a part half a block tall shows half the pattern, never
    // the whole of it pressed flat.
    use primitive_shared::types::BLOCK_TABLE;
    let mut mining = Mining::new();
    mining.update(Some((CELL, BLOCK_TABLE)), true, 1.0 / 60.0, None, Quality::PLAIN);
    assert!(mining.break_stage().is_some(), "no damage to draw");
    let (mut v, mut i) = (Vec::new(), Vec::new());
    mining.build_break_mesh_into(glam::Vec3::ZERO, 7, &crate::engine::texture::FaceLayers::empty_for_test(), None, &mut v, &mut i);
    assert!(
        v.len() / 4 > 6,
        "the table got the six faces of a box instead of its parts: {} quads",
        v.len() / 4
    );
    assert_eq!(i.len(), v.len() / 4 * 6);
    let mut small = 0;
    for quad in v.chunks_exact(4) {
        assert!(quad.iter().all(|vertex| vertex.tex_layer() == 7), "a face sampled another layer");
        let extent = |axis: usize| {
            let values = quad.iter().map(|vertex| vertex.position[axis]);
            values.clone().fold(f32::MIN, f32::max) - values.fold(f32::MAX, f32::min)
        };
        let largest = (0..3).map(extent).fold(0.0, f32::max);
        let span: [f32; 2] = std::array::from_fn(|axis| {
            let values = quad.iter().map(|vertex| vertex.uv()[axis]);
            values.clone().fold(f32::MIN, f32::max) - values.fold(f32::MAX, f32::min)
        });
        // No stretch: neither way does the picture cover more of itself
        // than the face covers of a block (a sixteenth of slack, for the
        // texel the crop is snapped to).
        for worn in span {
            assert!(
                worn <= largest + 1.0 / 16.0 + 1e-3,
                "a face at most {largest:.3} across wears {worn:.3} of the cracks: squeezed"
            );
        }
        // Half a block and the two bites its box is grown by: the smallest
        // part of the table a crack is drawn on is its apron, half a block
        // long -- the leg tops and the apron ends are buried in the board
        // and the legs, and take none (`seen_faces`).
        small += usize::from(largest > 0.0 && largest <= 0.5 + 2.0 * crate::engine::mesh::BITE / 16.0 + 1e-4);
    }
    assert!(small > 0, "no part of the table was half a block or less, so nothing here could have been squeezed");
}

#[test]
fn a_carcass_cracks_as_one_picture_cut_across_the_body_and_not_one_on_every_box() {
    // The owner, butchering: every part of the animal cracked at once --
    // each hoof, ear and flank wore the whole crack picture of its own.
    use primitive_shared::types::{BLOCK_CARCASS_HORSE, BLOCK_CARCASS_SHEEP};
    for carcass in [BLOCK_CARCASS_HORSE, BLOCK_CARCASS_SHEEP] {
        let mut mining = Mining::new();
        mining.update(Some((CELL, carcass)), true, 1.0 / 60.0, None, Quality::PLAIN);
        mining.progress = 0.5;
        let (mut v, mut i) = (Vec::new(), Vec::new());
        let layers = crate::engine::texture::FaceLayers::empty_for_test();
        mining.build_break_mesh_into(glam::Vec3::ZERO, 7, &layers, None, &mut v, &mut i);
        assert!(v.len() / 4 > 6, "{carcass:#x}: the cracks are not on the body's parts");
        let mut small = 0;
        for quad in v.chunks_exact(4) {
            let extent = |axis: usize| {
                let values = quad.iter().map(|vertex| vertex.position[axis]);
                values.clone().fold(f32::MIN, f32::max) - values.fold(f32::MAX, f32::min)
            };
            let largest = (0..3).map(extent).fold(0.0, f32::max);
            for axis in 0..2 {
                let values = quad.iter().map(|vertex| vertex.uv()[axis]);
                let worn = values.clone().fold(f32::MIN, f32::max) - values.fold(f32::MAX, f32::min);
                assert!(
                    worn <= largest + 1.0 / 16.0 + 1e-3,
                    "{carcass:#x}: a face {largest:.3} across wears {worn:.3} of the crack picture -- a whole crack of its own"
                );
            }
            small += usize::from(largest > 0.0 && largest <= 0.25);
        }
        assert!(small > 0, "{carcass:#x}: no part small enough to have shown a squeezed crack");
    }
}

#[test]
fn a_layer_of_snow_shows_the_bottom_of_the_cracks_rather_than_all_of_them_flattened() {
    use primitive_shared::types::{with_layers, BLOCK_SNOW};
    let snow = with_layers(BLOCK_SNOW, 2);
    let mut mining = Mining::new();
    mining.update(Some((CELL, snow)), true, 1.0 / 60.0, None, Quality::PLAIN);
    assert!(mining.break_stage().is_some(), "no damage to draw");
    let (mut v, mut i) = (Vec::new(), Vec::new());
    mining.build_break_mesh_into(glam::Vec3::ZERO, 7, &crate::engine::texture::FaceLayers::empty_for_test(), None, &mut v, &mut i);
    assert!(!v.is_empty(), "the snow drew no cracks");
    let mut sides = 0;
    for quad in v.chunks_exact(4) {
        let ys = quad.iter().map(|vertex| vertex.position[1]);
        let height = ys.clone().fold(f32::MIN, f32::max) - ys.fold(f32::MAX, f32::min);
        if height < 1e-4 {
            continue;
        }
        sides += 1;
        let vs = quad.iter().map(|vertex| vertex.uv()[1]);
        let (lo, hi) = (vs.clone().fold(f32::MAX, f32::min), vs.fold(f32::MIN, f32::max));
        assert!((hi - lo - height).abs() < 1e-3, "a side {height} tall wears {lo}..{hi} of the cracks");
        // The bottom of the picture: v runs down the image.
        assert!((hi - 1.0).abs() < 1e-3, "the side wears {lo}..{hi}, not the picture's bottom");
    }
    assert_eq!(sides, 4, "a layer of snow has four sides");
}

#[test]
fn cracks_follow_the_shape_rather_than_boxing_it() {
    // The bug: everything got the six faces of its *target box*.
    // A tuft of grass nearly fills its cell, so hitting a blade put
    // a metre cube of cracks in the air around it; a stone lying on
    // the ground is a wafer, so its four side faces were the crack
    // texture squashed into eight hundredths of its height.
    use primitive_shared::types::{BLOCK_PEBBLE, BLOCK_TALL_GRASS};

    let quads = |block| {
        let mut mining = Mining::new();
        // One frame only: grass and a loose stone come apart in a
        // fraction of a second, and `update` clears the target the
        // moment they do.
        mining.update(Some((CELL, block)), true, 1.0 / 60.0, None, Quality::PLAIN);
        assert!(mining.break_stage().is_some(), "no damage to draw");
        let (mut v, mut i) = (Vec::new(), Vec::new());
        mining.build_break_mesh_into(glam::Vec3::ZERO, 7, &crate::engine::texture::FaceLayers::empty_for_test(), None, &mut v, &mut i);
        assert!(!v.is_empty(), "nothing was drawn at all");
        (v.len() / 4, v)
    };

    // Two crossed planes: two quads, not the six of a box -- and not
    // the four it used to be either. The second winding of each was
    // the same triangles in the same place, since the pass does not
    // cull, and two copies of a *multiplied* crack come out squared:
    // a tuft of grass was visibly darker at the same damage than
    // everything else in the world.
    let (grass_quads, grass) = quads(BLOCK_TALL_GRASS);
    assert_eq!(grass_quads, 2, "grass got a box instead of its planes");

    // A stone cracks on the stone: every face of the surface the mesher
    // stands up out of its picture (`engine::relief`), not the six faces
    // of a wafer -- and, since the stone got a thickness, not the one flat
    // quad either, which lay under the stone's top and was hidden by it.
    let (pebble_quads, pebble) = quads(BLOCK_PEBBLE);
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let relief = layers.relief(BLOCK_PEBBLE).expect("a pebble has a thickness");
    assert_eq!(pebble_quads, relief.exact.len(), "a stone cracked on something other than its surface");

    // A carcass cracks along the animal: one quad per face of every
    // part of the model, standing as tall as the animal is wide, and
    // never the six faces of the slab its table row describes.
    let boar = primitive_shared::types::BLOCK_CARCASS_BOAR;
    let (boar_quads, body) = quads(boar);
    let parts = crate::logic::animal_model::parts(primitive_shared::animals::Species::Boar).len();
    assert_eq!(boar_quads, parts * 6, "a carcass got a box instead of the animal");
    let low = body.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
    let high = body.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
    assert!(high - low > 0.5, "the cracks lie flat under the animal: {} tall", high - low);
    // ...and inside what is aimed at, which is what a crack is the
    // inverse of: a crack corner outside the aim box is damage drawn
    // where the stone cannot be hit.
    let (lo, hi) = primitive_shared::geometry::block_box_for_aim(BLOCK_PEBBLE, CELL.0, CELL.1, CELL.2, false)
        .expect("a pebble can be aimed at");
    for vertex in &pebble {
        for axis in 0..3 {
            assert!(
                (lo[axis] - 1e-4..=hi[axis] + 1e-4).contains(&vertex.position[axis]),
                "a crack on the stone left its aim box on axis {axis}: {:?} outside {lo:?}..{hi:?}",
                vertex.position
            );
        }
    }
    let tallest = pebble.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max) - CELL.1 as f32;
    assert!(tallest > 0.05, "the stone's cracks lie flat under a stone that stands up: {tallest}");

    // The grass cracks stand where the grass does, which is the
    // whole point of sharing the shape: no corner outside the cell.
    let cell_origin = [CELL.0 as f32, CELL.1 as f32, CELL.2 as f32];
    for vertex in &grass {
        for axis in [0usize, 1, 2] {
            let local = vertex.position[axis] - cell_origin[axis];
            assert!(
                (-0.01..=1.01).contains(&local),
                "a crack corner left the cell on axis {axis}: {local}"
            );
        }
    }
}

#[test]
fn the_cracks_on_an_open_chest_are_on_the_lid_where_the_lid_is() {
    // The report: the mining overlay drew the lid shut while it stood
    // open -- a lid of cracks lying across the open box. The cracks come
    // from the same two pieces the frame draws an open chest in.
    use primitive_shared::types::BLOCK_CHEST;
    let mut mining = Mining::new();
    for _ in 0..100 {
        mining.update(Some((CELL, BLOCK_CHEST)), true, 1.0 / 60.0, None, Quality::PLAIN);
    }
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let cracks = |lid: Option<f32>| {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        mining.build_break_mesh_into(glam::Vec3::ZERO, 7, &layers, lid, &mut v, &mut i);
        assert!(!v.is_empty(), "no cracks on a chest");
        v
    };
    // The same drawing the frame makes of the chest, for comparison.
    let drawn = |lid: Option<f32>| {
        let at = [CELL.0 as f32, CELL.1 as f32, CELL.2 as f32];
        let (mut v, mut i) = (Vec::new(), Vec::new());
        match lid {
            Some(angle) => {
                crate::engine::mesh::furniture_block_hinged(at, BLOCK_CHEST, false, crate::engine::mesh::Hinged::Bodied, &layers, 0xFF, &mut v, &mut i);
                crate::engine::mesh::chest_lid_block(at, BLOCK_CHEST, angle, &layers, 0xFF, &mut v, &mut i);
            }
            None => crate::engine::mesh::furniture_block(at, BLOCK_CHEST, false, &layers, 0xFF, &mut v, &mut i),
        }
        v
    };
    let top = |v: &[crate::engine::mesh::Vertex]| v.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
    let open = crate::engine::mesh::LID_OPEN;
    let (shut, up) = (cracks(None), cracks(Some(open)));
    assert!((top(&shut) - top(&drawn(None))).abs() < 1e-4, "the shut chest is not cracked where it is drawn");
    assert!(
        (top(&up) - top(&drawn(Some(open)))).abs() < 1e-4,
        "the open lid is drawn up to {} and cracked up to {}",
        top(&drawn(Some(open))),
        top(&up)
    );
    assert!(top(&up) > top(&shut) + 0.1, "the cracks did not go up with the lid");
}

#[test]
fn the_crack_overlay_covers_every_face_of_the_block() {
    let mut mining = Mining::new();
    for _ in 0..100 {
        mining.update(Some((CELL, BLOCK_PLANKS)), true, 1.0 / 60.0, None, Quality::PLAIN);
    }
    let (mut v, mut i) = (Vec::new(), Vec::new());
    mining.build_break_mesh_into(glam::Vec3::ZERO, 7, &crate::engine::texture::FaceLayers::empty_for_test(), None, &mut v, &mut i);
    assert_eq!(v.len(), 6 * 4, "one quad per face");
    assert_eq!(i.len(), 6 * 6);
    assert!(
        v.iter().all(|vertex| vertex.tex_layer() == 7),
        "the overlay sampled something other than the stage it was given"
    );
    // Every vertex sits *on* the block it is cracking, exactly --
    // not floating in front of it. An offset here is what made the
    // damage read as a decal hanging on a cushion of air when the
    // face was seen at an angle; the pipeline's depth bias does that
    // job now, and it moves the comparison rather than the corner.
    for vertex in &v {
        for axis in 0..3 {
            let cell = [CELL.0, CELL.1, CELL.2][axis] as f32;
            let local = vertex.position[axis] - cell;
            assert!(
                (0.0..=1.0).contains(&local),
                "a crack vertex left the block's own surface: {:?}",
                vertex.position
            );
        }
    }

    // Nothing to draw before the first hit lands.
    let (mut v, mut i) = (Vec::new(), Vec::new());
    Mining::new().build_break_mesh_into(glam::Vec3::ZERO, 7, &crate::engine::texture::FaceLayers::empty_for_test(), None, &mut v, &mut i);
    assert!(v.is_empty() && i.is_empty());
}

#[test]
fn every_overlay_index_points_at_a_real_vertex() {
    // A stray index is a GPU-side crash rather than a wrong pixel,
    // so it is worth asserting rather than eyeballing.
    let mut mining = Mining::new();
    for _ in 0..100 {
        mining.update(Some((CELL, BLOCK_PLANKS)), true, 1.0 / 60.0, None, Quality::PLAIN);
    }
    let (mut v, mut i) = (Vec::new(), Vec::new());
    mining.build_overlay_into(glam::Vec3::ZERO, None, &mut v, &mut i);
    assert!(!i.is_empty());
    assert!(i.iter().all(|&index| (index as usize) < v.len()));
    assert_eq!(i.len() % 3, 0, "indices must form whole triangles");
}

#[test]
fn the_overlay_sits_on_the_block_it_targets() {
    let mut mining = Mining::new();
    mining.update(Some((CELL, BLOCK_PLANKS)), true, 0.5, None, Quality::PLAIN);
    let (mut v, mut i) = (Vec::new(), Vec::new());
    mining.build_overlay_into(glam::Vec3::ZERO, None, &mut v, &mut i);

    for vertex in &v {
        for axis in 0..3 {
            let low = [CELL.0, CELL.1, CELL.2][axis] as f32 - 0.1;
            let high = low + 1.2;
            assert!(
                vertex.position[axis] >= low && vertex.position[axis] <= high,
                "overlay vertex {:?} is not on the target block",
                vertex.position
            );
        }
    }
}

#[test]
fn every_face_of_the_basis_is_right_handed() {
    // u x v must be the outward normal, or that face's quads are
    // wound backwards and the back-face cull eats them.
    for face in 0..6 {
        let (_, u, v, normal) = face_basis(face);
        let cross = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        assert_eq!(
            cross, normal,
            "face {face}: u x v = {cross:?} but the normal is {normal:?}"
        );
    }
}

/// The outline carries no picture.
///
/// **Two kinds of geometry share the actor pipeline** since players
/// started wearing a skin: a player, and this. The shader tells them
/// apart by the texture coordinate, so an outline that arrived with
/// a plausible-looking one would come out wearing a piece of
/// somebody's sleeve. See `remote_players::UNTEXTURED`.
#[test]
fn the_block_outline_carries_no_picture() {
    let mut mining = Mining::default();
    mining.update(Some((CELL, BLOCK_DIRT)), true, 1.0 / 60.0, None, Quality::PLAIN);
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    mining.build_overlay_into(glam::Vec3::ZERO, None, &mut vertices, &mut indices);
    assert!(!vertices.is_empty(), "nothing was drawn round the target block");
    for v in &vertices {
        assert_eq!(
            v.uv,
            crate::net::remote_players::UNTEXTURED,
            "an outline corner asks for a texture",
        );
    }
}

/// The outline round whatever `mining` is aimed at, as triangles that
/// face the eye (`Ccw`, the actor pipeline culls the rest).
fn outline_of(cell: (i32, i32, i32), block: BlockId) -> Vec<[glam::Vec3; 3]> {
    let mut mining = Mining::new();
    let tool = [None, Some(primitive_shared::types::BLOCK_IRON_AXE), Some(primitive_shared::types::BLOCK_IRON_PICKAXE)]
        .into_iter()
        .find(|&tool| primitive_shared::types::break_seconds_with(block, tool).is_some())
        .flatten();
    mining.update(Some((cell, block)), true, 0.0, tool, Quality::PLAIN);
    assert_eq!(mining.target(), Some(cell), "{block} cannot be aimed at to be outlined");
    let (mut v, mut i) = (Vec::new(), Vec::new());
    mining.build_overlay_into(glam::Vec3::ZERO, None, &mut v, &mut i);
    i.chunks_exact(3).map(|t| t.iter().map(|&k| glam::Vec3::from(v[k as usize].position)).collect::<Vec<_>>()).map(|t| [t[0], t[1], t[2]]).collect()
}

/// Where a ray from `from` along `dir` meets a triangle wound toward it.
fn hit(from: glam::Vec3, dir: glam::Vec3, tri: &[glam::Vec3; 3]) -> Option<f32> {
    let (e1, e2) = (tri[1] - tri[0], tri[2] - tri[0]);
    if e1.cross(e2).dot(dir) >= 0.0 {
        return None;
    }
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let t0 = from - tri[0];
    let u = t0.dot(p) / det;
    let q = t0.cross(e1);
    let v = dir.dot(q) / det;
    if !(-1e-6..=1.0 + 1e-6).contains(&u) || v < -1e-6 || u + v > 1.0 + 1e-6 {
        return None;
    }
    Some(e2.dot(q) / det)
}

/// The six faces of a box as triangles wound outward.
fn box_faces(lo: glam::Vec3, hi: glam::Vec3) -> Vec<[glam::Vec3; 3]> {
    let mut out = Vec::new();
    for face in 0..6 {
        let (o, u, v, _) = face_basis(face);
        let c = |cu: f32, cv: f32| glam::Vec3::from(std::array::from_fn::<f32, 3, _>(|i| lo[i] + (o[i] + u[i] * cu + v[i] * cv) * (hi[i] - lo[i])));
        out.push([c(0.0, 0.0), c(1.0, 0.0), c(1.0, 1.0)]);
        out.push([c(0.0, 0.0), c(1.0, 1.0), c(0.0, 1.0)]);
    }
    out
}

/// Whether the first thing a ray from outside meets on its way to
/// `point` is the outline, rather than the block it is round.
fn outline_first(outline: &[[glam::Vec3; 3]], solid: &[[glam::Vec3; 3]], point: glam::Vec3, toward_eye: glam::Vec3) -> bool {
    let dir = -toward_eye.normalize();
    let from = point - dir * 4.0;
    let nearest = |tris: &[[glam::Vec3; 3]]| tris.iter().filter_map(|t| hit(from, dir, t)).fold(f32::MAX, f32::min);
    let (line, block) = (nearest(outline), nearest(solid));
    line < f32::MAX && line <= block + 1e-5
}

/// **Every edge of the outline is one solid line, and every corner is
/// closed, from wherever the edge can be seen.**
///
/// "Контур выделенного блока рисуется по одной грани на сторону и не
/// учитывает углы." The outline was four flat strips inside each face,
/// each lifted off its face along that face's own normal; at an edge the
/// strip over the top and the strip over the side were lifted two
/// different ways, and the block's own edge showed between them -- two
/// dark lines with a pale one in the middle, and a notch at every corner.
/// So this looks at every point along the twelve edges, and at the eight
/// corners, from every side the edge is seen from (anywhere between its
/// two faces, and leaning along it), and asks what a ray meets first.
#[test]
fn every_edge_and_corner_of_the_outline_is_one_solid_line_from_every_side() {
    use glam::Vec3;
    let lo = Vec3::new(CELL.0 as f32, CELL.1 as f32, CELL.2 as f32);
    let hi = lo + Vec3::ONE;
    let outline = outline_of(CELL, BLOCK_PLANKS);
    let solid = box_faces(lo, hi);
    let axes = [Vec3::X, Vec3::Y, Vec3::Z];
    let mut gaps = Vec::new();
    for along in 0..3 {
        let (a, b) = ((along + 1) % 3, (along + 2) % 3);
        for (sa, sb) in [(-1.0f32, -1.0f32), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
            let (na, nb) = (axes[a] * sa, axes[b] * sb);
            for step in 1..20 {
                let mut point = (lo + hi) * 0.5 + (na + nb) * 0.5;
                point[along] = lo[along] + step as f32 / 20.0;
                for degrees in [8.0f32, 30.0, 45.0, 60.0, 82.0] {
                    let r = degrees.to_radians();
                    for lean in [-0.5f32, 0.0, 0.5] {
                        let eye = na * r.cos() + nb * r.sin() + axes[along] * lean;
                        if !outline_first(&outline, &solid, point, eye) {
                            gaps.push((point, eye));
                        }
                    }
                }
            }
        }
    }
    for corner in 0..8 {
        let sign = |bit: usize| if corner >> bit & 1 == 1 { 1.0f32 } else { -1.0 };
        let normal = Vec3::new(sign(0), sign(1), sign(2));
        let point = (lo + hi) * 0.5 + normal * 0.5;
        for eye in [normal, normal + Vec3::new(sign(0), 0.0, 0.0) * 2.0, normal + Vec3::new(0.0, sign(1), 0.0) * 2.0, normal + Vec3::new(0.0, 0.0, sign(2)) * 2.0] {
            if !outline_first(&outline, &solid, point, eye) {
                gaps.push((point, eye));
            }
        }
    }
    assert!(gaps.is_empty(), "{} sights of an edge or a corner see the block through the outline, e.g. {:?}", gaps.len(), &gaps[..gaps.len().min(4)]);
}

/// **A model is outlined round its parts, not round its cell.**
///
/// "Контур мебели и 3D-моделей должен идти по модели." A table was
/// outlined as the box of its row -- the whole cell, a metre cube of
/// lines standing in the air round a board on four legs. So every corner
/// of every face the mesher draws for a table, a chest, a chair, a jug
/// and a barrel has to be inside a bar of the outline, and nothing of
/// the outline may stand further from the model than a bar reaches.
#[test]
fn a_model_is_outlined_round_its_parts_and_not_round_its_cell() {
    use glam::Vec3;
    use primitive_shared::types::{faced, Facing, BLOCK_BARREL, BLOCK_CHAIR, BLOCK_CHEST, BLOCK_JUG, BLOCK_TABLE};
    for block in [BLOCK_TABLE, faced(BLOCK_CHEST, Facing::East), faced(BLOCK_CHAIR, Facing::South), BLOCK_JUG, BLOCK_BARREL] {
        let at = [CELL.0 as f32, CELL.1 as f32, CELL.2 as f32];
        let faces = model_faces(block, CELL, at, None, None).expect("a model");
        let outline = outline_of(CELL, block);
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for face in &faces {
            for (corner, _) in face {
                lo = lo.min(Vec3::from(*corner));
                hi = hi.max(Vec3::from(*corner));
            }
        }
        let reach = SURFACE_OFFSET * 2.0 + 1e-4;
        for tri in &outline {
            for p in tri {
                assert!(
                    (p.cmpge(lo - Vec3::splat(reach)) & p.cmple(hi + Vec3::splat(reach))).all(),
                    "{block}: the outline stands at {p}, outside the model's {lo}..{hi}"
                );
            }
        }
        // A corner of a face is framed when a ray straight at it, from
        // outside the face, meets the outline before it meets the face.
        let solid: Vec<[Vec3; 3]> = faces
            .iter()
            .flat_map(|f| {
                let c = f.map(|(p, _)| Vec3::from(p));
                [[c[0], c[1], c[2]], [c[0], c[2], c[3]]]
            })
            .collect();
        for face in &faces {
            let c = face.map(|(p, _)| Vec3::from(p));
            let normal = (c[1] - c[0]).cross(c[2] - c[1]).normalize();
            for corner in c {
                let a = (corner - (c[0] + c[1] + c[2] + c[3]) * 0.25).normalize() * 0.3;
                // A corner another part stands in front of -- a leg's top
                // inside the board -- is not anything's to frame.
                let dir = -(normal + a).normalize();
                let from = corner - dir * 4.0;
                if solid.iter().filter_map(|t| hit(from, dir, t)).any(|d| d < 4.0 - 1e-3) {
                    continue;
                }
                assert!(
                    outline_first(&outline, &solid, corner, normal + a),
                    "{block}: the corner {corner} of a face toward {normal} is not outlined"
                );
            }
        }
    }
}

/// **No crack is drawn on a face another part of the model is pressed
/// against, or on the floor under it.**
///
/// "Мерцание наложенных текстур: трещины." Every box of a model is grown by a
/// bite (`mesh::BITE`), so where two parts meet each face is buried two bites
/// deep in the other -- which the depth test settles for the model itself.
/// The cracks win the depth test by a bias (`crack_pipeline`), and two bites
/// is inside the bias at most angles: the crack on the top of a leg came
/// through the underside of the board, and the crack on the underside of a
/// leg through the grass round its foot, coming and going as the head moved.
/// `outline_repro::where_the_cracks_come_through` photographed it. So every
/// crack quad on a model of whole boxes is asked: just in front of it, past
/// the bites, is there another box of the model? There must not be.
#[test]
fn no_crack_is_drawn_where_another_part_of_the_model_covers_the_face() {
    use glam::Vec3;
    use primitive_shared::types::{faced, Facing, BLOCK_CHEST, BLOCK_STOOL, BLOCK_TABLE, BLOCK_WORKBENCH};
    for block in [BLOCK_TABLE, BLOCK_STOOL, faced(BLOCK_CHEST, Facing::East), faced(BLOCK_WORKBENCH, Facing::South)] {
        let at = [CELL.0 as f32, CELL.1 as f32, CELL.2 as f32];
        let faces = model_faces(block, CELL, at, None, None).expect("a model");
        assert_eq!(faces.len() % 6, 0, "{block}: not whole boxes");
        // The model's boxes, six faces each as `push_box` emits them.
        let boxes: Vec<(Vec3, Vec3)> = faces
            .chunks_exact(6)
            .map(|b| {
                b.iter().flat_map(|f| f.iter().map(|(p, _)| Vec3::from(*p))).fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), p| (lo.min(p), hi.max(p)))
            })
            .collect();
        let mut mining = Mining::new();
        let tool = [None, Some(primitive_shared::types::BLOCK_IRON_AXE)]
            .into_iter()
            .find(|&tool| primitive_shared::types::break_seconds_with(block, tool).is_some())
            .flatten();
        mining.update(Some((CELL, block)), true, 1.0 / 60.0, tool, Quality::PLAIN);
        assert!(mining.break_stage().is_some(), "{block}: no damage to draw");
        let (mut v, mut i) = (Vec::new(), Vec::new());
        mining.build_break_mesh_into(glam::Vec3::ZERO, 7, &crate::engine::texture::FaceLayers::empty_for_test(), None, &mut v, &mut i);
        assert!(!v.is_empty(), "{block}: no cracks at all");
        let past = 3.0 * crate::engine::mesh::BITE / 16.0;
        for quad in v.chunks_exact(4) {
            let c = [0, 1, 2, 3].map(|k| Vec3::from(quad[k].position));
            let normal = (c[1] - c[0]).cross(c[2] - c[1]).normalize();
            let centre = (c[0] + c[1] + c[2] + c[3]) * 0.25;
            assert!(!(normal.y < -0.999 && (centre.y - at[1]).abs() < past), "{block}: a crack under the model, on the floor at {centre}");
            // Covered all over: every point of a grid on it, just in front.
            let covered = (0..25).all(|k| {
                let (u, v) = ((k % 5) as f32 * 0.2 + 0.1, (k / 5) as f32 * 0.2 + 0.1);
                let front = c[0] + (c[1] - c[0]) * u + (c[3] - c[0]) * v + normal * past;
                boxes.iter().any(|&(lo, hi)| (front.cmpgt(lo + Vec3::splat(1e-5)) & front.cmplt(hi - Vec3::splat(1e-5))).all())
            });
            assert!(!covered, "{block}: a crack at {centre} facing {normal} is under another part of the model");
        }
    }
}

/// **...and every face that can be seen keeps its crack.** The other half of
/// `no_crack_is_drawn_where_another_part_of_the_model_covers_the_face`: the
/// first way of finding a model's boxes took any six faces in a row that
/// pointed six ways for a box, and one made of three of a jug's parts stood
/// in front of the jug's whole side -- the side cracked in no picture. So
/// every face any part of which is seen straight on from outside, with
/// nothing of the model in front of it, has to be among the faces
/// `seen_faces` keeps.
#[test]
fn every_face_of_a_model_that_can_be_seen_keeps_its_crack() {
    use glam::Vec3;
    use primitive_shared::types::{faced, Facing, BLOCK_BARREL, BLOCK_CHAIR, BLOCK_CHEST, BLOCK_JUG, BLOCK_STOOL, BLOCK_TABLE, BLOCK_WORKBENCH};
    use primitive_shared::types::bed_half;
    for block in [
        BLOCK_TABLE,
        BLOCK_STOOL,
        BLOCK_JUG,
        BLOCK_BARREL,
        faced(BLOCK_CHEST, Facing::East),
        faced(BLOCK_CHAIR, Facing::South),
        faced(BLOCK_WORKBENCH, Facing::South),
        bed_half(Facing::South, false),
        bed_half(Facing::West, true),
    ] {
        let at = [CELL.0 as f32, CELL.1 as f32, CELL.2 as f32];
        let faces = model_faces(block, CELL, at, None, None).expect("a model");
        let kept = seen_faces(faces.clone(), at[1]);
        let tris: Vec<[Vec3; 3]> = faces
            .iter()
            .flat_map(|f| {
                let c = f.map(|(p, _)| Vec3::from(p));
                [[c[0], c[1], c[2]], [c[0], c[2], c[3]]]
            })
            .collect();
        for face in &faces {
            let c = face.map(|(p, _)| Vec3::from(p));
            let normal = (c[1] - c[0]).cross(c[2] - c[1]).normalize();
            let centre = (c[0] + c[1] + c[2] + c[3]) * 0.25;
            if normal.y < -0.999 && (centre.y - at[1]).abs() < 0.01 {
                continue;
            }
            // Seen anywhere: a point of a five by five grid over it with
            // nothing of the model in front of it.
            let seen = (0..25).any(|k| {
                let (u, v) = ((k % 5) as f32 * 0.2 + 0.1, (k / 5) as f32 * 0.2 + 0.1);
                let point = c[0] + (c[1] - c[0]) * u + (c[3] - c[0]) * v;
                let from = point + normal * 2.0;
                tris.iter().filter_map(|t| hit(from, -normal, t)).fold(f32::MAX, f32::min) >= 2.0 - 1e-3
            });
            if !seen {
                continue;
            }
            assert!(
                kept.iter().any(|k| k.map(|(p, _)| p) == face.map(|(p, _)| p)),
                "{block}: the face at {centre} toward {normal} is in plain sight and lost its crack"
            );
        }
    }
}

/// The extent of what was drawn, as (min, max).
fn extent(points: impl Iterator<Item = [f32; 3]>) -> ([f32; 3], [f32; 3]) {
    points.fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), p| {
        ([lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])], [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])])
    })
}

/// "когда пытаешься сломать сушилку, её обводка выглядит как маленькая
/// сушилка": every cell of a two-by-two rack was outlined and cracked as the
/// one-cell frame, a small rack inside the big one. Whichever of the four is
/// hit, the outline and the cracks are round the one frame the mesher draws,
/// two cells along its ridge and two high; and a lone rack of an older save
/// is still outlined as the small frame it is drawn as.
#[test]
fn every_cell_of_a_big_rack_is_outlined_as_the_whole_rack() {
    use primitive_shared::types::{rack_cells, Facing};
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let cells = rack_cells(CELL, facing);
        let block_at = |at: (i32, i32, i32)| cells.iter().find(|(c, _)| *c == at).map(|&(_, b)| b);
        let (along, across) = if matches!(facing, Facing::North | Facing::South) { (0, 2) } else { (2, 0) };
        let mut outlines = Vec::new();
        for &(cell, block) in &cells {
            let mut mining = Mining::new();
            mining.update(Some((cell, block)), true, 0.0, None, Quality::PLAIN);
            mining.fit_rack(block_at);
            let (mut v, mut i) = (Vec::new(), Vec::new());
            mining.build_overlay_into(glam::Vec3::ZERO, None, &mut v, &mut i);
            let (lo, hi) = extent(v.iter().map(|vertex| vertex.position));
            assert!(hi[along] - lo[along] > 1.8, "{facing:?} {cell:?}: outlined {:.2} along the ridge, not the rack's two cells", hi[along] - lo[along]);
            assert!(hi[1] - lo[1] > 1.8, "{facing:?} {cell:?}: outlined {:.2} high, not the rack's two cells", hi[1] - lo[1]);
            assert!(hi[across] - lo[across] < 1.0, "{facing:?} {cell:?}: outlined {:.2} across the ridge", hi[across] - lo[across]);
            // ...and the cracks on the same frame.
            for _ in 0..40 {
                mining.update(Some((cell, block)), true, 1.0 / 60.0, None, Quality::PLAIN);
            }
            let (mut cv, mut ci) = (Vec::new(), Vec::new());
            mining.build_break_mesh_into(glam::Vec3::ZERO, 7, &crate::engine::texture::FaceLayers::empty_for_test(), None, &mut cv, &mut ci);
            let (clo, chi) = extent(cv.iter().map(|vertex| vertex.position));
            assert!(chi[along] - clo[along] > 1.8 && chi[1] - clo[1] > 1.8, "{facing:?} {cell:?}: cracked {clo:?}..{chi:?}, one cell of the rack");
            outlines.push((lo, hi));
        }
        for pair in outlines.windows(2) {
            for axis in 0..3 {
                assert!(
                    (pair[0].0[axis] - pair[1].0[axis]).abs() < 1e-4 && (pair[0].1[axis] - pair[1].1[axis]).abs() < 1e-4,
                    "{facing:?}: two cells of one rack are outlined in two places: {:?} and {:?}",
                    pair[0],
                    pair[1]
                );
            }
        }
    }
    // A lone cell, with no partners: the small frame, inside its own cell.
    let lone = primitive_shared::types::rack_cell(Facing::North, false, false);
    let mut mining = Mining::new();
    mining.update(Some((CELL, lone)), true, 0.0, None, Quality::PLAIN);
    mining.fit_rack(|at| (at == CELL).then_some(lone));
    let (mut v, mut i) = (Vec::new(), Vec::new());
    mining.build_overlay_into(glam::Vec3::ZERO, None, &mut v, &mut i);
    let (lo, hi) = extent(v.iter().map(|vertex| vertex.position));
    assert!((0..3).all(|a| hi[a] - lo[a] < 1.2), "a lone rack was outlined {lo:?}..{hi:?}");
}
