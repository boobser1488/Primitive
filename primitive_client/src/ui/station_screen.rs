//! The anvil's, the potter's wheel's, the sawhorse's and the honing stone's
//! screen: pick a job, then keep time.
//!
//! **One module for both games**, and it is not laziness. What is on the
//! screen is the same object in both: a list of jobs, a bar with a marker
//! sweeping it, and a sweet spot to land on. The two differ in what the bar
//! *means* -- where the hammer falls, how wide the wall is drawn -- and in
//! what comes out, and both of those are already `minigame`'s to say. Two
//! modules would have been the same layout code twice, and the second copy is
//! where the hit-test stops being the inverse of the drawing.
//!
//! **Nothing here decides anything.** The presses are collected and sent; the
//! verdict comes back from the server (`protocol::ServerMessage::StationResult`)
//! and is shown. The client draws the marker from the server's own seed with
//! the server's own functions, so what a player sees is what they are judged
//! on -- but it is judged there, not here.
//!
//! ## The layout, and why it is written once
//!
//! Every rectangle on this screen comes out of [`Panel`], and both the drawing
//! and the hit-testing read the same one. That is the house rule for a screen
//! (`ui::widgets`), and this is the screen where breaking it would be least
//! visible: the strike button is pressed in a hurry, at speed, and a button
//! that answers a few hundredths of a unit away from where it is drawn reads
//! as "the game dropped my blow" rather than as a layout bug.

use std::time::Instant;

use primitive_shared::minigame::{self, Game, Job, Verdict};
use primitive_shared::types::BlockId;

use crate::engine::texture::{FaceLayers, FontAtlas};
use crate::ui::hotbar::HotbarVertex;
use crate::ui::lang::{Language, Msg};
use crate::ui::widgets::{self, Painter, Rect};

/// How big this station's screen is in its own space, for `Layout::fit`.
///
/// **Half-extents**, which is the convention `Layout::fit` and every other
/// screen here use: a panel drawn about the middle runs out of glass at half
/// the window, so what it is measured against is half the room. Written as
/// the full size once, it made the screen refuse to grow past a scale of one
/// on any window -- the cap came out twice as tight as it should be, which
/// looks like an interface-size setting that does nothing.
pub fn extent_for(game: Game) -> (f32, f32) {
    (PANEL_HALF_WIDTH, Panel::for_game(game).frame.height() / 2.0)
}

const PANEL_HALF_WIDTH: f32 = 0.62;
/// The tallest this panel may be: the height it used to be at every
/// station, whatever was on it.
///
/// A ceiling now rather than the height itself -- see [`Panel::for_game`]
/// for the hole that made -- and kept as a ceiling so a station that grows
/// a long list one day is clipped by the same number it always was rather
/// than quietly running off the glass.
const PANEL_HALF_HEIGHT: f32 = 0.52;
/// Air inside the panel's edge.
const PAD: f32 = 0.05;
/// One job row, and the gap under it.
const ROW_HEIGHT: f32 = 0.12;
const ROW_GAP: f32 = 0.025;
/// How tall the striking bar is.
const BAR_HEIGHT: f32 = 0.16;
/// How far under the bar the pips that count the blows hang, and how tall
/// one is. Named because [`Panel::for_game`] has to know how much room the
/// bar and its pips come to together before it can decide how tall the
/// panel is; they used to be two bare numbers inside [`Panel::pip`].
const PIP_DROP: f32 = 0.030;
const PIP_HEIGHT: f32 = 0.022;
/// Air between the heading and whatever the screen is showing.
const ROWS_UNDER_TITLE: f32 = 0.06;
/// ...and between that and the line at the foot of the panel.
const BAND_BREATH: f32 = 0.03;
/// How wide the button that shuts the screen is. Not a whole row: it sits in
/// the corner under the last of the words, where a back button goes.
const CLOSE_WIDTH: f32 = 0.34;
/// Text sizes: the heading, and the line under the bar. A job row letters
/// itself to the button it is in (`Painter::button`).
///
/// **Aliases for two of the five, not sizes of their own.** They were
/// 1.0 and 0.78 -- an anvil's title a third smaller than a rung's and
/// its note a hair bigger than a tooltip's, for no reason either number
/// could give. See `widgets::size`.
fn title_scale() -> f32 {
    widgets::size::title()
}
fn note_scale() -> f32 {
    widgets::size::note()
}

/// What the frame loop should do about a gesture on this screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    /// Ask the server to start this job. It takes the materials.
    Begin(Job),
    /// The run is complete: here is every press, in milliseconds from the
    /// moment the server said to begin.
    Run(Vec<u32>),
    /// Shut the screen.
    Close,
    /// A piece of handwork handed in: every stroke (`ui::scrape_screen`).
    Work(Vec<primitive_shared::handwork::Stroke>),
}

