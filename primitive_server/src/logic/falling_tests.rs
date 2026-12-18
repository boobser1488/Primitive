use super::*;
use primitive_shared::types::{BLOCK_SAND, BLOCK_STONE, BLOCK_WATER};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Default)]
pub struct TestWorld {
    blocks: RefCell<HashMap<(i32, i32, i32), BlockId>>,
    /// Coordinates that read as "not loaded".
    missing: RefCell<Vec<(i32, i32, i32)>>,
    /// What every column answers to `BlockWorld::biome`: nothing, as a
    /// world that cannot say, until a test sets a country.
    biome: std::cell::Cell<Option<primitive_shared::worldgen::Biome>>,
    /// ...and the same for `BlockWorld::climate`, which is what the
    /// wildfire asks to find out whether the weather over a fire is
    /// water or a desert's dust.
    climate: std::cell::Cell<Option<(f32, f32)>>,
    /// ...and how hard a drought bites every cell, 0..1: none, until a
    /// test says otherwise (`BlockWorld::drought`).
    drought: std::cell::Cell<f32>,
    /// The water cells hold beside their blocks (`primitive_shared::held`),
    /// kept as the server's world keeps it, so the water's tests can put a
    /// hollow log in a pool. A cell whose block is replaced loses it, as
    /// `World::set_block` has it.
    held: RefCell<HashMap<(i32, i32, i32), u8>>,
}

impl TestWorld {
    /// A drought of this severity over every cell of this world.
    pub fn set_drought(&self, severity: f32) {
        self.drought.set(severity);
    }
    /// Makes every column of this world the given biome -- or, with
    /// `None`, a world that cannot say -- for the spawner's sake. The
    /// blocks stay what the test put there.
    pub fn set_biome(&self, biome: Option<primitive_shared::worldgen::Biome>) {
        self.biome.set(biome);
    }
    /// How warm and how wet every column of this world is, 0..1 --
    /// or `None` for a world that cannot say, which every test world
    /// is until it says otherwise and which reads as temperate.
    pub fn set_climate(&self, climate: Option<(f32, f32)>) {
        self.climate.set(climate);
    }
    pub fn put(&self, gx: i32, gy: i32, gz: i32, id: BlockId) {
        self.blocks.borrow_mut().insert((gx, gy, gz), id);
        if !primitive_shared::held::holds(id) {
            self.held.borrow_mut().remove(&(gx, gy, gz));
        }
    }
    /// How much water a cell holds beside its block.
    pub fn held_at(&self, gx: i32, gy: i32, gz: i32) -> u8 {
        self.held.borrow().get(&(gx, gy, gz)).copied().unwrap_or(0)
    }
    /// Makes a cell read as "not loaded", which every simulation has
    /// to leave alone rather than guess at.
    pub fn missing_cell(&self, gx: i32, gy: i32, gz: i32) {
        self.missing.borrow_mut().push((gx, gy, gz));
    }
    /// ...and the chunk arrives. The other half of `missing_cell`,
    /// and the only way to test what a simulation does when terrain
    /// it was waiting on finally loads.
    pub fn load_cell(&self, gx: i32, gy: i32, gz: i32) {
        self.missing.borrow_mut().retain(|c| *c != (gx, gy, gz));
    }
    pub fn get(&self, gx: i32, gy: i32, gz: i32) -> BlockId {
        self.blocks
            .borrow()
            .get(&(gx, gy, gz))
            .copied()
            .unwrap_or(BLOCK_AIR)
    }
}

impl BlockWorld for TestWorld {
    fn block(&self, gx: i32, gy: i32, gz: i32) -> Option<BlockId> {
        if self.missing.borrow().contains(&(gx, gy, gz)) {
            return None;
        }
        Some(self.get(gx, gy, gz))
    }
    fn set(&self, gx: i32, gy: i32, gz: i32, block: BlockId) {
        self.put(gx, gy, gz, block);
    }
    fn biome(&self, _gx: i32, _gz: i32) -> Option<primitive_shared::worldgen::Biome> {
        self.biome.get()
    }
    fn drought(&self, _gx: i32, _gy: i32, _gz: i32) -> f32 {
        self.drought.get()
    }
    fn climate(&self, _gx: i32, _gy: i32, _gz: i32) -> Option<(f32, f32)> {
        self.climate.get()
    }
    fn held(&self, gx: i32, gy: i32, gz: i32) -> Option<u8> {
        self.block(gx, gy, gz).map(|_| self.held_at(gx, gy, gz))
    }
    fn set_held(&self, gx: i32, gy: i32, gz: i32, depth: u8) {
        if primitive_shared::held::holds(self.get(gx, gy, gz)) {
            self.held.borrow_mut().insert((gx, gy, gz), depth);
        }
    }
    fn keeps_held(&self) -> bool {
        true
    }
}

const TICK: f32 = 1.0 / 20.0;

/// Runs until nothing is queued and nothing is in the air.
fn settle(sim: &mut FallingBlocks, world: &TestWorld, limit: usize) -> Vec<BlockChange> {
    let mut all = Vec::new();
    for _ in 0..limit {
        if sim.pending() == 0 && sim.entity_count() == 0 {
            break;
        }
        all.extend(sim.step(world, TICK));
    }
    all
}

#[test]
fn a_rotten_board_pegged_or_not_holds_like_earth_and_a_grey_one_still_holds_like_a_board() {
    use primitive_shared::types::{BLOCK_PEGGED_PLANKS, BLOCK_PLANKS};
    use primitive_shared::weathering::{weathered, ROTTEN};
    assert_eq!(material_looseness(weathered(BLOCK_PLANKS, ROTTEN)), Some(Looseness::Loose));
    assert_eq!(
        material_looseness(weathered(BLOCK_PEGGED_PLANKS, ROTTEN)),
        Some(Looseness::Loose),
        "a peg still held in rotten wood"
    );
    assert_eq!(material_looseness(weathered(BLOCK_PLANKS, ROTTEN - 1)), Some(Looseness::Built));
    assert_eq!(material_looseness(weathered(BLOCK_PEGGED_PLANKS, ROTTEN - 1)), None, "a grey peg let go");
}

#[test]
fn unsupported_sand_falls_until_it_lands() {
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    world.put(0, 10, 0, BLOCK_SAND);

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 10, 0);
    settle(&mut sim, &world, 100);

    assert_eq!(world.get(0, 1, 0), BLOCK_SAND, "should rest on the stone");
    assert_eq!(world.get(0, 10, 0), BLOCK_AIR, "should have left the top");
}

#[test]
fn supported_sand_stays_put() {
    let world = TestWorld::default();
    world.put(0, 5, 0, BLOCK_STONE);
    world.put(0, 6, 0, BLOCK_SAND);

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 6, 0);
    let changes = settle(&mut sim, &world, 20);

    assert!(changes.is_empty(), "nothing should have moved");
    assert_eq!(world.get(0, 6, 0), BLOCK_SAND);
}

