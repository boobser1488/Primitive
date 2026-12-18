//! The hide on its frame, large, and a knife dragged across it: the screen
//! of the first piece of handwork (`primitive_shared::scraping`).
//!
//! **Nothing here decides anything**, the station screen's rule. Every touch
//! the finger makes is handed to the shared `handwork::Worker` the server
//! replays the run with, and the piece drawn is the piece that worker holds
//! -- so what a player reads off a cell before the next stroke is exactly
//! what the server will judge. A touch the worker refuses is dropped here
//! rather than sent, so a slip of the finger never costs the whole hide.
//!
//! ## A drag, on glass and under a mouse
//!
//! The one screen in the game worked by dragging across buttons-sized
//! targets, and both pointers come to it whole: a mouse as press, cursor and
//! release (`StationScreen::click`, `set_cursor`, `release`); a finger raw,
//! before `Pointer` can turn it into a scroll or a tap ([`ScrapeScreen::touch`],
//! the journal's map's exception and for its reason). Every cell is a finger
//! wide ([`CELL`] is `widgets::FINGER_SIDE` and a little more), so a stroke
//! that means one cell lands in one cell on a phone.
//!
//! **A finger moves farther in a frame than a cell is wide.** The path
//! between the last cell and this one is walked cell by cell
//! ([`cells_between`]) with the elapsed time divided between the crossings:
//! a stroke across the hide is every cell it crossed when enough time has
//! elapsed, not two endpoints with a jump between them.
//!
//! ## The layout, written once
//!
//! Every rectangle comes out of [`Panel`], which both the drawing and the hit
//! test read -- `station_screen`'s rule, held by
//! `a_hide_cell_is_scraped_where_it_is_drawn`.

use std::time::Instant;

use primitive_shared::handwork::{Pass, Stroke, Touch, Worker};
use primitive_shared::scraping::{self, Ending, Stage, Suppleness, Tears};
use primitive_shared::types::BlockId;

use crate::engine::texture::FontAtlas;
use crate::ui::hotbar::HotbarVertex;
use crate::ui::lang::{Language, Msg};
use crate::ui::widgets::{self, Painter, Rect};

/// One cell of the hide, square, in the screen's own units.
///
/// **A finger and a little more** (`widgets::FINGER_SIDE` is 0.15): a cell
/// is the thing a stroke is aimed at, and on a phone it has to be aimed at
/// with a thumb. Authored at this size everywhere, since a screen is never
/// drawn smaller than authored (`Layout::fit`), so it is a finger on every
/// glass and at every interface size.
pub const CELL: f32 = 0.16;
/// The air between two cells, so a cell reads as a cell and a stroke can be
/// seen to cross from one to the next.
const GAP: f32 = 0.008;
const PAD: f32 = 0.05;
/// The two buttons' height where a mouse presses them; a finger's on glass.
const BUTTON_HEIGHT: f32 = 0.11;
const BUTTON_WIDTH: f32 = 0.42;
const BAR_HEIGHT: f32 = 0.014;

fn title_scale() -> f32 {
    widgets::size::title()
}
fn note_scale() -> f32 {
    widgets::size::note()
}

/// What the frame should do about a gesture on this screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    /// The work is over: here is every stroke.
    Done(Vec<Stroke>),
    /// Shut the screen.
    Close,
}

/// Every rectangle on the screen, worked out once for a piece of this size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Panel {
    pub frame: Rect,
    /// The hide's grid, `columns` by `rows` cells.
    pub grid: Rect,
    pub columns: u8,
    pub rows: u8,
    pub cancel: Rect,
    pub done: Rect,
    /// How long the skin stays supple, as a bar that shrinks.
    pub bar: Rect,
    title_top: f32,
    note_top: f32,
}

