//! The interface's style sheet: `assets/ui/style.toml`.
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
//! The copy compiled into the binary is the default and is always there.
//! A file at `assets/ui/style.toml` beside the executable wins over it,
//! the way a block texture or the font does. On a desktop the file is
//! re-read when it changes ([`poll`]), so a running game picks up an edit
//! -- from a text editor or from `primitive_ui_editor` -- within a second.
//! A file that does not parse is reported and ignored: the interface
//! keeps the sheet it had rather than falling apart mid-game.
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

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;

use serde::Deserialize;

use crate::ui::widgets::{Rect, Theme};

/// The sheet the binary carries.
pub const DEFAULT_SHEET: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/ui/style.toml"));

/// Where the sheet lives under the assets directory. ASCII, because an
/// APK asset is opened by a C string (see `CLAUDE.md`).
pub const SHEET_PATH: &str = "ui/style.toml";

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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Material {
    Stone,
    Dark,
    /// Parchment: the one light material, written on in dark ink.
    Paper,
    /// Tanned hide: the pack.
    Leather,
    /// Iron and bronze plate: the settings.
    Metal,
}

impl Material {
    pub fn theme(self) -> Theme {
        match self {
            Material::Stone => Theme::STONE,
            Material::Dark => Theme::DARK,
            Material::Paper => Theme::PAPER,
            Material::Leather => Theme::LEATHER,
            Material::Metal => Theme::METAL,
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

/// Linear RGBA to `"#rrggbb"` (or with alpha when it is not opaque).
/// What `primitive_ui_editor` writes a picked colour back out as.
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

fn builtin() -> &'static Style {
    static BUILTIN: std::sync::OnceLock<&'static Style> = std::sync::OnceLock::new();
    BUILTIN.get_or_init(|| Box::leak(Box::new(Style::parse(DEFAULT_SHEET).expect("the built-in style sheet parses"))))
}

/// The sheet every screen is drawn with.
#[cfg(not(test))]
pub fn style() -> &'static Style {
    CURRENT.read().ok().and_then(|s| *s).unwrap_or_else(builtin)
}

/// In a test binary, the built-in sheet unless *this thread* asked for
/// another -- the argument `widgets::skin` makes: a global changed by one
/// test would restyle every test running beside it.
#[cfg(test)]
pub fn style() -> &'static Style {
    TEST_STYLE.with(|cell| cell.get()).unwrap_or_else(builtin)
}

#[cfg(test)]
thread_local! {
    static TEST_STYLE: std::cell::Cell<Option<&'static Style>> = const { std::cell::Cell::new(None) };
}

/// Runs `body` with `sheet` in force on this thread.
#[cfg(test)]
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

