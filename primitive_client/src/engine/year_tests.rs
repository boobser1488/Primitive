use super::*;
use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
use crate::engine::texture::FaceLayers;
use crate::logic::chunk_manager::ChunkManager;
use primitive_shared::lighting::LightMap;
use primitive_shared::types::{
    Chunk, ChunkPos, BLOCK_BIRCH_LEAVES, BLOCK_DIRT, BLOCK_FIR_NEEDLES, BLOCK_GRASS, BLOCK_LEAVES, BLOCK_LOG,
    BLOCK_MAPLE_LEAVES, BLOCK_PINE_NEEDLES, BLOCK_STONE, CHUNK_VOLUME,
};

const MIDSUMMER: f32 = 15.0;
const MIDWINTER: f32 = 35.0;

/// A temperate column: a meadow whose January is well under the snow line's
/// margin, at the temperate swing.
fn temperate(phase: f32, crown: Option<BlockId>) -> ColumnFacts {
    let cold = primitive_shared::weather::SNOW_TEMPERATURE + 0.05;
    ColumnFacts { surface_temperature: cold, top_temperature: cold, swing: 1.0, phase, patch: 0.5, crown }
}

#[test]
fn a_deciduous_tree_is_bare_in_midwinter_and_full_in_midsummer() {
    for phase in [0.0, 0.3, 0.7, 0.999] {
        assert_eq!(crown_turn(MIDWINTER, phase), Some(Turn::Bare), "a tree of phase {phase} in leaf in January");
        assert_eq!(crown_turn(MIDSUMMER, phase), None, "a tree of phase {phase} not in full leaf in July");
        let winter = pick(YearKey::of_day(MIDWINTER), &temperate(phase, Some(BLOCK_LEAVES)));
        let summer = pick(YearKey::of_day(MIDSUMMER), &temperate(phase, Some(BLOCK_LEAVES)));
        assert_eq!(winter.crown, Some(Turn::Bare));
        assert_eq!(summer.crown, None);
    }
}

#[test]
fn every_tree_goes_round_the_whole_year_in_order() {
    // Bare, bud, young, full, turned, thin, bare -- every tree through every
    // step, none back a step, whatever its phase.
    for step in 0..20 {
        let phase = step as f32 / 20.0;
        let mut runs: Vec<Option<Turn>> = Vec::new();
        for tenth in 0..400 {
            let turn = crown_turn(tenth as f32 / 10.0, phase);
            if runs.last() != Some(&turn) {
                runs.push(turn);
            }
        }
        assert_eq!(
            runs,
            vec![Some(Turn::Bare), Some(Turn::Bud), Some(Turn::Young), None, Some(Turn::Autumn), Some(Turn::Thin), Some(Turn::Bare)],
            "a tree of phase {phase}"
        );
    }
}

#[test]
fn neighbouring_trees_drop_their_leaves_on_different_days() {
    // Ten trees a few blocks apart along a wood's edge: the day each one is
    // first bare.
    let bare_day = |trunk: (i32, i32)| {
        let phase = column_phase(trunk.0, trunk.1, &[trunk]);
        (200..300).map(|tenth| tenth as f32 / 10.0).find(|&day| crown_turn(day, phase) == Some(Turn::Bare)).unwrap()
    };
    let days: Vec<f32> = (0..10).map(|i| bare_day((i * 5, 3 * (i % 3)))).collect();
    let distinct: std::collections::BTreeSet<i32> = days.iter().map(|d| (d * 2.0) as i32).collect();
    assert!(distinct.len() >= 4, "ten neighbouring trees go bare on only {} half-days: {days:?}", distinct.len());
    let spread = days.iter().cloned().fold(f32::MIN, f32::max) - days.iter().cloned().fold(f32::MAX, f32::min);
    assert!(spread >= 1.5, "a wood went bare within {spread} days -- all at once");
}

#[test]
fn a_crown_is_one_tree_whichever_chunk_asks() {
    // Two trunks, and the leaves between them: each column belongs to its
    // nearest trunk, and the answer does not depend on the order the trunk
    // list was gathered in -- the chunks either side of a seam gather theirs
    // differently.
    let trunks = [(0, 0), (9, 0)];
    let reversed = [(9, 0), (0, 0)];
    for x in -3..=12 {
        assert_eq!(column_phase(x, 1, &trunks), column_phase(x, 1, &reversed), "column {x} split by the list's order");
    }
    assert_eq!(column_phase(2, 1, &trunks), tree_phase(0, 0));
    assert_eq!(column_phase(7, -2, &trunks), tree_phase(9, 0));
    // A whole crown -- five across round its trunk -- is one phase.
    let crown: std::collections::BTreeSet<u32> =
        (-2..=2).flat_map(|dx| (-2..=2).map(move |dz| (dx, dz))).map(|(dx, dz)| column_phase(dx, dz, &trunks).to_bits()).collect();
    assert_eq!(crown.len(), 1, "one crown wore {} phases", crown.len());
}