impl Panel {
    pub fn for_piece(columns: u8, rows: u8) -> Panel {
        let (columns, rows) = (columns.max(1), rows.max(1));
        let grid_width = columns as f32 * CELL;
        let grid_height = rows as f32 * CELL;
        let buttons = widgets::tappable(BUTTON_HEIGHT);
        let heading = PAD + widgets::cell_height(title_scale()) + 0.04;
        let footing = 0.03 + widgets::cell_height(note_scale()) + 0.025 + BAR_HEIGHT + 0.03 + buttons + PAD;
        let width = (grid_width + 2.0 * PAD).max(2.0 * BUTTON_WIDTH + 3.0 * PAD);
        let height = heading + grid_height + footing;
        let frame = Rect::centred(0.0, 0.0, width, height);
        let title_top = frame.y1 - PAD;
        let grid_top = frame.y1 - heading;
        let grid = Rect::new(-grid_width / 2.0, grid_top - grid_height, grid_width / 2.0, grid_top);
        let cancel = Rect::new(frame.x0 + PAD, frame.y0 + PAD, frame.x0 + PAD + BUTTON_WIDTH, frame.y0 + PAD + buttons);
        let done = Rect::new(frame.x1 - PAD - BUTTON_WIDTH, frame.y0 + PAD, frame.x1 - PAD, frame.y0 + PAD + buttons);
        let bar_top = cancel.y1 + 0.03 + BAR_HEIGHT;
        let bar = Rect::new(frame.x0 + PAD, bar_top - BAR_HEIGHT, frame.x1 - PAD, bar_top);
        let note_top = grid.y0 - 0.03;
        Panel { frame, grid, columns, rows, cancel, done, bar, title_top, note_top }
    }

    /// Cell (`x`, `y`) of the grid, counted from the top left -- the way the
    /// piece's rows are written (`scraping::HIDE`) -- with the gap taken off
    /// its edges. What is drawn; [`Panel::cell_at`] is its inverse.
    pub fn cell(&self, x: u8, y: u8) -> Rect {
        let x0 = self.grid.x0 + x as f32 * CELL;
        let y1 = self.grid.y1 - y as f32 * CELL;
        Rect::new(x0 + GAP / 2.0, y1 - CELL + GAP / 2.0, x0 + CELL - GAP / 2.0, y1 - GAP / 2.0)
    }

    /// Which cell a point is over, gaps included: a finger on the line
    /// between two cells is on one of them, never on neither -- a stroke
    /// that crossed a gap and lost a cell in it would be a stroke the knife
    /// lifted out of half way.
    pub fn cell_at(&self, at: (f32, f32)) -> Option<(u8, u8)> {
        if !self.grid.contains(at.0, at.1) {
            return None;
        }
        let x = ((at.0 - self.grid.x0) / CELL).floor();
        let y = ((self.grid.y1 - at.1) / CELL).floor();
        let (x, y) = (x as i32, y as i32);
        (x >= 0 && y >= 0 && x < i32::from(self.columns) && y < i32::from(self.rows)).then_some((x as u8, y as u8))
    }
}

/// How big the screen is in its own space, half each way, for `Layout::fit`.
pub fn extent_for(columns: u8, rows: u8) -> (f32, f32) {
    let panel = Panel::for_piece(columns, rows);
    (panel.frame.width() / 2.0, panel.frame.height() / 2.0)
}

/// The cells a straight line from cell `a` to cell `b` crosses, `a` left out
/// and `b` put in: the path a finger took in one frame.
///
/// **Diagonal steps allowed**, because a stroke may go corner to corner
/// (`Piece::touching`) and a line through a grid that only stepped
/// sideways would put an elbow in every slanted stroke -- a cell the knife
/// never crossed, scraped.
pub fn cells_between(a: (u8, u8), b: (u8, u8)) -> Vec<(u8, u8)> {
    let (mut x, mut y) = (i32::from(a.0), i32::from(a.1));
    let (tx, ty) = (i32::from(b.0), i32::from(b.1));
    let mut out = Vec::new();
    while (x, y) != (tx, ty) {
        x += (tx - x).signum();
        y += (ty - y).signum();
        out.push((x as u8, y as u8));
    }
    out
}

/// The screen, while the work is open.
pub struct ScrapeScreen {
    worker: Worker,
    skin: BlockId,
    opened: Instant,
    /// Every stroke finished, and the one under the knife.
    strokes: Vec<Stroke>,
    current: Vec<Touch>,
    /// The pointer is down: a mouse button held, or a finger on the glass.
    pressed: bool,
    /// The finger that is the knife, on glass. A second finger is a palm.
    finger: Option<crate::platform::TouchId>,
    cursor: Option<(f32, f32)>,
    /// Handed in: nothing more is recorded.
    sent: bool,
    /// What the server said it came to.
    ending: Option<Ending>,
    /// A blow knocked the knife off: said on the screen.
    knocked: bool,
    /// Passes made since the frame last asked, for the sound: a rasp a pass,
    /// a tear a hole.
    rasps: u32,
    tears: u32,
}

