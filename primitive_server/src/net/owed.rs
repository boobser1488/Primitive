//! **What a full queue refused, and the client is still owed.**
//!
//! A player's outgoing queue is bounded and refuses what does not fit
//! (`PlayerHandle::send`); that is what keeps one stalled connection from
//! taking the server's memory with it, and it is not going to change. What
//! changed is what a refusal *means*. It used to mean the message was gone:
//! of some two hundred sends in the server, two looked at the answer, and
//! the pack and the clothes were the only things ever sent again. So a
//! client behind a queue full of chunks could miss a block going down, a
//! chest emptying, a horse being got off or a death, and go on drawing the
//! world as it had last heard it -- for ever, because nothing it did would
//! make the server say it again. "A block of earth that was only on the
//! client" was the pack's case of it; this is every other case.
//!
//! **Every message is one of three things here**, and `kind_of` names every
//! variant so a new one cannot be added without saying which:
//!
//! * **A cell of the world** (`BlockUpdate`, `BlockUpdates`). Remembered by
//!   cell, and what is sent again is what the server's world holds in that
//!   cell *when there is room* -- not what the lost message said, which may
//!   be two changes old by then.
//! * **A state the client keeps a picture of** -- health, a posture, the
//!   chest on screen, the horse under them, the lid of a chest across the
//!   room. Every change to one is sent whole, so the newest message of a
//!   kind is the whole truth about it: the newest one refused is kept here
//!   (`Slot`), and dropped again the moment a newer one of the same kind
//!   gets through. Three are not whole and are added up instead: the breath
//!   a blow cost (`Exerted`), the cells walked on a map (`Trail`), and a
//!   window changed after it was opened (`UpdateForm` onto `OpenForm`).
//! * **An event** -- a notice, a line of chat, a splash of blood, the crack
//!   of a bolt. Not kept. An event late is an event wrong: "you are not
//!   carrying that" a second after the player has moved on answers a
//!   question nobody is asking any more, and none of them leaves the client
//!   believing something about the world that is not so. The snapshots and
//!   the clock are events in this sense too: the next tick's says it again.
//!
//! The pack and the clothes keep the flags they already had
//! (`inventory_dirty`, `equipment_dirty`), which rebuild from the server's
//! own copy and were here first.
//!
//! **Not a second queue.** What is owed goes out through the one queue,
//! behind whatever is in it, once a tick (`resend_owed` in the crate root):
//! every message keeps its order with every other, and a state sent again
//! arrives after anything older than it. Rejected: a reliable queue beside
//! the lossy one, for its reason at `resend_owed` -- two queues are two
//! orders, and a pack overtaking the block it was spent on is a pack drawn
//! against the wrong world. Rejected too: sending every state every few
//! seconds whatever happened, which pays for a rare loss on every player
//! for ever.

use std::collections::{BTreeMap, HashSet};

use primitive_shared::protocol::ServerMessage;

/// A cell of the world, as the block messages name one.
pub type Cell = (i32, i32, i32);

/// **One picture the client keeps**, of which only the newest word counts.
///
/// The order of the variants is the order they are sent again in, and it is
/// chosen: a death before the health that says nought (the client puts the
/// death screen up on `Died`, and a health of nought without one is a body
/// standing at no health); the body before the posture it is put into; the
/// chest's contents before anything that might read them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Slot {
    /// `Died` or `Respawned`: the one that came last is whether they are dead.
    Life,
    Health,
    Breath,
    Nourishment,
    Body,
    Injuries,
    Downed,
    Asleep,
    Posture,
    Mounted,
    Oars,
    Held,
    Flight,
    /// `ChestState` or `ChestClosed`: what the container screen shows, or
    /// that it is shut. One slot, because a close after a refused contents is
    /// a screen that is shut, and the contents must not open it again.
    Chest,
    /// `StationOpen`, `StationBegun` or `StationResult`: where the station
    /// screen is. Sent again only while the server still has the player at
    /// the station (`resend_owed`), or it would open a screen on nothing.
    Station,
    Line,
    Landmarks,
    /// Added up rather than replaced: see `Owed::refused`.
    Trail,
    Discovered,
    Smoke,
    Shelter,
    Weather,
    Figure,
    /// `OpenForm`, `UpdateForm` or `CloseForm`, merged: see `Owed::refused`.
    Form,
    /// Added up rather than replaced: see `Owed::refused`.
    Exerted,
    // What lies in a cell beside its block, by the cell. Sent again only to
    // a client that still holds the chunk: one that let it go is sent all of
    // these again behind the chunk when it comes back, and a lid sent for a
    // chunk it does not have would outlive the chunk on its side.
    Lid(Cell),
    Worn(Cell),
    Pottery(Cell),
    SetDown(Cell),
}

