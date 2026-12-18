//! The journal: the map, the recipe book and the give menu, one screen
//! with three tabs.
//!
//! ## Why one screen with tabs
//!
//! Because the first two are read together, and they answer one question
//! between them: the book says what a thing costs and the map says where
//! that comes from. A player who has to close one screen and remember a
//! second key to open the next reads one of them.
//!
//! **On a phone it is reached from the pack**, by RECIPES and MAP in the
//! pack's title band (`inventory_screen::journal_button_rect`), and every
//! way out of a visit that began there goes back to the pack
//! ([`back_from_the_journal`]). It used to be a thumb button of its own,
//! MAP, on the glass only while a map was carried -- which left a player
//! with no map no way to the book at all.
//!
//! **...and the book has a button on the glass again, from the first
//! minute** (RECIPES, the phone's B: `settings::TouchLayout`'s last spot),
//! because a door inside the pack is a door nobody is told about: a 1.5.1
//! player on itch found the book only through the map and said so. The
//! line over the belt says where it is until it has been opened once
//! ([`Journal::book_unfound`]).
//!
//! **The ladder used to be the second of four** and it is the pack's
//! `ПУТЬ` tab now. The argument, at length, is in `ui::ladder_screen`:
//! the journal is three things a player looks *up*, and the ladder is
//! about the player, like everything else on the pack screen -- and the
//! pack is the screen they are actually in. It is in one place and not
//! two, because two doors to one page means nobody finds the second.
//!
//! ## ...and why the give menu is the third one
//!
//! It is not read with the other two -- it is an operator's tool, not a
//! player's knowledge -- and it is here anyway, for one reason: **a phone
//! has no room for another way in.** A screen of its own would need a
//! ninth thumb control, and the wheel is the shape it is precisely
//! because a fourth member breaks it (see the `Spot` note in
//! `settings::TouchLayout::default`, and the F3 button it pushed under
//! the mining thumb). A tab costs one word of the header row that is
//! already drawn, is reached the way the book is, and inherits the way out, the drag-to-scroll and the close-by-tapping
//! -beside that every page here has. A key of its own (`Action::Give`)
//! opens it straight, so a desktop never pays the extra tap.
//!
//! The honest cost: a player who is not an operator can open a page that
//! will refuse them. That is why the refusal is a sentence on the page
//! rather than silence -- see `give_screen::Status::Denied`.
//!
//! ## What this owns, and why here
//!
//! Everything the two screens draw from that is not already the frame
//! loop's: the explored map, what the player has held, and the landmarks.
//! One owner means `lib.rs` hands one thing to the network drain, one to
//! chunk integration and one to the drawing, rather than five -- and it
//! means a session ending clears all of it in one place, so a map from one
//! world can never be drawn over another.
//!
//! ## A finger is not a mouse here
//!
//! Every other screen in the game is a set of buttons, so a finger on it
//! is turned into a tap or a scroll by `touch::Pointer` and nothing else
//! is needed. The map is a surface that is dragged in two directions, and
//! `Pointer` reports vertical scrolls only. So while the journal is open
//! the touch arm in `lib.rs` hands it the raw finger instead (see
//! [`Journal::touch`]): a finger that travels drags, a finger that does
//! not is a press, on the same slop rule `Pointer` uses.
//!
//! **And a second finger on the map is a pinch.** It used to be thrown
//! away -- `touch` took the first finger and ignored every other one --
//! which is why a pinch could be given the meaning it has on every other
//! map on the phone without taking it from anything. It is the map's
//! alone: on the recipe page a second finger is still ignored, because a
//! list has nothing to scale. See `map_screen::Pinch`.

use std::path::PathBuf;

use primitive_shared::discovery::Discovered;
use primitive_shared::inventory::Inventory;

use crate::engine::texture::{FaceLayers, FontAtlas};
use crate::logic::map::{ExploredMap, Landmarks};
use crate::platform::{TouchId, TouchPhase};
use crate::ui::hotbar::HotbarVertex;
use crate::ui::give_screen::{self, GiveScreen};
use crate::ui::lang::{by_input, Language, Msg};
use crate::ui::map_screen::{self, MapView, Pinch, PlayerMark};
use crate::ui::map_sketch::Sketchbook;
use crate::ui::recipe_book::{self, RecipeBook};
use crate::ui::widgets::{self, Painter, Rect};

/// Which page of the journal is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tab {
    Map,
    Recipes,
    /// The give menu. See [`crate::ui::give_screen`], and below for why
    /// it is a page of this screen rather than one of its own.
    Give,
}

impl Tab {
    /// The page a key opens, if it opens one: M the map, B the book, the
    /// give key the give page.
    ///
    /// **One answer for both the arms that ask** -- the key pressed in the
    /// world and the key pressed with the journal already open -- and for
    /// the scenario that presses the RECIPES button on the glass, which is
    /// the book's key and must open what the key opens.
    pub fn opened_by(action: crate::ui::keybinds::Action) -> Option<Tab> {
        use crate::ui::keybinds::Action;
        match action {
            Action::Map => Some(Tab::Map),
            Action::Recipes => Some(Tab::Recipes),
            Action::Give => Some(Tab::Give),
            _ => None,
        }
    }
}

/// A button along the top of the journal.
///
/// **Tabs, and no longer a way out.** There was an `X` at the left of this
/// row, and it was the last one in the game: the pack and every container
/// had lost theirs and close by Escape, by their own key, or by a tap off
/// the panel. A journal that alone kept a cross taught a phone two ways out
/// of two screens opened from the same wheel. It closes the pack's way now;
/// see [`panel_rect`] for the glass that makes that reachable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Header {
    Tab(Tab),
}

const HEADERS: [Header; 3] = [
    Header::Tab(Tab::Map),
    Header::Tab(Tab::Recipes),
    Header::Tab(Tab::Give),
];

/// What a gesture on the journal did, for the frame loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    Changed,
    /// The journal shut itself: the cursor goes back to the world.
    Closed,
}

/// Air between the journal and the edge of the window where a mouse
/// points. See [`panel_rect`] for where a finger does.
const MARGIN: f32 = 0.04;
/// The strip along the bottom for the help line and the legend.
///
/// **Measured from inside the paper's frame.** It was 0.075 from the
/// panel's edge, and the parchment's own border takes about 0.035 of that
/// -- so the help line was written on the frame, half over the dashes and
/// clipped at the left corner. [`FOOTER_FRAME`] is the border; the line is
/// centred in what is left.
const FOOTER: f32 = 0.11;
const FOOTER_FRAME: f32 = 0.035;
/// How far a finger may wander and still be a press, in interface units.
/// The same share of a finger as `touch::TAP_SLOP` is of the short side.
const TAP_SLOP: f32 = 0.04;

/// The whole journal.
///
/// **A finger narrower on each side where a finger closes it.** With no
/// `X`, the way out is the glass off the page, as it is for the pack
/// (`inventory_screen::Intent::Close`) -- and four hundredths of a screen
/// is a strip a mouse can hit and a thumb cannot. The sides rather than the
/// top or bottom, because width is what a phone held sideways has spare:
/// the page's height is the map's, and the tabs and the footer live in it.
pub fn panel_rect(aspect: f32) -> Rect {
    let edge = (aspect - widgets::tappable(MARGIN)).max(0.5);
    // The glass is one unit up and down from the middle; laid out for a
    // journal grown by `GROWTH` it is that much less (`Journal::set_growth`),
    // and `aspect` is already the grown journal's own.
    let half = 0.97 / GROWTH.with(std::cell::Cell::get).max(1.0);
    Rect::new(-edge, -half, edge, half)
}