impl ScrapeScreen {
    /// The work the server opened: the skin laid out from its seed, the knife
    /// slipping at the rate it said.
    pub fn open(seed: u32, skin: BlockId, slip: f32) -> ScrapeScreen {
        let piece = scraping::lay_out(seed, skin);
        ScrapeScreen {
            worker: Worker::new(piece, scraping::hand(slip), seed),
            skin,
            opened: Instant::now(),
            strokes: Vec::new(),
            current: Vec::new(),
            pressed: false,
            finger: None,
            cursor: None,
            sent: false,
            ending: None,
            knocked: false,
            rasps: 0,
            tears: 0,
        }
    }

    /// A screen opened `ms` ago, for the tests and the snapshot harness.
    #[cfg(test)]
    pub fn opened_ago(seed: u32, skin: BlockId, slip: f32, ms: u32) -> ScrapeScreen {
        let mut screen = ScrapeScreen::open(seed, skin, slip);
        screen.opened = Instant::now() - std::time::Duration::from_millis(u64::from(ms));
        screen
    }

    pub fn panel(&self) -> Panel {
        Panel::for_piece(self.worker.piece.width, self.worker.piece.height)
    }

    pub fn extent(&self) -> (f32, f32) {
        extent_for(self.worker.piece.width, self.worker.piece.height)
    }

    /// The piece as it is now -- the worker's, which is the server's rules.
    pub fn piece(&self) -> &primitive_shared::handwork::Piece {
        &self.worker.piece
    }

    pub fn skin(&self) -> BlockId {
        self.skin
    }

    pub fn strokes(&self) -> &[Stroke] {
        &self.strokes
    }

    fn at_ms(&self) -> u32 {
        self.opened.elapsed().as_millis().min(u128::from(u32::MAX)) as u32
    }

    fn stiff(&self) -> bool {
        self.at_ms() >= scraping::WORK_MS
    }

    /// Still being worked: the bar is moving and the cells may change.
    pub fn is_live(&self) -> bool {
        !self.sent
    }

    pub fn ended(&self) -> Option<Ending> {
        self.ending
    }

    /// Everything that changes because something happened, for the frame's
    /// "has the interface changed" key. The bar is [`Self::is_live`]'s.
    pub fn ui_key(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        self.cursor.map(|(x, y)| (x.to_bits(), y.to_bits())).hash(h);
        for cell in &self.worker.piece.cells {
            (cell.left, cell.cut).hash(h);
        }
        (self.current.len(), self.strokes.len(), self.sent, self.knocked, self.pressed).hash(h);
        self.ending.map(|ending| format!("{ending:?}")).hash(h);
    }

    /// Passes and tears since last asked, for the frame's sound.
    pub fn take_sounds(&mut self) -> (u32, u32) {
        (std::mem::take(&mut self.rasps), std::mem::take(&mut self.tears))
    }

    // ---- the knife ----

    /// The knife enters cell `index` now. Refused touches are dropped -- see
    /// the module note -- and a stroke the worker says jumped is lifted and
    /// begun again where the knife is, which is what a hand that skipped a
    /// cell does next.
    fn touch_cell(&mut self, index: u8, planned: u32) {
        if self.sent || self.stiff() || !self.worker.piece.holds(index) {
            return;
        }
        if self.current.last().is_some_and(|last| last.cell == index) {
            return;
        }
        // Interpolation already puts each crossing on the frame's clock.
        // Let the worker drop a rushed touch: borrowing milliseconds for
        // it made a burst look valid until the server rejected the whole hide.
        let answer = match self.worker.touch(index, planned) {
            Err(primitive_shared::handwork::Refusal::Jumped) => {
                self.lift();
                self.worker.touch(index, planned)
            }
            other => other,
        };
        if let Ok(pass) = answer {
            self.current.push(Touch { cell: index, at: planned });
            match pass {
                Pass::Took | Pass::Thinned => self.rasps += 1,
                Pass::Broke => self.tears += 1,
                Pass::Skipped | Pass::Missed => {}
            }
        }
    }

