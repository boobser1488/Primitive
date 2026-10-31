//! **Two hands on one thing of several cells in the same instant.** A bed is
//! two cells, a door two, a drying rack four; each cell is the whole thing to
//! a break, which drops the thing and takes the other cells with it
//! (`break_bed_partner`). `World::replace_block` made one *cell* pay once
//! (`one_cell_two_hands_tests.rs`), and left these: two players at two
//! different cells of one bed each claimed their own cell, each won, and each
//! dropped a bed. `World::replace_blocks` claims every cell at once.
//!
//! The same races as there -- two threads let go together off one `Barrier`,
//! a few hundred times -- and each was red without the fix, at the rate its
//! comment gives.

use crate::acts::creatures::butchering_tests::{a_hunter, FLOOR};
use super::one_cell_two_hands_tests::{at_once, lying, two_players, RACES, SPOT};
use super::*;
use primitive_shared::types::{block_kind, BlockId, Facing, BLOCK_AIR, BLOCK_STONE};

/// The cells round `SPOT` and both players cleared to air over a stone
/// floor, and the ground emptied.
fn a_bare_room(ctx: &Arc<Context>) {
    *ctx.items.lock().unwrap() = items::Items::new();
    for x in -1..3 {
        for z in -1..4 {
            for y in (FLOOR - 1)..(FLOOR + 5) {
                let block = if y <= FLOOR { BLOCK_STONE } else { BLOCK_AIR };
                assert!(ctx.world.set_block(x, y, z, block));
            }
        }
    }
}

/// A thing of several cells stood up in a bare room.
fn stand(ctx: &Arc<Context>, cells: &[((i32, i32, i32), BlockId)]) {
    a_bare_room(ctx);
    for &((x, y, z), block) in cells {
        assert!(ctx.world.set_block(x, y, z, block));
    }
}

/// How many of a thing there are: dropped on the ground (by the kind of
/// what lies there) and standing (one if any of its cells still stands).
fn things(ctx: &Arc<Context>, cells: &[((i32, i32, i32), BlockId)], is_thing: impl Fn(BlockId) -> bool) -> u32 {
    let dropped: u32 = ctx.items.lock().unwrap().iter().filter(|item| is_thing(item.block)).map(|item| item.count).sum();
    let standing =
        cells.iter().any(|&((x, y, z), _)| ctx.world.cached_block(x, y, z).is_some_and(|block| block != BLOCK_AIR && is_thing(block)));
    dropped + u32::from(standing)
}

/// Two players breaking two different cells of one thing, `RACES` times:
/// how many races left more than one of it in the world.
fn two_breaks(cells: &[((i32, i32, i32), BlockId)], a_at: (i32, i32, i32), b_at: (i32, i32, i32), is_thing: impl Fn(BlockId) -> bool) -> usize {
    let (ctx, _first, _rx) = a_hunter();
    // Broken by one player alone, at either cell, the thing is one thing on
    // the ground and nothing standing: measured, so the race is held to the
    // game's own answer rather than to a number written here.
    for alone_at in [a_at, b_at] {
        stand(&ctx, cells);
        let (alone, _) = two_players(0);
        assert!(net::connection::set_block_from_client(&ctx, &alone, alone_at, BLOCK_AIR));
        assert_eq!(things(&ctx, cells, &is_thing), 1, "broken alone at {alone_at:?}, the thing was not one thing");
        assert!(lying(&ctx) > 0, "broken alone at {alone_at:?}, it dropped nothing, so this race measures nothing");
    }

    let mut doubled = 0;
    for race in 1..=RACES {
        stand(&ctx, cells);
        let (a, b) = two_players(race);
        at_once(
            || {
                net::connection::set_block_from_client(&ctx, &a, a_at, BLOCK_AIR);
            },
            || {
                net::connection::set_block_from_client(&ctx, &b, b_at, BLOCK_AIR);
            },
        );
        if things(&ctx, cells, &is_thing) > 1 {
            doubled += 1;
        }
    }
    doubled
}

