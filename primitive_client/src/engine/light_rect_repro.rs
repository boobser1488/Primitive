//! **A rectangle of light on the owner's snowfield**: "на снимке ошибка
//! падения света" -- seed 424833833, the test world cut from the Earth
//! planet, the player flying at -5.5 72.5 -1.2 and looking down at 05:12.
//!
//! ```text
//! GPU_REPRO_DIR=C:/abs/shots cargo test -p primitive_client --lib \
//!     the_light_on_the_owners_snowfield -- --ignored --nocapture
//! ```
//!
//! **What it was**: the fires' shadows at the Hard step. A glowstone in the
//! gallery shines north through a leaf sample onto the snowfield, its middle
//! half a block under the snow's top. The walk toward it from the snow's top
//! sank back through the top's own plane and, past the first row's edge,
//! into open air -- that row lit in full, every row behind at the blocked
//! share (`lamp_faces` in `shader.wgsl`). The reddish patches beside it were
//! the rim of the glowstone's diamond, lit from a neighbour by smooth light
//! and counted out of its reach (`LAMP_RIM`). `SHADOW_MAP_WGSL=<the shader
//! from before>` draws the before from the same binary.
//!
//! A child of `model_light_repro` for its rig: the terrain through the real
//! shadowed pipelines, the near picture and the Hard step's voxel walk. The
//! world is the owner's save, edits and all (`world-3/edits.bin`, or the save
//! `OWNER_SAVE` names), not the seed's.

use super::*;
use primitive_shared::worldgen::{Edition, PlanetSize, Preset, Scale, WorldOrigin, Zone};

const SEED: u32 = 424833833;
/// The owner's feet, as F3 printed them.
const FEET: (f32, f32, f32) = (-5.5, 72.5, -1.2);

/// The owner's world as its `world.toml` and `origin.txt` say -- see
/// `surfacing_repro::owners_world`.
fn owners_world() -> WorldGen {
    let origin = WorldOrigin { planet_origin: (20037632, 0), origin_degrees: 45, landed: None, edition: Edition::Waves, seam: None };
    WorldGen::with_origin(SEED, Preset::Test, Zone::Temperate, Scale::Planet, PlanetSize::Earth, origin)
}

/// `edits.bin` as `primitive_server`'s `SaveFile` lays it out.
#[derive(serde::Deserialize)]
struct SaveFile {
    _version: u32,
    _seed: u32,
    edits: Vec<(ChunkPos, Vec<(u32, BlockId)>)>,
}

/// The owner's edits: `OWNER_SAVE`, or `dist/Primitive-1.5.2/saves/world-3`
/// beside the main checkout -- this file may be compiled in a worktree two
/// levels under it.
fn owners_edits() -> Vec<(ChunkPos, Vec<(u32, BlockId)>)> {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let candidates: Vec<std::path::PathBuf> = match std::env::var("OWNER_SAVE") {
        Ok(dir) => vec![dir.into()],
        Err(_) => manifest.ancestors().map(|dir| dir.join("dist/Primitive-1.5.2/saves/world-3")).collect(),
    };
    for dir in candidates {
        if let Ok(bytes) = std::fs::read(dir.join("edits.bin")) {
            println!("edits from {}", dir.display());
            return bincode::deserialize::<SaveFile>(&bytes).expect("edits.bin reads").edits;
        }
    }
    println!("no save found; the world as generated");
    Vec::new()
}

/// The owner's chunks round the feet, generated, with the save's edits on.
fn owners_chunks(generator: &WorldGen, centre: ChunkPos, radius: i32, verbose: bool) -> ChunkManager {
    let mut chunks = ChunkManager::new(16);
    for z in -radius..=radius {
        for x in -radius..=radius {
            chunks.insert(generator.generate_chunk(ChunkPos::new(centre.x + x, centre.z + z)));
        }
    }
    for (pos, cells) in owners_edits() {
        let Some(chunk) = chunks.get(pos) else { continue };
        let mut chunk = chunk.clone();
        for (index, block) in cells {
            let i = index as usize;
            let (x, z, y) = (i % CHUNK_SIZE_X, (i / CHUNK_SIZE_X) % CHUNK_SIZE_Z, i / (CHUNK_SIZE_X * CHUNK_SIZE_Z));
            if verbose {
                let (gx, gz) = (pos.x * CHUNK_SIZE_X as i32 + x as i32, pos.z * CHUNK_SIZE_Z as i32 + z as i32);
                println!("  edit ({gx}, {y}, {gz}) -> {}", primitive_shared::types::block_name(block));
            }
            chunk.set(x, y, z, block);
        }
        chunks.insert(chunk);
    }
    chunks
}

/// Which pictures: `RECT_VIEWS=down_n,low_n` picks views by name.
fn wanted(name: &str) -> bool {
    std::env::var("RECT_VIEWS").map_or(true, |w| w.split(',').any(|v| v == name))
}

