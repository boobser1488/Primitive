//! Plugins and modding.
//!
//! A plugin is a folder under `plugins/` containing a `plugin.toml`
//! (metadata) and a `main.rhai` (script). Scripts are [Rhai], a small
//! embedded language: no build step, no native code, and no way for a
//! plugin to reach outside the API the server hands it.
//!
//! ```text
//! plugins/
//!   welcome/
//!     plugin.toml
//!     main.rhai
//! ```
//!
//! ## Why scripts and not native plugins
//!
//! A native plugin (a `.dll`/`.so` loaded at runtime) has to be compiled
//! against the exact compiler and dependency versions the server was
//! built with, and any mistake in one takes the whole server down with
//! it. For a server people will actually drop files into, a script is
//! the right trade: slower per call, but a broken plugin is a log line
//! rather than a crash, and a plugin that runs away is stopped by the
//! operation limit rather than hanging the tick loop.
//!
//! ## Hooks
//!
//! A script defines any subset of these functions:
//!
//! | function | called when | returning `false` |
//! |---|---|---|
//! | `on_load()` | server start | -- |
//! | `on_join(player)` | a player connects | -- |
//! | `on_leave(player)` | a player disconnects | -- |
//! | `on_chat(player, text)` | a player chats | cancels the message |
//! | `on_block_place(player, x, y, z, block)` | before a placement | cancels it |
//! | `on_block_break(player, x, y, z)` | before a break | cancels it |
//! | `on_command(player, command, args)` | unknown `/command` | -- |
//! | `on_death(player, cause)` | a player's health hits zero | -- |
//! | `on_tick(tick)` | every server tick | -- |
//! | `on_join_unverified(player, name)` | somebody is at the door (`net::gate`) | -- |
//! | `on_form_submit(player, form, button, values)` | a window was sent | -- |
//! | `on_form_closed(player, form)` | a window was closed unsent | -- |
//!
//! A plugin that defines `on_join_unverified` shuts the door by being
//! there: see `register_door_api` for the functions it lets players in with.
//!
//! The cancellable hooks are why this runs *inside* the block-edit path
//! rather than watching from the side: a protection plugin has to be
//! able to say no before the world changes, not undo it afterwards.
//!
//! ## What a script can do
//!
//! `broadcast`, `tell`, `log`, `set_block`, `get_block`, `block_name`,
//! `player_position`, `player_names`, `time_of_day`, `set_time`, `kick`,
//! plus per-plugin persistent `store`/`fetch`. No file, network or
//! process access is registered, so a plugin cannot touch anything the
//! server didn't hand it.
//!
//! ## Compiling without plugins
//!
//! The whole subsystem sits behind the `plugins` cargo feature, which is
//! on by default for the standalone server. Turning it off drops the
//! scripting engine entirely and leaves a `PluginHost` that loads
//! nothing and vetoes nothing.
//!
//! That exists for singleplayer. The client embeds this crate to run a
//! local server in-process, and a singleplayer world has no operator to
//! install plugins for, no one to protect the player's builds from, and
//! no reason to carry a scripting language in the game binary. The rest
//! of the server is written against `plugins::Value` rather than against
//! Rhai's own types, so nothing outside this module changes shape when
//! the feature is off.
//!
//! [Rhai]: https://rhai.rs

use std::collections::HashMap;
#[cfg(feature = "plugins")]
use std::path::PathBuf;
use std::path::Path;
#[cfg(feature = "plugins")]
use std::sync::{Arc, Mutex};

#[cfg(feature = "plugins")]
use rhai::{Dynamic, Engine, Map, Scope, AST};
#[cfg(feature = "plugins")]
use serde::Deserialize;

use primitive_shared::protocol::PlayerId;
// `Effect` and `HostView` are part of the API in both builds, so the
// types they mention have to be imported in both. Everything else here
// is only reachable from the scripting engine.
use primitive_shared::types::BlockId;
#[cfg(feature = "plugins")]
use primitive_shared::types::{
    block_name, is_collidable, is_known_block, ALL_BLOCK_IDS, CHUNK_SIZE_Y,
};

/// One argument to a hook.
///
/// The server passes these instead of Rhai's `Dynamic` so that the call
/// sites -- which are scattered through the connection and tick paths --
/// don't have to exist in two versions depending on a cargo feature, and
/// don't drag a scripting engine into their signatures.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i64),
    Text(String),
    List(Vec<Value>),
    // What a window's answer carries, besides text and numbers.
    Bool(bool),
    Float(f64),
    /// Nothing: a paragraph's or a button's place in an answer.
    Unit,
    /// What was typed into a password box. Reaches a script as a `Secret`,
    /// which prints as `***` however it is printed -- see [`Secret`].
    Secret(String),
}

/// A password, as a script holds it.
///
/// **A type of its own, so a script cannot write it down by accident.** A
/// login plugin is exactly the script that will be debugged by printing
/// what came back from its window -- `log("" + values)` -- and with a plain
/// string in that list every player's password would land in the server's
/// log, which is the file an operator pastes into a chat when asking for
/// help. A `Secret` prints as `***` in a string, in an array, in a debug
/// print. What a script *can* do with one is what a login needs: hand it to
/// `set_player_password` or `check_player_password`, compare two of them
/// ("type it again"), and ask how long it is.
///
/// Rejected: masking the log afterwards, by looking for the password in
/// every line a plugin writes. It works until the plugin writes the
/// password reversed, or a character at a time, or into `tell` instead.
#[derive(Clone)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("***")
    }
}

impl std::fmt::Display for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("***")
    }
}

impl Value {
    pub fn int(n: impl Into<i64>) -> Self {
        Value::Int(n.into())
    }
    pub fn text(s: impl Into<String>) -> Self {
        Value::Text(s.into())
    }
}

/// Converts a hook argument for the scripting engine.
///
/// Deliberately a free function rather than a `From<Value> for Dynamic`
/// impl. Rhai has an *inherent* `Dynamic::from<T: Variant>`, which wins
/// name resolution over any `From` impl -- so `Dynamic::from(value)`
/// would silently box the `Value` itself as an opaque foreign type, and
/// scripts would see arguments they cannot read or compare. The failure
/// is invisible at compile time and shows up as every hook quietly
/// misbehaving.
#[cfg(feature = "plugins")]
fn to_dynamic(value: Value) -> Dynamic {
    match value {
        Value::Int(n) => Dynamic::from(n),
        Value::Text(s) => Dynamic::from(s),
        Value::List(items) => {
            Dynamic::from(items.into_iter().map(to_dynamic).collect::<rhai::Array>())
        }
        Value::Bool(b) => Dynamic::from(b),
        Value::Float(f) => Dynamic::from(f),
        Value::Unit => Dynamic::UNIT,
        Value::Secret(s) => Dynamic::from(Secret(s)),
    }
}

/// Cap on Rhai operations per hook call. A plugin with an accidental
/// infinite loop gets aborted instead of freezing the server.
#[cfg(feature = "plugins")]
const MAX_OPERATIONS: u64 = 200_000;
/// Plugins whose hooks keep failing get disabled rather than spamming
/// the log forever.
#[cfg(feature = "plugins")]
const MAX_ERRORS: u32 = 10;

#[cfg(feature = "plugins")]
#[derive(Debug, Deserialize)]
struct PluginManifest {
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    author: String,
    /// Script filename relative to the plugin folder.
    #[serde(default = "default_script")]
    script: String,
    #[serde(default = "default_true")]
    enabled: bool,
}

#[cfg(feature = "plugins")]
fn default_script() -> String {
    "main.rhai".to_string()
}
#[cfg(feature = "plugins")]
fn default_true() -> bool {
    true
}

/// Everything a script may ask the server to do, as data. The host
/// applies these after the script returns, so a plugin can't re-enter
/// the server mid-hook and deadlock it.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Broadcast(String),
    Tell { player: PlayerId, text: String },
    SetBlock { x: i32, y: i32, z: i32, block: BlockId },
    Kick { player: PlayerId, reason: String },
    SetTime(f32),
    Log { plugin: String, text: String },
    /// Move a player. The server sends it as a position correction, the
    /// same message the anti-cheat uses, so the client obeys it without
    /// needing to know a plugin was involved.
    Teleport { player: PlayerId, x: f32, y: f32, z: f32 },
    /// Turn a block into a falling entity, wherever it is.
    SpawnFallingBlock { x: i32, y: i32, z: i32, block: BlockId },
    /// Open a window on a player's screen -- in the world or at the door.
    /// Already checked against `form::check` when the script asked; the
    /// rate is checked when it is applied, against the player's own slot.
    OpenForm {
        player: PlayerId,
        id: String,
        title: String,
        elements: Vec<primitive_shared::form::FormElement>,
    },
    UpdateForm {
        player: PlayerId,
        id: String,
        elements: Vec<primitive_shared::form::FormElement>,
    },
    CloseForm { player: PlayerId, id: String },
    /// Let a player at the door into the world. See `net::gate`.
    MarkVerified { player: PlayerId },
    /// Too many wrong passwords: the core shows a player at the door out,
    /// with the wait in the reason. Raised by `check_player_password`
    /// itself, not by the script -- the count is the core's.
    ShutOut { player: PlayerId, wait_secs: u32 },
    /// Dress a player in one of the skins (`protocol::SKINS`). Everybody
    /// else sees it on the next snapshot.
    SetSkin { player: PlayerId, skin: u8 },
}

