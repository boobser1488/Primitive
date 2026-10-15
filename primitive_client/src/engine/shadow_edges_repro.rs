//! **The edges of the shadows, where the player looks at them**: "тени
//! ложатся неправильно. В углах и стыках блоков есть просветы, на траву и
//! растения тени также ложатся ступеньками", and "резкие тени от модели
//! игрока или животного превращаются в лесенку, а не чёткие векторные
//! линии".
//!
//! ```text
//! SHADOW_RES=8192 SHADOW_RADIUS=192 GPU_REPRO_DIR=C:/absolute/dir \
//!     cargo test -p primitive_client --lib what_shadow_edges_look_like -- --ignored --nocapture
//! ```
//!
//! A child of `model_light_repro` for its rig: the terrain, the dropped
//! things, the animals and another player through the real shadowed
//! pipelines in one frame. `SHADOW_RES` and `SHADOW_RADIUS` are the map's
//! side and reach -- the player's own file says 8192 and 192 -- and
//! `SHADOW_MAP_WGSL=<an older shader.wgsl>` draws everything shadowed
//! through it, for a before from the same binary.

use super::*;
use primitive_shared::types::{BLOCK_FERN, BLOCK_FLOWER, BLOCK_TALL_GRASS};

/// A figure turned a third of a right angle off the world's axes, a boar
/// and a deer, all in the sun; an L of stone two high with a step beside
/// it, for the corners and the joins; a bed of grass, flowers and ferns
/// half in a wall's shadow. Each photographed from a few paces off,
/// looking down at where its shadow falls, at half past three and at
/// 13:24, at the Soft step and the Hard one, at 1920x1080, ninety degrees
/// and four samples -- the player's screen. `EDGE_VIEWS=figure,corner`
/// picks views by name.
#[test]
#[ignore = "a tool: needs a GPU; photographs the edges of shadows up close, hard and soft"]
fn what_shadow_edges_look_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    std::env::set_var("PRIMITIVE_POSE_PLAYERS", "1");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let scene = Scene::new(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (1920, 1080), 4);
    rig.plants.set(crate::engine::shadow::PlantShadows::All);
    let wanted = std::env::var("EDGE_VIEWS").ok();
    for (when, t) in [("1530", 15.5f32 / 24.0), ("1324", 13.4 / 24.0)] {
        for (name, at, height) in scene.subjects() {
            if wanted.as_deref().is_some_and(|w| !w.split(',').any(|v| v == name)) {
                continue;
            }
            let (eye, shadow) = beside_the_shadow(at, height, t);
            let built = models(device, &geometry(&textures, &scene.world, &scene.entities, &scene.players, eye, BLOCK_BARREL, true));
            for (mode, hard) in [("soft", false), ("hard", true)] {
                rig.hard.set(hard);
                rig.frame(Look::After, Quality::High, true, &scene.world, &built, (eye, shadow), t);
                rig.read().save(format!("{out}/edge_{name}_{when}_{mode}.png")).expect("write png");
            }
        }
    }
    // From above and well back, so the band where the near picture hands
    // over to the main one (`NEAR_BLEND`, twenty-odd blocks out) crosses the
    // wall's long shadow: a seam there would be a line across it.
    if wanted.as_deref().is_none_or(|w| w.split(',').any(|v| v == "overview")) {
        let built = models(device, &geometry(&textures, &scene.world, &scene.entities, &scene.players, Vec3::ZERO, BLOCK_BARREL, true));
        for (mode, hard) in [("soft", false), ("hard", true)] {
            rig.hard.set(hard);
            let camera = (Vec3::new(8.0, GROUND + 14.0, -16.0), Vec3::new(6.0, GROUND, 14.0));
            rig.frame(Look::After, Quality::High, true, &scene.world, &built, camera, 15.5 / 24.0);
            rig.read().save(format!("{out}/edge_overview_{mode}.png")).expect("write png");
        }
    }
    rig.hard.set(false);
    println!("pictures in {out}");
}

