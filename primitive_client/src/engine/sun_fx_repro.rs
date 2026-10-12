//! **Where to stand to photograph the sun**: a scout over a seeded world
//! that finds, near its spawn, each place the sun's effects have to be
//! looked at from -- a crown with the sun in it, a trunk in front of it, a
//! ridge in front of a setting sun and an open horizon behind one, a lake
//! with the sun's path on it, the water from under it, a cave, and a moonlit
//! night -- and prints the eye, the look and the hour for each, as the
//! variables the game takes (`PRIMITIVE_EYE`, `PRIMITIVE_LOOK`, and the
//! world's `clock.txt`).
//!
//! ```text
//! SUN_SCOUT_SEED=4242 cargo test -p primitive_client --lib sun_fx_repro -- --ignored --nocapture
//! ```
//!
//! The photographs themselves are the game's own frames, taken with those
//! variables: a frame from the real renderer is the only proof that the
//! glare, the ghosts and the shafts come out where the player stands, and
//! the shafts in particular are a picture of the *finished* frame, which no
//! offscreen scene reproduces whole.
//!
//! Every place is checked through `sun_fx::seen_through` against the
//! generated chunks -- the same test the game runs -- so "the sun is behind
//! the trunk" is a number the scout printed, not a hope.

use super::view_distance_repro::stream_seeded_with;
use crate::engine::sky::Sky;
use crate::engine::sun_fx::seen_through;
use glam::{DVec3, Vec3};
use primitive_shared::types::{is_air, is_leafy, is_liquid, is_opaque, ChunkPos, BLOCK_WATER, CHUNK_SIZE_Y};

/// Yaw and pitch in degrees, as `PRIMITIVE_LOOK` takes them (`capture::Look`:
/// yaw 0 along +X, 90 along +Z, pitch up).
fn look(toward: Vec3) -> (f32, f32) {
    let yaw = toward.z.atan2(toward.x).to_degrees();
    let pitch = toward.y.clamp(-1.0, 1.0).asin().to_degrees();
    (yaw, pitch)
}

fn toward_sun(hour: f32) -> Vec3 {
    -Sky::new(hour, 900.0).sun_direction()
}

