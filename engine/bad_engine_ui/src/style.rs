//! The interface's style sheet: roles as data, one sheet, every screen.
//!
//! ## What this is the answer to
//!
//! The owner's words were that text looks different from one screen to
//! the next -- a title higher here, the line under it lower there, the
//! same kind of word in three near-whites -- and his suggestion was to
//! "just plug in CSS". He was right about the cause. Every screen in
//! this game carried its own numbers: the menu wrote its titles at 3.0,
//! the pack at 1.05, the stations at 1.30; the journal, the recipe book
//! and the give screen each had a private amber `[0.95, 0.72, 0.30]`
//! beside the shared `[1.00, 0.78, 0.28]`; the menu's ink, the stone's
//! ink and the over-the-world `TEXT` were three different whites. Each
//! number was chosen while looking at one screen, and nothing ever made
//! two screens agree. What CSS gives a web page is *one* place where
//! "a heading" is decided, read by every page. This file is that place.
//!
//! ## Why not CSS itself -- a browser, or a CSS engine
//!
//! Written down because it is the obvious suggestion and the wrong one
//! here, for reasons that are each sufficient on their own:
//!
//! * **Size.** An embedded browser (CEF, WebView2, a system WebView on
//!   Android) is tens to hundreds of megabytes and a second process; the
//!   whole game is one executable. A Rust layout engine with CSS (Servo's
//!   `stylo`, `blitz`, `taffy` plus a CSS parser) is still a large
//!   dependency tree for a phone build that is cross-compiled by hand.
//! * **The phone's frame.** The Adreno 710 budget is spent (see
//!   `CLAUDE.md`, "Where the frame goes"). The interface is one vertex
//!   list through one pipeline in one draw call; a browser composites its
//!   own layers and wants its own GPU surface, which on GLES is a second
//!   render target and a copy every frame the interface is up.
//! * **Input.** The interface is hit-tested by the exact inverse of what
//!   draws it, in its own space (`widgets`, rule 7). A browser owns its
//!   own hit testing, focus and text input -- and the phone's text path
//!   (`platform::Window::ime_owns_text`, GameTextInput) would have to be
//!   bridged into a second editor that knows nothing about it.
//! * **The look.** The game's letters are pixels on a sixteen-texel grid
//!   for the same reason its stone is; a browser draws hinted vector type
//!   and would have to be argued out of anti-aliasing every glyph.
//!
//! What was taken from CSS is the part that was missing: **roles as
//! data, one sheet, cascaded to every screen, edited without a
//! rebuild.** A size is asked for by what the text *is* (`Text::Title`,
//! `Text::Body`), a colour by what it *means* (`Ink::Danger`), a surface
//! by what the screen is *for* (`Surface::Reading`), and the numbers live
//! in a TOML file a person can open. A per-element override -- an offset,
//! a size, a scale, a colour, hidden -- is keyed by a stable element id,
//! the way a stylesheet targets `#id`, and it is applied to the very
//! rectangle a screen both draws and hit-tests, so a moved button answers
//! where it is drawn by construction (see [`place`]).
//!
//! ## Where the sheet comes from
//!
//! A sheet compiled into the binary is the default and is always there:
//! the game's own, handed over at startup ([`set_builtin`]), or until then
//! the one beside this file (`style.toml`, the charcoal look). A file on
//! disk wins over it -- the game names which ([`watch_file`]), the way a
//! block texture or the font does. On a desktop the file is re-read when
//! it changes ([`poll`]), so a running game picks up an edit -- from a
//! text editor -- within a second. A file that does not parse is reported
//! and ignored: the interface keeps the sheet it had rather than falling
//! apart mid-game.
//!
//! ## What was rejected
//!
//! **Constants with a comment saying "keep these in step".** That is
//! what there was, and it is what the audit found out of step.
//!
//! **Hex for everything, read as sRGB.** Colours *are* written as hex,
//! because that is what a person reads and a colour picker gives -- but
//! the theme's surfaces stay in `widgets::Theme` as linear numbers, each
//! one chosen backwards from a contrast it has to reach. A surface in the
//! sheet is a material name, not a colour, so nobody editing the sheet
//! can make the stone unreadable by nudging one hex digit.
//!
//! ## Three variants, and why stone and clay
//!
//! The owner asked for the whole interface redone in one style, "not
//! flat rectangles", and for three to choose between. Each was a skin
//! drawn by a tool (`tools/draw_ui_skin.py`) plus a material in this
//! sheet, pictured on the same four screens by a snapshot tool; the
//! tool, the pictures and the materials are all gone now (see
//! "Charcoal" below), and this is their history. All three cost the same to draw --
//! the same seventeen pictures, the same nine-slices, the same quads; a
//! variant is different pixels in the same layers, so the atlas does not
//! grow by one -- which left the choice to the two things that differ.
//!
//! 1. **Tanned hide and parchment, stitched.** The pack and a chest in
//!    leather, the menus and the settings on parchment. Rejected for
//!    what parchment does to the menu: a light material is written on in
//!    dark ink (`Theme::is_light`), and the menu also writes *off* its
//!    panels -- the game's name, the version, the help line under a form
//!    -- straight onto the dark wallpaper, where dark ink vanishes. And
//!    a leather pack beside a parchment menu was two materials again.
//! 2. **Dark carved wood, bone set into it.** One material everywhere,
//!    warm and readable. Rejected for the buttons: a pressable board is
//!    the panel's brown a shade lighter, told apart by a rim of bone a
//!    texel wide, and on a phone at arm's length that is a button the
//!    thumb has to look for.
//! 3. **Dressed stone in relief, buttons of fired clay** -- chosen.
//!    What can be pressed is terracotta and what cannot is warm grey, so
//!    every tap target in the game is found by colour before it is read,
//!    in daylight on a phone as at a desk; and stone and fired clay are
//!    the first two things this game's player ever makes anything out
//!    of. Its pictures: a chipped edge, a zigzag cut in relief with a
//!    boss in each corner, a chamfered cell, a tile with an incised line
//!    and a stamped dot in each corner.
//!
//! ## Charcoal, and why all three of those lost
//!
//! The owner's verdict on the stone and clay, worn for a release: "the
//! colours are as repulsive as they can be, text and elements run into
//! each other -- I said redo it, not put new textures on it." A second
//! attempt that kept the materials and moved things onto a spacing grid
//! was rejected for the same reason. Both answered the request with
//! *materials*, and the material was the complaint:
//!
//! * **Text on texture.** Every panel, row and button was a picture with
//!   grain in it, and every word sat on that grain. Readable by the
//!   contrast arithmetic (which measures the mean texel) and tiring by
//!   eye -- the complaint players make of Don't Starve's parchment.
//! * **Two loud colours fighting.** Terracotta buttons on warm grey, with
//!   amber headings on both: three saturated things on every screen and
//!   none of them meaning "this one". The 60-30-10 rule every game UI
//!   guide repeats is one neutral, a supporting value, and an accent that
//!   is *rare*; the clay made the accent the commonest thing on screen.
//! * **Heavy frames eating room.** A zigzag frame with corner bosses is
//!   0.030 of every panel's edge, the bevels another 0.008 of every
//!   button, and on a phone those are the thousandths a long Russian
//!   label needed -- so the labels shrank, crowded, and met their
//!   neighbours.
//!
//! What replaced them is what Valheim, Rust, The Forest and Vintage
//! Story converge on and what WCAG and the Xbox accessibility
//! guidelines ask for: **a flat, warm near-black panel, a little
//! see-through over the world, hairline edges, pale text, and one amber
//! that means "chosen, here, important".** `Theme::CHARCOAL` carries the
//! numbers and the contrasts; `widgets::Painter` draws it with fills and
//! hairlines (`Theme::flat`) and no surface pictures at all -- the
//! skin's *marks* (the vital icons, the pack's tab pictures) are kept,
//! because they are pictures of things, not surfaces to write on.
//!
//! **Rejected on the way:**
//!
//! * *Keep the skin, recolour it charcoal.* The grain is the problem,
//!   not its hue: a darker zigzag is still a zigzag under every word.
//! * *A cool blue-grey glass* (the menu's old `DARK`). Reads as an
//!   application laid over the game -- the reason the stone came in.
//!   Charcoal keeps a warm cast so it reads as the game's own night.
//! * *Parchment for the reading screens.* A light page in a dark
//!   interface is a second interface; it stays a material a sheet may
//!   choose, and nothing ships on it.
//! * *Accent-filled buttons everywhere.* A button is told from the panel
//!   by a 3:1 outline; amber is kept for what is chosen and for the
//!   focus ring, so it still means something when it appears.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;

