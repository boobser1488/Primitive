/// **The twitch, stated as a property.** The glide used to start when a
/// packet was read and end one server tick later, so a packet five
/// milliseconds late left the animal standing on its target for a frame
/// and then covering the next tick's ground in what was left of it --
/// measured at one stalled frame in eight, on every animal at once.
/// Snapshots are *made* on a rhythm and *arrive* with the jitter of a
/// sleeping server thread and a socket read once a frame, so the
/// schedule has to keep the rhythm and not the arrivals.
#[test]
fn a_snapshot_that_arrives_early_or_late_still_leaves_the_body_somewhere_to_go() {
    let interval = Duration::from_millis(50);
    let start = Instant::now();
    // Arrivals wobbling by a third of a tick either way, the way they do
    // between a server on a fifteen-millisecond timer and a client that
    // reads its socket once a frame.
    let wobble = [0i64, 12, -9, 15, -14, 7, -3, 11, -12, 4];
    let mut due = None;
    let mut spans = Vec::new();
    let mut ends = Vec::new();
    for (i, off) in wobble.iter().enumerate() {
        let arrival = start + interval * (i as u32 + 1);
        let arrival = if *off >= 0 {
            arrival + Duration::from_millis(*off as u64)
        } else {
            arrival - Duration::from_millis(off.unsigned_abs())
        };
        let span = playout_span(due, arrival, interval);
        assert!(
            span >= Duration::from_millis(25),
            "snapshot {i} was given {span:?} to cross a whole tick of ground, which is a lurch"
        );
        due = Some(arrival + span);
        spans.push(span);
        ends.push(arrival + span);
    }
    // The schedule tracks the server rather than the arrivals: over ten
    // snapshots the ends stay within a slack of the rhythm they were
    // made on, however the packets were bunched.
    for (i, end) in ends.iter().enumerate() {
        let rhythm = ends[0] + interval * i as u32;
        let off = if *end > rhythm { *end - rhythm } else { rhythm - *end };
        assert!(
            off <= PLAYOUT_SLACK,
            "snapshot {i} was drawn {off:?} off the server's rhythm"
        );
    }
    assert!(
        spans.iter().any(|s| *s != interval),
        "nothing about this test's jitter reached the glide at all"
    );
}

/// ...and the same thing end to end: with the snapshots arriving raggedly
/// the drawn position keeps moving every frame, rather than freezing on
/// one and jumping on the next.
#[test]
fn a_walking_animal_is_drawn_moving_on_every_frame_however_the_packets_land() {
    use primitive_shared::animals::Species;
    use primitive_shared::protocol::Attitude;
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    let interval = Duration::from_millis(50);
    let start = Instant::now();
    let at = |tick: u64| {
        vec![EntityState {
            id: 1,
            kind: EntityKind::Animal {
                species: Species::Deer,
                yaw: 0.0,
                hurt: 0.0,
                attitude: Attitude::Easy,
                growth: u8::MAX,
                tack: 0,
                glance: 0,
            },
            // Four blocks a second, along +X.
            x: tick as f64 * 0.2,
            y: 20.0,
            z: 0.0,
        }]
    };
    // A ragged network against a steady sixty frames a second: the
    // packets land where they land and the frames are drawn on their own
    // clock, which is the arrangement the game is in.
    let wobble = [0u64, 13, 4, 16, 2, 9, 15, 1, 11, 6];
    let arrivals: Vec<Instant> = wobble
        .iter()
        .enumerate()
        .map(|(i, off)| start + interval * (i as u32 + 1) + Duration::from_millis(*off))
        .collect();
    let mut next = 0;
    let mut drawn: Vec<(Instant, f64)> = Vec::new();
    let mut frame = start;
    while frame < *arrivals.last().expect("arrivals") {
        while next < arrivals.len() && arrivals[next] <= frame {
            entities.apply_snapshot_at(next as u64 + 1, &at(next as u64 + 1), arrivals[next]);
            next += 1;
        }
        if let Some(entity) = entities.entities.get(&1) {
            drawn.push((frame, entity.drawn(frame).x));
        }
        frame += Duration::from_millis(16);
    }
    // Past the first two snapshots -- an entity seen for the first time
    // is placed, not eased -- every frame moves it on.
    let moving = &drawn[drawn.len() / 2..];
    for pair in moving.windows(2) {
        let step = pair[1].1 - pair[0].1;
        assert!(
            step > 0.01,
            "the deer was drawn at {:.3} and then at {:.3}: a frame it stood still on",
            pair[0].1,
            pair[1].1
        );
    }
}

/// **The walk phase does not jump when a packet lands.** The legs are
/// swung from distance covered, and the distance is billed a glide at a
/// time; billing a whole glide for one that was only part drawn skips
/// whatever was left of it, and a leg that skips once a packet is the
/// strobe the whole distance-driven gait exists to avoid.
#[test]
fn the_walk_phase_is_continuous_across_a_server_update() {
    use primitive_shared::animals::Species;
    use primitive_shared::protocol::Attitude;
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    let interval = Duration::from_millis(50);
    let start = Instant::now();
    let at = |tick: u64| {
        vec![EntityState {
            id: 1,
            kind: EntityKind::Animal {
                species: Species::Deer,
                yaw: 0.0,
                hurt: 0.0,
                attitude: Attitude::Easy,
                growth: u8::MAX,
                tack: 0,
                glance: 0,
            },
            x: tick as f64 * 0.2,
            y: 20.0,
            z: 0.0,
        }]
    };
    let mut worst: f32 = 0.0;
    let mut before = 0.0f32;
    for tick in 1..=8u64 {
        let arrival = start + interval * tick as u32;
        // What the last frame before the packet was read drew, and
        // what the first frame after it draws: the same instant, either
        // side of the update.
        if tick > 2 {
            let entity = entities.entities.get(&1).expect("the deer");
            before = entity.gait(arrival).0;
        }
        entities.apply_snapshot_at(tick, &at(tick), arrival);
        if tick > 2 {
            let entity = entities.entities.get(&1).expect("the deer");
            let after = entity.gait(arrival).0;
            worst = worst.max((after - before).abs());
        }
    }
    // A millimetre of walking: a twentieth of what one frame of a walk
    // covers, and nothing an eye can find.
    assert!(
        worst < 0.001,
        "the walk phase jumped {worst:.4} blocks when a snapshot landed"
    );
}

/// **A turn to the right leans right, and a turn to the left leans
/// left**, measured on the drawn geometry and not on the number that
/// makes it -- because the number is what was wrong. `Entity::turning`
/// is positive when the yaw grows, which is a turn to the animal's
/// right; the pose's roll takes the top of the model to its left. The
/// two were multiplied together, so every animal in the world banked
/// *out* of every corner: "наклоняются в одну сторону", whichever way
/// they went.
#[test]
fn a_turn_to_the_right_leans_the_body_right_and_a_turn_to_the_left_leans_it_left() {
    use primitive_shared::animals::Species;
    use primitive_shared::protocol::Attitude;
    // The top of the drawn body, across the animal: at a yaw of nought
    // it faces +X and its right hand is +Z (`Camera::right_horizontal`),
    // so a bank to its right takes the top of it toward +Z.
    let tops_at = |turn: f32| {
        let mut entities = Entities::default();
        entities.set_tick_rate(20.0);
        let at = |yaw: f32, x: f64| {
            vec![EntityState {
                id: 1,
                kind: EntityKind::Animal {
                    species: Species::Deer,
                    yaw,
                    hurt: 0.0,
                    attitude: Attitude::Easy,
                    growth: u8::MAX,
                    tack: 0,
                    glance: 0,
                },
                x,
                y: 20.0,
                z: 0.0,
            }]
        };
        // Running, and turning `turn` radians in one server tick.
        entities.apply_snapshot(1, &at(0.0, 0.0));
        entities.apply_snapshot(2, &at(turn, 0.3));
        // A whole second of easing, so the bank has fully come over.
        entities.tick(1.0);
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        entities.build_meshes_into(
            Vec3::ZERO,
            &FaceLayers::empty_for_test(),
            &LightMap::new(),
            None,
            &mut vertices,
            &mut indices,
            &mut Vec::new(),
            &mut Vec::new(),
        );
        assert!(!vertices.is_empty(), "no deer was drawn");
        // The mean z of everything drawn above the animal's middle.
        let high: Vec<&Vertex> = vertices.iter().filter(|v| v.position[1] > 20.0).collect();
        let sum: f32 = high.iter().map(|v| v.position[2]).sum();
        sum / high.len() as f32
    };
    let straight = tops_at(0.0);
    let right = tops_at(0.3);
    let left = tops_at(-0.3);
    assert!(
        right > straight + 0.01,
        "turning right, the top of the deer sat at {right:.3} against {straight:.3} running straight: it leant the wrong way"
    );
    assert!(
        left < straight - 0.01,
        "turning left, the top of the deer sat at {left:.3} against {straight:.3} running straight: it leant the wrong way"
    );
}

/// **A blow does not always tip an animal the same way.** The side a hit
/// came from is not on the wire, so the flinch used to roll every animal
/// the same way every time -- a herd being driven all leaning together.
/// The side is drawn per blow on the client that sees it.
#[test]
fn a_second_blow_does_not_always_throw_an_animal_the_same_way() {
    use primitive_shared::animals::Species;
    use primitive_shared::protocol::Attitude;
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    let mut sides = Vec::new();
    let mut tick = 0u64;
    // Twelve animals, each hit once: what a player driving a herd sees.
    for id in 1..=12u64 {
        let at = |hurt: f32| {
            vec![EntityState {
                id,
                kind: EntityKind::Animal {
                    species: Species::Deer,
                    yaw: 0.0,
                    hurt,
                    attitude: Attitude::Easy,
                    growth: u8::MAX,
                    tack: 0,
                    glance: 0,
                },
                x: 0.0,
                y: 20.0,
                z: 0.0,
            }]
        };
        tick += 1;
        entities.apply_snapshot(tick, &at(0.0));
        tick += 1;
        entities.apply_snapshot(tick, &at(1.0));
        sides.push(entities.entities.get(&id).expect("the deer").flinch_side);
    }
    assert!(
        sides.contains(&1.0) && sides.contains(&-1.0),
        "a dozen animals were all thrown the same way: {sides:?}"
    );
}