fn header_height() -> f32 {
    widgets::tappable(0.10)
}

/// How wide a header button is: as wide as its own word needs.
fn header_width(tab: Tab) -> f32 {
    match tab {
        Tab::Map => 0.36,
        Tab::Recipes => 0.46,
        Tab::Give => 0.42,
    }
}

/// Where a header button is, among the tabs this player has.
///
/// Laid left to right, each as wide as its own word needs -- so another
/// tab costs the width of one word and nothing else moves. `GIVE` is
/// last because it is the one page of the three that is not part of
/// playing: the map and the book are read while walking, and this is
/// reached on purpose.
///
/// **Laid over the tabs that are drawn, not over all three.** The map
/// page became something a player has only with a map in the pack
/// (`Journal::reachable`), and the row went on keeping its place: the
/// book's tab started a map's width in from the edge, behind a gap the
/// size of a button with nothing in it -- "ты вырезал карту, но место под
/// её кнопку осталось и занимает место". A tab that is not drawn takes no
/// room now, and `header_at` walks the same row, so a press lands on what
/// is drawn under it. `None` for a tab that is not in `shown`.
pub fn header_rect(header: Header, shown: &[Tab], aspect: f32) -> Option<Rect> {
    let Header::Tab(wanted) = header;
    let panel = panel_rect(aspect);
    let h = header_height();
    let top = panel.y1 - 0.015;
    let mut x = panel.x0 + 0.015;
    for tab in HEADERS.iter().map(|&Header::Tab(tab)| tab).filter(|tab| shown.contains(tab)) {
        let rect = Rect::new(x, top - h, x + header_width(tab), top);
        if tab == wanted {
            return Some(rect);
        }
        x = rect.x1 + 0.015;
    }
    None
}

/// Which header button a point is over, among the tabs this player has.
pub fn header_at(at: (f32, f32), shown: &[Tab], aspect: f32) -> Option<Header> {
    HEADERS.into_iter().find(|h| header_rect(*h, shown, aspect).is_some_and(|r| r.contains(at.0, at.1)))
}

/// Where a tab draws its contents. Below the row of tabs, whichever of
/// them are drawn: the row is one height whatever is in it.
pub fn body_rect(aspect: f32) -> Rect {
    let panel = panel_rect(aspect);
    let header_bottom = panel.y1 - 0.015 - header_height();
    Rect::new(panel.x0 + 0.02, panel.y0 + FOOTER, panel.x1 - 0.02, header_bottom - 0.02)
}

/// The second finger on the map, while there is one.
///
/// Kept beside the drag rather than inside it because it is not a drag:
/// it never scrolls the book, never becomes a press, and never closes
/// the journal. All it carries is where it is, which is half of what
/// [`Pinch`] is made of.
#[derive(Debug, Clone, Copy)]
struct Second {
    finger: TouchId,
    at: (f32, f32),
}

/// A pointer held down on the journal.
#[derive(Debug, Clone, Copy)]
struct Drag {
    /// `None` for the mouse.
    finger: Option<TouchId>,
    from: (f32, f32),
    last: (f32, f32),
    travelled: bool,
    /// Part of a row of scroll not yet handed out.
    carry: f32,
}

/// The map, the book, and what they are drawn from.
#[derive(Default)]
pub struct Journal {
    pub explored: ExploredMap,
    discovered: Discovered,
    /// Whether the server has said what this player has held yet.
    ///
    /// **An empty list and no list are different things**, and exactly one
    /// thing tells them apart: a brand new player has held nothing, and so
    /// has a veteran whose list is still in flight. The line over the belt
    /// (`ladder::first_step`) is drawn from this knowledge, so without the
    /// flag every returning player would be told to go and pick up a stone
    /// for however long the join takes.
    knowledge_arrived: bool,
    pub landmarks: Landmarks,
    open: Option<Tab>,
    map: MapView,
    book: RecipeBook,
    give: GiveScreen,
    /// Whether the server said this player is an operator, which is the
    /// whole of whether the give page exists.
    ///
    /// **False until the server says otherwise**, and it is asked every
    /// time the journal opens (`protocol::ClientMessage::AmIAnOperator`).
    /// A page that appeared for everyone and refused everyone read as a
    /// broken game; a page that appears a round trip late reads as a page
    /// that was always there. Of the two, only one is ever wrong in the
    /// direction of offering something that cannot work.
    operator: bool,
    /// Which of the two pages a world may go without it keeps
    /// ([`Pages`]): set on entering a world, everything on for a server.
    pages: Pages,
    cursor: Option<(f32, f32)>,
    drag: Option<Drag>,
    second: Option<Second>,
    /// Whether there is a map in the pack. The whole of whether the map
    /// page exists -- see [`Journal::reachable`]. Set from the server's
    /// copy of the inventory, every time it arrives.
    carries_map: bool,
    /// Whether this visit began in the pack, and so ends there.
    ///
    /// **The way back goes where the way in came from.** The book and the
    /// map are buttons in the pack's title band now
    /// (`inventory_screen::journal_button_rect`), and a phone player who
    /// pressed RECIPES, read a recipe and tapped beside the page was
    /// standing in the world again with the pack shut -- one step further
    /// back than they came, and the pack is where the recipe gets made.
    /// Every way out (Escape, Back, the tap beside the page, the key that
    /// opened it) asks [`back_from_the_journal`] where to go, and it is the
    /// pack for a visit that began there and the world for one that did
    /// not, so the keys a desktop player has always pressed in the world
    /// still put them back in it.
    ///
    /// Rejected: the pack always. M in the world opened the map and M put
    /// it away again with the world under it, and a key that started
    /// leaving a pack open behind it would be a key that changed meaning.
    from_pack: bool,
    /// Whether the recipe book has been open this session -- the whole of
    /// when the line over the belt stops saying where it is
    /// ([`Journal::book_unfound`]).
    ///
    /// **Set where a page is turned to** ([`Journal::turn_to`]), which is
    /// every way in: B, the glass button, RECIPES in the pack, the tab in
    /// the header and Tab. A flag set by one of them would be a line that
    /// went on telling a player who came in by another door.
    read_the_book: bool,
    /// The map's drawing: which tiles are drawn and where they are on the
    /// card (`map_sketch`).
    sketch: Sketchbook,
    /// Screen pixels an interface unit -- half the window's height. The
    /// map's tiles are drawn at the level nearest the screen's pixels, so
    /// the page has to know how many there are.
    pixels_per_unit: f32,
    /// How much bigger than authored the journal is drawn: one on a
    /// desktop, the physical size on a phone ([`Journal::set_growth`]).
    /// Zero until told, which is read as one.
    growth: f32,
}

