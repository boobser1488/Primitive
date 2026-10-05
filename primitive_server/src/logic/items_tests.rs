

/// **A log does not lie on the bottom of a river.**
///
/// Dropped things fell through water exactly as they fall through
/// air, which put timber, torches and wool on the lake bed -- the
/// one thing every player knows is wrong. What decides it is
/// density, and this checks the three cases that matter: something
/// lighter than water comes up, something heavier goes down, and the
/// one that is *nearly* water settles instead of shooting out.
#[test]
fn what_floats_comes_up_and_what_sinks_goes_down() {
    use primitive_shared::types::{
        density, floats, BLOCK_FAT, BLOCK_IRON_INGOT, BLOCK_LOG, BLOCK_STONE, BLOCK_WOOL,
        WATER_DENSITY,
    };
    assert!(floats(BLOCK_LOG), "timber should float");
    assert!(floats(BLOCK_WOOL), "a fleece should float");
    assert!(floats(BLOCK_FAT), "tallow is skimmed off the top of the pot");
    assert!(!floats(BLOCK_STONE), "rock should not");
    assert!(!floats(BLOCK_IRON_INGOT), "iron least of all");

    // Fat is the near case: it floats, and only just, so the rise
    // has to be gentle or it behaves like cork.
    let gentle = (1.0 - WATER_DENSITY / density(BLOCK_FAT)).abs();
    let cork = (1.0 - WATER_DENSITY / density(BLOCK_LOG)).abs();
    assert!(
        gentle * 3.0 < cork,
        "tallow rises at {gentle:.2} of gravity and timber at {cork:.2}"
    );
    // ...and nothing anywhere is denser than iron or lighter than
    // the grass family, which is the range the arithmetic assumes.
    for id in primitive_shared::types::ALL_BLOCK_IDS.iter().map(|(id, _)| *id) {
        let d = density(id);
        assert!(
            (100.0..=9000.0).contains(&d),
            "{} has a density of {d}",
            primitive_shared::types::block_name(id)
        );
    }
}

use primitive_shared::inventory::MAX_STACK;
use super::*;
use primitive_shared::types::{collision_height, BLOCK_DIRT, BLOCK_STONE};

fn now() -> Instant {
    Instant::now()
}

/// A spawn timestamp old enough that the drop is collectable by
/// anyone who did not throw it.
///
/// Most of these tests are about collision, merging or collection
/// rather than about the delay, and a drop that spawned this instant
/// is not collectable by anybody -- see `PICKUP_ARM_DELAY`.
fn settled() -> Instant {
    Instant::now() - PICKUP_ARM_DELAY - Duration::from_millis(50)
}

/// A world with nothing in it; items fall forever.
fn empty_world() -> World {
    World::new(1, 256)
}

/// A world with a solid floor at y = 0..=9 and a wall at x >= 8.
fn walled_world() -> World {
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_STONE, CHUNK_VOLUME};
    let world = World::new(1, 256);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for y in 0..10 {
        for z in 0..16 {
            for x in 0..16 {
                blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
            }
        }
    }
    for y in 10..16 {
        for z in 0..16 {
            for x in 8..16 {
                blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
            }
        }
    }
    world.insert(Chunk {
        pos: ChunkPos::new(0, 0),
        blocks,
    });
    world
}

#[test]
fn an_apple_falls_through_the_canopy_it_grew_in() {
    // **What a player sees when this breaks**: they knock an apple
    // out of a tree, it lands on the leaves a block below and sits
    // there at head height in the middle of a canopy, out of reach
    // unless they climb after it. Leaves are still solid for
    // everything else -- a player may stand on the same treetop --
    // so this is the item's rule and nothing more. See
    // `types::is_canopy`.
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_LEAVES, CHUNK_VOLUME};
    let world = World::new(1, 256);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..16 {
        for x in 0..16 {
            // A floor...
            blocks[Chunk::index(x, 9, z)] = BLOCK_STONE;
            // ...and a canopy three blocks over it.
            blocks[Chunk::index(x, 13, z)] = BLOCK_LEAVES;
        }
    }
    world.insert(Chunk {
        pos: ChunkPos::new(0, 0),
        blocks,
    });

    let mut items = Items::new();
    assert!(items.spawn(
        primitive_shared::types::BLOCK_APPLE,
        1,
        (8.5, 16.0, 8.5),
        (0.0, 0.0, 0.0),
        None,
        settled(),
    ));
    for _ in 0..200 {
        items.step(&world, 1.0 / 20.0, now());
    }
    let resting = items.iter().next().expect("the apple vanished").position.1;
    assert!(
        resting < 13.0,
        "the apple came to rest at {resting}, which is in the canopy rather than under it"
    );
    // ...and it did stop, on the floor, rather than falling out of
    // the world: a rule that let items through everything would
    // pass this test by deleting the game.
    assert!(resting > 9.0, "the apple fell through the floor as well");
}