#[test]
fn removing_the_support_makes_the_whole_column_collapse() {
    // This is the case the "push the cell above" rule exists for: a
    // stack of sand has to come down, not just its bottom block.
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    world.put(0, 1, 0, BLOCK_STONE); // the support, about to be mined
    for y in 2..=6 {
        world.put(0, y, 0, BLOCK_SAND);
    }

    let mut sim = FallingBlocks::new();
    world.set(0, 1, 0, BLOCK_AIR); // player mines it
    sim.on_block_changed(0, 1, 0);
    settle(&mut sim, &world, 200);

    for y in 1..=5 {
        assert_eq!(world.get(0, y, 0), BLOCK_SAND, "sand missing at y={y}");
    }
    assert_eq!(world.get(0, 6, 0), BLOCK_AIR, "the column should have dropped");
}

/// A post on the floor of a gallery a player can walk down, with the
/// sand two cells over its head: the case the whole mechanic exists
/// for, and the case it used to fail. See `PROP_REACH`.
#[test]
fn a_post_on_the_floor_of_a_gallery_holds_the_sand_over_a_players_head() {
    let prop = primitive_shared::types::placed(primitive_shared::types::BLOCK_PROP, 0.0, (0, 1, 0));
    let world = TestWorld::default();
    world.put(0, 4, 0, BLOCK_STONE); // the floor of the working
    world.put(0, 5, 0, prop); // the post, where a player can set it
    world.put(0, 7, 0, BLOCK_SAND); // the roof, two cells over it

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 5, 0);
    settle(&mut sim, &world, 200);

    assert_eq!(world.get(0, 7, 0), BLOCK_SAND, "the sand came down on the post as if it were not there");
    assert_eq!(world.get(0, 5, 0), prop, "the post itself moved");
}

#[test]
fn the_same_gallery_with_no_post_in_it_caves_in() {
    let world = TestWorld::default();
    world.put(0, 4, 0, BLOCK_STONE);
    world.put(0, 7, 0, BLOCK_SAND);

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 5, 0);
    settle(&mut sim, &world, 200);

    assert_eq!(world.get(0, 7, 0), BLOCK_AIR, "the sand hung in the air over an open gallery");
    assert_eq!(world.get(0, 5, 0), BLOCK_SAND, "the sand did not land on the floor");
}

/// **Cut the post and the roof comes down in the same breath**, and
/// not the next time somebody digs nearby: the cells a prop could have
/// been holding are queued by every edit (`on_block_changed`).
#[test]
fn breaking_the_post_drops_what_it_was_holding_at_once() {
    let prop = primitive_shared::types::placed(primitive_shared::types::BLOCK_PROP, 0.0, (0, 1, 0));
    let world = TestWorld::default();
    world.put(0, 4, 0, BLOCK_STONE);
    world.put(0, 5, 0, prop);
    world.put(0, 7, 0, BLOCK_SAND);

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 5, 0);
    settle(&mut sim, &world, 200);
    assert_eq!(world.get(0, 7, 0), BLOCK_SAND, "the post did not hold in the first place");

    world.set(0, 5, 0, BLOCK_AIR); // a player breaks it, or a fire takes it
    sim.on_block_changed(0, 5, 0);
    settle(&mut sim, &world, 200);

    assert_eq!(world.get(0, 7, 0), BLOCK_AIR, "the roof stayed up with nothing under it");
    assert_eq!(world.get(0, 5, 0), BLOCK_SAND, "the sand did not come down to the floor");
}

/// A chamber taller than the reach wants a pillar, and a stack of
/// props is one. See `PROP_REACH` for why the reach is finite.
#[test]
fn a_roof_further_over_the_post_than_a_gallery_is_tall_is_not_held() {
    let prop = primitive_shared::types::placed(primitive_shared::types::BLOCK_PROP, 0.0, (0, 1, 0));
    let world = TestWorld::default();
    world.put(0, 4, 0, BLOCK_STONE);
    world.put(0, 5, 0, prop);
    world.put(0, 9, 0, BLOCK_SAND); // four cells over the post

    let mut sim = FallingBlocks::new();
    // The roof's own cell: it is further over the post than the post
    // reaches, which is exactly why the edit under it does not queue it.
    sim.on_block_changed(0, 9, 0);
    settle(&mut sim, &world, 200);
    assert_eq!(world.get(0, 9, 0), BLOCK_AIR, "a stick on the floor held up a chamber");

    // ...and a second prop on the first one does hold it.
    world.set(0, 6, 0, prop);
    world.set(0, 9, 0, BLOCK_SAND);
    sim.on_block_changed(0, 9, 0);
    settle(&mut sim, &world, 200);
    assert_eq!(world.get(0, 9, 0), BLOCK_SAND, "a pillar of props does not hold what one prop nearly did");
}

/// **A post ends the span of a rock roof too**, from the floor of the
/// gallery it is set in: the other half of what propping is for, and
/// the half that matters in a hall dug wider than rock arches over.
#[test]
fn a_post_ends_the_span_of_a_rock_roof_from_the_floor_it_stands_on() {
    let prop = primitive_shared::types::placed(primitive_shared::types::BLOCK_PROP, 0.0, (0, 1, 0));
    let build = |with_post: bool| {
        let world = TestWorld::default();
        // A hall eleven cells across and two high, roofed in stone.
        for x in -5..=5 {
            for z in -5..=5 {
                world.put(x, 4, z, BLOCK_STONE);
                world.put(x, 7, z, BLOCK_STONE);
            }
        }
        // **A row of posts every third cell across the hall**, on the
        // floor -- not a floor of them. That is what a player
        // actually does, and it is what says the span is ended from
        // where the post stands rather than that a solid storey is
        // holding the roof up. Across and not in a grid, because the
        // span is measured the short way (`Looseness::max_span`): a
        // grid of posts leaves the lanes between them as long as the
        // hall, and it is the short measure that has to come out
        // under the bound.
        if with_post {
            for x in (-5..=5).step_by(3) {
                for z in -5..=5 {
                    world.put(x, 5, z, prop);
                }
            }
        }
        let mut sim = FallingBlocks::new();
        sim.on_block_changed(0, 5, 0);
        sim.on_block_changed(0, 6, 0);
        settle(&mut sim, &world, 400);
        world.get(0, 7, 0)
    };
    assert_eq!(build(false), BLOCK_AIR, "a hall eleven cells across roofed in stone stood up by itself");
    assert_eq!(build(true), BLOCK_STONE, "the posts did not hold the roof of the hall");
}

#[test]
fn sand_sinks_through_water() {
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    for y in 1..=5 {
        world.put(0, y, 0, BLOCK_WATER);
    }
    world.put(0, 6, 0, BLOCK_SAND);

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 6, 0);
    settle(&mut sim, &world, 100);

    assert_eq!(world.get(0, 1, 0), BLOCK_SAND, "sand should reach the bottom");
}

#[test]
fn other_blocks_are_left_alone() {
    let world = TestWorld::default();
    world.put(0, 10, 0, BLOCK_STONE); // floating stone stays floating

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 10, 0);
    let changes = settle(&mut sim, &world, 20);

    assert!(changes.is_empty());
    assert_eq!(world.get(0, 10, 0), BLOCK_STONE);
}

#[test]
fn sand_does_not_fall_out_of_the_world() {
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_SAND);

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 0, 0);
    settle(&mut sim, &world, 20);

    assert_eq!(world.get(0, 0, 0), BLOCK_SAND, "y=0 is the floor");
}

