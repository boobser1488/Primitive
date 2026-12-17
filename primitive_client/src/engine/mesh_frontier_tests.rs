use super::*;
use crate::logic::chunk_manager::ChunkManager;
use primitive_shared::types::{ChunkPos, BLOCK_WATER, CHUNK_VOLUME};

/// One chunk of water up to `surface`, with nothing around it.
fn lone_water_chunk(surface: usize) -> (ChunkManager, LightMap, ChunkPos) {
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for y in 0..=surface {
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                blocks[Chunk::index(x, y, z)] = BLOCK_WATER;
            }
        }
    }
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    (chunks, light, pos)
}

fn mesh_it(chunks: &ChunkManager, light: &LightMap, pos: ChunkPos) -> MeshBuffers {
    let mut cache = Neighbourhood::default();
    cache.fill(pos, chunks, light);
    let mut out = MeshBuffers::default();
    build_mesh(pos, &cache, &crate::engine::texture::FaceLayers::empty_for_test(), &primitive_shared::worldgen::WorldGen::new(0), &mut out);
    out
}

#[test]
fn a_cliff_straddling_height_256_keeps_all_six_faces_at_the_cliff() {
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for y in 255..259 {
        blocks[Chunk::index(8, y, 8)] = primitive_shared::types::BLOCK_STONE;
    }
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mesh = mesh_it(&chunks, &light, pos);
    let mut area = [0.0; 3];
    for tri in mesh.indices[..mesh.solid_index_count as usize].chunks_exact(3) {
        let p = |i: u32| glam::Vec3::from_array(mesh.vertices[i as usize].position);
        let (a, b, c) = (p(tri[0]), p(tri[1]), p(tri[2]));
        for v in [a, b, c] {
            assert!((255.0..=259.0).contains(&v.y), "cliff face drawn at {v:?}");
        }
        let normal = (b - a).cross(c - a).abs() * 0.5;
        for i in 0..3 {
            area[i] += normal[i];
        }
    }
    assert_eq!(area, [8.0, 2.0, 8.0]);
}

/// The quads a pit kiln is drawn with, as boxes' tops: the height of
/// every upward face, sorted.
fn pit_tops(block: BlockId, pieces: Option<&[BlockId]>) -> Vec<(i32, i32, i32)> {
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    pit_kiln_block([0.0; 3], block, pieces, &layers, 0xFF, &mut vertices, &mut indices);
    let mut tops: Vec<(i32, i32, i32)> = vertices
        .chunks_exact(4)
        .filter(|quad| quad.iter().all(|v| (v.position[1] - quad[0].position[1]).abs() < 1e-4))
        .map(|quad| {
            let (lo, hi) = quad.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v.position[0]), hi.max(v.position[0])));
            ((quad[0].position[1] * 16.0).round() as i32, (lo * 16.0).round() as i32, (hi * 16.0).round() as i32)
        })
        .collect();
    tops.sort_unstable();
    tops
}

#[test]
fn a_brick_and_a_mould_in_a_pit_are_drawn_as_themselves_and_not_as_pots() {
    // "Placing a brick or a mould looks like jugs." The pit's id says two
    // pieces, unfired; what they are comes beside it, and each is drawn
    // as its own shape -- no brick stands as tall as a pot, and a mould
    // is a tray with a rim.
    use primitive_shared::pit::Stage;
    use primitive_shared::types::{BLOCK_BRICK_RAW, BLOCK_MOULD_RAW, BLOCK_VESSEL_RAW};
    let two = Stage::Pottery { pieces: 2, fired: false }.block();
    let pots = pit_tops(two, None);
    let same_pots = pit_tops(two, Some(&[BLOCK_VESSEL_RAW, BLOCK_VESSEL_RAW]));
    assert_eq!(pots, same_pots, "a pit told it holds pots draws something else than the pots it drew");
    let brick_and_mould = pit_tops(two, Some(&[BLOCK_BRICK_RAW, BLOCK_MOULD_RAW]));
    assert_ne!(brick_and_mould, pots, "a brick and a mould are still drawn as pots");
    let tallest = brick_and_mould.iter().map(|&(y, _, _)| y).max().unwrap();
    assert!(tallest < 7, "something in a pit of a brick and a mould stands {tallest} sixteenths tall");
}

#[test]
fn fibre_over_the_pottery_hides_only_what_it_lies_on() {
    // "Placing straw deletes all elements." One armful goes over the
    // first piece's quarter, five sixteenths deep: a pot still shows
    // its top over it, and the second piece, in a quarter with no
    // fibre on it yet, shows whole.
    use primitive_shared::pit::Stage;
    use primitive_shared::types::BLOCK_VESSEL_RAW;
    let one_armful = Stage::Fibre(1).block();
    let tops = pit_tops(one_armful, Some(&[BLOCK_VESSEL_RAW, BLOCK_VESSEL_RAW]));
    let pot_tops = tops.iter().filter(|&&(y, _, _)| y == 7).count();
    assert!(pot_tops >= 2, "fibre in one quarter took the pottery out of the pit ({pot_tops} pot tops drawn)");
    // ...and a pit nobody has been told about draws the fibre alone,
    // as it always did.
    assert!(pit_tops(one_armful, None).iter().all(|&(y, _, _)| y != 7));
}

#[test]
fn a_campfire_with_a_block_laid_over_it_is_not_drawn_black() {
    // The report: "if a block stands above a campfire it turns black".
    // The hearth's top is inside its own cell and was lit from the
    // block above it, which is solid and holds no light at all. The
    // fire lights its own cell at thirteen; its top has to show that.
    use primitive_shared::types::{BLOCK_CAMPFIRE_LIT, BLOCK_PLANKS, BLOCK_STONE};
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..16 {
        for x in 0..16 {
            blocks[Chunk::index(x, 8, z)] = BLOCK_STONE;
        }
    }
    blocks[Chunk::index(8, 9, 8)] = BLOCK_CAMPFIRE_LIT;
    blocks[Chunk::index(8, 10, 8)] = BLOCK_PLANKS;
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let out = mesh_it(&chunks, &light, pos);
    // Every top of the hearth's model -- its stones' and its wood's, which
    // stand between a sixteenth and a third of a block over its floor
    // (`campfire_block`) -- and not the flame's, which is lit as the light
    // it is.
    let mut tops = 0;
    for quad in out.vertices.chunks_exact(4) {
        let flat = quad.iter().all(|v| (v.position[1] - quad[0].position[1]).abs() < 1e-3);
        let in_the_hearth = (9.05..=9.35).contains(&quad[0].position[1]);
        let over_the_fire = quad.iter().all(|v| (7.9..=9.1).contains(&v.position[0]) && (7.9..=9.1).contains(&v.position[2]));
        if !(flat && in_the_hearth && over_the_fire && (quad[0].light() >> 10) & 7 == 0) {
            continue;
        }
        tops += 1;
        for v in quad {
            let (sky, fire) = (v.light() & 15, (v.light() >> 4) & 15);
            assert!(fire >= 10, "the top of a lit campfire under planks is lit {fire} by its own flame");
            assert!(sky > 0, "the top of a campfire under planks gets no daylight from the open sides");
        }
    }
    assert!(tops >= 8, "the fixture drew {tops} campfire tops: a bed, eight stones and a lay have more");
}

#[test]
fn a_rack_is_a_frame_and_a_loaded_one_has_a_skin_in_it() {
    // The model, checked for the three things a picture cannot be
    // asked to prove: that it is not a cube, that the skin is extra
    // geometry rather than a different texture on the same box, and
    // that all of it stays inside the cell it belongs to. The last
    // one matters more than it sounds -- geometry that leaves its
    // cell is geometry the mesher's own neighbour culling has
    // already decided is not there.
    use primitive_shared::types::{faced, rack_with_hide, Facing, BLOCK_DRYING_RACK};

    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let empty = faced(BLOCK_DRYING_RACK, Facing::North);
    let build = |block| {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        rack_block([0.0, 0.0, 0.0], block, RackColumns::Lone, &layers, 0xFF, &mut v, &mut i);
        (v, i)
    };

    let (bare, bare_indices) = build(empty);
    let (loaded, _) = build(rack_with_hide(empty, true));
    assert_eq!(
        bare.len(),
        crate::logic::models::prop(crate::logic::models::Prop::DryingRack).iter().filter(|b| !b.loaded).count() * 24,
        "six faces a box"
    );
    assert_eq!(bare_indices.len(), bare.len() / 4 * 6);
    assert_eq!(
        loaded.len(),
        bare.len() + 24,
        "the skin should be one box more, not a different texture"
    );
    let slack = BITE * T + 1e-4; // the seam bite; see `push_box`
    for v in &loaded {
        for axis in 0..3 {
            assert!(
                (-slack..=1.0 + slack).contains(&v.position[axis]),
                "the model left its cell: {:?}",
                v.position
            );
        }
    }
}

#[test]
fn a_rack_turns_with_its_facing() {
    // It has a front, so the same numbers have to come out four
    // ways -- and the turn is about the middle of the cell, or a
    // rack placed facing east would stand in its neighbour's square.
    use primitive_shared::types::{faced, Facing, BLOCK_DRYING_RACK};

    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let corners = |facing| {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        rack_block(
            [0.0, 0.0, 0.0],
            faced(BLOCK_DRYING_RACK, facing),
            RackColumns::Lone,
            &layers,
            0xFF,
            &mut v,
            &mut i,
        );
        let mut span = [f32::MAX, f32::MIN, f32::MAX, f32::MIN];
        for vertex in &v {
            span[0] = span[0].min(vertex.position[0]);
            span[1] = span[1].max(vertex.position[0]);
            span[2] = span[2].min(vertex.position[2]);
            span[3] = span[3].max(vertex.position[2]);
        }
        span
    };
    let north = corners(Facing::North);
    let east = corners(Facing::East);
    // A frame is wide one way and thin the other, so a quarter turn
    // swaps the two.
    assert!(north[1] - north[0] > north[3] - north[2], "the frame is not flat");
    assert!(
        (east[3] - east[2] - (north[1] - north[0])).abs() < 1e-5,
        "a quarter turn did not swap the frame's width and depth"
    );
    // ...and it is still standing in its own cell.
    for span in [north, east] {
        assert!(span[0] >= 0.0 && span[1] <= 1.0 && span[2] >= 0.0 && span[3] <= 1.0);
    }
}

