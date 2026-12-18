//! **A wood at every transparent-leaf distance**, photographed and timed
//! through the real terrain shader.
//!
//! ```text
//! GPU_REPRO_DIR=C:/absolute/dir DRAW_SCENE_PASS_TIMING=40 \
//!     cargo test --release -p primitive_client --lib \
//!     what_a_wood_looks_like_at_every_leaf_distance -- --ignored --nocapture
//! ```
//!
//! Written for "сделай настройку дальности прозрачной листвы". Each variant
//! is one mesh of one patch of an oak wood -- `before`, `solid_everywhere`,
//! `default_6`, `see_through_everywhere` -- seen from the same two eyes at the
//! player's field of view (95) and anisotropy (16):
//!
//! * `floor_*` -- standing on the floor of the wood, eye 1.62 over it, looking
//!   level along it;
//! * `over_*` -- from `LOOKOUT` blocks up, over the crowns, looking across the
//!   wood to its far side, which is where the switch from see-through to solid
//!   happens.
//!
//! With `DRAW_SCENE_PASS_TIMING` set, `draw_scene` also prints what the
//! opaque and the cut-out pass cost on each frame and how many triangles
//! each sent -- the before-and-after numbers in the CHANGELOG are these lines,
//! best of `LEAF_REPRO_ROUNDS` interleaved rounds.
//!
//! **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the crate's
//! own directory, and a relative one lands there.

use super::*;
use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
use crate::engine::sky::Sky;
use crate::logic::chunk_manager::ChunkManager;
use crate::settings::ClientSettings;
use glam::Vec3;
use primitive_shared::lighting::LightMap;
use primitive_shared::worldgen::{Biome, WorldGen};

const SIZE: (u32, u32) = (1280, 720);
/// Chunks either side of the eye's: the player's twenty-four would be three
/// thousand chunks to mesh for a picture whose far half is fog.
const RADIUS: i32 = 10;
/// How far over the wood's floor the second eye is: over an oak's crown,
/// which the first attempt at fourteen blocks was inside.
const LOOKOUT: f32 = 26.0;

/// The middle of the largest, flattest oak wood near the world's zero --
/// `flora_repro::find`, for the same reason: a wood on a slope is a picture
/// of the slope.
pub(super) fn find_wood(generator: &WorldGen) -> (i32, i32) {
    let mut best: Option<((usize, i32), (i32, i32))> = None;
    for gz in (-3000..3000).step_by(128) {
        for gx in (-3000..3000).step_by(128) {
            if generator.biome_at(gx, gz) != Biome::Forest {
                continue;
            }
            let (mut count, mut low, mut high) = (0usize, i32::MAX, i32::MIN);
            for dz in (-96..=96).step_by(16) {
                for dx in (-96..=96).step_by(16) {
                    count += usize::from(generator.biome_at(gx + dx, gz + dz) == Biome::Forest);
                    let h = generator.height_at(gx + dx, gz + dz);
                    (low, high) = (low.min(h), high.max(h));
                }
            }
            let key = (count, -(high - low));
            if best.is_none_or(|(held, _)| key > held) {
                best = Some((key, (gx, gz)));
            }
        }
    }
    best.map(|(_, at)| at).expect("no oak wood within three kilometres")
}

/// How the leaves of each chunk are decided.
#[derive(Clone, Copy)]
enum Leaves {
    /// **The frame before the setting, rebuilt in this binary**: every chunk
    /// meshed with its crowns' insides (a snapshot nobody told, which
    /// `a_chunk_told_its_leaves_are_solid_keeps_only_the_outside_of_its_crowns_and_says_so`
    /// holds byte for byte to the old mesher), and drawn solid past the
    /// renderer's old hidden line at 0.45 of the view distance, measured
    /// from the eye to the chunk's middle as `render` measured it.
    Before,
    /// The setting, in chunks, decided per chunk the way `dispatch_meshing`
    /// decides it for a chunk nobody has meshed yet.
    Setting(i32),
}