    /// The knife drawn to the cell under `at`, across every cell between.
    fn drag_to(&mut self, at: (f32, f32)) {
        let panel = self.panel();
        let Some(to) = panel.cell_at(at) else {
            // Off the hide: the knife has come off the edge of it.
            self.lift();
            return;
        };
        let piece_width = self.worker.piece.width;
        let index = |(x, y): (u8, u8)| y * piece_width + x;
        let now = self.at_ms();
        match self.worker.on_cell() {
            Some(from) => {
                let from = self.worker.piece.xy(from);
                let path = cells_between(from, to);
                // **The frame's time shared out over the cells it crossed**:
                // a finger that went three cells in one frame went each of
                // them in a third of it, and that is the speed the knife is
                // judged at (`scraping::SKIP_MS`). Stamping every cell with
                // the frame's time would give the first all of it and the
                // rest none.
                let since = self.worker.last_at().unwrap_or(now);
                let span = now.saturating_sub(since);
                let steps = path.len() as u32;
                for (k, cell) in path.into_iter().enumerate() {
                    let planned = since + span * (k as u32 + 1) / steps.max(1);
                    let i = index(cell);
                    if self.worker.piece.holds(i) {
                        self.touch_cell(i, planned);
                    } else {
                        // Across a gap in the hide -- between two legs -- the
                        // knife is in the air.
                        self.lift();
                    }
                }
            }
            None => self.touch_cell(index(to), now),
        }
    }

    /// The knife comes off the hide.
    fn lift(&mut self) {
        if !self.current.is_empty() {
            self.strokes.push(Stroke { touches: std::mem::take(&mut self.current) });
        }
        self.worker.lift();
    }

    /// The work is handed in.
    fn finish(&mut self) -> Option<Intent> {
        if self.sent {
            return None;
        }
        self.lift();
        self.pressed = false;
        self.sent = true;
        Some(Intent::Done(self.strokes.clone()))
    }

    // ---- the pointer ----

    pub fn set_cursor(&mut self, cursor: Option<(f32, f32)>) {
        self.cursor = cursor;
        if self.pressed {
            match cursor {
                Some(at) => self.drag_to(at),
                None => self.lift(),
            }
        }
    }

    /// The button pressed, or a finger down: a button, or the knife laid on.
    pub fn press(&mut self) -> Option<Intent> {
        let at = self.cursor?;
        let panel = self.panel();
        if self.ending.is_some() {
            // Only DONE is there once it is judged, and it shuts the screen.
            return panel.done.contains(at.0, at.1).then_some(Intent::Close);
        }
        if self.sent {
            return None;
        }
        // **CANCEL hands in what was done**, as DONE does: the work done
        // stands (`scraping`, "rejected: resumable work"). Before the first
        // stroke there is nothing to hand in and the skin stays as it was.
        if panel.cancel.contains(at.0, at.1) || panel.done.contains(at.0, at.1) {
            return self.finish();
        }
        self.pressed = true;
        self.drag_to(at);
        None
    }

    /// The button let go, or the finger lifted.
    pub fn release(&mut self) {
        self.pressed = false;
        self.lift();
    }

    /// A finger on the glass, taken whole: down is the knife laid on, moving
    /// is the stroke, up is the knife lifted.
    pub fn touch(&mut self, id: crate::platform::TouchId, phase: crate::platform::TouchPhase, at: (f32, f32)) -> Option<Intent> {
        use crate::platform::TouchPhase;
        match phase {
            TouchPhase::Started => {
                if self.finger.is_some() {
                    return None;
                }
                self.finger = Some(id);
                self.set_cursor(Some(at));
                self.press()
            }
            TouchPhase::Moved if self.finger == Some(id) => {
                self.set_cursor(Some(at));
                None
            }
            TouchPhase::Ended | TouchPhase::Cancelled if self.finger == Some(id) => {
                // A lift can be the first event at the final cell. A system
                // cancellation, on the other hand, isn't a knife movement.
                if phase == TouchPhase::Ended {
                    self.set_cursor(Some(at));
                }
                self.finger = None;
                self.release();
                self.cursor = None;
                None
            }
            _ => None,
        }
    }

    /// Once a frame: the skin stiffens on its own clock, and a run whose skin
    /// has set is handed in without the player doing anything.
    pub fn poll(&mut self) -> Option<Intent> {
        if !self.sent && self.stiff() {
            return self.finish();
        }
        None
    }

    /// The server says a blow knocked the knife off: hand in what was done.
    pub fn knocked_off(&mut self) -> Option<Intent> {
        self.knocked = true;
        self.finish()
    }

    /// The server's answer.
    pub fn judged(&mut self, ending: Ending) {
        self.sent = true;
        self.pressed = false;
        self.ending = Some(ending);
    }

