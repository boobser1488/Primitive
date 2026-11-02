use super::*;

/// **Somebody walking a long way out is drawn walking, not stepping.**
/// The other player's feet were an `f32` from the snapshot on, so a player
/// ten million blocks out was drawn a whole block at a time and a million
/// out on a grid of sixteenths. The same snapshots, played back to the
/// same moment, have to put the figure the same distance along -- and its
/// mesh, measured from an origin a few blocks off, has to be the same mesh.
#[test]
fn a_player_far_from_zero_is_played_back_and_drawn_as_at_home() {
    let run = |base: glam::DVec3| {
        let mut players = RemotePlayers::default();
        for tick in 0..6u64 {
            let x = base.x + 0.3 + tick as f64 * 0.137;
            players.apply_snapshot(tick + 1, &[PlayerState { x, y: base.y + 30.0, z: base.z + 0.61, ..state(7, 0.0) }], None);
            players.tick(0.021);
        }
        let feet = players.iter().next().expect("the player").interpolated_pos - base;
        let origin = (base + glam::DVec3::new(2.0, 28.0, -1.0)).as_vec3();
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        build_actor_mesh_into(&players, None, origin, &LightMap::new(), &mut vertices, &mut indices);
        (feet, vertices.iter().map(|v| Vec3::from(v.position)).collect::<Vec<_>>())
    };
    let (home_feet, home) = run(glam::DVec3::ZERO);
    assert!(home_feet.x > 0.3, "the figure at home never moved: {home_feet}");
    for base in [glam::DVec3::new(1_000_000.0, 0.0, 1_000_000.0), glam::DVec3::new(-10_000_000.0, 0.0, -10_000_000.0)] {
        let (feet, far) = run(base);
        assert!((feet - home_feet).abs().max_element() < 1e-6, "played back to {feet} out at {base}, {home_feet} at home");
        assert_eq!(far.len(), home.len());
        for (i, (a, b)) in home.iter().zip(&far).enumerate() {
            assert!((*a - *b).abs().max_element() < 1e-5, "vertex {i} at {base}: {a} at home and {b} out there");
        }
    }
}

fn state(id: PlayerId, x: f32) -> PlayerState {
    PlayerState {
        id,
        x: f64::from(x),
        y: 30.0,
        z: 0.0,
        yaw: 0.0,
        pitch: 0.0,
        on_ground: true,
        outfit: Outfit::BARE,
        posture: primitive_shared::protocol::Posture::Standing,
        gesture: primitive_shared::protocol::Gesture::default(),
        limp: 0,
        limp_left: false,
        arms: 0, moved_at: 0, skin: 0, free_look: false,
    }
}

/// **A figure is lit by where it stands.** The actor shader used to light
/// every player as though standing in the open, and added a quarter of
/// full brightness besides, so somebody down a mine glowed like noon
/// beside walls lit by nothing. Lit by the ground's `shade_lit` now, a
/// figure needs the ground's light: every corner of one standing in a
/// sealed pocket of rock says there is no sky, and every corner of one
/// in the open says there is all of it.
#[test]
fn a_figure_is_lit_by_the_place_it_stands_in_and_not_by_open_sky() {
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_STONE, CHUNK_VOLUME};
    assert_eq!(OPEN_AIR, crate::engine::mesh::pack_light(15, 0, 3, 0));
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_STONE; CHUNK_VOLUME];
    for x in 7..=9 {
        for y in 29..=32 {
            for z in 7..=9 {
                blocks[Chunk::index(x, y, z)] = BLOCK_AIR;
            }
        }
    }
    let mut chunks = crate::logic::chunk_manager::ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut sealed = LightMap::new();
    sealed.load_chunk(&chunks, pos);

    let mut players = RemotePlayers::default();
    players.apply_snapshot(1, &[PlayerState { x: 8.5, y: 29.0, z: 8.5, ..state(7, 0.0) }], None);
    for (light, sky) in [(&sealed, 0), (&LightMap::new(), 15)] {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        build_actor_mesh_into(&players, None, Vec3::ZERO, light, &mut vertices, &mut indices);
        assert!(!vertices.is_empty());
        for vertex in &vertices {
            assert_eq!(vertex.light & 15, sky, "a corner of the figure carries sky {}", vertex.light & 15);
        }
    }
}

#[test]
fn everything_a_snapshot_says_about_somebody_reaches_the_pose_they_are_drawn_from() {
    // **The check nobody was doing.** `PlayerState` grew a field at a
    // time -- what they have on, what their hands are doing, whether they
    // are sitting, lying, dead or swimming, and now how badly they are
    // walking -- and every one of those was added because it had been
    // known to the server and invisible to everybody else. This is the
    // test that says the next one will not be: it sets each of them to
    // something that is not the default and asks the pose.
    let mut players = RemotePlayers::default();
    players.set_tick_rate(20.0);
    let mut worn = Outfit::BARE;
    worn.holding = primitive_shared::types::BLOCK_STONE;
    worn.worn[primitive_shared::equipment::Slot::Chest.index()] =
        primitive_shared::types::BLOCK_LEATHER_TUNIC;
    let said = PlayerState {
        yaw: 0.9,
        pitch: -0.4,
        on_ground: false,
        outfit: worn,
        posture: primitive_shared::protocol::Posture::Sitting,
        gesture: primitive_shared::protocol::Gesture {
            digging: true,
            ..primitive_shared::protocol::Gesture::default()
        },
        limp: 170,
        limp_left: true,
        ..state(7, 0.0)
    };
    players.apply_snapshot(1, &[said], None);
    // One frame, so the digging arm has begun to come up: it is eased
    // rather than snapped (see `dig_raise`).
    players.tick(0.1);
    let pose = players.players.get(&7).expect("the player").pose();
    assert_eq!(pose.outfit, worn, "what they have on never reached the model");
    assert_eq!(pose.posture, primitive_shared::protocol::Posture::Sitting, "they were drawn standing");
    // (Off the ground is a standing figure's: see
    // `a_player_off_the_ground_is_drawn_in_the_air`.)
    assert!((pose.pitch - (-0.4)).abs() < 1e-6, "they were drawn looking somewhere else");
    assert!(
        matches!(pose.arm, Some(crate::logic::player_model::Arm::Chop { .. })),
        "somebody swinging at a block was drawn with their arm down"
    );
    assert!(
        (pose.limp - 170.0 / 255.0).abs() < 0.01,
        "the limp on the wire arrived as {:.2}",
        pose.limp
    );
    assert!(pose.limp_left, "a broken left leg arrived as a limp on the right");
    // ...and a sound player is a sound pose, so the field cannot be a
    // constant that happens to look right.
    players.apply_snapshot(2, &[PlayerState { limp: 0, ..state(7, 0.0) }], None);
    assert_eq!(players.players.get(&7).expect("the player").pose().limp, 0.0);
    // ...and the side follows the snapshot back to the right.
    players.apply_snapshot(3, &[PlayerState { limp: 170, limp_left: false, ..state(7, 0.0) }], None);
    assert!(!players.players.get(&7).expect("the player").pose().limp_left, "the left stuck");
}

