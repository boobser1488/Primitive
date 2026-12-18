//! **A piece worked by hand, cell by cell**: the core every grid craft
//! stands on. A hide scraped on its frame is the first (`scraping`); a
//! flint knapped to a head, a lump of clay formed, a block of wood carved
//! with a chisel are the ones this was written to carry next, and none of
//! them may need this file changed to do it.
//!
//! ## What a piece is
//!
//! A grid of at most [`MAX_SIDE`] by [`MAX_SIDE`] cells, some of which are
//! not the piece at all (a hide is not a rectangle, a flint nodule is not
//! one either). Every cell of the piece carries two numbers that are the
//! whole of the craft:
//!
//! * **`left`**: how many passes of the tool there still are between it and
//!   the line the work is aiming for -- fur and fat on a hide, stone outside
//!   a tool head's outline, clay above a pot's wall.
//! * **`give`**: how many passes *past* that line it takes before the cell
//!   is spoiled. A hide's back has one -- scraped past clean it is cut thin,
//!   and only the next pass tears it -- and its belly has none. A flint's
//!   head has none either: a flake knocked off the edge you meant to keep is
//!   gone.
//!
//! What the tool does to a cell is one rule, [`Piece::pass`]: take a layer
//! if there is one, thin the cell if there is not, spoil it when the give
//! is used up. Everything a particular craft means by "good work" is its own
//! module's (`scraping::judge`); this one only counts ([`Tally`]).
//!
//! ## The shape of the authority
//!
//! The timing games' shape (`minigame`), for their reason: **the server
//! seeds the piece, the client draws it from the seed, records the strokes
//! and sends them in one message; the server replays them against its own
//! clock with these same functions** ([`replay`]). One message rather than
//! one a stroke, because a stroke a sixth of a second long sent as it is
//! made is a game played against the network, and a hide is fifty strokes.
//!
//! **One worker for both sides** ([`Worker`]). The client does not keep its
//! own copy of what a pass does: it feeds every touch to the same `Worker`
//! the server's replay is made of, as it happens, and draws the piece the
//! worker holds. A second implementation on the screen would be a screen
//! that shows a clean cell the server calls torn -- the bug `minigame`'s
//! note warns about for a sweet spot, and worse here, because what is drawn
//! is what the player decides the next stroke from.
//!
//! ## What stops a cheat
//!
//! The run is a list of strokes, and a stroke a list of [`Touch`]es -- the
//! cell the tool entered and the millisecond it did. A client that lies
//! about them is the whole of the threat, and [`Worker::touch`] refuses
//! every version of it that matters:
//!
//! 1. **The piece.** A touch on a cell that is not the piece is not work;
//!    neither is a touch on a cell the grid does not have.
//! 2. **The path.** A stroke goes from a cell to a cell it shares an edge or
//!    a corner with. A tool does not jump, and a run of "strokes" each one
//!    cell long, every one landing exactly on the thickest fur, is a client
//!    that has stopped dragging anything.
//! 3. **The hand.** Two cells of one stroke closer than [`Hand::hand_ms`],
//!    the tool laid down again sooner than [`Hand::lift_ms`] after it was
//!    lifted, a first touch inside [`Hand::first_ms`], or time that runs
//!    backwards: none of those is a person.
//! 4. **The clock.** The server timed the run. Work that claims to have
//!    happened after the moment the server is judging it, plus
//!    [`CLOCK_SLACK_MS`], is refused whatever it says -- the rule that
//!    catches the bot, as it is at the anvil.
//! 5. **The piece sets.** Nothing after [`Hand::limit_ms`]: a hide stiffens
//!    on its frame, clay dries, and work the client says it did on a stiff
//!    hide is work it did not do.
//!
//! What is deliberately *not* defended against is a program that drags a
//! perfect line in real time: it waits out the run like anybody, and it
//! wins a hide. A defence against it would be a defence against care.
//!
//! ## How the next games sit on this
//!
//! * **Knapping a flint head.** A nodule's outline is the piece; the cells
//!   inside the head's pattern have `left: 0, give: 0` and the ones outside
//!   it `left: 1, give: 0`. A blow is a stroke one touch long (a tap); a
//!   tap on a cell outside the head knocks it off, a tap on a head cell
//!   breaks the head there. `skip_ms` is zero -- a blow does not skip -- and
//!   the slip a poor hammerstone has is what [`Hand::slip`] already is: the
//!   blow takes the next cell too. The judge counts head cells broken and
//!   outside cells still standing.
//! * **Forming clay.** The lump is the piece, every cell `left: 1`, the
//!   wall's cells `give: 2` (clay pushed thin is pushed back) and the rest
//!   `give: 0`. A drag that crosses the wall thins it; crossing it twice
//!   more spoils the pot. `limit_ms` is the clay drying in the hand.
//! * **Carving wood with a chisel.** As knapping, with `left` of two or
//!   three for the depth of the relief and the grain as `give`: a cell whose
//!   grain runs across the stroke has none.
//!
//! Each is a `lay_out` and a `judge` in a module of its own beside
//! `scraping`, and a variant appended to [`Work`]. Nothing here changes.