/// Every model that turns looks the same from where its placer stood,
/// whichever way they were looking.
///
/// **The mirror this exists for.** `push_box` turns the other way from
/// `Facing`, so a model turned by `Facing::quarters` is right facing
/// north and south and mirrored facing east and west -- the rack was,
/// by the half sixteenth its frame sits off the middle of its cell. So
/// each model is put down four times through `types::placed`, as a
/// player looking along each axis would put it, and each drawing is
/// turned back into that player's own frame: the four must be one
/// drawing.
///
/// Not the bracket fungus, whose direction is its trunk's and not its
/// placer's -- see
/// `a_bracket_grows_out_of_the_wall_that_holds_it_up_whichever_way_it_faces`.
#[test]
fn every_turned_model_looks_the_same_from_where_its_placer_stood() {
    use primitive_shared::types::{
        faced, has_front, is_placeable, placed, support_at, Facing, ALL_BLOCK_IDS,
    };
    let mut checked = 0;
    for &(id, name) in ALL_BLOCK_IDS {
        if !has_front(id) || !is_placeable(id) || !drawn_as_model(id) {
            continue;
        }
        if support_at(faced(id, Facing::North)).1 == 0 {
            continue;
        }
        checked += 1;
        let mut first = None;
        for turn in 0..4u32 {
            let yaw = turn as f32 * std::f32::consts::FRAC_PI_2;
            // `turn` of `look_of`'s quarter turns take this placer's
            // line of sight round to the first one's, +x.
            let seen = look_of(placed(id, yaw, (0, 1, 0)), (8, 4, 8), turn);
            match &first {
                None => first = Some(seen),
                Some(first) => assert!(
                    *first == seen,
                    "{name} put down looking along {yaw} is not, from where its placer stood, \
                     the {name} put down looking along +x"
                ),
            }
        }
    }
    assert!(checked >= 6, "only {checked} turned models were looked at");
}

/// A turned chest has its hasp on the side it faces, through the whole
/// mesher.
///
/// **It used to ask which picture that side wore**, when a chest was a
/// cube with a painting of a lock on its north face. The chest is a model
/// now (`models::Prop::Chest`), and the lock is a box: the one thing that
/// stands a quarter sixteenth proud of the front, in the middle, where the
/// back has only the two straps either side. So the question is where that
/// box went.
#[test]
fn the_mesher_puts_a_turned_chests_hasp_on_the_side_it_faces() {
    use crate::engine::texture::FaceLayers;
    use primitive_shared::types::{faced, Facing, BLOCK_CHEST};
    let layers = FaceLayers::empty_for_test();
    // The hasp hangs off the front of the lid, whose face is a texel in
    // front of the body's: the front of the cell.
    let proud = 0.0;
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let cache = super::plant_tests::cache_of(|x, y, z| {
            if (x, y, z) == (8, 4, 8) {
                faced(BLOCK_CHEST, facing)
            } else {
                BLOCK_AIR
            }
        });
        let mut mesh = MeshBuffers::default();
        build_mesh(
            ChunkPos::new(0, 0),
            &cache,
            &layers,
            &primitive_shared::worldgen::WorldGen::new(0),
            &mut mesh,
        );
        let (dx, dz) = facing.step();
        // Across the front, a sixteenth and a half either side of the
        // middle: the hasp is two wide, the straps start three and a half
        // out.
        let hasp_at = |p: [f32; 3], toward: i32| {
            let (along, across, step) = if dx != 0 { (p[0], p[2], dx) } else { (p[2], p[0], dz) };
            let plane = 8.5 + (0.5 - proud) * (step * toward) as f32;
            (along - plane).abs() < 0.006 && (across - 8.5).abs() < 1.5 / 16.0
        };
        let front = mesh.vertices.iter().filter(|v| hasp_at(v.position, 1)).count();
        let back = mesh.vertices.iter().filter(|v| hasp_at(v.position, -1)).count();
        assert!(front > 0, "a chest facing {facing:?} has no hasp on the side it faces");
        assert_eq!(back, 0, "a chest facing {facing:?} has its hasp on its back");
    }
}

/// **The lid is up while somebody has the chest open and down after**,
/// and it is never drawn twice or not at all.
///
/// Three pictures of the same chest: the one in the chunk mesh with
/// nobody at it, the same chunk while the frame has the lid
/// (`Hinged::Bodied`), and the lid the frame draws at the two ends of
/// its swing. A shut lid lies inside the cell; an open one stands up out
/// of it (`LID_OPEN`), which is what "open" looks like from across a
/// room and is a thing no measurement of the body can be confused with.
#[test]
fn a_chest_somebody_has_open_has_its_lid_up_and_a_shut_one_has_it_down() {
    use crate::engine::texture::FaceLayers;
    use primitive_shared::types::{faced, Facing, BLOCK_CHEST};
    const AT: (i32, i32, i32) = (8, 4, 8);
    let layers = FaceLayers::empty_for_test();
    let world = primitive_shared::worldgen::WorldGen::new(0);
    let chest = faced(BLOCK_CHEST, Facing::South);
    let mut cache = super::plant_tests::cache_of(|x, y, z| if (x, y, z) == AT { chest } else { BLOCK_AIR });

    // The lid's underside is at ten sixteenths and nothing else on the
    // chest reaches over it: the body and the corner posts stop there.
    let lid_line = AT.1 as f32 + LID_HINGE[0] + 0.01;
    let above = |mesh: &MeshBuffers| mesh.vertices.iter().filter(|v| v.position[1] > lid_line).count();

    let mut whole = MeshBuffers::default();
    build_mesh(ChunkPos::new(0, 0), &cache, &layers, &world, &mut whole);
    assert!(above(&whole) > 0, "a chest nobody is at has no lid in the chunk mesh");

    cache.set_swung_lids(vec![AT]);
    let mut bodied = MeshBuffers::default();
    build_mesh(ChunkPos::new(0, 0), &cache, &layers, &world, &mut bodied);
    assert_eq!(above(&bodied), 0, "the lid is in the chunk mesh as well as in the frame's hands");
    assert!(
        bodied.vertices.len() < whole.vertices.len(),
        "leaving the lid out took nothing out of the mesh"
    );

    // ...and the frame's lid, at both ends of the swing. Drawn in the
    // cell's own space, as the mesher's is.
    for (angle, standing) in [(0.0, false), (LID_OPEN, true)] {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        chest_lid_block([0.0, 0.0, 0.0], chest, angle, &layers, 0xFF, &mut v, &mut i);
        assert!(!v.is_empty(), "the lid was not drawn at all at {angle} radians");
        let top = v.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
        assert_eq!(
            top > 1.0,
            standing,
            "a lid at {angle} radians reaches {top} of a cell, which is the wrong way up"
        );
    }
}

#[test]
fn a_part_height_side_wears_a_strip_and_a_full_block_does_not() {
    // The smeared-campfire bug: a quarter-height side held all
    // thirty-two rows of its picture, so past a few paces the
    // squeezed axis dropped into minification and the whole face
    // smeared. The side now carries a crop cut to the block's
    // height; the stone under it, being a full cube, carries none.
    use primitive_shared::types::BLOCK_CAMPFIRE;
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    blocks[Chunk::index(4, 8, 4)] = primitive_shared::types::BLOCK_STONE;
    blocks[Chunk::index(4, 9, 4)] = BLOCK_CAMPFIRE;
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let out = mesh_it(&chunks, &light, pos);

    // By quads, not by vertices: the stone's side reaches y 9 too,
    // so a corner alone cannot say whose face it is. A whole quad
    // can -- the fire's sides live entirely inside y 9..9.25 and
    // the stone's span a full block.
    let mut fire_side_quads = 0;
    let mut stone_side_quads = 0;
    for quad in out.vertices.chunks_exact(4) {
        let face = (quad[0].light() >> 10) & 7;
        if face < 2 {
            continue;
        }
        let lo = quad.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
        let hi = quad.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
        if lo >= 9.0 - 1e-4 && hi <= 9.3 {
            fire_side_quads += 1;
            // Cut to exactly its height: the span of the side's picture,
            // top to bottom, is the side's height in pictures and not the
            // whole picture squeezed in -- nor the power of two a crop
            // code would have snapped a height to. The span and not the
            // top: a stone of the ring (`campfire_block`) wears the strip
            // of its picture that lies where it stands, which starts
            // wherever the stone does.
            let tallest = quad.iter().map(|v| v.uv()[1]).fold(f32::MIN, f32::max);
            let lowest = quad.iter().map(|v| v.uv()[1]).fold(f32::MAX, f32::min);
            for v in quad {
                assert_ne!(
                    v.uv & FINE_UV_BIT,
                    0,
                    "a quarter-height side wears the whole picture squeezed in"
                );
            }
            assert!(
                (tallest - lowest - (hi - lo)).abs() < 2.0 / FINE_UNITS,
                "a side {} tall wears {} of its picture",
                hi - lo,
                tallest - lowest
            );
        } else if hi <= 9.0 + 1e-4 {
            stone_side_quads += 1;
            for v in quad {
                assert_eq!(v.uv & FINE_UV_BIT, 0, "a full cube's side got cut");
            }
        }
    }
    assert!(fire_side_quads >= 4, "the fixture drew {fire_side_quads} campfire sides");
    assert!(stone_side_quads >= 4, "the fixture drew {stone_side_quads} stone sides");
}

/// Every quad a model emitter drew, with the model and a name for the
/// failure message: the furniture in all its facings, and every other
/// model built out of `push_box`.
fn every_box_model() -> Vec<(String, Vec<Vertex>)> {
    use primitive_shared::body::Water;
    use primitive_shared::types::{
        barrel_of, bed_half_of, block_name, faced, rack_with_hide, Facing, BLOCK_BED,
        BLOCK_BRACKET_FUNGUS, BLOCK_DRYING_RACK, BLOCK_JUG, BLOCK_NEST_EGGS, BLOCK_STOOL,
        BLOCK_STRAW_BED, BLOCK_TABLE,
    };
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let facings = [Facing::North, Facing::East, Facing::South, Facing::West];
    let mut models = Vec::new();
    let mut add = |name: String, draw: &dyn Fn(&mut Vec<Vertex>, &mut Vec<u32>)| {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        draw(&mut v, &mut i);
        assert!(!v.is_empty(), "{name} drew nothing");
        models.push((name, v));
    };
    for facing in facings {
        for kind in [BLOCK_BED, BLOCK_STRAW_BED] {
            for head in [false, true] {
                for partnered in [false, true] {
                    add(format!("{} {facing:?} head={head} partnered={partnered}", block_name(kind)), &|v, i| {
                        furniture_block([0.0; 3], bed_half_of(kind, facing, head), partnered, &layers, 0xFF, v, i)
                    });
                }
            }
        }
        for loaded in [false, true] {
            add(format!("rack {facing:?} loaded={loaded}"), &|v, i| {
                rack_block([0.0; 3], rack_with_hide(faced(BLOCK_DRYING_RACK, facing), loaded), RackColumns::Lone, &layers, 0xFF, v, i)
            });
        }
        add(format!("bracket {facing:?}"), &|v, i| {
            bracket_block([0.0; 3], faced(BLOCK_BRACKET_FUNGUS, facing), &layers, 0xFF, v, i)
        });
        add(format!("chair {facing:?}"), &|v, i| {
            furniture_block([0.0; 3], faced(primitive_shared::types::BLOCK_CHAIR, facing), false, &layers, 0xFF, v, i)
        });
    }
    for block in [BLOCK_STOOL, BLOCK_TABLE] {
        add(primitive_shared::types::block_name(block).to_string(), &|v, i| {
            furniture_block([0.0; 3], block, false, &layers, 0xFF, v, i)
        });
    }
    add("jug".into(), &|v, i| jug_block([0.0; 3], BLOCK_JUG, &layers, 0xFF, v, i));
    for holder in [primitive_shared::cache::BLOCK_CACHE_BUNDLE, primitive_shared::cache::BLOCK_CACHE_POT] {
        add(primitive_shared::types::block_name(holder).to_string(), &|v, i| {
            cache_block([0.0; 3], holder, &layers, 0xFF, v, i)
        });
    }
    add("nest".into(), &|v, i| nest_block([0.0; 3], BLOCK_NEST_EGGS, &layers, 0xFF, v, i));
    add("barrel".into(), &|v, i| barrel_block([0.0; 3], barrel_of(Water::Fresh, 5), &layers, 0xFF, v, i));
    for logs in 1..=primitive_shared::pit::PILE_LOGS_MAX {
        add(format!("log pile of {logs}"), &|v, i| {
            log_pile_block([0.0; 3], primitive_shared::pit::log_pile(logs), &layers, 0xFF, v, i)
        });
    }
    // A torch's fire is two cards, a sprite as the hearth's is, and not
    // boxes: the box rules are asked of the rest of it.
    // A torch on a wall leans, so its faces are not on the axes these
    // tests hold boxes to: `a_torch_on_a_wall_touches_its_wall` and
    // `every_face_of_a_leaning_torch_is_lit_as_the_way_it_faces` are its.
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    for (name, vertices, _) in every_torch().into_iter().filter(|(name, _, _)| !name.starts_with("wall_torch")) {
        let boxes = vertices.chunks_exact(4).filter(|q| !is_fire(&layers, q)).flatten().copied().collect();
        models.push((name, boxes));
    }
    models
}