#[test]
fn a_dropped_stack_appears_in_the_world() {
    let mut items = Items::new();
    assert!(items.is_empty());
    assert!(items.spawn(BLOCK_STONE, 3, (0.0, 20.0, 0.0), (0.0, 0.0, 0.0), None, now()));
    assert_eq!(items.len(), 1);

    let states = items.states();
    assert_eq!(states.len(), 1);
    assert_eq!(
        states[0].kind,
        EntityKind::Item {
            block: BLOCK_STONE,
            count: 3
        }
    );
}

#[test]
fn dropping_nothing_is_not_a_drop() {
    let mut items = Items::new();
    assert!(!items.spawn(BLOCK_STONE, 0, (0.0, 0.0, 0.0), (0.0, 0.0, 0.0), None, now()));
    assert!(items.is_empty());
}

#[test]
fn items_fall() {
    let world = empty_world();
    let mut items = Items::new();
    items.spawn(BLOCK_STONE, 1, (0.0, 40.0, 0.0), (0.0, 0.0, 0.0), None, now());
    let start = items.iter().next().unwrap().position.1;
    for _ in 0..30 {
        items.step(&world, 1.0 / 20.0, now());
    }
    assert!(
        items.iter().next().unwrap().position.1 < start,
        "the drop hung in the air"
    );
}

#[test]
fn a_walking_player_picks_things_up() {
    let mut items = Items::new();
    items.spawn(BLOCK_STONE, 4, (0.0, 1.0, 0.0), (0.0, 0.0, 0.0), None, settled());

    let mut got = 0;
    items.collect_near(1, (0.0, 0.5, 0.0), now(), |_, count, _| {
        got += count;
        count
    });
    assert_eq!(got, 4);
    assert!(items.is_empty(), "a fully collected stack stayed in the world");
}

#[test]
fn nothing_can_be_picked_up_the_instant_it_appears() {
    // Mining a seam used to fill the pack with blocks that never
    // visibly existed: the drop spawned and was absorbed on the same
    // tick the block broke. A drop has to be *there* first.
    let mut items = Items::new();
    let dropped = now();
    items.spawn(BLOCK_STONE, 4, (0.0, 1.0, 0.0), (0.0, 0.0, 0.0), None, dropped);

    let mut got = 0;
    let collect = |items: &mut Items, at: Instant, got: &mut u32| {
        items.collect_near(1, (0.0, 0.5, 0.0), at, |_, count, _| {
            *got += count;
            count
        });
    };
    collect(&mut items, dropped, &mut got);
    assert_eq!(got, 0, "a drop was absorbed the moment it appeared");
    collect(&mut items, dropped + PICKUP_ARM_DELAY / 2, &mut got);
    assert_eq!(got, 0, "the delay ran out early");

    collect(
        &mut items,
        dropped + PICKUP_ARM_DELAY + Duration::from_millis(1),
        &mut got,
    );
    assert_eq!(got, 4, "the drop never became collectable");
}

#[test]
fn a_distant_player_picks_up_nothing() {
    let mut items = Items::new();
    items.spawn(BLOCK_STONE, 4, (0.0, 1.0, 0.0), (0.0, 0.0, 0.0), None, now());
    let mut got = 0;
    items.collect_near(1, (40.0, 1.0, 40.0), now(), |_, count, _| {
        got += count;
        count
    });
    assert_eq!(got, 0);
    assert_eq!(items.len(), 1);
}

#[test]
fn a_full_pack_leaves_the_rest_on_the_ground() {
    // The whole reason `collect_near` asks how much was taken: an
    // inventory that could only fit two of a stack of five must
    // leave three lying there rather than eating them.
    let mut items = Items::new();
    items.spawn(BLOCK_STONE, 5, (0.0, 1.0, 0.0), (0.0, 0.0, 0.0), None, settled());
    items.collect_near(1, (0.0, 0.5, 0.0), now(), |_, _, _| 2);
    assert_eq!(items.len(), 1, "the remainder vanished");
    assert_eq!(items.iter().next().unwrap().count, 3);
}

#[test]
fn you_do_not_instantly_pick_up_what_you_just_threw() {
    // Otherwise throwing something out is undone on the same tick:
    // it spawns on top of the thrower.
    let mut items = Items::new();
    let spawned = now();
    items.spawn(BLOCK_DIRT, 1, (0.0, 1.0, 0.0), (0.0, 0.0, 0.0), Some(7), spawned);

    // Long enough for anyone else, not long enough for the thrower.
    let later = spawned + PICKUP_ARM_DELAY + Duration::from_millis(10);
    assert!(later < spawned + PICKUP_DELAY, "the two delays should differ");

    let mut got = 0;
    items.collect_near(7, (0.0, 0.5, 0.0), later, |_, c, _| {
        got += c;
        c
    });
    assert_eq!(got, 0, "the thrower picked it straight back up");

    items.collect_near(9, (0.0, 0.5, 0.0), later, |_, c, _| {
        got += c;
        c
    });
    assert_eq!(got, 1, "another player could not pick up a settled drop");
}

