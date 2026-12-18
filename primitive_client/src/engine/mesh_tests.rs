use super::*;
use primitive_shared::types::{BLOCK_STONE, BLOCK_WATER};

/// **A stake is aimed at round what is drawn of it**, standing and
/// driven into a wall on each side: every spike inside the box a ray
/// stops at, and the box no more than a sixteenth and a half past the
/// spikes on any side but the wall's -- or a click in the empty corner of
/// the cell takes the stake. Below the floor does not count: a leaning
/// pole's foot is in the ground.
#[test]
fn a_stake_is_aimed_at_round_what_is_drawn_of_it() {
    use primitive_shared::types::{faced, Facing, BLOCK_STAKE, STAKE_UPRIGHT};
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let mut stakes = vec![BLOCK_STAKE | STAKE_UPRIGHT];
    stakes.extend([Facing::North, Facing::East, Facing::South, Facing::West].map(|f| faced(BLOCK_STAKE, f)));
    for block in stakes {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        stake_block([0.0; 3], block, &layers, 0xFF, &mut v, &mut i);
        assert!(v.len() > 24 * 5, "{block:#x} is drawn as {} corners: not a bundle of spikes", v.len());
        let (low, high) = extent(&v);
        let low = low.max(glam::Vec3::new(f32::MIN, 0.0, f32::MIN));
        let (min, max) = primitive_shared::geometry::block_box_for_aim(block, 0, 0, 0, false).expect("a stake is aimed at");
        let wall = primitive_shared::types::support_at(block);
        for axis in 0..3 {
            // The butts are in the wall's cell, which is where they
            // are driven: that side is only the wall's.
            let (wall_low, wall_high) = match axis {
                0 => (wall.0 < 0, wall.0 > 0),
                1 => (wall.1 < 0, wall.1 > 0),
                _ => (wall.2 < 0, wall.2 > 0),
            };
            let slack = BITE * T + 1e-4;
            assert!(
                (wall_low || low[axis] >= min[axis] - slack) && (wall_high || high[axis] <= max[axis] + slack),
                "{block:#x}: drawn {low}..{high}, aimed {min:?}..{max:?}"
            );
            let loose = 1.5 / 16.0 + slack;
            assert!(wall_low || low[axis] - min[axis] <= loose, "{block:#x}: aimed {} past the spikes below on axis {axis}", low[axis] - min[axis]);
            assert!(wall_high || max[axis] - high[axis] <= loose, "{block:#x}: aimed {} past the spikes above on axis {axis}", max[axis] - high[axis]);
        }
    }
}

/// **An open chest is a box with a dark inside, and a shut one is the
/// chest it always was.** "сундук внутри не полый, сделай там черноту и
/// стенки не забудь": the body drawn while its lid is up has boxes lit
/// with no sky (`in_the_dark`) and at most a quarter of the fire; the
/// whole chest draws none of them -- they would be boxed in -- and its
/// outside is where the one solid body's was.
#[test]
fn an_open_chest_is_dark_inside_and_a_shut_one_draws_no_inside() {
    use primitive_shared::types::{faced, Facing, BLOCK_CHEST};
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let chest = faced(BLOCK_CHEST, Facing::South);
    let draw = |hinged| {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        furniture_block_hinged([0.0; 3], chest, false, hinged, &layers, 0xFF, &mut v, &mut i);
        v
    };
    let dark = |v: &Vec<Vertex>| v.iter().filter(|v| v.light() & 0x0F == 0).count();
    let (whole, bodied) = (draw(Hinged::Whole), draw(Hinged::Bodied));
    assert_eq!(dark(&whole), 0, "a shut chest draws its inside");
    assert!(dark(&bodied) >= 4 * 5, "an open chest's inside is lit by the sky");
    assert!(bodied.iter().all(|v| (v.light() >> 4) & 0x0F <= 15 / 4 || v.light() & 0x0F != 0), "the inside takes the whole fire");
    let (low, high) = extent(&whole);
    let body = |x: f32| x / 16.0;
    assert!(low.y > -0.01 && (high.y - body(14.0)).abs() < 0.01, "a shut chest stands {low}..{high}");
}

#[test]
fn the_vertex_packing_roundtrips() {
    // The shader decodes this word with the same shifts. A silent
    // mismatch does not fail anything -- it puts the wrong texture
    // on every block in the world, which is a lot of pixels to
    // notice from a unit test's point of view.
    for (uv, layer, light, tint) in [
        ([0.0, 0.0], 0u32, 0u32, 0u32),
        ([1.0, 0.0], 1, pack_light(15, 0, 0, 0), 1),
        ([0.0, 1.0], 108, pack_light(0, 15, 3, 5), pack_tint(0.5, 0.5)),
        (
            [1.0, 1.0],
            MAX_TEXTURE_LAYERS - 1,
            pack_light(9, 4, 2, 3),
            pack_tint(1.0, 1.0),
        ),
    ] {
        let v = Vertex::tinted([1.0, 2.0, 3.0], uv, layer, light, tint);
        assert_eq!(v.uv(), uv, "uv did not survive packing");
        assert_eq!(v.tex_layer(), layer, "layer did not survive packing");
        assert_eq!(v.light(), light, "light did not survive packing");
        assert_eq!(v.tint(), tint, "tint did not survive packing");
        assert_eq!(v.position, [1.0, 2.0, 3.0]);
    }
}

/// **A face of water packs three things into the coordinate word and
/// gives all three back**, and the layer it shares the word with
/// comes out too.
///
/// The water reading is the one the shader picks on the translucent
/// bit alone (`WATER_CLIMATE_SHIFT`), so there is no flag saying which
/// reading is in force and nothing would report a field written over
/// its neighbour. What it would look like is a lake wearing another
/// climate's colour, or -- worse, because it is silent -- the far half
/// of a sea drawn at the wrong transparency.
#[test]
fn a_face_of_water_packs_its_own_word_and_gives_it_back() {
    for layer in [0u32, 255, 256, 511, 512, 1024, MAX_TEXTURE_LAYERS - 1] {
        for (uv, climate, cells) in [
            ([0.0f32, 0.0], 0u32, 0u32),
            ([1.0, 1.0], WATER_CLIMATE_MASK, MAX_WATER_DEPTH),
            // A sloped or shallow surface cutting its own side, which
            // is the one fraction a face of water ever wants.
            ([1.0, 0.375], 9_001, 0),
            ([0.0, 0.875], 1, 1),
        ] {
            let light = pack_light(15, 9, 2, 5) | TRANSLUCENT_BIT | MOTTLED_BIT;
            let v = Vertex::tinted([1.0, 2.0, 3.0], [1.0, 1.0], layer, light, 0)
                .liquid(uv, climate, cells);
            let back = v.uv();
            assert!(
                (back[0] - uv[0]).abs() < 1e-6 && (back[1] - uv[1]).abs() < 0.005,
                "layer {layer}: {uv:?} came back as {back:?}"
            );
            assert_eq!(v.water(), (climate, cells), "layer {layer} corrupted the water");
            assert_eq!(v.tex_layer(), layer, "the water word ate the layer's top bits");
            assert_eq!(v.uv & FINE_UV_BIT, 0, "a face of water claimed a fine coordinate");
        }
    }
}

/// Every number this file packs with is written down again in
/// `shader.wgsl`, and the two copies have to agree.
///
/// The roundtrip above proves the Rust half is self-consistent,
/// which is exactly what it would still do if the shader had been
/// left reading the old layout. That is not hypothetical: the
/// texture coordinate moved out of `packed` into a word of its own
/// with five bits an axis, and the shader had to grow `V_SHIFT`,
/// `UV_MASK` and a whole new `@location` to follow it. A mismatch
/// compiles, binds and draws the wrong picture on every block in
/// the world.
#[test]
fn every_stage_of_weather_on_a_board_is_a_surface_tint_of_its_own_and_fits_the_byte() {
    use primitive_shared::types::{BLOCK_PEGGED_PLANKS, BLOCK_PLANKS};
    use primitive_shared::weathering::{weathered, STAGES};
    use primitive_shared::wildfire::with_soot;
    let mut seen = vec![surface_tint(with_soot(BLOCK_PLANKS, 1)), surface_tint(with_soot(BLOCK_PLANKS, 3))];
    for stage in 1..=STAGES {
        let tint = surface_tint(weathered(BLOCK_PEGGED_PLANKS, stage));
        assert!(tint.is_some_and(|code| code <= 255), "a board weathered to {stage} is drawn untinted");
        assert!(!seen.contains(&tint), "weather stage {stage} is drawn as something else's tint");
        seen.push(tint);
    }
    assert_eq!(surface_tint(BLOCK_PLANKS), None, "a new board is drawn weathered");
    // The shader has an arm for them: without it the codes fall into the
    // soot arm and a grey roof is drawn black.
    assert!(include_str!("shader.wgsl").contains("stage >= 5u"), "shader.wgsl does not draw weather");
}

#[test]
fn a_tired_furrow_is_drawn_pale_and_not_as_a_dressed_one_or_a_rotten_board() {
    use primitive_shared::types::BLOCK_FARMLAND;
    use primitive_shared::wildfire::{after_harvest, dressed};
    let tired = after_harvest(BLOCK_FARMLAND).unwrap();
    assert_eq!(surface_tint(tired), Some(TIRED_FURROW_TINT));
    assert_ne!(surface_tint(dressed(BLOCK_FARMLAND).unwrap()), Some(TIRED_FURROW_TINT));
    assert_eq!(surface_tint(BLOCK_FARMLAND), None);
    let shader = include_str!("shader.wgsl");
    let arm = shader.find("stage == 10u").expect("shader.wgsl has no arm for a tired furrow");
    let weather = shader.find("stage >= 5u").expect("shader.wgsl lost the weather arm");
    assert!(arm < weather, "the weather arm comes first and draws a tired furrow as a rotten board");
}

#[test]
fn the_chip_picture_in_the_shader_is_the_one_drawn_here() {
    // The drawing is sixteen rows of sixteen texels, in the four marks it
    // knows -- a row a character short would shift every mark after it
    // one texel left, and a stray letter would draw nothing at all.
    for (row, line) in CHIP_MARKS.iter().enumerate() {
        assert_eq!(line.len(), 16, "row {row} of the chip picture is {} texels", line.len());
        assert!(line.bytes().all(|b| b".#+o".contains(&b)), "row {row} has a mark the shader cannot draw");
    }
    let source = include_str!("shader.wgsl");
    let head = "var<private> CHIP_ROWS: array<u32, 16> = array<u32, 16>(";
    let start = source.find(head).expect("shader.wgsl has no CHIP_ROWS") + head.len();
    let body = &source[start..];
    let body = &body[..body.find(");").expect("CHIP_ROWS is never closed")];
    let shader: Vec<u32> = body
        .split(',')
        .map(|word| word.trim().trim_end_matches('u'))
        .filter(|word| !word.is_empty())
        .map(|word| word.parse().expect("CHIP_ROWS holds something that is not a number"))
        .collect();
    assert_eq!(shader, chip_rows().to_vec(), "the shader draws a different chip picture from CHIP_MARKS");
    // ...and it is read: the bit reaches the fragment and the fragment
    // asks for the picture.
    assert!(source.contains("(in.uv_cells & CHIPPED_BIT)"), "the vertex shader drops the chip bit");
    assert!(source.contains("chip_shade(in.uv)"), "nothing draws the chip picture");
}

#[test]
fn only_the_face_a_pick_opened_wears_the_chip_marks() {
    use primitive_shared::dig;
    const AT: (i32, i32, i32) = (8, 4, 8);
    use super::transparency_tests::{cache_of, mesh_of};
    let alone = |block: BlockId| mesh_of(&cache_of(|x, y, z| if (x, y, z) == AT { block } else { BLOCK_AIR }));
    for side in [dig::Side::PosX, dig::Side::NegX, dig::Side::PosY, dig::Side::NegY, dig::Side::PosZ, dig::Side::NegZ] {
        let bitten = dig::next_bite(BLOCK_STONE, side).unwrap();
        // Alone in the air, so every face of the box is drawn.
        let mesh = alone(bitten);
        let chipped: Vec<&Vertex> = mesh.vertices.iter().filter(|v| v.uv & CHIPPED_BIT != 0).collect();
        assert_eq!(chipped.len(), 4, "{side:?}: {} corners chipped, not one face", chipped.len());
        let (axis, sign) = side.outward();
        let (min, max) = dig::bite_box(bitten).unwrap();
        let corner = [AT.0, AT.1, AT.2][axis] as f32;
        let plane = corner + if sign > 0 { max[axis] } else { min[axis] };
        for v in chipped {
            assert!(v.uv & FINE_UV_BIT != 0, "{side:?}: a chip mark without a fine coordinate");
            assert!(
                (v.position[axis] - plane).abs() < 1e-4,
                "{side:?}: the marks are on a face at {}, not the cut at {plane}",
                v.position[axis]
            );
        }
    }
    assert!(alone(BLOCK_STONE).vertices.iter().all(|v| v.uv & CHIPPED_BIT == 0), "a whole block wears chip marks");
}