/// What a script's password functions reach: the table of passwords and
/// the door. Handed in with the snapshot rather than captured by the
/// engine, so a host built for a test can run scripts without either.
#[derive(Clone)]
pub struct AuthView {
    pub credentials: std::sync::Arc<crate::logic::credentials::Credentials>,
    pub gate: std::sync::Arc<crate::net::gate::Gate>,
}

/// Most blocks a single `fill` may write.
///
/// A plugin asking for a million-block region would hold the tick loop
/// for as long as it took, and the tick loop is where every player's
/// snapshot comes from. The cap turns "the server froze" into "the
/// plugin got a smaller box than it asked for and was told so".
pub const MAX_FILL_BLOCKS: usize = 4096;

/// A read-only snapshot of the world, passed to the script's queries so
/// they never block on live server locks.
#[derive(Default, Clone)]
pub struct HostView {
    pub time_of_day: f32,
    /// The world's seed and the current tick. Constant and near-constant
    /// respectively, but a plugin has no other way to reach either, and
    /// both are what you need to write anything deterministic.
    pub seed: u32,
    pub tick: u64,
    pub players: Vec<(PlayerId, String, (f32, f32, f32))>,
    /// Blocks the host pre-fetched for this call (the cells around an
    /// edit). A script asking for anything else gets `None`.
    pub blocks: HashMap<(i32, i32, i32), BlockId>,
    /// Who is at the door, not yet let in: by id and the name they gave.
    /// Not in `players`, so `player_names` and `player_count` go on
    /// meaning the people in the world.
    pub pending: Vec<(PlayerId, String)>,
    /// The passwords and the door, live. `None` in a test's host.
    pub auth: Option<AuthView>,
}

impl HostView {
    /// The name a player id answers to, in the world or at the door.
    pub fn name_of(&self, player: PlayerId) -> Option<(String, bool)> {
        if let Some((_, name)) = self.pending.iter().find(|(id, _)| *id == player) {
            return Some((name.clone(), true));
        }
        self.players
            .iter()
            .find(|(id, _, _)| *id == player)
            .map(|(_, name, _)| (name.clone(), false))
    }
}

/// Shared between the host and the script bindings for one hook call.
#[cfg(feature = "plugins")]
#[derive(Default)]
struct CallState {
    effects: Vec<Effect>,
    view: HostView,
    plugin: String,
}

/// The no-scripting build. Same surface, no behaviour: `load_dir`
/// explains itself once and `fire` is a pair of empty answers, so the
/// server's hook call sites are identical in both builds.
#[cfg(not(feature = "plugins"))]
#[derive(Default)]
pub struct PluginHost;

#[cfg(not(feature = "plugins"))]
impl PluginHost {
    pub fn new() -> Self {
        Self
    }

    pub fn active_count(&self) -> usize {
        0
    }

    pub fn load_dir(&mut self, _dir: &Path) -> Vec<String> {
        vec!["plugin support is not compiled into this build".to_string()]
    }

    pub fn fire(&mut self, _hook: &str, _args: Vec<Value>, _view: &HostView) -> (bool, Vec<Effect>) {
        (true, Vec::new())
    }

    /// Whether any running plugin answers this hook. Nothing does, here.
    pub fn handles(&self, _hook: &str) -> bool {
        false
    }

    /// One line per loaded plugin, for `/mods`. None, here.
    ///
    /// **The reason this exists in the no-scripting build at all**: the
    /// caller in `run_command` is one piece of code compiled into both,
    /// and a caller that walked `plugins()` -- a method whose return
    /// type is `&[Plugin]`, and `Plugin` does not exist without the
    /// feature -- could not be. Handing back rendered strings rather
    /// than the plugins themselves is what lets the two builds share the
    /// call site, which is the whole point of this type having "the same
    /// surface, no behaviour".
    pub fn describe(&self) -> Vec<String> {
        Vec::new()
    }

    /// The same list as columns rather than lines, for the extensions
    /// screen. Empty here, for the reason `describe` is.
    pub fn catalogue(&self) -> Vec<primitive_shared::protocol::ExtensionInfo> {
        Vec::new()
    }
}

#[cfg(feature = "plugins")]
pub struct Plugin {
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub path: PathBuf,
    ast: AST,
    /// Per-plugin key/value storage, persisted with the world.
    store: HashMap<String, String>,
    errors: u32,
    pub disabled: bool,
}

#[cfg(feature = "plugins")]
impl Plugin {
    /// Why this plugin is not running, in the server's own words, or
    /// empty when it is.
    ///
    /// Two different silences, and a screen that ran them together
    /// would be a screen an operator cannot debug from: a plugin
    /// switched off in its manifest is a decision somebody made, and one
    /// the host stopped calling is a plugin that threw ten times.
    pub fn trouble(&self) -> String {
        if self.errors >= MAX_ERRORS {
            format!("stopped after {} error(s)", self.errors)
        } else if self.disabled {
            "disabled".to_string()
        } else if self.errors > 0 {
            format!("{} error(s)", self.errors)
        } else {
            String::new()
        }
    }

    /// One line, for `/mods`.
    ///
    /// The same shape a native mod's line has, so an operator reading
    /// the list sees one list rather than two vocabularies -- see
    /// `commands::Command::Extensions`.
    pub fn describe(&self) -> String {
        format!(
            "{} {}{}{}{}{}",
            self.name,
            self.version,
            if self.disabled { " [disabled]" } else { "" },
            if self.errors > 0 {
                format!(" [{} error(s)]", self.errors)
            } else {
                String::new()
            },
            if self.description.is_empty() { "" } else { " -- " },
            self.description
        )
    }
}

#[cfg(feature = "plugins")]
pub struct PluginHost {
    engine: Engine,
    plugins: Vec<Plugin>,
    state: Arc<Mutex<CallState>>,
}

#[cfg(feature = "plugins")]
impl PluginHost {
    /// Builds the engine and registers the plugin API. No plugins are
    /// loaded yet -- call `load_dir`.
    pub fn new() -> Self {
        let state = Arc::new(Mutex::new(CallState::default()));
        let mut engine = Engine::new();
        engine.set_max_operations(MAX_OPERATIONS);
        // Depth limits keep a malformed script from blowing the stack
        // while parsing.
        engine.set_max_expr_depths(64, 64);

        register_api(&mut engine, Arc::clone(&state));

        Self {
            engine,
            plugins: Vec::new(),
            state,
        }
    }

    pub fn plugins(&self) -> &[Plugin] {
        &self.plugins
    }

    /// One line per loaded plugin, for `/mods`.
    ///
    /// Rendered here rather than by the caller so that the same call
    /// site compiles in the build without a scripting engine, where
    /// `Plugin` does not exist -- see the stub above.
    pub fn describe(&self) -> Vec<String> {
        self.plugins.iter().map(Plugin::describe).collect()
    }

    /// The same list as columns rather than as lines.
    ///
    /// Beside `describe` rather than replacing it: a console has no
    /// screen and a screen has no business parsing a console line. See
    /// `protocol::ExtensionList`.
    pub fn catalogue(&self) -> Vec<primitive_shared::protocol::ExtensionInfo> {
        use primitive_shared::protocol::{ExtensionInfo, ExtensionKind};
        self.plugins
            .iter()
            .map(|p| ExtensionInfo {
                kind: ExtensionKind::Script,
                name: p.name.clone(),
                version: p.version.clone(),
                description: p.description.clone(),
                // One author in a plugin manifest, a list on the wire.
                // An empty author is no authors rather than one whose
                // name is the empty string, which is a row with a blank
                // where a name should be.
                authors: if p.author.is_empty() {
                    Vec::new()
                } else {
                    vec![p.author.clone()]
                },
                enabled: !p.disabled,
                reason: p.trouble(),
                built_for: None,
                // A plugin manifest declares no settings: a script's
                // configuration is whatever the script reads out of its
                // own store. Empty rather than invented.
                settings: Vec::new(),
            })
            .collect()
    }

    pub fn active_count(&self) -> usize {
        self.plugins.iter().filter(|p| !p.disabled).count()
    }