/// Every torch as it is drawn, with its indices: each hand torch and the
/// standing torch as they are carried, and the standing torch's cells as
/// the world draws them, the fire's indices after the rest.
fn every_torch() -> Vec<(String, Vec<Vertex>, Vec<u32>)> {
    use primitive_shared::types as t;
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let mut out = Vec::new();
    for block in [t::BLOCK_TORCH, t::BLOCK_TORCH_LIT, t::BLOCK_TORCH_SPENT, t::BLOCK_STANDING_TORCH] {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        assert!(carried_model(block, &layers, &mut v, &mut i), "{} has no model to carry", t::block_name(block));
        out.push((format!("carried {}", t::block_name(block)), v, i));
    }
    for block in [t::BLOCK_STANDING_TORCH, t::BLOCK_STANDING_TORCH_LIT, t::BLOCK_STANDING_TORCH_OUT] {
        let (mut v, mut i, mut flames) = (Vec::new(), Vec::new(), Vec::new());
        standing_torch_block([0.0; 3], block, &layers, 0x0F, &mut v, &mut i, &mut flames);
        i.extend(flames);
        out.push((format!("{} in the world", t::block_name(block)), v, i));
    }
    for block in [t::BLOCK_WALL_TORCH, t::BLOCK_WALL_TORCH_OUT] {
        for facing in [t::Facing::North, t::Facing::East, t::Facing::South, t::Facing::West] {
            let (mut v, mut i, mut flames) = (Vec::new(), Vec::new(), Vec::new());
            wall_torch_block([0.0; 3], t::faced(block, facing), &layers, 0x0F, &mut v, &mut i, &mut flames);
            i.extend(flames);
            out.push((format!("{} facing {facing:?}", t::block_name(block)), v, i));
        }
    }
    out
}

/// Whether a quad wears one of the pictures the shader animates: fire.
fn is_fire(layers: &crate::engine::texture::FaceLayers, quad: &[Vertex]) -> bool {
    let first = layers.flame(0);
    (first..first + crate::engine::texture::ANIMATED_LAYERS).contains(&quad[0].tex_layer())
}

/// The smallest and largest corner of these quads.
fn bounds<'a>(quads: impl Iterator<Item = &'a [Vertex]>) -> (glam::Vec3, glam::Vec3) {
    let flat: Vec<Vertex> = quads.flat_map(|q| q.iter().copied()).collect();
    extent(&flat)
}

#[test]
fn a_torch_s_fire_stands_on_its_head_wherever_it_is_drawn() {
    // **The reports this exists for**: the fire in the hand drawn
    // "not on the torch" (a quad a plate's thickness proud of the icon,
    // nine pixels beside the head it was meant to cover -- see
    // `hand::flame_tile_on_sprite`), and the standing torch wearing the
    // hearth's flame: a fire drawn to fill a ring of stones, most of a
    // cell wide over a wad five sixteenths across. So, on every lit
    // torch there is: the fire is centred on the wad to the hair, its
    // foot is down among the wad's fibre and its tip well above it.
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let mut lit = 0;
    for (name, vertices, _) in every_torch() {
        let fire: Vec<&[Vertex]> = vertices.chunks_exact(4).filter(|q| is_fire(&layers, q)).collect();
        // The wad of a lit torch is the one part drawn at full fire that
        // is not fire: embers.
        let wad: Vec<&[Vertex]> = vertices
            .chunks_exact(4)
            .filter(|q| !is_fire(&layers, q) && (q[0].light() >> 4) & 15 == u32::from(primitive_shared::types::MAX_LIGHT))
            .collect();
        if fire.is_empty() {
            assert!(wad.is_empty(), "{name}: embers with no fire on them");
            continue;
        }
        lit += 1;
        assert!(!wad.is_empty(), "{name}: a fire with no glowing wad under it");
        // **Along the torch's own axis**, which leans on a wall: from the
        // middle of the stick's foot (its bottom face, the lowest quad)
        // through the middle of the wad, the fire's middle is on that
        // line, beyond the wad, and its foot is down among the fibre.
        let centre = |quads: &[&[Vertex]]| {
            let all: Vec<glam::Vec3> = quads.iter().flat_map(|q| q.iter()).map(|v| glam::Vec3::from_array(v.position)).collect();
            all.iter().sum::<glam::Vec3>() / all.len() as f32
        };
        let foot = vertices
            .chunks_exact(4)
            .filter(|q| !is_fire(&layers, q))
            .min_by(|a, b| centre(&[a]).y.total_cmp(&centre(&[b]).y))
            .map(|q| centre(&[q]))
            .expect("a torch has a stick");
        let wad_middle = centre(&wad);
        let fire_middle = centre(&fire);
        let axis = (wad_middle - foot).normalize();
        let off_axis = (fire_middle - wad_middle).cross(axis).length();
        assert!(off_axis < 1e-3, "{name}: the fire stands {off_axis} off the line of its torch");
        let along = |p: glam::Vec3| (p - foot).dot(axis);
        let (wad_from, wad_to) = wad.iter().flat_map(|q| q.iter()).fold((f32::MAX, f32::MIN), |(lo, hi), v| {
            let a = along(glam::Vec3::from_array(v.position));
            (lo.min(a), hi.max(a))
        });
        let (fire_from, fire_to) = fire.iter().flat_map(|q| q.iter()).fold((f32::MAX, f32::MIN), |(lo, hi), v| {
            let a = along(glam::Vec3::from_array(v.position));
            (lo.min(a), hi.max(a))
        });
        assert!(fire_from > wad_from && fire_from < wad_to, "{name}: the fire's foot is not down in the wad");
        assert!(fire_to > wad_to + 6.0 * T, "{name}: the fire stands no taller than the wad it burns on");
    }
    assert_eq!(lit, 6, "the lit hand torch, the lit standing torch and a lit wall torch each way are not all here");
}

#[test]
fn a_torch_on_a_wall_touches_its_wall() {
    // **The wall torch's whole point is the wall.** Leaned out by a
    // matrix, the stick could as easily stand a hair off the stone --
    // a torch floating in front of a wall -- or, put on the wall's plane
    // by one edge, touch it only at a corner, which is how it was and what
    // the owner saw ("уголком не касается стены"). So, each way it can
    // face: the wall is the cell `support_at` names, the stick goes into
    // that wall -- every one of its four long edges crosses the face, so
    // the face cuts it whole -- and no deeper than its socket; and the
    // torch leans *away* from it, its head further out than its foot.
    use primitive_shared::types as t;
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    for block in [t::BLOCK_WALL_TORCH, t::BLOCK_WALL_TORCH_OUT] {
        for facing in [t::Facing::North, t::Facing::East, t::Facing::South, t::Facing::West] {
            let torch = t::faced(block, facing);
            let (mut v, mut i, mut flames) = (Vec::new(), Vec::new(), Vec::new());
            wall_torch_block([0.0; 3], torch, &layers, 0x0F, &mut v, &mut i, &mut flames);
            let (dx, _, dz) = t::support_at(torch);
            let toward = glam::Vec3::new(dx as f32, 0.0, dz as f32);
            // How far out of the wall's face a point is: the face is the
            // cell's side toward the wall, half a block from its middle.
            let out_of_wall = |p: glam::Vec3| 0.5 - (p - glam::Vec3::new(0.5, 0.0, 0.5)).dot(toward);
            let boxes: Vec<glam::Vec3> =
                v.chunks_exact(4).filter(|q| !is_fire(&layers, q)).flatten().map(|v| glam::Vec3::from_array(v.position)).collect();
            let deepest = boxes.iter().map(|&p| out_of_wall(p)).fold(f32::MAX, f32::min);
            assert!(
                deepest < 0.0 && deepest > -4.0 * T,
                "{} facing {facing:?}: the torch goes {:.4} into its wall, not into it by its socket",
                t::block_name(block),
                -deepest
            );
            // The stick's foot is its lowest face; its four corners are
            // the ends of the four long edges, and each must be in the wall.
            let foot = v
                .chunks_exact(4)
                .filter(|q| !is_fire(&layers, q))
                .min_by(|a, b| {
                    let low = |q: &[Vertex]| q.iter().map(|v| v.position[1]).sum::<f32>();
                    low(a).total_cmp(&low(b))
                })
                .expect("a torch has a stick");
            for corner in foot {
                let out = out_of_wall(glam::Vec3::from_array(corner.position));
                assert!(
                    out < 0.0,
                    "{} facing {facing:?}: a corner of the stick's foot is {out:.4} out of the wall -- it meets the wall at an edge",
                    t::block_name(block)
                );
            }
            // The upper half of the torch stands further out than the
            // lower half: it leans away from the wall.
            let middle_y = boxes.iter().map(|p| p.y).sum::<f32>() / boxes.len() as f32;
            let mean_out = |upper: bool| {
                let half: Vec<f32> = boxes.iter().filter(|p| (p.y > middle_y) == upper).map(|&p| out_of_wall(p)).collect();
                half.iter().sum::<f32>() / half.len() as f32
            };
            assert!(
                mean_out(true) > mean_out(false) + 0.25 * T,
                "{} facing {facing:?}: the torch does not lean out of its wall",
                t::block_name(block)
            );
        }
    }
}

