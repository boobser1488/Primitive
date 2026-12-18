//! **Native Rust mods, the server's half**: the loader, the door, and the
//! chains a mod wraps the server with.
//!
//! The design and the argument for it are in `docs/modding/rust-mods.md`; the short
//! version is that a Rust mod is compiled against this crate and is handed
//! the server itself -- `&Arc<Context>`, `&mut AntiCheat`, `&WorldGen` --
//! rather than a C table of operations on it. What it costs is in the same
//! place: one mod, one game build, one compiler, PC only.
//!
//! ## What a mod may wrap here
//!
//! | chain / list | what it is |
//! |---|---|
//! | [`judge_move`] | the anticheat's verdict on one transform -- the server's half of "the player's physics" |
//! | [`generate_chunk`] | the terrain of one chunk, before the decorators and the player's edits |
//! | [`fall_damage`] | what a landing costs -- the other half of a mod that changes gravity |
//! | `ServerHooks::tick` | every tick, beside `game::rules::tick` |
//! | `ServerHooks::stop` | once, as the server stops, after the last save |
//! | `ServerHooks::messages` | a channel of the mod's own from its client half ([`send_to`] answers) |
//!
//! ## Why these are on the `Context` and not in statics
//!
//! A process holds more than one server: the scenarios start dozens in one
//! test binary, and a client starts and stops a world per singleplayer
//! session. A chain kept in a static would be a low-gravity mod loaded by
//! one scenario turning gravity down in every other scenario running beside
//! it. So the chains are built once per server from the mod set it was
//! started with (`RunOptions::rust_mods`) and kept on its `Context`. The
//! one thing that is per process is the block table, for the reason in
//! `primitive_shared::rustmod`.

use std::collections::{BTreeMap, HashMap};
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Arc;

pub use primitive_shared::rustmod::{ModTag, Side, Stamp};
/// The shared half, under a name the macros can reach through `$crate`
/// whatever the mod calls its own dependencies.
pub use primitive_shared::rustmod as shared;
use primitive_shared::protocol::{PlayerId, ServerMessage};
use primitive_shared::types::{Chunk, ChunkPos};
use primitive_shared::worldgen::WorldGen;

use crate::logic::anticheat::{AntiCheat, Verdict};
use crate::logic::world::World;

/// The folder marker of a Rust mod: `mods/<name>/rustmod.ron`. Its own name
/// rather than `mod.ron`, so the C-ABI loader (`logic::mods`), which reads
/// every `mod.ron` it finds, never opens a Rust mod's library looking for a
/// C entry point it does not have.
pub const MANIFEST_FILE: &str = "rustmod.ron";

/// An entry point of a mod: one pointer to one of the host's registrars.
/// `extern "C"` only so the symbol is findable by name -- the pointee is a
/// Rust struct, which is exactly why the stamp is checked first.
pub type Entry = unsafe extern "C" fn(*mut c_void);

/// One mod, loaded.
pub struct RustMod {
    pub tag: ModTag,
    pub side: Side,
    pub content: Option<Entry>,
    pub server: Option<Entry>,
    pub client: Option<Entry>,
    /// Where it was loaded from; `None` for a mod compiled into the process
    /// (a scenario's).
    pub folder: Option<PathBuf>,
}

/// Every Rust mod this process loaded, in load order -- which is the order
/// their blocks were numbered in (`rustmod::MOD_KINDS`).
///
/// **Leaked, never dropped**: a mod's function pointers sit in every
/// chain built from it, on every server the process starts, and a library
/// closed under one of them is a jump into unmapped memory. Rejected:
/// unloading at shutdown, which buys nothing (the process is ending) and is
/// the one moment a stray thread is still most likely to be inside a mod
/// -- see `logic::mods::Gate` for the afternoon the C loader spent on it.
pub struct RustModSet {
    pub mods: Vec<RustMod>,
    /// What the load said, a line a mod, for the console and the log.
    pub report: Vec<String>,
}

impl std::fmt::Debug for RustModSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.mods.iter().map(|m| (&m.tag, m.side))).finish()
    }
}

