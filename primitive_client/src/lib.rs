//! Client entry point: window, event loop, and the per-frame pipeline of
//! input -> physics -> network -> mesh -> render.
//!
//! ## Shape of a session
//!
//! The window opens on the main menu, not on a world. From there:
//!
//! * **Singleplayer** starts the real server in this process, on
//!   loopback, and connects to it. There is no offline code path -- see
//!   `primitive_server`'s crate docs for why that is worth the loopback
//!   socket.
//! * **Multiplayer** opens the server list, which is editable in the
//!   game and persisted to `servers.toml`.
//!
//! Either way the result is a `network::Connection`, and everything past
//! that point is identical.
//!
//! ## Notes on the frame
//!
//! * **The server configures the client.** Spawn point, render distance
//!   cap, day length and time of day all come from `Welcome`; the client
//!   no longer guesses a spawn and free-falls.
//! * **Sky/fog are recomputed every frame** from a server-synced clock,
//!   and the fog colour doubles as the clear colour, which is what makes
//!   the edge of the loaded world dissolve into the horizon instead of
//!   ending in a visible wall.
//! * **Meshing is budgeted in milliseconds**, not in a fixed chunk count:
//!   an empty sky chunk and a cave system differ by an order of magnitude
//!   in cost, so "3 per frame" was either wasteful or a stutter depending
//!   on which you got.
//! * **Edits and arrivals re-mesh neighbours.** Now that the mesher reads
//!   across chunk borders for light and face culling, a change at the
//!   edge of one chunk affects the chunk next to it too.

// The five layers the client is built out of. Each is a directory with
// its own `mod.rs` explaining what belongs in it and what does not:
//
//   engine  -- the GPU, and everything that exists to feed it
//   audio   -- the speaker, and everything that exists to feed it
//   net     -- the socket, and the state that arrives over it
//   ui      -- what the player reads, clicks and presses
//   logic   -- the world as the client understands it
//   frame   -- the order those five happen in, once a frame
//
// `frame` is the newest and the reason is worth a line: the body of a
// frame used to be written inline in `run`, which is why the scenario
// harness had to keep a second copy of half of it. The phases live in
// `frame/` now, and both the game and a scenario call the same ones.
//
// Everything below is what is left over: the entry point itself, the
// settings file, the crash handler, and the assets baked into the
// binary. They belong to no layer because every layer uses them.
//
// **Public, all of them, since the Rust mods** (`rustmod`, `docs/modding/rust-mods.md`).
// A Rust mod is compiled against this crate and given the client's own
// structures, and a structure in a private module is one it can be handed
// and cannot name. Public is not a promise of stability here -- the stamp
// already refuses a mod built against any other source -- it is the
// difference between a mod that can wrap the player's step and one that
// can only watch it.
// ...and the sound, until a mod has a reason to reach it: its players
// and clips were written for one caller and say so in their names
// (`next`, `len`), which clippy reads as a promise to the world.
mod audio;
// The developer console and its language. See `console`'s own note.
pub mod console;
pub mod engine;
// ...but the frame's order, which is `run`'s and speaks in `run`'s own
// private bookkeeping: a mod has the frame through `rustmod::Frame`.
mod frame;
pub mod platform;
pub mod logic;
pub mod net;
pub mod ui;

// What the game calls itself; `--features unbranded` is a build that
// calls itself something else. See the module.
pub mod brand;
/// The crash log, which is the engine's (`bad_engine_platform::crash`),
/// told whose game it is.
///
/// Here as a module of three short functions rather than the engine's
/// re-exported, because every call in this file was written as
/// `crash::report_fatal(context, error)` and the engine's form also
/// takes the name and version: a crash report has to say which build of
/// *the game* a player had, which the engine cannot know (its own
/// version is its own), and the name has to follow `--features
/// unbranded`. One place says it instead of every call.
mod crash {
    use bad_engine_platform::crash::{self as engine, Identity};

    const GAME: Identity = Identity {
        name: crate::brand::NAME,
        version: env!("CARGO_PKG_VERSION"),
    };

    pub fn install_panic_handler() {
        engine::install_panic_handler(GAME);
    }

    pub fn report_fatal(context: &str, error: &dyn std::fmt::Display) {
        engine::report_fatal(GAME, context, error);
    }

    /// What `brand`'s unbranded test reads the first line of.
    #[cfg(all(test, feature = "unbranded"))]
    pub fn banner(message: &str) -> String {
        engine::banner(GAME.name, message)
    }
}
mod embedded;
pub mod settings;
// The short way in for presentation, and the owner's one hook into it.
// See `game` for why it can show and sound but never change the world.
mod game;
mod my_client;
// The real game played by a script -- see the module note.
#[cfg(test)]
mod scenario;
// Native Rust mods, the client's half: the chains, the frame, the passes.
// Public, because a mod is compiled against it. See `docs/modding/rust-mods.md`.
pub mod rustmod;

// **This crate under the name a mod calls it by.** A mod writes
// `primitive::logic::physics::Player`; a scenario compiles that same mod's
// source into this crate (`scenario::mods_tests`) and needs the same path
// to mean the same thing here, where the crate is otherwise `crate`.
extern crate self as primitive;

// Every layer meets here, and only here -- so the modules are pulled in
// by name and the file below reads the way it did before the split. The
// block itself is the map: anything used unqualified in this file is on
// one of these five lines.
use audio::{Audio, Soundscape};
use engine::{fog, mesher, texture};
use logic::{entities, hand, menu_scene, mining, physics, shake, stamina, worlds};
use net::network;
use ui::{
    chat, chest_screen, death, hotbar, hud, ime, input, inventory_screen, keybinds, menu,
    station_screen, widgets,
};
use ui::ime::Fields as _;

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use glam::Vec3;
// The game's own input vocabulary. `KeyCode` is an alias rather than a
// rename because every use below means what it always meant -- a
// physical key position -- and only the type behind the name changed.
use platform::Key as KeyCode;

use engine::camera::Camera;
use logic::chunk_manager::{ChunkManager, NEIGHBOUR_OFFSETS};
use ui::debug::DebugStats;
use ui::menu::{Action, Menu, Screen};
use primitive_shared::geometry::block_overlaps_player;
use primitive_shared::lighting::LightMap;
use primitive_shared::protocol::{ClientMessage, PlayerId, ServerMessage};
use primitive_shared::types::{BlockId, ChunkPos, BLOCK_AIR};
use logic::inventory::Inventory;
use logic::physics::Player;

/// What the client assumes about health before the server has said
/// anything. Overwritten by the first `Health` message, which arrives
/// with the handshake -- these only cover the gap.
mod survival_defaults {
    pub const MAX: f32 = 20.0;
}
use net::remote_players::RemotePlayers;
use engine::renderer::{FrameParams, GraphicsState, Scene};
use settings::ClientSettings;
use engine::sky::Sky;

/// How often the things that genuinely *move* every frame are rebuilt.
///
/// The dropped items and the other players are regenerated from nothing
/// each frame: quads emitted, buffers uploaded. That was written when a
/// frame was sixteen milliseconds. At the frame rates this now runs at
/// it means rebuilding the same bobbing item a thousand times a second,
/// and measurement put it at a fifth of the frame -- the largest single
/// piece of CPU work left in one.
///
/// A hundred and twenty times a second is past what anyone can see (an
/// item's bob and spin included) and past most monitors. Below that rate
/// nothing changes at all: a frame slower than 8 ms rebuilds every time,
/// which is exactly the case where the old behaviour was right.
///
/// The interface used to be on this clock too. It is now rebuilt on
/// *change* -- see [`UiKey`] -- and the clock only survives there as the
/// pace for the few elements that animate on time alone (a fading chat
/// line, the death screen settling in).
const DYNAMIC_REBUILD_HZ: f32 = 120.0;

/// Everything the interface is drawn from, reduced to something cheap
/// to compare.
///
/// The interface used to be rebuilt on a timer -- laid out on the CPU
/// and uploaded to the GPU 120 times a second whether anything on it had
/// changed or not, and almost every frame nothing had. A full-screen
/// menu is tens of thousands of vertices (text here is one quad per lit
/// font pixel), so the timer was spending hundreds of kilobytes of
/// layout and upload per frame on producing the identical picture.
///
/// Now each frame reduces the build's *inputs* to this key and rebuilds
/// only when it differs from last frame's. Stateful widgets contribute
/// their own fingerprint (see the `ui_key` methods on chat, the menus
/// and the screens) rather than being enumerated here field by field --
/// they own their state, and a field added to one of them should not
/// need this struct to hear about it.
///
/// What is deliberately *not* in the key is anything that moves every
/// frame on time alone -- fade alphas, the death screen's opening --
/// because keying on those would rebuild every frame and be the old
/// behaviour with extra steps. Widgets report those phases as
/// "animating" instead, and the frame loop falls back to the
/// [`DYNAMIC_REBUILD_HZ`] clock for exactly as long as one is running.
/// The bias is deliberate: when a state is hard to capture, the widget
/// says "animating" and pays some rebuilds, because a stale interface
/// is a bug and a rebuilt one is only a cost.
/// What `PRIMITIVE_MAP` does with the map once it is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MapHook {
    Open,
    Drag,
    Zoom,
    /// `book`: the recipe book instead, opened and left still -- the
    /// page a phone's rows and writing are measured on, which no hook
    /// reached and no finger can be made to on a phone that refuses
    /// synthetic input.
    Book,
}

#[derive(PartialEq, Default)]
struct UiKey {
    /// Numbers or words on the body's readings (`ui::words`): the HUD's
    /// health well and the pack's pages are drawn differently for each.
    detailed_numbers: bool,
    /// Which of the two frame paths built it: the menus outside a
    /// session, or the world's overlay. Comparing across the boundary
    /// must always fail, whatever the other fields happen to hold.
    in_game: bool,
    /// `f32::to_bits` of the window's aspect, which anchors chat, the
    /// debug panel and the menu wallpaper to the window's edges.
    aspect: u32,
    /// Behind the loading screen there is no interface at all.
    loading: bool,
    hotbar_slot: usize,
    /// Fingerprint of the whole pack: the hotbar icons, the stack
    /// counts and the inventory screen all draw from it.
    inventory: u64,
    health: u32,
    max_health: u32,
    /// The ghost strip on the health bar. It drains a little every
    /// frame after a hit, so for those moments its bits change -- and
    /// that is correct, because the bar genuinely looks different.
    recent_health: u32,
    stamina: u32,
    exhausted: bool,
    breath: u32,
    /// How full the player is. Its own bar, so its own bits.
    nourishment: u32,
    /// What is burning within working range, which decides which
    /// recipes the crafting column offers -- so the screen genuinely
    /// looks different on either side of it. A campfire and a kiln open
    /// different halves of the table, so it is the pair rather than a
    /// yes or no.
    heat: primitive_shared::crafting::Heat,
    /// The server's last refusal: a fingerprint of the text, and
    /// whether it is still fully opaque. The fade itself stays out --
    /// while it runs, the notice reports as animating instead.
    notice: Option<(u64, bool)>,
    chat: u64,
    /// The developer console: shut, or a fingerprint of its page, its line
    /// and its caret's blink (`Console::ui_key`).
    console: u64,
    inventory_screen: u64,
    /// Fingerprint of every wound: the figure in the pack is coloured by
    /// them and the marks beside the health bar come and go with them, so
    /// a bandage that goes on or a cut that fades is a changed screen.
    wounds: u64,
    chest_screen: u64,
    /// The anvil's and the wheel's screen: open or not, what is under the
    /// pointer, the blows struck and the last verdict. **It was missing**, so
    /// the screen was drawn only when something else on this key happened to
    /// change -- it opened a frame or a minute late, its buttons did not light
    /// under the pointer, the verdict never appeared and the marker stood
    /// still for the whole run ("меню мини игр сломано полностью"). The
    /// marker itself moves with no event behind it and is rebuilt every frame
    /// a run is up (`StationScreen::is_running`); see `ui_rebuilt`.
    station_screen: u64,
    death: u64,
    /// The dark a sleeper's screen goes. Changes every frame it is falling
    /// or lifting, and not at all otherwise -- see `Sleep::ui_key`.
    sleep: Option<(u8, bool, bool)>,
    /// The journal, open or shut. See `Journal::ui_key` for what moves it.
    journal: u64,
    /// Only presence. The panel's numbers change every frame it is on
    /// screen, so while it is up the interface reports as animating
    /// rather than hashing a page of figures to learn what it already
    /// knows.
    debug_panel: bool,
    /// The heads-up display hidden with its key (`Action::ToggleHud`).
    hud_hidden: bool,
    /// The thumb controls on a phone, as drawn: which are out, which are
    /// held, where the walking thumb is (`Touch::ui_key`). **It was
    /// missing**, so the wheel opened under the finger and stayed drawn
    /// shut until something else on this key moved -- a jump, as it
    /// happened. Zero on a desktop, where none of it is drawn.
    touch: u64,
    /// `Some` whenever a menu is on screen -- the pause screen in a
    /// session, every screen outside one.
    menu: Option<u64>,
    /// The interface language. The in-game screens draw their words in
    /// it, and it can change under them: settings are reachable from
    /// the pause menu while the inventory or the chest sits behind it.
    language: ui::lang::Language,
    /// Which version of the style sheet drew it: a sheet saved while the
    /// game runs restyles what is on screen. See `ui::style::poll`.
    style: u64,
    /// The sky's reading of north, once it is on screen, and whether it has
    /// finished coming in. See `hud::Attention::sky_hint`.
    sky_hint: Option<(logic::bearing::Reading, bool)>,
    /// The gauge at the crosshair: a rod, a bow or a throw wound back, or a
    /// fish on the line, at this frame's fill. **It was missing**, so a throw
    /// held on the drop key -- which holds the breath and so moves nothing
    /// else here -- was never drawn at full breath, and appeared at a stale
    /// fill whenever something else happened to move the key ("полоска силы
    /// при замахе лагает и не всегда появляется"). Its exact fill and not a
    /// step of it, so the bar is laid out again on every frame it moves and
    /// on none once it is full. See `hud::LineGauge`.
    line_gauge: hud::LineGauge,
    /// The line under the crosshair on a thing a hand can take, by its
    /// words: it comes and goes with the look, and a look moves nothing
    /// else on this key. See `hud::pick_up_hint`.
    pick_up_hint: Option<u64>,
}

impl UiKey {
    /// The key for the out-of-session path, where the menu is the whole
    /// of the interface.
    fn menu_only(menu: u64, aspect: f32) -> Self {
        Self {
            in_game: false,
            aspect: aspect.to_bits(),
            menu: Some(menu),
            ..Self::default()
        }
    }
}

/// Fingerprint of what the player is carrying, for [`UiKey`].
///
/// The type lives in `primitive_shared` and does not hash itself, so
/// the reduction happens here: forty small slots, a few dozen
/// nanoseconds, cheap enough to take every frame.
fn inventory_fingerprint(inventory: &Inventory) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for slot in inventory.slots() {
        slot.map(|stack| (stack.block, stack.count)).hash(&mut h);
    }
    h.finish()
}

/// ...and of every wound, on the same terms: the type is shared and does
/// not hash itself. The severities by their bits, because the server only
/// sends a new set when one has moved far enough to see
/// (`Injuries::worth_reporting`), so every change that arrives is one worth
/// redrawing for.
fn wounds_fingerprint(injuries: &primitive_shared::injury::Injuries) -> u64 {
    use primitive_shared::injury::{Kind, Part};
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for part in Part::ALL {
        for kind in Kind::ALL {
            let wound = injuries.wound(part, kind);
            (wound.severity.to_bits(), wound.dressed).hash(&mut h);
        }
    }
    h.finish()
}

/// Fingerprint of a piece of text, for [`UiKey`].
fn text_fingerprint(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

/// How far the player can reach to break, place or use, from the eye to
/// the face the ray meets.
///
/// **Not a number of its own**: it is `combat::BLOCK_REACH`, which the
/// server's limits are built from (`AntiCheatSettings::max_reach`,
/// `combat::block_within_reach`), so the last block the crosshair offers
/// is one the server takes. It was a separate 4.0 here against a 5.5
/// there, and the two were kept in step by a comment.
const INTERACT_RANGE: f32 = primitive_shared::combat::BLOCK_REACH;

/// How much of a frame the map may spend drawing tiles. A tile is a few
/// milliseconds on one core and they are drawn several at once on the
/// spare ones, so a map opened onto an evening's walk fills in over a
/// dozen frames rather than stopping one of them dead -- and the first
/// batch is always drawn, so a slow machine still gets somewhere. See
/// `ui::map_sketch`.
const MAP_TILE_BUDGET: Duration = Duration::from_millis(4);
/// Chunk requests are batched into one message per scan; this caps a
/// single batch so a huge render distance can't produce an oversized
/// frame the server would reject.
const MAX_REQUEST_BATCH: usize = 512;
/// How fast a full gale carries a raindrop sideways, in blocks a second.
///
/// **Read off the fall, not chosen for looks.** A drop falls at
/// `particles::RAIN_SPEED`, twenty-two blocks a second, and the slant a
/// player sees is the ratio of the two: at this figure a full gale lays the
/// rain about thirty degrees off vertical, which is a storm you lean into,
/// and a light air leaves it all but upright. A larger number is rain going
/// sideways as fast as it falls, which reads as spray rather than as
/// weather; a smaller one is a storm that cannot be told from a drizzle with
/// the sound off.
const RAIN_WIND_SPEED: f32 = 12.0;
/// Shown on the main menu and in the window title.
const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));

/// The window's title while it opens: the game's name (`brand`).
fn window_title() -> String {
    brand::full_name()
}

/// The window's title on the menus: the name and the version.
fn window_title_with_version() -> String {
    format!("{} {VERSION}", brand::full_name())
}

/// The counts `PRIMITIVE_MSAA_SWEEP` walks. Every step the settings row
/// offers, in the row's own order, so a sweep exercises exactly the
/// changes a player can ask for -- including the two that turn the
/// multisampled colour target on and off, which are the two most likely
/// to be wrong.
const MSAA_SWEEP_STOPS: [u32; 4] = [1, 2, 4, 8];

/// The counts a sweep walks: `PRIMITIVE_MSAA_SWEEP_STOPS=2,4` if it is
/// set and every entry is a count, `MSAA_SWEEP_STOPS` otherwise.
///
/// **Because the order is the bug.** On an Adreno 710 the sweep's own
/// order showed a frame torn into striped tiles at 4x -- and 4x from
/// startup, and 2x after 1x, were both clean. Which step breaks it could
/// only be answered by walking chosen steps, and a step a player takes
/// in the settings row has to be a step the environment can take too.
fn msaa_sweep_stops(raw: Option<&str>) -> Vec<u32> {
    let parsed: Option<Vec<u32>> = raw.map(|raw| {
        raw.split(',')
            .map(|stop| stop.trim().parse::<u32>().ok().filter(|count| [1, 2, 4, 8].contains(count)))
            .collect::<Option<Vec<u32>>>()
            .unwrap_or_default()
    });
    match parsed {
        Some(stops) if !stops.is_empty() => stops,
        _ => MSAA_SWEEP_STOPS.to_vec(),
    }
}

/// A connection plus, for singleplayer, the server it is connected to.
struct Session {
    connection: network::Connection,
    /// The in-process server, if this is a singleplayer world. Owned by
    /// the client so that leaving the world stops it and saves it.
    local_server: Option<primitive_server::Server>,
}

/// Why a connection attempt came back without a world, in the shapes the
/// menu answers differently: a changed key is a question, a missing server
/// password is a box to type in, and everything else is a sentence.
#[derive(Debug)]
enum ConnectFailure {
    Said(String),
    Refused(primitive_shared::protocol::DisconnectReason),
    KeyChanged { remembered: [u8; 32], offered: [u8; 32] },
}

impl From<network::ConnectError> for ConnectFailure {
    fn from(error: network::ConnectError) -> Self {
        match error {
            network::ConnectError::KeyChanged { remembered, offered } => {
                ConnectFailure::KeyChanged { remembered, offered }
            }
            network::ConnectError::Refused(reason) => ConnectFailure::Refused(reason),
            network::ConnectError::Failed(why) => ConnectFailure::Said(why),
        }
    }
}

/// What a server's refusal says, in the player's language where the
/// interface has words for it.
fn refusal_text(reason: &primitive_shared::protocol::DisconnectReason, language: ui::lang::Language) -> String {
    use primitive_shared::protocol::DisconnectReason;
    match reason {
        DisconnectReason::NotVerified => language.text(ui::lang::Msg::NotVerified).to_string(),
        DisconnectReason::TooManyAttempts { wait_secs } => {
            format!("{} {wait_secs} s", language.text(ui::lang::Msg::TooManyAttempts))
        }
        DisconnectReason::ServerPassword { wrong: false } => {
            language.text(ui::lang::Msg::ServerAsksPassword).to_string()
        }
        DisconnectReason::ServerPassword { wrong: true } => {
            language.text(ui::lang::Msg::ServerPasswordWrong).to_string()
        }
        // The server's list names each mod and both versions; what is
        // translated is the sentence it hangs from.
        DisconnectReason::Mods(why) => format!("{} {why}", language.text(ui::lang::Msg::ModsDiffer)),
        other => format!("server refused the connection: {other}"),
    }
}

/// Deliberately not `#[tokio::main]`.
///
/// The platform's event loop takes over the main thread and has to be
/// block on tokio work at two points -- starting a local server, and
/// stopping one so the world is saved before the process exits. Both are
/// `Runtime::block_on`, which panics if it is called from inside a
/// runtime, which is exactly what `#[tokio::main]` would put us in.
/// The desktop entry point, called by `src/main.rs`.
///
/// Public because the binary is a shim now: the game is a library so
/// that Android can load it, and a library's `main` is just a function
/// with a name nobody calls. See the `[lib]` note in `Cargo.toml`.
pub fn desktop_main() -> std::process::ExitCode {
    crash::install_panic_handler();

    // `--export-models <dir>`: write the animals out as `.obj` and stop.
    //
    // A flag on the game rather than an example beside it, and not by
    // choice: `primitive_client` is a binary, so an example cannot reach
    // the model tables at all -- and re-typing them into a script is the
    // second copy `logic::obj_export` exists to avoid.
    let args: Vec<String> = std::env::args().collect();
    if let Some(index) = args.iter().position(|a| a == "--export-models") {
        let dir = args.get(index + 1).map(std::path::PathBuf::from);
        let Some(dir) = dir else {
            eprintln!("--export-models needs a folder to write into");
            return std::process::ExitCode::FAILURE;
        };
        let both = logic::obj_export::write_models(&dir)
            .and_then(|obj| Ok((obj, logic::bbmodel::write_models(&dir)?)));
        return match both {
            Ok((obj, bb)) => {
                for path in obj.iter().chain(&bb) {
                    println!("wrote {}", path.display());
                }
                println!("...and the pictures they use, in {}", dir.join("textures").display());
                std::process::ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("could not export the models: {e}");
                std::process::ExitCode::FAILURE
            }
        };
    }

    // `--export-sounds <dir>`: write every recording, as the game decodes
    // it, and a sample of the generated music out as `.wav` and stop.
    //
    // Here for the same reason as `--export-models`: the music is composed
    // in the binary and the recordings are compiled into it. It is how a
    // sound gets listened to at the level the game plays it, and it is the
    // first half of the resource-pack story -- what comes out is named
    // exactly what `audio::bank` looks for on the way back in.
    if let Some(index) = args.iter().position(|a| a == "--export-sounds") {
        let dir = args.get(index + 1).map(std::path::PathBuf::from);
        let Some(dir) = dir else {
            eprintln!("--export-sounds needs a folder to write into");
            return std::process::ExitCode::FAILURE;
        };
        // Forty seconds of each mood: long enough to hear a piece
        // start, run and stop, short enough that six of them is not a
        // hundred megabytes.
        return match audio::export(&dir, 40.0) {
            Ok(paths) => {
                println!("wrote {} file(s) to {}", paths.len(), dir.display());
                std::process::ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("could not export the sounds: {e}");
                std::process::ExitCode::FAILURE
            }
        };
    }

    // `--export-icon <file>`: write the launcher icon out as a PNG and
    // stop.
    //
    // For the Android packaging script, which needs a `res/mipmap`
    // entry and cannot use the game's own 16x16 texture: Android draws
    // a launcher icon at up to 192 pixels, and asking it to scale a
    // sixteen-pixel picture gives a blurred smear rather than the
    // crisp blocks the game is made of. The upscale is nearest-
    // neighbour, which is the whole point.
    //
    // A flag rather than a step in the script for the same reason
    // `--export-models` is one: the picture and the scaling rule are
    // both in the binary, and a second copy in a shell script is a
    // second copy to keep in step.
    if let Some(index) = args.iter().position(|a| a == "--export-icon") {
        let Some(path) = args.get(index + 1).map(std::path::PathBuf::from) else {
            eprintln!("--export-icon needs a file to write");
            return std::process::ExitCode::FAILURE;
        };
        // Optional second argument: how big. 192 is what Android asks
        // for at the highest density it draws a launcher icon at.
        let size = args
            .get(index + 2)
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(192);
        return match texture::export_icon(&path, size) {
            Ok(()) => {
                println!("wrote {}", path.display());
                std::process::ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("could not export the icon: {e}");
                std::process::ExitCode::FAILURE
            }
        };
    }

    match start(None) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            // Not `?` out of `main`: that prints a Debug-formatted error
            // to a console the player does not have open, and the window
            // simply never appears. Everything fatal is written to
            // `crash.log` instead, which is something a bug report can
            // contain.
            crash::report_fatal("could not start", &e);
            std::process::ExitCode::FAILURE
        }
    }
}

/// The Android entry point.
///
/// The system loads this library into a process it already started and
/// calls here; there is no `main`, no command line and no working
/// directory worth having. Everything this does before `start` is
/// making those three things true enough for the rest of the game --
/// see `platform::android`.
#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: platform::AndroidApp) {
    // First, before anything can have something to say. A Rust
    // program's stdout on Android goes nowhere at all, so until this
    // runs the game is mute -- including about why it did not start.
    //
    // Filed under `Primitive` in every build, the unbranded one too:
    // `adb logcat -s Primitive:*` is how every measurement and every
    // device report reads the game (CLAUDE.md), and a tag that followed
    // the brand would be a second command line to remember for the
    // same library.
    platform::android::log_to_logcat("Primitive");
    crash::install_panic_handler();

    // The activity, stashed before anything can need it: winit cannot
    // build an event loop on Android without it, and that happens
    // several layers inside `start`.
    platform::set_android_app(app.clone());

    // Assets out of the package and the working directory somewhere
    // writable. Fatal if it fails -- there is no game without textures,
    // and no way to say so on screen before there is a screen.
    //
    // The game's version is what the unpack stamp records, and only
    // `PRIMITIVE_*` may be set by `primitive.env` -- in the app's own
    // directory or, on a phone whose `run-as` cannot write there, in
    // `/data/local/tmp`. See `platform::android::read_env_file`.
    let package = platform::android::Package {
        version: env!("CARGO_PKG_VERSION"),
        env_prefix: "PRIMITIVE_",
        env_file: "primitive.env",
    };
    let assets_dir = match platform::android::bootstrap(&app, &package) {
        Ok(dir) => dir,
        Err(e) => {
            crash::report_fatal("could not unpack the game's files", &e);
            return;
        }
    };

    if let Err(e) = start(Some(assets_dir)) {
        crash::report_fatal("could not start", &e);
    }
}

/// Loads everything off disk and opens the window.
///
/// `assets_override` is how Android says where it put the files it
/// unpacked from the package. A desktop passes `None` and lets the
/// settings file and the usual search decide -- see
/// `texture::resolve_assets_dir`.
fn start(assets_override: Option<std::path::PathBuf>) -> anyhow::Result<()> {
    // **What the interface has to be told before anything is laid out**,
    // now that it is Bad Engine's and no longer reaches into the game for
    // it: the game's own style sheet, and whether a finger rather than a
    // mouse is what points at it. A layout made before the second is a
    // desktop's layout on a phone -- buttons under a finger's size, a text
    // box under the keyboard.
    ui::style::install();
    ui::widgets::publish_primary_hand(ui::widgets::Hand::from_touch(ui::lang::touch_primary()));
    let mut settings = ClientSettings::load_or_default();
    if let Some(dir) = assets_override {
        settings.assets_dir = dir.to_string_lossy().into_owned();
    }
    // See `apply_measurement_overrides`: the only way to change a
    // phone's resolution, vsync or sample count without a thumb on it.
    settings.apply_measurement_overrides(|key| std::env::var(key).ok());
    let settings = settings;
    // Before anything worth reading is printed. See `platform::console`.
    platform::console::show(settings.console);
    let servers = menu::ServerList::load_or_default(&settings.server_addr);
    let worlds = worlds::Worlds::load(&settings.singleplayer_world_dir);
    println!("{} singleplayer world(s)", worlds.list().len());
    let runtime = tokio::runtime::Runtime::new()
        .map_err(|e| anyhow::anyhow!("could not start the async runtime: {e}"))?;
    run(settings, servers, worlds, runtime)
}

/// Sync entry point for the platform's event loop. Runs on the main thread;
/// the network reader/writer tasks spawned inside `network::connect` keep
/// running concurrently on the tokio runtime's worker threads.
fn run(
    settings: ClientSettings,
    servers: menu::ServerList,
    worlds: worlds::Worlds,
    runtime: tokio::runtime::Runtime,
) -> anyhow::Result<()> {
    // No connection yet: the player is on the main menu. Everything
    // session-specific below starts empty and is replaced wholesale when
    // a server answers.
    // Both are edited from the menus, so neither can be a plain `let`
    // any more. `settings_dirty` tracks whether the file needs
    // rewriting, so leaving the settings screen without touching
    // anything doesn't rewrite it.
    let mut settings = settings;
    let mut worlds = worlds;
    let mut settings_dirty = false;

    let mut net: Option<network::NetworkHandle> = None;
    let mut local_server: Option<primitive_server::Server> = None;
    let mut menu = Menu::new(servers);
    let mut pending_connect: Option<tokio::sync::oneshot::Receiver<Result<Session, ConnectFailure>>> = None;
    // **A local world abandoned on its way up, still being put away.**
    // `abandon_pending!` stops it on a task of its own so the menu does
    // not wait; the next local world waits for that task instead
    // (`spawn_singleplayer`), because two servers in one process share
    // every mod library -- one copy of each, one set of its statics --
    // and the one stopping closed them out from under the one starting.
    // A crash dump of the owner's showed exactly that: two generator
    // pools alive at once and a worker faulting inside `flight.dll`.
    let mut stopping: Option<tokio::task::JoinHandle<()>> = None;
    // ---- the door ----
    // The interface's end of a server's lobby, while a connection to it is
    // being made: the windows a server opens before `Welcome` come in here,
    // and the answers go out. See `network::Lobby`.
    let mut lobby: Option<network::LobbyUi> = None;
    // What this device remembers about servers: keys, kept passwords,
    // device keys. See `net::trust` for where and why.
    let mut keyring = net::trust::Keyring::load();
    // The server password typed on the screen that asks for it, for this
    // attempt, and whether the player asked for it to be kept.
    let mut typed_password: Option<(String, bool)> = None;
    // The key a server showed that was not the one remembered, kept until
    // the player says whether to trust it.
    let mut offered_key: Option<(String, [u8; 32])> = None;

    let assets_dir = texture::resolve_assets_dir(&settings.assets_dir);
    // Before anything can mesh an animal or a bed: the first to ask would
    // otherwise fix the built-in models for the whole run, and a player's
    // edited file beside the game would be read and then never drawn.
    logic::models::load(&assets_dir);

    // Built before the window so the icon is there from the first frame
    // rather than appearing a moment later.
    let icon = texture::load_window_icon(&assets_dir);

    // The one place the game names a backend. Everything below holds
    // the window through `platform::Window` and reads `platform::Event`,
    // so swapping this line is what porting to something that is not
    // winit costs.
    use platform::Window as _;
    let (mut app, window) = platform::backend::App::new(&platform::WindowConfig {
        title: window_title(),
        width: settings.window_width,
        height: settings.window_height,
        fullscreen: settings.fullscreen,
        icon,
        // A desktop holding a field's text the way a phone's input
        // method does (the backend's `StandInEditor`), for checking the
        // Android text path where it can be run twice.
        // `PRIMITIVE_IME_TYPE` implies it, because a scripted run of the
        // text path with no editor to commit into is a run that proves
        // nothing; `PRIMITIVE_IME_EDITOR=1` turns it on by itself, for
        // driving the forms by hand on a desktop. Read here rather than
        // in the backend because the switches are the game's.
        stand_in_editor: std::env::var_os("PRIMITIVE_IME_TYPE").is_some()
            || std::env::var("PRIMITIVE_IME_EDITOR").is_ok_and(|v| v != "0"),
    })?;

    println!("assets dir: {}", assets_dir.display());
    // **The Rust mods, before the renderer**: a mod's blocks have pictures,
    // and the atlas is built once, in `GraphicsState::new`. See `rustmod`.
    rustmod::load_for_process(&settings::resolve_mods_dir());
    // The likeliest failure a player will ever hit, and the one worth
    // naming: no usable GPU, or drivers too old for the backend.
    let mut graphics = pollster::block_on(GraphicsState::new(
        window.raw(),
        window.size(),
        &assets_dir,
        settings.vsync,
        settings.anisotropy,
        settings.msaa,
        // A constructor argument rather than a setter, unlike the sky
        // and the interface below: it decides how big the swapchain is
        // made, and setting it afterwards would build one swapchain and
        // every size-derived target twice on the slowest few seconds
        // the game has.
        settings.resolution_scale,
        settings.lighting,
    ))
    .map_err(|e| anyhow::anyhow!("graphics could not start: {e}"))?;
    // ...and their passes over the frame, compiled once (`engine::mod_pass`).
    for line in graphics.set_mod_passes(&rustmod::process_hooks().passes) {
        println!("[rust mods] {line}");
    }
    // Not a constructor argument: the sky target has to be built from
    // the surface size, which the state only knows about itself.
    graphics.set_sky_scale(settings.sky_scale);
    graphics.set_ui_scale(settings.ui_scale);
    // What a dp is on this glass, before anything is laid out: a phone's
    // interface is sized in dp from here on (`widgets::Layout::physical`),
    // and a layout made before it would be the old fraction-of-a-screen
    // one. Again on every `Resized`, since the height is half of it.
    ui::widgets::publish_display(window.scale_factor(), graphics.size.height);
    // Off by default, in which case this builds nothing at all.
    graphics.set_shadow_resolution(settings.shadow_resolution);
    graphics.set_shadows(settings.shadows);
    graphics.set_shadow_distance(settings.shadow_distance);
    graphics.set_plant_shadows(settings.plant_shadows);
    graphics.set_fire_shadows(settings.fire_shadows);
    // The haze's texture and pipeline, made now if the row is on, so the
    // first hot frame is not also a pipeline compile (`set_heat_haze`).
    graphics.set_heat_haze(engine::opt::heat_haze().map_or(settings.heat_haze, |strength| strength > 0.0));
    graphics.set_sun_effects(engine::opt::sun_effects(settings.sun_effects));
    // **Android is waiting for an answer while this runs.**
    //
    // Starting up takes a second or two -- a GPU device, a texture
    // atlas, a sound bank, a pool of worker threads -- and none of it
    // touches the event loop. On a desktop that is merely a pause
    // before the window appears. On Android the system is asking the
    // process questions the whole time (`onPause`, `onStop`, a
    // configuration change), the Java thread blocks until they are
    // answered, and a watchdog kills anything that has not answered in
    // five seconds. It killed this game seven times in one evening.
    //
    // So the loop is serviced between the phases rather than only
    // after them. `pump_idle` buffers what it drains and replays it
    // into the frame loop when that starts, because a `Resized`
    // dropped here is a swapchain built at the wrong size and a
    // `Suspended` dropped here is a renderer drawing into a window
    // that has gone. Costs one syscall that finds nothing when nothing
    // is waiting.
    app.pump_idle();
    println!("loaded {} block texture(s)", graphics.textures.layer_count);
    // What every fill-rate figure in the F3 panel is *per*.
    //
    // On a desktop it is the window and the player chose it. On a phone
    // it is whatever the display is, which is not a number anybody
    // picked and is routinely larger than the desktop it was developed
    // on -- this device is 2712x1220, which is more pixels than 1080p.
    // A frame time without it beside it cannot be compared with
    // anything.
    //
    // Both sizes, because on a phone they differ and the difference is
    // the first question a frame time raises: the window is what the
    // screen has, the frame is what was drawn, and the scale between
    // them may have been chosen by the game rather than by the player
    // (see `ClientSettings::resolution_scale`). A phone cannot be
    // driven and cannot be asked, so the line in `adb logcat` is the
    // only place the choice is visible at all.
    let size = graphics.size;
    let drawn = graphics.render_size();
    println!(
        "surface: window {}x{}, drawn {}x{} ({:.1} Mpx) at {:.0}% resolution",
        size.width,
        size.height,
        drawn.width,
        drawn.height,
        (drawn.width as f32 * drawn.height as f32) / 1.0e6,
        graphics.resolution_scale() * 100.0,
    );

    // Sound. After the graphics rather than before, so the two startup
    // lines appear in the order the two subsystems matter in -- and
    // because a machine with no audio device should still have got as
    // far as a window by the time it says so.
    //
    // Never fails: see `audio::Audio::start`. A player with no sound
    // card gets their game.
    let audio = Audio::start(&assets_dir);
    audio.set_volumes(settings.master_volume, settings.music_volume);
    app.pump_idle();
    // The timers behind footsteps, weather and the choice of music.
    let mut soundscape = Soundscape::new();

    // Session state. These are replaced wholesale when a connection is
    // established; the values here just let the browser screen run
    // before there is a session at all.
    let mut render_distance = settings.render_distance_chunks;
    // What the server said it would stream. Until one says otherwise,
    // the player's own setting is the only limit.
    let mut server_view_distance = i32::MAX;

    let mut chunks = ChunkManager::new(render_distance);
    // World-space light, computed once per chunk and updated
    // incrementally afterwards (see primitive_shared::lighting).
    let mut light = LightMap::new();
    // Meshing runs on worker threads; this owns them and the pooled
    // buffers that travel back and forth.
    let mut mesher = mesher::Mesher::new(
        graphics.textures.face_layers(),
        settings.worker_threads,
    );
    // The last phase long enough to matter: spawning workers is where
    // the remaining hundreds of milliseconds go.
    app.pump_idle();
    // Positions whose mesh needs (re)building, deduplicated: several edits
    // in one chunk in the same frame should cost one re-mesh, not one per
    // edit.
    // Two queues. `urgent` holds chunks the player just changed -- those
    // must be rebuilt now, not behind a hundred chunks of terrain
    // streaming, or breaking a block leaves a visible hole until the
    // queue drains.
    let mut urgent: VecDeque<ChunkPos> = VecDeque::new();
    let mut dirty: VecDeque<ChunkPos> = VecDeque::new();
    let mut dirty_set: MeshQueueSet = MeshQueueSet::new();
    // Per-chunk edit counter.
    //
    // Meshing happens on several threads, so two jobs for the same chunk
    // can be in flight at once and finish in either order. Without this,
    // a mesh built *before* a block was broken could land *after* the
    // one built from the edited chunk and overwrite it -- the block
    // reappears, or its neighbours' newly exposed faces are missing and
    // you see a hole. The counter lets a stale result be dropped and the
    // chunk re-queued.
    let mut chunk_versions: HashMap<ChunkPos, u64> = HashMap::new();
    // What detail level each loaded chunk's mesh was built at. See
    // `engine::lod`, and `restripe_detail_levels` for who changes it.
    //
    // Kept here rather than beside the chunk, because it is not a fact
    // about the chunk at all -- it is a fact about where the player is
    // standing, and the same chunk is fine one minute and coarse the
    // next without a single block in it changing.
    let mut chunk_lod: HashMap<ChunkPos, Detail> = HashMap::new();
    // The chunk the player was standing in when the levels were last
    // worked out. The scan is a walk over every loaded chunk -- eighteen
    // hundred of them at render distance 24 -- and nothing about it can
    // change until the player crosses into another chunk, so it runs
    // once per crossing rather than once per frame.
    let mut lod_scanned_from: Option<LodKey> = None;
    // Chunks that have arrived but aren't integrated yet. Receiving is
    // cheap; integrating (lighting a chunk) is not, so the two are
    // separated and only integration is budgeted -- see `integrate_chunks`.
    let mut arrivals = Arrivals::default();

    let mut remote_players = RemotePlayers::default();
    let mut entities = entities::Entities::default();
    let face_layers = graphics.textures.face_layers();
    let mut my_id: PlayerId = 0;
    let mut world_seed: u32 = 0;
    // The same generator the server runs, for the things the client can
    // work out for itself rather than being told: the biome readout, and
    // the climate that colours grass and leaves. A message per column
    // would be a lot of protocol for something both sides can derive
    // from the seed they already share.
    let mut worldgen = primitive_shared::worldgen::WorldGen::new(world_seed);

    // **The menu's sky, and it is the menu's for as long as there is
    // no world.** It used to start at 0.3 -- mid-morning, for no reason
    // anybody wrote down -- while the backdrop behind the menu is
    // authored, and its veil *measured*, at dusk (see
    // `menu_scene::TIME_OF_DAY`, where the reason is that small text has
    // to stay readable over it). So the menu was lit one way on the
    // first run, another way after leaving a world, and a third way
    // again when a world opened: from the player's seat the menu's time
    // of day simply kept changing.
    //
    // One time, set here and set back on leaving a world, so the only
    // clock a player ever sees move is a world's own.
    let mut sky = Sky::new(menu_scene::TIME_OF_DAY, 900.0);

    // The world standing behind the menus, and what it was asked for.
    //
    // Outside the session state above on purpose: this is the one piece
    // of world the client makes for itself, it exists only while there
    // is *no* session, and it is thrown away the moment there is one.
    // See `logic::menu_scene`.
    let mut menu_scene: Option<menu_scene::MenuScene> = None;
    let mut menu_scene_asked_for: Option<menu_scene::Place> = None;
    // When the current backdrop was asked for. `PRIMITIVE_SHOT` waits
    // on it the way the world's shot waits on the terrain arriving.
    let mut menu_scene_started: Option<Instant> = None;
    // How many frames the menu has drawn, and since when. The world has
    // the F3 line for this; the menu had nothing at all, because until
    // there was a world behind it there was nothing on it worth timing.
    let mut menu_frames: u32 = 0;
    let mut menu_bench_started: Option<Instant> = None;

    let mut player = Player::new((Vec3::new(0.5, 40.0, 0.5)).as_dvec3(), settings.move_speed);
    let mut camera = Camera::new(player.eye_position(), graphics.aspect());
    camera.fov_y_radians = settings.fov_degrees.to_radians();

    // Rebuilt every frame because they move every frame; the storage
    // for them is not.
    // Where the frame is drawn from. Starts at the world's origin and
    // follows the player from the first frame -- see `render_origin_for`.
    let mut render_origin = Vec3::ZERO;
    // What was burning within reach when the crafting column last
    // looked, and whether it was looking. See the scan below.
    let mut last_heat = primitive_shared::crafting::Heat::NONE;
    let mut heat_was_open = false;
    // Every buffer the moving geometry is rebuilt into, on the CPU and
    // on the card. One type rather than nineteen locals -- see
    // `frame::scene::Dynamic`, which also says why the rebuild is on a
    // clock rather than on every frame.
    let mut dynamic = frame::scene::Dynamic::new(&graphics);
    // The player's own arm. Its vertices are in view space rather than
    // in the world -- see `logic::hand`.
    let mut hand = hand::Hand::new();
    // ...and the rest of them, under the eye: see `logic::own_body`.
    let mut own_body = logic::own_body::OwnBody::new();
    // ...and the head turned on its own while a key is held: see
    // `logic::free_look`.
    let mut free_look = logic::free_look::FreeLook::default();
    // A mouthful under way, and when the last one went to the server. See
    // `Meal`.
    let mut meal: Option<Meal> = None;
    // A cut into a carcass under way, sent when the knife has done it. See
    // `Cut`.
    let mut cut: Option<Cut> = None;
    let mut meal_sent: Option<Instant> = None;
    // Where the other players are, for the collision pass. See the
    // note where it is filled.
    let mut other_positions: Vec<glam::DVec3> = Vec::new();
    // When the moving geometry was last rebuilt. See
    // `DYNAMIC_REBUILD_HZ`.
    let mut last_rebuild: Option<Instant> = None;
    // The interface's vertices, and the inputs they were built from.
    // Both persist across frames: the vertices so an unchanged frame
    // re-uses them (and their allocation), the key so "unchanged" is
    // something a frame can actually establish. See `UiKey`.
    let mut ui_vertices: Vec<hotbar::HotbarVertex> = Vec::new();
    let mut ui_key: Option<UiKey> = None;
    // Whether the constant menu title is already on the window, so the
    // menu path doesn't pay a format! and a window-manager call per
    // frame for a string that never changes. Reset when a session
    // starts, because the in-game path overwrites the title.
    let mut menu_title_set = false;

    let mut input = input::InputState::default();
    // The on-screen controls. Empty and free on a desktop -- no finger
    // ever touches it, so it holds nothing and does nothing -- and the
    // whole of the control scheme on a phone. See `platform::touch`.
    // **Fixed, and no longer a setting.** There used to be a screen for
    // arranging these and a saved copy in `client_settings.toml`, and
    // between them they were how half the controls came to be missing:
    // four of the eight shipped switched off, the only way to switch
    // one on was that screen, and a saved arrangement kept the old
    // four even after the default changed. Worked out once here rather
    // than read every frame, because nothing can change it any more.
    // **The player's arrangement, not the shipped one.** This asked for
    // the default outright, which meant the whole of `TouchLayout` --
    // its corners, its RESET, its exact `same_as` comparison -- was a
    // type nothing could ever put a value into.
    let mut touch_layout = settings.touch_layout;
    // Whether the arrangement has been moved since it was last written
    // down. See where it is applied, in the menu branch of the frame.
    let mut arrangement_unsaved = false;
    // Whether the controls have been measured in dp yet. Once a run,
    // on the first real window -- see the `Resized` arm.
    let mut touch_sizes_reported = false;
    let mut touch = platform::touch::Touch::default();
    // The bar reads its own finger; see `hotbar::Gestures`.
    let mut bar_gestures = ui::hotbar::Gestures::default();
    // ...and the same glass while a screen is up, where a finger means
    // something else entirely: a drag scrolls the list rather than
    // steering, and a press is not a click until the finger comes up
    // without having travelled. See `platform::touch::Pointer`.
    let mut pointer = platform::touch::Pointer::default();
    // How long the gauges have had nothing to say. See
    // `hud::Attention`: the stack fades out when the player is well,
    // fed, watered and rested, and comes back the moment any of that
    // stops being true.
    let mut hud_attention = hud::Attention::default();
    // Whether the click being delivered *right now* is carrying the
    // modifier a second finger stands for -- shift, as far as the
    // screens are concerned. See `platform::touch::Chord`.
    //
    // **It lives exactly as long as the click does.** The obvious
    // alternative was to hold the sprint key down in `InputState` for
    // as long as the modifier finger is on the glass, so that
    // everything reading `action_down(Sprint)` would see it without
    // being told. That leaks: the finger's lift is delivered to
    // whatever owns the glass *then*, and a screen closing in between
    // leaves the key held and the player sprinting across a field they
    // never asked to cross. A flag written by the touch that produced
    // the click and read by the two screens that act on it cannot
    // outlive either.
    let mut thumb_quick = false;
    // Whether to draw them at all. A property of the platform rather
    // than a setting: a phone has no W key to walk forward with.
    let touch_controls = window.is_touch_primary();
    // Whether the on-screen keyboard is up.
    //
    // **Which field the on-screen keyboard is for, and what it and the
    // game last agreed that field said.** See `ui::ime`, which is
    // where the whole of the reconciliation lives and where the reason
    // it is keyed to a *field* rather than to a screen is written
    // down: keying it to a screen is what made the seed box on the
    // create-world form take no text.
    //
    // Derived once a frame rather than set at each place a field is
    // entered and left, because there are a dozen of those -- clicking
    // the row, tabbing off it, pressing escape, pressing DONE, opening
    // the chat, dying with the chat open -- and every one that was
    // forgotten is a phone left with half its screen under a keyboard
    // for a field that is no longer there.
    let mut ime = ime::Mirror::default();
    // **`PRIMITIVE_IME_TYPE=<text>` types that text into a new world's
    // name and creates it, and `PRIMITIVE_IME_TYPE=seed:<digits>` does
    // the same for the box beside it.** See `ui::ime::Probe` for what
    // the second spelling is for -- the seed box was the one the player
    // reported, and the name box was the only one anything ever tried.
    //
    // ## Why the game has to be able to do this to itself
    //
    // A phone cannot be driven. This one answers
    // `adb shell input keyevent` with
    // `Injecting input events requires the caller to have the
    // INJECT_EVENTS permission` -- MIUI refuses the shell that
    // permission outright, so there is no tap, no swipe and no
    // keystroke a script can deliver. Everything that has to be checked
    // on a device therefore has to be reachable from the environment,
    // or it cannot be checked twice by the same method.
    //
    // What this checks is the whole text path and nothing else: a
    // string is handed to the platform's editor exactly as an input
    // method commits one (`set_ime_text`), and then the frame loop's
    // own mirror has to notice it, filter it, put it in the field and
    // let the form be submitted. If Cyrillic can survive that, the only
    // thing left between it and a player is the keyboard's own keys.
    //
    // ## Why it is staged over seconds rather than done at once
    //
    // Because each step is a different frame's work. Opening the form
    // is what makes `AboutToWait` ask for a keyboard and seed the
    // editor; the commit has to come after that or it is overwritten by
    // the seeding; and reading the field back has to come after the
    // mirror has run at least once. Sleeping between them is how a
    // sequence of frames is expressed from outside the frame loop.
    let ime_probe = std::env::var("PRIMITIVE_IME_TYPE").ok().map(|v| ime::Probe::parse(&v));
    let mut ime_probe_step = 0u8;
    let ime_probe_started = Instant::now();
    // **`PRIMITIVE_IME_TRACE=1` narrates *both* halves of the mirror.**
    //
    // The probe above prints what the editor said. Nothing ever printed
    // what the game said *back*, and that is the half a duplicated
    // character can come from: the game filters what it was offered,
    // pushes its own text into the editor to say so, and an input
    // method handed a fresh buffer is entitled to restart its
    // composition against it -- which some do by re-committing the
    // character just typed. From the outside that is indistinguishable
    // from a keyboard that simply sent the key twice, and the two have
    // opposite fixes. One direction of trace cannot tell them apart.
    //
    // Its own variable rather than a verbose flag, and off unless
    // asked for: it is a line per keystroke. On a device it goes in
    // `primitive.env` beside the app, because `adb shell run-as` is
    // refused on this phone and an activity the system started has an
    // environment nobody chose.
    let ime_trace = std::env::var("PRIMITIVE_IME_TRACE").is_ok_and(|v| v != "0");
    // A scripted run is a diagnostic run, so it traces without being
    // asked twice: the probe's own lines say what was *offered* to the
    // field and these say what the two copies did about it, and reading
    // one without the other is how the doubled-character bug survived a
    // year. See `ui::ime`.
    let traced = ime_probe.is_some() || ime_trace;
    // Survival state. All of it is the server's to decide; the client
    // only draws what it is told, and resets to full on a fresh session
    // so a previous world's health never shows in a new one.
    let mut inventory = Inventory::new();
    let mut mining = mining::Mining::new();
    // Everything small and moving: rain, the chips off a broken block,
    // sparks over a fire. See `engine::particles`.
    let mut particles = engine::particles::Particles::new();
    // Whether the server has been told this player is swinging at a block.
    let mut dig_signal = DigSignal::default();
    // ...and the small life round the player, which has a mind where a
    // particle has none. See `engine::critters`.
    let mut critters = engine::critters::Critters::new();
    // ...and the wind made visible: streaks and dust in a gale, leaves off
    // the broadleaf crowns. See `engine::breeze` for why it is neither.
    let mut breeze = engine::breeze::Breeze::new();
    // Seconds until the next self-inflicted wound, for
    // `PRIMITIVE_BLEED`. Zero means "now", so a photograph taken six
    // seconds in already has blood on the ground under it.
    let mut bleed_in = 0.0f32;
    let mut health = survival_defaults::MAX;
    let mut max_health = survival_defaults::MAX;
    // Lags `health` downward so a hit leaves a draining strip on the
    // bar. Purely a display value.
    let mut recent_health = survival_defaults::MAX;
    // When the last blow was started and when the one under way lands, so
    // holding the button is a rhythm rather than a packet a frame and a
    // thrust leaves when its point is out. The server has its own copy of
    // the rate -- see `primitive_shared::combat` and `hand::Strikes`.
    let mut strikes = hand::Strikes::default();
    // The shield and the bow in the player's hands, and what the last blow
    // did to them -- ahead of the server. See `logic::arms`.
    let mut arms = logic::arms::Arms::default();
    // What is in the chest the player has open, if any. The screen owns
    // "is a chest open" as well as its contents -- see `ui::chest_screen`.
    // The map, the recipe book, and what both are drawn from -- the land
    // seen, the kinds held, the way back to a bag. See `ui::journal`.
    let mut journal = ui::journal::Journal::new();
    let mut chest_screen = chest_screen::ChestScreen::new();
    // A finger's stack comes with a row of buttons; see `set_touch`.
    chest_screen.set_touch(touch_controls);
    // The anvil's and the wheel's screen. On the chest's footing everywhere
    // below: it owns the cursor while it is up, it opens when the server
    // answers rather than when the player clicks, and it is shut by the same
    // two keys. See `ui::station_screen`.
    let mut station_screen = station_screen::StationScreen::new();
    // Dying, and the screen it puts up. The screen owns the fact of
    // being dead as well as the drawing of it -- see `ui::death`.
    let mut death = death::DeathScreen::new();
    // What the cursor was doing before, so the grab is only changed on
    // the frame the answer changes.
    let mut was_dead = false;
    // The same, for the chest screen -- which is opened by the server's
    // answer rather than by a keypress, so nothing else can do it.
    let mut chest_was_open = false;
    let mut station_was_open = false;
    // Whether the screen now open belongs to something with a lid. The same
    // screen shows a hearth, a kiln and a pit, and every one of them used to
    // creak open like the chest; asked on opening, since by the close the
    // screen has already forgotten where it was.
    let mut chest_lid = false;
    // The last thing the server refused, and when. Errors used to go to
    // stderr only, so on a released build the game silently did nothing
    // and never said why.
    let mut notice: Option<(String, Instant)> = None;
    // What a tool in the hand is for, said once a session for the one tool
    // whose use nothing names (`ui::hints::HandHint`).
    let mut told_hands = ui::hints::Told::default();
    // The float of a line this client cast, while it thinks the line is in
    // the water. See `logic::fishing`.
    let mut fishing_float: Option<logic::fishing::Float> = None;
    // The rod being wound back, and what the hand did last frame. See
    // `logic::fishing` and `step_rod`.
    let mut rod_hold = logic::fishing::Hold::default();
    let mut shake = shake::Shake::new(settings.view_bob);
    let mut stamina = stamina::Stamina::new();
    // Air, as the server last reported it. One while anybody's head is
    // above water, which is almost always.
    let mut breath: f32 = 1.0;
    // How thick the smoke is where the eyes are, as the server last said,
    // and what the fog is showing of it -- eased, because the server steps
    // it by twentieths and a fog that thickens in jumps reads as flicker.
    // See `ServerMessage::Smoke` and `Fog::fill_with_smoke`.
    let mut smoke: f32 = 0.0;
    let mut smoke_shown: f32 = 0.0;
    // How much of the sun and of the moon the blocks leave, eased between
    // frames so a flare dims behind a trunk rather than blinking off. See
    // `engine::sun_fx::Sight`.
    let mut sun_sight = engine::sun_fx::Sight::default();
    let mut moon_sight = engine::sun_fx::Sight::default();
    // How full the player is, 0..1, as the server last reported it.
    // Server-owned exactly the way health is: the client draws the bar
    // and never decides what it says.
    let mut nourishment: f32 = 1.0;
    // How warm and how watered, as the server last reported. Both
    // server-owned exactly the way health and hunger are: the client
    // draws the gauges and never decides what they say -- a client that
    // decided its own temperature would be a client that is never cold.
    let mut body = ui::hud::BodyGauges::default();
    // Whether the player is asleep, as the server last said, and how dark
    // that has made the screen. While they are, the body is not simulated
    // and the keys do nothing but get them up -- see
    // `ServerMessage::Asleep` and `logic::posture::Sleep`.
    let mut sleep = logic::posture::Sleep::default();
    // Sitting, lying or on their feet, as the server last said, and where
    // the eye goes for each -- see `logic::posture`. `rising` is what
    // stops a held key sending "get up" sixty times a second while the
    // server's answer is on its way, and a key held from walking to the
    // bed sending it at all; `looked_along_bed` turns the
    // camera to face the foot once per lying down, and never again while
    // the sleeper looks round.
    let mut resting = logic::posture::Resting::Standing;
    // Which raft's deck the feet are on, carried from frame to frame; see
    // `logic::riding`. The raft being rowed lives in `entities`.
    let mut riding = logic::riding::Riding::default();
    let mut rising = logic::posture::Rising::default();
    let mut looked_along_bed = false;
    // ...and `faced_the_chair` does the same for sitting down in a chair:
    // the view is turned to the way the chair faces once, and the sitter
    // looks round freely after that.
    let mut faced_the_chair = false;
    // What the player has on. Drawn in the inventory screen and read
    // for the speed a full set of plate costs; the server owns it.
    let mut equipment = primitive_shared::inventory::Equipment::new();
    // What the sky is doing. Sent on join and whenever it changes, so
    // this is right from the first frame rather than clear until the
    // first roll.
    let mut weather = primitive_shared::weather::Weather::Clear;
    let mut inventory_screen = inventory_screen::InventoryScreen::new();
    // A finger reads a recipe before it makes it; see `set_touch`.
    inventory_screen.set_touch(touch_controls);
    // The phone's way to give up while down; see `ui::downed::GiveUpButton`.
    let mut give_up_button = ui::downed::GiveUpButton::default();
    // What people have said, and the line being typed. Opened with
    // Enter; see the `chat` module.
    let mut chat = chat::Chat::new();
    // The developer console, its scripts and its copy of what the process
    // prints: see the `console` module. The copy is started here, after the
    // system's text window has been decided (`platform::console::show`), so
    // the two agree about where the output goes on.
    let mut console = console::Console::new();
    console::start_copy();
    // Whether `cfg/autoexec.cfg` has run: once, the first frame the console
    // is switched on -- at start, or the moment its row is.
    let mut autoexec_done = false;
    let mut console_step_at = Instant::now();
    // `fps_cap`: the shortest a frame may be, or no floor.
    let mut frame_floor: Option<Duration> = None;
    let mut floor_at = Instant::now();
    // The last hotbar slot the server was told about. Resent only on a
    // change: the server needs it to know what a placement spends.
    let mut reported_slot = usize::MAX;
    let mut last_frame = Instant::now();
    // When the window title was last rewritten. See `TITLE_INTERVAL`.
    let mut last_title_update = Instant::now() - Duration::from_secs(1);
    // What the chunks and the light hold, as last counted. See where
    // `FrameInfo` is built for why it is not counted every frame.
    let mut counted_bytes = (0usize, 0usize);
    let mut debug_stats = DebugStats::default();
    // Tab's hidden interface. Not saved: a player who comes back to a world
    // should see their bars, not wonder where they went.
    //
    // Started hidden when the run is a photograph rather than a game:
    // `PRIMITIVE_NO_HUD=1` is the shop page's switch, and the same flag
    // takes the crosshair out down in `renderer::overlay_into`. Tab still
    // works from there, which is what makes "hide it, then show it again"
    // reachable in a photographed run.
    let mut hud_hidden = engine::capture::hud_hidden_by_env(engine::opt::ENV);
    debug_stats.console_enabled = settings.debug_overlay_on_start;

    // How shut in the eye is, carried between frames because it settles
    // over about two seconds rather than switching -- see
    // `engine::fog::Underground`.
    let mut underground = fog::Underground::default();
    let mut sequence: u32 = 0;
    // Physics stays frozen until the ground under the player exists.
    // Without this the player spawns into empty space, falls through the
    // world while the first chunks are still in flight, and the server's
    // anti-cheat sees a 60 m/s descent.
    let mut world_ready = false;

    let player_update_interval = Duration::from_secs_f32(1.0 / settings.player_update_hz.max(1.0));
    let mut last_player_update_sent = Instant::now() - player_update_interval;
    let mut last_sent_transform: Option<(glam::DVec3, f32, f32)> = None;
    // True while the pause screen is up. The world keeps rendering and
    // the network keeps draining -- pausing a client of an authoritative
    // server does not pause the world, and pretending otherwise would
    // just mean a backlog to catch up on.
    let mut paused = false;
    // Shift and control, held. **Not read off `InputState`**, which is
    // emptied whenever a screen takes the keyboard -- so in the one
    // place these two decide anything, which is editing text in a form,
    // it would always answer "no". See the `Keyboard` arm.
    let mut held_shift = false;
    let mut held_ctrl = false;
    // Where the pointer last was, in interface space.
    //
    // **Kept here because a button event carries no position.** Every
    // screen that wants one is handed it on `CursorMoved` and remembers
    // it (`Menu::cursor`, and the same in the pack and the chest); the
    // chat box is the one widget that is clicked *while the world has
    // the screen*, so there was nobody holding it for that case. Only
    // ever read while the chat box is open, which is also the only time
    // the cursor is loose during play.
    let mut last_cursor: Option<(f32, f32)> = None;
    let mut last_menu_frame = Instant::now();
    // What "retry" should retry. Without it the retry button on a failed
    // singleplayer start would try to reconnect to whatever server
    // happened to be selected in the list.
    let mut last_attempt = Attempt::None;

    // **`PRIMITIVE_BENCH=<seconds>` quits once it has run that long.**
    //
    // The other half of `PRIMITIVE_AUTOSTART` below, and useless without
    // it: that one opens a world and turns the dump on, this one closes
    // the client again so a measurement can be taken by a script rather
    // than by a person deciding when to stop.
    //
    // The pair is what makes "is this change faster" answerable without
    // anybody looking at anything: the world save holds the player's
    // position *and* their view direction, so a run that opens it and
    // touches nothing starts from exactly where the last one did. The
    // viewpoint is fixed by not being controlled.
    // **`PRIMITIVE_SHOT=<file>` keeps one frame.**
    //
    // The world's half of `ui::snapshot`, and it exists for the same
    // reason: what can only be looked at by launching the game and
    // taking a photograph gets looked at once. See `engine::capture`.
    let mut pending_shot = engine::capture::Pending::from_env(engine::opt::ENV);
    let mut world_ready_since: Option<Instant> = None;
    // Whether `PRIMITIVE_CHAT_SEND`'s line has already gone. See the
    // send site: the world becoming ready is not a once-per-run event.
    // The lines of `PRIMITIVE_CHAT_SEND` still to say, and when the last
    // one went. See where they are sent.
    let mut chat_lines: Option<std::collections::VecDeque<String>> = None;
    let mut chat_line_at = std::time::Instant::now();

    // **`PRIMITIVE_LOOK=<yaw> <pitch>` aims the camera.**
    //
    // A screenshot of a world is a screenshot of whatever direction the
    // save happened to be left facing, and the faults worth
    // photographing are not all in that direction. With
    // `PRIMITIVE_LOOK_SWEEP` it is also the only way to get two frames
    // that differ by a fraction of a degree, which is what a flicker
    // *is* -- see `engine::capture::Look`.
    let forced_look = engine::capture::Look::from_env(engine::opt::ENV);
    let forced_eye = engine::capture::forced_eye(engine::opt::ENV);
    let eye_drift = engine::capture::eye_drift(engine::opt::ENV);
    let look_frames = forced_look.as_ref().map_or(1, |look| look.frames);
    let mut shots_taken: u32 = 0;
    // See the menu's shot: a turning globe photographed a frame at a time.
    let orbit_turn: Option<(u32, f32)> = std::env::var("PRIMITIVE_ORBIT_TURN").ok().and_then(|v| {
        let (frames, step) = v.split_once(['x', 'X'])?;
        Some((frames.trim().parse::<u32>().ok()?.clamp(1, 720), step.trim().parse::<f32>().ok()?))
    });
    let launched = Instant::now();

    let bench_seconds: Option<f32> = std::env::var("PRIMITIVE_BENCH")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|seconds| *seconds > 0.0);
    let mut bench_started: Option<Instant> = None;
    // **`PRIMITIVE_LEAVE_AFTER=<seconds>` leaves the world by itself**,
    // through the pause menu's LEAVE WORLD, once the world has been up
    // that long; with `PRIMITIVE_BENCH` the run then ends on the menu.
    // It exists because leaving a world froze the game and then took it
    // down, and the only other way to leave is a person pressing a
    // button -- so the one path every session ends on was the path no
    // run ever took.
    let leave_after: Option<f32> = std::env::var("PRIMITIVE_LEAVE_AFTER")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|seconds: &f32| *seconds >= 0.0);
    // See the use site: `PRIMITIVE_MSAA_SWEEP=<seconds>` is how the
    // anti-aliasing row's rebuild is checked on a real device without
    // anybody tapping the row. Only alongside `PRIMITIVE_BENCH`,
    // because it is measured from the same clock.
    let msaa_sweep: Option<f32> = std::env::var("PRIMITIVE_MSAA_SWEEP")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|seconds: &f32| *seconds > 0.0);
    let sweep_stops: Vec<u32> = msaa_sweep_stops(std::env::var("PRIMITIVE_MSAA_SWEEP_STOPS").ok().as_deref());

    // **`PRIMITIVE_DEBUG_PANEL=0` keeps the numbers off the screen.**
    // `PRIMITIVE_AUTOSTART` turns the per-second stats on, because a
    // benchmark that prints nothing answered nothing -- and the on-screen
    // panel rides the same flag, so every photograph of the world taken
    // with `PRIMITIVE_SHOT` came out with a third of it covered in
    // diagnostics. The console line still prints; only the panel goes.
    let debug_panel_allowed =
        std::env::var("PRIMITIVE_DEBUG_PANEL").map_or(true, |value| value.trim() != "0");

    // Set when the server ends the session under us -- a kick, a
    // shutdown, a dropped connection. Handled after the frame's
    // borrows have ended.
    let mut end_session: Option<String> = None;
    // When the world frame last got as far as drawing, and when it last
    // woke from not running at all. See `hold_the_world` and
    // `WOKE_RECONNECT_WINDOW`.
    let mut last_world_frame = Instant::now();
    let mut woke_at: Option<Instant> = None;

    // Dev affordance: `PRIMITIVE_AUTOSTART=<world name>` opens straight
    // into a singleplayer world, and turns the F3 dump on so frame
    // timings land in the terminal.
    //
    // It exists because the alternative way to measure the frame rate is
    // to drive the menu by hand every time, which makes "is this change
    // faster or slower" a question nobody bothers to answer.
    //
    // **Pressed as PLAY, on the first frame, not started from here.** It
    // used to call `spawn_singleplayer` directly, which is not what PLAY
    // does: a planet's PLAY also starts the planet forming behind the bar
    // (`ui::orbit`), a thread reading the overview on every core while the
    // server generates the first chunks. A load measured through this
    // hook therefore measured a load no player ever had -- and "it loads
    // much slower than it did" was a complaint about exactly the part it
    // left out.
    let mut autostart_play: Option<usize> = None;
    // `PRIMITIVE_PACK=<body|pack|rucksack|make|learn>` opens the pack on
    // that page once the world has stood two seconds -- with
    // `PRIMITIVE_SHOT`, a picture of the real renderer drawing it. **For
    // the reason every hook here has one**: the interface's layout is
    // checked by `ui::snapshot` without a GPU, and what the player
    // actually sees -- the world behind the panel, the real font atlas,
    // the window's own size -- could only be seen by somebody pressing
    // Tab. Read here and spent once, at the use site.
    let mut open_pack: Option<inventory_screen::Tab> = std::env::var("PRIMITIVE_PACK").ok().and_then(|page| {
        use inventory_screen::Tab;
        let tab = match page.trim() {
            "body" | "health" => Tab::Health,
            "pack" => Tab::Pack,
            "rucksack" | "backpack" => Tab::Backpack,
            // The making page, which only a phone draws (`inventory_screen::phone`).
            "make" | "crafting" => Tab::Make,
            "learn" | "path" => Tab::Learn,
            other => {
                eprintln!("[pack] no page called \"{other}\"");
                return None;
            }
        };
        Some(tab)
    });
    // `PRIMITIVE_MAP=<open|drag>` opens the map once the world has stood
    // two seconds, and with `drag` holds the mouse down on it and sweeps it
    // to and fro across the page for as long as the run lasts -- through
    // `Journal::set_cursor` and `Journal::press`, the calls the mouse
    // makes. **What the map costs is only a question while it moves**: a
    // still map is laid out once and then not again (`Journal::ui_key`), so
    // a frame measured over an open map that nobody touches measures the
    // world behind it. Opened whether or not this player has a map in the
    // pack, because what is being measured is the page, not the rule.
    //
    // `zoom` turns the wheel instead: a notch in every 0.6 s, four of them,
    // then four out, for as long as the run lasts -- every notch a new
    // page to draw (`map_sketch`, "A page is shown whole"), which is the
    // other thing the map costs and the one a drag never asks for.
    let map_hook: Option<MapHook> = std::env::var("PRIMITIVE_MAP").ok().and_then(|how| match how.trim() {
        "open" | "1" => Some(MapHook::Open),
        "drag" => Some(MapHook::Drag),
        "zoom" => Some(MapHook::Zoom),
        "book" | "recipes" => Some(MapHook::Book),
        other => {
            eprintln!("[map] no way of opening it called \"{other}\"");
            None
        }
    });
    let mut map_drag_from: Option<Instant> = None;
    let mut map_zoom_notches: u64 = 0;
    if let Ok(wanted) = std::env::var("PRIMITIVE_AUTOSTART") {
        // By its folder as well as its name: see `Worlds::find_for_autostart`.
        let index = worlds.find_for_autostart(&wanted);
        match index.and_then(|i| worlds.get(i).cloned().map(|w| (i, w))) {
            Some((i, world)) => {
                println!("[autostart] opening \"{}\"", world.name);
                autostart_play = Some(i);
                // Set rather than toggled. It was a toggle, which is
                // the same thing only when the dump starts off -- and
                // `debug_overlay_on_start` is a setting, so it does not
                // always. Autostarting with that setting already on
                // turned the dump *off* and the run produced nothing,
                // which is a silent failure in the one tool whose whole
                // job is to produce a number.
                debug_stats.console_enabled = true;
            }
            None => eprintln!("[autostart] no world called \"{wanted}\""),
        }
    }

    // Dev affordance: `PRIMITIVE_ORBIT=<seed>[,<size>[,<lat>,<lon>]]` opens
    // straight onto the view from orbit of that planet (`small`, `medium`,
    // `large` or `earth`; medium if left out), with the mark at the place
    // if one is given. **For the reason every hook here has one: a phone
    // cannot be driven**, and this screen is otherwise three taps and a
    // typed name deep. With `PRIMITIVE_SHOT` it is a picture of the real
    // renderer drawing the globe, unattended. Its LAND and ANYWHERE belong
    // to no world in the list and do nothing.
    if let Ok(raw) = std::env::var("PRIMITIVE_ORBIT") {
        let parts: Vec<&str> = raw.split(',').map(str::trim).collect();
        let seed = parts.first().and_then(|s| s.parse::<u32>().ok()).unwrap_or(1337);
        let size = parts
            .get(1)
            .and_then(|s| primitive_shared::worldgen::PlanetSize::parse(s))
            .unwrap_or(primitive_shared::worldgen::PlanetSize::Medium);
        let mut orbit = ui::orbit::Orbit::new(
            usize::MAX,
            seed,
            primitive_shared::worldgen::Preset::Normal,
            primitive_shared::worldgen::Zone::Temperate,
            size,
        );
        if let (Some(lat), Some(lon)) =
            (parts.get(2).and_then(|s| s.parse::<f32>().ok()), parts.get(3).and_then(|s| s.parse::<f32>().ok()))
        {
            orbit.picked = Some((lat, lon));
            orbit.view.longitude = lon;
            orbit.view.latitude = lat.clamp(-60.0, 60.0);
            orbit.hold_still();
        }
        // `PRIMITIVE_ORBIT_SUN=<degrees>` stands the picking sun that far
        // off the eye (a day near nought, dusk past ninety), and
        // `PRIMITIVE_ORBIT_HOVER=<lat>,<lon>` holds the pointer's hexagon
        // over a place: the two things about the styles (`orbit::PlanetStyle`)
        // that otherwise only a clock and a mouse decide, and the owner
        // asked for a picture of each.
        orbit.sun = std::env::var("PRIMITIVE_ORBIT_SUN").ok().and_then(|v| v.trim().parse::<f32>().ok());
        orbit.hover_place = std::env::var("PRIMITIVE_ORBIT_HOVER").ok().and_then(|v| {
            let (lat, lon) = v.split_once(',')?;
            Some((lat.trim().parse::<f32>().ok()?, lon.trim().parse::<f32>().ok()?))
        });
        println!("[orbit] seed {seed}, {size:?}");
        menu.orbit = Some(orbit);
        menu.open(Screen::Orbit);
    }

    // Dev affordance: `PRIMITIVE_MENU=<worlds|new_world|servers|settings|credits>`
    // opens the menu on that screen instead of the main one -- with
    // `PRIMITIVE_SHOT`, the screen as the real renderer draws it over the
    // real backdrop, at the window's own size. Each is a click or two
    // deep, and a click is what an unattended run does not have.
    if let Ok(raw) = std::env::var("PRIMITIVE_MENU") {
        let screen = match raw.trim() {
            "worlds" => Some(Screen::Worlds),
            "new_world" => Some(Screen::CreatingWorld),
            "servers" => Some(Screen::Servers),
            "settings" => Some(Screen::Settings),
            "credits" => Some(Screen::Credits),
            other => {
                eprintln!("[menu] no screen called \"{other}\"");
                None
            }
        };
        if let Some(screen) = screen {
            menu.open(screen);
        }
    }

    // Dev affordance: `PRIMITIVE_AUTOCONNECT=<host:port>` joins a server
    // straight away, the way `PRIMITIVE_AUTOSTART` opens a world.
    //
    // **It exists because a phone cannot be driven.** Every other way
    // into a multiplayer session is a tap on a menu, and a tap is
    // exactly what an Android device under test does not offer: MIUI
    // refuses synthetic input outright, so "connect, place a block,
    // pull the network out, suspend the activity, come back" is a
    // sequence nobody can run more than once by hand and nobody can run
    // at all unattended. With this it is a script, and cross-play
    // becomes something that can be *measured* rather than demonstrated.
    //
    // An address rather than an index into the server list: a test
    // should say where it is going, and a list is a thing that changes
    // under it. The address is added to the list on the way past so the
    // session has a name to show and a row to come back to.
    if let Ok(address) = std::env::var("PRIMITIVE_AUTOCONNECT") {
        let address = address.trim().to_string();
        if address.is_empty() {
            eprintln!("[autoconnect] no address given");
        } else {
            let index = match menu
                .servers
                .servers
                .iter()
                .position(|entry| entry.address == address)
            {
                Some(index) => index,
                None => {
                    menu.servers.servers.push(ui::menu::ServerEntry {
                        name: format!("auto {address}"),
                        address: address.clone(),
                    });
                    menu.servers.servers.len() - 1
                }
            };
            println!("[autoconnect] joining {address}");
            menu.begin_connecting(format!("auto {address}"));
            last_attempt = Attempt::Server(index);
            let (attempt, lobby_ui) =
                spawn_connect(&runtime, address, settings.username.clone(), &keyring, None);
            pending_connect = Some(attempt);
            lobby = Some(lobby_ui);
            // For the same reason autostart does it: a run that produces
            // no numbers is a run that answered nothing.
            debug_stats.console_enabled = true;
        }
    }

    // **The name, asked once, before the main menu** (`Screen::ChoosingName`).
    // Only when the menu is where this launch is opening: a run started by
    // `PRIMITIVE_AUTOSTART`, `PRIMITIVE_AUTOCONNECT` or the IME probe is a
    // run nobody is sitting at, and a question in front of it would stop
    // every unattended measurement on a device with a fresh install.
    if settings.needs_a_name() && matches!(menu.screen, Screen::Main) && autostart_play.is_none() && ime_probe.is_none() {
        menu.begin_choosing_name();
    }

    // What the player has to work with, which is not the same list on
    // every machine. Printing the keyboard one on a phone is printing
    // instructions for hardware that is not there.
    if touch_controls {
        println!(
            "controls: left thumb to walk (push to the rim to run) |              right side: drag to look, tap to place, hold to mine |              the bar: tap to choose, slide to step, hold to eat, flick up to drop |              five buttons: JUMP, PACK, MENU, CHAT, F3"
        );
    } else {
        println!(
            "controls: WASD move | Shift sprint | Space jump | mouse look (click to grab) |              I inventory | Esc pause | hold LMB to mine | RMB place | 1-9 or wheel pick slot |              R respawn | F fog | F3 stats"
        );
    }

    app.run(move |event, elwt| {
        // Everything that has to happen exactly once on the way out,
        // whichever way the player leaves: a clean disconnect, and a
        // saved singleplayer world. `Runtime::block_on` is safe here
        // because this thread is not inside the runtime -- see `main`.
        macro_rules! quit {
            () => {{
                // **A window closed on the settings screen keeps what was
                // set on it.** Leaving the screen is the save, and closing
                // the window from it never left it: the volume or the
                // interface size just changed came back as it was.
                if settings_dirty {
                    if let Err(e) = settings.save() {
                        eprintln!("{e}");
                    }
                }
                if let Some(net) = net.as_ref() {
                    net.send(ClientMessage::Disconnect);
                }
                journal.end_session();
                if let Some(server) = local_server.take() {
                    println!("saving the world...");
                    runtime.block_on(server.stop());
                }
                // ...and one abandoned on its way up, which would
                // otherwise be cut off mid-save by the runtime going away.
                if let Some(abandoned) = stopping.take() {
                    let _ = runtime.block_on(abandoned);
                }
                elwt.exit();
                return;
            }};
        }

        /// Cancels an in-flight connection attempt.
        ///
        /// Dropping the receiver is not enough: the task behind it may
        /// still be *starting a server*, and a server nobody holds a
        /// handle to keeps running and never saves. So the receiver is
        /// handed to a task that waits for whatever comes out and shuts
        /// it down properly.
        macro_rules! abandon_pending {
            () => {{
                // A login window open for that attempt goes with it, and
                // letting go of the lobby is what tells the attempt to stop
                // waiting for an answer.
                lobby = None;
                menu.drop_server_form();
                if let Some(receiver) = pending_connect.take() {
                    let before = stopping.take();
                    stopping = Some(runtime.spawn(async move {
                        // In order: a world abandoned twice in a row is
                        // put away after the first one, not beside it.
                        if let Some(before) = before {
                            let _ = before.await;
                        }
                        if let Ok(Ok(session)) = receiver.await {
                            if let Some(server) = session.local_server {
                                server.stop().await;
                            }
                        }
                    }));
                }
            }};
        }

        macro_rules! handle_action {
            ($action:expr) => {{
                // "Retry" is not an action of its own -- it is whichever
                // attempt failed. Resolved here, before the match, so it
                // doesn't have to re-enter this macro.
                let action = match $action {
                    Action::Retry => match last_attempt {
                        Attempt::Singleplayer(index) => Action::PlayWorld(index),
                        Attempt::Server(index) => Action::Connect(index),
                        Attempt::None => Action::Back,
                    },
                    // ...and the two answers from the door are the same
                    // attempt again, with something added, resolved here
                    // for the same reason.
                    //
                    // The server asked for its own password and the player
                    // typed it: kept for this attempt, and in the keyring
                    // too if they asked.
                    Action::ConnectWithPassword { index, remember } => {
                        typed_password = Some((menu.password_input.text().to_string(), remember));
                        menu.password_input.clear();
                        Action::Connect(index)
                    }
                    // The player read both fingerprints and pressed the one
                    // button that says yes: remembered from now on.
                    Action::TrustNewKey(index) => {
                        if let Some((address, key)) = offered_key.take() {
                            keyring.trust(&address, key);
                        }
                        Action::Connect(index)
                    }
                    other => other,
                };
                match action {
                    Action::PlayWorld(index) => {
                        if pending_connect.is_none() {
                            if let Some(world) = worlds.get(index).cloned() {
                                // **A planet forms over its own load**: its
                                // overview read on a thread while the server
                                // starts and the first chunks arrive, drawn
                                // turning behind the bar (`orbit::paint_loading`),
                                // with the landing marked if it was chosen.
                                if world.scale == primitive_shared::worldgen::Scale::Planet
                                    && world.preset != primitive_shared::worldgen::Preset::Test
                                {
                                    let mut orbit = ui::orbit::Orbit::new(
                                        index,
                                        world.seed.unwrap_or(settings.singleplayer_seed),
                                        world.preset,
                                        world.zone,
                                        world.planet,
                                    );
                                    orbit.picked = world.landing.map(|(lat, lon)| (lat as f32, lon as f32));
                                    menu.orbit = Some(orbit);
                                }
                                menu.begin_connecting(world.name.clone());
                                last_attempt = Attempt::Singleplayer(index);
                                worlds.mark_played(index);
                                pending_connect =
                                    Some(spawn_singleplayer(&runtime, &settings, world, stopping.take()));
                            }
                        }
                    }

                    // **The landing, chosen from orbit, written before the
                    // world is first played** -- it is where the world is
                    // cut from the planet, so it can never change after
                    // (`WorldGen::landed_at`) -- and then the world played,
                    // as PLAY would. ANYWHERE writes nothing, and the zone's
                    // own search lands it.
                    Action::Land(index) | Action::LandAnywhere(index) => {
                        if let (Action::Land(_), Some((latitude, longitude))) =
                            (&action, menu.orbit.as_ref().and_then(|orbit| orbit.picked))
                        {
                            if let Err(e) = worlds.set_landing(index, (f64::from(latitude), f64::from(longitude))) {
                                eprintln!("could not write the world's landing: {e}");
                            }
                        }
                        if pending_connect.is_none() {
                            if let Some(world) = worlds.get(index).cloned() {
                                menu.begin_connecting(world.name.clone());
                                last_attempt = Attempt::Singleplayer(index);
                                worlds.mark_played(index);
                                pending_connect = Some(spawn_singleplayer(&runtime, &settings, world, stopping.take()));
                            }
                        }
                    }

                    Action::OpenWorlds => {
                        // **The calendar and the size, re-read.** Both
                        // change while a world is being played and the
                        // list is loaded once, at launch -- so a player
                        // who came back from a world saw the day they
                        // started it on. In place, so no row moves under
                        // the selection: see `Worlds::refresh_facts`.
                        worlds.refresh_facts();
                    }

                    // **The form opens on a name, and the die rolls
                    // another**, in the player's own alphabet: see
                    // `placenames::world_name` and the name row in
                    // `Menu::build_into`. Here because the menu does not
                    // know the language until it draws.
                    Action::NewWorld | Action::RollName => {
                        let roll = u64::from(ui::menu::random_seed()) << 32 | u64::from(ui::menu::random_seed());
                        menu.name_input.set_text(primitive_shared::placenames::world_name(roll, settings.language.tongue()));
                    }

                    Action::CreateWorld => {
                        let name = menu.name_input.text().trim().to_string();
                        // A blank box rolls a seed: see `ui::menu::random_seed`.
                        let seed = if menu.seed_input.is_empty() {
                            ui::menu::random_seed()
                        } else {
                            ui::menu::seed_from_text(menu.seed_input.text()).unwrap_or(settings.singleplayer_seed)
                        };
                        match worlds.create_at(&name, seed, menu.world_preset, menu.world_zone, menu.world_scale, menu.world_planet) {
                            Ok(index) => {
                                // ...and how often its ground moves, which
                                // is a setting of the world rather than a
                                // part of its ground (`Worlds::set_ground_events`).
                                if let Err(e) = worlds.set_grass(index, menu.world_grass) {
                                    eprintln!("could not record the new world's meadow: {e}");
                                }
                                if let Err(e) = worlds.set_ground_events(index, menu.world_events) {
                                    eprintln!("could not write the world's ground setting: {e}");
                                }
                                // ...and whether its commands work (`World::commands`).
                                if let Err(e) = worlds.set_commands(index, menu.world_commands) {
                                    eprintln!("could not write the world's commands setting: {e}");
                                }
                                menu.world_selected = index;
                                menu.screen = Screen::Worlds;
                                menu.notice = Some((format!("created {name}").into(), true));
                                // **A planet is looked at before it is
                                // landed on**: the view from orbit, its
                                // overview read on a thread of its own
                                // while the globe forms (`ui::orbit`). Any
                                // other kind of world has no globe to show
                                // and goes back to the list as it always
                                // did.
                                if menu.world_scale == primitive_shared::worldgen::Scale::Planet
                                    && menu.world_preset != primitive_shared::worldgen::Preset::Test
                                {
                                    menu.orbit = Some(ui::orbit::Orbit::new(
                                        index,
                                        seed,
                                        menu.world_preset,
                                        menu.world_zone,
                                        menu.world_planet,
                                    ));
                                    menu.open(Screen::Orbit);
                                }
                            }
                            Err(reason) => {
                                // Stay on the form: the player has just
                                // typed something and needs to see why
                                // it was refused, next to what they
                                // typed.
                                menu.notice = Some((reason.into(), false));
                            }
                        }
                    }

                    Action::AskDeleteWorld(index) => {
                        // The question names the world, so it can't be
                        // read as being about a different row.
                        if let Some(world) = worlds.get(index) {
                            menu.set_confirm_detail(world.name.clone());
                        }
                    }

                    Action::ConfirmedDeleteWorld(index) => match worlds.delete(index) {
                        Ok(name) => menu.notice = Some((format!("deleted {name}").into(), true)),
                        Err(reason) => menu.notice = Some((reason.into(), false)),
                    },

                    Action::RenameWorld(index) => {
                        // The box opens on the name the world has, the
                        // way the edit-server form opens on the entry:
                        // a rename that started from an empty field
                        // would be a retype.
                        if let Some(world) = worlds.get(index) {
                            menu.set_focused_text(&world.name.clone());
                            // ...and the switches on what the world has.
                            menu.world_commands = world.commands;
                            menu.world_pages = world.pages;
                        }
                    }

                    Action::CommitRename(index) => {
                        let name = menu.name_input.text().trim().to_string();
                        // The switch is written first and on its own: a name
                        // the rename refuses must not take the switch with it.
                        if let Err(e) = worlds.set_commands(index, menu.world_commands) {
                            eprintln!("could not write the world's commands setting: {e}");
                        }
                        if let Err(e) = worlds.set_pages(index, menu.world_pages) {
                            eprintln!("could not write the world's pages setting: {e}");
                        }
                        match worlds.rename(index, &name) {
                            Ok(name) => {
                                menu.world_selected = index;
                                menu.notice = Some((format!("renamed to {name}").into(), true));
                            }
                            Err(reason) => {
                                // Back onto the form: the player has
                                // just typed something and needs to see
                                // why it was refused, beside what they
                                // typed.
                                menu.open(Screen::RenamingWorld(index));
                                menu.notice = Some((reason.into(), false));
                            }
                        }
                    }

                    Action::CopyWorld(index) => {
                        // The copy's name is the original's with a word
                        // after it, in the player's own language --
                        // `Worlds::copy` then finds it a folder that
                        // does not collide.
                        let name = worlds.get(index).map(|world| {
                            format!(
                                "{}{}",
                                world.name,
                                settings.language.text(ui::lang::Msg::CopySuffix)
                            )
                        });
                        if let Some(name) = name {
                            match worlds.copy(index, &name) {
                                Ok(at) => {
                                    menu.world_selected = at;
                                    menu.notice = Some((format!("copied to {name}").into(), true));
                                }
                                Err(reason) => menu.notice = Some((reason.into(), false)),
                            }
                        }
                    }

                    Action::EditUsername => menu.begin_username_edit(settings.username.clone()),

                    Action::CommitUsername => {
                        let typed = menu.name_input.text().trim();
                        if !typed.is_empty() {
                            settings.username = typed.to_string();
                            settings.username_chosen = true;
                            settings.sanitize();
                            settings_dirty = true;
                        }
                    }

                    Action::CommitName => {
                        let typed = menu.name_input.text().trim();
                        if !typed.is_empty() {
                            settings.username = typed.to_string();
                        }
                        settings.username_chosen = true;
                        settings.sanitize();
                        // Written now rather than on leaving a settings
                        // screen, which is when the rest are: this screen
                        // is not one, and a player who names themselves
                        // and quits from the main menu has to be asked
                        // nothing the next time.
                        if let Err(e) = settings.save() {
                            eprintln!("{e}");
                            menu.notice = Some((e.into(), false));
                        }
                    }

                    Action::Tweak(setting, delta) => {
                        setting.step(&mut settings, delta);
                        settings_dirty = true;
                        apply_settings(
                            &settings,
                            &mut graphics,
                            &mut camera,
                            &mut chunks,
                            &mut render_distance,
                            server_view_distance,
                        );
                    }
                    Action::ResetKeys => {
                        settings.keybinds.reset();
                        settings_dirty = true;
                    }
                    // Handled entirely inside the menu: it only sets the
                    // "listening" state, and the keypress that follows is
                    // caught above.
                    Action::OpenControls | Action::RebindKey(_) => {}
                    Action::Connect(index) => {
                        if pending_connect.is_none() {
                            if let Some(entry) = menu.servers.servers.get(index).cloned() {
                                menu.begin_connecting(entry.name.clone());
                                last_attempt = Attempt::Server(index);
                                // A password typed on the asking screen is
                                // for that one attempt; a plain CONNECT
                                // uses whatever the keyring holds.
                                let typed = typed_password.as_ref().map(|(password, _)| password.clone());
                                let (attempt, lobby_ui) = spawn_connect(
                                    &runtime,
                                    entry.address,
                                    settings.username.clone(),
                                    &keyring,
                                    typed,
                                );
                                pending_connect = Some(attempt);
                                lobby = Some(lobby_ui);
                            }
                        }
                    }
                    // The add/edit form was saved: the password box goes to
                    // the keyring under the entry's address, never into
                    // `servers.toml`. Empty forgets it.
                    Action::Save => {
                        if let Some(entry) = menu.servers.servers.get(menu.selected) {
                            keyring.set_password(&entry.address, menu.password_input.text());
                        }
                        menu.password_input.clear();
                    }
                    Action::Edit(index) => {
                        if let Some(entry) = menu.servers.servers.get(index) {
                            menu.password_input.set_text(keyring.password(&entry.address));
                        }
                    }
                    Action::Cancel => {
                        typed_password = None;
                        menu.password_input.clear();
                        abandon_pending!()
                    }
                    Action::Back => {
                        // A name typed into the settings and not
                        // committed with a key. See
                        // `Menu::take_typed_username`: pressing Enter
                        // used to be the only way a username was ever
                        // stored, which on a phone meant it never was.
                        if let Some(typed) = menu.take_typed_username() {
                            let typed = typed.trim();
                            if !typed.is_empty() && typed != settings.username {
                                settings.username = typed.to_string();
                                settings.sanitize();
                                settings_dirty = true;
                            }
                        }
                        // Leaving the settings screen is the save. There
                        // is no separate button to forget to press.
                        if settings_dirty {
                            settings_dirty = false;
                            // The CONSOLE row takes effect as the screen
                            // is left, as every other row is stored then.
                            platform::console::show(settings.console);
                            match settings.save() {
                                Ok(()) => println!("settings saved"),
                                Err(e) => {
                                    eprintln!("{e}");
                                    menu.notice = Some((e.into(), false));
                                }
                            }
                        }
                        abandon_pending!()
                    }
                    Action::OpenExtensions => {
                        // The menu has already set itself to "waiting";
                        // the socket is here. Nothing is sent when the
                        // answer is already in hand, so re-opening the
                        // screen costs no traffic -- see
                        // `Menu::extensions_awaited`.
                        if menu.extensions_awaited() {
                            if let Some(handle) = net.as_ref() {
                                handle.send(ClientMessage::RequestExtensions);
                            }
                        }
                    }
                    // **The world opened to the network**, at the port a
                    // server listens on by default, and any free one if that
                    // is taken (a second game on the same machine). Bound
                    // here on the runtime, which is a moment: the answer is
                    // on the screen before the next frame.
                    Action::OpenToNetwork => {
                        if let Some(server) = local_server.as_mut() {
                            let opened = runtime.block_on(async {
                                match server.open_to_network(HOSTING_PORT).await {
                                    Ok(address) => Ok(address),
                                    Err(_) => server.open_to_network(0).await,
                                }
                            });
                            let language = settings.language;
                            match opened {
                                Ok(address) => {
                                    let at = hosting_address(address.port());
                                    menu.notice =
                                        Some((format!("{} {at}", language.text(ui::lang::Msg::OpenNotice)).into(), true));
                                    menu.hosting = ui::menu::Hosting::Open(at);
                                }
                                Err(e) => {
                                    menu.notice =
                                        Some((format!("{} {e}", language.text(ui::lang::Msg::OpenFailed)).into(), false));
                                }
                            }
                        }
                    }
                    Action::Resume => {
                        paused = false;
                        // Not while the death screen is up: it has its
                        // own buttons, and they need the pointer.
                        if !death.is_open() {
                            grab_cursor(&window, &mut input);
                        }
                    }
                    Action::LeaveWorld => {
                        // The list described *that* server. Kept across
                        // the leave it would be shown again on the next
                        // one, correct-looking and wrong, until an
                        // answer happened to arrive.
                        menu.forget_extensions();
                        if let Some(handle) = net.take() {
                            handle.send(ClientMessage::Disconnect);
                        }
                        if let Some(server) = local_server.take() {
                            println!("saving the world...");
                            runtime.block_on(server.stop());
                        }
                        // The map goes to disk with the world, and
                        // everything the journal knew about it is
                        // forgotten before another one opens.
                        journal.end_session();
                        paused = false;
                        release_cursor(&window, &mut input);
                        menu.open(Screen::Main);
                    }
                    Action::Quit => quit!(),
                    // **A tap on a text box is a request for a
                    // keyboard, even when it is the box that already
                    // had the focus.** The player's way out of a soft
                    // keyboard is the back gesture, which the game
                    // never hears about -- and it is the gesture they
                    // have to make to reach the buttons under it. So
                    // "the focus did not move" is not the same as
                    // "nothing to ask for", and treating it as such was
                    // a form that could be typed into exactly once.
                    //
                    // Forgetting rather than raising it here, so that
                    // the one place that decides what the keyboard is
                    // doing stays the one place: `ui::ime` re-reads the
                    // field on the next frame and seeds the editor with
                    // it as well, which is the other half of a tap.
                    Action::Focus(_) => ime.forget(),
                    // Everything else is pure menu navigation, already
                    // carried out by `Menu::apply`.
                    _ => {}
                }
            }};
        }

        // A finger, turned into whatever a hand would have done, so that
        // the match below has one path for placing a block and not two.
        // See `frame::events::touch_to_event`, which is where the whole
        // of that translation lives and why it is a translation rather
        // than a second set of controls.
        let event = match event {
            platform::Event::Touch { id, phase, x, y } => {
                match frame::events::touch_to_event(
                    id,
                    phase,
                    x,
                    y,
                    net.as_ref(),
                    paused,
                    &graphics,
                    &window,
                    &audio,
                    &settings.keybinds,
                    touch_controls,
                    touch_layout,
                    &player,
                    &camera,
                    &body,
                    &mut input,
                    &mut menu,
                    &mut chat,
                    &mut journal,
                    &mut death,
                    &mut chest_screen,
                    &mut station_screen,
                    &mut inventory_screen,
                    &mut pointer,
                    &mut touch,
                    &mut bar_gestures,
                    &mut give_up_button,
                    &mut thumb_quick,
                    &mut debug_stats,
                ) {
                    Some(event) => event,
                    // The finger was spoken for -- by the journal, the
                    // chat box, the bar or a control on the glass --
                    // and there is nothing left of it to fall through
                    // the match below.
                    None => return,
                }
            }
            other => other,
        };

        // Written in the game's own events, never the backend's --
        // the translation happened at the door, in `App::run`.
        match event {
            platform::Event::CloseRequested => quit!(),

            platform::Event::Resized(new_size) => {
                graphics.resize(new_size);
                camera.aspect = graphics.aspect();
                ui::widgets::publish_display(window.scale_factor(), graphics.size.height);
                // **What the controls come to in millimetres, once, on
                // the platform where a thumb is the only pointer.**
                //
                // Here rather than at startup because on Android there
                // is no window when the game starts: the activity hands
                // a surface over later, and the size before that is a
                // placeholder. The first real `Resized` is the first
                // moment this can be true.
                //
                // Printed rather than enforced -- see
                // `touch::dp_report` for why a fraction of a screen is
                // not a size, and why turning the layout onto dp is a
                // decision rather than a fix.
                if window.is_touch_primary() && !touch_sizes_reported {
                    touch_sizes_reported = true;
                    let placed = platform::touch::Layout::for_size(
                        graphics.size,
                        settings.touch_layout,
                        graphics.ui_scale(),
                        false,
                    );
                    for line in platform::touch::dp_report(&placed, window.scale_factor()) {
                        println!("{line}");
                    }
                    println!("{}", ui::hud::phone_sizes_line(graphics.aspect(), graphics.ui_scale()));
                }
            }

            platform::Event::CursorMoved { x, y } => {
                    // Only meaningful when something is up that wants a
                    // pointer: during play the cursor is grabbed and
                    // motion arrives as raw deltas instead.
                    let size = graphics.size;
                    // Undivided -- see the touch path above.
                    let at = widgets::cursor_to_ui(
                        (x as f64, y as f64),
                        (size.width, size.height),
                        1.0,
                    );
                    last_cursor = Some(at);
                    place_cursor(
                        Some(at),
                        net.is_none() || paused,
                        widgets::Layout::for_screen(graphics.aspect(), graphics.ui_scale()),
                        &mut menu,
                        &mut chest_screen,
                        &mut station_screen,
                        &mut inventory_screen,
                    );
                    if journal.is_open() {
                        journal.set_cursor(Some(at), graphics.aspect(), player_mark(player.position.as_vec3(), camera.yaw));
                    }
                }

            platform::Event::CursorLeft => menu.set_cursor(None),

            // Every rule about what a key is allowed to mean lives in
            // `frame::events::on_key`; what is left here is the one
            // thing it cannot do, which is carry out a menu action --
            // leaving a world stops a server and quitting ends the
            // loop, and both of those are this closure's.
            platform::Event::Keyboard { key, text, pressed, repeat } => {
                if let Some(action) = frame::events::on_key(
                    key,
                    text,
                    pressed,
                    repeat,
                    net.as_ref(),
                    &window,
                    &audio,
                    &inventory,
                    &body,
                    forced_look.as_ref(),
                    &mut settings,
                    &mut settings_dirty,
                    &mut paused,
                    &mut held_shift,
                    &mut held_ctrl,
                    &mut hud_hidden,
                    &mut input,
                    &mut menu,
                    &mut chat,
                    &mut console,
                    &mut journal,
                    &mut death,
                    &mut chest_screen,
                    &mut station_screen,
                    &mut inventory_screen,
                    &mut meal,
                    &mut hand,
                    &mut debug_stats,
                ) {
                    handle_action! { action }
                }
            }

            // The developer console, open, has the wheel for its page and
            // every click: a click on a candidate under its line takes it,
            // and no click reaches the world under the panel -- the cursor
            // is loose, and a loose cursor's click in the world is a blow
            // nobody meant.
            platform::Event::MouseWheel { lines } if console.is_open() => {
                console.scroll_by((lines.signum() * 3.0) as i32);
            }
            platform::Event::MouseButton { button, pressed } if console.is_open() => {
                if let (platform::MouseButton::Left, true, Some(at)) = (button, pressed, last_cursor) {
                    let layout = widgets::Layout::for_screen(graphics.aspect(), graphics.ui_scale());
                    if let Some(console::draw::Clicked::Candidate(index)) = console::draw::clicked(&console, layout, at) {
                        console.pick(index);
                    }
                }
            }
            platform::Event::MouseWheel { lines } => frame::events::on_wheel(
                lines,
                net.as_ref(),
                paused,
                &graphics,
                &player,
                &camera,
                &mut input,
                &mut menu,
                &mut chat,
                &mut journal,
                &mut inventory_screen,
            ),

            // Who gets a click, and what it means where it lands, is all
            // in `frame::events::on_mouse_button` -- including the whole
            // of the right button in the world, which the scenarios play
            // through the same code (see `frame::interact`).
            platform::Event::MouseButton { button, pressed } => {
                if let Some(action) = frame::events::on_mouse_button(
                    button,
                    pressed,
                    net.as_ref(),
                    paused,
                    traced,
                    thumb_quick,
                    held_ctrl,
                    touch_controls,
                    last_cursor,
                    &window,
                    &audio,
                    &graphics,
                    &settings,
                    &player,
                    &camera,
                    &body,
                    &inventory,
                    &remote_players,
                    &entities,
                    &mut chunks,
                    &mut light,
                    &mut arrivals,
                    &mut urgent,
                    &mut dirty_set,
                    &mut chunk_versions,
                    &mut input,
                    &mut menu,
                    &mut ime,
                    &mut chat,
                    &mut journal,
                    &mut death,
                    &mut chest_screen,
                    &mut station_screen,
                    &mut inventory_screen,
                    &mut mining,
                    &mut hand,
                    &mut cut,
                    &mut meal,
                    &mut notice,
                    &mut debug_stats,
                ) {
                    handle_action! { action }
                }
            }

            platform::Event::RedrawRequested => {
                    // Nothing to draw into. An Android activity that
                    // has been backgrounded is here until it is
                    // resumed; a desktop never is. Skipped rather than
                    // attempted, because `acquire` against a dead
                    // surface fails once per frame and says so once per
                    // frame.
                    if !graphics.surface_ready() {
                        return;
                    }
                    // `fps_cap` (the developer console): a floor under the
                    // frame, slept off here at the top, before anything of
                    // this frame is read -- the same place the wait for the
                    // card is, and for the same reason (`GraphicsState::acquire`).
                    if let Some(floor) = frame_floor {
                        let since = floor_at.elapsed();
                        if since < floor {
                            std::thread::sleep(floor - since);
                        }
                    }
                    floor_at = Instant::now();
                    // The server ended the session last frame. Close it
                    // down and put the reason on screen, rather than
                    // leaving a frozen world or closing the game.
                    if let Some(reason) = end_session.take() {
                        net = None;
                        if let Some(server) = local_server.take() {
                            runtime.block_on(server.stop());
                        }
                        journal.end_session();
                        // The world's geometry belongs to the session.
                        // The renderer owns it now, so leaving has to
                        // say so explicitly -- otherwise the menu would
                        // be drawn over the terrain of the world that
                        // just ended, and its space would stay held in
                        // the arena until the next world reclaimed it.
                        graphics.clear_chunk_meshes();
                        paused = false;
                        chat.close();
                        release_cursor(&window, &mut input);
                        // A server's window belonged to the session.
                        menu.drop_server_form();
                        let _ = menu.take_form_events();
                        menu.open(Screen::Main);
                        menu.fail(reason);
                        // **A session that ended because the game was not
                        // running is joined again, once, by itself.** A
                        // real server times out a client that froze while
                        // it ran -- a phone in a pocket, a laptop asleep --
                        // and it is right to (see `PAUSE_GAP` on the
                        // server). What the player did was put the game
                        // down, and what they should come back to is the
                        // game, not a failure screen they have to press
                        // RETRY on. Once: a server that refuses again is
                        // saying something, and the screen says what.
                        if woke_at.take().is_some_and(|at| at.elapsed() < WOKE_RECONNECT_WINDOW) {
                            println!("the session ended right after the game woke; joining again");
                            handle_action!(Action::Retry);
                        }
                    }

                    if let Some(index) = autostart_play.take() {
                        handle_action!(Action::PlayWorld(index));
                    }

                    // **`PRIMITIVE_LEAVE_AFTER=<seconds>` presses LEAVE
                    // WORLD once the world has stood that long** -- the
                    // pause menu's own action, not a copy of it. See
                    // `leave_after` for the bug it was written to catch.
                    // `PRIMITIVE_PACK`: the pack, opened on its page the
                    // way the Inventory key opens it -- and **held open
                    // for the next half minute**, then let go. A stray
                    // Escape from the terminal the run was launched from
                    // lands whenever the window takes focus, and it either
                    // shut the pack or paused the world over it: the first
                    // two runs photographed a pause menu and a pack with
                    // the pause menu on it (`forced_look` in
                    // `frame::events` is the same trouble, solved there by
                    // ignoring Escape for the whole run).
                    if let (Some(tab), Some(since)) = (open_pack, world_ready_since) {
                        let held = since.elapsed().as_secs_f32();
                        if net.is_some() && held >= 2.0 {
                            if paused {
                                handle_action!(Action::Resume);
                            }
                            if !inventory_screen.open {
                                chat.close();
                                inventory_screen.open_at(Some((0.0, 0.0)));
                                inventory_screen.set_tab(tab);
                                println!("[pack] open on {tab:?}");
                            }
                            if held >= 32.0 {
                                open_pack = None;
                            }
                        }
                    }

                    if let (Some(hook), Some(since)) = (map_hook, world_ready_since) {
                        if net.is_some() && since.elapsed().as_secs_f32() >= 2.0 {
                            if paused {
                                handle_action!(Action::Resume);
                            }
                            let mark = player_mark(player.position.as_vec3(), camera.yaw);
                            let aspect = graphics.aspect();
                            let page = if hook == MapHook::Book { ui::journal::Tab::Recipes } else { ui::journal::Tab::Map };
                            if journal.page() != Some(page) {
                                chat.close();
                                journal.set_carries_map(true);
                                // `PRIMITIVE_MAP_WALKED=1`: every surveyed
                                // chunk counted as walked, so the page has
                                // land to draw (`ExploredMap::pretend_walked`).
                                if std::env::var_os("PRIMITIVE_MAP_WALKED").is_some() {
                                    journal.explored.pretend_walked(Vec::new());
                                }
                                if journal.toggle(page) {
                                    release_cursor(&window, &mut input);
                                    input.release_all();
                                    println!("[map] open, {} chunks surveyed", journal.explored.surveyed());
                                }
                                map_drag_from = None;
                            } else if hook == MapHook::Zoom {
                                let body = ui::journal::body_rect(aspect);
                                let started = *map_drag_from.get_or_insert_with(Instant::now);
                                let notch = (started.elapsed().as_secs_f32() / 0.6) as u64;
                                if map_zoom_notches != notch {
                                    map_zoom_notches = notch;
                                    journal.set_cursor(Some((body.centre_x(), body.centre_y())), aspect, mark);
                                    journal.wheel(if notch % 8 < 4 { 1.0 } else { -1.0 }, aspect, mark);
                                }
                            } else if hook == MapHook::Drag {
                                // Straight across and back, a third of the
                                // page each way every two seconds: steady
                                // enough that every frame moves the land.
                                let body = ui::journal::body_rect(aspect);
                                let (mid, reach) = (body.centre_x(), body.width() / 6.0);
                                let started = *map_drag_from.get_or_insert_with(|| {
                                    journal.set_cursor(Some((mid, body.centre_y())), aspect, mark);
                                    let _ = journal.press(aspect, mark);
                                    Instant::now()
                                });
                                let phase = (started.elapsed().as_secs_f32() / 2.0).fract();
                                let along = if phase < 0.5 { phase * 4.0 - 1.0 } else { 3.0 - phase * 4.0 };
                                journal.set_cursor(Some((mid + along * reach, body.centre_y())), aspect, mark);
                            }
                        }
                    }

                    if let (Some(seconds), Some(since)) = (leave_after, world_ready_since) {
                        if net.is_some() && since.elapsed().as_secs_f32() >= seconds {
                            println!("[leave] leaving the world");
                            let leaving = Instant::now();
                            world_ready_since = None;
                            handle_action!(Action::LeaveWorld);
                            println!("[leave] back at the menu in {} ms", leaving.elapsed().as_millis());
                            // With `PRIMITIVE_BENCH` the run is over: the
                            // menu bench never starts after an attempt, so
                            // a scripted leave would otherwise sit on the
                            // menu until somebody killed it.
                            if bench_seconds.is_some() {
                                elwt.exit();
                                return;
                            }
                        }
                    }

                    // ---- the developer console: its scripts' turn ----
                    //
                    // Every frame, the menu's as well as the world's, so an
                    // `autoexec` runs before the first world and a `wait`
                    // counts the frames a player sees. Nothing at all while
                    // its row is off: a console that is switched off has no
                    // binds and no scripts either.
                    let console_dt = console_step_at.elapsed().as_secs_f32().min(0.25);
                    console_step_at = Instant::now();
                    if settings.dev_console && console::available() {
                        if !autoexec_done {
                            autoexec_done = true;
                            console::commands::autoexec(&mut console, std::path::Path::new(console::commands::CFG_DIR));
                        }
                        let mut game = frame::console::InTheGame {
                            settings: &mut settings,
                            graphics: &mut graphics,
                            camera: &mut camera,
                            chunks: &mut chunks,
                            light: &light,
                            render_distance: &mut render_distance,
                            server_view_distance,
                            net: net.as_ref(),
                            debug_stats: &mut debug_stats,
                            audio: &audio,
                            frame_floor: &mut frame_floor,
                        };
                        console::commands::step(&mut console, &mut game, console_dt);
                    } else if console.is_open() {
                        console.close();
                    }

                    // ---- a server's windows, on either side of `Welcome` ----
                    //
                    // Before the world they come through the lobby of the
                    // attempt in progress; in it, through `drain_network`.
                    // Either way they end up on the menu, and its answers
                    // go back the way the window came.
                    if let Some(lobby_ui) = lobby.as_mut() {
                        while let Ok(message) = lobby_ui.from_server.try_recv() {
                            menu.receive_form(&message);
                        }
                    }
                    for message in menu.take_form_outbox() {
                        if let Some(lobby_ui) = lobby.as_ref() {
                            let _ = lobby_ui.to_server.send(message);
                        } else if let Some(handle) = net.as_ref() {
                            handle.send(message);
                        }
                    }
                    // A window over a world holds it the way the pause
                    // screen does -- the pointer is the window's -- and lets
                    // it go when it closes.
                    for event in menu.take_form_events() {
                        if net.is_none() {
                            continue;
                        }
                        match event {
                            ui::menu::FormEvent::Opened => {
                                menu.form_over_world();
                                paused = true;
                                release_cursor(&window, &mut input);
                            }
                            ui::menu::FormEvent::Closed => {
                                if paused && menu.screen == Screen::Paused {
                                    handle_action!(Action::Resume);
                                }
                            }
                        }
                    }

                    // The controls on the glass, kept in step with the
                    // editor while it is open and with the settings while
                    // it is shut.
                    //
                    // **Outside the `net.is_none()` block below, and that
                    // is the whole of a bug a player reported as
                    // "настройки управления ни на что не влияют".** The
                    // pause menu is a menu over a world -- `net` is very
                    // much `Some` -- so in there the editor was never told
                    // the size of the glass, never had what it held copied
                    // into the settings, and never had the game's own
                    // controls rebuilt from it. Everything a player did on
                    // that screen was thrown away when they left it, and
                    // the route through the pause menu is the only one
                    // they have while they are in a world.
                    frame::menu_frame::arrangement(
                        frame::menu_frame::menu_is_up(net.is_some(), paused),
                        graphics.size,
                        graphics.ui_scale(),
                        &mut settings,
                        &mut menu,
                        &mut touch,
                        &mut touch_layout,
                        &mut arrangement_unsaved,
                    );

                    // --- menus ---
                    if net.is_none() {
                        let now = Instant::now();
                        let menu_dt = (now - last_menu_frame).as_secs_f32().min(0.25);
                        menu.tick(menu_dt);
                        last_menu_frame = now;

                        // The menus have music and nothing else -- there
                        // is no body to make footsteps and no world to
                        // rain on. Volumes are pushed every frame rather
                        // than on change: three atomic stores against
                        // one more thing to remember to do whenever a
                        // settings row moves.
                        audio.set_volumes(settings.master_volume, settings.music_volume);
                        soundscape.update(
                            &audio,
                            &audio::soundscape::Frame {
                                dt: menu_dt,
                                player: &player,
                                camera: &camera,
                                chunks: &chunks,
                                sky: &sky,
                                weather,
                                snowing: false,
                                health_fraction: 1.0,
                                in_world: false,
                                digging: None,
                                swinging: false,
                                held: None,
                                landed: false,
                            },
                        );

                        // Has the connection attempt finished?
                        if let Some(receiver) = pending_connect.as_mut() {
                            match receiver.try_recv() {
                                Ok(Ok(session)) => {
                                    pending_connect = None;
                                    // ---- the door, remembered ----
                                    // The login window, if there was one,
                                    // is over: the world is the answer.
                                    lobby = None;
                                    menu.drop_server_form();
                                    let _ = menu.take_form_events();
                                    if let Attempt::Server(index) = last_attempt {
                                        if let Some(entry) = menu.servers.servers.get(index).cloned() {
                                            // The key it showed, from now on
                                            // (a no-op when it is the one
                                            // already remembered).
                                            keyring.trust(&entry.address, session.connection.server_key);
                                            if let Some(key) = &session.connection.device_key {
                                                keyring.set_device_key(&entry.address, &settings.username, key);
                                            }
                                            if let Some((password, true)) = &typed_password {
                                                keyring.set_password(&entry.address, password);
                                            }
                                        }
                                    }
                                    typed_password = None;
                                    let welcome = session.connection.welcome.clone();
                                    println!(
                                        "connected to \"{}\" as player {} ({} Hz tick, server view distance {})",
                                        welcome.server_name,
                                        welcome.your_id,
                                        welcome.tick_rate_hz,
                                        welcome.server_view_distance,
                                    );

                                    // Reset every scrap of session state:
                                    // a second connection must not
                                    // inherit the first world's chunks,
                                    // light or player position.
                                    server_view_distance =
                                        welcome.server_view_distance.max(1);
                                    render_distance = settings
                                        .render_distance_chunks
                                        .min(welcome.server_view_distance.max(1));
                                    chunks = ChunkManager::new(render_distance);
                                    light = LightMap::new();
                                    // Takes the menu's own patch of
                                    // world with it, which is the whole
                                    // reason this call is here rather
                                    // than only where a session ends.
                                    graphics.clear_chunk_meshes();
                                    menu_scene = None;
                                    menu_scene_asked_for = None;
                                    dirty.clear();
                                    urgent.clear();
                                    dirty_set.clear();
                                    arrivals.clear();
                                    chunk_versions.clear();
                                    chunk_lod.clear();
                                    lod_scanned_from = None;
                                    remote_players = RemotePlayers::default();
                                    entities = entities::Entities::default();
                                    // How long a server tick is, which is
                                    // what animals and other players are
                                    // played back in -- see
                                    // `Entities::apply_snapshot`. **After the
                                    // reset, not before it**: it was set a few
                                    // lines up and thrown away with the old
                                    // `Entities`, so a server ticking at any
                                    // rate but twenty had its animals eased as
                                    // though it ticked at twenty.
                                    entities.set_tick_rate(welcome.tick_rate_hz);
                                    remote_players.set_tick_rate(welcome.tick_rate_hz);
                                    my_id = welcome.your_id;
                                    world_seed = welcome.world_seed;
                                    // The preset as well as the seed:
                                    // the two together are the world,
                                    // and a client that took only the
                                    // seed would tint the test world
                                    // from noise the server never read.
                                    // ...and the zone: the same seed laid in
                                    // the tropics is another planet's worth
                                    // of climate.
                                    // ...and the scale, or an old world's
                                    // provinces are tinted from a planet
                                    // its server never drew.
                                    // ...and the planet's size, or the client's
                                    // copy of the lap is another planet's.
                                    // ...and where it was landed from
                                    // orbit, or the client's world is cut
                                    // from another place on the planet.
                                    //
                                    // **Built once, on this thread, and
                                    // cloned for the mesher.** It was built
                                    // twice, and each build of an
                                    // Earth-sized planet made the zone's
                                    // coast search before the landing threw
                                    // it away -- the window stopped
                                    // answering for as long as both took.
                                    // And built from the cut the server
                                    // found (`Welcome::origin`), so this
                                    // thread searches for nothing at all;
                                    // see `WorldGen::as_welcomed`.
                                    worldgen = primitive_shared::worldgen::WorldGen::as_welcomed(
                                        world_seed,
                                        welcome.preset,
                                        welcome.zone,
                                        welcome.scale,
                                        welcome.planet.unwrap_or_default(),
                                        welcome.landing,
                                        welcome.origin,
                                    );
                                    // The mesher colours foliage from
                                    // the same generator, so it has to
                                    // learn the new seed before the
                                    // first chunk of the new world is
                                    // submitted -- a chunk meshed with
                                    // the old one would wear another
                                    // world's climate until something
                                    // happened to dirty it.
                                    mesher.set_world(worldgen.clone());
                                    // ...and how thick its meadow grows,
                                    // which is the world's and not the
                                    // player's (`Mesher::set_meadow`).
                                    mesher.set_meadow(meadow_override().unwrap_or(welcome.grass));
                                    // ...and the sky over it is this seed's
                                    // (`engine::stars`), or every world
                                    // would share the first one's stars.
                                    graphics.set_star_seed(world_seed);
                                    sky = Sky::new(welcome.time_of_day, welcome.day_length_seconds);
                                    sky.on_welcome(welcome.time_of_day, welcome.world_days, welcome.clock_jumps);
                                    player = Player::new(
                                        glam::DVec3::new(welcome.spawn.0, welcome.spawn.1, welcome.spawn.2),
                                        settings.move_speed,
                                    );
                                    // The Rust mods' chain over the body's step,
                                    // if any mod wraps it (`rustmod::player_step`).
                                    player.chain = rustmod::process_hooks().step_chain();
                                    camera = Camera::new(player.eye_position(), graphics.aspect());
                                    camera.fov_y_radians = settings.fov_degrees.to_radians();
                                    // **On the test world's plaza, facing
                                    // the horses** (`showcase::spawn_yaw`):
                                    // the first thing that world is for is
                                    // the first thing seen. Only on the
                                    // plaza -- a player who comes back
                                    // somewhere else is turned the way any
                                    // world turns them.
                                    if welcome.preset == primitive_shared::worldgen::Preset::Test {
                                        let (sx, sz) = primitive_shared::showcase::spawn_column();
                                        let off = (welcome.spawn.0 - (f64::from(sx) + 0.5)).hypot(welcome.spawn.2 - (f64::from(sz) + 0.5));
                                        if off < 2.0 {
                                            camera.yaw = primitive_shared::showcase::spawn_yaw();
                                        }
                                    }
                                    world_ready = false;
                                    sequence = 0;
                                    last_sent_transform = None;
                                    last_frame = Instant::now();
                                    // A new session has not been away from
                                    // anything: no hold, no reconnect.
                                    last_world_frame = last_frame;
                                    woke_at = None;
                                    paused = false;
                                    input.release_all();
                                    // Survival state belongs to the
                                    // session, not to the process. The
                                    // server sends the real health with
                                    // the handshake; these values only
                                    // cover the frames before it lands,
                                    // and carrying the last world's
                                    // inventory into a new one would be
                                    // a duplication bug.
                                    inventory = Inventory::new();
                                    inventory_screen.close();
                                    mining.reset();
                                    stamina.reset();
                                    arms.reset();
                                    reported_slot = usize::MAX;
                                    health = survival_defaults::MAX;
                                    max_health = survival_defaults::MAX;
                                    recent_health = survival_defaults::MAX;
                                    death.reset();
                                    was_dead = false;
                                    // **...and everything the server only
                                    // mentions when it changes.** Asleep,
                                    // posture and breath are sent on change
                                    // against what *that* server last said,
                                    // and a fresh player on a fresh server
                                    // has said nothing -- so the new world
                                    // never corrected what the old one left
                                    // here. Lying in a bed and leaving
                                    // through the pause menu opened the next
                                    // world asleep: frozen, the camera on a
                                    // pillow that was not there, with no
                                    // message ever coming to wake it. A
                                    // connection lost at a chest opened the
                                    // next world with that chest on screen,
                                    // taking clicks for a container this
                                    // server never opened; and a breath bar
                                    // left half empty under water stayed on
                                    // the HUD, because full breath is the
                                    // one reading nobody sends.
                                    chest_screen = chest_screen::ChestScreen::new();
                                    // A new screen, the same glass.
                                    chest_screen.set_touch(touch_controls);
                                    chest_was_open = false;
                                    sleep = logic::posture::Sleep::default();
                                    resting = logic::posture::Resting::Standing;
                                    rising = logic::posture::Rising::default();
                                    looked_along_bed = false;
                                    breath = 1.0;
                                    // ...and the body, the ground under it
                                    // most of all. `Downed` is sent on change
                                    // too, so a body that collapsed in one
                                    // world and left (the profile keeps it
                                    // down there, `Profile::downed`) opened
                                    // the next world still crawling -- eye
                                    // at the grass, hands refused -- with no
                                    // message ever coming to stand it up.
                                    // That world's server sends its own
                                    // reading if this body is down in it.
                                    body = ui::hud::BodyGauges::default();
                                    equipment = primitive_shared::inventory::Equipment::new();
                                    notice = None;

                                    // Where this world's map is kept: beside
                                    // a singleplayer world, and under the
                                    // address, seed and name for a server
                                    // -- see `logic::map::cache_for_server`
                                    // for why all three.
                                    let map_cache = match last_attempt {
                                        Attempt::Singleplayer(index) => worlds
                                            .get(index)
                                            .map(|world| logic::map::cache_for_world(&world.directory)),
                                        Attempt::Server(index) => menu.servers.servers.get(index).map(|entry| {
                                            logic::map::cache_for_server(
                                                &entry.address,
                                                session.connection.welcome.world_seed,
                                                &settings.username,
                                            )
                                        }),
                                        Attempt::None => None,
                                    };
                                    journal.begin_session(map_cache);
                                    // ...and which pages of the book this
                                    // world keeps: its own choice in
                                    // singleplayer, all of them on a server
                                    // (`journal::Pages`). The pack's RECIPES
                                    // and the glass's follow the journal.
                                    let pages = match last_attempt {
                                        Attempt::Singleplayer(index) => worlds.get(index).map(|world| world.pages).unwrap_or_default(),
                                        Attempt::Server(_) | Attempt::None => ui::journal::Pages::default(),
                                    };
                                    journal.set_pages(pages);
                                    // ...and whether its pause screen offers to
                                    // open it to the network: a world this
                                    // game runs, and not a server somebody
                                    // else does.
                                    menu.hosting = match last_attempt {
                                        Attempt::Singleplayer(_) => ui::menu::Hosting::Closed,
                                        Attempt::Server(_) | Attempt::None => ui::menu::Hosting::NotHere,
                                    };
                                    inventory_screen.no_book = !pages.recipes;
                                    // The map closes round the planet as the
                                    // world does: see `ExploredMap::wrap`.
                                    journal.explored.set_wrap(worldgen.wrap());
                                    local_server = session.local_server;
                                    let mut handle = session.connection.handle;
                                    // Where the date line is, from the generator
                                    // just built: see `NetworkHandle::wrap`.
                                    handle.wrap = worldgen.wrap();
                                    // Asked once at the door as well as at every
                                    // journal and F3: a panel switched on from
                                    // the settings shows its position lines to
                                    // the host of a world without a key being
                                    // pressed (`ui::debug::may_know_position`).
                                    ask_if_operator(Some(&handle));
                                    // The Rust mods' frame and channels ride on
                                    // the socket they are about (`rustmod`).
                                    handle.mods = std::sync::Arc::clone(rustmod::process_hooks());
                                    net = Some(handle);
                                    grab_cursor(&window, &mut input);
                                }
                                Ok(Err(failure)) => {
                                    pending_connect = None;
                                    lobby = None;
                                    menu.drop_server_form();
                                    let _ = menu.take_form_events();
                                    eprintln!("connection failed: {failure:?}");
                                    let entry = match last_attempt {
                                        Attempt::Server(index) => menu.servers.servers.get(index).cloned().map(|e| (index, e)),
                                        _ => None,
                                    };
                                    use primitive_shared::protocol::DisconnectReason;
                                    match (failure, entry) {
                                        // A question, not a failure: is this
                                        // still the server it was?
                                        (ConnectFailure::KeyChanged { remembered, offered }, Some((index, entry))) => {
                                            offered_key = Some((entry.address.clone(), offered));
                                            menu.open(Screen::KeyChanged {
                                                index,
                                                remembered: primitive_shared::secure::fingerprint(&remembered),
                                                offered: primitive_shared::secure::fingerprint(&offered),
                                            });
                                        }
                                        // A box to type in: the server wants
                                        // its password. A kept one that was
                                        // refused is forgotten -- it would
                                        // only be offered again.
                                        (ConnectFailure::Refused(DisconnectReason::ServerPassword { wrong }), Some((index, entry))) => {
                                            if wrong && typed_password.is_none() {
                                                keyring.set_password(&entry.address, "");
                                            }
                                            menu.password_input.clear();
                                            menu.focus = ui::menu::Field::Password;
                                            menu.open(Screen::ServerPassword { index, wrong });
                                        }
                                        (ConnectFailure::Refused(reason), _) => {
                                            menu.fail(refusal_text(&reason, settings.language))
                                        }
                                        (ConnectFailure::KeyChanged { remembered, offered }, None) => menu.fail(
                                            network::ConnectError::KeyChanged { remembered, offered }.to_string(),
                                        ),
                                        (ConnectFailure::Said(reason), _) => menu.fail(reason),
                                    }
                                    typed_password = None;
                                }
                                Err(tokio::sync::oneshot::error::TryRecvError::Empty) => {}
                                Err(_) => {
                                    pending_connect = None;
                                    menu.fail("the connection task stopped".to_string());
                                }
                            }
                        }

                        if !menu_title_set {
                            window.set_title(&window_title_with_version());
                            menu_title_set = true;
                        }

                        // The world standing behind the menus, built,
                        // ticked or dropped. See `frame::backdrop` --
                        // including why it must not run on the one frame
                        // a session opens.
                        let scene_behind = frame::menu_frame::backdrop(
                            menu_dt,
                            net.is_some(),
                            &settings,
                            &mut graphics,
                            &mut camera,
                            &mut sky,
                            &mut render_origin,
                            &mut menu_scene,
                            &mut menu_scene_asked_for,
                            &mut menu_scene_started,
                        );

                        // **`PRIMITIVE_SHOT` on the menu, which it did
                        // not use to answer.** The shot below the world
                        // frame waits for the terrain to arrive, which
                        // is measured from `world_ready_since` -- and a
                        // menu never has one, so asking for a picture of
                        // the opening screen quietly produced nothing.
                        // That was fine while the menu was a colour;
                        // there is a world behind it now, it takes a
                        // fraction of a second to arrive, and it is a
                        // thing that has to be looked at on a device
                        // where nobody can drive the menu by hand.
                        //
                        // Measured from the scene being asked for, for
                        // the same reason the world's is measured from
                        // the world arriving: what makes the picture
                        // worth having is that the backdrop is in it.
                        //
                        // **On the orbit, from the planet being formed**,
                        // and with the backdrop off from the launch: the
                        // globe covers the scene behind it, and a run that
                        // switched the backdrop off to measure the globe
                        // alone otherwise never got its picture.
                        // `PRIMITIVE_ORBIT_TURN=<frames>x<degrees>` makes it
                        // a turn: a shot a frame, the globe turned that
                        // far between each, for a film of it made from the
                        // real renderer's frames.
                        let on_orbit = menu.screen == Screen::Orbit;
                        let orbit_formed = menu.orbit.as_ref().is_none_or(|orbit| orbit.is_formed());
                        let shot_clock = if on_orbit { Some(launched) } else { menu_scene_started.or(Some(launched)) };
                        if let (Some(shot), Some(started)) = (&pending_shot, shot_clock) {
                            if started.elapsed().as_secs_f32() >= shot.after && (!on_orbit || orbit_formed) {
                                match (on_orbit, orbit_turn) {
                                    (true, Some((frames, step))) => {
                                        graphics.request_shot(engine::capture::frame_path(&shot.path, shots_taken, frames));
                                        shots_taken += 1;
                                        if let Some(orbit) = menu.orbit.as_mut() {
                                            orbit.hold_still();
                                            orbit.view.longitude = (orbit.view.longitude + step + 180.0).rem_euclid(360.0) - 180.0;
                                        }
                                        if shots_taken >= frames {
                                            pending_shot = None;
                                        }
                                    }
                                    _ => {
                                        graphics.request_shot(shot.path.clone());
                                        pending_shot = None;
                                    }
                                }
                            }
                        }
                        // Rebuilt only when something on it changed --
                        // an idle menu is the stillest screen in the
                        // game, and it used to be relaid and re-uploaded
                        // every frame. See `UiKey`.
                        let ui_rebuilt = {
                            // The sheet first, so a saved edit is in the key below.
                            ui::style::poll();
                            let ctx = menu_context(&settings, &worlds, &graphics, scene_behind);
                            let key =
                                UiKey::menu_only(menu.ui_key(&ctx), graphics.aspect());
                            let changed = ui_key.as_ref() != Some(&key);
                            if changed {
                                ui_key = Some(key);
                                ui_vertices.clear();
                                // Not grown afterwards: the menu is the
                                // one screen that *lays itself out* for
                                // the window rather than being drawn for
                                // a desktop and multiplied. See
                                // `widgets::Layout`, and `MenuContext`,
                                // which carries it.
                                menu.build_into(&ctx, &mut ui_vertices);
                            }
                            changed
                        };
                        // Full health: there is no player behind the
                        // menu to be hurt.
                        let params = frame_params(
                            &settings,
                            &sky,
                            render_distance,
                            // With a scene behind the menu the fog *is*
                            // the horizon: the patch is the disc the
                            // render distance streams and ends in mid-air,
                            // so the fade has to finish inside it, where
                            // the world's own would, or the backdrop reads
                            // as a diorama on a table. With no scene there
                            // is nothing streamed for the fog to run past.
                            menu_scene
                                .as_ref()
                                .filter(|_| scene_behind.is_some())
                                .map_or(f32::INFINITY, |scene| scene.reach().view_radius_blocks()),
                            // ...and it is on whenever there is a
                            // scene, for the same reason: the
                            // alternative to haze here is seeing the
                            // edge of the ground.
                            scene_behind.is_some(),
                            if scene_behind.is_some() { render_origin } else { Vec3::ZERO },
                            Eye {
                                underwater: false,
                                // ...so there is no water round it either.
                                water: crate::engine::water::WaterTint::PLAIN,
                                overhead: 0.0,
                                // The backdrop is a hillside in the open
                                // air, and there is no eye in a world to
                                // ask about a roof over it.
                                underground: 0.0,
                                smoke: 0.0,
                                // ...nor a bog behind a menu.
                                mist: 0.0,
                                health_fraction: 1.0,
                                // Nobody is holding anything behind a menu.
                                held: None,
                            },
                        );
                        // The menus are not a place anyone is aiming,
                        // so the wait stays where it always was: right
                        // before the draw. Only the world frame below
                        // pays to move it.
                        let frame = match graphics.acquire() {
                            Ok(frame) => frame,
                            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                                graphics.resize(graphics.size);
                                return;
                            }
                            Err(wgpu::SurfaceError::OutOfMemory) => {
                                elwt.exit();
                                return;
                            }
                            Err(e) => {
                                eprintln!("render error: {e:?}");
                                return;
                            }
                        };
                        // No world, so no particles and no hand:
                        // there is nobody standing behind the menu
                        // holding anything, and nothing is raining on
                        // them. Every mesh field defaults to `None`.
                        graphics.render(
                            frame,
                            &camera,
                            &params,
                            &Scene {
                                hotbar: &ui_vertices,
                                ui_changed: ui_rebuilt,
                                ..Default::default()
                            },
                        );

                        // **`PRIMITIVE_BENCH` on the menu, which used to
                        // hang there.** The world's bench clock starts
                        // at the first frame with terrain in front of it
                        // and there is never one here, so a benched run
                        // that stayed on the menu ran until somebody
                        // killed it -- and that is now the run somebody
                        // wants, because the menu draws a world.
                        //
                        // Only when nothing is on its way into a
                        // session: with `PRIMITIVE_AUTOSTART` the menu
                        // is on screen for a second or two while the
                        // local server comes up, and ending the run
                        // there would turn every world benchmark into a
                        // measurement of the loading screen.
                        if let Some(seconds) = bench_seconds {
                            if pending_connect.is_none() && last_attempt == Attempt::None {
                                let since = *menu_bench_started.get_or_insert_with(Instant::now);
                                menu_frames += 1;
                                let ran = since.elapsed().as_secs_f32();
                                if ran >= seconds {
                                    println!(
                                        "bench: {menu_frames} menu frames in {ran:.1}s                                          ({:.0} fps, {:.2} ms a frame), backdrop {}",
                                        menu_frames as f32 / ran,
                                        ran * 1000.0 / menu_frames as f32,
                                        match scene_behind {
                                            Some(place) => place.name(),
                                            None => "off",
                                        },
                                    );
                                    elwt.exit();
                                }
                            }
                        }
                        return;
                    }

                    // Past this point there is a connection; the early
                    // return above is what guarantees it.
                    let net = net.as_mut().expect("connected");

                    // The frame's one deliberate block, and it is first
                    // on purpose. Under vsync this sleeps until the
                    // display is ready for another image; doing that
                    // here means the mouse is read *after* the sleep
                    // rather than before it, so what gets drawn is
                    // where the player is pointing now and not where
                    // they were pointing a frame ago. See
                    // `GraphicsState::acquire`.
                    let frame = match graphics.acquire() {
                        Ok(frame) => frame,
                        Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                            // The swapchain went stale -- a resize, or
                            // the window moving to another monitor.
                            // Rebuild it and let the next frame have
                            // the image; there is nothing to draw into
                            // this one.
                            graphics.resize(graphics.size);
                            return;
                        }
                        Err(wgpu::SurfaceError::OutOfMemory) => {
                            elwt.exit();
                            return;
                        }
                        Err(e) => {
                            eprintln!("render error: {e:?}");
                            return;
                        }
                    };

                    let now = Instant::now();
                    // Clamp so a long stall (window drag, first-frame
                    // shader compile) doesn't teleport the player through
                    // the floor -- and doesn't look like speed-hacking to
                    // the server's anti-cheat either.
                    let frame_time = now - last_frame;
                    // Physics gets a clamped step so a long stall can't
                    // teleport the player through the floor. The debug
                    // stats get the *real* frame time -- recording the
                    // clamped value made every slow frame report as
                    // exactly 100 ms, which hid how slow they really were.
                    let dt = frame_time.as_secs_f32().min(0.1);
                    last_frame = now;
                    last_world_frame = now;
                    // Drawing again: let the world go, if it was held.
                    hold_the_world(local_server.as_ref(), Duration::ZERO);
                    if frame_time > GAME_WAS_NOT_RUNNING {
                        woke_at = Some(now);
                    }
                    debug_stats.record_frame(frame_time);
                    // `[cpu]`: `sim`, phase by phase. See `DebugStats::cpu_phase_ms`.
                    debug_stats.split_start(now);

                    let mut disconnected: Option<String> = None;
                    drain_network(
                        net,
                        &mut chunks,
                        &mut light,
                        &mut sky,
                        my_id,
                        &mut player,
                        &mut remote_players,
                        &mut entities,
                        &mut arrivals,
                        &mut urgent,
                        &mut dirty_set,
                        &mut chunk_versions,
                        &mut debug_stats,
                        &mut disconnected,
                        &mut inventory,
                        &mut inventory_screen,
                        &mut mining,
                        &mut particles,
                        &mut health,
                        &mut max_health,
                        &mut recent_health,
                        &mut breath,
                        &mut smoke,
                        &mut nourishment,
                        &mut body,
                        &mut sleep,
                        &mut resting,
                        &mut equipment,
                        &mut weather,
                        &mut shake,
                        &mut stamina,
                        &mut death,
                        &mut chest_screen,
                        &mut station_screen,
                        &mut notice,
                        settings.language,
                        &mut chat,
                        &mut world_ready,
                        &audio,
                        &mut soundscape,
                        &mut menu,
                        &mut journal,
                        &mut fishing_float,
                        &mut arms,
                        &worldgen,
                    );

                    // The owner's client hook and whatever anything asked
                    // to show or sound (`game`), into the banner and the log
                    // the messages just drained into -- after them, so a
                    // line asked for this frame is not covered by a notice
                    // that arrived in the same frame.
                    game::frame(
                        &game::View {
                            chunks: &chunks,
                            camera: &camera,
                            player: &player,
                            settings: &settings,
                            health,
                            slot: input.hotbar_slot,
                            holding: inventory.block_in(input.hotbar_slot).unwrap_or(BLOCK_AIR),
                            stamina: stamina.fraction(),
                        },
                        &mut notice,
                        Some(&mut chat),
                        &audio,
                    );
                    // The Rust mods' frame (`rustmod`), after the socket so
                    // a message just heard is already in the player, before
                    // the body so what a mod changes is what this frame
                    // steps. One test of an empty list when there are none.
                    if !net.mods.frame.is_empty() {
                        let mods = std::sync::Arc::clone(&net.mods);
                        mods.run_frame(&mut rustmod::Frame { player: &mut player, camera: &mut camera, net, dt });
                    }
                    debug_stats.split(0);

                    // The screens the messages just drained caused: the
                    // cairn's name, the morning, dying, a chest or a
                    // station the server opened. The cursor changes hands
                    // here and nowhere else -- see `frame::screens`.
                    frame::screens::hand_off(
                        dt,
                        paused,
                        &settings,
                        net,
                        &window,
                        &audio,
                        &chunks,
                        resting,
                        &mut sleep,
                        &mut mining,
                        &mut input,
                        &mut chat,
                        &mut journal,
                        &mut inventory_screen,
                        &mut chest_screen,
                        &mut station_screen,
                        &mut death,
                        &mut notice,
                        &mut was_dead,
                        &mut chest_was_open,
                        &mut station_was_open,
                        &mut chest_lid,
                        &mut debug_stats,
                    );
                    debug_stats.split(1);

                    // The session ended without the player asking. Tear
                    // it down here, at the top of the frame, rather than
                    // rendering a world that is no longer connected to
                    // anything.
                    if let Some(reason) = disconnected {
                        eprintln!("{reason}");
                        end_session = Some(reason);
                    }

                    // Chunks that have arrived, lit and put into the
                    // world, and the map's survey of them -- both on a
                    // ration of the frame. See `frame::streaming`.
                    frame::streaming::integrate(
                        &settings,
                        dt,
                        world_ready,
                        net,
                        &mut arrivals,
                        &mut chunks,
                        &mut mesher,
                        &mut journal.explored,
                        &mut debug_stats,
                    );
                    debug_stats.split(2);

                    // **The frame's whole length, not the clamped `dt`**:
                    // the clamp is the body's, so a stall does not step it
                    // through the floor, and the sky has no floor. Clamped,
                    // a machine drawing five frames a second ran the sun at
                    // half the server's pace between syncs and had it hauled
                    // forward at each one. How far the sky may run past the
                    // server's last word is the sky's own business
                    // (`bad_engine_render::sky::SkyClock::tick`).
                    sky.tick(frame_time.as_secs_f32());
                    // What a line said now will be stamped with. Once a
                    // frame from the sky rather than read by the chat
                    // itself, which has no business knowing there is a
                    // sky -- and pushed rather than pulled because the
                    // stamp has to be taken at the moment the line
                    // arrives, not at the moment it is drawn.
                    chat.set_world_time(sky.time_of_day);
                    chat.show_stamps(settings.chat_timestamps);
                    // The sky is what the weather darkens, so it is the
                    // one thing that has to be told. Everything else --
                    // the sun on the blocks, the colour behind them, the
                    // fog drawn from that colour -- follows from it. See
                    // `Sky::set_weather`.
                    sky.set_weather(weather);

                    // Which chunks deserve their detail back, what goes
                    // to the workers and what comes back from them, each
                    // with its slice of the frame. See
                    // `frame::streaming`.
                    frame::streaming::mesh(
                        &settings,
                        sky.world_days(),
                        dt,
                        world_ready,
                        &player,
                        &mut chunks,
                        &mut light,
                        &mut mesher,
                        &mut graphics,
                        &mut urgent,
                        &mut dirty,
                        &mut dirty_set,
                        &mut chunk_versions,
                        &mut chunk_lod,
                        &mut lod_scanned_from,
                        &mut debug_stats,
                    );

                    // What the fingers are *still* doing, as opposed to
                    // what they just did -- which came through as events
                    // above. Read here, beside the mouse delta, because
                    // that is what these are: the stick is a direction
                    // the way held keys are, and the look drag is a
                    // mouse delta in the same pixels.
                    //
                    // Nothing happens on a desktop: no finger has ever
                    // touched `touch`, so the stick is centred, the
                    // buttons are up and the drag is zero.
                    if touch_controls {
                        touch.resize(graphics.size, touch_layout, graphics.ui_scale());
                        // **Every button is up the moment a screen takes
                        // the glass, whether or not the lift arrived.**
                        //
                        // A finger is routed by what is on screen *at
                        // the moment of the event* -- see the comment on
                        // `Event::Touch`. So a thumb that presses the
                        // button opening the inventory is delivered here
                        // as a press, the screen opens, and the lift is
                        // delivered to the menu pointer instead: this
                        // never hears the finger leave. The slot stayed
                        // in `held` for ever, and since a button became
                        // a key that means a key held down for ever --
                        // the player comes back out of the inventory
                        // still mining.
                        //
                        // Said as a fact about the world rather than as
                        // a repair: while a screen is up the world's
                        // buttons *are* all up, so this is the truth
                        // being restated every frame rather than a lift
                        // being guessed at.
                        //
                        // ...and the other way round, for the menu
                        // pointer: see `frame::events::settle_the_glass`.
                        let world_owns = world_owns_the_glass(
                            // In a world by construction: this whole
                            // branch is inside the one that unwrapped
                            // the connection.
                            true,
                            paused,
                            inventory_screen.open,
                            chest_screen.is_open() || station_screen.is_open(),
                            death.is_open(),
                            chat.is_typing(),
                        ) && !journal.is_open();
                        frame::events::settle_the_glass(
                            world_owns,
                            &mut touch,
                            &mut pointer,
                            &mut bar_gestures,
                        );
                        let (dx, dy) = touch.take_look_delta();
                        input.accumulate_mouse(dx, dy);

                        let stick = touch.stick();
                        input.stick = (stick != (0.0, 0.0)).then_some(stick);

                        // **Only mining is polled here now.** Jump and
                        // sprint used to be, each with its own copy of
                        // "which key does this button stand for"; they
                        // are ordinary key events since a button became
                        // a key, and go down the same path a keyboard
                        // does. What is left is the one thing that
                        // cannot: `breaking` is a level rather than an
                        // edge, and the event path gates it on the
                        // cursor being grabbed -- which never happens
                        // on a phone, because there is no cursor to
                        // grab.
                        //
                        // The conditions are the ones the left mouse
                        // button is held under: a thumb on the mine
                        // button while a screen is open is a thumb on
                        // a screen.
                        // A finger resting on the bar is eating. Polled
                        // for the reason every rest is: a still finger
                        // sends no events, so the moment it stops being
                        // a tap arrives when the platform has nothing
                        // to say.
                        if let ui::hotbar::Touched::Eat(slot) =
                            bar_gestures.resting(Instant::now())
                        {
                            eat_from(
                                Some(slot),
                                &inventory,
                                &mut meal,
                                &mut hand,
                            );
                        }
                        // The hand in the look area, plus any button a
                        // player still has bound to mining. The hand is
                        // the ordinary way now -- see
                        // `touch::Touch::is_mining` -- and the button
                        // path stays because `Emits::Mine` is still a
                        // thing an arrangement may carry.
                        // ...and the act button as the careful dig, which it
                        // is only with no bow in the hand and the crosshair
                        // on something it digs up whole, and which counts
                        // only then (`Touch::is_uprooting`).
                        let here = aimed_block_to_mine(&chunks, &camera).is_some_and(|((x, y, z), block)| {
                            primitive_shared::garden::uproots(block, chunks.block_at(x, y + 1, z).unwrap_or(BLOCK_AIR))
                        });
                        touch.set_uproot_here(here);
                        input.uprooting = touch.is_uprooting();
                        // ...and PICK UP, with a thing lying in the
                        // crosshair: the same test the key makes.
                        touch.set_pick_up_here(
                            frame::interact::aimed_pickup(&camera, &chunks, &entities).is_some(),
                        );
                        // ...and CLEAVER, at a butcher's table the cleaver
                        // goes into or out of: the same test the click makes.
                        touch.set_cleaver_here(aimed_block(&chunks, &camera).is_some_and(|(_, block)| {
                            frame::interact::cleaver_at_table(block, inventory.block_in(input.hotbar_slot))
                        }));
                        // ...and the rein or the bags, with a horse at hand.
                        touch.set_horse_here(frame::interact::horse_at_hand(
                            entities.horseback.is_some(),
                            &camera,
                            &chunks,
                            &entities,
                        ));
                        frame::events::thumb_off_the_rein(&touch, &mut input, &settings.keybinds);
                        let mining = touch.is_mining(Instant::now())
                            || input.uprooting
                            || touch.held_slots().any(|slot| {
                                matches!(touch_layout.buttons[slot].emits, settings::Emits::Mine)
                            });
                        input.breaking = mining
                            && !paused
                            && !inventory_screen.open
                            && !chest_screen.is_open()
                            && !station_screen.is_open()
                            && !journal.is_open()
                            && !chat.is_typing();
                    }

                    // --- the sail takes the mouse, or the head does ---
                    //
                    // **Held down at the sail, the look moves the yard.** The
                    // player's own words: "зажав ЛКМ движение от мышки
                    // перейдёт к парусу". One button and one gesture, because
                    // a raft has no spare keys to learn and a phone has none
                    // at all -- on glass this is the same finger held in the
                    // look area that mines, and the same accumulated look it
                    // feeds (`Touch::take_look_delta`), so trimming a sail
                    // needs no touch control of its own.
                    //
                    // Read from where the feet were at the end of the last
                    // frame, which is a frame old and has to be: this is
                    // ahead of the collider, and the alternative is turning
                    // the head for one frame every time a player steps up to
                    // the mast.
                    //
                    // Rejected: a key. A key that braces the yard needs two
                    // (round and back), or three with a "square it" -- and a
                    // sail set by tapping is a sail nobody aims, because the
                    // thing being aimed is an angle against the wind and the
                    // hand already knows how to sweep an angle.
                    let trimming = (input.breaking
                        && world_ready
                        && !paused
                        && !death.is_open()
                        && !chat.is_typing())
                    .then(|| {
                        riding.sail_at_hand(
                            entities.steering().map(|steering| steering.id),
                            player.position,
                        )
                    })
                    .flatten();
                    if input.mouse_grabbed && !paused {
                        match trimming {
                            // Every frame the hand is down, even one the mouse
                            // did not move on: that is what keeps the held
                            // angle alive (`riding::TRIM_HOLD`) rather than
                            // letting it lapse under a still hand.
                            Some(raft) => {
                                riding.turn_sail(
                                    raft,
                                    input.mouse_dx
                                        * settings.mouse_sensitivity
                                        * logic::riding::TRIM_PER_LOOK,
                                    now,
                                );
                            }
                            None => camera.apply_mouse_delta(
                                input.mouse_dx,
                                input.mouse_dy,
                                settings.mouse_sensitivity,
                            ),
                        }
                    }

                    // The forced view, set after the mouse rather than
                    // instead of it, so the pin holds however the aim
                    // got there.
                    //
                    // The shake goes with it. Two frames meant to differ
                    // by a fifth of a degree and nothing else cannot
                    // also differ by an idle sway: the whole point of
                    // the sweep is that the *only* thing that moved is
                    // the number that was asked to move.
                    if let Some(look) = &forced_look {
                        let (yaw, pitch) = look.angles(shots_taken);
                        let seconds = world_ready_since.map_or(0.0, |since| since.elapsed().as_secs_f32());
                        let turned = look.turned(seconds);
                        camera.yaw = yaw + turned.to_radians();
                        camera.pitch = pitch - look.nodded(seconds).to_radians();
                        camera.shake = Vec3::ZERO;
                        camera.shake_angles = Vec3::ZERO;
                    }
                    // **The head alone, while the free-look key is down**
                    // (`logic::free_look`): after the mouse, which it holds
                    // inside the body's reach, and before the walk, which
                    // goes the way the body faces. The server is told when
                    // it changes, so everybody else sees a head turned and
                    // not a body spun round.
                    let looking_about = input.mouse_grabbed
                        && world_ready
                        && !paused
                        && !death.is_open()
                        && !chat.is_typing()
                        && input.action_down(&settings.keybinds, ui::keybinds::Action::FreeLook);
                    let was_looking_about = free_look.is_held();
                    free_look.step(looking_about, dt, &mut camera.yaw, &mut camera.pitch);
                    if free_look.is_held() != was_looking_about {
                        net.send(ClientMessage::FreeLook { on: free_look.is_held() });
                        debug_stats.network_messages_out_this_second += 1;
                    }
                    debug_stats.split(7);
                    menu.tick(dt);

                    remote_players.tick(dt);
                    // ...and how the dead lie, while they are there to be
                    // seen: see `RemotePlayers::keep_the_dead`.
                    remote_players.keep_the_dead(&chunks);
                    // ...and where their figures are drawn, which is what
                    // a click at one aims at (`ChunkManager::body_figures`).
                    chunks.set_body_figures(net::remote_players::body_figures(&remote_players, &chunks));
                    // ...and then, if the environment asked for them, a
                    // rank of posed ones in front of the camera. After
                    // `tick` rather than before it: that is what drops
                    // anybody who has gone quiet, and these arrive in no
                    // snapshot at all. See `pose_for_a_photograph`.
                    remote_players.pose_for_a_photograph(player.position.as_vec3(), camera.yaw);
                    // Where the world's day is, for the animals' own clocks
                    // (`Entities::set_world_clock`).
                    entities.set_world_clock(sky.world_days());
                    entities.tick(dt);
                    // The prints wear on here as they do on the server, by the
                    // same rule under the sky it last named (`logic::tracks`).
                    entities.tracks.wear(dt, weather);
                    // Into a buffer that lives across frames. It is
                    // empty in singleplayer and a handful of entries
                    // otherwise, but this runs every frame, and a heap
                    // allocation per frame for nothing is exactly the
                    // sort of cost that only shows up once the frame
                    // rate is high enough for it to matter.
                    other_positions.clear();
                    other_positions.extend(remote_players.iter_positions());

                    let player_chunk =
                        ChunkManager::chunk_for_world_pos(player.position.x, player.position.z);
                    let (area_loaded, area_needed) = chunks.spawn_area_progress(player_chunk);
                    if !world_ready && area_loaded == area_needed {
                        world_ready = true;
                        world_ready_since = Some(Instant::now());
                        println!("world ready -- spawning");
                        // The planet the load was drawn over is done with:
                        // let its overview go, and its thread with it.
                        menu.orbit = None;

                        // **`PRIMITIVE_CHAT_SEND=<line>` says one line
                        // to the server the moment the world is there.**
                        //
                        // The only way to photograph anywhere but a
                        // spawn point without a person at the keyboard.
                        // A render fault reported underground -- pale
                        // specks on a mine ceiling -- cannot be
                        // reproduced from a beach, and driving the game
                        // to the mine means a mouse and a keyboard,
                        // which is exactly the "hand-run experiment
                        // nobody can repeat" this project refuses. With
                        // `/tp` on the far end this is a seat in a
                        // screenshot, in one command line.
                        //
                        // Sent here rather than at connect: the server
                        // has to know who is asking, and until the
                        // spawn area is loaded there is nowhere to
                        // teleport *to*.
                        //
                        // **Latched, because `world_ready` is not a
                        // one-way door.** `respawn_gate` puts it back to
                        // false on a respawn and on every position
                        // correction, which is right for what it is for
                        // -- gravity must not run over terrain that has
                        // not arrived -- and it means this arm runs again
                        // the moment the new ground is there. The line
                        // being `/tp` hid it: the second teleport went to
                        // the same place. `/give flint 32` does not hide
                        // it, and neither does a walk that starts over,
                        // so a measurement driven from the environment
                        // quietly stopped being the measurement asked
                        // for.
                        //
                        // **Several lines, split on ` ; `, three seconds
                        // apart and only while the world is there.** A
                        // forest fire to photograph is `/biometp forest`,
                        // then `/drought 1`, then `/lightning` -- and a
                        // bolt thrown in the same breath as the teleport
                        // lands in country that has not been generated,
                        // so each line waits for the ground the one
                        // before it may have moved the player onto --
                        // which is why it is sent below, every frame the
                        // world is ready, and not only on the frame it
                        // became so.
                    }
                    if world_ready {
                        let pending = chat_lines.get_or_insert_with(|| {
                            std::env::var("PRIMITIVE_CHAT_SEND")
                                .map(|all| all.split(" ; ").map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect())
                                .unwrap_or_default()
                        });
                        if chat_line_at.elapsed().as_secs_f32() >= 3.0 {
                            if let Some(line) = pending.pop_front() {
                                println!("[chat] sending {line:?}");
                                net.send(ClientMessage::Chat(line));
                                chat_line_at = std::time::Instant::now();
                            }
                        }
                    }

                    // Measured from the world arriving rather than from
                    // the process starting: what makes a screenshot
                    // worth having is that the terrain is in it, and how
                    // long that takes depends on the machine.
                    if let (Some(shot), Some(since)) = (&pending_shot, world_ready_since) {
                        if since.elapsed().as_secs_f32() >= shot.after + shot.every * shots_taken as f32 {
                            // One shot per frame through the sweep. The
                            // camera above is already aimed at
                            // `shots_taken`, so the file and the angle
                            // cannot come apart.
                            graphics.request_shot(engine::capture::frame_path(
                                &shot.path,
                                shots_taken,
                                look_frames,
                            ));
                            shots_taken += 1;
                            if shots_taken >= look_frames {
                                pending_shot = None;
                            }
                        }
                    }

                    // The oars, the reins, the load, the collider and
                    // the stamina bill -- one frame of the body, and
                    // whether the player is really running. See
                    // `frame::body`.
                    debug_stats.split(8);
                    let really_running = frame::body::step(
                        dt,
                        frame_time.as_secs_f32(),
                        now,
                        world_ready,
                        paused,
                        &settings,
                        &chunks,
                        &worldgen,
                        &sky,
                        weather,
                        &inventory,
                        &equipment,
                        &body,
                        &sleep,
                        &death,
                        &inventory_screen,
                        &chest_screen,
                        &station_screen,
                        &journal,
                        &chat,
                        &input,
                        free_look.steering(camera.yaw),
                        &other_positions,
                        net,
                        &mut player,
                        &mut camera,
                        &mut entities,
                        &mut riding,
                        &mut remote_players,
                        &mut stamina,
                        &mut rising,
                        &mut resting,
                        &mut arms,
                        &mut debug_stats,
                    );
                    debug_stats.split(9);
                    // The weather, the particles, the small life, the
                    // wind and the line in the water -- after the body
                    // and before the camera draws them. See
                    // `frame::effects`.
                    frame::effects::step(
                        dt,
                        &settings,
                        &worldgen,
                        &sky,
                        weather,
                        &chunks,
                        &light,
                        &player,
                        &camera,
                        &input,
                        &inventory,
                        &audio,
                        net,
                        &mut particles,
                        &mut critters,
                        &mut breeze,
                        &face_layers,
                        &mut entities,
                        &mut hand,
                        &mut rod_hold,
                        &mut fishing_float,
                        &mut notice,
                        &mut bleed_in,
                        &mut debug_stats,
                    );
                    debug_stats.split(10);
                    // The eye of a body that is sitting or lying is not at
                    // standing height: see `logic::posture`. Only the view
                    // moves -- the aim still comes from `eye_position`,
                    // the point the server measures reach from.
                    camera.position = resting.eye(player.position);
                    // **Once a ride, how to get off it**, when the banner is
                    // free -- after "the horse is yours" rather than over it.
                    if let Some(horseback) = entities.horseback.as_mut() {
                        let quiet = notice
                            .as_ref()
                            .is_none_or(|(_, at)| now.duration_since(*at).as_secs_f32() >= ui::hud::NOTICE_SECONDS);
                        if quiet && !horseback.told_how_down {
                            horseback.told_how_down = true;
                            let key = if cfg!(target_os = "android") {
                                settings.language.text(ui::lang::Msg::ThumbRein)
                            } else {
                                settings
                                    .keybinds
                                    .key(ui::keybinds::Action::Rein)
                                    .map_or("C", ui::keybinds::key_name)
                            };
                            let text = settings.language.text(ui::lang::Msg::HowToGetDown).replace("{key}", key);
                            notice = Some((text, now));
                        }
                    }
                    // **A hoe in the hand, what it is for**, on the same
                    // terms: when the banner is free, once a session. "I
                    // still have not figured out how to use a hoe ... they
                    // only break the dirt" -- held down, it digs; the right
                    // click, or a short tap on glass, tills.
                    ui::hints::tell_the_hand(
                        &mut told_hands,
                        inventory.block_in(input.hotbar_slot),
                        &mut notice,
                        now,
                        settings.language,
                        ui::lang::touch_primary(),
                    );
                    // **On the ground the eye is on the ground**, a little
                    // under half a block up (`downed::CRAWL_EYE`), which is
                    // the first thing that says to a player that something
                    // has changed -- before the red, before the words. The
                    // clock the screen draws is counted here, off the last
                    // reading the server sent (see `ServerMessage::Downed`).
                    if let Some(down) = body.downed.as_mut() {
                        camera.position = player.position
                            + glam::DVec3::new(0.0, f64::from(primitive_shared::downed::CRAWL_EYE), 0.0);
                        down.tick(dt);
                    }
                    // ...and the red and the vignette eased toward it, held
                    // while the death screen is up (`ui::downed::Red`).
                    let hurt_now = hurt_from(if max_health > 0.0 { health / max_health } else { 1.0 });
                    body.red.step(body.downed, death.is_open(), hurt_now, dt);
                    match resting.look_on_lying_down() {
                        Some((yaw, pitch)) if !looked_along_bed => {
                            camera.yaw = yaw;
                            camera.pitch = pitch;
                            looked_along_bed = true;
                        }
                        Some(_) => {}
                        None => looked_along_bed = false,
                    }
                    match resting.face_on_sitting_down() {
                        Some(yaw) if !faced_the_chair => {
                            camera.yaw = yaw;
                            faced_the_chair = true;
                        }
                        Some(_) => {}
                        None => faced_the_chair = false,
                    }

                    // --- camera motion that is not the player moving ---
                    //
                    // The bob follows the *actual* speed and only counts
                    // while the player is on their feet and getting
                    // somewhere, so walking into a wall, jumping and
                    // swimming do not sway the view.
                    //
                    // Two flags rather than one: a walk bobs at
                    // `WALK_SHARE` of a sprint's, which is what makes
                    // the gait readable without watching the stamina
                    // bar. `really_running` already carries the
                    // grounded and not-swimming half of the test, so
                    // this is the same question asked one notch lower.
                    let footed = player.grounded
                        && !player.swimming
                        && player.horizontal_speed() > 0.5;
                    shake.update(dt, player.horizontal_speed(), footed, really_running);
                    // The step lag rides with the bob rather than with
                    // the position, and that is the point: `camera.shake`
                    // moves the *view* only, so walking up onto a drift
                    // of snow rises smoothly while the interaction ray
                    // -- and therefore what the server is told was
                    // clicked -- stays exactly where the player is.
                    //
                    // **...and a horse's climb with it**: in the saddle the
                    // body is not stepped and the lip the horse went up is
                    // the horse's (`Horseback::view_lag`), eased the same
                    // way and taken off the same things -- the view, the
                    // body under it, the horse drawn under that.
                    let view_lag = player.view_step_lag()
                        + entities.horseback.as_ref().map_or(0.0, |horseback| horseback.view_lag());
                    camera.shake = shake.offset(camera.right_horizontal(), Vec3::Y)
                        - Vec3::Y * view_lag;
                    camera.shake_angles = shake.angles();

                    // **The placed camera, last, because it is the only
                    // thing in the frame that is not the player.**
                    //
                    // Everything above -- the physics, the posture, the
                    // bob, the step lag -- has had its say and is then
                    // overwritten, rather than being skipped. Skipping
                    // it drifts: the body still exists, still swims,
                    // still falls, and a frame with half its state unrun
                    // comes out with the water and the light disagreeing
                    // with where the camera is. Run it all, then move
                    // the eye where `PRIMITIVE_EYE` says. The bob and
                    // the shake go with it for `Look`'s reason -- a
                    // camera that was told exactly where to be must not
                    // also sway.
                    //
                    // The feet are carried under the eye so the chunks
                    // stream around the shot (`request_and_unload`
                    // below reads them) and so the server is told
                    // somewhere sensible; the velocity is zeroed every
                    // frame so a camera held in the air is not a fall
                    // the server bills for. See `capture::forced_eye`.
                    if let Some(place) = forced_eye {
                        let seconds = world_ready_since.map_or(0.0, |since| since.elapsed().as_secs_f64());
                        let place = place + glam::DVec3::new(eye_drift.x, 0.0, eye_drift.y) * seconds;
                        player.position = place
                            - glam::DVec3::new(
                                0.0,
                                f64::from(logic::physics::EYE_HEIGHT),
                                0.0,
                            );
                        player.velocity = Vec3::ZERO;
                        player.grounded = true;
                        camera.position = place;
                        camera.shake = Vec3::ZERO;
                        camera.shake_angles = Vec3::ZERO;
                    }

                    // **The player's own body, under the eye as it now is**
                    // -- after the posture, the downed eye and the placed
                    // camera have all had their say, so the neck goes
                    // where the eye ended up and not where it began the
                    // frame. Stepped every frame, drawn or not, so the
                    // switch turned on mid-stride shows a stride.
                    //
                    // **Lowered by the step's trail, feet and eye alike**,
                    // because the view is (`Player::view_step_lag`): a body
                    // put on the tread in the frame the collider was, under
                    // a view still easing up to it, was the figure leaping
                    // half a block under the player's own eyes.
                    let trail = glam::DVec3::Y * f64::from(view_lag);
                    // The deck under the feet came about and moved on: so does
                    // the body, before it follows the look, and the deck's
                    // travel is not a stride (`OwnBody::carried`).
                    own_body.carried(riding.turned_this_frame(), riding.shifted_this_frame());
                    // `PRIMITIVE_HOLD` puts the thing in the figure's fist as
                    // well as the screen's: the arms hand it from one to the
                    // other as the look goes down, and a figure holding what
                    // the slot really holds handed over a different thing.
                    let own_line = remote_players.own_state().map(|own| {
                        let mut own = *own;
                        if let Some(held) = shown_in_hand(None) {
                            own.outfit.holding = held;
                        }
                        own
                    });
                    own_body.step(
                        dt,
                        &logic::own_body::Moment {
                            feet: player.position - trail,
                            look_yaw: camera.yaw,
                            pitch: camera.pitch,
                            on_ground: player.grounded,
                            own: own_line.as_ref(),
                            horse_yaw: entities.horseback.as_ref().map(|horseback| horseback.body.yaw),
                            oars_yaw: entities.steering().map(|steering| steering.body.yaw),
                            free_look: free_look.looking_about(camera.yaw, camera.pitch),
                            fov_y: camera.fov_y_radians,
                        },
                    );
                    // ...and with whatever of its torso and legs is in a
                    // wall left out: "игрок может задом войти в блок". Asked
                    // from the feet it was stepped with, over the ground the
                    // collider stands on. Nothing of it moves for a wall,
                    // and its arms are drawn over the world with the
                    // screen's (`OwnBody::leave_out_the_buried`).
                    let (drawn_at, floor) = (player.position - trail, player.position.y);
                    own_body.leave_out_the_buried(dt, |corners| {
                        logic::physics::box_in_solid(&chunks, drawn_at, floor, corners)
                    });

                    // The view is settled here, which is the only place
                    // it can be compared with the last one. See
                    // `DebugStats::record_view`: a frame that aims
                    // exactly where the frame before it aimed is a frame
                    // the player cannot tell apart from the frame before
                    // it, however quickly it was drawn.
                    debug_stats.record_aim(
                        camera.yaw + camera.shake_angles.y,
                        camera.pitch + camera.shake_angles.x,
                    );

                    // The ghost on the health bar drains back to the
                    // real value. Fast enough to be over before the next
                    // hit, slow enough to be seen.
                    const HEALTH_GHOST_DRAIN_PER_SEC: f32 = 8.0;
                    recent_health =
                        (recent_health - HEALTH_GHOST_DRAIN_PER_SEC * dt).max(health);
                    debug_stats.split(11);

                    request_and_unload(
                        &mut chunks,
                        &mut light,
                        net,
                        &player,
                        now,
                        &mut graphics,
                        &mut debug_stats,
                    );
                    debug_stats.split(12);

                    // On a raft, the feet are sent as a place on its deck; see
                    // `ClientMessage::Deck` for why a world position is the
                    // wrong thing to tell the server about somebody on a
                    // moving floor.
                    match riding.deck_message(
                        player.position,
                        camera.yaw,
                        camera.pitch,
                        player.grounded,
                        now,
                        player_update_interval,
                        &mut sequence,
                    ) {
                        logic::riding::DeckTransform::Send(message) => {
                            net.send(message);
                            debug_stats.network_messages_out_this_second += 1;
                        }
                        logic::riding::DeckTransform::Quiet => {}
                        logic::riding::DeckTransform::NotAboard => maybe_send_transform(
                            net,
                            &player,
                            &camera,
                            now,
                            now,
                            player_update_interval,
                            &mut last_player_update_sent,
                            &mut last_sent_transform,
                            &mut sequence,
                            &mut debug_stats,
                        ),
                    }

                    // Which slot is selected is the server's business
                    // too: it decides what a placement spends and which
                    // blocks a swing can get through. Sent only on a
                    // change.
                    //
                    // **Before the mining below, not after it.** It used
                    // to be sent at the end of the frame, which meant a
                    // player who switched to a pick and finished a block
                    // in the same frame sent the break first and the
                    // slot second: the server judged the break against
                    // the slot they had a moment ago, refused it as
                    // impossible with bare hands, and the block came
                    // back. Rare, and infuriating when it happened,
                    // because everything on screen said the block was
                    // gone. The client's own prediction reads
                    // `input.hotbar_slot` directly and so was always a
                    // frame ahead of what the server had been told.
                    //
                    // **Reported only once it is really on its way.** The
                    // send is a try into a queue that refuses when full
                    // (`NetworkHandle::send`), and the square used to be
                    // counted as told either way: a refused change left
                    // the server spending from the square before it for as
                    // long as the player stayed on this one -- the bar
                    // showing earth in the hand and the server answering
                    // "you are not carrying that" from the square of
                    // handfuls beside it. Refused, it is tried again next
                    // frame.
                    if input.hotbar_slot != reported_slot
                        && net.send(ClientMessage::SelectSlot { slot: input.hotbar_slot as u8 })
                    {
                        reported_slot = input.hotbar_slot;
                        debug_stats.network_messages_out_this_second += 1;
                    }

                    // --- mining, and hitting people ---
                    //
                    // The whole of it, and what it decided, in
                    // `frame::hands`: the ear below reads the answer
                    // rather than working it out again from the keys.
                    // The shield and the bow, before the hands: whether a
                    // blow may start depends on whether the shield is up.
                    // See `frame::arms`.
                    frame::arms::step(
                        dt,
                        now,
                        world_ready && !paused && !death.is_open() && body.downed.is_none() && trimming.is_none(),
                        &settings,
                        &input,
                        touch_arms(&touch, &settings),
                        &inventory,
                        &chunks,
                        primitive_shared::raft::wind(sky.world_days(), weather).vector(),
                        net,
                        &audio,
                        &mut camera,
                        &mut stamina,
                        &mut strikes,
                        &mut hand,
                        &mut arms,
                        &mut notice,
                        &mut debug_stats,
                    );
                    // The glass carries SHIELD and BOW only while there is
                    // one to raise or draw. See `touch::Touch::set_holding`.
                    touch.set_holding(platform::touch::Holding {
                        shield: logic::arms::shield_in_belt(&inventory).is_some(),
                        bow: inventory.block_in(input.hotbar_slot).is_some_and(primitive_shared::arms::is_bow),
                        throw: inventory
                            .block_in(input.hotbar_slot)
                            .is_some_and(|held| primitive_shared::throwing::throwable(held).is_some()),
                        no_book: inventory_screen.no_book,
                    });
                    // This player's arrows are drawn from their own flight
                    // while they fly, and every other arrow in the air hisses
                    // once as it goes past the ear.
                    entities.set_own_arrows(&arms, my_id);
                    for at in entities.arrows_passing(camera.position) {
                        frame::arms::heard(&audio, frame::arms::Heard::Whistle, Some(at));
                    }
                    let worked = frame::hands::step(
                        dt,
                        now,
                        world_ready,
                        paused,
                        trimming,
                        &death,
                        &body,
                        &arms,
                        &input,
                        input.action_down(&settings.keybinds, crate::ui::keybinds::Action::Sprint) || input.uprooting,
                        input.action_pressed(&settings.keybinds, crate::ui::keybinds::Action::PickUp),
                        &inventory,
                        &player,
                        &mut remote_players,
                        &chunks,
                        &camera,
                        &entities,
                        &rod_hold,
                        net,
                        &audio,
                        &mut soundscape,
                        &mut mining,
                        &mut stamina,
                        &mut strikes,
                        &mut hand,
                        &mut dig_signal,
                        &mut cut,
                        &mut meal,
                        &mut meal_sent,
                        &mut debug_stats,
                    );
                    // An axe that bit into a trunk nudges the view
                    // (`Shake::on_chop`), and the arms' weight follows the
                    // hand's clocks this frame (`OwnBody::step_hands`).
                    if let Some(chop) = hand.take_chop() {
                        shake.on_chop(chop);
                    }
                    {
                        let held = shown_in_hand(inventory.block_in(input.hotbar_slot));
                        own_body.step_hands(dt, held, Some(&graphics.textures));
                        // ...and the hand's blow, which the figure under the
                        // eye swings on from its next step: a frame behind
                        // the hand, never a round trip (`follow_hand`).
                        own_body.follow_hand(hand.body_motion(held).stroke);
                    }
                    // The swing the tool in the hand cannot finish, said.
                    if let Some(why) = worked.refused {
                        notice = Some((settings.language.text(why).to_string(), now));
                    }

                    // What the world sounds like this frame, read off
                    // everything above it. See `frame::sound`.
                    debug_stats.split(13);
                    frame::sound::update(
                        dt,
                        &settings,
                        world_ready,
                        health,
                        max_health,
                        weather,
                        // The same door the flakes come through, so what is
                        // heard and what is seen falling cannot disagree.
                        falling_on(&worldgen, &sky, weather, player.position).0
                            == primitive_shared::weather::Precipitation::Snow,
                        &worked,
                        &input,
                        &player,
                        &camera,
                        &chunks,
                        &sky,
                        &critters,
                        &mut entities,
                        &audio,
                        &mut soundscape,
                        &mut shake,
                    );
                    debug_stats.split(14);

                    input.end_frame();

                    // Decided by the head, not the feet: standing
                    // waist-deep in a lake shouldn't tint the screen.
                    // Physics already samples this, so there's one
                    // definition of "under water" rather than two.
                    //
                    // **Except lying down**, where the head is not over the
                    // feet at all and `submersion` -- which is measured to
                    // a standing crown -- says "dry" for a bedroom the
                    // water is standing in over the pillow. The same rule
                    // the server bills the breath from
                    // (`body::sleeper_head_under_water`), so the tint and
                    // the drowning arrive together instead of the tint
                    // arriving alone.
                    let underwater = match resting {
                        logic::posture::Resting::Lying { head_yaw } => {
                            primitive_shared::body::sleeper_head_under_water(
                                player.position.as_vec3().into(),
                                head_yaw,
                                |x, y, z| chunks.block_at(x, y, z),
                            )
                        }
                        _ => player.submerged,
                    };

                    // Asked of the eye and not of the feet, because
                    // this is a fact about what the *view* runs into: a
                    // player standing in a pit with their head above
                    // the rim is looking across a meadow, and one whose
                    // head is under the rim is looking at earth.
                    let underground_fraction =
                        underground.advance(&chunks, camera.position.as_vec3(), dt);

                    let mut params = frame_params(
                        &settings,
                        &sky,
                        render_distance,
                        chunks.loaded_radius_blocks(),
                        // Always: the fog is not a setting any more (see
                        // `ClientSettings`, under "fog").
                        true,
                        render_origin,
                        Eye {
                            underwater,
                            // **Which water, from the camera and not from
                            // the feet.** A player standing waist-deep in
                            // a marsh is looking across it, and one who
                            // has ducked under is inside it; the murk is
                            // the second one's and the first sees none of
                            // it. The same eye `underground` is asked of,
                            // and for the same reason.
                            water: crate::engine::water::WaterTint::around_the_eye(
                                &worldgen,
                                |x, y, z| chunks.block_at(x, y, z),
                                camera.position.as_vec3(),
                            ),
                            overhead: if underwater {
                                crate::engine::water::WaterTint::over_the_eye(
                                    |x, y, z| chunks.block_at(x, y, z),
                                    camera.position.as_vec3(),
                                )
                            } else {
                                0.0
                            },
                            underground: underground_fraction,
                            smoke: {
                                smoke_shown += (smoke - smoke_shown) * (dt * 1.5).min(1.0);
                                smoke_shown
                            },
                            // The humidity under their feet and the
                            // hour, which is all a mist is made of. The
                            // same field the leaf tint and the rain read
                            // (`WorldGen::climate_at`), so a player
                            // standing where the ground is black peat
                            // gets the mist the ground says they should.
                            mist: primitive_shared::weather::dawn_mist(
                                worldgen
                                    .climate_at(
                                        player.position.x.floor() as i32,
                                        player.position.y.floor() as i32,
                                        player.position.z.floor() as i32,
                                    )
                                    .1,
                                sky.time_of_day,
                            ),
                            health_fraction: if max_health > 0.0 {
                                health / max_health
                            } else {
                                1.0
                            },
                            held: shown_in_hand(inventory.block_in(input.hotbar_slot)),
                        },
                    );
                    // The vignette as eased, not as the bar read this frame:
                    // a bar that ticks down and up is a drift, not a blink.
                    params.hurt = body.red.hurt;
                    // The curve of the horizon: the planet's own radius, or
                    // the stronger step's, or flat (`engine::curvature`).
                    params.curvature = settings.curvature.drop_per_square_block(worldgen.planet_size().map(|size| size.radius()));
                    // The stars as they stand at the player's latitude, for
                    // the same reason as the curve: only this caller knows
                    // the planet (`engine::stars`).
                    params.stars = sky.star_uniform(worldgen.latitude_degrees(player.position.z.floor() as i32));
                    // The water the Full step mirrors in: the lid the player
                    // is looking at (`engine::reflection::plane_for`). Only
                    // looked for at that step -- a few hundred block lookups
                    // nobody else needs.
                    if engine::opt::water_reflections().draws_the_mirror() {
                        params.water_plane =
                            engine::reflection::plane_for(|x, y, z| chunks.block_at(x, y, z), camera.position, camera.forward());
                    }
                    debug_stats.split(15);
                    // **The heat haze** (`engine::haze`): the hot ground
                    // under a high sun, and the fires the smoke rises from.
                    // Only this caller knows all of it -- the air the server
                    // reported, the ground's biome, the sky, and the hearths
                    // the particles keep.
                    if let Some(strength) = engine::opt::heat_haze() {
                        // The instrument: see `opt::heat_haze`.
                        params.heat_haze.ground = strength;
                    } else if settings.heat_haze {
                        use primitive_shared::worldgen::Biome;
                        let feet = player.position;
                        let hot_ground = match worldgen.biome_at(feet.x.floor() as i32, feet.z.floor() as i32) {
                            Biome::Desert => 1.0,
                            Biome::Savanna => 0.6,
                            Biome::Beach => 0.4,
                            _ => 0.0,
                        };
                        let sheltered = if body.shelter.indoors || underwater { 1.0 } else { underground_fraction };
                        params.heat_haze.ground = engine::haze::ground_heat(
                            body.shelter.air_c,
                            hot_ground,
                            sky.sun_intensity(),
                            sky.rain_arrived(),
                            sheltered,
                        );
                        let eye = camera.position;
                        for (x, y, z) in particles.hearth_cells() {
                            // **As hot as the fire is big** (`campfire::Flame::heat`):
                            // a handful of kindling shimmers a third as much as
                            // a fire stacked with logs. Whatever the particles
                            // keep that says no flame -- a pit, a log pile --
                            // is a steady fire's.
                            let block = chunks.block_at(x, y, z).unwrap_or(primitive_shared::types::BLOCK_AIR);
                            let flame = primitive_shared::campfire::flame_of(block)
                                .or_else(|| primitive_shared::wildfire::blaze_flame(block))
                                .unwrap_or(primitive_shared::campfire::Flame::Steady);
                            let base = engine::haze::plume_base((x, y, z));
                            let sight = engine::haze::plume_sight((x, y, z));
                            let strength = engine::haze::plume_strength((sight - eye).length() as f32) * flame.heat();
                            if strength > 0.01
                                && engine::haze::in_sight(eye, sight, |x, y, z| {
                                    chunks.block_at(x, y, z).is_some_and(primitive_shared::types::is_opaque)
                                })
                            {
                                params.heat_haze.add_plume(base, strength);
                            }
                        }
                    }
                    // **The sun in the eye** (`engine::sun_fx`): the glare, the
                    // ghosts and the shafts, and how much of the light the
                    // blocks between the eye and the sun leave. Only this
                    // caller has the chunks, the sky and the fog together.
                    debug_stats.split(16);
                    let sun_level = engine::opt::sun_effects(settings.sun_effects);
                    params.sun_fx = if sun_level == engine::sun_fx::SunEffects::Off {
                        engine::sun_fx::SunFx::default()
                    } else if engine::opt::sun_force() {
                        // The instrument: see `opt::sun_force`.
                        engine::sun_fx::SunFx::forced(camera.forward(), sun_level)
                    } else {
                        let eye = camera.position;
                        // As far as anything is drawn: past the fog's end the
                        // sky, sun and all, is what is there.
                        let reach = if params.fog_enabled { params.fog_end.min(params.view_distance) } else { params.view_distance };
                        let top = primitive_shared::types::CHUNK_SIZE_Y as i32;
                        // Through a cursor: seven rays of two hundred cells,
                        // each a dozen chunks long, are two thousand lookups
                        // of a few hundred chunks. See `BlockCursor`.
                        let cursor = chunks.cursor();
                        let seen = |toward: glam::Vec3| {
                            if engine::opt::sun_cursor() {
                                engine::sun_fx::seen_through(eye, toward, reach, top, |x, y, z| cursor.block_at(x, y, z))
                            } else {
                                engine::sun_fx::seen_through(eye, toward, reach, top, |x, y, z| chunks.block_at(x, y, z))
                            }
                        };
                        let sun_toward = -sky.sun_direction();
                        let moon_toward = -sky.moon_direction();
                        let sun_up = sky.sun_elevation() > -0.03;
                        let sun_seen = sun_sight.follow(if sun_up { seen(sun_toward) } else { 0.0 }, dt);
                        let moon_seen = moon_sight.follow(if !sun_up && sky.moonlight() > 0.0 { seen(moon_toward) } else { 0.0 }, dt);
                        let conditions = engine::sun_fx::Conditions {
                            sun_toward,
                            sun_elevation: sky.sun_elevation(),
                            moon_toward,
                            moonlight: sky.moonlight(),
                            overcast: sky.overcast(),
                            rain: sky.rain_arrived(),
                            air_clear: if params.fog_enabled { params.fog_end / params.view_distance.max(1.0) } else { 1.0 },
                            underground: underground_fraction,
                            underwater,
                        };
                        engine::sun_fx::effects(sun_level, &conditions, sun_seen, moon_seen)
                    };
                    debug_stats.split(17);
                    let loading = if world_ready {
                        None
                    } else {
                        Some(area_loaded as f32 / area_needed.max(1) as f32)
                    };

                    // The page of figures behind F3, the window title and
                    // the fire within working range -- none of them every
                    // frame. See `frame::readout`.
                    let (info, heat) = frame::readout::gather(
                        now,
                        &settings,
                        debug_panel_allowed,
                        &window,
                        &graphics,
                        &player,
                        &chunks,
                        &light,
                        &mesher,
                        &dirty,
                        &urgent,
                        &arrivals,
                        &remote_players,
                        &entities,
                        &sky,
                        &worldgen,
                        weather,
                        world_seed,
                        nourishment,
                        &particles,
                        &audio,
                        &inventory,
                        &input,
                        &chunk_lod,
                        underwater,
                        health,
                        max_health,
                        &mining,
                        &mut inventory_screen,
                        &mut debug_stats,
                        &mut last_title_update,
                        &mut menu_title_set,
                        &mut counted_bytes,
                        &mut last_heat,
                        &mut heat_was_open,
                    );
                    debug_stats.split(18);
                    // The bench clock starts on the first frame with a
                    // world in front of it, not at launch: loading one
                    // takes seconds and none of them are frame time. Here
                    // rather than in the readout because ending the run
                    // is the event loop's, not a readout's. See
                    // `bench_seconds`.
                    //
                    // **Every world frame, not only the ones with a
                    // readout.** It asked `info.is_some()`, which was every
                    // frame of a bench while the readout was built every
                    // frame the stats were on; built only for its readers now
                    // (`readout::gather`), a clock gated on it would start and
                    // stop up to a quarter of a second late.
                    {
                        if let Some(seconds) = bench_seconds {
                            let started = *bench_started.get_or_insert_with(Instant::now);
                            // **`PRIMITIVE_MSAA_SWEEP=<seconds>` steps
                            // the sample count while the world is up.**
                            //
                            // The anti-aliasing row rebuilds the colour
                            // target, the depth buffer and every
                            // pipeline in the main pass on the frame it
                            // is pressed, and a pipeline built for the
                            // wrong count is a validation error that
                            // takes the game down. That is a thing no
                            // unit test can reach -- it needs a real
                            // device and a real swapchain -- and a thing
                            // no script can reach either, because the
                            // row is a menu tap. So the row's own code
                            // is reachable from the environment, for the
                            // reason every other `PRIMITIVE_` variable
                            // exists: what cannot be asked for without a
                            // person is not checked.
                            //
                            // It walks 1, 2, 4, 8 and round again (or
                            // `PRIMITIVE_MSAA_SWEEP_STOPS`), one
                            // step every `<seconds>`, printing the
                            // `msaa:` line each time. A run that ends
                            // with `bench: done` rather than a panic is
                            // the live rebuild working on this machine.
                            if let Some(step) = msaa_sweep {
                                let want = sweep_stops[(started.elapsed().as_secs_f32()
                                    / step)
                                    as usize
                                    % sweep_stops.len()];
                                graphics.set_msaa(want);
                            }
                            if started.elapsed().as_secs_f32() >= seconds {
                                println!("bench: done");
                                elwt.exit();
                            }
                        }
                    }

                    // **Where the frame is drawn from.**
                    //
                    // Everything that reaches the GPU is measured from
                    // this point, so that no coordinate on the card is
                    // ever a seven-digit number -- see
                    // `engine::mesh::Vertex::instance_layout` for what
                    // that was costing. It follows the player in whole
                    // blocks and only when they have gone far enough,
                    // because the geometry built against it has to stay
                    // valid between rebuilds.
                    let wanted_origin = render_origin_for(camera.position, render_origin);
                    let origin_moved = wanted_origin != render_origin;
                    render_origin = wanted_origin;
                    // **The frame is drawn from the origin its meshes
                    // are about to be built against.** `params` was
                    // filled in above, before this moved, and every
                    // dynamic mesh below is rebuilt from the new origin
                    // on the frame it moves -- so for that one frame the
                    // animals, the items, the other players and every
                    // particle were drawn through the old origin's
                    // matrix, sixty-four blocks or more from where they
                    // are.
                    params.render_origin = render_origin;

                    // The clock the *moving* geometry below rebuilds on,
                    // and the pace the interface falls back to while
                    // something on it is animating. A frame the origin
                    // moved in is always a rebuild: the geometry that
                    // exists was measured from somewhere else, and
                    // drawing it unchanged would put every entity a
                    // hundred blocks from where it is.
                    // ...and a frame a chest lid changed hands between the
                    // chunk mesh and this geometry, which has to draw its
                    // half on the frame the mesh stops drawing its own. See
                    // `ChunkManager::note_meshed_lids`.
                    let rebuild_due = dynamic_rebuild_due(
                        origin_moved,
                        // ...or a horse: the eye is on its saddle
                        // (`Horseback::rider_feet`), so a horse drawn on
                        // the clock is a horse a frame behind the eye.
                        view_is_carried(riding.is_aboard(), entities.horseback.is_some()),
                        last_rebuild,
                        now,
                    ) | chunks.take_lid_handover()
                        // ...and every frame a felled tree is in the air, and
                        // the one its picture hands over to the mesh on
                        // (`tree_fall`): a trunk drawn at the rebuild clock's
                        // thirty a second tips in steps, and a picture let go
                        // on a frame that was not rebuilt stays a frame too
                        // long over the logs that replaced it.
                        | entities.falls.step(now, |pos| chunks.mesh_on_screen(pos));
                    // How long the moving geometry has stood as it is. What a
                    // chest's lid swings by on the frame it is rebuilt: it is
                    // drawn on this clock, so it moves on this clock, and the
                    // swing takes the same third of a second whether the
                    // clock ticks thirty times a second or the origin moved.
                    let since_rebuild = last_rebuild.map_or(0.0, |last| now.duration_since(last).as_secs_f32());
                    if rebuild_due {
                        last_rebuild = Some(now);
                    }

                    // --- UI ---
                    //
                    // Laid out only when something on it changed, and it
                    // says whether it did -- which is what tells the
                    // renderer to re-upload. See `frame::interface`.
                    debug_stats.split(19);
                    journal.set_detailed_numbers(settings.detailed_numbers);
                    // The map's walk, a point every few blocks while a map
                    // is carried, and its tiles: drawn under a ration of
                    // the frame and on the card before the interface that
                    // places them is laid out (`ui::map_sketch`).
                    if journal.carries_map() {
                        let feet = player.position.as_vec3();
                        journal.explored.walked_to(feet.x.floor() as i32, feet.z.floor() as i32);
                    }
                    journal.set_pixels_per_unit(graphics.size.height as f32 / 2.0);
                    // Every frame, before the journal is laid out or a
                    // finger reaches it: its physical size on a phone,
                    // one on a desktop (`Journal::set_growth`).
                    journal.set_growth(ui::journal::growth_for(ui::widgets::Layout::for_screen(graphics.aspect(), graphics.ui_scale())));
                    journal.prepare_map(player_mark(player.position.as_vec3(), camera.yaw), graphics.aspect(), MAP_TILE_BUDGET);
                    let tiles = journal.take_map_uploads();
                    if !tiles.is_empty() {
                        graphics.upload_map_tiles(&tiles);
                    }
                    // «E — поднять» under the crosshair, while it is on a
                    // thing a hand can take and the hands are free to.
                    let pick_up_hint = frame::interact::pick_up_hint(
                        world_ready && !paused && !death.is_open() && body.downed.is_none(),
                        &camera,
                        &chunks,
                        &entities,
                        &settings.keybinds,
                        settings.language,
                        touch_controls,
                    );
                    let ui_rebuilt = frame::interface::build(
                        now,
                        &settings,
                        &worlds,
                        &graphics,
                        rebuild_due,
                        loading,
                        paused,
                        hud_hidden,
                        touch_controls,
                        debug_panel_allowed,
                        health,
                        max_health,
                        recent_health,
                        breath,
                        nourishment,
                        heat,
                        weather,
                        trimming,
                        &face_layers,
                        info.as_ref(),
                        &notice,
                        &player,
                        &camera,
                        &light,
                        &sky,
                        &inventory,
                        &equipment,
                        body,
                        &input,
                        &entities,
                        &riding,
                        &stamina,
                        &sleep,
                        &rod_hold,
                        arms.draw_power(),
                        arms.throw_charge(),
                        fishing_float,
                        pick_up_hint.as_deref(),
                        &touch,
                        &journal,
                        &chat,
                        &console,
                        &death,
                        &chest_screen,
                        &station_screen,
                        &inventory_screen,
                        &mut menu,
                        &debug_stats,
                        &mut hud_attention,
                        &mut ui_key,
                        &mut ui_vertices,
                    );
                    debug_stats.split(20);

                    // The moving geometry, on the rebuild clock, and the
                    // lamp volume that lights it. See `frame::scene`.
                    frame::scene::build(
                        rebuild_due,
                        since_rebuild,
                        render_origin,
                        world_ready,
                        loading,
                        paused,
                        &face_layers,
                        &light,
                        &camera,
                        &sky,
                        &inventory,
                        &input,
                        &entities,
                        &remote_players,
                        // Not for a camera that is not the player's: the
                        // loading bar, a death, a placed eye
                        // (`PRIMITIVE_EYE`) whose photographs are of the
                        // world and not of whoever stood under it.
                        (logic::own_body::wanted(settings.first_person_body)
                            && world_ready
                            && loading.is_none()
                            && !death.is_open()
                            && forced_eye.is_none())
                        .then_some(&own_body),
                        &particles,
                        &critters,
                        &breeze,
                        &mining,
                        &hand,
                        &death,
                        &inventory_screen,
                        &chest_screen,
                        &station_screen,
                        &journal,
                        console.state.chunk_borders,
                        &mut chunks,
                        &mut graphics,
                        &mut urgent,
                        &mut dirty_set,
                        &mut chunk_versions,
                        &mut dynamic,
                    );
                    debug_stats.split(21);

                    // Everything above was this frame's own work; what
                    // follows is the renderer's. See
                    // `DebugStats::record_phases`.
                    let simulation = now.elapsed();
                    graphics.render(
                        frame,
                        &camera,
                        &params,
                        &Scene {
                            actor_mesh: Some(&dynamic.actor_mesh),
                            figure_shadow_mesh: Some(&dynamic.figure_shadow_mesh),
                            figures_moved: dynamic.figures_moved,
                            own_figure_moved: dynamic.own_figure_moved,
                            own_figure_casts: dynamic.own_figure_casts,
                            entities_moved: dynamic.entities_moved,
                            entity_mesh: Some(&dynamic.entity_mesh),
                            item_mesh: Some(&dynamic.item_mesh),
                            break_mesh: Some(&dynamic.break_mesh),
                            track_mesh: Some(&dynamic.track_mesh),
                            particle_mesh: Some(&dynamic.particle_mesh),
                            particles_behind_water: dynamic.particles_behind_water,
                            hand_mesh: Some(&dynamic.hand_mesh),
                            arms_mesh: Some(&dynamic.arms_mesh),
                            own_held_mesh: Some(&dynamic.own_held_mesh),
                            own_item_mesh: Some(&dynamic.own_item_mesh),
                            own_trunk_mesh: Some(&dynamic.own_trunk_mesh),
                            loading,
                            hotbar: &ui_vertices,
                            ui_changed: ui_rebuilt,
                        },
                    );
                    debug_stats.record_phases(
                        simulation,
                        graphics.encode_time_last_frame,
                        graphics.acquire_time_last_frame,
                        graphics.present_time_last_frame,
                        graphics.gpu_time_last_frame(),
                        graphics.gpu_stage_ms_last_frame(),
                    );
                }

            // FIX: nothing was listening for this, and the game has
            // always claimed it was. `InputState::release_all` says in
            // its own doc comment that it is called when the player
            // "alt-tabs away" -- and it was called when the *cursor*
            // was released, which is not the same event and does not
            // happen when a window loses focus. So a player who
            // alt-tabbed mid-stride came back with the walk key still
            // held: key-up is delivered to whichever window has focus,
            // and that was no longer this one. The player returned to
            // find themselves running into a wall, and the only way out
            // was to press and release the key again.
            platform::Event::Focused(false) => {
                input.release_all();
                touch.release_all();
                pointer.release();
                // ...and the map, for the same reason: a button let go
                // over another window is a release this one never hears,
                // and the map would come back stuck to a free mouse.
                journal.release();
            }

            // **Ask again for whatever the interface already wanted.**
            //
            // The keyboard is requested on an edge -- when the answer to
            // "is something taking text" changes -- which is right,
            // because asking every frame is asking sixty times a second
            // for a thing that has not moved. What it misses is that the
            // edge can fall at a moment when the request cannot be
            // granted: Android refuses to raise a keyboard for a window
            // that does not have focus, and this game opens straight
            // onto whichever screen it was last on, text field and all.
            // So the one request went out on the first frame, before the
            // activity had focus, and was dropped without a word -- and
            // nothing asked again, because as far as the edge was
            // concerned the keyboard was already up.
            //
            // Forgetting what the platform is holding rather than
            // calling directly: the next `AboutToWait` re-reads what the
            // interface actually wants, which is one place deciding it
            // rather than two.
            platform::Event::Focused(true) => {
                ime.forget();
            }

            // The activity is going away and the surface with it.
            //
            // Two things to do. The fingers are forgotten for the same
            // reason focus loss forgets them, and more urgently: on a
            // phone there is no key to press again to clear a stuck
            // one. And the renderer is told it has nothing to draw
            // into -- Android destroys the native window here, and
            // every frame attempted against a dead surface is an error
            // logged sixty times a second for as long as the player is
            // reading their messages.
            platform::Event::Suspended => {
                // **The world goes to disk here, and this is the only
                // warning there will be.**
                //
                // `Suspended` is the last thing Android delivers before
                // the activity is destroyed, before a low-memory kill,
                // and before the watchdog kills a process that stopped
                // answering -- and not one of those three ever delivers
                // anything afterwards. A world saved only on the way out
                // of the pause menu is a world lost every time the
                // player takes a call, and that is what was happening:
                // the saves directory on a phone that had been played in
                // held a world with no edits in it at all.
                //
                // Synchronously, on this thread, and never spawned onto
                // the runtime: the process can stop existing the moment
                // `onStop` returns, and a save that was still being
                // waited on somewhere else is a save that did not
                // happen.
                //
                // The server is *not* taken or stopped -- checking a
                // message must not end the session. `/save` is the same
                // command the console runs and reaches
                // `save_everything`: profiles, world, chests, fires and
                // racks.
                if let Some(server) = local_server.as_ref() {
                    for line in server.console_command("/save") {
                        println!("{line}");
                    }
                }
                // ...and the map of it, for the same reason: this is the
                // last word Android gives, and a walk that was never
                // written down is a walk the map forgets.
                journal.save_map();
                // ...and then held still until the player is back. Not
                // left ticking in the background: the loop stops here
                // (`winit_backend::run_inner` blocks without a surface),
                // so nothing answers the server's keepalives or drains
                // what it sends, and a world that went on would time its
                // only player out -- which is what "internal server error
                // on minimising" was. See `Server::set_paused`; the frame
                // that draws again lets it go.
                if let Some(server) = local_server.as_ref() {
                    server.set_paused(true);
                }
                input.release_all();
                touch.release_all();
                pointer.release();
                // ...and the speaker, which nothing else stops. The
                // frame loop blocks here and the audio callback does
                // not: Android goes on asking the mixer for buffers
                // while the game is off the screen, and the mixer goes
                // on answering with the music that was playing. See
                // `Audio::set_suspended`.
                audio.set_suspended(true);
                graphics.surface_lost();
            }

            // ...and a *new* window on the way back, not the old one.
            //
            // This is the half that is easy to miss, because on a
            // desktop it never happens: the surface is as long-lived as
            // the process. On Android an activity that has been away
            // comes back with a different native window, so the old
            // surface names something that no longer exists -- and a
            // game that only handled `Suspended` would resume to a
            // black screen it could never recover from.
            //
            // Only the surface is rebuilt. The device, the pipelines
            // and every chunk mesh already on the card are untouched,
            // so glancing at a notification costs a frame rather than a
            // reload of the world.
            platform::Event::Resumed => {
                audio.set_suspended(false);
                if let Err(e) = graphics.recreate_surface(window.raw(), window.size()) {
                    crash::report_fatal("the display could not be reattached", &e);
                    quit!();
                }
                camera.aspect = graphics.aspect();
            }

            platform::Event::MouseMotion { dx, dy } => {
                if input.mouse_grabbed {
                    input.accumulate_mouse(dx, dy);
                }
            }

            platform::Event::AboutToWait => {
                // The scripted run of the text path, if one was asked
                // for. Before the keyboard sync below rather than after,
                // because each step is meant to be picked up by the
                // sync on the frame it happens. See `ime_probe`.
                if let Some(probe) = ime_probe.as_ref() {
                    let elapsed = ime_probe_started.elapsed();
                    match ime_probe_step {
                        // Nothing until there is a menu to open a form
                        // on. The game comes up on whichever screen it
                        // was last on, and that can be a world.
                        0 if elapsed >= Duration::from_secs(3) => {
                            if net.is_some() && !paused {
                                println!(
                                    "[ime-probe] waiting: the game is in a world, not the menu"
                                );
                            } else {
                                println!("[ime-probe] opening the new-world form");
                                menu.apply(Action::NewWorld);
                                ime_probe_step = 1;
                            }
                        }
                        // The name, all but its last character, so that
                        // the editor and the mirror are agreed on
                        // something before the interesting frame.
                        1 if elapsed >= Duration::from_secs(5) => {
                            let mut stem: String = probe.name.chars().collect();
                            if probe.seed.is_some() {
                                stem.pop();
                            }
                            println!("[ime-probe] committing {stem:?} as an input method would");
                            window.set_ime_text(&stem);
                            ime_probe_step = 2;
                        }
                        // **The frame the seed bug lived on**, and it
                        // has to be one frame. The input method's copy
                        // is polled rather than delivered, so a
                        // character committed between two frames arrives
                        // on the *same* frame as the tap that moved the
                        // focus -- and the mirror, which had no idea
                        // whose text it was holding, read it as
                        // something typed into the box just tapped.
                        // Committing and focusing separately would let
                        // the game off exactly the hook this is for.
                        2 if elapsed >= Duration::from_secs(7) => {
                            if probe.seed.is_some() {
                                println!(
                                    "[ime-probe] committing {:?} and tapping the seed box                                      on the same frame",
                                    probe.name,
                                );
                                window.set_ime_text(&probe.name);
                                // **The three things a press on that box
                                // does, in the order the mouse arm does
                                // them**, because the one thing this
                                // hook cannot do is produce a finger:
                                // the editor is read before the focus
                                // moves, the menu takes the action, and
                                // the frame loop answers it. Skipping
                                // the first would let the probe pass
                                // against a game that still loses the
                                // last letter of the name; skipping the
                                // third would let it pass against one
                                // that never asks for a keyboard.
                                reconcile_the_editor(
                                    &mut ime, &window, &mut menu, &mut chat, traced,
                                );
                                let tap = Action::Focus(menu::Field::Seed);
                                menu.apply(tap.clone());
                                handle_action! { tap }
                            }
                            ime_probe_step = 3;
                        }
                        3 if elapsed >= Duration::from_secs(9) => {
                            if let Some(seed) = probe.seed.as_deref() {
                                println!("[ime-probe] committing {seed:?} into the seed box");
                                window.set_ime_text(seed);
                            }
                            ime_probe_step = 4;
                        }
                        4 if elapsed >= Duration::from_secs(11) => {
                            // Both fields, always, because the failure
                            // this catches moves text from one to the
                            // other: a name that lost its last
                            // character is the same bug as a seed that
                            // gained one.
                            println!(
                                "[ime-probe] the name holds {:?} and the seed {:?}",
                                menu.name_input.text(),
                                menu.seed_input.text(),
                            );
                            handle_action! { Action::CreateWorld }
                            ime_probe_step = 5;
                        }
                        // **...and landed, the way Escape on the orbit
                        // does.** A new world on a planet's scale opens on
                        // the orbit ("where to land"), not in the world,
                        // and the probe used to stop there: the run sat on
                        // a turning globe until its bench ran out, and a
                        // check of the first minutes in a new world could
                        // not get into one. The world's own search picks
                        // the place, which is what a player who does not
                        // care where they land is given.
                        5 if elapsed >= Duration::from_secs(13) => {
                            let world = menu.orbit.as_ref().map(|orbit| orbit.world);
                            if let (true, Some(world)) = (menu.screen == Screen::Orbit, world) {
                                println!("[ime-probe] landing anywhere from the orbit");
                                let land = Action::LandAnywhere(world);
                                menu.apply(land.clone());
                                handle_action! { land }
                            }
                            ime_probe_step = 6;
                        }
                        _ => {}
                    }
                }
                // Whether the platform's own editor holds the focused
                // field, told to the menu once a frame: it decides
                // whether a tap in a field may move the caret. See
                // `Menu::place_caret_under_cursor`.
                menu.set_ime_owns_text(menu.accepts_text() && window.ime_owns_text());
                // Two copies of one text field, reconciled once a
                // frame. All of the thinking is in `ui::ime`; what is
                // left here is asking the platform and doing what it
                // is told, which is the only part that needs a window.
                reconcile_the_editor(&mut ime, &window, &mut menu, &mut chat, traced);
                if net.is_some() {
                    hold_the_world(local_server.as_ref(), last_world_frame.elapsed());
                }
                window.request_redraw()
            }

            _ => {}
        }
    })?;

    Ok(())
}

/// How much of this frame chunk streaming may take.
///
/// The configured budgets are milliseconds of *main-thread* work per
/// frame -- 3 for integrating arrived chunks, 4 for handing chunks to
/// the mesher. On a 60 Hz frame that pair is nearly half of it, and
/// terrain arriving while the player walks turned into a visible hitch
/// every few frames.
///
/// Capping them at a share of the frame the machine is actually
/// achieving keeps the hitch proportional to the frame instead of
/// fixed. On a fast machine it also *raises* throughput: two hundred
/// small slices a second is more work than sixty large ones.
///
/// While the world is still loading the cap is off. There is nothing to
/// be smooth for yet, and the full budget is what gets the player into
/// the world sooner.
fn streaming_budget(configured_ms: f32, frame_seconds: f32, world_ready: bool) -> f32 {
    /// Share of a frame streaming may spend.
    const SHARE: f32 = 0.30;
    /// ...but never so little that streaming stops making progress on a
    /// machine running at three hundred frames a second.
    const FLOOR_MS: f32 = 0.5;

    if !world_ready {
        return configured_ms;
    }
    configured_ms.min((frame_seconds * 1000.0 * SHARE).max(FLOOR_MS))
}

/// Longest slice of time physics is allowed to advance in one go.
///
/// Sixty a second: fine enough that nothing moves more than a fraction
/// of a block per step at any speed the game can produce, coarse enough
/// that a fast machine still runs one step per frame.
const PHYSICS_STEP: f32 = 1.0 / 60.0;

/// Shuts the chat box and decides who gets the cursor back.
///
/// Not simply "grab": the box can be closed while something else wants
/// the pointer loose, and handing it back to the world with the pause
/// menu up leaves a menu nobody can click.
/// Puts the pointer wherever it now is, on whichever screen owns it.
///
/// One place rather than two, because two callers ask the same question
/// for different reasons: a mouse that moved, and a finger that landed.
/// `None` means the pointer has left -- a finger lifted, a cursor gone
/// out of the window -- and every screen reads that as "nothing is
/// hovered".
///
/// The order is the order the screens sit in: a pause menu is over a
/// death screen is over a chest is over the pack. Only one can have it,
/// and it is the topmost.
#[allow(clippy::too_many_arguments)]
/// Hands the pointer to whichever screen is in front of it, in that
/// screen's own coordinates.
///
/// **Where the aspect divide's inverse now lives.** Each centred screen
/// is grown by what fits *it* (see `widgets::Layout::fit`), so there is
/// no longer one number a click can be divided by on the way in. It is
/// divided here instead, per screen, against the same extent the frame
/// loop grew that screen's geometry by -- which is what keeps a button
/// clickable where it is drawn. `Layout::hit` is the one place that
/// division is written, and it is tested against `scale_about`.
///
/// The menu is the exception and takes the point untouched: it is laid
/// out for the window rather than drawn for a desktop and multiplied.
fn place_cursor(
    at: Option<(f32, f32)>,
    in_menu: bool,
    layout: widgets::Layout,
    menu: &mut Menu,
    chest_screen: &mut chest_screen::ChestScreen,
    station_screen: &mut station_screen::StationScreen,
    inventory_screen: &mut inventory_screen::InventoryScreen,
) {
    let into = |scale| at.map(|point| layout.hit(point, scale));
    if in_menu {
        menu.set_cursor(at);
    } else if station_screen.is_open() {
        station_screen.set_cursor(into(station_screen.grow_by(layout)));
    } else if chest_screen.is_open() {
        chest_screen.set_cursor(into(chest_screen.grow_by(layout)));
    } else if inventory_screen.open {
        // The pack's rail follows the window, and a click has to be read
        // off the rail it will be drawn on. See `inventory_screen::Rail`.
        inventory_screen::lay_out_for(layout);
        inventory_screen.set_cursor(into(inventory_screen::grow_by(layout)));
    }
}

/// One pass of the mirror, for the two places that need one.
///
/// The frame loop reconciles once at `AboutToWait`, which is the right
/// place for a poll. The other caller is the mouse press, which has to
/// read the editor *before* it can move the focus -- see the call site.
/// A function rather than a second copy, because two copies of "who
/// changed the text" is how the two would come to disagree.
fn reconcile_the_editor(
    ime: &mut ime::Mirror,
    window: &dyn platform::Window,
    menu: &mut Menu,
    chat: &mut chat::Chat,
    traced: bool,
) {
    let mut typing = ime::Typing { menu, chat };
    let editor = typing.focused().and_then(|_| window.ime_text());
    let request = ime.sync(&mut typing, editor.as_deref(), traced);
    for note in &request.notes {
        println!("{note}");
    }
    if let Some(up) = request.keyboard {
        window.set_ime_visible(up);
    }
    if let Some(text) = &request.editor {
        window.set_ime_text(text);
    }
}

/// Sends the line typed in the chat box -- as chat, or, when the box was
/// asking for a mark's name, as that mark's name (see `Chat::open_naming`).
/// One function for the Enter key and the touch box's send button, so the
/// two cannot come to disagree about where a name goes.
fn submit_chat(
    chat: &mut chat::Chat,
    net: Option<&network::NetworkHandle>,
    debug_stats: &mut DebugStats,
) {
    let naming = chat.naming();
    match (chat.submit(), naming, net) {
        // **The name goes to the server**, which holds this player's
        // marks: it is written into their profile and comes back on the
        // next `Trail`. It used to be written straight onto a map the
        // client owned, and that map is gone.
        (Some(name), Some(at), Some(net)) => {
            net.send(ClientMessage::NameMark {
                global_x: at.0,
                global_y: at.1,
                global_z: at.2,
                name,
            });
            debug_stats.network_messages_out_this_second += 1;
        }
        (Some(line), None, Some(net)) => {
            net.send(ClientMessage::Chat(line));
            debug_stats.network_messages_out_this_second += 1;
        }
        _ => {}
    }
}

fn close_chat(
    chat: &mut chat::Chat,
    window: &dyn platform::Window,
    input: &mut input::InputState,
    paused: bool,
) {
    chat.close();
    // The on-screen keyboard goes away with the box it was typing
    // into. A no-op on a desktop; on a phone, leaving it up would
    // cover half the world.
    window.set_ime_visible(false);
    if !paused {
        grab_cursor(window, input);
    }
}

/// Everything the shaders need for this frame, derived from the
/// server-synced sky plus local render settings.
#[allow(clippy::too_many_arguments)]
/// The handful of facts about where the eye *is* that a frame's
/// parameters depend on.
///
/// Together rather than as four more arguments, and the reason is
/// arithmetic: `frame_params` began at six arguments and grew to ten as
/// the water, the caves, the hurt flash and the torch each turned out
/// to change how a frame is lit. Ten positional arguments, four of them
/// `bool` and `f32`, is a call nobody can read and two can be swapped
/// in without the compiler noticing.
///
/// These four and not the others because they are the ones that answer
/// one question -- what is the player standing in, and what are they
/// carrying. The settings, the sky and the render distance are facts
/// about the *world*, and putting them in the same bag would be tidying
/// rather than grouping.
struct Eye {
    underwater: bool,
    /// **Which water**, where `underwater` is true.
    ///
    /// The murk a swimmer sees is that water's own colour now
    /// (`water::WaterTint::murk`) rather than one teal for the world, and
    /// the fog is where it is decided -- so the eye has to arrive carrying
    /// it. Always filled in, even out of the water, because the thing that
    /// reads it is a `then_some` and a colour nobody looks at costs two
    /// noise samples a frame.
    water: crate::engine::water::WaterTint,
    /// Cells of water over the eye, for how dark the murk is down there
    /// (`Fog::go_deeper`). Nought out of the water.
    overhead: f32,
    /// How much of the sky is shut out where the eye is, 0..1, already
    /// settled over time by `fog::Underground`.
    underground: f32,
    /// How thick the smoke of a closed room is where the eye is, 0..1,
    /// already eased. See `Fog::fill_with_smoke`.
    smoke: f32,
    /// How thick the dawn mist on this ground is, 0..1
    /// (`weather::dawn_mist`).
    ///
    /// **A place rather than a sky**: it wants sodden ground and the
    /// hour the ground is colder than the air, so it is worked out from
    /// the humidity under the player's feet and the clock, and it owes
    /// nothing to what the weather is doing. A bog at first light is the
    /// one country in the game that is *harder to cross* than it looks,
    /// and this is the whole of how a player is told.
    mist: f32,
    health_fraction: f32,
    /// What is in the player's hand, so a lit torch can light the world
    /// around them. See `FrameParams::carried_light`.
    held: Option<primitive_shared::types::BlockId>,
}

/// What the camera is to be shown in the hand, which is normally just
/// what the player is holding.
///
/// **`PRIMITIVE_HOLD=<block>` overrides it, and only for the drawing.**
/// A hook rather than a convenience, on the rule CLAUDE.md states: what
/// cannot be reached from the environment cannot be checked unattended.
/// A held item is a grip, a scale, a flame quad and -- for a lit torch
/// -- the light it throws on the ground, and photographing any of that
/// meant `/give`, which is operator-only, in a singleplayer world that
/// has no operator.
///
/// It changes *what is drawn* and nothing else: the inventory belongs
/// to the server and is not touched, so this cannot desync anything or
/// put an item in a save. What the player is really holding is what
/// they mine with a moment later.
///
/// **Both the model and the light go through here**, because the first
/// draft fed only the model and the photograph came back with a torch
/// burning in the hand and a meadow as dark as it was without one --
/// which looks exactly like a broken shader and was a broken hook.
///
/// Read once. The variable cannot change while the game runs, and this
/// is asked twice a frame.
fn shown_in_hand(
    held: Option<primitive_shared::types::BlockId>,
) -> Option<primitive_shared::types::BlockId> {
    static OVERRIDE: std::sync::OnceLock<Option<primitive_shared::types::BlockId>> =
        std::sync::OnceLock::new();
    OVERRIDE
        .get_or_init(|| {
            let name = std::env::var("PRIMITIVE_HOLD").ok()?;
            let name = name.trim().to_string();
            if name.is_empty() {
                return None;
            }
            let found = primitive_shared::types::ALL_BLOCK_IDS
                .iter()
                .find(|(_, known)| *known == name)
                .map(|&(id, _)| id);
            if found.is_none() {
                println!("[hold] no block called {name:?}");
            }
            found
        })
        .or(held)
}

/// Which phase of a blow the hand is to be held at, for a photograph.
///
/// **`PRIMITIVE_SWING=<0..1>`.** A blow is under a third of a second
/// long and starts when the player clicks, so `PRIMITIVE_SHOT` -- which
/// photographs a frame at a chosen second -- can only ever catch a hand
/// at rest. Every pose *inside* a blow, which is where an animation is
/// right or wrong, was reachable only with a finger on a mouse button.
///
/// A phase and not a flag, because the frame rate is the enemy here: at
/// a thousand frames a second a sweep of sixteen shots covers a
/// sixtieth of one blow, so "keep swinging and photograph every frame"
/// photographs the same pose sixteen times. `PRIMITIVE_SWING=0.42` is
/// the moment a thrust lands, every time, on any machine.
///
/// It moves the *arm* and nothing else: no block is broken, nothing is
/// sent to the server, and the ray under the crosshair is the untouched
/// camera's -- the hand's geometry lives in a space of its own and
/// touches nothing the ray is built from. See
/// `camera::tests::the_bob_moves_the_picture_and_never_the_ray_the_crosshair_casts`,
/// which is the same property for the other thing that moves the view.
fn photographed_swing() -> Option<f32> {
    static PHASE: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    *PHASE.get_or_init(|| {
        let raw = std::env::var("PRIMITIVE_SWING").ok()?;
        let phase: f32 = raw.trim().parse().ok()?;
        if !phase.is_finite() || !(0.0..=1.0).contains(&phase) {
            println!("[swing] PRIMITIVE_SWING wants a phase of a blow, 0 to 1");
            return None;
        }
        Some(phase)
    })
}

/// Is the player to bleed on a timer for a photograph?
///
/// **`PRIMITIVE_BLEED=1`.** Blood, and the marks it leaves on the
/// ground, happen when something takes damage -- and taking damage on
/// purpose means finding a wolf, letting it bite, and holding still
/// while it does. That is a hand-run experiment nobody can repeat,
/// which is exactly what this project's rule says to replace with a
/// hook.
///
/// It emits the same burst the `Health` message does, at the same place
/// on the player's own body, every [`BLEED_EVERY`] seconds. Nothing
/// about the world or the player's health is touched: this is a
/// drawing, not damage.
fn bleeding_for_a_photograph() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("PRIMITIVE_BLEED")
            .map(|value| matches!(value.trim(), "1" | "true" | "yes"))
            .unwrap_or(false)
    })
}

/// How often `PRIMITIVE_BLEED` throws a burst.
///
/// Slower than a wolf and fast enough to have laid several marks by the
/// time a screenshot is due: at three quarters of a second a shot taken
/// six seconds in has eight blows' worth of spatter under the player,
/// which is a picture of the budget as well as of the effect.
const BLEED_EVERY: f32 = 0.75;

/// What is coming down on the column a player is standing in.
///
/// **One door**, because two callers need the same answer in the same
/// frame -- what the particles draw and what the F3 line says -- and a
/// second copy of the season's snow line is exactly the mistake
/// `weather::SNOW_TEMPERATURE` is a monument to. Everything it reads is
/// a pure function of the seed, the clock and the sky the server sent,
/// so it costs four noise samples and nothing else.
fn falling_on(
    worldgen: &primitive_shared::worldgen::WorldGen,
    sky: &Sky,
    weather: primitive_shared::weather::Weather,
    feet: glam::DVec3,
) -> (primitive_shared::weather::Precipitation, f32) {
    let (warmth, wetness) = worldgen.climate_at(
        feet.x.floor() as i32,
        feet.y.floor() as i32,
        feet.z.floor() as i32,
    );
    // The season's snow line and the latitude's: a tropical winter is no
    // winter, and rain in the tropics must not turn to snow because the
    // calendar says January. See `season::falls_as_snow_with_swing`.
    let snowing = primitive_shared::season::falls_as_snow_with_swing(
        warmth,
        sky.world_days(),
        primitive_shared::season::seasonal_swing(worldgen.latitude_degrees(feet.z.floor() as i32)),
    );
    (
        primitive_shared::weather::Precipitation::of(weather, snowing, warmth, wetness),
        wetness,
    )
}

fn frame_params(
    settings: &ClientSettings,
    sky: &Sky,
    render_distance: i32,
    // How far the streamed disc reaches, in blocks. The fog is clamped
    // to it so the fade is finished before the terrain is -- see
    // `Fog::clamp_to`. Infinite where there is no world to stream, which
    // is the menu.
    loaded_radius: f32,
    fog_enabled: bool,
    render_origin: Vec3,
    eye: Eye,
) -> FrameParams {
    let Eye { underwater, water, overhead, underground, smoke, mist, health_fraction, held } = eye;
    // What distance looks like this frame, worked out in one place --
    // see `engine::fog`, which exists because the colour, the range and
    // the underwater case used to live in three files that each held a
    // third of the answer.
    let mut fog =
        fog::Fog::for_frame(settings, sky, render_distance, fog_enabled, underwater.then_some(water));
    // Before the clamp, because both only ever pull the fade *in* and
    // the clamp is the one that knows where the streamed world stops:
    // taking the cave's twenty-four blocks and then letting the disc
    // push them back out would be a fog that ends past the terrain,
    // which is the line round the edge of the world all over again.
    fog.go_deeper(overhead);
    fog.go_underground(underground);
    fog.fill_with_smoke(smoke);
    // ...and the mist over a bog at first light, on the same terms: it
    // only ever pulls the fade in, and it is before the clamp for the
    // clamp's reason.
    //
    // **Thinned by whatever is over the player's head**, which is the
    // same number the cave fog is settled by: a mist lies on the ground
    // under the open sky, and one that filled a mine under a marsh would
    // be a cave that fogs up at dawn.
    fog.lie_as_mist(mist * (1.0 - underground).clamp(0.0, 1.0));
    fog.clamp_to(loaded_radius);

    FrameParams {
        sun_direction: sky.sun_direction(),
        sun_intensity: sky.sun_intensity(),
        // Hue only -- how bright it is, is the line above. See
        // `Sky::sun_color` for why the two are kept apart, and
        // `Sky::sun_color_for` for why the step changes the ramp.
        sun_color: sky.sun_color_for(settings.lighting),
        fill_color: sky.fill_color_for(settings.lighting),
        // Off the fog rather than off the sky, because the fog is what
        // knows the eye is under water or under ground -- where there is
        // no horizon for a sunset to be on.
        horizon_glow: fog.glow,
        sun_haze: fog.haze,
        fog_color: fog.color,
        fog_start: fog.start,
        fog_end: fog.end,
        // What is drawn, as opposed to what fades: see `view_distance`.
        // Taken from the render distance actually in force, which is
        // the player's setting capped by what the server streams --
        // never from the fog, which the player can switch off.
        view_distance: (render_distance as f32) * 16.0,
        ambient: settings.ambient_light,
        // **The one light that walks.** Read off what is actually in the
        // hand rather than off a flag somebody has to remember to clear:
        // a torch that went out is a different block, so putting it out
        // and putting this to zero are the same event and cannot come
        // apart. The strength is the block's own `emission` **in
        // levels** -- the same number the fire would pour into the light
        // map if a torch were ever placed, handed over unscaled because
        // the shader falls off by one level a block exactly as the map
        // floods. Divide it here and the reach stops meaning anything.
        // **`PRIMITIVE_SPECKS=1` turns the world flat black on white.**
        // A hook rather than a setting, on the rule CLAUDE.md states:
        // what cannot be reached from the environment cannot be checked
        // unattended. See `FrameParams::speck_hunt` for what it draws
        // and why the three instruments before it measured the sky.
        speck_hunt: {
            static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            *ON.get_or_init(|| std::env::var("PRIMITIVE_SPECKS").is_ok())
        },
        // A tarred torch at full strength, a twist of fibre dimmer
        // (`types::carried_light`).
        carried_light: held.map_or(0.0, |block| f32::from(primitive_shared::types::carried_light(block))),
        block_light_boost: settings.block_light_boost,
        ao_strength: settings.ambient_occlusion,
        fog_enabled: fog.enabled,
        underwater: fog.underwater,
        fog_cull_distance: fog.cull_distance(),
        time_of_day: sky.time_of_day,
        cloudiness: settings.cloudiness,
        overcast: sky.overcast(),
        // What the ground is wet by: rain that has actually arrived, not a
        // deck that has only just closed. See `FrameParams::rain`.
        rain: sky.rain_arrived(),
        render_origin,
        hurt: hurt_from(health_fraction),
        elapsed_seconds: sky.elapsed(),
        cloud_drift: sky.cloud_drift(),
        detail_distance: settings.detail_distance,
        // Where the moon is and how dark its night is: `primitive_shared::moon`.
        moon: sky.moon_uniform(),
        // **The wind the rain slants in and the clouds run with**, bending
        // the grass: one wind, so a player reading the meadow reads the
        // weather (`engine::sway`). Under water and under ground the eye
        // sees no meadow, and the wind is left to blow; the plants in a cave
        // mouth still move, which is what a cave mouth looks like.
        breeze: crate::engine::sway::Breeze::at(
            primitive_shared::raft::wind(sky.world_days(), sky.weather()),
            settings.wind_sway,
            [f64::from(render_origin.x), f64::from(render_origin.y), f64::from(render_origin.z)],
            f64::from(sky.elapsed()),
        ),
        blade_line: settings.grass_reach.fade_line(),
        // Flat here, and set by the one caller that knows the planet
        // (`engine::curvature`): the menu's backdrop has no world to be round.
        curvature: 0.0,
        // The equator's sky, and set again by the caller that knows where on
        // the planet the player stands; the menu's backdrop has no latitude.
        stars: sky.star_uniform(None),
        // Nothing hot until the caller that knows the air and the fires
        // says so (`engine::haze`); the menu's backdrop never shimmers.
        heat_haze: crate::engine::haze::Haze::default(),
        sun_fx: crate::engine::sun_fx::SunFx::default(),
        // Found by the frame loop, which has the blocks: see where it is set.
        water_plane: None,
    }
}

/// How far the player may walk before the frame's origin moves with
/// them, in blocks.
///
/// Sixty-four. The two costs pull opposite ways: a bigger step means
/// larger numbers reaching the card (at 64 the worst case is a few
/// hundred, which an `f32` holds to a thousandth of a millimetre), and a
/// smaller one means the moving geometry is rebuilt more often than it
/// otherwise would be. Sixty-four blocks is four chunks -- rare enough
/// that the forced rebuild is lost among the ones the clock was going to
/// ask for anyway.
const ORIGIN_STEP: f32 = 64.0;

/// Tells the server whether this player is swinging at a block, for the
/// figure everybody else sees (`ClientMessage::Digging`).
///
/// **On change, and again every [`DIGGING_REPEAT`] while it lasts.** The
/// server lets a swing lapse (`players::DIGGING_LAPSES_AFTER`) so a client
/// that vanished mid-swing does not leave a figure hammering at nothing; the
/// repeat is what keeps an honest one swinging through a lost message. Sent
/// every frame it would be sixty messages a second for one flag.
#[derive(Default)]
struct DigSignal {
    told: bool,
    last_sent: Option<Instant>,
}

/// How often a swing that is still going is said again. A third of the time
/// the server waits before letting it lapse.
const DIGGING_REPEAT: Duration = Duration::from_millis(500);

impl DigSignal {
    /// What to send this frame, if anything.
    fn frame(&mut self, now: Instant, digging: bool) -> Option<bool> {
        let again = digging
            && self
                .last_sent
                .is_none_or(|last| now.saturating_duration_since(last) >= DIGGING_REPEAT);
        if digging == self.told && !again {
            return None;
        }
        self.told = digging;
        self.last_sent = Some(now);
        Some(digging)
    }
}

#[cfg(test)]
mod hold_tests {
    use super::*;

    #[test]
    fn the_world_is_held_while_the_frame_does_not_run_and_let_go_when_it_does() {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let settings = primitive_server::settings::ServerSettings {
            bind_addr: "127.0.0.1:0".to_string(),
            world_dir: String::new(),
            plugin_dir: String::new(),
            mod_dir: String::new(),
            stats_interval_secs: 0.0,
            ..Default::default()
        };
        let server = runtime
            .block_on(primitive_server::start(settings, primitive_server::RunOptions::embedded()))
            .unwrap();
        // One refused image is not a pause: the clock must not stop for it.
        hold_the_world(Some(&server), Duration::from_millis(100));
        assert!(!server.is_paused());
        hold_the_world(Some(&server), Duration::from_secs(3));
        assert!(server.is_paused(), "a frame three seconds gone did not hold the world");
        hold_the_world(Some(&server), Duration::ZERO);
        assert!(!server.is_paused(), "drawing again did not let the world go");
        hold_the_world(None, Duration::from_secs(3));
        runtime.block_on(server.stop());
    }
}

#[cfg(test)]
mod dig_signal_tests {
    use super::*;

    #[test]
    fn digging_is_told_when_it_starts_again_while_it_lasts_and_when_it_stops() {
        let start = Instant::now();
        let frame = Duration::from_millis(16);
        let mut signal = DigSignal::default();
        assert_eq!(signal.frame(start, false), None, "standing still was reported");
        assert_eq!(signal.frame(start, true), Some(true), "a swing starting was not told");
        assert_eq!(signal.frame(start + frame, true), None, "a swing was told every frame");
        assert_eq!(
            signal.frame(start + DIGGING_REPEAT, true),
            Some(true),
            "a long swing was never said again, and would lapse on the server"
        );
        assert_eq!(signal.frame(start + DIGGING_REPEAT + frame, false), Some(false), "stopping was not told");
        assert_eq!(signal.frame(start + DIGGING_REPEAT * 3, false), None, "not digging was repeated");
    }
}

/// Where to draw this frame from, given where the player is and where it
/// was drawn from last.
///
/// **Whole blocks, and sticky.** Whole, so that the offsets built from
/// it are exact and a chunk boundary lands where a chunk boundary is;
/// sticky, so that walking about does not move it every frame and force
/// the entity meshes to be rebuilt every frame with it.
///
/// Measured in `f64`: the eye is kept in it, and the whole blocks this
/// answers are exact in `f32` everywhere a world is (below sixteen million).
fn render_origin_for(at: glam::DVec3, current: Vec3) -> Vec3 {
    if (at - current.as_dvec3()).length_squared() <= f64::from(ORIGIN_STEP * ORIGIN_STEP) {
        return current;
    }
    at.floor().as_vec3()
}

/// Whether the eye is carried by something drawn in the moving geometry --
/// a raft's deck under the feet or a horse's saddle under the seat -- which
/// is every frame a rebuild (`dynamic_rebuild_due`'s `carried`).
fn view_is_carried(aboard_raft: bool, on_horse: bool) -> bool {
    aboard_raft || on_horse
}

/// Whether the moving geometry -- entities, rafts, other players, particles --
/// is built again this frame. See [`DYNAMIC_REBUILD_HZ`].
///
/// **On every frame a raft carries the view**, whatever the clock says. The
/// clock is right for things that move by themselves in front of a camera
/// that is still or walking: an animal drawn as it was a frame ago is where it
/// was a frame ago, and nobody can see that. A deck under a passenger is the
/// other way round. The camera rides the deck as it is *this* frame
/// (`riding::Riding::carry_player`), so a deck drawn as it was a frame ago
/// slides a frame's travel back and forth under the view on every frame past
/// a hundred and twenty a second -- measured over a socket as a deck drawn up
/// to 1.5 cm from the one the feet stood on. The rebuild is paid only while
/// standing on a raft -- **or sitting a horse**, for the same reason and with
/// a worse picture: "лошадь дёргается под игроком при поворотах и просто
/// езде, но при поворотах сильнее". The eye is on the predicted saddle and
/// the rider's own figure is rebuilt every frame (`figures_rebuild_due`),
/// while the horse under both was drawn on this clock, so past a hundred and
/// twenty frames a second every other frame showed the horse where it had
/// been a frame before: a gallop's 7 cm of travel at 144 Hz, back and forth
/// under the eye, and in a bend the horse's head swung across the view by
/// the frame's turn as well. Measured in
/// `a_ridden_horse_drawn_on_the_frame_clock_never_slips_under_the_eye`.
/// Rejected: **the ridden horse moved into the figures' buffer**, which is
/// rebuilt every frame anyway -- the cheaper frame, but a second way of
/// drawing one animal, with its own light and its own tack, for the one the
/// eye is on.
fn dynamic_rebuild_due(origin_moved: bool, carried: bool, last: Option<Instant>, now: Instant) -> bool {
    origin_moved
        || carried
        || last.is_none_or(|last| now.duration_since(last).as_secs_f32() >= 1.0 / DYNAMIC_REBUILD_HZ)
}

/// Whether other players' figures -- and the block outline that rides in
/// their buffer -- are built again this frame: when the moving geometry is
/// (`dynamic_rebuild_due`), and on every frame anybody else is drawn at all.
///
/// "модель игрока рендерится будто в 30 фпс". A figure is played back between
/// snapshots so that it moves on every frame
/// (`remote_players::PLAYBACK_DELAY_TICKS`), and past a hundred and twenty
/// frames a second the clock above still drew it on every other one: 72
/// pictures a second of a walking figure at 144, measured
/// (`what_a_walking_remote_player_looks_like_frame_by_frame`). A person crossing
/// the view is what the eye follows, which is not the bobbing item the clock
/// was set for.
///
/// Two ways were weighed, measured in release on the same machine:
///
/// * *Everything that moves, every frame, while somebody else is near.* What a
///   player carries rides the entities' buffers (`build_held_items_into`), so
///   this is the only way to keep a tool in step with the hand holding it --
///   and those buffers are the animals: 1.08 ms a rebuild for a full field of
///   sixty (`entities::what_a_full_field_costs_a_frame`). At 144 frames a
///   second that is 72 more of them a second, half a millisecond on the average
///   frame of 6.9, for animals nobody asked about.
/// * **The figures alone (chosen).** 0.006 ms a frame for one player, 0.018 for
///   four, 0.080 for sixteen, playback included
///   (`what_drawing_other_players_costs_a_frame`). What it gives up, above 120
///   frames a second only: a tool in somebody else's hand can trail that hand by
///   one frame, three centimetres at a walking pace at 144.
///
/// Singleplayer has nobody else and pays nothing.
fn figures_rebuild_due(dynamic_due: bool, others_drawn: bool) -> bool {
    dynamic_due || others_drawn
}

/// How dark the edges of the screen go, from how much health is left.
///
/// Nothing at all above two thirds: a frame that is always there is not
/// information, it is the picture. Below that it comes in with the
/// square of how far the bar has fallen, so the first sign of it is a
/// hint in the corners and being nearly dead is unmistakable.
///
/// Here rather than in the renderer because it is a design decision
/// about health, and it belongs next to the other ones.
pub(crate) fn hurt_from(health_fraction: f32) -> f32 {
    const STARTS_AT: f32 = 0.65;
    if !health_fraction.is_finite() {
        return 0.0;
    }
    ((STARTS_AT - health_fraction.clamp(0.0, 1.0)) / STARTS_AT).clamp(0.0, 1.0)
}

/// Which way the player is asking to go, as a unit vector.
///
/// A direction only. *How fast* is `input::stick_speed` and the
/// sprint flag, both folded into physics at the call site -- this
/// answers one question so that a keyboard and a thumb can answer it
/// the same way.
/// What tiredness does to a pace, as a multiplier on speed.
///
/// The client's copy of the server's ramp (`survival::tiredness_factor`
/// against `body::EXHAUSTED_SPEED`), and it is a copy for the reason
/// every predicted number is one: the player has to *feel* the slowdown
/// at their own frame rate rather than be corrected into it a fifth of a
/// second later. The server still owns the fatigue itself -- this reads
/// the number it sent.
fn tiredness_speed(fatigue: f32) -> f32 {
    use primitive_shared::body::{EXHAUSTED_SPEED, TIRED_AT};
    if !fatigue.is_finite() || fatigue <= TIRED_AT {
        return 1.0;
    }
    let past = ((fatigue - TIRED_AT) / (1.0 - TIRED_AT)).clamp(0.0, 1.0);
    1.0 - past * (1.0 - EXHAUSTED_SPEED)
}

/// The way the keys (or the stick) walk, across the ground, for a body
/// facing `yaw` -- the camera's, or the body's while the head looks about on
/// its own (`logic::free_look::FreeLook::steering`).
fn wish_direction(
    input: &input::InputState,
    yaw: f32,
    binds: &keybinds::Keybinds,
) -> Vec3 {
    use keybinds::Action;
    let (ahead, right_hand) = steering_axes(yaw);

    // A thumb, if there is one. Checked first and returned from: a
    // device with a stick has no keys to fall through to, and one with
    // keys never sets it.
    if let Some((right, forward)) = input.stick {
        let dir = ahead * forward + right_hand * right;
        return if dir.length_squared() > 0.0 {
            dir.normalize()
        } else {
            Vec3::ZERO
        };
    }

    let mut dir = Vec3::ZERO;
    if input.action_down(binds, Action::Forward) {
        dir += ahead;
    }
    if input.action_down(binds, Action::Back) {
        dir -= ahead;
    }
    if input.action_down(binds, Action::Right) {
        dir += right_hand;
    }
    if input.action_down(binds, Action::Left) {
        dir -= right_hand;
    }
    if dir.length_squared() > 0.0 {
        dir.normalize()
    } else {
        dir
    }
}

/// Ahead and to the right across the ground for a body facing `yaw`: what
/// `Camera::forward_horizontal` and `right_horizontal` are for the camera.
fn steering_axes(yaw: f32) -> (Vec3, Vec3) {
    let ahead = Vec3::new(yaw.cos(), 0.0, yaw.sin());
    (ahead, ahead.cross(Vec3::Y).normalize())
}

/// Takes the pointer, if the platform will give it.
///
/// `mouse_grabbed` is set from what actually happened rather than from
/// what was asked for. A game that believes it has the mouse when it
/// does not turns every cursor movement into a camera spin the player
/// cannot stop -- and on a platform with no pointer at all (a phone),
/// asking is not an error, it is a question with no meaning.
fn grab_cursor(window: &dyn platform::Window, input: &mut input::InputState) {
    input.mouse_grabbed = window.set_cursor_grabbed(true);
}

fn release_cursor(window: &dyn platform::Window, input: &mut input::InputState) {
    window.set_cursor_grabbed(false);
    input.mouse_grabbed = false;
}

/// What a click on a container screen asks the server, or `None` for the
/// one intent that asks nothing (`Close`, which `close_chest` handles).
///
/// **One function, for the frame and the scenarios both.** It was a `match`
/// written inline in the frame, and the scenario harness plays the same
/// clicks: two copies of it would be two answers to "what does a click on
/// SORT send", and a scenario passing on the one the game does not use.
fn chest_intent_message(intent: chest_screen::Intent) -> Option<ClientMessage> {
    use chest_screen::Intent;
    let byte = |n: usize| n.min(u8::MAX as usize) as u8;
    Some(match intent {
        Intent::Move { from, to, half } => ClientMessage::ChestMove {
            from: (from.0, byte(from.1)),
            to: (to.0, byte(to.1)),
            half,
        },
        Intent::MoveSome { from, to, count } => ClientMessage::ChestMoveSome {
            from: (from.0, byte(from.1)),
            to: (to.0, byte(to.1)),
            count: count.min(u32::from(u16::MAX)) as u16,
        },
        Intent::QuickMove(side, slot) => ClientMessage::ChestQuickMove { side, slot: byte(slot) },
        Intent::BulkMove { to_chest } => ClientMessage::ChestBulkMove { to_chest },
        Intent::MoveKind(side, slot) => ClientMessage::ChestMoveKind { side, slot: byte(slot) },
        Intent::Sort => ClientMessage::SortChest,
        Intent::Close => return None,
    })
}

/// What the crosshair is on, as (cell, block in it).
/// Shuts the chest screen and says so.
///
/// The message matters as much as the screen does: until the server
/// hears it, this player is still counted as standing at that chest and
/// is still sent an update every time anyone else changes it.
/// Shuts the station screen and tells the server, which drops the seat it
/// was holding -- and with it any run the player walked out on.
///
/// `close_chest`'s shape, for `close_chest`'s reason: a screen that traps the
/// player when the connection drops traps them at the worst moment, so the
/// local close happens whether or not there is anybody to tell.
fn close_station(
    screen: &mut station_screen::StationScreen,
    net: Option<&network::NetworkHandle>,
    debug_stats: &mut DebugStats,
) {
    if !screen.is_open() {
        return;
    }
    screen.close();
    if let Some(net) = net {
        net.send(ClientMessage::CloseStation);
        debug_stats.network_messages_out_this_second += 1;
    }
}

/// One place where a station gesture becomes a message.
///
/// Three callers -- the click, the space bar and the frame's own poll -- and
/// the shape of what they send must not drift: a run handed in by the timer
/// and a run handed in by the fourth blow are the same message.
fn send_station_intent(
    intent: station_screen::Intent,
    screen: &mut station_screen::StationScreen,
    net: &network::NetworkHandle,
    debug_stats: &mut DebugStats,
    audio: &audio::Audio,
) {
    match intent {
        station_screen::Intent::Begin(job) => {
            audio.play(audio::Sfx::Click);
            net.send(ClientMessage::StationBegin { job });
        }
        station_screen::Intent::Run(presses) => {
            net.send(ClientMessage::StationRun { presses });
        }
        // Handled by the callers, which have the connection to tell as well.
        station_screen::Intent::Close => {
            screen.close();
            net.send(ClientMessage::CloseStation);
        }
    }
    debug_stats.network_messages_out_this_second += 1;
}

fn close_chest(
    screen: &mut chest_screen::ChestScreen,
    net: Option<&network::NetworkHandle>,
    debug_stats: &mut DebugStats,
) {
    if !screen.is_open() {
        return;
    }
    // A jug looked into in the hand was never opened on the server, so
    // there is nothing there to close -- and a `CloseChest` sent for it
    // would shut whatever container the server does think is open.
    let server_side = screen.held_vessel().is_none();
    // Remembered as the player's own doing, so the update the server may
    // already have sent for this container does not open it again before
    // the `CloseChest` below reaches it -- see `ChestScreen::dismissed`.
    screen.close_by_player();
    if let (true, Some(net)) = (server_side, net) {
        net.send(ClientMessage::CloseChest);
        debug_stats.network_messages_out_this_second += 1;
    }
}

/// What the thumbs on the glass hold for the arms: the shield's button, and
/// the act button while it is the bow (`settings::Emits::Guard`,
/// `Emits::Act`, `Touch::is_drawing`), as levels.
fn touch_arms(touch: &platform::touch::Touch, _settings: &settings::ClientSettings) -> frame::arms::Thumbs {
    let layout = touch.layout();
    let held = |emits: settings::Emits| touch.held_slots().any(|slot| layout.buttons.get(slot).is_some_and(|b| b.emits == emits));
    frame::arms::Thumbs { guard: held(settings::Emits::Guard), draw: touch.is_drawing(), throw: touch.is_throwing() }
}

/// Who a blow is aimed at.
///
/// Players before animals, which is the order a swing should resolve in:
/// a person in front of a deer takes the blow, and a deer in front of a
/// wall stops the wall coming apart.
#[derive(Clone, Copy)]
enum Aimed {
    Player(PlayerId),
    Animal(primitive_shared::protocol::EntityId),
}

/// Sends a blow that has just landed.
///
/// Nothing is decided here. How often a blow comes is `hand::Strikes`'s,
/// and reach, damage and whether the target is still alive are the
/// server's, judged against its own positions on arrival.
///
/// **With the look it landed on**: which way the eye was pointed when the
/// blow went in. The server casts it at its own copy of the target and says
/// where on the body it landed (`hit`); nothing else about the blow is the
/// client's to say.
fn send_blow(target: Aimed, look: Vec3, net: &network::NetworkHandle, debug_stats: &mut DebugStats) {
    let aim = [look.x, look.y, look.z];
    net.send(match target {
        Aimed::Player(target) => ClientMessage::AttackAimed { target, aim },
        Aimed::Animal(target) => ClientMessage::AttackEntityAimed { target, aim },
    });
    debug_stats.network_messages_out_this_second += 1;
}

/// The animal under the crosshair that a blow with `held` would reach.
///
/// The twin of `player_under_crosshair`, and it asks the one thing the
/// server cannot: line of sight. The server knows where everything is
/// and nothing about what is between them.
fn animal_under_crosshair(
    entities: &logic::entities::Entities,
    chunks: &ChunkManager,
    camera: &Camera,
    held: Option<primitive_shared::types::BlockId>,
) -> Option<primitive_shared::protocol::EntityId> {
    use primitive_shared::combat;

    let forward = camera.forward();
    // The weapon decides how far the swing carries: a spear is two
    // metres of haft, a knife an arm's length. See `combat::reach_with`.
    let (target, distance) =
        entities.aimed_at(camera.position, forward, combat::reach_with(held))?;
    if physics::raycast_block(chunks, camera.position, forward, distance).is_some() {
        return None;
    }
    Some(target)
}

/// The player under the crosshair that a blow with `held` would reach.
///
/// Whether anyone is there *at all*, not whether a punch is due: the
/// caller keeps mining out of the way on it, and the wall behind someone
/// must not quietly start coming apart in the gaps between swings.
///
/// Line of sight is decided here and not trusted by the server, which
/// knows how far apart two players are and nothing about what is between
/// them. The rate used to be decided here as well, against a `last_swing`
/// instant; it is `hand::Strikes` now, because a thrust that lands late
/// has to be timed from when it started and not from when it was sent.
fn player_under_crosshair(
    players: &RemotePlayers,
    chunks: &ChunkManager,
    camera: &Camera,
    held: Option<primitive_shared::types::BlockId>,
) -> Option<PlayerId> {
    use primitive_shared::combat;

    let forward = camera.forward();
    let (target, distance) =
        players.aimed_at(camera.position, forward, combat::reach_with(held))?;
    // Whatever the ray meets first wins. A punch that lands through a
    // wall is the sort of thing a player remembers about a game.
    if physics::raycast_block(chunks, camera.position, forward, distance).is_some() {
        return None;
    }
    Some(target)
}

/// What the right click is pointed at.
///
/// **Water counts here and nowhere else.** Everything else that casts a
/// ray -- mining, placing, the crack overlay -- must pass straight
/// through a lake to the bed under it; the right click is the one
/// gesture whose answer *is* the lake, because drinking from a river is
/// a right click at a river. See `geometry::block_box_for_aim` for what
/// this cost while it was not true: every drinking rule on the server
/// was unreachable, and the game simply did nothing when a thirsty
/// player clicked at water.
fn aimed_block(chunks: &ChunkManager, camera: &Camera) -> Option<((i32, i32, i32), BlockId)> {
    // **Under water the right click looks through the water**, the pick's
    // way (`aimed_block_to_mine`). A swimmer's ray began in water and stopped
    // at the first cell of it, so a fish trap an arm's length away on the
    // bed could not be emptied from beside it -- the click drank the lake.
    // Only when nothing solid is in reach is the water itself the answer,
    // so a drink is still a click away from the surface as it always was.
    let eye = camera.position;
    let submerged = chunks
        .block_at(eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32)
        .is_some_and(primitive_shared::types::is_liquid);
    if submerged {
        if let Some(hit) = aimed_block_for(chunks, camera, false) {
            return Some(hit);
        }
    }
    aimed_block_for(chunks, camera, true)
}

/// What the swing is pointed at: the same ray, **blind to water**.
///
/// ## The bug this exists to end
///
/// A player reported that nothing can be broken under water. It could not,
/// and the cause is one flag two gestures were sharing. Water was let into
/// the aim ray so that a right click at a river could be a drink -- the
/// comment on [`aimed_block`] says so -- and the pick was aiming down the
/// same ray. Under water, or across the surface of a lake from the bank,
/// that ray stops at the first cell of water; `is_breakable_with` then
/// throws the water away because water is not a thing a pick gets through,
/// and the frame ends with no target at all. No cracks, no progress bar,
/// nothing sent: a player swinging at stone they are standing on, with the
/// game doing nothing and saying nothing.
///
/// The two gestures want opposite answers from the same ray, which is why
/// this is two calls and not a cleverer filter. The right click's answer to
/// "what is in front of me" genuinely *is* the lake. The pick's answer never
/// is -- a ray that stopped at water could not reach the bed under it, and
/// the bed is the whole of what is down there worth breaking.
fn aimed_block_to_mine(chunks: &ChunkManager, camera: &Camera) -> Option<((i32, i32, i32), BlockId)> {
    aimed_block_for(chunks, camera, false)
}

/// Which face of that block the swing is landing on: the step from the
/// block struck to the empty cell in front of it, which is what
/// `dig::Side::from_normal` reads.
///
/// **The same ray, run again, and only on the frame a swing lands.** The
/// alternative is threading the face through `Mining::update` and every
/// one of its forty test call sites, for a value the bar itself has no use
/// for -- what the bar counts is seconds against a block, and which way
/// the digger is facing is not part of that. A raycast is a few dozen cell
/// lookups and this runs once per slice, not once per frame -- and once a
/// frame only while the button is down at a ground that carries blades, where
/// the face decides whether the swing is a mow (`dig::mows`, `frame::hands`).
fn aimed_face_to_mine(chunks: &ChunkManager, camera: &Camera) -> Option<(i8, i8, i8)> {
    let (hit, before) = physics::raycast_block_for(
        chunks,
        camera.position,
        camera.forward(),
        INTERACT_RANGE,
        false,
    )?;
    Some((
        (before.0 - hit.0) as i8,
        (before.1 - hit.1) as i8,
        (before.2 - hit.2) as i8,
    ))
}

fn aimed_block_for(
    chunks: &ChunkManager,
    camera: &Camera,
    include_liquid: bool,
) -> Option<((i32, i32, i32), BlockId)> {
    // **A body is aimed at by its figure**, before the cells the ray walks
    // (`body_in_the_way`): the figure is twice the length of its cell and
    // lies out of it, and a click at what was on screen has to be a click
    // at the body. Anything solid nearer than the figure still wins -- a
    // body behind a wall is behind the wall -- and water does not: a body
    // on the bed of a pool is opened from its bank, where a click at the
    // water in front of it used to be a drink.
    if let Some((distance, cell)) = body_in_the_way(chunks, camera.position, camera.forward(), INTERACT_RANGE) {
        let nearer = physics::raycast_block_for(chunks, camera.position, camera.forward(), distance, false);
        if nearer.is_none_or(|(at, _)| at == cell) {
            if let Some(block) = chunks.block_at(cell.0, cell.1, cell.2) {
                return Some((cell, block));
            }
        }
    }
    let (hit, _) = physics::raycast_block_for(
        chunks,
        camera.position,
        camera.forward(),
        INTERACT_RANGE,
        include_liquid,
    )?;
    let block = chunks.block_at(hit.0, hit.1, hit.2)?;
    Some((hit, block))
}

/// The nearest dead player's figure on this ray and how far along it, as
/// the cell of the body it is (`ChunkManager::body_figures`).
///
/// "мёртвого игрока нельзя открыть": the box a body is walked into and
/// aimed at by is its cell's, half a block high and one across, and the
/// figure drawn on it is a player lying at full length, hip where the feet
/// were -- the head a block out of the cell to one side and the feet out of
/// it to the other. A click at the head or the chest went past the box into
/// the grass beside it and did nothing, and since everybody aims at the
/// middle of what they see, that was most clicks.
///
/// The box is the figure now (`corpse::lie_box`): which way a body lies is
/// the block's, written by the server, and its box and its figure are one
/// answer. **The ray still asks the figure first**, because it walks cells,
/// and a body's head lies in the cell beside its own -- a ray at the head
/// meets that cell, which holds air, and goes on to the grass behind; the
/// body's cell is never asked. Rejected: **the figure squeezed into its
/// cell** -- a player is not a block long, and a body folded to fit is not
/// the body that fell.
fn body_in_the_way(chunks: &ChunkManager, eye: glam::DVec3, dir: Vec3, reach: f32) -> Option<(f32, (i32, i32, i32))> {
    // ...and every carcass, which lies out of its cell along its length the
    // same way (`ChunkManager::carcass_figures`).
    chunks
        .body_figures()
        .chain(chunks.carcass_figures())
        .filter_map(|(cell, (min, max))| {
            let corner = glam::DVec3::new(f64::from(cell.0), f64::from(cell.1), f64::from(cell.2));
            let from = (eye - corner).as_vec3();
            primitive_shared::geometry::ray_hits_box(from.into(), dir.into(), min, max, reach).map(|distance| (distance, cell))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// Asks the server to remove a block the player has finished mining.
///
/// The inventory is told what we *asked* for, not what we got: the drop
/// is only credited when the server confirms the cell became air. See
/// `inventory` for why that distinction matters.
fn request_break(
    chunks: &ChunkManager,
    cell: (i32, i32, i32),
    net: &network::NetworkHandle,
    debug_stats: &mut DebugStats,
) {
    if chunks.block_at(cell.0, cell.1, cell.2).is_none() {
        return; // the chunk went away mid-swing
    }
    // Nothing is credited here. The server drops what the block yields
    // into the world, and it is picked up by hand (`ClientMessage::PickUp`).
    net.send(ClientMessage::SetBlock {
        global_x: cell.0,
        global_y: cell.1,
        global_z: cell.2,
        block_id: BLOCK_AIR,
    });
    // Remembered for the owner's `on_break_confirmed` (`game::asked`).
    game::asked(cell, None);
    debug_stats.network_messages_out_this_second += 1;
}

/// Asks the server to take one slice off a block the player is quarrying.
///
/// **Not a break, and deliberately a different message.** The cell does
/// not become air, nothing drops and the tool is not worn: what the server
/// does with this is work out the next shape itself and write it back
/// (`net::connection::dig_one_slice`). The client predicts none of it --
/// the block changes when a `BlockUpdate` says it has, which is the rule
/// `request_break` states and for the same reason.
fn request_dig(
    chunks: &ChunkManager,
    cell: (i32, i32, i32),
    face: (i8, i8, i8),
    net: &network::NetworkHandle,
    debug_stats: &mut DebugStats,
) {
    if chunks.block_at(cell.0, cell.1, cell.2).is_none() {
        return; // the chunk went away mid-swing
    }
    net.send(ClientMessage::Dig {
        global_x: cell.0,
        global_y: cell.1,
        global_z: cell.2,
        face,
    });
    debug_stats.network_messages_out_this_second += 1;
}

/// Is a lit campfire close enough to work at -- and which workshops are?
///
/// A cube of cells around the player's feet, of exactly the radius the
/// server measures -- see `types::FIRE_WORKING_RANGE`. A scan rather
/// than an index because the volume is seven cells on a side at three
/// metres, which is under four hundred block lookups once a frame, and
/// an index over "where are the fires" is a structure the client would
/// have to keep in step with every block update for the sake of a
/// question asked sixty times a second.
///
/// The distance test is to the *centre* of the fire's cell and from the
/// player's feet, which is what the server does too: two sides using
/// different corners of the same cell is a metre of disagreement, and a
/// metre is the difference between a recipe the menu offers and one the
/// server refuses.
fn fire_within_reach(chunks: &ChunkManager, feet: Vec3) -> primitive_shared::crafting::Heat {
    use primitive_shared::types::{block_kind, BLOCK_BLOOMERY_LIT, BLOCK_KILN_LIT};
    let mut heat = primitive_shared::crafting::Heat::NONE;
    let range = primitive_shared::types::FIRE_WORKING_RANGE;
    let reach = range.ceil() as i32;
    let (fx, fy, fz) = (
        feet.x.floor() as i32,
        feet.y.floor() as i32,
        feet.z.floor() as i32,
    );
    for dy in -reach..=reach {
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let (x, y, z) = (fx + dx, fy + dy, fz + dz);
                let Some(block) = chunks.block_at(x, y, z) else {
                    continue;
                };
                // A workshop is asked in the same pass and by the same
                // distance, because the server asks it that way too
                // (`heat_within_reach`) -- see `crafting::Station::Bench`.
                let workshop = primitive_shared::crafting::Station::of_workshop(block);
                if workshop.is_none() && !primitive_shared::types::is_burning(block) {
                    continue;
                }
                let (ox, oy, oz) = (
                    x as f32 + 0.5 - feet.x,
                    y as f32 + 0.5 - feet.y,
                    z as f32 + 0.5 - feet.z,
                );
                if ox * ox + oy * oy + oz * oz > range * range {
                    continue;
                }
                // Which fire it is decides which recipes light up. Both
                // are kept looking rather than returning at the first
                // hit: a player standing between a campfire and a kiln
                // has both, and the menu has to say so.
                if let Some(station) = workshop {
                    heat = heat.with_workshop(station);
                    continue;
                }
                match block_kind(block) {
                    BLOCK_KILN_LIT => heat.kiln = true,
                    BLOCK_BLOOMERY_LIT => heat.bloomery = true,
                    _ => heat.fire = true,
                }
            }
        }
    }
    heat
}

#[allow(clippy::too_many_arguments)]
fn try_place_block(
    chunks: &ChunkManager,
    camera: &Camera,
    input: &input::InputState,
    player: &Player,
    others: &[glam::DVec3],
    net: &network::NetworkHandle,
    inventory: &Inventory,
    // Told what was asked for, so that the *confirmation* can be
    // animated. See `Mining::note_placed`: nothing is drawn here,
    // because nothing has happened yet.
    mining: &mut mining::Mining,
    debug_stats: &mut DebugStats,
) -> Option<ui::lang::Msg> {
    let (hit, before) = physics::raycast_block(chunks, camera.position, camera.forward(), INTERACT_RANGE)?;
    // An empty slot places nothing. There is no fallback block: the bar
    // shows what you are carrying, and a slot with nothing in it means
    // exactly that.
    let block_id = inventory.block_in(input.hotbar_slot)?;
    // **Building in stages is asked first** (`build`): a handful onto a
    // heap, a brick onto its wall, a rod into a stake. The cell aimed at if
    // the thing held goes *on* it, the cell in front of it if a new heap or
    // wall starts there -- and the server works out the rest (`Build`), so
    // nothing here says what the cell becomes. Before the placeable test,
    // because a handful, a brick and a lump of cob are items and would stop
    // there; and a stick and a stone are placeable, and put on a stake or a
    // footing stone they are building rather than lying down beside it.
    {
        let aimed = chunks.block_at(hit.0, hit.1, hit.2).unwrap_or(BLOCK_AIR);
        let in_front = chunks.block_at(before.0, before.1, before.2).unwrap_or(BLOCK_AIR);
        let cell = if primitive_shared::build::builds_on(aimed, block_id) {
            Some(hit)
        } else if primitive_shared::build::builds_on(in_front, block_id) {
            Some(before)
        } else {
            None
        };
        if let Some(cell) = cell {
            // A panel is woven across the builder's view, so they face it.
            let forward = camera.forward();
            net.send(ClientMessage::Build {
                global_x: cell.0,
                global_y: cell.1,
                global_z: cell.2,
                along_x: forward.z.abs() >= forward.x.abs(),
            });
            debug_stats.network_messages_out_this_second += 1;
            return None;
        }
    }
    // **A lit torch against the side of a block goes on the wall**
    // (`types::on_a_wall`): the torch in the hand becomes the wall torch,
    // and `placed` below turns it to face out of the face that was clicked.
    // Anywhere else a torch is the item it was, and the line after this
    // places nothing.
    let block_id = primitive_shared::types::on_a_wall(block_id, (before.0 - hit.0, before.1 - hit.1, before.2 - hit.2))
        .unwrap_or(block_id);
    // An item is not a block: there is no cell of the world that could
    // hold a handful of fibre. The server refuses this too, but doing
    // it here means right-clicking with one selected does nothing at
    // all, rather than producing an error message a round trip later.
    if !primitive_shared::types::is_placeable(block_id) {
        return None;
    }
    // A tuft of grass is something you build *through*, not against.
    //
    // Now that a ray stops at one -- it has to, or grass could never be
    // broken -- the cell in front of it is where a block would go, and
    // that is a block hanging in the air with a blade of grass behind
    // it. Anything walk-through is replaced instead, which is both what
    // every other game does and what the player is plainly asking for.
    let aimed_at = chunks.block_at(hit.0, hit.1, hit.2).unwrap_or(BLOCK_AIR);
    //
    // A layer of fallen snow is built through the same way
    // (`types::layer_placement` says why): a block aimed at the top of a
    // drift is pressed into it, onto the ground under it. Put in the cell
    // over the drift instead, it packed the drift into a whole block of
    // snow that never thawed.
    let replaces_target =
        primitive_shared::types::is_cross(aimed_at) || primitive_shared::dig::is_snow_layer(aimed_at);

    let target = if replaces_target { hit } else { before };

    // Which way it lies and which way it looks: along the clicked face's
    // axis for a length of timber, toward the placer for anything with a
    // front, out of the clicked face for a shelf held up from the side.
    // One rule in `types::placed` rather than the two it used to be here,
    // one of which could not hang a bracket fungus on half of a trunk.
    // `before` and `hit` differ by exactly one cell along the face's
    // normal, so the face is the difference.
    let block_id = primitive_shared::types::placed(
        block_id,
        camera.yaw,
        (before.0 - hit.0, before.1 - hit.1, before.2 - hit.2),
    );

    // The same question the server will ask, asked here so a placement
    // it would refuse is never sent.
    let occupying = chunks
        .block_at(target.0, target.1, target.2)
        .unwrap_or(BLOCK_AIR);
    primitive_shared::types::layer_placement(occupying, block_id)?;

    // ...and nothing that needs the ground goes in the air. Refused
    // here as well as on the server so the block never flickers into
    // view only to be taken back a round trip later.
    if primitive_shared::types::needs_support(block_id) {
        // The cell that holds it, which is beneath it for everything but
        // a bracket fungus -- see `types::support_at`.
        let (dx, dy, dz) = primitive_shared::types::support_at(block_id);
        let holding = chunks
            .block_at(target.0 + dx, target.1 + dy, target.2 + dz)
            .unwrap_or(BLOCK_AIR);
        if !primitive_shared::types::can_grow_on(block_id, holding)
            || primitive_shared::opuntia::refuses_planting_on(block_id, holding)
        {
            // **Said, not only refused**: a seed held at turf was a click
            // that did nothing, and the one thing it wanted -- a furrow --
            // was not on the screen.
            use primitive_shared::types::{block_kind, BLOCK_COTTON_SEEDS, BLOCK_FARMLAND, BLOCK_MILLET, BLOCK_SEEDS};
            let sown = matches!(block_kind(block_id), BLOCK_SEEDS | BLOCK_COTTON_SEEDS | BLOCK_MILLET);
            return Some(if sown && block_kind(holding) != BLOCK_FARMLAND {
                ui::lang::Msg::SowInAFurrow
            } else {
                ui::lang::Msg::WillNotGrowThere
            });
        }
    }

    // ...and a bed needs its second cell, behind the first, on the same
    // terms. The server refuses it with a reason; asked here as well so a
    // bed that cannot go down is never sent. See `types::BED_HEAD`.
    // ...and a lean-to its fourteen, the server's question asked of what this
    // client can see (`lean_to::partners`): free, nobody in them, and a whole
    // floor under the ground row and under the mouth.
    if primitive_shared::lean_to::is_lean_to(block_id) {
        let floored = |(x, y, z): (i32, i32, i32)| {
            chunks.block_at(x, y - 1, z).is_some_and(primitive_shared::types::has_full_top)
        };
        if !floored(target) {
            return None;
        }
        let feet = (player.position.x, player.position.y, player.position.z);
        for (cell, shape) in primitive_shared::lean_to::partners(target, block_id) {
            let free = chunks
                .block_at(cell.0, cell.1, cell.2)
                .is_some_and(|b| primitive_shared::types::layer_placement(b, shape).is_some());
            if !free || (cell.1 == target.1 && !floored(cell)) || block_overlaps_player(feet, cell.0, cell.1, cell.2, shape) {
                return None;
            }
        }
    }
    if let Some((head_at, head)) = primitive_shared::types::bed_partner(target, block_id) {
        let there = chunks.block_at(head_at.0, head_at.1, head_at.2);
        let under = chunks.block_at(head_at.0, head_at.1 - 1, head_at.2).unwrap_or(BLOCK_AIR);
        let free = there.is_some_and(|b| primitive_shared::types::layer_placement(b, head).is_some());
        if !free || !primitive_shared::types::can_grow_on(head, under) {
            return None;
        }
        let feet = (player.position.x, player.position.y, player.position.z);
        if block_overlaps_player(feet, head_at.0, head_at.1, head_at.2, head) {
            return None;
        }
    }
    // ...and a bed's two halves, or a rack's two columns, at one height
    // (`geometry::standing_level`): the server's refusal, said here without
    // the round trip.
    let ground = |x: i32, y: i32, z: i32| chunks.block_at(x, y, z).unwrap_or(BLOCK_AIR);
    if let Some((head_at, _)) = primitive_shared::types::bed_partner(target, block_id) {
        if !primitive_shared::geometry::standing_level([target, head_at], ground) {
            return Some(ui::lang::Msg::Notice(primitive_shared::notice::Notice::BedUneven));
        }
    }
    if primitive_shared::rack::is_rack(block_id) {
        let feet = primitive_shared::types::rack_partners(target, block_id)
            .into_iter()
            .map(|(cell, _)| cell)
            .filter(|cell| cell.1 == target.1)
            .chain(std::iter::once(target));
        if !primitive_shared::geometry::standing_level(feet, ground) {
            return Some(ui::lang::Msg::Notice(primitive_shared::notice::Notice::RackUneven));
        }
    }

    // ...and a door needs the cell over it for its top half, on the same
    // terms again. See `types::BLOCK_DOOR`.
    if let Some((top_at, top)) = primitive_shared::types::door_partner(target, block_id)
        .filter(|_| primitive_shared::types::block_kind(block_id) == primitive_shared::types::BLOCK_DOOR)
    {
        let free = chunks
            .block_at(top_at.0, top_at.1, top_at.2)
            .is_some_and(|b| primitive_shared::types::layer_placement(b, top).is_some());
        if !free {
            return None;
        }
        let feet = (player.position.x, player.position.y, player.position.z);
        if block_overlaps_player(feet, top_at.0, top_at.1, top_at.2, top) {
            return None;
        }
    }

    // Don't place a block inside a player -- yourself included. Looking
    // down and right-clicking would otherwise wall you into the ground.
    // The server enforces this too; checking here means the block never
    // flickers into view only to be taken back a round trip later.
    let feet = (player.position.x, player.position.y, player.position.z);
    if block_overlaps_player(feet, target.0, target.1, target.2, block_id) {
        return None;
    }
    for other in others {
        if block_overlaps_player(
            (other.x, other.y, other.z),
            target.0,
            target.1,
            target.2,
            block_id,
        ) {
            return None;
        }
    }

    // Note: no local prediction. The world only changes when the server
    // confirms it with a `BlockUpdate` -- which is also what keeps the
    // view honest when the server's anti-cheat rejects an edit.
    net.send(ClientMessage::SetBlock {
        global_x: target.0,
        global_y: target.1,
        global_z: target.2,
        block_id,
    });
    // Remembered, not drawn. The settle plays when the server agrees --
    // see `Mining::await_placement`.
    mining.await_placement(target, block_id);
    game::asked(target, Some(block_id));
    debug_stats.network_messages_out_this_second += 1;
    None
}

/// Asks for anything newly in range (batched into one message) and drops
/// whatever fell out of range.
fn request_and_unload(
    chunks: &mut ChunkManager,
    light: &mut LightMap,
    net: &network::NetworkHandle,
    player: &Player,
    now: Instant,
    graphics: &mut GraphicsState,
    debug_stats: &mut DebugStats,
) {
    let player_chunk = ChunkManager::chunk_for_world_pos(player.position.x, player.position.z);
    let (to_request, to_unload) = chunks.update(player_chunk, now);

    for batch in to_request.chunks(MAX_REQUEST_BATCH) {
        net.send(ClientMessage::RequestChunks(batch.to_vec()));
        debug_stats.network_messages_out_this_second += 1;
    }

    for pos in to_unload {
        chunks.unload(pos);
        light.unload_chunk(pos);
        graphics.drop_chunk_mesh(pos);
    }
}

/// **A sheet of ice gave way at `at`**: the glass breaking, in the bank's
/// own words (`audio::Material::Glass` is what ice already was). One function
/// for the game's `drain_network` and the scenario's mirror of it, which is
/// how a scenario can say the crack was heard.
pub(crate) fn ice_cracked(audio: &audio::Audio, at: &(f64, f64, f64)) {
    audio.play_at(
        audio::Sfx::Material(audio::Impact::Break, audio::Material::Glass),
        glam::DVec3::new(at.0, at.1, at.2),
        1.0,
        1.0,
    );
}

/// Throttled at `player_update_hz`, and skipped entirely if nothing
/// changed -- no point spamming the server (and every nearby player's
/// snapshot) while standing still staring at a wall.
#[allow(clippy::too_many_arguments)]
fn maybe_send_transform(
    net: &network::NetworkHandle,
    player: &Player,
    camera: &Camera,
    now: Instant,
    // When the place being sent was true on the clock the body moves by --
    // the frame's own, which in the game is `now` and in a scenario is the
    // frame counter while `now` keeps the wall (see `Scenario::frame`).
    taken_at: Instant,
    interval: Duration,
    last_sent_at: &mut Instant,
    last_sent_transform: &mut Option<(glam::DVec3, f32, f32)>,
    sequence: &mut u32,
    debug_stats: &mut DebugStats,
) {
    if now.duration_since(*last_sent_at) < interval {
        return;
    }
    let current = (player.position, camera.yaw, camera.pitch);
    if let Some(prev) = last_sent_transform {
        let moved = prev.0.distance(current.0) > 0.01;
        let turned = (prev.1 - current.1).abs() > 0.01 || (prev.2 - current.2).abs() > 0.01;
        if !moved && !turned {
            return;
        }
    }

    *sequence = stamp_transform(*sequence, taken_at);
    net.send(ClientMessage::UpdateTransform {
        x: current.0.x,
        y: current.0.y,
        z: current.0.z,
        yaw: current.1,
        pitch: current.2,
        on_ground: player.grounded,
        sequence: *sequence,
    });
    debug_stats.network_messages_out_this_second += 1;
    *last_sent_at = now;
    *last_sent_transform = Some(current);
}

/// **The clock a transform is stamped with**: milliseconds since this
/// process first asked, never less than one more than the last stamp
/// (`UpdateTransform::sequence`).
///
/// What another screen plays the walk back on (`PlayerState::moved_at`),
/// and still the strictly increasing number the anti-cheat refuses a replay
/// by. It was a counter, which said that a transform came after the last
/// and not when -- and a walk sampled every 50 to 67 ms by one clock and
/// every 50 by the server's played back as a figure that stopped and
/// lurched (`remote_players::PLAYBACK_MARGIN_MS`).
pub(crate) fn stamp_transform(last: u32, now: Instant) -> u32 {
    static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let epoch = *EPOCH.get_or_init(|| now);
    let ms = now.saturating_duration_since(epoch).as_millis() as u32;
    // From one, so a stamp is never the zero that means "the server's
    // tick" to a watcher (`remote_players::Timeline::moment`).
    ms.max(1).max(last.wrapping_add(1))
}

#[allow(clippy::too_many_arguments)]
/// Re-arms the "wait for the ground" gate after the server has moved
/// the player somewhere.
///
/// **This is the whole of the fix for respawning underground.** The gate
/// exists because an unloaded chunk answers `None` for every cell in it,
/// and the physics reads that as air -- so a player standing where the
/// world has not arrived falls through it. Entering a world holds the
/// simulation until the nine chunks around the player are in, and that
/// has always worked.
///
/// Respawning is the same situation and was not gated. You die a long
/// way from the spawn point, the chunks there were evicted hours ago,
/// and the server's answer -- a correct position, on solid ground -- is
/// handed to a client that already believes the world is ready. Gravity
/// runs while the spawn chunks are still crossing the network: a second
/// of that is eleven blocks, and when the stone finally arrives the
/// player is inside it. `escape_solids` lifts at most 1.2 blocks, so
/// anything deeper stays buried -- and the client then reports that
/// position to the server, which believes it and saves it.
///
/// Same argument for `PositionCorrection`: the anticheat can snap a
/// player across a chunk boundary into terrain that is not loaded here.
/// **A python's hold, as the server says it** (`ServerMessage::Held`): the
/// body kept inside it (`physics::Player::coils`) and the line on the screen
/// that says so, or the line that says it is over. One function for the
/// game's frame and the scenarios', which is what keeps them the same.
pub(crate) fn told_held(
    player: &mut Player,
    language: ui::lang::Language,
    notice: &mut Option<(String, Instant)>,
    at: Option<(f64, f64, f64)>,
    reach: f32,
    freed: f32,
) {
    let was_held = player.coils.is_some();
    player.coils = at.map(|at| logic::physics::Coils {
        at: glam::DVec3::new(at.0, at.1, at.2),
        reach,
        freed,
        pulled_for: player.coils.map_or(0.0, |coils| coils.pulled_for),
    });
    let line = match at {
        Some(_) => language
            .text(ui::lang::Msg::HeldByPython)
            .replace("{pct}", &format!("{:.0}", (freed.clamp(0.0, 1.0) * 100.0).floor())),
        None if was_held => language.text(ui::lang::Msg::PythonLetGo).to_string(),
        None => return,
    };
    *notice = Some((line, Instant::now()));
}

fn respawn_gate(chunks: &ChunkManager, x: f64, z: f64, world_ready: &mut bool) {
    *world_ready = chunks.is_area_ready(ChunkManager::chunk_for_world_pos(x, z));
}

/// A world frame this far behind the last one was not a slow frame: the
/// game was not running -- minimised, backgrounded, asleep.
const GAME_WAS_NOT_RUNNING: Duration = Duration::from_secs(2);

/// How soon after waking a lost session is joined again by itself. Long
/// enough for the server's kick to arrive and be read; short enough that
/// a session lost for some other reason later is not.
const WOKE_RECONNECT_WINDOW: Duration = Duration::from_secs(15);

/// Holds the embedded server still while the world frame is not running,
/// and lets it go when it is.
///
/// **The frame is the only thing that answers the server**: it drains the
/// socket, answers the keepalive and sends where the player is. A frame
/// that is not running -- no surface on a backgrounded activity, a
/// minimised window whose swapchain will not hand out an image, a window
/// the platform has stopped asking to redraw -- is a client the server
/// times out after `client_timeout_secs`, and that was the failure screen
/// the player came back to. In singleplayer that server is ours, so it is
/// told to wait (`Server::set_paused`) rather than the frame being taught
/// to half-run without a picture.
///
/// Rejected: draining the socket from the idle loop. It would keep a
/// remote session alive through a minimised window, but it is a second
/// copy of the frame's forty-argument `drain_network` call that has to be
/// kept in step with the first, and on Android it would still not run --
/// the loop blocks without a surface, deliberately. A remote session that
/// does time out is joined again on waking instead (`WOKE_RECONNECT_WINDOW`).
///
/// Half a second before holding, so that one refused image (a resize, a
/// monitor change) does not stop the world's clock for a frame.
fn hold_the_world(local_server: Option<&primitive_server::Server>, since_last_frame: Duration) {
    let Some(server) = local_server else { return };
    let hold = since_last_frame > Duration::from_millis(500);
    if server.is_paused() != hold {
        server.set_paused(hold);
    }
}

/// **Every argument is a piece of the frame's own state**, and that is
/// why there are so many of them.
///
/// This is the seam between the socket and the game: a message arrives
/// and lands in the chunk map, the light map, the inventory, the death
/// screen, the chat, the player's body. Naming them one by one is what
/// makes the borrow checker prove, at the call site, that the frame is
/// not handing the same thing to two places at once.
///
/// Bundling them into a `struct Frame<'a>` was tried and reverted: it
/// moves the same fields behind one more name, the borrows become
/// whole-struct rather than per-field, and the loop that owns them then
/// cannot touch any of them while this runs. That is a real loss of
/// checking in exchange for a shorter signature.
#[allow(clippy::too_many_arguments)]
fn drain_network(
    net: &mut network::NetworkHandle,
    chunks: &mut ChunkManager,
    light: &mut LightMap,
    sky: &mut Sky,
    my_id: PlayerId,
    player: &mut Player,
    remote_players: &mut RemotePlayers,
    entities: &mut entities::Entities,
    arrivals: &mut Arrivals,
    urgent: &mut VecDeque<ChunkPos>,
    dirty_set: &mut MeshQueueSet,
    versions: &mut HashMap<ChunkPos, u64>,
    debug_stats: &mut DebugStats,
    // Set when the session has ended, and why. The caller tears it down
    // and shows this on the menu.
    disconnected: &mut Option<String>,
    inventory: &mut Inventory,
    // Needed here so a snapshot can cancel a pick-up it invalidates --
    // see `InventoryScreen::sync`.
    inventory_screen: &mut inventory_screen::InventoryScreen,
    mining: &mut mining::Mining,
    // Chips fly off a block the moment the server says it is gone.
    particles: &mut engine::particles::Particles,
    health: &mut f32,
    max_health: &mut f32,
    recent_health: &mut f32,
    // How much air is left, 0..1. Only ever below 1 under water.
    breath: &mut f32,
    // How thick the smoke is where the eyes are, 0..1.
    smoke: &mut f32,
    // How full the player is, 0..1.
    nourishment: &mut f32,
    // How warm and how watered. See the declaration in `run`.
    body: &mut ui::hud::BodyGauges,
    // Whether the player is asleep, and the dark that follows it.
    // Server-owned: while they are, the client stops simulating the body
    // at all, because the server has stopped listening to it. See
    // `ServerMessage::Asleep`.
    sleep: &mut logic::posture::Sleep,
    // Sitting, lying or standing, as the server last said. See
    // `ServerMessage::Posture` and `logic::posture`.
    resting: &mut logic::posture::Resting,
    // What the player has on.
    equipment: &mut primitive_shared::inventory::Equipment,
    // What the sky is doing, for the renderer and the debug panel.
    weather: &mut primitive_shared::weather::Weather,
    shake: &mut shake::Shake,
    stamina: &mut stamina::Stamina,
    // Set while the player is dead, and what killed them.
    death: &mut death::DeathScreen,
    // The chest the player has open, and what is in it.
    chest_screen: &mut chest_screen::ChestScreen,
    // The anvil or wheel the player has open, and the run on it.
    station_screen: &mut station_screen::StationScreen,
    // The last thing the server refused, for the HUD to show.
    notice: &mut Option<(String, Instant)>,
    // The interface language, for the lines this loop writes into
    // `notice` itself rather than passing on from the server -- the heat
    // warnings (`hud::heat_notice`).
    language: ui::lang::Language,
    // Everything anyone said, including the server.
    chat: &mut chat::Chat,
    // Whether the ground under the player exists yet. Cleared by every
    // teleport, and that is not housekeeping -- see `respawn_gate`.
    world_ready: &mut bool,
    // A block coming apart makes a noise as well as chips, and the
    // messages carrying damage, death and chat are where those are
    // heard.
    audio: &Audio,
    soundscape: &mut Soundscape,
    // Where the extensions list lands. The menu is the only thing that
    // reads it, and it arrives here because this is where every other
    // answer from the server does.
    menu: &mut ui::menu::Menu,
    // What the map and the recipe book are drawn from: the server's word
    // on what was held and where the bags are, and every edit, which
    // may have changed what the top of a column is.
    journal: &mut ui::journal::Journal,
    // The line in the water, as the server last described it. See
    // `ServerMessage::Line` and `logic::fishing`.
    fishing_float: &mut Option<logic::fishing::Float>,
    // The shield and the bow: a blow taken, a flinch seen, an arrow heard.
    arms: &mut logic::arms::Arms,
    // The world's climate, for the colour of a felled crown as it falls
    // (`mesh::tint_in_the_world`).
    worldgen: &primitive_shared::worldgen::WorldGen,
) {
    use tokio::sync::mpsc::error::TryRecvError;

    // **The logs of a tree whose fall is over**, held back while it was in
    // the air (`tree_fall`), are written first: on the frame the picture has
    // them down.
    for change in entities.falls.release(Instant::now()) {
        let at = (change.global_x, change.global_y, change.global_z);
        game::block_changed(at, chunks.block_at(at.0, at.1, at.2), change.block_id);
        journal.explored.note_edit(change.global_x, change.global_z);
        apply_change(chunks, light, arrivals, urgent, dirty_set, versions, change);
        let pos = ChunkPos::from_global(change.global_x, change.global_z).0;
        entities.falls.note_written(&change, versions.get(&pos).copied().unwrap_or(0));
    }

    loop {
        let msg = match net.to_game.try_recv() {
            // Just queue it. Integrating a chunk means lighting it,
            // which is far too expensive to do for every chunk that
            // happens to be sitting in the socket buffer this frame.
            // It is already packed -- see `network::Incoming`.
            Ok(network::Incoming::Chunk(mut chunk)) => {
                debug_stats.network_messages_in_this_second += 1;
                // On a planet, the copy of the chunk beside the player: the
                // server names it in its own range, and a player who walked
                // over the date line asked for it a lap on. See
                // `primitive_shared::wrap`.
                let near = (player.position.x.floor() as i32).div_euclid(primitive_shared::types::CHUNK_SIZE_X as i32);
                chunk.pos.x = net.wrap.near_chunk(chunk.pos.x, near);
                // Mark it satisfied immediately, or the retry logic will
                // keep asking for a chunk that's already in the queue.
                chunks.note_arrival(chunk.pos);
                arrivals.push(*chunk);
                continue;
            }
            // ...and every position in a message, for the chunk's reason,
            // before anything reads it.
            Ok(network::Incoming::Message(mut msg)) => {
                msg.unwrap_near(net.wrap, player.position.x);
                msg
            }
            Err(TryRecvError::Empty) => break,
            // The socket task is gone: the server closed the connection
            // or the network dropped. Without this the client sat in a
            // frozen world forever, with no chunks and no explanation.
            Err(TryRecvError::Disconnected) => {
                if disconnected.is_none() {
                    *disconnected = Some("connection lost".to_string());
                }
                break;
            }
        };
        debug_stats.network_messages_in_this_second += 1;
        // **The arms' three, read by the arms**: what a blow did to this
        // body, who near flinched, what an arrow went into. See
        // `logic::arms::Arms::told`.
        // ...and a flinch is somebody's body: the figure or the animal jerks
        // the struck part away.
        if let ServerMessage::Flinch { player, entity, part, blocked } = msg {
            let part = primitive_shared::injury::Part::from_index(usize::from(part)).unwrap_or(primitive_shared::injury::Part::Torso);
            if let Some(id) = player.filter(|&id| id != my_id) {
                remote_players.flinch(id, part, blocked);
            }
            if let Some(id) = entity {
                entities.flinch(id, part);
            }
        }
        if arms.told(&msg, Instant::now()) {
            continue;
        }
        match msg {
            // The network thread turns every one of these into
            // `Incoming::Chunk` before it gets here. Handled rather than
            // left to a catch-all, so a chunk that ever does arrive this
            // way is packed and kept instead of silently becoming a hole.
            ServerMessage::ChunkData(chunk) => {
                chunks.note_arrival(chunk.pos);
                arrivals.push(primitive_shared::packed::PackedChunk::pack(&chunk));
            }

            ServerMessage::TreeFall(fall) => {
                // Heard before the cells it clears (`fell_tree`), so the
                // world still holds the tree that stood: its pieces fall
                // joined as they were (`tree_fall`).
                entities.falls.start(
                    *fall,
                    Instant::now(),
                    |block, cell| engine::mesh::tint_in_the_world(worldgen, block, cell),
                    |(x, y, z)| chunks.block_at(x, y, z),
                );
            }

            // A felled tree's log, come before the picture of the fall has it
            // down: kept until it does (`tree_fall`).
            ServerMessage::BlockUpdate(change) if entities.falls.hold(&change, Instant::now()) => {}

            ServerMessage::BlockUpdate(change) => {
                mining.confirm_placement(&change, Instant::now());
                let at = (change.global_x, change.global_y, change.global_z);
                let turf = turf_under_my_break(chunks, &change, game::is_my_break(at));
                game::block_changed(at, chunks.block_at(at.0, at.1, at.2), change.block_id);
                burst_for(particles, chunks, &change);
                sound_for(audio, soundscape, chunks, &change);
                entities.on_block_placed(
                    change.global_x,
                    change.global_y,
                    change.global_z,
                    change.block_id,
                );
                journal.explored.note_edit(change.global_x, change.global_z);
                apply_change(chunks, light, arrivals, urgent, dirty_set, versions, change);
                let pos = ChunkPos::from_global(change.global_x, change.global_z).0;
                entities.falls.note_written(&change, versions.get(&pos).copied().unwrap_or(0));
                if let Some(turf) = turf {
                    apply_change(chunks, light, arrivals, urgent, dirty_set, versions, turf);
                }
            }

            ServerMessage::BlockUpdates(changes) => {
                for change in changes {
                    if entities.falls.hold(&change, Instant::now()) {
                        continue;
                    }
                    mining.confirm_placement(&change, Instant::now());
                    let at = (change.global_x, change.global_y, change.global_z);
                    let turf = turf_under_my_break(chunks, &change, game::is_my_break(at));
                    game::block_changed(at, chunks.block_at(at.0, at.1, at.2), change.block_id);
                    burst_for(particles, chunks, &change);
                    sound_for(audio, soundscape, chunks, &change);
                    entities.on_block_placed(
                        change.global_x,
                        change.global_y,
                        change.global_z,
                        change.block_id,
                    );
                    journal.explored.note_edit(change.global_x, change.global_z);
                    apply_change(chunks, light, arrivals, urgent, dirty_set, versions, change);
                    let pos = ChunkPos::from_global(change.global_x, change.global_z).0;
                    entities.falls.note_written(&change, versions.get(&pos).copied().unwrap_or(0));
                    if let Some(turf) = turf {
                        apply_change(chunks, light, arrivals, urgent, dirty_set, versions, turf);
                    }
                }
            }

            // The tick, not the clock: see `RemotePlayers::apply_snapshot`.
            ServerMessage::Snapshot { tick, states } => {
                remote_players.apply_snapshot(tick, &states, Some(my_id));
            }

            // What everybody else is told about this player: the body under
            // the eye is dressed from it (`logic::own_body`).
            ServerMessage::YourFigure(state) => remote_players.set_own_state(state),

            ServerMessage::Entities { tick, states } => {
                // The horse under this client, as the server has it: what the
                // prediction is eased toward (`Horseback::server_saw`).
                let tick_seconds = entities.tick_duration().as_secs_f32();
                if let Some(riding) = entities.horseback.as_mut() {
                    riding.server_saw(tick, tick_seconds, &states);
                }
                // The tick, not the clock: see `Entities::apply_snapshot`
                // for why measuring the gap between arrivals made
                // animals spin.
                entities.apply_snapshot(tick, &states);
            }

            ServerMessage::PlayerJoined { id, username } => {
                chat.note(&format!("{username} joined"), Instant::now());
                if id != my_id {
                    println!("[chat] {username} joined");
                    // Tab finishes the names of who is here.
                    chat.know_name(&username);
                    remote_players.on_join(id, username);
                }
            }

            // Already here when this client came: a name, and no "joined".
            ServerMessage::PlayerPresent { id, username } => {
                if id != my_id {
                    chat.know_name(&username);
                    remote_players.on_join(id, username);
                }
            }

            ServerMessage::PlayerLeft { id } => {
                if let Some(name) = remote_players.name_of(id) {
                    println!("[chat] {name} left");
                    chat.note(&format!("{name} left"), Instant::now());
                    chat.forget_name(name);
                }
                remote_players.remove(id);
            }

            ServerMessage::Chat { from, username, text } => {
                println!("[chat] <{username}> {text}");
                // **The give menu's own answer, taken out before the log
                // sees it.** A command sent from a screen is answered the
                // way a typed one is -- there is no protocol message for
                // it -- and the answer belongs on that screen: a player
                // who is not an operator has to be told *there*, or the
                // menu reads as broken. Letting it through as well would
                // put refusals back in the chat log, which is exactly
                // what "Отказы больше не пишутся в чат" took out. Only
                // ever true while the menu is waiting for one, so a
                // typed `/time` still answers into the log.
                // `continue` and not `return`: this is one message of a
                // drain, and leaving early would drop everything still
                // queued behind it.
                if from.is_none() && journal.take_server_note(&text) {
                    continue;
                }
                audio.play(audio::Sfx::Message);
                match from {
                    // By id and not by name: two players may be called
                    // the same thing on a server that allows it, and a
                    // log that highlighted by name would show one of
                    // them the other's lines as their own.
                    Some(id) => chat.said(&username, id == my_id, &text, Instant::now()),
                    // `from: None` is the server speaking in its own
                    // name -- command replies, deaths, join and leave
                    // notices.
                    None => chat.note(&text, Instant::now()),
                }
            }

            ServerMessage::Extensions(list) => {
                // Straight onto the menu, which is the only thing that
                // reads it. Arrives unsolicited only in the sense that
                // the player asked a few frames ago -- see
                // `Action::OpenExtensions`.
                println!("[extensions] {} loaded", list.items.len());
                menu.set_extensions(list);
            }

            ServerMessage::Discovered { kinds } => {
                // Repaired on the way in: a list off a socket is a claim.
                journal.set_discovered(primitive_shared::discovery::Discovered::from_kinds(kinds));
            }

            ServerMessage::Landmarks { spawn, bags } => {
                journal.landmarks = logic::map::Landmarks {
                    spawn: Some(spawn),
                    bags,
                };
            }

            // **Where this player has walked with a map on them**, and
            // what they wrote down. The server's answer and the only one:
            // nothing on this side ever adds a cell. See `logic::map`.
            ServerMessage::Trail { cells, marks, whole } => {
                journal.explored.trail_arrived(cells, marks, whole);
            }

            ServerMessage::TimeSync { time_of_day, world_days, jumps, .. } => {
                sky.on_server_sync(time_of_day, world_days, jumps);
            }

            ServerMessage::Flight { enabled, speed } => {
                // Only ever obeyed, never decided. See
                // `Player::flying` and the protocol note on this
                // message. Printed rather than shown on the HUD:
                // whatever granted it has a player to talk to and will
                // have said so in its own words.
                if enabled != player.flying {
                    println!(
                        "[flight] {}",
                        if enabled { "granted" } else { "withdrawn" }
                    );
                }
                player.set_flying(enabled, speed);
            }

            ServerMessage::PositionCorrection { x, y, z, reason } => {
                // The server is authoritative: snap, don't argue.
                //
                // ...but say so. Being moved somewhere you did not ask to
                // go is the most alarming thing that can happen to a
                // player, and the reason was going to stderr -- a console
                // nobody running the game has open. "It teleports me at
                // walls" is a bug report that could have been "it says
                // *sustained speed above 12 b/s* when I hit a wall",
                // which is the same sentence with the answer in it.
                eprintln!("[anticheat] position corrected: {reason}");
                *notice = Some((format!("moved back: {reason}"), Instant::now()));
                player.teleport(glam::DVec3::new(x, y, z));
                respawn_gate(chunks, x, z, world_ready);
                debug_stats.corrections_received += 1;
            }

            ServerMessage::Ping { nonce } => {
                net.send(ClientMessage::Pong { nonce });
                debug_stats.network_messages_out_this_second += 1;
            }

            // Something taken up off the ground, by this player or one near:
            // the hand and the thing, where it lay. See `frame::arms::picked_up`.
            ServerMessage::PickedUp { block, at, .. } => {
                frame::arms::picked_up(audio, block, glam::DVec3::new(at.0, at.1, at.2));
            }

            ServerMessage::InventoryState { inventory: mut state } => {
                // Repaired before it is trusted: slot counts and stack
                // limits change between versions, and this arrived over
                // a wire.
                state.sanitize();
                // **No sound for the pack growing.** It used to play the
                // pick-up whenever the pack had more in it with the screens
                // shut, which could only be something walked over. Nothing
                // is walked up now; a thing taken up is said by the server,
                // where it lay (`ServerMessage::PickedUp`), and a pack that
                // grows for any other reason -- a fish off the line, a
                // trade -- has a sound of its own.
                *inventory = state;
                // A pick-up in progress is only a slot index, and this
                // may have just changed what is in it.
                inventory_screen.sync(inventory);
                chest_screen.sync_with(inventory);
                // ...and whether there is a map in the bag, which is the
                // whole of whether the map page exists. Read off the
                // server's copy of the pack, here, because this is the one
                // message every change to it arrives by -- a hide dropped,
                // traded, burnt or lost with a body all come through here.
                journal.set_carries_map(primitive_shared::trail::carries_map(inventory));
            }

            // ---- the anvil and the potter's wheel ----
            //
            // Three answers and no state: the screen is a bar and a list, and
            // everything that is *true* -- what the run cost, what it made,
            // how it went -- lives on the server and arrives as the pack.
            ServerMessage::StationOpen { game, tolerance } => {
                // **On the answer, not on the click** -- the chest's own
                // rule, and for the chest's reason: the server decides
                // whether there is a hammer in the hand, and a sound
                // played when the player clicked would be a workshop
                // opening for somebody it then refused.
                audio.play(audio::Sfx::StationOpen);
                station_screen.show(game, tolerance);
            }
            ServerMessage::StationBegun { seed } => {
                station_screen.begun(seed);
            }
            ServerMessage::StationResult { verdict, made } => {
                station_screen.finished(verdict, made);
            }

            // ---- the line in the water ----
            //
            // **The float is the server's**, phase and all: the bite is a
            // moment the player has a second and a half to answer, and a
            // client that worked it out for itself would be answering its
            // own guess. What this side keeps is how it is *drawn* -- the
            // bob, the tremble, the splash -- see `logic::fishing`, whose
            // `told` is also what a scenario hears.
            ServerMessage::Line {
                float,
                phase,
                strain,
                liveliness,
                run,
            } => {
                let fish_now = inventory.count(primitive_shared::types::BLOCK_RAW_FISH);
                let rod_slot = || {
                    (0..primitive_shared::inventory::HOTBAR_SLOTS)
                        .find(|&slot| {
                            inventory.block_in(slot).map(primitive_shared::types::block_kind)
                                == Some(primitive_shared::types::BLOCK_FISHING_ROD)
                        })
                        .unwrap_or(0)
                };
                let said = |msg| Some((language.text(msg).to_string(), Instant::now()));
                match logic::fishing::told(fishing_float, float, phase, strain, liveliness, run, fish_now, rod_slot) {
                    logic::fishing::Told::Nothing => {}
                    logic::fishing::Told::Landed(gone) => {
                        let at = gone.position(|x, y, z| chunks.block_at(x, y, z));
                        let at = glam::Vec3::new(at.0, at.1, at.2);
                        particles.catch_splash(at);
                        audio.play(audio::Sfx::Splash);
                    }
                    logic::fishing::Told::Parted(_) => *notice = said(ui::lang::Msg::FishingLineGone),
                    logic::fishing::Told::BaitEaten => *notice = said(ui::lang::Msg::FishingBaitTaken),
                }
            }

            // **A fish broke the surface** somewhere this player can see:
            // a ring, or a fish in the air and the splash it falls back
            // into, and the small sound of either where it happened. See
            // `ServerMessage::FishRise` for why this is the server's to say.
            ServerMessage::FishRise { x, y, z, leap } => {
                let at = glam::Vec3::new(x, y, z);
                if leap {
                    particles.leap(at);
                    audio.play_at(audio::Sfx::Splash, at.as_dvec3(), 0.35, 1.3);
                } else {
                    particles.rise_ring(at);
                    audio.play_at(audio::Sfx::FloatPlop, at.as_dvec3(), 0.3, 0.8);
                }
            }

            ServerMessage::ChestState {
                global_x,
                global_y,
                global_z,
                inventory: mut contents,
                kind,
                hearth,
                rack,
            } => {
                contents.sanitize();
                // Not for a container the player shut and has not asked
                // for since: an update already in the socket when they
                // pressed Escape is not an answer. See
                // `ChestScreen::dismissed`.
                if !chest_screen.wants_state_for((global_x, global_y, global_z)) {
                    continue;
                }
                // The answer to "open that chest" is also what opens the
                // screen: showing an empty one for a round trip would be
                // showing something a player will act on.
                // The block is passed along so the screen can call itself
                // a backpack rather than a chest -- the message says
                // where, and only the world says what.
                chest_screen.show(
                    (global_x, global_y, global_z),
                    contents,
                    // A horse's bags are not in a cell: the screen is told
                    // what it is by the kind, which is all there is to say.
                    if kind == primitive_shared::protocol::ContainerKind::Saddlebags {
                        Some(primitive_shared::types::BLOCK_SADDLEBAGS)
                    } else {
                        chunks.block_at(global_x, global_y, global_z)
                    },
                    kind,
                    hearth,
                    rack,
                );
                chest_screen.sync_with(inventory);
            }

            ServerMessage::ChestClosed => {
                // Broken, or walked away from. Either way there is
                // nothing to look at any more.
                chest_screen.close();
            }

            // A refusal or a piece of news as a code (`notice`), said in the
            // player's language where every refusal lands. A refusal also
            // ends a station run, as the `Error` arm's does: the server ended
            // it when it refused.
            ServerMessage::Notice { what } => {
                if !what.is_news() {
                    station_screen.run_refused();
                }
                *notice = Some((language.text(ui::lang::Msg::Notice(what)).to_string(), Instant::now()));
            }

            // The same, with the numbers it counts. A pit's progress goes to
            // the log, where it always went; a refusal to the banner, where
            // every refusal goes. See `ServerMessage::Said`.
            ServerMessage::Said { said, to_log } => {
                let text = ui::lang::said(language, &said);
                if to_log {
                    chat.note(&text, Instant::now());
                } else {
                    if !said.what.is_news() {
                        station_screen.run_refused();
                    }
                    *notice = Some((text, Instant::now()));
                }
            }

            ServerMessage::Breath { fraction } => {
                *breath = fraction.clamp(0.0, 1.0);
            }

            ServerMessage::Smoke { thickness } => {
                *smoke = if thickness.is_finite() { thickness.clamp(0.0, 1.0) } else { 0.0 };
                body.smoke = *smoke;
            }

            // The place, for the health page. Cleaned like everything off a
            // socket: a NaN would print in the middle of a page of numbers.
            ServerMessage::Shelter { reading } => {
                let clean = |v: f32, fallback: f32| if v.is_finite() { v } else { fallback };
                body.shelter = primitive_shared::shelter::Reading {
                    air_c: clean(reading.air_c, primitive_shared::body::NEUTRAL_C).clamp(-80.0, 80.0),
                    draught: clean(reading.draught, 0.0).clamp(0.0, 1.0),
                    keeps_out: clean(reading.keeps_out, 0.0).clamp(0.0, 1.0),
                    ..reading
                };
            }

            // A fish on the bank, by name, in the player's words. The splash
            // and the count in the pack are the `Line` message's; this is only
            // the telling. See `ServerMessage::Caught`.
            ServerMessage::Caught { species, size } => {
                // The size as the label in front of the name, never as an
                // adjective on it: see `Msg::FishingCaughtBig`.
                let label = match primitive_shared::fishing::Size::of_code(size) {
                    primitive_shared::fishing::Size::Small => ui::lang::Msg::FishingCaughtSmall,
                    primitive_shared::fishing::Size::Middling => ui::lang::Msg::FishingCaught,
                    primitive_shared::fishing::Size::Big => ui::lang::Msg::FishingCaughtBig,
                };
                *notice = Some((
                    format!("{}: {}", language.text(label), ui::names::animal(species, language)),
                    Instant::now(),
                ));
            }

            // **A sheet of ice gave way**: the glass breaking, where it was.
            // The block change that comes with it is silent on purpose
            // (`on_block_change`), because a thaw writes the same one.
            ServerMessage::IceCracked { at } => ice_cracked(audio, &at),
            // Somebody -- this player, another, or an animal at the
            // palisade -- run onto sharpened stakes. Placed, even for the
            // victim: at their own knee it is as good as in their head, and
            // one path means a player cannot hear it where nobody else does.
            // The blow itself is still `Hurt`, off `Health`; this is what the
            // blow was.
            ServerMessage::Staked { at } => {
                audio.play_at(audio::Sfx::Staked, glam::DVec3::new(at.0, at.1, at.2), 0.9, 1.0);
            }

            // Read by the arms above, and never reaching here.
            ServerMessage::Struck { .. }
            | ServerMessage::Flinch { .. }
            | ServerMessage::ArrowStruck { .. }
            | ServerMessage::Exerted { .. } => {}

            // A rack refused something because it is the other rack's work.
            // Said here, in the player's language, where every refusal
            // lands (the banner the `Error` arm writes).
            ServerMessage::Held { at, reach, freed } => {
                told_held(player, language, notice, at, reach, freed);
            }

            ServerMessage::RackRefused { rack } => {
                let line = match rack {
                    primitive_shared::rack::Trade::Larder => ui::lang::Msg::LarderRefusesSkins,
                    primitive_shared::rack::Trade::Skins => ui::lang::Msg::FrameRefusesFood,
                };
                *notice = Some((language.text(line).to_string(), Instant::now()));
            }

            ServerMessage::ChestLid { x, y, z, open } => {
                // The lid changes hands between the mesh and the frame here
                // and nowhere else (`ChunkManager::note_chest_lid`), so the
                // chunk is meshed again on exactly the frames it does --
                // urgently, because it is a chest somebody is standing at
                // and the lid does not start to swing until that mesh lands
                // (`ChunkManager::note_meshed_lids`).
                if chunks.note_chest_lid((x, y, z), open) {
                    let pos = ChunkPos::from_world(x, z);
                    bump_version(versions, pos);
                    mark_urgent(urgent, dirty_set, pos);
                }
                // ...and it is heard where it is. **Not by whoever opened
                // it**: their own screen plays the same sound as it opens
                // (`chest_was_open`), and playing it here as well is the
                // chest that creaks twice.
                if chest_screen.at() != Some((x, y, z)) {
                    let sfx = if open { audio::Sfx::ChestOpen } else { audio::Sfx::ChestClose };
                    audio.play_at_block(sfx, (x, y, z), 0.9, 1.0);
                }
            }

            ServerMessage::SetDownItem { x, y, z, item } => {
                // What lies in a cell a hand set something down in. Drawn by
                // the frame, not the mesher (`entities::build_set_down_into`),
                // so there is no chunk to mesh again.
                chunks.note_set_down((x, y, z), item);
            }

            // The water a chunk's holders hold (`primitive_shared::held`): kept
            // beside the chunk, and the chunk meshed again for it.
            ServerMessage::HeldWater { chunk, cells, whole } => {
                chunks.apply_held(chunk, &cells, whole);
                bump_version(versions, chunk);
                mark_urgent(urgent, dirty_set, chunk);
            }

            ServerMessage::PitPottery { x, y, z, pieces } => {
                // What is in a pit kiln, for the mesher to draw each piece as
                // itself -- see `ChunkManager::pit_pottery`. The chunk is
                // meshed again, urgently: it is a pit somebody is standing
                // over, putting things in.
                chunks.note_pit_pottery((x, y, z), pieces);
                let pos = ChunkPos::from_world(x, z);
                bump_version(versions, pos);
                mark_urgent(urgent, dirty_set, pos);
            }

            ServerMessage::Nourishment { fraction } => {
                *nourishment = fraction.clamp(0.0, 1.0);
            }

            ServerMessage::Body {
                temperature_c,
                comfort,
                hydration,
                fatigue,
                recovery,
                wetness,
                grime,
                diet_groups,
            } => {
                // Comfort itself is never sent; what it is worth to the
                // breath is, because stamina is predicted here.
                stamina.set_recovery(recovery);
                // ...and the same number is kept for the health page,
                // which shows comfort as this multiplier rather than as a
                // hidden score. Clamped like everything else off a
                // socket: a NaN would print as "NaN" in the middle of a
                // page of numbers.
                let clean = |v: f32, fallback: f32| if v.is_finite() { v } else { fallback };
                body.recovery = clean(recovery, 1.0).clamp(0.0, 4.0);
                body.wetness = clean(wetness, 0.0).clamp(0.0, 1.0);
                body.grime = clean(grime, 0.0).clamp(0.0, 1.0);
                body.diet_groups = diet_groups.min(4);
                // Sanitised on the way in like everything else off a
                // socket: a NaN here would put a gauge at an
                // unpredictable width and, worse, would compare false
                // against every threshold.
                body.temperature_c = if temperature_c.is_finite() {
                    temperature_c
                } else {
                    primitive_shared::body::NEUTRAL_C
                };
                // Said on the crossing, from the server's own band, so the
                // words and the gauge cannot disagree about when it
                // happened. See `hud::heat_notice` for which crossings
                // speak and `hud::heat_notice_allowed` for why a body
                // sitting on a line does not make the strip chatter.
                if let Some(line) = ui::hud::heat_notice(body.comfort, comfort) {
                    let now = Instant::now();
                    if ui::hud::heat_notice_allowed(line, notice.as_ref(), language, now) {
                        notice.replace((language.text(line).to_string(), now));
                    }
                }
                body.comfort = comfort;
                body.hydration = if hydration.is_finite() {
                    hydration.clamp(0.0, 1.0)
                } else {
                    1.0
                };
                body.fatigue = if fatigue.is_finite() {
                    fatigue.clamp(0.0, 1.0)
                } else {
                    0.0
                };
            }

            // **Every wound, whole, and a limp is predicted from it.** The
            // client applies a broken leg's pace, a broken arm's slower dig
            // and the lost sprint itself (see the `speed_scale` and the
            // mining step), because a server that refused the difference
            // would drag a limping player back twenty times a second. The
            // same value is what the mannequin in the pack is drawn from.
            //
            // Said on the change, in the player's language, from
            // `mannequin::notice` -- which used to be two hard-coded English
            // lines about a leg, one of them telling a player with a broken
            // leg to "get home and sleep", advice this change made wrong.
            ServerMessage::Injuries { mut injuries } => {
                // Off a socket, so repaired before anything reads it.
                injuries.sanitize();
                if let Some(line) = ui::mannequin::notice(&body.injuries, &injuries) {
                    notice.replace((language.text(line).to_string(), Instant::now()));
                }
                body.injuries = injuries;
            }

            // **Asleep, and the client stops predicting.** The server
            // ignores a sleeper's transforms, so a client that went on
            // walking the body would send positions nobody reads and
            // draw a player who is not where the world says they are.
            // **Sat down, lay down or got up**, and where the body was put
            // to do it. Not a correction -- see the message -- so no notice
            // about being moved: the camera coming down onto the stool is
            // the notice.
            // **The oars, taken or let go.** What turns the movement keys into
            // strokes, and starts or stops predicting the raft (see
            // `Entities::steer`). The `Posture` beside it moves the body.
            ServerMessage::Oars { raft } => {
                entities.steer(raft);
            }
            // **On a horse or off it**, and what it has in it. The first names
            // the horse and starts the prediction where the server has it; the
            // ones after it, twice a second, only correct the wind
            // (`Horseback::told`). The `Posture` beside the first has already
            // put the body on the saddle.
            ServerMessage::Mounted { horse, at, yaw, wind, fettle } => match horse {
                Some(id) => match entities.horseback.as_mut().filter(|h| h.horse == id) {
                    Some(riding) => riding.told(wind, fettle),
                    None => {
                        // **A horse takes a rider with a snort**: the one
                        // moment a player is sure to be standing beside
                        // one, and the sound a horse makes of a weight
                        // settling on its back. Heard by nobody else, who
                        // has only the animal's calm voice to go on.
                        if let Some(snort) = audio::bank::voice_of(primitive_shared::animals::Species::Horse, audio::bank::Cry::Idle) {
                            audio.play_at(snort, glam::DVec3::new(at.0, at.1 + 1.2, at.2), 0.6, 1.0);
                        }
                        entities.horseback = Some(logic::horseback::Horseback::new(
                            id,
                            glam::DVec3::new(at.0, at.1, at.2),
                            yaw,
                            wind,
                            fettle,
                        ));
                    }
                },
                None => {
                    entities.horseback = None;
                    entities.set_ridden(None);
                }
            },
            ServerMessage::Posture { posture, at, yaw } => {
                // The block the body was put on, for whether the seat has a
                // front to face (`Resting::from_wire`). A seat's top is the
                // body's feet, so the cell is the one a hair below them.
                let seat = at.and_then(|(x, y, z)| {
                    chunks.block_at(x.floor() as i32, (y - 0.01).floor() as i32, z.floor() as i32)
                });
                *resting = logic::posture::Resting::from_wire(posture, yaw, seat);
                if let Some((x, y, z)) = at {
                    player.teleport(glam::DVec3::new(x, y, z));
                    respawn_gate(chunks, x, z, world_ready);
                }
            }

            // **Asleep or awake, and the screen follows.** This used to put
            // "asleep -- press any key to get up" and then "awake" in the
            // notice, in English, fifty milliseconds apart. The dark says the
            // first now (`ui::sleep`), in the player's language, and the
            // morning is said once the dark has lifted -- see the frame loop.
            ServerMessage::Asleep { asleep } => {
                sleep.set_asleep(asleep);
            }

            ServerMessage::EquipmentState { equipment: worn } => {
                *equipment = worn;
                // Repaired rather than trusted, on the same terms the
                // pack is: this came off a socket, and a garment filed
                // against the wrong body part would be drawn in the
                // wrong square.
                equipment.sanitize();
            }

            ServerMessage::WeatherSync { weather: new } => {
                *weather = new;
            }

            // Prints in the ground, a batch at a time: see `logic::tracks`.
            ServerMessage::Tracks(prints) => entities.tracks.receive(&prints, net.wrap),

            // **A bolt: the light now, the noise when it gets here.**
            // Two systems and one message, which is the whole of what
            // makes a strike read as a distance rather than as an
            // effect -- see `ServerMessage::Lightning` and
            // `lightning::THUNDER_SPEED`. What the bolt *did* to the
            // world arrives separately, as the block changes it made.
            ServerMessage::Lightning { at } => {
                sky.strike();
                soundscape.lightning(glam::DVec3::new(at.0, at.1, at.2), player.position);
            }

            // **The ground moved, or is about to**: the pebbles, the dust,
            // the rumble and the shaking, at the strength the server says
            // this player feels. What moved arrives as block changes. See
            // `logic::ground`, which the scenarios read the same arm through.
            ServerMessage::Upheaval { told } => {
                logic::ground::told(&told, player.position, shake, particles, audio);
            }

            ServerMessage::Health { current, max } => {
                *max_health = max;
                if current < *health {
                    // Took a hit. The bar keeps the old value as the
                    // ghost that drains away, and the view is kicked in
                    // proportion -- both exist so damage is noticed
                    // rather than merely recorded.
                    *recent_health = recent_health.max(*health);
                    shake.on_damage(*health - current);
                    soundscape.on_hurt(audio, *health - current);
                    game::damaged(*health - current);
                    // **No blood here any more.** This drew a burst at
                    // the chest for every drop in health -- and health
                    // also goes to illness, hunger, thirst and the cold,
                    // a crumb a tick. A raw fish was twenty bursts a
                    // second for as long as it made the player ill, which
                    // a player reported as a fountain of blood. Blood is
                    // `ServerMessage::Blood` now, sent for a blow or an
                    // open cut and for nothing else.
                } else {
                    // Healing has no ghost to leave behind.
                    *recent_health = current;
                }
                *health = current;
            }

            // A blow landed or a cut dripped, on this player or on
            // somebody near -- drawn where the server says, once, for
            // everybody. See the message for why nothing predicts it.
            ServerMessage::Blood { at, drops } => {
                particles.spray(Vec3::new(at.0 as f32, at.1 as f32, at.2 as f32), usize::from(drops));
            }

            // On the ground, or up off it. The clock is counted down here
            // from this reading (`camera.position`'s neighbour in the frame);
            // the server sends another only when something changes it.
            ServerMessage::Downed { down } => {
                // Whatever was half-mined is not half-mined any more. The
                // sound of going down is the health bar's (`on_hurt`): the
                // death's own sound is kept for the death.
                if down.is_some() {
                    mining.reset();
                }
                body.downed = down;
            }

            ServerMessage::Died { cause } => {
                // Off the ground: dead is not downed, and the screen's red
                // gives way to the death screen.
                body.downed = None;
                // Dead is not seated: the server lets go of a seat and a bed
                // at the respawn without a word, and a camera left at seat
                // height would come back into the world at the spawn point
                // looking out of the ground.
                *resting = logic::posture::Resting::Standing;
                println!("[survival] you died: {cause}");
                audio.play(audio::Sfx::Death);
                // An animal's words said again in the player's language; any
                // other cause as the server wrote it. See `names::death_cause`.
                death.open(ui::names::death_cause(&cause, language).into_owned());
                // Whatever was half-mined is not half-mined any more.
                mining.reset();
            }

            ServerMessage::Respawned { x, y, z } => {
                player.teleport(glam::DVec3::new(x, y, z));
                respawn_gate(chunks, x, z, world_ready);
                death.close();
                mining.reset();
                // Coming back winded would mean dying, respawning and
                // immediately being unable to run away from whatever it
                // was.
                stamina.reset();
                // ...and with the shield down, the string slack and the head
                // clear: a body that came back is not in the fight it left.
                arms.reset();
                // ...and coming back holding your breath would mean a
                // meter on screen saying so. The server sends the reading
                // when it changes, but an outgoing queue can drop a
                // message under load, and the one message this would
                // lose is the one that clears the bar.
                *breath = 1.0;
                // ...and whole, before the server says so. The body a
                // player comes back in has no wounds (`Vitals::respawn`),
                // and the message that says it arrives a tick later -- by
                // which time the notice would compare it with the corpse
                // and announce "the bleeding has stopped" to somebody who
                // bled to death. Cleared here, the whole body that arrives
                // is no change at all.
                body.injuries = primitive_shared::injury::Injuries::default();
                body.downed = None;
            }

            // Neither of these is a reason to close the game. They
            // used to be: being kicked from a server, or refused by one,
            // shut the whole client down with the explanation going to a
            // console nobody had open.
            ServerMessage::Kick(reason) => {
                *disconnected = Some(format!("disconnected: {reason}"));
            }

            ServerMessage::Rejected(reason) => {
                *disconnected = Some(format!("refused by the server: {reason}"));
            }

            ServerMessage::Welcome { .. } => {
                // Already consumed during the handshake; a second one is
                // a server bug, not something to act on.
            }

            // A Rust mod's own message, to whichever mod took the channel
            // (`rustmod::ClientHooks::deliver`); nothing for one nobody did.
            ServerMessage::Mod { channel, bytes } => {
                let mods = std::sync::Arc::clone(&net.mods);
                mods.deliver(&mut rustmod::Heard { player: &mut *player, net: &*net }, &channel, &bytes);
            }

            // Whether this player has the give page at all. Asked every
            // time the journal opens -- see `ask_if_operator`.
            ServerMessage::Operator { yes } => journal.set_operator(yes),
            // A server's window, in the world. Onto the menu, which draws it
            // in the server's frame and holds the world while it is up --
            // see the door block at the top of the frame.
            message @ (ServerMessage::OpenForm { .. }
            | ServerMessage::UpdateForm { .. }
            | ServerMessage::CloseForm { .. }) => menu.receive_form(&message),
            // The handshake's own messages, and a device key, belong to the
            // door (`network::connect`) and never arrive after it.
            ServerMessage::Handshake(_) | ServerMessage::DeviceKey { .. } => {}

            // On screen as well as in the log: an error the player
            // caused (nothing in hand, a recipe they cannot make) is a
            // reply to what they just did, and stderr is not where they
            // are looking.
            ServerMessage::Error(e) => {
                eprintln!("server error: {e}");
                // **On the HUD and not in the chat.** Every refusal used to
                // be written into the log as well, so an afternoon of
                // building left a column of "that does not go there" and
                // "you need a better tool for that" over whatever the other
                // players had said -- "удали эти тупые уведомления в чате о
                // том что я что то не так сделал". A refusal is about the
                // gesture just made, and the banner in front of it is where
                // that is read; a typed command's answer is a chat line from
                // the server (`run_command`) and is not this message.
                // ...and a refused run clears the bar, whatever the refusal
                // was. Every station refusal ends the run on the server
                // (`station_run`), so a client left drawing a marker would be
                // drawing a run nobody is judging any more. The words are
                // already in the notice above, which is where every other
                // refusal in the game lands.
                station_screen.run_refused();
                *notice = Some((e, Instant::now()));
            }

            ServerMessage::BodyWorn { x, y, z, worn } => {
                // What a dead player's body has on, for the figure the frame
                // draws it as. Kept whether or not the chunk has been
                // integrated yet -- see `ChunkManager::body_worn`.
                chunks.note_body_worn((x, y, z), worn);
            }
        }
    }
}

/// Applies a confirmed block change. Everything it dirties goes on the
/// **urgent** queue: a block edit is something the player is looking at
/// right now, and the sand simulation's updates are visible motion.
/// The un-integrated chunk queue, plus an index of which positions are
/// in it.
///
/// The index exists for `apply_change`: every block update asks "is this
/// edit for a chunk still waiting in the queue?", and the answer is
/// almost always no. Asking with a scan of the whole queue was
/// O(changes × arrivals) exactly when both are large -- terrain
/// streaming in while the sand and water simulations are running -- so
/// the common no is now a hash probe.
#[derive(Default)]
struct Arrivals {
    /// Packed, like everything the client keeps: a burst of streaming
    /// can leave hundreds waiting here, and at 131 KB a flat chunk that
    /// was tens of megabytes of queue.
    queue: VecDeque<primitive_shared::packed::PackedChunk>,
    /// How many queued chunks sit at each position -- a count rather
    /// than a set because a re-requested chunk can be queued twice.
    index: HashMap<ChunkPos, u32>,
}

impl Arrivals {
    fn push(&mut self, chunk: primitive_shared::packed::PackedChunk) {
        *self.index.entry(chunk.pos).or_insert(0) += 1;
        self.queue.push_back(chunk);
    }

    fn pop(&mut self) -> Option<primitive_shared::packed::PackedChunk> {
        let chunk = self.queue.pop_front()?;
        if let Some(count) = self.index.get_mut(&chunk.pos) {
            *count -= 1;
            if *count == 0 {
                self.index.remove(&chunk.pos);
            }
        }
        Some(chunk)
    }

    /// The queued chunk at `pos`, if any -- the probe is the fast path,
    /// the scan behind it runs only on a hit.
    fn get_mut(&mut self, pos: ChunkPos) -> Option<&mut primitive_shared::packed::PackedChunk> {
        if !self.index.contains_key(&pos) {
            return None;
        }
        self.queue.iter_mut().find(|c| c.pos == pos)
    }

    fn clear(&mut self) {
        self.queue.clear();
        self.index.clear();
    }

    fn len(&self) -> usize {
        self.queue.len()
    }
}

#[allow(clippy::too_many_arguments)]
/// A handful of chips where a block used to be.
///
/// **Read before the change is applied**, because what the burst is made
/// of is the block that *was* there -- afterwards the cell holds air and
/// there is nothing to take a texture from. Only for a cell that
/// actually emptied: a placement is a block arriving, and blocks do not
/// arrive in a shower of themselves.
fn burst_for(
    particles: &mut engine::particles::Particles,
    chunks: &ChunkManager,
    change: &primitive_shared::protocol::BlockChange,
) {
    // **The grass cut off a turf flies** (`garden::MOWN`), though the cell
    // did not empty: the mow is the one change of a block into the same
    // block that a player made happen with a swing, and the only thing it
    // changed on screen was one face's picture -- and on a phone, which
    // draws no blades, a picture a shade off the one it replaced.
    if let Some(was) = chunks.block_at(change.global_x, change.global_y, change.global_z) {
        if primitive_shared::garden::mown(was) == Some(change.block_id) {
            particles.grass_cut((change.global_x, change.global_y, change.global_z), primitive_shared::dig::left(was), was);
            return;
        }
    }
    if !primitive_shared::types::is_air(change.block_id) {
        return;
    }
    let Some(was) = chunks.block_at(change.global_x, change.global_y, change.global_z) else {
        return;
    };
    if primitive_shared::types::is_air(was) || primitive_shared::types::is_liquid(was) {
        return;
    }
    let cell = (change.global_x, change.global_y, change.global_z);
    // **A thing set down throws chips of the thing**, not of its cell's id.
    // `BLOCK_SET_DOWN` has no picture of its own -- the item is drawn from
    // what the server said lies there -- so its chips were the missing
    // texture's magenta and black.
    let was = if primitive_shared::types::is_set_down(was) {
        match chunks.set_down_items().find(|&(at, _, _)| at == cell) {
            Some((_, _, item)) => item,
            None => return,
        }
    } else {
        was
    };
    particles.block_broken(cell, was);
}

/// The noise a block update makes, if it makes one.
///
/// The twin of [`burst_for`], and it reads the world the same way: the
/// chunk still holds the *old* block when this runs, so a break knows
/// what it broke. `apply_change` is what overwrites it, immediately
/// afterwards.
///
/// Three updates in four make no sound at all, and the filtering is the
/// substance of this function rather than an optimisation:
///
/// * **Water finding its level** sends an update per cell per tick. A
///   stream would be a machine gun of bloops.
/// * **A block set to what it already was** happens whenever the server
///   re-affirms a cell, and is not an event.
/// * **A fire catching** is a block update whose new value is a lit
///   hearth, and it is not the sound of something being put down.
fn sound_for(
    audio: &Audio,
    soundscape: &mut Soundscape,
    chunks: &ChunkManager,
    change: &primitive_shared::protocol::BlockChange,
) {
    use primitive_shared::types as t;

    let cell = (change.global_x, change.global_y, change.global_z);
    let Some(was) = chunks.block_at(cell.0, cell.1, cell.2) else {
        // Out past what this client has loaded. Nothing to hear and
        // nothing to know about what used to be there.
        return;
    };
    if was == change.block_id {
        return;
    }

    if t::is_air(change.block_id) {
        // Water draining away, and air replacing air.
        if t::is_air(was) || t::is_liquid(was) {
            return;
        }
        soundscape.on_block_broken(audio, cell, was);
        return;
    }

    if t::is_liquid(change.block_id) {
        return;
    }
    // **Water freezing is silent.** Frost turns a pond's cells to ice one
    // at a time (`water::Frost`), and each turn arrived here as a block that
    // was not there before -- the placement knock, so a lake icing over
    // at dusk sounded like somebody laying glass tiles across it for an
    // hour. Ice forms without a sound; it is the breaking that is heard.
    if t::is_liquid(was) && matches!(t::block_kind(change.block_id), t::BLOCK_ICE | t::BLOCK_ICE_SHEET) {
        return;
    }
    // ...and a sheet thickening or thinning is the same silence: it is the
    // cold's, and only the sheet giving way under a body is heard
    // (`ServerMessage::IceCracked`).
    if primitive_shared::ice::eighths(was).is_some() && primitive_shared::ice::eighths(change.block_id).is_some() {
        return;
    }
    // A door swung by somebody else: the lid of a chest is the same knock of
    // wood, opening and shutting. Once for the two halves, at the lower one.
    // The swinger's own client heard it when it swung (`door_swing`), and
    // hears nothing here: the server's word arrives as what it already shows.
    if t::is_door(was) && t::block_kind(was) == t::block_kind(change.block_id) {
        if t::block_kind(was) == t::BLOCK_DOOR {
            let sfx = if t::door_is_open(change.block_id) { audio::Sfx::ChestOpen } else { audio::Sfx::ChestClose };
            audio.play_at_block(sfx, cell, 0.9, 1.0);
        }
        return;
    }
    if t::is_burning(change.block_id) && !t::is_burning(was) {
        audio.play_at_block(audio::Sfx::Ignite, cell, 0.9, 1.0);
        return;
    }
    // **A board that burned through is not a board somebody set down.**
    // A burning log or a burning plank ends as its charred self, and that
    // update used to go down the `on_block_placed` path -- so a house
    // burning down sounded like somebody quietly building it, one plank a
    // second. What it is is timber giving way: the crack and the rumble,
    // and no blow in front of it, because nobody swung anything.
    if primitive_shared::wildfire::charred(was) == Some(change.block_id) {
        let middle =
            glam::DVec3::new(f64::from(cell.0) + 0.5, f64::from(cell.1) + 0.5, f64::from(cell.2) + 0.5);
        soundscape.on_gave_way(audio, middle, was);
        return;
    }
    // **A quarter off a block being dug is not a block set down.** It
    // arrives as a change from one rock to less of the same rock, and it
    // went down the path below -- so every slice knocked like a stone laid
    // on a wall. See `dig::took_a_slice`.
    if primitive_shared::dig::took_a_slice(was, change.block_id) {
        soundscape.on_slice_taken(audio, cell, was);
        return;
    }
    // **...and neither is the grass cut off a turf, or the sod lifted off
    // it.** Both arrive as one block turning into another that is not air,
    // and both went down the placement path: a mow was heard as a block of
    // turf being *set down* (`garden::MOWN`), and the sod coming off as a
    // block of earth laid. The mow is the sound of a tuft pulled, because
    // that is what came off; the sod is the soil's quarter, which is the
    // sound a spade in the turf already borrows (`bank::slice_of`).
    if primitive_shared::garden::mown(was) == Some(change.block_id) {
        soundscape.on_mown(audio, cell);
        return;
    }
    if t::block_kind(was) == t::BLOCK_GRASS && t::block_kind(change.block_id) == t::BLOCK_DIRT {
        soundscape.on_slice_taken(audio, cell, was);
        return;
    }
    soundscape.on_block_placed(audio, cell, change.block_id);
}

/// What swinging the door at `at` changes: that half, and its partner if
/// its partner is standing there -- the server's `swing_door`, asked of the
/// world this client can see, so the prediction is the same two cells the
/// server will write. Never empty: the clicked half comes first.
fn door_swing(
    chunks: &ChunkManager,
    at: (i32, i32, i32),
    block: BlockId,
) -> Vec<primitive_shared::protocol::BlockChange> {
    use primitive_shared::types::{door_partner, door_swung};
    let change = |(x, y, z): (i32, i32, i32), block_id| primitive_shared::protocol::BlockChange {
        global_x: x,
        global_y: y,
        global_z: z,
        block_id,
    };
    let mut changes = vec![change(at, door_swung(block))];
    if let Some((other, expected)) = door_partner(at, block) {
        if chunks.block_at(other.0, other.1, other.2) == Some(expected) {
            changes.push(change(other, door_swung(expected)));
        }
    }
    changes
}

/// **The turf under this player's own break, mown as the break lands.**
///
/// The server mows it (`garden::presses_the_turf`, in `net::connection`)
/// and says so in a message of its own, after the one that empties the
/// cell -- and the meadow grows its blades on any turf with air over it
/// (`engine::meadow`). Between the two messages, if they fell in different
/// frames, a lawn stood where the flower had been: the very blades the fix
/// took away, back for a frame or for as long as the second message took.
/// So the client mows it the moment it hears its own break, by the shared
/// rule the server mows by; the server's message then changes nothing.
///
/// **Only this player's break** (`game::is_my_break`). A flower that burnt
/// or was eaten is taken by the server without a mow, and a client that
/// mowed under it anyway would hold stubble the server never had -- a
/// disagreement no later message would ever correct.
pub(crate) fn turf_under_my_break(
    chunks: &ChunkManager,
    change: &primitive_shared::protocol::BlockChange,
    mine: bool,
) -> Option<primitive_shared::protocol::BlockChange> {
    let (x, y, z) = (change.global_x, change.global_y, change.global_z);
    if !mine || change.block_id != BLOCK_AIR {
        return None;
    }
    let broken = chunks.block_at(x, y, z)?;
    if !primitive_shared::garden::presses_the_turf(broken) {
        return None;
    }
    let mown = chunks.block_at(x, y - 1, z).and_then(primitive_shared::garden::mown)?;
    Some(primitive_shared::protocol::BlockChange { global_x: x, global_y: y - 1, global_z: z, block_id: mown })
}

fn apply_change(
    chunks: &mut ChunkManager,
    light: &mut LightMap,
    arrivals: &mut Arrivals,
    urgent: &mut VecDeque<ChunkPos>,
    dirty_set: &mut MeshQueueSet,
    versions: &mut HashMap<ChunkPos, u64>,
    change: primitive_shared::protocol::BlockChange,
) {
    // The edit may land on a chunk that has arrived but hasn't been
    // integrated yet. Applying it to the queued copy keeps it -- without
    // this, edits made during a burst of chunk loading would silently
    // vanish, which is exactly the kind of desync that's miserable to
    // debug later.
    if change.global_y >= 0 && (change.global_y as usize) < primitive_shared::types::CHUNK_SIZE_Y {
        let (pos, lx, lz) = ChunkPos::from_global(change.global_x, change.global_z);
        if let Some(pending) = arrivals.get_mut(pos) {
            pending.set(lx, change.global_y as usize, lz, change.block_id);
            return;
        }
    }

    let Some(pos) = chunks.apply_block_update(
        change.global_x,
        change.global_y,
        change.global_z,
        change.block_id,
    ) else {
        return; // not loaded, or nothing actually changed
    };
    bump_version(versions, pos);
    mark_urgent(urgent, dirty_set, pos);

    // Incremental relight: only the cells this edit actually reaches are
    // recomputed, and only the chunks whose light changed come back.
    for changed in light.set_block(
        &*chunks,
        change.global_x,
        change.global_y,
        change.global_z,
        change.block_id,
    ) {
        mark_urgent(urgent, dirty_set, changed);
    }

    // An edit on a chunk border changes the neighbour's face culling and
    // lighting too -- otherwise breaking a block at the seam leaves a
    // hole you can see straight through into the void.
    let local_x = change.global_x.rem_euclid(16);
    let local_z = change.global_z.rem_euclid(16);
    let dx = if local_x == 0 {
        -1
    } else if local_x == 15 {
        1
    } else {
        0
    };
    let dz = if local_z == 0 {
        -1
    } else if local_z == 15 {
        1
    } else {
        0
    };
    for (ox, oz) in [(dx, 0), (0, dz), (dx, dz)] {
        if ox == 0 && oz == 0 {
            continue;
        }
        let neighbour = ChunkPos::new(pos.x + ox, pos.z + oz);
        if chunks.is_loaded(neighbour) {
            bump_version(versions, neighbour);
            mark_urgent(urgent, dirty_set, neighbour);
        }
    }
}

/// Which chunks are waiting to be meshed, and which of them are waiting
/// on the *urgent* queue.
///
/// A set would do for the first question, and that is what this was.
/// The second question is the one that cost: promoting a chunk that is
/// already queued has to know whether it is already in `urgent`, and
/// asking a `VecDeque` costs a scan of it. That is fine at the handful
/// of edits a player makes by hand and stops being fine the moment
/// something in the world edits blocks on its own -- a tick of flowing
/// water is dozens of changes across a dozen chunks, each one scanning
/// a queue the others are filling. Quadratic, in the frame loop, and
/// invisible until there is a flood on screen.
///
/// So the answer is carried instead of searched for: `true` means "this
/// position is in the urgent deque". The invariant is exactly that, and
/// it holds because the flag is set only when something is pushed and
/// cleared only by removing the entry outright.
type MeshQueueSet = HashMap<ChunkPos, bool>;

fn mark_dirty(dirty: &mut VecDeque<ChunkPos>, dirty_set: &mut MeshQueueSet, pos: ChunkPos) {
    if let std::collections::hash_map::Entry::Vacant(slot) = dirty_set.entry(pos) {
        slot.insert(false);
        dirty.push_back(pos);
    }
}

/// What becomes of a mesh a worker hands back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Landing {
    /// Built from the chunk as it still is: onto the screen.
    Upload,
    /// Built from an older copy of a chunk that is still loaded: thrown
    /// away, and the chunk queued again.
    Stale,
    /// Built for a chunk that has since been unloaded: thrown away, and
    /// nothing queued.
    Evicted,
}

/// Decides what a finished mesh is, before anything is uploaded.
///
/// **A chunk unloaded while its mesh was being built used to come back
/// onto the screen and stay there for good.** The version is the only
/// thing this used to ask, and unloading a chunk does not change its
/// version -- so a job still on a worker when `request_and_unload` let the
/// chunk go landed with a matching number and went into the renderer's
/// map. Nothing ever took it out again: the unload had already happened,
/// and it only ever visits chunks the manager still holds. What stood
/// there was a piece of the world past the edge of the streamed disc,
/// with no chunk behind it and nothing to replace it until the player came
/// back that way. The fog culls everything past its end, so with the fog
/// on it could not be seen; with the fog off it was exactly what the
/// report photographed: things standing in the sky beyond where the world
/// ends.
///
/// Asked here rather than prevented at the unload, and that was weighed:
///
/// * **Bumping the version on unload** would make the late mesh `Stale`
///   and throw it away too. It also queues the position again for a chunk
///   nobody holds -- which `dispatch_meshing` skips -- and when the chunk
///   comes back before its light has, the queued job meshes it lit as open
///   sky. Two paths through the stale arm for one fact it was not written
///   about.
/// * **Not drawing meshes past the disc in `render`** hides the picture
///   and keeps the leak: every one of them holds its space in the arena
///   for the rest of the session, and a trail of them grows behind a
///   player on a raft.
///
/// Evicted before stale: a chunk that is gone is gone whatever its number
/// says.
fn landing(chunks: &ChunkManager, versions: &HashMap<ChunkPos, u64>, pos: ChunkPos, version: u64) -> Landing {
    if !chunks.is_loaded(pos) {
        return Landing::Evicted;
    }
    if versions.get(&pos).copied().unwrap_or(0) != version {
        return Landing::Stale;
    }
    Landing::Upload
}

/// Bumps a chunk's version. Anything already being meshed for it is now
/// stale and will be discarded when it comes back.
fn bump_version(versions: &mut HashMap<ChunkPos, u64>, pos: ChunkPos) {
    *versions.entry(pos).or_insert(0) += 1;
}

/// Same, but for chunks the player just edited: they go on the urgent
/// queue, which is drained first.
fn mark_urgent(
    urgent: &mut VecDeque<ChunkPos>,
    dirty_set: &mut MeshQueueSet,
    pos: ChunkPos,
) {
    // Already on the urgent queue: nothing to do. Otherwise it goes on,
    // whether it was queued as ordinary work (promoted -- the stale
    // entry in `dirty` is skipped when it comes up, because the set no
    // longer holds the position by then) or not queued at all.
    let already_urgent = dirty_set.entry(pos).or_insert(false);
    if !*already_urgent {
        *already_urgent = true;
        urgent.push_back(pos);
    }
}

/// What a chunk's mesh lays over its blocks that the blocks do not say: the
/// turf's blades (`engine::meadow`) and which of its flowers are in flower
/// (`types::is_in_bloom`).
///
/// **One value, carried beside the stones' and the leaves' lines**, because
/// it changes a chunk's mesh without moving it across any line: a player who
/// steps the grass row, or a world that turns from spring to summer, has
/// chunks whose level, stones and canopy are all what they were and whose
/// mesh is not. `restripe_detail_levels` compares what a chunk was built with
/// against this and queues the ones that differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Vegetation {
    /// How thick the world's meadow grows (`Welcome::grass`), chosen when
    /// the world was made.
    pub blades: crate::engine::meadow::Density,
    /// How far out the player draws it (`ClientSettings::grass_reach`).
    /// Both halves in the key, because either one changed rebuilds the
    /// chunks inside the line and nothing else.
    pub reach: crate::engine::meadow::Reach,
    /// The season the flowers are drawn in, or `None` for every flower in
    /// flower -- the tools' and the tests' world.
    pub season: Option<primitive_shared::season::Season>,
    /// The day of the year the turf and the crowns are drawn on
    /// (`engine::year`), or `None` for summer's pictures everywhere. **Every
    /// chunk, coarse ones too**, unlike the blades and the flowers: a wood on
    /// the horizon is as bare in January as the one the player stands in.
    pub year: Option<crate::engine::year::YearKey>,
}

impl Vegetation {
    /// No blades and every flower out: the world as the mesher drew it
    /// before either existed.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) const NONE: Vegetation =
        Vegetation { blades: crate::engine::meadow::Density::Off, reach: crate::engine::meadow::Reach::Off, season: None, year: None };
}

/// What the detail scan was last run for (`frame::streaming::mesh`): the
/// player's chunk, the coarse line and its quality, the stones' and the
/// canopy's lines and what grows over the ground. A scan runs again when
/// any of it changes.
pub(crate) type LodKey = (ChunkPos, i32, crate::engine::lod::Quality, (i32, i32, Vegetation));

/// What the mesh of a chunk on screen was built at, and the skyline that
/// decided it -- a mountain's bands start nearer (`lod::band_start`), so
/// the level alone is not enough to say whether it still holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Detail {
    level: u8,
    skyline: i32,
    /// How much thickness its stones were given (`lod::stones_at`). A line
    /// of its own rather than a level -- two lines now -- because it
    /// coarsens nothing, and both are much nearer than the first band.
    relief: crate::engine::lod::StoneDetail,
    /// Whether its canopy was built see-through, with the insides of its
    /// crowns (`lod::leaves_see_through_at`). Another line of its own, for
    /// `relief`'s reason, and recorded for coarse chunks too so a chunk
    /// coming back to full detail is judged against what it last was.
    see_through: bool,
    /// Whether a see-through canopy kept the insides of its crowns
    /// (`lod::crowns_keep_insides_at`). A line of its own for `relief`'s
    /// reason; meaningless for a shell, which never has them.
    insides: bool,
    /// The blades it was given (`Off` past the player's blade line or in a
    /// coarse chunk) and the season its flowers were drawn in.
    blades: crate::engine::meadow::Density,
    season: Option<primitive_shared::season::Season>,
    /// The day of the year its turf and crowns were drawn on.
    year: Option<crate::engine::year::YearKey>,
}

/// `PRIMITIVE_MEADOW=off|sparse|thick|lush`: the world's meadow, overridden.
///
/// **A hook rather than a world made four times**, for the reason every
/// switch in `CLAUDE.md` is one: the cost of each thickness was measured by
/// running one binary once a step, and since the thickness became the
/// world's (`Welcome::grass`) the only other way to change it is the
/// new-world form -- which a phone cannot be made to tap.
fn meadow_override() -> Option<crate::engine::meadow::Density> {
    use crate::engine::meadow::Density;
    let raw = std::env::var("PRIMITIVE_MEADOW").ok()?;
    let density = match raw.trim() {
        "off" | "0" => Density::Off,
        "sparse" | "1" => Density::Sparse,
        "thick" | "2" => Density::Thick,
        "lush" | "3" => Density::Lush,
        other => {
            eprintln!("PRIMITIVE_MEADOW={other} is none of off, sparse, thick, lush; ignored");
            return None;
        }
    };
    println!("[opt] meadow={density:?} (PRIMITIVE_MEADOW), whatever the world says");
    Some(density)
}

/// What blades a chunk `distance` away is given at the world's density and
/// the player's reach, knowing what it was built with. See
/// `meadow::meshes_blades_at`.
fn blades_at(distance: f32, wanted: Vegetation, built: crate::engine::meadow::Density) -> crate::engine::meadow::Density {
    // "Currently in" means "built with blades of any step": a step changed
    // under a chunk inside the line keeps it inside while its mesh catches up.
    if crate::engine::meadow::meshes_blades_at(distance, wanted.reach, built != crate::engine::meadow::Density::Off) {
        wanted.blades
    } else {
        crate::engine::meadow::Density::Off
    }
}

/// How far a chunk is from the player's, in chunks.
///
/// One definition, used by the scan below and by the dispatch that
/// submits the job: two expressions of "how far away is it" that drifted
/// apart would show as a ring of chunks rebuilding every frame, each
/// side insisting the other had the level wrong.
fn chunk_distance(pos: ChunkPos, player_chunk: ChunkPos) -> f32 {
    let dx = (pos.x - player_chunk.x) as f32;
    let dz = (pos.z - player_chunk.z) as f32;
    (dx * dx + dz * dz).sqrt()
}

/// Re-levels the world around a player who has moved, queueing whatever
/// now wants a different mesh.
///
/// **Through the ordinary dirty queue, deliberately.** A ring of chunks
/// crossing a threshold together is exactly the kind of burst
/// `mesh_budget_ms` exists to spread out, and giving detail levels a
/// path of their own would be a second budget to get wrong. What the
/// player sees is the horizon sharpening over a second or so as they
/// walk toward it, which is what it should look like.
///
/// The version bump is what makes this safe against a player who turns
/// around: a job for the level we no longer want is already in flight,
/// and this is the same machinery that throws away a mesh overtaken by
/// an edit. Without it, the coarse mesh could land *after* the fine one
/// and the chunk would stay blurred until something else disturbed it.
// Eight, and the eighth is the flag below. Gathering them into a struct
// would be a struct with one caller, built at the call site out of the
// same eight values -- see `dispatch_meshing` beside it, which carries
// thirteen for the same reason: these are the things the function needs
// and every one of them is decided somewhere else.
#[allow(clippy::too_many_arguments)]
fn restripe_detail_levels(
    // Whether the *quality* changed rather than the player moving. A
    // quality change moves no chunk across a threshold and yet changes
    // what every coarse chunk is made of, so it is the one case where a
    // chunk whose level is unchanged still has to be rebuilt.
    quality_changed: bool,
    chunks: &ChunkManager,
    player_chunk: ChunkPos,
    lod_chunks: i32,
    // The two lines the player moves: `ClientSettings::relief_chunks` and
    // `ClientSettings::transparent_leaves_chunks`. A changed setting needs
    // no flag of its own, unlike the quality: it moves chunks across its
    // line, and the comparison below finds exactly those.
    relief_chunks: i32,
    leaf_chunks: i32,
    // The player's grass step and the season. See `Vegetation`.
    vegetation: Vegetation,
    chunk_lod: &mut HashMap<ChunkPos, Detail>,
    versions: &mut HashMap<ChunkPos, u64>,
    dirty: &mut VecDeque<ChunkPos>,
    dirty_set: &mut MeshQueueSet,
) {
    // A chunk that has fallen out of range is not a level any more, and
    // one that comes back has to be able to arrive without inheriting
    // the level it had two hundred blocks ago.
    chunk_lod.retain(|pos, _| chunks.is_loaded(*pos));

    let mut changed: Vec<(ChunkPos, f32)> = Vec::new();
    for (&pos, built) in chunk_lod.iter() {
        let distance = chunk_distance(pos, player_chunk);
        // **The skyline the chunk was last meshed with, not the one it
        // has now.** Asking the chunk means walking its top section, for
        // every loaded chunk, on every step across a boundary -- on the
        // main thread. And nothing is lost: an edit that moves a skyline
        // queues a remesh, and the dispatch records the new one.
        let start = crate::engine::lod::band_start(lod_chunks, built.skyline);
        let moved = crate::engine::lod::level_at(distance, start, built.level) != built.level;
        // ...and the nearer line where stones lose their thickness
        // (`lod::RELIEF_CHUNKS`), which moves no level and still changes
        // the mesh.
        let relief_moved = crate::engine::lod::stones_at(distance, relief_chunks, built.relief) != built.relief;
        // ...and the see-through canopy's line. **Only for a chunk at full
        // detail**: a coarse chunk's crowns are shells whichever side of it
        // the chunk is, and rebuilding one for a flag its mesh ignores is a
        // remesh for nothing. The dispatch still records the answer, so the
        // chunk is judged correctly the moment it comes back to level 0.
        let leaves_moved = built.level == 0
            && (crate::engine::lod::leaves_see_through_at(distance, leaf_chunks, built.see_through) != built.see_through
                // ...and, inside a see-through canopy, the line past which
                // its crowns lose their insides.
                || (built.see_through
                    && crate::engine::lod::crowns_keep_insides_at(distance, built.insides) != built.insides));
        // **A coarse chunk is rebuilt when the quality changes even
        // though its level did not.** The level says how blocky the
        // ground is; the quality says what else that chunk gives up --
        // its real lighting, its grass -- and neither is visible in the
        // number this loop compares. A fine chunk is not touched: there
        // is nothing about it that the quality has an opinion on.
        // ...and the blades and the flowers (`Vegetation`), for a chunk at
        // full detail: a coarse chunk draws neither, whichever side of the
        // line it is.
        let vegetation_moved = built.level == 0
            && (blades_at(distance, vegetation, built.blades) != built.blades
                || built.season != vegetation.season);
        // ...and the year (`engine::year`), at every level: the key moves at
        // most once a day, and then every chunk with a wood or a meadow in it
        // goes round the dirty queue nearest first, inside the frame's
        // meshing budget, as a player walking into new ground does.
        let year_moved = built.year != vegetation.year;
        if moved || relief_moved || leaves_moved || vegetation_moved || year_moved || (quality_changed && built.level > 0) {
            changed.push((pos, distance));
        }
    }
    // Nearest first. The chunks that just came *into* the fine band are
    // the near ones and the ones the player is walking at; the ones
    // dropping to coarse are behind them and can wait. The queue is a
    // plain FIFO, so this order is the only say we get.
    changed.sort_unstable_by(|a, b| a.1.total_cmp(&b.1));
    for (pos, _) in changed {
        bump_version(versions, pos);
        mark_dirty(dirty, dirty_set, pos);
    }
}

/// Fills neighbourhoods for dirty chunks and hands them to the mesher
/// threads.
///
/// The main thread's share of meshing is now just this fill (a few
/// hundred lookups per chunk), so the budget it spends is small and
/// predictable -- which is the point: the old version could not bound
/// its own cost, because a single chunk's mesh exceeded the whole
/// budget and the check only happened between chunks.
///
/// The urgent queue goes first: a chunk the player just edited must not
/// wait behind terrain streaming.
#[allow(clippy::too_many_arguments)]
fn dispatch_meshing(
    urgent: &mut VecDeque<ChunkPos>,
    dirty: &mut VecDeque<ChunkPos>,
    dirty_set: &mut MeshQueueSet,
    versions: &HashMap<ChunkPos, u64>,
    mesher: &mut mesher::Mesher,
    chunks: &ChunkManager,
    light: &LightMap,
    player_chunk: ChunkPos,
    lod_chunks: i32,
    // How much a coarse chunk may give up. Passed rather than read from
    // the settings here, for the reason every other number in this
    // signature is: the tests that call this have no settings file.
    lod_quality: crate::engine::lod::Quality,
    // The two lines of `restripe_detail_levels`, passed for the same reason.
    relief_chunks: i32,
    leaf_chunks: i32,
    // ...and what grows over the ground, for the same reason. See
    // `Vegetation`.
    vegetation: Vegetation,
    chunk_lod: &mut HashMap<ChunkPos, Detail>,
    budget_ms: f32,
    debug_stats: &mut DebugStats,
) {
    let started = Instant::now();
    let budget = Duration::from_secs_f32(budget_ms / 1000.0);
    // Don't run far ahead of the workers: queued work that's already
    // stale by the time it's meshed is wasted, and the pooled buffers
    // are finite.
    let max_in_flight = mesher.workers() * 2;

    loop {
        if mesher.in_flight() >= max_in_flight || started.elapsed() >= budget {
            break;
        }
        let Some(pos) = urgent.pop_front().or_else(|| dirty.pop_front()) else {
            break;
        };
        // A position can sit in both queues after being promoted; the
        // set is the authority on whether it still needs work.
        //
        // Taking the entry out is also what clears its urgent flag, and
        // the two cannot get out of step: `dirty` is only ever popped
        // once `urgent` is empty, so nothing popped from it can still be
        // flagged as waiting there.
        if dirty_set.remove(&pos).is_none() {
            continue;
        }
        if chunks.get(pos).is_none() {
            continue; // unloaded while queued
        }

        let version = versions.get(&pos).copied().unwrap_or(0);
        // **Decided here rather than looked up**, so that a chunk
        // arriving on the horizon is built coarse the first time
        // instead of being built fine and then rebuilt. The level it is
        // currently drawn at is what makes the threshold sticky; a
        // chunk nobody has meshed yet has none, and full detail is the
        // right assumption for the one case that matters -- the ground
        // the player is standing on. See `engine::lod::level_at`.
        //
        // After the fill, because the fill is what finds the skyline, and
        // a mountain's bands start nearer than a meadow's
        // (`lod::band_start`).
        let mut cache = mesher.take_cache();
        let filling = ui::debug::cpu_split_on().then(Instant::now);
        cache.fill(pos, chunks, light);
        if let Some(filling) = filling {
            debug_stats.fill_ms_this_second += filling.elapsed().as_secs_f32() * 1000.0;
        }
        // What is in the pit kilns here, which the blocks do not say.
        cache.set_pottery(chunks.pit_pottery_in(pos));
        // ...and the water its holders hold, which the blocks do not say
        // either (`primitive_shared::held`).
        cache.set_held(chunks.held_in(pos));
        // ...and which chests here have their lid in the frame's hands
        // rather than in this mesh (`ServerMessage::ChestLid`).
        cache.set_swung_lids(chunks.lids_in(pos));
        let skyline = cache.ceiling();
        let level = crate::engine::lod::level_at(
            chunk_distance(pos, player_chunk),
            crate::engine::lod::band_start(lod_chunks, skyline),
            chunk_lod.get(&pos).map_or(0, |built| built.level),
        );
        // Near enough for a stone's thickness to be a pixel, or laid flat. A
        // chunk nobody has meshed yet counts as having it, for the reason a
        // level starts at full detail.
        let relief = crate::engine::lod::stones_at(
            chunk_distance(pos, player_chunk),
            relief_chunks,
            chunk_lod.get(&pos).map_or(crate::engine::lod::StoneDetail::Full, |built| built.relief),
        );
        cache.lay_stones(relief);
        // See-through near, a shell past the player's line; a chunk nobody
        // has meshed counts as see-through, for the stones' reason.
        let see_through = crate::engine::lod::leaves_see_through_at(
            chunk_distance(pos, player_chunk),
            leaf_chunks,
            chunk_lod.get(&pos).is_none_or(|built| built.see_through),
        );
        cache.draw_leaves_solid(!see_through);
        // ...and a see-through crown's inside near, its outside alone past
        // `lod::CROWN_INSIDES_CHUNKS`. A chunk nobody has meshed counts as
        // having it, for the stones' reason.
        let insides = crate::engine::lod::crowns_keep_insides_at(
            chunk_distance(pos, player_chunk),
            chunk_lod.get(&pos).is_none_or(|built| built.insides),
        );
        cache.hollow_crowns(see_through && !insides);
        // The turf's blades inside the player's line, and the flowers in the
        // season they are in. A chunk nobody has meshed counts as having no
        // blades, which is the stricter side of the line's margin.
        let blades = if level == 0 {
            blades_at(
                chunk_distance(pos, player_chunk),
                vegetation,
                chunk_lod.get(&pos).map_or(crate::engine::meadow::Density::Off, |built| built.blades),
            )
        } else {
            crate::engine::meadow::Density::Off
        };
        cache.grow_blades(blades);
        if let Some(season) = vegetation.season {
            cache.in_season(season);
        }
        if let Some(key) = vegetation.year {
            cache.in_year(key, &chunks.trunks_near(pos));
        }
        chunk_lod.insert(pos, Detail { level, skyline, relief, see_through, insides, blades, season: vegetation.season, year: vegetation.year });
        mesher.submit(pos, version, level, lod_quality, cache);
        debug_stats.chunks_meshed_this_second += 1;
    }

    debug_stats.mesh_time_ms_this_second += started.elapsed().as_secs_f32() * 1000.0;
}

/// Uploads whatever the mesher threads finished and returns their
/// buffers to the pool.
#[allow(clippy::too_many_arguments)]
fn collect_worker_results(
    mesher: &mut mesher::Mesher,
    graphics: &mut GraphicsState,
    chunks: &mut ChunkManager,
    light: &mut LightMap,
    urgent: &mut VecDeque<ChunkPos>,
    dirty: &mut VecDeque<ChunkPos>,
    dirty_set: &mut MeshQueueSet,
    versions: &HashMap<ChunkPos, u64>,
    player_chunk: ChunkPos,
    budget_ms: f32,
    debug_stats: &mut DebugStats,
) {
    let started = Instant::now();
    let budget = Duration::from_secs_f32(budget_ms / 1000.0);

    // The channel is emptied whatever happens -- see `Mesher::drain`.
    // What is rationed below is *landing* the results, not receiving
    // them.
    mesher.drain(player_chunk);
    // Chunks whose lighting just landed, plus their neighbours. Each is
    // queued for meshing only once its own neighbourhood has settled --
    // see `ChunkManager::neighbourhood_settled`.
    let mut newly_lit: Vec<ChunkPos> = Vec::new();

    while let Some(finished) = mesher.take_pending() {
        match finished {
            mesher::Finished::Mesh {
                pos,
                version,
                buffers,
                cache,
            } => {
                match landing(chunks, versions, pos, version) {
                    Landing::Upload => {}
                    // Drop a mesh the world has moved past, and queue the
                    // chunk again so it gets a fresh one. Without this a
                    // slower worker's stale result can overwrite a newer
                    // mesh and leave holes where a block was just broken.
                    Landing::Stale => {
                        debug_stats.stale_meshes_discarded += 1;
                        mark_urgent(urgent, dirty_set, pos);
                        mesher.recycle(cache, buffers);
                        continue;
                    }
                    // Nothing to queue: the chunk is gone, and if it comes
                    // back its light landing queues it like any arrival.
                    Landing::Evicted => {
                        debug_stats.stale_meshes_discarded += 1;
                        mesher.recycle(cache, buffers);
                        continue;
                    }
                }

                if buffers.indices.is_empty() {
                    // An all-air chunk still has to drop any stale mesh,
                    // or the blocks you just mined stay on screen.
                    graphics.drop_chunk_mesh(pos);
                } else {
                    graphics.set_chunk_mesh(pos, &buffers);
                }
                // The lids this mesh leaves out change hands now, on the
                // frame it goes on screen. See `ChunkManager::note_meshed_lids`.
                chunks.note_meshed_lids(pos, cache.swung_lids());
                // ...and a felled tree's logs, which the frame draws until
                // this version is the one drawn (`tree_fall`).
                chunks.note_mesh_on_screen(pos, version);
                mesher.recycle(cache, buffers);
            }

            mesher::Finished::Light { pos, data } => {
                // The worker did the isolated pass; the seam
                // reconciliation touches the shared map and stays here.
                if chunks.is_loaded(pos) {
                    for changed in light.insert_packed(chunks, pos, *data) {
                        newly_lit.push(changed);
                    }
                    newly_lit.push(pos);
                    // This chunk's arrival may be the last thing its
                    // neighbours were waiting for.
                    for (dx, dz) in NEIGHBOUR_OFFSETS {
                        newly_lit.push(ChunkPos::new(pos.x + dx, pos.z + dz));
                    }
                    debug_stats.chunks_integrated_this_second += 1;
                }
                let _ = &urgent;
            }
        }

        // After at least one, never before: a frame that landed nothing
        // is a frame the queue grew in, and a queue that only grows is
        // terrain that never arrives. The check is at the bottom of the
        // loop for exactly that reason.
        if started.elapsed() >= budget {
            break;
        }
    }

    queue_settled(newly_lit, chunks, light, dirty, dirty_set, player_chunk);

    debug_stats.upload_time_ms_this_second += started.elapsed().as_secs_f32() * 1000.0;
}

/// Queues meshing only for chunks whose neighbourhood has settled.
/// Meshing a chunk before its neighbours arrive means meshing it again
/// for each one -- which is what made the frame rate sag while terrain
/// streamed in. "Settled" means lit as well as loaded: see
/// [`neighbourhood_lit`].
fn queue_settled(
    newly_lit: Vec<ChunkPos>,
    chunks: &ChunkManager,
    light: &LightMap,
    dirty: &mut VecDeque<ChunkPos>,
    dirty_set: &mut MeshQueueSet,
    player_chunk: ChunkPos,
) {
    for pos in newly_lit {
        if chunks.is_loaded(pos) && light.is_lit(pos) && neighbourhood_lit(chunks, light, pos, player_chunk) {
            mark_dirty(dirty, dirty_set, pos);
        }
    }
}

/// Whether a chunk can be meshed once and for all: every neighbour inside
/// the streamed area is loaded **and lit**.
///
/// **`ChunkManager::neighbourhood_settled` asks only for loaded**, and
/// loading and lighting are two moments now: a chunk goes into the world
/// the frame it arrives (`integrate_chunks`), and its light comes back from
/// a worker some frames later, in whatever order the workers finish. A
/// neighbour that is loaded but not yet lit is copied into the fill as full
/// sky (`Neighbourhood::fill`), so a chunk meshed in that gap was built with
/// a seam lit as open sky, certain to be wrong -- and each neighbour's light
/// landing queued it again, because the Light arm pushes all eight
/// neighbours. Up to eight mesh jobs for one chunk, of which only the last
/// was ever kept. `a_streamed_chunk_is_meshed_once_rather_than_once_per_neighbour_lit_after_it`
/// counts them.
///
/// Waiting costs the player nothing they could see: the mesh that survives
/// is the one that would have been built anyway, built on the frame the
/// last neighbour lights instead of being built three times on the way.
///
/// Rejected: keeping the early mesh and refusing the later ones. That
/// leaves the seam lit as sky on screen for good, which is the one thing the
/// later mesh was for.
fn neighbourhood_lit(chunks: &ChunkManager, light: &LightMap, pos: ChunkPos, player_chunk: ChunkPos) -> bool {
    chunks.neighbourhood_settled(pos, player_chunk)
        && NEIGHBOUR_OFFSETS.iter().all(|&(dx, dz)| {
            let neighbour = ChunkPos::new(pos.x + dx, pos.z + dz);
            !chunks.is_loaded(neighbour) || light.is_lit(neighbour)
        })
}

/// Moves arrived chunks into the world, within a per-frame time budget.
///
/// **This is the fix for the freezes.** Receiving a chunk is cheap;
/// integrating one means computing its lighting, which walks 256 columns
/// and flood-fills from every seam and light source. The server streams
/// several chunks per tick, so after any brief stall a whole burst was
/// sitting in the channel and got integrated in a single frame -- tens
/// to hundreds of milliseconds of the game simply not responding.
///
/// Now arrival and integration are separate: the socket is drained
/// eagerly (so the server never sees a stalled reader), and only this
/// step is rationed. The world streams in a few chunks slower; the frame
/// rate stops collapsing.
#[allow(clippy::too_many_arguments)]
fn integrate_chunks(
    arrivals: &mut Arrivals,
    chunks: &mut ChunkManager,
    mesher: &mut mesher::Mesher,
    budget_ms: f32,
    debug_stats: &mut DebugStats,
    // Told about every chunk that goes in, so it can be surveyed on the
    // map's own budget -- see `logic::map::ExploredMap::catch_up`.
    explored: &mut logic::map::ExploredMap,
) {
    let started = Instant::now();
    let budget = Duration::from_secs_f32(budget_ms / 1000.0);

    while let Some(chunk) = arrivals.pop() {
        let pos = chunk.pos;
        explored.note_chunk(pos);

        // Copy the blocks straight out of the arriving chunk, *before*
        // handing it to the world.
        //
        // The obvious-looking alternative -- read them back out of the
        // ChunkManager -- costs a hash lookup per cell, 16,384 of them
        // per chunk. That measured at ~19 ms per chunk and was the whole
        // of the remaining frame-rate sag while terrain streamed in.
        // The chunk goes in and comes back shared, so the worker gets
        // the same packed blocks rather than a copy of them; it decodes
        // them itself, off this thread.
        let shared = chunks.insert(chunk);

        // The pure, expensive half of lighting goes to a worker; the
        // seam reconciliation happens in `collect_worker_results`.
        mesher.submit_lighting(pos, shared);

        if started.elapsed() >= budget {
            break;
        }
    }

    debug_stats.chunk_time_ms_this_second += started.elapsed().as_secs_f32() * 1000.0;
}

#[cfg(test)]
mod ui_key_tests {
    use super::*;

    fn game_key() -> UiKey {
        UiKey {
            in_game: true,
            aspect: 1.78f32.to_bits(),
            health: 20.0f32.to_bits(),
            max_health: 20.0f32.to_bits(),
            recent_health: 20.0f32.to_bits(),
            stamina: 1.0f32.to_bits(),
            breath: 1.0f32.to_bits(),
            inventory: inventory_fingerprint(&Inventory::new()),
            ..UiKey::default()
        }
    }

    #[test]
    fn the_same_frame_twice_compares_equal() {
        // The whole mechanism: no change, no rebuild.
        assert!(game_key() == game_key());
    }

    #[test]
    fn a_hit_changes_the_key() {
        let hurt = UiKey {
            health: 14.0f32.to_bits(),
            ..game_key()
        };
        assert!(game_key() != hurt, "losing health was invisible to the key");
    }

    /// A look onto a stone and off it moves nothing else the key holds --
    /// no gauge, no breath, no pack -- so a line the key did not carry
    /// would come up on whatever frame something else happened to change,
    /// the throw gauge's old bug (`hud::LineGauge`).
    #[test]
    fn a_look_onto_a_thing_lying_and_off_it_changes_the_key_both_ways() {
        let looking = UiKey { pick_up_hint: Some(text_fingerprint("E — pick up")), ..game_key() };
        assert!(game_key() != looking, "the pick-up line coming up was invisible to the key");
        let rebound = UiKey { pick_up_hint: Some(text_fingerprint("G — pick up")), ..game_key() };
        assert!(looking != rebound, "a rebound pick-up key left the old key's name on the screen");
    }

    #[test]
    fn picking_something_up_changes_the_key() {
        let mut carrying = Inventory::new();
        carrying.add(primitive_shared::types::BLOCK_STONE, 3);
        let key = UiKey {
            inventory: inventory_fingerprint(&carrying),
            ..game_key()
        };
        assert!(game_key() != key, "a changed pack was invisible to the key");
    }

    #[test]
    fn a_bandage_going_on_changes_the_key() {
        // The figure in an open pack is drawn from the wounds and nothing
        // else; a key blind to them would leave an arm red on screen after
        // the bandage the player just watched go on.
        use primitive_shared::injury::{Injuries, Kind, Part};
        let mut cut = Injuries::default();
        cut.inflict(Part::LeftArm, Kind::Cut, 0.6);
        let mut dressed = cut;
        dressed
            .treat(Part::LeftArm, primitive_shared::types::BLOCK_BANDAGE)
            .expect("a cut takes a bandage");
        let key = |injuries: &Injuries| UiKey {
            wounds: wounds_fingerprint(injuries),
            ..game_key()
        };
        assert!(key(&cut) != key(&dressed), "a bandage going on was invisible to the key");
        assert!(key(&cut) != key(&Injuries::default()), "a cut was invisible to the key");
    }

    #[test]
    fn the_menu_path_and_the_game_path_never_collide() {
        // Leaving a world swaps which path builds the interface. The two
        // must not compare equal whatever their fields hold, or the
        // first menu frame would show the world's hotbar.
        let menu = UiKey::menu_only(0, 1.78);
        let mut game = game_key();
        game.menu = Some(0);
        assert!(menu != game);
    }
}

#[cfg(test)]
mod streaming_tests {
    use super::streaming_budget;

    #[test]
    fn a_slow_frame_gets_the_whole_configured_budget() {
        // At 60 Hz the configured 3 ms is under the 30% share, so
        // nothing is taken away: the cap is there for fast machines.
        assert_eq!(streaming_budget(3.0, 1.0 / 60.0, true), 3.0);
    }

    #[test]
    fn a_fast_frame_is_not_half_spent_on_terrain() {
        // 200 fps: a 5 ms frame must not hand 3 ms to streaming, or the
        // frame rate is decided by how much terrain happens to be
        // arriving.
        let budget = streaming_budget(3.0, 1.0 / 200.0, true);
        assert!((0.5..3.0).contains(&budget), "{budget}");
        assert!(budget <= 5.0 * 0.31, "{budget} ms is a third of a 5 ms frame");
    }

    #[test]
    fn streaming_never_stops_entirely() {
        // However fast the frames, some progress has to be made, or the
        // world never finishes arriving.
        assert!(streaming_budget(3.0, 1.0 / 2000.0, true) >= 0.5);
    }

    #[test]
    fn loading_a_world_uses_the_full_budget() {
        // Nothing to be smooth for yet, and the player is waiting.
        assert_eq!(streaming_budget(4.0, 1.0 / 300.0, false), 4.0);
    }
}

#[cfg(test)]
mod respawn_gate_tests {
    use super::respawn_gate;
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_STONE, CHUNK_VOLUME};

    fn world_around(centre: ChunkPos) -> ChunkManager {
        let mut chunks = ChunkManager::new(8);
        for dx in -1..=1 {
            for dz in -1..=1 {
                chunks.insert(Chunk {
                    pos: ChunkPos::new(centre.x + dx, centre.z + dz),
                    blocks: vec![BLOCK_STONE; CHUNK_VOLUME],
                });
            }
        }
        chunks
    }

    #[test]
    fn respawning_into_unloaded_ground_makes_the_player_wait_for_it() {
        // **The underground-respawn bug.** Dying far from the spawn
        // point sends you back to chunks that were evicted long ago, and
        // an unloaded chunk reads as air: the physics would run, gravity
        // would take a second or two to bury the player several blocks
        // into the terrain that had not arrived yet, and `escape_solids`
        // only lifts 1.2 of them back out.
        let mut ready = true;
        let chunks = world_around(ChunkPos::new(0, 0));
        // Spawn is a hundred chunks away, where nothing is loaded.
        respawn_gate(&chunks, 1600.0, 1600.0, &mut ready);
        assert!(!ready, "physics would have run over ground that is not there");
    }

    #[test]
    fn respawning_where_the_ground_already_is_does_not_stall_the_player() {
        // The other half: re-arming unconditionally would put a loading
        // screen in front of every death near home, and every anticheat
        // correction, for a world that is already under the player.
        let mut ready = false;
        let chunks = world_around(ChunkPos::new(0, 0));
        respawn_gate(&chunks, 8.0, 8.0, &mut ready);
        assert!(ready, "the ground is loaded and the player was made to wait");
    }

    #[test]
    fn a_hole_in_the_neighbourhood_still_counts_as_not_ready() {
        // The centre chunk alone is not enough -- one step sideways off
        // the spawn block is an unloaded chunk, and the same fall.
        let mut chunks = ChunkManager::new(8);
        chunks.insert(Chunk {
            pos: ChunkPos::new(0, 0),
            blocks: vec![BLOCK_STONE; CHUNK_VOLUME],
        });
        let mut ready = true;
        respawn_gate(&chunks, 8.0, 8.0, &mut ready);
        assert!(!ready);
    }
}

#[cfg(test)]
#[path = "lib_meshing_priority_tests.rs"]
mod meshing_priority_tests;

/// What the menus need in order to draw a frame.
///
/// `paused` decides the backdrop: with a world behind the screen the
/// wallpaper is both pointless and worse than what it would cover.
/// Whether a finger on the glass belongs to the world or to a screen.
///
/// **Written once because it is asked twice**, and the two askings are
/// a frame apart: the touch handler routes each event by it, and the
/// frame body uses it to know that the world's buttons are all up. Two
/// copies of this drifted is a thumb whose press is delivered to the
/// world and whose lift is delivered to a menu -- which is exactly the
/// bug that left a key held down for ever. See the call in the frame
/// body.
/// Where the player is and which way they face, as the map wants it: on
/// the ground, with the camera's yaw.
fn player_mark(position: Vec3, yaw: f32) -> ui::map_screen::PlayerMark {
    ui::map_screen::PlayerMark {
        x: position.x,
        z: position.z,
        yaw,
        // **Claimed here, judged by the journal.** Whether the player
        // actually knows where they are is a question about their marks,
        // which is the journal's to answer (`Journal::placed`); every
        // entry point on it puts this through that answer first. Handed
        // over as true so that a caller who does not go through the
        // journal -- there are none today -- gets the honest position
        // rather than a silent home point.
        known: true,
    }
}

#[allow(clippy::fn_params_excessive_bools)]
fn world_owns_the_glass(
    in_a_world: bool,
    paused: bool,
    inventory_open: bool,
    chest_open: bool,
    dead: bool,
    typing: bool,
) -> bool {
    in_a_world && !paused && !inventory_open && !chest_open && !dead && !typing
}

/// A different number every time the menu builds itself a world.
///
/// **The wall clock, and it is the right source here.** Nothing about
/// the backdrop has to be reproducible between launches -- it is
/// scenery -- and the client carries no random number generator worth
/// the dependency for one number a session. What it does have to be is
/// *different*: a menu that opens on the same beach every time is a
/// picture, and the whole argument for generating this rather than
/// drawing it is that it is a different place each time.
///
/// The nanoseconds rather than the seconds, because two launches a
/// second apart would otherwise start on neighbouring seeds -- and the
/// search mixes its seed hard enough that neighbouring is not similar,
/// but a clock that only moves once a second is a clock that hands the
/// same number to a game restarted quickly twice.
fn menu_scene_roll() -> u32 {
    // **`PRIMITIVE_MENU_ROLL=<n>` stands the menu on the same place every
    // launch**, for the rule CLAUDE.md states: a backdrop photographed
    // before a change and after it has to be the same backdrop, or the
    // pair says nothing -- and the roll is the whole of what picks it.
    if let Some(roll) = std::env::var("PRIMITIVE_MENU_ROLL").ok().and_then(|r| r.trim().parse().ok()) {
        return roll;
    }
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.subsec_nanos() ^ since.as_secs() as u32)
        .unwrap_or(0)
}

/// `scene` is which kind of place is standing behind this screen, if
/// one is. **The place and not merely a flag**, because the veil the
/// menu draws over it is sized to how bright that place measures, and a
/// cave and a sunset are not within an order of magnitude of each other
/// -- see `menu::veil_for`.
///
/// Passed in rather than derived from the settings, because the scene
/// is not up the instant the switch is: what the settings hold is a
/// *request*, and what is actually behind the menu is whatever the
/// background thread has built. It is also how the paused menu says
/// "nothing of mine is behind this" while the setting is still on.
fn menu_context<'a>(
    settings: &'a ClientSettings,
    worlds: &'a worlds::Worlds,
    graphics: &GraphicsState,
    scene: Option<menu_scene::Place>,
) -> menu::MenuContext<'a> {
    let background = match scene {
        Some(place) => menu::Backdrop::Scene(place),
        None => menu::Backdrop::Bare,
    };
    menu::MenuContext {
        version: VERSION,
        font: graphics.textures.font,
        settings,
        worlds,
        background,
        // What shape of screen this menu is being laid out on, and how
        // big the player asked for it. See `widgets::Layout`: the menu
        // is the one part of the interface that adapts rather than
        // being multiplied afterwards.
        layout: widgets::Layout::for_screen(graphics.aspect(), graphics.ui_scale()),
    }
}

/// Pushes settings that can change mid-session into the things that
/// hold a copy of them.
///
/// Called every time a setting is stepped, so the effect is visible
/// while the player is still looking at the row that caused it. That is
/// the whole reason these live in the game rather than in a file: a
/// field-of-view slider you have to restart to judge is a number, not a
/// setting.
///
/// Render distance applies at once too, under the cap the server named in
/// `Welcome`. In singleplayer that cap is the row's own ceiling
/// (`ClientSettings::singleplayer_server`), so the row is the whole answer;
/// this note used to say the distance waited for the next world, which was
/// true only because the local server had a smaller number of its own.
#[allow(clippy::too_many_arguments)]
fn apply_settings(
    settings: &ClientSettings,
    graphics: &mut GraphicsState,
    camera: &mut Camera,
    chunks: &mut ChunkManager,
    render_distance: &mut i32,
    server_cap: i32,
) {
    graphics.set_vsync(settings.vsync);
    graphics.set_anisotropy(settings.anisotropy);
    // Before the sky, which is sized as a fraction of the frame: this
    // one changes what the frame *is*, and applying it second would
    // build the sky target for the old size and then again for the new.
    graphics.set_resolution_scale(settings.resolution_scale);
    // After the resolution, because the two rows rebuild the same pair
    // of attachments -- the colour target and the depth buffer -- and
    // this is the one that also rebuilds every pipeline in the pass.
    // Whichever of the two the player actually stepped, the last
    // rebuild in the pass is the one that knows both numbers.
    graphics.set_msaa(settings.msaa);
    graphics.set_sky_scale(settings.sky_scale);
    graphics.set_ui_scale(settings.ui_scale);
    // Before the shadows: a step change rebuilds a shadow map that is
    // already on, and a map being switched on at the same moment is then
    // built once, for the new step, rather than twice.
    graphics.set_lighting(settings.lighting);
    // Beside the lighting row and before the shadows, for the same reason
    // the comment above gives: both rebuild the terrain pipelines, and two
    // changes applied in one pass should cost one rebuild rather than two.
    graphics.set_block_shade(settings.block_shade);
    graphics.set_heat_haze(engine::opt::heat_haze().map_or(settings.heat_haze, |strength| strength > 0.0));
    graphics.set_sun_effects(engine::opt::sun_effects(settings.sun_effects));
    graphics.set_ground_variation(settings.ground_variation);
    graphics.set_water_reflections(settings.water_reflections);
    graphics.set_shadow_resolution(settings.shadow_resolution);
    graphics.set_shadows(settings.shadows);
    graphics.set_shadow_distance(settings.shadow_distance);
    graphics.set_plant_shadows(settings.plant_shadows);
    // Last of the shadow rows and the cheapest of them: it is a number in a
    // uniform the next frame writes anyway, so it neither rebuilds a
    // pipeline nor forgets a cache and its order among these does not
    // matter. See `GraphicsState::set_fire_shadows`.
    graphics.set_fire_shadows(settings.fire_shadows);

    apply_view(settings, camera, chunks, render_distance, server_cap);
}

/// The half of `apply_settings` that is about the world rather than the
/// card: the field of view and how far the chunks are kept. Its own function
/// so a scenario, which has a world and no card, applies a changed setting
/// with the game's own statements (the developer console's `view`).
pub(crate) fn apply_view(
    settings: &ClientSettings,
    camera: &mut Camera,
    chunks: &mut ChunkManager,
    render_distance: &mut i32,
    server_cap: i32,
) {
    camera.fov_y_radians = settings.fov_degrees.to_radians();
    // Still capped by whatever the server said it would stream in
    // `Welcome`: asking for more than that gets the request ignored and
    // the client flagged, so the number the player sets is a request,
    // not a promise.
    *render_distance = settings.render_distance_chunks.min(server_cap.max(1));
    chunks.set_render_distance(*render_distance);
}

/// What a "retry" should retry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Attempt {
    None,
    Singleplayer(usize),
    Server(usize),
}

/// Starts a connection attempt on the tokio runtime and hands back a
/// channel for its result, and the interface's end of the lobby a server
/// may hold the player in with a window before the world.
///
/// It has to be off the main thread: the event loop must keep drawing
/// (and stay responsive) while a server that isn't there takes ten
/// seconds to time out -- and, now, while a login window waits for the
/// player to answer it.
///
/// What it sends is read out of the keyring here, on the main thread: the
/// server's password (unless one was just typed), and this name's device
/// key. **Neither leaves before the server's key has been checked** --
/// `network::connect` sends `Login` only after that -- so a server at this
/// address that is not the one remembered sees neither.
fn spawn_connect(
    runtime: &tokio::runtime::Runtime,
    address: String,
    username: String,
    keyring: &net::trust::Keyring,
    typed_password: Option<String>,
) -> (
    tokio::sync::oneshot::Receiver<Result<Session, ConnectFailure>>,
    network::LobbyUi,
) {
    let login = network::Login {
        username: username.clone(),
        server_password: typed_password.unwrap_or_else(|| keyring.password(&address)),
        device_key: keyring.device_key(&address, &username),
        // The Rust mods both ends must run; a server whose list differs
        // says which at the door (`DisconnectReason::Mods`).
        mods: rustmod::process_set().door(),
    };
    let trust = network::Trust::Remembered(keyring.known_key(&address));
    let (lobby, lobby_ui) = network::lobby();
    let (tx, rx) = tokio::sync::oneshot::channel();
    runtime.spawn(async move {
        let result = network::connect(&address, &login, trust, Some(lobby))
            .await
            .map(|connection| Session {
                connection,
                local_server: None,
            })
            .map_err(ConnectFailure::from);
        let _ = tx.send(result);
    });
    (rx, lobby_ui)
}

/// The port a world opened to the network listens on, when it is free: the
/// one a standalone server listens on, so a friend who has joined either
/// has typed it before.
const HOSTING_PORT: u16 = 7878;

/// **Where a friend on the same network finds this machine**, as they type
/// it: the address of the interface the machine would send to the wider
/// network from, and the port. Read by connecting a UDP socket to an address
/// reserved for documentation (192.0.2.1), which picks the route and sends
/// nothing; a machine with no route at all says its loopback, which is the
/// truth -- nobody else can reach it.
fn hosting_address(port: u16) -> String {
    let ip = std::net::UdpSocket::bind((std::net::Ipv4Addr::UNSPECIFIED, 0))
        .and_then(|socket| socket.connect(("192.0.2.1", 9)).map(|()| socket))
        .and_then(|socket| socket.local_addr())
        .map(|address| address.ip())
        .unwrap_or(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST));
    format!("{ip}:{port}")
}

/// Starts a singleplayer world: a local server, then a connection to it.
///
/// Both halves happen in one task so the client only ever sees a
/// finished session or an error. Splitting them would leave a state
/// where a server exists but nothing is connected to it, and every path
/// out of that state has to remember to shut it down.
///
/// If the connection fails the server is stopped here, rather than left
/// running with its port held for the rest of the process.
///
/// **Sealed like any other connection**, because singleplayer is the same
/// server and the same client and must not drift from multiplayer -- but
/// without the questions: the key is the one this process was just handed
/// by the server it started (`Trust::Exactly`), there is no password and
/// nothing to remember.
/// Starts a local world's server and joins it, on the runtime.
///
/// `after` is a world still being put away (`abandon_pending!`), and it is
/// finished before this one starts -- see `stopping` where it is declared.
fn spawn_singleplayer(
    runtime: &tokio::runtime::Runtime,
    settings: &ClientSettings,
    world: worlds::World,
    after: Option<tokio::task::JoinHandle<()>>,
) -> tokio::sync::oneshot::Receiver<Result<Session, ConnectFailure>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let server_settings = settings.singleplayer_server(&world);
    let commands = world.commands;
    let username = settings.username.clone();
    runtime.spawn(async move {
        if let Some(after) = after {
            let _ = after.await;
        }
        let result = async {
            // **The world's own switch decides whether its player is its
            // operator** (`World::commands`). Off, the server is what a
            // shared one is to a guest: the chat's operator commands are
            // refused, and so is the give page, which asks the same rule.
            // **The mods this process loaded at startup**, handed to the
            // world rather than loaded again by it: one library, both
            // halves, the same blocks numbered once (`rustmod`).
            let options = primitive_server::RunOptions {
                local_operator: commands,
                rust_mods: Some(rustmod::process_set()),
                ..primitive_server::RunOptions::embedded()
            };
            let server = primitive_server::start(server_settings, options)
            .await
            .map_err(|e| ConnectFailure::Said(format!("could not start the local world: {e}")))?;

            let address = server.address().to_string();
            let trust = network::Trust::Exactly(server.public_key());
            let login = network::Login { mods: rustmod::process_set().door(), ..network::Login::named(&username) };
            match network::connect(&address, &login, trust, None).await {
                Ok(connection) => Ok(Session {
                    connection,
                    local_server: Some(server),
                }),
                Err(e) => {
                    server.stop().await;
                    Err(ConnectFailure::Said(format!("the local world started but refused us: {e}")))
                }
            }
        }
        .await;
        let _ = tx.send(result);
    });
    rx
}

/// What a use-gesture claims, in the order the claims are honoured.
///
/// **Written out because the order is the whole of the design**, and it
/// used to live as three `filter`s reading down the frame loop where
/// nothing could check it. Every one of these is somebody's reasonable
/// expectation, and they collide:
///
/// * a **chest** takes the gesture first, whatever is in the hand. The
///   only way to open one otherwise would be to put down what you are
///   carrying, and it would land on the ground in front of the chest.
/// * a **hearth** takes it next, for the same reason, and with one
///   exception of its own: a hearth is a container, so a use opens it --
///   but *striking flint on it* is a gesture about the fire rather than
///   about what is inside, so holding the striker means lighting.
/// * a **carcass** takes it next, whatever is in the hand -- a knife,
///   an axe, or nothing. Which of those it was is the server's
///   decision (`animals::butcher`), and a bare hand is sent on purpose:
///   the server answers it with a hint, and a client that stayed silent
///   would leave the player clicking at a heap that ignores them. It
///   comes before food for the reason the chest does: a player at a
///   dead deer holding their lunch meant the deer.
/// * **apples on a tree** take it next, whatever is in the hand -- the
///   player asked for picking "через пкм … без ломания", and a player at
///   an apple tree holding bread or a stone meant the apples. Placing
///   against the tree is not lost: every leaf round the fruit is still a
///   face to build on.
/// * **food in hand** is eaten. This is the one that was missing, and
///   the player asked for it in as many words: "сделай возможность есть
///   взяв в руку, а не через HUD". It comes after the blocks on purpose
///   -- a player who walks to a chest holding dinner meant the chest.
/// * a **barrel** takes it for a jug in hand -- to pour or dip -- and for
///   an empty hand, to drink from; with anything else in hand it is a thing
///   to build against.
/// * a **jug in hand** opens, after every block above has had its say: a
///   jug at a river fills and at a barrel pours, which is what it was
///   carried there for. Setting one down moved to the modifier -- see
///   [`UseGesture::OpenVessel`].
/// * anything else **places**.
///
/// Eating costs the placement nothing: food is not a block, so
/// `try_place_block` already did nothing whatever with a loaf selected.
/// The gesture was simply idle in the hand that had food in it. Neither
/// does the carcass: a knife is not placeable, so before this branch a
/// right click on one with a knife in hand did nothing at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UseGesture {
    /// Open the container being looked at.
    Open,
    /// Open the anvil or the potter's wheel being looked at: the mini-game
    /// screens (`ui::station_screen`).
    ///
    /// **Before placement, on the chest's terms**, and the argument is the
    /// chest's: the only other way to work at an anvil would be to empty your
    /// hand first -- and at the anvil the thing you are holding is the hammer
    /// it wants. It is asked *after* the container, the hearth and the door,
    /// because none of those is a station and a block that is both does not
    /// exist.
    Station,
    /// Build, light, empty or ask after a fire in the ground: a pit kiln
    /// or a log pile, or pottery into an empty pit, or flint at the makings
    /// of a firepit. Everything it does is the server's to decide
    /// (`logic::pits`), so it is a `UseBlock` like the hearth's.
    Pit,
    /// Strike or feed the hearth being looked at.
    Hearth,
    /// Take a cut off the carcass being looked at.
    Butcher,
    /// Work what is aimed at with what is in the hand, where the world
    /// changes and nothing is put down: a knife scoring a standing trunk
    /// for resin, ash dug into a furrow, resin wadded onto a burnt-out
    /// standing torch or a torch lit at one that burns. See `tends`.
    Tend,
    /// Pick the apples off the leaves being looked at, leaving the leaves.
    Pick,
    /// Eat what is in the hand.
    Eat,
    /// Drink from the water being looked at, or fill the vessel in hand
    /// from it.
    Water,
    /// Lie down on the bed, or sit on the stool, being looked at.
    ///
    /// **This gesture did not exist, and so neither did sleep.** The server
    /// has answered a `UseBlock` on a bed or a stool since furniture was
    /// added, and the client never sent one: a right click on a bed with an
    /// empty hand fell through to placing nothing, and with a block in hand
    /// it built on the bed. Before placement for the reason a chest is --
    /// the only other way to use a bed would be to empty your hand first.
    Rest,
    /// Look inside the jug in the hand.
    ///
    /// **It takes the placement's gesture, and the placement moves to
    /// the modifier.** A jug was placeable before it could be opened, so
    /// a right click with one in hand used to set it down -- and "open it
    /// by right-clicking while holding it" is the request this answers.
    /// Opening is what a player does to a jug many times an hour and
    /// setting one on a shelf is what they do once, so the plain click
    /// went to the frequent thing and shift-right-click (or a held tap on
    /// glass) sets it down. The rejected split was by *aim* -- open when
    /// looking at the sky, set down when looking at a block -- which is a
    /// rule a player would only ever discover by accident.
    OpenVessel,
    /// Swing the door being looked at, open or shut, whatever is in the
    /// hand -- and on this screen at once, before the server has said so.
    /// See `door_swing`.
    Swing,
    /// Put what is in the hand into the world.
    Place,
}

/// Is a use-gesture that would otherwise place something a fire in the
/// ground instead?
///
/// Two cases, and both need more of the world than the aimed block:
///
/// * **Pottery at the floor of an empty pit** -- a raw pot is not
///   placeable, so without this the click did nothing at all. The same
///   question the server asks (`pit::takes_pottery_above`).
/// * **Flint at a cell with sticks or a log lying on it** -- flint *is*
///   placeable, so the plain click sets a nodule down, and it must go on
///   doing that at bare ground. Only where the makings of a firepit lie is
///   the strike a strike; the server says what is missing if not all of it
///   is there.
fn ground_fire_claim(
    chunks: &ChunkManager,
    entities: &crate::logic::entities::Entities,
    aimed: Option<((i32, i32, i32), BlockId)>,
    held: Option<BlockId>,
) -> bool {
    use primitive_shared::types::{block_kind, BLOCK_FLINT, BLOCK_STICK};
    let (Some((cell, _)), Some(held)) = (aimed, held) else {
        return false;
    };
    if primitive_shared::pit::is_raw_pottery(held) {
        return primitive_shared::pit::takes_pottery_above(|x, y, z| chunks.block_at(x, y, z), cell);
    }
    block_kind(held) == BLOCK_FLINT
        && entities.count_lying_in((cell.0, cell.1 + 1, cell.2), |block| {
            block_kind(block) == BLOCK_STICK || primitive_shared::pit::is_log(block)
        }) > 0
}

/// Is this a tree a blaze can be cut into (`types::BLOCK_BLAZE`)?
///
/// The server's own test (`cut_blaze`), and `tap_trunk`'s before it: a
/// trunk that is standing and still has its bark. Asked here only so a
/// gesture the server would ignore is not sent -- and so the modifier
/// falls through to the set-down everywhere else, which is what it means
/// with a knife anywhere but at a tree.
pub(crate) fn blazeable(block: BlockId) -> bool {
    use primitive_shared::types::{block_axis, block_kind, Axis, BLOCK_STRIPPED_LOG};
    primitive_shared::wildfire::fuel(block) == Some(primitive_shared::wildfire::Fuel::Log)
        && block_axis(block) == Axis::Y
        && block_kind(block) != BLOCK_STRIPPED_LOG
}

/// Is `held` at `block` one of the gestures that work a thing where it
/// stands (`UseGesture::Tend`)? The server's `use_block` decides what each
/// does and refuses what it will not; this has to agree with it only about
/// which clicks are not placements.
///
/// **Every one of them was a placement before**, or nothing: ash is a
/// coating a player can lay, so ash at a furrow would have been laid *on*
/// the furrow; a knife is not placeable, so a knife at a trunk did nothing
/// at all; and resin and a torch at a standing torch went nowhere.
fn tends(block: BlockId, held: BlockId) -> bool {
    use primitive_shared::types::{
        block_axis, block_kind, is_knife, Axis, BLOCK_ASH, BLOCK_RESIN, BLOCK_STANDING_TORCH_LIT,
        BLOCK_STRIPPED_LOG, BLOCK_TORCH,
    };
    use primitive_shared::wildfire::{dressed, fuel, is_standing_torch, Fuel};
    let standing_trunk =
        fuel(block) == Some(Fuel::Log) && block_axis(block) == Axis::Y && block_kind(block) != BLOCK_STRIPPED_LOG;
    // **Feed at a pot is tending it** (`garden::dose`): ash, a handful of
    // leaves, withered stalks. Asked first, because ash at a pot would
    // otherwise be ash laid on its side as a coating.
    if primitive_shared::garden::dose(held).is_some() && block_kind(block) == primitive_shared::types::BLOCK_PLANTER {
        return true;
    }
    // **A hoe at ground it tills, and a peg at timber it fastens**: the two
    // implements (`types::is_implement`), worked where they are aimed and
    // never set down. Neither was asked here, so a right click with either
    // fell through to a placement, which refuses an item -- and nothing went
    // to the server at all: the hoe turned no turf, in a game whose first
    // field starts with it, and the peg pegged no board. The server's half
    // (`use_block`, the hoe and the peg) was there the whole time; the
    // farming scenario (`scenario::farming_tests`) is what found the click
    // never reached it.
    if primitive_shared::types::is_hoe(held) {
        return primitive_shared::ground::tills(block);
    }
    if block_kind(held) == primitive_shared::types::BLOCK_PEG {
        return primitive_shared::types::pegged_form(block).is_some();
    }
    // **A jug of water over a bloodied butcher's table washes it** (the
    // server's `logic::butchery::wash_table`). Only a bloodied one: a jug at a
    // clean table is still the drink a full jug always is.
    if primitive_shared::butchery::is_table(block) {
        return primitive_shared::types::emptied_vessel(held).is_some() && primitive_shared::butchery::blood(block) > 0;
    }
    match block_kind(held) {
        _ if is_knife(held) => standing_trunk,
        BLOCK_ASH => dressed(block).is_some() || primitive_shared::wildfire::is_dressed(block),
        BLOCK_RESIN => is_standing_torch(block),
        BLOCK_TORCH => block_kind(block) == BLOCK_STANDING_TORCH_LIT,
        _ => false,
    }
}

/// The empty cell a thing would be set down in, from where the camera looks:
/// the one over the top of the block the placement ray stops at, if that
/// cell is air and the block has a flat top of any height
/// (`types::set_down_drop`: a lip, a slab, a step's tread). `None` for a
/// side or an underside, for water, and for a riser, a lattice or a post.
///
/// The server asks the same of its own world (`set_down_item`); this is only
/// so a gesture it would refuse is said in words instead of sent.
fn set_down_cell(chunks: &ChunkManager, camera: &Camera) -> Option<(i32, i32, i32)> {
    use primitive_shared::types::{is_air, set_down_drop};
    let (hit, before) = physics::raycast_block(chunks, camera.position, camera.forward(), INTERACT_RANGE)?;
    let over_the_top = before == (hit.0, hit.1 + 1, hit.2);
    let empty = chunks.block_at(before.0, before.1, before.2).is_some_and(is_air);
    let floor = chunks.block_at(hit.0, hit.1, hit.2).and_then(set_down_drop).is_some();
    (over_the_top && empty && floor).then_some(before)
}

/// Which of the five a use-gesture is, given what is aimed at and what
/// is held. See [`UseGesture`] for why the order is what it is.
fn use_gesture(aimed: Option<BlockId>, held: Option<BlockId>) -> UseGesture {
    use primitive_shared::types::{block_kind, is_carcass, is_container, is_hearth, BLOCK_FLINT};
    let striking = held.is_some_and(|held| block_kind(held) == BLOCK_FLINT);
    if let Some(block) = aimed {
        // **An unlit torch at any fire is lit from it**, before the pit kiln
        // takes it as fuel and the burning wall is built against: the
        // server's first gesture (`types::lights_a_torch`). A `UseBlock`,
        // the hearth's message, whatever the fire is.
        if held.is_some_and(|held| block_kind(held) == primitive_shared::types::BLOCK_TORCH)
            && primitive_shared::types::lights_a_torch(block)
        {
            return UseGesture::Hearth;
        }
        // A pit kiln or a log pile, with anything or nothing in hand:
        // pottery, fibre and logs go in, flint lights it, an empty hand takes
        // a pot back or asks how long is left. Before placement for the
        // chest's reason -- a log in hand at a kiln is a log for the kiln.
        if primitive_shared::pit::is_pit_kiln(block) || primitive_shared::pit::is_log_pile(block) {
            return UseGesture::Pit;
        }
        // **A thing set down is taken back, whatever is in the hand**, before
        // its store makes it a chest to open (`is_container`). The server's
        // `pick_up_set_down`.
        if primitive_shared::types::is_set_down(block) {
            return UseGesture::Pick;
        }
        // **A fish trap with fish in it is emptied, whatever is in the
        // hand** -- the server's `empty_trap`, and its argument: a player
        // back at the river is carrying the day. An empty one falls through
        // and is built against like any block, because the empty-handed
        // "nothing in it yet" is said before this is asked
        // (`fishing::trap_notice`).
        if block_kind(block) == primitive_shared::types::BLOCK_FISH_TRAP
            && primitive_shared::types::trap_catch(block) > 0
        {
            return UseGesture::Pick;
        }
        // **A snare or a salt pan with something for the hand**, whatever is
        // in it, on the trap's argument: a hare to take, a robbed snare to
        // set, salt to scrape, the sea to pour in. The rest -- a set snare,
        // a pan still drying -- is said before this is asked
        // (`fishing::set_notice`), and falls through here to be built
        // against like any block.
        if (primitive_shared::snare::is_snare(block) || primitive_shared::saltpan::is_pan(block))
            && logic::fishing::set_notice(block, held).is_none()
        {
            return UseGesture::Pick;
        }
        // **A torch held to a burning fire is about the fire, as flint
        // is.** The report: "the torch is impossible to light, e.g. from a
        // campfire". The server has lit a torch at a burning hearth since
        // torches existed (`use_block`), and it never heard the gesture: a
        // hearth is a container, so the click opened its fuel screen and
        // the only exception here was the striker. The rejected fix was to
        // let the fuel screen light what is dragged over it, which would
        // make lighting a torch a drag instead of the reach of the arm it
        // is.
        let lighting_a_torch = held.is_some_and(|held| block_kind(held) == primitive_shared::types::BLOCK_TORCH)
            && primitive_shared::types::is_burning(block);
        // **A knife at a dead player's body cuts it**, and anything else opens
        // it to take their things: the body is a container first, and a
        // knife is the one thing in the hand that says otherwise. See
        // `animals::cut_body`.
        if block_kind(block) == primitive_shared::types::BLOCK_CORPSE
            && held.is_some_and(primitive_shared::types::is_knife)
        {
            return UseGesture::Butcher;
        }
        // **A door swings, whatever is in the hand**, before placement for
        // the chest's reason: a player carrying boards home would otherwise
        // board their own door up.
        if primitive_shared::types::is_door(block) {
            return UseGesture::Swing;
        }
        if is_container(block)
            && !((striking || lighting_a_torch) && primitive_shared::hearth::Kind::of(block).is_some())
        {
            return UseGesture::Open;
        }
        // ...and the two stations with a screen behind them. A wheel is also a
        // workshop the crafting menu asks about by *proximity*, and that is
        // untouched: the menu row is still there, and this is the other way to
        // the same pots (see `minigame`).
        if matches!(
            block_kind(block),
            primitive_shared::types::BLOCK_ANVIL
                | primitive_shared::types::BLOCK_POTTERS_WHEEL
                | primitive_shared::types::BLOCK_SAWHORSE
                | primitive_shared::types::BLOCK_HONING_STONE
        ) {
            return UseGesture::Station;
        }
        if is_hearth(block) {
            return UseGesture::Hearth;
        }
        if is_carcass(block) {
            return UseGesture::Butcher;
        }
        if held.is_some_and(|held| tends(block, held)) {
            return UseGesture::Tend;
        }
        if primitive_shared::types::picks_by_hand(block) {
            return UseGesture::Pick;
        }
        // ...and moss on a stone or a trunk, with an empty hand: see the
        // server's `pick_by_hand`.
        if held.is_none() && primitive_shared::ground::is_mossy(block) {
            return UseGesture::Pick;
        }
        // ...and a palm's trunk with an empty hand, which is shaken for its
        // coconuts: the same reach into a tree, a trunk's height lower. The
        // server decides what comes down (`shake_palm`).
        if held.is_none() && block_kind(block) == primitive_shared::types::BLOCK_PALM_TRUNK {
            return UseGesture::Pick;
        }
        if primitive_shared::body::Rest::of(block).is_some() || primitive_shared::types::is_seat(block) {
            return UseGesture::Rest;
        }
        // **Water, and only for an empty hand or an empty vessel.**
        //
        // The ray has seen lakes since the drinking fix (`aimed_block`),
        // and nothing read the answer: every rule about drinking and
        // filling lived on the server behind a message the client never
        // sent, so a thirsty player clicking at a river still got
        // silence. This is the half that was missing.
        //
        // Narrow on purpose. A player holding stone at the edge of a
        // lake is building, not drinking -- the placement ray goes
        // through water to the bed under it and always did -- and a
        // player holding bread is eating. What is left is the two cases
        // where the water *is* the target: nothing in the hand, or a
        // vessel with room in it.
        // **A barrel, with a jug in hand**, full to pour or empty to dip --
        // **or with nothing in hand, to drink from.** The server decides
        // which (`use_barrel`) from what it believes is held; all this has
        // to know is that a jug at a barrel is not a jug being set down on
        // top of one, and that an empty hand at a barrel is the same
        // thirsty player it is at a pond. With anything else in hand the
        // barrel is a thing to build against, like a table.
        if primitive_shared::types::is_barrel(block)
            && held.is_none_or(primitive_shared::types::is_vessel)
        {
            return UseGesture::Water;
        }
        if primitive_shared::types::is_liquid(block)
            && held.is_none_or(|held| {
                primitive_shared::types::filled_vessel(held).is_some()
                    // ...or a raft, which a lake is where it is carried to.
                    // The server launches it (`rafts::launch`).
                    || block_kind(held) == primitive_shared::types::BLOCK_RAFT
                    // ...or a rod, which is cast (`fishing`).
                    || block_kind(held) == primitive_shared::types::BLOCK_FISHING_ROD
            })
        {
            return UseGesture::Water;
        }
    }
    // **A full jug is drunk from, and this is the gesture a player
    // reaches for**: "не получается пить из сосуда с водой". Nothing here
    // refused them -- the eat key was deaf to a jug (see
    // `goes_in_the_mouth`) and the right hand opened the vessel screen
    // instead, which for a jug of water lists what may be poured *in* and
    // is therefore the one screen with nothing in it to do.
    //
    // After every block has had its say, so the jug carried to a river is
    // still filled and the jug carried to a barrel is still poured: those
    // are what it was carried there for, and a drink is what is left when
    // the hand is pointed at nothing in particular.
    if held.is_some_and(goes_in_the_mouth) {
        return UseGesture::Eat;
    }
    // An empty jug in the hand opens. See `UseGesture::OpenVessel` for
    // where setting one down went.
    if held.is_some_and(primitive_shared::types::opens_as_vessel) {
        return UseGesture::OpenVessel;
    }
    UseGesture::Place
}

/// Whether a use-gesture at `aimed` with `held` in hand is about to be a
/// swallow the player should hear.
///
/// **A guess, made where the hand moves, and on purpose.** Whether a drink
/// happened is the server's answer, and it has no message that says so:
/// the pack or the body changes and nothing else does. Waiting for the
/// thirst bar to rise would put the sound a round trip behind the click,
/// and would miss the sea entirely, which takes water rather than giving
/// it. So the client asks the two things it does know -- is there water
/// in front of the hand, and is this body thirsty enough to take it (the
/// server's own sip of room at the top, `Vitals::drink`) -- and a wrong
/// guess costs one swallow with no drink, once, at the edge of full.
///
/// Only the bare hand: a jug at a river is filled and a jug at a barrel is
/// poured or dipped, and neither is a mouthful.
fn swallow_expected(aimed: Option<BlockId>, held: Option<BlockId>, hydration: f32) -> bool {
    if held.is_some() {
        return false;
    }
    let Some(block) = aimed else {
        return false;
    };
    let water = match primitive_shared::types::barrel_contents(block) {
        Some((kind, _)) => {
            if primitive_shared::types::barrel_after_drinking(block).is_none() {
                return false; // an empty barrel is a hand on dry staves
            }
            kind
        }
        None if primitive_shared::types::is_liquid(block) => {
            // Which water the client cannot tell -- the biome and the flow
            // are the server's to read -- so a pond counts as drinkable,
            // which it is.
            primitive_shared::body::Water::Fresh
        }
        None => return false,
    };
    // The sea is swallowed at any fullness; everything else needs room.
    water == primitive_shared::body::Water::Salt
        || hydration < 1.0 - 1.0 / primitive_shared::body::MAX_HYDRATION
}

/// Eats what is in a slot, if it is food.
///
/// **One copy, because there are two ways to ask now.** The key does it
/// and so does a finger resting on the hotbar (see
/// `hotbar::Touched::Eat`), and the rule about *which* slot and whether
/// it is edible is the kind of thing that goes quietly out of step when
/// it is written twice.
///
/// Sent only if it really is food, so asking on a stack of stone is
/// silence rather than a refusal a round trip later. The server checks
/// it again -- and checks that eating it would do anything at all,
/// which the client cannot, because how full the player is belongs to
/// the server.
/// Whether a bound key still does its job while the death screen is up.
///
/// **Three did not stop, and one of them locked the screen.** The keys
/// were matched with no thought for the death screen, so on it `I` opened
/// the pack behind the wash -- and the `I` or Escape that shut it again
/// grabbed the cursor, on the one screen whose only controls are buttons.
/// The player was left turning a dead man's head with no pointer to press
/// RESPAWN with, until they found that R still worked. Eating and throwing
/// went to the server from a body that was not there, and a throw played
/// the drop sound for something that never left the pack.
///
/// Everything else keeps working: Respawn is the point of the screen, and
/// the fog, the stats panel and fullscreen are about the window rather
/// than the body. Movement keys reach nothing -- the body is frozen -- but
/// they still have to be *tracked*, or a key held across the respawn
/// arrives as a release with no press.
/// Puts the give menu's command on the wire, if it has written one.
///
/// **The one place the menu reaches a server, and it is here rather than
/// in the menu.** `ui::give_screen` decides what to ask for and writes
/// down the line an operator would have typed; this sends it, through
/// exactly the door the chat box uses (`ClientMessage::Chat`). So the
/// interface still decides nothing about the world -- see the note at the
/// top of `ui/mod.rs` -- and the server cannot tell a tap in the menu from
/// a command someone typed, which is why no rule had to learn about this
/// screen at all.
/// Ask the server whether this player is an operator.
///
/// **Every time the journal opens, rather than once at the handshake.**
/// `/op` takes effect on the caller's next command and not on their next
/// login (see the server's `permission_of`), so a right settled at the
/// door would be wrong for the rest of the session -- a player given
/// operator by a friend would go on being told there is no such page.
/// One message of two bytes against a screen a player opens by hand is
/// not worth caching.
fn ask_if_operator(net: Option<&network::NetworkHandle>) {
    if let Some(net) = net {
        net.send(ClientMessage::AmIAnOperator);
    }
}

fn send_journal_command(
    journal: &mut ui::journal::Journal,
    net: Option<&network::NetworkHandle>,
    debug_stats: &mut DebugStats,
) {
    // The socket first: taking the line and then finding nowhere to send
    // it would leave the menu saying "asking the server" about a command
    // that never left. Unreachable while the journal only takes input
    // with a session open, which is the sort of thing that stops being
    // true quietly.
    let (Some(net), Some(line)) = (net, journal.take_command()) else {
        return;
    };
    println!("[give] {line}");
    net.send(ClientMessage::Chat(line));
    debug_stats.network_messages_out_this_second += 1;
}

fn works_while_dead(action: keybinds::Action) -> bool {
    !matches!(
        action,
        keybinds::Action::Inventory | keybinds::Action::Eat | keybinds::Action::Drop
    )
}

/// The pack square a throw would come out of, if there is anything in it.
///
/// **Nothing in the hand is nothing to throw.** Q on an empty square used
/// to send `DropSlot` anyway and play the drop sound -- the throw a player
/// hears and cannot see, which reads as the pack losing something. The
/// server refused it quietly, so the only thing that happened was the lie.
/// The same shape as [`eat_from`], which has always asked first.
fn something_to_throw(slot: Option<usize>, inventory: &Inventory) -> Option<usize> {
    slot.filter(|slot| inventory.block_in(*slot).is_some())
}

/// Whether the eat key has anything to do with this, in hand.
///
/// **"Не получается пить из сосуда с водой".** Food and a full jug both
/// go in the mouth by the same key, and the server has always known it:
/// `eat_from_slot` hands a filled vessel straight to `drink_from_slot`,
/// for the reason written there -- from the player's side it is one
/// gesture. The client asked a narrower question, `food::is_food`, which
/// is nutrition or harm; water is neither, so the key did nothing at all
/// with a jug of water in hand and the server never heard about it.
///
/// The two halves of the rule are named from the same two functions the
/// server uses, so they cannot drift apart again: a new drinkable vessel
/// is drinkable here the day it is added there.
fn goes_in_the_mouth(held: BlockId) -> bool {
    primitive_shared::food::is_food(held) || primitive_shared::types::emptied_vessel(held).is_some()
}

fn eat_from(slot: Option<usize>, inventory: &Inventory, meal: &mut Option<Meal>, hand: &mut hand::Hand) {
    if meal.is_some() {
        return;
    }
    let Some((slot, block)) = slot.and_then(|slot| Some((slot, inventory.block_in(slot)?))) else {
        return;
    };
    if !goes_in_the_mouth(block) {
        return;
    }
    let drinking = primitive_shared::types::emptied_vessel(block).is_some();
    hand.gesture(if drinking { protocol_action::Drink } else { protocol_action::Eat });
    *meal = Some(Meal { slot, block, started: Instant::now(), drinking });
}

use primitive_shared::protocol::Action as protocol_action;

/// The message a number key sends while the pointer is over a slot of an
/// open screen: that slot swapped with the matching square of the bar.
/// `None` when no screen is open, nothing is under the pointer, the key is
/// not a number, or the slot already is that square.
fn hover_swap(
    code: KeyCode,
    pack_screen: &inventory_screen::InventoryScreen,
    chest: &chest_screen::ChestScreen,
) -> Option<ClientMessage> {
    use primitive_shared::protocol::Side;
    let square = ui::input::hotbar_slot_for(code).filter(|square| *square < ui::hotbar::MAX_SLOTS)?;
    if chest.is_open() {
        // A jug held open is not a container the server has; its moves
        // are the jug's own messages, and a number key is not one of them.
        if chest.held_vessel().is_some() {
            return None;
        }
        let (side, slot) = chest.hovered()?;
        if (side, slot) == (Side::Pack, square) {
            return None;
        }
        return Some(ClientMessage::ChestMove { from: (side, slot as u8), to: (Side::Pack, square as u8), half: false });
    }
    if pack_screen.open {
        let slot = pack_screen.hovered_slot()?;
        return (slot != square).then_some(ClientMessage::MoveSlots { from: slot as u8, to: square as u8 });
    }
    None
}

/// A mouthful being taken: the hand is at the mouth, and the food goes to the
/// server when the gesture is done.
///
/// **"Сделай задержку при поедании чтобы это не было мгновенно."** Eating
/// was the key going down and the bar filling on the same frame, so a stack
/// of berries was emptied into a player mid-fight at the speed of a key
/// repeat. Now a mouthful takes what the hand's lift takes
/// (`player_model::EAT_SECONDS`, a drink `DRINK_SECONDS`) -- the same seconds
/// everybody watching sees -- and a second press while chewing does nothing.
///
/// **Held on the client, not refused by the server.** A server-side rate
/// limit was the other choice; what a modified client buys by skipping the
/// wait is a second or two, never food it did not have, and a limit would
/// have turned a laggy honest client's mouthful into a refusal.
#[derive(Debug, Clone, Copy)]
struct Meal {
    slot: usize,
    block: BlockId,
    started: Instant,
    drinking: bool,
}

impl Meal {
    fn seconds(&self) -> f32 {
        if self.drinking {
            logic::player_model::DRINK_SECONDS
        } else {
            logic::player_model::EAT_SECONDS
        }
    }

    /// What to do with it now: nothing yet, send it, or drop it because the
    /// thing in that slot is no longer the thing being eaten.
    fn due(&self, inventory: &Inventory, now: Instant) -> MealStep {
        if inventory.block_in(self.slot) != Some(self.block) {
            return MealStep::Abandoned;
        }
        if now.saturating_duration_since(self.started).as_secs_f32() >= self.seconds() {
            MealStep::Swallow
        } else {
            MealStep::Chewing
        }
    }
}

/// A cut into a carcass or a body being made: the knife works for
/// [`CUT_SECONDS`], and the cut goes to the server when it is through.
///
/// **"Добавь задержку при разделывании."** A cut was the click and the meat
/// on the ground in the same frame, so a deer came apart as fast as a mouse
/// button repeats -- five clicks, a carcass gone, which is a chore with no
/// time in it rather than the exposed minute at a kill it should be, with the
/// wolves that come to carrion (`Animals`) still out there.
///
/// On the client, like the meal and for the meal's reason (`Meal`): what a
/// modified client buys by skipping the wait is a second a cut, never meat
/// the carcass did not have. Looking away, changing what is in the hand, or
/// the carcass changing under the knife -- another butcher's cut landing --
/// drops the cut rather than sending it at whatever is aimed at now.
#[derive(Debug, Clone, Copy)]
struct Cut {
    cell: (i32, i32, i32),
    block: BlockId,
    slot: usize,
    started: Instant,
}

/// How long one cut takes. Longer than a mouthful and a good deal longer than
/// a blow: a haunch is jointed, not struck off, and a deer of five cuts is
/// most of ten seconds at the body.
const CUT_SECONDS: f32 = 1.8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CutStep {
    Cutting,
    Through,
    Abandoned,
}

impl Cut {
    fn due(&self, aimed: Option<((i32, i32, i32), BlockId)>, slot: usize, now: Instant) -> CutStep {
        if aimed != Some((self.cell, self.block)) || slot != self.slot {
            return CutStep::Abandoned;
        }
        if now.saturating_duration_since(self.started).as_secs_f32() >= CUT_SECONDS {
            CutStep::Through
        } else {
            CutStep::Cutting
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MealStep {
    Chewing,
    Swallow,
    Abandoned,
}

/// Turns a gesture on the hotbar into the thing a keyboard would have
/// sent.
///
/// **Choosing a slot is done here and the rest is sent as a key.** The
/// difference is which of them the game already has a path for: the
/// selected slot is a number the client owns outright, while eating and
/// throwing are actions with bindings, a server message and a set of
/// rules about when they are allowed -- all of which exist and none of
/// which should be written a second time for a phone. So the gesture
/// becomes the *key the player has bound*, and everything downstream
/// cannot tell a thumb from a keyboard. Rebinding `E` moves the hold
/// gesture with it, for free.
///
/// The wheel is a wheel for the same reason: `Event::MouseWheel` is
/// already how the bar is stepped, with the wrapping and the clamping
/// written once.
fn hotbar_gesture_event(
    touched: ui::hotbar::Touched,
    input: &mut input::InputState,
    keybinds: &keybinds::Keybinds,
) -> Option<platform::Event> {
    use ui::hotbar::Touched;
    // A key the player has unbound sends nothing, which is what being
    // unbound means. The gesture is still spent -- it did what the
    // binding said, and the binding said nothing.
    let as_key = |action| {
        keybinds.key(action).map(|key| platform::Event::Keyboard {
            key: Some(key),
            // No text: this is a key going down, not a character being
            // typed. See the same note beside the thumb buttons.
            text: platform::Text::default(),
            pressed: true,
            repeat: false,
        })
    };
    match touched {
        Touched::Nothing => None,
        Touched::Pick(slot) => {
            input.hotbar_slot = slot;
            None
        }
        Touched::Step(by) => Some(platform::Event::MouseWheel { lines: by as f32 }),
        // **Never arrives here, and must not become a key if it ever
        // does.** Eating is the one thing the bar reports from
        // `resting` rather than from `handle`, and the frame loop takes
        // it there, where the slot survives into `eat_from`. Turned
        // into a key it would lose the slot and eat from whatever is
        // *selected* instead of from the square under the finger --
        // silently, and only on a phone. The `Throw` arm below has to
        // select the slot first for exactly this reason; the difference
        // is that eating deliberately does not change the selection.
        Touched::Eat(_) => None,
        Touched::Throw(slot) => {
            // The slot thrown from is the slot chosen: `Q` throws from
            // whatever is held, so a flick off a square the player was
            // not holding has to select it first or it would throw the
            // wrong thing. The selection is theirs afterwards, which is
            // also what a keyboard player gets.
            input.hotbar_slot = slot;
            // ...and the key let up again at the frame's end: the drop key
            // held is a throw being charged (`logic::arms`), and a flick is
            // a tap -- the drop, never a throw.
            input.let_up = keybinds.key(keybinds::Action::Drop);
            as_key(keybinds::Action::Drop)
        }
    }
}

/// Translates a physical key into the menu's own key vocabulary.
///
/// Letter shortcuts come from `text` rather than the key code, so they
/// follow the player's keyboard layout: `KeyCode::KeyA` is the physical
/// key marked A on QWERTY and the one marked Q on AZERTY.
///
/// ## Why the input method can veto the character
///
/// Because `menu::Key::Char` is not a shortcut once a form is open --
/// `Menu::key` types it into the focused field -- and while an Android
/// input method owns that field the character has already been put
/// there through the mirror. Letting it through here writes it twice.
///
/// **This is the bug that showed up as digits duplicating and nothing
/// else duplicating**, which is what made it look like a numeric field
/// problem. It is not: it is about which characters arrive as *keys*.
/// A soft keyboard commits its letters as text and sends no key code
/// for them -- there is no key code for `щ`, which is the whole reason
/// this game runs on GameActivity -- so a letter never reached this
/// function at all. Digits have key codes. So winit reported
/// `Character("5")` beside the commit, `typed_text`'s Android fallback
/// turned it into text, and the digit went into the field once through
/// the input method and once more through here. `5` came out `55` and
/// `q` came out `q`.
///
/// The caller already withholds the *text* loop and the deletions for
/// the same reason; this is the third door into the same field and the
/// one that was left open. Navigation is unaffected: Escape, Enter,
/// Tab and the arrows are matched above and never consult `text`.
/// Whether the game may put a keystroke's *characters* into the field
/// itself.
///
/// **The condition this replaces was a double negative, and this bug
/// has been chased three times.** It read
/// `accepts_text && !(accepts_text && ime_owns_text)`, spread over two
/// statements twenty lines apart, and what it actually says is the line
/// below. Written out, the phone case is obvious: while an input method
/// owns the field, `ime_owns_text` is true, so this is false, so the
/// game never types anything itself -- every character arrives through
/// the mirror in `AboutToWait` instead.
///
/// Named and tested rather than left inline because the two doors into
/// a field have to agree, and the other one ([`menu_key`]) is right
/// here with its own tests. A guard nobody can point at is a guard the
/// next edit removes by accident.
fn keys_may_type_into_the_field(accepts_text: bool, ime_owns_text: bool) -> bool {
    accepts_text && !ime_owns_text
}

fn menu_key(
    code: KeyCode,
    text: Option<char>,
    ime_owns_the_field: bool,
    shift: bool,
    ctrl: bool,
) -> Option<menu::Key> {
    match code {
        KeyCode::ArrowUp => Some(menu::Key::Up),
        KeyCode::ArrowDown => Some(menu::Key::Down),
        KeyCode::Enter | KeyCode::NumpadEnter => Some(menu::Key::Enter),
        KeyCode::Escape => Some(menu::Key::Escape),
        KeyCode::Tab => Some(menu::Key::Tab),
        KeyCode::Backspace => Some(menu::Key::Backspace { word: ctrl }),
        KeyCode::Delete => Some(menu::Key::Delete { word: ctrl }),
        KeyCode::ArrowLeft => Some(menu::Key::Left { word: ctrl, extend: shift }),
        KeyCode::ArrowRight => Some(menu::Key::Right { word: ctrl, extend: shift }),
        KeyCode::Home => Some(menu::Key::Home { extend: shift }),
        KeyCode::End => Some(menu::Key::End { extend: shift }),
        // Control-A, and only with control: a bare `a` is a letter, and
        // on the server list it is also the shortcut for ADD.
        KeyCode::KeyA if ctrl => Some(menu::Key::SelectAll),
        _ if ime_owns_the_field => None,
        _ => text.filter(|c| c.is_ascii_graphic()).map(menu::Key::Char),
    }
}


#[cfg(test)]
mod aiming_tests {
    use super::{aimed_block, aimed_block_to_mine, use_gesture, UseGesture};
    use crate::engine::camera::Camera;
    use crate::logic::physics::tests::lake_world;
    use glam::Vec3;
    use primitive_shared::types::{is_liquid, BLOCK_STONE};

    /// A camera in the middle of the test lake -- stone to y = 10, water to
    /// y = 20 -- looking `dir`.
    fn looking(at: Vec3, dir: Vec3) -> Camera {
        let mut camera = Camera::new(at.as_dvec3(), 1.0);
        // The look is built from the angles, so the angles are what has to be
        // set: a forward vector written into the camera would be worked out
        // again from yaw and pitch on the next call and thrown away.
        let dir = dir.normalize();
        camera.yaw = dir.z.atan2(dir.x);
        camera.pitch = dir.y.clamp(-1.0, 1.0).asin();
        assert!((camera.forward() - dir).length() < 1e-4, "the test camera is not looking where it was pointed");
        camera
    }

    #[test]
    fn a_diver_swinging_at_the_lake_bed_is_aiming_at_the_bed_and_not_at_the_water() {
        // **"Под водой нельзя ломать".** The pick and the right click were
        // casting one ray with water switched on, so under water the swing's
        // target was always the first cell of water in front of the player,
        // which `is_breakable_with` then threw away -- no target, no cracks,
        // nothing sent, and no way to tell that from a broken game.
        let chunks = lake_world();
        let down = looking(Vec3::new(8.0, 12.5, 8.0), Vec3::NEG_Y);
        let (cell, block) = aimed_block_to_mine(&chunks, &down).expect("a diver aimed at nothing at all");
        assert_eq!(block, BLOCK_STONE, "the swing found {block} at {cell:?} instead of the bed");
        assert_eq!(cell.1, 9, "the swing found the bed at {cell:?}");

        // ...and at a slant, which is every swing that is not straight down:
        // the ray crosses several cells of water on its way to the bed.
        let slanted = looking(Vec3::new(8.0, 12.5, 8.0), Vec3::new(0.4, -0.9, 0.2));
        let (_, block) = aimed_block_to_mine(&chunks, &slanted).expect("nothing was aimed at through the water");
        assert_eq!(block, BLOCK_STONE, "a slanted swing under water found {block}");
    }

    #[test]
    fn the_right_click_still_sees_the_river_it_was_taught_to_drink_from() {
        // The other side of the same flag, and the reason it cannot simply
        // be turned off: a thirsty player clicking at water has to find
        // water, or every rule the server has about mouthfuls is unreachable
        // again (`aimed_block`).
        let chunks = lake_world();
        let down = looking(Vec3::new(8.0, 22.0, 8.0), Vec3::NEG_Y);
        let (_, block) = aimed_block(&chunks, &down).expect("a right click at a lake met nothing");
        assert!(is_liquid(block), "the right click looked straight through the lake at {block}");
        assert_eq!(use_gesture(Some(block), None), UseGesture::Water, "the lake stopped being a drink");
    }
}

#[cfg(test)]
mod drinking_tests {
    use super::goes_in_the_mouth;

    #[test]
    fn a_cut_takes_the_knifes_time_and_looking_away_drops_it() {
        use super::{Cut, CutStep};
        use primitive_shared::types::BLOCK_CARCASS_DEER;
        use std::time::{Duration, Instant};
        let start = Instant::now();
        let at = ((4, 10, 4), BLOCK_CARCASS_DEER);
        let cut = Cut { cell: at.0, block: at.1, slot: 2, started: start };
        assert_eq!(cut.due(Some(at), 2, start), CutStep::Cutting, "a cut was instant");
        assert_eq!(cut.due(Some(at), 2, start + Duration::from_millis(900)), CutStep::Cutting);
        assert_eq!(cut.due(Some(at), 2, start + Duration::from_secs(2)), CutStep::Through, "the knife never got through");
        assert_eq!(cut.due(None, 2, start + Duration::from_secs(2)), CutStep::Abandoned, "a cut sent at nothing");
        assert_eq!(cut.due(Some(at), 3, start + Duration::from_secs(2)), CutStep::Abandoned, "a cut made with a different hand");
        let cut_by_someone_else = ((4, 10, 4), BLOCK_CARCASS_DEER | (1 << primitive_shared::types::VARIANT_SHIFT));
        assert_eq!(cut.due(Some(cut_by_someone_else), 2, start + Duration::from_secs(2)), CutStep::Abandoned);
    }

    #[test]
    fn a_mouthful_waits_for_the_hand_and_is_dropped_if_the_food_leaves_the_slot() {
        use super::{Meal, MealStep};
        use primitive_shared::types::BLOCK_BERRIES;
        use std::time::{Duration, Instant};
        let mut pack = primitive_shared::inventory::Inventory::new();
        pack.add(BLOCK_BERRIES, 3);
        let slot = (0..40).find(|&s| pack.block_in(s) == Some(BLOCK_BERRIES)).expect("berries in the pack");
        let start = Instant::now();
        let meal = Meal { slot, block: BLOCK_BERRIES, started: start, drinking: false };
        assert_eq!(meal.due(&pack, start), MealStep::Chewing, "eating was instant");
        assert_eq!(meal.due(&pack, start + Duration::from_millis(300)), MealStep::Chewing);
        assert_eq!(meal.due(&pack, start + Duration::from_secs(3)), MealStep::Swallow, "the mouthful never went down");
        pack.take_from(slot, 3);
        assert_eq!(meal.due(&pack, start + Duration::from_secs(3)), MealStep::Abandoned, "food eaten out of an empty slot");
    }
    use primitive_shared::types::{BLOCK_BERRIES, BLOCK_JUG, BLOCK_JUG_WATER, BLOCK_STONE};

    #[test]
    fn the_eat_key_drinks_a_full_jug_and_still_eats_food() {
        // **"Не получается пить из сосуда с водой".** The server would
        // have poured it (`drink_from_slot`); the client decided on
        // `food::is_food` and never sent the message, so the key was
        // dead in the hand that most needed it. Every water a jug can
        // hold, because the kind of water rides in the id's variant
        // (`types::vessel_water`) and a test on one water would have
        // passed while river water stayed undrinkable.
        for water in 0..4u16 {
            let jug = BLOCK_JUG_WATER | (water << primitive_shared::types::VARIANT_SHIFT);
            assert!(goes_in_the_mouth(jug), "a jug of water {water} cannot be drunk");
        }
        assert!(goes_in_the_mouth(BLOCK_BERRIES), "the key stopped being an eat key");
        assert!(!goes_in_the_mouth(BLOCK_JUG), "an empty jug is a gesture that does nothing");
        assert!(!goes_in_the_mouth(BLOCK_STONE), "a stone went in the mouth");
    }
}

#[cfg(test)]
mod dead_hands_tests {
    use super::{keybinds, something_to_throw, works_while_dead, Inventory};

    #[test]
    fn a_dead_player_cannot_open_the_pack_eat_or_throw() {
        // The pack opening behind the death screen is what left the
        // cursor grabbed on a screen made of buttons.
        for action in [
            keybinds::Action::Inventory,
            keybinds::Action::Eat,
            keybinds::Action::Drop,
        ] {
            assert!(!works_while_dead(action), "{action:?} still reached a dead body");
        }
    }

    #[test]
    fn the_death_screen_still_answers_respawn_and_every_other_key() {
        assert!(
            works_while_dead(keybinds::Action::Respawn),
            "the one key the death screen exists for was swallowed"
        );
        for action in keybinds::Action::ALL {
            if matches!(
                action,
                keybinds::Action::Inventory | keybinds::Action::Eat | keybinds::Action::Drop
            ) {
                continue;
            }
            assert!(works_while_dead(action), "{action:?} stopped working on the death screen");
        }
    }

    #[test]
    fn throwing_from_an_empty_square_sends_nothing_and_makes_no_sound() {
        let mut pack = Inventory::new();
        pack.add(primitive_shared::types::BLOCK_STONE, 5);
        let full = (0..crate::logic::inventory::SLOTS)
            .find(|slot| pack.block_in(*slot).is_some())
            .expect("the stone went somewhere");
        let empty = (0..crate::logic::inventory::SLOTS)
            .find(|slot| pack.block_in(*slot).is_none())
            .expect("a pack with one stack in it has room");
        assert_eq!(something_to_throw(Some(full), &pack), Some(full));
        assert_eq!(
            something_to_throw(Some(empty), &pack),
            None,
            "a throw from nothing would still be sent and heard"
        );
        assert_eq!(something_to_throw(None, &pack), None);
    }
}

#[cfg(test)]
#[path = "lib_form_key_tests.rs"]
mod form_key_tests;

#[cfg(test)]
#[path = "lib_use_gesture_tests.rs"]
mod use_gesture_tests;

#[cfg(test)]
mod msaa_sweep_tests {
    use super::*;

    #[test]
    fn a_sweep_walks_the_steps_it_is_given_and_the_whole_row_when_it_is_given_nonsense() {
        assert_eq!(msaa_sweep_stops(Some("2,4")), vec![2, 4]);
        assert_eq!(msaa_sweep_stops(Some(" 4, 2 ,4")), vec![4, 2, 4]);
        // A count the row does not offer is a typo, not a request: the
        // sweep would hand it to the adapter and quietly walk another.
        assert_eq!(msaa_sweep_stops(Some("2,3")), MSAA_SWEEP_STOPS.to_vec());
        assert_eq!(msaa_sweep_stops(Some("")), MSAA_SWEEP_STOPS.to_vec());
        assert_eq!(msaa_sweep_stops(None), MSAA_SWEEP_STOPS.to_vec());
    }
}