/// **A spade's cut wears no pick's marks.** "в тестовом мире я взял блок
/// земли, и почему-то на нём появились трещины": the chip marks
/// (`CHIPPED_BIT`) are a pick's in rock, and only the top of open ground was
/// spared them -- the side of a block of earth dug into, or its floor dug
/// from beneath, wore grooves and pits. Every soft material a spade takes,
/// from every side, and stone beside them so the marks are known to still
/// be drawn where they belong.
#[test]
fn a_cut_into_earth_sand_gravel_clay_or_peat_wears_no_chip_marks() {
    use primitive_shared::dig;
    use primitive_shared::types::{BLOCK_CLAY, BLOCK_DIRT, BLOCK_GRAVEL, BLOCK_PEAT, BLOCK_SAND};
    const AT: (i32, i32, i32) = (8, 4, 8);
    use super::transparency_tests::{cache_of, mesh_of};
    let alone = |block: BlockId| mesh_of(&cache_of(|x, y, z| if (x, y, z) == AT { block } else { BLOCK_AIR }));
    for side in [dig::Side::PosX, dig::Side::NegX, dig::Side::PosY, dig::Side::NegY, dig::Side::PosZ, dig::Side::NegZ] {
        for soft in [BLOCK_DIRT, BLOCK_SAND, BLOCK_GRAVEL, BLOCK_CLAY, BLOCK_PEAT] {
            let Some(bitten) = dig::next_bite(soft, side) else {
                continue;
            };
            assert!(
                alone(bitten).vertices.iter().all(|v| v.uv & CHIPPED_BIT == 0),
                "{} dug from {side:?} wears the pick's chip marks",
                primitive_shared::types::block_name(soft)
            );
        }
        let rock = dig::next_bite(BLOCK_STONE, side).unwrap();
        assert!(alone(rock).vertices.iter().any(|v| v.uv & CHIPPED_BIT != 0), "stone dug from {side:?} lost its chip marks");
    }
}

/// **The pick's marks are as deep in any light.** They were one more factor
/// under the clamp the light is held to, so in a light bright enough to reach
/// it a groove came out as bright as the rock round it, and a torch's breath
/// took them in and out ("трещины мерцают и зависят от света"). Read off the
/// shader's text: the marks multiply the light after it is clamped.
#[test]
fn the_chip_marks_are_laid_on_after_the_light_is_clamped() {
    let source = include_str!("shader.wgsl");
    let clamp = source.find("light = clamp(light * ao_factor * variation").expect("the light's clamp");
    let marks = source.find("light = light * chip_shade(in.uv)").expect("the chip marks on the light");
    assert!(marks > clamp, "the chip marks are multiplied in before the clamp that eats them");
    assert!(!source.contains("variation = variation * chip_shade"), "the chip marks are still a factor of the variation under the clamp");
}

#[test]
fn a_turf_lip_is_drawn_as_turf_at_its_own_height_and_never_as_a_cut() {
    // The generator's lip on a slope (`dig::is_turf_lip`): the meadow,
    // lowered, and not a face anybody opened.
    use primitive_shared::dig;
    const AT: (i32, i32, i32) = (8, 4, 8);
    use super::transparency_tests::{cache_of, mesh_of};
    for quarters in 1..dig::SLICES {
        let lip = dig::lowered(primitive_shared::types::BLOCK_GRASS, quarters);
        let mesh = mesh_of(&cache_of(|x, y, z| if (x, y, z) == AT { lip } else { BLOCK_AIR }));
        assert!(mesh.vertices.iter().all(|v| v.uv & CHIPPED_BIT == 0), "{quarters} quarters of turf wear chip marks");
        let top = AT.1 as f32 + f32::from(quarters) / f32::from(dig::SLICES);
        let highest = mesh.vertices.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
        assert!((highest - top).abs() < 1e-4, "{quarters} quarters of turf drawn up to {highest}, not {top}");
        // The grass is coloured by the climate it grew in, as the whole
        // turf's is: tinted, and so drawn as grass.
        assert!(
            mesh.vertices.iter().filter(|v| (v.position[1] - top).abs() < 1e-4).all(|v| v.tint() != 0),
            "the top of {quarters} quarters of turf is not the meadow's colour"
        );
    }
}

#[test]
fn a_riser_of_turf_wears_the_cut_edge_of_the_turf_and_a_dug_wall_its_soil() {
    // **"Плавные переходы на траве ... сливаются в кашу."** A riser
    // between two steps of turf wore the top's own grass
    // (`ground::turf_wraps_the_side`), so every step of a hillside was
    // the same green as the treads round it and ran into them. It wears
    // the turf's cut edge now (`FaceLayers::turf_edge`): blades over
    // thatch, a different picture from the top. What it must not do is
    // spread to a face less than a block of which is open between two
    // treads (`ground::turf_riser`): a whole step down the hill and a
    // wall dug into a meadow are the cut of the turf -- its side picture,
    // humus and roots over the soil -- and the soil under a dug wall is
    // the soil, as it always was.
    use primitive_shared::dig;
    use primitive_shared::types::{block_kind, BLOCK_DIRT, BLOCK_DRY_TURF, BLOCK_GRASS};
    use super::transparency_tests::cache_of;
    const AT: (i32, i32, i32) = (8, 4, 8);
    let textures = FaceLayers::by_kind_for_test();
    let layers_of = |fill: &dyn Fn(i32, i32, i32) -> BlockId, from: f32| {
        let mut out = MeshBuffers::default();
        build_mesh(ChunkPos::new(0, 0), &cache_of(fill), &textures, &primitive_shared::worldgen::WorldGen::new(0), &mut out);
        // The corners of side faces in the column's +x plane, above
        // `from`: the face index rides in the light word (`pack_light`), and
        // +x is face 2 (`FACE_OUTWARD`) -- the tops and the z sides have
        // corners on the same edge.
        let plane = (AT.0 + 1) as f32;
        // Not the ends of the lips of the column's other open sides
        // (`TurfLip`), which end on this plane in its top sixteenth: a
        // side of a block in a fine coordinate is a part-height one,
        // and stands no higher than three quarters.
        let mut seen: Vec<u32> = out
            .vertices
            .iter()
            .filter(|v| (v.light() >> 10) & 7 == 2)
            .filter(|v| v.uv & FINE_UV_BIT == 0 || v.position[1] < AT.1 as f32 + 0.9)
            .filter(|v| (v.position[0] - plane).abs() < 1e-2 && v.position[1] > AT.1 as f32 + from - 1e-3)
            .filter(|v| v.position[2] > AT.2 as f32 - 1e-2 && v.position[2] < (AT.2 + 1) as f32 + 1e-2)
            .map(Vertex::tex_layer)
            .collect();
        seen.sort_unstable();
        seen.dedup();
        seen
    };
    for turf in [BLOCK_GRASS, BLOCK_DRY_TURF] {
        let edge = textures.turf_edge(turf).expect("turf has a cut edge");
        assert_ne!(edge, textures.layer_for_face(turf, 0), "{turf}: the edge is the top's own picture");
        // A whole turf beside the next lip down the ramp, and a lip beside
        // a lower lip: both risers of one hillside.
        for (here, beside) in [(turf, dig::lowered(turf, 1)), (dig::lowered(turf, 3), dig::lowered(turf, 1))] {
            let fill = move |x: i32, y: i32, z: i32| match (x, y, z) {
                c if c == AT => here,
                (x, y, z) if (x, y, z) == (AT.0 + 1, AT.1, AT.2) => beside,
                (_, y, _) if y < AT.1 => BLOCK_DIRT,
                _ => BLOCK_AIR,
            };
            let riser_from = 0.25 + 1e-2;
            assert_eq!(
                layers_of(&fill, riser_from),
                vec![edge],
                "the riser of {:#x} over {:#x} is not the turf's cut edge",
                block_kind(here),
                beside
            );
        }
        // A whole step down the hill: air beside, the same turf a block
        // lower. It was a riser, and a steep hillside of them was a stack
        // of block-tall green faces -- the grass block, from the side.
        let step = move |x: i32, y: i32, z: i32| match (x, y, z) {
            c if c == AT => turf,
            (x, y, _) if x > AT.0 && y == AT.1 - 1 => turf,
            (x, y, _) if x > AT.0 && y >= AT.1 => BLOCK_AIR,
            (_, y, _) if y < AT.1 => BLOCK_DIRT,
            _ => BLOCK_AIR,
        };
        assert_eq!(
            layers_of(&step, 0.01),
            vec![textures.layer_for_face(turf, 2)],
            "a whole step of {turf} is not the cut of the turf"
        );
        // A wall dug into the meadow: air beside, soil under the air.
        let pit = move |x: i32, y: i32, z: i32| match (x, y, z) {
            c if c == AT => turf,
            (x, y, z) if x == AT.0 + 1 && z == AT.2 && y >= AT.1 - 1 => BLOCK_AIR,
            (_, y, _) if y < AT.1 => BLOCK_DIRT,
            _ => BLOCK_AIR,
        };
        assert_eq!(
            layers_of(&pit, 0.01),
            vec![textures.layer_for_face(turf, 2)],
            "a dug wall of {turf} is not the turf's side"
        );
        // ...and under the turf the wall is the soil's own picture.
        let mut out = MeshBuffers::default();
        build_mesh(ChunkPos::new(0, 0), &cache_of(pit), &textures, &primitive_shared::worldgen::WorldGen::new(0), &mut out);
        let plane = (AT.0 + 1) as f32;
        let soil: Vec<u32> = out
            .vertices
            .iter()
            .filter(|v| (v.light() >> 10) & 7 == 2 && (v.position[0] - plane).abs() < 1e-2)
            .filter(|v| v.position[1] < AT.1 as f32 - 1e-3 && v.position[1] > (AT.1 - 1) as f32 - 1e-3)
            .filter(|v| v.position[2] > AT.2 as f32 - 1e-2 && v.position[2] < (AT.2 + 1) as f32 + 1e-2)
            .map(Vertex::tex_layer)
            .collect();
        assert!(!soil.is_empty(), "the pit's wall under the {turf} was not drawn");
        assert!(
            soil.iter().all(|&layer| layer == textures.layer_for_face(BLOCK_DIRT, 2)),
            "the pit's wall under the {turf} is not soil: {soil:?}"
        );
    }
}

/// A centre chunk of the downs `terrain_repro` photographs -- a hillside
/// of lips from foot to crown, with whole steps where it is steep --
/// generated with its eight neighbours and meshed as the game meshes it.
fn mesh_of_the_downs(textures: &FaceLayers) -> (crate::logic::chunk_manager::ChunkManager, ChunkPos, MeshBuffers) {
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::worldgen::{Preset, WorldGen, Zone};
    let world = WorldGen::with_zone(1337, Preset::Normal, Zone::Temperate);
    let centre = ChunkPos::from_global(-29_946, -29_986).0;
    let around: Vec<ChunkPos> =
        (-1..=1).flat_map(|dz| (-1..=1).map(move |dx| ChunkPos::new(centre.x + dx, centre.z + dz))).collect();
    let mut chunks = ChunkManager::new(64);
    for &pos in &around {
        chunks.insert(world.generate_chunk(pos));
    }
    let mut light = LightMap::new();
    for &pos in &around {
        light.load_chunk(&chunks, pos);
    }
    let mut cache = Neighbourhood::default();
    cache.fill(centre, &chunks, &light);
    let mut mesh = MeshBuffers::default();
    build_mesh(centre, &cache, textures, &world, &mut mesh);
    (chunks, centre, mesh)
}