use serde::Deserialize;

use crate::widgets::{Rect, Theme};

/// The sheet this crate carries: what the interface wears until a game
/// hands over its own ([`set_builtin`]).
pub const ENGINE_SHEET: &str = include_str!("style.toml");

// ------------------------------------------------------------------ roles

/// What a run of text *is*. Every size the interface writes at is one of
/// these, read from the sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Text {
    /// The game's name over the wallpaper, and a menu screen's own name.
    Display,
    /// The one word naming a panel: `INVENTORY`, `ANVIL`, `RULES`.
    Title,
    /// A heading inside a pane, between a title and the body.
    Heading,
    /// Anything a player reads as language. The default.
    Body,
    /// The small word naming a group of slots.
    Caption,
    /// A second line: a status, a reason, a tooltip.
    Note,
    /// The number stamped in a slot's corner.
    Count,
    /// Text over the world with no panel under it: chat, notices.
    Overlay,
}

/// What a colour *means*.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ink {
    /// Body text on the game's dark materials.
    Text,
    /// The quieter line: a hint, a unit, a disabled label.
    Faded,
    /// The one colour that is not grey: a heading, a chosen row.
    Accent,
    /// Something is wrong.
    Danger,
    /// Something is working.
    Good,
    /// The wordmark's light gold.
    Gold,
    /// A line the server or the client says, rather than a player.
    System,
}

