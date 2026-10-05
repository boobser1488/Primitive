//! **A fight and a death, frame by frame, through the real pipeline.**
//!
//! ```text
//! GPU_REPRO_DIR=C:/absolute/dir FIGHT_TAG=after \
//!     cargo test -p primitive_client --lib what_a_fight_and_a_death_look_like -- --ignored --nocapture
//! ```
//!
//! Written for the owner's report of a fight: "игроков не отталкивает, они
//! лишь дрыгают ногами да руками, а атакующий будто толкает двумя руками",
//! and of the death after it: "при смерти модель резко меняется, хотя до
//! этого игрок ползал, текстура также меняется". Both are movements, so both
//! are strips: a blow with an axe and one with a fist seen from the side, and
//! a crawl that dies, then the body left when its player gets up elsewhere.
//!
//! **Driven the way the game drives it**, as `player_anim_repro` is: the two
//! figures are a `RemotePlayers` fed snapshots at twenty a second and stepped
//! with `tick`; the blow is a gesture in the striker's line and a flinch on
//! the struck one (`RemotePlayers::flinch`, what `ServerMessage::Flinch`
//! becomes); and the knock is the struck body's own path, stepped by the
//! client's physics from the shove the server hands it
//! (`combat::KNOCKBACK`) -- what that body's snapshots would carry.
//!
//! A child of `model_light_repro`, whose rig, world and grass it borrows.

use super::*;
use primitive_shared::protocol::{Action, Outfit, PlayerState, Posture};
use primitive_shared::types::{BLOCK_CORPSE, BLOCK_LEATHER_TUNIC, BLOCK_STONE_AXE};

/// Where the striker stands, facing +X; the struck one stands `APART` ahead
/// of them, facing back.
const FEET: Vec3 = Vec3::new(7.5, GROUND, 11.5);
const APART: f32 = 1.7;
const FPS: f32 = 120.0;

fn somebody(id: u64, at: Vec3, yaw: f32, holding: BlockId, skin: u8) -> PlayerState {
    let mut outfit = Outfit::BARE;
    outfit.holding = holding;
    outfit.worn[primitive_shared::equipment::Slot::Chest.index()] = BLOCK_LEATHER_TUNIC;
    PlayerState {
        id,
        x: f64::from(at.x),
        y: f64::from(at.y),
        z: f64::from(at.z),
        yaw,
        pitch: 0.0,
        on_ground: true,
        outfit,
        posture: Posture::Standing,
        gesture: Default::default(),
        limp: 0,
        limp_left: false,
        arms: 0,
        moved_at: 0,
        skin,
        free_look: false,
    }
}

/// The middle of a frame, where the figures are: half its width and two
/// thirds of its height.
fn middle(shot: &image::RgbaImage) -> image::RgbaImage {
    let (w, h) = (shot.width(), shot.height());
    image::imageops::crop_imm(shot, w / 4, h / 6, w / 2, h * 2 / 3).to_image()
}

fn strip(shots: &[image::RgbaImage], width: u32) -> image::RgbaImage {
    let height = shots[0].height() * width / shots[0].width();
    let mut out = image::RgbaImage::from_pixel((width + 2) * shots.len() as u32, height, image::Rgba([30, 30, 30, 255]));
    for (i, shot) in shots.iter().enumerate() {
        let small = image::imageops::resize(shot, width, height, image::imageops::FilterType::Triangle);
        image::imageops::replace(&mut out, &small, i64::from(i as u32 * (width + 2)), 0);
    }
    out
}

/// Where a body shoved by a blow is, every twentieth of a second for two
/// seconds, measured from where it stood: the client's own physics on a flat
/// floor, given the shove the server sends.
fn knocked_path() -> Vec<Vec3> {
    use primitive_shared::combat::{KNOCKBACK, KNOCKBACK_LIFT};
    let chunks = crate::logic::physics::tests::floor_world();
    let start = glam::DVec3::new(0.5, 10.0, 0.5);
    let mut body = crate::logic::physics::Player::new(start, crate::logic::physics::DEFAULT_MOVE_SPEED);
    for _ in 0..30 {
        body.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
    }
    let rest = body.position;
    body.velocity += Vec3::new(KNOCKBACK, KNOCKBACK_LIFT, 0.0);
    (0..40)
        .map(|_| {
            for _ in 0..3 {
                body.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
            }
            (body.position - rest).as_vec3()
        })
        .collect()
}