#[test]
fn every_block_tall_open_side_of_turf_on_a_hillside_is_its_cut_and_only_a_short_riser_wears_blades() {
    // "Все называют её клоном Minecraft", and the first sign named was the
    // block of grass: green top, earth side, green down the side. The
    // rule is `ground::turf_riser`; this holds the mesh of a real
    // hillside to it from the outside, face by face: wherever a whole
    // block of turf stands open to the air, the face is the cut (the
    // side picture, humus over soil), and wherever a side wears the
    // blades, less than a block of it is open -- the block is a lip, or
    // the cell beyond is the same turf standing lower.
    use primitive_shared::types::{block_kind, BLOCK_AIR, BLOCK_DRY_TURF, BLOCK_GRASS};
    let textures = FaceLayers::by_kind_for_test();
    let (chunks, centre, mesh) = mesh_of_the_downs(&textures);
    let (mut cuts, mut risers) = (0usize, 0usize);
    for quad in mesh.vertices.chunks_exact(4) {
        let face = ((quad[0].light() >> 10) & 7) as usize;
        if face < 2 {
            continue;
        }
        let layer = quad[0].tex_layer();
        let Some(turf) = [BLOCK_GRASS, BLOCK_DRY_TURF].into_iter().find(|&turf| {
            Some(layer) == textures.turf_edge(turf) || layer == textures.layer_for_face(turf, 2)
        }) else {
            continue;
        };
        let blades = Some(layer) == textures.turf_edge(turf);
        let (axis, sign) = FACE_OUTWARD[face];
        // A face of a block lies on the grid, give or take the hair a
        // part-height side is grown by; the lip of a cut stands a
        // sixteenth proud of it (`TurfLip`) and is not a side of a block.
        let plane = quad[0].position[axis];
        if (plane - plane.round()).abs() > 0.01 {
            continue;
        }
        // Every cell the quad covers -- a merged one covers a run -- stepped
        // half a block back into the block whose side it is.
        let low = (0..3).map(|a| quad.iter().map(|v| v.position[a]).fold(f32::MAX, f32::min)).collect::<Vec<_>>();
        let high = (0..3).map(|a| quad.iter().map(|v| v.position[a]).fold(f32::MIN, f32::max)).collect::<Vec<_>>();
        let span = |a: usize| -> std::ops::Range<i32> {
            if a == axis {
                let inside = low[a] - sign as f32 * 0.5;
                inside.floor() as i32..inside.floor() as i32 + 1
            } else {
                // A part-height side is grown by a hair past its cell
                // (see `part_height` in the face loop), so the span is
                // read a hundredth in from each end.
                (low[a] + 1e-2).floor() as i32..(high[a] - 1e-2).ceil() as i32
            }
        };
        for x in span(0) {
            for y in span(1) {
                for z in span(2) {
                    let world = |c: [i32; 3]| {
                        chunks.block_at(centre.x * 16 + c[0], c[1], centre.z * 16 + c[2]).expect("a loaded cell")
                    };
                    let here = world([x, y, z]);
                    if block_kind(here) != turf {
                        continue;
                    }
                    let mut out = [x, y, z];
                    out[axis] += sign;
                    let beyond = world(out);
                    let whole = !primitive_shared::dig::is_dug(here);
                    if whole && beyond == BLOCK_AIR {
                        assert!(
                            !blades,
                            "a whole {turf} at {:?} open to the air wears the blades: quad {:?}, above {:#x}, diagonal {:#x}",
                            [x, y, z],
                            quad.iter().map(|v| v.position).collect::<Vec<_>>(),
                            world([x, y + 1, z]),
                            world([out[0], y - 1, out[2]])
                        );
                        cuts += 1;
                    }
                    if blades {
                        assert!(
                            !whole || block_kind(beyond) == turf,
                            "a whole {turf} at {:?} wears the blades over {beyond:#x}, which is not the turf going on",
                            [x, y, z]
                        );
                        risers += 1;
                    }
                }
            }
        }
    }
    println!("[turf sides] {cuts} cells of cut, {risers} of riser in one chunk of the downs");
    assert!(cuts > 0, "the downs showed no block-tall cut of turf, so this proved nothing about one");
    assert!(risers > 0, "the downs showed no riser, so this proved nothing about one");
}

#[test]
fn the_top_of_open_ground_is_marked_for_its_variation_however_it_was_merged_and_nothing_else_is() {
    // `ground_variation` in shader.wgsl lies on what the mesher marks
    // (`GROUND_UV_BIT`, `ROOTED_UV_BIT`), and the marks are made in one
    // pass at the end, by layer -- so a merged rectangle, a lone face and
    // the top of a lip are all reached, and the side of the same turf,
    // whose layer in this table is the same number as its top, is not.
    // With the lips, as `PRIMITIVE_OPT_TURF_LIPS=1` draws them: their tops
    // are the one place a world coordinate is asked for.
    TURF_LIPS.with(|cell| cell.set(true));
    let textures = FaceLayers::by_kind_for_test();
    let (_, _, mesh) = mesh_of_the_downs(&textures);
    let sprites: std::collections::HashSet<u32> =
        mesh.indices[mesh.leaf_end as usize..mesh.sprite_end as usize].iter().copied().collect();
    // The upward faces of blocks: their group of the solid range (see
    // `MeshBuffers::solid_groups`). A model's top -- a rack, a clod --
    // goes straight into the range ahead of the groups and is not
    // ground, whatever its picture.
    let up: std::collections::HashSet<u32> =
        mesh.indices[mesh.solid_groups[0] as usize..mesh.solid_groups[1] as usize].iter().copied().collect();
    // ...and the models' range ahead of the groups, where the lips of the
    // cuts are (`TurfLip`): the top of a lip is the meadow too.
    let models: std::collections::HashSet<u32> =
        mesh.indices[..mesh.solid_groups[0] as usize].iter().copied().collect();
    let (mut merged, mut lips, mut rooted) = (0usize, 0usize, 0usize);
    for (index, vertex) in mesh.vertices.iter().enumerate() {
        let face = (vertex.light() >> 10) & 7;
        let plain = vertex.uv & FINE_UV_BIT == 0 && vertex.packed & TRANSLUCENT_BIT == 0;
        let ground = plain && vertex.uv & GROUND_UV_BIT != 0;
        let placed = up.contains(&(index as u32)) || (ground && models.contains(&(index as u32)));
        let should = plain && face == 0 && placed && textures.is_ground(vertex.tex_layer());
        assert_eq!(ground, should, "vertex {index} ({vertex:?}) is marked as ground {ground}, should be {should}");
        if ground && vertex.uv().iter().any(|&c| c > 1.0) {
            merged += 1;
        }
        if ground && vertex.position[1].fract() != 0.0 {
            lips += 1;
        }
        let root = plain && vertex.uv & ROOTED_UV_BIT != 0;
        if root {
            assert!(sprites.contains(&(index as u32)) && vertex.tint() != 0, "vertex {index} is rooted and is not a tinted plant");
            rooted += 1;
        }
    }
    println!("[ground marks] {merged} corners of merged rectangles, {lips} of lips' tops, {rooted} of plants");
    assert!(merged > 0, "no merged rectangle of ground was marked");
    assert!(lips > 0, "no lip's top was marked: a fine coordinate has no room for the bit");
    assert!(rooted > 0, "no plant was marked as rooted");
}

#[test]
fn a_cut_of_turf_wears_its_mat_a_sixteenth_proud_with_strands_and_a_riser_and_a_far_chunk_do_not() {
    // The owner: "voxels, not just paint" -- the top sixteenth of a turf
    // cut open to the air overhangs the cut by a sixteenth, with strands
    // hanging under it (`TurfLip`). Not on a riser of a hillside, which is
    // blades and no cut, and not in a coarse chunk, which is ground a long
    // way off on a phone's budget.
    //
    // As `PRIMITIVE_OPT_TURF_LIPS=1` draws them: they are off by default
    // (`a_cut_of_turf_stands_no_cube_proud_of_its_edge_unless_the_lips_are_asked_for`).
    use primitive_shared::dig;
    use primitive_shared::types::{BLOCK_DIRT, BLOCK_DRY_TURF, BLOCK_GRASS};
    use super::transparency_tests::cache_of;
    TURF_LIPS.with(|cell| cell.set(true));
    const AT: (i32, i32, i32) = (8, 4, 8);
    let textures = FaceLayers::by_kind_for_test();
    // What stands proud of the +x face of the cell: every quad whose
    // middle is beyond its plane, within a sixteenth and a hair of it. By
    // the middle, because the lips of the cell's other open sides end on
    // this plane, and their ends' corners are as far out as these.
    let proud = |fill: &dyn Fn(i32, i32, i32) -> BlockId, coarse: bool| {
        let mut cache = cache_of(fill);
        if coarse {
            cache.mark_coarse();
        }
        let mut out = MeshBuffers::default();
        build_mesh(ChunkPos::new(0, 0), &cache, &textures, &primitive_shared::worldgen::WorldGen::new(0), &mut out);
        let plane = (AT.0 + 1) as f32;
        out.vertices
            .chunks_exact(4)
            .filter(|quad| {
                let middle = quad.iter().map(|v| v.position[0]).sum::<f32>() / 4.0;
                middle > plane + 0.01 && middle < plane + 1.0 / 16.0 + 0.01
            })
            .flatten()
            .copied()
            .collect::<Vec<Vertex>>()
    };
    for turf in [BLOCK_GRASS, BLOCK_DRY_TURF] {
        let pit = move |x: i32, y: i32, z: i32| match (x, y, z) {
            c if c == AT => turf,
            (x, y, z) if x == AT.0 + 1 && z == AT.2 && y >= AT.1 - 1 => BLOCK_AIR,
            (_, y, _) if y < AT.1 => BLOCK_DIRT,
            _ => BLOCK_AIR,
        };
        let lip = proud(&pit, false);
        let top = (AT.1 + 1) as f32;
        assert!(
            lip.iter().any(|v| (v.position[1] - top).abs() < 0.01),
            "the wall of a pit dug into {turf} has no mat standing proud of it"
        );
        assert!(
            lip.iter().all(|v| v.position[1] > top - 8.0 / 16.0 - 0.01),
            "something of the lip of {turf} hangs further than a strand can"
        );
        assert!(
            lip.iter().any(|v| v.position[1] < top - 1.0 / 16.0 - 0.01),
            "nothing hangs under the lip of {turf}"
        );
        // The mat's top is the meadow, and takes its variation.
        assert!(
            lip.iter()
                .filter(|v| (v.light() >> 10) & 7 == 0 && (v.position[1] - top).abs() < 0.01)
                .all(|v| v.uv & GROUND_UV_BIT != 0),
            "the top of the lip of {turf} is not marked as ground"
        );
        assert!(proud(&pit, true).is_empty(), "a coarse chunk drew the lip of {turf}");
        // A riser of a ramp: blades, no cut, no lip.
        let riser = move |x: i32, y: i32, z: i32| match (x, y, z) {
            c if c == AT => turf,
            (x, y, z) if (x, y, z) == (AT.0 + 1, AT.1, AT.2) => dig::lowered(turf, 1),
            (_, y, _) if y < AT.1 => BLOCK_DIRT,
            _ => BLOCK_AIR,
        };
        assert!(proud(&riser, false).is_empty(), "the riser of {turf} wears a lip");
    }
}

/// **"Убери пиксельные 3д бортики на блоках"** -- the small cubes along the
/// edges of blocks were the lip of the cut (`TurfLip`): a mat a sixteenth
/// proud of every open side of turf and strands a texel square under it. By
/// default nothing stands out of the plane of a cut, and nothing hangs under
/// its brow; the cut still wears its picture, marked for the fringe the
/// shader paints on it (`CUT_UV_BIT`), flat.
#[test]
fn a_cut_of_turf_stands_no_cube_proud_of_its_edge_unless_the_lips_are_asked_for() {
    use primitive_shared::types::{BLOCK_DIRT, BLOCK_DRY_TURF, BLOCK_GRASS};
    use super::transparency_tests::cache_of;
    const AT: (i32, i32, i32) = (8, 4, 8);
    let textures = FaceLayers::by_kind_for_test();
    for turf in [BLOCK_GRASS, BLOCK_DRY_TURF] {
        // The wall of a pit dug beside the turf, on its +x side.
        let pit = move |x: i32, y: i32, z: i32| match (x, y, z) {
            c if c == AT => turf,
            (x, y, z) if x == AT.0 + 1 && z == AT.2 && y >= AT.1 - 1 => BLOCK_AIR,
            (_, y, _) if y < AT.1 => BLOCK_DIRT,
            _ => BLOCK_AIR,
        };
        let mesh = |lips: bool| {
            TURF_LIPS.with(|cell| cell.set(lips));
            let mut out = MeshBuffers::default();
            build_mesh(ChunkPos::new(0, 0), &cache_of(pit), &textures, &primitive_shared::worldgen::WorldGen::new(0), &mut out);
            TURF_LIPS.with(|cell| cell.set(false));
            out
        };
        let plane = (AT.0 + 1) as f32;
        let proud = |out: &MeshBuffers| {
            out.vertices
                .chunks_exact(4)
                .filter(|quad| {
                    let middle = quad.iter().map(|v| v.position[0]).sum::<f32>() / 4.0;
                    middle > plane + 0.01 && middle < plane + 0.25
                })
                .count()
        };
        let now = mesh(false);
        assert_eq!(proud(&now), 0, "the cut of {turf} stands {} quads proud of its face", proud(&now));
        let cut_marked = now
            .vertices
            .iter()
            .any(|v| (v.position[0] - plane).abs() < 0.01 && v.uv & FINE_UV_BIT == 0 && v.uv & CUT_UV_BIT != 0);
        assert!(cut_marked, "the cut of {turf} lost its painted fringe with its lip");
        // The switch gives the picture before, from the same mesher.
        assert!(proud(&mesh(true)) > 0, "asked for, the lip of {turf} was not drawn");
    }
}