/// **A remote player breaking a block is drawn with an arm that moves.**
///
/// The report was "не видно как игрок ломает": the snapshot said nothing
/// about a swing, so the figure beside a block coming apart stood still
/// until the block vanished. A second of frames, stepped the way the frame
/// loop steps them, against the same second of somebody standing there.
#[test]
fn a_remote_player_breaking_a_block_is_drawn_with_an_arm_that_moves() {
    let arm_travel = |digging: bool| {
        let mut players = RemotePlayers::default();
        let mut digger = state(7, 0.0);
        players.apply_snapshot(1, &[digger], None);
        digger.gesture.digging = digging;
        players.apply_snapshot(2, &[digger], None);
        let (mut low, mut high) = (f32::MAX, f32::MIN);
        for _ in 0..60 {
            players.tick(1.0 / 60.0);
            let figure = players.iter().next().expect("the digger is there");
            // What the eye follows: the haft in the hand.
            let angle = crate::logic::player_pose::haft_angle(&figure.rig);
            low = low.min(angle);
            high = high.max(angle);
        }
        high - low
    };
    let digging = arm_travel(true);
    assert!(digging > 0.8, "a player digging moved the haft {digging} radians in a second");
    let standing = arm_travel(false);
    assert!(standing < 0.1, "a player standing still moved their arm {standing} radians");
}

/// A blow seen on somebody else starts when the snapshot's count moves on,
/// is a thrust with a spear and a swing without, lasts as long as it does
/// in the striker's own hand, and is not drawn for a count that was
/// already standing when they came into view.
#[test]
fn a_blow_seen_on_another_player_is_their_weapons_own_length_and_starts_on_the_count() {
    use crate::logic::player_model::Arm;
    use primitive_shared::protocol::Action;
    use primitive_shared::types::BLOCK_FLINT_SPEAR;

    let mut players = RemotePlayers::default();
    let mut striker = state(3, 0.0);
    striker.outfit.holding = BLOCK_FLINT_SPEAR;
    striker.gesture.made(Action::Strike);
    players.apply_snapshot(1, &[striker], None);
    players.tick(0.0);
    let arm = |players: &RemotePlayers| players.iter().next().expect("the striker").pose().arm;
    assert_eq!(arm(&players), None, "a blow struck before they came into view was drawn");

    striker.gesture.made(Action::Strike);
    players.apply_snapshot(2, &[striker], None);
    assert!(matches!(arm(&players), Some(Arm::Thrust(_))), "a spear was not thrust: {:?}", arm(&players));
    let dt = 1.0 / 60.0;
    let mut seconds = 0.0;
    while arm(&players).is_some() {
        players.tick(dt);
        seconds += dt;
        assert!(seconds < 3.0, "a thrust never ended");
    }
    let expected = primitive_shared::combat::swing_seconds(Some(BLOCK_FLINT_SPEAR));
    assert!(
        (seconds - expected).abs() < 2.0 * dt,
        "a thrust lasted {seconds}s on another screen and {expected}s in the hand"
    );

    striker.outfit.holding = primitive_shared::types::BLOCK_AIR;
    striker.gesture.made(Action::Strike);
    players.apply_snapshot(3, &[striker], None);
    assert!(matches!(arm(&players), Some(Arm::Swing(_))), "a fist was not swung: {:?}", arm(&players));
}

#[test]
fn your_own_state_is_ignored() {
    let mut players = RemotePlayers::default();
    players.apply_snapshot(1, &[state(1, 0.0), state(2, 5.0)], Some(1));
    assert_eq!(players.len(), 1, "should not render yourself as a remote box");
}

#[test]
fn a_figure_is_drawn_between_the_two_snapshots_either_side_of_the_moment_shown() {
    // A walker a fifth of a block a tick, a frame a tick. Played back a
    // gap and a margin behind the newest (`PLAYBACK_MARGIN_MS`), the frame
    // after the sixth snapshot shows a moment between two of them --
    // neither of them, and not the newest.
    let mut players = RemotePlayers::default();
    players.set_tick_rate(20.0);
    for tick in 1..=6u64 {
        players.apply_snapshot(tick, &[state(2, 0.2 * tick as f32)], Some(1));
        players.tick(0.05);
    }
    let x = players.iter_positions().next().unwrap().x;
    assert!(x > 0.8 && x < 1.19, "expected a place behind the newest snapshot and past the fourth, got {x}");
    assert!(((x / 0.2).fract() - 0.5).abs() < 0.45, "the figure stands on a snapshot at {x}");

    // ...and a respawn a field away is not slid across the field.
    players.apply_snapshot(7, &[state(2, 60.0)], Some(1));
    players.tick(0.05);
    assert_eq!(players.iter_positions().next().unwrap().x, 60.0, "a jump was eased across the world");

    // A snapshot that was overtaken changes nothing.
    players.apply_snapshot(5, &[state(2, -40.0)], Some(1));
    players.tick(0.05);
    assert_eq!(players.iter_positions().next().unwrap().x, 60.0, "an old snapshot was drawn");
}

/// A standing player off the ground is drawn in the air: legs drawn up,
/// not walking.
#[test]
fn a_player_off_the_ground_is_drawn_in_the_air() {
    let mut players = RemotePlayers::default();
    players.set_tick_rate(20.0);
    players.apply_snapshot(1, &[PlayerState { on_ground: false, ..state(7, 0.0) }], None);
    players.apply_snapshot(2, &[PlayerState { on_ground: false, y: 30.3, ..state(7, 0.0) }], None);
    for _ in 0..12 {
        players.tick(1.0 / 60.0);
    }
    let figure = players.iter().next().expect("the jumper");
    assert!(figure.pose().air > 0.5, "a player off the ground was drawn with their feet down");
}

/// What each frame drew of a player walking along x at a walking pace and
/// turning, with snapshots at the server's twenty a second, applied the
/// way the frame loop applies them -- the socket drained, then `tick` --
/// and drawn through the frame's own rebuild rule.
struct Walk {
    frames: u32,
    legs: u32,
    turns: u32,
    pictures: u32,
    steps: Vec<f32>,
}

fn walk_past(fps: f32, seconds: f32) -> Walk {
    use crate::logic::player_pose::{joint_angle, Joint};
    const SNAPSHOT: f32 = 0.05;
    let frame = 1.0 / fps;
    let mut players = RemotePlayers::default();
    players.set_tick_rate(1.0 / SNAPSHOT);
    let (mut clock, mut next, mut tick) = (0.0f32, 0.0f32, 0u64);
    let gate = Instant::now();
    let mut last_rebuild: Option<Instant> = None;
    let mut last: Option<(glam::DVec3, f32, f32)> = None;
    let mut shown: Option<(glam::DVec3, f32, f32)> = None;
    let mut walk = Walk { frames: 0, legs: 0, turns: 0, pictures: 0, steps: Vec::new() };
    let mut index = 0u32;
    while clock < seconds {
        while next <= clock {
            tick += 1;
            let mut walker = state(7, WALKING * next);
            walker.yaw = next * 1.5;
            players.apply_snapshot(tick, &[walker], None);
            next += SNAPSHOT;
        }
        players.tick(frame);
        let figure = players.iter().next().expect("the walker");
        let pose = figure.pose();
        let here = (figure.interpolated_pos, joint_angle(Joint::LegRight, &pose), pose.yaw);
        // Half a second in, when the gait has come up to pace.
        if clock >= 0.5 {
            walk.frames += 1;
            if let Some(before) = last {
                walk.legs += u32::from((here.1 - before.1).abs() > 1e-6);
                walk.turns += u32::from((here.2 - before.2).abs() > 1e-6);
                walk.steps.push((here.0.x - before.0.x) as f32);
            }
            let now = gate + Duration::from_secs_f32(frame * index as f32);
            let due = crate::dynamic_rebuild_due(false, false, last_rebuild, now);
            if due {
                last_rebuild = Some(now);
            }
            if crate::figures_rebuild_due(due, !players.is_empty()) {
                walk.pictures += u32::from(shown != Some(here));
                shown = Some(here);
            }
        }
        last = Some(here);
        clock += frame;
        index += 1;
    }
    walk
}

