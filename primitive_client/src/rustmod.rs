//! **Native Rust mods, the client's half**: the chains a mod wraps the
//! client with, the frame and the messages it hears, and the passes it draws.
//!
//! See `docs/modding/rust-mods.md` for the design, `primitive_shared::rustmod` for the
//! stamp and the blocks, and `primitive_server::rustmod` for the loader and
//! the door. What is here:
//!
//! | chain / list | what it is |
//! |---|---|
//! | [`player_step`] | one step of the player's body (`Player::update`) |
//! | `ClientHooks::frame` | every frame, after the socket is read: the player, the camera, the socket |
//! | `ClientHooks::messages` | the mod's own channel from its server half |
//! | `ClientHooks::passes` | a full-screen pass in the mod's WGSL over the finished frame (`engine::mod_pass`) |
//!
//! ## Where they are kept, and why not in a static
//!
//! For the server's reason (`primitive_server::rustmod`): a process holds
//! more than one client -- a scenario with two players is two -- so the
//! chains are built once per client and handed to what calls them. The
//! player's step reaches them through the `Player` itself
//! (`Player::chain`), the frame and the messages through the socket's
//! handle (`NetworkHandle::mods`), the passes through the renderer.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Arc;

use glam::{DVec3, Vec3};

pub use primitive_server::rustmod::{ModTag, RustMod, RustModSet, Side, Stamp};
/// The server's fingerprint and macros, under this crate's name, so a mod's
/// `rust_mod!` reaches them through `$crate` whatever the mod calls its
/// own dependencies.
pub use primitive_server::rustmod::FINGERPRINT as SERVER_FINGERPRINT;
#[doc(hidden)]
pub use primitive_server::{__rust_mod_common, in_process_mod};
use primitive_shared::protocol::ClientMessage;

use crate::engine::camera::Camera;
use crate::logic::chunk_manager::ChunkManager;
use crate::logic::physics::Player;
use crate::net::network::NetworkHandle;

/// This crate's fingerprint, as compiled into whoever links it.
///
/// **This crate's own hash with the engine crates it links folded in**, in
/// one fixed order: the platform, the sound, the interface, the renderer's
/// infrastructure. The build script hashes the client's `src/` only, and
/// since Bad Engine steps 1-3 and 5 the window's events, the mixer, the
/// widgets and the pass a mod is handed live in those crates -- a field
/// added there would change a layout under a mod while the client's own
/// number stood still. The renderer goes last so the three before it fold
/// exactly as they did. The engine core is not
/// folded here: it reaches the stamp through `primitive_shared`'s number,
/// which folds it. One number per crate in the stamp, as before
/// (`STAMP_LAYOUT` did not move).
pub const FINGERPRINT: u64 = {
    use primitive_shared::rustmod::{fold, hex};
    let own = hex(env!("PRIMITIVE_ABI_FINGERPRINT"));
    let with_platform = fold(own, bad_engine_platform::FINGERPRINT);
    let with_audio = fold(with_platform, bad_engine_audio::FINGERPRINT);
    let with_ui = fold(with_audio, bad_engine_ui::FINGERPRINT);
    fold(with_ui, bad_engine_render::FINGERPRINT)
};

primitive_shared::hook! {
    /// One step of the player's body: `Player::update`, everything the
    /// collider, the water and the jump do in one slice of a frame.
    ///
    /// The client's half of a player's physics; the server's is
    /// `primitive_server::rustmod::judge_move`. A mod that changes how a
    /// body moves wraps both, or the server corrects every step this one
    /// takes.
    pub mod player_step: fn(
        player: &mut Player,
        chunks: &ChunkManager,
        other_players: &[DVec3],
        wish_dir: Vec3,
        look: Vec3,
        jump_pressed: bool,
        jump_held: bool,
        sprinting: bool,
        dt: f32,
    );
}

/// What a mod's frame is handed: the client as it stands after the
/// socket was read and before the body is stepped.
pub struct Frame<'a> {
    pub player: &'a mut Player,
    pub camera: &'a mut Camera,
    pub net: &'a NetworkHandle,
    /// Seconds since the last frame.
    pub dt: f32,
}

/// What a mod's handler is handed with a message on its channel.
pub struct Heard<'a> {
    pub player: &'a mut Player,
    pub net: &'a NetworkHandle,
}