/// **A layer of sand is drawn as the sand beside it.** "У слоёв песка
/// отличается текстура от обычного": the generator lowers the top block
/// of a dune or a bank by quarters (`worldgen::lips`), and the top of
/// every such lip of sand was drawn as a face a pick had opened -- chip
/// marks over the picture, and a fine coordinate, which has no room for
/// the ground's own variation (`GROUND_UV_BIT`), so a lip was a tile of
/// the bare picture in a beach of mottled sand.
///
/// So for every kind of open ground that lies in lips -- sand, gravel,
/// bare earth, a rock's sand -- the top of a lip at each of its three
/// heights is held to the top of the whole block beside it: the same
/// picture, a plain coordinate, the ground's mark, no chip marks. And a
/// lowered block of rock still shows the pick, which is the other half:
/// the chips were not lost, only taken off what a spade digs.
#[test]
fn the_top_of_a_layer_of_sand_is_the_sand_beside_it_picture_and_variation() {
    use super::transparency_tests::cache_of;
    use primitive_shared::dig;
    use primitive_shared::types::{BLOCK_DIRT, BLOCK_GRAVEL, BLOCK_SAND, BLOCK_STONE};
    let textures = FaceLayers::by_kind_for_test();
    const Y: i32 = 4;
    let rock_sand = primitive_shared::ground::ROCKS[0].sand;
    for ground in [BLOCK_SAND, BLOCK_GRAVEL, BLOCK_DIRT, rock_sand] {
        // A floor of the ground at y = 4, with three lips in a row down
        // the middle of it at x = 6, 8 and 10.
        let floor = move |x: i32, y: i32, z: i32| match (x, y, z) {
            (6, Y, 8) => dig::lowered(ground, 3),
            (8, Y, 8) => dig::lowered(ground, 2),
            (10, Y, 8) => dig::lowered(ground, 1),
            (_, y, _) if y == Y => ground,
            (_, y, _) if y < Y => BLOCK_STONE,
            _ => BLOCK_AIR,
        };
        let mut out = MeshBuffers::default();
        build_mesh(ChunkPos::new(0, 0), &cache_of(floor), &textures, &primitive_shared::worldgen::WorldGen::new(0), &mut out);
        let up = |v: &Vertex| (v.light() >> 10) & 7 == 0;
        let whole: Vec<&Vertex> = out
            .vertices
            .iter()
            .filter(|v| up(v) && (v.position[1] - (Y + 1) as f32).abs() < 0.01)
            .collect();
        assert!(!whole.is_empty(), "no top of whole {ground} was drawn");
        let picture = whole[0].tex_layer();
        assert!(
            whole.iter().all(|v| v.uv & GROUND_UV_BIT != 0 && v.uv & FINE_UV_BIT == 0),
            "the whole {ground}'s own top is not marked as ground"
        );
        for (x, quarters) in [(6, 3u8), (8, 2), (10, 1)] {
            let height = Y as f32 + f32::from(quarters) / f32::from(dig::SLICES);
            let lip: Vec<&Vertex> = out
                .vertices
                .iter()
                .filter(|v| up(v) && (v.position[1] - height).abs() < 0.01)
                .filter(|v| (v.position[0] - x as f32).abs() < 1.01 && (v.position[2] - 8.5).abs() < 0.51)
                .collect();
            assert_eq!(lip.len(), 4, "the lip of {ground} {quarters} quarters high has no top of its own");
            for v in lip {
                assert_eq!(v.tex_layer(), picture, "the lip of {ground} wears another picture than the {ground} beside it");
                assert_eq!(v.uv & CHIPPED_BIT, 0, "the lip of {ground} {quarters} quarters high wears the pick's chip marks");
                assert_eq!(v.uv & FINE_UV_BIT, 0, "the lip of {ground} is a fine coordinate, with no room for the ground's mark");
                assert_ne!(v.uv & GROUND_UV_BIT, 0, "the lip of {ground} {quarters} quarters high lost the ground's variation");
            }
        }
    }
    // ...and rock lowered from the top still shows the pick.
    let quarried = |x: i32, y: i32, z: i32| match (x, y, z) {
        (8, Y, 8) => dig::lowered(BLOCK_STONE, 2),
        (_, y, _) if y <= Y => BLOCK_STONE,
        _ => BLOCK_AIR,
    };
    let mut out = MeshBuffers::default();
    build_mesh(ChunkPos::new(0, 0), &cache_of(quarried), &textures, &primitive_shared::worldgen::WorldGen::new(0), &mut out);
    let floor = Y as f32 + 0.5;
    assert!(
        out.vertices.iter().filter(|v| (v.light() >> 10) & 7 == 0 && (v.position[1] - floor).abs() < 0.01).all(|v| v.uv & CHIPPED_BIT != 0),
        "a floor quarried into stone lost its chip marks"
    );
}

#[test]
fn the_top_of_every_lip_wears_the_meadow_where_it_lies_and_never_the_whole_picture_squeezed() {
    // As `PRIMITIVE_OPT_TURF_LIPS=1` draws the lips.
    TURF_LIPS.with(|cell| cell.set(true));
    // "На ребре земляного блока есть бортик -- у него проблема с
    // текстурой сверху." The top of a lip (`TurfLip`) is a sixteenth of a
    // block across, and it was written as a plain coordinate running
    // nought to one across that sixteenth -- the whole sixteen rows of the
    // meadow's picture squeezed into one, turned a quarter on a lip along
    // x: a streaked line along every brow. The plain coordinate stays, for
    // the ground's mark; what the shader samples has to come from where
    // the corner lies (`WORLD_UV_BIT`), on all four sides of a cell, and
    // the cells written must not still say a whole picture across it.
    use super::transparency_tests::cache_of;
    use primitive_shared::types::{BLOCK_DIRT, BLOCK_GRASS};
    const AT: (i32, i32, i32) = (8, 4, 8);
    let textures = FaceLayers::by_kind_for_test();
    // One turf standing alone a block above the ground: a lip on each of
    // its four sides, and the corners closed by the x lips.
    let alone = |x: i32, y: i32, z: i32| match (x, y, z) {
        c if c == AT => BLOCK_GRASS,
        (_, y, _) if y < AT.1 => BLOCK_DIRT,
        _ => BLOCK_AIR,
    };
    let mut out = MeshBuffers::default();
    build_mesh(ChunkPos::new(0, 0), &cache_of(alone), &textures, &primitive_shared::worldgen::WorldGen::new(0), &mut out);
    let top = (AT.1 + 1) as f32;
    let mut sides = std::collections::HashSet::new();
    for quad in out.vertices.chunks_exact(4) {
        let up = quad.iter().all(|v| (v.light() >> 10) & 7 == 0 && (v.position[1] - top).abs() < 0.01);
        let (x, z) = (quad.iter().map(|v| v.position[0]).sum::<f32>() / 4.0, quad.iter().map(|v| v.position[2]).sum::<f32>() / 4.0);
        let outside = !(AT.0 as f32..=AT.0 as f32 + 1.0).contains(&x) || !(AT.2 as f32..=AT.2 as f32 + 1.0).contains(&z);
        if !up || !outside {
            continue;
        }
        let side = |c: f32, cell: i32| i32::from(c > cell as f32 + 1.0) - i32::from(c < cell as f32);
        sides.insert((side(x, AT.0), side(z, AT.2)));
        for v in quad {
            assert_eq!(v.uv & FINE_UV_BIT, 0, "the top of a lip at {:?} is a fine coordinate, which has no room for the ground's mark", v.position);
            assert_ne!(v.uv & GROUND_UV_BIT, 0, "the top of a lip at {:?} is not marked as the meadow", v.position);
            assert_ne!(v.uv & WORLD_UV_BIT, 0, "the top of a lip at {:?} is not sampled where it lies", v.position);
            assert_eq!(v.uv(), [0.0, 0.0], "the top of a lip at {:?} still writes cells of a picture across a sixteenth", v.position);
        }
    }
    assert_eq!(sides.len(), 4, "a turf alone did not show the tops of four lips: {sides:?}");
    // ...and the bit is the lips' alone: a whole top of the meadow is
    // still the cells the merge counted. Of plain coordinates only -- a
    // fine one and a water face use the bit for something else.
    assert!(
        out.vertices
            .iter()
            .filter(|v| v.uv & (FINE_UV_BIT | WORLD_UV_BIT) == WORLD_UV_BIT && v.packed & TRANSLUCENT_BIT == 0)
            .all(|v| (v.light() >> 10) & 7 == 0 && v.uv & GROUND_UV_BIT != 0),
        "something that is not the top of a lip is sampled where it lies"
    );
}

#[test]
fn the_cut_of_turf_is_marked_for_its_fringe_and_nothing_else_is() {
    // `cut_fringe` in shader.wgsl hangs the mat's roots and moss from the
    // faces the mesher marks (`CUT_UV_BIT`): the open sides wearing the
    // turf's side picture, and no top, no riser, no soil.
    let textures = FaceLayers::by_kind_for_test();
    let (_, _, mesh) = mesh_of_the_downs(&textures);
    let sides: std::collections::HashSet<u32> =
        mesh.indices[mesh.solid_groups[2] as usize..mesh.solid_groups[6] as usize].iter().copied().collect();
    let mut cuts = 0usize;
    for (index, vertex) in mesh.vertices.iter().enumerate() {
        let plain = vertex.uv & FINE_UV_BIT == 0 && vertex.packed & TRANSLUCENT_BIT == 0;
        let cut = plain && vertex.uv & CUT_UV_BIT != 0;
        let should = plain && sides.contains(&(index as u32)) && textures.is_turf_cut(vertex.tex_layer());
        assert_eq!(cut, should, "vertex {index} ({vertex:?}) is marked as a cut {cut}, should be {should}");
        cuts += usize::from(cut);
    }
    assert!(cuts > 0, "no cut of turf was marked in the downs");
}

#[test]
fn snow_on_a_lip_is_drawn_on_the_lips_top_and_the_grass_under_it_is_not() {
    // The cover is in the cell over the lip (`types::rest_drop`) and has
    // to be drawn where the lip's top is: from its own cell's floor it
    // hung over the turf with the green showing under it, and a turf top
    // left drawn under it would fight it for every pixel.
    use primitive_shared::dig;
    use primitive_shared::types::{BLOCK_ASH, BLOCK_GRASS, BLOCK_SNOW_COVER};
    use super::transparency_tests::{cache_of, mesh_of};
    const AT: (i32, i32, i32) = (8, 4, 8);
    for coating in [BLOCK_SNOW_COVER, BLOCK_ASH] {
        for quarters in 1..dig::SLICES {
            let lip = dig::lowered(BLOCK_GRASS, quarters);
            let over = (AT.0, AT.1 + 1, AT.2);
            let meshed = |on: BlockId| {
                mesh_of(&cache_of(|x, y, z| match (x, y, z) {
                    c if c == AT => lip,
                    c if c == over => on,
                    _ => BLOCK_AIR,
                }))
            };
            let (bare, mesh) = (meshed(BLOCK_AIR), meshed(coating));
            let top = AT.1 as f32 + f32::from(quarters) / f32::from(dig::SLICES);
            let at_top = |mesh: &MeshBuffers, tinted: bool| {
                mesh.vertices.iter().filter(|v| (v.position[1] - top).abs() < 1e-4 && (v.tint() != 0) == tinted).count()
            };
            let highest = mesh.vertices.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
            assert!((highest - top).abs() < 1e-4, "{coating} on {quarters} quarters drawn up to {highest}, not {top}");
            assert!(at_top(&mesh, false) >= 4, "no {coating} was drawn on the top of {quarters} quarters of turf");
            // The turf's sides reach the top too; what the coating takes
            // away is the four corners of the grass top, and only those.
            assert_eq!(
                at_top(&mesh, true) + 4,
                at_top(&bare, true),
                "the grass top was drawn under the {coating} on {quarters} quarters"
            );
        }
    }
}

#[test]
fn litter_draws_no_texel_coplanar_with_the_ground_it_lies_on_without_a_depth_bias() {
    // **"опавшую листву сделай прозрачной".** Litter has holes, so the
    // face under it is drawn, and it lies flush on that face -- a lift of
    // a fiftieth read as leaves hovering over the ground. Two surfaces in
    // one plane fight for every pixel unless one of them is told to win:
    // every corner of the litter lying on a drawn face asks the shader
    // for its nudge (`DECAL_TINT`), on whole turf, bare earth, mud and a
    // lip of every depth, and the face under it is still there to show
    // through the holes. `litter_repro` is what measured the nudge.
    use primitive_shared::dig;
    use primitive_shared::types::{in_wood, BLOCK_DIRT, BLOCK_GRASS, BLOCK_LEAF_LITTER, BLOCK_MUD};
    use super::transparency_tests::{cache_of, mesh_of};
    const AT: (i32, i32, i32) = (8, 4, 8);
    let grounds = [(BLOCK_GRASS, 1.0), (BLOCK_DIRT, 1.0), (BLOCK_MUD, 1.0)]
        .into_iter()
        .chain((1..dig::SLICES).map(|q| (dig::lowered(BLOCK_GRASS, q), f32::from(q) / f32::from(dig::SLICES))));
    for (ground, height) in grounds {
        for wood in 0..primitive_shared::wood::WOODS.len() {
            let litter = in_wood(BLOCK_LEAF_LITTER, wood);
            let over = (AT.0, AT.1 + 1, AT.2);
            let meshed = |on: BlockId| {
                mesh_of(&cache_of(|x, y, z| match (x, y, z) {
                    c if c == AT => ground,
                    c if c == over => on,
                    _ => BLOCK_AIR,
                }))
            };
            let (bare, mesh) = (meshed(BLOCK_AIR), meshed(litter));
            let top = AT.1 as f32 + height;
            let on_top = |mesh: &MeshBuffers, decal: bool| {
                mesh.vertices
                    .iter()
                    .filter(|v| (v.position[1] - top).abs() < 1e-4 && (v.tint() == DECAL_TINT) == decal)
                    .count()
            };
            assert_eq!(
                on_top(&mesh, false),
                on_top(&bare, false),
                "the face under litter {wood} on {ground:#x} is not drawn, or litter lies on it unnudged"
            );
            assert_eq!(on_top(&mesh, true), 4, "litter {wood} on {ground:#x} is not drawn flush on its top");
            assert_eq!(on_top(&bare, true), 0, "the ground {ground:#x} asks for a nudge of its own");
        }
    }
    // ...and the shader has a nudge to give.
    let source = include_str!("shader.wgsl");
    for name in ["DECAL_DEPTH", "DECAL_SLOPE"] {
        let needle = format!("const {name}: f32 = ");
        let at = source.find(&needle).unwrap_or_else(|| panic!("shader.wgsl declares no {name}")) + needle.len();
        let number: String = source[at..].chars().take_while(|c| *c != ';').collect();
        let value: f32 = number.trim().parse().unwrap_or_else(|_| panic!("{name} is not a number"));
        assert!(value > 0.0, "the shader's {name} is {value}: litter would fight the ground under it");
    }
}

