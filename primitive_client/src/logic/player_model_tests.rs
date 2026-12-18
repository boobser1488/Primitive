//! The tests of `player_model`: the figure's geometry, what it wears, what it
//! holds, and the body it leaves.

use super::*;
use crate::logic::player_pose::{joint_angle, Joint};
use primitive_shared::geometry::PLAYER_HEIGHT;

#[test]
fn small_materials_remain_in_the_palm_of_a_bent_arm() {
    use primitive_shared::types::*;
    for held in [BLOCK_PEBBLE, BLOCK_FLINT, BLOCK_CLAY, BLOCK_HANDFUL_CLAY, BLOCK_IRON_BLOOM] {
        let pose = Pose { outfit: Outfit { holding: held, ..Outfit::BARE }, ..walking() };
        let mut bent = rig(&pose);
        bent.elbow[0] = 1.2;
        let figure = Figure::new(&pose, &bent, Vec3::ZERO);
        let palm = fist_frame(&figure, Side::Right).transform_point3(palm_in_fist());
        assert!(block_frame(&figure, held).transform_point3(Vec3::ZERO).distance(palm) < 1e-5);
    }
}

#[test]
fn clay_keeps_its_size_and_touches_the_hand_in_both_views() {
    use primitive_shared::types::BLOCK_CLAY;
    let pose = holding(BLOCK_CLAY);
    let eye = eye_block_frame(BLOCK_CLAY, Vec3::ZERO, EYE_BLOCK_UP, EYE_BLOCK_ACROSS);
    let bottom = eye.transform_point3(Vec3::NEG_Y * 0.5);
    assert!(bottom.length() < 0.02, "clay floats above the fist: {bottom}");
    for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let pose = Pose { arm: Some(Arm::Place(t)), ..pose };
        let figure = Figure::new(&pose, &rig(&pose), Vec3::ZERO);
        let frame = block_frame(&figure, BLOCK_CLAY);
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            let size = frame.transform_vector3(axis).length();
            assert!((size - eye.transform_vector3(axis).length()).abs() < 1e-5);
            assert!((0.20..0.25).contains(&size));
        }
        let fist = fist_of(&figure, Side::Right);
        assert!(frame.transform_point3(Vec3::ZERO).distance(fist) < 0.16);
    }
}

fn drawn(pose: &Pose) -> Vec<ActorVertex> {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    append(pose, Vec3::ZERO, [1.0; 3], &mut vertices, &mut indices);
    vertices
}

fn span(vertices: &[ActorVertex], axis: usize) -> (f32, f32) {
    vertices.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v.position[axis]), hi.max(v.position[axis])))
}

fn walking() -> Pose {
    Pose { speed: WALKING, ..Pose::default() }
}

/// Standing still, wearing one thing.
fn wearing(slot: Slot, block: BlockId) -> Pose {
    let mut outfit = Outfit::BARE;
    outfit.worn[slot.index()] = block;
    Pose { outfit, ..Pose::default() }
}

/// A full iron set: the loudest thing a player can wear.
fn in_full_iron() -> Pose {
    use primitive_shared::types::*;
    let mut outfit = Outfit::BARE;
    for block in [BLOCK_IRON_HELM, BLOCK_IRON_CUIRASS, BLOCK_IRON_GREAVES, BLOCK_IRON_BOOTS] {
        let slot = primitive_shared::equipment::slot_of(block).expect("a garment");
        outfit.worn[slot.index()] = block;
    }
    Pose { outfit, ..Pose::default() }
}

fn boxes(vertices: &[ActorVertex]) -> impl Iterator<Item = &[ActorVertex]> {
    vertices.chunks_exact(24)
}

fn layer_of(v: &ActorVertex) -> u32 {
    v.light >> SKIN_LAYER_SHIFT
}

/// Whether a layer is one of the garments' pictures.
fn is_garment(layer: u32) -> bool {
    (FIRST_GARMENT_LAYER..FIRST_GARMENT_LAYER + GARMENTS as u32).contains(&layer)
}

/// Every box faces out of itself, on every face.
///
/// **The fault this exists for**: `push_box` once wound its ±Z faces the
/// other way round, and the GPU -- which culls back faces on this pipeline --
/// threw away the side of the model facing the player. Every coordinate was
/// right, so nothing that checked the numbers could see it. Turned,
/// mid-stride, mid-blow and in full iron, because a rotation with a sign
/// error reflects, and a reflection reverses every winding.
#[test]
fn every_quad_of_the_player_is_wound_to_face_out_of_its_own_box() {
    for pose in [
        Pose::default(),
        walking(),
        Pose { yaw: 2.1, pitch: -0.7, phase: 0.31, speed: WALKING, arm: Some(Arm::Swing(0.4)), ..Pose::default() },
        Pose { arm: Some(Arm::Chop { phase: 0.5, raised: 1.0 }), crouch: 1.0, ..in_full_iron() },
        Pose { posture: Posture::Mounted, ..in_full_iron() },
        Pose { posture: Posture::Swimming, phase: 0.2, ..Pose::default() },
    ] {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        append(&pose, Vec3::new(3.0, 70.0, -8.0), [1.0; 3], &mut vertices, &mut indices);
        assert!(vertices.len() >= PARTS.len() * 24);
        for (index, one) in boxes(&vertices).enumerate() {
            let centre: Vec3 = one.iter().fold(Vec3::ZERO, |sum, v| sum + Vec3::from(v.position)) / 24.0;
            for face in 0..6 {
                let quad = &one[face * 4..face * 4 + 4];
                let a = Vec3::from(quad[0].position);
                let normal = (Vec3::from(quad[1].position) - a).cross(Vec3::from(quad[2].position) - a).normalize();
                let outward = (a + Vec3::from(quad[2].position)) * 0.5 - centre;
                assert!(normal.dot(outward) > 0.0, "box {index}, face {face} of {pose:?} is wound inside out");
            }
        }
    }
}

/// The named part indices still name those parts: the garments, the hand
/// and the tests address `PARTS` by number.
#[test]
fn the_named_part_indices_still_name_those_parts() {
    for (index, name) in [
        (HEAD, "head"),
        (TORSO, "torso"),
        (ARM_RIGHT, "arm right"),
        (FOREARM_RIGHT, "forearm right"),
        (ARM_LEFT, "arm left"),
        (FOREARM_LEFT, "forearm left"),
        (LEG_RIGHT, "leg right"),
        (SHIN_RIGHT, "shin right"),
        (LEG_LEFT, "leg left"),
        (SHIN_LEFT, "shin left"),
    ] {
        assert_eq!(PARTS[index].name, name, "PARTS[{index}] moved");
    }
    for &(part, _, low, high) in covers() {
        let p = &PARTS[part];
        let (bottom, top) = (p.at[1] - p.size[1] * 0.5, p.at[1] + p.size[1] * 0.5);
        assert!(low >= bottom && high <= top && low < high, "a garment covers {low}..{high} of {} ({bottom}..{top})", p.name);
    }
}

/// **A limb's two boxes are the limb**: an upper arm and a forearm, a thigh
/// and a shin, stacked flush, one picture between them, the whole of the
/// limb's picture used once.
#[test]
fn the_two_boxes_of_a_limb_are_one_limb_cut_at_the_joint() {
    for (upper, lower) in [(ARM_RIGHT, FOREARM_RIGHT), (ARM_LEFT, FOREARM_LEFT), (LEG_RIGHT, SHIN_RIGHT), (LEG_LEFT, SHIN_LEFT)] {
        let (a, b) = (&PARTS[upper], &PARTS[lower]);
        assert_eq!(a.limb, b.limb);
        assert_eq!(a.sheet, b.sheet);
        assert!((a.band.1 - b.band.0).abs() < 1e-6, "{} and {} do not meet", a.name, b.name);
        let (a_bottom, b_top) = (a.at[1] - a.size[1] * 0.5, b.at[1] + b.size[1] * 0.5);
        assert!((a_bottom - b_top).abs() < 1e-6, "{} ends at {a_bottom} and {} starts at {b_top}", a.name, b.name);
        let [_, ay, _, ah] = net(a, 5);
        let [_, by, _, bh] = net(b, 5);
        let [_, wy, _, wh] = limb_net(a.sheet, a.limb, 5);
        assert!((ay - wy).abs() < 1e-6 && (by + bh - wy - wh).abs() < 1e-6 && (ah + bh - wh).abs() < 1e-6);
    }
}

/// A player stands in the box the rest of the game gives them.
///
/// The physics, the anti-cheat and the aim all use `PLAYER_HEIGHT`; a model
/// that grew past it is a body you can see and walk through. Within a
/// sixteenth, because the figure is on the texel grid and 28.8 sixteenths is
/// not on it (`TALL`).
#[test]
fn a_player_stands_in_the_box_the_rest_of_the_game_gives_them() {
    let vertices = drawn(&Pose::default());
    let (low, high) = span(&vertices, 1);
    assert!((-0.001..0.05).contains(&low), "the feet are at {low}, not on the ground");
    assert!((high - TALL * SCALE).abs() < 1e-4, "the head reaches {high}, not the {TALL} sixteenths the figure is drawn to");
    // Within a sixteenth: the head a sixteenth smaller ("чуть-чуть уменьши
    // голову игрокам") is 28 against 28.8, where the old 29 was over it by
    // a fifth.
    assert!((high - PLAYER_HEIGHT).abs() <= 1.0 / 16.0, "the head reaches {high} of a {PLAYER_HEIGHT} player");
    for axis in [0, 2] {
        let (a, b) = span(&vertices, axis);
        assert!(b - a < 0.8, "the model is {} across axis {axis}, well past the 0.6 block collider", b - a);
    }
}

/// **The feet do not slide**: through a whole stride at a walk and at a run,
/// the sole of the leg carrying the weight stays on the ground and stays
/// where it was put while the body goes over it -- measured on the drawn
/// figure, moved along at its speed, not on the angles.
#[test]
fn a_walking_figure_plants_its_feet_and_does_not_slide_them() {
    for speed in [WALKING, WALKING * 1.5] {
        let rate = speed * crate::logic::player_pose::cycles_per_block(speed);
        let sole = |phase: f32| {
            let pose = Pose { speed, phase, ..Pose::default() };
            let feet = Vec3::new(phase / rate * speed, 0.0, 0.0);
            let figure = Figure::new(&pose, &rig(&pose), feet);
            let shin = &PARTS[SHIN_RIGHT];
            figure.place(SHIN_RIGHT, Vec3::new(shin.at[0], 0.0, 0.0))
        };
        // The right foot is down from the start of the stride for `duty` of
        // it: everything but the instant it lands and the instant it lifts.
        let duty = crate::logic::player_pose::duty(speed);
        let (from, span) = (0.05 * duty, 0.9 * duty);
        let steps = 40;
        let (mut lowest, mut highest) = (f32::MAX, f32::MIN);
        let mut slid = 0.0f32;
        let mut last = sole(from);
        for k in 1..=steps {
            let phase = from + span * k as f32 / steps as f32;
            let here = sole(phase);
            lowest = lowest.min(here.y);
            highest = highest.max(here.y);
            slid = slid.max((here.x - last.x).abs() / (span / steps as f32 / rate));
            last = here;
        }
        assert!(lowest > -0.04 && highest < 0.06, "at {speed} the planted sole goes from {lowest} to {highest}");
        assert!(slid < speed * 0.3, "at {speed} blocks a second the planted sole slides at {slid} blocks a second");
    }
}

/// Standing still is standing still -- except for the breath.
#[test]
fn a_player_who_is_not_moving_does_not_walk_on_the_spot() {
    let still = drawn(&Pose { phase: 0.35, ..Pose::default() });
    let also_still = drawn(&Pose { phase: 0.9, ..Pose::default() });
    for (a, b) in still.iter().zip(also_still.iter()) {
        assert!((Vec3::from(a.position) - Vec3::from(b.position)).length() < 1e-6, "the legs moved while the player stood still");
    }
}

/// ...and a standing player is not at attention.
#[test]
fn a_standing_player_still_breathes() {
    let arm = |age: f32| joint_angle(Joint::ArmRight, &Pose { age, ..Pose::default() });
    let apart = (arm(0.0) - arm(1.25)).abs();
    assert!(apart > 0.005, "nothing about a standing player moves ({apart})");
    assert!(apart < 0.1, "a standing player is fidgeting ({apart})");
    assert!(arm(0.0) > 0.05, "the arms are at attention");
}

/// A sprint is a longer stride, not a faster wave.
#[test]
fn a_running_player_swings_further_than_a_walking_one() {
    // As the right foot lands: how far forward it reaches.
    let at = |speed: f32| joint_angle(Joint::LegRight, &Pose { phase: 0.0, speed, ..Pose::default() }).abs();
    assert!(at(WALKING * 1.5) > at(WALKING * 0.5) + 0.05);
}

/// Legs stop cycling when the feet leave the ground: drawn up, not walking.
#[test]
fn a_player_in_the_air_is_not_walking() {
    let a = rig(&Pose { phase: 0.25, air: 1.0, rise: 4.0, ..walking() });
    let b = rig(&Pose { phase: 0.75, air: 1.0, rise: 4.0, ..walking() });
    for side in 0..2 {
        assert!((a.hip[side][0] - b.hip[side][0]).abs() < 1e-4, "a jump looks like a walk");
    }
    assert!(a.knee[0] > 0.6, "the knees are not drawn up in a jump");
}

