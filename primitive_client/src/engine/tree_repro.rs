//! **Every kind of tree, alone, through the real terrain shader**: the oak,
//! the birch, the fir, the pine, the willow, the saxaul, the palm, the apple
//! tree, the maple and the acacia, each lifted out of a generated world with
//! its wood and its leaves and stood on a lawn by itself, at the player's
//! field of view (95) and anisotropy (16), from four sides and from under
//! its crown.
//!
//! ```text
//! GPU_REPRO_DIR=C:/absolute/dir \
//!     cargo test -p primitive_client --lib what_every_tree_looks_like -- --ignored --nocapture
//! ```
//!
//! `TREE_KINDS=oak,maple` takes only those; `TREE_AT_<kind>=x,y,z` lifts the
//! tree whose foot is there, for a before and an after of the same tree.
//!
//! Written for "у деревьев проблема с креплением листвы на ветки". **Alone,
//! because in a wood the question cannot be asked**: the next crown is a
//! hand's width from any eye put near a tree, and a leaf in front of a limb
//! is not the limb's leaf. Lifted at its real place in the world, so the
//! climate tints it as it is tinted where it grows. The tree is everything
//! of wood or leaf joined to its foot through the twenty-six cells round
//! each cell, inside the reach of the widest tree -- so a leaf that touches
//! its crown only at a corner comes with it, and one that touches nothing
//! does not, which is what the counting test in the generator looks for.

use super::*;
use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
use crate::engine::sky::Sky;
use crate::logic::chunk_manager::ChunkManager;
use crate::settings::ClientSettings;
use glam::Vec3;
use primitive_shared::lighting::LightMap;
use primitive_shared::types::{
    block_kind, is_branch, is_leafy, BlockId, Chunk, BLOCK_ACACIA_LEAVES, BLOCK_AIR, BLOCK_APPLE_LEAVES, BLOCK_BIRCH_LEAVES,
    BLOCK_DIRT, BLOCK_FIR_NEEDLES, BLOCK_GRASS, BLOCK_LEAVES, BLOCK_MAPLE_LEAVES, BLOCK_PALM_FRONDS,
    BLOCK_PALM_TRUNK, BLOCK_PINE_NEEDLES, BLOCK_SAXAUL_LEAVES, BLOCK_WILLOW_LEAVES, CHUNK_SIZE_X, CHUNK_SIZE_Y,
    CHUNK_SIZE_Z, CHUNK_VOLUME,
};
use primitive_shared::worldgen::WorldGen;
use std::collections::{HashMap, HashSet};

const SIZE: (u32, u32) = (1280, 720);
/// How far from its foot a tree is lifted: past the widest crown there is
/// (`branches::BRANCH_REACH`, an old tree's `OLD_TREE_REACH`).
const REACH: i32 = 7;

/// Wood, leaf, or something hung in a crown.
fn of_a_tree(b: BlockId) -> bool {
    is_branch(b) || primitive_shared::wood::is_log(b) || block_kind(b) == BLOCK_PALM_TRUNK || is_leafy(b)
}

/// A tree lifted out of the world: its cells in world coordinates, and the
/// height of the ground under its foot.
pub(super) struct Tree {
    pub cells: Vec<((i32, i32, i32), BlockId)>,
    pub foot: (i32, i32, i32),
}