#[test]
fn the_ground_s_depth_rounds_with_the_distance_from_the_eye_not_from_the_render_origin() {
    // **"опавшая листва мерцает".** The litter beats the turf it lies on by
    // `DECAL_DEPTH` of the depth range, and the turf came through it anyway,
    // in patches that changed as the player moved. The render origin is up
    // to sixty-four blocks from the eye (`ORIGIN_STEP`), and the terrain's
    // vertex multiplied the whole point by the matrix: four products each
    // as large as sixty blocks, rounded to 4e-6, for a clip depth only as
    // large as the corner's distance -- so every corner's depth wandered by
    // millionths on its own, and the litter's corners and the turf's are
    // different corners. The shader now multiplies about the eye
    // (`about_the_eye`); this does its arithmetic in `f32` as a GPU does and
    // holds it to a fraction of the nudge against the same matrix in `f64`,
    // sixty blocks off, over the floor within reach of a standing player.
    let source = include_str!("shader.wgsl").replace("\r\n", "\n");
    let terrain = &source[source.find("fn terrain_vertex(").expect("shader.wgsl has a terrain vertex")..];
    let terrain = &terrain[..terrain.find("\n}\n").expect("the terrain vertex ends")];
    assert!(
        terrain.contains("out.clip_position = about_the_eye(curved(world));"),
        "the terrain projects its corners some other way than about the eye"
    );
    assert!(
        source.contains(
            "return globals.view_proj * vec4<f32>(point - eye, 0.0) + globals.view_proj * vec4<f32>(eye, 1.0);"
        ),
        "`about_the_eye` is not the arithmetic this test does"
    );
    let decal_depth: f64 = {
        let needle = "const DECAL_DEPTH: f32 = ";
        let at = source.find(needle).expect("shader.wgsl declares DECAL_DEPTH") + needle.len();
        source[at..].chars().take_while(|c| *c != ';').collect::<String>().trim().parse().expect("a number")
    };

    use glam::{DVec2, DVec4, Vec3};
    let origin = Vec3::new(1000.0, 41.0, -2000.0);
    let floor = 41.0f32;
    // Sixty blocks from the origin, the most the game lets the eye walk
    // before the origin follows, a player's height over the floor.
    let at = glam::DVec3::new(1043.3, f64::from(floor) + 1.62, -1958.8);
    let mut camera = crate::engine::camera::Camera::new(at, 16.0 / 9.0);
    camera.yaw = 35f32.to_radians();
    camera.pitch = (-38f32).to_radians();
    camera.fov_y_radians = 95f32.to_radians();
    let m = camera.view_proj_about(origin);
    let eye = (at - origin.as_dvec3()).as_vec3();
    let y = floor - origin.y;
    let whole = |p: Vec3| (m * p.extend(1.0)).as_dvec4();
    let about_the_eye = |p: Vec3| (m * (p - eye).extend(0.0) + m * eye.extend(1.0)).as_dvec4();
    // The depth a triangle gives the screen point `q`: depth over the
    // screen is affine across a triangle, as the rasteriser has it.
    let depth_at = |tri: [DVec4; 3], q: DVec2| -> Option<f64> {
        let s = tri.map(|c| DVec2::new(c.x / c.w, c.y / c.w));
        let area = (s[1] - s[0]).perp_dot(s[2] - s[0]);
        let b1 = (q - s[0]).perp_dot(s[2] - s[0]) / area;
        let b2 = (s[1] - s[0]).perp_dot(q - s[0]) / area;
        let b0 = 1.0 - b1 - b2;
        (b0.min(b1).min(b2) >= -1e-9).then(|| b0 * tri[0].z / tri[0].w + b1 * tri[1].z / tri[1].w + b2 * tri[2].z / tri[2].w)
    };
    // A rectangle of the floor as the mesher emits it, as two triangles.
    let quad = |project: &dyn Fn(Vec3) -> DVec4, (x0, z0): (f32, f32), size: f32| -> Option<[[DVec4; 3]; 2]> {
        let c = [(x0, z0), (x0 + size, z0), (x0 + size, z0 + size), (x0, z0 + size)].map(|(x, z)| project(Vec3::new(x, y, z)));
        c.iter().all(|c| c.w > 0.3).then_some([[c[0], c[1], c[2]], [c[0], c[2], c[3]]])
    };
    // The worst disagreement, at points inside each cell of litter within
    // reach, between the litter's own triangles and those of the merged
    // rectangle of turf eight blocks wide under it.
    let worst = |project: &dyn Fn(Vec3) -> DVec4| {
        let mut worst = 0.0f64;
        let (ex, ez) = (eye.x.floor(), eye.z.floor());
        for dz in -6..=6 {
            for dx in -6..=6 {
                let cell = (ex + dx as f32, ez + dz as f32);
                let rect = ((cell.0 / 8.0).floor() * 8.0, (cell.1 / 8.0).floor() * 8.0);
                let (Some(litter), Some(turf)) = (quad(project, cell, 1.0), quad(project, rect, 8.0)) else { continue };
                for (u, v) in [(0.2, 0.3), (0.7, 0.2), (0.5, 0.5), (0.3, 0.8), (0.85, 0.75)] {
                    let p = DVec4::new(f64::from(cell.0) + u, f64::from(y), f64::from(cell.1) + v, 1.0);
                    let c = m.as_dmat4() * p;
                    let q = DVec2::new(c.x / c.w, c.y / c.w);
                    let on = |tris: [[DVec4; 3]; 2]| tris.into_iter().find_map(|t| depth_at(t, q));
                    if let (Some(a), Some(b)) = (on(litter), on(turf)) {
                        worst = worst.max((a - b).abs());
                    }
                }
            }
        }
        worst
    };
    let (before, now) = (worst(&whole), worst(&about_the_eye));
    println!("litter and the turf under it disagree by {before:.2e} multiplied whole, {now:.2e} about the eye");
    assert!(
        now < decal_depth / 4.0,
        "litter and the turf it lies on disagree in depth by {now:.2e} sixty blocks from the origin,          where the litter's nudge is {decal_depth:.2e}: the turf comes through the leaves"
    );
}

#[test]
fn the_shader_unpacks_the_vertex_with_the_numbers_that_packed_it() {
    let source = include_str!("shader.wgsl");
    let declared = |name: &str| -> u32 {
        let needle = format!("const {name}: u32 = ");
        let at = source
            .find(&needle)
            .unwrap_or_else(|| panic!("shader.wgsl declares no {name}"))
            + needle.len();
        let digits: String = source[at..].chars().take_while(|c| c.is_ascii_digit()).collect();
        digits
            .parse()
            .unwrap_or_else(|_| panic!("{name} in shader.wgsl is not a plain number"))
    };

    for (name, ours) in [
        ("LAYER_SHIFT", LAYER_SHIFT),
        ("LAYER_MASK", 0xFF),
        ("LAYER_HIGH_SHIFT", LAYER_HIGH_SHIFT),
        ("LAYER_TOP_SHIFT", LAYER_TOP_SHIFT),
        ("TINT_SHIFT", TINT_SHIFT),
        ("TINT_LEVELS", TINT_LEVELS),
        ("SURFACE_TINT_BASE", SURFACE_TINT_BASE),
        ("DECAL_TINT", DECAL_TINT),
        ("LIGHT_MASK", LIGHT_MASK),
        ("V_SHIFT", V_SHIFT),
        ("UV_MASK", UV_MASK),
        ("TRANSLUCENT_BIT", TRANSLUCENT_BIT),
        ("MOTTLED_BIT", MOTTLED_BIT),
        ("FINE_UV_BIT", FINE_UV_BIT),
        ("FINE_V_SHIFT", FINE_V_SHIFT),
        ("FINE_MASK", FINE_MASK),
        ("CHIPPED_BIT", CHIPPED_BIT),
        ("GROUND_UV_BIT", GROUND_UV_BIT),
        ("ROOTED_UV_BIT", ROOTED_UV_BIT),
        ("CUT_UV_BIT", CUT_UV_BIT),
        ("WORLD_UV_BIT", WORLD_UV_BIT),
        ("PART_UV_BIT", PART_UV_BIT),
        ("PART_V_SHIFT", PART_V_SHIFT),
        ("PART_MASK", PART_MASK),
    ] {
        assert_eq!(declared(name), ours, "{name} disagrees between mesh.rs and shader.wgsl");
    }

    // **The ninth bit has to be read, not merely declared.**
    // Deleting the shift from the expression leaves every constant
    // above agreeing and the shader quietly back on eight bits,
    // which draws layer 300 as layer 44 -- a real picture of
    // something else, in one place in the world.
    assert!(
        source.contains("LAYER_HIGH_SHIFT) & 1u) << 8u"),
        "shader.wgsl declares LAYER_HIGH_SHIFT but does not put it in the layer"
    );
    // ...and the tenth and eleventh, which live in the other word.
    assert!(
        source.contains("(((in.uv_cells >> LAYER_TOP_SHIFT) & 3u) << 9u)"),
        "shader.wgsl declares LAYER_TOP_SHIFT but does not put it in the layer"
    );

    // A fine coordinate is in 256ths of a picture on both sides, and
    // the scale is a float, which the reader above cannot parse. A
    // shader dividing by 16 would draw every model face sixteen times
    // over; one dividing by 4096, one sixteenth of the picture
    // stretched across it.
    assert!(
        source.contains(&format!("const FINE_UNITS: f32 = {FINE_UNITS:.1};")),
        "FINE_UNITS disagrees between mesh.rs and shader.wgsl"
    );
    assert!(
        source.contains(&format!("const PART_UNITS: f32 = {PART_UNITS:.1};")),
        "PART_UNITS disagrees between mesh.rs and shader.wgsl"
    );
}

#[test]
fn the_tint_code_never_collides_with_untinted() {
    // Zero is what the shader reads as "leave this alone", so no
    // real climate may pack to it -- and the whole square has to fit
    // in the byte it shares with nothing.
    for t in 0..=20 {
        for h in 0..=20 {
            let code = pack_tint(t as f32 / 20.0, h as f32 / 20.0);
            assert!(code > 0, "climate ({t},{h}) packed to the untinted code");
            assert!(code <= 0xFF, "climate ({t},{h}) packed to {code}, past a byte");
        }
    }
    // ...and out-of-range input saturates rather than wrapping into
    // some other climate.
    assert_eq!(pack_tint(-5.0, -5.0), pack_tint(0.0, 0.0));
    assert_eq!(pack_tint(5.0, 5.0), pack_tint(1.0, 1.0));
}

#[test]
fn the_tint_is_a_monotonic_map_of_the_climate() {
    // Warmer must never come back as a *lower* temperature bucket,
    // or the shader's bilinear blend runs backwards somewhere in the
    // middle of the world.
    let decode = |code: u32| {
        let index = code - 1;
        (index / TINT_LEVELS, index % TINT_LEVELS)
    };
    let mut last = (0, 0);
    for step in 0..=14 {
        let v = step as f32 / 14.0;
        let (t, h) = decode(pack_tint(v, v));
        assert!(t >= last.0 && h >= last.1, "climate {v} went backwards");
        last = (t, h);
    }
    assert_eq!(last, (TINT_LEVELS - 1, TINT_LEVELS - 1));
}