#[test]
#[ignore = "a tool: needs a GPU; photographs a blow from the side and a crawl that dies to GPU_REPRO_DIR"]
fn what_a_fight_and_a_death_look_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("FIGHT_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let textures = TextureManager::load(device, queue, assets(), 16).expect("textures load");
    let world = world(device, queue, &textures);
    let rig = Rig::new(device, queue, &textures, assets(), (900, 600), 4);
    let layers = textures.face_layers();
    let morning = 0.36f32;
    let shoot = |players: &RemotePlayers, chunks: Option<&ChunkManager>, camera: (Vec3, Vec3)| {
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
        crate::net::remote_players::build_actor_mesh_into(players, chunks, ORIGIN, &world.light, &mut g.actor.0, &mut g.actor.1);
        let models = models(device, &g);
        rig.frame(Look::After, Quality::Balanced, true, &world, &models, camera, morning);
        rig.read()
    };

    // ---- a blow, from the side ----
    let path = knocked_path();
    let between = FEET + Vec3::new(APART * 0.5 + 0.4, 0.95, 0.0);
    let side = (between + Vec3::new(0.0, 0.2, 3.2), between);
    for (name, held) in [("axe", BLOCK_STONE_AXE), ("fist", BLOCK_AIR)] {
        let mut players = RemotePlayers::default();
        players.set_tick_rate(20.0);
        let mut striker = somebody(7, FEET, 0.0, held, 0);
        let struck_at = FEET + Vec3::X * APART;
        let mut struck = somebody(8, struck_at, std::f32::consts::PI, BLOCK_AIR, 2);
        players.apply_snapshot(1, &[striker, struck], None);
        // The blow lands where the swing comes down: half way through the
        // gesture (`player_pose::swing`'s `DOWN`).
        let held_now = (held != BLOCK_AIR).then_some(held);
        let begun = 0.15f32;
        let lands = begun + 0.45 * crate::logic::player_pose::gesture_seconds(Action::Strike, held_now);
        let (mut clock, mut tick, mut next) = (0.0f32, 1u64, 0.0f32);
        let (mut struck_yet, mut flinched) = (false, false);
        let mut shots = Vec::new();
        let mut frame = 0usize;
        while shots.len() < 10 {
            if clock >= next {
                tick += 1;
                if !struck_yet && clock >= begun {
                    striker.gesture.made(Action::Strike);
                    struck_yet = true;
                }
                if clock >= lands {
                    let i = (((clock - lands) / 0.05) as usize).min(path.len() - 1);
                    let moved = path[i];
                    struck.x = f64::from(struck_at.x + moved.x);
                    struck.y = f64::from(struck_at.y + moved.y);
                    struck.on_ground = moved.y < 0.01;
                }
                players.apply_snapshot(tick, &[striker, struck], None);
                next += 0.05;
            }
            if !flinched && clock >= lands {
                players.flinch(8, primitive_shared::injury::Part::Torso, false);
                flinched = true;
            }
            players.tick(1.0 / FPS);
            clock += 1.0 / FPS;
            if clock >= begun && frame.is_multiple_of(10) {
                shots.push(middle(&shoot(&players, None, side)));
            }
            if clock >= begun {
                frame += 1;
            }
        }
        strip(&shots, 260).save(format!("{out}/fight_{name}_side_{tag}.png")).expect("write png");
    }

    // ---- a crawl that dies, and the body left behind ----
    let mut bodies = ChunkManager::new(4);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 3, z)] = BLOCK_GRASS;
        }
    }
    bodies.insert(Chunk { pos: ChunkPos::new(0, 0), blocks });
    let mut players = RemotePlayers::default();
    players.set_tick_rate(20.0);
    let crawl_from = FEET + Vec3::new(0.2, 0.0, 0.0);
    let mut dying = somebody(9, crawl_from, 0.0, BLOCK_AIR, 3);
    dying.posture = Posture::Crawling;
    players.apply_snapshot(1, &[dying], None);
    let (mut clock, mut tick, mut next) = (0.0f32, 1u64, 0.0f32);
    let dies = 1.0f32;
    let gets_up = 2.6f32;
    let mut shots = Vec::new();
    let mut frame = 0usize;
    let corpse = (crawl_from.x.floor() as i32 + 1, GROUND as i32, crawl_from.z.floor() as i32);
    while clock < 3.0 {
        if clock >= next {
            tick += 1;
            if clock < dies {
                dying.x = f64::from(crawl_from.x + 0.55 * clock);
            } else if dying.posture == Posture::Crawling {
                // Dead: the body in their column, wearing the tunic, and their
                // own line bare -- everything went into the body.
                bodies.apply_block_update(corpse.0, corpse.1, corpse.2, BLOCK_CORPSE);
                bodies.note_body_worn(corpse, dying.outfit.worn);
                dying.posture = Posture::Fallen;
                dying.outfit = Outfit::BARE;
            }
            if clock >= gets_up {
                dying.posture = Posture::Standing;
                dying.x = 300.0;
            }
            players.apply_snapshot(tick, &[dying], None);
            next += 0.05;
        }
        players.tick(1.0 / FPS);
        players.keep_the_dead(&bodies);
        clock += 1.0 / FPS;
        let at = Vec3::new(crawl_from.x + 0.6, GROUND + 0.35, crawl_from.z);
        let camera = (at + Vec3::new(1.6, 1.1, 2.0), at);
        // Every tenth of a second around the death, and one after the player
        // has got up somewhere else.
        let around = clock > dies - 0.35 && clock < dies + 0.9;
        if (around && frame.is_multiple_of(12)) || (clock >= gets_up + 0.2 && shots.len() < 12 && frame.is_multiple_of(12)) {
            shots.push(middle(&shoot(&players, Some(&bodies), camera)));
        }
        frame += 1;
    }
    strip(&shots, 220).save(format!("{out}/death_from_a_crawl_{tag}.png")).expect("write png");
    println!("pictures in {out}");
}