#[test]
fn the_meadow_is_straw_in_autumn_brown_in_winter_and_green_in_summer_and_late_spring() {
    for patch in [0.0, 0.5, 1.0] {
        assert_eq!(ground_turn(MIDSUMMER, patch), None);
        assert_eq!(ground_turn(26.0, patch), Some(Turn::Autumn));
        assert_eq!(ground_turn(MIDWINTER, patch), Some(Turn::Winter));
        assert_eq!(ground_turn(5.0, patch), None, "spring is summer's picture");
    }
    // ...and goes over in patches, not at a stroke.
    let day = 21.0;
    assert_ne!(ground_turn(day, 0.1), ground_turn(day, 0.9), "the whole meadow turned on one day");
}

#[test]
fn a_fir_is_snowed_on_in_winter_and_never_in_summer_however_cold_its_top() {
    // A top far under the snow line: the north's taiga, which the line stands
    // over all summer.
    let frozen = primitive_shared::weather::SNOW_TEMPERATURE - 0.3;
    let north = ColumnFacts { surface_temperature: frozen, top_temperature: frozen, ..temperate(0.5, None) };
    assert!(pick(YearKey::of_day(MIDWINTER), &north).snow, "a fir under the snow line is green in January");
    for day in [5.0, 15.0, 25.0] {
        assert!(!pick(YearKey::of_day(day), &north).snow, "a fir is white on day {day}");
    }
}

#[test]
fn a_place_with_no_winter_keeps_its_summer_all_year() {
    let tropics = ColumnFacts { swing: 0.2, ..temperate(0.5, Some(BLOCK_LEAVES)) };
    let warm_coast = ColumnFacts { surface_temperature: 0.95, top_temperature: 0.95, ..temperate(0.5, Some(BLOCK_LEAVES)) };
    for facts in [tropics, warm_coast] {
        for day in [5.0, 15.0, 25.0, 35.0] {
            let p = pick(YearKey::of_day(day), &facts);
            assert_eq!((p.crown, p.ground, p.litter), (None, None, None), "day {day} turned a country with no winter");
        }
    }
}

#[test]
fn leaves_lie_under_a_turned_crown_in_autumn_and_nowhere_else() {
    let late_autumn = YearKey::of_day(28.0);
    assert_eq!(pick(late_autumn, &temperate(0.1, Some(BLOCK_BIRCH_LEAVES))).litter, Some(Turn::LitterBirch));
    assert_eq!(pick(late_autumn, &temperate(0.1, Some(BLOCK_MAPLE_LEAVES))).litter, Some(Turn::LitterMaple));
    assert_eq!(pick(late_autumn, &temperate(0.1, None)).litter, None, "litter on an open meadow");
    assert_eq!(pick(late_autumn, &temperate(0.1, Some(BLOCK_FIR_NEEDLES))).litter, None, "a fir dropped leaves");
    assert_eq!(pick(YearKey::of_day(MIDSUMMER), &temperate(0.1, Some(BLOCK_LEAVES))).litter, None);
    assert_eq!(pick(YearKey::of_day(MIDWINTER), &temperate(0.1, Some(BLOCK_LEAVES))).litter, None);
    // Only a crown that has turned: on the first day of autumn the late
    // trees are still green and drop nothing.
    let early = YearKey::of_day(20.0);
    assert_eq!(pick(early, &temperate(0.95, Some(BLOCK_LEAVES))).litter, None);
}

#[test]
fn the_world_is_remeshed_for_the_year_only_on_the_days_a_picture_can_change() {
    let mut keys: Vec<YearKey> = (0..4000).map(|i| YearKey::of_day(i as f32 / 100.0)).collect();
    keys.dedup();
    assert!(keys.len() <= 22, "{} keys a year: that many remeshes of the whole world", keys.len());
    // Summer and winter are one key each: nothing turns in them.
    assert_eq!(YearKey::of_day(10.2), YearKey::of_day(19.9));
    assert_eq!(YearKey::of_day(30.1), YearKey::of_day(39.9));
    // ...and through them the key draws what every hour of them would.
    for day in (10..20).chain(30..40) {
        let key = YearKey::of_day(day as f32 + 0.3);
        for phase in [0.0, 0.25, 0.5, 0.75, 0.99] {
            assert_eq!(crown_turn(key.day(), phase), crown_turn(day as f32 + 0.9, phase), "day {day}");
            assert_eq!(ground_turn(key.day(), phase), ground_turn(day as f32 + 0.9, phase), "day {day}");
        }
    }
}