#[test]
fn a_torch_on_a_wall_burns_in_its_own_cell() {
    // The light map lights a wall torch from its own cell; its fire has
    // to be there, or the light comes from somewhere the fire is not.
    // **In its upper half, not its middle**: a fire at the middle left
    // three sixteenths of stick on the wall under it, a head with no torch
    // (`mesh::WALL_TORCH_STICK`), and a torch on a wall burns above where
    // it is pushed in.
    use primitive_shared::types as t;
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    for facing in [t::Facing::North, t::Facing::East, t::Facing::South, t::Facing::West] {
        let (mut v, mut i, mut flames) = (Vec::new(), Vec::new(), Vec::new());
        wall_torch_block([0.0; 3], t::faced(t::BLOCK_WALL_TORCH, facing), &layers, 0x0F, &mut v, &mut i, &mut flames);
        let fire: Vec<glam::Vec3> = v.chunks_exact(4).filter(|q| is_fire(&layers, q)).flatten().map(|v| glam::Vec3::from_array(v.position)).collect();
        assert_eq!(fire.len(), 8, "facing {facing:?}: the fire is not two cards");
        let middle = fire.iter().sum::<glam::Vec3>() / fire.len() as f32;
        let across = (middle - glam::Vec3::splat(0.5)) * glam::Vec3::new(1.0, 0.0, 1.0);
        assert!(
            across.abs().max_element() < 0.25 && middle.y > 0.5 && middle.y < 1.0,
            "facing {facing:?}: the fire's middle {middle:?} is not in the upper half of its cell"
        );
        assert_eq!(flames.len(), 12, "facing {facing:?}: the fire is not in the cut-out pass");
    }
}

#[test]
fn every_face_of_a_leaning_torch_is_lit_as_the_way_it_faces() {
    // The rack's lesson, for a model turned by a matrix: a face's light
    // word has to be the nearest axis to the way the face is wound, or
    // the leaning stick is shaded as some other side of itself.
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    for (name, vertices, _) in every_torch().into_iter().filter(|(name, _, _)| name.starts_with("wall_torch")) {
        for quad in vertices.chunks_exact(4).filter(|q| !is_fire(&layers, q)) {
            let p = |k: usize| glam::Vec3::from_array(quad[k].position);
            let wound = (p(1) - p(0)).cross(p(2) - p(1));
            let declared = ((quad[0].light() >> 10) & 7) as u8;
            assert_eq!(declared, crate::engine::item_model::nearest_face(wound), "{name}: a face wound {wound:?} is lit as face {declared}");
        }
    }
}

#[test]
fn a_torch_s_fire_is_two_cards_through_its_axis_and_not_a_box() {
    // **The owner's report**: "у нового факела проблема с пламенем оно
    // как куб с прозрачными частями". The fire was three boxes stepped in
    // 6-4-2, each wearing the drawing of fire cut out by its alpha: four
    // straight vertical edges where the faces met, and the far faces
    // drawing the box again through the holes in the near ones. So, on
    // every lit torch: the fire is exactly two quads, each an upright
    // card whose plane holds the head's axis -- a card has no edges but
    // the drawing's own -- and the two wear different sheets, so they are
    // never one silhouette at right angles to itself.
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    for (name, vertices, _) in every_torch() {
        let fire: Vec<&[Vertex]> = vertices.chunks_exact(4).filter(|q| is_fire(&layers, q)).collect();
        if fire.is_empty() {
            continue;
        }
        assert_eq!(fire.len(), 2, "{name}: the fire is {} quads, not two crossed cards", fire.len());
        assert_ne!(fire[0][0].tex_layer(), fire[1][0].tex_layer(), "{name}: both cards wear one sheet of fire");
        // A torch on a wall leans, and its cards lean with it; the rest
        // stand upright on the head's axis.
        for card in fire.iter().filter(|_| !name.starts_with("wall_torch")) {
            let p = |k: usize| glam::Vec3::from_array(card[k].position);
            let normal = (p(1) - p(0)).cross(p(2) - p(1)).normalize();
            assert!(normal.y.abs() < 1e-4, "{name}: a card of fire is not upright");
            let axis = glam::Vec3::new(0.5, p(0).y, 0.5);
            assert!(normal.dot(axis - p(0)).abs() < 1e-4, "{name}: a card of fire does not stand on the head's axis");
        }
    }
}

#[test]
fn a_torch_in_the_hand_and_a_torch_on_a_pole_wear_one_head() {
    // **One definition, and this is what holds it to being one.** The
    // hand torch and the standing torch were drawn by two pieces of code
    // that agreed on nothing -- a sprite with a quad of torch fire, and
    // a pole with a box of embers and the hearth's fire -- so a torch
    // looked like a different object in the hand from on the pole it was
    // bound to. Both are `torch_head` now; this compares what they emit,
    // corner for corner, so a second head cannot creep back in.
    use primitive_shared::types as t;
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    // The hand torch's stick: five faces, its top open in the binding.
    const STICK: usize = 5 * 4;
    for (held, set_up) in [(t::BLOCK_TORCH_LIT, t::BLOCK_STANDING_TORCH_LIT), (t::BLOCK_TORCH_SPENT, t::BLOCK_STANDING_TORCH_OUT)] {
        let (mut hand, mut hand_indices) = (Vec::new(), Vec::new());
        assert!(carried_model(held, &layers, &mut hand, &mut hand_indices));
        let (mut pole, mut pole_indices, mut flames) = (Vec::new(), Vec::new(), Vec::new());
        standing_torch_block([0.0; 3], set_up, &layers, 0x0F, &mut pole, &mut pole_indices, &mut flames);
        let head = &hand[STICK..];
        assert_eq!(head.len(), pole.len(), "{}: the hand's head and the pole's are not the same boxes", t::block_name(held));
        for (a, b) in head.iter().zip(pole.iter()) {
            let lowered = [a.position[0], a.position[1] - HAND_TORCH_FOOT * T, a.position[2]];
            for (low, pole) in lowered.iter().zip(b.position.iter()) {
                assert!((low - pole).abs() < 1e-5, "{}: a corner of the head is not where the pole's is", t::block_name(held));
            }
            assert_eq!((a.uv, a.packed), (b.uv, b.packed), "{}: the head wears another picture or light on the pole", t::block_name(held));
        }
        // ...and it stands on the end of its stick in both.
        let stick_top = bounds(hand[..STICK].chunks_exact(4)).1.y;
        let binding_foot = bounds(head.chunks_exact(4)).0.y;
        assert!((stick_top - binding_foot).abs() < 2.0 * BITE * T + 1e-5, "{}: the head floats off its stick", t::block_name(held));
    }
}

#[test]
fn a_standing_torch_burns_in_the_middle_of_the_cell_its_light_comes_from() {
    // The light map lights a standing torch from its top cell and a
    // lamp's shadows are thrown from that cell's middle (`lamp_shadow`).
    // The fire used to stand from half that cell to a quarter of a block
    // into the one above it: shadows cast from a point most of a quarter
    // of a block under the flame that was drawn. Within a texel now.
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let (mut v, mut i, mut flames) = (Vec::new(), Vec::new(), Vec::new());
    standing_torch_block([0.0; 3], primitive_shared::types::BLOCK_STANDING_TORCH_LIT, &layers, 0x0F, &mut v, &mut i, &mut flames);
    let (low, high) = bounds(v.chunks_exact(4).filter(|q| is_fire(&layers, q)));
    let middle = (low + high) * 0.5;
    for axis in 0..3 {
        assert!(
            (middle[axis] - 0.5).abs() <= T + 1e-4,
            "the fire's middle is {middle:?}, not the middle of the cell its light comes from"
        );
    }
    assert!(low.y >= 0.0 && high.y <= 1.0, "the fire reaches out of its own cell: {low:?} to {high:?}");
}

/// How many quads one log of a pile is drawn with: the core's six and
/// the two slabs' five each (`log_pile_block`).
const QUADS_A_PILED_LOG: usize = 16;

#[test]
fn a_log_pile_is_drawn_exactly_where_it_is_walked_into() {
    // **Drawn = collided, log by log.** A pile used to be a cube drawn
    // and a cube collided; now it is its logs in both
    // (`pit::pile_log_boxes`), and the two have to stay one list. If the
    // drawing moved a log and the collider did not, a player would stand
    // on air beside a log or walk into one. So: as many logs drawn as the
    // pile holds, and each log's quads fill the box a body walks into --
    // to the texel: the collider keeps its thirds of a cell and the
    // drawing lays each edge on the nearest sixteenth (`log_pile_block`),
    // so a log is drawn at most a third of a texel and the hair every box
    // is grown by off where it is walked into, and never a log's width.
    use primitive_shared::pit::{log_pile, pile_log_boxes, PILE_LOGS_MAX};
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    for logs in 1..=PILE_LOGS_MAX {
        let block = log_pile(logs);
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        log_pile_block([0.0; 3], block, &layers, 0xFF, &mut vertices, &mut indices);
        let boxes: Vec<_> = pile_log_boxes(block).collect();
        assert_eq!(boxes.len(), usize::from(logs));
        assert_eq!(vertices.len(), boxes.len() * QUADS_A_PILED_LOG * 4, "a pile of {logs} is not {logs} logs drawn");
        for (drawn, (from, to)) in vertices.chunks_exact(QUADS_A_PILED_LOG * 4).zip(&boxes) {
            let lo = drawn.iter().fold([f32::MAX; 3], |m, v| std::array::from_fn(|k| m[k].min(v.position[k])));
            let hi = drawn.iter().fold([f32::MIN; 3], |m, v| std::array::from_fn(|k| m[k].max(v.position[k])));
            for k in 0..3 {
                let hair = BITE * T + T / 3.0 + 1e-5;
                assert!(
                    (lo[k] - from[k]).abs() <= hair && (hi[k] - to[k]).abs() <= hair,
                    "a pile of {logs}: a log drawn over {lo:?}..{hi:?} is walked into as {from:?}..{to:?}"
                );
            }
        }
    }
}

#[test]
fn a_piled_log_shows_its_ends_north_and_south_and_its_bark_elsewhere_in_the_piles_own_wood() {
    // The pile's wood is in its id (`types::furniture_wood`), set by the
    // server from the logs that went in: a birch pile drawn in oak is
    // the report that put the wood there ("в стопке полен непонятно что
    // за дерево"). And the ends are the faces the logs' length points
    // along -- a swing that laid the log one way and lit or dressed it
    // another would put rings on its flank.
    use primitive_shared::pit::log_pile;
    use primitive_shared::types::in_wood;
    use primitive_shared::wood::WOODS;
    // The numbered fixture numbers the first 512 ids; a wood whose log
    // lies past them comes back as picture nought on every face, and is
    // left out rather than passed. Oak and birch, at least, are in it.
    let textures = crate::engine::texture::FaceLayers::numbered_for_test();
    let mut asked = 0;
    for (wood, kind) in WOODS.iter().enumerate() {
        let (end, bark) = (textures.layer_for_face(kind.log, crate::engine::texture::FACE_TOP), textures.layer_for_face(kind.log, 2));
        if end == bark {
            continue;
        }
        asked += 1;
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        log_pile_block([0.0; 3], in_wood(log_pile(8), wood), &textures, 0xFF, &mut vertices, &mut indices);
        for quad in vertices.chunks_exact(4) {
            let face = ((quad[0].light() >> 10) & 7) as usize;
            let want = if face >= 4 { end } else { bark };
            assert_eq!(quad[0].tex_layer(), want, "wood {wood}: face {face} of a log wears the wrong picture");
        }
    }
    assert!(asked >= 2, "only {asked} woods could be told apart");
}

