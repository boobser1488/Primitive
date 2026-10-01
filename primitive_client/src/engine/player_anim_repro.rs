//! **A player's movements, frame by frame, through the real pipeline.**
//!
//! ```text
//! GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/shots/player-anim ANIM_TAG=after \
//!     cargo test -p primitive_client --lib what_a_player_does_frame_by_frame -- --ignored --nocapture
//! ```
//!
//! Written for the owner's report: "ломает блоки и чуть ли не на 360 крутит
//! рукой с огромной скоростью, и старая проблема -- анимация работает будто
//! в 30 фпс и с задержками". A pose is a thing in time, and one photograph of
//! one instant says nothing about a movement -- so every strip here is a run
//! of frames of one movement, laid side by side: somebody else digging and
//! striking seen from the side and from three quarters, the same person
//! walking, and the player's own hand at work in the corner of the frame.
//!
//! **Driven the way the game drives it.** The other player is a
//! `RemotePlayers` fed snapshots and stepped with `tick` at the frame's rate,
//! and the hand is a `Hand` stepped with `update` -- the frame loop's own
//! calls -- so what is photographed is what the frame would have drawn, not a
//! pose a test wrote down. `ANIM_TAG` names the run, so a before and an after
//! taken from two builds sit side by side in one directory.
//!
//! A child of `model_light_repro`, whose rig, world and grass it borrows.

use super::*;
use primitive_shared::protocol::{Action, Outfit, PlayerState, Posture};

/// Where the figure stands, facing +X, so its right hand is on the +Z side.
const FEET: Vec3 = Vec3::new(8.5, GROUND, 11.5);

/// How many frames a second the strips are stepped at, and how many of them
/// apart the pictures in a strip are.
const FPS: f32 = 120.0;

/// Somebody, as a snapshot says them.
fn someone(holding: BlockId) -> PlayerState {
    let mut outfit = Outfit::BARE;
    outfit.holding = holding;
    PlayerState {
        id: 7,
        x: f64::from(FEET.x),
        y: f64::from(FEET.y),
        z: f64::from(FEET.z),
        yaw: 0.0,
        pitch: 0.0,
        on_ground: true,
        outfit,
        posture: Posture::Standing,
        gesture: Default::default(),
        limp: 0,
        limp_left: false,
        arms: 0, moved_at: 0, skin: 0,
    }
}

/// A strip of pictures, left to right, each scaled to `width` across, with a
/// dark line between them so a strip reads as frames and not as one scene.
fn strip(shots: &[image::RgbaImage], width: u32) -> image::RgbaImage {
    let height = shots[0].height() * width / shots[0].width();
    let mut out = image::RgbaImage::from_pixel((width + 2) * shots.len() as u32, height, image::Rgba([30, 30, 30, 255]));
    for (i, shot) in shots.iter().enumerate() {
        let small = image::imageops::resize(shot, width, height, image::imageops::FilterType::Triangle);
        image::imageops::replace(&mut out, &small, i64::from(i as u32 * (width + 2)), 0);
    }
    out
}

/// The middle of a frame, where the figure is: half the width and two
/// thirds of the height.
fn middle(shot: &image::RgbaImage) -> image::RgbaImage {
    let (w, h) = (shot.width(), shot.height());
    image::imageops::crop_imm(shot, w / 4, h / 6, w / 2, h * 2 / 3).to_image()
}