#[test]
fn a_season_picture_path_names_its_summer_picture_and_its_turn() {
    for turn in Turn::ALL {
        let path = turn.path_of("plants/leaves.png");
        assert_eq!(Turn::parse(&path), Some(("plants/leaves.png".to_string(), turn)), "{path}");
    }
    assert_eq!(Turn::parse("plants/leaves.png"), None);
    assert_eq!(Turn::parse("seasons/plants/leaves.sideways.png"), None);
}

#[test]
fn every_season_picture_exists_and_fits_the_atlas() {
    use crate::engine::texture::EXTRA_TEXTURES;
    let config: toml::Value = toml::from_str(crate::embedded::BLOCKS_TOML).expect("blocks.toml parses");
    let named: std::collections::HashSet<String> = config["textures"]
        .as_table()
        .unwrap()
        .values()
        .flat_map(|spec| match spec {
            toml::Value::String(file) => vec![file.clone()],
            toml::Value::Table(faces) => faces.values().filter_map(|v| v.as_str().map(str::to_string)).collect(),
            _ => Vec::new(),
        })
        .chain(EXTRA_TEXTURES.iter().map(|s| s.to_string()))
        .collect();
    let mut turns: std::collections::HashMap<String, Vec<Turn>> = std::collections::HashMap::new();
    for &(path, bytes) in crate::embedded::TEXTURES {
        if !path.starts_with("seasons/") {
            continue;
        }
        let (picture, turn) = Turn::parse(path).unwrap_or_else(|| panic!("{path} is in seasons/ and names no turn"));
        assert!(named.contains(&picture), "{path} is a turn of {picture}, which nothing wears");
        let image = image::load_from_memory(bytes).expect("a season picture decodes").to_rgba8();
        assert_eq!(image.dimensions(), (16, 16), "{path} is not a sixteen-texel picture");
        turns.entry(picture).or_default().push(turn);
    }
    // Every broadleaf crown goes round the whole year...
    for crown in ["plants/leaves.png", "plants/birch_leaves.png", "plants/maple_leaves.png", "plants/willow_leaves.png", "plants/apple_leaves.png", "plants/bush_leaves.png"] {
        let has = turns.get(crown).cloned().unwrap_or_default();
        for turn in [Turn::Autumn, Turn::Thin, Turn::Bare, Turn::Bud, Turn::Young] {
            assert!(has.contains(&turn), "{crown} has no {turn:?} picture");
        }
    }
    // ...every conifer keeps its needles and only takes snow...
    for conifer in ["plants/fir_needles.png", "plants/pine_needles.png"] {
        assert_eq!(turns.get(conifer).cloned().unwrap_or_default(), vec![Turn::Snow], "{conifer}");
    }
    // ...and the meadow and its litter are there.
    let grass = turns.get("terrain/grass_top.png").cloned().unwrap_or_default();
    for turn in [Turn::Autumn, Turn::Winter, Turn::LitterOak, Turn::LitterBirch, Turn::LitterMaple, Turn::LitterWillow] {
        assert!(grass.contains(&turn), "the meadow has no {turn:?} picture");
    }
}

/// Stone to y = 9, turf at 10, nine chunks; an oak at (8, 8) with its crown
/// at 14..16, and a fir at (24, 8) with a needle at its top -- meshed in the
/// downs' temperate country (`mesh_tests::mesh_of_the_downs`) on `day`.
fn mesh_a_wood(day: Option<f32>, textures: &FaceLayers) -> (Neighbourhood, MeshBuffers, ChunkPos) {
    mesh_a_wood_with(day, textures, &[], false)
}

