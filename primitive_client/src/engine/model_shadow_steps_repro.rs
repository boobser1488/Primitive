//! **Shadows on the models, where the player looks at them**: "ступенчатые
//! тени на 3д моделях" -- the furniture, the workshops, the animals, with
//! the shadows on High.
//!
//! ```text
//! SHADOW_RES=8192 SHADOW_RADIUS=192 GPU_REPRO_DIR=C:/absolute/dir \
//!     cargo test -p primitive_client --lib what_shadows_on_models_look_like -- --ignored --nocapture
//! ```
//!
//! A child of `model_light_repro` for its rig. A row of block models -- a
//! chest, a table, a workbench, an anvil, a chair, a drying rack -- each with
//! a short wall up-sun of it, so the edge of the wall's shadow crosses the
//! model, and a tall pillar further up-sun throwing a shadow from high
//! enough to be read texel by texel (`TEXEL_SHADOW_FROM`); a deer and a boar
//! beside them. Photographed from two paces, at the player's 95 degrees,
//! 1920x1080 and four samples, Soft and Hard.

use super::*;
use primitive_shared::types::{BLOCK_ANVIL, BLOCK_CHAIR, BLOCK_CHEST, BLOCK_DRYING_RACK, BLOCK_WORKBENCH};

const T: f32 = 15.5 / 24.0;

/// The models, three cells apart along x, in two rows.
const MODELS: [BlockId; 6] = [BLOCK_CHEST, BLOCK_TABLE, BLOCK_WORKBENCH, BLOCK_ANVIL, BLOCK_CHAIR, BLOCK_DRYING_RACK];

fn up_sun() -> Vec3 {
    let sun = crate::engine::sky::Sky::new(T, 900.0).sun_direction();
    -Vec3::new(sun.x, 0.0, sun.z).normalize_or_zero()
}

struct Scene {
    world: World,
    entities: Entities,
    cells: Vec<(i32, i32)>,
}

fn scene(device: &wgpu::Device, queue: &wgpu::Queue, textures: &TextureManager) -> Scene {
    let toward = up_sun();
    let mut placed = Vec::new();
    let mut cells = Vec::new();
    for (n, &block) in MODELS.iter().enumerate() {
        let (x, z) = (-6 + 3 * n as i32, 4);
        cells.push((x, z));
        placed.push(((x, 4, z), block));
        // A wall two high a cell and a half up-sun: its shadow's edge lies
        // across the model.
        let w = Vec3::new(x as f32 + 0.5, 0.0, z as f32 + 0.5) + toward * 1.6;
        let (wx, wz) = (w.x.floor() as i32, w.z.floor() as i32);
        if (wx, wz) != (x, z) {
            placed.push(((wx, 4, wz), BLOCK_COBBLESTONE));
            placed.push(((wx, 5, wz), BLOCK_COBBLESTONE));
        }
    }
    // The same row again at z = -6 with a pillar six high four cells
    // up-sun: a caster over `TEXEL_SHADOW_FROM`.
    for (n, &block) in MODELS.iter().enumerate() {
        let (x, z) = (-6 + 3 * n as i32, -6);
        cells.push((x, z));
        placed.push(((x, 4, z), block));
        let w = Vec3::new(x as f32 + 0.5, 0.0, z as f32 + 0.5) + toward * 4.0;
        let (wx, wz) = (w.x.floor() as i32, w.z.floor() as i32);
        for y in 4..=9 {
            placed.push(((wx, y, wz), BLOCK_COBBLESTONE));
        }
    }
    let world = world_of(device, queue, textures, &placed, &[]);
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
    let states = vec![animal(1, Species::Deer, Vec3::new(13.5, 0.0, 4.5), 0.4), animal(2, Species::Boar, Vec3::new(13.5, 0.0, -5.5), 0.55)];
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    entities.apply_snapshot(1, &states);
    entities.apply_snapshot(2, &states);
    std::thread::sleep(std::time::Duration::from_millis(300));
    Scene { world, entities, cells }
}

