use super::*;
use crate::logic::falling::tests::TestWorld;
use primitive_shared::types::{BLOCK_SAND, BLOCK_STONE};

/// A mechanic that turns whatever it is told about into stone, one
/// cell per step. Enough to prove the contract without a world.
#[derive(Default)]
struct Petrify {
    queue: Vec<(i32, i32, i32)>,
}

impl CellMechanic for Petrify {
    fn name(&self) -> &'static str {
        "petrify"
    }
    fn on_block_changed(&mut self, gx: i32, gy: i32, gz: i32) {
        self.queue.push((gx, gy, gz));
    }
    fn step(&mut self, world: &dyn BlockWorld, _dt: f32, budget: usize) -> Vec<BlockChange> {
        let mut changes = Vec::new();
        for (gx, gy, gz) in self.queue.drain(..).take(budget).collect::<Vec<_>>() {
            world.set(gx, gy, gz, BLOCK_STONE);
            changes.push(BlockChange {
                global_x: gx,
                global_y: gy,
                global_z: gz,
                block_id: BLOCK_STONE,
            });
        }
        changes
    }
    fn pending(&self) -> usize {
        self.queue.len()
    }
}

#[test]
fn a_registered_mechanic_hears_about_edits_and_gets_stepped() {
    let world = TestWorld::default();
    let mut mechanics = Mechanics::new();
    mechanics.register(Box::new(Petrify::default()));
    assert!(!mechanics.is_empty());

    mechanics.on_block_changed(4, 5, 6);
    assert_eq!(mechanics.pending(), vec![("petrify", 1)]);

    let changes = mechanics.step(&world, 0.05);
    assert_eq!(changes.len(), 1);
    assert_eq!(world.get(4, 5, 6), BLOCK_STONE);
    assert_eq!(mechanics.pending(), vec![("petrify", 0)]);
}

#[test]
fn nothing_registered_costs_nothing() {
    let world = TestWorld::default();
    let mut mechanics = Mechanics::new();
    mechanics.on_block_changed(0, 0, 0);
    assert!(mechanics.step(&world, 0.05).is_empty());
    assert!(mechanics.pending().is_empty());
}

#[test]
fn one_long_queue_does_not_starve_everything_else() {
    // The reason the budget is split rather than shared. A mechanic
    // with thousands of cells queued must not stop the others from
    // running at all while it drains.
    let world = TestWorld::default();
    let mut mechanics = Mechanics::new();
    let mut greedy = Petrify::default();
    for i in 0..10_000 {
        greedy.on_block_changed(i, 40, 0);
    }
    mechanics.register(Box::new(greedy));
    mechanics.register(Box::new(Petrify::default()));
    mechanics.on_block_changed(1, 1, 1);

    let changes = mechanics.step(&world, 0.05);
    assert!(
        changes.iter().any(|c| (c.global_x, c.global_y, c.global_z) == (1, 1, 1)),
        "the second mechanic never ran"
    );
    assert!(changes.len() < 10_000, "the budget was ignored");
}

#[test]
fn sand_is_a_mechanic_like_any_other() {
    // Falling sand through the trait rather than through its own
    // type: if the shape did not fit the one mechanic it was taken
    // from, it fits nothing.
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    world.put(0, 6, 0, BLOCK_SAND);

    let mut mechanics = Mechanics::new();
    mechanics.register(Box::new(FallingBlocks::new()));
    mechanics.on_block_changed(0, 6, 0);
    // The cell, the cells a pit prop in it could have been holding
    // (`falling::PROP_REACH`), and the cell again as a possible hole
    // with rock over it -- see `FallingBlocks::on_block_changed`.
    assert_eq!(mechanics.pending(), vec![("falling blocks", 2 + crate::logic::falling::PROP_REACH as usize)]);

    for _ in 0..200 {
        mechanics.step(&world, 1.0 / 20.0);
    }
    assert_eq!(world.get(0, 1, 0), BLOCK_SAND, "sand did not fall");
}
