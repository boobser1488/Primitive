//! **What the console's words do.**
//!
//! ## One door per thing, and never a second one
//!
//! Every command here goes through the door the rest of the game already
//! uses for the same thing, and that is the design rather than a convenience:
//!
//! * **A setting** is changed the way the settings screen changes it. A
//!   number (`view 12`, `fov 95`) is written to the same field and held to the
//!   same clamps by `ClientSettings::sanitize`, which is what a menu step and
//!   a hand-edited file go through; a row of steps (`msaa 2`, `shadows soft`)
//!   is *walked* with the menu's own `Setting::step` until it reads what was
//!   asked for, so the console can only ever land on a value the menu could
//!   have landed on. Then the game applies them and saves the file as
//!   leaving the settings screen does ([`Game::settings_changed`]). Two doors
//!   to one setting is how a console and a menu come to disagree.
//! * **The world** is changed by asking the server, as the chat box's
//!   `/commands` ask it: `time noon` is the line `/time noon` sent as chat
//!   ([`Game::send_command`]), and the server decides exactly as it decides
//!   for chat -- an operator, or the host of a world of their own
//!   (`commands::permission_for`). The console adds no message to the wire
//!   and no power to anybody: a player who could not do it in chat cannot do
//!   it here, and the anticheat sees nothing it did not see before.
//! * **The measurements** read what the F3 panel and its console line read
//!   (`DebugStats`), and the memory ledger reads sizes and counts the game
//!   already keeps.
//!
//! ## The words
//!
//! The table is [`COMMANDS`]; `help` prints it. Names are English, as a
//! console's are in every game that has one -- they are typed, scripted and
//! put in cfg files shared between players who read different languages.

use std::fmt::Write as _;

use crate::platform::Key;
use crate::settings::ClientSettings;
use crate::ui::debug::DebugStats;
use crate::ui::menu::Setting;

use super::script::{self, Host, Said};
use super::{Console, Kind, State};

/// What the console asks of the game it runs in: the settings and their
/// save, the socket, the measurements. `run` in `lib.rs` is one, and a
/// scenario is another -- the commands are the same code in both.
pub trait Game {
    fn settings(&mut self) -> &mut ClientSettings;
    /// The settings were changed: apply them to the picture and the world,
    /// and save the file -- the menu's `Tweak` and its leaving, together.
    fn settings_changed(&mut self);
    /// Sends `line` -- a `/command` -- to the server as chat. `Err` when
    /// there is no world to send it to.
    fn send_command(&mut self, line: &str) -> Result<(), String>;
    /// The F3 readout's counters.
    fn stats(&mut self) -> Option<&mut DebugStats> {
        None
    }
    /// The card, its driver and its backend.
    fn gpu(&self) -> Vec<String> {
        vec!["no graphics card in this game".into()]
    }
    /// The memory ledger: estimates from sizes and counts.
    fn memory(&mut self) -> Vec<Ledger> {
        Vec::new()
    }
    /// Asks for the next frame to be written to `path`.
    fn shot(&mut self, path: std::path::PathBuf) -> Result<(), String> {
        let _ = path;
        Err("there is no frame to write here".into())
    }
    /// A floor under the frame: never more than `fps` frames a second.
    fn set_fps_cap(&mut self, fps: Option<f32>) -> Result<(), String> {
        let _ = fps;
        Err("the frame rate is not this game's to cap".into())
    }
    fn fps_cap(&self) -> Option<f32> {
        None
    }
    /// The terrain drawn as lines.
    fn set_wireframe(&mut self, on: bool) -> Result<(), String> {
        let _ = on;
        Err(WIREFRAME_REFUSAL.into())
    }
    /// The folder `exec` reads: `cfg/` beside the game. A scenario points it
    /// at a folder of its own, so a test never reads or writes the game's.
    fn cfg_dir(&self) -> std::path::PathBuf {
        std::path::PathBuf::from(CFG_DIR)
    }
    /// A switch of `engine::opt` was changed while the game runs: whatever
    /// reads it once a setting is applied needs applying again.
    fn opt_changed(&mut self) {}
}

/// Why `wireframe` answers no. The terrain's pipelines are built once over
/// filled triangles, and lines need the card's `POLYGON_MODE_LINE` feature
/// and a second set of every terrain pipeline -- solid, cut-out, shadowed,
/// split across up to eight atlas arrays on a phone. That is a renderer's
/// worth of pipelines for a debugging view, and it is left for when somebody
/// needs it more than they need the frame time it would cost to keep.
pub const WIREFRAME_REFUSAL: &str =
    "wireframe is not built: the terrain has no line pipelines (needs POLYGON_MODE_LINE and a second set of every terrain pipeline)";

/// One row of `mem`.
#[derive(Clone, Debug, PartialEq)]
pub struct Ledger {
    pub what: &'static str,
    pub bytes: u64,
    /// How the number was arrived at, in a few words.
    pub how: String,
}

/// A console command: its name, how it is written, and what it does.
pub struct Command {
    pub name: &'static str,
    pub usage: &'static str,
    pub about: &'static str,
}