/// **A diagnostic, not a guard**: plays a scripted animal through the
/// client's own interpolation on a real clock, with the snapshots
/// arriving as they do in the game (a frame's worth of jitter on the way
/// in), and prints, per frame, what the model would be handed.
///
/// ```text
/// cargo test -p primitive_client --lib what_an_animal_is_handed_frame_by_frame -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a diagnostic: sleeps through three seconds of frames and prints a table"]
fn what_an_animal_is_handed_frame_by_frame() {
    use primitive_shared::animals::Species;
    use primitive_shared::protocol::Attitude;
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    let (mut x, mut z, mut yaw) = (0.0f64, 0.0f64, 0.0f32);
    let mut tick = 0u64;
    let dt = 0.05f32;
    let mut jitter = 7u64;
    let start = Instant::now();
    let mut next_packet = start;
    let mut last_frame = start;
    let mut last_draw = (0.0f64, 0.0f64);
    println!("    t  frame   moved   speed  turning     lean    swing    yaw");
    loop {
        let now = Instant::now();
        let t = now.duration_since(start).as_secs_f32();
        if t > 3.0 {
            break;
        }
        if now >= next_packet {
            let speed = if t < 2.4 { 4.0 } else { 0.0 };
            let turn = if (0.6..1.0).contains(&t) {
                3.5
            } else if (1.6..2.0).contains(&t) {
                -3.5
            } else {
                0.0
            };
            yaw = (yaw + turn * dt).rem_euclid(std::f32::consts::TAU);
            x += f64::from(yaw.cos() * speed * dt);
            z += f64::from(yaw.sin() * speed * dt);
            tick += 1;
            entities.apply_snapshot(
                tick,
                &[EntityState {
                    id: 1,
                    kind: EntityKind::Animal {
                        species: Species::Deer,
                        yaw,
                        hurt: 0.0,
                        attitude: Attitude::Easy,
                        growth: u8::MAX,
                        tack: 0,
                        glance: 0,
                    },
                    x,
                    y: 20.0,
                    z,
                }],
            );
            jitter = jitter.wrapping_mul(6364136223846793005).wrapping_add(1);
            let wobble = (jitter >> 33) % 17;
            next_packet = now + Duration::from_millis(42 + wobble);
        }
        let frame_dt = now.duration_since(last_frame).as_secs_f32();
        last_frame = now;
        entities.tick(frame_dt);
        let entity = entities.entities.get(&1).expect("the deer");
        let at = entity.drawn(now);
        let motion = entity.motion(now);
        let moved = ((at.x - last_draw.0).powi(2) + (at.z - last_draw.1).powi(2)).sqrt();
        last_draw = (at.x, at.z);
        let pace = if motion.speed < 0.6 { 0.0 } else { (motion.speed / 4.0).clamp(0.35, 1.0) };
        let lean = motion.lean.unwrap_or(0.0);
        let swing = (motion.walked * 2.0).sin() * 0.7 * pace;
        println!(
            "{t:5.2} {frame_dt:6.4} {moved:7.4} {:7.3} {:8.3} {lean:8.3} {swing:8.3} {:6.2}",
            motion.speed,
            motion.turning,
            entity.drawn_yaw(now),
        );
        std::thread::sleep(Duration::from_millis(16));
    }
}


#[test]
fn a_knife_set_down_points_the_way_its_player_was_looking() {
    // The facing the server writes is the one a block put down by that
    // look gets (`Facing::toward_viewer`); lying flat, the corner-to-
    // corner line a tool is drawn along -- the picture's up and right
    // together -- has to run along the look, point away.
    use primitive_shared::types::{faced, Facing, BLOCK_SET_DOWN};
    for quarter in 0..4 {
        let look = quarter as f32 * std::f32::consts::FRAC_PI_2;
        let yaw = set_down_yaw(faced(BLOCK_SET_DOWN, Facing::toward_viewer(look)));
        // `append_tipped`: lying, the picture's up is (sin, -cos) on
        // (x, z) and its right is (cos, sin).
        let (sin, cos) = yaw.sin_cos();
        let along = Vec3::new(sin + cos, 0.0, sin - cos).normalize();
        let wanted = Vec3::new(look.cos(), 0.0, look.sin());
        assert!(
            along.dot(wanted) > 0.999,
            "looking along {wanted:?} laid the knife along {along:?}"
        );
    }
}

#[test]
fn a_thing_set_down_is_drawn_where_it_lies_and_nothing_is_drawn_for_an_empty_hand() {
    use primitive_shared::types::{faced, Facing, BLOCK_BREAD, BLOCK_SET_DOWN};
    let layers = FaceLayers::empty_for_test();
    let light = LightMap::new();
    let (mut v, mut i, mut iv, mut ii) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let lying = faced(BLOCK_SET_DOWN, Facing::South);
    build_set_down_into(
        [((4, 20, -3), lying, BLOCK_BREAD, [0.0; 3])].into_iter(),
        Vec3::ZERO,
        &layers,
        &light,
        None,
        &mut v,
        &mut i,
        &mut iv,
        &mut ii,
    );
    assert!(!v.is_empty(), "a loaf set down was not drawn");
    for vertex in &v {
        let [x, y, z] = vertex.position;
        assert!(
            (4.0..=5.0).contains(&x) && (20.0..=20.5).contains(&y) && (-3.0..=-2.0).contains(&z),
            "a loaf set down in (4, 20, -3) is drawn at {:?}",
            vertex.position
        );
    }
}

/// Two snapshots of one animal, `interval` apart, with the facing
/// changing between them.
fn turning(from: f32, to: f32) -> (Entities, Instant) {
    use primitive_shared::animals::Species;
    let mut entities = Entities::default();
    let at = |yaw: f32| {
        vec![EntityState {
            id: 1,
            kind: EntityKind::Animal { species: Species::Deer, yaw, hurt: 0.0, attitude: primitive_shared::protocol::Attitude::Easy, growth: u8::MAX, tack: 0, glance: 0 },
            x: 0.0,
            y: 20.0,
            z: 0.0,
        }]
    };
    entities.apply_snapshot(1, &at(from));
    entities.apply_snapshot(2, &at(to));
    // Pin the interval so the eased facing can be read at known
    // points along it, the way the movement tests pin theirs.
    let now = Instant::now();
    let entity = entities.entities.get_mut(&1).expect("the deer");
    entity.interval = Duration::from_millis(200);
    // The glide, not the arrival: `plays_from` and `span` are what the
    // drawing runs on now (see `Entity::plays_from`).
    entity.span = Duration::from_millis(200);
    entity.plays_from = now;
    (entities, now)
}

/// One snapshot of one deer, at a given hurt level.
fn deer_hurt(hurt: f32) -> Vec<EntityState> {
    use primitive_shared::animals::Species;
    vec![EntityState {
        id: 1,
        kind: EntityKind::Animal { species: Species::Deer, yaw: 0.0, hurt, attitude: primitive_shared::protocol::Attitude::Easy, growth: u8::MAX, tack: 0, glance: 0 },
        x: 4.0,
        y: 31.0,
        z: -2.0,
    }]
}