/// **What a remote player's figure does frame by frame.**
///
/// ```text
/// cargo test -p primitive_client --lib \
///     what_a_walking_remote_player_looks_like_frame_by_frame -- --ignored --nocapture
/// ```
///
/// Before the playback, the same walk (paced against the wall clock,
/// because the old gait measured its speed on it):
///
/// ```text
/// 75 fps:  legs move on 20/s, yaw on 20/s, pictures 75/s, step 0.0416/0.0573/0.0755 m, cv 0.19
/// 144 fps: legs move on 20/s, yaw on 20/s, pictures 72/s, step 0.0212/0.0298/0.0391 m, cv 0.18
/// ```
#[test]
#[ignore = "a measurement"]
fn what_a_walking_remote_player_looks_like_frame_by_frame() {
    for fps in [75.0f32, 144.0] {
        let walk = walk_past(fps, 2.5);
        let seconds = walk.frames as f32 / fps;
        let mean = walk.steps.iter().sum::<f32>() / walk.steps.len() as f32;
        let (lo, hi) = walk.steps.iter().fold((f32::MAX, f32::MIN), |(a, b), &s| (a.min(s), b.max(s)));
        let cv = (walk.steps.iter().map(|s| (s - mean).powi(2)).sum::<f32>() / walk.steps.len() as f32).sqrt() / mean;
        println!(
            "[remote] {fps} fps: legs move on {:.0}/s, yaw on {:.0}/s, pictures of the figure {:.0}/s, step min/mean/max {:.4}/{:.4}/{:.4} m, cv {:.3}",
            walk.legs as f32 / seconds,
            walk.turns as f32 / seconds,
            walk.pictures as f32 / seconds,
            lo,
            mean,
            hi,
            cv
        );
    }
}

#[test]
fn a_walking_player_is_drawn_moving_on_every_frame_and_not_on_every_snapshot() {
    // **"модель игрока рендерится будто в 30 фпс".** With snapshots at
    // twenty a second the legs and the head moved on twenty frames a
    // second at any frame rate, the body surged on every snapshot (a
    // stride of 0.021 to 0.039 m a frame at 144), and at 144 the figure
    // was drawn anew on only 72 of the frames. See the measurement above.
    for fps in [75.0f32, 144.0] {
        let walk = walk_past(fps, 2.5);
        // Every frame counted is compared with the one before it, the
        // first of them included.
        let moved = walk.frames;
        assert_eq!(walk.legs, moved, "at {fps} fps the legs moved on {} of {moved} frames", walk.legs);
        assert_eq!(walk.turns, moved, "at {fps} fps the head turned on {} of {moved} frames", walk.turns);
        assert_eq!(walk.pictures, walk.frames, "at {fps} fps the figure was drawn on {} of {} frames", walk.pictures, walk.frames);
        let mean = walk.steps.iter().sum::<f32>() / walk.steps.len() as f32;
        let worst = walk.steps.iter().map(|s| (s - mean).abs() / mean).fold(0.0f32, f32::max);
        assert!(worst < 0.1, "at {fps} fps a frame's stride was {:.0}% off the walking pace", worst * 100.0);
    }
}