    /// Whether any running plugin defines this hook.
    ///
    /// Asked of `on_join_unverified` to decide whether the door is shut:
    /// a plugin that will ask newcomers who they are is a server where
    /// nobody should get in before it has asked. See `net::gate`.
    pub fn handles(&self, hook: &str) -> bool {
        self.plugins
            .iter()
            .any(|p| !p.disabled && p.ast.iter_functions().any(|f| f.name == hook))
    }

    /// Loads every plugin folder under `dir`. A plugin that fails to
    /// parse is reported and skipped; one bad plugin must not stop the
    /// server or the other plugins from starting.
    pub fn load_dir(&mut self, dir: &Path) -> Vec<String> {
        let mut report = Vec::new();
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(_) => {
                report.push(format!("no plugin directory at {}", dir.display()));
                return report;
            }
        };

        let mut folders: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        folders.sort(); // deterministic load order

        for folder in folders {
            match self.load_one(&folder) {
                Ok(name) => report.push(format!("loaded plugin '{name}'")),
                Err(e) => report.push(format!("plugin at {} failed: {e}", folder.display())),
            }
        }
        report
    }

    fn load_one(&mut self, folder: &Path) -> Result<String, String> {
        let manifest_path = folder.join("plugin.toml");
        let text = std::fs::read_to_string(&manifest_path)
            .map_err(|e| format!("can't read {}: {e}", manifest_path.display()))?;
        let manifest: PluginManifest =
            toml::from_str(&text).map_err(|e| format!("invalid plugin.toml: {e}"))?;

        if !manifest.enabled {
            return Err(format!("'{}' is disabled in its manifest", manifest.name));
        }

        let script_path = folder.join(&manifest.script);
        let source = std::fs::read_to_string(&script_path)
            .map_err(|e| format!("can't read {}: {e}", script_path.display()))?;
        let ast = self
            .engine
            .compile(&source)
            .map_err(|e| format!("script error: {e}"))?;

        self.plugins.push(Plugin {
            name: manifest.name.clone(),
            version: manifest.version,
            description: manifest.description,
            author: manifest.author,
            path: folder.to_path_buf(),
            ast,
            store: HashMap::new(),
            errors: 0,
            disabled: false,
        });
        Ok(manifest.name)
    }

    /// Calls a hook on every plugin that defines it.
    ///
    /// Returns `(allowed, effects)`. `allowed` is false if *any* plugin
    /// returned `false` -- a veto from one plugin is enough, which is
    /// what makes protection plugins composable.
    pub fn fire(
        &mut self,
        hook: &str,
        args: Vec<Value>,
        view: &HostView,
    ) -> (bool, Vec<Effect>) {
        let mut allowed = true;
        let mut effects = Vec::new();
        let args: Vec<Dynamic> = args.into_iter().map(to_dynamic).collect();

        for index in 0..self.plugins.len() {
            if self.plugins[index].disabled {
                continue;
            }

            {
                let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                state.effects.clear();
                state.view = view.clone();
                state.plugin = self.plugins[index].name.clone();
            }

            // The plugin's store is exposed as a scope variable, then
            // read back out, so scripts can keep state between calls
            // without the host handing out a live reference.
            let mut scope = Scope::new();
            let mut store_map = Map::new();
            for (key, value) in &self.plugins[index].store {
                store_map.insert(key.into(), Dynamic::from(value.clone()));
            }
            scope.push("store", store_map);

            let ast = self.plugins[index].ast.clone();
            let result: Result<Dynamic, _> =
                self.engine
                    .call_fn(&mut scope, &ast, hook, args_tuple(args.clone()));

            match result {
                Ok(value) => {
                    if value.is::<bool>() && !value.as_bool().unwrap_or(true) {
                        allowed = false;
                    }
                }
                Err(e) => {
                    // A missing hook is the normal case, not an error:
                    // most plugins implement one or two.
                    let message = e.to_string();
                    if !message.contains("Function not found") {
                        self.plugins[index].errors += 1;
                        effects.push(Effect::Log {
                            plugin: self.plugins[index].name.clone(),
                            text: format!("{hook} failed: {message}"),
                        });
                        if self.plugins[index].errors >= MAX_ERRORS {
                            self.plugins[index].disabled = true;
                            effects.push(Effect::Log {
                                plugin: self.plugins[index].name.clone(),
                                text: "disabled after too many errors".to_string(),
                            });
                        }
                    }
                }
            }

            // Persist whatever the script left in `store`.
            if let Some(map) = scope.get_value::<Map>("store") {
                let plugin = &mut self.plugins[index];
                plugin.store.clear();
                for (key, value) in map {
                    plugin.store.insert(key.to_string(), value.to_string());
                }
            }

            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            effects.append(&mut state.effects);
        }

        (allowed, effects)
    }
}

#[cfg(feature = "plugins")]
impl Default for PluginHost {
    fn default() -> Self {
        Self::new()
    }
}

/// Rhai's `call_fn` wants a tuple; this adapts a runtime-length vector
/// to the arities the hooks actually use.
#[cfg(feature = "plugins")]
fn args_tuple(args: Vec<Dynamic>) -> impl rhai::FuncArgs {
    struct Args(Vec<Dynamic>);
    impl rhai::FuncArgs for Args {
        fn parse<C: Extend<Dynamic>>(self, container: &mut C) {
            container.extend(self.0);
        }
    }
    Args(args)
}