/// Turning turns the whole of them, the light with it.
#[test]
fn turning_a_player_turns_what_the_light_falls_on() {
    let north = drawn(&Pose::default());
    let east = drawn(&Pose { yaw: std::f32::consts::FRAC_PI_2, ..Pose::default() });
    assert!(north.iter().zip(east.iter()).any(|(a, b)| (a.normal[0] - b.normal[0]).abs() > 0.5), "the model turned but its faces were lit as before");
}

/// The figure faces the way the server says they are facing: at a yaw of
/// nought the face -- the head's -Z face -- is the furthest along +X.
#[test]
fn a_player_faces_the_way_they_are_looking() {
    let vertices = drawn(&Pose::default());
    let head = &vertices[0..24];
    let front = &head[5 * 4..5 * 4 + 4];
    let front_x = front.iter().map(|v| v.position[0]).fold(f32::MIN, f32::max);
    let any_x = head.iter().map(|v| v.position[0]).fold(f32::MIN, f32::max);
    assert!((front_x - any_x).abs() < 1e-6, "the face is at x={front_x} and the back of the head at {any_x}");
}

/// The skin chosen is the layer every bare box of the figure reads.
#[test]
fn a_figure_wears_the_skin_it_was_given() {
    for skin in 0..SKINS as u8 {
        let vertices = drawn(&Pose { skin, ..Pose::default() });
        assert!(vertices.iter().all(|v| layer_of(v) == u32::from(skin)), "skin {skin} was not worn");
    }
    // A skin nobody has is the first, not a picture past the end of the array.
    let vertices = drawn(&Pose { skin: 200, ..Pose::default() });
    assert!(vertices.iter().all(|v| layer_of(v) == 0));
}

/// **Every face lands on a painted part of its picture**, for every skin and
/// for the garments: a face that reads a part of the sheet nobody painted is
/// a transparent limb that no test of the geometry can see.
#[test]
fn every_face_of_the_model_lands_on_a_painted_part_of_its_picture() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/textures");
    let read = |file: &str| image::open(dir.join(file)).unwrap_or_else(|e| panic!("{file} is missing ({e})")).to_rgba8();
    let pictures: Vec<image::RgbaImage> = SKIN_FILES.iter().chain(GARMENT_FILES.iter()).map(|file| read(file)).collect();
    let mut dressed = in_full_iron();
    dressed.outfit.worn[Slot::Back.index()] = primitive_shared::types::BLOCK_RUCKSACK;
    // Every wearable thing, one at a time: what it covers and every piece
    // of it standing off the body reads painted texels.
    for block in every_wearable() {
        let vertices = drawn(&wearing(primitive_shared::equipment::slot_of(block).expect("wearable"), block));
        for quad in vertices.chunks_exact(4).filter(|quad| is_garment(layer_of(&quad[0]))) {
            let picture = &pictures[layer_of(&quad[0]) as usize];
            let (u0, u1) = quad.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v.uv[0]), b.max(v.uv[0])));
            let (v0, v1) = quad.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v.uv[1]), b.max(v.uv[1])));
            for ty in (v0 * SHEET_HEIGHT).round() as u32..(v1 * SHEET_HEIGHT).round() as u32 {
                for tx in (u0 * SHEET_WIDTH).round() as u32..(u1 * SHEET_WIDTH).round() as u32 {
                    assert_eq!(picture.get_pixel(tx, ty).0[3], 255, "garment texel ({tx}, {ty}) is transparent and a face of {block} reads it");
                }
            }
        }
    }
    for skin in 0..SKINS as u8 {
        for pose in [Pose { skin, ..Pose::default() }, Pose { skin, ..dressed }] {
            let vertices = drawn(&pose);
            for quad in vertices.chunks_exact(4) {
                let picture = &pictures[layer_of(&quad[0]) as usize];
                let (sx, sy) = (picture.width() as f32, picture.height() as f32);
                let (u0, u1) = quad.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v.uv[0]), b.max(v.uv[0])));
                let (v0, v1) = quad.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v.uv[1]), b.max(v.uv[1])));
                for ty in (v0 * sy).round() as u32..(v1 * sy).round() as u32 {
                    for tx in (u0 * sx).round() as u32..(u1 * sx).round() as u32 {
                        assert_eq!(
                            picture.get_pixel(tx, ty).0[3],
                            255,
                            "layer {} texel ({tx}, {ty}) is transparent and a face of skin {skin} reads it",
                            layer_of(&quad[0])
                        );
                    }
                }
            }
        }
    }
}

/// **A garment is drawn in its own material's picture, untinted**, over the
/// band of the body it covers -- its standing pieces too -- and the body
/// elsewhere is untouched. The tint is the figure's, never the garment's:
/// one grey picture tinted by `hotbar::icon_tint` made every garment the
/// same cloth in another colour ("большую часть одежды сделай текстурой").
#[test]
fn a_garment_is_drawn_in_its_own_picture_and_not_tinted() {
    use primitive_shared::types::BLOCK_IRON_HELM;
    let vertices = drawn(&wearing(Slot::Head, BLOCK_IRON_HELM));
    let worn: Vec<&ActorVertex> = vertices.iter().filter(|v| is_garment(layer_of(v))).collect();
    assert_eq!(worn.len(), 24 * (1 + HELM.len()), "a helmet should be its band, its shell and its nasal");
    for v in &worn {
        assert_eq!(layer_of(v), garment_layer(BLOCK_IRON_HELM), "a piece of the helmet is drawn from another material's picture");
        assert_eq!(v.color, [1.0; 3], "the helmet is tinted over its own picture");
    }
    assert_eq!(layer_of(&vertices[24 * 3]), skin_layer(0), "the body under it took the garment's picture");
}

/// **Two garments worn in one place are never one picture**: every two
/// wearables of a slot read different sheets, so a wool cap and a leather
/// one, a tunic and a cuirass, are told apart by what they are drawn as. A
/// material's sheet holds one garment a slot, which is the whole reason
/// one sheet a material is enough (`GARMENT_FILES`). Snowshoes are let off:
/// they draw nothing on the feet' band (`draws_band`), only their frame.
#[test]
fn two_garments_worn_in_one_place_are_never_one_picture() {
    let all = every_wearable();
    let slot = |block| primitive_shared::equipment::slot_of(block).expect("wearable");
    for (i, &a) in all.iter().enumerate() {
        for &b in &all[i + 1..] {
            if slot(a) != slot(b) || !draws_band(a) || !draws_band(b) {
                continue;
            }
            assert_ne!(
                garment_layer(a),
                garment_layer(b),
                "{} and {} are worn in one place and drawn from one picture",
                primitive_shared::types::block_name(a),
                primitive_shared::types::block_name(b)
            );
        }
    }
    // ...and a cloak's cape, which is all a cloak draws, is its own
    // material: the three of them read three sheets.
    use primitive_shared::types::{BLOCK_FUR_CLOAK, BLOCK_GRASS_CAPE, BLOCK_WOOL_CLOAK};
    let capes = [BLOCK_FUR_CLOAK, BLOCK_WOOL_CLOAK, BLOCK_GRASS_CAPE].map(garment_layer);
    assert!(capes[0] != capes[1] && capes[1] != capes[2] && capes[0] != capes[2], "two cloaks share a picture: {capes:?}");
}

/// **Two different garments on the same part are drawn from two different
/// layers** -- seen on the figure, not only in the table: a leather tunic
/// and a wool one put on the same torso give the torso's band two layers.
#[test]
fn two_garments_on_the_same_part_are_drawn_from_two_different_layers() {
    use primitive_shared::types::{BLOCK_LEATHER_TUNIC, BLOCK_QUILTED_JACKET, BLOCK_WOOL_TUNIC};
    let torso = |block| layer_of(&drawn(&wearing(Slot::Chest, block))[TORSO * 24]);
    let (leather, wool, quilted) = (torso(BLOCK_LEATHER_TUNIC), torso(BLOCK_WOOL_TUNIC), torso(BLOCK_QUILTED_JACKET));
    assert!(is_garment(leather) && is_garment(wool) && is_garment(quilted), "the torso is not drawn in a garment");
    assert!(leather != wool && wool != quilted && leather != quilted, "two tunics on one torso are one picture: {leather} {wool} {quilted}");
}

/// **A worn tunic adds no box to the figure**: its belt is painted across
/// its waist, not a box across it, and the same holds for every cap, coat,
/// pair of leggings, boot and mitten -- the lumps the owner asked to be rid
/// of ("большую часть одежды сделай текстурой"). What still adds boxes is
/// armour ("броню объёмной"), a cloak's cape, snowshoes and the rucksack.
#[test]
fn a_worn_tunic_adds_no_box_to_the_figure() {
    use primitive_shared::types::*;
    // The bands a garment covers split parts, so a figure in clothes may be
    // more boxes than a bare one; none of them stand off the body. Counted
    // as boxes outside the bare figure's parts.
    for block in [
        BLOCK_LEATHER_TUNIC,
        BLOCK_WOOL_TUNIC,
        BLOCK_CLOTH_TUNIC,
        BLOCK_TARRED_TUNIC,
        BLOCK_QUILTED_JACKET,
        BLOCK_LEATHER_CAP,
        BLOCK_WOOL_CAP,
        BLOCK_CLOTH_CAP,
        BLOCK_FUR_HOOD,
        BLOCK_LEATHER_LEGGINGS,
        BLOCK_LEATHER_BOOTS,
        BLOCK_WOOL_BOOTS,
        BLOCK_LEATHER_SHOES,
        BLOCK_CLOTH_WRAPS,
        BLOCK_FUR_MITTENS,
    ] {
        assert!(trims_of(block).is_empty(), "{} stands a box off the body", block_name(block));
        let pose = wearing(primitive_shared::equipment::slot_of(block).expect("wearable"), block);
        assert!(worn_trims(&pose.outfit).is_empty(), "{} stands a box off the body", block_name(block));
        let (bare, dressed) = (drawn(&Pose::default()), drawn(&pose));
        for axis in 0..3 {
            assert_eq!(span(&bare, axis), span(&dressed, axis), "{} reaches past the bare body along axis {axis}", block_name(block));
        }
    }
    // The tunic exactly: it covers the whole torso and the whole upper arms,
    // so it splits nothing and adds nothing.
    let tunic = drawn(&wearing(Slot::Chest, BLOCK_LEATHER_TUNIC));
    assert_eq!(tunic.len(), drawn(&Pose::default()).len(), "a tunic is more boxes than the body it is on");
}

/// Every slot shows somewhere, at the right end of the body: a boot at the
/// foot, a cap on the head over the eyes and not down to the chin.
#[test]
fn every_slot_shows_and_a_boot_is_at_the_foot_and_a_cap_on_the_head() {
    use primitive_shared::types::*;
    for block in [BLOCK_IRON_HELM, BLOCK_IRON_CUIRASS, BLOCK_IRON_GREAVES, BLOCK_IRON_BOOTS] {
        let slot = primitive_shared::equipment::slot_of(block).expect("a garment");
        let vertices = drawn(&wearing(slot, block));
        let worn: Vec<ActorVertex> = vertices.into_iter().filter(|v| layer_of(v) == garment_layer(block)).collect();
        assert!(!worn.is_empty(), "the {} slot is worn and cannot be seen", slot.name());
        // The band, which comes before anything standing off it: a helmet's
        // nasal goes down the nose on purpose.
        let (low, high) = span(&worn[..24], 1);
        match slot {
            Slot::Feet => assert!(high < PLAYER_HEIGHT * 0.15, "the boots reach {high}"),
            Slot::Head => assert!(low > PLAYER_HEIGHT * 0.85, "the cap starts at {low}, over the face"),
            _ => {}
        }
    }
}

/// A dressed figure stands on the same ground as the bare one and is no
/// more than a sixteenth bigger anywhere: garments are worn on the body,
/// with only their pieces standing off it (`Trim`) -- a pauldron, a helmet's
/// crown, a nasal, a toe. Snowshoes are let off across and along: being
/// wider and longer than a foot is what they are.
#[test]
fn a_player_in_full_iron_stands_on_the_same_ground_and_barely_bigger() {
    let (bare, iron) = (drawn(&Pose::default()), drawn(&in_full_iron()));
    assert_eq!(span(&bare, 1).0, span(&iron, 1).0, "iron lifted the figure off the ground");
    for axis in 0..3 {
        let ((bare_lo, bare_hi), (iron_lo, iron_hi)) = (span(&bare, axis), span(&iron, axis));
        assert!(
            iron_lo >= bare_lo - SCALE - 1e-4 && iron_hi <= bare_hi + SCALE + 1e-4,
            "iron grew the figure more than a sixteenth along axis {axis}: {iron_lo}..{iron_hi} against {bare_lo}..{bare_hi}"
        );
    }
}

