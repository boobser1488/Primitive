//! **A mine under the sun**: "в углах и у блоков есть полоска света" -- a
//! thin bright line along the edges of a dark tunnel, on the owner's
//! screenshots along the top of a wall, down the corner of a corridor's
//! mouth and round a bush standing in a corner.
//!
//! ```text
//! SHADOW_RES=8192 SHADOW_RADIUS=192 GPU_REPRO_DIR=C:/absolute/dir \
//!     cargo test -p primitive_client --lib what_a_mine_looks_like_in_the_sun -- --ignored --nocapture
//! ```
//!
//! `PRIMITIVE_OPT_HOLLOW_ROCK=1` draws the sun's casters by the rule they had before
//! (`shadow::hollow_rock`), for the before from this binary.
//!
//! **What it was**: the sun's picture held only the faces turned away from
//! the sun, so solid rock was hollow in it -- a beam into the ground through
//! a sunlit top that never comes out into air wrote nothing, and its texel
//! said "sun". The Soft step's lookups from a wall of a tunnel lit through a
//! shaft reached such texels past every edge of the tunnel, and under ground
//! what they let through is a full beam (`sun_sky`) on a wall lit by a few
//! sixteenths of sky. See `shadow::NEAR_SOLID_CASTER_CULL`.
//!
//! A child of `model_light_repro` for its rig: the real shadowed pipelines,
//! the near picture and the Hard step's voxel walk in one binary. The Hard
//! step walks the blocks themselves toward the sun and is exact on a scene
//! of whole blocks, so it is the answer the Soft frame is held to.

use super::*;

/// The top of the stone: the grass of the rig's world is replaced by a slab
/// of stone eight deep, so the mine is under a roof the sun has to go
/// through.
const ROOF: usize = 11;

/// The mine's blocks, in world cells: stone from the grass up to `ROOF`
/// across all nine chunks, a 1x2 corridor along +z at x = 8, a chamber three
/// wide at its south end (so the corridor's mouth is two convex corners),
/// and a shaft up from the chamber to the sky, which is where the sky light
/// -- and so the sun's beam -- comes down into the mine. `bush` puts a
/// leaf block in the chamber's far corner, which is the owner's other
/// photograph: a bush under two stone walls with a pale rim round its top.
fn mine(bush: bool) -> Vec<((i32, i32, i32), BlockId)> {
    let mut placed = Vec::new();
    for z in -16..32 {
        for x in -16..32 {
            for y in 4..=ROOF as i32 {
                placed.push(((x, y, z), BLOCK_STONE));
            }
        }
    }
    let mut carve = |x: i32, y: i32, z: i32| placed.push(((x, y, z), BLOCK_AIR));
    for z in 3..=20 {
        for y in 5..=6 {
            carve(8, y, z);
        }
    }
    for z in 3..=5 {
        for x in 7..=9 {
            for y in 5..=6 {
                carve(x, y, z);
            }
        }
    }
    for y in 7..=ROOF as i32 {
        carve(8, y, 3);
    }
    if bush {
        placed.push(((9, 5, 5), primitive_shared::types::BLOCK_LEAVES));
    }
    placed
}

/// The seats: along the corridor from the chamber, into the corridor's
/// mouth, up into a corner of the chamber, and from inside the corridor
/// back at the chamber.
const SEATS: [(&str, Vec3, Vec3); 4] = [
    ("along", Vec3::new(8.5, 6.55, 3.6), Vec3::new(8.4, 6.0, 14.0)),
    ("mouth", Vec3::new(9.4, 6.55, 3.5), Vec3::new(7.6, 6.2, 7.5)),
    ("corner", Vec3::new(8.5, 6.4, 4.5), Vec3::new(9.95, 6.95, 5.95)),
    ("back", Vec3::new(8.5, 6.55, 9.5), Vec3::new(8.6, 6.0, 3.0)),
];

