//! The Primitive server, as a library.
//!
//! Shape of the process:
//! - an **accept loop** (this file), which does nothing but hand new
//!   sockets to `connection::handle_connection`;
//! - **three tasks per connected client** (reader / writer / chunk pump,
//!   see `connection`);
//! - one **tick loop**, which is where everything that scales with player
//!   count lives: sampling player positions, building per-player
//!   interest-filtered snapshots, keepalives and timeouts;
//! - background **autosave** and **stats** tasks.
//!
//! The tick loop is deliberately the only place that touches all players
//! at once, and it does exactly one pass over them per tick. Movement is
//! not relayed message-by-message any more: a client sending 30 updates a
//! second no longer causes 30 broadcasts a second to everyone else, it
//! just changes what the next snapshot says.
//!
//! ## Why a library and not just a binary
//!
//! Singleplayer is this same server, started in-process by the client on
//! the loopback interface. That is a deliberate choice over the usual
//! alternative -- a second, simpler, offline code path inside the client
//! -- because a second code path is a second set of physics, a second
//! world generator and a second falling-sand simulation, and they drift.
//! Here there is exactly one implementation of the world, and
//! singleplayer differs from multiplayer only in who owns the process.
//!
//! [`start`] is the entry point either way: [`RunOptions::standalone`]
//! for the `primitive_server` binary, [`RunOptions::embedded`] for the
//! client. See [`Server`] for the handle it hands back.

// The two layers the server is built out of, each a directory with its
// own `mod.rs` saying what belongs in it:
//
//   net    -- sockets, framing, and who is on the other end
//   logic  -- the rules the server is authoritative about
//
// `settings` belongs to neither: it is read once at startup and both
// layers consult it. This file is the third thing -- the process
// itself: the accept loop, the tick loop, and the wiring between them
// (the last two in the files declared below the re-exports).
//
// And `admin`, first of all and with its macros: what the console sees and
// does, for a mod that is not the console -- the log kept, a command
// channel, the players, the counters, the bans, the backups. First because
// `say!`, the `println!` that also keeps the line, is used by everything
// declared after it.
#[macro_use]
pub mod admin;
pub mod logic;
pub mod net;
pub mod settings;
// The short way in, and the owner's own rules written in it. Neither is a
// layer: `game` is a facade over both of the above, and `my_rules` is the
// one file in the crate meant to be edited by somebody who has not read
// the rest. See `game` for why it exists beside the mods and the plugins.
pub mod game;
pub mod my_rules;
// Native Rust mods: the loader, the door, the chains. Not behind the `mods`
// feature, because the chains live on every `Context` -- a server on a phone
// has them too, all of them the game's own functions. Only the loader is.
pub mod rustmod;
/// Everything beside the world that is written to a file, in one list
/// walked by the autosave, `/save` and a clean stop alike. See `stores`.
mod stores;

// The old flat paths, kept because they are this crate's public surface:
// the client and the tests say `primitive_server::items`, and moving a
// file inside the crate is not a reason to break them.
pub use logic::{
    animals, anticheat, carrion, chunkgen, climate, commands, containers, drying, falling, felling,
    fire, growth, peat, walls,
    items, lightning, plugins, profiles, rafts, horses, rng, simulation, smelting, survival, water, weather,
    world,
};
#[cfg(feature = "mods")]
pub use logic::mods;
pub use net::players;

// The process's own parts, each a file beside this one: the tick loop,
// the saves, the console and the door, and the events extensions hear.
// Then `acts`, which settles what players do and what happens to them --
// the handlers `net::connection` calls, grouped by what they touch.
//
// These were all one file once, and everything in them still shares
// one namespace: each module glob-imports the crate root and the
// crate root glob-re-exports each module, so `crate::open_chest` and
// `primitive_server::run_command` are where they always were. A new
// handler goes in the module whose question it answers, not here.
mod acts;
mod console;
mod events;
mod saving;
mod tick;
pub mod tick_split;

pub use console::*;
pub(crate) use events::*;
pub(crate) use saving::*;
pub use tick::*;
pub(crate) use acts::{
    breaking::*, burning::*, calls::*, chests::*, churning::*, corpses::*, creatures::*, fishing::*, grinding::*, hands::*,
    roasting::*, sharpening::*, sleep::*, trail::*, vitals::*, wearing::*,
};
pub use acts::crafting::*;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::net::TcpListener;

use primitive_shared::protocol::{
    BlockChange, DisconnectReason, PlayerId, PlayerState, ServerMessage, Side,
};
use primitive_shared::types::ChunkPos;

use players::Registry;
use settings::ServerSettings;
use world::World;

/// World clock driving the day/night cycle. Every client derives sun
/// direction, sky colour and skylight strength from this, so everyone
/// sees the same sky at the same moment -- lighting is server-synced
/// state, not a local animation.
pub struct WorldClock {
    /// The tick the clock was last set at, and what it read then -- in
    /// *days*, whole days included, never wrapped. `/time` rebases both
    /// rather than nudging a running counter, so the clock keeps advancing
    /// smoothly from wherever it was set to. The wrap happens in
    /// `time_of_day`, at the last moment, because the seasons
    /// (`primitive_shared::season`) are a function of the day count and
    /// a clock that forgot its days at midnight left every world on day
    /// zero for ever: the seasonal offset climbed through each day and
    /// fell back at midnight, so mornings were colder than evenings by a
    /// few degrees and winter never came. `f64` because a day is 900
    /// seconds and a world can run for years of them.
    ///
    /// **Counted in ticks, and it was counted by the wall.** The origin was
    /// an `Instant`, so the hour went on moving whatever the tick loop did:
    /// through a held world (`Server::set_paused` says "no clock", and the
    /// clock ran), through a scenario whose ticks are its frames
    /// (`RunOptions::ticks_by_hand`), and on a server too slow for its own
    /// tick rate. Hunger, growth, fires and the weather are all billed by
    /// the tick; the sun was the one thing that was not, so a phone taken
    /// out of a pocket after ten minutes found the same food in the belly
    /// and a third of a day gone from the sky. A tick is the world's unit
    /// of time, and the hour is now one more thing it moves.
    origin: std::sync::Mutex<(u64, f64)>,
    day_length_seconds: f32,
    /// One tick, in days: the length of a tick over the length of a day.
    days_per_tick: f64,
    tick: AtomicU64,
    /// How many times the clock has been *set* rather than run -- `/time`,
    /// a night slept through, a mod, a scenario's calendar. Sent with every
    /// `TimeSync` (`ServerMessage::TimeSync::jumps`) so a client can tell a
    /// hand on the clock from its own drift: the one is taken at once, the
    /// other eased. See `Sky::on_time_sync` on the client.
    jumps: std::sync::atomic::AtomicU32,
}

impl WorldClock {
    /// `start_world_days` is the world's age in days with the hour in
    /// the fraction -- what `stores::clock` wrote -- and a plain
    /// hour-of-day from an older save reads as day zero, which is what it
    /// always was.
    fn new(start_world_days: f32, day_length_seconds: f32, tick_rate_hz: f32) -> Self {
        Self {
            origin: std::sync::Mutex::new((0, f64::from(start_world_days))),
            day_length_seconds,
            days_per_tick: 1.0 / (f64::from(tick_rate_hz.max(1e-3)) * f64::from(day_length_seconds.max(1e-3))),
            tick: AtomicU64::new(0),
            jumps: std::sync::atomic::AtomicU32::new(0),
        }
    }

    /// What the clock reads, for every client at once: the hour, the
    /// calendar, the tick it was read at and how many times it has been set.
    /// One constructor for the periodic sync and every jump, so none of
    /// them can leave a field out.
    pub fn sync(&self) -> ServerMessage {
        ServerMessage::TimeSync {
            tick: self.tick(),
            time_of_day: self.time_of_day(),
            world_days: self.world_days(),
            jumps: self.jumps(),
        }
    }

    /// How many times the clock has been set rather than run. See `jumps`.
    pub fn jumps(&self) -> u32 {
        self.jumps.load(Ordering::Acquire)
    }

    /// 0.0 = midnight, 0.5 = noon.
    pub fn time_of_day(&self) -> f32 {
        self.world_days_f64().rem_euclid(1.0) as f32
    }

    /// The world's age in days, with the hour of the day in the fraction:
    /// what the seasons read (`primitive_shared::season::Season::at`).
    pub fn world_days(&self) -> f32 {
        self.world_days_f64() as f32
    }

    fn world_days_f64(&self) -> f64 {
        let origin = *self.origin.lock().unwrap_or_else(|e| e.into_inner());
        self.days_from(origin)
    }

    fn days_from(&self, (set_at, base): (u64, f64)) -> f64 {
        base + self.tick().saturating_sub(set_at) as f64 * self.days_per_tick
    }

    /// Jumps the world clock (the `/time` command).
    /// Sets the hour and keeps the day: `/time night` is a change of
    /// hour, not a journey through the calendar.
    pub fn set_time_of_day(&self, time_of_day: f32) {
        let mut origin = self.origin.lock().unwrap_or_else(|e| e.into_inner());
        let days = self.days_from(*origin);
        *origin = (self.tick(), days.floor() + f64::from(time_of_day.rem_euclid(1.0)));
        self.jumps.fetch_add(1, Ordering::AcqRel);
    }

    /// Moves the calendar to `world_days`, the hour in the fraction: a
    /// scenario's way to a winter, and to the week after it, without living
    /// through them. Every system that reads the days (`Animals::calendar`,
    /// the seasons) sees the jump as days that went by, the way a night
    /// slept through is.
    pub fn set_world_days(&self, world_days: f32) {
        *self.origin.lock().unwrap_or_else(|e| e.into_inner()) = (self.tick(), f64::from(world_days));
        self.jumps.fetch_add(1, Ordering::AcqRel);
    }

    pub fn day_length_seconds(&self) -> f32 {
        self.day_length_seconds
    }

    pub fn tick(&self) -> u64 {
        self.tick.load(Ordering::Relaxed)
    }

    fn advance(&self) -> u64 {
        self.tick.fetch_add(1, Ordering::Relaxed) + 1
    }
}

#[derive(Default)]
pub struct Metrics {
    pub messages_in: AtomicU64,
    pub chunks_sent: AtomicU64,
    pub block_edits: AtomicU64,
    pub snapshots_sent: AtomicU64,
    pub kicks: AtomicU64,
    pub anticheat_flags: AtomicU64,
    pub falling_entities: AtomicU64,
    pub ticks: AtomicU64,
    pub tick_overruns: AtomicU64,
    /// Microseconds actually spent *inside* a tick, summed.
    ///
    /// **Because "the tick rate is low" is not an answerable complaint
    /// without it.** A loop that is late is either doing too much or
    /// waiting badly, and those have opposite fixes; `tick_overruns`
    /// cannot tell them apart because it only fires when a tick exceeds
    /// the *whole* interval, which is a state a server reaches long
    /// after it has started running slow. Divided by `ticks` in the
    /// stats line, this says which half the time went to.
    pub tick_busy_micros: AtomicU64,
    /// How long the last save held the game still, in microseconds: the
    /// pause `stores::save_stores` takes its picture in. Kept because a pause
    /// nobody can see is a pause nobody notices growing.
    pub save_pause_us: AtomicU64,
    /// Bytes read from players and written to them, framing included:
    /// what a panel draws as the network's in and out. Counted where a frame
    /// is read or written whole, so it is one add a frame and no more.
    pub bytes_in: AtomicU64,
    pub bytes_out: AtomicU64,
    /// The tick's time phase by phase, when `PRIMITIVE_TICK_SPLIT=1` asked
    /// for it. See `tick_split`.
    pub tick_split: tick_split::TickSplitTotals,
}