/// A run in progress on this client.
struct Run {
    job: Job,
    seed: u32,
    /// When `StationBegun` arrived. The client's own clock: what it sends is
    /// offsets from this, and the server checks them against *its* clock.
    began: Instant,
    /// One entry per blow *struck* -- shorter than the run when blows were
    /// missed. See `press`.
    presses: Vec<u32>,
    /// Set once the whole run has been handed in, so a second press in the
    /// last few milliseconds does not send it twice.
    sent: bool,
}

/// The screen, open or not.
pub struct StationScreen {
    /// `None` when shut. The server decides when it opens, exactly as it does
    /// for a chest: the click sends a question and the screen appears with
    /// the answer.
    open: Option<Open>,
    /// A question is outstanding. Anything the server answers while this is
    /// set is wanted -- see `ChestScreen::asked_to_open`, whose problem this
    /// is too: a screen shut a frame before the answer arrived would open
    /// again for a station the player has walked away from.
    asked: bool,
    cursor: Option<(f32, f32)>,
    /// **The hide on its frame, when a knife opened one** (`scrape_screen`).
    ///
    /// Held here rather than as a screen of its own because everything the
    /// frame loop does for a station -- the cursor released and grabbed, the
    /// world frozen behind it, the keys and clicks it takes, the overlay it
    /// draws on -- is what the hide wants too, and threading a second screen
    /// through the forty-argument frame functions would be forty places for
    /// the two to drift apart. The anvil's own state is untouched by it: the
    /// two are never open at once (`open_work` refuses a player at a station).
    work: Option<crate::ui::scrape_screen::ScrapeScreen>,
    /// A knife at a frame has asked; whatever the server answers is wanted.
    asked_work: bool,
}

struct Open {
    game: Game,
    /// The width of the sweet spot, decided by the server from the hammer in
    /// the hand. Drawn at exactly this width, because it is the width the run
    /// will be judged by.
    tolerance: f32,
    run: Option<Run>,
    /// The job the client has asked to begin and not yet been answered about.
    ///
    /// **Kept here rather than sent back down**: `StationBegun` carries the
    /// seed and nothing else, because the job is not the server's to remind
    /// the client of -- the client is the one that asked. A second "begin"
    /// while one is outstanding overwrites this, and the server refuses it
    /// anyway (`station_begin`, one run at a time).
    pending: Option<Job>,
    /// The last verdict, kept on the screen until another job is started.
    result: Option<(Verdict, Option<(BlockId, u32)>)>,
}

impl Default for StationScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl StationScreen {
    pub fn new() -> Self {
        StationScreen { open: None, asked: false, cursor: None, work: None, asked_work: false }
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some() || self.work.is_some()
    }

    /// The hide is up (`scrape_screen`).
    pub fn is_working(&self) -> bool {
        self.work.is_some()
    }

    /// The hide being worked, for the tests and the frame's sound.
    pub fn work(&self) -> Option<&crate::ui::scrape_screen::ScrapeScreen> {
        self.work.as_ref()
    }

    pub fn work_mut(&mut self) -> Option<&mut crate::ui::scrape_screen::ScrapeScreen> {
        self.work.as_mut()
    }

    /// A knife at a frame has asked the server.
    pub fn asked_to_work(&mut self) {
        self.asked_work = true;
    }

    /// The server opened the work: the hide, from its seed.
    pub fn show_work(&mut self, seed: u32, skin: BlockId, slip: f32) {
        if !self.asked_work {
            return;
        }
        self.asked_work = false;
        self.open = None;
        self.work = Some(crate::ui::scrape_screen::ScrapeScreen::open(seed, skin, slip));
    }

    /// A blow knocked the knife off: what to hand in.
    pub fn work_knocked_off(&mut self) -> Option<Intent> {
        match self.work.as_mut()?.knocked_off()? {
            crate::ui::scrape_screen::Intent::Done(strokes) => Some(Intent::Work(strokes)),
            crate::ui::scrape_screen::Intent::Close => None,
        }
    }

    /// The server judged the work.
    pub fn work_judged(&mut self, ending: primitive_shared::scraping::Ending) {
        if let Some(work) = self.work.as_mut() {
            work.judged(ending);
        }
    }

