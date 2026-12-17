/// **Every leg swings from its hip.** A box swings about its own top
/// unless the file names a joint (`Part::pivot`), and a leg whose joint
/// was left at the bottom of it -- or on the lower box of a two-part leg
/// -- would scuff its foot along the ground and wave its shoulder, which
/// is the one thing that makes a walk read as a puppet. Measured on the
/// drawn geometry, face against face: through a stride the sole of a leg
/// has to travel further than its top does.
#[test]
fn every_leg_swings_from_its_hip_and_not_from_its_foot() {
    use crate::engine::mesh::Vertex;
    // A box is 24 vertices in table order and its faces go +Y, -Y first
    // (see `append_part_posed`), so face 0 is the top and face 1 the
    // sole -- the same reading `every_paw_stays_on_the_foot_of_its_leg`
    // takes.
    let face_middle = |boxed: &[Vertex], face: usize| {
        boxed[face * 4..face * 4 + 4].iter().map(|v| Vec3::from_array(v.position)).sum::<Vec3>() / 4.0
    };
    let mut legs = 0;
    for &species in Species::ALL {
        let model = parts(species);
        // A quarter of a stride in, where the swing is at its widest,
        // and at a walk rather than a run -- a bird past
        // `AIRBORNE_SPEED` tucks its legs up and swings nothing.
        let standing = mesh(species, 0.0, 0.0, 0.0);
        // **Three points of the stride, not one.** A trot has every leg
        // at the end of its swing a quarter of the way round; a walk has
        // two of the four at the middle of theirs there (`WALK_FEET`),
        // where a leg swung about either end has moved nowhere at all.
        let strides: Vec<_> = [0.5f32, 1.0, 1.5]
            .into_iter()
            .map(|quarter| mesh(species, 0.0, 2.0, quarter * std::f32::consts::FRAC_PI_2 / STRIDE))
            .collect();
        // Vertices are in the order the parts were *drawn*, and a
        // folded wing or a spread one is left out of it.
        let mut index = 0;
        for part in model {
            if !part.gait.shown(false) {
                continue;
            }
            let drawn = index;
            index += 1;
            if !matches!(part.gait, Gait::LegFront | Gait::LegBack) {
                continue;
            }
            legs += 1;
            let index = drawn;
            let a = &standing[index * 24..index * 24 + 24];
            let (mut sole, mut top) = (0.0f32, 0.0f32);
            for striding in &strides {
                let b = &striding[index * 24..index * 24 + 24];
                sole = sole.max((face_middle(b, 1) - face_middle(a, 1)).length());
                top = top.max((face_middle(b, 0) - face_middle(a, 0)).length());
            }
            assert!(
                sole > top + 1e-4,
                "{}: {} moved its top {top:.4} and its sole {sole:.4} through a stride,                      which is a leg swinging about the wrong end",
                species.name(),
                part.name
            );
        }
    }
    assert!(legs >= 60, "only {legs} legs in the whole bestiary");
}

/// **A blow throws the body both ways.** The side a hit came from is not
/// on the wire, so the flinch used to roll every animal the same way,
/// every time: `Motion::flinch_side` is what the client draws instead,
/// and the two sides have to be mirror images or the "side" is a fudge.
#[test]
fn a_blow_from_either_side_throws_the_body_the_other_way() {
    let struck = |side: f32| {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        build(
            Species::Boar,
            TEST_CENTRE,
            // Facing +X, so the animal's own left and right are -Z and
            // +Z (`Camera::right_horizontal`).
            0.0,
            Motion { hurt: Some(1.0), flinch_side: side, ..Default::default() },
            &FaceLayers::empty_for_test(),
            (15, 0),
            &mut vertices,
            &mut indices,
        );
        vertices
    };
    let right = struck(1.0);
    let left = struck(-1.0);
    let whole = {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        build(
            Species::Boar,
            TEST_CENTRE,
            0.0,
            Motion::default(),
            &FaceLayers::empty_for_test(),
            (15, 0),
            &mut vertices,
            &mut indices,
        );
        vertices
    };
    let across = |v: &[crate::engine::mesh::Vertex]| {
        v.iter().map(|p| p.position[2]).sum::<f32>() / v.len() as f32
    };
    let (middle, thrown_right, thrown_left) = (across(&whole), across(&right), across(&left));
    assert!(
        thrown_right > middle + 0.01,
        "a blow that throws a boar to its right left it at {thrown_right:.3} against {middle:.3}"
    );
    assert!(
        (thrown_left - middle) + (thrown_right - middle) < 1e-3,
        "the two sides of the flinch are not mirror images: {thrown_left:.3} and {thrown_right:.3} about {middle:.3}"
    );
}

/// **The legs fade in rather than snapping on.** The dead zone that
/// stops a drifting animal from performing a walk on the spot used to be
/// a cliff: at a hair under `STANDING` the legs were still, at a hair
/// over they were a third of the way through their swing, and every
/// animal setting off or pulling up jerked once. See `STANDING_BAND`.
#[test]
fn legs_come_up_to_speed_rather_than_snapping_into_a_stride() {
    // One foreleg, a quarter stride in, where the swing is widest: how
    // far along the animal the leg has reached is the amplitude, and the
    // body around it would drown the measurement.
    let leg = parts(Species::Deer)
        .iter()
        .position(|part| part.gait == Gait::LegFront)
        .expect("a deer has forelegs");
    // Measured where this leg is furthest forward in a walk -- which is
    // the gait everything up to a deer's walking pace is in -- so what
    // is measured is how far it swings and not where in the four beats
    // it happens to be (`leg_offset`).
    let foot = parts(Species::Deer)[leg];
    let at_the_end = std::f32::consts::FRAC_PI_2
        - std::f32::consts::TAU * leg_offset(foot.at[2] < 0.0, foot.at[0] < 0.0, 0.0);
    let reach = |speed: f32| {
        let v = mesh(Species::Deer, 0.0, speed, at_the_end.rem_euclid(std::f32::consts::TAU) / STRIDE);
        // Along the animal, which at a yaw of nought is the world's x:
        // the model faces -Z in its own frame and a yaw of nought puts
        // that on +X (see `push_posed_box`).
        let (lo, hi) = range_of(&v[leg * 24..leg * 24 + 24], 0);
        hi - lo
    };
    let still = reach(0.0);
    let mut previous = still;
    // Every hundredth of a block a second from a stop to a walk.
    for step in 0..=120 {
        let speed = step as f32 * 0.01;
        let now = reach(speed);
        assert!(
            (now - previous).abs() < 0.01,
            "the deer's leg jumped {:.3} blocks between {:.2} and {:.2} blocks a second",
            now - previous,
            speed - 0.01,
            speed
        );
        previous = now;
    }
    assert!(
        previous > still + 0.05,
        "a deer walking reaches {previous:.2} against {still:.2} standing: nothing swings at all"
    );
}


use super::*;

/// **Placing a part's corners once changes no vertex**: every corner of
/// every face, looked up, is the very bits `posed_local` gives for it --
/// every part of every species, standing, swung and rolled over.
#[test]
fn placing_the_corners_once_changes_no_vertex() {
    for &species in Species::ALL {
        for part in parts(species) {
            for swing in [0.0f32, 0.37, -0.8] {
                for pose in [
                    STANDING_POSE,
                    Pose { roll: 0.4, pitch: -0.25, shift: Vec3::new(0.1, -0.2, 0.3), scale: 1.0, glance: 0.0, neck: 0.0, going: 0.0 },
                ] {
                    let placed = placed_corners(part, swing, pose);
                    for face in crate::engine::mesh::faces() {
                        for corner in face.corners {
                            let asked = posed_local(part, corner, swing, pose.roll, pose.pitch) - pose.shift;
                            assert_eq!(
                                placed[corner_bits(corner)].to_array().map(f32::to_bits),
                                asked.to_array().map(f32::to_bits),
                                "{}'s {} at corner {corner:?}, swing {swing}",
                                species.name(),
                                part.name
                            );
                        }
                    }
                }
            }
        }
    }
}

/// What placing the corners once saves on a full field, against asking
/// `posed_local` for every corner of every face -- the two interleaved
/// in rounds and the medians taken, because the machine this runs on is
/// usually compiling something else.
///
/// ```text
/// cargo test -p primitive_client --release --lib what_placing_the_corners_once_saves -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn what_placing_the_corners_once_saves() {
    use primitive_shared::animals::MAX_ANIMALS;
    let field: Vec<&Part> = (0..MAX_ANIMALS)
        .flat_map(|i| parts(Species::ALL[i % Species::ALL.len()]).iter())
        .collect();
    let faces = crate::engine::mesh::faces();
    let (mut every, mut once) = (Vec::new(), Vec::new());
    for round in 0..21 {
        let swing = round as f32 * 0.05;
        let started = std::time::Instant::now();
        for part in &field {
            for face in &faces {
                for corner in &face.corners {
                    std::hint::black_box(posed_local(part, *corner, swing, 0.0, 0.0) - STANDING_POSE.shift);
                }
            }
        }
        every.push(started.elapsed().as_secs_f64() * 1e6);
        let started = std::time::Instant::now();
        for part in &field {
            let placed = placed_corners(part, swing, STANDING_POSE);
            for face in &faces {
                for corner in &face.corners {
                    std::hint::black_box(placed[corner_bits(*corner)]);
                }
            }
        }
        once.push(started.elapsed().as_secs_f64() * 1e6);
    }
    let median = |times: &mut Vec<f64>| {
        times.sort_by(f64::total_cmp);
        times[times.len() / 2]
    };
    println!(
        "[corners] {} parts on a field of {MAX_ANIMALS}: every corner asked {:.1} us, each corner once {:.1} us ({} posed_local calls against {})",
        field.len(),
        median(&mut every),
        median(&mut once),
        field.len() * 24,
        field.len() * 8
    );
}

// ---- the skeleton ----

/// The skeleton of a species, and the living body it was measured from.
fn skeleton_with_body(species: Species) -> (Vec<Part>, Part) {
    (skeleton_parts(species).to_vec(), trunk_of(species, parts(species)))
}

fn sorted_sides(part: &Part) -> [f32; 3] {
    let mut sides = part.size;
    sides.sort_by(f32::total_cmp);
    sides
}

fn volume(part: &Part) -> f32 {
    part.size[0] * part.size[1] * part.size[2]
}

/// **Not the animal with a bone texture on each part.**
///
/// That is how a player described the skeleton this replaced, and it
/// was accurate: its skull was the head shrunk by a fifth, its jaw the
/// muzzle narrowed, its legs the legs made thinner -- solid bone the
/// shape of the living parts. What a skeleton has that a body has not
/// is *emptiness*, so that is the property: the bones together fill no
/// more than a third of the body they are the frame of, and a skull --
/// mostly an eye socket and an open mouth -- no more than two fifths
/// of the head and muzzle it was inside. The old skull filled half.
/// Every species that can lie in the world as a carcass and so rot to a
/// skeleton -- which is every species but the two that swim
/// (`Species::carcass`). The skeleton and carcass tests are sentences
/// about a body on the ground; a fish never leaves one, and a skeleton
/// built from a fish's fins would be a test of a thing no world holds.
fn with_bones() -> impl Iterator<Item = Species> {
    Species::ALL.iter().copied().filter(|s| s.carcass().is_some())
}

#[test]
fn a_skeleton_is_not_the_living_animal_painted_in_bone() {
    for species in with_bones() {
        let (bones, body) = skeleton_with_body(species);
        let living = parts(species);
        let total: f32 = bones.iter().map(volume).sum();
        // **A third of the body -- or, on a small animal, two thirds of
        // all of it.** The bones are voxels (`skeleton_parts`): nothing in
        // them is thinner than a texel and no gap narrower, so a grouse's
        // ribcage is three hoops a texel thick round a chest three wide,
        // and that is as hollow as a chest that size can be drawn. Past a
        // few hundred cubic texels of body there is room to be as empty as
        // a skeleton is; under it the skeleton is held to the whole animal
        // it was the frame of, head, wings and legs.
        let whole: f32 = living.iter().filter(|part| part.gait.shown(false)).map(volume).sum();
        let (most, of) = if volume(&body) < 400.0 { (2.0 / 3.0, whole) } else { (1.0 / 3.0, volume(&body)) };
        assert!(
            total <= of * most,
            "{}'s bones fill {:.0}% of its body",
            species.name(),
            100.0 * total / of
        );
        let head: f32 = living
            .iter()
            .filter(|part| matches!(part.name, "head" | "muzzle" | "snout" | "beak"))
            .map(volume)
            .sum();
        let skull: f32 = bones
            .iter()
            .filter(|bone| matches!(bone.name, "skull" | "snout" | "jaw" | "beak"))
            .map(volume)
            .sum();
        assert!(
            skull <= head * 0.4,
            "{}'s skull fills {:.0}% of its head: that is a head",
            species.name(),
            100.0 * skull / head
        );
        // ...and nothing soft survives the rot.
        assert!(
            !bones.iter().any(|bone| bone.name.contains("ear") || bone.name == "hump"),
            "{} kept its ears or its fat",
            species.name()
        );
    }
}

/// **A ribcage you can see the grass through.**
///
/// The old "ribs" were four planks hung down each flank, as deep as the
/// chest. What makes a chest read as ribs is that each one is thin and
/// there is daylight between one and the next: at least three arches,
/// a post at either end of each, every piece far longer than it is
/// thick, and between two neighbours a gap at least as wide as a rib.
#[test]
fn a_ribcage_is_separate_thin_ribs_with_daylight_between_them() {
    for species in with_bones() {
        let bones = skeleton_parts(species);
        let mut arches: Vec<&Part> = bones.iter().filter(|bone| bone.name == "rib arch").collect();
        let sides = bones.iter().filter(|bone| bone.name == "rib").count();
        assert!(arches.len() >= 3, "{} has {} ribs: that is not a ribcage", species.name(), arches.len());
        assert_eq!(sides, arches.len() * 2, "{}: not a rib down each side of every arch", species.name());
        arches.sort_by(|a, b| a.at[2].total_cmp(&b.at[2]));
        for pair in arches.windows(2) {
            let gap = (pair[1].at[2] - pair[1].size[2] * 0.5) - (pair[0].at[2] + pair[0].size[2] * 0.5);
            assert!(
                gap >= pair[0].size[2],
                "{}: {gap:.2} of daylight between ribs {:.2} thick",
                species.name(),
                pair[0].size[2]
            );
        }
        for rib in bones.iter().filter(|bone| bone.name.starts_with("rib")) {
            let [thin, _, long] = sorted_sides(rib);
            assert!(long >= 3.0 * thin, "{}'s {} is a slab, not a rib: {:?}", species.name(), rib.name, rib.size);
        }
    }
}

/// **A spine is a column of knuckles along the body, not a bar.**
///
/// Separate vertebrae, in one straight line, reaching over at least
/// three quarters of the living body's length and many times longer
/// than they are thick.
#[test]
fn a_spine_is_a_column_of_vertebrae_the_length_of_the_body() {
    for species in with_bones() {
        let (bones, body) = skeleton_with_body(species);
        let vertebrae: Vec<&Part> = bones.iter().filter(|bone| bone.name == "vertebra").collect();
        assert!(vertebrae.len() >= 3, "{}'s spine is {} bones", species.name(), vertebrae.len());
        let from = vertebrae.iter().map(|v| v.at[2] - v.size[2] * 0.5).fold(f32::MAX, f32::min);
        let to = vertebrae.iter().map(|v| v.at[2] + v.size[2] * 0.5).fold(f32::MIN, f32::max);
        // Up, not across: lying on its side a vertebra is wider across
        // the body than it is tall by its spinous process, and a spike
        // is not the thickness of a column.
        let thick = vertebrae[0].size[1];
        assert!(
            to - from >= 0.75 * body.size[2],
            "{}'s spine runs {:.1} of a body {:.1} long",
            species.name(),
            to - from,
            body.size[2]
        );
        assert!(to - from >= 6.0 * thick, "{}'s spine is a stub: {:.1} long, {thick:.1} thick", species.name(), to - from);
        for v in &vertebrae {
            assert!(
                (v.at[0] - vertebrae[0].at[0]).abs() < 1e-6 && (v.at[1] - vertebrae[0].at[1]).abs() < 1e-6,
                "{}'s spine is not in a line",
                species.name()
            );
        }
    }
}

/// **A skull, a pelvis, and four limbs of two long bones each** -- the
/// bird's front pair being its wings. Long means long: three times as
/// long as thick would be a stick, two and a half is the least a leg
/// bone reads as one at.
#[test]
fn a_skeleton_has_a_skull_a_pelvis_and_four_limbs_of_two_bones() {
    for species in with_bones() {
        let bones = skeleton_parts(species);
        assert!(bones.iter().any(|bone| bone.name == "skull"), "{} has no skull", species.name());
        assert!(bones.iter().filter(|bone| bone.name == "pelvis").count() >= 2, "{} has no pelvis", species.name());
        let limbs: Vec<&Part> = bones
            .iter()
            .filter(|bone| bone.name.starts_with("upper ") || bone.name.starts_with("lower "))
            .collect();
        // ...but a snake's, which has none: a python's legs are the two
        // spurs by its vent, and they are its pelvis (`trunk_of`).
        let wanted = if species.is_snake() { 0 } else { 8 };
        assert_eq!(limbs.len(), wanted, "{} has {} limb bones, not two for each of its limbs", species.name(), limbs.len());
        for limb in limbs {
            let [thin, _, long] = sorted_sides(limb);
            assert!(long >= 2.5 * thin, "{}'s {} is a lump: {:?}", species.name(), limb.name, limb.size);
        }
    }
}

/// Every corner of a bone as it is drawn, in sixteenths: through
/// `posed_local`, the arithmetic that places the corners, rather than
/// read back off the numbers that went into it.
fn drawn_corners(bone: &Part) -> Vec<Vec3> {
    let mut corners = Vec::new();
    for x in [0.0, 1.0] {
        for y in [0.0, 1.0] {
            for z in [0.0, 1.0] {
                corners.push(posed_local(bone, [x, y, z], 0.0, 0.0, 0.0) / SCALE);
            }
        }
    }
    corners
}

/// Which way a bone lying on the ground points as it is drawn: from the
/// middle of its -X end to the middle of its +X end.
fn drawn_axis(bone: &Part) -> Vec3 {
    (posed_local(bone, [1.0, 0.5, 0.5], 0.0, 0.0, 0.0) - posed_local(bone, [0.0, 0.5, 0.5], 0.0, 0.0, 0.0)).normalize()
}