#[test]
#[ignore = "a tool: needs a GPU; photographs a mine under the sun, soft, hard and unshadowed"]
fn what_a_mine_looks_like_in_the_sun() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 8).expect("textures load");
    let world = world_of(device, queue, &textures, &mine(false), &[]);
    let bushy = world_of(device, queue, &textures, &mine(true), &[]);
    let rig = Rig::new(device, queue, &textures, assets(), (1920, 1080), 1);
    rig.fov.set(95.0);
    let nothing = models(device, &Geometry::default());
    // Looking down into the corner the bush stands in, as the owner did.
    let bush = ("bush", Vec3::new(8.3, 6.7, 3.9), Vec3::new(9.6, 5.8, 5.6));
    for (when, t) in [("1000", 10.0f32 / 24.0), ("1200", 0.5), ("1530", 15.5 / 24.0)] {
        for (name, eye, at) in SEATS.into_iter().chain([bush]) {
            let world = if name == "bush" { &bushy } else { &world };
            let (soft, hard) = soft_and_hard(&rig, world, &nothing, (eye, at), t);
            rig.frame(Look::After, Quality::High, false, world, &nothing, (eye, at), t);
            let plain = rig.read();
            let (diff, lighter, darker, worst) = against_the_blocks(&soft, &hard);
            soft.save(format!("{out}/mine_{name}_{when}_soft.png")).expect("write png");
            hard.save(format!("{out}/mine_{name}_{when}_hard.png")).expect("write png");
            plain.save(format!("{out}/mine_{name}_{when}_off.png")).expect("write png");
            diff.save(format!("{out}/mine_{name}_{when}_diff.png")).expect("write png");
            println!("{name} {when}: {lighter} pixels lit by Soft that the blocks shade (up to {worst:.0} levels), {darker} darkened");
        }
    }
    println!("pictures in {out}");
}

/// **No line of sun along the edges of a tunnel lit through a shaft**, at
/// the Soft step -- "в углах и у блоков есть полоска света".
///
/// The Soft frame of the mine, from down the corridor and from up into the
/// corner of the chamber, at half past three (the sun along the chamber's
/// lit wall) and at ten, against the Hard frame of the same seat: the Hard
/// step walks the blocks toward the sun and is the blocks' own shadow, so a
/// pixel the Soft frame draws brighter is light the blocks do not let in.
/// With the rock hollow in the sun's picture there were a few thousand of
/// them at 1920x1080, every one on an edge -- the top of the lit wall, the
/// corner of the corridor's mouth, the foot of the corridor's wall -- and
/// up to forty levels brighter than the wall beside them.
///
/// Red on the rule before it: `PRIMITIVE_OPT_HOLLOW_ROCK=1`.
#[test]
fn a_tunnel_lit_through_a_shaft_has_no_line_of_sun_along_its_edges() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let textures = TextureManager::load(device, queue, assets(), 8).expect("textures load");
    let world = world_of(device, queue, &textures, &mine(false), &[]);
    let rig = Rig::new(device, queue, &textures, assets(), (1920, 1080), 1);
    rig.fov.set(95.0);
    let nothing = models(device, &Geometry::default());
    let mut report = Vec::new();
    for (when, t) in [("15:30", 15.5f32 / 24.0), ("10:00", 10.0 / 24.0)] {
        for (name, eye, at) in [SEATS[0], SEATS[2]] {
            let (soft, hard) = soft_and_hard(&rig, &world, &nothing, (eye, at), t);
            let (_, lighter, _, _) = against_the_blocks(&soft, &hard);
            println!("{name} at {when}: {lighter} pixels lit by Soft that the blocks shade");
            if lighter > 0 {
                report.push(format!("{name} at {when}: {lighter}"));
            }
        }
    }
    assert!(
        report.is_empty(),
        "pixels of the mine the Soft step lights more than {LIGHTER} levels over what the blocks let in -- \
         a line of sun along the tunnel's edges: {}",
        report.join(", ")
    );
}

/// How many levels brighter than the blocks' own shadow a pixel of the Soft
/// frame may be before it counts as sun the blocks do not let in. The two
/// steps put a true shadow's edge a pixel or so apart, which is a few levels
/// on a dim wall; the line this is about was twenty to forty.
const LIGHTER: f32 = 8.0;