    /// The screen is being shut with the work still open: what to hand in.
    pub fn abandon(&mut self) -> Option<Vec<Stroke>> {
        match self.finish() {
            Some(Intent::Done(strokes)) => Some(strokes),
            _ => None,
        }
    }

    // ---- the picture ----

    /// The line under the hide: how the work is going, in words.
    pub fn status(&self, language: Language) -> (String, [f32; 4]) {
        if let Some(ending) = self.ending {
            return match ending {
                Ending::Untouched => (language.text(Msg::ScrapeUntouched).to_string(), widgets::ink::faded()),
                Ending::Scraped { quality, leather } => {
                    let band = quality.band().map_or(Msg::QualityPlain, |band| match band {
                        primitive_shared::quality::Band::Poor => Msg::QualityPoor,
                        primitive_shared::quality::Band::Plain => Msg::QualityPlain,
                        primitive_shared::quality::Band::Good => Msg::QualityGood,
                        primitive_shared::quality::Band::Fine => Msg::QualityFine,
                    });
                    let cures = language.text(Msg::ScrapeCuresInto).replace("{0}", &leather.to_string());
                    let ink = if leather > 1 { widgets::ink::good() } else { widgets::ink::text() };
                    (format!("{} - {cures}", language.text(band)), ink)
                }
                Ending::Ruined { .. } => (language.text(Msg::ScrapeRuined).to_string(), widgets::ink::danger()),
            };
        }
        if self.sent {
            let said = if self.knocked { Msg::ScrapeKnocked } else { Msg::ScrapeJudging };
            return (language.text(said).to_string(), widgets::ink::faded());
        }
        let tally = self.worker.piece.tally();
        let stage = scraping::stage(&tally);
        if stage == Stage::Fresh && tally.broken == 0 {
            let hint = crate::ui::lang::by_input(Msg::ScrapeHowTo, Msg::ScrapeHowToTouch);
            return (language.text(hint).to_string(), widgets::ink::faded());
        }
        let stage_words = language.text(match stage {
            Stage::Fresh | Stage::Rough => Msg::ScrapeRough,
            Stage::Half => Msg::ScrapeHalf,
            Stage::Mostly => Msg::ScrapeMostly,
            Stage::Clean => Msg::ScrapeClean,
        });
        let (tear_words, ink) = match scraping::tears(&tally) {
            Tears::Whole => (None, widgets::ink::text()),
            Tears::One => (Some(Msg::ScrapeOneHole), widgets::ink::text()),
            Tears::Several => (Some(Msg::ScrapeTorn), widgets::ink::accent()),
            Tears::NearScrap => (Some(Msg::ScrapeNearScrap), widgets::ink::danger()),
            Tears::Scrap => (Some(Msg::ScrapeScrap), widgets::ink::danger()),
        };
        match tear_words {
            Some(tears) => (format!("{stage_words}, {}", language.text(tears)), ink),
            None => (stage_words.to_string(), ink),
        }
    }

    /// Everything on the screen, appended to the overlay.
    pub fn build_into(&self, font: FontAtlas, language: Language, out: &mut Vec<HotbarVertex>) {
        crate::ui::style::set_scope("station");
        let panel = self.panel();
        let mut p = Painter::onto_themed(font, std::mem::take(out), crate::ui::style::theme(crate::ui::style::Surface::World));
        p.scrim(widgets::SCRIM);
        p.deep_panel(panel.frame);
        let (scale, ink) = crate::ui::style::text_of("title", title_scale(), widgets::ink::accent());
        p.text(language.text(Msg::ScrapeTitle), panel.frame.x0 + PAD, panel.title_top, scale, ink);
        // How supple the skin still is, in a word, at the right of the
        // heading where the eye goes after the title.
        let supple = language.text(match scraping::suppleness(if self.sent { 0 } else { self.at_ms() }) {
            Suppleness::Supple => Msg::ScrapeSupple,
            Suppleness::Drying => Msg::ScrapeDrying,
            Suppleness::Stiffening => Msg::ScrapeStiffening,
            Suppleness::Stiff => Msg::ScrapeStiff,
        });
        if self.ending.is_none() {
            let width = widgets::measure(supple, note_scale());
            p.text(supple, panel.frame.x1 - PAD - width, panel.title_top, note_scale(), widgets::ink::faded());
        }
        self.draw_hide(&mut p, &panel);
        let (status, ink) = self.status(language);
        p.text_centred(&status, panel.frame.centre_x(), panel.note_top, note_scale(), ink);
        // The bar: the share of the skin's working time left. A bar and no
        // number -- see `scraping::suppleness`.
        if self.ending.is_none() {
            p.well(panel.bar, widgets::WELL);
            let left = 1.0 - (self.at_ms() as f32 / scraping::WORK_MS as f32).clamp(0.0, 1.0);
            if !self.sent && left > 0.0 {
                let bar = Rect::new(panel.bar.x0, panel.bar.y0, panel.bar.x0 + panel.bar.width() * left, panel.bar.y1);
                p.quad(bar, if left > 0.15 { widgets::ink::faded() } else { widgets::ink::danger() });
            }
        }
        let hovered = |rect: Rect| self.cursor.is_some_and(|at| rect.contains(at.0, at.1));
        if self.ending.is_none() {
            p.button(panel.cancel, language.text(Msg::Cancel), hovered(panel.cancel), !self.sent);
        }
        p.button(panel.done, language.text(Msg::Done), hovered(panel.done), !self.sent || self.ending.is_some());
        *out = p.into_vertices();
    }

