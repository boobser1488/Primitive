//! **The homestead's pictures, with no window.** The wiki's and the site's
//! photographs of the homestead were taken by `tools/checks/shoot_homestead.ps1`,
//! which opens the game once a shot (`PRIMITIVE_SHOT`). This takes the same
//! seats -- every line of `tools/checks/homestead_shots.txt`, eye, look and
//! hour -- through the scenario's offscreen renderer (`Scenario::shot`), so
//! the pictures can be retaken where nobody may open a window on the desk.
//!
//! ```text
//! PRIMITIVE_WORLD_DIR=C:/abs/worlds/homestead \
//!     cargo test --profile quick -p primitive_server --test homestead -- --ignored --nocapture
//! PRIMITIVE_HOMESTEAD_SAVES=C:/abs/worlds PRIMITIVE_SCENARIO_SHOTS=C:/abs/shots \
//!     cargo test --profile quick -p primitive_client --lib photographs_of_the_homestead -- --ignored --nocapture
//! ```
//!
//! `PRIMITIVE_HOMESTEAD_SAVES` is the folder holding `homestead` and
//! `homestead-winter` as the builder writes them (`saves` beside the
//! repository otherwise); each world is copied before it is opened, so the
//! built one is never written to. `PRIMITIVE_HOMESTEAD_ONLY=01,07` takes
//! the lines whose names start so, as the script's `-Only` does.
//!
//! **What a window draws and this does not**: the shadow map, smoke and
//! sparks, and rain -- a picture whose subject is one of those is still the
//! script's. What this does draw that a plain scenario picture does not is
//! asked for through `shots::Asked`: the world eight chunks either side of
//! the player, the season's turf and crowns, the lit sky at the line's
//! hour, at 1280 by 720.

use super::*;
use super::shots;
use primitive_shared::types as t;
use primitive_shared::types::ChunkPos;

/// One line of the shot list.
struct Seat {
    name: String,
    world: String,
    eye: DVec3,
    yaw: f32,
    pitch: f32,
    hour: f32,
    weather: String,
}

fn seats() -> Vec<Seat> {
    let list = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tools/checks/homestead_shots.txt");
    let text = std::fs::read_to_string(&list).unwrap_or_else(|e| panic!("{}: {e}", list.display()));
    let only: Vec<String> = std::env::var("PRIMITIVE_HOMESTEAD_ONLY")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect();
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            assert!(f.len() >= 7, "a shot line wants name, world, eye, yaw, pitch, hour and weather: {line}");
            let eye: Vec<f64> = f[2].split(',').map(|n| n.parse().expect("an eye coordinate")).collect();
            Seat {
                name: f[0].to_string(),
                world: f[1].to_string(),
                eye: DVec3::new(eye[0], eye[1], eye[2]),
                yaw: f[3].parse().expect("a yaw"),
                pitch: f[4].parse().expect("a pitch"),
                hour: f[5].parse().expect("an hour"),
                weather: f[6].to_string(),
            }
        })
        .filter(|seat| only.is_empty() || only.iter().any(|p| seat.name.starts_with(p.as_str())))
        .collect()
}

/// Chunks drawn either side of the player; the client keeps one more.
const REACH: i32 = 8;

/// Where a body can stand in a column, from the client's own chunks: the
/// top of the highest solid cell with two clear above it, and not under
/// water -- a player standing in a river is photographed as if the lens
/// were in it (`draw_scene`'s `submerged`).
fn dry_ground(s: &Scenario, x: i32, z: i32) -> Option<i32> {
    for y in (40..200).rev() {
        if s.physics_solid((x, y, z)) && !s.physics_solid((x, y + 1, z)) && !s.physics_solid((x, y + 2, z)) {
            let wet = s.block((x, y + 1, z)).is_some_and(|b| t::is_liquid(t::block_kind(b)));
            return (!wet).then_some(y + 1);
        }
    }
    None
}

/// Copies a built world to a scratch folder, so the one the builder wrote
/// is opened as it was every time and never saved over.
fn copy_world(from: &std::path::Path, to: &std::path::Path) {
    let _ = std::fs::remove_dir_all(to);
    std::fs::create_dir_all(to).expect("the copy's folder");
    for entry in std::fs::read_dir(from).unwrap_or_else(|e| panic!("{}: {e}", from.display())) {
        let entry = entry.expect("a file of the world");
        if entry.file_type().is_ok_and(|kind| kind.is_file()) {
            std::fs::copy(entry.path(), to.join(entry.file_name())).expect("a file copied");
        }
    }
}