/// **A rucksack is one box behind the torso** and two straps down the
/// chest, riding the torso and not a limb, and a body on the ground is still
/// wearing the one it died in.
#[test]
fn a_rucksack_is_one_box_behind_the_torso_and_stays_on_a_body() {
    use primitive_shared::types::BLOCK_RUCKSACK;
    let bare = drawn(&Pose::default()).len();
    let packed = drawn(&wearing(Slot::Back, BLOCK_RUCKSACK));
    assert_eq!(packed.len(), bare + 24 * 3, "a rucksack is not a box and two straps");
    let pack = &packed[bare..bare + 24];
    // Behind: at a yaw of nought the back is -X.
    let torso_back = span(&packed[TORSO * 24..TORSO * 24 + 24], 0).0;
    assert!(span(pack, 0).1 <= torso_back + 1e-4, "the pack is inside the body");
    let mut striding = wearing(Slot::Back, BLOCK_RUCKSACK);
    striding.phase = 0.25;
    striding.speed = WALKING;
    let moving = drawn(&striding);
    // The torso and the pack move as one: however the stride turns and bobs
    // the body, the pack's middle stays as far from the torso's.
    let middle = |v: &[ActorVertex]| v.iter().map(|v| Vec3::from(v.position)).sum::<Vec3>() / v.len() as f32;
    let apart = |all: &[ActorVertex]| (middle(&all[bare..bare + 24]) - middle(&all[TORSO * 24..TORSO * 24 + 24])).length();
    assert!((apart(&packed) - apart(&moving)).abs() < 1e-4, "the pack swung with a limb");

    // A body is the figure fallen (`player_pose::lying_dead`), and wears it.
    let dead = |pose: Pose| drawn(&crate::logic::player_pose::lying_dead(pose, 0.0));
    let body = dead(Pose::default()).len();
    assert_eq!(dead(wearing(Slot::Back, BLOCK_RUCKSACK)).len(), body + 24 * 3, "a body on the ground lost its rucksack or its straps");
}

#[test]
fn wearing_nothing_costs_one_box_a_part() {
    assert_eq!(drawn(&Pose::default()).len(), PARTS.len() * 24);
}

/// **What a second copy of the arm's turn would get wrong**: a tool a foot
/// away from the fist holding it. The fist's frame and the arm's corners are
/// one turn, so a point of the forearm put through either lands in one
/// place, mid-blow, turned, crouched.
#[test]
fn a_carried_thing_hangs_off_the_hand_and_swings_with_the_arm() {
    let holding = |arm: Option<Arm>, yaw: f32| {
        let mut outfit = Outfit::BARE;
        outfit.holding = primitive_shared::types::BLOCK_STONE_AXE;
        Pose { outfit, arm, yaw, ..Pose::default() }
    };
    let feet = Vec3::new(3.0, 70.0, -8.0);
    for (arm, yaw) in [(None, 0.0), (Some(Arm::Swing(0.3)), 1.1), (Some(Arm::Eat(0.5)), -2.0), (Some(Arm::Chop { phase: 0.4, raised: 1.0 }), 0.6)] {
        let pose = holding(arm, yaw);
        let figure = Figure::new(&pose, &rig(&pose), feet);
        let frame = fist_frame(&figure, Side::Right);
        let up_the_arm = fist_local(Side::Right) + Vec3::new(0.0, 3.0, 0.0);
        let by_place = figure.place(FOREARM_RIGHT, up_the_arm);
        // The wrist turns what is held and not the arm, so take it back out.
        let by_frame = (frame * Mat4::from_rotation_x(-figure.rig.wrist[0])).transform_point3(Vec3::new(0.0, 3.0, 0.0) * SCALE);
        assert!((by_place - by_frame).length() < 1e-4, "the fist's frame is not the arm's ({by_place} against {by_frame})");
    }
    let rest = hand_point(&holding(None, 0.0), feet);
    let above = rest.y - feet.y;
    assert!((0.5..1.2).contains(&above), "the hand is {above} blocks off the ground");
    let struck = hand_point(&holding(Some(Arm::Swing(0.3)), 0.0), feet);
    assert!((struck - rest).length() > 0.25, "the pick stays put through a blow ({})", (struck - rest).length());
    let turned = hand_point(&holding(None, std::f32::consts::FRAC_PI_2), feet);
    assert!((turned - rest).length() > 0.2, "the hand did not turn with them");
}

/// The model of a shipped picture, cut the way the texture loader cuts it.
fn sprite(path: &str) -> crate::engine::item_model::ItemModel {
    let bytes = crate::embedded::texture(path).unwrap_or_else(|| panic!("{path} is not in this build"));
    let image = image::load_from_memory(bytes).expect("a PNG").to_rgba8();
    crate::engine::item_model::ItemModel::from_image(&image)
}

/// The butt and the head of a drawing held with `grip`, in the world.
fn ends(pose: &Pose, grip: Grip, model: &crate::engine::item_model::ItemModel) -> (Vec3, Vec3) {
    let transform = held_sprite_transform(pose, &rig(pose), Vec3::ZERO, Vec3::ZERO, grip, model);
    let (low, high) = model.drawn_box();
    (transform.transform_point3(Vec3::new(low[0], low[1], 0.0)), transform.transform_point3(Vec3::new(high[0], high[1], 0.0)))
}

fn holding(block: BlockId) -> Pose {
    let mut outfit = Outfit::BARE;
    outfit.holding = block;
    Pose { outfit, ..Pose::default() }
}

/// **An axe is held by its haft, standing up out of the fist with its head
/// forward** as the eye's own fist holds it (`HAFT_UP`), the fist at the
/// grip to the millimetre and the drawing at the eye's size; at the top of a
/// blow it is up over the shoulder and not behind the back, and where it
/// lands it is out in front.
#[test]
fn a_tool_is_gripped_near_the_butt_with_its_head_forward() {
    use primitive_shared::types::{BLOCK_STICK, BLOCK_STONE_AXE};
    for (block, path) in [(BLOCK_STONE_AXE, "tools/stone_axe.png"), (BLOCK_STICK, "plants/stick.png")] {
        let model = sprite(path);
        assert_eq!(Grip::of(block, true), Grip::Haft, "{path} is not held by a haft");
        let pose = holding(block);
        let (butt, head) = ends(&pose, Grip::Haft, &model);
        let hand = hand_point(&pose, Vec3::ZERO);
        let along = (head - butt).normalize();
        let gripped = butt + (head - butt) * EYE_HAFT_SHARE;
        assert!((gripped - hand).length() < 1e-3, "{path}: the fist is {} from the grip", (gripped - hand).length());
        assert!(along.y > 0.5 && along.x > 0.5, "{path}: the haft does not stand up and forward out of the fist ({along})");
        let (low, high) = model.drawn_box();
        let drawn = glam::Vec2::new(high[0] - low[0], high[1] - low[1]).length();
        assert!(((head - butt).length() - drawn * EYE_ITEM_SCALE).abs() < 1e-3, "{path}: not the eye's size");
        // The haft drawn is the haft `player_pose` measures.
        let measured = crate::logic::player_pose::haft_angle(&rig(&pose));
        let drawn = along.x.atan2(-along.y);
        assert!((measured - drawn).abs() < 0.02, "{path}: the haft is drawn at {drawn} and measured at {measured}");
        let top = ends(&Pose { arm: Some(Arm::Swing(0.3)), ..pose }, Grip::Haft, &model).1;
        let landed = ends(&Pose { arm: Some(Arm::Swing(0.5)), ..pose }, Grip::Haft, &model).1;
        assert!(top.y > PLAYER_HEIGHT * 0.95, "{path}: the head only reaches {} at the top of a blow", top.y);
        assert!(top.x > -0.25, "{path}: at the top of a blow the head is {} behind the back", -top.x);
        assert!(landed.x > 0.5, "{path}: the blow lands at {landed}");
    }
}

/// A spear is carried point up and forward, and levelled as it is driven,
/// the point out in front.
#[test]
fn a_spear_is_carried_point_up_and_driven_level() {
    use primitive_shared::types::BLOCK_FLINT_SPEAR;
    let model = sprite("tools/flint_spear.png");
    assert_eq!(Grip::of(BLOCK_FLINT_SPEAR, true), Grip::Spear);
    let pose = holding(BLOCK_FLINT_SPEAR);
    let (butt, point) = ends(&pose, Grip::Spear, &model);
    let along = (point - butt).normalize();
    assert!(along.x > 0.7 && along.y > 0.4, "a carried spear points {along}");
    assert!(butt.y > 0.0, "the butt is in the ground at {}", butt.y);
    let driven = Pose { arm: Some(Arm::Thrust(crate::logic::hand::LUNGE_HIT)), ..pose };
    let (butt, point) = ends(&driven, Grip::Spear, &model);
    let along = (point - butt).normalize();
    assert!(along.x > 0.95, "a driven spear points {along}");
    assert!(point.x > hand_point(&driven, Vec3::ZERO).x + 0.7, "the point is not out in front");
    // The elbow straightens: the fist is further out at the point than it
    // is drawn back.
    let drawn_back = hand_point(&Pose { arm: Some(Arm::Thrust(crate::logic::hand::LUNGE_COCK)), ..pose }, Vec3::ZERO);
    assert!(hand_point(&driven, Vec3::ZERO).x > drawn_back.x + 0.15, "a thrust does not drive the hand forward");
}

/// A rod is held by its butt, its tip over the fisher's head and out in
/// front, its line hanging from the tip.
#[test]
fn a_rod_is_held_by_its_butt_with_its_tip_up_and_out() {
    use primitive_shared::types::BLOCK_FISHING_ROD;
    let model = sprite("tools/fishing_rod.png");
    assert_eq!(Grip::of(BLOCK_FISHING_ROD, true), Grip::Rod);
    let pose = holding(BLOCK_FISHING_ROD);
    let (butt, tip) = ends(&pose, Grip::Rod, &model);
    let hand = hand_point(&pose, Vec3::ZERO);
    assert!((butt + (tip - butt) * ROD_GRIP - hand).length() < 1e-3, "the fist is not at the butt of the rod");
    assert!(tip.y > PLAYER_HEIGHT * 0.9, "the tip of a held rod is at {}", tip.y);
    assert!(tip.x > hand.x + 0.6, "the tip of a held rod is not out in front ({tip})");
}

/// **Somebody drawing a bow holds it out along the shot in the left hand,
/// upright, with the string back at the right hand.** It stayed in the
/// right hand at the cheek, a stick held by the ear.
#[test]
fn an_archer_holds_the_bow_upright_out_along_the_shot_with_the_string_back_at_the_other_hand() {
    let bytes = crate::embedded::texture("arms/bow.png").expect("a picture this build ships");
    let image = image::load_from_memory(bytes).expect("a PNG").to_rgba8();
    let parts = crate::engine::item_model::BowParts::from_image(&image).expect("a bow with a string");
    let pose = Pose { draw: 1.0, nocked: true, ..holding(primitive_shared::arms::BLOCK_BOW) };
    let figure = Figure::new(&pose, &rig(&pose), Vec3::ZERO);
    let (frame, pull) = drawn_bow_frame(&pose, &figure, &parts);
    let point = |p: [f32; 2]| frame.transform_point3(Vec3::new(p[0], p[1], 0.0));
    let [upper, lower] = parts.nocks.map(point);
    let left = figure.place(FOREARM_LEFT, fist_local(Side::Left));
    let right = figure.place(FOREARM_RIGHT, fist_local(Side::Right));
    let fingers = frame.transform_point3(parts.nock_point(pull));
    // A yaw of nought looks along +x.
    assert!(upper.y - lower.y > 0.6, "the bow is not upright: nocks at {upper} and {lower}");
    assert!(left.x > right.x + 0.3, "the bow hand at {left} is not out ahead of the drawing hand at {right}");
    let middle = (upper + lower) * 0.5;
    assert!(left.x > middle.x, "the grip at {left} is behind the string at {middle}");
    assert!(pull > 0.15, "the string is back only {pull}");
    // In the hand, not beside it: it was a third of a block off.
    assert!((fingers - right).length() < 0.01, "the string is drawn to {fingers}, the hand is at {right}");
}

/// "Лук повёрнут не той стороной": somebody else's drawn bow bulges away
/// from them, its string on the side of their chest -- nearer the chest
/// than the middle of the stave is.
#[test]
fn another_player_s_drawn_bow_has_its_string_on_the_side_of_their_chest() {
    let bytes = crate::embedded::texture("arms/bow.png").expect("a picture this build ships");
    let image = image::load_from_memory(bytes).expect("a PNG").to_rgba8();
    let parts = crate::engine::item_model::BowParts::from_image(&image).expect("a bow with a string");
    let pose = Pose { draw: 0.5, nocked: true, ..holding(primitive_shared::arms::BLOCK_BOW) };
    let figure = Figure::new(&pose, &rig(&pose), Vec3::ZERO);
    let (frame, _) = drawn_bow_frame(&pose, &figure, &parts);
    let chest = figure.place(TORSO, PARTS[TORSO].at.into());
    let string = frame.transform_point3(parts.string_middle());
    let stave: Vec<Vec3> = parts.stave.quads.iter().flat_map(|q| q.corners.map(|c| frame.transform_point3(Vec3::from(c)))).collect();
    let middle = stave.iter().sum::<Vec3>() / stave.len() as f32;
    assert!(
        (string - chest).length() < (middle - chest).length(),
        "the string at rest, {string}, is further from the chest at {chest} than the stave at {middle}"
    );
}