#[test]
#[ignore = "a tool: needs a GPU; photographs shadow edges across block models up close"]
fn what_shadows_on_models_look_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let s = scene(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (1920, 1080), 4);
    rig.fov.set(100.0);
    let toward = up_sun();
    let side = Vec3::new(-toward.z, 0.0, toward.x);
    let wanted = std::env::var("MODEL_VIEWS").ok();
    let mut subjects: Vec<(String, Vec3)> =
        s.cells.iter().map(|&(x, z)| (format!("{}_{}", x, z), Vec3::new(x as f32 + 0.5, GROUND + 0.4, z as f32 + 0.5))).collect();
    subjects.push(("deer".into(), Vec3::new(13.5, GROUND + 0.7, 4.5)));
    subjects.push(("boar".into(), Vec3::new(13.5, GROUND + 0.4, -5.5)));
    for (name, at) in subjects {
        if wanted.as_deref().is_some_and(|w| !w.split(',').any(|v| v == name)) {
            continue;
        }
        // From the side and a little up-sun, so the faces the sun is on and
        // the edge crossing them are in view.
        let eye = at + side * 1.4 + toward * 0.6 + Vec3::Y * 1.9;
        let built = models(device, &bare(geometry(&textures, &s.world, &s.entities, &RemotePlayers::default(), eye, BLOCK_AIR, true)));
        for (mode, hard) in [("soft", false), ("hard", true)] {
            rig.hard.set(hard);
            rig.frame(Look::After, Quality::High, true, &s.world, &built, (eye, at), T);
            rig.read().save(format!("{out}/model_{name}_{mode}.png")).expect("write png");
        }
    }
    if wanted.as_deref().is_none_or(|w| w.split(',').any(|v| v == "overview")) {
        let built = models(device, &bare(geometry(&textures, &s.world, &s.entities, &RemotePlayers::default(), Vec3::ZERO, BLOCK_AIR, true)));
        rig.hard.set(false);
        let camera = (Vec3::new(1.5, GROUND + 16.0, -12.0), Vec3::new(1.5, GROUND, 0.0));
        rig.frame(Look::After, Quality::High, true, &s.world, &built, camera, T);
        rig.read().save(format!("{out}/model_overview.png")).expect("write png");
    }
    rig.hard.set(false);
    println!("pictures in {out}");
}

/// The frame's models without the hand: nothing is held in these pictures,
/// and an empty hand is the picture-less cube in the corner.
fn bare(mut g: Geometry) -> Geometry {
    g.hand = Default::default();
    g
}