#[test]
fn an_unloaded_chunk_is_skipped_rather_than_guessed() {
    let world = TestWorld::default();
    world.put(0, 10, 0, BLOCK_SAND);
    world.missing.borrow_mut().push((0, 9, 0));

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 10, 0);
    let changes = settle(&mut sim, &world, 20);

    assert!(changes.is_empty(), "must not move sand into unloaded space");
    assert_eq!(world.get(0, 10, 0), BLOCK_SAND);
}

#[test]
fn a_falling_block_becomes_an_entity_and_lands_as_a_block() {
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    world.put(0, 10, 0, BLOCK_SAND);

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 10, 0);

    // First step: it leaves the grid and enters the air.
    sim.step(&world, TICK);
    assert_eq!(sim.entity_count(), 1, "should be airborne");
    assert_eq!(world.get(0, 10, 0), BLOCK_AIR, "grid cell must be empty");

    settle(&mut sim, &world, 500);
    assert_eq!(sim.entity_count(), 0, "should have landed");
    assert_eq!(world.get(0, 1, 0), BLOCK_SAND);
}

#[test]
fn a_falling_entity_accelerates_instead_of_moving_at_a_fixed_rate() {
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    world.put(0, 40, 0, BLOCK_SAND);

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 40, 0);
    sim.step(&world, TICK);

    let mut heights = Vec::new();
    for _ in 0..6 {
        sim.step(&world, TICK);
        heights.push(sim.entities()[0].y);
    }
    let first_drop = heights[0] - heights[1];
    let later_drop = heights[4] - heights[5];
    assert!(
        later_drop > first_drop,
        "gravity should accelerate it ({first_drop} then {later_drop})"
    );
}

#[test]
fn a_fast_block_cannot_tunnel_through_the_floor() {
    // The per-tick step is clamped precisely so the landing check
    // can't be skipped over.
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    world.put(0, 60, 0, BLOCK_SAND);

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 60, 0);
    // A deliberately huge timestep, the sort a stalled server
    // produces.
    for _ in 0..400 {
        sim.step(&world, 0.5);
        if sim.entity_count() == 0 {
            break;
        }
    }
    assert_eq!(world.get(0, 1, 0), BLOCK_SAND, "it fell through the floor");
}

#[test]
fn entities_are_reported_only_to_players_near_them() {
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    world.put(0, 30, 0, BLOCK_SAND);
    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 30, 0);
    sim.step(&world, TICK);

    assert_eq!(sim.nearby_states((0.0, 30.0, 0.0), 16.0).len(), 1);
    assert!(
        sim.nearby_states((500.0, 30.0, 500.0), 16.0).is_empty(),
        "a distant player should not be told about it"
    );
}

#[test]
fn a_collapsing_column_keeps_every_block() {
    // Regression. A column becomes one entity per block, and they
    // fall independently; the lowest lands first and fills the cell
    // the next one is heading for. The landing code used to give up
    // at that point and drop the block on the floor of the
    // simulation -- so mining under a five-high sand tower left one
    // block of sand and four that had simply ceased to exist.
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    world.put(0, 1, 0, BLOCK_STONE); // support, about to be mined
    for y in 2..=6 {
        world.put(0, y, 0, BLOCK_SAND);
    }

    let mut sim = FallingBlocks::new();
    world.set(0, 1, 0, BLOCK_AIR);
    sim.on_block_changed(0, 1, 0);
    settle(&mut sim, &world, 500);

    let recovered = (1..=6).filter(|&y| world.get(0, y, 0) == BLOCK_SAND).count();
    assert_eq!(recovered, 5, "all five blocks should still exist");
    assert_eq!(sim.dropped(), 5, "every block should be reported as landed");
    for y in 1..=5 {
        assert_eq!(world.get(0, y, 0), BLOCK_SAND, "gap at y={y}");
    }
}

#[test]
fn a_tall_column_lands_in_its_original_order() {
    // Ten blocks, so several are in the air at once and some are
    // blocked on the same tick. They must stack, not interleave with
    // gaps or overwrite each other.
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    for y in 20..30 {
        world.put(0, y, 0, BLOCK_SAND);
    }

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 20, 0);
    settle(&mut sim, &world, 2000);

    for y in 1..=10 {
        assert_eq!(world.get(0, y, 0), BLOCK_SAND, "gap at y={y}");
    }
    assert_eq!(world.get(0, 11, 0), BLOCK_AIR, "the stack is exactly 10 high");
}

#[test]
fn a_block_placed_under_a_falling_one_mid_flight_does_not_swallow_it() {
    // The cell the entity is *in* was free when it was last checked;
    // by the time it lands someone may have built there. Resting on
    // top of the new block is right; vanishing into it is not.
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    world.put(0, 12, 0, BLOCK_SAND);

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 12, 0);
    for _ in 0..4 {
        sim.step(&world, TICK);
    }
    assert_eq!(sim.entity_count(), 1, "should still be airborne");

    // Build a floor right under it, where it is now.
    let occupied = sim.entities()[0].y.floor() as i32;
    world.put(0, occupied, 0, BLOCK_STONE);
    settle(&mut sim, &world, 500);

    assert_eq!(
        world.get(0, occupied + 1, 0),
        BLOCK_SAND,
        "should have come to rest on top of the new block"
    );
}

/// How tall the stone plug in the next two tests is. Comfortably
/// past the eight cells the landing search used to give up after,
/// so a pass means the search really did keep going rather than
/// happening to fit inside the old bound.
const PLUG: i32 = 12;

#[test]
fn a_block_with_no_room_above_the_thing_that_stopped_it_climbs_out_instead_of_ceasing_to_exist() {
    // The old behaviour: eight cells of stone above the blocker and
    // the block was deleted, on the argument that a player who
    // sealed a pocket asked for it. What the player actually asked
    // for was a wall; the sand was theirs and it is gone. Now it
    // rides up the column and rests on top, and the wall is still
    // untouched -- which is the part that did matter.
    let world = TestWorld::default();
    for y in 0..PLUG {
        world.put(0, y, 0, BLOCK_STONE);
    }
    let mut sim = FallingBlocks::new();
    sim.entities.push(FallingEntity::new(1, BLOCK_SAND, 0, 2, 0));
    sim.step(&world, TICK);

    assert_eq!(sim.entity_count(), 0, "it should have come to rest");
    assert_eq!(world.get(0, PLUG, 0), BLOCK_SAND, "the block was destroyed");
    for y in 0..PLUG {
        assert_eq!(world.get(0, y, 0), BLOCK_STONE, "stone at y={y} was overwritten");
    }
}

#[test]
fn a_block_with_nowhere_at_all_to_go_stays_in_the_air_rather_than_being_deleted() {
    // Solid to the roof of the world, which is the only case left
    // in which there is genuinely no cell to land in. Hanging there
    // is ugly; it is also the difference between a block a player
    // can still dig out and a block that never existed.
    let world = TestWorld::default();
    for y in 0..CHUNK_SIZE_Y as i32 {
        world.put(0, y, 0, BLOCK_STONE);
    }
    let mut sim = FallingBlocks::new();
    sim.entities.push(FallingEntity::new(1, BLOCK_SAND, 0, 2, 0));
    for _ in 0..10 {
        sim.step(&world, TICK);
    }

    assert_eq!(sim.entity_count(), 1, "the block was thrown away");
    for y in 0..CHUNK_SIZE_Y as i32 {
        assert_eq!(world.get(0, y, 0), BLOCK_STONE, "stone at y={y} was overwritten");
    }
}

