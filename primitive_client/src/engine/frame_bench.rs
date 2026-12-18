//! **Where a frame goes, measured through `render` itself and no window.**
//!
//! ```text
//! cargo test --profile quick -p primitive_client --lib frame_bench -- --ignored --nocapture --test-threads=1
//! ```
//!
//! The owner's rule is that an agent never opens the game, and every other
//! timing tool here (`draw_scene`, `DRAW_SCENE_PASS_TIMING`, the repros)
//! rebuilds the passes beside `render` rather than running it -- so a cost
//! that lives in `render` itself, the culling, the sub-draw lists, the
//! binds, the encode, was measured nowhere but in a window. This runs the
//! real `GraphicsState` (`GraphicsState::headless`): every pass, the GPU's
//! own timestamps (`gpu_timing`), the CPU's encode clock, over a world
//! generated, lit and meshed the way `dispatch_meshing` meshes it, with the
//! settings in `client_settings.toml` beside the repository when there is
//! one -- the owner's own, which is the frame worth making cheaper.
//!
//! It prints, as medians over the measured frames with the spread beside:
//!
//! * `[mesh]` what filling the neighbourhood and building the mesh cost a
//!   chunk on this thread (the game does the build on workers and the fill
//!   on the main thread, `dispatch_meshing`), and what uploading it cost;
//! * `[gpu]` the frame's GPU time and each `gpu_timing::STAGES` slot;
//! * `[cpu]` `render`'s own encode time (`encode_time_last_frame`) -- the
//!   CPU's share of the frame that the renderer owns.
//!
//! The camera stands still and the sun moves at the game's pace, so the
//! shadow picture is retaken on the frames the game would retake it. A
//! still camera is the bench world's seat (CLAUDE.md, "Measuring, not
//! guessing"); `FRAME_BENCH_TURN=<radians a frame>` turns the head instead,
//! which is the frame that re-culls and re-lists every chunk.
//!
//! Switches, all optional: `FRAME_BENCH_AT=<x>,<z>` (default: the oak wood
//! `leaf_distance_repro` photographs), `FRAME_BENCH_FRAMES=<n>` (default
//! 300, of which the first 60 are thrown away as warm-up),
//! `FRAME_BENCH_SIZE=<w>x<h>` (default 1920x1080),
//! `FRAME_BENCH_SHOT=<absolute png>` (the last frame, to see what was timed).
//!
//! **The frames a player walks through, not only the one they stand in**:
//! `FRAME_BENCH_PRESET=ultra` (or any step's name) puts every graphics row on
//! that step whatever the settings file says -- the owner's report is a step,
//! not a file; `FRAME_BENCH_WALK=<blocks a second>` walks the camera east
//! across the loaded world; `FRAME_BENCH_ANIMAL=1` has an animal moving in
//! the world on every frame (`Scene::entities_moved`), which is what retakes
//! the shadow picture for it. `[gpu] worst` is the slowest frame's GPU time,
//! the one a player feels as the jump. `FRAME_BENCH_SHINY=all` prices the
//! block shine (`engine::shine`) at its dearest: every face shining.

use super::*;
use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
use crate::engine::sky::Sky;
use crate::logic::chunk_manager::ChunkManager;
use crate::settings::ClientSettings;
use primitive_shared::lighting::LightMap;
use primitive_shared::worldgen::WorldGen;
use std::time::Instant;

fn env_or<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(default)
}

/// Median and the spread either side of it (the 10th and 90th percentile),
/// which is what a before-and-after on a machine shared with other builds
/// has to carry: one number is a guess at which of the two runs was lucky.
fn summary(values: &mut [f32]) -> String {
    if values.is_empty() {
        return "-".to_string();
    }
    values.sort_by(f32::total_cmp);
    let at = |share: f32| values[((values.len() - 1) as f32 * share).round() as usize];
    format!("{:.3} ({:.3}..{:.3})", at(0.5), at(0.1), at(0.9))
}