/// How far the edge of a wall's shadow strays from a straight line where it
/// crosses the top of a table, at each step: the spread of the edge's
/// sideways offset about the best line through it, in near texels, and how
/// many places along the edge it was found at.
fn edge_wobble(device: &wgpu::Device, queue: &wgpu::Queue, textures: &TextureManager) -> Vec<(&'static str, f32, usize)> {
    let sun = crate::engine::sky::Sky::new(T, 900.0).sun_direction();
    let along = Vec3::new(sun.x, 0.0, sun.z).normalize_or_zero();
    let side = Vec3::new(-along.z, 0.0, along.x);
    let cot = (1.0 - sun.y * sun.y).sqrt() / -sun.y;
    let table = (4i32, 4i32);
    let centre = Vec3::new(table.0 as f32 + 0.5, 0.0, table.1 as f32 + 0.5);
    // The table's top, near enough: an error here moves every sample along
    // the camera's ray by about the same share, which the line's fit takes up.
    let top = GROUND + 0.875;
    // A wall three high up-sun of the table, at the cell one of whose upright
    // corners throws its edge across the middle of the top with the edge
    // still on the top a block on. Three high is under `TEXEL_SHADOW_FROM`
    // over the top, so the fragment reads its shadow where it is and not
    // at its texel's middle.
    let wall_top = GROUND + 3.0;
    let reach = (wall_top - top) * cot;
    let mut best: Option<(f32, (i32, i32), Vec3)> = None;
    for dz in -3..=3 {
        for dx in -3..=3 {
            let cell = (table.0 + dx, table.1 + dz);
            if cell == table {
                continue;
            }
            let mid = Vec3::new(cell.0 as f32 + 0.5, 0.0, cell.1 as f32 + 0.5);
            for corner in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                let at = Vec3::new(cell.0 as f32 + corner.0, 0.0, cell.1 as f32 + corner.1);
                // Only a corner on the cell's outline across the beam
                // throws an edge.
                if (at - mid).dot(side).abs() < 0.49 {
                    continue;
                }
                let off = centre - at;
                let (t, u) = (off.dot(along), off.dot(side));
                if t < 0.6 || t + 0.45 > reach || u.abs() > 0.15 {
                    continue;
                }
                let score = u.abs() + (t - 1.0).abs() * 0.1;
                if best.is_none_or(|(s, _, _)| score < s) {
                    best = Some((score, cell, at));
                }
            }
        }
    }
    let (_, wall, corner) = best.expect("a wall cell throws an edge across the table at this hour");
    let placed = [
        ((table.0, 4, table.1), BLOCK_TABLE),
        ((wall.0, 4, wall.1), BLOCK_COBBLESTONE),
        ((wall.0, 5, wall.1), BLOCK_COBBLESTONE),
        ((wall.0, 6, wall.1), BLOCK_COBBLESTONE),
    ];
    let world = world_of(device, queue, textures, &placed, &[]);
    let rig = Rig::new(device, queue, textures, assets(), (1920, 1080), 1);
    rig.fov.set(100.0);
    let nothing = models(device, &Geometry::default());
    // From over the table, looking down at it.
    let look_at = Vec3::new(centre.x, top, centre.z);
    let camera = (look_at + Vec3::new(0.0, 0.75, -0.15), look_at);
    rig.frame(Look::After, Quality::High, false, &world, &nothing, camera, T);
    let flat = rig.read();
    let luma = |shot: &image::RgbaImage, x: f32, y: f32| -> f32 {
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let at = |px: f32, py: f32| {
            let p = shot.get_pixel(px.clamp(0.0, rig.width as f32 - 1.0) as u32, py.clamp(0.0, rig.height as f32 - 1.0) as u32).0;
            0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
        };
        let upper = at(x0, y0) * (1.0 - fx) + at(x0 + 1.0, y0) * fx;
        let lower = at(x0, y0 + 1.0) * (1.0 - fx) + at(x0 + 1.0, y0 + 1.0) * fx;
        upper * (1.0 - fy) + lower * fy
    };
    let pixel = |point: Vec3| -> (f32, f32) {
        let clip = rig.view_proj(camera) * (point - rig.origin.get()).extend(1.0);
        ((clip.x / clip.w * 0.5 + 0.5) * rig.width as f32, (0.5 - clip.y / clip.w * 0.5) * rig.height as f32)
    };
    // The near picture's texel in blocks, the answer's unit, as
    // `NearCache::plan` works it out.
    let resolution = map_resolution();
    let main_half = f64::from(map_radius() + crate::engine::shadow::MARGIN);
    let ratio = (main_half * f64::from(crate::engine::shadow::near_resolution(resolution)) / (f64::from(resolution) * 24.0)).round();
    let near_texel = (2.0 * main_half / (f64::from(resolution) * ratio)) as f32;
    let mut out = Vec::new();
    for (mode, hard) in [("hard", true), ("soft", false)] {
        rig.hard.set(hard);
        rig.frame(Look::After, Quality::High, true, &world, &nothing, camera, T);
        let shot = rig.read();
        rig.hard.set(false);
        // The shadow's share of the light, the table's own grain divided out.
        let share = |point: Vec3| {
            let (x, y) = pixel(point);
            luma(&shot, x, y) / luma(&flat, x, y).max(1.0)
        };
        // **Walked along the planks, not across the edge.** The grade is not
        // a straight line, so the shadow's share of the light read off the
        // picture still carries a little of the grain under it, and a walk
        // across the edge crosses the planks' seams as it goes -- which drew
        // seams into the measurement as large as the teeth it was after,
        // before and after alike. The table's planks run along x: a walk
        // along x stays on one plank, and meets the edge at a slant, which
        // only lengthens the ramp it reads.
        let slant = along.z.abs().max(0.05);
        let x_at = |z: f32| corner.x + along.x * (z - corner.z) / along.z;
        let mut samples = Vec::new();
        let steps = 200;
        let z_span = 0.8 * slant / along.x.abs().max(0.05);
        for i in 0..=steps {
            let z = centre.z + z_span * (i as f32 / steps as f32 - 0.5);
            let guess = x_at(z);
            let point = |x: f32| Vec3::new(x, top, z);
            // The levels either side, an eighth of a block along the plank:
            // past the ramp, and short of most of the planks' ends.
            let (a, b) = (share(point(guess - 0.12)), share(point(guess + 0.12)));
            if (a - b).abs() < 0.15 {
                continue;
            }
            let half = (a + b) * 0.5;
            let mut previous = a - half;
            let mut x = guess - 0.12;
            while x < guess + 0.12 {
                let next = share(point(x + 0.002)) - half;
                if previous.signum() != next.signum() {
                    // Across the line, as the sideways distance it stands for.
                    samples.push((z, (x + 0.002 * previous / (previous - next)) * slant));
                    break;
                }
                previous = next;
                x += 0.002;
            }
        }
        if samples.len() < 2 {
            out.push((mode, f32::NAN, samples.len()));
            continue;
        }
        let n = samples.len() as f32;
        let (mt, mu) = (samples.iter().map(|s| s.0).sum::<f32>() / n, samples.iter().map(|s| s.1).sum::<f32>() / n);
        let slope = samples.iter().map(|s| (s.0 - mt) * (s.1 - mu)).sum::<f32>()
            / samples.iter().map(|s| (s.0 - mt) * (s.0 - mt)).sum::<f32>().max(1e-9);
        // The median of the residuals' size, scaled to stand for a standard
        // deviation: a sample that straddles a plank's end reads its two
        // woods' levels and lands well off the line, and one of those in
        // twenty would decide a root mean square on its own.
        let mut sizes: Vec<f32> = samples.iter().map(|s| (s.1 - (mu + slope * (s.0 - mt))).abs()).collect();
        sizes.sort_by(f32::total_cmp);
        let spread = sizes[sizes.len() / 2] * 1.4826;
        out.push((mode, spread / near_texel, samples.len()));
        if let Ok(dir) = std::env::var("GPU_REPRO_DIR") {
            shot.save(format!("{dir}/edge_on_a_table_{mode}.png")).expect("write png");
        }
    }
    out
}