#[test]
fn a_block_whose_column_leaves_the_cache_mid_fall_waits_for_it_rather_than_vanishing() {
    // The chunk-eviction case, and the nastiest of the three: a
    // player mines under a dune and walks away, the chunk is
    // evicted while the sand is still in the air, and every cell
    // the landing search asks about answers "not loaded". It used
    // to step over all of them and then run off the end of the
    // search, which deleted the block -- and the cell it came from
    // had already been broadcast as air, so the sand was gone from
    // both ends.
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    world.put(0, 10, 0, BLOCK_SAND);
    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 10, 0);
    sim.step(&world, TICK);
    assert_eq!(sim.entity_count(), 1, "should be airborne");

    // The whole column goes out of the cache.
    for y in 0..CHUNK_SIZE_Y as i32 {
        world.missing_cell(0, y, 0);
    }
    for _ in 0..40 {
        sim.step(&world, TICK);
    }
    assert_eq!(sim.entity_count(), 1, "the block was dropped while nobody could see");

    // ...and the chunk comes back.
    for y in 0..CHUNK_SIZE_Y as i32 {
        world.load_cell(0, y, 0);
    }
    settle(&mut sim, &world, 500);
    assert_eq!(world.get(0, 1, 0), BLOCK_SAND, "it never finished falling");
}

#[test]
fn sand_landing_on_sand_stacks_rather_than_vanishing() {
    // What the three layer-depth tests here were really protecting:
    // material is conserved. They measured it in eighths of a cell,
    // which is a unit that no longer exists -- a block of sand is a
    // block of sand -- but a desert that quietly evaporates every
    // time it is disturbed is still the failure worth catching.
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    world.put(0, 1, 0, BLOCK_SAND);
    world.put(0, 9, 0, BLOCK_SAND);

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 9, 0);
    settle(&mut sim, &world, 300);

    assert_eq!(world.get(0, 1, 0), BLOCK_SAND, "the lower cell emptied");
    assert_eq!(world.get(0, 2, 0), BLOCK_SAND, "the faller went nowhere");
    assert_eq!(world.get(0, 9, 0), BLOCK_AIR, "it never left");
}

#[test]
fn a_falling_block_lands_as_the_block_it_was() {
    // The entity carries its id down with it and puts back exactly
    // that -- no rounding, no substitution.
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    world.put(0, 10, 0, BLOCK_SAND);

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 10, 0);
    sim.step(&world, TICK);
    assert_eq!(sim.entities()[0].block, BLOCK_SAND, "it changed in mid-air");
    settle(&mut sim, &world, 200);
    assert_eq!(world.get(0, 1, 0), BLOCK_SAND);
}

/// Every eighth of loose material in a column, by kind.
///
/// The unit is the eighth rather than the block, because a block and
/// eight layers of it are the same amount of stuff and the whole
/// question here is whether that stays true.
fn material_in(world: &TestWorld, gx: i32, gz: i32) -> std::collections::BTreeMap<BlockId, u32> {
    use primitive_shared::types::{block_kind, block_layers, is_loose};
    let mut totals = std::collections::BTreeMap::new();
    for y in 0..CHUNK_SIZE_Y as i32 {
        let block = world.get(gx, y, gz);
        if is_loose(block) {
            *totals.entry(block_kind(block)).or_insert(0) += block_layers(block) as u32;
        }
    }
    totals
}

/// ...plus whatever is still in the air.
fn material_in_flight(sim: &FallingBlocks) -> std::collections::BTreeMap<BlockId, u32> {
    use primitive_shared::types::{block_kind, block_layers};
    let mut totals = std::collections::BTreeMap::new();
    for entity in sim.entities() {
        *totals.entry(block_kind(entity.block)).or_insert(0) += block_layers(entity.block) as u32;
    }
    totals
}

#[test]
fn nothing_is_created_or_destroyed_by_falling() {
    // A property rather than a case: sand and gravel both fall now,
    // both come in layers, and a landing may merge, overflow into
    // the cell above, or find its cell taken since it was last
    // looked at. Every one of those is a place to quietly lose a
    // block -- which is what the collapsing-column bug was -- or to
    // quietly gain one.
    use primitive_shared::types::{with_layers, BLOCK_GRAVEL};
    let mut seed = 0x1234_5678u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        seed >> 16
    };

    for case in 0..200 {
        let world = TestWorld::default();
        let mut sim = FallingBlocks::new();
        world.put(0, 0, 0, BLOCK_STONE);

        // A tower of loose material with gaps, ledges and water in
        // it, over a floor with a hole or two.
        let height = 4 + next() % 20;
        for y in 1..height as i32 {
            // The lowest cell is always loose, so every case has
            // something to conserve -- one tower in a hundred came
            // out as stone and water and proved nothing.
            let roll = if y == 1 { 5 + next() % 5 } else { next() % 10 };
            let block = match roll {
                0 | 1 => BLOCK_STONE,
                2 => BLOCK_WATER,
                3 | 4 => BLOCK_AIR,
                5 | 6 => with_layers(BLOCK_SAND, 1 + (next() % 8) as u8),
                7 => with_layers(BLOCK_GRAVEL, 1 + (next() % 8) as u8),
                8 => BLOCK_SAND,
                _ => BLOCK_GRAVEL,
            };
            world.put(0, y, 0, block);
            sim.on_block_changed(0, y, 0);
        }

        let before = material_in(&world, 0, 0);
        assert!(
            !before.is_empty(),
            "case {case}: a tower with nothing loose in it proves nothing"
        );
        settle(&mut sim, &world, 4000);
        let after = material_in(&world, 0, 0);
        let airborne = material_in_flight(&sim);
        assert!(
            airborne.is_empty(),
            "case {case}: something never landed: {airborne:?}"
        );
        assert_eq!(
            before, after,
            "case {case}: the column started with {before:?} and ended with {after:?}"
        );

        // ...and what is left is *settled*: no loose block with a
        // hole under it, which is the other half of "it fell".
        for y in 1..CHUNK_SIZE_Y as i32 {
            let block = world.get(0, y, 0);
            if is_affected_by_gravity(block)
                && can_be_displaced_by_falling(world.get(0, y - 1, 0))
            {
                panic!("case {case}: {block:#x} at y={y} is still floating");
            }
        }
    }
}

#[test]
fn a_world_saved_mid_fall_keeps_the_sand_that_was_in_the_air() {
    // The save writes blocks. A block in mid-air is an entity, and
    // the cell it came from is already recorded as empty -- so
    // before this, `/save` (and leaving a singleplayer world, and
    // stopping the server) turned every block that happened to be
    // falling into nothing at all.
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    for y in 20..25 {
        world.put(0, y, 0, BLOCK_SAND);
    }

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 20, 0);
    // Long enough for the whole column to be off the ground and
    // none of it to have landed.
    for _ in 0..8 {
        sim.step(&world, TICK);
    }
    assert!(sim.entity_count() > 1, "the fixture has to be mid-fall");

    let changes = sim.ground_all(&world);
    assert_eq!(sim.entity_count(), 0, "something was still in the air");
    assert!(!changes.is_empty(), "the clients were never told");

    let landed = (0..CHUNK_SIZE_Y as i32)
        .filter(|&y| world.get(0, y, 0) == BLOCK_SAND)
        .count();
    assert_eq!(landed, 5, "the save would have written {landed} of five blocks");
}

