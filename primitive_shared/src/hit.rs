//! Where on a body a blow or an arrow lands.
//!
//! ## Why the place is geometry now and not a roll
//!
//! A blow used to land on a part picked by a dice roll weighted by what
//! struck (`injury::Reach`): a boar low, a bear high, a person anywhere.
//! That is still how an *animal's* blow on a person lands -- an animal has
//! no crosshair, and the roll is a fair picture of where its teeth go. A
//! person's blow has a crosshair, and a roll threw away the one decision
//! the crosshair was making. Aiming at a deer's legs to stop it running,
//! at a man's head to stop him swinging, is a decision only if the aim is
//! where the blow goes.
//!
//! ## Who decides
//!
//! **The server, against its own copy of the target.** The client says
//! which way it was looking when the blow landed (a direction, no point
//! and no part); the server casts that ray from its own copy of the
//! striker's eye at its own copy of the target's box and names the part.
//! A client that lies about the direction is aiming, which a client can
//! always do; it cannot claim a head the ray did not reach.
//!
//! If the ray misses the server's box -- the two sides' positions are a
//! few tens of milliseconds apart, and a blow the client saw land is a
//! blow the server already judged in reach -- the part is the point of
//! the box nearest the ray, so a blow at the head of a target that had
//! just stepped is still a blow at the head.
//!
//! ## The interface the animal models answer
//!
//! [`animal_part`] reads a point in an animal's own frame against its
//! shared box (`Species::half_extents`) and says which part is there. It
//! is the one function the combat code asks, and it knows nothing about
//! the drawn model on purpose: the models are being rebuilt (voxel by
//! voxel, elsewhere), and a part map read off the model would have to be
//! rebuilt with them. A model that wants a finer answer -- a longer neck,
//! a head held low -- replaces the body of this function and nothing that
//! calls it changes.

use crate::animals::Species;
use crate::geometry::{PLAYER_HALF_WIDTH, PLAYER_HEIGHT};
use crate::injury::Part;

/// Above this height off the feet a person is struck in the head.
///
/// The top thirty-five hundredths of a block of a body one point eight
/// tall: the eye is at 1.62 (`geometry::EYE_HEIGHT`), and the head is the
/// eye and a little either side of it.
pub const HEAD_FROM: f32 = 1.45;
/// Below this, the legs: the hips are a little under half the height.
pub const LEGS_BELOW: f32 = 0.8;
/// Further than this from the middle, to the side, between the hips and
/// the neck, is an arm. The body's box is six tenths wide; the trunk is
/// the middle three tenths and each arm the outer part either side of it.
pub const ARMS_FROM: f32 = 0.15;

/// A person's part at a point given in their own frame: `right` to their
/// right, `up` from their feet, `ahead` in front of them -- in blocks.
///
/// `ahead` is not asked: a blow on a chest and on a back is a blow on the
/// trunk, and which side it came from is `in_front`'s question.
pub fn person_part(right: f32, up: f32) -> Part {
    if !right.is_finite() || !up.is_finite() {
        return Part::Torso;
    }
    if up >= HEAD_FROM {
        Part::Head
    } else if up < LEGS_BELOW {
        if right >= 0.0 {
            Part::RightLeg
        } else {
            Part::LeftLeg
        }
    } else if right >= ARMS_FROM {
        Part::RightArm
    } else if right <= -ARMS_FROM {
        Part::LeftArm
    } else {
        Part::Torso
    }
}

/// A person's right, in the world, for a body facing `yaw`.
///
/// `Camera::right_horizontal`'s: forward is (cos, sin) on (x, z), and the
/// right hand is forward crossed with up.
#[inline]
pub fn right_of(yaw: f32) -> (f32, f32) {
    let (sin, cos) = yaw.sin_cos();
    (-sin, cos)
}