/// **A shadow's edge across a model is a line, not the near picture's
/// texels** -- "ступенчатые тени на 3д моделях".
///
/// A model's cell hands the Hard step's walk to the shadow picture
/// (`MAP_STOPS`), and the near picture was read there with one bilinear
/// compare: straight along the picture's axes, and across them a row of
/// rounded teeth a near texel apart, which on a table a pace away at the
/// default 2048 is six or seven pixels a tooth. Soft was no better: its
/// lookups a fifth of a texel apart sat inside the same one compare. The
/// edge a wall throws along the sun's own bearing crosses the picture's
/// axes at whatever angle the hour gives; measured across the top of a
/// table at the default 2048 over 96 blocks (the High preset), it strayed
/// 0.29 of a near texel from the best line through it, and with the four
/// lookups 0.18.
///
/// **The Hard step only is held to a number.** The share of light read off
/// the picture still carries a little of the wood's grain, because the
/// grade is not a straight line, and the error that leaves in the edge's
/// place grows with the length of the ramp it is read off: Soft's ramp is
/// several texels, and it measured 0.28 after against a picture whose edge
/// is visibly straight (`edge_on_a_table_soft.png` with `GPU_REPRO_DIR`).
/// It is printed, and the pictures are the evidence for it.
///
/// Red on the shader before it: `PRIMITIVE_OPT_NEAR_RAW_SHADOW=1`.
#[test]
fn a_shadows_edge_across_a_model_is_a_line_and_not_the_maps_texels() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    for (mode, wobble, samples) in edge_wobble(device, queue, &textures) {
        println!("{mode}: the edge strays {wobble:.3} of a near texel from a line, over {samples} samples");
        assert!(samples >= 60, "only {samples} samples of the edge at the {mode} step: the scene no longer puts it on the table");
        if mode != "hard" {
            continue;
        }
        assert!(
            wobble < 0.235,
            "at the {mode} step the edge of a shadow across a table strays {wobble:.3} of a near texel from a straight line: \
             the near picture's texels, drawn on the model as steps"
        );
    }
}
