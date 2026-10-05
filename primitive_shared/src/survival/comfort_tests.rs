use super::*;
use crate::types::{BLOCK_AIR, BLOCK_PLANKS, BLOCK_STONE};

fn calm() -> Condition {
    Condition {
        body_c: crate::body::NEUTRAL_C,
        fatigue: 0.0,
        asleep: false,
        grime: 0.0,
        wetness: 0.0,
        bleeding: false,
        smoke: 0.0,
    }
}

/// A 5x5 stone floor at y = 9, plank walls round a 3x3 inside, a plank
/// roof at y = 12, and whatever `inside` puts in the room.
fn hut(roofed: bool, inside: &[((i32, i32, i32), BlockId)]) -> impl Fn(i32, i32, i32) -> Option<BlockId> + '_ {
    move |x, y, z| {
        if let Some(&(_, block)) = inside.iter().find(|(at, _)| *at == (x, y, z)) {
            return Some(block);
        }
        if y < 10 {
            return Some(BLOCK_STONE);
        }
        let wall = (x == -2 || x == 2 || z == -2 || z == 2) && (-2..=2).contains(&x) && (-2..=2).contains(&z);
        if wall && y < 12 {
            return Some(BLOCK_PLANKS);
        }
        if roofed && y == 12 && (-2..=2).contains(&x) && (-2..=2).contains(&z) {
            return Some(BLOCK_PLANKS);
        }
        Some(BLOCK_AIR)
    }
}

#[test]
fn a_roofed_hut_with_a_bed_is_enclosed_and_furnished_and_a_field_is_neither() {
    let bed = [((1, 10, 1), BLOCK_BED)];
    let home = survey(hut(true, &bed), (0, 10, 0));
    assert_eq!(home.enclosure, 1.0, "a shut hut was not enclosed: {home:?}");
    assert!(home.furniture > 0.1, "the bed was not found: {home:?}");
    let open = survey(hut(false, &bed), (0, 10, 0));
    assert_eq!(open.enclosure, 0.0, "walls with no roof were a room: {open:?}");
    assert_eq!(open.furniture, 0.0, "a bed under the sky counted as a home");
}

#[test]
fn a_window_at_sill_height_is_found_and_a_doorway_is_not() {
    let window = [((2, 11, 0), BLOCK_AIR)];
    assert_eq!(survey(hut(true, &window), (0, 10, 0)).windows, 1);
    let door = [((2, 10, 0), BLOCK_AIR), ((2, 11, 0), BLOCK_AIR)];
    assert_eq!(survey(hut(true, &door), (0, 10, 0)).windows, 0);
}

#[test]
fn dung_and_carcasses_near_the_feet_are_filth_and_far_ones_are_not() {
    let near = [((1, 10, 0), BLOCK_DUNG)];
    assert!(survey(hut(false, &near), (0, 10, 0)).filth > 0.1);
    let far = [((NEAR + 2, 10, 0), BLOCK_DUNG)];
    assert_eq!(survey(hut(false, &far), (0, 10, 0)).filth, 0.0);
}

#[test]
fn comfort_is_bounded_whatever_it_is_given() {
    let worst = Condition {
        body_c: -50.0,
        fatigue: 1.0,
        asleep: false,
        grime: 1.0,
        wetness: 1.0,
        bleeding: true,
        smoke: 1.0,
    };
    let filthy = Surroundings { filth: 99.0, ..Default::default() };
    assert_eq!(target(worst, filthy), LOWEST);
    let best = Surroundings { enclosure: 1.0, furniture: 9.0, windows: 9, hearth: true, filth: 0.0, on_mud: false };
    let t = target(calm(), best);
    assert!((LOWEST..=HIGHEST).contains(&t));
    let nan = Condition { body_c: f32::NAN, fatigue: f32::NAN, grime: f32::NAN, wetness: f32::NAN, smoke: f32::NAN, ..calm() };
    assert!(target(nan, best).is_finite());
    for level in [-9.0, LOWEST, 0.0, HIGHEST, 9.0, f32::NAN] {
        let r = recovery(level);
        assert!((SLOWEST_RECOVERY..=FASTEST_RECOVERY).contains(&r), "{level} recovers at {r}");
    }
    assert_eq!(step(0.0, 50.0, 1e9), HIGHEST);
}

#[test]
fn comfort_moves_towards_its_target_smoothly_and_not_at_once() {
    let mut level = 0.0;
    let mut last_jump: f32 = 0.0;
    for _ in 0..20 {
        let next = step(level, HIGHEST, 0.05);
        last_jump = last_jump.max(next - level);
        level = next;
    }
    assert!(level < 0.1, "a second indoors was most of the comfort: {level}");
    assert!(last_jump < 0.01, "one tick moved comfort by {last_jump}");
    for _ in 0..(60 * 20) {
        level = step(level, HIGHEST, 0.05);
    }
    assert!(level > 0.9, "a minute indoors did not settle: {level}");
    // A night in one step lands where the ticks do.
    let ticked = (0..200).fold(0.0, |l, _| step(l, 0.8, 0.1));
    assert!((step(0.0, 0.8, 20.0) - ticked).abs() < 1e-3);
}