fn mesh_patch(
    generator: &WorldGen,
    centre: ChunkPos,
    layers: &crate::engine::texture::FaceLayers,
    leaves: Leaves,
    eye: Vec3,
) -> Vec<(ChunkPos, MeshBuffers)> {
    let ring = |reach: i32| {
        (-reach..=reach)
            .flat_map(move |dz| (-reach..=reach).map(move |dx| ChunkPos::new(centre.x + dx, centre.z + dz)))
            .collect::<Vec<_>>()
    };
    let mut chunks = ChunkManager::new(RADIUS + 2);
    for pos in ring(RADIUS + 1) {
        chunks.insert(generator.generate_chunk(pos));
    }
    let mut light = LightMap::new();
    for pos in ring(RADIUS + 1) {
        light.load_chunk(&chunks, pos);
    }
    let mut cache = Neighbourhood::default();
    ring(RADIUS)
        .into_iter()
        .map(|pos| {
            let mut buffers = MeshBuffers::default();
            cache.fill(pos, &chunks, &light);
            let dx = (pos.x - centre.x) as f32;
            let dz = (pos.z - centre.z) as f32;
            if let Leaves::Setting(chunks) = leaves {
                let see_through = crate::engine::lod::leaves_see_through_at((dx * dx + dz * dz).sqrt(), chunks, true);
                cache.draw_leaves_solid(!see_through);
            }
            build_mesh(pos, &cache, layers, generator, &mut buffers);
            if let Leaves::Before = leaves {
                let view = (RADIUS * 16) as f32;
                let mx = (pos.x as f32 + 0.5) * 16.0 - eye.x;
                let mz = (pos.z as f32 + 0.5) * 16.0 - eye.z;
                buffers.leaves_solid = mx * mx + mz * mz > (view * 0.45).powi(2);
            }
            (pos, buffers)
        })
        .collect()
}

#[test]
#[ignore = "a tool: needs a GPU; photographs and times a wood at each leaf distance"]
fn what_a_wood_looks_like_at_every_leaf_distance() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let base = {
        let mut settings = ClientSettings {
            anisotropy: 16,
            fov_degrees: 95.0,
            render_distance_chunks: RADIUS,
            ..ClientSettings::default()
        };
        settings.sanitize();
        settings
    };
    let textures = TextureManager::load(device, queue, assets, base.anisotropy).expect("textures load");
    let generator = WorldGen::new(1337);
    let (gx, gz) = find_wood(&generator);
    let centre = ChunkPos::new(gx.div_euclid(16), gz.div_euclid(16));
    let ground = generator.height_at(gx, gz) as f32 + 1.0;
    println!("oak wood at {gx}, {gz}, ground {ground}");
    let sky = Sky::new(0.32, 900.0);

    let everywhere = crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE;
    let variants = [
        ("before", Leaves::Before),
        ("solid_everywhere", Leaves::Setting(0)),
        ("default_6", Leaves::Setting(6)),
        ("see_through_everywhere", Leaves::Setting(everywhere)),
    ];
    let floor_eye = Vec3::new(gx as f32 + 0.5, ground + 1.62, gz as f32 + 0.5);
    // Rounds, interleaved: every variant once per round, so a slow stretch
    // of the machine lands on all four rather than on whichever was being
    // timed then. Pictures in the first round only.
    let rounds: usize = std::env::var("LEAF_REPRO_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    for (round, (name, leaves)) in (0..rounds).flat_map(|r| variants.iter().map(move |v| (r, *v))) {
        let settings = ClientSettings { transparent_leaves_chunks: everywhere, ..base.clone() };
        let meshes = mesh_patch(&generator, centre, &textures.face_layers(), leaves, floor_eye);
        let (mut leaf, mut leaf_cut) = (0u32, 0u32);
        for (_, mesh) in &meshes {
            let n = (mesh.leaf_end - mesh.solid_index_count) / 3;
            leaf += n;
            if !mesh.leaves_solid {
                leaf_cut += n;
            }
        }
        println!("round {round} {name}: {leaf} leaf triangles, {leaf_cut} of them cut out, {} solid", leaf - leaf_cut);
        for (view, eye, pitch) in [
            ("floor", floor_eye, 0.02f32),
            ("over", Vec3::new(gx as f32 + 0.5, ground + LOOKOUT, gz as f32 + 0.5), -0.2),
        ] {
            let mut camera = Camera::new(eye.as_dvec3(), SIZE.0 as f32 / SIZE.1 as f32);
            camera.yaw = 0.0;
            camera.pitch = pitch;
            camera.fov_y_radians = settings.fov_degrees.to_radians();
            println!("{view}_{name}:");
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
            if round == 0 {
                let path = format!("{out}/{view}_{name}.png");
                picture.save(&path).expect("write picture");
                println!("  {path}");
            }
        }
    }
}

