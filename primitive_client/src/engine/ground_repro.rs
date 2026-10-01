//! **The ground's own variation, held to the world** -- `ground_variation` in
//! shader.wgsl, drawn through the real terrain pipeline (`draw_scene`).
//!
//! ```text
//! GPU_REPRO_DIR=C:/absolute/dir cargo test -p primitive_client --lib ground_repro -- --nocapture
//! ```
//!
//! The variation is a field over the world -- lush and dry patches, clover,
//! thin turf, the ground's small mottle -- worked out per fragment from where
//! the fragment is. Everything that can go wrong with it goes wrong in the
//! *where*, and none of it can be caught by checking the arithmetic against
//! itself on a CPU, so these draw a flat meadow and read the pixels:
//!
//! * **It belongs to the world, not to the frame.** The position a fragment
//!   knows is relative to the render origin, and the origin can be forty
//!   million blocks out (the planet). Put back as a float, forty million keeps
//!   four blocks of precision, and the field comes out in steps -- or, with the
//!   origin forgotten, crawls across the ground every time the player walks far
//!   enough to move it. So the same meadow is drawn at block 2 560 and at block
//!   40 000 000, which are the same place in the field's period
//!   (`GROUND_PERIOD`), and the two pictures must be one; and a third time
//!   sixteen blocks over, which must not be, or the field was never there.
//! * **It is one field across the seams.** A chunk is a draw of its own with
//!   its own offset, and a merged rectangle is up to thirty-one blocks of one
//!   quad. Drawn with the picture and the blocks' own shade taken out, the
//!   ground is nothing but the field and the light, and no step between two
//!   neighbouring pixels may be bigger than the field's own slope can make --
//!   at a chunk's edge or anywhere. The blocks' own shade, which is a hash a
//!   block and so a step at every block's edge, is drawn the same way as the
//!   control: the same reading must find *its* seams, or it finds nothing.
//!
//! **Give `GPU_REPRO_DIR` an absolute directory** to keep the pictures.

use super::*;
use crate::engine::sky::Sky;
use crate::logic::chunk_manager::ChunkManager;
use crate::settings::ClientSettings;
use primitive_shared::lighting::LightMap;
use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_GRASS, BLOCK_STONE, CHUNK_VOLUME};

const SIZE: (u32, u32) = (512, 512);
const SHADER: &str = include_str!("shader.wgsl");

/// Block 2 560, in chunks: the remainder of block 40 000 000 in the field's
/// period of 4 096, so the two are the same place in it.
const NEAR_BASE: i32 = 160;
/// Block 40 000 000, in chunks: the edge of the planet's worlds.
const FAR_BASE: i32 = 2_500_000;

/// Nine chunks of flat meadow, meshed at the origin of the world -- turf on
/// three layers of stone, nothing standing on it -- and handed out at
/// whatever chunk `base` names. Meshed where they are not drawn on purpose:
/// the climate's tint is baked into the vertices by where a chunk was meshed,
/// so meshing each copy where it stands would make the copies differ in a way
/// that has nothing to do with the shader. Only the offset each draw carries
/// says where the ground is, which is exactly what is being tested.
fn meadow(textures: &TextureManager, base: i32) -> Vec<(ChunkPos, crate::engine::mesh::MeshBuffers)> {
    let at = |dx: i32, dz: i32| ChunkPos::new(dx, dz);
    let mut chunks = ChunkManager::new(8);
    for dz in -1..=1 {
        for dx in -1..=1 {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..16 {
                for x in 0..16 {
                    for y in 0..3 {
                        blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
                    }
                    blocks[Chunk::index(x, 3, z)] = BLOCK_GRASS;
                }
            }
            chunks.insert(Chunk { pos: at(dx, dz), blocks });
        }
    }
    let mut light = LightMap::new();
    for dz in -1..=1 {
        for dx in -1..=1 {
            light.load_chunk(&chunks, at(dx, dz));
        }
    }
    let layers = textures.face_layers();
    let mut out = Vec::new();
    for dz in -1..=1 {
        for dx in -1..=1 {
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(at(dx, dz), &chunks, &light);
            let mut mesh = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(
                at(dx, dz),
                &cache,
                &layers,
                &primitive_shared::worldgen::WorldGen::new(0),
                &mut mesh,
            );
            out.push((ChunkPos::new(dx + base, dz + base), mesh));
        }
    }
    out
}