static EMPTY: RustModSet = RustModSet { mods: Vec::new(), report: Vec::new() };

impl RustModSet {
    /// No mods: what a server started without a set sees.
    pub fn empty() -> &'static RustModSet {
        &EMPTY
    }

    /// Mods compiled into this process, as a scenario has them: each one's
    /// content run now, once, exactly as the loader runs a library's.
    pub fn in_process(mods: Vec<RustMod>) -> &'static RustModSet {
        let mut report = Vec::new();
        for m in &mods {
            report.extend(run_content(m));
            report.push(format!("in-process mod '{}' ({:?})", m.tag, m.side));
        }
        Box::leak(Box::new(RustModSet { mods, report }))
    }

    /// The mods both ends must have, sorted: what the client says at the
    /// door and the server compares it with ([`compare`]).
    pub fn door(&self) -> Vec<ModTag> {
        let mut tags: Vec<ModTag> = self.mods.iter().filter(|m| m.side == Side::Both).map(|m| m.tag.clone()).collect();
        tags.sort();
        tags
    }

    pub fn is_empty(&self) -> bool {
        self.mods.is_empty()
    }
}

fn run_content(m: &RustMod) -> Option<String> {
    let entry = m.content?;
    let mut content = primitive_shared::rustmod::Content::new(&m.tag.name);
    // SAFETY: the entry is the mod's `content` for this very registrar
    // type, and the stamp said it was built against this crate's source.
    unsafe { entry(&mut content as *mut _ as *mut c_void) };
    let added = content.added();
    // The light reads a block from a table filled once (`block_table`),
    // which answered for these kinds as the unknown block until now. Here
    // and not in `Content::block`: in a mod built as a library that code is
    // the library's copy of the shared crate, whose statics -- this table
    // among them -- are not the host's (only the mod rows are adopted).
    primitive_shared::block_table::refresh(added);
    (!added.is_empty()).then(|| format!("'{}' added blocks {:?}", m.tag.name, added))
}

/// **Why a client may not join**: the mods that must be on both ends and
/// are not, in words a player can act on. `None` when the two lists agree.
///
/// Both directions, because both are a broken game: a server mod the
/// client lacks is a block the client cannot draw or a gravity it does not
/// predict, and a client mod the server lacks is a message nobody answers
/// and a jump the anticheat corrects.
pub fn compare(server: &[ModTag], client: &[ModTag]) -> Option<String> {
    let theirs: BTreeMap<&str, &str> = client.iter().map(|t| (t.name.as_str(), t.version.as_str())).collect();
    let ours: BTreeMap<&str, &str> = server.iter().map(|t| (t.name.as_str(), t.version.as_str())).collect();
    let mut lines = Vec::new();
    for (name, version) in &ours {
        match theirs.get(name) {
            None => lines.push(format!("this server needs the mod {name} {version}, and you do not have it")),
            Some(v) if v != version => {
                lines.push(format!("this server has the mod {name} {version}, and you have {name} {v}"))
            }
            Some(_) => {}
        }
    }
    for (name, version) in &theirs {
        if !ours.contains_key(name) {
            lines.push(format!("you have the mod {name} {version}, and this server does not"));
        }
    }
    (!lines.is_empty()).then(|| lines.join("; "))
}

// ---------------------------------------------------------------- chains

primitive_shared::hook! {
    /// The anticheat's verdict on one transform: `AntiCheat::check_transform`.
    ///
    /// **This is the server's half of a player's physics.** The server does
    /// not step a player's body -- the client does, and the server judges
    /// the result (see the note at the top of `anticheat`). So a mod that
    /// changes how a body moves changes it in two places: the step on the
    /// client (`primitive::rustmod::player_step`) and the judgement here,
    /// or the anticheat puts the player back for doing what the mod made
    /// them do.
    pub mod judge_move: fn(cheat: &mut AntiCheat, x: f64, y: f64, z: f64, on_ground: bool, sequence: u32, world: &World) -> Verdict;
}