/// The world cell a held-water entry names: its chunk and its flat index
/// (`Chunk::index`) undone.
fn held_cell(chunk: primitive_shared::types::ChunkPos, index: u32) -> Cell {
    use primitive_shared::types::{CHUNK_SIZE_X, CHUNK_SIZE_Z};
    let index = index as usize;
    let (x, z, y) = (index % CHUNK_SIZE_X, index / CHUNK_SIZE_X % CHUNK_SIZE_Z, index / (CHUNK_SIZE_X * CHUNK_SIZE_Z));
    (chunk.x * CHUNK_SIZE_X as i32 + x as i32, y as i32, chunk.z * CHUNK_SIZE_Z as i32 + z as i32)
}

impl Slot {
    /// The cell a slot is about, for the ones that are about a cell.
    pub fn cell(self) -> Option<Cell> {
        match self {
            Slot::Lid(cell) | Slot::Worn(cell) | Slot::Pottery(cell) | Slot::SetDown(cell) => Some(cell),
            _ => None,
        }
    }
}

/// Which of the three things a message is. See the module note.
enum Kind {
    Cells,
    /// `PositionCorrection`. A state, but not kept as a message: where the
    /// server has the body *now* is what is sent again (`resend_owed`), not
    /// where it had it when the correction was refused -- the player may have
    /// walked on from there, judged and allowed, since.
    Correction,
    Kept(Slot),
    /// Kept by a flag of its own (`inventory_dirty`, `equipment_dirty`).
    Flagged,
    Event,
}