pub struct Context {
    pub settings: ServerSettings,
    /// How this instance was started. Carried here so the code that
    /// logs (connection churn, chat, anti-cheat flags) can stay quiet
    /// for an embedded server, whose stdout belongs to the game.
    pub options: RunOptions,
    pub world: Arc<World>,
    /// **The depth of snow held round the players**, in eighths, or
    /// [`SNOW_NOT_HELD`] for the weather's own: `PRIMITIVE_SNOW_LAYERS`, or a
    /// scenario's [`Server::hold_snow_depth`]. An atomic the tick reads
    /// before each snowfall pass, because the snowfall itself is a local of
    /// the tick (`logic::snowfall`).
    pub snow_held: std::sync::atomic::AtomicU8,
    /// Falling-block simulation. A plain mutex: it's touched once per
    /// tick and once per block edit, so contention is a non-issue and a
    /// lock-free structure would be complexity for nothing.
    pub falling: std::sync::Mutex<falling::FallingBlocks>,
    /// Trees on their way down: cleared from the stump, their logs not yet
    /// written (`land_trees`). See `fall` in the shared crate.
    pub tree_falls: std::sync::Mutex<Vec<TreeComingDown>>,
    /// Every other cell-watching mechanic, stepped on the same tick and
    /// broadcast through the same path.
    ///
    /// Water is registered here, which is what the registry was built
    /// for: sand keeps its own field because the entity replication path
    /// asks it directly for what is in the air, and everything after it
    /// is a `CellMechanic` and a `register` call rather than another
    /// loop wired into the tick by hand. Fire that spreads and grass
    /// that creeps would land the same way. See `logic::simulation`.
    pub mechanics: std::sync::Mutex<simulation::Mechanics>,
    /// Water spilled out of a broken barrel or a knocked-over jug, timed
    /// until it soaks away. See `logic::water::spill` and `tip_out_water`.
    pub spills: std::sync::Mutex<water::Spills>,
    /// Dropped stacks lying in the world. Same reasoning as `falling`.
    pub items: std::sync::Mutex<items::Items>,
    /// What is burning, and for how much longer.
    ///
    /// Its own field rather than a `CellMechanic` in the registry above,
    /// for the reason sand has one: three other paths ask it questions
    /// directly. Crafting asks whether there is a fire within reach,
    /// the use gesture lights and feeds one, and the save asks for its
    /// contents -- and a mechanic inside the registry is, by design,
    /// something nobody can reach except through `step`.
    pub fires: std::sync::Mutex<fire::Fires>,
    /// What is in every pit kiln and log pile, and how long each has left
    /// to burn. A field for the fires' reason: the use gesture builds and
    /// lights them, the break path spills them, the tick burns them and
    /// the save writes them. See `logic::pits`.
    pub pits: std::sync::Mutex<crate::logic::pits::Pits>,
    /// Wood that has caught from a fire, the smoke in closed rooms, the soot
    /// on ceilings and the standing torches' wads. A field for the fires'
    /// reason: the tick hands it the fire map's hearths and the players, the
    /// breath asks it about smoke, the resin gesture relights a torch and
    /// the save writes it. See `logic::wildfire`.
    pub wildfire: std::sync::Mutex<crate::logic::wildfire::Wildfire>,
    /// The ground moving on its own: the soak of the hills, the warnings
    /// standing, the dug halls being watched. A field and not a tick local,
    /// for the wildfire's reason: every dig reaches it (`notify_mechanics`),
    /// `/quake` and `/events` reach it, and the save writes it. See
    /// `logic::upheaval`.
    ///
    /// **Lock order: this one, then `falling`, never the other way.** The
    /// look at the ground (`step_upheaval`) holds this and takes the falling
    /// blocks to throw a slope's earth into the air; and every edit reaches
    /// this through `notify_mechanics`. So nothing may call
    /// `notify_mechanics` -- or anything else that takes this lock -- while
    /// it holds `falling`: let the falling blocks go first, as every edit
    /// path does. Two of them did not (a plugin's `SetBlock` and
    /// `SpawnFallingBlock`, and a player's placement), and on a dedicated
    /// server, where those run on connection tasks beside the tick, that is
    /// two threads waiting on each other for ever.
    /// `no_edit_path_tells_the_mechanics_while_holding_the_falling_blocks`
    /// reads the source for it.
    pub upheaval: std::sync::Mutex<crate::logic::upheaval::Upheaval>,
    /// Which room each player stands in, cached, and the warmth each room
    /// holds from its fire. Taken on the warmth's sample only, never under
    /// another lock. See `logic::shelters`.
    pub shelters: std::sync::Mutex<crate::logic::shelters::Shelters>,
    /// Bushes waiting to fill again. Same reasoning: the tick loop has
    /// to hand it the player positions its sample walks out from.
    pub growth: std::sync::Mutex<growth::Growth>,
    /// How old every carcass in the world is. A field rather than a
    /// mechanic for the fires' reason: the rot clock drives it, the
    /// save asks for it, and what it produces is items on the ground,
    /// which needs the item store the registry cannot reach.
    pub carrion: std::sync::Mutex<carrion::Carrion>,
    /// Where the players live, and the clocks the rats come out on. A
    /// field and not a local of the tick, which it was until the map had
    /// to be saved: the tick warms it, the save writes it, and a local is
    /// something only the tick can reach. See `logic::vermin`.
    pub vermin: std::sync::Mutex<logic::vermin::Vermin>,
    /// Where the fish traps are, and whose line is in the water. A field for
    /// the carrion's reason: the rot clock fills the traps, the use gesture
    /// empties them and casts, the tick lands the lines and the save writes
    /// the list. See `logic::fishing`.
    pub fishing: std::sync::Mutex<crate::logic::fishing::Fishing>,
    /// Everything alive that is not a player.
    pub animals: std::sync::Mutex<animals::Animals>,
    /// Rafts on the water. A field for the fires' reason: the tick moves
    /// them, three gestures and a blow act on them, the entity snapshot and
    /// the save both ask for them. See `logic::rafts`.
    pub rafts: std::sync::Mutex<rafts::Rafts>,
    /// Arrows in the air and stuck in things. See `logic::arrows`.
    pub arrows: std::sync::Mutex<logic::arrows::Arrows>,
    /// The prints in snow, sand, mud and earth: who left them, and who is
    /// sent them. Never saved. See `logic::tracks`.
    pub tracks: std::sync::Mutex<logic::tracks::Tracks>,
    /// The weather, for the whole world. See `logic::weather`.
    pub sky: std::sync::Mutex<weather::Sky>,
    /// The clock on the next bolt. Its own field beside the sky rather
    /// than a member of it, because the sky is a state and this is an
    /// event: `Sky` is asked its weather by a dozen passes a tick and
    /// this is stepped by one of them. See `logic::lightning`.
    pub storm: std::sync::Mutex<lightning::Storm>,
    /// What is inside the chests **and the hearths**. One store: a
    /// hearth is a container, and everything written for chests --
    /// opening, moving, spilling on break, saving -- applies to it
    /// unchanged. What differs is which slots take what, and that is
    /// `primitive_shared::hearth`.
    pub chests: std::sync::Mutex<containers::Chests>,
    /// Hides on racks, and how far along each of them is.
    ///
    /// Its own field rather than a `CellMechanic`, for the reason the
    /// fires have one: three paths ask it questions directly -- the use
    /// gesture puts a skin on and takes leather off, the break path
    /// spills what was on a rack that is gone, and the save asks for its
    /// contents. A mechanic inside the registry is, by design, something
    /// nobody can reach except through `step`.
    pub drying: std::sync::Mutex<drying::Drying>,
    /// Sods of peat set down on the ground to dry, and how far along each
    /// is (`logic::peat`). Beside the racks and saved with them: the same
    /// kind of wait, in the same weather, on the same slow clock.
    pub peat: std::sync::Mutex<peat::Peat>,
    /// Daub and cob drying on the walls they were laid on, and how far along
    /// each is (`logic::walls`): the peat's weather, and its file beside it.
    pub walls: std::sync::Mutex<walls::Walls>,
    /// What is buried where (`logic::caches`): the one list on this server
    /// that no path to a client ever reads. A field for the fires' reason:
    /// the placement buries into it, the break digs out of it, the tick
    /// sweeps it, the rot ages it and the save writes it.
    pub caches: std::sync::Mutex<logic::caches::Caches>,
    /// How far along each burning hearth is. Not saved: see
    /// `logic::smelting`.
    pub smelting: std::sync::Mutex<smelting::Smelting>,
    /// How many strokes each mortar being pounded has had. Not saved: see
    /// `logic::mortars`.
    pub mortars: std::sync::Mutex<logic::mortars::Mortars>,
    /// How far each side of every piece on a spit is roasted. Not saved:
    /// see `logic::spits`.
    pub spits: std::sync::Mutex<logic::spits::Spits>,
    /// The dry turns in a run at each grindstone whose trough is empty: what
    /// draws a steeled edge's temper (`grindstone::DRY_TURNS_TO_SPOIL`).
    /// Not saved, for the mortars' reason: a run is seconds long.
    pub dry_turns: std::sync::Mutex<std::collections::HashMap<(i32, i32, i32), u32>>,
    /// Native mods. One mutex around the host for the reason the
    /// plugins have one: a hook is short, and two mods running
    /// concurrently would make every mod author reason about data races
    /// in somebody else's code.
    ///
    /// **Never held while a mod is called.** See `logic::mods` -- a
    /// handler that calls back into the host while the caller holds this
    /// would deadlock, and calling back into the host is the whole point
    /// of the API.
    #[cfg(feature = "mods")]
    pub mods: std::sync::Mutex<mods::ModHost>,
    /// **The Rust mods' chains and lists** (`rustmod`), built once from
    /// `options.rust_mods` and never changed: read without a lock on every
    /// transform, every chunk and every tick. Empty, every chain is the
    /// game's own function.
    pub rust: rustmod::ServerHooks,
    /// Scripted plugins. One mutex around the whole host: hooks are
    /// short, and running two scripts concurrently would make plugin
    /// authors reason about data races in a scripting language.
    pub plugins: std::sync::Mutex<plugins::PluginHost>,
    /// The owner's rules (`my_rules`, through `game::On`).
    ///
    /// **Read for as long as it takes to clone the `Arc`, and never held
    /// while a rule runs** -- the mods' rule, for the mods' reason: a rule
    /// may do anything, including what makes another rule run, and a
    /// rule that met this lock on its own stack would wait for itself.
    /// See `game::rules`.
    pub rules: std::sync::RwLock<Arc<game::On>>,
    /// Who has played here, and what they had when they left. Keyed by
    /// UUID; see `profiles`.
    pub profiles: std::sync::Mutex<profiles::Profiles>,
    /// Players' passwords and their devices' keys, as hashes. See
    /// `logic::credentials`.
    pub credentials: Arc<logic::credentials::Credentials>,
    /// Who is at the door and not yet let in. See `net::gate`.
    pub gate: Arc<net::gate::Gate>,
    /// Plugins' password errands under way, one a player. See
    /// `logic::password_jobs`.
    pub password_jobs: logic::password_jobs::InFlight,
    /// What the server is known by: the permanent half of every
    /// connection's handshake. See `primitive_shared::secure`.
    pub server_key: primitive_shared::secure::ServerKey,
    /// The server's own password, hashed, or `None` for an open door.
    /// From `settings.server_password_hash`, or hashed at start from a
    /// plain `server_password` a test or an embedding handed in.
    pub server_password: Option<String>,
    /// Where terrain comes from: a priority queue and a small pool of
    /// threads, shared by every player. See `logic::chunkgen` for what
    /// it replaced and why.
    pub chunks: Arc<chunkgen::ChunkService>,
    pub registry: Arc<Registry>,
    pub clock: Arc<WorldClock>,
    pub metrics: Arc<Metrics>,
    /// **What the console sees and does, for whoever else asks**: the log
    /// kept, the command inbox, the bans, the last keepalive's clock. See
    /// `admin`.
    pub admin: admin::Admin,
    /// Where the world is saved; `None` disables persistence.
    pub world_dir: Option<PathBuf>,
    /// Set by `/stop`, by Ctrl-C, and by the client leaving a
    /// singleplayer world.
    ///
    /// A `watch` channel rather than a `Notify`, because `Notify` only
    /// wakes tasks that are *already* waiting: a stop that arrives
    /// between spawning the accept loop and its first poll would be
    /// dropped on the floor, and the server would never come down. A
    /// watch channel holds the value, so the race has no window --
    /// which matters most for the shortest-lived servers of all, the
    /// ones a test starts and immediately stops.
    shutdown: tokio::sync::watch::Sender<bool>,
    pub started: Instant,
    /// The embedded server is held still because its only player cannot
    /// be there -- the Android activity went into the background, or the
    /// desktop window stopped drawing. See `Server::set_paused`.
    pub paused: std::sync::atomic::AtomicBool,
    /// **The still moment a save is taken in** (`stores::Still`): every
    /// message and every tick is handled inside it, and a save takes its
    /// picture of every store when nothing is half done.
    pub still: stores::Still,
    /// A test's simulated sleep, taken by the tick loop on its next tick.
    /// See `Server::stall_tick_loop_for`.
    stall: std::sync::Mutex<Option<Duration>>,
    /// A test's late timer: every wake of the tick loop comes this many
    /// microseconds after the tick was due, the way a loaded machine's
    /// scheduler hands the thread back. See `Server::wake_every_tick_late_by`.
    late_wake_us: AtomicU64,
    /// Present only when the ticks are somebody else's to hand out. See
    /// [`TickPacer`].
    pacer: Option<TickPacer>,
}

/// **The tick loop's clock, taken out of the wall and given to the
/// caller.** With one of these installed the loop runs a tick when it is
/// asked for one and not a tick more; without it, nothing changes and
/// the interval is still the wall's.
///
/// Why it exists: a scenario (`primitive_client::scenario`) is a real
/// client playing a real server, and it counts its own time in frames.
/// Left to the wall, the two clocks are the same only on an idle
/// machine: put half a dozen builds beside it and the client's sixty
/// frames take three seconds of wall while the server ticks sixty times
/// into them, so the world ages three times as fast as the player does.
/// What that looked like was a handful of scenarios out of seventy going
/// red per run, never the same ones -- a downed player who "died before
/// the clock ran out", a horse that threw its rider before the rider had
/// finished getting on. Tied to the frames instead, the simulation is
/// the same length on a free machine and a loaded one, and only the wall
/// time the whole run takes differs.
///
/// Rejected: making the scenario's own waits longer. A timeout raised
/// until it is never hit is not a fixed test, it is a slower flaky one --
/// and it does nothing at all about the *other* direction, a world that
/// has aged further than the player by the time the assertion is read.
///
/// Rejected: a virtual clock inside the server, with every `Instant::now`
/// behind it. That is the pure answer and it is the whole server: the
/// anticheat, the item despawns, the keepalives and every mod's idea of
/// time. This moves one number -- how often the tick body runs -- and
/// the tick body already steps by `tick_duration` and not by what the
/// wall says passed.
struct TickPacer {
    /// Ticks asked for and not yet run. A semaphore because the tick
    /// loop waits for one *asynchronously*: a condvar here would park a
    /// runtime worker thread between ticks.
    asked: tokio::sync::Semaphore,
    /// Ticks the loop has finished, and a way for a caller on an
    /// ordinary thread to wait for the number to reach what it asked
    /// for. A condvar here for the mirror image of the reason above: the
    /// waiter is `Scenario::frame`, which is not async at all.
    done: std::sync::Mutex<u64>,
    grew: std::sync::Condvar,
}

impl TickPacer {
    fn new() -> Self {
        Self {
            asked: tokio::sync::Semaphore::new(0),
            done: std::sync::Mutex::new(0),
            grew: std::sync::Condvar::new(),
        }
    }

    fn finished_one(&self) {
        *self.done.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        self.grew.notify_all();
    }
}

/// Counts the tick as run however the loop's iteration ends -- including
/// the `continue` a paused server takes. A tick that was asked for and
/// silently not counted is a caller waiting for a number that will never
/// come, which is a hang rather than a failure.
struct TickFinish<'a>(&'a TickPacer);

impl Drop for TickFinish<'_> {
    fn drop(&mut self) {
        self.0.finished_one();
    }
}

impl Context {
    /// Asks everything watching to wind up. Idempotent.
    ///
    /// `send_replace`, not `send`: `send` reports an error *and leaves
    /// the value unchanged* when no receiver happens to be alive at that
    /// instant. Receivers here are created on demand inside
    /// `shutdown_requested`, so whether one exists depends on exactly
    /// where the accept loop is in its `select!` -- and a stop that
    /// landed in the gap was silently discarded, leaving a server that
    /// could never be shut down. `send_replace` always stores the value.
    pub fn request_shutdown(&self) {
        self.shutdown.send_replace(true);
    }

    pub fn is_shutting_down(&self) -> bool {
        *self.shutdown.borrow()
    }

    /// Resolves as soon as shutdown has been requested -- including when
    /// it was requested before this was ever called.
    pub async fn shutdown_requested(&self) {
        let mut receiver = self.shutdown.subscribe();
        // `subscribe` marks the current value as seen, so a shutdown
        // that already happened has to be caught here rather than by
        // `changed()`, which would wait for a *second* one.
        if *receiver.borrow_and_update() {
            return;
        }
        let _ = receiver.changed().await;
    }
}

/// How a particular server instance should behave around the edges: the
/// things that differ between "an operator ran the binary" and "the game
/// started a world for one player".
#[derive(Debug, Clone, Copy)]
pub struct RunOptions {
    /// Load and run scripted plugins. Off for singleplayer -- see the
    /// `plugins` module for why that isn't just a policy choice but a
    /// compile-time one as well.
    pub plugins: bool,
    /// Load native mods.
    ///
    /// **A switch of its own, and it used to be the plugins'.** Until
    /// singleplayer grew mods, one `if options.plugins` gated both, and
    /// that was fine for exactly as long as the answer was the same for
    /// both. It is not any more: a local world runs no scripting engine
    /// -- it does not even link one -- and does load mods, because the
    /// person who put a folder in `mods/` on their own machine meant
    /// it. Two questions, two answers, two fields.
    pub mods: bool,
    /// Everyone who joins is an operator.
    ///
    /// On for a world running inside the game client, and the argument
    /// is the one already written down beside
    /// `profiles::Profiles::is_operator` for the console: the person
    /// holding the keyboard the server runs under can already do
    /// anything a `/deop` would take away. A singleplayer world is that
    /// person's own machine, bound to loopback, with nobody else able
    /// to reach it -- and without this, the mods that this same change
    /// just made loadable would all refuse the only player there is,
    /// because operator-only is the sane default for a mod that can
    /// hand out flight or run commands.
    pub local_operator: bool,
    /// A world running inside the game for its one player, whatever
    /// `local_operator` says. Only what a refusal says hangs on it: off,
    /// `local_operator` is the world's «команды и тестирование» switch
    /// turned off, and the refusal names the switch.
    pub local_world: bool,
    /// Read operator commands from stdin. A server embedded in the game
    /// client must not, or it would steal the terminal from the client.
    pub console: bool,
    /// Print the startup banner and the periodic stats line.
    pub logging: bool,
    /// The tick loop waits to be asked rather than watching the wall.
    /// Off everywhere a person plays; see [`TickPacer`] and
    /// [`Server::ask_for_ticks`].
    pub ticks_by_hand: bool,
    /// **The native Rust mods this server runs** (`rustmod`), already
    /// loaded: what a client hands the world it embeds, so a mod is opened
    /// once per process and both halves of it come from the one library.
    /// `None` is "load them yourself from `mod_dir`", which is what the
    /// standalone binary does.
    ///
    /// A `&'static` because a mod set is never unloaded (see
    /// `rustmod::RustModSet`), and because it keeps this struct `Copy`.
    pub rust_mods: Option<&'static rustmod::RustModSet>,
}

impl RunOptions {
    /// The `primitive_server` binary: everything on.
    ///
    /// Nobody is an operator here until somebody says so: a shared
    /// server is exactly the case the permission system exists for.
    pub fn standalone() -> Self {
        Self {
            plugins: true,
            mods: true,
            local_operator: false,
            local_world: false,
            console: true,
            logging: true,
            ticks_by_hand: false,
            rust_mods: None,
        }
    }

    /// A world running inside the game client: no plugins, no console,
    /// and quiet, because its stdout is the player's -- but **with
    /// mods**, and with the only player holding operator rights.
    pub fn embedded() -> Self {
        Self {
            plugins: false,
            mods: true,
            local_operator: true,
            local_world: true,
            console: false,
            logging: false,
            ticks_by_hand: false,
            rust_mods: None,
        }
    }

    /// The same, but **the tick loop runs a tick when it is asked to**.
    /// For a harness that keeps its own clock -- see [`TickPacer`] for
    /// which harness, and what goes wrong without it.
    #[doc(hidden)]
    pub fn ticks_by_hand(self) -> Self {
        Self { ticks_by_hand: true, ..self }
    }
}

#[cfg(test)]
mod run_options_tests {
    use super::*;

    /// Somebody who joins arrives with their name.
    ///
    /// The contract has promised `text` on this event since 1.0 and the
    /// host quietly did not fill it, so every mod that greeted a player
    /// by name greeted an empty string -- which looks exactly like a
    /// working mod until you read what it printed. Asserted here rather
    /// than trusted, because nothing else fails when it is wrong.
    #[cfg(feature = "mods")]
    #[test]
    fn a_player_who_joins_or_leaves_brings_their_name_with_them() {
        use primitive_modapi::Event;
        let named = [
            plugins::Value::Int(7),
            plugins::Value::Text("Иван".to_string()),
        ];
        for event in [
            Event::PlayerJoined,
            Event::PlayerLeft,
            Event::PlayerChat,
            Event::PlayerDied,
        ] {
            let data = native_payload(event, &named, &[], "");
            assert_eq!(data.player, 7, "{event:?}");
            assert_eq!(
                unsafe { data.text.as_str() },
                "Иван",
                "{event:?} lost the name it was handed"
            );
        }
    }

    #[test]
    fn a_local_world_loads_mods_and_still_runs_no_scripts() {
        // The two used to be one flag, and this is the test that says
        // why they are not. A plugin is a script the *operator* of a
        // shared server installs for players who did not ask for it; a
        // mod on a local world is a folder the player put there on
        // their own machine. Singleplayer wants the second and not the
        // first -- and cannot have the first anyway, because the client
        // does not link a scripting engine at all.
        let local = RunOptions::embedded();
        assert!(local.mods, "a local world must load mods");
        assert!(!local.plugins, "a local world must not run scripts");

        let shared = RunOptions::standalone();
        assert!(shared.mods && shared.plugins, "a server runs both");
    }

    #[test]
    fn the_only_player_in_a_local_world_is_an_operator_and_nobody_on_a_server_is() {
        // Without the first half, every mod that defaults to
        // operator-only -- which is every mod that can hand out flight
        // or run a command, and it should be -- refuses the only player
        // there is, in the world that was just made able to load it.
        //
        // Without the second half, the same line would hand operator
        // rights to everyone who ever joined a public server, which is
        // the exact opposite failure and a much worse one.
        assert!(RunOptions::embedded().local_operator);
        assert!(!RunOptions::standalone().local_operator);
    }

    /// A world opened to the network (`Server::open_to_network`): its own
    /// player, over loopback, is the operator the switch makes; a guest from
    /// the house's network is not, and is watched by the anticheat the
    /// world's own player is spared. A shared server makes nobody an
    /// operator by a switch.
    #[test]
    fn in_a_world_opened_to_the_network_only_the_host_is_an_operator_by_the_switch_and_a_guest_is_watched() {
        let host: SocketAddr = "127.0.0.1:50000".parse().unwrap();
        let guest: SocketAddr = "192.168.1.23:50000".parse().unwrap();
        let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
        assert!(host_by_switch(&ctx, host));
        assert!(!host_by_switch(&ctx, guest), "a guest on the network is an operator by the world's switch");
        let off = ServerSettings {
            anticheat: crate::settings::AntiCheatSettings { enabled: false, ..Default::default() },
            ..ServerSettings::default()
        };
        let ctx = test_context(off.clone(), RunOptions::embedded());
        assert!(!net::connection::guest_watched(&ctx, host).enabled, "the host's own client is watched");
        assert!(net::connection::guest_watched(&ctx, guest).enabled, "a guest's client is not watched");
        let ctx = test_context(off, RunOptions::standalone());
        assert!(!net::connection::guest_watched(&ctx, guest).enabled, "a shared server's own setting was overruled");
        assert!(!host_by_switch(&ctx, host));
    }