use serde::{Deserialize, Serialize};

/// The longest side a piece may have, in cells.
///
/// Ten, because a cell has to be a finger wide on a phone (`Layout::finger`)
/// and ten fingers is as much as fits across a phone held sideways with the
/// panel's buttons beside it. A cell index fits a byte with room to spare,
/// which is what a [`Touch`] spends on it.
pub const MAX_SIDE: u8 = 10;

/// How far a client's clock may run ahead of the server's: the timing games'
/// number (`minigame::CLOCK_SLACK_MS`), for their reasons -- the flight of
/// the opening message and the closing one, and a frame at each end.
pub const CLOCK_SLACK_MS: u32 = crate::minigame::CLOCK_SLACK_MS;

/// The most strokes a run may carry, and the most touches in all.
///
/// **Bounds on what the server allocates, not rules of the craft.** A hide
/// of forty cells three layers deep is a hundred and twenty passes at the
/// very most, laid one stroke a pass; four hundred strokes is more than a
/// careful player makes in the whole of the time a hide stays supple, and a
/// run longer than this is a client sending a list it chose the length of.
pub const MAX_STROKES: usize = 400;
/// See [`MAX_STROKES`]. A stroke across the whole of the widest piece and
/// back, ten times over, is two hundred touches; a run is never that.
pub const MAX_TOUCHES: usize = 2000;

/// Which piece of handwork is under way.
///
/// On the wire (`ServerMessage::WorkOpen`). **Appended to, never
/// reordered**: the index is what is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Work {
    /// A fresh skin on its frame, fleshed and dehaired with a knife
    /// (`scraping`).
    Scrape,
}

/// One cell the tool entered, and when: milliseconds from the moment the
/// server opened the work. See [`Worker::touch`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Touch {
    /// The cell, as [`Piece::index`] numbers them: across, then down.
    pub cell: u8,
    pub at: u32,
}

/// The tool laid on the piece, drawn across it, and lifted: every cell it
/// entered, in order. A tap is a stroke one touch long.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Stroke {
    pub touches: Vec<Touch>,
}

/// One cell of a piece. See the module note for what the two numbers mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cell {
    /// Whether the piece has this cell at all.
    pub present: bool,
    /// How many layers it started with, for the judge and for the picture:
    /// a cell with one layer left of three is drawn differently from a cell
    /// with one layer left of one.
    pub start: u8,
    /// How many are still on it.
    pub left: u8,
    /// How many passes past clean it takes before it is spoiled.
    pub give: u8,
    /// How many passes past clean it has taken.
    pub cut: u8,
}

impl Cell {
    /// A cell of the piece with `layers` to take off and `give` to spare.
    pub fn of(layers: u8, give: u8) -> Cell {
        Cell { present: true, start: layers, left: layers, give, cut: 0 }
    }

    /// Spoiled: a hole in a hide, a flake off the edge of a head.
    pub fn is_broken(&self) -> bool {
        self.present && self.cut > self.give
    }

    /// Worked past the line and not yet spoiled: a hide cut thin.
    pub fn is_thin(&self) -> bool {
        self.present && self.cut > 0 && !self.is_broken()
    }

    /// At the line, untouched past it: the work this cell wanted, done.
    pub fn is_clean(&self) -> bool {
        self.present && self.left == 0 && self.cut == 0
    }
}

/// What one pass did to the cell it crossed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    /// Nothing there to work: off the piece, or spoiled already.
    Missed,
    /// The tool went over too fast to bite (`Hand::skip_ms`).
    Skipped,
    /// A layer came off -- or two, on a slip.
    Took,
    /// The cell was clean and the pass went past the line.
    Thinned,
    /// ...and this one spoiled it.
    Broke,
}