/// **A dropped thing lies on the floor, not a hand above it.**
///
/// The lift that makes a drawing *stand* on the ground is the height
/// of its own picture -- a pick head drawn in the middle of its tile
/// is raised most of its own height so its lowest texel touches. Tip
/// that same drawing flat and the height is gone while the lift is
/// not, and the item hovers: a player reported it as "things fly in
/// the air instead of falling", which is exactly what it looks like.
///
/// So the lift belongs to the *pose* and eases with it. This checks
/// the two ends and the middle, because a fault here is a smooth
/// wrong number rather than a crash.
#[test]
fn a_settled_item_sits_on_the_ground_rather_than_hovering_over_it() {
    // A drawing with a margin under it, which is the case the
    // lift exists for: a pick head floating in the middle of its
    // own tile rather than drawn to the bottom edge of it.
    use crate::engine::item_model::{ItemModel, Quad};
    let model = ItemModel {
        quads: vec![Quad {
            corners: [
                [-0.2, -0.1, 0.0],
                [0.2, -0.1, 0.0],
                [0.2, 0.3, 0.0],
                [-0.2, 0.3, 0.0],
            ],
            uv: [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
            layer: None,
        }],
        grip: None,
        stands: false,
    };
    let scale = dropped_scale(&model);
    let upright = dropped_lift(&model, scale);
    let lying = -ITEM_SCALE * 0.5;
    // Upright, the drawing is held up by its own margin...
    assert!(
        upright > lying,
        "an upright drawing should be lifted above the box floor"
    );
    // ...and flat it is not, or it floats.
    for (tip, want) in [(0.0, upright), (1.0, lying)] {
        let eased = upright * (1.0 - tip) + lying * tip;
        assert!(
            (eased - want).abs() < 1e-6,
            "at tip {tip} the lift is {eased}, not {want}"
        );
    }
    let middle = upright * 0.5 + lying * 0.5;
    assert!(
        middle < upright && middle > lying,
        "half tipped should be half lifted"
    );
}

#[test]
fn an_animal_bleeds_once_per_blow_and_not_once_per_snapshot() {
    // **The flash is a level that decays, so it arrives above zero
    // in several snapshots running.** Blood drawn whenever it is
    // non-zero is a fountain for as long as the flash lasts; the
    // rising edge is the one snapshot that is news, and this is
    // what says so.
    let mut entities = Entities::default();
    entities.apply_snapshot(1, &deer_hurt(0.0));
    assert!(entities.take_blows().is_empty(), "an unhurt deer bled");

    entities.apply_snapshot(2, &deer_hurt(1.0));
    let blows = entities.take_blows();
    assert_eq!(blows.len(), 1, "the blow was missed or counted twice");
    // At the animal's own centre, which is the point the server
    // sends and the point the model is built about.
    assert_eq!(blows[0], Vec3::new(4.0, 31.0, -2.0));

    // The flash fading is not a second blow...
    entities.apply_snapshot(3, &deer_hurt(0.6));
    entities.apply_snapshot(4, &deer_hurt(0.2));
    assert!(entities.take_blows().is_empty(), "the fading flash bled");

    // ...and being hit again while still flashing is.
    entities.apply_snapshot(5, &deer_hurt(1.0));
    assert_eq!(entities.take_blows().len(), 1, "a second blow was swallowed");
}

#[test]
fn an_animal_that_walks_into_view_already_hurt_does_not_bleed() {
    // There is no earlier snapshot to have risen from, and the
    // alternative -- treating the first sight of a hurt animal as a
    // blow -- means every wounded deer that comes over a ridge
    // sprays blood at the horizon.
    let mut entities = Entities::default();
    entities.apply_snapshot(1, &deer_hurt(1.0));
    assert!(entities.take_blows().is_empty());
}

#[test]
fn an_animal_turns_between_snapshots_rather_than_at_them() {
    // The server sends a facing five times a second and turns an
    // animal at about two hundred degrees a second, so a fleeing
    // deer swings forty degrees between two of them. Drawn as it
    // arrives, that is one jump per snapshot -- a body sliding
    // smoothly while the direction it faces ratchets, which reads as
    // the animal skidding.
    let (entities, start) = turning(0.0, 1.0);
    let entity = entities.entities.get(&1).expect("the deer");
    let quarter = entity.drawn_yaw(start + Duration::from_millis(50));
    let half = entity.drawn_yaw(start + Duration::from_millis(100));
    assert!(
        (0.05..half).contains(&quarter),
        "it snapped instead of turning: {quarter} then {half}"
    );
    assert!(
        (entity.drawn_yaw(start + Duration::from_millis(200)) - 1.0).abs() < 1e-3,
        "it never arrived"
    );
}

#[test]
fn a_dropped_item_never_sinks_into_the_ground_it_rests_on() {
    // The server rests an item exactly on the surface that stopped
    // it -- centre half a side up, bottom face touching. So the bob
    // has to be a *hover*: any downward part of it puts the block
    // inside the floor, which on a dark or matching surface is a
    // block the player cannot see.
    let mut lowest = f32::MAX;
    let mut highest = f32::MIN;
    for n in 0..400 {
        let bob = item_bob(n as f32 * 0.031);
        lowest = lowest.min(bob);
        highest = highest.max(bob);
    }
    assert!(lowest >= 0.0, "an item was drawn {lowest} below its rest");
    assert!(
        highest > ITEM_BOB * 0.9,
        "the bob barely moves: {highest} of {ITEM_BOB}"
    );
}

/// A sprite model with a chosen margin: `rows` of a 16-tall tile,
/// solid where the character is a hash.
fn sprite(rows: &[&str]) -> crate::engine::item_model::ItemModel {
    let width = rows[0].len();
    let mut solid = Vec::with_capacity(width * rows.len());
    for row in rows {
        solid.extend(row.chars().map(|c| c == '#'));
    }
    crate::engine::item_model::ItemModel::from_mask(&solid, width, rows.len())
}

#[test]
fn a_dropped_sprite_stands_on_the_ground_whatever_margin_its_picture_has() {
    // **The bug this is here for**, and it is the bob's own
    // invariant one layer up. `item_bob` guarantees an item is never
    // drawn below where it rests; that guarantee was being made
    // about the *frame* of the picture, and what a player sees is
    // the drawing inside it. Ash reaches the bottom edge of its
    // tile and stood five centimetres inside the floor; a flint
    // pick head is drawn in the middle of its tile and hovered two
    // thirds of its own height clear of it.
    //
    // What has to hold, for any picture: the lowest drawn texel
    // lands exactly on the bottom face of the collision box -- which
    // is the surface the server rested the item on.
    for rows in [
        // Drawn to the bottom edge, drawn in the middle, drawn in
        // the top half, and a single texel in a corner.
        &["........", "........", "..####..", "..####..", "..####..", "..####..", "..####..", "..####.."][..],
        &["........", "..####..", "..####..", "..####..", "..####..", "........", "........", "........"][..],
        &["..####..", "..####..", "........", "........", "........", "........", "........", "........"][..],
        &["........", "........", "........", "........", "........", "........", "........", "......#."][..],
    ] {
        let model = sprite(rows);
        let scale = dropped_scale(&model);
        let bottom = dropped_lift(&model, scale) + model.foot() * scale;
        assert!(
            (bottom + ITEM_SCALE * 0.5).abs() < 1e-6,
            "the lowest texel sits {bottom} from the entity's middle,                  and the box's floor is at {}",
            -ITEM_SCALE * 0.5
        );
    }
}

#[test]
fn two_dropped_sprites_are_the_same_size_however_much_of_their_tiles_they_fill() {
    // The other half of "the frame is not the object": one scale for
    // every model hands the artist's margins the job of deciding how
    // big a thing is. A handful of fibre fills its tile and came out
    // three times the size of a flint pick head, which is drawn
    // eight texels by five -- a difference nobody chose and nobody
    // could explain.
    let wide = sprite(&["########", "########", "########", "########",
                        "########", "########", "########", "########"]);
    let small = sprite(&["........", "........", "...##...", "...##...",
                         "........", "........", "........", "........"]);
    let size = |model: &crate::engine::item_model::ItemModel| {
        let [w, h] = model.silhouette();
        w.max(h) * dropped_scale(model)
    };
    assert!((size(&wide) - size(&small)).abs() < 1e-6,
            "{} against {}", size(&wide), size(&small));
    // ...and neither of them is drawn bigger than the biggest was
    // before: this evens the row up, it does not grow it.
    assert!((size(&wide) - ITEM_DRAWN).abs() < 1e-6);
}

#[test]
fn an_empty_snapshot_clears_everything_at_once() {
    // How removal works now: the server sends the complete nearby
    // set, *including* an empty one the moment the last thing
    // leaves. The old contract made removal a matter of falling
    // silent, and silence is exactly what a full outgoing queue
    // produces -- so a dropped block blinked out and back while
    // chunks were streaming.
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    let dropped = EntityState {
        id: 3,
        x: 0.0,
        y: 20.0,
        z: 0.0,
        kind: EntityKind::Item {
            block: primitive_shared::types::BLOCK_DIRT,
            count: 1,
        },
    };
    entities.apply_snapshot(1, &[dropped]);
    assert_eq!(entities.len(), 1);
    entities.apply_snapshot(2, &[]);
    assert!(entities.is_empty(), "an empty snapshot left something behind");
}

#[test]
fn a_gap_in_the_snapshots_does_not_blink_a_dropped_block_out() {
    // Three dropped messages in a row -- what a shared outgoing
    // queue does while terrain is streaming -- must not remove
    // anything. That is what the old 150 ms timeout got wrong.
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    entities.apply_snapshot(
        1,
        &[EntityState {
            id: 3,
            x: 0.0,
            y: 20.0,
            z: 0.0,
            kind: EntityKind::Item {
                block: primitive_shared::types::BLOCK_DIRT,
                count: 1,
            },
        }],
    );
    // A tick and a half of silence: well past three ticks and well
    // inside the backstop.
    assert!(
        STALE_AFTER > Duration::from_millis(600),
        "the backstop is short enough for a queue hiccup to clear an entity"
    );
    assert_eq!(entities.len(), 1);
}

#[test]
fn a_head_goes_down_to_the_grass_over_time_rather_than_between_two_frames() {
    // **The attitude changes in one step and a head cannot.** The server
    // decides once a second and the snapshot lands five times a second,
    // so a model that drew `Attitude::Feeding` the moment it arrived put
    // the deer's nose from level to the ground inside twenty
    // milliseconds -- which reads as the model breaking, not as an animal
    // eating. See `Entity::head` and `animal_model::HEAD_RATE`.
    use primitive_shared::protocol::Attitude;
    let deer = |attitude: Attitude| EntityState {
        id: 1,
        x: 0.0,
        y: 20.0,
        z: 0.0,
        kind: EntityKind::Animal {
            species: primitive_shared::animals::Species::Deer,
            yaw: 0.0,
            hurt: 0.0,
            attitude,
            growth: u8::MAX,
            tack: 0,
            glance: 0,
        },
    };
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    entities.apply_snapshot(1, &[deer(Attitude::Easy)]);
    entities.tick(0.05);
    let level = entities.entities[&1].head;
    assert_eq!(level, 0.0, "a deer with nothing to say about it was drawn with its head somewhere");

    entities.apply_snapshot(2, &[deer(Attitude::Feeding)]);
    entities.tick(0.05);
    let part_way = entities.entities[&1].head;
    let grass = crate::logic::animal_model::head_carried(Attitude::Feeding);
    assert!(
        grass < part_way && part_way < 0.0,
        "one frame of a feeding deer put its head at {part_way:.2} of {grass:.2}"
    );
    // ...and it gets there. Half a second is comfortably more than
    // `HEAD_RATE` needs and comfortably less than a thought.
    for _ in 0..10 {
        entities.tick(0.05);
    }
    assert!(
        (entities.entities[&1].head - grass).abs() < 1e-3,
        "half a second on, the head was still at {:.2}",
        entities.entities[&1].head
    );
    // **A deer that comes into view feeding is feeding.** Easing from
    // level would be a fresh entity standing up straight and then
    // lowering its head, every time one crossed the interest radius.
    let mut fresh = Entities::default();
    fresh.set_tick_rate(20.0);
    fresh.apply_snapshot(1, &[deer(Attitude::Feeding)]);
    assert_eq!(fresh.entities[&1].head, grass);
}

#[test]
fn a_burst_of_queued_snapshots_does_not_make_an_animal_bolt() {
    // **The bug that made animals whirl on the spot.** The client
    // drains its whole message queue in one frame, so two snapshots
    // sent a tick apart and delivered together used to be measured
    // as arriving microseconds apart -- and the interval is what the
    // gait divides by. The legs ran at ten times the animal's pace
    // and the eased facing landed instantly, so every snapshot
    // started a fresh turn.
    //
    // Applying them back to back is exactly that burst. What the
    // ticks say is a twentieth of a second apart, and that is what
    // the gait has to believe.
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    let walked = |x: f32| EntityState {
        id: 1,
        x: f64::from(x),
        y: 20.0,
        z: 0.0,
        kind: EntityKind::Animal {
            species: primitive_shared::animals::Species::Deer,
            yaw: 0.0,
            hurt: 0.0,
            attitude: primitive_shared::protocol::Attitude::Easy,
            growth: u8::MAX,
            tack: 0,
            glance: 0,
        },
    };
    entities.apply_snapshot(100, &[walked(0.0)]);
    entities.apply_snapshot(101, &[walked(0.1)]);
    let entity = entities.entities.get(&1).expect("the deer went missing");
    let (_, speed) = entity.gait(Instant::now());
    // A tenth of a block in a twentieth of a second is two blocks a
    // second, which is a deer walking. Anything past a sprint means
    // the interval collapsed.
    assert!(
        speed < 6.0,
        "a queued snapshot burst read as {speed} blocks a second"
    );
}

/// A collapse is heard once, when it starts, and a block already in
/// the air is not heard again every snapshot it is drawn in.
#[test]
fn a_block_that_lets_go_is_reported_once_and_a_block_still_falling_is_not() {
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    let sand = |id: EntityId, y: f64| EntityState {
        id,
        x: 4.0,
        y,
        z: -2.0,
        kind: EntityKind::FallingBlock { block: BLOCK_SAND },
    };
    entities.apply_snapshot(1, &[sand(1, 30.0)]);
    let gave = entities.take_gave_way();
    assert_eq!(gave.len(), 1, "the moment it let go was missed or counted twice");
    assert_eq!(gave[0].1, BLOCK_SAND);
    assert_eq!(gave[0].0.y, 30.0, "the sound is at the cell that let go");

    // The same block, one cell lower: it is falling, not letting go.
    entities.apply_snapshot(2, &[sand(1, 29.0)]);
    assert!(entities.take_gave_way().is_empty(), "a block already in the air let go again");

    // ...and a second column beside it is its own collapse.
    entities.apply_snapshot(3, &[sand(1, 28.0), sand(2, 30.0)]);
    assert_eq!(entities.take_gave_way().len(), 1, "a second column was swallowed");

    // A dropped item is not a collapse, however new it is.
    entities.apply_snapshot(4, &[EntityState {
        id: 9,
        x: 0.0,
        y: 30.0,
        z: 0.0,
        kind: EntityKind::Item { block: BLOCK_SAND, count: 1 },
    }]);
    assert!(entities.take_gave_way().is_empty(), "a dropped stack rumbled");
}

#[test]
fn a_snapshot_that_overtook_its_predecessor_is_dropped() {
    // Applying an older tick would restart the interpolation from a
    // position the animal has already left, which reads as a stutter
    // backwards -- and, because the tick delta would be negative,
    // there is no sensible interval to give it either.
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    let at = |x: f32| EntityState {
        id: 1,
        x: f64::from(x),
        y: 20.0,
        z: 0.0,
        kind: EntityKind::Item {
            block: primitive_shared::types::BLOCK_DIRT,
            count: 1,
        },
    };
    entities.apply_snapshot(200, &[at(5.0)]);
    entities.apply_snapshot(199, &[at(0.0)]);
    let where_it_is = |e: &Entities| e.entities.get(&1).expect("gone").current.x;
    assert_eq!(where_it_is(&entities), 5.0, "a stale snapshot was applied");
    // ...and a repeat of the same tick is not two intervals either.
    entities.apply_snapshot(200, &[at(9.0)]);
    assert_eq!(where_it_is(&entities), 5.0);
}

#[test]
fn a_teleport_is_not_a_stride() {
    // An entity that left the interest radius and came back, or one
    // whose id was reused, moves further in one snapshot than
    // anything alive can run. Billing that to the gait spins the
    // legs for a second afterwards.
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    let at = |x: f32| EntityState {
        id: 7,
        x: f64::from(x),
        y: 20.0,
        z: 0.0,
        kind: EntityKind::Animal {
            species: primitive_shared::animals::Species::Hare,
            yaw: 0.0,
            hurt: 0.0,
            attitude: primitive_shared::protocol::Attitude::Easy,
            growth: u8::MAX,
            tack: 0,
            glance: 0,
        },
    };
    entities.apply_snapshot(10, &[at(0.0)]);
    entities.apply_snapshot(11, &[at(400.0)]);
    let entity = entities.entities.get(&7).expect("gone");
    let (_, speed) = entity.gait(Instant::now());
    assert_eq!(speed, 0.0, "a teleport was billed to the legs");
    // The position still eases to the right place -- a smooth slide
    // beats a snap either way.
    assert_eq!(entity.current.x, 400.0);
}

#[test]
fn a_turn_past_due_east_takes_the_short_way() {
    // **The failure this is guaranteed to hit.** An animal going
    // from 350 degrees to 10 has turned twenty; interpolating the
    // numbers directly spins it the other three hundred and forty,
    // and every animal in the world crosses that line.
    use std::f32::consts::TAU;
    let (entities, start) = turning(TAU - 0.15, 0.15);
    let entity = entities.entities.get(&1).expect("the deer");
    let midway = entity.drawn_yaw(start + Duration::from_millis(100));
    // Halfway round the short way is the wrap itself: either just
    // under a full turn or just over zero.
    assert!(
        !(0.02..=TAU - 0.02).contains(&midway),
        "it span the long way round: {midway}"
    );
}

use super::*;
// Only the tests name a species now: the drawing code takes whatever
// the snapshot carried and hands it straight to the model table.
use primitive_shared::animals::Species;
use primitive_shared::types::BLOCK_SAND;


fn state(id: EntityId, y: f32) -> EntityState {
    EntityState {
        id,
        kind: EntityKind::FallingBlock { block: BLOCK_SAND },
        x: 1.0,
        y: f64::from(y),
        z: 2.0,
    }
}

/// Lowest vertex of the drawn geometry -- the entity's own y, since
/// the cube is built upward from its origin.
fn drawn_y(entities: &Entities) -> f32 {
    let (vertices, _) = entities.build_mesh(&FaceLayers::empty_for_test(), &LightMap::new());
    vertices
        .iter()
        .map(|v| v.position[1])
        .fold(f32::MAX, f32::min)
}

#[test]
fn a_new_entity_appears_where_it_is() {
    // Not eased in from somewhere else -- a block that starts
    // falling must not appear to fly in from the origin.
    let mut entities = Entities::default();
    entities.apply_snapshot(3, &[state(1, 40.0)]);
    assert_eq!(drawn_y(&entities), 40.0);
}

/// **What a far-off animal or falling block looks like is what it
/// looks like at home.** The glide between two snapshots was an `f32` in
/// the world, so a deer a million blocks out was drawn stepping across a
/// grid of sixteenths between snapshots -- and ten million out, a whole
/// block at a time. Now the glide is `f64` and the mesh is measured from
/// the frame's origin before anything is narrowed: the same bodies, the
/// same moment of the glide, the same origin a few blocks off, have to
/// come out as the same vertices to a tenth of a millimetre.
#[test]
fn a_body_far_from_zero_is_drawn_exactly_as_it_is_at_home() {
    let draw = |base: DVec3| {
        let mut entities = Entities::default();
        let at = |x: f64| {
            vec![
                EntityState { id: 1, kind: EntityKind::Animal { species: primitive_shared::animals::Species::Deer, yaw: 0.4, hurt: 0.0, attitude: primitive_shared::protocol::Attitude::Easy, growth: u8::MAX, tack: 0, glance: 0 }, x: base.x + x, y: base.y + 21.0, z: base.z + 3.3 },
                EntityState { id: 2, kind: EntityKind::FallingBlock { block: BLOCK_SAND }, x: base.x + 5.0, y: base.y + 25.0 - x, z: base.z + 1.0 },
            ]
        };
        entities.apply_snapshot(1, &at(2.31));
        entities.apply_snapshot(2, &at(2.38));
        for entity in entities.entities.values_mut() {
            entity.interval = Duration::from_secs(1000);
            entity.span = Duration::from_secs(1000);
            entity.plays_from = Instant::now() - Duration::from_secs(370);
        }
        entities.tick(1.0 / 60.0);
        let origin = (base + DVec3::new(3.0, 20.0, 2.0)).as_vec3();
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        entities.build_meshes_into(origin, &FaceLayers::empty_for_test(), &LightMap::new(), None, &mut vertices, &mut indices, &mut Vec::new(), &mut Vec::new());
        // In an order of their own: the bodies are kept in a hash map,
        // whose order is not a property of anything drawn.
        let mut drawn = vertices.iter().map(|v| Vec3::from(v.position)).collect::<Vec<_>>();
        drawn.sort_by(|a, b| a.to_array().partial_cmp(&b.to_array()).expect("a number"));
        drawn
    };
    let home = draw(DVec3::ZERO);
    assert!(!home.is_empty(), "nothing was drawn at home");
    for base in [DVec3::new(1_000_000.0, 0.0, -1_000_000.0), DVec3::new(-10_000_000.0, 0.0, 10_000_000.0)] {
        let far = draw(base);
        assert_eq!(far.len(), home.len(), "a different number of vertices at {base}");
        for (i, (a, b)) in home.iter().zip(&far).enumerate() {
            // A tenth of a millimetre: the two runs read the wall clock a
            // few microseconds apart, and the glide is a function of it.
            assert!((*a - *b).abs().max_element() < 1e-4, "vertex {i} at {base}: {a} at home and {b} out there");
        }
    }
}

#[test]
fn movement_is_interpolated_between_snapshots() {
    let mut entities = Entities::default();
    entities.apply_snapshot(4, &[state(1, 40.0)]);
    entities.apply_snapshot(5, &[state(1, 30.0)]);

    // Halfway through the interval between the two snapshots.
    let entity = entities.entities.get_mut(&1).expect("entity");
    entity.interval = Duration::from_millis(100);
    entity.span = Duration::from_millis(100);
    entity.plays_from = Instant::now() - Duration::from_millis(50);
    entities.tick(1.0 / 60.0);

    let y = drawn_y(&entities);
    assert!(y < 40.0 && y > 30.0, "expected an eased position, got {y}");
}

#[test]
fn interpolation_reaches_the_target_rather_than_trailing_behind_it() {
    // Regression. The drawn position used to chase the latest
    // snapshot exponentially, which settles at a constant lag
    // proportional to speed: sand at terminal velocity was drawn a
    // whole block above where the server said it was, the whole way
    // down, and jumped that block when it landed.
    let mut entities = Entities::default();
    entities.apply_snapshot(6, &[state(1, 40.0)]);
    entities.apply_snapshot(7, &[state(1, 39.1)]);

    // One full interval later, it must be exactly at the sample --
    // not merely approaching it.
    let entity = entities.entities.get_mut(&1).expect("entity");
    entity.interval = Duration::from_millis(50);
    entity.span = Duration::from_millis(50);
    entity.plays_from = Instant::now() - Duration::from_millis(50);
    entities.tick(1.0 / 60.0);

    assert!(
        (drawn_y(&entities) - 39.1).abs() < 1e-3,
        "still lagging at {}",
        drawn_y(&entities)
    );
}

fn raft_state(id: EntityId, x: f32, vx: f32) -> EntityState {
    EntityState {
        id,
        kind: EntityKind::Raft { yaw: 0.0, vx, vz: 0.0, spin: 0.0, sail: true, sail_angle: 0.0, stroke: 0.0, hurt: 0.0 },
        x: f64::from(x),
        y: 19.88,
        z: 10.0,
    }
}

#[test]
fn taking_and_leaving_the_oars_of_a_raft_under_way_leaves_it_where_it_is_drawn() {
    let id = primitive_shared::protocol::entity_id(primitive_shared::protocol::EntitySource::Raft, 1);
    let chunks = crate::logic::chunk_manager::ChunkManager::new(4);
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    entities.apply_snapshot(1, &[raft_state(id, 10.0, 2.0)]);
    entities.apply_snapshot(2, &[raft_state(id, 10.1, 2.0)]);
    for _ in 0..10 {
        entities.tick(1.0 / 144.0);
        entities.predict(Oars::REST, Wind::CALM, 0.0, &chunks, 1.0 / 144.0);
    }
    let drawn = |entities: &Entities| entities.rafts()[0].now;
    let before = drawn(&entities);
    assert!((before.x - 10.1).abs() > 1e-3, "the raft is drawn at its snapshot, which would prove nothing");
    entities.steer(Some(id));
    assert_eq!(drawn(&entities), before, "taking the oars moved the raft");
    entities.steer(None);
    assert_eq!(drawn(&entities), before, "letting go of the oars moved the raft");
}

#[test]
fn a_click_at_the_sail_from_the_oars_uses_the_raft_and_a_swing_along_it_does_not_strike_it() {
    use primitive_shared::raft::{Body, FREEBOARD, SEAT};
    let id = primitive_shared::protocol::entity_id(primitive_shared::protocol::EntitySource::Raft, 1);
    let body = Body::at_rest(10.0, 19.88, 10.0, 0.0);
    let mut entities = Entities::default();
    entities.apply_snapshot(1, &[raft_state(id, body.x as f32, 0.0)]);
    entities.tick(0.0);
    // Sat at the stern, eyes a metre over the planks, looking at the sail.
    let eye = glam::DVec3::from(body.world_of(SEAT)).as_vec3() + Vec3::Y;
    let (centre, _) = crate::logic::raft_model::rig_box();
    let sail = glam::DVec3::from(body.world_of([centre.x, centre.y - FREEBOARD, centre.z])).as_vec3();
    let dir = (sail - eye).normalize();
    assert!(entities.aimed_raft(eye.as_dvec3(), dir, 4.5).is_some(), "a click at the sail met nothing");
    assert!(entities.aimed_at(eye.as_dvec3(), dir, 4.5).is_none(), "a swing at the sail struck the raft");
    // Stood under the yard, a click at the far shore is not a click on the raft.
    assert!(entities.aimed_raft(sail.as_dvec3(), Vec3::X, 4.5).is_none(), "standing in the rigging, every click used the raft");
}

#[test]
fn a_landing_block_update_removes_the_entity_at_once() {
    // This is what stops a landed block being drawn hovering over
    // the real block it just became.
    let mut entities = Entities::default();
    entities.apply_snapshot(8, &[state(1, 1.4)]);
    assert_eq!(entities.len(), 1);

    // The server places sand in the cell the entity is in.
    entities.on_block_placed(1, 1, 2, BLOCK_SAND);
    assert!(entities.is_empty(), "the landed entity is still drawn");
}

#[test]
fn a_block_going_down_beside_an_animal_does_not_delete_the_animal() {
    // Landing removes a falling block because the block *became*
    // the cell. Nothing else did, and nothing else may be removed
    // for standing near one: a deer in the cell a player is
    // building in, or a dropped stack a falling block comes to rest
    // beside, used to blink out until the next snapshot.
    let mut entities = Entities::default();
    let deer = EntityState {
        id: 2,
        kind: EntityKind::Animal {
            species: Species::Deer,
            yaw: 0.0,
            hurt: 0.0,
            attitude: primitive_shared::protocol::Attitude::Easy,
            growth: u8::MAX,
            tack: 0,
            glance: 0,
        },
        x: 1.0,
        y: 1.4,
        z: 2.0,
    };
    let stack = EntityState {
        id: 3,
        kind: EntityKind::Item {
            block: BLOCK_SAND,
            count: 1,
        },
        x: 1.0,
        y: 1.4,
        z: 2.0,
    };
    entities.apply_snapshot(8, &[state(1, 1.4), deer, stack]);
    assert_eq!(entities.len(), 3);

    entities.on_block_placed(1, 1, 2, BLOCK_SAND);
    assert_eq!(
        entities.len(),
        2,
        "the landing took the animal or the stack with it"
    );
}

#[test]
fn a_block_update_somewhere_else_leaves_the_entity_alone() {
    let mut entities = Entities::default();
    entities.apply_snapshot(9, &[state(1, 20.0)]);
    entities.on_block_placed(1, 5, 2, BLOCK_SAND); // far below
    entities.on_block_placed(9, 20, 9, BLOCK_SAND); // another column
    entities.on_block_placed(1, 20, 2, BLOCK_AIR); // a break, not a landing
    assert_eq!(entities.len(), 1);
}

#[test]
fn an_entity_missing_from_a_snapshot_disappears_immediately() {
    // Each snapshot is the complete nearby set, so absence is
    // information -- waiting out a timeout would leave a ghost.
    let mut entities = Entities::default();
    entities.apply_snapshot(10, &[state(1, 40.0), state(2, 30.0)]);
    assert_eq!(entities.len(), 2);
    entities.apply_snapshot(11, &[state(2, 29.0)]);
    assert_eq!(entities.len(), 1, "entity 1 should be gone");
}

#[test]
fn silence_eventually_clears_the_last_entity() {
    // The server sends nothing at all once no entity is near, so
    // this timeout is the only thing that clears the final one.
    let mut entities = Entities::default();
    entities.apply_snapshot(12, &[state(1, 40.0)]);
    entities.last_snapshot = Some(Instant::now() - Duration::from_secs(5));
    entities.tick(0.016);
    assert!(entities.is_empty(), "stale entity was not dropped");
}

#[test]
fn a_falling_block_is_a_closed_cube() {
    let mut entities = Entities::default();
    entities.apply_snapshot(13, &[state(1, 10.0), state(2, 20.0)]);
    let (vertices, indices) =
        entities.build_mesh(&FaceLayers::empty_for_test(), &LightMap::new());
    assert_eq!(vertices.len(), 2 * 24, "6 faces x 4 corners per entity");
    assert_eq!(indices.len(), 2 * 36);
}

/// **Nothing about an animal jumps between two frames, whatever it is
/// doing** -- walking, breaking into a gallop, pulling up, turning its
/// head to a sound, lying down and getting up again. Every one of those
/// arrives on a snapshot as a step; what is drawn has to be a movement.
///
/// Measured on the drawn vertices with the body's own travel taken off,
/// at sixty frames a second against snapshots landing at twenty, as the
/// **second difference** of every point: how much its movement this frame
/// differs from its movement last frame. A galloping foot legitimately
/// travels a tenth of a block a frame, so the distance moved says nothing
/// about a jerk; a smooth swing changes its movement by a hundredth or two
/// a frame, and a snap -- a leg thrown to a new place, a head turned in one
/// frame -- changes it by the whole of the snap.
/// **A bird's wings are out before its feet leave the ground, and fold as
/// its feet touch it** -- "птицы складывают и раскрывают крылья не в момент
/// посадки и взлёта".
///
/// Played through snapshots the way the server sends them: a gull standing,
/// its wings opening on the sand (`Attitude::Flying` with its feet down, the
/// server's `WINGS_OPEN_SECONDS`), a climb, a glide down and a landing; at
/// sixty frames against twenty snapshots. Every frame in which the drawn
/// bird is off the ground its wings are all the way out; the first frame it
/// is down after the landing they are still out, and a quarter of a second
/// later they are folded.
#[test]
fn a_birds_wings_are_out_before_its_feet_leave_the_ground_and_fold_as_they_touch_it() {
    use primitive_shared::animals::Species;
    use primitive_shared::protocol::Attitude;
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    let start = Instant::now();
    let tick = Duration::from_millis(50);
    let ground = 20.0 + f64::from(Species::Gull.height()) * 0.5;
    let mut script = Vec::new();
    let mut y = ground;
    for n in 0..70u32 {
        let (attitude, dy) = match n {
            0..=9 => (Attitude::Easy, 0.0),
            // Opening on the sand: a third of a second, feet down.
            10..=15 => (Attitude::Flying, 0.0),
            16..=29 => (Attitude::Flying, 0.25),
            30..=45 => (Attitude::Flying, -0.2),
            // Coming down the last of it, then down.
            _ => (Attitude::Flying, -0.1),
        };
        y = (y + dy).max(ground);
        let attitude = if y <= ground && n > 30 { Attitude::Easy } else { attitude };
        script.push(EntityState {
            id: 9,
            kind: EntityKind::Animal { species: Species::Gull, yaw: 0.0, hurt: 0.0, attitude, growth: u8::MAX, tack: 0, glance: 0 },
            x: f64::from(n) * 0.2,
            y,
            z: 0.0,
        });
    }
    let (mut frame, mut last_frame, mut next) = (start, start, 0usize);
    let (mut lifted, mut landed_at) = (false, None::<Instant>);
    while next < script.len() || frame < start + tick * 75 {
        while next < script.len() && start + tick * (next as u32 + 1) <= frame {
            entities.apply_snapshot_at(next as u64 + 1, &script[next..next + 1], start + tick * (next as u32 + 1));
            next += 1;
        }
        entities.tick_at(frame, (frame - last_frame).as_secs_f32());
        last_frame = frame;
        if let Some(bird) = entities.entities.get(&9) {
            let up = bird.drawn(frame).y - ground > 1e-3;
            if up {
                lifted = true;
                assert!(bird.spread > 0.999, "the gull is {:.3} off the ground with its wings {:.2} open", bird.drawn(frame).y - ground, bird.spread);
            } else if lifted && landed_at.is_none() {
                landed_at = Some(frame);
                assert!(bird.spread > 0.9, "the gull's wings were folding before it touched down: {:.2}", bird.spread);
            }
            if let Some(at) = landed_at {
                if frame >= at + Duration::from_millis(300) {
                    assert!(bird.spread < 1e-3, "the gull has been down for {:?} with its wings {:.2} open", frame - at, bird.spread);
                }
            }
        }
        frame += Duration::from_micros(16_667);
    }
    assert!(lifted && landed_at.is_some(), "the gull never flew and landed");
}

#[test]
fn nothing_about_an_animal_jumps_between_two_frames_whatever_it_is_doing() {
    use primitive_shared::animals::Species;
    use primitive_shared::protocol::Attitude;
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    let start = Instant::now();
    let tick = Duration::from_millis(50);
    // Where the deer is, how it holds itself and where it looks, a tick
    // at a time: a walk, a run up to a gallop, a stop, a look round, a
    // lie down, a start and up again.
    let mut x = 0.0f64;
    let mut script = Vec::new();
    for n in 0..140u32 {
        let t = n as f32 * 0.05;
        let speed = match t {
            t if t < 1.0 => 2.0,
            t if t < 2.5 => 2.0 + (t - 1.0) / 1.5 * 5.2,
            t if t < 3.5 => (7.2 - (t - 2.5) * 7.2).max(0.0),
            _ => 0.0,
        };
        x += f64::from(speed) * 0.05;
        let attitude = match t {
            t if (4.0..5.5).contains(&t) => Attitude::Resting,
            t if (5.5..6.0).contains(&t) => Attitude::Startled,
            _ => Attitude::Easy,
        };
        let glance = if (3.6..4.6).contains(&t) { 100 } else { 0 };
        script.push(EntityState {
            id: 7,
            kind: EntityKind::Animal { species: Species::Deer, yaw: 0.0, hurt: 0.0, attitude, growth: u8::MAX, tack: 0, glance },
            x,
            y: 20.0,
            z: 0.0,
        });
    }
    let layers = FaceLayers::empty_for_test();
    let light = LightMap::new();
    let mut before: Option<Vec<Vec3>> = None;
    let mut before_that: Option<Vec<Vec3>> = None;
    let (mut worst, mut worst_at) = (0.0f32, 0.0f32);
    let mut worst_vertex = 0;
    let mut frame = start;
    let mut next = 0usize;
    let mut last_frame = start;
    while next < script.len() {
        while next < script.len() && start + tick * (next as u32 + 1) <= frame {
            entities.apply_snapshot_at(next as u64 + 1, &script[next..next + 1], start + tick * (next as u32 + 1));
            next += 1;
        }
        entities.tick_at(frame, (frame - last_frame).as_secs_f32());
        last_frame = frame;
        if let Some(entity) = entities.entities.get(&7) {
            let centre = entity.drawn(frame).as_vec3();
            let (vertices, _) = entities.build_mesh(&layers, &light);
            let here: Vec<Vec3> = vertices.iter().map(|v| Vec3::from_array(v.position) - centre).collect();
            if let (Some(previous), Some(earlier)) = (&before, &before_that) {
                if previous.len() == here.len() && earlier.len() == here.len() && next > 2 {
                    for (vertex, ((a, b), c)) in earlier.iter().zip(previous).zip(&here).enumerate() {
                        let jerk = (*c - *b - (*b - *a)).length();
                        if jerk > worst {
                            worst = jerk;
                            worst_vertex = vertex;
                            worst_at = (frame - start).as_secs_f32();
                        }
                    }
                }
            }
            before_that = before.take();
            before = Some(here);
        }
        frame += Duration::from_micros(16_667);
    }
    assert!(
        worst < 0.05,
        "vertex {worst_vertex} of the deer changed its movement by {worst:.6} blocks between two frames at {worst_at:.2} s"
    );
}

/// **A blow rocks an animal in one movement.** The owner: on being hit an
/// animal "twitches oddly". The stagger was drawn straight off the
/// snapshot's `hurt`, so the body was thrown in a single frame and came
/// back in stairs a twentieth of a second apart. Played here as the
/// server sends it -- a full flash, then down by an eighth a tick -- and
/// held to the rule the walk above is held to, a little looser for the
/// blow itself, which is meant to be sudden.
#[test]
fn a_struck_animal_is_rocked_by_the_blow_in_one_movement_and_not_a_twitch() {
    use primitive_shared::animals::Species;
    use primitive_shared::protocol::Attitude;
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    let start = Instant::now();
    let tick = Duration::from_millis(50);
    let script: Vec<EntityState> = (0..60u32)
        .map(|n| {
            let since = n as i32 - 20;
            let hurt = if since < 0 { 0.0 } else { (1.0 - since as f32 * 0.125).max(0.0) };
            EntityState {
                id: 7,
                kind: EntityKind::Animal { species: Species::Deer, yaw: 0.0, hurt, attitude: Attitude::Easy, growth: u8::MAX, tack: 0, glance: 0 },
                x: 0.0,
                y: 20.0,
                z: 0.0,
            }
        })
        .collect();
    let layers = FaceLayers::empty_for_test();
    let light = LightMap::new();
    let (mut before, mut before_that): (Option<Vec<Vec3>>, Option<Vec<Vec3>>) = (None, None);
    let (mut worst, mut worst_at, mut rocked) = (0.0f32, 0.0f32, 0.0f32);
    let mut rest: Option<Vec<Vec3>> = None;
    let (mut frame, mut last_frame, mut next) = (start, start, 0usize);
    while next < script.len() {
        while next < script.len() && start + tick * (next as u32 + 1) <= frame {
            entities.apply_snapshot_at(next as u64 + 1, &script[next..next + 1], start + tick * (next as u32 + 1));
            next += 1;
        }
        entities.tick_at(frame, (frame - last_frame).as_secs_f32());
        last_frame = frame;
        if let Some(entity) = entities.entities.get(&7) {
            let centre = entity.drawn(frame).as_vec3();
            let (vertices, _) = entities.build_mesh(&layers, &light);
            let here: Vec<Vec3> = vertices.iter().map(|v| Vec3::from_array(v.position) - centre).collect();
            if next == 20 {
                rest = Some(here.clone());
            }
            if let Some(rest) = rest.as_ref().filter(|rest| rest.len() == here.len()) {
                rocked = rocked.max(rest.iter().zip(&here).map(|(a, b)| (*a - *b).length()).fold(0.0, f32::max));
            }
            if let (Some(previous), Some(earlier)) = (&before, &before_that) {
                if previous.len() == here.len() && earlier.len() == here.len() && next > 2 {
                    for ((a, b), c) in earlier.iter().zip(previous).zip(&here) {
                        let jerk = (*c - *b - (*b - *a)).length();
                        if jerk > worst {
                            worst = jerk;
                            worst_at = (frame - start).as_secs_f32();
                        }
                    }
                }
            }
            before_that = before.take();
            before = Some(here);
        }
        frame += Duration::from_micros(16_667);
    }
    assert!(rocked > 0.05, "the blow did not move the body at all: {rocked:.3}");
    assert!(worst < 0.06, "a point of the struck deer jerked by {worst:.3} blocks between two frames at {worst_at:.2} s");
}

/// **A herd that sets off together is not in step.** Two deer seen for
/// the first time in the same snapshot, walking side by side at the same
/// pace: their legs are at different places in the stride, because each
/// starts its stride clock from its own id (`Entity::strode`), and their
/// idle clocks are apart too (`Entity::age`).
#[test]
fn two_deer_that_come_into_view_together_do_not_walk_in_step() {
    let mut entities = Entities::default();
    entities.apply_snapshot(1, &[animal(1, primitive_shared::animals::Species::Deer, 0.0), animal(2, primitive_shared::animals::Species::Deer, 3.0)]);
    let (a, b) = (entities.entities.get(&1).expect("deer"), entities.entities.get(&2).expect("deer"));
    let cycle = std::f32::consts::TAU / 2.0;
    let apart = (a.strode - b.strode).rem_euclid(cycle);
    assert!(apart > 0.1 && apart < cycle - 0.1, "two deer set off {apart:.2} blocks of stride apart: in step");
    assert!((a.age - b.age).abs() > 0.5, "two deer share an idle clock");
}

fn animal(id: EntityId, species: primitive_shared::animals::Species, x: f32) -> EntityState {
    EntityState {
        id,
        kind: EntityKind::Animal {
            species,
            yaw: 0.0,
            hurt: 0.0,
            attitude: primitive_shared::protocol::Attitude::Easy,
            growth: u8::MAX,
            tack: 0,
            glance: 0,
        },
        x: f64::from(x),
        y: 20.0,
        z: 0.0,
    }
}

#[test]
fn an_animal_is_the_model_the_table_describes() {
    let mut entities = Entities::default();
    entities.apply_snapshot(14, &[animal(1, Species::Deer, 0.0)]);
    let (vertices, indices) =
        entities.build_mesh(&FaceLayers::empty_for_test(), &LightMap::new());
    // One box per part, six faces each, four corners a face -- see
    // `logic::animal_model`, which is where the parts are listed.
    let parts = crate::logic::animal_model::parts(Species::Deer).len();
    assert_eq!(vertices.len(), parts * 6 * 4);
    assert_eq!(indices.len(), parts * 6 * 6);
}

#[test]
fn a_bigger_animal_is_drawn_bigger() {
            let extent = |species| {
        let mut entities = Entities::default();
        entities.apply_snapshot(15, &[animal(1, species, 0.0)]);
        let (vertices, _) =
            entities.build_mesh(&FaceLayers::empty_for_test(), &LightMap::new());
        let top = vertices.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
        let bottom = vertices.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
        top - bottom
    };
    assert!(
        extent(Species::Deer) > extent(Species::Hare),
        "a deer is no taller than a hare"
    );
}

#[test]
fn a_swing_finds_the_animal_it_is_pointed_at_and_no_other() {
            let mut entities = Entities::default();
    entities.apply_snapshot(16, &[
        animal(1, Species::Deer, 4.0),
        animal(2, Species::Boar, 9.0),
    ]);
    entities.tick(0.016);

    // Down the +X axis from the origin at the animals' height: the
    // near one takes it.
    let eye = Vec3::new(0.0, 20.0, 0.0);
    let along_x = Vec3::new(1.0, 0.0, 0.0);
    assert_eq!(entities.aimed_at(eye.as_dvec3(), along_x, 12.0).map(|(id, _)| id), Some(1));
    // Out of range is a miss rather than the far one.
    assert!(entities.aimed_at(eye.as_dvec3(), along_x, 2.0).is_none());
    // ...and so is looking the other way.
    assert!(entities.aimed_at(eye.as_dvec3(), -along_x, 12.0).is_none());
}

#[test]
fn a_dropped_block_is_not_something_you_can_swing_at() {
    // Only animals. A ray that stopped at a dropped stack would mean
    // hitting your own mining output instead of the wall behind it.
    let mut entities = Entities::default();
    entities.apply_snapshot(17, &[EntityState {
        id: 1,
        kind: EntityKind::Item {
            block: BLOCK_SAND,
            count: 4,
        },
        x: 3.0,
        y: 20.0,
        z: 0.0,
    }]);
    entities.tick(0.016);
    assert!(entities
        .aimed_at((Vec3::new(0.0, 20.0, 0.0)).as_dvec3(), Vec3::new(1.0, 0.0, 0.0), 12.0)
        .is_none());
}

#[test]
fn no_entities_means_no_geometry() {
    let entities = Entities::default();
    let (vertices, indices) =
        entities.build_mesh(&FaceLayers::empty_for_test(), &LightMap::new());
    assert!(vertices.is_empty() && indices.is_empty());
}

/// **A dropped barrel is a barrel standing on the ground.** It was the
/// sprite cut from the barrel's icon, lying flat -- "у предметов нету 3д
/// модели только блок или текстура". Dropped, it is every quad of the
/// model the world stands it as, its lowest point on the floor of the box
/// the server moves (never under it, and above it only by the hover), and
/// as long along its longest side as a dropped sprite is.
#[test]
fn a_dropped_block_with_a_model_of_its_own_stands_on_its_floor_as_that_model() {
    use primitive_shared::types::BLOCK_BARREL;
    let item = || EntityState {
        id: 9,
        kind: EntityKind::Item { block: BLOCK_BARREL, count: 1 },
        x: 3.5,
        y: 20.15,
        z: 0.5,
    };
    let mut entities = Entities::default();
    entities.apply_snapshot(1, &[item()]);
    entities.apply_snapshot(2, &[item()]);
    let (vertices, indices) = entities.build_mesh(&FaceLayers::empty_for_test(), &LightMap::new());
    let (mut model, mut model_indices) = (Vec::new(), Vec::new());
    crate::engine::mesh::carried_model(BLOCK_BARREL, &FaceLayers::empty_for_test(), &mut model, &mut model_indices);
    assert_eq!(vertices.len(), model.len(), "a dropped barrel is not drawn as its model");
    assert_eq!(indices.len(), model_indices.len());
    let floor = 20.15 - ITEM_SCALE * 0.5;
    let (low, high) = crate::engine::mesh::extent(&vertices);
    assert!(
        low.y >= floor - 1e-3 && low.y <= floor + ITEM_BOB + 1e-3,
        "the barrel's foot is at {}, the floor it rests on at {floor}",
        low.y
    );
    // **The height, not the box round it.** A settled barrel lies at the
    // yaw its id hashes to, and the axis-aligned box of a turned model is
    // wider than the model: the first draft of this line measured that box
    // and read the barrel's diagonal, 0.58, as its size. A barrel's longest
    // side is its height, and a turn about the vertical does not change it.
    assert!(
        ((high.y - low.y) - MODEL_DRAWN).abs() < 1e-3,
        "a dropped barrel is {} tall where its longest side should be {MODEL_DRAWN}",
        high.y - low.y
    );
}

/// What a field as full as the server lets it get costs the frame, on the
/// CPU.
///
/// ```text
/// cargo test -p primitive_client --release --lib what_a_full_field_costs_a_frame -- --ignored --nocapture
/// ```
///
/// Two lines, because the frame pays this table twice over: the geometry
/// (`build_meshes_into`, at `DYNAMIC_REBUILD_HZ`), and `heard`, which the
/// frame loop asks at every frame rate, for the soundscape. (It asked
/// twice until the frogs were the server's: once more for the dangers a
/// client-side frog hushed at, `engine::critters`.) No `tick`: it would forget the whole field if
/// a slow round outlasted `STALE_AFTER`, and every entity reads the same
/// `Instant::now` without it.
#[test]
#[ignore = "a measurement, not an assertion"]
fn what_a_full_field_costs_a_frame() {
    use primitive_shared::animals::{Species, MAX_ANIMALS};
    let at = |shift: f32| -> Vec<EntityState> {
        (0..MAX_ANIMALS)
            .map(|i| {
                let species = Species::ALL[i % Species::ALL.len()];
                EntityState {
                    id: i as u64 + 1,
                    kind: EntityKind::Animal { species, yaw: i as f32 * 0.4, hurt: 0.0, attitude: primitive_shared::protocol::Attitude::Easy, growth: u8::MAX, tack: 0, glance: 0 },
                    x: f64::from((i % 10) as f32 * 3.0 + shift),
                    y: f64::from(20.0 + species.height() * 0.5),
                    z: f64::from((i / 10) as f32 * 3.0),
                }
            })
            .collect()
    };
    let mut entities = Entities::default();
    entities.set_tick_rate(20.0);
    entities.apply_snapshot(1, &at(0.0));
    entities.apply_snapshot(2, &at(0.2));
    let layers = FaceLayers::empty_for_test();
    let light = LightMap::new();
    let (mut v, mut i, mut iv, mut ii) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    const FRAMES: usize = 400;
    let (mut build, mut heard) = (Vec::new(), Vec::new());
    for _ in 0..9 {
        let started = Instant::now();
        for _ in 0..FRAMES {
            v.clear();
            i.clear();
            iv.clear();
            ii.clear();
            entities.build_meshes_into(Vec3::ZERO, &layers, &light, None, &mut v, &mut i, &mut iv, &mut ii);
        }
        build.push(started.elapsed().as_secs_f64() * 1e6 / FRAMES as f64);
        let started = Instant::now();
        for _ in 0..FRAMES {
            std::hint::black_box(entities.heard());
        }
        heard.push(started.elapsed().as_secs_f64() * 1e6 / FRAMES as f64);
    }
    let median = |times: &mut Vec<f64>| {
        times.sort_by(f64::total_cmp);
        times[times.len() / 2]
    };
    println!(
        "[entities] {} animals: build {:.1} us a rebuild ({} vertices, {} indices) | heard {:.2} us a call",
        entities.len(),
        median(&mut build),
        v.len(),
        i.len(),
        median(&mut heard)
    );
}

/// **Built of parts, a thing still lands on the ground** -- standing as it
/// falls and lying once it has settled (or set down by hand, which lies the
/// same): its lowest corner on the floor of the box the server moves, not
/// half a loaf under the grass (`lying_lift`) and not hovering.
#[test]
fn every_item_built_of_parts_touches_the_floor_standing_and_lying() {
    for row in crate::logic::models::item_rows() {
        let parts = crate::logic::models::item(row).expect("listed, so read");
        let model = parts.build(|_| Some(1), |_| true).expect("every picture has a layer");
        let scale = dropped_scale(&model);
        let floor = -ITEM_SCALE * 0.5;
        for (tip, lift) in [(0.0, dropped_lift(&model, scale)), (1.0, lying_lift(&model, scale))] {
            let (mut vertices, mut indices) = (Vec::new(), Vec::new());
            model.append_tipped(&mut vertices, &mut indices, [0.0, lift, 0.0], scale, 0.7, tip, 1, 15, 0);
            let lowest = vertices.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
            assert!((lowest - floor).abs() < 1e-4, "{row} tipped {tip}: its lowest corner is {lowest}, the floor {floor}");
        }
    }
}

/// "стрелы в любой тени чернеют очень сильно": a stuck arrow's point is
/// `archery::BITES_IN` inside the block it hit, and the arrow was lit by that
/// cell -- in a wall, a cell with no sky and no fire in it, and the cell above
/// it the same wall -- so every arrow in the side of anything was drawn as
/// black as the inside of the stone. The light every vertex of the arrow
/// carries has to be the light of the air in front of the wall.
#[test]
fn an_arrow_stuck_in_a_wall_is_lit_by_the_air_it_flew_through_not_the_stone_it_bit() {
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_COBBLESTONE, BLOCK_STONE, CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME};
    let mut chunks = crate::logic::chunk_manager::ChunkManager::new(4);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
        }
    }
    // A wall five high along x = 4, its east face open to the sky.
    for z in 0..CHUNK_SIZE_Z {
        for y in 1..=5 {
            blocks[Chunk::index(4, y, z)] = BLOCK_COBBLESTONE;
        }
    }
    chunks.insert(Chunk { pos: ChunkPos::new(0, 0), blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, ChunkPos::new(0, 0));
    let air = light.sky(5, 3, 8);
    assert!(air > 0, "the air beside the wall is in the dark, which would prove nothing");
    assert_eq!(light.sky(4, 3, 8).max(light.sky(4, 4, 8)), 0, "the wall lets the sky in, which would prove nothing");

    let model = sprite(&["...#", "..#.", ".#..", "#..."]);
    // Shot west into the wall's face at x = 5; the point bit in to 4.88.
    let at = DVec3::new(4.88, 3.4, 8.5);
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    append_arrow(&model, at, Vec3::new(-1.0, -0.1, 0.0), Vec3::ZERO, &FaceLayers::empty_for_test(), &light, 0, &mut vertices, &mut indices);
    assert!(!vertices.is_empty());
    for v in &vertices {
        assert_eq!(v.packed & 15, u32::from(air), "an arrow in a wall is lit by the stone's sky, not the air's");
    }
}