pub type FrameFn = fn(frame: &mut Frame<'_>);
pub type MessageFn = fn(heard: &mut Heard<'_>, bytes: &[u8]);

/// A full-screen pass a mod draws over the finished frame. See
/// `engine::mod_pass` for the WGSL it is wrapped in. The engine's since
/// Bad Engine step 5 (three strings, unchanged); how a mod hands one over
/// -- `ClientRegistrar::render_pass` -- is still the game's.
pub use bad_engine_render::mod_pass::ModPass;

/// Every chain and list of one client.
#[derive(Default)]
pub struct ClientHooks {
    /// What this client says at a server's door (`RustModSet::door`).
    pub door: Vec<ModTag>,
    pub player_step: player_step::Hook,
    pub frame: Vec<(String, FrameFn)>,
    pub messages: HashMap<String, (String, MessageFn)>,
    pub passes: Vec<ModPass>,
    /// What went wrong registering, a line a mistake.
    pub report: Vec<String>,
}

impl ClientHooks {
    /// Calls every mod's client half.
    pub fn build(set: &RustModSet) -> Arc<ClientHooks> {
        let mut hooks = ClientHooks { door: set.door(), ..ClientHooks::default() };
        for m in &set.mods {
            let Some(entry) = m.client else { continue };
            let mut registrar = ClientRegistrar { owner: m.tag.name.clone(), hooks: &mut hooks };
            // SAFETY: the entry is the mod's `client` for this registrar
            // type; the stamp said it was built against this source.
            unsafe { entry(&mut registrar as *mut _ as *mut c_void) };
        }
        Arc::new(hooks)
    }

    /// None at all: the client is the game's.
    pub fn none() -> Arc<ClientHooks> {
        Arc::new(ClientHooks::default())
    }

    /// The chain for `Player::chain`, or `None` when nothing wraps the
    /// step -- which is what keeps the step itself untouched.
    pub fn step_chain(&self) -> Option<Arc<player_step::Hook>> {
        (!self.player_step.is_native()).then(|| Arc::new(self.player_step.clone()))
    }

    /// Runs every mod's frame.
    pub fn run_frame(&self, frame: &mut Frame<'_>) {
        for (_, f) in &self.frame {
            f(frame);
        }
    }

    /// Hands a message on a channel to whichever mod took it; nothing for
    /// one nobody took (the server's reason, in `primitive_server::rustmod::deliver`).
    pub fn deliver(&self, heard: &mut Heard<'_>, channel: &str, bytes: &[u8]) {
        if let Some((_, f)) = self.messages.get(channel) {
            f(heard, bytes);
        }
    }
}

/// What a mod's `client` entry is handed.
pub struct ClientRegistrar<'a> {
    owner: String,
    hooks: &'a mut ClientHooks,
}

impl ClientRegistrar<'_> {
    pub fn owner(&self) -> &str {
        &self.owner
    }

    pub fn player_step(&mut self, wrap: player_step::Wrap) {
        self.hooks.player_step.wrap(&self.owner, wrap);
    }

    pub fn on_frame(&mut self, f: FrameFn) {
        self.hooks.frame.push((self.owner.clone(), f));
    }

    /// Takes `channel` for this mod; see `ServerRegistrar::on_message`.
    pub fn on_message(&mut self, channel: &str, f: MessageFn) -> Result<(), String> {
        if let Some((owner, _)) = self.hooks.messages.get(channel) {
            return Err(format!("the channel '{channel}' is already {owner}'s"));
        }
        self.hooks.messages.insert(channel.to_string(), (self.owner.clone(), f));
        Ok(())
    }

    /// Adds a full-screen pass over the frame. `wgsl` defines
    /// `mod_pass(colour, uv)`; see `engine::mod_pass`.
    pub fn render_pass(&mut self, name: &str, wgsl: &str) {
        self.hooks.passes.push(ModPass { owner: self.owner.clone(), name: name.to_string(), wgsl: wgsl.to_string() });
    }
}

/// Sends `bytes` on `channel` to the mod's server half. `false` when the
/// queue is full -- the same answer a transform gets.
pub fn send(net: &NetworkHandle, channel: &str, bytes: Vec<u8>) -> bool {
    // Refused here rather than sent: a server hangs up on a frame past
    // `MAX_CLIENT_FRAME_BYTES`, and a mod's oversized message would take
    // the whole connection with it. The margin is the frame's own words
    // around the bytes -- the variant, two lengths, the channel's name.
    let frame = bytes.len() + channel.len() + 64;
    let cap = primitive_shared::protocol::MAX_CLIENT_FRAME_BYTES as usize;
    if frame > cap {
        eprintln!(
            "[mods] not sending {} bytes on \"{channel}\": a server reads at most {cap} a message",
            bytes.len()
        );
        return false;
    }
    net.send(ClientMessage::Mod { channel: channel.to_string(), bytes })
}