/// **The legs lie out from the belly in parallel pairs, not splayed
/// like a frog's.**
///
/// The skeleton before this lay on its belly with a leg out to either
/// side at the shoulder and at the hip, and that is how a player
/// described it: "like frogs". An animal that died lying down lies on
/// its side with its legs together, stretched out from its belly. So,
/// of every leg bone as drawn: every corner is on the belly side of the
/// spine, and it lies on the ground; it points away from the belly,
/// less than an eighth of a turn from square to the body -- a leg
/// pointing along the spine is the splay again, seen from the side;
/// the two bones of a pair point the same way; and the forelegs lean
/// toward the skull and the hind legs toward the tail, which is what
/// says the animal stretched out rather than curled up.
#[test]
fn a_skeletons_legs_lie_out_from_its_belly_in_parallel_pairs() {
    for species in with_bones() {
        let bones = skeleton_parts(species);
        // The belly face of the spine: the side of it the legs are on.
        let spine = bones
            .iter()
            .filter(|bone| bone.name == "vertebra")
            .map(|bone| bone.at[0] + bone.size[0] * 0.5)
            .fold(f32::MIN, f32::max);
        let legs: Vec<&Part> = bones.iter().filter(|bone| bone.name.contains("leg")).collect();
        // Two legs on a bird -- the ostrich as much as the grouse -- and
        // none on a snake.
        let wanted = if species.is_snake() {
            0
        } else if species.flies() || species == Species::Ostrich {
            4
        } else {
            8
        };
        assert_eq!(legs.len(), wanted, "{} has {} leg bones", species.name(), legs.len());
        for leg in &legs {
            let corners = drawn_corners(leg);
            assert!(
                corners.iter().all(|corner| corner.x > spine),
                "{}'s {} reaches back past its spine: a leg on the wrong side of the body",
                species.name(),
                leg.name
            );
            let low = corners.iter().map(|corner| corner.y).fold(f32::MAX, f32::min);
            assert!(low.abs() < SEAM_BITE, "{}'s {} is not lying on the ground", species.name(), leg.name);
            let axis = drawn_axis(leg);
            assert!(
                axis.y.abs() < 1e-4 && axis.x > std::f32::consts::FRAC_PI_4.cos(),
                "{}'s {} points {axis:?}, not out from the belly",
                species.name(),
                leg.name
            );
            let (lean, toward) = if leg.name.contains("fore") { (-axis.z, "skull") } else { (axis.z, "tail") };
            assert!(lean > 0.0, "{}'s {} does not lean toward the {toward}", species.name(), leg.name);
        }
        for leg in &legs {
            let axis = drawn_axis(leg);
            let twins: Vec<&&Part> = legs.iter().filter(|other| other.name == leg.name).collect();
            assert_eq!(twins.len(), 2, "{}'s {} is not one of a pair", species.name(), leg.name);
            for twin in twins {
                assert!(
                    drawn_axis(twin).dot(axis) > 0.9999,
                    "{}'s two {}s do not lie parallel",
                    species.name(),
                    leg.name
                );
            }
        }
    }
}

/// **A skeleton lies the way its carcass lay.**
///
/// It takes the carcass's place in the same cell with the same yaw, and
/// the skeleton before this -- on its belly, legs out both ways -- was
/// the animal turning over in the grass as it rotted. Measured in the
/// world, from what each of them draws: from the middle of the
/// carcass's body its legs lie one way, and from the middle of the
/// skeleton's spine its legs have to lie the same way, give or take an
/// eighth of a turn; along the body, at right angles to that, the skull
/// has to be at the end the head was. Two directions fix a lying body
/// entirely -- the only turn that keeps both is none, and a mirror
/// flips one -- so that is the whole of "the same side".
#[test]
fn a_skeleton_lies_on_the_side_its_carcass_lay_on() {
    // Every box is 24 vertices, in the order its parts are listed
    // (`append_part_posed`); the middle of a box is the mean of them.
    fn middles(vertices: &[crate::engine::mesh::Vertex]) -> Vec<Vec3> {
        vertices
            .chunks_exact(24)
            .map(|corners| corners.iter().map(|x| Vec3::from_array(x.position)).sum::<Vec3>() / 24.0)
            .collect()
    }
    fn mean_of(parts: &[Part], middles: &[Vec3], wanted: impl Fn(&str) -> bool) -> Vec3 {
        let chosen: Vec<Vec3> =
            parts.iter().zip(middles).filter(|(part, _)| wanted(part.name)).map(|(_, middle)| *middle).collect();
        assert!(!chosen.is_empty(), "no part matched");
        chosen.iter().sum::<Vec3>() / chosen.len() as f32
    }
    let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z).normalize();
    let layers = FaceLayers::empty_for_test();
    let ground = Vec3::new(3.5, 7.0, -2.5);
    for species in with_bones() {
        for yaw in [0.0f32, 1.1, 2.6, 4.4] {
            let (mut v, mut i) = (Vec::new(), Vec::new());
            build_fallen(species, ground, yaw, 0, &layers, (15, 0), &mut v, &mut i);
            // A carcass is drawn with the parts an animal on the ground
            // shows, less what is under its flank (`laid_parts`), so those
            // are what its boxes line up with.
            let living: Vec<Part> = laid_parts(species, 0);
            let living = living.as_slice();
            let carcass = middles(&v);
            // **A snake has no legs to lie toward**: what fixes how it
            // lay is the one direction it has, head to tail, and the
            // skull has to be at the head's end of the spine.
            if species.is_snake() {
                let body = mean_of(living, &carcass, |name| name.starts_with("length "));
                let head = mean_of(living, &carcass, |name| name == "head");
                let (mut v, mut i) = (Vec::new(), Vec::new());
                build_bones(species, ground, yaw, &layers, (15, 0), &mut v, &mut i);
                let bones = skeleton_parts(species);
                let skeleton = middles(&v);
                let spine = mean_of(bones, &skeleton, |name| name == "vertebra");
                let skull = mean_of(bones, &skeleton, |name| name == "skull");
                assert!(
                    flat(head - body).dot(flat(skull - spine)) > std::f32::consts::FRAC_PI_4.cos(),
                    "{} at yaw {yaw}: the skull lies at the other end from where the carcass's head was",
                    species.name()
                );
                continue;
            }
            let body = mean_of(living, &carcass, |name| name == "body");
            let head = mean_of(living, &carcass, |name| name == "head");
            let hooves = mean_of(living, &carcass, |name| {
                name.starts_with("foreleg")
                    || name.starts_with("hind leg")
                    || name.starts_with("haunch")
                    || name.starts_with("leg ")
            });

            let (mut v, mut i) = (Vec::new(), Vec::new());
            build_bones(species, ground, yaw, &layers, (15, 0), &mut v, &mut i);
            let bones = skeleton_parts(species);
            let skeleton = middles(&v);
            let spine = mean_of(bones, &skeleton, |name| name == "vertebra");
            let skull = mean_of(bones, &skeleton, |name| name == "skull");
            let legs = mean_of(bones, &skeleton, |name| name.contains("leg"));

            let out = flat(hooves - body);
            assert!(
                flat(legs - spine).dot(out) > std::f32::consts::FRAC_PI_4.cos(),
                "{} at yaw {yaw}: the carcass's legs lie toward {out:?} and its skeleton's toward {:?}",
                species.name(),
                flat(legs - spine)
            );
            let along = Vec3::new(-out.z, 0.0, out.x);
            assert!(
                (head - body).dot(along) * (skull - spine).dot(along) > 0.0,
                "{} at yaw {yaw}: the skull lies at the other end from where the carcass's head was",
                species.name()
            );
        }
    }
}

/// **A skeleton still says which animal it was.** Bone that grew on the
/// living head is bone still: the deer's skeleton carries its antlers
/// standing out of the crown of its skull -- which, on a skull lying on
/// its side, faces the back -- the boar's its tusks, the bird's skull
/// ends in a beak that reaches past its snout -- and the bird's
/// forelimbs are wings, where everybody else's are legs.
#[test]
fn a_skeleton_keeps_what_its_species_is_known_by() {
    for species in with_bones() {
        let bones = skeleton_parts(species);
        let count = |name: &str| bones.iter().filter(|bone| bone.name == name).count();
        let dorsal = |bone: &Part| bone.at[0] - bone.size[0] * 0.5;
        let crown = bones.iter().filter(|bone| bone.name == "skull").map(dorsal).fold(f32::MAX, f32::min);
        let (antlers, tusks, horns) = (count("antler"), count("tusk"), count("horn"));
        let wings = count("upper wing") + count("lower wing");
        match species {
            // The horn cores, out of the crown like the deer's antlers --
            // the ram's as well as the antelope's: the curl was sheath,
            // and what is left of it is the core it grew round.
            Species::Antelope | Species::Sheep => {
                assert_eq!(horns, 2, "the {}'s skeleton has lost its horns", species.name());
                assert!(
                    bones.iter().filter(|bone| bone.name == "horn").all(|bone| dorsal(bone) < crown),
                    "the {}'s horns do not stand out of its crown",
                    species.name()
                );
            }
            // The elk's palm is its tine: two pieces a side, as a deer's.
            Species::Deer | Species::Elk => {
                assert_eq!(antlers, 4, "the {}'s skeleton has lost its antlers", species.name());
                assert!(
                    bones.iter().filter(|bone| bone.name == "antler").all(|bone| dorsal(bone) < crown),
                    "the deer's antlers do not stand out of its crown"
                );
            }
            Species::Boar => assert_eq!(tusks, 2, "the boar's skeleton has lost its tusks"),
            // Every bird, the gull as well as the grouse -- and the ostrich,
            // which kept its wings when it stopped flying.
            bird if bird.flies() || bird == Species::Ostrich => {
                let snout = bones
                    .iter()
                    .filter(|bone| bone.name == "snout")
                    .map(|bone| bone.at[2] - bone.size[2] * 0.5)
                    .fold(f32::MAX, f32::min);
                let beak = bones.iter().find(|bone| bone.name == "beak").expect("the bird's skull has no beak");
                assert!(beak.at[2] - beak.size[2] * 0.5 < snout, "the bird's beak does not reach past its snout");
                assert_eq!(wings, 4, "the bird's skeleton has no wings");
            }
            _ => {}
        }
        if !matches!(species, Species::Deer | Species::Elk) {
            assert_eq!(antlers, 0, "{} grew antlers in death", species.name());
        }
        if species != Species::Boar {
            assert_eq!(tusks, 0, "{} grew tusks in death", species.name());
        }
        if !species.flies() && species != Species::Ostrich {
            assert_eq!(wings, 0, "{} grew wings in death", species.name());
        }
        if !matches!(species, Species::Antelope | Species::Sheep) {
            assert_eq!(horns, 0, "{} grew horns in death", species.name());
        }
    }
}

/// **No two bones fight over one plane.**
///
/// A skeleton is all joints, and a joint is two boxes running into each
/// other; if a face of each lands in the same plane, facing the same
/// way, over the same patch, the depth buffer picks a winner by rounding
/// and the joint shimmers as the camera moves. `SEAM_BITE` cannot help,
/// because it grows both boxes alike. So: any two same-facing faces that
/// cover one another are at least `CLEARANCE` apart -- except the
/// undersides lying on the ground, which nothing above the ground can
/// see.
///
/// **Measured on the faces as drawn** (`posed_local`), not on centres
/// and sizes. It was centres and sizes while every bone was square to
/// the body; a leg lying at an angle is a box whose sides are on no
/// axis, and a comparison of `at` and `size` cannot see them. "Cover"
/// means by more than twice the `SEAM_BITE` the drawn boxes are grown
/// by -- two boxes that only touch overlap by one.
#[test]
fn no_two_bones_of_a_skeleton_fight_over_one_plane() {
    use crate::engine::mesh::faces;
    type Face = (Vec3, [Vec3; 4]);
    // Each face of a bone as drawn, in sixteenths: its outward normal
    // and its corners.
    let drawn = |bone: &Part| -> Vec<Face> {
        faces()
            .iter()
            .map(|face| {
                let c = face.corners.map(|corner| posed_local(bone, corner, 0.0, 0.0, 0.0) / SCALE);
                ((c[1] - c[0]).cross(c[2] - c[1]).normalize(), c)
            })
            .collect()
    };
    // How far two quads in parallel planes overlap, seen along their
    // normal: the least overlap of their shadows on any edge of either
    // (separating axes -- for rectangles, the edges are the axes).
    let overlap = |a: &[Vec3; 4], b: &[Vec3; 4]| -> f32 {
        let mut least = f32::MAX;
        for quad in [a, b] {
            for k in 0..4 {
                let edge = (quad[(k + 1) % 4] - quad[k]).normalize();
                let shadow = |q: &[Vec3; 4]| {
                    q.iter().map(|p| p.dot(edge)).fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)))
                };
                let ((a_lo, a_hi), (b_lo, b_hi)) = (shadow(a), shadow(b));
                least = least.min(a_hi.min(b_hi) - a_lo.max(b_lo));
            }
        }
        least
    };
    for species in with_bones() {
        let bones = skeleton_parts(species);
        let boxes: Vec<Vec<Face>> = bones.iter().map(drawn).collect();
        let ground = boxes.iter().flatten().flat_map(|(_, c)| c.map(|p| p.y)).fold(f32::MAX, f32::min);
        for (index, a) in boxes.iter().enumerate() {
            for (other, b) in boxes.iter().enumerate().skip(index + 1) {
                for (normal, quad_a) in a {
                    for (normal_b, quad_b) in b {
                        if normal.dot(*normal_b) < 0.9999 {
                            continue;
                        }
                        let apart = normal.dot(quad_b[0] - quad_a[0]).abs();
                        if apart >= CLEARANCE - 1e-3 {
                            continue;
                        }
                        let on_the_ground = normal.y < -0.9999
                            && quad_a.iter().chain(quad_b.iter()).all(|p| (p.y - ground).abs() < 1e-3);
                        if on_the_ground {
                            continue;
                        }
                        let covered = overlap(quad_a, quad_b);
                        assert!(
                            covered <= 2.0 * SEAM_BITE,
                            "{}: the {} at {:?} and the {} at {:?} have faces {apart:.3} apart facing {normal:?}, overlapping by {covered:.3}",
                            species.name(),
                            bones[index].name,
                            bones[index].at,
                            bones[other].name,
                            bones[other].at
                        );
                    }
                }
            }
        }
    }
}

/// **A skeleton wears the bone picture, opaque and shaded, and its bones
/// are not all the same piece of it.**
///
/// It wore `hide/bone.png` first: a bone drawn on a transparent square,
/// whose empty corners thin bones wore as crops of transparent texels. Then
/// the boar's tusk, four flat quarters of which every bone took the same
/// corner -- a whole skeleton in one cream ("добавь оттенки"). Three
/// halves: every face names the bone picture; that picture on disk has no
/// transparent texel and more than a handful of tones; and the faces of
/// one skeleton start at more than one place on it (`bone_at`).
#[test]
fn a_skeleton_wears_shaded_bone_and_its_bones_are_not_all_one_piece_of_it() {
    use crate::engine::texture::{EXTRA_BONE, EXTRA_TEXTURES};
    let layers = FaceLayers::empty_for_test();
    let bone = layers.extra(EXTRA_BONE);
    assert_ne!(bone, layers.layer_for_face(primitive_shared::types::BLOCK_BONE, 0));
    assert_ne!(bone, layers.animal(Species::Boar, Skin::Tusk.slot()));
    for species in with_bones() {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        build_bones(species, Vec3::ZERO, 0.0, &layers, (15, 0), &mut v, &mut i);
        assert!(!v.is_empty() && v.iter().all(|x| x.tex_layer() == bone), "{} is not in bone", species.name());
        let starts: std::collections::HashSet<[u8; 2]> = skeleton_parts(species)
            .iter()
            .flat_map(|part| (0..6).map(|face| bone_at(part.at, part.size, face)))
            .collect();
        assert!(starts.len() > 1, "every bone of the {} is the same piece of the picture", species.name());
    }
    let path = format!("{}/../assets/textures/{}", env!("CARGO_MANIFEST_DIR"), EXTRA_TEXTURES[EXTRA_BONE]);
    let picture = image::open(&path).expect("the bone picture loads").to_rgba8();
    assert!(picture.pixels().all(|p| p.0[3] == 255), "the bone picture has a hole for a crop to land on");
    let tones: std::collections::HashSet<[u8; 3]> = picture.pixels().map(|p| [p.0[0], p.0[1], p.0[2]]).collect();
    assert!(tones.len() >= 6, "the bone picture is {} flat tones", tones.len());
}

/// **No piece of the bone picture runs off its edge**, whatever the bone:
/// a piece past the side wraps onto the far side, and a seam down a thin
/// bone is a stripe.
#[test]
fn no_bone_wears_a_piece_that_runs_off_the_picture() {
    for species in with_bones() {
        for part in skeleton_parts(species) {
            for face in 0..6 {
                let [_, _, du, dv] = material_cut(part.size, face);
                let [u, v] = bone_at(part.at, part.size, face);
                for (start, d) in [(u, du), (v, dv)] {
                    assert!(
                        d >= 1.0 || f32::from(start) + d * 16.0 <= 16.0 + 1e-4,
                        "the {}'s {} face {face} runs off the picture",
                        species.name(),
                        part.name
                    );
                }
            }
        }
    }
}

/// **A skeleton lies on the cell it is placed in**: its lowest point a
/// hair above the ground, not in it and not hanging over it, and the
/// middle of its footprint on the cell's centre -- measured from the
/// bones, not from the living body they were a narrower part of.
/// **A sheep sheared yesterday does not look like one ready today**
/// (`horse::TACK_SHORN`): its body is narrower and lower-backed, and the
/// same bit on any other animal changes nothing.
#[test]
fn a_shorn_sheep_is_drawn_slimmer_than_one_in_full_fleece() {
    let layers = FaceLayers::empty_for_test();
    let extent = |species: Species, tack: u8| {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        build(species, Vec3::ZERO, 0.0, Motion { tack, ..Motion::default() }, &layers, (15, 0), &mut v, &mut i);
        let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for vertex in &v {
            low = low.min(Vec3::from_array(vertex.position));
            high = high.max(Vec3::from_array(vertex.position));
        }
        // Across the animal: at a yaw of nought its length lies along x.
        (high.z - low.z, high.y)
    };
    let (full_width, full_top) = extent(Species::Sheep, 0);
    let (bare_width, bare_top) = extent(Species::Sheep, TACK_SHORN);
    assert!(bare_width < full_width - 0.05, "a shorn sheep is as broad as a fleeced one: {bare_width} against {full_width}");
    assert!(bare_top <= full_top, "shearing a sheep made it taller");
    assert_eq!(extent(Species::Deer, TACK_SHORN), extent(Species::Deer, 0), "the shorn bit reshaped a deer");
}

#[test]
fn a_skeleton_lies_on_the_ground_it_is_placed_on() {
    let layers = FaceLayers::empty_for_test();
    let ground = Vec3::new(3.5, 7.0, -2.5);
    for species in with_bones() {
        for turn in 0..4 {
            let yaw = turn as f32 * std::f32::consts::FRAC_PI_2;
            let (mut v, mut i) = (Vec::new(), Vec::new());
            build_bones(species, ground, yaw, &layers, (15, 0), &mut v, &mut i);
            let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
            for vertex in &v {
                low = low.min(Vec3::from_array(vertex.position));
                high = high.max(Vec3::from_array(vertex.position));
            }
            assert!(
                low.y > ground.y && low.y - ground.y < 1.0 / 32.0,
                "{} at a turn of {turn}: its lowest point is {:.4} above the ground",
                species.name(),
                low.y - ground.y
            );
            let middle = (low + high) * 0.5;
            assert!(
                (middle.x - ground.x).abs() < 1e-3 && (middle.z - ground.z).abs() < 1e-3,
                "{} at a turn of {turn} is not centred on its cell: {middle:?}",
                species.name()
            );
        }
    }
}