/// The first tree with `leaves` in it near the world's zero, in a spiral of
/// chunks outward, lifted out: its foot is the lowest wood with ground under
/// it that the leaves are joined to.
pub(super) fn find_tree(generator: &WorldGen, leaves: BlockId, pinned: Option<(i32, i32, i32)>) -> Option<Tree> {
    let mut chunks: HashMap<(i32, i32), Chunk> = HashMap::new();
    let at = |chunks: &mut HashMap<(i32, i32), Chunk>, x: i32, y: i32, z: i32| -> BlockId {
        if !(0..CHUNK_SIZE_Y as i32).contains(&y) {
            return BLOCK_AIR;
        }
        let key = (x.div_euclid(CHUNK_SIZE_X as i32), z.div_euclid(CHUNK_SIZE_Z as i32));
        chunks
            .entry(key)
            .or_insert_with(|| generator.generate_chunk(ChunkPos::new(key.0, key.1)))
            .get(x.rem_euclid(CHUNK_SIZE_X as i32) as usize, y as usize, z.rem_euclid(CHUNK_SIZE_Z as i32) as usize)
    };
    // Sampled every 48 blocks out to twenty kilometres, a chunk generated
    // only where the biome there can grow this leaf -- the dry belt and the
    // tropics are thousands of blocks from the world's zero, and generating
    // every chunk on the way there was a run that never ended.
    use primitive_shared::worldgen::Biome;
    let grows_here = |biome: Biome| match leaves {
        BLOCK_SAXAUL_LEAVES => biome == Biome::Desert,
        BLOCK_ACACIA_LEAVES => biome == Biome::Savanna,
        BLOCK_PALM_FRONDS => matches!(biome, Biome::Beach | Biome::Desert | Biome::Savanna),
        BLOCK_FIR_NEEDLES | BLOCK_PINE_NEEDLES => matches!(biome, Biome::Taiga | Biome::Tundra | Biome::Hills),
        BLOCK_WILLOW_LEAVES => matches!(biome, Biome::Swamp | Biome::River | Biome::Forest),
        BLOCK_BIRCH_LEAVES => biome == Biome::BirchForest,
        _ => matches!(biome, Biome::Forest | Biome::Plains | Biome::Steppe),
    };
    let spiral = (0..420i32).flat_map(|ring| {
        (-ring..=ring)
            .flat_map(move |cz| (-ring..=ring).map(move |cx| (cx, cz)))
            .filter(move |&(cx, cz)| cx.abs().max(cz.abs()) == ring)
    });
    let mut asked = 0;
    {
        for (cx, cz) in spiral {
            if !grows_here(generator.biome_at(cx * 48, cz * 48)) {
                continue;
            }
            asked += 1;
            if asked > 3000 {
                return None;
            }
            let (gx, gz) = (cx * 48, cz * 48);
            let pos = ChunkPos::new(gx.div_euclid(16), gz.div_euclid(16));
            let key = (pos.x, pos.z);
            let chunk = chunks.entry(key).or_insert_with(|| generator.generate_chunk(pos));
            let found = chunk.blocks.iter().position(|&b| block_kind(b) == leaves);
            let Some(index) = found else {
                if chunks.len() > 400 {
                    chunks.clear();
                }
                continue;
            };
            let (lx, lz, ly) =
                (index % CHUNK_SIZE_X, (index / CHUNK_SIZE_X) % CHUNK_SIZE_Z, index / (CHUNK_SIZE_X * CHUNK_SIZE_Z));
            let leaf = (pos.x * 16 + lx as i32, ly as i32, pos.z * 16 + lz as i32);
            // The foot: the wood under the leaf's crown standing on ground.
            let mut foot = None;
            'foot: for dz in -REACH + 2..=REACH - 2 {
                for dx in -REACH + 2..=REACH - 2 {
                    for y in (leaf.1 - 16..leaf.1).rev() {
                        let (x, z) = (leaf.0 + dx, leaf.2 + dz);
                        let here = at(&mut chunks, x, y, z);
                        let under = at(&mut chunks, x, y - 1, z);
                        let wood = !is_leafy(here) && of_a_tree(here);
                        if wood && !of_a_tree(under) && primitive_shared::types::is_opaque(under) {
                            foot = Some((x, y, z));
                            break 'foot;
                        }
                    }
                }
            }
            // A foot given is the tree: the first leaf of a kind moves when
            // the generator's leaves move, and a before and an after of two
            // different trees is not a comparison.
            let Some(foot) = pinned.or(foot) else { continue };
            // **Its wood first, then its leaves**, so a neighbour's trunk
            // does not come along through a crown the two share: the wood
            // joined to the foot through faces (the pieces of one tree touch
            // only their parent, `branches::Grower`), then every leaf in the
            // box with this wood within two cells and no other tree's.
            let inside = |n: (i32, i32, i32)| {
                (n.0 - foot.0).abs() <= REACH && (n.2 - foot.2).abs() <= REACH && n.1 >= foot.1 && n.1 < foot.1 + 40
            };
            let is_wood = |b: BlockId| of_a_tree(b) && !is_leafy(b);
            let mut wood = HashSet::from([foot]);
            let mut stack = vec![foot];
            while let Some((x, y, z)) = stack.pop() {
                for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
                    let n = (x + dx, y + dy, z + dz);
                    if inside(n) && !wood.contains(&n) && is_wood(at(&mut chunks, n.0, n.1, n.2)) {
                        wood.insert(n);
                        stack.push(n);
                    }
                }
            }
            let mut cells: Vec<((i32, i32, i32), BlockId)> =
                wood.iter().map(|&(x, y, z)| ((x, y, z), at(&mut chunks, x, y, z))).collect();
            let mut has_leaf = false;
            for y in foot.1..foot.1 + 40 {
                for z in foot.2 - REACH..=foot.2 + REACH {
                    for x in foot.0 - REACH..=foot.0 + REACH {
                        let b = at(&mut chunks, x, y, z);
                        if !is_leafy(b) {
                            continue;
                        }
                        // **The nearer wood's**, and not "no other wood
                        // within two": in a close fir wood every tree has a
                        // neighbour's trunk two columns off, and that rule
                        // lifted every fir with the half of its crown
                        // facing a neighbour cut away -- a picture of a
                        // half tree with its trunk in front.
                        let (mut ours, mut theirs) = (i32::MAX, i32::MAX);
                        for dy in -2..=2 {
                            for dz in -2..=2 {
                                for dx in -2..=2 {
                                    let n = (x + dx, y + dy, z + dz);
                                    let d = dx * dx + dy * dy + dz * dz;
                                    if wood.contains(&n) {
                                        ours = ours.min(d);
                                    } else if is_wood(at(&mut chunks, n.0, n.1, n.2)) {
                                        theirs = theirs.min(d);
                                    }
                                }
                            }
                        }
                        if ours < theirs {
                            has_leaf |= block_kind(b) == leaves;
                            cells.push(((x, y, z), b));
                        }
                    }
                }
            }
            if (has_leaf || pinned.is_some()) && cells.len() > 8 {
                return Some(Tree { cells, foot });
            }
        }
    }
    None
}