    /// The second door opens, answers a knock, and asked again is the same
    /// door.
    #[test]
    fn a_world_opened_to_the_network_listens_there_and_opening_it_twice_is_one_door() {
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            let settings = ServerSettings { bind_addr: "127.0.0.1:0".to_string(), world_dir: String::new(), ..ServerSettings::default() };
            let mut server = start(settings, RunOptions::embedded()).await.expect("the world starts");
            assert_eq!(server.network_address(), None);
            let open = server.open_to_network(0).await.expect("the world opens");
            assert!(open.ip().is_unspecified() && open.port() != 0, "{open}");
            assert_eq!(server.open_to_network(0).await.unwrap(), open, "a second door was opened");
            tokio::net::TcpStream::connect(("127.0.0.1", open.port())).await.expect("nobody answers at the open door");
            server.stop().await;
        });
    }

    #[test]
    fn the_startup_warning_names_every_operator_without_a_password_and_no_one_else() {
        // No world folder: a password set here must not land in one.
        let settings = ServerSettings { world_dir: String::new(), ..ServerSettings::default() };
        let ctx = test_context(settings, RunOptions::standalone());
        {
            let mut profiles = ctx.profiles.lock().unwrap();
            for name in ["Boss", "Guarded", "Plain"] {
                profiles.restore(name, (0.0, 100.0, 0.0), crate::logic::survival::MAX_HEALTH);
            }
            profiles.set_operator("Boss", true);
            profiles.set_operator("Guarded", true);
        }
        ctx.credentials.set_password("guarded", "a-long-one").unwrap();
        assert_eq!(operators_without_passwords(&ctx), vec!["Boss".to_string()]);
    }

    #[test]
    fn a_local_world_with_its_commands_off_refuses_them_and_names_the_switch() {
        // «Команды и тестирование» off is the world's player without the
        // operator's rights: `/time 0.5` is refused, and the refusal says
        // where the switch is rather than reading as a stranger's rule.
        // It still says "operator-only", which is how the give page knows
        // a refusal when it sees one.
        let off = RunOptions { local_operator: false, ..RunOptions::embedded() };
        let ctx = test_context(ServerSettings::default(), off);
        let permission = commands::permission_for(ctx.options.local_operator, None);
        let said = run_command(&ctx, "/time 0.5", permission, Some(1)).join("\n");
        assert!(said.contains("operator-only"), "{said}");
        assert!(said.contains("commands and testing"), "{said}");

        // A shared server says nothing about a switch it has not got.
        let ctx = test_context(ServerSettings::default(), RunOptions::standalone());
        let said = run_command(&ctx, "/time 0.5", commands::Permission::Player, Some(1)).join("\n");
        assert!(said.contains("operator-only") && !said.contains("commands and testing"), "{said}");
    }

    #[test]
    fn stop_typed_in_a_world_inside_the_game_leaves_its_server_running_and_says_where_the_way_out_is() {
        // The owner typed /stop in singleplayer: the embedded server shut
        // down and the game went on drawing a world nobody answered for.
        let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
        let said = run_command(&ctx, "/stop", commands::Permission::Operator, Some(1)).join("\n");
        assert!(!ctx.is_shutting_down(), "a local world was stopped from its chat: {said}");
        assert!(said.contains("pause menu"), "{said}");

        // On a server it is still the way an operator stops it.
        let ctx = test_context(ServerSettings::default(), RunOptions::standalone());
        run_command(&ctx, "/stop", commands::Permission::Operator, Some(1));
        assert!(ctx.is_shutting_down(), "an operator's /stop no longer stops a server");
    }
}

/// A running server.
///
/// Holds the address it actually bound to, which matters because an
/// embedded server asks for port 0 and lets the OS choose -- the client
/// cannot connect to "0.0.0.0:0", and hard-coding a port would mean two
/// copies of the game couldn't run side by side.
pub struct Server {
    address: SocketAddr,
    ctx: Arc<Context>,
    accept: tokio::task::JoinHandle<()>,
    world_dir: Option<PathBuf>,
    /// The second door, once a world inside the game has been opened to the
    /// network ([`Server::open_to_network`]): where it listens and the loop
    /// answering it.
    network: Option<(SocketAddr, tokio::task::JoinHandle<()>)>,
}

impl Server {
    /// Where clients should connect.
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// **Opens a world inside the game to the network**: a second listener on
    /// every interface at `port`, answered by the same accept loop as the
    /// first. Hands back where it listens; asked again, the same answer.
    ///
    /// **No UPnP, and on purpose.** A router asked to forward a port is a
    /// world on the open internet, found by every scanner in an hour, from a
    /// button whose player thought "my friend on the sofa". The network this
    /// reaches is the one the machine is on -- the house, the LAN party --
    /// and a player who wants the internet forwards the port themselves,
    /// knowing that is what they did.
    ///
    /// **What a guest is not, whatever the world's switches say.** The
    /// world's own player is its operator when «команды и тестирование» is
    /// on (`RunOptions::local_operator`) -- and that was safe only because
    /// nobody else could knock. Now the rule is asked of the connection: an
    /// operator by the switch is the one who came in over loopback
    /// ([`host_by_switch`]), and a guest has to be made one by name like on
    /// any server. A guest's client is also watched (`connection`'s
    /// anticheat) though the host's is not: it is a stranger's program.
    pub async fn open_to_network(&mut self, port: u16) -> anyhow::Result<SocketAddr> {
        if let Some((address, _)) = &self.network {
            return Ok(*address);
        }
        let listener = TcpListener::bind((std::net::Ipv4Addr::UNSPECIFIED, port))
            .await
            .map_err(|e| anyhow::anyhow!("could not open port {port}: {e}"))?;
        let address = listener.local_addr()?;
        let accept = tokio::spawn(accept_loop(Arc::clone(&self.ctx), listener));
        say!(self.ctx.admin.log, "[server] open to the network on {address}");
        self.network = Some((address, accept));
        Ok(address)
    }

    /// Where the world is open to the network, if it is.
    pub fn network_address(&self) -> Option<SocketAddr> {
        self.network.as_ref().map(|(address, _)| *address)
    }

    /// The running server's context: what a mod is handed on its first
    /// tick, for a test of a mod that has to look at what it saw -- the
    /// log a panel reads (`admin`), say.
    pub fn context(&self) -> &Arc<Context> {
        &self.ctx
    }

    /// How many plugins are loaded and enabled. Always zero for an
    /// embedded server, and always zero in a build without the `plugins`
    /// feature.
    pub fn plugin_count(&self) -> usize {
        self.ctx
            .plugins
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .active_count()
    }

    /// The public half of this server's key: what a client that started
    /// this server in its own process trusts without asking anybody. See
    /// `primitive_client::net::trust`.
    pub fn public_key(&self) -> [u8; 32] {
        self.ctx.server_key.public
    }

    /// Players' passwords, for a test or a tool that has to set one up
    /// without a plugin to do it.
    #[doc(hidden)]
    pub fn credentials(&self) -> Arc<logic::credentials::Credentials> {
        Arc::clone(&self.ctx.credentials)
    }

    /// Holds the world still, or lets it go again.
    ///
    /// **For the embedded server, whose one player has stopped being
    /// there without leaving.** The Android activity going into the
    /// background, or a desktop window that has stopped drawing, is a
    /// client that answers nothing and reads nothing -- and a server that
    /// went on ticking meanwhile timed it out after `client_timeout_secs`
    /// and filled its queue until it was kicked as "cannot keep up". The
    /// player came back from checking a message to a failure screen, and
    /// that was the "internal server error on minimising" bug. Paused, the
    /// tick loop does nothing at all: no clock, no hunger, no weather, no
    /// keepalive, no timeout -- a singleplayer world is not a place that
    /// goes on without the only person in it.
    ///
    /// Rejected: running the tick loop and only skipping the timeout. The
    /// player would come back starved, rained on and a day older, from a
    /// glance at a notification; and the outgoing queue would still fill
    /// with state nobody was reading.
    ///
    /// On the way back every player is forgiven the gap, exactly as for a
    /// process the operating system froze -- see `forgive_the_pause`.
    pub fn set_paused(&self, paused: bool) {
        self.ctx.paused.store(paused, Ordering::Release);
    }

    pub fn is_paused(&self) -> bool {
        self.ctx.paused.load(Ordering::Acquire)
    }

    /// **Asks for `n` more ticks**, on a server started with
    /// `RunOptions::ticks_by_hand`. A no-op on any other, which is every
    /// server a person plays on.
    ///
    /// The asks pile up, so a caller may run ahead and catch up later;
    /// what it may not do is let the pile grow without reading it, or
    /// the world it asserts about is a second behind the world it drove.
    /// See [`Server::wait_for_ticks`].
    #[doc(hidden)]
    pub fn ask_for_ticks(&self, n: u32) {
        if let Some(pacer) = &self.ctx.pacer {
            pacer.asked.add_permits(n as usize);
        }
    }

    /// Waits until the tick loop has run `n` ticks in all, and says
    /// whether it did before `cap` of **wall** time ran out.
    ///
    /// The cap is not a timing assertion, it is the difference between a
    /// test that fails and a test that hangs: a server that has stopped
    /// answering would otherwise take the whole suite down with it, and
    /// a suite that never finishes tells nobody anything. Every number a
    /// scenario asserts on is counted in ticks and frames; the cap only
    /// decides how long a broken server is given to prove it is broken.
    #[doc(hidden)]
    pub fn wait_for_ticks(&self, n: u64, cap: Duration) -> bool {
        let Some(pacer) = &self.ctx.pacer else {
            return true;
        };
        let deadline = Instant::now() + cap;
        let mut done = pacer.done.lock().unwrap_or_else(|e| e.into_inner());
        while *done < n {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (guard, _) = pacer
                .grew
                .wait_timeout(done, left)
                .unwrap_or_else(|e| e.into_inner());
            done = guard;
        }
        true
    }

    /// **Freezes the tick loop's thread for `how_long`**, the way a
    /// sleeping computer freezes the whole process: for tests of what
    /// happens when it wakes. Blocking on purpose -- a sleep the runtime
    /// could schedule around would not be the stall being simulated.
    #[doc(hidden)]
    pub fn stall_tick_loop_for(&self, how_long: Duration) {
        *self.ctx.stall.lock().unwrap_or_else(|e| e.into_inner()) = Some(how_long);
    }

    /// **Every tick from now on wakes `how_late` after it was due**, the way
    /// a dedicated server's thread is handed back late by a scheduler busy
    /// with something else. For the test that the world still runs at
    /// the rate it promised; see `TickSchedule`.
    #[doc(hidden)]
    pub fn wake_every_tick_late_by(&self, how_late: Duration) {
        self.ctx.late_wake_us.store(how_late.as_micros() as u64, Ordering::Relaxed);
    }

    /// Asks the server to stop, without waiting for it.
    pub fn request_shutdown(&self) {
        self.ctx.request_shutdown();
    }

    /// Swaps the owner's rules (`my_rules`) for another set, while the
    /// server runs. For a scenario that wants one rule switched on without
    /// switching it on for every player of every build.
    pub fn set_rules(&self, on: game::On) {
        game::rules::install(&self.ctx, on);
    }

    /// Runs a command as the console does, and returns what it said.
    ///
    /// The same path chat commands take, at console permission -- so a
    /// test can do the operator things a client is not allowed to ask
    /// for, and an embedded server has a way to be driven that does not
    /// involve typing into a window it does not own.
    pub fn console_command(&self, line: &str) -> Vec<String> {
        run_command(&self.ctx, line, commands::Permission::Operator, None)
    }

    /// Puts a block into the world directly, as the world generator
    /// would have.
    ///
    /// For tests and tools: everything a *player* does goes through
    /// `SetBlock` and is checked against what they are carrying, which
    /// is exactly the machinery a test of something else does not want
    /// to have to satisfy.
    pub fn place_block(&self, x: i32, y: i32, z: i32, block: primitive_shared::types::BlockId) {
        // Into the range first on a planet: the chunk loaded below is the
        // one `set_block` writes to only if both name the same x, and a
        // block placed a stride past the date line was cached a lap away
        // from where `set_block` then looked -- the edit refused, and the
        // scenario waiting for it waited twenty seconds for nothing.
        let x = self.ctx.world.wrap().wrap_block(x, primitive_shared::wrap::Row::of_block(z));
        let (chunk_pos, _, _) = ChunkPos::from_global(x, z);
        // Loaded first, because `set_block` only updates a chunk that is
        // already cached -- and everything that *reads* a block outside
        // the chunk pump reads the cache and nothing else, deliberately
        // (see `World::cached`). Placing into an uncached chunk would
        // record the edit and leave the world still answering with what
        // the generator put there.
        if self.ctx.world.cached(chunk_pos).is_none() {
            let chunk = self.ctx.world.generate(chunk_pos);
            self.ctx.world.insert(chunk);
        }
        if !self.ctx.world.set_block(x, y, z, block) {
            return;
        }
        // Every mechanic that watches cells hears about it, exactly as
        // they would if a player had made the edit.
        //
        // They did not, until 1.5, and the omission was invisible while
        // the only mechanics were sand and water -- both of which are
        // also driven by the *neighbours* of a change, so a block
        // dropped in by a tool got noticed on the next edit anyway. A
        // fire does not work that way: a lit campfire placed here and
        // never announced is a fire the server has no fuel timer for and
        // no crafting range around, which reads as a fire that does not
        // work.
        {
            let mut sim = self.ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
            sim.on_block_changed(x, y, z);
        }
        notify_mechanics(&self.ctx, x, y, z);
        let change = BlockChange {
            global_x: x,
            global_y: y,
            global_z: z,
            block_id: as_written(&self.ctx, (x, y, z), block),
        };
        for subscriber in self.ctx.registry.subscribers(chunk_pos) {
            subscriber.send(ServerMessage::BlockUpdate(change));
        }
    }

    // ---- doors for the tests ----
    //
    // Three of them, and each exists because the thing it reaches is
    // *state* rather than a message: the ambient temperature is
    // resampled twice a second and never published, a worn set is only
    // ever pushed on change, and a rack takes twelve minutes of world
    // time to finish. A test that could not reach these would have to
    // either sleep for a quarter of an hour or assert on nothing.
    //
    // They are deliberately read-only or idempotent, and none of them is
    // reachable from a client: a door a player could open would be a
    // cheat rather than a test hook.

    /// Brings down whatever tree is standing on a cell.
    ///
    /// The same path a player's break takes, and it exists for the same
    /// reason the other doors do: `place_block` writes a block without
    /// going through the break handler, so a test that stages a felling
    /// has no way to reach it otherwise.
    pub fn fell(&self, x: i32, y: i32, z: i32) {
        fell_tree(&self.ctx, (x, y, z), None);
    }

    /// What is at a cell, if anybody has that chunk.
    ///
    /// The cache and only the cache, on the same rule every other read
    /// outside the chunk pump follows -- see `World::cached`.
    pub fn block_at(&self, x: i32, y: i32, z: i32) -> Option<primitive_shared::types::BlockId> {
        self.ctx.world.cached_block(x, y, z)
    }

    /// How much water a cell holds beside its block (`primitive_shared::held`),
    /// if anybody has that chunk: `block_at`'s rule.
    pub fn held_water_at(&self, x: i32, y: i32, z: i32) -> Option<u8> {
        self.ctx.world.held_water(x, y, z)
    }