/// `mesh_a_wood` with blocks set or cleared in the middle chunk, `(x, y, z,
/// id)`, and its crowns built as solid shells when `solid` says so.
fn mesh_a_wood_with(
    day: Option<f32>,
    textures: &FaceLayers,
    extra: &[(usize, usize, usize, BlockId)],
    solid: bool,
) -> (Neighbourhood, MeshBuffers, ChunkPos) {
    use primitive_shared::worldgen::{Preset, WorldGen, Zone};
    let world = WorldGen::with_zone(1337, Preset::Normal, Zone::Temperate);
    let centre = ChunkPos::from_global(-29_946, -29_986).0;
    let (ox, oz) = (centre.x * 16, centre.z * 16);
    let mut chunks = ChunkManager::new(64);
    for dz in -1..=1 {
        for dx in -1..=1 {
            let pos = ChunkPos::new(centre.x + dx, centre.z + dz);
            let mut blocks = vec![primitive_shared::types::BLOCK_AIR; CHUNK_VOLUME];
            for lz in 0..16 {
                for lx in 0..16 {
                    for y in 0..9 {
                        blocks[Chunk::index(lx, y, lz)] = BLOCK_STONE;
                    }
                    blocks[Chunk::index(lx, 9, lz)] = BLOCK_DIRT;
                    blocks[Chunk::index(lx, 10, lz)] = BLOCK_GRASS;
                }
            }
            if (dx, dz) == (0, 0) {
                for y in 11..14 {
                    blocks[Chunk::index(8, y, 8)] = BLOCK_LOG;
                }
                for lx in 6..11 {
                    for lz in 6..11 {
                        for y in 14..17 {
                            blocks[Chunk::index(lx, y, lz)] = BLOCK_LEAVES;
                        }
                    }
                }
                blocks[Chunk::index(2, 11, 2)] = BLOCK_FIR_NEEDLES;
                for &(x, y, z, id) in extra {
                    blocks[Chunk::index(x, y, z)] = id;
                }
            }
            chunks.insert(Chunk { pos, blocks });
        }
    }
    let _ = (ox, oz);
    let mut light = LightMap::new();
    for dz in -1..=1 {
        for dx in -1..=1 {
            light.load_chunk(&chunks, ChunkPos::new(centre.x + dx, centre.z + dz));
        }
    }
    let mut cache = Neighbourhood::default();
    cache.fill(centre, &chunks, &light);
    cache.draw_leaves_solid(solid);
    if let Some(day) = day {
        cache.in_year(YearKey::of_day(day), &chunks.trunks_near(centre));
    }
    let mut mesh = MeshBuffers::default();
    build_mesh(centre, &cache, textures, &world, &mut mesh);
    (cache, mesh, centre)
}

/// `by_kind_for_test` (a face's layer is its kind plus one), with the turns
/// numbered from 1900 so a test can tell them apart.
fn wood_layers() -> FaceLayers {
    let base = FaceLayers::by_kind_for_test();
    let leaves = base.layer_for_face(BLOCK_LEAVES, 0);
    let grass = base.layer_for_face(BLOCK_GRASS, 0);
    let fir = base.layer_for_face(BLOCK_FIR_NEEDLES, 0);
    base.with_year_for_test(&[
        (leaves, Turn::Autumn, 1900),
        (leaves, Turn::Thin, 1901),
        (leaves, Turn::Bare, 1902),
        (leaves, Turn::Bud, 1903),
        (leaves, Turn::Young, 1904),
        (grass, Turn::Autumn, 1910),
        (grass, Turn::Winter, 1911),
        (grass, Turn::LitterOak, 1912),
        (fir, Turn::Snow, 1920),
    ])
}

/// `wood_layers` with the crown's planes (1905..1907) and the turf's snowed
/// side (1914): what `tools/textures/draw_seasons.py` gives the real atlas.
fn wood_layers_with_planes() -> FaceLayers {
    let base = FaceLayers::by_kind_for_test();
    let leaves = base.layer_for_face(BLOCK_LEAVES, 0);
    let grass = base.layer_for_face(BLOCK_GRASS, 0);
    let fir = base.layer_for_face(BLOCK_FIR_NEEDLES, 0);
    base.with_year_for_test(&[
        (leaves, Turn::Autumn, 1900),
        (leaves, Turn::Thin, 1901),
        (leaves, Turn::Bare, 1902),
        (leaves, Turn::Bud, 1903),
        (leaves, Turn::Young, 1904),
        (leaves, Turn::TwigsBare, 1905),
        (leaves, Turn::TwigsThin, 1906),
        (leaves, Turn::TwigsBud, 1907),
        (grass, Turn::Autumn, 1910),
        (grass, Turn::Winter, 1911),
        (grass, Turn::LitterOak, 1912),
        (grass, Turn::Snowed, 1914),
        (fir, Turn::Snow, 1920),
    ])
}

/// The quads of a mesh, as their four vertices, with the index of the first.
fn quads(mesh: &MeshBuffers) -> impl Iterator<Item = (u32, &[crate::engine::mesh::Vertex])> {
    mesh.vertices.chunks_exact(4).enumerate().map(|(i, quad)| (i as u32 * 4, quad))
}