primitive_shared::hook! {
    /// The terrain of one chunk, as `WorldGen::generate_chunk` makes it --
    /// before the C mods' decorators and the player's edits are laid on
    /// it (`World::generate`).
    ///
    /// **Must be a pure function of the generator and the position**, for
    /// the decorators' reason: a chunk is evicted and generated again
    /// whenever the cache is full.
    pub mod generate_chunk: fn(gen: &WorldGen, pos: ChunkPos) -> Chunk;
}

primitive_shared::hook! {
    /// What a landing costs: `survival::fall_damage`, the distance fallen,
    /// the water it ended in and the load carried, to hit points.
    ///
    /// Beside `judge_move` because the two are one thing to a mod that
    /// changes gravity: a body that rises six blocks under a quarter of the
    /// pull lands at the speed of an ordinary jump, and a server that
    /// charged it by the height would break a leg the mod never meant.
    pub mod fall_damage: fn(distance: f32, water_depth: u32, kilograms: f32) -> f32;
}

/// What a mod does every tick: the server, and which tick this is.
pub type TickFn = fn(ctx: &Arc<crate::Context>, tick: u64);

/// What a mod does as the server stops: after the last save, before the
/// process may end. For a mod with something of its own to wind up -- a
/// thread, a window, a file -- which would otherwise be cut off mid-step
/// when `main` returns.
pub type StopFn = fn(ctx: &Arc<crate::Context>);

/// What a mod does with a message on its channel from one player.
pub type MessageFn = fn(ctx: &Arc<crate::Context>, from: PlayerId, bytes: &[u8]);

/// Every chain and list of one server, built once from its mod set.
#[derive(Default)]
pub struct ServerHooks {
    /// What the door compares ([`RustModSet::door`]).
    pub door: Vec<ModTag>,
    pub judge_move: judge_move::Hook,
    pub generate_chunk: generate_chunk::Hook,
    pub fall_damage: fall_damage::Hook,
    pub tick: Vec<(String, TickFn)>,
    pub stop: Vec<(String, StopFn)>,
    pub messages: HashMap<String, (String, MessageFn)>,
}

impl ServerHooks {
    /// Calls every mod's server half.
    pub fn build(set: &RustModSet) -> ServerHooks {
        let mut hooks = ServerHooks { door: set.door(), ..ServerHooks::default() };
        for m in &set.mods {
            let Some(entry) = m.server else { continue };
            let mut registrar = ServerRegistrar { owner: m.tag.name.clone(), hooks: &mut hooks };
            // SAFETY: as in `run_content`.
            unsafe { entry(&mut registrar as *mut _ as *mut c_void) };
        }
        hooks
    }

    /// Nothing is wrapped, listed or required: the server is the game's.
    pub fn is_empty(&self) -> bool {
        self.door.is_empty()
            && self.judge_move.is_native()
            && self.generate_chunk.is_native()
            && self.fall_damage.is_native()
            && self.tick.is_empty()
            && self.stop.is_empty()
            && self.messages.is_empty()
    }
}

/// What a mod's `server` entry is handed.
pub struct ServerRegistrar<'a> {
    owner: String,
    hooks: &'a mut ServerHooks,
}

impl ServerRegistrar<'_> {
    pub fn owner(&self) -> &str {
        &self.owner
    }

    pub fn judge_move(&mut self, wrap: judge_move::Wrap) {
        self.hooks.judge_move.wrap(&self.owner, wrap);
    }

    pub fn generate_chunk(&mut self, wrap: generate_chunk::Wrap) {
        self.hooks.generate_chunk.wrap(&self.owner, wrap);
    }

    pub fn fall_damage(&mut self, wrap: fall_damage::Wrap) {
        self.hooks.fall_damage.wrap(&self.owner, wrap);
    }

    pub fn on_tick(&mut self, f: TickFn) {
        self.hooks.tick.push((self.owner.clone(), f));
    }

    /// Called once as the server stops, after the world is saved -- see
    /// [`StopFn`]. Called on the server's own shutdown path, so it may
    /// wait for what it winds up, briefly: the process ends after it.
    pub fn on_stop(&mut self, f: StopFn) {
        self.hooks.stop.push((self.owner.clone(), f));
    }

    /// Takes `channel` for this mod. **A channel is one mod's**: a second
    /// mod naming it is refused, because two handlers for one message is
    /// two answers to one question. Name it after the mod (`ping_pong:ping`).
    pub fn on_message(&mut self, channel: &str, f: MessageFn) -> Result<(), String> {
        if let Some((owner, _)) = self.hooks.messages.get(channel) {
            return Err(format!("the channel '{channel}' is already {owner}'s"));
        }
        self.hooks.messages.insert(channel.to_string(), (self.owner.clone(), f));
        Ok(())
    }
}