/// **A skeleton is a prop, and costs like one.** A few dozen boxes --
/// the big animals about four times their living model -- baked once
/// into a chunk. The number is here so that adding a bone is a
/// decision somebody sees.
#[test]
fn a_skeleton_is_a_few_dozen_boxes_rather_than_a_sculpture() {
    for species in with_bones() {
        let bones = skeleton_parts(species).len();
        println!("{}: {bones} boxes, {} for the living model", species.name(), parts(species).len());
        assert!(bones <= 60, "{}'s skeleton is {bones} boxes", species.name());
    }
}

/// The quads the cracks are drawn on are the quads the carcass is
/// drawn with, corner for corner: two copies of the same arithmetic,
/// held together here so a crack can never float beside the flank.
#[test]
fn the_cracks_of_a_carcass_lie_exactly_on_its_quads() {
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    // At every stage: a cut sheep has lost its fleece (`fallen_parts`),
    // and cracks drawn on the clumps it had would hang in the air.
    for (species, stage) in Species::ALL.iter().flat_map(|s| (0..3).map(move |stage| (s, stage))) {
        let ground = Vec3::new(3.5, 7.0, -2.5);
        let yaw = carcass_yaw(3, 7, -3);
        let (mut v, mut i) = (Vec::new(), Vec::new());
        build_fallen(*species, ground, yaw, stage, &layers, (15, 0), &mut v, &mut i);
        let mut quads = Vec::new();
        fallen_quads(*species, stage, ground, yaw, &mut quads);
        assert_eq!(v.len(), quads.len() * 4, "{species:?}: a different number of quads");
        for (quad, drawn) in quads.iter().zip(v.chunks_exact(4)) {
            for (corner, vertex) in quad.iter().zip(drawn) {
                for axis in 0..3 {
                    assert!(
                        (corner[axis] - vertex.position[axis]).abs() < 1e-6,
                        "{species:?}: crack corner {corner:?} is not vertex {:?}",
                        vertex.position
                    );
                }
            }
        }
    }
}

/// The size of the box the model actually fills, as (width, height,
/// length) in blocks.
///
/// The *span* rather than `half_extents`, which measures from the
/// model's own origin: a boar's head is all at one end, so the two
/// are not the same number and the tests below want both.
fn extent(species: Species) -> (f32, f32, f32) {
    let mut low = [f32::INFINITY; 3];
    let mut high = [f32::NEG_INFINITY; 3];
    // Standing: see `Gait::shown`.
    for part in parts(species).iter().filter(|part| part.gait.shown(false)) {
        for axis in 0..3 {
            low[axis] = low[axis].min(part.at[axis] - part.size[axis] * 0.5);
            high[axis] = high[axis].max(part.at[axis] + part.size[axis] * 0.5);
        }
    }
    (
        (high[0] - low[0]) * SCALE,
        (high[1] - low[1]) * SCALE,
        (high[2] - low[2]) * SCALE,
    )
}

/// Where the test fixtures stand.
const TEST_CENTRE: Vec3 = Vec3::new(10.0, 0.0, -5.0);

/// One animal's vertices, for the tests that read them.
///
/// `speed` before `walked`, which is the order the tests read best
/// in: how fast it is going, and then how far it has come.
/// `mesh`, in a gait fixed by the caller rather than worked out from the
/// speed: nought a walk, one a trot, two a gallop (`Motion::gait`).
fn mesh_in_gait(species: Species, speed: f32, walked: f32, gait: f32) -> Vec<crate::engine::mesh::Vertex> {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let motion = Motion { walked, speed, beat: walked, gait: Some(gait), ..Default::default() };
    build(species, TEST_CENTRE, 0.0, motion, &FaceLayers::empty_for_test(), (15, 0), &mut vertices, &mut indices);
    vertices
}

fn mesh(species: Species, yaw: f32, speed: f32, walked: f32) -> Vec<crate::engine::mesh::Vertex> {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    build(
        species,
        // Somewhere that is not the origin, so a test can tell "put
        // where the server said" from "built around zero".
        TEST_CENTRE,
        yaw,
        // **`walked` doubles as the wingbeat's phase here**, so a test
        // that hands this a distance still gets a wing part-way through
        // a beat. On a real bird the two are different clocks -- the
        // legs run on the ground covered and the wings on a phase the
        // client integrates (`Motion::beat`) -- but a bird drawn once,
        // from numbers, has no history to integrate.
        Motion { walked, speed, beat: walked, ..Default::default() },
        &FaceLayers::empty_for_test(),
        (15, 0),
        &mut vertices,
        &mut indices,
    );
    vertices
}

/// Lowest and highest of one coordinate over a mesh.
fn range_of(vertices: &[crate::engine::mesh::Vertex], axis: usize) -> (f32, f32) {
    vertices.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v.position[axis]), hi.max(v.position[axis])))
}

#[test]
fn a_newborn_is_drawn_at_its_birth_size_about_its_middle() {
    // The client draws what the server collides: `youth::size` of the
    // adult, every dimension, about the centre the snapshot carries --
    // so a fawn stands on the ground its smaller box stands on.
    for &species in Species::ALL {
        let adult = posed(species, Motion::default());
        let newborn = posed(species, Motion { youth: 1.0, ..Default::default() });
        // **To the texel and a half**: a newborn is its model laid out
        // again at birth size on the grid (`young`), so each side of it is
        // the scaled side rounded -- and a box a texel across stays a
        // texel across, which on a chick a few texels long is most of
        // what it has.
        for axis in 0..3 {
            let (a, b) = (range_of(&adult, axis), range_of(&newborn, axis));
            let wanted = (a.1 - a.0) * primitive_shared::youth::BIRTH_SIZE;
            assert!(
                ((b.1 - b.0) - wanted).abs() <= 1.5 * SCALE + 1e-3,
                "a newborn {} is {:.3} along axis {axis} where {wanted:.3} is its birth size",
                species.name(),
                b.1 - b.0
            );
            let (mid_a, mid_b) = ((a.0 + a.1) * 0.5, (b.0 + b.1) * 0.5);
            let off = (mid_a - TEST_CENTRE[axis]) * primitive_shared::youth::BIRTH_SIZE - (mid_b - TEST_CENTRE[axis]);
            assert!(off.abs() <= 1.5 * SCALE + 1e-3, "a newborn {} was shrunk about somewhere else", species.name());
        }
    }
}

#[test]
fn a_dying_animal_ends_on_its_side_in_the_carcass_pose() {
    // The roll starts upright and ends lying: lower than it stood, and
    // with its underside on the ground under its middle -- the pose the
    // carcass block is drawn in, so the handover has nothing to jump.
    for &species in [Species::Deer, Species::Boar, Species::Sheep].iter() {
        let standing = posed(species, Motion::default());
        let lying = posed(species, Motion { fallen: 1.0, ..Default::default() });
        let lie = range_of(&lying, 1);
        // Lying down, and not merely lowered: the flank is where the back
        // was, so the model's own width is now its height.
        let (across, _, _) = species.half_extents();
        assert!(
            ((lie.1 - lie.0) - 2.0 * across).abs() < (lie.1 - lie.0) * 0.5,
            "a dead {} is {:.2} tall and {:.2} across: not on its side",
            species.name(),
            lie.1 - lie.0,
            2.0 * across
        );
        assert!(standing.iter().zip(&lying).any(|(a, b)| (a.position[1] - b.position[1]).abs() > 0.1));
        let ground = TEST_CENTRE[1] - species.height() * 0.5;
        // On its torso (`fallen_pose`): what reaches under the flank -- a
        // deer's eartip -- ends in the ground, by no more than two texels.
        assert!(
            lie.0 <= ground + LIFT + 0.02 && lie.0 >= ground - 2.0 * SCALE - 0.02,
            "a dead {} lies at {} over ground {ground}",
            species.name(),
            lie.0
        );
        // The very pose `build_fallen` lays the carcass in, placed on the
        // same ground under the same middle -- less what the carcass cuts
        // off under the flank (`laid_parts`), which is underground here.
        let (mut v, mut i) = (Vec::new(), Vec::new());
        let under = Vec3::new(TEST_CENTRE[0], ground, TEST_CENTRE[2]);
        build_fallen(species, under, 0.0, 0, &FaceLayers::empty_for_test(), (15, 0), &mut v, &mut i);
        let above: Vec<_> = lying.iter().copied().filter(|v| v.position[1] >= ground).collect();
        for axis in 0..3 {
            let (a, b) = (range_of(&above, axis), range_of(&v, axis));
            assert!(
                (a.0 - b.0).abs() < 0.03 && (a.1 - b.1).abs() < 0.03,
                "a dead {} lies {a:?} and its carcass {b:?} along axis {axis}",
                species.name()
            );
        }
    }
}

#[test]
fn the_shared_hit_box_is_the_model_that_is_drawn() {
    // **The one check that keeps aiming honest.** The client aims
    // with `Species::half_extents` and the server validates a blow
    // with the same numbers, so if the drawn model outgrows them
    // there is a part of the animal you can see, aim at, and never
    // hit -- and if they outgrow the model, you hit it by aiming at
    // the grass beside it.
    //
    // The mapping matters as much as the sizes: the model's own x is
    // *across* the animal and its z is *along* it.
    for &species in Species::ALL {
        let drawn = half_extents(species);
        let (across, up, along) = species.half_extents();
        for (name, declared, measured) in [
            ("across", across, drawn.x),
            ("up", up, drawn.y),
            ("along", along, drawn.z),
        ] {
            assert!(
                (declared - measured).abs() <= 0.02,
                "{}: the hit box is {declared:.2} {name} and the model is {measured:.2}",
                species.name()
            );
        }
    }
}

#[test]
fn what_you_can_hit_is_the_size_of_what_you_can_see() {
    // The aim box is centred on the point the server sends and has
    // to *contain* the model -- which is not the same as being half
    // its bounding box, because an animal is not symmetric about its
    // own centre: a boar's head is all at one end, so the box that
    // holds it is bigger than half the span.
    //
    // Both halves are checked. Too small and there are parts of the
    // animal a swing passes through; much too large and you hit it
    // by aiming at the grass beside it.
    for &species in Species::ALL {
        let half = half_extents(species);
        let (width, height, length) = extent(species);
        for (name, box_side, span) in [
            ("width", half.x * 2.0, width),
            ("height", half.y * 2.0, height),
            ("length", half.z * 2.0, length),
        ] {
            assert!(
                box_side >= span - 1e-3,
                "{}: the aim box is {box_side:.2} across and the model is {span:.2} ({name})",
                species.name()
            );
            assert!(
                box_side <= span * 2.0 + 0.1,
                "{}: the aim box is {box_side:.2} across for a model {span:.2} ({name})",
                species.name()
            );
        }
    }
}

#[test]
fn every_species_has_a_model_and_every_part_has_a_size() {
    for &species in Species::ALL {
        let parts = parts(species);
        assert!(!parts.is_empty(), "{} has no model", species.name());
        for part in parts {
            assert!(!part.name.is_empty(), "{}: an unnamed part", species.name());
            for axis in 0..3 {
                assert!(
                    part.size[axis] > 0.0,
                    "{}: {} is flat on axis {axis}",
                    species.name(),
                    part.name
                );
            }
        }
        // Legs, and an even number of them: three legs is a bug that
        // is hard to see in a table and impossible to miss in play.
        let legs = parts
            .iter()
            .filter(|p| matches!(p.gait, Gait::LegFront | Gait::LegBack))
            .count();
        // Four, and two for the bird -- the one thing in this world
        // that walks on two, and the reason this is a floor per
        // species rather than a flat four.
        // ...and two for a fish, whose "legs" are its pectoral fins
        // paddling in opposite phase (`FISH`).
        // ...and two for the ostrich, the bird that stopped flying.
        let fewest = if species.flies() || species.swims() || species == Species::Ostrich { 2 } else { 4 };
        // **A snake has none, and goes by its lengths** (`Gait::Coil`):
        // four at the least, or the wave down it is a wiggle and not a
        // snake going somewhere.
        if species.is_snake() {
            assert_eq!(legs, 0, "{} has {legs} legs", species.name());
            let lengths = parts.iter().filter(|p| matches!(p.gait, Gait::Coil(n) | Gait::CoilUnposed(n) if n > 0)).count();
            assert!(lengths >= 4, "{} is {lengths} lengths long", species.name());
            continue;
        }
        assert!(legs >= fewest, "{} has {legs} legs", species.name());
        assert_eq!(legs % 2, 0, "{} has an odd number of legs", species.name());
        // ...and they swing in opposite pairs, or four legs read as
        // a hop.
        let front = parts.iter().filter(|p| p.gait == Gait::LegFront).count();
        assert_eq!(front * 2, legs, "{}: the legs are all in step", species.name());
    }
}

#[test]
fn a_model_is_the_size_of_the_animal_the_server_is_simulating() {
    // A model much smaller than its collider is an animal that looks
    // like a toy standing in a hole; one much larger is an animal
    // whose body is somewhere you cannot hit it.
    //
    // The slack is deliberately one-sided at the top. Ears and
    // antlers stand above the shoulder and the collider is the
    // *shoulder* height -- a hare whose ears had to fit inside its
    // own collider would be a hare with no ears.
    for &species in Species::ALL {
        let (width, height, _) = extent(species);
        assert!(
            height >= species.height() * 0.7,
            "{} is {height:.2} blocks tall against a collider of {:.2}",
            species.name(),
            species.height()
        );
        assert!(
            height <= species.height() + 0.3,
            "{} is {height:.2} blocks tall, well over its collider of {:.2}",
            species.name(),
            species.height()
        );
        assert!(
            width <= species.width() + 0.1,
            "{} is {width:.2} wide against a collider of {:.2}",
            species.name(),
            species.width()
        );
    }
}

#[test]
fn an_animal_has_a_long_way_and_a_short_way_and_the_crab_lies_across_its_own() {
    // The one proportion that makes a box read as a body rather than as
    // a crate: a third longer one way than the other, so the silhouette
    // has a front and a flank.
    //
    // **The crab is the same proportion with the sign turned round**,
    // which is the animal: its long axis runs *across* its heading
    // (`Species::sidles`), and the shared hit box is turned the same way
    // -- see `every_animal_has_a_long_way_and_a_short_way_and_the_crab_is
    // _the_one_turned_sideways`, which is this property stated of the
    // numbers the server validates a blow with.
    for &species in Species::ALL {
        let (width, _, length) = extent(species);
        let (long, short) = if species.sidles() { (width, length) } else { (length, width) };
        assert!(
            long > short * 1.3,
            "{} is {length:.2} long and {width:.2} wide",
            species.name()
        );
    }
}

#[test]
fn an_animal_faces_the_way_it_is_going() {
    // **The bug this test exists for**: every animal in the world
    // walked backwards, because the model's own axes were turned
    // into the world with a sign that mirrored them.
    //
    // The server's convention is the one to check against: a yaw of
    // zero moves an animal toward +X (see `logic::animals::walk`,
    // which steps by `cos(yaw)` along x), so at yaw zero the nose
    // has to be the +X end of the mesh.
    //
    // The nose is found by geometry rather than by name: the front
    // of a boar is the *narrow* end, so of the two extremes along
    // the direction of travel, the nose is the one with less of the
    // animal around it.
    let v = mesh(Species::Boar, 0.0, 0.0, 0.0);
    let lo = v.iter().map(|p| p.position[0]).fold(f32::MAX, f32::min);
    let hi = v.iter().map(|p| p.position[0]).fold(f32::MIN, f32::max);
    let width_at = |from: f32, to: f32| {
        let slab: Vec<f32> = v
            .iter()
            .filter(|p| p.position[0] >= from.min(to) && p.position[0] <= from.max(to))
            .map(|p| p.position[2])
            .collect();
        slab.iter().cloned().fold(f32::MIN, f32::max)
            - slab.iter().cloned().fold(f32::MAX, f32::min)
    };
    let front = width_at(hi, hi - 0.15);
    let back = width_at(lo, lo + 0.15);
    assert!(
        front < back,
        "the narrow end is at the back: {front:.2} wide in front, {back:.2} behind -- \
         the animal is facing the way it came from"
    );
}

#[test]
fn turning_an_animal_turns_the_whole_of_it() {
    // Every vertex rides the same yaw. A part left in the model's own
    // space is a head that stays pointing north while the body turns.
    let straight = mesh(Species::Boar, 0.0, 0.0, 0.0);
    let turned = mesh(Species::Boar, std::f32::consts::FRAC_PI_2, 0.0, 0.0);
    assert_eq!(straight.len(), turned.len());
    let moved = straight
        .iter()
        .zip(&turned)
        .filter(|(a, b)| (a.position[0] - b.position[0]).abs() > 1e-3)
        .count();
    assert!(
        moved > straight.len() / 2,
        "only {moved} of {} corners moved when it turned",
        straight.len()
    );
    // ...and it turned *about itself* rather than swinging round the
    // world. Not by comparing bounding boxes -- an animal is not
    // symmetric front to back, so turning one genuinely moves the
    // middle of its box -- but by the thing that actually matters:
    // the point the server sent stays inside the animal, whichever
    // way it is facing.
    for mesh in [&straight, &turned] {
        for (axis, centre) in [(0usize, 10.0f32), (2, -5.0)] {
            let lo = mesh.iter().map(|v| v.position[axis]).fold(f32::MAX, f32::min);
            let hi = mesh.iter().map(|v| v.position[axis]).fold(f32::MIN, f32::max);
            assert!(
                lo <= centre && centre <= hi,
                "the animal is not standing where the server put it on axis {axis}"
            );
        }
    }
}


/// A bird flying level at a cruise, and the same bird turning hard.
///
/// The model faces -Z and a yaw of nought points its front along +X
/// (`push_posed_box`), so a bird's wings span the world's z -- and the
/// height between the two wingtips is how far over it is banked.
fn wingtips_apart(drawn: &[crate::engine::mesh::Vertex]) -> f32 {
    let (mut left, mut right) = ((f32::MAX, 0.0f32), (f32::MIN, 0.0f32));
    for vertex in drawn {
        let (z, y) = (vertex.position[2], vertex.position[1]);
        if z < left.0 {
            left = (z, y);
        }
        if z > right.0 {
            right = (z, y);
        }
    }
    right.1 - left.1
}