static PROCESS_SET: std::sync::OnceLock<&'static RustModSet> = std::sync::OnceLock::new();
static PROCESS_HOOKS: std::sync::OnceLock<Arc<ClientHooks>> = std::sync::OnceLock::new();

/// Loads the game's `mods/` folder **once for the process**, at startup,
/// before the renderer: a mod's blocks have to be in the atlas the renderer
/// builds. Says what it loaded.
///
/// Per process, unlike the chains: a library is opened once whatever
/// number of clients and servers the process then starts, and every one of
/// them builds its own chains from it. Only the game's own `run` calls this;
/// a scenario hands its set to what it starts.
pub fn load_for_process(dir: &std::path::Path) -> &'static RustModSet {
    let set = *PROCESS_SET.get_or_init(|| load(dir));
    for line in &set.report {
        println!("[rust mods] {line}");
    }
    set
}

/// What `load_for_process` loaded, or none.
pub fn process_set() -> &'static RustModSet {
    PROCESS_SET.get().copied().unwrap_or(RustModSet::empty())
}

/// The game's own client's chains, built once from [`process_set`].
pub fn process_hooks() -> &'static Arc<ClientHooks> {
    PROCESS_HOOKS.get_or_init(|| {
        let hooks = ClientHooks::build(process_set());
        for line in &hooks.report {
            println!("[rust mods] {line}");
        }
        hooks
    })
}

/// The mods in the game's `mods/` folder, for a client: their stamps
/// checked against all three of this build's crates.
#[cfg(not(target_os = "android"))]
pub fn load(dir: &std::path::Path) -> &'static RustModSet {
    primitive_server::rustmod::load_dir(dir, Some(FINGERPRINT))
}

/// **No Rust mods on a phone**: a mod is a library a player drops into a
/// folder, and an APK has no such folder -- the C mods' reason, in
/// `primitive_server::logic::mods`.
#[cfg(target_os = "android")]
pub fn load(_dir: &std::path::Path) -> &'static RustModSet {
    RustModSet::empty()
}

/// Declares a Rust mod with a client half: its stamp and its entry points.
///
/// ```ignore
/// primitive::rust_mod! {
///     side: Both,
///     content: hooks::content,
///     server: hooks::server,
///     client: hooks::client,
/// }
/// ```
///
/// The name and version are the mod crate's own (`CARGO_PKG_NAME`,
/// `CARGO_PKG_VERSION`); the fingerprints are those of the copies of the
/// game's crates this mod was compiled with, which is the point.
#[macro_export]
macro_rules! rust_mod {
    (side: $side:ident $(, content: $content:path)? $(, server: $server:path)? $(, client: $client:path)? $(,)?) => {
        #[no_mangle]
        pub extern "C" fn primitive_rust_mod_stamp() -> *const $crate::rustmod::Stamp {
            static STAMP: $crate::rustmod::Stamp = $crate::rustmod::Stamp::new(
                env!("CARGO_PKG_NAME"),
                env!("CARGO_PKG_VERSION"),
                $crate::rustmod::Side::$side,
                $crate::rustmod::SERVER_FINGERPRINT,
                $crate::rustmod::FINGERPRINT,
            );
            &STAMP
        }
        $crate::rustmod::__rust_mod_common!($(content: $content,)? $(server: $server,)?);
        $(
            /// # Safety
            /// Called by the host with its registrar, once a client.
            #[no_mangle]
            pub unsafe extern "C" fn primitive_rust_mod_client(r: *mut ::std::ffi::c_void) {
                $client(&mut *(r as *mut $crate::rustmod::ClientRegistrar<'_>))
            }
        )?
    };
}

/// A mod compiled into this process, for a scenario: what `rust_mod!`
/// exports, as a `RustMod`.
#[macro_export]
macro_rules! in_process_rust_mod {
    (name: $name:expr, version: $version:expr, side: $side:ident
        $(, content: $content:path)? $(, server: $server:path)? $(, client: $client:path)? $(,)?) => {
        $crate::rustmod::in_process_mod!(
            name: $name, version: $version, side: $side
            $(, content: $content)? $(, server: $server)?
            $(, client: ($crate::rustmod::ClientRegistrar<'_>, $client))?
        )
    };
}

#[cfg(test)]
#[path = "rustmod_tests.rs"]
mod tests;