#[test]
fn the_thrower_takes_it_back_by_walking_away_and_back_over_it() {
    let mut items = Items::new();
    let spawned = Instant::now() - PICKUP_DELAY - Duration::from_millis(50);
    items.spawn(BLOCK_DIRT, 1, (0.0, 1.0, 0.0), (0.0, 0.0, 0.0), Some(7), spawned);
    let mut got = 0;
    let mut take = |_: BlockId, c: u32, _: u32| {
        got += c;
        c
    };
    // Standing where it was thrown from, past the delay: still thrown.
    items.collect_near(7, (0.0, 0.5, 0.0), Instant::now(), &mut take);
    // A step out of reach, and back over it.
    items.collect_near(7, (2.5, 0.5, 0.0), Instant::now(), &mut take);
    items.collect_near(7, (0.0, 0.5, 0.0), Instant::now(), &mut take);
    assert_eq!(got, 1, "walking away and back over a throw did not pick it up");
}

#[test]
fn the_thrower_takes_it_back_by_walking_onto_it_without_ever_leaving_reach() {
    let mut items = Items::new();
    let spawned = Instant::now() - PICKUP_DELAY - Duration::from_millis(50);
    items.spawn(BLOCK_DIRT, 1, (1.2, 1.0, 0.0), (0.0, 0.0, 0.0), Some(7), spawned);
    let mut got = 0;
    let mut take = |_: BlockId, c: u32, _: u32| {
        got += c;
        c
    };
    // Thrown a little ahead, within reach of where it was thrown from...
    items.collect_near(7, (0.0, 0.5, 0.0), Instant::now(), &mut take);
    // ...and walked onto, never a step out of reach of it.
    items.collect_near(7, (0.6, 0.5, 0.0), Instant::now(), &mut take);
    items.collect_near(7, (1.2, 0.5, 0.0), Instant::now(), &mut take);
    assert_eq!(got, 1, "walking onto a throw did not pick it up");
}

/// **The firepit's own bug**: sticks thrown down at the feet came back
/// into the pack before the flint could strike them.
#[test]
fn a_throw_stays_on_the_ground_while_its_thrower_stands_over_it() {
    let mut items = Items::new();
    let spawned = Instant::now() - PICKUP_DELAY * 5;
    items.spawn(BLOCK_DIRT, 1, (0.0, 1.0, 0.0), (0.0, 0.0, 0.0), Some(7), spawned);
    let mut got = 0;
    items.collect_near(7, (0.0, 0.5, 0.0), Instant::now(), |_, c, _| {
        got += c;
        c
    });
    assert_eq!(got, 0, "a thrower standing still picked their throw back up");
    // ...but not for ever: a stack forgotten underfoot comes back.
    items.collect_near(7, (0.0, 0.5, 0.0), spawned + RECLAIM_AFTER, |_, c, _| {
        got += c;
        c
    });
    assert_eq!(got, 1, "a throw left underfoot a minute never came back");
}

#[test]
fn litter_expires() {
    let world = empty_world();
    let mut items = Items::new();
    let long_ago = Instant::now() - LIFETIME - Duration::from_secs(1);
    items.spawn(BLOCK_STONE, 1, (0.0, 1.0, 0.0), (0.0, 0.0, 0.0), None, long_ago);
    items.step(&world, 1.0 / 20.0, Instant::now());
    assert!(items.is_empty(), "an ancient drop is still there");
    assert_eq!(items.stats().2, 1);
}

#[test]
fn an_item_thrown_at_a_wall_stays_out_of_it() {
    // The first version only resolved the vertical axis, so anything
    // thrown horizontally walked straight into the wall and settled
    // inside it -- unreachable, and alive for its whole lifetime.
    let world = walled_world();
    let mut items = Items::new();
    items.spawn(
        BLOCK_STONE,
        1,
        (4.0, 11.0, 4.0),
        (1.0, 0.0, 0.0),
        None,
        now(),
    );
    for _ in 0..200 {
        items.step(&world, 1.0 / 20.0, now());
    }
    let item = items.iter().next().expect("the drop vanished");
    assert!(
        !blocked(&world, item.position),
        "the drop ended up inside a block at {:?}",
        item.position
    );
}

#[test]
fn drops_of_the_same_block_pile_into_one() {
    // Sixty entities for a mined seam is both litter on screen and a
    // crowd on the wire.
    let world = walled_world();
    let mut items = Items::new();
    for i in 0..30 {
        items.spawn(
            BLOCK_STONE,
            1,
            (f64::from(4.0 + (i % 3) as f32 * 0.1), 11.0, 4.0),
            (0.0, 0.0, 0.0),
            None,
            settled(),
        );
    }
    assert_eq!(items.len(), 30);
    for _ in 0..60 {
        items.step(&world, 1.0 / 20.0, now());
    }
    assert!(items.len() < 5, "still {} separate drops", items.len());
    let total: u32 = items.iter().map(|i| i.count).sum();
    assert_eq!(total, 30, "merging lost or invented blocks");
}