/// Every command the console answers, apart from the language's own words
/// (`script::WORDS`) and the settings ([`CVARS`]).
pub const COMMANDS: &[Command] = &[
    Command { name: "help", usage: "help [command]", about: "this list, or one command" },
    Command { name: "clear", usage: "clear", about: "empty the page (Ctrl+L)" },
    Command { name: "stop", usage: "stop", about: "stop every running script" },
    Command { name: "get", usage: "get <setting>", about: "a setting's value and its steps" },
    Command { name: "list", usage: "list", about: "every setting and its value" },
    Command { name: "stats", usage: "stats [on|off]", about: "the [F3] line to the log once a second" },
    Command { name: "bench", usage: "bench <seconds>", about: "measure: fps, frame avg/p95/p99, the GPU per pass" },
    Command { name: "mem", usage: "mem", about: "memory, estimated from sizes and counts" },
    Command { name: "gpu", usage: "gpu", about: "the card, the driver, the backend" },
    Command { name: "opt", usage: "opt [<switch> [<value>|default]]", about: "the PRIMITIVE_OPT_* switches" },
    Command { name: "wireframe", usage: "wireframe [on|off]", about: "the terrain as lines" },
    Command { name: "chunks", usage: "chunks [on|off]", about: "the chunk borders round the player" },
    Command { name: "fps_cap", usage: "fps_cap <fps>|off", about: "never more frames a second than that" },
    Command { name: "shot", usage: "shot [name]", about: "the next frame to screenshots/<name>.png" },
    Command { name: "server", usage: "server <command...>", about: "any server command, as /command in chat" },
    Command { name: "time", usage: "time [0..1|day|night|noon|...]", about: "the server's /time" },
    Command { name: "weather", usage: "weather [clear|rain|storm|auto]", about: "the server's /weather" },
    Command { name: "season", usage: "season <day 0..40>", about: "the server's /season: on to that day of the year" },
    Command { name: "give", usage: "give <block> [n]", about: "the server's /give" },
    Command { name: "tp", usage: "tp <x> <y> <z>", about: "the server's /tp" },
    Command { name: "fly", usage: "fly", about: "the flight mod's /fly, where it is loaded" },
    Command { name: "spawn", usage: "spawn", about: "the server's /spawn" },
    Command { name: "where", usage: "where", about: "the server's /where" },
    Command { name: "biometp", usage: "biometp <biome>", about: "the server's /biometp" },
];

/// The commands that are the server's: sent as `/name args` in chat.
const SERVER_COMMANDS: &[&str] = &["time", "weather", "season", "give", "tp", "fly", "spawn", "where", "biometp"];

/// How a setting is written from the console.
#[derive(Clone, Copy)]
enum Shape {
    /// A number written straight to its field, then held to the menu's
    /// clamps by `sanitize`. `scale` is what the reading is multiplied by:
    /// a volume is read and written in per cent, as the row shows it.
    Number { get: fn(&ClientSettings) -> f64, set: fn(&mut ClientSettings, f64) },
    /// A row of steps, walked with the menu's own `Setting::step` until
    /// `read` says what was asked for.
    Steps { read: fn(&ClientSettings) -> String },
}

/// A setting the console can read and write: `view 12`, `$view`.
pub struct Cvar {
    pub name: &'static str,
    pub setting: Setting,
    shape: Shape,
}

fn on_off(on: bool) -> String {
    if on { "on" } else { "off" }.to_string()
}

fn lower_debug(value: impl std::fmt::Debug) -> String {
    format!("{value:?}").to_lowercase()
}

