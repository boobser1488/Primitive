use super::*;
use primitive_shared::types::{BLOCK_STONE, BLOCK_WATER};

/// Builds a mesh for a chunk whose column at (8, *, 8) is water up to
/// `water_top`, over stone.
fn water_column_mesh(water_top: usize) -> Vec<Vertex> {
    use primitive_shared::types::CHUNK_VOLUME;

    struct World(Chunk);
    impl BlockSource for World {
        fn block_at(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
            if gy < 0 || gy >= CHUNK_SIZE_Y as i32 {
                return Some(BLOCK_AIR);
            }
            if !(0..16).contains(&gx) || !(0..16).contains(&gz) {
                return None;
            }
            Some(self.0.get(gx as usize, gy as usize, gz as usize))
        }
    }

    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for y in 0..10 {
        for z in 0..16 {
            for x in 0..16 {
                blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
            }
        }
    }
    for y in 10..=water_top {
        for z in 0..16 {
            for x in 0..16 {
                blocks[Chunk::index(x, y, z)] = BLOCK_WATER;
            }
        }
    }
    let chunk = Chunk {
        pos: ChunkPos::new(0, 0),
        blocks,
    };
    let world = World(chunk.clone());
    let mut light = LightMap::new();
    light.load_chunk(&world, chunk.pos);

    // A texture manager can't be built without a GPU, so exercise the
    // geometry through `Neighbourhood` + the same helper the mesher
    // uses, rather than the full build.
    let mut cache = Neighbourhood::default();
    cache.fill(chunk.pos, &world, &light);

    // Reproduce the mesher's vertex placement for the water column's
    // top face.
    let mut out = Vec::new();
    let face_defs = faces();
    for (face_index, face) in face_defs.iter().enumerate() {
        if face_index != 0 {
            continue; // top face only
        }
        let id = cache.block(8, water_top as i32, 8);
        let drop = if is_liquid(id) && !is_liquid(cache.block(8, water_top as i32 + 1, 8)) {
            primitive_shared::fluid::SURFACE_DROP
        } else {
            0.0
        };
        for corner in face.corners.iter() {
            out.push(Vertex::new(
                [
                    8.0 + corner[0],
                    water_top as f32 + corner[1] - drop * corner[1],
                    8.0 + corner[2],
                ],
                face_uv(face_index, *corner),
                0,
                0,
            ));
        }
    }
    out
}

#[test]
fn the_water_surface_sits_below_a_full_block() {
    let verts = water_column_mesh(14);
    let top = verts
        .iter()
        .map(|v| v.position[1])
        .fold(f32::MIN, f32::max);
    assert!(
        top < 15.0,
        "water surface should be below the full block height, got {top}"
    );
    assert!(
        top > 14.0,
        "water surface should still be in the top block, got {top}"
    );
}

/// The highest vertex the real mesher emitted, from a real build.
fn highest_vertex(fill: impl Fn(i32, i32, i32) -> BlockId) -> f32 {
    let mesh = super::transparency_tests::mesh_of(&super::transparency_tests::cache_of(fill));
    mesh.vertices
        .iter()
        .map(|v| v.position[1])
        .fold(f32::MIN, f32::max)
}

#[test]
fn a_partly_filled_cell_is_drawn_at_its_own_level() {
    // The whole point of a level: what the mesher draws is what
    // `fluid::surface_height` says, so the collider and the fog --
    // which read the same function -- agree with the picture.
    use primitive_shared::types::with_layers;
    for level in 1..8u8 {
        let block = with_layers(BLOCK_WATER, level);
        let top = highest_vertex(move |_, y, _| match y {
            0..=3 => BLOCK_STONE,
            4 => block,
            _ => BLOCK_AIR,
        });
        let expected = 4.0 + primitive_shared::fluid::surface_height(block);
        assert!(
            (top - expected).abs() < 1e-4,
            "level {level} drew its surface at {top}, not {expected}"
        );
    }
}