/// The meadow at `base`, seen straight down from sixteen blocks over its
/// middle, through `shader`, with no sky behind it and no shadows on it -- a
/// picture of the ground and nothing that knows where the ground is but the
/// ground's own shader.
fn shot(device: &wgpu::Device, queue: &wgpu::Queue, textures: &TextureManager, base: i32, shader: &str) -> image::RgbaImage {
    let placed = meadow(textures, base);
    let middle = f64::from(base) * 16.0 + 8.5;
    let mut camera = Camera::new(glam::DVec3::new(middle, 20.0, middle), SIZE.0 as f32 / SIZE.1 as f32);
    camera.yaw = 0.0;
    camera.pitch = -1.5;
    camera.fov_y_radians = 90f32.to_radians();
    let settings = ClientSettings {
        msaa: 1,
        shadows: crate::engine::shadow::Mode::Off,
        ..ClientSettings::default()
    };
    super::offscreen_repro::draw_scene(
        device,
        queue,
        textures,
        &settings,
        &camera,
        &Sky::new(0.5, 900.0),
        &placed,
        SIZE,
        shader,
        None,
        Some(wgpu::Color { r: 1.0, g: 0.0, b: 1.0, a: 1.0 }),
        false,
        1,
    )
}

fn keep(picture: &image::RgbaImage, name: &str) {
    if let Ok(dir) = std::env::var("GPU_REPRO_DIR") {
        std::fs::create_dir_all(&dir).expect("output directory");
        picture.save(format!("{dir}/ground_{name}.png")).expect("write png");
    }
}

/// How many pixels of two pictures differ by more than `levels` in any
/// channel.
fn differing(a: &image::RgbaImage, b: &image::RgbaImage, levels: u8) -> usize {
    a.pixels()
        .zip(b.pixels())
        .filter(|(p, q)| (0..3).any(|c| p.0[c].abs_diff(q.0[c]) > levels))
        .count()
}

/// The biggest step in brightness between two neighbouring pixels, across
/// the middle of the picture, in levels of 255.
fn biggest_step(picture: &image::RgbaImage) -> u8 {
    let luma = |x: u32, y: u32| {
        let p = picture.get_pixel(x, y).0;
        ((u32::from(p[0]) * 2126 + u32::from(p[1]) * 7152 + u32::from(p[2]) * 722) / 10_000) as u8
    };
    let (w, h) = picture.dimensions();
    let mut worst = 0;
    for y in h / 8..h * 7 / 8 {
        for x in w / 8..w * 7 / 8 {
            worst = worst.max(luma(x, y).abs_diff(luma(x + 1, y))).max(luma(x, y).abs_diff(luma(x, y + 1)));
        }
    }
    worst
}

#[test]
fn the_grounds_variation_at_forty_million_blocks_is_the_variation_at_the_same_place_in_its_period() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");
    // The blocks' own shade is a hash of the absolute cell, so it is a
    // different shade at the two places by design; it is taken out, and what
    // is left that knows where it is is the ground's variation alone.
    let shader = SHADER.replace("const SKIP_MOTTLE: bool = false;", "const SKIP_MOTTLE: bool = true;");
    let near = shot(device, queue, &textures, NEAR_BASE, &shader);
    let far = shot(device, queue, &textures, FAR_BASE, &shader);
    let over = shot(device, queue, &textures, NEAR_BASE + 1, &shader);
    keep(&near, "at_2560");
    keep(&far, "at_40000000");
    keep(&over, "at_2576");
    let total = (SIZE.0 * SIZE.1) as usize;
    let apart = differing(&near, &far, 1);
    assert!(
        apart * 1000 < total,
        "{apart} of {total} pixels of the meadow at block 40 000 000 differ from the same meadow at 2 560, \
         which is the same place in the field -- the field is not taken from the world exactly"
    );
    let moved = differing(&near, &over, 2);
    assert!(
        moved * 5 > total,
        "only {moved} of {total} pixels changed when the meadow moved sixteen blocks: the field is not on it"
    );
}

#[test]
fn the_grounds_variation_is_one_field_across_the_seams_of_chunks_and_quads() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");
    // The picture taken out, so the ground is the field and the light. The
    // view is straight down over the middle chunk, with the seams on all four
    // sides of it in the frame, and every chunk is a few merged rectangles.
    let bare = SHADER.replace("const SKIP_TEXTURE: bool = false;", "const SKIP_TEXTURE: bool = true;");
    let field = bare.replace("const SKIP_MOTTLE: bool = false;", "const SKIP_MOTTLE: bool = true;");
    let lattice = bare.replace("const GROUND_LOOK: bool = true;", "const GROUND_LOOK: bool = false;");
    let seamless = shot(device, queue, &textures, NEAR_BASE, &field);
    let control = shot(device, queue, &textures, NEAR_BASE, &lattice);
    keep(&seamless, "field_alone");
    keep(&control, "blocks_own_shade");
    let (step, seam) = (biggest_step(&seamless), biggest_step(&control));
    println!("[ground seams] biggest step: the field {step} levels, the blocks' own shade {seam}");
    // The control first: a hash a block is a step at every block's edge, and
    // a reading that cannot see it cannot see a seam in the field either.
    assert!(seam >= 4, "the blocks' own shade steps by {seam} levels at most -- this reading sees no seam at all");
    assert!(
        step <= 2,
        "the ground's variation steps by {step} levels between two pixels: it is not one field across the meadow"
    );
}