#[test]
fn a_stack_just_thrown_does_not_merge_into_an_older_pile() {
    // Otherwise throwing something out where drops of the same block
    // already lie undoes itself: the thrown stack folds into a pile
    // that nobody owns, and is picked straight back up on the next
    // tick.
    let world = walled_world();
    let mut items = Items::new();
    let now = Instant::now();
    items.spawn(BLOCK_STONE, 4, (4.0, 11.0, 4.0), (0.0, 0.0, 0.0), None, settled());
    for _ in 0..40 {
        items.step(&world, 1.0 / 20.0, now);
    }
    // ...and now a player throws more of the same onto it.
    items.spawn(BLOCK_STONE, 2, (4.0, 11.0, 4.0), (0.0, 0.0, 0.0), Some(7), now);
    items.step(&world, 1.0 / 20.0, now);

    let mut got = 0;
    items.collect_near(7, (4.0, 10.0, 4.0), now, |_, count, _| {
        got += count;
        count
    });
    assert_eq!(got, 4, "the thrower picked up what they had just thrown");
    assert_eq!(
        items.iter().map(|i| i.count).sum::<u32>(),
        2,
        "the thrown stack was not left behind"
    );
}

/// A pile is as old as the newest thing in it.
///
/// Merging moved the count onto the *older* stack and kept that
/// stack's clock, so thirty stone mined onto a heap four minutes and
/// fifty seconds old were gone ten seconds later -- from a player who
/// had been told a drop waits five minutes.
#[test]
fn a_fresh_drop_that_joins_an_old_pile_keeps_its_own_five_minutes() {
    let world = walled_world();
    let mut items = Items::new();
    let start = Instant::now();
    items.spawn(
        BLOCK_STONE,
        3,
        (4.0, 11.0, 4.0),
        (0.0, 0.0, 0.0),
        None,
        start - LIFETIME + Duration::from_secs(20),
    );
    items.spawn(BLOCK_STONE, 5, (4.0, 11.0, 4.0), (0.0, 0.0, 0.0), None, settled());
    for _ in 0..60 {
        items.step(&world, 1.0 / 20.0, start);
    }
    assert_eq!(items.len(), 1, "the two stacks never piled together");

    // Half a minute on: the old pile's time is up, the new stack's is not.
    items.step(&world, 1.0 / 20.0, start + Duration::from_secs(30));
    let left: u32 = items.iter().map(|item| item.count).sum();
    assert!(left >= 5, "the stone mined a moment ago expired with the old pile ({left} left)");
}

#[test]
fn different_blocks_never_merge() {
    let world = walled_world();
    let mut items = Items::new();
    items.spawn(BLOCK_STONE, 5, (4.0, 11.0, 4.0), (0.0, 0.0, 0.0), None, settled());
    items.spawn(BLOCK_DIRT, 5, (4.0, 11.0, 4.0), (0.0, 0.0, 0.0), None, settled());
    for _ in 0..60 {
        items.step(&world, 1.0 / 20.0, now());
    }
    assert_eq!(items.len(), 2, "two kinds of block became one stack");
}

#[test]
fn merging_respects_the_stack_limit() {
    let world = walled_world();
    let mut items = Items::new();
    for _ in 0..4 {
        items.spawn(
            BLOCK_STONE,
            MAX_STACK / 2,
            (4.0, 11.0, 4.0),
            (0.0, 0.0, 0.0),
            None,
            settled(),
        );
    }
    for _ in 0..60 {
        items.step(&world, 1.0 / 20.0, now());
    }
    let total: u32 = items.iter().map(|i| i.count).sum();
    assert_eq!(total, MAX_STACK * 2, "merging lost blocks");
    for item in items.iter() {
        assert!(item.count <= MAX_STACK, "a pile grew past a stack");
    }
}

#[test]
fn an_item_that_ends_up_inside_a_block_climbs_out() {
    // However it got there -- a block placed over it, a landing that
    // clipped a corner -- it must not stay: a stuck drop is both
    // unreachable and, since every one is sent to every nearby
    // player twenty times a second, not free.
    let world = walled_world();
    let mut items = Items::new();
    items.spawn(BLOCK_STONE, 1, (10.0, 12.0, 4.0), (0.0, 0.0, 0.0), None, now());
    assert!(solid_at(&world, items.iter().next().unwrap().position));

    for _ in 0..40 {
        items.step(&world, 1.0 / 20.0, now());
    }
    let item = items.iter().next().expect("the drop vanished");
    assert!(
        !solid_at(&world, item.position),
        "still buried at {:?}",
        item.position
    );
}

#[test]
fn a_buried_item_gives_up_rather_than_looping() {
    // Sealed in solid rock with no open cell within reach. It must
    // stop costing anything and wait out its lifetime.
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_STONE as ROCK, CHUNK_VOLUME};
    let world = World::new(1, 256);
    world.insert(Chunk {
        pos: ChunkPos::new(0, 0),
        blocks: vec![ROCK; CHUNK_VOLUME],
    });
    let mut items = Items::new();
    items.spawn(BLOCK_STONE, 1, (4.0, 20.0, 4.0), (0.0, 0.0, 0.0), None, now());
    for _ in 0..100 {
        items.step(&world, 1.0 / 20.0, now());
    }
    assert_eq!(items.len(), 1, "it should still exist, just stuck");
}