/// **What the other players cost a frame now that they are drawn on every
/// one**: playing them back, and building their figures and what they hold.
///
/// ```text
/// cargo test --release -p primitive_client --lib \
///     what_drawing_other_players_costs_a_frame -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a measurement: run in release"]
fn what_drawing_other_players_costs_a_frame() {
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::BLOCK_STONE_PICKAXE;
    let light = LightMap::new();
    let layers = FaceLayers::empty_for_test();
    for count in [1u64, 4, 10, 16] {
        let mut players = RemotePlayers::default();
        let states: Vec<PlayerState> = (0..count)
            .map(|i| {
                let mut someone = state(i + 2, i as f32 * 2.0);
                someone.outfit.holding = BLOCK_STONE_PICKAXE;
                someone
            })
            .collect();
        players.apply_snapshot(1, &states, Some(1));
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        let (mut held, mut held_indices, mut items, mut item_indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        const ROUNDS: u32 = 4000;
        let started = Instant::now();
        for _ in 0..ROUNDS {
            players.tick(1.0 / 144.0);
            vertices.clear();
            indices.clear();
            held.clear();
            held_indices.clear();
            items.clear();
            item_indices.clear();
            build_actor_mesh_into(&players, None, Vec3::ZERO, &light, &mut vertices, &mut indices);
            build_held_items_into(&players, Vec3::ZERO, &layers, &light, None, &mut held, &mut held_indices, &mut items, &mut item_indices);
        }
        println!(
            "[remote] {count} player(s): {:.3} ms a frame to play back and build",
            started.elapsed().as_secs_f64() * 1e3 / ROUNDS as f64
        );
    }
}

#[test]
fn a_player_who_walks_out_of_range_is_forgotten() {
    // No PlayerLeft arrives in this case -- they simply stop appearing
    // in snapshots -- so the timeout is the only thing stopping a
    // ghost hitbox from blocking the path forever.
    let mut players = RemotePlayers::default();
    players.apply_snapshot(1, &[state(2, 0.0)], Some(1));
    assert_eq!(players.len(), 1);

    if let Some(p) = players.players.get_mut(&2) {
        p.last_seen = Instant::now() - Duration::from_secs(10);
    }
    players.tick(0.016);
    assert_eq!(players.len(), 0);
}

/// Every player is closed geometry, and every player costs the same.
///
/// **It used to say "one box each", and that stopped being true**
/// when a player became six of them -- a head, a torso, two arms
/// and two legs. What the test was actually holding down is worth
/// keeping and is not the number one: that the mesh is closed
/// (six faces of four corners, six indices a face, per part), and
/// that two players cost exactly twice one. An open box shows the
/// inside of a player from behind, and a per-player cost that is
/// not flat is a field of players that gets slower for a reason
/// nobody notices until it is a room full.
#[test]
fn every_player_is_closed_geometry_and_costs_the_same_as_the_last() {
    let mut players = RemotePlayers::default();
    players.apply_snapshot(1, &[state(2, 0.0)], Some(1));
    let (one_v, one_i) = build_actor_mesh(&players);

    let parts = crate::logic::player_model::PARTS.len();
    assert_eq!(one_v.len(), parts * 24, "6 faces x 4 corners per part");
    assert_eq!(one_i.len(), parts * 36, "two triangles a face");

    players.apply_snapshot(2, &[state(2, 0.0), state(3, 4.0)], Some(1));
    let (two_v, two_i) = build_actor_mesh(&players);
    assert_eq!(two_v.len(), 2 * one_v.len(), "the second player cost a different amount");
    assert_eq!(two_i.len(), 2 * one_i.len());
}

/// What the snapshot says somebody is wearing is what the model is
/// asked to draw.
///
/// The seam this file exists to keep honest: the network knows what
/// a player has on, the model knows how to draw it, and the only
/// thing joining them is `pose()`. A field added to the wire and not
/// passed on is a change that compiles, runs, and does nothing.
#[test]
fn what_a_player_is_wearing_reaches_the_model_that_draws_them() {
    use primitive_shared::equipment::Slot;
    use primitive_shared::types::{BLOCK_AIR, BLOCK_LEATHER_BOOTS, BLOCK_STONE_PICKAXE};

    let mut dressed = state(2, 0.0);
    dressed.outfit.worn[Slot::Feet.index()] = BLOCK_LEATHER_BOOTS;
    dressed.outfit.holding = BLOCK_STONE_PICKAXE;

    let mut players = RemotePlayers::default();
    players.apply_snapshot(1, &[dressed], Some(1));
    let pose = players.iter().next().expect("the player").pose();
    assert_eq!(pose.outfit.worn_in(Slot::Feet), BLOCK_LEATHER_BOOTS);
    assert_eq!(pose.outfit.holding, BLOCK_STONE_PICKAXE);

    // ...and taking them off arrives too. A snapshot is the whole
    // truth about a player every tick, so an update that only ever
    // added would leave somebody visibly shod after they had put
    // their boots in a chest.
    players.apply_snapshot(2, &[state(2, 0.0)], Some(1));
    let pose = players.iter().next().expect("the player").pose();
    assert_eq!(pose.outfit.worn_in(Slot::Feet), BLOCK_AIR);
    assert!(pose.outfit.is_bare());
}

/// A dressed player costs more geometry than a bare one, and a
/// carried thing is drawn.
///
/// Deliberately weak about the *shape* -- that is
/// `player_model`'s to state -- and specific about the seam: the
/// mesh builders here have to hand the outfit on, and a builder
/// that quietly dropped it would leave every test in `player_model`
/// green and every player in the world naked.
#[test]
fn a_dressed_player_reaches_the_meshes_this_file_builds() {
    use primitive_shared::equipment::Slot;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{BLOCK_DIRT, BLOCK_IRON_CUIRASS};

    let mut players = RemotePlayers::default();
    players.apply_snapshot(1, &[state(2, 0.0)], Some(1));
    let (bare, _) = build_actor_mesh(&players);

    let mut dressed = state(2, 0.0);
    dressed.outfit.worn[Slot::Chest.index()] = BLOCK_IRON_CUIRASS;
    dressed.outfit.holding = BLOCK_DIRT;
    players.apply_snapshot(2, &[dressed], Some(1));
    let (worn, _) = build_actor_mesh(&players);
    // A garment is worn on the body, in the garments' picture: the same
    // boxes, some of them in another layer (`player.bbmodel`, the `<slot> over <part>` cubes).
    let garment = |vertices: &[ActorVertex]| {
        vertices.iter().filter(|v| v.light >> crate::logic::player_model::SKIN_LAYER_SHIFT == crate::logic::player_model::garment_layer(BLOCK_IRON_CUIRASS)).count()
    };
    assert_eq!(garment(&bare), 0);
    assert!(garment(&worn) > 0, "the cuirass was never drawn");

    // ...and the block in their hand goes down the world's own
    // pipeline rather than the actor one, which cannot reach the
    // block atlas at all.
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    let (mut item_vertices, mut item_indices) = (Vec::new(), Vec::new());
    build_held_items_into(
        &players,
        Vec3::ZERO,
        &FaceLayers::empty_for_test(),
        &LightMap::new(),
        None,
        &mut vertices,
        &mut indices,
        &mut item_vertices,
        &mut item_indices,
    );
    assert_eq!(vertices.len(), 24, "the block in their hand was not drawn");
}

/// The posed rank stands in front of the camera and stays there.
///
/// The hook is how every picture of a player model in this
/// repository is taken, and a hook that quietly stops working takes
/// the evidence with it. Two things are worth holding: the figures
/// are in front of the camera rather than behind it, and `tick` --
/// which drops anybody who has gone quiet -- does not take them.
#[test]
fn a_posed_rank_stands_in_front_of_the_camera_and_does_not_go_stale() {
    // The environment decides whether this runs at all, and a test
    // must not set one: the whole process shares it, and the other
    // tests in this binary run at the same time.
    let Some(count) = posed_players() else {
        return;
    };
    let mut players = RemotePlayers::default();
    let feet = Vec3::new(10.0, 64.0, -3.0);
    players.pose_for_a_photograph(feet, 0.0);
    assert_eq!(players.len() as u32, count);
    for p in players.iter() {
        assert!(
            p.interpolated_pos.x > f64::from(feet.x),
            "a yaw of zero looks along +X and the rank is at {}",
            p.interpolated_pos,
        );
    }
    players.tick(0.016);
    assert_eq!(players.len() as u32, count, "the rank went stale in one frame");
}

/// **Somebody who dies is seen lying down, once.** A dead player stood
/// over their own body on every other screen. Now a death that left a
/// body is drawn as that body alone -- the standing figure is gone, and
/// nobody walks into it or aims at it -- and a death that left nothing
/// is the figure itself fallen where it stood, lower than a standing
/// one and as long as it was tall.
#[test]
fn a_dead_player_is_drawn_lying_down_once_and_not_standing() {
    use primitive_shared::protocol::Posture;
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_CORPSE, CHUNK_VOLUME};
    let height = |vertices: &[ActorVertex]| {
        let low = vertices.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
        vertices.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max) - low
    };
    let mut players = RemotePlayers::default();
    let dead = PlayerState { x: 8.5, y: 30.0, z: 8.5, posture: Posture::Fallen, ..state(7, 0.0) };
    players.apply_snapshot(1, &[dead], None);
    assert_eq!(players.iter_positions().count(), 0, "a body is still a pillar to walk into");
    assert!(players.aimed_at((Vec3::new(4.0, 31.0, 8.5)).as_dvec3(), Vec3::X, 10.0).is_none(), "a body can be struck");

    // Nothing left behind: the figure falls where it stood.
    for _ in 0..60 {
        players.tick(1.0 / 60.0);
    }
    let mut chunks = crate::logic::chunk_manager::ChunkManager::new(4);
    chunks.insert(Chunk { pos: ChunkPos::new(0, 0), blocks: vec![BLOCK_AIR; CHUNK_VOLUME] });
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    build_actor_mesh_into(&players, Some(&chunks), Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    assert!(!vertices.is_empty(), "a player who died with nothing vanished");
    assert!(height(&vertices) < 0.8, "the dead player stands {} tall", height(&vertices));

    // A body in their column a cell below the feet: that is them.
    chunks.apply_block_update(8, 29, 8, BLOCK_CORPSE);
    for _ in 0..60 {
        players.tick(1.0 / 60.0);
    }
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    build_actor_mesh_into(&players, Some(&chunks), Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    assert_eq!(vertices.len(), crate::logic::player_model::PARTS.len() * 24, "not exactly one body is drawn");
    assert!(height(&vertices) < 0.8);
}

/// **A death is the crawl going still, in the dying player's own skin
/// and clothes** -- "при смерти модель резко меняется, хотя до этого
/// игрок ползал, текстура также меняется". The figure that crawled is the
/// figure that dies: no frame moves any corner of it further than a
/// frame of easing may, it wears the skin it crawled in and what the body
/// has on, and when they get up somewhere else the body they left is
/// still that figure, where it lay.
#[test]
fn a_player_who_dies_crawling_lies_still_as_themselves_and_their_body_stays_so() {
    use crate::logic::player_model::{garment_layer, skin_layer, SKIN_LAYER_SHIFT};
    use primitive_shared::equipment::Slot;
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_CORPSE, BLOCK_LEATHER_TUNIC, CHUNK_VOLUME};
    let mut chunks = crate::logic::chunk_manager::ChunkManager::new(4);
    chunks.insert(Chunk { pos: ChunkPos::new(0, 0), blocks: vec![BLOCK_AIR; CHUNK_VOLUME] });
    let mut tunic = Outfit::BARE;
    tunic.worn[Slot::Chest.index()] = BLOCK_LEATHER_TUNIC;
    let crawler = PlayerState { x: 8.5, y: 30.0, z: 8.5, posture: Posture::Crawling, skin: 3, outfit: tunic, ..state(7, 0.0) };
    let mut players = RemotePlayers::default();
    let draw = |players: &RemotePlayers, chunks: &crate::logic::chunk_manager::ChunkManager| {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        build_actor_mesh_into(players, Some(chunks), Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
        vertices
    };
    let mut tick = 1;
    for _ in 0..60 {
        players.apply_snapshot(tick, &[crawler], None);
        tick += 1;
        players.tick(1.0 / 60.0);
    }
    let mut last = draw(&players, &chunks);
    // Dead: the body in their column, wearing the tunic, and the line
    // the server sends of them bare -- everything went into the body.
    chunks.apply_block_update(8, 30, 8, BLOCK_CORPSE);
    chunks.note_body_worn((8, 30, 8), tunic.worn);
    let dead = PlayerState { posture: Posture::Fallen, outfit: Outfit::BARE, ..crawler };
    let mut largest = 0.0f32;
    for _ in 0..90 {
        players.apply_snapshot(tick, &[dead], None);
        tick += 1;
        players.tick(1.0 / 60.0);
        players.keep_the_dead(&chunks);
        let now = draw(&players, &chunks);
        assert_eq!(now.len(), last.len(), "the figure became another figure as it died");
        for (a, b) in last.iter().zip(&now) {
            largest = largest.max((Vec3::from(a.position) - Vec3::from(b.position)).length());
        }
        last = now;
    }
    assert!(largest < 0.12, "a corner of the dying figure jumped {largest:.2} blocks in one frame");
    let layers: Vec<u32> = last.iter().map(|v| v.light >> SKIN_LAYER_SHIFT).collect();
    assert!(layers.contains(&skin_layer(3)), "the dead figure is not in the skin they crawled in");
    let tunic_layer = garment_layer(BLOCK_LEATHER_TUNIC);
    assert!(layers.contains(&tunic_layer), "the dead figure lost the tunic the body wears");
    assert!(layers.iter().all(|&l| l == skin_layer(3) || l == tunic_layer), "the dead figure wears another skin");
    // Up again, a long way off: the body is the figure that lay there.
    let lying = last.clone();
    let risen = PlayerState { x: 300.5, posture: Posture::Standing, outfit: Outfit::BARE, ..crawler };
    players.apply_snapshot(tick, &[risen], None);
    players.tick(1.0 / 60.0);
    players.keep_the_dead(&chunks);
    let after: Vec<ActorVertex> =
        draw(&players, &chunks).into_iter().filter(|v| Vec3::from(v.position).x < 50.0).collect();
    assert_eq!(after.len(), lying.len(), "the body left behind is another figure");
    for (a, b) in lying.iter().zip(&after) {
        assert!((Vec3::from(a.position) - Vec3::from(b.position)).length() < 1e-3, "the body moved when its player got up");
        assert_eq!(a.light >> SKIN_LAYER_SHIFT, b.light >> SKIN_LAYER_SHIFT, "the body changed skin when its player got up");
    }
}

/// A world of air with a body on a stone floor at (8, 30, 8).
fn a_body_on_stone() -> crate::logic::chunk_manager::ChunkManager {
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_CORPSE, BLOCK_STONE, CHUNK_VOLUME};
    let mut chunks = crate::logic::chunk_manager::ChunkManager::new(4);
    chunks.insert(Chunk { pos: ChunkPos::new(0, 0), blocks: vec![BLOCK_AIR; CHUNK_VOLUME] });
    chunks.apply_block_update(8, 29, 8, BLOCK_STONE);
    chunks.apply_block_update(8, 30, 8, BLOCK_CORPSE);
    chunks
}