/// **What ULTRA's cut-out pass is made of in a wood, and what the crowns'
/// insides line takes out of it**, timed and photographed through the real
/// terrain shader.
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir DRAW_SCENE_PASS_TIMING=40 \
///     cargo test --release -p primitive_client --lib \
///     what_the_cut_out_pass_is_made_of_at_ultra -- --ignored --nocapture
/// ```
///
/// Written for "листва очень не оптимизирована". The owner's ULTRA wood sent
/// 1.68 million triangles through the cut-out pass, and this says which. (The
/// pass turned out to be mostly fragments all the same -- see
/// `lod::CROWN_INSIDES_CHUNKS` for the ablations -- so the triangle lines
/// say what geometry is there, and the timings what it costs.) One patch of the oak wood, sixteen chunks either side,
/// meshed per chunk the way `dispatch_meshing` meshes it at ULTRA -- leaves
/// see-through everywhere, stones and plant shapes to eight chunks -- and then
/// once per thing that could be taken away, so the triangle lines name the
/// share of each:
///
/// * `ultra_before` -- every crown with its inside (the frame before the line);
/// * `ultra_after` -- insides only inside `lod::CROWN_INSIDES_CHUNKS`;
/// * `no_relief` -- `ultra_before` with flat stones and crossed plants
///   everywhere, which is the share of the stones and the plant shapes.
///
/// Wall-clock pass times with `DRAW_SCENE_PASS_TIMING`, best of
/// `LEAF_REPRO_ROUNDS` interleaved rounds, at the owner's 1920x1080 and four
/// samples; `diff` counts the pixels the after picture differs from the
/// before by more than a rounding.
#[test]
#[ignore = "a tool: needs a GPU; times the cut-out pass of an ULTRA wood"]
fn what_the_cut_out_pass_is_made_of_at_ultra() {
    use crate::engine::lod::{crowns_keep_insides_at, stones_at, StoneDetail};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    const REACH: i32 = 16;
    const ULTRA_SIZE: (u32, u32) = (1920, 1080);
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = {
        let mut settings = ClientSettings {
            anisotropy: 16,
            fov_degrees: 95.0,
            render_distance_chunks: REACH,
            transparent_leaves_chunks: crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE,
            ..ClientSettings::default()
        };
        settings.sanitize();
        settings
    };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let layers = textures.face_layers();
    let generator = WorldGen::new(1337);
    let (gx, gz) = find_wood(&generator);
    let centre = ChunkPos::new(gx.div_euclid(16), gz.div_euclid(16));
    let ground = generator.height_at(gx, gz) as f32 + 1.0;
    println!("oak wood at {gx}, {gz}, ground {ground}");
    let sky = Sky::new(0.32, 900.0);

    let ring = |reach: i32| {
        (-reach..=reach)
            .flat_map(move |dz| (-reach..=reach).map(move |dx| ChunkPos::new(centre.x + dx, centre.z + dz)))
            .collect::<Vec<_>>()
    };
    let mut chunks = ChunkManager::new(REACH + 2);
    for pos in ring(REACH + 1) {
        chunks.insert(generator.generate_chunk(pos));
    }
    let mut light = LightMap::new();
    for pos in ring(REACH + 1) {
        light.load_chunk(&chunks, pos);
    }
    // (name, keeps every inside, relief line in chunks)
    let variants: [(&str, bool, i32); 3] = [("ultra_before", true, 8), ("ultra_after", false, 8), ("no_relief", true, 0)];
    let mut meshed: Vec<Vec<(ChunkPos, MeshBuffers)>> = Vec::new();
    for (name, all_insides, relief) in variants {
        let mut cache = Neighbourhood::default();
        let (mut leaves, mut sprites) = ([0u32; 3], [0u32; 3]);
        let meshes: Vec<(ChunkPos, MeshBuffers)> = ring(REACH)
            .into_iter()
            .map(|pos| {
                let mut buffers = MeshBuffers::default();
                cache.fill(pos, &chunks, &light);
                let dx = (pos.x - centre.x) as f32;
                let dz = (pos.z - centre.z) as f32;
                let distance = (dx * dx + dz * dz).sqrt();
                cache.lay_stones(stones_at(distance, relief, StoneDetail::Full));
                cache.hollow_crowns(!all_insides && !crowns_keep_insides_at(distance, true));
                build_mesh(pos, &cache, &layers, &generator, &mut buffers);
                let band = if distance < 4.0 { 0 } else if distance < 8.0 { 1 } else { 2 };
                leaves[band] += (buffers.leaf_end - buffers.solid_index_count) / 3;
                sprites[band] += (buffers.sprite_end - buffers.leaf_end) / 3;
                (pos, buffers)
            })
            .collect();
        println!(
            "[cut-out] {name:13} leaves {:>7} ({} / {} / {} within 4 / 4-8 / past 8 chunks), \
             sprites {:>7} ({} / {} / {})",
            leaves.iter().sum::<u32>(),
            leaves[0],
            leaves[1],
            leaves[2],
            sprites.iter().sum::<u32>(),
            sprites[0],
            sprites[1],
            sprites[2],
        );
        meshed.push(meshes);
    }

    let floor_eye = Vec3::new(gx as f32 + 0.5, ground + 1.62, gz as f32 + 0.5);
    let views = [
        ("floor", floor_eye, 0.02f32),
        ("up", floor_eye, 0.45),
        ("over", Vec3::new(gx as f32 + 0.5, ground + LOOKOUT, gz as f32 + 0.5), -0.2),
    ];
    let rounds: usize = std::env::var("LEAF_REPRO_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let mut pictures: std::collections::HashMap<(usize, usize), image::RgbaImage> = Default::default();
    for round in 0..rounds {
        for (v, (view, eye, pitch)) in views.iter().enumerate() {
            for (m, (name, _, _)) in variants.iter().enumerate() {
                let mut camera = Camera::new(eye.as_dvec3(), ULTRA_SIZE.0 as f32 / ULTRA_SIZE.1 as f32);
                camera.yaw = 0.0;
                camera.pitch = *pitch;
                camera.fov_y_radians = settings.fov_degrees.to_radians();
                println!("round {round} {view}_{name}:");
                let picture = super::offscreen_repro::draw_scene(
                    device,
                    queue,
                    &textures,
                    &settings,
                    &camera,
                    &sky,
                    &meshed[m],
                    ULTRA_SIZE,
                    include_str!("shader.wgsl"),
                    None,
                    None,
                    false,
                    // Four, not the owner's eight: the offscreen target is
                    // `Rgba8UnormSrgb`, which WebGPU only promises at one and
                    // four, and the swapchain's eight is a format feature this
                    // tool does not ask for. The pass was measured at 9% over
                    // one sample at eight, so four is most of the way there.
                    4,
                );
                if round == 0 {
                    let path = format!("{out}/ultra_{view}_{name}.png");
                    picture.save(&path).expect("write picture");
                    println!("  {path}");
                    pictures.insert((v, m), picture);
                }
            }
        }
    }
    for (v, (view, _, _)) in views.iter().enumerate() {
        let (Some(before), Some(after)) = (pictures.get(&(v, 0)), pictures.get(&(v, 1))) else { continue };
        let differ = before
            .pixels()
            .zip(after.pixels())
            .filter(|(a, b)| a.0.iter().zip(b.0.iter()).any(|(x, y)| x.abs_diff(*y) > 2))
            .count();
        println!(
            "[diff] {view}: the after picture differs from the before in {differ} of {} pixels",
            before.width() * before.height()
        );
    }
}

/// **A canopy shaded over its own depth is the canopy drawn in one go**
/// (`opt::cutout_prepass`).
///
/// The prepass is only a saving if it is invisible, and it has one way to
/// be visible: the shading draw passes where its depth is `LessEqual` to
/// what the depth draw laid down, so if the two draws put a fragment at
/// different depths -- a compiler contracting the same arithmetic two ways
/// for two pipelines -- the leaf behind is shaded instead, or nothing is,
/// and the crown has holes in it. `@invariant` on the clip position is what
/// rules that out; this is what checks it, on a real wood looked up into
/// from its floor, where every pixel is several leaf faces deep.
///
/// The few pixels allowed are the cut-out's own ties: two faces at exactly
/// one depth (a picked apple beside its leaf), where the one-go draw keeps
/// the first drawn and the shading draw the last.
#[test]
fn a_canopy_shaded_over_its_own_depth_is_the_canopy_drawn_in_one_go() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = {
        let mut settings = ClientSettings { anisotropy: 16, fov_degrees: 95.0, render_distance_chunks: 2, ..ClientSettings::default() };
        settings.sanitize();
        settings
    };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let generator = WorldGen::new(1337);
    // The oak wood `find_wood` finds for this seed, written down rather
    // than searched for: the search is three thousand blocks of biome
    // lookups, and this runs with every test.
    let (gx, gz): (i32, i32) = (-2872, 968);
    let centre = ChunkPos::new(gx.div_euclid(16), gz.div_euclid(16));
    let ring: Vec<ChunkPos> = (-2..=2).flat_map(|dz| (-2..=2).map(move |dx| ChunkPos::new(centre.x + dx, centre.z + dz))).collect();
    let mut chunks = ChunkManager::new(4);
    for pos in &ring {
        chunks.insert(generator.generate_chunk(*pos));
    }
    let mut light = LightMap::new();
    for pos in &ring {
        light.load_chunk(&chunks, *pos);
    }
    let mut cache = Neighbourhood::default();
    let meshes: Vec<(ChunkPos, MeshBuffers)> = ring
        .iter()
        .filter(|pos| (pos.x - centre.x).abs() <= 1 && (pos.z - centre.z).abs() <= 1)
        .map(|pos| {
            let mut buffers = MeshBuffers::default();
            cache.fill(*pos, &chunks, &light);
            build_mesh(*pos, &cache, &textures.face_layers(), &generator, &mut buffers);
            (*pos, buffers)
        })
        .collect();
    assert!(
        meshes.iter().any(|(_, m)| m.leaf_end > m.solid_index_count + 600),
        "the wood has no canopy here, so this proves nothing"
    );
    let ground = generator.height_at(gx, gz) as f32 + 1.0;
    let mut camera = Camera::new(Vec3::new(gx as f32 + 0.5, ground + 1.62, gz as f32 + 0.5).as_dvec3(), 16.0 / 9.0);
    camera.pitch = 0.6;
    camera.fov_y_radians = settings.fov_degrees.to_radians();
    let sky = Sky::new(0.32, 900.0);
    let draw = |prepass: bool| {
        super::offscreen_repro::CUTOUT_PREPASS_HERE.with(|c| c.set(prepass));
        let picture = super::offscreen_repro::draw_scene(
            device,
            queue,
            &textures,
            &settings,
            &camera,
            &sky,
            &meshes,
            // A width whose rows are a multiple of 256 bytes, which a readback needs.
            (512, 288),
            include_str!("shader.wgsl"),
            None,
            None,
            false,
            4,
        );
        super::offscreen_repro::CUTOUT_PREPASS_HERE.with(|c| c.set(false));
        picture
    };
    let (one_go, two_goes) = (draw(false), draw(true));
    if let Ok(dir) = std::env::var("GPU_REPRO_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        one_go.save(format!("{dir}/one.png")).unwrap();
        two_goes.save(format!("{dir}/two.png")).unwrap();
        let again = draw(false);
        let jitter = again.pixels().zip(one_go.pixels())
            .filter(|(a,b)| a.0.iter().zip(b.0.iter()).any(|(x,y)| x.abs_diff(*y) > 2)).count();
        println!("repeat single-pass moved {jitter} pixels");
        again.save(format!("{dir}/again.png")).unwrap();
    }
    let differ = one_go
        .pixels()
        .zip(two_goes.pixels())
        .filter(|(a, b)| a.0.iter().zip(b.0.iter()).any(|(x, y)| x.abs_diff(*y) > 2))
        .count();
    let total = (one_go.width() * one_go.height()) as usize;
    println!("the prepass moved {differ} of {total} pixels");
    assert!(differ * 1000 <= total, "the prepass moved {differ} of {total} pixels: the canopy has holes or doubled faces");
}
