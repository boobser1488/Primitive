//! **The kiln and the bloomery, as models**: "сделай настоящие 3D модели
//! горна и домницы, а не кубы с текстурой".
//!
//! ```text
//! GPU_REPRO_DIR=C:/absolute/dir cargo test -p primitive_client --lib \
//!     furnace:: -- --ignored --nocapture
//! ```
//!
//! * `what_the_kiln_and_the_bloomery_look_like` -- the four of them (kiln,
//!   kiln alight, bloomery, bloomery alight) standing on grass four cells
//!   apart with their fronts toward +z, each from the front, the side, three
//!   quarters and above, at noon and at midnight, and the four together with
//!   a player standing among them for their size. The scene and every eye
//!   are fixed, so the same run on the tree before a change and after it,
//!   into two directories, makes pairs that differ in the change alone.
//!
//! **Give `GPU_REPRO_DIR` an absolute directory.**

use super::*;
use primitive_shared::protocol::{Gesture, Outfit, PlayerState, Posture};
use primitive_shared::types::{faced, BLOCK_BLOOMERY, BLOCK_BLOOMERY_LIT, BLOCK_KILN, BLOCK_KILN_LIT};

/// The four, by name, at the x of their cell: four apart, so a side view of
/// one from two paces is not taken through its neighbour.
const FURNACES: [(&str, i32, BlockId); 4] =
    [("kiln", 2, BLOCK_KILN), ("kiln_lit", 6, BLOCK_KILN_LIT), ("bloomery", 10, BLOCK_BLOOMERY), ("bloomery_lit", 14, BLOCK_BLOOMERY_LIT)];

/// The row they stand in.
const ROW_Z: i32 = 8;

#[test]
#[ignore = "a tool: needs a GPU; photographs the kiln and the bloomery, cold and alight, by day and by night"]
fn what_the_kiln_and_the_bloomery_look_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    // Fronts toward +z, where the cameras are: a furnace is put down with its
    // mouth toward whoever put it there, and these were put down from the south.
    let placed: Vec<((i32, i32, i32), BlockId)> =
        FURNACES.iter().map(|&(_, x, block)| ((x, 4, ROW_Z), faced(block, Facing::South))).collect();
    let world = world_of(device, queue, &textures, &placed, &[]);
    let entities = Entities::default();

    // Somebody standing between the bloomeries, facing the cameras, for size.
    let feet = Vec3::new(12.5, GROUND, ROW_Z as f32 + 0.5);
    let mut players = RemotePlayers::default();
    {
        let state = PlayerState {
            id: 7,
            x: f64::from(feet.x),
            y: f64::from(feet.y),
            z: f64::from(feet.z),
            yaw: std::f32::consts::FRAC_PI_2,
            pitch: 0.0,
            on_ground: true,
            outfit: Outfit::BARE,
            posture: Posture::Standing,
            gesture: Gesture::default(),
            limp: 0,
            limp_left: false,
            arms: 0,
            moved_at: 0,
            skin: 0,
            free_look: false,
        };
        players.set_tick_rate(20.0);
        players.apply_snapshot(1, &[state], None);
        players.apply_snapshot(2, &[state], None);
        for _ in 0..60 {
            players.tick(1.0 / 120.0);
        }
    }

    let rig = Rig::new(device, queue, &textures, assets(), (800, 600), 4);
    let shot = |name: String, eye: Vec3, at: Vec3, time: f32| {
        let mut g = geometry(&textures, &world, &entities, &players, eye, BLOCK_AIR, true);
        g.hand = Default::default();
        rig.frame(Look::After, Quality::Balanced, true, &world, &models(device, &g), (eye, at), time);
        rig.read().save(format!("{out}/{name}.png")).expect("write png");
    };
    for (when, time) in [("day", 0.5f32), ("night", 0.0)] {
        for (name, x, _) in FURNACES {
            let middle = Vec3::new(x as f32 + 0.5, GROUND + 0.5, ROW_Z as f32 + 0.5);
            for (view, offset) in [
                ("front", Vec3::new(0.0, 0.35, 1.9)),
                ("side", Vec3::new(-1.9, 0.35, 0.0)),
                // The east side too: the player standing between the two
                // bloomeries is in the way of the lit one's west side.
                ("side_east", Vec3::new(1.9, 0.35, 0.0)),
                ("three_quarter", Vec3::new(1.35, 0.8, 1.35)),
                ("above", Vec3::new(0.0, 1.9, 0.55)),
            ] {
                shot(format!("{name}_{view}_{when}"), middle + offset, middle, time);
            }
        }
        shot(
            format!("all_with_player_{when}"),
            Vec3::new(8.5, GROUND + 1.9, ROW_Z as f32 + 7.0),
            Vec3::new(8.5, GROUND + 0.6, ROW_Z as f32 + 0.5),
            time,
        );
    }
    println!("pictures in {out}");
}