/// What a screen is *for*, which decides the material it is drawn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Surface {
    /// The menus: before there is a world, or with it paused behind.
    Menu,
    /// The world's own screens: chests, hearths, stations.
    World,
    /// Things to read: the journal, notes, the map, server windows.
    Reading,
    /// The pack and anything carried.
    Bag,
    /// Settings and the other system screens.
    System,
}

/// A material a surface can be drawn in. Each is a `widgets::Theme`.
///
/// **Two, where there were seven.** Stone, the menu's old blue-black,
/// hide, plate, carved wood and the stone-and-clay were each a choice a
/// sheet could make, and each was measured against the inks of its day.
/// The inks are charcoal's now -- cream and amber chosen for a warm
/// near-black -- and on the stone's 0.14 grey the warning red comes to
/// 2.4:1: a sheet that chose one of them would get an interface it
/// cannot read. Their `Theme`s stay, because the skin's own tests draw
/// on them; a sheet cannot name them any more. Parchment stays a choice
/// because it carries its own dark inks (`[colour.on_light]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Material {
    /// Parchment: the one light material, written on in dark ink.
    Paper,
    /// Flat warm near-black, hairlines, one amber: what the interface
    /// wears.
    Charcoal,
}

impl Material {
    pub fn theme(self) -> Theme {
        match self {
            Material::Paper => Theme::PAPER,
            Material::Charcoal => Theme::CHARCOAL,
        }
    }
}

// ------------------------------------------------------------------ sheet

/// A colour as the sheet writes it: `"#rrggbb"` or `"#rrggbbaa"` in sRGB,
/// which is what a colour picker gives. Held linear, which is what the
/// interface's surface expects (it is an sRGB target; see
/// `ui::snapshot::the_snapshot_paints_what_the_real_pipeline_paints`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colour(pub [f32; 4]);

impl<'de> Deserialize<'de> for Colour {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        parse_hex(&text).map(Colour).ok_or_else(|| serde::de::Error::custom(format!("not a colour: {text:?} (want \"#rrggbb\")")))
    }
}