#[test]
fn a_partly_filled_cell_under_a_full_one_is_drawn_full() {
    // A half-full cell of *flowing* water under a full one is part
    // of the volume. Drawing it at its own level would open a slot
    // through the middle of a waterfall.
    use primitive_shared::types::with_layers;
    let top = highest_vertex(|_, y, _| match y {
        0..=3 => BLOCK_STONE,
        4 => with_layers(BLOCK_WATER, 3),
        5 => BLOCK_WATER,
        _ => BLOCK_AIR,
    });
    // The surface is the top of the *upper* cell, and the lower one
    // fills its own cell completely -- which is only visible as the
    // absence of a seam, so what this really checks is that the
    // build produced the one surface and nothing above it.
    let expected = 5.0 + primitive_shared::fluid::surface_height(BLOCK_WATER);
    assert!(
        (top - expected).abs() < 1e-4,
        "the surface landed at {top}, not {expected}"
    );
}

#[test]
fn a_waterfall_meets_the_pool_it_lands_in_with_no_hole_around_its_foot() {
    // **"A cube of water hanging in the air."** A player broke the
    // plug on the test world's water plot, stood in the pool it
    // pours into, and photographed a block of water floating over a
    // dark gap with the pool's bed visible underneath it.
    //
    // What made the gap: the cell the fall lands in is submerged, so
    // it used to be drawn to the *top* of its cell -- a twelfth of a
    // block proud of the pool around it. The faces it shared with
    // that pool were culled, because water against water always is;
    // its own top face was culled too, because the falling cell
    // covered it. Nothing was drawn in the band at all, so the
    // surface had a cell-sized hole in it and the column above
    // started a twelfth of a block higher than the water it stood
    // in. Now the *upper* cell hangs down to meet the lower one
    // instead -- see `fluid::underhang`.
    //
    // So a column of water is drawn at exactly three heights: the
    // bed it stands on, and one surface per cell, each a
    // `SURFACE_DROP` below the top of its own cell. A vertex on a
    // whole-numbered cell floor above the bed is the bug coming
    // back.
    let surface = 4.0 + primitive_shared::fluid::surface_height(BLOCK_WATER);
    let levels = [4.0, surface, surface + 1.0, surface + 2.0];
    let mut highest = f32::MIN;
    let mut lowest_above_the_bed = f32::MAX;
    for point in water_vertices(|x, y, z| match y {
        0..=3 => BLOCK_STONE,
        4 => BLOCK_WATER,
        // The fall: two cells of it, over the middle of the pool.
        5 | 6 if x == 8 && z == 8 => BLOCK_WATER,
        _ => BLOCK_AIR,
    }) {
        assert!(
            levels.iter().any(|level| (level - point[1]).abs() < 1e-5),
            "a water vertex at {} is neither the bed nor one of the levels                  a column is drawn at ({levels:?})",
            point[1]
        );
        highest = highest.max(point[1]);
        if point[1] > 4.0 + 1e-5 {
            lowest_above_the_bed = lowest_above_the_bed.min(point[1]);
        }
    }
    assert!(
        (highest - (surface + 2.0)).abs() < 1e-5,
        "the top of the fall is at {highest}, not {}",
        surface + 2.0
    );
    assert!(
        (lowest_above_the_bed - surface).abs() < 1e-5,
        "the fall's lowest edge is at {lowest_above_the_bed}, and the pool it lands              in has its surface at {surface}: that difference is the hole"
    );
}

