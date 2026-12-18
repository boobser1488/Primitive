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
//! | `on_password(player, then, ok)` | a password errand is done (`PasswordJob`) | -- |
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
#[derive(Clone, PartialEq)]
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

/// The longest string a script may make, in bytes. See `PluginHost::new`.
#[cfg(feature = "plugins")]
const MAX_SCRIPT_STRING_BYTES: usize = 64 * 1024;
/// The most entries one array or map in a script may hold.
#[cfg(feature = "plugins")]
const MAX_SCRIPT_COLLECTION: usize = 4096;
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
    /// Check, set or change a player's password, and answer the plugin in
    /// `on_password(player, then, ok)`. See [`PasswordJob`].
    Password { player: PlayerId, job: PasswordJob, then: String },
}

/// What a script asked the core to do with a password.
///
/// **An errand, not a call**, and that is the whole reason this type
/// exists. `check_player_password` and `set_player_password` used to hash
/// right there in the script, and a script runs under the one lock all the
/// plugins share: every argon2 run -- tens of milliseconds, two of them for
/// a change of password -- was that long in which no block could break, no
/// chat line be said and nobody join, for every player on the server. A
/// player answering the change window as fast as it allows could keep the
/// whole server waiting on their hashes. Now the script hands the password
/// over and returns at once; the core hashes it after the lock is let go,
/// in the process-wide queue (`credentials::ARGON2_AT_ONCE`), and calls the
/// script back with the answer.
///
/// Rejected: **one lock per plugin.** It frees the other plugins but not
/// the login plugin's own hooks, and the login plugin answers every
/// command a player types.
#[derive(Debug, Clone, PartialEq)]
pub enum PasswordJob {
    Check(Secret),
    /// A first password at the door, or a new one for somebody in.
    Set(Secret),
    /// The old one checked, and only then the new one set: one errand, so
    /// the new password never has to be kept anywhere in the script while
    /// the old one is checked.
    Change { old: Secret, new: Secret },
}