    /// The screen is being shut: the strokes of a hide still open, which have
    /// to be handed in -- a sitting nobody reports leaves the skin unjudged
    /// (the server's `handwork`), and a player shutting the screen with
    /// Escape meant to stop, not to undo.
    pub fn abandon_work(&mut self) -> Option<Vec<primitive_shared::handwork::Stroke>> {
        self.work.as_mut()?.abandon()
    }

    /// The left button let go, or the finger lifted: the knife comes off.
    pub fn release(&mut self) {
        if let Some(work) = self.work.as_mut() {
            work.release();
        }
    }

    /// A finger on the glass while the hide is up, taken whole before
    /// `Pointer` can make it a scroll. `at` is in this screen's own space.
    /// `None` when nothing is to be sent; the screen may still have changed.
    pub fn work_touch(
        &mut self,
        id: crate::platform::TouchId,
        phase: crate::platform::TouchPhase,
        at: (f32, f32),
    ) -> Option<Intent> {
        let work = self.work.as_mut()?;
        self.cursor = Some(at);
        match work.touch(id, phase, at)? {
            crate::ui::scrape_screen::Intent::Done(strokes) => Some(Intent::Work(strokes)),
            crate::ui::scrape_screen::Intent::Close => Some(Intent::Close),
        }
    }

    /// A question has gone to the server.
    pub fn asked_to_open(&mut self) {
        self.asked = true;
    }

    /// The server said yes.
    pub fn show(&mut self, game: Game, tolerance: f32) {
        if !self.asked {
            return;
        }
        self.asked = false;
        self.open = Some(Open { game, tolerance, run: None, pending: None, result: None });
    }

    /// The server took the materials and started the clock.
    pub fn begun(&mut self, seed: u32) {
        if let Some(open) = self.open.as_mut() {
            let Some(job) = open.pending.take() else {
                return;
            };
            open.result = None;
            open.run = Some(Run { job, seed, began: Instant::now(), presses: Vec::new(), sent: false });
        }
    }

    /// The server has judged the run.
    pub fn finished(&mut self, verdict: Verdict, made: Option<(BlockId, u32)>) {
        if let Some(open) = self.open.as_mut() {
            open.run = None;
            open.result = Some((verdict, made));
        }
    }

    /// The server refused the run, or it went wrong: clear the bar, keep the
    /// screen. The words are the ordinary error notice, which is where every
    /// other refusal in the game already lands.
    pub fn run_refused(&mut self) {
        if let Some(open) = self.open.as_mut() {
            open.run = None;
        }
        // ...and a knife's question refused (no skin, the frame in use): the
        // hide never opens. A hide already open is not touched -- the work
        // ends on its own answer, `WorkEnded`.
        self.asked_work = false;
    }

    pub fn close(&mut self) {
        self.open = None;
        self.asked = false;
        self.cursor = None;
        self.work = None;
        self.asked_work = false;
    }