#[test]
fn water_lying_on_a_pool_a_level_up_meets_its_surface_with_no_wall_and_no_second_surface() {
    // **"Вылил болотную воду в море -- она лежит отдельным слоем поверх,
    // с искажениями."** Water let out onto a full body lies one cell up
    // until it levels out, and each surface used to slope only to the
    // water at its own level: the upper one stood a hand over the lower
    // with a wall round its edge, and the lower ran flat in under it.
    // Here a patch two eighths deep lies on a full pool.
    let film = primitive_shared::fluid::with_depth(2);
    let mesh = super::transparency_tests::mesh_of(&super::transparency_tests::cache_of(|x, y, z| match y {
        0..=3 => BLOCK_STONE,
        4 => BLOCK_WATER,
        5 if (7..=8).contains(&x) && (7..=8).contains(&z) => film,
        _ => BLOCK_AIR,
    }));
    let surface = 4.0 + primitive_shared::fluid::surface_height(BLOCK_WATER);
    let upward = |t: &[[f32; 3]; 3]| {
        let (a, b) = (
            [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]],
            [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]],
        );
        let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        n[1].abs() > 0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt()
    };
    let mut corners: std::collections::HashMap<(i32, i32), Vec<f32>> = std::collections::HashMap::new();
    let mut highest = f32::MIN;
    let triangles: Vec<[[f32; 3]; 3]> = mesh.indices[mesh.sprite_end as usize..]
        .chunks_exact(3)
        .map(|t| [t[0], t[1], t[2]].map(|i| mesh.vertices[i as usize].position))
        .collect();
    for t in triangles {
        if !upward(&t) {
            assert!(
                t.iter().all(|p| p[1] <= surface + 1e-4),
                "a wall of water stands over the pool's surface: {t:?}"
            );
            continue;
        }
        for p in t {
            highest = highest.max(p[1]);
            corners.entry((p[0].round() as i32, p[2].round() as i32)).or_default().push(p[1]);
        }
    }
    assert!(highest > surface + 0.05, "the water lying on the pool was flattened away (top {highest})");
    for ((x, z), heights) in corners {
        let (lo, hi) = heights.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &h| (lo.min(h), hi.max(h)));
        assert!(hi - lo < 1e-4, "two surfaces meet at ({x}, {z}) at {lo} and {hi}");
    }
}

#[test]
fn only_the_top_of_water_is_faded_by_the_column_under_it() {
    // **"A patch of somebody else's transparency, hanging in the
    // middle of a waterfall."** A player photographed a fall three
    // cells wide with a wedge in its upper third, hatched and a
    // different shade, with soft edges.
    //
    // What it was: the depth fade (`WATER_DEPTH_FADE` in
    // shader.wgsl) closes the water over its own bed with the
    // number of cells standing *under* the face. That is the right
    // measure for the top of a lake -- straight down is the way the
    // ray goes -- and the wrong one for a wall, where what the ray
    // crosses is how thick the water is sideways. A fall is one
    // cell thick and stands over a pool, so its sides were handed 4
    // and 5 and drawn at alpha 0.95 and 0.97 instead of 0.72.
    //
    // The wedge itself is the far wall of the column: the blended
    // pass draws with no back-face culling and, inside one chunk,
    // in emission order, so the far wall composites *over* the near
    // one. At 0.72 it blends into it and reads as a sheen; at 0.97
    // it replaces it and reads as a patch. So the number is what
    // has to be right, and this is the property that keeps it so:
    // the fade rides on the surface and on nothing else.
    let cache = super::transparency_tests::cache_of(|x, y, z| match y {
        0..=3 => BLOCK_STONE,
        4..=6 => BLOCK_WATER,
        // Two cells of fall, over the middle of the pool.
        7 | 8 if x == 8 && z == 8 => BLOCK_WATER,
        _ => BLOCK_AIR,
    });
    let mesh = super::transparency_tests::mesh_of(&cache);
    let mut tops = 0;
    let mut sides = 0;
    for index in &mesh.indices[mesh.sprite_end as usize..] {
        let v = &mesh.vertices[*index as usize];
        let face = (v.light() >> 10) & 7;
        let depth = v.water().1;
        if face == 0 {
            // The pool is three cells deep and the fall two more,
            // so every surface in the fixture is 3 or 5 -- and
            // never nought, or the fade would have nothing to do.
            assert!(
                depth == 3 || depth == 5,
                "a water surface carries depth {depth}, not the column under it"
            );
            tops += 1;
        } else {
            assert_eq!(
                depth, 0,
                "a vertical face of water carries depth {depth} -- the fade is                      measuring the column below a wall again"
            );
            sides += 1;
        }
    }
    assert!(tops > 0 && sides > 0, "the fixture drew {tops} tops and {sides} sides");
}