/// **Every variant, by name.** A message added to the protocol without a
/// decision here is a compile error, not a state that a full queue loses
/// for ever without anybody having chosen that.
fn kind_of(message: &ServerMessage) -> Kind {
    use ServerMessage as M;
    match message {
        // ...and the water a cell holds beside its block (`held`), which is
        // the cell's too: owed as the cell, and sent again as the world has
        // it (`resend_owed_cells`).
        M::BlockUpdate(_) | M::BlockUpdates(_) | M::HeldWater { .. } => Kind::Cells,
        M::PositionCorrection { .. } => Kind::Correction,
        M::InventoryState { .. } | M::EquipmentState { .. } => Kind::Flagged,
        M::Died { .. } | M::Respawned { .. } => Kind::Kept(Slot::Life),
        M::Health { .. } => Kind::Kept(Slot::Health),
        M::Breath { .. } => Kind::Kept(Slot::Breath),
        M::Nourishment { .. } => Kind::Kept(Slot::Nourishment),
        M::Body { .. } => Kind::Kept(Slot::Body),
        M::Injuries { .. } => Kind::Kept(Slot::Injuries),
        M::Downed { .. } => Kind::Kept(Slot::Downed),
        M::Asleep { .. } => Kind::Kept(Slot::Asleep),
        M::Posture { .. } => Kind::Kept(Slot::Posture),
        M::Mounted { .. } => Kind::Kept(Slot::Mounted),
        M::Oars { .. } => Kind::Kept(Slot::Oars),
        M::Held { .. } => Kind::Kept(Slot::Held),
        M::Flight { .. } => Kind::Kept(Slot::Flight),
        M::ChestState { .. } | M::ChestClosed => Kind::Kept(Slot::Chest),
        M::StationOpen { .. } | M::StationBegun { .. } | M::StationResult { .. } => Kind::Kept(Slot::Station),
        M::Line { .. } => Kind::Kept(Slot::Line),
        M::Landmarks { .. } => Kind::Kept(Slot::Landmarks),
        M::Trail { .. } => Kind::Kept(Slot::Trail),
        M::Discovered { .. } => Kind::Kept(Slot::Discovered),
        M::Smoke { .. } => Kind::Kept(Slot::Smoke),
        M::Shelter { .. } => Kind::Kept(Slot::Shelter),
        M::WeatherSync { .. } => Kind::Kept(Slot::Weather),
        M::YourFigure(_) => Kind::Kept(Slot::Figure),
        M::OpenForm { .. } | M::UpdateForm { .. } | M::CloseForm { .. } => Kind::Kept(Slot::Form),
        M::Exerted { .. } => Kind::Kept(Slot::Exerted),
        M::ChestLid { x, y, z, .. } => Kind::Kept(Slot::Lid((*x, *y, *z))),
        M::BodyWorn { x, y, z, .. } => Kind::Kept(Slot::Worn((*x, *y, *z))),
        M::PitPottery { x, y, z, .. } => Kind::Kept(Slot::Pottery((*x, *y, *z))),
        M::SetDownItem { x, y, z, .. } => Kind::Kept(Slot::SetDown((*x, *y, *z))),
        // Said again by the next tick, or by the client asking again: the
        // chunk is re-requested on the client's own timer, the snapshots and
        // the clock and the keepalive come round by themselves.
        M::ChunkData(_) | M::Snapshot { .. } | M::Entities { .. } | M::TimeSync { .. } | M::Ping { .. } => Kind::Event,
        // Events: late is wrong, and none of them leaves a picture behind.
        // `Struck`'s daze and `TreeFall`'s logs included -- the daze is over in
        // a second either way, and the logs land as block changes.
        M::Chat { .. }
        | M::Notice { .. }
        | M::Said { .. }
        | M::Error(_)
        | M::Blood { .. }
        | M::Staked { .. }
        | M::IceCracked { .. }
        // A whistle heard late is a whistle from somewhere the friend has
        // walked on from: an event, and dropped like one.
        | M::Whistled { .. }
        // ...and a stroke of a pestle heard late is a stroke already over:
        // the bowl's state is the block, which is resent on its own.
        | M::Pounded { .. }
        // ...and a roast told late is a roast told again within the second
        // (`logic::spits::TOLD_EVERY_SECONDS`).
        | M::Roasting { .. }
        | M::Caught { .. }
        | M::RackRefused { .. }
        | M::Lightning { .. }
        | M::FishRise { .. }
        | M::Struck { .. }
        | M::Flinch { .. }
        | M::ArrowStruck { .. }
        | M::PickedUp { .. }
        | M::Upheaval { .. }
        | M::TreeFall(_)
        | M::Tracks(_)
        // A native mod's own message: the game cannot know whether it is a
        // state or an event, and an event is the answer that never resends
        // something the mod did not ask to be resent.
        | M::Mod { .. } => Kind::Event,
        // Who is here: a name missed is a chat line missed, and the figure
        // itself comes and goes with the snapshot.
        M::PlayerJoined { .. } | M::PlayerLeft { .. } | M::PlayerPresent { .. } => Kind::Event,
        // The door and the handshake: sent before play, into an empty queue,
        // or answers the client asks for again.
        M::Welcome { .. }
        | M::Operator { .. }
        | M::Rejected(_)
        | M::Kick(_)
        | M::Extensions(_)
        | M::Handshake(_)
        | M::DeviceKey { .. }
        // The client must see the opening before an interruption or result;
        // none of these is a replaceable snapshot of the frame.
        | M::WorkOpen { .. } | M::WorkInterrupted | M::WorkEnded { .. } => Kind::Event,
    }
}

/// What one player is owed. Lives behind its own lock on the handle
/// (`PlayerHandle::owed`), taken by every send and held across nothing but
/// the queue: a leaf lock, so a send from under the player's state lock is
/// safe, and nothing here ever takes the state lock.
#[derive(Default, Debug)]
pub struct Owed {
    kept: BTreeMap<Slot, ServerMessage>,
    cells: HashSet<Cell>,
    correction: Option<String>,
}

impl Owed {
    pub fn is_empty(&self) -> bool {
        self.kept.is_empty() && self.cells.is_empty() && self.correction.is_none()
    }

    /// Whether there are kept states, as against cells or a correction.
    pub fn has_kept(&self) -> bool {
        !self.kept.is_empty()
    }

    /// The queue refused `message`.
    pub fn refused(&mut self, message: ServerMessage) {
        match kind_of(&message) {
            Kind::Cells => match message {
                ServerMessage::BlockUpdate(change) => {
                    self.cells.insert((change.global_x, change.global_y, change.global_z));
                }
                ServerMessage::BlockUpdates(changes) => {
                    self.cells.extend(changes.iter().map(|c| (c.global_x, c.global_y, c.global_z)));
                }
                ServerMessage::HeldWater { chunk, cells, .. } => {
                    self.cells.extend(cells.iter().map(|&(index, _)| held_cell(chunk, index)));
                }
                _ => {}
            },
            Kind::Correction => {
                if let ServerMessage::PositionCorrection { reason, .. } = message {
                    self.correction = Some(reason);
                }
            }
            Kind::Kept(slot) => self.keep(slot, message),
            Kind::Flagged | Kind::Event => {}
        }
    }