/// **Where the Soft step lets light through that the blocks do not**: the
/// same blocks at the Hard step are the sun walked through the voxel volume
/// cell by cell (`sun_ray` in `shader.wgsl`), which is the blocks' own
/// shadow to the bit, so on a scene of whole blocks and nothing else the
/// Hard frame is the answer and the Soft one is the question. Every pixel
/// the Soft frame lit brighter than the Hard one is painted cyan in a third
/// picture, and every one it darkened red.
///
/// ```text
/// SHADOW_RES=8192 SHADOW_RADIUS=192 GPU_REPRO_DIR=C:/absolute/dir \
///     cargo test -p primitive_client --lib where_soft_shadows_leak -- --ignored --nocapture
/// ```
///
/// The L, the step and the overhang of [`Scene`] from four sides, a little
/// above a standing eye, at noon, at half past two and at four. Prints the
/// count of cyan pixels a frame.
#[test]
#[ignore = "a tool: needs a GPU; paints where Soft shadows are lighter than the blocks cast"]
fn where_soft_shadows_leak() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let scene = Scene::new(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (1920, 1080), 4);
    let nothing = models(device, &Geometry::default());
    let middle = Vec3::new(7.5, GROUND, 2.5);
    let luma = |p: &image::Rgba<u8>| 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]);
    for (when, t) in [("1200", 0.5f32), ("1430", 14.5 / 24.0), ("1600", 16.0 / 24.0)] {
        for (side, from) in [("n", Vec3::new(0.0, 0.0, 1.0)), ("e", Vec3::X), ("s", Vec3::new(0.0, 0.0, -1.0)), ("w", -Vec3::X)] {
            let eye = middle + from * 6.5 + Vec3::Y * 3.2;
            let mut shots = Vec::new();
            for hard in [false, true] {
                rig.hard.set(hard);
                rig.frame(Look::After, Quality::High, true, &scene.world, &nothing, (eye, middle), t);
                shots.push(rig.read());
            }
            let (soft, hard) = (&shots[0], &shots[1]);
            let mut diff = soft.clone();
            let mut leaks = 0usize;
            for (into, (s, h)) in diff.pixels_mut().zip(soft.pixels().zip(hard.pixels())) {
                let d = luma(s) - luma(h);
                if d > 14.0 {
                    *into = image::Rgba([0, 230, 230, 255]);
                    leaks += 1;
                } else if d < -14.0 {
                    *into = image::Rgba([230, 30, 30, 255]);
                }
            }
            soft.save(format!("{out}/leak_{side}_{when}_soft.png")).expect("write png");
            hard.save(format!("{out}/leak_{side}_{when}_hard.png")).expect("write png");
            diff.save(format!("{out}/leak_{side}_{when}_diff.png")).expect("write png");
            println!("{side} {when}: {leaks} pixels lit by Soft that the blocks shade");
        }
    }
    rig.hard.set(false);
    println!("pictures in {out}");
}

