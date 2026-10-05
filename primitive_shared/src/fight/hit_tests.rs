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
