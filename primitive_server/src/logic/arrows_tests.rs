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
fn an_arrow_into_a_tree_stays_in_it_point_first_and_can_be_pulled_out() {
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
    // Not to be pulled out the instant it went in; then a hand on the shaft.
    let id = stuck.id;
    assert!(arrows.stuck(id).is_none(), "the arrow could be taken before anybody saw it land");
    let _ = arrows.step(1.0, (0.0, 0.0), &Wall, &[], &Animals::new());
    assert_eq!(arrows.stuck(id).map(|(block, _)| block), Some(arms::BLOCK_FLINT_ARROW));
    assert_eq!(arrows.pull_out(id), Some(arms::BLOCK_FLINT_ARROW), "the arrow would not come out");
    assert!(arrows.is_empty());
}

/// **Nobody walking past a tree takes the arrows out of it**: a stuck arrow
/// stays stuck however long a body stands beside it, until a hand reaches
/// for it. It used to jump into the pack of whoever came within a step and
/// a half.
#[test]
fn an_arrow_stuck_in_a_tree_stays_there_while_somebody_stands_beside_it() {
    let mut arrows = Arrows::new();
    let id = arrows.stick(1, arms::BLOCK_FLINT_ARROW, (12.1, 40.5, 0.5), (12, 40, 0));
    let beside = [Body { id: 2, feet: (11.0, 39.8, 0.5), riding: None }];
    for _ in 0..100 {
        let _ = arrows.step(0.05, (0.0, 0.0), &Wall, &beside, &Animals::new());
    }
    assert!(arrows.stuck(id).is_some(), "the arrow left the tree on its own");
}