fn drawn(players: &RemotePlayers, chunks: &crate::logic::chunk_manager::ChunkManager) -> Vec<Vec3> {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    build_actor_mesh_into(players, Some(chunks), Vec3::ZERO, &LightMap::new(), &mut vertices, &mut indices);
    vertices.iter().map(|v| Vec3::from(v.position)).collect()
}

/// **A player who died floating over their body is drawn lying on it**, not
/// in the water a block over the box that opens it: the body goes down the
/// column to a floor (`corpse_cell`), and the figure has to go with it.
#[test]
fn a_dead_player_floating_over_their_body_is_drawn_lying_on_it() {
    let chunks = a_body_on_stone();
    let mut players = RemotePlayers::default();
    let floating = PlayerState { x: 8.5, y: 31.6, z: 8.5, posture: Posture::Fallen, ..state(7, 0.0) };
    for tick in 1..=30 {
        players.apply_snapshot(tick, &[floating], None);
        players.tick(1.0 / 60.0);
    }
    let lowest = drawn(&players, &chunks).iter().map(|p| p.y).fold(f32::MAX, f32::min);
    assert!((lowest - 30.0).abs() < 0.15, "the dead figure is drawn from {lowest}, the body lies at 30");
}

/// **The box a body is aimed at by holds every corner of the figure drawn
/// on it**, whoever is drawn there -- a body nobody here saw fall, and
/// somebody lying dead over it -- and reaches out of the cell, because the
/// figure does: a click at the head of what is on screen is a click at the
/// body (`ChunkManager::body_figures`).
#[test]
fn the_box_a_body_is_aimed_at_holds_every_corner_of_the_figure_drawn_on_it() {
    let mut chunks = a_body_on_stone();
    let mut players = RemotePlayers::default();
    let lying_there = PlayerState { x: 8.5, y: 30.0, z: 8.5, posture: Posture::Fallen, ..state(7, 1.0) };
    for (who, dead) in [("a body nobody saw fall", None), ("somebody lying dead over it", Some(lying_there))] {
        if let Some(dead) = dead {
            for tick in 1..=30 {
                players.apply_snapshot(tick, &[dead], None);
                players.tick(1.0 / 60.0);
            }
        }
        chunks.set_body_figures(body_figures(&players, &chunks));
        let figures: Vec<_> = chunks.body_figures().collect();
        assert_eq!(figures.len(), 1, "{who}: one body, {} boxes", figures.len());
        let (cell, (min, max)) = figures[0];
        assert_eq!(cell, (8, 30, 8));
        let corner = Vec3::new(8.0, 30.0, 8.0);
        for p in drawn(&players, &chunks) {
            let p = p - corner;
            assert!(
                (0..3).all(|axis| p[axis] >= min[axis] - 1e-3 && p[axis] <= max[axis] + 1e-3),
                "{who}: a corner of the figure at {p} is outside the box it is aimed at by, {min:?}..{max:?}"
            );
        }
        let reach = (max[0] - min[0]).max(max[2] - min[2]);
        assert!(reach > 1.2, "{who}: the figure is {reach} long, which no player lying down is");
    }
}