    /// Puts blocks straight into the one connected player's pack.
    ///
    /// The same thing `/give` does, and it exists because `/give` cannot
    /// be driven from here: the command needs a *caller* to give to, and
    /// the console is not standing anywhere. A test with one player has
    /// no ambiguity about who is meant.
    ///
    /// Goes through `Inventory::add` and `send_inventory` exactly as
    /// every other path does, so what a test sets up is a pack the
    /// server really has and the client has really been told about.
    /// Answers how many would not fit.
    pub fn give(&self, block: primitive_shared::types::BlockId, count: u32) -> u32 {
        let Some(handle) = self.ctx.registry.handles().into_iter().next() else {
            return count;
        };
        let left = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let left = state.inventory.add(block, count);
            state.inventory_dirty = true;
            left
        };
        send_inventory(&handle);
        refresh_carried_weight(&handle);
        left
    }

    // ---- the same doors, for a server with two people on it ----
    //
    // **By name**, because "the one connected player" stops being a
    // question with an answer the moment a second client joins -- which is
    // what a trade between two people needs (`primitive_client`'s scenario
    // harness, `Scenario::join`). The unnamed doors above are kept: every
    // one-player test already says what it means with them.

    fn named(&self, name: &str) -> Option<Arc<players::PlayerHandle>> {
        self.ctx.registry.handles().into_iter().find(|handle| handle.username == name)
    }

    /// **The queue to `name` refuses everything while `behind` is set**, as
    /// the queue of a client that has fallen behind does (`PlayerHandle::
    /// fall_behind`). For the scenarios: what the server does when a
    /// message to a player could not be sent is the thing under test, and a
    /// really full queue cannot be held full from a test.
    pub fn fall_behind_named(&self, name: &str, behind: bool) {
        if let Some(handle) = self.named(name) {
            handle.fall_behind(behind);
        }
    }

    /// `give`, to the player called `name`. Answers how many did not fit --
    /// all of them, if nobody is called that.
    pub fn give_to(&self, name: &str, block: primitive_shared::types::BlockId, count: u32) -> u32 {
        let Some(handle) = self.named(name) else {
            return count;
        };
        let left = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let left = state.inventory.add(block, count);
            state.inventory_dirty = true;
            left
        };
        send_inventory(&handle);
        refresh_carried_weight(&handle);
        left
    }

    /// **The fish comes to the bait now**, on the line of the player called
    /// `name`: the wait is over, and everything after it -- which fish, how
    /// big, the tremble, whether it comes to nothing, the dip and the take --
    /// is rolled as it always is. Says whether there was a line to hurry.
    ///
    /// A scenario's door, for the reason `set_sleeper_dice` is one: what a
    /// scenario about the bite has to test is the reading of it, and a wait
    /// that is half a minute on average and ten at worst is a scenario that
    /// passes or times out on a coin.
    /// **Holds the fallen snow round the players at `eighths`** (0 clears
    /// it, 8 a whole block), or gives it back to the weather with `None`.
    /// `PRIMITIVE_SNOW_LAYERS` from a scenario, which cannot set an
    /// environment variable without setting it for every scenario running
    /// beside it. See `logic::snowfall`.
    pub fn hold_snow_depth(&self, eighths: Option<u8>) {
        let code = eighths.map_or(SNOW_NOT_HELD, |e| e.min(primitive_shared::dig::SNOW_LAYERS));
        self.ctx.snow_held.store(code, std::sync::atomic::Ordering::Relaxed);
    }

    /// **Holds the climate field over the whole world** (`World::hold_climate`),
    /// for a scenario that stands a player in a frost; `None` hands it back.
    pub fn hold_climate(&self, held: Option<(f32, f32)>) {
        self.ctx.world.hold_climate(held);
    }

    pub fn hurry_bite(&self, name: &str) -> bool {
        let Some(handle) = self.named(name) else {
            return false;
        };
        self.ctx.fishing.lock().unwrap_or_else(|e| e.into_inner()).hurry(handle.id)
    }

    /// How much longer the player called `name` is ill for -- a snake's venom,
    /// a pond, a bad mouthful -- as the server has it.
    pub fn sick_for_named(&self, name: &str) -> Option<f32> {
        let handle = self.named(name)?;
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        Some(state.vitals.sick_for())
    }

    /// The health of the player called `name`, as the server has it.
    pub fn health_named(&self, name: &str) -> Option<f32> {
        let handle = self.named(name)?;
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        Some(state.vitals.health())
    }

    /// `set_player_nourishment` and `hurt_player` for the player called
    /// `name`. **Those two are "the one connected player"**, the first handle
    /// the registry hands back, which with two players on the server is
    /// whichever it hands back first: a two-player scenario that starved and
    /// downed "the player" starved and downed the friend instead, and asked
    /// the friend's screen why the player was not crawling.
    pub fn set_nourishment_named(&self, name: &str, value: f32) {
        let Some(handle) = self.named(name) else {
            return;
        };
        handle.state.lock().unwrap_or_else(|e| e.into_inner()).vitals.set_nourishment(value);
        send_nourishment(&handle);
    }

    /// See `set_nourishment_named`.
    pub fn hurt_named(&self, name: &str, amount: f32, cause: &str) {
        let Some(handle) = self.named(name) else {
            return;
        };
        let outcome = handle.state.lock().unwrap_or_else(|e| e.into_inner()).vitals.hurt(amount, cause);
        report_vitals(&self.ctx, &handle, outcome);
        send_downed(&handle);
    }

    /// What is left in the stamina tank of the player called `name`, as the
    /// server holds it (`fight::Fighter::breath_left`).
    pub fn breath_named(&self, name: &str) -> Option<f32> {
        let handle = self.named(name)?;
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let recovery = state.vitals.recovery();
        Some(state.fight.breath_left(Instant::now(), recovery))
    }

    /// Empties the stamina tank of the player called `name`, on the server
    /// and -- by the message every blow's cost goes by -- on their screen:
    /// a player who has just run themselves out, without the twenty seconds
    /// of running.
    pub fn exhaust_named(&self, name: &str) {
        let Some(handle) = self.named(name) else {
            return;
        };
        handle.state.lock().unwrap_or_else(|e| e.into_inner()).fight.empty_breath(Instant::now());
        handle.send(ServerMessage::Exerted { spent: primitive_shared::breath::MAX_STAMINA });
    }

    /// Where the player called `name` stands, as the server has them.
    pub fn position_named(&self, name: &str) -> Option<(f64, f64, f64)> {
        let handle = self.named(name)?;
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        Some(state.position)
    }

    /// Puts an ostrich on a scrape a scenario has built: see
    /// `Animals::give_nest`.
    pub fn give_nest(&self, id: primitive_shared::protocol::EntityId, nest: (i32, i32, i32), by_day: bool) {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).give_nest(id, nest, by_day);
    }

    /// `teleport_player`, for the player called `name`.
    pub fn teleport_named(&self, name: &str, x: f32, y: f32, z: f32) {
        if let Some(handle) = self.named(name) {
            teleport(&handle, x, y, z, "scenario");
        }
    }

    /// What is in the container at a cell, as the server has it. Read-only.
    pub fn container_at(&self, x: i32, y: i32, z: i32) -> primitive_shared::inventory::Inventory {
        self.ctx.chests.lock().unwrap_or_else(|e| e.into_inner()).contents((x, y, z))
    }

    /// Moves the one connected player, the way `/tp` does.
    ///
    /// A door for the scenario runner (`primitive_client`'s `scenario`),
    /// which plays the real client against this server with the movement
    /// validator *on* and needs to stand a player beside the thing under
    /// test. `/tp` cannot be driven from the console -- it has nobody to
    /// move -- and a client that simply walked there would be a walk the
    /// test did not ask about. Through `teleport`, so the anti-cheat and
    /// the fall tracker are told exactly as they are for a real `/tp`.
    pub fn teleport_player(&self, x: f32, y: f32, z: f32) {
        if let Some(handle) = self.ctx.registry.handles().into_iter().next() {
            teleport(&handle, x, y, z, "scenario");
        }
    }

    /// A drop of `block` lying at `at` (its middle) with nobody's name on it,
    /// for a scenario: the item store's own `spawn`, so it is capped, rolled
    /// by the wind if it is a tumbleweed, and picked up like any other.
    pub fn drop_item(&self, block: primitive_shared::types::BlockId, at: (f64, f64, f64)) -> bool {
        self.ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(block, 1, at, (0.0, 0.0, 0.0), None, Instant::now())
    }

    /// An arrow of `block` stuck point-first at `at` in the block at `cell`,
    /// shot by nobody, for a scenario that needs one in a tree without a bow
    /// drawn: the arrow store's own record, saved and pulled out like any.
    pub fn stick_arrow(&self, block: primitive_shared::types::BlockId, at: (f64, f64, f64), cell: (i32, i32, i32)) -> primitive_shared::protocol::EntityId {
        self.ctx.arrows.lock().unwrap_or_else(|e| e.into_inner()).stick(0, block, at, cell)
    }

    /// Where every drop of `block` is, for a scenario following one.
    pub fn items_of(&self, block: primitive_shared::types::BlockId) -> Vec<(f64, f64, f64)> {
        self.ctx
            .items
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|item| primitive_shared::types::block_kind(item.block) == primitive_shared::types::block_kind(block))
            .map(|item| item.position)
            .collect()
    }

    /// How many of `block` lie on the ground in all, stacks counted by what
    /// is in them: two combs that fell together and lie as one stack of two
    /// are two (`items_of` is one place per stack).
    pub fn count_on_the_ground(&self, block: primitive_shared::types::BlockId) -> u32 {
        self.ctx
            .items
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|item| primitive_shared::types::block_kind(item.block) == primitive_shared::types::block_kind(block))
            .map(|item| item.count)
            .sum()
    }

    /// An animal of `species` at `at`, for a scenario: the spawner's own
    /// `Animals::spawn`, so it is capped and announced like any other.
    pub fn spawn_animal(&self, species: primitive_shared::animals::Species, at: (f32, f32, f32)) -> Option<primitive_shared::protocol::EntityId> {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).spawn(species, at)
    }

    /// No more wild animals from now on, spawned or born, for a scenario that
    /// has to be the same every run: see `Animals::hold_spawning`.
    pub fn hold_wild_spawning(&self) {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).hold_spawning();
    }

    /// **The animals' dice and every connected player's throwing dice set
    /// to streams that start at `seed`**, for a scenario whose answer hangs
    /// on a roll: a stone at a monkey in a palm went in on some evenings and
    /// not on others, because the stray (`throwing::scattered`) and the
    /// monkey's climb were both rolled on dice seeded from the clock -- red
    /// one run in several, never the same run. Players who join after this
    /// still roll from the clock.
    pub fn seed_dice(&self, seed: u64) {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).reseed(seed);
        for (n, handle) in self.ctx.registry.handles().into_iter().enumerate() {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            state.fight.seed_aim(seed ^ (n as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        }
    }

    /// Rigs the night's roll for finding a sleeper to `dice` (`None` rolls
    /// again): a scenario that has to know whether the night comes cannot
    /// roll for it. The bed's own odds still decide -- nought by a fire
    /// stays nought. See `pass_the_night`.
    pub fn set_sleeper_dice(&self, dice: Option<f32>) {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).set_sleeper_dice(dice);
    }

    /// A calf for `mother`, now, beside her: what a scenario about a cow elk
    /// defending one does instead of waiting for the spring. The spawner's
    /// own birth (`Animals::bear_young`), so the calf is linked to her as a
    /// born one is.
    pub fn animal_gives_birth(&self, mother: primitive_shared::protocol::EntityId) -> Option<primitive_shared::protocol::EntityId> {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).bear_young(mother)
    }

    /// Where a living animal is for a blow or an arrow, for a scenario aiming
    /// at its legs (`animals::Pose`).
    pub fn animal_pose(&self, id: primitive_shared::protocol::EntityId) -> Option<logic::animals::Pose> {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).pose(id)
    }

    /// What has been done to a living animal's body, for a scenario that
    /// lamed it (`animals::Wounds`).
    pub fn animal_wounds(&self, id: primitive_shared::protocol::EntityId) -> Option<logic::animals::Wounds> {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).wounds(id)
    }

    /// How much life a living animal has left, for a scenario that struck it.
    pub fn animal_health(&self, id: primitive_shared::protocol::EntityId) -> Option<f32> {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).health(id)
    }

    /// How many times the anticheat has flagged anybody since the server
    /// started: what a scenario says stayed silent.
    pub fn anticheat_flags(&self) -> u64 {
        self.ctx.metrics.anticheat_flags.load(Ordering::Relaxed)
    }

    /// Every arrow in the world, as the server has it: where its point is,
    /// which way it is going, and whether it has stopped.
    pub fn arrows(&self) -> Vec<ArrowSeen> {
        self.ctx
            .arrows
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .states()
            .into_iter()
            .filter_map(|state| match state.kind {
                primitive_shared::protocol::EntityKind::Arrow { velocity, stuck, .. } => {
                    Some(((state.x, state.y, state.z), velocity, stuck))
                }
                _ => None,
            })
            .collect()
    }

    /// The sky's weather now, for a client-side flight that has to feel the
    /// wind the server's does (`raft::wind`).
    pub fn weather(&self) -> primitive_shared::weather::Weather {
        self.ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather()
    }

    /// Every print in the ground, with the wear it has. See `logic::tracks`.
    pub fn tracks(&self) -> Vec<primitive_shared::tracks::Print> {
        self.ctx.tracks.lock().unwrap_or_else(|e| e.into_inner()).all()
    }

    /// Lays prints down as they are, with the wear each carries, to be sent
    /// with the next batch: a scenario's crowded snowfield, five hundred
    /// prints more than anybody could walk in a test.
    pub fn lay_tracks(&self, prints: &[primitive_shared::tracks::Print]) {
        let mut tracks = self.ctx.tracks.lock().unwrap_or_else(|e| e.into_inner());
        for print in prints {
            tracks.keep(*print);
        }
    }

    /// Puts an animal down at `to` without its own legs: what a scenario walks
    /// a python with, a hand's breadth a tick, to show that what it crosses
    /// keeps nothing of it -- a snake that will not go where a test wants it
    /// would otherwise prove nothing by leaving nothing.
    pub fn put_animal(&self, id: primitive_shared::protocol::EntityId, to: (f64, f64, f64)) -> bool {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).teleport(id, to)
    }

    /// **Whether an animal is running from something** -- a whistle, a
    /// stalker it noticed, a blow: a scenario's way of asking whether it
    /// was frightened, without guessing it from how fast it moves.
    pub fn animal_is_fleeing(&self, id: primitive_shared::protocol::EntityId) -> bool {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).is_fleeing(id)
    }

    /// Makes an animal bolt away from `from`, as a fire lit beside it does
    /// (`Animals::scare`): a scenario's way to send a deer running across a
    /// snowfield. Answers whether it ran -- an animal that fights does not.
    pub fn scare_animal(&self, id: primitive_shared::protocol::EntityId, from: (f32, f32, f32)) -> bool {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).scare(id, from)
    }

    /// **Wears every print by `seconds` of still air at once**: what a
    /// scenario does to see five minutes of melting without walking five
    /// minutes, as `advance_growth` grows a field. The client's copies are
    /// aged by the scenario's own hand (`logic::tracks::Trail::advance`).
    pub fn advance_tracks(&self, seconds: f32) {
        self.ctx.tracks.lock().unwrap_or_else(|e| e.into_inner()).advance(seconds);
    }

    /// How long the player called `name` is still ill, for a scenario about
    /// a poisoned point.
    pub fn sick_for_of(&self, name: &str) -> Option<f32> {
        let handle = self.named(name)?;
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        Some(state.vitals.sick_for())
    }

    /// Where every animal of `species` is, for a scenario counting wolves.
    pub fn animals_of(&self, species: primitive_shared::animals::Species) -> Vec<(f32, f32, f32)> {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).positions_of(species)
    }

    /// Puts a keeping, and a horse's gear, on an animal outright: what a
    /// scenario about riding does instead of spending two days gentling one.
    pub fn keep_animal(
        &self,
        id: primitive_shared::protocol::EntityId,
        keep: primitive_shared::husbandry::Keeping,
        gear: Option<primitive_shared::horse::Gear>,
    ) {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).put_keeping(id, keep, gear);
    }

    /// What a person has made of an animal, as the server has it: `None`
    /// for a wild one nobody has fed, or one that is gone.
    pub fn animal_keeping(&self, id: primitive_shared::protocol::EntityId) -> Option<primitive_shared::husbandry::Keeping> {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).keeping(id)
    }

    /// Jumps the world's calendar to `world_days` (see
    /// `WorldClock::set_world_days`): a scenario about a winter starts in one.
    pub fn set_world_days(&self, world_days: f32) {
        self.ctx.clock.set_world_days(world_days);
    }

    /// The world's age in days, for a scenario that has to know which way
    /// the wind is blowing (`raft::wind`).
    pub fn world_days(&self) -> f32 {
        self.ctx.clock.world_days()
    }

    /// Sets the hour and leaves the day where it is (see
    /// `WorldClock::set_time_of_day`): a scenario about a chorus at a marsh
    /// starts in the dark.
    pub fn set_time_of_day(&self, time_of_day: f32) {
        self.ctx.clock.set_time_of_day(time_of_day);
    }

    /// Turns an animal to face `yaw`: a scenario stands a horse along its
    /// strip before it rides it.
    pub fn face_animal(&self, id: primitive_shared::protocol::EntityId, yaw: f32) {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).face_for_test(id, yaw);
    }

    /// Kills an animal where it stands, the way a mod's `entity_kill` does: it
    /// goes down and the tick loop lays its carcass where it comes to rest. For
    /// a scenario about what a death leaves rather than about the hunt.
    pub fn kill_animal(&self, id: primitive_shared::protocol::EntityId) {
        let _ = self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).hurt(id, f32::MAX);
    }
    /// What a horse wears and carries, as the server has it.
    pub fn horse_gear(&self, id: primitive_shared::protocol::EntityId) -> Option<primitive_shared::horse::Gear> {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).gear(id)
    }

    /// Where an animal's feet are, as the server has them.
    pub fn animal_position(&self, id: primitive_shared::protocol::EntityId) -> Option<(f32, f32, f32)> {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).position(id)
    }

    /// Whether the one connected player is riding, as the server has it.
    pub fn player_riding(&self) -> Option<primitive_shared::protocol::EntityId> {
        let handle = self.ctx.registry.handles().into_iter().next()?;
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.riding
    }

    /// What the world is doing to the one connected player.
    ///
    /// `None` for a server nobody is on. The *first* player, because
    /// every test that asks has exactly one -- a server with several
    /// would be a test asking an ambiguous question.
    pub fn player_ambient(&self) -> Option<f32> {
        let handle = self.ctx.registry.handles().into_iter().next()?;
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        Some(state.ambient.temperature_c)
    }

    /// What the one connected player has on.
    pub fn player_equipment(&self) -> Option<primitive_shared::inventory::Equipment> {
        let handle = self.ctx.registry.handles().into_iter().next()?;
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        Some(state.equipment.clone())
    }

    /// Wounds the one connected player, on a part and of a kind the test
    /// chooses.
    ///
    /// **Not a blow**, and on purpose: a blow's part is a roll, and a test
    /// of "a bandage on a cut arm" that had to hope the wolf bit the arm is
    /// a test that fails one run in five. The wound goes on exactly where
    /// it is asked for and the client is told through `send_injuries`, the
    /// path every real wound takes.
    pub fn injure(
        &self,
        part: primitive_shared::injury::Part,
        kind: primitive_shared::injury::Kind,
        severity: f32,
    ) {
        let Some(handle) = self.ctx.registry.handles().into_iter().next() else {
            return;
        };
        {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let mut wounds = *state.vitals.injuries();
            wounds.inflict(part, kind, severity);
            state.vitals.set_injuries(wounds);
        }
        send_injuries(&handle);
    }

    /// Sets how full the one connected player is, and tells them.
    ///
    /// A door for the reason the others are: a fresh player is full, eating
    /// on a full stomach is refused as an item destroyed, and the idle drain
    /// takes two minutes to empty a single point -- so a test of what a
    /// mouthful *does* (`tests/seen_by_others.rs`, the raw fish) could not
    /// otherwise take the mouthful at all.
    pub fn set_player_nourishment(&self, value: f32) {
        let Some(handle) = self.ctx.registry.handles().into_iter().next() else {
            return;
        };
        handle
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .vitals
            .set_nourishment(value);
        send_nourishment(&handle);
    }

    /// Brings the one connected player's last bad mouthful on now, rather
    /// than after `body::DIGESTION_SECONDS` -- a door for the raw fish test,
    /// which is about what the illness does and cannot wait two minutes to
    /// see it.
    pub fn digest_player_meal(&self) {
        if let Some(handle) = self.ctx.registry.handles().into_iter().next() {
            handle.state.lock().unwrap_or_else(|e| e.into_inner()).vitals.digest_now();
        }
    }

    /// What is wrong with the one connected player, as the server has it.
    pub fn player_injuries(&self) -> Option<primitive_shared::injury::Injuries> {
        let handle = self.ctx.registry.handles().into_iter().next()?;
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        Some(*state.vitals.injuries())
    }

    /// The one connected player's pack, as the server has it.
    pub fn player_inventory(&self) -> Option<primitive_shared::inventory::Inventory> {
        let handle = self.ctx.registry.handles().into_iter().next()?;
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        Some(state.inventory.clone())
    }

    /// Runs the pit kilns and log piles on by `seconds` at once.
    ///
    /// **An hour is not a test**, and this is how a test gets through one:
    /// the same step the tick runs, with the elapsed time handed in, so
    /// what a test sees at the end -- the fired pots, the broadcast, the
    /// news -- is exactly what a player sees at the end of the real hour.
    pub fn advance_pits(&self, seconds: f64) {
        step_pits(&self.ctx, seconds);
    }

    /// Runs what grows on by `seconds`, in twenty steps, through the tick's
    /// own growth step -- the same soil, the same writes, the same
    /// broadcast -- so a scenario sees a bush fill, or mown turf grow back,
    /// the way every player connected sees it. `advance_pits`'s argument: a
    /// day of growing is not a thing a test waits for.
    pub fn advance_growth(&self, seconds: f32) {
        for step in 0..=20 {
            let dt = if step == 0 { 0.0 } else { seconds / 20.0 };
            let weather = self.ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
            let changes = {
                let fires = self.ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                let mut growth = self.ctx.growth.lock().unwrap_or_else(|e| e.into_inner());
                let soil = WorldSoil { world: &self.ctx.world, fires: &fires, world_days: self.ctx.clock.world_days(), weather };
                growth.step(&*self.ctx.world, &soil, dt, simulation::DEFAULT_TICK_BUDGET)
            };
            for change in &changes {
                growth_step(&self.ctx, (change.global_x, change.global_y, change.global_z), change.block_id);
            }
            broadcast_changes(&self.ctx, changes);
        }
    }

    /// Runs the camp's fires, hearths and racks on by `seconds`, a second at
    /// a time, through the tick's own three steps: the fire burns its loads
    /// down, the hearth feeds itself from its fuel square (which is where a
    /// green log makes it smoulder), and the racks dry, smoke or cook in
    /// what that leaves them (`smoking`). `advance_growth`'s argument: the
    /// days a haunch hangs in the smoke are not a thing a test waits for --
    /// and what it sees at the end is what the tick would have made.
    ///
    /// The locks in the tick's order, fires before the wildfire, each let
    /// go before the next step takes them again.
    pub fn advance_camp(&self, seconds: u32) {
        let ctx = &self.ctx;
        let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
        let mut racks = std::collections::HashSet::new();
        for _ in 0..seconds {
            let out = {
                let mut fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                fires.step(&*ctx.world, 1.0, simulation::DEFAULT_TICK_BUDGET)
            };
            broadcast_changes(ctx, out);
            {
                let mut fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
                let mut smelting = ctx.smelting.lock().unwrap_or_else(|e| e.into_inner());
                let world = Arc::clone(&ctx.world);
                smelting.step(&mut fires, &mut chests, move |at| world.cached_block(at.0, at.1, at.2), &[], 1.0);
            }
            let stepped = {
                let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
                let mut drying = ctx.drying.lock().unwrap_or_else(|e| e.into_inner());
                let room_smoke = |at: drying::RackPos| ctx.wildfire.lock().unwrap_or_else(|e| e.into_inner()).smoke_at(at);
                drying.step(&ctx.world, &fires, &mut chests, weather, ctx.clock.world_days(), 1.0, &room_smoke)
            };
            racks.extend(stepped.advanced);
        }
        for at in racks {
            broadcast_chest_state(ctx, at);
            refresh_rack_block(ctx, at);
        }
    }

    /// Whether the fire at `at` is burning green or wet fuel: smouldering,
    /// and so smoking whatever hangs over it (`smoking`).
    pub fn fire_smoulders(&self, at: (i32, i32, i32)) -> bool {
        self.ctx.fires.lock().unwrap_or_else(|e| e.into_inner()).smoke_of(at).is_some_and(|(smouldering, _)| smouldering)
    }

    /// A quake under a column: its rumble now and its shaking twelve seconds
    /// on, to everybody in reach -- `/quake`'s own door.
    pub fn quake_at(&self, x: i32, z: i32, strength: f32) {
        quake_at(&self.ctx, (x, z), strength);
    }

    /// A slide warned at a crown now, falling away `toward`: the torn turf
    /// and the pebbles, and the slide when its warning has stood (or when
    /// `hurry_ground` says). False if there is no slope there to warn of.
    pub fn warn_slide(&self, edge: (i32, i32, i32), toward: (i32, i32)) -> bool {
        let world = Arc::clone(&self.ctx.world);
        let height = |x: i32, z: i32| world.height_at(x, z);
        let edited = |x: i32, y: i32, z: i32| world.is_edited(x, y, z);
        let ground = crate::logic::upheaval::Ground { world: &*self.ctx.world, height: &height, edited: &edited };
        let outcome = self
            .ctx
            .upheaval
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .warn_slide_at(&ground, edge, toward, self.ctx.clock.world_days());
        let Some(outcome) = outcome else {
            return false;
        };
        announce_upheaval(&self.ctx, &self.ctx.registry.handles(), outcome);
        true
    }

    /// Every standing warning of the ground brought to its end, and the
    /// ground looked at once: `advance_growth`'s argument, for two hours of
    /// pebbles a test has already seen the first of.
    pub fn hurry_ground(&self) {
        self.ctx.upheaval.lock().unwrap_or_else(|e| e.into_inner()).hurry(self.ctx.clock.world_days());
        step_upheaval(&self.ctx, &self.ctx.registry.handles(), 0.0);
    }

    /// A drought of this severity everywhere, or the seed's own summers back
    /// -- `/drought`'s door.
    pub fn hold_drought(&self, severity: Option<f32>) {
        self.ctx.world.hold_drought(severity);
    }

    /// Pushes a rack to the end of its cure.
    ///
    /// The same door the test world uses to arrive with a nearly
    /// finished hide on one -- see `showcase::rack_stock` -- rather than
    /// a second way in written for the tests.
    pub fn finish_drying(&self, at: drying::RackPos) {
        {
            let mut chests = self.ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
            let mut racks = self.ctx.drying.lock().unwrap_or_else(|e| e.into_inner());
            racks.set_progress(at, 1.0);
            // Banked here rather than left for the next step, so a test
            // that calls this and looks immediately afterwards sees the
            // leather. The step would do exactly this within two seconds
            // -- see `Drying::step` -- and a test that has to sleep for
            // it is a test that is sometimes flaky instead.
            if chests.edit(at, primitive_shared::rack::complete) {
                racks.set_progress(at, 0.0);
            }
        }
        broadcast_chest_state(&self.ctx, at);
    }

    /// Pushes a sod of peat lying at `at` to `progress` of its drying.
    ///
    /// The rack's door (`finish_drying`) for the peat's reason: a sod takes
    /// a quarter of an hour of sun, which is not a test. Only the progress
    /// is set; the *stage* still turns on the ordinary step, in whatever
    /// sky there is -- so a scenario that sets a sod a breath short of dry
    /// and sees it turn has seen the sun do it, and one that set it in the
    /// rain would see it go back. A piece of raw pottery set down is on the
    /// same list (`peat`, "raw pottery dries here too") and is pushed the
    /// same way.
    pub fn set_peat_progress(&self, at: (i32, i32, i32), progress: f32) {
        self.ctx.peat.lock().unwrap_or_else(|e| e.into_inner()).set_progress(at, progress);
    }

    /// How wet the player called `name` is, 0..1, as the server has it --
    /// the number the health page is sent on a gate, read without the gate.
    /// Which biome a column is in, as the generator says.
    ///
    /// For the scenario that asks to be put in one (`/biometp`) and then
    /// has to check it arrived. Straight to the generator, like every
    /// other reader of it: noise, no lock, no chunk.
    pub fn biome_at(&self, x: i32, z: i32) -> primitive_shared::worldgen::Biome {
        self.ctx.world.biome_at(x, z)
    }

    pub fn wetness_of(&self, name: &str) -> Option<f32> {
        self.named(name).map(|handle| handle.state.lock().unwrap_or_else(|e| e.into_inner()).vitals.wetness())
    }

    /// Whether the player called `name` is asleep in a bed, as the server has
    /// it -- which is a tick ahead of any client, and that tick is what a
    /// scenario timing a night on the client's word raced (see
    /// `a_lean_to_keeps_its_sleeper_out_of_the_rain_and_falls_in_at_dawn`).
    pub fn asleep(&self, name: &str) -> bool {
        self.named(name).is_some_and(|handle| handle.state.lock().unwrap_or_else(|e| e.into_inner()).sleeping_in.is_some())
    }

    /// Where the server has the feet of the player called `name` -- which,
    /// for a sleeper, is where `lying_place` put them and no client has
    /// moved them from: what a scenario asks to know a body was laid in a
    /// lean-to and not on its roof.
    pub fn position_of(&self, name: &str) -> Option<(f64, f64, f64)> {
        self.named(name).map(|handle| handle.state.lock().unwrap_or_else(|e| e.into_inner()).position)
    }

    /// The server's own tick count: what a scenario waits on when it needs
    /// the server to have *done* something a number of times, rather than
    /// the client to have waited a while -- the two part company on a
    /// machine running a whole test suite at once.
    pub fn ticks(&self) -> u64 {
        self.ctx.clock.tick()
    }

    /// Sets how long a player's wet pack has been drying (`wet::pack_weather`),
    /// `peat_progress`'s way: a scenario sets it a breath short and watches
    /// the ordinary sample finish the job by a fire, or a shower undo it,
    /// rather than sitting through the minute.
    pub fn set_pack_drying(&self, name: &str, seconds: f32) {
        if let Some(handle) = self.named(name) {
            handle.state.lock().unwrap_or_else(|e| e.into_inner()).pack_drying = seconds;
        }
    }

    /// What is buried at `at` (`logic::caches`): the holder and its squares.
    /// The scenarios' look at the one list no client is ever sent, to say the
    /// server does hold what the second client cannot see.
    pub fn cache_at(
        &self,
        at: (i32, i32, i32),
    ) -> Option<(primitive_shared::types::BlockId, primitive_shared::inventory::Inventory)> {
        self.ctx
            .caches
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .at(at)
            .map(|cache| (cache.holder, cache.contents.clone()))
    }

    /// How far along the drying of the wet thing at `at` is, on the wet
    /// walls' list (`logic::walls`), and `None` for a cell not on it.
    pub fn drying_progress(&self, at: (i32, i32, i32)) -> Option<f32> {
        self.ctx.walls.lock().unwrap_or_else(|e| e.into_inner()).progress_at(at)
    }

    /// Sets it outright: a scenario puts a wet log a breath from dry and
    /// watches the ordinary step finish it, rather than waiting the minutes.
    pub fn set_drying_progress(&self, at: (i32, i32, i32), progress: f32) {
        self.ctx.walls.lock().unwrap_or_else(|e| e.into_inner()).set_progress(at, progress);
    }

    /// Fills a hearth's room with smoke at once, `peat_progress`'s way: a
    /// scenario sets the room a breath from full and watches the ordinary
    /// step keep it there or clear it, rather than waiting the minute and a
    /// half the smoke takes to rise (`wildfire::SMOKE_RISE_PER_SECOND`).
    pub fn set_smoke(&self, hearth: (i32, i32, i32), thickness: f32) {
        self.ctx.wildfire.lock().unwrap_or_else(|e| e.into_inner()).set_smoke(hearth, thickness);
    }

    // ---- doors for the tools that build a world ----
    //
    // `place_block` writes a block; these write what a block *holds*,
    // which is server state the block id does not carry. A chest that
    // was placed by a tool is an empty chest and a rack placed by one is
    // a bare frame, and a homestead built for a photograph with bare
    // frames and empty chests is a homestead nobody lives in. They are
    // the test world's own first-run stocking (`showcase::chest_stock`,
    // `rack_stock`) offered at any cell, rather than a second way in.

    /// Brings every chunk under the rectangle `from..=to` (block columns)
    /// into the cache, so `block_at` can read the ground a tool is about
    /// to build on. `place_block` does this for the one chunk it writes;
    /// a tool that has to *look* before it writes -- where the turf is,
    /// where a tree stands in the way -- has nothing to look at without it.
    pub fn cache_area(&self, from: (i32, i32), to: (i32, i32)) {
        let (low, _, _) = ChunkPos::from_global(from.0.min(to.0), from.1.min(to.1));
        let (high, _, _) = ChunkPos::from_global(from.0.max(to.0), from.1.max(to.1));
        for cz in low.z..=high.z {
            for cx in low.x..=high.x {
                let pos = ChunkPos::new(cx, cz);
                if self.ctx.world.cached(pos).is_none() {
                    let chunk = self.ctx.world.generate(pos);
                    self.ctx.world.insert(chunk);
                }
            }
        }
    }

    /// Puts `contents` in the container at `at`, replacing whatever was
    /// there, and redraws it if it is a rack -- a rack's id carries a
    /// picture of what hangs on it (`refresh_rack_block`).
    pub fn fill_container(&self, at: (i32, i32, i32), contents: primitive_shared::inventory::Inventory) {
        self.ctx.chests.lock().unwrap_or_else(|e| e.into_inner()).edit(at, |chest| *chest = contents);
        refresh_rack_block(&self.ctx, at);
        broadcast_chest_state(&self.ctx, at);
    }

    /// Hangs `count` of `raw` on the rack at `at`, `progress` of the way
    /// through its cure: `showcase::rack_stock`'s first run, at a cell of
    /// the caller's choosing. `at` is the rack's container cell -- the
    /// anchor of a rack of two by two (`types::rack_anchor`).
    pub fn hang_on_rack(&self, at: (i32, i32, i32), raw: primitive_shared::types::BlockId, count: u32, progress: f32) {
        {
            let mut chests = self.ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
            let mut racks = self.ctx.drying.lock().unwrap_or_else(|e| e.into_inner());
            chests.edit(at, |contents| {
                contents.put_in_slot(
                    primitive_shared::rack::HIDE_SLOT,
                    primitive_shared::inventory::Stack::new(raw, count),
                );
            });
            racks.set_progress(at, progress);
        }
        refresh_rack_block(&self.ctx, at);
    }

    /// Puts a raft on the water at `aim`, its bow along `yaw` -- the
    /// player's own launch (`raft::launch`, which pushes it out a little
    /// along the look rather than refuse it against a bank), without a
    /// player holding one. `None` where there is no water a raft fits on.
    pub fn launch_raft(&self, aim: [f64; 3], yaw: f32) -> Option<primitive_shared::protocol::EntityId> {
        // In the server's range, as a player's own launch arrives: a raft
        // put down a ring outside it never moved (the globe's seam
        // scenario, launched west of the cut that begins the range).
        let aim = [self.ctx.world.wrap().wrap(aim[0], primitive_shared::wrap::Row::of(aim[2])), aim[1], aim[2]];
        let body = primitive_shared::raft::launch(aim, yaw, &|x, y, z| self.ctx.world.cached_block(x, y, z))?;
        self.ctx.rafts.lock().unwrap_or_else(|e| e.into_inner()).launch(body)
    }

    /// Where the server has a raft: its body, or `None` for no such raft.
    /// For the scenarios that hold a client's raft to the server's.
    pub fn raft_body(&self, id: primitive_shared::protocol::EntityId) -> Option<primitive_shared::raft::Body> {
        self.ctx.rafts.lock().unwrap_or_else(|e| e.into_inner()).get(id).map(|raft| raft.body)
    }

    /// One step of the rot clock over every trap, snare and salt pan, now,
    /// in the weather the sky has -- the step the tick loop's rot pass takes
    /// four times a day (`fill_traps`). For the scenarios, which cannot wait
    /// a quarter of a day for a hare.
    pub fn step_traps(&self) {
        let weather = self.ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
        fill_traps(&self.ctx, self.ctx.clock.time_of_day(), weather);
    }

    /// `steps` of the rot clock's slow changes -- a cheese ripening, a must
    /// working, a pot drying (`rot::Rot::cure_inventory`) -- over the one
    /// player's pack, in air at `temperature_c` and otherwise the air they
    /// stand in. For the scenarios: a cellar is a temperature, and two days
    /// in one is not a thing a test waits for.
    pub fn work_pack(&self, steps: u64, temperature_c: f32) {
        let Some(handle) = self.ctx.registry.handles().into_iter().next() else {
            return;
        };
        {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let air = logic::climate::Ambient { temperature_c, ..state.ambient };
            for step in 1..=steps {
                logic::rot::Rot::cure_inventory(&mut state.inventory, step, &air);
            }
            state.inventory_dirty = true;
        }
        send_inventory(&handle);
    }

    /// `steps` of the rot clock's ageing over the one player's pack, from
    /// step one, as the tick's rot pass ages it four times a day out of
    /// doors (`rot::Rot::age_inventory`). `work_pack`'s argument: a fortnight
    /// of a larder going off is not a thing a test waits for.
    pub fn age_pack(&self, steps: u64) {
        let Some(handle) = self.ctx.registry.handles().into_iter().next() else {
            return;
        };
        {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            for step in 1..=steps {
                logic::rot::Rot::age_inventory(&mut state.inventory, step);
            }
            state.inventory_dirty = true;
        }
        send_inventory(&handle);
    }

    /// The one player's body temperature, in `body`'s degrees.
    pub fn player_body_c(&self) -> Option<f32> {
        let handle = self.ctx.registry.handles().into_iter().next()?;
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        Some(state.vitals.temperature())
    }

    /// Takes `amount` of health off the one connected player, as `cause`,
    /// down the real path: `Vitals::hurt` and `report_vitals`, so a player
    /// this puts on the ground is told so and one it kills leaves a corpse.
    ///
    /// A door for the scenarios, for the reason the others are: starving a
    /// player to the ground for real is minutes of rolls
    /// (`food::STARVATION_ROLL_SECONDS`), and the question a scenario asks
    /// is what happens *after*.
    pub fn hurt_player(&self, amount: f32, cause: &str) {
        if let Some(handle) = self.ctx.registry.handles().into_iter().next() {
            let outcome = handle.state.lock().unwrap_or_else(|e| e.into_inner()).vitals.hurt(amount, cause);
            report_vitals(&self.ctx, &handle, outcome);
            send_downed(&handle);
        }
    }

    /// The one connected player's clock on the ground, as the server has it.
    pub fn player_downed(&self) -> Option<primitive_shared::downed::Down> {
        let handle = self.ctx.registry.handles().into_iter().next()?;
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.vitals.downed()
    }

    /// Sets the one player's body temperature, as a cold night would have.
    pub fn chill_player(&self, body_c: f32) {
        if let Some(handle) = self.ctx.registry.handles().into_iter().next() {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let wet = state.vitals.wetness();
            state.vitals.set_warmth(body_c, wet);
        }
    }

    /// Runs until something stops it (`/stop`, or `request_shutdown`),
    /// then disconnects players and saves.
    pub async fn wait(self) {
        let _ = self.accept.await;
        shutdown(&self.ctx, self.world_dir.clone()).await;
    }

    /// Stops the server and waits for the world to be saved.
    ///
    /// Worth waiting for: this is what runs when a singleplayer session
    /// ends, and returning before the save completes would lose whatever
    /// the player built since the last autosave.
    pub async fn stop(self) {
        self.request_shutdown();
        self.wait().await;
    }
}

