//! Made beside a carpenter's bench: `Station::Bench`.
//!
//! One line a recipe: `r(index, name, inputs, output)`, then `.returns(..)`
//! for what comes back and `.fails(..)` for a chance of nothing. The index
//! is the recipe's identity on the wire -- see `crafting::RECIPES` before
//! adding a row, which takes the next free one, never a used one.

use super::{r, Row};
use crate::types::*;

pub(super) const ROWS: &[Row] = &[
    // **The rest of the furniture is joinery, and it goes through a frame.**
    // The stool, the chair, the table and the bed used to be planks and
    // sticks by hand, which made a furnished house the first thing a player
    // could build and put nothing between a camp and a home but a log.
    // What stands between them now is the thing that actually did: a joint
    // that holds weight.
    //
    // * **A frame** (`types::BLOCK_FRAME`) is four rails and their joints,
    //   and it is the one intermediate. It is made one of two ways -- four
    //   *worked* sticks and four pegs ("pegged frame"), or four plain sticks
    //   and four nails ("nailed frame", at the end of the table) -- and it
    //   comes out the same frame. The bed, the chair, the table and the
    //   joined chest take a frame and never ask how it was held.
    // * **The stool is pegged and takes no frame**: three legs wedged into a
    //   slab is the whole of a stool, and it stays the camp's seat, made
    //   the day there are pegs.
    // * **The chest is the one piece made both ways**, because it is the one
    //   a player wants several of. The joined chest ("chest") is a pegged
    //   frame boarded in and pinned -- about six worked sticks of flint work
    //   in all. The nailed chest is six boards butted and nailed, no frame:
    //   two thirds of a bar of iron and no flint at all.
    // * **The barrel stays bound with cord.** A nail through a stave is a
    //   leak, and the thing that replaced cord on a barrel was an iron hoop,
    //   which is a smithing chain of its own and not this one.
    //
    // **What that decides.** Before iron there is one way, and it is flint
    // and time: every frame is five knapped flakes and a morning. After
    // iron there are two, and they spend different things -- a nailed
    // frame spends a third of a bar, and that bar is also a knife, a third
    // of a helm, or a steeled edge. A player furnishing one room pegs it;
    // a player with a store of twenty chests to fill nails them, and a
    // player saving for armour goes back to knapping. Neither is the right
    // answer everywhere, which is the test a mechanic has to pass here.
    //
    // Rejected, and why:
    //
    // * **Boards, legs and rails as items of their own.** Three new things
    //   in the pack, each made from planks by hand with nothing else in the
    //   recipe, is three extra clicks and no extra decision -- a chore,
    //   exactly. A frame earns its place because the fastening choice lives
    //   in it; a board would only be a plank with a longer name.
    // * **A pegged chest that holds less.** The honest version of "the
    //   early chest is worse", and not done: a chest's size is the
    //   inventory's forty slots in the server's move rules, the mod API's
    //   slot count and the chest screen alike, and a second size is a
    //   second container in all three. The joined chest costs more instead,
    //   in the material the stone age has least of, which is flint work.
    // * **Nails in every row.** It would put a bed and a table behind the
    //   bloomery, which is the whole iron age behind a good night's sleep.
    //   Pegged joinery furnished houses for thousands of years before a
    //   nail was cheap; iron here is a second way, not the only one.
    //
    // **The bed, the chair, the table and the door are made at the joiner's
    // bench** (`Station::Bench`), and this is where a refusal used to stand:
    // "a carpenter's bench as a station -- a new block and a new flag for
    // work that needs a knife and a flat place, which is anywhere". A player
    // asked for the bench anyway, and the refusal was wrong about the work.
    // A frame is a knife and a flat place; hanging boards square on it so a
    // door two cells tall swings without racking, or so a bed carries a
    // sleeper, is the thing a bench is for. So the frame, the stool, the
    // straw bed, both chests and the barrel stay in the hands -- the camp's
    // pieces, made where the camp is -- and the four pieces that make a
    // house wait for the bench that is built in one. The bench costs a log,
    // sticks and pegs: stone-age work, on the stone-age side of the ladder.
    r(110, "bed", &[(BLOCK_FRAME, 1), (BLOCK_PLANKS, 3), (BLOCK_LEATHER, 2)], (BLOCK_BED, 1)),

    // The chair is a frame with a seat on it and a back: two boards and two
    // poles for a seat that faces a way and rests half again as fast (see
    // `body::sitting_recovery`) -- and a frame more than the stool, which
    // is what makes it the house's seat rather than the camp's.
    r(112, "chair", &[(BLOCK_FRAME, 1), (BLOCK_PLANKS, 2), (BLOCK_STICK, 2)], (BLOCK_CHAIR, 1)),

    // A frame for the apron, four legs under it and four boards over it.
    r(113, "table", &[(BLOCK_FRAME, 1), (BLOCK_PLANKS, 4), (BLOCK_STICK, 4)], (BLOCK_TABLE, 1)),

    // **A door is a frame boarded over**: the frame is the ledge-and-brace
    // that keeps boards two cells tall from racking, and four boards are
    // what covers it. The frame is where the fastening was chosen, as it is
    // for the chair, so a door is pegged before there is iron and nailed
    // after without a second row -- and boards of any wood hang it (see
    // "any wood" below), so a fir house has a fir door.
    //
    // Rejected: *a door of planks and sticks by hand, before the frame*.
    // A door is what makes a shelter a house -- smoke that stays in, a wolf
    // that stays out -- and a house is the thing the frame is the price of.
    // A first night is spent behind a wall of dirt, and that is a choice the
    // stone age already has.
    r(114, "door", &[(BLOCK_FRAME, 1), (BLOCK_PLANKS, 4)], (BLOCK_DOOR, 1)),

    // **A frame without the flint.** In the field a joint is a tenon shaved
    // to its mortise with a flake, which is what a worked stick is; at a
    // bench a chisel and a vice cut it square out of a plain stick. The
    // pegs are still pegs. What it decides: flint is the stone age's
    // scarcest work, and the frame is where most of it went, so a player
    // who carries sticks home saves four strikes a frame -- and one who
    // needs a door at a far camp still has the flint way.
    r(204, "bench frame", &[(BLOCK_STICK, 4), (BLOCK_PEG, 4)], (BLOCK_FRAME, 1)),

    // ---- what a chisel is for ----
    //
    // **Four rows that are the bench's four rows with less wood in them.**
    // Every one has its chisel-less twin above it and always will: the
    // stone age makes a door out of four boards and a chisel makes it out of
    // two, because a mortise pared square holds where a butt joint has to be
    // doubled. The chisel comes back a point blunter (`used_tool`).
    //
    // Rejected: **the chisel as a requirement on the bench rows**. It would
    // have taken the door, the bed, the chair and the table away from every
    // save that has them, to give them back for the price of a flake -- a
    // toll, which is not a decision.
    r(232, "pared door",
        &[(BLOCK_FRAME, 1), (BLOCK_PLANKS, 2), (BLOCK_FLINT_CHISEL, 1)],
        (BLOCK_DOOR, 1))
        .returns(&[(BLOCK_FLINT_CHISEL, 1)]),
    r(233, "pared chair",
        &[(BLOCK_FRAME, 1), (BLOCK_PLANKS, 1), (BLOCK_STICK, 1), (BLOCK_FLINT_CHISEL, 1)],
        (BLOCK_CHAIR, 1))
        .returns(&[(BLOCK_FLINT_CHISEL, 1)]),
    r(234, "pared table",
        &[(BLOCK_FRAME, 1), (BLOCK_PLANKS, 2), (BLOCK_STICK, 2), (BLOCK_FLINT_CHISEL, 1)],
        (BLOCK_TABLE, 1))
        .returns(&[(BLOCK_FLINT_CHISEL, 1)]),
    r(235, "pared bed",
        &[(BLOCK_FRAME, 1), (BLOCK_PLANKS, 1), (BLOCK_LEATHER, 2), (BLOCK_FLINT_CHISEL, 1)],
        (BLOCK_BED, 1))
        .returns(&[(BLOCK_FLINT_CHISEL, 1)]),
];