/// One of this player's arrows as the server sends it.
fn our_arrow(id: EntityId, at: (f64, f64, f64), stuck: bool) -> EntityState {
    EntityState {
        id,
        x: at.0,
        y: at.1,
        z: at.2,
        kind: EntityKind::Arrow { block: primitive_shared::arms::BLOCK_FLINT_ARROW, velocity: [30.0, 0.0, 0.0], stuck, shooter: 7, lodged: None },
    }
}

/// A shot loosed along +x from a hundred blocks up.
fn a_shot() -> crate::logic::arms::Arms {
    let mut arms = crate::logic::arms::Arms::default();
    let bow = primitive_shared::arms::BLOCK_BOW;
    arms.loosed(DVec3::new(0.0, 100.0, 0.0), Vec3::X, bow, 1.0, primitive_shared::arms::BLOCK_FLINT_ARROW, Vec3::ZERO);
    arms
}

/// **"Из лука летит 2 стрелы"**: the shot this side flies and the server's
/// copy of it are one arrow -- the shot while the copy is in the air, even
/// after the shot has come down here (which it does first, a round trip
/// and a snapshot sooner); the copy the moment the server says it is in
/// something.
#[test]
fn a_shot_and_its_copy_on_the_server_are_one_arrow_on_the_screen_from_the_string_to_the_ground() {
    let mut arms = a_shot();
    let mut entities = Entities::default();
    entities.set_own_arrows(&arms, 7);
    assert_eq!(entities.arrows_seen().len(), 1, "a shot not yet on the server");

    entities.apply_snapshot(1, &[our_arrow(40, (2.0, 100.0, 0.0), false)]);
    entities.set_own_arrows(&arms, 7);
    let seen = entities.arrows_seen();
    assert_eq!(seen.len(), 1, "the shot and its copy in the air: {seen:?}");
    assert!(seen[0].own, "the copy was drawn in place of the shot this side is flying");

    // The shot comes down here first; the copy is still flying behind it.
    arms.flights[0].landed = Some(0.0);
    entities.set_own_arrows(&arms, 7);
    let seen = entities.arrows_seen();
    assert_eq!(seen.len(), 1, "the copy flew in beside the shot already down: {seen:?}");
    assert!(seen[0].own && seen[0].stuck);

    // The server's copy goes in: it is the arrow now, where the server has it.
    entities.apply_snapshot(2, &[our_arrow(40, (20.0, 100.0, 0.0), true)]);
    entities.set_own_arrows(&arms, 7);
    let seen = entities.arrows_seen();
    assert_eq!(seen.len(), 1, "the shot and its copy both down: {seen:?}");
    assert!(!seen[0].own, "the shot did not give way to the server's arrow in the ground");
}