    /// Everything on this screen that changes because something happened --
    /// for the frame loop's "has the interface changed" key. Not the marker,
    /// which moves with nothing happening: that is [`Self::is_running`].
    pub fn ui_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.cursor.map(|(x, y)| (x.to_bits(), y.to_bits())).hash(&mut h);
        if let Some(open) = self.open.as_ref() {
            (open.game as u8).hash(&mut h);
            open.tolerance.to_bits().hash(&mut h);
            open.pending.map(|job| job as u8).hash(&mut h);
            open.result.map(|(verdict, made)| (verdict as u8, made)).hash(&mut h);
            open.run.as_ref().map(|run| (run.job as u8, run.seed, run.presses.len(), run.sent)).hash(&mut h);
        } else if let Some(work) = self.work.as_ref() {
            work.ui_key(&mut h);
        } else {
            u8::MAX.hash(&mut h);
        }
        h.finish()
    }

    /// A run is up and its marker is moving: the screen is different every
    /// frame, with nothing happening to say so.
    pub fn is_running(&self) -> bool {
        self.open.as_ref().is_some_and(|open| open.run.as_ref().is_some_and(|run| !run.sent))
            || self.work.as_ref().is_some_and(|work| work.is_live())
    }

    pub fn set_cursor(&mut self, cursor: Option<(f32, f32)>) {
        self.cursor = cursor;
        if let Some(work) = self.work.as_mut() {
            work.set_cursor(cursor);
        }
    }

    pub fn grow_by(&self, layout: widgets::Layout) -> f32 {
        // The shut screen's game is nobody's, and nothing is drawn: the
        // anvil's shape stands in so the number is never a division by an
        // extent of zero.
        //
        // Grown by the one number the pack and the chest are, so a job
        // row's writing is the pack's writing -- see
        // `widgets::screen_growth`. It used to ask about its own small
        // shape and came out as big as the pack while being a third of it.
        let extent = match self.work.as_ref() {
            Some(work) => work.extent(),
            None => extent_for(self.open.as_ref().map_or(Game::Anvil, |open| open.game)),
        };
        layout.no_more_than(widgets::screen_growth(layout), extent)
    }

    /// Which job is under the cursor, if any. Exposed for the tests, which
    /// assert that a row answers where it is drawn.
    pub fn hovered(&self) -> Option<Job> {
        let open = self.open.as_ref()?;
        let at = self.cursor?;
        let panel = Panel::for_game(open.game);
        jobs_of(open.game)
            .iter()
            .enumerate()
            .find(|&(index, _)| panel.row(index).contains(at.0, at.1))
            .map(|(_, &job)| job)
    }

    /// Which game a blow would land on, if a run is up at all.
    ///
    /// **Asked before the press, not after.** The caller wants a sound
    /// for the hammer or the wheel, and `press` and `click` answer with
    /// an [`Intent`] that is `None` for every blow but the last -- so
    /// "did that click strike something" cannot be read off the return.
    /// A job picked from the list is not a blow and answers `None` here,
    /// which is what keeps clicking a menu row from ringing an anvil.
    pub fn striking(&self) -> Option<Game> {
        if self.work.is_some() {
            return None;
        }
        let open = self.open.as_ref()?;
        open.run.as_ref().filter(|run| !run.sent).map(|_| open.game)
    }

    /// A left click. Picks a job, or lands a blow if a run is up.
    pub fn click(&mut self) -> Option<Intent> {
        if let Some(work) = self.work.as_mut() {
            return match work.press()? {
                crate::ui::scrape_screen::Intent::Done(strokes) => Some(Intent::Work(strokes)),
                crate::ui::scrape_screen::Intent::Close => Some(Intent::Close),
            };
        }
        let at = self.cursor?;
        let open = self.open.as_ref()?;
        let panel = Panel::for_game(open.game);
        if panel.close.contains(at.0, at.1) {
            return Some(Intent::Close);
        }
        // **While a run is up, the whole panel is the hammer.** A player
        // watching a marker should not also be aiming a mouse: anywhere on the
        // screen is a blow, and the button is drawn only to say so. The
        // rejected version had a small strike button, and missing it cost a
        // blow -- which is a game about clicking a button rather than about
        // timing.
        if open.run.is_some() {
            return self.press();
        }
        let job = self.hovered()?;
        if let Some(open) = self.open.as_mut() {
            open.pending = Some(job);
        }
        Some(Intent::Begin(job))
    }

    /// A blow: the strike key, a tap, or a click while a run is up.
    pub fn press(&mut self) -> Option<Intent> {
        let open = self.open.as_mut()?;
        let run = open.run.as_mut()?;
        if run.sent {
            return None;
        }
        let game = open.game;
        let at = elapsed_ms(run.began);
        // **One press a sweep, and a sweep with nothing in it is a miss.**
        // Nothing is filled in for a blow the player did not strike: the run
        // that goes up is short, and the server scores the empty sweeps as
        // nothing (`minigame::judge`). A filler timestamp would have to land
        // somewhere on the bar, and at the wrong end of a wide sweet spot a
        // "miss" scored better than half a hit.
        let window = (at / game.step_ms()) as usize;
        // A second blow inside the same sweep, one before the marker has
        // moved, or one a hair after the last across a sweep's edge, is let
        // pass rather than counted: each is a rule the server throws the
        // whole run out for, and a player leaning on the key must not lose
        // their bar to it. See `minigame::press_counts`.
        if !minigame::press_counts(game, run.presses.last().copied(), at) {
            return None;
        }
        run.presses.push(at);
        if window + 1 == game.presses() {
            // The last sweep has had its blow; there is nothing left to
            // watch, so the run goes up now rather than after the marker has
            // finished a lap nobody is playing.
            run.sent = true;
            return Some(Intent::Run(run.presses.clone()));
        }
        None
    }

    /// Once a frame. Ends a run the player stopped pressing in: the windows
    /// have all gone by, so whatever was struck is what there is.
    pub fn poll(&mut self) -> Option<Intent> {
        if let Some(work) = self.work.as_mut() {
            return match work.poll()? {
                crate::ui::scrape_screen::Intent::Done(strokes) => Some(Intent::Work(strokes)),
                crate::ui::scrape_screen::Intent::Close => None,
            };
        }
        let open = self.open.as_mut()?;
        let game = open.game;
        let run = open.run.as_mut()?;
        if run.sent || elapsed_ms(run.began) < game.run_ms() {
            return None;
        }
        run.sent = true;
        Some(Intent::Run(run.presses.clone()))
    }

    /// A screen already `at_ms` into a run, with no server to open it.
    ///
    /// Test-only, and it exists because the honest path is three messages
    /// long: a click, an answer, a begin and a seed. The snapshot harness
    /// (`ui::snapshot`) has none of them, and neither do the tests that are
    /// about what a running bar *looks* like.
    #[cfg(test)]
    pub fn mid_run(game: Game, tolerance: f32, job: Job, seed: u32, at_ms: u32) -> StationScreen {
        let mut screen = StationScreen::new();
        screen.asked_to_open();
        screen.show(game, tolerance);
        if let Some(open) = screen.open.as_mut() {
            open.pending = Some(job);
        }
        screen.begun(seed);
        if let Some(run) = screen.open.as_mut().and_then(|open| open.run.as_mut()) {
            run.began = Instant::now() - std::time::Duration::from_millis(u64::from(at_ms));
        }
        screen
    }

    /// Everything on the screen, appended to the overlay.
    pub fn build_into(&self, font: FontAtlas, layers: &FaceLayers, language: Language, out: &mut Vec<HotbarVertex>) {
        if let Some(work) = self.work.as_ref() {
            work.build_into(font, language, out);
            return;
        }
        crate::ui::style::set_scope("station");
        let Some(open) = self.open.as_ref() else {
            return;
        };
        let panel = Panel::for_game(open.game);
        let mut p = Painter::onto_themed(font, std::mem::take(out), crate::ui::style::theme(crate::ui::style::Surface::World));
        p.scrim(widgets::SCRIM);
        // **The deep panel and an amber heading from the left edge**, which
        // is what the pack, the chest, the hearth and the death notice are.
        // This screen was a flat slab with its heading centred in the ink,
        // written beside the others rather than out of them, and walking
        // from a chest to an anvil changed the skin of the interface.
        p.deep_panel(panel.frame);
        // **The heading names the job once a run is up.** A player four
        // seconds into a run is watching a marker and has stopped reading;
        // what they may still need is which of the two things on the list
        // they actually started, because the screen they picked it on is
        // gone.
        let title = match open.run.as_ref() {
            Some(run) => job_label(run.job, language),
            None => std::borrow::Cow::Borrowed(language.text(match open.game {
                Game::Anvil => Msg::AnvilTitle,
                Game::Wheel => Msg::WheelTitle,
                Game::Saw => Msg::SawhorseTitle,
                Game::Whet => Msg::HoningTitle,
            })),
        };
        let (scale, ink) = crate::ui::style::text_of("title", title_scale(), widgets::ink::accent());
        p.text(&title, panel.frame.x0 + PAD, panel.title_top, scale, ink);
        p.button(panel.close, language.text(Msg::Cancel), self.cursor.is_some_and(|at| panel.close.contains(at.0, at.1)), true);

        match open.run.as_ref() {
            Some(run) => self.draw_run(&mut p, &panel, open, run, language),
            None => self.draw_jobs(&mut p, &panel, open, layers, language),
        }
        *out = p.into_vertices();
    }

    fn draw_jobs(&self, p: &mut Painter, panel: &Panel, open: &Open, layers: &FaceLayers, language: Language) {
        for (index, &job) in jobs_of(open.game).iter().enumerate() {
            let row = panel.row(index);
            let hovered = self.cursor.is_some_and(|at| row.contains(at.0, at.1));
            // **The words in the part of the button right of the picture**,
            // not centred on the whole of it: in the sawhorse's half-width
            // rows a centred "Storage box" ran into the chest drawn at its
            // left end. The slab is still the whole row, so the click is.
            let label = job_label(job, language);
            p.button(row, "", hovered, true);
            let words = panel.words(index);
            // **Against the picture, not floating in the middle of the
            // row.** Centring put a two-word name half a panel away
            // from the thing it names, with a lake of slab between
            // them, and a column of names each starting at a different
            // x is a column nobody can scan: the eye has to find every
            // one of them separately. Every other list in the game --
            // the recipe book, the health page, a chest's rows -- reads
            // down a left edge, and this is the same list. The hit area
            // is the whole slab and did not move.
            let scale = widgets::button_label_scale(words, &label, 1.0);
            p.label_left(words, &label, 0.0, scale, widgets::ink::text());
            // **The picture of what comes off it, beside the words.** Three
            // rows at the wheel say "unfired" three times, and a player
            // scanning for the jug reads a shape faster than a word -- the
            // reason every slot in the pack is a picture. Drawn *inside* the
            // button and not beside it, so the button is still the whole of
            // what answers a click (`Panel::icon`,
            // `a_job_is_clicked_on_its_picture_as_on_its_words`).
            if let Some(made) = job_product(job) {
                crate::ui::inventory_screen::textured(
                    p,
                    panel.icon(index),
                    crate::ui::inventory_screen::icon_layer(layers, made),
                    crate::ui::hotbar::icon_tint(made, [1.0, 1.0, 1.0, 1.0]),
                );
            }
        }
        // What the last run came to, and what came off it -- "well struck,
        // 18 nails", because a verdict with no count under it makes a player
        // open their pack to find out whether it worked.
        let note = match open.result {
            Some((verdict, made)) => {
                let said = language.text(match verdict {
                    Verdict::Fine => Msg::RunFine,
                    Verdict::Fair => Msg::RunFair,
                    Verdict::Ruined => Msg::RunRuined,
                });
                match made {
                    Some((block, count)) => {
                        format!("{said} - {}", crate::ui::names::stack_line(block, count, language))
                    }
                    None => said.to_string(),
                }
            }
            None => language.text(Msg::StationPickJob).to_string(),
        };
        let colour = match open.result {
            Some((Verdict::Fine, _)) => widgets::ink::good(),
            Some((Verdict::Ruined, _)) => widgets::ink::danger(),
            _ => widgets::ink::faded(),
        };
        p.text_centred(&note, panel.frame.centre_x(), panel.note_top, note_scale(), colour);
    }

    fn draw_run(&self, p: &mut Painter, panel: &Panel, open: &Open, run: &Run, language: Language) {
        let game = open.game;
        let at = elapsed_ms(run.began);
        let step = (at / game.step_ms()) as usize;
        let step = step.min(game.presses() - 1);
        p.well(panel.bar, widgets::WELL);
        // The sweet spot, at the width the server will judge by.
        let centre = minigame::target(run.seed, step);
        let low = (centre - open.tolerance).clamp(0.0, 1.0);
        let high = (centre + open.tolerance).clamp(0.0, 1.0);
        p.quad(panel.along(low, high), widgets::ink::good());
        // ...and the heart of it, which is what a fine blow needs.
        let heart = open.tolerance * (1.0 - 0.55);
        p.quad(
            panel.along((centre - heart).clamp(0.0, 1.0), (centre + heart).clamp(0.0, 1.0)),
            widgets::ink::accent(),
        );
        // The marker. Drawn last so it is never hidden by the spot it is
        // crossing -- the one thing on this screen the eye is actually
        // tracking.
        let marker = minigame::marker_at(game, at);
        let half = MARKER_HALF_WIDTH;
        p.quad(panel.along((marker - half).max(0.0), (marker + half).min(1.0)), widgets::ink::text());
        // How many blows are left, as pips rather than a number: a count that
        // has to be *read* is a count nobody reads while a marker is moving.
        for blow in 0..game.presses() {
            let pip = panel.pip(blow, game.presses());
            let struck = blow < run.presses.len();
            // The blows to come in the dim ink, not in `WELL_DARK`: a dark
            // pip on the dark panel measured next to nothing, and three
            // blows left read as no pips at all.
            p.quad(pip, if struck { widgets::ink::accent() } else { widgets::ink::faded() });
        }
        p.text_centred(
            language.text(crate::ui::lang::by_input(Msg::StationStrike, Msg::StationStrikeTouch)),
            panel.frame.centre_x(),
            panel.note_top,
            note_scale(),
            widgets::ink::faded(),
        );
    }
}

