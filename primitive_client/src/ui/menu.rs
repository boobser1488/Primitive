//! The menus: main screen, server list, the add/edit form, connection
//! progress, and the in-game pause screen.
//!
//! This module owns the *model* and the *layout*. It knows nothing about
//! sockets or windows: `update` turns a click or a keypress into an
//! [`Action`], and `main.rs` decides what an action means. That split is
//! what lets the whole thing be tested without a GPU or a server.
//!
//! ## Servers are editable in the game
//!
//! The list previously lived only in `servers.toml`, so adding a server
//! meant quitting, finding a file, editing TOML by hand and starting
//! again -- and a typo in it silently reverted the whole list to the
//! default. Now the list is edited on screen and written back on every
//! change, and the file is a persistence format rather than a user
//! interface.
//!
//! ## Everything is clickable and everything has a key
//!
//! Both, always. Mouse because a menu you have to read a legend to
//! operate is not a menu; keys because the player's hand is already on
//! the keyboard between sessions and because Enter/Escape is how the
//! shortest paths through this screen should feel.

use serde::{Deserialize, Serialize};

use crate::logic::menu_scene::Place;
use crate::settings::ClientSettings;
use crate::ui::field::{Motion, TextField};
use crate::ui::widgets::{self, Painter, Rect};
use crate::logic::worlds::{self, Worlds};
use crate::ui::lang::{Language, Msg};
use primitive_shared::meadow::Density;
use primitive_shared::upheaval::Frequency;
use primitive_shared::worldgen::making::Stage;
use primitive_shared::worldgen::{Edition, PlanetSize, Preset, Scale, Zone};


/// How dark the world behind a menu is pushed.
///
/// Nearly opaque: a menu is what you look at *instead of* the world, and
/// a legible list matters more than a glimpse of the sky behind it.
// Charcoal, not the old blue-black: the menu's ground is the
// panel's own warm near-black (`Theme::CHARCOAL`), so a panel on it
// reads as the same material a step up rather than as a second program.
const MENU_SCRIM: [f32; 4] = [0.0048, 0.0044, 0.0040, 0.88];

/// How bright the menu's own world actually gets, as a luminance, and
/// how hard the interface has to push it back.
///
/// **Measured, not guessed, and measured twice because there are two
/// answers.** `the_menu_backdrop_through_the_real_shader` -- the GPU
/// tool at the bottom of `engine::renderer` -- builds each of the four
/// places, renders it from the menu's own camera through the real
/// shaders, and prints the luminance the frame reaches at four
/// percentiles, converted out of sRGB into the linear light the
/// interface's own colours are written in. See `widgets::contrast` for
/// why that conversion is the difference between a number and a wrong
/// number.
///
/// Across three worlds, the three outdoor places all landed within a
/// few hundredths of each other -- 0.51 to 0.573 at the ninety-ninth
/// percentile, because what is bright in all three is the same sunset
/// sky. Underground the same measurement is 0.006 to 0.033: there is no
/// sky in it. So there are two figures here rather than four, and they
/// are the two things a backdrop can be: outdoors, or not.
///
/// Why a percentile and not the maximum. Outdoors the top hundredth of
/// the frame is the sun's own disc, which reaches 1.0; underground it
/// is a shaft of daylight where the cave breaks the surface. Sized to
/// *those*, the veil is 91% opaque and the scene is gone -- which is
/// the tiled wallpaper this replaced, arrived at by a longer road. Text
/// that lands on the sun's disc comes to 3.3:1, which is the large-text
/// floor rather than the body one; it is also exactly what the plain
/// backdrop has always done, because the sky pass draws that same sun
/// behind the menu with `MENU_SCRIM` over it.
///
/// Only the test measures; nothing in the game asks at run time, so it
/// is not compiled into the game. It stays here rather than in the test
/// module because it is what the veils below are *derived from*, and
/// anybody changing one should meet it on the way past. Same
/// arrangement, for the same reason, as `widgets::contrast`.
#[cfg(test)]
const SCENE_HIGHLIGHT_OUTDOORS: f32 = 0.58;
#[cfg(test)]
const SCENE_HIGHLIGHT_UNDERGROUND: f32 = 0.04;

/// How dark a shore, a wood or a meadow behind the menus is pushed.
///
/// The alpha is the smallest hundredth that puts `TEXT_DIM` over
/// `SCENE_HIGHLIGHT_OUTDOORS` at the 4.5:1 body-text floor. Both halves
/// of that -- that it is enough, and that it is not more than enough --
/// are checked by `every_word_over_the_menu_scene_is_readable_at_its_worst`.
const VEIL_OUTDOORS: [f32; 4] = [0.0048, 0.0044, 0.0040, 0.88];

/// ...and a cave.
///
/// **Not a legibility figure, and this is the one veil that is not.**
/// A cave measures at a hundredth of a sunset, so the body-text floor
/// is met with no veil at all -- and the same 0.85 that a shore needs
/// would turn the one place with no sky in it into a black rectangle,
/// which is a menu with the feature switched off wearing the cost of
/// having it on. What this alpha is for is the interface: enough
/// separation that the dark panels read as panels standing in front of
/// rock rather than as holes in it.
const VEIL_UNDERGROUND: [f32; 4] = [0.0048, 0.0044, 0.0040, 0.35];

/// Which of the two a place gets.
const fn veil_for(place: Place) -> [f32; 4] {
    match place {
        Place::Cave => VEIL_UNDERGROUND,
        _ => VEIL_OUTDOORS,
    }
}

/// What the finger has hold of on the arrangement screen.
///
/// The stick is not one of the buttons -- it is a different thing with a
/// different shape -- and an index that sometimes meant the stick and
/// sometimes a button is the kind of thing that goes wrong quietly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ControlUnderHand {
    Stick,
    Button(usize),
    /// The gauges' panel, which is not a control and is arranged like one:
    /// `settings::TouchLayout::gauges`.
    Gauges,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerEntry {
    pub name: String,
    pub address: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerList {
    pub servers: Vec<ServerEntry>,
}

const SERVERS_PATH: &str = "servers.toml";

impl ServerList {
    pub fn load_or_default(fallback_address: &str) -> Self {
        match std::fs::read_to_string(SERVERS_PATH) {
            Ok(text) => match toml::from_str::<Self>(&text) {
                Ok(list) => {
                    println!("loaded {SERVERS_PATH} ({} server(s))", list.servers.len());
                    list
                }
                Err(e) => {
                    eprintln!("{SERVERS_PATH} is invalid ({e}); using the configured address");
                    Self::single(fallback_address)
                }
            },
            Err(_) => {
                let list = Self::single(fallback_address);
                list.save();
                list
            }
        }
    }

    fn single(address: &str) -> Self {
        Self {
            servers: vec![ServerEntry {
                name: "Local server".to_string(),
                address: address.to_string(),
            }],
        }
    }

    /// Writes the list back. Called after every edit -- there is no
    /// "save" step for the player to forget.
    pub fn save(&self) {
        match toml::to_string_pretty(self) {
            Ok(text) => {
                if let Err(e) = std::fs::write(SERVERS_PATH, text) {
                    eprintln!("could not write {SERVERS_PATH}: {e}");
                }
            }
            Err(e) => eprintln!("could not serialise the server list: {e}"),
        }
    }
}

/// What the client knows about what is extending the server it is on.
///
/// **Three states rather than an `Option<ExtensionList>`**, because the
/// two empty ones are not the same thing and a screen that could not
/// tell them apart would be wrong about the commonest case. A list that
/// has not arrived yet and a server running nothing look identical as
/// data and read as opposite answers: "wait a moment" against "there is
/// nothing here". The screen prints a different sentence for each.
///
/// Reset to [`Extensions::Unasked`] on every connection, so the list a
/// player is shown is always the list of the server they are on -- see
/// `Menu::forget_extensions`.
/// No `PartialEq`: nothing compares two of these, and the list inside
/// one carries a mod's own prose, which has no business being compared
/// for equality anywhere.
#[derive(Debug, Clone, Default)]
pub enum Extensions {
    /// Never asked on this connection.
    #[default]
    Unasked,
    /// The question went out and the answer has not come back.
    Waiting,
    /// What the server said.
    Known(primitive_shared::protocol::ExtensionList),
}

impl Extensions {
    /// The rows to draw, which is nothing at all unless an answer has
    /// arrived.
    fn items(&self) -> &[primitive_shared::protocol::ExtensionInfo] {
        match self {
            Extensions::Known(list) => &list.items,
            _ => &[],
        }
    }
}

/// Which screen the player is on.
#[derive(Debug, Clone, PartialEq)]
pub enum Screen {
    Main,
    /// Singleplayer worlds.
    Worlds,
    /// The new-world form: name and seed.
    CreatingWorld,
    /// The one-field form that gives a world a new name.
    ///
    /// **Its own screen rather than an edit in the row**, which was the
    /// other candidate. A row that turns into a field is a row whose
    /// height, hit test and scrolling all have two answers, on the one
    /// list in the game a phone scrolls with a thumb -- and the field
    /// would then be under the finger that opened it. A screen with one
    /// box on it is the same arrangement the new-world form already has,
    /// and the player has seen it.
    ///
    /// The index is carried in the screen rather than remembered in a
    /// field, for `Confirm`'s reason: it is impossible to arrive here and
    /// rename a world other than the one that was asked about.
    RenamingWorld(usize),
    /// The first launch's question: what the player is called.
    ///
    /// **Before the main menu, and once.** The name was a settings row
    /// with `player` in it, and a player who never opened the settings
    /// walked onto a server as `player` beside two others of the same
    /// name. A screen with one box on it, shaped like `RenamingWorld`,
    /// because that is the form a phone already knows how to type into
    /// (`accepts_text`, the field boxes the keyboard is raised for).
    /// There is no way past it but a name: Escape and Back do nothing
    /// here, since "skip" would be the `player` it exists to replace.
    ChoosingName,
    Servers,
    /// The add/edit server form. `Some(index)` edits an existing entry.
    Editing(Option<usize>),
    /// Everything the game can change without a text editor.
    Settings,
    /// Where the thumb controls are arranged, by moving them.
    ///
    /// Its own screen rather than more rows on Settings, and for a
    /// sharper reason than the key bindings have: this one is not a
    /// list at all. What it shows is the controls themselves, at the
    /// size and in the place they will actually be, and the whole
    /// screen is the thing being edited.
    ///
    /// Offered only where there are thumb controls to arrange, which is
    /// exactly where the key bindings are no use -- the two swap places
    /// in the settings footer.
    TouchControls,
    /// The list a new button of the player's own is given its binding
    /// from, reached by `+ BUTTON` on [`Screen::TouchControls`].
    ///
    /// **A list of the bindings by name, not "press the key"**, which is
    /// how the controls screen rebinds: this screen exists for a phone, and
    /// a phone has no keyboard to press the key on. Named as the controls
    /// screen names them, with the key each is on now beside it, so the
    /// player chooses what the button *does*.
    PickTouchKey,
    /// Key bindings. Its own screen rather than more rows on Settings:
    /// eleven actions is already as long as that list, and rebinding
    /// swallows the next keypress, which the rest of the screen must
    /// not do.
    Controls,
    /// Who made what.
    Credits,
    /// What is extending the server this world is on: scripted plugins
    /// and native mods together, with what each one says about itself.
    ///
    /// **Reachable from the pause screen and from nowhere else**, and
    /// that is the whole of the placement argument. The list is a fact
    /// about a *server*, and the main menu is the part of the game with
    /// no server behind it -- an entry there would open a screen whose
    /// only honest content is "ask again once you are somewhere".
    Extensions,
    /// A yes/no gate in front of something irreversible.
    ///
    /// The confirmed action is carried in the screen rather than
    /// remembered in a field, so it is impossible to arrive here and
    /// confirm something other than what was asked about.
    Confirm {
        /// What is being asked, as a message rather than a string, so
        /// the screen re-renders in whatever language is current when
        /// it is *drawn* rather than when it was opened.
        question: Msg,
        detail: String,
        confirm_label: Msg,
        action: Box<Action>,
    },
    Connecting {
        label: String,
    },
    Failed {
        label: String,
        reason: String,
    },
    /// Shown over the world, so it deliberately doesn't cover it.
    Paused,
    /// A window the server opened -- at the door, before the world, or in
    /// it. Drawn by `ui::server_form` in a frame no game screen has.
    ServerForm,
    /// The server asked for its own password and none (or the wrong one)
    /// was given: one box, and the choice of using it once or keeping it.
    /// The index is the server list's, carried for `Confirm`'s reason.
    ServerPassword { index: usize, wrong: bool },
    /// The server at this address showed a different key from the one
    /// remembered -- see `net::trust`. Both fingerprints, and a yes that
    /// has to be pressed on purpose.
    KeyChanged { index: usize, remembered: String, offered: String },
    /// The planet a world was just made on, from orbit: where to land.
    /// What it shows is `Menu::orbit`, made with the world by `main.rs`.
    ///
    /// **After the form, not a row on it.** The planet cannot be looked at
    /// until its seed, size and type are chosen, and a form that redrew a
    /// globe every time the seed box took a digit would be reading a planet
    /// per keystroke on a phone.
    Orbit,
}

/// Columns `from..=to` of a row of `count` equal parts laid across
/// `span`, with `gap` between neighbours: how a form row is shared by two
/// controls, or by a field and its RANDOM button, so the parts' outer
/// edges are the row's. The buttons under a screen are not cut this way
/// any more -- they stand on the frame's bar (`Frame`).
fn columns(span: (f32, f32), count: usize, gap: f32, from: usize, to: usize) -> (f32, f32) {
    let count = count.max(1) as f32;
    let width = ((span.1 - span.0) - gap * (count - 1.0)) / count;
    (
        span.0 + from as f32 * (width + gap),
        span.0 + to as f32 * (width + gap) + width,
    )
}

// ---- the frame every full-screen menu is laid into ----
//
// **The owner's three rules, as one piece of arithmetic.** "Sizes from
// three or four fixed values: one button height in the whole game, the
// buttons of one column the same width, gaps a multiple of one step";
// "the screen's title always in one place"; "the actions -- Create,
// Cancel, Back -- always at the bottom right, in one order". Every menu
// screen used to lay itself out from a title height of its own (0.42 on
// the delete question, 0.62 on a failed connection, 0.74 on a form, 0.86
// on the server list) with its buttons under its panel in columns cut
// from that panel, a BACK on a row of its own in the middle of one, a
// DONE centred under another. Each was reasonable alone; screen to screen
// nothing was where it had been, which is what "тупое расположение" was
// about.
//
// [`Frame`] is the answer: the title's capitals at [`TITLE_TOP`], the
// action bar on [`BAR_FLOOR`] with its buttons right-aligned in the order
// given -- the action the screen is for first, the way out last, in the
// corner -- every one of them [`button_height`] tall and as wide as the
// widest word on that bar, the help line or the notice on the same row at
// the left, and the body between the two, everything aligned to the
// frame's two edges. Gaps are [`STEP`]s.
//
// Rejected:
//
// * **A frame per screen kind** (forms, lists, dialogs). Three frames is
//   three places for the title and three corners for BACK, which is the
//   complaint again in a tidier file.
// * **The actions centred under the panel**, which is what the forms did.
//   Centred is where one button looks right; with two it is a pair whose
//   order a player has to read, and with six (the world list) it was two
//   rows of three with BACK in the middle of the lower one.
// * **One button width for the whole game.** A word that fits a desktop's
//   bar is wider than a phone's finger-wide button; the rule kept is one
//   width *per bar*, which is what the eye compares.

/// One step: every gap and pad of a menu screen is a whole number of
/// these, grown with the interface (`Layout::at`).
const STEP: f32 = 0.02;

/// Where every screen's name stands -- the top of its capitals -- on
/// every screen, at every size. Not grown: a title is read once and
/// never pressed, and the band under it is what the size setting is for.
const TITLE_TOP: f32 = 0.92;

/// The floor of the action bar: three steps' air under it at the bottom
/// of the glass. On a phone a form's bar is under the keyboard while it
/// is up, as the buttons under a form always were: the keyboard goes
/// down with BACK, and a form whose six rows have to stand over the
/// keys has no room left for a bar beside them.
const BAR_FLOOR: f32 = -0.94;

/// The one height every menu button has: a tenth of the glass at a
/// desktop's size, grown with the setting up to a fifth of it, never
/// under a finger.
///
/// **Capped, because the bar and the title are what a screen cannot give
/// up.** At size four an uncapped button was two fifths of the glass, the
/// bar and its help line took most of a phone, and the settings' rows
/// were squeezed into what was left until their buttons were under a
/// finger. A fifth of the glass is already a button a thumb cannot miss.
fn button_height(layout: widgets::Layout) -> f32 {
    layout.at(0.10).min(0.20).max(layout.finger())
}

/// One [`STEP`] at this layout's size, grown with the setting up to twice
/// its desktop size -- for the frame's own gaps, for `button_height`'s
/// reason.
fn step(layout: widgets::Layout) -> f32 {
    layout.at(STEP).min(STEP * 2.0)
}

/// A menu screen's frame: its column, its body and its action bar. See
/// the notes above.
#[derive(Debug, Clone, Copy)]
struct Frame {
    layout: widgets::Layout,
    /// The band between the title and the action bar, as wide as the
    /// screen's column. A screen lays its panel out in here.
    body: Rect,
    /// The bar's bottom row: the help line at its left, the buttons at
    /// its right.
    bar: Rect,
    /// How wide every button on the bar is, and how many stand on a row.
    button_width: f32,
    per_row: usize,
    /// How many buttons the bar carries.
    count: usize,
    /// Whether the help line has a row of its own over the bar, because
    /// the buttons left it too little room beside them.
    help_above: bool,
    /// Whether the screen's name is drawn. Always, but on a phone's forms:
    /// there the fields are packed against the top of the glass, over the
    /// keyboard, and the title gives its band to them.
    titled: bool,
}

impl Frame {
    /// The frame for a screen whose column is `half_width` each side of
    /// the middle, carrying `actions` (their labels, in bar order) and a
    /// help line `help` (empty for none). `typed` is a screen with fields
    /// a phone's keyboard comes up for (see `titled`).
    fn of(layout: widgets::Layout, half_width: f32, actions: &[&str], help: &str, typed: bool) -> Self {
        let half = half_width.min(layout.edge());
        let gap = step(layout);
        let span = half * 2.0;
        let count = actions.len();
        // The one button height, unless the bar would need more than a third
        // of the glass for it -- six actions at size four on a 4:3 window
        // came to six rows and ran off the top. Then the buttons are made
        // shorter, never under a finger, and narrower with their words.
        let mut height = button_height(layout);
        let (mut button_width, mut per_row, mut rows) = (span, 1, count.max(1));
        for _ in 0..12 {
            let widest = actions.iter().map(|label| widgets::button_width_for(label, height)).fold(layout.at(0.36), f32::max);
            button_width = widest.min(span);
            per_row = (((span + gap) / (button_width + gap)).floor() as usize).max(1);
            rows = count.div_ceil(per_row).max(1);
            // Rows filled evenly: six on two rows is three and three, not
            // five and PLAY alone over them.
            per_row = count.div_ceil(rows).max(1);
            if rows as f32 * (height + gap) <= 0.66 || height <= layout.finger() {
                break;
            }
            height = (height * 0.85).max(layout.finger());
        }
        let bar = Rect::new(-half, BAR_FLOOR, half, BAR_FLOOR + height);
        // The help line beside the bottom row if it fits there at the
        // quiet size, over the bar if not.
        let in_bottom_row = count - (rows - 1) * per_row;
        let buttons = in_bottom_row as f32 * (button_width + gap);
        let room = span - buttons - gap;
        let help_above = !help.is_empty() && widgets::measure(help, layout.at(widgets::size::note())) > room;
        let mut bar_top = bar.y1 + (rows - 1) as f32 * (height + gap);
        if help_above {
            bar_top += widgets::line_height(layout.at(widgets::size::note())) + gap;
        }
        let titled = !(typed && layout.keyboard_top().is_some());
        let body_top = if titled {
            TITLE_TOP - widgets::cell_height(crate::ui::style::size(crate::ui::style::Text::Display)) - step(layout) * 2.0
        } else {
            TITLE_TOP
        };
        let body = Rect::new(-half, bar_top + step(layout) * 2.0, half, body_top);
        Self { layout, body, bar, button_width, per_row, count, help_above, titled }
    }

    /// Where the `index`th action of the bar is: right-aligned, the last
    /// in the bottom-right corner, rows filling upward.
    fn action(&self, index: usize) -> Rect {
        let height = self.bar.height();
        let gap = step(self.layout);
        let from_end = self.count - 1 - index;
        let (row, column_from_right) = (from_end / self.per_row, from_end % self.per_row);
        let x1 = self.bar.x1 - column_from_right as f32 * (self.button_width + gap);
        let y0 = self.bar.y0 + row as f32 * (height + gap);
        Rect::new(x1 - self.button_width, y0, x1, y0 + height)
    }

    /// The room the help line or a notice has: left of the bottom row's
    /// buttons, or a row of its own over the bar.
    fn help_room(&self) -> Rect {
        let gap = step(self.layout);
        if self.help_above {
            let rows = self.count.div_ceil(self.per_row).max(1);
            let y0 = self.bar.y1 + (rows - 1) as f32 * (self.bar.height() + gap) + gap;
            let line = widgets::line_height(self.layout.at(widgets::size::note()));
            return Rect::new(self.bar.x0, y0, self.bar.x1, y0 + line);
        }
        let leftmost = if self.count == 0 { self.bar.x1 + gap } else { self.action(self.count.saturating_sub(self.per_row.min(self.count))).x0 };
        Rect::new(self.bar.x0, self.bar.y0, leftmost - gap, self.bar.y1)
    }
}

/// Where a form's rows go and how big they are.
///
/// **The clearest case in this file of adapting rather than scaling.**
/// Two arrangements:
///
/// * **A label above its field**, which is what a desktop draws. It
///   reads well and it is tall: three rows of it come to most of a
///   screen.
/// * **A label beside its field**, on a phone -- the settings screen's
///   row. It is half the height, which is what puts every field in the
///   top half of the glass, where the on-screen keyboard cannot cover
///   the one being typed into.
///
/// The second is not a nicety. A field you cannot see while you are
/// typing into it is the same class of problem as a keyboard that never
/// appears, and dodging the keyboard by however tall it turns out to be
/// is not available -- see `Layout::keyboard_top`.
///
/// The desktop arrangement is not merely preferred there, it is pinned:
/// see `not_one_vertex_of_the_desktop_menu_moved`.
struct FormRows {
    /// Top of the panel the rows sit in.
    top: f32,
    /// Distance from one row to the next.
    pitch: f32,
    /// Height of the box that is typed into.
    field: f32,
    /// How far below a row's top the field starts -- the room the label
    /// takes on its own line. Zero when the label is beside it.
    label_drop: f32,
    /// Air above the first row, and below the last.
    head: f32,
    tail: f32,
    /// How much of the row the label owns when it sits beside the
    /// field, and zero when it does not.
    label_column: f32,
    /// How big the writing on the labels is.
    label_size: f32,
}

impl FormRows {
    /// The same rows, laid into a screen's [`Frame`]: the panel's top is
    /// the top of the frame's body, and the rows are squeezed (never
    /// grown past what was asked) to the body less one line for the
    /// explanation under the panel (`Menu::explain_under`).
    fn in_frame(layout: widgets::Layout, count: usize, frame: &Frame, (pitch, head, tail): (f32, f32, f32)) -> Self {
        let explanation = widgets::line_height(layout.at(widgets::size::note())) + layout.at(STEP);
        if layout.keyboard_top().is_some() {
            // Labels beside the fields, one line a row, a finger tall --
            // and at a large size squeezed to the body, so the last row
            // does not run down into the bar.
            let stack = (0.11 + STEP) * count as f32 + STEP * 3.0;
            let content = layout.squeezed(frame.body.height() - explanation, stack);
            let field = content.at(0.11).max(layout.finger());
            return Self {
                top: frame.body.y1,
                pitch: field + content.at(STEP),
                field,
                label_drop: 0.0,
                head: content.at(STEP * 1.5),
                tail: content.at(STEP * 1.5),
                label_column: content.at(0.42),
                label_size: content.content(),
            };
        }
        let stack = head + 0.16 + pitch * (count as f32 - 1.0) + 0.11 + tail;
        let content = layout.squeezed(frame.body.height() - explanation, stack);
        Self {
            top: frame.body.y1,
            pitch: content.at(pitch),
            field: content.at(0.11).max(content.finger()),
            label_drop: content.at(0.16),
            head: content.at(head),
            tail: content.at(tail),
            label_column: 0.0,
            label_size: content.at(0.9),
        }
    }

    /// A row's label as it can be written, and the size to write it at.
    ///
    /// Over its box (a desktop) a label has the panel's width and comes
    /// back as it was. Beside it (a phone) it has the label column and no
    /// more, and «SERVER PASSWORD», «ПАРОЛЬ СЕРВЕРА» were wider than that:
    /// they ran into the box they name (`ui::overflow_tests`). Shrunk to
    /// the column first and cut short only past the legible floor, for
    /// `widgets::fitted_scale`'s reason.
    fn label(&self, text: &str) -> (String, f32) {
        if self.label_column <= 0.0 {
            return (text.to_string(), self.label_size);
        }
        let room = self.label_column * 0.95;
        let size = widgets::fitted_scale(text, self.label_size, room, 0.6);
        (widgets::fit(text, size, room), size)
    }

    /// The bottom of a panel holding `count` of these.
    fn panel_bottom(&self, count: usize) -> f32 {
        self.top - self.head - self.label_drop - self.pitch * (count as f32 - 1.0)
            - if self.label_column > 0.0 { self.field } else { 0.0 }
            - self.tail
    }

    /// Where a row's label is written, and where its field goes.
    ///
    /// One function answering both, because the two have to agree and
    /// the arrangement they agree under is the thing that varies.
    fn row(&self, panel: Rect, pad: f32, index: usize) -> (f32, f32, Rect) {
        let row_top = self.top - self.head - self.pitch * index as f32;
        let field_y0 = row_top - self.label_drop - if self.label_column > 0.0 { self.field } else { 0.0 };
        if self.label_column > 0.0 {
            // Beside: the label sits in the left of the row and the box
            // takes the rest.
            let field = Rect::new(
                panel.x1 - pad - (panel.width() - pad * 2.0 - self.label_column),
                field_y0,
                panel.x1 - pad,
                field_y0 + self.field,
            );
            let cap = widgets::cap_height(self.label_size);
            (panel.x0 + pad, field.centre_y() + cap / 2.0, field)
        } else {
            let field = Rect::new(panel.x0 + pad, field_y0, panel.x1 - pad, field_y0 + self.field);
            (panel.x0 + pad, row_top, field)
        }
    }
}

/// A window onto a list of full-size rows that is longer than the panel
/// holding it: how tall a row is, how many of them fit, where each one
/// is drawn, and the lane the scrollbar runs down.
///
/// **One copy of this arithmetic, deliberately.** The settings screen
/// and the key-bindings screen are the same screen with different rows
/// in it, and for a long time they were not: settings scrolled, and the
/// bindings screen divided its panel by however many bindings there
/// were and drew every one of them at whatever height was left over.
/// At eighteen bindings that is a row a third of a finger tall, with
/// the key button inside it thinner still -- a list that looks right
/// and cannot be pressed. That screen's own comment admitted what it
/// was doing ("a player who wants both is asking for a scrolling
/// bindings list, which this is not"), which is the shape of a bug
/// waiting to be reported rather than a design.
///
/// The second copy of "how many rows fit" was what let the two screens
/// drift apart in the first place, so there is one. A new list on this
/// menu that asks here gets the settings screen's spacing, its finger
/// floor and its scrollbar without any of them being retyped.
struct ListRows {
    row_height: f32,
    gap: f32,
    pad: f32,
    /// The scrollbar's lane, taken out of the rows whether or not there
    /// is one to draw -- same reasoning as the world list: a list that
    /// reflows the moment it grows past its panel is a list whose rows
    /// move under the finger.
    gutter: f32,
    /// The air inside a row, between it and the buttons on it.
    inset: f32,
    visible: usize,
}

impl ListRows {
    /// A row at a desktop's size, and the air between two of them.
    ///
    /// The numbers the settings screen was designed around. They are
    /// not derived from the row count on purpose: **a row's height is
    /// not the variable here -- how many are on screen is.**
    const HEIGHT: f32 = 0.105;
    const GAP: f32 = 0.014;

    fn plan(layout: widgets::Layout, panel: Rect) -> Self {
        let gap = layout.at(Self::GAP);
        let inset = layout.at(0.012);
        // A row is as tall as the writing asks for, or as tall as the
        // finger that has to hit it -- and its buttons sit inside it by
        // `inset`, so the row has to be a finger *plus* that, or the
        // button comes out a finger short of one.
        let pad = layout.at(0.03);
        // Never taller than the panel can hold: at size four a settings
        // row was taller than the panel under the tabs and was drawn half
        // out of the bottom of it.
        let row_height = layout.at(Self::HEIGHT).max(layout.finger() + inset * 2.0).min(panel.height() - pad * 2.0);
        // `n` rows have `n - 1` gaps between them, not `n`: counting a
        // gap after the last row threw away a whole row whenever the
        // arithmetic landed just short, which on the phone's shape it
        // did -- five rows drawn and a row's worth of empty panel under
        // them.
        // ...and a row that misses by a thousandth of a screen is a row
        // that fits. Without the slack the arithmetic lands on 4.99 and
        // 6.83 at two of the sizes this is drawn at, and the first of
        // those threw away a row that had room for itself.
        let visible =
            (((panel.height() - pad * 2.0 + gap + 0.002) / (row_height + gap)) as usize).max(1);
        Self { row_height, gap, pad, gutter: layout.at(0.022), inset, visible }
    }

    /// Where the `index`-th row *of those on screen* is drawn.
    ///
    /// **Everything that hit-tests a row comes through here**, which is
    /// the only way the two can be exact inverses of each other. A hot
    /// rect worked out anywhere else is a click that lands on the wrong
    /// setting the moment the list is scrolled.
    fn row(&self, panel: Rect, index: usize) -> Rect {
        let y =
            panel.y1 - self.pad - self.row_height - index as f32 * (self.row_height + self.gap);
        Rect::new(panel.x0 + self.pad, y, panel.x1 - self.pad - self.gutter, y + self.row_height)
    }

    /// The track the scrollbar is drawn in, down the gutter.
    fn track(&self, layout: widgets::Layout, panel: Rect) -> Rect {
        Rect::new(
            panel.x1 - self.pad - self.gutter + layout.at(0.006),
            panel.y0 + self.pad,
            panel.x1 - self.pad,
            panel.y1 - self.pad,
        )
    }
}

/// **Whether the world behind the pause screen is shared**: not a world
/// this game runs (a server somebody else's, or no world), one that could
/// be opened to the network, or one open at an address -- written as the
/// friend types it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Hosting {
    #[default]
    NotHere,
    Closed,
    Open(String),
}

/// What a pause screen entry says: a line of the language, or where the
/// world is open.
enum Entry {
    Says(Msg),
    OpenAt(String),
}

/// Which row of the new-world form the help line under it is about.
///
/// Every row on that form now has something to say -- what a seed is,
/// what a world type is, where you wake, how big the country is -- and
/// there is room under the panel for exactly one line of it. This is
/// which one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FormRow {
    Name,
    Seed,
    /// What the form opens explaining, because it is the row a player
    /// who has just pressed NEW is most likely to be undecided about.
    #[default]
    Preset,
    Zone,
    Scale,
    /// How often the ground moves on its own (`upheaval::Frequency`).
    Events,
    /// How thick the meadow grows (`meadow::Density`).
    Grass,
    /// «Команды и тестирование»: whether the world's player is its
    /// operator. See `World::commands`.
    Commands,
    /// Whether the recipe book is in the world's journal (`journal::Pages`).
    Recipes,
    /// Whether the give page is (`journal::Pages`).
    Give,
}

/// Which field of the current form has focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    Name,
    Address,
    Seed,
    /// The server's own password, on the add/edit form and on the screen
    /// that asks for it. Drawn as stars.
    Password,
    /// A box on a server's window, by its element's index. See
    /// `ui::server_form`.
    Form(usize),
}

/// What happened to a server's window, for the frame loop: a window that
/// opens over a world pauses it, and one that closes lets it go again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormEvent {
    Opened,
    Closed,
}

/// The longest server password the box takes. The server refuses longer
/// (`credentials::MAX_PASSWORD_CHARS`); the box stops the player typing one.
const MAX_SERVER_PASSWORD: usize = 128;

/// A password box as it is drawn: one star a character, the caret among
/// them where it is in the real text.
fn masked(field: &TextField) -> TextField {
    let before = field.text()[..field.caret()].chars().count();
    let mut stars = TextField::with("*".repeat(field.chars()));
    stars.place_caret(before);
    stars
}

/// A setting the player can change in the game.
///
/// Deliberately a small list. Everything here either changes what the
/// game looks like or who you are on a server -- the things worth a
/// button. The couple of dozen tuning knobs behind them (fog ratios,
/// mesh budgets, worker threads) stay in the file, where the people who
/// touch them already live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Username,
    /// A whole graphics screen in one row. See `settings::Preset`.
    ///
    /// **First of the graphics rows, and the render distance moved down
    /// under it** -- which is the one row that was above it and which this
    /// one sets. A preset with a row it owns sitting *over* it is a screen
    /// that reads top to bottom as "here is a set; here is a thing outside
    /// the set", and it is not outside the set.
    ///
    /// Everything from here to the cloud cover is what it writes; the name,
    /// the language, the look, the two volumes, vsync and the interface size
    /// stay above it untouched, and the menu backdrop stays below it for the
    /// same reason (`settings::Graphics`).
    Preset,
    RenderDistance,
    Fov,
    Sensitivity,
    /// How big the interface is drawn.
    ///
    /// High on the screen and right under the mouse row, because the
    /// player most likely to want it is the one who cannot comfortably
    /// read the screen they are looking at -- and asking them to scroll
    /// past ten graphics rows to find it is asking the wrong person to
    /// do the hard thing.
    UiScale,
    /// The two volumes. Together and directly under the mouse row,
    /// because "how do I turn the music down" is one of the two things
    /// anybody opens this screen to do and it should not be below the
    /// graphics. Two rather than three: the effects were cut from the
    /// game (see `audio`), so a slider for them would be a knob wired
    /// to nothing.
    MasterVolume,
    MusicVolume,
    Vsync,
    /// What share of the screen's pixels the game is drawn at.
    ///
    /// Directly under vsync and above every other picture row, because
    /// it is the one that moves the frame rate most and the one a
    /// player on a slow device should find first: everything below it
    /// trades a *part* of the frame, and this trades all of it. See
    /// `ClientSettings::resolution_scale`.
    Resolution,
    AmbientOcclusion,
    Anisotropy,
    /// How many samples a pixel of the world is drawn from.
    ///
    /// Directly under the anisotropy row because the two are one
    /// question asked about two different things, and
    /// `ClientSettings::msaa` says which is which: that one is how the
    /// *texture* is read inside a face, this one is how a face's *edge*
    /// lands on the pixel grid. A player who has just decided the
    /// ground is sharp enough is the player who should be asked about
    /// the edges next.
    Msaa,
    /// How finely the sky is drawn.
    ///
    /// Next to the other two picture-quality rows rather than
    /// next to cloud cover, which is *weather*: cloudiness
    /// changes what the sky is, this changes how well it is
    /// drawn, and a settings screen that files them together
    /// makes a player hunt for the one that costs frames.
    SkyQuality,
    /// How far out a canopy stays see-through. A row of steps now, where
    /// it was a switch: see `ClientSettings::transparent_leaves_chunks`.
    TransparentLeaves,
    /// How much colour the light carries. See `engine::lighting`.
    ///
    /// Directly above the shadows, because the two are one question
    /// asked twice -- what the sunlight looks like -- and at the top step
    /// the first changes what the second draws (a softer edge).
    Lighting,
    /// Shadows from the sun.
    ///
    /// Under the leaves because it is the other switch that trades
    /// frames for how the world looks, and a player weighing one is
    /// weighing the other. Off by default -- see
    /// `ClientSettings::shadows`.
    Shadows,
    /// How far the sun's shadows reach. Under the switch it tunes, and
    /// saying nothing while that switch is off, for `LodQuality`'s reason.
    ShadowDistance,
    /// How fine the sun's shadow picture is (`SHADOW_RESOLUTIONS`). Under
    /// the distance, because the two are one trade -- reach against edge --
    /// and saying nothing while the shadows are off, for `LodQuality`'s
    /// reason.
    ShadowResolution,
    /// Which plants cast. Under the distance, as the last of the rows about
    /// the sun's shadows, and saying nothing while they are off, for
    /// `ShadowDistance`'s reason.
    PlantShadows,
    /// How many hearths cast a shadow of their own
    /// (`lamp_shadow::FireShadows`).
    ///
    /// Last of the four shadow rows, because it is the only one about a
    /// light that is not the sun -- and still one of the four, because it
    /// rides on the same map: with the shadows switch off there is no
    /// shadowed pipeline for a fire to be drawn through, and the row says
    /// OFF rather than offering a choice that changes nothing
    /// (`ShadowDistance`'s reason again).
    FireShadows,
    /// The sun in the eye (`engine::sun_fx::SunEffects`): the glare, the
    /// ghosts, the shafts. Last on the LIGHT page, as the one row about
    /// what the sun does to the *picture* rather than to the world.
    SunEffects,
    DetailDistance,
    /// How far out stones and sticks on the ground keep their thickness.
    /// Under the grass-and-stone distance, which says how far they are
    /// drawn at all: the two are one question about the same things.
    ReliefDistance,
    /// How far out the turf's own blades are drawn (`engine::meadow::Reach`).
    /// Under the two rows about what lies on the ground, as the third
    /// question about it: how far the grass goes. **How thick it is left this
    /// screen** for the new-world form (`MenuState::world_grass`): it is the
    /// world's now, fixed when the world is made.
    GrassReach,
    /// How much the wind moves the plants (`engine::sway`). Under the
    /// meadow's thickness, because what it moves is mostly that meadow.
    WindSway,
    /// The heat haze over hot ground and fires (`engine::haze`). Under the
    /// wind, as the other row about what the air does to the picture.
    HeatHaze,
    /// What a water surface reflects (`engine::water::Reflections`): off,
    /// the sky, what is on the screen, or the world mirrored -- the last two
    /// never on a phone. Under the haze, as the other row about what light
    /// does on its way to the eye.
    WaterReflections,
    /// How sharp the mirrored world is (`engine::reflection::MirrorResolution`):
    /// a quarter, half or all of the frame's pixels. Straight under the row
    /// it sharpens, the two together the screen's reflections section, and
    /// greyed while that row draws no mirror -- on a phone always, since a
    /// phone is never offered the mirror (`Reflections::offered`).
    ReflectionResolution,
    /// Whether ice and worked metal mirror the world (`engine::shine`): on
    /// or off. Last of LIGHT, under the sun: it was put under the water's
    /// reflections first, which it shares a copy of the screen with, and
    /// DETAIL then held twelve rows where a desktop shows eleven
    /// (`every_page_fits_a_desktop_without_scrolling`). Greyed, and saying
    /// it needs the reflections' SCREEN step, while the water's step copies
    /// no screen (on a phone always).
    BlockShine,
    /// How much a planet's horizon bends for the eye (`engine::curvature`).
    /// With the distance rows below it, because the curve is a thing seen
    /// at a distance and nowhere else.
    Curvature,
    /// Where distant terrain starts being meshed out of bigger blocks.
    ///
    /// Next to the grass distance because they answer the same
    /// question -- how much of what is far away is worth drawing --
    /// and a player looking for frames should find the two together.
    LodDistance,
    LodQuality,
    Cloudiness,
    MenuBackground,
    MenuBackgroundScene,
    /// What language the interface is in.
    ///
    /// First on the screen, above the username, and that is the whole
    /// of its placement argument: a player who cannot read the
    /// interface is looking for exactly one row, and it should be the
    /// one their eye lands on.
    Language,
    /// Numbers or words on the body's readings. See
    /// `ClientSettings::detailed_numbers`. On the GAME page, under the
    /// field of view: it is about what the game tells the player, not how
    /// it is drawn.
    DetailedNumbers,
    /// The player's own body under the eye (`ClientSettings::first_person_body`).
    /// On the GAME page under the field of view: it is about what the eye
    /// sees of the player, the question the row above it asks, and it
    /// costs no frames worth a graphics row.
    FirstPersonBody,
    /// "Цензура наготы" (`ClientSettings::censor_nudity`): bodies drawn with
    /// a loincloth or without. The last row of GRAPHICS: it is a question of
    /// what is drawn, and the GAME page is full -- a twelfth row there was
    /// the scroll the pages were cut to end.
    CensorNudity,
    /// The dot in the middle of the view (`ClientSettings::centre_dot`),
    /// off by default. On GRAPHICS under the nudity row, as the other
    /// question of what is drawn over the world: the GAME page is full, and
    /// a twelfth row there is the scroll its pages were cut to end.
    CentreDot,
    /// How see-through the on-glass buttons are
    /// (`ClientSettings::button_opacity`). The first row of CONTROLS, above
    /// the look sensitivity, the other row about the thumbs.
    ///
    /// **Only where there are buttons on the glass** (`widgets::touch_layout`:
    /// a phone, or a desktop told a finger points). It was on a desktop's
    /// page too, on the `Console` row's argument that the pages are one set;
    /// but that row does something on some desktop, and this one does
    /// nothing on any machine with a mouse -- a knob for buttons that are
    /// never drawn is a row a desktop player turns and sees nothing change,
    /// and decides is broken. Simply not there, like `DevConsole` on a
    /// phone.
    ///
    /// **First rather than under the sensitivity** because a page is a run
    /// of `ALL` (`SettingsTab::rows`): a phone drops the console off the
    /// end and a desktop drops this off the front, and a row in the middle
    /// could not be dropped by either without cutting the run in two.
    ButtonOpacity,
    /// The clock in front of each open chat line
    /// (`ClientSettings::chat_timestamps`). On the GAME page under the
    /// detailed numbers: another "what the game tells you" row.
    ChatTimestamps,
    /// The text window beside the game (`ClientSettings::console`). On the
    /// GAME page under the chat clock: off by default, and a row rather
    /// than nothing, because the window is how a player reads what the
    /// game printed when something went wrong. A phone has no such window
    /// and the row does nothing there; hiding it would make the GAME page
    /// one page on a phone and another on a desktop.
    Console,
    /// The developer console (`ClientSettings::dev_console`): whether the
    /// key left of 1 opens it. On CONTROLS, under the sensitivity, because it
    /// is a key and what that key opens -- and not on GAME, which it would
    /// have made one row longer than a desktop's panel shows
    /// (`every_page_fits_a_desktop_without_scrolling`). Last of `ALL`, the
    /// one place a row can be left off without moving any other. **Not on a
    /// phone**: there is no key to open it with, and a row that does nothing
    /// is the thing the `Console` row above had to argue for; this one is
    /// simply not there (`SettingsTab::rows`).
    DevConsole,
    /// How the planet is drawn from orbit (`ClientSettings::planet_style`).
    /// On the GAME page at its foot: it is about a screen of the menu, not
    /// about frames, and it is also a button on that screen itself, where
    /// the four are compared.
    PlanetStyle,
}

impl Setting {
    /// Every setting on the screen, page by page and top to bottom
    /// within a page -- `SettingsTab::rows` cut out of this one list.
    ///
    /// **One list still, with the pages as runs of it**, so that "every
    /// setting is somewhere a player can reach" stays one test over one
    /// array (`every_setting_is_on_exactly_one_page`) rather than six
    /// lists that can each forget a row.
    ///
    /// The order inside a page is the order the single long list had,
    /// which is where every placement argument on the variants above
    /// still applies: the language first, the preset first of the
    /// graphics with the render distance under it, the volumes together.
    pub const ALL: [Setting; 46] = [
        // GAME
        Setting::Language,
        Setting::Username,
        Setting::UiScale,
        Setting::Fov,
        Setting::FirstPersonBody,
        Setting::DetailedNumbers,
        Setting::ChatTimestamps,
        Setting::Console,
        Setting::MenuBackground,
        Setting::MenuBackgroundScene,
        Setting::PlanetStyle,
        // GRAPHICS
        Setting::Preset,
        Setting::RenderDistance,
        Setting::Resolution,
        Setting::Vsync,
        Setting::Anisotropy,
        Setting::Msaa,
        Setting::AmbientOcclusion,
        Setting::SkyQuality,
        Setting::Cloudiness,
        Setting::CensorNudity,
        Setting::CentreDot,
        // LIGHT
        Setting::Lighting,
        Setting::Shadows,
        Setting::ShadowDistance,
        Setting::ShadowResolution,
        Setting::PlantShadows,
        Setting::FireShadows,
        Setting::SunEffects,
        Setting::BlockShine,
        // DETAIL
        Setting::TransparentLeaves,
        Setting::DetailDistance,
        Setting::ReliefDistance,
        Setting::GrassReach,
        Setting::WindSway,
        Setting::HeatHaze,
        Setting::WaterReflections,
        Setting::ReflectionResolution,
        Setting::Curvature,
        Setting::LodDistance,
        Setting::LodQuality,
        // SOUND
        Setting::MasterVolume,
        Setting::MusicVolume,
        // CONTROLS
        Setting::ButtonOpacity,
        Setting::Sensitivity,
        Setting::DevConsole,
    ];

    /// What this row is called, as a message the language table knows.
    pub fn msg(&self) -> Msg {
        match self {
            Setting::Username => Msg::Name,
            Setting::Preset => Msg::GraphicsPreset,
            Setting::RenderDistance => Msg::RenderDistance,
            Setting::Fov => Msg::FieldOfView,
            // The same row, named for whatever actually turns the
            // view on this machine. A phone has no mouse, and a row
            // called "mouse sensitivity" on one is a row a player
            // reads past looking for the setting they want.
            Setting::Sensitivity => crate::ui::lang::by_input(
                Msg::MouseSensitivity,
                Msg::LookSensitivity,
            ),
            Setting::UiScale => Msg::UiScale,
            Setting::MasterVolume => Msg::Volume,
            Setting::MusicVolume => Msg::Music,
            Setting::Vsync => Msg::Vsync,
            Setting::DetailedNumbers => Msg::DetailedNumbers,
            Setting::CensorNudity => Msg::CensorNudity,
            Setting::CentreDot => Msg::CentreDot,
            Setting::ButtonOpacity => Msg::ButtonOpacity,
            Setting::ChatTimestamps => Msg::ChatTimestamps,
            Setting::Console => Msg::Console,
            Setting::DevConsole => Msg::DevConsole,
            Setting::FirstPersonBody => Msg::FirstPersonBody,
            Setting::Resolution => Msg::Resolution,
            Setting::AmbientOcclusion => Msg::AmbientOcclusion,
            Setting::Anisotropy => Msg::Anisotropy,
            Setting::Msaa => Msg::AntiAliasing,
            Setting::SkyQuality => Msg::SkyQuality,
            Setting::TransparentLeaves => Msg::TransparentLeaves,
            Setting::Lighting => Msg::LightingQuality,
            Setting::Shadows => Msg::Shadows,
            Setting::ShadowDistance => Msg::ShadowDistance,
            Setting::ShadowResolution => Msg::ShadowResolution,
            Setting::PlantShadows => Msg::PlantShadows,
            Setting::FireShadows => Msg::FireShadows,
            Setting::SunEffects => Msg::SunEffects,
            Setting::DetailDistance => Msg::DetailDistance,
            Setting::ReliefDistance => Msg::ReliefDistance,
            Setting::GrassReach => Msg::GrassReach,
            Setting::WindSway => Msg::WindSway,
            Setting::HeatHaze => Msg::HeatHaze,
            Setting::WaterReflections => Msg::WaterReflections,
            Setting::ReflectionResolution => Msg::ReflectionResolution,
            Setting::BlockShine => Msg::BlockShine,
            Setting::Curvature => Msg::Curvature,
            Setting::LodDistance => Msg::LodDistance,
            Setting::LodQuality => Msg::LodQuality,
            Setting::Cloudiness => Msg::Cloudiness,
            Setting::MenuBackground => Msg::MenuBackground,
            Setting::MenuBackgroundScene => Msg::MenuBackgroundScene,
            Setting::PlanetStyle => Msg::PlanetStyle,
            Setting::Language => Msg::LanguageRow,
        }
    }

    /// The label, in the language the player has chosen.
    pub fn label_in(&self, settings: &ClientSettings) -> &'static str {
        settings.language.text(self.msg())
    }

    /// What the row shows on the right.
    pub fn value(&self, settings: &ClientSettings) -> String {
        let language = settings.language;
        match self {
            // In the language itself: see `Language::name`.
            Setting::Language => settings.language.name().to_string(),
            Setting::Username => settings.username.clone(),
            // **Read off the settings, never remembered.** This is the
            // whole of the promise that the row cannot lie: step any row
            // below it and the next time this one is drawn it works out
            // again which set the screen is on, and finds none.
            Setting::Preset => language
                .text(match crate::settings::Preset::of(settings) {
                    crate::settings::Preset::Custom => Msg::PresetCustom,
                    crate::settings::Preset::Potato => Msg::PresetPotato,
                    crate::settings::Preset::Low => Msg::PresetLow,
                    crate::settings::Preset::Medium => Msg::PresetMedium,
                    crate::settings::Preset::High => Msg::PresetHigh,
                    crate::settings::Preset::Ultra => Msg::PresetUltra,
                })
                .to_string(),
            Setting::RenderDistance => format!(
                "{} {}",
                settings.render_distance_chunks,
                crate::ui::lang::counted(language, settings.render_distance_chunks as u64, Msg::Chunks)
            ),
            Setting::Fov => {
                // No space before the sign: "72°", the way a number of
                // degrees is written in all four languages.
                format!("{:.0}{}", settings.fov_degrees, language.text(Msg::Degrees))
            }
            // Shown scaled up: the stored value is around 0.0025, and a
            // row reading "0.003" tells the player nothing about whether
            // a step made a difference.
            Setting::Sensitivity => format!("{:.0}", settings.mouse_sensitivity * 10_000.0),
            // A multiplier, shown as one: "1.0" and "2.0" say what they
            // do, where a percentage of an interface nobody measured
            // would not.
            Setting::UiScale => format!("{:.2}", settings.ui_scale),
            // As a percentage, and `OFF` at nothing rather than "0%":
            // a slider reading zero and one that is switched off are the
            // same state, and only one of them says so.
            Setting::MasterVolume => percent_or_off(settings.master_volume, language),
            Setting::MusicVolume => percent_or_off(settings.music_volume, language),
            Setting::Vsync => on_off(settings.vsync, language),
            Setting::DetailedNumbers => on_off(settings.detailed_numbers, language),
            Setting::CensorNudity => on_off(settings.censor_nudity, language),
            Setting::CentreDot => on_off(settings.centre_dot, language),
            // As transparency, which is what the row is called: 0% is a
            // button as solid as it ever was, and the number goes up as it
            // fades. Stored the other way round, as how much is drawn,
            // because that is what multiplies a colour.
            Setting::ButtonOpacity => format!("{:.0}%", (1.0 - settings.button_opacity) * 100.0),
            Setting::ChatTimestamps => on_off(settings.chat_timestamps, language),
            Setting::Console => on_off(settings.console, language),
            Setting::DevConsole => on_off(settings.dev_console, language),
            Setting::FirstPersonBody => on_off(settings.first_person_body, language),
            // A percentage, and the word rather than a number when the
            // game is choosing: "AUTO" is the honest label for a row
            // whose value depends on a screen the settings file has
            // never seen. What it came out as is in the F3 line and in
            // the startup log, which is where a number belongs.
            Setting::Resolution => match settings.resolution_scale {
                Some(scale) => format!("{:.0}%", scale * 100.0),
                None => language.text(Msg::Auto).to_string(),
            },
            Setting::HeatHaze => on_off(settings.heat_haze, language),
            Setting::SunEffects => {
                use crate::engine::sun_fx::SunEffects;
                language
                    .text(match settings.sun_effects {
                        SunEffects::Off => Msg::Off,
                        SunEffects::Glare => Msg::SunGlare,
                        SunEffects::Flare => Msg::SunFlare,
                        SunEffects::Rays => Msg::SunRays,
                    })
                    .to_string()
            }
            Setting::WaterReflections => {
                use crate::engine::water::Reflections;
                language
                    .text(match settings.water_reflections {
                        Reflections::Off => Msg::Off,
                        Reflections::Sky => Msg::WaterReflectSky,
                        Reflections::Screen => Msg::WaterReflectScreen,
                        Reflections::Full => Msg::WaterReflectFull,
                    })
                    .to_string()
            }
            Setting::ReflectionResolution => {
                use crate::engine::reflection::MirrorResolution;
                language
                    .text(match settings.mirror_resolution {
                        MirrorResolution::Quarter => Msg::MirrorQuarter,
                        MirrorResolution::Half => Msg::MirrorHalf,
                        MirrorResolution::Full => Msg::MirrorFull,
                    })
                    .to_string()
            }
            // **Says why it is off**, not only that it is: a row greyed at ON
            // reads as a broken row, and the reason is one row up.
            Setting::BlockShine if !self.applies(settings) => language.text(Msg::BlockShineNeedsScreen).to_string(),
            Setting::BlockShine => on_off(settings.block_shine, language),
            Setting::AmbientOcclusion => format!("{:.0}%", settings.ambient_occlusion * 100.0),
            Setting::Anisotropy => {
                if settings.anisotropy <= 1 {
                    language.text(Msg::Off).to_string()
                } else {
                    format!("{}x", settings.anisotropy)
                }
            }
            // **What the frame is drawn at, not what the file asked
            // for.** Every other row on this screen can show the
            // setting, because every other setting is granted; this one
            // is a request an adapter is free to refuse -- a card with
            // no eight-sample depth format silently gives four (see
            // `renderer::choose_sample_count`, and the GTX 1050 Ti that
            // took the game down at `msaa = 2`). A row reading `8x` on
            // such a card is the one lie a graphics menu must not tell:
            // the player turns the number up, sees no change, and
            // concludes the row does nothing.
            //
            // What it costs is that on that card the step from 4x to 8x
            // leaves the reading at 4x, which looks like a row that
            // will not move. That is the truth, and the alternative is
            // a number that moves and a picture that does not.
            //
            // Before a window exists -- every test, `ui::snapshot`, the
            // headless tools -- there is nothing in force and the row
            // falls back to the setting. See `renderer::samples_in_force`.
            Setting::Msaa => samples_reading(
                crate::engine::renderer::samples_in_force().unwrap_or(settings.msaa),
                language,
            ),
            // Named levels rather than the divisor itself. The number
            // is a property of the renderer -- how many screen pixels
            // one sky pixel covers -- and "1/3" answers a question a
            // player did not ask.
            Setting::SkyQuality => language
                .text(match settings.sky_scale {
                    1 => Msg::QualityHigh,
                    2 => Msg::QualityMedium,
                    _ => Msg::QualityLow,
                })
                .to_string(),
            // Off at zero, for `LodDistance`'s reason -- "0 chunks" is not
            // a distance but the see-through canopy not happening -- and a
            // word at the far end, where a number would be a thousand.
            Setting::TransparentLeaves => match settings.transparent_leaves_chunks {
                chunks if chunks <= 0 => language.text(Msg::Off).to_string(),
                chunks if chunks >= crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE => {
                    language.text(Msg::Everywhere).to_string()
                }
                chunks => format!("{} {}", chunks, crate::ui::lang::counted(language, chunks as u64, Msg::Chunks)),
            },
            // The words every graphics menu uses, not the step's name in
            // the code. "Balanced" is a word about the implementation --
            // what it balances is cost against colour, and a player
            // choosing a step wants to know which way it leans.
            Setting::Lighting => language
                .text(match settings.lighting {
                    crate::engine::lighting::Quality::Simple => Msg::QualityLow,
                    crate::engine::lighting::Quality::Balanced => Msg::QualityMedium,
                    crate::engine::lighting::Quality::Vivid => Msg::QualityVivid,
                    crate::engine::lighting::Quality::High => Msg::QualityHigh,
                })
                .to_string(),
            Setting::Shadows => language
                .text(match settings.shadows {
                    crate::engine::shadow::Mode::Off => Msg::Off,
                    crate::engine::shadow::Mode::Hard => Msg::ShadowsHard,
                    crate::engine::shadow::Mode::Soft => Msg::ShadowsSoft,
                })
                .to_string(),
            Setting::ShadowDistance => {
                if settings.shadows.is_on() {
                    format!(
                        "{:.0} {}",
                        settings.shadow_distance,
                        crate::ui::lang::counted(language, settings.shadow_distance as u64, Msg::Blocks)
                    )
                } else {
                    language.text(Msg::Off).to_string()
                }
            }
            Setting::ShadowResolution => {
                if settings.shadows.is_on() {
                    settings.shadow_resolution.to_string()
                } else {
                    language.text(Msg::Off).to_string()
                }
            }
            Setting::PlantShadows => {
                use crate::engine::shadow::PlantShadows;
                language
                    .text(match settings.plant_shadows {
                        _ if !settings.shadows.is_on() => Msg::Off,
                        PlantShadows::Off => Msg::Off,
                        PlantShadows::Trees => Msg::PlantShadowsTrees,
                        PlantShadows::All => Msg::PlantShadowsAll,
                    })
                    .to_string()
            }
            // OFF while the shadows switch is, for `ShadowDistance`'s
            // reason: a fire casts through the sun's own shadowed
            // pipelines, and with no shadow map there is nothing for this
            // row to choose between.
            Setting::FireShadows => {
                use crate::engine::lamp_shadow::FireShadows;
                language
                    .text(match settings.fire_shadows {
                        _ if !settings.shadows.is_on() => Msg::Off,
                        FireShadows::Off => Msg::Off,
                        FireShadows::One => Msg::FireShadowsOne,
                        FireShadows::Few => Msg::FireShadowsFew,
                        FireShadows::All => Msg::FireShadowsAll,
                    })
                    .to_string()
            }
            Setting::DetailDistance => format!("{:.0}%", settings.detail_distance * 100.0),
            // In blocks, the shadows' way: a distance is a number, and the
            // number is where the blades have sunk into the ground.
            Setting::GrassReach => {
                let line = settings.grass_reach.fade_line();
                if line > 0.0 {
                    format!("{line:.0} {}", crate::ui::lang::counted(language, line as u64, Msg::Blocks))
                } else {
                    language.text(Msg::Off).to_string()
                }
            }
            Setting::WindSway => {
                use crate::engine::sway::Sway;
                language
                    .text(match settings.wind_sway {
                        Sway::Off => Msg::Off,
                        Sway::Gentle => Msg::WindGentle,
                        Sway::Full => Msg::WindFull,
                    })
                    .to_string()
            }
            Setting::Curvature => {
                use crate::engine::curvature::Curvature;
                language
                    .text(match settings.curvature {
                        Curvature::Off => Msg::Off,
                        Curvature::AsIs => Msg::CurvatureAsIs,
                        Curvature::Strong => Msg::CurvatureStrong,
                    })
                    .to_string()
            }
            Setting::ReliefDistance => {
                if settings.relief_chunks <= 0 {
                    language.text(Msg::Off).to_string()
                } else {
                    format!(
                        "{} {}",
                        settings.relief_chunks,
                        crate::ui::lang::counted(language, settings.relief_chunks as u64, Msg::Chunks)
                    )
                }
            }
            // Off reads as off. "0 chunks" would be a distance, and
            // this row's zero is not a distance -- it is the feature
            // not happening.
            Setting::LodDistance => {
                if settings.lod_distance_chunks <= 0 {
                    language.text(Msg::Off).to_string()
                } else {
                    format!(
                        "{} {}",
                        settings.lod_distance_chunks,
                        crate::ui::lang::counted(language, settings.lod_distance_chunks as u64, Msg::Chunks)
                    )
                }
            }
            // **Says nothing while the simplification is off**, because
            // there is no coarse chunk for it to have an opinion about:
            // a row that offers a choice which changes nothing is a row
            // that teaches the player the setting is broken.
            Setting::LodQuality => {
                if settings.lod_distance_chunks <= 0 {
                    language.text(Msg::Off).to_string()
                } else {
                    language
                        .text(match settings.lod_quality {
                            crate::engine::lod::Quality::Fine => Msg::LodFine,
                            crate::engine::lod::Quality::Normal => Msg::LodNormal,
                            crate::engine::lod::Quality::Coarse => Msg::LodCoarse,
                        })
                        .to_string()
                }
            }
            Setting::Cloudiness => format!("{:.0}%", settings.cloudiness * 100.0),
            Setting::MenuBackground => on_off(settings.menu_background, language),
            Setting::PlanetStyle => language.text(settings.planet_style.msg()).to_string(),
            // Translated, unlike the block name this row used to show.
            // A block's name is an identifier -- it is in `blocks.toml`
            // and in save files, and the interface shows it as it is
            // written there. A landscape is not: "SHORE" is a word
            // about what the player will see, and there is nothing to
            // keep it in step with.
            Setting::MenuBackgroundScene => language
                .text(match settings.menu_background_place() {
                    None => Msg::SceneRandom,
                    Some(Place::Shore) => Msg::SceneShore,
                    Some(Place::Forest) => Msg::SceneForest,
                    Some(Place::Plains) => Msg::ScenePlains,
                    Some(Place::Cave) => Msg::SceneCave,
                })
                .to_string(),
        }
    }

    /// True for settings that are a switch rather than a range, so the
    /// screen can draw one wide button instead of a `-`/`+` pair.
    pub fn is_toggle(&self) -> bool {
        matches!(
            self,
            Setting::Vsync
                | Setting::DetailedNumbers
                | Setting::CensorNudity
                | Setting::CentreDot
                | Setting::ChatTimestamps
                | Setting::Console
                | Setting::DevConsole
                | Setting::FirstPersonBody
                | Setting::MenuBackground
                | Setting::Shadows
                | Setting::HeatHaze
                | Setting::BlockShine
        )
    }

    /// True for the setting that is greyed out until another one is on.
    pub fn depends_on_menu_background(&self) -> bool {
        matches!(self, Setting::MenuBackgroundScene)
    }

    /// Whether this row does anything with `settings` as they stand: the
    /// menu's backdrop scene only with the backdrop on, and the mirror's
    /// resolution only at the step that draws a mirror. Greyed otherwise,
    /// not hidden -- see where the row is drawn.
    pub fn applies(&self, settings: &crate::settings::ClientSettings) -> bool {
        match self {
            Setting::MenuBackgroundScene => settings.menu_background,
            Setting::ReflectionResolution => crate::engine::water::Reflections::offered()
                .contains(&crate::engine::water::Reflections::Full)
                && settings.water_reflections.draws_the_mirror(),
            // The shine marches the water's copy of the screen
            // (`opt::block_shine_drawn`): nothing to march below that step.
            Setting::BlockShine => settings.water_reflections.reads_the_screen(),
            _ => true,
        }
    }

    /// True for the one setting that is typed rather than stepped.
    pub fn is_text(&self) -> bool {
        matches!(self, Setting::Username)
    }

    /// Applies one step. Clamping is left to `ClientSettings::sanitize`,
    /// which is the same code a hand-edited file goes through.
    pub fn step(&self, settings: &mut ClientSettings, delta: i32) {
        if let Setting::Language = self {
            settings.language = settings.language.step(delta);
            return;
        }
        let d = delta as f32;
        match self {
            // Handled above, before the numeric ones.
            Setting::Language => {}
            Setting::Username => {}
            // The one row that writes other rows. `sanitize` at the end of
            // this function is what holds a table to the same clamps a
            // hand-edited file gets -- and a table that needed clamping
            // would read back as СВОЙ the moment it was applied, which is
            // a test rather than a hope
            // (`every_step_survives_being_written_down_and_read_back`).
            Setting::Preset => {
                let next = crate::settings::Preset::of(settings).step(delta);
                settings.set_graphics(next.graphics());
            }
            Setting::RenderDistance => settings.render_distance_chunks += delta,
            Setting::Fov => settings.fov_degrees += 5.0 * d,
            Setting::Sensitivity => settings.mouse_sensitivity += 0.0002 * d,
            // A twentieth at a time. Coarse enough that crossing the
            // useful range is a few presses, fine enough that a player
            // can stop where it looks right rather than between two
            // sizes that both do not.
            Setting::UiScale => settings.ui_scale += 0.05 * d,
            Setting::MasterVolume => settings.master_volume += 0.05 * d,
            Setting::MusicVolume => settings.music_volume += 0.05 * d,
            Setting::Vsync => settings.vsync = !settings.vsync,
            Setting::DetailedNumbers => settings.detailed_numbers = !settings.detailed_numbers,
            Setting::CensorNudity => settings.censor_nudity = !settings.censor_nudity,
            Setting::CentreDot => settings.centre_dot = !settings.centre_dot,
            // A tenth at a time, and minus: the row reads transparency, so
            // + is more see-through, which is less drawn.
            Setting::ButtonOpacity => settings.button_opacity -= 0.1 * d,
            Setting::ChatTimestamps => settings.chat_timestamps = !settings.chat_timestamps,
            Setting::Console => settings.console = !settings.console,
            Setting::DevConsole => settings.dev_console = !settings.dev_console,
            Setting::FirstPersonBody => settings.first_person_body = !settings.first_person_body,
            // AUTO sits below the lowest share, so that stepping *left*
            // off the bottom of the row arrives at the choice the game
            // makes for itself rather than stopping at 60%. A player
            // who has been trying steps by hand and wants to stop
            // deciding can reach it the same way they reached
            // everything else.
            Setting::Resolution => {
                let stops = crate::settings::RESOLUTION_SCALES;
                // The step the row is standing on: the nearest one,
                // because a hand-edited 0.73 must still step to a
                // neighbour rather than jump to an end.
                let current = settings.resolution_scale.map(|scale| {
                    stops
                        .iter()
                        .enumerate()
                        .min_by(|(_, a), (_, b)| {
                            (*a - scale).abs().total_cmp(&(*b - scale).abs())
                        })
                        .map_or(stops.len() - 1, |(index, _)| index) as i32
                });
                // AUTO is index -1 on this row and nothing in the file.
                let next = current.unwrap_or(-1) + delta;
                settings.resolution_scale = if next < 0 {
                    None
                } else {
                    Some(stops[(next as usize).min(stops.len() - 1)])
                };
            }
            Setting::HeatHaze => settings.heat_haze = !settings.heat_haze,
            Setting::AmbientOcclusion => settings.ambient_occlusion += 0.05 * d,
            Setting::Anisotropy => {
                // Steps through the powers of two rather than adding,
                // because those are the only values wgpu accepts.
                let steps: [u16; 5] = [1, 2, 4, 8, 16];
                let current = steps
                    .iter()
                    .position(|v| *v == settings.anisotropy)
                    .unwrap_or(0) as i32;
                let next = (current + delta).clamp(0, steps.len() as i32 - 1);
                settings.anisotropy = steps[next as usize];
            }
            // The powers of two, for `Anisotropy`'s reason: those are
            // the only counts a pipeline can be built for. One is not a
            // count but the feature off, and reads `OFF` above.
            Setting::Msaa => {
                let steps: [u32; 4] = [1, 2, 4, 8];
                let current = steps
                    .iter()
                    .position(|v| *v == settings.msaa)
                    .unwrap_or(0) as i32;
                let next = (current + delta).clamp(0, steps.len() as i32 - 1);
                settings.msaa = steps[next as usize];
            }
            Setting::SkyQuality => {
                // Ordered worst to best, so that pressing *right* --
                // which every other row on this screen answers by
                // making the number bigger -- makes the picture better.
                // The stored value runs the other way: it is a divisor,
                // and 1 is the finest sky there is.
                let steps: [u32; 3] = [3, 2, 1];
                let current = steps
                    .iter()
                    .position(|v| *v == settings.sky_scale)
                    .unwrap_or(0) as i32;
                let next = (current + delta).clamp(0, steps.len() as i32 - 1);
                settings.sky_scale = steps[next as usize];
            }
            // Walked along the stops, not added to, and never wrapped: a
            // player stepping past "everywhere" should stay there rather
            // than land on solid everywhere.
            Setting::TransparentLeaves => {
                settings.transparent_leaves_chunks =
                    walk_stops(&crate::settings::TRANSPARENT_LEAVES_STOPS, settings.transparent_leaves_chunks, delta)
            }
            // Walked, not wrapped, for the reason `LodQuality` gives:
            // a player who overshot the top step should step back down,
            // not round through the cheapest.
            Setting::Lighting => {
                let all = crate::engine::lighting::Quality::ALL;
                let at = all.iter().position(|q| *q == settings.lighting).unwrap_or(0) as i32;
                settings.lighting = all[(at + delta).clamp(0, all.len() as i32 - 1) as usize];
            }
            // Still the one wide switch it was, pressed round three steps
            // rather than two: a row of "-" and "+" would have moved every
            // row under it, for a choice a player makes once.
            Setting::Shadows => settings.shadows = settings.shadows.step(delta),
            // Walked along the stops, not added to: see `SHADOW_DISTANCES`.
            Setting::ShadowDistance => {
                let stops = crate::settings::SHADOW_DISTANCES;
                let at = stops
                    .iter()
                    .position(|d| (*d - settings.shadow_distance).abs() < 0.5)
                    .unwrap_or(3) as i32;
                settings.shadow_distance = stops[(at + delta).clamp(0, stops.len() as i32 - 1) as usize];
            }
            // Walked along the steps, as the distance is.
            Setting::ShadowResolution => {
                let steps = crate::settings::SHADOW_RESOLUTIONS;
                let at = steps.iter().position(|r| *r == settings.shadow_resolution).unwrap_or(1) as i32;
                settings.shadow_resolution = steps[(at + delta).clamp(0, steps.len() as i32 - 1) as usize];
            }
            // Walked, not wrapped: see `PlantShadows::step`.
            Setting::PlantShadows => settings.plant_shadows = settings.plant_shadows.step(delta),
            // Walked, not wrapped: see `FireShadows::step`.
            Setting::FireShadows => settings.fire_shadows = settings.fire_shadows.step(delta),
            // Walked, not wrapped: see `Reflections::step`.
            Setting::WaterReflections => settings.water_reflections = settings.water_reflections.step(delta),
            // Walked, not wrapped: see `MirrorResolution::step`.
            Setting::ReflectionResolution => settings.mirror_resolution = settings.mirror_resolution.step(delta),
            // Two states, so any step flips it, as the haze's row does.
            Setting::BlockShine => settings.block_shine = !settings.block_shine,
            // Walked, not wrapped: see `SunEffects::step`.
            Setting::SunEffects => settings.sun_effects = settings.sun_effects.step(delta),
            Setting::DetailDistance => settings.detail_distance += 0.1 * d,
            // Walked, not wrapped, both: see `Setting::Lighting`.
            Setting::GrassReach => settings.grass_reach = settings.grass_reach.step(delta),
            Setting::WindSway => settings.wind_sway = settings.wind_sway.step(delta),
            Setting::Curvature => settings.curvature = settings.curvature.step(delta),
            Setting::ReliefDistance => {
                settings.relief_chunks = walk_stops(&crate::settings::RELIEF_STOPS, settings.relief_chunks, delta)
            }
            // Two chunks a step, and stepping below the clamp's floor
            // lands on "off" rather than sticking at four: the row has
            // to be able to reach the state that turns the feature off,
            // and there is nothing between "four chunks" and "never".
            Setting::LodDistance => {
                settings.lod_distance_chunks = match settings.lod_distance_chunks {
                    0 if delta > 0 => 4,
                    0 => 0,
                    current => (current + delta * 2).max(0),
                }
            }
            // Three stops, walked rather than wrapped: a row that goes
            // round leaves a player who overshot with no way back
            // except round again, and three is short enough that the
            // ends are where they expect them.
            Setting::LodQuality => {
                let all = crate::engine::lod::Quality::ALL;
                let at = all
                    .iter()
                    .position(|q| *q == settings.lod_quality)
                    .unwrap_or(1) as i32;
                let next = (at + delta).clamp(0, all.len() as i32 - 1);
                settings.lod_quality = all[next as usize];
            }
            Setting::Cloudiness => settings.cloudiness += 0.1 * d,
            Setting::MenuBackground => settings.menu_background = !settings.menu_background,
            Setting::PlanetStyle => {
                settings.planet_style = settings.planet_style.step(delta);
                settings.planet_style_chosen = true;
            }
            // Five stops, not four: "any of them" is a choice about the
            // backdrop like the other four, and the only one that makes
            // the next launch different from this one. It sits at the
            // head of the ring because it is the default, and a row
            // stepped once and stepped back should land where it
            // started.
            Setting::MenuBackgroundScene => {
                let stops = [
                    None,
                    Some(Place::Shore),
                    Some(Place::Forest),
                    Some(Place::Plains),
                    Some(Place::Cave),
                ];
                let current = stops
                    .iter()
                    .position(|stop| *stop == settings.menu_background_place())
                    .unwrap_or(0) as i32;
                let count = stops.len() as i32;
                let next = ((current + delta) % count + count) % count;
                settings.menu_background_scene = match stops[next as usize] {
                    Some(place) => place.name().to_string(),
                    None => crate::settings::MENU_SCENE_ANY.to_string(),
                };
            }
        }
        settings.sanitize();
    }
}

/// A page of the settings screen.
///
/// ## Why pages
///
/// The settings were one list of thirty-two rows in a window of eleven,
/// and the owner's word for it was a scroll nobody finds anything in: the
/// music volume was row seven, the shadows row nineteen, and the only way
/// to know a row existed was to wheel past it. A page is a *name* for a
/// run of that list -- GAME, GRAPHICS, LIGHT, DETAIL, SOUND, CONTROLS --
/// so the question "where is the fog" has an answer that is not "keep
/// scrolling".
///
/// **Six, cut so each fits a desktop's panel without scrolling.** The
/// window holds ten rows under the strip (it held eleven before the strip
/// took its band), and the graphics rows are twenty-three: one GRAPHICS
/// page would still scroll by thirteen. So the light and the sun's four
/// shadow rows become LIGHT, and what is drawn far off or on the ground --
/// the canopy, the grass and stones, the wind, the curve, the coarse
/// bands -- becomes DETAIL. The preset stays first on GRAPHICS although it
/// writes rows on all three pages: GRAPHICS is the page a player opens
/// looking for frames, and the preset is the answer to that.
///
/// **The look sensitivity is on CONTROLS, not GAME**, where the owner's
/// first sketch put it: a CONTROLS page with nothing on it but a door to
/// the bindings is a tab that is really a button, and sensitivity is the
/// one setting that is about the hand rather than the picture.
///
/// Rejected:
///
/// * **A rail of tabs down the left.** It keeps the eleventh row, and on a
///   16:9 desktop there is room for it beside the panel -- but at an
///   interface size of 1.5 the panel already reaches the glass
///   (`Layout::panel_half_width`), and a layout that has to be a strip
///   at one size and a rail at another is two layouts to keep hit-tested.
/// * **Collapsible headings in the one list.** Still a scroll, and a
///   heading that has been opened looks like a row.
/// * **Two columns of rows.** Halves every label's room, and the Russian
///   labels are the long ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SettingsTab {
    #[default]
    Game,
    Graphics,
    Light,
    Detail,
    Sound,
    Controls,
}

impl SettingsTab {
    /// The strip, left to right.
    pub const ALL: [SettingsTab; 6] = [
        SettingsTab::Game,
        SettingsTab::Graphics,
        SettingsTab::Light,
        SettingsTab::Detail,
        SettingsTab::Sound,
        SettingsTab::Controls,
    ];

    /// The word on the tab.
    pub fn msg(self) -> Msg {
        match self {
            SettingsTab::Game => Msg::TabGame,
            SettingsTab::Graphics => Msg::TabGraphics,
            SettingsTab::Light => Msg::TabLight,
            SettingsTab::Detail => Msg::TabDetail,
            SettingsTab::Sound => Msg::TabSound,
            SettingsTab::Controls => Msg::Controls,
        }
    }

    /// The settings on this page, top to bottom: a run of `Setting::ALL`.
    pub fn rows(self) -> &'static [Setting] {
        let (from, to) = match self {
            SettingsTab::Game => (0, 11),
            // Nine: LIGHTING is the first row of LIGHT, not the last of
            // GRAPHICS -- the cut was one row late and showed it there.
            // Eleven since the centre dot came back as a row.
            SettingsTab::Graphics => (11, 22),
            // Eight, the blocks' shine last.
            SettingsTab::Light => (22, 30),
            // Eleven, with the mirror's resolution under the reflections. A
            // row added to `ALL` moves every cut after it: the shine's first
            // build showed SIMPLIFICATION on the SOUND page and lost MUSIC
            // off its end.
            SettingsTab::Detail => (30, 41),
            SettingsTab::Sound => (41, 43),
            // The developer console's row is the last of `ALL`, and a
            // phone stops one short of it: see `Setting::DevConsole`. The
            // buttons' transparency is the first, and a machine with no
            // buttons on the glass starts one past it: see
            // `Setting::ButtonOpacity`.
            SettingsTab::Controls => (
                if crate::ui::widgets::touch_layout() { 43 } else { 44 },
                if crate::console::available() { 46 } else { 45 },
            ),
        };
        &Setting::ALL[from..to]
    }

    /// Rows on the page, counting the door to the bindings on CONTROLS --
    /// what the scroll is clamped against.
    fn row_count(self) -> usize {
        self.rows().len() + usize::from(self == SettingsTab::Controls)
    }

    /// The page a setting is on.
    pub fn of(setting: Setting) -> SettingsTab {
        Self::ALL
            .into_iter()
            .find(|tab| tab.rows().contains(&setting))
            .unwrap_or_default()
    }

    /// The page `delta` along the strip, wrapping at both ends: Right on
    /// CONTROLS is GAME, as it is in every strip that wraps.
    fn step(self, delta: i32) -> SettingsTab {
        let at = Self::ALL.iter().position(|tab| *tab == self).unwrap_or(0) as i32;
        let count = Self::ALL.len() as i32;
        Self::ALL[(at + delta).rem_euclid(count) as usize]
    }
}

/// A volume, as a percentage -- except at the bottom of its range,
/// where the honest word is `OFF`.
fn percent_or_off(value: f32, language: Language) -> String {
    if value <= 0.0001 {
        language.text(Msg::Off).to_string()
    } else {
        format!("{:.0}%", value * 100.0)
    }
}

/// How a number of samples a pixel reads on the anti-aliasing row.
///
/// Out of line so a test can ask it what a count *in force* looks like
/// without writing into the renderer's own `SAMPLES_IN_FORCE`: that is a
/// process-wide atomic, the suite runs its tests in one process, and a
/// test that stored into it would be answering a question for every
/// other test in the process at the same time.
///
/// One sample is `OFF` rather than `1x`, for the reason the volume rows
/// give: a feature turned down to nothing and a feature switched off are
/// the same state, and only one of them says so.
fn samples_reading(samples: u32, language: Language) -> String {
    if samples <= 1 {
        language.text(Msg::Off).to_string()
    } else {
        format!("{samples}x")
    }
}

fn on_off(value: bool, language: Language) -> String {
    language
        .text(if value { Msg::On } else { Msg::Off })
        .to_string()
}

/// One step along a sorted row of stops from the stop nearest `current`,
/// held at both ends. Nearest rather than equal, so a value a hand-edited
/// file holds between two stops still steps somewhere sensible before
/// `sanitize` has seen it -- the same question `settings::nearest_stop`
/// asks at load.
fn walk_stops(stops: &[i32], current: i32, delta: i32) -> i32 {
    let at = stops
        .iter()
        .enumerate()
        .min_by_key(|(_, stop)| (i64::from(**stop) - i64::from(current)).abs())
        .map_or(0, |(i, _)| i as i32);
    stops[(at + delta).clamp(0, stops.len() as i32 - 1) as usize]
}


/// Something the player asked for. `main.rs` carries these out; nothing
/// in this module performs them.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    OpenWorlds,
    OpenServers,
    OpenSettings,
    OpenControls,
    /// Open the screen where the thumb controls are dragged about.
    OpenTouchControls,
    /// Put the thumb controls back where the game shipped them.
    ResetTouchControls,
    /// Open the list a new button of the player's own is chosen from.
    OpenTouchKeyPicker,
    /// Add a button of the player's own that presses this binding's key.
    AddTouchButton(crate::ui::keybinds::Action),
    /// Take the chosen button of the player's own off the glass.
    RemoveTouchButton,
    /// Make the chosen button a step smaller or bigger
    /// (`touch::resize_in`), shipped or the player's own.
    TouchButtonSmaller,
    TouchButtonBigger,
    OpenCredits,
    /// Open the extensions screen, and ask the server for the list.
    /// The asking is `main.rs`'s -- the menu owns no socket.
    OpenExtensions,
    /// Open the world behind the pause screen to the network
    /// (`primitive_server::Server::open_to_network`). Carried out by
    /// `main.rs`, which holds the server; see [`Hosting`].
    OpenToNetwork,
    /// Highlight one row of that list, which is what decides whose
    /// description is in the other pane.
    SelectExtension(usize),
    Quit,
    Back,
    Select(usize),
    Connect(usize),
    Add,
    Edit(usize),
    Delete(usize),
    Focus(Field),
    Save,
    Cancel,
    Retry,
    Resume,
    LeaveWorld,

    // ---- worlds ----
    SelectWorld(usize),
    PlayWorld(usize),
    NewWorld,
    /// Opens the confirmation gate; `ConfirmedDeleteWorld` is what
    /// actually removes anything.
    AskDeleteWorld(usize),
    ConfirmedDeleteWorld(usize),
    /// Open the rename form on this world, with its current name in the
    /// box.
    RenameWorld(usize),
    /// Write the name that is in the box. Carried out by `main.rs`,
    /// which owns the saves folder.
    CommitRename(usize),
    /// Keep the name in the first launch's box as the player's own.
    /// Carried out by `main.rs`, which owns the settings file; the menu
    /// only moves on to the main screen.
    CommitName,
    /// Duplicate a world, keeping the original exactly as it is.
    ///
    /// **No confirmation gate, unlike DELETE**, and the asymmetry is the
    /// point: a gate exists in front of a thing that cannot be undone,
    /// and the worst a stray COPY can do is put one more row in a list
    /// that has a DELETE beside it.
    CopyWorld(usize),
    CreateWorld,
    /// Step the world type on the new-world form: `+1` forward, `-1`
    /// back. A step rather than a `Set`, so the row behaves like every
    /// other stepped setting and the keyboard and the mouse drive it the
    /// same way.
    StepPreset(i32),
    /// Step the zone on the new-world form, the same way. See
    /// `worldgen::Zone`.
    StepZone(i32),
    /// Step how big the country is drawn. See `worldgen::Scale`.
    StepScale(i32),
    /// Step how often the ground moves on its own. See `upheaval::Frequency`.
    StepEvents(i32),
    /// Step how thick the new world's meadow grows. See `meadow::Density`.
    StepGrass(i32),
    /// Turn «команды и тестирование» on or off, on the new-world form or
    /// in a world's settings. See `World::commands`.
    ToggleCommands,
    /// Keep or take away the recipe book, in a world's settings. See
    /// `journal::Pages`.
    ToggleRecipes,
    /// Keep or take away the give page, in a world's settings.
    ToggleGive,
    /// Roll a seed into the new-world form's seed box. See `random_seed`.
    RollSeed,
    /// Land the world in this row of the list where the orbit's mark is,
    /// and play it. Carried out by `main.rs`, which owns the saves folder
    /// and starts the world.
    Land(usize),
    /// Leave the landing to the world's own search (`WorldGen::landing`),
    /// and play it.
    LandAnywhere(usize),
    /// The orbit's + and - on the glass: closer or further, as the wheel
    /// and a pinch are. Handled inside the menu.
    OrbitZoom(i32),
    /// Roll a name into the new-world form's name box, in the player's
    /// language. Carried out by `main.rs`, which knows the language --
    /// `placenames::world_name`.
    RollName,

    // ---- settings ----
    Tweak(Setting, i32),
    /// Turn the settings to this page.
    ShowSettingsTab(SettingsTab),
    /// One change to where the thumb controls sit. Carried out of the
    /// menu because the menu only reads the settings; `main` is what
    /// owns them and what writes the file.
    /// Start listening for the key to put on this action.
    RebindKey(crate::ui::keybinds::Action),
    /// Put every binding back the way it shipped.
    ResetKeys,
    EditUsername,
    CommitUsername,

    // ---- the door ----
    /// Something on a server's window was pressed. Carried out by the
    /// menu; what goes back to the server is left in its outbox
    /// (`take_form_outbox`), because the menu owns no socket.
    Form(crate::ui::server_form::Part),
    /// Connect again with the password typed on `ServerPassword`, keeping
    /// it in the keyring or not.
    ConnectWithPassword { index: usize, remember: bool },
    /// The player read both fingerprints and says the new key is the
    /// server's.
    TrustNewKey(usize),
}

pub struct Menu {
    pub servers: ServerList,
    pub selected: usize,
    /// Row highlighted on the worlds screen. Separate from `selected`
    /// (the server list) so switching between the two doesn't move both.
    pub world_selected: usize,
    /// Worlds shown by the last `build`; see `set_world_count`.
    world_count: usize,
    /// First world row on screen, and how many rows fit.
    ///
    /// **A position of its own rather than something derived from the
    /// selection.** It used to be `selected - (visible - 1)`, which puts
    /// the highlighted row on the bottom line of the window and keeps it
    /// there: the list scrolled on every single press, the rows slid
    /// under a stationary highlight, and there was no way to look at the
    /// bottom of a long list without selecting something down there. A
    /// list that scrolls is a list with a place in it, and the selection
    /// merely has to stay inside the window -- see `show_world`.
    world_scroll: usize,
    /// Rows the last `build` had room for, so the wheel and the arrow
    /// keys can bound the scroll without being handed the panel.
    world_visible: usize,
    /// The same pair for the server list.
    ///
    /// **It used to have neither.** The first visible row was derived
    /// from the selection, which reads as scrolling only while the
    /// arrow keys are what moves it: the wheel could not shift the view
    /// at all, and on a phone -- no arrow keys, and a thumb dragged down
    /// the list -- the list simply refused to move.
    server_scroll: usize,
    server_visible: usize,
    /// First settings row on screen, and how many fit -- the settings
    /// screen scrolls exactly the way the world list does. It used to
    /// squeeze however many rows there were into one panel instead,
    /// which was correct for any count and readable for none: at
    /// seventeen settings the rows had shrunk to a squint.
    settings_scroll: usize,
    settings_visible: usize,
    /// The page of the settings on screen. Its own scroll is
    /// `settings_scroll`, which goes back to the top whenever the page
    /// changes: a position in one page means nothing in another.
    settings_tab: SettingsTab,
    /// The same pair again for the key-bindings screen, which is the
    /// settings screen with bindings in it.
    ///
    /// **It had neither, and drew all eighteen rows at once.** The
    /// height they had to share shrank with every binding added, so the
    /// screen got quietly worse each time the game got a new key -- and
    /// the row a player wanted was never off the panel, only too thin
    /// to aim at. See `ListRows`.
    controls_scroll: usize,
    controls_visible: usize,
    /// What is extending the server, and the same scroll/selection pair
    /// every other list on this menu carries.
    ///
    /// Kept on the menu rather than in `MenuContext` because it arrives
    /// once, as a message, and nothing else in the client reads it --
    /// the server list is here for the same reason. What `main.rs` owns
    /// is the socket it came down.
    extensions: Extensions,
    extension_selected: usize,
    extension_scroll: usize,
    extension_visible: usize,
    pub screen: Screen,
    /// The three things a form is typed into.
    ///
    /// **`TextField` rather than `String`, since the day the fields
    /// grew a caret.** See `ui::field`: a `String` with `push` and
    /// `pop` on it is a field whose only edit is "add to the end", and
    /// every complaint about these fields was a consequence of that one
    /// fact.
    pub name_input: TextField,
    pub address_input: TextField,
    pub seed_input: TextField,
    /// What the new-world form will build. Kept on the menu rather than
    /// passed around, exactly like the name and the seed typed beside
    /// it, and reset with them when the form is opened.
    pub world_preset: Preset,
    /// Where on the planet the new-world form will lay it. Kept and reset
    /// exactly like the preset beside it. See `worldgen::Zone`.
    pub world_zone: Zone,
    /// How big a country the new-world form will draw. See
    /// `worldgen::Scale`.
    ///
    /// **The one choice on this form that is not better or worse.** The
    /// landforms are the planet at the Earth's size; the regional world
    /// is an archipelago where the next island is a walk rather than a
    /// voyage. Which of those a player wants is a question about the game
    /// they mean to play, which is what this form is for -- and it was a
    /// constant in `Worlds::create_in` that nobody could see.
    pub world_scale: Scale,
    /// How big the planet is, when the scale is a planet's: stepped on the
    /// same row as the scale (`step_scale`), because a planet of each size
    /// is a kind of world in the list rather than a question asked after
    /// it. See `worldgen::PlanetSize`.
    pub world_planet: PlanetSize,
    /// The edition a world made from this form is drawn in
    /// (`Edition::for_new_worlds`, read once a process). Kept on the menu
    /// rather than asked where it is used, so the form's line about the
    /// ball (`globe_help`) and the view from orbit agree with the server
    /// that will lay the world -- and so a test can stand the form in an
    /// edition without the environment.
    pub new_world_edition: Edition,
    /// The planet being looked at from orbit, while `Screen::Orbit` is up --
    /// and kept after, for the loading screen to show it turning. See
    /// `ui::orbit`.
    pub orbit: Option<crate::ui::orbit::Orbit>,
    /// How far the making of a new world has got while the connecting
    /// screen waits on it (`worldgen::making`): set by the event loop every
    /// frame from the generator's own record, and by a snapshot by hand.
    pub making: Option<(Stage, f64)>,
    /// How often the new world's ground moves on its own: off, rare (the
    /// default) or as in life. See `upheaval::Frequency` -- and
    /// `Worlds::set_ground_events`, which writes it beside the seed.
    pub world_events: Frequency,
    /// How thick the new world's meadow grows: «густота травы», chosen here
    /// and written beside the seed (`Worlds::set_grass`), never changed
    /// after. How far it is drawn is the graphics page's (`GrassReach`).
    pub world_grass: Density,
    /// Whether the world on the form -- the new one, or the one whose
    /// settings are open -- lets its player use the chat's commands. Off
    /// for a new world; see `World::commands`.
    pub world_commands: bool,
    /// Whether the world behind the pause screen can be opened to the
    /// network, and where it is open if it is. Set by `main.rs`.
    pub hosting: Hosting,
    /// Which pages of the book the world whose settings are open keeps.
    /// See `journal::Pages`. Filled from the world by `main.rs`, as the
    /// name and the commands are.
    pub world_pages: crate::ui::journal::Pages,
    /// Which row the line under the form is explaining: whichever was
    /// touched last.
    ///
    /// **A row rather than a flag**, and it grew from one because two
    /// booleans for three rows is a state that can say "both". One line
    /// explains the thing just changed, because a form with a help line
    /// under every row would push the buttons off a phone held sideways,
    /// and a line about the row the player is not looking at is a line
    /// nobody reads.
    explaining: FormRow,
    pub focus: Field,
    /// True while the name row of the settings screen is being typed
    /// into. The row turns into a text field and swallows keys.
    pub editing_username: bool,
    /// A name that was typed and not yet handed to the settings.
    ///
    /// **Because pressing Enter was load-bearing, and a phone has no
    /// reason to.** The name only reached `ClientSettings` through
    /// `Action::CommitUsername`, and the only two keys that sent it
    /// were Enter and Tab. On a desktop that is merely unusual; on a
    /// phone the soft keyboard is dismissed by tapping away from the
    /// field or by the back gesture, and neither is a key, so the
    /// player typed a name, left the screen the ordinary way, and the
    /// name was silently gone. Reported as "the username is not saved
    /// on the phone".
    ///
    /// So leaving the field now *keeps* what is in it, and the two
    /// ways of saying "never mind" -- Escape and Cancel -- are the only
    /// ways to throw it away. Kept here rather than written straight
    /// into the settings because the menu does not own them: it is
    /// drained at the point the settings are saved. See
    /// `take_typed_username`.
    username_pending: Option<String>,
    /// The window, in pixels.
    ///
    /// **The one thing the menu needs that is not a fraction.** Every
    /// other screen is laid out in interface space and never asks how
    /// many pixels that is; the arrangement screen shows the thumb
    /// controls at the size a finger actually is, which
    /// `platform::touch` works out in pixels from the screen's shorter
    /// side. Kept as a field set by the frame loop rather than carried
    /// in `MenuContext`, because most of the places that build a context
    /// have no window at all -- the snapshot tests draw the whole
    /// interface without one.
    window_px: (u32, u32),

    /// The arrangement being edited, while that screen is open.
    ///
    /// A working copy rather than the settings themselves, so the screen
    /// can be left without saving and the frame loop has one place to
    /// read the answer from.
    arrangement: crate::settings::TouchLayout,

    /// The interface size the drag was begun at.
    ///
    /// Carried because the pointer arrives without it and a control has
    /// to keep following the finger between presses. `None` means
    /// nothing is being carried.
    drag_scale: Option<f32>,

    /// Which control the finger has hold of, and how far the grab was
    /// from its middle, in pixels.
    ///
    /// The offset matters: without it a control jumps so that its middle
    /// is under the finger the instant it is touched, which reads as the
    /// button being snatched rather than picked up.
    dragging: Option<(ControlUnderHand, (f32, f32))>,

    /// Which finger is carrying it, when a finger is.
    ///
    /// **`None` means a mouse.** A mouse has one pointer and a press
    /// that lasts until a release, so `drag_scale` above is enough to
    /// say "something is being carried". A phone has neither: there are
    /// several fingers, any of them may be the one that let go, and the
    /// second finger to land must not steal a control the first is
    /// holding. So a finger's drag is owned by its id and is driven
    /// from [`Menu::arranging_touch`] alone -- `set_cursor` does not
    /// move it, which is what stops a thumb resting anywhere else on
    /// the glass from teleporting the button somebody is aiming.
    drag_finger: Option<crate::platform::TouchId>,

    /// The button last taken hold of on the arrangement screen: the one
    /// SMALLER and BIGGER size, and -- if it is one of the player's own --
    /// the one REMOVE takes away.
    ///
    /// **Chosen by taking hold of it, not by a mode.** A REMOVE that waited
    /// for a tap on the button to remove ("now tap the one to go") is a
    /// state the screen is in that the player has to remember, and on glass
    /// it is a drag waiting to happen: the tap that should remove a button
    /// moves it instead. Taking hold of a button is already the one thing
    /// anybody does to it here, so that is what chooses it, and it is drawn
    /// pressed while chosen (`hud::touch_controls`' `held`) so the player
    /// sees which one REMOVE means. **A shipped button is chosen too, now
    /// that a button has a size the player can set** -- for SMALLER and
    /// BIGGER, never for REMOVE: those are switched off, never removed, and
    /// REMOVE is not drawn while one of them is chosen.
    chosen_button: Option<usize>,

    /// The interface size and the lowest edge, in pixels, of the
    /// arrangement screen's title and buttons, as it was last drawn.
    ///
    /// Kept because a new button is placed by `apply` -- a tap on a row of
    /// the list of bindings -- which is handed neither, and the place it is
    /// given has to be clear of those buttons as they are drawn
    /// (`touch::room_for`): a control under DONE is grabbed by the finger
    /// that meant DONE.
    arranging_drawn: (f32, f32),

    /// The arrangement screen's own band -- its title, and its hint, RESET
    /// and DONE, the rows under them and the line under those -- as it was
    /// last drawn, in the controls' pixels: what the gauges' block may not be
    /// dragged onto (`drag_control`), so the screen's words and buttons are
    /// never under it. Two boxes, because the band can step down under the
    /// block while the title stays at the top, and one box round both would
    /// hold the block that is between them.
    arranging_band: [Option<crate::platform::touch::Placed>; 2],

    /// The action waiting for a key, if the player is rebinding one.
    /// While it is set the controls screen swallows the next keypress.
    rebinding: Option<crate::ui::keybinds::Action>,
    /// A one-line note under the list ("server added", "address is
    /// required"), cleared when the player navigates away.
    pub notice: Option<(Notice, bool)>,
    /// Cursor position in UI coordinates, or `None` if it has left the
    /// window.
    pub cursor: Option<(f32, f32)>,
    /// Which button the arrow keys have landed on, on the screens that
    /// are a plain list of buttons.
    ///
    /// Mutually exclusive with `cursor` by construction: moving the mouse
    /// clears it and pressing an arrow key clears the cursor. Two
    /// highlights on screen at once leaves the player unsure which one
    /// Enter would press.
    button_focus: Option<usize>,
    /// Where to go back to from the connecting and failure screens.
    came_from: Box<Screen>,
    /// Rebuilt by `build`; the hit-test targets for the current screen.
    hot: Vec<(Rect, Action)>,
    /// The boxes the text fields were drawn in, and how big their
    /// writing was.
    ///
    /// **Beside `hot` rather than folded into it, and remembered for
    /// the same reason.** A click on a field has to land on a
    /// *character*, and working out which one takes the rectangle, the
    /// value and the size it was lettered at -- see
    /// `widgets::caret_at_x`. The action alone cannot carry that, and
    /// re-deriving the rectangle when the click arrives would be a
    /// second copy of the layout: the whole point of `hot` is that the
    /// pass which draws is the pass which decides where things are.
    field_boxes: Vec<(Rect, Field)>,
    /// The content scale the last build lettered with, which is the
    /// other half of what `caret_at_x` needs.
    content_drawn: f32,
    /// Whether the platform's own editor owns the focused field.
    ///
    /// **A click must not move the caret while it does.** On Android
    /// the input method holds the text *and* the caret, and every edit
    /// arrives as a whole new line through the mirror (see
    /// `set_focused_text`), which leaves our caret at the end. A caret
    /// this side dropped somewhere by a tap would be drawn in the
    /// middle of the value and would then be wrong about where the next
    /// character is going -- a lie that looks like a feature. Set once
    /// a frame by the loop that runs the mirror.
    ime_owns_text: bool,
    /// Where the text caret is in its blink, in seconds, wrapped to one.
    ///
    /// **This carried the wrong comment for a long time.** It described
    /// "the control the player has picked up in the layout editor" --
    /// left behind when that editor was taken out, and orphaned onto the
    /// next field down. The editor is back (see `Screen::TouchControls`)
    /// and the state it needs is `dragging`, which says so itself.
    caret_phase: f32,

    // ---- the door ----
    /// The server password box. **Never written to `servers.toml`**: what
    /// is typed here goes to the keyring (`net::trust`) by way of the frame
    /// loop, which owns it.
    pub password_input: TextField,
    /// The window a server has open on this screen, if any.
    pub server_form: Option<crate::ui::server_form::ServerForm>,
    /// Who the next window is from, as the player knows the server: the
    /// name they gave the entry. See `ui::server_form` for why it is not
    /// the name the server calls itself.
    form_from: String,
    /// What the windows have to say back to the server.
    form_outbox: Vec<primitive_shared::protocol::ClientMessage>,
    form_events: Vec<FormEvent>,
    /// The client's side of the windows' rate limit
    /// (`primitive_shared::form::FORMS_PER_SECOND`): a server that opens
    /// more than this is ignored past it, so it cannot keep the keyboard
    /// from the player by reopening its window every tick.
    form_allowance: primitive_shared::form::Allowance,
    form_clock: std::time::Instant,
    /// When the last answer went, so a finger that bounces on SEND does not
    /// send it three times.
    last_answer: Option<std::time::Instant>,
    /// Where the menu goes back to when the window closes.
    before_form: Box<Screen>,
}

/// Longest name and address the form will accept. Both are generous;
/// the point is only that neither can grow without bound.
const MAX_NAME: usize = 32;
const MAX_ADDRESS: usize = 64;
/// A `u32` is ten digits at most; anything longer cannot be a seed.
const MAX_SEED_DIGITS: usize = 10;

/// The seed a seed box's digits stand for, or `None` for a box with
/// nothing a seed can be read from.
///
/// **Every ten digits the box accepts are a seed.** A `u32` stops at
/// 4294967295, and the box takes ten digits, so `9000000000` used to fail
/// `parse::<u32>` and the world was made from the settings' default seed
/// instead -- a different world from the one typed, without a word. A
/// number past the top is folded into the range, so each one is still its
/// own world and the same one every time it is typed.
pub fn seed_from_text(text: &str) -> Option<u32> {
    let value = text.trim().parse::<u64>().ok()?;
    Some(u32::try_from(value).unwrap_or((value ^ (value >> 32)) as u32))
}

/// A seed nobody chose: what a blank seed box makes a world from, and what
/// the roll button writes into it.
///
/// **The standard library's own random keys, stirred with the clock.** Every
/// `RandomState` is seeded from the operating system's randomness once per
/// process and stepped on for every one made after, so two rolls in one
/// second are two numbers and two machines rolling at once are two numbers.
///
/// Rejected: the clock alone, which is two identical worlds for two players
/// who press CREATE in the same second, and on some phones a clock that
/// steps in whole milliseconds; and a random-number crate, which is a
/// dependency for one number a world.
pub fn random_seed() -> u32 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_nanos());
    hasher.write_u128(now);
    let mixed = hasher.finish();
    (mixed ^ (mixed >> 32)) as u32
}

/// How much of a new world's making is done, 0 ..= 1, for the bar under
/// the connecting screen (`Menu::paint_making`): the server's four stages
/// a quarter each. The first chunks have the in-world loading bar of their
/// own and read as the whole.
fn making_share(stage: Stage, share: f64) -> f32 {
    let index = match stage {
        Stage::Landing => 0.0,
        Stage::Seam => 1.0,
        Stage::Rivers => 2.0,
        Stage::Spawn => 3.0,
        Stage::Chunks => return 1.0,
    };
    ((index + share.clamp(0.0, 1.0)) / 4.0) as f32
}

#[cfg(test)]
mod making_tests {
    use super::*;

    /// **The bar under a new world only ever grows**: through every stage
    /// in order, each from nothing to all of it, and never past the end.
    #[test]
    fn the_making_bar_grows_through_every_stage_and_never_runs_back() {
        let mut was = -1.0f32;
        for stage in Stage::ALL {
            for share in [0.0, 0.25, 0.5, 1.0] {
                let now = making_share(stage, share);
                assert!(now >= was, "{stage:?} at {share} drew the bar at {now}, back from {was}");
                assert!((0.0..=1.0).contains(&now), "{stage:?} at {share} drew the bar at {now}");
                was = now;
            }
        }
    }
}

/// What to say, in the language the player has chosen.
///
/// A free function taking the context rather than a method, so a screen
/// that already borrows `self` mutably to build itself can still ask.
fn say(ctx: &MenuContext, msg: Msg) -> &'static str {
    ctx.settings.language.text(msg)
}

/// What a screen with nothing on it should say, and why it is empty.
///
/// Three different sentences, and telling them apart is the whole
/// value of the screen: the answer has not arrived yet, the server
/// runs nothing, or nothing *could* be run here. A fourth was missing
/// -- see `Msg::ExtensionsNoLoaderPhone`.
///
/// A free function taking the fact rather than reading it, so that both
/// answers are reachable from a test on one machine: `loads_mods` is a
/// compile-time constant in the game and a parameter here.
fn empty_extensions_line(extensions: &Extensions, loads_mods: bool) -> Msg {
    match extensions {
        Extensions::Unasked | Extensions::Waiting => Msg::ExtensionsAsking,
        Extensions::Known(list) if list.native_api.is_none() && !list.scripts_supported => {
            if loads_mods {
                Msg::ExtensionsNoLoader
            } else {
                Msg::ExtensionsNoLoaderPhone
            }
        }
        Extensions::Known(_) => Msg::ExtensionsNone,
    }
}

/// Whether this build could load a native mod at all.
///
/// **A fact about the package, not about the server it is talking to.**
/// `primitive_client/Cargo.toml` asks for the server's `mods` feature on
/// every target *except* Android, because a mod is a library a player
/// drops into a folder and an APK has no folder an ordinary person can
/// reach -- so a phone reports no native loader for a reason that has
/// nothing to do with the world being local. The screen has to say
/// which of the two it is looking at: "this world runs inside the game"
/// reads as "join a server and you will get mods", and on a phone that
/// is only half true, because the half that runs the mods is not in the
/// package.
///
/// Compiled out rather than detected, and deliberately not
/// `lang::touch_primary`: `PRIMITIVE_TOUCH_UI=1` lays a desktop out for
/// a thumb, and that desktop still loads mods.
///
/// **`PRIMITIVE_NO_MODS_UI=1` says the phone's answer on a desktop**,
/// and it is here for the same reason `PRIMITIVE_TOUCH_UI` is: without
/// it this sentence is a string only an APK can print, on a screen only
/// a paused world can open, on a device nobody can drive -- which is to
/// say it would ship having never been looked at. With it,
/// `ui::snapshot` draws the picture. It changes nothing else: whether a
/// mod is *loaded* is decided by what the server answers, not by this.
fn this_build_loads_mods() -> bool {
    static ANSWER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ANSWER.get_or_init(|| {
        !cfg!(target_os = "android") && std::env::var_os("PRIMITIVE_NO_MODS_UI").is_none()
    })
}

/// What to call an extension point, on the row and in the pane.
fn kind_msg(kind: primitive_shared::protocol::ExtensionKind) -> Msg {
    match kind {
        primitive_shared::protocol::ExtensionKind::Script => Msg::ExtensionScript,
        primitive_shared::protocol::ExtensionKind::Native => Msg::ExtensionNative,
    }
}

/// How many characters of `scale` fit across `width`, for
/// `widgets::wrap` -- which counts in characters because the font's
/// advance is one constant. See `engine::font`, and the note there on
/// why proportional widths were rejected.
fn chars_that_fit(width: f32, scale: f32) -> usize {
    let per_char = widgets::measure("x", scale).max(1e-4);
    ((width / per_char) as usize).max(8)
}

/// What to call a world type on the new-world form.
///
/// A function rather than a method on `Preset`, because `Preset` lives
/// in the shared crate and the shared crate does not speak four
/// languages -- `Preset::name` is the identifier a file is written with,
/// and this is the label a person reads.
fn preset_label(preset: Preset) -> Msg {
    match preset {
        Preset::Normal => Msg::PresetNormal,
        Preset::Test => Msg::PresetTest,
    }
}

/// ...and the line under it saying what that means.
fn preset_help(preset: Preset) -> Msg {
    match preset {
        Preset::Normal => Msg::PresetNormalHelp,
        Preset::Test => Msg::PresetTestHelp,
    }
}

/// What to call a zone on the new-world form. A function here for
/// `preset_label`'s reason: the shared crate does not speak four languages.
fn zone_label(zone: Zone) -> Msg {
    match zone {
        Zone::Tropics => Msg::ZoneTropics,
        Zone::DryBelt => Msg::ZoneDryBelt,
        Zone::Temperate => Msg::ZoneTemperate,
        Zone::North => Msg::ZoneNorth,
    }
}

/// ...and the line under the form saying what living there means.
fn zone_help(zone: Zone) -> Msg {
    match zone {
        Zone::Tropics => Msg::ZoneTropicsHelp,
        Zone::DryBelt => Msg::ZoneDryBeltHelp,
        Zone::Temperate => Msg::ZoneTemperateHelp,
        Zone::North => Msg::ZoneNorthHelp,
    }
}

fn scale_label(scale: Scale, planet: PlanetSize) -> Msg {
    match scale {
        Scale::Planet => match planet {
            PlanetSize::Small => Msg::PlanetSmall,
            PlanetSize::Medium => Msg::PlanetMedium,
            PlanetSize::Large => Msg::PlanetLarge,
            PlanetSize::Earth => Msg::PlanetEarth,
        },
        // **The landforms are a plane now**, and say so: their old line
        // called them a planet, which since the planets is the one thing
        // they are not -- they go on for ever.
        Scale::Landforms => Msg::ScaleEndless,
        Scale::Earth => Msg::ScaleEarth,
        Scale::Regional => Msg::ScaleRegional,
    }
}

/// What to call how often the ground moves, on the new-world form.
fn events_label(frequency: Frequency) -> Msg {
    match frequency {
        Frequency::Off => Msg::GroundStill,
        Frequency::Rare => Msg::GroundRare,
        Frequency::Lifelike => Msg::GroundLifelike,
    }
}

/// What to call how thick a world's meadow grows, on the new-world form.
fn grass_label(density: Density) -> Msg {
    match density {
        Density::Off => Msg::Off,
        Density::Sparse => Msg::GrassSparse,
        Density::Thick => Msg::GrassThick,
        Density::Lush => Msg::GrassLush,
    }
}

fn recipes_help(on: bool) -> Msg {
    if on {
        Msg::RecipeBookOnHelp
    } else {
        Msg::RecipeBookOffHelp
    }
}

fn give_help(on: bool) -> Msg {
    if on {
        Msg::GivePageOnHelp
    } else {
        Msg::GivePageOffHelp
    }
}

fn commands_help(on: bool) -> Msg {
    if on {
        Msg::CommandsOnHelp
    } else {
        Msg::CommandsOffHelp
    }
}

fn events_help(frequency: Frequency) -> Msg {
    match frequency {
        Frequency::Off => Msg::GroundStillHelp,
        Frequency::Rare => Msg::GroundRareHelp,
        Frequency::Lifelike => Msg::GroundLifelikeHelp,
    }
}

/// The line under the form for a scale: for a planet, **how long the walk
/// round its equator is**, which is the one number a person choosing a size
/// can picture. Held to `PlanetSize::hours_round_on_foot` by
/// `every_planet_says_how_long_the_walk_round_it_is`.
fn scale_help(scale: Scale, planet: PlanetSize) -> Msg {
    match scale {
        Scale::Planet => match planet {
            PlanetSize::Small => Msg::PlanetSmallHelp,
            PlanetSize::Medium => Msg::PlanetMediumHelp,
            PlanetSize::Large => Msg::PlanetLargeHelp,
            PlanetSize::Earth => Msg::PlanetEarthHelp,
        },
        Scale::Landforms => Msg::ScaleEndlessHelp,
        Scale::Earth => Msg::ScaleEarthHelp,
        Scale::Regional => Msg::ScaleRegionalHelp,
    }
}

/// **The line a globe adds under the size**: that its parallels shorten
/// toward the poles, said as the one fact a player can picture -- the circle
/// at sixty degrees is half the equator. Only where it is true and only
/// where the size is being chosen: a planet's size row, in the `Globe`
/// edition. A cylinder's sixtieth parallel is as long as its equator, and
/// saying otherwise under its size would be the first lie the world told.
///
/// Rejected: **a row of its own on the form**, an edition stepper. The
/// edition is not the player's to choose -- every later one is the earlier
/// one and more, and a new world is always the newest -- so a control
/// for it would be a question with one right answer.
fn globe_help(explaining: FormRow, scale: Scale, edition: Edition) -> Option<Msg> {
    (explaining == FormRow::Scale && scale == Scale::Planet && edition >= Edition::Globe).then_some(Msg::PlanetGlobeHelp)
}

/// The next scale along, wrapping.
///
/// **Newest first, which is the other way round from `Scale::ALL`.** That
/// list is oldest-first because it is a history; this is a control, and a
/// control that opens on the newest generator should step to the
/// second-newest when it is pressed once, not back through two versions
/// of the world to the archipelago.
///
/// **The planets first, largest first, then the planes.** A planet of each
/// size is a kind of world on this row rather than a second row under it:
/// one stepper, seven worlds, and the line under the form says what each
/// is -- for a planet, the walk round it. The Earth is first because it is
/// the default and the country the game was built in (`PlanetSize`); the
/// sizes step down from it toward the afternoon's walk, and past the
/// smallest are the endless plane and the two older worlds.
fn step_scale(scale: Scale, planet: PlanetSize, delta: i32) -> (Scale, PlanetSize) {
    const ORDER: [(Scale, PlanetSize); 7] = [
        (Scale::Planet, PlanetSize::Earth),
        (Scale::Planet, PlanetSize::Large),
        (Scale::Planet, PlanetSize::Medium),
        (Scale::Planet, PlanetSize::Small),
        (Scale::Landforms, PlanetSize::Earth),
        (Scale::Earth, PlanetSize::Earth),
        (Scale::Regional, PlanetSize::Earth),
    ];
    let here = if scale == Scale::Planet { (scale, planet) } else { (scale, PlanetSize::Earth) };
    let at = ORDER.iter().position(|&s| s == here).unwrap_or(0) as i32;
    let count = ORDER.len() as i32;
    ORDER[(at + delta).rem_euclid(count) as usize]
}

/// What a world's row says about it under its name.
///
/// **Four facts, and the order is the order they are asked in.** When
/// was I last here; how long did I live there and what time of year is
/// it now; how much disk is this; and, last because it is the one a
/// player rarely wants, which seed it was made from. Last is also where
/// the truncation starts, and that is the same decision: a row too
/// narrow for all of it loses the seed rather than the date.
///
/// A world nobody has opened says so and stops -- a row reading "day 1,
/// spring, 4 kB" about a folder that has never been entered is four
/// facts and no information.
fn world_detail(world: &worlds::World, now: u64, language: Language) -> String {
    let say = |msg: Msg| language.text(msg);
    let mut parts: Vec<String> = Vec::new();
    match world.played_on() {
        Some(date) => {
            parts.push(world.played_description(now, language));
            parts.push(date);
        }
        None => parts.push(say(Msg::NeverPlayed).to_string()),
    }
    if let (Some(day), Some(season)) = (world.day(), world.season()) {
        parts.push(format!("{} {day}, {}", say(Msg::Day), say(season_name(season))));
    }
    if world.bytes > 0 {
        parts.push(worlds::size_description(world.bytes));
    }
    if let Some(seed) = world.seed {
        parts.push(format!("{} {seed}", say(Msg::SeedShort)));
    }
    // Three spaces between facts rather than a bullet: the font has no
    // middle dot, and a comma would read as part of the fact before it.
    parts.join("   ")
}

fn season_name(season: primitive_shared::season::Season) -> Msg {
    use primitive_shared::season::Season;
    match season {
        Season::Spring => Msg::SeasonSpring,
        Season::Summer => Msg::SeasonSummer,
        Season::Autumn => Msg::SeasonAutumn,
        Season::Winter => Msg::SeasonWinter,
    }
}

/// A one-line note under a list.
///
/// Two kinds because the notes come from two places: fixed phrases the
/// language table knows ("please enter an address"), and lines built
/// around a name the player typed ("saved My Server"), which no table
/// can hold. A `Translated` note is resolved when it is *drawn*, so it
/// follows a language change instead of freezing in the old one.
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum Notice {
    Text(String),
    Translated(Msg),
}

impl From<String> for Notice {
    fn from(text: String) -> Self {
        Notice::Text(text)
    }
}

impl Menu {
    pub fn new(servers: ServerList) -> Self {
        Self {
            servers,
            selected: 0,
            world_selected: 0,
            world_count: 0,
            world_scroll: 0,
            server_scroll: 0,
            server_visible: 0,
            world_visible: 1,
            settings_scroll: 0,
            settings_visible: 1,
            settings_tab: SettingsTab::Game,
            controls_scroll: 0,
            controls_visible: 1,
            extensions: Extensions::Unasked,
            extension_selected: 0,
            extension_scroll: 0,
            extension_visible: 1,
            screen: Screen::Main,
            name_input: TextField::new(),
            address_input: TextField::new(),
            seed_input: TextField::new(),
            world_preset: Preset::Normal,
            world_zone: Zone::Temperate,
            world_scale: Scale::default(),
            world_planet: PlanetSize::default(),
            new_world_edition: Edition::for_new_worlds(),
            orbit: None,
            making: None,
            world_events: Frequency::default(),
            world_grass: Density::default(),
            world_commands: false,
            hosting: Hosting::default(),
            world_pages: crate::ui::journal::Pages::default(),
            explaining: FormRow::default(),
            focus: Field::Name,
            editing_username: false,
            username_pending: None,
            window_px: (1280, 720),
            arrangement: crate::settings::TouchLayout::default(),
            dragging: None,
            drag_scale: None,
            drag_finger: None,
            chosen_button: None,
            // Until the screen is drawn: its interface size unknown, and
            // a third of the way down as the edge of its buttons, which
            // is where they stand at INTERFACE SIZE 1.
            arranging_drawn: (1.0, 720.0 / 3.0),
            arranging_band: [None; 2],
            rebinding: None,
            notice: None,
            cursor: None,
            button_focus: None,
            came_from: Box::new(Screen::Main),
            hot: Vec::new(),
            field_boxes: Vec::new(),
            content_drawn: 1.0,
            ime_owns_text: false,
            caret_phase: 0.0,
            password_input: TextField::new(),
            server_form: None,
            form_from: String::new(),
            form_outbox: Vec::new(),
            form_events: Vec::new(),
            form_allowance: primitive_shared::form::Allowance::new(
                primitive_shared::form::FORMS_PER_SECOND,
                primitive_shared::form::FORM_BURST,
            ),
            form_clock: std::time::Instant::now(),
            last_answer: None,
            before_form: Box::new(Screen::Main),
        }
    }

    /// Moves the mouse pointer, taking the highlight away from the
    /// keyboard.
    /// Tells the menu how big the window is, in pixels.
    ///
    /// Only the arrangement screen reads it; see the field.
    /// Told once a frame whether the platform's editor holds the
    /// focused field. See the field of the same name.
    pub fn set_ime_owns_text(&mut self, owns: bool) {
        self.ime_owns_text = owns;
    }

    pub fn set_screen_size(&mut self, width: u32, height: u32) {
        self.window_px = (width.max(1), height.max(1));
    }

    /// The arrangement as it stands, for the caller to save and apply.
    pub fn arrangement(&self) -> crate::settings::TouchLayout {
        self.arrangement
    }

    /// Starts the arrangement screen from what the player already has.
    ///
    /// A copy, so that leaving without saving leaves the settings alone
    /// -- and so the frame loop has exactly one place to read the
    /// answer back from.
    pub fn begin_arranging(&mut self, from: crate::settings::TouchLayout) {
        self.arrangement = from;
        self.dragging = None;
    }

    /// Whether the arrangement screen is the one on the glass.
    pub fn is_arranging(&self) -> bool {
        matches!(self.screen, Screen::TouchControls)
    }

    pub fn set_cursor(&mut self, position: Option<(f32, f32)>) {
        self.cursor = position;
        if position.is_some() {
            self.button_focus = None;
        }
        // A control that is being held follows the pointer here rather
        // than through a second call from the frame loop, so that the
        // drag cannot be one frame behind the finger -- and so that
        // there is no way to move the cursor and forget to move what it
        // is carrying.
        if let (Some(at), Some(scale)) = (position, self.drag_scale) {
            self.drag_control(at, scale);
        }
        // The globe turns under a held mouse the same way.
        if let (Some(at), Some(orbit)) = (position, self.orbit.as_mut()) {
            orbit.drag(at);
        }
        // ...and the hexagon under it is lit, which the screen's key reads.
        if let Some(orbit) = self.orbit.as_mut() {
            orbit.hover = position.filter(|&(x, y)| orbit.area.contains(x, y));
        }
    }

    /// Takes hold of whatever control is under the pointer.
    ///
    /// Returns whether anything was picked up, so the caller knows
    /// whether the press was spent on a control or should fall through.
    pub fn grab_at_cursor(&mut self, ui_scale: f32) -> bool {
        let Some(at) = self.cursor else {
            return false;
        };
        if self.grab_control(at, ui_scale) {
            self.drag_scale = Some(ui_scale);
            true
        } else {
            false
        }
    }

    /// The buttons the arrow keys walk, on screens that are just a
    /// vertical stack of them.
    fn focus_actions(&self) -> Vec<Action> {
        match self.screen {
            Screen::Main => [
                Action::OpenWorlds,
                Action::OpenServers,
                Action::OpenSettings,
                Action::OpenCredits,
                Action::Quit,
            ]
            .into_iter()
            .filter(|action| crate::brand::CREDITS || *action != Action::OpenCredits)
            .collect(),
            Screen::Paused => self.paused_entries().into_iter().map(|(_, action)| action).collect(),
            _ => Vec::new(),
        }
    }

    fn move_button_focus(&mut self, delta: i32) {
        let count = self.focus_actions().len() as i32;
        if count == 0 {
            return;
        }
        self.button_focus = Some(match self.button_focus {
            Some(current) => (((current as i32 + delta) % count + count) % count) as usize,
            // Nothing focused yet: forwards goes to the first entry,
            // backwards to the last.
            //
            // This used to treat "nothing" as index -1 and fall through
            // to the same arithmetic, which got Down right and Up wrong:
            // -1 - 1 wraps to `count - 2`, so pressing Up on a fresh
            // menu skipped the last entry and landed on the one above
            // it. The menu had three items when that was written, so it
            // looked like an off-by-one nobody could see.
            None if delta < 0 => (count - 1) as usize,
            None => 0,
        });
        // The keyboard now owns the highlight.
        self.cursor = None;
    }

    pub fn tick(&mut self, dt: f32) {
        self.caret_phase = (self.caret_phase + dt).rem_euclid(1.0);
        if let Some(orbit) = self.orbit.as_mut() {
            orbit.tick(dt);
        }
    }

    /// A finger on the orbit's globe, from the moment it lands, before
    /// `touch::Pointer` can turn it into a click -- the arrangement editor's
    /// exception (`arranging_touch`), for its reason: the globe is dragged,
    /// pinched and tapped, and `Pointer` decides on the lift and swallows a
    /// finger that travelled. A finger that lands off the globe is not
    /// taken, and goes on to press whatever button it is on.
    pub fn orbit_touch(&mut self, id: crate::platform::TouchId, phase: crate::platform::TouchPhase, at: (f32, f32)) -> bool {
        if self.screen != Screen::Orbit {
            return false;
        }
        // A finger landing on a button over the globe -- its + and -, its
        // style -- is the button's, not a turn.
        if phase == crate::platform::TouchPhase::Started && self.hot.iter().any(|(rect, _)| rect.contains(at.0, at.1)) {
            return false;
        }
        self.orbit.as_mut().is_some_and(|orbit| orbit.touch(id, phase, at))
    }

    fn caret_visible(&self) -> bool {
        self.caret_phase < 0.55
    }

    /// The notice as drawable text, in the current language.
    fn notice_line(&self, ctx: &MenuContext) -> Option<(String, bool)> {
        self.notice.as_ref().map(|(notice, good)| {
            let text = match notice {
                Notice::Text(text) => text.clone(),
                Notice::Translated(msg) => say(ctx, *msg).to_string(),
            };
            (text, *good)
        })
    }

    pub fn selected_entry(&self) -> Option<&ServerEntry> {
        self.servers.servers.get(self.selected)
    }

    /// How many worlds the last `build` was given, so key handling can
    /// bound the selection without being handed the list again.
    fn set_world_count(&mut self, count: usize) {
        self.world_count = count;
        if self.world_selected >= count {
            self.world_selected = count.saturating_sub(1);
        }
        // Deleting the world you were scrolled to must not leave the
        // list parked below its own end, staring at blank rows.
        self.world_scroll = self.clamp_scroll(self.world_scroll as i32);
    }

    pub fn move_world_selection(&mut self, delta: i32) {
        let count = self.world_count as i32;
        if count == 0 {
            return;
        }
        self.world_selected = (((self.world_selected as i32 + delta) % count + count) % count) as usize;
        self.show_world();
    }

    /// The wheel, on whichever screen is up.
    ///
    /// One entry point rather than the caller knowing which lists
    /// scroll: the window event arrives with no idea what is on screen,
    /// and every screen that grows a list later should start scrolling
    /// without anybody touching `main`.
    pub fn scroll(&mut self, rows: i32) {
        if self.screen == Screen::Orbit {
            if let Some(orbit) = self.orbit.as_mut() {
                orbit.wheel(-rows as f32);
            }
            return;
        }
        match self.screen {
            Screen::Worlds => self.scroll_worlds(rows),
            Screen::Settings => self.scroll_settings(rows),
            // ...and the bindings, which reach this the same two ways
            // the settings do: a wheel, and a thumb drag, which the
            // backend turns into a wheel before it ever gets here (see
            // `touch::Gesture::Scrolled` in `lib.rs`). So a phone got a
            // scrollable bindings list without a control of its own.
            Screen::Controls | Screen::PickTouchKey => self.scroll_controls(rows),
            Screen::Servers => self.scroll_servers(rows),
            Screen::Extensions => self.scroll_extensions(rows),
            // A row of a server's window is a finger tall on a phone, so
            // one step of the wheel -- or one notch of a thumb drag -- moves
            // it about a row.
            Screen::ServerForm => {
                if let Some(form) = self.server_form.as_mut() {
                    form.scroll_by(rows as f32 * 0.12);
                }
            }
            _ => {}
        }
    }

    /// Scrolls the extensions list; same shape as `scroll_worlds`, and
    /// the same rule -- the wheel looks around the list and the arrow
    /// keys choose in it.
    pub fn scroll_extensions(&mut self, rows: i32) {
        self.extension_scroll = self.clamp_extension_scroll(self.extension_scroll as i32 + rows);
    }

    /// See `clamp_scroll` -- the same rule, for the extensions list.
    fn clamp_extension_scroll(&self, wanted: i32) -> usize {
        let last = self
            .extensions
            .items()
            .len()
            .saturating_sub(self.extension_visible.max(1)) as i32;
        wanted.clamp(0, last.max(0)) as usize
    }

    /// Brings the highlighted extension into the window. `show_world`,
    /// for the third list.
    fn show_extension(&mut self) {
        let visible = self.extension_visible.max(1);
        if self.extension_selected < self.extension_scroll {
            self.extension_scroll = self.extension_selected;
        } else if self.extension_selected >= self.extension_scroll + visible {
            self.extension_scroll = self.extension_selected + 1 - visible;
        }
        self.extension_scroll = self.clamp_extension_scroll(self.extension_scroll as i32);
    }

    /// Moves the highlight, wrapping, and does nothing at all on an
    /// empty list -- which is the ordinary state of this one.
    pub fn move_extension_selection(&mut self, delta: i32) {
        let count = self.extensions.items().len() as i32;
        if count == 0 {
            return;
        }
        self.extension_selected =
            (((self.extension_selected as i32 + delta) % count + count) % count) as usize;
        self.show_extension();
    }

    /// What the server said about what is extending it.
    ///
    /// Handed in by `main.rs`, which owns the connection. The selection
    /// is pulled back inside the new list rather than left where it was:
    /// a reconnect to a server with fewer mods on it would otherwise
    /// highlight a row that is not there, and the detail pane would be
    /// blank with no row to explain it.
    pub fn set_extensions(&mut self, list: primitive_shared::protocol::ExtensionList) {
        self.extension_selected = self
            .extension_selected
            .min(list.items.len().saturating_sub(1));
        self.extensions = Extensions::Known(list);
        self.extension_scroll = self.clamp_extension_scroll(self.extension_scroll as i32);
    }

    /// Throws the list away, because it described a server this client
    /// is no longer talking to.
    ///
    /// **The failure this prevents is a screen that lies quietly**: a
    /// player who leaves one server for another and opens this screen
    /// would be shown the first server's mods, correct-looking and
    /// wrong, until the second server's answer happened to arrive.
    pub fn forget_extensions(&mut self) {
        self.extensions = Extensions::Unasked;
        self.extension_selected = 0;
        self.extension_scroll = 0;
    }

    /// Whether the screen is still waiting on an answer, so `main.rs`
    /// knows whether asking again would be a repeat.
    pub fn extensions_awaited(&self) -> bool {
        matches!(self.extensions, Extensions::Waiting)
    }

    /// Scrolls the server list; same shape as `scroll_worlds`.
    pub fn scroll_servers(&mut self, rows: i32) {
        self.server_scroll = self.clamp_server_scroll(self.server_scroll as i32 + rows);
    }

    /// Scrolls the world list without moving the selection.
    ///
    /// The two are deliberately separate: the wheel looks around the
    /// list and the arrow keys choose in it. Moving the selection with
    /// the wheel is how a player scrolls past the world they meant to
    /// open, presses Enter and loads a different one.
    pub fn scroll_worlds(&mut self, rows: i32) {
        self.world_scroll = self.clamp_scroll(self.world_scroll as i32 + rows);
    }

    /// Scrolls the settings list; same shape as `scroll_worlds`.
    pub fn scroll_settings(&mut self, rows: i32) {
        self.settings_scroll = self.clamp_settings_scroll(self.settings_scroll as i32 + rows);
    }

    /// Turns the settings to a page, at its top.
    ///
    /// **A name being typed is kept**, exactly as leaving the screen keeps
    /// it (`keep_typed_username`): the field is on GAME, and a tab pressed
    /// with the caret in it is the player moving on, not changing their
    /// mind.
    pub fn show_settings_tab(&mut self, tab: SettingsTab) {
        if tab != self.settings_tab {
            self.keep_typed_username();
            self.settings_tab = tab;
            self.settings_scroll = 0;
        }
    }

    /// The page on screen -- for the tests and the snapshot tool; the
    /// game itself only ever turns the page.
    #[cfg(test)]
    pub fn settings_tab(&self) -> SettingsTab {
        self.settings_tab
    }

    /// See `clamp_scroll` -- the same rule, for the server list.
    fn clamp_server_scroll(&self, wanted: i32) -> usize {
        let last = self
            .servers
            .servers
            .len()
            .saturating_sub(self.server_visible.max(1)) as i32;
        wanted.clamp(0, last.max(0)) as usize
    }

    /// Brings the selected server into the window. The world list's
    /// `show_world`, for the other list.
    fn show_server(&mut self) {
        let visible = self.server_visible.max(1);
        if self.selected < self.server_scroll {
            self.server_scroll = self.selected;
        } else if self.selected >= self.server_scroll + visible {
            self.server_scroll = self.selected + 1 - visible;
        }
        self.server_scroll = self.clamp_server_scroll(self.server_scroll as i32);
    }

    /// Scrolls the key-bindings list; same shape as `scroll_settings`.
    pub fn scroll_controls(&mut self, rows: i32) {
        self.controls_scroll = self.clamp_controls_scroll(self.controls_scroll as i32 + rows);
    }

    /// See `clamp_scroll` -- the same rule, for the settings list.
    fn clamp_settings_scroll(&self, wanted: i32) -> usize {
        let last = self.settings_tab.row_count().saturating_sub(self.settings_visible.max(1)) as i32;
        wanted.clamp(0, last.max(0)) as usize
    }

    /// See `clamp_scroll` -- the same rule, for the key-bindings list.
    fn clamp_controls_scroll(&self, wanted: i32) -> usize {
        let last = crate::ui::keybinds::Action::ALL
            .len()
            .saturating_sub(self.controls_visible.max(1)) as i32;
        wanted.clamp(0, last.max(0)) as usize
    }

    /// The furthest down the list may be scrolled: far enough to put the
    /// last row on screen and not one row further.
    ///
    /// Overscrolling past the end is the thing every list gets wrong in
    /// the same way -- a page of blank rows below the last one, and the
    /// player wondering whether the world they are looking for failed to
    /// load.
    fn clamp_scroll(&self, wanted: i32) -> usize {
        let last = self.world_count.saturating_sub(self.world_visible) as i32;
        wanted.clamp(0, last.max(0)) as usize
    }

    /// Brings the selected row into the window, moving the list as
    /// little as it takes.
    ///
    /// Not "centre it": a list that recentres on every keypress is one
    /// where nothing on screen stays where the player last saw it. Only
    /// the row that has just left the window moves it, and only by
    /// enough to bring it back.
    fn show_world(&mut self) {
        let visible = self.world_visible.max(1);
        if self.world_selected < self.world_scroll {
            self.world_scroll = self.world_selected;
        } else if self.world_selected >= self.world_scroll + visible {
            self.world_scroll = self.world_selected + 1 - visible;
        }
        self.world_scroll = self.clamp_scroll(self.world_scroll as i32);
    }

    pub fn move_selection(&mut self, delta: i32) {
        let count = self.servers.servers.len() as i32;
        if count == 0 {
            return;
        }
        // Wraps, so holding a direction doesn't dead-end.
        self.selected = (((self.selected as i32 + delta) % count + count) % count) as usize;
        // ...and the view follows it, now that the view is a thing of
        // its own. See `show_server`.
        self.show_server();
    }

    /// Hit-tests the cursor against this frame's widgets.
    fn hovered(&self) -> Option<&Action> {
        let (x, y) = self.cursor?;
        self.hot
            .iter()
            .find(|(rect, _)| rect.contains(x, y))
            .map(|(_, action)| action)
    }

    /// A click at the current cursor position.
    pub fn click(&mut self) -> Option<Action> {
        // On the orbit a press that is not on a button is on the globe: it
        // turns it if it travels and picks a place if it does not (see
        // `release_control`).
        if self.screen == Screen::Orbit && self.hovered().is_none() {
            if let (Some(at), Some(orbit)) = (self.cursor, self.orbit.as_mut()) {
                orbit.press(at, None);
            }
            return None;
        }
        let action = self.hovered().cloned()?;
        Some(self.apply(action))
    }

    /// A key press. Returns an action if this key means one on this
    /// screen; `None` if it was consumed (text entry) or ignored.
    pub fn key(&mut self, key: Key) -> Option<Action> {
        match &self.screen {
            // The controls screen deliberately handles almost nothing
            // here. While it is listening the raw keypress is what the
            // player is *choosing*, and it is taken by `awaiting_key`
            // before this is ever reached; Escape backs out either way.
            Screen::TouchControls => match key {
                // Nothing else: this screen is a finger, and the only
                // key that matters is the one that leaves it.
                //
                // Through `apply`, like every arm around it. Returning
                // the action unapplied runs the caller's side of Back
                // and leaves `self.screen` where it was, so the screen
                // never closes -- which is what the first version of
                // this line did.
                Key::Escape => Some(self.apply(Action::Back)),
                _ => None,
            },
            // The bindings list's twin, with nothing listening for a key:
            // Escape leaves, the arrows scroll.
            Screen::PickTouchKey => match key {
                Key::Escape => Some(self.apply(Action::Back)),
                Key::Up => {
                    self.scroll_controls(-1);
                    None
                }
                Key::Down => {
                    self.scroll_controls(1);
                    None
                }
                _ => None,
            },
            Screen::Controls => match key {
                Key::Escape => Some(self.apply(Action::Back)),
                // The arrows move the view, not a highlight -- the
                // settings screen's rule, for the same reason: nothing
                // here is "chosen", so a highlight would be a promise
                // Enter cannot keep.
                //
                // **Safe only because of where this is called from.**
                // While a binding is being listened for, the raw key is
                // what the player is choosing, and `lib.rs` takes it
                // through `awaiting_key` before `key` is ever reached.
                // So Up is a scroll here and a binding there, and this
                // arm cannot steal the capture.
                Key::Up => {
                    self.scroll_controls(-1);
                    None
                }
                Key::Down => {
                    self.scroll_controls(1);
                    None
                }
                _ => None,
            },
            // Escape puts a held control down before it leaves, so the
            // way out of "I picked the wrong one up" is the key already
            // in the player's hand rather than a rule to learn.
            Screen::Main | Screen::Paused => match key {
                Key::Up => {
                    self.move_button_focus(-1);
                    None
                }
                Key::Down => {
                    self.move_button_focus(1);
                    None
                }
                Key::Enter => {
                    let action = self.focus_actions().get(self.button_focus?).cloned()?;
                    Some(self.apply(action))
                }
                Key::Escape => Some(if matches!(self.screen, Screen::Paused) {
                    Action::Resume
                } else {
                    Action::Quit
                }),
                _ => None,
            },

            Screen::Orbit => {
                let world = self.orbit.as_ref().map(|orbit| orbit.world)?;
                match key {
                    Key::Escape => Some(self.apply(Action::LandAnywhere(world))),
                    Key::Enter if self.orbit_can_land() => Some(self.apply(Action::Land(world))),
                    _ => None,
                }
            }

            Screen::Servers => match key {
                Key::Up => {
                    self.move_selection(-1);
                    None
                }
                Key::Down => {
                    self.move_selection(1);
                    None
                }
                Key::Enter if !self.servers.servers.is_empty() => {
                    Some(self.apply(Action::Connect(self.selected)))
                }
                Key::Escape => Some(self.apply(Action::Back)),
                Key::Char('a') | Key::Char('A') => Some(self.apply(Action::Add)),
                Key::Char('e') | Key::Char('E') if !self.servers.servers.is_empty() => {
                    Some(self.apply(Action::Edit(self.selected)))
                }
                Key::Delete { .. } if !self.servers.servers.is_empty() => {
                    Some(self.apply(Action::Delete(self.selected)))
                }
                _ => None,
            },

            Screen::Worlds => match key {
                Key::Up => {
                    self.move_world_selection(-1);
                    None
                }
                Key::Down => {
                    self.move_world_selection(1);
                    None
                }
                Key::Enter if self.world_count > 0 => {
                    Some(self.apply(Action::PlayWorld(self.world_selected)))
                }
                Key::Escape => Some(self.apply(Action::Back)),
                Key::Char('n') | Key::Char('N') => Some(self.apply(Action::NewWorld)),
                // R and C, not F2 and Ctrl-C: this menu's keys are all
                // single letters (A and E on the server list, N here),
                // and a screen that learned a function key for one of
                // its six buttons would be a screen with two habits.
                Key::Char('r') | Key::Char('R') if self.world_count > 0 => {
                    Some(self.apply(Action::RenameWorld(self.world_selected)))
                }
                Key::Char('c') | Key::Char('C') if self.world_count > 0 => {
                    Some(self.apply(Action::CopyWorld(self.world_selected)))
                }
                Key::Delete { .. } if self.world_count > 0 => {
                    Some(self.apply(Action::AskDeleteWorld(self.world_selected)))
                }
                _ => None,
            },

            Screen::Editing(_) | Screen::CreatingWorld | Screen::RenamingWorld(_) | Screen::ChoosingName => {
                let save = match self.screen {
                    Screen::CreatingWorld => Action::CreateWorld,
                    Screen::RenamingWorld(index) => Action::CommitRename(index),
                    Screen::ChoosingName => Action::CommitName,
                    _ => Action::Save,
                };
                match key {
                    Key::Tab => self.cycle_field(),
                    // An empty box is not a name: Enter on it stays put
                    // rather than storing nothing (`Screen::ChoosingName`).
                    Key::Enter if matches!(self.screen, Screen::ChoosingName) && self.name_input.text().trim().is_empty() => {}
                    Key::Enter => return Some(self.apply(save)),
                    Key::Escape if matches!(self.screen, Screen::ChoosingName) => {}
                    Key::Escape => return Some(self.apply(Action::Cancel)),
                    Key::Char(c) => self.type_char(c),
                    // Up and down do nothing on a form: there is no
                    // list to walk, and a form that scrolled something
                    // behind it while a field had focus would move the
                    // thing the player was looking at.
                    Key::Up | Key::Down => {}
                    other => {
                        if let Some(edit) = edit_for(other) {
                            self.edit(edit);
                        }
                    }
                }
                None
            }

            Screen::Settings => {
                if self.editing_username {
                    match key {
                        Key::Enter | Key::Tab => {
                            return Some(self.apply(Action::CommitUsername))
                        }
                        Key::Escape => {
                            // Abandoning the edit leaves the stored name
                            // alone -- Escape has to mean "never mind".
                            self.drop_typed_username();
                            return None;
                        }
                        Key::Char(c) => self.type_char(c),
                        // **The same `edit` the forms use.** This row
                        // used to carry its own copy of the rules --
                        // one `pop()` for Backspace and nothing else --
                        // so the caret keys worked on two screens out
                        // of three and the third was the one every
                        // player types their name into.
                        other => {
                            if let Some(edit) = edit_for(other) {
                                self.edit(edit);
                            }
                        }
                    }
                    return None;
                }
                match key {
                    Key::Escape | Key::Enter => Some(self.apply(Action::Back)),
                    // Left and right turn the page, and Tab does what it
                    // does in every strip of tabs. Free to take: nothing
                    // on this screen has a caret while the name is not
                    // being typed, and while it is, the arm above has
                    // already answered.
                    Key::Left { .. } => {
                        self.show_settings_tab(self.settings_tab.step(-1));
                        None
                    }
                    Key::Right { .. } | Key::Tab => {
                        self.show_settings_tab(self.settings_tab.step(1));
                        None
                    }
                    // The arrows scroll rather than select: nothing on
                    // this screen is "chosen", so a highlight would be
                    // a promise Enter cannot keep.
                    Key::Up => {
                        self.scroll_settings(-1);
                        None
                    }
                    Key::Down => {
                        self.scroll_settings(1);
                        None
                    }
                    _ => None,
                }
            }

            Screen::Credits => match key {
                Key::Escape | Key::Enter => Some(self.apply(Action::Back)),
                _ => None,
            },

            // Up and down move the highlight rather than the view,
            // unlike the settings screen and like every other list:
            // here the highlight decides what the other pane shows, so
            // there is something for it to choose. Enter is Back
            // because there is nothing to open -- see
            // `Msg::ExtensionsReadOnly`.
            Screen::Extensions => match key {
                Key::Up => {
                    self.move_extension_selection(-1);
                    None
                }
                Key::Down => {
                    self.move_extension_selection(1);
                    None
                }
                Key::Escape | Key::Enter => Some(self.apply(Action::Back)),
                _ => None,
            },

            Screen::Confirm { action, .. } => match key {
                // Enter is *not* bound to the destructive answer. The
                // whole point of this screen is that the reflex of
                // pressing Enter cannot delete a world.
                Key::Escape => Some(self.apply(Action::Cancel)),
                Key::Char('y') | Key::Char('Y') => {
                    let action = (**action).clone();
                    Some(self.apply(action))
                }
                Key::Char('n') | Key::Char('N') => Some(self.apply(Action::Cancel)),
                _ => None,
            },

            Screen::Connecting { .. } => match key {
                Key::Escape => Some(self.apply(Action::Cancel)),
                _ => None,
            },

            // A server's window: typed into like any form, Enter sends it
            // with its first button, and Escape closes it -- which at the
            // door is leaving, and the server is told so.
            Screen::ServerForm => {
                match key {
                    Key::Escape => {
                        return Some(self.apply(Action::Form(crate::ui::server_form::Part::Close)))
                    }
                    Key::Enter => self.send_form(None),
                    Key::Tab => self.cycle_field(),
                    Key::Char(c) => self.type_char(c),
                    Key::Up => {
                        if let Some(form) = self.server_form.as_mut() {
                            form.scroll_by(-0.12);
                        }
                    }
                    Key::Down => {
                        if let Some(form) = self.server_form.as_mut() {
                            form.scroll_by(0.12);
                        }
                    }
                    other => {
                        if let Some(edit) = edit_for(other) {
                            self.edit(edit);
                        }
                    }
                }
                None
            }

            Screen::ServerPassword { index, .. } => {
                let index = *index;
                match key {
                    Key::Enter if !self.password_input.is_empty() => {
                        return Some(self.apply(Action::ConnectWithPassword { index, remember: false }))
                    }
                    Key::Escape => return Some(self.apply(Action::Back)),
                    Key::Char(c) => self.type_char(c),
                    Key::Tab | Key::Up | Key::Down | Key::Enter => {}
                    other => {
                        if let Some(edit) = edit_for(other) {
                            self.edit(edit);
                        }
                    }
                }
                None
            }

            // **No key says yes here.** Enter is the reflex this screen
            // exists to interrupt; the new key is trusted by pressing the
            // button that says so, on purpose.
            Screen::KeyChanged { .. } => match key {
                Key::Escape => Some(self.apply(Action::Back)),
                _ => None,
            },

            Screen::Failed { .. } => match key {
                Key::Enter => Some(Action::Retry),
                Key::Escape => Some(self.apply(Action::Back)),
                _ => None,
            },

        }
    }

    /// A character typed into the focused field.
    ///
    /// Filtered to what the bitmap font can actually draw. Accepting a
    /// character that renders as a missing-glyph box would let a player
    /// type a name they can't read back.
    pub fn type_char(&mut self, c: char) {
        if !self.accepts_text() {
            return;
        }
        // The font's own list, not `is_ascii_graphic`: the fields must
        // accept exactly what the font can draw back, no more (a box
        // for a glyph that is not there) and no less (an interface in
        // Russian whose fields refuse Russian).
        if !crate::engine::texture::has_glyph(c) {
            return;
        }
        // A seed is a number. Filtering here rather than at save time
        // means the field can never show something that will be
        // rejected later.
        if self.focus == Field::Seed && !c.is_ascii_digit() {
            return;
        }
        // A server's box keeps the server's rules: its own length, and a
        // number box takes a number. See `ServerForm::accepts`.
        if let Field::Form(index) = self.focus {
            if !self.server_form.as_ref().is_some_and(|form| form.accepts(index, c)) {
                return;
            }
        }
        let limit = match self.focus {
            Field::Name => MAX_NAME,
            Field::Address => MAX_ADDRESS,
            Field::Seed => MAX_SEED_DIGITS,
            Field::Password => MAX_SERVER_PASSWORD,
            Field::Form(index) => self.server_form.as_ref().map_or(0, |form| form.max_chars(index)),
        };
        let field = self.field_mut();
        // A selection is about to be replaced, so a field that is
        // already full still takes the character: select-all-then-type
        // has to work on a field at its limit, which is exactly the
        // field somebody wants to throw away and rewrite.
        if field.chars() < limit || field.selection().is_some() {
            field.insert(c);
        }
    }

    /// True when keystrokes should go into a field rather than be read
    /// as shortcuts.
    pub fn accepts_text(&self) -> bool {
        matches!(
            self.screen,
            Screen::Editing(_)
                | Screen::CreatingWorld
                | Screen::RenamingWorld(_)
                | Screen::ChoosingName
                | Screen::ServerPassword { .. }
        ) || (matches!(self.screen, Screen::Settings) && self.editing_username)
            || (matches!(self.screen, Screen::ServerForm)
                && matches!(self.focus, Field::Form(index)
                    if self.server_form.as_ref().is_some_and(|f| f.text(index).is_some())))
    }

    fn field_mut(&mut self) -> &mut TextField {
        match self.focus {
            Field::Name => &mut self.name_input,
            Field::Address => &mut self.address_input,
            Field::Seed => &mut self.seed_input,
            Field::Password => &mut self.password_input,
            // `accepts_text` is false unless the box exists, so the name
            // field is never actually typed into from here -- it is only
            // something to hand back rather than a panic.
            Field::Form(index) => match self.server_form.as_mut().and_then(|f| f.text_mut(index)) {
                Some(text) => text,
                None => &mut self.name_input,
            },
        }
    }

    /// The boxes the last build drew the text fields in.
    ///
    /// **Exposed for the check that every one of them raises a
    /// keyboard**, which is the property the seed field broke -- see
    /// `ui::ime`. Read rather than re-derived, for the same reason
    /// `hot` is: the pass that draws is the pass that decides where
    /// things are, and a second opinion about that is how an interface
    /// stops responding where it is drawn.
    ///
    /// Only compiled into the tests: nothing in the game asks, and a
    /// `pub` method with no caller is a warning, which this repository
    /// does not carry.
    #[cfg(test)]
    pub fn field_boxes(&self) -> &[(Rect, Field)] {
        &self.field_boxes
    }

    fn field(&self) -> &TextField {
        match self.focus {
            Field::Name => &self.name_input,
            Field::Address => &self.address_input,
            Field::Seed => &self.seed_input,
            Field::Password => &self.password_input,
            Field::Form(index) => match self.server_form.as_ref().and_then(|f| f.text(index)) {
                Some(text) => text,
                None => &self.name_input,
            },
        }
    }

    /// One edit of the focused field, whatever screen it is on.
    ///
    /// **One place rather than an arm per screen.** The form screens
    /// and the settings screen's own name row are typed into by the
    /// same keys, and the settings row used to carry its own tiny copy
    /// of the rules -- one `pop()` for Backspace and nothing else at
    /// all, so the caret keys worked on two screens out of three.
    fn edit(&mut self, edit: Edit) {
        if !self.accepts_text() {
            return;
        }
        let field = self.field_mut();
        match edit {
            Edit::Backspace { word: false } => field.backspace(),
            Edit::Backspace { word: true } => field.backspace_word(),
            Edit::Delete { word: false } => field.delete(),
            Edit::Delete { word: true } => field.delete_word(),
            Edit::Move { motion, extend } => field.move_caret(motion, extend),
            Edit::SelectAll => field.select_all(),
        }
    }

    /// What the focused field holds.
    ///
    /// For platforms that keep their own copy of it -- an Android input
    /// method is an editor in its own right and holds the whole field --
    /// so that the two can be compared once a frame. See
    /// `platform::Window::ime_owns_text`.
    ///
    /// Empty where no field has focus, rather than an `Option`: the
    /// caller is asking "what should the input method be holding", and
    /// for a screen with no field the answer is "nothing", not "I do
    /// not know".
    pub fn focused_text(&self) -> &str {
        if !self.accepts_text() {
            return "";
        }
        self.field().text()
    }

    /// Replaces the focused field with what an outside editor says it
    /// holds.
    ///
    /// **Through `type_char`, one character at a time, and that is the
    /// whole design.** The rules about what a field may contain live
    /// there -- the font's glyph list, digits only for a seed, a length
    /// for each field -- and a setter that assigned the string straight
    /// into the field would be a second door into the same state with
    /// none of them. A world called `🙂🙂🙂` renders as three empty
    /// boxes and saves to a directory nobody can name.
    ///
    /// The cost is that the result can differ from what was passed in,
    /// which is exactly why the caller compares them afterwards and
    /// pushes the game's answer back -- see the `AboutToWait` arm.
    pub fn set_focused_text(&mut self, text: &str) {
        if !self.accepts_text() {
            return;
        }
        self.field_mut().clear();
        for c in text.chars() {
            self.type_char(c);
        }
    }

    /// Moves between the fields of whichever form is open.
    fn cycle_field(&mut self) {
        self.focus = match (&self.screen, self.focus) {
            (Screen::CreatingWorld, Field::Name) => Field::Seed,
            (Screen::CreatingWorld, _) => Field::Name,
            // One box, so Tab is a no-op rather than a jump into a
            // field this screen does not draw -- which would be a
            // keystroke that types into nothing visible.
            (Screen::RenamingWorld(_) | Screen::ChoosingName, _) => Field::Name,
            (Screen::ServerPassword { .. }, _) => Field::Password,
            (Screen::ServerForm, _) => {
                let next = self.server_form.as_ref().and_then(|f| f.next_field());
                if let (Some(form), Some(next)) = (self.server_form.as_mut(), next) {
                    form.set_focus(next);
                }
                next.map_or(self.focus, Field::Form)
            }
            (_, Field::Name) => Field::Address,
            (_, Field::Address) => Field::Password,
            _ => Field::Name,
        };
    }

    /// Opens the first launch's name screen, the box empty and in focus.
    ///
    /// Empty rather than holding `player`: a box with a name already in
    /// it is a box a player presses Enter on, and the point of asking is
    /// the answer. The placeholder says what the name is for.
    pub fn begin_choosing_name(&mut self) {
        self.name_input.clear();
        self.focus = Field::Name;
        self.notice = None;
        self.screen = Screen::ChoosingName;
    }

    /// Starts typing into the name row of the settings screen.
    pub fn begin_username_edit(&mut self, current: String) {
        self.name_input.set_text(current);
        self.focus = Field::Name;
        self.editing_username = true;
        // **On a phone, put the row somewhere the keyboard is not.** The
        // on-screen keyboard covers the bottom of the glass, and the row
        // being typed into can be anywhere in a list of eighteen -- so
        // it is scrolled to the top of the panel, which is the one part
        // of the screen the keyboard cannot reach. Harmless on a desktop
        // and not done there: moving a list the player did not move is a
        // surprise, and a desktop has nothing to hide behind.
        if crate::ui::lang::touch_primary() {
            self.settings_tab = SettingsTab::of(Setting::Username);
            let name = self
                .settings_tab
                .rows()
                .iter()
                .position(|setting| setting.is_text())
                .unwrap_or(0);
            self.settings_scroll = self.clamp_settings_scroll(name as i32);
        }
    }

    /// Carries out the parts of an action that belong to the menu: screen
    /// changes and edits to the list. Actions `main.rs` has to handle
    /// (connecting, quitting) are returned unchanged.
    pub fn apply(&mut self, action: Action) -> Action {
        let was = self.screen.clone();
        let result = self.apply_inner(action);
        if self.screen != was {
            // The table still describes the screen we just left.
            self.hot.clear();
            // ...and nothing is being carried on a screen that has no
            // controls to carry. **A finger's drag is owned by its id**
            // (see `arranging_touch`), and its lift only reaches the
            // editor while the editor is up: a thumb still holding a
            // button when another thumb pressed DONE would otherwise
            // leave the drag open for the rest of the session, and the
            // next control picked up would be refused.
            self.release_control();
            // Otherwise arriving on a new screen finds the highlight
            // already sitting on whichever row happened to share an
            // index with the last one -- so the pause screen would open
            // with QUIT lit up because the main menu was left there.
            self.button_focus = None;
        }
        result
    }

    /// Stops editing the name and keeps what was typed.
    ///
    /// Every ordinary way out of the field goes through here, which is
    /// the point: the list of routes that leave a screen grows, and one
    /// of them forgetting to keep the text is the bug this replaces.
    fn keep_typed_username(&mut self) {
        if self.editing_username {
            self.editing_username = false;
            self.username_pending = Some(self.name_input.text().to_string());
        }
    }

    /// ...and the other answer, for the two actions that mean "never
    /// mind". Escape has always meant that here and still does.
    fn drop_typed_username(&mut self) {
        self.editing_username = false;
    }

    /// Takes the typed name, if there is one waiting.
    ///
    /// Drained rather than read, so that a name is applied once and a
    /// second save does not re-apply a name the player has since
    /// changed by other means.
    pub fn take_typed_username(&mut self) -> Option<String> {
        self.username_pending.take()
    }

    fn apply_inner(&mut self, action: Action) -> Action {
        match &action {
            Action::OpenServers => {
                self.notice = None;
                self.screen = Screen::Servers;
            }
            Action::Back => {
                self.notice = None;
                // Leaving the settings screen is the save -- see the
                // `Action::Back` arm in `lib.rs` -- so it has to be the
                // save of the *name* too, or the one field on this
                // screen that is typed rather than stepped is the one
                // field that does not survive being left.
                self.keep_typed_username();
                self.screen = match self.screen {
                    // Back out of a connection attempt, or out of the
                    // settings, to wherever it was opened from rather
                    // than to a fixed screen. Leaving the settings for
                    // the main menu when they were opened from a paused
                    // world looks exactly like being disconnected.
                    Screen::Failed { .. }
                    | Screen::Connecting { .. }
                    | Screen::Settings
                    | Screen::ServerPassword { .. }
                    | Screen::KeyChanged { .. } => (*self.came_from).clone(),
                    Screen::TouchControls | Screen::Controls => Screen::Settings,
                    // Back to the buttons it was opened over, with none
                    // added: leaving the list is changing one's mind.
                    Screen::PickTouchKey => Screen::TouchControls,
                    Screen::Extensions => (*self.came_from).clone(),
                    Screen::CreatingWorld
                    | Screen::RenamingWorld(_)
                    | Screen::Confirm { .. } => Screen::Worlds,
                    // Nowhere to go back to before a name: see the screen.
                    Screen::ChoosingName => Screen::ChoosingName,
                    _ => Screen::Main,
                };
            }
            Action::Select(index) => self.selected = *index,
            Action::Connect(index) => self.selected = *index,
            Action::Add => {
                self.name_input.clear();
                self.address_input.clear();
                self.password_input.clear();
                self.focus = Field::Name;
                self.notice = None;
                self.screen = Screen::Editing(None);
            }
            Action::Edit(index) => {
                if let Some(entry) = self.servers.servers.get(*index) {
                    self.name_input.set_text(entry.name.clone());
                    self.address_input.set_text(entry.address.clone());
                    // Whatever the keyring holds for it is put in by the
                    // frame loop, which owns the keyring.
                    self.password_input.clear();
                    self.selected = *index;
                    self.focus = Field::Name;
                    self.notice = None;
                    self.screen = Screen::Editing(Some(*index));
                }
            }
            Action::Delete(index) => {
                if *index < self.servers.servers.len() {
                    let removed = self.servers.servers.remove(*index);
                    // Keep the selection on something that exists.
                    self.selected = self.selected.min(self.servers.servers.len().saturating_sub(1));
                    self.servers.save();
                    self.notice = Some((Notice::Text(format!("removed {}", removed.name)), true));
                }
            }
            Action::Focus(field) => {
                self.focus = *field;
                if let (Field::Form(index), Some(form)) = (field, self.server_form.as_mut()) {
                    form.set_focus(*index);
                }
                // The line under the new-world form follows the row the
                // player is on, and a box being typed into is a row they
                // are on: before this, tapping NAME or SEED left the help
                // explaining a world type nobody was looking at, and the
                // sentence saying what a seed *is* could only be reached
                // by stepping a different row.
                self.explaining = match field {
                    Field::Name => FormRow::Name,
                    Field::Seed => FormRow::Seed,
                    _ => self.explaining,
                };
                self.place_caret_under_cursor(*field);
            }
            Action::StepPreset(delta) => {
                self.world_preset = self.world_preset.step(*delta);
                // **A test world's ground holds still unless asked.** It is
                // a room for trying things in, and a landslide over the
                // gallery or a quake under the tower is the world getting in
                // the way of the thing being tried. So choosing TEST turns
                // the upheavals off and choosing NORMAL puts back the
                // default; the row is still there, and a player who wants a
                // quake in their test world steps it on again after.
                self.world_events = if self.world_preset == Preset::Test { Frequency::Off } else { Frequency::default() };
                // ...and the commands the other way, for the same reason: a
                // test world is where `/give` and `/time` are the point.
                self.world_commands = self.world_preset == Preset::Test;
                self.explaining = FormRow::Preset;
            }
            Action::StepZone(delta) => {
                self.world_zone = self.world_zone.step(*delta);
                self.explaining = FormRow::Zone;
            }
            Action::StepScale(delta) => {
                (self.world_scale, self.world_planet) = step_scale(self.world_scale, self.world_planet, *delta);
                self.explaining = FormRow::Scale;
            }
            Action::StepEvents(delta) => {
                self.world_events = self.world_events.step(*delta);
                self.explaining = FormRow::Events;
            }
            Action::StepGrass(delta) => {
                self.world_grass = self.world_grass.step(*delta);
                self.explaining = FormRow::Grass;
            }
            // Three notches of the wheel a press: a step a finger can see.
            Action::OrbitZoom(delta) => {
                if let Some(orbit) = self.orbit.as_mut() {
                    orbit.wheel(3.0 * *delta as f32);
                }
            }
            Action::ToggleCommands => {
                self.world_commands = !self.world_commands;
                self.explaining = FormRow::Commands;
            }
            Action::ToggleRecipes => {
                self.world_pages.recipes = !self.world_pages.recipes;
                self.explaining = FormRow::Recipes;
            }
            Action::ToggleGive => {
                self.world_pages.give = !self.world_pages.give;
                self.explaining = FormRow::Give;
            }
            Action::RollSeed => {
                // Into the box, not straight into a world: the number is
                // the one thing about a world a player can write down and
                // give to a friend, so they see it before it is used.
                // On a phone the input method's copy follows on the next
                // frame (`ime::Mirror::sync`), as it does for any edit the
                // game makes to a field.
                self.seed_input.set_text(random_seed().to_string());
            }
            Action::Save => return self.save_form(),
            Action::Form(part) => self.press_form(*part),
            Action::ConnectWithPassword { index, .. } | Action::TrustNewKey(index) => {
                self.selected = *index;
            }
            Action::Cancel => {
                self.notice = None;
                // Cancel means cancel.
                self.drop_typed_username();
                self.screen = match self.screen {
                    Screen::Connecting { .. }
                    | Screen::Failed { .. }
                    | Screen::ServerPassword { .. }
                    | Screen::KeyChanged { .. } => (*self.came_from).clone(),
                    Screen::CreatingWorld
                    | Screen::RenamingWorld(_)
                    | Screen::Confirm { .. } => Screen::Worlds,
                    Screen::ChoosingName => Screen::ChoosingName,
                    // Cancelling the add/edit server form returns to the
                    // server list.
                    _ => Screen::Servers,
                };
            }

            // ---- worlds ----
            Action::OpenWorlds => {
                self.notice = None;
                self.screen = Screen::Worlds;
                // Opening the screen puts the highlighted world on it.
                // Every *other* way the list moves leaves the scroll
                // alone -- see `build_worlds`.
                self.show_world();
            }
            Action::SelectWorld(index) | Action::PlayWorld(index) => {
                self.world_selected = *index;
            }
            Action::NewWorld => {
                self.name_input.clear();
                self.seed_input.clear();
                self.world_preset = Preset::Normal;
                // The zone too, for the preset's reason: a player who once
                // made a tropical world should not make every world after
                // it in the tropics without having chosen to.
                self.world_zone = Zone::Temperate;
                // ...and the scale, which is the newest generator: a
                // player who once made an archipelago should not make
                // every world after it out of islands by accident.
                self.world_scale = Scale::default();
                self.world_planet = PlanetSize::default();
                // ...and the ground, back to the owner's default, for the
                // zone's reason.
                self.world_events = Frequency::default();
                // ...and the meadow, for the zone's reason.
                self.world_grass = Density::default();
                // ...and the commands, off: see `World::commands`.
                self.world_commands = false;
                self.explaining = FormRow::default();
                self.focus = Field::Name;
                self.notice = None;
                self.screen = Screen::CreatingWorld;
            }
            Action::RenameWorld(index) => {
                self.world_selected = *index;
                self.notice = None;
                self.focus = Field::Name;
                // `main.rs` puts the world's current name in the box,
                // since it owns the saves folder -- the same division
                // `EditUsername` makes. Cleared here so a form that is
                // opened before that happens is empty rather than
                // holding the last thing anybody typed anywhere.
                self.name_input.clear();
                // The line under it opens on the name's sentence, not on
                // whatever the new-world form last explained.
                self.explaining = FormRow::default();
                self.screen = Screen::RenamingWorld(*index);
            }
            Action::CommitRename(_) => {
                // Carried out by `main.rs`; this only closes the form.
                self.screen = Screen::Worlds;
            }
            Action::CommitName => {
                // Carried out by `main.rs`, which stores it; the menu
                // only opens on what the name was standing in front of.
                self.notice = None;
                self.screen = Screen::Main;
            }
            Action::AskDeleteWorld(index) => {
                self.world_selected = *index;
                self.notice = None;
                // The name is put in the question rather than left
                // implicit: "delete this world?" next to a list is a
                // question about whichever row the player *thinks* is
                // selected.
                self.screen = Screen::Confirm {
                    question: Msg::DeleteThisWorld,
                    detail: String::new(),
                    confirm_label: Msg::Delete,
                    action: Box::new(Action::ConfirmedDeleteWorld(*index)),
                };
            }
            Action::ConfirmedDeleteWorld(_) => {
                // Carried out by `main.rs`, which owns the save
                // directory; this only closes the gate.
                self.screen = Screen::Worlds;
            }

            // Nothing draws the button in the unbranded build; this is the
            // door shut behind it, so no key or script can open the names.
            Action::OpenCredits if crate::brand::CREDITS => {
                self.notice = None;
                self.screen = Screen::Credits;
            }
            Action::OpenCredits => {}

            // ---- extensions ----
            Action::OpenExtensions => {
                self.notice = None;
                // Remembered the way the settings screen remembers it,
                // so Back goes to the paused world it was opened from
                // rather than to the main menu -- which reads as having
                // been disconnected.
                *self.came_from = self.screen.clone();
                self.screen = Screen::Extensions;
                // Asked once per opening, and only when there is no
                // answer yet. A screen that re-asked on every open would
                // spend a player's chat allowance on a list that changes
                // when the server restarts and at no other moment.
                if matches!(self.extensions, Extensions::Unasked) {
                    self.extensions = Extensions::Waiting;
                }
            }
            Action::SelectExtension(index) => {
                self.extension_selected = *index;
                self.show_extension();
            }

            // ---- settings ----
            Action::OpenSettings => {
                self.notice = None;
                self.drop_typed_username();
                // From the top, whatever was looked at last time: the
                // screen is opened to find something, not to resume. The
                // first page, by the same argument -- and the first page
                // is the one with the language on it.
                self.settings_scroll = 0;
                self.settings_tab = SettingsTab::Game;
                *self.came_from = self.screen.clone();
                self.screen = Screen::Settings;
            }
            Action::OpenTouchControls => {
                self.screen = Screen::TouchControls;
                // Everything a drag consists of, not only the half of
                // it a mouse uses: a finger's drag is owned by an id
                // and would otherwise survive the screen being opened
                // again. See `Menu::arranging_touch`.
                self.release_control();
                self.notice = None;
                self.chosen_button = None;
            }
            Action::ResetTouchControls => {
                // The whole point of `TouchLayout::default` being
                // written out by hand rather than computed: RESET has
                // somewhere to go back to.
                self.arrangement = crate::settings::TouchLayout::default();
                self.release_control();
                // The player's own buttons go with RESET: it is "as the
                // game shipped", and none shipped.
                self.chosen_button = None;
            }
            Action::OpenTouchKeyPicker => {
                self.notice = None;
                self.release_control();
                // From the top, like the bindings list it is the twin of.
                self.controls_scroll = 0;
                self.screen = Screen::PickTouchKey;
            }
            Action::AddTouchButton(bind) => {
                self.screen = Screen::TouchControls;
                let (ui_scale, below) = self.arranging_drawn;
                let size = crate::platform::Size { width: self.window_px.0, height: self.window_px.1 };
                let emits = crate::settings::Emits::Bound(*bind);
                let gauges: Vec<_> = self.gauges_block(ui_scale).into_iter().collect();
                match crate::platform::touch::room_for_clear_of(&self.arrangement, size, ui_scale, below, emits, &gauges)
                    .and_then(|placement| self.arrangement.add_custom(placement))
                {
                    // Chosen at once, so the button just made is the one
                    // drawn pressed -- the player sees where it went -- and
                    // REMOVE undoes a wrong choice without hunting for it.
                    Some(slot) => {
                        self.chosen_button = Some(slot);
                        self.notice = None;
                    }
                    None => self.notice = Some((Notice::Translated(Msg::NoRoomForButton), false)),
                }
            }
            Action::RemoveTouchButton => {
                if let Some(slot) = self.chosen_button.take() {
                    self.arrangement.remove_custom(slot);
                }
                self.release_control();
            }
            Action::TouchButtonSmaller | Action::TouchButtonBigger => {
                let bigger = matches!(action, Action::TouchButtonBigger);
                let (ui_scale, _) = self.arranging_drawn;
                let size = crate::platform::Size { width: self.window_px.0, height: self.window_px.1 };
                let gauges: Vec<_> = self.gauges_block(ui_scale).into_iter().collect();
                if let Some(slot) = self.chosen_button {
                    // Refused only where even stepping aside leaves it on a
                    // neighbour, and then said, the way a new button with
                    // nowhere to go is: a press that does nothing silently
                    // is a button the player decides is broken.
                    let changed = crate::platform::touch::resize_in(&mut self.arrangement, slot, bigger, size, ui_scale, &gauges);
                    let at_the_end = {
                        let p = self.arrangement.placement(slot);
                        let (narrow, wide) = (p.width.min(p.height), p.width.max(p.height));
                        if bigger {
                            wide * crate::platform::touch::BUTTON_SIZE_STEP > crate::platform::touch::LARGEST_BUTTON_SIDE + 1e-4
                        } else {
                            narrow / crate::platform::touch::BUTTON_SIZE_STEP < crate::platform::touch::smallest_side(size) - 1e-4
                        }
                    };
                    self.notice = (!changed && !at_the_end).then_some((Notice::Translated(Msg::NoRoomForButton), false));
                }
            }
            Action::OpenControls => {
                self.notice = None;
                self.rebinding = None;
                // From the top, like the settings screen: it is opened
                // to find a key, not to resume where somebody left off.
                self.controls_scroll = 0;
                self.screen = Screen::Controls;
            }
            Action::RebindKey(action) => {
                // The next keypress lands on this action. Carried on the
                // menu rather than acted on here, because the key has
                // not been pressed yet.
                self.rebinding = Some(*action);
                self.notice = None;
            }
            Action::ResetKeys => {
                self.rebinding = None;
            }
            Action::EditUsername => {
                // `main.rs` seeds the field, since it owns the settings.
                self.focus = Field::Name;
            }
            Action::CommitUsername => self.editing_username = false,
            Action::ShowSettingsTab(tab) => self.show_settings_tab(*tab),

            _ => {}
        }
        action
    }

    /// Puts the caret where the pointer is, when the pointer is
    /// actually in the field.
    ///
    /// **The gate matters as much as the arithmetic.** `Action::Focus`
    /// is not only a click: a form that fails validation returns one to
    /// put the player in the field that is wrong (see `save_form`), and
    /// there the mouse is wherever it was left. Moving the caret to
    /// that would be a caret dropped at a coordinate nobody aimed with.
    /// So the caret moves only when the pointer is inside the box the
    /// field was drawn in -- which is what a click *is*.
    fn place_caret_under_cursor(&mut self, field: Field) {
        if self.ime_owns_text {
            return;
        }
        let Some((x, y)) = self.cursor else {
            return;
        };
        let Some((rect, _)) = self
            .field_boxes
            .iter()
            .copied()
            .find(|(rect, which)| *which == field && rect.contains(x, y))
        else {
            return;
        };
        let content = self.content_drawn;
        // A password box is drawn as stars, and a star is not as wide as
        // the letter under it -- so the click is read against the stars
        // that were drawn, and the star it landed on is turned back into a
        // place in the real text.
        let secret = match field {
            Field::Password => true,
            Field::Form(index) => self
                .server_form
                .as_ref()
                .and_then(|f| f.kind(index))
                .is_some_and(|k| k == primitive_shared::form::InputKind::Secret),
            _ => false,
        };
        let at = {
            let text = self.field();
            if secret {
                let stars = masked(text);
                let star = widgets::caret_at_x(rect, content, stars.text(), stars.caret(), x);
                text.text().char_indices().nth(star).map_or(text.text().len(), |(byte, _)| byte)
            } else {
                widgets::caret_at_x(rect, content, text.text(), text.caret(), x)
            }
        };
        self.field_mut().place_caret(at);
    }

    /// Validates and stores the form. Returns `Action::Save` on success
    /// and `Action::Focus` on failure -- so a rejected form puts the
    /// cursor in the field that needs fixing rather than just refusing.
    fn save_form(&mut self) -> Action {
        let address = self.address_input.text().trim().to_string();
        if address.is_empty() {
            self.notice = Some((Notice::Translated(Msg::AddressRequired), false));
            self.focus = Field::Address;
            return Action::Focus(Field::Address);
        }
        // A bare host is the commonest mistake and the fix is obvious, so
        // make it rather than rejecting the input.
        let address = if address.contains(':') {
            address
        } else {
            format!("{address}:7878")
        };
        let name = {
            let trimmed = self.name_input.text().trim();
            if trimmed.is_empty() {
                address.clone()
            } else {
                trimmed.to_string()
            }
        };

        let entry = ServerEntry {
            name: name.clone(),
            address,
        };
        match self.screen {
            Screen::Editing(Some(index)) if index < self.servers.servers.len() => {
                self.servers.servers[index] = entry;
                self.selected = index;
                self.notice = Some((Notice::Text(format!("saved {name}")), true));
            }
            _ => {
                self.servers.servers.push(entry);
                self.selected = self.servers.servers.len() - 1;
                self.notice = Some((Notice::Text(format!("added {name}")), true));
            }
        }
        self.servers.save();
        self.screen = Screen::Servers;
        Action::Save
    }

    /// Switches screen from outside the action system.
    ///
    /// Clearing the hit-test table is the point of having this at all.
    /// The table is rebuilt by `build`, so between changing screen and
    /// the next frame it still describes the screen just left -- and a
    /// click landing in that gap fires whatever used to be under the
    /// cursor. Opening the pause menu and immediately clicking could
    /// connect to a server.
    pub fn open(&mut self, screen: Screen) {
        self.screen = screen;
        self.hot.clear();
        self.button_focus = None;
        self.keep_typed_username();
        self.notice = None;
    }

    /// Fills in the detail line of a confirmation gate -- the name of
    /// the thing about to be destroyed.
    pub fn set_confirm_detail(&mut self, text: String) {
        if let Screen::Confirm { detail, .. } = &mut self.screen {
            *detail = text;
        }
    }

    /// **Through the same guard every other transition uses.** See
    /// [`Menu::open`]: the hit-test table describes the screen just
    /// left until the next frame rebuilds it, and a click landing in
    /// that gap fires whatever used to be under the cursor. These two
    /// set the screen from outside the action system -- one from a
    /// button, one from an async failure -- and were the only two that
    /// did it without clearing the table.
    pub fn begin_connecting(&mut self, label: String) {
        // Remembered so cancelling puts the player back where they
        // started. Cancelling a singleplayer world used to drop them on
        // the server list, which they had never visited.
        self.came_from = match self.screen {
            Screen::Connecting { .. } | Screen::Failed { .. } => self.came_from.clone(),
            _ => Box::new(self.screen.clone()),
        };
        // The name a server's windows will be framed with, for as long as
        // this connection lasts: the player's own word for the server. See
        // `ui::server_form`.
        self.form_from = label.clone();
        self.screen = Screen::Connecting { label };
        self.button_focus = None;
        self.hot.clear();
    }

    pub fn fail(&mut self, reason: String) {
        let label = match &self.screen {
            Screen::Connecting { label } => label.clone(),
            _ => self
                .selected_entry()
                .map(|e| e.name.clone())
                .unwrap_or_default(),
        };
        self.screen = Screen::Failed { label, reason };
        self.hot.clear();
    }

    // --- the door ---

    /// The window that just opened is over a world: closing it goes back to
    /// the pause screen, which the frame loop then lets go of, and it is
    /// drawn over the world dimmed rather than over the menu's wallpaper.
    pub fn form_over_world(&mut self) {
        *self.before_form = Screen::Paused;
    }

    /// A window message from the server -- before the world or in it.
    /// Opens, changes or closes `server_form`.
    pub fn receive_form(&mut self, message: &primitive_shared::protocol::ServerMessage) {
        use primitive_shared::protocol::ServerMessage;
        let now = std::time::Instant::now();
        let dt = now.duration_since(self.form_clock).as_secs_f32();
        self.form_clock = now;
        match message {
            ServerMessage::OpenForm { id, title, elements } => {
                if !self.form_allowance.take(dt) {
                    eprintln!("[forms] the server is opening windows faster than anyone reads; ignored {id:?}");
                    return;
                }
                match crate::ui::server_form::ServerForm::new(&self.form_from, id.clone(), title.clone(), elements.clone()) {
                    Ok(form) => {
                        self.focus = form.focus.map_or(Field::Name, Field::Form);
                        self.server_form = Some(form);
                        if self.screen != Screen::ServerForm {
                            *self.before_form = self.screen.clone();
                            self.screen = Screen::ServerForm;
                            self.hot.clear();
                            self.button_focus = None;
                            self.form_events.push(FormEvent::Opened);
                        }
                    }
                    Err(problem) => eprintln!("[forms] the server's window {id:?} was refused: {problem}"),
                }
            }
            ServerMessage::UpdateForm { id, elements } => {
                if !self.form_allowance.take(dt) {
                    return;
                }
                if let Some(form) = self.server_form.as_mut().filter(|f| f.id() == id) {
                    match form.update(elements.clone()) {
                        Ok(()) => self.focus = form.focus.map_or(Field::Name, Field::Form),
                        Err(problem) => eprintln!("[forms] the server's change to {id:?} was refused: {problem}"),
                    }
                }
            }
            ServerMessage::CloseForm { id } if self.server_form.as_ref().is_some_and(|f| f.id() == id) => {
                self.drop_server_form();
            }
            _ => {}
        }
    }

    /// Everything the last build offered to be pressed, where it was drawn.
    /// For the scenarios, which press the menu the way a finger does.
    #[cfg(test)]
    pub fn hot_targets(&self) -> &[(Rect, Action)] {
        &self.hot
    }

    /// Takes the window down without a word to the server: the server
    /// closed it, or the connection it belonged to is gone.
    pub fn drop_server_form(&mut self) {
        if self.server_form.take().is_some() {
            if self.screen == Screen::ServerForm {
                self.screen = (*self.before_form).clone();
                self.hot.clear();
            }
            self.form_events.push(FormEvent::Closed);
        }
    }

    /// What the windows have to say back to the server, drained.
    pub fn take_form_outbox(&mut self) -> Vec<primitive_shared::protocol::ClientMessage> {
        std::mem::take(&mut self.form_outbox)
    }

    /// Windows that opened or closed since the last call, drained.
    pub fn take_form_events(&mut self) -> Vec<FormEvent> {
        std::mem::take(&mut self.form_events)
    }

    /// Sends the window with `button` pressed -- or the first button, for
    /// the Enter key.
    fn send_form(&mut self, button: Option<usize>) {
        // **A finger that bounces is one press.** A quarter of a second is
        // the server's own pace for answers (`form::SUBMITS_PER_SECOND`);
        // past it, a second SEND would only be dropped there.
        let now = std::time::Instant::now();
        if self.last_answer.is_some_and(|at| now.duration_since(at).as_secs_f32() < 0.25) {
            return;
        }
        if let Some(form) = &self.server_form {
            self.form_outbox.push(form.submit(button));
            self.last_answer = Some(now);
        }
    }

    fn press_form(&mut self, part: crate::ui::server_form::Part) {
        use crate::ui::server_form::Part;
        match part {
            Part::Button(index) => self.send_form(Some(index)),
            Part::Close => {
                if let Some(form) = &self.server_form {
                    self.form_outbox.push(form.close_message());
                }
                self.drop_server_form();
            }
            Part::Field(index) => {
                self.focus = Field::Form(index);
                if let Some(form) = self.server_form.as_mut() {
                    form.set_focus(index);
                }
            }
            Part::Tick(index) => {
                if let Some(form) = self.server_form.as_mut() {
                    form.toggle(index);
                }
            }
            Part::Choice(index) => {
                if let Some(form) = self.server_form.as_mut() {
                    form.open_or_close(index);
                }
            }
            Part::Pick(index, option) => {
                if let Some(form) = self.server_form.as_mut() {
                    form.pick(index, option);
                }
            }
            Part::Slider(index) => {
                // Where along its track the finger landed: the row's rect
                // is the one this frame drew and is still in `hot`.
                let row = self
                    .hot
                    .iter()
                    .find(|(_, action)| *action == Action::Form(part))
                    .map(|(rect, _)| *rect);
                if let (Some(row), Some((x, _)), Some(form)) = (row, self.cursor, self.server_form.as_mut()) {
                    let track = crate::ui::server_form::slider_track(row, self.content_drawn);
                    form.slide(index, track, x);
                }
            }
        }
    }

    /// Whether a phone's keyboard is up over a server's window: a box on it
    /// has the focus.
    fn typing_on_form(&self, layout: widgets::Layout) -> bool {
        layout.is_touch() && matches!(self.screen, Screen::ServerForm) && self.accepts_text()
    }

    fn build_server_form(&mut self, p: &mut Painter, cursor: Option<(f32, f32)>, ctx: &MenuContext) {
        use crate::ui::server_form::Part;
        let layout = ctx.layout;
        if matches!(*self.before_form, Screen::Paused) {
            // Over the world, dimmed rather than covered -- the pause
            // screen's rule, since that is where the world is.
            p.scrim([0.02, 0.03, 0.05, 0.62]);
        } else {
            self.backdrop(p, ctx);
        }
        let typing = self.typing_on_form(layout);
        let caret = self.caret_visible();
        let Some(form) = self.server_form.as_mut() else { return };
        let plan = form.plan(layout, typing);
        form.settle(&plan);
        form.draw(p, &plan, cursor, ctx.settings.language, caret, layout);
        // The cross first: a click goes to the first target that holds it.
        self.hot.push((plan.close, Action::Form(Part::Close)));
        for row in &plan.rows {
            match row.part {
                Some(Part::Field(index)) => {
                    self.hot.push((row.rect, Action::Focus(Field::Form(index))));
                    self.field_boxes.push((row.rect, Field::Form(index)));
                }
                Some(part) => self.hot.push((row.rect, Action::Form(part))),
                None => {}
            }
        }
    }

    fn build_server_password(
        &mut self,
        p: &mut Painter,
        cursor: Option<(f32, f32)>,
        ctx: &MenuContext,
        index: usize,
        wrong: bool,
    ) {
        let layout = ctx.layout;
        self.backdrop(p, ctx);
        let (line, colour) = if wrong {
            (say(ctx, Msg::ServerPasswordWrong), widgets::ink::danger())
        } else {
            (say(ctx, Msg::ServerAsksPassword), widgets::ink::faded())
        };
        let typed = !self.password_input.is_empty();
        let actions = [
            (say(ctx, Msg::EnterOnce), Action::ConnectWithPassword { index, remember: false }, typed),
            (say(ctx, Msg::EnterAndRemember), Action::ConnectWithPassword { index, remember: true }, typed),
            (say(ctx, Msg::Back), Action::Back, true),
        ];
        let frame = Frame::of(layout, layout.panel_half_width(0.95), &actions.iter().map(|a| a.0).collect::<Vec<_>>(), line, true);
        if frame.titled {
            self.title(p, layout, say(ctx, Msg::AskServerPassword));
        }
        let rows = FormRows::in_frame(layout, 1, &frame, (0.22, 0.08, 0.03));
        let panel = Rect::new(frame.body.x0, rows.panel_bottom(1), frame.body.x1, rows.top);
        p.panel(panel);
        let pad = layout.at(STEP * 2.5);
        let (label_x, label_y, rect) = rows.row(panel, pad, 0);
        let label = self.servers.servers.get(index).map(|entry| entry.name.clone()).unwrap_or_default();
        let heading = format!("{} -- {}", say(ctx, Msg::ServerPassword), label);
        p.text(&widgets::fit(&heading, rows.label_size, rect.width()), label_x, label_y, rows.label_size, widgets::ink::faded());
        let masked = masked(&self.password_input);
        p.text_field(rect, &masked, "", self.focus == Field::Password, self.caret_visible());
        self.hot.push((rect, Action::Focus(Field::Password)));
        self.field_boxes.push((rect, Field::Password));
        // The server's own line in the help line's place, in its colour.
        self.action_bar(p, cursor, ctx, &frame, actions.to_vec(), line, Some(colour));
    }

    #[allow(clippy::too_many_arguments)] // a screen, its cursor and what the two keys were
    fn build_key_changed(
        &mut self,
        p: &mut Painter,
        cursor: Option<(f32, f32)>,
        ctx: &MenuContext,
        index: usize,
        remembered: &str,
        offered: &str,
    ) {
        let layout = ctx.layout;
        self.backdrop(p, ctx);
        let actions = [
            (say(ctx, Msg::TrustNewKey), Action::TrustNewKey(index), true),
            (say(ctx, Msg::Back), Action::Back, true),
        ];
        let frame = Frame::of(layout, layout.panel_half_width(1.15), &actions.iter().map(|a| a.0).collect::<Vec<_>>(), "", false);
        self.title(p, layout, say(ctx, Msg::KeyChangedTitle));
        // A warning read top to bottom in the body: the server, why this
        // matters, and the two keys.
        let room = frame.body.width();
        let size = layout.at(0.85);
        let why = widgets::wrap_to(say(ctx, Msg::KeyChangedWhy), size, room);
        let step = widgets::line_height(size);
        let label = self.servers.servers.get(index).map(|e| e.name.clone()).unwrap_or_default();
        let (label, label_size) = widgets::fit_line(&label, layout.at(1.1), room);
        let mut y = frame.body.y1;
        p.text_centred(&label, 0.0, y, label_size, widgets::ink::text());
        y -= widgets::line_height(label_size) + layout.at(STEP);
        for line in &why {
            p.text_centred(line, 0.0, y, size, widgets::ink::danger());
            y -= step;
        }
        y -= layout.at(STEP);
        for (msg, print, colour) in [(Msg::KeyWas, remembered, widgets::ink::faded()), (Msg::KeyNow, offered, widgets::ink::text())] {
            let (line, scale) = widgets::fit_line(&format!("{}: {print}", say(ctx, msg)), size, room);
            p.text_centred(&line, 0.0, y, scale, colour);
            y -= step;
        }
        self.action_bar(p, cursor, ctx, &frame, actions.to_vec(), "", None);
    }

    // --- layout ---

    /// Builds this frame's geometry and, as a side effect, this frame's
    /// hit-test table.
    ///
    /// Layout and hit-testing come from the same pass on purpose: two
    /// passes drift, and a menu whose buttons are a few pixels from where
    /// they are drawn is worse than one with no mouse support at all.
    /// A fingerprint of what `build` would draw, cheap enough to take
    /// every frame.
    ///
    /// The menus used to be rebuilt every frame whether or not anything
    /// on them moved -- and a menu is the *worst* screen to do that to,
    /// because it is all text, and text here is one quad per lit font
    /// pixel. Now `main` compares this key against last frame's and
    /// builds only on a difference.
    ///
    /// The one field hashed with a guard is the caret: it flips twice a
    /// second, which is a real change on a screen with a text field and
    /// noise on every other, where it would force two rebuilds a second
    /// of a screen that is not drawing it.
    ///
    /// The settings go in as their serialised form rather than field by
    /// field, so a setting added later cannot be forgotten here and
    /// leave its row on screen showing a stale value.
    pub fn ui_key(&self, ctx: &MenuContext) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        std::mem::discriminant(&self.screen).hash(&mut h);
        // A new style sheet is a new picture of the same screen.
        crate::ui::style::generation().hash(&mut h);
        match &self.screen {
            Screen::Editing(existing) => existing.hash(&mut h),
            Screen::Confirm {
                question,
                detail,
                confirm_label,
                ..
            } => {
                question.hash(&mut h);
                detail.hash(&mut h);
                confirm_label.hash(&mut h);
            }
            Screen::TouchControls => {
                // **The arrangement is the screen.** Everywhere else
                // the picture is decided by which screen is up and
                // what is selected on it; here it is decided by where
                // the controls are, and a control dragged with a finger
                // has to be seen moving. Left out, the menu is rebuilt
                // only when something else changes and the button
                // appears to stick to the glass until it is let go.
                //
                // The player's own buttons with the rest, and what each
                // presses: a button added or removed changes no shipped
                // placement, and was drawn a frame late without them.
                for placement in std::iter::once(&self.arrangement.stick)
                    .chain(self.arrangement.buttons.iter())
                    .chain(self.arrangement.custom.iter())
                {
                    placement.corner.hash(&mut h);
                    placement.inset.0.to_bits().hash(&mut h);
                    placement.inset.1.to_bits().hash(&mut h);
                    // ...and how big each is, now SMALLER and BIGGER
                    // change it: a resized button was drawn a frame late.
                    placement.width.to_bits().hash(&mut h);
                    placement.height.to_bits().hash(&mut h);
                    placement.shown.hash(&mut h);
                    placement.emits.hash(&mut h);
                }
                // ...and the gauges' block, which is dragged like them.
                if let Some(at) = self.arrangement.gauges {
                    at.corner.hash(&mut h);
                    at.inset.0.to_bits().hash(&mut h);
                    at.inset.1.to_bits().hash(&mut h);
                }
                self.chosen_button.hash(&mut h);
            }
            Screen::Connecting { label } => {
                label.hash(&mut h);
                // The planet turning behind the words, while there is one,
                // and the tip under them (`ui::tips`).
                if let Some(orbit) = &self.orbit {
                    orbit.clock.to_bits().hash(&mut h);
                    orbit.progress().to_bits().hash(&mut h);
                }
                crate::ui::tips::index_at(crate::ui::tips::clock()).hash(&mut h);
                // The making's line and bar, and the light running along
                // it, which moves on the clock alone (`paint_making`).
                if let Some((stage, share)) = self.making {
                    (stage as u8).hash(&mut h);
                    share.to_bits().hash(&mut h);
                    ((crate::ui::tips::clock() / 1.5).fract() * 60.0).floor().to_bits().hash(&mut h);
                }
            }
            Screen::Orbit => {
                // **The globe is the screen**, the arrangement editor's
                // reason: it turns, forms and is picked on, and a menu
                // rebuilt only when the selection moves would draw it
                // standing still under a dragging finger.
                if let Some(orbit) = &self.orbit {
                    orbit.view.longitude.to_bits().hash(&mut h);
                    orbit.view.latitude.to_bits().hash(&mut h);
                    orbit.view.zoom.to_bits().hash(&mut h);
                    orbit.picked.map(|(a, b)| (a.to_bits(), b.to_bits())).hash(&mut h);
                    orbit.progress().to_bits().hash(&mut h);
                    orbit.labels.len().hash(&mut h);
                    // ...and how it is drawn, and the hexagon under the
                    // pointer, which is lit and moves nothing else.
                    crate::ui::orbit::PlanetStyle::effective(ctx.settings.planet_style).hash(&mut h);
                    orbit.hovered_hex().hash(&mut h);
                    if !orbit.is_formed() {
                        orbit.clock.to_bits().hash(&mut h);
                    }
                }
            }
            Screen::Failed { label, reason } => {
                label.hash(&mut h);
                reason.hash(&mut h);
            }
            Screen::ServerPassword { index, wrong } => {
                index.hash(&mut h);
                wrong.hash(&mut h);
            }
            Screen::KeyChanged { index, remembered, offered } => {
                index.hash(&mut h);
                remembered.hash(&mut h);
                offered.hash(&mut h);
            }
            // **The window is the screen**, for the arrangement's reason:
            // what is typed, ticked and scrolled on it is what is drawn, and
            // none of it moves anything else this key reads.
            Screen::ServerForm => {
                if let Some(form) = &self.server_form {
                    form.fingerprint(&mut h);
                }
            }
            _ => {}
        }
        self.selected.hash(&mut h);
        self.world_selected.hash(&mut h);
        self.world_scroll.hash(&mut h);
        // **And the server list's, which was missing.** The picture is
        // only rebuilt when this number changes, and a wheel over the
        // server list moves nothing else: no cursor position, no
        // selection. Left out, turning the wheel scrolled a list that
        // went on being drawn where it was -- and went on being
        // *pressed* where it was drawn, because the hit-test table is
        // rebuilt at the same moment. The list read as frozen.
        self.server_scroll.hash(&mut h);
        self.settings_scroll.hash(&mut h);
        // ...and the page, for the same reason: a tab pressed changes
        // nothing else this key hashes.
        self.settings_tab.hash(&mut h);
        // ...and the bindings list's, for exactly the reason above: a
        // scroll that does not reach this key is a list that goes on
        // being drawn -- and pressed -- where it was.
        self.controls_scroll.hash(&mut h);
        // The extensions list, and both of the things a player does to
        // it. **The list itself is in here because it arrives late**:
        // the answer comes back several frames after the screen opened,
        // and a key that did not move for it would leave "asking the
        // server..." on the glass until something else happened to
        // change -- which, on a screen with nothing but a BACK button,
        // could be never.
        self.extension_scroll.hash(&mut h);
        self.extension_selected.hash(&mut h);
        std::mem::discriminant(&self.extensions).hash(&mut h);
        for item in self.extensions.items() {
            item.name.hash(&mut h);
            item.enabled.hash(&mut h);
        }
        for entry in &self.servers.servers {
            entry.name.hash(&mut h);
            entry.address.hash(&mut h);
        }
        // The text *and* the caret: moving the caret moves a bar on
        // screen and nothing else, so without it the field would go on
        // being drawn with the caret where it used to be.
        for field in [&self.name_input, &self.address_input, &self.seed_input, &self.password_input] {
            field.text().hash(&mut h);
            field.caret().hash(&mut h);
            field.selection().hash(&mut h);
        }
        self.focus.hash(&mut h);
        self.editing_username.hash(&mut h);
        self.rebinding
            .as_ref()
            .map(std::mem::discriminant)
            .hash(&mut h);
        self.notice.hash(&mut h);
        self.button_focus.hash(&mut h);
        // The raw position, not "which button": rows light up on hover
        // and several screens lay them out data-dependently, so working
        // out which rect the cursor is in would mean doing the layout --
        // which is the work this key exists to skip. A moving mouse
        // rebuilds the menu; a resting one costs nothing.
        self.cursor
            .map(|(x, y)| (x.to_bits(), y.to_bits()))
            .hash(&mut h);
        let caret_on_screen = self.editing_username
            || matches!(
                self.screen,
                Screen::Editing(_)
                    | Screen::CreatingWorld
                    | Screen::RenamingWorld(_)
                    | Screen::ServerPassword { .. }
                    | Screen::ServerForm
            );
        if caret_on_screen {
            self.caret_visible().hash(&mut h);
        }

        match toml::to_string(ctx.settings) {
            Ok(text) => text.hash(&mut h),
            // Unserialisable settings cannot be told apart, so make the
            // key different every time and fall back to rebuilding every
            // frame -- the old behaviour, and correct.
            Err(_) => std::time::Instant::now().hash(&mut h),
        }
        for world in ctx.worlds.list() {
            world.name.hash(&mut h);
            world.seed.hash(&mut h);
            world.last_played.hash(&mut h);
            // The calendar and the size are on the row now, and both
            // change while a world is being played -- a key that left
            // them out is a row that goes on saying the day before last.
            world.world_time.map(f32::to_bits).hash(&mut h);
            world.bytes.hash(&mut h);
        }
        // The world rows show a rough age ("3 min ago") measured from
        // the wall clock, so the clock's minute is part of the picture.
        (worlds::unix_now() / 60).hash(&mut h);
        // Which of the two veils this screen is drawn over. Not the
        // scene itself: the scene is behind the interface rather than
        // part of it, and a menu that rebuilt its geometry because a
        // leaf moved would be rebuilt every frame the sweep turns.
        match ctx.background {
            Backdrop::Bare => 0u8.hash(&mut h),
            Backdrop::Scene(place) => (1u8, place.name()).hash(&mut h),
        }
        h.finish()
    }

    /// The `Vec`-returning form, kept for the tests: they assert on
    /// one widget's output in isolation, which is exactly what appending
    /// into a shared list is designed not to produce.
    #[cfg(test)]
    pub fn build(&mut self, ctx: &MenuContext) -> Vec<crate::ui::hotbar::HotbarVertex> {
        let mut out = Vec::new();
        self.build_into(ctx, &mut out);
        out
    }

    /// The same screen, appended to a list the caller keeps between
    /// frames -- so a rebuild reuses the allocation instead of making a
    /// fresh one.
    pub fn build_into(
        &mut self,
        ctx: &MenuContext,
        out: &mut Vec<crate::ui::hotbar::HotbarVertex>,
    ) {
        self.hot.clear();
        self.field_boxes.clear();
        self.content_drawn = ctx.layout.content();
        self.set_world_count(ctx.worlds.list().len());
        // **The menu keeps the dark skin.** It is what you look at
        // *instead of* the world -- before there is one, or with it
        // paused behind a scrim -- and a big pale slab there is a wall
        // of grey in a dark room. The stone belongs to the screens that
        // are part of the world: the pack, a chest, a hearth.
        // Lettered for this screen, not for a desktop: a button drawn
        // for a finger and written on for a mouse is a big empty slab
        // with a small word in the middle of it. See `Painter::content`.
        // The settings and the other system screens are their own surface
        // in the style sheet (`[material] system`), so they can be drawn in
        // a different material from the menu they are reached through.
        let surface = match self.screen {
            Screen::Settings | Screen::Controls | Screen::TouchControls | Screen::PickTouchKey | Screen::Extensions => {
                crate::ui::style::Surface::System
            }
            // A server's window is a page to read, and wears the reading
            // material -- its blue rim still says whose it is.
            Screen::ServerForm => crate::ui::style::Surface::Reading,
            _ => crate::ui::style::Surface::Menu,
        };
        let mut p = Painter::onto_themed(ctx.font, std::mem::take(out), crate::ui::style::theme(surface))
            .with_content(ctx.layout.content());
        let hover = self.cursor;
        // Every element placed from here on is `<screen>.<element>` in
        // the style sheet. See `ui::style::place`.
        crate::ui::style::set_scope(&screen_scope(&self.screen));

        match self.screen.clone() {
            Screen::Main => self.build_main(&mut p, hover, ctx),
            Screen::Worlds => self.build_worlds(&mut p, hover, ctx),
            Screen::CreatingWorld => self.build_world_form(&mut p, hover, ctx),
            Screen::Servers => self.build_servers(&mut p, hover, ctx),
            Screen::Editing(existing) => self.build_form(&mut p, hover, ctx, existing.is_some()),
            Screen::Settings => self.build_settings(&mut p, hover, ctx),
            Screen::TouchControls => self.build_touch_controls(&mut p, ctx),
            Screen::PickTouchKey => self.build_pick_touch_key(&mut p, hover, ctx),
            Screen::Controls => self.build_controls(&mut p, hover, ctx),
            Screen::Credits => self.build_credits(&mut p, hover, ctx),
            Screen::Extensions => self.build_extensions(&mut p, hover, ctx),
            Screen::Confirm {
                question,
                detail,
                confirm_label,
                action,
            } => {
                self.build_confirm(&mut p, hover, ctx, question, &detail, confirm_label, *action)
            }
            Screen::Connecting { label } => self.build_connecting(&mut p, hover, ctx, &label),
            Screen::Orbit => self.build_orbit(&mut p, hover, ctx),
            Screen::Failed { label, reason } => {
                self.build_failed(&mut p, hover, ctx, &label, &reason)
            }
            Screen::Paused => self.build_paused(&mut p, hover, ctx),
            Screen::RenamingWorld(index) => {
                self.build_rename_world(&mut p, hover, ctx, index)
            }
            Screen::ChoosingName => self.build_choose_name(&mut p, hover, ctx),
            Screen::ServerForm => self.build_server_form(&mut p, hover, ctx),
            Screen::ServerPassword { index, wrong } => {
                self.build_server_password(&mut p, hover, ctx, index, wrong)
            }
            Screen::KeyChanged { index, remembered, offered } => {
                self.build_key_changed(&mut p, hover, ctx, index, &remembered, &offered)
            }
        }

        crate::ui::style::set_scope("");
        *out = p.into_vertices();
    }

    fn build_worlds(&mut self, p: &mut Painter, cursor: Option<(f32, f32)>, ctx: &MenuContext) {
        let layout = ctx.layout;
        self.backdrop(p, ctx);
        let worlds = ctx.worlds.list();
        let any = !worlds.is_empty();
        let selected = self.world_selected;
        // The bar in its one order: what the screen is for, then what can
        // be done to the chosen world, then the way out in the corner.
        let actions = [
            (say(ctx, Msg::Play), Action::PlayWorld(selected), any),
            (say(ctx, Msg::New), Action::NewWorld, true),
            (say(ctx, Msg::Settings), Action::RenameWorld(selected), any),
            (say(ctx, Msg::CopyWorld), Action::CopyWorld(selected), any),
            (say(ctx, Msg::Delete), Action::AskDeleteWorld(selected), any),
            (say(ctx, Msg::Back), Action::Back, true),
        ];
        let help = say(ctx, crate::ui::lang::by_input(Msg::WorldsHelpWithRename, Msg::WorldsHelpTouch));
        let frame = Frame::of(layout, layout.panel_half_width(1.4), &actions.iter().map(|a| a.0).collect::<Vec<_>>(), help, false);
        self.title(p, layout, say(ctx, Msg::Worlds));

        // The list's panel fills the body from the top down, as tall as
        // the worlds in it (three at least) and no taller than the body.
        let pad = layout.at(STEP * 1.5);
        let gap = layout.at(STEP * 0.5);
        let row_height = layout.at(0.11).max(layout.finger());
        let wanted = worlds.len().max(3) as f32;
        let tall = pad * 2.0 + row_height * wanted + gap * (wanted - 1.0);
        let panel = Rect::new(frame.body.x0, (frame.body.y1 - tall).max(frame.body.y0), frame.body.x1, frame.body.y1);
        let row_height = row_height.min(panel.height() - pad * 2.0);
        p.panel(panel);
        if worlds.is_empty() {
            let (line, scale) = widgets::fit_line(
                say(ctx, crate::ui::lang::by_input(Msg::NoWorldsYet, Msg::NoWorldsYetTouch)),
                layout.content(),
                panel.width() - pad * 2.0,
            );
            let cap = widgets::cap_height(scale);
            p.text_centred(&line, panel.centre_x(), panel.centre_y() + cap / 2.0, scale, widgets::ink::faded());
        }

        let visible = (((panel.height() - pad * 2.0 + gap + 0.002) / (row_height + gap)) as usize).max(1);
        self.world_visible = visible;
        self.world_scroll = self.clamp_scroll(self.world_scroll as i32);
        let first = self.world_scroll;
        let now = worlds::unix_now();
        let gutter = layout.at(0.022);
        let mut y = panel.y1 - pad - row_height;
        #[allow(clippy::needless_range_loop)]
        for index in first..worlds.len().min(first + visible) {
            let world = &worlds[index];
            let rect = Rect::new(panel.x0 + pad, y, panel.x1 - pad - gutter, y + row_height);
            let chosen = index == self.world_selected;
            self.list_row(p, cursor, rect, chosen);
            let detail = world_detail(world, now, ctx.settings.language);
            p.row_labels(rect, layout.at(0.025), &world.name, widgets::ink::text(), &detail, widgets::ink::faded(), layout.content());
            let action = if chosen { Action::PlayWorld(index) } else { Action::SelectWorld(index) };
            self.hot.push((rect, action));
            y -= row_height + gap;
        }
        p.scrollbar(
            Rect::new(panel.x1 - pad - gutter + layout.at(0.006), panel.y0 + pad, panel.x1 - pad, panel.y1 - pad),
            first,
            visible,
            worlds.len(),
        );
        self.action_bar(p, cursor, ctx, &frame, actions.to_vec(), help, None);
    }

    /// The rename form: one box, two buttons, and the name that is in it.
    ///
    /// **The new-world form with four rows taken out**, deliberately: it
    /// is laid out by the same `FormRows`, so the box is the same size in
    /// the same place and dodges the on-screen keyboard the same way. A
    /// screen with one field on it that was arranged by hand would be the
    /// one form on this menu whose field a phone's keyboard could cover.
    /// The first launch's name screen: one box, one button, one line.
    ///
    /// Laid out by the rename form's own plan (`FormRows`), so the box
    /// stands where the box of every other one-field form stands, and on
    /// a phone with its keyboard up the panel is moved above it by the
    /// same arithmetic -- the title goes, as it goes there.
    /// One row of a list a player picks from -- worlds, servers,
    /// extensions: the row's band, the amber's brown and an amber outline
    /// on the chosen one, a lighter outline under the pointer. One
    /// function so the three lists cannot drift into three looks.
    fn list_row(&self, p: &mut Painter, cursor: Option<(f32, f32)>, rect: Rect, chosen: bool) {
        p.well(rect, if chosen { p.theme().row_selected } else { p.theme().row });
        if chosen {
            p.flat_box(rect, [0.0; 4], widgets::ink::accent());
        } else if self.is_hovered(rect, cursor) {
            p.flat_box(rect, [0.0; 4], p.theme().edge_hover);
        }
    }

    fn build_choose_name(&mut self, p: &mut Painter, cursor: Option<(f32, f32)>, ctx: &MenuContext) {
        let layout = ctx.layout;
        self.backdrop(p, ctx);
        let actions = [(say(ctx, Msg::Done), Action::CommitName, !self.name_input.text().trim().is_empty())];
        let help = say(ctx, crate::ui::lang::by_input(Msg::NameScreenHelp, Msg::NameScreenHelpTouch));
        let frame = Frame::of(layout, layout.panel_half_width(0.95), &[actions[0].0], help, true);
        if frame.titled {
            self.title(p, layout, say(ctx, Msg::WhatAreYouCalled));
        }
        let rows = FormRows::in_frame(layout, 1, &frame, (0.22, 0.08, 0.03));
        let panel = Rect::new(frame.body.x0, rows.panel_bottom(1), frame.body.x1, rows.top);
        p.panel(panel);
        let pad = layout.at(STEP * 2.5);
        let (label_x, label_y, rect) = rows.row(panel, pad, 0);
        let (label, size) = rows.label(say(ctx, Msg::Name));
        p.text(&label, label_x, label_y, size, widgets::ink::faded());
        p.text_field(rect, &self.name_input, say(ctx, Msg::UsernamePlaceholder), self.focus == Field::Name, self.caret_visible());
        self.hot.push((rect, Action::Focus(Field::Name)));
        self.field_boxes.push((rect, Field::Name));
        // Who sees the name, and where it is changed later: under the box
        // it is about, inside the body.
        self.explain_under(p, layout, panel, frame.body.y0, say(ctx, Msg::NameScreenNote));
        self.action_bar(p, cursor, ctx, &frame, actions.to_vec(), help, None);
    }

    fn build_rename_world(
        &mut self,
        p: &mut Painter,
        cursor: Option<(f32, f32)>,
        ctx: &MenuContext,
        index: usize,
    ) {
        let layout = ctx.layout;
        self.backdrop(p, ctx);
        // **SAVE, not RENAME**: the screen is the world's settings now --
        // its name and three switches -- and a button that said RENAME
        // read as a button that would leave the switches as they were.
        let actions = [
            (say(ctx, Msg::Save), Action::CommitRename(index), !self.name_input.text().trim().is_empty()),
            (say(ctx, Msg::Cancel), Action::Cancel, true),
        ];
        let help = say(ctx, crate::ui::lang::by_input(Msg::RenameFormHelp, Msg::RenameFormHelpTouch));
        let frame = Frame::of(layout, layout.panel_half_width(0.95), &actions.iter().map(|a| a.0).collect::<Vec<_>>(), help, true);
        if frame.titled {
            self.title(p, layout, say(ctx, Msg::WorldSettings));
        }
        let rows = FormRows::in_frame(layout, 4, &frame, (0.22, 0.08, 0.03));
        let panel = Rect::new(frame.body.x0, rows.panel_bottom(4), frame.body.x1, rows.top);
        p.panel(panel);
        let pad = layout.at(STEP * 2.5);
        let (label_x, label_y, rect) = rows.row(panel, pad, 0);
        let (label, size) = rows.label(say(ctx, Msg::Name));
        p.text(&label, label_x, label_y, size, widgets::ink::faded());
        p.text_field(rect, &self.name_input, say(ctx, Msg::WorldNamePlaceholder), self.focus == Field::Name, self.caret_visible());
        self.hot.push((rect, Action::Focus(Field::Name)));
        self.field_boxes.push((rect, Field::Name));
        let (label_x, label_y, rect) = rows.row(panel, pad, 1);
        let (label, size) = rows.label(say(ctx, Msg::CommandsAndTesting));
        p.text(&label, label_x, label_y, size, widgets::ink::faded());
        let value = say(ctx, if self.world_commands { Msg::On } else { Msg::Off });
        self.add_button(p, cursor, rect, value, Action::ToggleCommands, true);
        // The book's two pages a world can go without (`journal::Pages`),
        // under the commands they are most often wanted beside.
        let pages = self.world_pages;
        for (row, name, on, action) in
            [(2, Msg::RecipeBook, pages.recipes, Action::ToggleRecipes), (3, Msg::GivePage, pages.give, Action::ToggleGive)]
        {
            let (label_x, label_y, rect) = rows.row(panel, pad, row);
            let (label, size) = rows.label(say(ctx, name));
            p.text(&label, label_x, label_y, size, widgets::ink::faded());
            let value = say(ctx, if on { Msg::On } else { Msg::Off });
            self.add_button(p, cursor, rect, value, action, true);
        }
        // What the row being worked on does, under the panel -- or the
        // notice, which takes the help line's place on the bar.
        let explained = match self.explaining {
            FormRow::Commands => commands_help(self.world_commands),
            FormRow::Recipes => recipes_help(pages.recipes),
            FormRow::Give => give_help(pages.give),
            _ => Msg::NameHelp,
        };
        self.explain_under(p, layout, panel, frame.body.y0, say(ctx, explained));
        self.action_bar(p, cursor, ctx, &frame, actions.to_vec(), help, None);
    }

    fn build_world_form(&mut self, p: &mut Painter, cursor: Option<(f32, f32)>, ctx: &MenuContext) {
        let layout = ctx.layout;
        self.backdrop(p, ctx);
        // The climate row is gone where the whole planet is generated: the
        // landing on the globe picks the climate (`Screen::Orbit`).
        let globe_lands = self.world_scale == Scale::Planet && self.world_preset != Preset::Test;
        let shown: Vec<(usize, Msg)> =
            [Msg::Name, Msg::Seed, Msg::WorldType, Msg::Climate, Msg::WorldScale, Msg::GroundMoves]
                .into_iter()
                .enumerate()
                .filter(|&(index, _)| !(globe_lands && index == 3))
                .collect();
        let row_count = shown.len();
        let actions = [(say(ctx, Msg::Create), Action::CreateWorld, true), (say(ctx, Msg::Cancel), Action::Cancel, true)];
        let help = say(ctx, crate::ui::lang::by_input(Msg::WorldFormHelp, Msg::WorldFormHelpTouch));
        let frame = Frame::of(layout, layout.panel_half_width(0.95), &actions.iter().map(|a| a.0).collect::<Vec<_>>(), help, true);
        if frame.titled {
            self.title(p, layout, say(ctx, Msg::NewWorld));
        }
        let rows = FormRows::in_frame(layout, row_count, &frame, (0.20, 0.05, 0.03));
        let panel = Rect::new(frame.body.x0, rows.panel_bottom(row_count), frame.body.x1, rows.top);
        p.panel(panel);

        let pad = layout.at(STEP * 2.5);
        let beside = rows.label_column > 0.0;
        let label_room = rows.label_column - layout.at(STEP);
        let fitted = |text: &str, room: f32| -> (String, f32) {
            let size = widgets::fitted_scale(text, rows.label_size, room, 0.6);
            (widgets::fit(text, size, room), size)
        };
        let grid_gap = layout.at(STEP);
        let halves = |rect: Rect| -> (Rect, Rect) {
            let (a0, a1) = columns((rect.x0, rect.x1), 2, grid_gap * 2.0, 0, 0);
            let (b0, b1) = columns((rect.x0, rect.x1), 2, grid_gap * 2.0, 1, 1);
            (Rect::new(a0, rect.y0, a1, rect.y1), Rect::new(b0, rect.y0, b1, rect.y1))
        };
        // A field and its RANDOM button: the button a quarter of the row
        // and never under a finger, the field the rest.
        let rolled = |rect: Rect| -> (Rect, Rect) {
            let (x0, _) = columns((rect.x0, rect.x1), 4, grid_gap, 3, 3);
            let x0 = x0.min(rect.x1 - layout.finger());
            (Rect::new(rect.x0, rect.y0, x0 - grid_gap, rect.y1), Rect::new(x0, rect.y0, rect.x1, rect.y1))
        };
        for (slot, (index, msg)) in shown.into_iter().enumerate() {
            let (label_x, label_y, rect) = rows.row(panel, pad, slot);
            let room = if beside {
                label_room
            } else if index == 5 || index == 2 {
                rect.width() / 2.0 - grid_gap * 2.0
            } else {
                rect.width()
            };
            let (label, size) = fitted(say(ctx, msg), room);
            p.text(&label, label_x, label_y, size, widgets::ink::faded());
            // The second control of a shared row, with its own name over it
            // on a desktop, beside it on a phone.
            let second = |half: Rect, words: Msg| -> (Rect, f32) {
                if beside {
                    let wanted = widgets::ink_width(say(ctx, words), rows.label_size) + grid_gap * 1.5;
                    let column = rows.label_column.min(half.width() * 0.4).min(wanted);
                    (Rect::new(half.x0 + column, half.y0, half.x1, half.y1), column - grid_gap)
                } else {
                    (half, half.width())
                }
            };
            match index {
                0 => {
                    let (field, button) = rolled(rect);
                    p.text_field(field, &self.name_input, say(ctx, Msg::WorldNamePlaceholder), self.focus == Field::Name, self.caret_visible());
                    self.hot.push((field, Action::Focus(Field::Name)));
                    self.field_boxes.push((field, Field::Name));
                    self.add_button(p, cursor, button, say(ctx, Msg::RollSeed), Action::RollName, true);
                }
                1 => {
                    let (field, button) = rolled(rect);
                    p.text_field(field, &self.seed_input, say(ctx, Msg::SeedRandom), self.focus == Field::Seed, self.caret_visible());
                    self.hot.push((field, Action::Focus(Field::Seed)));
                    self.field_boxes.push((field, Field::Seed));
                    self.add_button(p, cursor, button, say(ctx, Msg::RollSeed), Action::RollSeed, true);
                }
                5 => {
                    let (ground, commands) = halves(rect);
                    let value = say(ctx, events_label(self.world_events));
                    self.stepper(p, cursor, layout, ground, value, Action::StepEvents(-1), Action::StepEvents(1));
                    let name = if beside { Msg::CommandsShort } else { Msg::CommandsAndTesting };
                    let (control, room) = second(commands, name);
                    let (heading, size) = fitted(say(ctx, name), room);
                    p.text(&heading, commands.x0, label_y, size, widgets::ink::faded());
                    let value = say(ctx, if self.world_commands { Msg::On } else { Msg::Off });
                    self.add_button(p, cursor, control, value, Action::ToggleCommands, true);
                }
                4 => {
                    let value = say(ctx, scale_label(self.world_scale, self.world_planet));
                    self.stepper(p, cursor, layout, rect, value, Action::StepScale(-1), Action::StepScale(1));
                }
                3 => {
                    let value = say(ctx, zone_label(self.world_zone));
                    self.stepper(p, cursor, layout, rect, value, Action::StepZone(-1), Action::StepZone(1));
                }
                _ => {
                    let (kind, grass) = halves(rect);
                    let value = say(ctx, preset_label(self.world_preset));
                    self.stepper(p, cursor, layout, kind, value, Action::StepPreset(-1), Action::StepPreset(1));
                    let name = if beside { Msg::GrassShort } else { Msg::GrassDensity };
                    let (control, room) = second(grass, name);
                    let (heading, size) = fitted(say(ctx, name), room);
                    p.text(&heading, grass.x0, label_y, size, widgets::ink::faded());
                    let value = say(ctx, grass_label(self.world_grass));
                    self.stepper(p, cursor, layout, control, value, Action::StepGrass(-1), Action::StepGrass(1));
                }
            }
        }

        // What the row being worked on does, under the panel.
        let explained = match self.explaining {
            FormRow::Name => Msg::NameHelp,
            FormRow::Seed => Msg::SeedHelp,
            FormRow::Preset => preset_help(self.world_preset),
            FormRow::Zone => zone_help(self.world_zone),
            FormRow::Scale => scale_help(self.world_scale, self.world_planet),
            FormRow::Events => events_help(self.world_events),
            FormRow::Grass => Msg::GrassDensityHelp,
            FormRow::Commands => commands_help(self.world_commands),
            // Not rows of the new-world form; a world is made with both.
            FormRow::Recipes | FormRow::Give => Msg::NameHelp,
        };
        let explained = match globe_help(self.explaining, self.world_scale, self.new_world_edition) {
            Some(ball) => format!("{}. {}", say(ctx, explained), say(ctx, ball)),
            None => say(ctx, explained).to_string(),
        };
        self.explain_under(p, layout, panel, frame.body.y0, &explained);
        self.action_bar(p, cursor, ctx, &frame, actions.to_vec(), help, None);
    }

    fn build_settings(&mut self, p: &mut Painter, cursor: Option<(f32, f32)>, ctx: &MenuContext) {
        // **The screen this whole layout pass was for.** It used to be a
        // fixed box -- `-1.15..1.15` by `-0.62..0.76` -- drawn once and
        // multiplied by whatever the interface scale allowed. On a 22:9
        // phone that is a short wide letterbox sitting in the middle of
        // a screen twice as wide as it, with eighteen rows squeezed into
        // it and the buttons that change them too small to hit.
        //
        // Nothing here is a constant any more except the numbers that
        // *should* stay the size they are on a desktop. Three kinds of
        // number, and which one a thing is is the whole design:
        //
        // * `layout.at(..)` -- the rows and the buttons, because those
        //   are what the player was asking about.
        // * bare literals -- the title, the help line, the air between
        //   the panel and the glass. A title scaled half again on a
        //   screen with no vertical room costs two rows.
        // * `layout.finger()` -- the floor under anything tapped.
        //
        // What gives, when the rows are a finger tall and the screen is
        // short, is **how many are visible**. That is the one thing that
        // can give: a row shorter than a finger is a row that cannot be
        // used, and a panel taller than the screen is rows that cannot
        // be seen at all.
        let layout = ctx.layout;
        self.backdrop(p, ctx);

        // In the frame every screen has (`Frame`): the name at the top, DONE
        // in the bottom-right corner with the help line at its left, and
        // the pages and their panel between, the panel's edges the bar's.
        let help = say(ctx, if layout.is_touch() { Msg::SettingsHelp } else { Msg::SettingsTabsHelp });
        let actions = [(say(ctx, Msg::Done), Action::Back, true)];
        let frame = Frame::of(layout, layout.panel_half_width(1.15), &[actions[0].0], help, false);
        self.title(p, layout, say(ctx, Msg::Settings));
        // **The strip of pages stands at the top of the body, and the panel
        // starts under it** -- a tab is a piece of the panel pulled up, so
        // the two meet with no air between them.
        let strip_top = frame.body.y1;
        let tab_height = layout.at(Self::SETTINGS_TAB_HEIGHT).min(0.17).max(layout.finger());
        let panel = Rect::new(frame.body.x0, frame.body.y0, frame.body.x1, strip_top - tab_height);
        p.panel(panel);
        self.settings_tabs(p, cursor, ctx, Rect::new(panel.x0, panel.y1, panel.x1, strip_top));
        let tab = self.settings_tab;

        // A window onto the list, exactly the way the world list is
        // one: full-size rows, the wheel and the arrow keys to move,
        // and a scrollbar in the gutter saying where you are.
        //
        // This screen used to divide the panel between however many
        // rows there were instead. That was correct for any number of
        // settings and readable for about twelve of them; at seventeen
        // every row had shrunk to a strip. A row's height is not the
        // variable here -- how many are on screen is.
        /// How large the word on a switch is next to the number on a
        /// slider.
        ///
        /// A shade smaller than the label beside it. The reading on a
        /// slider is a number with a unit -- `24 chunks`, `95 deg` --
        /// and it wants to be read at a glance; the reading on a switch
        /// is a *word*, and a word at the label's size reads as a second
        /// label arguing with the first. Three passes at this: 0.84 was
        /// still competing, 0.66 was quiet to the point of being hard to
        /// read -- the ON and OFF of a switch are the one reading on
        /// this screen a player checks at a glance, and at two thirds of
        /// the label they were the smallest text on it. 0.80 is quieter
        /// than the label and still a word rather than a footnote.
        const TOGGLE_TEXT_SCALE: f32 = 0.80;
        // See `ListRows`: the row height, the gap, the padding, the
        // gutter and "how many fit" are the key-bindings screen's as
        // well, and they are one piece of arithmetic because the two
        // screens are one list.
        let rows = ListRows::plan(layout, panel);
        let inset = rows.inset;
        let visible = rows.visible;
        self.settings_visible = visible;
        self.settings_scroll = self.clamp_settings_scroll(self.settings_scroll as i32);
        let first = self.settings_scroll;
        let count = tab.row_count();
        // How much of a row its buttons own, and therefore what
        // everything else on it keeps clear of. Wide enough for the two
        // of them side by side with a finger's width each, which on a
        // desktop is the column the screen was always designed around.
        let edge = layout.at(0.02);
        let controls = layout
            .at(widgets::CONTROL_COLUMN)
            .max(layout.finger() * 2.0 + edge * 2.0);
        let style = widgets::RowStyle {
            text: layout.content(),
            value: 1.0,
            controls,
        };
        // The door to the bindings is the row after CONTROLS' last setting,
        // laid out by the same `ListRows` so it scrolls and is pressed
        // exactly like the rows above it.
        let door = (tab == SettingsTab::Controls).then_some(tab.rows().len());
        if let Some(at) = door.filter(|at| (first..first + visible).contains(at)) {
            let row = rows.row(panel, at - first);
            let (label, action) = if layout.is_touch() {
                (Msg::ArrangeControlsRow, Action::OpenTouchControls)
            } else {
                (Msg::KeyBindingsRow, Action::OpenControls)
            };
            p.setting_row(row, say(ctx, label), "", true, style);
            let open = Rect::new(row.x1 - controls, row.y0 + inset, row.x1 - edge, row.y1 - inset);
            self.add_button(p, cursor, open, say(ctx, Msg::OpenPage), action, true);
        }
        for (index, setting) in tab.rows().iter().skip(first).take(visible).copied().enumerate() {
            let row = rows.row(panel, index);

            if setting.is_text() {
                p.well(row, p.theme().row);
                // Fitted to what the name field leaves of the row: at size
                // three on a 4:3 window `NAME` ran into `player`.
                let room = row.width() - layout.at(0.78).max(controls) - 0.025 - step(layout);
                let (label, scale) = widgets::fit_line(setting.label_in(ctx.settings), layout.content(), room);
                p.label_left(row, &label, 0.025, scale, widgets::ink::text());
                // The name field ends where the buttons on every other
                // row begin, so the right-hand edge of the screen is one
                // line rather than two.
                let field_rect = Rect::new(
                    row.x1 - layout.at(0.78).max(controls),
                    row.y0 + inset,
                    row.x1 - edge,
                    row.y1 - inset,
                );
                debug_assert!(
                    field_rect.x1 <= row.x1,
                    "the name field runs off the end of its row"
                );
                if self.editing_username {
                    p.text_field(
                        field_rect,
                        &self.name_input,
                        say(ctx, Msg::UsernamePlaceholder),
                        true,
                        self.caret_visible(),
                    );
                    self.field_boxes.push((field_rect, Field::Name));
                    // **A click inside the field being typed puts the
                    // caret in it**, exactly as it does on the two form
                    // screens. It used to commit the name, which was
                    // the only way to end the edit with a mouse before
                    // leaving the screen kept it -- and once the field
                    // has a caret you can aim at, a click landing on
                    // "done" instead is the field refusing the first
                    // thing anybody tries on it. Enter and Tab still
                    // commit, and so does leaving the screen: see
                    // `keep_typed_username`.
                    self.hot.push((field_rect, Action::Focus(Field::Name)));
                } else {
                    p.field(field_rect, &setting.value(ctx.settings), false, false);
                    self.hot.push((field_rect, Action::EditUsername));
                }
            } else {
                // A setting that does nothing while another is off is
                // shown greyed rather than hidden: knowing the option
                // exists is most of what the row is there for.
                let enabled = setting.applies(ctx.settings);
                // A switch reads a word and everything else reads a
                // number. The word comes down a notch -- see
                // `RowStyle::value` -- and the numbers stay exactly the
                // size they were.
                p.setting_row(
                    row,
                    setting.label_in(ctx.settings),
                    &setting.value(ctx.settings),
                    enabled,
                    widgets::RowStyle {
                        // The notch down never under what a phone can read
                        // (`Layout::smallest_writing`): at the bottom of
                        // INTERFACE SIZE, which shrinks a phone's menus now,
                        // ON and OFF came to capitals of 7.7 dp.
                        value: if setting.is_toggle() {
                            TOGGLE_TEXT_SCALE.max(layout.smallest_writing() / layout.content().max(1e-4))
                        } else {
                            1.0
                        },
                        ..style
                    },
                );
                let column = row.x1 - controls;
                if setting.is_toggle() {
                    // One wide button: a switch has no "less" and "more".
                    let toggle = Rect::new(column, row.y0 + inset, row.x1 - edge, row.y1 - inset);
                    self.add_button(p, cursor, toggle, say(ctx, Msg::Toggle), Action::Tweak(setting, 1), enabled);
                } else {
                    let half = (row.x1 - edge - column - edge) / 2.0;
                    let minus = Rect::new(column, row.y0 + inset, column + half, row.y1 - inset);
                    let plus =
                        Rect::new(row.x1 - edge - half, row.y0 + inset, row.x1 - edge, row.y1 - inset);
                    self.add_button(p, cursor, minus, "-", Action::Tweak(setting, -1), enabled);
                    self.add_button(p, cursor, plus, "+", Action::Tweak(setting, 1), enabled);
                }
            }
        }

        // The scrollbar, drawn by the same rules as the world list's:
        // only when there is something to scroll.
        p.scrollbar(rows.track(layout, panel), first, visible, count);

        self.action_bar(p, cursor, ctx, &frame, actions.to_vec(), help, None);
    }

    /// How tall a settings tab is on a desktop: a little under a row
    /// (`ListRows::HEIGHT`), because it is pressed far less often than a
    /// row and every hundredth it takes is a hundredth of the window.
    const SETTINGS_TAB_HEIGHT: f32 = 0.085;

    /// The strip of pages over the settings panel.
    ///
    /// **Each tab is placed through the style sheet and pushed where it is
    /// drawn** -- `settings.show_settings_tab_<page>` in the sheet -- so the
    /// owner's editor can move one, and the hit test moves with it (rule 7
    /// in `widgets`). The page on screen is drawn standing forward and is
    /// not pressable: pressing the page you are on does nothing, and a
    /// target that does nothing is one a finger can land on by mistake.
    fn settings_tabs(&mut self, p: &mut Painter, cursor: Option<(f32, f32)>, ctx: &MenuContext, band: Rect) {
        let gap = ctx.layout.at(0.008);
        let count = SettingsTab::ALL.len() as f32;
        let width = (band.width() - gap * (count - 1.0)) / count;
        for (index, tab) in SettingsTab::ALL.into_iter().enumerate() {
            let x0 = band.x0 + index as f32 * (width + gap);
            let action = Action::ShowSettingsTab(tab);
            let Some(rect) =
                crate::ui::style::place(&element_of(&action), Rect::new(x0, band.y0, x0 + width, band.y1))
            else {
                continue;
            };
            let showing = tab == self.settings_tab;
            p.tab(rect, say(ctx, tab.msg()), showing, self.is_hovered(rect, cursor), true);
            if !showing {
                self.hot.push((rect, action));
            }
        }
    }

    /// Whether a keypress should be swallowed as a new binding.
    pub fn awaiting_key(&self) -> Option<crate::ui::keybinds::Action> {
        self.rebinding
    }

    /// Stops listening. Called once the caller has stored the key.
    pub fn finish_rebind(&mut self, bound: bool) {
        self.rebinding = None;
        self.notice = Some(if bound {
            (Notice::Translated(Msg::KeyBound), true)
        } else {
            (Notice::Translated(Msg::KeyCannotBind), false)
        });
    }

    /// Where the thumb controls stand, for this window and this
    /// arrangement.
    ///
    /// **The same type, from the same function, that the game plays
    /// with.** The editor could have drawn its own boxes from the
    /// placements and it would have been simpler and wrong: what a
    /// player is arranging is where the controls *end up*, and where
    /// they end up is decided by three rules that run after the
    /// placement -- the wheel, the lift clear of the hotbar, and
    /// yielding to the wheel. An editor that skipped them would show a
    /// button somewhere the game will not put it.
    ///
    /// The wheel is opened here whatever it is in play, because a
    /// control that is not on the glass is a control that cannot be
    /// arranged.
    fn placed_controls(&self, ui_scale: f32) -> crate::platform::touch::Layout {
        crate::platform::touch::Layout::for_arranging(
            crate::platform::Size {
                width: self.window_px.0,
                height: self.window_px.1,
            },
            self.arrangement,
            ui_scale,
        )
    }

    /// A finger has gone down somewhere that was not a button.
    ///
    /// Returns whether it landed on a control, so the caller knows
    /// whether the press was spent.
    pub fn grab_control(&mut self, at: (f32, f32), ui_scale: f32) -> bool {
        if !self.is_arranging() {
            return false;
        }
        let touch = self.placed_controls(ui_scale);
        // Into the pixels the controls actually live in. `hud` draws
        // them unscaled -- they are already the right physical size --
        // so the trip back is unscaled too, or the grab lands somewhere
        // the control is not.
        let (px, py) = widgets::ui_to_cursor(at, self.window_px, 1.0);
        // **The one whose middle is nearest, not the last one in the
        // list.** Taking whichever came last in the array gives a thumb
        // in an overlap to whichever control happens to be further down
        // the arrangement, which is not something a player can see. A
        // player aiming at the middle of something gets that something
        // -- the same rule `Layout::button_at` plays by in the game.
        let mut found = None;
        let mut nearest = f32::INFINITY;
        for (slot, button) in touch.buttons.iter().enumerate() {
            if !button.shown || !button.contains(px, py, 0.0) {
                continue;
            }
            let from_middle = (px - button.centre.0).hypot(py - button.centre.1);
            if from_middle < nearest {
                nearest = from_middle;
                found = Some((ControlUnderHand::Button(slot), button.centre));
            }
        }
        if found.is_none() && touch.stick.contains(px, py, 0.0) {
            found = Some((ControlUnderHand::Stick, touch.stick.centre));
        }
        // The gauges' block last: it never stands on a control (it is kept
        // clear of them both ways), so the order only matters for a
        // hand-edited file, and there a button is what a thumb wants.
        //
        // **...and never under one of the screen's own buttons.** The panel
        // in its shipped corner reaches under RESET and DONE, and the
        // controls are asked before the buttons (`arranging_touch`): a thumb
        // pressing RESET took hold of the gauges instead. The thumb
        // controls are kept out of that band by `room_for`; the panel is
        // where the HUD puts it, so the band wins where they meet.
        let on_a_button = self.hot.iter().any(|(rect, _)| rect.contains(at.0, at.1));
        if found.is_none() && !on_a_button {
            if let Some(panel) = self.gauges_block(ui_scale).filter(|panel| panel.contains(px, py, 0.0)) {
                found = Some((ControlUnderHand::Gauges, panel.centre));
            }
        }
        let Some((which, centre)) = found else {
            return false;
        };
        // Taking hold of a button chooses it, for SMALLER and BIGGER and,
        // if it is the player's own, REMOVE; taking hold of anything else
        // chooses nothing (see the field).
        self.chosen_button = match which {
            ControlUnderHand::Button(slot) => Some(slot),
            _ => None,
        };
        // **Held where it was taken hold of, not by its middle.**
        // Without the offset a control snaps its centre under the
        // finger the instant it is touched, which reads as the button
        // being snatched rather than picked up.
        self.dragging = Some((which, (px - centre.0, py - centre.1)));
        true
    }

    /// The finger has moved while holding a control.
    pub fn drag_control(&mut self, at: (f32, f32), ui_scale: f32) {
        let Some((which, offset)) = self.dragging else {
            return;
        };
        let (px, py) = widgets::ui_to_cursor(at, self.window_px, 1.0);
        let wanted = (px - offset.0, py - offset.1);
        let size = crate::platform::Size {
            width: self.window_px.0,
            height: self.window_px.1,
        };
        // **Never on top of another control.** Two controls in one
        // place is one control that can never be pressed, and the
        // player cannot see which of the two it is. See
        // `touch::clear_of_the_others` for why it pushes rather than
        // refuses.
        let placed = self.placed_controls(ui_scale);
        // The gauges' block is an obstacle to every control, and every
        // control to it: "must not be covered by buttons" is both ways
        // round, or a button dropped on the panel covers it.
        let gauges = self.gauges_block(ui_scale);
        let (mine, others): (_, Vec<crate::platform::touch::Placed>) = match which {
            ControlUnderHand::Stick => (placed.stick, placed.others_than_the_stick().into_iter().chain(gauges).collect()),
            ControlUnderHand::Button(index) => (placed.buttons[index], placed.others_than(index).into_iter().chain(gauges).collect()),
            ControlUnderHand::Gauges => {
                let Some(panel) = gauges else {
                    return;
                };
                // ...and the screen's own band: a panel dragged onto RESET is
                // a RESET under the panel (see `arranging_band`).
                let all: Vec<_> = placed
                    .others_than_the_stick()
                    .into_iter()
                    .chain(std::iter::once(placed.stick).filter(|stick| stick.shown))
                    .chain(self.arranging_band.into_iter().flatten())
                    .collect();
                (panel, all)
            }
        };
        let wanted = crate::platform::touch::clear_of_the_others(wanted, &mine, &others, size);
        let slot = match which {
            ControlUnderHand::Stick => &mut self.arrangement.stick,
            ControlUnderHand::Button(index) => self.arrangement.placement_mut(index),
            ControlUnderHand::Gauges => {
                // **Stuck rather than dropped on a button.** The panel is far
                // bigger than a control, and among a column of them four
                // pushes can leave it still on one -- measured, dropped on
                // JUMP it came to rest on the act button. A button there is
                // a crowded but pressable arrangement; a panel there is one
                // that gives way by shrinking about its middle, which sits on
                // the button, so it would shrink to nothing. So where the
                // push leaves it crowding, it stays where it last stood clear
                // and the finger slides on without it.
                if !crate::platform::touch::clear_of_all(wanted, &mine, &others, size) {
                    return;
                }
                // Into the interface's units the panel is laid out in, and
                // written down from its corner (`hud::panel_at`), so the
                // game draws it with its middle under the finger's.
                let (x, y) = widgets::cursor_to_ui((wanted.0 as f64, wanted.1 as f64), self.window_px, 1.0);
                let aspect = self.window_px.0 as f32 / self.window_px.1.max(1) as f32;
                self.arrangement.gauges = Some(crate::ui::hud::panel_at(aspect, (x, y)));
                return;
            }
        };
        *slot = crate::platform::touch::placement_for(wanted, size, *slot);
    }

    /// The gauges' panel on the arrangement screen, as the box a control
    /// is, in the controls' pixels: the meters' column exactly as the game
    /// will draw it for this arrangement at this size
    /// (`hud::gauges_block_on_glass_in`), so what is dragged is what is drawn
    /// and where the game draws it. `None` where the style sheet hides the
    /// panel.
    fn gauges_block(&self, ui_scale: f32) -> Option<crate::platform::touch::Placed> {
        let aspect = self.window_px.0 as f32 / self.window_px.1.max(1) as f32;
        let panel = crate::ui::hud::gauges_block_on_glass_in(aspect, ui_scale, &self.arrangement)?;
        let (x0, y0) = widgets::ui_to_cursor((panel.x0, panel.y1), self.window_px, 1.0);
        let (x1, y1) = widgets::ui_to_cursor((panel.x1, panel.y0), self.window_px, 1.0);
        Some(crate::platform::touch::Placed {
            centre: ((x0 + x1) / 2.0, (y0 + y1) / 2.0),
            half: ((x1 - x0).abs() / 2.0, (y1 - y0).abs() / 2.0),
            shown: true,
            emits: crate::settings::Emits::Mine,
        })
    }

    /// The finger has come off.
    pub fn release_control(&mut self) {
        if let Some(orbit) = self.orbit.as_mut() {
            orbit.release();
        }
        self.dragging = None;
        self.drag_scale = None;
        self.drag_finger = None;
    }

    /// One finger on the arrangement screen, from the moment it lands.
    ///
    /// ## What was broken, and it was everything
    ///
    /// A menu's finger is turned into a mouse by `platform::touch::
    /// Pointer`, which deliberately decides nothing until the finger
    /// comes **up**: a finger that travels was scrolling a list, and a
    /// list that also presses what it started on is worse than a list
    /// that does not scroll. So a press arrives on lift, only when the
    /// finger did *not* travel, and no release is ever sent at all --
    /// see the `Tapped` arm in `frame::events`.
    ///
    /// Every one of those three is fatal here, and together they are
    /// the whole of the player's report that "moving the buttons does
    /// not work":
    ///
    /// * a drag *is* travel, so the gesture ended as `Nothing` and the
    ///   editor was never told a finger had touched anything -- the
    ///   control did not move by one pixel, on any phone, ever;
    /// * a *tap* on a control did grab it, and with no release to let
    ///   go, the control then followed every later touch anywhere on
    ///   the glass -- tap a button, tap DONE, and the button is on the
    ///   DONE button;
    /// * and neither of those can be seen from a desktop, where the
    ///   mouse path (`grab_at_cursor`, `set_cursor`, `release_control`)
    ///   is correct and the tests that cover it all pass.
    ///
    /// So the editor takes the finger whole, exactly as the journal's
    /// map does and for the same reason: what it needs is the press,
    /// the movement and the lift, and `Pointer` is a thing that turns
    /// all three into one click.
    ///
    /// Returns whether this finger is carrying a control, which is the
    /// caller's signal to keep the rest of the interface out of it --
    /// the footer buttons (RESET, DONE) still want the ordinary tap, so
    /// a finger that grabbed nothing is handed straight back.
    pub fn arranging_touch(
        &mut self,
        id: crate::platform::TouchId,
        phase: crate::platform::TouchPhase,
        at: (f32, f32),
        ui_scale: f32,
    ) -> bool {
        use crate::platform::TouchPhase;
        if !self.is_arranging() {
            return false;
        }
        match phase {
            TouchPhase::Started => {
                // One control at a time: a second thumb landing while
                // the first is carrying something is a palm, not a
                // second drag, and it may still be meant for DONE.
                if self.drag_finger.is_some() {
                    return false;
                }
                if !self.grab_control(at, ui_scale) {
                    return false;
                }
                self.drag_finger = Some(id);
                // **The pointer does not carry this one.** `set_cursor`
                // moves whatever `drag_scale` says is being held, which
                // is how a mouse drags; leaving it unset means only the
                // finger that took hold of the control can move it.
                self.drag_scale = None;
                self.cursor = Some(at);
                true
            }
            TouchPhase::Moved => {
                if self.drag_finger != Some(id) {
                    return false;
                }
                self.cursor = Some(at);
                self.drag_control(at, ui_scale);
                true
            }
            // A lift *and* a cancel: the system taking a finger away --
            // a notification pulled down over the screen -- is a
            // control put down where it is, not a control left stuck to
            // a finger that no longer exists.
            TouchPhase::Ended | TouchPhase::Cancelled => {
                if self.drag_finger != Some(id) {
                    return false;
                }
                self.release_control();
                true
            }
        }
    }

    /// The screen where the thumb controls are moved about.
    ///
    /// **Not a list, and that is why it is its own screen.** What it
    /// shows is the controls themselves, at the size and in the place
    /// they will be in play, over the same darkened backdrop every menu
    /// has -- so that arranging them is looking at the thing being
    /// arranged rather than at a row of numbers describing it.
    fn build_touch_controls(&mut self, p: &mut Painter, ctx: &MenuContext) {
        let layout = ctx.layout;
        self.backdrop(p, ctx);

        // Drawn by the call the HUD makes, from the layout the game
        // hit-tests. See `placed_controls`.
        let touch = self.placed_controls(ctx.settings.ui_scale);
        // **The gauges' panel, as a block to drag** (`gauges_block`): the
        // size and place the game will draw it at, framed like a control and
        // named, under the controls so a control is never drawn under it.
        // The rows themselves are not drawn here -- the arrangement is of
        // where things stand, and six meters over the backdrop would be a
        // HUD with no game under it.
        let gauges_held = matches!(self.dragging, Some((ControlUnderHand::Gauges, _)));
        let block = self.gauges_block(ctx.settings.ui_scale);
        if let Some(block) = &block {
            crate::ui::hud::gauges_block(p, &touch, block, gauges_held, say(ctx, Msg::GaugesBlock));
        }
        // The chosen button drawn pressed, so it is plain which one SMALLER,
        // BIGGER and REMOVE mean (see `chosen_button`) -- and every control
        // as see-through as the game will draw it, so the player sees what
        // the setting does while arranging.
        let chosen = self.chosen_button;
        crate::ui::hud::touch_controls_faded(p, &touch, |slot| chosen == Some(slot), None, ctx.settings.language, ctx.settings.button_opacity);

        self.title(p, layout, say(ctx, Msg::ArrangeControls));
        // One line, at the top where the controls are not. The bottom
        // corners belong to the thumbs and to the things being moved.
        //
        // **Fitted between the controls that share its band.** On a
        // squarer window at a large size the top corners' buttons reach
        // in far enough that the line ran under them and their labels
        // were written across it. The room is the gap the nearest one
        // leaves either side of the middle.
        let title_foot = TITLE_TOP - widgets::cell_height(crate::ui::style::size(crate::ui::style::Text::Display));
        let (mut top, wanted) = (title_foot - STEP, layout.content() * 0.9);
        // The controls are placed in pixels (`hud::touch_controls` says
        // why); brought into the interface's units the way it draws them.
        let size = (touch.size.width, touch.size.height);
        let to_len = |pixels: f32| pixels * 2.0 / size.1.max(1) as f32;
        let height = button_height(layout);
        let gap = layout.at(STEP) / 2.0;
        let line_scale = wanted * 0.85;
        // A third row while a button is chosen: SMALLER and BIGGER. Its own
        // row rather than beside + BUTTON and REMOVE, for the reason those
        // two have theirs -- four in a row came out narrower than their
        // words on a squarer window.
        let sizing = self.chosen_button.filter(|slot| self.arrangement.placement(*slot).shown).is_some();
        let rows_below = if sizing { 2.0 } else { 1.0 };
        // How much of the glass the band wants, before anything squeezes it:
        // RESET and DONE side by side at the width their words ask, and the
        // rows and the line under them.
        let row_half = [say(ctx, Msg::ResetControls), say(ctx, Msg::Done), say(ctx, Msg::AddThumbButton), say(ctx, Msg::ThumbSmaller), say(ctx, Msg::ThumbBigger)]
            .iter()
            .map(|label| widgets::button_width_for(label, height))
            .fold(layout.at(0.36), f32::max)
            + gap;
        // **At its tallest whether or not a button is chosen**: the size row
        // comes and goes with a tap, and a band measured without it was
        // judged clear of the block, then grew a row over it the moment JUMP
        // was chosen -- and stepped down under the block and off the glass.
        let band_tall = widgets::cell_height(wanted)
            + layout.at(STEP * 2.0)
            + height
            + gap * 2.0
            + height * 2.0
            + gap * 3.0
            + widgets::cell_height(line_scale);
        // **Under the gauges' block where the block stands in its way.** In
        // its shipped corner on a small phone the meters' column reaches in
        // past the middle's left edge (to x = -0.47 at 1280x720 and two
        // pixels a dp), and the band fitted between it and its mirror was
        // RESET and DONE too narrow for their words -- and before the block
        // was one column it lay right across them, and a thumb on RESET took
        // hold of the gauges. So the hint and everything under it step down
        // below the block; the title stays, centred and narrower than any of
        // it. Rejected: the band shifted sideways off the block, which puts
        // RESET under a thumb control on the other side as often as not.
        if let Some(block) = &block {
            let (cx, cy) = widgets::cursor_to_ui((block.centre.0 as f64, block.centre.1 as f64), size, 1.0);
            let (hx, hy) = (to_len(block.half.0), to_len(block.half.1));
            let across = cx + hx > -row_half - 0.02 && cx - hx < row_half + 0.02;
            let level = cy - hy < top && cy + hy > top - band_tall;
            // ...and only where the band then still ends on the glass. Where
            // it would not, it stays at the top: the block cannot be dragged
            // onto it (`arranging_band`), and a tap on one of its buttons is
            // the button's whatever stands under it (`grab_control`).
            let lowered = cy - hy - layout.at(STEP);
            if across && level && lowered - band_tall > -1.0 {
                top = top.min(lowered);
            }
        }
        let band = (top - widgets::cell_height(wanted), top);
        let mut half_room = layout.edge();
        for placed in touch.others_than_the_stick().into_iter().chain(block) {
            let (cx, cy) = widgets::cursor_to_ui((placed.centre.0 as f64, placed.centre.1 as f64), size, 1.0);
            let (hx, hy) = (to_len(placed.half.0), to_len(placed.half.1));
            if cy + hy > band.0 && cy - hy < band.1 {
                half_room = half_room.min((cx.abs() - hx - 0.02).max(0.0));
            }
        }
        let (line, scale) = widgets::fit_line(say(ctx, Msg::DragToArrange), wanted, half_room * 2.0);
        p.text_centred(&line, 0.0, top, scale, widgets::ink::faded());

        // RESET and DONE under the hint, in the middle of the top of the
        // glass: the one place every arrangement leaves free. At the
        // bottom middle -- where they stood -- the thumbs grow into them
        // at a large size and BOW/DIG UP was written across DONE. This
        // screen is the one exception to the bar in the bottom-right
        // corner (`Frame`), because that corner is a thumb's.
        let width = [say(ctx, Msg::ResetControls), say(ctx, Msg::Done)]
            .iter()
            .map(|label| widgets::button_width_for(label, height))
            .fold(layout.at(0.36), f32::max)
            .min(half_room - layout.at(STEP));
        let y1 = band.0 - layout.at(STEP * 2.0);
        self.add_button(
            p,
            self.cursor,
            Rect::new(-width - gap, y1 - height, -gap, y1),
            say(ctx, Msg::ResetControls),
            Action::ResetTouchControls,
            true,
        );
        self.add_button(p, self.cursor, Rect::new(gap, y1 - height, width + gap, y1), say(ctx, Msg::Done), Action::Back, true);

        // ## The player's own buttons: + BUTTON, and REMOVE while one is chosen
        //
        // **A row of their own under RESET and DONE**, rather than two
        // more in that row: the row is fitted between the top corners'
        // controls, and on a squarer window at a large size four buttons
        // there came out narrower than their words. Fitted the same way
        // against whatever stands level with *this* row, and with the
        // line under it that says what happened (no room, or which button
        // is chosen) -- so the band the editor keeps for itself is all of
        // it, and a new button is put below the whole band (`room_for`).
        let row_top = y1 - height - gap * 2.0;
        let foot = row_top - height * rows_below - gap * (2.0 * rows_below - 1.0) - widgets::cell_height(line_scale);
        let mut room_two = layout.edge();
        for placed in touch.others_than_the_stick().into_iter().chain(block) {
            let (cx, cy) = widgets::cursor_to_ui((placed.centre.0 as f64, placed.centre.1 as f64), size, 1.0);
            let (hx, hy) = (to_len(placed.half.0), to_len(placed.half.1));
            if cy + hy > foot && cy - hy < row_top {
                room_two = room_two.min((cx.abs() - hx - 0.02).max(0.0));
            }
        }
        let full = self.arrangement.custom_count() >= crate::settings::TouchLayout::CUSTOM;
        let removing = self.chosen_button.filter(|slot| self.arrangement.is_custom(*slot)).is_some();
        let add = say(ctx, Msg::AddThumbButton);
        let remove = say(ctx, Msg::RemoveThumbButton);
        let width_two = [add, remove]
            .iter()
            .map(|label| widgets::button_width_for(label, height))
            .fold(layout.at(0.36), f32::max)
            .min(room_two - layout.at(STEP));
        // Alone in the middle while there is nothing to remove; beside
        // REMOVE, on the left, once there is -- the same side as RESET,
        // which is the other button here that takes something away.
        let add_rect = if removing {
            Rect::new(-width_two - gap, row_top - height, -gap, row_top)
        } else {
            Rect::new(-width_two / 2.0, row_top - height, width_two / 2.0, row_top)
        };
        // Greyed at the cap rather than gone: a button that disappears is
        // a feature the player cannot find again, and a grey one says
        // "not now" (see `TouchLayout::CUSTOM` for why there is a cap).
        self.add_button(p, self.cursor, add_rect, add, Action::OpenTouchKeyPicker, !full);
        if removing {
            self.add_button(
                p,
                self.cursor,
                Rect::new(gap, row_top - height, width_two + gap, row_top),
                remove,
                Action::RemoveTouchButton,
                true,
            );
        }
        let mut line_top = row_top - height - gap;
        if sizing {
            let top = line_top - gap;
            let (smaller, bigger) = (say(ctx, Msg::ThumbSmaller), say(ctx, Msg::ThumbBigger));
            let width_three = [smaller, bigger]
                .iter()
                .map(|label| widgets::button_width_for(label, height))
                .fold(layout.at(0.36), f32::max)
                .min(room_two - layout.at(STEP));
            self.add_button(p, self.cursor, Rect::new(-width_three - gap, top - height, -gap, top), smaller, Action::TouchButtonSmaller, true);
            self.add_button(p, self.cursor, Rect::new(gap, top - height, width_three + gap, top), bigger, Action::TouchButtonBigger, true);
            line_top = top - height - gap;
        }
        let said = match &self.notice {
            Some((Notice::Translated(msg), _)) => Some((say(ctx, *msg), widgets::ink::danger())),
            _ if removing => Some((say(ctx, Msg::ChosenThumbButton), widgets::ink::faded())),
            _ if sizing => Some((say(ctx, Msg::ChosenShippedButton), widgets::ink::faded())),
            _ => None,
        };
        if let Some((text, ink)) = said {
            let (line, scale) = widgets::fit_line(text, line_scale, room_two * 2.0);
            p.text_centred(&line, 0.0, line_top, scale, ink);
        }
        // Where the editor's own band ends, in the controls' pixels, for
        // the next button `apply` places (see `arranging_drawn`).
        let (_, foot_px) = widgets::ui_to_cursor((0.0, foot), self.window_px, 1.0);
        self.arranging_drawn = (ctx.settings.ui_scale, foot_px);
        // ...and the band itself, for the gauges' block to keep off: as wide
        // as it is drawn (the rows fitted between the controls), from the
        // hint's top to the foot of the line under the rows.
        let half = row_half.min(half_room.max(room_two));
        let boxed = |(x0, y0): (f32, f32), (x1, y1): (f32, f32)| {
            let (x0, y0) = widgets::ui_to_cursor((x0, y0), self.window_px, 1.0);
            let (x1, y1) = widgets::ui_to_cursor((x1, y1), self.window_px, 1.0);
            crate::platform::touch::Placed {
                centre: ((x0 + x1) / 2.0, (y0 + y1) / 2.0),
                half: ((x1 - x0).abs() / 2.0, (y1 - y0).abs() / 2.0),
                shown: true,
                emits: crate::settings::Emits::Mine,
            }
        };
        // The title, from the top of the glass to its foot, as wide as its
        // word: the block slid under it on a 1280x720 phone, the word written
        // across the meters.
        let title = say(ctx, Msg::ArrangeControls);
        let title_half = widgets::ink_width(title, crate::ui::style::size(crate::ui::style::Text::Display)) / 2.0 + 0.02;
        self.arranging_band = [Some(boxed((-title_half, 1.0), (title_half, title_foot))), Some(boxed((-half, top), (half, top - band_tall)))];
    }

    /// The list a new button of the player's own takes its binding from:
    /// every binding by the name the controls screen gives it, with the key
    /// it is on now at the right, one tap a row.
    ///
    /// **`build_controls`' twin, row for row** -- the same `ListRows`, the
    /// same scroll, the same finger floor -- because it is the same list
    /// read for a different question, and a second way of laying out a
    /// list of bindings would be a second set of sizes to keep at a
    /// finger's height on a phone.
    fn build_pick_touch_key(&mut self, p: &mut Painter, cursor: Option<(f32, f32)>, ctx: &MenuContext) {
        use crate::ui::keybinds::Action as Bind;

        let layout = ctx.layout;
        self.backdrop(p, ctx);
        let actions = [(say(ctx, Msg::Cancel), Action::Back, true)];
        let help = say(ctx, Msg::PickThumbKeyHelp);
        let frame = Frame::of(layout, layout.panel_half_width(1.05), &[actions[0].0], help, false);
        self.title(p, layout, say(ctx, Msg::PickThumbKey));
        let panel = frame.body;
        p.panel(panel);

        let rows = ListRows::plan(layout, panel);
        let visible = rows.visible;
        self.controls_visible = visible;
        self.controls_scroll = self.clamp_controls_scroll(self.controls_scroll as i32);
        let first = self.controls_scroll;
        let count = Bind::ALL.len();
        for (index, bind) in Bind::ALL.iter().copied().skip(first).take(visible).enumerate() {
            // The whole row is the button: what is pressed is a choice of
            // binding, and a row is the biggest target the list has.
            let row = rows.row(panel, index);
            let key = ctx.settings.keybinds.label(bind);
            self.add_button(p, cursor, row, "", Action::AddTouchButton(bind), true);
            // The key the button will press, at the right in the quiet ink;
            // the name, at the left, gets the rest of the row.
            let key_width = widgets::measure(key, layout.at(0.85)).min(row.width() * 0.3);
            let (key_line, key_scale) = widgets::fit_line(key, layout.at(0.85), row.width() * 0.3);
            let key_x = row.x1 - layout.at(0.025) - key_width;
            p.label_left(Rect::new(key_x, row.y0, row.x1, row.y1), &key_line, 0.0, key_scale, widgets::ink::faded());
            let room = key_x - row.x0 - layout.at(0.025) - layout.at(STEP);
            let (name, scale) = widgets::fit_line(bind.label(ctx.settings.language), layout.at(0.95), room);
            p.label_left(row, &name, layout.at(0.025), scale, widgets::ink::text());
        }
        p.scrollbar(rows.track(layout, panel), first, visible, count);
        self.action_bar(p, cursor, ctx, &frame, actions.to_vec(), help, None);
    }

    fn build_controls(&mut self, p: &mut Painter, cursor: Option<(f32, f32)>, ctx: &MenuContext) {
        // The settings screen's twin, and now literally so: the same
        // `ListRows`, the same scrollbar, the same wheel and arrow
        // keys. See it for the three kinds of number and why the row
        // count is what gives.
        //
        // **It used to squeeze instead.** Every binding was drawn,
        // always, and the row height was whatever eighteen of them
        // could afford between them -- so each new binding made every
        // row shorter, and on a phone's shape the key buttons came out
        // a third of a finger tall. In the player's words: "в меню
        // кнопок сделай список как в обычных настройках, а не сжимай
        // элементы."
        //
        // Reached on a phone only when somebody asks for it -- the
        // settings screen offers the thumb-controls editor there
        // instead -- but a screen that only *usually* cannot be reached
        // is a screen that eventually is, so the rows have a finger
        // floor like every other list here.
        use crate::ui::keybinds::Action as Bind;

        let layout = ctx.layout;
        self.backdrop(p, ctx);
        // The settings screen's twin in the same frame: RESET and DONE in
        // the bottom-right corner, DONE last.
        let actions = [
            (say(ctx, Msg::ResetToDefaults), Action::ResetKeys, true),
            (say(ctx, Msg::Done), Action::Back, true),
        ];
        let help = say(ctx, Msg::ControlsHelp);
        let frame = Frame::of(layout, layout.panel_half_width(1.05), &actions.iter().map(|a| a.0).collect::<Vec<_>>(), help, false);
        self.title(p, layout, say(ctx, Msg::Controls));
        let panel = frame.body;
        p.panel(panel);

        let rows = ListRows::plan(layout, panel);
        let inset = rows.inset;
        let visible = rows.visible;
        self.controls_visible = visible;
        self.controls_scroll = self.clamp_controls_scroll(self.controls_scroll as i32);
        let first = self.controls_scroll;
        let count = Bind::ALL.len();

        // How much of a row the key button owns. One button rather than
        // the settings screen's pair, and wider than either of them: it
        // holds a key's *name*, and "L SHIFT" at the width of a plus
        // sign is a button that has to be guessed at.
        //
        // **Never more than its share of the row**, which it used to
        // be: at the top of the interface-size range on a square window
        // the asked-for width is wider than the panel, so the button
        // began off the left-hand edge of the glass -- half a control
        // that cannot be pressed, over a label it had covered. Three
        // fifths leaves the longest binding name room to be read
        // beside the longest key name.
        let edge = layout.at(0.02);
        let row_width = panel.width() - rows.pad * 2.0 - rows.gutter;
        let controls = layout
            .at(0.44)
            .max(layout.finger() + edge * 2.0)
            .min(row_width * 0.6);
        for (index, action) in Bind::ALL.iter().copied().skip(first).take(visible).enumerate() {
            // Drawn here and pressed here, from the one rect -- see
            // `ListRows::row`. Only the rows on screen get a hot rect
            // at all: one left behind for a row that has been scrolled
            // away is a click that rebinds something the player cannot
            // see.
            let row = rows.row(panel, index);
            p.well(row, p.theme().row);
            // Fitted to what the key's button leaves of the row: at a large
            // size `WALK FORWARD` ran under its own key.
            let room = row.width() - controls - layout.at(0.025) - layout.at(STEP);
            let (name, scale) = widgets::fit_line(action.label(ctx.settings.language), layout.at(0.95), room);
            p.label_left(row, &name, layout.at(0.025), scale, widgets::ink::text());

            let button = Rect::new(
                row.x1 - controls,
                row.y0 + inset,
                row.x1 - edge,
                row.y1 - inset,
            );
            let listening = self.rebinding == Some(action);
            let label = if listening {
                say(ctx, Msg::PressAKey).to_string()
            } else {
                ctx.settings.keybinds.label(action).to_string()
            };
            // An unbound action is worth pointing at: it is a real
            // state, reached by giving its key to something else, and
            // the only way to notice is to look here.
            let unbound = ctx.settings.keybinds.key(action).is_none();
            if unbound && !listening {
                p.well(button, p.theme().field);
                p.border(button, 0.003, widgets::ink::danger());
                p.label_in(button, "--", layout.at(0.95), widgets::ink::danger());
                self.hot.push((button, Action::RebindKey(action)));
            } else if listening {
                self.add_pressed_button(
                    p,
                    button,
                    &label,
                    Action::RebindKey(action),
                    widgets::Press::Held,
                    true,
                );
            } else {
                self.add_button(p, cursor, button, &label, Action::RebindKey(action), true);
            }
        }

        // The scrollbar, in the lane `ListRows` kept for it, by the
        // same rule as every other list on this menu: drawn only when
        // there is something below the fold.
        p.scrollbar(rows.track(layout, panel), first, visible, count);

        self.action_bar(p, cursor, ctx, &frame, actions.to_vec(), help, None);
    }

    fn build_credits(&mut self, p: &mut Painter, cursor: Option<(f32, f32)>, ctx: &MenuContext) {
        let layout = ctx.layout;
        self.backdrop(p, ctx);
        let actions = [(say(ctx, Msg::Back), Action::Back, true)];
        let frame = Frame::of(layout, layout.panel_half_width(1.0), &[actions[0].0], ctx.version, false);
        self.title(p, layout, say(ctx, Msg::Credits));
        // A row a credit, squeezed to the body: the role at the left, the
        // name at the right. The version stands in the help line's place.
        let stack = 0.05 * 2.0 + 0.115 * CREDITS.len() as f32;
        let content = layout.squeezed(frame.body.height(), stack);
        let row_height = content.at(0.115);
        let head = content.at(0.05);
        let panel = Rect::new(
            frame.body.x0,
            frame.body.y1 - head * 2.0 - row_height * CREDITS.len() as f32,
            frame.body.x1,
            frame.body.y1,
        );
        p.panel(panel);
        let pad = content.at(0.04);
        let mut y = panel.y1 - head - row_height;
        for (role, who) in CREDITS {
            let row = Rect::new(panel.x0 + pad, y, panel.x1 - pad, y + row_height);
            let half = row.width() / 2.0 - pad;
            let (role, role_scale) = widgets::fit_line(say(ctx, *role), content.at(0.9), half);
            p.label_left(row, &role, 0.0, role_scale, widgets::ink::faded());
            let (who, who_scale) = widgets::fit_line(who, content.at(1.1), half);
            let width = widgets::measure(&who, who_scale);
            p.label_left(Rect::new(row.x1 - width, row.y0, row.x1, row.y1), &who, 0.0, who_scale, widgets::ink::text());
            y -= row_height;
        }
        self.action_bar(p, cursor, ctx, &frame, actions.to_vec(), ctx.version, None);
    }

    /// What is extending the server, in two panes: the list on the left
    /// and everything one of them says about itself on the right.
    ///
    /// **Two panes rather than rows that expand.** A row that unfolds
    /// puts a mod's description, its authors and its settings into the
    /// list, which means every other row moves whenever one is opened --
    /// and the thing under the finger is then no longer the thing that
    /// was tapped. The split keeps the list still: choosing changes only
    /// the other half of the screen. It costs horizontal room, which is
    /// the axis this interface has most of -- `y` is always [-1, 1] and
    /// `x` grows with the window, so a phone held sideways has more of
    /// it than a 4:3 desktop does.
    ///
    /// **Nothing here is pressable except a row and BACK.** Settings are
    /// shown and not edited; see `protocol::ExtensionList` for why a
    /// client that could write them would be writing files on somebody
    /// else's machine.
    fn build_extensions(&mut self, p: &mut Painter, cursor: Option<(f32, f32)>, ctx: &MenuContext) {
        let layout = ctx.layout;
        self.backdrop(p, ctx);
        let actions = [(say(ctx, Msg::Back), Action::Back, true)];
        let help = say(ctx, crate::ui::lang::by_input(Msg::ExtensionsHelp, Msg::ExtensionsHelpTouch));
        let frame = Frame::of(layout, layout.panel_half_width(1.15), &[actions[0].0], help, false);
        self.title(p, layout, say(ctx, Msg::Extensions));
        let panel = frame.body;
        p.panel(panel);

        let pad = layout.at(STEP * 1.5);
        let gap = layout.at(STEP * 0.5);
        let items = self.extensions.items().len();
        // The list on the left and what the chosen one is on the right.
        let list_width = (panel.width() - pad * 3.0) * 0.42;
        let list = Rect::new(panel.x0 + pad, panel.y0 + pad, panel.x0 + pad + list_width, panel.y1 - pad);
        let detail = Rect::new(list.x1 + pad, panel.y0 + pad, panel.x1 - pad, panel.y1 - pad);
        if items == 0 {
            let msg = empty_extensions_line(&self.extensions, this_build_loads_mods());
            let scale = layout.content();
            let width = (panel.width() - pad * 2.0).max(0.1);
            let lines = widgets::wrap(say(ctx, msg), chars_that_fit(width, scale));
            let mut y = panel.centre_y() + widgets::line_height(scale) * lines.len() as f32 / 2.0;
            for line in &lines {
                p.text_centred(line, panel.centre_x(), y, scale, widgets::ink::faded());
                y -= widgets::line_height(scale);
            }
        } else {
            let row_height = layout.at(0.10).max(layout.finger()).min(list.height());
            let gutter = layout.at(0.022);
            let visible = (((list.height() + gap + 0.002) / (row_height + gap)) as usize).max(1);
            self.extension_visible = visible;
            self.extension_scroll = self.clamp_extension_scroll(self.extension_scroll as i32);
            let first = self.extension_scroll;
            let mut y = list.y1 - row_height;
            for index in first..items.min(first + visible) {
                let rect = Rect::new(list.x0, y, list.x1 - gutter, y + row_height);
                let chosen = index == self.extension_selected;
                self.list_row(p, cursor, rect, chosen);
                let item = &self.extensions.items()[index];
                let name = item.name.clone();
                let second = format!("{} {}", say(ctx, kind_msg(item.kind)), item.version);
                let ink = if !item.enabled {
                    widgets::ink::danger()
                } else if chosen {
                    widgets::ink::text()
                } else {
                    widgets::ink::faded()
                };
                p.row_labels(rect, layout.at(0.025), &name, ink, second.trim(), widgets::ink::faded(), layout.content());
                self.hot.push((rect, Action::SelectExtension(index)));
                y -= row_height + gap;
            }
            p.scrollbar(Rect::new(list.x1 - gutter + layout.at(0.006), list.y0, list.x1, list.y1), first, visible, items);
            self.build_extension_detail(p, ctx, detail);
        }
        self.action_bar(p, cursor, ctx, &frame, actions.to_vec(), help, None);
    }

    /// Everything the highlighted extension says about itself.
    ///
    /// **Every line is bounded by the pane.** The description is prose
    /// somebody else wrote and the settings are a map somebody else
    /// filled in, so both are as long as they like; a pane that drew all
    /// of it would write over the button under it. Lines are laid out
    /// top-down and stop when the room does, which is the same rule the
    /// lists above use and the only one that cannot be defeated by a mod
    /// with a chatty manifest.
    fn build_extension_detail(&mut self, p: &mut Painter, ctx: &MenuContext, pane: Rect) {
        let Some(item) = self.extensions.items().get(self.extension_selected) else {
            return;
        };
        let layout = ctx.layout;
        let body = layout.content() * 0.85;
        let heading = layout.content();
        let width = pane.width().max(0.05);

        let mut y = pane.y1 - widgets::cell_height(heading);
        let floor = pane.y0;

        // The name, and beside it whether it is running. The state is
        // the one fact on this pane that decides whether the rest of it
        // matters.
        p.text(
            &widgets::fit(&item.name, heading, width * 0.66),
            pane.x0,
            y + widgets::cell_height(heading),
            heading,
            widgets::ink::text(),
        );
        let state = say(ctx, if item.enabled { Msg::ExtensionOn } else { Msg::ExtensionOff });
        let state_width = widgets::measure(state, body);
        p.text(
            state,
            pane.x1 - state_width,
            y + widgets::cell_height(heading),
            body,
            if item.enabled { widgets::ink::good() } else { widgets::ink::danger() },
        );
        y -= widgets::line_height(body);

        // One quiet line of facts: which loader, what version, and --
        // for a native mod -- the contract it was built against, which
        // is the number an operator needs when it refuses to load.
        let mut facts = format!("{} {}", say(ctx, kind_msg(item.kind)), item.version);
        if let Some((major, minor)) = item.built_for {
            facts.push_str(&format!("   {} {major}.{minor}", say(ctx, Msg::ExtensionApi)));
        }
        if !item.reason.is_empty() {
            facts.push_str("   ");
            facts.push_str(&item.reason);
        }
        p.text(
            &widgets::fit(facts.trim(), body, width),
            pane.x0,
            y + widgets::cell_height(body),
            body,
            widgets::ink::faded(),
        );
        y -= widgets::line_height(body) * 1.4;

        let columns = chars_that_fit(width, body);
        let line = |p: &mut Painter, y: &mut f32, text: &str, colour: [f32; 4]| -> bool {
            if *y < floor {
                return false;
            }
            p.text(
                &widgets::fit(text, body, width),
                pane.x0,
                *y + widgets::cell_height(body),
                body,
                colour,
            );
            *y -= widgets::line_height(body);
            true
        };

        if !item.description.is_empty() {
            for text in widgets::wrap(&item.description, columns) {
                if !line(p, &mut y, &text, widgets::ink::text()) {
                    return;
                }
            }
            y -= widgets::line_height(body) * 0.4;
        }

        if !item.authors.is_empty() {
            // Joined here rather than on the server, which cannot know
            // how wide this pane is or which language it is being read
            // in -- see `ExtensionInfo::authors`.
            let who = format!("{}: {}", say(ctx, Msg::ExtensionBy), item.authors.join(", "));
            for text in widgets::wrap(&who, columns) {
                if !line(p, &mut y, &text, widgets::ink::faded()) {
                    return;
                }
            }
            y -= widgets::line_height(body) * 0.4;
        }

        if item.settings.is_empty() {
            line(p, &mut y, say(ctx, Msg::ExtensionNoSettings), widgets::ink::faded());
            return;
        }
        if !line(p, &mut y, say(ctx, Msg::ExtensionSettings), widgets::ink::accent()) {
            return;
        }
        for (key, value) in &item.settings {
            if !line(p, &mut y, &format!("{key} = {value}"), widgets::ink::text()) {
                return;
            }
        }
        y -= widgets::line_height(body) * 0.4;
        // Last, and only if there was room: the sentence explaining why
        // none of the above can be touched. It is the least important
        // thing on the pane and the first thing to be squeezed out.
        line(p, &mut y, say(ctx, Msg::ExtensionsReadOnly), widgets::ink::faded());
    }

    #[allow(clippy::too_many_arguments)] // a screen, its cursor and its text
    fn build_confirm(
        &mut self,
        p: &mut Painter,
        cursor: Option<(f32, f32)>,
        ctx: &MenuContext,
        question: Msg,
        detail: &str,
        confirm_label: Msg,
        action: Action,
    ) {
        let layout = ctx.layout;
        self.backdrop(p, ctx);
        // The answer first and CANCEL in the corner, where it is on every
        // screen: the safe answer is the one a player's hand already knows.
        let actions = [(say(ctx, confirm_label), action, true), (say(ctx, Msg::Cancel), Action::Cancel, true)];
        let help = say(ctx, crate::ui::lang::by_input(Msg::ConfirmHelp, Msg::ConfirmHelpTouch));
        let frame = Frame::of(layout, layout.panel_half_width(0.95), &actions.iter().map(|a| a.0).collect::<Vec<_>>(), help, false);
        self.title(p, layout, say(ctx, question));
        let room = frame.body.width();
        let mut y = frame.body.y1;
        if !detail.is_empty() {
            let (detail, scale) = widgets::fit_line(detail, layout.at(1.2), room);
            p.text_centred(&detail, 0.0, y, scale, widgets::ink::text());
            y -= widgets::line_height(scale) + layout.at(STEP);
        }
        let (warning, scale) = widgets::fit_line(say(ctx, Msg::CannotBeUndone), layout.at(0.9), room);
        p.text_centred(&warning, 0.0, y, scale, widgets::ink::danger());
        self.action_bar(p, cursor, ctx, &frame, actions.to_vec(), help, None);
    }

    /// The backdrop every full-screen menu starts with.
    ///
    /// One quad either way, and that is worth saying: the menu does not
    /// draw the world behind it. The renderer does, before the
    /// interface is drawn at all -- this only decides how hard the
    /// interface pushes it back. With a scene there the veil is lighter
    /// than the pause menu's, because there is something behind it
    /// worth being able to see; without one it is nearly opaque,
    /// because what is behind it is either a paused world or an empty
    /// sky and neither is worth a legibility cost.
    fn backdrop(&self, p: &mut Painter, ctx: &MenuContext) {
        match ctx.background {
            Backdrop::Scene(place) => p.scrim(veil_for(place)),
            Backdrop::Bare => p.scrim(MENU_SCRIM),
        }
    }

    fn is_hovered(&self, rect: Rect, cursor: Option<(f32, f32)>) -> bool {
        cursor.is_some_and(|(x, y)| rect.contains(x, y))
    }

    fn add_button(
        &mut self,
        p: &mut Painter,
        cursor: Option<(f32, f32)>,
        rect: Rect,
        label: &str,
        action: Action,
        enabled: bool,
    ) {
        // Placed first, so the hover, the drawing and the hit test are all
        // of the one rectangle the style sheet leaves it at.
        let Some(rect) = crate::ui::style::place(&element_of(&action), rect) else { return };
        let hovered = enabled && self.is_hovered(rect, cursor);
        let press = if hovered { widgets::Press::Hovered } else { widgets::Press::Idle };
        self.push_button(p, rect, label, action, press, enabled);
    }

    /// The same, for a button the screen knows is *engaged* rather than
    /// merely pointed at.
    ///
    /// One screen has such a button: the key being rebound, which has
    /// been clicked and is now waiting for a key (`self.rebinding`).
    /// It used to be an ordinary raised button whose label had changed
    /// to PRESS A KEY -- so the only thing saying the interface was
    /// waiting for you was a line of text three words long, on a
    /// control that still looked exactly as pressable as the eleven
    /// under it. Held, its bevel turns over and it reads as a key held
    /// down, which is the thing that is actually happening.
    fn add_pressed_button(
        &mut self,
        p: &mut Painter,
        rect: Rect,
        label: &str,
        action: Action,
        press: widgets::Press,
        enabled: bool,
    ) {
        let Some(rect) = crate::ui::style::place(&element_of(&action), rect) else { return };
        self.push_button(p, rect, label, action, press, enabled);
    }

    /// Draws a button where it has already been placed and makes it
    /// pressable there -- the one rectangle for both, which is rule 7.
    fn push_button(
        &mut self,
        p: &mut Painter,
        rect: Rect,
        label: &str,
        action: Action,
        press: widgets::Press,
        enabled: bool,
    ) {
        let id = element_of(&action);
        let (scale_by, colour) = crate::ui::style::text_of(&id, 1.0, [0.0; 4]);
        // The action a screen exists for is its one amber button
        // (`Painter::primary`): play, create, connect, save, retry,
        // and the two names a player commits.
        let primary = matches!(
            action,
            Action::PlayWorld(_)
                | Action::Connect(_)
                | Action::CreateWorld
                | Action::CommitName
                | Action::CommitRename(_)
                | Action::Save
                | Action::Retry
        );
        if primary && scale_by == 1.0 && colour == [0.0; 4] {
            p.primary(rect, label, press, enabled);
        } else if scale_by == 1.0 && colour == [0.0; 4] {
            p.pressable(rect, label, press, enabled);
        } else {
            // An override on the label: the face drawn bare, the words
            // written the way the sheet says.
            p.pressable(rect, "", press, enabled);
            let scale = widgets::button_label_scale(rect, label, p.content()) * scale_by;
            let ink = if colour == [0.0; 4] { widgets::ink::text() } else { colour };
            p.label_in(rect, label, scale, ink);
        }
        if enabled {
            self.hot.push((rect, action));
        }
    }

    /// A button on one of the arrow-key-navigable screens: highlighted
    /// by the mouse or by the keyboard focus, whichever is active.
    fn add_menu_button(
        &mut self,
        p: &mut Painter,
        cursor: Option<(f32, f32)>,
        rect: Rect,
        label: &str,
        action: Action,
        index: usize,
    ) {
        let Some(rect) = crate::ui::style::place(&element_of(&action), rect) else { return };
        let highlighted =
            self.is_hovered(rect, cursor) || self.button_focus == Some(index);
        let press = if highlighted { widgets::Press::Hovered } else { widgets::Press::Idle };
        // A word rather than a plate (`Painter::menu_item`); the sheet's
        // label size still applies, as on any button.
        let (scale_by, _) = crate::ui::style::text_of(&element_of(&action), 1.0, [0.0; 4]);
        p.menu_item(rect, label, press, true, scale_by);
        self.hot.push((rect, action));
        // The arrow keys' place gets its own ring on top of the hover's
        // lighter face, so a player who has used both can see which one
        // Enter presses. See `Painter::focus_ring`.
        if self.button_focus == Some(index) {
            p.focus_ring(rect);
        }
    }

    /// A choice from a short list, stepped rather than typed: `<` on the
    /// left, `>` on the right, and what is chosen written between them.
    ///
    /// ## What it was, and the bug in it
    ///
    /// A text field with one small `<` in its right-hand end, and the
    /// whole row stepping forward. Two things were wrong with that, and
    /// the second is not a matter of taste:
    ///
    /// * **It looked like a field.** A well with a word at its left edge
    ///   is exactly what NAME and SEED are, on the same form, one row up.
    ///   A choice has to show that it has a way forward and a way back,
    ///   and a word centred between two arrows is the shape for that.
    /// * **The `<` stepped forward.** A click goes to the *first* target
    ///   that contains it (`Menu::hovered`), and the row was pushed before
    ///   the button inside it -- so a mouse on `<` answered the row, and
    ///   the only control for going back went on instead. The arrows are
    ///   pushed first now and the middle no longer overlaps them; see
    ///   `a_choice_on_the_world_form_steps_the_way_its_arrow_points`.
    ///
    /// The word between the arrows still steps forward, because clicking
    /// the thing being read is what everybody tries first.
    ///
    /// Rejected: a dropdown. It is a second layer of state for lists of
    /// three and five, and on a phone it would open over the rows under
    /// it, which on this form are the rows a thumb is aiming at next.
    #[allow(clippy::too_many_arguments)] // a box, its word, and its two directions
    fn stepper(
        &mut self,
        p: &mut Painter,
        cursor: Option<(f32, f32)>,
        layout: widgets::Layout,
        rect: Rect,
        value: &str,
        back: Action,
        forward: Action,
    ) {
        // A finger wide, not a tenth of a row: the arrows are the smallest
        // things on the screen. Never more than a third of the row each,
        // or on a squeezed window the word has nowhere to go.
        let arrow = layout.at(0.10).max(layout.finger()).min(rect.width() / 3.0);
        let left = Rect::new(rect.x0, rect.y0, rect.x0 + arrow, rect.y1);
        let right = Rect::new(rect.x1 - arrow, rect.y0, rect.x1, rect.y1);
        let middle = Rect::new(left.x1, rect.y0, right.x0, rect.y1);

        p.well(middle, p.theme().field);
        if self.is_hovered(middle, cursor) {
            // The same quiet frame a hovered list row gets, in the lit
            // edge rather than the dark one: this is a dark well, and a
            // dark line on it is no line.
            p.border(middle, 0.003, p.theme().light);
        }
        // Written the size a field on this row would write it, and fitted
        // to the room between the arrows rather than trusted to be short.
        let wanted = widgets::field_metrics(middle, layout.content(), value, value.len()).scale;
        let scale = widgets::fitted_scale(value, wanted, (middle.width() - 0.036).max(0.0), 0.7);
        p.label_in(middle, value, scale, widgets::ink::text());

        // The arrows first: see above for what the other order did.
        self.add_button(p, cursor, left, "<", back, true);
        self.add_button(p, cursor, right, ">", forward.clone(), true);
        self.hot.push((middle, forward));
    }

    /// A menu screen's own name, in the sheet's `display` role.
    ///
    /// **Placed, so the sheet can move it**: the title is the element the
    /// audit found at a different height on every screen, and the one an
    /// owner most wants to nudge without a rebuild.
    fn title(&self, p: &mut Painter, layout: widgets::Layout, text: &str) {
        self.title_at(p, text, 0.0, TITLE_TOP, layout.edge() * 2.0);
    }

    /// Draws a frame's action bar, and at its left the notice if there is
    /// one, else `help` -- in `help_ink` if given, the quiet ink if not.
    ///
    /// **One status line, in one place.** A notice ("server added",
    /// "the address is required") was written under each screen's panel
    /// at a height of that screen's own, and the help line under its
    /// buttons; now the two take turns in the one slot every screen has.
    #[allow(clippy::too_many_arguments)] // a screen, its frame, its actions and its line
    fn action_bar(
        &mut self,
        p: &mut Painter,
        cursor: Option<(f32, f32)>,
        ctx: &MenuContext,
        frame: &Frame,
        actions: Vec<(&str, Action, bool)>,
        help: &str,
        help_ink: Option<[f32; 4]>,
    ) {
        for (index, (label, action, enabled)) in actions.into_iter().enumerate() {
            self.add_button(p, cursor, frame.action(index), label, action, enabled);
        }
        let (text, colour) = match self.notice_line(ctx) {
            Some((text, good)) => (text, if good { widgets::ink::good() } else { widgets::ink::danger() }),
            None => (help.to_string(), help_ink.unwrap_or_else(widgets::ink::faded)),
        };
        let room = frame.help_room();
        if text.is_empty() || room.width() <= 0.0 {
            return;
        }
        let (mut line, mut scale) = widgets::fit_line(&text, frame.layout.at(widgets::size::note()), room.width());
        // **Never under what a phone can read** (`Layout::smallest_writing`),
        // shortened with `..` instead: at the bottom of INTERFACE SIZE, which
        // shrinks a phone's menus now (`widgets::phone_share`), the help
        // line under the settings came to capitals of 6.9 dp. Nothing on a
        // desktop, where the floor is zero.
        let floor = frame.layout.smallest_writing();
        if scale < floor {
            scale = floor;
            line = widgets::fit(&text, floor, room.width());
        }
        p.label_left(room, &line, 0.0, scale, colour);
    }

    /// What the row being worked on does, on a card of its own under the
    /// form's panel, no lower than the frame's `floor` -- or, where
    /// there is no room for a card, one line under the panel in the room
    /// `FormRows::in_frame` keeps for it.
    ///
    /// **A card, because the line under the panel was the screen's one
    /// answer printed as a footnote.** "Oceans, mountains, rivers and
    /// caves -- the usual game" is what a player choosing a world type
    /// needs, and it stood in small print a step under the panel with
    /// a third of the glass empty between it and the buttons: the form
    /// looked unfinished and the explanation looked like a stray. Valheim
    /// puts the description of what is chosen on a panel of its own under
    /// the choice; so does this.
    /// Rejected: the panel itself grown to the floor with the line at its
    /// foot -- one box with a hole in the middle, the rows and the words
    /// further apart than either is from the edge.
    fn explain_under(&self, p: &mut Painter, layout: widgets::Layout, panel: Rect, floor: f32, text: &str) {
        let gap = layout.at(STEP);
        let pad = layout.at(STEP * 1.5);
        let size = layout.at(widgets::size::body());
        let card = Rect::new(panel.x0, floor, panel.x1, panel.y0 - gap);
        let room = card.width() - pad * 2.0;
        // As big as the body text, smaller if the card is short, and never
        // under the note size the line had: past that it is a line again.
        let mut scale = size;
        let mut lines = widgets::wrap_to(text, scale, room);
        let note = layout.at(widgets::size::note());
        while scale > note && widgets::line_height(scale) * lines.len() as f32 > card.height() - pad * 2.0 {
            scale = (scale * 0.9).max(note);
            lines = widgets::wrap_to(text, scale, room);
        }
        if widgets::line_height(scale) * lines.len() as f32 > card.height() - pad * 2.0 {
            let (line, scale) = widgets::fit_line(text, note, panel.width());
            p.text(&line, panel.x0, panel.y0 - gap, scale, widgets::ink::faded());
            return;
        }
        // **As tall as its words, not down to the floor.** Run to the
        // bar, a one-line note -- "others on a server see it; change it in
        // SETTINGS" -- was a panel two thirds of the glass tall with one
        // line at its top, which the real game showed the first time it
        // was looked at rather than a test sheet.
        let card = Rect::new(card.x0, card.y1 - widgets::line_height(scale) * lines.len() as f32 - pad * 2.0, card.x1, card.y1);
        p.panel(card);
        let mut y = card.y1 - pad;
        for line in lines {
            p.text(&line, card.x0 + pad, y, scale, widgets::ink::faded());
            y -= widgets::line_height(scale);
        }
    }

    /// The same, centred on `x` rather than on the middle of the glass:
    /// the main menu's column stands at the left (`MenuColumn`).
    ///
    /// Fitted to `room` and kept on the glass: the game's name at the size
    /// it is set at was wider than a 4:3 window's column at a small
    /// interface size, and stood half off the left edge.
    fn title_at(&self, p: &mut Painter, text: &str, x: f32, y: f32, room: f32) {
        let scale = crate::ui::style::size(crate::ui::style::Text::Display);
        let (scale, colour) = crate::ui::style::text_of("title", scale, widgets::ink::gold());
        let scale = widgets::fitted_scale(text, scale, room, 0.4);
        let height = widgets::cell_height(scale);
        let half = widgets::ink_width(text, scale) / 2.0;
        let x = if half * 2.0 >= room { 0.0 } else { x.clamp(-room / 2.0 + half, room / 2.0 - half) };
        if let Some(at) = crate::ui::style::place("title", Rect::new(x - half, y - height, x + half, y)) {
            p.text_centred(text, at.centre_x(), at.y1, scale, colour);
        }
    }

    fn build_main(&mut self, p: &mut Painter, cursor: Option<(f32, f32)>, ctx: &MenuContext) {
        // A column of five buttons with a lot of air round it -- so
        // unlike the forms, this one has room and can take most of what
        // is asked for. The title, the subtitle and the version line
        // stay the size they are: they are read once and never pressed.
        //
        // **At the left of the glass now, on a band of its own, with the
        // world clear on the right** -- see `MenuColumn` for why, and for
        // what was tried instead.
        let layout = ctx.layout;
        // **Where the column stands depends on whether a scene is wanted,
        // not on whether one has arrived.** With the backdrop switched on
        // the column keeps to the left so the world on the right is the
        // other half of the composition (`MenuColumn`). With it switched
        // off there is nothing on the right ever to balance it, and a
        // column against the left edge of an empty glass was three
        // quarters of a screen of nothing -- so the whole menu stands in
        // the middle, the buttons on a panel of their own.
        //
        // Asked of the setting rather than of `ctx.background` because the
        // scene is built on another thread and arrives a moment after the
        // menu does: keyed to its arrival, the menu would open centred and
        // then jump to the left under the player's pointer.
        let beside_a_scene = ctx.settings.menu_background;
        let column = if beside_a_scene { MenuColumn::of(layout) } else { MenuColumn::centred(layout) };
        match ctx.background {
            // The scene is the one thing behind this screen worth seeing,
            // so it is left alone right of the column, and the column
            // stands on a solid slab of the menu's own panel -- see
            // `MenuColumn::band` for why it is not a veil any more.
            Backdrop::Scene(_) => column.band(p),
            // No scene: the flat dark the menu has always been -- and, while
            // a scene is still being built, the band it will stand on, so
            // nothing moves when the world appears behind it.
            Backdrop::Bare => {
                p.scrim(MENU_SCRIM);
                if beside_a_scene {
                    column.band(p);
                }
            }
        }
        // The game's name, or "VOXEL GAME" in the build without one
        // (`brand`).
        // **The whole stack a tenth lower than it stood**, so the name and
        // the buttons sit in the middle of the glass between the top edge
        // and the version line: at 0.62 the stack's middle was a tenth
        // above the screen's, and under the last button stood four tenths
        // of empty slab -- the column read as hung from the top rather
        // than standing.
        const DROP: f32 = 0.10;
        // The band between the subtitle and the version line, and what
        // five buttons and four gaps come to inside it. See
        // `Layout::within`.
        const STACK: f32 = 0.105 * 5.0 + 0.03 * 4.0;
        // Where the version line is written, and the air kept over it.
        const VERSION_TOP: f32 = -0.82;
        // As much as two buttons stand apart and more: at the gap alone a
        // phone's panel read as sitting on the version line.
        const VERSION_AIR: f32 = 0.06;
        // In the middle the buttons stand on a panel, and its pad comes out
        // of the room: measured to the buttons alone, a phone's
        // finger-high column put the panel's foot on the version line.
        let panel_pad = if beside_a_scene { 0.0 } else { layout.at(0.03) + widgets::PANEL_BORDER };
        let content = layout.within(0.2525 - DROP + 0.75 - panel_pad, STACK);
        let width = column.width;
        let height = content.at(0.105).max(content.finger());
        let pitch = height + content.at(0.03);
        let shown = if crate::brand::CREDITS { 5 } else { 4 };
        let stack = height * shown as f32 + content.at(0.03) * (shown as f32 - 1.0);
        // **...and lifted back up, as far as it takes, when a finger-high
        // column would run onto the version line.** `within` shrinks the
        // buttons to their room, but the finger is a floor under that, and
        // on a phone at the top of the size range five fingers and their
        // gaps are taller than the room: the last button was drawn over the
        // version, and a tenth lower it would have been at the foot of the
        // glass. Never so far the title leaves the top of it.
        let foot = 0.2525 - DROP - stack - panel_pad;
        let lift = (VERSION_TOP + VERSION_AIR - foot).clamp(0.0, 0.95 - (0.62 - DROP));
        let shift = lift - DROP;
        self.title_at(p, crate::brand::TITLE, column.centre, 0.62 + shift, layout.edge() * 2.0);
        // Fitted to the column: "мир из блоков" is short, but a column is
        // narrower than the glass the line was written for.
        let subtitle = say(ctx, Msg::Subtitle);
        let heading = crate::ui::style::size(crate::ui::style::Text::Heading);
        // ...and never under what a phone can read (`Layout::smallest_writing`),
        // which the heading size alone, drawn unscaled, was: capitals of 6 dp.
        let heading = widgets::fitted_scale(subtitle, heading.max(layout.smallest_writing()), column.width, 0.7);
        p.text_centred(subtitle, column.centre, 0.44 + shift, heading, widgets::ink::faded());
        let top = 0.2525 + shift;

        // **A scored line between the name and the buttons**, midway from
        // the subtitle's foot to the first button: the name is something
        // read and the buttons are something pressed, and with nothing
        // between them the subtitle read as the first button's caption.
        // Two thirds of the column wide, so it marks the middle without
        // reaching for the edges the buttons already draw.
        // Only on the band: in the middle the buttons stand on a panel,
        // whose own edge is that line.
        let subtitle_foot = 0.44 + shift - widgets::cell_height(heading);
        if beside_a_scene {
            p.rule(column.centre - width / 3.0, column.centre + width / 3.0, (subtitle_foot + top) / 2.0, p.theme().dark);
        } else {
            // The buttons on a panel, standing in the middle: what makes a
            // column in the middle of the glass a menu rather than five
            // tiles floating in the dark. Its pad is the gap between two
            // buttons plus the frame, so the buttons stand off the frame
            // the way they stand off each other.
            let pad = panel_pad;
            p.panel(Rect::new(column.centre - width / 2.0 - pad, top - stack - pad, column.centre + width / 2.0 + pad, top + pad));
        }
        // Measured from the top of the first button rather than from its
        // centre, so a taller column grows downward into the air it has
        // rather than up through the subtitle.
        let mut y = top - height / 2.0;
        for (index, (label, action)) in [
            (say(ctx, Msg::Singleplayer), Action::OpenWorlds),
            (say(ctx, Msg::Multiplayer), Action::OpenServers),
            (say(ctx, Msg::Settings), Action::OpenSettings),
            (say(ctx, Msg::Credits), Action::OpenCredits),
            (say(ctx, Msg::Quit), Action::Quit),
        ]
        .into_iter()
        // No CREDITS in the build with no authors on it (`brand`). Left
        // out before `enumerate`, so each index is still its place in
        // `focus_actions`, which leaves it out the same way.
        .filter(|(_, action)| crate::brand::CREDITS || *action != Action::OpenCredits)
        .enumerate()
        {
            let rect = Rect::centred(column.centre, y, width, height);
            self.add_menu_button(p, cursor, rect, label, action, index);
            y -= pitch;
        }

        // Never under what a phone can read (`Layout::smallest_writing`): at
        // 0.8 it was capitals of 5 dp there, a number nobody could make out.
        p.text_centred(ctx.version, column.centre, VERSION_TOP, 0.8f32.max(ctx.layout.smallest_writing()), widgets::ink::faded());
    }

    fn build_servers(&mut self, p: &mut Painter, cursor: Option<(f32, f32)>, ctx: &MenuContext) {
        let layout = ctx.layout;
        self.backdrop(p, ctx);
        let any = !self.servers.servers.is_empty();
        let selected = self.selected;
        let actions = [
            (say(ctx, Msg::Play), Action::Connect(selected), any),
            (say(ctx, Msg::Add), Action::Add, true),
            (say(ctx, Msg::Edit), Action::Edit(selected), any),
            (say(ctx, Msg::Delete), Action::Delete(selected), any),
            (say(ctx, Msg::Back), Action::Back, true),
        ];
        let help = say(ctx, crate::ui::lang::by_input(Msg::ServersHelp, Msg::ServersHelpTouch));
        let frame = Frame::of(layout, layout.panel_half_width(1.4), &actions.iter().map(|a| a.0).collect::<Vec<_>>(), help, false);
        self.title(p, layout, say(ctx, Msg::Servers));

        let pad = layout.at(STEP * 1.5);
        let gap = layout.at(STEP * 0.5);
        let row_height = layout.at(0.11).max(layout.finger());
        let wanted = self.servers.servers.len().max(3) as f32;
        let tall = pad * 2.0 + row_height * wanted + gap * (wanted - 1.0);
        let panel = Rect::new(frame.body.x0, (frame.body.y1 - tall).max(frame.body.y0), frame.body.x1, frame.body.y1);
        let row_height = row_height.min(panel.height() - pad * 2.0);
        p.panel(panel);
        if self.servers.servers.is_empty() {
            let (line, scale) = widgets::fit_line(
                say(ctx, crate::ui::lang::by_input(Msg::NoServersYet, Msg::NoServersYetTouch)),
                layout.content(),
                panel.width() - pad * 2.0,
            );
            let cap = widgets::cap_height(scale);
            p.text_centred(&line, panel.centre_x(), panel.centre_y() + cap / 2.0, scale, widgets::ink::faded());
        }

        let visible = (((panel.height() - pad * 2.0 + gap + 0.002) / (row_height + gap)) as usize).max(1);
        self.server_visible = visible;
        self.server_scroll = self.clamp_server_scroll(self.server_scroll as i32);
        let first = self.server_scroll;
        let gutter = layout.at(0.022);
        let mut y = panel.y1 - pad - row_height;
        for index in first..self.servers.servers.len().min(first + visible) {
            let rect = Rect::new(panel.x0 + pad, y, panel.x1 - pad - gutter, y + row_height);
            let chosen = index == self.selected;
            self.list_row(p, cursor, rect, chosen);
            let entry = &self.servers.servers[index];
            p.row_labels(
                rect,
                layout.at(0.025),
                &entry.name,
                if chosen { widgets::ink::text() } else { widgets::ink::faded() },
                &entry.address,
                widgets::ink::faded(),
                layout.content(),
            );
            let action = if chosen { Action::Connect(index) } else { Action::Select(index) };
            self.hot.push((rect, action));
            y -= row_height + gap;
        }
        p.scrollbar(
            Rect::new(panel.x1 - pad - gutter + layout.at(0.006), panel.y0 + pad, panel.x1 - pad, panel.y1 - pad),
            first,
            visible,
            self.servers.servers.len(),
        );
        self.action_bar(p, cursor, ctx, &frame, actions.to_vec(), help, None);
    }

    fn build_form(&mut self, p: &mut Painter, cursor: Option<(f32, f32)>, ctx: &MenuContext, editing: bool) {
        let layout = ctx.layout;
        self.backdrop(p, ctx);
        let actions = [(say(ctx, Msg::Save), Action::Save, true), (say(ctx, Msg::Cancel), Action::Cancel, true)];
        let help = say(ctx, crate::ui::lang::by_input(Msg::ServerFormHelp, Msg::ServerFormHelpTouch));
        let frame = Frame::of(layout, layout.panel_half_width(0.95), &actions.iter().map(|a| a.0).collect::<Vec<_>>(), help, true);
        if frame.titled {
            self.title(p, layout, say(ctx, if editing { Msg::EditServer } else { Msg::AddServer }));
        }
        let rows = FormRows::in_frame(layout, 3, &frame, (0.32, 0.14, 0.12));
        let panel = Rect::new(frame.body.x0, rows.panel_bottom(3), frame.body.x1, rows.top);
        p.panel(panel);
        let pad = layout.at(STEP * 2.5);
        let stars = masked(&self.password_input);
        for (index, msg) in [Msg::Name, Msg::Address, Msg::ServerPassword].into_iter().enumerate() {
            let (label_x, label_y, rect) = rows.row(panel, pad, index);
            let (label, size) = rows.label(say(ctx, msg));
            p.text(&label, label_x, label_y, size, widgets::ink::faded());
            let (text, field, hint) = match index {
                0 => (&self.name_input, Field::Name, Msg::ServerNamePlaceholder),
                1 => (&self.address_input, Field::Address, Msg::AddressPlaceholder),
                _ => (&stars, Field::Password, Msg::ServerPasswordHint),
            };
            p.text_field(rect, text, say(ctx, hint), self.focus == field, self.caret_visible());
            self.hot.push((rect, Action::Focus(field)));
            self.field_boxes.push((rect, field));
        }
        self.explain_under(p, layout, panel, frame.body.y0, say(ctx, Msg::AddressHelp));
        self.action_bar(p, cursor, ctx, &frame, actions.to_vec(), help, None);
    }

    fn build_connecting(&mut self, p: &mut Painter, cursor: Option<(f32, f32)>, ctx: &MenuContext, label: &str) {
        let layout = ctx.layout;
        let aspect = layout.aspect();
        let seconds = crate::ui::tips::clock();
        let tip = crate::ui::tips::tip_at(seconds, self.world_selected as u32);
        let actions = [(say(ctx, Msg::Cancel), Action::Cancel, true)];
        let frame = Frame::of(layout, layout.panel_half_width(1.15), &[actions[0].0], "", false);
        if let Some(orbit) = self.orbit.as_mut() {
            orbit.style = crate::ui::orbit::PlanetStyle::effective(ctx.settings.planet_style);
        }
        if let Some(orbit) = &self.orbit {
            // Over the planet being landed on: the globe above, the name
            // and a tip under it, CANCEL in the corner every screen has it in.
            crate::ui::orbit::paint_backdrop(p, Rect::new(-aspect, -1.0, aspect, 1.0), orbit.style);
            crate::ui::orbit::paint_loading(p, orbit, Rect::new(-aspect, -0.30, aspect, 0.98), orbit.clock);
            let (label, scale) = widgets::fit_line(label, layout.at(1.0), frame.body.width());
            p.text_centred(&label, 0.0, -0.32, scale, widgets::ink::text());
            let below = -0.32 - widgets::line_height(scale) - layout.at(STEP);
            let tip_top = self.paint_making(p, ctx, below, frame.body.width(), seconds).unwrap_or(-0.46);
            crate::ui::tips::paint(p, tip, ctx.settings.language, 0.0, tip_top, frame.body.width().min(2.4), layout.at(0.85));
            self.action_bar(p, cursor, ctx, &frame, actions.to_vec(), "", None);
            return;
        }
        self.backdrop(p, ctx);
        self.title(p, layout, say(ctx, Msg::Connecting));
        let (label, scale) = widgets::fit_line(label, layout.at(1.2), frame.body.width());
        p.text_centred(&label, 0.0, frame.body.y1, scale, widgets::ink::text());
        let below = frame.body.y1 - widgets::line_height(scale) - layout.at(STEP * 2.0);
        let tip_top = self.paint_making(p, ctx, below, frame.body.width(), seconds).unwrap_or(below);
        crate::ui::tips::paint(p, tip, ctx.settings.language, 0.0, tip_top, frame.body.width().min(2.4), layout.at(0.85));
        self.action_bar(p, cursor, ctx, &frame, actions.to_vec(), "", None);
    }

    /// **What the new world's making is doing**, under the connecting
    /// screen's name, while the server inside the game lays it
    /// (`worldgen::making`): the stage in a line and a bar under it, from
    /// `top` down. Returns where the next thing goes, or `None` -- nothing
    /// drawn -- while no world is being made (an old world opening, a
    /// server joined).
    ///
    /// **The bar is the four stages together**, each a quarter, the share
    /// of the one under way filled into its quarter: a bar that ran to the
    /// end once a stage and started again read as a world that kept
    /// starting over. A world that has no seam (a cylinder) passes that
    /// quarter at a stride. And a short light runs along the filled part
    /// on the clock, so a stage that reports nothing between its start and
    /// its end -- the rivers -- is still visibly a game at work, not a
    /// window that hung.
    fn paint_making(&self, p: &mut Painter, ctx: &MenuContext, top: f32, width: f32, seconds: f64) -> Option<f32> {
        let (stage, share) = self.making?;
        let layout = ctx.layout;
        let msg = match stage {
            Stage::Landing => Msg::MakingLanding,
            Stage::Seam => Msg::MakingSeam,
            Stage::Rivers => Msg::MakingRivers,
            Stage::Spawn => Msg::MakingSpawn,
            Stage::Chunks => Msg::MakingChunks,
        };
        let (line, scale) = widgets::fit_line(say(ctx, msg), layout.at(0.9), width);
        p.text_centred(&line, 0.0, top, scale, widgets::ink::faded());
        let made = making_share(stage, share);
        let half = (width * 0.5).min(0.6);
        let bar_top = top - widgets::line_height(scale) - layout.at(STEP * 0.5);
        let thick = layout.at(0.022);
        let bar = Rect::new(-half, bar_top - thick, half, bar_top);
        let rim = layout.at(0.005);
        p.quad(Rect::new(bar.x0 - rim, bar.y0 - rim, bar.x1 + rim, bar.y1 + rim), [0.85, 0.88, 0.92, 0.85]);
        p.quad(bar, [0.06, 0.08, 0.11, 0.95]);
        let filled = bar.x0 + bar.width() * made;
        if made > 0.0 {
            p.quad(Rect::new(bar.x0, bar.y0, filled, bar.y1), [0.42, 0.78, 0.45, 1.0]);
            // The light along the fill, a tenth of the bar, a pass every
            // second and a half.
            let run = (seconds / 1.5).fract() as f32;
            let glint = bar.width() * 0.1;
            let from = (bar.x0 + (filled - bar.x0 + glint) * run - glint).max(bar.x0);
            let to = (from + glint).min(filled);
            if to > from {
                p.quad(Rect::new(from, bar.y0, to, bar.y1), [0.70, 0.92, 0.70, 1.0]);
            }
        }
        Some(bar.y0 - layout.at(STEP * 2.0))
    }

    /// Whether the orbit's mark is somewhere a player can be put down:
    /// on land, on a planet that has finished forming.
    fn orbit_can_land(&self) -> bool {
        self.orbit.as_ref().is_some_and(|orbit| {
            orbit.is_formed()
                && orbit.picked.is_some_and(|(lat, lon)| orbit.facts_at(lat, lon).is_some_and(|cell| cell.land))
        })
    }

    /// The globe, and a panel beside it saying what the mark is on.
    ///
    /// **The globe takes what the panel leaves**, and the panel is as wide
    /// as its buttons need and no wider: on a phone the buttons are a
    /// finger tall and the writing half again as big, so the panel grows
    /// and the planet gives way -- it is still the biggest thing on the
    /// glass. A window taller than it is wide puts the panel under the
    /// globe instead of beside it.
    fn build_orbit(&mut self, p: &mut Painter, cursor: Option<(f32, f32)>, ctx: &MenuContext) {
        let layout = ctx.layout;
        let language = ctx.settings.language;
        let aspect = layout.aspect();
        let screen = Rect::new(-aspect, -1.0, aspect, 1.0);
        let planet_style = crate::ui::orbit::PlanetStyle::effective(ctx.settings.planet_style);
        crate::ui::orbit::paint_backdrop(p, screen, planet_style);
        let margin = 0.04;
        let tall = aspect < 1.1;
        let content = layout.content().max(1.0);
        let button_height = layout.at(0.10).max(layout.finger());
        let (panel, globe) = if tall {
            let panel_height = (0.62 * content + 2.0 * button_height).min(1.0);
            (
                Rect::new(-aspect + margin, -1.0 + margin, aspect - margin, -1.0 + margin + panel_height),
                Rect::new(-aspect, -1.0 + margin * 2.0 + panel_height, aspect, 1.0),
            )
        } else {
            let width = (0.80 * content).min(aspect * 0.9).max(0.62);
            (
                Rect::new(aspect - margin - width, -1.0 + margin, aspect - margin, 1.0 - margin),
                Rect::new(-aspect, -1.0, aspect - margin * 2.0 - width, 1.0),
            )
        };
        let Some(world) = self.orbit.as_ref().map(|orbit| orbit.world) else {
            return;
        };
        let can_land = self.orbit_can_land();
        let label_scale = layout.at(0.8).max(0.8);
        // The hint, at the top of the globe's side, on a plate: how to turn
        // it, on this hardware. It sat on the bottom edge once, over the
        // planet's rim and a star, and read as neither.
        let hint = say(ctx, crate::ui::lang::by_input(Msg::OrbitHint, Msg::OrbitHintTouch));
        let hint_size = widgets::fitted_scale(hint, widgets::size::note() * content, globe.width() * 0.92, 0.5);
        let hint_width = widgets::measure(hint, hint_size);
        let hint_height = widgets::line_height(hint_size);
        let plate = Rect::centred(globe.centre_x(), 1.0 - margin - hint_height / 2.0 - 0.01, hint_width + 0.06, hint_height + 0.03);
        // The row of buttons in the globe's foot corner: laid out below,
        // and kept clear of names here, as the plate is.
        let gap = layout.at(0.02);
        let side = button_height;
        let foot = globe.y0 + margin;
        let left = globe.x0 + margin;
        let name = say(ctx, planet_style.msg());
        let wide = (widgets::measure(name, widgets::size::body() * content) + side * 0.6).max(side * 2.0);
        let buttons = Rect::new(left, foot, (left + side * 2.0 + gap * 4.0 + wide).min(globe.x1 - margin), foot + side);
        if let Some(orbit) = self.orbit.as_mut() {
            orbit.area = globe;
            orbit.style = planet_style;
            orbit.hover = cursor.filter(|&(x, y)| globe.contains(x, y));
            orbit.keep_clear = vec![plate, buttons];
            let light = if orbit.is_formed() { crate::ui::orbit::Light::PICKING } else { crate::ui::orbit::Light::FORMING };
            crate::ui::orbit::paint_globe(p, orbit, orbit.view, orbit.clock, globe, light, Some(language), label_scale);
        }
        p.quad(plate, crate::ui::orbit::plate(planet_style));
        p.text_centred(hint, globe.centre_x(), plate.y1 - 0.015, hint_size, widgets::ink::faded());

        p.panel(panel);
        let pad = layout.at(0.04);
        let inner = panel.width() - pad * 2.0;
        let mut y = panel.y1 - pad;
        let line = |p: &mut Painter, text: &str, wanted: f32, colour: [f32; 4], y: &mut f32| {
            let size = widgets::fitted_scale(text, wanted, inner, 0.45);
            p.text(text, panel.x0 + pad, *y, size, colour);
            *y -= widgets::line_height(size) * 1.15;
        };
        line(p, say(ctx, Msg::OrbitTitle), widgets::size::title() * content, widgets::ink::gold(), &mut y);
        y -= 0.02;
        let orbit = self.orbit.as_ref().expect("checked above");
        if !orbit.is_formed() {
            let progress = orbit.progress();
            let text = if progress < 1.0 {
                say(ctx, Msg::OrbitForming).replace("{}", &format!("{}", (progress * 100.0).round() as i32))
            } else {
                say(ctx, Msg::OrbitNaming).to_string()
            };
            line(p, &text, widgets::size::body() * content, widgets::ink::text(), &mut y);
            let bar = Rect::new(panel.x0 + pad, y - 0.03, panel.x1 - pad, y);
            p.quad(bar, crate::ui::orbit::style::WELL);
            p.quad(Rect::new(bar.x0, bar.y0, bar.x0 + bar.width() * progress, bar.y1), crate::ui::orbit::style::PROGRESS);
        } else if let Some((latitude, longitude)) = orbit.picked {
            match orbit.facts_at(latitude, longitude) {
                Some(cell) if cell.land => {
                    let place = match orbit.continent_at(latitude, longitude) {
                        Some(label) => label.name(language.tongue()).to_uppercase(),
                        None => say(ctx, Msg::OrbitIsland).to_string(),
                    };
                    line(p, &place, 1.1 * content, widgets::ink::text(), &mut y);
                    line(p, &crate::ui::names::biome(cell.biome, language), widgets::size::body() * content, widgets::ink::text(), &mut y);
                    let weather = format!(
                        "{}, {}",
                        say(ctx, crate::ui::orbit::warmth(cell.temperature)),
                        say(ctx, crate::ui::orbit::wetness(cell.rainfall))
                    );
                    line(p, &weather, widgets::size::body() * content, widgets::ink::faded(), &mut y);
                    let height = say(ctx, Msg::OrbitHeight)
                        .replace("{}", &(cell.height - primitive_shared::worldgen::SEA_LEVEL).max(0).to_string());
                    line(p, &height, widgets::size::note() * content, widgets::ink::faded(), &mut y);
                    let (degrees, walk) = crate::ui::orbit::from_the_equator(latitude, orbit.size, language);
                    line(p, &degrees, widgets::size::note() * content, widgets::ink::faded(), &mut y);
                    if let Some(walk) = walk {
                        line(p, &walk, widgets::size::note() * content, widgets::ink::faded(), &mut y);
                    }
                    // What is round it, a day's walk out, as far as the
                    // overview knows (`orbit::nearby`).
                    let near = crate::ui::orbit::nearby(orbit, latitude, longitude);
                    if !near.is_empty() {
                        y -= 0.01;
                        line(p, say(ctx, Msg::OrbitNearby), widgets::size::note() * content, widgets::ink::text(), &mut y);
                        let list = near.iter().map(|&msg| say(ctx, msg)).collect::<Vec<_>>().join(", ");
                        for row in widgets::wrap(&list, chars_that_fit(inner, widgets::size::note() * content)) {
                            line(p, &row, widgets::size::note() * content, widgets::ink::faded(), &mut y);
                        }
                    }
                    // **A close look at the mark**, in whatever room is left
                    // above the buttons: the same globe, as close as it
                    // comes, centred on the place. The panel was two-thirds
                    // empty, and this is the one picture that answers "is
                    // it coast, is it hills" before the player commits.
                    let floor = panel.y0 + pad + button_height * 2.0 + layout.at(0.02) + pad;
                    let room = (y - floor - 0.02).min(inner);
                    if room > 0.25 {
                        let closeup = Rect::new(panel.centre_x() - room / 2.0, y - 0.01 - room, panel.centre_x() + room / 2.0, y - 0.01);
                        p.quad(closeup, crate::ui::orbit::style::WELL);
                        let view = crate::ui::orbit::View { longitude, latitude, zoom: crate::ui::orbit::MOST_ZOOM };
                        crate::ui::orbit::paint_globe(p, orbit, view, orbit.clock, closeup, crate::ui::orbit::Light::PICKING, None, label_scale);
                        p.border(closeup, 0.004, [0.0, 0.0, 0.0, 0.8]);
                    }
                }
                _ => line(p, say(ctx, Msg::OrbitAtSea), widgets::size::body() * content, widgets::ink::danger(), &mut y),
            }
        } else {
            line(p, say(ctx, Msg::OrbitPickLand), widgets::size::body() * content, widgets::ink::faded(), &mut y);
        }

        // The two answers at the foot of the panel, a finger tall each.
        let skip = Rect::new(panel.x0 + pad, panel.y0 + pad, panel.x1 - pad, panel.y0 + pad + button_height);
        let land = Rect::new(skip.x0, skip.y1 + gap, skip.x1, skip.y1 + gap + button_height);
        self.add_button(p, cursor, land, say(ctx, Msg::OrbitLand), Action::Land(world), can_land);
        self.add_button(p, cursor, skip, say(ctx, Msg::OrbitSkip), Action::LandAnywhere(world), true);

        // **On the glass, in the globe's corner**: closer, further, and the
        // way the planet is drawn. A phone has no wheel, and a pinch is a
        // thing a player has to know to try; the style is the owner's
        // choice between four, made by looking at them side by side.
        // `orbit_touch` leaves a finger on these to the buttons.
        let minus = Rect::new(left, foot, left + side, foot + side);
        let plus = Rect::new(minus.x1 + gap, foot, minus.x1 + gap + side, foot + side);
        let switch = Rect::new(plus.x1 + gap * 3.0, foot, (plus.x1 + gap * 3.0 + wide).min(globe.x1 - margin), foot + side);
        self.add_button(p, cursor, minus, "-", Action::OrbitZoom(-1), true);
        self.add_button(p, cursor, plus, "+", Action::OrbitZoom(1), true);
        self.add_button(p, cursor, switch, name, Action::Tweak(Setting::PlanetStyle, 1), true);
    }

    fn build_failed(
        &mut self,
        p: &mut Painter,
        cursor: Option<(f32, f32)>,
        ctx: &MenuContext,
        label: &str,
        reason: &str,
    ) {
        let layout = ctx.layout;
        self.backdrop(p, ctx);
        let actions = [(say(ctx, Msg::Retry), Action::Retry, true), (say(ctx, Msg::Back), Action::Back, true)];
        let frame = Frame::of(layout, layout.panel_half_width(1.15), &actions.iter().map(|a| a.0).collect::<Vec<_>>(), "", false);
        self.title(p, layout, say(ctx, Msg::CannotConnect));
        // The server, and the reason in full, wrapped to the body: a
        // truncated network error tells the player nothing about what to fix.
        let room = frame.body.width();
        let (label, label_scale) = widgets::fit_line(label, layout.at(1.2), room);
        p.text_centred(&label, 0.0, frame.body.y1, label_scale, widgets::ink::text());
        let mut y = frame.body.y1 - widgets::line_height(label_scale) - layout.at(STEP);
        // As big as asked, unless the wrapped reason would run past the
        // body into the bar: then smaller until it fits.
        let mut size = layout.at(0.9);
        let mut lines = widgets::wrap_to(reason, size, room);
        while size > 0.4 && widgets::line_height(size) * lines.len() as f32 > y - frame.body.y0 {
            size *= 0.9;
            lines = widgets::wrap_to(reason, size, room);
        }
        for line in lines {
            p.text_centred(&line, 0.0, y, size, widgets::ink::danger());
            y -= widgets::line_height(size);
        }
        self.action_bar(p, cursor, ctx, &frame, actions.to_vec(), "", None);
    }

    fn build_paused(&mut self, p: &mut Painter, cursor: Option<(f32, f32)>, ctx: &MenuContext) {
        // **The main menu's composition, over the world.** A band down
        // the left of the glass with the name at the top, the entries
        // under it and the key to the gauges at its foot; the world on
        // the right dimmed, not covered -- seeing where you left off is
        // half of what makes it read as a pause rather than a disconnect.
        //
        // It was a title, a line of key and a framed box of five words
        // in the middle of the glass: the same entries the main menu has
        // drawn in a column since it learnt to stand beside its scene,
        // in another shape, so the two screens a player sees most read
        // as two different games. Rejected for the same reason: a box in
        // the middle hides the middle of the world, which is the part a
        // paused player is looking at.
        let layout = ctx.layout;
        p.scrim(widgets::SCRIM);
        let column = MenuColumn::of(layout);
        column.band(p);
        // Kept on the glass rather than in the column (`title_at` clamps
        // to a room centred on the glass): the word is short in every
        // language, and a room the column's width would have pulled it
        // to the middle of the screen.
        self.title_at(p, say(ctx, Msg::Paused), column.centre, TITLE_TOP, layout.edge() * 2.0);
        let title_foot = TITLE_TOP - widgets::cell_height(crate::ui::style::size(crate::ui::style::Text::Display));

        // The key first, from the floor up, because its height is what
        // the entries have to give way to -- and not the other way round:
        // the entries are a finger tall whatever is asked of them.
        let shown = self.paused_entries();
        let entries = shown.len();
        let gap = layout.at(STEP);
        let top = title_foot - layout.at(STEP * 3.0);
        let height = button_height(layout);
        let stack = height * entries as f32 + gap * (entries as f32 - 1.0);
        // Never less than a third of the glass, though: at the largest
        // sizes five buttons would reach the floor, and a key with no room
        // was a key printed upside down under it. The entries give way
        // instead, down to a finger.
        let legend_top = (top - stack - layout.at(STEP * 3.0)).clamp(BAR_FLOOR + 0.34, -0.30);
        let legend_floor = self.gauge_legend(p, ctx, &column, (BAR_FLOOR, legend_top));

        // The entries, squeezed only if five of them would not stand
        // between the title and the key -- and never under a finger.
        let room = top - legend_floor - layout.at(STEP * 3.0);
        let height = height.min((room - gap * (entries as f32 - 1.0)) / entries as f32).max(layout.finger());
        let mut y = top - height / 2.0;
        for (index, (label, action)) in shown.into_iter().enumerate() {
            let label = match label {
                Entry::Says(msg) => say(ctx, msg).to_string(),
                Entry::OpenAt(address) => format!("{} {address}", say(ctx, Msg::OpenAt)),
            };
            let rect = Rect::centred(column.centre, y, column.width, height);
            self.add_menu_button(p, cursor, rect, &label, action, index);
            y -= height + gap;
        }
    }

    /// The pause screen's entries, in order: what it draws and what the
    /// keys step through, from one list.
    fn paused_entries(&self) -> Vec<(Entry, Action)> {
        let mut entries = vec![(Entry::Says(Msg::Resume), Action::Resume), (Entry::Says(Msg::Settings), Action::OpenSettings)];
        // **Under the settings, in a world inside the game only**: the
        // world is the player's to share, and a server somebody else runs
        // is not. Once open it names where, which is what the friend at the
        // other screen has to type.
        match &self.hosting {
            Hosting::NotHere => {}
            Hosting::Closed => entries.push((Entry::Says(Msg::OpenToNetwork), Action::OpenToNetwork)),
            Hosting::Open(address) => entries.push((Entry::OpenAt(address.clone()), Action::OpenToNetwork)),
        }
        entries.extend([
            // Here and not on the main menu: the list is a fact about a
            // server, and the main menu is the screen with no server
            // behind it. See `Screen::Extensions`.
            (Entry::Says(Msg::Extensions), Action::OpenExtensions),
            (Entry::Says(Msg::LeaveWorld), Action::LeaveWorld),
            (Entry::Says(Msg::Quit), Action::Quit),
        ]);
        entries
    }

    /// The key to the strips over the hotbar.
    ///
    /// **The complaint: "что за полоска под температурой".** The player
    /// was looking at the water bar. The gauges now carry a mark each
    /// (see `hud::GAUGE_LEGEND`), which answers it for a stomach and a
    /// drop and does not for a bolt or a thermometer -- so the six are
    /// named here, once, with the same marks beside them and **in the
    /// order they are stacked on screen**.
    ///
    /// ## Why on the pause screen and nowhere else
    ///
    /// Because it is where somebody who does not understand what they
    /// are looking at already goes, and because it is the only screen
    /// over the world that costs nothing to put this on: the HUD itself
    /// must stay silent -- it fades out entirely when nothing is wrong
    /// -- and printing four words beside four strips for the whole of a
    /// session is the thing that design exists to avoid.
    ///
    /// ## Why at the foot of the column
    ///
    /// The pause screen is the main menu's column now -- the same band
    /// down the left of the glass, the world dimmed on the right -- and
    /// the foot of that column is where the main menu writes its version
    /// line: the one place on it that is read and never pressed. Seven
    /// short lines, a mark and a word each, are a key the eye runs down;
    /// the one long line it was, under the title, ran across the whole
    /// glass and at a large interface size was shrunk to fit it.
    /// Draws the key in the column, its last line standing on `floor`,
    /// no higher than `ceiling`; answers the top of what it drew.
    fn gauge_legend(&self, p: &mut Painter, ctx: &MenuContext, column: &MenuColumn, (floor, ceiling): (f32, f32)) -> f32 {
        use crate::ui::hud;
        let layout = ctx.layout;
        let items = hud::GAUGE_LEGEND;
        let title = say(ctx, Msg::GaugesTitle);

        // A line is a mark, air and a word, in units of the scale it is
        // drawn at, so the fit below is a division rather than a search.
        const ICON: f32 = 0.040;
        const AFTER_ICON: f32 = 0.014;
        let widest = items
            .iter()
            .map(|gauge| ICON + AFTER_ICON + widgets::measure(say(ctx, gauge.name), 1.0))
            .fold(widgets::measure(title, 1.0), f32::max);
        let lines = items.len() as f32 + 1.0;
        let pitch_at_one = widgets::line_height(1.0).max(ICON) * 1.15;
        // Three caps, the smallest winning: the note size grown as the
        // player asked, the column's width, and the band between the floor and the
        // entries. A key with its last lines cut off has stopped
        // answering the question it exists for, so it gives size instead.
        // Small print: the entries are what is pressed, the key is read.
        let scale = layout
            .at(widgets::size::note())
            .min(column.width / widest.max(1e-4))
            .min((ceiling - floor) / (lines * pitch_at_one));
        // **...and on a phone, left off rather than shrunk past reading.**
        // The squeeze took it to capitals of 5 dp under the buttons of a
        // phone's pause screen -- a key nobody could read, standing where a
        // thumb rests. The bolt and the thermometer it explains are on the
        // HUD itself, at a size that can be (`hud::PHONE_STRIP_DP`).
        if scale < layout.smallest_writing() {
            return floor;
        }
        let pitch = pitch_at_one * scale;
        let left = column.centre - widest * scale / 2.0;
        let cap = widgets::cap_height(scale);
        // From the floor up: the last gauge on the floor, the caption on
        // top, so the key stands on the same line the bars of a form do.
        //
        // **The column's order, which is not the same way up on both
        // shapes**: a desktop's stands on the floor in the bottom corner
        // with the food at its foot, a phone's hangs from the top corner
        // with the food at its head (`hud::row_rect`). A key read the
        // other way up from the thing it explains is the legend in a
        // different order from the stack that this list exists to avoid.
        let mut centre_y = floor + pitch / 2.0;
        let upward: Vec<&hud::Gauge> = if layout.is_touch() { items.iter().collect() } else { items.iter().rev().collect() };
        for gauge in upward {
            let side = ICON * scale;
            // **Each mark in its own meter's colour**, which turns a
            // list of names into a key: the violet moon here *is* the
            // violet strip over the hotbar.
            hud::draw_mark(p, gauge.icon, gauge.picture, (left + side / 2.0, centre_y), side, gauge.ink);
            p.text(say(ctx, gauge.name), left + (ICON + AFTER_ICON) * scale, centre_y + cap / 2.0, scale, widgets::ink::text());
            centre_y += pitch;
        }
        p.text(title, left, centre_y + cap / 2.0, scale, widgets::ink::faded());
        centre_y + pitch / 2.0
    }
}

/// Who made what, in the order the screen shows them.
///
/// A table rather than a formatted // of text: the screen lays it out
/// in two columns, and a credit whose role is not spelled out is not
/// really a credit.
///
/// **Empty in the unbranded build**, and not merely unreachable: the
/// button is gone there too (`brand::CREDITS`), but a name left in this
/// table would still be in the binary for anyone who looks.
pub const CREDITS: &[(Msg, &str)] = if crate::brand::CREDITS {
    &[
        (Msg::RoleTextures, "NYukichi.I"),
        (Msg::RoleCode, "Claude (Anthropic)"),
        (Msg::RoleCode, "George Perry Floyd Jr"),
        (Msg::RoleEngine, "Rust, wgpu, tokio"),
    ]
} else {
    &[]
};

/// Where the main menu stands: a column at the left of the glass, on a
/// band of its own, with the world it opens over left clear on the right.
///
/// ## Why the left
///
/// The owner's words were "put the main menu's element on the left". The
/// menu used to be a column in the middle of a veil over the whole glass,
/// and the scene behind it -- a shore, a wood, a cave, rendered live for
/// this screen (`logic::menu_scene`) -- was a dark texture showing round
/// the edges of a stack of buttons. Moved to the left on its own band, the
/// right two thirds of a 16:9 window are the scene at full strength: the
/// screen reads as a place with a sign standing in it, which is what the
/// live backdrop was built to be.
///
/// **The band is a solid slab of the menu's panel** with its frame on the
/// right (`MenuColumn::band`): every word is read against that panel, and
/// nothing is written on the right to need anything at all. It was a veil
/// with a soft edge until the owner asked for nothing translucent under
/// the menu.
///
/// ## The margin, and why it is a guess on a phone
///
/// Android does not tell this interface where its display cutout is
/// (`android-activity` 0.5 reports that insets changed, not what they
/// became -- the same gap `widgets::KEYBOARD_TOP` is written around), and a
/// phone held sideways puts the cutout on one of the two short edges. So
/// the column keeps a finger and a half off the left edge on a phone,
/// which clears the punch-holes and the curved glass of the phones this
/// game has been measured on, and a desktop's own air on a desktop.
///
/// ## Rejected
///
/// * **Moving the pause screen with it.** Its key to the gauges is one line
///   as wide as the glass (`Menu::gauge_legend`), and in a column it would
///   be lettered at a third of its size; the world behind the pause screen
///   is already seen round a centred column, dimmed rather than covered.
/// * **A panel with a frame.** A framed box at the left reads as a dialog
///   that has slid off-centre; a band from the edge reads as the edge of
///   the menu. The band keeps the frame on its one visible edge, and only
///   that edge.
/// * **A veiled band whose right edge fades into the scene**, which is what
///   this was: the owner's words were that there should be no translucent
///   transition under the elements. A fade is the scene and the menu both
///   half-present in one strip, and it read as smoke rather than as a
///   material.
/// * **Text shadow over the bare scene, and no slab.** The title and the
///   version line would read; the buttons would be stone slabs floating in
///   the sky with nothing joining them into one menu.
/// * **The column centred in the left half.** On a 22:9 phone that is a
///   column floating in the middle of nowhere a thumb rests; against the
///   edge it is where the left thumb already is.
#[derive(Debug, Clone, Copy)]
struct MenuColumn {
    /// The column's middle, which the title, the buttons and the version
    /// line are centred on.
    centre: f32,
    /// How wide the buttons are -- what the centred column always had.
    width: f32,
    /// Where the slab under the column ends: its framed right edge.
    edge: f32,
    /// The left edge of the glass, which the slab runs off.
    glass_left: f32,
}

impl MenuColumn {
    /// Air between the left edge of the glass and the column, on a desktop.
    const MARGIN: f32 = 0.14;
    /// Air between the column and the slab's edge.
    const PAD: f32 = 0.10;

    fn of(layout: widgets::Layout) -> Self {
        let margin = Self::MARGIN.max(layout.finger() * 1.5);
        // **Never past the middle of the glass.** The column grows with the
        // interface size like the centred one did, and at 2.0 on a 16:9
        // window that was 1.8 wide -- a left column reaching across the
        // middle is a centred column standing a little to the left, with
        // the scene squeezed out of the one side it was moved to show.
        // The buttons still grow in height; only their width stops.
        let room = (layout.aspect() - margin).max(0.2);
        let width = (layout.panel_half_width(0.45) * 2.0).min(room);
        let left = -layout.aspect() + margin;
        Self { centre: left + width / 2.0, width, edge: left + width + Self::PAD, glass_left: -layout.aspect() }
    }

    /// The same column in the middle of the glass, for a menu with no
    /// scene to stand beside (`menu_background` off): as wide as the left
    /// one, so switching the backdrop moves the menu and does not resize
    /// it. It has no band, so `edge` is only its right side.
    fn centred(layout: widgets::Layout) -> Self {
        let left = Self::of(layout);
        Self { centre: 0.0, width: left.width, edge: left.width / 2.0, glass_left: -layout.aspect() }
    }

    /// The slab behind the column: the menu's own panel, solid, from off
    /// the left edge of the glass to `edge`, where its frame is the one
    /// edge that shows.
    ///
    /// **Opaque and hard-edged, because the owner asked for nothing
    /// see-through under the menu.** It was a veil at 0.85 with its right
    /// edge fading over sixteen steps into the scene -- a soft dark smear
    /// down the left of the glass, the one translucent transition left on
    /// a screen otherwise made of stone and hide. The slab is the material
    /// every other panel in the game is cut from, its frame and stitching
    /// included (`Painter::slab`), at full alpha: the words on it are read
    /// against the panel and nothing else, which is the contrast every menu
    /// panel is already held to (`small_text_is_readable_against_everything_it_is_drawn_on`),
    /// and the scene to the right of the frame is the scene, untouched.
    ///
    /// Bigger than the glass on three sides by a frame's width, so the
    /// frame's top, bottom and left fall off the screen and only the right
    /// edge -- the edge of the menu -- is drawn. That is what keeps it a
    /// side of the screen rather than the framed box "A panel with a frame"
    /// rejects in the type's notes.
    ///
    /// **Placed through the style sheet as `main.band`**, so the editor
    /// can widen or narrow it like any button.
    fn band(&self, p: &mut Painter) {
        let over = widgets::PANEL_BORDER;
        let authored = Rect::new(self.glass_left - over, -1.0 - over, self.edge, 1.0 + over);
        let Some(slab) = crate::ui::style::place("band", authored) else {
            return;
        };
        // The panel's charcoal, opaque. Every other panel lets the world
        // through at 88%; this one is read over a sunlit scene with the
        // game's name and its subtitle on it, and at 88% the subtitle
        // fell to 2.6:1 over a bright shore
        // (`every_word_over_the_menu_scene_is_readable_at_its_worst`).
        let [r, g, b, _] = p.theme().panel;
        p.slab(slab, [r, g, b, 1.0]);
    }
}

/// What stands behind a full-screen menu.
///
/// **Two states rather than a texture layer**, which is what this
/// carried when the backdrop was wallpaper. The menu used to *draw* its
/// own background -- a grid of tiled quads in the interface's own
/// vertex buffer. It does not any more: the world behind it is real
/// geometry drawn by the renderer in the pass before the interface, so
/// all the interface has left to decide is how hard to push it back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backdrop {
    /// Nothing of the menu's own: a paused world, or an empty sky.
    Bare,
    /// A generated patch of world -- see `logic::menu_scene`. Which
    /// place it is decides how hard the veil pushes: a cave and a
    /// sunset are two hundredths and two thirds of a screen of light
    /// respectively, and one veil for both is one of them ruined.
    Scene(Place),
}

/// What the menus need to read in order to draw themselves.
///
/// Borrowed per frame rather than owned, because the settings and the
/// world list are owned by `main.rs` -- the menu shows them and reports
/// what the player asked for, but never mutates them behind its back.
pub struct MenuContext<'a> {
    pub version: &'a str,
    /// Where the font lives in the texture array.
    pub font: crate::engine::texture::FontAtlas,
    pub settings: &'a ClientSettings,
    pub worlds: &'a Worlds,
    /// Whether there is a generated world behind this screen.
    pub background: Backdrop,
    /// What shape of screen this is being drawn on, and how big the
    /// player asked for it.
    ///
    /// **The menu is the one part of the interface that lays itself
    /// out** rather than being drawn for a desktop and multiplied
    /// afterwards, and this is what it lays itself out against. See
    /// `widgets::Layout` for why a phone needs the difference.
    pub layout: widgets::Layout,
}

/// The subset of the keyboard the menus care about.
///
/// **The editing keys carry their modifiers rather than arriving as
/// separate variants.** Shift and control turn four keys into twelve --
/// left, word-left, select-left, select-word-left and the same going
/// right -- and twelve variants is a match arm nobody keeps in step. A
/// flag on the key is the same information in the shape the field
/// actually consumes it: see `ui::field::TextField::move_caret`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Enter,
    Escape,
    Tab,
    /// `word` is control held: a whole word rather than a character.
    Backspace { word: bool },
    Delete { word: bool },
    /// `extend` is shift held: the selection grows rather than the
    /// caret jumping.
    Left { word: bool, extend: bool },
    Right { word: bool, extend: bool },
    Home { extend: bool },
    End { extend: bool },
    SelectAll,
    Char(char),
}

/// One edit of whichever field has focus.
///
/// Its own vocabulary rather than [`Key`] passed straight through,
/// because a key is a thing on a keyboard and an edit is a thing that
/// happens to text -- and exactly one of those two is what a phone,
/// which has neither Home nor control, would ever be able to send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edit {
    Backspace { word: bool },
    Delete { word: bool },
    Move { motion: Motion, extend: bool },
    SelectAll,
}

/// What a key does to the text in a field, or nothing when it is not an
/// editing key at all.
///
/// A free function rather than a method, so the two screens that have
/// fields share one answer -- which is the whole of the fix for a
/// settings row that only knew about Backspace.
fn edit_for(key: Key) -> Option<Edit> {
    Some(match key {
        Key::Backspace { word } => Edit::Backspace { word },
        Key::Delete { word } => Edit::Delete { word },
        Key::Left { word: false, extend } => Edit::Move { motion: Motion::Left, extend },
        Key::Left { word: true, extend } => Edit::Move { motion: Motion::WordLeft, extend },
        Key::Right { word: false, extend } => Edit::Move { motion: Motion::Right, extend },
        Key::Right { word: true, extend } => Edit::Move { motion: Motion::WordRight, extend },
        Key::Home { extend } => Edit::Move { motion: Motion::Home, extend },
        Key::End { extend } => Edit::Move { motion: Motion::End, extend },
        Key::SelectAll => Edit::SelectAll,
        _ => return None,
    })
}

/// How tall one row of the key-bindings screen is, on a desktop.
///
/// **A constant now, because the list scrolls.** It used to be a
/// division: the panel's height shared out between however many
/// bindings there were, clamped to a floor. Every binding added made
/// every row shorter, so the screen got quietly worse each time the
/// game gained a key -- and once the division hit its floor the rows
/// stopped shrinking and started running off the bottom of the panel
/// instead, which is a key nobody can rebind with nothing on screen
/// saying so. Between those two failures there was a band where it
/// merely looked bad: eighteen rows a third of a finger tall, each
/// with a key button thinner still.
///
/// None of that is a row's problem. **A row's height is not the
/// variable -- how many are on screen is**, which is what a window onto
/// the list gives you and what the settings screen has always had. So
/// this is `ListRows::HEIGHT`: the one row height every list on this
/// menu is drawn at.
///
/// Only the test in `keybinds` reads it now, which is the other half of
/// the same change: the screen no longer needs to be told how tall a
/// row is, because `ListRows` decides that for every list here. What is
/// left is somewhere for that test to check the number against without
/// writing it out a second time.
#[cfg(test)]
pub fn controls_row_height() -> f32 {
    ListRows::HEIGHT
}


#[cfg(test)]
#[path = "menu_tests.rs"]
mod tests;

/// The settings screen has to hold however many settings there are.
#[cfg(test)]
mod settings_layout_tests {
    use super::*;

    /// The panel the rows are laid out in; must match `build_settings`.
    /// Its top is under the strip of pages since there were pages:
    /// `0.76 - Menu::SETTINGS_TAB_HEIGHT`.
    const PANEL: (f32, f32) = (-0.62, 0.675);

    #[test]
    fn the_window_shows_rows_a_person_can_read() {
        // The list scrolls now, so the rows never shrink -- what has to
        // hold instead is that the window is worth scrolling: full-size
        // rows, and more than a couple of them at a time.
        const GAP: f32 = 0.014;
        const ROW_HEIGHT: f32 = 0.105;
        let height = PANEL.1 - PANEL.0;
        let visible = (((height - 0.06) / (ROW_HEIGHT + GAP)) as usize).max(1);
        assert!(
            visible >= 8,
            "only {visible} rows fit; the window is a slot, not a list"
        );
        // And the last visible row stays inside the panel.
        let bottom = PANEL.1 - 0.03 - visible as f32 * (ROW_HEIGHT + GAP);
        assert!(
            bottom >= PANEL.0 - ROW_HEIGHT,
            "the window admits a row the panel cannot hold"
        );
    }

    #[test]
    fn the_list_and_the_buttons_under_it_do_not_overlap() {
        // The buttons sit at y = -0.83..-0.73, and the notice above them
        // at -0.70. Nothing in the list may reach either.
        assert!(PANEL.0 > -0.70, "the panel reaches the notice line");
    }

    #[test]
    fn every_setting_is_on_the_screen_exactly_once() {
        // `ALL` is written out by hand next to the enum; a setting
        // missing from it is one no player can reach.
        let mut seen = Setting::ALL.to_vec();
        let before = seen.len();
        seen.dedup();
        assert_eq!(seen.len(), before, "a setting is listed twice");
        let settings = ClientSettings::default();
        for setting in Setting::ALL {
            assert!(!setting.label_in(&settings).is_empty());
        }
    }
}

/// The key-bindings screen is a scrolling list, and has to behave like
/// one.
#[cfg(test)]
#[path = "menu_controls_list_tests.rs"]
mod controls_list_tests;

/// Pictures of the key-bindings screen, for a person to look at.
///
/// **Its own twenty-line rasteriser, and that is deliberate.**
/// `ui::snapshot` already turns interface quads into a PNG, but it
/// renders a fixed cast of screens and every one of its helpers --
/// `write`, `fill`, `draw_glyph` -- is private to that module. Making
/// them public to take four pictures of one screen would widen a test
/// harness's surface for the sake of a tool; the twenty lines that fill
/// a box and stamp a glyph cost nothing here and leave that file alone.
///
/// What it draws is only what this screen has in it: boxes and text.
/// Block icons and triangles, which the pack and the map need, are not
/// here because the bindings list has neither.
///
/// ```text
/// KEYBIND_SHOT_DIR=shots/ui3/after cargo test -p primitive_client --lib \
///     keybind_shots -- --ignored --nocapture
/// PRIMITIVE_TOUCH_UI=1 KEYBIND_SHOT_DIR=shots/ui3/after \
///     cargo test -p primitive_client --lib keybind_shots -- --ignored --nocapture
/// ```
#[cfg(test)]
#[path = "menu_controls_shots_tests.rs"]
mod controls_shots;

/// The style sheet's name for a menu screen: its variant, spelled the
/// way an element id is (`Screen::CreatingWorld` is `creating_world`).
///
/// The variant only -- never its fields -- because a field is a world's
/// index or a server's address, and an override keyed by one would apply
/// to one world and not the next.
fn screen_scope(screen: &Screen) -> String {
    let debug = format!("{screen:?}");
    let variant: String = debug.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
    crate::ui::style::slug(&variant)
}

/// The style sheet's name for a button: what it does.
///
/// Its action *is* its identity -- see `ui::style::slug` -- with any text
/// it carries cut off, because a typed name or an address is not a
/// stable thing to key a layout by.
fn element_of(action: &Action) -> String {
    let debug = format!("{action:?}");
    let cut = debug.find('"').map_or(debug.as_str(), |at| &debug[..at]);
    crate::ui::style::slug(cut)
}