/// The settings the console knows, by the short English name it types.
pub const CVARS: &[Cvar] = &[
    Cvar {
        name: "view",
        setting: Setting::RenderDistance,
        shape: Shape::Number { get: |s| s.render_distance_chunks as f64, set: |s, v| s.render_distance_chunks = v.round() as i32 },
    },
    Cvar {
        name: "fov",
        setting: Setting::Fov,
        shape: Shape::Number { get: |s| s.fov_degrees as f64, set: |s, v| s.fov_degrees = v as f32 },
    },
    Cvar {
        name: "ui_scale",
        setting: Setting::UiScale,
        shape: Shape::Number { get: |s| s.ui_scale as f64, set: |s, v| s.ui_scale = v as f32 },
    },
    Cvar {
        name: "sensitivity",
        setting: Setting::Sensitivity,
        shape: Shape::Number {
            get: |s| (s.mouse_sensitivity as f64 * 10_000.0).round(),
            set: |s, v| s.mouse_sensitivity = (v / 10_000.0) as f32,
        },
    },
    Cvar {
        name: "volume",
        setting: Setting::MasterVolume,
        shape: Shape::Number { get: |s| (s.master_volume as f64 * 100.0).round(), set: |s, v| s.master_volume = (v / 100.0) as f32 },
    },
    Cvar {
        name: "music",
        setting: Setting::MusicVolume,
        shape: Shape::Number { get: |s| (s.music_volume as f64 * 100.0).round(), set: |s, v| s.music_volume = (v / 100.0) as f32 },
    },
    Cvar {
        name: "ao",
        setting: Setting::AmbientOcclusion,
        shape: Shape::Number {
            get: |s| (s.ambient_occlusion as f64 * 100.0).round(),
            set: |s, v| s.ambient_occlusion = (v / 100.0) as f32,
        },
    },
    Cvar {
        name: "detail",
        setting: Setting::DetailDistance,
        shape: Shape::Number { get: |s| (s.detail_distance as f64 * 100.0).round(), set: |s, v| s.detail_distance = (v / 100.0) as f32 },
    },
    Cvar {
        name: "clouds",
        setting: Setting::Cloudiness,
        shape: Shape::Number { get: |s| (s.cloudiness as f64 * 100.0).round(), set: |s, v| s.cloudiness = (v / 100.0) as f32 },
    },
    Cvar { name: "preset", setting: Setting::Preset, shape: Shape::Steps { read: |s| lower_debug(crate::settings::Preset::of(s)) } },
    Cvar {
        name: "resolution",
        setting: Setting::Resolution,
        shape: Shape::Steps { read: |s| s.resolution_scale.map_or("auto".to_string(), |r| format!("{:.0}", r * 100.0)) },
    },
    Cvar { name: "vsync", setting: Setting::Vsync, shape: Shape::Steps { read: |s| on_off(s.vsync) } },
    Cvar { name: "aniso", setting: Setting::Anisotropy, shape: Shape::Steps { read: |s| s.anisotropy.to_string() } },
    Cvar { name: "msaa", setting: Setting::Msaa, shape: Shape::Steps { read: |s| s.msaa.to_string() } },
    Cvar {
        name: "sky",
        setting: Setting::SkyQuality,
        shape: Shape::Steps {
            read: |s| {
                match s.sky_scale {
                    0 => "ultra",
                    1 => "high",
                    2 => "medium",
                    4 => "potato",
                    _ => "low",
                }
                .to_string()
            },
        },
    },
    Cvar { name: "lighting", setting: Setting::Lighting, shape: Shape::Steps { read: |s| lower_debug(s.lighting) } },
    Cvar { name: "shadows", setting: Setting::Shadows, shape: Shape::Steps { read: |s| lower_debug(s.shadows) } },
    Cvar {
        name: "shadow_distance",
        setting: Setting::ShadowDistance,
        shape: Shape::Steps { read: |s| format!("{:.0}", s.shadow_distance) },
    },
    Cvar {
        name: "shadow_resolution",
        setting: Setting::ShadowResolution,
        shape: Shape::Steps { read: |s| s.shadow_resolution.to_string() },
    },
    Cvar { name: "plant_shadows", setting: Setting::PlantShadows, shape: Shape::Steps { read: |s| lower_debug(s.plant_shadows) } },
    Cvar { name: "fire_shadows", setting: Setting::FireShadows, shape: Shape::Steps { read: |s| lower_debug(s.fire_shadows) } },
    Cvar { name: "sun", setting: Setting::SunEffects, shape: Shape::Steps { read: |s| lower_debug(s.sun_effects) } },
    Cvar {
        name: "leaves",
        setting: Setting::TransparentLeaves,
        shape: Shape::Steps { read: |s| s.transparent_leaves_chunks.to_string() },
    },
    Cvar { name: "relief", setting: Setting::ReliefDistance, shape: Shape::Steps { read: |s| s.relief_chunks.to_string() } },
    Cvar { name: "grass", setting: Setting::GrassReach, shape: Shape::Steps { read: |s| lower_debug(s.grass_reach) } },
    Cvar { name: "sway", setting: Setting::WindSway, shape: Shape::Steps { read: |s| lower_debug(s.wind_sway) } },
    Cvar { name: "haze", setting: Setting::HeatHaze, shape: Shape::Steps { read: |s| on_off(s.heat_haze) } },
    Cvar {
        name: "reflections",
        setting: Setting::WaterReflections,
        shape: Shape::Steps { read: |s| lower_debug(s.water_reflections) },
    },
    Cvar {
        name: "reflection_resolution",
        setting: Setting::ReflectionResolution,
        shape: Shape::Steps { read: |s| lower_debug(s.mirror_resolution) },
    },
    Cvar { name: "shine", setting: Setting::BlockShine, shape: Shape::Steps { read: |s| on_off(s.block_shine) } },
    Cvar { name: "curvature", setting: Setting::Curvature, shape: Shape::Steps { read: |s| lower_debug(s.curvature) } },
    Cvar { name: "lod", setting: Setting::LodDistance, shape: Shape::Steps { read: |s| s.lod_distance_chunks.to_string() } },
    Cvar { name: "lod_quality", setting: Setting::LodQuality, shape: Shape::Steps { read: |s| lower_debug(s.lod_quality) } },
    Cvar { name: "body", setting: Setting::FirstPersonBody, shape: Shape::Steps { read: |s| on_off(s.first_person_body) } },
    Cvar { name: "numbers", setting: Setting::DetailedNumbers, shape: Shape::Steps { read: |s| on_off(s.detailed_numbers) } },
    Cvar { name: "timestamps", setting: Setting::ChatTimestamps, shape: Shape::Steps { read: |s| on_off(s.chat_timestamps) } },
    Cvar { name: "language", setting: Setting::Language, shape: Shape::Steps { read: |s| lower_debug(s.language) } },
];

pub fn cvar(name: &str) -> Option<&'static Cvar> {
    CVARS.iter().find(|c| c.name == name)
}

/// The most steps a row is walked either way. Longer than any row the
/// settings screen has (the view distance, at one chunk a step, is a
/// number here, not a row of steps).
const MAX_WALK: i32 = 64;

impl Cvar {
    /// What the setting reads now, as the console writes it.
    pub fn read(&self, settings: &ClientSettings) -> String {
        match self.shape {
            Shape::Number { get, .. } => number_text(get(settings)),
            Shape::Steps { read } => read(settings),
        }
    }