/// How wide the marker is drawn, as a fraction of the bar. Narrow enough to
/// read as a position and wide enough to see at speed.
const MARKER_HALF_WIDTH: f32 = 0.012;

/// Milliseconds since `began`, saturating: a screen left open over a clock
/// change must not wrap into a run that already finished.
fn elapsed_ms(began: Instant) -> u32 {
    began.elapsed().as_millis().min(u128::from(u32::MAX)) as u32
}

/// What a job makes, for its picture: what a good run leaves in the pack.
/// The good run and not the fair one because they are the same thing and a
/// ruined run makes nothing -- and a row with no picture would be a row that
/// looks like it makes nothing.
///
/// **The whetstone for the hone**, which makes nothing: its row is the
/// gesture, and the stone is the picture a player already knows for it.
pub fn job_product(job: Job) -> Option<BlockId> {
    if job == Job::Hone {
        return Some(primitive_shared::types::BLOCK_WHETSTONE);
    }
    minigame::outcome(job, Verdict::Fine).made.map(|(block, _)| block)
}

/// What a job's row and a running bar's heading say.
///
/// The thing it makes, by its block name -- except the hone, which makes
/// nothing and is named as the gesture the crafting menu already calls it
/// ("hone"), so the stone and the menu say the same word for the same work.
pub fn job_label(job: Job, language: Language) -> std::borrow::Cow<'static, str> {
    if job == Job::Hone {
        return crate::ui::names::recipe("hone", language);
    }
    crate::ui::names::identified(job.name(), language)
}

