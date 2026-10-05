//! **A barter stall**: goods left out with a price on them, for whoever
//! comes by while their owner is away.
//!
//! On a server the two people who want to trade are rarely online at once.
//! A stall is how one of them trades anyway: "four flint for a hide", with
//! the flint on the counter and the hide waiting in the till when the owner
//! comes home. What it decides for the owner is *how much to put out and
//! where* -- a stall is not a lock (see the server's `stall_broken`), so a
//! stall stocked with a winter's copper by the road is a bet on the road.
//!
//! ## Where the goods are
//!
//! In the container store, like a chest's: the counter is squares
//! [`STOCK`] and the till is squares [`TAKINGS`] of one inventory at the
//! stall's cell. That is the whole of why a stall saves, spills, closes
//! and shows itself the way a chest does without a line of that written
//! twice. What is *not* a chest's is who owns it and what it asks, which
//! is the server's (`logic::stalls`), and the rule of a trade, which is
//! here so that the rule can be tested on two inventories.
//!
//! Rejected: **stock and takings as counts on the offer** ("twelve flint
//! left"). A count cannot carry a worn tool or a jug of grain -- both live
//! in the stack's own `damage` -- so an axe sold off a stall would arrive
//! new, and a counter that makes things better is a counter people would
//! use as a repair bench.

use serde::{Deserialize, Serialize};

use crate::inventory::Inventory;
use crate::types::{block_kind, is_known_block, BlockId, BLOCK_AIR};

/// The counter: what the owner has put out to sell.
pub const STOCK: std::ops::Range<usize> = 0..10;
/// The till: what buyers have paid, waiting for the owner.
///
/// **As small as the counter, on purpose.** A full till refuses the next
/// trade ([`Refusal::TillFull`]), and that is the decision it puts to the
/// owner: a stall left for a week sells until the till is full and then
/// stops, so a busy stall has to be visited. A till as big as a chest
/// would be a stall that never needs its owner, which is a shop with
/// nobody in it -- not a trade.
pub const TAKINGS: std::ops::Range<usize> = 10..20;
/// How many offers a stall carries.
///
/// Three: enough for "flint for hides, flint for meat, an axe for copper",
/// and few enough to read at a glance on a phone. It is also the number of
/// rows the screen has room for above the pack without shrinking it.
pub const OFFERS: usize = 3;
/// The most of either side one lot may be.
///
/// Half a stack. More would be a price nobody could carry in one trip, and
/// a lot is what one click moves.
pub const MAX_LOT: u32 = 64;

/// "`give_count` of `give` for `take_count` of `take`": one lot.
///
/// **Kinds, not exact ids**, the way a recipe names its ingredients
/// (`Inventory::count`): a price of bread is paid in bread whether it was
/// baked this morning or yesterday, and a stall that refused yesterday's
/// loaf would be a stall nobody could work out how to pay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Offer {
    pub give: BlockId,
    pub give_count: u32,
    pub take: BlockId,
    pub take_count: u32,
}

impl Offer {
    /// Could this be a real price at all? Checked on the server for every
    /// offer a client names and for every one read back off a disk.
    pub fn is_valid(&self) -> bool {
        let real = |block: BlockId| block_kind(block) != BLOCK_AIR && is_known_block(block);
        real(self.give)
            && real(self.take)
            && (1..=MAX_LOT).contains(&self.give_count)
            && (1..=MAX_LOT).contains(&self.take_count)
    }
}

/// Why a trade or a change to a stall was refused.
///
/// **A reason rather than a sentence**, for `ServerMessage::RackRefused`'s
/// reason: the words belong to the reader's language, and `Error` carries
/// English.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Refusal {
    /// Only the owner may set a price, stock the counter or empty the till.
    NotYours,
    /// There is no offer in that row.
    NoOffer,
    /// **The offer changed between the look and the click.** The buyer names
    /// the offer they saw (`ClientMessage::StallBuy`), and one that has been
    /// repriced since is refused rather than taken at the new price -- or an
    /// owner could watch a buyer reach for "four flint for a hide" and make
    /// it "one flint for a hide" under their hand.
    OfferChanged,
    /// Not a whole lot of it left on the counter.
    SoldOut,
    /// The buyer is not carrying the price.
    CannotPay,
    /// The buyer's pack has no room for what they would get.
    NoRoom,
    /// The till has no room for the price. See [`TAKINGS`].
    TillFull,
    /// Not a price the game can have: an unknown thing, or a count of none.
    BadOffer,
}