/// Pairing shot by shot, not hiding by whose: an arrow of the last shot
/// standing in a tree is still drawn while the next one flies, and a
/// second arrow of ours in the air with no shot of its own is drawn too.
#[test]
fn the_last_shot_still_stands_in_the_tree_while_the_next_one_flies() {
    let arms = a_shot();
    let mut entities = Entities::default();
    entities.apply_snapshot(1, &[our_arrow(30, (5.0, 101.0, 3.0), true), our_arrow(41, (2.0, 100.0, 0.0), false)]);
    entities.set_own_arrows(&arms, 7);
    let seen = entities.arrows_seen();
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert!(seen.iter().any(|a| !a.own && a.stuck), "the arrow in the tree went out while the next shot flew");

    let three = [our_arrow(30, (5.0, 101.0, 3.0), true), our_arrow(41, (3.0, 100.0, 0.0), false), our_arrow(42, (1.0, 100.0, 0.0), false)];
    entities.apply_snapshot(2, &three);
    entities.set_own_arrows(&arms, 7);
    assert_eq!(entities.arrows_seen().len(), 3, "an arrow of ours with no shot to stand for it was hidden");
}

/// **A spear flies point first**: its drawing laid along its velocity, the
/// point at the flight's own point and the butt two blocks back along the way
/// it came -- going up, level, coming down and across, and the same standing
/// in a trunk. It used to be drawn as any thrown thing, turning end over end
/// at the size of a knife on the ground.
#[test]
fn a_flying_spear_is_drawn_along_its_flight_with_its_point_where_the_flight_is() {
    let model = crate::logic::models::item("iron_spear").and_then(|item| item.build(|_| Some(0), |_| true).ok()).expect("a spear model");
    let along = |c: [f32; 3]| (c[0] + c[1]) * std::f32::consts::FRAC_1_SQRT_2;
    let corners: Vec<[f32; 3]> = model.quads.iter().flat_map(|q| q.corners).collect();
    let tip = corners.iter().copied().max_by(|a, b| along(*a).total_cmp(&along(*b))).expect("corners");
    let butt = corners.iter().copied().min_by(|a, b| along(*a).total_cmp(&along(*b))).expect("corners");
    let at = DVec3::new(3.0, 70.0, -5.0);
    for velocity in [Vec3::new(20.0, 12.0, 3.0), Vec3::new(24.0, 0.0, 0.0), Vec3::new(-14.0, -16.0, 6.0), Vec3::new(0.5, -21.0, 0.2)] {
        let transform = spear_transform(&model, at, velocity);
        let drawn_tip = transform.transform_point3(Vec3::from(tip));
        let drawn_butt = transform.transform_point3(Vec3::from(butt));
        let axis = (drawn_tip - drawn_butt).normalize();
        assert!(axis.dot(velocity.normalize()) > 0.999, "a spear going {velocity} is drawn along {axis}");
        // The point is the flight's, to within the width of the point.
        assert!((drawn_tip - at.as_vec3()).length() < 0.06, "the point is drawn {} off the flight", (drawn_tip - at.as_vec3()).length());
        let length = (drawn_tip - drawn_butt).length();
        assert!((length - primitive_shared::throwing::SPEAR_LENGTH).abs() < 0.08, "a spear in the air is {length} blocks long");
    }
}