/// Starts a server and returns once it is accepting connections.
///
/// Binding happens here rather than inside the spawned task so that a
/// port already in use is an error the caller can show, and so the
/// chosen port is known by the time this returns.
pub async fn start(settings: ServerSettings, options: RunOptions) -> anyhow::Result<Server> {
    let listener = TcpListener::bind(&settings.bind_addr)
        .await
        .map_err(|e| anyhow::anyhow!("could not bind {}: {e}", settings.bind_addr))?;
    let address = listener.local_addr()?;
    // **Everyone an operator, only where only one person can knock.**
    // `local_operator` is safe because a world inside the game is bound
    // to loopback; the same switch on an address the network can reach
    // hands the whole server to every stranger who connects. Refused
    // rather than warned about, since nothing that starts that way is
    // ever what somebody meant.
    if options.local_operator && !address.ip().is_loopback() {
        anyhow::bail!(
            "refusing to start: every player would be an operator (local_operator) on {address},              which is not a loopback address"
        );
    }

    // The Rust mods, before the context: their chains are part of it
    // (`Context::rust`), and the first chunk this world makes already goes
    // through them.
    let mut options = options;
    if options.rust_mods.is_none() {
        options.rust_mods = Some(load_rust_mods(&settings, options));
    }

    let ctx = build_context(settings, options)?;

    if options.logging {
        let spawn = ctx.world.spawn_point();
        say!(ctx.admin.log, 
            "[server] \"{}\" listening on {} | seed {} | tick {:.0} Hz | view {} chunks | \
             max {} players | anti-cheat {} | spawn ({:.1}, {:.1}, {:.1})",
            ctx.settings.server_name,
            address,
            ctx.world.seed(),
            ctx.settings.tick_rate_hz,
            ctx.settings.view_distance_chunks,
            ctx.settings.max_players,
            if ctx.settings.anticheat.enabled { "on" } else { "OFF" },
            spawn.0,
            spawn.1,
            spawn.2,
        );
    }

    // --- plugins ---
    if options.plugins {
        {
            let mut host = ctx.plugins.lock().unwrap_or_else(|e| e.into_inner());
            for line in host.load_dir(&PathBuf::from(&ctx.settings.plugin_dir)) {
                say!(ctx.admin.log, "[plugins] {line}");
            }
            say!(ctx.admin.log, "[plugins] {} active", host.active_count());
        }
        fire_plugin_hook(&ctx, "on_load", Vec::new(), None);
    }

    // --- the door ---
    //
    // Said once, at the top of the log, where an operator reading why a
    // stranger walked off with their pack will look first.
    if options.logging {
        say!(ctx.admin.log, 
            "[auth] server key {} (players see this if they are asked whether to trust it)",
            primitive_shared::secure::fingerprint(&ctx.server_key.public)
        );
        if ctx.server_password.is_some() {
            say!(ctx.admin.log, "[auth] the server asks for a password");
        }
        let shut = door_is_shut(&ctx);
        if !shut && !ctx.credentials.any_passwords() {
            say!(ctx.admin.log, 
                "[auth] WARNING: nobody's identity is checked here -- whoever types a name plays as \
                 that name, its pack and its operator rights included. Enable plugins/auth (or \
                 another login plugin), or set require_verification."
            );
        }
        // **Every operator whose name has no password, by name.** Such a
        // record is not believed for a session that proved nothing
        // (`profile_says_operator`), so these are operators nobody can be
        // -- and on a server from before that rule, names a stranger
        // could have walked in as. Either way the owner needs the list.
        let unguarded = operators_without_passwords(&ctx);
        if !unguarded.is_empty() && !options.local_operator {
            say!(ctx.admin.log, 
                "[auth] WARNING: operator(s) with no password: {}. Their rights count only for a                  session that typed a password or holds a device key; give each name a password                  (/deop, choose one at the door, /op again).",
                unguarded.join(", ")
            );
        }
        if ctx.credentials.any_passwords() && !door_wants_a_plugin(&ctx) {
            say!(ctx.admin.log, 
                "[auth] WARNING: some names here have passwords and no plugin answers \
                 on_join_unverified to ask for them: those names get in only from devices \
                 that logged in by password before. Enable plugins/auth."
            );
        }
        if ctx.settings.require_verification && !door_wants_a_plugin(&ctx) {
            say!(ctx.admin.log, 
                "[auth] WARNING: require_verification is on and no plugin answers on_join_unverified: \
                 only devices that logged in by password before can get in. Enable plugins/auth."
            );
        }
    }

    // --- native mods ---
    //
    // After the plugins, so a mod that runs a command in `on_load` runs
    // it against a server whose scripts are already in place -- but on
    // a switch of its own, because singleplayer wants these and not
    // those. See `logic::mods` for the order within the load itself.
    #[cfg(feature = "mods")]
    if options.mods {
        // Whatever each mod saved last time, restored before any of them
        // is called -- a mod's `on_load` is exactly where it will ask
        // for its blob.
        if let Some(dir) = &ctx.world_dir {
            match load_mod_blobs(dir) {
                Ok(blobs) if !blobs.is_empty() => {
                    let count = blobs.len();
                    ctx.mods
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .restore_blobs(blobs);
                    if options.logging {
                        say!(ctx.admin.log, "[mods] restored saved state for {count} mod(s)");
                    }
                }
                Ok(_) => {}
                Err(e) => say!(err ctx.admin.log, "[mods] could not read saved mod state: {e}"),
            }
        }
        let dir = PathBuf::from(&ctx.settings.mod_dir);
        // **Whether to say any of this out loud.**
        //
        // A singleplayer client is quiet on purpose: its stdout is the
        // player's, and "no mod directory at mods" every time somebody
        // opens a world is noise about a feature they are not using.
        // But a player who *did* put a folder there wants to know what
        // became of it -- a mod that refused to load is otherwise a
        // mod that silently does nothing. So: no folder and no logging,
        // say nothing; a folder, say everything, exactly as a dedicated
        // server does.
        let announce = options.logging || dir.is_dir();
        let host = mods::HostContext(Arc::clone(&ctx));
        // Opening the libraries under the lock is safe -- nothing a mod
        // runs at that point can reach back, because the entry point is
        // handed a table and told to describe itself. `start_all` is
        // where the mods' own code runs, and it takes no lock across a
        // call.
        let lines = {
            let mut mods = ctx.mods.lock().unwrap_or_else(|e| e.into_inner());
            mods.load_dir(&dir, host)
        };
        for line in lines {
            if announce {
                say!(ctx.admin.log, "[mods] {line}");
            }
        }
        for line in mods::start_all(&ctx) {
            if announce {
                say!(ctx.admin.log, "[mods] {line}");
            }
        }
        let active = ctx
            .mods
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .active_count();
        if announce {
            say!(ctx.admin.log, "[mods] {active} active");
        }
        // ...and now the terrain hook, because now there is something to
        // hook. Installed after `start_all`, which is where a mod calls
        // `register_decorator`, and before the spawn area is queued
        // below -- so the first chunk this world ever makes is already
        // decorated.
        install_chunk_decorators(&ctx);
        // The server is up. Told after the load rather than during it,
        // so a mod's `ServerStarted` handler sees every other mod.
        let _ = notify_mods!(
            &ctx,
            primitive_modapi::Event::ServerStarted,
            primitive_modapi::EventData::default()
        );
    }

    // The spawn area, made now rather than when somebody walks into it.
    //
    // Queued rather than generated here: `start` returns as soon as the
    // socket is accepting, and a server that spent a second on terrain
    // before opening its port would look like a server that failed to
    // start. The pool has nothing else to do at this moment, so by the
    // time the first client has finished its handshake the ground under
    // the spawn point is already there.
    //
    // **A disc, because that is what a client asks for.** The streamer
    // keeps a circle round the player (see
    // `primitive_client::chunk_manager::inside`), so the corners of a
    // square here are terrain generated at startup that nobody will
    // request -- a quarter of the work, spent before the first player
    // has finished their handshake.
    if ctx.settings.pregenerate_radius_chunks > 0 {
        let spawn = ctx.world.spawn_point();
        let centre = ChunkPos::from_world(spawn.0, spawn.2);
        let r = ctx.settings.pregenerate_radius_chunks;
        ctx.chunks.request_many((-r..=r).flat_map(|dz| {
            (-r..=r).filter_map(move |dx| {
                let distance = (dx * dx + dz * dz) as i64;
                // The priority and the test are the same number: nearest
                // first, and nothing past the radius at all.
                (distance <= (r * r) as i64)
                    .then(|| (ChunkPos::new(centre.x + dx, centre.z + dz), distance))
            })
        }));
    }

    tokio::spawn(tick_loop(Arc::clone(&ctx)));
    if options.console {
        tokio::spawn(console_loop(Arc::clone(&ctx)));
        // **The bans, for the server a terminal runs.** Beside its settings
        // file, as that file is beside the binary (`admin::Bans` says why
        // not in the world). Not for a world inside the game: there is
        // nobody there to ban, and no folder of the server's own to keep
        // the list in.
        match admin::Bans::load(std::path::Path::new(admin::BANS_FILE)) {
            Ok(bans) => *ctx.admin.bans.lock().unwrap_or_else(|e| e.into_inner()) = bans,
            Err(e) => say!(err ctx.admin.log, "[server] could not read {}: {e}", admin::BANS_FILE),
        }
    }
    // **The console's other door** (`admin::Inbox`): lines handed in by a mod
    // and run here, by the server's own code. Spawned for every server --
    // it waits on a `Notify` and costs nothing until a line arrives.
    tokio::spawn(admin::inbox_loop(Arc::clone(&ctx)));
    let world_dir = ctx.world_dir.clone();
    if let Some(dir) = world_dir.clone() {
        tokio::spawn(autosave_loop(Arc::clone(&ctx), dir));
    }
    // Always on a server that logs: whether the line is *printed* is the
    // setting's (`stats_loop`).
    if options.logging {
        tokio::spawn(stats_loop(Arc::clone(&ctx)));
    }

    let accept = tokio::spawn(accept_loop(Arc::clone(&ctx), listener));

    Ok(Server {
        address,
        ctx,
        accept,
        world_dir,
        network: None,
    })
}