    /// Every value a row of steps can stand on, in order, with how many
    /// steps from where it stands now -- found by stepping a copy of the
    /// settings with the menu's own `Setting::step`, so the list cannot
    /// drift from the row. Empty for a number.
    fn stops(&self, settings: &ClientSettings) -> Vec<(String, i32)> {
        let Shape::Steps { read } = self.shape else { return Vec::new() };
        let here = read(settings);
        let mut seen = vec![here.clone()];
        let mut below = Vec::new();
        let mut copy = settings.clone();
        for step in 1..=MAX_WALK {
            self.setting.step(&mut copy, -1);
            let value = read(&copy);
            if seen.contains(&value) {
                break;
            }
            seen.push(value.clone());
            below.push((value, -step));
        }
        let mut above = Vec::new();
        let mut copy = settings.clone();
        for step in 1..=MAX_WALK {
            self.setting.step(&mut copy, 1);
            let value = read(&copy);
            if seen.contains(&value) {
                break;
            }
            seen.push(value.clone());
            above.push((value, step));
        }
        below.reverse();
        below.into_iter().chain(std::iter::once((here, 0))).chain(above).collect()
    }

    /// Writes `wanted`. `Err` says what the setting can be instead.
    pub fn write(&self, settings: &mut ClientSettings, wanted: &str) -> Result<(), String> {
        match self.shape {
            Shape::Number { set, .. } => {
                let value: f64 = wanted
                    .trim_end_matches('%')
                    .parse()
                    .map_err(|_| format!("{} takes a number, not '{wanted}'", self.name))?;
                if !value.is_finite() {
                    return Err(format!("{} takes a number, not '{wanted}'", self.name));
                }
                set(settings, value);
                settings.sanitize();
                Ok(())
            }
            Shape::Steps { .. } => {
                let stops = self.stops(settings);
                let wanted = normalise(wanted);
                let found = stops
                    .iter()
                    .find(|(value, _)| *value == wanted)
                    .or_else(|| {
                        let synonym = match wanted.as_str() {
                            "0" | "false" | "no" | "off" => Some(["off", "1"]),
                            "1" | "true" | "yes" | "on" => Some(["on", "1"]),
                            _ => None,
                        }?;
                        synonym.iter().find_map(|s| stops.iter().find(|(value, _)| value == s))
                    });
                let Some((_, steps)) = found else {
                    let all: Vec<&str> = stops.iter().map(|(v, _)| v.as_str()).collect();
                    return Err(format!("{} is one of: {}", self.name, all.join(" ")));
                };
                let delta = steps.signum();
                for _ in 0..steps.abs() {
                    self.setting.step(settings, delta);
                }
                Ok(())
            }
        }
    }

    /// `view = 12`, and for a row of steps the row.
    pub fn describe(&self, settings: &ClientSettings) -> String {
        let value = self.read(settings);
        match self.shape {
            Shape::Number { .. } => format!("{} = {value}", self.name),
            Shape::Steps { .. } => {
                let stops: Vec<String> = self.stops(settings).into_iter().map(|(v, _)| v).collect();
                format!("{} = {value}   ({})", self.name, stops.join(" "))
            }
        }
    }
}

/// `2X` is `2`, `70%` is `70`, `Soft` is `soft`: what a player types for a
/// value against what the console reads.
fn normalise(value: &str) -> String {
    let lower = value.trim().to_lowercase();
    let lower = lower.trim_end_matches('%');
    match lower.strip_suffix('x') {
        Some(number) if number.parse::<f64>().is_ok() => number.to_string(),
        _ => lower.to_string(),
    }
}

fn number_text(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value:.2}").trim_end_matches('0').to_string()
    }
}

/// The game's name for a key in `bind`: lower-case, short, the way cfg files
/// write them -- `f5`, `k`, `4`, `space`.
pub fn key_name(key: Key) -> Option<&'static str> {
    KEYS.iter().find(|(k, _)| *k == key).map(|(_, name)| *name)
}

/// The key `bind` means by `name`.
pub fn key_by_name(name: &str) -> Option<Key> {
    KEYS.iter().find(|(_, n)| n.eq_ignore_ascii_case(name)).map(|(k, _)| *k)
}

/// The keys `bind` knows. Not the console's own key, which opens it, and
/// not Escape, which is the way out of everything.
const KEYS: &[(Key, &str)] = &[
    (Key::KeyA, "a"),
    (Key::KeyB, "b"),
    (Key::KeyC, "c"),
    (Key::KeyD, "d"),
    (Key::KeyE, "e"),
    (Key::KeyF, "f"),
    (Key::KeyG, "g"),
    (Key::KeyH, "h"),
    (Key::KeyI, "i"),
    (Key::KeyJ, "j"),
    (Key::KeyK, "k"),
    (Key::KeyL, "l"),
    (Key::KeyM, "m"),
    (Key::KeyN, "n"),
    (Key::KeyO, "o"),
    (Key::KeyP, "p"),
    (Key::KeyQ, "q"),
    (Key::KeyR, "r"),
    (Key::KeyS, "s"),
    (Key::KeyT, "t"),
    (Key::KeyU, "u"),
    (Key::KeyV, "v"),
    (Key::KeyW, "w"),
    (Key::KeyX, "x"),
    (Key::KeyY, "y"),
    (Key::KeyZ, "z"),
    (Key::Digit0, "0"),
    (Key::Digit1, "1"),
    (Key::Digit2, "2"),
    (Key::Digit3, "3"),
    (Key::Digit4, "4"),
    (Key::Digit5, "5"),
    (Key::Digit6, "6"),
    (Key::Digit7, "7"),
    (Key::Digit8, "8"),
    (Key::Digit9, "9"),
    (Key::F1, "f1"),
    (Key::F2, "f2"),
    (Key::F3, "f3"),
    (Key::F4, "f4"),
    (Key::F5, "f5"),
    (Key::F6, "f6"),
    (Key::F7, "f7"),
    (Key::F8, "f8"),
    (Key::F9, "f9"),
    (Key::F10, "f10"),
    (Key::F11, "f11"),
    (Key::F12, "f12"),
    (Key::Space, "space"),
    (Key::Tab, "tab"),
    (Key::Enter, "enter"),
    (Key::Backspace, "backspace"),
    (Key::Delete, "delete"),
    (Key::CapsLock, "capslock"),
    (Key::ShiftLeft, "shift"),
    (Key::ControlLeft, "ctrl"),
    (Key::AltLeft, "alt"),
    (Key::ArrowUp, "up"),
    (Key::ArrowDown, "down"),
    (Key::ArrowLeft, "left"),
    (Key::ArrowRight, "right"),
    (Key::Home, "home"),
    (Key::End, "end"),
    (Key::PageUp, "pgup"),
    (Key::PageDown, "pgdn"),
    (Key::Slash, "slash"),
];