#[test]
fn a_landed_item_comes_to_rest_on_top_of_the_ground() {
    let world = walled_world();
    let mut items = Items::new();
    items.spawn(BLOCK_STONE, 1, (4.0, 14.0, 4.0), (0.0, 0.0, 0.0), None, now());
    for _ in 0..200 {
        items.step(&world, 1.0 / 20.0, now());
    }
    let item = items.iter().next().expect("the drop vanished");
    // `position` is the centre of the cube, so resting on a floor at
    // y = 10 puts the centre half an item above it.
    let bottom = item.position.1 - f64::from(ITEM_SIZE / 2.0);
    assert!(
        (bottom - 10.0).abs() < 0.01,
        "its underside rested at {bottom} instead of on the floor"
    );
    assert!(!blocked(&world, item.position));
}

/// The floor of `walled_world` with `block` laid on top of it at
/// (4, 10, 4), which is where these tests drop things.
fn floor_topped_with(block: BlockId) -> World {
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, CHUNK_VOLUME};
    let world = World::new(1, 256);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for y in 0..10 {
        for z in 0..16 {
            for x in 0..16 {
                blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
            }
        }
    }
    for z in 0..16 {
        for x in 0..16 {
            blocks[Chunk::index(x, 10, z)] = block;
        }
    }
    // Nine chunks, not one. A drop thrown hard leaves the middle
    // chunk inside a second, and an absent chunk is nothing to land
    // on -- so a one-chunk fixture is a floor with a cliff eight
    // blocks from the middle, and a test that throws anything ends
    // up measuring the fall out of the world instead.
    for cx in -1..=1 {
        for cz in -1..=1 {
            world.insert(Chunk {
                pos: ChunkPos::new(cx, cz),
                blocks: blocks.clone(),
            });
        }
    }
    world
}

/// A stone floor at y = 0..=9 with one `block` standing at
/// (4, 10, 4) and open air all round it.
///
/// `floor_topped_with` fills the whole layer, which is the right
/// fixture for "does a drop land *on* this" and the wrong one for
/// "does a drop land *beside* it": with every cell filled there is
/// no beside to land in.
fn floor_beside(block: BlockId) -> World {
    use primitive_shared::types::BLOCK_AIR;
    let world = floor_topped_with(BLOCK_AIR);
    assert!(world.set_block(4, 10, 4, block), "the fixture is not loaded");
    world
}

#[test]
fn a_log_dropped_on_a_pond_comes_to_rest_on_the_surface_instead_of_hopping_on_it() {
    // **The twitch a player reported, as motion.** The lift used to
    // switch on the cell the centre was in, so a floating log crossed
    // the top of its cell, fell back at a whole g, and was thrown up
    // again every tick. Two seconds is long enough for any honest
    // landing to have settled; after that, a second of stepping may
    // not move it by more than float noise.
    //
    // One cell of water on a stone bed, and dropped from above it, so
    // the log also hits the bottom on the way in -- which is the other
    // half: a resting drop used to skip the buoyancy and stay there.
    use primitive_shared::types::{BLOCK_AIR, BLOCK_LOG, BLOCK_WATER};
    let world = floor_topped_with(BLOCK_WATER);
    let mut items = Items::new();
    items.spawn(BLOCK_LOG, 1, (4.5, 12.5, 4.5), (0.0, 0.0, 0.0), None, now());
    let height = |items: &Items| items.iter().next().expect("the log vanished").position.1;

    for _ in 0..40 {
        items.step(&world, 1.0 / 20.0, now());
    }
    let (mut lowest, mut highest) = (height(&items), height(&items));
    for _ in 0..20 {
        items.step(&world, 1.0 / 20.0, now());
        lowest = lowest.min(height(&items));
        highest = highest.max(height(&items));
    }
    assert!(
        highest - lowest < 0.002,
        "a log on still water moved {:.3} blocks in a second after it landed: \
         it is hopping, not floating",
        highest - lowest
    );
    let surface = 10.0 + primitive_shared::fluid::surface_height_with_above(BLOCK_WATER, BLOCK_AIR);
    assert!(
        lowest - f64::from(HALF) < f64::from(surface) && highest + f64::from(HALF) > f64::from(surface),
        "the log is at {lowest:.3}, and the water's surface at {surface:.3} is not \
         between its bottom and its top"
    );
}

#[test]
fn kindling_thrown_into_a_pond_comes_out_wet_and_a_stone_comes_out_a_stone() {
    use primitive_shared::types::{BLOCK_LOG, BLOCK_WATER};
    let world = floor_topped_with(BLOCK_WATER);
    let mut items = Items::new();
    items.spawn(BLOCK_LOG, 1, (4.5, 12.5, 4.5), (0.0, 0.0, 0.0), None, now());
    items.spawn(BLOCK_STONE, 1, (6.5, 12.5, 6.5), (0.0, 0.0, 0.0), None, now());
    for _ in 0..40 {
        items.step(&world, 1.0 / 20.0, now());
    }
    let log = items.iter().find(|i| primitive_shared::types::block_kind(i.block) == BLOCK_LOG).expect("the log");
    assert!(primitive_shared::wet::is_wet(log.block), "a log that floated in a pond is dry");
    assert!(items.iter().any(|i| i.block == BLOCK_STONE), "a stone came out of the water as something else");
}