/// Whether the segment `from`..`to` (in the figure's space) passes through
/// box `part` of the figure, grown by `margin` model units a side.
fn crosses(figure: &Figure, part: usize, from: Vec3, to: Vec3, margin: f32) -> bool {
    let to_box = (figure.root * figure.bones[part]).inverse();
    let (p, q) = (to_box.transform_point3(from), to_box.transform_point3(to));
    let box_ = &PARTS[part];
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for axis in 0..3 {
        let (lo, hi) = (box_.at[axis] - box_.size[axis] * 0.5 - margin, box_.at[axis] + box_.size[axis] * 0.5 + margin);
        let d = q[axis] - p[axis];
        if d.abs() < 1e-6 {
            if p[axis] < lo || p[axis] > hi {
                return false;
            }
            continue;
        }
        let (a, b) = ((lo - p[axis]) / d, (hi - p[axis]) / d);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
        if t0 > t1 {
            return false;
        }
    }
    true
}

/// **An archer seen by somebody else, at every stage of a draw and every
/// look up and down**: both fists exactly where the bow and the string are
/// (the joints solved, within reach and within an elbow's fold), the
/// string from each tip to the drawing fist, the arrow from that fist out
/// past the grip, and none of the bow, the string or the arrow through the
/// head or the chest -- "лук заходит в голову, руки странно натягивают".
#[test]
fn an_archer_s_bow_and_string_stay_in_the_fists_and_out_of_the_head_and_body() {
    use crate::engine::item_model::BOW_BELLY_AXIS;
    let bytes = crate::embedded::texture("arms/bow.png").expect("a picture this build ships");
    let image = image::load_from_memory(bytes).expect("a PNG").to_rgba8();
    let parts = crate::engine::item_model::BowParts::from_image(&image).expect("a bow with a string");
    let belly = Vec3::new(BOW_BELLY_AXIS[0], BOW_BELLY_AXIS[1], 0.0);
    for pitch in [-1.2, -0.8, -0.4, 0.0, 0.4, 0.8, 1.2] {
        for draw in [0.1, 0.25, 0.5, 0.75, 1.0] {
            let pose = Pose { draw, nocked: true, pitch, ..holding(primitive_shared::arms::BLOCK_BOW) };
            let rig = rig(&pose);
            let figure = Figure::new(&pose, &rig, Vec3::ZERO);
            let (frame, pull) = drawn_bow_frame(&pose, &figure, &parts);
            let at = |p: Vec3| frame.transform_point3(p);
            let left = figure.place(FOREARM_LEFT, fist_local(Side::Left));
            let right = figure.place(FOREARM_RIGHT, fist_local(Side::Right));
            let (bow, string) = archer_hands(&pose, &rig);
            let unit = |p: Vec3| figure.root.transform_point3(p);
            let case = format!("looking {pitch} at a draw of {draw}");
            assert!((left - unit(bow)).length() < 0.01, "{case}: the bow fist is {} off the bow", (left - unit(bow)).length());
            assert!((right - unit(string)).length() < 0.01, "{case}: the drawing fist is {} off the string", (right - unit(string)).length());
            for side in 0..2 {
                assert!((0.0..=ELBOW_FOLD + 1e-3).contains(&rig.elbow[side]), "{case}: elbow {side} at {}", rig.elbow[side]);
                let forward = rig.shoulder[side][0];
                let arc = crate::logic::player_pose::SHOULDER_ARC;
                assert!(forward > arc.0 && forward < arc.1, "{case}: shoulder {side} at {forward}");
                assert!(rig.shoulder[side][2].abs() < 1.6, "{case}: shoulder {side} swung {} across", rig.shoulder[side][2]);
            }
            let [upper, lower] = parts.nocks.map(|n| at(Vec3::new(n[0], n[1], 0.0)));
            let fingers = at(parts.nock_point(pull));
            assert!((fingers - right).length() < 0.01, "{case}: the string is drawn to {fingers}, the hand is at {right}");
            assert!(pull >= crate::logic::hand::BOW_PULL * ARCHER_LEAST_DRAW - 0.01, "{case}: the string is back only {pull}");
            let grip = at(parts.string_middle() + belly * parts.belly);
            let point = at(parts.nock_point(pull) + belly * crate::logic::hand::arrow_on_string(&parts));
            let segments = [
                ("the upper string", upper, fingers),
                ("the lower string", lower, fingers),
                ("the upper limb", upper, grip),
                ("the lower limb", lower, grip),
                ("the arrow", fingers, point),
            ];
            for (what, from, to) in segments {
                // A helmet stands half a sixteenth off the head.
                assert!(!crosses(&figure, HEAD, from, to, 0.5), "{case}: {what} goes through the head");
                assert!(!crosses(&figure, TORSO, from, to, 0.0), "{case}: {what} goes through the chest");
            }
        }
    }
}

/// **Food goes to the mouth**, held in the hand, and not over the head; a
/// drink a little higher.
#[test]
fn a_mouthful_is_held_in_the_hand_and_lifted_to_the_mouth() {
    use primitive_shared::types::BLOCK_COOKED_MEAT;
    let model = sprite("food/cooked_meat.png");
    assert_eq!(Grip::of(BLOCK_COOKED_MEAT, true), Grip::Palm);
    let pose = holding(BLOCK_COOKED_MEAT);
    let transform = held_sprite_transform(&pose, &rig(&pose), Vec3::ZERO, Vec3::ZERO, Grip::Palm, &model);
    let (low, high) = model.drawn_box();
    let middle = transform.transform_point3(Vec3::new((low[0] + high[0]) * 0.5, (low[1] + high[1]) * 0.5, 0.0));
    assert!((middle - hand_point(&pose, Vec3::ZERO)).length() < 0.2, "the food is {middle}, away from the hand");
    let mouth = 23.5 * SCALE;
    let eating = hand_point(&Pose { arm: Some(Arm::Eat(0.5)), ..pose }, Vec3::ZERO);
    assert!((eating.y - mouth).abs() < 0.15, "the hand eats at {} where the mouth is at {mouth}", eating.y);
    assert!(eating.x > 0.0 && eating.x < 0.45, "the hand eats {} in front of the face", eating.x);
    let drinking = hand_point(&Pose { arm: Some(Arm::Drink(0.5)), ..pose }, Vec3::ZERO);
    assert!(drinking.y > eating.y - 0.05 && drinking.y < PLAYER_HEIGHT, "a drink is held at {}", drinking.y);
}

/// A block in the hand is a cube where the hand is, and it moves with the
/// arm as it reaches to set it down.
#[test]
fn a_block_in_the_hand_is_a_cube_at_the_hand() {
    use primitive_shared::lighting::LightMap;
    let pose = holding(primitive_shared::types::BLOCK_DIRT);
    let feet = Vec3::new(3.0, 70.0, -8.0);
    let held = |pose: &Pose| {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        let (mut items, mut item_indices) = (Vec::new(), Vec::new());
        append_held(pose, feet.as_dvec3(), Vec3::ZERO, &FaceLayers::empty_for_test(), &LightMap::new(), None, &mut vertices, &mut indices, &mut items, &mut item_indices);
        assert!(items.is_empty(), "a cube went down the sprite pass");
        vertices
    };
    let cube = held(&pose);
    assert_eq!(cube.len(), 24);
    let middle = cube.iter().map(|v| Vec3::from(v.position)).sum::<Vec3>() / 24.0;
    // No further from the fist than a cube is across: it sits over the knuckles.
    assert!((middle - hand_point(&pose, feet)).length() < 0.35, "the cube is away from the hand");
    let reached = held(&Pose { arm: Some(Arm::Place(0.5)), ..pose });
    let moved = reached.iter().map(|v| Vec3::from(v.position)).sum::<Vec3>() / 24.0 - middle;
    assert!(moved.length() > 0.2, "the block stayed put while the arm reached ({moved})");
}

#[test]
fn an_empty_hand_draws_nothing_at_all() {
    use primitive_shared::lighting::LightMap;
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    let (mut items, mut item_indices) = (Vec::new(), Vec::new());
    append_held(&Pose::default(), glam::DVec3::ZERO, Vec3::ZERO, &FaceLayers::empty_for_test(), &LightMap::new(), None, &mut vertices, &mut indices, &mut items, &mut item_indices);
    assert!(vertices.is_empty() && items.is_empty());
}

/// **A torch somebody else holds is the torch, and it burns at the top.** It
/// was the icon with a flat quad of fire a hair proud of each face, which
/// from beside the holder was a line of stick and a line of fire. Now it is
/// the model (`mesh::torch_head`) laid on the icon's own transform: the stick
/// in the fist, the fire above it, and all of it in the terrain's format --
/// none of it down the sprite pass.
#[test]
fn a_torch_somebody_else_holds_is_its_model_with_the_fire_above_the_fist() {
    use primitive_shared::types::BLOCK_TORCH_LIT;
    let pose = holding(BLOCK_TORCH_LIT);
    let model = sprite("tools/torch_lit.png");
    let transform = held_sprite_transform(&pose, &rig(&pose), Vec3::ZERO, Vec3::ZERO, Grip::of(BLOCK_TORCH_LIT, true), &model);
    let layers = FaceLayers::empty_for_test();
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    assert!(append_held_torch(transform, BLOCK_TORCH_LIT, &layers, (15, 0), &mut vertices, &mut indices));
    let first = layers.flame(0);
    let fire: Vec<Vec3> = vertices
        .iter()
        .filter(|v| (first..first + crate::engine::texture::ANIMATED_LAYERS).contains(&v.tex_layer()))
        .map(|v| Vec3::from(v.position))
        .collect();
    assert!(!fire.is_empty(), "the torch is held with no fire on it");
    let fire = fire.iter().sum::<Vec3>() / fire.len() as f32;
    let fist = hand_point(&pose, Vec3::ZERO);
    assert!(fire.y > fist.y + 0.1, "the fire at {fire} is not above the fist at {fist}");
    let nearest = vertices.iter().map(|v| (Vec3::from(v.position) - fist).length()).fold(f32::MAX, f32::min);
    assert!(nearest < 0.2, "the torch is {nearest} from the fist that holds it");
    let (mut none, mut none_indices) = (Vec::new(), Vec::new());
    assert!(!append_held_torch(transform, primitive_shared::types::BLOCK_STICK, &layers, (15, 0), &mut none, &mut none_indices));
}

/// **A seated figure sits**: let down onto the seat, its thighs out in front
/// and its shins hanging -- a knee, at last.
#[test]
fn a_seated_figure_sits_on_the_seat_with_its_shins_hanging() {
    let standing = drawn(&Pose::default());
    let seated = drawn(&Pose { posture: Posture::Sitting, ..Pose::default() });
    assert!(span(&seated, 1).1 < span(&standing, 1).1 - 0.4, "sitting did not lower the figure");
    let thigh = &seated[LEG_RIGHT * 24..LEG_RIGHT * 24 + 24];
    let shin = &seated[SHIN_RIGHT * 24..SHIN_RIGHT * 24 + 24];
    assert!(span(thigh, 1).0 > -0.05, "a seated figure's thighs go through the seat");
    assert!(span(thigh, 0).1 > 0.3, "the thighs do not reach out in front");
    let (low, high) = span(shin, 1);
    assert!(high - low > 0.3, "the shins do not hang down ({low}..{high})");
}

#[test]
fn a_swimming_figure_lies_along_its_stroke_at_the_water_line() {
    let swimming = |phase: f32| drawn(&Pose { posture: Posture::Swimming, phase, speed: 2.0, ..Pose::default() });
    let figure = swimming(0.0);
    let (bottom, top) = span(&figure, 1);
    let (back, front) = span(&figure, 0);
    assert!(front - back > 1.4, "a swimmer is not stretched out along the stroke: {back}..{front}");
    assert!(front > 0.8, "a swimmer is not head first the way it faces: {back}..{front}");
    assert!(bottom > 0.3, "a swimmer lies on the bed under the water: {bottom}");
    assert!(top > 1.2 && top < 1.9, "a swimmer is not at the water line: {top}");
    // Mid-pull, against the glide: the arms are swept back.
    let later = swimming(0.55);
    assert!(figure.iter().zip(&later).any(|(a, b)| (Vec3::from(a.position) - Vec3::from(b.position)).length() > 0.2), "a swimmer's arms do not move");
}

/// **A dolphin's stroke, not a crawl.** Both arms are one stroke and both
/// legs one fluke at every point of it, and a stroke at the top of a swim
/// takes well over a second and a half -- "игрок слишком быстро машет
/// руками" was a crawl on the walking clock.
#[test]
fn a_swimmer_strokes_with_both_arms_together_and_slowly() {
    use crate::logic::player_pose::{rig, swim_strokes_per_second, SWIM_STROKE_TOP_SPEED};
    for step in 0..40 {
        let phase = step as f32 / 40.0;
        let r = rig(&Pose { posture: Posture::Swimming, phase, speed: SWIM_STROKE_TOP_SPEED, ..Pose::default() });
        assert_eq!(r.shoulder[0], r.shoulder[1], "the arms part company at {phase}");
        assert_eq!(r.elbow[0], r.elbow[1], "the elbows part company at {phase}");
        assert_eq!(r.hip[0], r.hip[1], "the legs scissor at {phase}");
        assert_eq!(r.knee[0], r.knee[1], "the knees scissor at {phase}");
    }
    let seconds = 1.0 / swim_strokes_per_second(SWIM_STROKE_TOP_SPEED);
    assert!(seconds > 1.6, "a full swim strokes every {seconds} s");
    assert!(1.0 / swim_strokes_per_second(0.0) > seconds, "treading water strokes faster than swimming");
}