/// The tree on a lawn of grass at its own foot's height, alone, meshed as
/// the game meshes it.
pub(super) fn mesh_tree(
    generator: &WorldGen,
    tree: &Tree,
    layers: &crate::engine::texture::FaceLayers,
) -> Vec<(ChunkPos, MeshBuffers)> {
    let centre = ChunkPos::new(tree.foot.0.div_euclid(16), tree.foot.2.div_euclid(16));
    let ring: Vec<ChunkPos> =
        (-2..=2).flat_map(|dz| (-2..=2).map(move |dx| ChunkPos::new(centre.x + dx, centre.z + dz))).collect();
    let mut chunks = ChunkManager::new(4);
    let ground = tree.foot.1 - 1;
    for &pos in &ring {
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                for y in 0..ground as usize {
                    blocks[Chunk::index(x, y, z)] = BLOCK_DIRT;
                }
                blocks[Chunk::index(x, ground as usize, z)] = BLOCK_GRASS;
            }
        }
        for &((x, y, z), b) in &tree.cells {
            if x.div_euclid(16) == pos.x && z.div_euclid(16) == pos.z {
                blocks[Chunk::index(x.rem_euclid(16) as usize, y as usize, z.rem_euclid(16) as usize)] = b;
            }
        }
        chunks.insert(Chunk { pos, blocks });
    }
    let mut light = LightMap::new();
    for &pos in &ring {
        light.load_chunk(&chunks, pos);
    }
    let mut cache = Neighbourhood::default();
    ring.iter()
        .filter(|pos| (pos.x - centre.x).abs() <= 1 && (pos.z - centre.z).abs() <= 1)
        .map(|&pos| {
            let mut buffers = MeshBuffers::default();
            cache.fill(pos, &chunks, &light);
            build_mesh(pos, &cache, layers, generator, &mut buffers);
            (pos, buffers)
        })
        .collect()
}

/// The ten kinds, by the leaf that says which tree it is.
pub(super) const KINDS: [(&str, BlockId); 10] = [
    ("oak", BLOCK_LEAVES),
    ("birch", BLOCK_BIRCH_LEAVES),
    ("fir", BLOCK_FIR_NEEDLES),
    ("pine", BLOCK_PINE_NEEDLES),
    ("willow", BLOCK_WILLOW_LEAVES),
    ("saxaul", BLOCK_SAXAUL_LEAVES),
    ("palm", BLOCK_PALM_FRONDS),
    ("apple", BLOCK_APPLE_LEAVES),
    ("maple", BLOCK_MAPLE_LEAVES),
    ("acacia", BLOCK_ACACIA_LEAVES),
];