/// Where a ray from `eye` along `dir` meets a person standing at `feet`
/// and facing `yaw` -- the part, by the rules at the top of this file.
///
/// `dir` need not be normalised. A nonsense ray is the trunk, which is
/// the one part every blow can reach.
pub fn person_part_along(eye: (f64, f64, f64), dir: (f32, f32, f32), feet: (f64, f64, f64), yaw: f32) -> Part {
    let half = (PLAYER_HALF_WIDTH, PLAYER_HEIGHT * 0.5, PLAYER_HALF_WIDTH);
    let centre = (feet.0, feet.1 + f64::from(half.1), feet.2);
    let Some(point) = nearest_on_box(eye, dir, centre, half) else {
        return Part::Torso;
    };
    let (rx, rz) = right_of(yaw);
    let right = point.0 * rx + point.2 * rz;
    person_part(right, point.1 + half.1)
}

/// An animal's part at a point in its own frame: `along` towards its nose,
/// `up` from its middle, `across` to its right -- in blocks, at its size.
///
/// **What the shared box is divided into**, as fractions of its half-extents:
///
/// * the front fifth, above the lowest quarter: the **head** (and the neck
///   it is on -- a spear in the neck is a spear in the head, for what it
///   does);
/// * the bottom third: the **legs**, the front pair as `LeftArm` and
///   `RightArm` -- an animal's forelegs are what it strikes and turns with,
///   the same work a person's arms do -- and the hind pair as the legs;
/// * everything else: the **body**.
///
/// A fish has no legs, so the bottom of a fish is its body.
pub fn animal_part(species: Species, half: (f32, f32, f32), along: f32, up: f32, across: f32) -> Part {
    let (half_across, half_up, half_along) = half;
    if !(along.is_finite() && up.is_finite() && across.is_finite()) || half_along <= 0.0 || half_up <= 0.0 {
        return Part::Torso;
    }
    let a = along / half_along;
    let u = up / half_up;
    let _ = half_across;
    if a > 0.6 && u > -0.25 {
        return Part::Head;
    }
    if u < -0.33 && has_legs(species) {
        return match (a >= 0.0, across >= 0.0) {
            (true, true) => Part::RightArm,
            (true, false) => Part::LeftArm,
            (false, true) => Part::RightLeg,
            (false, false) => Part::LeftLeg,
        };
    }
    Part::Torso
}

/// Whether a species stands on legs a blow can reach.
pub fn has_legs(species: Species) -> bool {
    !matches!(
        species,
        Species::Fish | Species::Cod | Species::Trout | Species::Pike | Species::Herring
    )
}

/// Where a ray from `eye` along `dir` meets an animal whose middle is at
/// `centre`, facing `yaw`, with the half-extents `half` (`Species::half_extents`,
/// at its size) -- the part.
pub fn animal_part_along(
    species: Species,
    eye: (f64, f64, f64),
    dir: (f32, f32, f32),
    centre: (f64, f64, f64),
    yaw: f32,
    half: (f32, f32, f32),
) -> Part {
    // Into the animal's frame, as `Animals::distance_to_box` and the
    // client's aim both turn it: by minus its yaw, so its nose is +x and
    // its right +z.
    let (sin, cos) = (-yaw).sin_cos();
    let turn = |x: f32, z: f32| (x * cos - z * sin, x * sin + z * cos);
    let offset = ((eye.0 - centre.0) as f32, (eye.1 - centre.1) as f32, (eye.2 - centre.2) as f32);
    let (ex, ez) = turn(offset.0, offset.2);
    let (dx, dz) = turn(dir.0, dir.2);
    let (half_across, half_up, half_along) = half;
    let Some(point) = nearest_on_box(
        (f64::from(ex), f64::from(offset.1), f64::from(ez)),
        (dx, dir.1, dz),
        (0.0, 0.0, 0.0),
        (half_along, half_up, half_across),
    ) else {
        return Part::Torso;
    };
    animal_part(species, half, point.0, point.1, point.2)
}

/// Where an arrow at `point` (world) is on an animal, by the same division.
pub fn animal_part_at(species: Species, point: (f64, f64, f64), centre: (f64, f64, f64), yaw: f32, half: (f32, f32, f32)) -> Part {
    let (sin, cos) = (-yaw).sin_cos();
    let (x, y, z) = ((point.0 - centre.0) as f32, (point.1 - centre.1) as f32, (point.2 - centre.2) as f32);
    animal_part(species, half, x * cos - z * sin, y, x * sin + z * cos)
}