/// The same seat at the Soft step and at the Hard one.
fn soft_and_hard(
    rig: &Rig,
    world: &World,
    nothing: &Models,
    camera: (Vec3, Vec3),
    t: f32,
) -> (image::RgbaImage, image::RgbaImage) {
    let mut shots = Vec::new();
    for hard in [false, true] {
        rig.hard.set(hard);
        rig.frame(Look::After, Quality::High, true, world, nothing, camera, t);
        shots.push(rig.read());
    }
    rig.hard.set(false);
    let hard = shots.pop().expect("two frames");
    (shots.pop().expect("two frames"), hard)
}

/// The Soft frame with every pixel it lights more than [`LIGHTER`] over the
/// Hard one painted cyan and every one it darkens as much painted red, the
/// two counts, and the most levels any pixel is lit over the Hard one.
fn against_the_blocks(soft: &image::RgbaImage, hard: &image::RgbaImage) -> (image::RgbaImage, usize, usize, f32) {
    let luma = |p: &image::Rgba<u8>| 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]);
    let mut diff = soft.clone();
    let (mut lighter, mut darker, mut worst) = (0usize, 0usize, 0.0f32);
    for (into, (s, h)) in diff.pixels_mut().zip(soft.pixels().zip(hard.pixels())) {
        let d = luma(s) - luma(h);
        worst = worst.max(d);
        if d > LIGHTER {
            *into = image::Rgba([0, 230, 230, 255]);
            lighter += 1;
        } else if d < -LIGHTER {
            *into = image::Rgba([230, 30, 30, 255]);
            darker += 1;
        }
    }
    (diff, lighter, darker, worst)
}

/// **A step of grass in the sun, Soft against Hard**: "швы на некоторых
/// блоках" -- a black line along the foot of a grass block standing a block
/// over the meadow. A platform three blocks square and a lone block on the
/// grass, looked at from four sides at ten, noon and half past three; the
/// Soft frame against the Hard one, every pixel it darkens or lightens more
/// than `LIGHTER` counted and painted. `SEAM_TAG` names the run, so the rule
/// before the rock was closed (`PRIMITIVE_OPT_HOLLOW_ROCK=1`) and now sit
/// side by side.
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir SEAM_TAG=now \
///     cargo test -p primitive_client --lib a_step_of_grass_in_the_sun -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU; photographs the foot of a step of grass in the sun, soft and hard"]
fn a_step_of_grass_in_the_sun() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("SEAM_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 8).expect("textures load");
    let mut placed = Vec::new();
    for z in 8..=10 {
        for x in 8..=10 {
            placed.push(((x, 4, z), BLOCK_GRASS));
        }
    }
    placed.push(((14, 4, 9), BLOCK_GRASS));
    let world = world_of(device, queue, &textures, &placed, &[]);
    let rig = Rig::new(device, queue, &textures, assets(), (1920, 1080), 1);
    rig.fov.set(95.0);
    let nothing = models(device, &Geometry::default());
    let seats = [
        ("east", Vec3::new(13.0, 5.8, 9.5), Vec3::new(11.0, 4.3, 9.5)),
        ("west", Vec3::new(5.5, 5.8, 9.2), Vec3::new(8.0, 4.3, 9.4)),
        ("south", Vec3::new(9.4, 5.8, 13.0), Vec3::new(9.5, 4.3, 11.0)),
        ("north", Vec3::new(9.6, 5.8, 5.5), Vec3::new(9.5, 4.3, 8.0)),
        ("lone", Vec3::new(16.5, 5.6, 11.5), Vec3::new(14.5, 4.2, 9.5)),
    ];
    let (mut all_lighter, mut all_darker) = (0, 0);
    for (when, t) in [("1000", 10.0f32 / 24.0), ("1200", 0.5), ("1530", 15.5 / 24.0)] {
        for (name, eye, at) in seats {
            let (soft, hard) = soft_and_hard(&rig, &world, &nothing, (eye, at), t);
            let (diff, lighter, darker, _) = against_the_blocks(&soft, &hard);
            soft.save(format!("{out}/{tag}-step_{name}_{when}_soft.png")).expect("write png");
            diff.save(format!("{out}/{tag}-step_{name}_{when}_diff.png")).expect("write png");
            println!("{tag} {name} {when}: {lighter} pixels lighter than the blocks, {darker} darker");
            all_lighter += lighter;
            all_darker += darker;
        }
    }
    println!("{tag}: {all_lighter} lighter, {all_darker} darker in all");
}