#[test]
#[ignore = "a tool: needs a GPU; photographs another player and the hand frame by frame to GPU_REPRO_DIR"]
fn what_a_player_does_frame_by_frame() {
    use primitive_shared::types::{BLOCK_STONE_AXE, BLOCK_STONE_PICKAXE};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("ANIM_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (640, 720), 4);
    let layers = textures.face_layers();
    let morning = 0.36f32;
    let chest = FEET + Vec3::new(0.0, 1.0, 0.0);
    let side = (chest + Vec3::new(0.15, 0.1, 2.6), chest + Vec3::new(0.15, 0.1, 0.0));
    let three_quarter = (chest + Vec3::new(1.9, 0.5, 1.8), chest);

    let shoot = |players: &RemotePlayers, hand: Option<(&crate::logic::hand::Hand, BlockId)>, camera: (Vec3, Vec3)| {
        let mut g = Geometry::default();
        crate::net::remote_players::build_held_items_into(
            players,
            ORIGIN,
            &layers,
            &world.light,
            Some(&textures),
            &mut g.entity.0,
            &mut g.entity.1,
            &mut g.item.0,
            &mut g.item.1,
        );
        crate::net::remote_players::build_actor_mesh_into(players, None, ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
        if let Some((hand, held)) = hand {
            hand.build_into(
                true,
                Some(held),
                &layers,
                Some(&textures),
                crate::logic::entities::sampled_light(camera.0.as_dvec3(), &world.light),
                None,
                &mut g.hand.0,
                &mut g.hand.1,
            );
        }
        let models = models(device, &g);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, camera, morning);
        rig.read()
    };

    // **Somebody else working**: snapshots at twenty a second, the frame
    // stepped at `FPS`, a picture every `every` frames from `from` seconds
    // in. A strike is a new gesture on each blow's worth of snapshots.
    let other = |held: BlockId, digging: bool, striking: bool, walking: bool, from: f32, every: usize, count: usize, camera: (Vec3, Vec3)| {
        let mut players = RemotePlayers::default();
        players.set_tick_rate(20.0);
        let mut state = someone(held);
        players.apply_snapshot(1, &[state], None);
        state.gesture.digging = digging;
        let mut shots = Vec::new();
        let (mut tick, mut clock, mut next_snapshot, mut next_blow) = (1u64, 0.0f32, 0.0f32, from);
        let mut frame = 0usize;
        while shots.len() < count {
            if clock >= next_snapshot {
                tick += 1;
                if walking {
                    state.x = f64::from(FEET.x) + f64::from(crate::logic::player_model::WALKING * (clock - from));
                }
                if striking && clock >= next_blow {
                    state.gesture.made(Action::Strike);
                    next_blow += 10.0;
                }
                players.apply_snapshot(tick, &[state], None);
                next_snapshot += 0.05;
            }
            players.tick(1.0 / FPS);
            clock += 1.0 / FPS;
            // A walker is followed, so every picture has them in the middle.
            let follow = if walking {
                players.iter().next().map_or(Vec3::ZERO, |p| (p.interpolated_pos.as_vec3() - FEET) * Vec3::new(1.0, 0.0, 0.0))
            } else {
                Vec3::ZERO
            };
            if clock >= from + 0.2 && frame % every == 0 {
                shots.push(middle(&shoot(&players, None, (camera.0 + follow, camera.1 + follow))));
            }
            if clock >= from + 0.2 {
                frame += 1;
            }
        }
        shots
    };

    let strips: [(&str, Vec<image::RgbaImage>); 5] = [
        ("dig_pick_side", other(BLOCK_STONE_PICKAXE, true, false, false, 0.6, 4, 9, side)),
        ("dig_pick_three_quarter", other(BLOCK_STONE_PICKAXE, true, false, false, 0.6, 4, 9, three_quarter)),
        ("strike_axe_side", other(BLOCK_STONE_AXE, false, true, false, 0.6, 5, 9, side)),
        ("walk_side", other(BLOCK_STONE_AXE, false, false, true, 0.6, 6, 9, side)),
        ("walk_three_quarter", other(BLOCK_STONE_AXE, false, false, true, 0.6, 6, 9, three_quarter)),
    ];
    for (name, shots) in &strips {
        strip(shots, 220).save(format!("{out}/{name}_{tag}.png")).expect("write png");
    }

    // **The player's own hand at work**: the hand stepped at `FPS` with the
    // button held on a block, a picture of the corner every few frames.
    let eye = Vec3::new(8.5, GROUND + 1.62, 6.0);
    let mut hand = crate::logic::hand::Hand::new();
    let mut shots = Vec::new();
    let empty = RemotePlayers::default();
    for frame in 0..(FPS as usize) {
        hand.update(1.0 / FPS, true, 0.0, true, Some(BLOCK_STONE_PICKAXE));
        if frame >= 36 && frame % 4 == 0 && shots.len() < 9 {
            let shot = shoot(&empty, Some((&hand, BLOCK_STONE_PICKAXE)), (eye, eye + Vec3::new(0.0, -0.3, 1.0)));
            shots.push(hand_corner(&shot));
        }
    }
    strip(&shots, 220).save(format!("{out}/hand_dig_{tag}.png")).expect("write png");
    println!("pictures in {out}");
}