#[test]
fn a_lying_figure_lies_flat_on_the_mattress_as_long_as_it_is_tall() {
    let lying = drawn(&Pose { posture: Posture::Lying, ..Pose::default() });
    let (bottom, top) = span(&lying, 1);
    let (x0, x1) = span(&lying, 0);
    assert!(bottom > -0.05, "a lying figure sinks into the bed ({bottom})");
    assert!(top - bottom < 0.6, "a lying figure stands {} tall", top - bottom);
    assert!(x1 - x0 > PLAYER_HEIGHT * 0.9, "a lying figure is {} long", x1 - x0);
    assert!(x0 < -0.5 && x1 > 0.5, "the body is not laid either side of its middle ({x0}..{x1})");
}

/// **A downed player drags themselves**: face down on the ground, the arms
/// reaching ahead in turn, and still when they are still.
#[test]
fn a_downed_player_crawls_on_the_ground_reaching_ahead() {
    let crawl = |phase: f32| drawn(&Pose { posture: Posture::Crawling, phase, speed: 0.8, ..Pose::default() });
    let figure = crawl(0.0);
    let (bottom, top) = span(&figure, 1);
    assert!(bottom > -0.05 && top < 0.75, "a crawler is not on the ground ({bottom}..{top})");
    assert!(span(&figure, 0).1 > 0.9, "the arms do not reach ahead");
    assert_ne!(crawl(0.0)[ARM_RIGHT * 24].position, crawl(0.4)[ARM_RIGHT * 24].position, "the arms do not pull");
}

#[test]
fn a_rider_s_feet_hang_either_side_of_a_horse_and_not_through_it() {
    use primitive_shared::animals::Species;
    let horse = crate::logic::animal_model::parts(Species::Horse);
    let body = horse.iter().find(|part| part.name == "body").expect("the horse has a body");
    let sixteenth = 1.0 / 16.0;
    let middle = Species::Horse.height() * 0.5;
    let back = middle + (body.at[1] + body.size[1] * 0.5) * sixteenth;
    let belly = middle + (body.at[1] - body.size[1] * 0.5) * sixteenth;
    let flank = (body.size[0] * 0.5 + 0.7) * sixteenth;
    let pose = Pose { posture: Posture::Mounted, ..Pose::default() };
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    append(&pose, Vec3::Y * primitive_shared::horse::RIDER_LIFT, [1.0; 3], &mut vertices, &mut indices);
    let boxed = |index: usize| &vertices[index * 24..index * 24 + 24];
    let (seat, _) = span(boxed(TORSO), 1);
    let saddle = crate::logic::animal_model::saddle_top();
    assert!((seat - saddle).abs() < 0.03, "the rider sits at {seat:.3} on a saddle whose top is {saddle:.3}");
    for (shin, which) in [(SHIN_RIGHT, "right"), (SHIN_LEFT, "left")] {
        let (low, _) = span(boxed(shin), 1);
        assert!(low < back - 0.2, "the {which} foot is at {low:.2}, not hanging down a back at {back:.2}");
        assert!(low > belly * 0.5, "the {which} foot is at {low:.2}, dangling to the horse's knees");
        let (near, far) = span(boxed(shin), 2);
        let clear = if which == "right" { near } else { -far };
        assert!(clear > flank, "the {which} shin comes within {clear:.3} of the middle, inside a barrel {flank:.3} across");
        // **Astride, not on a chair** ("игрок сидит на лошади в L позе"):
        // the foot hangs well under the hip and not out in front of it, the
        // shin near plumb. At a yaw of nought the figure faces +x.
        let (sole_low, _) = span(&boxed(shin)[4..8], 1);
        let (ahead_low, ahead_high) = span(&boxed(shin)[4..8], 0);
        let foot_ahead = (ahead_low + ahead_high) * 0.5;
        assert!(seat - sole_low > 0.45, "the {which} foot is {:.2} under the seat: the leg does not hang", seat - sole_low);
        assert!(foot_ahead.abs() < 0.3, "the {which} foot is {foot_ahead:.2} ahead of the hip: legs out in front, as on a chair");
        let (knee_low, _) = span(boxed(if which == "right" { LEG_RIGHT } else { LEG_LEFT }), 1);
        assert!(seat - knee_low > 0.2, "the {which} knee is level with the seat: the thigh is not going down");
    }
    // The stirrup is hung from the drawn sole: the middle of the shin's
    // underside (its second face).
    let foot = rider_foot() + Vec3::Y * primitive_shared::horse::RIDER_LIFT;
    let underside = &boxed(SHIN_RIGHT)[4..8];
    let sole = underside.iter().map(|v| Vec3::from(v.position)).sum::<Vec3>() / 4.0;
    // At a yaw of nought the figure's right (+x) is the world's +z and its
    // front (-z) the world's +x.
    let in_the_figure = Vec3::new(sole.z, sole.y, -sole.x);
    assert!((in_the_figure - foot).length() < 0.02, "the stirrup is at {foot} and the sole at {in_the_figure}");
}

// ---- the body on the ground ----

fn fallen_corners(stage: Dead) -> Vec<[f32; 3]> {
    let mut quads = Vec::new();
    fallen_quads(stage, Vec3::new(0.5, 0.0, 0.5), 0.0, &mut quads);
    quads.into_iter().flatten().collect()
}

fn extent(points: &[[f32; 3]], axis: usize) -> (f32, f32) {
    points.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p[axis]), hi.max(p[axis])))
}

/// A body lies on the ground, on its side, as long as the player was tall --
/// the body and the bones alike.
#[test]
fn a_body_lies_on_the_ground_as_long_as_the_player_was_tall() {
    for stage in [Dead::Body, Dead::Bones] {
        let corners = fallen_corners(stage);
        let (low, high) = extent(&corners, 1);
        assert!((0.0..=0.03).contains(&low), "{stage:?} rests {low} above the floor of its cell");
        assert!(high < 0.8, "{stage:?} stands {high} blocks tall: it did not lie down");
        let along = (extent(&corners, 0).1 - extent(&corners, 0).0).max(extent(&corners, 2).1 - extent(&corners, 2).0);
        assert!((along - PLAYER_HEIGHT).abs() < 0.4, "{stage:?} is {along} blocks long");
    }
}

/// **A dead body lies on its chest, not held off it** ("тело лицом вниз
/// висит над землёй"): the trunk and the straight leg within a sixteenth of
/// the lowest skin, where the head on the edge of its cube, a hand pushed
/// into the ground and a leg drawn up off it held them three sixteenths up.
#[test]
fn a_dead_body_lies_on_its_chest_and_not_held_off_it() {
    let dead = drawn(&crate::logic::player_pose::lying_dead(Pose::default(), 0.0));
    let low = |part: usize| span(&dead[part * 24..part * 24 + 24], 1).0;
    let floor = span(&dead, 1).0;
    for (part, name) in [(TORSO, "chest"), (LEG_LEFT, "straight thigh"), (SHIN_LEFT, "straight shin"), (HEAD, "cheek")] {
        let over = (low(part) - floor) * 16.0;
        assert!(over < 1.0, "the {name} is {over:.2} sixteenths over the ground the body lies on");
    }
}

/// **A dead figure lies inside the box its body is walked into, and fills
/// it**, whichever of the eight ways it lies and whatever it has on: the box
/// is the server's (`corpse::FIGURE`, `corpse::lie_box`) and the figure is
/// this crate's, and a figure redrawn bigger -- a new garment, a new pose for
/// the fall -- is a red test here and not a head poking out of its body's box.
/// Filled on every side to a thirty-second by the figure in something, so the
/// box cannot have grown either: "коллайдер за спиной" was a box with no
/// figure in half of it.
#[test]
fn a_dead_figure_lies_inside_the_box_its_body_is_walked_into() {
    use primitive_shared::corpse::{lie_box, lie_feet, lie_yaw, Lie};
    let garments: Vec<BlockId> = (0..1024u16)
        .filter(|&id| primitive_shared::types::is_known_block(id) && primitive_shared::equipment::slot_of(id).is_some())
        .collect();
    assert!(!garments.is_empty());
    for lie in Lie::ALL {
        let (min, max) = lie_box(lie);
        let feet = Vec3::from(lie_feet(lie));
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for worn in std::iter::once(None).chain(garments.iter().copied().map(Some)) {
            let mut outfit = Outfit::BARE;
            if let Some(garment) = worn {
                outfit.worn[primitive_shared::equipment::slot_of(garment).expect("a garment").index()] = garment;
            }
            let pose = crate::logic::player_pose::lying_dead(Pose { outfit, ..Pose::default() }, lie_yaw(lie));
            let rig = crate::logic::player_pose::rig(&pose);
            let (mut vertices, mut indices) = (Vec::new(), Vec::new());
            append_rigged(&pose, &rig, feet, [1.0; 3], &mut vertices, &mut indices);
            for v in &vertices {
                let p = Vec3::from(v.position);
                lo = lo.min(p);
                hi = hi.max(p);
                for axis in 0..3 {
                    // A hem may hang into the ground under it (`corpse::HEM`).
                    let below = if axis == 1 { primitive_shared::corpse::HEM } else { 0.0 };
                    assert!(
                        (min[axis] - below - 1e-3..=max[axis] + 1e-3).contains(&p[axis]),
                        "lying {lie:?} in {:?}, the figure reaches {p:?}, out of its box {min:?}..{max:?}",
                        worn.map(primitive_shared::types::block_name)
                    );
                }
            }
        }
        for axis in 0..3 {
            assert!(lo[axis] - min[axis] < 1.0 / 32.0 + 1e-3, "lying {lie:?}, the box stands {} past the figure", lo[axis] - min[axis]);
            assert!(max[axis] - hi[axis] < 1.0 / 32.0 + 1e-3, "lying {lie:?}, the box stands {} past the figure", max[axis] - hi[axis]);
        }
    }
}
/// Where along the figure's length one named box of one stage ends up.
fn along(stage: Dead, name: &str) -> f32 {
    let (limbs, pose) = fallen(stage);
    let index = limbs.iter().position(|limb| limb.part.name == name).unwrap_or_else(|| panic!("{stage:?} has no {name}"));
    let mut quads = Vec::new();
    crate::logic::animal_model::posed_quads(std::slice::from_ref(&limbs[index].part), pose, Vec3::new(0.5, 0.0, 0.5), 0.0, |_| limbs[index].swing, &mut quads);
    let corners: Vec<[f32; 3]> = quads.into_iter().flatten().collect();
    let (lo, hi) = extent(&corners, 2);
    (lo + hi) * 0.5
}

/// The bones lie where the body lay, with the skull at the head's end.
#[test]
fn the_bones_of_a_body_lie_where_the_body_lay() {
    let (head, foot) = (along(Dead::Body, "head"), along(Dead::Body, "shin right"));
    let (skull, shin) = (along(Dead::Bones, "skull"), along(Dead::Bones, "shin"));
    assert!((head - skull).abs() < 0.25, "the skull is {:.2} blocks from where the head was", (head - skull).abs());
    assert!((foot - shin).abs() < 0.25, "the legs moved {:.2} blocks as the body rotted", (foot - shin).abs());
    assert!((head - foot).signum() == (skull - shin).signum(), "the body rotted head over heels");
}

/// No two bones that turn together fight over one plane.
#[test]
fn no_two_bones_of_a_dead_player_fight_over_one_plane() {
    use crate::logic::animal_model::CLEARANCE;
    let bones = bones();
    let bounds = |part: &crate::logic::animal_model::Part, axis: usize| {
        let half = part.size[axis] * 0.5;
        (part.at[axis] - half, part.at[axis] + half)
    };
    for (i, a) in bones.iter().enumerate() {
        for b in bones.iter().skip(i + 1) {
            let overlaps = (0..3).all(|axis| {
                let (alo, ahi) = bounds(&a.part, axis);
                let (blo, bhi) = bounds(&b.part, axis);
                alo < bhi && blo < ahi
            });
            if !overlaps || a.swing != b.swing {
                continue;
            }
            for axis in 0..3 {
                let (alo, ahi) = bounds(&a.part, axis);
                let (blo, bhi) = bounds(&b.part, axis);
                for (one, other, side) in [(alo, blo, "underside"), (ahi, bhi, "top")] {
                    assert!((one - other).abs() >= CLEARANCE, "the {side} of the {} and of the {} are {:.3} apart on axis {axis}", a.part.name, b.part.name, (one - other).abs());
                }
            }
        }
    }
}

/// **The figure is the file** (`assets/models/player.bbmodel`): the built-in
/// copy parses, names its ten boxes in the order the code addresses them,
/// and is the figure drawn -- the head seven a side on the neck, the limbs
/// three across, every band of a limb a share of the limb's picture.
#[test]
fn the_player_file_reads_and_is_the_figure_that_is_drawn() {
    use crate::logic::player_file::{PlayerModel, FILE};
    let file = PlayerModel::parse(crate::embedded::model(FILE).expect("built in")).expect("player.bbmodel reads");
    assert_eq!(file.parts.len(), PART_COUNT);
    for (a, b) in file.parts.iter().zip(PARTS.iter()) {
        assert_eq!((a.name, a.at, a.size, a.bone, a.sheet, a.limb, a.band), (b.name, b.at, b.size, b.bone, b.sheet, b.limb, b.band));
    }
    let head = &file.parts[HEAD];
    assert_eq!((head.at, head.size, head.limb), ([0.0, 24.5, 0.0], [7.0; 3], [7.0; 3]), "the head is not the one asked for");
    assert_eq!(head.at[1] - head.size[1] * 0.5, file.neck[1], "the head does not sit on the neck");
    let torso = &file.parts[TORSO];
    assert_eq!((torso.at, torso.size), ([0.0, 16.5, 0.0], [6.0, 9.0, 4.0]));
    for part in &file.parts {
        let share = part.band.1 - part.band.0;
        assert!((part.size[1] - part.limb[1] * share).abs() < 1e-6, "{} is {} tall and wears {share} of a {} limb", part.name, part.size[1], part.limb[1]);
    }
    // Ten, and the mittens' two over the hands.
    assert_eq!(file.covers.len(), 12);
    assert_eq!((file.pack_min, file.pack_max, file.pack_sheet), ([-3.0, 13.0, 2.0], [3.0, 20.0, 5.0], [32.0, 0.0]));
    assert_eq!((file.fist, file.palm, file.block), (1.5, [0.0, -1.0, -2.0], [0.0, -1.0, -3.8]));
}