thread_local! {
    /// The growth of the journal being laid out on this thread, for
    /// [`panel_rect`]: set by every public entry point of [`Journal`] for
    /// as long as it runs, one everywhere else.
    static GROWTH: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

/// The narrowest the journal's own window may be, in its own units, half
/// across: what the book's six chips and their gaps take, and the finger
/// of glass either side the page keeps (`panel_rect`).
const MIN_GROWN_ASPECT: f32 = 1.1;

/// What the journal is grown by on a window of this layout: the interface
/// size a phone asks for, which is its physical size at the phone's
/// default (`Layout::physical`), and one on a desktop -- where the journal
/// was always laid out against the window, and still is.
pub fn growth_for(layout: widgets::Layout) -> f32 {
    if layout.is_touch() {
        // ...held to a page at least as wide, in its own units, as the
        // book's row of six station chips: past it a big interface size
        // would push the last chip off the glass rather than make
        // anything easier to read.
        layout.at(1.0).max(layout.physical()).min((layout.aspect() / MIN_GROWN_ASPECT).max(1.0))
    } else {
        1.0
    }
}

/// Lays the rest of `body` out for a journal grown by `growth`.
fn grown<T>(growth: f32, body: impl FnOnce() -> T) -> T {
    struct Restore(f32);
    impl Drop for Restore {
        fn drop(&mut self) {
            GROWTH.with(|cell| cell.set(self.0));
        }
    }
    let _restore = Restore(GROWTH.with(|cell| cell.replace(growth)));
    body()
}

/// How near one of your own marks you have to be to know where you are
/// on the paper.
///
/// **The same distance the paper fills in at** (`trail::SIGHT`), and that
/// is the argument: the ground a mark wrote down is the ground you can
/// place yourself in. Standing at your cairn, the arrow is there; a
/// morning's walk past it, it is not, and where you are is a question you
/// answer by looking at the shape of the land you drew.
///
/// **Rejected: an arrow for anybody who has ever placed a mark.** It is
/// the simpler rule and it makes the mark a checkbox -- one cairn at the
/// spawn on your first evening and the map is a satnav for ever after,
/// which is a chore with a reward at the end rather than a decision. This
/// way the cairns are a *chain*, and how far apart to put them is the
/// decision: stones are heavy and a wood has none.
const FIX_RANGE: f32 = primitive_shared::trail::SIGHT as f32;

/// Whether the arrow waits for one of the player's own marks (the rule
/// above). **Off, on the owner's word**, 2026-10-23: "Не отображается
/// жёлтая стрелка, показывающая позицию и направление игрока на карте мира
/// -- исправь". The rule was a design written for him, not by him, and what
/// a player saw of it was a map with no arrow on it, centred somewhere that
/// was not where they stood, and an `ME` button that went there too: it read
/// as a broken map, not as a decision. The map now always says where you
/// are, and which way you face.
///
/// Kept as one switch rather than taken out, because it is a whole and
/// tested rule -- the home point, the walk's hidden end, the `ME` button --
/// and the argument for it is written above; turning it back on is this
/// one word, and bringing back its test from before 2026-10-23,
/// `there_is_no_you_are_here_until_the_player_has_a_mark_of_their_own_in_sight`.
const ARROW_NEEDS_A_MARK: bool = false;

/// The two pages of the book a world can be played without, chosen in its
/// settings (`World::pages`, the world list's SETTINGS).
///
/// **The recipe book**, because the other way to play this game is the way
/// it was played before the book: what can be made is found by trying, and
/// a player who wants that wants the page gone, not merely unopened -- it
/// sits under the making column and on a phone's glass, one thumb away.
/// **The give page**, because commands and the page are two different
/// things to want: an operator who keeps `/time` and `/tp` for building
/// may not want a menu of every block in the game in the same book as
/// the map. With it off `/give` in the chat still works; the switch takes
/// the page away, not the right.
///
/// The map is not here: it is a thing carried, and the page is the hide in
/// the pack (`Journal::carries_map`). On a server both are always kept --
/// a server's rules are its own, and nothing yet says them to the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Pages {
    pub recipes: bool,
    pub give: bool,
}

/// **Both on**: every world written before the switches, and every new one.
impl Default for Pages {
    fn default() -> Self {
        Self { recipes: true, give: true }
    }
}

impl Journal {
    pub fn new() -> Self {
        Self::default()
    }

    /// A world was entered. `cache` is where its map is kept, if it has a
    /// place to be kept.
    pub fn begin_session(&mut self, cache: Option<PathBuf>) {
        self.end_session();
        self.explored = cache.map(ExploredMap::open).unwrap_or_default();
        if self.explored.surveyed() > 0 {
            println!("[map] {} chunks already seen here", self.explored.surveyed());
        }
    }

    /// A world was left: the map is written and everything about that
    /// world is forgotten, so none of it can be drawn over the next one.
    pub fn end_session(&mut self) {
        self.save_map();
        *self = Journal {
            map: MapView::default(),
            ..Journal::default()
        };
    }