#[test]
fn sand_over_a_half_dug_block_stays_where_it_is() {
    // **The decision, and the reason it is this way round.** A bite is
    // not air: a cell with three quarters of a stone block in it still
    // stops a body, still holds a roof up and still carries a drift.
    // What brings sand down is a cell *becoming air*, and a player who
    // wants the drift down finishes the block.
    //
    // The alternative -- a bite that stops holding sand -- was weighed
    // and refused on what it would do: the sand above has nowhere to go
    // (the cell under it is rock, not air), so it would either hang in
    // the air with the simulation waking it every pass or bury the
    // block the player was three quarters of the way through and give
    // nothing back for it.
    use primitive_shared::dig;
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    let bitten = dig::next_bite(BLOCK_STONE, dig::Side::PosX).unwrap();
    world.put(0, 1, 0, bitten);
    world.put(0, 2, 0, BLOCK_SAND);

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 1, 0);
    sim.on_block_changed(0, 2, 0);
    settle(&mut sim, &world, 400);

    assert_eq!(world.get(0, 2, 0), BLOCK_SAND, "the drift came down onto a block that is still there");
    assert_eq!(world.get(0, 1, 0), bitten, "the bite was buried");
    assert_eq!(sim.entity_count(), 0, "something is still in the air over a floor");
}

#[test]
fn a_bite_that_falls_lands_as_a_heap_of_what_was_left_of_it() {
    // The bite names a face of the cell it was cut in, and three cells
    // down that face is somewhere else -- so what lands lies on the
    // floor of its new cell (`dig::settled`), and it is **as much as
    // there was**: three quarters of a drift is three quarters of a
    // drift. It used to land whole, which was a quarter of sand made
    // out of nothing, and once a handful could be heaped over a hole
    // (`build`) it was four.
    use primitive_shared::dig;
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    let bitten = dig::next_bite(BLOCK_SAND, dig::Side::NegZ).unwrap();
    world.put(0, 6, 0, bitten);

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 6, 0);
    settle(&mut sim, &world, 400);

    assert_eq!(world.get(0, 6, 0), BLOCK_AIR, "the bitten drift never left its cell");
    let landed = world.get(0, 1, 0);
    assert_eq!(landed, dig::settled(bitten), "what landed is {landed:#x}");
    assert_eq!(dig::left(landed), dig::left(bitten), "the fall changed how much sand there was");
    assert!(matches!(dig::bite(landed), Some((dig::Side::PosY, _))), "it did not land lying on its floor");
}

#[test]
fn work_per_pass_is_bounded() {
    // A big excavation must not turn one tick into an unbounded loop.
    let world = TestWorld::default();
    let mut sim = FallingBlocks::new();
    for i in 0..(MAX_CHECKS_PER_PASS as i32 * 3) {
        world.put(i, 20, 0, BLOCK_SAND);
        sim.on_block_changed(i, 20, 0);
    }
    let before = sim.pending();
    sim.step(&world, TICK);
    assert!(
        sim.pending() > 0,
        "a single pass should not have drained a queue this big"
    );
    assert!(sim.pending() < before + MAX_CHECKS_PER_PASS);
}

#[test]
fn the_queue_cannot_grow_without_limit() {
    let mut sim = FallingBlocks::new();
    for i in 0..(MAX_QUEUE as i32 + 5000) {
        sim.on_block_changed(i, 30, 0);
    }
    assert!(sim.pending() <= MAX_QUEUE);
}

#[test]
fn leaving_the_grid_and_landing_are_both_reported() {
    // Clients need the vacated cell and, later, the filled one --
    // otherwise the block appears to duplicate or vanish.
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    world.put(0, 3, 0, BLOCK_SAND);

    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 3, 0);

    let leaving = sim.step(&world, TICK);
    assert_eq!(leaving.len(), 1);
    assert_eq!(leaving[0].block_id, BLOCK_AIR);
    assert_eq!(leaving[0].global_y, 3);

    let rest = settle(&mut sim, &world, 500);
    let landing = rest
        .iter()
        .find(|c| c.block_id == BLOCK_SAND)
        .expect("no landing reported");
    assert_eq!(landing.global_y, 1);
}

// ---- rock that has been let go of ----

use primitive_shared::types::{BLOCK_DIRT, BLOCK_LOG, BLOCK_PLANKS, BLOCK_TORCH_LIT};

/// The height the galleries below are dug at, and the roof over
/// them. The mass runs from the floor of the world to `TOP`.
const ROOM_Y: i32 = 5;
const ROOF_Y: i32 = ROOM_Y + 1;
const TOP: i32 = 9;

/// A solid mass of `block`, `half` cells each way from the origin
/// and `TOP` high. Everything the digging tests start from.
fn mass(world: &TestWorld, block: BlockId, half: i32) {
    for x in -half..=half {
        for z in -half..=half {
            for y in 0..=TOP {
                world.put(x, y, z, block);
            }
        }
    }
}

/// Hollows out a room `radius` cells each way, two high with its
/// top at `ROOM_Y`, *without telling the simulation* -- the way the
/// world generator makes a cave. `keep` is one cell of the top row
/// left in place for a test to dig out afterwards.
///
/// Two high because a mine is: a room one block high has nowhere for
/// a fallen roof cell to go but the hole it fell into, where it
/// stands floor to ceiling and props the roof beside it. That is
/// correct and it is what the first version of these tests measured
/// by mistake.
fn carve(world: &TestWorld, radius: i32, keep: Option<(i32, i32)>) {
    for x in -radius..=radius {
        for z in -radius..=radius {
            world.put(x, ROOM_Y - 1, z, BLOCK_AIR);
            if keep == Some((x, z)) {
                continue;
            }
            world.put(x, ROOM_Y, z, BLOCK_AIR);
        }
    }
}

/// A player's pick: the block goes, and the simulation is told
/// exactly what an edit tells it.
fn mine(world: &TestWorld, sim: &mut FallingBlocks, x: i32, y: i32, z: i32) {
    world.set(x, y, z, BLOCK_AIR);
    sim.on_block_changed(x, y, z);
}

/// Cells at height `y` within `half` of the origin holding `block`.
fn count_at(world: &TestWorld, block: BlockId, half: i32, y: i32) -> usize {
    let mut n = 0;
    for x in -half..=half {
        for z in -half..=half {
            if world.get(x, y, z) == block {
                n += 1;
            }
        }
    }
    n
}

/// Every cell of `block` in the mass, at any height.
fn total(world: &TestWorld, block: BlockId, half: i32) -> usize {
    (0..CHUNK_SIZE_Y as i32)
        .map(|y| count_at(world, block, half, y))
        .sum()
}