/// Where an arrow at `point` (world) is on a person standing at `feet`.
pub fn person_part_at(point: (f64, f64, f64), feet: (f64, f64, f64), yaw: f32) -> Part {
    let (rx, rz) = right_of(yaw);
    let (x, y, z) = ((point.0 - feet.0) as f32, (point.1 - feet.1) as f32, (point.2 - feet.2) as f32);
    person_part(x * rx + z * rz, y)
}

/// Whether `from` is in front of somebody at `at` facing `yaw`, inside a
/// cone whose half-angle has the cosine `arc_cos`. Level: a blow from a
/// boar under the rim of a shield is still in front of it.
pub fn in_front(yaw: f32, at: (f64, f64, f64), from: (f64, f64, f64), arc_cos: f32) -> bool {
    let (dx, dz) = ((from.0 - at.0) as f32, (from.2 - at.2) as f32);
    let flat = (dx * dx + dz * dz).sqrt();
    if !flat.is_finite() || flat < 1e-4 {
        // Standing inside each other: in front, the answer that does not
        // let a wolf bite through a shield by getting close enough.
        return true;
    }
    let (sin, cos) = yaw.sin_cos();
    (dx * cos + dz * sin) / flat >= arc_cos
}

/// The point of a box nearest a ray, as an offset from the box's centre.
///
/// Where the ray goes through the box, the point where it enters; where
/// it passes by, the point of the box closest to its closest approach.
/// `None` only for a ray with no direction.
fn nearest_on_box(
    origin: (f64, f64, f64),
    dir: (f32, f32, f32),
    centre: (f64, f64, f64),
    half: (f32, f32, f32),
) -> Option<(f32, f32, f32)> {
    let length = (dir.0 * dir.0 + dir.1 * dir.1 + dir.2 * dir.2).sqrt();
    if !length.is_finite() || length < 1e-6 {
        return None;
    }
    let d = [dir.0 / length, dir.1 / length, dir.2 / length];
    let o = [(origin.0 - centre.0) as f32, (origin.1 - centre.1) as f32, (origin.2 - centre.2) as f32];
    let h = [half.0, half.1, half.2];
    // Slab test: through the box?
    let mut enter = 0.0f32;
    let mut leave = f32::INFINITY;
    let mut through = true;
    for axis in 0..3 {
        if d[axis].abs() < 1e-9 {
            if o[axis].abs() > h[axis] {
                through = false;
                break;
            }
            continue;
        }
        let (mut near, mut far) = ((-h[axis] - o[axis]) / d[axis], (h[axis] - o[axis]) / d[axis]);
        if near > far {
            std::mem::swap(&mut near, &mut far);
        }
        enter = enter.max(near);
        leave = leave.min(far);
        if enter > leave {
            through = false;
            break;
        }
    }
    let clamp = |p: [f32; 3]| (p[0].clamp(-h[0], h[0]), p[1].clamp(-h[1], h[1]), p[2].clamp(-h[2], h[2]));
    if through {
        let t = enter.max(0.0);
        return Some(clamp([o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t]));
    }
    // Past it: the ray's closest approach to the centre, pulled onto the box.
    let t = (-(o[0] * d[0] + o[1] * d[1] + o[2] * d[2])).max(0.0);
    Some(clamp([o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEET: (f64, f64, f64) = (10.0, 40.0, 10.0);

    /// An eye three blocks in front of somebody facing +x, looking at a
    /// height `h` of them, at `side` to their right.
    fn at_height(h: f32, side: f32) -> Part {
        // They face -x, towards the striker at +x.
        let yaw = std::f32::consts::PI;
        let eye = (FEET.0 + 3.0, FEET.1 + f64::from(h), FEET.2 - f64::from(side));
        // Their right, facing -x, is -z; so a point `side` to their right
        // is at z - side, and the ray goes straight along -x.
        person_part_along(eye, (-1.0, 0.0, 0.0), FEET, yaw)
    }

    #[test]
    fn a_blow_at_the_head_lands_on_the_head_and_one_at_the_shins_on_a_leg() {
        assert_eq!(at_height(1.6, 0.0), Part::Head);
        assert_eq!(at_height(1.1, 0.0), Part::Torso);
        assert_eq!(at_height(0.4, 0.1), Part::RightLeg);
        assert_eq!(at_height(0.4, -0.1), Part::LeftLeg);
        assert_eq!(at_height(1.1, 0.25), Part::RightArm);
        assert_eq!(at_height(1.1, -0.25), Part::LeftArm);
    }

    #[test]
    fn a_ray_that_just_misses_the_box_still_names_the_part_it_was_aimed_at() {
        // Half a block over the top of the head: the head, not the trunk.
        assert_eq!(at_height(2.3, 0.0), Part::Head);
        // Under the feet, a little to the left.
        assert_eq!(at_height(-0.5, -0.1), Part::LeftLeg);
    }

    #[test]
    fn nonsense_aims_at_the_body() {
        assert_eq!(person_part_along(FEET, (0.0, 0.0, 0.0), FEET, 0.0), Part::Torso);
        assert_eq!(person_part_along(FEET, (f32::NAN, 0.0, 0.0), FEET, 0.0), Part::Torso);
        assert_eq!(person_part(f32::NAN, 1.0), Part::Torso);
    }

    #[test]
    fn a_deer_is_struck_in_the_head_at_its_nose_in_the_legs_underneath_and_in_the_body_between() {
        let deer = Species::Deer;
        let half = deer.half_extents();
        let centre = (0.0, 40.0, 0.0);
        // Facing +x (yaw 0). A hunter to its right side (+z) looking back
        // at it along -z, at various points.
        let look = |along: f32, up: f32| {
            let eye = (f64::from(along), 40.0 + f64::from(up), 4.0);
            animal_part_along(deer, eye, (0.0, 0.0, -1.0), centre, 0.0, half)
        };
        assert_eq!(look(half.2 * 0.9, half.1 * 0.3), Part::Head);
        assert_eq!(look(0.0, 0.0), Part::Torso);
        // Its right side faces the hunter, so the near legs are its right.
        assert_eq!(look(half.2 * 0.5, -half.1 * 0.8), Part::RightArm, "the near foreleg");
        assert_eq!(look(-half.2 * 0.5, -half.1 * 0.8), Part::RightLeg, "the near hind leg");
    }

    #[test]
    fn an_animal_turned_round_is_struck_where_it_now_is() {
        // The same deer facing -x: the hunter's point that was its nose is
        // now its rump.
        let deer = Species::Deer;
        let half = deer.half_extents();
        let eye = (f64::from(half.2 * 0.9), 40.0 + f64::from(half.1 * 0.3), 4.0);
        let facing_away = animal_part_along(deer, eye, (0.0, 0.0, -1.0), (0.0, 40.0, 0.0), std::f32::consts::PI, half);
        assert_eq!(facing_away, Part::Torso);
    }

    #[test]
    fn a_fish_has_no_legs_to_hit() {
        let half = Species::Pike.half_extents();
        assert_eq!(animal_part(Species::Pike, half, 0.0, -half.1 * 0.9, 0.0), Part::Torso);
    }

    #[test]
    fn in_front_is_sixty_degrees_either_side_and_never_behind() {
        let at = (0.0, 0.0, 0.0);
        let arc = crate::arms::GUARD_ARC_COS;
        assert!(in_front(0.0, at, (3.0, 0.0, 0.0), arc));
        assert!(in_front(0.0, at, (3.0, 0.0, 1.5), arc), "a little to the side is still in front");
        assert!(!in_front(0.0, at, (0.0, 0.0, 3.0), arc), "square to the side is round the shield");
        assert!(!in_front(0.0, at, (-3.0, 0.0, 0.0), arc), "behind is behind");
    }
}