/// A spear's picture: a haft a texel wide from the bottom left corner of
/// its tile to the top right, the way every haft in the pack is drawn.
fn a_haft() -> crate::engine::item_model::ItemModel {
    let rows: Vec<String> = (0..16).map(|y| (0..16).map(|x| if x + y == 15 { '#' } else { '.' }).collect()).collect();
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    sprite(&rows)
}

/// **The reaching hand aims at what is drawn.** «При попытке поднять
/// предмет нужно навестись на центр, а не на модель»: a drop was reached by
/// a box a forearm wide round the middle of its collision cube, whatever it
/// was drawn as, so a spear two metres long on the grass took a click at its
/// middle and nowhere else. A look at the haft near its end reaches it now,
/// and a look at the empty corner of its tile beside the haft does not.
#[test]
fn a_spear_on_the_grass_is_picked_up_by_its_haft_and_not_by_the_grass_beside_it() {
    use primitive_shared::types::BLOCK_FLINT_SPEAR;
    let lying = || EntityState { id: 5, kind: EntityKind::Item { block: BLOCK_FLINT_SPEAR, count: 1 }, x: 0.5, y: 20.15, z: 0.5 };
    let mut entities = Entities::default();
    entities.know_item_shapes(std::sync::Arc::new(HashMap::from([(BLOCK_FLINT_SPEAR, a_haft())])));
    entities.apply_snapshot(1, &[lying()]);
    entities.apply_snapshot(2, &[lying()]);
    entities.tick(0.016);
    let now = entities.now.expect("ticked");
    let entity = entities.entities.get(&5).expect("the spear is here");
    let model = a_haft();
    let pose = entities.item_pose(5, entity, BLOCK_FLINT_SPEAR, &model, now);
    let to_world = pose.transform(DVec3::ZERO);
    // A point a tenth in from the haft's end, and one in the empty corner
    // of the tile across from it, looked at from a stride up and back.
    let end = to_world.transform_point3(Vec3::new(0.4, 0.4, 0.0)).as_dvec3();
    let corner = to_world.transform_point3(Vec3::new(0.4, -0.4, 0.0)).as_dvec3();
    let eye = DVec3::new(0.5, 21.8, -1.0);
    let at = |point: DVec3| entities.aimed_pickup(eye, (point - eye).as_vec3().normalize(), 4.5);
    assert!(
        (end - entity.drawn(now)).length() > 0.5,
        "the end of the haft is {} from the middle: not a spear's end",
        (end - entity.drawn(now)).length()
    );
    assert_eq!(at(end).map(|hit| hit.0), Some(5), "a look at the end of the haft did not reach the spear");
    assert_eq!(at(corner), None, "a look at the grass beside the haft picked the spear up");
}