/// **Stuck arrows outlive a quit**, where they were and as long in as they
/// had been; one in the air does not -- it is a second of flight.
#[test]
fn an_arrow_stuck_in_a_tree_is_still_there_after_a_restart() {
    let dir = std::env::temp_dir().join(format!("primitive_arrows_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut arrows = Arrows::new();
    arrows.stick(7, arms::BLOCK_FLINT_ARROW, (12.1, 40.5, 0.5), (12, 40, 0));
    let flight = Flight::loose((0.5, 41.6, 0.5), (1.0, 0.0, 0.0), 36.0).unwrap();
    arrows.loose(1, arms::BLOCK_FLINT_ARROW, flight);
    assert_eq!(arrows.save(&dir).expect("save"), 1, "an arrow in the air was written");
    let mut back = Arrows::new();
    assert_eq!(back.load(&dir).expect("load"), 1);
    let arrow = back.iter().next().expect("the arrow did not come back");
    assert_eq!((arrow.block, arrow.shooter, arrow.position()), (arms::BLOCK_FLINT_ARROW, 7, (12.1, 40.5, 0.5)));
    assert!(back.stuck(arrow.id).is_some(), "it came back but not stuck");
    let _ = std::fs::remove_dir_all(&dir);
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
    let id = arrows.iter().next().unwrap().id;
    assert!(arrows.pull_out(id).is_some(), "the arrow where it fell could not be pulled out");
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

struct StoneWall;
impl BlockWorld for StoneWall {
    fn block(&self, x: i32, _: i32, _: i32) -> Option<BlockId> {
        Some(if x == 12 { primitive_shared::types::BLOCK_STONE } else { BLOCK_AIR })
    }
    fn set(&self, _: i32, _: i32, _: i32, _: BlockId) {}
}

fn thrown_at(arrows: &mut Arrows, block: BlockId, wear: u32, speed: f32) {
    let flight = Flight::loose((0.5, 40.5, 0.5), (1.0, 0.0, 0.0), speed).unwrap();
    arrows.throw(1, block, wear, flight);
}

/// **A knife thrown hard into a tree stays in it**, point first, as worn as
/// it left the hand -- and comes out of it as worn as it went in.
#[test]
fn a_knife_thrown_hard_into_a_tree_sticks_and_is_pulled_out_as_worn_as_it_went_in() {
    let mut arrows = Arrows::new();
    thrown_at(&mut arrows, primitive_shared::types::BLOCK_IRON_KNIFE, 37, 21.0);
    let events = fly_until_still(&mut arrows, &Wall, &[]);
    assert!(events.iter().any(|e| matches!(e, Event::Landed { into: INTO_WOOD, .. })), "{events:?}");
    assert!(!events.iter().any(|e| matches!(e, Event::Thrown { .. })), "it came off the wood as a drop: {events:?}");
    let stuck = arrows.iter().next().expect("the knife is gone");
    assert!(!stuck.is_flying() && stuck.position().0 > 12.0, "the point is not in the wood");
    match stuck.state().kind {
        EntityKind::Arrow { stuck: true, block, velocity, .. } => {
            assert_eq!(block, primitive_shared::types::BLOCK_IRON_KNIFE);
            assert!(velocity[0] > 0.9, "the knife points {velocity:?}, not the way it went");
        }
        other => panic!("{other:?}"),
    }
    let id = stuck.id;
    assert_eq!(arrows.stuck_wear(id), 37);
    let _ = arrows.step(1.0, (0.0, 0.0), &Wall, &[], &Animals::new());
    assert_eq!(arrows.pull_out_worn(id), Some((primitive_shared::types::BLOCK_IRON_KNIFE, 37)), "the knife came out mended or not at all");
    assert!(arrows.is_empty());
}

#[test]
fn a_knife_thrown_at_stone_rings_off_it_and_is_a_drop_as_it_always_was() {
    let mut arrows = Arrows::new();
    thrown_at(&mut arrows, primitive_shared::types::BLOCK_IRON_KNIFE, 5, 21.0);
    let events = fly_until_still(&mut arrows, &StoneWall, &[]);
    assert!(events.iter().any(|e| matches!(e, Event::Thrown { struck: Struck::World { .. }, wear: 5, .. })), "{events:?}");
    assert!(arrows.is_empty(), "the knife stayed in the stone");
}

#[test]
fn a_knife_tossed_gently_at_a_tree_falls_and_a_stone_thrown_hard_never_sticks() {
    // A toss from two blocks short of the wall, at the speed the weakest
    // throw leaves the hand at.
    let mut gentle = Arrows::new();
    let flight = Flight::loose((10.5, 40.5, 0.5), (1.0, 0.2, 0.0), 6.0).unwrap();
    gentle.throw(1, primitive_shared::types::BLOCK_IRON_KNIFE, 0, flight);
    let events = fly_until_still(&mut gentle, &Wall, &[]);
    assert!(events.iter().any(|e| matches!(e, Event::Thrown { .. })), "a gentle toss stuck or vanished: {events:?}");
    assert!(gentle.is_empty(), "a gentle toss stuck in the tree");

    let mut stone = Arrows::new();
    thrown_at(&mut stone, primitive_shared::types::BLOCK_FLINT, 0, 24.0);
    let events = fly_until_still(&mut stone, &Wall, &[]);
    assert!(events.iter().any(|e| matches!(e, Event::Thrown { .. })), "{events:?}");
    assert!(stone.is_empty(), "a stone stuck in a tree");
}

/// A knife stuck in a tree whose wood is cut away falls out of it, worn.
#[test]
fn a_knife_in_a_tree_that_goes_falls_out_with_its_wear() {
    struct Tree(std::cell::Cell<bool>);
    impl BlockWorld for Tree {
        fn block(&self, x: i32, _: i32, _: i32) -> Option<BlockId> {
            Some(if x == 12 && self.0.get() { BLOCK_LOG } else { BLOCK_AIR })
        }
        fn set(&self, _: i32, _: i32, _: i32, _: BlockId) {}
    }
    let tree = Tree(std::cell::Cell::new(true));
    let mut arrows = Arrows::new();
    thrown_at(&mut arrows, primitive_shared::types::BLOCK_IRON_AXE, 12, 11.5);
    let _ = fly_until_still(&mut arrows, &tree, &[]);
    assert_eq!(arrows.iter().filter(|a| !a.is_flying()).count(), 1, "the axe did not stick at an axe's full throw");
    tree.0.set(false);
    let events = arrows.step(0.05, (0.0, 0.0), &tree, &[], &Animals::new());
    assert!(
        events.iter().any(|e| matches!(e, Event::Fell { block, wear: 12, .. } if *block == primitive_shared::types::BLOCK_IRON_AXE)),
        "{events:?}"
    );
    assert!(arrows.is_empty());
}

/// Stuck blades outlive a quit with their wear, and a file written before
/// there was any wear still gives its arrows back.
#[test]
fn a_stuck_knife_keeps_its_wear_over_a_restart_and_an_old_file_still_loads() {
    let dir = std::env::temp_dir().join(format!("primitive_arrows_wear_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut arrows = Arrows::new();
    thrown_at(&mut arrows, primitive_shared::types::BLOCK_BRONZE_KNIFE, 21, 21.0);
    let _ = fly_until_still(&mut arrows, &Wall, &[]);
    arrows.stick(7, arms::BLOCK_FLINT_ARROW, (12.1, 40.5, 0.5), (12, 40, 0));
    assert_eq!(arrows.save(&dir).expect("save"), 2);
    let mut back = Arrows::new();
    assert_eq!(back.load(&dir).expect("load"), 2);
    let knife = back.iter().find(|a| a.block == primitive_shared::types::BLOCK_BRONZE_KNIFE).expect("the knife did not come back");
    assert_eq!(back.stuck_wear(knife.id), 21);

    // The old file: version one, no wear.
    let old = ArrowsFileV1 {
        version: 1,
        arrows: vec![SavedArrowV1 {
            block: arms::BLOCK_FLINT_ARROW,
            shooter: 3,
            at: (12.1, 40.5, 0.5),
            heading: (1.0, 0.0, 0.0),
            cell: (12, 40, 0),
            still_for: 5.0,
        }],
    };
    std::fs::write(dir.join("arrows.bin"), bincode::serialize(&old).unwrap()).unwrap();
    let mut older = Arrows::new();
    assert_eq!(older.load(&dir).expect("load"), 1, "a version-one file gave up its arrows");
    let arrow = older.iter().next().unwrap();
    assert_eq!((arrow.block, arrow.shooter), (arms::BLOCK_FLINT_ARROW, 3));
    assert_eq!(older.stuck_wear(arrow.id), 0);
    let _ = std::fs::remove_dir_all(&dir);
}