#[test]
fn a_fine_coordinate_survives_the_vertex_and_a_whole_cell_is_not_one() {
    // The packing half of `FINE_UV_BIT`: a place in the picture goes in
    // and comes back to a 256th, a box grown past its cell by `BITE`
    // clamps rather than wrapping to the far edge, and the plain
    // counted-cell coordinate is untouched -- a merged rectangle must
    // never read as a cut one.
    let v = Vertex::tinted([0.0; 3], [0.0; 2], 300, 0, 0).with_fine_uv([0.375, 0.8125]);
    assert_ne!(v.uv & FINE_UV_BIT, 0);
    assert_eq!(v.uv(), [0.375, 0.8125]);
    assert_eq!(v.tex_layer(), 300, "the coordinate disturbed the layer");
    let grown = Vertex::tinted([0.0; 3], [0.0; 2], 0, 0, 0).with_fine_uv([-0.001, 1.001]);
    assert_eq!(grown.uv()[0], 0.0, "a coordinate a hair below zero wrapped");
    let merged = Vertex::tinted([0.0; 3], [7.0, 31.0], 0, 0, 0);
    assert_eq!(merged.uv & FINE_UV_BIT, 0);
    assert_eq!(merged.uv(), [7.0, 31.0]);
    // The layer's top bits share the coordinate's word, and a cut
    // coordinate at its widest must leave them alone -- in both
    // directions.
    let widest = (FINE_MASK as f32) / FINE_UNITS;
    let high = Vertex::tinted([0.0; 3], [0.0; 2], MAX_TEXTURE_LAYERS - 1, 0, 0).with_fine_uv([widest, widest]);
    assert_eq!(high.tex_layer(), MAX_TEXTURE_LAYERS - 1, "a fine coordinate ate the layer's top bits");
    assert_eq!(high.uv(), [widest, widest], "the layer's top bits bled into a fine coordinate");
    let merged_high = Vertex::tinted([0.0; 3], [31.0, 31.0], 1536, 0, 0);
    assert_eq!(merged_high.uv(), [31.0, 31.0], "the layer's top bits bled into a counted coordinate");
    assert_eq!(merged_high.tex_layer(), 1536);
}

#[test]
fn the_vertex_is_as_small_as_it_claims() {
    // The whole reason for the packing. A regression here is a
    // silent increase in GPU memory for the terrain, multiplied by
    // every vertex in a loaded world.
    //
    // Twenty rather than the sixteen this held for most of its life.
    // The four bytes are `Vertex::uv`, and they were bought
    // deliberately: merging coplanar faces needs a texture
    // coordinate that counts cells rather than names a corner, and
    // there was no room left in `packed` for it. The trade is
    // 25% more vertex bandwidth against roughly a third fewer
    // triangles, and it was made on the measurement that says the
    // solid pass is bound by chunks and triangles rather than by
    // bandwidth. See `MERGE_COPLANAR_FACES`.
    assert_eq!(std::mem::size_of::<Vertex>(), 20);
}

#[test]
fn every_uv_a_single_face_produces_lands_on_a_cell_boundary() {
    // The packing assumes faces are mapped corner to corner, so a
    // coordinate is a whole number of cells. If `face_uv` ever
    // returned anything between 0 and 1, it would silently snap --
    // and a merged rectangle, which multiplies these by its width,
    // would snap to a different place along its length. See
    // `Vertex::uv`.
    let corners = faces();
    for (face_index, face) in corners.iter().enumerate() {
        for corner in face.corners.iter() {
            let uv = face_uv(face_index, *corner);
            for component in uv {
                assert!(
                    component == 0.0 || component == 1.0,
                    "face {face_index} produced uv {uv:?}, which cannot be packed"
                );
            }
        }
    }
}

/// World-space direction of the texture's "up" (decreasing v) and
/// "right" (increasing u) on one face, from the corner UVs.
fn image_axes(face_index: usize, turn: u32) -> ([f32; 3], [f32; 3]) {
    let face = &faces()[face_index];
    let mut up = [0.0f32; 3];
    let mut right = [0.0f32; 3];
    for corner in face.corners.iter() {
        let [u, v] = turned_uv(face_uv(face_index, *corner), turn);
        for a in 0..3 {
            // Corners with v = 0 pull "up" toward themselves, v = 1
            // push away; likewise u for "right".
            up[a] += corner[a] * (1.0 - 2.0 * v);
            right[a] += corner[a] * (2.0 * u - 1.0);
        }
    }
    (up, right)
}

#[test]
fn a_lying_blocks_texture_runs_along_the_block() {
    use primitive_shared::types::Axis;
    // The world-space direction each axis turns the block's own top
    // toward -- which is where a side texture's "up" must point.
    for (axis, expected_up, side_faces) in [
        (Axis::X, [1.0, 0.0, 0.0], [0usize, 1, 4, 5]),
        (Axis::Z, [0.0, 0.0, 1.0], [0, 1, 2, 3]),
    ] {
        for face_index in side_faces {
            let turn = axis_uv_turn(axis, face_index);
            let (up, right) = image_axes(face_index, turn);
            let dot: f32 = (0..3).map(|a| up[a] * expected_up[a]).sum();
            assert!(
                dot > 1.9,
                "{axis:?} face {face_index}: image up is {up:?}, not along the axis"
            );
            // ...and turned, not mirrored: right x up must still be
            // the outward normal, as it is on every unturned face.
            let normal = &faces()[face_index].neighbor;
            let cross = [
                right[1] * up[2] - right[2] * up[1],
                right[2] * up[0] - right[0] * up[2],
                right[0] * up[1] - right[1] * up[0],
            ];
            let outward: f32 =
                (0..3).map(|a| cross[a] * normal[a] as f32).sum();
            assert!(
                outward > 0.0,
                "{axis:?} face {face_index}: the texture is mirrored"
            );
        }
    }
    // An upright block is left exactly alone.
    for face_index in 0..6 {
        assert_eq!(axis_uv_turn(Axis::Y, face_index), 0);
    }
}

#[test]
fn every_unturned_face_reads_upright_and_unmirrored() {
    // The convention the axis turns are measured against: on the
    // vertical faces of a standing block, "up" is +Y and no face is
    // mirrored. If `face_uv` ever breaks this, the test above keeps
    // passing for the wrong reason.
    for face_index in 2..6 {
        let (up, right) = image_axes(face_index, 0);
        assert_eq!(up, [0.0, 2.0, 0.0], "face {face_index} is not upright");
        let normal = &faces()[face_index].neighbor;
        let cross = [
            right[1] * up[2] - right[2] * up[1],
            right[2] * up[0] - right[0] * up[2],
            right[0] * up[1] - right[1] * up[0],
        ];
        let outward: f32 = (0..3).map(|a| cross[a] * normal[a] as f32).sum();
        assert!(outward > 0.0, "face {face_index} is mirrored");
    }
}

#[test]
fn a_coating_lies_on_the_floor_and_hides_what_it_covers() {
    use primitive_shared::types::{BLOCK_ASH, BLOCK_DIRT, BLOCK_PEBBLE};

    // **The gap under the ash.** A coating used to be lifted a
    // fiftieth of a block clear of the ground so it would not
    // z-fight the face beneath it -- which showed as daylight under
    // the ash along the edge of a bank, and, since the quad is
    // drawn from both sides, as a grey sheet hanging in the air
    // when you looked up at one.
    for corner in flat_quad([4.0, 7.0, 9.0], BLOCK_ASH) {
        assert_eq!(corner[1], 7.0, "the coating is still floating");
    }
    // ...and it covers the cell corner to corner, so there is no
    // rim of bare earth around it.
    let xs: Vec<f32> = flat_quad([4.0, 7.0, 9.0], BLOCK_ASH)
        .iter()
        .map(|c| c[0])
        .collect();
    assert!(xs.contains(&4.0) && xs.contains(&5.0));

    // An *object* keeps its lift, and needs it: the ground under a
    // pebble is still drawn, and two coplanar quads twenty blocks
    // off flicker between each other as the camera moves.
    for corner in flat_quad([4.0, 7.0, 9.0], BLOCK_PEBBLE) {
        assert!(corner[1] > 7.0, "a pebble sunk into the ground");
    }

    // The other half of the fix, and what pays for the lift going
    // away: the face under a coating is not drawn at all, so there
    // is nothing left for it to fight with.
    assert!(
        !shows_face(BLOCK_DIRT, BLOCK_ASH, 0),
        "the ground under a coating is drawn twice over"
    );
    // Only that face, and only under a coating. The sides of the
    // block are still visible past the ash on top of it, and a
    // pebble hides nothing -- earth shows all round one.
    for face in 1..6 {
        assert!(shows_face(BLOCK_DIRT, BLOCK_ASH, face), "face {face} vanished");
    }
    assert!(shows_face(BLOCK_DIRT, BLOCK_PEBBLE, 0), "a pebble hid the ground");
}

#[test]
fn a_canopy_is_darker_than_the_sky_it_stands_under() {
    // Leaves take the light of the cell in front of them, which for
    // the outside of a tree is open sky -- so without a discount a
    // wood is lit like a lawn. See `shaded_canopy`.
    let open = pack_light(15, 0, 3, 0) as u8;
    let shaded = shaded_canopy(open);
    assert!(shaded & 0x0F < 15, "a leaf in full sun is not shaded at all");
    assert_eq!(shaded & 0x0F, 15 - CANOPY_SHADE);

    // Both channels: a torch under a tree lights the underside of
    // the canopy no differently than the sun lights the top.
    let torch = 0x0F << 4;
    assert_eq!((shaded_canopy(torch) >> 4) & 0x0F, 15 - CANOPY_SHADE);

    // ...and the discount never wraps a dark leaf round to a bright
    // one, which is what a plain subtraction on a nibble would do.
    for level in 0..=CANOPY_SHADE {
        let dim = level | (level << 4);
        assert_eq!(shaded_canopy(dim), 0, "{level} wrapped instead of clamping");
    }
    // Nothing leaks between the two nibbles.
    assert_eq!(shaded_canopy(0x0F), 15 - CANOPY_SHADE);
    assert_eq!(shaded_canopy(0xF0), (15 - CANOPY_SHADE) << 4);
}

#[test]
fn light_packing_roundtrips() {
    let packed = pack_light(15, 9, 2, 5);
    assert_eq!(packed & 0xF, 15);
    assert_eq!((packed >> 4) & 0xF, 9);
    assert_eq!((packed >> 8) & 0x3, 2);
    assert_eq!((packed >> 10) & 0x7, 5);
}

