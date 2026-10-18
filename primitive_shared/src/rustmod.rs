//! **Native Rust mods: the part both sides need.**
//!
//! A Rust mod (`docs/modding.md`) is a `cdylib` compiled against the game's
//! own crates and handed `&mut` to the game's own structures, with no C
//! table in between. This module is what the three crates share about it:
//!
//! * the **stamp** a mod library carries and the host checks before it
//!   calls a single Rust function in it ([`Stamp`], [`FINGERPRINT`]);
//! * the **chains** a mod wraps a system of the game with ([`hook!`]) --
//!   the replacement for Mixin;
//! * the **blocks** a mod adds ([`Content`]), which live in one table per
//!   process because [`crate::blocks::definition`] is a free function every
//!   corner of the game calls without a context;
//! * the **names** the two ends compare at the door ([`ModTag`]).
//!
//! ## The one rule a mod author has to know
//!
//! **A mod has its own copy of every `static` in the game.** It links the
//! game's crates as ordinary Rust libraries, so the code in it is the same
//! code -- and the statics in it are new ones, empty, nobody's. A mod that
//! calls `blocks::definition` on a block another mod added would read its
//! own empty table and be told the block does not exist.
//!
//! So the host's process-wide state reaches a mod one way: [`adopt`], which
//! the loader calls before anything else and which points the mod's copy of
//! each such static at the host's. Everything else a mod touches it is
//! *handed* -- `&mut Player`, `&Arc<Context>` -- and never finds by itself.
//! That is the line, and the reason the list of adopted statics is short:
//! one per piece of state that genuinely has no owner to hand it over.

use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::blocks::BlockDef;
use crate::types::BlockId;

// ---------------------------------------------------------------- stamp

/// Parses the build script's sixteen hex digits at compile time.
const fn hex(text: &str) -> u64 {
    let bytes = text.as_bytes();
    let mut value = 0u64;
    let mut i = 0;
    while i < bytes.len() {
        let digit = match bytes[i] {
            b'0'..=b'9' => bytes[i] - b'0',
            b'a'..=b'f' => bytes[i] - b'a' + 10,
            _ => 0,
        };
        value = value << 4 | digit as u64;
        i += 1;
    }
    value
}

/// This crate's fingerprint, as compiled into whoever links it: the game,
/// or a mod's copy of it. See `abi_stamp.rs` beside `Cargo.toml` for what
/// goes into it.
pub const FINGERPRINT: u64 = hex(env!("PRIMITIVE_ABI_FINGERPRINT"));

/// The compiler that built this copy: `release commit-hash`.
pub const RUSTC: &str = env!("PRIMITIVE_ABI_RUSTC");

/// The game's version, as this copy of the crate was built.
pub const GAME_VERSION: &str = env!("CARGO_PKG_VERSION");

/// What the stamp says first, so a library that is not a Rust mod at all
/// -- a C mod in the wrong folder, a stray DLL -- is refused by eight
/// bytes rather than by reading whatever happens to be there.
pub const STAMP_MAGIC: [u8; 8] = *b"PRIMRMOD";

/// The stamp's own layout. **The one thing here that is C and frozen**:
/// it is read before the host knows whether the library was built by the
/// same compiler, so it cannot be a Rust type whose layout the compiler
/// chose.
pub const STAMP_LAYOUT: u32 = 1;

/// The symbol a Rust mod exports its stamp under.
pub const STAMP_SYMBOL: &[u8] = b"primitive_rust_mod_stamp\0";
/// ...and the four it may export after it, all taking one pointer to a
/// Rust struct of the host's, valid for the call. `adopt` is always there;
/// the other three only when the mod has that half.
pub const ADOPT_SYMBOL: &[u8] = b"primitive_rust_mod_adopt\0";
pub const CONTENT_SYMBOL: &[u8] = b"primitive_rust_mod_content\0";
pub const SERVER_SYMBOL: &[u8] = b"primitive_rust_mod_server\0";
pub const CLIENT_SYMBOL: &[u8] = b"primitive_rust_mod_client\0";