/// The brightness of the ground at `point`, 0..255, as `probe` reads it.
fn luma_at(rig: &Rig, shot: &image::RgbaImage, camera: (Vec3, Vec3), point: Vec3) -> f64 {
    let [r, g, b, _] = probe(rig, shot, camera, point).expect("the point is in the frame");
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// **A player and an animal cast a shadow at the Hard step**, on the ground
/// round the player where the sun is walked through the voxel volume.
///
/// The walk knows the blocks and nothing else: an animal or a player is not
/// a cell, so a ray from the ground under one rose past it, found open sky,
/// and the fragment was lit -- the map, which has their boxes, was never
/// asked. Within the volume's thirty-two blocks, which is everywhere a player
/// looks at a shadow, nothing that moves cast anything at the Hard step
/// (`what_shadow_edges_look_like`, the figure and the boar at 15:30). The
/// walk's open sky is now asked of the near picture, which has them.
///
/// Red on the shader before it: `SHADOW_MAP_WGSL=<that shader.wgsl>`.
#[test]
fn a_player_and_a_boar_cast_a_shadow_at_the_hard_step() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    std::env::set_var("PRIMITIVE_POSE_PLAYERS", "1");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let scene = Scene::new(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (960, 540), 1);
    let t = 15.5 / 24.0;
    let sun = crate::engine::sky::Sky::new(t, 900.0).sun_direction();
    let along = Vec3::new(sun.x, 0.0, sun.z).normalize_or_zero();
    let side = Vec3::new(-along.z, 0.0, along.x);
    let cot = (1.0 - sun.y * sun.y).sqrt() / -sun.y;
    for (name, at, middle) in [("player", FIGURE_AT, 1.1f32), ("boar", BOAR_AT, Species::Boar.height() * 0.5)] {
        let camera = beside_the_shadow(at, middle * 2.0, t);
        let built = models(device, &geometry(&textures, &scene.world, &scene.entities, &scene.players, camera.0, BLOCK_BARREL, true));
        rig.hard.set(true);
        rig.frame(Look::After, Quality::High, true, &scene.world, &built, camera, t);
        let shot = rig.read();
        rig.hard.set(false);
        let shade = luma_at(&rig, &shot, camera, at + along * (middle * cot));
        let open = luma_at(&rig, &shot, camera, at + side * 1.6);
        println!("{name}: shadow {shade:.0}, open sand {open:.0}");
        assert!(
            shade < open * 0.8,
            "the {name}'s shadow at the Hard step is {shade:.0} against {open:.0} on open sand -- \
             nothing that moves casts where the voxel walk answers"
        );
    }
}

/// **The foot of a wall is as dark as the shadow it stands in, at the Soft
/// step** -- "в углах и стыках блоков есть просветы".
///
/// The texels under a wall's own footprint hold nothing in the main
/// picture: the beam goes in through the wall's sunlit top, which the
/// casters leave out, and out through its bottom, which the mesher never
/// made. Soft's lookups spread a texel and a half and more, and at the foot
/// of a wall on its shaded side half of them landed there and counted sun --
/// a seam of light along the joint between every wall and the ground, a
/// tenth of a block wide at the player's 8192 and wider at the default. Read
/// from the near picture its texels are a quarter as wide and so is every
/// lookup's reach, and the seam is under a pixel.
///
/// The Hard step walks the volume and is exact here, so it is the answer:
/// the ground a twentieth of a block off the wall's foot must be within a
/// few levels of what Hard draws there.
#[test]
fn the_foot_of_a_wall_is_as_dark_as_its_shadow_at_the_soft_step() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let scene = Scene::new(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (1920, 1080), 1);
    let nothing = models(device, &Geometry::default());
    let t = 16.0 / 24.0;
    // The L's south face, from the south, the sun coming along it.
    let middle = Vec3::new(7.5, GROUND, 2.5);
    let camera = (middle + Vec3::new(0.0, 3.2, -6.5), middle);
    let mut shots = Vec::new();
    for hard in [false, true] {
        rig.hard.set(hard);
        rig.frame(Look::After, Quality::High, true, &scene.world, &nothing, camera, t);
        shots.push(rig.read());
    }
    rig.hard.set(false);
    for x in [5.5f32, 6.5, 7.5] {
        let foot = Vec3::new(x, GROUND, 0.95);
        let (soft, hard) = (luma_at(&rig, &shots[0], camera, foot), luma_at(&rig, &shots[1], camera, foot));
        println!("x {x}: the foot of the wall {soft:.0} soft, {hard:.0} hard");
        assert!(
            soft < hard + 8.0,
            "at x {x} the foot of the wall is {soft:.0} at the Soft step where the blocks shade it to {hard:.0}: \
             a seam of sun along the joint"
        );
    }
}

struct Scene {
    world: World,
    entities: Entities,
    players: RemotePlayers,
}

const FIGURE_AT: Vec3 = Vec3::new(8.5, GROUND, 9.0);
const BOAR_AT: Vec3 = Vec3::new(12.0, GROUND, 8.0);
const DEER_AT: Vec3 = Vec3::new(13.5, GROUND, 11.5);
/// How far the figure is turned off the x axis, in radians: a third of a
/// right angle, so every edge it has throws a diagonal.
const TURNED: f32 = 0.52;