/// **A dropped plate lies flat from the moment it is seen**, and does not
/// stand up first: «предметы сначала встают, а потом ложатся». It was drawn
/// upright until two snapshots had it in one place and then tipped over a
/// quarter second, so every drop thrown down -- and every one that came
/// into view already lying -- stood up and fell over.
#[test]
fn a_dropped_plate_lies_flat_while_it_falls_and_from_the_first_frame_it_is_seen() {
    let falling = |y: f64| EntityState { id: 6, kind: EntityKind::Item { block: BLOCK_SAND, count: 1 }, x: 0.5, y, z: 0.5 };
    let mut entities = Entities::default();
    entities.know_item_shapes(std::sync::Arc::new(HashMap::from([(BLOCK_SAND, a_haft())])));
    entities.apply_snapshot(1, &[falling(22.0)]);
    entities.tick(0.016);
    let model = a_haft();
    let entity = entities.entities.get(&6).expect("the drop is here");
    let pose = entities.item_pose(6, entity, BLOCK_SAND, &model, entities.now.expect("ticked"));
    assert_eq!(pose.tip, 1.0, "a plate first seen in the air was drawn standing");
    entities.apply_snapshot(2, &[falling(21.5)]);
    entities.tick(0.016);
    let entity = entities.entities.get(&6).expect("the drop is here");
    let pose = entities.item_pose(6, entity, BLOCK_SAND, &model, entities.now.expect("ticked"));
    assert_eq!(pose.tip, 1.0, "a falling plate was drawn standing");
}

