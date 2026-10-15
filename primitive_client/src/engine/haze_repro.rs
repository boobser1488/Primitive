//! **The heat haze photographed**: a desert at noon and a campfire, each
//! drawn as the game draws it and then read back through the haze pass.
//!
//! ```text
//! GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/shots/haze \
//!     cargo test -p primitive_client --lib haze_repro -- --ignored --nocapture
//! ```
//!
//! "Before" is the frame as drawn; "after" is the same frame bent by the
//! game's own `HazeTarget` with the block the game would hand it for that
//! camera; "changed" marks every pixel that moved. A shimmer is motion, so
//! the stills show its shape and where it reaches -- the horizon band and
//! the column over the fire -- not how it reads in play.
//!
//! **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the
//! crate's own directory, and a relative one lands there.

use super::view_distance_repro::{in_parallel, mesh_world, players_settings, stream_seeded, World};
use crate::logic::chunk_manager::ChunkManager;
use super::*;
use crate::engine::haze::{plume_strength, Haze, HazeTarget};
use crate::engine::sky::Sky;
use glam::DVec3;
use primitive_shared::types::ChunkPos;
use primitive_shared::worldgen::{Biome, Preset, Scale, WorldGen, Zone, SEA_LEVEL};

const SIZE: (u32, u32) = (960, 540);

/// `frame` bent through the haze pass with `haze`'s block for `camera`.
fn bend(device: &wgpu::Device, queue: &wgpu::Queue, frame: &image::RgbaImage, haze: &Haze, camera: &Camera) -> image::RgbaImage {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let depth_format = depth_format();
    let target = HazeTarget::new(device, format, SIZE, 1, depth_format);
    queue.write_texture(
        wgpu::ImageCopyTexture { texture: &target.texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        frame.as_raw(),
        wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(SIZE.0 * 4), rows_per_image: Some(SIZE.1) },
        wgpu::Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 },
    );
    let origin = camera.position.floor().as_vec3();
    let block = haze.uniform(
        camera.view_proj_about(origin),
        origin,
        camera.eye_from(origin),
        camera.forward(),
        SIZE.0 as f32 / SIZE.1 as f32,
        1.0,
    );
    target.write(queue, &block);
    let out = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("haze repro out"),
        size: wgpu::Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let depth = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("haze repro depth"),
        size: wgpu::Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: depth_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let out_view = out.create_view(&wgpu::TextureViewDescriptor::default());
    let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("haze repro readback"),
        size: u64::from(SIZE.0 * 4 * SIZE.1),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("haze repro") });
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("haze repro pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &out_view,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth_view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        target.draw(&mut pass);
    }
    encoder.copy_texture_to_buffer(
        wgpu::ImageCopyTexture { texture: &out, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::ImageCopyBuffer {
            buffer: &readback,
            layout: wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(SIZE.0 * 4), rows_per_image: Some(SIZE.1) },
        },
        wgpu::Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 },
    );
    queue.submit(Some(encoder.finish()));
    let slice = readback.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::Maintain::Wait);
    let bytes = slice.get_mapped_range().to_vec();
    image::RgbaImage::from_raw(SIZE.0, SIZE.1, bytes).expect("a frame")
}

/// Every pixel that moved, in red over the frame darkened, and how many.
fn moved(before: &image::RgbaImage, after: &image::RgbaImage) -> (u32, image::RgbaImage) {
    let mut count = 0;
    let mut mask = before.clone();
    for (x, y, pixel) in mask.enumerate_pixels_mut() {
        let a = after.get_pixel(x, y);
        let b = before.get_pixel(x, y);
        let delta = (0..3).map(|c| (i32::from(a[c]) - i32::from(b[c])).abs()).max().unwrap_or(0);
        if delta > 2 {
            count += 1;
            *pixel = image::Rgba([255, 40, 40, 255]);
        } else {
            *pixel = image::Rgba([b[0] / 3, b[1] / 3, b[2] / 3, 255]);
        }
    }
    (count, mask)
}

/// A desert column well inside a desert, above the sea, near the dry
/// belt's zero -- where `plants_repro` finds its cacti.
fn desert(generator: &WorldGen) -> Option<(i32, i32)> {
    for gz in (-3000..3000).step_by(128) {
        for gx in (-3000..3000).step_by(128) {
            let inside = [(0, 0), (40, 0), (-40, 0), (0, 40), (0, -40)]
                .iter()
                .all(|(ox, oz)| generator.biome_at(gx + ox, gz + oz) == Biome::Desert);
            if inside && generator.height_at(gx, gz) > SEA_LEVEL + 2 {
                return Some((gx, gz));
            }
        }
    }
    None
}