#[test]
fn a_bird_banks_into_its_turns() {
    // **A turning bird tips its wings over, and that is the turn.** It is
    // not the lean a deer takes into a corner: a wing is the only thing
    // pushing a bird sideways, so the angle is large and it is the
    // mechanism. Flying dead level it is not tipped at all, and the two
    // ways round tip the opposite ways.
    let flying = |turning: f32| {
        posed(Species::Gull, Motion { speed: 6.0, walked: 4.0, beat: 4.0, turning, ..Default::default() })
    };
    let straight = wingtips_apart(&flying(0.0));
    let left = wingtips_apart(&flying(1.6));
    let right = wingtips_apart(&flying(-1.6));
    assert!(straight.abs() < 0.02, "a bird flying straight is banked {straight:.3} blocks over");
    assert!(left.abs() > 1.0, "a hard turn banked a gull only {left:.2} blocks: it is flying flat");
    assert!(left * right < 0.0, "a gull banks the same way into both turns: {left:.2} and {right:.2}");
    // ...and what it does on its feet is still the four-legged lean,
    // which is a fraction of it: `LEAN_MOST` against `AIR_LEAN_MOST`.
    let walking = wingtips_apart(&posed(
        Species::Gull,
        Motion { speed: 1.2, walked: 4.0, turning: 1.6, ..Default::default() },
    ));
    assert!(
        walking.abs() * 3.0 < left.abs(),
        "a gull on the sand leans {walking:.2} and one in the air banks {left:.2}"
    );
}

#[test]
fn a_climb_beats_faster_than_a_glide() {
    // **The wings answer to the work.** Going up is the only part of a
    // flight a wing plainly strains at, and coming down is the part it
    // does nothing at all for -- see `CLIMB_BEATS` and `GLIDING`.
    let (climbing, level) = (beat_rate(Species::Gull, 5.0, 3.0), beat_rate(Species::Gull, 5.0, 0.0));
    println!("beats a second: climbing {climbing:.2}, level {level:.2}");
    assert!(climbing > level * 1.15, "a climb beats at {climbing:.2} and level flight at {level:.2}");
    // A gliding bird's wings are held out and do not move through a
    // whole cycle of the phase...
    let glide = flight_path(5.0, -3.0);
    let held = wingbeat(Species::Gull, 0.0, 5.0, glide);
    for step in 0..48 {
        let at = wingbeat(Species::Gull, step as f32 * 0.25, 5.0, glide);
        assert!((at - held).abs() < 1e-6, "a gliding wing moved to {at:.3} from {held:.3}");
    }
    // ...and a climbing one's sweeps the whole beat.
    let climb = flight_path(5.0, 3.0);
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    for step in 0..48 {
        let at = wingbeat(Species::Gull, step as f32 * 0.25, 5.0, climb);
        low = low.min(at);
        high = high.max(at);
    }
    assert!(high - low > FLAP, "a climbing wing only swept {:.2} radians", high - low);
}

#[test]
fn the_wingbeat_phase_wraps_without_moving_the_wing() {
    // `BEAT_WRAP` is a whole number of beats and a whole number of
    // bouts, or the wrap is a wing jumping once every few minutes.
    for &(speed, rise) in &[(5.0f32, 0.0f32), (5.0, 3.0), (7.5, -1.0), (3.0, 0.5)] {
        let path = flight_path(speed, rise);
        for step in 0..97 {
            let at = step as f32 * 0.1;
            let (before, after) = (wingbeat(Species::Gull, at, speed, path), wingbeat(Species::Gull, at + BEAT_WRAP, speed, path));
            assert!(
                (before - after).abs() < 1e-3,
                "the wing jumps at the wrap: {before:.4} at {at:.1} beats, {after:.4} a lap later"
            );
        }
    }
}

#[test]
fn a_landing_birds_feet_reach_the_branch() {
    // **Tucked across the bay, out in front for the perch.** See
    // `LEG_TUCK`: the legs are the one part of the old drawing that said
    // outright that nobody had thought about the flight -- they hung
    // straight down for the whole crossing, which is an undercarriage.
    let layers = FaceLayers::empty_for_test();
    for species in [Species::Gull, Species::Fowl] {
        let legs: Vec<Part> = parts(species)
            .iter()
            .filter(|part| matches!(part.gait, Gait::LegFront | Gait::LegBack))
            .copied()
            .collect();
        assert!(!legs.is_empty(), "{} has no legs to tuck", species.name());
        // The lowest point of the legs and how far forward they reach.
        // A yaw of nought points the bird's front along +X.
        let feet = |motion: Motion| {
            let (mut v, mut i) = (Vec::new(), Vec::new());
            build_parts(&legs, species, TEST_CENTRE, 0.0, motion, &layers, (15, 0), &mut v, &mut i);
            v.iter().fold((f32::MAX, f32::MIN), |(low, front), vertex| {
                (low.min(vertex.position[1]), front.max(vertex.position[0]))
            })
        };
        let cruise = feet(Motion { speed: 6.0, walked: 4.0, beat: 4.0, ..Default::default() });
        let flare = feet(Motion { speed: 2.8, walked: 4.0, beat: 4.0, rise: -1.0, ..Default::default() });
        let standing = feet(Motion::default());
        println!(
            "{}: cruise {:?}, flare {:?}, standing {:?}",
            species.name(),
            cruise,
            flare,
            standing
        );
        assert!(
            flare.0 < cruise.0 - SCALE,
            "{}'s feet came down only {:.3} blocks for the branch",
            species.name(),
            cruise.0 - flare.0
        );
        assert!(
            flare.1 > cruise.1 + SCALE,
            "{}'s feet reached only {:.3} blocks forward for the branch",
            species.name(),
            flare.1 - cruise.1
        );
        // ...and across the bay they are drawn *up*, not hanging.
        assert!(
            cruise.0 > standing.0 + SCALE * 0.5,
            "{}'s legs hang at a cruise: {:.3} against {:.3} standing",
            species.name(),
            cruise.0,
            standing.0
        );
    }
}

/// **A wing beats at the bird's own rate, not at the rate of the ground going
/// by.** "Крылья машут неправильно": the beat was counted per block flown, so
/// a grouse at three blocks a second beat twice a second -- a heron's wing on
/// a partridge -- and slowed its wings as it slowed to land, the moment a real
/// one works hardest. See `wingbeats_a_second`.
#[test]
fn a_grouse_whirrs_a_gull_rows_and_neither_beats_slower_for_going_slowly() {
    for species in [Species::Fowl, Species::Duck, Species::Gull] {
        let (slow, fast) = (beat_rate(species, 2.0, 0.0), beat_rate(species, species.flight_speed(), 0.0));
        assert!((slow - fast).abs() < 1e-4, "a {} beats at {slow:.2} slow and {fast:.2} fast", species.name());
        // ...and never so fast that sixty frames a second cannot show it:
        // under a beat in every four frames.
        let climbing = beat_rate(species, 3.0, 6.0);
        assert!(climbing < 15.0, "a climbing {} beats {climbing:.1} times a second", species.name());
    }
    let (grouse, gull) = (beat_rate(Species::Fowl, 8.0, 0.0), beat_rate(Species::Gull, 8.0, 0.0));
    assert!(grouse > gull * 2.0, "a grouse beats {grouse:.1} a second and a gull {gull:.1}");
}

/// The middle of the box called `name`, as `drawn` has it, for a bird drawn in
/// the air (its spread wings and not its folded ones).
fn middle_of(species: Species, drawn: &[crate::engine::mesh::Vertex], name: &str) -> Vec3 {
    let index = parts(species).iter().filter(|p| p.gait.shown(true)).position(|p| p.name == name).expect("the part");
    drawn[index * 24..index * 24 + 24].iter().map(|v| Vec3::from_array(v.position)).sum::<Vec3>() / 24.0
}

/// **A bird the server has in the air is drawn flying, however slowly it is
/// going**, and slow in the air is working hard: braking over its perch or
/// rising off the turf, wings beating. It used to be drawn by the speed across
/// alone, so a bird slowed to land or lifting off was a bird standing on air
/// with its wings held still -- "зависают".
#[test]
fn a_slow_bird_in_the_air_beats_its_wings_and_does_not_hang() {
    let wingtip = |beat: f32| {
        let drawn = posed(Species::Fowl, Motion { speed: 1.5, rise: -1.2, beat, walked: 1.0, wings: Some(1.0), ..Default::default() });
        middle_of(Species::Fowl, &drawn, "wingtip right").y
    };
    let tips: Vec<f32> = (0..16).map(|i| wingtip(i as f32 / 16.0)).collect();
    let (low, high) = tips.iter().fold((f32::MAX, f32::MIN), |(l, h), &y| (l.min(y), h.max(y)));
    assert!(high - low > 0.2, "a grouse braking in the air moved its wingtips {:.3} blocks", high - low);
    // ...and one standing with its wings going out is still standing.
    let standing = posed(Species::Fowl, Motion { speed: 0.0, rise: 0.0, beat: 0.25, wings: Some(1.0), ..Default::default() });
    let resting = posed(Species::Fowl, Motion { speed: 0.0, rise: 0.0, beat: 0.75, wings: Some(1.0), ..Default::default() });
    let shift = standing.iter().zip(&resting).map(|(a, b)| (a.position[1] - b.position[1]).abs()).fold(0.0, f32::max);
    assert!(shift < 1e-4, "a grouse on its feet beat its wings ({shift:.3})");
}

/// **The body rides the beat** (`WING_HEAVE`): a wing coming down lifts the
/// bird, so the body is higher at the bottom of the stroke than at the top.
/// A body that hung dead level under two beating plates was the beat and the
/// flight out of time with each other.
#[test]
fn a_birds_body_rises_as_its_wings_come_down() {
    let body = |beat: f32| {
        let drawn = posed(Species::Fowl, Motion { speed: 9.0, rise: 2.5, beat, walked: 1.0, wings: Some(1.0), ..Default::default() });
        middle_of(Species::Fowl, &drawn, "body").y
    };
    // The wing is highest a quarter into the beat and lowest three quarters.
    let (wings_up, wings_down) = (body(0.25), body(0.75));
    assert!(wings_down > wings_up + 0.02, "the body is at {wings_down:.3} with the wings down and {wings_up:.3} with them up");
    // ...and on a glide, with the wings still, it does not bob at all.
    let glide = |beat: f32| {
        let drawn = posed(Species::Fowl, Motion { speed: 9.0, rise: -3.0, beat, walked: 1.0, wings: Some(1.0), ..Default::default() });
        middle_of(Species::Fowl, &drawn, "body").y
    };
    assert!((glide(0.25) - glide(0.75)).abs() < 1e-4, "a gliding grouse bobbed");
}

/// **"Туши висят над землёй", answered for every carcass at every cut**: the
/// lowest point drawn is a hair (`LIFT`) above the ground it lies on, and the
/// middle of what is drawn is on the point it is placed by. A grouse lay on
/// the spread wings it is not drawn with, a hand up; a shorn ewe on her
/// missing fleece; a python on the coils it only has round its prey.
#[test]
fn every_carcass_lies_on_its_ground_at_every_cut() {
    for &species in Species::ALL.iter().filter(|s| s.carcass().is_some()) {
        for stage in 0..species.butchering().len() {
            let (mut v, mut i) = (Vec::new(), Vec::new());
            build_fallen(species, Vec3::ZERO, 0.0, stage, &FaceLayers::empty_for_test(), (15, 0), &mut v, &mut i);
            let (x, y, z) = (range_of(&v, 0), range_of(&v, 1), range_of(&v, 2));
            assert!((y.0 - LIFT).abs() < 1e-3, "a {} carcass at cut {stage} lies {:.3} over its ground", species.name(), y.0);
            assert!((x.0 + x.1).abs() < 1e-3 && (z.0 + z.1).abs() < 1e-3, "a {} carcass at cut {stage} lies off its middle", species.name());
        }
    }
}

/// **Every carcass lies inside the box it is walked into and aimed at**
/// (`carcass::lie_box`), lying each of the four ways, and fills it: the box is
/// no bigger than the drawing on any side by more than a sixteenth, and no
/// smaller anywhere. The shared crate keeps the figure as a table because the
/// models are this crate's files; this is what keeps the two the same animal.
#[test]
fn every_carcass_lies_inside_the_box_it_is_walked_into() {
    use primitive_shared::carcass;
    const SLACK: f32 = 0.02;
    for &species in Species::ALL.iter().filter(|s| s.carcass().is_some()) {
        for stage in 0..species.butchering().len() {
            for quarter in 0..4u8 {
                let block = carcass::with_quarter(primitive_shared::animals::carcass_at_stage(species, stage), quarter);
                let (min, max) = carcass::lie_box(block).expect("a box");
                let (mut v, mut i) = (Vec::new(), Vec::new());
                let yaw = crate::logic::animal_model::lying_yaw(block, 0, 0, 0);
                build_fallen(species, Vec3::new(0.5, 0.0, 0.5), yaw, stage, &FaceLayers::empty_for_test(), (15, 0), &mut v, &mut i);
                for axis in 0..3 {
                    let (lo, hi) = range_of(&v, axis);
                    let said = format!(
                        "a {} at cut {stage} lying {quarter} is drawn {lo:.3}..{hi:.3} on {axis} in a box {:.3}..{:.3}",
                        species.name(),
                        min[axis],
                        max[axis]
                    );
                    // The one figure longer than a collider looks: see
                    // `carcass::figure` on the python.
                    let clipped = axis != 1 && max[axis] - min[axis] >= 1.0 + 2.0 * primitive_shared::geometry::BOX_OVERHANG - 1e-4;
                    if !clipped {
                        assert!(lo >= min[axis] - SLACK && hi <= max[axis] + SLACK, "out of its box: {said}");
                    }
                    assert!(lo <= min[axis] + 0.0625 + SLACK && hi >= max[axis] - 0.0625 - SLACK, "the box is bigger than the figure: {said}");
                }
            }
        }
    }
}

/// The same animal, drawn with something other than a plain walk.
fn posed(species: Species, motion: Motion) -> Vec<crate::engine::mesh::Vertex> {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    build(
        species,
        TEST_CENTRE,
        0.0,
        motion,
        &FaceLayers::empty_for_test(),
        (15, 0),
        &mut vertices,
        &mut indices,
    );
    vertices
}

/// How far the lowest-moving and highest-moving vertex of one drawing
/// has shifted against another, vertically.
///
/// The head is one box in the middle of a dozen, and it never reaches
/// below the feet however far it is lowered -- so the extent of the model
/// says nothing about where the head is, and what moved does.
fn shifted(from: &[crate::engine::mesh::Vertex], to: &[crate::engine::mesh::Vertex]) -> (f32, f32) {
    from.iter()
        .zip(to)
        .map(|(a, b)| b.position[1] - a.position[1])
        .fold((0.0f32, 0.0f32), |(lo, hi), dy| (lo.min(dy), hi.max(dy)))
}

#[test]
fn a_walk_a_trot_and_a_gallop_put_the_feet_down_in_three_different_orders() {
    // Left fore, right fore, left hind, right hind, as `WALK_FEET`.
    let feet = |gait: f32| {
        [(true, true), (true, false), (false, true), (false, false)]
            .map(|(fore, left)| leg_offset(fore, left, gait).rem_euclid(1.0))
    };
    let same = |a: f32, b: f32| (a - b).rem_euclid(1.0).min((b - a).rem_euclid(1.0)) < 0.02;
    let [lf, rf, lh, rh] = feet(0.0);
    // A walk: four beats, every foot on its own quarter.
    for (i, a) in [lf, rf, lh, rh].iter().enumerate() {
        for b in [lf, rf, lh, rh].iter().skip(i + 1) {
            assert!(!same(*a, *b), "two feet land together in a walk");
        }
    }
    // A trot: the diagonals together, half a cycle apart.
    let [lf, rf, lh, rh] = feet(1.0);
    assert!(same(lf, rh) && same(rf, lh), "a trot is not in diagonal pairs");
    assert!(!same(lf, rf), "a trot has all four feet together");
    // A gallop: the hinds nearly together, the fores nearly together, and
    // the two pairs apart.
    let [lf, rf, lh, rh] = feet(2.0);
    let near = |a: f32, b: f32| (a - b).rem_euclid(1.0).min((b - a).rem_euclid(1.0)) < 0.15;
    assert!(near(lh, rh) && near(lf, rf), "a gallop's pairs are not front and back");
    assert!(!near(lh, lf), "a gallop lands all four at once");
    // And the way from one to the next has no jump in it.
    let mut before = feet(0.0);
    for step in 1..=200 {
        let now = feet(step as f32 * 0.01);
        for (a, b) in before.iter().zip(&now) {
            let moved = (a - b).rem_euclid(1.0).min((b - a).rem_euclid(1.0));
            assert!(moved < 0.01, "a foot jumped {moved:.3} of a cycle between two gaits a hundredth apart");
        }
        before = now;
    }
}

#[test]
fn a_deer_walks_to_the_water_trots_when_hurried_and_gallops_when_it_runs() {
    let deer = Species::Deer;
    assert_eq!(gait_of(deer, deer.walk_speed()), 0.0, "a walking deer is not walking");
    assert!((gait_of(deer, (deer.walk_speed() * 1.1 + deer.run_speed()) * 0.5) - 1.0).abs() < 0.01);
    assert_eq!(gait_of(deer, deer.run_speed()), 2.0, "a running deer is not galloping");
    // By its own paces: at three blocks a second a sheep is running and a
    // horse is walking.
    assert!(gait_of(Species::Sheep, 3.0) > gait_of(Species::Horse, 3.0));
    assert!(stride_factor(2.0) < stride_factor(0.0), "a gallop takes as many strides a block as a walk");
}

#[test]
fn a_lying_animal_is_drawn_low_with_its_legs_under_it() {
    for species in [Species::Deer, Species::Elk, Species::Fox, Species::Horse, Species::Wolf] {
        let standing = posed(species, Motion::default());
        let lying = posed(species, Motion { lie: 1.0, ..Default::default() });
        let top = |drawn: &[crate::engine::mesh::Vertex]| drawn.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
        let bottom = |drawn: &[crate::engine::mesh::Vertex]| drawn.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
        let dropped = top(&standing) - top(&lying);
        assert!(
            dropped > species.height() * 0.2,
            "a lying {} is only {dropped:.2} lower than a standing one",
            species.name()
        );
        // Nothing is pushed down through the ground it lies on.
        assert!(
            bottom(&lying) > bottom(&standing) - 0.12,
            "a lying {}'s legs go {:.2} into the ground",
            species.name(),
            bottom(&standing) - bottom(&lying)
        );
    }
}

#[test]
fn a_head_turned_to_a_sound_turns_on_its_neck_and_the_body_stays_put() {
    let straight = posed(Species::Deer, Motion::default());
    let turned = posed(Species::Deer, Motion { glance: 0.8, ..Default::default() });
    let head = parts(Species::Deer).iter().position(|part| part.name == "head").expect("a deer has a head");
    let body = parts(Species::Deer).iter().position(|part| part.name == "body").expect("a deer has a body");
    let middle = |drawn: &[crate::engine::mesh::Vertex], index: usize| {
        drawn[index * 24..index * 24 + 24].iter().map(|v| Vec3::from_array(v.position)).sum::<Vec3>() / 24.0
    };
    // To its right: at a yaw of nought an animal faces +X and its right
    // is +Z (`push_posed_box`).
    assert!(
        middle(&turned, head).z > middle(&straight, head).z + 0.1,
        "a head turned right is no further right"
    );
    assert!((middle(&turned, body) - middle(&straight, body)).length() < 1e-4, "the body turned with the head");
}