#[cfg(feature = "plugins")]
fn register_api(engine: &mut Engine, state: Arc<Mutex<CallState>>) {
    // --- actions ---
    let s = Arc::clone(&state);
    engine.register_fn("broadcast", move |text: &str| {
        s.lock()
            .unwrap_or_else(|e| e.into_inner())
            .effects
            .push(Effect::Broadcast(text.to_string()));
    });

    let s = Arc::clone(&state);
    engine.register_fn("tell", move |player: i64, text: &str| {
        s.lock()
            .unwrap_or_else(|e| e.into_inner())
            .effects
            .push(Effect::Tell {
                player: player as PlayerId,
                text: text.to_string(),
            });
    });

    let s = Arc::clone(&state);
    engine.register_fn("log", move |text: &str| {
        let mut guard = s.lock().unwrap_or_else(|e| e.into_inner());
        let plugin = guard.plugin.clone();
        guard.effects.push(Effect::Log {
            plugin,
            text: text.to_string(),
        });
    });

    let s = Arc::clone(&state);
    engine.register_fn("set_block", move |x: i64, y: i64, z: i64, block: i64| {
        // Validate here rather than trusting the script: an unknown id
        // would otherwise reach the world and render as a placeholder
        // for every client.
        let block = block as BlockId;
        if !is_known_block(block) {
            return;
        }
        s.lock()
            .unwrap_or_else(|e| e.into_inner())
            .effects
            .push(Effect::SetBlock {
                x: x as i32,
                y: y as i32,
                z: z as i32,
                block,
            });
    });

    let s = Arc::clone(&state);
    engine.register_fn("kick", move |player: i64, reason: &str| {
        s.lock()
            .unwrap_or_else(|e| e.into_inner())
            .effects
            .push(Effect::Kick {
                player: player as PlayerId,
                reason: reason.to_string(),
            });
    });

    // **The skin is the server's to give** (`protocol::default_skin`), so
    // a server that wants teams, ranks or a costume for the host says so
    // here. Taken round the skins there are: a script asking for skin 9 on
    // a server with eight gets the second, not an error mid-join.
    let s = Arc::clone(&state);
    engine.register_fn("set_skin", move |player: i64, skin: i64| {
        let skins = i64::from(primitive_shared::protocol::SKINS);
        s.lock()
            .unwrap_or_else(|e| e.into_inner())
            .effects
            .push(Effect::SetSkin {
                player: player as PlayerId,
                skin: skin.rem_euclid(skins) as u8,
            });
    });

    let s = Arc::clone(&state);
    engine.register_fn("set_time", move |t: f64| {
        s.lock()
            .unwrap_or_else(|e| e.into_inner())
            .effects
            .push(Effect::SetTime(t as f32));
    });

    // --- queries ---
    let s = Arc::clone(&state);
    engine.register_fn("time_of_day", move || -> f64 {
        s.lock().unwrap_or_else(|e| e.into_inner()).view.time_of_day as f64
    });

    let s = Arc::clone(&state);
    engine.register_fn("player_names", move || -> rhai::Array {
        s.lock()
            .unwrap_or_else(|e| e.into_inner())
            .view
            .players
            .iter()
            .map(|(_, name, _)| Dynamic::from(name.clone()))
            .collect()
    });

    let s = Arc::clone(&state);
    engine.register_fn("player_count", move || -> i64 {
        s.lock().unwrap_or_else(|e| e.into_inner()).view.players.len() as i64
    });

    let s = Arc::clone(&state);
    engine.register_fn("player_position", move |player: i64| -> rhai::Array {
        let guard = s.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .view
            .players
            .iter()
            .find(|(id, _, _)| *id == player as PlayerId)
            .map(|(_, _, (x, y, z))| {
                vec![
                    Dynamic::from(*x as f64),
                    Dynamic::from(*y as f64),
                    Dynamic::from(*z as f64),
                ]
            })
            .unwrap_or_default()
    });

    let s = Arc::clone(&state);
    engine.register_fn("get_block", move |x: i64, y: i64, z: i64| -> i64 {
        s.lock()
            .unwrap_or_else(|e| e.into_inner())
            .view
            .blocks
            .get(&(x as i32, y as i32, z as i32))
            .copied()
            .map(|id| id as i64)
            .unwrap_or(-1) // -1 = "not available to this hook"
    });

    engine.register_fn("block_name", |id: i64| -> String {
        block_name(id as BlockId).to_string()
    });

    // --- the extended surface ---

    let s = Arc::clone(&state);
    engine.register_fn(
        "teleport",
        move |player: i64, x: f64, y: f64, z: f64| {
            s.lock()
                .unwrap_or_else(|e| e.into_inner())
                .effects
                .push(Effect::Teleport {
                    player: player as PlayerId,
                    x: x as f32,
                    y: y as f32,
                    z: z as f32,
                });
        },
    );

    // Fills a box, inclusive of both corners.
    //
    // A loop of `set_block` in the script would be the obvious
    // alternative and is not usable: the engine's operation limit stops
    // a script long before it has placed a wall. Doing it in one call
    // means the *host* bounds the work, which is where the bound
    // belongs.
    let s = Arc::clone(&state);
    engine.register_fn(
        "fill",
        move |x0: i64, y0: i64, z0: i64, x1: i64, y1: i64, z1: i64, block: i64| -> i64 {
            let block = block as BlockId;
            if !is_known_block(block) {
                return 0;
            }
            let (lo_x, hi_x) = (x0.min(x1), x0.max(x1));
            let (lo_y, hi_y) = (y0.min(y1).max(0), y0.max(y1).min(CHUNK_SIZE_Y as i64 - 1));
            let (lo_z, hi_z) = (z0.min(z1), z0.max(z1));
            if lo_y > hi_y {
                return 0;
            }

            let mut guard = s.lock().unwrap_or_else(|e| e.into_inner());
            let mut written = 0usize;
            'outer: for y in lo_y..=hi_y {
                for z in lo_z..=hi_z {
                    for x in lo_x..=hi_x {
                        if written >= MAX_FILL_BLOCKS {
                            break 'outer;
                        }
                        guard.effects.push(Effect::SetBlock {
                            x: x as i32,
                            y: y as i32,
                            z: z as i32,
                            block,
                        });
                        written += 1;
                    }
                }
            }
            // Returns what it actually did, so a script can notice it
            // was truncated instead of assuming the wall is there.
            written as i64
        },
    );

    let s = Arc::clone(&state);
    engine.register_fn(
        "spawn_falling_block",
        move |x: i64, y: i64, z: i64, block: i64| {
            let block = block as BlockId;
            if !is_known_block(block) {
                return;
            }
            s.lock()
                .unwrap_or_else(|e| e.into_inner())
                .effects
                .push(Effect::SpawnFallingBlock {
                    x: x as i32,
                    y: y as i32,
                    z: z as i32,
                    block,
                });
        },
    );

    let s = Arc::clone(&state);
    engine.register_fn("world_seed", move || -> i64 {
        s.lock().unwrap_or_else(|e| e.into_inner()).view.seed as i64
    });

    let s = Arc::clone(&state);
    engine.register_fn("tick", move || -> i64 {
        s.lock().unwrap_or_else(|e| e.into_inner()).view.tick as i64
    });

    let s = Arc::clone(&state);
    engine.register_fn("player_id", move |name: &str| -> i64 {
        // -1 rather than 0: 0 is not a valid player id, but a script
        // that forgets to check would silently address player 0.
        s.lock()
            .unwrap_or_else(|e| e.into_inner())
            .view
            .players
            .iter()
            .find(|(_, username, _)| username.eq_ignore_ascii_case(name))
            .map(|(id, _, _)| *id as i64)
            .unwrap_or(-1)
    });

    // The inverse of `block_name`, so scripts can say what they mean
    // instead of carrying a table of magic numbers that changes
    // whenever a block is added.
    engine.register_fn("block_id", |name: &str| -> i64 {
        ALL_BLOCK_IDS
            .iter()
            .find(|(_, known)| known.eq_ignore_ascii_case(name))
            .map(|(id, _)| *id as i64)
            .unwrap_or(-1)
    });

    engine.register_fn("is_solid", |id: i64| -> bool {
        is_collidable(id as BlockId)
    });

    engine.register_fn("is_air", |id: i64| -> bool {
        (id as BlockId) == primitive_shared::types::BLOCK_AIR
    });

    register_door_api(engine, state);
}

/// A window's elements, from the maps a script writes them as.
///
/// One key names the kind and carries the label, so a window reads in a
/// script the way it will look:
///
/// ```rhai
/// [ #{ text: "Welcome back." }, #{ password: "Password" }, #{ button: "Enter" } ]
/// ```
#[cfg(feature = "plugins")]
fn elements_from(array: rhai::Array) -> Result<Vec<primitive_shared::form::FormElement>, String> {
    use primitive_shared::form::{FormElement, InputKind};
    let text_of = |map: &Map, key: &str| -> Option<String> {
        map.get(key).and_then(|v| v.clone().into_string().ok())
    };
    let number_of = |map: &Map, key: &str| -> Option<f32> {
        map.get(key).and_then(|v| {
            v.as_float()
                .map(|f| f as f32)
                .or_else(|_| v.as_int().map(|i| i as f32))
                .ok()
        })
    };
    let mut elements = Vec::new();
    for (index, item) in array.into_iter().enumerate() {
        let Some(map) = item.try_cast::<Map>() else {
            return Err(format!("element {index} is not a map like #{{ button: \"OK\" }}"));
        };
        let input = |kind: InputKind, key: &str| -> Option<FormElement> {
            let label = text_of(&map, key)?;
            let max = map
                .get("max")
                .and_then(|v| v.as_int().ok())
                .unwrap_or(64)
                .clamp(1, primitive_shared::form::MAX_INPUT_CHARS as i64) as u16;
            Some(FormElement::Input {
                label,
                kind,
                value: text_of(&map, "value").unwrap_or_default(),
                max_chars: max,
            })
        };
        let element = if let Some(text) = text_of(&map, "text") {
            FormElement::Text(text)
        } else if let Some(element) = input(InputKind::Secret, "password") {
            element
        } else if let Some(element) = input(InputKind::Number, "number") {
            element
        } else if let Some(element) = input(InputKind::Plain, "input") {
            element
        } else if let Some(label) = text_of(&map, "button") {
            FormElement::Button { label }
        } else if let Some(label) = text_of(&map, "checkbox") {
            FormElement::Checkbox {
                label,
                checked: map.get("checked").and_then(|v| v.as_bool().ok()).unwrap_or(false),
            }
        } else if let Some(label) = text_of(&map, "slider") {
            let min = number_of(&map, "min").unwrap_or(0.0);
            let max = number_of(&map, "max").unwrap_or(1.0);
            FormElement::Slider {
                label,
                min,
                max,
                step: number_of(&map, "step").unwrap_or((max - min) / 10.0),
                value: number_of(&map, "value").unwrap_or(min),
            }
        } else if let Some(label) = text_of(&map, "dropdown") {
            let options = map
                .get("options")
                .and_then(|v| v.clone().try_cast::<rhai::Array>())
                .unwrap_or_default()
                .into_iter()
                .map(|o| o.to_string())
                .collect();
            FormElement::Dropdown {
                label,
                options,
                selected: map.get("selected").and_then(|v| v.as_int().ok()).unwrap_or(0).max(0) as u16,
            }
        } else {
            return Err(format!(
                "element {index} names no kind: text, input, number, password, button, checkbox, \
                 slider or dropdown"
            ));
        };
        elements.push(element);
    }
    Ok(elements)
}