fn layers_in(mesh: &MeshBuffers) -> std::collections::BTreeSet<u32> {

    mesh.vertices.iter().map(|v| v.tex_layer()).collect()
}

#[test]
fn the_mesher_draws_an_oak_bare_and_its_meadow_brown_in_winter_and_neither_in_summer() {
    let textures = wood_layers();
    let leaves = textures.layer_for_face(BLOCK_LEAVES, 0);
    let grass = textures.layer_for_face(BLOCK_GRASS, 0);
    // Precondition: the downs have a winter, or nothing here would turn.
    let world = primitive_shared::worldgen::WorldGen::with_zone(1337, primitive_shared::worldgen::Preset::Normal, primitive_shared::worldgen::Zone::Temperate);
    let (t, _) = world.climate_column(-29_946, -29_986);
    assert!(has_winter(primitive_shared::worldgen::cooled_by_altitude(t, 11, world.lapse_stretch()), 1.0), "the downs have no winter");

    let (_, summer, _) = mesh_a_wood(Some(MIDSUMMER), &textures);
    let summer = layers_in(&summer);
    assert!(summer.contains(&leaves) && summer.contains(&grass), "summer's oak or meadow is missing");
    assert!(summer.iter().all(|&l| l < 1900), "summer drew a turned picture: {summer:?}");

    let (_, winter, _) = mesh_a_wood(Some(MIDWINTER), &textures);
    let winter = layers_in(&winter);
    assert!(winter.contains(&1902), "the oak is not bare in January");
    assert!(!winter.contains(&leaves), "an oak kept a leaf through January");
    assert!(winter.contains(&1911) && !winter.contains(&grass), "the meadow is green in January");

    // ...and a snapshot nobody told the year draws summer, as every tool did.
    let (_, untold, _) = mesh_a_wood(None, &textures);
    assert_eq!(layers_in(&untold), summer);
}

#[test]
fn a_conifer_keeps_its_needles_and_takes_snow_only_on_an_open_top() {
    let textures = wood_layers();
    let fir = textures.layer_for_face(BLOCK_FIR_NEEDLES, 0);
    let (_, winter, _) = mesh_a_wood(Some(MIDWINTER), &textures);
    let winter_layers = layers_in(&winter);
    assert!(winter_layers.contains(&fir), "the fir lost its needles in winter");
    for quad in winter.vertices.chunks_exact(4) {
        let face = (quad[0].light() >> 10) & 7;
        if quad[0].tex_layer() == 1920 {
            assert_eq!(face, 0, "snow lay on a fir's side");
        }
    }
    // Whether it is snowed on is the snow line's business; where it is, the
    // top is white and the sides are not. Pine has no needle here and its
    // turns are its own.
    let _ = BLOCK_PINE_NEEDLES;
}

#[test]
fn no_season_changes_a_block_in_the_chunk_data() {
    let textures = wood_layers();
    let (summer_cache, _, centre) = mesh_a_wood(Some(MIDSUMMER), &textures);
    let (winter_cache, winter, _) = mesh_a_wood(Some(MIDWINTER), &textures);
    let _ = centre;
    for x in 0..16 {
        for z in 0..16 {
            for y in 0..24 {
                assert_eq!(summer_cache.block_for_test(x, y, z), winter_cache.block_for_test(x, y, z), "({x}, {y}, {z}) changed with the year");
            }
        }
    }
    // A bare oak is still leaves: a player breaks it and is handed leaves the
    // same in January.
    assert_eq!(primitive_shared::types::block_kind(winter_cache.block_for_test(8, 15, 8)), BLOCK_LEAVES);
    assert!(layers_in(&winter).contains(&1902));
}