/// How long the mesher takes on real terrain, in milliseconds.
///
/// ```text
/// cargo test -p primitive_client --release --lib how_long_meshing_takes     ///     -- --ignored --nocapture
/// ```
///
/// A tool, not a check: there is no number here that can fail, and a
/// threshold would only measure the machine it last ran on. It
/// exists because the merge key is the mesher's hot loop -- a sort
/// over every visible face of a chunk -- and anything that changes
/// the key's width or its layout has to be able to show what it
/// cost. Release only; a debug mesher is a different program.
#[test]
#[ignore = "a tool: times the mesher on real terrain"]
fn how_long_meshing_takes() {
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::ChunkPos;

    let gen = primitive_shared::worldgen::WorldGen::new(1234);
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    // Eight by eight of generated world, which is a walk rather than
    // a corner: forest, meadow and a slope all get meshed.
    let positions: Vec<ChunkPos> =
        (-4..4).flat_map(|x| (-4..4).map(move |z| ChunkPos::new(x, z))).collect();
    let mut chunks = ChunkManager::new(16);
    for pos in &positions {
        chunks.insert(gen.generate_chunk(*pos));
    }
    let mut light = LightMap::new();
    for pos in &positions {
        light.load_chunk(&chunks, *pos);
    }

    let mut best = f64::MAX;
    for _ in 0..3 {
        let mut cache = Neighbourhood::default();
        let mut out = MeshBuffers::default();
        let mut faces = 0usize;
        let start = std::time::Instant::now();
        for pos in &positions {
            cache.fill(*pos, &chunks, &light);
            build_mesh(*pos, &cache, &layers, &gen, &mut out);
            faces += out.vertices.len();
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        println!(
            "meshing {} chunks: {ms:.1} ms total, {:.2} ms a chunk, {faces} vertices",
            positions.len(),
            ms / positions.len() as f64
        );
        best = best.min(ms);
    }
    println!("best of three: {best:.1} ms");
}

#[test]
fn packing_saturates_instead_of_corrupting_neighbouring_fields() {
    // A light level above 15 must not bleed into the block-light bits.
    let packed = pack_light(200, 0, 0, 0);
    assert_eq!(packed & 0xF, 15);
    assert_eq!((packed >> 4) & 0xF, 0);
}

/// **The 257th picture is the one that used to be invisible.**
///
/// The layer was eight bits in the vertex and eight in the merge
/// key, and both silently kept the low byte: layer 300 drew as layer
/// 44, which is a real picture of something else. Nothing crashed
/// and no test failed -- the world simply wore the wrong textures
/// in one place, which is the hardest kind of fault to trace back to
/// a number.
///
/// Every neighbour is checked with it, because the ninth bit was
/// taken from the hole the texture coordinate left and sits *below*
/// the other eight rather than above them: a fault here shows up as
/// a face that is lit wrong or drawn in the wrong pass, not as a
/// wrong picture.
#[test]
fn a_layer_past_the_old_ceiling_of_two_hundred_and_fifty_six_survives_the_packing() {
    // The vertex. Not translucent: a face of water reads this word
    // its own way and is held to it by
    // `a_face_of_water_packs_its_own_word_and_gives_it_back`.
    let light = pack_light(15, 9, 2, 5) | MOTTLED_BIT;
    for layer in [0, 1, 255, 256, 257, 511, 512, 1023, 1024, 1536, MAX_TEXTURE_LAYERS - 1] {
        let v = Vertex::tinted([1.0, 2.0, 3.0], [4.0, 5.0], layer, light, 233);
        assert_eq!(v.tex_layer(), layer, "layer {layer} did not survive the vertex");
        assert_eq!(v.tint(), 233, "layer {layer} corrupted the tint");
        assert_eq!(v.light(), light & LIGHT_MASK, "layer {layer} corrupted the light");
        assert_eq!(v.uv(), [4.0, 5.0], "layer {layer} corrupted the coordinate");
        assert_ne!(v.packed & MOTTLED_BIT, 0, "layer {layer} cleared the block-face flag");
    }

    // The merge key, packed as `mergeable` packs it and taken apart
    // as `emit_merged` takes it apart.
    for layer in [0u32, 255, 256, 511, 512, 1024, MAX_TEXTURE_LAYERS - 1] {
        let key = pack_light(15, 9, 2, 5) as u64
            | ((layer as u64) << KEY_LAYER_SHIFT)
            | ((250u64 & 0xFF) << KEY_TINT_SHIFT)
            | KEY_CUTOUT
            | KEY_UNMOTTLED;
        assert_eq!(
            ((key >> KEY_LAYER_SHIFT) & KEY_LAYER_MASK) as u32,
            layer,
            "layer {layer} did not survive the merge key"
        );
        assert_eq!(((key >> KEY_TINT_SHIFT) & 0xFF) as u32, 250);
        assert_eq!((key & LIGHT_MASK as u64) as u32, pack_light(15, 9, 2, 5));
        assert_ne!(key & KEY_CUTOUT, 0, "layer {layer} ate the cutout flag");
        assert_ne!(key & KEY_UNMOTTLED, 0, "layer {layer} ate the one-sheet flag");
    }
}

/// **The picture and the support rule are one answer, and this is
/// the line where they are made to agree.**
///
/// A bracket fungus is the only block in the game held up from the
/// side, and two separate pieces of arithmetic decide which side:
/// `types::support_at` turns the facing into the cell that holds
/// it, and `push_box` turns the same facing into which wall the
/// shelf grows from. They rotate in opposite senses -- the enum
/// counts anticlockwise from north, the box rotation carries a
/// point the other way -- so getting them to match was not a matter
/// of writing the same expression twice.
///
/// Wrong, this is a shelf standing in mid-air with the trunk behind
/// its back: it draws, it drops when the trunk goes, every test
/// about support passes, and it looks like a mistake in the world
/// generator.
#[test]
fn a_bracket_grows_out_of_the_wall_that_holds_it_up_whichever_way_it_faces() {
    use primitive_shared::types::{
        faced, support_at, Facing, BLOCK_BRACKET_FUNGUS,
    };
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let block = faced(BLOCK_BRACKET_FUNGUS, facing);
        let (dx, dy, dz) = support_at(block);
        assert_eq!(dy, 0, "a bracket is held sideways, not from below");

        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        bracket_block(
            [0.0, 0.0, 0.0],
            block,
            &crate::engine::texture::FaceLayers::empty_for_test(),
            0xFF,
            &mut vertices,
            &mut indices,
        );
        assert!(!vertices.is_empty(), "{facing:?} drew nothing");

        let axis = if dx != 0 { 0 } else { 2 };
        let toward = if dx != 0 { dx } else { dz };
        // The tolerance is the seam bite and a hair: every box is
        // grown by `BITE` sixteenths so its buried faces sit inside
        // their neighbours rather than fighting them, and a shelf
        // against the cell wall therefore pokes exactly that far out
        // of it. See `push_box`.
        let slack = BITE * T + 1e-4;
        let (mut low, mut high) = (f32::MAX, f32::MIN);
        for vertex in &vertices {
            low = low.min(vertex.position[axis]);
            high = high.max(vertex.position[axis]);
            // Nothing leaves the cell on the other two axes either:
            // a shelf poking through the trunk's neighbour is a
            // shelf growing inside somebody's wall.
            // The tolerance is the seam bite and a hair: every box
            // is grown by `BITE` sixteenths so its buried faces sit
            // inside their neighbours rather than fighting them, and
            // a shelf against the cell wall therefore pokes exactly
            // that far out of it. See `push_box`.
            for other in [0usize, 1, 2] {
                assert!(
                    (-slack..=1.0 + slack).contains(&vertex.position[other]),
                    "{facing:?} put a corner at {:?}",
                    vertex.position
                );
            }
        }
        // Touching the wall it hangs on...
        let (against, away) = if toward < 0 { (low, high) } else { (high, low) };
        let wall = if toward < 0 { 0.0 } else { 1.0 };
        // Touching means *at least* touching: the seam bite pushes
        // the back face a fraction of a texel into the trunk, which
        // is what stops the two flickering against each other. What
        // would be wrong is a gap.
        assert!(
            (against - wall).abs() < slack,
            "{facing:?} should touch the wall at {wall} and reaches {against}"
        );
        // ...and standing clear of the opposite one, or it is a
        // slab filling the cell rather than a shelf on a trunk.
        assert!(
            (away - wall).abs() > 0.25,
            "{facing:?} spans the whole cell: {low}..{high}"
        );
    }
}

#[test]
fn ambient_occlusion_darkens_corners() {
    assert_eq!(vertex_ao(false, false, false), 3, "open corner is brightest");
    assert_eq!(vertex_ao(true, true, false), 0, "wedged corner is darkest");
    assert_eq!(vertex_ao(true, false, false), 2);
    assert_eq!(vertex_ao(true, false, true), 1);
}

/// Every face of a block whose six neighbours are all `neighbor`.
///
/// The cover byte is derived here rather than passed in: it is a
/// pure function of the block, and a test that could pass a cover
/// that disagreed with its block would be testing a state the
/// mesher cannot be in.
fn faces_drawn(current: BlockId, neighbor: BlockId) -> usize {
    (0..6).filter(|&f| shows_face(current, neighbor, f)).count()
}

/// `face_visible` with both cover bytes filled in from the blocks.
fn shows_face(current: BlockId, neighbor: BlockId, face: usize) -> bool {
    face_visible(current, cover_of(current), neighbor, cover_of(neighbor), face, false)
}

/// ...and the same question asked of a chunk whose crowns are shells:
/// one `lod::coarsen` rewrote, or one past the see-through canopy line.
fn shows_face_at_range(current: BlockId, neighbor: BlockId, face: usize) -> bool {
    face_visible(current, cover_of(current), neighbor, cover_of(neighbor), face, true)
}

#[test]
fn a_distant_crown_is_a_shell_and_a_near_one_is_not() {
    // **The canopy was the quarter of the world's triangles that the
    // detail setting never touched**: 932k at full detail and 897k at
    // both coarse levels, while the ground under it halved. Near, the
    // faces between two leaf cells are the inside of a tree somebody is
    // standing under; at range they are geometry behind geometry.
    use primitive_shared::types::{BLOCK_BIRCH_LEAVES, BLOCK_LEAVES};
    for (a, b) in [(BLOCK_LEAVES, BLOCK_LEAVES), (BLOCK_LEAVES, BLOCK_BIRCH_LEAVES)] {
        assert_eq!(
            (0..6).filter(|&f| shows_face(a, b, f)).count(),
            3,
            "near, leaves against leaves draw the shared face exactly once"
        );
        assert_eq!(
            (0..6).filter(|&f| shows_face_at_range(a, b, f)).count(),
            0,
            "at range, the inside of a crown is still being drawn"
        );
    }
    // ...and the outside of the crown is untouched: the shell is every
    // leaf face that looks at open air, on all six sides. (Against rock
    // there is nothing to draw either way -- the rock covers it.)
    for face in 0..6 {
        assert!(shows_face_at_range(BLOCK_LEAVES, BLOCK_AIR, face), "a distant crown lost its own surface at face {face}");
    }
}

#[test]
fn hidden_faces_are_not_emitted() {
    assert_eq!(faces_drawn(BLOCK_STONE, BLOCK_STONE), 0);
    assert_eq!(faces_drawn(BLOCK_STONE, BLOCK_AIR), 6);
    // Water surface against air: visible. Water against water: not.
    assert_eq!(faces_drawn(BLOCK_WATER, BLOCK_AIR), 6);
    assert_eq!(faces_drawn(BLOCK_WATER, BLOCK_WATER), 0);
    // Stone against water: visible, so a lake bed still renders.
    assert_eq!(faces_drawn(BLOCK_STONE, BLOCK_WATER), 6);
}

#[test]
fn no_two_cells_of_water_ever_share_a_face() {
    // **Water looks the same everywhere, so between two cells of it
    // there is nothing to draw.**
    //
    // There used to be one exception: a deeper cell beside a
    // shallower one stood above it, and the band between the two
    // surfaces was a real wall. Which meant every cell that filled
    // after a player broke a block put a wall across the sea while
    // it filled, and any cell that finished short of full kept one
    // for ever. A level nobody can see cannot do that -- see
    // `fluid::surface_height`.
    use primitive_shared::types::with_layers;
    for a in [BLOCK_WATER, with_layers(BLOCK_WATER, 1), with_layers(BLOCK_WATER, 5)] {
        for b in [BLOCK_WATER, with_layers(BLOCK_WATER, 2), with_layers(BLOCK_WATER, 7)] {
            assert_eq!(
                faces_drawn(a, b),
                0,
                "a wall inside the water between {a:#x} and {b:#x}"
            );
        }
    }
    // ...and water still shows itself against everything else.
    assert_eq!(faces_drawn(with_layers(BLOCK_WATER, 2), BLOCK_AIR), 6);
    assert_eq!(faces_drawn(BLOCK_STONE, with_layers(BLOCK_WATER, 2)), 6);
}

#[test]
fn the_face_between_two_leaves_is_drawn_exactly_once() {
    // Not twice -- two coplanar depth-writing quads z-fight, and
    // since each carries its own face index they shade differently,
    // so the canopy shimmers between two brightnesses.
    //
    // Not zero either -- that empties the canopy out, and through
    // the gaps in the leaf texture you see daylight where the inside
    // of the tree should be.
    use primitive_shared::types::BLOCK_LEAVES;
    for face in 0..6 {
        let opposite = face ^ 1; // +Y/-Y, +X/-X, +Z/-Z are paired
        let mine = shows_face(BLOCK_LEAVES, BLOCK_LEAVES, face);
        let theirs = shows_face(BLOCK_LEAVES, BLOCK_LEAVES, opposite);
        assert!(
            mine ^ theirs,
            "face {face} and its neighbour's {opposite} both {}",
            if mine { "draw" } else { "skip" }
        );
    }
    assert_eq!(faces_drawn(BLOCK_LEAVES, BLOCK_LEAVES), 3);
    assert_eq!(faces_drawn(BLOCK_LEAVES, BLOCK_AIR), 6);
    // A solid block next to leaves still draws its own face: the
    // leaves' silhouette is full of holes and does not cover it.
    assert_eq!(faces_drawn(BLOCK_STONE, BLOCK_LEAVES), 6);
}

#[test]
fn an_apple_among_plain_leaves_shares_each_face_with_them_exactly_once() {
    // The fruiting cell, the picked one and the plain canopy are three
    // ids, and an apple tree is all three side by side. Between any two
    // of them -- and between two woods' crowns -- exactly one of the
    // pair draws the face, as it is between two identical leaves.
    use primitive_shared::types::{
        BLOCK_APPLE_LEAVES, BLOCK_APPLE_LEAVES_FRUIT, BLOCK_APPLE_LEAVES_PICKED, BLOCK_LEAVES,
        BLOCK_MAPLE_LEAVES,
    };
    for (a, b) in [
        (BLOCK_APPLE_LEAVES_FRUIT, BLOCK_APPLE_LEAVES),
        (BLOCK_APPLE_LEAVES_PICKED, BLOCK_APPLE_LEAVES),
        (BLOCK_APPLE_LEAVES_FRUIT, BLOCK_APPLE_LEAVES_PICKED),
        (BLOCK_LEAVES, BLOCK_MAPLE_LEAVES),
    ] {
        for face in 0..6 {
            let opposite = face ^ 1;
            let mine = shows_face(a, b, face);
            let theirs = shows_face(b, a, opposite);
            assert!(
                mine ^ theirs,
                "{a:#x} face {face} and {b:#x} face {opposite} both {}",
                if mine { "draw" } else { "skip" }
            );
        }
    }
    // ...and a solid block against the fruit still draws its own face.
    assert_eq!(faces_drawn(BLOCK_STONE, BLOCK_APPLE_LEAVES_FRUIT), 6);
}

#[test]
fn a_leaf_cluster_keeps_its_interior() {
    // The whole point of drawing the shared face once rather than
    // never: a block buried in the middle of a canopy still
    // contributes geometry, so a tree has depth when you look into
    // it instead of being a hollow shell.
    use primitive_shared::types::BLOCK_LEAVES;
    assert!(
        faces_drawn(BLOCK_LEAVES, BLOCK_LEAVES) > 0,
        "an enclosed leaf block emits nothing -- the canopy is hollow"
    );
}