/// **The homestead from every seat of the shot list**, offscreen. Not a
/// check: pictures for the wiki and the site. See the module note.
#[test]
#[ignore = "pictures: needs PRIMITIVE_SCENARIO_SHOTS and a built homestead"]
fn photographs_of_the_homestead() {
    if std::env::var_os("PRIMITIVE_SCENARIO_SHOTS").is_none() {
        println!("[homestead] PRIMITIVE_SCENARIO_SHOTS is not set; nothing to take");
        return;
    }
    let saves = std::env::var("PRIMITIVE_HOMESTEAD_SAVES")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../saves"));
    let seats = seats();
    for seat in &seats {
        // **A fresh copy a seat**, as the script opens a fresh copy a shot:
        // a fire lit by the builder burns down in the minutes the earlier
        // seats take, and the night seat photographed a cold hearth.
        let copy = std::env::temp_dir().join(format!("primitive-photo-{}", seat.world));
        copy_world(&saves.join(&seat.world), &copy);
        let settings = primitive_server::settings::ServerSettings {
            world_dir: copy.to_string_lossy().into_owned(),
            // The builder's world (`primitive_server/tests/homestead.rs`).
            world_seed: 1337,
            world_preset: primitive_shared::worldgen::Preset::Normal,
            world_zone: primitive_shared::worldgen::Zone::Temperate,
            world_scale: primitive_shared::worldgen::Scale::Landforms,
            ground_events: primitive_shared::upheaval::Frequency::Off,
            view_distance_chunks: REACH + 2,
            ..scenario_settings()
        };
        let mut s = Scenario::with(settings);
        s.chunks.set_render_distance(REACH + 1);
        // Into the yard from a few blocks up: the spawn of a world like this
        // is wherever the landing search put it, and the first hop has no
        // ground to read yet. Three blocks of fall cost nothing.
        s.stand_at((-84.5, 72.0, -23.5));
        s.until(20.0, |s| near_loaded(s, ChunkPos::from_world(-85, -24), 2));
        let (yaw, pitch) = (seat.yaw.to_radians(), seat.pitch.to_radians());
        // The body stands ten blocks into the picture, on dry ground: the
        // world is drawn round it and the animals in its chunk, so it stands
        // where the subject is. Nearer, then under the lens, then the yard,
        // where the far one is water or a wall.
        let ahead = |k: f64| (seat.eye.x + k * f64::from(yaw.cos()), seat.eye.z + k * f64::from(yaw.sin()));
        let stand = [ahead(10.0), ahead(6.0), ahead(3.0), ahead(0.0), (-84.5, -23.5)]
            .into_iter()
            .find_map(|(x, z)| dry_ground(&s, x.floor() as i32, z.floor() as i32).map(|y| (x.floor() + 0.5, f64::from(y), z.floor() + 0.5)))
            .unwrap_or((-84.5, 72.0, -23.5));
        s.stand_at(stand);
        s.server().set_time_of_day(seat.hour);
        s.server().console_command(&format!("/weather {}", seat.weather));
        let centre = ChunkPos::from_world(stand.0.floor() as i32, stand.2.floor() as i32);
        if !s.until(60.0, |s| near_loaded(s, centre, REACH)) {
            println!("[homestead] {}: not every chunk arrived; the edge may be empty", seat.name);
        }
        s.seconds(2.0);
        s.camera.position = seat.eye;
        s.camera.yaw = yaw;
        s.camera.pitch = pitch;
        shots::ask(shots::Asked {
            hour: Some(seat.hour),
            reach: Some(REACH),
            year: true,
            lit: true,
            size: Some((1280, 720)),
            no_prints: true,
        });
        s.shot_live(&format!("homestead/{}", seat.name));
        shots::ask(shots::Asked::default());
        println!("[homestead] {} from {:?}, the body at {stand:?}", seat.name, seat.eye);
    }
}

/// Whether every chunk within `reach` of `centre` -- a disc, as the client
/// keeps them, not the square whose corners it never asks for -- is here.
fn near_loaded(s: &Scenario, centre: ChunkPos, reach: i32) -> bool {
    (-reach..=reach).all(|dz| {
        (-reach..=reach).all(|dx| dx * dx + dz * dz > reach * reach || s.chunks.is_loaded(ChunkPos::new(centre.x + dx, centre.z + dz)))
    })
}