fn settings() -> ClientSettings {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../client_settings.toml");
    let mut settings = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| toml::from_str::<ClientSettings>(&text).ok())
        .unwrap_or_default();
    if let Ok(name) = std::env::var("FRAME_BENCH_PRESET") {
        use crate::settings::Preset;
        let preset = Preset::CHOOSABLE
            .into_iter()
            .find(|preset| format!("{preset:?}").eq_ignore_ascii_case(name.trim()))
            .unwrap_or_else(|| panic!("FRAME_BENCH_PRESET={name} is none of {:?}", Preset::CHOOSABLE));
        settings.set_graphics(preset.graphics());
    }
    // The shadow pass taken apart a caster at a time and a texel at a time:
    // which plants go in, and how big the picture is.
    if let Ok(name) = std::env::var("FRAME_BENCH_PLANTS") {
        use crate::engine::shadow::PlantShadows;
        settings.plant_shadows = PlantShadows::ALL
            .into_iter()
            .find(|plants| format!("{plants:?}").eq_ignore_ascii_case(name.trim()))
            .unwrap_or_else(|| panic!("FRAME_BENCH_PLANTS={name} is none of {:?}", PlantShadows::ALL));
    }
    settings.shadow_resolution = env_or("FRAME_BENCH_SHADOW_RESOLUTION", settings.shadow_resolution);
    settings.sanitize();
    settings
}