impl Scene {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, textures: &TextureManager) -> Scene {
        let mut extra = Vec::new();
        for y in 4..=5 {
            for x in 5..=7 {
                extra.push((x, y, 1, BLOCK_COBBLESTONE));
            }
            for z in 2..=3 {
                extra.push((5, y, z, BLOCK_COBBLESTONE));
            }
        }
        extra.push((9, 4, 1, BLOCK_STONE));
        extra.push((9, 5, 1, BLOCK_STONE));
        extra.push((10, 4, 1, BLOCK_STONE));
        // An overhang: a roof of three on one post, its underside a ceiling
        // the ground sees and the sun does not.
        extra.push((12, 4, 2, BLOCK_STONE));
        extra.push((12, 5, 2, BLOCK_STONE));
        for x in 11..=13 {
            extra.push((x, 6, 2, BLOCK_STONE));
            extra.push((x, 6, 3, BLOCK_STONE));
        }
        let plants = [BLOCK_TALL_GRASS, BLOCK_FLOWER, BLOCK_FERN];
        for z in 12..=15usize {
            for x in 2..=7usize {
                extra.push((x, 4, z, plants[(x + z) % plants.len()]));
            }
        }
        // Sand everywhere but under the plants: a shadow's edge on grass is
        // lost in the grass's own speckle, and the owner's savanna is sand
        // as often as it is grass.
        for z in 0..16usize {
            for x in 0..16usize {
                if !((2..=7).contains(&x) && (12..=15).contains(&z)) {
                    extra.push((x, 3, z, BLOCK_SAND));
                }
            }
        }
        let world = world_with(device, queue, textures, &extra);
        let animal = |id: u64, species: Species, at: Vec3, yaw: f32| EntityState {
            id,
            x: f64::from(at.x),
            y: f64::from(GROUND + species.height() * 0.5),
            z: f64::from(at.z),
            kind: EntityKind::Animal {
                species,
                yaw,
                hurt: 0.0,
                attitude: primitive_shared::protocol::Attitude::Easy,
                growth: u8::MAX,
                tack: 0,
                glance: 0,
            },
        };
        let states = vec![animal(1, Species::Boar, BOAR_AT, 0.55), animal(2, Species::Deer, DEER_AT, -0.4)];
        let mut entities = Entities::default();
        entities.set_tick_rate(20.0);
        entities.apply_snapshot(1, &states);
        entities.apply_snapshot(2, &states);
        std::thread::sleep(std::time::Duration::from_millis(300));
        let mut players = RemotePlayers::default();
        players.pose_for_a_photograph(FIGURE_AT - Vec3::new(TURNED.cos(), 0.0, TURNED.sin()) * 4.0, TURNED);
        Scene { world, entities, players }
    }

    /// What to look at: a name, where it stands, and how tall it is.
    fn subjects(&self) -> [(&'static str, Vec3, f32); 5] {
        [
            ("figure", FIGURE_AT, 1.8),
            ("boar", BOAR_AT, Species::Boar.height()),
            ("deer", DEER_AT, Species::Deer.height()),
            ("corner", Vec3::new(5.5, GROUND, 1.5), 2.0),
            ("plants", Vec3::new(3.5, GROUND, 13.5), 1.0),
        ]
    }
}

/// An eye a few paces to the side of the shadow `at` throws at hour `t`
/// and above it, looking down at it, as a player standing beside it does;
/// and the point it looks at.
fn beside_the_shadow(at: Vec3, height: f32, t: f32) -> (Vec3, Vec3) {
    let sun = crate::engine::sky::Sky::new(t, 900.0).sun_direction();
    let along = Vec3::new(sun.x, 0.0, sun.z).normalize_or_zero();
    let side = Vec3::new(-along.z, 0.0, along.x);
    let rise = (-sun.y).max(0.05);
    let cot = (1.0 - rise * rise).sqrt() / rise;
    let shadow = at + along * (height * cot * 0.5).min(2.5);
    (shadow + side * 2.4 - along * 0.8 + Vec3::Y * 1.62, shadow)
}