#[test]
fn every_model_face_wears_its_picture_at_one_texel_to_a_sixteenth() {
    // **The bug this exists for.** The player: "не растягивай не
    // сжимай текстуры просто обрезай". A model's small faces used to
    // be told their size in a crop code that could only say 1, 2, 4,
    // 8 or 16 sixteenths, so a bed's six-sixteenth sides wore eight
    // rows of board, a barrel's fourteen-sixteenth walls wore the
    // whole picture, and a rack's hide was the picture squeezed onto a
    // slab. So the property, on every quad of every box model: along
    // each edge, as far across the picture as along the world, one
    // picture to one block -- which is one texel to one sixteenth.
    for (name, vertices) in every_box_model() {
        for quad in vertices.chunks_exact(4) {
            for v in quad {
                assert_ne!(v.uv & FINE_UV_BIT, 0, "{name}: a face wears a whole picture, not a cut of one");
            }
            for (a, b) in [(0, 1), (1, 2)] {
                let world = glam::Vec3::from(quad[b].position).distance(glam::Vec3::from(quad[a].position));
                let [ua, va] = quad[a].uv();
                let [ub, vb] = quad[b].uv();
                let picture = ((ub - ua).powi(2) + (vb - va).powi(2)).sqrt();
                // A 256th of a picture of rounding at each end, and the
                // `BITE` a box is grown by, which the texture does not.
                let slack = 2.0 / FINE_UNITS + 2.0 * BITE / 16.0;
                assert!(
                    (picture - world).abs() <= slack,
                    "{name}: an edge {world:.4} blocks long wears {picture:.4} of its picture"
                );
            }
        }
    }
}

#[test]
fn every_face_of_the_furniture_is_wound_to_face_outward() {
    // The rack's inside-out bug (see the test below) for every model
    // `push_box` builds, the furniture above all: a bed turned four
    // ways is four chances to wind a face backwards or light it as the
    // face behind it.
    for (name, vertices) in every_box_model() {
        for quad in vertices.chunks_exact(4) {
            let p = |k: usize| glam::Vec3::from_array(quad[k].position);
            let wound = (p(1) - p(0)).cross(p(2) - p(1)).normalize();
            let declared = [
                glam::Vec3::Y,
                glam::Vec3::NEG_Y,
                glam::Vec3::X,
                glam::Vec3::NEG_X,
                glam::Vec3::Z,
                glam::Vec3::NEG_Z,
            ][((quad[0].light() >> 10) & 7) as usize];
            assert!(wound.dot(declared) > 0.99, "{name}: a face wound {wound:?} is lit as {declared:?}");
        }
    }
}

#[test]
fn a_bed_has_its_pillow_at_the_head_whichever_way_it_lies() {
    // The head half is the cell behind the foot (`types::bed_partner`),
    // and the model is turned by `bed_quarters` rather than by the
    // facing's own count because `push_box` turns the other way round.
    // Getting that wrong puts the pillow at the foot of every east- and
    // west-facing bed, and nothing about the geometry is otherwise
    // wrong -- so the test asks where the pillow is.
    use primitive_shared::types::{bed_half, Facing};
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let piece_centre = |v: &[Vertex], piece: usize| {
        let quads = &v[piece * 24..(piece + 1) * 24];
        let sum = quads.iter().fold(glam::Vec3::ZERO, |s, x| s + glam::Vec3::from(x.position));
        sum / 24.0
    };
    let head_half = crate::logic::models::prop(crate::logic::models::Prop::BedHead);
    let pillow = head_half.iter().position(|p| p.material == Material::Wool).unwrap();
    let headboard = head_half.iter().position(|p| p.name == "headboard").expect("the bed has a headboard");
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        // Unpartnered, so every box has all six faces and the piece
        // index is the quad index over six.
        furniture_block([0.0; 3], bed_half(facing, true), false, &layers, 0xFF, &mut v, &mut i);
        let (dx, dz) = facing.step();
        let toward_head = glam::Vec2::new(-dx as f32, -dz as f32);
        // The pillow's middle is three sixteenths from the cell's, the
        // headboard's six and a half; a turned-round bed puts either on
        // the far side, a negative distance.
        for (piece, what) in [(pillow, "pillow"), (headboard, "headboard")] {
            let c = piece_centre(&v, piece);
            let offset = glam::Vec2::new(c.x - 0.5, c.z - 0.5);
            assert!(
                offset.dot(toward_head) > 0.1,
                "a bed facing {facing:?} has its {what} at {offset:?}, not toward its head {toward_head:?}"
            );
        }
    }
}

#[test]
fn a_straw_pallet_has_its_bolster_at_the_head_whichever_way_it_lies() {
    // The pallet has no posts and no headboard: the roll of straw at one
    // end is the whole of which way it lies, and the body is laid head
    // toward the head half (`lying_place` on the server). Turned by the
    // stool's count, as the one-cell heap was, every east- and
    // west-facing pallet would put a sleeper's feet on the bolster.
    use primitive_shared::types::{bed_half_of, Facing, BLOCK_STRAW_BED};
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        // Unpartnered, so every box has all six faces.
        furniture_block([0.0; 3], bed_half_of(BLOCK_STRAW_BED, facing, true), false, &layers, 0xFF, &mut v, &mut i);
        let bolster = crate::logic::models::prop(crate::logic::models::Prop::StrawBedHead)
            .iter()
            .position(|p| p.name == "bolster")
            .expect("the pallet has a bolster");
        let quads = &v[bolster * 24..(bolster + 1) * 24];
        let c = quads.iter().fold(glam::Vec3::ZERO, |s, x| s + glam::Vec3::from(x.position)) / 24.0;
        let (dx, dz) = facing.step();
        let toward_head = glam::Vec2::new(-dx as f32, -dz as f32);
        let offset = glam::Vec2::new(c.x - 0.5, c.z - 0.5);
        assert!(
            offset.dot(toward_head) > 0.1,
            "a pallet facing {facing:?} has its bolster at {offset:?}, not toward its head {toward_head:?}"
        );
    }
}

#[test]
fn a_chair_has_its_back_behind_whoever_sits_in_it_whichever_way_it_faces() {
    // The server turns a sitter to `types::seat_yaw`, which is the
    // chair's facing; the model is turned by `bed_quarters`. If the two
    // disagree about which way is the front, every east- and west-facing
    // chair is sat in facing its own back -- and nothing about the
    // geometry is otherwise wrong, so the test asks where the back is.
    use primitive_shared::types::{faced, seat_yaw, Facing, BLOCK_CHAIR};
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let chair = faced(BLOCK_CHAIR, facing);
        let (mut v, mut i) = (Vec::new(), Vec::new());
        furniture_block([0.0; 3], chair, false, &layers, 0xFF, &mut v, &mut i);
        let rail = crate::logic::models::prop(crate::logic::models::Prop::Chair)
            .iter()
            .position(|p| p.name == "top rail")
            .expect("the chair has a top rail");
        let quads = &v[rail * 24..(rail + 1) * 24];
        let centre = quads.iter().fold(glam::Vec3::ZERO, |s, x| s + glam::Vec3::from(x.position)) / 24.0;
        let yaw = seat_yaw(chair).expect("a chair faces a way");
        let looking = glam::Vec2::new(yaw.cos(), yaw.sin());
        let offset = glam::Vec2::new(centre.x - 0.5, centre.z - 0.5);
        assert!(
            offset.dot(looking) < -0.2,
            "a chair facing {facing:?} has its back at {offset:?}, in front of a sitter looking along {looking:?}"
        );
        assert!(centre.y > 0.9, "the top rail of a chair facing {facing:?} is not at the top");
    }
}

#[test]
fn a_model_is_lit_by_the_air_round_it_not_by_its_own_cell() {
    // **The bug this exists for**: a drying rack drawn pitch black at
    // night between two lit blocks. Light flooding into a rack's cell
    // pays the rack's own opacity, so at the edge of a fire's reach the
    // cell holds nothing while the air beside it still holds some, and
    // the model took its own cell's light. Fixed in `model_light`.
    use primitive_shared::types::{faced, Facing, BLOCK_DRYING_RACK, BLOCK_GRASS};
    let rack = faced(BLOCK_DRYING_RACK, Facing::South);
    let mut cache = super::plant_tests::cache_of(|x, y, z| match (x, y, z) {
        (_, 0, _) => BLOCK_GRASS,
        (8, 1, 8) => rack,
        _ => BLOCK_AIR,
    });
    let at = |x: i32, y: usize, z: i32| padded_index((x + PAD) as usize, y, (z + PAD) as usize);
    // The rack's cell: dim sky, no fire. The air east of it: firelight.
    cache.light[at(8, 1, 8)] = 0x0B;
    cache.light[at(9, 1, 8)] = 0x3F;
    let mesh = super::plant_tests::mesh_of(&cache);
    // Strictly above the turf's top at y 1 and below the rack's own
    // top, which is where nothing but the rack has a corner.
    let rack_vertices: Vec<_> = mesh
        .vertices
        .iter()
        .filter(|v| {
            (8.0..=9.0).contains(&v.position[0])
                && v.position[1] > 1.01
                && v.position[1] < 1.99
                && (8.0..=9.0).contains(&v.position[2])
        })
        .collect();
    assert!(!rack_vertices.is_empty(), "the rack drew nothing");
    for v in rack_vertices {
        let light = v.light();
        assert_eq!(light & 15, 15, "the rack took its own cell's sky, not the open sky over it");
        assert_eq!((light >> 4) & 15, 3, "the rack took its own cell's firelight, not the air's beside it");
    }
}

#[test]
fn no_block_leaves_a_hole_in_the_floor_under_it() {
    // **The bug this exists for, found five times one block at a
    // time.** A block whose row is a part-height cube hides the top
    // face of whatever it stands on, which is right for a drift and a
    // square of sky for anything drawn narrower than its cell: a dead
    // boar, a barrel, a jug, a nest, and -- the fifth photograph -- a
    // straw bed standing in a pale blue square in the test world's
    // gallery. So every block there is, on one cell of turf: either the
    // turf's top is still drawn, or what stands on it draws a roof over
    // the whole of the cell itself.
    use primitive_shared::types::{BLOCK_GRASS, KIND_MASK};
    // A hundredth of a block of slack, not a thousandth: a part-height
    // cube and a model's boxes are grown past their cell by a hair
    // (`BITE`, an eight-hundredth) so they overlap what they touch, and
    // with a tighter footprint every corner of a campfire fell outside
    // it and the fire read as drawing nothing at all.
    let footprint = |p: [f32; 3]| (8.0 - 0.01..=9.0 + 0.01).contains(&p[0]) && (8.0 - 0.01..=9.0 + 0.01).contains(&p[2]);
    let mut holes = Vec::new();
    for id in 1..=KIND_MASK {
        if !primitive_shared::blocks::is_defined(id) || primitive_shared::types::is_air(id) {
            continue;
        }
        let cache = super::plant_tests::cache_of(|x, y, z| match (x, y, z) {
            (8, 0, 8) => BLOCK_GRASS,
            (8, 1, 8) => id,
            _ => BLOCK_AIR,
        });
        let mesh = super::plant_tests::mesh_of(&cache);
        let (mut floor, mut roof) = (0.0f32, 0.0f32);
        for tri in mesh.indices.chunks_exact(3) {
            let v = [0, 1, 2].map(|k| &mesh.vertices[tri[k] as usize]);
            if !v.iter().all(|x| footprint(x.position)) || (v[0].light() >> 10) & 7 != 0 {
                continue;
            }
            let p = v.map(|x| glam::Vec3::from(x.position));
            let area = (p[1] - p[0]).cross(p[2] - p[0]).y.abs() * 0.5;
            if p.iter().all(|q| (q.y - 1.0).abs() < 1e-4) {
                floor += area;
            } else if p.iter().all(|q| q.y > 1.0 + 1e-4) {
                roof += area;
            }
        }
        if floor < 0.999 && roof < 0.999 {
            // What *was* drawn over the cell, so a hole can be told
            // from a roof this count missed: face, height, and whether
            // the triangle sits in the solid or the cut-out range.
            let mut drawn = std::collections::BTreeSet::new();
            for (n, tri) in mesh.indices.chunks_exact(3).enumerate() {
                let v = [0, 1, 2].map(|k| &mesh.vertices[tri[k] as usize]);
                if v.iter().all(|x| footprint(x.position)) {
                    let ys = v.map(|x| (x.position[1] * 1000.0).round() as i32);
                    let range = if (n * 3) < mesh.leaf_end as usize { "solid/leaf" } else { "sprite/blend" };
                    drawn.insert(format!("face {} y {:?} {range}", (v[0].light() >> 10) & 7, ys));
                }
            }
            let above = mesh
                .vertices
                .iter()
                .filter(|v| footprint(v.position) && v.position[1] > 1.0 + 1e-3)
                .count();
            holes.push(format!(
                "{} ({id}): turf top {floor:.3}, roof {roof:.3}; cover {}, cutout {}, flat {}, cross {}; \
                 {above} vertices above the turf, indices {} (leaf_end {}, sprite_end {}); over the cell: {:?}",
                primitive_shared::types::block_name(id),
                cover_of(id),
                is_cutout(id),
                is_flat(id),
                is_cross(id),
                mesh.indices.len(),
                mesh.leaf_end,
                mesh.sprite_end,
                drawn.into_iter().take(12).collect::<Vec<_>>()
            ));
        }
    }
    assert!(
        holes.is_empty(),
        "these hide the turf's top under them and draw no roof over the cell, so the sky \
         shows through the floor:\n  {}",
        holes.join("\n  ")
    );
}