/// Every word that can start a statement: what Tab offers first.
pub fn command_names(machine: &script::Machine) -> Vec<String> {
    COMMANDS
        .iter()
        .map(|c| c.name.to_string())
        .chain(CVARS.iter().map(|c| c.name.to_string()))
        .chain(script::WORDS.iter().map(|w| w.to_string()))
        .chain(machine.alias_names().map(str::to_string))
        .collect()
}

/// Every `$name` there is.
pub fn variable_names(machine: &script::Machine) -> Vec<String> {
    CVARS
        .iter()
        .map(|c| c.name.to_string())
        .chain(["fps".to_string()])
        .chain(machine.var_names().map(str::to_string))
        .collect()
}

/// What Tab offers after `first`: settings after `get`, switches after
/// `opt`, keys after `bind`, commands after `help`.
pub fn argument_names(first: &str, machine: &script::Machine) -> Vec<String> {
    match first {
        "get" => CVARS.iter().map(|c| c.name.to_string()).collect(),
        "help" => command_names(machine),
        "opt" => crate::engine::opt::NAMES.iter().map(|n| n.to_ascii_lowercase()).collect(),
        "bind" | "unbind" => KEYS.iter().map(|(_, n)| n.to_string()).collect(),
        "stats" | "wireframe" | "chunks" | "vsync" | "haze" | "body" | "numbers" | "timestamps" => {
            vec!["on".into(), "off".into()]
        }
        _ => Vec::new(),
    }
}

/// `bench <seconds>`: the frames of a measured stretch, and what the GPU
/// said about them.
///
/// **Not an average of the F3 line.** The line is a second's average, and a
/// bench is read for its tail -- the p99 that a stall puts in it -- which an
/// average of averages has already thrown away. So every frame's own time
/// is kept, and the GPU's pass times are summed over the frames that came
/// back with one, as `DebugStats` sums them.
pub struct Bench {
    seconds: f32,
    elapsed: f32,
    frames_ms: Vec<f32>,
    /// Frames in each whole second, for the median frame rate.
    per_second: Vec<u32>,
    this_second: (f32, u32),
    gpu_ms: f32,
    gpu_frames: u32,
    stages_ms: [f32; crate::engine::gpu_timing::STAGES.len()],
    /// The GPU counters as they stood last frame, to take this frame's
    /// share as a difference -- they are summed a second at a time and
    /// reset by the F3 line.
    last: Option<(f32, u32, [f32; crate::engine::gpu_timing::STAGES.len()])>,
}

impl Bench {
    pub fn new(seconds: f32) -> Self {
        Self {
            seconds,
            elapsed: 0.0,
            frames_ms: Vec::new(),
            per_second: Vec::new(),
            this_second: (0.0, 0),
            gpu_ms: 0.0,
            gpu_frames: 0,
            stages_ms: [0.0; crate::engine::gpu_timing::STAGES.len()],
            last: None,
        }
    }

    /// One frame of `dt` seconds. Answers the summary once the time is up.
    pub fn sample(&mut self, dt: f32, stats: Option<&DebugStats>) -> Option<Vec<String>> {
        self.elapsed += dt;
        self.frames_ms.push(dt * 1000.0);
        self.this_second.0 += dt;
        self.this_second.1 += 1;
        if self.this_second.0 >= 1.0 {
            self.per_second.push(self.this_second.1);
            self.this_second = (self.this_second.0 - 1.0, 0);
        }
        if let Some(stats) = stats {
            let now = (stats.gpu_ms_this_second, stats.gpu_frames, stats.gpu_stage_ms_this_second);
            let (ms, frames, stages) = match self.last {
                // A second turned over and the counters started again.
                Some((_, last_frames, _)) if now.1 < last_frames => now,
                Some((last_ms, last_frames, last_stages)) => {
                    let mut stages = now.2;
                    for (stage, last) in stages.iter_mut().zip(last_stages) {
                        *stage -= last;
                    }
                    (now.0 - last_ms, now.1 - last_frames, stages)
                }
                None => (0.0, 0, [0.0; crate::engine::gpu_timing::STAGES.len()]),
            };
            self.gpu_ms += ms.max(0.0);
            self.gpu_frames += frames;
            for (sum, stage) in self.stages_ms.iter_mut().zip(stages) {
                *sum += stage.max(0.0);
            }
            self.last = Some(now);
        }
        (self.elapsed >= self.seconds).then(|| self.summary())
    }