#[test]
fn a_fox_with_a_kill_is_drawn_with_something_in_its_jaws() {
    let empty = mesh(Species::Fox, 0.0, 0.0, 0.0);
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let motion = Motion { tack: TACK_CARRYING, ..Default::default() };
    build(Species::Fox, TEST_CENTRE, 0.0, motion, &FaceLayers::empty_for_test(), (15, 0), &mut vertices, &mut indices);
    assert_eq!(vertices.len(), empty.len() + 24, "the fox carries nothing, or more than one thing");
    // ...and a wolf with the same bit set carries nothing: it is the fox's.
    let wolf = mesh(Species::Wolf, 0.0, 0.0, 0.0);
    let mut vertices = Vec::new();
    build(Species::Wolf, TEST_CENTRE, 0.0, motion, &FaceLayers::empty_for_test(), (15, 0), &mut vertices, &mut indices);
    assert_eq!(vertices.len(), wolf.len());
}

#[test]
fn a_planted_hoof_stays_over_the_same_patch_of_ground() {
    // Advance the body in world space while sampling the front left leg
    // through mid-stance. Measure the sole, not the pendulum angle.
    for species in [Species::Horse, Species::Zebra, Species::Deer, Species::Antelope] {
        let model = parts(species);
        let (i, _) = model.iter().enumerate()
            .filter(|(_, p)| matches!(p.gait, Gait::LegFront | Gait::LegBack) && joint_along(p) < 0.0 && p.at[0] < 0.0)
            .min_by(|(_, a), (_, b)| (a.at[1] - a.size[1] * 0.5).total_cmp(&(b.at[1] - b.size[1] * 0.5)))
            .unwrap();
        let sole = |distance: f32| {
            let walked = distance * stride_advance(species, 0.0);
            let mesh = mesh_in_gait(species, species.walk_speed(), walked, 0.0);
            let foot = &mesh[i * 24 + 4..i * 24 + 8];
            foot.iter().map(|v| Vec3::from(v.position)).sum::<Vec3>() * 0.25 + Vec3::X * distance
        };
        let slip = sole(0.36).distance(sole(0.20));
        assert!(slip < 0.04, "{species:?}: hoof slipped {slip} over 16 cm");
    }
}

#[test]
fn the_legs_go_round_once_per_stride_of_ground_and_never_once_per_second() {
    // **The promise the whole gait rests on**, and the one a player reads
    // as skating when it is broken: the pose is a function of `walked`
    // and of nothing else that moves. Same distance, every speed from a
    // crawl to a bolt -- the legs are in the same place, because it is
    // the ground that turns them. What speed decides is how *far* they
    // swing (`STANDING`, and the amplitude above it), never how fast.
    //
    // **...and which gait they are in** (`gait_of`): a walk and a gallop
    // over the same ground are two drawings on purpose. So the promise is
    // kept gait by gait -- within one, the ground covered is the whole of
    // where the legs are, and the clock never reaches them. What changes
    // the gait over time is eased on the client (`Entity::gait`), for the
    // wingbeat's reason.
    for gait in [0.0f32, 1.0, 2.0] {
        let reference = mesh_in_gait(Species::Deer, 4.0, 3.0, gait);
        for speed in [4.0f32, 5.5, 7.0] {
            let same = mesh_in_gait(Species::Deer, speed, 3.0, gait);
            for (a, b) in reference.iter().zip(&same) {
                assert_eq!(a.position, b.position, "the same ground covered drew a different leg at {speed} in gait {gait}");
            }
        }
    }
    // ...and a whole stride on is the same pose again. `STRIDE` turns
    // `walked` into radians, so a full turn of the cycle is a whole
    // number of blocks and the legs come back to where they started.
    let cycle = std::f32::consts::TAU / STRIDE;
    let started = mesh(Species::Deer, 0.0, 4.0, 3.0);
    let round_again = mesh(Species::Deer, 0.0, 4.0, 3.0 + cycle);
    for (a, b) in started.iter().zip(&round_again) {
        for axis in 0..3 {
            assert!(
                (a.position[axis] - b.position[axis]).abs() < 1e-3,
                "a whole stride on, the leg was somewhere else"
            );
        }
    }
}

#[test]
fn a_grazing_animal_has_its_head_in_the_grass_and_a_watchful_one_has_it_up() {
    // What `Attitude` is for. The head is the only part that answers to
    // it, so the test is about how low the lowest thing drawn is: a deer
    // feeding reaches the ground, a deer looking about does not.
    let level = posed(Species::Deer, Motion::default());
    let feeding = posed(
        Species::Deer,
        Motion { head: head_carried(Attitude::Feeding), ..Default::default() },
    );
    let alert = posed(
        Species::Deer,
        Motion { head: head_carried(Attitude::Alert), ..Default::default() },
    );
    let (fed_down, _) = shifted(&level, &feeding);
    assert!(
        fed_down < -0.15,
        "the lowest thing a feeding deer moved went down {fed_down:.2}, which is not a head in the grass"
    );
    // Up on the whole. Turning a box about its own top always sends one
    // corner down as it sends another up -- what says which way the head
    // went is which of the two is bigger, and how far the muzzle got.
    let (alert_down, alert_up) = shifted(&level, &alert);
    assert!(
        alert_up > 0.02 && alert_up > -alert_down,
        "a deer looking about lifted {alert_up:.2} and dropped {alert_down:.2}, which is not a head coming up"
    );
    // ...and a drink is lower than a mouthful, because the water is.
    let drinking = posed(
        Species::Deer,
        Motion { head: head_carried(Attitude::Drinking), ..Default::default() },
    );
    assert!(shifted(&level, &drinking).0 < fed_down, "a drink was no lower than a graze");
}

#[test]
fn an_animal_running_into_a_turn_leans_and_one_running_straight_does_not() {
    // See `ground_lean`. Measured across the body rather than along it:
    // a roll about the animal's own length lifts one flank and drops the
    // other, so what changes is how tall the drawing is and where its
    // widest points are.
    let straight = posed(Species::Deer, Motion { speed: 6.0, walked: 1.0, ..Default::default() });
    let banking = posed(
        Species::Deer,
        Motion { speed: 6.0, walked: 1.0, turning: 2.0, ..Default::default() },
    );
    let moved = straight
        .iter()
        .zip(&banking)
        .filter(|(a, b)| (a.position[2] - b.position[2]).abs() > 1e-3)
        .count();
    assert!(moved > 0, "a deer turning at six blocks a second was drawn bolt upright");
    // ...and a standing animal does not lean, whatever its facing is
    // doing: a lean is something speed does.
    let pivoting = posed(Species::Deer, Motion { turning: 2.0, ..Default::default() });
    let still = posed(Species::Deer, Motion::default());
    for (a, b) in pivoting.iter().zip(&still) {
        assert_eq!(a.position, b.position, "an animal turning on the spot leaned into it");
    }
}