/// Starts a server and runs it to completion, also stopping on Ctrl-C.
///
/// Ctrl-C handling lives here rather than in `start` because an embedded
/// server has no business intercepting the *game's* interrupt.
pub async fn run(settings: ServerSettings, options: RunOptions) -> anyhow::Result<()> {
    let server = start(settings, options).await?;
    let ctx = Arc::clone(&server.ctx);
    {
        let ctx = Arc::clone(&ctx);
        tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok() {
                say!(ctx.admin.log, "\n[server] shutdown requested");
                ctx.request_shutdown();
            }
        });
    }
    // **The console window closed, the user logging off, Windows shutting
    // down: each a shutdown with a save, as Ctrl-C is.** Only Ctrl-C was
    // heard, and a server whose console was closed with its cross was
    // killed where it stood -- "вырубил сервер, а тот не сохранился":
    // everything since the last autosave gone. Windows waits for the
    // handler of these three, and tokio's parks its thread until the
    // process ends, so the save runs to the end of `wait` and the process
    // exits on its own -- within the five seconds Windows gives a closed
    // console, which a save of a server's world takes well inside.
    #[cfg(windows)]
    {
        use tokio::signal::windows::{ctrl_close, ctrl_logoff, ctrl_shutdown};
        let stop = |what: &'static str| {
            let ctx = Arc::clone(&ctx);
            move || {
                say!(ctx.admin.log, "\n[server] {what}: saving and stopping");
                ctx.request_shutdown();
            }
        };
        if let Ok(mut close) = ctrl_close() {
            let stop = stop("console closed");
            tokio::spawn(async move {
                if close.recv().await.is_some() {
                    stop();
                }
            });
        }
        if let Ok(mut logoff) = ctrl_logoff() {
            let stop = stop("logging off");
            tokio::spawn(async move {
                if logoff.recv().await.is_some() {
                    stop();
                }
            });
        }
        if let Ok(mut shutdown) = ctrl_shutdown() {
            let stop = stop("Windows shutting down");
            tokio::spawn(async move {
                if shutdown.recv().await.is_some() {
                    stop();
                }
            });
        }
    }
    server.wait().await;
    Ok(())
}

/// A context with nothing running on it, for tests.
///
/// The ordinary way in is [`start`], which binds a socket and spawns
/// four background loops -- more than a test of one subsystem wants, and
/// a port a test of one subsystem should not be taking. This is the same
/// construction without any of that.
///
/// Panics rather than returning a `Result`, which is what a test wants
/// from a fixture: a context that could not be built is not a case to
/// handle, it is a broken test.
pub fn test_context(settings: ServerSettings, options: RunOptions) -> Arc<Context> {
    build_context_keyed(settings, options, false).expect("a context with no world directory cannot fail")
}

fn build_context(settings: ServerSettings, options: RunOptions) -> anyhow::Result<Arc<Context>> {
    build_context_keyed(settings, options, true)
}