/// The window and the door: what a login plugin is made of.
///
/// Two kinds of function here, and the split is deliberate. **Windows and
/// letting somebody in are effects** -- data, applied after the script
/// returns, like every other action. **Passwords are answered on the
/// spot**, because a script that asks "is this the password" needs the
/// answer to decide what to do next, in the same call. They are answered
/// by the core's own table (`credentials`), so the plugin never holds a
/// hash and never decides how one is made.
#[cfg(feature = "plugins")]
fn register_door_api(engine: &mut Engine, state: Arc<Mutex<CallState>>) {
    engine
        .register_type_with_name::<Secret>("Secret")
        .register_fn("to_string", |_: &mut Secret| "***".to_string())
        .register_fn("to_debug", |_: &mut Secret| "***".to_string())
        .register_fn("len", |s: &mut Secret| s.0.chars().count() as i64)
        .register_fn("is_empty", |s: &mut Secret| s.0.is_empty())
        .register_fn("==", |a: Secret, b: Secret| a.0 == b.0)
        .register_fn("!=", |a: Secret, b: Secret| a.0 != b.0);

    let s = Arc::clone(&state);
    engine.register_fn(
        "open_form",
        move |player: i64, id: &str, title: &str, elements: rhai::Array| -> bool {
            let mut guard = s.lock().unwrap_or_else(|e| e.into_inner());
            let checked = elements_from(elements).and_then(|elements| {
                primitive_shared::form::check(id, title, &elements)
                    .map(|()| elements)
                    .map_err(|e| e.to_string())
            });
            match checked {
                Ok(elements) => {
                    guard.effects.push(Effect::OpenForm {
                        player: player as PlayerId,
                        id: id.to_string(),
                        title: title.to_string(),
                        elements,
                    });
                    true
                }
                Err(problem) => {
                    let plugin = guard.plugin.clone();
                    guard.effects.push(Effect::Log {
                        plugin,
                        text: format!("open_form({id:?}) refused: {problem}"),
                    });
                    false
                }
            }
        },
    );

    let s = Arc::clone(&state);
    engine.register_fn(
        "update_form",
        move |player: i64, id: &str, elements: rhai::Array| -> bool {
            let mut guard = s.lock().unwrap_or_else(|e| e.into_inner());
            let checked = elements_from(elements).and_then(|elements| {
                primitive_shared::form::check(id, "-", &elements)
                    .map(|()| elements)
                    .map_err(|e| e.to_string())
            });
            match checked {
                Ok(elements) => {
                    guard.effects.push(Effect::UpdateForm {
                        player: player as PlayerId,
                        id: id.to_string(),
                        elements,
                    });
                    true
                }
                Err(problem) => {
                    let plugin = guard.plugin.clone();
                    guard.effects.push(Effect::Log {
                        plugin,
                        text: format!("update_form({id:?}) refused: {problem}"),
                    });
                    false
                }
            }
        },
    );

    let s = Arc::clone(&state);
    engine.register_fn("close_form", move |player: i64, id: &str| {
        s.lock()
            .unwrap_or_else(|e| e.into_inner())
            .effects
            .push(Effect::CloseForm {
                player: player as PlayerId,
                id: id.to_string(),
            });
    });

    let s = Arc::clone(&state);
    engine.register_fn("mark_verified", move |player: i64| {
        s.lock()
            .unwrap_or_else(|e| e.into_inner())
            .effects
            .push(Effect::MarkVerified { player: player as PlayerId });
    });

    // Who `player` is and the live table, read out of the snapshot and the
    // lock let go before anything slow happens.
    fn lookup(state: &Arc<Mutex<CallState>>, player: i64) -> Option<(String, bool, AuthView)> {
        let guard = state.lock().unwrap_or_else(|e| e.into_inner());
        let auth = guard.view.auth.clone()?;
        let (name, at_door) = guard.view.name_of(player as PlayerId)?;
        Some((name, at_door, auth))
    }
    fn log(state: &Arc<Mutex<CallState>>, text: String) {
        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
        let plugin = guard.plugin.clone();
        guard.effects.push(Effect::Log { plugin, text });
    }

    let s = Arc::clone(&state);
    engine.register_fn("has_player_password", move |player: i64| -> bool {
        lookup(&s, player).is_some_and(|(name, _, auth)| auth.credentials.has_password(&name))
    });

    // **Somebody at the door may not overwrite a password that is
    // already there.** The plugin decides when to offer "choose a
    // password", and the one that ships offers it only when there is
    // none -- but a plugin with that check backwards would let anybody
    // who typed a name set a new password on it and walk in. The core
    // refuses it whatever the plugin does; changing a password is for
    // somebody already let in.
    let set_password = {
        let s = Arc::clone(&state);
        move |player: i64, password: &str| -> bool {
            let Some((name, at_door, auth)) = lookup(&s, player) else {
                return false;
            };
            if at_door && auth.credentials.has_password(&name) {
                log(&s, format!("set_player_password refused for {name}: they have one and are not let in yet"));
                return false;
            }
            match auth.credentials.set_password(&name, password) {
                Ok(()) => {
                    // Setting it is as good as having typed it: the device
                    // that chose a password is the device that knows it.
                    if at_door {
                        auth.gate.password_was_right(player as PlayerId);
                    }
                    true
                }
                Err(problem) => {
                    log(&s, format!("set_player_password for {name}: {problem}"));
                    false
                }
            }
        }
    };
    let set_secret = set_password.clone();
    engine.register_fn("set_player_password", move |player: i64, password: Secret| -> bool {
        set_secret(player, &password.0)
    });
    engine.register_fn("set_player_password", move |player: i64, password: &str| -> bool {
        set_password(player, password)
    });

    let check_password = {
        let s = Arc::clone(&state);
        move |player: i64, password: &str| -> bool {
            use crate::logic::credentials::Check;
            let Some((name, at_door, auth)) = lookup(&s, player) else {
                return false;
            };
            match auth.credentials.check_password(&name, password) {
                Check::Right => {
                    if at_door {
                        auth.gate.password_was_right(player as PlayerId);
                    }
                    true
                }
                Check::Wrong | Check::NoPassword => false,
                Check::Shut(wait_secs) => {
                    s.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .effects
                        .push(Effect::ShutOut { player: player as PlayerId, wait_secs });
                    false
                }
            }
        }
    };
    let check_secret = check_password.clone();
    engine.register_fn("check_player_password", move |player: i64, password: Secret| -> bool {
        check_secret(player, &password.0)
    });
    engine.register_fn("check_player_password", move |player: i64, password: &str| -> bool {
        check_password(player, password)
    });

    let s = Arc::clone(&state);
    engine.register_fn("forget_devices", move |player: i64| -> i64 {
        lookup(&s, player).map_or(0, |(name, _, auth)| auth.credentials.forget_devices(&name) as i64)
    });

    let s = Arc::clone(&state);
    engine.register_fn("device_count", move |player: i64| -> i64 {
        lookup(&s, player).map_or(0, |(name, _, auth)| auth.credentials.device_count(&name) as i64)
    });

    let s = Arc::clone(&state);
    engine.register_fn("is_verified", move |player: i64| -> bool {
        lookup(&s, player).is_some_and(|(_, at_door, _)| !at_door)
    });
}

#[cfg(all(test, feature = "plugins"))]
mod extended_api_tests {
    use super::*;
    use crate::logic::plugins::tests::host_with;

    fn view() -> HostView {
        HostView {
            time_of_day: 0.5,
            seed: 4242,
            tick: 99,
            players: vec![(7, "Shamkhan".to_string(), (1.0, 2.0, 3.0))],
            blocks: HashMap::new(),
            ..HostView::default()
        }
    }

    #[test]
    fn a_plugin_can_move_a_player() {
        // The canonical plugin -- /home, /spawn, /warp -- was impossible
        // before this: a script could talk to a player but not move one.
        let (mut host, _dir) = host_with("fn on_tick(t) { teleport(7, 10.0, 40.0, -5.0); }");
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
        match effects.first() {
            Some(Effect::Teleport { player, x, y, z }) => {
                assert_eq!(*player, 7);
                assert_eq!((*x, *y, *z), (10.0, 40.0, -5.0));
            }
            other => panic!("expected a teleport, got {other:?}"),
        }
    }

    #[test]
    fn fill_writes_a_whole_box_in_one_call() {
        // A loop of set_block in the script hits the engine's operation
        // limit long before it has built a wall.
        let (mut host, _dir) =
            host_with("fn on_tick(t) { fill(0, 10, 0, 2, 10, 2, block_id(\"stone\")); }");
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
        assert_eq!(effects.len(), 9, "3x1x3 should be nine blocks");
        assert!(effects.iter().all(|e| matches!(e, Effect::SetBlock { .. })));
    }

    #[test]
    fn fill_is_bounded_so_a_script_cannot_stall_the_tick_loop() {
        // The tick loop is where every player's snapshot comes from.
        let (mut host, _dir) =
            host_with("fn on_tick(t) { fill(0, 0, 0, 999, 63, 999, 3); }");
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
        assert_eq!(effects.len(), MAX_FILL_BLOCKS);
    }

