use super::*;
use primitive_shared::types::{BLOCK_AIR, BLOCK_LOG};

struct Wall;
impl BlockWorld for Wall {
    fn block(&self, x: i32, _: i32, _: i32) -> Option<BlockId> {
        Some(if x == 12 { BLOCK_LOG } else { BLOCK_AIR })
    }
    fn set(&self, _: i32, _: i32, _: i32, _: BlockId) {}
}

struct Open;
impl BlockWorld for Open {
    fn block(&self, _: i32, _: i32, _: i32) -> Option<BlockId> {
        Some(BLOCK_AIR)
    }
    fn set(&self, _: i32, _: i32, _: i32, _: BlockId) {}
}

fn fly_until_still(arrows: &mut Arrows, world: &dyn BlockWorld, bodies: &[Body]) -> Vec<Event> {
    let animals = Animals::new();
    let mut all = Vec::new();
    for _ in 0..100 {
        all.extend(arrows.step(0.05, (0.0, 0.0), world, bodies, &animals));
        if arrows.iter().all(|a| !a.is_flying()) {
            break;
        }
    }
    all
}

#[test]
fn an_arrow_into_a_tree_stays_in_it_point_first_and_can_be_walked_up_to_and_taken() {
    let mut arrows = Arrows::new();
    // A seed whose first roll does not break a flint arrow into wood.
    let seed = (0u64..).find(|s| primitive_shared::injury::roll(s + 1) > 0.5).unwrap();
    arrows.set_seed(seed);
    let flight = Flight::loose((0.5, 40.5, 0.5), (1.0, 0.0, 0.0), 36.0).unwrap();
    arrows.loose(1, arms::BLOCK_FLINT_ARROW, flight);
    let events = fly_until_still(&mut arrows, &Wall, &[]);
    assert!(events.iter().any(|e| matches!(e, Event::Landed { into: INTO_WOOD, .. })), "{events:?}");
    let stuck = arrows.iter().next().expect("the arrow is gone");
    assert!(!stuck.is_flying());
    assert!(stuck.position().0 > 12.0, "the point is not in the wood");
    match stuck.state().kind {
        EntityKind::Arrow { stuck: true, velocity, .. } => assert!(velocity[0] > 0.9, "the shaft points the wrong way"),
        other => panic!("{other:?}"),
    }
    // Too far to take from the archer's spot; close enough from beside the tree.
    assert!(arrows.take_near((0.5, 40.0, 0.5)).is_empty());
    let _ = arrows.step(1.0, (0.0, 0.0), &Wall, &[], &Animals::new());
    let taken = arrows.take_near((11.0, 39.8, 0.5));
    assert_eq!(taken.len(), 1, "walking up to the tree did not take the arrow");
    assert!(arrows.is_empty());
}

/// **An arrow shot at the sky comes down, sticks, and can be fetched**:
/// the whole of its life, from the strongest bow, at the server's own
/// tick. It was given up on at four seconds, on its way back down, and
/// vanished in the air.
#[test]
fn an_arrow_shot_straight_up_comes_down_sticks_in_the_ground_and_is_taken_where_it_fell() {
    struct Ground;
    impl BlockWorld for Ground {
        fn block(&self, _: i32, y: i32, _: i32) -> Option<BlockId> {
            Some(if y < 40 { primitive_shared::types::BLOCK_DIRT } else { BLOCK_AIR })
        }
        fn set(&self, _: i32, _: i32, _: i32, _: BlockId) {}
    }
    let mut arrows = Arrows::new();
    // A seed whose first roll does not break a flint arrow into earth.
    let seed = (0u64..).find(|s| primitive_shared::injury::roll(s + 1) > 0.5).unwrap();
    arrows.set_seed(seed);
    let flight = Flight::loose((0.5, 41.6, 0.5), (0.03, 1.0, 0.0), 48.0).unwrap();
    arrows.loose(1, arms::BLOCK_FLINT_ARROW, flight);
    let animals = Animals::new();
    let (mut events, mut highest, mut ticks) = (Vec::new(), 0.0f64, 0);
    while arrows.iter().any(Arrow::is_flying) && ticks < 20 * 30 {
        events.extend(arrows.step(0.05, (0.0, 0.0), &Ground, &[], &animals));
        highest = arrows.iter().map(|a| a.position().1).fold(highest, f64::max);
        ticks += 1;
    }
    assert!(highest > 100.0, "the arrow only rose to {highest}");
    assert!(events.iter().any(|e| matches!(e, Event::Landed { into: INTO_GROUND, .. })), "it never landed: {events:?}");
    let stuck = arrows.iter().next().expect("the arrow vanished");
    let at = stuck.position();
    assert!(!stuck.is_flying() && at.1 < 40.0 && at.1 > 39.5, "the arrow is at {at:?}, not point-down in the ground");
    match stuck.state().kind {
        EntityKind::Arrow { stuck: true, velocity, .. } => assert!(velocity[1] < -0.9, "the shaft points {velocity:?}, not down"),
        other => panic!("{other:?}"),
    }
    let _ = arrows.step(1.0, (0.0, 0.0), &Ground, &[], &animals);
    assert_eq!(arrows.take_near((at.0 + 0.6, 40.0, at.2)).len(), 1, "walking up to where it fell did not take it");
}

#[test]
fn an_arrow_shot_at_a_person_meets_them_and_not_the_archer() {
    let mut arrows = Arrows::new();
    let flight = Flight::loose((0.5, 41.6, 0.5), (1.0, 0.0, 0.0), 36.0).unwrap();
    arrows.loose(1, arms::BLOCK_FLINT_ARROW, flight);
    let bodies = [Body { id: 1, feet: (0.5, 40.0, 0.5), riding: None }, Body { id: 2, feet: (8.5, 40.0, 0.5), riding: None }];
    let events = fly_until_still(&mut arrows, &Open, &bodies);
    let hit = events.iter().find_map(|e| match e {
        Event::Player { victim, at, .. } => Some((*victim, *at)),
        _ => None,
    });
    let (victim, at) = hit.expect("the arrow missed a person standing in front of it");
    assert_eq!(victim, 2);
    assert!((at.0 - 8.2).abs() < 0.1, "met at {at:?}");
}

#[test]
fn an_arrow_stuck_in_a_block_that_goes_falls_out_of_it() {
    struct Gone;
    impl BlockWorld for Gone {
        fn block(&self, _: i32, _: i32, _: i32) -> Option<BlockId> {
            Some(BLOCK_AIR)
        }
        fn set(&self, _: i32, _: i32, _: i32, _: BlockId) {}
    }
    let mut arrows = Arrows::new();
    arrows.stick(1, arms::BLOCK_FLINT_ARROW, (12.1, 40.5, 0.5), (12, 40, 0));
    let events = arrows.step(0.05, (0.0, 0.0), &Gone, &[], &Animals::new());
    assert!(matches!(events.as_slice(), [Event::Fell { .. }]), "{events:?}");
    assert!(arrows.is_empty());
}