#[test]
fn two_players_breaking_the_two_ends_of_one_bed_at_once_get_one_bed_between_them() {
    // Red before `replace_blocks`: each break claimed its own end, both won,
    // both dropped a bed, and each found the other end already gone -- 204
    // races of 300.
    use primitive_shared::types::{bed_half, bed_partner, BLOCK_BED};
    let foot = bed_half(Facing::North, false);
    let (head_at, head) = bed_partner(SPOT, foot).unwrap();
    let cells = [(SPOT, foot), (head_at, head)];
    let doubled = two_breaks(&cells, SPOT, head_at, |block| block_kind(block) == BLOCK_BED);
    assert_eq!(doubled, 0, "{doubled} of {RACES} races broke one bed into two");
}

#[test]
fn two_players_breaking_the_two_halves_of_one_door_at_once_get_one_door_between_them() {
    // Red before `replace_blocks`, the bed's way -- 193 races of 300.
    use primitive_shared::types::{door_partner, faced, is_door, BLOCK_DOOR};
    let lower = faced(BLOCK_DOOR, Facing::South);
    let (top_at, top) = door_partner(SPOT, lower).unwrap();
    let cells = [(SPOT, lower), (top_at, top)];
    let doubled = two_breaks(&cells, SPOT, top_at, is_door);
    assert_eq!(doubled, 0, "{doubled} of {RACES} races broke one door into two");
}

#[test]
fn two_players_breaking_two_corners_of_one_drying_rack_at_once_get_one_rack_between_them() {
    // Red before `replace_blocks`, the bed's way -- 203 races of 300.
    use primitive_shared::types::rack_cells;
    let cells = rack_cells(SPOT, Facing::North);
    // The near foot and the far top: the two corners furthest apart.
    let doubled = two_breaks(&cells, cells[0].0, cells[3].0, primitive_shared::rack::is_rack);
    assert_eq!(doubled, 0, "{doubled} of {RACES} races broke one rack into two");
}

#[test]
fn a_rack_broken_at_any_of_its_four_cells_spills_what_hung_on_it() {
    // Red before the break spilled from the anchor: the store of a rack of
    // four is kept at its near foot (`types::rack_anchor`), whichever cell it
    // is opened at, and a break at the near top spilled from the near top --
    // nothing -- and left the hide in a store under the air.
    use primitive_shared::types::{rack_cells, BLOCK_HIDE};
    let cells = rack_cells(SPOT, Facing::North);
    let (ctx, _first, _rx) = a_hunter();
    for (n, &(at, _)) in cells.iter().enumerate() {
        stand(&ctx, &cells);
        ctx.chests.lock().unwrap().take(SPOT);
        ctx.chests.lock().unwrap().edit(SPOT, |store| {
            store.put_in_slot(primitive_shared::rack::HIDE_SLOT, primitive_shared::inventory::Stack::new(BLOCK_HIDE, 1))
        });
        let (a, _) = two_players(n);
        assert!(net::connection::set_block_from_client(&ctx, &a, at, BLOCK_AIR));
        let hides: u32 = ctx.items.lock().unwrap().iter().filter(|item| item.block == BLOCK_HIDE).map(|item| item.count).sum();
        assert_eq!(hides, 1, "a rack broken at {at:?} spilled {hides} of the one hide hung on it");
        assert!(ctx.chests.lock().unwrap().contents(SPOT).is_empty(), "a rack broken at {at:?} left its store under the air");
    }
}