    pub fn summary(&self) -> Vec<String> {
        let mut sorted = self.frames_ms.clone();
        sorted.sort_by(f32::total_cmp);
        let at = |p: f32| sorted.get(((sorted.len().max(1) - 1) as f32 * p).round() as usize).copied().unwrap_or(0.0);
        let average = sorted.iter().sum::<f32>() / sorted.len().max(1) as f32;
        let mut per_second = self.per_second.clone();
        per_second.sort_unstable();
        let median_fps = per_second
            .get(per_second.len() / 2)
            .map_or_else(|| if average > 0.0 { 1000.0 / average } else { 0.0 }, |n| *n as f32);
        let mut lines = vec![
            format!(
                "[bench] {:.1} s, {} frames: fps median {:.0}   frame avg {:.2} ms   p95 {:.2}   p99 {:.2}   worst {:.2}",
                self.elapsed,
                sorted.len(),
                median_fps,
                average,
                at(0.95),
                at(0.99),
                sorted.last().copied().unwrap_or(0.0),
            ),
        ];
        if self.gpu_frames > 0 {
            let frames = self.gpu_frames as f32;
            let mut stages = String::new();
            for (name, ms) in crate::engine::gpu_timing::STAGES.iter().zip(self.stages_ms) {
                if ms > 0.0 {
                    let _ = write!(stages, "   {name} {:.2}", ms / frames);
                }
            }
            lines.push(format!("[bench] gpu per frame {:.2} ms over {} frames:{stages}", self.gpu_ms / frames, self.gpu_frames));
        } else {
            lines.push("[bench] the GPU gave no pass times (no timestamp queries on this card)".into());
        }
        lines
    }
}

/// The console's host for one frame: its own page and the game.
pub struct Run<'a> {
    pub state: &'a mut State,
    pub game: &'a mut dyn Game,
    /// `stop` asks for every script to be stopped; the machine is not
    /// reachable from inside its own step, so the request waits here.
    pub stop_requested: bool,
    /// `$fps`, read as the frame began.
    fps: Option<String>,
    /// The settings as `$name` reads them: a copy, because `Host::var`
    /// reads and may not borrow the game mutably -- taken again after every
    /// setting a script writes, so `view 8; echo $view` says 8.
    settings_now: Option<ClientSettings>,
}