#[test]
fn every_face_of_a_model_box_is_wound_to_face_outward() {
    // **The bug this test exists for.** `push_box` wound its +Z and
    // -Z faces backwards. `FrontFace::Ccw` therefore culled the
    // face pointing at the player and drew the one behind it:
    // every box of the drying rack was rendered inside-out, and
    // what a player saw was thin bright slivers of a pole's far
    // side standing at the model's corners like blades. Nothing
    // about the coordinates was wrong -- so the tests that checked
    // coordinates all passed, twice, while the model stayed broken.
    //
    // Winding and the light word are checked together because they
    // are two statements of one fact. The shader turns the face
    // index into a normal (`face_normal` in shader.wgsl); if that
    // disagrees with the geometry, the box is lit as though it
    // faced another way -- which is the second bug this caught, on
    // racks that had been turned.
    use primitive_shared::types::{faced, rack_with_hide, Facing, BLOCK_DRYING_RACK};
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        for loaded in [false, true] {
            let block = rack_with_hide(faced(BLOCK_DRYING_RACK, facing), loaded);
            let (mut v, mut i) = (Vec::new(), Vec::new());
            rack_block([0.0, 0.0, 0.0], block, RackColumns::Lone, &layers, 0xFF, &mut v, &mut i);
            assert!(!v.is_empty());
            for quad in v.chunks_exact(4) {
                let p = |k: usize| glam::Vec3::from_array(quad[k].position);
                let wound = (p(1) - p(0)).cross(p(2) - p(1)).normalize();
                let face = (quad[0].light() >> 10) & 7;
                let declared = match face {
                    0 => glam::Vec3::Y,
                    1 => glam::Vec3::NEG_Y,
                    2 => glam::Vec3::X,
                    3 => glam::Vec3::NEG_X,
                    4 => glam::Vec3::Z,
                    _ => glam::Vec3::NEG_Z,
                };
                assert!(
                    wound.dot(declared) > 0.99,
                    "{facing:?} loaded={loaded}: a face wound toward {wound:?} \
                     carries face index {face}, which the shader reads as {declared:?}"
                );
            }
        }
    }
}

/// A hide frame in every facing, bare, with a raw skin and with a cured
/// one: what the three tests below walk round.
fn laced_hides() -> Vec<(String, BlockId, Vec<Vertex>)> {
    use primitive_shared::types::{faced, hide_frame_showing, Facing, BLOCK_HIDE_FRAME};
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let mut out = Vec::new();
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        for (state, raw, cured) in [("bare", false, false), ("raw", true, false), ("cured", false, true)] {
            let block = hide_frame_showing(faced(BLOCK_HIDE_FRAME, facing), raw, cured);
            let (mut v, mut i) = (Vec::new(), Vec::new());
            rack_block([0.0; 3], block, RackColumns::Lone, &layers, 0xFF, &mut v, &mut i);
            assert!(!v.is_empty(), "a {state} hide frame facing {facing:?} drew nothing");
            out.push((format!("{state} {facing:?}"), block, v));
        }
    }
    out
}

#[test]
fn a_laced_hide_is_drawn_exactly_where_it_is_walked_into_and_aimed_at() {
    // **Drawn = collided.** The hide frame has been drawn three ways -- the
    // old rack's A of poles, a skin pegged out on the ground, and now a
    // skin laced into a standing frame -- and each time the collider and
    // the aim have had to follow, or a player walks through a pole or into
    // air and the cracks are drawn beside the thing being broken. So in
    // every facing and state, what is drawn above the ground is inside the
    // box a body walks into and a ray stops at, and that box comes to
    // within a quarter of a sixteenth of the drawing on every side but
    // the floor.
    let slack = BITE * T + 1e-4;
    let loose = 0.25 * T + slack;
    for (name, block, v) in laced_hides() {
        let (low, high) = extent(&v);
        let low = low.max(glam::Vec3::new(f32::MIN, 0.0, f32::MIN));
        let mut walked = Vec::new();
        primitive_shared::geometry::for_each_block_box(block, 0, 0, 0, |_, _, _| BLOCK_AIR, |min, max| walked.push((min, max)));
        let aimed = primitive_shared::geometry::block_box_for_aim(block, 0, 0, 0, false).expect("a hide frame is aimed at");
        assert_eq!(walked, [aimed], "{name}: walked into as {walked:?} and aimed at as {aimed:?}");
        let (min, max) = aimed;
        for axis in 0..3 {
            assert!(
                low[axis] >= min[axis] - slack && high[axis] <= max[axis] + slack,
                "{name}: drawn {low}..{high} out of the box {min:?}..{max:?}"
            );
            assert!(max[axis] - high[axis] <= loose, "{name}: the box stands {} past the drawing on axis {axis}", max[axis] - high[axis]);
            if axis != 1 {
                assert!(low[axis] - min[axis] <= loose, "{name}: the box stands {} short of the drawing on axis {axis}", low[axis] - min[axis]);
            }
        }
        // ...and it is a frame a body walks round: a cell tall, and thin.
        assert!(max[1] - min[1] > primitive_shared::geometry::PLAYER_STEP_HEIGHT, "{name}: {} tall is stepped over", max[1] - min[1]);
        assert!((max[0] - min[0]).min(max[2] - min[2]) < 3.0 * T, "{name}: {min:?}..{max:?} is not a frame's depth");
    }
}

#[test]
fn every_face_of_a_laced_hide_is_wound_outward_and_lit_as_the_way_it_points() {
    // The rack's inside-out bug (`every_face_of_a_model_box_is_wound_to_face_outward`)
    // on a model whose boxes lean: the lacing runs from the skin to the
    // poles in a zig-zag, each lace turned about one axis (`Tilt`). A leaning face points along no axis, so what the shader
    // is told is the nearest of the six to its winding -- and the winding
    // must point out of its own box, or `FrontFace::Ccw` culls the side a
    // player sees and draws the one behind it.
    for (name, _, v) in laced_hides() {
        for (index, quad) in v.chunks_exact(4).enumerate() {
            let p = |k: usize| glam::Vec3::from_array(quad[k].position);
            let wound = (p(1) - p(0)).cross(p(2) - p(1));
            assert_eq!(
                (quad[0].light() >> 10) & 7,
                crate::engine::item_model::nearest_face(wound) as u32,
                "{name}: face {index}, wound toward {wound:?}, is lit as another"
            );
            // Every box is six faces, emitted together (`push_box_moved`).
            let first = index / 6 * 24;
            let middle = v[first..first + 24].iter().map(|c| glam::Vec3::from_array(c.position)).sum::<glam::Vec3>() / 24.0;
            let centre = (p(0) + p(1) + p(2) + p(3)) / 4.0;
            assert!(wound.dot(centre - middle) > 0.0, "{name}: face {index} is wound into its own box");
        }
    }
}

#[test]
fn a_hide_frame_shows_loose_lacing_when_bare_and_its_skin_raw_or_cured_when_loaded() {
    // **The skin stays in the frame until it is taken up.** It used to show
    // on the frame only while it was raw, so the frame looked bare exactly
    // when there was leather in it to collect (`types::HIDE_CURED`). Now:
    // bare is the frame with its lacing hanging loose; loaded is the same
    // frame, the lacing taut to the skin, and the skin in the hide's pictures
    // while raw and leather's once cured -- the same boxes, so the only
    // thing that changes as it dries is its colour.
    use crate::logic::models::{prop, Prop};
    use primitive_shared::types::{faced, hide_frame_showing, Facing, BLOCK_HIDE_FRAME};
    let model = prop(Prop::HideFrame);
    let (bare, skin) = (model.iter().filter(|p| p.bare).count(), model.iter().filter(|p| p.loaded).count());
    let always = model.len() - bare - skin;
    assert!(bare > 0 && skin > 0 && always >= 4 * 2, "a frame of {always} boxes, {bare} loose and {skin} of skin and taut cord");
    let raw_skin = [Material::StretchedHide, Material::Hide];
    let cured_skin = [Material::StretchedLeather, Material::Leather];
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let frame = faced(BLOCK_HIDE_FRAME, facing);
        let quads = |block: BlockId| {
            let (mut v, mut i) = (Vec::new(), Vec::new());
            rack_block([0.0; 3], block, RackColumns::Lone, &crate::engine::texture::FaceLayers::empty_for_test(), 0xFF, &mut v, &mut i);
            v.len() / 4
        };
        let (empty, raw, cured) = (frame, hide_frame_showing(frame, true, false), hide_frame_showing(frame, false, true));
        assert_eq!(quads(empty), (always + bare) * 6, "{facing:?}: the bare frame is not its poles and loose lacing");
        assert_eq!(quads(raw), (always + skin) * 6, "{facing:?}: the loaded frame is not its poles, skin and lacing");
        assert_eq!(quads(cured), quads(raw), "{facing:?}: the skin changed shape as it cured");
        for (block, want, not) in [(raw, raw_skin, cured_skin), (cured, cured_skin, raw_skin)] {
            let pieces = hide_frame_pieces(block);
            let worn: Vec<Material> = pieces.iter().filter(|p| p.loaded).map(|p| p.material).collect();
            assert!(
                worn.iter().any(|m| want.contains(m)) && !worn.iter().any(|m| not.contains(m)),
                "{facing:?} {block:#x}: the skin wears {worn:?}"
            );
            assert!(pieces.iter().filter(|p| !p.loaded).all(|p| !raw_skin.contains(&p.material) && !cured_skin.contains(&p.material)));
        }
    }
}