    fn keep(&mut self, slot: Slot, message: ServerMessage) {
        use ServerMessage as M;
        let merged = match (self.kept.remove(&slot), message) {
            // **Breath spent is a sum**, not a reading: the client takes each
            // one out of the tank it draws. Two refused blows are both owed.
            (Some(M::Exerted { spent: before }), M::Exerted { spent }) => M::Exerted { spent: before + spent },
            // **A walk is cells added**: everything refused is owed, a whole
            // trail replaces everything before it, and a mark named twice is
            // the newer name.
            (Some(M::Trail { cells: mut owed, marks: mut owed_marks, whole }), M::Trail { cells, marks, whole: false }) => {
                owed.extend(cells);
                for mark in marks {
                    owed_marks.retain(|kept| kept.at != mark.at);
                    owed_marks.push(mark);
                }
                M::Trail { cells: owed, marks: owed_marks, whole }
            }
            // **A window changed before it was ever seen open** is opened
            // with the change in it; shut before it was seen is nothing to say.
            (Some(M::OpenForm { id, title, .. }), M::UpdateForm { id: changed, elements }) if id == changed => {
                M::OpenForm { id, title, elements }
            }
            (Some(M::OpenForm { id, .. }), M::CloseForm { id: shut }) if id == shut => return,
            (_, newest) => newest,
        };
        self.kept.insert(slot, merged);
    }

    /// The queue took `message`: whatever it says newer than what is owed
    /// is no longer owed.
    pub fn sent(&mut self, message: &ServerMessage) {
        use ServerMessage as M;
        match kind_of(message) {
            Kind::Cells => match message {
                M::BlockUpdate(change) => {
                    self.cells.remove(&(change.global_x, change.global_y, change.global_z));
                }
                M::BlockUpdates(changes) => {
                    for c in changes {
                        self.cells.remove(&(c.global_x, c.global_y, c.global_z));
                    }
                }
                // Not paid by the held water: what is owed of a cell is its
                // block as well, and only a block change says that.
                _ => {}
            },
            Kind::Correction => self.correction = None,
            // A sum is not paid by a later blow.
            Kind::Kept(Slot::Exerted) => {}
            // Nor a walk by a later step: only a whole trail is all of it.
            Kind::Kept(Slot::Trail) => {
                if matches!(message, M::Trail { whole: true, .. }) {
                    self.kept.remove(&Slot::Trail);
                }
            }
            // A change that got through to a window whose opening did not is
            // carried into the opening, which is still owed.
            Kind::Kept(Slot::Form) => match (self.kept.get_mut(&Slot::Form), message) {
                (Some(M::OpenForm { id, elements, .. }), M::UpdateForm { id: changed, elements: now }) if id == changed => {
                    *elements = now.clone();
                }
                _ => {
                    self.kept.remove(&Slot::Form);
                }
            },
            Kind::Kept(slot) => {
                self.kept.remove(&slot);
            }
            Kind::Flagged | Kind::Event => {}
        }
    }

    pub fn take_cells(&mut self) -> Vec<Cell> {
        let mut cells: Vec<Cell> = self.cells.drain().collect();
        // In an order, so what is sent again is the same bytes for the same
        // loss -- a test that reads it is not reading a hash.
        cells.sort_unstable();
        cells
    }

    pub fn take_correction(&mut self) -> Option<String> {
        self.correction.take()
    }

    /// Every kept state, in `Slot` order, taken out.
    pub fn take_kept(&mut self) -> Vec<(Slot, ServerMessage)> {
        std::mem::take(&mut self.kept).into_iter().collect()
    }

    /// Puts back what could not be sent again. Only into empty slots: a
    /// newer word refused meanwhile is the one owed.
    pub fn put_back(&mut self, rest: impl IntoIterator<Item = (Slot, ServerMessage)>) {
        for (slot, message) in rest {
            self.kept.entry(slot).or_insert(message);
        }
    }
}

#[cfg(test)]
#[path = "owed_tests.rs"]
mod tests;