/// **The animation finds its bones by name**: the built-in file has a
/// group for every one of them (`player_file::BONES`), and a file that
/// renames one -- or a box, or moves a face off its limb's net -- is refused
/// with a reason, not drawn with a limb that never moves.
#[test]
fn a_player_file_without_a_bone_the_animation_turns_is_refused() {
    use crate::logic::bbmodel::Document;
    use crate::logic::player_file::{PlayerModel, BONES, FILE};
    let text = crate::embedded::model(FILE).expect("built in");
    let doc = Document::parse(text).expect("the file is JSON");
    for bone in BONES {
        assert!(
            doc.elements.iter().flat_map(|e| &e.groups).any(|g| g.name == bone),
            "the file has no group {bone:?}"
        );
    }
    // The quoted name alone, not `"name": "fore left"`: Blockbench saves a
    // project on one line with no space after the colon, and a pattern
    // spelled the way the hand-written file spaced it matched nothing in a
    // re-saved one -- so nothing was renamed, the file read, and the test
    // said a sound file was refused. "fore left" is the group alone; the
    // first "head" is the cube, whose loss is refused just the same.
    assert_eq!(text.matches("\"fore left\"").count(), 1, "the file names \"fore left\" once");
    let renamed = text.replacen("\"fore left\"", "\"forearm\"", 1);
    assert!(PlayerModel::parse(&renamed).unwrap_err().contains("fore left"));
    let lost = text.replacen("\"head\"", "\"heed\"", 1);
    assert!(PlayerModel::parse(&lost).is_err());
    assert!(PlayerModel::parse("{}").is_err());
}

/// **The writer is the reader's inverse**: what `project` makes of the
/// figure reads back as the same figure, to the bit -- the converter that
/// wrote `player.bbmodel` out of the TOML it replaced, kept honest.
#[test]
fn the_player_file_written_out_reads_back_as_the_same_figure() {
    use crate::logic::player_file::{PlayerModel, FILE};
    let file = PlayerModel::parse(crate::embedded::model(FILE).expect("built in")).expect("reads");
    let again = PlayerModel::parse(&file.project().pretty()).expect("what was written reads");
    assert_eq!(format!("{again:?}"), format!("{file:?}"));
}

// ---- what stands off the body ----

/// Every wearable thing, by slot: whatever `equipment::slot_of` answers
/// for, so a garment added tomorrow is in these tests without a line here.
fn every_wearable() -> Vec<BlockId> {
    (0..1024u16).map(|kind| kind as BlockId).filter(|&block| primitive_shared::equipment::slot_of(block).is_some()).collect()
}

/// Every two wearables that go in two different slots, worn together --
/// and each alone: every pair of pieces that can ever meet on one body.
fn every_pair() -> Vec<Outfit> {
    let all = every_wearable();
    let slot = |block| primitive_shared::equipment::slot_of(block).expect("wearable");
    let mut outfits = Vec::new();
    for (i, &a) in all.iter().enumerate() {
        let mut one = Outfit::BARE;
        one.worn[slot(a).index()] = a;
        outfits.push(one);
        for &b in &all[i + 1..] {
            if slot(a) != slot(b) {
                let mut two = one;
                two.worn[slot(b).index()] = b;
                outfits.push(two);
            }
        }
    }
    outfits
}

/// What a body does that moves one part against another: walking and
/// running through a stride, crouched at a blow, every arm's work, the bow
/// and the shield, on a seat, astride, swimming, asleep, crawling, fallen,
/// in the air, and the head turned as far round and as far up and down as
/// a neck goes.
fn every_posture(outfit: Outfit) -> Vec<Pose> {
    let base = Pose { outfit, ..Pose::default() };
    let mut poses = vec![base];
    for phase in [0.0, 0.25, 0.5, 0.75] {
        poses.push(Pose { speed: WALKING, phase, ..base });
        poses.push(Pose { speed: WALKING * 1.5, phase, ..base });
        poses.push(Pose { posture: Posture::Swimming, phase, ..base });
        poses.push(Pose { posture: Posture::Crawling, phase, speed: 0.6, ..base });
    }
    for arm in [
        Arm::Swing(0.5),
        Arm::Thrust(0.5),
        Arm::Place(0.5),
        Arm::Eat(0.5),
        Arm::Drink(0.5),
        Arm::Chop { phase: 0.3, raised: 1.0 },
        Arm::Chop { phase: 0.8, raised: 1.0 },
        Arm::Wind(0.5),
        Arm::Cast(0.5),
        Arm::Loose(0.5),
        Arm::Mow(0.5),
    ] {
        poses.push(Pose { arm: Some(arm), ..base });
        poses.push(Pose { arm: Some(arm), crouch: 1.0, ..base });
    }
    poses.push(Pose { draw: 1.0, nocked: true, ..base });
    poses.push(Pose { guard: 1.0, ..base });
    poses.push(Pose { air: 1.0, rise: 1.0, ..base });
    for posture in [Posture::Sitting, Posture::Mounted, Posture::Lying, Posture::Fallen] {
        poses.push(Pose { posture, ..base });
    }
    let neck = crate::logic::player_pose::NECK;
    for head_yaw in [-neck, 0.0, neck] {
        for pitch in [-1.5, 0.0, 1.5] {
            poses.push(Pose { head_yaw, pitch, ..base });
        }
    }
    poses
}

/// A box of the figure, posed, its eight corners in sixteenths: bit 0 of
/// the index is x, bit 1 y and bit 2 z, low or high.
fn posed(figure: &Figure, part: usize, min: [f32; 3], max: [f32; 3]) -> [Vec3; 8] {
    std::array::from_fn(|corner| {
        let pick = |axis: usize| if corner & (1 << axis) == 0 { min[axis] } else { max[axis] };
        figure.place(part, Vec3::new(pick(0), pick(1), pick(2))) / SCALE
    })
}

fn part_box(part: usize) -> ([f32; 3], [f32; 3]) {
    let p = &PARTS[part];
    ([0, 1, 2].map(|a| p.at[a] - p.size[a] * 0.5), [0, 1, 2].map(|a| p.at[a] + p.size[a] * 0.5))
}

/// How far a piece stands off the part it rides, at its furthest, in
/// sixteenths.
fn proud(t: &Trim) -> f32 {
    let (min, max) = part_box(t.part);
    (0..3).map(|a| (min[a] - t.min[a]).max(t.max[a] - max[a])).fold(0.0, f32::max)
}

/// **How deep two turned boxes are in one another**, in sixteenths: the
/// least overlap of their shadows on any axis that could part them -- each
/// box's three edges and the nine crossings of one's with the other's. Nought
/// for two that do not meet.
fn depth(a: &[Vec3; 8], b: &[Vec3; 8]) -> f32 {
    let edges = |c: &[Vec3; 8]| [c[1] - c[0], c[2] - c[0], c[4] - c[0]].map(|e| e.normalize_or_zero());
    let (ea, eb) = (edges(a), edges(b));
    let mut axes: Vec<Vec3> = ea.iter().chain(eb.iter()).copied().collect();
    for x in ea {
        for y in eb {
            let cross = x.cross(y);
            if cross.length() > 1e-3 {
                axes.push(cross.normalize());
            }
        }
    }
    let shadow = |c: &[Vec3; 8], axis: Vec3| c.iter().map(|p| p.dot(axis)).fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
    axes.iter()
        .map(|&axis| {
            let ((a_lo, a_hi), (b_lo, b_hi)) = (shadow(a, axis), shadow(b, axis));
            a_hi.min(b_hi) - a_lo.max(b_lo)
        })
        .fold(f32::MAX, f32::min)
        .max(0.0)
}