    #[test]
    fn fill_reports_how_much_it_actually_did() {
        // So a script can notice it was truncated rather than assume the
        // wall is there.
        let (mut host, _dir) = host_with(
            "fn on_tick(t) { let n = fill(0, 0, 0, 999, 63, 999, 3); log(\"\" + n); }",
        );
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
        let logged = effects.iter().find_map(|e| match e {
            Effect::Log { text, .. } => Some(text.clone()),
            _ => None,
        });
        assert_eq!(logged.as_deref(), Some(MAX_FILL_BLOCKS.to_string().as_str()));
    }

    #[test]
    fn fill_stays_inside_the_world_vertically() {
        let (mut host, _dir) =
            host_with("fn on_tick(t) { fill(0, -50, 0, 0, 500, 0, 3); }");
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
        // The world's own height, not the number it used to be: a fill
        // from -50 to 500 is clamped to the column, and the column was
        // sixty-four tall when this was written and is `CHUNK_SIZE_Y` now.
        let height = primitive_shared::types::CHUNK_SIZE_Y as i32;
        for effect in &effects {
            if let Effect::SetBlock { y, .. } = effect {
                assert!((0..height).contains(y), "wrote outside the world at y={y}");
            }
        }
        assert_eq!(effects.len(), height as usize);
    }

    #[test]
    fn fill_refuses_a_block_that_does_not_exist() {
        let (mut host, _dir) = host_with("fn on_tick(t) { fill(0, 0, 0, 4, 0, 4, 9999); }");
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
        assert!(effects.is_empty(), "an unknown block reached the world");
    }

    #[test]
    fn a_plugin_can_drop_a_block() {
        let (mut host, _dir) =
            host_with("fn on_tick(t) { spawn_falling_block(1, 50, 2, block_id(\"sand\")); }");
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
        assert!(matches!(
            effects.first(),
            Some(Effect::SpawnFallingBlock { .. })
        ));
    }

    #[test]
    fn names_and_ids_round_trip() {
        // So scripts can say what they mean instead of carrying a table
        // of magic numbers that changes whenever a block is added.
        let (mut host, _dir) = host_with(
            "fn on_tick(t) { log(block_name(block_id(\"cobblestone\"))); }",
        );
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
        let logged = effects.iter().find_map(|e| match e {
            Effect::Log { text, .. } => Some(text.clone()),
            _ => None,
        });
        assert_eq!(logged.as_deref(), Some("cobblestone"));
    }

    #[test]
    fn an_unknown_block_name_is_minus_one_rather_than_a_valid_block() {
        let (mut host, _dir) =
            // Not "cheese" any more: the game makes cheese now
            // (`types::BLOCK_CHEESE`), and the unknown name has to stay
            // unknown.
            host_with("fn on_tick(t) { log(\"\" + block_id(\"moon_cheese\")); }");
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
        let logged = effects.iter().find_map(|e| match e {
            Effect::Log { text, .. } => Some(text.clone()),
            _ => None,
        });
        assert_eq!(logged.as_deref(), Some("-1"));
    }

    #[test]
    fn a_plugin_can_look_a_player_up_by_name() {
        let (mut host, _dir) =
            host_with("fn on_tick(t) { log(\"\" + player_id(\"shamkhan\")); }");
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
        let logged = effects.iter().find_map(|e| match e {
            Effect::Log { text, .. } => Some(text.clone()),
            _ => None,
        });
        assert_eq!(logged.as_deref(), Some("7"), "name lookup should be case-insensitive");
    }

    #[test]
    fn an_absent_player_is_minus_one_not_zero() {
        // 0 is not a valid id, but a script that forgets to check would
        // silently address player 0 rather than nobody.
        let (mut host, _dir) =
            host_with("fn on_tick(t) { log(\"\" + player_id(\"nobody\")); }");
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
        let logged = effects.iter().find_map(|e| match e {
            Effect::Log { text, .. } => Some(text.clone()),
            _ => None,
        });
        assert_eq!(logged.as_deref(), Some("-1"));
    }

    #[test]
    fn the_world_seed_and_tick_are_reachable() {
        // A plugin has no other way to reach either, and both are what
        // you need to write anything deterministic.
        let (mut host, _dir) =
            host_with("fn on_tick(t) { log(\"\" + world_seed() + \"/\" + tick()); }");
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
        let logged = effects.iter().find_map(|e| match e {
            Effect::Log { text, .. } => Some(text.clone()),
            _ => None,
        });
        assert_eq!(logged.as_deref(), Some("4242/99"));
    }

    #[test]
    fn block_properties_are_visible_to_scripts() {
        let (mut host, _dir) = host_with(
            "fn on_tick(t) { log(\"\" + is_solid(block_id(\"stone\")) + \" \" + is_air(0)); }",
        );
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
        let logged = effects.iter().find_map(|e| match e {
            Effect::Log { text, .. } => Some(text.clone()),
            _ => None,
        });
        assert_eq!(logged.as_deref(), Some("true true"));
    }
}

#[cfg(all(test, feature = "plugins"))]
mod door_api_tests {
    use super::*;
    use crate::logic::credentials::Credentials;
    use crate::logic::plugins::tests::host_with;
    use crate::net::gate::Gate;
    use primitive_shared::form::{FormElement, InputKind};
    use primitive_shared::secure::{random_bytes, to_hex};
    use std::sync::atomic::Ordering;

    /// A password made up by this test and nowhere else.
    fn test_password() -> String {
        format!("pw-{}", to_hex(&random_bytes::<6>()))
    }

    struct Door {
        credentials: Arc<Credentials>,
        gate: Arc<Gate>,
        _waiting: Vec<tokio::sync::mpsc::UnboundedReceiver<crate::net::gate::Word>>,
    }

    impl Door {
        fn new() -> Self {
            Self {
                credentials: Arc::new(Credentials::in_memory()),
                gate: Arc::new(Gate::new()),
                _waiting: Vec::new(),
            }
        }

        /// Somebody arrives at the door as `name`, with id `id`.
        fn arrive(&mut self, id: PlayerId, name: &str) {
            let (_, heard) = self.gate.arrive(id, name.to_string(), "127.0.0.1:1".parse().unwrap());
            self._waiting.push(heard);
        }

        fn view(&self) -> HostView {
            HostView {
                pending: self.gate.names(),
                auth: Some(AuthView {
                    credentials: Arc::clone(&self.credentials),
                    gate: Arc::clone(&self.gate),
                }),
                ..HostView::default()
            }
        }
    }