#[test]
#[ignore = "a tool: needs a GPU; photographs the owner's snowfield at dawn"]
fn the_light_on_the_owners_snowfield() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    // The owner's `client_settings.toml`: a map of 2048 over 96 blocks.
    for (key, value) in [("SHADOW_RES", "2048"), ("SHADOW_RADIUS", "96")] {
        if std::env::var(key).is_err() {
            std::env::set_var(key, value);
        }
    }
    let generator = owners_world();
    let centre = ChunkPos::from_global(FEET.0.floor() as i32, FEET.2.floor() as i32).0;
    let ring = |r: i32| -> Vec<ChunkPos> {
        (-r..=r).flat_map(|z| (-r..=r).map(move |x| ChunkPos::new(centre.x + x, centre.z + z))).collect()
    };
    let chunks = owners_chunks(&generator, centre, 4, std::env::var("RECT_EDITS").is_ok());
    for gx in (FEET.0 as i32 - 32)..=(FEET.0 as i32 + 32) {
        for gz in (FEET.2 as i32 - 32)..=(FEET.2 as i32 + 32) {
            let Some(cells) = chunks.column(gx, gz) else { continue };
            for y in 40..120 {
                let b = cells.block(y);
                if primitive_shared::types::light_emission(b) > 0 {
                    println!("  light ({gx}, {y}, {gz}): {}", primitive_shared::types::block_name(b));
                }
            }
        }
    }
    let textures = TextureManager::load(device, queue, assets(), 8).expect("textures load");
    let world = meshed_world(device, queue, &textures, chunks, &ring(4), &ring(3), &generator, &[]);
    let rig = Rig::new(device, queue, &textures, assets(), (1920, 1080), 4);
    rig.fov.set(95.0);
    rig.hard.set(true);
    rig.plants.set(crate::engine::shadow::PlantShadows::Trees);
    rig.fires.set(Some(crate::engine::lamp_shadow::FireShadows::Few));
    rig.moon_days.set(Some(2.2));
    let nothing = models(device, &Geometry::default());
    let eye = Vec3::new(FEET.0, FEET.1 + primitive_shared::geometry::EYE_HEIGHT, FEET.2);
    rig.origin.set(eye.floor());
    // The owner's seat looking down four ways and twice out over the field,
    // and one straight down from high over the snowfield, so that a patch of
    // light can be read off as the cells it covers.
    let over = Vec3::new(-7.5, 92.0, -6.5);
    let views: [(&str, Vec3, Vec3); 7] = [
        ("down_n", eye, eye + Vec3::new(0.0, -6.0, -1.0)),
        ("down_s", eye, eye + Vec3::new(0.0, -6.0, 1.0)),
        ("down_e", eye, eye + Vec3::new(1.0, -6.0, 0.0)),
        ("down_w", eye, eye + Vec3::new(-1.0, -6.0, 0.0)),
        ("low_n", eye, eye + Vec3::new(0.0, -1.0, -1.0)),
        ("low_s", eye, eye + Vec3::new(0.0, -1.0, 1.0)),
        ("top", over, over + Vec3::new(0.0, -1.0, -0.001)),
    ];
    let times: Vec<(String, f32)> = std::env::var("RECT_TIMES")
        .ok()
        .map(|s| s.split(',').filter_map(|v| v.trim().parse::<f32>().ok()).map(|h| (format!("{:05.2}", h), h / 24.0)).collect())
        .unwrap_or_else(|| vec![("05.20".to_string(), 5.2 / 24.0)]);
    for (when, t) in &times {
        for (name, from, at) in views {
            if !wanted(name) {
                continue;
            }
            for (mode, fires) in [("fires", Some(crate::engine::lamp_shadow::FireShadows::Few)), ("plain", None)] {
                rig.fires.set(fires);
                rig.frame(Look::After, Quality::Balanced, fires.is_some(), &world, &nothing, (from, at), *t);
                let path = format!("{out}/rect_{when}_{name}_{mode}.png");
                rig.read().save(&path).expect("write png");
                println!("  -> {path}");
            }
        }
    }
}