/// The game's own judgement, for the chain to end in.
pub fn native_judge_move(
    cheat: &mut AntiCheat,
    x: f64,
    y: f64,
    z: f64,
    on_ground: bool,
    sequence: u32,
    world: &World,
) -> Verdict {
    cheat.check_transform(x, y, z, on_ground, sequence, world)
}

/// The game's own terrain, for the chain to end in.
pub fn native_generate_chunk(gen: &WorldGen, pos: ChunkPos) -> Chunk {
    gen.generate_chunk(pos)
}

/// Sends `bytes` on `channel` to one player's client half. `false` when
/// the player is gone or their queue is full -- a mod's message is never
/// worth a disconnect.
pub fn send_to(ctx: &crate::Context, player: PlayerId, channel: &str, bytes: Vec<u8>) -> bool {
    match ctx.registry.get(player) {
        Some(handle) => handle.send(ServerMessage::Mod { channel: channel.to_string(), bytes }),
        None => false,
    }
}

/// What the server does with a `ClientMessage::Mod`: the channel's handler,
/// or nothing. **Nothing, not a disconnect**, for a channel nobody here
/// took -- the door has already made sure the two ends run the same mods,
/// so an unknown channel is a mod's own bug, and the player is not to
/// blame for it.
pub fn deliver(ctx: &Arc<crate::Context>, from: PlayerId, channel: &str, bytes: &[u8]) {
    if let Some((_, handler)) = ctx.rust.messages.get(channel) {
        handler(ctx, from, bytes);
    }
}

// ---------------------------------------------------------------- loader

#[cfg(feature = "mods")]
pub use loader::load_dir;

#[cfg(feature = "mods")]
mod loader {
    use super::*;
    use primitive_shared::rustmod::{
        Globals, ADOPT_SYMBOL, CLIENT_SYMBOL, CONTENT_SYMBOL, SERVER_SYMBOL, STAMP_SYMBOL,
    };

    #[derive(serde::Deserialize)]
    struct Manifest {
        name: String,
        #[serde(default = "yes")]
        enabled: bool,
        #[serde(default)]
        library: primitive_modapi::manifest::LibrarySpec,
    }

    fn yes() -> bool {
        true
    }