/// **"У овцы какая-то чёрная хрень на ногах."** Every face of an animal
/// is a piece of its picture cut where the file says (`Part::cuts`), and
/// the sheep's legs were one box each wearing the hoof picture -- which is
/// drawn top to bottom: hair, a dark coronet, near-black horn, and a last
/// row left transparent. Cut from a different row on every face, a leg
/// wore black bands at four heights round its middle, and the faces whose
/// piece reached the last row had a hole in them besides. Two rules, read
/// off the shipped files and the shipped pictures, that hold it:
///
/// * no face of a living animal is cut over a transparent texel -- a
///   piece wraps round its picture, so a hole anywhere in a tile is a hole
///   in some face sooner or later;
/// * a box wearing the hoof picture on its sides wears the *same* rows on
///   all four, ending on the picture's bottom row: the horn at the foot,
///   one band round the leg, and never in the middle of it.
#[test]
fn a_hoof_is_worn_at_the_foot_and_no_face_wears_a_hole() {
    use crate::engine::texture::SHEET_COLUMNS;
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/textures"));
    let mut wrong = Vec::new();
    for &species in Species::ALL {
        let sheet = image::open(assets.join(crate::logic::obj_export::sheet_of(species)))
            .expect("the sheet reads")
            .to_rgba8();
        let opaque = |slot: usize, u: u32, v: u32| {
            let (column, row) = (slot as u32 % SHEET_COLUMNS, slot as u32 / SHEET_COLUMNS);
            sheet.get_pixel(column * 16 + u % 16, row * 16 + v % 16).0[3] >= 128
        };
        // A blank tile is not a picture: the game draws the hide instead.
        let blank = |slot: usize| (0..16).all(|u| (0..16).all(|v| !opaque(slot, u, v)));
        for part in parts(species).iter() {
            let mut hoof_rows = Vec::new();
            for face in 0..6 {
                let skin = crate::logic::obj_export::skin_of(part, face);
                let slot = if blank(skin.slot()) { 0 } else { skin.slot() };
                let [_, _, du, dv] = material_cut(part.size, face);
                let (du, dv) = ((du * 16.0).round() as u32, (dv * 16.0).round() as u32);
                let [u, v] = part.cuts[face].map(u32::from);
                let holes = (0..du).flat_map(|i| (0..dv).map(move |j| (i, j))).filter(|&(i, j)| !opaque(slot, u + i, v + j)).count();
                if holes > 0 {
                    wrong.push(format!("{}: {} face {face} is cut over {holes} transparent texels", species.name(), part.name));
                }
                if skin == Skin::Hoof && face >= 2 {
                    hoof_rows.push((v, v + dv));
                }
            }
            if let Some(&(_, last)) = hoof_rows.first() {
                if hoof_rows.windows(2).any(|w| w[0] != w[1]) || last != 16 {
                    wrong.push(format!("{}: {} wears its hoof from rows {hoof_rows:?}", species.name(), part.name));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// How far the drawn body leans to its right, in degrees, and how far its
/// lowest corners moved across from where they stand running straight, in
/// blocks: read off the geometry -- the top face of the `body` box, whose
/// normal tips by exactly the roll -- not off the number that rolls it.
fn drawn_lean(species: Species, speed: f32, turning: f32) -> (f32, f32) {
    let model = parts(species);
    let body = model.iter().position(|part| part.name == "body").expect("every animal has a body");
    let draw = |model: &[Part], turning: f32| {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        // Legs mid-swing and a fidget would move the feet for reasons of
        // their own: the stride is held still and the animal unsettled,
        // so what moves is the lean.
        let motion = Motion { speed, turning, reach: Some(0.0), settled: 0.0, ..Default::default() };
        build_parts(model, species, TEST_CENTRE, 0.0, motion, &FaceLayers::empty_for_test(), (15, 0), &mut vertices, &mut indices);
        vertices
    };
    let (leant, upright) = (draw(model, turning), draw(model, 0.0));
    // The body alone, whose top face is its first quad; at a yaw of
    // nought the animal faces +X and its right is +Z.
    let alone = draw(&model[body..=body], turning);
    let top: Vec<Vec3> = alone[..4].iter().map(|v| Vec3::from(v.position)).collect();
    let normal = (top[1] - top[0]).cross(top[2] - top[1]).normalize();
    let degrees = normal.z.atan2(normal.y).to_degrees();
    // Everything in the bottom tenth and a half of a block: the hooves,
    // whole -- the corners nearest the grass alone change with the lean,
    // one side lifting a hair, and their mean would wander for that.
    let floor = upright.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
    let lowest = |v: &[crate::engine::mesh::Vertex]| {
        let low: Vec<f32> = v.iter().filter(|v| v.position[1] < floor + 0.15).map(|v| v.position[2]).collect();
        low.iter().sum::<f32>() / low.len().max(1) as f32
    };
    (degrees, (lowest(&leant) - lowest(&upright)).abs())
}

/// **"Звери слишком сильно наклоняются при повороте"**, held to numbers.
///
/// The server turns every animal at three and a half radians a second
/// (`animals::TURN_RATE`), and the old lean -- 0.16 of that times the
/// stride's reach, capped at a fifth of a radian -- tipped a sheep
/// *walking* round a corner 11.2 degrees and everything running 11.5, on
/// a body rolled about its middle, so the outside feet left the grass.
/// A body leans into a turn by `atan(v * omega / g)` and only once it is
/// moving faster than a walk (`ground_lean`): a walking sheep does not
/// lean at all, a cantering horse leans a few degrees, nothing passes
/// `LEAN_MOST` -- and what it leans on is its feet, which stay where
/// they stand.
#[test]
fn an_animal_leans_into_a_turn_no_further_than_its_gait_could_tip_it() {
    const SERVER_TURN: f32 = 3.5;
    let (sheep, _) = drawn_lean(Species::Sheep, Species::Sheep.walk_speed(), SERVER_TURN);
    assert!(sheep.abs() < 0.5, "a sheep walking round a corner leant {sheep:.1} degrees");
    let canter = (Species::Horse.walk_speed() + Species::Horse.run_speed()) * 0.5;
    let (horse, feet) = drawn_lean(Species::Horse, canter, SERVER_TURN);
    assert!(
        (1.0..=LEAN_MOST.to_degrees() + 0.1).contains(&horse),
        "a horse cantering round a turn to its right leant {horse:.1} degrees to its right"
    );
    assert!(feet < 0.02, "a cantering horse's feet slid {feet:.3} blocks across when it leant into the turn");
    let (left, _) = drawn_lean(Species::Horse, canter, -SERVER_TURN);
    assert!(left < -1.0, "a horse turning left leant {left:.1} degrees, not to its left");
    // Everything on its feet -- a bird running fast enough is in the air,
    // where the bank is the turn and is meant to be steep (`AIR_LEAN_MOST`).
    for &species in Species::ALL.iter().filter(|species| !species.flies()) {
        for speed in [species.walk_speed(), species.run_speed()] {
            for turning in [-2.0 * SERVER_TURN, 0.3, 2.0 * SERVER_TURN] {
                if !parts(species).iter().any(|part| part.name == "body") {
                    continue;
                }
                let (lean, _) = drawn_lean(species, speed, turning);
                assert!(
                    lean.abs() <= LEAN_MOST.to_degrees() + 0.1,
                    "a {} at {speed} blocks a second turning {turning} radians a second leant {lean:.1} degrees",
                    species.name()
                );
            }
        }
    }
}

#[test]
fn a_struck_animal_is_drawn_in_the_same_light_as_an_untouched_one() {
    // See `STAGGER_ROLL`: the owner asked for the hit tint gone. It was the
    // body lit to full block light, so it lived in the light bits of every
    // vertex -- and a blow must now leave those exactly alone.
    let light = |v: &crate::engine::mesh::Vertex| v.packed & 0xff;
    let whole = posed(Species::Deer, Motion::default());
    let hit = posed(Species::Deer, Motion { hurt: Some(1.0), ..Default::default() });
    assert_eq!(whole.len(), hit.len());
    for (a, b) in whole.iter().zip(&hit) {
        assert_eq!(light(a), light(b), "a struck deer still lit up");
    }
}

#[test]
fn a_struck_animal_is_knocked_about_and_an_untouched_one_is_not() {
    // See `STAGGER_ROLL`. The flash was on the wire and did nothing but
    // tint the box red; this is the body moving with the blow, off the
    // same number.
    let whole = posed(Species::Boar, Motion::default());
    let hit = posed(Species::Boar, Motion { hurt: Some(1.0), ..Default::default() });
    let shifted = whole
        .iter()
        .zip(&hit)
        .filter(|(a, b)| a.position != b.position)
        .count();
    assert!(shifted > 0, "a boar took a spear and did not move a hair");
    // ...and it comes back. A flinch that did not decay with the flash
    // would leave the animal leaning for the rest of its life.
    let recovering = posed(Species::Boar, Motion { hurt: Some(0.05), ..Default::default() });
    for (a, b) in whole.iter().zip(&recovering) {
        for axis in 0..3 {
            assert!(
                (a.position[axis] - b.position[axis]).abs() < 0.05,
                "the flinch had not worn off with the flash"
            );
        }
    }
}

#[test]
fn a_tail_moves_while_the_animal_it_is_on_stands_still() {
    // See `secondary`. Everything but the legs and the head rides with
    // the body, which is right for a flank and wrong for the one part of
    // an animal that moves when nothing else does.
    let with_a_tail: Vec<Species> = Species::ALL
        .iter()
        .copied()
        .filter(|&s| parts(s).iter().any(|p| p.name.contains("tail")))
        .collect();
    assert!(
        !with_a_tail.is_empty(),
        "no model in the game has a part named tail, so this test is measuring nothing"
    );
    for species in with_a_tail {
        // Standing still at two moments of the same standing still:
        // nothing about the legs can differ, because `speed` is zero and
        // `STANDING` puts the swing at nought. Only the clock has moved.
        let a = posed(species, Motion::default());
        let b = posed(species, Motion { age: 0.9, ..Default::default() });
        assert!(
            a.iter().zip(&b).any(|(x, y)| x.position != y.position),
            "{species:?} has a tail and nothing on it ever moves"
        );
    }
}

#[test]
fn standing_still_stands_still() {
    // A walk cycle that runs on a clock rather than on distance is an
    // animal marching on the spot.
    let a = mesh(Species::Boar, 0.0, 0.0, 3.0);
    let b = mesh(Species::Boar, 0.0, 0.0, 40.0);
    for (x, y) in a.iter().zip(&b) {
        assert_eq!(x.position, y.position);
    }
}

#[test]
fn walking_swings_the_legs_and_leaves_the_body_alone() {
    let still = mesh(Species::Boar, 0.0, 0.0, 0.0);
    let mid_stride = mesh(Species::Boar, 0.0, 4.0, 0.4);
    // Along world X, because that is where the model's own length
    // lies at yaw zero -- see `extent`. A leg swings fore and aft,
    // which is along the animal, not across it.
    let moved: Vec<usize> = still
        .iter()
        .zip(&mid_stride)
        .enumerate()
        .filter(|(_, (a, b))| (a.position[0] - b.position[0]).abs() > 1e-3)
        .map(|(i, _)| i)
        .collect();
    assert!(!moved.is_empty(), "nothing moved while it walked");
    // The body is the first part in every model, and it must not be
    // among them.
    assert!(
        moved.iter().all(|&i| i >= 24),
        "the body swung with the legs"
    );
}

#[test]
fn a_leg_swings_about_its_top_rather_than_its_middle() {
    // A leg pivoting on its knee walks through the ground.
    let still = mesh(Species::Boar, 0.0, 0.0, 0.0);
    let swung = mesh(Species::Boar, 0.0, 4.0, 0.4);
    // Everything in the bottom tenth and a half of a block: the hooves,
    // whole -- the corners nearest the grass alone change with the lean,
    // one side lifting a hair, and their mean would wander for that.
    let lowest = |v: &[crate::engine::mesh::Vertex]| {
        v.iter().map(|x| x.position[1]).fold(f32::MAX, f32::min)
    };
    // Swinging lifts the foot -- but not every corner of it. A box
    // turning about the middle of its top face swings its far
    // *bottom* corner on a radius longer than the leg is deep, so
    // that one corner dips a little below where it stood. That is
    // real, it is what a rotating box does, and at a tenth of a
    // block it is under the depth of the grass. What must not happen
    // is a leg pivoting on its knee, which buries the foot by half
    // its length.
    assert!(
        lowest(&swung) >= lowest(&still) - 0.15,
        "a swung leg sank {:.2} blocks into the ground",
        lowest(&still) - lowest(&swung)
    );
}

#[test]
fn a_boar_wears_more_than_one_picture() {
    // The point of the `Skin` column: an animal drawn in a single
    // colour is the box it is made of.
    let skins: std::collections::HashSet<Skin> =
        parts(Species::Boar).iter().flat_map(|p| [p.skin].into_iter().chain(p.front)).collect();
    assert!(skins.len() >= 4, "the boar wears {} pictures", skins.len());
    assert!(skins.contains(&Skin::Tusk), "a boar with no tusks");
    assert!(skins.contains(&Skin::Face), "a boar with no face");
}

/// **The one animal in this world with nothing to hang an ear on.**
///
/// Not an omission. A crab hears through the water and the sand, and a
/// pair of fur-rimmed ears on a carapace would be a crab drawn as a
/// small dog. It has a head and a muzzle like everything else -- the eye
/// bar and the mouthparts (`animals/crab.bbmodel`) -- because those are
/// real parts of a crab and because a body the rest of the game cannot
/// find a head on is a body with no skeleton (`skeleton_parts`).
///
/// The ear test names this rather than quietly skipping it, so the day
/// somebody adds a second shelled animal they decide it on purpose.
fn is_shelled(species: Species) -> bool {
    species == Species::Crab
}

/// The part every animal has one of.
fn head_of(species: Species) -> &'static Part {
    parts(species)
        .iter()
        .find(|p| p.name == "head")
        .unwrap_or_else(|| panic!("{} has no head", species.name()))
}

#[test]
fn a_head_wears_a_face_on_its_front_and_no_eye_on_its_top() {
    // **The bug this test exists for.** A head box has six faces and
    // exactly two of them have an eye in them. Three of the four
    // animals wore `Skin::Head` -- the eyed side view -- as the base
    // skin of the head, which is what the top of the skull, the back
    // of the neck and the underside of the jaw all get; and, having
    // no `front`, the front of the muzzle got it too. A deer seen
    // head-on had an eye where its nose is and a second eye on top.
    for &species in Species::ALL {
        let head = head_of(species);
        assert_ne!(
            head.skin,
            Skin::Head,
            "{}: the eyed side view is also on the top and back of the skull",
            species.name()
        );
        assert_eq!(
            head.front,
            Some(Skin::Face),
            "{}: the front of the head is a side view of the head",
            species.name()
        );
        assert_eq!(
            head.sides,
            Some((Skin::Head, Skin::HeadMirror)),
            "{}: the two sides of the skull are not a mirrored pair",
            species.name()
        );
    }
}

#[test]
fn every_animal_has_a_muzzle_in_front_of_its_face() {
    // A face picture alone is a head that shades toward a nose that
    // is not there. The nostrils live on the end of a box of their
    // own, and that box is most of what separates a wolf's
    // silhouette from a deer's.
    for &species in Species::ALL {
        let head = head_of(species);
        let muzzle = parts(species)
            .iter()
            .find(|p| p.skin == Skin::Snout)
            .unwrap_or_else(|| panic!("{} has no muzzle", species.name()));
        assert_eq!(
            muzzle.front,
            Some(Skin::Nose),
            "{}: the end of the muzzle has no nostrils on it",
            species.name()
        );
        // In front of the head rather than inside it: -Z is forward.
        assert!(
            muzzle.at[2] < head.at[2],
            "{}: the muzzle is behind the face",
            species.name()
        );
        assert!(
            muzzle.size[0] < head.size[0],
            "{}: the muzzle is as wide as the skull",
            species.name()
        );
        // ...and *out* of the face, not merely centred in front of the
        // head's centre. That weaker check is all there was, and the
        // bear passed it for its whole life with a snout whose front
        // face was the head's front face: a flat face, and the capybara
        // a player called it. A quarter of the muzzle clear of the skull
        // at the least -- the bird's beak, the smallest, is three tenths.
        let front = |part: &Part| part.at[2] - part.size[2] * 0.5;
        let clear = front(head) - front(muzzle);
        assert!(
            clear >= muzzle.size[2] * 0.25,
            "{}: {clear:.2} of a muzzle {:.2} long stands out of the face",
            species.name(),
            muzzle.size[2]
        );
        // ...on the face, rather than standing over the brow.
        assert!(
            muzzle.at[1] + muzzle.size[1] * 0.5 <= head.at[1] + head.size[1] * 0.5,
            "{}: the muzzle stands over the top of the skull",
            species.name()
        );
    }
}

/// The top and the underside of an animal's trunk over a point along
/// it: the highest top and the lowest bottom among the parts that ride
/// with the body and cover `z`. The tail is not trunk.
fn trunk_over(model: &[Part], z: f32) -> (f32, f32) {
    model
        .iter()
        .filter(|part| part.gait == Gait::Still && part.name != "tail")
        .filter(|part| (part.at[2] - part.size[2] * 0.5..=part.at[2] + part.size[2] * 0.5).contains(&z))
        .fold((f32::MIN, f32::MAX), |(top, bottom), part| {
            (top.max(part.at[1] + part.size[1] * 0.5), bottom.min(part.at[1] - part.size[1] * 0.5))
        })
}

/// **A bear is humped at the shoulder, carries its head low, and stands
/// on long thick forelegs under a deep chest.**
///
/// Written for "it looks like a capybara". The bear it replaced had a
/// hump half a sixteenth over its back, a head as high as the back,
/// five sixteenths of leg showing under a body fifteen deep, and a
/// muzzle flush with its face; every line below is one of those, turned
/// into the proportion a bear actually has.
#[test]
fn a_bear_is_humped_at_the_shoulder_with_its_head_low_on_long_forelegs() {
    let named = |name: &str| {
        parts(Species::Bear).iter().find(|part| part.name == name).unwrap_or_else(|| panic!("the bear has no {name}"))
    };
    let top = |part: &Part| part.at[1] + part.size[1] * 0.5;
    let ground = parts(Species::Bear).iter().map(|part| part.at[1] - part.size[1] * 0.5).fold(f32::MAX, f32::min);
    let highest = parts(Species::Bear).iter().map(top).fold(f32::MIN, f32::max);
    let height = highest - ground;
    let (foreleg, hind_leg, head, body) =
        (named("foreleg left"), named("hind leg left"), named("head"), named("body"));
    let (shoulder, chest) = trunk_over(parts(Species::Bear), foreleg.at[2]);
    let (rump, belly) = trunk_over(parts(Species::Bear), hind_leg.at[2]);

    // The hump is the top of the animal, over the forelegs...
    assert!(
        shoulder >= highest - 1e-3,
        "the highest point is {highest:.1} and the back over the forelegs {shoulder:.1}"
    );
    // ...and well over the rump, so the back slopes to the tail.
    assert!(shoulder - rump >= 2.0, "the shoulder stands {:.1} over the rump", shoulder - rump);
    // The head is carried under the line of the back, even at the rump.
    assert!(top(head) <= rump, "the top of the head, {:.1}, is over the rump, {rump:.1}", top(head));
    // A deep chest, hanging below the belly.
    assert!(chest < belly, "the chest, {chest:.1}, hangs no lower than the belly, {belly:.1}");
    assert!(
        shoulder - chest >= 0.55 * height,
        "the chest is {:.1} deep on a bear {height:.1} tall",
        shoulder - chest
    );
    // Long forelegs: a third of the animal shows under the chest...
    let showing = chest - ground;
    assert!(showing >= height / 3.0, "{showing:.1} of foreleg shows under a bear {height:.1} tall");
    // ...and thick ones, both ways.
    assert!(
        foreleg.size[0].min(foreleg.size[2]) >= body.size[0] * 0.3,
        "forelegs {:.1} thick under a body {:.1} wide are sticks",
        foreleg.size[0].min(foreleg.size[2]),
        body.size[0]
    );
    // A short broad muzzle: shorter for its head than the wolf's, and
    // broader.
    let muzzle = |model: &[Part]| *model.iter().find(|part| part.skin == Skin::Snout).expect("a muzzle");
    let wolf_head = head_of(Species::Wolf);
    assert!(
        muzzle(parts(Species::Bear)).size[2] / head.size[2] < muzzle(parts(Species::Wolf)).size[2] / wolf_head.size[2],
        "the bear's muzzle is as long for its head as a wolf's"
    );
    assert!(muzzle(parts(Species::Bear)).size[0] > muzzle(parts(Species::Wolf)).size[0], "the bear's muzzle is as narrow as a wolf's");
    // Small round ears.
    for ear in parts(Species::Bear).iter().filter(|part| part.name.starts_with("ear ")) {
        assert!((ear.size[0] - ear.size[1]).abs() <= 0.5, "{} is pointed rather than round", ear.name);
        assert!(
            ear.size[1] <= head.size[1] * 0.4,
            "{} is {:.1} tall on a head {:.1} tall",
            ear.name,
            ear.size[1],
            head.size[1]
        );
    }
    // A stub of a tail.
    let tail = named("tail");
    let (_, _, length) = extent(Species::Bear);
    assert!(
        tail.size[2] * SCALE <= length * 0.1,
        "a tail {:.2} long on a bear {length:.2} long",
        tail.size[2] * SCALE
    );
}

/// How much room a model fills standing still, in cubic blocks: the
/// union of its parts counted on a grid of half-sixteenths, so a leg
/// sunk into the body is not counted twice.
fn filled(species: Species) -> f32 {
    const STEP: f32 = 0.5;
    let model = parts(species);
    let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
    for part in model {
        for axis in 0..3 {
            low[axis] = low[axis].min(part.at[axis] - part.size[axis] * 0.5);
            high[axis] = high[axis].max(part.at[axis] + part.size[axis] * 0.5);
        }
    }
    let steps = |axis: usize| ((high[axis] - low[axis]) / STEP).ceil() as usize;
    let mut cells = 0usize;
    for i in 0..steps(0) {
        for j in 0..steps(1) {
            for k in 0..steps(2) {
                let point = [i, j, k].map(|n| n as f32);
                let point = [0, 1, 2].map(|axis| low[axis] + (point[axis] + 0.5) * STEP);
                let inside = |part: &Part| (0..3).all(|axis| (point[axis] - part.at[axis]).abs() <= part.size[axis] * 0.5);
                if model.iter().any(inside) {
                    cells += 1;
                }
            }
        }
    }
    cells as f32 * (STEP * SCALE).powi(3)
}

/// **A bear is bigger than a boar and a wolf** -- taller, longer, and
/// with a good deal more animal in it.
///
/// **A guard on the capybara's fix, not a test of its fault.** The bear
/// it replaced was big enough -- 1.77 boars of filled room -- and read
/// wrong because it was a block. Shaping it took room out of the barrel
/// (1.42 cubic blocks to 1.25), and a bear pared down to the size of
/// what it hunts is the next way to get it wrong. Measured as filled
/// room rather than as a bounding box, because a box is what a tall
/// thin animal and a big one have in common.
#[test]
fn a_bear_is_bigger_than_a_boar_and_a_wolf() {
    let (_, bear_height, bear_length) = extent(Species::Bear);
    let bear_room = filled(Species::Bear);
    for (other, more_room) in [(Species::Boar, 1.4), (Species::Wolf, 2.5)] {
        let (_, height, length) = extent(other);
        let room = filled(other);
        assert!(
            bear_height >= height * 1.2,
            "the bear is {bear_height:.2} tall and a {} {height:.2}",
            other.name()
        );
        assert!(
            bear_length > length,
            "the bear is {bear_length:.2} long and a {} {length:.2}",
            other.name()
        );
        assert!(
            bear_room >= room * more_room,
            "the bear fills {bear_room:.3} cubic blocks and a {} {room:.3}",
            other.name()
        );
    }
    // ...and the animal the server simulates is the bigger one too.
    for other in [Species::Boar, Species::Wolf] {
        assert!(Species::Bear.height() > other.height() && Species::Bear.length() > other.length());
    }
}

/// **Every paw stays on the foot of its leg through the whole stride.**
///
/// A paw is a box of its own under a leg that swings. Left to swing
/// about its own top it turns at the ankle while its leg turns at the
/// shoulder, and mid-stride the two part company -- the paw planted a
/// few inches from the foot it belongs to. Checked on the drawn
/// vertices, not on `Part::pivot`: the distance from the middle of the
/// leg's sole to the middle of the paw's top is the same at every point
/// of the stride as standing still, which is only true of two boxes
/// that move as one.
#[test]
fn every_paw_stays_on_the_foot_of_its_leg_through_the_stride() {
    use crate::engine::mesh::Vertex;
    // A box is 24 vertices in table order, and its faces go +Y, -Y
    // first (see `append_part_posed`).
    let face_middle = |boxed: &[Vertex], face: usize| {
        boxed[face * 4..face * 4 + 4].iter().map(|v| Vec3::from_array(v.position)).sum::<Vec3>() / 4.0
    };
    let mut paws = 0;
    for &species in Species::ALL {
        let model = parts(species);
        for (index, paw) in model.iter().enumerate().filter(|(_, part)| part.name.contains("paw")) {
            paws += 1;
            // Its leg: the same side, the same gait, and nearest along
            // the animal.
            let (leg_index, _) = model
                .iter()
                .enumerate()
                .filter(|(_, part)| {
                    part.name.contains("leg") && part.gait == paw.gait && part.at[0].signum() == paw.at[0].signum()
                })
                .min_by(|a, b| (a.1.at[2] - paw.at[2]).abs().total_cmp(&(b.1.at[2] - paw.at[2]).abs()))
                .unwrap_or_else(|| panic!("{}: {} has no leg", species.name(), paw.name));
            let apart = |v: &[Vertex]| {
                let sole = face_middle(&v[leg_index * 24..leg_index * 24 + 24], 1);
                let paw_top = face_middle(&v[index * 24..index * 24 + 24], 0);
                (sole - paw_top).length()
            };
            let standing = apart(&mesh(species, 0.0, 0.0, 0.0));
            assert!(standing < 0.1, "{}: {} stands {standing:.2} from its leg", species.name(), paw.name);
            for step in 0..32 {
                let walked = step as f32 * 0.1;
                let striding = apart(&mesh(species, 0.0, 4.0, walked));
                assert!(
                    (striding - standing).abs() < 1e-3,
                    "{}: {} is {striding:.3} from its leg {walked:.1} blocks into a walk and {standing:.3} standing",
                    species.name(),
                    paw.name
                );
            }
        }
    }
    assert!(paws >= 4, "the bear has {paws} paws");
}

#[test]
fn every_ear_is_an_ear_rather_than_a_lump_of_fur() {
    for &species in Species::ALL {
        let ears: Vec<&Part> = parts(species)
            .iter()
            .filter(|p| p.name.starts_with("ear "))
            .collect();
        // Two, except on the bird, which has none: a grouse's ear
        // is a hole under the feathers, and drawing one would be
        // drawing something nobody has ever seen on a bird.
        // ...nor on a fish, which hears through its skin.
        // ...nor on the crab, which has no head to put them on
        // (`is_shelled`).
        // A frog's ear is a drum flush with the side of its head, and a
        // box standing up there would be a frog with a hare's ears.
        // ...nor a snake, a turtle or an ostrich: a reptile hears through
        // its jaw and a bird through a hole under its feathers.
        let earless = species.flies()
            || species.swims()
            || is_shelled(species)
            || species == Species::Frog
            || species.is_snake()
            || species == Species::Turtle
            || species == Species::Ostrich;
        let wanted = if earless { 0 } else { 2 };
        assert_eq!(ears.len(), wanted, "{} has {} ears", species.name(), ears.len());
        for e in ears {
            assert_eq!(
                e.skin,
                Skin::Ear,
                "{}: {} is coarse hide rather than an ear",
                species.name(),
                e.name
            );
            // Ears move with the head, or the animal turns and leaves
            // them behind.
            assert_eq!(e.gait, Gait::Head, "{}: {} does not follow the head", species.name(), e.name);
        }
    }
}

#[test]
fn every_face_of_an_animal_wears_its_picture_one_texel_to_a_sixteenth_and_an_eye_is_one_texel() {
    // **"Есть элементы меньше одного пикселя."** A feature -- an eye, a
    // muzzle's end, an ear -- used to wear its whole picture squeezed
    // onto its face, so the side of a hare's head, three sixteenths
    // tall, showed an eye a fifth of a texel across. Every face is a
    // piece of its picture its own size now, features too
    // (`Part::cuts`): asked of the geometry, every quad of every animal
    // has a fine coordinate (`logic::voxel_grid` holds every model in the
    // game to running as many texels as it is sixteenths).
    //
    // ...and the eye in that piece is one texel: the side of every head
    // shows at most one texel darker than half its picture's mean,
    // which is the voxel eye `tools/textures/voxel_eyes.py` gave every head.
    use crate::engine::mesh::FINE_UV_BIT;
    for &species in Species::ALL {
        let v = mesh(species, 0.0, 0.0, 0.0);
        assert!(v.iter().all(|x| x.uv & FINE_UV_BIT != 0), "{}: a face wears its whole picture", species.name());
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/textures/animals");
    for &species in Species::ALL {
        let Ok(sheet) = image::open(root.join(format!("{}.png", species.name()))) else {
            continue;
        };
        let sheet = sheet.to_rgba8();
        for (face, skin) in [(2usize, Skin::Head), (3, Skin::HeadMirror)] {
            let slot = skin.slot() as u32;
            let (tx, ty) = ((slot % 4) * 16, (slot / 4) * 16);
            let pixel = |x: u32, y: u32| {
                let p = sheet.get_pixel(tx + x, ty + y);
                (0.3 * p[0] as f32 + 0.59 * p[1] as f32 + 0.11 * p[2] as f32, p[3] > 0)
            };
            let solid: Vec<f32> = (0..16u32).flat_map(|y| (0..16u32).map(move |x| pixel(x, y))).filter(|p| p.1).map(|p| p.0).collect();
            if solid.is_empty() {
                continue;
            }
            let mean = solid.iter().sum::<f32>() / solid.len() as f32;
            let dark = |x: u32, y: u32| {
                let (l, s) = pixel(x, y);
                s && l < mean * 0.5
            };
            // The eye: a dark texel inside the picture with no dark texel
            // round it. A zebra's stripes are dark too, and run to the
            // picture's edges; an eye two texels across is a hole.
            let eyes: Vec<(u32, u32)> = (1..15u32)
                .flat_map(|y| (1..15u32).map(move |x| (x, y)))
                .filter(|&(x, y)| dark(x, y) && !(0..9).any(|k| k != 4 && dark(x + k % 3 - 1, y + k / 3 - 1)))
                .collect();
            let Some(&(ex, ey)) = eyes.first() else {
                continue;
            };
            for part in parts(species).iter().filter(|p| p.sides.is_some()) {
                let [_, _, du, dv] = material_cut(part.size, face);
                let [u0, v0] = part.cuts[face].map(u32::from);
                let (w, h) = ((du * 16.0).round() as u32, (dv * 16.0).round() as u32);
                let shows = (u0..u0 + w).contains(&ex) && (v0..v0 + h).contains(&ey);
                assert!(shows, "{}: the {skin:?} side of {} does not show its eye", species.name(), part.name);
                let other_eyes = eyes.iter().filter(|&&(x, y)| (x, y) != (ex, ey) && (u0..u0 + w).contains(&x) && (v0..v0 + h).contains(&y)).count();
                assert_eq!(other_eyes, 0, "{}: the {skin:?} side of {} shows two eyes", species.name(), part.name);
            }
        }
    }
}

/// Every quad of a model mesh is wound toward the outside of the box it
/// belongs to, and its light word names the axis it is wound toward.
///
/// **The bug this exists for.** The light word carries a face index
/// and the shader turns it into a normal, so it has to describe the
/// face *after* the animal has been turned. It carried the model-space
/// index instead: a boar walking east was lit as though it faced
/// north, and -- the part that gave it away -- the shading never
/// changed as the animal turned, because the indices could not.
///
/// Checked against the geometry rather than against the arithmetic
/// that produced it: the direction a face is wound toward is the one
/// fact here that cannot itself be wrong. Every box is six quads in
/// a row (`append_part_posed`), which is how its middle is found.
fn assert_faces_point_where_they_say(v: &[crate::engine::mesh::Vertex], what: &str) {
    const AXES: [Vec3; 6] = [
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Z,
        Vec3::NEG_Z,
    ];
    assert_eq!(v.len() % 24, 0, "{what}: not whole boxes");
    for boxed in v.chunks_exact(24) {
        let middle = boxed.iter().map(|x| Vec3::from_array(x.position)).sum::<Vec3>() / 24.0;
        for quad in boxed.chunks_exact(4) {
            let p = |k: usize| Vec3::from_array(quad[k].position);
            let wound = (p(1) - p(0)).cross(p(2) - p(1)).normalize();
            let declared = AXES[(((quad[0].light() >> 10) & 7) as usize).min(5)];
            // The light word holds one of six directions and a yaw is
            // continuous, so the most that can be asked is that it
            // names the axis the face leans toward.
            let nearest = AXES.into_iter().map(|axis| wound.dot(axis)).fold(f32::MIN, f32::max);
            assert!(
                wound.dot(declared) >= nearest - 1e-3,
                "{what}: a face wound toward {wound:?} claims to point {declared:?}"
            );
            let centre = (p(0) + p(1) + p(2) + p(3)) / 4.0;
            assert!(wound.dot(centre - middle) > 0.0, "{what}: a face is wound toward the inside of its box");
        }
    }
}

#[test]
fn every_face_of_an_animal_carries_the_direction_it_actually_points() {
    for &species in Species::ALL {
        // Eighths of a turn, and mid-stride, so the legs are swung
        // as well as the animal turned.
        for turn in 0..8 {
            let yaw = turn as f32 * std::f32::consts::FRAC_PI_4;
            let v = mesh(species, yaw, 4.0, 1.3);
            assert_faces_point_where_they_say(&v, &format!("{} at yaw {yaw:.2}", species.name()));
        }
    }
}

/// The same, for the skeletons: they are laid in a pose of their own
/// (built lying, their legs turned off the axes, placed by their own
/// bones), and a pose -- and a turn most of all -- is exactly where a
/// face index and its geometry part company.
#[test]
fn every_face_of_a_skeleton_is_wound_outward_and_lit_the_way_it_points() {
    let layers = FaceLayers::empty_for_test();
    for species in with_bones() {
        for turn in 0..8 {
            let yaw = turn as f32 * std::f32::consts::FRAC_PI_4;
            let (mut v, mut i) = (Vec::new(), Vec::new());
            build_bones(species, Vec3::new(3.5, 7.0, -2.5), yaw, &layers, (15, 0), &mut v, &mut i);
            assert_faces_point_where_they_say(&v, &format!("{}'s skeleton at yaw {yaw:.2}", species.name()));
        }
    }
}

#[test]
fn only_the_deer_and_the_elk_carry_bone_on_their_heads() {
    for &species in Species::ALL {
        let antlers = parts(species).iter().filter(|p| p.skin == Skin::Antler).count();
        // ...and the elk, whose beam and palm are the deer's beam and
        // tine made broad: bone on the head is what the two of them are
        // known by across a clearing, and nothing else here has it.
        //
        // **Counted, because a branch is boxes.** The deer's antler is a
        // beam, a brow tine, a fork, a crown and a back tine a side; the
        // elk's a beam, a tine, a palm, its rim and three points along it.
        // Two boxes a side was a pair of horns with a peg on each.
        let wanted = match species {
            Species::Deer => 10,
            Species::Elk => 14,
            _ => 0,
        };
        assert_eq!(antlers, wanted, "{} has {antlers} antler parts", species.name());
    }
}

/// ...and only the antelope and the ram wear horns, in a skin and a slot
/// of their own: a horn drawn in the antler tile is the deer's pale bone
/// on the wrong animal, and the skeleton would keep the whole of it.
#[test]
fn only_the_horned_wear_horns_and_a_horn_is_not_an_antler() {
    for &species in Species::ALL {
        let horns = parts(species).iter().filter(|p| p.skin == Skin::Horn).count();
        // ...and the two snakes whose mark is in the same slot: the sand
        // viper's two thorns over its eyes, and the cobra's hood, which
        // is skin and not horn but is worn where a horn is -- the one
        // picture on a snake's sheet that is not its back or its head.
        // Neither has a skeleton (`Species::carcass`), so neither keeps
        // a horn core it never had.
        // **...and the ram**: one whorl a side in five boxes, out of the
        // crown, back, down behind the ear and forward under it -- the
        // curl is what tells a sheep from a goat across a hillside.
        let wanted = match species {
            Species::Antelope => 4,
            Species::Sheep => 10,
            Species::SandViper => 2,
            Species::Cobra => 1,
            _ => 0,
        };
        assert_eq!(horns, wanted, "{} has {horns} horn parts", species.name());
    }
    assert_ne!(Skin::Horn.slot(), Skin::Antler.slot());
    assert!(Skin::Horn.slot() < crate::engine::texture::SHEET_SLOTS, "the horn is off the sheet");
}

/// **A lion's mane is round its head and behind its face.** The mane is
/// the lion at a distance, and it is also the one part here big enough
/// to swallow the part next to it: a mane box over the whole head puts
/// the eye drawn on the head's side inside the hair, and a lion with no
/// face is a brown barrel. So the head stands out of the mane by at least
/// half its length, and the mane is wider and taller than the head, or it
/// is a collar.
#[test]
fn a_lions_mane_is_round_its_head_and_behind_its_face() {
    let named = |name: &str| parts(Species::Lion).iter().find(|part| part.name == name).expect("a lion part");
    let (head, mane) = (named("head"), named("mane"));
    let front = |part: &Part| part.at[2] - part.size[2] * 0.5;
    assert!(
        front(mane) - front(head) >= head.size[2] * 0.5,
        "the mane covers {:.1} of a head {:.1} long",
        head.size[2] - (front(mane) - front(head)),
        head.size[2]
    );
    assert!(mane.size[0] > head.size[0] && mane.size[1] > head.size[1], "the mane is a collar");
    // ...and the ears are in front of it, where they can be seen.
    for ear in parts(Species::Lion).iter().filter(|part| part.name.starts_with("ear ")) {
        assert!(ear.at[2] + ear.size[2] * 0.5 < front(mane), "a lion's ear is inside its mane");
    }
}

#[test]
fn a_gull_spreads_its_wings_in_the_air_and_folds_them_on_the_sand() {
    // Across the bird is world z at yaw zero (`an_animal_faces_the_way_it_is_going`).
    let across = |v: &[crate::engine::mesh::Vertex]| {
        let (low, high) = v
            .iter()
            .fold((f32::MAX, f32::MIN), |(low, high), x| (low.min(x.position[2]), high.max(x.position[2])));
        high - low
    };
    let standing = across(&mesh(Species::Gull, 0.0, 0.0, 0.0));
    let walking = across(&mesh(Species::Gull, 0.0, Species::Gull.walk_speed() * 1.07, 1.0));
    let flying = across(&mesh(Species::Gull, 0.0, 5.0, BEAT_BOUT + 2.0));
    assert!(standing <= Species::Gull.width() + 0.1, "a gull on the sand is {standing:.2} across");
    assert!((walking - standing).abs() < 1e-3, "a walking gull opened its wings");
    assert!(flying > standing * 3.0, "a gull in the air is only {flying:.2} across against {standing:.2} standing");
}

#[test]
fn a_flushed_grouse_flies_on_wings_and_folds_them_when_it_lands() {
    // `Species::flies` sent the fowl up into the trees long before its
    // model had anything to fly with, and a player watched a brown box
    // with legs flush off a bush.
    let across = |v: &[crate::engine::mesh::Vertex]| {
        let (low, high) = v
            .iter()
            .fold((f32::MAX, f32::MIN), |(low, high), x| (low.min(x.position[2]), high.max(x.position[2])));
        high - low
    };
    let standing = across(&mesh(Species::Fowl, 0.0, 0.0, 0.0));
    let walking = across(&mesh(Species::Fowl, 0.0, Species::Fowl.walk_speed() * 1.07, 1.0));
    let flushed = across(&mesh(Species::Fowl, 0.0, Species::Fowl.run_speed(), BEAT_BOUT + 2.0));
    assert!(standing <= Species::Fowl.width() + 0.1, "a grouse on the ground is {standing:.2} across");
    assert!((walking - standing).abs() < 1e-3, "a walking grouse opened its wings");
    assert!(flushed > standing * 2.5, "a flushed grouse is only {flushed:.2} across against {standing:.2} standing");
}

#[test]
fn a_gliding_gull_holds_its_wings_still_and_a_frightened_one_beats_them() {
    // **A glide is a bird coming down, not a bird part-way through a
    // bout.** It used to be read off the distance flown -- so many
    // blocks beating, so many gliding -- and what says it now is the
    // rise (`GLIDING`): wings out and still all the way down, whatever
    // the phase has got to.
    let top = |speed: f32, rise: f32, beat: f32| {
        posed(Species::Gull, Motion { speed, rise, beat, walked: beat, ..Default::default() })
            .iter()
            .map(|v| v.position[1])
            .fold(f32::MIN, f32::max)
    };
    let gliding: Vec<f32> = (0..12).map(|i| top(5.0, -1.5, i as f32 * 0.9)).collect();
    let (low, high) = gliding.iter().fold((f32::MAX, f32::MIN), |(l, h), &y| (l.min(y), h.max(y)));
    assert!(high - low < 1e-3, "a gliding gull's wingtips moved {:.3} blocks", high - low);
    let beating: Vec<f32> = (0..20).map(|i| top(Species::Gull.flight_speed() * 0.95, 0.0, i as f32 * 0.1)).collect();
    let (low, high) = beating.iter().fold((f32::MAX, f32::MIN), |(l, h), &y| (l.min(y), h.max(y)));
    // Measured at the top of the drawing, which the body's own rise on the
    // downstroke (`WING_HEAVE`) takes a little off: a fifth of a block is
    // still a wing plainly beating.
    assert!(high - low > 0.2, "a frightened gull's wingtips moved only {:.3} blocks", high - low);
}

#[test]
fn a_beating_wing_stays_joined_at_the_shoulder_and_at_the_wrist() {
    // The hinge does not wander off the body, and the black hand stays
    // on the end of the grey arm, whatever the angle: a wing that parted
    // company with itself at the top of a beat would be two birds' worth
    // of plates.
    let part = |name: &str| parts(Species::Gull).iter().find(|p| p.name == name).expect("a gull part");
    for (arm, hand) in [("wing right", "wingtip right"), ("wing left", "wingtip left")] {
        let (arm, hand) = (part(arm), part(hand));
        // Where the file hinges it, in half-sixteenths (`Gait::Wing`).
        let Gait::Wing(hinge) = arm.gait else { panic!("the {} is not a wing", arm.name) };
        let hinge = f32::from(hinge) * 0.5;
        let inner = if hinge > 0.0 { 0.0 } else { 1.0 };
        for step in 0..16 {
            let angle = -FLAP + step as f32 * (2.0 * FLAP / 15.0);
            for (y, z) in [(0.0, 0.0), (1.0, 1.0)] {
                // The plate's middle, not its top or bottom corner: a plate
                // with any thickness swings those a hair either side of
                // the hinge as it turns, which is a plate and not a wing
                // coming loose.
                let shoulder = posed_local(arm, [inner, 0.5, z], angle, 0.0, 0.0);
                assert!(
                    (shoulder.x - hinge * SCALE).abs() < 0.01,
                    "the {} left its shoulder: {:.3} against {:.3}",
                    arm.name,
                    shoulder.x,
                    hinge * SCALE
                );
                // The arm's outer edge and the hand's inner edge, at the
                // same corner of the plate, stay within a seam of each
                // other.
                let wrist = posed_local(arm, [1.0 - inner, y, 0.5], angle, 0.0, 0.0);
                let hand_inner = posed_local(hand, [inner, y, 0.5], angle, 0.0, 0.0);
                let apart = Vec3::new(wrist.x - hand_inner.x, wrist.y - hand_inner.y, 0.0).length();
                assert!(apart < 0.01, "the {} came off its wing by {apart:.3} at {angle:.2}", hand.name);
            }
        }
    }
}

// ---- what a field full of animals costs to draw ----
//
// Run with:
// cargo test -p primitive_client --release --lib -- --ignored --nocapture a_field_of_a_hundred_and_twenty
#[test]
#[ignore = "a measurement, not an assertion"]
fn a_field_of_a_hundred_and_twenty_animals_costs_this_much_to_build() {
    // **Measured, not guessed.** `build` runs once a frame for every
    // animal on screen -- it is the CPU half of drawing them, the
    // other half being whatever the vertices cost to upload and
    // shade -- and `primitive_shared::animals::MAX_ANIMALS` is a
    // hundred and twenty, so that is the worst a frame can ask of
    // it. Comparing this number against a future change is the
    // whole point of writing it down: "should be faster" is not a
    // measurement, and this is the fixture that makes it one.
    let layers = FaceLayers::empty_for_test();
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    const ANIMALS: usize = 120;
    const ROUNDS: usize = 20;
    let mut total_vertices = 0usize;
    let mut best = f64::MAX;
    for _ in 0..ROUNDS {
        vertices.clear();
        indices.clear();
        let started = std::time::Instant::now();
        for i in 0..ANIMALS {
            let species = Species::ALL[i % Species::ALL.len()];
            build(
                species,
                Vec3::new((i % 20) as f32, 0.0, (i / 20) as f32),
                i as f32 * 0.3,
                Motion { walked: i as f32 * 2.0, speed: 4.0, ..Default::default() },
                &layers,
                (15, 0),
                &mut vertices,
                &mut indices,
            );
        }
        best = best.min(started.elapsed().as_secs_f64() * 1000.0 / ANIMALS as f64);
        total_vertices = vertices.len();
    }
    println!(
        "build: {best:.4} ms/animal over {ANIMALS} animals ({} vertices/animal, \
         {:.3} ms for the whole field)",
        total_vertices / ANIMALS,
        best * ANIMALS as f64,
    );
}

/// "Лошадь дрожит": the eye on a horse is on the predicted saddle, which
/// does not bob, so the horse under it may not either -- or it bobs and
/// rocks in the frame. Galloping, leaning into a bend, through a whole
/// stride: the body -- the biggest box, the one the saddle is on -- stays
/// where it is under its own rider (`Motion::steady`), and moves under
/// anybody else's.
#[test]
fn a_galloping_horse_under_its_own_rider_holds_its_back_still_through_the_stride() {
    let drawn = |steady: bool, walked: f32| {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        let motion = Motion {
            speed: primitive_shared::horse::GALLOP,
            walked,
            gait: Some(2.0),
            turning: 1.0,
            lean: Some(0.15),
            steady,
            ..Default::default()
        };
        build(Species::Horse, TEST_CENTRE, 0.0, motion, &FaceLayers::empty_for_test(), (15, 0), &mut vertices, &mut indices);
        vertices.iter().map(|v| Vec3::from_array(v.position)).collect::<Vec<_>>()
    };
    // The body: of the boxes, twenty-four corners each, the one with the
    // most room in it.
    let room = |corners: &[Vec3]| {
        let (low, high) = corners.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), &c| (l.min(c), h.max(c)));
        let size = high - low;
        size.x * size.y * size.z
    };
    let at_rest = drawn(true, 0.0);
    let body = (0..at_rest.len() / 24)
        .max_by(|&a, &b| room(&at_rest[a * 24..a * 24 + 24]).total_cmp(&room(&at_rest[b * 24..b * 24 + 24])))
        .expect("no boxes");
    let furthest = |steady: bool| {
        let rest = drawn(steady, 0.0);
        (1..24)
            .map(|i| {
                let now = drawn(steady, i as f32 * 0.1);
                assert_eq!(now.len(), rest.len(), "the horse grew boxes through a stride");
                (0..24).map(|k| (now[body * 24 + k] - rest[body * 24 + k]).length()).fold(0.0f32, f32::max)
            })
            .fold(0.0f32, f32::max)
    };
    let ridden = furthest(true);
    let led = furthest(false);
    assert!(ridden < 1e-4, "the body under its own rider moved {ridden} through a stride");
    assert!(led > 0.02, "the gallop no longer moves anybody else's horse ({led}): the test measures nothing");
}

/// **Tack shrinks with the horse it is on.** A tame foal wears a halter
/// (`horse::TACK_HALTER`), and a horse is saddled as soon as it is no longer
/// young while it is still drawn a little small; the straps were drawn at a
/// grown horse's size and place, and hung in the air round a foal's head and
/// over a half-grown back. The tack's middle sits at the same share of the
/// body's height at every age.
#[test]
fn the_tack_on_a_horse_not_yet_full_grown_sits_on_it_and_not_in_the_air_round_it() {
    let layers = FaceLayers::empty_for_test();
    // Where the tack's middle is, as a share of the body's height from its feet.
    let seat = |youth: f32, tack: u8| {
        let draw = |tack: u8| {
            let (mut v, mut i) = (Vec::new(), Vec::new());
            let motion = Motion { tack, youth, ..Motion::default() };
            build(Species::Horse, Vec3::ZERO, 0.0, motion, &layers, (15, 0), &mut v, &mut i);
            v
        };
        let bare = draw(0);
        let worn = draw(tack);
        let span = |v: &[crate::engine::mesh::Vertex]| {
            v.iter().fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(x.position[1]), hi.max(x.position[1])))
        };
        let (low, high) = span(&bare);
        let (tack_low, tack_high) = span(&worn[bare.len()..]);
        ((tack_low + tack_high) * 0.5 - low) / (high - low)
    };
    for (tack, name) in [(primitive_shared::horse::TACK_HALTER, "halter"), (primitive_shared::horse::TACK_SADDLE, "saddle")] {
        let grown = seat(0.0, tack);
        for youth in [0.25, 0.6] {
            let young = seat(youth, tack);
            assert!((young - grown).abs() < 0.05, "a {name} at youth {youth} sits at {young:.3} of the body, a grown horse's at {grown:.3}");
        }
    }
}

/// **A carcass lies on its torso, and nothing of it goes under the floor**,
/// for every species at every cut, and a skeleton on its spine.
///
/// "Туши висят над землёй также как на столе мясника": a fox on the butcher's
/// table floated with a dark gap under its flank and its white cheek on the
/// wood. The carcass was put down by its lowest point, and on most animals
/// that is a part a texel or two wider than the flank -- a cheek, an ear, a
/// haunch, an antler, a ruff -- which held the whole body up off the ground
/// (`fallen_pose`). Measured on the faces as `build_fallen` emits them, part
/// by part, so a part cut in one place and drawn uncut in another is caught.
#[test]
fn every_carcass_lies_on_its_torso_and_nothing_goes_under_the_floor() {
    const SIXTEENTH: f32 = 1.0 / 16.0;
    for &species in Species::ALL.iter().filter(|s| s.carcass().is_some()) {
        for stage in 0..species.butchering().len() {
            let (mut v, mut i) = (Vec::new(), Vec::new());
            build_fallen(species, Vec3::ZERO, 0.0, stage, &FaceLayers::empty_for_test(), (15, 0), &mut v, &mut i);
            let drawn = laid_parts(species, stage);
            assert_eq!(v.len(), drawn.len() * 24, "a {} carcass is not six quads a part", species.name());
            let (floor, _) = range_of(&v, 1);
            assert!(floor >= 0.0, "a {} carcass at cut {stage} reaches {floor:.4} under its floor", species.name());
            let torso = drawn
                .iter()
                .enumerate()
                .filter(|(_, part)| is_torso(species, part))
                .map(|(index, _)| range_of(&v[index * 24..index * 24 + 24], 1).0)
                .fold(f32::MAX, f32::min);
            assert!(torso < f32::MAX, "a {} carcass has no torso to lie on", species.name());
            assert!(
                torso <= SIXTEENTH,
                "a {} carcass at cut {stage} holds its torso {:.2} sixteenths over the floor",
                species.name(),
                torso / SIXTEENTH
            );
        }
        // ...and the skeleton it rots into lies on its spine.
        let (mut v, mut i) = (Vec::new(), Vec::new());
        build_bones(species, Vec3::ZERO, 0.0, &FaceLayers::empty_for_test(), (15, 0), &mut v, &mut i);
        let bones = skeleton_parts(species);
        assert_eq!(v.len(), bones.len() * 24);
        assert!(range_of(&v, 1).0 >= 0.0, "a {} skeleton reaches under its floor", species.name());
        let spine = bones
            .iter()
            .enumerate()
            .filter(|(_, bone)| bone.name.starts_with("vertebra"))
            .map(|(index, _)| range_of(&v[index * 24..index * 24 + 24], 1).0)
            .fold(f32::MAX, f32::min);
        assert!(spine <= SIXTEENTH, "a {} skeleton holds its spine {:.2} sixteenths over the floor", species.name(), spine / SIXTEENTH);
    }
}


/// The boxes `primitive_shared::flesh` should hold for `species`, from the
/// model as it stands: every part drawn standing (`Gait::shown`), in the
/// shared frame -- `(along, up, across)`, along toward the head, which is
/// the model's -z (`posed_quads` turns `-z` to the facing) -- less any box
/// wholly inside another, which no flight could meet first. `aloft` is the
/// parts drawn on the wing instead: a bird's spread wings for its folded
/// ones.
fn flesh_of(species: Species, aloft: bool) -> Vec<(primitive_shared::flesh::Lump, &'static str)> {
    use primitive_shared::flesh::Lump;
    let lumps: Vec<_> = parts(species)
        .iter()
        .filter(|part| part.gait.shown(aloft))
        .map(|part| {
            // `0.0 -` rather than `-`, so a part on the middle line is
            // written `0.0` and not `-0.0`.
            let lump = Lump {
                at: [0.0 - part.at[2], part.at[1], part.at[0]],
                half: [part.size[2] * 0.5, part.size[1] * 0.5, part.size[0] * 0.5],
            };
            (lump, part.name)
        })
        .collect();
    let inside = |a: &Lump, b: &Lump| {
        (0..3).all(|i| a.at[i] - a.half[i] >= b.at[i] - b.half[i] - 1e-4 && a.at[i] + a.half[i] <= b.at[i] + b.half[i] + 1e-4)
    };
    lumps
        .iter()
        .enumerate()
        .filter(|&(i, (a, _))| {
            !lumps.iter().enumerate().any(|(j, (b, _))| j != i && inside(a, b) && (!inside(b, a) || j < i))
        })
        .map(|(_, &lump)| lump)
        .collect()
}

/// `flesh_lumps.rs` as `flesh_of` would write it.
fn flesh_table() -> String {
    let mut text = String::from(
        "//! **Written by a test: do not edit.** The boxes of every animal's drawn\n\
         //! model, standing, that an arrow can go into -- see `flesh` for why, and\n\
         //! `animal_model::the_shared_flesh_is_the_model_that_is_drawn` for how it\n\
         //! is kept. Change a `.bbmodel` and that test fails; run it again with\n\
         //! `FLESH_LUMPS_BLESS=1` and this file is the new model.\n\
         //!\n\
         //! One row a species, in `Species::ALL`'s order; sixteenths, as\n\
         //! `(along, up, across)` about the animal's middle.\n\n\
         // A part that stands 3.14 sixteenths up is not pi.\n\
         #![allow(clippy::approx_constant)]\n\n\
         use super::Lump;\n\n\
         const fn l(at: [f32; 3], half: [f32; 3]) -> Lump {\n    Lump { at, half }\n}\n\n\
         pub(super) const LUMPS: &[&[Lump]] = &[\n",
    );
    for &species in Species::ALL {
        text.push_str(&format!("    // {}\n    &[\n", species.name()));
        for (lump, name) in flesh_of(species, false) {
            text.push_str(&format!("        l({:?}, {:?}), // {name}\n", lump.at, lump.half));
        }
        text.push_str("    ],\n");
    }
    text.push_str("];\n\n/// On the wing, where that is another shape (`flesh::lumps_aloft`): empty\n/// for every species that is the same in the air.\npub(super) const LUMPS_ALOFT: &[&[Lump]] = &[\n");
    for &species in Species::ALL {
        let aloft = flesh_of(species, true);
        text.push_str(&format!("    // {}\n    &[\n", species.name()));
        if aloft != flesh_of(species, false) {
            for (lump, name) in aloft {
                text.push_str(&format!("        l({:?}, {:?}), // {name}\n", lump.at, lump.half));
            }
        }
        text.push_str("    ],\n");
    }
    text.push_str("];\n\n/// `fallen_pose`'s shift, whole and with one cut made, in sixteenths.\npub const LYING: &[[[f32; 3]; 2]] = &[\n");
    for &species in Species::ALL {
        let shift = |stage| {
            let s = fallen_pose(species, stage).shift / SCALE;
            // To a thousandth of a sixteenth, so the table does not carry
            // the last bit of a float's arithmetic.
            let r = |v: f32| (v * 1000.0).round() / 1000.0 + 0.0;
            [r(s.x), r(s.y), r(s.z)]
        };
        text.push_str(&format!("    [{:?}, {:?}], // {}\n", shift(0), shift(1), species.name()));
    }
    text.push_str("];\n");
    text
}

/// **An arrow in a living animal is in the same place on its carcass.** The
/// server lays the arrows into the carcass with `flesh::in_carcass`, which
/// does `build_fallen`'s arithmetic on the table's shift; here every part's
/// middle, put through it, has to land on the middle of that part as the
/// carcass draws it -- along every quarter it can lie on.
#[test]
fn the_shared_carcass_lies_where_it_is_drawn() {
    for &species in Species::ALL.iter().filter(|s| s.carcass().is_some()) {
        let laid = laid_parts(species, 0);
        for quarter in 0..4u8 {
            let cell = (10, 40, -7);
            let ground = Vec3::new(cell.0 as f32 + 0.5, cell.1 as f32, cell.2 as f32 + 0.5);
            let (mut v, mut i) = (Vec::new(), Vec::new());
            build_fallen(species, ground, primitive_shared::carcass::lie_yaw(quarter), 0, &FaceLayers::empty_for_test(), (15, 0), &mut v, &mut i);
            for (index, part) in laid.iter().enumerate() {
                // A part cut under the torso is not where it was.
                let whole = parts(species).iter().any(|p| p.name == part.name && p.at == part.at && p.size == part.size);
                if !whole {
                    continue;
                }
                let drawn = v[index * 24..index * 24 + 24].iter().map(|v| Vec3::from_array(v.position)).sum::<Vec3>() / 24.0;
                let offset = (-part.at[2] * SCALE, part.at[1] * SCALE, part.at[0] * SCALE);
                let Some((at, _)) = primitive_shared::flesh::in_carcass(species, 0, offset, (1.0, 0.0, 0.0), cell, quarter) else {
                    continue;
                };
                let off = (Vec3::new(at.0 as f32, at.1 as f32, at.2 as f32) - drawn).length();
                assert!(
                    off < 0.01,
                    "a {}'s {} lies {off:.3} from where its carcass draws it, lying along {quarter}",
                    species.name(),
                    part.name
                );
            }
        }
    }
}

/// **The body an arrow goes into is the animal that is drawn.** The server
/// stops an arrow on `primitive_shared::flesh`, a table of boxes it cannot
/// read from the models itself; this is what keeps the table the model.
/// When it fails, a model was changed: `FLESH_LUMPS_BLESS=1` rewrites the
/// table from the models, and the diff is the change.
#[test]
fn the_shared_flesh_is_the_model_that_is_drawn() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../primitive_shared/src/creatures/flesh_lumps.rs");
    let want = flesh_table();
    let have = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    if have != want {
        if std::env::var_os("FLESH_LUMPS_BLESS").is_some() {
            std::fs::write(&path, &want).expect("write flesh_lumps.rs");
            return;
        }
        panic!("the arrows' body table is not the models: run this test with FLESH_LUMPS_BLESS=1 and read the diff");
    }
    // And the table is read the way it was written: in `Species::ALL`'s
    // order, every species with a body.
    for &species in Species::ALL {
        let lumps = primitive_shared::flesh::lumps(species).expect("a species with no body in the table");
        assert_eq!(lumps.len(), flesh_of(species, false).len(), "{}", species.name());
    }
}