/// **The report**: "у предметов нету 3д модели только блок или
/// текстура" -- a barrel held as a picture of a barrel, a table dropped
/// as a cube of planks. Every block that `build_mesh` draws as a model and
/// a player can carry has to answer `has_carried_model`, and asking must
/// be the same as building: a block that says yes and builds nothing is
/// an invisible barrel, and one that builds without saying so is never
/// asked.
#[test]
fn every_block_with_a_carried_model_builds_it_and_no_other_block_builds_one() {
    use primitive_shared::types::{
        ALL_BLOCK_IDS, BLOCK_BARREL, BLOCK_BED, BLOCK_BOUGH, BLOCK_CAMPFIRE, BLOCK_CAMPFIRE_LIT,
        BLOCK_DRYING_RACK, BLOCK_JUG, BLOCK_STONE, BLOCK_STOOL, BLOCK_STRAW_BED, BLOCK_TABLE,
        BLOCK_TWIG,
    };
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    for &(block, name) in ALL_BLOCK_IDS {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        let built = carried_model(block, &layers, &mut v, &mut i);
        assert_eq!(built, has_carried_model(block), "{name}: asking and building disagree");
        assert_eq!(built, !v.is_empty(), "{name}: built {} vertices", v.len());
        assert_eq!(i.len(), v.len() / 4 * 6, "{name}: a model that is not made of quads");
    }
    for block in [
        BLOCK_BARREL,
        BLOCK_JUG,
        BLOCK_BED,
        BLOCK_TABLE,
        BLOCK_STOOL,
        BLOCK_STRAW_BED,
        BLOCK_DRYING_RACK,
        BLOCK_CAMPFIRE,
        BLOCK_CAMPFIRE_LIT,
        BLOCK_TWIG,
        BLOCK_BOUGH,
    ] {
        assert!(
            has_carried_model(block),
            "{} is carried as a cube or a sprite",
            primitive_shared::types::block_name(block)
        );
    }
    // ...and a full cube is still a cube.
    assert!(!has_carried_model(BLOCK_STONE));
}

/// "У добытых цельных растений нет корня и земли": a plant dug up whole
/// is held and dropped as its planes in a clod with roots under it, and a
/// picked one is the sprite it always was. Its leaves yellow as it wilts,
/// and its earth does not.
#[test]
fn a_plant_dug_up_whole_is_carried_in_a_clod_with_its_roots_and_a_picked_one_is_not() {
    use primitive_shared::types::{block_kind, BLOCK_FLOWER, BLOCK_TALL_GRASS, VARIANT_SHIFT};
    // Every picture its own number: the leaves, the clod and the earth
    // have to be told apart in what was built.
    let layers = crate::engine::texture::FaceLayers::by_kind_for_test();
    for plant in [BLOCK_FLOWER, BLOCK_TALL_GRASS] {
        let dug = primitive_shared::garden::rooted(plant).unwrap();
        assert!(!has_carried_model(plant), "a picked {plant} is carried as a model");
        assert!(has_carried_model(dug), "a {plant} dug up whole is carried as its sprite");
        let (mut v, mut i) = (Vec::new(), Vec::new());
        assert!(carried_model(dug, &layers, &mut v, &mut i));
        let clod = layers.root_clod();
        assert!(v.iter().any(|v| v.tex_layer() == clod), "no clod under the dug-up {plant}");
        let lowest = v.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
        assert!(lowest < CLOD.0[1] * T - 1e-3, "no roots hang under the clod of the dug-up {plant}");
        let leaves = layers.layer_for_face(plant, cross_face(plant));
        let foot = v.iter().filter(|v| v.tex_layer() == leaves).map(|v| v.position[1]).fold(f32::MAX, f32::min);
        assert!((foot - CLOD.1[1] * T).abs() < 1e-3, "the {plant} does not stand on its clod: foot {foot}");
        assert!(v.iter().filter(|v| v.tex_layer() == leaves).all(|v| v.tint() == 0), "a fresh {plant} is tinted");
        let late = block_kind(plant) | (BlockId::from(primitive_shared::garden::LAST_STAGE) << VARIANT_SHIFT);
        let (mut w, mut j) = (Vec::new(), Vec::new());
        carried_model(late, &layers, &mut w, &mut j);
        assert!(w.iter().filter(|v| v.tex_layer() == leaves).all(|v| v.tint() != 0), "a dying {plant} keeps its green");
        assert!(w.iter().filter(|v| v.tex_layer() != leaves).all(|v| v.tint() == 0), "the clod of a dying {plant} yellowed");
    }
}

/// **A carried model is lit as the world lights it, and where it is.**
/// Spun on the floor or swung in a hand, every face of it has to carry
/// the direction it actually points once it has been turned -- the
/// shader makes the normal out of that index, and a model-space index
/// welds the shading to the model, which is the bug `spun_face` and
/// `world_face_of` were each written for. Checked against the winding of
/// the corners that come out, not against the rotation that put them
/// there: arithmetic checked with its own arithmetic proves nothing.
///
/// And the light is the place's, except for the fire the model carries:
/// the flame of a lit hearth keeps its own full block light.
#[test]
fn a_placed_carried_model_points_its_faces_where_they_went_and_takes_the_light_where_it_is() {
    use primitive_shared::types::{ALL_BLOCK_IDS, MAX_LIGHT};
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let turns = [
        glam::Mat4::IDENTITY,
        glam::Mat4::from_rotation_y(0.7),
        glam::Mat4::from_rotation_y(-2.4) * glam::Mat4::from_scale(glam::Vec3::splat(0.45)),
        // The hand's grip, pitched and turned.
        glam::Mat4::from_rotation_y(-0.6) * glam::Mat4::from_rotation_x(0.2),
        glam::Mat4::from_rotation_z(1.3) * glam::Mat4::from_rotation_x(-0.9),
    ];
    let mut checked = 0;
    for &(block, name) in ALL_BLOCK_IDS {
        let (mut model, mut model_indices) = (Vec::new(), Vec::new());
        if !carried_model(block, &layers, &mut model, &mut model_indices) {
            continue;
        }
        for transform in turns {
            let (mut v, mut i) = (Vec::new(), Vec::new());
            place_carried(&model, &model_indices, transform, (9, 2), &mut v, &mut i);
            assert_eq!(v.len(), model.len());
            for (placed, built) in v.chunks_exact(4).zip(model.chunks_exact(4)) {
                let word = placed[0].light();
                let fire = ((built[0].light() >> 4) & 15) as u8;
                assert_eq!(word & 15, 9, "{name}: the sky was not the place's");
                if fire == MAX_LIGHT {
                    assert_eq!((word >> 4) & 15, MAX_LIGHT as u32, "{name}: the flame went out");
                    // A flame faces up whichever way it is seen from:
                    // its winding is not what lights it.
                    continue;
                }
                assert_eq!((word >> 4) & 15, 2, "{name}: the fire was not the place's");
                let p = |k: usize| glam::Vec3::from_array(placed[k].position);
                let wound = (p(1) - p(0)).cross(p(2) - p(1));
                assert_eq!(
                    (word >> 10) & 7,
                    crate::engine::item_model::nearest_face(wound) as u32,
                    "{name} under {transform:?}: a face wound toward {wound:?} says it points elsewhere"
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 1000, "only {checked} faces were checked");
}

#[test]
fn a_meshed_rack_is_made_of_planar_axis_aligned_quads() {
    // The fins bug: in the world -- though not when the model
    // emitter was called on its own -- a rack grew paper-thin sails
    // off its pole tops and bar ends. A sail is a quad whose four
    // corners are not in one axis-aligned plane, so that is the
    // thing to assert.
    use primitive_shared::types::{faced, Facing, BLOCK_DRYING_RACK, BLOCK_GRASS};
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_GRASS;
        }
    }
    blocks[Chunk::index(4, 1, 8)] = faced(BLOCK_DRYING_RACK, Facing::South);
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let out = mesh_it(&chunks, &light, pos);

    let mut rack_quads = 0;
    for quad in out.vertices.chunks_exact(4) {
        // Anything above the grass in the rack's neighbourhood is
        // the rack's own geometry -- and all of it must stay in
        // the rack's cell. The fins were exactly this: real quads
        // standing in the air beside the block they belong to.
        let above_grass = quad.iter().any(|v| v.position[1] > 1.0 + 1e-3);
        let near = quad.iter().any(|v| {
            (2.0..=7.0).contains(&v.position[0]) && (6.0..=11.0).contains(&v.position[2])
        });
        if !above_grass || !near {
            continue;
        }
        rack_quads += 1;
        let span = |axis: usize| {
            let lo = quad.iter().map(|v| v.position[axis]).fold(f32::MAX, f32::min);
            let hi = quad.iter().map(|v| v.position[axis]).fold(f32::MIN, f32::max);
            hi - lo
        };
        let planar = (0..3).any(|axis| span(axis) < 1e-4);
        assert!(
            planar,
            "a twisted quad in the rack: {:?}",
            quad.iter().map(|v| v.position).collect::<Vec<_>>()
        );
        for v in quad {
            let slack = BITE * T + 1e-3; // the seam bite; see `push_box`
            assert!(
                (4.0 - slack..=5.0 + slack).contains(&v.position[0])
                    && (1.0 - slack..=2.0 + slack).contains(&v.position[1])
                    && (8.0 - slack..=9.0 + slack).contains(&v.position[2]),
                "the rack left its cell: {:?}",
                quad.iter().map(|v| v.position).collect::<Vec<_>>()
            );
        }
    }
    assert!(rack_quads >= 20, "only {rack_quads} rack quads; the fixture is wrong");

    // ...and the indices must agree with the vertices: a triangle
    // stitched between two far-apart quads is exactly the kind of
    // paper sail the vertex check above can never see.
    //
    // **Flat, not small.** This used to bound how far a triangle
    // could reach, which caught a sail because a sail is long. It
    // cannot any more: the grass floor under the rack merges into
    // rectangles that legitimately span the chunk (see
    // `MERGE_COPLANAR_FACES`), so length stopped being evidence of
    // anything. What a sail actually is, and what a merged rectangle
    // never is, is a triangle that is not flat against one of the
    // three axes -- so that is what is checked now, which is also
    // what this test is called.
    for triangle in out.indices.chunks_exact(3) {
        let p: Vec<[f32; 3]> = triangle
            .iter()
            .map(|&i| out.vertices[i as usize].position)
            .collect();
        let flat = (0..3).any(|axis| {
            (p[0][axis] - p[1][axis]).abs() < 1e-3 && (p[0][axis] - p[2][axis]).abs() < 1e-3
        });
        assert!(
            flat,
            "a triangle lies across all three axes: {p:?} (indices {triangle:?})"
        );
    }
}

#[test]
fn a_lit_hearth_grows_two_crossing_sheets_of_flame() {
    // **The fire is drawn the way a tuft of grass is.** It used to
    // be a picture on the top face of a block four pixels tall,
    // which from standing height is a bright smear on the ground.
    //
    // Two quads, and -- the part that is easy to get wrong -- two
    // *different* pictures on them. One picture on both is the same
    // silhouette at right angles to itself, which reads as a
    // cardboard X from every angle except the two diagonals.
    use primitive_shared::types::{BLOCK_CAMPFIRE, BLOCK_CAMPFIRE_LIT};
    let mesh_with = |block: primitive_shared::types::BlockId| {
        let pos = ChunkPos::new(0, 0);
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        blocks[Chunk::index(4, 8, 4)] = primitive_shared::types::BLOCK_STONE;
        blocks[Chunk::index(4, 9, 4)] = block;
        let mut chunks = ChunkManager::new(4);
        chunks.insert(Chunk { pos, blocks });
        let mut light = LightMap::new();
        light.load_chunk(&chunks, pos);
        mesh_it(&chunks, &light, pos)
    };

    let lit = mesh_with(BLOCK_CAMPFIRE_LIT);
    let cold = mesh_with(BLOCK_CAMPFIRE);
    // The sprite pass is where cut-out geometry goes.
    let sprites = (lit.sprite_end - lit.leaf_end) as usize;
    assert_eq!(sprites, 12, "a lit hearth should add two quads of flame");
    assert_eq!(
        cold.sprite_end - cold.leaf_end,
        0,
        "an unlit fire is burning"
    );

    // The two quads wear different layers, and both are flames.
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let (a, b) = (layers.flame(0), layers.flame(1));
    assert_ne!(a, b, "both quads of the fire wear the same picture");
    let flame_vertices: Vec<&Vertex> = lit
        .vertices
        .iter()
        .filter(|v| v.tex_layer() == a || v.tex_layer() == b)
        .collect();
    assert_eq!(flame_vertices.len(), 8, "two quads is eight corners");
    assert_eq!(
        flame_vertices.iter().filter(|v| v.tex_layer() == a).count(),
        4,
        "the two sheets are not one quad each"
    );

    // ...and it stands *up*, out of the stones rather than lying on
    // them: the block is a quarter of a cell and the flame reaches
    // most of the way to the ceiling.
    let feet = flame_vertices.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
    let tips = flame_vertices.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
    assert!(feet >= 9.0, "the flame starts below the hearth: {feet}");
    assert!(tips > feet + 0.5, "the flame is flat: {feet} to {tips}");
    assert!(tips < 10.2, "the flame grew through the ceiling: {tips}");
}

#[test]
fn a_chunk_a_million_blocks_out_is_meshed_at_the_same_numbers_as_one_at_the_origin() {
    // **The bug this test exists for.** A vertex used to carry its
    // absolute place in the world. An `f32` a million blocks from
    // the origin has about six centimetres between one representable
    // value and the next, so out where players actually go the mesh
    // itself was quantised: block faces stopped meeting, the texture
    // filter's derivatives went to noise, and the whole world
    // shimmered as the camera moved. It is the one bug in this game
    // that gets *worse* the further you play.
    //
    // The fix is that a vertex now says where it is inside its own
    // chunk and the draw says where the chunk is (see
    // `Vertex::instance_layout`), so the two chunks below have to
    // come out byte for byte identical.
    let far = ChunkPos::new(62_500, -62_500); // a million blocks out
    let near = ChunkPos::new(0, 0);
    let mesh_at = |pos: ChunkPos| {
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                blocks[Chunk::index(x, 8, z)] = primitive_shared::types::BLOCK_STONE;
            }
        }
        let mut chunks = ChunkManager::new(4);
        chunks.insert(Chunk { pos, blocks });
        let mut light = LightMap::new();
        light.load_chunk(&chunks, pos);
        mesh_it(&chunks, &light, pos)
    };
    let there = mesh_at(far);
    let here = mesh_at(near);
    assert!(!here.vertices.is_empty(), "the fixture drew nothing");
    assert_eq!(
        there.vertices.len(),
        here.vertices.len(),
        "a chunk a million blocks out is a different amount of geometry"
    );
    for (a, b) in there.vertices.iter().zip(here.vertices.iter()) {
        assert_eq!(
            a.position, b.position,
            "the same block came out at different coordinates at {far:?} and {near:?}"
        );
    }
    // ...and every one of those numbers is small, which is the whole
    // property. A padded neighbourhood reaches one block either side
    // of the chunk.
    for vertex in &there.vertices {
        for axis in vertex.position {
            assert!(
                axis.abs() <= 400.0,
                "a vertex still carries a world coordinate: {:?}",
                vertex.position
            );
        }
    }
}