/// The jobs a station offers, in the order it lists them.
pub fn jobs_of(game: Game) -> &'static [Job] {
    match game {
        Game::Anvil => &[Job::Nails, Job::Helm],
        Game::Wheel => &[Job::Vessel, Job::Jug, Job::Mould, Job::Bowl],
        Game::Whet => &[Job::Hone],
        // The camp's pieces first, then the house's.
        Game::Saw => &[Job::Stool, Job::Chest, Job::Barrel, Job::Chair, Job::Table, Job::Door, Job::Bed],
    }
}

/// How many rows fit between the heading and the line under the list. A
/// station with more jobs than this lays them in two columns.
const ROWS_IN_A_COLUMN: usize = 4;

/// Every rectangle on the screen, worked out once.
///
/// **The whole of the layout, and the only copy of it.** `build_into` draws
/// out of this and `click` hit-tests against it, so a button cannot move
/// without its hit area moving with it -- the rule `ui::widgets` states and
/// `a_station_row_is_clicked_where_it_is_drawn` holds to.
pub struct Panel {
    pub frame: Rect,
    pub close: Rect,
    pub bar: Rect,
    title_top: f32,
    note_top: f32,
    rows_top: f32,
    /// One, or two for the sawhorse's seven pieces.
    ///
    /// **Two columns rather than a taller panel or a scrolling list.** A
    /// taller panel is the size jump `for_game` refuses; a list that scrolls
    /// hides the bed below a stool, and the one thing a list of seven must
    /// not do is make a player hunt for the piece they came to cut.
    columns: usize,
}