#[test]
fn mining_out_the_last_cell_of_a_wide_gallery_brings_the_roof_down() {
    // Five wide, five long, one cell of stone left in the middle of
    // the room: the fifth cell across. Taking it out is what makes
    // the span five, and five is one more than stone holds.
    let world = TestWorld::default();
    let mut sim = FallingBlocks::new();
    mass(&world, BLOCK_STONE, 6);
    carve(&world, 2, Some((0, 0)));
    let before = total(&world, BLOCK_STONE, 6);

    mine(&world, &mut sim, 0, ROOM_Y, 0);
    settle(&mut sim, &world, 2000);

    assert_eq!(
        world.get(0, ROOF_Y, 0),
        BLOCK_AIR,
        "the roof over the dug cell stayed up"
    );
    assert_eq!(
        world.get(0, ROOM_Y - 1, 0),
        BLOCK_STONE,
        "the roof should be lying on the floor under the dug cell"
    );
    assert!(
        count_at(&world, BLOCK_AIR, 2, ROOF_Y) > 1,
        "the roof around the hole should have followed it down"
    );
    assert_eq!(sim.entity_count(), 0, "something never landed");
    assert_eq!(
        total(&world, BLOCK_STONE, 6),
        before - 1,
        "a collapse moves stone; it does not make or lose any (the one is the block that was mined)"
    );
}

#[test]
fn a_narrow_tunnel_in_stone_holds() {
    // Two high, one wide, the whole width of the mass -- the
    // ordinary way anyone gets anywhere underground. The first
    // version measured the span the long way and dropped the roof
    // of this on the fifth block.
    let world = TestWorld::default();
    let mut sim = FallingBlocks::new();
    mass(&world, BLOCK_STONE, 6);

    let mut changes = Vec::new();
    for x in -6..=6 {
        mine(&world, &mut sim, x, ROOM_Y, 0);
        mine(&world, &mut sim, x, ROOM_Y + 1, 0);
        changes.extend(settle(&mut sim, &world, 200));
    }

    assert!(changes.is_empty(), "something moved: {changes:?}");
    for x in -6..=6 {
        assert_eq!(world.get(x, ROOM_Y + 2, 0), BLOCK_STONE, "roof gone at x={x}");
    }
}

#[test]
fn clay_lets_go_sooner_than_stone() {
    // The same three-wide room in each. Stone holds four; clay
    // holds two. Clay rather than dirt since dirt falls like sand
    // (`BlockDef::falls`): a dirt roof over a dug hole is not a roof
    // that lets go, it is earth pouring in, and that is
    // `dug_earth_pours_into_the_hole_like_sand`.
    for (material, should_fall) in [(BLOCK_STONE, false), (BLOCK_CLAY, true)] {
        let world = TestWorld::default();
        let mut sim = FallingBlocks::new();
        mass(&world, material, 6);
        carve(&world, 1, Some((0, 0)));

        mine(&world, &mut sim, 0, ROOM_Y, 0);
        settle(&mut sim, &world, 2000);

        let roof = world.get(0, ROOF_Y, 0);
        if should_fall {
            assert_eq!(roof, BLOCK_AIR, "a three-wide clay roof should have come down");
        } else {
            assert_eq!(roof, material, "a three-wide stone roof should have held");
        }
    }
}

#[test]
fn dug_earth_pours_into_the_hole_like_sand() {
    // "Сделай землю и любые сыпучие блоки такими же как песок": a
    // mass of earth over a dug-out cell does not stand over it, it
    // runs down into it until the hole is full.
    let world = TestWorld::default();
    let mut sim = FallingBlocks::new();
    mass(&world, BLOCK_DIRT, 6);
    carve(&world, 1, Some((0, 0)));
    mine(&world, &mut sim, 0, ROOM_Y, 0);
    settle(&mut sim, &world, 2000);
    assert_eq!(world.get(0, ROOM_Y, 0), BLOCK_DIRT, "the dug cell under a mass of earth stayed open");
}

#[test]
fn a_log_standing_under_the_roof_holds_it_up() {
    // The five-wide room that falls in the first test, with one log
    // stood floor to ceiling at the edge of the span. The run of
    // open cells under the roof stops at it, and four is a span
    // stone holds.
    let world = TestWorld::default();
    let mut sim = FallingBlocks::new();
    mass(&world, BLOCK_STONE, 6);
    carve(&world, 2, Some((0, 0)));
    world.put(2, ROOM_Y, 0, BLOCK_LOG);

    mine(&world, &mut sim, 0, ROOM_Y, 0);
    let changes = settle(&mut sim, &world, 2000);

    assert!(changes.is_empty(), "the prop was ignored: {changes:?}");
    assert_eq!(world.get(0, ROOF_Y, 0), BLOCK_STONE);
}

#[test]
fn a_plank_laid_in_the_roof_holds_it_up() {
    // The other kind of prop: not under the span but in the roof.
    // A run is only counted under rock that could fall, and a plank
    // cannot, so the beam ends the span the way a pillar does.
    let world = TestWorld::default();
    let mut sim = FallingBlocks::new();
    mass(&world, BLOCK_STONE, 6);
    carve(&world, 2, Some((0, 0)));
    world.put(2, ROOF_Y, 0, BLOCK_PLANKS);

    mine(&world, &mut sim, 0, ROOM_Y, 0);
    let changes = settle(&mut sim, &world, 2000);

    assert!(changes.is_empty(), "the beam was ignored: {changes:?}");
    assert_eq!(world.get(0, ROOF_Y, 0), BLOCK_STONE);
}

#[test]
fn a_natural_cave_does_not_fall_in_until_somebody_digs() {
    // An eleven-wide cavern the generator made, three high, with
    // nobody having told the simulation anything. It has to stay
    // up: through time, through a torch being put up under the
    // roof, through a wall being notched four cells wide -- and
    // come down at the fifth, which is the dig that made a span.
    let world = TestWorld::default();
    let mut sim = FallingBlocks::new();
    mass(&world, BLOCK_STONE, 8);
    for x in -5..=5 {
        for z in -5..=5 {
            for y in ROOM_Y - 2..=ROOM_Y {
                world.put(x, y, z, BLOCK_AIR);
            }
        }
    }
    let roof_before = count_at(&world, BLOCK_STONE, 8, ROOF_Y);

    let mut changes = Vec::new();
    for _ in 0..100 {
        changes.extend(sim.step(&world, TICK));
    }
    assert!(changes.is_empty(), "the cavern fell in on its own: {changes:?}");

    // A torch under the roof is a change to a cell, not a hole in it.
    world.put(0, ROOM_Y, 0, BLOCK_TORCH_LIT);
    sim.on_block_changed(0, ROOM_Y, 0);
    let changes = settle(&mut sim, &world, 200);
    assert!(changes.is_empty(), "placing a torch brought the roof down: {changes:?}");

    // Notch the east wall at roof height, one cell at a time.
    for z in -2..=1 {
        mine(&world, &mut sim, 6, ROOM_Y, z);
        let changes = settle(&mut sim, &world, 200);
        assert!(changes.is_empty(), "a notch {} wide fell in: {changes:?}", z + 3);
    }
    assert_eq!(count_at(&world, BLOCK_STONE, 8, ROOF_Y), roof_before);

    mine(&world, &mut sim, 6, ROOM_Y, 2);
    settle(&mut sim, &world, 2000);
    assert_eq!(
        world.get(6, ROOF_Y, 2),
        BLOCK_AIR,
        "the fifth cell of the notch should have brought its roof down"
    );
    assert!(
        count_at(&world, BLOCK_STONE, 8, ROOF_Y) < roof_before - 1,
        "the roof beside the notch should have followed"
    );
}