#[test]
fn nothing_see_through_is_drawn_against_an_unloaded_chunk() {
    // Guessing "air" for a chunk that has not arrived invents a face
    // along the streaming frontier. For water -- blended, no depth
    // write -- that face shows straight through the terrain in front
    // of it, and it moves with the player as chunks load.
    use primitive_shared::types::BLOCK_LEAVES;
    assert_eq!(faces_drawn(BLOCK_WATER, UNKNOWN_BLOCK), 0);
    assert_eq!(faces_drawn(BLOCK_LEAVES, UNKNOWN_BLOCK), 0);
    // Opaque terrain still does: the face is hidden as soon as the
    // neighbour lands, and until then a solid wall is how the edge
    // of the loaded world should read.
    assert_eq!(faces_drawn(BLOCK_STONE, UNKNOWN_BLOCK), 6);
}

#[test]
fn unknown_is_not_a_block_anyone_can_place() {
    // The sentinel has to stay outside the real id space, or a chunk
    // could legitimately contain it and vanish.
    assert!(!primitive_shared::types::is_known_block(UNKNOWN_BLOCK));
    assert!(is_opaque(UNKNOWN_BLOCK), "unknown must not leak light or AO");
}

/// [`tops_in_cell`] within `tolerance` of `y` rather than at it exactly.
fn flat_near_in_cell(mesh: &MeshBuffers, x: i32, y: f32, z: i32, tolerance: f32) -> Vec<u32> {
    mesh.vertices
        .chunks_exact(4)
        .filter(|quad| quad.iter().all(|v| (v.position[1] - quad[0].position[1]).abs() < 1e-5))
        .filter(|quad| (quad[0].position[1] - y).abs() < tolerance)
        .filter(|quad| {
            let cx = quad.iter().map(|v| v.position[0]).sum::<f32>() / 4.0;
            let cz = quad.iter().map(|v| v.position[2]).sum::<f32>() / 4.0;
            (x as f32..x as f32 + 1.0).contains(&cx) && (z as f32..z as f32 + 1.0).contains(&cz)
        })
        .map(|quad| quad[0].tex_layer())
        .collect()
}

/// **A lip under a layer is drawn full of snow to the layer** (`drift_box`,
/// `drift::fill_from`): its turf top is buried, and the snow in its hollow
/// meets the layer's floor -- no gap of sky under a drift on a hillside.
#[test]
fn a_lip_under_a_layer_is_drawn_full_of_snow_and_its_turf_top_is_not() {
    use primitive_shared::dig::{lowered, snow_layer};
    use primitive_shared::types::{BLOCK_GRASS, BLOCK_SNOW};
    use super::transparency_tests::cache_of;
    const G: i32 = 4;
    let layers = FaceLayers::by_kind_for_test();
    let lip = lowered(BLOCK_GRASS, 3);
    let cache = cache_of(|x, y, _z| match y {
        y if y < G => BLOCK_GRASS,
        G if x >= 6 => lip,
        G => BLOCK_GRASS,
        y if y == G + 1 => snow_layer(4),
        _ => BLOCK_AIR,
    });
    let mut mesh = MeshBuffers::default();
    build_mesh(ChunkPos::new(0, 0), &cache, &layers, &primitive_shared::worldgen::WorldGen::new(0), &mut mesh);
    let (grass, snow_side) = (layers.layer_for_face(BLOCK_GRASS, 0), layers.layer_for_face(BLOCK_SNOW, 2));
    let lip_top = flat_near_in_cell(&mesh, 8, G as f32 + 0.75, 8, 0.01);
    assert!(!lip_top.contains(&grass), "the turf top of a lip under a layer is drawn under the snow: {lip_top:?}");
    // The hollow's snow shows where the lips meet the whole tops' edge of
    // the world -- the chunk's border, where the cells beyond are air.
    let hollow_side = mesh.vertices.chunks_exact(4).any(|quad| {
        quad[0].tex_layer() == snow_side
            && quad.iter().all(|v| v.position[0] >= 6.0 && (G as f32 + 0.7..=G as f32 + 1.01).contains(&v.position[1]))
            && quad.iter().any(|v| (v.position[1] - G as f32 - 0.75).abs() < 0.01)
    });
    assert!(hollow_side, "no snow drawn in the hollow of a lip under a layer");
}

/// **The cover on a step lies on its tread and on its riser's top**
/// (`step_cover`): a roof of steps is white on both its levels, not a
/// sheet floating at the riser's height over the tread.
#[test]
fn the_cover_on_a_step_lies_on_its_tread_and_its_riser() {
    use primitive_shared::types::{BLOCK_SNOW_COVER, BLOCK_THATCH_ROOF};
    use super::transparency_tests::cache_of;
    const G: i32 = 4;
    let layers = FaceLayers::by_kind_for_test();
    let cache = cache_of(|x, y, z| match (x, y, z) {
        (5, G, 5) => BLOCK_THATCH_ROOF,
        (5, y, 5) if y == G + 1 => BLOCK_SNOW_COVER,
        _ => BLOCK_AIR,
    });
    let mut mesh = MeshBuffers::default();
    build_mesh(ChunkPos::new(0, 0), &cache, &layers, &primitive_shared::worldgen::WorldGen::new(0), &mut mesh);
    let cover = layers.layer_for_face(BLOCK_SNOW_COVER, 0);
    let tread = flat_near_in_cell(&mesh, 5, G as f32 + 0.5, 5, 0.03);
    let riser = flat_near_in_cell(&mesh, 5, G as f32 + 1.0, 5, 0.03);
    assert!(tread.contains(&cover), "no snow on the tread of a step: {tread:?}");
    assert!(riser.contains(&cover), "no snow on the riser of a step: {riser:?}");

    // **...and under a deeper fall the tread fills** (`drift::on_the_tread`):
    // a layer over the step is snow on the tread as deep as it says, up to
    // the riser's top, and nothing a block over the tread.
    let snow = layers.layer_for_face(primitive_shared::types::BLOCK_SNOW, 0);
    for eighths in [2u8, 4, 8] {
        let cache = cache_of(|x, y, z| match (x, y, z) {
            (5, G, 5) => BLOCK_THATCH_ROOF,
            (5, y, 5) if y == G + 1 => primitive_shared::dig::snow_layer(eighths),
            _ => BLOCK_AIR,
        });
        let mut mesh = MeshBuffers::default();
        build_mesh(ChunkPos::new(0, 0), &cache, &layers, &primitive_shared::worldgen::WorldGen::new(0), &mut mesh);
        let held = eighths.min(primitive_shared::drift::ON_A_STEP);
        let level = G as f32 + 0.5 + f32::from(held) / 8.0;
        let filled = flat_near_in_cell(&mesh, 5, level, 5, 0.02);
        assert!(filled.contains(&snow), "{eighths} eighths over a step left no snow on its tread at {level}: {filled:?}");
        let above = mesh.vertices.iter().any(|v| v.position[1] > G as f32 + 1.05);
        assert!(!above, "{eighths} eighths over a step drew snow a block over its tread");
    }
}

/// The quads of `mesh` lying flat at height `y` whose centre is the middle of
/// the cell `(x, z)`, as the layer each wears.
fn tops_in_cell(mesh: &MeshBuffers, x: i32, y: f32, z: i32) -> Vec<u32> {
    mesh.vertices
        .chunks_exact(4)
        .filter(|quad| quad.iter().all(|v| (v.position[1] - y).abs() < 1e-4))
        .filter(|quad| {
            let cx = quad.iter().map(|v| v.position[0]).sum::<f32>() / 4.0;
            let cz = quad.iter().map(|v| v.position[2]).sum::<f32>() / 4.0;
            (cx - x as f32 - 0.5).abs() < 1e-3 && (cz - z as f32 - 0.5).abs() < 1e-3
        })
        .map(|quad| quad[0].tex_layer())
        .collect()
}

/// **No green ground under a model in a snowed meadow.** A stool, a table, a
/// chest, a standing torch and a stalk of wheat on a meadow under snow -- the
/// cover, a layer, a whole block of it: the turf under each wears the snow's
/// top, as the field round it does (`snowed_under`). On a bare meadow the
/// same turf is turf: the snow is read off the cells round the thing, not
/// off the thing.
#[test]
fn no_green_ground_under_a_model_in_a_snowed_meadow() {
    use primitive_shared::types::{
        BLOCK_CHEST, BLOCK_GRASS, BLOCK_SNOW, BLOCK_SNOW_COVER, BLOCK_STANDING_TORCH, BLOCK_STOOL, BLOCK_TABLE,
        BLOCK_WHEAT,
    };
    use super::transparency_tests::cache_of;
    const G: i32 = 4;
    let things = [(3, 3, BLOCK_STOOL), (6, 6, BLOCK_TABLE), (9, 9, BLOCK_CHEST), (12, 3, BLOCK_STANDING_TORCH), (3, 12, BLOCK_WHEAT)];
    let layers = FaceLayers::by_kind_for_test();
    let (grass, snow) = (layers.layer_for_face(BLOCK_GRASS, 0), layers.layer_for_face(BLOCK_SNOW, 0));
    assert_ne!(grass, snow, "the test's pictures cannot tell turf from snow");
    for lying in [None, Some(BLOCK_SNOW_COVER), Some(primitive_shared::dig::snow_layer(1)), Some(primitive_shared::dig::snow_layer(4)), Some(primitive_shared::dig::snow_layer(8))] {
        let cache = cache_of(|x, y, z| {
            if y == G {
                return BLOCK_GRASS;
            }
            if y == G + 1 {
                if let Some(&(_, _, thing)) = things.iter().find(|&&(tx, tz, _)| (tx, tz) == (x, z)) {
                    return thing;
                }
                return lying.unwrap_or(BLOCK_AIR);
            }
            BLOCK_AIR
        });
        let mut mesh = MeshBuffers::default();
        build_mesh(ChunkPos::new(0, 0), &cache, &layers, &primitive_shared::worldgen::WorldGen::new(0), &mut mesh);
        for &(x, z, thing) in &things {
            let tops = tops_in_cell(&mesh, x, (G + 1) as f32, z);
            let name = primitive_shared::types::block_name(thing);
            match lying {
                // Merged with the meadow round it, on a bare one: only
                // that it is not snow can be read off one cell.
                None => assert!(!tops.contains(&snow), "snow under a {name} on a bare meadow: {tops:?}"),
                Some(BLOCK_SNOW_COVER) => {
                    assert!(!tops.contains(&grass), "green turf under a {name} in {lying:?} of snow");
                    assert!(tops.contains(&snow), "no snow under a {name} in {lying:?} of snow: {tops:?}");
                }
                // **With depth, it stands in the snow** (`drift_box`): the
                // turf under it is buried and not drawn, and the snow in its
                // cell is level with the field round it.
                Some(layer) => {
                    assert!(!tops.contains(&grass), "green turf under a {name} in {lying:?} of snow");
                    let field = (G + 1) as f32 + primitive_shared::dig::left(layer);
                    let drift = flat_near_in_cell(&mesh, x, field, z, 0.02);
                    assert!(drift.contains(&snow), "a {name} in {lying:?} stands in a pit: no snow level with the field ({drift:?})");
                }
            }
        }
    }
}

/// **A drift draws no face into the drift beside it, nor a top under
/// itself** (`snow_hides`): a field of snow at one depth is its tops and its
/// edges, and a step from a shallower drift to a deeper one is the deeper
/// one's riser alone. Every face it saves stood inside the snow.
#[test]
fn a_field_of_snow_at_one_depth_draws_its_tops_and_no_face_between_two_drifts() {
    use primitive_shared::dig::snow_layer;
    use primitive_shared::types::BLOCK_GRASS;
    use super::transparency_tests::{cache_of, mesh_of};
    const G: i32 = 4;
    for eighths in 1..=8u8 {
        let mesh = mesh_of(&cache_of(|x, y, z| match y {
            G if (2..6).contains(&x) && (2..6).contains(&z) => BLOCK_GRASS,
            y if y == G + 1 && (2..6).contains(&x) && (2..6).contains(&z) => snow_layer(eighths),
            _ => BLOCK_AIR,
        }));
        let top = (G + 1) as f32 + f32::from(eighths) / 8.0;
        // Nothing of the snow or the turf drawn strictly inside the field's
        // footprint, between its top and the turf's floor, other than the
        // drifts' undersides at the turf's top -- which face down into it.
        for quad in mesh.vertices.chunks_exact(4) {
            let inside = quad.iter().all(|v| {
                (2.0 + 1e-2..6.0 - 1e-2).contains(&v.position[0]) && (2.0 + 1e-2..6.0 - 1e-2).contains(&v.position[2])
            });
            let lies_flat = quad.iter().all(|v| (v.position[1] - quad[0].position[1]).abs() < 1e-4);
            assert!(
                !inside || lies_flat,
                "a wall inside a field of {eighths} eighths of snow: {:?}, layer {}",
                quad.iter().map(|v| v.position).collect::<Vec<_>>(),
                quad[0].tex_layer()
            );
            let at = quad[0].position[1];
            if inside && lies_flat {
                assert!(
                    (at - top).abs() < 1e-4 || (at - (G + 1) as f32).abs() < 1e-4,
                    "a flat face at {at} inside a field of {eighths} eighths"
                );
            }
        }
        // ...and its top is drawn.
        assert!(mesh.vertices.iter().any(|v| (v.position[1] - top).abs() < 1e-4), "no top on {eighths} eighths of snow");
    }
}