    fn texts(effects: &[Effect]) -> Vec<String> {
        effects
            .iter()
            .filter_map(|e| match e {
                Effect::Log { text, .. } | Effect::Tell { text, .. } => Some(text.clone()),
                Effect::Broadcast(text) => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_password_from_a_window_prints_as_stars_however_a_script_prints_it() {
        // The login plugin is exactly the script somebody will debug by
        // printing what came back -- and the log is the file they paste
        // into a chat when asking for help.
        let (mut host, _dir) = host_with(
            r#"fn on_form_submit(p, f, b, v) {
                log("" + v);
                log("" + v[0]);
                log(`${v[0]}`);
                print(v[0]);
                debug(v);
                tell(p, "you typed " + v[0]);
                broadcast(`${v}`);
                log("" + v[0].len());
            }"#,
        );
        let secret = test_password();
        let (_, effects) = host.fire(
            "on_form_submit",
            vec![
                Value::Int(1),
                Value::Text("login".into()),
                Value::Int(1),
                Value::List(vec![Value::Secret(secret.clone()), Value::Unit]),
            ],
            &HostView::default(),
        );
        let written = texts(&effects);
        assert!(written.len() >= 5, "the script did not run: {effects:?}");
        for line in &written {
            assert!(!line.contains(&secret), "a password reached a line: {line}");
        }
        assert!(written.iter().any(|l| l.contains("***")), "{written:?}");
        assert!(written.contains(&secret.chars().count().to_string()), "its length is still askable");
    }

    #[test]
    fn two_secrets_compare_without_being_shown() {
        let (mut host, _dir) =
            host_with(r#"fn on_form_submit(p, f, b, v) { log("" + (v[0] == v[1]) + " " + (v[0] != v[2])); }"#);
        let a = test_password();
        let (_, effects) = host.fire(
            "on_form_submit",
            vec![
                Value::Int(1),
                Value::Text("x".into()),
                Value::Int(-1),
                Value::List(vec![
                    Value::Secret(a.clone()),
                    Value::Secret(a),
                    Value::Secret(test_password()),
                ]),
            ],
            &HostView::default(),
        );
        assert_eq!(texts(&effects), vec!["true true".to_string()]);
    }

    #[test]
    fn a_window_is_written_as_maps_and_arrives_as_elements() {
        let (mut host, _dir) = host_with(
            r#"fn on_tick(t) {
                open_form(7, "all", "Everything", [
                    #{ text: "Hello" },
                    #{ input: "Name", value: "Ivan", max: 20 },
                    #{ number: "Age" },
                    #{ password: "Password" },
                    #{ checkbox: "Rules read", checked: true },
                    #{ slider: "Volume", min: 0, max: 10, step: 1, value: 5 },
                    #{ dropdown: "Side", options: ["north", "south"], selected: 1 },
                    #{ button: "Send" },
                ]);
            }"#,
        );
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &HostView::default());
        let Some(Effect::OpenForm { player, id, elements, .. }) = effects.first() else {
            panic!("no window: {effects:?}");
        };
        assert_eq!((*player, id.as_str()), (7, "all"));
        assert_eq!(elements.len(), 8);
        assert!(matches!(&elements[1], FormElement::Input { kind: InputKind::Plain, value, max_chars: 20, .. } if value == "Ivan"));
        assert!(matches!(&elements[2], FormElement::Input { kind: InputKind::Number, .. }));
        assert!(matches!(&elements[3], FormElement::Input { kind: InputKind::Secret, .. }));
        assert!(matches!(&elements[4], FormElement::Checkbox { checked: true, .. }));
        assert!(matches!(&elements[5], FormElement::Slider { value, .. } if *value == 5.0));
        assert!(matches!(&elements[6], FormElement::Dropdown { selected: 1, options, .. } if options.len() == 2));
        assert!(matches!(&elements[7], FormElement::Button { .. }));
    }

    #[test]
    fn a_window_past_the_limits_is_refused_and_the_plugin_is_told_why() {
        let (mut host, _dir) = host_with(
            r#"fn on_tick(t) {
                let many = [];
                for i in 0..40 { many.push(#{ button: "b" + i }); }
                let opened = open_form(7, "big", "Too much", many);
                log("opened " + opened);
            }"#,
        );
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &HostView::default());
        assert!(!effects.iter().any(|e| matches!(e, Effect::OpenForm { .. })), "{effects:?}");
        let written = texts(&effects).join("\n");
        assert!(written.contains("refused") && written.contains("opened false"), "{written}");
    }

    #[test]
    fn somebody_at_the_door_cannot_overwrite_a_password_that_is_already_set() {
        // The plugin decides when to offer "choose a password"; a plugin
        // with that check backwards would otherwise let anybody who typed
        // a name set a new password on it and walk in.
        let mut door = Door::new();
        let owner = test_password();
        door.credentials.set_password("owner", &owner).unwrap();
        door.arrive(5, "owner");
        let (mut host, _dir) = host_with(r#"fn on_join_unverified(p, name) { log("" + set_player_password(p, "taken-over-1")); }"#);
        let (_, effects) = host.fire(
            "on_join_unverified",
            vec![Value::Int(5), Value::Text("owner".into())],
            &door.view(),
        );
        assert!(texts(&effects).iter().any(|l| l == "false"), "{effects:?}");
        assert_eq!(door.credentials.check_password("owner", &owner), crate::logic::credentials::Check::Right);
    }

    #[test]
    fn a_right_password_at_the_door_is_remembered_for_the_device_key() {
        let mut door = Door::new();
        let owner = test_password();
        door.credentials.set_password("owner", &owner).unwrap();
        door.arrive(5, "owner");
        let (mut host, _dir) =
            host_with(r#"fn on_form_submit(p, f, b, v) { if check_player_password(p, v[0]) { mark_verified(p); } }"#);
        let fire = |host: &mut PluginHost, typed: &str| {
            host.fire(
                "on_form_submit",
                vec![
                    Value::Int(5),
                    Value::Text("login".into()),
                    Value::Int(1),
                    Value::List(vec![Value::Secret(typed.to_string())]),
                ],
                &door.view(),
            )
            .1
        };
        let effects = fire(&mut host, "not it");
        assert!(!effects.iter().any(|e| matches!(e, Effect::MarkVerified { .. })));
        assert!(!door.gate.get(5).unwrap().password_ok.load(Ordering::Acquire));
        let effects = fire(&mut host, &owner);
        assert!(effects.iter().any(|e| matches!(e, Effect::MarkVerified { player: 5 })));
        assert!(door.gate.get(5).unwrap().password_ok.load(Ordering::Acquire));
    }

    #[test]
    fn a_guesser_is_shown_out_by_the_core_and_not_by_the_plugin() {
        let mut door = Door::new();
        door.credentials.set_password("owner", &test_password()).unwrap();
        door.arrive(5, "owner");
        // A plugin that would let them guess for ever.
        let (mut host, _dir) = host_with(r#"fn on_form_submit(p, f, b, v) { check_player_password(p, v[0]); }"#);
        let mut shut = false;
        for _ in 0..crate::logic::credentials::FREE_ATTEMPTS {
            let (_, effects) = host.fire(
                "on_form_submit",
                vec![
                    Value::Int(5),
                    Value::Text("login".into()),
                    Value::Int(1),
                    Value::List(vec![Value::Secret("guess".into())]),
                ],
                &door.view(),
            );
            shut |= effects.iter().any(|e| matches!(e, Effect::ShutOut { player: 5, .. }));
        }
        assert!(shut, "five wrong guesses and the core said nothing");
    }

    /// The plugin that ships, run against the core's own table.
    fn shipped_auth_plugin() -> (PluginHost, tempdir::TempDir) {
        let source = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../plugins/auth/main.rhai"),
        )
        .expect("plugins/auth/main.rhai");
        host_with(&source)
    }
    use crate::logic::plugins::tests::tempdir;

    fn opened(effects: &[Effect]) -> Option<(String, Vec<FormElement>)> {
        effects.iter().rev().find_map(|e| match e {
            Effect::OpenForm { id, elements, .. } => Some((id.clone(), elements.clone())),
            _ => None,
        })
    }

    fn answer(host: &mut PluginHost, door: &Door, player: PlayerId, form: &str, typed: &[&str]) -> Vec<Effect> {
        let mut values: Vec<Value> = vec![Value::Unit];
        values.extend(typed.iter().map(|t| Value::Secret(t.to_string())));
        values.push(Value::Unit);
        host.fire(
            "on_form_submit",
            vec![
                Value::Int(player as i64),
                Value::Text(form.into()),
                Value::Int(values.len() as i64 - 1),
                Value::List(values),
            ],
            &door.view(),
        )
        .1
    }

    #[test]
    fn the_login_plugin_asks_a_new_name_to_choose_and_a_known_one_to_type() {
        let mut door = Door::new();
        let (mut host, _dir) = shipped_auth_plugin();
        assert!(host.handles("on_join_unverified"), "the shipped plugin does not shut the door");

        // A first visit: choose, twice.
        door.arrive(1, "newcomer");
        let (_, effects) =
            host.fire("on_join_unverified", vec![Value::Int(1), Value::Text("newcomer".into())], &door.view());
        let (form, elements) = opened(&effects).expect("no window for a newcomer");
        assert_eq!(form, "auth_new");
        let secrets = elements
            .iter()
            .filter(|e| matches!(e, FormElement::Input { kind: InputKind::Secret, .. }))
            .count();
        assert_eq!(secrets, 2, "a new password is asked for twice");

        let chosen = test_password();
        let effects = answer(&mut host, &door, 1, "auth_new", &[&chosen, "something-else"]);
        assert_eq!(opened(&effects).map(|(f, _)| f).as_deref(), Some("auth_new"), "a mismatch was accepted");
        assert!(!door.credentials.has_password("newcomer"));
        let effects = answer(&mut host, &door, 1, "auth_new", &["abc", "abc"]);
        assert!(opened(&effects).is_some() && !door.credentials.has_password("newcomer"), "too short was accepted");
        let effects = answer(&mut host, &door, 1, "auth_new", &[&chosen, &chosen]);
        assert!(effects.iter().any(|e| matches!(e, Effect::MarkVerified { player: 1 })), "{effects:?}");
        assert!(door.credentials.has_password("newcomer"));
        door.gate.leave(1);

        // The next visit, from another device: type it.
        door.arrive(2, "newcomer");
        let (_, effects) =
            host.fire("on_join_unverified", vec![Value::Int(2), Value::Text("newcomer".into())], &door.view());
        assert_eq!(opened(&effects).map(|(f, _)| f).as_deref(), Some("auth_login"));
        let effects = answer(&mut host, &door, 2, "auth_login", &["wrong-one"]);
        assert!(!effects.iter().any(|e| matches!(e, Effect::MarkVerified { .. })));
        let effects = answer(&mut host, &door, 2, "auth_login", &[&chosen]);
        assert!(effects.iter().any(|e| matches!(e, Effect::MarkVerified { player: 2 })), "{effects:?}");
    }

    #[test]
    fn closing_the_login_window_is_leaving() {
        let mut door = Door::new();
        let (mut host, _dir) = shipped_auth_plugin();
        door.arrive(3, "shy");
        let (_, effects) = host.fire(
            "on_form_closed",
            vec![Value::Int(3), Value::Text("auth_new".into())],
            &door.view(),
        );
        assert!(effects.iter().any(|e| matches!(e, Effect::Kick { player: 3, .. })), "{effects:?}");
    }
}

#[cfg(all(test, feature = "plugins"))]
pub(crate) mod tests {
    use super::*;

    pub(super) fn host_with(script: &str) -> (PluginHost, tempdir::TempDir) {
        let dir = tempdir::TempDir::new();
        let folder = dir.path().join("test_plugin");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("plugin.toml"),
            "name = \"test\"\nversion = \"1.0\"\n",
        )
        .unwrap();
        std::fs::write(folder.join("main.rhai"), script).unwrap();

        let mut host = PluginHost::new();
        let report = host.load_dir(dir.path());
        assert!(
            report.iter().any(|line| line.contains("loaded")),
            "plugin failed to load: {report:?}"
        );
        (host, dir)
    }

    #[test]
    fn two_plugin_folders_made_at_the_same_moment_are_never_the_same_folder() {
        // The tests run on parallel threads, and every one of them asks
        // for a folder the moment it starts. Sixteen at once, released
        // together, is that moment made on purpose.
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(16));
        let makers: Vec<_> = (0..16)
            .map(|_| {
                let barrier = std::sync::Arc::clone(&barrier);
                std::thread::spawn(move || {
                    barrier.wait();
                    tempdir::TempDir::new()
                })
            })
            .collect();
        let dirs: Vec<tempdir::TempDir> =
            makers.into_iter().map(|maker| maker.join().unwrap()).collect();
        let mut paths: Vec<_> = dirs.iter().map(|dir| dir.path().to_path_buf()).collect();
        paths.sort();
        paths.dedup();
        assert_eq!(paths.len(), dirs.len(), "two tests were handed the same folder");
    }

    /// Minimal temp directory helper -- no dev-dependency needed for
    /// something this small.
    pub(crate) mod tempdir {
        use std::path::{Path, PathBuf};
        pub struct TempDir(PathBuf);
        impl TempDir {
            pub fn new() -> Self {
                // **A counter as well as the clock.** The name was the
                // process and the time, and the tests run on parallel
                // threads that all ask for a folder as they start: two in
                // the same tick were handed one folder, wrote their
                // scripts over each other's, and the first to finish
                // deleted it under the second. It showed up as
                // `fill_reports_how_much_it_actually_did` logging nothing
                // and its neighbour failing to find its own `main.rhai`.
                static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let base = std::env::temp_dir().join(format!(
                    "primitive-plugin-test-{}-{:?}-{}",
                    std::process::id(),
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_nanos(),
                    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                ));
                std::fs::create_dir_all(&base).unwrap();
                Self(base)
            }
            pub fn path(&self) -> &Path {
                &self.0
            }
        }
        impl Drop for TempDir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    #[test]
    fn a_plugin_can_broadcast_on_join() {
        let (mut host, _dir) = host_with(
            r#"fn on_join(player) { broadcast("welcome, player " + player); }"#,
        );
        let (allowed, effects) =
            host.fire("on_join", vec![Value::Int(7)], &HostView::default());
        assert!(allowed);
        assert_eq!(
            effects,
            vec![Effect::Broadcast("welcome, player 7".to_string())]
        );
    }

    #[test]
    fn returning_false_cancels_the_action() {
        // This is the whole point of the cancellable hooks: a protection
        // plugin must be able to refuse an edit before it happens.
        let (mut host, _dir) = host_with(
            r#"fn on_block_break(player, x, y, z) { if y < 5 { return false; } return true; }"#,
        );

        let deep = vec![
            Value::Int(1),
            Value::Int(0),
            Value::Int(3),
            Value::Int(0),
        ];
        let (allowed, _) = host.fire("on_block_break", deep, &HostView::default());
        assert!(!allowed, "the plugin should have vetoed this break");

        let shallow = vec![
            Value::Int(1),
            Value::Int(0),
            Value::Int(40),
            Value::Int(0),
        ];
        let (allowed, _) = host.fire("on_block_break", shallow, &HostView::default());
        assert!(allowed);
    }

    #[test]
    fn a_missing_hook_is_not_an_error() {
        let (mut host, _dir) = host_with(r#"fn on_join(player) { }"#);
        let (allowed, effects) = host.fire("on_tick", vec![Value::Int(1)], &HostView::default());
        assert!(allowed);
        assert!(effects.is_empty(), "got unexpected effects: {effects:?}");
    }

    #[test]
    fn a_runaway_script_is_stopped_rather_than_hanging_the_server() {
        let (mut host, _dir) = host_with(r#"fn on_tick(t) { let i = 0; while true { i += 1; } }"#);
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &HostView::default());
        assert!(
            effects.iter().any(|e| matches!(e, Effect::Log { text, .. } if text.contains("failed"))),
            "the operation limit should have aborted the loop: {effects:?}"
        );
    }

    #[test]
    fn a_persistently_broken_plugin_gets_disabled() {
        let (mut host, _dir) = host_with(r#"fn on_tick(t) { throw "boom"; }"#);
        for _ in 0..MAX_ERRORS {
            host.fire("on_tick", vec![Value::Int(1)], &HostView::default());
        }
        assert_eq!(host.active_count(), 0, "should have been disabled by now");

        // And it stops being called at all.
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &HostView::default());
        assert!(effects.is_empty());
    }

    #[test]
    fn scripts_cannot_place_unknown_blocks() {
        let (mut host, _dir) = host_with(r#"fn on_tick(t) { set_block(1, 2, 3, 9999); }"#);
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &HostView::default());
        assert!(
            effects.is_empty(),
            "an invalid block id must be rejected at the boundary: {effects:?}"
        );
    }

    #[test]
    fn a_plugin_keeps_state_between_calls() {
        let (mut host, _dir) = host_with(
            r#"
            fn on_tick(t) {
                let count = 0;
                if store.contains("count") { count = parse_int(store.count); }
                count += 1;
                store.count = "" + count;
                if count == 3 { broadcast("third tick"); }
            }
            "#,
        );
        for _ in 0..3 {
            let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &HostView::default());
            if !effects.is_empty() {
                assert_eq!(effects, vec![Effect::Broadcast("third tick".to_string())]);
                return;
            }
        }
        panic!("the store did not persist across calls");
    }

    #[test]
    fn a_plugin_can_read_the_world_snapshot() {
        let (mut host, _dir) = host_with(
            r#"fn on_tick(t) { broadcast("block is " + block_name(get_block(1, 2, 3))); }"#,
        );
        let mut view = HostView::default();
        view.blocks
            .insert((1, 2, 3), primitive_shared::types::BLOCK_STONE);
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view);
        assert_eq!(effects, vec![Effect::Broadcast("block is stone".to_string())]);
    }

    #[test]
    fn a_broken_plugin_does_not_stop_the_others_loading() {
        let dir = tempdir::TempDir::new();
        for (name, script) in [("aaa_broken", "fn on_join( {"), ("zzz_good", "fn on_join(p) { }")] {
            let folder = dir.path().join(name);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(
                folder.join("plugin.toml"),
                format!("name = \"{name}\"\n"),
            )
            .unwrap();
            std::fs::write(folder.join("main.rhai"), script).unwrap();
        }

        let mut host = PluginHost::new();
        let report = host.load_dir(dir.path());
        assert!(report.iter().any(|l| l.contains("failed")), "{report:?}");
        assert_eq!(host.active_count(), 1, "the good plugin should still load");
    }

    #[test]
    fn a_disabled_plugin_is_skipped() {
        let dir = tempdir::TempDir::new();
        let folder = dir.path().join("off");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("plugin.toml"),
            "name = \"off\"\nenabled = false\n",
        )
        .unwrap();
        std::fs::write(folder.join("main.rhai"), "fn on_join(p) { }").unwrap();

        let mut host = PluginHost::new();
        host.load_dir(dir.path());
        assert_eq!(host.active_count(), 0);
    }

    #[test]
    fn plugins_load_in_a_deterministic_order() {
        // Load order decides which plugin sees an event first, so it
        // must not depend on the filesystem's whim.
        let dir = tempdir::TempDir::new();
        for name in ["ccc", "aaa", "bbb"] {
            let folder = dir.path().join(name);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("plugin.toml"), format!("name = \"{name}\"\n")).unwrap();
            std::fs::write(folder.join("main.rhai"), "fn on_join(p) { }").unwrap();
        }
        let mut host = PluginHost::new();
        host.load_dir(dir.path());
        let names: Vec<&str> = host.plugins().iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["aaa", "bbb", "ccc"]);
    }
}