/// **A hut stands and a hall does not.** A plank roof laid over a
/// room six across holds itself once the post in the middle is
/// taken out; the same roof over a room nine across comes in. This
/// is the whole of what boards being structural means, and the two
/// halves have to be one test, because a rule that only ever drops
/// things is indistinguishable from a rule that is too strict.
#[test]
fn a_plank_roof_spans_a_hut_and_falls_in_a_hall() {
    use primitive_shared::types::BLOCK_PLANKS;
    // Five across holds (a hut), nine does not (a hall). The rule is
    // `Looseness::Built::max_span`, and the cell counted is the run
    // under the roof including itself -- so six is the last width
    // that stands on nothing.
    for (half_width, comes_down) in [(2, false), (4, true)] {
        let world = TestWorld::default();
        let mut sim = FallingBlocks::new();
        // Walls of stone, a floor of stone, a roof of boards, and
        // one post of boards holding the middle of it.
        mass(&world, BLOCK_STONE, 12);
        for x in -half_width..=half_width {
            for z in -half_width..=half_width {
                world.put(x, ROOM_Y - 1, z, BLOCK_AIR);
                world.put(x, ROOM_Y, z, BLOCK_AIR);
                world.put(x, ROOF_Y, z, BLOCK_PLANKS);
            }
        }
        world.put(0, ROOM_Y, 0, BLOCK_PLANKS);

        mine(&world, &mut sim, 0, ROOM_Y, 0);
        settle(&mut sim, &world, 5000);

        let roof_gone = world.get(0, ROOF_Y, 0) == BLOCK_AIR;
        assert_eq!(
            roof_gone, comes_down,
            "a room {} across: the roof {} come down",
            half_width * 2 + 1,
            if roof_gone { "did" } else { "did not" }
        );
    }
}

/// **A peg is what makes the hall stand.** The same nine-wide room
/// whose roof came in above, with the boards over the missing post
/// fastened: nothing falls. A pegged board is not a material that
/// can be let go (`material_looseness` does not know it), and it
/// ends the span its neighbours measure across (`span_under` reads
/// it as bearing), so one peg does two jobs and both are the point.
#[test]
fn a_peg_holds_a_span_no_plain_board_would() {
    use primitive_shared::types::{BLOCK_PEGGED_PLANKS, BLOCK_PLANKS};
    let world = TestWorld::default();
    let mut sim = FallingBlocks::new();
    mass(&world, BLOCK_STONE, 12);
    for x in -4..=4 {
        for z in -4..=4 {
            world.put(x, ROOM_Y - 1, z, BLOCK_AIR);
            world.put(x, ROOM_Y, z, BLOCK_AIR);
            world.put(x, ROOF_Y, z, BLOCK_PLANKS);
        }
    }
    // The joint over the post, fastened -- one cell, driven by hand.
    world.put(0, ROOF_Y, 0, BLOCK_PEGGED_PLANKS);
    world.put(0, ROOM_Y, 0, BLOCK_PLANKS);

    mine(&world, &mut sim, 0, ROOM_Y, 0);
    settle(&mut sim, &world, 5000);

    assert_eq!(
        world.get(0, ROOF_Y, 0),
        BLOCK_PEGGED_PLANKS,
        "the pegged board itself let go"
    );
    for x in -4..=4 {
        for z in -4..=4 {
            assert_ne!(
                world.get(x, ROOF_Y, z),
                BLOCK_AIR,
                "({x}, {z}) fell out of a roof a peg was holding"
            );
        }
    }
}

#[test]
fn a_collapse_stops_after_the_cap() {
    // A gallery far wider than any span, in stone and in dirt. The
    // roof comes down within `MAX_COLLAPSE_REACH` hops of the dug
    // cell and nowhere else -- however unsupported the rest of it
    // is -- and the layer above the roof stays where it was in
    // stone. Without the cap this test does not finish: every ring
    // finds the next one just as unsupported.
    let reach = MAX_COLLAPSE_REACH as i32;
    for material in [BLOCK_STONE, BLOCK_CLAY] {
        let world = TestWorld::default();
        let mut sim = FallingBlocks::new();
        mass(&world, material, 24);
        carve(&world, 20, Some((0, 0)));

        mine(&world, &mut sim, 0, ROOM_Y, 0);
        settle(&mut sim, &world, 5000);

        let mut fallen = 0;
        for x in -24..=24 {
            for z in -24..=24 {
                for y in ROOF_Y..=TOP {
                    if world.get(x, y, z) == BLOCK_AIR {
                        fallen += 1;
                        assert!(
                            x.abs() + z.abs() <= reach,
                            "{material:#x}: ({x}, {y}, {z}) fell, {} hops from the dig",
                            x.abs() + z.abs()
                        );
                    }
                }
            }
        }
        if material == BLOCK_STONE {
            // 1 + 4 + 8: the Manhattan ball of radius two, and only
            // the roof layer.
            assert_eq!(fallen, 13, "stone: a different patch came down");
            assert_eq!(count_at(&world, BLOCK_STONE, 24, ROOF_Y + 1), 49 * 49);
        } else {
            assert!(fallen >= 13, "clay: {fallen} cells fell, fewer than stone");
        }
        // The chain upward is bounded too, and the reason is the
        // order of work: the first cell of any layer to go is
        // judged with everything beside it still in place, so it
        // never takes the cell above it with it -- each layer loses
        // fewer cells than the one under it and the chimney closes.
        // Dirt, with a span of two, loses seven of the layer above
        // the roof and one of the layer above that; stone loses
        // nothing above the roof. Three layers up, both are whole.
        assert_eq!(
            count_at(&world, material, 24, ROOF_Y + 3),
            49 * 49,
            "{material:#x}: the collapse climbed"
        );
        assert_eq!(sim.entity_count(), 0, "{material:#x}: something never landed");
    }
}

#[test]
fn a_tongue_of_stone_with_one_neighbour_drops_when_dug_under_but_a_corner_with_two_stays() {
    // A ledge two long sticking out of a wall, each cell resting on
    // a block of its own. Dig out from under the tip: it has one
    // neighbour and goes; the cell between it and the wall has two,
    // is still standing on something, and stays.
    let world = TestWorld::default();
    let mut sim = FallingBlocks::new();
    for x in -3..=3 {
        world.put(x, 0, 0, BLOCK_STONE); // floor
    }
    for y in 1..=8 {
        world.put(2, y, 0, BLOCK_STONE); // wall
    }
    world.put(1, 6, 0, BLOCK_STONE);
    world.put(0, 6, 0, BLOCK_STONE); // the tip
    world.put(1, 5, 0, BLOCK_STONE);
    world.put(0, 5, 0, BLOCK_STONE); // under the tip, about to go

    mine(&world, &mut sim, 0, 5, 0);
    settle(&mut sim, &world, 500);

    assert_eq!(world.get(0, 6, 0), BLOCK_AIR, "the tip should have dropped");
    assert_eq!(world.get(0, 1, 0), BLOCK_STONE, "...onto the floor");
    assert_eq!(world.get(1, 6, 0), BLOCK_STONE, "the corner should have stayed");
    for y in 1..=8 {
        assert_eq!(world.get(2, y, 0), BLOCK_STONE, "the wall lost a block at y={y}");
    }
}