/// **A thrown tumbleweed flies as the ball it rolls as**: «если кинуть с
/// замахом перекати-поле, оно станет 2D-текстурой на время полёта». It took
/// the arm for a thrown stone, which draws a flat picture cut from the icon.
#[test]
fn a_thrown_tumbleweed_flies_as_its_ball_and_not_as_a_flat_picture() {
    use primitive_shared::types::BLOCK_TUMBLEWEED;
    let mut entities = Entities::default();
    let thrown = EntityState {
        id: 41,
        x: 2.0,
        y: 30.0,
        z: 0.5,
        kind: EntityKind::Arrow { block: BLOCK_TUMBLEWEED, velocity: [8.0, 2.0, 0.0], stuck: false, shooter: 9, lodged: None },
    };
    entities.apply_snapshot(1, &[thrown]);
    entities.tick(0.016);
    let layers = FaceLayers::empty_for_test();
    let (vertices, _) = entities.build_mesh(&layers, &LightMap::new());
    let (mut ball, mut ball_indices): (Vec<crate::engine::mesh::Vertex>, Vec<u32>) = (Vec::new(), Vec::new());
    crate::logic::tumbleweed_model::append(Vec3::ZERO, glam::Quat::IDENTITY, 0, (15, 0), &mut ball, &mut ball_indices);
    assert_eq!(vertices.len(), ball.len(), "a thrown tumbleweed was not drawn as its ball");
}