#[test]
#[ignore = "a measurement: needs a GPU, runs the whole renderer headless for a few hundred frames"]
fn frame_bench() {
    let settings = settings();
    let (width, height) = std::env::var("FRAME_BENCH_SIZE")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
        })
        .unwrap_or((1920u32, 1080u32));
    let frames: usize = env_or("FRAME_BENCH_FRAMES", 300);
    let warm_up = 60.min(frames / 2);
    let turn: f32 = env_or("FRAME_BENCH_TURN", 0.0);
    let walk: f64 = env_or("FRAME_BENCH_WALK", 0.0);
    let animal = std::env::var("FRAME_BENCH_ANIMAL").is_ok_and(|v| v.trim() == "1");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));

    let mut graphics = match pollster::block_on(GraphicsState::headless(
        crate::platform::Size { width, height },
        assets,
        settings.anisotropy,
        settings.msaa,
        settings.lighting,
    )) {
        Ok(graphics) => graphics,
        Err(error) => {
            println!("no GPU to bench on ({error}); skipping");
            return;
        }
    };
    graphics.set_sky_scale(settings.sky_scale);
    graphics.set_ui_scale(settings.ui_scale);
    graphics.set_shadow_resolution(settings.shadow_resolution);
    graphics.set_shadows(settings.shadows);
    graphics.set_shadow_distance(settings.shadow_distance);
    graphics.set_plant_shadows(settings.plant_shadows);
    graphics.set_fire_shadows(settings.fire_shadows);
    graphics.set_heat_haze(crate::engine::opt::heat_haze().map_or(settings.heat_haze, |strength| strength > 0.0));
    graphics.set_sun_effects(crate::engine::opt::sun_effects(settings.sun_effects));
    // The row, or `PRIMITIVE_OPT_BLOCK_SHINE` over it (`opt::block_shine`):
    // the shine's price is a run with it and a run without.
    graphics.set_block_shine(settings.block_shine);
    // Otherwise the Ultra measurement inherits the process default instead
    // of paying for the mirror and the scene copy the game actually uses.
    graphics.set_water_reflections(settings.water_reflections);
    for line in graphics.adapter_lines() {
        println!("[bench] {line}");
    }

    let generator = WorldGen::new(settings.singleplayer_seed);
    let (gx, gz) = std::env::var("FRAME_BENCH_AT")
        .ok()
        .and_then(|v| {
            let (x, z) = v.split_once(',')?;
            Some((x.trim().parse().ok()?, z.trim().parse().ok()?))
        })
        .unwrap_or_else(|| super::leaf_distance_repro::find_wood(&generator));
    let centre = ChunkPos::new(gx.div_euclid(16), gz.div_euclid(16));
    let reach = settings.render_distance_chunks;
    let ground = generator.height_at(gx, gz) as f32 + 1.0;
    println!(
        "[bench] seed {} at {gx},{gz} (ground {ground}), {width}x{height}, render distance {reach}, msaa {}, shadows {:?}, lighting {:?}",
        settings.singleplayer_seed, settings.msaa, settings.shadows, settings.lighting
    );

    // The world, generated on every core: it is the scene, not the thing
    // being measured.
    let mut chunks = ChunkManager::new(reach);
    let ring = |r: i32| {
        (-r..=r)
            .flat_map(move |dz| (-r..=r).map(move |dx| ChunkPos::new(centre.x + dx, centre.z + dz)))
            .collect::<Vec<_>>()
    };
    let positions = ring(reach + 1);
    let generated: Vec<_> = std::thread::scope(|scope| {
        let handles: Vec<_> = positions
            .chunks(positions.len().div_ceil(8))
            .map(|batch| scope.spawn(|| batch.iter().map(|p| generator.generate_chunk(*p)).collect::<Vec<_>>()))
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    for chunk in generated {
        chunks.insert(chunk);
    }
    let mut light = LightMap::new();
    for &pos in &positions {
        light.load_chunk(&chunks, pos);
    }

    // Meshed as `dispatch_meshing` meshes it, with the player standing in
    // the centre chunk: the same detail level, stones, leaves, crowns and
    // blades a chunk at that distance gets in the game.
    let world_days = 15.0;
    let vegetation = crate::Vegetation {
        blades: crate::engine::meadow::Density::default(),
        reach: settings.grass_reach,
        season: Some(primitive_shared::season::Season::at(world_days)),
        year: crate::engine::opt::seasons().then(|| crate::engine::year::YearKey::at(world_days)),
    };
    let mut layers = graphics.textures.face_layers();
    // **`FRAME_BENCH_SHINY=grass|stone|all`: that block's faces shine as ice
    // does** (`engine::shine`), for the shine's price where it is dearest --
    // the ground of the whole loaded world drawn again and marched, where a
    // real world shines on a frozen lake or a few plates. An upper bound, and
    // named as one.
    // `=all` is every terrain layer: every face of every chunk in reach
    // marched, the ceiling no world can reach -- a meadow's tops wear the
    // year's turn of the grass, not the grass's own layer, so `grass` alone
    // prices less than it says.
    if let Some(block) = std::env::var("FRAME_BENCH_SHINY").ok().and_then(|name| match name.trim() {
        "grass" => Some(Some(primitive_shared::types::BLOCK_GRASS)),
        "stone" => Some(Some(primitive_shared::types::BLOCK_STONE)),
        "all" => Some(None),
        _ => None,
    }) {
        let mut table = crate::engine::shine::published();
        let wanted: Vec<u32> = match block {
            Some(block) => [crate::engine::texture::FACE_TOP, crate::engine::texture::FACE_EAST]
                .map(|face| layers.layer_for_face(block, face))
                .to_vec(),
            None => (1..crate::engine::mesh::MAX_TEXTURE_LAYERS).collect(),
        };
        for layer in wanted {
            if !table.iter().any(|(at, _)| *at == layer) {
                table.push((layer, crate::engine::shine::ICE));
            }
        }
        let shiny: Vec<u32> = table.iter().map(|(layer, _)| *layer).collect();
        crate::engine::shine::publish(table);
        layers = layers.shining_for_test(&shiny);
        graphics.rebuild_look();
        println!("[bench] {block:?} shines as ice: {} layers", shiny.len());
    }
    let mut cache = Neighbourhood::default();
    let (mut fill_ms, mut build_ms, mut upload_ms) = (Vec::new(), Vec::new(), Vec::new());
    let mut meshed = 0usize;
    for pos in ring(reach) {
        if !chunks.inside(pos.x - centre.x, pos.z - centre.z) {
            continue;
        }
        let distance = crate::chunk_distance(pos, centre);
        let started = Instant::now();
        cache.fill(pos, &chunks, &light);
        fill_ms.push(started.elapsed().as_secs_f32() * 1000.0);
        let started = Instant::now();
        let skyline = cache.ceiling();
        let level = crate::engine::lod::level_at(distance, crate::engine::lod::band_start(settings.lod_distance_chunks, skyline), 0);
        cache.lay_stones(crate::engine::lod::stones_at(distance, settings.relief_chunks, crate::engine::lod::StoneDetail::Full));
        let see_through = crate::engine::lod::leaves_see_through_at(distance, settings.transparent_leaves_chunks, true);
        cache.draw_leaves_solid(!see_through);
        cache.hollow_crowns(see_through && !crate::engine::lod::crowns_keep_insides_at(distance, true));
        let blades = if level == 0 {
            crate::blades_at(distance, vegetation, crate::engine::meadow::Density::Off)
        } else {
            crate::engine::meadow::Density::Off
        };
        cache.grow_blades(blades);
        if let Some(season) = vegetation.season {
            cache.in_season(season);
        }
        if let Some(key) = vegetation.year {
            cache.in_year(key, &chunks.trunks_near(pos));
        }
        crate::engine::lod::coarsen(&mut cache, level, settings.lod_quality);
        let mut buffers = MeshBuffers::default();
        build_mesh(pos, &cache, &layers, &generator, &mut buffers);
        build_ms.push(started.elapsed().as_secs_f32() * 1000.0);
        let started = Instant::now();
        graphics.set_chunk_mesh(pos, &buffers);
        upload_ms.push(started.elapsed().as_secs_f32() * 1000.0);
        meshed += 1;
    }
    println!(
        "[bench] block shine {}, {} chunks marked to shine",
        if crate::engine::opt::block_shine_drawn() { "drawn" } else { "off" },
        graphics.chunk_meshes.values().filter(|mesh| mesh.shines).count()
    );
    println!(
        "[mesh] {meshed} chunks: fill {} ms, build {} ms, upload {} ms a chunk",
        summary(&mut fill_ms),
        summary(&mut build_ms),
        summary(&mut upload_ms)
    );

    let mut camera = Camera::new(glam::DVec3::new(gx as f64 + 0.5, f64::from(ground) + 1.62, gz as f64 + 0.5), width as f32 / height as f32);
    camera.fov_y_radians = settings.fov_degrees.to_radians();
    camera.yaw = 0.0;
    camera.pitch = -0.05;
    let mut sky = Sky::new(env_or("FRAME_BENCH_TIME", 0.4), 900.0);
    let render_origin = crate::frame::view::render_origin_for(camera.position, Vec3::ZERO);

    let mut gpu_total = Vec::new();
    let mut stages: Vec<Vec<f32>> = vec![Vec::new(); crate::engine::gpu_timing::STAGES.len()];
    let mut encode = Vec::new();
    let mut wall = Vec::new();
    let mut draws = 0;
    let mut culled = 0;
    for frame in 0..frames {
        let began = Instant::now();
        sky.tick(1.0 / 60.0);
        camera.yaw += turn;
        // East across the loaded world at the walk's pace, a sixtieth of a
        // second a frame as the sun is; level, because the bench has no
        // physics -- which only matters to when the picture's margin is
        // crossed, and a level walk crosses it no sooner than a real one.
        camera.position.x += walk / 60.0;
        let mut params = crate::frame::view::frame_params(
            &settings,
            &sky,
            reach,
            chunks.loaded_radius_blocks(),
            true,
            render_origin,
            crate::frame::view::Eye {
                underwater: false,
                water: crate::engine::water::WaterTint::PLAIN,
                overhead: 0.0,
                underground: 0.0,
                smoke: 0.0,
                mist: 0.0,
                health_fraction: 1.0,
                held: None,
            },
        );
        params.render_origin = render_origin;
        if frame + 1 == frames {
            if let Ok(path) = std::env::var("FRAME_BENCH_SHOT") {
                graphics.request_shot(path.into());
            }
        }
        // The animal: a boar's box twelve blocks ahead, trotting across the
        // view at three blocks a second, frame-relative as a mesh is built.
        let trot = (frame as f32 / 60.0 * 3.0) % 24.0 - 12.0;
        let at = (camera.position - render_origin.as_dvec3()).as_vec3() + Vec3::new(trot, -1.6, 12.0);
        let mover = [[at - Vec3::new(0.6, 0.0, 0.4), at + Vec3::new(0.6, 1.0, 0.4)]];
        let target = graphics.acquire_offscreen();
        graphics.render(
            target,
            &camera,
            &params,
            &Scene {
                actor_mesh: None,
                outline_mesh: None,
                figure_shadow_mesh: None,
                figures_moved: false,
                own_figure_moved: false,
                own_figure_shift: 0.0,
                own_figure_casts: false,
                entity_mesh: None,
                entities_moved: animal,
                // Told every frame, as the game tells it (`frame::scene`): a
                // cache never told where the movers are takes no spare.
                mover_boxes: Some(if animal { &mover[..] } else { &[] }),
                own_figure_boxes: None,
                item_mesh: None,
                break_mesh: None,
                track_mesh: None,
                particle_mesh: None,
                particles_behind_water: 0,
                hand_mesh: None,
                arms_mesh: None,
                own_held_mesh: None,
                own_item_mesh: None,
                own_trunk_mesh: None,
                loading: None,
                hotbar: &[],
                ui_changed: false,
            },
        );
        if frame < warm_up {
            continue;
        }
        encode.push(graphics.encode_time_last_frame.as_secs_f32() * 1000.0);
        if let Some(ms) = graphics.gpu_time_last_frame() {
            gpu_total.push(ms);
        }
        if let Some(each) = graphics.gpu_stage_ms_last_frame() {
            for (slot, ms) in each.iter().enumerate() {
                stages[slot].push(*ms);
            }
        }
        draws = graphics.draw_calls_last_frame;
        culled = graphics.chunks_culled_last_frame;
        wall.push(began.elapsed().as_secs_f32() * 1000.0);
    }
    println!(
        "[gpu] frame {} ms over {} frames ({draws} draw calls, {culled} chunks culled)",
        summary(&mut gpu_total),
        frames - warm_up
    );
    for (name, values) in crate::engine::gpu_timing::STAGES.iter().zip(stages.iter_mut()) {
        // The two shadow pictures are retaken on some frames and kept on the
        // rest, so a median over every frame is the median of the frames
        // that did not draw them: their price is the frames that did.
        let mut taken: Vec<f32> = values.iter().copied().filter(|ms| *ms > 0.0).collect();
        let retaken = if matches!(*name, "shadow" | "near" | "spare") {
            format!("   {} ms a retake, on {} of {} frames", summary(&mut taken), taken.len(), values.len())
        } else {
            String::new()
        };
        println!("[gpu]   {name:7} {} ms{retaken}", summary(values));
    }
    let worst = gpu_total.iter().copied().fold(0.0f32, f32::max);
    // Sorted by `summary` above. Four slow frames a second -- the sun's
    // steps at sixty -- are one frame in fifteen: the p95 sees them where
    // the median cannot, and the worst may be one frame of anything.
    let at = |share: f32| gpu_total.get(((gpu_total.len().max(1) - 1) as f32 * share).round() as usize).copied().unwrap_or(0.0);
    println!("[gpu] p95 {:.3} ms, p99 {:.3} ms, worst {worst:.3} ms", at(0.95), at(0.99));
    println!("[cpu] encode {} ms, whole frame (wall, GPU-bound) {} ms", summary(&mut encode), summary(&mut wall));
}