/// Where to photograph the year: a broadleaf wood's edge on a meadow in the
/// temperate world of seed 1337, and a fir wood's edge in the north one.
/// Prints candidates; run by hand (`--ignored --nocapture`).
#[test]
#[ignore]
fn where_a_wood_meets_a_meadow() {
    use primitive_shared::types::{block_kind, is_canopy};
    use primitive_shared::worldgen::{PlanetSize, Preset, Scale, WorldGen, Zone};
    for zone in [Zone::Temperate, Zone::North] {
        let world = WorldGen::with_planet_landed(1337, Preset::Normal, zone, Scale::Landforms, PlanetSize::default(), None);
        let (sx, sz) = world.spawn_column();
        println!("{zone:?}: spawn {sx} {sz}");
        let mut found = 0;
        'scan: for ring in 0..40 {
            for i in -ring..=ring {
                for (cx, cz) in [(i, -ring), (i, ring), (-ring, i), (ring, i)] {
                    let pos = ChunkPos::new(sx.div_euclid(16) + cx, sz.div_euclid(16) + cz);
                    let chunk = world.generate_chunk(pos);
                    let (mut broad, mut conifer, mut open) = (0, 0, 0);
                    for lz in 0..16 {
                        for lx in 0..16 {
                            let top = (0..primitive_shared::types::CHUNK_SIZE_Y)
                                .rev()
                                .map(|y| chunk.blocks[Chunk::index(lx, y, lz)])
                                .find(|&b| b != primitive_shared::types::BLOCK_AIR)
                                .unwrap_or(0);
                            if deciduous(top) {
                                broad += 1
                            } else if is_canopy(top) {
                                conifer += 1
                            } else if block_kind(top) == BLOCK_GRASS {
                                open += 1
                            }
                        }
                    }
                    let want = if zone == Zone::Temperate { broad } else { conifer };
                    if want > 60 && open > 60 {
                        println!(
                            "  chunk {} {} (block {} {}): crowns {want} open {open} height {}",
                            pos.x,
                            pos.z,
                            pos.x * 16 + 8,
                            pos.z * 16 + 8,
                            world.height_at(pos.x * 16 + 8, pos.z * 16 + 8)
                        );
                        found += 1;
                        if found >= 6 {
                            break 'scan;
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_crown_is_planes_only_in_its_bare_thinning_and_budding_months() {
    assert_eq!(planes_of(Turn::Bare), Some(Turn::TwigsBare));
    assert_eq!(planes_of(Turn::Thin), Some(Turn::TwigsThin));
    assert_eq!(planes_of(Turn::Bud), Some(Turn::TwigsBud));
    // In leaf -- turned, young, or the ground's turns -- it is a cube.
    for turn in [Turn::Autumn, Turn::Young, Turn::Winter, Turn::Snow, Turn::LitterOak] {
        assert_eq!(planes_of(turn), None, "{turn:?} made planes");
    }
    // ...and every tree spends the winter as planes and the summer as a cube.
    for phase in [0.0, 0.5, 0.999] {
        assert!(crown_turn(MIDWINTER, phase).and_then(planes_of).is_some(), "phase {phase} a cube in January");
        assert!(crown_turn(MIDSUMMER, phase).and_then(planes_of).is_none(), "phase {phase} planes in July");
    }
}

#[test]
fn a_bare_crown_in_midwinter_has_no_cube_faces() {
    let textures = wood_layers_with_planes();
    let leaves = textures.layer_for_face(BLOCK_LEAVES, 0);
    let (_, winter, _) = mesh_a_wood(Some(MIDWINTER), &textures);
    let layers = layers_in(&winter);
    assert!(!layers.contains(&leaves) && !layers.contains(&1902), "a cube of the crown was drawn in January: {layers:?}");
    // Two planes a cell, 5 x 5 x 3 cells of crown, and every one of them on
    // a diagonal of its cell -- no face of it square to an axis.
    let planes: Vec<(u32, &[crate::engine::mesh::Vertex])> = quads(&winter).filter(|(_, q)| q[0].tex_layer() == 1905).collect();
    assert_eq!(planes.len(), 2 * 75, "the bare crown drew {} planes for 75 cells", planes.len());
    for (_, quad) in &planes {
        let spread = |axis: usize| {
            let (lo, hi) = quad.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v.position[axis]), hi.max(v.position[axis])));
            hi - lo
        };
        assert!(
            (spread(0) - 1.0).abs() < 1e-4 && (spread(2) - 1.0).abs() < 1e-4 && (spread(1) - 1.0).abs() < 1e-4,
            "a crown's plane is not a diagonal of its cell: {:?}",
            quad.iter().map(|v| v.position).collect::<Vec<_>>()
        );
    }
    // ...and all of them at the end of the leaf range, where a solid chunk
    // still sends them to the cut-out pass.
    let twig_range: std::collections::BTreeSet<u32> =
        winter.indices[winter.twig_from as usize..winter.leaf_end as usize].iter().copied().collect();
    for (first, _) in &planes {
        assert!(twig_range.contains(first), "a plane of the crown is outside the twig range");
    }
    let before: std::collections::BTreeSet<u32> = winter.indices[..winter.twig_from as usize].iter().copied().collect();
    assert!(planes.iter().all(|(first, _)| !before.contains(first)), "a plane was drawn among the cubes");
}

#[test]
fn a_summer_crown_is_the_cube_it_was_with_the_planes_in_the_atlas() {
    let (_, with, _) = mesh_a_wood(Some(MIDSUMMER), &wood_layers_with_planes());
    let (_, without, _) = mesh_a_wood(Some(MIDSUMMER), &wood_layers());
    assert_eq!(with.vertices.len(), without.vertices.len(), "summer's mesh changed with the planes in the atlas");
    assert_eq!(with.indices, without.indices);
    assert_eq!(with.twig_from, with.leaf_end, "summer drew planes");
    assert!(layers_in(&with).iter().all(|&l| l < 1900), "summer drew a turned picture");
}

#[test]
fn a_crown_in_leaf_is_still_a_cube_in_autumn_and_a_thinning_one_is_planes() {
    let textures = wood_layers_with_planes();
    // Day 21.5: the oak (whatever its phase) has turned or is about to, and
    // has not thinned -- a cube of autumn leaves or of summer's.
    let (_, turned, _) = mesh_a_wood(Some(21.5), &textures);
    assert!(!layers_in(&turned).iter().any(|l| (1905..=1907).contains(l)), "a crown in leaf was drawn as planes");
    // The last day of autumn every tree is thin or bare: planes.
    let (_, late, _) = mesh_a_wood(Some(29.5), &textures);
    let late = layers_in(&late);
    assert!(late.contains(&1905) || late.contains(&1906), "a thinning crown was a cube: {late:?}");
    assert!(!late.contains(&1901) && !late.contains(&1902), "a cube of thin or bare twigs in late autumn");
}

#[test]
fn a_fir_grown_into_a_bare_oak_shows_its_side_toward_the_oak() {
    let textures = wood_layers_with_planes();
    let fir = textures.layer_for_face(BLOCK_FIR_NEEDLES, 0);
    // A needle against the oak's crown at (10, 15, 8): the face between them
    // was the crowns' to draw once, and the oak draws none in January.
    let toward_the_oak = |mesh: &MeshBuffers| {
        quads(mesh).any(|(_, q)| {
            q[0].tex_layer() == fir
                && q.iter().all(|v| (v.position[0] - 11.0).abs() < 1e-3)
                && q.iter().all(|v| v.position[1] >= 15.0 - 1e-3)
        })
    };
    let (_, winter, _) = mesh_a_wood_with(Some(MIDWINTER), &textures, &[(11, 15, 8, BLOCK_FIR_NEEDLES)], false);
    assert!(toward_the_oak(&winter), "the fir is open toward the bare oak: a hole into its crown");
    // ...and in a shell, where leaves against leaves draw nothing, too.
    let (_, shell, _) = mesh_a_wood_with(Some(MIDWINTER), &textures, &[(11, 15, 8, BLOCK_FIR_NEEDLES)], true);
    assert!(toward_the_oak(&shell), "the fir's shell is open toward the bare oak");
}

#[test]
fn a_solid_chunk_draws_its_bare_crowns_as_planes_for_the_cut_out_pass() {
    let textures = wood_layers_with_planes();
    let (_, shell, _) = mesh_a_wood_with(Some(MIDWINTER), &textures, &[], true);
    assert!(shell.leaves_solid);
    let planes = quads(&shell).filter(|(_, q)| q[0].tex_layer() == 1905).count();
    assert_eq!(planes, 2 * 75, "a far bare crown is not its planes");
    // The renderer's rule over that mesh: the planes are cut out, and
    // nothing of them goes to the solid pass.
    let range = crate::engine::renderer::cutout_range(
        (shell.solid_index_count, shell.twig_from, shell.leaf_end, shell.sprite_end),
        true,
        false,
    );
    assert_eq!(range, shell.twig_from..shell.leaf_end);
    assert!(range.len() >= 2 * 75 * 6);
}

/// The turf round a pit at (3, 10, 3), with a drift four eighths deep on the
/// turf at (3, 10, 4) and nothing on the rest.
fn mesh_a_pit(day: f32, textures: &FaceLayers) -> MeshBuffers {
    let drift = primitive_shared::dig::snow_layer(4);
    let (_, mesh, _) = mesh_a_wood_with(
        Some(day),
        textures,
        &[(3, 10, 3, primitive_shared::types::BLOCK_AIR), (3, 11, 4, drift)],
        false,
    );
    mesh
}

fn is_side(quad: &[crate::engine::mesh::Vertex]) -> bool {
    (quad[0].light() >> 10) & 7 >= 2
}

#[test]
fn a_turf_side_under_snow_shows_no_green_picture() {
    let textures = wood_layers_with_planes();
    let grass = textures.layer_for_face(BLOCK_GRASS, 2);
    for day in [MIDWINTER, MIDSUMMER] {
        let mesh = mesh_a_pit(day, &textures);
        // The cut under the drift, toward the pit: the plane z = 4.
        let under_drift: Vec<u32> = quads(&mesh)
            .filter(|(_, q)| {
                is_side(q) && q.iter().all(|v| (v.position[2] - 4.0).abs() < 1e-3 && (10.0 - 1e-3..=11.0 + 1e-3).contains(&v.position[1]))
            })
            .map(|(_, q)| q[0].tex_layer())
            .collect();
        assert!(!under_drift.is_empty(), "day {day}: no side of the turf under the drift");
        assert!(under_drift.iter().all(|&l| l == 1914), "day {day}: a side under snow wore {under_drift:?}, not the snowed cut");
    }
    // The pit's other cuts, open to the sky: the winter's in January, the
    // summer's in July -- summer is unchanged.
    let open_cut = |mesh: &MeshBuffers| -> Vec<u32> {
        quads(mesh)
            .filter(|(_, q)| {
                is_side(q) && q.iter().all(|v| (v.position[2] - 3.0).abs() < 1e-3 && (10.0 - 1e-3..=11.0 + 1e-3).contains(&v.position[1]))
            })
            .map(|(_, q)| q[0].tex_layer())
            .collect()
    };
    let cut = open_cut(&mesh_a_pit(MIDWINTER, &textures));
    assert!(!cut.is_empty() && cut.iter().all(|&l| l == 1911), "January's open cut: {cut:?}");
    let cut = open_cut(&mesh_a_pit(MIDSUMMER, &textures));
    assert!(!cut.is_empty() && cut.iter().all(|&l| l == grass), "July's open cut: {cut:?}");
}

#[test]
fn a_turned_cut_hangs_no_strands_and_a_summer_one_keeps_its_fringe() {
    use crate::engine::mesh::CUT_UV_BIT;
    let textures = wood_layers_with_planes();
    // The strands `cut_fringe` hangs are a quarter green on a meadow in any
    // month: a cut the year has turned is not marked for them at all.
    for (day, turned) in [(MIDWINTER, true), (MIDSUMMER, false)] {
        let mesh = mesh_a_pit(day, &textures);
        let cuts: Vec<bool> = quads(&mesh)
            .filter(|(_, q)| is_side(q) && q.iter().all(|v| (10.0 - 1e-3..=11.0 + 1e-3).contains(&v.position[1])))
            // Whole faces of the turf, not the lip's sixteenth over them,
            // and not the cut under the drift, which is snowed in July too.
            .filter(|(_, q)| q.iter().any(|v| v.position[1] < 10.0 + 1e-3) && q.iter().any(|v| v.position[1] > 11.0 - 1e-3))
            .filter(|(_, q)| textures.is_turf_cut(q[0].tex_layer()) && q[0].tex_layer() != 1914)
            .map(|(_, q)| q.iter().all(|v| v.uv & CUT_UV_BIT != 0))
            .collect();
        assert!(!cuts.is_empty(), "day {day}: no cut of turf round the pit");
        if turned {
            assert!(cuts.iter().all(|&marked| !marked), "a winter cut still hangs the summer's strands");
        } else {
            assert!(cuts.iter().all(|&marked| marked), "a summer cut lost its fringe");
        }
    }
}


#[test]
fn the_mat_over_a_snowed_bank_is_snow_on_top() {
    // With the lips, as `PRIMITIVE_OPT_TURF_LIPS=1` draws them.
    crate::engine::mesh::TURF_LIPS.with(|cell| cell.set(true));
    let textures = wood_layers_with_planes();
    let snow = textures.layer_for_face(primitive_shared::types::BLOCK_SNOW, 0);
    let mesh = mesh_a_pit(MIDWINTER, &textures);
    // The lip of the cut under the drift stands a sixteenth out from z = 4,
    // its top at the turf's top, y = 11.
    let lip_top = mesh.vertices.iter().any(|v| {
        v.tex_layer() == snow
            && (v.position[1] - 11.0).abs() < 1e-3
            && v.position[2] < 4.0 - 1e-3
            && v.position[2] > 4.0 - 0.1
            && (2.9..=4.1).contains(&v.position[0])
    });
    assert!(lip_top, "the mat proud of a snowed bank is green on top");
}