/// Shots at `species` standing at the origin facing `yaw`, from sixteen
/// sides at three heights, aimed through a grid of points across its hit
/// box: how many met it, how many of those met it where nothing is drawn
/// (`in_air`), and how many went in rather than glancing along a face: a
/// hundredth of a block past where it met, inside a drawn part (`went_in`).
fn arrows_into(species: Species, meets: impl Fn((f64, f64, f64), (f64, f64, f64)) -> Option<f32>, yaw: f32) -> (usize, usize, usize) {
    let (across, up, along) = species.half_extents();
    let drawn: Vec<_> = parts(species).iter().filter(|part| part.gait.shown(false)).collect();
    // A local point (along, up, across), in blocks, to the world and back to
    // the model's sixteenths.
    let world = |l: (f64, f64, f64)| {
        let (sin, cos) = (f64::from(yaw).sin(), f64::from(yaw).cos());
        (l.0 * cos - l.2 * sin, l.1, l.0 * sin + l.2 * cos)
    };
    let model = |w: (f64, f64, f64)| {
        let (sin, cos) = (f64::from(-yaw).sin(), f64::from(-yaw).cos());
        let (along, up, across) = (w.0 * cos - w.2 * sin, w.1, w.0 * sin + w.2 * cos);
        [across / f64::from(SCALE), up / f64::from(SCALE), -along / f64::from(SCALE)]
    };
    // How far outside the nearest drawn part a point is, in sixteenths.
    let outside = |p: [f64; 3]| {
        drawn
            .iter()
            .map(|part| {
                (0..3)
                    .map(|i| ((p[i] - f64::from(part.at[i])).abs() - f64::from(part.size[i]) * 0.5).max(0.0))
                    .fold(0.0, f64::max)
            })
            .fold(f64::INFINITY, f64::min)
    };
    let (mut met, mut in_air, mut went_in) = (0, 0, 0);
    for side in 0..16 {
        for rise in [-0.35f64, 0.0, 0.35] {
            let turn = f64::from(side) * std::f64::consts::TAU / 16.0;
            let dir = (turn.cos() * (1.0 - rise * rise).sqrt(), rise, turn.sin() * (1.0 - rise * rise).sqrt());
            for a in -3..=3 {
                for u in -3..=3 {
                    for c in -1..=1 {
                        let aim = world((
                            f64::from(along) * f64::from(a) / 3.5,
                            f64::from(up) * f64::from(u) / 3.5,
                            f64::from(across) * f64::from(c) / 1.5,
                        ));
                        let from = (aim.0 - dir.0 * 4.0, aim.1 - dir.1 * 4.0, aim.2 - dir.2 * 4.0);
                        let to = (aim.0 + dir.0 * 4.0, aim.1 + dir.1 * 4.0, aim.2 + dir.2 * 4.0);
                        let Some(t) = meets(from, to) else { continue };
                        met += 1;
                        let t = f64::from(t);
                        let at = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t, from.2 + (to.2 - from.2) * t);
                        if outside(model(at)) > 0.05 {
                            in_air += 1;
                        }
                        // Not the whole bite: that goes through a hare's ear and
                        // out of the far side, which is an arrow through it and
                        // not one in the air. A hundredth of a block past where
                        // it met says it met a face going in.
                        let past = (at.0 + dir.0 * 0.01, at.1 + dir.1 * 0.01, at.2 + dir.2 * 0.01);
                        if outside(model(past)) == 0.0 {
                            went_in += 1;
                        }
                    }
                }
            }
        }
    }
    (met, in_air, went_in)
}