/// "у листвы, когда стоит рядом с неполным, чернеет бок": a face takes
/// its light from the cell it looks into, and the cell of a lip, a slab,
/// a step or a bite -- anything that stops light and does not fill its
/// cell -- was left at nought by the flood under open noon sky. The side
/// of a column of leaves beside the lip of a slope was drawn black from
/// its foot up; the next block of turf up the slope and the water beside
/// a slab were dimmed the same way. Through the real flood
/// (`lighting::holds_light`) and the real mesher, every such face now
/// takes the daylight standing over the partial block.
#[test]
fn a_face_beside_a_partial_block_is_lit_by_the_air_over_its_top() {
    use primitive_shared::dig::{self, Side};
    use primitive_shared::types::{
        faced, Facing, BLOCK_DIRT, BLOCK_GRASS, BLOCK_LEAVES, BLOCK_PLANK_STAIRS, BLOCK_THATCH_ROOF,
        BLOCK_TILE_SLAB,
    };
    let partials = [
        ("a lip a quarter down", dig::lowered(BLOCK_GRASS, 3)),
        ("a lip three quarters down", dig::lowered(BLOCK_GRASS, 1)),
        ("a heap", dig::heaped(BLOCK_DIRT)),
        ("a side bite", dig::next_bite(BLOCK_DIRT, Side::PosZ).expect("dirt bites")),
        ("a slab", BLOCK_TILE_SLAB),
        ("a step", faced(BLOCK_PLANK_STAIRS, Facing::South)),
        ("a roof", faced(BLOCK_THATCH_ROOF, Facing::East)),
    ];
    let pos = ChunkPos::new(0, 0);
    for (what, partial) in partials {
        for (beside, block) in [("leaves", BLOCK_LEAVES), ("a whole block", BLOCK_DIRT), ("water", BLOCK_WATER)] {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    blocks[Chunk::index(x, 0, z)] = BLOCK_DIRT;
                    blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
                }
            }
            // The partial at (4, 2, 4); what looks into it north of it.
            blocks[Chunk::index(4, 2, 4)] = partial;
            blocks[Chunk::index(4, 2, 5)] = block;
            let mut chunks = ChunkManager::new(4);
            chunks.insert(Chunk { pos, blocks });
            let mut light = LightMap::new();
            light.load_chunk(&chunks, pos);
            let mesh = mesh_it(&chunks, &light, pos);
            // Its face toward the partial: facing -Z, in the plane z = 5.
            let face: Vec<_> = mesh
                .vertices
                .iter()
                .filter(|v| {
                    (v.light() >> 10) & 7 == 5
                        && (v.position[2] - 5.0).abs() < 1e-4
                        && (4.0..=5.0).contains(&v.position[0])
                        && (2.0..=3.0).contains(&v.position[1])
                })
                .collect();
            // **Water draws no face into a part block any more**: the block
            // holds the water beside it (`mesh::part_in_water`), and the wall
            // this looked for was the pane of glass standing in its cell.
            if block == BLOCK_WATER {
                assert!(face.is_empty(), "water beside {what} still draws a wall into it");
                continue;
            }
            assert!(!face.is_empty(), "{beside} beside {what} drew no face toward it");
            for v in face {
                assert!(
                    v.light() & 15 >= 12,
                    "{beside} beside {what} is lit at sky {} where it looks into the partial's cell",
                    v.light() & 15
                );
            }
        }
    }
}

#[test]
fn a_lake_at_the_edge_of_the_world_grows_no_walls() {
    const SURFACE: usize = 19;
    let (chunks, light, pos) = lone_water_chunk(SURFACE);
    let mesh = mesh_it(&chunks, &light, pos);

    let water_indices = mesh.indices.len() as u32 - mesh.sprite_end;
    // Only the surface should be drawn: one quad per column, six
    // indices each. Water against water is culled, the bottom is
    // against the world floor, and all four sides face chunks we do
    // not have -- which is the case this test exists for. Before the
    // fix those sides added 4 x 16 x 20 quads of bright blue sheet.
    let expected = (CHUNK_SIZE_X * CHUNK_SIZE_Z * 6) as u32;
    assert_eq!(
        water_indices, expected,
        "expected only the lake surface, got {} quads",
        water_indices / 6
    );
}

#[test]
fn the_walls_appear_once_the_neighbour_actually_arrives_and_is_dry() {
    // The other half of the contract: suppressing the faces must not
    // mean they are gone for good. Give the lake a dry neighbour and
    // the shoreline has to be drawn.
    const SURFACE: usize = 19;
    let (mut chunks, mut light, pos) = lone_water_chunk(SURFACE);
    let before = {
        let mesh = mesh_it(&chunks, &light, pos);
        mesh.indices.len() as u32 - mesh.sprite_end
    };

    let dry = ChunkPos::new(1, 0);
    chunks.insert(Chunk {
        pos: dry,
        blocks: vec![BLOCK_AIR; CHUNK_VOLUME],
    });
    light.load_chunk(&chunks, dry);

    let after = {
        let mesh = mesh_it(&chunks, &light, pos);
        mesh.indices.len() as u32 - mesh.sprite_end
    };
    assert!(
        after > before,
        "the shoreline facing the new chunk was never drawn ({before} then {after})"
    );
}

#[test]
fn opaque_terrain_still_closes_itself_off_at_the_frontier() {
    // Solid blocks keep drawing into the unknown: the face is hidden
    // the moment the neighbour lands, and until then a wall is how
    // the edge of the world should look.
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 5, z)] = primitive_shared::types::BLOCK_STONE;
        }
    }
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);

    let mesh = mesh_it(&chunks, &light, pos);
    // Top and bottom are 256 faces each; the four edges add 16 more
    // apiece, and those are the ones that would vanish if opaque
    // blocks were culled against unknown territory too.
    //
    // **Faces, not quads.** A flat slab is the best case merging
    // has: its top is one rectangle and so is its bottom, so a quad
    // count here would read six and say nothing about culling. What
    // the test means is how much surface exists, which is the area
    // the quads cover. See `MERGE_COPLANAR_FACES`.
    let solid = &mesh.indices[..mesh.solid_index_count as usize];
    let faces: f32 = solid
        .chunks_exact(6)
        .map(|triangles| {
            let base = *triangles.iter().min().expect("six indices") as usize;
            let quad = &mesh.vertices[base..base + 4];
            (0..3)
                .map(|axis| {
                    let values = quad.iter().map(|v| v.position[axis]);
                    let lo = values.clone().fold(f32::MAX, f32::min);
                    (values.fold(f32::MIN, f32::max) - lo).round().max(1.0)
                })
                .product::<f32>()
        })
        .sum();
    assert!(
        faces > (CHUNK_SIZE_X * CHUNK_SIZE_Z * 2) as f32,
        "the slab's edges were culled away: {faces} faces"
    );
}