/// May `block` be put into `slot` of a stall by hand?
///
/// The counter only. **Nothing is put into the till by hand**: it is where
/// the stall puts the price, and a till the owner could fill themselves is
/// a till full of stones that refuses every buyer (`Refusal::TillFull`).
pub fn accepts(slot: usize, _block: BlockId) -> bool {
    STOCK.contains(&slot)
}

/// How many whole lots of `offer` the counter holds.
pub fn lots_in_stock(store: &Inventory, offer: &Offer) -> u32 {
    store.count_within(STOCK, offer.give) / offer.give_count.max(1)
}

/// Can this pack pay for one lot?
pub fn can_pay(pack: &Inventory, offer: &Offer) -> bool {
    pack.count(offer.take) >= offer.take_count
}

/// One lot of `offer`: the goods off the counter into `pack`, the price out
/// of `pack` into the till -- **both or neither**.
///
/// Worked on copies and written back only when every step has succeeded,
/// so no order of failures can leave a count missing: the rule every
/// inventory move in this game keeps ("a stack is never in neither"). Each
/// stack goes as the thing it is, wear and contents included (see the
/// module note's rejected alternative).
///
/// Nothing here knows who is buying or whether they are allowed to; that is
/// the server's, which calls this under the locks that make two buyers one
/// after the other (see the server's `stall_buy`).
pub fn trade(offer: &Offer, store: &mut Inventory, pack: &mut Inventory) -> Result<(), Refusal> {
    if !offer.is_valid() {
        return Err(Refusal::BadOffer);
    }
    if lots_in_stock(store, offer) == 0 {
        return Err(Refusal::SoldOut);
    }
    if !can_pay(pack, offer) {
        return Err(Refusal::CannotPay);
    }
    let mut new_store = store.clone();
    let mut new_pack = pack.clone();
    let whole_pack = 0..new_pack.slots().len();
    // The price first: a buyer paying with the last of something frees the
    // square the goods then land in, which is the order a person would
    // hand things over in.
    if !move_units(&mut new_pack, whole_pack.clone(), &mut new_store, TAKINGS, offer.take, offer.take_count) {
        return Err(Refusal::TillFull);
    }
    if !move_units(&mut new_store, STOCK, &mut new_pack, whole_pack, offer.give, offer.give_count) {
        return Err(Refusal::NoRoom);
    }
    *store = new_store;
    *pack = new_pack;
    Ok(())
}

/// Moves `count` of `kind` out of `from`'s squares in `from_range` into
/// `to`'s in `to_range`, a stack at a time and each as itself. False if
/// there were not that many or they did not all fit -- in which case both
/// are left half-done, which is why [`trade`] only ever hands this copies.
fn move_units(
    from: &mut Inventory,
    from_range: std::ops::Range<usize>,
    to: &mut Inventory,
    to_range: std::ops::Range<usize>,
    kind: BlockId,
    count: u32,
) -> bool {
    let kind = block_kind(kind);
    let mut left = count;
    let end = from_range.end.min(from.slots().len());
    for slot in from_range.start..end {
        if left == 0 {
            break;
        }
        let Some(stack) = from.slots()[slot] else {
            continue;
        };
        if block_kind(stack.block) != kind {
            continue;
        }
        let moving = stack.count.min(left);
        if to.add_worn_within(to_range.clone(), stack.block, moving, stack.damage) != 0 {
            return false;
        }
        from.take_from(slot, moving);
        left -= moving;
    }
    left == 0
}

#[cfg(test)]
#[path = "stall_tests.rs"]
mod tests;