/// **What the near shadow picture costs over real ground**, its pass alone,
/// in milliseconds a pass: the generator's own ground round chunk (0, 0) of
/// the owner's seed, seven columns square, with a mine dug in it -- a shaft
/// from the grass down twenty-five blocks and a gallery sixteen long off
/// its foot -- the eye on the grass beside the shaft and down in the
/// gallery, at ten, noon and half past three. Four hundred passes a reading,
/// three readings, the least kept: a GPU another program is using makes a
/// reading longer, never shorter.
///
/// ```text
/// cargo test -p primitive_client --release --lib what_the_near_picture_costs_over_real_ground -- --ignored --nocapture
/// PRIMITIVE_OPT_HOLLOW_ROCK=1 cargo test ...   # the faces turned away from the sun alone
/// ```
#[test]
#[ignore = "a tool: needs a GPU; times the near shadow picture's pass over real ground"]
fn what_the_near_picture_costs_over_real_ground() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let textures = TextureManager::load(device, queue, assets(), 8).expect("textures load");
    let generator = WorldGen::new(413_877_900);
    let mut chunks = ChunkManager::new(16);
    let ring = |r: i32| -> Vec<ChunkPos> { (-r..=r).flat_map(|z| (-r..=r).map(move |x| ChunkPos::new(x, z))).collect() };
    for pos in ring(4) {
        chunks.insert(generator.generate_chunk(pos));
    }
    let ground = generator.height_at(8, 8);
    let foot = ground - 25;
    // The mine: a shaft at (8, 8) and a gallery along +x off its foot.
    let mut dig: Vec<(i32, i32, i32)> = Vec::new();
    for y in foot..=ground {
        dig.push((8, y, 8));
    }
    for x in 8..24 {
        dig.push((x, foot, 8));
        dig.push((x, foot + 1, 8));
    }
    for (x, y, z) in dig {
        let pos = ChunkPos::new(x.div_euclid(16), z.div_euclid(16));
        let mut chunk = chunks.get(pos).expect("generated").clone();
        chunk.set(x.rem_euclid(16) as usize, y as usize, z.rem_euclid(16) as usize, BLOCK_AIR);
        chunks.insert(chunk);
    }
    let world = meshed_world(device, queue, &textures, chunks, &ring(4), &ring(3), &generator, &[]);
    let rig = Rig::new(device, queue, &textures, assets(), (640, 360), 1);
    let nothing = models(device, &Geometry::default());
    rig.shadow_repeats.set(400);
    let rule = if crate::engine::shadow::hollow_rock() { "hollow" } else { "closed" };
    for (place, eye, at) in [
        ("field", Vec3::new(10.5, ground as f32 + 2.6, 8.5), Vec3::new(20.0, ground as f32, 12.0)),
        ("mine", Vec3::new(14.5, foot as f32 + 1.6, 8.5), Vec3::new(22.0, foot as f32 + 1.0, 8.5)),
    ] {
        for (when, t) in [("10:00", 10.0f32 / 24.0), ("12:00", 0.5), ("15:30", 15.5 / 24.0)] {
            let (mut main, mut near) = (f64::MAX, f64::MAX);
            for _ in 0..3 {
                rig.frame(Look::After, Quality::High, true, &world, &nothing, (eye, at), t);
                main = main.min(rig.shadow_ms.get());
                near = near.min(rig.near_ms.get());
            }
            println!("[near cost] {rule:<6} {place:<5} {when}: near {near:.3} ms a pass, main {main:.3}");
        }
    }
    rig.shadow_repeats.set(0);
}