/// **The local player's hand hears about the mouthful the server let
/// them take**, once, and not about one made before the session began.
#[test]
fn the_local_players_own_confirmed_gesture_is_handed_to_their_hand_once() {
    use primitive_shared::protocol::Action;
    let mut players = RemotePlayers::default();
    let mut me = state(3, 0.0);
    me.gesture.made(Action::Strike);
    players.apply_snapshot(1, &[me], Some(3));
    assert_eq!(players.take_own_gesture(), None, "a gesture from before the session was replayed");
    me.gesture.made(Action::Eat);
    players.apply_snapshot(2, &[me], Some(3));
    players.apply_snapshot(3, &[me], Some(3));
    assert_eq!(players.take_own_gesture(), Some(Action::Eat));
    assert_eq!(players.take_own_gesture(), None);
    assert!(players.is_empty(), "the local player was drawn as somebody else");
}

#[test]
fn a_rider_is_drawn_on_the_saddle_of_the_horse_as_it_is_drawn_and_nobody_else_is() {
    use primitive_shared::horse::RIDER_LIFT;
    let mut players = RemotePlayers::default();
    players.set_tick_rate(20.0);
    let lift = f64::from(RIDER_LIFT);
    // Their snapshot has them a little behind the horse under them --
    // the two are eased at different rates -- and a second horse with a
    // rider on it stands a block and a half away.
    let rider = PlayerState { posture: primitive_shared::protocol::Posture::Mounted, y: 30.0 + lift, ..state(1, 10.3) };
    let walker = state(2, 10.3);
    players.apply_snapshot(1, &[rider, walker], None);
    players.tick(0.05);
    let under = glam::DVec3::new(10.0, 30.0, 0.0);
    let neighbour = glam::DVec3::new(10.0, 30.0, 1.5);
    let saddled = |feet, yaw| crate::logic::entities::Saddled { feet, yaw, heave: 0.0, stride: None };
    players.mount(&[saddled(neighbour, 2.0), saddled(under, 0.7)]);

    let drawn = &players.players[&1];
    assert!(
        (drawn.interpolated_pos - (under + glam::DVec3::Y * lift)).length() < 1e-9,
        "the rider was drawn at {:?}, not on the saddle of the horse under them",
        drawn.interpolated_pos
    );
    let hips = drawn.pose().yaw;
    assert!((hips - 0.7).abs() < 1e-6, "the rider sits facing {hips:.2} on a horse facing 0.70");
    // Somebody standing beside a ridden horse is not put on it.
    let beside = &players.players[&2];
    assert!(beside.interpolated_pos.y < 30.5, "a player on their feet was lifted onto a horse");
}

/// What one frame of a watcher's screen drew of somebody walking past, on
/// a connection with real clocks in it. See `walk_over_the_wire`.
pub(crate) struct Wire {
    /// How far the figure moved on each frame, in blocks.
    pub(crate) steps: Vec<f32>,
    /// How far behind the walker the figure was drawn, in seconds.
    pub(crate) lags: Vec<f32>,
}

/// A deterministic wobble in -1..1, so a measurement is the same twice.
fn wobble(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
    ((*seed >> 33) as f64 / f64::from(1u32 << 31)) * 2.0 - 1.0
}

/// **Somebody walking past, over a connection with three clocks in it.**
///
/// `walk_past` hands the figure one perfect snapshot a tick, and that is
/// the one thing a real connection never does. Here the walker's client
/// runs at `sender_fps`, each frame a little longer or shorter than the
/// last, and sends its place on the first frame a twentieth of a second
/// has gone by since the last time (`maybe_send_transform`); the server
/// ticks twenty times a second on its own clock, out of phase with that,
/// and snapshots whatever it last heard; and the snapshots reach the
/// watcher a network's delay later, a little more or less each time, where
/// the frame loop drains them and calls `tick`, as `lib.rs` does.
pub(crate) fn walk_over_the_wire(sender_fps: f64, watcher_fps: f64, seconds: f64) -> Wire {
    walk_over_the_wire_stamped(sender_fps, watcher_fps, seconds, true)
}

/// `walk_over_the_wire`, told whether the server carries the walker's own
/// clock on (`PlayerState::moved_at`) or sends a zero -- which plays the
/// samples back on the tick, as everything was before, and is how one
/// binary measures both.
pub(crate) fn walk_over_the_wire_stamped(sender_fps: f64, watcher_fps: f64, seconds: f64, stamped: bool) -> Wire {
    const TICK: f64 = 0.05;
    const SEND: f64 = 0.05;
    let pace = f64::from(WALKING);
    let mut seed = 7u64;
    // The walker's frames, and a transform on each one a twentieth of a
    // second has passed since the last: (sent at, where).
    let mut sent: Vec<(f64, f64)> = Vec::new();
    let (mut t, mut last) = (0.0f64, None::<f64>);
    while t < seconds + 1.0 {
        if last.is_none_or(|l| t - l >= SEND) {
            sent.push((t, pace * t));
            last = Some(t);
        }
        t += (1.0 + 0.04 * wobble(&mut seed)) / sender_fps;
    }
    // Thirty milliseconds to the server, give or take ten.
    let heard: Vec<(f64, f64, f64)> = sent.iter().map(|&(at, x)| (at + 0.03 + 0.01 * wobble(&mut seed), at, x)).collect();
    // The server's ticks, on a clock of its own: what it last heard, sent
    // on, forty milliseconds to the watcher give or take fifteen -- with
    // the moment it was taken brought onto the server's clock as
    // `players::Moved` brings it (milliseconds, from a thousand so no
    // stamp is the zero that means "the tick").
    let mut snapshots: Vec<(f64, u64, f64, u32)> = Vec::new();
    let (mut tick, mut at) = (0u64, 0.017f64);
    let mut moved = primitive_server_like::Moved::default();
    while at < seconds + 1.0 {
        tick += 1;
        if let Some(&(arrived, sent_at, x)) = heard.iter().rfind(|h| h.0 <= at) {
            let stamp = moved.heard((sent_at * 1000.0) as u32 + 1000, (arrived * 1000.0) as u32 + 1000);
            snapshots.push((at + 0.04 + 0.015 * wobble(&mut seed), tick, x, if stamped { stamp } else { 0 }));
        }
        at += TICK;
    }
    snapshots.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut players = RemotePlayers::default();
    players.set_tick_rate((1.0 / TICK) as f32);
    let mut wire = Wire { steps: Vec::new(), lags: Vec::new() };
    let (mut clock, mut next, mut drawn) = (0.0f64, 0usize, None::<f64>);
    while clock < seconds {
        while next < snapshots.len() && snapshots[next].0 <= clock {
            let (_, tick, x, moved_at) = snapshots[next];
            let walker = PlayerState { x, moved_at, ..state(7, 0.0) };
            players.apply_snapshot(tick, &[walker], None);
            next += 1;
        }
        let dt = (1.0 + 0.04 * wobble(&mut seed)) / watcher_fps;
        players.tick(dt as f32);
        clock += dt;
        if let Some(figure) = players.iter().next() {
            let x = figure.interpolated_pos.x;
            if clock > 1.0 {
                if let Some(before) = drawn {
                    wire.steps.push((x - before) as f32);
                }
                wire.lags.push(((pace * clock - x) / pace) as f32);
            }
            drawn = Some(x);
        }
    }
    wire
}