/// **A drop beside a rack lies on the ground, not on the rack.**
///
/// A drying rack is a full cell tall and two and a half sixteenths
/// deep, and this scan asked `collision_height` -- a number with no
/// opinion about width. So every drop anywhere in a rack's cell was
/// held up at the rack's top: an item hanging at head height beside
/// the frame, with a metre of daylight under it, unreachable from
/// the ground it looked like it was lying on.
///
/// Asserted on the *underside* rather than the centre, because that
/// is the surface the fault was about.
#[test]
fn a_drop_beside_a_drying_rack_lies_on_the_floor_and_not_on_the_frame() {
    use primitive_shared::types::{faced, Facing, BLOCK_DRYING_RACK};

    let world = floor_beside(faced(BLOCK_DRYING_RACK, Facing::North));
    let mut items = Items::new();
    // Inside the rack's own cell and clear of the poles, which
    // stand at 4.4375..4.59375 on z. The drop is 0.3 across.
    items.spawn(BLOCK_STONE, 1, (4.2, 14.0, 4.2), (0.0, 0.0, 0.0), None, now());
    for _ in 0..200 {
        items.step(&world, 1.0 / 20.0, now());
    }
    let item = items.iter().next().expect("the drop vanished");
    let bottom = item.position.1 - f64::from(HALF);
    assert!(
        (bottom - 10.0).abs() < 0.01,
        "the drop's underside rested at {bottom} rather than on the floor at 10.0",
    );

    // ...and walking into the frame is still walking into
    // something: a drop that lands *on* the poles rests on them.
    let mut items = Items::new();
    items.spawn(BLOCK_STONE, 1, (4.5, 14.0, 4.5), (0.0, 0.0, 0.0), None, now());
    for _ in 0..200 {
        items.step(&world, 1.0 / 20.0, now());
    }
    let bottom = items.iter().next().expect("the drop vanished").position.1 - f64::from(HALF);
    assert!(
        (bottom - 11.0).abs() < 0.01,
        "a drop dropped onto the frame fell through it to {bottom}",
    );
}

/// Every block a drop can land on that does not fill its cell.
///
/// Read off the block table for the reason the client's collider
/// tests read their copy off it: what broke here is a property of
/// anything shorter than its cell, and a list written by hand would
/// not grow when the table does.
fn part_height_blocks() -> Vec<(BlockId, &'static str, f32)> {
    let found: Vec<_> = primitive_shared::blocks::BLOCKS
        .iter()
        .map(|def| (def.id, def.name, collision_height(def.id)))
        .filter(|&(_, _, height)| height > 0.0 && height < 1.0)
        .collect();
    assert!(!found.is_empty(), "nothing is shorter than its cell any more");
    found
}

#[test]
fn a_drop_lands_on_top_of_a_block_that_does_not_fill_its_cell() {
    // **"На полу блоках те начинают прыгать."** A landing settled
    // the drop at the top of the *cell* rather than the top of the
    // block, so on a campfire or a pack it was put three quarters of
    // a block into the air, fell back to the real surface, and was
    // put there again -- twenty times a second, for the five minutes
    // a drop lives. See `overlap_top`.
    for (block, name, height) in part_height_blocks() {
        let world = floor_topped_with(block);
        let mut items = Items::new();
        items.spawn(BLOCK_STONE, 1, (4.5, 14.0, 4.5), (0.0, 0.0, 0.0), None, now());
        for _ in 0..200 {
            items.step(&world, 1.0 / 20.0, now());
        }
        let item = items.iter().next().expect("the drop vanished");
        let bottom = item.position.1 - f64::from(HALF);
        assert!(
            (bottom - f64::from(10.0 + height)).abs() < 0.01,
            "on a {name} the drop's underside rested at {bottom} rather than on {}",
            10.0 + height
        );

        // ...and it stays there. The bounce was never in the
        // landing, it was in the tick *after* it: the drop was
        // above its own support, so nothing held it up.
        let settled = item.position.1;
        for _ in 0..100 {
            items.step(&world, 1.0 / 20.0, now());
            let now_at = items.iter().next().unwrap().position.1;
            assert!(
                (now_at - settled).abs() < 0.001,
                "a drop on a {name} moved to {now_at} after settling at {settled}"
            );
        }
    }
}