/// `keep_key`: whether the server's key is read from (and first written
/// to) the world's folder. **Never for `test_context`**, whose callers
/// mostly hand it the default settings -- `world_dir = "world"`, relative
/// to wherever the tests run -- and a key written there was a `world/`
/// folder appearing in the source tree after every test run. A context
/// nobody connects to has no use for a permanent identity.
fn build_context_keyed(
    settings: ServerSettings,
    options: RunOptions,
    keep_key: bool,
) -> anyhow::Result<Arc<Context>> {
    let world_dir = if settings.world_dir.trim().is_empty() {
        None
    } else {
        Some(PathBuf::from(&settings.world_dir))
    };
    // Made first, so what the start says is in the log a panel reads.
    let admin = admin::Admin::default();
    // **A restore asked for while the world was running, done before
    // anything reads it** (`admin::schedule_restore` says why not then).
    // Before `recover`, which then finishes or forgets whatever half-written
    // save the restored copy may hold, exactly as for the world it replaced.
    if let Some(dir) = &world_dir {
        for line in admin::restore_pending(dir) {
            say!(admin.log, "{line}");
        }
    }
    // **A save a crash cut short is finished or forgotten first**
    // (`stores::recover`), before any store is read: the world opens on one
    // moment, never on the new packs beside the old chests.
    if let Some(dir) = &world_dir {
        stores::recover(dir);
    }
    // The planet's cut and the spawn, read from beside the save or found
    // once and kept there: see `world::laid_planet`. Not for a test
    // context, whose default `world_dir` is a folder in the source tree.
    let mut world = World::opened(
        settings.world_seed,
        settings.world_preset,
        settings.world_zone,
        settings.world_scale,
        settings.world_planet,
        settings.world_landing,
        settings.world_edition,
        settings.max_cached_chunks,
        world_dir.as_deref().filter(|_| keep_key),
    );
    // **The world's grass grows as thick as the world was made with**, in
    // the blocks and not only in the blades a client draws: see
    // `WorldGen::grow_meadow`. Before the first chunk is generated.
    world.grow_meadow(settings.grass_density);
    let world = Arc::new(world);
    // **No drought in the test world**, held at nought the way `/drought 0`
    // holds it: a field plot that yellowed and a farm that died in the
    // fifth summer of somebody's test world would be the seed's weather
    // standing in front of whatever was being tried. An operator's
    // `/drought` still says otherwise, and a scenario about droughts says so
    // itself (`Server::hold_drought`). The ground's own upheavals are the
    // world's setting, not this: see `Menu::apply`'s `StepPreset`.
    if settings.world_preset == primitive_shared::worldgen::Preset::Test {
        world.hold_drought(Some(0.0));
    }
    if let Some(dir) = &world_dir {
        match world.load(dir) {
            Ok(0) if options.logging => say!(admin.log, "[world] no saved edits in {}", dir.display()),
            Ok(0) => {}
            Ok(n) if options.logging => {
                say!(admin.log, "[world] restored {n} block edit(s) from {}", dir.display())
            }
            Ok(_) => {}
            Err(e) => say!(err admin.log, "[world] could not load {}: {e}", dir.display()),
        }
    }

    // Chests, from their own file beside the world's. A world saved
    // before chests existed has no such file, which reads as "no
    // chests" -- see `containers`.
    let mut chests = containers::Chests::new();
    if let Some(dir) = &world_dir {
        match chests.load(dir) {
            Ok(0) => {}
            Ok(n) if options.logging => say!(admin.log, "[world] restored {n} chest(s)"),
            Ok(_) => {}
            Err(e) => say!(err admin.log, "[world] could not load chests: {e}"),
        }
    }

    // The test world's chests, on the first run of a world that has
    // them.
    //
    // **Only when the store is empty**, which is the whole of the
    // "first run" test and is deliberately not a flag in a file. A
    // player who empties the plaza chests has emptied them; a world that
    // restocked itself every restart would be a world where nothing a
    // player did to a chest lasted the evening. The cost of the rule is
    // that a player who breaks *every* chest in the world gets a fresh
    // set on the next start, which is a strange thing to do and a
    // harmless thing to be handed.
    if settings.world_preset == primitive_shared::worldgen::Preset::Test && chests.is_empty() {
        for (at, inventory) in primitive_shared::showcase::chest_stock() {
            chests.edit(at, |chest| *chest = inventory);
        }
        // ...and the open caches, whose holders are containers at their
        // cell exactly as a chest is (`logic::caches`).
        for (at, inventory) in primitive_shared::showcase::cache_stock().open {
            chests.edit(at, |store| *store = inventory);
        }
        if options.logging {
            say!(admin.log, "[world] stocked {} chest(s) for the test world", chests.len());
        }
    }

    // ...and the fires, from a file of their own beside both. Same
    // story: a world saved before fires existed has none, which reads
    // as "nothing is burning".
    let mut fires = fire::Fires::new();
    if let Some(dir) = &world_dir {
        match fires.load(dir) {
            Ok(0) => {}
            Ok(n) if options.logging => say!(admin.log, "[world] {n} fire(s) still burning"),
            Ok(_) => {}
            Err(e) => say!(err admin.log, "[world] could not load fires: {e}"),
        }
    }

    // ...and whatever is alight that is not a hearth, and the standing
    // torches -- see `logic::wildfire`. A world from before has none.
    let mut wildfire = crate::logic::wildfire::Wildfire::new();
    if let Some(dir) = &world_dir {
        match wildfire.load(dir) {
            Ok(0) => {}
            Ok(n) if options.logging => say!(admin.log, "[world] {n} burning block(s) and standing torch(es)"),
            Ok(_) => {}
            Err(e) => say!(err admin.log, "[world] could not load what is burning: {e}"),
        }
    }

    // ...and how long each dry field has stood thirsty in a drought, which a
    // restart must not hand back to it (`Growth::load_parched`).
    let mut growth = growth::Growth::new();
    if let Some(dir) = &world_dir {
        match growth.load_parched(dir) {
            Ok(0) => {}
            Ok(n) if options.logging => say!(admin.log, "[world] {n} field(s) thirsty in a drought"),
            Ok(_) => {}
            Err(e) => say!(err admin.log, "[world] could not load the fields' thirst: {e}"),
        }
        if let Err(e) = growth.load_ripening(dir) {
            say!(err admin.log, "[world] could not load what is growing: {e}");
        }
    }

    // ...and the ground: how soaked the hills are, what is warning, which
    // dug halls are being watched -- see `logic::upheaval`. A world from
    // before has dry hills and nothing warning.
    let mut upheaval = crate::logic::upheaval::Upheaval::new(settings.world_seed, settings.ground_events);
    if let Some(dir) = &world_dir {
        match upheaval.load(dir) {
            Ok(0) => {}
            Ok(n) if options.logging => say!(admin.log, "[world] {n} warning(s) standing and hall(s) watched"),
            Ok(_) => {}
            Err(e) => say!(err admin.log, "[world] could not load the ground's warnings: {e}"),
        }
    }
    // Which of the two places that can say how often the ground moves won,
    // said once, so an operator wondering why a world set to "off" still
    // moves has the answer in the log (`Upheaval::load`).
    if options.logging {
        say!(admin.log, "[world] the ground moves on its own: {} ({})", upheaval.frequency().name(), upheaval.frequency_source());
    }

    // ...and how far gone every carcass is, from a file beside them.
    // A world saved before carcasses spoiled has none, which reads as
    // "every kill out there is fresh" -- see `logic::carrion`.
    let mut carrion = carrion::Carrion::new();
    // ...and what was lying on the ground and stuck in it: the drops, each as
    // old as it was, and the arrows in the trees. A world saved before either
    // was kept has none -- the ground as every restart used to leave it. See
    // `items::Items::load` and `arrows::Arrows::load`.
    let mut litter = items::Items::new();
    let mut stuck = logic::arrows::Arrows::new();
    if let Some(dir) = &world_dir {
        match litter.load(dir, Instant::now()) {
            Ok(0) => {}
            Ok(n) if options.logging => say!(admin.log, "[world] {n} thing(s) lying on the ground"),
            Ok(_) => {}
            Err(e) => say!(err admin.log, "[world] could not load what was lying on the ground: {e}"),
        }
        match stuck.load(dir) {
            Ok(0) => {}
            Ok(n) if options.logging => say!(admin.log, "[world] {n} arrow(s) stuck where they were shot"),
            Ok(_) => {}
            Err(e) => say!(err admin.log, "[world] could not load the stuck arrows: {e}"),
        }
    }
    if let Some(dir) = &world_dir {
        match carrion.load(dir) {
            Ok(0) => {}
            Ok(n) if options.logging => say!(admin.log, "[world] {n} carcass(es) going off"),
            Ok(_) => {}
            Err(e) => say!(err admin.log, "[world] could not load carrion: {e}"),
        }
    }

    // ...and the kept animals, parked until somebody comes near them. A
    // world saved before animals were kept has none, and every animal in it
    // is as wild as it always was -- see `Animals::load_herd`.
    let mut herd = animals::Animals::new();
    if let Some(dir) = &world_dir {
        match herd.load_herd(dir) {
            Ok(0) => {}
            Ok(n) if options.logging => say!(admin.log, "[world] {n} kept animal(s)"),
            Ok(_) => {}
            Err(e) => say!(err admin.log, "[world] could not load the kept animals: {e}"),
        }
    }
    if settings.world_preset == primitive_shared::worldgen::Preset::Test {
        // The day the world opens on, which is what the stocked animals
        // count their absence from: the clock below reads the same file.
        let today = world_dir.as_ref().and_then(|dir| load_time_of_day(dir)).unwrap_or(settings.start_time_of_day);
        let stocked = stock_the_test_world_animals(&mut herd, today);
        if options.logging && stocked > 0 {
            say!(admin.log, "[world] put {stocked} kept animal(s) in the test world's paddock and menagerie");
        }
    }

    // ...and where the players live, which is where the rats come out. A
    // world saved before the map was has none: nobody lives anywhere yet,
    // and the house is found again in the few minutes it always took.
    let mut vermin = logic::vermin::Vermin::new();
    if let Some(dir) = &world_dir {
        match vermin.load(dir) {
            Ok(0) => {}
            Ok(n) if options.logging => say!(admin.log, "[world] {n} lived-in place(s) remembered"),
            Ok(_) => {}
            Err(e) => say!(err admin.log, "[world] could not load where the players live: {e}"),
        }
    }

    // ...and where the fish traps are, from a file of their own. A world
    // saved before traps has none; the fish already in a trap are in the
    // block and do not need the file. See `logic::fishing`.
    let mut fishing = crate::logic::fishing::Fishing::new();
    if let Some(dir) = &world_dir {
        match fishing.load(dir) {
            Ok(0) => {}
            Ok(n) if options.logging => say!(admin.log, "[world] {n} fish trap(s) in the water"),
            Ok(_) => {}
            Err(e) => say!(err admin.log, "[world] could not load traps.bin, so no trap fills until it is touched: {e}"),
        }
    }

    // ...and the rafts, where they were left. A world saved before rafts
    // has none. See `Rafts::load` for why a file that cannot be read is
    // said out loud rather than read as an empty lake.
    // **`stalls.bin` is not read, and not removed.** It was who owned each
    // barter stall and what it asked; the stall is gone (`World::load` turns
    // each one standing into a chest), and a chest has no owner and no price,
    // so there is nothing in that file a world of this build could use. Left
    // on the disk rather than deleted, because a file this server never opens
    // cannot break a load, and deleting a player's file to tidy up is a thing
    // nobody can undo.

    let mut rafts = rafts::Rafts::new();
    if let Some(dir) = &world_dir {
        match rafts.load(dir) {
            Ok(0) => {}
            Ok(n) if options.logging => say!(admin.log, "[world] {n} raft(s) on the water"),
            Ok(_) => {}
            Err(e) => say!(err admin.log, "[world] could not load rafts: {e}"),
        }
    }

    // ...and what is in the pit kilns and log piles, and how long each has
    // left to burn, from a file of its own. A world saved before pits
    // existed has none, which reads as "nothing is in any pit".
    let mut pits = crate::logic::pits::Pits::new();
    if let Some(dir) = &world_dir {
        match pits.load(dir) {
            Ok(0) => {}
            Ok(n) if options.logging => say!(admin.log, "[world] {n} pit kiln(s) and log pile(s) with something in them"),
            Ok(_) => {}
            Err(e) => say!(err admin.log, "[world] could not load pits.bin, so every pit starts empty: {e}"),
        }
    }
    // The test world's kilns, on the chests' "first run" rule: pottery in
    // every kiln the plot was built with, so each stage can be taken on
    // from where it stands.
    if settings.world_preset == primitive_shared::worldgen::Preset::Test && pits.is_empty() {
        for (at, pottery) in primitive_shared::showcase::pit_kiln_stock() {
            pits.stock_kiln(at, &pottery);
        }
    }

    // ...and the hearths the test world was *built* alight.
    //
    // **A lit block is not a burning fire.** Fire is state in the map
    // above, and the only thing that ever puts an entry in it is a
    // player striking flint -- so a hearth the generator drew as lit
    // draws as lit, throws light as lit, and refuses to cook anything,
    // because nothing ever told `Fires` it exists. Registering them here
    // is what makes the plaza's fire a fire.
    //
    // Read out of the *world* rather than out of the generator, so a
    // hearth a player has since broken or let go out is not relit behind
    // their back -- `generate` is generation with the player's own edits
    // laid over it. And only when nothing is burning at all, which is
    // the same "first run" test the chests use above.
    if settings.world_preset == primitive_shared::worldgen::Preset::Test && fires.is_empty() {
        for pos in primitive_shared::showcase::built_chunks() {
            let chunk = world.generate(pos);
            for y in 0..primitive_shared::types::CHUNK_SIZE_Y {
                for z in 0..primitive_shared::types::CHUNK_SIZE_Z {
                    for x in 0..primitive_shared::types::CHUNK_SIZE_X {
                        let block = chunk.get(x, y, z);
                        let at = (
                            pos.x * primitive_shared::types::CHUNK_SIZE_X as i32 + x as i32,
                            y as i32,
                            pos.z * primitive_shared::types::CHUNK_SIZE_Z as i32 + z as i32,
                        );
                        // A burning kiln or pile the world was born with is
                        // the same story on the pits' own clock: queued, so
                        // the first tick times it (`Pits::step`).
                        if primitive_shared::pit::smokes(block) {
                            pits.on_block_changed(at.0, at.1, at.2);
                        }
                        if !primitive_shared::types::is_burning(block) {
                            continue;
                        }
                        fires.light(at);
                    }
                }
            }
        }
        if options.logging && !fires.is_empty() {
            say!(admin.log, "[world] lit {} hearth(s) for the test world", fires.len());
        }
    }

    // ...and the racks, from a file of their own beside both. Same
    // story again: a world saved before racks existed has none, which
    // reads as "nothing is drying".
    let mut racks = drying::Drying::new();
    if let Some(dir) = &world_dir {
        match racks.load(dir) {
            // **The skins out of a world saved before racks had an
            // inside.** They used to live in the rack file; they live in
            // the container store now, and a world that opened with
            // every frame mysteriously bare would be this change eating
            // a player's hides. See `Drying::load`.
            Ok(skins) => {
                for (at, raw) in &skins {
                    chests.edit(*at, |contents| {
                        contents.put_in_slot(
                            primitive_shared::rack::HIDE_SLOT,
                            primitive_shared::inventory::Stack::new(*raw, 1),
                        );
                    });
                }
                if options.logging && !skins.is_empty() {
                    say!(admin.log, "[world] moved {} hide(s) onto the new racks", skins.len());
                }
                if options.logging && !racks.is_empty() {
                    say!(admin.log, "[world] {} hide(s) still drying", racks.len());
                }
            }
            Err(e) => say!(err admin.log, "[world] could not load racks: {e}"),
        }
    }
    // ...and the peat lying out to dry, from its own file on the same terms.
    let mut sods = peat::Peat::new();
    if let Some(dir) = &world_dir {
        match sods.load(dir) {
            Ok(n) if options.logging && n > 0 => say!(admin.log, "[world] {n} sod(s) of peat drying on the ground"),
            Ok(_) => {}
            Err(e) => say!(err admin.log, "[world] could not load the peat: {e}"),
        }
    }
    // ...and what is buried, from its own file on the same terms.
    let mut buried = logic::caches::Caches::new();
    if let Some(dir) = &world_dir {
        match buried.load(dir) {
            Ok(n) if options.logging && n > 0 => say!(admin.log, "[world] {n} cache(s) in the ground"),
            Ok(_) => {}
            Err(e) => say!(err admin.log, "[world] could not load the caches: {e}"),
        }
    }
    // The test world's two buried caches, on the chests' first-run terms:
    // only when nothing is buried anywhere. See `showcase::cache_stock`.
    if settings.world_preset == primitive_shared::worldgen::Preset::Test && buried.is_empty() {
        for (at, holder, contents) in primitive_shared::showcase::cache_stock().buried {
            buried.bury(at, logic::caches::Buried { holder, contents });
        }
    }
    // ...and the walls drying where they were laid.
    let mut wet_walls = walls::Walls::new();
    if let Some(dir) = &world_dir {
        match wet_walls.load(dir) {
            Ok(n) if options.logging && n > 0 => say!(admin.log, "[world] {n} wall(s) drying"),
            Ok(_) => {}
            Err(e) => say!(err admin.log, "[world] could not load the drying walls: {e}"),
        }
    }

    // ...and the hides the test world was built with already on its
    // racks.
    //
    // **A rack the generator drew is an empty rack**, because a rack is
    // a block and what is on it is server state -- the same split the
    // lit hearths above have, and for the same reason. Without this the
    // *end* of the drying process is twelve minutes away from a fresh
    // world, which is twelve minutes of not being able to check that it
    // works. See `showcase::rack_stock` for what arrives and how far
    // along.
    //
    // Only when nothing is drying at all, which is the same "first run"
    // test the chests and the fires use: a player who took the hides off
    // has taken them off.
    if settings.world_preset == primitive_shared::worldgen::Preset::Test && racks.is_empty() {
        for (at, raw, progress) in primitive_shared::showcase::rack_stock() {
            chests.edit(at, |contents| {
                contents.put_in_slot(
                    primitive_shared::rack::HIDE_SLOT,
                    primitive_shared::inventory::Stack::new(raw, 1),
                );
            });
            racks.set_progress(at, progress);
        }
        if options.logging && !racks.is_empty() {
            say!(admin.log, "[world] {} hide(s) already on the racks", racks.len());
        }
    }

    let mut profiles = profiles::Profiles::new();
    if let Some(dir) = &world_dir {
        match profiles.load(dir) {
            Ok(0) => {}
            Ok(n) if options.logging => say!(admin.log, "[players] restored {n} player profile(s)"),
            Ok(_) => {}
            Err(e) => say!(err admin.log, "[players] could not load profiles: {e}"),
        }
        if profiles.is_unreadable() {
            say!(err admin.log, 
                "[players] the players file is not one this build can read; it is left as it is, \
                 and nobody's progress this run will be saved over it"
            );
        }
    }

    let credentials = match &world_dir {
        Some(dir) => logic::credentials::Credentials::load(dir).map_err(|e| {
            anyhow::anyhow!("could not read the passwords in {}: {e}", dir.display())
        })?,
        None => logic::credentials::Credentials::in_memory(),
    };
    let server_key = logic::credentials::load_or_create_key(world_dir.as_deref().filter(|_| keep_key))
        .map_err(|e| anyhow::anyhow!("could not read or make the server's key: {e}"))?;
    let server_password = if !settings.server_password.is_empty() {
        Some(logic::credentials::hash_password(&settings.server_password))
    } else if !settings.server_password_hash.trim().is_empty() {
        Some(settings.server_password_hash.trim().to_string())
    } else {
        None
    };

    let ctx = Arc::new(Context {
        credentials: Arc::new(credentials),
        gate: Arc::new(net::gate::Gate::new()),
        password_jobs: Default::default(),
        server_key,
        server_password,
        chunks: chunkgen::ChunkService::start(
            Arc::clone(&world),
            settings.generator_threads,
        ),
        registry: Arc::new(
            Registry::new(settings.max_players, settings.max_connections_per_ip)
                .with_max_pending(settings.max_pending_connections),
        ),
        clock: Arc::new(WorldClock::new(
            // **The hour the world was left at, if it has one.** The
            // clock used to start at the setting every time, so a
            // player who logged out at dusk came back to mid-morning
            // and a world had no history of its own days at all. The
            // setting is what a *new* world starts at; a saved one
            // starts where it stopped.
            on_the_season_day(
                world_dir
                    .as_ref()
                    .and_then(|dir| load_time_of_day(dir))
                    .unwrap_or(settings.start_time_of_day),
                std::env::var("PRIMITIVE_SEASON_DAY").ok().as_deref(),
            ),
            settings.day_length_seconds,
            settings.tick_rate_hz,
        )),
        metrics: Arc::new(Metrics { tick_split: tick_split::TickSplitTotals::from_environment(), ..Default::default() }),
        admin,
        world: Arc::clone(&world),
        snow_held: std::sync::atomic::AtomicU8::new(snow_layers_from(
            std::env::var("PRIMITIVE_SNOW_LAYERS").ok().as_deref(),
        )),
        falling: std::sync::Mutex::new(falling::FallingBlocks::new()),
        tree_falls: std::sync::Mutex::new(Vec::new()),
        mechanics: std::sync::Mutex::new({
            let mut mechanics = simulation::Mechanics::new();
            // Water, which is the second mechanic written to this shape
            // and the first one that did not come with it. Registered
            // here rather than constructed with the world, because a
            // mechanic is a thing the server runs and not a thing the
            // world contains.
            mechanics.register(Box::new(water::Water::soaking()));
            // **The water a world comes back with, woken.** The flow's
            // queue is the only record of which water is moving, and it is
            // not saved: a jug poured or a dam broken just before a quit
            // came back as a standing block of water beside dry floor, and
            // stayed one until somebody edited a cell next to it. Every
            // saved cell of water is looked at once; water that had
            // settled is looked at and left, and a cell whose chunk is not
            // loaded waits for it as any flow does (`Water`).
            //
            // Only the water edits, not the air ones: a dug-out world has
            // tens of thousands of those, and a channel dug beside a lake
            // just before a quit is a much smaller loss than a startup
            // that queues a whole mine.
            for pos in world.edited_chunks() {
                for (at, block) in world.edits_in(pos) {
                    if primitive_shared::fluid::depth(block) > 0 {
                        mechanics.on_block_changed(at.0, at.1, at.2);
                    }
                }
            }
            mechanics
        }),
        spills: std::sync::Mutex::new(water::Spills::new()),
        items: std::sync::Mutex::new(litter),
        fires: std::sync::Mutex::new(fires),
        pits: std::sync::Mutex::new(pits),
        wildfire: std::sync::Mutex::new(wildfire),
        upheaval: std::sync::Mutex::new(upheaval),
        shelters: std::sync::Mutex::new(crate::logic::shelters::Shelters::new()),
        growth: std::sync::Mutex::new(growth),
        carrion: std::sync::Mutex::new(carrion),
        vermin: std::sync::Mutex::new(vermin),
        fishing: std::sync::Mutex::new(fishing),
        animals: std::sync::Mutex::new(herd),
        rafts: std::sync::Mutex::new(rafts),
        arrows: std::sync::Mutex::new(stuck),
        tracks: std::sync::Mutex::new(logic::tracks::Tracks::new()),
        sky: std::sync::Mutex::new(weather::Sky::new()),
        storm: std::sync::Mutex::new(lightning::Storm::new()),
        chests: std::sync::Mutex::new(chests),
        drying: std::sync::Mutex::new(racks),
        peat: std::sync::Mutex::new(sods),
        walls: std::sync::Mutex::new(wet_walls),
        caches: std::sync::Mutex::new(buried),
        smelting: std::sync::Mutex::new(smelting::Smelting::new()),
        mortars: std::sync::Mutex::new(logic::mortars::Mortars::new()),
        spits: std::sync::Mutex::new(logic::spits::Spits::new()),
        dry_turns: std::sync::Mutex::new(std::collections::HashMap::new()),
        #[cfg(feature = "mods")]
        mods: std::sync::Mutex::new(mods::ModHost::new()),
        rust: rustmod::ServerHooks::build(options.rust_mods.unwrap_or(rustmod::RustModSet::empty())),
        plugins: std::sync::Mutex::new(plugins::PluginHost::new()),
        rules: game::rules::the_owners(),
        profiles: std::sync::Mutex::new(profiles),
        settings,
        options,
        world_dir,
        shutdown: tokio::sync::watch::channel(false).0,
        started: Instant::now(),
        paused: std::sync::atomic::AtomicBool::new(false),
        still: stores::Still::default(),
        stall: std::sync::Mutex::new(None),
        late_wake_us: AtomicU64::new(0),
        pacer:options.ticks_by_hand.then(TickPacer::new),
    });

    // The terrain through the mods' chain, when one wraps it. Before
    // anything asks for a chunk: the spawn area is queued only after this
    // returns.
    if !ctx.rust.generate_chunk.is_native() {
        ctx.world.set_generator(ctx.rust.generate_chunk.clone());
    }

    Ok(ctx)
}