/// The server's half of `PlayerState::moved_at`, as the measurement needs
/// it: the smallest gap between a transform being taken and arriving is
/// what brings the sender's clock onto the server's. A copy of
/// `primitive_server::net::players::Moved::heard` in miniature -- the
/// client cannot see the server's crate -- pinned to it by
/// `another_player_walks_on_every_frame_over_a_real_connection` agreeing
/// with the server's own test of the same.
mod primitive_server_like {
    #[derive(Default)]
    pub(super) struct Moved {
        offset: Option<i64>,
    }
    impl Moved {
        pub(super) fn heard(&mut self, sent: u32, now: u32) -> u32 {
            let gap = i64::from(now) - i64::from(sent);
            let offset = self.offset.map_or(gap, |o| o.min(gap));
            self.offset = Some(offset);
            (i64::from(sent) + offset) as u32
        }
    }
}

/// **Another player walks on every frame, over a real connection**: at
/// sixty and at a hundred and forty-four, with the walker at either, the
/// figure stands still on no more than one frame in two hundred while
/// they walk -- a snapshot the network held up longer than the playback
/// waits -- and no frame's step is more than half again the mean, where
/// the tick-by-tick playback stood still on 8 to 22 frames a second and
/// stepped up to 2.4 times the mean ("анимация работает будто в 30 фпс").
#[test]
fn another_player_walks_on_every_frame_over_a_real_connection() {
    for (sender, watcher) in [(60.0, 60.0), (60.0, 144.0), (144.0, 144.0), (144.0, 60.0)] {
        let wire = walk_over_the_wire(sender, watcher, 6.0);
        let mean = wire.steps.iter().sum::<f32>() / wire.steps.len() as f32;
        let still = wire.steps.iter().filter(|&&s| s < mean * 0.25).count();
        let mut sorted = wire.steps.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let nearly_worst = sorted[sorted.len() * 99 / 100];
        assert!(still * 200 <= wire.steps.len(), "walker at {sender}, watcher at {watcher}: the figure stood still on {still} frames of {}", wire.steps.len());
        assert!(nearly_worst < mean * 1.5, "walker at {sender}, watcher at {watcher}: one frame in a hundred stepped {:.2} of the mean", nearly_worst / mean);
        let lag = wire.lags.iter().sum::<f32>() / wire.lags.len() as f32;
        assert!(lag < 0.25, "the figure is drawn {:.0} ms behind the walker", lag * 1e3);
    }
}

/// **What another player's walk looks like over a real connection.**
///
/// ```text
/// cargo test -p primitive_client --lib \
///     what_another_player_s_walk_looks_like_over_the_wire -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a measurement"]
fn what_another_player_s_walk_looks_like_over_the_wire() {
    for ((sender, watcher), stamped) in [(60.0, 60.0), (60.0, 144.0), (144.0, 144.0), (144.0, 60.0)]
        .into_iter()
        .flat_map(|rates| [(rates, false), (rates, true)])
    {
        let wire = walk_over_the_wire_stamped(sender, watcher, 6.0, stamped);
        print!("{} ", if stamped { "after: " } else { "before:" });
        let n = wire.steps.len() as f32;
        let mean = wire.steps.iter().sum::<f32>() / n;
        let (lo, hi) = wire.steps.iter().fold((f32::MAX, f32::MIN), |(a, b), &s| (a.min(s), b.max(s)));
        let stalls = wire.steps.iter().filter(|&&s| s < mean * 0.25).count();
        let cv = (wire.steps.iter().map(|s| (s - mean).powi(2)).sum::<f32>() / n).sqrt() / mean;
        let lag = wire.lags.iter().sum::<f32>() / wire.lags.len() as f32;
        println!(
            "[wire] walker {sender} fps, watcher {watcher} fps: step min/mean/max {lo:.4}/{mean:.4}/{hi:.4} m, cv {cv:.2}, frames standing still {stalls} of {n} ({:.1}/s), drawn {:.0} ms behind",
            stalls as f32 / (n / watcher as f32),
            lag * 1e3
        );
    }
}

/// **What another player's arm does while they dig, frame by frame**:
/// how far it is raised at the most and the least, the most it turns in
/// one frame, and where the haft in the hand points at the top of the
/// blow -- in degrees from straight down, forward positive.
///
/// ```text
/// cargo test -p primitive_client --lib \
///     what_another_player_s_arm_does_while_they_dig -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a measurement"]
fn what_another_player_s_arm_does_while_they_dig() {
    use primitive_shared::protocol::Action;
    for (what, held, strike) in [
        ("digging, a stone pick", primitive_shared::types::BLOCK_STONE_PICKAXE, false),
        ("digging, an iron pick", primitive_shared::types::BLOCK_IRON_PICKAXE, false),
        ("striking, a stone axe", primitive_shared::types::BLOCK_STONE_AXE, true),
    ] {
        for fps in [60.0f32, 144.0] {
            let mut players = RemotePlayers::default();
            players.set_tick_rate(20.0);
            let mut digger = state(7, 0.0);
            digger.outfit.holding = held;
            players.apply_snapshot(1, &[digger], None);
            digger.gesture.digging = !strike;
            let (mut low, mut high, mut jump) = (f32::MAX, f32::MIN, 0.0f32);
            let (mut haft_low, mut haft_high) = (f32::MAX, f32::MIN);
            let mut last: Option<f32> = None;
            let mut tick = 1u64;
            let mut clock = 0.0f32;
            let mut next_strike = 0.0f32;
            while clock < 3.0 {
                if strike && clock >= next_strike {
                    digger.gesture.made(Action::Strike);
                    next_strike += primitive_shared::combat::swing_seconds(Some(held));
                }
                tick += 1;
                players.apply_snapshot(tick, &[digger], None);
                let frames = (0.05 * fps).round() as u32;
                for _ in 0..frames {
                    players.tick(1.0 / fps);
                    clock += 1.0 / fps;
                    // The arm as drawn this frame: the shoulder, and the
                    // haft in the hand that the eye follows.
                    let rig = players.iter().next().expect("the digger").rig;
                    let angle = rig.shoulder[0][0];
                    let haft = crate::logic::player_pose::haft_angle(&rig);
                    if clock > 0.5 {
                        low = low.min(angle);
                        high = high.max(angle);
                        haft_low = haft_low.min(haft);
                        haft_high = haft_high.max(haft);
                        if let Some(before) = last {
                            jump = jump.max((haft - before).abs());
                        }
                    }
                    last = Some(haft);
                }
            }
            println!(
                "[arm] {what} at {fps} fps: the shoulder between {:.0} and {:.0} degrees; the haft between {:.0} and {:.0} degrees from straight down, at most {:.1} degrees in one frame",
                low.to_degrees(),
                high.to_degrees(),
                haft_low.to_degrees(),
                haft_high.to_degrees(),
                jump.to_degrees(),
            );
        }
    }
}

/// A rider on another player's screen, looking `look` off the way their
/// horse faces, a second after they turned to it: the hips, and the turn of
/// the shoulders and the head on them.
fn a_rider_looking(look: f32) -> (f32, f32) {
    use primitive_shared::horse::RIDER_LIFT;
    let mut players = RemotePlayers::default();
    players.set_tick_rate(20.0);
    let horse_yaw = 0.4;
    let under = glam::DVec3::new(10.0, 30.0, 0.0);
    let saddled = crate::logic::entities::Saddled { feet: under, yaw: horse_yaw, heave: 0.0, stride: None };
    let mut rider = PlayerState { posture: primitive_shared::protocol::Posture::Mounted, y: 30.0 + f64::from(RIDER_LIFT), ..state(1, 10.0) };
    rider.yaw = horse_yaw + look;
    for tick in 1..=20u64 {
        players.apply_snapshot(tick, &[rider], None);
        for _ in 0..3 {
            players.tick(1.0 / 60.0);
            players.mount(std::slice::from_ref(&saddled));
        }
    }
    let drawn = &players.players[&1];
    let pose = drawn.pose();
    let hips = crate::logic::player_pose::shortest_turn(horse_yaw, pose.yaw);
    // The neck and the hips turn the figure's way, which is the yaw's the
    // other way round (`player_pose::rig`).
    (hips, -(drawn.rig.twist + drawn.rig.head[1]))
}