    /// Loads every Rust mod under `dir`: each folder holding a
    /// [`MANIFEST_FILE`], in name order.
    ///
    /// `client` is this process's client fingerprint, or `None` in the
    /// dedicated server -- which then also leaves every mod's client half
    /// alone.
    ///
    /// The order of what happens to one library is the order of trust:
    ///
    /// 1. `dlopen`. A Rust library has no code that runs before `main`, so
    ///    opening it runs nothing of the mod's.
    /// 2. Read the stamp -- C, fixed, copied out -- and refuse on any
    ///    difference ([`Stamp::refusal`]). **Nothing Rust has been called
    ///    yet**, and nothing is, for a refused mod.
    /// 3. `adopt`: the mod's copies of the process's statics are pointed at
    ///    the host's (`primitive_shared::rustmod::adopt`).
    /// 4. `content`: its blocks, once for the process.
    ///
    /// The `server` and `client` halves are called later, by whoever starts
    /// a server or a client ([`ServerHooks::build`]).
    pub fn load_dir(dir: &std::path::Path, client: Option<u64>) -> &'static RustModSet {
        let mut report = Vec::new();
        let mut mods = Vec::new();
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Box::leak(Box::new(RustModSet { mods, report }));
        };
        let mut folders: Vec<PathBuf> =
            entries.flatten().map(|e| e.path()).filter(|p| p.join(MANIFEST_FILE).is_file()).collect();
        folders.sort();
        for folder in folders {
            match open(&folder, client) {
                Ok(Some(m)) => {
                    report.extend(run_content(&m));
                    report.push(format!("loaded Rust mod '{}' ({:?})", m.tag, m.side));
                    mods.push(m);
                }
                Ok(None) => {}
                Err(why) => report.push(format!("Rust mod in {}: {why} -- not loaded", folder.display())),
            }
        }
        Box::leak(Box::new(RustModSet { mods, report }))
    }

    fn open(folder: &std::path::Path, client: Option<u64>) -> Result<Option<RustMod>, String> {
        let text = std::fs::read_to_string(folder.join(MANIFEST_FILE)).map_err(|e| e.to_string())?;
        let manifest: Manifest = ron::from_str(&text).map_err(|e| format!("{MANIFEST_FILE}: {e}"))?;
        if !manifest.enabled {
            return Ok(None);
        }
        let path = manifest.library.resolve(folder, &manifest.name);
        // SAFETY: opening a library runs its initialisers, and a Rust
        // library has none of its own; see the note on `load_dir`.
        let library = unsafe { libloading::Library::new(&path) }.map_err(|e| format!("{}: {e}", path.display()))?;
        // SAFETY: the stamp function is C and returns a pointer to a
        // constant in the library; it is copied before anything else.
        let stamp: Stamp = unsafe {
            let f = library
                .get::<unsafe extern "C" fn() -> *const Stamp>(STAMP_SYMBOL)
                .map_err(|_| "no stamp: not a Primitive Rust mod (a C mod wants a mod.ron)".to_string())?;
            *f()
        };
        if let Some(why) = stamp.refusal(primitive_shared_server_fingerprint(), client) {
            return Err(why);
        }
        if stamp.name() != manifest.name {
            return Err(format!("the library calls itself '{}' and the folder '{}'", stamp.name(), manifest.name));
        }
        let side = stamp.side().ok_or("no side")?;
        let entry = |symbol: &[u8]| -> Option<Entry> {
            // SAFETY: looked up by name; the type is the one every Rust
            // mod's macro exports it as.
            unsafe { library.get::<Entry>(symbol).ok().map(|f| *f) }
        };
        let adopt = entry(ADOPT_SYMBOL).ok_or("no adopt entry")?;
        let globals = Globals::here();
        // SAFETY: the stamp matched, so `Globals` is the same type on both
        // sides of the call.
        unsafe { adopt(&globals as *const Globals as *mut c_void) };
        let m = RustMod {
            tag: ModTag { name: stamp.name(), version: stamp.version() },
            side,
            content: entry(CONTENT_SYMBOL),
            server: entry(SERVER_SYMBOL).filter(|_| side.on_server()),
            client: entry(CLIENT_SYMBOL).filter(|_| side.on_client() && client.is_some()),
            folder: Some(folder.to_path_buf()),
        };
        // Never closed: see `RustModSet`.
        std::mem::forget(library);
        Ok(Some(m))
    }

    fn primitive_shared_server_fingerprint() -> u64 {
        super::FINGERPRINT
    }
}

/// This crate's fingerprint, as compiled into whoever links it.
///
/// **This crate's own hash with Bad Engine's server folded in** (step 10a),
/// for the reason `primitive_shared::rustmod::FINGERPRINT` folds the core:
/// the build script hashes this crate's `src/` and nothing else, and the
/// clock, the terrain pool and the tick pacer are fields of `crate::Context`
/// whose types now live in `bad_engine_server` -- a
/// field added there would move the context's layout under every mod and
/// leave this crate's own hash where it was. `rng`, which went to the core,
/// is answered for by the shared crate's number, which folds the core. The
/// stamp still carries one number for this crate; `STAMP_LAYOUT` did not
/// move. The local `hex` this used to carry is the engine's, character
/// for character (`bad_engine_core::fingerprint::hex`).
pub const FINGERPRINT: u64 = bad_engine_core::fingerprint::fold(
    bad_engine_core::fingerprint::hex(env!("PRIMITIVE_ABI_FINGERPRINT")),
    bad_engine_server::FINGERPRINT,
);