/// **Everything worn stays out of the body, in every posture.**
///
/// A piece that stands off a part -- a pauldron, a hood, a knee plate, a
/// cape -- turns with that part, and the part next to it turns its own way,
/// so a piece fine at rest can go into the head the moment the head turns.
/// The body's own parts already meet at their joints, by design and by
/// the turn of a joint, so the rule is relative: **no piece goes deeper
/// into any other part, or any other part's piece, than the part it is worn
/// on already goes** -- and where the bare body is clear of a part, the
/// piece is clear of it too. Only where the body already meets itself is a
/// piece let in further, by no more than it stands off its part: a helmet
/// half a sixteenth wider than the head meets the shoulders half a
/// sixteenth more than the head does when the head is thrown right back,
/// which is what standing off a body is.
///
/// What it has caught: a pauldron over the whole shoulder, its inner edge at
/// the head's side, two thirds of a sixteenth into the head on a thrust
/// (`PAULDRONS`); a hood down to the jaw, a quarter into a swimmer's
/// forearm at every stroke (`HOOD`, a box then); a belt at the hips inside a seated
/// player's calves, and a rucksack's straps over the shoulder inside the
/// chin of somebody asleep.
#[test]
fn a_garment_stands_off_the_body_in_every_posture() {
    const SLACK: f32 = 0.1;
    // The worst of each piece against each part, so a failure is a short
    // list of what to move and not a thousand postures of one fault.
    let mut found: std::collections::BTreeMap<String, (f32, String)> = std::collections::BTreeMap::new();
    let mut note = |key: String, excess: f32, what: String| {
        let worst = found.entry(key).or_insert((f32::MIN, String::new()));
        if excess > worst.0 {
            *worst = (excess, what);
        }
    };
    for outfit in every_pair() {
        let trims = worn_trims(&outfit);
        if trims.is_empty() {
            continue;
        }
        for pose in every_posture(outfit) {
            let figure = Figure::new(&pose, &rig(&pose), Vec3::ZERO);
            let bodies: Vec<[Vec3; 8]> = (0..PART_COUNT)
                .map(|part| {
                    let (min, max) = part_box(part);
                    posed(&figure, part, min, max)
                })
                .collect();
            let pieces: Vec<[Vec3; 8]> = trims.iter().map(|(t, _)| posed(&figure, t.part, t.min, t.max)).collect();
            let posture = format!(
                "{:?}, arm {:?}, crouch {}, head {}/{}, phase {} at {}",
                pose.posture, pose.arm, pose.crouch, pose.head_yaw, pose.pitch, pose.phase, pose.speed
            );
            let name = |block: BlockId| primitive_shared::types::block_name(block);
            for (i, (t, block)) in trims.iter().enumerate() {
                for (part, body) in bodies.iter().enumerate().filter(|&(part, _)| part != t.part) {
                    let (worn, bare) = (depth(&pieces[i], body), depth(&bodies[t.part], body));
                    if worn > bare + if bare > SLACK { proud(t) } else { 0.0 } + SLACK {
                        let key = format!("{} on the {} into the {}", name(*block), PARTS[t.part].name, PARTS[part].name);
                        note(key, worn - bare, format!("{worn:.2}/16 against {bare:.2}: {posture}"));
                    }
                }
                for (j, (u, other)) in trims.iter().enumerate().filter(|&(_, (u, _))| u.part != t.part) {
                    let (worn, bare) = (depth(&pieces[i], &pieces[j]), depth(&bodies[t.part], &bodies[u.part]));
                    if worn > bare + if bare > SLACK { proud(t) + proud(u) } else { 0.0 } + SLACK {
                        let key = format!("{} on the {} into {} on the {}", name(*block), PARTS[t.part].name, name(*other), PARTS[u.part].name);
                        note(key, worn - bare, format!("{worn:.2}/16 against {bare:.2}: {posture}"));
                    }
                }
            }
        }
    }
    let shown: Vec<String> = found.iter().map(|(key, (_, what))| format!("{key}: {what}")).collect();
    assert!(found.is_empty(), "{} pieces go into the body:
{}", found.len(), shown.join("
"));
}

/// **A blow on anything worn is a blow on the part it is worn on.** The hit
/// test is the collider's (`hit::person_part_at`), and no garment is
/// anything to it -- so a piece that stood where the collider says another
/// part is would be struck as that part: a strap counted as an arm, a
/// helmet's nasal as the chest. Turned, so the sides are the figure's and
/// not the world's.
#[test]
fn a_blow_on_a_garment_lands_on_the_part_it_covers() {
    let feet = Vec3::new(3.0, 70.0, -8.0);
    for block in every_wearable() {
        let mut outfit = Outfit::BARE;
        outfit.worn[primitive_shared::equipment::slot_of(block).expect("wearable").index()] = block;
        let pose = Pose { outfit, yaw: 0.7, ..Pose::default() };
        let figure = Figure::new(&pose, &rig(&pose), feet);
        let struck = |part: usize, unit: Vec3| {
            let at = figure.place(part, unit).as_dvec3();
            primitive_shared::hit::person_part_at((at.x, at.y, at.z), (f64::from(feet.x), f64::from(feet.y), f64::from(feet.z)), pose.yaw)
        };
        for (t, _) in worn_trims(&outfit) {
            let centre = Vec3::from([0, 1, 2].map(|a| (t.min[a] + t.max[a]) * 0.5));
            let (min, max) = part_box(t.part);
            let under = centre.clamp(Vec3::from(min), Vec3::from(max));
            assert_eq!(
                struck(t.part, centre),
                struck(t.part, under),
                "{} on the {} is struck as another part than the body under it",
                primitive_shared::types::block_name(block),
                PARTS[t.part].name
            );
        }
    }
}

/// "Добавь руки и положи в них предмет", then "руки смятые": the eye's arm
/// is one straight box turned about its shoulder to point at where its fist
/// is put -- whatever the look, its fist on that line a straight arm's
/// reach off the shoulder, and the forearm unbent on the upper arm, so what
/// is held in it (`append_held_on`) is at the end of the one box.
#[test]
fn a_first_person_arm_points_straight_at_where_its_fist_is_put() {
    let pose = Pose { posture: Posture::Standing, ..Pose::default() };
    let rig = rig(&pose);
    let eye = Vec3::new(0.0, 1.62, 0.0);
    for pitch in [0.0f32, -0.35, -0.8, -1.2, -1.5] {
        for (ahead, across, down) in [(0.2f32, 0.2f32, 0.4f32), (0.15, 0.2, 0.6), (0.2, 0.1, 0.3)] {
            let target = eye + Vec3::new(ahead, -down, across);
            let figure = first_person_arm_figure(&pose, &rig, Vec3::ZERO, [Some(target), None]);
            let shoulder = figure.place(ARM_RIGHT, shoulder(Side::Right));
            let fist = figure.place(FOREARM_RIGHT, fist_local(Side::Right));
            let (to_fist, to_target) = ((fist - shoulder).normalize(), (target - shoulder).normalize());
            assert!(to_fist.dot(to_target) > 0.9999, "looking {pitch} down, the arm points at {to_fist}, its fist was put along {to_target}");
            assert!(((fist - shoulder).length() - arm_reach(Side::Right)).abs() < 1e-4, "the fist is not a straight arm's reach off the shoulder");
            let probe = Vec3::new(4.5, 14.0, -2.0);
            assert!(
                (figure.place(ARM_RIGHT, probe) - figure.place(FOREARM_RIGHT, probe)).length() < 1e-5,
                "looking {pitch} down, the forearm is bent on the upper arm"
            );
        }
    }
}

/// **No arm rises past the eye, and the elbow is under the shoulder's
/// line.** An arm straight from the shoulder -- a third of a block under
/// the eye -- to a fist low in the frame ran past the eye as a slab of
/// sleeve through the middle of a level look.
#[test]
fn the_first_person_arms_stay_under_the_eye_at_every_look() {
    let pose = Pose { posture: Posture::Standing, ..Pose::default() };
    let rig = rig(&pose);
    let eye = Vec3::new(0.0, 1.62, 0.0);
    for pitch in [0.3f32, 0.0, -0.35, -0.8, -1.2, -1.5] {
        let fists = [Some(eye + Vec3::new(0.4, -0.4, 0.2)), Some(eye + Vec3::new(0.4, -0.4, -0.2))];
        let figure = first_person_arm_figure(&pose, &rig, Vec3::ZERO, fists);
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        append_straight_arms(&figure, &pose, [true; 2], &mut vertices, &mut indices);
        assert!(!vertices.is_empty(), "no arms were drawn");
        for v in &vertices {
            let at = Vec3::from_array(v.position) - eye;
            assert!(at.y < -0.05, "looking {pitch} down, an arm reaches {} from the eye's height, at {at}", at.y);
        }
    }
}

/// **A head turned toward a look faces that look**, standing and astride.
/// The neck was handed the yaw's sign where the figure turns by its
/// opposite, so every head that glanced aside glanced the other way: a
/// rider looking at somebody beside the horse showed them the back of
/// their head, and one drawing a bow off one side faced the other.
#[test]
fn a_head_turned_to_a_look_faces_that_look_and_not_the_other_way_round() {
    use crate::logic::player_pose::{rig, Pose};
    use primitive_shared::protocol::Posture;
    for (posture, head_yaw) in [(Posture::Standing, 0.6f32), (Posture::Standing, -0.6), (Posture::Mounted, 1.9), (Posture::Mounted, -1.9)] {
        let pose = Pose { posture, yaw: 0.3, head_yaw, ..Pose::default() };
        let figure = Figure::new(&pose, &rig(&pose), Vec3::ZERO);
        let face = figure.orientation(HEAD) * Vec3::NEG_Z;
        let faces = face.z.atan2(face.x);
        let wanted = 0.3 + head_yaw;
        let off = crate::logic::player_pose::shortest_turn(wanted, faces);
        assert!(off.abs() < 0.05, "{posture:?}, a head turned {head_yaw:.2} faces {:.2} off the look", off);
    }
}

/// **A flint in a figure's fist is in the fingers at the end of the hand**,
/// not on the arm: its middle in the hand's box (the last
/// `own_body::HAND_LENGTH` of the forearm), nothing of it up the arm past
/// the wrist, and some of it out of the fist where it can be seen. The same
/// for every thing in the palm, at rest and mid-stride.
///
/// "Выглядит как будто камень в кисти": the drawing's foot was stood on the
/// fist's middle and lifted half the forearm's depth towards the eye, and a
/// forearm carried forward points down -- the pebble lay level from the
/// middle of the hand back over the wrist, three sixteenths of it up the
/// arm and its middle three quarters of a sixteenth off the knuckles
/// (`palm_in_fist`). The pebble that was reported is stones of its own now
/// (`mesh::pebble_block`), held as a model is; the palm's things are asked.
#[test]
fn a_flint_in_a_figure_s_fist_is_in_the_fingers_past_the_wrist_and_not_on_the_forearm() {
    use primitive_shared::types::{BLOCK_COOKED_MEAT, BLOCK_FLINT};
    let arm = &PARTS[FOREARM_RIGHT];
    let low = Vec3::from(arm.at) - Vec3::from(arm.size) * 0.5;
    let high = Vec3::from(arm.at) + Vec3::from(arm.size) * 0.5;
    let wrist = low.y + crate::logic::own_body::HAND_LENGTH / SCALE;
    // Half a sixteenth of slack round the hand: the fingers are the box.
    let slack = 0.5;
    for (block, path) in [(BLOCK_FLINT, "tools/flint.png"), (BLOCK_COOKED_MEAT, "food/cooked_meat.png")] {
        let model = sprite(path);
        assert_eq!(Grip::of(block, true), Grip::Palm, "{path} is not held in the palm");
        for pose in [holding(block), Pose { speed: WALKING, ..holding(block) }] {
            let figure = Figure::new(&pose, &rig(&pose), Vec3::new(3.0, 70.0, -8.0));
            let transform = held_sprite_transform_on(&figure, &pose, Grip::Palm, &model);
            let (mut items, mut item_indices) = (Vec::new(), Vec::new());
            model.append_transformed(&mut items, &mut item_indices, transform, 0, 15, 0);
            // Into the forearm's own units: y up the arm from its end, the
            // hand below `wrist`.
            let to_arm = (figure.root * figure.bones[FOREARM_RIGHT]).inverse();
            let points: Vec<Vec3> = items.iter().map(|v| to_arm.transform_point3(Vec3::from(v.position))).collect();
            let middle = points.iter().sum::<Vec3>() / points.len() as f32;
            let case = format!("{path} at a speed of {}", pose.speed);
            let in_hand = |p: Vec3, slack: f32| {
                (0..3).all(|axis| p[axis] >= low[axis] - slack && p[axis] <= high[axis] + slack) && p.y <= wrist + slack
            };
            assert!(middle.y < wrist, "{case}: its middle is {:.2} sixteenths up the arm, past the wrist at {wrist}", middle.y - low.y);
            assert!(in_hand(middle, slack), "{case}: its middle {middle} is not in the fist ({low} to {high}, the wrist at {wrist})");
            let furthest = points.iter().map(|p| p.y).fold(f32::MIN, f32::max);
            assert!(furthest <= wrist, "{case}: it reaches {:.2} sixteenths up the forearm past the wrist", furthest - wrist);
            assert!(points.iter().any(|&p| !in_hand(p, 0.0)), "{case}: all of it is inside the fist, and nothing shows");
        }
    }
}

/// **The elbow is one bent limb at every fold**: from straight to a hundred
/// and fifty degrees, both arms, bare, in everything that can be worn and in
/// every shirt and coat under every pack and cloak --
///
/// * **each half stays a box**: as deep, across its middle and across its
///   far end, as seven tenths of the arm, so neither is ever the blade the
///   turning mitre cut it to ("лезвия", 36 degrees of box at 108);
/// * **no tooth**: no corner of the forearm behind the upper arm's back
///   anywhere along the upper arm, and none of the upper arm behind the
///   forearm's back along the forearm;
/// * **no notch**: to the fold the mitre turns to, no corner of either
///   half inside the other -- the sleeve's corner standing into the bare
///   forearm is what the owner saw at the top of a dig;
/// * **no daylight**: every corner of a half's end from the pivot forward
///   inside the other half or on it.
///
/// The fault (`Figure::place_corner`): the forearm turned as a rigid box
/// about the back of the elbow -- at a dig's 54 degrees the sleeve's corner
/// stood two sixteenths and more into the forearm, and past a right angle
/// the forearm's corner came out through the back of the sleeve.
#[test]
fn the_elbow_is_one_bent_limb_at_every_fold() {
    use primitive_shared::equipment::slot_of;
    // What a corner may be off, in sixteenths: arithmetic.
    const NEAR: f32 = 0.01;
    // How deep a half must stay, as a share of the arm's depth.
    const THICK: f32 = 0.7;
    let worn = |slot: Slot| (0..1024u16).map(|kind| kind as BlockId).filter(move |&block| slot_of(block) == Some(slot));
    let mut outfits = vec![Outfit::BARE];
    // Everything worn, alone: anything that cut an arm into bands is here.
    for slot in primitive_shared::equipment::ALL_SLOTS {
        // **Not the mittens**: their band is the hand, at the far end of
        // the forearm, and cuts it into two there -- this test's arithmetic
        // reads each half of the arm as one box, and the mitre it is about
        // slides only the band at the elbow (`Figure::place_corner`). What
        // is asked of the mitten instead is that its band stays clear of
        // the elbow's half of the forearm, so the box the mitre slides is
        // the bare arm's.
        if slot == Slot::Hands {
            for &(part, s, _, high) in covers() {
                if s == Slot::Hands {
                    assert!(matches!(part, FOREARM_RIGHT | FOREARM_LEFT), "a mitten is over {}", PARTS[part].name);
                    assert!(high <= PARTS[part].at[1], "a mitten reaches up to {high}, past the middle of the forearm");
                }
            }
            continue;
        }
        for block in worn(slot) {
            let mut outfit = Outfit::BARE;
            outfit.worn[slot.index()] = block;
            outfits.push(outfit);
        }
    }
    // ...and every shirt and coat under every pack and cloak.
    for chest in worn(Slot::Chest) {
        for back in std::iter::once(BLOCK_AIR).chain(worn(Slot::Back)) {
            let mut outfit = Outfit::BARE;
            outfit.worn[Slot::Chest.index()] = chest;
            outfit.worn[Slot::Back.index()] = back;
            outfits.push(outfit);
        }
    }
    assert!(outfits.len() > 8, "only {} outfits: the sleeves were not found", outfits.len());
    // **In the plane the elbow folds in.** Both halves turn about the one
    // axis across the arm, so whether a corner of one is inside the other is
    // a question about the other's side -- face 2, +X -- in its own frame,
    // (along the limb, front to back): a polygon of four corners, which a
    // mitred half need not keep convex. Asked in the box itself, the
    // forearm's being a fiftieth narrower (`JOINT_INSET`) put every corner
    // of the upper arm just outside it, and the notch the owner saw passed.
    let side_of = |corners: &[Vec3]| -> [glam::Vec2; 4] { std::array::from_fn(|k| glam::Vec2::new(corners[8 + k].y, corners[8 + k].z)) };
    let flat = |p: Vec3| glam::Vec2::new(p.y, p.z);
    let to_edge = |q: glam::Vec2, a: glam::Vec2, b: glam::Vec2| q.distance(a + (b - a) * ((q - a).dot(b - a) / (b - a).length_squared().max(1e-12)).clamp(0.0, 1.0));
    // How far a point is from a side's outline.
    let off_side = |side: &[glam::Vec2; 4], q: glam::Vec2| (0..4).map(|k| to_edge(q, side[k], side[(k + 1) % 4])).fold(f32::MAX, f32::min);
    // Whether a point is inside a side: how many of its edges a line from
    // the point crosses.
    let within = |side: &[glam::Vec2; 4], q: glam::Vec2| -> bool {
        (0..4)
            .filter(|&k| {
                let (a, b) = (side[k], side[(k + 1) % 4]);
                (a.y > q.y) != (b.y > q.y) && q.x < a.x + (q.y - a.y) * (b.x - a.x) / (b.y - a.y)
            })
            .count()
            % 2
            == 1
    };
    // How deep a box is across a level `y` of its own frame: where the edges
    // of its side (face 2, +X) cross that level.
    let deep_at = |side: &[Vec3], y: f32| -> f32 {
        let crossings: Vec<f32> = (0..4)
            .filter_map(|k| {
                let (a, b) = (side[k], side[(k + 1) % 4]);
                ((a.y - y) * (b.y - y) <= 0.0 && (a.y - b.y).abs() > 1e-6).then(|| a.z + (b.z - a.z) * (y - a.y) / (b.y - a.y))
            })
            .collect();
        crossings.iter().copied().fold(f32::MIN, f32::max) - crossings.iter().copied().fold(f32::MAX, f32::min)
    };
    let mut wrong = Vec::new();
    for outfit in &outfits {
        let pose = Pose { outfit: *outfit, ..Pose::default() };
        // Which boxes of the drawn figure each part is: a box a band.
        let mut next = 0;
        let at: Vec<std::ops::Range<usize>> = (0..PARTS.len())
            .map(|part| {
                let start = next;
                next += bands(part, &pose.outfit).len();
                start..next
            })
            .collect();
        for degrees in (0..=150).step_by(5) {
            let fold = (degrees as f32).to_radians();
            let mut rig = rig(&pose);
            rig.elbow = [fold; 2];
            let (mut vertices, mut indices) = (Vec::new(), Vec::new());
            append_rigged(&pose, &rig, Vec3::ZERO, [1.0; 3], &mut vertices, &mut indices);
            let figure = Figure::new(&pose, &rig, Vec3::ZERO);
            for (upper, fore, side) in [(ARM_RIGHT, FOREARM_RIGHT, Side::Right), (ARM_LEFT, FOREARM_LEFT, Side::Left)] {
                assert!(
                    at[upper].len() == 1 && at[fore].len() == 1,
                    "{outfit:?} cuts an arm into bands: the mitre slides only the band at the elbow (`Figure::place_corner`)"
                );
                let name = |by: f32, what: String| (by, format!("{} folded {degrees} degrees in {outfit:?}: {what}", PARTS[fore].name));
                // Each half's corners as drawn, and in each half's own frame.
                let drawn = |part: usize| -> Vec<Vec3> { vertices[at[part].start * 24..at[part].start * 24 + 24].iter().map(|v| Vec3::from(v.position)).collect() };
                let frame = |part: usize| (figure.root * figure.bones[part]).inverse();
                let own = |part: usize, of: usize| -> Vec<Vec3> { drawn(of).into_iter().map(|p| frame(part).transform_point3(p)).collect() };
                let joint = elbow(side);
                for (part, toward) in [(upper, 1.0f32), (fore, -1.0)] {
                    let p = &PARTS[part];
                    let corners = own(part, part);
                    let far = joint.y + toward * p.size[1];
                    for (where_, y) in [("middle", joint.y + toward * p.size[1] * 0.5), ("far end", far - toward * 1e-3)] {
                        let deep = deep_at(&corners[8..12], y) / p.size[2];
                        if deep < THICK {
                            // In sixteenths, as everything else here is.
                            let by = (THICK - deep) * p.size[2];
                            wrong.push(name(by, format!("the {} is {:.0}% of its depth across its {where_}", p.name, deep * 100.0)));
                        }
                    }
                }
                // No tooth: nothing of one half behind the other's back
                // (+Z in a part's own frame) anywhere along the other.
                for (part, of, low, high) in [(upper, fore, joint.y, joint.y + PARTS[upper].size[1]), (fore, upper, joint.y - PARTS[fore].size[1], joint.y)] {
                    let back = PARTS[part].at[2] + PARTS[part].size[2] * 0.5;
                    for p in own(part, of) {
                        let behind = p.z - back;
                        if p.y > low + NEAR && p.y < high - NEAR && behind > NEAR {
                            wrong.push(name(behind, format!("a corner of the {} {behind:.2} sixteenths out through the back of the {}", PARTS[of].name, PARTS[part].name)));
                        }
                    }
                }
                // No notch, to the fold the mitre turns to.
                if fold <= ELBOW_MITRE_FOLD + 1e-4 {
                    for (part, of) in [(upper, fore), (fore, upper)] {
                        let outline = side_of(&own(part, part));
                        for q in own(part, of).into_iter().map(flat) {
                            let depth = off_side(&outline, q);
                            if depth > NEAR && within(&outline, q) {
                                wrong.push(name(depth, format!("a corner of the {} {depth:.2} sixteenths inside the other half", PARTS[of].name)));
                            }
                        }
                    }
                }
                // No daylight: the end of each half from the pivot forward
                // -- the forearm's top face (the first of a box's six, +Y),
                // the upper arm's bottom (the second) -- inside the other
                // half or on it. Behind a pivot come forward into the arm
                // (folds past 120 degrees) the two ends meet at it in a
                // crease open to the outside of the elbow.
                let pivot = elbow_pivot(side, fold);
                for (part, of, range) in [(upper, fore, 0..4), (fore, upper, 4..8)] {
                    let (outline, mine, there) = (side_of(&own(part, part)), own(of, of), own(part, of));
                    for k in range {
                        if pivot.z - mine[k].z < -NEAR {
                            continue;
                        }
                        let q = flat(there[k]);
                        let off = off_side(&outline, q);
                        if off > NEAR && !within(&outline, q) {
                            wrong.push(name(off, format!("a corner of the {}'s end {off:.2} sixteenths off the other half", PARTS[of].name)));
                        }
                    }
                }
            }
        }
    }
    // The worst of each kind first: what a player would see.
    wrong.sort_by(|a, b| b.0.total_cmp(&a.0));
    let kinds = ["of its depth", "out through the back", "inside the other half", "off the other half"];
    let worst: Vec<&str> = kinds.iter().flat_map(|kind| wrong.iter().filter(move |(_, what)| what.contains(kind)).take(3).map(|(_, what)| what.as_str())).collect();
    assert!(wrong.is_empty(), "{} things wrong at the elbow, the worst of each kind:\n{}", wrong.len(), worst.join("\n"));
}

/// **A plant dug up whole is held by its clod and does not point at the
/// holder's eye.** "Растения, выкопанные с корнем, при взгляде вниз лежат в
/// локте": the figure's fist held one upright, the way it holds a cube, and
/// the fist is under the eye at the hip -- so the plant pointed at the eye,
/// and from the eye it lay down the frame over the forearm
/// (`block_at_rest`). For every kind that comes up with its root, the clod's
/// middle (the model's first box, `mesh::rooted_plant_model`) is at the fist
/// and the plant's planes (its last eight corners) stand off it across the
/// line to the eye, its face to the eye as a thing in the palm is -- never
/// more than a third of the way along that line towards the eye.
#[test]
fn a_plant_dug_up_whole_is_held_by_its_clod_and_does_not_point_at_the_holder_s_eye() {
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types as t;
    let eye = Vec3::Y * primitive_shared::geometry::EYE_HEIGHT;
    for plant in [t::BLOCK_TALL_GRASS, t::BLOCK_POPPY, t::BLOCK_FERN, t::BLOCK_STRAWBERRY, t::BLOCK_BERRY_BUSH] {
        let rooted = primitive_shared::garden::rooted(plant).expect("a plant that comes up with its root");
        let pose = holding(rooted);
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        let (mut items, mut item_indices) = (Vec::new(), Vec::new());
        append_held(&pose, glam::DVec3::ZERO, Vec3::ZERO, &FaceLayers::empty_for_test(), &LightMap::new(), None, &mut vertices, &mut indices, &mut items, &mut item_indices);
        assert!(items.is_empty() && vertices.len() > 32, "plant {plant} is not held as its model");
        let mean = |corners: &[crate::engine::mesh::Vertex]| corners.iter().map(|v| Vec3::from(v.position)).sum::<Vec3>() / corners.len() as f32;
        let clod = mean(&vertices[..24]);
        let leaves = mean(&vertices[vertices.len() - 8..]);
        let fist = hand_point(&pose, Vec3::ZERO);
        assert!((clod - fist).length() < 0.2, "plant {plant}: the clod at {clod} is {} from the fist at {fist}", (clod - fist).length());
        let (out, to_eye) = ((leaves - clod).normalize(), (eye - clod).normalize());
        assert!(
            out.dot(to_eye) < 0.33,
            "plant {plant}: the leaves stand off the clod along {out}, and the eye is along {to_eye} -- \
             a plant pointing at the eye lies down the frame over the arm"
        );
    }
}

/// Whether `p` (in the space `figure` was posed in) is inside `part`'s box,
/// shrunk by `inset` blocks a side: a haft through the fist touches the
/// hand, and only what goes *into* the head or the chest is a clip.
fn inside_part(figure: &Figure, part: usize, p: Vec3, inset: f32) -> bool {
    let local = (figure.root * figure.bones[part]).inverse().transform_point3(p);
    let at = Vec3::from(PARTS[part].at);
    let half = Vec3::from(PARTS[part].size) * 0.5 - Vec3::splat(inset / SCALE);
    (local - at).abs().cmplt(half).all()
}

/// **"Ничто не должно проходить сквозь своё же тело или голову"**: a spear
/// two blocks long in somebody's fist -- carried standing and walking, at a
/// thrust, wound back to be thrown and through the throw, looking up, level
/// and down -- has no corner inside its holder's head or chest. A spear a
/// block long could lean in front of the face; at two (`SPEAR_CARRIED`'s
/// note) the head crossed it.
#[test]
fn a_held_spear_never_goes_through_its_holder_s_head_or_chest() {
    use crate::logic::player_pose::Arm;
    let model = crate::logic::models::item("flint_spear").and_then(|item| item.build(|_| Some(0), |_| true).ok()).expect("a spear model");
    let arms = [
        None,
        Some(Arm::Thrust(0.1)),
        Some(Arm::Thrust(0.35)),
        Some(Arm::Thrust(0.6)),
        Some(Arm::Poise(0.5)),
        Some(Arm::Poise(1.0)),
        Some(Arm::Hurl(0.1)),
        Some(Arm::Hurl(0.22)),
    ];
    let mut wrong = Vec::new();
    for arm in arms {
        for pitch in [-0.9f32, 0.0, 0.7] {
            for (speed, phase) in [(0.0f32, 0.0f32), (4.3, 0.25), (4.3, 0.75)] {
                let mut pose = holding(primitive_shared::types::BLOCK_FLINT_SPEAR);
                pose.arm = arm;
                pose.pitch = pitch;
                pose.speed = speed;
                pose.phase = phase;
                let rig = rig(&pose);
                let figure = Figure::new(&pose, &rig, Vec3::ZERO);
                let transform = held_sprite_transform(&pose, &rig, Vec3::ZERO, Vec3::ZERO, Grip::Spear, &model);
                for quad in &model.quads {
                    for c in quad.corners {
                        let p = transform.transform_point3(Vec3::from(c));
                        for (part, what) in [(HEAD, "head"), (TORSO, "chest")] {
                            if inside_part(&figure, part, p, 0.01) {
                                wrong.push(format!("{arm:?} pitch {pitch} speed {speed} phase {phase}: a corner in the {what} at {p}"));
                            }
                        }
                    }
                }
            }
        }
    }
    wrong.dedup_by(|a, b| a.split(':').next() == b.split(':').next());
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// **A dead player's bones lie on the ribs**, not held off the ground by an
/// arm. On its side the skeleton lay on its down-side upper arm, the ribcage
/// and spine two and a half texels up in the air -- "туши висят над
/// землёй" was said of the carcasses, and was as true of this.
#[test]
fn a_dead_players_bones_lie_on_the_ribs_and_not_on_an_arm() {
    const SIXTEENTH: f32 = 1.0 / 16.0;
    let (limbs, pose) = fallen(Dead::Bones);
    let low_of = |limb: &Limb| {
        let mut quads = Vec::new();
        crate::logic::animal_model::posed_quads(std::slice::from_ref(&limb.part), pose, Vec3::ZERO, 0.0, |_| limb.swing, &mut quads);
        quads.iter().flatten().map(|c| c[1]).fold(f32::MAX, f32::min)
    };
    let ribs = limbs.iter().filter(|limb| limb.part.name == "rib").map(low_of).fold(f32::MAX, f32::min);
    assert!(ribs <= SIXTEENTH, "the bones hold their ribs {:.2} sixteenths over the ground", ribs / SIXTEENTH);
    assert!(limbs.iter().map(low_of).all(|low| low >= 0.0), "a bone goes under the ground");
}
#[test]
fn neighbouring_faces_share_the_exact_posed_corner_even_across_zero() {
    let count = std::cell::Cell::new(0);
    let mut vertices = Vec::new();
    let (lo, hi) = ([-2.8, -4.6, -1.7], [0.13, 0.07, 0.12]);
    push_box(|v| { count.set(count.get() + 1); v }, lo, hi, |_| [0.0, 0.0, 4.0, 4.0],
        |_| true, 0, [1.0; 3], &mut vertices, &mut Vec::new());
    assert_eq!(count.get(), 8);
    assert_eq!(vertices.len(), 24);
    for x in [lo[0], hi[0]] { for y in [lo[1], hi[1]] { for z in [lo[2], hi[2]] {
        assert_eq!(vertices.iter().filter(|v| v.position == [x, y, z]).count(), 3);
    }}}
}