#[test]
fn a_door_swung_as_it_is_broken_never_stands_again_over_its_own_drop() {
    // Red before the swing compared what it swung: it read the door, the
    // break wrote air over both halves and dropped the door, and the swing
    // then wrote both halves back, open -- a door on the ground and one in
    // the frame. 39 races of 300. And 3 of 300 with the swing made whole
    // but the break's claim holding only the cells that matched: the door
    // swung open between the break's two reads and shut again before its
    // claim, the top read as no partner, and the lower half was claimed
    // alone (`structure_rest`'s note).
    use primitive_shared::types::{door_partner, faced, is_door, BLOCK_DOOR};
    let lower = faced(BLOCK_DOOR, Facing::South);
    let (top_at, top) = door_partner(SPOT, lower).unwrap();
    let cells = [(SPOT, lower), (top_at, top)];
    let (ctx, _first, _rx) = a_hunter();
    let mut doubled = 0;
    for race in 0..RACES {
        stand(&ctx, &cells);
        let (a, b) = two_players(race);
        // The swing is a few hundred nanoseconds from its read to its write,
        // so it is made over and over while the break is under way, as a
        // player hammering the key makes it (`at_once`).
        let broken = std::sync::atomic::AtomicBool::new(false);
        at_once(
            || {
                net::connection::set_block_from_client(&ctx, &b, SPOT, BLOCK_AIR);
                broken.store(true, Ordering::Release);
            },
            || {
                while !broken.load(Ordering::Acquire) {
                    use_block(&ctx, &a, SPOT);
                }
                use_block(&ctx, &a, SPOT);
            },
        );
        if things(&ctx, &cells, is_door) > 1 {
            doubled += 1;
        }
    }
    assert_eq!(doubled, 0, "{doubled} of {RACES} races left a door standing over its own drop");
}

#[test]
fn a_rack_shown_loaded_as_it_is_broken_never_stands_again_over_its_own_drop() {
    // Red before the rack's picture compared what it repainted, every race:
    // the repaint read the four cells, the break took them and dropped the
    // rack, and the repaint wrote all four back with a hide on them -- a rack
    // on the ground and one standing. The window is the repaint's, a few
    // reads wide, so the repaint is stopped in it (`interleave`) until the
    // break is done, as the chest's race is.
    use primitive_shared::types::{rack_cells, BLOCK_HIDE};
    use std::sync::atomic::AtomicBool;
    let cells = rack_cells(SPOT, Facing::North);
    let (ctx, _first, _rx) = a_hunter();
    let mut doubled = 0;
    for race in 0..RACES / 10 {
        stand(&ctx, &cells);
        ctx.chests.lock().unwrap().take(SPOT);
        ctx.chests.lock().unwrap().edit(SPOT, |store| {
            store.put_in_slot(primitive_shared::rack::HIDE_SLOT, primitive_shared::inventory::Stack::new(BLOCK_HIDE, 1))
        });
        let (_, b) = two_players(race);
        let (looked, broken) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        at_once(
            || {
                while !looked.load(Ordering::Acquire) {
                    std::hint::spin_loop();
                }
                net::connection::set_block_from_client(&ctx, &b, SPOT, BLOCK_AIR);
                broken.store(true, Ordering::Release);
            },
            || {
                let (looked, broken) = (Arc::clone(&looked), Arc::clone(&broken));
                interleave::on(move |point| {
                    if point == "refresh_rack_block: the cells were read" {
                        looked.store(true, Ordering::Release);
                        while !broken.load(Ordering::Acquire) {
                            std::hint::spin_loop();
                        }
                    }
                });
                refresh_rack_block(&ctx, SPOT);
                interleave::on(|_| {});
            },
        );
        assert!(looked.load(Ordering::Acquire), "the repaint never reached its writes, so this race measures nothing");
        if things(&ctx, &cells, primitive_shared::rack::is_rack) > 1 {
            doubled += 1;
        }
        let hides: u32 = ctx.items.lock().unwrap().iter().filter(|item| item.block == BLOCK_HIDE).map(|item| item.count).sum();
        assert_eq!(hides, 1, "race {race}: one hide on the rack and {hides} on the ground after it was broken");
    }
    assert_eq!(doubled, 0, "{doubled} of {} races left a rack standing over its own drop", RACES / 10);
}