#[test]
#[ignore = "a tool: needs a GPU; photographs every kind of tree alone"]
fn what_every_tree_looks_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let only = std::env::var("TREE_KINDS").ok();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = {
        let mut settings = ClientSettings { anisotropy: 16, fov_degrees: 95.0, ..ClientSettings::default() };
        settings.sanitize();
        settings
    };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let sky = Sky::new(0.32, 900.0);
    for (name, leaves) in KINDS {
        if only.as_ref().is_some_and(|only| !only.split(',').any(|k| k == name)) {
            continue;
        }
        // The palm and the acacia grow in the tropics and the saxaul in the
        // dry belt, which a world laid in the temperate zone does not reach
        // in any distance a search can walk: a world laid there instead.
        use primitive_shared::worldgen::{Preset, Zone};
        // `TREE_PLANET=medium` (or small, large, earth) photographs a world
        // made now, a planet of that size, rather than the plane: what a
        // planet grows differently -- a fir standing clear of the next
        // (`worldgen::WorldGen::fir_crowded`) -- is not on any plane.
        let planet = std::env::var("TREE_PLANET").ok().and_then(|size| {
            use primitive_shared::worldgen::PlanetSize;
            PlanetSize::ALL.iter().copied().find(|s| format!("{s:?}").eq_ignore_ascii_case(&size))
        });
        let generator = match (name, planet) {
            (_, Some(size)) => WorldGen::laid_new(
                1337,
                Preset::Normal,
                Zone::default(),
                primitive_shared::worldgen::Scale::Planet,
                size,
                None,
            ),
            ("palm" | "acacia", None) => WorldGen::with_zone(1337, Preset::Normal, Zone::Tropics),
            ("saxaul", None) => WorldGen::with_zone(1337, Preset::Normal, Zone::DryBelt),
            _ => WorldGen::new(1337),
        };
        let pinned = std::env::var(format!("TREE_AT_{name}")).ok().map(|v| {
            let v: Vec<i32> = v.split(',').map(|n| n.trim().parse().expect("x,y,z")).collect();
            (v[0], v[1], v[2])
        });
        let Some(tree) = find_tree(&generator, leaves, pinned) else {
            println!("{name}: none found");
            continue;
        };
        let top = tree.cells.iter().map(|&((_, y, _), _)| y).max().unwrap_or(tree.foot.1);
        let height = (top - tree.foot.1 + 1) as f32;
        println!("{name}: foot {:?}, {} cells, {height} tall", tree.foot, tree.cells.len());
        let meshes = mesh_tree(&generator, &tree, &textures.face_layers());
        let foot = Vec3::new(tree.foot.0 as f32 + 0.5, tree.foot.1 as f32, tree.foot.2 as f32 + 0.5);
        let crown = foot + Vec3::Y * (height * 0.7);
        let distance = height.max(6.0) * 0.6 + 3.0;
        let mut views: Vec<(String, Vec3, Vec3)> = (0..4)
            .map(|i| {
                let a = i as f32 * std::f32::consts::FRAC_PI_2 + 0.4;
                let eye = crown + Vec3::new(a.cos() * distance, -height * 0.15, a.sin() * distance);
                (format!("{name}_{}", ["e", "s", "w", "n"][i]), eye, crown)
            })
            .collect();
        // Up into the crown from a player's eyes beside the trunk, where
        // a leaf off its limb shows against the sky.
        views.push((format!("{name}_under"), foot + Vec3::new(2.3, 1.62, 1.7), crown + Vec3::Y));
        // `TREE_CLOSE=1`: the trunk from a pace off at a player's eye and at
        // a branch's height, from four sides, and from a step above its foot
        // looking down -- where a step in the trunk's width is seen into.
        if std::env::var("TREE_CLOSE").is_ok() {
            for i in 0..4 {
                let a = i as f32 * std::f32::consts::FRAC_PI_2 + 0.3;
                let side = Vec3::new(a.cos(), 0.0, a.sin());
                for (tag, rise, look) in [("low", 1.62f32, 0.9f32), ("high", 3.6, 3.0)] {
                    let at = foot + Vec3::Y * look;
                    views.push((format!("{name}_close_{tag}_{}", ["e", "s", "w", "n"][i]), at + side * 1.8 + Vec3::Y * (rise - look), at));
                }
            }
            views.push((format!("{name}_close_down"), foot + Vec3::new(1.2, 4.5, 0.9), foot + Vec3::Y * 1.0));
        }
        for (file, eye, at) in views {
            let mut camera = Camera::new(eye.as_dvec3(), SIZE.0 as f32 / SIZE.1 as f32);
            let dir = (at - eye).normalize();
            camera.yaw = dir.z.atan2(dir.x);
            camera.pitch = dir.y.asin();
            camera.fov_y_radians = settings.fov_degrees.to_radians();
            let picture = super::offscreen_repro::draw_scene(
                device,
                queue,
                &textures,
                &settings,
                &camera,
                &sky,
                &meshes,
                SIZE,
                include_str!("shader.wgsl"),
                None,
                None,
                false,
                4,
            );
            let path = format!("{out}/{file}.png");
            picture.save(&path).expect("write picture");
        }
    }
    println!("pictures in {out}");
}