/// **Every water quad around a waterfall, with the depth byte each
/// one carries.** A diagnostic, not a test:
///
/// ```text
/// cargo test -p primitive_client --lib \
///     what_the_mesher_draws_around_a_waterfall -- --ignored --nocapture
/// ```
///
/// The picture a player sends can say "a patch of the wrong
/// transparency" and cannot say which quad it is. This prints the
/// plane, the extent and the tint byte of every blended quad in the
/// fixture, which can.
#[test]
#[ignore = "a diagnostic: prints the water quads around a fall"]
fn what_the_mesher_draws_around_a_waterfall() {
    let cache = super::transparency_tests::cache_of(|x, y, z| match y {
        0..=3 => BLOCK_STONE,
        4..=6 => BLOCK_WATER,
        7 | 8 if x == 8 && z == 8 => BLOCK_WATER,
        _ => BLOCK_AIR,
    });
    let mesh = super::transparency_tests::mesh_of(&cache);
    let mut seen: Vec<String> = Default::default();
    for tri in mesh.indices[mesh.sprite_end as usize..].chunks(3) {
        let v: Vec<&Vertex> = tri.iter().map(|i| &mesh.vertices[*i as usize]).collect();
        let axis_range = |a: usize| {
            let lo = v.iter().map(|p| p.position[a]).fold(f32::MAX, f32::min);
            let hi = v.iter().map(|p| p.position[a]).fold(f32::MIN, f32::max);
            (lo, hi)
        };
        let (x0, x1) = axis_range(0);
        let (y0, y1) = axis_range(1);
        let (z0, z1) = axis_range(2);
        // Only the column and the cells it lands in: the rest of
        // the fixture is a flat lake and says nothing.
        if x1 < 6.0 || x0 > 11.0 || z1 < 6.0 || z0 > 11.0 {
            continue;
        }
        let face = (v[0].light() >> 10) & 7;
        let line = format!(
            "face {face}  x {x0:5.2}..{x1:5.2}  y {y0:5.2}..{y1:5.2}                   z {z0:5.2}..{z1:5.2}  depth {}",
            v[0].tint()
        );
        if seen.last() != Some(&line) {
            seen.push(line);
        }
    }
    for line in &seen {
        println!("{line}");
    }
}

/// Every vertex the mesher put in the blended range, which for these
/// fixtures is exactly the water.
fn water_vertices(fill: impl Fn(i32, i32, i32) -> BlockId) -> Vec<[f32; 3]> {
    let mesh = super::transparency_tests::mesh_of(&super::transparency_tests::cache_of(fill));
    let mut seen = std::collections::BTreeSet::new();
    for index in &mesh.indices[mesh.sprite_end as usize..] {
        let p = mesh.vertices[*index as usize].position;
        seen.insert((p[0].to_bits(), p[1].to_bits(), p[2].to_bits()));
    }
    seen.into_iter()
        .map(|(x, y, z)| {
            [
                f32::from_bits(x),
                f32::from_bits(y),
                f32::from_bits(z),
            ]
        })
        .collect()
}

#[test]
fn water_draws_nothing_against_ice_so_a_frozen_bay_has_no_false_surface_under_it() {
    // Half a pond frozen over (x < 8 at y = 5 is ice), half open. The
    // only water that should draw anything is the open surface: no
    // pane under the ice a twelfth short of it, and no side face at
    // the edge of the lid lying in the plane of the ice's own face.
    use primitive_shared::types::BLOCK_ICE;
    let surface = 5.0 + primitive_shared::fluid::surface_height(BLOCK_WATER);
    let points = water_vertices(|x, y, _| match y {
        0..=3 => BLOCK_STONE,
        4 => BLOCK_WATER,
        5 if x < 8 => BLOCK_ICE,
        5 => BLOCK_WATER,
        _ => BLOCK_AIR,
    });
    assert!(!points.is_empty(), "the open half drew no surface at all");
    for point in points {
        assert!(
            (point[1] - surface).abs() < 1e-5,
            "a water vertex at {point:?} is not on the open surface ({surface}):                  water drew a face under or against the ice"
        );
    }
}