impl Host for Run<'_> {
    fn run(&mut self, name: &str, args: &[String]) -> Result<(), String> {
        if let Some(cvar) = cvar(name) {
            return match args {
                [] => {
                    let line = cvar.describe(self.game.settings());
                    self.state.say(Kind::Reply, line);
                    Ok(())
                }
                [value] => {
                    cvar.write(self.game.settings(), value)?;
                    self.game.settings_changed();
                    self.settings_now = Some(self.game.settings().clone());
                    let now = cvar.read(self.game.settings());
                    self.state.say(Kind::Reply, format!("{} = {now}", cvar.name));
                    Ok(())
                }
                _ => Err(format!("usage: {} <value>", cvar.name)),
            };
        }
        if SERVER_COMMANDS.contains(&name) {
            let line = std::iter::once(format!("/{name}")).chain(args.iter().cloned()).collect::<Vec<_>>().join(" ");
            self.game.send_command(&line)?;
            self.state.say(Kind::Reply, format!("sent {line}"));
            return Ok(());
        }
        match name {
            "help" => self.help(args),
            "clear" => {
                self.state.clear();
                Ok(())
            }
            "stop" => {
                self.stop_requested = true;
                Ok(())
            }
            "get" => match args {
                [name] => {
                    let cvar = cvar(&name.to_ascii_lowercase()).ok_or_else(|| format!("there is no setting '{name}'"))?;
                    let line = cvar.describe(self.game.settings());
                    self.state.say(Kind::Reply, line);
                    Ok(())
                }
                _ => Err("usage: get <setting>".into()),
            },
            "list" => {
                let lines: Vec<String> = {
                    let settings = self.game.settings();
                    CVARS.iter().map(|c| format!("{:<18} {}", c.name, c.read(settings))).collect()
                };
                for line in lines {
                    self.state.say(Kind::Reply, line);
                }
                Ok(())
            }
            "stats" => {
                let Some(stats) = self.game.stats() else { return Err("no readout in this game".into()) };
                let on = match args {
                    [] => !stats.console_enabled,
                    [word] => parse_on_off(word)?,
                    _ => return Err("usage: stats [on|off]".into()),
                };
                if stats.console_enabled != on {
                    stats.toggle_console();
                }
                self.state.say(Kind::Reply, format!("stats {}", on_off(on)));
                Ok(())
            }
            "bench" => {
                let [seconds] = args else { return Err("usage: bench <seconds>".into()) };
                let seconds: f32 = seconds
                    .trim_end_matches('s')
                    .parse()
                    .ok()
                    .filter(|s: &f32| (1.0..=600.0).contains(s))
                    .ok_or_else(|| format!("bench takes 1 to 600 seconds, not '{seconds}'"))?;
                self.state.bench = Some(Bench::new(seconds));
                self.state.say(
                    Kind::Reply,
                    format!("[bench] measuring {seconds} s -- vsync caps the frame rate and hides everything; `vsync 0` while measuring"),
                );
                Ok(())
            }
            "mem" => {
                let rows = self.game.memory();
                if rows.is_empty() {
                    return Err("nothing to count in this game".into());
                }
                self.state.say(Kind::Reply, "[mem] estimates from sizes and counts, not asked of the system:");
                let total: u64 = rows.iter().map(|r| r.bytes).sum();
                for row in rows {
                    self.state.say(Kind::Reply, format!("[mem] {:<22} {:>9}   {}", row.what, megabytes(row.bytes), row.how));
                }
                self.state.say(Kind::Reply, format!("[mem] {:<22} {:>9}", "total", megabytes(total)));
                Ok(())
            }
            "gpu" => {
                for line in self.game.gpu() {
                    self.state.say(Kind::Reply, line);
                }
                Ok(())
            }
            "opt" => self.opt(args),
            "wireframe" => {
                let on = match args {
                    [] => true,
                    [word] => parse_on_off(word)?,
                    _ => return Err("usage: wireframe [on|off]".into()),
                };
                self.game.set_wireframe(on)
            }
            "chunks" => {
                let on = match args {
                    [] => !self.state.chunk_borders,
                    [word] => parse_on_off(word)?,
                    _ => return Err("usage: chunks [on|off]".into()),
                };
                self.state.chunk_borders = on;
                self.state.say(Kind::Reply, format!("chunk borders {}", on_off(on)));
                Ok(())
            }
            "fps_cap" => {
                let cap = match args {
                    [] => {
                        let now = self.game.fps_cap().map_or("off".to_string(), |f| format!("{f:.0}"));
                        self.state.say(Kind::Reply, format!("fps_cap = {now}"));
                        return Ok(());
                    }
                    [word] if parse_on_off(word) == Ok(false) => None,
                    [word] => Some(
                        word.parse::<f32>()
                            .ok()
                            .filter(|f| (5.0..=1000.0).contains(f))
                            .ok_or_else(|| format!("fps_cap takes 5 to 1000 or off, not '{word}'"))?,
                    ),
                    _ => return Err("usage: fps_cap <fps>|off".into()),
                };
                self.game.set_fps_cap(cap)?;
                self.state.say(Kind::Reply, format!("fps_cap = {}", cap.map_or("off".to_string(), |f| format!("{f:.0}"))));
                Ok(())
            }
            "shot" => {
                let name = match args {
                    [] => {
                        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                        format!("primitive-{}-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()),
                            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                    }
                    [name] => name.clone(),
                    _ => return Err("usage: shot [name]".into()),
                };
                // The same refusal as `exec`'s: a name, under one folder.
                let path = script::cfg_path(&name).map_err(|e| e.to_string().replace("exec", "shot").replace("cfg/", "screenshots/"))?;
                let path = std::path::Path::new("screenshots").join(path.trim_end_matches(".cfg")).with_extension("png");
                self.game.shot(path.clone())?;
                self.state.say(Kind::Reply, format!("the next frame goes to {}", path.display()));
                Ok(())
            }
            "server" => {
                if args.is_empty() {
                    return Err("usage: server <command...>".into());
                }
                let line = format!("/{}", args.join(" ").trim_start_matches('/'));
                self.game.send_command(&line)?;
                self.state.say(Kind::Reply, format!("sent {line}"));
                Ok(())
            }
            _ => Err(format!("unknown command '{name}' -- try help")),
        }
    }

    fn is_command(&self, name: &str) -> bool {
        COMMANDS.iter().any(|c| c.name == name) || cvar(name).is_some()
    }

    fn var(&self, name: &str) -> Option<String> {
        if name == "fps" {
            return self.fps.clone();
        }
        self.setting_var(name)
    }

    fn read_cfg(&mut self, path: &str) -> Result<String, String> {
        let file = self.game.cfg_dir().join(path);
        let text = std::fs::read_to_string(&file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
        if text.len() > script::MAX_SCRIPT_BYTES {
            return Err(format!("{} is longer than a cfg may be", file.display()));
        }
        Ok(text)
    }

    fn is_key(&self, name: &str) -> bool {
        key_by_name(name).is_some()
    }

    fn say(&mut self, said: Said, text: String) {
        let kind = match said {
            Said::Reply => Kind::Reply,
            Said::Error => Kind::Error,
        };
        self.state.say(kind, text);
    }
}

/// The folder `exec` reads from, beside the game: beside
/// `client_settings.toml`, which is where the game's own files are.
pub const CFG_DIR: &str = "cfg";

impl Run<'_> {
    fn setting_var(&self, name: &str) -> Option<String> {
        let cvar = cvar(name)?;
        Some(cvar.read(self.settings_now.as_ref()?))
    }

    fn help(&mut self, args: &[String]) -> Result<(), String> {
        match args {
            [] => {
                self.state.say(Kind::Reply, "commands:");
                for c in COMMANDS {
                    self.state.say(Kind::Reply, format!("  {:<34} {}", c.usage, c.about));
                }
                self.state.say(
                    Kind::Reply,
                    "language: alias bind unbind exec echo set add if repeat wait vars  (help <word>)",
                );
                let names: Vec<&str> = CVARS.iter().map(|c| c.name).collect();
                self.state.say(Kind::Reply, format!("settings ($name reads one): {}", names.join(" ")));
                Ok(())
            }
            [name] => {
                let name = name.to_ascii_lowercase();
                if let Some(c) = COMMANDS.iter().find(|c| c.name == name) {
                    self.state.say(Kind::Reply, format!("{} -- {}", c.usage, c.about));
                } else if let Some(cvar) = cvar(&name) {
                    let line = cvar.describe(self.game.settings());
                    self.state.say(Kind::Reply, format!("{line}   -- the settings row of the same name"));
                } else if let Some(about) = word_help(&name) {
                    self.state.say(Kind::Reply, about);
                } else {
                    return Err(format!("there is no command '{name}'"));
                }
                Ok(())
            }
            _ => Err("usage: help [command]".into()),
        }
    }

    fn opt(&mut self, args: &[String]) -> Result<(), String> {
        use crate::engine::opt;
        match args {
            [] => {
                self.state.say(Kind::Reply, format!("while the game runs: {}", opt::LIVE.join(" ")));
                self.state.say(Kind::Reply, "the rest need a restart with PRIMITIVE_OPT_<NAME> set: opt <name> says which");
                for (name, value) in opt::live_values() {
                    self.state.say(Kind::Reply, format!("  {name} = {value}"));
                }
                Ok(())
            }
            [name] => {
                let upper = name.to_ascii_uppercase();
                if opt::LIVE.contains(&upper.as_str()) {
                    let value = opt::live(&upper).unwrap_or_else(|| "(as started)".into());
                    self.state.say(Kind::Reply, format!("{upper} = {value}"));
                    Ok(())
                } else if opt::NAMES.contains(&upper.as_str()) {
                    Err(format!("PRIMITIVE_OPT_{upper} needs a restart: set it in the environment (or primitive.env on a phone)"))
                } else {
                    Err(format!("there is no switch PRIMITIVE_OPT_{upper}"))
                }
            }
            [name, value] => {
                let upper = name.to_ascii_uppercase();
                if opt::LIVE.contains(&upper.as_str()) {
                    // `default` hands the switch back to what the run was
                    // started with; `off` is a value, which a flag reads.
                    let value = (!value.eq_ignore_ascii_case("default")).then_some(value.as_str());
                    opt::set_live(&upper, value)?;
                    self.game.opt_changed();
                    self.state.say(Kind::Reply, format!("[opt] {upper} = {}", value.unwrap_or("(as started)")));
                    Ok(())
                } else if opt::NAMES.contains(&upper.as_str()) {
                    Err(format!("PRIMITIVE_OPT_{upper} needs a restart: set it in the environment (or primitive.env on a phone)"))
                } else {
                    Err(format!("there is no switch PRIMITIVE_OPT_{upper}"))
                }
            }
            _ => Err("usage: opt [<switch> [<value>|default]]".into()),
        }
    }
}