/// A grid of cells, some of them the piece.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub width: u8,
    pub height: u8,
    pub cells: Vec<Cell>,
}

impl Piece {
    /// A piece drawn from rows of text: `'.'` is not the piece, and a digit
    /// is a cell with that many layers, given `give` by `give_of(x, y)`.
    ///
    /// **Text because a shape is easiest to argue about where it can be
    /// seen**: the hide's outline in `scraping` reads as a hide in the
    /// source, and a reviewer can tell a leg from a belly without running
    /// anything.
    pub fn from_rows(rows: &[&str], give_of: impl Fn(u8, u8) -> u8) -> Piece {
        let height = rows.len().min(MAX_SIDE as usize) as u8;
        let width = rows.iter().map(|row| row.len()).max().unwrap_or(0).min(MAX_SIDE as usize) as u8;
        let mut cells = vec![Cell::default(); usize::from(width) * usize::from(height)];
        for (y, row) in rows.iter().take(usize::from(height)).enumerate() {
            for (x, c) in row.bytes().take(usize::from(width)).enumerate() {
                if let Some(layers) = (c as char).to_digit(10) {
                    cells[y * usize::from(width) + x] = Cell::of(layers as u8, give_of(x as u8, y as u8));
                }
            }
        }
        Piece { width, height, cells }
    }

    /// The index of a cell, across then down. `None` off the grid.
    pub fn index(&self, x: u8, y: u8) -> Option<u8> {
        if x < self.width && y < self.height {
            Some(y * self.width + x)
        } else {
            None
        }
    }

    /// Where cell `index` is on the grid.
    pub fn xy(&self, index: u8) -> (u8, u8) {
        let width = self.width.max(1);
        (index % width, index / width)
    }

    /// The cell at `index`, if the grid has one there.
    pub fn cell(&self, index: u8) -> Option<&Cell> {
        self.cells.get(usize::from(index))
    }

    /// Is `index` a cell of the piece?
    pub fn holds(&self, index: u8) -> bool {
        self.cell(index).is_some_and(|cell| cell.present)
    }

    /// Do two cells share an edge or a corner? A stroke may only go from
    /// one to the next if they do (rule 2 of the module note).
    pub fn touching(&self, a: u8, b: u8) -> bool {
        let ((ax, ay), (bx, by)) = (self.xy(a), self.xy(b));
        a != b && ax.abs_diff(bx) <= 1 && ay.abs_diff(by) <= 1
    }

    /// One pass of the tool over cell `index`, taking `bite` layers: one
    /// for an ordinary pass, two for a slip, none for a skip
    /// ([`Worker::bite`]).
    pub fn pass(&mut self, index: u8, bite: u8) -> Pass {
        let Some(cell) = self.cells.get_mut(usize::from(index)) else {
            return Pass::Missed;
        };
        if !cell.present || cell.is_broken() {
            return Pass::Missed;
        }
        if bite == 0 {
            return Pass::Skipped;
        }
        let mut what = Pass::Took;
        for _ in 0..bite {
            if cell.left > 0 {
                cell.left -= 1;
            } else {
                // **Past the line, every bite counts**: a slip on a cell with
                // one layer left takes that layer and cuts into what is
                // under it, which is what a slip is.
                cell.cut = cell.cut.saturating_add(1);
                what = if cell.is_broken() { Pass::Broke } else { Pass::Thinned };
                if cell.is_broken() {
                    break;
                }
            }
        }
        what
    }

    /// Counts what the piece is now. See [`Tally`].
    pub fn tally(&self) -> Tally {
        let mut tally = Tally::default();
        for cell in self.cells.iter().filter(|cell| cell.present) {
            tally.cells += 1;
            tally.start += u32::from(cell.start);
            tally.left += u32::from(cell.left);
            if cell.is_broken() {
                tally.broken += 1;
            } else if cell.is_thin() {
                tally.thin += 1;
            } else if cell.is_clean() {
                tally.clean += 1;
            }
            if cell.start > 0 && cell.left == cell.start && cell.cut == 0 {
                tally.untouched += 1;
            }
        }
        tally
    }
}

