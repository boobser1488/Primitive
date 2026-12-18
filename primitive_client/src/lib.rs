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

// `run` itself, the event loop that hosts every frame, is a file of its
// own; and the helpers the frame's phases share -- what the crosshair
// is on, what a right click is, what the server said, the chunks on
// their way to the GPU -- are in `frame/` beside the phases that call
// them. They were all in this file until it passed ten thousand
// lines, and they are glob-re-exported here so that `crate::aimed_block`
// and the rest are still where every caller and every test finds them.
mod event_loop;
use event_loop::*;
pub(crate) use frame::{aiming::*, arrivals::*, controls::*, gestures::*, meshing::*, view::*};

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

/// Longest slice of time physics is allowed to advance in one go.
///
/// Sixty a second: fine enough that nothing moves more than a fraction
/// of a block per step at any speed the game can produce, coarse enough
/// that a fast machine still runs one step per frame.
const PHYSICS_STEP: f32 = 1.0 / 60.0;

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
    // After the step: a step that draws no mirror makes no picture for the
    // resolution to resize.
    graphics.set_mirror_resolution(settings.mirror_resolution);
    // After the step too: the shine is drawn only at a step that copies the
    // screen (`opt::block_shine_drawn`), and a step change has already built
    // the look again by the time this asks whether it must.
    graphics.set_block_shine(settings.block_shine);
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

use primitive_shared::protocol::Action as protocol_action;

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