/// The Rust mods for a server started without a set: `mod_dir`'s, on a build
/// that can load them, or none. Says what it loaded the way the C mods'
/// load does -- out loud on a dedicated server, and in a local world only
/// when there was something there to say.
fn load_rust_mods(settings: &ServerSettings, options: RunOptions) -> &'static rustmod::RustModSet {
    #[cfg(feature = "mods")]
    if options.mods && !settings.mod_dir.trim().is_empty() {
        let set = rustmod::load_dir(std::path::Path::new(&settings.mod_dir), None);
        if options.logging || !set.report.is_empty() {
            for line in &set.report {
                println!("[rust mods] {line}");
            }
        }
        return set;
    }
    let _ = (settings, options);
    rustmod::RustModSet::empty()
}

/// Hands new sockets to `connection::handle_connection` and nothing else.
/// Returns when the server is asked to stop.
/// **Whether «команды и тестирование» makes this connection an operator**:
/// the switch is on (`RunOptions::local_operator`) and the connection came
/// in over loopback -- the world's own player, at the keyboard the server
/// runs under. A guest of a world opened to the network
/// (`Server::open_to_network`) is never one by the switch. Every place that
/// asks "is this player an operator" asks this first, or a guest would be
/// refused `/time` in the chat and handed it by a mod.
pub fn host_by_switch(ctx: &Context, addr: SocketAddr) -> bool {
    ctx.options.local_operator && addr.ip().is_loopback()
}

async fn accept_loop(ctx: Arc<Context>, listener: TcpListener) {
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                match accepted {
                    Ok((socket, addr)) => {
                        let ctx = Arc::clone(&ctx);
                        tokio::spawn(net::connection::handle_connection(ctx, socket, addr));
                    }
                    Err(e) => {
                        // A per-connection accept error (fd exhaustion,
                        // for instance) must not take the server down.
                        say!(err ctx.admin.log, "[net] accept failed: {e}");
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                }
            }
            _ = ctx.shutdown_requested() => break,
        }
    }
}

/// One pass per tick over every connected player. Everything that is
/// O(players) lives here, once, instead of being triggered O(messages)
/// times by clients.
/// Asks Windows for a timer it can actually keep.
///
/// **Without this the server runs a fifth slow, and nothing says so.**
/// Windows' default timer granularity is 15.6 ms, and a sleep is
/// rounded *up* to the next multiple of it. A 20 Hz server asks for a
/// 50 ms tick, gets 62.5 ms, and settles at exactly 16.0 ticks per
/// second -- measured, repeatedly, on a machine with no load and with
/// the tick loop reporting zero overruns. 25 Hz gives 21, 64 Hz gives
/// 32. The pattern is the granularity, not the work.
///
/// Two things go wrong with that, and the second is the one nobody
/// would trace back to a timer:
///
///   * The world is stepped by `tick_duration` -- the time the tick was
///     *meant* to take -- so it advances 50 ms of simulation per 62.5 ms
///     of daylight. Growth, fire, drying and every animal run at four
///     fifths speed against the clock on the wall.
///   * `Welcome` tells the client 20 Hz, and the client interpolates
///     entities over that interval. Snapshots arrive every 62.5 ms
///     instead, so every animal reaches its target and then waits a
///     twelfth of a second for the next one. It reads as a stutter in
///     the animation, not as a server problem.
///
/// `timeBeginPeriod(1)` is the standard answer and the one media players
/// and games have used for thirty years. Since Windows 10 2004 it is
/// per-process, so it no longer imposes anything on the rest of the
/// machine. Declared here rather than pulled in with a crate: it is one
/// function from a library that ships with the OS.
///
/// Never undone. It lasts as long as the process, which is exactly how
/// long the tick loop needs it.
#[cfg(windows)]
fn ask_for_a_finer_timer() {
    #[link(name = "winmm")]
    extern "system" {
        fn timeBeginPeriod(period: u32) -> u32;
    }
    // SAFETY: one integer in, a status out, no memory involved. A
    // refusal (anything but 0) is not worth acting on -- the server
    // still runs, just at the coarse rate it ran at before.
    let granted = unsafe { timeBeginPeriod(1) } == 0;
    if !granted {
        eprintln!("[server] the system refused a 1 ms timer; ticks will be coarse");
    }
    stop_windows_from_ignoring_the_timer();
}

/// Asking for a fine timer is not enough on Windows 11; you must also
/// say you meant it.
///
/// Windows 11 throttles processes it considers background -- and a
/// server with no window is always background -- by *ignoring* their
/// `timeBeginPeriod` request. The call still returns success. That is
/// what made the first attempt at this look like a wrong diagnosis:
/// the timer was granted, reported granted, and had no effect, and
/// ticks stayed pinned at 16 Hz (62.5 ms, exactly four of the coarse
/// 15.625 ms quanta) while `busy` said the tick body cost 0.0 ms. A
/// loop that does no work and still misses its deadline is not slow,
/// it is being put to sleep for too long.
///
/// `ControlMask` names the throttle we have an opinion about;
/// `StateMask` of zero is that opinion: do not ignore our request.
/// Everything we do not name is left to the system.
#[cfg(windows)]
fn stop_windows_from_ignoring_the_timer() {
    #[repr(C)]
    struct PowerThrottlingState {
        version: u32,
        control_mask: u32,
        state_mask: u32,
    }

    const CURRENT_VERSION: u32 = 1;
    const IGNORE_TIMER_RESOLUTION: u32 = 0x4;
    /// `ProcessPowerThrottling` in `PROCESS_INFORMATION_CLASS`.
    const PROCESS_POWER_THROTTLING: u32 = 4;

    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn SetProcessInformation(
            process: isize,
            class: u32,
            information: *mut core::ffi::c_void,
            size: u32,
        ) -> i32;
    }

    let mut state = PowerThrottlingState {
        version: CURRENT_VERSION,
        control_mask: IGNORE_TIMER_RESOLUTION,
        state_mask: 0,
    };

    // SAFETY: the struct matches `PROCESS_POWER_THROTTLING_STATE` field
    // for field, and we pass its own size. Windows 10 before 1709 has
    // no such class and fails the call, which costs us nothing beyond
    // the coarse ticks we already had.
    let honoured = unsafe {
        SetProcessInformation(
            GetCurrentProcess(),
            PROCESS_POWER_THROTTLING,
            (&mut state as *mut PowerThrottlingState).cast(),
            core::mem::size_of::<PowerThrottlingState>() as u32,
        ) != 0
    };
    if !honoured {
        eprintln!("[server] the system kept its timer throttle; ticks will be coarse");
    }
}

#[cfg(not(windows))]
fn ask_for_a_finer_timer() {}

/// A gap between two ticks longer than this was not a slow tick: the
/// process was not running.
///
/// **A sleeping computer freezes the server and its clients together, and
/// wakes them together -- but not in the same order.** `Instant` on
/// Windows counts the sleep, so the first tick after the lid opens found
/// every player silent for the whole night and timed them out, before the
/// client in the same process had drawn the frame that would have
/// answered. That was the "internal server error when the PC sleeps":
/// "disconnected: timed out" on the failure screen, from a server that
/// had itself been asleep. A debugger's breakpoint and a long stall in
/// the operating system are the same event with smaller numbers.
///
/// **The rule the timeout keeps**: a player is timed out after
/// `client_timeout_secs` *of the server's own running time* without a
/// word. A server that was not running heard nothing because it was not
/// listening, and it cannot hold that against anybody -- so the gap is
/// forgiven and the clock starts again from the tick that noticed it. A
/// client that froze while the server ran (a phone in a pocket, a laptop
/// asleep while the dedicated server is not) is timed out at 30 s like
/// any dead connection, and reconnects when it wakes; that is the
/// client's half, in `primitive_client`.
///
/// Two seconds is forty ticks: no tick the server does is that slow, and
/// forgiving a real hitch costs nothing -- a dead client gets two more
/// seconds. **And it is the line between "late" and "away"** for the
/// schedule too (`TickSchedule`): a wake less than this behind is caught
/// up, a pause longer than it is not -- the world clock counts ticks, not
/// the wall, so a night asleep is one tick late and not a day of
/// simulation.
const PAUSE_GAP: Duration = Duration::from_secs(2);

/// **The stats line**: what the server did between two snapshots of its
/// counters, `seconds` apart. One function for the loop and for `/stats`, so
/// the line asked for is the line that used to scroll past.
fn stats_line(ctx: &Context, previous: &Snapshotted, current: &Snapshotted, seconds: f32) -> String {
    let seconds = seconds.max(1e-3);
    let world = ctx.world.stats();
    format!(
        "[stats] players={} (peak {}) | tps={:.1} (busy {:.1}ms/tick, overruns {}) | in={:.0}/s chunks={:.0}/s \
         edits={:.0}/s snapshots={:.0}/s | cached_chunks={} edited_blocks={} | \
         anticheat_flags={} kicks={}",
        ctx.registry.len(),
        ctx.registry.peak_players(),
        current.ticks.saturating_sub(previous.ticks) as f32 / seconds,
        // What a tick actually spent working, against what it was
        // given. A number near the interval is a server doing too
        // much; a number near zero with a low tick rate is a server
        // that is waiting badly, and the two want opposite fixes.
        {
            let ticks = current.ticks.saturating_sub(previous.ticks).max(1);
            current.tick_busy_micros.saturating_sub(previous.tick_busy_micros) as f32 / ticks as f32 / 1000.0
        },
        current.tick_overruns.saturating_sub(previous.tick_overruns),
        current.messages_in.saturating_sub(previous.messages_in) as f32 / seconds,
        current.chunks_sent.saturating_sub(previous.chunks_sent) as f32 / seconds,
        current.block_edits.saturating_sub(previous.block_edits) as f32 / seconds,
        current.snapshots_sent.saturating_sub(previous.snapshots_sent) as f32 / seconds,
        world.cached_chunks,
        world.edited_blocks,
        current.anticheat_flags,
        current.kicks,
    )
}

/// How often the stats line is worked out when nobody asked for it printed:
/// for the log a panel reads, and for `/stats` to measure from.
const STATS_KEPT_EVERY: f32 = 30.0;

/// **The stats line, every so often -- printed only when asked for.**
///
/// It used to be printed every thirty seconds by default, and a line printed
/// on its own clock lands in the middle of whatever the operator is typing
/// at the console: the owner's "it breaks input". Now `stats_interval_secs`
/// is nought by default and the line goes only into the log
/// (`admin::Log`), where ServerGui+ and `/stats` find it; a measuring
/// session sets the interval and has it printed as before.
async fn stats_loop(ctx: Arc<Context>) {
    let printing = ctx.settings.stats_interval_secs > 0.0;
    let every = if printing { ctx.settings.stats_interval_secs.max(1.0) } else { STATS_KEPT_EVERY };
    let interval = Duration::from_secs_f32(every);
    let mut ticker = tokio::time::interval(interval);
    ticker.tick().await;

    let mut previous = Snapshotted::capture(&ctx);
    *ctx.admin.stats_mark.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), previous.clone()));
    loop {
        tokio::select! {
            _ = ticker.tick() => {}
            _ = ctx.shutdown_requested() => break,
        }
        let current = Snapshotted::capture(&ctx);
        let line = stats_line(&ctx, &previous, &current, interval.as_secs_f32());
        if printing {
            say!(ctx.admin.log, "{line}");
        } else {
            ctx.admin.log.push(admin::Stream::Out, line);
        }
        *ctx.admin.stats_mark.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), current.clone()));
        previous = current;
    }
}

#[derive(Clone, Default)]
struct Snapshotted {
    ticks: u64,
    tick_overruns: u64,
    tick_busy_micros: u64,
    messages_in: u64,
    chunks_sent: u64,
    block_edits: u64,
    snapshots_sent: u64,
    anticheat_flags: u64,
    kicks: u64,
}

impl Snapshotted {
    fn capture(ctx: &Context) -> Self {
        let m = &ctx.metrics;
        Self {
            ticks: m.ticks.load(Ordering::Relaxed),
            tick_overruns: m.tick_overruns.load(Ordering::Relaxed),
            tick_busy_micros: m.tick_busy_micros.load(Ordering::Relaxed),
            messages_in: m.messages_in.load(Ordering::Relaxed),
            chunks_sent: m.chunks_sent.load(Ordering::Relaxed),
            block_edits: m.block_edits.load(Ordering::Relaxed),
            snapshots_sent: m.snapshots_sent.load(Ordering::Relaxed),
            anticheat_flags: m.anticheat_flags.load(Ordering::Relaxed),
            kicks: m.kicks.load(Ordering::Relaxed),
        }
    }
}

/// **A place in a handler where a test can stop one thread** while another
/// does the thing a race needs it to do in between: the deterministic form
/// of a window a few instructions wide, which a scheduler opens one run in
/// thousands. Per thread, so a test only ever stops its own.
#[cfg(test)]
pub(crate) mod interleave {
    use std::cell::RefCell;

    type Hook = Box<dyn FnMut(&'static str)>;

    thread_local! {
        static AT: RefCell<Option<Hook>> = const { RefCell::new(None) };
    }

    /// Calls `hook` at every `here` this thread reaches from now on.
    pub fn on(hook: impl FnMut(&'static str) + 'static) {
        AT.with(|at| *at.borrow_mut() = Some(Box::new(hook)));
    }

    pub fn here(point: &'static str) {
        AT.with(|at| {
            if let Some(hook) = at.borrow_mut().as_mut() {
                hook(point);
            }
        });
    }
}
