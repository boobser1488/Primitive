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
    Rect::new(-edge, -0.97, edge, 0.97)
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
            Tab::Give => self.operator,
            Tab::Map => self.carries_map,
            Tab::Recipes => true,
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
        let wrap = self.explored.wrap();
        let near = self.explored.marks().iter().any(|mark| {
            // East the short way round on a planet: a cairn a stride over the
            // date line is beside the player, not a lap from them.
            let dx = wrap.east_of(f64::from(player.x), f64::from(mark.at.0) + 0.5) as f32;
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
            self.open = Some(tab);
            self.forget_the_fingers();
            true
        }
    }

    pub fn close(&mut self) {
        self.open = None;
        self.forget_the_fingers();
        self.cursor = None;
    }

    /// Which page is showing, if the journal is open.
    ///
    /// For the tests and the scenarios, which assert on which page a press
    /// opened; the frame draws from `self` and never needs to ask.
    #[cfg(test)]
    pub fn page(&self) -> Option<Tab> {
        self.open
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
                self.open = Some(next);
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

    pub fn backspace(&mut self) {
        match self.open {
            Some(Tab::Recipes) => self.book.backspace(),
            Some(Tab::Give) => self.give.backspace(),
            _ => {}
        }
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

    /// The mouse moved. A held button drags the map.
    ///
    /// Takes the window's shape for the same signature as every other
    /// pointer call on the journal, though a drag needs only the distance.
    pub fn set_cursor(&mut self, at: Option<(f32, f32)>, _aspect: f32, player: PlayerMark) {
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
        }
    }

    /// The left button went down wherever the cursor is.
    pub fn press(&mut self, aspect: f32, player: PlayerMark) -> Outcome {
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
                    Some(Tab::Recipes) => {
                        // The list follows the finger: dragging up shows
                        // what is below.
                        drag.carry += dy;
                        let row = recipe_book::row_height();
                        let rows = (drag.carry / row).trunc();
                        if rows != 0.0 {
                            drag.carry -= rows * row;
                            let body = body_rect(aspect);
                            self.book.scroll_by(rows as i32, &self.discovered, body);
                        }
                    }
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
            self.open = Some(tab);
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
        use std::hash::{Hash, Hasher};
        let player = self.placed(player);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.open.hash(&mut h);
        // ...and whether the give tab is in the row, or the header would
        // not be redrawn the moment the server answers.
        self.operator.hash(&mut h);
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
                self.landmarks.bags.hash(&mut h);
                self.landmarks.spawn.hash(&mut h);
                ((player.x * 4.0) as i32, (player.z * 4.0) as i32, (player.yaw.to_degrees() / 5.0) as i32).hash(&mut h);
            }
            Tab::Recipes => {
                self.book.key().hash(&mut h);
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
                map_screen::paint(&mut p, &self.map, &self.explored, player, &self.landmarks, body, self.cursor, language);
                map_screen::legend(&mut p, body.x0, footer_middle, language);
                let help = language.text(by_input(Msg::MapHelp, Msg::MapHelpTouch));
                let width = widgets::measure(help, help_scale);
                p.text(help, body.x1 - width, footer_middle + cap / 2.0, help_scale, widgets::ink::faded());
            }
            Tab::Recipes => {
                self.book.paint(&mut p, layers, inventory, &self.discovered, body, self.cursor, language);
                // "tab map" only where there is a map page to turn to: the
                // line was the other place the cut map was still named.
                let keys = if self.reachable(Tab::Map) { Msg::RecipesHelp } else { Msg::RecipesHelpAlone };
                let help = language.text(by_input(keys, Msg::RecipesHelpTouch));
                p.text(help, body.x0 + 0.02, footer_middle + cap / 2.0, help_scale, widgets::ink::faded());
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
    journal.open = Some(tab);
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

const SCRIM: [f32; 4] = [0.02, 0.02, 0.03, 0.55];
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
mod tests {
    use primitive_shared::trail::{Mark, MarkKind};

    /// A journal whose player is carrying a map, which is what every test
    /// below that opens the map page needs: without one the page does not
    /// exist at all (`Journal::reachable`), which is
    /// `a_player_with_no_map_has_no_map_page`'s business and nobody
    /// else's.
    fn a_journal_with_a_map() -> Journal {
        let mut journal = Journal::new();
        journal.set_carries_map(true);
        journal
    }

    use super::*;

    fn with_bags(bags: &[(i32, i32, i32)]) -> Landmarks {
        Landmarks { spawn: Some((0, 64, 0)), bags: bags.to_vec() }
    }

    /// Every row of tabs a player can be shown: with a map or without, an
    /// operator or not.
    const ROWS: [&[Tab]; 4] = [
        &[Tab::Map, Tab::Recipes, Tab::Give],
        &[Tab::Map, Tab::Recipes],
        &[Tab::Recipes, Tab::Give],
        &[Tab::Recipes],
    ];

    #[test]
    fn every_header_button_is_pressed_where_it_is_drawn() {
        for aspect in [1.0, 16.0 / 9.0, 2712.0 / 1220.0] {
            for shown in ROWS {
                for header in HEADERS {
                    let Header::Tab(tab) = header;
                    let Some(rect) = header_rect(header, shown, aspect) else {
                        assert!(!shown.contains(&tab), "{tab:?} is shown and has no place in {shown:?}");
                        continue;
                    };
                    assert!(shown.contains(&tab), "{tab:?} has a place in a row it is not in: {shown:?}");
                    assert_eq!(header_at((rect.centre_x(), rect.centre_y()), shown, aspect), Some(header), "{shown:?}");
                    assert!(rect.x1 <= panel_rect(aspect).x1, "{header:?} is off the journal at aspect {aspect}");
                    assert!(rect.y0 >= body_rect(aspect).y1, "{header:?} reaches into the page at aspect {aspect}");
                }
            }
        }
    }

    /// "Ты вырезал карту, но место под её кнопку осталось и занимает место."
    /// The map tab is drawn only for a player with a map in the pack, and
    /// the row kept its place anyway: the book's tab began a map's width in
    /// from the edge. Whatever tabs a player has, the first starts at the
    /// edge and each next one a gap after the last -- no hole where a page
    /// they do not have would have been, and nothing pressable in it.
    #[test]
    fn a_page_the_player_does_not_have_leaves_no_gap_in_the_row_of_tabs() {
        let aspect = 16.0 / 9.0;
        for shown in ROWS {
            let rects: Vec<Rect> = shown.iter().map(|&tab| header_rect(Header::Tab(tab), shown, aspect).expect("a shown tab has a place")).collect();
            let edge = panel_rect(aspect).x0 + 0.015;
            assert!((rects[0].x0 - edge).abs() < 1e-6, "{shown:?}: the first tab starts {} in from the edge", rects[0].x0 - edge);
            for pair in rects.windows(2) {
                assert!((pair[1].x0 - pair[0].x1 - 0.015).abs() < 1e-6, "{shown:?}: a gap of {} between two tabs", pair[1].x0 - pair[0].x1);
            }
        }
        // ...and the journal itself, without a map, lays its row that way.
        let journal = Journal::new();
        assert_eq!(journal.shown_tabs(), vec![Tab::Recipes]);
        let book = header_rect(Header::Tab(Tab::Recipes), &journal.shown_tabs(), aspect).expect("the book is always there");
        assert!((book.x0 - (panel_rect(aspect).x0 + 0.015)).abs() < 1e-6, "the book's tab still stands where the map's was");
    }

    #[test]
    fn the_header_is_a_finger_tall_on_a_phone() {
        widgets::as_a_phone(|| {
            for header in HEADERS {
                let rect = header_rect(header, ROWS[0], 2.2).expect("every tab is in the full row");
                assert!(rect.height() >= widgets::FINGER_SIDE - 1e-5, "{header:?}");
            }
        });
    }

    #[test]
    fn tab_reaches_every_page_and_comes_home() {
        // Three pages, one key: a page the keyboard could not turn to
        // would be a page only a mouse could reach.
        let mut journal = a_journal_with_a_map();
        // An operator, because the give page is only theirs to open --
        // see `a_player_who_is_not_an_operator_has_no_give_page`.
        journal.set_operator(true);
        journal.toggle(Tab::Map);
        let mut seen = vec![journal.open];
        for _ in 0..HEADERS.len() {
            journal.switch_tab();
            seen.push(journal.open);
        }
        for header in HEADERS {
            let Header::Tab(tab) = header;
            assert!(seen.contains(&Some(tab)), "{tab:?} cannot be reached with tab");
        }
        assert_eq!(journal.open, Some(Tab::Map), "turning the page all the way round did not come home");
    }

    #[test]
    fn tapping_a_thing_on_the_give_page_leaves_a_command_for_the_frame_loop() {
        // End to end through the screen the player actually touches: the
        // header button, then a cell, then the line that goes on the
        // wire. The client itself hands nothing over -- see
        // `give_screen`'s module note.
        let aspect = 16.0 / 9.0;
        let player = PlayerMark::default();
        let mut journal = a_journal_with_a_map();
        // An operator, because the give page is only theirs to open --
        // see `a_player_who_is_not_an_operator_has_no_give_page`.
        journal.set_operator(true);
        journal.toggle(Tab::Give);
        let body = body_rect(aspect);
        let cell = give_screen::cell_rect(0, body);
        journal.touch(1, TouchPhase::Started, (cell.centre_x(), cell.centre_y()), aspect, player);
        journal.touch(1, TouchPhase::Ended, (cell.centre_x(), cell.centre_y()), aspect, player);
        let command = journal.take_command().expect("a tap on a thing asks for it");
        assert!(command.starts_with("/give "), "{command:?} is not the command an operator would type");
        assert_eq!(journal.take_command(), None, "the same command would have gone twice");
    }

    #[test]
    fn a_refusal_is_taken_out_of_the_chat_and_a_stranger_s_line_is_not() {
        let aspect = 16.0 / 9.0;
        let mut journal = a_journal_with_a_map();
        // An operator, because the give page is only theirs to open --
        // see `a_player_who_is_not_an_operator_has_no_give_page`.
        journal.set_operator(true);
        assert!(!journal.take_server_note("alice joined"), "the journal ate somebody else's line");
        journal.toggle(Tab::Give);
        let body = body_rect(aspect);
        let cell = give_screen::cell_rect(0, body);
        journal.set_cursor(Some((cell.centre_x(), cell.centre_y())), aspect, PlayerMark::default());
        journal.press(aspect, PlayerMark::default());
        assert!(journal.take_command().is_some());
        assert!(journal.take_server_note("'give' is operator-only"), "the refusal would have gone to the chat log");
    }

    #[test]
    fn the_give_page_takes_typing_and_the_map_does_not() {
        let mut journal = a_journal_with_a_map();
        // An operator, because the give page is only theirs to open --
        // see `a_player_who_is_not_an_operator_has_no_give_page`.
        journal.set_operator(true);
        journal.toggle(Tab::Map);
        assert!(!journal.takes_text(), "letters on the map would throw away what is in the hand");
        journal.toggle(Tab::Give);
        assert!(journal.takes_text());
        for c in "stone".chars() {
            journal.type_char(c);
        }
        assert_eq!(journal.give.query(), "stone");
        journal.backspace();
        assert_eq!(journal.give.query(), "ston");
    }

    #[test]
    fn the_key_that_opens_a_tab_also_shuts_it() {
        let mut journal = a_journal_with_a_map();
        assert!(journal.toggle(Tab::Map));
        assert!(journal.toggle(Tab::Recipes), "the other tab shut the journal instead of switching");
        assert!(!journal.toggle(Tab::Recipes));
        assert!(!journal.is_open());
    }

    #[test]
    fn a_shut_journal_draws_nothing() {
        let journal = Journal::new();
        let mut out = Vec::new();
        journal.build_into(
            FontAtlas::for_test(),
            &FaceLayers::empty_for_test(),
            &Inventory::new(),
            PlayerMark::default(),
            16.0 / 9.0,
            Language::English,
            &mut out,
        );
        assert!(out.is_empty());
    }


    // ---- the way in from the pack, and the way back ----

    use crate::ui::inventory_screen::InventoryScreen;

    fn an_open_pack() -> InventoryScreen {
        let mut pack = InventoryScreen::new();
        pack.open_at(Some((0.0, 0.0)));
        pack.set_tab(crate::ui::inventory_screen::Tab::Health);
        pack
    }

    /// **RECIPES from the pack opens the book and every way out goes back
    /// to the pack**, on the page it was left on: Escape (and a phone's
    /// Back, which is Escape), a tap beside the page, and the book's own
    /// key pressed again.
    #[test]
    fn the_book_opened_from_the_pack_goes_back_to_the_pack_by_every_way_out() {
        let aspect = 2400.0 / 1080.0;
        let panel = panel_rect(aspect);
        let beside = ((panel.x1 + aspect) / 2.0, 0.0);
        let player = PlayerMark::default();
        for way in ["escape", "a tap beside the page", "the key again"] {
            let mut journal = Journal::new();
            let mut pack = an_open_pack();
            assert!(open_from_the_pack(&mut journal, &mut pack, Tab::Recipes), "{way}: the book did not open");
            assert!(!pack.open, "{way}: the pack stayed up under the book");
            assert_eq!(journal.page(), Some(Tab::Recipes));
            match way {
                "escape" => journal.close(),
                "a tap beside the page" => {
                    journal.touch(1, TouchPhase::Started, beside, aspect, player);
                    assert_eq!(journal.touch(1, TouchPhase::Ended, beside, aspect, player), Outcome::Closed);
                }
                _ => assert!(!journal.toggle(Tab::Recipes)),
            }
            assert!(back_from_the_journal(&mut journal, &mut pack), "{way}: the way out did not go back to the pack");
            assert!(pack.open, "{way}: the pack is not up again");
            assert_eq!(pack.tab(), crate::ui::inventory_screen::Tab::Health, "{way}: the pack came back on another page");
            // ...once: a second close from the world is the world's.
            assert!(!back_from_the_journal(&mut journal, &mut pack), "{way}: the way back was kept after it was used");
        }
    }

    /// **A journal opened in the world closes to the world**, as M always
    /// did -- including one opened by key after an earlier visit from the
    /// pack, which must not inherit that visit's way back.
    #[test]
    fn a_journal_opened_in_the_world_closes_to_the_world() {
        let mut journal = a_journal_with_a_map();
        let mut pack = an_open_pack();
        open_from_the_pack(&mut journal, &mut pack, Tab::Recipes);
        journal.close();
        assert!(back_from_the_journal(&mut journal, &mut pack));
        pack.close();
        // A visit from the pack that the server ended (the map lost with
        // the body) leaves its flag behind; the next key in the world
        // starts a visit of its own.
        open_from_the_pack(&mut journal, &mut pack, Tab::Map);
        journal.set_carries_map(false);
        journal.set_carries_map(true);
        assert!(journal.toggle(Tab::Map));
        journal.close();
        assert!(!back_from_the_journal(&mut journal, &mut pack), "a key pressed in the world put the pack up on the way out");
        assert!(!pack.open);
    }

    /// **Turning the page keeps the way back**: from the pack's RECIPES to
    /// the map by Tab or by its key, and out -- to the pack.
    #[test]
    fn turning_the_page_of_a_book_opened_from_the_pack_keeps_the_way_back() {
        let mut journal = a_journal_with_a_map();
        let mut pack = an_open_pack();
        open_from_the_pack(&mut journal, &mut pack, Tab::Recipes);
        journal.switch_tab();
        assert_eq!(journal.page(), Some(Tab::Map), "Tab did not turn to the map");
        assert!(journal.returns_to_pack(), "Tab forgot where the visit began");
        assert!(journal.toggle(Tab::Recipes), "the book's key did not turn back to the book");
        assert!(journal.returns_to_pack(), "the book's key forgot where the visit began");
        journal.close();
        assert!(back_from_the_journal(&mut journal, &mut pack));
    }

    /// **MAP without a map is refused and the pack stays up** -- the pack
    /// never offers it then, so this is the key's case; a key that shut the
    /// pack to open nothing would only close things.
    #[test]
    fn the_map_from_the_pack_with_no_map_is_refused_and_the_pack_stays() {
        let mut journal = Journal::new();
        let mut pack = an_open_pack();
        assert!(!open_from_the_pack(&mut journal, &mut pack, Tab::Map));
        assert!(pack.open, "a refused MAP shut the pack");
        assert!(!journal.is_open());
        assert!(open_from_the_pack(&mut journal, &mut pack, Tab::Recipes), "the book needs no map");
    }

    /// **The phone's hint says where the tap goes**: back, for a visit from
    /// the pack; close, for one from the world.
    #[test]
    fn the_phones_way_out_hint_says_back_from_the_pack_and_close_from_the_world() {
        let font = FontAtlas::for_size(32, 1_000);
        let layers = crate::engine::texture::FaceLayers::empty_for_test();
        let aspect = 2400.0 / 1080.0;
        widgets::as_a_phone(|| {
            for (from_pack, want) in [(true, Msg::JournalBackTouch), (false, Msg::JournalCloseTouch)] {
                let mut journal = Journal::new();
                let mut pack = an_open_pack();
                if from_pack {
                    open_from_the_pack(&mut journal, &mut pack, Tab::Recipes);
                } else {
                    journal.toggle(Tab::Recipes);
                }
                let ((), written) = widgets::while_recording_text(|| {
                    let mut out = Vec::new();
                    journal.build_into(font, &layers, &Inventory::new(), PlayerMark::default(), aspect, Language::English, &mut out);
                });
                assert!(
                    written.iter().any(|w| w.text == Language::English.text(want)),
                    "from the pack: {from_pack}, and the hint is not {want:?}",
                );
            }
        });
    }

    #[test]
    fn a_tap_beside_the_page_shuts_the_journal_and_a_drag_that_ends_there_does_not() {
        let aspect = 16.0 / 9.0;
        let panel = panel_rect(aspect);
        let beside = ((panel.x1 + aspect) / 2.0, 0.0);
        let inside = (panel.x1 - 0.3, 0.0);
        let player = PlayerMark::default();

        let mut journal = a_journal_with_a_map();
        journal.toggle(Tab::Map);
        journal.touch(1, TouchPhase::Started, inside, aspect, player);
        journal.touch(1, TouchPhase::Moved, beside, aspect, player);
        assert_ne!(journal.touch(1, TouchPhase::Ended, beside, aspect, player), Outcome::Closed);
        assert!(journal.is_open(), "a drag across the map that ended off the page shut the journal");

        journal.touch(2, TouchPhase::Started, beside, aspect, player);
        assert_eq!(journal.touch(2, TouchPhase::Ended, beside, aspect, player), Outcome::Closed);
        assert!(!journal.is_open());
    }

    /// Two fingers on the map scale it, and neither of them is a press.
    ///
    /// The gesture every phone map has, in the one place on this screen
    /// that had no use for a second finger: `touch` took the first and
    /// dropped the rest on the floor.
    #[test]
    fn two_fingers_spreading_on_the_map_zoom_it_and_press_nothing() {
        let aspect = 2712.0 / 1220.0;
        let player = PlayerMark::default();
        let body = body_rect(aspect);
        let middle = (body.centre_x(), body.centre_y());
        let mut journal = a_journal_with_a_map();
        journal.toggle(Tab::Map);
        let was = journal.map.scale();

        journal.touch(1, TouchPhase::Started, (middle.0 - 0.1, middle.1), aspect, player);
        journal.touch(2, TouchPhase::Started, (middle.0 + 0.1, middle.1), aspect, player);
        journal.touch(1, TouchPhase::Moved, (middle.0 - 0.3, middle.1), aspect, player);
        journal.touch(2, TouchPhase::Moved, (middle.0 + 0.3, middle.1), aspect, player);
        assert!(
            journal.map.scale() > was * 2.0,
            "spreading from 0.2 apart to 0.6 left the scale at {}",
            journal.map.scale(),
        );

        assert_eq!(journal.touch(2, TouchPhase::Ended, (middle.0 + 0.3, middle.1), aspect, player), Outcome::Nothing);
        assert_eq!(journal.touch(1, TouchPhase::Ended, (middle.0 - 0.3, middle.1), aspect, player), Outcome::Changed);
        assert!(journal.is_open(), "a pinch on the map shut the journal");
    }

    /// A pinch that begins on a button does not also press it.
    ///
    /// The `+` button is a finger wide and sits in the corner of the map:
    /// a thumb going down for a pinch lands on it as often as not. If the
    /// lift still counted as a tap, every pinch that started there would
    /// zoom one extra step the player never asked for -- the same
    /// surprise a drag that also pressed what it started on would be.
    #[test]
    fn a_pinch_that_starts_on_the_zoom_button_does_not_also_press_it() {
        let aspect = 2712.0 / 1220.0;
        let player = PlayerMark::default();
        let body = body_rect(aspect);
        let plus = map_screen::control_rect(map_screen::Control::ZoomIn, body);
        let on_the_button = (plus.centre_x(), plus.centre_y());
        let mut journal = a_journal_with_a_map();
        journal.toggle(Tab::Map);

        journal.touch(1, TouchPhase::Started, on_the_button, aspect, player);
        journal.touch(2, TouchPhase::Started, (body.centre_x(), body.centre_y()), aspect, player);
        journal.touch(2, TouchPhase::Moved, (body.centre_x() + 0.2, body.centre_y()), aspect, player);
        let before_the_lift = journal.map.scale();
        journal.touch(1, TouchPhase::Ended, on_the_button, aspect, player);
        journal.touch(2, TouchPhase::Ended, (body.centre_x() + 0.2, body.centre_y()), aspect, player);
        assert!(
            (journal.map.scale() - before_the_lift).abs() < 1e-6,
            "the lift pressed the + button: the scale went from {before_the_lift} to {}",
            journal.map.scale(),
        );
    }

    /// One thumb up after a pinch, and the map is still under the other.
    ///
    /// **The lift that ends a pinch is not the end of the gesture.** A
    /// hand that has finished scaling keeps dragging with whichever
    /// finger is still down; letting the drag die with the finger that
    /// happened to be first left the player holding a map that had
    /// stopped answering until they lifted and touched it again.
    #[test]
    fn lifting_one_finger_of_a_pinch_leaves_the_other_dragging_the_map() {
        let aspect = 2712.0 / 1220.0;
        let player = PlayerMark::default();
        let body = body_rect(aspect);
        let middle = (body.centre_x(), body.centre_y());
        let mut journal = a_journal_with_a_map();
        journal.toggle(Tab::Map);

        journal.touch(1, TouchPhase::Started, (middle.0 - 0.1, middle.1), aspect, player);
        journal.touch(2, TouchPhase::Started, (middle.0 + 0.1, middle.1), aspect, player);
        // The first finger goes; the second is still on the glass.
        journal.touch(1, TouchPhase::Ended, (middle.0 - 0.1, middle.1), aspect, player);
        let before = journal.map.centre(player);
        journal.touch(2, TouchPhase::Moved, (middle.0 + 0.4, middle.1), aspect, player);
        let after = journal.map.centre(player);
        assert!(
            (after.0 - before.0).abs() > 1.0,
            "the remaining finger dragged the map from {before:?} to {after:?}",
        );
    }

    /// The recipe page has nothing to scale, so a second finger there is
    /// still ignored -- and in particular does not scroll the list twice.
    #[test]
    fn a_second_finger_on_the_recipe_page_is_still_nothing_at_all() {
        let aspect = 2712.0 / 1220.0;
        let player = PlayerMark::default();
        let body = body_rect(aspect);
        let middle = (body.centre_x(), body.centre_y());
        let mut journal = a_journal_with_a_map();
        journal.toggle(Tab::Recipes);
        journal.touch(1, TouchPhase::Started, middle, aspect, player);
        journal.touch(2, TouchPhase::Started, (middle.0 + 0.2, middle.1), aspect, player);
        assert!(journal.second.is_none(), "the book took a second finger");
        assert_eq!(
            journal.touch(2, TouchPhase::Moved, (middle.0 + 0.6, middle.1), aspect, player),
            Outcome::Nothing,
            "a second finger moved the book",
        );
    }

    #[test]
    fn a_mouse_click_beside_the_page_leaves_the_journal_open_and_the_mouse_free() {
        let aspect = 16.0 / 9.0;
        let panel = panel_rect(aspect);
        let player = PlayerMark::default();
        let mut journal = a_journal_with_a_map();
        journal.toggle(Tab::Map);
        journal.set_cursor(Some(((panel.x1 + aspect) / 2.0, 0.5)), aspect, player);
        assert_eq!(journal.press(aspect, player), Outcome::Nothing);
        assert!(journal.is_open(), "a click beside the map shut the journal and took the mouse");
    }

    #[test]
    fn a_phone_has_a_finger_of_glass_beside_the_journal_to_shut_it_with() {
        // With the cross gone this is the only way out a thumb has, so it
        // has to be a thumb wide on every shape a phone is held at.
        widgets::as_a_phone(|| {
            for aspect in [16.0f32 / 9.0, 2712.0 / 1220.0, 20.0 / 9.0] {
                let panel = panel_rect(aspect);
                let room = aspect - panel.x1;
                assert!(
                    room >= widgets::FINGER_SIDE - 1e-5,
                    "at {aspect:.2} the glass beside the journal is {room:.3}, under a finger of {:.3}",
                    widgets::FINGER_SIDE,
                );
                let beside = (aspect - room / 2.0, -0.4);
                let player = PlayerMark::default();
                let mut journal = a_journal_with_a_map();
                journal.toggle(Tab::Map);
                journal.touch(4, TouchPhase::Started, beside, aspect, player);
                assert_eq!(
                    journal.touch(4, TouchPhase::Ended, beside, aspect, player),
                    Outcome::Closed,
                    "at {aspect:.2} a tap in the middle of that glass did not shut it",
                );
            }
        });
    }

    #[test]
    fn a_finger_dragged_across_the_map_moves_the_map() {
        let aspect = 16.0 / 9.0;
        let body = body_rect(aspect);
        let player = PlayerMark::default();
        let mut journal = a_journal_with_a_map();
        journal.toggle(Tab::Map);
        let start = (body.centre_x() - 0.5, body.centre_y());
        journal.touch(7, TouchPhase::Started, start, aspect, player);
        journal.touch(7, TouchPhase::Moved, (start.0 + 0.4, start.1), aspect, player);
        journal.touch(7, TouchPhase::Ended, (start.0 + 0.4, start.1), aspect, player);
        assert!(!journal.map.is_following(), "the map stayed on the player through a drag");
        let (cx, _) = journal.map.centre(player);
        assert!(cx < 0.0, "dragging right moved the land left: centre {cx}");
    }

    #[test]
    fn letters_are_a_search_only_in_the_book() {
        let mut journal = a_journal_with_a_map();
        journal.toggle(Tab::Map);
        journal.type_char('m');
        journal.toggle(Tab::Recipes);
        assert_eq!(journal.book.query(), "", "a letter typed on the map searched the book");
        journal.type_char('a');
        journal.type_char('x');
        journal.backspace();
        assert_eq!(journal.book.query(), "a");
    }

    /// **A veteran is not told to pick up a stone while their list is in
    /// the post.** An empty `Discovered` is both "this player has held
    /// nothing" and "the server has not said yet", and only the flag tells
    /// the two apart -- without it, every returning player would get the
    /// first evening's prompt for as long as the join took.
    #[test]
    fn the_first_minute_line_waits_until_the_server_has_said_what_was_held() {
        use primitive_shared::discovery::Discovered;
        use primitive_shared::types::{BLOCK_FIBER, BLOCK_FLINT_FLAKE, BLOCK_PEBBLE};

        let empty = Inventory::new();
        let mut journal = a_journal_with_a_map();
        assert!(!journal.first_minute(&empty), "prompted before the server had said anything");
        journal.set_discovered(Discovered::new());
        assert!(journal.first_minute(&empty), "a new player was told nothing");
        journal.set_discovered(Discovered::from_kinds([BLOCK_FIBER, BLOCK_FLINT_FLAKE, BLOCK_PEBBLE]));
        assert!(!journal.first_minute(&empty), "a knapper was still being prompted");
        // ...and leaving the world puts it back to knowing nothing, so the
        // next world's list is waited for too rather than inherited.
        journal.end_session();
        assert!(!journal.first_minute(&empty));
    }

    /// **The second condition, which the old rule did not have.** A
    /// player can have an empty list and a full pack -- handed a stack on
    /// a fresh server, a snapshot ahead of the knowledge message -- and
    /// telling somebody holding forty cobblestone that there are stones
    /// on the ground is the prompt at its most ridiculous.
    #[test]
    fn a_player_with_something_in_the_pack_is_never_told_about_stones() {
        use primitive_shared::discovery::Discovered;
        let mut journal = a_journal_with_a_map();
        journal.set_discovered(Discovered::new());
        let mut carrying = Inventory::new();
        carrying.put_in_slot(0, primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_COBBLESTONE, 40));
        assert!(!journal.first_minute(&carrying));
        assert!(journal.first_minute(&Inventory::new()), "an empty pack stopped counting");
    }

    #[test]
    fn leaving_a_world_forgets_its_map_and_its_book() {
        let mut journal = a_journal_with_a_map();
        journal.discovered.note(primitive_shared::types::BLOCK_LOG);
        journal.landmarks = with_bags(&[(1, 2, 3)]);
        journal.explored.insert(
            primitive_shared::types::ChunkPos::new(0, 0),
            crate::logic::map::Tile::uniform(crate::logic::map::Ground::Grass, 64),
        );
        journal.toggle(Tab::Map);
        journal.end_session();
        assert!(journal.discovered.is_empty() && journal.landmarks.bags.is_empty());
        assert_eq!(journal.explored.surveyed(), 0);
        assert!(!journal.is_open());
    }

    #[test]
    fn a_shut_journal_with_bags_out_there_puts_nothing_on_the_view() {
        // **The compass is gone.** It was the one thing this module drew
        // with the journal shut, and only while a bag was out there -- so
        // that is the case asked about: bags remembered, the journal shut,
        // and not one vertex on the screen. The bags are still the map's.
        let mut journal = a_journal_with_a_map();
        journal.landmarks = with_bags(&[(50, 60, 50), (-400, 64, 12)]);
        let mut out = Vec::new();
        journal.build_into(
            FontAtlas::for_test(),
            &FaceLayers::empty_for_test(),
            &Inventory::new(),
            PlayerMark { x: 0.0, z: 0.0, yaw: 0.3, known: true },
            16.0 / 9.0,
            Language::Russian,
            &mut out,
        );
        assert!(out.is_empty(), "a shut journal drew {} vertices over the world", out.len());
        assert_eq!(journal.landmarks.bags.len(), 2, "the map lost the bags it marks");
    }

    /// **"Сделай возможность открывать это меню только если у игрока есть
    /// операторские права".** The give page is `/give` with a screen in
    /// front of it, and `/give` is the operator's. It used to open for
    /// anybody and then say it was refusing them, which is a menu a player
    /// reads as broken rather than as forbidden.
    #[test]
    fn a_player_who_is_not_an_operator_has_no_give_page() {
        const ASPECT: f32 = 16.0 / 9.0;
        let mut journal = a_journal_with_a_map();
        // The key.
        journal.toggle(Tab::Give);
        assert_ne!(journal.open, Some(Tab::Give), "the give key opened a page this player may not use");
        // The tab, pressed exactly where it would have been drawn.
        journal.toggle(Tab::Map);
        // Where it stands for an operator, which is the only place it is
        // ever drawn.
        let tab = header_rect(Header::Tab(Tab::Give), ROWS[0], ASPECT).expect("the full row has the give tab");
        journal.click_at((tab.centre_x(), tab.centre_y()), ASPECT, PlayerMark::default());
        assert_eq!(journal.open, Some(Tab::Map), "the give tab is not drawn, and it was pressed anyway");
        // ...and the key that turns the page does not stop on it.
        journal.open = Some(Tab::Recipes);
        journal.switch_tab();
        assert_eq!(journal.open, Some(Tab::Map), "Tab landed on a page that is not there");
    }

    #[test]
    fn a_player_with_no_map_has_no_map_page_and_one_who_loses_it_is_not_left_looking_at_it() {
        // "Мини-карты на экране нет и не будет -- карта открывается как
        // вещь." The page is the hide, and a player without one has
        // neither: the key does nothing, exactly as the give key does
        // nothing for somebody who is not an operator.
        const ASPECT: f32 = 16.0 / 9.0;
        let mut journal = Journal::new();
        journal.toggle(Tab::Map);
        assert_eq!(journal.open, None, "the map key opened a map this player is not carrying");
        // ...and the key that turns the page does not stop on it either.
        journal.toggle(Tab::Recipes);
        journal.switch_tab();
        assert_eq!(journal.open, Some(Tab::Recipes), "Tab landed on a page that is not there");

        // The hide arrives, and so does the page.
        journal.set_carries_map(true);
        journal.toggle(Tab::Map);
        assert_eq!(journal.open, Some(Tab::Map));
        // ...and it goes with the body: the server says the pack is empty
        // and the screen follows, rather than leaving a map open on a map
        // that is lying in a rucksack forty blocks back.
        journal.set_carries_map(false);
        assert_eq!(journal.open, None, "a player who lost their map went on reading it");
        let _ = ASPECT;
    }

    #[test]
    fn there_is_no_you_are_here_until_the_player_has_a_mark_of_their_own_in_sight() {
        // The decision the marks exist to create. Nothing on the paper
        // says where you are standing; a cairn of your own does, while you
        // are near enough to see it. See `FIX_RANGE`.
        let mut journal = a_journal_with_a_map();
        let standing = PlayerMark { x: 400.0, z: -250.0, yaw: 0.5, known: true };

        // No marks at all: the map does not know, and it opens on the
        // spawn rather than on the player.
        journal.landmarks = Landmarks { spawn: Some((8, 70, 8)), bags: Vec::new() };
        let lost = journal.placed(standing);
        assert!(!lost.known, "the map said where the player was with nothing written down");
        assert_eq!((lost.x, lost.z), (8.5, 8.5), "an unplaced map did not open on the spawn");

        // A cairn of their own, close by: now they know.
        journal.explored.pretend_walked(vec![Mark {
            at: (404, 70, -248),
            kind: MarkKind::Cairn,
            name: "the ford".into(),
        }]);
        let found = journal.placed(standing);
        assert!(found.known, "standing at their own cairn, the player still did not know where they were");
        assert_eq!((found.x, found.z), (standing.x, standing.z));

        // ...and a morning's walk past it, they do not -- but the map now
        // opens on the last thing they wrote down rather than on the spawn.
        let far = PlayerMark { x: 400.0 + FIX_RANGE * 3.0, ..standing };
        let away = journal.placed(far);
        assert!(!away.known, "the cairn placed the player from the other side of the valley");
        assert_eq!((away.x, away.z), (404.5, -247.5), "the map did not open on the last mark");
    }

    #[test]
    fn the_give_page_is_there_for_an_operator_and_goes_when_the_server_takes_it_back() {
        const ASPECT: f32 = 16.0 / 9.0;
        let mut journal = a_journal_with_a_map();
        journal.set_operator(true);
        journal.toggle(Tab::Give);
        assert_eq!(journal.open, Some(Tab::Give), "an operator was refused their own menu");
        journal.open = Some(Tab::Recipes);
        journal.switch_tab();
        assert_eq!(journal.open, Some(Tab::Give), "Tab skipped the page an operator has");
        journal.open = Some(Tab::Give);
        // Demoted with the page open: the server is the authority in both
        // directions, and a player left looking at a menu that will now
        // refuse them is the state this whole change is about.
        journal.set_operator(false);
        assert_eq!(journal.open, Some(Tab::Map), "a demoted player was left on the give page");
        // Where it stands for an operator, which is the only place it is
        // ever drawn.
        let tab = header_rect(Header::Tab(Tab::Give), ROWS[0], ASPECT).expect("the full row has the give tab");
        journal.click_at((tab.centre_x(), tab.centre_y()), ASPECT, PlayerMark::default());
        assert_eq!(journal.open, Some(Tab::Map));
    }
}