/// Where a mod runs. The same three answers Fabric gives, for the same
/// reason: a mod that only draws has no business being demanded of a
/// server's players, and one that changes the rules must be on both ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u32)]
pub enum Side {
    /// Only the server's rules change; a client without it joins.
    Server = 1,
    /// Only what this player sees or hears; nobody else needs it.
    Client = 2,
    /// Both ends, and **both ends must have it**, at the same version --
    /// see `primitive_server::rustmods::compare`.
    Both = 3,
}

impl Side {
    pub fn from_u32(value: u32) -> Option<Side> {
        match value {
            1 => Some(Side::Server),
            2 => Some(Side::Client),
            3 => Some(Side::Both),
            _ => None,
        }
    }

    pub fn on_server(self) -> bool {
        matches!(self, Side::Server | Side::Both)
    }

    pub fn on_client(self) -> bool {
        matches!(self, Side::Client | Side::Both)
    }
}

/// What a Rust mod library says about itself, in C.
///
/// Fixed byte arrays rather than pointers to strings, so reading it needs
/// no allocation and no trust: a stamp is copied out whole, checked, and
/// only then believed.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Stamp {
    pub magic: [u8; 8],
    pub layout: u32,
    /// [`Side`] as a number.
    pub side: u32,
    pub shared: u64,
    pub server: u64,
    /// Zero for a mod that does not link the client: a server-side mod
    /// built without it is still a mod, and the dedicated server never
    /// asks for this one.
    pub client: u64,
    pub rustc: [u8; 64],
    pub game_version: [u8; 32],
    pub name: [u8; 48],
    pub version: [u8; 24],
}

/// `text` into a fixed array, cut short if it does not fit. A `const fn`,
/// so the stamp is a constant in the mod's `.rodata` and costs nothing to
/// hand out.
pub const fn fixed<const N: usize>(text: &str) -> [u8; N] {
    let bytes = text.as_bytes();
    let mut out = [0u8; N];
    let mut i = 0;
    while i < bytes.len() && i < N {
        out[i] = bytes[i];
        i += 1;
    }
    out
}

/// A fixed array back into text, up to the first zero.
pub fn unfixed(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

impl Stamp {
    /// The stamp a library built from *this* copy of the crates would
    /// carry, for `server` and `client` fingerprints the caller fills in.
    pub const fn new(name: &str, version: &str, side: Side, server: u64, client: u64) -> Stamp {
        Stamp {
            magic: STAMP_MAGIC,
            layout: STAMP_LAYOUT,
            side: side as u32,
            shared: FINGERPRINT,
            server,
            client,
            rustc: fixed(RUSTC),
            game_version: fixed(GAME_VERSION),
            name: fixed(name),
            version: fixed(version),
        }
    }

    pub fn name(&self) -> String {
        unfixed(&self.name)
    }

    pub fn version(&self) -> String {
        unfixed(&self.version)
    }

    pub fn side(&self) -> Option<Side> {
        Side::from_u32(self.side)
    }

    /// Why a host whose own crates have these fingerprints must not call
    /// into this library -- or `None` if it may. `client` is `None` on a
    /// host without a client (the dedicated server).
    ///
    /// **Every reason names both sides**, because the person reading it
    /// is the one who has to rebuild something, and "mismatch" does not
    /// say which of the two is old.
    pub fn refusal(&self, server: u64, client: Option<u64>) -> Option<String> {
        if self.magic != STAMP_MAGIC {
            return Some("not a Primitive Rust mod (no stamp)".to_string());
        }
        if self.layout != STAMP_LAYOUT {
            return Some(format!("stamp layout {} and this game reads {STAMP_LAYOUT}", self.layout));
        }
        let game = unfixed(&self.game_version);
        if game != GAME_VERSION {
            return Some(format!("built for the game {game}, and this is {GAME_VERSION}"));
        }
        let rustc = unfixed(&self.rustc);
        if rustc != RUSTC {
            return Some(format!("built by rustc {rustc}, and the game by {RUSTC}"));
        }
        if self.side().is_none() {
            return Some(format!("names no side the game knows ({})", self.side));
        }
        let crates = [
            ("primitive_shared", self.shared, Some(FINGERPRINT)),
            ("primitive_server", self.server, Some(server)),
            ("primitive_client", self.client, client),
        ];
        for (name, theirs, ours) in crates {
            let Some(ours) = ours else { continue };
            // A mod that does not link the client says zero there; asked
            // for by a client, that is fine -- it has no client half.
            if theirs == 0 && name == "primitive_client" {
                continue;
            }
            if theirs != ours {
                return Some(format!(
                    "built against a different {name} ({theirs:016x}, this game {ours:016x}): \
                     the same version from different source, features or build flags -- rebuild the mod \
                     beside this game"
                ));
            }
        }
        None
    }
}

/// A mod as the two ends compare it at the door: name and version.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ModTag {
    pub name: String,
    pub version: String,
}