#[test]
fn horizontal_speed_is_lost_on_the_ground_and_kept_in_the_air() {
    // **Both halves of what `GROUND_DRAG_PER_SEC` is for, stated as
    // motion rather than as its value.** It ran every tick, flight
    // included, which is a ground number being applied by the air:
    // a throw arrived with eighteen per cent of the speed it left
    // with and landed at the thrower's feet, out of frame. Taking it
    // out of the flight must not take it out of the slide it is
    // named for -- a drop still has to stop rather than skitter --
    // so the property has to be asserted from both ends or the fix
    // is one line away from becoming the opposite fault.
    //
    // A distance would not do it: a hard throw bounces, contact
    // ticks are few, and with the friction taken out altogether the
    // stack settles only four tenths of a block further on. What
    // separates the two worlds is not where it stops, it is whether
    // a tick in the air costs it anything.
    let world = floor_topped_with(BLOCK_STONE);
    let floor_top = 11.0;
    let mut items = Items::new();
    // Dropped from high up so that it is still moving fast when it
    // arrives, and therefore bounces: a landing gentle enough to
    // settle zeroes every axis at once, which would prove nothing
    // about friction.
    items.spawn(BLOCK_STONE, 1, (4.5, 16.0, 4.5), (5.0, 0.0, 0.0), None, now());

    let speed = |items: &Items| items.iter().next().expect("the drop vanished").velocity.0;
    let rising = |items: &Items| items.iter().next().unwrap().velocity.1 >= 0.0;
    let height = |items: &Items| items.iter().next().unwrap().position.1;

    let thrown_at = speed(&items);
    assert!(thrown_at > 1.0, "the fixture threw nothing: {thrown_at}");

    // The fall, stopping well clear of the floor: every tick of it
    // has to cost the throw nothing at all.
    let mut ticks_in_the_air = 0;
    while height(&items) > floor_top + 2.0 {
        let before = speed(&items);
        items.step(&world, 1.0 / 20.0, now());
        ticks_in_the_air += 1;
        assert_eq!(
            speed(&items),
            before,
            "a tick in mid-air cost the drop speed, {ticks_in_the_air} ticks in"
        );
        assert!(ticks_in_the_air < 400, "it never came down");
    }
    assert!(ticks_in_the_air > 3, "it started on the floor, so nothing flew");

    // ...and then the tick it touches down on, which is the one that
    // turns the fall around. That tick has to cost it some, and not
    // all: a landing gentle enough to zero every axis at once is a
    // settle, and proves nothing about a slide.
    for _ in 0..40 {
        let before = speed(&items);
        items.step(&world, 1.0 / 20.0, now());
        if !rising(&items) && !items.iter().next().unwrap().resting {
            assert_eq!(before, speed(&items), "still falling, and it cost speed");
            continue;
        }
        assert!(
            speed(&items) < before,
            "touching down cost the drop nothing: {before} then {}",
            speed(&items)
        );
        assert!(
            speed(&items) > 0.0,
            "the landing stopped it dead rather than scrubbing it, so this                  is a settle and not the slide the friction is named for"
        );
        return;
    }
    panic!("it never touched down");
}

#[test]
fn an_item_collides_as_the_cube_it_is_drawn_as() {
    // A point-sized collider lets the visible cube bury a third of
    // itself in a wall its centre is clear of, which is most of what
    // made drops look wrong.
    let world = walled_world();
    // Centre just clear of the wall at x = 8, but the box is not.
    let centre = (8.0 - f64::from(ITEM_SIZE) / 4.0, 12.0, 4.0);
    assert!(!solid_at(&world, centre), "the centre is outside the wall");
    assert!(blocked(&world, centre), "but the box overlaps it");
}

#[test]
fn the_item_count_is_bounded() {
    // A player mining into a full pack must not be an unbounded
    // allocation with a network cost attached.
    let mut items = Items::new();
    for _ in 0..(MAX_ITEMS + 100) {
        items.spawn(BLOCK_STONE, 1, (0.0, 1.0, 0.0), (0.0, 0.0, 0.0), None, now());
    }
    assert_eq!(items.len(), MAX_ITEMS);
}

#[test]
fn the_pickup_grid_agrees_with_the_linear_scan_it_replaced() {
    // The grid is an optimisation over a scan of every item, so any
    // disagreement is a bug in the optimisation. The positions are
    // chosen to sit just inside and just outside the range, across
    // cell seams, on negative coordinates, and above the player's
    // head where the collider clamp decides the answer.
    let feet = (1.95f32, 10.0f32, -0.05f32); // next to two cell seams
    let positions: Vec<(f32, f32, f32)> = vec![
        (1.95, 10.0, -0.05),  // underfoot
        (2.05, 10.0, -0.05),  // across the x seam, well inside
        (1.95, 10.0, 0.05),   // across the z seam, well inside
        (3.30, 10.0, -0.05),  // just inside, one cell over
        (3.40, 10.0, -0.05),  // just outside, same cell as the last
        (0.60, 10.0, -0.05),  // just inside on the other side
        (0.50, 10.0, -0.05),  // just outside
        (1.95, 11.0, -0.05),  // beside the body, clamped vertically
        (1.95, 14.0, -0.05),  // above the head, out of reach
        (-2.60, 10.0, -2.60), // a diagonal cell away, far outside
        (30.0, 10.0, 30.0),   // nowhere near
    ];
    let mut items = Items::new();
    for &at in &positions {
        assert!(items.spawn(BLOCK_STONE, 1, primitive_shared::geometry::wide(at), (0.0, 0.0, 0.0), None, settled()));
    }

    // What the old linear scan would have taken: the same distance
    // test, applied to everything.
    let range_sq = PICKUP_RANGE * PICKUP_RANGE;
    let expected = positions
        .iter()
        .filter(|p| {
            let nearest_y = p.1.clamp(feet.1, feet.1 + primitive_shared::geometry::PLAYER_HEIGHT);
            let (dx, dy, dz) = (p.0 - feet.0, p.1 - nearest_y, p.2 - feet.2);
            dx * dx + dy * dy + dz * dz <= range_sq
        })
        .count();
    assert!(expected > 0, "the test lost its teeth: nothing is in range");
    assert!(
        expected < positions.len(),
        "the test lost its teeth: everything is in range"
    );

    let mut got = 0usize;
    items.collect_near(1, primitive_shared::geometry::wide(feet), now(), |_, count, _| {
        got += count as usize;
        count
    });
    assert_eq!(got, expected, "the grid and the scan disagree on what is in range");
    assert_eq!(
        items.len(),
        positions.len() - expected,
        "the leftovers disagree too"
    );
}