/// What a piece comes to, counted. A craft's `judge` reads this and decides
/// what the counts are worth; nothing here says what is good.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tally {
    /// Cells of the piece.
    pub cells: u32,
    /// ...at the line and no further.
    pub clean: u32,
    /// ...past it and not spoiled.
    pub thin: u32,
    /// ...spoiled.
    pub broken: u32,
    /// ...never touched at all.
    pub untouched: u32,
    /// Layers the piece started with, and layers still on it.
    pub start: u32,
    pub left: u32,
}

/// The rules of the hand for one piece: how fast a person can move the
/// tool, how fast is too fast to bite, how likely the tool is to slip, and
/// how long the piece stays workable. A craft builds one from the tool in
/// the hand (`scraping::hand`), and the server sends the one number of it
/// that depends on the tool -- the slip -- with the opening message, so the
/// client is drawing with exactly the hand it is judged by.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hand {
    /// The floor between two cells of one stroke.
    pub hand_ms: u32,
    /// The floor between lifting the tool and laying it down again.
    pub lift_ms: u32,
    /// Nothing before this: the piece has not been seen yet.
    pub first_ms: u32,
    /// Under this between two cells of one stroke, the tool skips the
    /// second without biting. Zero for a craft whose blows do not skip.
    pub skip_ms: u32,
    /// The chance a pass bites twice, 0..1: a worn or poor tool catches.
    pub slip: f32,
    /// After this the piece has set and nothing more is work.
    pub limit_ms: u32,
}

/// Why a run was thrown out. See the module note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// More strokes or touches than a run can have.
    Count,
    /// A touch that is not on the piece.
    OffPiece,
    /// A stroke that jumped between cells that do not touch.
    Jumped,
    /// Faster than a hand, or time running backwards.
    Rushed,
    /// Work on a piece that had already set.
    Late,
    /// Work the server's clock says has not happened yet.
    Ahead,
}

impl Refusal {
    /// What the player is told. The timing games' words where the rule is
    /// theirs, and the one rule they never needed in its own words.
    pub fn note(self) -> crate::notice::Notice {
        use crate::notice::Notice;
        match self {
            Refusal::Count => Notice::NotARun,
            Refusal::OffPiece | Refusal::Jumped => Notice::StrokeOffThePiece,
            Refusal::Rushed => Notice::Rushed,
            Refusal::Late => Notice::PieceHasSet,
            Refusal::Ahead => Notice::RunNotYet,
        }
    }
}

/// One round of the integer hash `minigame::target` uses, over the seed and
/// a counter: the same number wherever it is asked for, so a client drawing
/// a slip as it happens and a server replaying it agree without either
/// stepping a generator in the other's order.
fn mix(seed: u32, n: u32) -> u32 {
    let mut h = seed ^ n.wrapping_mul(0x9E37_79B9);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    h
}

/// A 0..1 number from the seed and a counter, for whatever a craft draws
/// from its seed: the layers of a hide, where a scar is.
pub fn draw(seed: u32, n: u32) -> f32 {
    (mix(seed, n) % 10_000) as f32 / 10_000.0
}

/// The work being done: the piece as it is now, and where the hand is.
///
/// **What both sides run.** The server feeds it the whole run at once
/// ([`replay`]); the client feeds it each touch as the finger makes it and
/// draws `piece` -- see the module note for why there is one of these and
/// not two.
#[derive(Debug, Clone)]
pub struct Worker {
    pub piece: Piece,
    pub hand: Hand,
    seed: u32,
    /// Passes made so far, counted across the whole run: the counter the
    /// slip is drawn from, so the tenth pass slips or not whichever stroke
    /// it was in.
    passes: u32,
    /// The last touch, while the tool is on the piece.
    on: Option<Touch>,
    /// When the tool was last lifted, or last touched: the floor under the
    /// next touch.
    last_at: Option<u32>,
    strokes: usize,
    touches: usize,
    /// What the run did, counted as it went.
    pub skipped: u32,
    pub slipped: u32,
}

impl Worker {
    pub fn new(piece: Piece, hand: Hand, seed: u32) -> Worker {
        Worker { piece, hand, seed, passes: 0, on: None, last_at: None, strokes: 0, touches: 0, skipped: 0, slipped: 0 }
    }

    /// Is the tool on the piece -- in the middle of a stroke?
    pub fn is_on(&self) -> bool {
        self.on.is_some()
    }