/// **An arrow stops on the animal, not in the air beside it.** «Стрелы
/// висят в воздухе»: tested against the hit box, almost every shot that met
/// a deer met it where nothing is drawn -- over its back, under its belly,
/// behind its tail -- and the arrow stayed there, riding along beside it.
/// Measured by this test against the hit box before the body existed: of
/// 7056 shots that met a deer, 7028 stopped in the air (an elk 7003, a
/// hare 6573, an adder, the best of them, 3844). Against the body every one
/// meets a drawn part, and the point goes in.
#[test]
fn an_arrow_into_an_animal_stops_on_the_model_that_is_drawn_and_not_in_the_air_round_it() {
    let yaw = 0.7;
    for &species in Species::ALL {
        let half = species.half_extents();
        let (met, in_air, went_in) = arrows_into(
            species,
            |from, to| primitive_shared::flesh::meets(species, from, to, (0.0, 0.0, 0.0), yaw, half),
            yaw,
        );
        assert!(met > 0, "no shot met a {}", species.name());
        assert_eq!(in_air, 0, "{} of {met} arrows stopped in the air round a {}", in_air, species.name());
        // A shot along a face only grazes it, and a fin or a wing is a face
        // with no thickness to go into (a herring's fins are a twentieth of
        // its shots); anything else goes in.
        assert!(
            went_in * 100 >= met * 90,
            "only {went_in} of {met} arrows into a {} went into it",
            species.name()
        );
    }
}

/// The rigid placement an arrow in an animal had before it was put on the
/// part it is in: the point turned with the facing about the middle, as the
/// server keeps it (`arrows::Where::InAnimal`).
fn rigidly(offset: [f32; 3], yaw: f32) -> Vec3 {
    let (sin, cos) = yaw.sin_cos();
    Vec3::new(offset[0] * cos - offset[2] * sin, offset[1], offset[0] * sin + offset[2] * cos)
}

/// **An arrow in an animal is on the part it is in, in every pose the
/// client draws.** «Стрелы попадая в животное могут висеть в воздухе.» An
/// arrow in the middle of every box of every animal, put on the model
/// standing, walking mid-stride, head down to the grass, lying, half way
/// through its death fall and fallen: its point inside a drawn box each
/// time. Standing, it is exactly where the server's rigid turn puts it, so
/// the two frames agree; in every other pose that rigid turn is what left
/// arrows in the air (counted here, and asserted to be most of them in the
/// grazing head, so the test would notice if it stopped measuring anything).
#[test]
fn an_arrow_in_an_animal_rides_the_part_it_is_in_through_every_pose() {
    let yaw = 0.7;
    let mut rigid_off = 0;
    let mut grazing_heads = (0, 0);
    for &species in Species::ALL {
        let Some(lumps) = primitive_shared::flesh::lumps(species) else { continue };
        let poses = [
            ("standing", Motion::default()),
            ("walking", Motion { walked: 0.4, speed: species.walk_speed(), ..Motion::default() }),
            ("grazing", Motion { head: head_carried(primitive_shared::protocol::Attitude::Feeding), ..Motion::default() }),
            ("lying", Motion { lie: 1.0, ..Motion::default() }),
            ("half fallen", Motion { fallen: 0.5, ..Motion::default() }),
            ("fallen", Motion { fallen: 1.0, ..Motion::default() }),
        ];
        for (name, motion) in poses {
            let boxes = drawn_boxes(parts(species), species, yaw, motion);
            let outside = |p: Vec3| boxes.iter().map(|b| outside_box(b, p)).fold(f32::INFINITY, f32::min);
            for lump in lumps {
                let offset = lump.at.map(|v| v / 16.0);
                let (tip, shaft) = arrow_in_drawn(parts(species), species, yaw, motion, offset, [0.0, 0.0, -1.0])
                    .unwrap_or_else(|| panic!("a {} {name} has nothing to put an arrow on", species.name()));
                assert!(
                    outside(tip) < 0.01,
                    "an arrow in a {} {name} at {offset:?} is drawn {:.3} off its body",
                    species.name(),
                    outside(tip)
                );
                assert!((shaft.length() - 1.0).abs() < 1e-3, "a shaft of length {}", shaft.length());
                if name == "standing" {
                    let rigid = rigidly(offset, yaw);
                    assert!(
                        tip.distance(rigid) < 0.02,
                        "a standing {}'s arrow is at {tip} on the model and {rigid} by the server's turn",
                        species.name()
                    );
                } else if outside(rigidly(offset, yaw)) > 1.0 / 16.0 {
                    rigid_off += 1;
                }
                let head = parts(species).iter().any(|p| {
                    p.gait == Gait::Head
                        && (0..3).all(|i| {
                            let model = [offset[2], offset[1], -offset[0]][i] / SCALE;
                            (model - p.at[i]).abs() <= p.size[i] * 0.5
                        })
                });
                if name == "grazing" && head {
                    grazing_heads.0 += 1;
                    if outside(rigidly(offset, yaw)) > 1.0 / 16.0 {
                        grazing_heads.1 += 1;
                    }
                }
            }
        }
    }
    println!("[stuck arrows] placed rigidly, {rigid_off} arrows were off the body; in grazing heads {} of {}", grazing_heads.1, grazing_heads.0);
    assert!(
        grazing_heads.1 * 2 > grazing_heads.0,
        "the rigid turn left only {} of {} arrows in grazing heads off the body: this test no longer measures the pose",
        grazing_heads.1,
        grazing_heads.0
    );
}