/// Reads `assets/ui/style.toml` under `assets_dir` if there is one, and
/// remembers it for [`poll`].
pub fn use_assets_dir(assets_dir: &Path) {
    let path = assets_dir.join(SHEET_PATH);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_sheet_parses_and_names_every_role() {
        let sheet = Style::parse(DEFAULT_SHEET).expect("parses");
        assert!(sheet.size(Text::Title) > sheet.size(Text::Body), "a title is bigger than body text");
        assert!(sheet.size(Text::Body) > sheet.size(Text::Note), "body text is bigger than a note");
    }

    #[test]
    fn a_sheet_missing_a_role_is_refused_rather_than_filled_in() {
        let without = DEFAULT_SHEET.replace("heading =", "# heading =");
        assert!(Style::parse(&without).is_err());
    }

    #[test]
    fn a_colour_survives_the_trip_through_hex() {
        for byte in [0u8, 1, 40, 128, 200, 255] {
            let text = format!("#{byte:02x}{byte:02x}{byte:02x}");
            assert_eq!(to_hex(parse_hex(&text).unwrap()), text);
        }
        assert_eq!(parse_hex("#ff000080").unwrap()[3], 128.0 / 255.0);
        assert!(parse_hex("red").is_none());
    }

    #[test]
    fn an_action_spells_a_stable_element_id() {
        assert_eq!(slug("OpenWorlds"), "open_worlds");
        assert_eq!(slug("SetLanguage(Russian)"), "set_language_russian");
        assert_eq!(slug("SelectWorld(3)"), "select_world_3");
        assert_eq!(slug("Tweak(Language, -1)"), "tweak_language_m1");
        assert_ne!(slug("Tweak(Language, -1)"), slug("Tweak(Language, 1)"), "a < and a > on one row are one id");
    }

    fn fixture_worlds() -> crate::logic::worlds::Worlds {
        crate::logic::worlds::Worlds::load(std::env::temp_dir().join("primitive-style-tests-no-such-folder"))
    }

    fn main_menu(sheet: Style, cursor: Option<(f32, f32)>) -> Option<crate::ui::menu::Action> {
        use crate::ui::menu::{Backdrop, Menu, MenuContext, Screen, ServerList};
        with_style(sheet, || {
            let settings = crate::settings::ClientSettings::default();
            let worlds = fixture_worlds();
            let ctx = MenuContext {
                version: "test",
                font: crate::engine::texture::FontAtlas::for_test(),
                settings: &settings,
                worlds: &worlds,
                background: Backdrop::Bare,
                layout: crate::ui::widgets::Layout::desktop(),
            };
            let mut menu = Menu::new(ServerList::default());
            menu.screen = Screen::Main;
            let _ = menu.build(&ctx);
            menu.set_cursor(cursor);
            menu.click()
        })
    }

    /// Where the main menu's first button is with no override, found by
    /// sweeping the cursor across the screen.
    ///
    /// **Across, not down the middle**: the column stands at the left now
    /// (`menu::MenuColumn`), and a sweep down x = 0 found no button at all.
    /// Swept rather than asked, so the test does not take the menu's word
    /// for where its button is.
    fn first_button_centre() -> (f32, f32) {
        let sheet = Style::parse(DEFAULT_SHEET).unwrap();
        let hits: Vec<(f32, f32)> = (0..36)
            .flat_map(|i| (0..90).map(move |j| (-1.75 + i as f32 * 0.1, 0.9 - j as f32 * 0.02)))
            .filter(|&at| main_menu(sheet.clone(), Some(at)) == Some(crate::ui::menu::Action::OpenWorlds))
            .collect();
        assert!(!hits.is_empty(), "the main menu has a button that opens the worlds");
        let (xs, ys): (Vec<f32>, Vec<f32>) = hits.into_iter().unzip();
        let middle = |v: &[f32]| (v.iter().copied().fold(f32::MAX, f32::min) + v.iter().copied().fold(f32::MIN, f32::max)) / 2.0;
        (middle(&xs), middle(&ys))
    }

    #[test]
    fn a_button_the_sheet_moves_is_pressed_where_it_is_drawn_and_not_where_it_was() {
        let (x, y) = first_button_centre();
        let mut moved = Style::parse(DEFAULT_SHEET).unwrap();
        moved.element.insert(
            "main.open_worlds".into(),
            Override { offset: Some([0.9, 0.0]), ..Override::default() },
        );
        assert_eq!(
            main_menu(moved.clone(), Some((x + 0.9, y))),
            Some(crate::ui::menu::Action::OpenWorlds),
            "the moved button does not answer where it was moved to"
        );
        assert_eq!(main_menu(moved, Some((x, y))), None, "the moved button still answers where it used to be");

        let mut hidden = Style::parse(DEFAULT_SHEET).unwrap();
        hidden.element.insert("main.open_worlds".into(), Override { hidden: true, ..Override::default() });
        assert_eq!(main_menu(hidden, Some((x, y))), None, "a hidden button can still be pressed");
    }

    #[test]
    fn every_surface_writes_in_the_sheets_inks() {
        for surface in [Surface::Menu, Surface::World, Surface::Reading, Surface::Bag, Surface::System] {
            let theme = theme(surface);
            let light = theme.is_light();
            assert_eq!(theme.ink, ink_on(Ink::Text, light), "{surface:?} writes body text in its own colour");
            assert_eq!(theme.ink_dim, ink_on(Ink::Faded, light), "{surface:?} has its own quiet ink");
            assert_eq!(theme.accent, ink_on(Ink::Accent, light), "{surface:?} has its own accent");
        }
    }

    /// **Body text at 4.5:1 on every surface of every material**, and the
    /// warnings with it -- the owner asked for paper, leather and metal,
    /// and a material that cannot carry its writing is a texture, not an
    /// interface.
    #[test]
    fn every_material_carries_its_writing_at_body_contrast() {
        use crate::ui::widgets::contrast;
        for material in [Material::Stone, Material::Dark, Material::Paper, Material::Leather, Material::Metal] {
            let theme = material.theme();
            let light = theme.is_light();
            for (role, floor) in [(Ink::Text, 4.5), (Ink::Faded, 3.0), (Ink::Accent, 4.5), (Ink::Danger, 4.5), (Ink::Good, 4.5)] {
                let ink = ink_on(role, light);
                for (name, on) in [
                    ("panel", theme.panel),
                    ("well", theme.well),
                    ("row", theme.row),
                    ("tray", theme.tray),
                    ("field", theme.field),
                    ("button", theme.button),
                ] {
                    // A quiet line and a coloured one are never written on a
                    // pressed or a hovered button: `ink` is.
                    if role != Ink::Text && name.starts_with("button") {
                        continue;
                    }
                    let ratio = contrast(ink, on);
                    assert!(ratio >= floor, "{material:?}: {role:?} on {name} is {ratio:.2}:1, under {floor}:1");
                }
            }
        }
    }

    #[test]
    fn a_painter_on_paper_writes_body_text_dark_and_the_next_screen_starts_afresh() {
        use crate::ui::widgets::{Painter, Theme};
        let font = crate::engine::texture::FontAtlas::for_test();
        let paper = Painter::onto_themed(font, Vec::new(), Theme::PAPER);
        assert_eq!(crate::ui::widgets::ink::text(), ink_on(Ink::Text, true));
        drop(paper);
        let _hud = Painter::onto(font, Vec::new());
        assert_eq!(crate::ui::widgets::ink::text(), ink_on(Ink::Text, false), "the paper's ink leaked into the next screen");
    }

    /// The biggest text on a screen, which on a panel is its title.
    fn largest(written: &[crate::ui::widgets::Written]) -> f32 {
        written.iter().map(|w| w.scale).fold(0.0, f32::max)
    }

    #[test]
    fn a_panel_names_itself_in_the_one_title_size_on_the_pack_a_chest_and_a_station() {
        use crate::engine::texture::{FaceLayers, FontAtlas};
        use crate::ui::lang::Language;
        use crate::ui::widgets::while_recording_text;
        let font = FontAtlas::for_test();
        let layers = FaceLayers::empty_for_test();
        let pack = primitive_shared::inventory::Inventory::new();
        let title = size(Text::Title);

        let (_, written) = while_recording_text(|| {
            let mut screen = crate::ui::inventory_screen::InventoryScreen::new();
            screen.open = true;
            screen.sync(&pack);
            screen.build(font, &layers, &pack, 1.0, Language::English)
        });
        assert_eq!(largest(&written), title, "the pack");

        let (_, written) = while_recording_text(|| {
            let mut chest = crate::ui::chest_screen::ChestScreen::new();
            chest.show(
                (0, 0, 0),
                primitive_shared::inventory::Inventory::chest(),
                Some(primitive_shared::types::BLOCK_CHEST),
                primitive_shared::protocol::ContainerKind::Chest,
                None,
                None,
            );
            chest.build(font, &layers, &pack, Language::English)
        });
        assert_eq!(largest(&written), title, "a chest");

        let (_, written) = while_recording_text(|| {
            use primitive_shared::minigame::{tolerance, Game};
            let mut station = crate::ui::station_screen::StationScreen::new();
            station.asked_to_open();
            station.show(Game::Anvil, tolerance(None));
            let mut v = Vec::new();
            station.build_into(font, &layers, Language::English, &mut v);
            v
        });
        assert_eq!(largest(&written), title, "the anvil");
    }

    #[test]
    fn a_title_stands_the_same_height_over_its_rule_on_every_panel() {
        use crate::ui::widgets::{title_band, while_recording_text, Painter};
        let mut gaps = Vec::new();
        for panel in [Rect::new(-0.9, -0.5, 0.9, 0.6), Rect::new(-0.3, -0.2, 0.5, 0.8), Rect::new(0.1, -0.9, 1.4, 0.1)] {
            let (floor, written) = while_recording_text(|| {
                let mut p = Painter::new(crate::engine::texture::FontAtlas::for_test());
                p.panel_header(panel, "TITLE", title_band(), 0.0)
            });
            gaps.push(written[0].rect.y1 - floor);
        }
        for gap in &gaps {
            assert!((gap - gaps[0]).abs() < 1e-5, "title heights over the rule: {gaps:?}");
        }
    }

    #[test]
    fn a_buttons_label_is_centred_within_a_pixel_at_every_window_size() {
        use crate::engine::font::CAP_HEIGHT;
        use crate::ui::widgets::{Layout, Painter, PIXEL};
        for (width, height) in [(1920.0_f32, 1080.0_f32), (1280.0, 720.0), (2400.0, 1080.0)] {
            let layout = Layout::for_screen(width / height, 1.0);
            let screen_px = height / 2.0;
            for label in ["PLAY", "ОДИНОЧНАЯ ИГРА", "Settings", "OK"] {
                let rect = Rect::centred(0.13, -0.27, layout.at(0.9), layout.at(0.105));
                let mut p = Painter::new(crate::engine::texture::FontAtlas::for_test()).with_content(layout.content());
                p.button(rect, label, false, true);
                let ink = p.theme().ink;
                let scale = crate::ui::widgets::button_label_scale(rect, label, layout.content());
                let glyphs: Vec<_> = p.into_vertices().into_iter().filter(|v| v.tint == ink).collect();
                assert!(!glyphs.is_empty(), "{label} was not written");
                let x0 = glyphs.iter().map(|v| v.position[0]).fold(f32::MAX, f32::min);
                let x1 = glyphs.iter().map(|v| v.position[0]).fold(f32::MIN, f32::max) - PIXEL * scale;
                // A glyph's quad reaches the two rows of capital marks over
                // the cap line (`font::ABOVE`); the cap line is under them.
                let top = glyphs.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max)
                    - PIXEL * scale * crate::engine::font::ABOVE as f32;
                let cap_centre = top - PIXEL * scale * CAP_HEIGHT as f32 / 2.0;
                let off_x = ((x0 + x1) / 2.0 - rect.centre_x()).abs() * screen_px;
                let off_y = (cap_centre - rect.centre_y()).abs() * screen_px;
                assert!(off_x < 1.0 && off_y < 1.0, "{label} at {width}x{height} is {off_x:.2} px, {off_y:.2} px off centre");
            }
        }
    }

    #[test]
    fn a_hidden_element_is_neither_drawn_nor_placed_and_a_moved_one_moves_whole() {
        let mut sheet = Style::parse(DEFAULT_SHEET).unwrap();
        sheet.element.insert("s.gone".into(), Override { hidden: true, ..Override::default() });
        sheet.element.insert(
            "s.moved".into(),
            Override { offset: Some([0.1, -0.2]), size: Some([0.2, 0.0]), ..Override::default() },
        );
        with_style(sheet, || {
            set_scope("s");
            let rect = Rect::new(0.0, 0.0, 1.0, 0.5);
            assert_eq!(place("gone", rect), None);
            assert_eq!(place("moved", rect), Some(Rect::new(0.0, -0.2, 1.2, 0.3)));
            assert_eq!(place("other", rect), Some(rect));
            set_scope("");
        });
    }
}