/// Drops one block from `from_y` onto a body, stepping and asking
/// about blows every tick until it has landed. The floor is at
/// y = 0, so a standing body's feet are at 1.
fn drop_onto(block: BlockId, from_y: i32, body: Body, dt: f32) -> Vec<Blow> {
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    let mut sim = FallingBlocks::new();
    sim.entities.push(FallingEntity::new(1, block, 0, from_y, 0));
    let mut blows = Vec::new();
    for _ in 0..500 {
        sim.step(&world, dt);
        blows.extend(sim.strikes(&[body]));
        if sim.entity_count() == 0 {
            break;
        }
    }
    assert_eq!(sim.entity_count(), 0, "the fixture never landed");
    blows
}

fn standing_player() -> Body {
    Body {
        kind: BodyKind::Player,
        id: 7,
        feet: (0.5, 1.0, 0.5),
        half_width: 0.3,
        height: 1.8,
    }
}

#[test]
fn a_block_that_lands_on_a_player_hurts_them_in_proportion_to_the_fall() {
    let near = drop_onto(BLOCK_STONE, 5, standing_player(), TICK);
    let far = drop_onto(BLOCK_STONE, 8, standing_player(), TICK);
    assert_eq!(near.len(), 1, "one block is one blow, however many ticks it takes: {near:?}");
    assert_eq!(far.len(), 1, "one block is one blow, however many ticks it takes: {far:?}");
    assert_eq!((near[0].kind, near[0].id), (BodyKind::Player, 7));
    assert!(
        far[0].damage > near[0].damage,
        "further should hurt more: {} from 8 against {} from 5",
        far[0].damage,
        near[0].damage
    );
    // Stone from three cells above the head: half of twenty, give
    // or take -- badly hurt and alive.
    let three = drop_onto(BLOCK_STONE, 6, standing_player(), TICK)[0].damage;
    assert!((7.0..14.0).contains(&three), "stone from three blocks did {three}");
    assert_eq!(near[0].block, BLOCK_STONE);
    assert_eq!(crush_cause(near[0].block), "was crushed by falling rock");
}

#[test]
fn a_block_of_dirt_from_directly_overhead_stings_rather_than_wounds() {
    // The floor of one block fallen is what makes this hurt at all:
    // the block has moved a fifth of a cell by the time it touches
    // the head.
    let blows = drop_onto(BLOCK_DIRT, 3, standing_player(), TICK);
    assert_eq!(blows.len(), 1, "{blows:?}");
    assert_eq!(blows[0].fallen, MIN_CRUSH_FALL);
    assert!(
        blows[0].damage > 1.0 && blows[0].damage < 2.5,
        "dirt from overhead did {}",
        blows[0].damage
    );
    assert_eq!(crush_cause(blows[0].block), "was buried under falling earth");
}

#[test]
fn no_block_can_take_more_than_the_cap_in_one_blow() {
    let blows = drop_onto(BLOCK_STONE, 60, standing_player(), TICK);
    assert_eq!(blows.len(), 1);
    assert_eq!(blows[0].damage, MAX_CRUSH_DAMAGE);
}

#[test]
fn a_block_falling_past_somebody_who_is_not_under_it_misses() {
    let mut beside = standing_player();
    beside.feet = (1.5, 1.0, 0.5); // the next cell over
    assert!(drop_onto(BLOCK_STONE, 8, beside, TICK).is_empty());
    // ...and the block a player is standing on, sliding out from
    // under them, is touching them and not on them.
    let mut on_top = standing_player();
    on_top.feet = (0.5, 9.0, 0.5);
    assert!(drop_onto(BLOCK_SAND, 8, on_top, TICK).is_empty());
}

#[test]
fn a_block_that_lands_in_the_same_tick_it_reaches_somebody_still_hits_them() {
    // A short body and a big timestep, so the block's last move
    // both enters the body and puts it on the floor. Before landings
    // were kept for `strikes`, the block was gone from the entity
    // list before anyone asked and the hit was never counted.
    let body = Body {
        kind: BodyKind::Animal,
        id: 3,
        feet: (0.5, 1.0, 0.5),
        half_width: 0.3,
        height: 0.3,
    };
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    let mut sim = FallingBlocks::new();
    let mut entity = FallingEntity::new(1, BLOCK_STONE, 0, 2, 0);
    entity.y = 2.3;
    entity.prev_y = 2.3;
    sim.entities.push(entity);

    sim.step(&world, 0.5);
    assert!(
        sim.strikes(&[body]).is_empty(),
        "the first step stops short of the body"
    );
    sim.step(&world, 0.5);
    assert_eq!(sim.entity_count(), 0, "the fixture should have landed on the second step");
    let blows = sim.strikes(&[body]);
    assert_eq!(blows.len(), 1, "{blows:?}");
    assert_eq!((blows[0].kind, blows[0].id), (BodyKind::Animal, 3));
    assert_eq!(world.get(0, 1, 0), BLOCK_STONE);
    // Asked again, it is gone: a landing is reported once.
    assert!(sim.strikes(&[body]).is_empty());
}

#[test]
fn sand_falling_onto_fallen_snow_presses_it_out_and_lies_on_the_ground_under_it() {
    // The bug: the snow layer was stepped over like stone, and the sand
    // stood in the cell over it with daylight under it.
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    world.put(0, 1, 0, primitive_shared::dig::lowered(primitive_shared::types::BLOCK_SNOW, 1));
    world.put(0, 10, 0, BLOCK_SAND);
    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 10, 0);
    settle(&mut sim, &world, 100);
    assert_eq!(world.get(0, 1, 0), BLOCK_SAND, "the sand did not come down through the snow");
    assert_eq!(world.get(0, 2, 0), BLOCK_AIR, "the sand stood over the snow");
}

#[test]
fn a_block_falling_onto_a_lip_packs_the_lip_whole_rather_than_hanging_over_it() {
    // The spoil of a landslide comes down slopes of lips; it hung a quarter
    // or more over each one.
    let world = TestWorld::default();
    world.put(0, 0, 0, BLOCK_STONE);
    world.put(0, 1, 0, primitive_shared::dig::lowered(primitive_shared::types::BLOCK_GRASS, 1));
    world.put(0, 10, 0, BLOCK_SAND);
    let mut sim = FallingBlocks::new();
    sim.on_block_changed(0, 10, 0);
    settle(&mut sim, &world, 100);
    assert_eq!(world.get(0, 2, 0), BLOCK_SAND, "the sand did not land on the lip");
    assert!(
        primitive_shared::types::has_full_top(world.get(0, 1, 0)),
        "the lip under the sand was left a lip: {}",
        primitive_shared::types::block_name(world.get(0, 1, 0))
    );
}