/// **A bush standing in a pond holds the pond, and one standing out of
/// it holds nothing** -- "сделай затопление листвы".
///
/// The same cell of leaves twice, with the water at two heights round
/// it. Sunk, the cell owes its own share of the surface, and without it
/// there is a square hole in the pond with a bush in it. Dry -- the same
/// leaves one cell above the water -- it owes nothing, or every hedge on
/// a bank would be drawn wearing a pane of water.
///
/// The crown itself is drawn either way, which is the other half of the
/// bargain (`crown_in_water`): the cell draws both, not one instead of
/// the other.
#[test]
fn a_bush_sunk_in_a_pond_draws_the_water_over_it_and_one_on_the_bank_does_not() {
    use primitive_shared::types::BLOCK_LEAVES;
    const AT: (i32, i32, i32) = (8, 5, 8);
    let pond = |brim: i32| {
        move |x: i32, y: i32, z: i32| match y {
            _ if (x, y, z) == AT => BLOCK_LEAVES,
            0..=3 => BLOCK_STONE,
            _ if y <= brim => BLOCK_WATER,
            _ => BLOCK_AIR,
        }
    };
    // Over the leaf cell's own footprint, above its floor: the surface
    // it owes, and nothing else reaches there.
    let over_the_bush = |points: Vec<[f32; 3]>| {
        points
            .into_iter()
            .filter(|p| {
                p[1] > AT.1 as f32 + 0.5
                    && (p[0] - AT.0 as f32).abs() < 1.01
                    && (p[2] - AT.2 as f32).abs() < 1.01
            })
            .count()
    };
    assert!(
        over_the_bush(water_vertices(pond(AT.1))) > 0,
        "a bush sunk in a pond is a dry hole in the surface"
    );
    assert_eq!(
        over_the_bush(water_vertices(pond(AT.1 - 1))),
        0,
        "a bush standing over the water drew water in its own cell"
    );
    for brim in [AT.1, AT.1 - 1] {
        let mesh = super::transparency_tests::mesh_of(&super::transparency_tests::cache_of(pond(brim)));
        let leaves = mesh.solid_index_count as usize..mesh.leaf_end as usize;
        assert!(!mesh.indices[leaves].is_empty(), "the bush itself went missing with the brim at {brim}");
    }
}

#[test]
fn a_level_lake_is_one_flat_plane() {
    // The averaging must not put a ripple into water that is level
    // everywhere: every corner sees the same four cells, so every
    // corner gets the same number.
    let surface = 4.0 + primitive_shared::fluid::surface_height(BLOCK_WATER);
    for point in water_vertices(|_, y, _| match y {
        0..=3 => BLOCK_STONE,
        4 => BLOCK_WATER,
        _ => BLOCK_AIR,
    }) {
        assert!(
            point[1] == 4.0 || (point[1] - surface).abs() < 1e-5,
            "a vertex at {} is neither on the bed nor on the surface",
            point[1]
        );
    }
}

#[test]
fn every_cell_of_water_is_drawn_dead_level() {
    // **No slope, anywhere.** A cell of water is a flat lid at its
    // own depth, and two cells that hold the same amount are at the
    // same height whatever is around them -- including at a shore,
    // where half the neighbours are land.
    //
    // The surface *was* interpolated across the corners, to turn the
    // step between two depths into a ramp. It also tilted every cell
    // that had a different neighbour, which is most of them at a
    // shoreline, and a lake with a tilt in it reads as a bug however
    // gentle the tilt is.
    let surface = 4.0 + primitive_shared::fluid::surface_height(BLOCK_WATER);

    // A pool with a ragged edge, so most cells have a land
    // neighbour on at least one side.
    for point in water_vertices(|x, y, z| match y {
        0..=3 => BLOCK_STONE,
        4 => {
            if (x * 5 + z * 3) % 7 < 4 {
                BLOCK_WATER
            } else {
                BLOCK_STONE
            }
        }
        _ => BLOCK_AIR,
    }) {
        assert!(
            point[1] == 4.0 || (point[1] - surface).abs() < 1e-5,
            "a water vertex at {} is neither on the bed nor on the surface",
            point[1]
        );
    }
}

#[test]
fn a_solid_block_is_not_lowered() {
    // The drop must apply to liquids only -- shaving stone would put
    // a visible step under the player's feet everywhere.
    let mut cache = Neighbourhood::default();
    for cell in cache.blocks.iter_mut() {
        *cell = BLOCK_STONE;
    }
    let drop = if is_liquid(cache.block(0, 5, 0)) { primitive_shared::fluid::SURFACE_DROP } else { 0.0 };
    assert_eq!(drop, 0.0);
}

#[test]
fn submerged_water_keeps_full_height() {
    // Water with water above it must not be shortened, or a deep
    // lake would show a seam at every layer.
    let mut cache = Neighbourhood::default();
    for cell in cache.blocks.iter_mut() {
        *cell = BLOCK_WATER;
    }
    let id = cache.block(8, 5, 8);
    let drop = if is_liquid(id) && !is_liquid(cache.block(8, 6, 8)) {
        primitive_shared::fluid::SURFACE_DROP
    } else {
        0.0
    };
    assert_eq!(drop, 0.0, "only the topmost liquid layer is lowered");
}