/// **A fir wood from a little way off**, on a planet of `TREE_PLANET`'s size
/// (medium unless it says): the first taiga found round the landing, eleven
/// chunks square generated, lit and meshed as the game does, photographed
/// from seventy blocks off and from a rise over it.
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir \
///     cargo test -p primitive_client --lib what_a_fir_wood_looks_like -- --ignored --nocapture
/// ```
///
/// Written with `place_spruce` for "у ёлки листья странно лежат": one tree
/// alone says what a fir is, and only a wood says whether a hillside of them
/// reads as a fir wood or as a field of green posts.
#[test]
#[ignore = "a tool: needs a GPU; photographs a fir wood"]
fn what_a_fir_wood_looks_like() {
    use primitive_shared::worldgen::{Biome, PlanetSize, Preset, Scale, Zone};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let size = std::env::var("TREE_PLANET")
        .ok()
        .and_then(|size| PlanetSize::ALL.iter().copied().find(|s| format!("{s:?}").eq_ignore_ascii_case(&size)))
        .unwrap_or(PlanetSize::Medium);
    let generator = WorldGen::laid_new(1337, Preset::Normal, Zone::default(), Scale::Planet, size, None);
    // The first column of taiga in a spiral round the landing, where the
    // chunks round it are taiga as well.
    let spiral = (0..300i32).flat_map(|ring| {
        (-ring..=ring)
            .flat_map(move |cz| (-ring..=ring).map(move |cx| (cx, cz)))
            .filter(move |&(cx, cz)| cx.abs().max(cz.abs()) == ring)
    });
    let Some((gx, gz)) = spiral.map(|(cx, cz)| (cx * 64, cz * 64)).find(|&(gx, gz)| {
        [(0, 0), (48, 0), (-48, 0), (0, 48), (0, -48)].iter().all(|&(dx, dz)| generator.biome_at(gx + dx, gz + dz) == Biome::Taiga)
    }) else {
        println!("no taiga found");
        return;
    };
    println!("fir wood round {gx},{gz}");
    let centre = ChunkPos::new(gx.div_euclid(16), gz.div_euclid(16));
    const SPAN: i32 = 5;
    let ring: Vec<ChunkPos> = (-SPAN - 1..=SPAN + 1)
        .flat_map(|dz| (-SPAN - 1..=SPAN + 1).map(move |dx| ChunkPos::new(centre.x + dx, centre.z + dz)))
        .collect();
    let generated: Vec<Chunk> = ring.iter().map(|&pos| generator.generate_chunk(pos)).collect();
    // The tallest fir of the middle of the wood: lifted out below and stood
    // alone, from three sides -- what one tree of it is.
    let mut tallest: Option<((i32, i32, i32), i32)> = None;
    for chunk in generated.iter().filter(|c| (c.pos.x - centre.x).abs() <= 2 && (c.pos.z - centre.z).abs() <= 2) {
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                for y in 1..CHUNK_SIZE_Y - 1 {
                    let below = chunk.get(x, y - 1, z);
                    if block_kind(chunk.get(x, y, z)) != primitive_shared::types::BLOCK_FIR_LOG
                        || !primitive_shared::types::is_opaque(below)
                        || primitive_shared::wood::is_log(below)
                    {
                        continue;
                    }
                    let height =
                        (y..CHUNK_SIZE_Y).take_while(|&h| primitive_shared::wood::is_log(chunk.get(x, h, z))).count() as i32;
                    if tallest.is_none_or(|(_, best)| height > best) {
                        tallest = Some(((chunk.pos.x * 16 + x as i32, y as i32, chunk.pos.z * 16 + z as i32), height));
                    }
                }
            }
        }
    }
    let mut chunks = ChunkManager::new(SPAN + 2);
    for chunk in generated {
        chunks.insert(chunk);
    }
    let mut light = LightMap::new();
    for &pos in &ring {
        light.load_chunk(&chunks, pos);
    }
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = {
        let mut settings = ClientSettings { anisotropy: 16, fov_degrees: 95.0, ..ClientSettings::default() };
        settings.sanitize();
        settings
    };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let layers = textures.face_layers();
    let mut cache = Neighbourhood::default();
    let meshes: Vec<(ChunkPos, MeshBuffers)> = ring
        .iter()
        .filter(|pos| (pos.x - centre.x).abs() <= SPAN && (pos.z - centre.z).abs() <= SPAN)
        .map(|&pos| {
            let mut buffers = MeshBuffers::default();
            cache.fill(pos, &chunks, &light);
            build_mesh(pos, &cache, &layers, &generator, &mut buffers);
            (pos, buffers)
        })
        .collect();
    let sky = Sky::new(0.32, 900.0);
    if let Some(tree) = tallest.and_then(|(foot, _)| find_tree(&generator, BLOCK_FIR_NEEDLES, Some(foot))) {
        let top = tree.cells.iter().map(|&((_, y, _), _)| y).max().unwrap_or(tree.foot.1);
        let height = (top - tree.foot.1 + 1) as f32;
        println!("the tallest fir: foot {:?}, {height} tall", tree.foot);
        let alone = mesh_tree(&generator, &tree, &layers);
        let foot = Vec3::new(tree.foot.0 as f32 + 0.5, tree.foot.1 as f32, tree.foot.2 as f32 + 0.5);
        let crown = foot + Vec3::Y * (height * 0.5);
        for (i, side) in ["e", "s", "w"].iter().enumerate() {
            let a = i as f32 * std::f32::consts::FRAC_PI_2 + 0.4;
            let eye = crown + Vec3::new(a.cos() * height * 1.1, height * 0.1, a.sin() * height * 1.1);
            let mut camera = Camera::new(eye.as_dvec3(), SIZE.0 as f32 / SIZE.1 as f32);
            let dir = (crown - eye).normalize();
            camera.yaw = dir.z.atan2(dir.x);
            camera.pitch = dir.y.asin();
            camera.fov_y_radians = settings.fov_degrees.to_radians();
            let picture = super::offscreen_repro::draw_scene(
                device, queue, &textures, &settings, &camera, &sky, &alone, SIZE,
                include_str!("shader.wgsl"), None, None, false, 4,
            );
            let path = format!("{out}/spruce_{side}.png");
            picture.save(&path).expect("write picture");
            println!("spruce_{side} -> {path}");
        }
    }
    let ground = generator.height_at(gx, gz) as f32;
    let at = Vec3::new(gx as f32, ground + 6.0, gz as f32);
    for (file, eye) in [
        ("fir_wood_far", at + Vec3::new(-70.0, 22.0, -26.0)),
        ("fir_wood_above", at + Vec3::new(-40.0, 30.0, -40.0)),
    ] {
        let eye = Vec3::new(eye.x, eye.y.max(generator.height_at(eye.x as i32, eye.z as i32) as f32 + 2.0), eye.z);
        let mut camera = Camera::new(eye.as_dvec3(), SIZE.0 as f32 / SIZE.1 as f32);
        let dir = (at - eye).normalize();
        camera.yaw = dir.z.atan2(dir.x);
        camera.pitch = dir.y.asin();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let picture = super::offscreen_repro::draw_scene(
            device, queue, &textures, &settings, &camera, &sky, &meshes, SIZE,
            include_str!("shader.wgsl"), None, None, false, 4,
        );
        let path = format!("{out}/{file}.png");
        picture.save(&path).expect("write picture");
        println!("{file} -> {path}");
    }
}