/// The longest `then` a script may hand a password errand: a word to tell
/// its answers apart, not a place to keep things.
pub const MAX_THEN_CHARS: usize = 64;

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

    /// Nothing to reload, here; said rather than pretended.
    pub fn reload(&mut self, name: &str) -> Result<String, String> {
        Err(format!("there is no plugin '{name}': plugin support is not compiled into this build"))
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
        // **No running text as a script.** `eval` is the one door from a
        // string into code, and the strings a plugin handles are mostly a
        // player's: a chat line, a window's answer, a name. One plugin that
        // ever handed one to `eval` would run whatever a player typed, with
        // every function the host gave it. Nothing a plugin does needs it.
        engine.disable_symbol("eval");
        // **Sizes, not just steps.** The operation limit counts steps, and
        // doubling a string twenty-six times is twenty-six steps and sixty-
        // four megabytes; an array or a map grows the same way. A window's
        // longest text is three hundred characters and a stored value is a
        // line of state, so these are far past anything honest and far
        // short of anything that hurts.
        engine.set_max_string_size(MAX_SCRIPT_STRING_BYTES);
        engine.set_max_array_size(MAX_SCRIPT_COLLECTION);
        engine.set_max_map_size(MAX_SCRIPT_COLLECTION);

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

    /// **One plugin's script, compiled again from its file**, its store
    /// kept and its errors forgiven: what an operator who has just edited
    /// a script wants, without a restart that would put every player out.
    ///
    /// `on_load` is not called again. It is the server's start, and a script
    /// written to set itself up there has already done so -- into the store
    /// this keeps. A script that failed to compile is left as it was,
    /// running the old text, with the error said: a typo saved in an editor
    /// must not switch off the plugin that keeps a server's door.
    pub fn reload(&mut self, name: &str) -> Result<String, String> {
        let Some(index) = self.plugins.iter().position(|p| p.name.eq_ignore_ascii_case(name)) else {
            return Err(format!("no plugin called '{name}' is loaded"));
        };
        let folder = self.plugins[index].path.clone();
        let (manifest, ast) = self.read(&folder)?;
        let plugin = &mut self.plugins[index];
        plugin.ast = ast;
        plugin.version = manifest.version;
        plugin.description = manifest.description;
        plugin.author = manifest.author;
        plugin.errors = 0;
        plugin.disabled = !manifest.enabled;
        Ok(format!("reloaded plugin '{}'{}", plugin.name, if plugin.disabled { " (disabled in its manifest)" } else { "" }))
    }

    /// A plugin folder's manifest and its script, compiled.
    fn read(&self, folder: &Path) -> Result<(PluginManifest, AST), String> {
        let manifest_path = folder.join("plugin.toml");
        let text = std::fs::read_to_string(&manifest_path)
            .map_err(|e| format!("can't read {}: {e}", manifest_path.display()))?;
        let manifest: PluginManifest =
            toml::from_str(&text).map_err(|e| format!("invalid plugin.toml: {e}"))?;
        let script_path = folder.join(&manifest.script);
        let source = std::fs::read_to_string(&script_path)
            .map_err(|e| format!("can't read {}: {e}", script_path.display()))?;
        let ast = self
            .engine
            .compile(&source)
            .map_err(|e| format!("script error: {e}"))?;
        Ok((manifest, ast))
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

    // **The password errands** ([`PasswordJob`]): the script hands the
    // password over and gets its answer later, in `on_password(player,
    // then, ok)`, because hashing here would hash under the lock every
    // plugin shares. What may be done -- nobody at the door overwrites a
    // password, nobody claims an operator's name -- is decided by the core
    // when it runs the errand (`password_jobs`), not here, so a script
    // with its checks backwards still cannot get round it.
    fn ask(state: &Arc<Mutex<CallState>>, player: i64, job: PasswordJob, then: &str) {
        let then: String = then.chars().take(MAX_THEN_CHARS).collect();
        state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .effects
            .push(Effect::Password { player: player as PlayerId, job, then });
    }
    let s = Arc::clone(&state);
    engine.register_fn("check_player_password", move |player: i64, password: Secret, then: &str| {
        ask(&s, player, PasswordJob::Check(password), then)
    });
    let s = Arc::clone(&state);
    engine.register_fn("check_player_password", move |player: i64, password: &str, then: &str| {
        ask(&s, player, PasswordJob::Check(Secret(password.to_string())), then)
    });
    let s = Arc::clone(&state);
    engine.register_fn("set_player_password", move |player: i64, password: Secret, then: &str| {
        ask(&s, player, PasswordJob::Set(password), then)
    });
    let s = Arc::clone(&state);
    engine.register_fn("set_player_password", move |player: i64, password: &str, then: &str| {
        ask(&s, player, PasswordJob::Set(Secret(password.to_string())), then)
    });
    let s = Arc::clone(&state);
    engine.register_fn(
        "change_player_password",
        move |player: i64, old: Secret, new: Secret, then: &str| {
            ask(&s, player, PasswordJob::Change { old, new }, then)
        },
    );
    let s = Arc::clone(&state);
    engine.register_fn(
        "change_player_password",
        move |player: i64, old: &str, new: &str, then: &str| {
            let (old, new) = (Secret(old.to_string()), Secret(new.to_string()));
            ask(&s, player, PasswordJob::Change { old, new }, then)
        },
    );
    // The answers as they used to be, straight back: refused, and the
    // refusal says where the answer went. A login plugin written for them
    // then lets nobody in and says why, rather than letting everybody in
    // or failing somewhere nobody looks.
    for name in ["check_player_password", "set_player_password"] {
        let s = Arc::clone(&state);
        let refuse = move || -> bool {
            log(
                &s,
                format!(
                    "{name}(player, password) answers later now: call {name}(player, password, then) \
                     and read the answer in on_password(player, then, ok)"
                ),
            );
            false
        };
        let secret = refuse.clone();
        engine.register_fn(name, move |_: i64, _: Secret| -> bool { secret() });
        engine.register_fn(name, move |_: i64, _: &str| -> bool { refuse() });
    }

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
#[path = "plugins_extended_api_tests.rs"]
mod extended_api_tests;

#[cfg(all(test, feature = "plugins"))]
#[path = "plugins_door_api_tests.rs"]
mod door_api_tests;

#[cfg(all(test, feature = "plugins"))]
#[path = "plugins_tests.rs"]
pub(crate) mod tests;