/// `"#rrggbb"` / `"#rrggbbaa"` (sRGB) to linear RGBA.
pub fn parse_hex(text: &str) -> Option<[f32; 4]> {
    let hex = text.trim().strip_prefix('#')?;
    if !(hex.len() == 6 || hex.len() == 8) || !hex.is_ascii() {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    let alpha = if hex.len() == 8 { byte(6)? as f32 / 255.0 } else { 1.0 };
    Some([to_linear(byte(0)?), to_linear(byte(2)?), to_linear(byte(4)?), alpha])
}

/// Linear RGBA to `"#rrggbb"` (or with alpha when it is not opaque):
/// `parse_hex` backwards, which is what the round-trip test holds it to.
#[cfg(any(test, feature = "test-support"))]
pub fn to_hex(colour: [f32; 4]) -> String {
    let [r, g, b, a] = colour;
    let mut text = format!("#{:02x}{:02x}{:02x}", to_srgb(r), to_srgb(g), to_srgb(b));
    if a < 0.999 {
        text.push_str(&format!("{:02x}", (a.clamp(0.0, 1.0) * 255.0).round() as u8));
    }
    text
}

fn to_linear(byte: u8) -> f32 {
    let c = byte as f32 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

#[cfg(any(test, feature = "test-support"))]
fn to_srgb(value: f32) -> u8 {
    let c = value.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round() as u8
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TypeScale {
    pub display: f32,
    pub title: f32,
    pub heading: f32,
    pub body: f32,
    pub caption: f32,
    pub note: f32,
    pub count: f32,
    pub overlay: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rhythm {
    /// Font pixels of air between two lines, on top of the glyph cell.
    pub leading: f32,
    /// Font pixels between the foot of a panel's title and its rule.
    pub title_air: f32,
    /// Font pixels from a panel title's baseline to the first baseline
    /// of the text under it -- the one distance the audit found
    /// different on every screen.
    pub title_to_body: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Space {
    /// Inside a panel's frame, before anything is written.
    pub pad: f32,
    /// Between two things in a column or a row.
    pub gap: f32,
    /// Either side of a button's label.
    pub button_text: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Colours {
    pub text: Colour,
    pub faded: Colour,
    pub accent: Colour,
    pub danger: Colour,
    pub good: Colour,
    pub gold: Colour,
    pub system: Colour,
    /// The same roles on a light material (paper): dark inks.
    pub on_light: OnLight,
}

/// Writing on paper. Every role a light surface can carry, each dark
/// enough for 4.5:1 on the palest surface paper has.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnLight {
    pub text: Colour,
    pub faded: Colour,
    pub accent: Colour,
    pub danger: Colour,
    pub good: Colour,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Materials {
    pub menu: Material,
    pub world: Material,
    pub reading: Material,
    pub bag: Material,
    pub system: Material,
}

/// One element's override, keyed in the sheet by its id
/// (`[element."main.open_worlds"]`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Override {
    /// Moved by this much, in interface units (a screen is 2.0 tall).
    #[serde(default)]
    pub offset: Option<[f32; 2]>,
    /// Grown by this much, width and height, about its centre.
    #[serde(default)]
    pub size: Option<[f32; 2]>,
    /// Its text written this many times bigger.
    #[serde(default)]
    pub scale: Option<f32>,
    /// Its text in this colour.
    #[serde(default)]
    pub colour: Option<Colour>,
    /// Not drawn, and not pressable.
    #[serde(default)]
    pub hidden: bool,
}

/// The whole sheet.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    #[serde(rename = "type")]
    pub type_scale: TypeScale,
    pub rhythm: Rhythm,
    pub space: Space,
    pub colour: Colours,
    pub material: Materials,
    #[serde(default)]
    pub element: BTreeMap<String, Override>,
}

impl Style {
    /// Reads a sheet. Every role must be named -- a sheet that leaves one
    /// out is a sheet whose author did not know it existed, and quietly
    /// filling it from somewhere else is how two screens drift apart.
    pub fn parse(text: &str) -> Result<Style, String> {
        let style: Style = toml::from_str(text).map_err(|e| e.to_string())?;
        style.check()?;
        Ok(style)
    }

    fn check(&self) -> Result<(), String> {
        let t = &self.type_scale;
        for (name, value) in [
            ("display", t.display),
            ("title", t.title),
            ("heading", t.heading),
            ("body", t.body),
            ("caption", t.caption),
            ("note", t.note),
            ("count", t.count),
            ("overlay", t.overlay),
        ] {
            // A size of nothing draws nothing, and a size of forty covers
            // the screen: both are typing mistakes rather than designs.
            if !(0.3..=6.0).contains(&value) {
                return Err(format!("type.{name} = {value} is outside 0.3..6.0"));
            }
        }
        Ok(())
    }

    pub fn size(&self, role: Text) -> f32 {
        let t = &self.type_scale;
        match role {
            Text::Display => t.display,
            Text::Title => t.title,
            Text::Heading => t.heading,
            Text::Body => t.body,
            Text::Caption => t.caption,
            Text::Note => t.note,
            Text::Count => t.count,
            Text::Overlay => t.overlay,
        }
    }

    pub fn ink(&self, role: Ink) -> [f32; 4] {
        let c = &self.colour;
        match role {
            Ink::Text => c.text.0,
            Ink::Faded => c.faded.0,
            Ink::Accent => c.accent.0,
            Ink::Danger => c.danger.0,
            Ink::Good => c.good.0,
            Ink::Gold => c.gold.0,
            Ink::System => c.system.0,
        }
    }

    pub fn material(&self, surface: Surface) -> Material {
        let m = &self.material;
        match surface {
            Surface::Menu => m.menu,
            Surface::World => m.world,
            Surface::Reading => m.reading,
            Surface::Bag => m.bag,
            Surface::System => m.system,
        }
    }
}

// ------------------------------------------------------------- the current one

/// The sheet in force. A leaked `&'static` per version, swapped whole.
///
/// **Leaked on purpose**, and the argument is worth writing down because
/// a leak reads like a bug. Every text call in the interface asks for the
/// sheet; handing out a reference costs one atomic load, where an
/// `Arc` would be a reference count bumped and dropped a few thousand
/// times a rebuild. A version is a few kilobytes and is replaced only
/// when a person saves the file, so a session of editing leaks less than
/// one texture -- and a reference handed out before a reload stays valid,
/// which an `Arc` swapped under a `&` would not.
static CURRENT: RwLock<Option<&'static Style>> = RwLock::new(None);

/// Bumped every time the sheet in force changes, so the frame loop can
/// rebuild an interface it would otherwise have kept (`UiKey`).
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// The game's own sheet, as text, if it has handed one over.
static GAME_SHEET: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();

/// The sheet in force when nothing has been published: the game's, or
/// failing that this crate's.
fn builtin() -> &'static Style {
    static BUILTIN: std::sync::OnceLock<&'static Style> = std::sync::OnceLock::new();
    BUILTIN.get_or_init(|| {
        let text = GAME_SHEET.get().copied().unwrap_or(ENGINE_SHEET);
        Box::leak(Box::new(Style::parse(text).expect("the built-in style sheet parses")))
    })
}

/// Hands over the game's own sheet -- the copy compiled into its binary
/// -- as the default every screen is drawn with.
///
/// **Before anything is drawn**, and once: the default is read the first
/// time any screen asks for a size or an ink, and it is fixed from then
/// on, the way a font is. A sheet handed over late is refused with an
/// `Err` that says so, rather than half the interface being drawn in one
/// sheet and half in the other. It is checked here, so a game whose
/// sheet does not parse finds out at the line that handed it over.
///
/// **Why a game has to say this at all**, when the engine has a sheet of
/// its own: the numbers in a sheet are a game's look -- its type scale,
/// its inks, its materials -- and the engine's are only a default. A
/// file on disk ([`watch_file`]) still wins over either.
pub fn set_builtin(sheet: &'static str) -> Result<(), String> {
    let wanted = Style::parse(sheet)?;
    if GAME_SHEET.set(sheet).is_err() && GAME_SHEET.get() != Some(&sheet) {
        return Err("another built-in style sheet was already handed over".to_string());
    }
    // `builtin` may already have been read -- with the engine's sheet, if
    // something was drawn first. The same numbers are no harm done.
    if *builtin() != wanted {
        return Err("the interface was drawn before the game's style sheet was handed over".to_string());
    }
    Ok(())
}

/// The sheet every screen is drawn with.
#[cfg(not(any(test, feature = "test-support")))]
pub fn style() -> &'static Style {
    CURRENT.read().ok().and_then(|s| *s).unwrap_or_else(builtin)
}

/// In a test binary, the built-in sheet unless *this thread* asked for
/// another -- the argument `widgets::skin` makes: a global changed by one
/// test would restyle every test running beside it.
#[cfg(any(test, feature = "test-support"))]
pub fn style() -> &'static Style {
    TEST_STYLE.with(|cell| cell.get()).unwrap_or_else(builtin)
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static TEST_STYLE: std::cell::Cell<Option<&'static Style>> = const { std::cell::Cell::new(None) };
}

/// Runs `body` with `sheet` in force on this thread.
#[cfg(any(test, feature = "test-support"))]
pub fn with_style<T>(sheet: Style, body: impl FnOnce() -> T) -> T {
    struct Restore(Option<&'static Style>);
    impl Drop for Restore {
        fn drop(&mut self) {
            TEST_STYLE.with(|cell| cell.set(self.0));
        }
    }
    let leaked: &'static Style = Box::leak(Box::new(sheet));
    let restore = Restore(TEST_STYLE.with(|cell| cell.replace(Some(leaked))));
    let answer = body();
    drop(restore);
    answer
}

/// Puts `sheet` in force for the whole process.
pub fn publish(sheet: Style) {
    let leaked: &'static Style = Box::leak(Box::new(sheet));
    if let Ok(mut current) = CURRENT.write() {
        *current = Some(leaked);
    }
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// How many times the sheet has changed since the start.
pub fn generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

/// Shorthand for the size of a role in the sheet in force.
pub fn size(role: Text) -> f32 {
    style().size(role)
}

/// The colour of a role in the sheet in force, for the surface being
/// written on: dark on paper, light everywhere else.
///
/// **The cascade CSS would give, done the cheap way.** Every screen asks
/// for "body text" (`widgets::ink::text`) without knowing what it is
/// drawn on, and a few hundred call sites do. The painter that is drawing
/// knows, and says so when it is made (`writing_on`); this answers by it.
/// Rejected: threading the surface through every call that names an ink
/// -- two hundred edits, and the first one forgotten is pale writing on
/// pale paper, which is exactly the failure the cascade exists to stop.
pub fn ink(role: Ink) -> [f32; 4] {
    ink_on(role, ON_LIGHT.with(std::cell::Cell::get))
}

/// The colour of a role on a light or a dark surface.
pub fn ink_on(role: Ink, light: bool) -> [f32; 4] {
    let sheet = style();
    if !light {
        return sheet.ink(role);
    }
    let c = &sheet.colour.on_light;
    match role {
        Ink::Text => c.text.0,
        Ink::Faded | Ink::System => c.faded.0,
        Ink::Accent | Ink::Gold => c.accent.0,
        Ink::Danger => c.danger.0,
        Ink::Good => c.good.0,
    }
}

thread_local! {
    /// Whether the painter being drawn with is on a light material.
    static ON_LIGHT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Says what the next writing on this thread is drawn on. Called by every
/// painter as it is made, so a screen is written for its own material
/// and the screen built after it starts afresh.
pub fn writing_on(light: bool) {
    ON_LIGHT.with(|cell| cell.set(light));
}

/// What the writing on this thread is drawn on now, for a screen that
/// writes inside a dark well on paper and has to put the paper back.
pub fn writing_on_light() -> bool {
    ON_LIGHT.with(std::cell::Cell::get)
}

/// The theme a surface is drawn in, its ink taken from the sheet.
pub fn theme(surface: Surface) -> Theme {
    style().material(surface).theme().styled()
}

// ------------------------------------------------------------------ the file

struct Watched {
    path: PathBuf,
    modified: Option<std::time::SystemTime>,
    checked: std::time::Instant,
}

static WATCHED: RwLock<Option<Watched>> = RwLock::new(None);

/// Reads the sheet at `path` if there is one, and remembers it for
/// [`poll`]: the file a person edits while the game runs.
pub fn watch_file(path: &Path) {
    let path = path.to_path_buf();
    let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    if path.is_file() {
        load(&path);
    }
    if let Ok(mut watched) = WATCHED.write() {
        *watched = Some(Watched { path, modified, checked: std::time::Instant::now() });
    }
}

fn load(path: &Path) -> bool {
    match std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|text| Style::parse(&text)) {
        Ok(sheet) => {
            publish(sheet);
            println!("[style] {} in force", path.display());
            true
        }
        Err(e) => {
            eprintln!("warning: {} was not used ({e}); keeping the sheet the interface had", path.display());
            false
        }
    }
}

/// Re-reads the sheet if the file changed. Cheap enough to call every
/// frame: it looks at the file's time at most twice a second.
///
/// **Desktop only.** A phone's assets are inside the package and do not
/// change while the game runs, and a `stat` a frame in somebody's pocket
/// is a cost with nothing to buy.
pub fn poll() -> bool {
    if cfg!(target_os = "android") {
        return false;
    }
    let due = WATCHED
        .read()
        .ok()
        .and_then(|w| w.as_ref().map(|w| w.checked.elapsed() >= std::time::Duration::from_millis(500)))
        .unwrap_or(false);
    if !due {
        return false;
    }
    let Ok(mut guard) = WATCHED.write() else { return false };
    let Some(watched) = guard.as_mut() else { return false };
    watched.checked = std::time::Instant::now();
    let modified = std::fs::metadata(&watched.path).and_then(|m| m.modified()).ok();
    if modified == watched.modified || modified.is_none() {
        return false;
    }
    watched.modified = modified;
    let path = watched.path.clone();
    drop(guard);
    load(&path)
}

// ------------------------------------------------------------------ elements

thread_local! {
    /// The screen being built, which an element id is prefixed with.
    static SCOPE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// Names the screen being built: ids placed under it are `"<screen>.<id>"`.
pub fn set_scope(screen: &str) {
    SCOPE.with(|cell| {
        let mut scope = cell.borrow_mut();
        scope.clear();
        scope.push_str(screen);
    });
}

/// The full id of `local` on the screen being built.
pub fn element_id(local: &str) -> String {
    SCOPE.with(|cell| {
        let scope = cell.borrow();
        if scope.is_empty() {
            local.to_string()
        } else {
            format!("{scope}.{local}")
        }
    })
}

/// An id out of anything with a `Debug` form: `OpenWorlds` becomes
/// `open_worlds`, `SetLanguage(Russian)` becomes `set_language_russian`.
///
/// **Derived, not written at every call site**, because the menu has a
/// hundred and more buttons and an id typed by hand at each is an id that
/// will one day be copied and pasted onto the wrong one. The action a
/// button performs is already its identity; this spells it.
pub fn slug(debug: &str) -> String {
    let mut out = String::with_capacity(debug.len() + 8);
    let mut last_was_sep = true;
    let mut prev_lower = false;
    let mut chars = debug.chars().peekable();
    while let Some(c) = chars.next() {
        // A minus before a number is part of the identity: the settings
        // screen's `<` and `>` are `Tweak(Language, -1)` and
        // `Tweak(Language, 1)`, and read as punctuation the two became one
        // id -- the interface editor moved both buttons when either was
        // dragged. `m1` keeps them apart.
        if c == '-' && chars.peek().is_some_and(char::is_ascii_digit) {
            if !last_was_sep {
                out.push('_');
            }
            out.push('m');
            last_was_sep = false;
            prev_lower = true;
            continue;
        }
        if c.is_ascii_alphanumeric() {
            if c.is_ascii_uppercase() && prev_lower && !last_was_sep {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
            last_was_sep = false;
            prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
        } else if !last_was_sep {
            out.push('_');
            last_was_sep = true;
            prev_lower = false;
        }
        if out.len() >= 48 {
            break;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

/// Where an element is drawn *and* hit-tested: `rect` moved and grown by
/// its override, or `None` when the sheet hides it.
///
/// **The one function both halves call** -- rule 7 of `widgets`. A screen
/// that drew the overridden rectangle and tested the original would look
/// right and answer in the wrong place, which is the failure the rule
/// exists for; a screen that asks this once and uses the answer for both
/// cannot.
pub fn place(local: &str, rect: Rect) -> Option<Rect> {
    let id = element_id(local);
    let at = placed(&id, rect);
    PLACES.with(|cell| {
        if let Some(list) = cell.borrow_mut().as_mut() {
            list.push(Placed { id, base: rect, at });
        }
    });
    at
}

/// [`place`], for an element of a named screen rather than of the screen
/// being built: what a screen's hit test calls, which runs between builds
/// with whatever scope the last build left behind.
///
/// **The same answer as `place` gives the drawing**, because it is the
/// same lookup (`placed`) under the same full id -- the pack's RECIPES is
/// `inventory.recipes` whether the frame is drawing it or a finger is
/// pressing it. Recorded too while a recording is on, like `place`, so a
/// screen may call this one function from both halves.
pub fn place_in(screen: &str, local: &str, rect: Rect) -> Option<Rect> {
    let id = format!("{screen}.{local}");
    let at = placed(&id, rect);
    PLACES.with(|cell| {
        if let Some(list) = cell.borrow_mut().as_mut() {
            list.push(Placed { id, base: rect, at });
        }
    });
    at
}

fn placed(id: &str, rect: Rect) -> Option<Rect> {
    match style().element.get(id) {
        Some(o) if o.hidden => None,
        Some(o) => {
            let [dx, dy] = o.offset.unwrap_or([0.0, 0.0]);
            let [dw, dh] = o.size.unwrap_or([0.0, 0.0]);
            Some(Rect::new(
                rect.x0 + dx - dw / 2.0,
                rect.y0 + dy - dh / 2.0,
                rect.x1 + dx + dw / 2.0,
                rect.y1 + dy + dh / 2.0,
            ))
        }
        None => Some(rect),
    }
}

/// One element as a screen placed it: its id, the rectangle the screen
/// asked for, and where the sheet put it (`None`: hidden).
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub id: String,
    pub base: Rect,
    pub at: Option<Rect>,
}

thread_local! {
    static PLACES: std::cell::RefCell<Option<Vec<Placed>>> = const { std::cell::RefCell::new(None) };
}

/// Runs `body` and answers every element it placed, in order.
///
/// **What the interface editor selects with.** It is the list [`place`]
/// itself answered -- not a second walk over the screen's layout -- so the
/// rectangle the editor outlines and drags is by construction the one
/// the screen drew and hit-tests. Rejected: asking each screen for a list
/// of its elements, which would be a second description of the layout
/// beside the one that draws it, and the first screen whose two
/// descriptions disagreed would have the editor moving a button that is
/// not there. A thread-local for the reason `while_recording_text` gives.
#[cfg(any(test, feature = "test-support"))]
pub fn while_recording_places<T>(body: impl FnOnce() -> T) -> (T, Vec<Placed>) {
    /// The outer recording, put back even if `body` panics.
    struct Restore(Option<Option<Vec<Placed>>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            if let Some(outer) = self.0.take() {
                PLACES.with(|cell| *cell.borrow_mut() = outer);
            }
        }
    }
    let mut restore = Restore(Some(PLACES.with(|cell| cell.borrow_mut().replace(Vec::new()))));
    let answer = body();
    let outer = restore.0.take().unwrap_or(None);
    let list = PLACES.with(|cell| std::mem::replace(&mut *cell.borrow_mut(), outer)).unwrap_or_default();
    (answer, list)
}

/// An element's text: its role's size and the colour it asked for, both
/// overridden by the sheet if it says so.
pub fn text_of(local: &str, scale: f32, colour: [f32; 4]) -> (f32, [f32; 4]) {
    let id = element_id(local);
    match style().element.get(&id) {
        Some(o) => (scale * o.scale.unwrap_or(1.0), o.colour.map_or(colour, |c| c.0)),
        None => (scale, colour),
    }
}