/// What the language's own words do, for `help <word>`.
fn word_help(word: &str) -> Option<&'static str> {
    Some(match word {
        "alias" => "alias <name> \"<commands>\" -- a new word; +name/-name are a held key's press and release",
        "unalias" => "unalias <name>",
        "bind" => "bind <key> \"<commands>\" -- on the key's press (a lone +alias: press and release); bind alone lists",
        "unbind" => "unbind <key>",
        "exec" => "exec <file> -- runs cfg/<file>.cfg; autoexec.cfg runs at start",
        "echo" => "echo <words> -- writes them to the page",
        "set" => "set $<name> <value> -- a variable; a setting's name sets the setting",
        "add" => "add $<name> <number>",
        "if" => "if <a> <==|!=|<|>|<=|>=> <b> \"<commands>\" [else \"<commands>\"]",
        "repeat" => "repeat <count> \"<commands>\" -- up to 1000",
        "wait" => "wait [<frames>|<seconds>s] -- the rest of the script, later",
        "vars" => "vars -- every variable",
        _ => return None,
    })
}

fn parse_on_off(word: &str) -> Result<bool, String> {
    match word.to_ascii_lowercase().as_str() {
        "on" | "1" | "true" | "yes" => Ok(true),
        "off" | "0" | "false" | "no" => Ok(false),
        _ => Err(format!("'{word}' is not on or off")),
    }
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
}

/// Runs `cfg/autoexec.cfg` if there is one: the first frame the console is
/// on, at start or the moment its row is switched on. A missing file is not
/// an error -- most players will never write one.
pub fn autoexec(console: &mut Console, cfg_dir: &std::path::Path) {
    if cfg_dir.join("autoexec.cfg").is_file() {
        console.run("exec autoexec", "autoexec");
    }
}

/// One frame of the console: the bench sampled, the printed lines taken in,
/// and every running script given its turn.
///
/// `dt` is the frame's own length, which `wait 2s` and `bench` are counted
/// in.
pub fn step(console: &mut Console, game: &mut dyn Game, dt: f32) {
    console.take_printed();
    if let Some(bench) = console.state.bench.as_mut() {
        if let Some(lines) = bench.sample(dt, game.stats().map(|s| &*s)) {
            console.state.bench = None;
            for line in lines {
                // **Printed, where the copy brings it back to the page**: a
                // bench is read off a log by whoever ran it unattended. Only
                // written to the page where nothing copies the output -- or
                // it would be there twice.
                if super::mirrored() {
                    println!("{line}");
                } else {
                    console.state.say(Kind::Reply, line);
                }
            }
        }
    }
    let fps = game.stats().and_then(|s| s.fps_now()).map(|f| format!("{f:.0}"));
    let settings_now = Some(game.settings().clone());
    let Console { machine, state, .. } = console;
    if !machine.busy() {
        return;
    }
    let mut host = Run { state, game, stop_requested: false, fps, settings_now };
    machine.step(&mut host, dt);
    if host.stop_requested {
        let stopped = machine.stop_all();
        console.state.say(Kind::Reply, format!("stopped {stopped} script(s)"));
    }
}