impl std::fmt::Display for ModTag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.name, self.version)
    }
}

// ---------------------------------------------------------------- chains

/// Declares one **chain**: a function of the game a mod may wrap or
/// replace, and the native one it falls through to.
///
/// ```ignore
/// hook! {
///     /// One step of the player's body.
///     pub mod player_step: fn(player: &mut Player, dt: f32);
/// }
/// ```
///
/// gives a module `player_step` with
///
/// * `Wrap` -- what a mod writes: `fn(&mut Player, f32, &Next) -> ()`. It
///   calls `next.call(player, dt)` to run whatever is under it (another
///   mod's wrap, or the game's own function), or does not, and then it has
///   replaced it;
/// * `Hook` -- what the host keeps: `wrap(owner, f)` and
///   `call(native, args...)`.
///
/// **Why a chain and not a slot.** A slot holding one function pointer is
/// a replacement, and two mods that both want the player's step would be a
/// fight decided by load order, the loser silently gone. A chain gives
/// each a `next`, so a low-gravity mod and a slippery-boots mod both run;
/// one that truly wants to replace simply does not call it. That is
/// Mixin's `@Inject` and `@Overwrite` in one shape.
///
/// **Why the native function is passed at the call and not stored.** The
/// call site names it, so with nothing wrapped the call is `native(args)`
/// behind one test of an empty vector -- the compiler sees the function
/// and inlines it as it did before there were mods. A stored pointer would
/// be an indirect call on every step of every player whether anyone had
/// wrapped it or not.
///
/// The last wrap registered runs first (it is outermost): a mod loaded
/// after another is the one that sees the other's result.
#[macro_export]
macro_rules! hook {
    ($(#[$meta:meta])* $vis:vis mod $name:ident: fn($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)?;) => {
        $(#[$meta])*
        // `dead_code`: a chain declared for one caller (a test's) need not
        // use every method the macro gives it.
        #[allow(unused_imports, dead_code, clippy::all)]
        $vis mod $name {
            use super::*;

            /// What the chain returns.
            pub type Ret = $crate::__hook_ret!($($ret)?);
            /// The game's own function, which the chain ends in.
            pub type Native = fn($($ty),*) -> Ret;
            /// What a mod writes.
            pub type Wrap = fn($($ty,)* &Next<'_>) -> Ret;

            /// The rest of the chain under a wrap.
            #[derive(Clone, Copy)]
            pub struct Next<'h> {
                rest: &'h [Wrap],
                native: Native,
            }

            impl<'h> Next<'h> {
                /// Runs what is under this wrap: the next mod's, or the
                /// game's own function.
                #[inline]
                pub fn call(&self, $($arg: $ty),*) -> Ret {
                    match self.rest.split_first() {
                        None => (self.native)($($arg),*),
                        Some((first, rest)) => first($($arg,)* &Next { rest, native: self.native }),
                    }
                }
            }

            /// The chain as the host keeps it.
            #[derive(Clone, Default)]
            pub struct Hook {
                wraps: Vec<Wrap>,
                owners: Vec<String>,
            }

            impl Hook {
                /// Puts `wrap` outermost. `owner` is the mod's name, for
                /// the report of who wraps what.
                pub fn wrap(&mut self, owner: &str, wrap: Wrap) {
                    self.wraps.insert(0, wrap);
                    self.owners.insert(0, owner.to_string());
                }

                /// Nothing wraps it: the call is the game's own function.
                #[inline]
                pub fn is_native(&self) -> bool {
                    self.wraps.is_empty()
                }

                /// Who wraps it, outermost first.
                pub fn owners(&self) -> &[String] {
                    &self.owners
                }

                /// Runs the chain, ending in `native`.
                #[inline(always)]
                pub fn call(&self, native: Native, $($arg: $ty),*) -> Ret {
                    if self.wraps.is_empty() {
                        native($($arg),*)
                    } else {
                        Next { rest: &self.wraps, native }.call($($arg),*)
                    }
                }
            }
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __hook_ret {
    () => { () };
    ($ret:ty) => { $ret };
}

// ---------------------------------------------------------------- blocks

/// The kinds a mod's blocks are given, past the last the game uses
/// (`types::BLOCK_BURNING_*` ends at 1004) and under
/// `blocks::INDEX_KINDS`.
///
/// **A fixed range, handed out in load order**, and that order is the
/// whole of what makes a saved world mean the same thing next time: a
/// block is its id in a chunk on disk. Rejected: **an id from a hash of
/// the block's name**, which needs no order -- and collides, and a
/// collision is two mods' blocks swapping places in every save. A range
/// handed out in order collides never, and the order is the mod list the
/// two ends have already agreed on at the door. What it costs is written
/// in `docs/modding.md`: taking a mod out of a world leaves its blocks as
/// unknown cells, and adding one *before* it renumbers.
pub const MOD_KINDS: std::ops::Range<BlockId> = 1008..1024;

/// How many blocks every mod together may add.
pub const MOD_BLOCKS: usize = (MOD_KINDS.end - MOD_KINDS.start) as usize;

/// What a mod's block looks like: the client's half of a block, as plain
/// data so the server can carry it without a GPU.
#[derive(Clone, Debug)]
pub struct BlockLook {
    /// Sixteen by sixteen RGBA, one picture for every face. A mod draws
    /// it in code or decodes a PNG it ships.
    pub picture: Vec<u8>,
    /// Boxes in sixteenths of the cell, `from` and `to`. Empty for a plain
    /// cube, which the mesher then draws the way it draws stone.
    pub boxes: Vec<([f32; 3], [f32; 3])>,
}

/// One block a mod added.
#[derive(Clone, Debug)]
pub struct ModBlock {
    pub owner: String,
    pub def: BlockDef,
    pub look: BlockLook,
}

/// Every block the mods have added, by kind past `MOD_KINDS.start`.
pub struct ModBlockTable {
    rows: [OnceLock<ModBlock>; MOD_BLOCKS],
    next: std::sync::Mutex<usize>,
}

impl ModBlockTable {
    const fn new() -> Self {
        Self { rows: [const { OnceLock::new() }; MOD_BLOCKS], next: std::sync::Mutex::new(0) }
    }
}

static HERE: ModBlockTable = ModBlockTable::new();
/// The table this copy of the crate reads: its own, or -- in a mod, after
/// [`adopt`] -- the host's.
static TABLE: AtomicPtr<ModBlockTable> = AtomicPtr::new(std::ptr::null_mut());

fn table() -> &'static ModBlockTable {
    let p = TABLE.load(Ordering::Acquire);
    if p.is_null() {
        &HERE
    } else {
        // SAFETY: only ever set by `adopt`, to a table that lives in the
        // host's `.data` for the life of the process.
        unsafe { &*p }
    }
}

/// The row of a block a mod added, or `None`.
///
/// Asked only from `blocks::definition`'s branch for a kind the game's own
/// table has no row for -- the cold one, which used to return `UNKNOWN`
/// straight away -- so a world without mods pays nothing for it.
#[cold]
pub fn mod_block(kind: BlockId) -> Option<&'static ModBlock> {
    if !MOD_KINDS.contains(&kind) {
        return None;
    }
    table().rows[(kind - MOD_KINDS.start) as usize].get()
}

/// Every block the mods have added, in kind order.
pub fn mod_blocks() -> Vec<&'static ModBlock> {
    table().rows.iter().filter_map(|r| r.get()).collect()
}

/// The kind a mod's block called `name` was given.
pub fn mod_block_named(name: &str) -> Option<BlockId> {
    mod_blocks().into_iter().find(|b| b.def.name == name).map(|b| b.def.id)
}

/// What the host hands a mod first, so the mod's copies of the process's
/// statics are the host's. See the module note.
#[repr(C)]
pub struct Globals {
    blocks: *const ModBlockTable,
}

impl Globals {
    /// This process's own.
    pub fn here() -> Globals {
        Globals { blocks: table() }
    }
}

/// Points this copy of the crate at the host's statics.
///
/// # Safety
/// `globals` must come from [`Globals::here`] in the host, which outlives
/// every mod (a Rust mod is never unloaded -- see `docs/modding.md`).
pub unsafe fn adopt(globals: &Globals) {
    TABLE.store(globals.blocks as *mut ModBlockTable, Ordering::Release);
}

/// The registrar for what a mod adds to the game's content -- once per
/// process, before either end starts.
pub struct Content<'a> {
    owner: &'a str,
    added: Vec<BlockId>,
}

impl<'a> Content<'a> {
    pub fn new(owner: &'a str) -> Self {
        Self { owner, added: Vec::new() }
    }

    /// Adds a block and says which kind it was given.
    ///
    /// `def.id` is ignored and overwritten; `def.name` is what `/give`
    /// and the hotbar call it. A block of the same name added again -- a
    /// second scenario in one test process, a client and its own server
    /// both loading one mod -- is the same block, not a second one.
    pub fn block(&mut self, mut def: BlockDef, look: BlockLook) -> Result<BlockId, String> {
        if look.picture.len() != 16 * 16 * 4 {
            return Err(format!("'{}': a picture is 16x16 RGBA, {} bytes, not {}", def.name, 16 * 16 * 4, look.picture.len()));
        }
        // A name the game already uses would make `/give` and every list
        // that finds a block by name find one of the two at random.
        if crate::types::ALL_BLOCK_IDS.iter().any(|&(_, name)| name == def.name) {
            return Err(format!("'{}' is the name of one of the game's own blocks", def.name));
        }
        let table = table();
        if let Some(kind) = mod_block_named(def.name) {
            self.added.push(kind);
            return Ok(kind);
        }
        let mut next = table.next.lock().unwrap_or_else(|e| e.into_inner());
        if *next >= MOD_BLOCKS {
            return Err(format!("'{}': every one of the {MOD_BLOCKS} mod blocks is taken", def.name));
        }
        let kind = MOD_KINDS.start + *next as BlockId;
        def.id = kind;
        if def.drop.is_none() {
            def.drop = Some(kind);
        }
        let _ = table.rows[*next].set(ModBlock { owner: self.owner.to_string(), def, look });
        *next += 1;
        self.added.push(kind);
        Ok(kind)
    }

    /// The kinds this mod was given, in the order it asked.
    pub fn added(&self) -> &[BlockId] {
        &self.added
    }
}

#[cfg(test)]
#[path = "rustmod_tests.rs"]
mod tests;