/// `view_distance_repro::stream_seeded` for a generator that is not made
/// from a seed alone (a dry belt on a planet).
fn stream_with(generator: WorldGen, centre: ChunkPos, radius: i32) -> World {
    let probe = ChunkManager::new(radius);
    let mut positions = Vec::new();
    for dz in -radius..=radius {
        for dx in -radius..=radius {
            if probe.inside(dx, dz) {
                positions.push(ChunkPos::new(centre.x + dx, centre.z + dz));
            }
        }
    }
    let generated = in_parallel(&positions, |&pos| generator.generate_chunk(pos));
    let isolated = in_parallel(&generated, |chunk| primitive_shared::lighting::compute_isolated(&chunk.blocks));
    let mut chunks = ChunkManager::new(radius);
    for chunk in generated {
        chunks.insert(chunk);
    }
    let mut light = primitive_shared::lighting::LightMap::new();
    for (pos, data) in positions.iter().zip(isolated) {
        light.insert_precomputed(&chunks, *pos, data);
    }
    World { generator, chunks, light, positions }
}

#[test]
#[ignore = "a tool: needs a GPU; photographs the haze over a desert and over a fire"]
fn the_haze_over_a_desert_and_over_a_fire() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let mut settings = players_settings();
    settings.render_distance_chunks = 6;
    settings.msaa = 1;
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let layers = textures.face_layers();
    let source = include_str!("shader.wgsl");
    let shoot = |meshes: &[(ChunkPos, crate::engine::mesh::MeshBuffers)], sky: &Sky, camera: &Camera| {
        super::offscreen_repro::draw_scene(device, queue, &textures, &settings, camera, sky, meshes, SIZE, source, None, None, false, 1)
    };
    let camera_at = |eye: DVec3, yaw: f32, pitch: f32| {
        let mut camera = Camera::new(eye, SIZE.0 as f32 / SIZE.1 as f32);
        camera.yaw = yaw.to_radians();
        camera.pitch = pitch.to_radians();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        camera
    };

    // ---- a desert at noon, the air at 38 degrees ----
    let dry = WorldGen::with_scale(1337, Preset::Normal, Zone::DryBelt, Scale::Planet);
    let (dx, dz) = desert(&dry).expect("no desert near the dry belt's zero");
    let centre = ChunkPos::from_global(dx, dz).0;
    let world = stream_with(dry, centre, settings.render_distance_chunks);
    let meshes = mesh_world(&world, &layers, &settings, centre, true).meshes;
    let ground = world.generator.height_at(dx, dz).max(SEA_LEVEL) as f64;
    let camera = camera_at(DVec3::new(f64::from(dx) + 0.5, ground + 2.62, f64::from(dz) + 0.5), 30.0, -4.0);
    let noon = Sky::new(0.5, 900.0);
    let heat = crate::engine::haze::ground_heat(38.0, 1.0, noon.sun_intensity(), 0.0, 0.0);
    let haze = Haze { ground: heat, ..Haze::default() };
    let before = shoot(&meshes, &noon, &camera);
    let after = bend(device, queue, &before, &haze, &camera);
    let (count, mask) = moved(&before, &after);
    println!(
        "desert at ({dx}, {dz}): ground heat {heat:.2}, {:.1}% of the frame moved",
        count as f32 * 100.0 / (SIZE.0 * SIZE.1) as f32
    );
    assert!(count > 0, "a desert at noon did not shimmer");
    before.save(format!("{out}/desert_before.png")).expect("write png");
    after.save(format!("{out}/desert_after.png")).expect("write png");
    mask.save(format!("{out}/desert_moved.png")).expect("write png");

    // ---- a campfire four blocks ahead, in the spawn's meadow ----
    let seed = 32;
    let (sx, sz) = WorldGen::new(seed).spawn_column();
    let centre = ChunkPos::from_global(sx, sz).0;
    let mut world = stream_seeded(seed, centre, 3);
    let top = world.generator.height_at(sx, sz).max(SEA_LEVEL);
    let fire = (sx + 4, top + 1, sz);
    let fire_chunk = ChunkPos::from_global(fire.0, fire.2).0;
    let mut chunk = world.chunks.get(fire_chunk).expect("the fire's chunk").clone();
    let (lx, lz) = (fire.0.rem_euclid(16) as usize, fire.2.rem_euclid(16) as usize);
    chunk.set(lx, fire.1 as usize, lz, primitive_shared::types::BLOCK_CAMPFIRE_LIT);
    for y in (fire.1 + 1)..(fire.1 + 6) {
        chunk.set(lx, y as usize, lz, primitive_shared::types::BLOCK_AIR);
    }
    world.chunks.insert(chunk);
    let mut settings_near = settings.clone();
    settings_near.render_distance_chunks = 3;
    let meshes = mesh_world(&world, &layers, &settings_near, centre, true).meshes;
    let ground = world.generator.height_at(sx, sz).max(SEA_LEVEL) as f64;
    let eye = DVec3::new(f64::from(sx) + 0.5, ground + 2.62, f64::from(sz) + 0.5);
    // Looking along +x at the fire, a little down.
    let camera = camera_at(eye, 0.0, -12.0);
    let evening = Sky::new(0.3, 900.0);
    let air = crate::engine::haze::plume_sight(fire);
    let mut haze = Haze::default();
    haze.add_plume(crate::engine::haze::plume_base(fire), plume_strength((air - eye).length() as f32));
    let before = shoot(&meshes, &evening, &camera);
    let after = bend(device, queue, &before, &haze, &camera);
    let (count, mask) = moved(&before, &after);
    println!(
        "campfire at {fire:?}: {:.1}% of the frame moved",
        count as f32 * 100.0 / (SIZE.0 * SIZE.1) as f32
    );
    assert!(count > 0, "the air over a campfire did not shimmer");
    before.save(format!("{out}/fire_before.png")).expect("write png");
    after.save(format!("{out}/fire_after.png")).expect("write png");
    mask.save(format!("{out}/fire_moved.png")).expect("write png");

    // Nothing hot is nothing moved: the pass with an empty block is the
    // frame as it was, to the byte.
    let still = bend(device, queue, &before, &Haze::default(), &camera);
    assert_eq!(moved(&before, &still).0, 0, "an empty haze moved pixels");
}