#[test]
fn a_furnished_warm_house_beats_a_cold_wet_filthy_field() {
    let house = Surroundings { enclosure: 1.0, furniture: 0.2, windows: 1, hearth: true, filth: 0.0, on_mud: false };
    let field = Surroundings { filth: 0.4, ..Default::default() };
    let cold_wet = Condition { body_c: crate::body::CHILLED, wetness: 1.0, grime: 0.6, ..calm() };
    assert!(recovery(target(calm(), house)) > 1.3);
    assert!(recovery(target(cold_wet, field)) < 0.7);
}

#[test]
fn water_washes_grime_off_faster_than_rain_and_mud_puts_it_on() {
    assert!(step_grime(1.0, 5.0, true, false, false) <= 0.0);
    let rained = step_grime(1.0, 5.0, false, true, false);
    assert!(rained < 1.0 && rained > 0.5);
    assert!(step_grime(0.0, 10.0, false, false, true) > 0.0);
}

#[test]
fn a_body_that_is_due_goes_outside_first_and_indoors_only_when_it_cannot_hold() {
    assert!(!goes_now(0.9, 0.0));
    assert!(goes_now(DUNG_PER_BAR, 0.0));
    assert!(!goes_now(DUNG_PER_BAR, 0.8), "went on the floor the moment it was due");
    assert!(goes_now(DUNG_PER_BAR + DUNG_HELD_INDOORS, 0.8));
}

#[test]
fn a_lean_to_in_a_field_is_shelter_and_a_bed_and_the_field_beside_it_is_neither() {
    use crate::types::{bed_half_of, Facing, BLOCK_LEAN_TO};
    let lean_to = bed_half_of(BLOCK_LEAN_TO, Facing::South, false);
    let field = |x, y, z| {
        Some(if (x, y, z) == (0, 10, 0) {
            lean_to
        } else if y < 10 {
            BLOCK_STONE
        } else {
            BLOCK_AIR
        })
    };
    let inside = survey(field, (0, 10, 0));
    assert_eq!(inside.enclosure, crate::shelter::LEAN_TO_ENCLOSURE, "{inside:?}");
    assert!(inside.furniture > 0.0, "the leaves were not a bed: {inside:?}");
    let beside = survey(field, (1, 10, 1));
    assert_eq!(beside.enclosure, 0.0, "standing beside a lean-to was shelter: {beside:?}");
    let body = Condition { asleep: true, ..calm() };
    assert!(target(body, inside) > target(body, beside) + 0.2, "a night in the leaves was no better than the grass");
    // ...and a house is still better than a heap of leaves.
    let home = survey(hut(true, &[((1, 10, 1), crate::types::BLOCK_BED)]), (0, 10, 0));
    assert!(target(body, home) > target(body, inside));
}

#[test]
fn a_shut_house_with_a_fire_lit_is_home_and_a_cold_one_or_a_lean_to_is_not() {
    use crate::types::{bed_half_of, Facing, BLOCK_CAMPFIRE, BLOCK_CAMPFIRE_LIT, BLOCK_LEAN_TO};
    let lit = [((1, 10, 1), BLOCK_BED), ((-1, 10, -1), BLOCK_CAMPFIRE_LIT)];
    let cold = [((1, 10, 1), BLOCK_BED), ((-1, 10, -1), BLOCK_CAMPFIRE)];
    assert!(rests_at_home(&survey(hut(true, &lit), (0, 10, 0))), "a shut house by a lit fire was not home");
    assert!(!rests_at_home(&survey(hut(true, &cold), (0, 10, 0))), "a house with the fire out was home");
    assert!(!rests_at_home(&survey(hut(false, &lit), (0, 10, 0))), "walls and a fire under the sky were home");
    // A lean-to with a fire at its mouth is the best night on the road,
    // and still the road.
    let lean_to = bed_half_of(BLOCK_LEAN_TO, Facing::South, false);
    let camp = |x, y, z| {
        Some(match (x, y, z) {
            (0, 10, 0) => lean_to,
            (0, 10, 2) => BLOCK_CAMPFIRE_LIT,
            (_, y, _) if y < 10 => BLOCK_STONE,
            _ => BLOCK_AIR,
        })
    };
    let camp = survey(camp, (0, 10, 0));
    assert!(camp.hearth, "the fire at the lean-to's mouth was not found: {camp:?}");
    assert!(!rests_at_home(&camp), "a lean-to by a fire was home");
}