/// "Анимации странные": a rider who looked aside was drawn sitting the
/// horse sideways, a leg out through its neck, and one who looked behind
/// sat it backwards -- the hips followed the look as a walker's do. Astride
/// the hips are the horse's, and the shoulders and the neck turn on them as
/// far as a rider's do (`RIDER_LOOK`), and no further.
#[test]
fn a_rider_who_looks_round_sits_the_horse_its_way_and_turns_only_shoulders_and_head() {
    use crate::logic::player_pose::RIDER_LOOK;
    for degrees in [60.0f32, 90.0, 150.0, 180.0, -90.0, -150.0] {
        let look = degrees.to_radians();
        let (hips, turned) = a_rider_looking(look);
        assert!(hips.abs() < 1e-3, "looking {degrees} degrees round, the rider's hips turned {:.1} degrees off the horse", hips.to_degrees());
        let wanted = look.clamp(-RIDER_LOOK, RIDER_LOOK);
        assert!(
            (turned - wanted).abs() < 0.05,
            "looking {degrees} degrees round, the shoulders and the head turned {:.1} degrees, not {:.1}",
            turned.to_degrees(),
            wanted.to_degrees()
        );
    }
}

/// "Корпус не качается с лошадью": put on the horse's feet alone, a rider
/// stayed level while the back under them came up and went down twice a
/// stride at a trot and a gallop. Their seat goes with the heave
/// (`Saddled::heave`) and their own rise with the horse's stride.
#[test]
fn a_rider_goes_up_and_down_with_the_horse_s_back_and_on_its_stride() {
    use primitive_shared::horse::RIDER_LIFT;
    let mut players = RemotePlayers::default();
    players.set_tick_rate(20.0);
    let feet = glam::DVec3::new(10.0, 30.0, 0.0);
    let rider = PlayerState { posture: primitive_shared::protocol::Posture::Mounted, y: 30.0 + f64::from(RIDER_LIFT), ..state(1, 10.0) };
    players.apply_snapshot(1, &[rider], None);
    for (heave, stride) in [(0.0f32, 0.1f32), (0.08, 0.25), (0.03, 0.6)] {
        players.tick(1.0 / 60.0);
        players.mount(&[crate::logic::entities::Saddled { feet, yaw: 0.0, heave, stride: Some(stride) }]);
        let drawn = &players.players[&1];
        let seat = drawn.interpolated_pos.y - feet.y - f64::from(RIDER_LIFT);
        assert!((seat - f64::from(heave)).abs() < 1e-6, "the horse's back was up {heave:.2} and the rider {seat:.3}");
        let phase = drawn.pose().phase;
        assert!((phase - stride).abs() < 1e-6, "the horse was {stride:.2} through its stride and the rider {phase:.2}");
    }
}

/// What a watcher's screen drew of a rower and a passenger on a raft under
/// way: the passenger glancing half a radian off the bow a second in, the
/// rower looking a radian off it the whole time. The rower's hips against
/// the bow, the passenger's body against where it stood on the deck before
/// the glance, and the fastest either was drawn walking, in blocks a
/// second -- every frame of the last second.
struct Aboard {
    rower_hips: f32,
    passenger_turned: f32,
    walking: f32,
}

fn a_raft_under_way() -> Aboard {
    use crate::logic::player_pose::shortest_turn;
    use primitive_shared::protocol::Posture;
    use primitive_shared::raft::Body;
    let mut players = RemotePlayers::default();
    players.set_tick_rate(20.0);
    // Rowed along its bow at a block and a half a second, coming round at a
    // fifth of a radian a second.
    let raft_at = |seconds: f64| {
        let yaw = 0.3 + 0.2 * seconds as f32;
        let along = 1.5 * seconds;
        let mut body = Body::at_rest(10.0 + along * f64::from(yaw.cos()), 29.6, along * f64::from(yaw.sin()), yaw);
        body.spin = 0.2;
        body
    };
    let (stern, amidships) = ([-0.9f32, 0.0, 0.0], [0.6f32, 0.0, 0.3]);
    let dt = 1.0 / 60.0;
    let mut out = Aboard { rower_hips: 0.0, passenger_turned: 0.0, walking: 0.0 };
    let mut passenger_before = None;
    for frame in 0..240 {
        let seconds = f64::from(frame) * f64::from(dt);
        let tick = (seconds * 20.0) as u64;
        let latest = raft_at(tick as f64 / 20.0);
        if frame % 3 == 0 {
            let place = |id, local: [f32; 3], posture, look: f32| {
                let [x, y, z] = latest.world_of(local);
                PlayerState { x, y, z, yaw: latest.yaw + look, posture, ..state(id, 0.0) }
            };
            let glance = if seconds >= 1.0 { 0.5 } else { 0.0 };
            players.apply_snapshot(tick + 1, &[place(1, stern, Posture::Sitting, 1.0), place(2, amidships, Posture::Standing, glance)], None);
        }
        players.tick(dt);
        let now = raft_at(seconds);
        players.ride(&[crate::logic::riding::RaftPose { id: 7, now, latest }], dt);
        let (rower, passenger) = (players.players[&1].pose(), players.players[&2].pose());
        if frame == 59 {
            passenger_before = Some(shortest_turn(now.yaw, passenger.yaw));
        }
        if frame >= 180 {
            out.rower_hips = out.rower_hips.max(shortest_turn(now.yaw, rower.yaw).abs());
            let turned = shortest_turn(now.yaw, passenger.yaw) - passenger_before.expect("a second in");
            out.passenger_turned = out.passenger_turned.max(turned.abs());
            out.walking = out.walking.max(rower.speed).max(passenger.speed);
        }
    }
    out
}

/// "На плоту игрок не поворачивается вместе с ним", seen from the shore:
/// the deck carries the feet of everybody on it, and a figure played back
/// along the raft's travel was a figure walking -- a rower shuffling on the
/// stern and turning to wherever they looked, a passenger who glanced aside
/// swung round on their heels. The deck's travel is the deck's
/// (`RemotePlayers::ride`), as it is for the player's own body
/// (`OwnBody::carried`): the rower sits facing the bow, and nobody standing
/// still on a moving raft walks.
#[test]
fn a_rower_and_a_passenger_on_a_raft_under_way_sit_and_stand_and_do_not_walk() {
    let aboard = a_raft_under_way();
    assert!(aboard.rower_hips < 0.05, "the rower sat {:.2} rad off the bow", aboard.rower_hips);
    assert!(aboard.passenger_turned < 0.05, "the passenger turned {:.2} rad on the deck at a glance", aboard.passenger_turned);
    assert!(aboard.walking < crate::logic::player_pose::STANDING, "somebody standing still on the raft was drawn walking at {:.2} blocks a second", aboard.walking);
}