#[test]
#[ignore = "a tool: scouts a seeded world for the places the sun's effects are photographed from"]
fn where_to_photograph_the_sun() {
    let seed: u32 = std::env::var("SUN_SCOUT_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(4242);
    let generator = primitive_shared::worldgen::WorldGen::with_scale(
        seed,
        primitive_shared::worldgen::Preset::Normal,
        primitive_shared::worldgen::Zone::Temperate,
        primitive_shared::worldgen::Scale::Regional,
    );
    let (sx, sz) = generator.spawn_column();
    let centre = ChunkPos::from_global(sx, sz).0;
    let world = stream_seeded_with(generator, centre, 7);
    let block = |x: i32, y: i32, z: i32| world.chunks.block_at(x, y, z);
    let top = CHUNK_SIZE_Y as i32;
    let ground = |x: i32, z: i32| -> i32 {
        (0..top).rev().find(|&y| block(x, y, z).is_some_and(|id| is_opaque(id) || is_liquid(id))).unwrap_or(0)
    };
    let air = |p: DVec3| block(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32).is_some_and(is_air);
    let print = |name: &str, eye: DVec3, toward: Vec3, hour: f32, note: String| {
        let (yaw, pitch) = look(toward);
        println!(
            "{name:10} hour {hour:.3}  PRIMITIVE_EYE={:.1},{:.1},{:.1}  PRIMITIVE_LOOK=\"{yaw:.1} {pitch:.1}\"  {note}",
            eye.x, eye.y, eye.z
        );
    };
    println!("seed {seed}, spawn ({sx}, {sz})");
    let reach = 192.0;
    let range = 90;

    // ---- a crown with the sun in it, and a trunk in front of it ----
    let hour = 0.70;
    let sun = toward_sun(hour);
    let mut crown = None;
    let mut trunk = None;
    'search: for dz in -range..range {
        for dx in -range..range {
            let (x, z) = (sx + dx, sz + dz);
            let floor = ground(x, z);
            for y in (floor + 3)..(floor + 9) {
                if !block(x, y, z).is_some_and(is_leafy) {
                    continue;
                }
                let leaf = DVec3::new(f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5);
                let eye = leaf - sun.as_dvec3() * 7.0;
                let under = ground(eye.x.floor() as i32, eye.z.floor() as i32);
                if crown.is_none() && air(eye) && eye.y - f64::from(under) > 1.6 && eye.y - f64::from(under) < 4.0 {
                    let seen = seen_through(eye, sun, reach, top, block);
                    if (0.15..0.6).contains(&seen) {
                        crown = Some((eye, seen));
                    }
                }
            }
            // A trunk: an opaque block with leaves over it, at eye height.
            // The generator's ground, not the column's top: a trunk is opaque,
            // and the top of one is not where the feet are.
            if trunk.is_none() {
                let soil = world.generator.height_at(x, z);
                let y = soil + 2;
                if block(x, y, z).is_some_and(is_opaque) && block(x, soil + 5, z).is_some_and(|id| is_leafy(id) || is_opaque(id)) {
                    let bark = DVec3::new(f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5);
                    let eye = bark - sun.as_dvec3() * 2.5;
                    let under = ground(eye.x.floor() as i32, eye.z.floor() as i32);
                    if air(eye) && (eye.y - f64::from(under)) > 1.2 && seen_through(eye, sun, reach, top, block) == 0.0 {
                        // ...and a step to the side, the sun in the open.
                        let side = sun.cross(Vec3::Y).normalize().as_dvec3() * 2.0;
                        let beside = (1..6).map(|k| eye + side * f64::from(k)).find(|p| air(*p) && seen_through(*p, sun, reach, top, block) > 0.95);
                        if let Some(beside) = beside {
                            trunk = Some((eye, beside));
                        }
                    }
                }
            }
            if crown.is_some() && trunk.is_some() {
                break 'search;
            }
        }
    }
    match crown {
        Some((eye, seen)) => print("crown", eye, sun, hour, format!("{seen:.2} of the sun through the leaves")),
        None => println!("crown      none found"),
    }
    match trunk {
        Some((eye, beside)) => {
            print("trunk", eye, sun, hour, "the sun wholly behind it".into());
            print("beside", beside, sun, hour, "a step aside, the sun open".into());
        }
        None => println!("trunk      none found"),
    }

    // ---- a setting sun: behind a ridge, and over an open horizon ----
    let hour = 0.738;
    let sun = toward_sun(hour);
    let mut ridge = None;
    let mut horizon = None;
    'sunset: for dz in (-range..range).step_by(3) {
        for dx in (-range..range).step_by(3) {
            let (x, z) = (sx + dx, sz + dz);
            let floor = ground(x, z);
            if block(x, floor, z).is_some_and(is_liquid) {
                continue;
            }
            let eye = DVec3::new(f64::from(x) + 0.5, f64::from(floor) + 2.62, f64::from(z) + 0.5);
            if !air(eye) {
                continue;
            }
            let seen = seen_through(eye, sun, reach, top, block);
            // The ridge: the sun under it, and the sky a few degrees over it
            // open, so its edge is near the disc; and nothing leafy in the way.
            let raised = (sun + Vec3::Y * 0.09).normalize();
            if ridge.is_none() && seen == 0.0 && seen_through(eye, raised, reach, top, block) > 0.95 {
                // Far enough that it is a ridge and not a bank at the feet.
                let near = (1..30).any(|k| {
                    let p = eye + sun.as_dvec3() * f64::from(k);
                    block(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32).is_some_and(|id| !is_air(id))
                });
                if !near {
                    ridge = Some(eye);
                }
            }
            if horizon.is_none() && seen > 0.99 && floor > 70 {
                horizon = Some(eye);
            }
            if ridge.is_some() && horizon.is_some() {
                break 'sunset;
            }
        }
    }
    match ridge {
        Some(eye) => print("ridge", eye, sun, hour, "the setting sun under a ridge".into()),
        None => println!("ridge      none found"),
    }
    match horizon {
        Some(eye) => print("sunset", eye, sun, hour, "an open horizon".into()),
        None => println!("sunset     none found"),
    }

    // ---- a lake with the sun's path on it, and under it ----
    let hour = 0.715;
    let sun = toward_sun(hour);
    let flat = Vec3::new(sun.x, 0.0, sun.z).normalize();
    let mut shore = None;
    let mut under = None;
    'lake: for dz in (-range..range).step_by(2) {
        for dx in (-range..range).step_by(2) {
            let (x, z) = (sx + dx, sz + dz);
            let floor = ground(x, z);
            let wet = block(x, floor, z) == Some(BLOCK_WATER);
            if shore.is_none() && wet {
                // A lid of water here and for twenty blocks toward the sun,
                // and the eye a few blocks over the first of it.
                let open_water = (1..24).all(|k| {
                    let p = Vec3::new(x as f32 + 0.5, 0.0, z as f32 + 0.5) + flat * k as f32;
                    let (px, pz) = (p.x.floor() as i32, p.z.floor() as i32);
                    block(px, floor, pz) == Some(BLOCK_WATER) && ground(px, pz) == floor
                });
                let eye = DVec3::new(f64::from(x) + 0.5, f64::from(floor) + 4.5, f64::from(z) + 0.5) - flat.as_dvec3() * 3.0;
                if open_water && air(eye) && seen_through(eye, sun, reach, top, block) > 0.95 {
                    shore = Some(eye);
                }
            }
            if under.is_none() && wet {
                let bed = (0..floor).rev().find(|&y| block(x, y, z).is_some_and(is_opaque)).unwrap_or(0);
                if floor - bed >= 4 {
                    under = Some(DVec3::new(f64::from(x) + 0.5, f64::from(floor) - 1.5, f64::from(z) + 0.5));
                }
            }
            if shore.is_some() && under.is_some() {
                break 'lake;
            }
        }
    }
    let low_over_water = (sun - Vec3::Y * 0.25).normalize();
    match shore {
        Some(eye) => print("water", eye, low_over_water, hour, "the sun low over open water".into()),
        None => println!("water      none found"),
    }
    let high = toward_sun(0.62);
    match under {
        Some(eye) => print("underwater", eye, high, 0.62, "a block and a half down, looking up at the sun".into()),
        None => println!("underwater none found"),
    }

    // ---- a cave ----
    let hour = 0.6;
    let sun = toward_sun(hour);
    let mut cave = None;
    'cave: for dz in (-range..range).step_by(2) {
        for dx in (-range..range).step_by(2) {
            let (x, z) = (sx + dx, sz + dz);
            let floor = ground(x, z);
            for y in 12..(floor - 14) {
                let eye = DVec3::new(f64::from(x) + 0.5, f64::from(y) + 0.6, f64::from(z) + 0.5);
                let roomy = (0..3).all(|k| air(eye + DVec3::Y * f64::from(k))) && block(x, y - 1, z).is_some_and(is_opaque);
                if roomy && seen_through(eye, sun, reach, top, block) == 0.0 {
                    cave = Some(eye);
                    break 'cave;
                }
            }
        }
    }
    match cave {
        Some(eye) => print("cave", eye, (sun * 0.5 + Vec3::new(sun.x, 0.0, sun.z) * 0.5).normalize(), hour, "underground".into()),
        None => println!("cave       none found"),
    }

    // ---- the moon: a night it is full and high ----
    let day = (0..30)
        .map(|d| d as f32)
        .find(|&d| primitive_shared::moon::illumination(d) > 0.9)
        .expect("a full moon in a month");
    let night = 0.02;
    let mut sky = Sky::new(night, 900.0);
    sky.on_time_sync(night, day + night);
    let moon = -sky.moon_direction();
    if let Some(eye) = horizon {
        print("night", eye, moon, night, format!("clock.txt = {:.3}, moonlight {:.2}", day + night, sky.moonlight()));
    }
}