/// How tall CANCEL is: seven tenths of a job row where a mouse presses
/// it, and never under a finger where a thumb does. It was the row's
/// seven tenths on a phone too, which grown came to 0.105 against the
/// 0.15 a finger needs -- the one button in the game the sweep found
/// under a fingertip (`ui::overflow_tests`).
fn close_height() -> f32 {
    widgets::tappable(ROW_HEIGHT * 0.7)
}

impl Panel {
    pub fn for_game(game: Game) -> Panel {
        // ---- how tall this panel is ----
        //
        // **It used to be 1.04 at every station and in every state, and the
        // anvil is what that cost.** The anvil offers two jobs. The panel
        // held eight rows' worth of room, so what a player actually met --
        // the common case, every time, on the first station in the game --
        // was two buttons at the top of a slab with two thirds of it empty
        // underneath. A picture of it reads as a screen that failed to
        // finish drawing. The sawhorse's seven pieces filled it and nothing
        // else ever did.
        //
        // The line this replaces argued that one shape for both games stops
        // the screen jumping. The half of that worth keeping is the half
        // about *one* station: a panel that changed size between picking a
        // job and swinging at the bar would jump under the player's hand in
        // the middle of one interaction, and that is the glitch. So the
        // height is the taller of this game's two states, which is stable
        // for as long as anybody is looking at it. Two different stations
        // being different sizes is not a jump -- it is two screens, reached
        // by walking somewhere, with a world in between.
        let columns = if jobs_of(game).len() > ROWS_IN_A_COLUMN { 2 } else { 1 };
        let lines = jobs_of(game).len().div_ceil(columns).max(1) as f32;
        let list = lines * ROW_HEIGHT + (lines - 1.0) * ROW_GAP;
        // The bar with its pips under it: `pip` hangs them 0.03 below the
        // bar and they are 0.022 tall, and both numbers are read off there
        // rather than repeated, so a taller pip cannot silently overrun the
        // line beneath.
        let run = BAR_HEIGHT + PIP_DROP + PIP_HEIGHT;
        let heading = PAD + widgets::cell_height(title_scale()) + ROWS_UNDER_TITLE;
        let footing = PAD + close_height() + 0.03 + widgets::cell_height(note_scale()) + BAND_BREATH;
        let height = (heading + list.max(run) + footing).min(PANEL_HALF_HEIGHT * 2.0);

        let frame = Rect::centred(0.0, 0.0, PANEL_HALF_WIDTH * 2.0, height);
        // **The top of the heading, which is where a glyph hangs from.** It
        // was measured as `frame.y1 - PAD - cell_height`, the heading's
        // *foot*, and then the text was hung from it: the word sat a whole
        // line lower than the room made for it, with `PAD + cell` of empty
        // slab above and its descenders on the first job row's edge. The
        // heading band is the same height either way; only which end of it
        // the word is hung from changed.
        let title_top = frame.y1 - PAD;
        let rows_top = title_top - widgets::cell_height(title_scale()) - ROWS_UNDER_TITLE;
        let close = Rect::new(
            frame.x1 - PAD - CLOSE_WIDTH,
            frame.y0 + PAD,
            frame.x1 - PAD,
            frame.y0 + PAD + close_height(),
        );
        // **Above the button and not beside it.** The line is centred on the
        // panel and the button sits in the right-hand corner, so a line long
        // enough -- "Бейте мышью или пробелом по метке" is half again as long
        // as the English -- ran straight through it. Measured off the button's
        // own top edge, so the two cannot drift apart.
        let note_top = close.y1 + 0.03 + widgets::cell_height(note_scale());
        // The bar sits in the middle of the band the list would have used,
        // rather than at y = 0. It was at zero because the panel was
        // centred there and the two happened to agree; with the panel sized
        // to its contents they no longer do, and a bar pinned to the origin
        // would hang out of the bottom of a short one.
        let band_top = rows_top;
        let band_bottom = note_top + BAND_BREATH;
        let bar_top = band_top - ((band_top - band_bottom) - run).max(0.0) / 2.0;
        let bar = Rect::new(frame.x0 + PAD, bar_top - BAR_HEIGHT, frame.x1 - PAD, bar_top);
        Panel { frame, close, bar, title_top, note_top, rows_top, columns }
    }