    fn draw_hide(&self, p: &mut Painter, panel: &Panel) {
        let piece = &self.worker.piece;
        let on_now: Vec<u8> = self.current.iter().map(|touch| touch.cell).collect();
        let hovered = self.cursor.and_then(|at| panel.cell_at(at));
        for y in 0..piece.height {
            for x in 0..piece.width {
                let Some(index) = piece.index(x, y) else { continue };
                let Some(cell) = piece.cell(index).copied().filter(|cell| cell.present) else { continue };
                let rect = panel.cell(x, y);
                p.quad(rect, cell_colour(&cell));
                if !cell.is_broken() {
                    // **A thin-skinned cell is drawn with a pale rim**: the
                    // belly, a scar -- the cells with no give, where the
                    // next pass past clean is a hole. Seen before the stroke,
                    // so it is steered round rather than discovered.
                    if cell.give == 0 {
                        p.border(rect, CELL * 0.06, THIN_RIM);
                    }
                    // **What is left, counted in pips** along the foot of
                    // the cell: the fur's shade says it too, but a shade is
                    // read relative to its neighbours and a count is read
                    // on its own.
                    let pip = CELL * 0.11;
                    for k in 0..cell.left {
                        let x0 = rect.x0 + CELL * 0.12 + k as f32 * pip * 1.5;
                        p.quad(Rect::new(x0, rect.y0 + CELL * 0.1, x0 + pip, rect.y0 + CELL * 0.1 + pip), PIP);
                    }
                } else {
                    p.border(rect, CELL * 0.05, widgets::ink::danger());
                }
                if on_now.contains(&index) {
                    p.border(rect, CELL * 0.07, widgets::ink::accent());
                } else if hovered == Some((x, y)) && !self.sent {
                    p.border(rect, CELL * 0.04, widgets::ink::faded());
                }
            }
        }
    }
}

/// The fur, darker the more there is of it: one, two, three and four passes'
/// worth. Material colours, not the interface's: the hide is a picture.
const FUR: [[f32; 4]; 4] = [
    [0.40, 0.29, 0.19, 1.0],
    [0.31, 0.21, 0.13, 1.0],
    [0.23, 0.15, 0.09, 1.0],
    [0.16, 0.10, 0.06, 1.0],
];
/// The skin scraped clean: the pale side of a fleshed hide.
const CLEAN: [f32; 4] = [0.80, 0.70, 0.55, 1.0];
/// Scraped past clean: thin enough to see the light through, pinker.
const THIN: [f32; 4] = [0.86, 0.58, 0.50, 1.0];
/// A hole: the frame's dark through it.
const HOLE: [f32; 4] = [0.03, 0.025, 0.02, 1.0];
const THIN_RIM: [f32; 4] = [0.92, 0.84, 0.72, 0.75];
const PIP: [f32; 4] = [0.93, 0.88, 0.78, 0.9];

fn cell_colour(cell: &primitive_shared::handwork::Cell) -> [f32; 4] {
    if cell.is_broken() {
        HOLE
    } else if cell.is_thin() {
        THIN
    } else if cell.left == 0 {
        CLEAN
    } else {
        FUR[usize::from(cell.left.min(4)) - 1]
    }
}

#[cfg(test)]
#[path = "scrape_screen_tests.rs"]
mod tests;