/// **Every block there is, laid in a pond beside a snag, leaves the lid of
/// every open cell of the pond whole** -- "ставлю блок в болоте рядом с
/// мёртвым деревом, вода над блоком становится прозрачной".
///
/// A pond three deep with a snag standing in it as the generator stands one
/// (drowned pieces under the surface, dry over it), and each kind in turn on
/// the bed, in the middle of the column, in the surface cell and over the
/// surface, beside the snag's foot -- with and without the snag. Every cell
/// of water that is still a surface must be covered by its lid, corner to
/// corner. This is the face-culling question asked of the whole block table
/// at once: no neighbour, see-through or partial, may take the top off water
/// that has air over it.
///
/// Over the surface, three answers are right and are left out: a liquid
/// (kelp, a drowned piece, water itself) raises the pond to that cell; ice
/// is a lid (`fluid::is_lid`); a coating (ash, a cover of snow) *is* the top
/// of what it lies on (`types::hides_the_floor`).
///
/// Written for the report and passing the day it was written: the hole the
/// player saw is not in the mesh. What a block a cell under the surface does
/// change is the depth the lid over it carries (`liquid_depth_below`), and so
/// how clear it is drawn -- see the scenario of the same report.
#[test]
fn every_block_laid_beside_a_snag_leaves_the_lid_of_the_pond_whole() {
    use primitive_shared::types::{branch, drowned, hides_the_floor, is_liquid, KIND_MASK};
    let snag_wet = drowned(branch(10));
    let snag_dry = branch(10);
    let mut holes = Vec::new();
    for id in 1..=KIND_MASK {
        if !primitive_shared::blocks::is_defined(id) || primitive_shared::types::is_air(id) {
            continue;
        }
        for at_y in [3, 4, 5, 6] {
            if at_y == 6 && (is_liquid(id) || primitive_shared::fluid::is_lid(id) || hides_the_floor(id)) {
                continue;
            }
            for snag in [false, true] {
                let fill = |x: i32, y: i32, z: i32| match (x, y, z) {
                    (9, _, 8) if y == at_y => id,
                    (10, 3..=5, 8) if snag => snag_wet,
                    (10, 6..=8, 8) if snag => snag_dry,
                    _ if y <= 2 => BLOCK_STONE,
                    _ if y <= 5 => BLOCK_WATER,
                    _ => BLOCK_AIR,
                };
                let mesh = super::transparency_tests::mesh_of(&super::transparency_tests::cache_of(fill));
                for (cx, cz) in [(8, 8), (9, 8), (10, 8), (9, 7), (9, 9), (8, 7), (8, 9)] {
                    let surface_cell = primitive_shared::types::is_liquid(fill(cx, 5, cz)) && !primitive_shared::types::is_liquid(fill(cx, 6, cz));
                    if !surface_cell {
                        continue;
                    }
                    let inside = |p: [f32; 3]| {
                        (cx as f32 - 0.001..=cx as f32 + 1.001).contains(&p[0])
                            && (cz as f32 - 0.001..=cz as f32 + 1.001).contains(&p[2])
                            && p[1] > 5.3
                            && p[1] < 6.01
                    };
                    let mut area = 0.0;
                    for tri in mesh.indices[mesh.sprite_end as usize..].chunks_exact(3) {
                        let p = [0, 1, 2].map(|k| mesh.vertices[tri[k] as usize].position);
                        if !p.iter().all(|&q| inside(q)) {
                            continue;
                        }
                        let p = p.map(glam::Vec3::from);
                        area += (p[1] - p[0]).cross(p[2] - p[0]).y.abs() * 0.5;
                    }
                    if area < 0.999 {
                        holes.push(format!("{} at y {at_y} snag {snag}: cell ({cx},{cz}) surface area {area:.3}", primitive_shared::types::block_name(id)));
                    }
                }
            }
        }
    }
    assert!(holes.is_empty(), "{} holes:\n{}", holes.len(), holes.join("\n"));
}