/// **The snowfield's fault through the real shader**: a stone step one high
/// on the lawn, a glowstone on the lawn six blocks off its edge, at
/// midnight, the fires' shadows on at the Hard step. Every point of the
/// step's top has the glowstone's middle half a block under its plane and so
/// keeps the blocked share of its block light; the strip along the edge,
/// where the walk sank past the edge into the air and called the fire seen,
/// kept all of it -- the warm rectangle of the report. Measured as how much
/// of the light each point loses against the same frame with the fires'
/// shadows off, at the edge and two blocks in, which have to lose alike.
///
/// `SHADOW_MAP_WGSL=<shader.wgsl from before>` is the red run.
#[test]
fn a_step_with_a_fire_under_its_top_is_not_lit_along_its_edge() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    use primitive_shared::types::BLOCK_GLOWSTONE;
    let mut placed: Vec<((i32, i32, i32), BlockId)> = vec![((8, 4, 10), BLOCK_GLOWSTONE)];
    for x in 4..=12 {
        for z in -4..=3 {
            placed.push(((x, 4, z), BLOCK_STONE));
        }
    }
    let textures = TextureManager::load(device, queue, assets(), 8).expect("textures load");
    let world = world_of(device, queue, &textures, &placed, &[]);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 1);
    rig.hard.set(true);
    let nothing = models(device, &Geometry::default());
    let camera = (Vec3::new(8.5, 11.0, 7.0), Vec3::new(8.5, 5.0, 2.0));
    let mut shots = Vec::new();
    for fires in [None, Some(crate::engine::lamp_shadow::FireShadows::All)] {
        rig.fires.set(fires);
        rig.frame(Look::After, Quality::Balanced, fires.is_some(), &world, &nothing, camera, 0.0);
        shots.push(rig.read());
    }
    if let Ok(out) = std::env::var("GPU_REPRO_DIR") {
        for (shot, name) in shots.iter().zip(["plain", "fires"]) {
            shot.save(format!("{out}/step_edge_{name}.png")).expect("write png");
        }
    }
    let brightness = |shot: &image::RgbaImage, at: Vec3| {
        let [r, g, b, _] = probe(&rig, shot, camera, at).expect("the point is in the frame");
        r + g + b
    };
    // A quarter of a block in from the edge, which a fire six blocks off
    // faked to six tenths; and two blocks in, which the walk always got.
    let (edge, inside) = (Vec3::new(8.5, 5.0, 3.75), Vec3::new(8.5, 5.0, 2.0));
    let loss = |at: Vec3| 1.0 - brightness(&shots[1], at) / brightness(&shots[0], at);
    let (at_edge, within) = (loss(edge), loss(inside));
    println!("the fires' shadows take {:.0}% of the light at the step's edge and {:.0}% two blocks in", at_edge * 100.0, within * 100.0);
    assert!(within > 0.2, "the step's top two blocks in kept {:.0}% of its light; the scene no longer has a fire under it", (1.0 - within) * 100.0);
    assert!(
        at_edge > within * 0.6,
        "the step's edge kept {:.0}% of the glowstone's light where two blocks in kept {:.0}%: \
         a fire behind the face's plane lit the strip along its edge",
        (1.0 - at_edge) * 100.0,
        (1.0 - within) * 100.0
    );
}

/// The walk to the gallery's glowstone, on the CPU, over the snowfield's
/// top: `#` clear, `.` blocked, four points a cell each way.
#[test]
#[ignore = "a tool: prints the fires' walk over the owner's snowfield"]
fn the_walk_over_the_owners_snowfield() {
    use crate::engine::lamp_shadow::corner_for;
    use primitive_shared::types::{block_layers, block_name, LAYERS_PER_BLOCK};
    let generator = owners_world();
    let centre = ChunkPos::from_global(FEET.0.floor() as i32, FEET.2.floor() as i32).0;
    let chunks = owners_chunks(&generator, centre, 3, false);
    let eye = glam::DVec3::new(f64::from(FEET.0), f64::from(FEET.1 + primitive_shared::geometry::EYE_HEIGHT), f64::from(FEET.2));
    let min = corner_for(eye);
    let volume = crate::engine::lamp_shadow::gather_for(min, crate::engine::shadow::PlantShadows::Trees, |gx, gz, y0, column| match chunks.column(gx, gz) {
        Some(cells) => {
            for (dy, slot) in column.iter_mut().enumerate() {
                *slot = cells.block(y0 + dy as i32);
            }
        }
        None => column.fill(BLOCK_AIR),
    });
    let corner = Vec3::new(min[0] as f32, min[1] as f32, min[2] as f32);
    let lamp = Vec3::new(-5.5, 69.5, 6.5) - corner;
    for z in -12..=-2 {
        for sub_z in 0..4 {
            let mut line = format!("z {:>6.2} ", z as f32 + (sub_z as f32 + 0.5) / 4.0);
            for x in -14..=-1 {
                let cells = chunks.column(x, z).expect("loaded");
                let mut y = 75;
                while y > 60 && cells.block(y) == BLOCK_AIR {
                    y -= 1;
                }
                let top = y as f32 + f32::from(block_layers(cells.block(y))) / f32::from(LAYERS_PER_BLOCK);
                for sub_x in 0..4 {
                    let at = Vec3::new(x as f32 + (sub_x as f32 + 0.5) / 4.0, top + 0.05, z as f32 + (sub_z as f32 + 0.5) / 4.0) - corner;
                    line.push(if volume.ray_is_clear(at, lamp) { '#' } else { '.' });
                }
                line.push('|');
            }
            println!("{line}");
        }
    }
    for z in -12..=-2 {
        let cells = chunks.column(-6, z).expect("loaded");
        println!("  column (-6, {z}): y69 {} ({} layers) y70 {}", block_name(cells.block(69)), block_layers(cells.block(69)), block_name(cells.block(70)));
    }
}