/// **Where a tree standing in a generated world can be seen through**, asked
/// of the mesh the game draws rather than of the boxes it means to: the
/// chunks of a stretch of three worlds meshed as the game meshes them, on
/// their own ground -- slopes, lips, flares and all -- and every point inside
/// the wood of every piece shot at from a few blocks off along twelve
/// directions. A ray that reaches the point without crossing a solid-pass
/// triangle turned towards it is the sky seen through bark.
///
/// ```text
/// cargo test -p primitive_client --lib where_a_tree_in_the_world_can_be_seen_through -- --ignored --nocapture
/// ```
///
/// `TREE_SCAN_CHUNKS=<n>` meshes n by n chunks a world (five unless it says).
#[test]
#[ignore = "a tool: meshes generated worlds and reports where their trees can be seen through"]
fn where_a_tree_in_the_world_can_be_seen_through() {
    use primitive_shared::types::{is_branch, is_opaque, ChunkPos};
    use primitive_shared::worldgen::{Preset, Zone};
    let n: i32 = std::env::var("TREE_SCAN_CHUNKS").ok().and_then(|v| v.parse().ok()).unwrap_or(5);
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let worlds = [
        ("temperate", WorldGen::new(1337)),
        ("tropics", WorldGen::with_zone(1337, Preset::Normal, Zone::Tropics)),
        ("dry belt", WorldGen::with_zone(1337, Preset::Normal, Zone::DryBelt)),
        (
            "medium planet",
            WorldGen::laid_new(
                1337,
                Preset::Normal,
                Zone::default(),
                primitive_shared::worldgen::Scale::Planet,
                primitive_shared::worldgen::PlanetSize::Medium,
                None,
            ),
        ),
    ];
    // `TREE_SCAN_AT=<cx>,<cz>`: the corner chunk of the stretch.
    let (ox, oz) = std::env::var("TREE_SCAN_AT")
        .ok()
        .and_then(|v| v.split_once(',').and_then(|(x, z)| Some((x.trim().parse().ok()?, z.trim().parse().ok()?))))
        .unwrap_or((0i32, 0i32));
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
        dirs.push(Vec3::new(dx, dy, dz).normalize());
    }
    for (name, generator) in &worlds {
        let mut chunks = ChunkManager::new(4);
        for cz in -1..=n {
            for cx in -1..=n {
                chunks.insert(generator.generate_chunk(ChunkPos::new(ox + cx, oz + cz)));
            }
        }
        let mut light = LightMap::new();
        for cz in -1..=n {
            for cx in -1..=n {
                light.load_chunk(&chunks, ChunkPos::new(ox + cx, oz + cz));
            }
        }
        // Every solid-pass triangle, by the cell its centroid is in.
        let mut triangles: HashMap<(i32, i32, i32), Vec<[Vec3; 3]>> = HashMap::new();
        let mut cache = Neighbourhood::default();
        for cz in 0..n {
            for cx in 0..n {
                let pos = ChunkPos::new(ox + cx, oz + cz);
                let mut buffers = MeshBuffers::default();
                cache.fill(pos, &chunks, &light);
                build_mesh(pos, &cache, &layers, generator, &mut buffers);
                let corner = Vec3::new(((ox + cx) * CHUNK_SIZE_X as i32) as f32, 0.0, ((oz + cz) * CHUNK_SIZE_Z as i32) as f32);
                for t in buffers.indices[..buffers.solid_index_count as usize].chunks(3) {
                    let tri = [0, 1, 2].map(|k| Vec3::from_array(buffers.vertices[t[k] as usize].position) + corner);
                    let c = (tri[0] + tri[1] + tri[2]) / 3.0;
                    triangles.entry((c.x.floor() as i32, c.y.floor() as i32, c.z.floor() as i32)).or_default().push(tri);
                }
            }
        }
        let at = |(x, y, z): (i32, i32, i32)| chunks.block_at(x, y, z).unwrap_or(BLOCK_AIR);
        let (mut pieces, mut holed) = (0, 0);
        let mut examples: Vec<String> = Vec::new();
        for cz in 0..n {
            for cx in 0..n {
                for lx in 0..CHUNK_SIZE_X as i32 {
                    for lz in 0..CHUNK_SIZE_Z as i32 {
                        for y in 0..CHUNK_SIZE_Y as i32 {
                            let (x, z) = ((ox + cx) * CHUNK_SIZE_X as i32 + lx, (oz + cz) * CHUNK_SIZE_Z as i32 + lz);
                            let block = at((x, y, z));
                            if !is_branch(block) || block_kind(block) == BLOCK_PALM_TRUNK {
                                continue;
                            }
                            // The chunks round the stretch are not meshed, so a
                            // piece within a limb of its edge is left out.
                            let edge = |v: i32, c: i32| (v - c * 16 < 4) || ((c + n) * 16 - v <= 4);
                            if edge(x, ox) || edge(z, oz) {
                                continue;
                            }
                            pieces += 1;
                            let near = |dx: i32, dy: i32, dz: i32| at((x + dx, y + dy, z + dz));
                            let mut hole = None;
                            'boxes: for wood in primitive_shared::branch::wood_boxes(block, primitive_shared::branch::joins(near)) {
                                let (from, to) = wood.bounds();
                                let (lo, hi) = (Vec3::from_array(from), Vec3::from_array(to));
                                for f in [Vec3::new(0.3, 0.3, 0.3), Vec3::new(0.5, 0.5, 0.5), Vec3::new(0.7, 0.7, 0.7), Vec3::new(0.3, 0.7, 0.5), Vec3::new(0.7, 0.3, 0.5)] {
                                    let p = Vec3::new(x as f32, y as f32, z as f32) + lo + (hi - lo) * f;
                                    for &d in &dirs {
                                        const FAR: f32 = 2.5;
                                        let o = p - d * FAR;
                                        let oc = (o.x.floor() as i32, o.y.floor() as i32, o.z.floor() as i32);
                                        if is_opaque(at(oc)) || is_branch(at(oc)) {
                                            continue;
                                        }
                                        let mut seen = false;
                                        'cells: for ix in -3..=3 {
                                            for iy in -3..=3 {
                                                for iz in -3..=3 {
                                                    let cell = (x + ix, y + iy, z + iz);
                                                    for tri in triangles.get(&cell).into_iter().flatten() {
                                                        let (e1, e2) = (tri[1] - tri[0], tri[2] - tri[0]);
                                                        // Counter-clockwise from outside is the front.
                                                        if e1.cross(e2).dot(d) >= 0.0 {
                                                            continue;
                                                        }
                                                        let h = d.cross(e2);
                                                        let det = e1.dot(h);
                                                        if det.abs() < 1e-9 {
                                                            continue;
                                                        }
                                                        let s = o - tri[0];
                                                        let u = s.dot(h) / det;
                                                        let q = s.cross(e1);
                                                        let v = d.dot(q) / det;
                                                        let t = e2.dot(q) / det;
                                                        if u >= -1e-4 && v >= -1e-4 && u + v <= 1.0 + 1e-4 && t > 0.0 && t < FAR {
                                                            seen = true;
                                                            break 'cells;
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        if !seen {
                                            hole = Some(format!("{block:#x} at {:?}: {p:?} seen along {d:?}", (x, y, z)));
                                            break 'boxes;
                                        }
                                    }
                                }
                            }
                            if let Some(hole) = hole {
                                holed += 1;
                                if examples.len() < 12 {
                                    examples.push(hole);
                                }
                            }
                        }
                    }
                }
            }
        }
        println!("{name}: {holed} of {pieces} pieces can be seen into");
        for e in examples {
            println!("    {e}");
        }
    }
}

/// **A trunk of two columns that step in a level apart**, through the real
/// shader, from above the step and beside it: where an arm sixteen wide under
/// one twelve wide left the sky showing down into the wood
/// (`branch::wood_boxes`, `no_trunk_of_pieces_can_be_seen_through_where_its_width_changes`).
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir TRUNK_STEP_TAG=after \
///     cargo test -p primitive_client --lib what_a_trunk_stepping_in_looks_like -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU; photographs a trunk of two columns stepping in"]
fn what_a_trunk_stepping_in_looks_like() {
    use primitive_shared::types::branch;
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let tag = std::env::var("TRUNK_STEP_TAG").unwrap_or_else(|_| "now".to_string());
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = {
        let mut settings = ClientSettings { anisotropy: 16, fov_degrees: 95.0, ..ClientSettings::default() };
        settings.sanitize();
        settings
    };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let foot = (8, 70, 8);
    let mut cells = Vec::new();
    for (dx, widths) in [(0, &[16u8, 14, 12, 10, 8][..]), (1, &[14u8, 12, 10, 8][..])] {
        for (level, &w) in widths.iter().enumerate() {
            cells.push(((foot.0 + dx, foot.1 + level as i32, foot.2), branch(w)));
        }
    }
    let tree = Tree { cells, foot };
    let generator = WorldGen::new(1337);
    let meshes = mesh_tree(&generator, &tree, &textures.face_layers());
    let sky = Sky::new(0.32, 900.0);
    let seam = Vec3::new(foot.0 as f32 + 1.0, foot.1 as f32 + 1.0, foot.2 as f32 + 0.1);
    let views = [
        ("above", seam + Vec3::new(0.25, 1.6, -0.9), seam),
        ("above_far", seam + Vec3::new(1.2, 3.5, -2.2), seam + Vec3::new(0.0, 0.0, 0.4)),
        ("side", seam + Vec3::new(2.2, 0.9, -2.0), seam + Vec3::new(0.0, 0.3, 0.4)),
    ];
    for (name, eye, at) in views {
        let mut camera = Camera::new(eye.as_dvec3(), SIZE.0 as f32 / SIZE.1 as f32);
        let dir = (at - eye).normalize();
        camera.yaw = dir.z.atan2(dir.x);
        camera.pitch = dir.y.asin();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let picture = super::offscreen_repro::draw_scene(
            device,
            queue,
            &textures,
            &settings,
            &camera,
            &sky,
            &meshes,
            SIZE,
            include_str!("shader.wgsl"),
            None,
            None,
            false,
            4,
        );
        picture.save(format!("{out}/trunk_step_{name}_{tag}.png")).expect("write picture");
    }
    println!("pictures in {out}");
}