/// Declares a **server-only** Rust mod: its stamp and its entry points.
/// A mod with a client half uses `primitive::rust_mod!` instead, which
/// stamps the client's fingerprint as well.
///
/// ```ignore
/// primitive_server::rust_mod! { side: Server, content: my::content, server: my::server }
/// ```
#[macro_export]
macro_rules! rust_mod {
    (side: $side:ident $(, content: $content:path)? $(, server: $server:path)? $(,)?) => {
        #[no_mangle]
        pub extern "C" fn primitive_rust_mod_stamp() -> *const $crate::rustmod::Stamp {
            static STAMP: $crate::rustmod::Stamp = $crate::rustmod::Stamp::new(
                env!("CARGO_PKG_NAME"),
                env!("CARGO_PKG_VERSION"),
                $crate::rustmod::Side::$side,
                $crate::rustmod::FINGERPRINT,
                0,
            );
            &STAMP
        }
        $crate::__rust_mod_common!($(content: $content,)? $(server: $server,)?);
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __rust_mod_common {
    ($(content: $content:path,)? $(server: $server:path,)?) => {
        /// # Safety
        /// Called by the loader with the host's `Globals`, once.
        #[no_mangle]
        pub unsafe extern "C" fn primitive_rust_mod_adopt(globals: *mut ::std::ffi::c_void) {
            $crate::rustmod::shared::adopt(&*(globals as *const $crate::rustmod::shared::Globals));
        }
        $(
            /// # Safety
            /// Called by the loader with the host's registrar, once.
            #[no_mangle]
            pub unsafe extern "C" fn primitive_rust_mod_content(r: *mut ::std::ffi::c_void) {
                $content(&mut *(r as *mut $crate::rustmod::shared::Content<'_>))
            }
        )?
        $(
            /// # Safety
            /// Called by the host with its registrar, once a server.
            #[no_mangle]
            pub unsafe extern "C" fn primitive_rust_mod_server(r: *mut ::std::ffi::c_void) {
                $server(&mut *(r as *mut $crate::rustmod::ServerRegistrar<'_>))
            }
        )?
    };
}

/// A mod compiled into this process, for a scenario: the same entry
/// points `rust_mod!` exports, as a [`RustMod`] rather than as symbols.
#[macro_export]
macro_rules! in_process_mod {
    (name: $name:expr, version: $version:expr, side: $side:ident
        $(, content: $content:path)? $(, server: $server:path)? $(, client: ($client_ty:ty, $client:path))? $(,)?) => {{
        $(
            unsafe extern "C" fn content(r: *mut ::std::ffi::c_void) {
                $content(&mut *(r as *mut $crate::rustmod::shared::Content<'_>))
            }
        )?
        $(
            unsafe extern "C" fn server(r: *mut ::std::ffi::c_void) {
                $server(&mut *(r as *mut $crate::rustmod::ServerRegistrar<'_>))
            }
        )?
        $(
            unsafe extern "C" fn client(r: *mut ::std::ffi::c_void) {
                $client(&mut *(r as *mut $client_ty))
            }
        )?
        #[allow(unused_mut, unused_assignments)]
        let mut m = $crate::rustmod::RustMod {
            tag: $crate::rustmod::ModTag { name: $name.to_string(), version: $version.to_string() },
            side: $crate::rustmod::Side::$side,
            content: None,
            server: None,
            client: None,
            folder: None,
        };
        $( let _ = stringify!($content); m.content = Some(content as $crate::rustmod::Entry); )?
        $( let _ = stringify!($server); m.server = Some(server as $crate::rustmod::Entry); )?
        $( let _ = stringify!($client); m.client = Some(client as $crate::rustmod::Entry); )?
        m
    }};
}

#[cfg(test)]
#[path = "rustmod_tests.rs"]
mod tests;