    /// The cell the tool is on, if it is on one.
    pub fn on_cell(&self) -> Option<u8> {
        self.on.map(|touch| touch.cell)
    }

    /// **The earliest a touch made now may be stamped**, starting a stroke
    /// (`starting`) or going on with one.
    ///
    /// A lower bound for acceptance, not a timestamp to substitute for a
    /// rushed touch: repeatedly borrowing time from the next stroke turns
    /// ordinary rapid input into a run the server refuses as ahead.
    pub fn earliest(&self, starting: bool) -> u32 {
        let floor = if starting { self.hand.lift_ms } else { self.hand.hand_ms };
        match self.last_at {
            Some(last) => last.saturating_add(floor),
            None => self.hand.first_ms,
        }
    }

    /// How many layers a pass `gap` milliseconds after the last cell of its
    /// stroke bites: none if the tool was going too fast to bite, two if it
    /// slipped, one otherwise. `None` for the cell a stroke starts on, where
    /// the tool is laid down rather than dragged and cannot skip.
    fn bite(&mut self, gap: Option<u32>) -> u8 {
        let n = self.passes;
        self.passes = self.passes.wrapping_add(1);
        if gap.is_some_and(|gap| gap < self.hand.skip_ms) {
            self.skipped += 1;
            return 0;
        }
        if draw(self.seed, n) < self.hand.slip {
            self.slipped += 1;
            return 2;
        }
        1
    }

    /// The tool enters `cell` at `at`. Refuses on every rule of the module
    /// note but the clock, which is [`replay`]'s: only the server knows what
    /// time it is.
    ///
    /// **A refused touch changes nothing**, which is what lets the client ask
    /// this of a touch before it records it: one the server would refuse is
    /// dropped on the screen rather than sent, so a nervous finger never
    /// costs a player the whole hide (`minigame::press_counts`, for a drag).
    pub fn touch(&mut self, cell: u8, at: u32) -> Result<Pass, Refusal> {
        let starting = self.on.is_none();
        let strokes = self.strokes + usize::from(starting);
        let touches = self.touches + 1;
        if strokes > MAX_STROKES || touches > MAX_TOUCHES {
            return Err(Refusal::Count);
        }
        if !self.piece.holds(cell) {
            return Err(Refusal::OffPiece);
        }
        if at > self.hand.limit_ms {
            return Err(Refusal::Late);
        }
        if at < self.earliest(starting) {
            return Err(Refusal::Rushed);
        }
        let gap = match self.on {
            Some(last) if !self.piece.touching(last.cell, cell) => return Err(Refusal::Jumped),
            Some(last) => Some(at - last.at),
            None => None,
        };
        self.strokes = strokes;
        self.touches = touches;
        let bite = self.bite(gap);
        self.on = Some(Touch { cell, at });
        self.last_at = Some(at);
        Ok(self.piece.pass(cell, bite))
    }

    /// The tool comes off the piece.
    pub fn lift(&mut self) {
        self.on = None;
    }

    /// The time of the last touch, which is the time the run claims to have
    /// lasted.
    pub fn last_at(&self) -> Option<u32> {
        self.last_at
    }
}

/// Replays a whole run against a fresh piece: every rule of the module
/// note, the clock last. `elapsed_ms` is what the *server's* clock says has
/// passed since it opened the work -- the one number the client never
/// touches.
pub fn replay(piece: Piece, hand: Hand, seed: u32, strokes: &[Stroke], elapsed_ms: u32) -> Result<Worker, Refusal> {
    if strokes.len() > MAX_STROKES || strokes.iter().map(|stroke| stroke.touches.len()).sum::<usize>() > MAX_TOUCHES {
        return Err(Refusal::Count);
    }
    let mut worker = Worker::new(piece, hand, seed);
    for stroke in strokes {
        for touch in &stroke.touches {
            worker.touch(touch.cell, touch.at)?;
        }
        worker.lift();
    }
    // `saturating_add`, for `minigame::judge`'s reason: a wrap would be a
    // rule that stops refusing at exactly the input worth refusing.
    if worker.last_at().unwrap_or(0) > elapsed_ms.saturating_add(CLOCK_SLACK_MS) {
        return Err(Refusal::Ahead);
    }
    Ok(worker)
}

#[cfg(test)]
#[path = "handwork_tests.rs"]
mod tests;