    /// Writes the map if it has changed. Said in the log either way it
    /// goes, because a map that silently failed to save is a map the
    /// player finds blank next evening with no idea why.
    pub fn save_map(&mut self) {
        match self.explored.save() {
            Ok(true) => println!("[map] saved {} chunks", self.explored.surveyed()),
            Ok(false) => {}
            Err(e) => eprintln!("[map] could not save the map: {e}"),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// The server said what this player has held. See [`Journal::discovered`].
    pub fn set_discovered(&mut self, discovered: Discovered) {
        self.discovered = discovered;
        self.knowledge_arrived = true;
    }

    /// Every kind this player has ever held, for the pack's path page.
    pub fn discovered(&self) -> &Discovered {
        &self.discovered
    }

    /// Whether the one line over the belt is drawn.
    ///
    /// **One line now, and three conditions, where it used to be three
    /// lines and one.** The player's verdict on the old ones was "что за
    /// тупые подсказки", and he was right twice over: they were orders
    /// ("pick a stone up off the ground") and they kept coming -- a
    /// second and a third after the first was obeyed, so the game nagged
    /// for as long as it took to knap a flake.
    ///
    /// What is left is a single fact about the world, shown only to a
    /// player who genuinely has nothing to go on: the server has said
    /// what they have held, they have held nothing, and there is nothing
    /// in the pack. The moment the first stone lands it is gone for the
    /// life of that character, because `Discovered` never empties. The
    /// other two facts moved to the pack's path tab
    /// (`ui::ladder_screen`), which is where somebody who wants to be
    /// told things can go and be told them.
    ///
    /// The pack as well as the knowledge, because the two can disagree
    /// in the one case that matters: a player who died with a full pack
    /// respawns holding nothing but has held plenty, and a player handed
    /// a stack by a friend on their first minute has a pack and an empty
    /// list until the next snapshot. Neither of them wants a prompt.
    pub fn first_minute(&self, inventory: &Inventory) -> bool {
        self.knowledge_arrived
            && self.discovered.is_empty()
            && inventory.slots().iter().all(Option::is_none)
    }

    /// Whether the line over the belt says where the recipe book is.
    ///
    /// "I found out you get the recipe book only after you get the map" --
    /// a phone player on itch. The book was reachable; nothing said it was
    /// there. So after the stone line ([`Journal::first_minute`]) the same
    /// plate names the book's key, or its button on the glass, **until the
    /// book has been open once this session** -- the one thing that proves
    /// the sentence has been read -- and only while the player is still in
    /// the first two ages. A smith who has never opened the book has found
    /// their own way and is not told how to find one.
    ///
    /// Rejected: *once, for a few seconds.* The sentence lands while the
    /// player is busy picking up their first stone, which is exactly when
    /// a timed line is missed; it is a fact about the screen, and it stays
    /// until it is used, the way the stone line stays until a stone is
    /// picked up. Rejected too: *saved for ever.* A new character in a new
    /// world is a new player as far as the screen can tell, and the first
    /// age ends it within the hour anyway.
    pub fn book_unfound(&self) -> bool {
        use primitive_shared::ladder::{self, Age};
        self.knowledge_arrived
            && !self.read_the_book
            && matches!(ladder::standing_on(&self.discovered).map(|rung| rung.age), None | Some(Age::BareHands | Age::Flint))
    }

    /// Opens a tab, or shuts the journal if that tab is already showing --
    /// so the key that opens the map is also the key that puts it away.
    /// Answers whether it is open afterwards.
    /// The server answered `AmIAnOperator`. See [`Journal::operator`].
    ///
    /// A player demoted while the page is open is put back on the map
    /// rather than left looking at a menu that will now refuse them: the
    /// server is the authority on this, and the screen follows it in both
    /// directions.
    /// Whether the server last said this player runs it. Read by the F3
    /// panel too, which shows where the player is only to an operator.
    pub fn is_operator(&self) -> bool {
        self.operator
    }

    /// Numbers or words in the book (`ClientSettings::detailed_numbers`).
    pub fn set_detailed_numbers(&mut self, detailed: bool) {
        self.book.detailed = detailed;
    }

    /// The world's own choice of pages ([`Pages`]), told on entering it.
    /// A page taken away while it is open is shut, as the operator page is
    /// when the server takes that away.
    pub fn set_pages(&mut self, pages: Pages) {
        self.pages = pages;
        if self.open.is_some_and(|tab| !self.reachable(tab)) {
            self.close();
        }
    }

    pub fn set_operator(&mut self, yes: bool) {
        self.operator = yes;
        if !yes && self.open == Some(Tab::Give) {
            self.open = Some(Tab::Map);
            self.forget_the_fingers();
        }
    }

    /// The server sent the pack. A map in it is what opens the map page.
    ///
    /// **Asked of the pack rather than of the hand**, because a map is a
    /// thing you carry and reading it is not a gesture you make with it --
    /// the key opens the page, exactly as it did, and the hand is free for
    /// the axe. Holding one *does* open the page too (`lib.rs`), which is
    /// the gesture a player who has just made one will try.
    pub fn set_carries_map(&mut self, yes: bool) {
        self.carries_map = yes;
        // A player who lost their map with their body is not left looking
        // at it. The operator page's rule, for the operator page's reason:
        // the state is somebody else's to decide and the screen follows it
        // in both directions.
        if !yes && self.open == Some(Tab::Map) {
            self.open = None;
            self.forget_the_fingers();
        }
    }

    /// Is there a map in this player's pack, as the server last said?
    pub fn carries_map(&self) -> bool {
        self.carries_map
    }

    /// Is this a page this player has?
    ///
    /// **The map page needs a map in the pack.** The key that opens it
    /// does nothing at all without one -- not "opens and says you have no
    /// map", which is the give page's rejected shape and reads as a broken
    /// menu. There is no minimap and there is no map page either; what
    /// there is, is a hide in your bag.
    fn reachable(&self, tab: Tab) -> bool {
        match tab {
            Tab::Give => self.operator && self.pages.give,
            Tab::Map => self.carries_map,
            Tab::Recipes => self.pages.recipes,
        }
    }

    /// The tabs this player has, in the row's order: what the header draws
    /// and what it hit-tests, from one list. See [`header_rect`].
    pub fn shown_tabs(&self) -> Vec<Tab> {
        HEADERS.iter().map(|&Header::Tab(tab)| tab).filter(|&tab| self.reachable(tab)).collect()
    }

    /// Where the map should think the player is.
    ///
    /// Answers the mark as given, with `known` set, when one of this
    /// player's own marks is within [`FIX_RANGE`]; otherwise a mark
    /// standing at the map's *home* -- the last thing they wrote down, or
    /// the spawn -- with `known` false, which is what stops the arrow
    /// being drawn and what the `ME` button comes back to.
    ///
    /// Every public entry point on the journal puts its `player` through
    /// this, so the drawing and the hit-testing cannot come to disagree
    /// about where the middle of the map is -- which is the bug the
    /// interface tests exist to catch.
    pub fn placed(&self, player: PlayerMark) -> PlayerMark {
        if !ARROW_NEEDS_A_MARK {
            return PlayerMark { known: true, ..player };
        }
        let wrap = self.explored.wrap();
        let near = self.explored.marks().iter().any(|mark| {
            // East the short way round on a planet: a cairn a stride over the
            // date line is beside the player, not a lap from them.
            let dx = wrap.east_of(f64::from(player.x), f64::from(mark.at.0) + 0.5, primitive_shared::wrap::Row::of_block(mark.at.2)) as f32;
            let dz = mark.at.2 as f32 + 0.5 - player.z;
            dx * dx + dz * dz <= FIX_RANGE * FIX_RANGE
        });
        if near {
            return PlayerMark { known: true, ..player };
        }
        let home = self
            .explored
            .marks()
            .last()
            .map(|mark| (mark.at.0 as f32 + 0.5, mark.at.2 as f32 + 0.5))
            .or_else(|| self.landmarks.spawn.map(|at| (at.0 as f32 + 0.5, at.2 as f32 + 0.5)))
            .unwrap_or((0.0, 0.0));
        PlayerMark { x: home.0, z: home.1, yaw: player.yaw, known: false }
    }

    pub fn toggle(&mut self, tab: Tab) -> bool {
        // The give key does nothing at all for a player who is not an
        // operator -- not "opens and refuses", which is what the page used
        // to do and what a player reads as a broken menu.
        if !self.reachable(tab) {
            return self.open.is_some();
        }
        if self.open == Some(tab) {
            self.close();
            false
        } else {
            // A key pressed in the world begins a visit from the world; a
            // key that turns the page of an open journal keeps the visit
            // it is part of, and its way back with it.
            if self.open.is_none() {
                self.from_pack = false;
            }
            self.turn_to(tab);
            self.forget_the_fingers();
            true
        }
    }

    /// Shows `tab`: the one place a page is turned to, so what a visit to a
    /// page means (`read_the_book`) is said once for every way in.
    fn turn_to(&mut self, tab: Tab) {
        self.open = Some(tab);
        self.read_the_book |= tab == Tab::Recipes;
    }

    pub fn close(&mut self) {
        self.open = None;
        self.forget_the_fingers();
        self.cursor = None;
    }

    /// Which page is showing, if the journal is open.
    ///
    /// For the tests and the scenarios, which assert on which page a press
    /// opened, and for `PRIMITIVE_MAP`, which keeps the map up; the frame
    /// draws from `self` and never needs to ask.
    pub fn page(&self) -> Option<Tab> {
        self.open
    }

    /// What the map is looking at, for the tests that ask where a drag
    /// left the land.
    #[cfg(test)]
    pub fn map_view(&self) -> MapView {
        self.map
    }

    /// Whether the way out of this visit is back into the pack. See
    /// [`Journal::from_pack`]. For the tests, as `page` is.
    #[cfg(test)]
    pub fn returns_to_pack(&self) -> bool {
        self.from_pack
    }

    /// Both fingers forgotten.
    ///
    /// **One place, because half a pinch is worse than none.** A page
    /// that cleared the drag and left the second finger behind would
    /// pinch against the point the player's other thumb was last seen
    /// at, and the map would leap the moment they touched it again.
    fn forget_the_fingers(&mut self) {
        self.drag = None;
        self.second = None;
    }

    /// Tab: the next page round.
    ///
    /// Round rather than between two, now that there are three: a key
    /// that turned the page and sometimes did not reach the third one
    /// would be a page a keyboard could not get to.
    pub fn switch_tab(&mut self) {
        let Some(open) = self.open else {
            return;
        };
        // **Round the row, stopping at the first page this player has.**
        // Past the give page for anybody who is not an operator, past the
        // map for anybody carrying no map -- and past whatever the next
        // absent page turns out to be. This was a match naming every pair
        // by hand, and it knew about exactly one page that can be missing:
        // the day a second appeared, Tab landed on a blank screen and
        // appeared to be stuck.
        let order: Vec<Tab> = HEADERS.iter().map(|&Header::Tab(tab)| tab).collect();
        let from = order.iter().position(|&tab| tab == open).unwrap_or(0);
        for step in 1..=order.len() {
            let next = order[(from + step) % order.len()];
            if self.reachable(next) {
                self.turn_to(next);
                break;
            }
        }
        self.forget_the_fingers();
    }

    /// Whether letters typed now are a search rather than shortcuts.
    pub fn takes_text(&self) -> bool {
        matches!(self.open, Some(Tab::Recipes) | Some(Tab::Give))
    }

    pub fn type_char(&mut self, c: char) {
        if !crate::engine::texture::has_glyph(c) {
            return;
        }
        match self.open {
            Some(Tab::Recipes) => self.book.type_char(c),
            Some(Tab::Give) => self.give.type_char(c),
            _ => {}
        }
    }

    pub fn edit_search(&mut self, key: super::menu::Key) -> bool {
        let Some(edit) = super::menu::edit_for(key) else { return false };
        match self.open {
            Some(Tab::Recipes) => self.book.edit_query(edit),
            Some(Tab::Give) => self.give.edit_query(edit),
            _ => return false,
        }
        true
    }

    pub fn selected_text(&self) -> Option<&str> {
        match self.open? {
            Tab::Recipes => self.book.query.selected_text(),
            Tab::Give => self.give.query.selected_text(),
            Tab::Map => None,
        }
    }

    fn point_at_search(&mut self, at: (f32, f32), aspect: f32, extend: bool) -> bool {
        let body = body_rect(aspect);
        let (rect, field) = match self.open {
            Some(Tab::Recipes) => (recipe_book::search_rect(body), &mut self.book.query),
            Some(Tab::Give) => (give_screen::search_rect(body), &mut self.give.query),
            _ => return false,
        };
        if widgets::touch_layout() || rect.width() <= 0.2 || (!extend && !rect.contains(at.0, at.1)) { return false; }
        let pos = widgets::caret_at_x(rect, 1.0, field.text(), field.caret(), at.0);
        if extend { field.extend_to(pos); } else { field.place_caret(pos); }
        true
    }

    /// The chat line the give menu wants sent, if it has one.
    ///
    /// **The menu never sends anything itself.** It writes down the
    /// command an operator would have typed and the frame loop puts it
    /// on the wire, so the client has one place that talks to a server
    /// rather than two. See `give_screen`'s module note.
    pub fn take_command(&mut self) -> Option<String> {
        self.give.take_command()
    }

    /// Offers a line the server said in its own name to the give menu.
    ///
    /// Answers whether it was the menu's, in which case the caller must
    /// not also put it in the chat log -- see
    /// [`GiveScreen::take_reply`], and the "Отказы больше не пишутся в
    /// чат" note in the changelog for why a refusal must not go there.
    pub fn take_server_note(&mut self, text: &str) -> bool {
        self.give.take_reply(text)
    }

    /// How many screen pixels an interface unit is: half the window's
    /// height. Told every frame, because a window can be resized under an
    /// open map.
    pub fn set_pixels_per_unit(&mut self, pixels: f32) {
        self.pixels_per_unit = pixels.max(1.0);
    }

    /// Screen pixels an interface unit *of the journal*: a unit of the
    /// window's, grown by [`Journal::set_growth`].
    fn pixels(&self) -> f32 {
        if self.pixels_per_unit > 0.0 {
            self.pixels_per_unit * self.growth()
        } else {
            360.0
        }
    }

    /// How much bigger than authored the journal is drawn on this window.
    ///
    /// **One on a desktop; on a phone, its physical size**
    /// (`widgets::Layout::physical`, with the interface size on top). The
    /// journal used to be laid out against the window and never grown --
    /// "it fills the glass and has nowhere to grow to" -- and that was
    /// right about the page and wrong about everything on it: a page that
    /// fills a phone's glass was filled with rows 30 dp tall and writing
    /// with capitals of 6 dp, the size they were authored at on a monitor
    /// two and a half times as tall in dp. The recipe book was the
    /// "same story" of the complaint.
    ///
    /// So the journal is laid out for a smaller window -- this much
    /// smaller each way -- and the frame grows what it drew by this much
    /// about the middle (`build_into`); every point handed in is divided by
    /// the same number on the way in (`set_cursor`, `touch`). The page
    /// still fills the glass; what is on it is as big as it was authored.
    ///
    /// Rejected: making every row, chip and size of writing on the three
    /// pages ask for the growth. Forty lengths across three files would
    /// each have had to remember, and the first one that did not would be
    /// a button whose press landed beside it.
    pub fn set_growth(&mut self, growth: f32) {
        self.growth = if growth.is_finite() && growth > 0.0 { growth } else { 1.0 };
    }

    /// See [`Journal::set_growth`].
    pub fn growth(&self) -> f32 {
        if self.growth > 0.0 {
            self.growth
        } else {
            1.0
        }
    }

    /// Everything a finger can press on the open page, named, where it is
    /// on the window -- grown as `build_into` grows it. For the tests that
    /// hold a phone's targets to a finger (`ui::phone_size_tests`).
    #[cfg(test)]
    pub fn targets_on_glass(&self, aspect: f32) -> Vec<(String, Rect)> {
        let g = self.growth();
        let grow = |r: Rect| Rect::new(r.x0 * g, r.y0 * g, r.x1 * g, r.y1 * g);
        grown(g, || {
            let aspect = aspect / g;
            let body = body_rect(aspect);
            let shown = self.shown_tabs();
            let mut targets: Vec<(String, Rect)> = HEADERS
                .iter()
                .filter_map(|&header| header_rect(header, &shown, aspect).map(|r| (format!("{header:?}"), grow(r))))
                .collect();
            if self.open == Some(Tab::Recipes) {
                for filter in recipe_book::FILTERS {
                    targets.push((format!("{filter:?}"), grow(recipe_book::filter_rect(filter, body))));
                }
                for next in [false, true] {
                    targets.push((format!("next={next}"), grow(recipe_book::turn_rect(body, next))));
                }
                for place in 0..recipe_book::visible_rows(body) {
                    targets.push((format!("row {place}"), grow(recipe_book::row_rect(place, body))));
                }
            }
            targets
        })
    }

    /// A point on the window, in the journal's own (ungrown) units.
    fn unscaled(&self, at: (f32, f32)) -> (f32, f32) {
        (at.0 / self.growth(), at.1 / self.growth())
    }

    /// Draws whatever tiles the open map wants and does not have, until
    /// `budget` is spent; nothing if the map is not showing. Answers
    /// whether every tile it wants is drawn. See `map_sketch::Sketchbook`.
    pub fn prepare_map(&mut self, player: PlayerMark, aspect: f32, budget: std::time::Duration) -> bool {
        let g = self.growth();
        grown(g, || self.prepare_map_here(player, aspect / g, budget))
    }

    fn prepare_map_here(&mut self, player: PlayerMark, aspect: f32, budget: std::time::Duration) -> bool {
        if self.open != Some(Tab::Map) || self.explored.surveyed() == 0 {
            return true;
        }
        let player = self.placed(player);
        let wanted = map_screen::wanted(&self.map, player, body_rect(aspect), self.pixels());
        self.sketch.prepare(&mut self.explored, &wanted, budget)
    }

    /// What the map has drawn for the card since the last call: array
    /// layer and pixels (`engine::map_paper`).
    pub fn take_map_uploads(&mut self) -> Vec<(u32, Vec<u8>)> {
        self.sketch.take_uploads()
    }

    /// The mouse moved. A held button drags the map.
    ///
    /// Takes the window's shape for the same signature as every other
    /// pointer call on the journal, though a drag needs only the distance.
    pub fn set_cursor(&mut self, at: Option<(f32, f32)>, aspect: f32, player: PlayerMark) {
        let g = self.growth();
        let at = at.map(|at| self.unscaled(at));
        grown(g, || self.set_cursor_here(at, aspect / g, player))
    }

    fn set_cursor_here(&mut self, at: Option<(f32, f32)>, aspect: f32, player: PlayerMark) {
        let player = self.placed(player);
        self.cursor = at;
        let (Some(at), Some(drag)) = (at, self.drag.as_mut()) else {
            return;
        };
        if drag.finger.is_some() {
            return;
        }
        let (dx, dy) = (at.0 - drag.last.0, at.1 - drag.last.1);
        drag.last = at;
        if self.open == Some(Tab::Map) {
            self.map.drag_by(dx, dy, player);
        } else {
            self.point_at_search(at, aspect, true);
        }
    }

    /// The left button went down wherever the cursor is.
    pub fn press(&mut self, aspect: f32, player: PlayerMark) -> Outcome {
        let g = self.growth();
        grown(g, || self.press_here(aspect / g, player))
    }

    fn press_here(&mut self, aspect: f32, player: PlayerMark) -> Outcome {
        let player = self.placed(player);
        let Some(at) = self.cursor else {
            return Outcome::Nothing;
        };
        // **A mouse click beside the page does not shut the journal.** A
        // finger has no other way out (there is no cross, and no Esc key on
        // glass), so a tap there still closes it -- see `touch`. A mouse has
        // Esc and the key that opened the page, and a click that closed the
        // journal also handed the mouse back to the camera: "когда начинаешь
        // жать лкм или пкм мышка захватывается", with the map under the
        // cursor refusing to move. Whatever put that press outside the page
        // on the player's machine, a press that cannot close anything cannot
        // take the mouse away.
        if !panel_rect(aspect).contains(at.0, at.1) {
            return Outcome::Nothing;
        }
        if self.point_at_search(at, aspect, false) {
            self.drag = Some(Drag { finger: None, from: at, last: at, travelled: false, carry: 0.0 });
            return Outcome::Changed;
        }
        let outcome = self.click_at(at, aspect, player);
        if outcome == Outcome::Nothing
            && self.open == Some(Tab::Map)
            && body_rect(aspect).contains(at.0, at.1)
        {
            self.drag = Some(Drag { finger: None, from: at, last: at, travelled: false, carry: 0.0 });
        }
        outcome
    }

    /// The left button came up.
    pub fn release(&mut self) {
        if self.drag.is_some_and(|d| d.finger.is_none()) {
            self.drag = None;
        }
    }

    /// The wheel: zoom on the map, scroll in the book.
    pub fn wheel(&mut self, lines: f32, aspect: f32, player: PlayerMark) {
        let g = self.growth();
        grown(g, || self.wheel_here(lines, aspect / g, player))
    }

    fn wheel_here(&mut self, lines: f32, aspect: f32, player: PlayerMark) {
        let player = self.placed(player);
        let body = body_rect(aspect);
        match self.open {
            Some(Tab::Map) => {
                let about = self.cursor.filter(|(x, y)| body.contains(*x, *y));
                self.map.wheel(lines, about, body, player);
            }
            Some(Tab::Recipes) => {
                // Negative is towards the end of the list -- see the
                // handler in `lib.rs`.
                if lines == 0.0 { return; }
                let rows = if lines < 0.0 { 1 } else { -1 };
                self.book.scroll_by(rows, &self.discovered, body);
            }
            Some(Tab::Give) => {
                let rows = if lines < 0.0 { 1 } else { -1 };
                self.give.scroll_by(rows, body);
            }
            None => {}
        }
    }

    /// One touch event, in interface units.
    pub fn touch(&mut self, id: TouchId, phase: TouchPhase, at: (f32, f32), aspect: f32, player: PlayerMark) -> Outcome {
        let g = self.growth();
        let at = self.unscaled(at);
        grown(g, || self.touch_here(id, phase, at, aspect / g, player))
    }

    fn touch_here(&mut self, id: TouchId, phase: TouchPhase, at: (f32, f32), aspect: f32, player: PlayerMark) -> Outcome {
        let player = self.placed(player);
        match phase {
            TouchPhase::Started => {
                if self.drag.is_none() {
                    self.drag = Some(Drag { finger: Some(id), from: at, last: at, travelled: false, carry: 0.0 });
                    self.cursor = Some(at);
                    return Outcome::Changed;
                }
                // **A second finger on the map pinches; anywhere else it
                // is still ignored.** Only over the map, because that is
                // the one thing on this screen with a scale; and only
                // against a finger, never against a held mouse button,
                // which has no second one to be.
                let held_by_a_finger = self
                    .drag
                    .is_some_and(|d| d.finger.is_some() && d.finger != Some(id));
                if self.open == Some(Tab::Map) && self.second.is_none() && held_by_a_finger {
                    self.second = Some(Second { finger: id, at });
                    // **The first finger has stopped being a press.** A
                    // pinch that began on the `+` button would otherwise
                    // end as a tap on it and zoom a step further than
                    // the player asked, which is the same surprise
                    // `travelled` exists to prevent for a drag.
                    if let Some(drag) = self.drag.as_mut() {
                        drag.travelled = true;
                    }
                    // ...and nothing stays lit under either of them.
                    self.cursor = None;
                }
                Outcome::Changed
            }
            TouchPhase::Moved if self.second.is_some() => self.pinched(id, at, aspect, player),
            TouchPhase::Moved => {
                let Some(drag) = self.drag.as_mut().filter(|d| d.finger == Some(id)) else {
                    return Outcome::Nothing;
                };
                if !drag.travelled && (at.0 - drag.from.0).hypot(at.1 - drag.from.1) > TAP_SLOP {
                    drag.travelled = true;
                    // A finger that has started dragging is not pointing
                    // at a button any more, so nothing stays lit under it.
                    self.cursor = None;
                }
                if !drag.travelled {
                    return Outcome::Nothing;
                }
                let (dx, dy) = (at.0 - drag.last.0, at.1 - drag.last.1);
                drag.last = at;
                match self.open {
                    Some(Tab::Map) => self.map.drag_by(dx, dy, player),
                    // The book turns once on release, unlike a scrolling grid.
                    Some(Tab::Recipes) => {}
                    // The same gesture, against the grid's own row
                    // height: a page dragged by a finger has to move by
                    // what is under the finger, not by what the page
                    // beside it uses.
                    Some(Tab::Give) => {
                        drag.carry += dy;
                        let row = give_screen::cell_height();
                        let rows = (drag.carry / row).trunc();
                        if rows != 0.0 {
                            drag.carry -= rows * row;
                            self.give.scroll_by(rows as i32, body_rect(aspect));
                        }
                    }
                    None => {}
                }
                Outcome::Changed
            }
            TouchPhase::Ended | TouchPhase::Cancelled if self.lifted_a_pinching_finger(id) => {
                Outcome::Nothing
            }
            TouchPhase::Ended => {
                let Some(drag) = self.drag.filter(|d| d.finger == Some(id)) else {
                    return Outcome::Nothing;
                };
                self.drag = None;
                self.cursor = None;
                if self.open == Some(Tab::Recipes) {
                    let (dx, dy) = (at.0 - drag.from.0, at.1 - drag.from.1);
                    let body = body_rect(aspect);
                    if recipe_book::list_rect(body).contains(drag.from.0, drag.from.1)
                        && dy.abs() >= recipe_book::row_height() && dy.abs() > dx.abs()
                    {
                        self.book.scroll_by(if dy > 0.0 { 1 } else { -1 }, &self.discovered, body);
                        return Outcome::Changed;
                    }
                    if dx.hypot(dy) > TAP_SLOP {
                        return Outcome::Changed;
                    }
                }
                if drag.travelled {
                    Outcome::Changed
                } else {
                    self.click_at(at, aspect, player)
                }
            }
            TouchPhase::Cancelled => {
                if self.drag.is_some_and(|d| d.finger == Some(id)) {
                    self.drag = None;
                    self.cursor = None;
                }
                Outcome::Nothing
            }
        }
    }

    /// Both fingers are down and one of them moved.
    ///
    /// The whole gesture is the *change* between one pair of points and
    /// the next, so only the finger that moved is written down and the
    /// pair is read twice around it. A third finger is not part of
    /// anything and is answered with nothing at all -- a palm on the
    /// glass is not a zoom.
    fn pinched(&mut self, id: TouchId, at: (f32, f32), aspect: f32, player: PlayerMark) -> Outcome {
        let (Some(mut drag), Some(mut second)) = (self.drag, self.second) else {
            return Outcome::Nothing;
        };
        let before = Pinch::between(drag.last, second.at);
        if drag.finger == Some(id) {
            drag.last = at;
        } else if second.finger == id {
            second.at = at;
        } else {
            return Outcome::Nothing;
        }
        self.drag = Some(drag);
        self.second = Some(second);
        let after = Pinch::between(drag.last, second.at);
        self.map.pinch(before, after, body_rect(aspect), player);
        Outcome::Changed
    }

    /// One of the two fingers of a pinch has gone.
    ///
    /// Answers whether this lift was that, because the arm above it in
    /// [`Journal::touch`] must not then go on to treat it as a press.
    ///
    /// **The finger that stays keeps the map.** If the one that lifted
    /// was the drag, the other is promoted to it -- from where it
    /// actually is, and already counted as travelled, so the map neither
    /// jumps by the distance between the two thumbs nor reads the second
    /// thumb's lift as a tap on whatever is under it. Letting the drag
    /// die with its finger instead meant a player who lifts one thumb
    /// after a pinch is left holding a map that has stopped answering.
    fn lifted_a_pinching_finger(&mut self, id: TouchId) -> bool {
        let Some(second) = self.second else {
            return false;
        };
        if second.finger == id {
            self.second = None;
            return true;
        }
        if self.drag.is_some_and(|d| d.finger == Some(id)) {
            self.drag = Some(Drag {
                finger: Some(second.finger),
                from: second.at,
                last: second.at,
                travelled: true,
                carry: 0.0,
            });
            self.second = None;
            return true;
        }
        false
    }

    /// A press at a point: a header button, a map button, a filter, a row.
    fn click_at(&mut self, at: (f32, f32), aspect: f32, player: PlayerMark) -> Outcome {
        // Off the page is the way out, exactly as off the pack is. Only a
        // press that stayed a press gets here -- `touch` gives a finger that
        // travelled to the map -- so a drag ending past the edge is a drag.
        if !panel_rect(aspect).contains(at.0, at.1) {
            self.close();
            return Outcome::Closed;
        }
        // A tab that is not drawn is not pressed either, and takes no room:
        // the hit-testing here walks the same row the drawing below lays
        // out, which is the rule the whole interface is held to.
        if let Some(Header::Tab(tab)) = header_at(at, &self.shown_tabs(), aspect) {
            self.turn_to(tab);
            return Outcome::Changed;
        }
        let body = body_rect(aspect);
        let changed = match (self.open, map_screen::control_at(at, body)) {
            (Some(Tab::Map), Some(control)) => {
                self.map.press(control, body, player);
                true
            }
            (Some(Tab::Recipes), _) => self.book.click(at, &self.discovered, body),
            (Some(Tab::Give), _) => self.give.click(at, body),
            _ => false,
        };
        if changed {
            Outcome::Changed
        } else {
            Outcome::Nothing
        }
    }

    /// A fingerprint of what `build_into` would draw.
    ///
    /// The player's position counts only while the map is showing, and
    /// only to a quarter of a block and five degrees: the arrow moving by
    /// less than that is not a picture worth rebuilding the interface for.
    pub fn ui_key(&self, player: PlayerMark, aspect: f32) -> u64 {
        let g = self.growth();
        grown(g, || self.ui_key_here(player, aspect / g))
    }

    fn ui_key_here(&self, player: PlayerMark, aspect: f32) -> u64 {
        use std::hash::{Hash, Hasher};
        let player = self.placed(player);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.open.hash(&mut h);
        // ...and whether the give tab is in the row, or the header would
        // not be redrawn the moment the server answers.
        self.operator.hash(&mut h);
        // ...and which pages the world keeps, for the same reason.
        self.pages.hash(&mut h);
        // ...and whether the book writes its odds as numbers.
        self.book.detailed.hash(&mut h);
        // ...and where the way out goes, which the phone's hint says.
        self.from_pack.hash(&mut h);
        let Some(tab) = self.open else {
            return h.finish();
        };
        let body = body_rect(aspect);
        self.cursor
            .map(|at| (header_at(at, &self.shown_tabs(), aspect), map_screen::control_at(at, body), recipe_book::row_at(at, body), recipe_book::filter_at(at, body)))
            .hash(&mut h);
        // The give page's own three things under the pointer, which
        // nothing above answers: a cell, a section chip, an amount chip.
        // Left out, the menu would not relight under a moving mouse.
        if tab == Tab::Give {
            self.cursor
                .map(|at| (give_screen::cell_at(at, body), give_screen::section_at(at, body), give_screen::amount_at(at, body)))
                .hash(&mut h);
        }
        match tab {
            Tab::Map => {
                self.map.key().hash(&mut h);
                self.explored.revision().hash(&mut h);
                self.sketch.generation().hash(&mut h);
                self.pixels().to_bits().hash(&mut h);
                self.landmarks.bags.hash(&mut h);
                self.landmarks.spawn.hash(&mut h);
                ((player.x * 4.0) as i32, (player.z * 4.0) as i32, (player.yaw.to_degrees() / 5.0) as i32).hash(&mut h);
            }
            Tab::Recipes => {
                self.book.key().hash(&mut h);
                self.cursor.and_then(|(x, y)| [false, true].into_iter()
                    .find(|&next| recipe_book::turn_rect(body, next).contains(x, y))).hash(&mut h);
                self.discovered.kinds().hash(&mut h);
            }
            Tab::Give => self.give.key().hash(&mut h),
        }
        h.finish()
    }

    /// Draws the journal, if it is open.
    #[allow(clippy::too_many_arguments)] // the font, the pictures, the pack, the player, the window, the language, the list
    pub fn build_into(
        &self,
        font: FontAtlas,
        layers: &FaceLayers,
        inventory: &Inventory,
        player: PlayerMark,
        aspect: f32,
        language: Language,
        out: &mut Vec<HotbarVertex>,
    ) {
        // Laid out for the journal's own smaller window and grown back to
        // fill the real one about its middle -- the exact inverse of what
        // `set_cursor` and `touch` divide by. See `set_growth`.
        let g = self.growth();
        let from = out.len();
        grown(g, || self.build_here(font, layers, inventory, player, aspect / g, language, out));
        widgets::scale_about(&mut out[from..], (0.0, 0.0), g);
    }

    #[allow(clippy::too_many_arguments)] // `build_into`'s, for the journal's own window
    fn build_here(
        &self,
        font: FontAtlas,
        layers: &FaceLayers,
        inventory: &Inventory,
        player: PlayerMark,
        aspect: f32,
        language: Language,
        out: &mut Vec<HotbarVertex>,
    ) {
        let player = self.placed(player);
        let Some(tab) = self.open else {
            return;
        };
        let mut p = Painter::onto_themed(font, std::mem::take(out), crate::ui::style::theme(crate::ui::style::Surface::Reading));
        p.scrim(SCRIM);
        let panel = panel_rect(aspect);
        p.panel(panel);

        let shown = self.shown_tabs();
        for header in HEADERS {
            let Header::Tab(this) = header;
            let Some(rect) = header_rect(header, &shown, aspect) else {
                continue;
            };
            let hovered = self.cursor.is_some_and(|(x, y)| rect.contains(x, y));
            let label = language.text(match this {
                Tab::Map => Msg::MapTab,
                Tab::Recipes => Msg::RecipesTab,
                Tab::Give => Msg::GiveTab,
            });
            p.button(rect, label, hovered || this == tab, true);
            if this == tab {
                p.quad(Rect::new(rect.x0 + 0.01, rect.y0 - 0.012, rect.x1 - 0.01, rect.y0 - 0.004), accent());
            }
        }
        // **Where the way out is, said once, on a phone.** A desktop's help
        // line already says `esc`; a phone had nothing in place of the
        // cross, and a way out nobody is told about is a player reaching
        // for the Back gesture and hoping. In the empty right-hand end of
        // the header, level with the tabs, in the quiet ink.
        if widgets::touch_layout() {
            let hint = language.text(if self.from_pack { Msg::JournalBackTouch } else { Msg::JournalCloseTouch });
            let last = shown
                .last()
                .and_then(|&tab| header_rect(Header::Tab(tab), &shown, aspect))
                .unwrap_or(Rect::new(panel.x0, panel.y1, panel.x0, panel.y1));
            let scale = widgets::size::caption();
            let cap = widgets::PIXEL * scale * crate::engine::font::CAP_HEIGHT as f32;
            let x = (panel.x1 - 0.03 - widgets::measure(hint, scale)).max(last.x1 + 0.03);
            p.text(hint, x, last.centre_y() + cap / 2.0, scale, widgets::ink::faded());
        }

        let body = body_rect(aspect);
        let footer_middle = panel.y0 + FOOTER_FRAME + (FOOTER - FOOTER_FRAME) / 2.0;
        let help_scale = widgets::size::note();
        let cap = widgets::PIXEL * help_scale * crate::engine::font::CAP_HEIGHT as f32;
        match tab {
            Tab::Map => {
                map_screen::paint(
                    &mut p,
                    &self.map,
                    &self.explored,
                    &self.sketch,
                    player,
                    &self.landmarks,
                    body,
                    self.cursor,
                    language,
                    self.pixels(),
                );
                let legend_end = map_screen::legend(&mut p, body.x0, footer_middle, language);
                // Right-aligned in what the legend leaves, shrunk and then
                // shortened to it: on a 4:3 window the help line was
                // written over the legend's last name ("cut on a tree").
                let room = (body.x1 - legend_end - 0.03).max(0.0);
                let (help, help_scale) =
                    widgets::fit_line(language.text(by_input(Msg::MapHelp, Msg::MapHelpTouch)), help_scale, room);
                let cap = widgets::PIXEL * help_scale * crate::engine::font::CAP_HEIGHT as f32;
                let width = widgets::measure(&help, help_scale);
                p.text(&help, body.x1 - width, footer_middle + cap / 2.0, help_scale, widgets::ink::faded());
            }
            Tab::Recipes => {
                self.book.paint(&mut p, layers, inventory, &self.discovered, body, self.cursor, language);
                // "tab map" only where there is a map page to turn to: the
                // line was the other place the cut map was still named.
                let keys = if self.reachable(Tab::Map) { Msg::RecipesHelp } else { Msg::RecipesHelpAlone };
                let help = language.text(if widgets::touch_layout() { Msg::RecipesHelpTouch } else { keys });
                let (help, scale) = widgets::fit_line(help, help_scale, body.width() - 0.04);
                p.text(&help, body.x0 + 0.02, footer_middle + cap / 2.0, scale, widgets::ink::faded());
            }
            Tab::Give => {
                self.give.paint(&mut p, layers, body, self.cursor, language);
                let help = language.text(by_input(Msg::GiveHelp, Msg::GiveHelpTouch));
                p.text(help, body.x0 + 0.02, footer_middle + cap / 2.0, help_scale, widgets::ink::faded());
            }
        }
        *out = p.into_vertices();
    }
}

/// Turns from the pack to a page of the journal: what RECIPES and MAP in
/// the pack's title band do, and what the journal's keys do while the pack
/// is open. Answers whether the journal opened.
///
/// **One screen at a time, and the pack is shut rather than left under
/// the page.** Two screens open at once would be two owners of one
/// cursor, and the frame's every arm decides who has a click by asking
/// which one screen is up. What makes the pack come back is
/// [`Journal::from_pack`], not the pack staying open behind the page.
///
/// A page this player does not have (MAP with no map, GIVE for anybody
/// who is not an operator) is refused and the pack stays where it was --
/// the pack never offers one, so this is the key's case, and a key that
/// shut the pack to open nothing would be a key that only closes things.
pub fn open_from_the_pack(journal: &mut Journal, pack: &mut crate::ui::inventory_screen::InventoryScreen, tab: Tab) -> bool {
    if !journal.reachable(tab) {
        return false;
    }
    pack.close();
    journal.turn_to(tab);
    journal.from_pack = true;
    journal.forget_the_fingers();
    true
}

/// The journal has just shut: answers whether the pack it was opened from
/// is open again, which is whether the cursor stays loose. The caller
/// gives the cursor back to the world when it is not.
///
/// The pack comes back on the page it was left on (`InventoryScreen::tab`
/// is kept across a close), with the pointer seeded in the middle as the
/// pack's own key seeds it, so the first click after coming back lands.
/// See [`Journal::from_pack`] for why this is the way back and not the
/// world.
pub fn back_from_the_journal(journal: &mut Journal, pack: &mut crate::ui::inventory_screen::InventoryScreen) -> bool {
    if journal.is_open() || !std::mem::take(&mut journal.from_pack) {
        return false;
    }
    pack.open_at(Some((0.0, 0.0)));
    true
}

const SCRIM: [f32; 4] = crate::ui::widgets::SCRIM;
fn accent() -> [f32; 4] {
    crate::ui::widgets::ink::accent()
}

// ---- no compass ----
//
// **There was a compass on the HUD**, a plate at the top of the view with
// an arrow and the metres to the nearest bag, and it is gone on purpose:
// "убери компас". An arrow that always knows the way turns the walk back
// to a bag into following a pointer, which is a chore with one correct
// answer and not a decision. The way back is the map's now -- the bag is a
// red square on it (`map_screen`), and reading a map means stopping,
// looking at the land and choosing a way, which is the walk this game is
// about. The server still sends the bags (`ServerMessage::Landmarks`),
// because the map is what draws them.
//
// **There is a compass again, and it is not that one.** A water compass
// (`types::BLOCK_WATER_COMPASS`), made from an iron nail and
// held in the hand, draws a needle to *north* -- never to a bag. It says
// which way the top of this map is from where the player stands, which is
// how a map is read; the way is still chosen off the land. Before iron the
// sky says the same thing to a player who looks up (`logic::bearing`).
//
// Nothing to migrate: the compass was never an item, a recipe or a saved
// field on the client -- only a picture of the landmarks the map also
// reads -- so old worlds and profiles load exactly as they did.

#[cfg(test)]
#[path = "journal_tests.rs"]
mod tests;