#[test]
fn the_cell_snapshot_never_hides_a_collectable_drop() {
    // The tick loop skips the items mutex for players whose 3x3
    // neighbourhood holds no cells at all, so the snapshot has to
    // say yes for anyone `collect_near` could possibly serve --
    // including for a drop spawned this tick, before any step has
    // rebuilt the index.
    let mut items = Items::new();
    items.spawn(BLOCK_STONE, 1, (0.0, 1.0, 0.0), (0.0, 0.0, 0.0), None, settled());
    let occupied = items.occupied_cells();
    assert!(Items::any_within_reach((0.5, 0.5, 0.5), &occupied));
    assert!(Items::any_within_reach((-1.0, 0.5, 1.0), &occupied));
    assert!(
        !Items::any_within_reach((40.0, 0.5, 40.0), &occupied),
        "a player nowhere near a drop should be filtered out"
    );

    // ...and after the physics step has reindexed everything.
    let world = empty_world();
    items.step(&world, 1.0 / 20.0, now());
    let occupied = items.occupied_cells();
    assert!(!occupied.is_empty(), "the step lost the index");
}

#[test]
fn every_item_has_its_own_id() {
    let mut items = Items::new();
    for _ in 0..50 {
        items.spawn(BLOCK_STONE, 1, (0.0, 1.0, 0.0), (0.0, 0.0, 0.0), None, now());
    }
    let mut ids: Vec<EntityId> = items.iter().map(|i| i.id).collect();
    ids.sort_unstable();
    let before = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), before, "two items share an id");
}

/// The stone floor and wall of `walled_world`, in the chunk `(cx, cz)`.
fn walled_world_at(cx: i32, cz: i32) -> World {
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_STONE, CHUNK_VOLUME};
    let world = World::new(1, 256);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..16 {
        for x in 0..16 {
            for y in 0..10 {
                blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
            }
            if x >= 8 {
                for y in 10..16 {
                    blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
                }
            }
        }
    }
    world.insert(Chunk { pos: ChunkPos::new(cx, cz), blocks });
    world
}

/// **A stack thrown a long way out lands where it lands at home.** Its
/// position was an `f32`: a million blocks out a slide along the floor
/// was a stack that stood still and then jumped a sixteenth, and ten
/// million out a stone thrown at a wall moved a whole block a tick and
/// was put down inside the stone (`for_each_block_box_f64` is the other
/// half of it -- the wall's face was a rounding too). Thrown at the wall
/// from the same place in the same chunk, it has to come to rest at the
/// same spot to the micron, on the floor and short of the wall.
#[test]
fn a_stack_thrown_far_from_zero_lands_where_it_lands_at_home() {
    let throw = |cx: i32, cz: i32| {
        let world = walled_world_at(cx, cz);
        let corner = (f64::from(cx) * 16.0, 0.0, f64::from(cz) * 16.0);
        let mut items = Items::new();
        assert!(items.spawn(BLOCK_STONE, 1, (corner.0 + 5.3, 12.0, corner.2 + 4.7), (1.0, 0.0, 0.2), None, settled()));
        let mut path = Vec::new();
        for _ in 0..200 {
            items.step(&world, 1.0 / 20.0, now());
            let at = items.iter().next().expect("the stack vanished").position;
            path.push((at.0 - corner.0, at.1, at.2 - corner.2));
        }
        path
    };
    let home = throw(0, 0);
    let rest = *home.last().unwrap();
    assert!((rest.1 - (10.0 + f64::from(HALF))).abs() < 1e-3, "at home the stone came to rest at {rest:?}");
    assert!(rest.0 <= 8.0 - f64::from(HALF) + 1e-3 && rest.0 > 6.0, "at home the stone is not at the wall: {rest:?}");
    for (cx, cz) in [(62_500, 62_500), (-62_500, 62_500), (625_000, -625_000), (-625_000, -625_000)] {
        let far = throw(cx, cz);
        for (tick, (a, b)) in home.iter().zip(&far).enumerate() {
            assert!(
                (a.0 - b.0).abs() < 1e-5 && (a.1 - b.1).abs() < 1e-5 && (a.2 - b.2).abs() < 1e-5,
                "chunk ({cx}, {cz}), tick {tick}: at home the stone was at {a:?} from the corner, out there at {b:?}"
            );
        }
    }
}