/// **The shimmer over a campfire, from where the player who reported it
/// stood**: close, looking down at the stones, at a field of view of
/// ninety -- and from the side, a few blocks off, for the column it is
/// meant to be. "Before" is the frame as drawn, "after" the same frame
/// through the game's own haze pass with the block the game would hand it,
/// "moved" every pixel that changed.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Documents/primitive-fire/haze \
///     cargo test -p primitive_client --lib the_haze_over_a_campfire_from_the_players_seat -- --ignored --nocapture
/// ```
///
/// Written for the report "марево от костра слишком сильное ... сдвигает
/// части модели костра".
#[test]
#[ignore = "a tool: needs a GPU; photographs the haze over a campfire from above and from the side"]
fn the_haze_over_a_campfire_from_the_players_seat() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let mut settings = players_settings();
    settings.msaa = 1;
    settings.fov_degrees = 90.0;
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let meadow = super::fire_repro::Meadow::default();
    let fire = (8, 3, 8);
    meadow.put(fire, primitive_shared::types::BLOCK_CAMPFIRE_LIT);
    // A post of logs two blocks behind the fire, so the column has
    // something with edges to bend.
    for y in 3..7 {
        meadow.put((8, y, 5), primitive_shared::types::BLOCK_LOG);
    }
    let meshes = meadow.meshes(&textures);
    let shader = include_str!("shader.wgsl").replace("\r\n", "\n");
    let evening = Sky::new(0.3, 900.0);
    // The game's own sum (`lib.rs`): faded with distance, scaled by the
    // size of the fire the block says.
    let air = crate::engine::haze::plume_sight(fire);
    let heat = primitive_shared::campfire::flame_of(meadow.get(fire.0, fire.1, fire.2)).map_or(1.0, |flame| flame.heat());
    // Standing at a fire the eye is a block and a half over its stones;
    // these are where it stands while somebody tends one.
    let seats: [(&str, DVec3, f32, f32); 4] = [
        ("above", DVec3::new(8.5, 5.3, 9.9), -90.0, -62.0),
        ("tending", DVec3::new(8.5, 5.2, 10.8), -90.0, -42.0),
        ("beside", DVec3::new(8.5, 5.0, 11.8), -90.0, -28.0),
        ("side", DVec3::new(8.5, 4.6, 12.5), -90.0, -12.0),
    ];
    for (seat, eye, yaw, pitch) in seats {
        let mut camera = Camera::new(eye, SIZE.0 as f32 / SIZE.1 as f32);
        camera.yaw = yaw.to_radians();
        camera.pitch = pitch.to_radians();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let before = super::offscreen_repro::draw_scene(
            device, queue, &textures, &settings, &camera, &evening, &meshes, SIZE, &shader, None, None, false, 1,
        );
        let mut haze = Haze::default();
        haze.add_plume(crate::engine::haze::plume_base(fire), plume_strength((air - eye).length() as f32) * heat);
        let after = bend(device, queue, &before, &haze, &camera);
        let (count, mask) = moved(&before, &after);
        // How far the picture of the fire's own block moved: the pixels
        // inside its outline on the screen that changed.
        println!("{seat}: {:.2}% of the frame moved", count as f32 * 100.0 / (SIZE.0 * SIZE.1) as f32);
        before.save(format!("{out}/campfire_{seat}_before.png")).expect("write png");
        after.save(format!("{out}/campfire_{seat}_after.png")).expect("write png");
        mask.save(format!("{out}/campfire_{seat}_moved.png")).expect("write png");
    }
}