    /// Job row `index`, counted down from under the heading -- across first,
    /// then down, when there are two columns.
    pub fn row(&self, index: usize) -> Rect {
        let (line, column) = (index / self.columns, index % self.columns);
        let top = self.rows_top - line as f32 * (ROW_HEIGHT + ROW_GAP);
        let span = (self.frame.width() - 2.0 * PAD - (self.columns - 1) as f32 * ROW_GAP) / self.columns as f32;
        let x0 = self.frame.x0 + PAD + column as f32 * (span + ROW_GAP);
        Rect::new(x0, top - ROW_HEIGHT, x0 + span, top)
    }

    /// Where job row `index` draws its picture: a square at the row's left
    /// end, inset from the edge the way a slot's icon is. **Inside the row**,
    /// which is the whole of why the hit-test did not have to change.
    pub fn icon(&self, index: usize) -> Rect {
        let row = self.row(index);
        let inset = ROW_HEIGHT * 0.12;
        let side = row.height() - 2.0 * inset;
        Rect::new(row.x0 + inset * 1.5, row.y0 + inset, row.x0 + inset * 1.5 + side, row.y1 - inset)
    }

    /// Where job row `index` letters its name: the row right of its picture,
    /// with the same air on the far side. See `draw_jobs`.
    pub fn words(&self, index: usize) -> Rect {
        let (row, icon) = (self.row(index), self.icon(index));
        let air = icon.x0 - row.x0;
        Rect::new(icon.x1 + air, row.y0, row.x1 - air, row.y1)
    }

    /// A slice of the bar between two fractions of its width.
    pub fn along(&self, from: f32, to: f32) -> Rect {
        let width = self.bar.width();
        Rect::new(
            self.bar.x0 + from * width,
            self.bar.y0,
            self.bar.x0 + to.max(from) * width,
            self.bar.y1,
        )
    }

    /// One of the pips that count the blows, under the bar.
    pub fn pip(&self, index: usize, of: usize) -> Rect {
        let span = 0.05;
        let total = of as f32 * span;
        let left = -total / 2.0 + index as f32 * span;
        let top = self.bar.y0 - PIP_DROP;
        Rect::new(left + span * 0.15, top - PIP_HEIGHT, left + span * 0.85, top)
    }
}

#[cfg(test)]
#[path = "station_screen_tests.rs"]
mod tests;

/// **Nothing a station screen writes is drawn over anything else, and
/// nothing it draws leaves its panel.**
///
/// The pack's and the containers' guards, over the screens a player
/// works at: the anvil, the wheel, the whetstone and the sawhorse. They
/// are not built out of `panel_header` and they have no cells, so the
/// bug that was found on the other screens could not be here -- but the
/// property is the same property and the words are the same words, and a
/// screen checked only in English is a screen checked once. `Bejte mysza
/// lub spacja po metce` is half again as long as its English.
#[cfg(test)]
#[path = "station_screen_layout_guards_tests.rs"]
mod layout_guards;
