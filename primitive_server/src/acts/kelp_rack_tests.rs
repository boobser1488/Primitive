use crate::acts::creatures::butchering_tests::{a_hunter, hold, FLOOR};
use super::*;
use primitive_shared::inventory::Stack;
use primitive_shared::rack::{hanging_index, HIDE_SLOT, LEATHER_SLOT};
use primitive_shared::types::{
    rack_cells, rack_column_goods, Facing, BLOCK_AIR, BLOCK_DRIED_KELP, BLOCK_KELP_FROND, BLOCK_STONE,
};

/// The rack's near bottom cell, a stride from the hunter.
const RACK: (i32, i32, i32) = (2, FLOOR + 1, 2);

/// What the near and the far column of the rack show, as `rack::HANGING`
/// rows -- what a player sees from across the camp.
fn columns(ctx: &Arc<Context>, cells: &[((i32, i32, i32), primitive_shared::types::BlockId); 4]) -> (u8, u8) {
    let block = |i: usize| {
        let (x, y, z) = cells[i].0;
        ctx.world.cached_block(x, y, z).expect("a rack cell nobody has loaded")
    };
    (rack_column_goods(block(0), block(1)), rack_column_goods(block(2), block(3)))
}

#[test]
fn a_hide_frame_shows_its_skin_until_the_leather_is_taken_up() {
    // **"Is it dry yet?" is what a frame is looked at to answer.** A lone
    // frame showed its skin while the skin was raw and went bare the
    // moment it cured -- the leather drops into the tray -- so it looked
    // empty exactly when there was something on it to collect. Raw, the
    // frame is loaded; cured with the leather waiting, it is loaded and
    // says so (`types::HIDE_CURED`); taken up, it is bare.
    use primitive_shared::types::{faced, hide_is_cured, rack_is_loaded, BLOCK_HIDE, BLOCK_HIDE_FRAME, BLOCK_LEATHER};
    let (ctx, _handle, _rx) = a_hunter();
    assert!(ctx.world.set_block(RACK.0, RACK.1, RACK.2, faced(BLOCK_HIDE_FRAME, Facing::East)));
    let frame = |ctx: &Arc<Context>| ctx.world.cached_block(RACK.0, RACK.1, RACK.2).expect("the frame's cell is loaded");
    let set = |ctx: &Arc<Context>, hide: Option<Stack>, leather: Option<Stack>| {
        ctx.chests.lock().unwrap().edit(RACK, |contents| {
            contents.take_slot(HIDE_SLOT);
            contents.take_slot(LEATHER_SLOT);
            if let Some(stack) = hide {
                contents.put_in_slot(HIDE_SLOT, stack);
            }
            if let Some(stack) = leather {
                contents.put_in_slot(LEATHER_SLOT, stack);
            }
        });
        refresh_rack_block(ctx, RACK);
    };

    set(&ctx, Some(Stack::new(BLOCK_HIDE, 1)), None);
    assert!(rack_is_loaded(frame(&ctx)) && !hide_is_cured(frame(&ctx)), "a raw skin: {:#x}", frame(&ctx));
    set(&ctx, None, Some(Stack::new(BLOCK_LEATHER, 1)));
    assert!(rack_is_loaded(frame(&ctx)) && hide_is_cured(frame(&ctx)), "the leather waiting: {:#x}", frame(&ctx));
    set(&ctx, Some(Stack::new(BLOCK_HIDE, 1)), Some(Stack::new(BLOCK_LEATHER, 1)));
    assert!(rack_is_loaded(frame(&ctx)) && !hide_is_cured(frame(&ctx)), "a second skin drying: {:#x}", frame(&ctx));
    set(&ctx, None, None);
    assert!(!rack_is_loaded(frame(&ctx)) && !hide_is_cured(frame(&ctx)), "taken up: {:#x}", frame(&ctx));
    assert_eq!(primitive_shared::types::block_facing(frame(&ctx)), Facing::East, "the skin turned the frame round");
}

#[test]
fn kelp_hung_on_the_rack_dries_in_the_sun_and_comes_off_as_dried_kelp() {
    let (ctx, handle, _rx) = a_hunter();
    ctx.clock.set_time_of_day(0.5);
    let cells = rack_cells(RACK, Facing::North);
    // Open sky over the whole rack and a stone floor under it: the sun
    // is half of what is being tested.
    for &((x, _, z), _) in &cells {
        assert!(ctx.world.set_block(x, FLOOR, z, BLOCK_STONE));
        for y in FLOOR + 1..primitive_shared::types::CHUNK_SIZE_Y as i32 {
            assert!(ctx.world.set_block(x, y, z, BLOCK_AIR));
        }
    }
    for &((x, y, z), id) in &cells {
        assert!(ctx.world.set_block(x, y, z, id));
    }
    hold(&handle, Some(Stack::new(BLOCK_KELP_FROND, 3)));

    // The click on the rack -- its top far cell, which opens the frame
    // at its anchor -- and the shift-click from the hand.
    open_chest(&ctx, &handle, cells[3].0);
    assert_eq!(handle.state.lock().unwrap().open_chest, Some(RACK), "the rack did not open");
    chest_quick_move(&ctx, &handle, Side::Pack, 0);
    let hung = ctx.chests.lock().unwrap().contents(RACK);
    assert_eq!(hung.block_in(HIDE_SLOT), Some(BLOCK_KELP_FROND), "the rack refused the kelp");
    assert_eq!(hung.count_in(HIDE_SLOT), 3);
    let fronds = hanging_index(BLOCK_KELP_FROND);
    assert_ne!(fronds, 0, "the ridge has no picture for kelp");
    assert_eq!(columns(&ctx, &cells), (fronds, fronds), "the kelp is on the rack and not seen on it");

    // Fair weather at noon, a second at a time, the way the tick steps it.
    ctx.drying.lock().unwrap().set_progress(RACK, 0.99);
    let fires = crate::logic::fire::Fires::new();
    let mut finished = Vec::new();
    for _ in 0..3600 {
        let stepped = {
            let mut chests = ctx.chests.lock().unwrap();
            let mut racks = ctx.drying.lock().unwrap();
            racks.step(&ctx.world, &fires, &mut chests, primitive_shared::weather::Weather::Clear, 0.5, 1.0, &|_| 0.0)
        };
        for &at in &stepped.finished {
            refresh_rack_block(&ctx, at);
        }
        finished.extend(stepped.finished);
        if !finished.is_empty() {
            break;
        }
    }
    assert_eq!(finished, vec![RACK], "the kelp never dried in the sun");
    let dried = ctx.chests.lock().unwrap().contents(RACK);
    assert_eq!(dried.block_in(LEATHER_SLOT), Some(BLOCK_DRIED_KELP), "what came off is not dried kelp");
    assert_eq!(dried.count_in(HIDE_SLOT), 2);
    assert_eq!(
        columns(&ctx, &cells),
        (fronds, hanging_index(BLOCK_DRIED_KELP)),
        "the far end of the ridge does not show the dried strip"
    );

    // ...and off the tray into the pack, by a shift-click on it.
    chest_quick_move(&ctx, &handle, Side::Chest, LEATHER_SLOT as u8);
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_DRIED_KELP), 1, "the dried kelp would not come off");
    assert_eq!(ctx.chests.lock().unwrap().contents(RACK).block_in(LEATHER_SLOT), None);
}
